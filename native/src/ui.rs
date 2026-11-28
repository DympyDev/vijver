//! Vijver's own UI vocabulary on top of NSH: the theme signal, cards, icons and
//! Pond's motion. Cards (and, later, third-party widgets) build from these, so
//! every surface follows the theme without per-card styling.

use std::cell::Cell;
use std::time::Duration;

use nsh_core::prelude::*;

use crate::theme::{self, Theme};
use nsh_core::{TouchEvent, TouchPhase};

// ---------- theme ----------

thread_local! {
    static THEME: Cell<Option<Signal<Theme>>> = const { Cell::new(None) };
    static PROGRESS: Cell<Option<Signal<f32>>> = const { Cell::new(None) };
}

/// Install the theme signal (once, in the app root) and keep it following
/// `config.toml`'s `theme` and the themes folder.
pub fn install_theme(id: &str) -> Signal<Theme> {
    let t = signal(theme::load(id));
    THEME.with(|c| c.set(Some(t)));
    t
}

/// The current theme; reading it inside a binding subscribes the binding.
pub fn theme() -> Theme {
    THEME.with(|c| c.get()).expect("theme installed").get()
}

/// Show `t` everywhere (the theme editor's preview, a saved theme reloaded).
pub fn set_theme(t: Theme) {
    if let Some(s) = THEME.with(|c| c.get()) {
        s.set(t);
    }
}

/// One token, as a reactive closure for a style setter.
pub fn tok<T: 'static>(f: impl Fn(&Theme) -> T + 'static) -> impl Fn() -> T + 'static {
    move || f(&theme())
}

// ---------- collapse (Pond Motion.qml) ----------

/// Collapse progress: 0 expanded, 1 collapsed (shared by every sidebar).
pub fn progress() -> f32 {
    PROGRESS.with(|c| c.get()).map(|p| p.get()).unwrap_or(0.0)
}

pub fn progress_signal() -> Option<Signal<f32>> {
    PROGRESS.with(|c| c.get())
}

pub fn install_progress(collapsed: bool) -> Signal<f32> {
    let p = signal(if collapsed { 1.0 } else { 0.0 });
    PROGRESS.with(|c| c.set(Some(p)));
    p
}

/// Animate `p` to `to` over Pond's 300 ms with bezier (0.2, 0, 0, 1).
/// NSH animates paint properties natively but not layout, so the collapse is a
/// per-frame progress the cards lay out from (as the Svelte cards do).
pub fn animate_progress(p: Signal<f32>, to: f32) {
    let from = p.get_untracked();
    if (from - to).abs() < f32::EPSILON {
        return;
    }
    let start = std::time::Instant::now();
    let total = 300.0 * (from - to).abs();
    let handle: std::rc::Rc<Cell<Option<Spawned<()>>>> = Default::default();
    let h = handle.clone();
    let task = set_interval(Duration::from_millis(16), move || {
        let t = (start.elapsed().as_secs_f32() * 1000.0 / total).min(1.0);
        p.set(from + (to - from) * ease(t));
        if t >= 1.0 {
            if let Some(task) = h.take() {
                task.cancel();
            }
        }
    });
    handle.set(Some(task));
}

/// cubic-bezier(0.2, 0, 0, 1).
fn ease(p: f32) -> f32 {
    let (x1, y1, x2, y2) = (0.2f32, 0.0f32, 0.0f32, 1.0f32);
    let bez = |a: f32, b: f32, t: f32| 3.0 * a * t * (1.0 - t).powi(2) + 3.0 * b * t * t * (1.0 - t) + t.powi(3);
    let (mut lo, mut hi, mut t) = (0.0f32, 1.0f32, p);
    for _ in 0..24 {
        t = (lo + hi) / 2.0;
        if bez(x1, x2, t) < p { lo = t } else { hi = t }
    }
    bez(y1, y2, t)
}

pub fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}
pub fn lerp(from: f32, to: f32, p: f32) -> f32 {
    from + (to - from) * clamp01(p)
}
pub fn ramp(p: f32, start: f32, end: f32) -> f32 {
    clamp01((p - start) / (end - start))
}
/// Collapse runs in two stages: widths shrink first, then heights change.
pub fn collapse_width(p: f32) -> f32 {
    ramp(p, 0.0, 0.56)
}
pub fn collapse_height(p: f32) -> f32 {
    ramp(p, 0.56, 1.0)
}

