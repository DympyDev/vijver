//! `vijver/ui`: Vijver's own components for third-party widgets, written in Rust and
//! imported from TSX (`import { StepButton } from "vijver/ui"`) with generated types.
//! They run in each widget's engine and read Vijver's tokens through NSH's theme
//! (`widgets.rs` hands every widget the current theme as overrides), so a widget
//! made of them looks like the built-in cards under every theme.

use nsh_base::theme;
use crate::ui::HideIf;
use nsh_core::element::input;
use nsh_core::prelude::*;


fn token(name: &'static str) -> impl Fn() -> AdaptiveColor + 'static {
    move || theme().color(name).unwrap_or(AdaptiveColor::TRANSPARENT)
}

/// Props of [`StepButton`].
#[derive(Clone, PartialEq, Props)]
pub struct StepButtonProps {
    /// The character it shows (`+`, `−`, `↺`).
    pub glyph: Prop<SharedString>,
    /// Drawn as the card's selected control (the primary action). Off by default.
    #[prop(default = false)]
    pub selected: Prop<bool>,
}

/// What [`StepButton`] reports.
#[derive(Event)]
pub enum StepButtonEvent {
    /// It was pressed.
    Press,
}

/// A round card control, as the sidebar's own: 28 px, rounded by the theme's
/// `control-roundness`, hover and selected fills from the card tokens.
#[component]
pub fn StepButton(props: StepButtonProps, cx: Scope<StepButtonEvent>) -> impl IntoElement {
    let selected = props.selected.clone();
    view()
        .w(px(28.0))
        .h(px(28.0))
        .items_center()
        .justify_center()
        .rounded(move || px(14.0 * theme().number("control-roundness").unwrap_or(1.0)))
        .bg(move || if selected.get() { token("card-control-selected")() } else { token("card-control")() })
        .transition_colors()
        .hover(|s| s.bg(token("card-control-hover")))
        .on_press(move || cx.emit(StepButtonEvent::Press))
        .child(
            text(move || props.glyph.get())
                .text_size(px(16.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(token("card-text")),
        )
}

/// Props of [`Meter`].
#[derive(Clone, PartialEq, Props)]
pub struct MeterProps {
    /// 0 to 1.
    pub value: Prop<f32>,
    /// A status token for the fill: `good`, `warning`, `caution`, `danger`, `special`;
    /// the accent otherwise.
    #[prop(default = SharedString::from(""))]
    pub status: Prop<SharedString>,
}

/// A 4 px level bar in the theme's colours (battery, quota, progress).
#[component]
pub fn Meter(props: MeterProps) -> impl IntoElement {
    let status = props.status.clone();
    view()
        .h(px(4.0))
        .rounded(px(2.0))
        .overflow_hidden()
        .bg(move || theme().color("card-text").map(|c| c.opacity(0.15)).unwrap_or(AdaptiveColor::TRANSPARENT))
        .child(
            view()
                .h(px(4.0))
                .w(move || DefiniteLength::Fraction(nsh_core::geometry::Percentage(props.value.get().clamp(0.0, 1.0))))
                .bg(move || {
                    let s = status.get();
                    let name = match s.as_ref() {
                        "good" => "status-good",
                        "warning" => "status-warning",
                        "caution" => "status-caution",
                        "danger" => "status-danger",
                        "special" => "status-special",
                        _ => "accent",
                    };
                    theme().color(name).unwrap_or(AdaptiveColor::TRANSPARENT)
                }),
        )
}

/// A theme font family (`font`, `font-display`, `font-clock`), Segoe UI if the theme
/// has none.
fn family(name: &'static str) -> impl Fn() -> SharedString + 'static {
    move || SharedString::from(theme().font(name).map(|f| f.to_string()).unwrap_or_else(|| "Segoe UI".into()))
}

/// The status token for a `status` prop (`good`, `warning`, `caution`, `danger`,
/// `special`), if it names one.
fn status_token(status: &str) -> Option<&'static str> {
    match status {
        "good" => Some("status-good"),
        "warning" => Some("status-warning"),
        "caution" => Some("status-caution"),
        "danger" => Some("status-danger"),
        "special" => Some("status-special"),
        _ => None,
    }
}

/// Props of [`Label`].
#[derive(Clone, PartialEq, Props)]
pub struct LabelProps {
    /// What it says.
    pub text: Prop<SharedString>,
    /// `title` (13 px, medium: a row's or a section's name), `body` (12 px), `caption`
    /// (11 px, faint: a heading above a value, a note) or `value` (28 px in the clock
    /// font: the number a widget is about). `body` by default.
    #[prop(default = SharedString::from("body"))]
    pub variant: Prop<SharedString>,
    /// Lines it may take before it ends in an ellipsis (1 by default); 0 for as many as
    /// it needs.
    #[prop(default = 1.0)]
    pub lines: Prop<f32>,
    /// Coloured as a status (`good`, `warning`, `caution`, `danger`, `special`) instead
    /// of the card's text: an error line, a "running" note. None by default.
    #[prop(default = SharedString::from(""))]
    pub status: Prop<SharedString>,
}

/// Text in the sidebar's type scale and the theme's fonts and colours, as the
/// built-in cards set it.
#[component]
pub fn Label(props: LabelProps) -> impl IntoElement {
    let variant = props.variant.clone();
    let size = {
        let v = variant.clone();
        move || match v.get().as_ref() {
            "title" => 13.0,
            "caption" => 11.0,
            "value" => 28.0,
            _ => 12.0,
        }
    };
    let weight = {
        let v = variant.clone();
        // Fixed when it's made: a weight doesn't follow a signal.
        move || if v.get_untracked().as_ref() == "title" { FontWeight::MEDIUM } else { FontWeight::NORMAL }
    };
    let font = {
        let v = variant.clone();
        move || if v.get().as_ref() == "value" { family("font-clock")() } else { family("font")() }
    };
    let faint = {
        let (v, s) = (variant.clone(), props.status.clone());
        move || v.get().as_ref() == "caption" && status_token(&s.get()).is_none()
    };
    let status = props.status.clone();
    let lines = props.lines.clone();
    text(move || props.text.get())
        .text_size(move || px(size()))
        .font_weight(weight())
        .font_family(font)
        .number_of_lines(move || lines.get().max(0.0) as u32)
        .opacity(move || if faint() { 0.55f32 } else { 1.0 })
        .text_color(move || {
            let name = status_token(&status.get()).unwrap_or("card-text");
            theme().color(name).unwrap_or(AdaptiveColor::TRANSPARENT)
        })
}

/// Props of [`Row`].
#[derive(Clone, PartialEq, Props)]
pub struct RowProps {
    /// Its name, on the left.
    pub title: Prop<SharedString>,
    /// A short value on the right (a size, a time, a state); none by default.
    #[prop(default = SharedString::from(""))]
    pub detail: Prop<SharedString>,
    /// A dot before the title in a status colour (`good`, `warning`, `caution`,
    /// `danger`, `special`): a container running, a job failed. None by default.
    #[prop(default = SharedString::from(""))]
    pub status: Prop<SharedString>,
    /// Drawn as the selected row (the one in use). Off by default.
    #[prop(default = false)]
    pub selected: Prop<bool>,
}

/// What [`Row`] reports.
#[derive(Event)]
pub enum RowEvent {
    /// It was pressed.
    Press,
}

/// A 28 px list row, as the sidebar's own lists (Profiles, Docker): a title, an
/// optional detail and status dot, the card's hover and selected fills.
#[component]
pub fn Row(props: RowProps, cx: Scope<RowEvent>) -> impl IntoElement {
    let selected = props.selected.clone();
    let status = props.status.clone();
    let has_status = {
        let s = props.status.clone();
        move || status_token(&s.get()).is_some()
    };
    let detail = props.detail.clone();
    let has_detail = {
        let d = props.detail.clone();
        move || !d.get().is_empty()
    };
    view()
        .h(px(28.0))
        .px(px(8.0))
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .rounded(move || px(theme().number("card-radius").unwrap_or(16.0).min(10.0) * 0.6))
        .bg(move || if selected.get() { token("card-control-selected")() } else { token("card-control")() })
        .transition_colors()
        .hover(|s| s.bg(token("card-control-hover")))
        .on_press(move || cx.emit(RowEvent::Press))
        .child(
            view()
                .w(px(6.0))
                .h(px(6.0))
                .rounded(px(3.0))
                .bg(move || status_token(&status.get()).and_then(|n| theme().color(n)).unwrap_or(AdaptiveColor::TRANSPARENT))
                .hide_if(move || !has_status()),
        )
        .child(
            text(move || props.title.get())
                .flex_1()
                .text_size(px(13.0))
                .font_family(family("font"))
                .number_of_lines(1u32)
                .text_color(token("card-text")),
        )
        .child(
            text(move || detail.get())
                .text_size(px(12.0))
                .font_family(family("font"))
                .number_of_lines(1u32)
                .opacity(0.55f32)
                .text_color(token("card-text"))
                .hide_if(move || !has_detail()),
        )
}

/// Props of [`Toggle`].
#[derive(Clone, PartialEq, Props)]
pub struct ToggleProps {
    /// On or off.
    pub value: Prop<bool>,
}

/// What [`Toggle`] reports.
#[derive(Event)]
pub enum ToggleEvent {
    /// It was pressed: the value it asks to change to.
    Change(bool),
}

/// Vijver's switch (Pond's: a dash that turns into a bar as it slides across), sized
/// for a card: 44 × 24, the knob in the theme's `toggle-on` and `toggle-off` colours.
/// It shows `value`; set it from `onChange`.
#[component]
pub fn Toggle(props: ToggleProps, cx: Scope<ToggleEvent>) -> impl IntoElement {
    let value = props.value.clone();
    let on = move || value.get();
    let roundness = || theme().number("control-roundness").unwrap_or(1.0);
    let knob = move || {
        let name = if on() { "toggle-on" } else { "toggle-off" };
        theme().color(name).unwrap_or(AdaptiveColor::TRANSPARENT)
    };
    view()
        .w(px(44.0))
        .h(px(24.0))
        .rounded(move || px(12.0 * roundness()))
        .bg(move || theme().color("card-text").map(|c| c.opacity(0.1)).unwrap_or(AdaptiveColor::TRANSPARENT))
        .transition_colors()
        .hover(|s| s.bg(move || theme().color("card-text").map(|c| c.opacity(0.16)).unwrap_or(AdaptiveColor::TRANSPARENT)))
        .on_press(move || cx.emit(ToggleEvent::Change(!on())))
        .child(
            view()
                .absolute()
                .left(px(2.0))
                .top(px(2.0))
                .w(px(20.0))
                .h(px(20.0))
                .rounded(move || px(10.0 * roundness()))
                .items_center()
                .justify_center()
                .pointer_events(PointerEvents::None)
                .bg(knob)
                .translate_x(move || px(if on() { 20.0 } else { 0.0 }))
                .rotate(move || nsh_core::geometry::deg(if on() { 90.0 } else { 0.0 }))
                .transition_all()
                .duration(200.0)
                .child(view().w(px(10.0)).h(px(3.0)).rounded(px(1.5)).bg(move || {
                    theme().color(if on() { "toggle-on-mark" } else { "toggle-off-mark" }).unwrap_or(AdaptiveColor::TRANSPARENT)
                })),
        )
}

/// A theme colour as a plain colour, for the text field's caret and placeholder (the
/// theme sets one value for light and dark).
fn hsla(name: &'static str, opacity: f32) -> impl Fn() -> Hsla + 'static {
    move || theme().color(name).map(|c| c.opacity(opacity).dark).unwrap_or_default()
}

/// Props of [`Field`].
#[derive(Clone, PartialEq, Props)]
pub struct FieldProps {
    /// The text in it. Keep it in a signal and set it from `onChange`.
    #[prop(default = SharedString::from(""))]
    pub value: Prop<SharedString>,
    /// Shown faint while it's empty. None by default.
    #[prop(default = SharedString::from(""))]
    pub placeholder: Prop<SharedString>,
}

/// What [`Field`] reports.
#[derive(Event)]
pub enum FieldEvent {
    /// The text changed (every keystroke): the text now.
    Change(SharedString),
    /// Enter was pressed: the text.
    Submit(SharedString),
}

/// A 28 px text field on a faint fill of the card's text colour, in the theme's font, with the accent
/// as its caret: a search, a name, a note. While it has the keyboard the sidebar takes
/// the focus, and gives it back to the window you came from afterwards.
#[component]
pub fn Field(props: FieldProps, cx: Scope<FieldEvent>) -> impl IntoElement {
    let (value, placeholder) = (props.value.clone(), props.placeholder.clone());
    view()
        .h(px(28.0))
        .rounded(move || px(theme().number("card-radius").unwrap_or(16.0).min(10.0) * 0.6))
        .bg(move || theme().color("card-text").map(|c| c.opacity(0.08)).unwrap_or(AdaptiveColor::TRANSPARENT))
        .transition_colors()
        .hover(|s| s.bg(move || theme().color("card-text").map(|c| c.opacity(0.12)).unwrap_or(AdaptiveColor::TRANSPARENT)))
        .child(
            input()
                .absolute()
                .inset_0()
                .px(px(8.0))
                .value(move || value.get().to_string())
                .placeholder(move || placeholder.get().to_string())
                .placeholder_color(hsla("card-text", 0.4))
                .caret_color(hsla("accent", 1.0))
                .font_family(family("font"))
                .text_size(px(12.0))
                .text_color(token("card-text"))
                .on_change(move |v: &str| cx.emit(FieldEvent::Change(SharedString::from(v.to_string()))))
                .on_submit(move |v: &str| cx.emit(FieldEvent::Submit(SharedString::from(v.to_string())))),
        )
}

/// Props of [`Segmented`].
#[derive(Clone, PartialEq, Props)]
pub struct SegmentedProps {
    /// The options, as they read; each is also its value.
    pub options: Prop<Vec<SharedString>>,
    /// The option that's picked. Keep it in a signal and set it from `onChange`.
    pub value: Prop<SharedString>,
}

/// What [`Segmented`] reports.
#[derive(Event)]
pub enum SegmentedEvent {
    /// An option was picked: the option.
    Change(SharedString),
}

/// One of a few options as a row of segments that share its width, the picked one in
/// the accent (as Settings' choices): a mode, a range, a view. Give it a `width` to
/// keep it small. The arrow keys move between the options once it has the keyboard.
#[component]
pub fn Segmented(props: SegmentedProps, cx: Scope<SegmentedEvent>) -> impl IntoElement {
    use nsh_base::{toggle, toggle_group};
    let roundness = || theme().number("control-roundness").unwrap_or(1.0);
    let (options, value) = (props.options.clone(), props.value.clone());
    let segments = move || {
        options
            .get()
            .into_iter()
            .map(|option| {
                let (v1, v2, v3) = (value.clone(), value.clone(), value.clone());
                let (o1, o2, o3, o4) = (option.clone(), option.clone(), option.clone(), option.clone());
                toggle()
                    .flex_grow(1.0)
                    .h(px(24.0))
                    .px(px(6.0))
                    .items_center()
                    .justify_center()
                    .rounded(move || px(6.0 * roundness()))
                    .pressed(move || v1.get() == o1)
                    // Picking the option that's on asks to turn it off: it stays.
                    .on_change(move |pressed: &bool| {
                        if *pressed {
                            cx.emit(SegmentedEvent::Change(o2.clone()));
                        }
                    })
                    .bg(move || if v2.get() == o3 { token("accent")() } else { AdaptiveColor::TRANSPARENT })
                    .transition_colors()
                    .hover(|s| s.opacity(0.9))
                    .child(
                        text(o4.clone())
                            .flex_shrink(1.0)
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .font_family(family("font"))
                            .number_of_lines(1u32)
                            .pointer_events(PointerEvents::None)
                            .text_color(move || if v3.get() == o4 { token("on-accent")() } else { token("card-text")() }),
                    )
                    .into_element()
            })
            .collect::<Vec<_>>()
    };
    toggle_group().axis(Some(nsh_core::geometry::Axis::Horizontal)).child(
        view()
            .flex_row()
            .gap(px(2.0))
            .p(px(2.0))
            .rounded(move || px(8.0 * roundness()))
            .bg(move || theme().color("card-text").map(|c| c.opacity(0.08)).unwrap_or(AdaptiveColor::TRANSPARENT))
            .child(nsh_core::element::dynamic(segments)),
    )
}

/// Props of [`Tile`].
#[derive(Clone, PartialEq, Props)]
pub struct TileProps {
    /// The character it shows (`⏻`, `☀`, a letter).
    pub glyph: Prop<SharedString>,
    /// On: filled with the accent. Off by default.
    #[prop(default = false)]
    pub on: Prop<bool>,
    /// What it is, in a tooltip on hover ("Night light"). None by default.
    #[prop(default = SharedString::from(""))]
    pub title: Prop<SharedString>,
}

/// What [`Tile`] reports.
#[derive(Event)]
pub enum TileEvent {
    /// It was pressed.
    Press,
}

/// A 28 px round tile, as the Quick toggles widget's: outlined while off, filled with
/// the accent while on. Put several in a row (`flexDirection: "row"`, `gap: 8`) for a
/// strip of switches or shortcuts; four fit across a card.
#[component]
pub fn Tile(props: TileProps, cx: Scope<TileEvent>) -> impl IntoElement {
    let roundness = || theme().number("control-roundness").unwrap_or(1.0);
    let (on1, on2, on3, on4) = (props.on.clone(), props.on.clone(), props.on.clone(), props.on.clone());
    let title = props.title.clone();
    let tile = view()
        .w(px(28.0))
        .h(px(28.0))
        .items_center()
        .justify_center()
        .rounded(move || px(14.0 * roundness()))
        .border_1()
        .border_color(move || if on1.get() { token("accent")() } else { token("card-outline")() })
        .bg(move || if on2.get() { token("accent")() } else { AdaptiveColor::TRANSPARENT })
        .transition_colors()
        .hover(move |s| if on3.get() { s.opacity(0.9) } else { s.bg(token("card-control-hover")) })
        .on_press(move || cx.emit(TileEvent::Press))
        .child(
            text(move || props.glyph.get())
                .text_size(px(13.0))
                .font_family(family("font"))
                .pointer_events(PointerEvents::None)
                .text_color(move || if on4.get() { token("on-accent")() } else { token("card-text")() }),
        );
    if title.get_untracked().is_empty() {
        return tile;
    }
    tile.tooltip(
        view()
            .px(px(10.0))
            .py(px(6.0))
            .rounded(px(8.0))
            .bg(token("card-fill"))
            .border_1()
            .border_color(token("card-outline"))
            .child(text(move || title.get()).text_size(px(12.0)).font_family(family("font")).text_color(token("card-text")))
            .into_element(),
    )
}

/// The site's `vijver/ui` reference (site/src/data/vijver-ui.json): each component's
/// description, props and events as the specs give them, the same source as the
/// TypeScript declarations (`vijver widget types`). The test fails when the file is
/// out of date; `VIJVER_WRITE_UI=1 cargo test ui_reference` writes it again.
#[cfg(test)]
mod reference {
    use serde_json::{Value, json};

    /// One doc comment as one paragraph (the specs keep the source's line breaks).
    fn paragraph(doc: &str) -> String {
        doc.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    fn reference() -> Value {
        let components: Vec<Value> = crate::registry()
            .specs()
            .iter()
            .map(|c| {
                json!({
                    "name": c.export,
                    "doc": paragraph(c.doc),
                    "props": c.props.iter().map(|p| json!({
                        "name": p.name,
                        "type": p.ts,
                        "optional": p.optional,
                        "doc": paragraph(p.doc),
                    })).collect::<Vec<_>>(),
                    "events": c.events.iter().map(|e| {
                        let mut name = String::from("on");
                        let mut chars = e.name.chars();
                        name.extend(chars.next().map(|f| f.to_ascii_uppercase()));
                        name.push_str(chars.as_str());
                        json!({
                            "name": name,
                            "type": if e.data == "void" { "() => void".to_string() } else { format!("({}: {}) => void", e.arg, e.data) },
                            "doc": paragraph(e.doc),
                        })
                    }).collect::<Vec<_>>(),
                })
            })
            .collect();
        json!({
            "note": "Written by app/src/widget_ui.rs (VIJVER_WRITE_UI=1 cargo test ui_reference). Don't edit.",
            "components": components,
        })
    }

    #[test]
    fn ui_reference_is_current() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../site/src/data/vijver-ui.json");
        let now = serde_json::to_string_pretty(&reference()).unwrap() + "\n";
        if std::env::var_os("VIJVER_WRITE_UI").is_some() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, &now).unwrap();
            return;
        }
        let saved = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
        assert!(saved == now, "site/src/data/vijver-ui.json is out of date: run `VIJVER_WRITE_UI=1 cargo test ui_reference` in app/");
    }
}
