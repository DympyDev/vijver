//! Pond's bluetooth/ panel. Pages: paired
//! devices → nearby (discovery, pairing) and paired → details; a PIN confirmation
//! over everything while Windows asks for one. Connecting a paired classic device has
//! no public API, so a paired row opens Windows Settings. Runs on the Bluetooth
//! service.

use std::time::Duration;

use crate::hub;
use crate::services::bluetooth::{self as bt, BluetoothState, BtDevice};
use crate::ui::*;
use nsh_core::prelude::*;

const WIDTH: f32 = 316.0;
const DEVICES_HEIGHT: f32 = 292.0;
const ROW: f32 = 44.0;

#[derive(Clone, PartialEq)]
enum Page {
    Devices,
    Nearby,
    Details(BtDevice),
}

/// What the devices page measures (plus its error line), to open in place at the bottom.
pub fn height(state: Option<&BluetoothState>) -> f32 {
    DEVICES_HEIGHT + if state.is_some_and(|s| !s.error_text.is_empty()) { 44.0 } else { 0.0 }
}

/// Run a Bluetooth command off the UI thread (pairing waits for the device).
fn act(f: impl FnOnce() -> Result<(), String> + Send + 'static) {
    crate::ui::act("bluetooth", f);
}

fn open_settings() {
    act(bt::bt_open_settings);
    crate::popup::close(false);
}

