//! Notifications (Pond's notifications/State.qml).
//!
//! Pond *is* the notification server. On Windows the Action Center owns notifications,
//! so Vijver mirrors it through `UserNotificationListener`: the list is whatever the
//! Action Center holds (Windows keeps the history), dismissing here removes it there,
//! and new arrivals become Pond's "transient" (inline preview / toast) for 8 s.
//!
//! - Needs package identity (`pnpm identity`, see scripts/identity.ps1) and the user's
//!   "let apps access your notifications" permission. Without them the state says why.
//! - A notification's own click action can't be invoked from a listener, so activating
//!   one focuses (or launches) its app and dismisses it.
//! - Privacy: notification text is never logged.
//!
//! Publishes `notifications` = { status, items (newest first), icons, transient, transientMonitor }.

use crate::{config, hub as state, shell};
use base64::Engine;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use crate::hub::AppHandle;
use windows::core::{Ref, HSTRING};
use windows::Foundation::{Size, TypedEventHandler};
use windows::Storage::Streams::DataReader;
use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus};
use windows::UI::Notifications::{
    KnownNotificationBindings, NotificationKinds, UserNotification, UserNotificationChangedEventArgs,
    UserNotificationChangedKind,
};
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::UI::Shell::{IShellItem2, SHCreateItemFromParsingName};

/// Pond: normal-urgency popups stay 8 s.
const TRANSIENT_MS: u64 = 8000;
/// Arrivals older than this (e.g. replayed at startup) don't pop up.
const FRESH_MS: i64 = 60_000;
/// After the pointer leaves a held toast, it stays this much longer.
const LINGER_MS: u64 = 3000;
/// The pointer is on the toast: it doesn't expire.
static HELD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[derive(Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: u32,
    /// Display name of the sending app.
    pub app: String,
    pub aumid: String,
    /// Pond's summary; empty when the toast has a single line (then `body` holds it).
    pub title: String,
    pub body: String,
    /// Unix ms.
    pub time: i64,
}

/// The frontend tries `key` (an `app_icon` key: the Start-menu icon, crisp at any size)
/// and falls back to `url` (the package logo or the icon file the sender registered).
#[derive(Serialize, Clone, PartialEq, Default)]
pub struct SenderIcon {
    pub key: Option<String>,
    pub url: Option<String>,
}

#[derive(Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NotificationsState {
    /// "starting" | "ok" | "no-identity" | "denied" | "error"
    pub status: &'static str,
    pub items: Vec<Item>,
    /// AUMID → how to draw the sender's icon.
    pub icons: HashMap<String, SenderIcon>,
    pub transient: Option<u32>,
    /// Sidebar label the transient belongs to (the monitor that had focus).
    pub transient_monitor: Option<String>,
}

impl Default for NotificationsState {
    fn default() -> Self {
        Self { status: "starting", items: vec![], icons: HashMap::new(), transient: None, transient_monitor: None }
    }
}

type Job = Box<dyn FnOnce(&UserNotificationListener) + Send>;

enum Msg {
    Changed(UserNotificationChangedKind, u32),
    Expire(u32),
    Job(Job),
}

static TX: OnceLock<Mutex<Sender<Msg>>> = OnceLock::new();
static STATE: Mutex<Option<NotificationsState>> = Mutex::new(None);

fn send(m: Msg) {
    if let Some(tx) = TX.get() {
        let _ = tx.lock().unwrap().send(m);
    }
}

fn snapshot() -> NotificationsState {
    STATE.lock().unwrap().clone().unwrap_or_default()
}

fn update(app: &AppHandle, f: impl FnOnce(&mut NotificationsState)) {
    let next = {
        let mut guard = STATE.lock().unwrap();
        let s = guard.get_or_insert_with(Default::default);
        let before = s.clone();
        f(s);
        if *s == before {
            return;
        }
        s.clone()
    };
    state::publish(app, "notifications", &next);
    shell::toast::sync(app);
}

pub fn clear_transient(app: &AppHandle) {
    update(app, |s| {
        s.transient = None;
        s.transient_monitor = None;
    });
}

