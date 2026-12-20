//! The Appearance (theme grid and previews), System and Information pages.

use nsh_core::prelude::*;

use super::controls::*;
use crate::locale::Msg;
use crate::config::Config;
use crate::hub;
use crate::services::brightness::BrightnessState;
use crate::services::notifications::NotificationsState;
use crate::services::sysinfo::SystemInfo;
use crate::theme::Theme;
use crate::ui::*;

fn set_config(key: &'static str, value: toml_edit::Item) {
    std::thread::spawn(move || {
        if let Err(e) = crate::config::set_value(key, value) {
            log::warn!("settings: {key}: {e}");
        }
    });
}

// ---------- Appearance ----------

/// A small sidebar drawn with a reactive theme signal/memo, so live edits in the
/// theme editor update colours in place without tearing down the preview tree.
pub(super) fn preview_live(t: Memo<Theme>) -> View {
    let card = move |h: f32| {
        view()
            .w(px(52.0))
            .h(px(h))
            .rounded(move || px(t.with(|t| t.card_radius) / 3.0))
            .bg(move || t.with(|t| t.card_fill))
            .border_1()
            .border_color(move || t.with(|t| t.card_outline))
    };
    view()
        .w(px(160.0))
        .h(px(100.0))
        .rounded(px(10.0))
        .overflow_hidden()
        .bg(move || t.with(|t| if t.panel_gradient.is_empty() { t.panel_fill } else { t.panel_gradient[0] }))
        .border_1()
        .border_color(move || t.with(|t| t.panel_outline))
        .flex_row()
        .p(px(8.0))
        .gap(px(10.0))
        .child(
            view()
                .gap(px(4.0))
                .child(card(24.0).child(view().m(px(5.0)).w(px(26.0)).h(px(6.0)).rounded(px(3.0)).bg(move || t.with(|t| t.card_text))))
                .child(card(30.0))
                .child(card(16.0)),
        )
        .child(
            view()
                .flex_1()
                .gap(px(6.0))
                .pt(px(4.0))
                .child(view().w(px(60.0)).h(px(6.0)).rounded(px(3.0)).bg(move || t.with(|t| fade(t.panel_text, 0.7))))
                .child(view().w(px(40.0)).h(px(6.0)).rounded(px(3.0)).bg(move || t.with(|t| fade(t.panel_text, 0.35))))
                .child(view().mt(px(10.0)).w(px(34.0)).h(px(14.0)).rounded(px(7.0)).bg(move || t.with(|t| t.accent))),
        )
}

/// A small sidebar drawn with theme `t`'s own tokens, with a reactive `selected` border.
pub(super) fn preview_selectable(t: Theme, selected: impl Fn() -> bool + Copy + 'static) -> View {
    let card = |h: f32| {
        view()
            .w(px(52.0))
            .h(px(h))
            .rounded(px(t.card_radius / 3.0))
            .bg(t.card_fill)
            .border_1()
            .border_color(t.card_outline)
    };
    let fill = if t.panel_gradient.is_empty() { t.panel_fill } else { t.panel_gradient[0] };
    let accent = t.accent;
    let outline = t.panel_outline;
    view()
        .w(px(160.0))
        .h(px(100.0))
        .rounded(px(10.0))
        .overflow_hidden()
        .bg(fill)
        .border(move || px(if selected() { 2.0 } else { 1.0 }))
        .border_color(move || if selected() { accent } else { outline })
        .flex_row()
        .p(px(8.0))
        .gap(px(10.0))
        .child(view().gap(px(4.0)).child(card(24.0).child(view().m(px(5.0)).w(px(26.0)).h(px(6.0)).rounded(px(3.0)).bg(t.card_text))).child(card(30.0)).child(card(16.0)))
        .child(
            view()
                .flex_1()
                .gap(px(6.0))
                .pt(px(4.0))
                .child(view().w(px(60.0)).h(px(6.0)).rounded(px(3.0)).bg(fade(t.panel_text, 0.7)))
                .child(view().w(px(40.0)).h(px(6.0)).rounded(px(3.0)).bg(fade(t.panel_text, 0.35)))
                .child(view().mt(px(10.0)).w(px(34.0)).h(px(14.0)).rounded(px(7.0)).bg(t.accent)),
        )
}

/// A small sidebar drawn with theme `t`'s own tokens: the panel behind, three cards and
/// the accent (without the wallpaper behind it).
pub(super) fn preview(t: Theme, selected: bool) -> View {
    preview_selectable(t, move || selected)
}