pub const OUTER_MARGIN: f32 = 10.0;
pub const CARD_EXPANDED: f32 = 156.0;
pub const CARD_COLLAPSED: f32 = 48.0;
pub const CARD_GAP: f32 = 6.0;

pub fn card_width() -> f32 {
    lerp(CARD_EXPANDED, CARD_COLLAPSED, collapse_width(progress()))
}

// ---------- building blocks ----------

/// Pond's Card.qml: the theme's card fill (with a sheen on glass themes), a 1px
/// outline, rounded by `card-radius`. Width follows the collapse.
pub fn card() -> View {
    card_unclipped().overflow_hidden()
}

/// [`card`] that lets its content reach outside it (the minimap's workspace numbers sit
/// in the gutter by the screen edge, as Pond's do).
pub fn card_unclipped() -> View {
    let mut card = view()
        // The space above it is its own, so a card that hides itself (media with nothing
        // playing, installs with nothing installing) leaves no gap behind; the stacks
        // take one gap back at their top.
        .mt(px(CARD_GAP))
        .w(move || px(card_width()))
        .flex_shrink_0()
        .rounded(move || px(theme().card_radius))
        .bg(tok(|t| t.card_fill))
        .border_1()
        .border_color(tok(|t| t.card_outline))
        .transition_colors()
        .hover(|s| s.bg(tok(|t| t.card_hover_fill)))
        .group();
    // Glass: the system's blur of whatever is behind the sidebar, under the card's own
    // box and corners (NSH's host backdrop brush; it keeps drawing although the sidebar
    // never takes the focus). The Tauri app can't blur the windows behind, so there
    // `card-backdrop: "none"` shows them sharp; `"wallpaper"` (below) is Pond's look.
    card = card.windows_backdrop(move || {
        let t = theme();
        (t.glass && !t.card_backdrop).then(nsh_core::WindowsBackdrop::default)
    });
    if let Some(crate::backdrop::Backdrop(strip)) = use_context::<crate::backdrop::Backdrop>() {
        // Glass over the wallpaper: the sidebar's strip, placed so the part behind this
        // card shows (CSS's `background-attachment: fixed`), under the card's tint.
        let layer = element_ref();
        let at = signal((0.0f32, 0.0f32));
        let measure = {
            let layer = layer.clone();
            move || {
                let layer = layer.clone();
                spawn(async move {
                    if let Some(m) = layer.measure().await {
                        at.set((m.page.x.0, m.page.y.0));
                    }
                });
            }
        };
        let on = move || {
            let t = theme();
            t.glass && t.card_backdrop && strip.with(|s| s.is_some())
        };
        let measure2 = measure.clone();
        // A new strip (the sidebar moved, a screen changed): place it again.
        effect(move || {
            if strip.with(|s| s.is_some()) {
                measure2();
            }
        });
        card = card.on_layout(move |_: &Bounds<Points>| measure()).child(
            view()
                .absolute()
                .inset_0()
                .rounded(move || px((theme().card_radius - 1.0).max(0.0)))
                .overflow_hidden()
                .pointer_events(PointerEvents::None)
                .element_ref(&layer)
                .hide_if(move || !on())
                // Made once there's a strip (an image without a source only warns).
                .child(when(
                    move || strip.with(|s| s.is_some()),
                    move || {
                        image(move || SharedString::from(strip.with(|s| s.as_ref().map(|s| s.url.clone()).unwrap_or_default())))
                            .absolute()
                            .left(move || px(-at.get().0))
                            .top(move || px(-at.get().1))
                            .w(move || px(strip.with(|s| s.as_ref().map_or(0.0, |s| s.w))))
                            .h(move || px(strip.with(|s| s.as_ref().map_or(0.0, |s| s.h))))
                    },
                ))
                .child(view().absolute().inset_0().bg(tok(|t| t.card_fill)).transition_colors().group_hover(|s| s.bg(tok(|t| t.card_hover_fill)))),
        );
    }
    card.child(
            // The sheen: a light diagonal highlight (glass themes).
            view()
                .absolute()
                .inset_0()
                // Rounded itself, for a card that doesn't clip.
                .rounded(move || px((theme().card_radius - 1.0).max(0.0)))
                .pointer_events(PointerEvents::None)
                .bg_linear_to_br()
                .gradient_from(tok(|t| Rgba { r: 1.0, g: 1.0, b: 1.0, a: if t.glass { t.card_sheen * 0.16 } else { 0.0 } }))
                .gradient_to(Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.0 }),
        )
}

