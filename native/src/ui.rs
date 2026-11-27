//! Vijver's own UI vocabulary on top of NSH: the theme signal, cards, icons and
//! Pond's motion. Cards (and, later, third-party widgets) build from these, so
//! every surface follows the theme without per-card styling.

use std::cell::Cell;
use std::time::Duration;

use nsh_core::prelude::*;

use crate::theme::{self, Theme};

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
    view()
        .w(move || px(card_width()))
        .flex_shrink_0()
        .overflow_hidden()
        .rounded(move || px(theme().card_radius))
        .bg(tok(|t| t.card_fill))
        .border_1()
        .border_color(tok(|t| t.card_outline))
        .transition_colors()
        .hover(|s| s.bg(tok(|t| t.card_hover_fill)))
        .child(
            // The sheen: a light diagonal highlight (glass themes).
            view()
                .absolute()
                .inset_0()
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
    const ICONS: [(&str, &str); 25] = [
        ("balanced", include_str!("../assets/icons/balanced.svg")),
        ("balanced-active", include_str!("../assets/icons/balanced-active.svg")),
        ("battery-plus", include_str!("../assets/icons/battery-plus.svg")),
        ("eco", include_str!("../assets/icons/eco.svg")),
        ("eco-active", include_str!("../assets/icons/eco-active.svg")),
        ("performance", include_str!("../assets/icons/performance.svg")),
        ("performance-active", include_str!("../assets/icons/performance-active.svg")),
        ("bell", include_str!("../assets/icons/bell.svg")),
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
