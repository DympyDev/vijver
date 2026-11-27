//! Third-party widgets, natively: a folder with `widget.json` and one TSX module.
//!
//! - **Compiled by Vijver**: `nsh_bundler::compile_module` turns `index.tsx` into the
//!   module NSH runs (TypeScript removed, JSX compiled), in-process: no Node, no
//!   build step for widget authors, and imports are checked against the UI sets
//!   Vijver serves (`nsh`, `nsh/base`, `vijver/ui`).
//! - **Sandboxed**: each widget runs in an NSH `AppView` of its own: its own QuickJS VM
//!   with NSH's limits (heap, time per call, nodes), release hardening (no `eval`),
//!   and only the capabilities its manifest declares (`network.hosts`, `openUrl`, …),
//!   enforced natively. Its `Storage` is its own (per-widget app id and data folder).
//! - **Themed**: Vijver's semantic tokens are the widget's theme (`token("card-text")`),
//!   updated live when the theme changes; `vijver/ui` gives it the sidebar's controls.
//! - **Placed**: the AppView is a child window of the sidebar, laid over the card's
//!   slot and moved when the slot moves. NSH draws child views opaque, so the card
//!   is drawn by the widget on an opaque mix of the card colour (see docs).

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use nsh_core::element::description::SetDescription;
use nsh_core::prelude::*;
use nsh_platform_windows::{AppOptions, AppView, Bundle, Limits};
use serde_json::{Value, json};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
use windows::Win32::UI::WindowsAndMessaging::MoveWindow;

use crate::theme::Theme;
use crate::ui::*;

/// A widget found on disk, compiled.
#[derive(Clone)]
pub struct Widget {
    pub name: String,
    pub dir: PathBuf,
    pub manifest: Value,
    pub code: Result<String, String>,
    /// Only an HTML form (the Tauri app's): the native app runs TSX widgets only, so
    /// its card says it needs a native version.
    pub html_only: bool,
}

/// Where widgets are, in order: the user's installed widgets (the folder the Tauri app
/// installs into too), the earlier native-only folder, then the repo's examples
/// (development).
fn search_dirs() -> Vec<PathBuf> {
    vec![
        crate::paths::widgets_dir(),
        crate::paths::config_dir().join("widgets-native"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../examples/native-widgets"),
    ]
}

/// The UI sets widgets may import: NSH's and `vijver/ui`.
pub fn ui_sets() -> Vec<Registry> {
    vec![nsh_base::registry(), crate::registry()]
}

/// The TSX module a widget folder runs natively, if it has one: `native.entry`, an
/// `entry` that is TSX, or an `index.tsx` beside an HTML entry. A folder can so serve
/// both apps: the Tauri app keeps its `index.html`.
fn native_entry(dir: &std::path::Path, manifest: &Value) -> Option<String> {
    let entry = manifest.pointer("/native/entry").and_then(Value::as_str).map(str::to_string).or_else(|| {
        manifest
            .get("entry")
            .and_then(Value::as_str)
            .filter(|e| e.ends_with(".tsx") || e.ends_with(".jsx"))
            .map(str::to_string)
    });
    let entry = entry.unwrap_or_else(|| "index.tsx".into());
    dir.join(&entry).is_file().then_some(entry)
}

/// The NSH capabilities a widget gets: `native.capabilities` or `capabilities` when it
/// declares them; otherwise its Tauri-style `permissions`, as far as they need no
/// consent (`open`). `fetch`, `exec` and a backend need the consent step, which the
/// native app doesn't have yet, so they aren't granted.
fn declared_capabilities(name: &str, manifest: &Value) -> Value {
    if let Some(caps) = manifest.pointer("/native/capabilities").or_else(|| manifest.get("capabilities")) {
        return caps.clone();
    }
    let mut caps = serde_json::Map::new();
    let permissions = manifest.get("permissions");
    if permissions.and_then(|p| p.get("open")).and_then(Value::as_bool) == Some(true) {
        caps.insert("openUrl".into(), json!({ "schemes": ["https", "http"] }));
    }
    let asks = |key: &str| permissions.and_then(|p| p.get(key)).and_then(Value::as_array).is_some_and(|a| !a.is_empty());
    if asks("fetch") || asks("exec") || manifest.get("backend").is_some() {
        log::warn!("widget {name}: fetch, exec and backends need consent, which the native app doesn't ask for yet: not granted");
    }
    Value::Object(caps)
}

pub fn find(name: &str) -> Option<Widget> {
    let mut html_only = None;
    for dir in search_dirs().into_iter().map(|d| d.join(name)) {
        let Some(manifest) = std::fs::read_to_string(dir.join("widget.json")).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()) else { continue };
        let Some(entry) = native_entry(&dir, &manifest) else {
            // An HTML widget: a native form further on (an example) still wins.
            html_only.get_or_insert((dir, manifest));
            continue;
        };
        let code = std::fs::read_to_string(dir.join(&entry)).map_err(|e| e.to_string()).and_then(|src| {
            let src = with_frame(&src)?;
            let sets: Vec<SetDescription> = ui_sets().iter().map(SetDescription::from).collect();
            let started = std::time::Instant::now();
            let out = nsh_bundler::compile_module(&entry, &src, &sets);
            log::info!("widget {name}: compiled {} in {:?}", dir.join(&entry).display(), started.elapsed());
            out
        });
        return Some(Widget { name: name.to_string(), dir, manifest, code, html_only: false });
    }
    let (dir, manifest) = html_only?;
    Some(Widget { name: name.to_string(), dir, manifest, code: Err("an HTML widget: no native (TSX) version".into()), html_only: true })
}