fn device_icon(kind: &str) -> String {
    match kind {
        "headphone" | "speaker" | "keyboard" | "mouse" | "phone" => format!("bt-{kind}"),
        _ => "bt-bluetooth".into(),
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
        .on_press(move || page.set(Page::Devices))
}

/// Pond's two-frame animations (connecting, searching): `a` and `b` alternate.
fn frames(a: &'static str, b: &'static str, size: f32, blink: Signal<bool>) -> View {
    view()
        .w(px(size))
        .h(px(size))
        .child(icon(a, size, tok(|t| t.text)).absolute().opacity(move || if blink.get() { 0.0f32 } else { 1.0 }))
        .child(icon(b, size, tok(|t| t.text)).absolute().opacity(move || if blink.get() { 1.0f32 } else { 0.0 }))
}

fn pill(label: &'static str, primary: bool, f: impl Fn() + 'static) -> View {
    view()
        .flex_1()
        .h(px(40.0))
        .rounded(px(100.0))
        .items_center()
        .justify_center()
        .bg(move || if primary { theme().accent } else { fade(theme().panel_text, 0.08) })
        .transition_colors()
        .hover(move |s| s.bg(move || if primary { theme().accent } else { fade(theme().panel_text, 0.12) }))
        .on_press(f)
        .child(ui(label, 13.0).text_color(move || if primary { theme().on_accent } else { theme().text }))
}

/// A scrolling list under a title, as Pond's DeviceList.qml.
fn list(top: f32, height: f32, content: View) -> View {
    view().child(scroll().absolute().left(px(8.0)).top(px(top)).w(px(300.0)).h(px(height - top)).child(content.pb(px(8.0))))
}

pub fn bluetooth() -> impl IntoElement {
    let state = hub::subscribe::<BluetoothState>("bluetooth");
    let s = move || state.get().unwrap_or_default();
    let page = signal(Page::Devices);
    let hovered = signal(None::<String>);
    let blink = signal(false);
    // Blinks only while something shows it (a device connecting, discovery running), so
    // an idle panel draws nothing.
    set_interval(Duration::from_millis(400), move || {
        let animating = untracked(|| {
            let s = s();
            !s.busy.is_empty() || s.discovering
        });
        if animating || blink.get_untracked() {
            blink.update(|b| *b = !*b);
        }
    });

    // The paired devices as they are now: one paired or removed in Windows Settings
    // since the last look shows at once.
    bt::bt_reload();
    // Discovery runs only while the Nearby page shows (and stops when the panel closes).
    effect(move || {
        let on = page.get() == Page::Nearby;
        bt::bt_discover(on);
    });
    cleanup(|| bt::bt_discover(false));

    let device_row = move |dev: ReadSignal<BtDevice>, paired: bool| {
        let d = move || dev.get();
        let busy = move || s().busy.contains(&d().id);
        let failed = move || s().failed.contains(&d().id);
        let is_hovered = move || hovered.get().as_deref() == Some(d().id.as_str());
        view()
            .w(px(300.0))
            .h(px(ROW))
            .rounded(px(12.0))
            .transition_colors()
            .hover(|st| st.bg(tok(|t| t.panel_row_hover)))
            .on_mouse_enter(move |_: &MouseEvent| hovered.set(Some(d().id)))
            .on_mouse_leave(move |_: &MouseEvent| {
                if is_hovered() {
                    hovered.set(None)
                }
            })
            .on_press(move || {
                if paired {
                    open_settings();
                } else {
                    let dev = d();
                    act(move || bt::bt_pair(dev.id, dev.name));
                    page.set(Page::Devices);
                }
            })
            .child(
                image(move || SharedString::from(icon_path(&device_icon(&d().icon))))
                    .absolute()
                    .left(px(12.0))
                    .top(px(12.0))
                    .w(px(20.0))
                    .h(px(20.0))
                    .tint_color(tok(|t| t.text))
                    .pointer_events(PointerEvents::None),
            )
            .child(
                ui(move || SharedString::from(d().name), 13.0)
                    .absolute()
                    .left(px(44.0))
                    .w(move || px(if paired && is_hovered() { 192.0 } else { 224.0 }))
                    .line_height(px(ROW))
                    .number_of_lines(1)
                    .pointer_events(PointerEvents::None),
            )
            .child(
                // Details, on hover (paired devices).
                view()
                    .absolute()
                    .left(px(232.0))
                    .top(px(6.0))
                    .w(px(32.0))
                    .h(px(32.0))
                    .items_center()
                    .justify_center()
                    .opacity(0.6)
                    .hover(|st| st.opacity(1.0))
                    .hide_if(move || !(paired && is_hovered()))
                    .on_press(move || page.set(Page::Details(d())))
                    .child(icon("bt-info", 16.0, tok(|t| t.text))),
            )
            .child(
                view()
                    .absolute()
                    .left(px(272.0))
                    .top(px(14.0))
                    .w(px(16.0))
                    .h(px(16.0))
                    .pointer_events(PointerEvents::None)
                    .child(frames("bt-connecting-1", "bt-connecting-2", 16.0, blink).hide_if(move || !busy()))
                    .child(icon("bt-failed", 16.0, tok(|t| t.text)).hide_if(move || busy() || !failed()))
                    .child(
                        // Pond's radio: an outline, filled with a check while connected.
                        view()
                            .w(px(16.0))
                            .h(px(16.0))
                            .rounded(px(8.0))
                            .items_center()
                            .justify_center()
                            .border_1()
                            .border_color(move || if d().connected { Rgba { a: 0.0, ..theme().text } } else { fade(theme().panel_text, 0.3) })
                            .bg(move || if d().connected { theme().text } else { Rgba { a: 0.0, ..theme().text } })
                            .hide_if(move || busy() || failed())
                            .child(
                                icon("bt-check", 12.0, tok(|t| if crate::theme::luminance(t.text) > 0.4 { Rgba { r: 0.11, g: 0.11, b: 0.12, a: 1.0 } } else { Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 } }))
                                    .hide_if(move || !d().connected),
                            ),
                    ),
            )
    };

    let empty = |content: Box<dyn Fn() -> String>, hidden: Box<dyn Fn() -> bool>| {
        ui(move || SharedString::from(content()), 13.0)
            .mx(px(12.0))
            .my(px(8.0))
            .font_weight(FontWeight::NORMAL)
            .line_height(px(18.0))
            .opacity(0.5)
            .hide_if(move || hidden())
    };
    let error_line = move |top: f32| {
        ui(move || SharedString::from(s().error_text), 12.0)
            .absolute()
            .left(px(20.0))
            .top(px(top))
            .w(px(276.0))
            .font_weight(FontWeight::NORMAL)
            .line_height(px(16.0))
            .text_color(tok(|t| t.status_danger))
            .hide_if(move || s().error_text.is_empty())
    };

    let devices_page = move || {
        view()
            .w(px(WIDTH))
            .h(move || px(DEVICES_HEIGHT + if s().error_text.is_empty() { 0.0 } else { 44.0 }))
            .child(
                view()
                    .absolute()
                    .left(px(19.5))
                    .top(px(19.5))
                    .h(px(28.0))
                    .flex_row()
                    .items_center()
                    .gap(px(4.0))
                    .child(icon("bt-bluetooth", 20.0, tok(|t| t.text)))
                    .child(title("Bluetooth")),
            )
            .child(view().absolute().left(px(241.5)).top(px(19.5)).child(toggle(
                move || s().enabled,
                move || !s().available,
                0.12,
                |on| act(move || bt::bt_set_enabled(on)),
            )))
            .child(list(
                64.0,
                DEVICES_HEIGHT,
                view()
                    .child(each(
                        move || if s().enabled { s().paired } else { Vec::new() },
                        |d: &BtDevice| d.id.clone(),
                        move |d, _| device_row(d, true),
                    ))
                    .child(empty(
                        Box::new(move || {
                            let st = s();
                            (if !st.available {
                                "No Bluetooth adapter found."
                            } else if !st.enabled {
                                "Bluetooth is off."
                            } else {
                                "No paired devices. Search nearby to pair a device."
                            })
                            .to_string()
                        }),
                        Box::new(move || s().enabled && !s().paired.is_empty()),
                    ))
                    .child(
                        view()
                            .w(px(300.0))
                            .h(px(ROW))
                            .rounded(px(12.0))
                            .opacity(move || if s().enabled { 0.5f32 } else { 0.25 })
                            .hover(move |st| st.opacity(move || if s().enabled { 1.0f32 } else { 0.25 }).bg(tok(|t| t.panel_row_hover)))
                            .on_press(move || {
                                if s().enabled {
                                    page.set(Page::Nearby)
                                }
                            })
                            .child(icon("bt-search", 20.0, tok(|t| t.text)).absolute().left(px(12.0)).top(px(12.0)))
                            .child(ui("Search nearby devices", 15.0).absolute().left(px(44.0)).line_height(px(ROW))),
                    ),
            ))
            .child(error_line(DEVICES_HEIGHT))
    };

    let nearby_page = move || {
        view()
            .w(px(WIDTH))
            .h(move || px(316.0 + if s().error_text.is_empty() { 0.0 } else { 44.0 }))
            .child(back(page))
            .child(title("Nearby devices").absolute().left(px(19.5)).top(px(19.5)))
            .child(view().absolute().left(px(266.5)).top(px(19.5)).child(frames("bt-searching-1", "bt-searching-2", 28.0, blink)).hide_if(move || !s().discovering))
            .child(list(
                68.0,
                316.0,
                view()
                    .child(each(move || s().nearby, |d: &BtDevice| d.id.clone(), move |d, _| device_row(d, false)))
                    .child(empty(
                        Box::new(move || {
                            let st = s();
                            (if !st.enabled {
                                "Bluetooth is off."
                            } else if st.discovering {
                                "Searching for devices…\nMake sure your device is in pairing mode."
                            } else {
                                "No nearby devices found."
                            })
                            .to_string()
                        }),
                        Box::new(move || !s().nearby.is_empty()),
                    )),
            ))
            .child(error_line(316.0))
    };

    let details_page = move |shown: BtDevice| {
        let id = shown.id.clone();
        let dev = move || s().paired.into_iter().find(|d| d.id == shown.id).unwrap_or_else(|| shown.clone());
        let (d1, d2, d3) = (dev.clone(), dev.clone(), dev.clone());
        view()
            .w(px(WIDTH))
            .h(px(170.0))
            .child(back(page))
            .child(
                view()
                    .absolute()
                    .left(px(26.0))
                    .top(px(19.5))
                    .w(px(270.0))
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(image(move || SharedString::from(icon_path(&device_icon(&d1().icon)))).w(px(20.0)).h(px(20.0)).tint_color(tok(|t| t.text)))
                    .child(title(move || SharedString::from(d2().name)).flex_1()),
            )
            .child(
                view()
                    .absolute()
                    .left(px(20.0))
                    .top(px(66.0))
                    .w(px(276.0))
                    .flex_row()
                    .justify_between()
                    .child(ui("Status", 13.0).opacity(0.6))
                    .child(ui(move || SharedString::from(if d3().connected { "Connected" } else { "Not connected" }), 13.0)),
            )
            .child(
                view()
                    .absolute()
                    .left(px(20.0))
                    .right(px(20.0))
                    .bottom(px(20.0))
                    .flex_row()
                    .gap(px(8.0))
                    .child(pill("Windows settings", false, open_settings))
                    .child(pill("Remove device", false, move || {
                        let id = id.clone();
                        act(move || bt::bt_unpair(id));
                        page.set(Page::Devices);
                    })),
            )
    };

    let pin_page = move || {
        view()
            .w(px(WIDTH))
            .h(px(232.0))
            .child(
                title(move || SharedString::from(format!("Pair with {}?", s().pairing.map(|p| p.name).unwrap_or_default())))
                    .absolute()
                    .left(px(20.0))
                    .top(px(20.0))
                    .w(px(276.0)),
            )
            .child(ui("Check that this code is shown on the device.", 13.0).absolute().left(px(20.0)).top(px(56.0)).font_weight(FontWeight::NORMAL).opacity(0.6))
            .child(
                text(move || SharedString::from(s().pairing.map(|p| p.pin).unwrap_or_default()))
                    .absolute()
                    .left(px(20.0))
                    .right(px(20.0))
                    .top(px(86.0))
                    .text_center()
                    .font_family(move || SharedString::from(theme().font_display))
                    .text_size(px(39.0))
                    .letter_spacing(px(4.0))
                    .text_color(tok(|t| t.text)),
            )
            .child(
                view()
                    .absolute()
                    .left(px(20.0))
                    .right(px(20.0))
                    .bottom(px(20.0))
                    .flex_row()
                    .gap(px(8.0))
                    .child(pill("Cancel", false, || bt::bt_pair_confirm(false)))
                    .child(pill("Pair", true, || bt::bt_pair_confirm(true))),
            )
    };

    let pairing = move || s().pairing.is_some();
    view()
        .child(when(pairing, pin_page))
        .child(when(move || !pairing() && page.get() == Page::Devices, devices_page))
        .child(when(move || !pairing() && page.get() == Page::Nearby, nearby_page))
        .child(each(
            move || match page.get() {
                Page::Details(d) if !pairing() => vec![d],
                _ => Vec::new(),
            },
            |d: &BtDevice| d.id.clone(),
            move |d, _| details_page(d.get_untracked()),
        ))
}
