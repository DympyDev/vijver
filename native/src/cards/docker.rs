//! Docker (the Svelte port's `DockerCard.svelte`): containers with a status dot and
//! Docker's status line, running first; hover a row to start or stop it
//! (`services/docker.rs`, the `docker` CLI). When the engine isn't running a button
//! starts Docker Desktop. Collapsed: the running count and one dot per container.

use std::time::Duration;

use nsh_core::prelude::*;

use crate::config::Config;
use crate::hub;
use crate::services::docker::{self, Container, DockerState};
use crate::ui::*;

const ROW: f32 = 30.0;

fn dot(state: &str, t: &crate::theme::Theme) -> Rgba {
    match state {
        "running" => t.status_good,
        "paused" | "restarting" => t.status_warning,
        "dead" => t.status_danger,
        _ => fade(t.card_text, 0.1),
    }
}

/// Docker's durations, compact: "30 seconds" → "30s", "About an hour" → "1h".
fn compact(text: &str) -> String {
    let t = text.trim().to_lowercase();
    if t.starts_with("less than a second") {
        return "<1s".into();
    }
    let unit = |u: &str| match u.trim_end_matches('s') {
        "second" => Some("s"),
        "minute" => Some("m"),
        "hour" => Some("h"),
        "day" => Some("d"),
        "week" => Some("w"),
        "month" => Some("mo"),
        "year" => Some("y"),
        _ => None,
    };
    let words: Vec<&str> = t.split_whitespace().collect();
    let (n, u) = match words.as_slice() {
        ["about", "a" | "an", u, ..] => ("1".to_string(), *u),
        [n, u, ..] if n.chars().all(|c| c.is_ascii_digit()) => (n.to_string(), *u),
        _ => return text.to_string(),
    };
    match unit(u) {
        Some(u) => format!("{n}{u}"),
        None => text.to_string(),
    }
}

/// "Up 30 seconds" → "30s", "Up 2 hours (Paused)" → "2h", "Exited (0) 3 days ago" → "Exited".
fn short(status: &str) -> String {
    match status.strip_prefix("Up ") {
        Some(up) => compact(up.split(" (").next().unwrap_or(up)),
        None => status.split(" (").next().unwrap_or(status).to_string(),
    }
}

/// Compose containers without their project prefix ("shop-api-1" → "api-1").
fn display(c: &Container) -> String {
    for sep in ['-', '_'] {
        let prefix = format!("{}{sep}", c.project);
        if !c.project.is_empty() && c.name.len() > prefix.len() && c.name.starts_with(&prefix) {
            return c.name[prefix.len()..].to_string();
        }
    }
    c.name.clone()
}

fn row(c: ReadSignal<Container>, index: ReadSignal<usize>, busy: Signal<Vec<String>>, error: Signal<String>) -> View {
    let hovered = signal(false);
    let is_busy = move || busy.with(|b| b.contains(&c.get().id));
    let detail = move || 1.0 - ramp(progress(), 0.0, 0.3);
    let act = move || {
        let c = c.get_untracked();
        if busy.with_untracked(|b| b.contains(&c.id)) {
            return;
        }
        let action = if c.state == "running" { "stop" } else { "start" };
        busy.update(|b| b.push(c.id.clone()));
        error.set(String::new());
        let id = c.id.clone();
        spawn(async move {
            let id2 = id.clone();
            let result = crate::ui::off_thread(async move { docker::docker_action(id2, action.to_string()) }).await.map_err(|e| e.to_string()).and_then(|r| r);
            busy.update(|b| b.retain(|x| *x != id));
            if let Err(e) = result {
                error.set(e.clone());
                set_timeout(Duration::from_secs(4), move || {
                    if error.get_untracked() == e {
                        error.set(String::new());
                    }
                });
            }
        });
    };
    view()
        .absolute()
        .left(px(4.0))
        .right(px(4.0))
        .top(move || px(30.0 + index.get() as f32 * ROW))
        .h(px(28.0))
        .pl(px(10.0))
        .pr(px(8.0))
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .rounded(px(10.0))
        .opacity(detail)
        .transition_colors()
        .hover(|s| s.bg(tok(|t| t.el.row_hover)))
        .on_mouse_enter(move |_: &MouseEvent| hovered.set(true))
        .on_mouse_leave(move |_: &MouseEvent| hovered.set(false))
        .child(view().w(px(8.0)).h(px(8.0)).flex_shrink(0.0).rounded(move || px(4.0 * theme().control_roundness)).bg(move || dot(&c.get().state, &theme())))
        .child(
            label(move || SharedString::from(display(&c.get())))
                .flex_1()
                .min_w(px(0.0))
                .number_of_lines(1)
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(tok(|t| t.card_text)),
        )
        .child(
            label(move || SharedString::from(short(&c.get().status)))
                .max_w(px(64.0))
                .number_of_lines(1)
                .text_size(px(11.0))
                .text_color(tok(|t| t.card_text))
                .opacity(0.55)
                .hide_if(move || hovered.get() || is_busy()),
        )
        .child(
            view()
                .h(px(22.0))
                .px(px(9.0))
                .justify_center()
                .rounded(move || px(11.0 * theme().control_roundness))
                .bg(tok(|t| t.card_control_selected))
                .hover(|s| s.bg(tok(|t| t.card_control_hover)))
                .hide_if(move || !(hovered.get() || is_busy()))
                .on_press(act)
                .child(
                    label(move || SharedString::from(if is_busy() { "…" } else if c.get().state == "running" { "Stop" } else { "Start" }))
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(tok(|t| t.card_text)),
                ),
        )
}

