//! Actions for the current overview selection.
use super::*;
use wm::actions::{self, Direction, WindowAction};

const WINDOW_ACTIONS: [(WindowAction, &str, &str, &str); 4] = [
    (WindowAction::Floating, "Float / tile", "Toggle floating (F)", "f"),
    (WindowAction::Sticky, "Pin / unpin", "Pin across workspaces (P)", "p"),
    (WindowAction::Fullscreen, "Fullscreen", "Toggle fullscreen (Shift+F)", "shift+f"),
    (WindowAction::Stash, "Stash", "Hide this window in the scratchpad (S)", "s"),
];

fn button(label: &'static str, tip: &'static str, press: impl Fn() + 'static) -> View {
    view().role(AccessibilityRole::Button).label(tip)
        .h(px(32.)).px(px(11.)).rounded(px(9.)).justify_center()
        .bg(move || fade(theme().text, 0.09))
        .hover(|s| s.bg(move || fade(theme().accent, 0.28)))
        .on_press(press)
        .child(text_in(13., FontWeight::MEDIUM)(text(label)))
}

pub(super) fn toolbar(ctx: Ctx, workspaces: ReadSignal<Option<WorkspacesState>>, rows: Memo<Vec<Row>>) -> View {
    let previous_device = move || {
        let ws = ctx.selected.get()?.ws;
        rows.with(|list| list.iter().find(|r| r.key == ws && wm::has_previous(&r.device)).map(|r| r.device.clone()))
    };
    let previous = move || {
        if let Some(device) = previous_device() {
            act("previous workspace", move || wm::previous_workspace(Some(&device)));
        }
    };
    on_key_with("backspace", KeyOptions { when: When::Always, ..Default::default() }, move |_| previous());
    let back = button("Previous", "Previous workspace on this display (Backspace)", previous)
        .hide_if(move || previous_device().is_none());
    let displays = move || workspaces.with(|state| state.as_ref()
        .filter(|s| s.available && s.manager == "leopardwm").map_or(0, |s| s.monitors.len()));
    let moves = move || displays() > 1;
    let selected = move || ctx.selected.get().and_then(|s| s.win);
    let run = move |action| {
        if let Some(hwnd) = selected() {
            act("window action", move || actions::perform(hwnd, action));
        }
    };
    let mut group = view().flex_row().items_center().gap(px(5.))
        .hide_if(move || !moves() || selected().is_none())
        .child(text_in(13., FontWeight::MEDIUM)(text("Move to monitor")));
    use Direction::*;
    for (dir, label, tip, key) in [
        (Left, "Left", "Move to left monitor", "shift+left"),
        (Up, "Up", "Move to upper monitor", "shift+up"),
        (Down, "Down", "Move to lower monitor", "shift+down"),
        (Right, "Right", "Move to right monitor", "shift+right"),
    ] {
        let press = move || {
            if moves() { run(WindowAction::Move(dir)); }
        };
        on_key_with(key, KeyOptions { when: When::Always, ..Default::default() }, move |_| press());
        group = group.child(button(label, tip, press));
    }
    let mut windows = view().flex_row().items_center().gap(px(5.))
        .hide_if(move || displays() == 0 || selected().is_none());
    for (action, label, tip, key) in WINDOW_ACTIONS {
        let press = move || {
            if displays() > 0 { run(action); }
        };
        on_key_with(key, KeyOptions { when: When::Always, ..Default::default() }, move |_| press());
        windows = windows.child(button(label, tip, press));
    }
    // Recall stays accessible even if stashing removed the last window.
    let toggle = move || {
        if displays() > 0 { act("toggle scratchpad", actions::toggle_scratchpad); }
    };
    on_key_with("space", KeyOptions { when: When::Always, ..Default::default() }, move |_| toggle());
    let scratchpad = button("Scratchpad", "Show or hide scratchpad (Space)", toggle)
        .hide_if(move || displays() == 0);
    view().absolute().top(px(12.)).left(px(MARGIN)).right(px(MARGIN)).h(px(36.))
        .child(scroll().horizontal().child(view().flex_row().items_center().gap(px(14.))
            .child(back).child(group).child(windows).child(scratchpad)))
}

#[test]
fn window_shortcuts_are_bindable_in_the_windows_overview() {
    use nsh_core::{keymap::Keystroke, platform::Os};
    let mut keys = std::collections::HashSet::new();
    for (_, _, _, key) in WINDOW_ACTIONS {
        let shortcut = Keystroke::parse(key, Os::Windows).unwrap();
        assert_eq!(shortcut.reserved(Os::Windows), None, "NSH rejects {key} when opening the overview");
        assert!(keys.insert(key), "duplicate overview shortcut {key}");
    }
}
