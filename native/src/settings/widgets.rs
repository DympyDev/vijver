//! The widget registry (the Svelte port's `src/lib/cards/widgets.ts`): each built-in
//! widget's title, description and declared settings with their defaults, plus the
//! third-party widgets' from their manifests. Values live in config.toml under
//! `[widgets.<name>]`; a value of the wrong type falls back to the default.

use serde_json::Value;

use crate::config::Config;

#[derive(Clone, PartialEq, Debug)]
pub enum Kind {
    Toggle(bool),
    Choice { default: String, options: Vec<(String, String)> },
    Number { default: f64, min: f64, max: f64, step: f64, unit: Option<String>, zero: Option<String> },
    Text { default: String, placeholder: String },
    /// Pinned apps (Start-menu ids).
    Apps { max: usize },
    /// A control of its own that isn't a config.toml value (Claude Code's hooks).
    ClaudeHooks,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Setting {
    pub key: String,
    pub label: String,
    pub note: Option<String>,
    pub kind: Kind,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Info {
    pub name: String,
    pub title: String,
    pub description: String,
    pub settings: Vec<Setting>,
    pub third_party: bool,
}

fn s(key: &str, label: &str, note: Option<&str>, kind: Kind) -> Setting {
    Setting { key: key.into(), label: label.into(), note: note.map(str::to_string), kind }
}
fn toggle(key: &str, label: &str, note: Option<&str>, default: bool) -> Setting {
    s(key, label, note, Kind::Toggle(default))
}
fn number(key: &str, label: &str, note: Option<&str>, default: f64, min: f64, max: f64, step: f64, unit: Option<&str>) -> Setting {
    s(key, label, note, Kind::Number { default, min, max, step, unit: unit.map(str::to_string), zero: None })
}
fn choice(key: &str, label: &str, default: &str, options: &[(&str, &str)]) -> Setting {
    s(key, label, None, Kind::Choice { default: default.into(), options: options.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect() })
}
fn widget(name: &str, title: &str, description: &str, settings: Vec<Setting>) -> Info {
    Info { name: name.into(), title: title.into(), description: description.into(), settings, third_party: false }
}

/// The built-in widgets, in the order the Tauri app lists them.
pub fn builtin() -> Vec<Info> {
    vec![
        widget(
            "clock",
            "Clock",
            "Time, day and battery. Click the time for the calendar, the battery for power.",
            vec![
                choice("hours", "Hours", "system", &[("system", "As Windows"), ("24", "24-hour"), ("12", "12-hour")]),
                toggle("battery", "Show battery", Some("On devices with a battery."), true),
            ],
        ),
        widget(
            "workspaces",
            "Workspaces",
            "LeopardWM's workspaces and their windows. Drag a window to move it.",
            vec![
                toggle("spare_row", "Empty workspace row", Some("A row to start a new workspace from."), true),
                number("min_rows", "Minimum rows", None, 3.0, 1.0, 6.0, 1.0, None),
            ],
        ),
        widget(
            "media",
            "Media",
            "What's playing, with previous, play/pause and next.",
            vec![Setting {
                key: "hide_after".into(),
                label: "Hide after stopping".into(),
                note: Some("Minutes the card stays once playback stops.".into()),
                kind: Kind::Number { default: 10.0, min: 0.0, max: 60.0, step: 1.0, unit: Some("min".into()), zero: Some("Never".into()) },
            }],
        ),
        widget(
            "notifications",
            "Notifications",
            "How many notifications there are; click for the notification center.",
            vec![toggle("app_icons", "Recent app icons", None, true)],
        ),
        widget(
            "installs",
            "Installs",
            "Apps installing or updating through winget. Hidden while nothing installs.",
            vec![number("keep_finished", "Keep finished installs", Some("Seconds a finished install stays on the card."), 30.0, 5.0, 300.0, 5.0, Some("s"))],
        ),
        widget(
            "shortcuts",
            "Shortcuts",
            "Pinned apps for one-click starts. Collapsed, they stack in one column.",
            vec![
                s("apps", "Pinned apps", None, Kind::Apps { max: 16 }),
                number("rows", "Rows", None, 2.0, 1.0, 4.0, 1.0, None),
                number("columns", "Columns", Some("Icons get smaller with four."), 3.0, 2.0, 4.0, 1.0, None),
            ],
        ),
        widget(
            "stopwatch",
            "Stopwatch",
            "Time what you work on (every stretch goes to stopwatch-log.csv in the config folder), or count down.",
            vec![
                choice("mode", "Mode", "stopwatch", &[("stopwatch", "Stopwatch"), ("timer", "Timer")]),
                toggle("seconds", "Show seconds", Some("Stopwatch."), true),
                toggle("today", "Today's total", Some("Stopwatch; click it for the work log."), true),
                number("minutes", "Timer length", None, 25.0, 1.0, 120.0, 1.0, Some("min")),
            ],
        ),
        widget(
            "system",
            "System monitor",
            "CPU, memory, GPU and network load with small graphs. Sampled only while the widget is shown.",
            vec![
                number("interval", "Update every", None, 2.0, 1.0, 10.0, 1.0, Some("s")),
                toggle("gpu", "GPU", Some("3D engine load, as in Task Manager."), true),
                toggle("network", "Network", Some("Download and upload on your network adapters."), true),
                toggle("graphs", "Graphs", None, true),
                choice("click", "A click", "taskmgr", &[("taskmgr", "Opens Task Manager"), ("nothing", "Does nothing")]),
            ],
        ),
        widget(
            "profiles",
            "Profiles",
            "Switch sidebar profiles: each has its own widgets and their order. Make profiles in Settings → Sidebar.",
            vec![choice("layout", "Layout", "strip", &[("strip", "Strip"), ("list", "List")])],
        ),
        widget(
            "toggles",
            "Quick toggles",
            "Switches for Windows settings, as in its quick settings. Click to turn one on or off; a right click opens its panel or Windows Settings page.",
            vec![
                toggle("wifi", "Wi-Fi", None, true),
                toggle("bluetooth", "Bluetooth", None, true),
                toggle("mobile", "Mobile data", Some("On PCs with a cellular modem."), true),
                toggle("airplane", "Airplane mode", None, true),
                toggle("hotspot", "Mobile hotspot", Some("Shares the internet connection over Wi-Fi."), false),
                toggle("dnd", "Do not disturb", Some("Windows' own: also quiets Vijver's toasts."), true),
                toggle("night_light", "Night light", None, true),
                toggle("dark_mode", "Dark mode", Some("Windows' app and system modes."), true),
                toggle("keep_awake", "Keep awake", Some("No sleep and no screen off while on, until Vijver quits."), true),
                toggle("mute", "Mute sound", None, false),
                toggle("mic_mute", "Mute microphone", None, false),
            ],
        ),
        widget(
            "weather",
            "Weather",
            "Conditions and forecast from Open-Meteo (free, no account). Only the place name and its coordinates are sent; it updates every 30 minutes while shown.",
            vec![
                s("place", "Place", Some("A town or city, e.g. Utrecht."), Kind::Text { default: String::new(), placeholder: "Town or city".into() }),
                choice("units", "Units", "metric", &[("metric", "°C, km/h"), ("imperial", "°F, mph")]),
                choice("forecast", "Forecast", "hours", &[("hours", "Hours"), ("days", "Days"), ("none", "None")]),
            ],
        ),
        widget(
            "docker",
            "Docker",
            "Your containers through the docker CLI, with start and stop on hover. Checked only while shown.",
            vec![
                toggle("all", "Stopped containers", Some("Also list containers that aren't running."), true),
                number("rows", "Rows", None, 6.0, 1.0, 12.0, 1.0, None),
                number("interval", "Check every", None, 5.0, 2.0, 60.0, 1.0, Some("s")),
            ],
        ),
        widget(
            "claude",
            "Claude Code",
            "Recent Claude Code sessions and what they're doing, read from Claude Code's own session files on this PC. Nothing is sent anywhere.",
            vec![
                number("recent", "Sessions from the last", None, 3.0, 1.0, 48.0, 1.0, Some("h")),
                number("max", "At most", None, 4.0, 1.0, 10.0, 1.0, Some("sessions")),
                toggle("idle", "Idle sessions", Some("Quiet for 15 minutes without finishing."), true),
                s("hooks", "Exact states", None, Kind::ClaudeHooks),
            ],
        ),
    ]
}

/// A third-party widget's declared settings, keeping only well-formed toggle, choice,
/// number and text settings (the manifest is someone else's JSON), as `sanitize` does.
fn sanitize(raw: &[Value]) -> Vec<Setting> {
    let mut out: Vec<Setting> = Vec::new();
    for r in raw {
        let (Some(key), Some(label)) = (r.get("key").and_then(Value::as_str), r.get("label").and_then(Value::as_str)) else { continue };
        let plain = !key.is_empty() && key.len() <= 40 && key.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-');
        if !plain || out.iter().any(|s| s.key == key) {
            continue;
        }
        let note = r.get("note").and_then(Value::as_str).map(|n| n.chars().take(200).collect());
        let num = |k: &str| r.get(k).and_then(Value::as_f64).filter(|n| n.is_finite());
        let kind = match r.get("kind").and_then(Value::as_str) {
            Some("toggle") => r.get("default").and_then(Value::as_bool).map(Kind::Toggle),
            Some("text") => r.get("default").and_then(Value::as_str).map(|d| Kind::Text {
                default: d.into(),
                placeholder: r.get("placeholder").and_then(Value::as_str).unwrap_or("").into(),
            }),
            Some("number") => match (num("default"), num("min"), num("max"), num("step")) {
                (Some(default), Some(min), Some(max), Some(step)) => Some(Kind::Number {
                    default,
                    min,
                    max,
                    step,
                    unit: r.get("unit").and_then(Value::as_str).map(|u| u.chars().take(12).collect()),
                    zero: None,
                }),
                _ => None,
            },
            Some("choice") => {
                let options: Option<Vec<(String, String)>> = r.get("options").and_then(Value::as_array).map(|o| {
                    o.iter().take(6).filter_map(|o| Some((o.get("value")?.as_str()?.to_string(), o.get("label")?.as_str()?.to_string()))).collect()
                });
                match (r.get("default").and_then(Value::as_str), options) {
                    (Some(d), Some(options)) if !options.is_empty() => Some(Kind::Choice { default: d.into(), options }),
                    _ => None,
                }
            }
            _ => None,
        };
        if let Some(kind) = kind {
            out.push(Setting { key: key.into(), label: label.chars().take(60).collect(), note, kind });
        }
    }
    out
}

/// A third-party (native, TSX) widget by folder name, from its manifest.
fn third_party(name: &str) -> Option<Info> {
    // The manifest only: no need to compile the widget for its settings.
    let manifest = crate::widgets::manifest_of(name)?;
    let m = &manifest;
    Some(Info {
        name: name.into(),
        title: m.get("name").and_then(Value::as_str).unwrap_or(name).into(),
        description: m.get("description").and_then(Value::as_str).unwrap_or("").into(),
        settings: m.get("settings").and_then(Value::as_array).map(|a| sanitize(a)).unwrap_or_default(),
        third_party: true,
    })
}

/// Every widget there is: the built-in ones, then the third-party ones in the widget
/// folders (and the names config.toml lists that turn out to be widgets).
pub fn all(config: &Config) -> Vec<Info> {
    let mut out = builtin();
    let mut names: Vec<String> = crate::widgets::installed();
    names.extend(config.sidebar.cards.iter().chain(&config.sidebar.bottom).cloned());
    for name in names {
        if out.iter().any(|w| w.name == name) {
            continue;
        }
        if let Some(info) = third_party(&name) {
            out.push(info);
        }
    }
    out
}

/// A setting's value: config.toml's when it has the right type, else the default.
pub fn value(config: &Config, widget: &str, setting: &Setting) -> toml::Value {
    let saved = config.widgets.get(widget).and_then(|t| t.get(&setting.key));
    match (&setting.kind, saved) {
        (Kind::Toggle(_), Some(v @ toml::Value::Boolean(_))) => v.clone(),
        (Kind::Toggle(d), _) => toml::Value::Boolean(*d),
        (Kind::Number { .. }, Some(v @ (toml::Value::Integer(_) | toml::Value::Float(_)))) => v.clone(),
        (Kind::Number { default, .. }, _) => toml::Value::Float(*default),
        (Kind::Choice { .. } | Kind::Text { .. }, Some(v @ toml::Value::String(_))) => v.clone(),
        (Kind::Choice { default, .. }, _) | (Kind::Text { default, .. }, _) => toml::Value::String(default.clone()),
        (Kind::Apps { .. }, Some(v @ toml::Value::Array(_))) => v.clone(),
        (Kind::Apps { .. }, _) => toml::Value::Array(Vec::new()),
        (Kind::ClaudeHooks, _) => toml::Value::Boolean(false),
    }
}

pub fn number_of(v: &toml::Value) -> f64 {
    v.as_float().or_else(|| v.as_integer().map(|i| i as f64)).unwrap_or(0.0)
}

/// Write `[widgets.<widget>] <key> = value`, keeping config.toml's comments.
pub fn set(widget: &str, key: &str, value: toml_edit::Item) {
    let path = format!("widgets.{widget}.{key}");
    std::thread::spawn(move || {
        if let Err(e) = crate::config::set_value(&crate::hub::AppHandle, &path, value) {
            log::warn!("settings: {path}: {e}");
        }
    });
}

/// A whole-number value as an integer item (rows, columns), else a float.
pub fn number_item(v: f64) -> toml_edit::Item {
    if v.fract() == 0.0 { toml_edit::value(v as i64) } else { toml_edit::value(v) }
}

pub fn strings_item(list: &[String]) -> toml_edit::Item {
    let mut a = toml_edit::Array::new();
    for s in list {
        a.push(s.as_str());
    }
    toml_edit::value(a)
}
