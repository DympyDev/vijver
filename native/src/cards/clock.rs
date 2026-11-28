//! Pond's calendar/Clock.qml: time and a weekday/day chip; collapsed, stacked
//! hh / mm / weekday / day. Battery bar under the time on laptops.

use std::time::Duration;

use crate::hub;
use crate::services::power::BatteryState;
use crate::ui::*;
use nsh_core::prelude::*;

/// Today's short weekday in the Windows display language ("Fri", "vr"); reading
/// `time` keeps it current.
fn weekday(time: Signal<Now>) -> String {
    let _ = time.get().weekday;
    crate::win::Date::today().format("ddd").trim_end_matches('.').to_string()
}

#[derive(Clone, Copy, PartialEq)]
struct Now {
    h: u16,
    m: u16,
    weekday: u16,
    day: u16,
}

fn now() -> Now {
    let t = crate::win::local_time_full();
    Now { h: t.wHour, m: t.wMinute, weekday: t.wDayOfWeek, day: t.wDay }
}

fn stacked(top: f32, content: impl Fn() -> String + 'static, dim: f32, from: f32, to: f32) -> Text {
    text(move || SharedString::from(content()))
        .absolute()
        .left(px(0.0))
        .right(px(0.0))
        .top(px(top))
        .text_center()
        .font_family(move || SharedString::from(theme().font))
        .text_size(px(13.0))
        .line_height(px(13.0))
        .tabular_nums()
        .text_color(tok(|t| t.card_text))
        .opacity(move || dim * ramp(collapse_height(progress()), from, to))
}

pub fn clock(cx: super::SidebarCx) -> impl IntoElement {
    let time = signal(now());
    // A timer on the engine thread; the signal only notifies when the minute turns.
    set_interval(Duration::from_secs(1), move || time.set(now()));
    let battery = hub::subscribe::<BatteryState>("battery");
    let present = move || battery.get().is_some_and(|b| b.present);
    let level = move || battery.get().map(|b| b.percentage as f32).unwrap_or(0.0);
    let charging = move || battery.get().is_some_and(|b| b.charging);

    let wp = move || collapse_width(progress());
    let hp = move || collapse_height(progress());
    let collapsed = move || progress() >= 0.56;
    let height = move || {
        let p = present();
        lerp(if p { 75.0 } else { 58.0 }, if p { 155.0 } else { 113.0 }, hp())
    };

    let expanded = view()
        .absolute()
        .left(px(0.0))
        .top(px(0.0))
        .w(px(CARD_EXPANDED))
        .h(px(75.0))
        .opacity(move || 1.0 - ramp(wp(), 0.0, 0.5))
        .hide_if(collapsed)
        .child(
            text(move || {
                let t = time.get();
                SharedString::from(format!("{}:{:02}", t.h, t.m))
            })
            .absolute()
            .left(px(12.0))
            .top(px(8.0))
            .font_family(move || SharedString::from(theme().font_clock))
            .text_size(px(39.0))
            .line_height(px(42.0))
            .letter_spacing(px(-1.17))
            .text_color(tok(|t| t.card_text))
            .tabular_nums(),
        )
        .child(
            // The weekday/day chip.
            view()
                .absolute()
                .left(px(104.0))
                .top(px(9.0))
                .w(px(40.0))
                .h(px(40.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(tok(|t| t.el.clock_chip))
                .items_center()
                .justify_center()
                .gap(px(1.0))
                .child(label(move || SharedString::from(weekday(time))).text_size(px(13.0)).line_height(px(13.0)))
                .child(label(move || SharedString::from(time.get().day.to_string())).text_size(px(13.0)).line_height(px(13.0))),
        )
        .child(
            // Pond: the battery strip under the time is its own target, for the battery popup.
            view()
                .absolute()
                .left(px(4.0))
                .top(px(54.0))
                .w(px(148.0))
                .h(px(17.0))
                .rounded(px(8.0))
                .hide_if(move || !present())
                .transition_colors()
                .hover(|s| s.bg(tok(|t| fade(t.card_text, 0.08))))
                .on_press(move || crate::popup::toggle("battery", cx)),
        )
        .child(
            // Battery: a 2px track with the level, Pond's indicator.
            view()
                .absolute()
                .left(px(12.0))
                .top(px(61.0))
                .w(px(132.0))
                .h(px(2.0))
                .hide_if(move || !present())
                .pointer_events(PointerEvents::None)
                .child(view().absolute().left(px(0.0)).top(px(0.0)).w(px(132.0)).h(px(2.0)).rounded(px(1.0)).bg(tok(|t| fade(t.card_text, 0.2))))
                .child(
                    view()
                        .absolute()
                        .left(px(0.0))
                        .top(px(0.0))
                        .h(px(2.0))
                        .rounded(px(1.0))
                        .w(move || px(132.0 * level() / 100.0))
                        .bg(move || {
                            let t = theme();
                            if charging() {
                                t.el.battery_charging
                            } else if level() <= 10.0 {
                                t.el.battery_critical
                            } else {
                                fade(t.card_text, 0.7)
                            }
                        }),
                ),
        );

    let collapsed_view = view()
        .absolute()
        .left(px(0.0))
        .top(px(0.0))
        .w(px(CARD_COLLAPSED))
        .h(px(155.0))
        .hide_if(move || !collapsed())
        .child(stacked(14.0, move || format!("{:02}", time.get().h), 1.0, 0.0, 0.32))
        .child(stacked(27.0, move || format!("{:02}", time.get().m), 1.0, 0.12, 0.44))
        .child(
            view()
                .absolute()
                .left(px(16.0))
                .top(px(63.0))
                .w(px(16.0))
                .h(px(1.0))
                .bg(tok(|t| fade(t.el.divider, 1.5)))
                .opacity(move || ramp(hp(), 0.36, 0.68)),
        )
        .child(stacked(73.0, move || weekday(time).chars().take(2).collect::<String>().to_uppercase(), 0.5, 0.48, 0.8))
        .child(stacked(86.0, move || format!("{:02}", time.get().day), 1.0, 0.6, 0.92))
        .child(
            text(move || SharedString::from(format!("{}", level().round())))
                .absolute()
                .left(px(0.0))
                .right(px(0.0))
                .top(px(124.0))
                .text_center()
                .text_size(px(11.0))
                .hide_if(move || !present())
                .text_color(move || if charging() { theme().el.battery_charging } else { fade(theme().card_text, 0.7) })
                .on_press(move || crate::popup::toggle("battery", cx)),
        );

    card()
        .h(move || px(height()))
        .on_press(move || crate::popup::toggle("calendar", cx))
        .child(expanded)
        .child(collapsed_view)
}
