# LeopardWM feature requests (draft)

Drafts for the LeopardWM issue tracker, written against `leopardwm-cli 0.3.3`. Not filed yet; post them yourself if you agree with them.

Vijver is a sidebar shell next to LeopardWM, modelled on the Pond shell for niri. It reads `lwm query workspaces` and `lwm subscribe --events workspace,focused_window,layout,workspace_state`, and drives LeopardWM through the CLI. Two niri IPC actions it relies on have no LeopardWM equivalent yet.

---

## 1. Focus a specific window: `lwm focus-window <hwnd>`

**What:** focus the managed window with this HWND (as reported in `query workspaces` / `subscribe` records). Switch to its workspace and scroll its column into view first if needed.

**Why:** a shell, launcher or notification center that shows windows (Vijver's workspace minimap, "focus the app that sent this notification") needs to jump to a window it didn't create. niri has `focus-window --id`.

**Today's workaround:** `lwm workspace N`, wait about 60 ms, then `SetForegroundWindow(hwnd)`, with a synthetic Alt tap when Windows' foreground lock refuses. That relies on `track_focus_changes`, races the workspace switch, and leaves the viewport scroll to LeopardWM's reaction to the foreground change.

## 2. Move a specific window: `lwm move-window-to-workspace <hwnd> <N>` (and optionally `--column <index>`)

**What:** move the managed window with this HWND to workspace N (optionally at a column position) without focusing it first.

**Why:** drag-and-drop in a minimap (Pond drags windows between workspaces and reorders them). The existing `move-to-workspace` only acts on the focused window, so a drag has to steal focus, move, and then try to restore focus. niri has `move-window-to-workspace --window-id`.

## 3. Reorder workspaces: `lwm move-workspace <from> <to>` (optionally `--monitor`)

**What:** move workspace N to position M, shifting the ones in between, with its windows, column layout and name travelling with it (niri: `move-workspace-to-index`).

**Why:** Pond's minimap lets you drag a whole workspace up or down by its number. Today a client can only emulate it by moving every window of every affected workspace one at a time (each one focused first), which takes seconds, visibly shuffles windows, splits stacked/tabbed columns, and leaves the `[workspaces] names` in config.toml attached to the old positions. Vijver's window drag-and-drop works with today's CLI; workspace reordering is on hold until this exists.

## 4. Nice to have

- A stable window `id` in the subscribe stream next to `hwnd` (HWNDs are reused by Windows).
