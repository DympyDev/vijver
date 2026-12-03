//! Profiles that follow the workspace (`[sidebar.workspace_profiles]`): when the focused
//! screen's active workspace changes, the profile linked to it (by number or name)
//! comes into use. Only a change does it, so a profile picked by hand stays until you
//! move to another workspace or screen; an unlinked workspace keeps the profile in use.

use super::Snapshot;
use crate::hub::{self, AppHandle};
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
pub fn follow(app: &AppHandle, snapshot: &Snapshot) {
    let Some((device, index, name)) = focused(snapshot) else { return };
    {
        let mut last = LAST.lock().unwrap();
        if last.as_ref() == Some(&(device.clone(), index)) {
            return;
        }
        *last = Some((device, index));
    }
    let Some(config) = hub::get::<crate::config::Config>("config") else { return };
    let Some(profile) = config.sidebar.profile_for(index, name.as_deref()).cloned() else { return };
    if profile == config.sidebar.profile {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        log::info!("workspace {}: profile {profile}", index + 1);
        if let Err(e) = crate::config::use_profile(&app, &profile) {
            log::warn!("profile {profile}: {e}");
        }
    });
}

/// The window manager changed: what comes next is a new start, not a change.
pub fn reset() {
    *LAST.lock().unwrap() = None;
}
