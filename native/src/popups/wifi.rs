//! Pond's wifi/ panel (the Svelte port's `WifiPanel.svelte`). Pages: networks → join
//! (password) → status; networks → details. Windows-specific, as in the Tauri app:
//! SSIDs need location access on Windows 11 24H2+, and enterprise (802.1X) networks
//! and "Add a network" go to Windows Settings. Runs on the Wi-Fi service as it was.

use std::time::Duration;

use crate::hub;
use crate::services::wifi::{self, Network, WifiState};
use crate::ui::*;
use nsh_core::element::input;
use nsh_core::prelude::*;

const WIDTH: f32 = 316.0;
const LIST_HEIGHT: f32 = 306.0;
const ROW: f32 = 44.0;

#[derive(Clone, PartialEq)]
enum Page {
    Networks,
    Join(Network),
    Status,
    Details(Network),
}

/// What the networks page measures, for opening it in place at the bottom.
pub fn height() -> f32 {
    LIST_HEIGHT
}

/// Run a Wi-Fi command off the UI thread (they wait on the Wi-Fi service's thread).
/// A plain thread: NSH's `background` needs a Tokio context, which code run while a
/// component is built (the first scan) doesn't have.
fn act(f: impl FnOnce() -> Result<(), String> + Send + 'static) {
    std::thread::spawn(move || {
        if let Err(e) = f() {
            log::warn!("wifi: {e}");
        }
    });
}

fn settings(page: &'static str) {
    act(move || crate::services::open_uri(&format!("ms-settings:{page}")));
    crate::popup::close(false);
}

fn auth_label(auth: &str) -> &str {
    match auth {
        "open" => "Open",
        "psk" => "WPA2 Personal",
        "sae" => "WPA3 Personal",
        "owe" => "Enhanced Open",
        "wep" => "WEP",
        "enterprise" => "Enterprise",
        other => other,
    }
}

fn ui(content: impl IntoReactive<SharedString>, size: f32) -> Text {
    text(content)
        .font_family(move || SharedString::from(theme().font))
        .text_size(px(size))
        .font_weight(FontWeight::MEDIUM)
        .text_color(tok(|t| t.text))
}

fn title(content: impl IntoReactive<SharedString>) -> Text {
    text(content)
        .font_family(move || SharedString::from(theme().font_display))
        .text_size(px(20.0))
        .line_height(px(28.0))
        .number_of_lines(1)
        .text_color(tok(|t| t.text))
}

fn back(page: Signal<Page>) -> Text {
    ui("‹", 24.0)
        .absolute()
        .left(px(6.0))
        .top(px(16.0))
        .w(px(18.0))
        .h(px(32.0))
        .font_weight(FontWeight::NORMAL)
        .line_height(px(30.0))
        .opacity(0.6)
        .hover(|s| s.opacity(1.0))
        .on_press(move || page.set(Page::Networks))
}

fn row() -> View {
    view().w(px(300.0)).h(px(ROW)).rounded(px(12.0)).transition_colors()
}

