//! Theme links: `vijver://theme?data=<base64url JSON>`, from the online theme editor
//! ("Open in Vijver") or anyone's page. Windows starts `vijver.exe "<link>"`, which
//! hands it to the running Vijver (NSH's single instance) or starts with it.
//!
//! The link's theme is checked (its size, a `tokens` object of plain values, safe ids
//! for the themes it comes with) and offered, published as `theme-offer`: Settings →
//! Appearance shows it with a preview and asks before anything is written. Installing
//! saves it as a new theme of yours, never over one you have.
//!
//! The payload: `{ "theme": <theme file>, "bases": { "<id>": <theme file>, … } }`, the
//! bases being example themes it extends (Hazel extends Daylight) that aren't bundled.

use serde_json::Value;

use crate::hub::{self, AppHandle};

/// The most a link may carry, decoded: a theme is a few kilobytes.
const MAX_BYTES: usize = 256 * 1024;
const MAX_TOKENS: usize = 400;
const MAX_BASES: usize = 4;

/// A theme a link offers, waiting for your answer.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub label: String,
    pub description: String,
    pub file: Value,
    /// Themes it extends that it brought along and that you don't have: (id, file).
    pub bases: Vec<(String, Value)>,
    /// The wallpaper it suggests (its own or a base's): a gradient or an https link.
    pub wallpaper: Option<String>,
}

/// The link's payload, checked.
pub fn parse(url: &str) -> Result<Offer, String> {
    use base64::Engine;
    let lower = url.to_ascii_lowercase();
    if !lower.starts_with("vijver://theme") {
        return Err("Vijver doesn't know this link".into());
    }
    let data = url.split(['?', '&']).find_map(|p| p.strip_prefix("data=")).ok_or("The link holds no theme")?;
    let data = data.trim_end_matches('/');
    if data.len() > MAX_BYTES * 4 / 3 + 4 {
        return Err("The theme in the link is too large".into());
    }
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(data.trim_end_matches('='))
        .map_err(|_| "The link is damaged (it isn't base64url)")?;
    if bytes.len() > MAX_BYTES {
        return Err("The theme in the link is too large".into());
    }
    let payload: Value = serde_json::from_slice(&bytes).map_err(|_| "The link is damaged (it isn't JSON)")?;
    let file = check_theme(payload.get("theme").ok_or("The link holds no theme")?)?;
    let mut bases = Vec::new();
    if let Some(Value::Object(map)) = payload.get("bases") {
        for (id, v) in map.iter().take(MAX_BASES) {
            let plain = !id.is_empty() && id.len() <= 40 && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
            if !plain {
                return Err(format!("The link names a theme \"{id}\" Vijver can't save"));
            }
            bases.push((id.clone(), check_theme(v)?));
        }
    }
    let label = file.get("label").and_then(Value::as_str).unwrap_or("Theme").to_string();
    let description = file.get("description").and_then(Value::as_str).unwrap_or("").to_string();
    let wallpaper = crate::theme::offered_wallpaper(&file, &bases);
    Ok(Offer { label, description, file, bases, wallpaper })
}

/// A theme file as Vijver will save it: the known fields, short strings, and tokens of
/// plain values only.
fn check_theme(v: &Value) -> Result<Value, String> {
    let obj = v.as_object().ok_or("The link's theme isn't a theme file")?;
    let tokens = obj.get("tokens").and_then(Value::as_object).ok_or("The link's theme has no tokens")?;
    if tokens.len() > MAX_TOKENS {
        return Err("The link's theme has too many tokens".into());
    }
    let short = |k: &str, max: usize| obj.get(k).and_then(Value::as_str).map(|s| s.chars().take(max).collect::<String>());
    let mut out = serde_json::Map::new();
    out.insert("format".into(), 2.into());
    out.insert("label".into(), short("label", 60).filter(|l| !l.trim().is_empty()).unwrap_or_else(|| "Theme".into()).into());
    if let Some(d) = short("description", 200) {
        out.insert("description".into(), d.into());
    }
    if let Some(s) = short("style", 10).filter(|s| s == "glass" || s == "solid") {
        out.insert("style".into(), s.into());
    }
    if let Some(e) = short("extends", 40) {
        out.insert("extends".into(), e.into());
    }
    // A suggested wallpaper: a gradient, or an https link to an image (downloaded only
    // when you set it). Never a path on this PC: the link doesn't know what's here.
    if let Some(w) = short("wallpaper", 2000).filter(|w| w.starts_with("linear-gradient(") || crate::services::wallpaper::is_url(w)) {
        out.insert("wallpaper".into(), w.into());
    }
    let mut clean = serde_json::Map::new();
    for (k, value) in tokens {
        let key_ok = !k.is_empty() && k.len() <= 60 && k.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        let value_ok = match value {
            Value::String(s) => s.len() <= 400,
            Value::Number(_) => true,
            _ => false,
        };
        if key_ok && value_ok {
            clean.insert(k.clone(), value.clone());
        }
    }
    out.insert("tokens".into(), Value::Object(clean));
    Ok(Value::Object(out))
}

