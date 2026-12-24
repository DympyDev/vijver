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

Add a [changeset](versioning/README.md) with each user-facing change. Run these commands from the repository root with Node.js 24 and npm. Building Vijver itself still uses Rust.

```powershell
npm ci --prefix versioning --ignore-scripts
npm --prefix versioning run changeset
npm --prefix versioning run preview
```

Commit the new Markdown file in `versioning/.changeset/` with the change. Choose a version bump and one of **Added**, **Changed** or **Fixed**. Pull requests show a release preview in the **Release** workflow summary.

A push or merge to `main` combines all pending changesets into one stable release. GitHub Actions updates the [changelog](CHANGELOG.md) and version files, runs the Windows tests, builds the ZIP, MSI and widgets, then commits, tags and publishes the tested build. With no pending changesets it skips the release. Major versions require explicit approval. After a release, run `git pull --ff-only` on a clean local `main` to pick up the release commit.

For a test build, choose **Actions → Release → Run workflow** and leave the approval field empty. See [release setup and recovery](versioning/README.md) and [in-app updates](https://vijver-shell.app/start/updates/).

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