/// A widget module exports its component (`export default function Counter()`);
/// Vijver mounts it, in a frame it owns: the card's colour behind it (NSH clears
/// child views to white or black), the full size of the card. Later the same frame
/// can show errors, a loading state or the collapsed form.
fn with_frame(src: &str) -> Result<String, String> {
    const MARK: &str = "export default function ";
    let name: String = src
        .find(MARK)
        .map(|at| src[at + MARK.len()..].chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$').collect())
        .filter(|n: &String| !n.is_empty())
        .ok_or("a widget exports its component: `export default function MyWidget() { … }`")?;
    Ok(format!(
        "{src}\n\n// Added by Vijver: the widget's frame.\n\
         import {{ mount as __mount, View as __View, token as __token }} from \"nsh\";\n\
         __mount(() => <__View style={{{{ flex: 1, backgroundColor: __token(\"card-fill\") }}}}><{name} /></__View>);\n"
    ))
}

/// The widget's theme: Vijver's semantic tokens as NSH theme overrides, plus the
/// shadcn names NSH's own components use, mapped onto them.
pub fn theme_json(t: &Theme) -> String {
    let hex = |c: Rgba| {
        let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}{:02x}", b(c.r), b(c.g), b(c.b), b(c.a))
    };
    // Child views are opaque: the card colour over a dark base stands in for glass.
    let base = Rgba { r: 0.07, g: 0.07, b: 0.08, a: 1.0 };
    let over = |c: Rgba| Rgba { r: base.r + (c.r - base.r) * c.a, g: base.g + (c.g - base.g) * c.a, b: base.b + (c.b - base.b) * c.a, a: 1.0 };
    let card = over(t.card_fill);
    let vars = json!({
        "background": hex(card),
        "foreground": hex(t.card_text),
        "card": hex(card),
        "card-foreground": hex(t.card_text),
        "primary": hex(t.accent),
        "primary-foreground": hex(t.on_accent),
        "muted-foreground": hex(fade(t.card_text, 0.6)),
        "border": hex(t.card_outline),
        "radius": format!("{}px", t.card_radius),
        "font-sans": t.font,
        "font": t.font,
        "font-display": t.font_display,
        "font-clock": t.font_clock,
        "text": hex(t.text),
        "accent": hex(t.accent),
        "on-accent": hex(t.on_accent),
        "card-fill": hex(card),
        "card-text": hex(t.card_text),
        "card-outline": hex(t.card_outline),
        "card-control": hex(t.card_control),
        "card-control-hover": hex(t.card_control_hover),
        "card-control-selected": hex(t.card_control_selected),
        "card-radius": t.card_radius,
        "control-roundness": t.control_roundness,
        "status-good": hex(t.status_good),
        "status-warning": hex(t.status_warning),
        "status-caution": hex(t.status_caution),
        "status-danger": hex(t.status_danger),
        "status-special": hex(t.status_special),
    });
    json!({ "cssVars": { "theme": vars } }).to_string()
}