/// A theme link arrived: offer its theme in Settings, or say what's wrong with it.
pub fn open(url: &str) {
    let app = AppHandle;
    match parse(url) {
        Ok(offer) => {
            log::info!("theme link: offering \"{}\"", offer.label);
            hub::publish(&app, "theme-offer", &Some(offer));
            crate::ipc::open_settings("appearance");
        }
        Err(e) => {
            log::warn!("theme link: {e}");
            crate::services::notifications::notice(&app, "Couldn't open the theme link", &e, None);
        }
    }
}

/// Your answer: install it (and use it, and set its wallpaper), or not.
pub fn answer(install: bool, use_it: bool, set_wallpaper: bool) {
    let app = AppHandle;
    let Some(offer) = hub::get::<Option<Offer>>("theme-offer").flatten() else { return };
    if !install {
        hub::publish(&app, "theme-offer", &None::<Offer>);
        return;
    }
    // Called from Settings (the UI thread): the files on a worker, then back here. The
    // offer stays until they're written: the task belongs to the offer's card, and
    // taking the card away first would cancel it.
    nsh_core::prelude::spawn(async move {
        let saved = crate::ui::off_thread(async move {
            let id = crate::theme::install(&offer.file, &offer.bases)?;
            if use_it {
                crate::config::use_theme(&app, &id)?;
                // The theme is in place either way; a wallpaper that won't download says so.
                if let Some(w) = crate::theme::wallpaper(&id).filter(|_| set_wallpaper) {
                    if let Err(e) = crate::services::wallpaper::apply(&app, &w) {
                        log::warn!("theme link: {e}");
                        crate::services::notifications::notice(&app, "Couldn't set the theme's wallpaper", &e, None);
                    }
                }
            }
            Ok::<_, String>(id)
        })
        .await;
        hub::publish(&app, "theme-offer", &None::<Offer>);
        match saved {
            // The page's grid is drawn when it's built: build it again for the new tile.
            Ok(Ok(_)) => crate::settings::reload_page(),
            Ok(Err(e)) => {
                log::warn!("theme link: {e}");
                crate::services::notifications::notice(&app, "Couldn't install the theme", &e, None);
            }
            Err(e) => log::warn!("theme link: {e}"),
        }
    });
}

/// Register `vijver:` links for this user (HKCU), pointing at this exe, so a theme link
/// opens Vijver. Done at every start, as the exe may have moved; a debug build leaves
/// it alone unless VIJVER_REGISTER_LINKS is set (it would take the links from the copy
/// you use).
pub fn register_links() {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
    use windows::core::HSTRING;
    if cfg!(debug_assertions) && std::env::var_os("VIJVER_REGISTER_LINKS").is_none() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let exe = exe.display().to_string();
    let values = [
        (r"Software\Classes\vijver", "", "URL:Vijver theme link".to_string()),
        (r"Software\Classes\vijver", "URL Protocol", String::new()),
        (r"Software\Classes\vijver\DefaultIcon", "", format!("\"{exe}\",0")),
        (r"Software\Classes\vijver\shell\open\command", "", format!("\"{exe}\" \"%1\"")),
    ];
    for (key, name, value) in values {
        let data = HSTRING::from(value);
        // SAFETY: `data` outlives the call; the size includes its terminating NUL.
        let bytes = unsafe { std::slice::from_raw_parts(data.as_ptr() as *const u8, (data.len() + 1) * 2) };
        let name = HSTRING::from(name);
        let r = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &name, REG_SZ.0, Some(bytes.as_ptr().cast()), bytes.len() as u32) };
        if r.is_err() {
            log::warn!("theme links: can't register ({r:?})");
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;

    fn link(payload: &Value) -> String {
        format!("vijver://theme?data={}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(payload.to_string()))
    }

    #[test]
    fn reads_a_theme_link() {
        let payload = serde_json::json!({
            "theme": { "format": 2, "label": "Ocean", "style": "glass", "extends": "hazel", "tokens": { "accent": "#00AAFF", "card-radius": 12, "bad key": "x", "nested": { "no": 1 } } },
            "bases": { "hazel": { "label": "Hazel", "extends": "daylight", "tokens": {} }, "daylight": { "label": "Daylight", "tokens": { "text": "#FFFFFF" } } }
        });
        let offer = parse(&link(&payload)).unwrap();
        assert_eq!(offer.label, "Ocean");
        assert_eq!(offer.file["tokens"], serde_json::json!({ "accent": "#00AAFF", "card-radius": 12 }));
        assert_eq!(offer.bases.len(), 2);
        // Chrome adds a slash after the host sometimes.
        assert!(parse(&link(&payload).replace("theme?", "theme/?")).is_ok());
    }

    #[test]
    fn refuses_what_isnt_a_theme() {
        assert!(parse("vijver://settings").is_err());
        assert!(parse("vijver://theme?data=!!!").is_err());
        assert!(parse(&link(&serde_json::json!({ "theme": { "label": "No tokens" } }))).is_err());
        assert!(parse(&link(&serde_json::json!({ "theme": { "tokens": {} }, "bases": { "../evil": { "tokens": {} } } }))).is_err());
    }
}
