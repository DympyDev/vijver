//! Now playing (Pond's media/State.qml, MPRIS → Windows GSMTC). Publishes `media`.
//!
//! Player choice follows Pond: prefer a session that is playing (Windows' "current"
//! session first), else the current one. The card shows while something plays and for
//! 10 minutes after it stops. Album art is fetched separately (`media_art`) when
//! `artKey` changes, so the state event stays small.

use crate::hub as state;
use base64::Engine;
use serde::Serialize;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::Ref;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::{Buffer, InputStreamOptions};

/// `[widgets.media] hide_after`: minutes the card stays after playback stops (Pond:
/// 10); 0 keeps it shown while a player is open.
fn hide_delay() -> Option<Duration> {
    let minutes = crate::config::widget_number("media", "hide_after", 10.0);
    (minutes > 0.0).then(|| Duration::from_secs_f64(minutes.min(24.0 * 60.0) * 60.0))
}

#[derive(Serialize, Clone, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MediaState {
    pub visible: bool,
    pub playing: bool,
    pub title: String,
    pub subtitle: String,
    pub app: String,
    pub can_play_pause: bool,
    pub can_next: bool,
    pub can_previous: bool,
    pub art_key: Option<String>,
}

struct Shared {
    session: Option<Session>,
    art: Option<(String, String)>, // (key, data url)
}

static SHARED: OnceLock<Mutex<Shared>> = OnceLock::new();
fn shared() -> &'static Mutex<Shared> {
    SHARED.get_or_init(|| Mutex::new(Shared { session: None, art: None }))
}

fn clean(s: windows::core::Result<windows::core::HSTRING>) -> String {
    s.map(|h| h.to_string().trim().to_string()).unwrap_or_default()
}

fn app_name(aumid: &str) -> String {
    // "Spotify.exe", "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "Chrome" ...
    let tail = aumid.rsplit(['!', '\\']).next().unwrap_or(aumid);
    tail.trim_end_matches(".exe").trim_end_matches(".EXE").to_string()
}

fn pick(manager: &Manager) -> Option<Session> {
    let current = manager.GetCurrentSession().ok();
    let playing = |s: &Session| {
        s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).map(|st| st == Status::Playing).unwrap_or(false)
    };
    if let Some(c) = &current {
        if playing(c) {
            return current;
        }
    }
    let sessions = manager.GetSessions().ok()?;
    sessions.into_iter().find(|s| playing(s)).or(current)
}

