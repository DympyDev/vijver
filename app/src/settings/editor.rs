//! The theme editor (Settings → Appearance → New theme / Customize / Edit). Every change shows live across the whole shell
//! until you save or leave; leaving without saving goes back to the saved theme. Saving
//! writes a user theme with only the tokens you changed (the site's Theme tokens page).
//!
//! The sections are the semantic tokens (base, type, cards, panels, overlay, controls,
//! status); Advanced lists every per-element token, derived from those unless set.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use nsh_base::{ColorChannel, ColorPickerEvent, ColorSpace, color_area, color_picker, color_slider};
use nsh_core::element::input;
use nsh_core::{TouchEvent, TouchPhase};
use nsh_core::prelude::*;
use serde_json::Value;

use super::controls::{accordion, choice, icon_pill, nav_row, pill, quiet_button, ui};
use super::derive::{self, Kind, Meta};
use crate::theme::{self, Draft, Summary, Tokens};
use crate::ui::*;

const MONO: &str = "Consolas";

#[derive(Clone, Copy)]
struct Ed {
    themes: Signal<Vec<Summary>>,
    draft: Signal<Draft>,
    /// The last saved or loaded draft (None for a new one), to spot unsaved edits.
    saved: Signal<Option<Draft>>,
    message: Signal<String>,
    confirm_delete: Signal<bool>,
    filter: Signal<String>,
    /// The open section ("" for none).
    open: Signal<&'static str>,
    advanced: Signal<bool>,
    /// The colour token whose picker is open.
    picking: Signal<Option<String>>,
    /// The base theme's complete tokens (what this one extends; Unthemed's otherwise).
    base_memo: Memo<Tokens>,
    /// What the theme sets: the base's tokens under its own.
    effective_memo: Memo<Tokens>,
    /// Every token, per-element ones derived.
    full_memo: Memo<Tokens>,
    /// Earlier drafts to undo to (newest last), and undone ones to redo.
    undo: Signal<Vec<Draft>>,
    redo: Signal<Vec<Draft>>,
    /// What the last change touched and when: changes to one thing in quick succession
    /// (a slider drag, typing a name) undo as one.
    last_change: Signal<Option<(String, Instant)>>,
    /// The seed colours (Start from colours): background, accent, text ("" = automatic).
    seeds: Signal<(String, String, String)>,
}

/// How many steps undo keeps.
const UNDO_DEPTH: usize = 200;
/// Changes to the same thing within this of each other are one undo step.
const COALESCE: Duration = Duration::from_millis(1000);

impl Ed {
    fn new(draft: Draft, saved: Option<Draft>, themes: Vec<Summary>) -> Self {
        let draft = signal(draft);
        let themes = signal(themes);
        // Memoize `extends` so `base_memo` only recalculates when the base theme changes,
        // not on every colour-picker or slider drag pixel.
        let extends_memo = computed(move || draft.with(|d| d.extends.clone()));
        let base_memo = computed(move || {
            let extends = extends_memo.get();
            themes.with(|themes| {
                themes
                    .iter()
                    .find(|t| Some(&t.id) == extends.as_ref())
                    .or_else(|| themes.iter().find(|t| t.id == theme::FALLBACK))
                    .map(|t| t.tokens.clone())
                    .unwrap_or_default()
            })
        });
        let effective_memo = computed(move || {
            let mut t = base_memo.get();
            t.extend(draft.with(|d| d.tokens.clone()));
            t
        });
        // Keywords ("windows", "auto") as colours; again when Windows' accent changes.
        let accent = crate::hub::subscribe::<crate::services::appmode::AccentPalette>("windows-accent");
        let full_memo = computed(move || {
            accent.with(|_| ());
            derive::derive(&theme::resolve_keywords(&effective_memo.get()), draft.with(|d| d.glass))
        });
        let start = theme::resolve_keywords(&effective_memo.get_untracked());
        let opaque = |k: &str| derive::parse(&derive::text(start.get(k))).map(|c| derive::format(derive::C { a: 1.0, ..c })).unwrap_or_default();
        Ed {
            undo: signal(Vec::new()),
            redo: signal(Vec::new()),
            last_change: signal(None),
            // A gradient panel's background is its first colour, as the shell takes it.
            seeds: signal((
                {
                    let c = theme::from_draft("", "", true, &start).panel_fill;
                    derive::format(derive::C { r: c.r as f64 * 255.0, g: c.g as f64 * 255.0, b: c.b as f64 * 255.0, a: 1.0 })
                },
                opaque("accent"),
                String::new(),
            )),
            draft,
            saved: signal(saved),
            themes,
            message: signal(String::new()),
            confirm_delete: signal(false),
            filter: signal(String::new()),
            open: signal("Base"),
            advanced: signal(false),
            picking: signal(None),
            base_memo,
            effective_memo,
            full_memo,
        }
    }

    fn base(self) -> Tokens {
        self.base_memo.get()
    }

    fn effective(self) -> Tokens {
        self.effective_memo.get()
    }

    /// What a token would be without this theme setting it: the base's value, or for a
    /// per-element token derived from this theme's colours.
    fn inherited(self, token: &str) -> Option<Value> {
        let base = self.base();
        if let Some(v) = base.get(token) {
            return Some(v.clone());
        }
        let mut rest = self.effective();
        rest.remove(token);
        derive::derived_value(&theme::resolve_keywords(&rest), token, self.draft.with_untracked(|d| d.glass))
    }

    /// Change the draft, as an undo step (merged with the last one when it changed the
    /// same `what` a moment ago).
    fn change(self, what: &str, f: impl FnOnce(&mut Draft)) {
        let before = self.draft.get_untracked();
        let mut after = before.clone();
        f(&mut after);
        if after == before {
            return;
        }
        let now = Instant::now();
        let merge = self.last_change.with_untracked(|l| l.as_ref().is_some_and(|(w, at)| w == what && now.duration_since(*at) < COALESCE));
        if !merge {
            self.undo.update(|u| {
                u.push(before);
                if u.len() > UNDO_DEPTH {
                    u.remove(0);
                }
            });
        }
        self.last_change.set(Some((what.to_string(), now)));
        self.redo.set(Vec::new());
        self.draft.set(after);
    }

