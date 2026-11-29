# Vijver (native)

The app: Vijver as one native Rust process on [NSH](https://nsh.dev) (Win32 + Direct2D + DirectWrite). How to
build and run it is in the [main README](../README.md); this page is for working on it. How it was built, part by
part, with what was checked and measured: [docs/rust-experiment.md](../docs/rust-experiment.md).

## Developing

```powershell
cd native
pwsh scripts/nsh.ps1                                   # once (and after changing the rev or a patch): .nsh\
$env:LIBCLANG_PATH = "C:\Program Files\LLVM\bin"
cargo run                                              # debug, logs in the terminal
cargo test
cargo build --release                                  # target\release\vijver-rs.exe
```

Vijver runs once per user: a second launch hands its command line to the running one (`vijver-rs ipc …`). So to try
a debug build, quit the one you use first (`vijver-rs ipc app quit`) and start it again afterwards. Both builds log
to `%LOCALAPPDATA%\vijver\logs\vijver-native.log` (`RUST_LOG` filters, `info` by default); the repo's example
widgets (`examples/widgets`) show only in debug builds.

To test without touching your own setup, point it at a scratch config: `$env:APPDATA = "<folder>"` before starting
it gives it its own `config.toml`, themes, widgets and consents there.

Test switches: `VIJVER_START_COLLAPSED=1` starts collapsed; `VIJVER_OPEN_POPUP=calendar` (or `battery`, `audio`,
`wifi`, `bluetooth`) opens that popup once the first sidebar is up; `VIJVER_LAUNCHER_PRIMARY=1` opens the launcher on
the primary screen whichever screen has the focus; `VIJVER_DRY_MOVES=1` logs minimap drops instead of moving windows;
`VIJVER_SCREENSHOTS_DIR=<folder>` watches that folder for new screenshots instead of the Screenshots one;
`VIJVER_EXTRA_CARDS=docker` adds cards to the top stack in memory only (config.toml isn't written; editing the
Sidebar page in Settings meanwhile would save them); `NSH_FPS=hidden` logs NSH's frame statistics once a second.

Notifications need package identity: `pwsh scripts/identity.ps1` registers the sparse package (`package/`) against
`target\debug`, `-Release` against `target\release`, `-Remove` undoes it (needs Developer Mode; restart Vijver
afterwards).

## Layout

```
src/main.rs        services start, NSH app with the shell's capabilities, `vijver/ui` registry
src/logging.rs     the log: console and %LOCALAPPDATA%\vijver\logs\vijver-native.log, panics included
src/app.rs         root: a sidebar window per display, card stacks from config.toml, bottom controls, collapse
src/appbar.rs      the sidebar as a Windows AppBar (reserved strip, fullscreen apps, Settings over it)
src/hub.rs         the service pattern: `state::publish` from any thread -> typed signals on the UI thread
src/ui.rs          theme signal, card(), icons, fonts, Pond motion (collapse progress)
src/theme.rs       theme JSON (format 2) -> typed Theme; bundled themes from themes/
src/popup.rs       the popup window beside a sidebar (state, placement, focus)
src/popups/        popup contents: calendar, battery, audio (sound), wifi, bluetooth, notifications
src/launcher/      the launcher (Alt+Space): window, items, search and calculator (with tests)
src/settings/      the settings overlay (cards, session buttons, power modes, updates badge) and its pages;
                   widgets.rs is the widget-settings registry, sidebar.rs the Sidebar page,
                   editor.rs the theme editor, derive.rs the token metadata and derive rules
src/toast.rs       the toast beside the collapsed sidebar (new notifications)
src/osd.rs         volume / brightness / keyboard-layout feedback, inline or in a click-through window
src/screenshot.rs  the newest screenshot above the bottom controls (Pond's preview)
src/backdrop.rs    glass cards over the blurred wallpaper (`card-backdrop: "wallpaper"`)
src/ipc.rs         `vijver-rs ipc …` from a second launch (NSH single instance)
src/shell.rs       shell state the services need from any thread (open popup, focused sidebar, keyboard)
src/cards/         clock, workspaces (the minimap, any window manager), media, system monitor, notifications, shortcuts, installs, claude,
                   docker, stopwatch, weather, placeholder
src/services/      one file per integration (wm/: an adapter per window manager; audio, Wi-Fi, notifications, winget, …); widget_backend.rs
                   (widget programs and backends), widget_install.rs (installs from a .zip via
                   %LOCALAPPDATA%\vijver\widget-staging-native, removal, update checks)
src/widgets.rs     third-party widgets: compile TSX in-process, run each in a sandboxed AppView (from
                   %APPDATA%\vijver\widgets, widgets-native, then examples in debug builds; HTML-only ones get a
                   "needs a native version" card); docs/widget-api.md
src/widget_ui.rs   `vijver/ui`: Rust components widgets import from TSX
themes/            the bundled themes, compiled in
assets/            icons (Phosphor, every weight, generated by scripts/icons.mjs) and the bundled fonts, compiled in
src/icons.rs       the icon table, generated by scripts/icons.mjs
patches/           NSH patches until upstream (Windows AppView `inline_root`, `on_keyboard_focus`)
package/, app.manifest, build.rs   the sparse package and the embedded manifest that give identity
scripts/           nsh.ps1 (the NSH checkout), identity.ps1 (package identity), icons.mjs (icons from @phosphor-icons/core),
                   release.ps1 (cut a release: version, CHANGELOG, commit, tag), package.ps1 (the release zip)
```
