//! Quick toggles: a tile per Windows switch, as the Profiles widget draws its
//! profiles (round as the theme's controls, filled in the accent while on, the name in
//! a tooltip). Which ones show is `[widgets.toggles] <id> = true|false`; one the PC
//! doesn't have (no cellular modem, nothing to share) stays away. Collapsed, a column.
//!
//! A click turns a toggle on or off; the tile follows at once and settles on what
//! Windows reports. A right click opens its panel (Wi-Fi, Bluetooth, Sound) or its
//! Windows Settings page.

use std::collections::HashMap;
use std::time::Duration;

use super::SidebarCx;
use crate::config::Config;
use crate::hub;
use crate::services::audio::AudioState;
use crate::services::bluetooth::BluetoothState;
use crate::services::toggles::TogglesState;
use crate::services::wifi::WifiState;
use crate::ui::*;
use nsh_core::prelude::*;

const PAD: f32 = 10.0;
const TILE: f32 = 28.0;
const GAP: f32 = 8.0;
/// Tiles on a row: 4 × 28 + 3 × 8 fills the card's 136 px inside, as Profiles.
const PER_ROW: usize = 4;

struct Def {
    id: &'static str,
    title: &'static str,
    icon: &'static str,
    default: bool,
    /// What a right click opens: a sidebar panel, or else a Windows Settings page.
    panel: Option<&'static str>,
    page: &'static str,
}

const DEFS: [Def; 11] = [
    Def { id: "wifi", title: "Wi-Fi", icon: "qt-wifi", default: true, panel: Some("wifi"), page: "network-wifi" },
    Def { id: "bluetooth", title: "Bluetooth", icon: "qt-bluetooth", default: true, panel: Some("bluetooth"), page: "bluetooth" },
    Def { id: "mobile", title: "Mobile data", icon: "qt-mobile", default: true, panel: None, page: "network-cellular" },
    Def { id: "airplane", title: "Airplane mode", icon: "qt-airplane", default: true, panel: None, page: "network-airplanemode" },
    Def { id: "hotspot", title: "Mobile hotspot", icon: "qt-hotspot", default: false, panel: None, page: "network-mobilehotspot" },
    Def { id: "dnd", title: "Do not disturb", icon: "qt-dnd", default: true, panel: None, page: "notifications" },
    Def { id: "night_light", title: "Night light", icon: "qt-night-light", default: true, panel: None, page: "nightlight" },
    Def { id: "dark_mode", title: "Dark mode", icon: "qt-dark-mode", default: true, panel: None, page: "colors" },
    Def { id: "keep_awake", title: "Keep awake", icon: "qt-keep-awake", default: true, panel: None, page: "powersleep" },
    Def { id: "mute", title: "Mute sound", icon: "qt-mute", default: false, panel: Some("audio"), page: "sound" },
    Def { id: "mic_mute", title: "Mute microphone", icon: "qt-mic-mute", default: false, panel: Some("audio"), page: "sound" },
];

fn def(id: &str) -> &'static Def {
    DEFS.iter().find(|d| d.id == id).unwrap_or(&DEFS[0])
}

/// A toggle's name and state in a tooltip.
fn tip(title: &'static str, on: impl Fn() -> bool + 'static) -> AnyElement {
    view()
        .px(px(10.0))
        .py(px(6.0))
        .rounded(move || px(theme().panel_radius))
        .bg(tok(|t| t.panel_fill))
        .border_1()
        .border_color(tok(|t| t.panel_outline))
        .child(label(move || SharedString::from(format!("{title}: {}", if on() { "on" } else { "off" }))).text_size(px(12.0)).text_color(tok(|t| t.panel_text)))
        .into_element()
}

/// Every quick toggle: (id, title), for `vijver ipc widget toggles`.
pub fn names() -> Vec<(&'static str, &'static str)> {
    DEFS.iter().map(|d| (d.id, d.title)).collect()
}