/// A theme a link offers (services/theme_install.rs): its tile, its name and what it
/// is, and the choice to install it (and use it) or not. Nothing is written before.
fn theme_offer() -> View {
    use crate::services::theme_install::{self, Offer};
    let offer = hub::subscribe::<Option<Offer>>("theme-offer");
    let current = move || offer.get().flatten();
    view().px(px(30.0)).pb(px(12.0)).hide_if(move || current().is_none()).child(each(
        move || current().into_iter().collect::<Vec<_>>(),
        |o: &Offer| o.file.to_string(),
        move |o, _| {
            let o = o.get_untracked();
            let t = crate::theme::preview_offered(&o.file, &o.bases);
            let bases = o.bases.len();
            let note = match bases {
                0 => "From a theme link. It's saved as a new theme in your themes folder; nothing else changes until you use it.".to_string(),
                n => format!(
                    "From a theme link. It's saved as a new theme in your themes folder, with the {} it builds on; nothing else changes until you use it.",
                    if n == 1 { "theme".to_string() } else { format!("{n} themes") }
                ),
            };
            let set_wallpaper = signal(true);
            let wallpaper_note = match o.wallpaper.as_deref() {
                Some(w) if crate::services::wallpaper::is_url(w) => {
                    format!("Set its wallpaper too (with Install and use; the image comes from {})", crate::services::wallpaper::host_of(w))
                }
                _ => "Set its wallpaper too (with Install and use)".to_string(),
            };
            view()
                .flex_row()
                .gap(px(18.0))
                .p(px(16.0))
                .rounded(move || px(theme().panel_radius.max(8.0)))
                .border_1()
                .border_color(tok(|t| t.accent))
                .bg(tok(|t| t.panel_row))
                .child(preview(t, false))
                .child(
                    view()
                        .flex_1()
                        .gap(px(6.0))
                        .child(ui(format!("Install “{}”?", o.label), 18.0).font_family(move || SharedString::from(theme().font_display)))
                        .child(ui(o.description.clone(), 13.0).opacity(0.75).hide_if({
                            let empty = o.description.trim().is_empty();
                            move || empty
                        }))
                        .child(ui(note, 12.0).opacity(0.55).line_height(px(17.0)))
                        // Its wallpaper, with Install and use: on unless you turn it off.
                        // A link's image is fetched only then, and from where it says.
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(10.0))
                                .pt(px(4.0))
                                .hide_if({
                                    let none = o.wallpaper.is_none();
                                    move || none
                                })
                                .child(toggle(move || set_wallpaper.get(), || false, 0.12, move |on| set_wallpaper.set(on)))
                                .child(ui(wallpaper_note.clone(), 12.0).opacity(0.75).line_height(px(17.0)).flex_1()),
                        )
                        .child(
                            view()
                                .flex_row()
                                .gap(px(8.0))
                                .pt(px(6.0))
                                .child(pill("Install and use", true, move || theme_install::answer(true, true, set_wallpaper.get_untracked())))
                                .child(pill("Install", false, || theme_install::answer(true, false, false)))
                                .child(pill("Not now", false, || theme_install::answer(false, false, false))),
                        ),
                )
        },
    ))
}

/// The theme grid: a tile per theme (bundled and the user's), drawn with its own tokens;
/// click one to use it. Hovering shows Edit (your themes) or Customize (bundled ones,
/// saved as a new theme of yours); the last tile starts a new theme from the current one.
/// While the theme follows Windows, a click sets the slot `light_slot` names (light or
/// dark), and the tiles in either slot are marked.
fn theme_grid(config: ReadSignal<Option<Config>>, light_slot: Signal<bool>, edit: impl Fn(Option<String>, String) + Copy + 'static) -> View {
    let mut grid = view().flex_row().flex_wrap().gap(px(14.0)).px(px(30.0));
    // One line, ending in an ellipsis when it's longer than the tile. Only the name shrinks
    // (NSH's items don't by default, as in React Native), so the tags after it keep their room.
    let tile_name = |label: SharedString| ui(label, 13.0).font_weight(FontWeight::MEDIUM).number_of_lines(1).flex_shrink(1.0).min_w(px(0.0));
    let following = move || config.get().is_some_and(|c| c.appearance.follow_windows);
    for s in crate::theme::summaries() {
        let t = crate::theme::from_draft(&s.id, &s.label, s.glass, &s.tokens);
        let (id, id2, id3, id4) = (s.id.clone(), s.id.clone(), s.id.clone(), s.id.clone());
        let user = s.user;
        // Following Windows: the theme in the slot being chosen; otherwise the one on screen.
        let current = move || match config.get().filter(|c| c.appearance.follow_windows) {
            Some(c) => (if light_slot.get() { &c.appearance.light } else { &c.appearance.dark }) == &id2,
            None => theme().id == id2,
        };
        let slots = move || {
            let Some(c) = config.get().filter(|c| c.appearance.follow_windows) else { return String::new() };
            match (c.appearance.light == id4, c.appearance.dark == id4) {
                (true, true) => "Light · Dark".into(),
                (true, false) => "Light".into(),
                (false, true) => "Dark".into(),
                _ => String::new(),
            }
        };
        let hovered = signal(false);
        grid = grid.child(
            view()
                .w(px(160.0))
                .gap(px(6.0))
                .on_mouse_enter(move |_: &MouseEvent| hovered.set(true))
                .on_mouse_leave(move |_: &MouseEvent| hovered.set(false))
                .child(
                    view()
                        .on_press(move || {
                            let key = if !following() {
                                "theme"
                            } else if light_slot.get_untracked() {
                                "appearance.light"
                            } else {
                                "appearance.dark"
                            };
                            set_config(key, toml_edit::value(id.clone()));
                        })
                        .child({
                            let current = computed(current);
                            preview_selectable(t, move || current.get())
                        }),
                )
                .child(
                    view()
                        .w_full()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(tile_name(s.label.clone().into()))
                        .child(ui("Yours", 11.0).opacity(0.5).hide_if(move || !user))
                        .child(ui(move || SharedString::from(slots()), 11.0).text_color(tok(|t| t.accent)))
                        .child(view().flex_1())
                        .child(
                            ui(if user { "Edit" } else { "Customize" }, 12.0)
                                .text_color(tok(|t| t.accent))
                                .opacity(move || if hovered.get() { 1.0f32 } else { 0.0 })
                                .on_press(move || edit(user.then(|| id3.clone()), id3.clone())),
                        ),
                ),
        );
    }
    grid.child(
        view()
            .w(px(160.0))
            .gap(px(6.0))
            .on_press(move || edit(None, theme().id))
            .child(
                view()
                    .w(px(160.0))
                    .h(px(100.0))
                    .rounded(px(10.0))
                    .border_1()
                    .border_color(tok(|t| fade(t.panel_text, 0.25)))
                    .items_center()
                    .justify_center()
                    .hover(|s| s.bg(tok(|t| t.panel_row_hover)))
                    .child(ui("+", 32.0).opacity(0.6)),
            )
            .child(tile_name("New theme".into())),
    )
}

