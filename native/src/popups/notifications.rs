//! Pond's notifications/CenterWindow.qml (the Svelte port's `NotificationCenter.svelte`
//! and `NotificationCard.svelte`): one notification shows as a single card; two or
//! more get a header ("N Notifications", Clear all) and a scrolling list (at most
//! 647 px tall). Explains why notifications are unavailable when they are. Runs on the
//! notifications service as it was (it mirrors the Action Center).
//!
//! Privacy: as in the service, notification text is never logged.

use crate::hub::{self, AppHandle};
use crate::services::notifications::{self, Item, NotificationsState};
use crate::ui::*;
use nsh_core::prelude::*;

const WIDTH: f32 = 280.0;
const LIST_MAX: f32 = 587.0;

/// About what the center measures, so it opens in place (it corrects itself on layout).
pub fn height(state: Option<&NotificationsState>) -> f32 {
    let n = state.map(|s| s.items.len()).unwrap_or(0) as f32;
    match n as usize {
        0 => 50.0,
        1 => 92.0,
        _ => 60.0 + (n * 92.0).min(LIST_MAX),
    }
}

/// Run a notifications command off the UI thread (activating waits for LeopardWM).
fn act(f: impl FnOnce() -> Result<(), String> + Send + 'static) {
    std::thread::spawn(move || {
        if let Err(e) = f() {
            log::warn!("notifications: {e}");
        }
    });
}

fn activate(id: u32) {
    // The service focused its app and then closed the center; the UI closes it here.
    crate::popup::close(false);
    act(move || notifications::notifications_activate(AppHandle, id));
}

fn dismiss(id: u32) {
    act(move || notifications::notifications_dismiss(AppHandle, id));
}

/// Leave this app's notifications out from now on (undo in Settings → System).
fn ignore(id: u32) {
    act(move || notifications::notifications_ignore(AppHandle, id));
}

fn ui(content: impl IntoReactive<SharedString>) -> Text {
    text(content)
        .font_family(move || SharedString::from(theme().font))
        .text_size(px(13.0))
        .text_color(tok(|t| t.panel_text))
}

/// Pond: the summary, else the app name; the body, else the summary.
fn title_of(n: &Item) -> String {
    if n.title.is_empty() { n.app.clone() } else { n.title.clone() }
}
fn message_of(n: &Item) -> String {
    if n.body.is_empty() { n.title.clone() } else { n.body.clone() }
}

/// The sender's Start-menu icon (crisp), else its package logo or registered icon.
fn sender_icon(state: &NotificationsState, aumid: &str) -> Option<String> {
    let icon = state.icons.get(aumid)?;
    icon.key.as_deref().and_then(app_icon).or_else(|| icon.url.clone())
}

