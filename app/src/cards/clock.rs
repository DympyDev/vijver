//! Pond's calendar/Clock.qml: time and a weekday/day chip; collapsed, stacked
//! hh / mm / weekday / day. Battery bar under the time on laptops. `[widgets.clock]`:
//! hours (as Windows, 24 or 12) and whether the battery shows.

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

/// Whether Windows shows time in 12 hours (its short time format has `h`, not `H`).
/// Cached once at startup instead of querying the registry on every minute tick.
fn windows_12_hour() -> bool {
    static TWELVE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *TWELVE.get_or_init(|| {
        use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
        let mut buf = [0u16; 80];
        let mut len = (buf.len() * 2) as u32;
        let ok = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, windows::core::w!(r"Control Panel\International"), windows::core::w!("sTimeFormat"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len))
        };
        ok.is_ok() && String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]).contains('h')
    })
}

/// The hour as the `[widgets.clock] hours` setting shows it: "24", "12" (no 0: midnight
/// is 12) or "system" (as Windows).
fn shown_hour(h: u16, mode: &str) -> u16 {
    let twelve = match mode {
        "12" => true,
        "24" => false,
        _ => windows_12_hour(),
    };
    if twelve { (h + 11) % 12 + 1 } else { h }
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

/// One shared clock signal for all monitors, waking at each minute boundary (with a
/// 1 s margin for clock adjustments) rather than running a 1 s timer per monitor.
fn shared_time() -> Signal<Now> {
    thread_local! {
        static CLOCK: std::cell::Cell<Option<Signal<Now>>> = const { std::cell::Cell::new(None) };
    }
    CLOCK.with(|c| match c.get() {
        Some(s) => s,
        None => {
            let s = detached_run(|| {
                let s = signal(now());
                fn schedule_next(s: Signal<Now>) {
                    let t = crate::win::local_time_full();
                    let remain_ms = ((60u64.saturating_sub(t.wSecond as u64)) * 1000)
                        .saturating_sub(t.wMilliseconds as u64)
                        .clamp(250, 60_000);
                    set_timeout(Duration::from_millis(remain_ms + 50), move || {
                        s.set(now());
                        schedule_next(s);
                    });
                }
                schedule_next(s);
                s
            });
            c.set(Some(s));
            s
        }
    })
}

pub fn clock(cx: super::SidebarCx) -> impl IntoElement {
    let time = shared_time();
    let battery = hub::subscribe::<BatteryState>("battery");
    // `[widgets.clock]`: hours ("system", "24", "12") and battery (shown on devices
    // with one).
    let config = hub::subscribe::<crate::config::Config>("config");
    let hours = computed(move || {
        config.with(|c| {
            c.as_ref()
                .and_then(|c| c.widgets.get("clock").and_then(|t| t.get("hours")).and_then(|v| v.as_str()).map(str::to_string))
                .unwrap_or_else(|| "system".into())
        })
    });
    let show_battery = computed(move || {
        config.with(|c| {
            c.as_ref()
                .and_then(|c| c.widgets.get("clock").and_then(|t| t.get("battery")).and_then(|v| v.as_bool()))
                .unwrap_or(true)
        })
    });
    let hour = move || shown_hour(time.get().h, &hours.get());
    let present_memo = computed(move || show_battery.get() && battery.with(|b| b.as_ref().is_some_and(|b| b.present)));
    let present = move || present_memo.get();
    let level = move || battery.with(|b| b.as_ref().map(|b| b.percentage as f32).unwrap_or(0.0));
    let charging = move || battery.with(|b| b.as_ref().is_some_and(|b| b.charging));

    let wp = move || collapse_width(progress());
    let hp = move || collapse_height(progress());
    let collapsed_memo = computed(move || progress() >= 0.56);
    let collapsed = move || collapsed_memo.get();
    let height = move || {
        let p = present();
        lerp(if p { 75.0 } else { 58.0 }, if p { 155.0 } else { 113.0 }, hp())
    };

    let expanded = view()
        .absolute()
        .left(px(0.0))
        .top(px(0.0))
        .w(move || px(expanded_width()))
        .h(px(75.0))
        .opacity(move || 1.0 - ramp(wp(), 0.0, 0.5))
        .hide_if(collapsed)
        .child(
            text(move || {
                SharedString::from(format!("{}:{:02}", hour(), time.get().m))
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
        .child(stacked(14.0, move || format!("{:02}", hour()), 1.0, 0.0, 0.32))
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

#[cfg(test)]
mod tests {
    use super::shown_hour;

    #[test]
    fn twelve_hours_has_no_zero() {
        assert_eq!(shown_hour(0, "12"), 12);
        assert_eq!(shown_hour(9, "12"), 9);
        assert_eq!(shown_hour(12, "12"), 12);
        assert_eq!(shown_hour(23, "12"), 11);
        assert_eq!(shown_hour(0, "24"), 0);
        assert_eq!(shown_hour(23, "24"), 23);
    }
}