pub fn docker_card() -> impl IntoElement {
    let state = hub::subscribe::<DockerState>("docker");
    let config = hub::subscribe::<Config>("config");
    let setting = move |key: &str| config.get().and_then(|c| c.widgets.get("docker").and_then(|w| w.get(key)).cloned());
    let show_all = move || setting("all").and_then(|v| v.as_bool()).unwrap_or(true);
    let rows = move || setting("rows").and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64))).unwrap_or(6.0).round().max(1.0) as usize;
    let status = move || state.get().map(|s| s.status).unwrap_or_default();
    let ok = move || status() == "ok";
    let all = move || state.get().map(|s| s.containers).unwrap_or_default();
    let running = move || all().iter().filter(|c| c.state == "running").count();
    let listed = move || {
        let all_shown = show_all();
        all().into_iter().filter(|c| all_shown || c.state == "running").take(rows()).collect::<Vec<_>>()
    };
    let busy = signal(Vec::<String>::new());
    let error = signal(String::new());
    let starting = signal(false);
    effect(move || {
        if ok() {
            starting.set(false);
        }
    });
    let collapsed = move || progress() >= 0.56;
    let detail = move || 1.0 - ramp(progress(), 0.0, 0.3);
    let height = move || {
        let n = listed().len().max(1) as f32;
        let expanded = if ok() { 34.0 + n * ROW + if error.get().is_empty() { 0.0 } else { 20.0 } } else { 48.0 };
        let folded = if ok() { 30.0 + n * 14.0 } else { 48.0 };
        lerp(expanded, folded, collapse_height(progress()))
    };
    let can_start = move || status() == "stopped" && !starting.get();
    let led = |color: Box<dyn Fn() -> Rgba>| view().w(px(8.0)).h(px(8.0)).flex_shrink(0.0).rounded(move || px(4.0 * theme().control_roundness)).bg(move || color());

    card()
        .h(move || px(height()))
        // Not running (or no Docker): one line, a button while Docker Desktop can start.
        .child(
            view()
                .absolute()
                .inset(px(4.0))
                .pl(px(14.0))
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .rounded(px(12.0))
                .hover(move |s| s.bg(move || if can_start() { theme().el.row_hover } else { fade(theme().el.row_hover, 0.0) }))
                .hide_if(ok)
                .on_press(move || {
                    if !can_start() {
                        return;
                    }
                    starting.set(true);
                    std::thread::spawn(|| {
                        if let Err(e) = docker::docker_desktop_start() {
                            log::warn!("docker: {e}");
                        }
                    });
                })
                .child(led(Box::new(move || if status() == "stopped" { theme().status_warning } else { fade(theme().card_text, 0.1) })))
                .child(
                    label(move || {
                        SharedString::from(if starting.get() {
                            "Starting Docker…"
                        } else {
                            match status().as_str() {
                                "stopped" => "Start Docker",
                                "missing" => "No Docker found",
                                _ => "Checking Docker…",
                            }
                        })
                    })
                    .number_of_lines(1)
                    .text_size(px(13.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(tok(|t| t.card_text))
                    .opacity(detail),
                ),
        )
        // Collapsed: the running count over a dot per container.
        .child(
            view()
                .absolute()
                .inset_0()
                .pt(px(9.0))
                .items_center()
                .gap(px(6.0))
                .hide_if(move || !ok() || !collapsed())
                .child(label(move || SharedString::from(running().to_string())).text_size(px(12.0)).font_weight(FontWeight::MEDIUM).text_color(tok(|t| t.card_text)))
                .child(each(listed, |c: &Container| c.id.clone(), move |c, _| led(Box::new(move || dot(&c.get().state, &theme()))))),
        )
        // Expanded: the header, then a row per container.
        .child(
            view()
                .absolute()
                .inset_0()
                .hide_if(move || !ok() || collapsed())
                .child(
                    view()
                        .absolute()
                        .left(px(14.0))
                        .right(px(12.0))
                        .top(px(10.0))
                        .flex_row()
                        .justify_between()
                        .opacity(move || 0.6 * detail())
                        .child(label("Containers").text_size(px(11.0)).text_color(tok(|t| t.card_text)))
                        .child(label(move || SharedString::from(format!("{} running", running()))).text_size(px(11.0)).text_color(tok(|t| t.card_text))),
                )
                .child(
                    label(move || SharedString::from(if all().is_empty() { "No containers" } else { "None running" }))
                        .absolute()
                        .left(px(14.0))
                        .top(px(36.0))
                        .text_size(px(12.0))
                        .text_color(tok(|t| t.card_text))
                        .opacity(move || 0.5 * detail())
                        .hide_if(move || !listed().is_empty()),
                )
                .child(each(listed, |c: &Container| c.id.clone(), move |c, i| row(c, i, busy, error)))
                .child(
                    label(move || SharedString::from(error.get()))
                        .absolute()
                        .left(px(14.0))
                        .right(px(12.0))
                        .bottom(px(6.0))
                        .number_of_lines(1)
                        .text_size(px(11.0))
                        .text_color(tok(|t| t.status_danger))
                        .hide_if(move || error.get().is_empty()),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortens_docker_status() {
        assert_eq!(short("Up 30 seconds"), "30s");
        assert_eq!(short("Up 2 hours (Paused)"), "2h");
        assert_eq!(short("Up About an hour"), "1h");
        assert_eq!(short("Up Less than a second"), "<1s");
        assert_eq!(short("Exited (0) 3 days ago"), "Exited");
    }

    #[test]
    fn drops_the_compose_prefix() {
        let c = Container { id: "1".into(), name: "shop-api-1".into(), image: String::new(), state: "running".into(), status: String::new(), project: "shop".into(), ports: String::new() };
        assert_eq!(display(&c), "api-1");
    }
}
