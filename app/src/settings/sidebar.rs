//! Settings → Sidebar, the widget manager: which screens get a sidebar and whether it
//! starts expanded; the widgets in it, Top then Bottom in order (arrows move them, also
//! from one stack to the other; − takes one out); the widgets to add, searchable, with
//! installing from a .zip, updates and the widgets folder under them. Each widget opens
//! a page of its own: in the sidebar or not and where, whether it stays while collapsed, its permissions, its settings (saved under `[widgets.<name>]` in
//! config.toml), updates and removal.

use nsh_core::element::input;
use nsh_core::prelude::*;

use super::controls::*;
use super::widgets::{self, Info, Kind, Setting};
use crate::config::Config;
use crate::hub;
use crate::services::apps::{self, App};
use crate::ui::*;
use serde_json::Value;

#[derive(Clone, Copy, PartialEq)]
enum Place {
    Top,
    Bottom,
    Off,
}

fn save_list(key: &'static str, list: Vec<String>) {
    std::thread::spawn(move || {
        if let Err(e) = crate::config::set_value(key, widgets::strings_item(&list)) {
            log::warn!("settings: {key}: {e}");
        }
    });
}

/// The known widgets in each stack (a name in both shows in the top one, as the
/// sidebar does).
fn stacks(c: &Config, all: &[Info]) -> (Vec<String>, Vec<String>) {
    let known = |n: &String| all.iter().any(|w| &w.name == n);
    let mut top: Vec<String> = Vec::new();
    for n in c.sidebar.cards.iter().filter(|n| known(n)) {
        if !top.contains(n) {
            top.push(n.clone());
        }
    }
    let mut bottom: Vec<String> = Vec::new();
    for n in c.sidebar.bottom.iter().filter(|n| known(n) && !top.contains(n)) {
        if !bottom.contains(n) {
            bottom.push(n.clone());
        }
    }
    (top, bottom)
}

/// Write the stacks that changed, keeping names this version doesn't know where they
/// were (a newer widget, say).
fn set_stacks(c: &Config, all: &[Info], top: Vec<String>, bottom: Vec<String>) {
    let (old_top, old_bottom) = stacks(c, all);
    let unknown = |list: &[String]| list.iter().filter(|n| !all.iter().any(|w| &w.name == *n)).cloned().collect::<Vec<_>>();
    let mut writes = Vec::new();
    if top != old_top {
        writes.push(("sidebar.cards", [top, unknown(&c.sidebar.cards)].concat()));
    }
    if bottom != old_bottom {
        writes.push(("sidebar.bottom", [bottom, unknown(&c.sidebar.bottom)].concat()));
    }
    // Moving a widget must not publish half a layout (missing or duplicate cards).
    std::thread::spawn(move || {
        if let Err(e) = crate::config::edit(|doc| {
            for (key, list) in writes {
                crate::config::put(doc, key, widgets::strings_item(&list))?;
            }
            Ok(())
        }) {
            log::warn!("sidebar: {e}");
        }
    });
}

// ---------- the fields ----------

