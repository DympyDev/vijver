# Vijver

A Pond-inspired desktop shell for Windows 11, for people who would replace their taskbar. It works with LeopardWM (a niri-style scrolling tiler), GlazeWM or komorebi, or on its own with Windows' virtual desktops. *Vijver* is Dutch for pond.

Vijver started as a port of [Butterfly Pond](https://github.com/bflycomputer/pond-interface)'s Quickshell shell and keeps its look and motion, but it's built for Windows: Windows' own notifications, audio, Wi-Fi, Bluetooth, power modes, winget and Start-menu apps. It's one native Rust process on [NSH](https://nsh.dev) (Win32, Direct2D, DirectWrite), about 140 MB of memory and next to no CPU at idle. It began as a Tauri app; why it moved is in [docs/history.md](docs/history.md).

**Docs: [vijver-shell.app](https://vijver-shell.app)**: install, the sidebar and launcher, widgets, themes, window managers, configuration, the command line and the widget API.

## What's in it

- **Sidebar** on every screen (it reserves the left edge and collapses to a slim column): clock and calendar, battery and power modes, a workspace minimap for LeopardWM, GlazeWM, komorebi or Windows desktops, media, notifications from Windows' notification center, installs and app updates through winget, and widgets: shortcuts, stopwatch and timer, system monitor, weather, quick toggles, sidebar profiles; Claude Code and Docker as [widgets of their own](widgets/) to install when you use them. Third-party widgets in TSX, sandboxed, with [tools to make your own](https://vijver-shell.app/build/make-a-widget/) (`vijver widget new`, `dev`, `pack`).
- **Panels** for Wi-Fi, sound and Bluetooth, and volume, brightness and keyboard-layout indicators.
- **Launcher** (Alt+Space): Start-menu apps, files and folders (Everything or Windows' index), a calculator, session commands, themes and web search, with actions on every result.
- **Themes**: five bundled, following Windows light and dark if you like, a theme editor, an [online one](https://vijver-shell.app/themes/editor/) that installs into Vijver with a link, and a [gallery](https://vijver-shell.app/themes/) of themes to install in one click (or [share yours](gallery/)).
- **Settings** for all of it, writing one `config.toml`; and updates for Vijver itself from the GitHub releases.

What's next is in [ROADMAP.md](ROADMAP.md).

## Run it

For Windows 11 x64, download the per-user MSI or portable ZIP from the [latest release](https://github.com/DympyDev/vijver/releases/latest). Both are unsigned. Compare the SHA-256 hash with the matching `.sha256` file before installing or extracting. Start the MSI copy from Start or open `vijver.exe` in the extracted folder.

Notifications are optional. Quit Vijver, enable Developer Mode, run `pwsh .\identity.ps1` in the folder containing `vijver.exe`, then restart and allow access. Before deleting a portable copy, run `pwsh .\identity.ps1 -Remove`. MSI removal through **Installed apps** attempts to unregister only its own copy.

If the shell won't start, run `.\vijver.exe --safe-mode` from its folder to check settings, restore a backup or export diagnostics. See the [install and recovery guide](https://vijver-shell.app/start/install/) and [widget gallery](https://vijver-shell.app/use/widget-gallery/).

## Releases

Stable builds also package the same files as a per-user MSI with a Start menu shortcut. Windows Installer handles removal and upgrades. To build locally after packing the ZIP, install WiX 5.0.2 with `dotnet tool install wix --version 5.0.2 --tool-path app/target/wix`, then run `pwsh app/scripts/installer.ps1 -Version <version> -Wix app/target/wix/wix.exe`. See [Windows integration tests](docs/windows-testing.md) for verification.

Versions follow [semantic versioning](https://semver.org), below 1.0 for now: a minor version (0.2.0) brings features and may change config or behaviour, a patch version (0.2.1) only fixes, and a `-` makes a pre-release (`0.3.0-beta.1`). What changed goes under *Unreleased* in [CHANGELOG.md](CHANGELOG.md) as it's made. To cut a release:

```powershell
pwsh app/scripts/release.ps1 0.2.0   # version in Cargo.toml, Cargo.lock and the package manifest, CHANGELOG, commit, tag v0.2.0
git push
git push origin v0.2.0
```

The script pushes nothing. The pushed tag starts `.github/workflows/release.yml` on GitHub's Windows runners: it checks the tag against `app/Cargo.toml`, runs the tests, builds the release exe and packs it with `app/scripts/package.ps1` into `vijver-<version>-windows-x64.zip` (the exe, the sparse package and `identity.ps1`, a read-me and the licences) plus a `.sha256`. The release's notes are the version's CHANGELOG section followed by `.github/release-notes.md`. Run by hand (Actions → Release → Run workflow), it builds without releasing and keeps the zip as a workflow artifact. `pwsh app/scripts/package.ps1` packs a local release build the same way, into `dist\`. How Vijver updates itself from these releases: [Updates](https://vijver-shell.app/start/updates/).

## Build

Needs Rust (MSVC toolchain + VS Build Tools with the C++ workload) and LLVM for QuickJS (`winget install LLVM.LLVM`).

```powershell
cd app
pwsh scripts/nsh.ps1                                   # once: nsh-platform-windows + patches\ in .nsh\
$env:LIBCLANG_PATH = "C:\Program Files\LLVM\bin"
cargo run                                              # debug, logs in the terminal
cargo build --release                                  # target\release\vijver.exe (takes several minutes)
```

Windows locks a running `vijver.exe`, so a rebuild can't replace it: quit Vijver first with `vijver ipc app quit`. More for development (test switches, the code layout): [app/README.md](app/README.md).

## Site

The landing page and docs are in `site/` (Astro and Starlight), published to [vijver-shell.app](https://vijver-shell.app) by `.github/workflows/site.yml` on pushes to `main` that change it. Locally: `npm install`, then `npm run dev` in `site/`. User docs go in `site/src/content/docs/`; `docs/` keeps the development notes.

## Project layout

```
app/               the app (one Rust crate): src/ (app, cards, popups, launcher, settings, services, widgets),
                   themes/ (bundled themes), assets/ (icons, fonts), patches/ (NSH patches), package/ (sparse
                   package), scripts/ (NSH checkout, identity); details in app/README.md
examples/widgets/  a third-party widget in TSX (Counter)
widgets/           Vijver's own widgets (Claude Code, Docker), released beside the app
site/              the landing page and docs (Astro + Starlight), at vijver-shell.app
docs/              development notes: history, the native port log, LeopardWM requests
```

## Licence

Vijver's own code is MIT ([LICENSE](LICENSE)). The parts below keep their own licences.

## Credits

Design, motion and colour schemes come from [pond-interface](https://github.com/bflycomputer/pond-interface) © Butterfly Interaction Inc., BSD-3-Clause ([third_party/pond-interface/LICENSE](third_party/pond-interface/LICENSE)). Vijver is not affiliated with or endorsed by Butterfly. Icons: [Phosphor](https://phosphoricons.com) (MIT, [app/assets/icons/LICENSE](app/assets/icons/LICENSE)). Fonts: Onest, Instrument Serif and Advent Pro (SIL OFL, [app/assets/fonts/OFL.txt](app/assets/fonts/OFL.txt)), via Fontsource. Built on [NSH](https://nsh.dev).