fn has_identity() -> bool {
    let mut len = 0u32;
    let _ = unsafe { GetCurrentPackageFullName(&mut len, None) };
    len > 0
}

fn unix_ms(universal: i64) -> i64 {
    // DateTime.UniversalTime: 100 ns ticks since 1601-01-01.
    (universal - 116_444_736_000_000_000) / 10_000
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn read(n: &UserNotification) -> windows::core::Result<Item> {
    let info = n.AppInfo()?;
    let aumid = info.AppUserModelId().map(|s| s.to_string()).unwrap_or_default();
    let app = info.DisplayInfo().and_then(|d| d.DisplayName()).map(|s| s.to_string()).unwrap_or_default();
    let mut texts: Vec<String> = Vec::new();
    if let Ok(binding) = n.Notification()?.Visual()?.GetBinding(&KnownNotificationBindings::ToastGeneric()?) {
        for t in binding.GetTextElements()? {
            let s = t.Text()?.to_string();
            if !s.trim().is_empty() {
                texts.push(s);
            }
        }
    }
    let (title, body) = match texts.len() {
        0 => (String::new(), String::new()),
        1 => (String::new(), texts.remove(0)),
        _ => (texts.remove(0), texts.join("\n")),
    };
    Ok(Item { id: n.Id()?, app, aumid, title, body, time: unix_ms(n.CreationTime()?.UniversalTime) })
}

/// The app's logo as a data URL (works for packaged and most Win32 senders).
fn logo(n: &UserNotification) -> Option<String> {
    let stream = n
        .AppInfo()
        .ok()?
        .DisplayInfo()
        .ok()?
        .GetLogo(Size { Width: 48.0, Height: 48.0 })
        .ok()?
        .OpenReadAsync()
        .ok()?
        .join()
        .ok()?;
    let size = stream.Size().ok()? as u32;
    if size == 0 || size > 512 * 1024 {
        return None;
    }
    let mime = stream.ContentType().map(|s| s.to_string()).unwrap_or_else(|_| "image/png".into());
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    reader.LoadAsync(size).ok()?.join().ok()?;
    let mut bytes = vec![0u8; size as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    let mime = if mime.starts_with("image/") { mime } else { "image/png".into() };
    Some(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

/// Icon file a Win32 sender registered for its toasts (HKCU/HKLM\Software\Classes\AppUserModelId).
fn registered_icon(aumid: &str) -> Option<String> {
    use windows::Win32::System::Registry::{
        RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ,
    };
    let sub = HSTRING::from(format!("Software\\Classes\\AppUserModelId\\{aumid}"));
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let mut buf = [0u16; 520];
        let mut len = (buf.len() * 2) as u32;
        let ok = unsafe {
            RegGetValueW(root, &sub, windows::core::w!("IconUri"), RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len))
        };
        if ok.is_ok() {
            let path = String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]);
            let mime = match path.rsplit('.').next().map(str::to_ascii_lowercase).as_deref() {
                Some("png") => "image/png",
                Some("ico") => "image/x-icon",
                Some("jpg" | "jpeg") => "image/jpeg",
                _ => continue,
            };
            if let Ok(bytes) = std::fs::read(&path) {
                if bytes.len() <= 512 * 1024 {
                    return Some(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)));
                }
            }
        }
    }
    None
}

/// Start-menu entry for the AUMID itself, else one with the sender's display name.
fn start_menu_key(aumid: &str, app: &str) -> Option<String> {
    let direct = unsafe {
        SHCreateItemFromParsingName::<_, _, IShellItem2>(&HSTRING::from(format!("shell:AppsFolder\\{aumid}")), None).is_ok()
    };
    if direct && !aumid.is_empty() {
        return Some(format!("aumid:{aumid}"));
    }
    super::apps::icon_key_by_name(app)
}

fn sender_icon(n: &UserNotification, item: &Item) -> SenderIcon {
    let key = start_menu_key(&item.aumid, &item.app);
    let url = logo(n).or_else(|| registered_icon(&item.aumid));
    SenderIcon { key, url }
}