    /// Step back (or forward) through the changes. The theme's id stays: undoing past a
    /// save doesn't turn it back into a new theme.
    fn step(self, back: bool) {
        let (from, to) = if back { (self.undo, self.redo) } else { (self.redo, self.undo) };
        let Some(mut target) = from.with_untracked(|s| s.last().cloned()) else { return };
        from.update(|s| {
            s.pop();
        });
        let current = self.draft.get_untracked();
        to.update(|s| s.push(current.clone()));
        target.id = current.id;
        target.user = current.user;
        self.last_change.set(None);
        self.picking.set(None);
        self.draft.set(target);
    }

    fn set(self, token: &str, value: Value) {
        // Setting a token back to the inherited value is the same as not setting it.
        if derive::text(self.inherited(token).as_ref()) == derive::text(Some(&value)) {
            self.reset(token);
        } else {
            self.change(token, |d| {
                d.tokens.insert(token.to_string(), value);
            });
        }
    }

    fn reset(self, token: &str) {
        self.change(token, |d| {
            d.tokens.remove(token);
        });
    }

    /// Fill in every colour from the seeds, as one undo step.
    fn fill_in(self) {
        let (bg, accent, text) = self.seeds.get_untracked();
        let glass = self.draft.with_untracked(|d| d.glass);
        let palette = super::palette::fill_in(&bg, &accent, Some(text.as_str()).filter(|t| !t.trim().is_empty()), glass);
        let base = self.base();
        self.last_change.set(None);
        self.change("seeds", |d| {
            for (k, v) in palette {
                // Same as the base: not set by this theme.
                if derive::text(base.get(&k)) == derive::text(Some(&v)) {
                    d.tokens.remove(&k);
                } else {
                    d.tokens.insert(k, v);
                }
            }
        });
        self.last_change.set(None);
        self.flash("Filled in from the seed colours; Ctrl+Z undoes it".into());
    }

    fn own(self, token: &str) -> bool {
        self.draft.with(|d| d.tokens.contains_key(token))
    }

    fn dirty(self) -> bool {
        self.saved.with(|s| s.as_ref() != Some(&self.draft.get()))
    }

    fn flash(self, text: String) {
        self.message.set(text.clone());
        let message = self.message;
        set_timeout(Duration::from_millis(2500), move || {
            if message.get_untracked() == text {
                message.set(String::new());
            }
        });
    }

    fn matches(self, token: &str, label: &str, group: &str) -> bool {
        let q = self.filter.get().trim().to_lowercase();
        q.is_empty() || token.contains(&q) || label.to_lowercase().contains(&q) || group.to_lowercase().contains(&q)
    }

    fn save(self, as_new: bool) {
        let mut d = self.draft.get_untracked();
        if as_new {
            d.id = None;
        }
        match theme::save(&d) {
            Ok(id) => {
                d.id = Some(id.clone());
                d.user = true;
                self.draft.set(d.clone());
                self.saved.set(Some(d));
                self.themes.set(theme::summaries());
                self.flash(format!("Saved as {id}"));
            }
            Err(e) => self.flash(e),
        }
    }
}

/// The editor for theme `id` (a theme of yours), or a new theme based on `base`.
pub fn editor(id: Option<String>, base: String, on_close: impl Fn() + Copy + 'static) -> View {
    let themes = theme::summaries();
    let loaded = id.as_deref().and_then(theme::draft_of);
    let fresh = || {
        let b = themes.iter().find(|t| t.id == base).or(themes.first());
        Draft {
            id: None,
            label: format!("My {}", b.map(|b| b.label.as_str()).unwrap_or("theme")),
            description: String::new(),
            glass: b.is_none_or(|b| b.glass),
            extends: Some(b.map(|b| b.id.clone()).unwrap_or_else(|| theme::FALLBACK.into())),
            tokens: Tokens::new(),
            user: false,
            wallpaper: String::new(),
        }
    };
    let draft = loaded.clone().unwrap_or_else(fresh);
    let ed = Ed::new(draft, loaded, themes);
    follow_preview(ed);
    // In a text field these stay the field's own (KeyOptions' default).
    on_key_with("ctrl+z", KeyOptions::default(), move |_| ed.step(true));
    on_key_with("ctrl+y", KeyOptions::default(), move |_| ed.step(false));
    on_key_with("ctrl+shift+z", KeyOptions::default(), move |_| ed.step(false));

    view()
        .flex_row()
        .px(px(30.0))
        .gap(px(24.0))
        .items_start()
        .child(aside(ed, on_close))
        .child(sections(ed))
}

/// Show the draft across the shell (coalesced while dragging), until the editor goes.
fn follow_preview(ed: Ed) {
    let shown_id = theme().id;
    let next: Rc<RefCell<Option<crate::theme::Theme>>> = Rc::default();
    let pending = Rc::new(Cell::new(false));
    let alive = Rc::new(Cell::new(true));
    {
        let (next, pending, alive) = (next.clone(), pending.clone(), alive.clone());
        effect(move || {
            let tokens = ed.effective();
            let (label, glass) = ed.draft.with(|d| (d.label.clone(), d.glass));
            *next.borrow_mut() = Some(theme::from_draft(&shown_id, &label, glass, &tokens));
            if !pending.replace(true) {
                let (next, pending, alive) = (next.clone(), pending.clone(), alive.clone());
                set_timeout(Duration::from_millis(60), move || {
                    pending.set(false);
                    if let Some(t) = next.borrow_mut().take().filter(|_| alive.get()) {
                        set_theme(t);
                    }
                });
            }
        });
    }
    cleanup(move || {
        alive.set(false);
        set_theme(theme::load(&crate::config::active_theme()));
    });
}

// ---------- the left column ----------

