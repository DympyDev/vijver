//! Pond's notifications/SidebarCard.qml: a 48 px summary row (bell, count, the latest senders' icons) that opens the
//! notification center centred on the card, and, while the sidebar is expanded, an
//! inline preview of a newly arrived notification (the service's "transient", for the
//! screen that had the focus). Collapsed, arrivals show as a toast beside the sidebar
//! instead (`toast.rs`).

use std::collections::HashSet;
use std::time::Duration;

use super::SidebarCx;
use crate::config::Config;
use crate::hub;
use crate::services::notifications::{self, Item, NotificationsState};
use crate::ui::*;
use nsh_core::prelude::*;

/// Pond recentApps: up to five distinct senders, newest first.
fn recent_apps(items: &[Item]) -> Vec<Item> {
    let mut seen = HashSet::new();
    items
        .iter()
        .filter(|n| seen.insert(if n.aumid.is_empty() { n.app.to_lowercase() } else { n.aumid.to_lowercase() }))
        .take(5)
        .cloned()
        .collect()
}

fn sender_icon(state: &NotificationsState, aumid: &str) -> Option<SharedString> {
    let icon = state.icons.get(aumid)?;
    icon.key.as_deref().and_then(app_icon).or_else(|| icon.url.clone().map(SharedString::from))
}