/// A Pond icon (white SVG) tinted with `color`.
pub fn icon(name: &str, size: f32, color: impl IntoReactive<AdaptiveColor>) -> nsh_core::element::Image {
    image(icon_path(name)).w(px(size)).h(px(size)).tint_color(color)
}

/// A Pond icon as a `data:` URL: compiled in, so a release build needs no files
/// next to it and no `fs` grant.
pub fn icon_path(name: &str) -> String {
    use base64::Engine;
    const ICONS: [(&str, &str); 71] = [
        ("screenshot-close", include_str!("../assets/icons/screenshot-close.svg")),
        ("screenshot-copy", include_str!("../assets/icons/screenshot-copy.svg")),
        ("stopwatch-reset", include_str!("../assets/icons/stopwatch-reset.svg")),
        ("stopwatch-start", include_str!("../assets/icons/stopwatch-start.svg")),
        ("stopwatch-pause", include_str!("../assets/icons/stopwatch-pause.svg")),
        ("stopwatch-cancel", include_str!("../assets/icons/stopwatch-cancel.svg")),
        ("balanced", include_str!("../assets/icons/balanced.svg")),
        ("balanced-active", include_str!("../assets/icons/balanced-active.svg")),
        ("battery-plus", include_str!("../assets/icons/battery-plus.svg")),
        ("eco", include_str!("../assets/icons/eco.svg")),
        ("eco-active", include_str!("../assets/icons/eco-active.svg")),
        ("performance", include_str!("../assets/icons/performance.svg")),
        ("performance-active", include_str!("../assets/icons/performance-active.svg")),
        ("add", include_str!("../assets/icons/add.svg")),
        ("lock", include_str!("../assets/icons/lock.svg")),
        ("signal-1", include_str!("../assets/icons/signal-1.svg")),
        ("signal-2", include_str!("../assets/icons/signal-2.svg")),
        ("ethernet-no-internet", include_str!("../assets/icons/ethernet-no-internet.svg")),
        ("no-internet", include_str!("../assets/icons/no-internet.svg")),
        ("wifi", include_str!("../assets/icons/wifi.svg")),
        ("search", include_str!("../assets/icons/search.svg")),
        ("session-appearance", include_str!("../assets/icons/session-appearance.svg")),
        ("session-sidebar", include_str!("../assets/icons/session-sidebar.svg")),
        ("session-lock", include_str!("../assets/icons/session-lock.svg")),
        ("session-power", include_str!("../assets/icons/session-power.svg")),
        ("session-restart", include_str!("../assets/icons/session-restart.svg")),
        ("session-sleep", include_str!("../assets/icons/session-sleep.svg")),
        ("session-system", include_str!("../assets/icons/session-system.svg")),
        ("install-check", include_str!("../assets/icons/install-check.svg")),
        ("install-cross", include_str!("../assets/icons/install-cross.svg")),
        ("accordion-chevron", include_str!("../assets/icons/accordion-chevron.svg")),
        ("settings-bluetooth", include_str!("../assets/icons/settings-bluetooth.svg")),
        ("settings-information", include_str!("../assets/icons/settings-information.svg")),
        ("updates-available", include_str!("../assets/icons/updates-available.svg")),
        ("updates-complete", include_str!("../assets/icons/updates-complete.svg")),
        ("updates-restart", include_str!("../assets/icons/updates-restart.svg")),
        ("bell", include_str!("../assets/icons/bell.svg")),
        ("brightness", include_str!("../assets/icons/brightness.svg")),
        ("bt-bluetooth", include_str!("../assets/icons/bt-bluetooth.svg")),
        ("bt-search", include_str!("../assets/icons/bt-search.svg")),
        ("bt-info", include_str!("../assets/icons/bt-info.svg")),
        ("bt-check", include_str!("../assets/icons/bt-check.svg")),
        ("bt-failed", include_str!("../assets/icons/bt-failed.svg")),
        ("bt-connecting-1", include_str!("../assets/icons/bt-connecting-1.svg")),
        ("bt-connecting-2", include_str!("../assets/icons/bt-connecting-2.svg")),
        ("bt-searching-1", include_str!("../assets/icons/bt-searching-1.svg")),
        ("bt-searching-2", include_str!("../assets/icons/bt-searching-2.svg")),
        ("bt-headphone", include_str!("../assets/icons/bt-headphone.svg")),
        ("bt-speaker", include_str!("../assets/icons/bt-speaker.svg")),
        ("bt-keyboard", include_str!("../assets/icons/bt-keyboard.svg")),
        ("bt-mouse", include_str!("../assets/icons/bt-mouse.svg")),
        ("bt-phone", include_str!("../assets/icons/bt-phone.svg")),
        ("check", include_str!("../assets/icons/check.svg")),
        ("close", include_str!("../assets/icons/close.svg")),
        ("chevron-down", include_str!("../assets/icons/chevron-down.svg")),
        ("chevron-up", include_str!("../assets/icons/chevron-up.svg")),
        ("return", include_str!("../assets/icons/return.svg")),
        ("bolt", include_str!("../assets/icons/bolt.svg")),
        ("collapse", include_str!("../assets/icons/collapse.svg")),
        ("disconnected", include_str!("../assets/icons/disconnected.svg")),
        ("ethernet", include_str!("../assets/icons/ethernet.svg")),
        ("next", include_str!("../assets/icons/next.svg")),
        ("outline", include_str!("../assets/icons/outline.svg")),
        ("pause", include_str!("../assets/icons/pause.svg")),
        ("play", include_str!("../assets/icons/play.svg")),
        ("plus", include_str!("../assets/icons/plus.svg")),
        ("previous", include_str!("../assets/icons/previous.svg")),
        ("settings", include_str!("../assets/icons/settings.svg")),
        ("signal-3", include_str!("../assets/icons/signal-3.svg")),
        ("sound", include_str!("../assets/icons/sound.svg")),
        ("volume-mute", include_str!("../assets/icons/volume-mute.svg")),
    ];
    let svg = ICONS.iter().find(|(n, _)| *n == name).map(|(_, s)| *s).unwrap_or("");
    format!("data:image/svg+xml;base64,{}", base64::engine::general_purpose::STANDARD.encode(svg))
}

