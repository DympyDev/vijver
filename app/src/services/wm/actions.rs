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
}

impl WindowAction {
    fn args(self) -> Vec<&'static str> {
        match self {
            Self::Move(direction) => vec!["move-to-monitor", direction.name()],
        }
    }

    fn supported(self, kind: Option<Kind>, count: usize) -> bool {
        kind == Some(Kind::Leopard) && match self {
            Self::Move(_) => count > 1,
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
    let s = super::snapshot();
    if !super::current(generation) || !action.supported(super::kind(), s.monitors.len())
        || !ready(&s, hwnd, crate::win::foreground()) {
        return Err("Window or focus changed before the action".into());
    }
    leopard::lwm_run(&action.args())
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