fn apps_field(widget: String, max: usize, current: impl Fn() -> Vec<String> + 'static) -> View {
    let current = {
        let m = computed(current);
        move || m.get()
    };
    let index = signal(Vec::<App>::new());
    spawn(async move {
        if let Ok(list) = blocking(apps::launcher_apps).await {
            index.set(list);
        }
    });
    let query = signal(String::new());
    let name_of = move |id: &str| index.get().into_iter().find(|a| a.id == id).map(|a| a.name).unwrap_or_else(|| format!("{id} (not installed)"));
    let save = {
        let widget = widget.clone();
        move |list: Vec<String>| widgets::set(&widget, "apps", widgets::strings_item(&list))
    };
    let save2 = save.clone();
    let matches = move || {
        let q = query.get();
        if q.trim().is_empty() {
            return Vec::new();
        }
        let pinned = current();
        let mut found: Vec<(f32, App)> = index
            .get()
            .into_iter()
            .filter(|a| !pinned.contains(&a.id))
            .filter_map(|a| {
                let s = crate::launcher::search::score(&q, &a.name);
                (s >= 0.0).then_some((s, a))
            })
            .collect();
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        found.into_iter().take(5).map(|(_, a)| a).collect::<Vec<_>>()
    };
    view()
        .gap(px(6.0))
        .child(each(
            move || current().into_iter().enumerate().collect::<Vec<_>>(),
            |(i, id): &(usize, String)| (*i, id.clone()),
            move |item, _| {
                let (i, id) = item.get_untracked();
                let save = save.clone();
                view()
                    .h(px(36.0))
                    .px(px(12.0))
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .rounded(px(10.0))
                    .bg(tok(|t| fade(t.panel_text, 0.06)))
                    .child(ui(move || SharedString::from(name_of(&id)), 13.0).flex_1().number_of_lines(1))
                    .child(ui("×", 16.0).opacity(0.6).hover(|s| s.opacity(1.0)).on_press(move || {
                        let mut list = current();
                        if i < list.len() {
                            list.remove(i);
                        }
                        save(list);
                    }))
            },
        ))
        .child(
            view().h(px(36.0)).rounded(px(10.0)).bg(tok(|t| fade(t.panel_text, 0.08))).hide_if(move || current().len() >= max).child(
                input()
                    .absolute()
                    .inset_0()
                    .px(px(12.0))
                    .placeholder("Add an app…")
                    .placeholder_color(move || Hsla::from(fade(theme().text, 0.4)))
                    .font_family(move || SharedString::from(theme().font))
                    .text_size(px(13.0))
                    .text_color(tok(|t| t.text))
                    .value(move || query.get())
                    .on_change(move |s: &str| query.set(s.to_string())),
            ),
        )
        .child(each(matches, |a: &App| a.id.clone(), move |a, _| {
            let app = a.get_untracked();
            let save = save2.clone();
            view()
                .h(px(32.0))
                .px(px(12.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .rounded(px(8.0))
                .hover(|s| s.bg(tok(|t| t.panel_row_hover)))
                .on_press(move || {
                    let mut list = current();
                    list.push(app.id.clone());
                    query.set(String::new());
                    save(list);
                })
                .child(ui("+", 14.0).opacity(0.6))
                .child(ui(a.get_untracked().name, 13.0))
        }))
}

/// One setting of `widget`.
fn field_for(widget: String, setting: Setting, config: ReadSignal<Option<Config>>) -> View {
    let c = move || config.get().unwrap_or_default();
    let label_col = view()
        .flex_1()
        .gap(px(2.0))
        .child(ui(setting.label.clone(), 14.0))
        .child(ui(setting.note.clone().unwrap_or_default(), 12.0).opacity(0.5).hide_if({
            let empty = setting.note.is_none();
            move || empty
        }));
    let (w, s) = (widget.clone(), setting.clone());
    let current = move || widgets::value(&c(), &w, &s);
    let control: AnyElement = match setting.kind.clone() {
        Kind::Toggle(_) => {
            let w = widget.clone();
            let key = setting.key.clone();
            let current = current.clone();
            let on = computed(move || current().as_bool().unwrap_or(false));
            toggle(move || on.get(), || false, 0.12, move |on| widgets::set(&w, &key, toml_edit::value(on))).into_element()
        }
        Kind::Choice { options, .. } => {
            let w = widget.clone();
            let key = setting.key.clone();
            let (w2, s2) = (widget.clone(), setting.clone());
            let cur = move || widgets::value(&config.get().unwrap_or_default(), &w2, &s2).as_str().unwrap_or("").to_string();
            choice(options, cur, move |v| widgets::set(&w, &key, toml_edit::value(v))).into_element()
        }
        Kind::Number { min, max, step, unit, zero, .. } => {
            let w = widget.clone();
            let key = setting.key.clone();
            let (w2, s2) = (widget.clone(), setting.clone());
            let cur = move || widgets::number_of(&widgets::value(&config.get().unwrap_or_default(), &w2, &s2));
            let (w3, k3) = (w.clone(), key.clone());
            stepper(cur, min, max, step, unit, zero, move |v| widgets::set(&w3, &k3, widgets::number_item(v))).into_element()
        }
        Kind::Text { placeholder, .. } => {
            let w = widget.clone();
            let key = setting.key.clone();
            let (w2, s2) = (widget.clone(), setting.clone());
            let cur = move || config.with(|c| widgets::value(c.as_ref().unwrap_or(&Config::default()), &w2, &s2).as_str().unwrap_or("").to_string());
            view().w(px(220.0)).child(field(cur, placeholder, move |v| widgets::set(&w, &key, toml_edit::value(v.trim())))).into_element()
        }
        Kind::Apps { max } => {
            let (w2, s2) = (widget.clone(), setting.clone());
            let cur = move || {
                widgets::value(&config.get().unwrap_or_default(), &w2, &s2)
                    .as_array()
                    .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
                    .unwrap_or_default()
            };
            return view().gap(px(8.0)).child(label_col).child(apps_field(widget, max, cur));
        }
    };
    view().flex_row().items_center().gap(px(12.0)).child(label_col).child(control)
}

// ---------- the page ----------

// ---------- permission consent ----------

/// A third-party widget's consent, live (`widget-consents`).
fn consent_state(name: String, manifest: Value) -> impl Fn() -> crate::widgets::Consent + Copy + 'static {
    let consents = hub::subscribe::<crate::widgets::Consents>("widget-consents");
    let files = hub::subscribe::<crate::services::widget_watch::WidgetFiles>("widget-files");
    let revisions = hub::subscribe::<u64>("widgets-revision");
    let state = computed(move || {
        let _ = (files.get(), revisions.get());
        crate::widgets::consent_of(&name, &manifest, &consents.get().unwrap_or_default())
    });
    move || state.get()
}

/// "Needs permission" by the widget's name while it waits for your OK.
fn pending_tag(name: String, third_party: bool) -> View {
    let manifest = if third_party { crate::widgets::manifest_of(&name) } else { None };
    let Some(manifest) = manifest else { return view() };
    let state = consent_state(name, manifest);
    view()
        .px(px(6.0))
        .h(px(18.0))
        .justify_center()
        .rounded(px(9.0))
        .bg(tok(|t| fade(t.status_warning, 0.2)))
        .hide_if(move || state() != crate::widgets::Consent::Pending)
        .child(ui("Needs permission", 11.0).font_weight(FontWeight::MEDIUM).text_color(tok(|t| t.status_warning)))
}

/// What the widget asks for that needs your OK, and Allow / Withdraw. Consent covers exactly this list: if the widget asks for more later, it
/// waits for your OK again.
fn consent_block(name: String, manifest: Value) -> View {
    use crate::widgets::{Asks, Consent};
    // Only for a widget that asks for something (the caller checks).
    let asks = Asks::of(&manifest);
    let id = crate::widgets::consent_key(&name, &manifest);
    let signature = crate::widgets::approval(&name, &manifest);
    let state = consent_state(name, manifest);
    let granted = move || state() == Consent::Granted;
    let mut lines = view().flex_1().gap(px(3.0)).child(
        ui(move || SharedString::from(if granted() { "Allowed" } else { "This widget asks to" }), 13.0).font_weight(FontWeight::MEDIUM),
    );
    let note = |text: String| ui(text, 12.0).line_height(px(17.0)).opacity(0.7);
    if !asks.fetch.is_empty() {
        lines = lines.child(note(format!("connect to {}", asks.fetch.join(", "))));
    }
    if !asks.exec.is_empty() {
        lines = lines.child(note(format!("run {}, with any arguments, as you", asks.exec.join(", "))));
    }
    if let Some(cmd) = &asks.backend {
        lines = lines.child(note(format!("keep running {cmd} in the background while it's shown, as you")));
    }
    if asks.backend.is_some() {
        lines = lines.child(note("A changed backend needs your permission again.".into()));
    }
    if id.starts_with("dev:") {
        lines = lines.child(note("This approval applies only to the linked development folder.".into()));
    }
    if let Err(e) = &signature { lines = lines.child(note(e.clone())); }
    let unavailable = signature.is_err();
    let set = move |allow: bool| {
        let (id, signature) = (id.clone(), signature.clone());
        std::thread::spawn(move || {
            if let Err(e) = crate::widgets::set_consent(&id, if allow { signature.ok() } else { None }) {
                log::warn!("widget consent: {e}");
            }
        });
    };
    let set = std::rc::Rc::new(set);
    let (allow, withdraw) = (set.clone(), set);
    view()
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .p(px(12.0))
        .rounded(px(12.0))
        .bg(move || if granted() { fade(theme().panel_text, 0.06) } else { fade(theme().status_warning, 0.12) })
        .child(lines)
        .child(pill("Allow", true, move || allow(true)).hide_if(move || unavailable || granted()))
        .child(pill("Withdraw", false, move || withdraw(false)).hide_if(move || !granted()))
}

// ---------- installing, updating, removing (services/widget_install.rs) ----------

/// Run a blocking install call on a thread.
fn in_background(f: impl FnOnce() + Send + 'static) {
    drop(blocking(f));
}

/// A newer version from the widget's update file: Update downloads it and offers it
/// right here (what it is, what it asks for, Update or Cancel), then says how it went.
fn update_block(id: String, version: String) -> View {
    use crate::services::widget_install::{Offer, UpdatesState};
    let updates = hub::subscribe::<UpdatesState>("widget-updates");
    let offer = hub::subscribe::<Offer>("widget-offer");
    let (id1, id2, id3, id4) = (id.clone(), id.clone(), id.clone(), id.clone());
    let available = computed(move || updates.get().and_then(|u| u.available.get(&id1).cloned()));
    let error = computed(move || updates.get().and_then(|u| u.errors.get(&id2).cloned()));
    // Its download, offered: shown below in place of the Update row.
    let offered = computed(move || offer.get().and_then(|o| o.inspection).is_some_and(|i| i.id == id4));
    let downloading = signal(false);
    // Pressed here: what happened (downloaded, updated, or why not) shows here too.
    let asked = signal(false);
    let message = computed(move || if asked.get() { offer.get().and_then(|o| o.message) } else { None });
    view()
        .gap(px(6.0))
        // Nothing to say: no gap of its own in the row's body either.
        .hide_if(move || available.get().is_none() && error.get().is_none() && !offered.get() && message.get().is_none())
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .p(px(12.0))
                .rounded(px(12.0))
                .bg(tok(|t| fade(t.accent, 0.12)))
                .hide_if(move || available.get().is_none() || offered.get())
                .child(
                    view()
                        .flex_1()
                        .gap(px(3.0))
                        .child(
                            ui(
                                move || {
                                    let v = available.get().map(|a| a.version).unwrap_or_default();
                                    SharedString::from(if version.is_empty() { format!("Version {v} is available") } else { format!("Version {v} is available (you have {version})") })
                                },
                                13.0,
                            )
                            .font_weight(FontWeight::MEDIUM),
                        )
                        .child(ui(move || SharedString::from(available.get().map(|a| a.notes).unwrap_or_default()), 12.0).line_height(px(17.0)).opacity(0.7)),
                )
                .child(pill(move || SharedString::from(if downloading.get() { "Downloading…" } else { "Update" }), true, move || {
                    if downloading.get_untracked() {
                        return;
                    }
                    downloading.set(true);
                    asked.set(true);
                    let id = id3.clone();
                    spawn(async move {
                        let _ = blocking(move || crate::services::widget_install::download_update(&id)).await;
                        downloading.set(false);
                    });
                })),
        )
        .child(offer_panel(Some(id)))
        .child(ui(move || SharedString::from(message.get().unwrap_or_default()), 13.0).px(px(4.0)).hide_if(move || message.get().is_none()))
        .child(
            ui(move || SharedString::from(format!("Couldn't check for updates: {}", error.get().unwrap_or_default())), 12.0)
                .opacity(0.6)
                .hide_if(move || error.get().is_none()),
        )
}