fn label_field(title: &'static str, child: impl IntoElement) -> View {
    view().gap(px(6.0)).child(ui(title, 13.0).opacity(0.6)).child(child)
}

fn line_input(value: impl Fn() -> String + 'static, placeholder: &'static str, on_change: impl Fn(String) + 'static) -> View {
    view().h(px(34.0)).rounded(px(9.0)).bg(tok(|t| t.panel_row)).child(
        input()
            .absolute()
            .inset_0()
            .px(px(10.0))
            .value(value)
            .placeholder(placeholder)
            .placeholder_color(move || Hsla::from(fade(theme().text, 0.4)))
            .caret_color(move || Hsla::from(theme().accent))
            .font_family(move || SharedString::from(theme().font))
            .text_size(px(14.0))
            .text_color(tok(|t| t.text))
            .on_change(move |s: &str| on_change(s.to_string())),
    )
}

fn aside(ed: Ed, on_close: impl Fn() + Copy + 'static) -> View {
    let preview_memo = computed(move || {
        let (label, glass) = ed.draft.with(|d| (d.label.clone(), d.glass));
        ed.effective_memo.with(|eff| theme::from_draft("preview", &label, glass, eff))
    });
    // The base: every other theme as a pill.
    let bases = move || {
        let own_id = ed.draft.with(|d| d.id.clone());
        ed.themes.with(|ts| ts.iter().filter(|t| Some(&t.id) != own_id.as_ref()).cloned().collect::<Vec<_>>())
    };
    let set_count = move || ed.draft.with(|d| d.tokens.len());
    let base_label = move || {
        let extends = ed.draft.with(|d| d.extends.clone());
        ed.themes.with(|ts| ts.iter().find(|t| Some(&t.id) == extends.as_ref()).map(|t| t.label.clone()).unwrap_or_else(|| "Unthemed".into()))
    };
    let has_id = move || ed.draft.with(|d| d.id.is_some());
    let own_theme = move || ed.draft.with(|d| d.id.is_some() && d.user);
    view()
        .w(px(270.0))
        .flex_shrink(0.0)
        .gap(px(12.0))
        .child(super::pages::preview_live(preview_memo))
        .child(label_field("Name", line_input(move || ed.draft.with(|d| d.label.clone()), "", move |s| ed.change("label", |d| d.label = s))))
        .child(label_field("Description", line_input(move || ed.draft.with(|d| d.description.clone()), "One line for the picker", move |s| ed.change("description", |d| d.description = s))))
        .child(label_field("Wallpaper", line_input(move || ed.draft.with(|d| d.wallpaper.clone()), "Image file or linear-gradient(…)", move |s| ed.change("wallpaper", |d| d.wallpaper = s))))
        .child(label_field(
            "Based on",
            view().flex_row().flex_wrap().gap(px(4.0)).child(each(
                bases,
                |t: &Summary| t.id.clone(),
                move |t, _| {
                    let t = t.get_untracked();
                    let id = t.id.clone();
                    let id2 = t.id.clone();
                    let on = std::rc::Rc::new(move || ed.draft.with(|d| d.extends.as_deref() == Some(id2.as_str())));
                    let on2 = on.clone();
                    view()
                        .h(px(28.0))
                        .px(px(10.0))
                        .justify_center()
                        .rounded(px(8.0))
                        .bg(move || if on() { fade(theme().panel_text, 0.12) } else { theme().panel_row })
                        .hover(|s| s.bg(tok(|t| t.panel_row_hover)))
                        .on_press(move || ed.change("extends", |d| d.extends = Some(id.clone())))
                        .child(ui(t.label, 13.0).opacity(move || if on2() { 1.0f32 } else { 0.7 }))
                },
            )),
        ))
        .child(label_field(
            "Style",
            choice(vec![("glass".into(), "Glass".into()), ("solid".into(), "Solid".into())], move || if ed.draft.with(|d| d.glass) { "glass".into() } else { "solid".into() }, move |v| ed.change("style", |d| d.glass = v == "glass")),
        ))
        .child(
            ui(
                move || {
                    let n = set_count();
                    SharedString::from(format!(
                        "{} set by this theme; the rest come from {}. Changes show everywhere right away; Ctrl+Z undoes one, leaving without saving undoes them all.",
                        if n == 1 { "1 token".to_string() } else { format!("{n} tokens") },
                        base_label()
                    ))
                },
                12.0,
            )
            .line_height(px(17.0))
            .opacity(0.55),
        )
        .child(actions(ed, has_id, own_theme, on_close))
        .child(
            ui(
                move || {
                    let m = ed.message.get();
                    SharedString::from(if m.is_empty() && ed.dirty() { "Unsaved changes".to_string() } else { m })
                },
                12.0,
            )
            .min_h(px(17.0))
            .opacity(0.7),
        )
        .child(contrast_notes(ed))
}

