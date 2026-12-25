//! Shortcuts: pinned apps in a grid
//! (`[widgets.shortcuts]` rows × columns, 2 × 3 by default) for one-click starts;
//! collapsed, a single column. Apps are Start-menu ids (the launcher's index), launched
//! as the launcher does. Empty slots show dots so the grid keeps its shape; with
//! nothing pinned, a button opens the widget's page in Settings.

use crate::cards::SidebarCx;
use crate::config::Config;
use crate::hub;
use crate::services::apps::{self, App};
use crate::ui::*;
use nsh_core::prelude::*;

// The minimap's metrics: 10 px padding, 8 px columns, 10 px rows; collapsed, one
// 32 px column at a 40 px pitch.
const PAD: f32 = 10.0;
const GAP: f32 = 8.0;
const ROW_GAP: f32 = 10.0;
fn inner() -> f32 { expanded_width() - PAD * 2.0 }

#[derive(Clone, PartialEq)]
struct Settings {
    apps: Vec<String>,
    rows: usize,
    cols: usize,
}

fn settings(config: Option<Config>) -> Settings {
    let table = config.and_then(|c| c.widgets.get("shortcuts").cloned()).unwrap_or_default();
    let number = |key: &str, default: f64| table.get(key).and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64))).unwrap_or(default);
    Settings {
        apps: table
            .get("apps")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
            .unwrap_or_default(),
        rows: number("rows", 2.0).round().clamp(1.0, 4.0) as usize,
        cols: number("columns", 3.0).round().clamp(2.0, 4.0) as usize,
    }
}

fn launch(id: String) {
    std::thread::spawn(move || {
        if let Err(e) = apps::launcher_launch(id) {
            log::warn!("shortcuts: {e}");
        }
    });
}

pub fn shortcuts(cx: SidebarCx) -> impl IntoElement {
    let config = hub::subscribe::<Config>("config");
    let opts = computed(move || config.with(|c| settings(c.clone())));
    let index = signal(Vec::<App>::new());
    // Read the index again when the pins change (a newly installed app may be pinned).
    effect(move || {
        let _ = opts.with(|o| o.apps.len());
        spawn(async move {
            if let Ok(list) = blocking(apps::launcher_apps).await {
                index.set(list);
            }
        });
    });

    let wp = move || collapse_width(progress());
    let hp = move || collapse_height(progress());
    let collapsed = computed(move || progress() >= 0.56);
    let collapsed = move || collapsed.get();
    let cell = move || opts.with(|o| (inner() - (o.cols as f32 - 1.0) * GAP) / o.cols as f32);
    let control = move || cell().min(40.0);
    let empty = move || opts.with(|o| o.apps.is_empty());
    let height = move || {
        opts.with(|o| {
            if o.apps.is_empty() {
                return 48.0;
            }
            let c = ((inner() - (o.cols as f32 - 1.0) * GAP) / o.cols as f32).min(40.0);
            let shown = o.apps.len().min(o.rows * o.cols).max(1) as f32;
            let expanded = PAD * 2.0 + o.rows as f32 * c + (o.rows as f32 - 1.0) * ROW_GAP;
            lerp(expanded, 8.0 + shown * 40.0, hp())
        })
    };
    // Where slot `i` sits, expanded or collapsed: (x, y, size).
    let place = move |i: usize| {
        opts.with(|o| {
            let cell = (inner() - (o.cols as f32 - 1.0) * GAP) / o.cols as f32;
            let ctrl = cell.min(40.0);
            let (col, row) = ((i % o.cols) as f32, (i / o.cols) as f32);
            let ex = PAD + col * (cell + GAP) + (cell - ctrl) / 2.0;
            let ey = PAD + row * (ctrl + ROW_GAP);
            (lerp(ex, 8.0, wp()), lerp(ey, 8.0 + i as f32 * 40.0, hp()), lerp(ctrl, 32.0, wp()))
        })
    };

    let slot = move |i: usize| {
        let pinned = move || opts.with(|o| o.apps.get(i).filter(|_| i < o.rows * o.cols).cloned());
        let app = move || pinned().and_then(|id| index.with(|list| list.iter().find(|a| a.id == id).cloned()));
        let missing = move || index.with(|list| !list.is_empty()) && pinned().is_some() && app().is_none();
        let icon_url = move || app().and_then(|a| app_icon(&a.icon_key));
        let _ = control;
        view()
            .child(
                // A pinned app.
                view()
                    .absolute()
                    .left(move || px(place(i).0))
                    .top(move || px(place(i).1))
                    .w(move || px(place(i).2))
                    .h(move || px(place(i).2))
                    .items_center()
                    .justify_center()
                    .rounded(move || px(place(i).2 / 2.0 * theme().control_roundness))
                    .border_1()
                    .border_color(tok(|t| t.card_outline))
                    .transition_colors()
                    .hover(|s| s.bg(tok(|t| t.card_control_hover)))
                    .opacity(move || if missing() { 0.4f32 } else { 1.0 })
                    .hide_if(move || pinned().is_none())
                    .on_press(move || {
                        if let (Some(id), false) = (pinned(), missing()) {
                            launch(id);
                        }
                    })
                    .child(when(
                        move || icon_url().is_some(),
                        move || {
                            image(move || SharedString::from(icon_url().unwrap_or_default()))
                                .w(move || px(place(i).2 * 0.6))
                                .h(move || px(place(i).2 * 0.6))
                                .object_fit(ResizeMode::Contain)
                                .pointer_events(PointerEvents::None)
                        },
                    ))
                    .child(
                        view()
                            .w(move || px(place(i).2 * 0.4))
                            .h(move || px(place(i).2 * 0.4))
                            .rounded(move || px(place(i).2 * 0.2 * theme().control_roundness))
                            .bg(tok(|t| fade(t.card_text, 0.3)))
                            .hide_if(move || icon_url().is_some()),
                    ),
            )
            .child(
                // An empty slot: a dot, so the grid keeps its shape (none with nothing pinned:
                // the button shows instead).
                view()
                    .absolute()
                    .left(move || px(place(i).0 + place(i).2 / 2.0 - 2.0))
                    .top(move || px(place(i).1 + place(i).2 / 2.0 - 2.0))
                    .w(px(4.0))
                    .h(px(4.0))
                    .rounded(move || px(2.0 * theme().control_roundness))
                    .bg(tok(|t| fade(t.card_text, 0.3)))
                    .opacity(move || 1.0 - ramp(progress(), 0.0, 0.3))
                    .hide_if(move || empty() || pinned().is_some() || collapsed() || i >= opts.with(|o| o.rows * o.cols)),
            )
    };

    card()
        .h(move || px(height()))
        .child(
            // Nothing pinned: a button to pin apps, on the widget's page in Settings.
            view()
                .absolute()
                .inset(px(4.0))
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .pl(px(12.0))
                .rounded(px(12.0))
                .hover(|s| s.bg(tok(|t| fade(t.card_text, 0.05))))
                .hide_if(move || !empty())
                .on_press(move || crate::settings::open_widget_page(cx, "shortcuts"))
                .child(label("+").w(px(16.0)).text_size(px(18.0)).text_center().opacity(0.8))
                .child(label("Pin apps").text_size(px(13.0)).font_weight(FontWeight::MEDIUM).opacity(move || 1.0 - ramp(progress(), 0.0, 0.3))),
        )
        // Up to 4 × 4 slots; each reads the settings, so rows and columns follow config.toml.
        .children((0..16).map(slot).map(IntoElement::into_element).collect::<Vec<_>>())
}
