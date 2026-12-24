# Vijver: the app

The app: Vijver as one native Rust process on [NSH](https://nsh.dev) (Win32 + Direct2D + DirectWrite). How to
build and run it is in the [main README](../README.md); this page is for working on it. How it was built, part by
part, with what was checked and measured: [docs/rust-experiment.md](../docs/rust-experiment.md).

## Developing

```powershell
cd app
pwsh scripts/nsh.ps1                                   # once (and after changing NSH's version or a patch): .nsh\
$env:LIBCLANG_PATH = "C:\Program Files\LLVM\bin"
cargo run                                              # debug, logs in the terminal
cargo test
cargo build --release                                  # target\release\vijver.exe
```

Vijver runs once per user: a second launch hands its command line to the running one (`vijver ipc …`). So to try
a debug build, quit the one you use first (`vijver ipc app quit`) and start it again afterwards. Both builds log
to `%LOCALAPPDATA%\vijver\logs\vijver.log` (`RUST_LOG` filters, `info` by default); the repo's example
widgets (`examples/widgets`) show only in debug builds.

To test without touching your own setup, point it at a scratch config: `$env:APPDATA = "<folder>"` before starting
it gives it its own `config.toml`, themes, widgets and consents there.

Test switches: `VIJVER_START_COLLAPSED=1` starts collapsed; `VIJVER_OPEN_POPUP=calendar` (or `battery`, `audio`,
`wifi`, `bluetooth`) opens that popup once the first sidebar is up; `VIJVER_LAUNCHER_PRIMARY=1` opens the launcher on
the primary screen whichever screen has the focus; `VIJVER_DRY_MOVES=1` logs minimap drops instead of moving windows;
`VIJVER_SCREENSHOTS_DIR=<folder>` watches that folder for new screenshots instead of the Screenshots one;
`VIJVER_EXTRA_CARDS=weather` adds cards to the top stack in memory only (config.toml isn't written; editing the
Sidebar page in Settings meanwhile would save them); `NSH_FPS=hidden` logs NSH's frame statistics once a second;
`VIJVER_REGISTER_LINKS=1` lets a debug build register `vijver:` theme links for itself (release builds always do;
remove `HKCU\Software\Classes\vijver` afterwards, or start a release build, to give them back). A link opened while
no Vijver runs starts Vijver with the normal `%APPDATA%`, not a test one.

For optional notifications, quit Vijver and enable Developer Mode. From `app`, run `pwsh scripts/identity.ps1` for `target\debug` or add `-Release` for `target\release`. Restart Vijver and allow notification access. Use `-Remove` to unregister this checkout's package. The script checks the build and manifest before deployment. Keep only one registered copy at a time.

Run `target\debug\vijver.exe --safe-mode` for the isolated recovery window. See [Windows integration tests](../docs/windows-testing.md) for installer and accessibility coverage.

## Translating the interface

Add messages to the typed catalog in `src/locale.rs`. Use `Msg::Key.text()` for both visible labels and accessible names. Keep command identifiers, configuration keys and report fields stable. Language selection applies on startup. The initial Dutch translation covers navigation, onboarding and recovery controls. English remains the default and the fallback for other Windows languages.

## Layout

```
src/main.rs        services start, NSH app with the shell's capabilities, `vijver/ui` registry
src/logging.rs     the log: console and %LOCALAPPDATA%\vijver\logs\vijver.log, panics included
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
src/ipc.rs         `vijver ipc …` from a second launch (NSH single instance)
src/shell.rs       shell state the services need from any thread (open popup, focused sidebar, keyboard)
src/cards/         clock, workspaces (the minimap, any window manager), media, system monitor, notifications, shortcuts, installs,
                   stopwatch, weather, toggles, profiles, placeholder (Claude Code and Docker are widgets now: ../widgets)
src/services/      one file per integration (wm/: an adapter per window manager; audio, Wi-Fi, notifications, winget, …); widget_backend.rs
                   (widget programs and backends), widget_install.rs (installs from a .zip via
                   %LOCALAPPDATA%\vijver\widget-staging, removal, update checks), widget_dev.rs (folders
                   linked by `vijver widget dev`), first_party.rs (Vijver's own widgets in ../widgets: installing
                   them from the newest release), cli_path.rs (Add Vijver to PATH)
src/widgets.rs     third-party widgets: compile TSX in-process, run each in a sandboxed AppView (from
                   %APPDATA%\vijver\widgets, then examples in debug builds; HTML-only ones get a
                   "needs a TSX version" card); the Widget API page on the site
src/widget_ui.rs   `vijver/ui`: Rust components widgets import from TSX
src/widget_cli.rs  `vijver widget new|dev|check|pack|types`, the tools for widget authors (templates in
                   assets/widget-template/)
src/console.rs     vijver.com: runs vijver.exe for a terminal and waits for it (release builds are windowed)
themes/            the bundled themes, compiled in
assets/            icons (Phosphor, every weight, generated by scripts/icons.mjs) and the bundled fonts, compiled in
src/icons.rs       the icon table, generated by scripts/icons.mjs
patches/           NSH patches until upstream (Windows AppView `on_keyboard_focus`)
package/, app.manifest, build.rs   the sparse package and the embedded manifest that give identity
scripts/           nsh.ps1 (nsh-platform-windows from crates.io with patches/ applied, in .nsh), identity.ps1 (package identity), icons.mjs (icons from @phosphor-icons/core),
                   package.ps1 (the release zip), installer.ps1 (the per-user MSI)
../versioning/     changesets, release notes and version sync for GitHub Actions
```

## Adding a widget or a setting

Built-in widgets live in the native app; third-party ones are folders with a `widget.json` and an `index.tsx` ([Widget API](https://vijver-shell.app/build/widget-api/)).

1. The card goes in `src/cards/` and gets its name in `card_for` (`src/cards/mod.rs`), and in `RESERVED` in `src/services/widget_install.rs` so no third-party widget takes it.
2. Its title, description and settings go in `src/settings/widgets.rs`. Each setting is a `toggle`, a `choice` (with options), a `number` (with a range, and optionally a unit), text, or a list of pinned Start-menu apps. Settings shows them without further work.
3. The card reads its values from the `config` hub signal (`config.widgets.get("<name>")`, as `cards/shortcuts.rs` or `cards/system.rs` do), so changes apply live. A service that needs one uses `config::widget_number(app, "<name>", "<key>", default)`, with the same default.
4. Its user docs go in `site/src/content/docs/use/widgets.md` (the settings table and a note).

The config stores `[widgets.*]` without knowing the settings. Writes from Settings are limited to `widgets.<name>.<key>` with plain lowercase names and a boolean, short string, number or a list of up to 64 short strings.

## Theme tokens in code

A new feature should draw from the semantic tokens (`card_fill`, `panel_row`, `card_radius`, … on `crate::theme::Theme`), so every theme covers it without new tokens. Give it a per-element token (a line in `elements!` in `src/theme.rs`, read as `theme().el.<field>`) only when it's a part themes will want to style on its own, and add it to the table in `site/src/content/docs/reference/theme-tokens.md`.