/// Text that's hard to read on its background: one line per pair, opening its section.
/// The editor's buttons, in two rows that keep their place: saving and undo/redo, then
/// the lesser ones (the clipboard, the folder, Delete). Delete asks in its own row,
/// which its question replaces until you answer.
fn actions(ed: Ed, has_id: impl Fn() -> bool + Copy + 'static, own_theme: impl Fn() -> bool + Copy + 'static, on_close: impl Fn() + Copy + 'static) -> View {
    let copy_json = move || match theme::copy(&ed.draft.get_untracked()) {
        Ok(()) => ed.flash("Copied as JSON".into()),
        Err(e) => ed.flash(e),
    };
    let paste_json = move || match theme::paste() {
        Ok(pasted) => {
            // Pasting into a theme of yours replaces its contents (it keeps its id, so
            // Save overwrites it); anything else becomes a new theme.
            let current = ed.draft.get_untracked();
            let own = current.id.is_some() && current.user;
            let id = if own { current.id.clone() } else { None };
            let extends = pasted.extends.clone().filter(|b| Some(b) != id.as_ref()).or(current.extends.clone());
            ed.last_change.set(None);
            ed.change("paste", |d| *d = Draft { id, user: own, extends, ..pasted });
            ed.last_change.set(None);
            ed.saved.set(None);
            ed.flash(if own { "Pasted; save to replace this theme".into() } else { "Pasted; save to keep it".into() });
        }
        Err(e) => ed.flash(e),
    };
    let delete = move || {
        ed.confirm_delete.set(false);
        let Some(id) = ed.draft.with_untracked(|d| d.id.clone()) else { return };
        match theme::delete(&id) {
            Ok(()) => on_close(),
            Err(e) => ed.flash(e),
        }
    };
    let can_save = move || ed.dirty() || !has_id();

    let main = view()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(
            pill(move || SharedString::from(if has_id() { "Save" } else { "Save theme" }), true, move || {
                if can_save() {
                    ed.save(false)
                }
            })
            .opacity(move || if can_save() { 1.0f32 } else { 0.4 }),
        )
        .child(pill("Save as new", false, move || ed.save(true)).hide_if(move || !has_id()))
        .child(view().flex_1())
        .child(icon_pill("editor-undo", "Undo (Ctrl+Z)", move || ed.undo.with(|u| !u.is_empty()), move || ed.step(true)))
        .child(icon_pill("editor-redo", "Redo (Ctrl+Y)", move || ed.redo.with(|r| !r.is_empty()), move || ed.step(false)));

    let lesser = view()
        .flex_row()
        .flex_1()
        .items_center()
        .child(quiet_button("Copy JSON", false, copy_json))
        .child(quiet_button("Paste JSON", false, paste_json))
        .child(quiet_button("Folder", false, || {
            if let Err(e) = theme::open_folder() {
                log::warn!("themes folder: {e}");
            }
        }))
        .child(view().flex_1())
        .child(quiet_button("Delete", true, move || ed.confirm_delete.set(true)).hide_if(move || !own_theme()));
    let question = view()
        .flex_row()
        .flex_1()
        .items_center()
        .gap(px(4.0))
        .child(ui("Delete this theme?", 12.0).px(px(8.0)).opacity(0.75))
        .child(view().flex_1())
        .child(quiet_button("Cancel", false, move || ed.confirm_delete.set(false)))
        .child(
            view()
                .h(px(28.0))
                .px(px(10.0))
                .justify_center()
                .rounded(px(8.0))
                .bg(tok(|t| fade(t.status_danger, 0.16)))
                .hover(|s| s.bg(tok(|t| fade(t.status_danger, 0.26))))
                .on_press(delete)
                .child(ui("Delete", 12.0).font_weight(FontWeight::SEMIBOLD).text_color(tok(|t| t.status_danger))),
        );

    view()
        .gap(px(8.0))
        .child(main)
        .child(
            view()
                .h(px(28.0))
                .flex_row()
                .child(lesser.hide_if(move || ed.confirm_delete.get()))
                .child(question.hide_if(move || !ed.confirm_delete.get())),
        )
}

fn contrast_notes(ed: Ed) -> View {
    let low = computed(move || {
        ed.full_memo.with(|t| super::palette::low_contrast(t).into_iter().map(|(p, r)| (p.label, p.text, p.section, r)).collect::<Vec<_>>())
    });
    view()
        .gap(px(4.0))
        .hide_if(move || low.with(|l| l.is_empty()))
        .child(ui(format!("Low contrast (aim for {}:1 or more)", super::palette::MIN_CONTRAST), 12.0).font_weight(FontWeight::MEDIUM).text_color(tok(|t| t.status_caution)))
        .child(each(
            move || low.get(),
            |(label, _, _, _): &(&str, &str, &str, f64)| *label,
            move |item, _| {
                let (label, token, section, _) = item.get_untracked();
                view()
                    .h(px(26.0))
                    .px(px(8.0))
                    .rounded(px(7.0))
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .bg(tok(|t| t.panel_row))
                    .hover(|s| s.bg(tok(|t| t.panel_row_hover)))
                    .on_press(move || {
                        ed.filter.set(String::new());
                        ed.open.set(section);
                        ed.picking.set(Some(token.to_string()));
                    })
                    .child(ui(label, 12.0).flex_1().number_of_lines(1).opacity(0.85))
                    .child(ui(move || SharedString::from(format!("{:.1}:1", item.with(|i| i.3))), 12.0).font_family(MONO).text_color(tok(|t| t.status_caution)))
            },
        ))
}

// ---------- the sections ----------

