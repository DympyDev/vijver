//! Commands that LeopardWM applies to the foreground window, never to an HWND.
use super::{Kind, Snapshot, leopard};
use std::sync::atomic::Ordering;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction { Left, Up, Down, Right }

impl Direction {
    fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Up => "up",
            Self::Down => "down",
            Self::Right => "right",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowAction {
    Move(Direction),
    Floating,
    Sticky,
    Fullscreen,
    Stash,
}

impl WindowAction {
    fn args(self) -> Vec<&'static str> {
        match self {
            Self::Move(direction) => vec!["move-to-monitor", direction.name()],
            Self::Floating => vec!["toggle-floating"],
            Self::Sticky => vec!["toggle-sticky"],
            Self::Fullscreen => vec!["toggle-fullscreen"],
            Self::Stash => vec!["scratchpad-stash"],
        }
    }

    fn supported(self, kind: Option<Kind>, count: usize) -> bool {
        kind == Some(Kind::Leopard) && match self {
            Self::Move(_) => count > 1,
            Self::Floating | Self::Sticky | Self::Fullscreen | Self::Stash => count > 0,
        }
    }
}

fn ready(s: &Snapshot, hwnd: isize, foreground: isize) -> bool {
    hwnd != 0 && foreground == hwnd && s.focused_window == Some(hwnd) && s.location_of(hwnd).is_some()
}

/// The overview itself had focus. Recheck both the OS and the WM before issuing
/// a focused-only command. Don't retry on failure: a toggle could undo itself.
pub fn perform(hwnd: isize, action: WindowAction) -> Result<(), String> {
    let generation = super::GENERATION.load(Ordering::SeqCst);
    let s = super::snapshot();
    if !action.supported(super::kind(), s.monitors.len()) || s.location_of(hwnd).is_none() {
        return Err("Window or action no longer available".into());
    }
    if matches!(action, WindowAction::Move(_)) && std::env::var_os("VIJVER_DRY_MOVES").is_some() {
        log::info!("overview (dry run): {action:?} for {hwnd}");
        return Ok(());
    }
    if !super::focus_window(hwnd)? || !super::wait_until(800, |s| s.focused_window == Some(hwnd)) {
        return Err("Could not focus the selected window".into());
    }
    send_if_focused(hwnd, action, generation)
}

/// IPC already has a foreground target. Never pull it back into focus if the
/// user has since selected another window.
pub fn stash_foreground(hwnd: isize) -> Result<(), String> {
    send_if_focused(hwnd, WindowAction::Stash, super::GENERATION.load(Ordering::SeqCst))
}

fn send_if_focused(hwnd: isize, action: WindowAction, generation: u64) -> Result<(), String> {
    let s = super::snapshot();
    if !super::current(generation) || !action.supported(super::kind(), s.monitors.len())
        || !ready(&s, hwnd, crate::win::foreground()) {
        return Err("Window or focus changed before the action".into());
    }
    leopard::lwm_run(&action.args())
}

/// A hidden scratchpad need not appear in the visible workspace list.
pub fn toggle_scratchpad() -> Result<(), String> {
    let generation = super::GENERATION.load(Ordering::SeqCst);
    let s = super::snapshot();
    let kind = super::kind().filter(|_| super::current(generation));
    toggle(kind, &s, leopard::lwm_run)
}

fn toggle(kind: Option<Kind>, s: &Snapshot, run: impl FnOnce(&[&str]) -> Result<(), String>) -> Result<(), String> {
    if kind != Some(Kind::Leopard) || s.monitors.is_empty() {
        return Err("The scratchpad requires LeopardWM".into());
    }
    run(&["scratchpad-toggle"])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::wm::{MonitorSnap, WorkspaceSnap};

    #[test]
    fn moves_are_directional_and_require_multiple_leopard_displays() {
        use Direction::*;
        for (dir, name) in [(Left,"left"), (Up,"up"), (Down,"down"), (Right,"right")] {
            let action = WindowAction::Move(dir);
            assert_eq!(action.args(), ["move-to-monitor", name]);
            assert!(action.supported(Some(Kind::Leopard), 2));
            assert!(!action.supported(Some(Kind::Leopard), 1));
            assert!(!action.supported(Some(Kind::Windows), 2));
        }
    }

    #[test]
    fn toggles_are_single_window_commands_even_on_one_display() {
        for (action, command) in [
            (WindowAction::Floating, "toggle-floating"),
            (WindowAction::Sticky, "toggle-sticky"),
            (WindowAction::Fullscreen, "toggle-fullscreen"),
        ] {
            assert_eq!(action.args(), [command]);
            assert!(!action.supported(None, 1));
            assert!(!action.supported(Some(Kind::Leopard), 0));
            for kind in Kind::ALL {
                assert_eq!(action.supported(Some(kind), 1), kind == Kind::Leopard);
            }
        }
    }

    #[test]
    fn a_scratchpad_can_be_recalled_without_a_visible_window() {
        let mut s = Snapshot::default();
        assert!(toggle(Some(Kind::Leopard), &s, |_| panic!("disconnected")).is_err());
        s.monitors.push(MonitorSnap::default());
        assert!(toggle(Some(Kind::Windows), &s, |_| panic!("wrong adapter")).is_err());
        let mut calls = 0;
        toggle(Some(Kind::Leopard), &s, |args| {
            assert_eq!(args, ["scratchpad-toggle"]);
            calls += 1;
            Ok(())
        }).unwrap();
        assert_eq!(calls, 1);
    }

    #[test]
    fn stashing_requires_a_managed_foreground_target() {
        let action = WindowAction::Stash;
        assert_eq!(action.args(), ["scratchpad-stash"]);
        assert!(action.supported(Some(Kind::Leopard), 1));
        assert!(!action.supported(Some(Kind::Glaze), 1));
        let ws = WorkspaceSnap { windows: vec![(3, true)], ..Default::default() };
        let mut s = Snapshot { focused_window: Some(3), ..Default::default() };
        s.monitors.push(MonitorSnap { workspaces: vec![ws], ..Default::default() });
        assert!(!ready(&s, 3, 0));
        assert!(!ready(&s, 3, 7));
        assert!(ready(&s, 3, 3));
    }

    #[test]
    fn stale_focus_and_disappearing_windows_block_actions() {
        let mut s = Snapshot { focused_window: Some(12), ..Default::default() };
        assert!(!ready(&s, 12, 12));
        let ws = WorkspaceSnap { windows: vec![(12, false)], ..Default::default() };
        s.monitors.push(MonitorSnap { workspaces: vec![ws], ..Default::default() });
        assert!(ready(&s, 12, 12));
        assert!(!ready(&s, 12, 99));
        s.focused_window = Some(99);
        assert!(!ready(&s, 12, 12));
    }
}
