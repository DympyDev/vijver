# Roadmap

Vijver started as a faithful Windows port of Butterfly Pond's shell (the history is in [docs/port-log.md](docs/port-log.md)). From here on it's a **Pond-inspired Windows shell**: Pond's look and feel stay the starting point, but Vijver is free to differ where Windows, LeopardWM or its own goals call for it.

Status markers: **next** (being worked on or up next), **planned**, **idea** (worth exploring, not committed to), **blocked** (waiting on something outside Vijver).

## Themes

Pond's themes only restyle popups, panels and the settings overlay: every glass theme (Daylight, Hazel, Wisteria, North) shares the same sidebar. Vijver's themes are consistent across every surface.

- **done**: Own theme format ([docs/themes.md](docs/themes.md)): format 1 with `style`, `extends` and a description; one token set for every surface, anything a theme leaves out falls back to Daylight; bundled themes maintained by hand (the Pond importer is gone, 19 unused Pond tokens pruned).
- **done**: Hazel, Wisteria and North tint the sidebar (cards, outlines, dividers, buttons, minimap, notification preview) and have their own accent, instead of sharing Daylight's.
- **done**: Theme picker as a grid in Settings → Appearance: a live preview per theme drawn with its own tokens over your wallpaper, bundled and user themes side by side, an "Add a theme" tile that opens the themes folder.
- **done**: Theme editor in Settings → Appearance ([docs/themes.md](docs/themes.md)): customize a bundled theme, edit or delete your own, or start a new one; every token grouped and searchable, with colour swatches and opacity; changes show across the whole shell until you save or leave; saves only what you changed; copy and paste themes as JSON.
- **done**: Theme format 2: about two dozen semantic tokens (base, cards for everything in the sidebar, panels for everything that pops up, overlay, controls) from which every per-element token is derived, so new features follow every theme without new tokens. Per-element tokens stay available as overrides (the editor's Advanced section). Shape tokens: card and panel corner radius (popup windows follow as far as DWM allows: 0, 4 or 8 px) and control roundness (square to round toggles, sliders, buttons, minimap icons). Bundled themes rebuilt on it.
- **done**: Font tokens (`font`, `font-display`, `font-clock`): any installed or bundled typeface per role; the editor suggests installed fonts (DirectWrite) and shows a sample.
- **done**: Glass cards are the theme's card colour at its own opacity over the windows behind, with a sheen; Pond's blurred wallpaper behind them is an option (`card-backdrop`, with `card-blur` and `card-saturation`). The sidebar window is cut to the card shapes, so every gap and margin around the cards passes clicks through to the windows behind.
- **planned**: Editor extras: undo, a contrast warning for text on its background, and a few seed colours that fill in the rest of a palette.
- **done**: Status colours as tokens (`status-good`, `-warning`, `-caution`, `-danger`, `-special`) for battery, power modes, session buttons, toggles, widget states and the update badge, with per-element overrides.
- **done**: Light themes: a theme with a light panel fill gets light shades, a pale overlay, light native controls, inverted illustrations and a light acrylic tint. Bundled light theme: Linen.
- **planned**: More bundled themes.
- **idea**: Theme follows the Windows light/dark setting or the accent colour; per-theme wallpaper suggestions.

## Widgets

- **done**: New widgets ([docs/widgets.md](docs/widgets.md)): Shortcuts (pinned apps in a configurable grid), Stopwatch (stopwatch with a CSV work log, or a countdown timer), System monitor (CPU, memory, GPU, network with sparklines), Weather (Open-Meteo, hourly or daily forecast).
- **done**: Docker (containers via the docker CLI, start/stop, start Docker Desktop) and Claude Code (recent sessions and their state, read from Claude Code's session files) widgets.
- **done**: Exact Claude Code states through Claude Code hooks (install/remove from the widget's settings; `vijver.exe hook` records each session's state, including permission prompts).
- **done**: Open a Claude Code session from the card: focus the window hosting it while it runs, bring up the Claude app for desktop sessions, or resume an ended terminal session with `claude --resume`.
- **idea**: Jump to the exact Claude desktop session once the app documents a link for it.
- **idea**: More widgets: calendar agenda (upcoming events), quick toggles (Wi-Fi, Bluetooth, Do Not Disturb, night light), clipboard history.
- **done**: Per-widget configuration ([docs/widgets.md](docs/widgets.md)). Each widget declares its settings with defaults (`src/lib/cards/widgets.ts`); Settings → Appearance → Sidebar has a section per widget with show/hide, order and its settings; values live in `config.toml` under `[widgets.<name>]`. First settings: clock hours and battery, workspaces spare row and minimum rows, media hide delay, notification app icons, how long finished installs stay.
- **done**: Widget layout: a top and a bottom stack (`[sidebar] cards` and `bottom`), and per widget whether it stays or folds away while the sidebar is collapsed (`hide_collapsed`).
- **done**: Third-party widgets, phase 1 ([docs/widget-api.md](docs/widget-api.md)): folders with a `widget.json` in `%APPDATA%\vijver\widgets`, picked up live; each runs in a sandboxed iframe (no Tauri IPC) and talks to its card through a small SDK: theme variables, settings from the manifest, automatic height, badge and icon when collapsed, per-widget storage, `open` with a manifest permission. Example: `examples/widgets/counter`.
- **done**: Third-party widgets, phase 2 (API 2): `vijver.fetch` to declared https hosts and `vijver.exec` for allowlisted programs, both only after you allow the widget's exact permissions in Settings. Example: `examples/widgets/containers`, Docker on the public API.
- **idea**: Replace the built-in Docker widget with the Containers example once it covers everything (Start Docker Desktop needs an `exec` path).
- **done**: Third-party widgets, phase 3 (API 3): backends, helper programs Vijver keeps running while a widget is shown (JSON lines over stdin/stdout: state, requests, settings, logs), restarted on crashes with back-off and on every change to the widget's files, killed with Vijver through a job object; `vijver.log`. Example: `examples/widgets/ping` (PowerShell).
- **done**: Install widgets from a .zip in Settings (unpacked and checked in a staging folder first, shown with its permissions before installing; updates keep settings and data and put the old version back if installing fails) and remove them to the Recycle Bin.
- **done**: Widget update checks (`updates` in widget.json names a small JSON file with the newest version and its .zip; checked daily and on demand, updated through the normal install overview) and installing by dropping a .zip on the sidebar or Settings.
- **idea**: Built-in widgets on the widget API (Docker first, then maybe Claude Code with a backend).
- **done**: Keyboard input in the sidebar: while a text field (the Stopwatch label, a widget's field) has focus the sidebar takes focus, and hands it back to the window you came from afterwards.

## Shell

- **done**: Sidebars follow the screens: plugging a screen in gives it a sidebar, unplugging removes its sidebar (Windows used to move it onto another screen), and `[sidebar] screens = "all" | "primary"` (Settings → Appearance → Sidebar, *Show on*) limits them to the main screen.
- **planned**: Wi-Fi hover in the bottom controls shows upload/download rates (Pond does; not ported).
- **planned**: Fewer always-alive windows (e.g. toast and feedback in one window) to cut WebView2 memory (about 410–480 MB private today, mostly GPU and browser processes).
- **idea**: Brightness for external monitors (DDC/CI); only the built-in panel is supported now.
- **idea**: Wi-Fi: enterprise networks and "add a network" in Vijver instead of Windows Settings; connecting classic Bluetooth devices without Windows Settings.

## Launcher

- **planned**: File search (Windows Search index or Everything).
- **planned**: Action panel per result (open, open folder, run as admin, uninstall…).
- **idea**: Clipboard history, extensions.

## Distribution

- **planned**: Installer with a signed sparse package, so notifications work without Developer Mode and `pnpm identity`.
- **planned**: Updates for Vijver itself.
- **planned**: Pick a licence for Vijver's own code (the Pond-derived design, icons and palettes stay BSD-3-Clause, see `third_party/pond-interface/LICENSE`).

## Blocked on LeopardWM

Drafted requests: [docs/leopardwm-requests.md](docs/leopardwm-requests.md).

- **blocked**: Reorder workspaces in the minimap (needs `move-workspace`).
- **blocked**: Live window drag preview and moves without focus hops (need focus/move by HWND).
- **blocked**: A "launch app" binding in LeopardWM for things like Pond's Super+Enter terminal.

## Known Windows limitations

Not planned unless Windows offers a clean way:

- Windows still shows its own notification banners and volume/brightness flyout next to Vijver's (turn banners off per app, or use Do Not Disturb).
- A notification's own click action (reply, open a specific chat) can't be invoked from a listener; activating focuses or opens the app instead.
- Glass cards can't blur the windows behind the sidebar (only the optional wallpaper backdrop is blurred): Windows' blur ignores the card-shaped window region and turns opaque on unfocused windows ([docs/themes.md](docs/themes.md)).

## Shipped

The port (phases 0 to 7, plus fixes after the first full test): sidebar with clock/calendar/battery, LeopardWM minimap with window drag-and-drop, media, notifications (card, center, toasts), installs and updates via winget, screenshot preview, Wi-Fi/Sound/Bluetooth panels, volume/brightness/keyboard feedback, launcher, settings overlay with Appearance/System/Information, config file with live reload, themes and `user.css`, IPC. Details per phase: [docs/port-log.md](docs/port-log.md).