fn sections(ed: Ed) -> View {
    let semantic = derive::semantic_tokens();
    let derived = derive::derived_tokens();
    let mut col = view().flex_1().min_w(px(0.0)).gap(px(8.0)).child(line_input(move || ed.filter.get(), "Find a token", move |s| ed.filter.set(s)).mb(px(4.0)));
    col = col.child(seeds_section(ed));
    for group in derive::SEMANTIC {
        let name = group.name;
        let metas: Vec<Meta> = group.tokens.to_vec();
        let visible = {
            let metas = metas.clone();
            move || metas.iter().any(|m| ed.matches(m.token, m.label, name))
        };
        let own = {
            let metas = metas.clone();
            move || metas.iter().filter(|m| ed.own(m.token)).count()
        };
        let count = metas.len();
        let expanded = move || !ed.filter.get().trim().is_empty() || ed.open.get() == name;
        let note = group.note;
        let content = view()
            .child(when(expanded, move || {
                let mut rows = view().child(ui(note, 12.0).line_height(px(17.0)).opacity(0.55).mb(px(6.0)));
                for m in metas.clone() {
                    rows = rows.child(token_row(ed, Rc::from(m.token), m.label.to_string(), Some(m.kind), name));
                }
                rows
            }))
            .into_element();
        col = col.child(
            accordion(
                nav_row(name, move || SharedString::from(match own() {
                    0 => count.to_string(),
                    n => format!("{n} set"),
                }), false, expanded, move || ed.open.update(|o| *o = if *o == name { "" } else { name })),
                expanded,
                Some(content),
            )
            .hide_if({
                let visible = visible.clone();
                move || !visible()
            }),
        );
    }

    // Advanced: the per-element tokens, then any token the theme sets that Vijver doesn't
    // use (a typo, say), so it can be seen and reset.
    let label_of = |t: &str| derive::element_label(t).map(str::to_string).unwrap_or_else(|| t.to_string());
    let mut groups: Vec<(&'static str, Vec<String>)> = theme::ELEMENTS.iter().map(|(name, tokens)| (*name, tokens.iter().map(|(k, _)| k.to_string()).collect())).collect();
    let other: Vec<String> = ed.effective().keys().filter(|k| !semantic.contains(k.as_str()) && !derived.contains(k.as_str())).cloned().collect();
    if !other.is_empty() {
        groups.push(("Not used", other));
    }
    let all: Vec<(&'static str, String)> = groups.iter().flat_map(|(g, ts)| ts.iter().map(move |t| (*g, t.clone()))).collect();
    let overrides = {
        let all = all.clone();
        move || all.iter().filter(|(_, t)| ed.own(t)).count()
    };
    let any_visible = {
        let all = all.clone();
        move || all.iter().any(|(g, t)| ed.matches(t, &label_of(t), g))
    };
    let expanded = move || !ed.filter.get().trim().is_empty() || ed.advanced.get();
    let content = view()
        .child(when(expanded, move || {
            let mut body = view().child(
                ui("Single parts of the shell. Each follows the sections above unless you set it here; reset goes back to following them. Tokens under Not used aren't ones Vijver knows (a typo, or one it no longer uses) and change nothing.", 12.0)
                    .line_height(px(17.0))
                    .opacity(0.55)
                    .mb(px(6.0)),
            );
            for (group, tokens) in groups.clone() {
                let shown = {
                    let tokens = tokens.clone();
                    move || tokens.iter().any(|t| ed.matches(t, &label_of(t), group))
                };
                let set = {
                    let tokens = tokens.clone();
                    move || tokens.iter().filter(|t| ed.own(t)).count()
                };
                body = body.child(
                    view()
                        .flex_row()
                        .justify_between()
                        .mt(px(14.0))
                        .mb(px(2.0))
                        .pb(px(6.0))
                        .border_b(px(1.0))
                        .border_color(tok(|t| fade(t.panel_text, 0.1)))
                        .hide_if({
                            let shown = shown.clone();
                            move || !shown()
                        })
                        .child(ui(group.to_uppercase(), 12.0).font_weight(FontWeight::SEMIBOLD).opacity(0.6))
                        .child(ui(move || SharedString::from(match set() {
                            0 => String::new(),
                            n => format!("{n} set"),
                        }), 12.0).opacity(0.6)),
                );
                for token in tokens {
                    let label = label_of(&token);
                    body = body.child(token_row(ed, Rc::from(token), label, None, group));
                }
            }
            body
        }))
        .into_element();
    col.child(
        accordion(
            nav_row("Advanced", move || SharedString::from(match overrides() {
                0 => "Per element".to_string(),
                n => format!("{n} overridden"),
            }), false, expanded, move || ed.advanced.update(|a| *a = !*a)),
            expanded,
            Some(content),
        )
        .hide_if(move || !any_visible()),
    )
}

// ---------- one token ----------

/// A text field edited freely, applied on Enter or when it loses the focus.
fn value_field(value: impl Fn() -> String + 'static, width: f32, on_commit: impl Fn(String) + 'static) -> View {
    let editing = signal(false);
    let text = signal(String::new());
    let value = Rc::new(value);
    let on_commit = Rc::new(on_commit);
    let commit = {
        let (value, on_commit) = (value.clone(), on_commit.clone());
        Rc::new(move || {
            if !editing.get_untracked() {
                return;
            }
            editing.set(false);
            let t = text.get_untracked().trim().to_string();
            if !t.is_empty() && t != value() {
                on_commit(t);
            }
        })
    };
    let shown = {
        let value = value.clone();
        move || if editing.get() { text.get() } else { value() }
    };
    let submit = commit.clone();
    view().w(px(width)).h(px(28.0)).flex_shrink(0.0).rounded(move || px(theme().panel_radius * 0.875)).bg(tok(|t| t.panel_row)).child(
        input()
            .absolute()
            .inset_0()
            .px(px(8.0))
            .value(shown)
            .caret_color(move || Hsla::from(theme().accent))
            .font_family(MONO)
            .text_size(px(12.0))
            .text_color(tok(|t| t.text))
            .on_focus(move || {
                text.set(value());
                editing.set(true);
            })
            .on_change(move |s: &str| text.set(s.to_string()))
            .on_submit(move |_: &str| submit())
            .on_blur(move || commit()),
    )
}

/// The fonts Vijver bundles (ui.rs), suggested before the installed ones.
const BUNDLED_FONTS: [&str; 3] = ["Onest", "Instrument Serif", "Advent Pro"];

/// A font token's field: typed as text like the others, and while it's edited the
/// families that match the first one typed (bundled first, then installed;
/// services/fonts.rs) are listed under the row, each in its own font. Clicking one
/// sets the token to it. Returns the field and the list.
fn font_field(value: impl Fn() -> String + Copy + 'static, on_commit: impl Fn(String) + 'static) -> (View, View) {
    crate::services::fonts::load();
    let installed = crate::hub::subscribe::<Vec<String>>("fonts");
    let editing = signal(false);
    let typed = signal(String::new());
    let field = element_ref();
    let on_commit = Rc::new(on_commit);
    let commit = Rc::new(move || {
        if !editing.get_untracked() {
            return;
        }
        editing.set(false);
        let t = typed.get_untracked().trim().to_string();
        if !t.is_empty() && t != value() {
            on_commit(t);
        }
    });
    let matches = computed(move || {
        if !editing.get() {
            return Vec::new();
        }
        let want = theme::first_family_of(&typed.get()).to_lowercase();
        let installed = installed.get().unwrap_or_default();
        let bundled = BUNDLED_FONTS.iter().map(|f| f.to_string());
        let others = installed.into_iter().filter(|f| !BUNDLED_FONTS.iter().any(|b| b.eq_ignore_ascii_case(f)));
        bundled.chain(others).filter(|f| f.to_lowercase().contains(&want) && f.to_lowercase() != want).take(8).collect::<Vec<_>>()
    });
    let choose = {
        let commit = commit.clone();
        Rc::new(move |family: String| {
            typed.set(family);
            commit();
            field.blur();
        })
    };
    let (submit, leave) = (commit.clone(), commit);
    let input = view().w(px(200.0)).h(px(28.0)).flex_shrink(0.0).rounded(move || px(theme().panel_radius * 0.875)).bg(tok(|t| t.panel_row)).child(
        input()
            .element_ref(&field)
            .absolute()
            .inset_0()
            .px(px(8.0))
            .value(move || if editing.get() { typed.get() } else { value() })
            .caret_color(move || Hsla::from(theme().accent))
            .font_family(MONO)
            .text_size(px(12.0))
            .text_color(tok(|t| t.text))
            .on_focus(move || {
                typed.set(value());
                editing.set(true);
            })
            .on_change(move |s: &str| typed.set(s.to_string()))
            .on_submit(move |_: &str| submit())
            // A moment later: a press on a suggestion may blur the field first.
            .on_blur(move || {
                let leave = leave.clone();
                set_timeout(Duration::from_millis(150), move || leave());
            }),
    );
    let list = view().pl(px(14.0)).pr(px(32.0)).pb(px(8.0)).gap(px(2.0)).hide_if(move || matches.get().is_empty()).child(each(
        move || matches.get(),
        |f: &String| f.clone(),
        move |f, _| {
            let family = f.get_untracked();
            let choose = choose.clone();
            let picked = family.clone();
            view()
                .h(px(30.0))
                .px(px(10.0))
                .rounded(px(8.0))
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .hover(|s| s.bg(tok(|t| t.panel_row_hover)))
                .on_press(move || choose(picked.clone()))
                .child(text("Aa").w(px(28.0)).number_of_lines(1).font_family(SharedString::from(family.clone())).text_size(px(16.0)).text_color(tok(|t| t.text)))
                .child(ui(family, 13.0).number_of_lines(1).opacity(0.85))
        },
    ));
    (input, list)
}

/// A small slider (0–1) for a number token: drag or click along it.
fn mini_slider(width: f32, frac: impl Fn() -> f32 + Copy + 'static, on_input: impl Fn(f32) + 'static) -> View {
    let start = signal((0.0f32, 0.0f32));
    let at = move |x: f32| (x / width).clamp(0.0, 1.0);
    view()
        .w(px(width))
        .h(px(24.0))
        .flex_shrink(0.0)
        .on_touch(move |e: &TouchEvent| {
            let Some(p) = e.points.iter().find(|p| p.changed).or(e.points.first()) else { return };
            match e.phase {
                TouchPhase::Start => {
                    start.set((p.location.x.0, p.page.x.0));
                    on_input(at(p.location.x.0));
                }
                TouchPhase::Move => {
                    let (x0, page0) = start.get_untracked();
                    on_input(at(x0 + p.page.x.0 - page0));
                }
                _ => {}
            }
        })
        .child(view().absolute().left(px(0.0)).right(px(0.0)).top(px(10.0)).h(px(4.0)).rounded(px(2.0)).bg(tok(|t| fade(t.panel_text, 0.15))).pointer_events(PointerEvents::None))
        .child(view().absolute().left(px(0.0)).top(px(10.0)).h(px(4.0)).w(move || px(frac() * width)).rounded(px(2.0)).bg(tok(|t| t.accent)).pointer_events(PointerEvents::None))
        .child(
            view()
                .absolute()
                .top(px(5.0))
                .left(move || px(frac() * width - 7.0))
                .w(px(14.0))
                .h(px(14.0))
                .rounded(px(7.0))
                .bg(tok(|t| t.accent))
                .border_2()
                .border_color(tok(|t| t.panel_fill))
                .pointer_events(PointerEvents::None),
        )
}

fn rgba_of(v: &str) -> Rgba {
    crate::theme::parse_color(v).unwrap_or(Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 })
}

/// The swatch's picker: Pond-free, NSH's colour area with hue and opacity sliders.
fn picker(ed: Ed, token: Rc<str>) -> View {
    let t1 = token.clone();
    color_picker_for(move || ed.full_memo.with(|t| derive::text(t.get(t1.as_ref()))), true, move |v| ed.set(&token, Value::String(v)))
}

/// A colour picker for any value; `with_alpha` adds the opacity slider.
fn color_picker_for(value: impl Fn() -> String + 'static, with_alpha: bool, on_change: impl Fn(String) + 'static) -> View {
    view().pt(px(4.0)).pb(px(10.0)).pl(px(14.0)).child(
        color_picker()
            .value(move || Some(Hsla::from(rgba_of(&value()))))
            .on_change(move |e: &ColorPickerEvent| {
                if let ColorPickerEvent::Change(c, _) = e {
                    let c = Rgba::from(*c);
                    let a = if with_alpha { c.a as f64 } else { 1.0 };
                    on_change(derive::format(derive::C { r: c.r as f64 * 255.0, g: c.g as f64 * 255.0, b: c.b as f64 * 255.0, a }));
                }
            })
            .child(
                view()
                    .gap(px(10.0))
                    .child(color_area().w(px(300.0)).h(px(130.0)).thumb_style(|s| s.size(px(14.0)).rounded(px(7.0)).border_2().border_color(Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 })))
                    .child(
                        color_slider()
                            .color_space(ColorSpace::Hsb)
                            .channel(ColorChannel::Hue)
                            .w(px(300.0))
                            .h(px(18.0))
                            .justify_center()
                            .track_style(|s| s.h(px(10.0)).rounded(px(5.0)))
                            .thumb_style(|s| s.size(px(14.0)).rounded(px(7.0)).border_2().border_color(Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 })),
                    )
                    .child(
                        color_slider()
                            .channel(ColorChannel::Alpha)
                            .w(px(300.0))
                            .h(px(18.0))
                            .justify_center()
                            .track_style(|s| s.h(px(10.0)).rounded(px(5.0)))
                            .thumb_style(|s| s.size(px(14.0)).rounded(px(7.0)).border_2().border_color(Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }))
                            .hide_if(move || !with_alpha),
                    ),
            ),
    )
}

