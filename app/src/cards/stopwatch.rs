//! Stopwatch / timer (`[widgets.stopwatch] mode`). Stopwatch: what you're working on, the elapsed time, today's total, start /
//! pause and reset; every stretch is logged to stopwatch-log.csv
//! (`services/stopwatch.rs`). Timer: a countdown that beeps and lights up when it's
//! done; click to dismiss. Collapsed: the time alone, click to start or pause.
//!
//! The label is edited in place: the sidebar never takes the focus, so while the field
//! is open it may (`appbar::set_typing`) and gives the focus back after.

use std::time::Duration;

use nsh_core::element::input;
use nsh_core::prelude::*;

use crate::cards::SidebarCx;
use crate::config::Config;
use crate::hub;
use crate::services::stopwatch::{self, StopwatchState};
use crate::ui::*;

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Local midnight today, in Unix milliseconds.
fn midnight(now: i64) -> i64 {
    let t = crate::win::local_time_full();
    let since = ((t.wHour as i64 * 60 + t.wMinute as i64) * 60 + t.wSecond as i64) * 1000 + t.wMilliseconds as i64;
    now - since
}

/// h:mm:ss, or h:mm without seconds.
fn clock(ms: i64, seconds: bool) -> String {
    let t = ms.max(0) / 1000;
    let (h, m, s) = (t / 3600, t % 3600 / 60, t % 60);
    if seconds { format!("{h}:{m:02}:{s:02}") } else { format!("{h}:{m:02}") }
}

