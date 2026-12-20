//! Weather for the Weather widget, from Open-Meteo (open-meteo.com: free, no account).
//! `[widgets.weather] place` is looked up with Open-Meteo's geocoding, then the forecast
//! is fetched for those coordinates every 30 minutes, and only while the widget is in
//! the sidebar. Nothing but the place name and its coordinates leaves the PC.
//!
//! Requests go through Windows' own curl.exe (System32, Windows 10 1803 and later):
//! WinRT's HttpClient failed the TLS handshake with Open-Meteo here (0x80072F8F, its
//! strict revocation check), and curl uses the same system TLS without that problem.
//!
//! Published as `weather`: { status, place, units, current, hours, days, updated }.

use crate::{config, hub as state};
use serde::Serialize;
use serde_json::Value;
use std::os::windows::process::CommandExt;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const NO_WINDOW: u32 = 0x0800_0000;

const REFRESH: Duration = Duration::from_secs(30 * 60);
const RETRY: Duration = Duration::from_secs(5 * 60);

#[derive(Serialize, Clone, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Current {
    pub temp: f64,
    pub feels: f64,
    pub code: i64,
    pub day: bool,
    pub wind: f64,
    pub humidity: f64,
}

#[derive(Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Hour {
    /// "HH:MM", local to the place.
    pub time: String,
    pub temp: f64,
    pub code: i64,
    pub day: bool,
    pub precip: f64,
}

#[derive(Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    /// "YYYY-MM-DD", local to the place.
    pub date: String,
    pub max: f64,
    pub min: f64,
    pub code: i64,
    pub precip: f64,
}

#[derive(Serialize, Clone, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WeatherState {
    /// "off" (widget not shown), "no-place", "loading", "ok", "not-found", "error".
    pub status: String,
    /// The place as Open-Meteo found it ("Utrecht, NL").
    pub place: String,
    /// "metric" or "imperial".
    pub units: String,
    pub current: Option<Current>,
    pub hours: Vec<Hour>,
    pub days: Vec<Day>,
    /// Unix ms of the last successful update.
    pub updated: i64,
    pub error: String,
}

