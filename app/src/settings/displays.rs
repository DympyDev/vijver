//! Settings → Displays. The diagram uses desktop points including negative origins.
use super::controls::*;
use crate::{config::Config, displays::{key, Edge}, hub, ui::*};
use nsh_core::element::desktop::displays;
use nsh_core::prelude::*;

fn save(id: u64, field: &'static str, value: toml_edit::Item) {
    let active = crate::config::with(|c| c.displays.active.clone());
    std::thread::spawn(move || {
        let prefix = active.map(|s| format!("displays.setups.{s}")).unwrap_or_else(|| "displays".into());
        let path = format!("{prefix}.monitors.{}.{field}", key(id));
        if let Err(e) = crate::config::set_value(&path, value) { log::warn!("display: {e}"); }
    });
}

fn options(values: &[(&str, &str)]) -> Vec<(String, String)> {
    values.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn edge_name(edge: Option<Edge>) -> String {
    match edge { None => "", Some(Edge::Left) => "left", Some(Edge::Right) => "right" }.into()
}

type ConfigSignal = ReadSignal<Option<Config>>;

/// Wrapping options keep long theme and profile lists usable at any scale.
fn picker(items: impl Fn() -> Vec<(String, String)> + 'static, selected: impl Fn() -> String + Copy + 'static,
          pick: impl Fn(String) + Copy + 'static) -> View {
    view().flex_row().flex_wrap().gap(px(5.)).child(each(items, |item| item.0.clone(), move |item, _| {
        let active = move || selected() == item.get().0;
        view().role(AccessibilityRole::Button).label(item.get_untracked().1).focusable(true)
            .focus_visible(|s| s.border_2().border_color(tok(|t| t.text)))
            .px(px(12.)).h(px(30.)).rounded(px(9.)).justify_center()
            .bg(move || if active() { theme().accent } else { fade(theme().text, 0.09) })
            .on_press(move || pick(item.get().0))
            .child(ui(move || SharedString::from(item.get().1), 13.)
                .text_color(move || if active() { theme().on_accent } else { theme().text }))
    }))
}

fn brightness(id: u64) -> View {
    use crate::services::brightness;
    let (reply, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let control = brightness::external(id, reply);
    let probe = control.clone();
    let value = signal(None::<f32>);
    let status = signal(String::new());
    let busy = signal(false);
    spawn(async move {
        while let Some(result) = rx.recv().await {
            busy.set(false);
            match result {
                Ok(v) => { value.set(Some(v)); status.set(String::new()); }
                Err(e) => { value.set(None); status.set(e); }
            }
        }
    });
    view().gap(px(4.))
        .child(heading("External brightness · DDC/CI"))
        .child(row(control_row("Brightness", "", view().flex_row().gap(px(8.)).items_center()
            .child(view().hide_if(move || value.get().is_none()).child(slider(200.,
                move || value.get().unwrap_or_default(), || false, move || value.get().is_none(),
                || fade(theme().text, 0.15), move |v| { let _ = control.send(Some(v)); })))
            .child(pill(move || SharedString::from(if busy.get() { "Checking…" } else if value.get().is_some() { "Refresh" } else { "Detect" }),
                false, move || {
                    if !busy.get() { busy.set(true); let _ = probe.send(None); }
                })))))
        .child(ui(move || SharedString::from(status.get()), 13.).hide_if(move || status.get().is_empty()))
}

fn internal_brightness() -> View {
    use crate::services::brightness;
    let internal = hub::subscribe::<brightness::BrightnessState>("brightness");
    row(control_row("Built-in brightness", "", slider(220.,
        move || internal.get().map_or(0., |s| s.value), || false, || false,
        || fade(theme().text, 0.15), |v| { let _ = brightness::brightness_set(v); })))
        .hide_if(move || !internal.get().is_some_and(|s| s.available))
}

thread_local! {
    static RETURN_TO: std::cell::Cell<Option<(u64, String)>> = const { std::cell::Cell::new(None) };
}

/// Settings closes on blur. Return to the same selection after the native dialog,
/// even if its sidebar disappeared while the dialog was open.
fn choose_image(id: u64) {
    let owner = super::LAST.with(|l| l.get()).map(|bar| bar.display);
    super::close(false);
    let task = std::thread::spawn(move || {
        let Some(file) = crate::services::widget_install::pick_image()? else { return Ok(String::new()) };
        crate::services::wallpaper::apply_to(id, &crate::services::wallpaper::Suggestion::File(file))?;
        Ok::<_, String>("Wallpaper applied".into())
    });
    detached_run(move || spawn(async move {
        let result = blocking(move || task.join()).await;
        let msg = match result {
            Ok(Ok(Ok(msg))) | Ok(Ok(Err(msg))) => msg,
            _ => "Could not choose an image".into(),
        };
        let bars = crate::ipc::sidebars();
        if let Some(cx) = bars.iter().find(|cx| Some(cx.display) == owner).or(bars.first()) {
            RETURN_TO.with(|r| r.set(Some((id, msg))));
            super::open(*cx, "displays");
        }
    }));
}

fn wallpaper(id: u64, config: ConfigSignal, message: Signal<String>) -> View {
    use crate::services::wallpaper::{self, Suggestion, WallpaperState};
    let current = hub::subscribe::<WallpaperState>("wallpaper");
    let revision = hub::subscribe::<u64>("themes-revision");
    let offered = computed(move || {
        let _ = revision.get();
        let name = config.get().unwrap_or_default().displays.monitor(id).theme.unwrap_or_else(|| theme().id);
        crate::theme::wallpaper(&name)
    });
    let busy = signal(false);
    let apply = move |s: Suggestion| {
        if busy.get() { return; }
        busy.set(true);
        message.set("Applying…".into());
        spawn(async move {
            let result = blocking(move || wallpaper::apply_to(id, &s)).await;
            message.set(match result {
                Ok(Ok(())) => "Wallpaper applied".into(),
                Ok(Err(e)) => e,
                Err(e) => e.to_string(),
            });
            busy.set(false);
        });
    };
    view().gap(px(5.))
        .child(heading("Desktop wallpaper"))
        .child(ui(move || {
            let path = current.get().unwrap_or_default().for_display(id);
            SharedString::from(std::path::Path::new(&path).file_name().map_or_else(|| "No image".into(), |n| n.to_string_lossy().into_owned()))
        }, 13.).number_of_lines(1))
        .child(view().flex_row().flex_wrap().gap(px(6.))
            .child(pill("Choose image…", false, move || if !busy.get() { choose_image(id); }))
            .child(pill(move || SharedString::from(match offered.get() {
                Some(Suggestion::Url(url)) => format!("Use theme image from {}", wallpaper::host_of(&url)),
                _ => "Use theme wallpaper".into(),
            }), false, move || if let Some(s) = offered.get() { apply(s); }).hide_if(move || offered.get().is_none())))
        .child(field(String::new, "linear-gradient(135deg, #163057, #759BA4) · Enter to apply", move |text| {
            if wallpaper::parse_gradient(&text).is_some() { apply(Suggestion::Gradient(text)); }
            else { message.set("Enter a linear-gradient with at least two colours.".into()); }
        }))
        .child(ui(move || SharedString::from(message.get()), 13.).hide_if(move || message.get().is_empty()))
}

fn controls(id: u64, config: ConfigSignal, message: Signal<String>) -> View {
    let monitor = move || config.with(|c| c.as_ref().map(|c| c.displays.monitor(id)).unwrap_or_default());
    let revision = hub::subscribe::<u64>("themes-revision");
    let themes = computed(move || {
        let _ = revision.get();
        let mut list = options(&[("", "Default")]);
        list.extend(crate::theme::available());
        list
    });
    let device = move || crate::ipc::sidebars().into_iter().find(|bar| bar.display == id)
        .and_then(|bar| bar.monitor.get_untracked()).unwrap_or_else(|| key(id));
    view().gap(px(4.0))
        .child(row(control_row("Sidebar", "", choice(options(&[("", "Default"), ("on", "Show"), ("off", "Hide")]),
            move || match monitor().visible { None => "", Some(true) => "on", Some(false) => "off" }.into(),
            move |v| save(id, "visible", if v.is_empty() { toml_edit::Item::None } else { toml_edit::value(v == "on") })))))
        .child(row(control_row("Position", "", choice(options(&[("", "Default"), ("left", "Left"), ("right", "Right")]),
            move || edge_name(monitor().edge), move |v| save(id, "edge", if v.is_empty() { toml_edit::Item::None } else { toml_edit::value(v) })))))
        .child(row(control_row("Start", "", choice(options(&[("", "Default"), ("open", "Expanded"), ("fold", "Collapsed")]),
            move || match monitor().expanded { Some(true) => "open", Some(false) => "fold", None => "" }.into(),
            move |v| save(id, "expanded", if v.is_empty() { toml_edit::Item::None } else { toml_edit::value(v == "open") })))))
        .child(row(control_row("Expanded width", "", view().flex_row().items_center().gap(px(8.))
            .child(pill("Reset", false, move || save(id, "width", toml_edit::Item::None)).hide_if(move || monitor().width.is_none()))
            .child(stepper(move || monitor().width() as f64, 156., 240., 4., Some("px".into()), None,
                move |v| save(id, "width", toml_edit::value(v as i64)))))))
        .child(brightness(id))
        .child(wallpaper(id, config, message))
        .child(heading("Sidebar theme"))
        .child(picker(move || themes.get(), move || monitor().theme.unwrap_or_default(),
            move |v| save(id, "theme", if v.is_empty() { toml_edit::Item::None } else { toml_edit::value(v) })))
        .child(heading("Sidebar profile"))
        .child(picker(move || {
            let mut list = options(&[("", "Follow active")]);
            list.extend(config.get().unwrap_or_default().sidebar.profile_names().into_iter().map(|p| (p.clone(),p)));
            list
        }, move || config.get().unwrap_or_default().sidebar.pinned(&device()).cloned().unwrap_or_default(),
        move |v| {
            let device = device();
            std::thread::spawn(move || {
                let _ = crate::config::change_profiles(|s| s.pin(&device, (!v.is_empty()).then_some(v.as_str())));
            });
        }))
}

fn setups(config: ConfigSignal) -> View {
    let connected = computed(|| crate::displays::topology(displays().iter().map(|d| d.id.0)));
    let layout = move || config.with(|cfg| cfg.as_ref()?.displays.setups.get(&connected.get()).cloned());
    let error = signal(String::new());
    let save_layout = move |name: String| {
        let name = name.trim().to_owned();
        if name.is_empty() || name.chars().count() > 64 {
            error.set("Choose a name of 1–64 characters.".into());
            return;
        }
        let screens = displays().iter().map(|d| {
            let id = d.id.0;
            let device = crate::ipc::sidebars().iter().find(|cx| cx.display == id)
                .and_then(|cx| cx.monitor.get_untracked()).unwrap_or_else(|| key(id));
            (id, d.primary, device)
        }).collect();
        error.set(String::new());
        spawn(async move {
            if let Ok(Err(e)) = blocking(move || crate::displays::save_setup(name, screens)).await { error.set(e); }
        });
    };
    view().gap(px(5.))
        .child(heading("Automatic sidebar layout"))
        .child(when(move || layout().is_none(), move || {
            field(String::new, "Name this setup and press Enter to save", save_layout)
        }))
        .child(when(move || layout().is_some(), move || {
            view().gap(px(4.))
                .child(ui(move || SharedString::from(layout().map(|s| s.name).unwrap_or_default()), 15.).number_of_lines(1))
                .child(row(control_row("When connected", "", choice(options(&[("on", "Automatic"), ("off", "Off")]),
                    move || if layout().is_some_and(|s| s.enabled) { "on".into() } else { "off".into() },
                    move |v| {
                        let path = format!("displays.setups.{}.enabled", connected.get());
                        std::thread::spawn(move || { let _ = crate::config::set_value(&path, toml_edit::value(v == "on")); });
                    }))))
                .child(ui(move || SharedString::from(if layout().is_some_and(|s| s.enabled) {
                    "Edits below apply only to this set of connected displays."
                } else { "Using shared preferences. Turn on Automatic to restore this layout." }), 13.).opacity(0.75))
                .child(quiet_button("Forget saved layout", true, move || {
                    let path = format!("displays.setups.{}", connected.get());
                    std::thread::spawn(move || { let _ = crate::config::set_value(&path, toml_edit::Item::None); });
                }))
        }))
        .child(ui(move || SharedString::from(error.get()), 13.).hide_if(move || error.get().is_empty()))
}

pub fn page(initial: u64) -> View {
    let config = hub::subscribe::<Config>("config");
    let (initial, status) = RETURN_TO.with(|r| r.take()).unwrap_or((initial, String::new()));
    let message = signal(status);
    let selected = signal(initial);
    let monitors = move || {
        let screens = displays();
        let left = screens.iter().map(|d| d.bounds.origin.x.0).fold(0., f32::min);
        let top = screens.iter().map(|d| d.bounds.origin.y.0).fold(0., f32::min);
        let w = screens.iter().map(|d| d.bounds.origin.x.0 + d.bounds.size.width.0).fold(0., f32::max) - left;
        let h = screens.iter().map(|d| d.bounds.origin.y.0 + d.bounds.size.height.0).fold(0., f32::max) - top;
        let scale = (480. / w.max(1.)).min(124. / h.max(1.));
        screens.into_iter().enumerate().map(|(i,d)| {
            let b = d.bounds;
            let rect = [(520.-w*scale)/2. + (b.origin.x.0-left)*scale, (136.-h*scale)/2. + (b.origin.y.0-top)*scale,
                b.size.width.0*scale, b.size.height.0*scale];
            (d.id.0, i+1, rect, format!("{} · {}{} · {}%", i+1, d.name, if d.primary { " (main)" } else { "" }, (d.scale_factor*100.).round()))
        }).collect::<Vec<_>>()
    };
    let current = move || {
        let list = monitors();
        list.iter().find(|m| m.0 == selected.get()).or(list.first()).cloned()
    };
    view().px(px(30.0)).gap(px(6.0))
        .child(row(control_row("Default position", "", choice(options(&[("left", "Left"), ("right", "Right")]),
            move || edge_name(Some(config.get().unwrap_or_default().displays.edge)),
            |v| { std::thread::spawn(move || { let _ = crate::config::set_string("displays.edge", &v); }); }))))
        .child(internal_brightness())
        .child(setups(config))
        .child(heading("Select a display"))
        .child(view().w(px(520.)).h(px(136.)).child(each(monitors, |m| m.0, move |m, _| {
            let id = m.get_untracked().0;
            let active = move || current().is_some_and(|s| s.0 == id);
            view().absolute().left(move || px(m.get().2[0])).top(move || px(m.get().2[1]))
                .w(move || px((m.get().2[2]-4.).max(1.))).h(move || px((m.get().2[3]-4.).max(1.)))
                .rounded(px(9.)).justify_center().items_center()
                .role(AccessibilityRole::Button).label(m.get_untracked().3).focusable(true)
                .focus_visible(|s| s.border_2().border_color(tok(|t| t.text)))
                .bg(move || if active() { theme().accent } else { fade(theme().text, 0.12) })
                .on_press(move || { selected.set(id); message.set(String::new()); })
                .child(ui(move || SharedString::from(m.get().1.to_string()), 20.)
                    .text_color(move || if active() { theme().on_accent } else { theme().text }))
        })))
        .child(ui(move || SharedString::from(current().map(|m| m.3).unwrap_or_default()), 15.))
        .child(each(move || current().map(|m| m.0).into_iter().collect::<Vec<_>>(), |id| *id, move |id, _| controls(id.get_untracked(), config, message)))
        .child(ui("If every sidebar is hidden, the main display keeps one available.", 12.).opacity(0.7))
}