pub fn appearance(navigate: impl Fn(&'static str) + Copy + 'static, edit: impl Fn(Option<String>, String) + Copy + 'static) -> View {
    let config = hub::subscribe::<Config>("config");
    let brightness = hub::subscribe::<BrightnessState>("brightness");
    let expanded = signal(false);
    let available = move || brightness.get().is_some_and(|b| b.available);
    let windows_light = hub::subscribe::<bool>("windows-light");
    let is_light = move || windows_light.get().unwrap_or(true);
    // Which slot a click on a tile sets while following Windows: the current mode's at first.
    let light_slot = signal(crate::config::windows_light());
    let following = move || config.get().is_some_and(|c| c.appearance.follow_windows);
    let follow = move |on: bool| {
        let current = theme();
        std::thread::spawn(move || {
            // The theme on screen goes into the slot that suits it, so turning this on
            // keeps it whenever Windows is in that mode.
            if on {
                let key = if current.light { "appearance.light" } else { "appearance.dark" };
                if let Err(e) = crate::config::set_string(key, &current.id) {
                    log::warn!("settings: {key}: {e}");
                }
            }
            if let Err(e) = crate::config::set_value("appearance.follow_windows", toml_edit::value(on)) {
                log::warn!("settings: appearance.follow_windows: {e}");
            }
        });
        light_slot.set(crate::config::windows_light());
    };
    view()
        .gap(px(10.0))
        .child(
            view()
                .px(px(30.0))
                .pb(px(8.0))
                .gap(px(6.0))
                .child(row(control_row(
                    "Follow Windows light and dark",
                    move || SharedString::from(if is_light() { "Windows is light" } else { "Windows is dark" }),
                    toggle(following, || false, 0.12, follow).label("Follow Windows light and dark"),
                )))
                .child(
                    row(control_row(
                        "Choose the theme for",
                        "",
                        choice(
                            vec![("light".into(), "Light mode".into()), ("dark".into(), "Dark mode".into())],
                            move || if light_slot.get() { "light".into() } else { "dark".into() },
                            move |v| light_slot.set(v == "light"),
                        ),
                    ))
                    .hide_if(move || !following()),
                ),
        )
        .child(theme_offer())
        // Drawn again when a theme is installed or removed from outside the page.
        .child({
            let revision = hub::subscribe::<u64>("themes-revision");
            each(move || vec![revision.get().unwrap_or(0)], |r: &u64| *r, move |_, _| theme_grid(config, light_slot, edit))
        })
        .child(
            view()
                .px(px(30.0))
                .pt(px(16.0))
                .gap(px(6.0))
                .child(accordion(
                    nav_row(
                        "Screen brightness",
                        move || SharedString::from(match brightness.get() {
                            Some(b) if b.available => format!("{}%", (b.value * 100.0).round()),
                            _ => "Unavailable".into(),
                        }),
                        false,
                        move || expanded.get() && available(),
                        move || {
                            if available() {
                                expanded.update(|e| *e = !*e)
                            }
                        },
                    ),
                    move || expanded.get() && available(),
                    Some(
                        view()
                            .child(slider(
                                480.0,
                                move || brightness.get().map(|b| b.value).unwrap_or(0.0),
                                || false,
                                move || !available(),
                                move || theme().el.slider_track,
                                |v| {
                                    std::thread::spawn(move || {
                                        let _ = crate::services::brightness::brightness_set(v);
                                    });
                                },
                            ))
                            .into_element(),
                    ),
                ))
                .child(suggested_wallpaper())
                .child(theme_history())
                .child(row(nav_row("Wallpaper", "Windows", true, || false, move || navigate("ms-settings:personalization-background"))))
                .child(row(nav_row("Display", "Windows", true, || false, move || navigate("ms-settings:display")))),
        )
}

/// The themes installed from theme links (services/theme_install.rs), newest first,
/// folded away: when each came, Use, and Remove (click twice), which deletes it from
/// the themes folder. Hidden until there's one.
fn theme_history() -> View {
    use crate::services::theme_install::{self, Installed};
    let revision = hub::subscribe::<u64>("themes-revision");
    let entries_memo = computed(move || {
        let _ = revision.get();
        theme_install::history()
    });
    let entries = move || entries_memo.get();
    let expanded = signal(false);
    let summary = move || match entries_memo.with(|e| e.len()) {
        1 => "1 theme".to_string(),
        n => format!("{n} themes"),
    };
    accordion(
        nav_row("Installed from theme links", move || SharedString::from(summary()), false, move || expanded.get(), move || expanded.update(|e| *e = !*e)),
        move || expanded.get(),
        Some(
            view()
                .gap(px(8.0))
                .child(each(
                    entries,
                    |i: &Installed| format!("{}@{}", i.id, i.at),
                    move |entry, _| {
                        let i = entry.get_untracked();
                        let (id, id2) = (i.id.clone(), i.id.clone());
                        let in_use = computed(move || theme().id == id);
                        let in_use = move || in_use.get();
                        let confirming = signal(false);
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(12.0))
                            .child(ui(i.label.clone(), 14.0).flex_1().number_of_lines(1).opacity(0.8))
                            .child(ui(theme_install::when(i.at), 13.0).opacity(0.5))
                            .child(
                                pill(move || SharedString::from(if in_use() { "In use" } else { "Use" }), false, {
                                    let id = i.id.clone();
                                    move || {
                                        if !in_use() {
                                            let id = id.clone();
                                            std::thread::spawn(move || {
                                                if let Err(e) = crate::config::use_theme(&id) {
                                                    log::warn!("settings: {e}");
                                                }
                                            });
                                        }
                                    }
                                })
                                .opacity(move || if in_use() { 0.5f32 } else { 1.0 }),
                            )
                            .child(pill(move || SharedString::from(if confirming.get() { "Remove it?" } else { "Remove" }), false, move || {
                                if !confirming.get_untracked() {
                                    confirming.set(true);
                                    set_timeout(std::time::Duration::from_secs(3), move || confirming.set(false));
                                    return;
                                }
                                let id = id2.clone();
                                std::thread::spawn(move || {
                                    if let Err(e) = theme_install::remove(&id) {
                                        log::warn!("settings: {e}");
                                    }
                                });
                            }))
                    },
                ))
                .child(ui("Themes you installed with a theme link (the online editor's Open in Vijver, or one someone shared). Remove deletes the theme from your themes folder.", 12.0).opacity(0.6).line_height(px(17.0)))
                .into_element(),
        ),
    )
    .hide_if(move || entries_memo.with(|e| e.is_empty()))
}