fn get_json(url: &str) -> Result<Value, String> {
    let system = std::env::var_os("SystemRoot").map(std::path::PathBuf::from).unwrap_or_else(|| "C:\\Windows".into());
    let out = std::process::Command::new(system.join("System32").join("curl.exe"))
        // Silent but with errors, fail on HTTP errors, a generic client name, a time limit.
        .args(["-s", "-S", "--fail", "--max-time", "20", "-A", "Vijver", url])
        .creation_flags(NO_WINDOW)
        .output()
        .map_err(|e| format!("curl.exe: {e}"))?;
    if !out.status.success() {
        return Err(format!("request failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())
}

/// Percent-encode a query value (UTF-8; unreserved characters stay).
fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

struct Place {
    lat: f64,
    lon: f64,
    label: String,
}

/// The first match for a place name, or None when Open-Meteo knows no such place.
fn geocode(name: &str) -> Result<Option<Place>, String> {
    let url = format!("https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&language=en&format=json", encode(name));
    let json = get_json(&url)?;
    let Some(r) = json["results"].as_array().and_then(|a| a.first()) else { return Ok(None) };
    let (Some(lat), Some(lon)) = (r["latitude"].as_f64(), r["longitude"].as_f64()) else { return Ok(None) };
    let city = r["name"].as_str().unwrap_or(name);
    let label = match r["country_code"].as_str() {
        Some(cc) => format!("{city}, {cc}"),
        None => city.to_string(),
    };
    Ok(Some(Place { lat, lon, label }))
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}

fn forecast(place: &Place, imperial: bool) -> Result<(Current, Vec<Hour>, Vec<Day>), String> {
    let (temp_unit, wind_unit) = if imperial { ("fahrenheit", "mph") } else { ("celsius", "kmh") };
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.4}&longitude={:.4}\
         &current=temperature_2m,apparent_temperature,weather_code,is_day,wind_speed_10m,relative_humidity_2m\
         &hourly=temperature_2m,weather_code,precipitation_probability,is_day\
         &daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max\
         &timezone=auto&forecast_days=5&temperature_unit={temp_unit}&wind_speed_unit={wind_unit}",
        place.lat, place.lon
    );
    let j = get_json(&url)?;
    let c = &j["current"];
    let current = Current {
        temp: num(&c["temperature_2m"]),
        feels: num(&c["apparent_temperature"]),
        code: c["weather_code"].as_i64().unwrap_or(0),
        day: c["is_day"].as_i64().unwrap_or(1) == 1,
        wind: num(&c["wind_speed_10m"]),
        humidity: num(&c["relative_humidity_2m"]),
    };
    // Hours after the current one ("2026-11-22T21:15" is in the "2026-11-22T21" hour).
    let now_hour = c["time"].as_str().unwrap_or("").get(..13).unwrap_or("").to_string();
    let h = &j["hourly"];
    let times = h["time"].as_array().cloned().unwrap_or_default();
    let start = times.iter().position(|t| t.as_str().is_some_and(|t| t.starts_with(&now_hour))).map_or(0, |i| i + 1);
    let hours = (start..times.len().min(start + 8))
        .map(|i| Hour {
            time: times[i].as_str().unwrap_or("").get(11..16).unwrap_or("").to_string(),
            temp: num(&h["temperature_2m"][i]),
            code: h["weather_code"][i].as_i64().unwrap_or(0),
            day: h["is_day"][i].as_i64().unwrap_or(1) == 1,
            precip: num(&h["precipitation_probability"][i]),
        })
        .collect();
    let d = &j["daily"];
    let dates = d["time"].as_array().cloned().unwrap_or_default();
    let days = (0..dates.len())
        .map(|i| Day {
            date: dates[i].as_str().unwrap_or("").to_string(),
            max: num(&d["temperature_2m_max"][i]),
            min: num(&d["temperature_2m_min"][i]),
            code: d["weather_code"][i].as_i64().unwrap_or(0),
            precip: num(&d["precipitation_probability_max"][i]),
        })
        .collect();
    Ok((current, hours, days))
}

fn read_settings() -> (bool, String, &'static str) {
    config::with(|c| {
        let shown = c.sidebar.visible_names().contains("weather");
        let table = c.widgets.get("weather");
        let get = |key: &str| table.and_then(|t| t.get(key)).and_then(|v| v.as_str()).unwrap_or("").trim();
        let place = get("place").to_string();
        let units = if get("units") == "imperial" { "imperial" } else { "metric" };
        (shown, place, units)
    })
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub fn init() {
    std::thread::spawn(move || {
        let waiter = state::wake_on(&["config", "sidebar-devices"]);
        let mut state = WeatherState::default();
        let publish = |s: &WeatherState, last: &mut WeatherState| {
            if s != last {
                state::publish("weather", s);
                *last = s.clone();
            }
        };
        let mut published = WeatherState { status: "-".into(), ..Default::default() };
        // (place setting, coordinates) of the last lookup; when to fetch next.
        let mut found: Option<(String, Place)> = None;
        let mut next: Option<Instant> = None;
        let mut last_key = String::new();
        loop {
            let seen = waiter.seq();
            let (shown, place, units) = read_settings();
            let key = format!("{place}|{units}");
            if key != last_key {
                last_key = key;
                next = None; // settings changed: fetch now
            }
            state.units = units.into();
            if !shown {
                state.status = "off".into();
            } else if place.is_empty() {
                state = WeatherState { status: "no-place".into(), units: units.into(), ..Default::default() };
            } else if next.is_none_or(|t| Instant::now() >= t) {
                if state.current.is_none() || state.status != "ok" {
                    state.status = "loading".into();
                    publish(&state, &mut published);
                }
                let lookup = match &found {
                    Some((name, p)) if *name == place => Ok(Some(Place { lat: p.lat, lon: p.lon, label: p.label.clone() })),
                    _ => geocode(&place),
                };
                match lookup {
                    Ok(None) => {
                        state = WeatherState { status: "not-found".into(), place: place.clone(), units: units.into(), ..Default::default() };
                        next = Some(Instant::now() + REFRESH);
                    }
                    Ok(Some(p)) => match forecast(&p, units == "imperial") {
                        Ok((current, hours, days)) => {
                            state = WeatherState {
                                status: "ok".into(),
                                place: p.label.clone(),
                                units: units.into(),
                                current: Some(current),
                                hours,
                                days,
                                updated: now_ms(),
                                error: String::new(),
                            };
                            found = Some((place.clone(), p));
                            next = Some(Instant::now() + REFRESH);
                        }
                        Err(e) => {
                            log::warn!("weather: {e}");
                            state.status = if state.current.is_some() { "ok".into() } else { "error".into() };
                            state.error = e;
                            next = Some(Instant::now() + RETRY);
                        }
                    },
                    Err(e) => {
                        log::warn!("weather: {e}");
                        state.status = if state.current.is_some() { "ok".into() } else { "error".into() };
                        state.error = e;
                        next = Some(Instant::now() + RETRY);
                    }
                }
            } else if state.status == "off" {
                // Shown again with fresh enough data.
                state.status = if state.current.is_some() { "ok".into() } else { "loading".into() };
            }
            publish(&state, &mut published);
            // Block until config changes or the next scheduled forecast refresh (zero idle wakeups).
            let wake_at = (shown && !place.is_empty()).then_some(next).flatten();
            match wake_at {
                Some(at) => {
                    waiter.wait_until(seen, at);
                }
                None => {
                    waiter.wait(seen);
                }
            }
        }
    });
}