/// What's offered to install (a picked .zip, or an update downloaded): what it is, what
/// it asks for, and Install (Update) or Cancel. `only`: just an offer of that widget
/// (on its own page); `None` for any (Settings → Sidebar).
fn offer_panel(only: Option<String>) -> impl IntoElement {
    use crate::services::widget_install::{self as install, Offer};
    let offer = hub::subscribe::<Offer>("widget-offer");
    let inspection = computed(move || offer.get().and_then(|o| o.inspection).filter(|i| only.as_ref().is_none_or(|id| *id == i.id)));
    let installing = signal(false);

    each(
        move || inspection.get().into_iter().collect::<Vec<_>>(),
        |i: &install::Inspection| i.token.clone(),
        move |i, _| {
            let i = i.get_untracked();
            let note = |text: String| ui(text, 12.0).line_height(px(17.0)).opacity(0.7);
            let mut what = view()
                .flex_1()
                .gap(px(3.0))
                .child(ui(i.name.clone(), 14.0).font_weight(FontWeight::SEMIBOLD))
                .child(note(format!(
                    "{} · {} files, {}",
                    [(!i.version.is_empty()).then(|| format!("version {}", i.version)), (!i.author.is_empty()).then(|| format!("by {}", i.author))]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(", "),
                    i.files,
                    size(i.bytes)
                )));
            if !i.description.is_empty() {
                what = what.child(note(i.description.clone()));
            }
            what = what.child(note(match &i.replaces {
                Some(v) => format!("Replaces the installed {v}; its settings and data stay."),
                None => "New widget.".into(),
            }));
            let asks = &i.asks;
            if asks.is_empty() && !i.open {
                what = what.child(note("It doesn't ask for any permissions.".into()));
            } else {
                what = what.child(note("It will ask to:".into()));
                if !asks.fetch.is_empty() {
                    what = what.child(note(format!("· connect to {}", asks.fetch.join(", "))));
                }
                if !asks.exec.is_empty() {
                    what = what.child(note(format!("· run {}, with any arguments", asks.exec.join(", "))));
                }
                if let Some(cmd) = &asks.backend {
                    what = what.child(note(format!("· keep running {cmd} in the background")));
                }
                if i.open {
                    what = what.child(note("· open links in your browser".into()));
                }
                if !asks.is_empty() {
                    what = what.child(note(if i.permissions_changed {
                        "The permissions or backend changed. Review and allow them again after updating.".into()
                    } else if i.replaces.is_some() {
                        "The same as the installed version's, so what you allowed stays.".into()
                    } else {
                        "You'll be asked to allow these before it can use them.".into()
                    }));
                }
            }
            let label = if i.replaces.is_some() { "Update" } else { "Install" };
            view()
                .flex_row()
                .gap(px(12.0))
                .p(px(14.0))
                .rounded(px(12.0))
                .bg(tok(|t| fade(t.accent, 0.12)))
                .child(what)
                .child(
                    view()
                        .gap(px(6.0))
                        .child(pill(move || SharedString::from(if installing.get() { "Installing…" } else { label }), true, move || {
                            if installing.get_untracked() {
                                return;
                            }
                            installing.set(true);
                            spawn(async move {
                                let _ = blocking(install::install_offer).await;
                                installing.set(false);
                            });
                        }))
                        .child(pill("Cancel", false, || in_background(install::cancel_offer))),
                )
        },
    )
}

