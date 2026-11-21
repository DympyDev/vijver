# Vijver

A Windows port of the [Butterfly Pond](https://github.com/bflycomputer/pond-interface) shell's sidebar, meant to run next to LeopardWM (a niri-style scrolling tiler for Windows). Tauri 2 + Svelte 5 + Rust. *Vijver* is Dutch for pond.

Status: **Phase 4 (launcher)**. The sidebar reserves the left edge and collapses like Pond's. It has:
- the clock, with calendar and battery/power-mode popups
- the LeopardWM workspaces minimap with app icons
- the media player
- Wi-Fi, Sound and Bluetooth panels

**Alt+Space** opens the launcher: apps, calculator, session commands, themes and web search. Notifications is still a placeholder. The roadmap is in [docs/PLAN.md](docs/PLAN.md).

## Develop

Needs Rust (MSVC toolchain + VS Build Tools with the C++ workload), Node 24 and pnpm.

```powershell
pnpm install
pnpm tauri dev        # the real shell
pnpm dev              # UI only, in a browser, against an in-memory mock (src/lib/mock.ts)
```

Release binary: `pnpm tauri build --no-bundle` → `src-tauri\target\release\vijver.exe`.

## Configure

Everything lives in `%APPDATA%\vijver` and is applied as soon as you save:

| File | What |
|---|---|
| `config.toml` | theme, sidebar cards and order, launcher hotkey and web-search URL, autostart (created with comments on first run) |
| `launcher-history.json` | launch counts used to rank the launcher (safe to delete) |
| `themes\*.json` | extra themes: `{ "label": "Mine", "extends": "hazel", "tokens": { "accent": "#FFB86C" } }` |
| `user.css` | CSS added to every Vijver window last, so it can override any `--token` or style |

Bundled themes are Pond's: `unthemed`, `daylight` (default), `hazel`, `wisteria`, `north`. Token names are in [src-tauri/themes/daylight.json](src-tauri/themes/daylight.json).

## Control it from outside

Like Pond's `qs ipc call`, a second `vijver.exe` forwards its arguments to the running one:

```text
vijver ipc sidebar toggle|expand|collapse
vijver ipc panel wifi|audio|bluetooth|calendar|battery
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
                 shell/ (appbar.rs: left-edge AppBar, mod.rs: sidebar windows, wallpaper.rs)
src-tauri/themes Pond's themes as JSON (generated: pnpm themes <pond-interface checkout>)
src/windows/     one entry per window type (sidebar/)
src/lib/         bridge + mock, service stores, theme application, motion, ui/, cards/, sidebar/
tools/           port-themes.mjs (QML theme → JSON converter)
spikes/          Phase 0 prototypes (throwaway)
```

## Credits

Design, motion, icons and colour schemes are ported from [pond-interface](https://github.com/bflycomputer/pond-interface) © Butterfly Interaction Inc., BSD-3-Clause ([third_party/pond-interface/LICENSE](third_party/pond-interface/LICENSE)). Vijver is not affiliated with or endorsed by Butterfly. Fonts: Onest, IBM Plex Mono and Instrument Serif (SIL OFL), via Fontsource.
