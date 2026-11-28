//! Claude Code (the Svelte port's `ClaudeCard.svelte`): recent sessions and what they're
//! doing, read from Claude Code's own session files (and the hooks' exact states)
//! by the Claude service, as it was. Click a session to focus its window, bring up the
//! Claude app, or resume it in a terminal; a line says why when that isn't possible.
//! Collapsed, one dot per session.

use std::time::Duration;

use crate::config::Config;
use crate::hub::{self, AppHandle};
use crate::services::claude::{self, ClaudeState, Session};
use crate::ui::*;
use nsh_core::prelude::*;

const ROW: f32 = 44.0;

fn label_of(state: &str) -> &'static str {
    match state {
        "working" => "Working",
        "approval" => "Needs approval",
        "tool" => "Tool or approval",
        "done" => "Your turn",
        _ => "Idle",
    }
}

fn color_of(state: &str, t: &crate::theme::Theme) -> Rgba {
    match state {
        "working" | "done" => t.accent,
        "approval" | "tool" => t.status_warning,
        _ => fade(t.card_text, 0.1),
    }
}

fn waiting(state: &str) -> bool {
    matches!(state, "done" | "tool" | "approval")
}

fn pulses(state: &str) -> bool {
    matches!(state, "working" | "tool" | "approval")
}

/// Pond's 1.4 s pulse, drawn in steps: an opacity transition makes the sidebar draw at
/// the display's full rate (120 frames a second here) for as long as a session works,
/// a quarter of a core and more; 12 steps a cycle look the same on an 8 px dot.
const PULSE_STEPS: u32 = 12;
const PULSE: Duration = Duration::from_millis(1400);

/// The dot's opacity at `step` of the pulse: 1 → 0.35 → 1.
fn pulse_opacity(step: u32) -> f32 {
    let x = step as f32 / PULSE_STEPS as f32;
    1.0 - 0.65 * (1.0 - (2.0 * x - 1.0).abs())
}

/// A session's state dot; it pulses while something is going on.
fn dot(session: impl Fn() -> Session + 'static, step: Signal<u32>) -> View {
    let s = std::rc::Rc::new(session);
    let s2 = s.clone();
    view()
        .w(px(8.0))
        .h(px(8.0))
        .flex_shrink_0()
        .rounded(move || px(4.0 * theme().control_roundness))
        .bg(move || color_of(&s().state, &theme()))
        .opacity(move || if pulses(&s2().state) { pulse_opacity(step.get()) } else { 1.0 })
}