pub fn toggles_card(cx: SidebarCx) -> impl IntoElement {
    let config = hub::subscribe::<Config>("config");
    let wifi = hub::subscribe::<WifiState>("wifi");
    let bluetooth = hub::subscribe::<BluetoothState>("bluetooth");
    let audio = hub::subscribe::<AudioState>("audio");
    let others = hub::subscribe::<TogglesState>("toggles");
    // Clicked but not yet reported: shown as asked until Windows agrees (or 6 s pass).
    let wanted = signal(HashMap::<&'static str, bool>::new());

    // What Windows reports; `None`: not on this PC (or not known yet).
    let reported = move |id: &str| -> Option<bool> {
        match id {
            "wifi" => wifi.with(|w| w.as_ref().filter(|w| w.available).map(|w| w.enabled)),
            "bluetooth" => bluetooth.with(|b| b.as_ref().filter(|b| b.available).map(|b| b.enabled)),
            "mute" => audio.with(|a| a.as_ref().filter(|a| a.output.available).map(|a| a.output.muted)),
            "mic_mute" => audio.with(|a| a.as_ref().filter(|a| a.input.available).map(|a| a.input.muted)),
            _ => others.with(|t| {
                let t = t.as_ref()?;
                match id {
                    "mobile" => t.mobile,
                    "airplane" => t.airplane,
                    "hotspot" => t.hotspot,
                    "dnd" => t.dnd,
                    "night_light" => t.night_light,
                    "dark_mode" => t.dark_mode,
                    "keep_awake" => Some(t.keep_awake),
                    _ => None,
                }
            }),
        }
    };
    // Settle a click once Windows reports what was asked.
    effect(move || {
        let settled: Vec<&'static str> = wanted.with(|pending| {
            pending.iter().filter(|(id, on)| reported(id) == Some(**on)).map(|(id, _)| *id).collect()
        });
        if !settled.is_empty() {
            wanted.update(|w| settled.iter().for_each(|id| {
                w.remove(id);
            }));
        }
    });
    let is_on = move |id: &'static str| wanted.with(|w| w.get(id).copied()).or_else(|| reported(id)).unwrap_or(false);
    let shown_memo = computed(move || {
        config.with(|c| {
            let table = c.as_ref().and_then(|c| c.widgets.get("toggles"));
            DEFS.iter()
                .filter(|d| {
                    let on = table.and_then(|t| t.get(d.id)).and_then(|v| v.as_bool()).unwrap_or(d.default);
                    on && reported(d.id).is_some()
                })
                .map(|d| d.id)
                .collect::<Vec<&'static str>>()
        })
    });
    let shown = move || shown_memo.get();

    let flip = move |id: &'static str| {
        let to = !is_on(id);
        wanted.update(|w| {
            w.insert(id, to);
        });
        set_timeout(Duration::from_secs(6), move || {
            wanted.update(|w| {
                w.remove(id);
            })
        });
        spawn(async move {
            let result = blocking(move || { crate::services::toggles::set(id, to) }).await;
            if let Ok(Err(e)) = result {
                log::warn!("toggle {id}: {e}");
                wanted.update(|w| {
                    w.remove(id);
                });
            }
        });
    };
    let open = move |id: &'static str, y: f32| {
        let d = def(id);
        match d.panel {
            Some(panel) => crate::popup::toggle_at(panel, cx, Some(y)),
            None => {
                let page = d.page;
                std::thread::spawn(move || {
                    let _ = crate::services::open_uri(&format!("ms-settings:{page}"));
                });
            }
        }
    };

    let wp = move || collapse_width(progress());
    let hp = move || collapse_height(progress());
    let height = move || {
        let n = shown_memo.with(|s| s.len()).max(1);
        let rows = n.div_ceil(PER_ROW) as f32;
        lerp(PAD * 2.0 + rows * TILE + (rows - 1.0) * GAP, 8.0 + n as f32 * 40.0, hp())
    };
    // Where tile `i` sits, on the strip or in the collapsed column: (x, y, size).
    let place = move |i: usize| {
        let (col, row) = ((i % PER_ROW) as f32, (i / PER_ROW) as f32);
        let (ex, ey) = (PAD + col * (TILE + GAP), PAD + row * (TILE + GAP));
        (lerp(ex, 8.0, wp()), lerp(ey, 8.0 + i as f32 * 40.0, hp()), lerp(TILE, 32.0, wp()))
    };

    let tile = move |entry: ReadSignal<(usize, &'static str)>| {
        let (_, id) = entry.get_untracked();
        let d = def(id);
        let i = move || entry.get().0;
        let on = computed(move || is_on(id));
        view()
            .absolute()
            .left(move || px(place(i()).0))
            .top(move || px(place(i()).1))
            .w(move || px(place(i()).2))
            .h(move || px(place(i()).2))
            .items_center()
            .justify_center()
            .rounded(move || px(place(i()).2 / 2.0 * theme().control_roundness))
            .border_1()
            .border_color(move || if on.get() { theme().accent } else { theme().card_outline })
            .bg(move || if on.get() { theme().accent } else { Rgba { a: 0.0, ..theme().accent } })
            .transition_colors()
            .hover(move |s| if on.get() { s.opacity(0.9) } else { s.bg(tok(|t| t.card_control_hover)) })
            .on_press(move || flip(id))
            .on_context_menu(move |e: &ContextMenuEvent| open(id, e.page_position.y.0))
            .tooltip(tip(d.title, move || on.get()))
            .child(
                icon(d.icon, 16.0, move || if on.get() { theme().on_accent } else { theme().card_text })
                    .w(move || px(place(i()).2 * 0.55))
                    .h(move || px(place(i()).2 * 0.55))
                    .pointer_events(PointerEvents::None),
            )
    };

    card()
        .h(move || px(height()))
        .child(each(move || shown().into_iter().enumerate().collect::<Vec<_>>(), |(_, id): &(usize, &'static str)| *id, move |e, _| tile(e)))
}