fn refresh(app: &AppHandle, listener: &UserNotificationListener, logos: &mut HashMap<String, SenderIcon>) {
    let list = match listener.GetNotificationsAsync(NotificationKinds::Toast).and_then(|op| op.join()) {
        Ok(l) => l,
        Err(e) => {
            log::warn!("notifications: list failed: {e}");
            return;
        }
    };
    let filter = config::current(app).notifications;
    let mut items = Vec::new();
    for n in &list {
        match read(&n) {
            Ok(item) => {
                if filter.ignores(&item.app, &item.aumid) {
                    continue;
                }
                if let Some(icon) = logos.get_mut(&item.aumid) {
                    // The Start-menu index may not have been ready the first time.
                    if icon.key.is_none() {
                        icon.key = start_menu_key(&item.aumid, &item.app);
                    }
                } else {
                    let icon = sender_icon(&n, &item);
                    log::debug!("notifications: sender {} key={:?} url={}", item.aumid, icon.key, icon.url.is_some());
                    logos.insert(item.aumid.clone(), icon);
                }
                items.push(item);
            }
            Err(e) => log::debug!("notifications: unreadable entry: {e}"),
        }
    }
    items.sort_by(|a, b| b.time.cmp(&a.time).then(b.id.cmp(&a.id)));
    let icons = logos.clone();
    update(app, |s| {
        s.status = "ok";
        s.items = with_notices(items);
        s.icons = icons;
        if s.transient.is_some_and(|t| !s.items.iter().any(|i| i.id == t)) {
            s.transient = None;
            s.transient_monitor = None;
        }
    });
}

fn arrived(app: &AppHandle, id: u32) {
    if !config::current(app).notifications.toasts {
        return;
    }
    let s = snapshot();
    let Some(item) = s.items.iter().find(|i| i.id == id) else { return };
    if now_ms() - item.time > FRESH_MS {
        return;
    }
    let popup_open = crate::shell::popup::is_open(app, "notifications");
    let Some((sidebar, fullscreen)) = shell::focused_sidebar(app) else { return };
    // Windows holds its own banners back during fullscreen apps and Do Not Disturb; so
    // does Vijver.
    if popup_open || fullscreen || crate::services::toggles::quiet() {
        return;
    }
    log::info!("notifications: new from {}", item.app);
    HELD.store(false, std::sync::atomic::Ordering::Relaxed);
    update(app, |s| {
        s.transient = Some(id);
        s.transient_monitor = Some(sidebar.label().to_string());
    });
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(TRANSIENT_MS));
        expire(id);
    });
}

pub fn init(app: &AppHandle) {
    state::publish(app, "notifications", &NotificationsState::default());
    let app = app.clone();
    let (tx, rx) = channel::<Msg>();
    let _ = TX.set(Mutex::new(tx.clone()));
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let fail = |status: &'static str| {
            update(&app, |s| {
                *s = NotificationsState { status, ..Default::default() };
            });
        };
        if !has_identity() {
            log::info!("notifications: no package identity (run native/scripts/identity.ps1 and restart)");
            return fail("no-identity");
        }
        let listener = match UserNotificationListener::Current() {
            Ok(l) => l,
            Err(e) => {
                log::warn!("notifications: listener unavailable: {e}");
                return fail("error");
            }
        };
        let mut access = listener.GetAccessStatus().unwrap_or(UserNotificationListenerAccessStatus::Unspecified);
        if access == UserNotificationListenerAccessStatus::Unspecified {
            access = listener.RequestAccessAsync().and_then(|op| op.join()).unwrap_or(access);
        }
        if access != UserNotificationListenerAccessStatus::Allowed {
            log::info!("notifications: access {access:?}");
            return fail("denied");
        }
        let events = Mutex::new(tx);
        let handler = TypedEventHandler::new(
            move |_: Ref<UserNotificationListener>, args: Ref<UserNotificationChangedEventArgs>| {
                if let Some(a) = args.as_ref() {
                    let _ = events.lock().unwrap().send(Msg::Changed(a.ChangeKind()?, a.UserNotificationId()?));
                }
                Ok(())
            },
        );
        if let Err(e) = listener.NotificationChanged(&handler) {
            log::warn!("notifications: change events unavailable: {e}");
            return fail("error");
        }
        log::info!("notifications: mirroring the Action Center");
        let mut logos: HashMap<String, SenderIcon> = HashMap::new();
        refresh(&app, &listener, &mut logos);
        // The ignore list, to notice a change (from Settings or a hand edit) within a second.
        let ignore_list = || config::current(&app).notifications.ignore;
        let mut ignoring = ignore_list();
        loop {
            let first = match rx.recv_timeout(Duration::from_secs(1)) {
                Ok(m) => m,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    if ignore_list() != ignoring {
                        ignoring = ignore_list();
                        refresh(&app, &listener, &mut logos);
                    }
                    continue;
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            };
            // Coalesce bursts (an app replacing a toast fires Removed + Added).
            std::thread::sleep(Duration::from_millis(30));
            let mut added = Vec::new();
            let mut dirty = false;
            for m in std::iter::once(first).chain(rx.try_iter()) {
                match m {
                    Msg::Changed(kind, id) => {
                        dirty = true;
                        if kind == UserNotificationChangedKind::Added {
                            added.push(id);
                        }
                    }
                    Msg::Expire(id) => {
                        if snapshot().transient == Some(id) && !HELD.load(std::sync::atomic::Ordering::Relaxed) {
                            clear_transient(&app);
                        }
                    }
                    Msg::Job(job) => job(&listener),
                }
            }
            if dirty {
                refresh(&app, &listener, &mut logos);
                if let Some(id) = added.last() {
                    arrived(&app, *id);
                }
            }
        }
    });
}