pub fn claude_card() -> impl IntoElement {
    let state = hub::subscribe::<ClaudeState>("claude");
    let config = hub::subscribe::<Config>("config");
    let show_idle = move || {
        config.get().and_then(|c| c.widgets.get("claude").and_then(|w| w.get("idle")).and_then(|v| v.as_bool())).unwrap_or(true)
    };
    let sessions = move || state.get().map(|c| c.sessions).unwrap_or_default().into_iter().filter(|s| show_idle() || s.state != "idle").collect::<Vec<_>>();
    let attention = move || sessions().iter().filter(|s| waiting(&s.state)).count();
    // The pulse moves only while a session pulses, so an idle card draws nothing.
    let step = signal(0u32);
    set_interval(PULSE / PULSE_STEPS, move || {
        if untracked(|| sessions().iter().any(|s| pulses(&s.state))) {
            step.update(|s| *s = (*s + 1) % PULSE_STEPS);
        } else if step.get_untracked() != 0 {
            step.set(0);
        }
    });
    let error = signal(String::new());
    let clear_at = signal(0u32);

    let open = move |id: String| {
        spawn(async move {
            let result = background(async move { claude::claude_open(AppHandle, id) }).await.map_err(|e| e.to_string()).and_then(|r| r);
            match result {
                Ok(_) => error.set(String::new()),
                Err(e) => {
                    let e = e.to_string();
                    log::info!("claude: {e}");
                    error.set(e);
                    // Shown for a few seconds; a newer error restarts the clock.
                    let n = clear_at.get_untracked() + 1;
                    clear_at.set(n);
                    set_timeout(Duration::from_secs(4), move || {
                        if clear_at.get_untracked() == n {
                            error.set(String::new());
                        }
                    });
                }
            }
        });
    };

    let hp = move || collapse_height(progress());
    let collapsed = move || progress() >= 0.56;
    let detail = move || 1.0 - ramp(progress(), 0.0, 0.3);
    let height = move || {
        if state.get().is_none() {
            return 48.0;
        }
        let n = sessions().len().max(1) as f32;
        let expanded = 30.0 + n * ROW + 4.0 + if error.get().is_empty() { 0.0 } else { 18.0 };
        lerp(expanded, 16.0 + n * 16.0, hp())
    };
    let small = |content: Box<dyn Fn() -> String>, size: f32| label(move || SharedString::from(content())).text_size(px(size)).number_of_lines(1);

    let row = move |s: ReadSignal<Session>, i: ReadSignal<usize>| {
        let get = move || s.get();
        view()
            .absolute()
            .left(px(4.0))
            .right(px(4.0))
            .top(move || px(28.0 + i.get() as f32 * ROW))
            .h(px(40.0))
            .pl(px(10.0))
            .pr(px(8.0))
            .flex_row()
            .items_center()
            .gap(px(9.0))
            .rounded(px(10.0))
            .transition_colors()
            .hover(|st| st.bg(tok(|t| fade(t.card_text, 0.05))))
            .on_press(move || open(get().id))
            .child(dot(get, step))
            .child(
                view()
                    .flex_1()
                    .gap(px(2.0))
                    .child(small(Box::new(move || get().title), 12.5).font_weight(FontWeight::MEDIUM))
                    .child(
                        view()
                            .flex_row()
                            .child(
                                small(Box::new(move || label_of(&get().state).to_string()), 10.5)
                                    .text_color(move || if waiting(&get().state) { theme().accent } else { fade(theme().card_text, 0.55) }),
                            )
                            .child(
                                small(
                                    Box::new(move || {
                                        let s = get();
                                        [s.project, s.branch].into_iter().filter(|x| !x.is_empty()).map(|x| format!(" · {x}")).collect()
                                    }),
                                    10.5,
                                )
                                .flex_1()
                                .opacity(0.55),
                            ),
                    ),
            )
    };

    let expanded = view()
        .absolute()
        .inset_0()
        .opacity(detail)
        .hide_if(collapsed)
        .child(
            view()
                .absolute()
                .left(px(14.0))
                .right(px(12.0))
                .top(px(10.0))
                .flex_row()
                .justify_between()
                .child(small(Box::new(|| "Claude Code".into()), 11.0).opacity(0.6))
                .child(small(Box::new(move || format!("{} waiting", attention())), 11.0).text_color(tok(|t| t.accent)).hide_if(move || attention() == 0)),
        )
        .child(
            small(
                Box::new(move || if state.get().is_some_and(|c| !c.available) { "Claude Code isn't set up here".into() } else { "No recent sessions".into() }),
                12.0,
            )
            .absolute()
            .left(px(14.0))
            .right(px(12.0))
            .top(px(34.0))
            .opacity(0.55)
            .hide_if(move || !sessions().is_empty() && state.get().is_some_and(|c| c.available)),
        )
        .child(each(sessions, |s: &Session| s.id.clone(), move |s, i| row(s, i)))
        .child(
            small(Box::new(move || error.get()), 11.0)
                .absolute()
                .left(px(14.0))
                .right(px(12.0))
                .bottom(px(6.0))
                .text_color(tok(|t| t.status_danger))
                .hide_if(move || error.get().is_empty()),
        );

    let compact = view()
        .absolute()
        .inset_0()
        .pt(px(12.0))
        .items_center()
        .gap(px(8.0))
        .hide_if(move || !collapsed())
        .child(each(sessions, |s: &Session| s.id.clone(), move |s, _| {
            view()
                .w(px(20.0))
                .h(px(16.0))
                .rounded(px(6.0))
                .items_center()
                .justify_center()
                .hover(|st| st.bg(tok(|t| fade(t.card_text, 0.05))))
                .on_press(move || open(s.get().id))
                .child(dot(move || s.get(), step))
        }));

    card()
        .h(move || px(height()))
        .child(
            small(Box::new(|| "Looking for Claude Code…".into()), 12.0)
                .absolute()
                .left(px(14.0))
                .top(px(16.0))
                .opacity(0.55)
                .hide_if(move || state.get().is_some()),
        )
        .child(expanded)
        .child(compact)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pulse_dims_to_its_middle_and_back() {
        assert_eq!(pulse_opacity(0), 1.0);
        assert!((pulse_opacity(PULSE_STEPS / 2) - 0.35).abs() < 1e-6);
        assert!((pulse_opacity(PULSE_STEPS / 4) - pulse_opacity(PULSE_STEPS * 3 / 4)).abs() < 1e-6);
        assert!((1..PULSE_STEPS).all(|s| (0.35..1.0).contains(&pulse_opacity(s))));
    }
}
