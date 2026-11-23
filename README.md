# Vijver

A Pond-inspired desktop shell for Windows 11, made to sit next to LeopardWM (a niri-style scrolling tiler for Windows). *Vijver* is Dutch for pond.

Vijver started as a port of [Butterfly Pond](https://github.com/bflycomputer/pond-interface)'s Quickshell shell and keeps its look and motion, but it's built for Windows: Windows' own notifications, audio, Wi-Fi, Bluetooth, power modes, winget and Start-menu apps. Built with Tauri 2, Svelte 5 and Rust.

## What's in it

**Sidebar** (reserves the left edge, collapses to a slim column, windows scroll in behind it):
- clock with calendar and battery/power-mode popups
- LeopardWM workspace minimap with app icons; drag a window to another workspace or position
- media player for whatever is playing (Spotify, browsers, …)
- notifications from Windows' notification center: count, latest senders, inline preview, a notification center, toasts
- installs and app updates (winget), screenshot preview
- Wi-Fi, Sound and Bluetooth panels; volume, brightness and keyboard-layout indicators

**Launcher** (Alt+Space): Start-menu apps with fuzzy search and recents, calculator, lock/sleep/restart/shut down, themes, web search.

**Settings** (the sidebar's settings button): theme picker and editor, sidebar cards and order, brightness, Vijver's options, system information, session buttons, app updates.

What's coming next (a consistent theme system with a grid picker and an editor, more widgets, per-widget settings) is in [ROADMAP.md](ROADMAP.md).

## Run it

Needs Windows 11 and the WebView2 runtime (included with Windows 11). LeopardWM is optional: without it the minimap shows a notice and everything else works.

There's no installer yet; build from source (see below) and start `src-tauri\target\release\vijver.exe`. To start it at sign-in, turn on **Settings → System → Start with Windows** from the release build.

Reading notifications needs package identity (Windows only lets packaged apps read the notification center). With Developer Mode on, register Vijver's sparse package once against the build you run, then restart Vijver:

```powershell
pnpm identity            # against target\debug (pnpm tauri dev)
pnpm identity -Release   # against target\release
pnpm identity -Remove    # undo
```

## Develop

Needs Rust (MSVC toolchain + VS Build Tools with the C++ workload), Node 24 and pnpm.

```powershell
pnpm install
pnpm tauri dev                  # the real shell
pnpm dev                        # UI only, in a browser, against an in-memory mock (src/lib/mock.ts)
pnpm tauri build --no-bundle    # release exe: src-tauri\target\release\vijver.exe
```

Windows locks a running `vijver.exe`, so a rebuild can't replace it: quit Vijver first with `vijver ipc app quit`.

## Configure

Everything lives in `%APPDATA%\vijver` and applies as soon as you save. The Settings overlay edits the same files.

| File | What |
|---|---|
| `config.toml` | theme, sidebar cards and order, per-widget settings (see [docs/widgets.md](docs/widgets.md)), launcher hotkey and web-search URL, notification toasts, feedback indicators, autostart (created with comments on first run) |
| `widgets\<folder>\` | third-party widgets (see [docs/widget-api.md](docs/widget-api.md)) |
| `themes\*.json` | your own themes, e.g. `{ "format": 1, "label": "Mine", "extends": "hazel", "tokens": { "accent": "#FFB86C" } }` (see [docs/themes.md](docs/themes.md)) |
| `user.css` | CSS added to every Vijver window last, so it can override any `--token` or style |
| `launcher-history.json` | launch counts used to rank the launcher (safe to delete) |

Bundled themes: `daylight` (default), `hazel`, `wisteria`, `north` (glass, each with its own sidebar tint and accent) and `unthemed` (solid). Pick one from the grid in **Settings → Appearance**. The theme format and every token are described in [docs/themes.md](docs/themes.md).

## Control it from outside

A second `vijver.exe` forwards its arguments to the running one, so these work from scripts, hotkey tools or LeopardWM:

```text
vijver ipc sidebar toggle|expand|collapse
vijver ipc panel wifi|audio|bluetooth|calendar|battery|notifications
vijver ipc settings toggle|open [appearance|system|information]
vijver ipc launcher toggle|show|hide
vijver ipc volume increase|decrease|muteOutput|muteInput
vijver ipc media playPause|next|previous
vijver ipc notifications clear
vijver ipc installs update <id> <name> installing|installed|failed <percent -1..100> [message]
vijver ipc updates check|start
vijver ipc theme set <id>
vijver ipc config reload
vijver ipc app quit
```

## Project layout

```
src-tauri/src/     Rust core: state.rs (service pattern), config.rs, theme.rs, ipc.rs
  shell/           windows: appbar.rs (left-edge AppBar), sidebar, popup, launcher, toast, osd, settings
  services/        one file per integration (LeopardWM, audio, Wi-Fi, notifications, winget, …)
src-tauri/themes/  bundled themes (JSON)
src-tauri/package/ sparse package that gives Vijver package identity (scripts/identity.ps1)
src/windows/       one entry per window type
src/lib/           bridge + mock, service stores, theme application, motion, ui/, cards/, sidebar/, settings/
docs/              themes.md (theme format), widgets.md (widget settings), port-log.md (how the Pond port was built), leopardwm-requests.md
```

## Credits

Design, motion, icons and colour schemes come from [pond-interface](https://github.com/bflycomputer/pond-interface) © Butterfly Interaction Inc., BSD-3-Clause ([third_party/pond-interface/LICENSE](third_party/pond-interface/LICENSE)). Vijver is not affiliated with or endorsed by Butterfly. Fonts: Onest, IBM Plex Mono and Instrument Serif (SIL OFL), via Fontsource.