/// m:ss, or h:mm:ss past an hour (rounded up, so a countdown ends at 0:00).
fn countdown(ms: i64) -> String {
    let t = (ms.max(0) + 999) / 1000;
    let (h, m, s) = (t / 3600, t % 3600 / 60, t % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// A timer's length: "25 min", or seconds under a minute (timers from IPC can be short).
fn length(ms: i64) -> String {
    if ms < 60_000 { format!("{} s", (ms as f64 / 1000.0).round()) } else { format!("{} min", (ms as f64 / 60_000.0).round()) }
}

fn hours_minutes(ms: i64) -> String {
    let m = ms.max(0) / 60_000;
    format!("{}:{:02}", m / 60, m % 60)
}

/// Run a service call on a thread (they write the state file and the log).
fn call(f: impl FnOnce() + Send + 'static) {
    std::thread::spawn(f);
}

fn control(glyph: impl Fn() -> &'static str + 'static, primary: bool, disabled: impl Fn() -> bool + Copy + 'static, on_press: impl Fn() + 'static) -> View {
    view()
        .w(px(28.0))
        .h(px(28.0))
        .flex_shrink(0.0)
        .items_center()
        .justify_center()
        .rounded(move || px(14.0 * theme().control_roundness))
        .bg(move || if primary { theme().card_control_selected } else { theme().card_control })
        .transition_colors()
        .hover(move |s| s.bg(move || if disabled() { if primary { theme().card_control_selected } else { theme().card_control } } else { theme().card_control_hover }))
        .opacity(move || if disabled() { 0.3f32 } else { 1.0 })
        .on_press(move || {
            if !disabled() {
                on_press()
            }
        })
        .child(image(move || SharedString::from(icon_path(glyph()))).w(px(16.0)).h(px(16.0)).tint_color(tok(|t| t.card_text)))
}

pub fn stopwatch_card(cx: SidebarCx) -> impl IntoElement {
    let state = hub::subscribe::<StopwatchState>("stopwatch");
    let config = hub::subscribe::<Config>("config");
    let timer_mode_memo = computed(move || {
        config.with(|c| c.as_ref().and_then(|c| c.widgets.get("stopwatch").and_then(|w| w.get("mode")).and_then(|v| v.as_str())) == Some("timer"))
    });
    let show_seconds_memo = computed(move || {
        config.with(|c| c.as_ref().and_then(|c| c.widgets.get("stopwatch").and_then(|w| w.get("seconds")).and_then(|v| v.as_bool())).unwrap_or(true))
    });
    let show_today_memo = computed(move || {
        config.with(|c| c.as_ref().and_then(|c| c.widgets.get("stopwatch").and_then(|w| w.get("today")).and_then(|v| v.as_bool())).unwrap_or(true))
    });
    let minutes_memo = computed(move || {
        config.with(|c| {
            c.as_ref()
                .and_then(|c| c.widgets.get("stopwatch").and_then(|w| w.get("minutes")).and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64))))
                .unwrap_or(25.0)
        })
    });
    let timer_mode = move || timer_mode_memo.get();
    let show_seconds = move || show_seconds_memo.get();
    let show_today = move || show_today_memo.get();
    let minutes = move || minutes_memo.get();

    let s = move || state.get().unwrap_or_default();
    let running_memo = computed(move || state.with(|s| s.as_ref().is_some_and(|s| s.since.is_some())));
    let running = move || running_memo.get();
    let timer = move || state.with(|s| s.as_ref().and_then(|s| s.timer.clone()));
    let ticking = computed(move || state.with(|s| s.as_ref().is_some_and(|s| s.since.is_some() || s.timer.as_ref().is_some_and(|t| !t.done))));

    // Tick once a second ONLY while something moves (zero timers while idle).
    let now = signal(now_ms());
    effect(move || {
        let active = ticking.get();
        now.set(now_ms());
        if active {
            set_interval(Duration::from_secs(1), move || now.set(now_ms()));
        }
    });

    let elapsed = move || {
        let st = s();
        st.banked_ms + st.since.map(|since| (now.get() - since).max(0)).unwrap_or(0)
    };
    let today = move || {
        let st = s();
        let n = now.get();
        let mid = midnight(n);
        let mut ms: i64 = st.recent.iter().map(|[a, b]| (b - (*a).max(mid)).max(0)).sum();
        if let Some(since) = st.since {
            ms += (n - since.max(mid)).max(0);
        }
        ms
    };
    let remaining = move || match timer() {
        Some(t) => (t.ends_at - now.get()).max(0),
        None => (minutes() * 60_000.0) as i64,
    };
    let done = move || timer_mode() && timer().is_some_and(|t| t.done);
    let big = move || {
        SharedString::from(if timer_mode() {
            if done() { "0:00".to_string() } else { countdown(remaining()) }
        } else {
            clock(elapsed(), show_seconds())
        })
    };
    let small = move || {
        SharedString::from(if timer_mode() {
            if done() { "Done".to_string() } else { countdown(remaining()) }
        } else {
            hours_minutes(elapsed())
        })
    };

    let toggle = || call(|| stopwatch::stopwatch_toggle());
    let reset = || call(|| stopwatch::stopwatch_reset());
    let cancel_timer = || call(|| stopwatch::timer_cancel());
    let primary = move || {
        if timer_mode() {
            if timer().is_some() {
                cancel_timer()
            } else {
                let m = minutes();
                call(move || stopwatch::timer_start(m))
            }
        } else {
            toggle()
        }
    };

    // The label, edited in place: the sidebar takes the focus meanwhile.
    let editing = signal(false);
    let draft = signal(String::new());
    let keyboard = move |on: bool| {
        if let Some(h) = cx.hwnd.get_untracked() {
            crate::shell::sidebar_keyboard(h, on);
        }
    };
    let edit = move || {
        draft.set(s().label);
        keyboard(true);
        editing.set(true);
    };
    let finish = move |save: bool| {
        if !editing.get_untracked() {
            return;
        }
        editing.set(false);
        keyboard(false);
        let label = draft.get_untracked();
        if save && label.trim() != s().label {
            call(move || stopwatch::stopwatch_label(label));
        }
    };
    // Escape while editing: leave the label as it was. (Key events don't reach the
    // input's own listeners; the window's shortcut does.)
    on_key_with("escape", KeyOptions { when: nsh_core::keymap::When::Always, ..Default::default() }, move |_| {
        if editing.get_untracked() {
            finish(false);
        }
    });

    // Done: the card pulses with the accent until dismissed (zero timers while not done).
    let pulse = signal(false);
    let done_memo = computed(done);
    effect(move || {
        if done_memo.get() {
            set_interval(Duration::from_millis(600), move || {
                pulse.update(|p| *p = !*p);
            });
        } else if pulse.get_untracked() {
            pulse.set(false);
        }
    });

    let collapsed = move || progress() >= 0.56;
    let detail = move || 1.0 - ramp(progress(), 0.0, 0.3);
    let text_color = tok(|t| t.card_text);

    let top = view()
        .h(px(20.0))
        .flex_row()
        .items_center()
        .opacity(detail)
        // Timer: its length.
        .child(
            label(move || {
                let ms = match timer() {
                    Some(t) if !t.done => t.duration_ms,
                    _ => (minutes() * 60_000.0) as i64,
                };
                SharedString::from(format!("Timer · {}", length(ms)))
            })
            .text_size(px(12.0))
            .text_color(text_color)
            .opacity(0.65)
            .hide_if(move || !timer_mode()),
        )
        // Stopwatch: what's being timed; click to edit.
        .child(
            label(move || {
                let l = s().label;
                SharedString::from(if l.is_empty() { "What are you working on?".to_string() } else { l })
            })
            .flex_1()
            .min_w(px(0.0))
            .number_of_lines(1)
            .text_size(px(12.0))
            .text_color(tok(|t| t.card_text))
            .opacity(move || if s().label.is_empty() { 0.4f32 } else { 0.65 })
            .hover(|st| st.opacity(1.0))
            .on_press(edit)
            .hide_if(move || timer_mode() || editing.get()),
        )
        .child(when(move || !timer_mode() && editing.get(), move || {
            view().flex_1().h(px(20.0)).ml(px(-4.0)).rounded(px(4.0)).bg(tok(|t| t.card_control_hover)).child(
                input()
                    .absolute()
                    .inset_0()
                    .px(px(4.0))
                    .value(move || draft.get())
                    .placeholder("What are you working on?")
                    .placeholder_color(move || Hsla::from(fade(theme().card_text, 0.4)))
                    .caret_color(move || Hsla::from(theme().accent))
                    .max_length(60u32)
                    .auto_focus(true)
                    .select_text_on_focus(true)
                    .font_family(move || SharedString::from(theme().font))
                    .text_size(px(12.0))
                    .text_color(tok(|t| t.card_text))
                    .on_change(move |v: &str| draft.set(v.to_string()))
                    .on_submit(move |_: &str| finish(true))
                    // Leaving the field keeps the text (another window took the focus),
                    // a moment later: the input blurs itself on Escape
                    // before Escape's shortcut runs, and that cancels instead.
                    .on_blur(move || {
                        set_timeout(Duration::from_millis(50), move || finish(true));
                    }),
            )
        }));

    let middle = view()
        .flex_1()
        .mt(px(2.0))
        .child(
            label(big)
                .font_family(move || SharedString::from(theme().font_clock))
                .text_size(px(32.0))
                .line_height(px(38.0))
                .letter_spacing(px(-0.5))
                .tabular_nums()
                .number_of_lines(1)
                .text_color(tok(|t| t.card_text))
                .opacity(move || if !timer_mode() && !running() && elapsed() > 0 { 0.55f32 } else { 1.0 })
                .hide_if(done),
        )
        .child(
            label("Time's up")
                .font_family(move || SharedString::from(theme().font_clock))
                .text_size(px(28.0))
                .line_height(px(38.0))
                .text_color(tok(|t| t.accent))
                .on_press(cancel_timer)
                .hide_if(move || !done()),
        );

    let bottom = view()
        .mt(px(0.0))
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .opacity(detail)
        .child(
            label(move || SharedString::from(format!("Today {}", hours_minutes(today()))))
                .flex_1()
                .min_w(px(0.0))
                .number_of_lines(1)
                .text_size(px(12.0))
                .text_color(tok(|t| t.card_text))
                .opacity(0.55)
                .hover(|st| st.opacity(0.9))
                .on_press(|| {
                    call(|| {
                        if let Err(e) = stopwatch::stopwatch_open_log() {
                            log::warn!("stopwatch: {e}");
                        }
                    })
                })
                .hide_if(move || timer_mode() || !show_today()),
        )
        .child(view().flex_1().hide_if(move || !(timer_mode() || !show_today())))
        .child(control(|| "stopwatch-reset", false, move || !running() && elapsed() == 0, reset).hide_if(timer_mode))
        .child(control(
            move || match (timer_mode(), timer().is_some(), running()) {
                (true, true, _) => "stopwatch-cancel",
                (false, _, true) => "stopwatch-pause",
                _ => "stopwatch-start",
            },
            true,
            || false,
            primary,
        ));

    card()
        .h(move || px(lerp(108.0, 52.0, collapse_height(progress()))))
        .child(
            view()
                .absolute()
                .inset_0()
                .pt(px(10.0))
                .pr(px(10.0))
                .pb(px(10.0))
                .pl(px(14.0))
                .bg(move || fade(theme().accent, if pulse.get() { 0.22 } else { 0.0 }))
                .transition_colors()
                .hide_if(collapsed)
                .child(top)
                .child(middle)
                .child(bottom),
        )
        // Collapsed: a dot (lit while running) and the time; click to start or pause.
        .child(
            view()
                .absolute()
                .inset(px(4.0))
                .items_center()
                .justify_center()
                .gap(px(3.0))
                .rounded(px(12.0))
                .hover(|st| st.bg(tok(|t| fade(t.card_text, 0.05))))
                .bg(move || fade(theme().accent, if pulse.get() { 0.22 } else { 0.0 }))
                .hide_if(move || !collapsed())
                .on_press(move || if done() { cancel_timer() } else { primary() })
                .child(
                    view()
                        .w(px(6.0))
                        .h(px(6.0))
                        .rounded(move || px(3.0 * theme().control_roundness))
                        .bg(move || if running() || (timer_mode() && timer().is_some()) { theme().accent } else { fade(theme().card_text, 0.1) }),
                )
                .child(label(small).text_size(px(11.0)).font_weight(FontWeight::MEDIUM).tabular_nums().letter_spacing(px(-0.2)).text_color(tok(|t| t.card_text))),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_times() {
        assert_eq!(clock(3_725_000, true), "1:02:05");
        assert_eq!(clock(3_725_000, false), "1:02");
        assert_eq!(countdown(1), "0:01");
        assert_eq!(countdown(25 * 60_000), "25:00");
        assert_eq!(countdown(3_600_000 + 5_000), "1:00:05");
        assert_eq!(length(30_000), "30 s");
        assert_eq!(length(25 * 60_000), "25 min");
        assert_eq!(hours_minutes(95 * 60_000), "1:35");
    }
}
