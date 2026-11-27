//! Pond's calendar/Card.qml (the Svelte port's `Calendar.svelte`): a 6-week month grid
//! starting Monday, today and the current week highlighted. PageUp / PageDown change
//! the month, Home returns to today. Month and weekday names follow the Windows
//! language (GetDateFormatEx), as the Svelte version follows the WebView's.

use std::time::Duration;

use crate::ui::*;
use crate::win::{Date, capitalize};
use nsh_core::prelude::*;

const WIDTH: f32 = 264.0;
const CELL: f32 = (WIDTH - 20.0 - 12.0) / 7.0;
const ROW_PITCH: f32 = 38.0;
const GRID_TOP: f32 = 76.0;

/// The 42 days shown for `month`: from the Monday on or before its first day.
fn day_at(month: Date, i: usize) -> Date {
    let first = month.first_of_month();
    Date::from_days(first.days() - first.weekday_from_monday() as i64 + i as i64)
}

fn text_in_panel(content: impl IntoReactive<SharedString>) -> Text {
    text(content)
        .font_family(move || SharedString::from(theme().font))
        .text_size(px(13.0))
        .line_height(px(13.0))
        .text_color(tok(|t| t.panel_text))
}

fn nav(icon_name: &'static str, size: f32, left: f32, f: impl Fn() + 'static) -> View {
    view()
        .absolute()
        .left(px(left))
        .top(px(13.0))
        .w(px(24.0))
        .h(px(24.0))
        .items_center()
        .justify_center()
        .rounded(px(4.0))
        .transition_colors()
        .hover(|s| s.bg(tok(|t| fade(t.panel_text, 0.15))))
        .on_press(f)
        .child(icon(icon_name, size, tok(|t| t.panel_text)))
}

pub fn calendar() -> impl IntoElement {
    let today = signal(Date::today());
    set_interval(Duration::from_secs(30), move || today.set(Date::today()));
    let follow_today = signal(true);
    let browsed = signal(Date::today().first_of_month());
    let displayed = move || if follow_today.get() { today.get().first_of_month() } else { browsed.get() };
    let is_current = move || displayed().same_month(today.get());

    let show = move |month: Date| {
        browsed.set(month.first_of_month());
        follow_today.set(month.same_month(today.get_untracked()));
    };
    let step = move |delta: i32| show(displayed().add_months(delta));
    on_key("pageup", move |_| step(-1));
    on_key("pagedown", move |_| step(1));
    on_key("home", move |_| follow_today.set(true));

    // 1 Jan 2024 was a Monday.
    let weekdays: Vec<String> = (0..7)
        .map(|i| {
            let name = Date { year: 2024, month: 1, day: 1 + i }.format("ddd");
            capitalize(name.trim_end_matches('.')).chars().take(2).collect()
        })
        .collect();

    let week_row = move || {
        if !is_current() {
            return None;
        }
        (0..42).position(|i| day_at(displayed(), i) == today.get()).map(|i| i / 7)
    };

    let mut root = view()
        .w(px(WIDTH))
        .h(px(GRID_TOP + 6.0 * ROW_PITCH - 2.0 + 10.0))
        .child(
            text_in_panel(move || {
                let m = displayed();
                SharedString::from(format!("{}, {}", capitalize(&m.format("MMMM")), m.year))
            })
            .absolute()
            .left(px(18.0))
            .top(px(18.0))
            .font_weight(FontWeight::MEDIUM),
        )
        .child(nav("return", 14.0, WIDTH - 84.0, move || follow_today.set(true)).hide_if(is_current))
        .child(nav("chevron-up", 24.0, WIDTH - 60.0, move || step(-1)))
        .child(nav("chevron-down", 24.0, WIDTH - 36.0, move || step(1)))
        .child(
            // The current week.
            view()
                .absolute()
                .left(px(10.0))
                .w(px(244.0))
                .h(px(36.0))
                .rounded(px(8.0))
                .top(move || px(GRID_TOP + week_row().unwrap_or(0) as f32 * ROW_PITCH))
                .bg(tok(|t| fade(t.panel_text, 0.06)))
                .hide_if(move || week_row().is_none()),
        );

    for (i, wd) in weekdays.into_iter().enumerate() {
        root = root.child(
            text_in_panel(wd)
                .absolute()
                .left(px(10.0 + i as f32 * (CELL + 2.0)))
                .w(px(CELL))
                .top(px(53.0))
                .text_center()
                .opacity(0.5),
        );
    }

    for i in 0..42 {
        let day = move || day_at(displayed(), i);
        let is_today = move || is_current() && day() == today.get();
        root = root.child(
            view()
                .absolute()
                .left(px(10.0 + (i % 7) as f32 * (CELL + 2.0)))
                .top(px(GRID_TOP + (i / 7) as f32 * ROW_PITCH))
                .w(px(CELL))
                .h(px(36.0))
                .rounded(px(8.0))
                .items_center()
                .justify_center()
                .bg(move || if is_today() { theme().accent } else { Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 } })
                .hover(|s| s.bg(tok(|t| fade(t.panel_text, 0.15))))
                .child(
                    text_in_panel(move || SharedString::from(day().day.to_string()))
                        .tabular_nums()
                        .text_color(move || if is_today() { theme().on_accent } else { theme().panel_text })
                        .opacity(move || if day().same_month(displayed()) { 1.0f32 } else { 0.3 }),
                ),
        );
    }
    root
}
