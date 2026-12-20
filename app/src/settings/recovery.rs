//! Backup controls shared by Settings and the isolated recovery window.

use crate::locale::Msg;
use super::controls::{heading, pill, ui};
use crate::config::recovery::{self, Backup, Bundle};
use crate::{hub, paths, services};
use crate::ui::*;
use nsh_core::element::input;
use nsh_core::prelude::*;

thread_local! {
    static PICKED: std::cell::RefCell<Option<Result<Bundle, String>>> = const { std::cell::RefCell::new(None) };
}

/// Settings closes on blur. Keep the dialog on its own COM thread and bring
/// back the same screen with the exact bytes that were checked for preview.
fn pick() {
    let Some(device) = super::LAST.with(|l| l.get()).and_then(|cx| cx.monitor.get_untracked()) else { return };
    super::close(false);
    let task = std::thread::spawn(|| {
        services::widget_install::pick_settings()
            .and_then(|p| p.map(|path| Bundle::read(&path)).transpose())
    });
    detached_run(|| {
        spawn(async move {
            let selected = blocking(move || task.join()).await.ok().and_then(Result::ok)
                .unwrap_or_else(|| Err("Couldn't open the settings file.".into()));
            if let Some(cx) = crate::ipc::sidebar_on(&device).or_else(crate::ipc::focused) {
                PICKED.with(|v| *v.borrow_mut() = selected.transpose());
                super::open(cx, "recovery");
            }
        });
    });
}

#[derive(Clone, Copy)]
struct Actions {
    busy: Signal<bool>,
    message: Signal<String>,
    backups: Signal<Vec<Backup>>,
    refresh: Option<Signal<Result<String, String>>>,
}

impl Actions {
    fn run(self, action: impl FnOnce() -> Result<String, String> + Send + 'static) {
        if self.busy.get_untracked() { return; }
        self.busy.set(true);
        self.message.set(Msg::Working.text().into());
        spawn(async move {
            let safe = self.refresh.is_some();
            let result = blocking(move || {
                let message = action().unwrap_or_else(|e| format!("Couldn't finish. {e}"));
                let list = recovery::backups();
                let status = safe.then(super::diagnostics::inspect_config);
                (message, list, status)
            }).await;
            match result {
                Ok((message, list, status)) => {
                    match list {
                        Ok(backups) => {
                            self.backups.set(backups);
                            self.message.set(message);
                        }
                        Err(e) => self.message.set(format!("{message} Couldn't list backups. {e}")),
                    }
                    if let (Some(target), Some(status)) = (self.refresh, status) { target.set(status); }
                }
                Err(_) => self.message.set("Recovery operation interrupted.".into()),
            }
            self.busy.set(false);
        });
    }
}

fn transfer(actions: Actions) -> View {
    let picked = PICKED.with(|v| v.borrow_mut().take());
    let preview = picked.as_ref().map(|b| match b {
        Ok(bundle) => bundle.preview().unwrap_or_else(|e| e),
        Err(e) => e.clone(),
    }).unwrap_or_default();
    let bundle = signal(picked.and_then(Result::ok));
    let label = signal(String::new());
    view().gap(px(8.0))
        .child(heading("Transfer settings"))
        .child(ui("Exports include profiles, widget settings and custom themes. Keep the file private. Widget code, storage and permissions stay on this PC.", 13.0).line_height(px(19.0)))
        .child(view().flex_row().flex_wrap().gap(px(6.0))
            .child(pill("Export settings", false, move || actions.run(|| {
                recovery::export().map(|p| format!("Saved {}", p.display()))
            })))
            .child(pill("Import…", false, pick).disabled(move || actions.busy.get()))
            .child(pill("Open exports", false, move || {
                let dir = paths::config_dir().join("exports");
                if let Err(e) = std::fs::create_dir_all(&dir).map_err(|e| e.to_string()).and_then(|_| services::open_uri(&dir.to_string_lossy())) {
                    actions.message.set(e);
                }
            })))
        .child(ui(preview.clone(), 13.0).line_height(px(19.0)).hide_if(move || preview.is_empty()))
        .child(view().gap(px(6.0)).hide_if(move || bundle.with(Option::is_none))
            .child(ui("Import replaces settings after backing them up. Startup and PATH choices stay local. Review imported widgets again in Sidebar. Conflicting themes get new names.", 13.0).line_height(px(19.0)))
            .child(view().flex_row().gap(px(8.0))
                .child(pill("Confirm import", true, move || {
                    if !actions.busy.get_untracked() && let Some(data) = bundle.get_untracked() {
                        bundle.set(None);
                        actions.run(move || recovery::import(&data));
                    }
                }))
                .child(pill(Msg::Cancel.text(), false, move || bundle.set(None)))))
        .child(heading("Named snapshot"))
        .child(view().flex_row().gap(px(8.0))
            .child(view().flex_1().h(px(36.0)).rounded(px(9.0)).bg(tok(|t| fade(t.panel_text, 0.08)))
                .child(input().absolute().inset_0().px(px(12.0)).label("Snapshot name").placeholder("Snapshot name")
                    .on_change(move |v: &str| label.set(v.into()))
                    .placeholder_color(move || Hsla::from(fade(theme().text, 0.55)))
                    .caret_color(move || Hsla::from(theme().accent))
                    .font_family(move || SharedString::from(theme().font))
                    .text_size(px(13.0)).text_color(tok(|t| t.text))))
            .child(pill("Save snapshot", false, move || {
                let name = label.get_untracked();
                actions.run(move || recovery::snapshot(&name));
            })))
}

