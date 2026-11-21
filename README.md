# Vijver

A Windows port of the [Butterfly Pond](https://github.com/bflycomputer/pond-interface) shell's sidebar, meant to run next to LeopardWM (a niri-style scrolling tiler for Windows). Tauri 2 + Svelte 5 + Rust. *Vijver* is Dutch for pond.

Status: **Phase 7 (all planned phases done)**. The sidebar reserves the left edge and collapses like Pond's. It has:
- the clock, with calendar and battery/power-mode popups
- the LeopardWM workspaces minimap with app icons
- the media player
- notifications (count, latest senders, inline preview, a notification center and toasts)
- installs progress (winget upgrades, or anything reporting over IPC) and a screenshot preview
- Wi-Fi, Sound and Bluetooth panels

**Alt+Space** opens the launcher: apps, calculator, session commands, themes and web search. Volume, brightness and keyboard-layout changes flash Pond-style indicators. The sidebar's Settings button opens Pond's settings overlay: themes, sidebar cards, brightness, Vijver's options, system information and the session buttons. The roadmap and phase notes are in [docs/PLAN.md](docs/PLAN.md); requests for LeopardWM are drafted in [docs/leopardwm-requests.md](docs/leopardwm-requests.md).

## Develop

Needs Rust (MSVC toolchain + VS Build Tools with the C++ workload), Node 24 and pnpm.

```powershell
pnpm install
pnpm tauri dev        # the real shell
pnpm dev              # UI only, in a browser, against an in-memory mock (src/lib/mock.ts)
```

Release binary: `pnpm tauri build --no-bundle` → `src-tauri\target\release\vijver.exe`.

`tauri dev` can't replace a running `vijver.exe` after a Rust change; quit it first with `vijver ipc app quit`.

Notifications need package identity: Windows only lets packaged apps read the notification center. With Developer Mode on, register the sparse package once against the build you run, then restart Vijver:

```powershell
pnpm identity            # against target\debug (pnpm tauri dev)
pnpm identity -Release   # against target\release
pnpm identity -Remove    # undo
```

## Configure

Everything lives in `%APPDATA%\vijver` and is applied as soon as you save. The Settings overlay edits the same files:

| File | What |
|---|---|
| `config.toml` | theme, sidebar cards and order, launcher hotkey and web-search URL, notification toasts, feedback indicators, autostart (created with comments on first run) |
| `launcher-history.json` | launch counts used to rank the launcher (safe to delete) |
| `themes\*.json` | extra themes: `{ "label": "Mine", "extends": "hazel", "tokens": { "accent": "#FFB86C" } }` |
| `user.css` | CSS added to every Vijver window last, so it can override any `--token` or style |

Bundled themes are Pond's: `unthemed`, `daylight` (default), `hazel`, `wisteria`, `north`. Token names are in [src-tauri/themes/daylight.json](src-tauri/themes/daylight.json).

## Control it from outside

Like Pond's `qs ipc call`, a second `vijver.exe` forwards its arguments to the running one:

```text
vijver ipc sidebar toggle|expand|collapse
vijver ipc panel wifi|audio|bluetooth|calendar|battery|notifications
vijver ipc notifications clear
vijver ipc settings toggle|open [appearance|system|information]
vijver ipc installs update <id> <name> installing|installed|failed <percent -1..100> [message]
vijver ipc updates check|start
vijver ipc volume increase|decrease|muteOutput|muteInput
vijver ipc media playPause|next|previous
vijver ipc launcher toggle|show|hide
vijver ipc theme set <id>
vijver ipc config reload
vijver ipc app quit
```

## Layout

```
src-tauri/src/   Rust core: state.rs (service pattern), config.rs, theme.rs, ipc.rs,
                 shell/ (appbar.rs: left-edge AppBar, mod.rs: sidebar windows, popup, launcher, toast, osd, settings),
                 services/ (one file per integration)
src-tauri/package sparse package for identity (scripts/identity.ps1)
src-tauri/themes Pond's themes as JSON (generated: pnpm themes <pond-interface checkout>)
src/windows/     one entry per window type (sidebar, popup, launcher, toast, osd, settings)
src/lib/         bridge + mock, service stores, theme application, motion, ui/, cards/, sidebar/
tools/           port-themes.mjs (QML theme → JSON converter)
spikes/          Phase 0 prototypes (throwaway)
```

## Credits

Design, motion, icons and colour schemes are ported from [pond-interface](https://github.com/bflycomputer/pond-interface) © Butterfly Interaction Inc., BSD-3-Clause ([third_party/pond-interface/LICENSE](third_party/pond-interface/LICENSE)). Vijver is not affiliated with or endorsed by Butterfly. Fonts: Onest, IBM Plex Mono and Instrument Serif (SIL OFL), via Fontsource.
