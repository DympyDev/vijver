//! The Installs popup, from the Installs card: every install of the batch in order, each
//! with its version change and state (up next, its progress, done or failed); a failure
//! says why, in words and in the installer's own last lines. Finished rows can be
//! dismissed; an installed app opens from its row. Under them, the updates not in this
//! batch, and a way to Settings → Updates to start them.

use crate::hub;
use crate::services::installs::{self, InstallsState, Job};
use crate::settings::controls::pill;
use crate::ui::*;
use nsh_core::prelude::*;

const WIDTH: f32 = 360.0;
/// The list scrolls past this height.
const MAX_LIST: f32 = 440.0;
/// The lines of a failure's output shown.
const DETAIL_LINES: usize = 6;

fn text_in(size: f32, weight: FontWeight) -> impl Fn(Text) -> Text {
    move |t: Text| t.font_family(move || SharedString::from(theme().font)).text_size(px(size)).font_weight(weight).text_color(tok(|t| t.panel_text))
}

/// How tall a row is: its two lines, and a failure's message and output.
fn row_height(j: &Job) -> f32 {
    // Padding 14, the name 17, the version 14, the gap between them.
    let base = if j.version.is_empty() { 34.0 } else { 52.0 };
    if j.status != "failed" {
        return base;
    }
    base + 20.0 + j.detail.iter().take(DETAIL_LINES).count() as f32 * 15.0 + if j.detail.is_empty() { 0.0 } else { 12.0 }
}

fn state_text(j: &Job) -> String {
    match (j.status.as_str(), j.progress) {
        ("queued", _) => "Up next".into(),
        ("installing", p) if p >= 0.0 => format!("{}%", (p * 100.0).round() as i32),
        ("installing", _) => "Installing…".into(),
        ("installed", _) if j.id.starts_with("winget:") => "Updated".into(),
        ("installed", _) => "Installed".into(),
        _ => "Failed".into(),
    }
}

fn row(job: ReadSignal<Job>) -> View {
    let hovered = signal(false);
    let j = move || job.get();
    let finished = move || matches!(j().status.as_str(), "installed" | "failed");
    let can_launch = move || j().status == "installed" && j().icon_key.as_deref().is_some_and(|k| k.starts_with("aumid:"));
    let icon_url = move || j().icon_key.as_deref().and_then(app_icon);
    let failed = move || j().status == "failed";
    let detail = move || j().detail.into_iter().take(DETAIL_LINES).collect::<Vec<_>>();
    view()
        .px(px(10.0))
        .py(px(7.0))
        .gap(px(3.0))
        .rounded(px(10.0))
        .bg(move || if hovered.get() && can_launch() { theme().panel_row_hover } else { theme().panel_row })
        .on_mouse_enter(move |_: &MouseEvent| hovered.set(true))
        .on_mouse_leave(move |_: &MouseEvent| hovered.set(false))
        .on_press(move || {
            if can_launch() {
                let id = j().id;
                std::thread::spawn(move || {
                    if let Err(e) = installs::installs_launch(id) {
                        log::warn!("installs: {e}");
                    }
                });
            }
        })
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(view().w(px(16.0)).h(px(16.0)).child(when(
                    move || icon_url().is_some(),
                    move || image(move || SharedString::from(icon_url().unwrap_or_default())).w(px(16.0)).h(px(16.0)),
                )))
                .child(text_in(13.0, FontWeight::MEDIUM)(text(move || SharedString::from(j().name))).flex_1().min_w(px(0.0)).number_of_lines(1))
                .child(
                    text_in(12.0, FontWeight::MEDIUM)(text(move || SharedString::from(state_text(&j()))))
                        .text_color(move || {
                            let t = theme();
                            match j().status.as_str() {
                                "failed" => t.status_danger,
                                "queued" => fade(t.panel_text, 0.5),
                                _ => t.panel_text,
                            }
                        })
                        .hide_if(move || hovered.get() && finished()),
                )
                // Dismiss a finished row (on hover).
                .child(
                    view()
                        .w(px(22.0))
                        .h(px(22.0))
                        .rounded(px(6.0))
                        .items_center()
                        .justify_center()
                        .hover(|s| s.bg(tok(|t| t.panel_row_hover)))
                        .on_press(move || installs::installs_dismiss(j().id))
                        .hide_if(move || !(hovered.get() && finished()))
                        .child(icon("install-cross", 12.0, tok(|t| t.panel_text))),
                ),
        )
        .child(
            text_in(11.0, FontWeight::NORMAL)(text(move || SharedString::from(j().version)))
                .pl(px(24.0))
                .number_of_lines(1)
                .opacity(0.55)
                .hide_if(move || j().version.is_empty()),
        )
        // What went wrong: in words, then what the installer said last.
        .child(
            text_in(12.0, FontWeight::NORMAL)(text(move || SharedString::from(j().message)))
                .pl(px(24.0))
                .number_of_lines(2)
                .text_color(tok(|t| t.status_danger))
                .hide_if(move || !failed() || j().message.is_empty()),
        )
        .child(
            view()
                .ml(px(24.0))
                .mt(px(2.0))
                .px(px(8.0))
                .py(px(3.0))
                .rounded(px(6.0))
                .bg(tok(|t| t.panel_control))
                .hide_if(move || !failed() || j().detail.is_empty())
                .child(each(
                    move || detail().into_iter().enumerate().collect::<Vec<_>>(),
                    |(i, _): &(usize, String)| *i,
                    |line, _| text_in(10.5, FontWeight::NORMAL)(text(move || SharedString::from(line.get().1))).number_of_lines(1).opacity(0.75).into_element(),
                )),
        )
}

