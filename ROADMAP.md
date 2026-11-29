# Roadmap

Vijver started as a faithful Windows port of Butterfly Pond's shell, first in Tauri and since November 2026 as a native Rust app on NSH ([docs/history.md](docs/history.md)). It's a **Pond-inspired Windows shell**: Pond's look and feel are the starting point, but Vijver differs where Windows, LeopardWM or its own goals call for it.

Status markers: **next** (being worked on or up next), **planned**, **idea** (worth exploring, not committed to), **blocked** (waiting on something outside Vijver).

## Done so far

The shell: sidebar on every screen (or the main one) with clock/calendar/battery, LeopardWM minimap with window drag-and-drop, media, notifications (card, center, toasts), installs and updates via winget, screenshot preview, Wi-Fi/Sound/Bluetooth panels, volume/brightness/keyboard feedback, launcher, settings overlay, config file with live reload, IPC, a log file. Themes: format 2 with semantic tokens, font and shape tokens, glass and solid, light themes, five bundled themes (Unthemed as the default and base, Light and Dark close to Windows 11, Sepia, Grayscale; Pond's glass themes moved to `examples/themes`), following Windows light/dark with a theme per mode, the Windows accent colour as a theme colour (`"windows"`, used by Light and Dark), 34 per-element tokens for styling single parts, a suggested wallpaper per theme (an image or a rendered gradient), a theme editor with font suggestions, undo/redo, a contrast warning and a palette filled in from seed colours; glass cards blur the windows behind them, or Pond's blurred wallpaper. Widgets: shortcuts, stopwatch and timer, system monitor, weather, Docker, Claude Code (with hooks for exact states), per-widget settings, top and bottom stacks; third-party widgets in TSX with permissions, programs and backends, installs from a .zip, removal and update checks, live reload of a widget (its card and backend) when its files change. Launcher: an action panel per result (Ctrl+K or a right click: run as administrator, open file location, pin to Shortcuts, remove from recent, hide, uninstall). Network rates on the Wi-Fi button's hover. Settings: Appearance and Sidebar as two cards; Sidebar is the widget manager (two columns: which screens and the widgets in each stack in order; a searchable list of widgets to add; and a page per widget with its place, permissions and settings), with the sidebar above the blur as a live preview on it and on Appearance. Escape, the corner button and a click outside all go back one level; sub-pages show a breadcrumb. Sidebar profiles (layouts: which widgets, where, in what order), switched from a Profiles widget, the overlay's left edge, Settings → Sidebar, the launcher or IPC. Notifications: ignoring chosen apps (no card, toast or count), toasts that stay while hovered. Details per part: [docs/rust-experiment.md](docs/rust-experiment.md).

## Next

- **next**: Hands-on checks still open: Bluetooth pairing with a real device, a successful widget update download.

## Identity

- **idea**: Work out what makes Vijver its own shell rather than a Pond port: where it should look or behave differently, and what that means for its name, icons, bundled themes and defaults.

## Themes

- **planned**: An online theme editor and marketplace: make, preview, share and install themes in the browser, with one-click install into Vijver. LLM-friendly by design, so someone can hand their AI of choice a URL and get a theme back: a page that documents the format and tokens in plain text, a JSON schema, and themes as plain JSON at stable URLs. Needs the landing/docs site (Distribution) first, or alongside.

## Widgets

- **planned**: System monitor: a click opens Task Manager, as a widget setting (what a click does: nothing, or Task Manager).
- **planned**: Workspaces (the minimap): hovering a workspace shows all its windows, not just the three app icons it has room for, like LeopardWM's workspace overview; maybe a larger overview from there, to see every workspace's windows at once.
- **idea**: More widgets: calendar agenda (upcoming events), quick toggles (Wi-Fi, Bluetooth, Do Not Disturb, night light).
- **idea**: More `vijver/ui` components for third-party widgets (rows, toggles, lists), and more TSX examples (a containers widget, a backend example).

## Shell

- **idea**: Switch the sidebar profile with the active LeopardWM workspace.
- **idea**: Brightness for external monitors (DDC/CI); only the built-in panel is supported now. The UX needs thought first: a first pass could set only the monitor whose sidebar opened the slider, or open a slider on every monitor that each controls its own screen.

## Launcher

- **planned**: File search (Windows Search index or Everything).
- **idea**: Extensions.

## Distribution

Builds are meant to ship as GitHub releases so others can use Vijver.

- **planned**: Release builds on GitHub.
- **planned**: A landing page and docs site: what Vijver is, screenshots, download, and the user docs (config, themes, widgets, IPC) that now live in `docs/`. Home for the online theme editor (Themes).
- **planned**: Updates for Vijver itself, checking the GitHub releases.
- **planned**: An installer with a signed sparse package, so notifications work without Developer Mode and the identity script. Without signing the releases still run, but Windows SmartScreen warns on first launch and the notification features need the manual setup.
- **planned**: Pick a licence for Vijver's own code (the Pond-derived design, icons and palettes stay BSD-3-Clause, see `third_party/pond-interface/LICENSE`).
- **idea**: A smaller exe (NSH features off, `opt-level = "s"`, widgets compiled at install time instead of shipping the bundler).
- **idea**: Get the NSH patches (`native/patches/`) upstream, so Vijver builds against NSH as released.

## Blocked on LeopardWM

Drafted requests: [docs/leopardwm-requests.md](docs/leopardwm-requests.md).

- **blocked**: Reorder workspaces in the minimap (needs `move-workspace`).
- **blocked**: Live window drag preview and moves without focus hops (need focus/move by HWND).
- **blocked**: A "launch app" binding in LeopardWM for things like Pond's Super+Enter terminal.

## Dismissed

Considered and dropped, so they don't come back by accident:

- Installing a widget by dropping its .zip on the sidebar or Settings: *Install from .zip…* covers it, and dropping is error-prone.
- Built-in widgets on the widget API: each TSX widget runs in its own sandboxed view, while the built-in Rust cards cost next to nothing.
- Jumping to the exact Claude desktop session: the Claude app has no link for it. Worth another look if it gets one.
- Enterprise Wi-Fi, "add a network" and connecting classic Bluetooth devices inside Vijver: Windows Settings handles these.
- Clipboard history (in the launcher or as a widget): PowerToys covers it.

## Known Windows limitations

Not planned unless Windows offers a clean way:

- Windows still shows its own notification banners and volume/brightness flyout next to Vijver's (turn banners off per app, or use Do Not Disturb).
- A notification's own click action (reply, open a specific chat) can't be invoked from a listener; activating focuses or opens the app instead.
