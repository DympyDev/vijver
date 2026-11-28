//! Pond's installs/SidebarCard.qml (the Svelte port's `InstallsCard.svelte`): one 40 px
//! row per install (winget upgrades started from the updates, or anything fed through
//! `vijver-rs ipc installs update`). Hidden while there are none. Finished rows can be
//! dismissed on hover; an installed app opens from its name.

use crate::hub::{self, AppHandle};
use crate::services::installs::{self, InstallsState, Job};
use crate::ui::*;
use nsh_core::prelude::*;

const ROW: f32 = 40.0;

/// Pond's installs/Indicator.qml: a ring filling with the progress while installing
/// (an empty ring when it's unknown), as an SVG drawn natively; its colour is baked in,
/// so it's made again when the progress or the theme changes.
fn ring(progress: f32, color: Rgba) -> String {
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

fn summary(j: &Job) -> String {
    match j.status.as_str() {
        "installed" => "Installed".into(),
        "failed" => "Failed".into(),
        _ if j.progress < 0.0 => "Installing".into(),
        _ => format!("Installing {}%", (j.progress * 100.0).round()),
    }
}

fn row(job: ReadSignal<Job>, index: ReadSignal<usize>, turn: Signal<u32>) -> View {
    let hovered = signal(false);
    let j = move || job.get();
    let can_launch = move || j().status == "installed" && j().icon_key.as_deref().is_some_and(|k| k.starts_with("aumid:"));
    let icon_url = move || j().icon_key.as_deref().and_then(app_icon);
    let width = move || card_width();
    view()
        .absolute()
        .left(px(0.0))
        .top(move || px(4.0 + index.get() as f32 * ROW))
        .w(move || px(width()))
        .h(px(ROW))
        .on_mouse_enter(move |_: &MouseEvent| hovered.set(true))
        .on_mouse_leave(move |_: &MouseEvent| hovered.set(false))
        .child(
            // The app's name (and icon); an installed app opens from it.
            view()
                .absolute()
                .left(px(4.0))
                .top(px(0.0))
                .h(px(ROW))
                .w(move || px((width() - 48.0).max(0.0)))
                .px(px(12.0))
                .rounded(px(12.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .opacity(move || 1.0 - ramp(progress(), 0.0, 0.3))
                .hover(move |s| s.bg(move || if can_launch() { theme().el.row_hover } else { fade(theme().el.row_hover, 0.0) }))
                .on_press(move || {
                    if can_launch() {
                        let id = j().id;
                        std::thread::spawn(move || {
                            if let Err(e) = installs::installs_launch(AppHandle, id) {
                                log::warn!("installs: {e}");
                            }
                        });
                    }
                })
                .child(when(move || icon_url().is_some(), move || image(move || SharedString::from(icon_url().unwrap_or_default())).w(px(16.0)).h(px(16.0))))
                // Shrinks to the row, so a long name ends in "…" before the state.
                .child(
                    label(move || SharedString::from(j().name))
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(px(13.0))
                        .font_weight(FontWeight::MEDIUM)
                        .number_of_lines(1)
                        .text_color(tok(|t| t.text)),
                ),
        )
        .child(
            // The state at the end: progress, done or failed; dismiss on hover when finished.
            view()
                .absolute()
                .top(px(0.0))
                .left(move || px(width() - 44.0))
                .w(px(40.0))
                .h(px(ROW))
                .items_center()
                .justify_center()
                .child(
                    image(move || SharedString::from(ring(j().progress, theme().card_text)))
                        .w(px(16.0))
                        .h(px(16.0))
                        .rotate(move || nsh_core::geometry::deg(if j().progress < 0.0 { turn.get() as f32 * 45.0 } else { 0.0 }))
                        .hide_if(move || j().status != "installing"),
                )
                .child(icon("install-check", 16.0, tok(|t| t.card_text)).hide_if(move || j().status != "installed" || hovered.get()))
                .child(
                    label("!")
                        .w(px(16.0))
                        .text_center()
                        .text_size(px(16.0))
                        .line_height(px(16.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(tok(|t| t.status_danger))
                        .hide_if(move || j().status != "failed" || hovered.get()),
                )
                .child(
                    view()
                        .absolute()
                        .inset_0()
                        .rounded(px(12.0))
                        .items_center()
                        .justify_center()
                        .hover(|s| s.bg(tok(|t| t.el.row_hover)))
                        .hide_if(move || j().status == "installing" || !hovered.get())
                        .on_press(move || installs::installs_dismiss(AppHandle, j().id))
                        .child(icon("install-cross", 16.0, tok(|t| t.text))),
                ),
        )
}

pub fn installs_card() -> impl IntoElement {
    let state = hub::subscribe::<InstallsState>("installs");
    let jobs = move || state.get().map(|s| s.jobs).unwrap_or_default();
    // The arc of an install without progress turns in 45° steps, 8 a second, only
    // while one runs: a smooth spin would redraw the sidebar every frame.
    let turn = signal(0u32);
    set_interval(std::time::Duration::from_millis(125), move || {
        if untracked(|| jobs().iter().any(|j| j.status == "installing" && j.progress < 0.0)) {
            turn.update(|t| *t = (*t + 1) % 8);
        }
    });
    card()
        .h(move || px(8.0 + jobs().len() as f32 * ROW))
        .hide_if(move || jobs().is_empty())
        .child(each(jobs, |j: &Job| j.id.clone(), move |j, i| row(j, i, turn)))
}