fn with_listener(job: impl FnOnce(&UserNotificationListener) + Send + 'static) -> Result<(), String> {
    if snapshot().status != "ok" {
        return Err("notifications unavailable".into());
    }
    send(Msg::Job(Box::new(job)));
    Ok(())
}

// ---------- commands ----------

/// Remove one notification (from the Action Center too).
pub fn notifications_dismiss(app: AppHandle, id: u32) -> Result<(), String> {
    let notice = is_notice(id);
    NOTICES.lock().unwrap().retain(|n| n.item.id != id);
    update(&app, |s| {
        s.items.retain(|i| i.id != id);
        if s.transient == Some(id) {
            s.transient = None;
            s.transient_monitor = None;
        }
    });
    if notice {
        return Ok(());
    }
    with_listener(move |l| {
        let _ = l.RemoveNotification(id);
    })
}

pub fn notifications_clear() -> Result<(), String> {
    NOTICES.lock().unwrap().clear();
    update(&AppHandle, |s| s.items.retain(|i| i.aumid != VIJVER));
    with_listener(|l| {
        let _ = l.ClearNotifications();
    })
}

// ---------- Vijver's own notices ----------

/// The sender name of Vijver's own notices, and their icon's key.
pub const VIJVER: &str = "Vijver";

/// A notice from Vijver itself (an update installed): shown as a notification, in the
/// card, the center and a toast, but not in Windows' notification center, so it needs
/// no package identity to be raised. Clicking it opens `open`.
struct Notice {
    item: Item,
    open: Option<String>,
}

static NOTICES: Mutex<Vec<Notice>> = Mutex::new(Vec::new());
/// Notice ids count down from the top of the range, away from Windows' ids.
static NEXT_NOTICE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(u32::MAX);

fn is_notice(id: u32) -> bool {
    NOTICES.lock().unwrap().iter().any(|n| n.item.id == id)
}

/// Windows' notifications with Vijver's notices, newest first.
fn with_notices(mut items: Vec<Item>) -> Vec<Item> {
    items.retain(|i| i.aumid != VIJVER);
    items.extend(NOTICES.lock().unwrap().iter().map(|n| n.item.clone()));
    items.sort_by(|a, b| b.time.cmp(&a.time).then(b.id.cmp(&a.id)));
    items
}

/// The toast's time is up (or the pointer left it): Vijver's notices end here, as
/// they're not the listener's.
fn expire(id: u32) {
    if is_notice(id) {
        if snapshot().transient == Some(id) && !HELD.load(std::sync::atomic::Ordering::Relaxed) {
            clear_transient(&AppHandle);
        }
    } else {
        send(Msg::Expire(id));
    }
}