/// Under a text token's row: its contrast on its background, when that's too low.
fn contrast_line(ed: Ed, token: &str) -> View {
    let Some(pair) = super::palette::PAIRS.iter().find(|p| p.text == token) else { return view() };
    let ratio = computed(move || ed.full_memo.with(|t| super::palette::contrast(t, pair)).filter(|r| *r < super::palette::MIN_CONTRAST));
    let see_through = move || ed.full_memo.with(|t| derive::parse(&derive::text(t.get(pair.background))).is_some_and(|c| c.a < 1.0));
    view().pl(px(14.0)).pb(px(6.0)).hide_if(move || ratio.get().is_none()).child(
        ui(
            move || {
                SharedString::from(format!(
                    "{:.1}:1 on {}: hard to read (aim for {}:1).{}",
                    ratio.get().unwrap_or(0.0),
                    pair.background,
                    super::palette::MIN_CONTRAST,
                    if see_through() { " A see-through fill counts the brightest and darkest window behind it." } else { "" }
                ))
            },
            12.0,
        )
        .line_height(px(17.0))
        .text_color(tok(|t| t.status_caution)),
    )
}

/// One seed colour: a swatch that opens its picker, the value as text, and (for the
/// optional ones) a reset back to automatic.
fn seed_row(ed: Ed, label: &'static str, key: &'static str, get: fn(&(String, String, String)) -> String, put: fn(&mut (String, String, String), String), optional: bool) -> View {
    let value = move || ed.seeds.with(get);
    let picking = move || ed.picking.get().as_deref() == Some(key);
    let shown = move || {
        let v = value();
        if v.is_empty() { "Automatic".to_string() } else { v }
    };
    let row = view()
        .h(px(36.0))
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(ui(label, 13.0).flex_1().number_of_lines(1).opacity(0.85))
        .child(
            view()
                .w(px(26.0))
                .h(px(26.0))
                .flex_shrink(0.0)
                .rounded(move || px(7.0 * theme().control_roundness))
                .border_1()
                .border_color(Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.25 })
                .bg(move || if value().is_empty() { Rgba { r: 0.45, g: 0.45, b: 0.45, a: 0.4 } } else { rgba_of(&value()) })
                .on_press(move || ed.picking.update(|p| *p = if p.as_deref() == Some(key) { None } else { Some(key.to_string()) })),
        )
        .child(value_field(shown, 170.0, move |t| {
            if derive::parse(&t).is_some() {
                ed.seeds.update(|s| put(s, t));
            }
        }))
        .child(
            view()
                .w(px(24.0))
                .h(px(24.0))
                .flex_shrink(0.0)
                .rounded(px(6.0))
                .items_center()
                .justify_center()
                .hover(|s| s.bg(tok(|t| t.panel_row_hover)))
                .opacity(move || if optional && !value().is_empty() { 0.7f32 } else { 0.15 })
                .on_press(move || {
                    if optional {
                        ed.seeds.update(|s| put(s, String::new()));
                    }
                })
                .child(ui("↺", 14.0)),
        );
    view().child(row).child(when(picking, move || {
        color_picker_for(move || { let v = value(); if v.is_empty() { "#FFFFFF".into() } else { v } }, false, move |v| ed.seeds.update(|s| put(s, v)))
    }))
}