/// Text in the theme's body font and card text colour.
pub fn label(content: impl IntoReactive<SharedString>) -> Text {
    text(content)
        .font_family(move || SharedString::from(theme().font))
        .text_color(tok(|t| t.card_text))
}

pub fn fade(c: Rgba, f: f32) -> Rgba {
    crate::theme::fade(c, f)
}

// ---------- fonts ----------

/// Vijver's bundled fonts (Onest, Advent Pro, Instrument Serif; SIL OFL), registered
/// for this process only.
pub fn register_fonts() {
    const FONTS: [&[u8]; 5] = [
        include_bytes!("../assets/fonts/onest-latin-400-normal.woff2"),
        include_bytes!("../assets/fonts/onest-latin-500-normal.woff2"),
        include_bytes!("../assets/fonts/onest-latin-600-normal.woff2"),
        include_bytes!("../assets/fonts/advent-pro-latin-400-normal.woff2"),
        include_bytes!("../assets/fonts/instrument-serif-latin-400-normal.woff2"),
    ];
    for f in FONTS {
        spawn(async move {
            if let Err(e) = register_font(f.to_vec()).await {
                log::warn!("font: {e}");
            }
        });
    }
}

/// Reactive `display: none`.
pub trait HideIf: Styled + Sized {
    fn hide_if(self, cond: impl IntoReactive<bool>) -> Self {
        self.style_when(cond, |s| s.hidden())
    }
}
impl<T: Styled> HideIf for T {}

// ---------- slider (Pond Slider.qml) ----------