/// Raise a notice from Vijver: `title` and `body` as a notification's, and `open` (a
/// URL) for a click.
pub fn notice(app: &AppHandle, title: &str, body: &str, open: Option<String>) {
    let id = NEXT_NOTICE.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    let item = Item { id, app: VIJVER.into(), aumid: VIJVER.into(), title: title.into(), body: body.into(), time: now_ms() };
    NOTICES.lock().unwrap().push(Notice { item, open });
    let logo = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(include_bytes!("../../package/logo.png")));
    update(app, |s| {
        s.items = with_notices(std::mem::take(&mut s.items));
        s.icons.insert(VIJVER.into(), SenderIcon { key: None, url: Some(logo) });
    });
    log::info!("notifications: notice: {title}");
    arrived(app, id);
}

/// A click on one of Vijver's notices: open its link, then dismiss it.
fn activate_notice(app: AppHandle, id: u32) -> Result<(), String> {
    let open = NOTICES.lock().unwrap().iter().find(|n| n.item.id == id).and_then(|n| n.open.clone());
    crate::shell::popup::close(&app);
    if let Some(url) = open {
        super::open_uri(&url)?;
    }
    notifications_dismiss(app, id)
}

/// Pond's activate: focus the sending app (its click action isn't reachable from a
/// listener), then dismiss the notification and close the center.
/// Blocking (run it on a thread): it waits for the listener thread and for LeopardWM.
pub fn notifications_activate(app: AppHandle, id: u32) -> Result<(), String> {
    if is_notice(id) {
        return activate_notice(app, id);
    }
    let Some(item) = snapshot().items.into_iter().find(|i| i.id == id) else { return Ok(()) };
    let (tx, rx) = channel();
    let aumid = item.aumid.clone();
    with_listener(move |_| {
        let _ = tx.send(super::apps::target_exe(&aumid));
    })?;
    let exe = rx.recv_timeout(Duration::from_secs(2)).ok().flatten();
    crate::shell::popup::close(&app);
    let focused = match super::wm::find_app_window(&item.aumid, exe.as_deref()) {
        // LeopardWM's focus waits with tokio timers: a small runtime of its own.
        Some(hwnd) => tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .map_err(|e| e.to_string())?
            .block_on(super::wm::focus_window(hwnd))
            .unwrap_or(false),
        None => false,
    };
    if !focused && !item.aumid.is_empty() {
        super::open_uri(&format!("shell:AppsFolder\\{}", item.aumid))?;
    }
    notifications_dismiss(app, id)
}


/// Leave out an app's notifications from now on (`[notifications] ignore`), by the name
/// notifications show (readable in config.toml), else its AUMID. Its notifications go
/// at once; the Action Center keeps them.
pub fn notifications_ignore(app: AppHandle, id: u32) -> Result<(), String> {
    let Some(item) = snapshot().items.into_iter().find(|i| i.id == id) else { return Ok(()) };
    let entry = if item.app.trim().is_empty() { item.aumid.clone() } else { item.app.trim().to_string() };
    let mut list = config::current(&app).notifications.ignore;
    if !list.iter().any(|i| i.eq_ignore_ascii_case(&entry)) {
        list.push(entry.clone());
    }
    update(&app, |s| {
        s.items.retain(|i| !(i.app == item.app && i.aumid == item.aumid));
        if s.transient.is_some_and(|t| !s.items.iter().any(|i| i.id == t)) {
            s.transient = None;
            s.transient_monitor = None;
        }
    });
    log::info!("notifications: ignoring {entry}");
    config::set_value(&app, "notifications.ignore", toml_edit::value(list.into_iter().collect::<toml_edit::Array>()))
}

/// The pointer entered (`true`) or left the toast: a held toast stays; one left goes
/// `LINGER_MS` later.
pub fn hold_transient(held: bool) {
    HELD.store(held, std::sync::atomic::Ordering::Relaxed);
    if held {
        return;
    }
    let Some(id) = snapshot().transient else { return };
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(LINGER_MS));
        expire(id);
    });
}