/// Remove an installed widget (to the Recycle Bin): click twice.
fn remove_row(id: String) -> View {
    let confirm = signal(false);
    let error = signal(String::new());
    view()
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .child(
            pill(move || SharedString::from(if confirm.get() { "Click again to remove" } else { "Remove widget" }), false, move || {
                if !confirm.get_untracked() {
                    confirm.set(true);
                    set_timeout(std::time::Duration::from_secs(3), move || confirm.set(false));
                    return;
                }
                let id = id.clone();
                confirm.set(false);
                error.set(String::new());
                spawn(async move {
                    if let Err(e) = blocking(move || crate::services::widget_install::remove(&id)).await.unwrap_or_else(|_| Err("Removal failed.".into())) {
                        log::warn!("widget remove: {e}");
                        error.set(e);
                    }
                });
            })
            .flex_shrink(0.0),
        )
        .child(ui("Moves its folder to the Recycle Bin; its settings and data stay.", 12.0).flex_1().line_height(px(17.0)).opacity(0.55)
            .hide_if(move || !error.get().is_empty()))
        .child(ui(move || SharedString::from(error.get()), 13.0).flex_1().line_height(px(18.0))
            .text_color(tok(|t| t.status_danger)).hide_if(move || error.get().is_empty()))
}

fn size(bytes: u64) -> String {
    if bytes < 1024 * 1024 { format!("{} KB", bytes.div_ceil(1024)) } else { format!("{:.1} MB", bytes as f64 / 1024.0 / 1024.0) }
}

