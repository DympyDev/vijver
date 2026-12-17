//! Profiles that follow the workspace (`[sidebar.workspace_profiles]`): when the focused
//! screen's active workspace changes, the profile linked to it (by number or name)
//! comes into use. Only a change does it, so a profile picked by hand stays until you
//! move to another workspace or screen; an unlinked workspace keeps the profile in use.

use super::Snapshot;
use std::sync::Mutex;

/// The (screen, workspace) seen last.
static LAST: Mutex<Option<(String, usize)>> = Mutex::new(None);

/// The focused screen's active workspace: its screen, index and name.
fn focused(snapshot: &Snapshot) -> Option<(String, usize, Option<String>)> {
    let m = snapshot.monitors.iter().find(|m| m.device == snapshot.focused_monitor).or(snapshot.monitors.first())?;
    let name = m.workspaces.iter().find(|w| w.index == m.active).and_then(|w| w.name.clone());
    Some((m.device.clone(), m.active, name))
}

/// A new snapshot from the window manager: switch the profile if the focused
/// workspace changed to one with a profile linked.
pub fn follow(snapshot: &Snapshot) {
    let Some((device, index, name)) = focused(snapshot) else { return };
    {
        let mut last = LAST.lock().unwrap();
        if last.as_ref() == Some(&(device.clone(), index)) {
            return;
        }
        *last = Some((device, index));
    }
    // The adapter publishes snapshots in order on a worker thread. Finish
    // this edit before accepting the next snapshot, including a return to
    // the previous workspace. No detached writes can outlive a manager switch.
    if crate::config::with(|c| !c.sidebar.workspace_profiles.is_empty())
        && let Err(e) = crate::config::change_profiles(|sidebar| {
            let profile = sidebar.profile_for(index, name.as_deref())?;
            sidebar.switched(profile)
        })
    {
        log::warn!("workspace {}: {e}", index + 1);
    }
}

/// The window manager changed: what comes next is a new start, not a change.
pub fn reset() {
    *LAST.lock().unwrap() = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rapid_return_and_manual_override_follow_workspace_order() {
        if !crate::config::in_private_process() { return; }
        std::fs::create_dir_all(crate::paths::config_dir()).unwrap();
        std::fs::write(crate::paths::config_file(), r#"
[sidebar.workspace_profiles]
"1" = "Default"
"2" = "Work"
[sidebar.profiles.Work]
cards = ["clock"]
bottom = []
hide_collapsed = []
"#).unwrap();
        crate::config::reload();
        let show = |active| follow(&Snapshot {
            monitors: vec![super::super::MonitorSnap { active, ..Default::default() }],
            ..Default::default()
        });
        show(0);
        show(1);
        assert_eq!(crate::config::current().sidebar.profile, "Work");
        show(0);
        assert_eq!(crate::config::current().sidebar.profile, "Default");
        crate::config::use_profile("Work").unwrap();
        show(0);
        assert_eq!(crate::config::current().sidebar.profile, "Work");
        reset();
        show(0);
        assert_eq!(crate::config::current().sidebar.profile, "Default");
    }
}
