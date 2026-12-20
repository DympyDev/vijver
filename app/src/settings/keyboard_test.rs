//! An isolated host for the real Settings controls. Driven through the window
//! queue by test-keyboard.ps1. No shell, registry, config or global hotkeys.
use super::*;
use super::controls::{choice, field, nav_row, pill, stepper};

#[component]
fn KeyboardFixture() -> impl IntoElement {
    register_fonts();
    install_theme_value(crate::theme::recovery_theme());
    let enabled = signal(false);
    let count = signal(0.0);
    let selection = signal("en".to_string());
    let submitted = signal(String::new());
    let done = signal(false);
    bind_back();
    set_timeout(Duration::from_secs(30), || { nsh_core::element::desktop::quit(); });
    view().p(px(12.0)).gap(px(8.0)).bg(tok(|t| t.panel_fill))
        .child(nav_row("Open System", "", true, || false, || open_page("system")))
        .child(crate::ui::toggle(|| false, || true, 0.12, |_| {}).label("Unavailable"))
        .child(crate::ui::toggle(move || enabled.get(), || false, 0.12, move |v| enabled.set(v)).label("Example switch"))
        .child(stepper(move || count.get(), 0.0, 3.0, 1.0, None, None, move |v| count.set(v)))
        .child(choice(vec![("en".into(), "English".into()), ("nl".into(), "Nederlands".into())],
            move || selection.get(), move |s| selection.set(s)))
        .child(pill("Finish", false, move || done.set(true)))
        .child(field(|| "fixture".into(), "Example field", move |s| submitted.set(s)))
        .child(ui(move || SharedString::from(format!("pages={} switch={} number={} choice={} field={} done={}",
            pages().get().len(), enabled.get(), count.get(), selection.get(), submitted.get(), done.get())), 12.0))
}

#[test]
#[ignore = "isolated keyboard and accessibility host for app/scripts/test-keyboard.ps1"]
fn settings_controls_fixture() {
    use nsh_platform_windows as platform;
    let exit = platform::run_app(
        platform::AppSource::Rust(platform::Root::of::<KeyboardFixture>()),
        platform::AppOptions {
            app_id: "dev.vijver.test.keyboard".into(),
            title: "Vijver keyboard test".into(),
            size: (650, 540),
            ..Default::default()
        },
    );
    assert_eq!(exit, std::process::ExitCode::SUCCESS);
}
