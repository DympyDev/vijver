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

use crate::hub;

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
    match parse(url) {
        Ok(offer) => {
            log::info!("theme link: offering \"{}\"", offer.label);
            hub::publish("theme-offer", &Some(offer));
            crate::ipc::open_settings("appearance");
        }
        Err(e) => {
            log::warn!("theme link: {e}");
            crate::services::notifications::notice("Couldn't open the theme link", &e, None);
        }
    }
}

/// Your answer: install it (and use it, and set its wallpaper), or not. The offer goes
/// at once; the files are written on a thread of their own (not a task of the offer's
/// card, which Settings may rebuild meanwhile), and the theme grid and the install
/// history follow `themes-revision`.
pub fn answer(install: bool, use_it: bool, set_wallpaper: bool) {
    let Some(offer) = hub::get::<Option<Offer>>("theme-offer").flatten() else { return };
    dismiss();
    if !install {
        return;
    }
    std::thread::spawn(move || match crate::theme::install(&offer.file, &offer.bases) {
        Ok(id) => {
            record(&id, &offer.label);
            if use_it {
                if let Err(e) = crate::config::use_theme(&id) {
                    log::warn!("theme link: {e}");
                }
                // The theme is in place either way; a wallpaper that won't download says so.
                if let Some(w) = crate::theme::wallpaper(&id).filter(|_| set_wallpaper) {
                    if let Err(e) = crate::services::wallpaper::apply(&w) {
                        log::warn!("theme link: {e}");
                        crate::services::notifications::notice("Couldn't set the theme's wallpaper", &e, None);
                    }
                }
            }
            changed();
        }
        Err(e) => {
            log::warn!("theme link: {e}");
            crate::services::notifications::notice("Couldn't install the theme", &e, None);
        }
    });
}

/// Take a pending offer away without installing it (Not now, or Settings closing).
pub fn dismiss() {
    if hub::get::<Option<Offer>>("theme-offer").flatten().is_some() {
        hub::publish("theme-offer", &None::<Offer>);
    }
}

// ---------- the install history ----------

/// A theme installed from a link, as `theme-installs.json` in the config folder keeps it.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Installed {
    pub id: String,
    pub label: String,
    /// When, in Unix seconds.
    pub at: u64,
}

/// The most installs the history keeps.
const HISTORY: usize = 50;

fn history_path() -> std::path::PathBuf {
    crate::paths::config_dir().join("theme-installs.json")
}

fn read_history() -> Vec<Installed> {
    std::fs::read_to_string(history_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn write_history(all: &[Installed]) {
    if let Ok(text) = serde_json::to_string_pretty(all) {
        if let Err(e) = std::fs::write(history_path(), text + "
") {
            log::warn!("theme link: history: {e}");
        }
    }
}

/// Note an install (again, if it was installed before: it moves to the top).
fn record(id: &str, label: &str) {
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut all = read_history();
    all.retain(|i| i.id != id);
    all.insert(0, Installed { id: id.to_string(), label: label.to_string(), at });
    all.truncate(HISTORY);
    write_history(&all);
}

/// Themes installed from links that are still there, newest first.
pub fn history() -> Vec<Installed> {
    let available = crate::theme::available();
    read_history().into_iter().filter(|i| available.iter().any(|(id, _)| *id == i.id)).collect()
}

/// Remove an installed theme: from the themes folder (falling back to the theme it
/// extended if it's in use) and from the history. Blocks.
pub fn remove(id: &str) -> Result<(), String> {
    crate::theme::delete(id)?;
    let mut all = read_history();
    all.retain(|i| i.id != id);
    write_history(&all);
    changed();
    Ok(())
}

/// The themes folder changed: the grid and the history read it again.
pub(crate) fn changed() {
    let next = hub::get::<u64>("themes-revision").unwrap_or(0) + 1;
    hub::publish("themes-revision", &next);
}

/// "Today", "Yesterday", "3 days ago": when an install was, roughly.
pub fn when(at: u64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(at);
    match now.saturating_sub(at) / 86_400 {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        n if n < 60 => format!("{n} days ago"),
        n => format!("{} months ago", n / 30),
    }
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

/// Remove only the two executable references we registered. A newer portable
/// copy may already own the protocol. Never delete the whole key or subkeys.
pub fn unregister_links() {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RegDeleteKeyValueW, RegGetValueW, RRF_RT_REG_SZ};
    use windows::core::HSTRING;
    let Ok(exe) = std::env::current_exe() else { return };
    let exe = exe.display();
    for (key, expected) in [
        (r"Software\Classes\vijver\shell\open\command", format!("\"{exe}\" \"%1\"")),
        (r"Software\Classes\vijver\DefaultIcon", format!("\"{exe}\",0")),
    ] {
        let key = HSTRING::from(key);
        let mut buf = vec![0u16; expected.encode_utf16().count() + 1];
        let mut bytes = (buf.len() * 2) as u32;
        // SAFETY: the UTF-16 buffer holds exactly the expected value plus NUL.
        unsafe {
            if RegGetValueW(HKEY_CURRENT_USER, &key, None, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut bytes)).is_ok()
                && String::from_utf16_lossy(&buf[..buf.len() - 1]).eq_ignore_ascii_case(&expected)
            {
                let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &key, None);
            }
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
