//! Settings → Displays. The diagram uses desktop points including negative origins.
use super::controls::*;
use crate::{config::Config, displays::{key, Edge}, hub, ui::*};
use nsh_core::element::desktop::displays;
use nsh_core::prelude::*;

fn save(id: u64, field: &'static str, value: toml_edit::Item) {
    std::thread::spawn(move || {
        let path = format!("displays.monitors.{}.{field}", key(id));
        if let Err(e) = crate::config::set_value(&path, value) { log::warn!("display: {e}"); }
    });
}

fn options(values: &[(&str, &str)]) -> Vec<(String, String)> {
    values.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn edge_name(edge: Option<Edge>) -> String {
    match edge { None => "", Some(Edge::Left) => "left", Some(Edge::Right) => "right" }.into()
}

type ConfigSignal = ReadSignal<Option<Config>>;

fn controls(id: u64, config: ConfigSignal) -> View {
    let monitor = move || config.with(|c| c.as_ref().map(|c| c.displays.monitor(id)).unwrap_or_default());
    view().gap(px(4.0))
        .child(row(control_row("Sidebar", "", choice(options(&[("", "Default"), ("on", "Show"), ("off", "Hide")]),
            move || match monitor().visible { None => "", Some(true) => "on", Some(false) => "off" }.into(),
            move |v| save(id, "visible", if v.is_empty() { toml_edit::Item::None } else { toml_edit::value(v == "on") })))))
        .child(row(control_row("Position", "", choice(options(&[("", "Default"), ("left", "Left"), ("right", "Right")]),
            move || edge_name(monitor().edge), move |v| save(id, "edge", if v.is_empty() { toml_edit::Item::None } else { toml_edit::value(v) })))))
}

pub fn page(initial: u64) -> View {
    let config = hub::subscribe::<Config>("config");
    let selected = signal(initial);
    let monitors = move || {
        let screens = displays();
        let left = screens.iter().map(|d| d.bounds.origin.x.0).fold(0., f32::min);
        let top = screens.iter().map(|d| d.bounds.origin.y.0).fold(0., f32::min);
        let w = screens.iter().map(|d| d.bounds.origin.x.0 + d.bounds.size.width.0).fold(0., f32::max) - left;
        let h = screens.iter().map(|d| d.bounds.origin.y.0 + d.bounds.size.height.0).fold(0., f32::max) - top;
        let scale = (480. / w.max(1.)).min(124. / h.max(1.));
        screens.into_iter().enumerate().map(|(i,d)| {
            let b = d.bounds;
            let rect = [(520.-w*scale)/2. + (b.origin.x.0-left)*scale, (136.-h*scale)/2. + (b.origin.y.0-top)*scale,
                b.size.width.0*scale, b.size.height.0*scale];
            (d.id.0, i+1, rect, format!("{} · {}{} · {}%", i+1, d.name, if d.primary { " (main)" } else { "" }, (d.scale_factor*100.).round()))
        }).collect::<Vec<_>>()
    };
    let current = move || {
        let list = monitors();
        list.iter().find(|m| m.0 == selected.get()).or(list.first()).cloned()
    };
    view().px(px(30.0)).gap(px(6.0))
        .child(row(control_row("Default position", "", choice(options(&[("left", "Left"), ("right", "Right")]),
            move || edge_name(Some(config.get().unwrap_or_default().displays.edge)),
            |v| { std::thread::spawn(move || { let _ = crate::config::set_string("displays.edge", &v); }); }))))
        .child(heading("Select a display"))
        .child(view().w(px(520.)).h(px(136.)).child(each(monitors, |m| m.0, move |m, _| {
            let id = m.get_untracked().0;
            let active = move || current().is_some_and(|s| s.0 == id);
            view().absolute().left(move || px(m.get().2[0])).top(move || px(m.get().2[1]))
                .w(move || px((m.get().2[2]-4.).max(1.))).h(move || px((m.get().2[3]-4.).max(1.)))
                .rounded(px(9.)).justify_center().items_center()
                .role(AccessibilityRole::Button).label(m.get_untracked().3).focusable(true)
                .focus_visible(|s| s.border_2().border_color(tok(|t| t.text)))
                .bg(move || if active() { theme().accent } else { fade(theme().text, 0.12) })
                .on_press(move || selected.set(id))
                .child(ui(move || SharedString::from(m.get().1.to_string()), 20.)
                    .text_color(move || if active() { theme().on_accent } else { theme().text }))
        })))
        .child(ui(move || SharedString::from(current().map(|m| m.3).unwrap_or_default()), 15.))
        .child(each(move || current().map(|m| m.0).into_iter().collect::<Vec<_>>(), |id| *id, move |id, _| controls(id.get_untracked(), config)))
        .child(ui("If every sidebar is hidden, the main display keeps one available.", 12.).opacity(0.7))
}