/// The theme on screen's suggested wallpaper (its `"wallpaper"`): a thumbnail and Use,
/// which makes it the desktop wallpaper. Hidden when the theme suggests none.
fn suggested_wallpaper() -> View {
    use crate::services::wallpaper::{self, Suggestion, WallpaperState};
    let current = hub::subscribe::<WallpaperState>("wallpaper");
    let suggestion = computed(move || crate::theme::wallpaper(&theme().id));
    let busy = signal(false);
    let in_use = move || suggestion.get().zip(current.get()).is_some_and(|(s, c)| wallpaper::in_use(&s, &c.path));
    // A file's thumbnail comes from the shell (async), as does a link's once Use has
    // downloaded it (the wallpaper changing is when); a gradient's is drawn here.
    let thumb = move || match suggestion.get() {
        Some(s @ (Suggestion::File(_) | Suggestion::Url(_))) => {
            let _ = current.get();
            wallpaper::thumbnail_key(&s).and_then(|k| app_icon(&k))
        }
        Some(s) => wallpaper::thumbnail_key(&s).map(SharedString::from),
        None => None,
    };
    let control = view()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(
            view()
                .w(px(64.0))
                .h(px(40.0))
                .rounded(px(6.0))
                .overflow_hidden()
                .border_1()
                .border_color(tok(|t| t.panel_outline))
                .bg(tok(|t| fade(t.panel_text, 0.08)))
                .child(when(move || thumb().is_some(), move || {
                    image(move || SharedString::from(thumb().unwrap_or_default())).absolute().inset_0().object_fit(nsh_core::ResizeMode::Cover)
                })),
        )
        .child(
            pill(move || SharedString::from(if busy.get() { "Setting…" } else if in_use() { "In use" } else { "Use" }), true, move || {
                let Some(s) = suggestion.get_untracked() else { return };
                if busy.get_untracked() || in_use() {
                    return;
                }
                busy.set(true);
                spawn(async move {
                    match blocking(move || wallpaper::apply(&s)).await {
                        Ok(Err(e)) => log::warn!("wallpaper: {e}"),
                        Err(e) => log::warn!("wallpaper: {e:?}"),
                        _ => {}
                    }
                    busy.set(false);
                });
            })
            .opacity(move || if in_use() { 0.5f32 } else { 1.0 }),
        );
    // A link not yet downloaded says where Use downloads it from (nothing is fetched
    // before); after that, like the rest, which theme it's from.
    let from = move || {
        let _ = current.get();
        match suggestion.get() {
            Some(s @ Suggestion::Url(_)) if wallpaper::thumbnail_key(&s).is_none() => {
                let Suggestion::Url(u) = &s else { unreachable!() };
                format!("From {}", wallpaper::host_of(u))
            }
            _ => format!("From {}", theme().label),
        }
    };
    row(control_row("Suggested wallpaper", move || SharedString::from(from()), control)).hide_if(move || suggestion.get().is_none())
}

// ---------- System ----------

/// Start with Windows: `vijver.exe` in the current user's Run key under "Vijver",
/// following `[startup] autostart` (applied at every start too, so a moved or updated
/// copy puts its own path there).
///
/// A debug build leaves the Run key alone (it runs on a test config, next to the copy
/// that should start at sign-in). Off removes the entry only when it names this exe, so
/// another copy with autostart off doesn't take away the one that's set up. On also
/// removes "Vijver (native)", the entry Vijver 0.3 and earlier wrote.
pub fn apply_autostart(on: bool) {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, REG_SZ};
    use windows::core::{HSTRING, w};
    if cfg!(debug_assertions) {
        log::info!("autostart {on}: a debug build leaves the Run key alone");
        return;
    }
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let name = w!("Vijver");
    let Ok(exe) = std::env::current_exe() else { return };
    let value = format!("\"{}\"", exe.display());
    unsafe {
        if on {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, key, w!("Vijver (native)"));
            let value = HSTRING::from(value);
            let bytes = std::slice::from_raw_parts(value.as_ptr() as *const u8, (value.len() + 1) * 2);
            let r = RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_SZ.0, Some(bytes.as_ptr() as *const _), bytes.len() as u32);
            if r.is_err() {
                log::warn!("autostart: {r:?}");
            }
        } else {
            let mut buf = [0u16; 1024];
            let mut len = (buf.len() * 2) as u32;
            let current = RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len))
                .ok()
                .ok()
                .map(|_| String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]));
            if current.is_some_and(|c| c.eq_ignore_ascii_case(&value)) {
                let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name);
            }
        }
    }
}

