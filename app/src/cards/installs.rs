//! Pond's installs/SidebarCard.qml, as one row: the install going on (winget upgrades
//! started from the updates, or anything fed through `vijver ipc installs update`) with
//! its progress and how far the batch is, then how it went. Every install of the batch,
//! with what a failure said, is in the Installs popup (popups/installs.rs), a click
//! away. Hidden while there are none.

use crate::cards::SidebarCx;
use crate::hub;
use crate::services::installs::{InstallsState, Job};
use crate::ui::*;
use nsh_core::prelude::*;

const ROW: f32 = 40.0;

/// Pond's installs/Indicator.qml: a ring filling with the progress while installing
/// (an empty ring when it's unknown), as an SVG drawn natively; its colour is baked in,
/// so it's made again when the progress or the theme changes.
pub fn ring(progress: f32, color: Rgba) -> String {
    let rgb = |c: Rgba, a: f32| format!("rgba({},{},{},{})", (c.r * 255.0) as u8, (c.g * 255.0) as u8, (c.b * 255.0) as u8, a);
    let r = 6.75f32;
    let circumference = 2.0 * std::f32::consts::PI * r;
    // Unknown progress (winget often reports none): a quarter arc, turned by the card.
    let p = if progress < 0.0 { 0.25 } else { progress.clamp(0.0, 1.0) };
    let arc = if p > 0.0 {
        format!(
            r#"<circle cx="8" cy="8" r="{r}" fill="none" stroke="{}" stroke-width="2.5" stroke-dasharray="{} {circumference}" transform="rotate(-90 8 8)"/>"#,
            rgb(color, color.a),
            circumference * p
        )
    } else {
        String::new()
    };
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><circle cx="8" cy="8" r="{r}" fill="none" stroke="{}" stroke-width="2.5"/>{arc}</svg>"#,
        rgb(color, color.a * 0.2)
    );
    use base64::Engine;
    format!("data:image/svg+xml;base64,{}", base64::engine::general_purpose::STANDARD.encode(svg))
}

/// The batch at a glance: what installs now, how far the whole batch is, or how it went.
#[derive(Clone, PartialEq, Default)]
struct Summary {
    total: usize,
    finished: usize,
    failed: usize,
    /// The one installing (else the next one up).
    current: Option<Job>,
    /// The first that failed, by name.
    failed_name: Option<String>,
    /// Vijver's winget upgrades ("updated") rather than other installs ("installed").
    updates: bool,
}

fn summary(jobs: &[Job]) -> Summary {
    let current = jobs.iter().find(|j| j.status == "installing").or_else(|| jobs.iter().find(|j| j.status == "queued")).cloned();
    Summary {
        total: jobs.len(),
        finished: jobs.iter().filter(|j| matches!(j.status.as_str(), "installed" | "failed")).count(),
        failed: jobs.iter().filter(|j| j.status == "failed").count(),
        current,
        failed_name: jobs.iter().find(|j| j.status == "failed").map(|j| j.name.clone()),
        updates: jobs.iter().all(|j| j.id.starts_with("winget:")),
    }
}

/// Its title and the line under it.
fn lines(s: &Summary) -> (String, String) {
    let done = if s.updates { "updated" } else { "installed" };
    match &s.current {
        Some(j) => {
            let now = match (j.status.as_str(), j.progress) {
                ("installing", p) if p >= 0.0 => format!("{}%", (p * 100.0).round() as i32),
                ("installing", _) => "Installing…".to_string(),
                _ => "Starting…".to_string(),
            };
            // Which one of the batch this is (the ones before it are done).
            let of = if s.total > 1 { format!(" · {} of {}", (s.finished + 1).min(s.total), s.total) } else { String::new() };
            (j.name.clone(), format!("{now}{of}"))
        }
        None if s.total == 1 && s.failed == 1 => (s.failed_name.clone().unwrap_or_default(), "Failed".to_string()),
        None if s.total == 1 => (format!("1 {}", if s.updates { "update" } else { "install" }), format!("Done · {done}")),
        None if s.failed > 0 => (format!("{} {done}", s.total - s.failed), format!("{} failed", s.failed)),
        None => (format!("{} {done}", s.total), "Done".to_string()),
    }
}

