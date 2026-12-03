# Vijver

A Pond-inspired desktop shell for Windows 11, for people who would replace their taskbar. It works with LeopardWM (a niri-style scrolling tiler), GlazeWM or komorebi, or on its own with Windows' virtual desktops. *Vijver* is Dutch for pond.

Vijver started as a port of [Butterfly Pond](https://github.com/bflycomputer/pond-interface)'s Quickshell shell and keeps its look and motion, but it's built for Windows: Windows' own notifications, audio, Wi-Fi, Bluetooth, power modes, winget and Start-menu apps. It's one native Rust process on [NSH](https://nsh.dev) (Win32, Direct2D, DirectWrite), about 140 MB of memory and next to no CPU at idle. It began as a Tauri app; why it moved is in [docs/history.md](docs/history.md).

## What's in it

**Sidebar** (reserves the left edge of every screen, collapses to a slim column, windows scroll in behind it):
- clock with calendar and battery/power-mode popups
- workspace minimap with app icons, for LeopardWM, GlazeWM, komorebi or Windows desktops; rest on a workspace to see all its windows, drag a window to another workspace or position (not on Windows desktops)
- media player for whatever is playing (Spotify, browsers, …)
- notifications from Windows' notification center: count, latest senders, inline preview, a notification center, toasts (they stay while hovered); "Ignore app" on a notification leaves that app out of Vijver (Settings → System lists them)
- installs and app updates (winget): the updates badge in Settings opens a list of the apps with an update, to tick the ones to update; screenshot preview
- shortcuts, stopwatch and timer, system monitor, weather, quick toggles (Wi-Fi, Bluetooth, airplane mode, Do Not Disturb, night light, dark mode, keep awake…), Docker and Claude Code widgets ([docs/widgets.md](docs/widgets.md)); sidebar profiles (which widgets, where, in what order) with a Profiles widget to switch
- third-party widgets in TSX, sandboxed ([docs/widget-api.md](docs/widget-api.md))
- Wi-Fi, Sound and Bluetooth panels (resting on the network button shows download and upload rates); volume, brightness and keyboard-layout indicators

**Launcher** (Alt+Space): Start-menu apps with fuzzy search and recents, calculator, lock/sleep/restart/shut down, themes, web search. Ctrl+K (or a right click) opens a result's actions: run as administrator (Ctrl+Shift+Enter), open file location, add to the Shortcuts widget, remove from recent (Ctrl+Del), hide (Ctrl+H; a search still finds it under Hidden, unhide it there or in Settings → System), uninstall. **Files**: from three letters on, files and folders show below the apps (start with `/` for files only), from Everything when it runs (every drive, instant) or else Windows' search index (the folders Windows indexes: your user folders by default, more in Windows Settings → Privacy & security → Searching Windows). AppData, `node_modules`, hidden dot folders and Windows' own folder are left out. Their actions: open file location, copy path, Open with.

**Settings** (the sidebar's settings button): theme picker and editor ([docs/themes.md](docs/themes.md)), the widget manager (which widgets, in which stack and order, a search to add more, a page per widget with its settings), brightness, Vijver's options, system information, session buttons, app updates.

What's next is in [ROADMAP.md](ROADMAP.md).

## Run it

Needs Windows 11. A tiling window manager is optional: Vijver uses LeopardWM, GlazeWM or komorebi when one runs, and Windows' own virtual desktops otherwise (Settings → System → Window manager).

Download the zip from the latest GitHub release, unzip it anywhere and start `vijver-rs.exe`, one self-contained exe that runs from any folder (or build it, below). To start it at sign-in, turn on **Settings → System → Start with Windows**. Releases aren't signed yet, so on first launch Windows SmartScreen may say it protected your PC: *More info*, then *Run anyway*.

Reading notifications needs package identity (Windows only lets packaged apps read the notification center). With Developer Mode on, register Vijver's sparse package once against the folder you run it from, then restart it:

```powershell
pwsh .\identity.ps1                         # in an unzipped release (-Remove undoes it)
pwsh native/scripts/identity.ps1 -Release   # in the repo: against target\release (no flag: target\debug)
```

## Releases

Versions follow [semantic versioning](https://semver.org), below 1.0 for now: a minor version (0.2.0) brings features and may change config or behaviour, a patch version (0.2.1) only fixes, and a `-` makes a pre-release (`0.3.0-beta.1`). What changed goes under *Unreleased* in [CHANGELOG.md](CHANGELOG.md) as it's made. To cut a release:

```powershell
pwsh native/scripts/release.ps1 0.2.0   # version in Cargo.toml, Cargo.lock and the package manifest, CHANGELOG, commit, tag v0.2.0
git push
git push origin v0.2.0
```

The script pushes nothing. The pushed tag starts `.github/workflows/release.yml` on GitHub's Windows runners: it checks the tag against `native/Cargo.toml`, runs the tests, builds the release exe and packs it with `native/scripts/package.ps1` into `vijver-<version>-windows-x64.zip` (the exe, the sparse package and `identity.ps1`, a read-me and the licences) plus a `.sha256`. The release's notes are the version's CHANGELOG section followed by `.github/release-notes.md`. Run by hand (Actions → Release → Run workflow), it builds without releasing and keeps the zip as a workflow artifact. `pwsh native/scripts/package.ps1` packs a local release build the same way, into `dist\`.

Vijver updates itself from these releases: it checks GitHub shortly after starting and every six hours, shows a new version on Settings → Information (and an *Update* badge on its card), and with *Update* downloads the zip, checks it against the `.sha256`, swaps in the new exe and restarts, then says so with a notification that opens the release's notes. A build run from a Cargo `target` folder only checks; it updates with git and cargo. `[updates] check = false` turns checking off, `prerelease = true` offers pre-releases.

## Build

Needs Rust (MSVC toolchain + VS Build Tools with the C++ workload) and LLVM for QuickJS (`winget install LLVM.LLVM`).

```powershell
cd native
pwsh scripts/nsh.ps1                                   # once: NSH at the pinned rev + patches\ in .nsh\
$env:LIBCLANG_PATH = "C:\Program Files\LLVM\bin"
cargo run                                              # debug, logs in the terminal
cargo build --release                                  # target\release\vijver-rs.exe (takes several minutes)
```

Windows locks a running `vijver-rs.exe`, so a rebuild can't replace it: quit Vijver first with `vijver-rs ipc app quit`. More for development (test switches, the code layout): [native/README.md](native/README.md).

## Configure

Everything lives in `%APPDATA%\vijver` and applies as soon as you save. The Settings overlay edits the same files.

| File | What |
|---|---|
| `config.toml` | theme, window manager (`window_manager`: `"auto"`, `"leopardwm"`, `"glazewm"`, `"komorebi"` or `"windows"`), sidebar widgets and order, per-widget settings ([docs/widgets.md](docs/widgets.md)), launcher hotkey, web-search URL and hidden apps, notification toasts and ignored apps, feedback indicators, autostart, update checks (`[updates] check`, `prerelease`) (created with comments on first run) |
| `themes\*.json` | your own themes, e.g. `{ "format": 2, "label": "Mine", "extends": "sepia", "tokens": { "accent": "#FFB86C" } }` ([docs/themes.md](docs/themes.md)) |
| `widgets\<folder>\` | third-party widgets ([docs/widget-api.md](docs/widget-api.md)); `widget-consent.json` holds what you allowed them, `widget-data\` their storage |
| `launcher-history.json` | launch counts used to rank the launcher (safe to delete) |

Bundled themes: `unthemed` (default, solid), `light` and `dark` (close to Windows 11, glass), `sepia` and `grayscale`; more to copy in `examples/themes`. The log is `%LOCALAPPDATA%\vijver\logs\vijver-native.log`.

## Control it from outside

A second `vijver-rs.exe` hands its arguments to the running one, so these work from scripts, hotkey tools or LeopardWM:

```text
vijver-rs ipc sidebar toggle|expand|collapse
vijver-rs ipc panel calendar|battery|audio|wifi|bluetooth|notifications
vijver-rs ipc settings toggle|close|open [appearance|sidebar|system|information|updates|theme-editor]
vijver-rs ipc launcher toggle|show|hide
vijver-rs ipc volume increase|decrease|muteOutput|muteInput
vijver-rs ipc media playPause|next|previous
vijver-rs ipc feedback volume|brightness|keyboard
vijver-rs ipc stopwatch toggle|reset|label <text>
vijver-rs ipc timer start [minutes]|cancel
vijver-rs ipc notifications clear
vijver-rs ipc toggle wifi|bluetooth|mobile|airplane|hotspot|dnd|night_light|dark_mode|keep_awake|mute|mic_mute [on|off]
vijver-rs ipc installs update <id> <name> installing|installed|failed <percent -1..100> [message]
vijver-rs ipc updates check|start [id …]
vijver-rs ipc theme set <id>
vijver-rs ipc profile set <name>|next|previous
vijver-rs ipc config reload
vijver-rs ipc app quit
```

## Project layout

```
native/            the app (one Rust crate): src/ (app, cards, popups, launcher, settings, services, widgets),
                   themes/ (bundled themes), assets/ (icons, fonts), patches/ (NSH patches), package/ (sparse
                   package), scripts/ (NSH checkout, identity); details in native/README.md
examples/widgets/  a third-party widget in TSX (Counter)
docs/              themes, widgets, widget API, history, the native port log, LeopardWM requests
```

## Licence

Vijver's own code is MIT ([LICENSE](LICENSE)). The parts below keep their own licences.

## Credits

Design, motion and colour schemes come from [pond-interface](https://github.com/bflycomputer/pond-interface) © Butterfly Interaction Inc., BSD-3-Clause ([third_party/pond-interface/LICENSE](third_party/pond-interface/LICENSE)). Vijver is not affiliated with or endorsed by Butterfly. Icons: [Phosphor](https://phosphoricons.com) (MIT, [native/assets/icons/LICENSE](native/assets/icons/LICENSE)). Fonts: Onest, Instrument Serif and Advent Pro (SIL OFL, [native/assets/fonts/OFL.txt](native/assets/fonts/OFL.txt)), via Fontsource. Built on [NSH](https://nsh.dev).