/// A config list of apps as an expandable row: each app by name with a button that
/// takes it off the list (`[launcher] hidden`, `[notifications] ignore`).
struct AppList {
    title: &'static str,
    /// The accordion's id in `open`.
    id: &'static str,
    list: fn(&Config) -> Vec<String>,
    key: &'static str,
    /// How an entry reads (an app id becomes its Start-menu name).
    name: fn(&str) -> String,
    button: &'static str,
    hint: &'static str,
}

fn app_list(spec: AppList, c: impl Fn() -> Config + Copy + 'static, open: Signal<Option<&'static str>>) -> View {
    let AppList { title, id: row, list, key, name, button, hint } = spec;
    let entries = move || list(&c());
    let expanded = move || open.get() == Some(row);
    let summary = move || match entries().len() {
        0 => "None".to_string(),
        1 => "1 app".to_string(),
        n => format!("{n} apps"),
    };
    let remove = move |entry: String| {
        let mut all = entries();
        all.retain(|e| *e != entry);
        set_config(key, toml_edit::value(all.into_iter().collect::<toml_edit::Array>()));
    };
    accordion(
        nav_row(title, move || SharedString::from(summary()), false, expanded, move || open.update(|o| *o = if *o == Some(row) { None } else { Some(row) })),
        expanded,
        Some(
            view()
                .gap(px(8.0))
                .child(each(
                    entries,
                    |e: &String| e.clone(),
                    move |entry, _| {
                        let entry = entry.get_untracked();
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(12.0))
                            .child(ui(name(&entry), 14.0).flex_1().number_of_lines(1).opacity(0.8))
                            .child(pill(button, false, move || remove(entry.clone())))
                    },
                ))
                .child(ui(hint, 12.0).opacity(0.6))
                .into_element(),
        ),
    )
}

fn hidden_apps(c: impl Fn() -> Config + Copy + 'static, open: Signal<Option<&'static str>>) -> View {
    app_list(
        AppList {
            title: "Hidden apps",
            id: "hidden",
            list: |c| c.launcher.hidden.clone(),
            key: "launcher.hidden",
            name: |id| crate::services::apps::name_by_id(id).unwrap_or_else(|| id.to_string()),
            button: "Show",
            hint: "Hide an app with Ctrl+H in the launcher. A search still finds it, folded away under Hidden.",
        },
        c,
        open,
    )
}

fn ignored_notifications(c: impl Fn() -> Config + Copy + 'static, open: Signal<Option<&'static str>>) -> View {
    app_list(
        AppList {
            title: "Ignored notifications",
            id: "ignored",
            list: |c| c.notifications.ignore.clone(),
            key: "notifications.ignore",
            name: |entry| crate::services::apps::name_by_id(entry).unwrap_or_else(|| entry.to_string()),
            button: "Allow",
            hint: "Hover a notification and choose Ignore app. Vijver then shows no card, toast or count for that app; Windows still keeps its notifications.",
        },
        c,
        open,
    )
}