/// Start from colours: a background, an accent and optionally a text colour fill in
/// every other colour (one undo step), in the draft's glass or solid style.
fn seeds_section(ed: Ed) -> View {
    let expanded = move || ed.filter.get().trim().is_empty() && ed.open.get() == "Seeds";
    let content = view()
        .child(when(expanded, move || {
            view()
                .child(
                    ui("Pick a background and an accent, and Fill in sets every colour from them: text, cards, panels, controls and status colours, light or dark by the background. Then fine-tune below.", 12.0)
                        .line_height(px(17.0))
                        .opacity(0.55)
                        .mb(px(6.0)),
                )
                .child(seed_row(ed, "Background", "seed:background", |s| s.0.clone(), |s, v| s.0 = v, false))
                .child(seed_row(ed, "Accent", "seed:accent", |s| s.1.clone(), |s, v| s.1 = v, false))
                .child(seed_row(ed, "Text", "seed:text", |s| s.2.clone(), |s, v| s.2 = v, true))
                .child(view().flex_row().pt(px(8.0)).child(pill("Fill in colours", true, move || ed.fill_in())))
        }))
        .into_element();
    accordion(
        nav_row("Start from colours", "3 seeds", false, expanded, move || ed.open.update(|o| *o = if *o == "Seeds" { "" } else { "Seeds" })),
        expanded,
        Some(content),
    )
    .hide_if(move || !ed.filter.get().trim().is_empty())
}