/// Pond's installs card, as one row: what installs now with its progress and how far the
/// batch is, or, once done, how it went. A click opens the Installs popup with every
/// install of the batch. Shows while something installs, and `keep_finished` seconds
/// after the last one finished (services/installs.rs).
pub fn installs_card(cx: SidebarCx) -> impl IntoElement {
    let state = hub::subscribe::<InstallsState>("installs");
    let s = computed(move || state.with(|s| summary(s.as_ref().map(|s| s.jobs.as_slice()).unwrap_or_default())));
    // The arc of an install without progress turns in 45° steps, 8 a second, only
    // while one runs: zero timers while idle.
    let spinning = computed(move || s.with(|s| s.current.as_ref().is_some_and(|j| j.progress < 0.0)));
    let turn = signal(0u32);
    effect(move || {
        if spinning.get() {
            set_interval(std::time::Duration::from_millis(125), move || {
                turn.update(|t| *t = (*t + 1) % 8);
            });
        }
    });
    let text_shown = move || 1.0 - ramp(progress(), 0.0, 0.3);
    let current_progress = move || s.with(|s| s.current.as_ref().map_or(0.0, |j| if j.status == "queued" { -1.0 } else { j.progress }));
    let active = move || s.with(|s| s.current.is_some());
    let failed = move || s.with(|s| s.current.is_none() && s.failed > 0);
    card()
        .h(move || px(lerp(ROW + 16.0, ROW, collapse_height(progress()))))
        .hide_if(move || s.with(|s| s.total == 0))
        .on_press(move || crate::popup::toggle("installs", cx))
        .hover(|st| st.bg(tok(|t| t.card_hover_fill)))
        .child(
            view()
                .absolute()
                .inset_0()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .px(move || px(lerp(14.0, 0.0, collapse_width(progress()))))
                .justify_center()
                .child(
                    view()
                        .w(px(16.0))
                        .h(px(16.0))
                        .items_center()
                        .justify_center()
                        .child(
                            image(move || SharedString::from(ring(current_progress(), theme().card_text)))
                                .w(px(16.0))
                                .h(px(16.0))
                                .rotate(move || nsh_core::geometry::deg(if current_progress() < 0.0 { turn.get() as f32 * 45.0 } else { 0.0 }))
                                .hide_if(move || !active()),
                        )
                        .child(icon("install-check", 16.0, tok(|t| t.card_text)).hide_if(move || active() || failed()))
                        .child(
                            label("!")
                                .w(px(16.0))
                                .text_center()
                                .text_size(px(16.0))
                                .line_height(px(16.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(tok(|t| t.status_danger))
                                .hide_if(move || !failed()),
                        ),
                )
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(px(2.0))
                        .opacity(text_shown)
                        .hide_if(move || collapse_width(progress()) > 0.6)
                        .child(
                            label(move || SharedString::from(s.with(lines).0))
                                .text_size(px(13.0))
                                .font_weight(FontWeight::MEDIUM)
                                .number_of_lines(1)
                                .text_color(tok(|t| t.card_text)),
                        )
                        .child(
                            label(move || SharedString::from(s.with(lines).1))
                                .text_size(px(11.0))
                                .number_of_lines(1)
                                .text_color(move || if failed() { theme().status_danger } else { fade(theme().card_text, 0.6) }),
                        ),
                )
                .child(
                    label("›")
                        .text_size(px(15.0))
                        .opacity(move || 0.45 * text_shown())
                        .text_color(tok(|t| t.card_text))
                        .hide_if(move || collapse_width(progress()) > 0.6),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(id: &str, name: &str, status: &str, progress: f32) -> Job {
        Job { id: id.into(), name: name.into(), status: status.into(), progress, ..Job::default() }
    }

    #[test]
    fn says_how_the_batch_goes() {
        let batch = [
            job("winget:a", "Alpha", "installed", -1.0),
            job("winget:b", "Beta", "installing", 0.45),
            job("winget:c", "Gamma", "queued", -1.0),
        ];
        assert_eq!(lines(&summary(&batch)), ("Beta".to_string(), "45% · 2 of 3".to_string()));
        let done = [job("winget:a", "Alpha", "installed", -1.0), job("winget:b", "Beta", "failed", -1.0)];
        assert_eq!(lines(&summary(&done)), ("1 updated".to_string(), "1 failed".to_string()));
        let one = [job("app", "Tool", "installing", -1.0)];
        assert_eq!(lines(&summary(&one)), ("Tool".to_string(), "Installing…".to_string()));
        let lone_failure = [job("winget:b", "Beta", "failed", -1.0)];
        assert_eq!(lines(&summary(&lone_failure)), ("Beta".to_string(), "Failed".to_string()));
    }
}