// ---------- the AppViews (main thread) ----------

thread_local! {
    /// Live widget views by instance (`name@sidebar hwnd`), on the UI thread.
    static VIEWS: RefCell<HashMap<String, Rc<AppView>>> = RefCell::new(HashMap::new());
}

struct Start {
    key: String,
    parent: isize,
    name: String,
    code: String,
    capabilities: Option<String>,
    settings: Value,
    theme: String,
}

fn start(s: Start) -> Result<(), String> {
    let parent = HWND(s.parent as *mut _);
    let data_dir = crate::paths::config_dir().join("widget-data").join(&s.name);
    let view = AppView::new(
        Some(parent),
        AppOptions {
            app_id: format!("dev.vijver.widget.{}", s.name),
            data_dir: Some(data_dir),
            // NSH's defaults for an embedded app: 256 MB heap, 2 s per call, 200k nodes.
            limits: Limits::default(),
            // The widget renders in this view, not in a window of its own
            // (patches/nsh-windows-inline-root.patch).
            inline_root: true,
            ..Default::default()
        },
    )
    .map_err(|e| e.to_string())?;
    view.set_theme_overrides(Some(&s.theme)).map_err(|e| format!("{e:?}"))?;
    let host = view.host();
    let mut params = serde_json::Map::new();
    params.insert("settings".into(), s.settings);
    host.set_params(params);
    // The widget's badge (a count, a short status): shown on its collapsed card.
    let key = s.key.clone();
    host.handle("badge", move |call| {
        let text = match call.data() {
            Value::String(s) if !s.is_empty() => Some(s.chars().take(4).collect()),
            Value::Number(n) => Some(n.to_string().chars().take(4).collect()),
            _ => None,
        };
        set_badge(&key, text);
    });
    let bundle = Bundle::source(s.code).with_capabilities_json(s.capabilities.as_deref())?;
    view.load(bundle.into());
    VIEWS.with(|v| v.borrow_mut().insert(s.key, view));
    Ok(())
}

fn place(key: &str, rect: (i32, i32, i32, i32), radius: i32, visible: bool) {
    VIEWS.with(|v| {
        if let Some(view) = v.borrow().get(key) {
            if !visible {
                // Collapsed: the card shows the widget's icon and badge instead.
                unsafe {
                    let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(view.hwnd(), windows::Win32::UI::WindowsAndMessaging::SW_HIDE);
                }
                return;
            }
            let (x, y, w, h) = rect;
            unsafe {
                let _ = MoveWindow(view.hwnd(), x, y, w, h, true);
                let rgn = CreateRoundRectRgn(0, 0, w + 1, h + 1, radius * 2, radius * 2);
                SetWindowRgn(view.hwnd(), Some(rgn), true);
            }
            view.show();
        }
    });
}

// ---------- badges (any thread) ----------

/// Every widget instance's badge (`name@sidebar` → text), published as
/// `widget-badges` for the cards.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Badges(pub std::collections::BTreeMap<String, String>);

static BADGES: std::sync::Mutex<Option<Badges>> = std::sync::Mutex::new(None);

fn set_badge(key: &str, text: Option<String>) {
    let snapshot = {
        let mut guard = BADGES.lock().unwrap();
        let badges = guard.get_or_insert_with(Badges::default);
        match text {
            Some(t) => badges.0.insert(key.to_string(), t),
            None => badges.0.remove(key),
        };
        badges.clone()
    };
    crate::hub::publish(&crate::hub::AppHandle, "widget-badges", &snapshot);
}