fn read_art(props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties, key: &str) -> Option<String> {
    let stream = props.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
    let size = stream.Size().ok()? as u32;
    if size == 0 || size > 8 * 1024 * 1024 {
        return None;
    }
    let buffer = Buffer::Create(size).ok()?;
    let filled = stream.ReadAsync(&buffer, size, InputStreamOptions::None).ok()?.join().ok()?;
    let len = filled.Length().ok()? as usize;
    let mut bytes = vec![0u8; len];
    let reader = windows::Storage::Streams::DataReader::FromBuffer(&filled).ok()?;
    reader.ReadBytes(&mut bytes).ok()?;
    let mime = stream.ContentType().map(|c| c.to_string()).ok().filter(|c| c.starts_with("image/")).unwrap_or("image/png".into());
    log::debug!("media art {key}: {len} bytes {mime}");
    Some(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

fn snapshot(manager: &Manager, last_playing: &mut Option<Instant>, hide: Option<Duration>) -> MediaState {
    let Some(session) = pick(manager) else {
        shared().lock().unwrap().session = None;
        return MediaState::default();
    };
    let info = session.GetPlaybackInfo().ok();
    let playing = info.as_ref().and_then(|i| i.PlaybackStatus().ok()).map(|s| s == Status::Playing).unwrap_or(false);
    if playing {
        *last_playing = Some(Instant::now());
    }
    let controls = info.as_ref().and_then(|i| i.Controls().ok());
    let flag = |f: fn(&windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackControls) -> windows::core::Result<bool>| {
        controls.as_ref().map(|c| f(c).unwrap_or(false)).unwrap_or(false)
    };
    let props = session.TryGetMediaPropertiesAsync().ok().and_then(|op| op.join().ok());
    let (title, artist, album, has_thumb) = match &props {
        Some(p) => (clean(p.Title()), clean(p.Artist()), clean(p.AlbumTitle()), p.Thumbnail().is_ok()),
        None => Default::default(),
    };
    let app = app_name(&clean(session.SourceAppUserModelId()));

    let art_key = has_thumb.then(|| {
        let mut h = DefaultHasher::new();
        (&app, &title, &artist, &album).hash(&mut h);
        format!("{:x}", h.finish())
    });
    // Check whether art needs fetching without holding `SHARED` across WinRT stream I/O.
    let need_art = art_key.as_ref().is_some_and(|key| {
        shared().lock().unwrap().art.as_ref().map(|(k, _)| k != key).unwrap_or(true)
    });
    let fetched_art = match (&art_key, &props, need_art) {
        (Some(key), Some(p), true) => read_art(p, key).map(|url| (key.clone(), url)),
        _ => None,
    };
    let art_key = {
        let mut sh = shared().lock().unwrap();
        if let Some(art) = fetched_art {
            sh.art = Some(art);
        }
        sh.session = Some(session);
        art_key.filter(|k| sh.art.as_ref().map(|(a, _)| a == k).unwrap_or(false))
    };

    MediaState {
        visible: playing || last_playing.map(|t| hide.is_none_or(|d| t.elapsed() < d)).unwrap_or(false),
        playing,
        title,
        subtitle: [album, artist].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" • "),
        app,
        can_play_pause: flag(|c| c.IsPlayPauseToggleEnabled()) || flag(|c| c.IsPlayEnabled()) || flag(|c| c.IsPauseEnabled()),
        can_next: flag(|c| c.IsNextEnabled()),
        can_previous: flag(|c| c.IsPreviousEnabled()),
        art_key,
    }
}

/// Subscribe to the change events of every session (re-done when the list changes).
fn watch_sessions(manager: &Manager, tx: &Sender<()>, tokens: &mut Vec<(Session, i64, i64)>) {
    for (s, a, b) in tokens.drain(..) {
        let _ = s.RemoveMediaPropertiesChanged(a);
        let _ = s.RemovePlaybackInfoChanged(b);
    }
    let Ok(sessions) = manager.GetSessions() else { return };
    for s in sessions {
        let t1 = tx.clone();
        let t2 = tx.clone();
        let a = s.MediaPropertiesChanged(&TypedEventHandler::new(move |_: Ref<Session>, _: Ref<_>| {
            let _ = t1.send(());
            Ok(())
        }));
        let b = s.PlaybackInfoChanged(&TypedEventHandler::new(move |_: Ref<Session>, _: Ref<_>| {
            let _ = t2.send(());
            Ok(())
        }));
        if let (Ok(a), Ok(b)) = (a, b) {
            tokens.push((s, a, b));
        }
    }
}

pub fn init() {
    std::thread::spawn(move || {
        let manager = match Manager::RequestAsync().and_then(|op| op.join()) {
            Ok(m) => m,
            Err(e) => return log::error!("media: GSMTC unavailable: {e}"),
        };
        let (tx, rx) = channel::<()>();
        let (stx, srx) = channel::<()>();
        {
            let stx2 = stx.clone();
            let tx_sessions = tx.clone();
            let _ = manager.SessionsChanged(&TypedEventHandler::new(move |_: Ref<Manager>, _: Ref<_>| {
                let _ = stx2.send(());
                let _ = tx_sessions.send(());
                Ok(())
            }));
            let tx2 = tx.clone();
            let _ = manager.CurrentSessionChanged(&TypedEventHandler::new(move |_: Ref<Manager>, _: Ref<_>| {
                let _ = tx2.send(());
                Ok(())
            }));
        }
        let mut tokens = Vec::new();
        watch_sessions(&manager, &tx, &mut tokens);
        let mut last_playing = None;
        let mut last = None;
        loop {
            let state = snapshot(&manager, &mut last_playing, hide_delay());
            if last.as_ref() != Some(&state) {
                state::publish("media", &state);
                last = Some(state);
            }
            // Wake on any change; also re-check every few seconds (hide delay, missed events).
            let _ = rx.recv_timeout(Duration::from_secs(5));
            while rx.try_recv().is_ok() {}
            if srx.try_recv().is_ok() {
                while srx.try_recv().is_ok() {}
                watch_sessions(&manager, &tx, &mut tokens);
            }
            std::thread::sleep(Duration::from_millis(60)); // coalesce bursts
        }
    });
}

fn with_session<T>(f: impl FnOnce(&Session) -> windows::core::Result<T>) -> Result<(), String> {
    let session = shared().lock().unwrap().session.clone().ok_or("no media session")?;
    f(&session).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn media_play_pause() -> Result<(), String> {
    with_session(|s| s.TryTogglePlayPauseAsync())
}

pub fn media_next() -> Result<(), String> {
    with_session(|s| s.TrySkipNextAsync())
}

pub fn media_previous() -> Result<(), String> {
    with_session(|s| s.TrySkipPreviousAsync())
}

pub fn media_art(key: String) -> Option<String> {
    shared().lock().unwrap().art.as_ref().filter(|(k, _)| *k == key).map(|(_, url)| url.clone())
}
