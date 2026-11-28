# Roadmap

Vijver started as a faithful Windows port of Butterfly Pond's shell, first in Tauri and since November 2026 as a native Rust app on NSH ([docs/history.md](docs/history.md)). It's a **Pond-inspired Windows shell**: Pond's look and feel are the starting point, but Vijver differs where Windows, LeopardWM or its own goals call for it.

Status markers: **next** (being worked on or up next), **planned**, **idea** (worth exploring, not committed to), **blocked** (waiting on something outside Vijver).

## Done so far

The shell: sidebar on every screen (or the main one) with clock/calendar/battery, LeopardWM minimap with window drag-and-drop, media, notifications (card, center, toasts), installs and updates via winget, screenshot preview, Wi-Fi/Sound/Bluetooth panels, volume/brightness/keyboard feedback, launcher, settings overlay, config file with live reload, IPC, a log file. Themes: format 2 with semantic tokens, font and shape tokens, glass and solid, light themes, six bundled themes, a theme editor with font suggestions; glass cards blur the windows behind them, or Pond's blurred wallpaper. Widgets: shortcuts, stopwatch and timer, system monitor, weather, Docker, Claude Code (with hooks for exact states), per-widget settings, top and bottom stacks; third-party widgets in TSX with permissions, programs and backends, installs from a .zip, removal and update checks. Details per part: [docs/rust-experiment.md](docs/rust-experiment.md).

## Next

- **next**: Hands-on checks still open: Bluetooth pairing with a real device, a successful widget update download, `ipc notifications clear`, the toast's hover/dismiss/click, Enter on the launcher's calculator, a widget backend's crash back-off.
- **planned**: Install a widget by dropping its .zip on the sidebar or Settings (the Tauri app had it; native has *Install from .zip…* only).
- **planned**: Restart a widget's backend when the widget's files change (the Tauri app did).
- **planned**: Per-element theme tokens: honour them as overrides, or drop them from the format and the editor's Advanced section (the native app draws from the semantic tokens only).

## Themes

- **planned**: Editor extras: undo, a contrast warning for text on its background, and a few seed colours that fill in the rest of a palette.
- **planned**: More bundled themes.
- **idea**: Theme follows the Windows light/dark setting or the accent colour; per-theme wallpaper suggestions.

## Widgets

- **idea**: Jump to the exact Claude desktop session once the app documents a link for it.
- **idea**: More widgets: calendar agenda (upcoming events), quick toggles (Wi-Fi, Bluetooth, Do Not Disturb, night light), clipboard history.
- **idea**: More `vijver/ui` components for third-party widgets (rows, toggles, lists), and more TSX examples (a containers widget, a backend example).
- **idea**: Built-in widgets on the widget API (Docker first).

## Shell

- **planned**: Wi-Fi hover in the bottom controls shows upload/download rates (Pond does).
- **idea**: Brightness for external monitors (DDC/CI); only the built-in panel is supported now.
- **idea**: Wi-Fi: enterprise networks and "add a network" in Vijver instead of Windows Settings; connecting classic Bluetooth devices without Windows Settings.

## Launcher

- **planned**: File search (Windows Search index or Everything).
- **planned**: Action panel per result (open, open folder, run as admin, uninstall…).
- **idea**: Clipboard history, extensions.

## Distribution

- **planned**: Installer with a signed sparse package, so notifications work without Developer Mode and the identity script.
- **planned**: Updates for Vijver itself.
- **planned**: Pick a licence for Vijver's own code (the Pond-derived design, icons and palettes stay BSD-3-Clause, see `third_party/pond-interface/LICENSE`).
- **idea**: A smaller exe (NSH features off, `opt-level = "s"`, widgets compiled at install time instead of shipping the bundler).
- **idea**: Get the NSH patches (`native/patches/`) upstream, so Vijver builds against NSH as released.

## Blocked on LeopardWM

Drafted requests: [docs/leopardwm-requests.md](docs/leopardwm-requests.md).

- **blocked**: Reorder workspaces in the minimap (needs `move-workspace`).
- **blocked**: Live window drag preview and moves without focus hops (need focus/move by HWND).
- **blocked**: A "launch app" binding in LeopardWM for things like Pond's Super+Enter terminal.

## Known Windows limitations

Not planned unless Windows offers a clean way:

- Windows still shows its own notification banners and volume/brightness flyout next to Vijver's (turn banners off per app, or use Do Not Disturb).
- A notification's own click action (reply, open a specific chat) can't be invoked from a listener; activating focuses or opens the app instead.