/// The widget's icon file (`icon` in widget.json) as a `data:` URL, if it has one.
fn icon_url(dir: &std::path::Path, manifest: &Value) -> Option<String> {
    let file = manifest.get("icon").and_then(Value::as_str)?;
    let path = dir.join(file);
    // Only from inside the widget's own folder.
    if !path.canonicalize().ok()?.starts_with(dir.canonicalize().ok()?) {
        return None;
    }
    let bytes = std::fs::read(&path).ok()?;
    let mime = match path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        _ => return None,
    };
    use base64::Engine;
    Some(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

fn set_theme_all(json: String) {
    VIEWS.with(|v| {
        for view in v.borrow().values() {
            let _ = view.set_theme_overrides(Some(&json));
        }
    });
}

fn stop(key: String) {
    if let Some(view) = VIEWS.with(|v| v.borrow_mut().remove(&key)) {
        view.stop();
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(view.hwnd());
        }
    }
}

/// Keep every widget's theme in step with the shell's (call once, in the root).
pub fn follow_theme() {
    let first = std::cell::Cell::new(true);
    effect(move || {
        let json = theme_json(&theme());
        if first.replace(false) {
            return;
        }
        spawn(async move {
            let _ = run_on_main_thread(move || set_theme_all(json)).await;
        });
    });
}

// ---------- the card (engine thread) ----------