/// "Now", "5m", "2h", "3d" (the inline preview's time).
fn relative_time(time: i64, now: i64) -> String {
    let minutes = ((now - time) / 60_000).max(0);
    match minutes {
        0 => "Now".into(),
        m if m < 60 => format!("{m}m"),
        m if m < 1440 => format!("{}h", m / 60),
        m => format!("{}d", m / 1440),
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn act(f: impl FnOnce() -> Result<(), String> + Send + 'static) {
    std::thread::spawn(move || {
        if let Err(e) = f() {
            log::warn!("notifications: {e}");
        }
    });
}

/// Pond's inline notification card: sender and relative time, the message on up to
/// three lines, a dismiss button on hover; click to open the sender.
fn inline_card(item: Item, now: Signal<i64>) -> View {
    let hovered = signal(false);
    let id = item.id;
    let title = if item.title.is_empty() { item.app.clone() } else { item.title.clone() };
    let message = if item.body.is_empty() { item.title.clone() } else { item.body.clone() };
    let time = item.time;
    let ui = |content: SharedString| text(content).font_family(move || SharedString::from(theme().font)).text_size(px(13.0)).text_color(tok(|t| t.card_text));
    view()
        .w(move || px(expanded_width()))
        .p(px(12.0))
        .rounded(move || px(theme().card_radius))
        .bg(move || fade(theme().card_text, if hovered.get() { 0.14 } else { 0.1 }))
        .transition_colors()
        .on_mouse_enter(move |_: &MouseEvent| hovered.set(true))
        .on_mouse_leave(move |_: &MouseEvent| hovered.set(false))
        .on_press(move || {
            act(move || notifications::notifications_activate(id));
        })
        .child(
            view()
                .flex_row()
                .items_center()
                .h(px(14.0))
                .mt(px(2.0))
                .child(ui(title.into()).flex_1().number_of_lines(1).opacity(0.5))
                .child(
                    text(move || SharedString::from(relative_time(time, now.get())))
                        .font_family(move || SharedString::from(theme().font))
                        .text_size(px(13.0))
                        .text_color(tok(|t| t.card_text))
                        .ml(px(4.0))
                        .opacity(move || if hovered.get() { 0.0f32 } else { 0.5 }),
                ),
        )
        .child(ui(message.into()).mt(px(10.0)).font_weight(FontWeight::MEDIUM).line_height(px(19.0)).number_of_lines(3))
        .child(
            view()
                .absolute()
                .top(px(8.0))
                .right(px(8.0))
                .w(px(20.0))
                .h(px(20.0))
                .rounded(px(4.0))
                .items_center()
                .justify_center()
                .bg(tok(|t| t.el.dismiss_fill))
                .hover(|s| s.bg(tok(|t| t.el.dismiss_hover)))
                .hide_if(move || !hovered.get())
                .on_press(move || act(move || notifications::notifications_dismiss(id)))
                .child(icon("close", 14.0, tok(|t| t.on_accent))),
        )
}

pub fn notifications_card(cx: SidebarCx) -> impl IntoElement {
    let state = hub::subscribe::<NotificationsState>("notifications");
    let config = hub::subscribe::<Config>("config");
    let count_memo = computed(move || state.with(|s| s.as_ref().map_or(0, |s| s.items.len())));
    let count = move || count_memo.get();
    let empty = move || count() == 0;
    let unavailable = move || state.with(|s| s.as_ref().is_some_and(|s| !matches!(s.status, "ok" | "starting")));
    let center_open = move || crate::popup::current().is_some_and(|o| o.name == "notifications");
    let app_icons_memo = computed(move || {
        config.with(|c| {
            c.as_ref()
                .and_then(|c| c.widgets.get("notifications").and_then(|w| w.get("app_icons")).and_then(|v| v.as_bool()))
                .unwrap_or(true)
        })
    });
    let app_icons = move || app_icons_memo.get();

    // A new arrival for this screen, while the center isn't open.
    let transient_item = move || {
        if center_open() {
            return None;
        }
        let monitor = cx.monitor.get();
        state.with(|s| {
            let st = s.as_ref()?;
            let id = st.transient?;
            if st.transient_monitor != monitor {
                return None;
            }
            st.items.iter().find(|i| i.id == id).cloned()
        })
    };
    // Keep the last preview while it animates out; animate it in and out (Pond's 300 ms).
    let shown = signal(None::<Item>);
    let amount = signal(0.0f32);
    effect(move || {
        let t = transient_item();
        if let Some(item) = t.clone() {
            shown.set(Some(item));
        }
        animate_progress(amount, if t.is_some() { 1.0 } else { 0.0 });
    });
    let now = signal(now_ms());
    set_interval(Duration::from_secs(30), move || now.set(now_ms()));

    let inline = move || amount.get() * (1.0 - collapse_height(progress()));
    let preview_h = signal(76.0f32);
    let wp = move || collapse_width(progress());
    let caption = move || if empty() { "Notifications".to_string() } else { count().to_string() };
    let primary_w = move || 14.0 + if empty() { 0.0 } else { 2.0 + (caption().len() as f32 * 8.0).max(14.0) };
    let primary_x = move || lerp(16.0, (card_width() - primary_w()) / 2.0, wp()).round();
    let slot = element_ref();

    card()
        .h(move || px(48.0 + (47.0 + preview_h.get() - 48.0) * inline()))
        .child(
            view()
                .element_ref(&slot)
                .absolute()
                .left(px(0.0))
                .top(px(0.0))
                .right(px(0.0))
                .h(px(48.0))
                .on_press(move || {
                    // Pond: nothing to open while there's nothing (unless it can say why).
                    if empty() && !unavailable() {
                        return;
                    }
                    // The center opens centred on the card's summary row.
                    spawn(async move {
                        let y = slot.measure().await.map(|m| m.page.y.0 + 24.0);
                        crate::popup::toggle_at("notifications", cx, y);
                    });
                })
                .child(
                    view()
                        .absolute()
                        .top(px(17.0))
                        .h(px(14.0))
                        .left(move || px(primary_x()))
                        .flex_row()
                        .items_center()
                        .gap(px(2.0))
                        .opacity(move || if inline() >= 0.54 && count() == 1 { 0.5f32 } else { 1.0 })
                        .child(icon("bell", 14.0, tok(|t| fade(t.card_text, 0.72))))
                        .child(
                            label(move || SharedString::from(caption()))
                                .text_size(px(13.0))
                                .font_weight(FontWeight::MEDIUM)
                                .min_w(px(14.0))
                                .text_center()
                                .ml(move || px(if empty() { 6.0 } else { 0.0 }))
                                .text_color(move || {
                                    let t = theme();
                                    if empty() { t.card_text } else { fade(t.card_text, 0.72) }
                                })
                                .opacity(move || if unavailable() { 0.4f32 } else { 1.0 })
                                .hide_if(move || empty() && progress() >= 0.31),
                        ),
                )
                .child(
                    // The latest senders.
                    view()
                        .absolute()
                        .top(px(17.0))
                        .h(px(14.0))
                        .left(move || px(primary_x() + primary_w() + 8.0))
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .hide_if(move || empty() || progress() >= 0.31 || !app_icons())
                        .child(view().w(px(1.0)).h(px(14.0)).bg(tok(|t| t.el.divider)))
                        .child(each(
                            move || state.with(|s| s.as_ref().map(|s| recent_apps(&s.items)).unwrap_or_default()),
                            |i: &Item| i.aumid.clone() + &i.app,
                            move |i, index| {
                                let aumid = i.get_untracked().aumid;
                                let src = move || state.with(|s| s.as_ref().and_then(|s| sender_icon(s, &aumid)));
                                let src2 = src.clone();
                                let opacity = move || if index.get() == 0 { 1.0f32 } else { 0.4 };
                                view()
                                    .w(px(14.0))
                                    .h(px(14.0))
                                    .opacity(opacity)
                                    .child(when(move || src().is_some(), move || {
                                        let src = src2.clone();
                                        image(move || src().unwrap_or_default()).w(px(14.0)).h(px(14.0)).object_fit(ResizeMode::Contain)
                                    }))
                            },
                        )),
                ),
        )
        .child(
            // The inline preview of a new arrival.
            view()
                .absolute()
                .left(px(0.0))
                .top(move || px(47.0 + if inline() >= 0.54 { 0.0 } else { 4.0 }))
                .opacity(move || if inline() >= 0.54 { 1.0f32 } else { 0.0 })
                .pointer_events(move || if transient_item().is_some() && inline() > 0.5 { PointerEvents::Auto } else { PointerEvents::None })
                .transition()
                .on_layout(move |b: &Bounds<Points>| preview_h.set(b.size.height.0))
                .child(each(
                    move || shown.get().into_iter().collect::<Vec<_>>(),
                    |i: &Item| i.id,
                    move |i, _| inline_card(i.get_untracked(), now),
                )),
        )
}