/// Pond's slider: a 12 px track filled to a 26 px handle that shows the value; while
/// hovering or dragging the handle a bubble shows it instead. Muted: a hollow track,
/// a thin fill and a mute glyph in the handle. Outside updates resume after a drag.
pub fn slider(
    width: f32,
    value: impl Fn() -> f32 + Copy + 'static,
    muted: impl Fn() -> bool + Copy + 'static,
    disabled: impl Fn() -> bool + Copy + 'static,
    track: impl Fn() -> Rgba + Copy + 'static,
    on_input: impl Fn(f32) + 'static,
) -> View {
    let dragging = signal(false);
    let drag_value = signal(0.0f32);
    let handle_hover = signal(false);
    // Where the drag started, in the slider and on the page.
    let start = signal((0.0f32, 0.0f32));
    let avail = width - 2.0;
    let shown = move || (if dragging.get() { drag_value.get() } else { value() }).clamp(0.0, 1.0);
    let centre = move || 1.0 + shown() * avail;
    let size = move || if dragging.get() { 20.0 } else { 26.0 };
    let at = move |x: f32| ((x - 1.0) / avail).clamp(0.0, 1.0);
    let on_input = std::rc::Rc::new(on_input);
    let percent = move || SharedString::from(format!("{}", (shown() * 100.0).round()));
    let round = move |r: f32| px(r * theme().control_roundness);

    view()
        .w(px(width))
        .h(px(32.0))
        .opacity(move || if disabled() { 0.4f32 } else { 1.0 })
        .on_mouse_move(move |e: &MouseEvent| {
            let (x, y) = (e.position.x.0, e.position.y.0);
            handle_hover.set((x - centre()).abs() <= 13.0 && (3.0..=31.0).contains(&y));
        })
        .on_mouse_leave(move |_: &MouseEvent| handle_hover.set(false))
        .on_touch({
            let on_input = on_input.clone();
            move |e: &TouchEvent| {
                if disabled() {
                    return;
                }
                let Some(p) = e.points.iter().find(|p| p.changed).or(e.points.first()) else { return };
                match e.phase {
                    TouchPhase::Start => {
                        start.set((p.location.x.0, p.page.x.0));
                        dragging.set(true);
                        drag_value.set(at(p.location.x.0));
                        on_input(drag_value.get_untracked());
                    }
                    TouchPhase::Move if dragging.get_untracked() => {
                        let (x0, page0) = start.get_untracked();
                        drag_value.set(at(x0 + p.page.x.0 - page0));
                        on_input(drag_value.get_untracked());
                    }
                    TouchPhase::End | TouchPhase::Cancel => dragging.set(false),
                    _ => {}
                }
            }
        })
        .child(
            view()
                .absolute()
                .left(px(0.0))
                .right(px(0.0))
                .top(px(12.0))
                .h(px(12.0))
                .pointer_events(PointerEvents::None)
                .rounded(move || round(6.0))
                .bg(move || if muted() { Rgba { a: 0.0, ..track() } } else { track() })
                .border_1()
                .border_color(move || if muted() { fade(theme().panel_text, 0.2) } else { Rgba { a: 0.0, ..track() } }),
        )
        .child(
            view()
                .absolute()
                .pointer_events(PointerEvents::None)
                .left(move || px(if muted() { 5.0 } else { 1.0 }))
                .top(move || px(if muted() { 17.0 } else { 13.0 }))
                .h(move || px(if muted() { 2.0 } else { 10.0 }))
                .w(move || px((centre() - if muted() { 5.0 } else { 1.0 }).max(0.0)))
                .rounded(move || round(5.0))
                .bg(move || if muted() { fade(theme().panel_text, 0.2) } else { theme().el.slider_fill }),
        )
        .child(
            view()
                .absolute()
                .pointer_events(PointerEvents::None)
                .left(move || px(centre() - size() / 2.0))
                .top(move || px(if dragging.get() { 8.0 } else { 5.0 }))
                .w(move || px(size()))
                .h(move || px(size()))
                .rounded(move || round(size() / 2.0))
                .items_center()
                .justify_center()
                .bg(move || {
                    let t = theme();
                    if muted() { fade(t.panel_text, 0.1) } else if dragging.get() { t.accent } else { t.el.slider_fill }
                })
                .border_1()
                .border_color(move || {
                    let t = theme();
                    if muted() { fade(t.panel_text, 0.5) } else if handle_hover.get() && !dragging.get() { t.accent } else { t.outline }
                })
                .child(icon("volume-mute", 16.0, tok(|t| t.panel_text)).hide_if(move || !muted()))
                .child(
                    text(percent)
                        .font_family(move || SharedString::from(theme().font))
                        .text_size(px(13.0))
                        .font_weight(FontWeight::MEDIUM)
                        .tabular_nums()
                        // Pond's `surface`: dark on a light handle, light on a dark one.
                        .text_color(tok(|t| if crate::theme::luminance(t.control_fill) > 0.4 { Rgba { r: 0.11, g: 0.11, b: 0.12, a: 1.0 } } else { Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 } }))
                        .hide_if(move || muted() || handle_hover.get() || dragging.get()),
                ),
        )
        .child(
            // The bubble over the handle while hovering or dragging.
            text(percent)
                .absolute()
                .pointer_events(PointerEvents::None)
                .left(move || px(centre() - 13.0))
                .top(px(-19.0))
                .w(px(26.0))
                .h(px(22.0))
                .rounded(px(4.0))
                .text_center()
                .line_height(px(22.0))
                .font_family(move || SharedString::from(theme().font))
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .bg(tok(|t| t.el.slider_fill))
                .text_color(tok(|t| if crate::theme::luminance(t.el.slider_fill) > 0.4 { Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 } } else { Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 } }))
                .opacity(move || if handle_hover.get() || dragging.get() { 1.0f32 } else { 0.0 })
                .transition_opacity(),
        )
}