/// Below the widgets: how third-party widgets work, what's offered to install (a picked
/// .zip or a downloaded update), and Install from .zip…, Widgets folder, Check for updates.
/// Vijver's own widgets that aren't built in (services/first_party.rs) and aren't
/// installed: each with Install, which downloads it from Vijver's newest release and
/// offers it below, with what it asks for.
fn from_vijver(missing: impl Fn() -> Vec<&'static str> + Copy + 'static) -> View {
    use crate::services::first_party;
    let getting = signal(None::<&'static str>);
    let row = move |id: ReadSignal<&'static str>| {
        let w = first_party::known(id.get_untracked()).expect("listed");
        let id = w.id;
        view()
            .min_h(px(58.0))
            .pl(px(20.0))
            .pr(px(12.0))
            .py(px(10.0))
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .rounded(move || px(theme().panel_radius * 1.5))
            .bg(tok(|t| fade(t.panel_text, 0.06)))
            .child(
                view()
                    .flex_1()
                    .gap(px(3.0))
                    .child(ui(w.name, 15.0).opacity(0.9))
                    .child(ui(w.description, 12.0).line_height(px(17.0)).opacity(0.75))
                    .child(ui(w.access, 12.0).line_height(px(17.0)).font_weight(FontWeight::MEDIUM)),
            )
            .child(pill(move || SharedString::from(if getting.get() == Some(id) { "Getting…" } else { "Review" }), false, move || {
                if getting.get_untracked().is_some() { return; }
                getting.set(Some(id));
                spawn(async move {
                    let _ = blocking(move || first_party::install(id)).await;
                    getting.set(None);
                });
            }))
    };
    view()
        .gap(px(6.0))
        .hide_if(move || missing().is_empty())
        .child(heading("From Vijver"))
        .child(
            ui("Review downloads the widget so you can check its permissions before installing.", 12.0)
                .px(px(4.0))
                .line_height(px(17.0))
                .opacity(0.55),
        )
        .child(each(missing, |id: &&'static str| id.to_string(), move |id, _| row(id)))
}

fn install_section() -> View {
    use crate::services::widget_install::{self as install, Offer, UpdatesState};
    let offer = hub::subscribe::<Offer>("widget-offer");
    let updates = hub::subscribe::<UpdatesState>("widget-updates");
    let revision = hub::subscribe::<u64>("widgets-revision");
    let message = computed(move || offer.get().and_then(|o| o.message));
    let updatable = computed(move || {
        let _ = revision.get();
        install::any_updatable()
    });
    let panel = offer_panel(None);

    let checked_ago = move || {
        let Some(u) = updates.get() else { return String::new() };
        let Some(at) = u.checked else { return String::new() };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(at);
        let minutes = now.saturating_sub(at) / 60;
        let when = match minutes {
            0 => "Checked just now".to_string(),
            1..=59 => format!("Checked {minutes} min ago"),
            m if m < 48 * 60 => format!("Checked {} h ago", m / 60),
            m => format!("Checked {} days ago", m / 60 / 24),
        };
        // What it found: the widgets with an update say so after their names.
        match (u.available.len(), u.errors.len()) {
            (0, 0) => format!("{when}: all up to date"),
            (0, 1) => format!("{when}: one couldn't be checked"),
            (0, e) => format!("{when}: {e} couldn't be checked"),
            (1, _) => format!("{when}: 1 update"),
            (n, _) => format!("{when}: {n} updates"),
        }
    };
    let checking = move || updates.get().is_some_and(|u| u.checking);

    view()
        .gap(px(10.0))
        .mt(px(10.0))
        .child(
            ui(
                "Widget interfaces run in a sandbox. Native backends and programs run with your Windows account’s access. Only allow programs you trust.",
                12.0,
            )
            .line_height(px(17.0))
            .opacity(0.55)
            .px(px(4.0)),
        )
        .child(panel)
        .child(ui(move || SharedString::from(message.get().unwrap_or_default()), 13.0).px(px(4.0)).hide_if(move || message.get().is_none()))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(pill("Install from .zip…", false, super::pick_widget_zip))
                .child(pill("Widget gallery", false, || super::navigate("https://vijver-shell.app/use/widget-gallery/")))
                .child(pill("Widgets folder", false, || {
                    in_background(|| {
                        let dir = crate::paths::widgets_dir();
                        let _ = std::fs::create_dir_all(&dir);
                        if let Err(e) = crate::services::open_uri(&dir.to_string_lossy()) {
                            log::warn!("widgets folder: {e}");
                        }
                    })
                }))
                .child(
                    pill(move || SharedString::from(if checking() { "Checking…" } else { "Check for updates" }), false, move || {
                        if !checking() {
                            in_background(install::check_updates);
                        }
                    })
                    .hide_if(move || !updatable.get()),
                )
                .child(ui(move || SharedString::from(checked_ago()), 12.0).opacity(0.5).hide_if(move || !updatable.get())),
        )
}

// ---------- the widget manager ----------

/// Move `name` `by` places through both stacks as one list: down from the last top
/// widget moves it to the start of the bottom stack, and up from the first bottom one
/// back. Unchanged at either end.
fn shifted(top: &[String], bottom: &[String], name: &str, by: i64) -> (Vec<String>, Vec<String>) {
    let mut list: Vec<String> = top.iter().cloned().chain(std::iter::once(String::new())).chain(bottom.iter().cloned()).collect();
    let Some(i) = list.iter().position(|x| x == name) else { return (top.to_vec(), bottom.to_vec()) };
    let j = i as i64 + by;
    if j < 0 || j as usize >= list.len() {
        return (top.to_vec(), bottom.to_vec());
    }
    list.swap(i, j as usize);
    let d = list.iter().position(|x| x.is_empty()).unwrap_or(list.len());
    (list[..d].to_vec(), list[d + 1..].to_vec())
}

/// Show `name` at the end of the top stack, or take it out of both.
fn shown_in(top: &[String], bottom: &[String], name: &str, on: bool) -> (Vec<String>, Vec<String>) {
    let mut top: Vec<String> = top.iter().filter(|x| *x != name).cloned().collect();
    let bottom: Vec<String> = bottom.iter().filter(|x| *x != name).cloned().collect();
    if on {
        top.push(name.to_string());
    }
    (top, bottom)
}

/// Put `name` at the end of the top or the bottom stack.
fn placed(top: &[String], bottom: &[String], name: &str, at_bottom: bool) -> (Vec<String>, Vec<String>) {
    let mut top: Vec<String> = top.iter().filter(|x| *x != name).cloned().collect();
    let mut bottom: Vec<String> = bottom.iter().filter(|x| *x != name).cloned().collect();
    if at_bottom { bottom.push(name.to_string()) } else { top.push(name.to_string()) }
    (top, bottom)
}

/// Whether a widget matches the search (its title or description, any case).
fn matches(info: &Info, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    q.is_empty() || info.title.to_lowercase().contains(&q) || info.description.to_lowercase().contains(&q) || info.name.to_lowercase().contains(&q)
}

/// Apply a change to the stacks to config.toml.
fn change_stacks(f: impl FnOnce(&[String], &[String]) -> (Vec<String>, Vec<String>)) {
    let cfg = crate::config::current();
    let all = widgets::all(&cfg);
    let (top, bottom) = stacks(&cfg, &all);
    let (top, bottom) = f(&top, &bottom);
    set_stacks(&cfg, &all, top, bottom);
}

/// A small round button with a text glyph (the order arrows, remove).
fn round_button(glyph: &'static str, label_size: f32, on_press: impl Fn() + 'static) -> View {
    view()
        .w(px(28.0))
        .h(px(28.0))
        .rounded(px(14.0))
        .items_center()
        .justify_center()
        .hover(|s| s.bg(tok(|t| fade(t.panel_text, 0.1))))
        .on_press(on_press)
        .child(ui(glyph, label_size).opacity(0.7))
}

/// "Update 1.0.0" after the name of a widget a newer version is out for (Update is on
/// its page).
fn update_tag(id: String) -> Text {
    use crate::services::widget_install::UpdatesState;
    let updates = hub::subscribe::<UpdatesState>("widget-updates");
    let version = computed(move || updates.get().and_then(|u| u.available.get(&id).map(|a| a.version.clone())));
    ui(move || SharedString::from(format!("Update {}", version.get().unwrap_or_default())), 11.0)
        .text_color(tok(|t| t.accent))
        .hide_if(move || version.get().is_none())
}

/// Third-party, Needs permission and Update tags after a widget's name.
fn tags(info: &Info) -> View {
    let third = info.third_party;
    let missing = info.missing;
    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(ui("Third-party", 11.0).opacity(0.45).hide_if(move || !third || missing))
        .child(ui("Not installed", 11.0).text_color(tok(|t| t.status_warning)).hide_if(move || !missing))
        .child(pending_tag(info.name.clone(), info.third_party))
        .child(update_tag(info.name.clone()))
}

/// Settings → Sidebar, `height` tall, in two columns that scroll on their own: on the
/// left where the sidebar shows and the widgets in it (Top and Bottom, in order, each
/// opening its own page); on the right the widgets to add, searchable, with the install
/// tools under them.
pub fn sidebar_page(open_widget: impl Fn(String) + Copy + 'static, height: f32) -> View {
    let config = hub::subscribe::<Config>("config");
    let c = move || config.get().unwrap_or_default();
    let query = signal(String::new());
    let widgets_revision = hub::subscribe::<u64>("widgets-revision");
    // Memoized so searching widgets doesn't re-scan the widgets directory & parse every
    // widget.json on every keystroke.
    let all_memo = computed(move || {
        let _ = widgets_revision.get();
        config.with(|c| match c {
            Some(c) => widgets::all(c),
            None => widgets::all(&Config::default()),
        })
    });
    let stacks_memo = computed(move || {
        all_memo.with(|all| {
            config.with(|c| match c {
                Some(c) => stacks(c, all),
                None => stacks(&Config::default(), all),
            })
        })
    });
    let stack = move |bottom: bool| {
        all_memo.with(|all| {
            stacks_memo.with(|(top, low)| {
                let names = if bottom { low } else { top };
                names.iter().filter_map(|n| all.iter().find(|w| &w.name == n).cloned()).collect::<Vec<_>>()
            })
        })
    };
    let available = move || {
        let q = query.get();
        all_memo.with(|all| {
            stacks_memo.with(|(top, bottom)| {
                // Not-installed ones come from From Vijver, below.
                all.iter()
                    .filter(|w| !w.missing && !top.contains(&w.name) && !bottom.contains(&w.name) && matches(w, &q))
                    .cloned()
                    .collect::<Vec<_>>()
            })
        })
    };
    let missing = computed(move || {
        let _ = widgets_revision.get();
        crate::services::first_party::search("").filter(|w| crate::widgets::locate(w.id).is_none()).map(|w| w.id).collect::<Vec<_>>()
    });
    let catalog = move || missing.with(|ids| {
        crate::services::first_party::search(&query.get()).filter(|w| ids.contains(&w.id)).map(|w| w.id).collect::<Vec<_>>()
    });
    let hidden_count = move || {
        all_memo.with(|all| {
            stacks_memo.with(|(top, bottom)| all.iter().filter(|w| !top.contains(&w.name) && !bottom.contains(&w.name)).count())
        })
    };

    // A widget in the sidebar: its name (opens its page), order arrows, remove.
    let shown_row = move |info: ReadSignal<Info>| {
        let info = info.get_untracked();
        let name = info.name.clone();
        let (n1, n2, n3, n4) = (name.clone(), name.clone(), name.clone(), name.clone());
        view()
            .h(px(50.0))
            .pl(px(20.0))
            .pr(px(10.0))
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .rounded(move || px(theme().panel_radius * 1.5))
            .bg(tok(|t| fade(t.panel_text, 0.06)))
            .hover(|s| s.bg(tok(|t| t.panel_row_hover)))
            .on_press(move || open_widget(n1.clone()))
            .child(view().flex_1().flex_row().items_center().gap(px(8.0)).child(ui(info.title.clone(), 15.0).opacity(0.9)).child(tags(&info)))
            .child(round_button("↑", 14.0, move || change_stacks(|t, b| shifted(t, b, &n2, -1))))
            .child(round_button("↓", 14.0, move || change_stacks(|t, b| shifted(t, b, &n3, 1))))
            .child(round_button("−", 16.0, move || change_stacks(|t, b| shown_in(t, b, &n4, false))))
            .child(icon("accordion-chevron", 16.0, tok(|t| t.text)).ml(px(4.0)).opacity(0.6).rotate(nsh_core::geometry::deg(-90.0)))
    };
    // A widget to add: its name and description (opens its page), Add.
    let available_row = move |info: ReadSignal<Info>| {
        let info = info.get_untracked();
        let (n1, n2) = (info.name.clone(), info.name.clone());
        view()
            .min_h(px(58.0))
            .pl(px(20.0))
            .pr(px(12.0))
            .py(px(10.0))
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .rounded(move || px(theme().panel_radius * 1.5))
            .bg(tok(|t| fade(t.panel_text, 0.06)))
            .hover(|s| s.bg(tok(|t| t.panel_row_hover)))
            .on_press(move || open_widget(n1.clone()))
            .child(
                view()
                    .flex_1()
                    .gap(px(3.0))
                    .child(view().flex_row().items_center().gap(px(8.0)).child(ui(info.title.clone(), 15.0).opacity(0.9)).child(tags(&info)))
                    .child(ui(info.description.clone(), 12.0).number_of_lines(1).opacity(0.55)),
            )
            .child(pill("Add", false, move || change_stacks(|t, b| shown_in(t, b, &n2, true))))
    };
    let stack_list = move |bottom: bool| {
        view()
            .gap(px(6.0))
            .child(each(move || stack(bottom), |i: &Info| i.name.clone(), move |i, _| shown_row(i)))
            .child(
                ui(if bottom { "Empty. Move a widget down past the end of the top stack to put it here, above the controls." } else { "Empty." }, 12.0)
                    .px(px(4.0))
                    .opacity(0.5)
                    .hide_if(move || !stack(bottom).is_empty()),
            )
    };
    let screens = move || if c().sidebar.screens == "primary" { "primary".to_string() } else { "all".to_string() };

    // Left: the sidebar as it is. Right: what can go in it. Each column scrolls on its own.
    let column = |content: View| scroll().flex_1().h_full().child(content.pb(px(10.0)));
    let device = super::state().get_untracked().and_then(|o| o.cx.monitor.get_untracked()).unwrap_or_default();
    let pin = monitor_pin(device, c);
    let configured = view()
        .gap(px(6.0))
        .child(heading("Sidebar").mt(px(0.0)))
        .child(row(control_row(
            "Show on",
            "",
            choice(vec![("all".into(), "Every screen".into()), ("primary".into(), "Main screen".into())], screens, |v| save_value("sidebar.screens", toml_edit::value(v))),
        )))
        .child(row(control_row("Expanded at start", "", toggle(move || c().sidebar.expanded, || false, 0.12, |on| save_value("sidebar.expanded", toml_edit::value(on))).label("Expanded at start"))))
        .child(pin)
        .child(heading("Top"))
        .child(stack_list(false))
        .child(heading("Bottom"))
        .child(stack_list(true));
    let to_add = view()
        .gap(px(6.0))
        .child(heading("Add widgets").mt(px(0.0)))
        .child(
            view().w_full().h(px(44.0)).mb(px(2.0)).rounded(move || px(theme().panel_radius * 1.5)).bg(tok(|t| fade(t.panel_text, 0.08))).child(
                input()
                    .absolute()
                    .inset_0()
                    .px(px(14.0))
                    .value(move || query.get())
                    .on_change(move |s: &str| query.set(s.to_string()))
                    .placeholder("Search widgets")
                    .placeholder_color(move || Hsla::from(fade(theme().text, 0.4)))
                    .caret_color(move || Hsla::from(theme().accent))
                    .font_family(move || SharedString::from(theme().font))
                    .text_size(px(13.0))
                    .text_color(tok(|t| t.text)),
            ),
        )
        .child(each(available, |i: &Info| i.name.clone(), move |i, _| available_row(i)))
        .child(
            ui(move || SharedString::from(if hidden_count() == 0 && query.get().trim().is_empty() { "Every widget is in the sidebar." } else { "No widget matches." }), 12.0)
                .px(px(4.0))
                .opacity(0.5)
                .hide_if(move || !available().is_empty() || !catalog().is_empty()),
        )
        .child(from_vijver(catalog))
        .child(install_section());
    view()
        .h(px(height))
        .px(px(30.0))
        .gap(px(12.0))
        .child(profile_bar(c))
        .child(view().flex_1().flex_row().gap(px(24.0)).child(column(configured)).child(column(to_add)))
}

/// Pin the profile being edited to the screen that opened Settings.
fn monitor_pin(device: String, c: impl Fn() -> Config + Copy + 'static) -> View {
    if device.is_empty() { return view(); }
    let display = device.trim_start_matches(r"\\.\").to_owned();
    let current = {
        let device = device.clone();
        computed(move || c().sidebar.pinned(&device).cloned())
    };
    let pin = device.clone();
    view().gap(px(6.0)).p(px(12.0)).rounded(px(10.0)).bg(tok(|t| fade(t.panel_text, 0.06)))
        .child(ui(move || SharedString::from(format!("{} · {}", display,
            current.get().map_or_else(|| "Follows active profile".into(), |p| format!("Pinned to {p}")))), 14.0))
        .child(view().flex_row().flex_wrap().gap(px(6.0))
            .child(pill("Pin selected profile", false, move || {
                let (device, profile) = (pin.clone(), c().sidebar.profile);
                change_profiles(move |s| s.pin(&device, Some(&profile)));
            }).hide_if(move || current.get().as_ref() == Some(&c().sidebar.profile)))
            .child(pill("Follow active profile", false, move || {
                let device = device.clone();
                change_profiles(move |s| s.pin(&device, None));
            }).hide_if(move || current.get().is_none())))
}

fn change_profiles(f: impl FnOnce(&crate::config::SidebarConfig) -> Option<crate::config::SidebarConfig> + Send + 'static) {
    std::thread::spawn(move || {
        if let Err(e) = crate::config::change_profiles(f) {
            log::warn!("sidebar profile: {e}");
        }
    });
}

/// Above the columns: the profiles (the page edits the one in use), New (a copy of
/// it), Rename (in place) and Delete.
fn profile_bar(c: impl Fn() -> Config + Copy + 'static) -> View {
    let sidebar = move || c().sidebar;
    let names = move || sidebar().profile_names();
    let renaming = signal(false);
    let segment = move |name: ReadSignal<String>| {
        let name = name.get_untracked();
        let (n1, n2) = (name.clone(), name.clone());
        let on = computed(move || sidebar().profile == n1);
        view()
            .px(px(12.0))
            .h(px(28.0))
            .justify_center()
            .rounded(px(8.0))
            .bg(move || if on.get() { theme().accent } else { Rgba { a: 0.0, ..theme().accent } })
            .hover(move |s| s.opacity(0.9))
            .on_press(move || {
                let to = n2.clone();
                change_profiles(move |s| s.switched(&to));
            })
            .child(ui(name, 13.0).font_weight(FontWeight::MEDIUM).number_of_lines(1).text_color(move || if on.get() { theme().on_accent } else { theme().text }))
    };
    let picker = view()
        .flex_row()
        .gap(px(4.0))
        .p(px(3.0))
        .rounded(px(10.0))
        .bg(tok(|t| fade(t.panel_text, 0.08)))
        .flex_shrink(1.0)
        .child(each(names, |n: &String| n.clone(), move |n, _| segment(n)));
    let bar = view()
        .h(px(44.0))
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(ui("Profile", 14.0).mr(px(6.0)).opacity(0.7))
        .child(view().flex_row().items_center().gap(px(8.0)).flex_1().hide_if(move || renaming.get()).child(picker).child(view().flex_1()))
        .child(
            // Rename in place: the name in a field, Enter to keep it.
            view().flex_1().flex_row().items_center().gap(px(8.0)).hide_if(move || !renaming.get()).child(when(
                move || renaming.get(),
                move || {
                    view().flex_1().h(px(36.0)).rounded(px(10.0)).bg(tok(|t| fade(t.panel_text, 0.08))).child(
                        input()
                            .absolute()
                            .inset_0()
                            .px(px(12.0))
                            .default_value(sidebar().profile)
                            .placeholder("Profile name")
                            .placeholder_color(move || Hsla::from(fade(theme().text, 0.4)))
                            .caret_color(move || Hsla::from(theme().accent))
                            .font_family(move || SharedString::from(theme().font))
                            .text_size(px(13.0))
                            .text_color(tok(|t| t.text))
                            // It opens with the keyboard, so typing renames at once.
                            .auto_focus(true)
                            .on_submit(move |new: &str| {
                                let (old, new) = (sidebar().profile, new.to_string());
                                change_profiles(move |s| s.renamed(&old, &new));
                                renaming.set(false);
                            }),
                    )
                },
            )),
        )
        .child(pill("New", false, move || change_profiles(|s| Some(s.created(None)))).hide_if(move || renaming.get()))
        .child(pill(move || SharedString::from(if renaming.get() { "Cancel" } else { "Rename" }), false, move || renaming.update(|r| *r = !*r)))
        .child(pill("Delete", false, move || {
            let name = sidebar().profile;
            change_profiles(move |s| s.deleted(&name));
        }).hide_if(move || renaming.get() || names().len() < 2));
    // The workspaces that bring this profile into use. Made again when the profile or its
    // links change, as a field takes its text when it's made.
    let links = move || sidebar().workspaces_of(&sidebar().profile).join(", ");
    let workspaces = view()
        .gap(px(6.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(ui("Workspaces", 14.0).mr(px(6.0)).opacity(0.7))
                .child(view().flex_1().child(each(
                    move || vec![(sidebar().profile, links())],
                    |(p, l): &(String, String)| format!("{p}|{l}"),
                    move |key, _| {
                        let (profile, current) = key.get_untracked();
                        field(move || current.clone(), "Numbers or names, like 1, 3 or Web", move |text| {
                            let list: Vec<String> = text.split(',').map(|w| w.trim().to_string()).filter(|w| !w.is_empty()).collect();
                            let profile = profile.clone();
                            change_profiles(move |s| Some(s.linked(&profile, &list)));
                        })
                    },
                ))),
        )
        .child(
            ui(
                "Switching to one of these workspaces (on the screen you're working on) brings this profile into use. Numbers are the minimap's; Enter saves. A workspace with no profile keeps the one in use.",
                12.0,
            )
            .line_height(px(17.0))
            .opacity(0.55),
        );
    view().gap(px(8.0)).child(bar).child(workspaces)
}

fn save_value(key: &'static str, value: toml_edit::Item) {
    std::thread::spawn(move || {
        if let Err(e) = crate::config::set_value(key, value) {
            log::warn!("settings: {key}: {e}");
        }
    });
}

/// The title of a widget's page.
pub fn widget_title(name: &str) -> String {
    let cfg = crate::config::current();
    widgets::all(&cfg).into_iter().find(|w| w.name == name).map(|w| w.title).unwrap_or_else(|| name.to_string())
}

/// Settings → Sidebar → a widget: whether it's in the sidebar and where, whether it
/// stays while collapsed, its permissions, its own settings, updates and removal.
pub fn widget_page(name: String) -> View {
    let config = hub::subscribe::<Config>("config");
    let c = move || config.get().unwrap_or_default();
    let cfg = c();
    let Some(info) = widgets::all(&cfg).into_iter().find(|w| w.name == name) else {
        return view().px(px(30.0)).child(ui("This widget isn't installed any more.", 14.0).opacity(0.6));
    };
    let place = {
        let name = name.clone();
        computed(move || {
            let cfg = c();
            let (top, bottom) = stacks(&cfg, &widgets::all(&cfg));
            if top.contains(&name) { Place::Top } else if bottom.contains(&name) { Place::Bottom } else { Place::Off }
        })
    };
    let shown = move || place.get() != Place::Off;
    let (n1, n2, n3, n4) = (name.clone(), name.clone(), name.clone(), name.clone());
    let folds = move || c().sidebar.hide_collapsed.contains(&n3);
    let set_fold = move |v: String| {
        let mut list: Vec<String> = c().sidebar.hide_collapsed.into_iter().filter(|x| x != &n4).collect();
        if v == "hide" {
            list.push(n4.clone());
        }
        save_list("sidebar.hide_collapsed", list);
    };

    let mut body = view()
        .px(px(30.0))
        .gap(px(14.0))
        .child(ui(info.description.clone(), 13.0).line_height(px(18.0)).opacity(0.6))
        .child(row(control_row("In the sidebar", "", toggle(shown, || false, 0.12, move |on| change_stacks(|t, b| shown_in(t, b, &n1, on))).label("In the sidebar"))))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .px(px(4.0))
                .hide_if(move || !shown())
                .child(ui("Place", 14.0).flex_1())
                .child(choice(
                    vec![("top".into(), "Top".into()), ("bottom".into(), "Bottom".into())],
                    move || if place.get() == Place::Bottom { "bottom".into() } else { "top".into() },
                    move |p: String| change_stacks(|t, b| placed(t, b, &n2, p == "bottom")),
                )),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .px(px(4.0))
                .child(view().flex_1().gap(px(2.0)).child(ui("When collapsed", 14.0)).child(ui("Hide folds it away while the sidebar is collapsed.", 12.0).opacity(0.5)))
                .child(choice(vec![("show".into(), "Show".into()), ("hide".into(), "Hide".into())], move || if folds() { "hide".into() } else { "show".into() }, set_fold)),
        );
    let manifest = if info.third_party { crate::widgets::manifest_of(&name) } else { None };
    if let Some(manifest) = manifest.clone().filter(|m| !crate::widgets::Asks::of(m).is_empty()) {
        body = body.child(consent_block(name.clone(), manifest));
    }
    if !info.settings.is_empty() {
        body = body.child(heading("Settings").mt(px(4.0)).mb(px(-6.0)));
    }
    for setting in info.settings.clone() {
        body = body.child(field_for(name.clone(), setting, config));
    }
    if let Some(manifest) = manifest {
        let id = crate::widgets::widget_id(&name, &manifest);
        let version = manifest.get("version").and_then(Value::as_str).unwrap_or("").to_string();
        body = body.child(update_block(id.clone(), version));
        if crate::services::widget_install::is_installed(&id) {
            body = body.child(remove_row(id));
        }
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn moves_through_both_stacks() {
        let (top, bottom) = (v(&["clock", "media"]), v(&["installs"]));
        assert_eq!(shifted(&top, &bottom, "clock", 1), (v(&["media", "clock"]), v(&["installs"])));
        // Down from the end of the top stack: the start of the bottom one, and back.
        assert_eq!(shifted(&top, &bottom, "media", 1), (v(&["clock"]), v(&["media", "installs"])));
        assert_eq!(shifted(&v(&["clock"]), &v(&["media", "installs"]), "media", -1), (top.clone(), bottom.clone()));
        // At either end, nothing moves.
        assert_eq!(shifted(&top, &bottom, "clock", -1), (top.clone(), bottom.clone()));
        assert_eq!(shifted(&top, &bottom, "installs", 1), (top.clone(), bottom.clone()));
    }

    #[test]
    fn adds_removes_and_places() {
        let (top, bottom) = (v(&["clock"]), v(&["installs"]));
        assert_eq!(shown_in(&top, &bottom, "media", true), (v(&["clock", "media"]), v(&["installs"])));
        assert_eq!(shown_in(&top, &bottom, "installs", false), (v(&["clock"]), v(&[])));
        assert_eq!(placed(&top, &bottom, "clock", true), (v(&[]), v(&["installs", "clock"])));
    }

    #[test]
    fn searches_title_and_description() {
        let info = Info { name: "system".into(), title: "System monitor".into(), description: "CPU, memory and network load.".into(), settings: vec![], third_party: false, missing: false };
        assert!(matches(&info, ""));
        assert!(matches(&info, "monitor"));
        assert!(matches(&info, "NETWORK"));
        assert!(!matches(&info, "weather"));
    }
}