pub fn wifi() -> impl IntoElement {
    let state = hub::subscribe::<WifiState>("wifi");
    let w = move || state.get().unwrap_or_default();
    let networks = move || if w().enabled { w().networks } else { Vec::new() };
    let page = signal(Page::Networks);
    let password = signal(String::new());
    let last_join = signal(None::<Network>);
    let was_connecting = signal(false);

    // Rescan while the panel is open (Windows also scans on its own every minute or so).
    act(wifi::wifi_scan);
    set_interval(Duration::from_secs(10), || act(wifi::wifi_scan));

    let connect = move |net: Network, pass: Option<String>| {
        if net.auth == "enterprise" {
            return settings("network-wifi");
        }
        page.set(Page::Status);
        was_connecting.set(false);
        act(move || wifi::wifi_connect(net.ssid, pass));
    };
    let choose = move |net: Network| {
        if net.connected {
            page.set(Page::Details(net));
        } else if net.secure && !net.known {
            if net.auth == "enterprise" {
                return settings("network-wifi");
            }
            password.set(String::new());
            last_join.set(Some(net.clone()));
            page.set(Page::Join(net));
        } else {
            connect(net, None);
        }
    };

    // Pond: close shortly after connecting; back to the password page after a bad password.
    effect(move || {
        if page.get() != Page::Status {
            return;
        }
        let s = w();
        if s.phase == "connecting" {
            was_connecting.set(true);
        }
        if !was_connecting.get_untracked() {
            return;
        }
        if s.phase == "connected" {
            was_connecting.set(false);
            set_timeout(Duration::from_millis(1500), || crate::popup::close(true));
        } else if s.phase == "failed" && s.status_text == "Incorrect password" {
            was_connecting.set(false);
            set_timeout(Duration::from_millis(1000), move || {
                if let Some(net) = last_join.get_untracked() {
                    page.set(Page::Join(net));
                }
            });
        }
    });

    let empty_text = move || {
        let s = w();
        SharedString::from(if !s.available {
            "No Wi-Fi adapter found."
        } else if !s.enabled {
            "Wifi is off."
        } else if s.location_blocked {
            "Windows only shows nearby networks to apps that have location access."
        } else {
            "Searching for networks…"
        })
    };

    let network_row = move |net: ReadSignal<Network>| {
        let n = move || net.get();
        row()
            .hover(|s| s.bg(tok(|t| t.panel_row_hover)))
            .on_press(move || choose(n()))
            .child(
                view()
                    .absolute()
                    .left(px(12.0))
                    .top(px(12.0))
                    .w(px(20.0))
                    .h(px(20.0))
                    .items_center()
                    .justify_center()
                    .pointer_events(PointerEvents::None)
                    .child(
                        image(move || SharedString::from(icon_path(match n().bars { b if b >= 3 => "signal-3", 2 => "signal-2", _ => "signal-1" })))
                            .w(px(17.5))
                            .h(px(12.8))
                            .tint_color(tok(|t| t.text)),
                    ),
            )
            .child(
                ui(move || SharedString::from(n().ssid), 13.0)
                    .absolute()
                    .left(px(40.0))
                    .top(px(0.0))
                    .w(move || px(if n().connected { 162.0 } else { 224.0 }))
                    .line_height(px(ROW))
                    .number_of_lines(1)
                    .pointer_events(PointerEvents::None),
            )
            .child(icon("lock", 16.0, tok(|t| t.text)).absolute().left(px(272.0)).top(px(14.0)).pointer_events(PointerEvents::None).hide_if(move || !n().secure || n().connected))
            .child(
                ui("Disconnect", 13.0)
                    .absolute()
                    .left(px(208.0))
                    .top(px(2.0))
                    .w(px(90.0))
                    .h(px(40.0))
                    .rounded(px(10.0))
                    .text_center()
                    .line_height(px(40.0))
                    .opacity(0.8)
                    .hover(|s| s.opacity(1.0).bg(tok(|t| t.panel_row_hover)))
                    .on_press(|| act(wifi::wifi_disconnect))
                    .hide_if(move || !n().connected),
            )
    };

    let networks_page = move || view()
        .w(px(WIDTH))
        .h(px(LIST_HEIGHT))
        .child(title("Wifi").absolute().left(px(19.5)).top(px(19.5)))
        .child(view().absolute().left(px(241.5)).top(px(19.5)).child(toggle(
            move || w().enabled,
            move || !w().available,
            0.12,
            |on| act(move || wifi::wifi_set_enabled(on)),
        )))
        .child(
            scroll().absolute().left(px(8.0)).top(px(64.0)).w(px(300.0)).h(px(LIST_HEIGHT - 64.0)).child(
                view()
                    .pb(px(8.0))
                    .child(
                        // The wired connection, when there is one (not a button).
                        row()
                            .hide_if(move || w().wired.is_none())
                            .child(icon("ethernet", 20.0, tok(|t| t.text)).absolute().left(px(12.0)).top(px(12.0)))
                            .child(
                                ui(move || SharedString::from(w().wired.map(|x| x.name).unwrap_or_default()), 13.0)
                                    .absolute()
                                    .left(px(40.0))
                                    .w(px(224.0))
                                    .line_height(px(ROW))
                                    .number_of_lines(1),
                            ),
                    )
                    .child(each(networks, |n: &Network| n.ssid.clone(), move |n, _| network_row(n)))
                    .child(
                        ui(empty_text, 13.0)
                            .mx(px(12.0))
                            .my(px(8.0))
                            .font_weight(FontWeight::NORMAL)
                            .line_height(px(18.0))
                            .opacity(0.5)
                            .hide_if(move || !networks().is_empty() || w().wired.is_some()),
                    )
                    .child(
                        row()
                            .hover(|s| s.bg(tok(|t| t.panel_row_hover)))
                            .on_press(|| settings("privacy-location"))
                            .hide_if(move || !(w().location_blocked && w().enabled))
                            .child(ui("Open location settings", 13.0).absolute().left(px(12.0)).line_height(px(ROW)).text_color(tok(|t| t.accent))),
                    )
                    .child(
                        row()
                            .opacity(0.5)
                            .hover(|s| s.opacity(1.0).bg(tok(|t| t.panel_row_hover)))
                            .on_press(|| settings("network-wifisettings"))
                            .child(icon("add", 20.0, tok(|t| t.text)).absolute().left(px(12.0)).top(px(12.0)))
                            .child(ui("Add a network", 15.0).absolute().left(px(40.0)).line_height(px(ROW))),
                    ),
            ),
        );

    let join_page = move |net: Network| {
        let ssid = net.ssid.clone();
        let submit_net = net.clone();
        view()
            .w(px(WIDTH))
            .h(move || px(if password.get().is_empty() { 167.0 } else { 226.0 }))
            .child(back(page))
            .child(title(format!("Join “{ssid}”")).absolute().left(px(24.0)).top(px(19.5)).w(px(272.0)))
            .child(ui("Password", 15.0).absolute().left(px(19.5)).top(px(74.0)))
            .child(
                input()
                    .absolute()
                    .left(px(19.5))
                    .top(px(102.5))
                    .w(px(276.0))
                    .h(px(44.0))
                    .px(px(14.0))
                    .rounded(move || px(theme().panel_radius * 1.5))
                    .bg(tok(|t| fade(t.panel_text, 0.08)))
                    .font_family(move || SharedString::from(theme().font))
                    .text_size(px(13.0))
                    .text_color(tok(|t| t.accent))
                    .placeholder("Enter password")
                    .placeholder_color(move || Hsla::from(fade(theme().text, 0.4)))
                    .masked(true)
                    .auto_focus(true)
                    .on_change(move |s: &str| password.set(s.to_string()))
                    .on_submit(move |s: &str| {
                        if !s.is_empty() {
                            connect(submit_net.clone(), Some(s.to_string()))
                        }
                    }),
            )
            .child(
                ui("Connect", 15.0)
                    .absolute()
                    .left(px(19.5))
                    .top(px(162.5))
                    .w(px(276.0))
                    .h(px(48.0))
                    .rounded(px(100.0))
                    .text_center()
                    .line_height(px(48.0))
                    .bg(tok(|t| t.accent))
                    .text_color(tok(|t| t.on_accent))
                    .hide_if(move || password.get().is_empty())
                    .on_press(move || connect(net.clone(), Some(password.get_untracked()))),
            )
    };

    let status_page = move || {
        let failed = move || w().phase == "failed";
        view()
            .w(px(WIDTH))
            .min_h(px(112.0))
            .p(px(20.0))
            .items_center()
            .justify_center()
            .gap(px(12.0))
            .child(
                title(move || SharedString::from(if w().status_text.is_empty() { "Connecting…".to_string() } else { w().status_text }))
                    .number_of_lines(3)
                    .text_center()
                    .line_height(px(25.0))
                    .text_color(move || if failed() { theme().accent } else { theme().text }),
            )
            .child(
                ui("Back to networks", 13.0)
                    .opacity(0.7)
                    .hover(|s| s.opacity(1.0))
                    .on_press(move || page.set(Page::Networks))
                    .hide_if(move || !(failed() && w().status_text != "Incorrect password")),
            )
    };

    let details_page = move |shown: Network| {
        let ssid = shown.ssid.clone();
        // The live entry when the list still has it.
        let net = move || w().networks.into_iter().find(|n| n.ssid == shown.ssid).unwrap_or_else(|| shown.clone());
        let fact = |label: &'static str, value: Box<dyn Fn() -> String>| {
            view()
                .flex_row()
                .justify_between()
                .child(ui(label, 13.0).opacity(0.6))
                .child(ui(move || SharedString::from(value()), 13.0))
        };
        let (n1, n2, n3, n4, n5) = (net.clone(), net.clone(), net.clone(), net.clone(), net.clone());
        view()
            .w(px(WIDTH))
            .h(px(228.0))
            .child(back(page))
            .child(title(ssid).absolute().left(px(24.0)).top(px(19.5)).w(px(272.0)))
            .child(
                view()
                    .absolute()
                    .left(px(20.0))
                    .top(px(66.0))
                    .w(px(276.0))
                    .gap(px(10.0))
                    .child(fact(
                        "Status",
                        Box::new(move || {
                            let n = n1();
                            (if n.connected {
                                if w().internet { "Connected" } else { "Connected, no internet" }
                            } else if n.known {
                                "Saved"
                            } else {
                                "Not connected"
                            })
                            .to_string()
                        }),
                    ))
                    .child(fact("Security", Box::new(move || auth_label(&n2().auth).to_string())))
                    .child(fact("Signal", Box::new(move || format!("{}%", n3().signal)))),
            )
            .child(
                view()
                    .absolute()
                    .left(px(20.0))
                    .right(px(20.0))
                    .bottom(px(20.0))
                    .flex_row()
                    .gap(px(8.0))
                    .child(pill("Disconnect", move || {
                        act(wifi::wifi_disconnect);
                        page.set(Page::Networks);
                    }).hide_if(move || !n4().connected))
                    .child({
                        let forget = net.clone();
                        pill("Forget", move || {
                            let ssid = forget().ssid;
                            act(move || wifi::wifi_forget(ssid));
                            page.set(Page::Networks);
                        })
                        .hide_if(move || !n5().known)
                    }),
            )
    };

    // One page at a time; a page is made when it comes up (the join page focuses its field).
    view()
        .child(when(move || page.get() == Page::Networks, networks_page))
        .child(each(
            move || match page.get() {
                Page::Join(n) => vec![n],
                _ => Vec::new(),
            },
            |n: &Network| n.ssid.clone(),
            move |n, _| join_page(n.get_untracked()),
        ))
        .child(when(move || page.get() == Page::Status, status_page))
        .child(each(
            move || match page.get() {
                Page::Details(n) => vec![n],
                _ => Vec::new(),
            },
            |n: &Network| n.ssid.clone(),
            move |n, _| details_page(n.get_untracked()),
        ))
}

fn pill(label: &'static str, f: impl Fn() + 'static) -> View {
    view()
        .flex_1()
        .h(px(40.0))
        .rounded(px(100.0))
        .items_center()
        .justify_center()
        .bg(tok(|t| fade(t.panel_text, 0.08)))
        .transition_colors()
        .hover(|s| s.bg(tok(|t| fade(t.panel_text, 0.12))))
        .on_press(f)
        .child(ui(label, 13.0))
}