/// The card of widget `name`: Vijver draws the card and its outline; the widget's
/// own view fills it.
pub fn widget_card(name: String, sidebar: Signal<Option<isize>>) -> AnyElement {
    let Some(widget) = find(&name) else {
        return crate::cards::placeholder_card(name);
    };
    if widget.html_only {
        let title = widget.manifest.get("name").and_then(Value::as_str).unwrap_or(&name).to_string();
        return crate::cards::needs_native_card(title);
    }
    let code = match widget.code.clone() {
        Ok(code) => code,
        Err(e) => {
            log::warn!("widget {name}: {e}");
            return crate::cards::placeholder_card(format!("{name}: compile error"));
        }
    };
    let height = widget.manifest.get("height").and_then(Value::as_f64).unwrap_or(84.0) as f32;
    // What the manifest declares, plus the host calls every widget may make.
    let capabilities = {
        let mut caps = declared_capabilities(&name, &widget.manifest);
        if let Value::Object(map) = &mut caps {
            map.insert("host".into(), json!(["badge"]));
        }
        Some(caps.to_string())
    };
    let defaults: serde_json::Map<String, Value> = widget
        .manifest
        .get("settings")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|s| Some((s.get("key")?.as_str()?.to_string(), s.get("default")?.clone()))).collect())
        .unwrap_or_default();

    // Collapsed, Vijver shows the widget's icon and badge, unless the manifest asks to
    // draw that itself (`"collapsed": "custom"`), as the Tauri app does.
    let custom = widget.manifest.get("collapsed").and_then(Value::as_str) == Some("custom");
    let title = widget.manifest.get("name").and_then(Value::as_str).unwrap_or(&name).to_string();
    let icon = icon_url(&widget.dir, &widget.manifest);
    let badges = crate::hub::subscribe::<Badges>("widget-badges");
    let badge = {
        let name = name.clone();
        move || sidebar.get().and_then(|p| badges.get().and_then(|b| b.0.get(&format!("{name}@{p}")).cloned()))
    };
    // The widget's own view shows until the card starts narrowing (Pond fades it there).
    let view_shown = move || custom || progress() < 0.25;

    let slot = element_ref();
    let started = Rc::new(std::cell::Cell::new(false));
    let last: Rc<std::cell::Cell<((i32, i32, i32, i32), bool)>> = Rc::new(std::cell::Cell::new(((0, 0, 0, 0), false)));
    let key = Rc::new(RefCell::new(None::<String>));
    let win = nsh_core::element::desktop::current_window();

    // Place the view over the slot: on layout changes and, cheaply, on a timer
    // (a card above it growing moves the slot without changing its own frame).
    let sync = {
        let (started, last, key, name, code) = (started.clone(), last.clone(), key.clone(), name.clone(), code.clone());
        move || {
            let Some(parent) = sidebar.get_untracked() else { return };
            let scale = win.state().map(|s| s.scale_factor).unwrap_or(1.0);
            let (started, last, key, name, code, capabilities) =
                (started.clone(), last.clone(), key.clone(), name.clone(), code.clone(), capabilities.clone());
            let settings = Value::Object(defaults.clone());
            let theme_tokens = theme_json(&theme());
            let radius = (theme().card_radius * scale).round() as i32;
            let visible = untracked(view_shown);
            spawn(async move {
                let Some(m) = slot.measure().await else { return };
                let rect = (
                    (m.page.x.0 * scale).round() as i32,
                    (m.page.y.0 * scale).round() as i32,
                    (m.frame.size.width.0 * scale).round() as i32,
                    (m.frame.size.height.0 * scale).round() as i32,
                );
                if (rect, visible) == last.get() && started.get() {
                    return;
                }
                last.set((rect, visible));
                let k = format!("{name}@{parent}");
                *key.borrow_mut() = Some(k.clone());
                let first = !started.replace(true);
                let _ = run_on_main_thread(move || {
                    if first {
                        if let Err(e) = start(Start { key: k.clone(), parent, name: name.clone(), code, capabilities, settings, theme: theme_tokens }) {
                            log::warn!("widget {name}: {e}");
                        }
                    }
                    place(&k, rect, radius, visible);
                })
                .await;
            });
        }
    };
    let sync = Rc::new(sync);
    let tick = sync.clone();
    set_interval(Duration::from_millis(250), move || tick());
    // Hide or show the view as soon as the collapse crosses over, not on the next tick.
    {
        let sync = sync.clone();
        let shown = computed(view_shown);
        effect(move || {
            let _ = shown.get();
            sync();
        });
    }
    let on_layout = sync.clone();
    cleanup({
        let key = key.clone();
        move || {
            if let Some(k) = key.borrow_mut().take() {
                spawn(async move {
                    let _ = run_on_main_thread(move || stop(k)).await;
                });
            }
        }
    });

    let badge = Rc::new(badge);
    let (b1, b2, b3) = (badge.clone(), badge.clone(), badge.clone());
    let collapsed_height = move || if custom || b1().is_none() { 48.0 } else { 64.0 };
    let initial: String = title.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
    card()
        .h(move || px(lerp(height, collapsed_height(), collapse_height(progress()))))
        .child(
            view()
                .element_ref(&slot)
                .absolute()
                .left(px(1.0))
                .top(px(1.0))
                .right(px(1.0))
                .bottom(px(1.0))
                .on_layout(move |_: &Bounds<Points>| on_layout()),
        )
        .child(
            // Collapsed: the icon (or the name's first letter) and the badge.
            view()
                .absolute()
                .inset_0()
                .pt(px(12.0))
                .items_center()
                .gap(px(4.0))
                .pointer_events(PointerEvents::None)
                .hide_if(move || custom || progress() < 0.56)
                .child(match icon {
                    Some(url) => image(url).w(px(24.0)).h(px(24.0)).object_fit(nsh_core::ResizeMode::Contain).into_element(),
                    None => view()
                        .w(px(24.0))
                        .h(px(24.0))
                        .items_center()
                        .justify_center()
                        .rounded(move || px(12.0 * theme().control_roundness))
                        .bg(tok(|t| t.card_control_selected))
                        .child(label(initial).text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(tok(|t| t.card_text)))
                        .into_element(),
                })
                .child(
                    label(move || SharedString::from(b2().unwrap_or_default()))
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(tok(|t| t.card_text))
                        .hide_if(move || b3().is_none()),
                ),
        )
        .into_element()
}

/// The native widgets there are (folder names with a `widget.json`), the user's first.
pub fn installed() -> Vec<String> {
    let mut out = Vec::new();
    for dir in search_dirs() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if e.path().join("widget.json").exists() && !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}