pub fn controls(refresh: Option<Signal<Result<String, String>>>) -> View {
    let live = refresh.is_none();
    let actions = Actions {
        busy: signal(false),
        message: signal(String::new()),
        backups: signal(Vec::new()),
        refresh,
    };
    let confirmed = signal(None::<std::path::PathBuf>);
    let warning = hub::subscribe::<String>("backup-error");
    actions.run(|| Ok(String::new()));
    let mut body = view().gap(px(8.0));
    if live { body = body.px(px(30.0)).child(transfer(actions)); }
    body.child(heading(Msg::RestoreSettings.text()))
        .child(ui(Msg::RestoreHelp.text(), 13.0).line_height(px(19.0)))
        .child(ui(move || SharedString::from(warning.get().unwrap_or_default()), 13.0)
            .text_color(tok(|t| t.status_danger)).hide_if(move || warning.get().is_none_or(|s| s.is_empty())))
        .child(ui(move || SharedString::from(actions.message.get()), 13.0).line_height(px(19.0))
            .hide_if(move || actions.message.get().is_empty()))
        .child(view().flex_row().gap(px(8.0))
            .child(pill(Msg::Refresh.text(), false, move || {
                confirmed.set(None);
                actions.run(|| Ok(String::new()));
            }))
            .child(pill(Msg::OpenBackups.text(), false, move || {
                let dir = paths::config_dir().join("backups");
                if let Err(e) = services::open_uri(&dir.to_string_lossy()) { actions.message.set(e); }
            }).hide_if(move || actions.backups.with(Vec::is_empty))))
        .child(ui(Msg::Empty.text(), 13.0).opacity(0.7)
            .hide_if(move || actions.busy.get() || !actions.backups.with(Vec::is_empty)))
        .child(each(move || actions.backups.get(), |b: &Backup| b.path.clone(), move |entry, _| {
            let selected = move || confirmed.with(|path| entry.with(|b| path.as_ref() == Some(&b.path)));
            view().p(px(10.0)).rounded(px(10.0)).bg(tok(|t| fade(t.panel_text, 0.06)))
                .child(view().flex_row().items_center().gap(px(6.0))
                    .child(ui(move || SharedString::from(entry.get().label), 13.0).flex_1().line_height(px(19.0)))
                    // A queued double click or repeated UI Automation Invoke
                    // must never turn selection into confirmation.
                    .child(pill(Msg::Restore.text(), false, move || {
                        if !actions.busy.get_untracked() {
                            confirmed.set(Some(entry.get_untracked().path));
                        }
                    })))
                .child(view().gap(px(6.0)).hide_if(move || !selected())
                    .child(ui(Msg::ConfirmHelp.text(), 13.0))
                    .child(view().flex_row().gap(px(6.0))
                        .child(pill(Msg::ConfirmRestore.text(), true, move || {
                            let backup = entry.get_untracked();
                            if !actions.busy.get_untracked() && confirmed.get_untracked().as_ref() == Some(&backup.path) {
                                confirmed.set(None);
                                actions.run(move || recovery::restore(&backup, live));
                            }
                        }))
                        .child(pill(Msg::Cancel.text(), false, move || confirmed.set(None)))))
        }))
}
