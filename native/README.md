# Vijver native (experiment)

Vijver as one native Rust process on [NSH](https://nsh.dev) (Win32 + Direct2D + DirectWrite, no WebView2), on the
`feature/rust-experiment` branch. The Tauri app in `src-tauri/` and `src/` is untouched and still the real one; this
crate reads the same `%APPDATA%\vijver\config.toml` and themes, so both show the same setup.

What it is, what works and what it measured: [docs/rust-experiment.md](../docs/rust-experiment.md).

## Build and run

Needs what the Tauri app needs (Rust MSVC toolchain, VS Build Tools) plus LLVM for QuickJS
(`winget install LLVM.LLVM`).

```powershell
cd native
pwsh scripts/nsh.ps1                                   # once: NSH at the pinned rev + patches/ in .nsh\
$env:LIBCLANG_PATH = "C:\Program Files\LLVM\bin"
cargo run                                              # debug, logs in the terminal
cargo build --release                                  # target\release\vijver-rs.exe
```

The release build is one self-contained `vijver-rs.exe` (themes, icons and fonts compiled in) that runs from any
folder. Both builds also log to `%LOCALAPPDATA%\vijver\logs\vijver-native.log` (`RUST_LOG` filters, `info` by
default); the repo's example widgets show only in debug builds.

It runs next to the Tauri Vijver (each reserves its own AppBar strip). `VIJVER_START_COLLAPSED=1` starts collapsed;
`VIJVER_OPEN_POPUP=calendar` (or `battery`, `audio`, `wifi`, `bluetooth`) opens that popup once the first sidebar is up;
`VIJVER_LAUNCHER_PRIMARY=1` opens the launcher on the primary screen whichever screen has the focus.
`VIJVER_DRY_MOVES=1` logs minimap drops instead of moving windows.
`VIJVER_SCREENSHOTS_DIR=<folder>` watches that folder for new screenshots instead of the Screenshots one.
`VIJVER_EXTRA_CARDS=docker` adds cards to the top stack in memory only (config.toml, which the Tauri app
shares, isn't written; editing the Sidebar page in Settings meanwhile would save them).

While it runs, a second launch controls it, as `vijver ipc` does the Tauri app:

```powershell
.\target\debug\vijver-rs.exe ipc panel bluetooth   # calendar | battery | audio | wifi | bluetooth | notifications
.\target\debug\vijver-rs.exe ipc sidebar toggle    # expand | collapse
.\target\debug\vijver-rs.exe ipc launcher toggle   # show | hide
.\target\debug\vijver-rs.exe ipc settings toggle   # close | open [appearance | sidebar | system | information | theme-editor]
.\target\debug\vijver-rs.exe ipc theme set north
.\target\debug\vijver-rs.exe ipc config reload             # read config.toml again (it's also watched)
.\target\debug\vijver-rs.exe ipc notifications clear       # clears every Windows notification
.\target\debug\vijver-rs.exe ipc volume increase   # decrease | muteOutput | muteInput
.\target\debug\vijver-rs.exe ipc media playPause   # next | previous
.\target\debug\vijver-rs.exe ipc installs update my-id "My app" installing 40   # installed | failed, -1 for unknown
.\target\debug\vijver-rs.exe ipc updates check            # start
.\target\debug\vijver-rs.exe ipc feedback volume          # brightness | keyboard: flash the indicator
.\target\debug\vijver-rs.exe ipc stopwatch toggle         # reset | label <text>
.\target\debug\vijver-rs.exe ipc timer start 25            # minutes (the widget's length without); cancel
.\target\debug\vijver-rs.exe ipc app quit
```

Notifications need package identity (Windows only lets packaged apps read the Action Center). With Developer Mode
on, register the native app's own sparse package once, then restart `vijver-rs` (it sits next to the Tauri app's
`Vijver` package; `-Remove` undoes it):

```powershell
pwsh scripts/identity.ps1            # against target\debug
pwsh scripts/identity.ps1 -Release   # against target\release
```

## Layout

```
src/main.rs        services start, NSH app with the shell's capabilities, `vijver/ui` registry
src/logging.rs     the log: console and %LOCALAPPDATA%\vijver\logs\vijver-native.log, panics included
src/app.rs         root: a sidebar window per display, card stacks from config.toml, bottom controls, collapse
src/hub.rs         the service pattern: `state::publish` from any thread -> typed signals on the UI thread
src/ui.rs          theme signal, card(), icons, fonts, Pond motion (collapse progress)
src/theme.rs       theme JSON (format 2, same files) -> typed Theme
src/popup.rs       the popup window beside a sidebar (state, placement, focus)
src/popups/        popup contents: calendar, battery, audio (sound), wifi, bluetooth, notifications
src/launcher/      the launcher (Alt+Space): window, items, search and calculator (with tests)
src/settings/     the settings overlay (cards, session buttons, power modes, updates badge) and its pages;
                   widgets.rs is the widget-settings registry, sidebar.rs the Sidebar page,
                   editor.rs the theme editor, derive.rs the token metadata and derive rules
src/toast.rs       the toast beside the collapsed sidebar (new notifications)
src/osd.rs         volume / brightness / keyboard-layout feedback, inline or in a click-through window
src/screenshot.rs  the newest screenshot above the bottom controls (Pond's preview)
src/backdrop.rs    glass cards over the blurred wallpaper (`card-backdrop: "wallpaper"`)
src/ipc.rs         `vijver-rs ipc …` from a second launch (NSH single instance)
src/shell.rs       what the Tauri shell gave the services (open popup, focused sidebar), for any thread
package/, app.manifest, build.rs   the sparse package and the embedded manifest that give identity
src/cards/         clock, workspaces (LeopardWM), media, system monitor, notifications, shortcuts, installs, claude,
                   docker, stopwatch, weather, placeholder
src/services/      copied from src-tauri/src/services with only their Tauri imports swapped; native-only:
                   widget_backend.rs (widget programs and backends), widget_install.rs (installs from a
                   .zip via %LOCALAPPDATA%\vijver\widget-staging-native, removal, update checks)
src/widgets.rs     third-party widgets: compile TSX in-process, run each in a sandboxed AppView (from
                   %APPDATA%\vijver\widgets, widgets-native, then examples; a folder runs natively when
                   it has an index.tsx, HTML-only ones get a "needs a native version" card)
src/widget_ui.rs   `vijver/ui`: Rust components widgets import from TSX
patches/           NSH patches until upstream (Windows AppView `inline_root`, `on_keyboard_focus`)
../examples/native-widgets/counter   the Counter widget in TSX
```
