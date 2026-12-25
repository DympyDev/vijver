//! Vijver's own UI vocabulary on top of NSH: the theme signal, cards, icons and
//! Pond's motion. Cards (and, later, third-party widgets) build from these, so
//! every surface follows the theme without per-card styling.

use std::cell::Cell;

use nsh_core::prelude::*;

use crate::theme::{self, Theme};
use nsh_core::{Checked, TouchEvent, TouchPhase};

// ---------- theme ----------

thread_local! {
    static THEME: Cell<Option<Signal<Theme>>> = const { Cell::new(None) };
    static PROGRESS: Cell<Option<Signal<f32>>> = const { Cell::new(None) };
    /// One app-lifetime detached reactive owner on the UI thread, reused instead of
    /// leaking a new `Owner::detached()` on every timer or icon load.
    static DETACHED: RefCell<Option<Owner>> = const { RefCell::new(None) };
}

/// Run `f` under a shared app-lifetime detached owner (UI thread).
pub fn detached_run<R>(f: impl FnOnce() -> R) -> R {
    let owner = DETACHED.with(|d| d.borrow_mut().get_or_insert_with(Owner::detached).clone());
    owner.run(f)
}

/// Install the theme signal (once, in the app root) and keep it following
/// `config.toml`'s `theme` and the themes folder.
pub fn install_theme(id: &str) -> Signal<Theme> {
    install_theme_value(theme::load(id))
}

pub fn install_theme_value(value: Theme) -> Signal<Theme> {
    let t = signal(value);
    THEME.with(|c| c.set(Some(t)));
    t
}

#[derive(Clone, Copy)]
pub struct SidebarStyle {
    pub theme: Signal<Option<Theme>>,
    pub width: Signal<f32>,
    pub progress: Signal<f32>,
}

pub fn expanded_width() -> f32 {
    use_context::<SidebarStyle>().map(|s| s.width.get()).unwrap_or(CARD_EXPANDED)
}

/// Read the current theme in place without cloning it; reading inside a binding
/// subscribes the binding.
pub fn with_theme<R>(f: impl FnOnce(&Theme) -> R) -> R {
    let global = THEME.with(|c| c.get()).expect("theme installed");
    if let Some(s) = use_context::<SidebarStyle>() {
        return s.theme.with(|local| match local { Some(t) => f(t), None => global.with(f) });
    }
    global.with(f)
}

/// The current theme; reading it inside a binding subscribes the binding.
pub fn theme() -> Theme {
    with_theme(Clone::clone)
}

/// Show `t` everywhere (the theme editor's preview, a saved theme reloaded).
pub fn set_theme(t: Theme) {
    if let Some(s) = THEME.with(|c| c.get()) {
        s.set(t);
    }
}

/// One token, as a reactive closure for a style setter (reads in place, no Theme clone).
pub fn tok<T: 'static>(f: impl Fn(&Theme) -> T + 'static) -> impl Fn() -> T + 'static {
    move || with_theme(|t| f(t))
}

// ---------- collapse (Pond Motion.qml) ----------

/// Collapse progress: 0 expanded, 1 collapsed (local to the sidebar).
pub fn progress() -> f32 {
    use_context::<SidebarStyle>().map(|s| s.progress.get())
        .or_else(|| progress_signal().map(|p| p.get())).unwrap_or(0.0)
}

pub fn progress_signal() -> Option<Signal<f32>> {
    PROGRESS.with(|c| c.get())
}

pub fn install_progress(collapsed: bool) -> Signal<f32> {
    let p = signal(if collapsed { 1.0 } else { 0.0 });
    PROGRESS.with(|c| c.set(Some(p)));
    p
}