/// One token: its label (a dot when this theme sets it), a control for its kind, the
/// value as text, and reset.
fn token_row(ed: Ed, token: Rc<str>, label: String, kind: Option<Kind>, group: &'static str) -> View {
    let t_val = token.clone();
    let value = Rc::new(move || ed.full_memo.with(|t| t.get(t_val.as_ref()).cloned()));
    let kind = kind.unwrap_or_else(|| derive::kind_of(ed.inherited(&token).or_else(&*value).as_ref()));
    let v_text = value.clone();
    let shown_text = Rc::new(move || derive::text(v_text().as_ref()));
    let t_own_dot = token.clone();
    let mut row = view()
        .h(px(36.0))
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(view().w(px(6.0)).h(px(6.0)).rounded(px(3.0)).bg(tok(|t| t.accent)).hide_if(move || !ed.own(&t_own_dot)))
                .child(ui(label.clone(), 13.0).number_of_lines(1).opacity(0.85)),
        );
    let unit = token.ends_with("-radius") || token.ends_with("-blur");
    let mut suggestions = None;
    match kind {
        Kind::Color => {
            let st1 = shown_text.clone();
            let solid = move || {
                let c = rgba_of(&st1());
                Rgba { a: 1.0, ..c }
            };
            let st2 = shown_text.clone();
            let t_pick = token.clone();
            row = row.child(
                view()
                    .w(px(26.0))
                    .h(px(26.0))
                    .flex_shrink(0.0)
                    .flex_row()
                    .overflow_hidden()
                    .rounded(move || px(7.0 * theme().control_roundness))
                    .border_1()
                    .border_color(Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.25 })
                    .bg(Rgba { r: 0.45, g: 0.45, b: 0.45, a: 1.0 })
                    .on_press(move || ed.picking.update(|p| *p = if p.as_deref() == Some(t_pick.as_ref()) { None } else { Some(t_pick.to_string()) }))
                    // Left half the colour itself, right half at its opacity.
                    .child(view().w(px(13.0)).h_full().bg(solid))
                    .child(view().w(px(13.0)).h_full().bg(move || rgba_of(&st2()))),
            );
        }
        Kind::Choice(options) => {
            let st = shown_text.clone();
            let t_set = token.clone();
            row = row.child(choice(
                options.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect(),
                move || st(),
                move |v| ed.set(&t_set, Value::String(v)),
            ));
        }
        Kind::Font => {
            let st_sig = computed({
                let st = shown_text.clone();
                move || st()
            });
            let t_set = token.clone();
            let (field, list) = font_field(move || st_sig.get(), move |t| ed.set(&t_set, Value::String(t)));
            let st2 = shown_text.clone();
            row = row
                .child(
                    text("Aa 12:00")
                        .w(px(76.0))
                        .number_of_lines(1)
                        .font_family(move || SharedString::from(crate::theme::first_family_of(&st2())))
                        .text_size(px(17.0))
                        .text_color(tok(|t| t.text))
                        .opacity(0.9),
                )
                .child(field);
            suggestions = Some(list);
        }
        Kind::Number { min, max, step } => {
            let num_memo = computed({
                let v = value.clone();
                move || v().and_then(|v| v.as_f64().or_else(|| v.as_str()?.trim().parse().ok())).unwrap_or(min)
            });
            let t_set = token.clone();
            row = row.child(mini_slider(
                104.0,
                move || (((num_memo.get() - min) / (max - min)).clamp(0.0, 1.0)) as f32,
                move |f| {
                    let raw = min + f as f64 * (max - min);
                    let v = ((raw / step).round() * step).clamp(min, max);
                    // Steps like 0.05 leave float noise; keep 4 decimals.
                    let v = (v * 10000.0).round() / 10000.0;
                    let n = if v.fract() == 0.0 { Value::from(v as i64) } else { Value::from(v) };
                    ed.set(&t_set, n);
                },
            ));
        }
        Kind::Gradient => {}
    }
    if !matches!(kind, Kind::Choice(_) | Kind::Font) {
        let width = if matches!(kind, Kind::Gradient) { 276.0 } else { 170.0 };
        let is_on_accent = token.as_ref() == "on-accent";
        // A keyword ("windows", "auto") shows as itself; the swatch shows its colour.
        let keyword = move |t: &str| t == theme::WINDOWS || (t == theme::AUTO && is_on_accent);
        let t_eff = token.clone();
        let st = shown_text.clone();
        let field_text = move || {
            let raw = ed.effective_memo.with(|t| derive::text(t.get(t_eff.as_ref())));
            if keyword(raw.as_str()) { raw } else { st() }
        };
        let t_set = token.clone();
        let field = value_field(field_text, width, move |t| match kind {
            Kind::Number { min, max, .. } => {
                if let Ok(n) = t.parse::<f64>() {
                    let n = n.clamp(min, max);
                    ed.set(&t_set, if n.fract() == 0.0 { Value::from(n as i64) } else { Value::from(n) });
                }
            }
            Kind::Color if derive::parse(&t).is_none() && !keyword(t.trim()) => {}
            Kind::Color if keyword(t.trim()) => ed.set(&t_set, Value::String(t.trim().to_string())),
            _ => ed.set(&t_set, Value::String(t)),
        });
        let field = if unit {
            field.child(ui("px", 12.0).font_family(MONO).absolute().right(px(8.0)).top(px(7.0)).opacity(0.45).pointer_events(PointerEvents::None))
        } else {
            field
        };
        row = row.child(field);
    }
    let t_reset1 = token.clone();
    let t_reset2 = token.clone();
    let row = row.child(
        view()
            .w(px(24.0))
            .h(px(24.0))
            .flex_shrink(0.0)
            .rounded(px(6.0))
            .items_center()
            .justify_center()
            .hover(|s| s.bg(tok(|t| t.panel_row_hover)))
            .opacity(move || if ed.own(&t_reset1) { 0.7f32 } else { 0.15 })
            .on_press(move || {
                if ed.own(&t_reset2) {
                    ed.reset(&t_reset2)
                }
            })
            .child(ui("↺", 14.0)),
    );
    let contrast = contrast_line(ed, &token);
    let t_match = token.clone();
    let t_pick_cond = token.clone();
    view()
        .hide_if(move || !ed.matches(&t_match, &label, group))
        .child(row)
        .child(suggestions.unwrap_or_else(view))
        .child(contrast)
        .child(when(move || matches!(kind, Kind::Color) && ed.picking.get().as_deref() == Some(t_pick_cond.as_ref()), move || picker(ed, token.clone())))
}
