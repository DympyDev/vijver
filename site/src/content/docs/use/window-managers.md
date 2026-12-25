---
title: Window managers
description: Vijver's workspace minimap with LeopardWM, GlazeWM, komorebi or Windows desktops.
---

The Workspaces widget (the minimap) shows your workspaces and their windows, and follows the window manager you use. Pick it in **Settings → System → Window manager**, or with `window_manager` in `config.toml`:

```toml
window_manager = "auto"   # or "leopardwm", "glazewm", "komorebi", "windows"
```

*Auto* uses LeopardWM, GlazeWM or komorebi, whichever is running, and otherwise Windows' own virtual desktops. It switches when one starts or stops, so quitting your tiling window manager falls back to Windows desktops.

| Window manager | Workspaces | Drag windows | How Vijver talks to it |
|---|---|---|---|
| [LeopardWM](https://github.com/jcardama/LeopardWM) (a niri-style scrolling tiler) | the nine workspaces, those in use | yes | `lwm query` / `lwm subscribe` |
| [GlazeWM](https://github.com/glzr-io/glazewm) | its active workspaces, in its order; the spare row is the next free number | yes | the `glazewm` CLI (`query monitors`, `sub`, `command`) |
| [komorebi](https://github.com/LGUG2Z/komorebi) | every workspace on each screen, empty ones too | yes | `komorebic state`, and a named pipe it writes changes to (`komorebic subscribe-pipe`) |
| Windows desktops | every desktop, on every screen with that screen's windows; the spare row starts a new desktop | no: Windows has no documented way to move another app's window to a desktop | the registry (desktops and names) and `IVirtualDesktopManager` |

## Using the minimap

- Click a workspace to go to it, or a window to focus it. With LeopardWM, the workspace switches on the screen you clicked, even if another screen has focus. Use a CLI with `workspace --monitor` support for multiple screens. Older versions can still switch on a single screen.
- Rest the pointer on a workspace to see every window on it beside the sidebar, with its title and app; click one to focus it.
- Drag a window to another workspace or position (where the window manager can move windows).
- The spare row, the empty workspace after the ones in use, starts a new one (`spare_row` in the widget's settings).

## The overview

**Win+Shift+Tab** shows workspaces from every display together in one overview. The screen you opened it from comes first. Display labels distinguish rows with the same workspace number. Each row shows live pictures in the window manager’s order, with the last active window outlined.

Click a window to go to it, or a workspace's name to switch to it; Escape, the shortcut again or a click beside the rows closes it. From the keyboard: the selection starts on the window you were in, the arrow keys move it (left of a row's first window is the workspace's name) and Enter goes there. Drag a window to another workspace's row on the same display, or along its own, to move it there: the row lights up and a bar marks where it lands (where the window manager can move windows, as for the minimap's drag). It also opens from *All workspaces* in the minimap's peek, and with `vijver ipc overview toggle`. Change the shortcut in **Settings → System → Overview shortcut** (`[overview] hotkey`; empty turns it off).

The pictures are Windows' own window thumbnails. A window that doesn't draw while it's out of view (some browsers stop painting when hidden) shows as it last looked; a minimised one (komorebi can hide windows that way) shows its app's icon.

Sidebar profiles can follow the workspace: link workspaces to a profile in **Settings → Sidebar** and switching to one brings that profile into use ([Widgets → Profiles](/use/widgets/#profiles)).

## Move a window to another monitor

With LeopardWM and two or more displays, open the overview and right-click a window to select it, or select it with the arrow keys. Under **Move to monitor**, choose **Left**, **Up**, **Down** or **Right**. You can also press **Shift** and the corresponding arrow. For example, **Shift+Up** moves a window from a laptop to the screen above it.

Vijver closes the overview and focuses the selected window before asking LeopardWM to move it. LeopardWM chooses the adjacent display in that direction. If there is no display there, the window stays put.

## Return to the previous workspace

Once you’ve switched workspaces, select a row on that display in the overview and press **Backspace** or click **Previous**. Repeat to alternate between the two most recent workspaces. For a global shortcut, bind `vijver ipc workspace previous` in your window manager. It uses the focused display.

Vijver remembers workspace changes it sees while running, including switches made outside the overview. History resets when a display disconnects or the window manager changes. Windows virtual desktops switch across all displays together.

## Window actions

With LeopardWM, right-click a window in the overview or select it with the arrow keys. Use the toolbar or a shortcut to change the selected window.

| Button | Shortcut | Effect |
|---|---|---|
| **Float / tile** | **F** | Switch between floating and tiled placement. |
| **Pin / unpin** | **P** | Keep the window visible across workspaces or release it. |
| **Fullscreen** | **Shift+F** | Enter or leave fullscreen. |

The overview closes after an action. Vijver checks that Windows and LeopardWM agree on the focused window before sending the command.

## Scratchpad

With LeopardWM, select a window in the overview and press **S** or click **Stash**. LeopardWM hides the window and makes it the scratchpad. Stashing another window changes which one the scratchpad controls.

Press **Space** in the overview or click **Scratchpad** to bring it back as a centered floating window. Repeat to hide it. This works even on an empty workspace.

To use the scratchpad without opening the overview, bind `vijver ipc scratchpad stash` and `vijver ipc scratchpad toggle` to shortcuts in your window manager. The stash command acts on the foreground window, which can be your terminal if you run it directly.