pub fn system(navigate: impl Fn(&'static str) + Copy + 'static) -> View {
    let config = hub::subscribe::<Config>("config");
    let notifications = hub::subscribe::<NotificationsState>("notifications");
    let c = move || config.get().unwrap_or_default();
    let open = signal(None::<&'static str>);
    let toggle_row = |title: &'static str, get: fn(&Config) -> bool, key: &'static str| {
        row(control_row(
            title,
            "",
            toggle(move || get(&c()), || false, 0.12, move |on| set_config(key, toml_edit::value(on))).label(title),
        ))
    };
    let search_host = move || {
        let url = c().launcher.search_url.replace("{query}", "x");
        url.split("://").nth(1).and_then(|r| r.split('/').next()).map(|h| h.trim_start_matches("www.").to_string()).unwrap_or_else(|| "Custom".into())
    };
    let access = move || match notifications.get().map(|n| n.status) {
        Some("ok") => "Allowed",
        Some("no-identity") => "Needs identity",
        Some("denied") => "Not allowed",
        Some("error") => "Unavailable",
        _ => "…",
    };
    let edit_row = |title: &'static str, summary: Box<dyn Fn() -> String>, id: &'static str, value: fn(&Config) -> String, placeholder: &'static str, hint: &'static str, key: &'static str, valid: fn(&str) -> bool| {
        accordion(
            nav_row(title, move || SharedString::from(summary()), false, move || open.get() == Some(id), move || open.update(|o| *o = if *o == Some(id) { None } else { Some(id) })),
            move || open.get() == Some(id),
            Some(
                view()
                    .gap(px(8.0))
                    .child(field(move || value(&c()), placeholder, move |v| {
                        let v = v.trim().to_string();
                        if valid(&v) {
                            set_config(key, toml_edit::value(v));
                        }
                    }))
                    .child(ui(hint, 12.0).opacity(0.6))
                    .into_element(),
            ),
        )
    };
    // The window manager the minimap works with; the summary names the one in use.
    let workspaces = hub::subscribe::<crate::services::wm::WorkspacesState>("workspaces");
    let manager_summary = move || {
        let s = workspaces.get().unwrap_or_default();
        let name = if s.manager_name.is_empty() { "…".to_string() } else { s.manager_name.clone() };
        let state = if s.available { name } else { format!("{name}, not running") };
        if c().window_manager == "auto" { format!("Auto: {state}") } else { state }
    };
    let window_manager = accordion(
        nav_row("Window manager", move || SharedString::from(manager_summary()), false, move || open.get() == Some("wm"), move || {
            open.update(|o| *o = if *o == Some("wm") { None } else { Some("wm") })
        }),
        move || open.get() == Some("wm"),
        Some(
            view()
                .gap(px(8.0))
                .child(choice(
                    [("auto", "Auto"), ("leopardwm", "LeopardWM"), ("glazewm", "GlazeWM"), ("komorebi", "komorebi"), ("windows", "Windows")]
                        .map(|(v, l)| (v.to_string(), l.to_string()))
                        .to_vec(),
                    move || c().window_manager,
                    |v| set_config("window_manager", toml_edit::value(v)),
                ))
                .child(
                    ui(
                        "What the minimap and its peek work with. Auto uses LeopardWM, GlazeWM or komorebi, whichever runs, and otherwise Windows' own desktops (where windows can't be dragged between desktops).",
                        12.0,
                    )
                    .opacity(0.6),
                )
                .into_element(),
        ),
    );
    view()
        .px(px(30.0))
        .gap(px(6.0))
        .child(toggle_row("Start with Windows", |c| c.startup.autostart, "startup.autostart"))
        // `vijver ipc …` and `vijver widget …` in any new terminal (services/cli_path.rs).
        .child(row(control_row(
            "Add Vijver to PATH",
            "vijver in any terminal",
            toggle(move || c().startup.path, || false, 0.12, move |on| set_config("startup.path", toml_edit::value(on))).label("Add Vijver to PATH"),
        )))
        .child(row(control_row(Msg::LanguageLabel.text(), Msg::RestartHint.text(), choice(
            vec![("en".into(), "English".into()), ("nl".into(), "Nederlands".into()), ("system".into(), "Windows".into())],
            move || c().language.id().into(),
            |v| set_config("language", toml_edit::value(v)),
        ))))
        .child(window_manager)
        .child(edit_row(
            "Launcher shortcut",
            Box::new(move || c().launcher.hotkey),
            "hotkey",
            |c| c.launcher.hotkey.clone(),
            "Alt+Space",
            "Like Alt+Space or Ctrl+Alt+K. Press Enter to apply.",
            "launcher.hotkey",
            |v| !v.is_empty(),
        ))
        .child(edit_row(
            "Overview shortcut",
            Box::new(move || {
                let k = c().overview.hotkey;
                if k.trim().is_empty() { "Off".into() } else { k }
            }),
            "overview-hotkey",
            |c| c.overview.hotkey.clone(),
            "Win+Shift+Tab",
            "Every workspace at once. Like Win+Shift+Tab; empty for none. Press Enter to apply.",
            "overview.hotkey",
            |_| true,
        ))
        .child(edit_row(
            "Web search",
            Box::new(search_host),
            "search",
            |c| c.launcher.search_url.clone(),
            "https://www.google.com/search?q={query}",
            "{query} is replaced with what you type in the launcher. Press Enter to apply.",
            "launcher.search_url",
            |v| v.contains("{query}"),
        ))
        .child(hidden_apps(c, open))
        .child(toggle_row("Notification toasts", |c| c.notifications.toasts, "notifications.toasts"))
        .child(ignored_notifications(c, open))
        .child(row(nav_row("Notification access", move || SharedString::from(access()), true, || false, move || navigate("ms-settings:privacy-notifications"))))
        .child(toggle_row("Volume and brightness indicators", |c| c.feedback.enabled, "feedback.enabled"))
        .child(heading("Windows"))
        .child(row(nav_row("Mouse", "Windows", true, || false, move || navigate("ms-settings:mousetouchpad"))))
        .child(row(nav_row("Keyboard language", "Windows", true, || false, move || navigate("ms-settings:regionlanguage"))))
        .child(row(nav_row("Lock screen", "Windows", true, || false, move || navigate("ms-settings:lockscreen"))))
        .child(row(nav_row("Power and sleep", "Windows", true, || false, move || navigate("ms-settings:powersleep"))))
        .child(row(nav_row("Date and time", "Windows", true, || false, move || navigate("ms-settings:dateandtime"))))
        .child(heading("Vijver"))
        .child(row(nav_row("Open config.toml", "Everything above, and more", true, || false, move || navigate("vijver:config"))))
}

// ---------- Information ----------

/// Settings → Updates (from the winget updates badge): the app upgrades winget found, each with
/// a checkbox (all ticked at first), and Update for the ticked ones. `close` closes
/// Settings when the update starts; its progress shows on the Installs card.
pub fn app_updates(close: impl Fn() + Copy + 'static) -> View {
    use crate::services::installs::{Check, InstallsState, Package};
    use std::collections::HashSet;
    let installs = hub::subscribe::<InstallsState>("installs");
    let packages = move || installs.get().map(|s| s.updates.packages).unwrap_or_default();
    let updating = move || installs.get().is_some_and(|s| s.updates.status == "updating");
    let checking = move || installs.with(|s| s.as_ref().is_some_and(|s| s.updates.check == Check::Checking));
    let error = move || installs.with(|s| s.as_ref().and_then(|s| s.updates.error()).unwrap_or_default().to_owned());
    // The ones left out: an app winget finds later starts ticked.
    let skipped = signal(HashSet::<String>::new());
    let chosen = move || {
        let skip = skipped.get();
        packages().into_iter().filter(|p| !skip.contains(&p.id)).map(|p| p.id).collect::<Vec<_>>()
    };
    let all_chosen = move || chosen().len() == packages().len();
    let row = move |p: ReadSignal<Package>| {
        let package = p.get_untracked();
        let id = package.id.clone();
        let ticked = {
            let id = id.clone();
            computed(move || !skipped.get().contains(&id))
        };
        let icon_key = crate::services::apps::icon_key_for_package(&package.name);
        let icon_key = signal(icon_key);
        let icon_url = move || icon_key.get().and_then(|k| app_icon(&k));
        // Its last try failed: why (the Installs popup has the installer's own lines).
        let failure = {
            let id = id.clone();
            move || installs.with(|s| s.as_ref().and_then(|s| s.updates.failures.get(&id).map(|f| f.message.clone())))
        };
        let failure2 = failure.clone();
        view()
            .min_h(px(56.0))
            .py(px(8.0))
            .px(px(14.0))
            .flex_row()
            .items_center()
            .gap(px(14.0))
            .rounded(move || px(theme().panel_radius))
            .bg(tok(|t| t.panel_row))
            .hover(|s| s.bg(tok(|t| t.panel_row_hover)))
            .on_press(move || {
                let id = id.clone();
                skipped.update(|s| {
                    if !s.remove(&id) {
                        s.insert(id);
                    }
                });
            })
            // The checkbox.
            .child(
                view()
                    .w(px(22.0))
                    .h(px(22.0))
                    .items_center()
                    .justify_center()
                    .rounded(move || px(6.0 * theme().control_roundness.max(0.3)))
                    .border_1()
                    .border_color(move || if ticked.get() { theme().accent } else { fade(theme().text, 0.35) })
                    .bg(move || if ticked.get() { theme().accent } else { Rgba { a: 0.0, ..theme().accent } })
                    .child(icon("check", 14.0, tok(|t| t.on_accent)).hide_if(move || !ticked.get())),
            )
            .child(
                view().w(px(28.0)).h(px(28.0)).items_center().justify_center().child(when(
                    move || icon_url().is_some(),
                    move || image(move || SharedString::from(icon_url().unwrap_or_default())).w(px(28.0)).h(px(28.0)).object_fit(ResizeMode::Contain),
                )),
            )
            .child(
                view()
                    .flex_1()
                    .gap(px(2.0))
                    .child(ui(package.name.clone(), 14.0).font_weight(FontWeight::MEDIUM).number_of_lines(1))
                    .child(ui(format!("{} → {}", package.version, package.available), 12.0).opacity(0.6).tabular_nums().number_of_lines(1))
                    .child(
                        ui(move || SharedString::from(format!("Last try failed: {}", failure().unwrap_or_default())), 12.0)
                            .number_of_lines(2)
                            .text_color(tok(|t| t.status_danger))
                            .hide_if(move || failure2().is_none()),
                    ),
            )
    };
    view()
        .px(px(30.0))
        .gap(px(6.0))
        .child(
            view()
                .h(px(32.0))
                .flex_row()
                .items_center()
                .child(ui(move || SharedString::from(installs.get().unwrap_or_default().updates.summary()), 13.0).font_weight(FontWeight::MEDIUM).opacity(0.6).flex_1())
                .child(
                    ui(move || SharedString::from(if all_chosen() { "Select none" } else { "Select all" }), 13.0)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(tok(|t| t.accent))
                        .on_press(move || {
                            if all_chosen() {
                                skipped.set(packages().into_iter().map(|p| p.id).collect());
                            } else {
                                skipped.set(HashSet::new());
                            }
                        })
                        .hide_if(move || packages().len() < 2 || updating()),
                ),
        )
        .child(ui(move || SharedString::from(error()), 13.0).line_height(px(18.0)).text_color(tok(|t| t.status_danger)).hide_if(move || error().is_empty()))
        .child(each(packages, |p: &Package| p.id.clone(), move |p, _| row(p)))
        .child(
            view()
                .pt(px(14.0))
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(
                    ui(
                        move || SharedString::from(if updating() { "Updating…" } else if checking() || !error().is_empty() || packages().is_empty() { "" } else { "One administrator prompt for the ticked apps. Follow progress on the Installs card." }),
                        12.0,
                    )
                    .line_height(px(17.0))
                    .opacity(0.6)
                    .flex_1(),
                )
                .child(pill("Check again", false, move || {
                    std::thread::spawn(|| crate::services::installs::updates_check());
                }).hide_if(move || updating() || checking()))
                .child(
                    pill(
                        move || SharedString::from(match chosen().len() {
                            1 => "Update 1 app".to_string(),
                            n => format!("Update {n} apps"),
                        }),
                        true,
                        move || {
                            let ids = chosen();
                            if ids.is_empty() {
                                return;
                            }
                            close();
                            std::thread::spawn(move || {
                                if let Err(e) = crate::services::installs::updates_start(ids) {
                                    log::warn!("updates: {e}");
                                }
                            });
                        },
                    )
                    .hide_if(move || chosen().is_empty() || updating() || checking() || !error().is_empty()),
                ),
        )
}

pub fn information() -> View {
    let info = signal(None::<SystemInfo>);
    spawn(async move {
        if let Ok(i) = blocking(crate::services::sysinfo::system_info).await {
            info.set(i);
        }
    });
    let rows: [(&str, fn(&SystemInfo) -> String); 7] = [
        ("OS", |i| i.os.clone()),
        ("Host", |i| i.host.clone()),
        ("Board", |i| i.board.clone()),
        ("CPU", |i| i.cpu.clone()),
        ("GPU", |i| i.gpu.clone()),
        ("Memory", |i| i.memory.clone()),
        ("Disk", |i| i.disk.clone()),
    ];
    let mut list = view().px(px(30.0)).gap(px(2.0));
    for (n, (label, get)) in rows.into_iter().enumerate() {
        list = list.child(
            view()
                .h(px(44.0))
                .flex_row()
                .items_center()
                .gap(px(14.0))
                .border_b(px(1.0))
                .border_color(tok(|t| fade(t.panel_text, 0.08)))
                .child(ui(format!("{}", n + 1), 13.0).w(px(16.0)).opacity(0.4).tabular_nums())
                .child(ui(label, 14.0).w(px(70.0)).opacity(0.6))
                .child(
                    text(move || SharedString::from(info.get().map(|i| get(&i)).unwrap_or_else(|| "…".into())))
                        .flex_1()
                        .number_of_lines(1)
                        .font_family(move || SharedString::from(theme().font_display))
                        .text_size(px(18.0))
                        .text_color(tok(|t| t.text)),
                ),
        );
    }
    view()
        .gap(px(20.0))
        .child(view().px(px(30.0)).gap(px(4.0))
            .child(row(nav_row(Msg::GettingStarted.text(), "Setup guide", true, || false, || super::open_page("welcome"))))
            .child(row(nav_row(Msg::Diagnostics.text(), "Services and logs", true, || false, || super::open_page("diagnostics"))))
            .child(row(nav_row("App updates", "winget", true, || false, || super::open_page("updates")))))
        .child(list)
        .child(updates())
        .child(
            view().px(px(30.0)).gap(px(6.0)).child(
                ui(
                    "A Pond-inspired desktop shell for Windows, MIT-licensed. Design, motion and colour schemes come from pond-interface, © Butterfly Interaction Inc., BSD-3-Clause; not affiliated with or endorsed by Butterfly. Icons: Phosphor (MIT). Drawn with Native Shell (NSH, Apache-2.0).",
                    13.0,
                )
                .line_height(px(19.0))
                .opacity(0.6),
            ),
        )
}

/// The part of a release's notes about what changed (the install text after it is for
/// people downloading the zip), its Markdown as plain text: headings without their #,
/// list items with a bullet.
fn changes_of(notes: &str) -> String {
    notes
        .replace("\r\n", "\n")
        .split("\n## Install")
        .next()
        .unwrap_or_default()
        .lines()
        .map(|l| {
            let t = l.trim_start();
            if t.starts_with('#') {
                t.trim_start_matches('#').trim().to_string()
            } else if let Some(item) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
                format!("• {item}")
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

/// Vijver's own version and updates (services/self_update.rs): the state, check now, the
/// new version's notes and Update, and whether to check and offer pre-releases.
fn updates() -> View {
    use crate::services::self_update::SelfUpdate;
    let state = hub::subscribe::<SelfUpdate>("self-update");
    let config = hub::subscribe::<Config>("config");
    let s = move || state.get().unwrap_or_default();
    let c = move || config.get().unwrap_or_default();
    let latest = move || s().latest.map(|r| r.version).unwrap_or_default();
    let status = move || {
        let s = s();
        match s.status.as_str() {
            "checking" => "Checking for updates…".to_string(),
            "current" => "Up to date".to_string(),
            "available" if crate::services::self_update::managed() => format!("Vijver {} is available. Open the release page and run the new MSI.", latest()),
            "available" if s.from_source => format!("Vijver {} is out. This is a build from source: update it with git pull and cargo build.", latest()),
            "available" => format!("Vijver {} is available", latest()),
            "downloading" => format!("Downloading Vijver {}…", latest()),
            "installing" => format!("Installing Vijver {}; it restarts in a moment…", latest()),
            "failed" => s.error.clone(),
            _ if !c().updates.check => "Not checking for updates".to_string(),
            _ => String::new(),
        }
    };
    let busy = move || matches!(s().status.as_str(), "checking" | "downloading" | "installing");
    let can_install = move || s().status == "available" && !s().from_source && !crate::services::self_update::managed();
    let toggle_row = |title: &'static str, get: fn(&Config) -> bool, key: &'static str| {
        row(control_row(title, "", toggle(move || get(&c()), || false, 0.12, move |on| set_config(key, toml_edit::value(on))).label(title)))
    };
    let install = move || {
        spawn(async move {
            // The new version starts once this one has quit.
            if let Ok(Ok(())) = blocking(crate::services::self_update::install).await {
                nsh_core::element::desktop::quit();
            }
        });
    };
    view()
        .px(px(30.0))
        .gap(px(6.0))
        .child(heading("Vijver"))
        .child(
            view()
                .p(px(16.0))
                .gap(px(10.0))
                .rounded(move || px(theme().panel_radius))
                .bg(tok(|t| t.panel_row))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            view()
                                .flex_1()
                                .gap(px(2.0))
                                .child(ui(format!("Version {}", env!("CARGO_PKG_VERSION")), 15.0).font_weight(FontWeight::MEDIUM))
                                .child(ui(move || SharedString::from(status()), 13.0).line_height(px(18.0)).opacity(0.65).hide_if(move || status().is_empty())),
                        )
                        .child(pill("Check now", false, move || {
                            blocking(crate::services::self_update::check);
                        }).hide_if(move || busy() || can_install()))
                        .child(pill(move || SharedString::from(format!("Update to {}", latest())), true, install).hide_if(move || !can_install())),
                )
                .child(
                    ui(move || SharedString::from(s().latest.map(|r| changes_of(&r.notes)).unwrap_or_default()), 13.0)
                        .line_height(px(19.0))
                        .opacity(0.8)
                        .hide_if(move || !matches!(s().status.as_str(), "available" | "downloading" | "installing")),
                )
                .child(
                    ui("Release page", 13.0)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(tok(|t| t.accent))
                        .on_press(move || {
                            if let Some(page) = s().latest.map(|r| r.page).filter(|p| !p.is_empty()) {
                                std::thread::spawn(move || {
                                    let _ = crate::services::open_uri(&page);
                                });
                            }
                        })
                        .hide_if(move || s().latest.is_none_or(|r| r.page.is_empty())),
                ),
        )
        .child(toggle_row("Check for updates", |c| c.updates.check, "updates.check"))
        .child(toggle_row("Include pre-releases", |c| c.updates.prerelease, "updates.prerelease").hide_if(crate::services::self_update::managed))
}