/// Pond's notification card as a panel row: icon, sender, time (a dismiss button on
/// hover instead), the message on up to three lines; click to open the sender.
pub fn card(item: ReadSignal<Item>, state: ReadSignal<Option<NotificationsState>>, divider: impl Fn() -> bool + 'static) -> View {
    let hovered = signal(false);
    let n = move || item.get();
    let sender = move || state.get().and_then(|s| sender_icon(&s, &n().aumid));
    view()
        .w(px(WIDTH))
        .p(px(16.0))
        .on_mouse_enter(move |_: &MouseEvent| hovered.set(true))
        .on_mouse_leave(move |_: &MouseEvent| hovered.set(false))
        .on_press(move || activate(n().id))
        .child(
            // Pond: a 4 px inset, radius-10 hover fill.
            view()
                .absolute()
                .inset(px(4.0))
                .rounded(px(10.0))
                .bg(tok(|t| fade(t.panel_text, 0.08)))
                .opacity(move || if hovered.get() { 1.0f32 } else { 0.0 })
                .transition_opacity()
                .pointer_events(PointerEvents::None),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .h(px(16.0))
                .child(when(
                    move || sender().is_some(),
                    move || image(move || SharedString::from(sender().unwrap_or_default())).w(px(16.0)).h(px(16.0)).object_fit(ResizeMode::Contain),
                ))
                .child(view().w(px(16.0)).h(px(16.0)).rounded(px(4.0)).bg(tok(|t| fade(t.panel_text, 0.15))).hide_if(move || sender().is_some()))
                .child(ui(move || SharedString::from(title_of(&n()))).flex_1().number_of_lines(1).opacity(0.5))
                // On hover the time makes way for Ignore app (and the dismiss button).
                .child(
                    ui("Ignore app")
                        .ml(px(4.0))
                        .mr(px(28.0))
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .opacity(0.6)
                        .hover(|s| s.opacity(1.0))
                        .hide_if(move || !hovered.get())
                        .on_press(move || ignore(n().id)),
                )
                .child(ui(move || SharedString::from(crate::win::time_label(n().time))).ml(px(4.0)).opacity(0.5).hide_if(move || hovered.get())),
        )
        .child(
            ui(move || SharedString::from(message_of(&n())))
                .mt(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .line_height(px(16.0))
                .number_of_lines(3),
        )
        .child(view().absolute().left(px(16.0)).right(px(16.0)).bottom(px(0.0)).h(px(1.0)).bg(tok(|t| fade(t.panel_text, 0.1))).hide_if(move || !divider()))
        .child(
            // Dismiss, on hover.
            view()
                .absolute()
                .top(px(12.0))
                .right(px(12.0))
                .w(px(24.0))
                .h(px(24.0))
                .rounded(px(4.0))
                .items_center()
                .justify_center()
                .bg(tok(|t| t.el.dismiss_fill))
                .hover(|s| s.bg(tok(|t| t.el.dismiss_hover)))
                .opacity(move || if hovered.get() { 1.0f32 } else { 0.0 })
                .hide_if(move || !hovered.get())
                .on_press(move || dismiss(n().id))
                .child(icon("close", 16.0, tok(|t| t.on_accent))),
        )
}

pub fn center() -> impl IntoElement {
    let state = hub::subscribe::<NotificationsState>("notifications");
    let s = move || state.get().unwrap_or_default();
    let items = move || s().items;
    let count = move || s().items.len();
    let ok = move || matches!(s().status, "ok" | "starting");

    // Pond closes the center when the last notification goes.
    let had_items = signal(false);
    effect(move || {
        if count() > 0 {
            had_items.set(true);
        } else if had_items.get_untracked() {
            crate::popup::close(false);
        }
    });

    let list = move || {
        view()
            .child(
                view()
                    .h(px(60.0))
                    .mx(px(16.0))
                    .pt(px(16.0))
                    .flex_row()
                    .justify_between()
                    .items_start()
                    .border_b(px(1.0))
                    .border_color(tok(|t| fade(t.panel_text, 0.1)))
                    .child(
                        text(move || SharedString::from(format!("{} Notifications", count())))
                            .font_family(move || SharedString::from(theme().font_display))
                            .text_size(px(20.0))
                            .line_height(px(28.0))
                            .text_color(tok(|t| t.panel_text)),
                    )
                    .child(
                        ui("Clear all")
                            .mt(px(5.0))
                            .font_weight(FontWeight::MEDIUM)
                            .opacity(0.5)
                            .hover(|st| st.opacity(1.0))
                            .on_press(|| act(notifications::notifications_clear)),
                    ),
            )
            .child(
                scroll().max_h(px(LIST_MAX)).child(view().child(each(
                    items,
                    |i: &Item| i.id,
                    move |i, index| card(i, state, move || index.get() + 1 < count()),
                ))),
            )
    };

    let note = |lines: Vec<(&'static str, bool)>| {
        let mut v = view().p(px(16.0)).gap(px(8.0));
        for (line, strong) in lines {
            v = v.child(ui(line).line_height(px(18.0)).font_weight(if strong { FontWeight::SEMIBOLD } else { FontWeight::NORMAL }));
        }
        v
    };

    view()
        .w(px(WIDTH))
        .child(when(move || ok() && count() >= 2, list))
        .child(each(
            move || if ok() && count() == 1 { items() } else { Vec::new() },
            |i: &Item| i.id,
            move |i, _| card(i, state, || false),
        ))
        .child(when(move || ok() && count() == 0, move || ui("No notifications").p(px(16.0)).opacity(0.6)))
        .child(when(
            move || s().status == "no-identity",
            move || {
                note(vec![
                    ("Notifications need package identity.", true),
                    ("Windows only lets packaged apps read the notification center. Register the native app's sparse package (native\\scripts\\identity.ps1, Developer Mode on), then restart it.", false),
                ])
            },
        ))
        .child(when(
            move || s().status == "denied",
            move || {
                note(vec![("Vijver can't read notifications.", true), ("Allow notification access for Vijver in Windows Settings.", false)]).child(
                    ui("Open notification access settings")
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(tok(|t| t.accent))
                        .on_press(|| {
                            let _ = crate::services::open_uri("ms-settings:privacy-notifications");
                        }),
                )
            },
        ))
        .child(when(move || s().status == "error", move || note(vec![("Notifications are unavailable right now; the log has details.", false)])))
}