/// The popup (popup.rs, "installs").
pub fn installs() -> impl IntoElement {
    let state = hub::subscribe::<InstallsState>("installs");
    let jobs = move || state.with(|s| s.as_ref().map(|s| s.jobs.clone()).unwrap_or_default());
    // Updates listed but not in this batch: still to do.
    let more = move || {
        state.with(|s| {
            s.as_ref().map_or(0, |s| s.updates.packages.iter().filter(|p| !s.jobs.iter().any(|j| j.id == format!("winget:{}", p.id))).count())
        })
    };
    let summary = move || {
        let all = jobs();
        let done = all.iter().filter(|j| matches!(j.status.as_str(), "installed" | "failed")).count();
        let failed = all.iter().filter(|j| j.status == "failed").count();
        let mut parts = vec![format!("{done} of {} done", all.len())];
        if failed > 0 {
            parts.push(format!("{failed} failed"));
        }
        SharedString::from(if all.is_empty() { "Nothing installing".to_string() } else { parts.join(" · ") })
    };
    let list_height = move || jobs().iter().map(row_height).sum::<f32>() + jobs().len().saturating_sub(1) as f32 * 4.0;
    view()
        .w(px(WIDTH))
        .p(px(14.0))
        .gap(px(10.0))
        .child(
            view()
                .gap(px(2.0))
                .px(px(4.0))
                .child(text_in(15.0, FontWeight::MEDIUM)(text("Installs")))
                .child(text_in(12.0, FontWeight::NORMAL)(text(summary)).opacity(0.6)),
        )
        .child(
            scroll()
                .h(move || px(list_height().min(MAX_LIST)))
                .child(view().gap(px(4.0)).child(each(jobs, |j: &Job| j.id.clone(), |j, _| row(j).into_element()))),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .px(px(4.0))
                .hide_if(move || more() == 0)
                .child(
                    text_in(12.0, FontWeight::NORMAL)(text(move || {
                        let n = more();
                        SharedString::from(if n == 1 { "1 more update available".to_string() } else { format!("{n} more updates available") })
                    }))
                    .flex_1()
                    .opacity(0.7),
                )
                .child(pill("Updates…", false, || {
                    crate::popup::close(false);
                    crate::ipc::open_settings("updates");
                })),
        )
}
