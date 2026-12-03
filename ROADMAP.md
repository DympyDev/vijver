# Roadmap

Vijver started as a faithful Windows port of Butterfly Pond's shell, first in Tauri and since November 2026 as a native Rust app on NSH ([docs/history.md](docs/history.md)). It's a **Pond-inspired Windows shell**: Pond's look and feel are the starting point, but Vijver differs where Windows, LeopardWM or its own goals call for it.

Status markers: **next** (being worked on or up next), **planned**, **idea** (worth exploring, not committed to), **blocked** (waiting on something outside Vijver).

## Done so far

The shell: sidebar on every screen (or the main one) with clock/calendar/battery, LeopardWM minimap with window drag-and-drop, media, notifications (card, center, toasts), installs and updates via winget, screenshot preview, Wi-Fi/Sound/Bluetooth panels, volume/brightness/keyboard feedback, launcher, settings overlay, config file with live reload, IPC, a log file. Themes: format 2 with semantic tokens, font and shape tokens, glass and solid, light themes, five bundled themes (Unthemed as the default and base, Light and Dark close to Windows 11, Sepia, Grayscale; Pond's glass themes moved to `examples/themes`), following Windows light/dark with a theme per mode, the Windows accent colour as a theme colour (`"windows"`, used by Light and Dark), 34 per-element tokens for styling single parts, a suggested wallpaper per theme (an image or a rendered gradient), a theme editor with font suggestions, undo/redo, a contrast warning and a palette filled in from seed colours; glass cards blur the windows behind them, or Pond's blurred wallpaper. Widgets: shortcuts, stopwatch and timer, system monitor, weather, quick toggles, Docker, Claude Code (with hooks for exact states), per-widget settings, top and bottom stacks; third-party widgets in TSX with permissions, programs and backends, installs from a .zip, removal and update checks, live reload of a widget (its card and backend) when its files change. Launcher: an action panel per result (Ctrl+K or a right click: run as administrator, open file location, pin to Shortcuts, remove from recent, hide, uninstall); file search (Everything, or Windows' search index). Network rates on the Wi-Fi button's hover. Settings: Appearance and Sidebar as two cards; Sidebar is the widget manager (two columns: which screens and the widgets in each stack in order; a searchable list of widgets to add; and a page per widget with its place, permissions and settings), with the sidebar above the blur as a live preview on it and on Appearance. Escape, the corner button and a click outside all go back one level; sub-pages show a breadcrumb. Sidebar profiles (layouts: which widgets, where, in what order), switched from a Profiles widget, the overlay's left edge, Settings → Sidebar, the launcher or IPC, or by the workspace they're linked to. The minimap's hover peek with every window on a workspace; Task Manager on a click of the system monitor. Notifications: ignoring chosen apps (no card, toast or count), toasts that stay while hovered. Icons: Phosphor in six weights, picked by the theme (`icon-weight`). MIT licence for Vijver's own code; a release workflow that builds, tests and publishes a zip (exe, sparse package, identity script, licences) on a version tag; semantic versions, a CHANGELOG and a release script; updates for Vijver itself from the GitHub releases (Settings → Information), with a notification once it has restarted. Released: 0.1.0, 0.2.0 and 0.3.0 (the first real self-update, 0.1.0 to 0.2.0, worked). Window managers through adapters: LeopardWM, GlazeWM, komorebi, or Windows' virtual desktops when none runs (Auto, or picked in Settings → System); the minimap and peek work with each, and drag where the WM can move windows. Details per part: [docs/rust-experiment.md](docs/rust-experiment.md).

## Next

- **next**: Hands-on checks still open: a successful widget update download; launcher file search with Everything running (only the Windows index was tried); the quick toggles for airplane mode, Wi-Fi and the mobile hotspot (their states read right, but switching them was left untried, as it cuts the network).

## Identity

Decided in November 2026: the name stays Vijver. It's for tech-savvy Windows users, people who would replace their taskbar; LeopardWM is the main integration but not a requirement (GlazeWM, komorebi and Windows desktops work too). The look is Vijver's own: the theme system as it is, with Unthemed as the default and Pond's look as a theme. The icons are Phosphor (MIT), in the weight the theme picks (done).

- **next**: Hands-on checks for the window-manager adapters: GlazeWM and komorebi against a real install (both are built from their source-documented formats and unit-tested, but never run against the WM), and switching or starting a desktop on Windows desktops.
- **planned**: Guidelines and an SDK for widget authors: a guidelines page on the docs site (spacing, tokens, states, the collapsed sidebar, do's and don'ts), an npm package with the `vijver/ui` types and components, a `create-vijver-widget` template, and a dev command that live-reloads a widget into Vijver.
- **planned** (with the SDK): Widget commands from the command line under one namespace, `vijver ipc widget <widget-id> <command> [args]`, open to third-party widgets too (a widget declares its commands in `widget.json` and hears them through `host.on("command", …)`). The built-in widgets' commands (`stopwatch`, `timer`, `toggle`) move there, with the old forms kept as aliases for a while.

## Themes

- **planned**: An online theme editor and marketplace: make, preview, share and install themes in the browser, with one-click install into Vijver. LLM-friendly by design, so someone can hand their AI of choice a URL and get a theme back: a page that documents the format and tokens in plain text, a JSON schema, and themes as plain JSON at stable URLs. Needs the landing/docs site (Distribution) first, or alongside.

## Widgets

- **idea**: Workspaces (the minimap): a larger overview from the hover peek, to see every workspace's windows at once (with live thumbnails, as LeopardWM's overview).
- **idea**: More widgets: calendar agenda (upcoming events).
- **idea**: More `vijver/ui` components for third-party widgets (rows, toggles, lists), and more TSX examples (a containers widget, a backend example).

## Shell

- **idea**: Brightness for external monitors (DDC/CI); only the built-in panel is supported now. The UX needs thought first: a first pass could set only the monitor whose sidebar opened the slider, or open a slider on every monitor that each controls its own screen.

## Launcher

- **idea**: Extensions.

## Distribution

Builds are meant to ship as GitHub releases so others can use Vijver.

- **next**: The landing page and docs site at vijver-shell.app (Astro + Starlight in `site/`, deployed by GitHub Pages): built, waiting for the domain's DNS and Pages to be switched on. Home for the widget guidelines and the online theme editor next.
- **planned** (after the unsigned releases): An installer with a signed sparse package, so notifications work without Developer Mode and the identity script. Without signing the releases still run, but Windows SmartScreen warns on first launch and the notification features need the manual setup.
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