thread_local! {
    /// The animation running on each animated signal: a newer one ends the one before.
    static ANIMATIONS: std::cell::RefCell<Vec<(Signal<f32>, u64)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Start a new animation of `p`, ending any running one; its number.
fn next_run(p: Signal<f32>) -> u64 {
    ANIMATIONS.with(|a| {
        let mut a = a.borrow_mut();
        match a.iter_mut().find(|(s, _)| *s == p) {
            Some((_, n)) => {
                *n += 1;
                *n
            }
            None => {
                a.push((p, 1));
                1
            }
        }
    })
}

fn running(p: Signal<f32>, run: u64) -> bool {
    ANIMATIONS.with(|a| a.borrow().iter().any(|(s, n)| *s == p && *n == run))
}

fn finish_run(p: Signal<f32>, run: u64) {
    ANIMATIONS.with(|a| {
        a.borrow_mut().retain(|(s, n)| !(*s == p && *n == run));
    });
}

/// Animate `p` to `to` over Pond's 300 ms with bezier (0.2, 0, 0, 1), one step per
/// display frame (NSH's `next_frame`). NSH's own layout animation has preset curves
/// only, and the cards' two-stage corner and opacity ramps need the progress itself, so
/// the collapse is a per-frame progress the cards lay out from.
pub fn animate_progress(p: Signal<f32>, to: f32) {
    let from = p.get_untracked();
    if (from - to).abs() < f32::EPSILON {
        return;
    }
    let run = next_run(p);
    let total = 300.0 * (from - to).abs();
    spawn(async move {
        let start = std::time::Instant::now();
        loop {
            let _ = next_frame().await;
            if !running(p, run) {
                return;
            }
            let t = (start.elapsed().as_secs_f32() * 1000.0 / total).min(1.0);
            p.set(from + (to - from) * ease(t));
            if t >= 1.0 {
                finish_run(p, run);
                return;
            }
        }
    });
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
    lerp(expanded_width(), CARD_COLLAPSED, collapse_width(progress()))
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
    // never takes the focus). `"wallpaper"` (below) is Pond's look.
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
        let on = move || with_theme(|t| t.glass && t.card_backdrop) && strip.with(|s| s.is_some());
        let measure2 = measure.clone();
        // A new strip (the sidebar moved, a screen changed): place it again.
        effect(move || {
            if on() {
                measure2();
            }
        });
        card = card
            .on_layout(move |_: &Bounds<Points>| {
                // Skip layout measurements on solid / host-blur themes (avoids spawning
                // per-card async measure tasks on every frame of collapse animations).
                if untracked(on) {
                    measure();
                }
            })
            .child(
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
                        image(move || strip.with(|s| s.as_ref().map(|s| s.url.clone()).unwrap_or_default()))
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

/// An icon (white SVG) tinted with `color`, in the theme's icon weight.
pub fn icon(name: &'static str, size: f32, color: impl IntoReactive<AdaptiveColor>) -> nsh_core::element::Image {
    image(move || SharedString::from(icon_path(name))).w(px(size)).h(px(size)).tint_color(color)
}

/// An icon as a `data:` URL, in the theme's icon weight (Phosphor's thin to duotone):
/// compiled in, so a release build needs no files next to it and no `fs` grant. Read
/// in a reactive closure, it follows a theme change. Cached per `(weight, name)`.
pub fn icon_path(name: &str) -> SharedString {
    thread_local! {
        static SVG_CACHE: RefCell<HashMap<(usize, String), SharedString>> = RefCell::new(HashMap::new());
    }
    let weight = with_theme(|t| t.icon_weight.min(crate::icons::WEIGHTS.len() - 1));
    SVG_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(url) = cache.get(&(weight, name.to_string())) {
            return url.clone();
        }
        use base64::Engine;
        let svg = crate::icons::ICONS.iter().find(|(n, _)| *n == name).map(|(_, s)| s[weight]).unwrap_or("");
        let url = SharedString::from(format!("data:image/svg+xml;base64,{}", base64::engine::general_purpose::STANDARD.encode(svg)));
        cache.insert((weight, name.to_string()), url.clone());
        url
    })
}

/// Text in the theme's body font and card text colour.
pub fn label(content: impl IntoReactive<SharedString>) -> Text {
    text(content)
        .font_family(move || with_theme(|t| SharedString::from(t.font.clone())))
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
pub fn deep(c: Rgba) -> Rgba {
    if crate::theme::luminance(c) > 0.3 { mix(c, Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }, 0.3) } else { mix(c, Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, 0.22) }
}

fn switch_state(on: bool) -> AccessibilityState {
    AccessibilityState { checked: Some(if on { Checked::True } else { Checked::False }), ..Default::default() }
}

#[test]
fn switch_exposes_both_states_to_screen_readers() {
    assert_eq!(switch_state(true).checked, Some(Checked::True));
    assert_eq!(switch_state(false).checked, Some(Checked::False));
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
        .role(AccessibilityRole::Switch).accessibility_state(move || switch_state(checked()))
        .focusable(move || !disabled()).disabled(disabled)
        .focus_visible(|s| s.border_2().border_color(tok(|t| t.accent)))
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
use std::collections::{HashMap, VecDeque};

const MAX_THUMBS: usize = 16;

thread_local! {
    /// Fine-grained signal per icon key so loading one icon only notifies elements
    /// showing that icon, and never clones a global HashMap of base64 PNGs.
    static ICONS: RefCell<HashMap<String, Signal<Option<SharedString>>>> = RefCell::new(HashMap::new());
    /// Bounded queue of ephemeral `thumb:` keys so screenshot previews don't accumulate forever.
    static THUMB_KEYS: RefCell<VecDeque<String>> = RefCell::new(VecDeque::new());
}

/// The PNG data URL of an app icon, loaded once per key off the engine thread.
pub fn app_icon(key: &str) -> Option<SharedString> {
    // Thumbnails pushed out of the cache, emptied once ICONS and THUMB_KEYS are released:
    // setting a signal runs what reads it at once, and that may call this again.
    let mut evicted = Vec::new();
    let (sig, fetch) = ICONS.with(|c| {
        let mut map = c.borrow_mut();
        if let Some(&sig) = map.get(key) {
            return (sig, false);
        }
        let sig = detached_run(|| signal(None::<SharedString>));
        map.insert(key.to_string(), sig);
        if key.starts_with("thumb:") {
            THUMB_KEYS.with(|q| {
                let mut q = q.borrow_mut();
                q.push_back(key.to_string());
                while q.len() > MAX_THUMBS {
                    if let Some(old_sig) = q.pop_front().and_then(|old| map.remove(&old)) {
                        evicted.push(old_sig);
                    }
                }
            });
        }
        (sig, true)
    });
    for old in evicted {
        old.set(None);
    }
    if fetch {
        fetch_icon(key.to_string(), sig, 0);
    }
    sig.get()
}

/// How many more times a key that gave no icon is asked again, `icons::RETRY_AFTER` apart.
const ICON_RETRIES: u32 = 3;

fn fetch_icon(key: String, sig: Signal<Option<SharedString>>, tries: u32) {
    detached_run(|| {
        spawn(async move {
            let ask = key.clone();
            match blocking(move || crate::services::icons::app_icon(ask)).await {
                Ok(Some(url)) => sig.set(Some(url)),
                // An app mid-update or still starting has no icon yet: ask again later.
                _ if tries < ICON_RETRIES && !key.starts_with("thumb:") => {
                    detached_run(|| {
                        set_timeout(crate::services::icons::RETRY_AFTER, move || fetch_icon(key, sig, tries + 1));
                    });
                }
                _ => {}
            }
        });
    });
}


/// Do `f` on NSH's blocking threads from a click or a key (it waits on Windows: a
/// launch, a radio, a setting) and log what went wrong, under `what`. Fire and forget.
pub fn act(what: &'static str, f: impl FnOnce() -> Result<(), String> + Send + 'static) {
    drop(blocking(move || {
        if let Err(e) = f() {
            log::warn!("{what}: {e}");
        }
    }));
}