// ---------- toggle (Pond Toggle.qml) ----------

/// `c` mixed `t` of the way towards `to` (derive.ts `mix`).
pub fn mix(c: Rgba, to: Rgba, t: f32) -> Rgba {
    Rgba { r: c.r + (to.r - c.r) * t, g: c.g + (to.g - c.g) * t, b: c.b + (to.b - c.b) * t, a: 1.0 }
}

/// derive.ts `deep`: a darker shade of a light colour, a lighter one of a dark colour.
fn deep(c: Rgba) -> Rgba {
    if crate::theme::luminance(c) > 0.3 { mix(c, Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }, 0.3) } else { mix(c, Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, 0.22) }
}

/// Pond's toggle: a 54×28 track with a horizontal and a vertical mark, the knob a
/// dash that turns into a bar as it slides across (status-good on, a soft danger off).
pub fn toggle(
    checked: impl Fn() -> bool + Copy + 'static,
    disabled: impl Fn() -> bool + Copy + 'static,
    track_alpha: f32,
    on_change: impl Fn(bool) + 'static,
) -> View {
    let off_knob = |t: &Theme| t.el.toggle_off;
    let mark = |w: f32, h: f32| {
        view()
            .absolute()
            .w(px(w))
            .h(px(h))
            .top(px((28.0 - h) / 2.0))
            .rounded(px(3.0))
            .border_1()
            .border_color(tok(|t| fade(t.panel_text, 0.3)))
            .pointer_events(PointerEvents::None)
    };
    view()
        .w(px(54.0))
        .h(px(28.0))
        .rounded(move || px(14.0 * theme().control_roundness))
        .bg(move || fade(theme().panel_text, track_alpha))
        .opacity(move || if disabled() { 0.5f32 } else { 1.0 })
        .transition_colors()
        .hover(move |s| s.bg(move || fade(theme().panel_text, track_alpha + 0.06)))
        .on_press(move || {
            if !disabled() {
                on_change(!checked())
            }
        })
        .child(mark(13.0, 5.0).left(px(7.5)))
        .child(mark(5.0, 13.0).right(px(11.5)))
        .child(
            view()
                .absolute()
                .left(px(2.0))
                .top(px(2.0))
                .w(px(24.0))
                .h(px(24.0))
                .rounded(move || px(12.0 * theme().control_roundness))
                .items_center()
                .justify_center()
                .pointer_events(PointerEvents::None)
                .bg(move || {
                    let t = theme();
                    if checked() { t.el.toggle_on } else { off_knob(&t) }
                })
                .translate_x(move || px(if checked() { 26.0 } else { 0.0 }))
                .rotate(move || nsh_core::geometry::deg(if checked() { 90.0 } else { 0.0 }))
                .transition_all()
                .duration(200.0)
                .child(view().w(px(12.0)).h(px(4.0)).rounded(px(2.0)).bg(move || {
                    let t = theme();
                    deep(if checked() { t.el.toggle_on } else { off_knob(&t) })
                })),
        )
}

// ---------- app icons ----------

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

thread_local! {
    static ICONS: RefCell<Option<Signal<HashMap<String, String>>>> = const { RefCell::new(None) };
    static ASKED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// The PNG data URL of an app icon, loaded once per key off the engine thread.
pub fn app_icon(key: &str) -> Option<String> {
    // App-wide: made under no owner, so no row or window that asks first takes it along when it goes.
    let map = ICONS.with(|c| *c.borrow_mut().get_or_insert_with(|| Owner::detached().run(|| signal(HashMap::new()))));
    if let Some(url) = map.get().get(key) {
        return Some(url.clone());
    }
    if ASKED.with(|a| a.borrow_mut().insert(key.to_string())) {
        let key = key.to_string();
        Owner::detached().run(|| spawn(async move {
            let k = key.clone();
            if let Ok(Some(url)) = background(async move { crate::services::icons::app_icon(k) }).await {
                map.update(|m| {
                    m.insert(key, url);
                });
            }
        }));
    }
    None
}
