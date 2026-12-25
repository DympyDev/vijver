# Changelog

What changed in each release of Vijver. See [pending changesets](versioning/.changeset/) and the [release guide](versioning/README.md). Before 1.0, minor versions can change configuration or behaviour. Patch versions contain fixes.

## [0.16.0] - 2026-12-25

### Added
- Move a selected window to an adjacent LeopardWM monitor with the overview controls or Shift and an arrow key.
- Return to the previous workspace on each display with Backspace in the overview or `vijver ipc workspace previous`.
- See workspaces from all displays together in the overview and navigate between displays with the arrow keys.
- Stash a window and show or hide the LeopardWM scratchpad from the overview or with `vijver ipc scratchpad` commands.
- Toggle floating, pinning across workspaces and fullscreen for a selected LeopardWM window from the overview.

### Fixed
- Switch LeopardWM workspaces on the requested monitor when a different screen has focus.

## [0.15.0] - 2026-12-25

### Added
- Adjust brightness independently on compatible external monitors through DDC/CI in Displays.
- Choose the left or right sidebar edge globally or per monitor and manage visibility in Settings → Displays.
- Customize each sidebar’s theme, width, startup state and pinned widget profile independently.
- Save sidebar layouts that switch automatically when a matching set of displays connects or disconnects.
- Set an image, gradient or theme wallpaper on a single display and match its glass sidebar backdrop.

### Fixed
- Detect brightness controls on USB-C monitors that support DDC/CI but report incomplete or missing capabilities.

## [0.14.1] - 2026-12-25

### Fixed
- Prevent sidebars from repeatedly updating each other’s work areas and driving up CPU usage when a second monitor connects.

## [0.14.0] - 2026-12-25

### Added
- Browse and run built-in and sidebar widget commands from the launcher, including commands with arguments.
- Define custom launcher command aliases in config.toml for quick commands, widgets, Settings, profiles and themes.
- Find and open individual Vijver Settings pages and widget settings from the launcher.
- Search running windows by title, app or workspace and switch to them directly from the launcher. Type @ to show only windows.
- Sidebar widgets can publish searchable launcher results and handle selections without receiving search queries.
- Start or cancel timers, control Do not disturb and set the output volume with quick launcher commands.

## [0.13.2] - 2026-12-25

### Fixed
- Vijver now stops a widget’s running helper before updating or removing its folder, fixing Windows error 32 when updating Claude Code.

## [0.13.1] - 2026-12-24

### Fixed
- Fixed a Windows release test that treated short and long paths to the same widget folder as different directories. See the [0.13.0 changes and upgrade instructions](https://github.com/DympyDev/vijver/blob/v0.13.0/CHANGELOG.md#0130---2026-12-24) for the features included in this build.

## [0.13.0] - 2026-12-24

**After upgrading**, open **Settings → Sidebar** to review and reapprove any widgets that run a backend. Vijver asks again if the backend executable or local script arguments change. Development copies have separate permissions.

### Added
- Install Vijver for your Windows account with the new MSI, or keep using the portable ZIP. The installer adds a Start menu shortcut and supports removal through **Installed apps**. Both downloads are unsigned.
- Switch from portable to MSI by quitting the portable copy, installing the MSI and opening Vijver from Start. Vijver reuses your settings, profiles, themes, widgets and widget data. If notifications were registered elsewhere, Vijver tries to move the registration and restarts once. Windows may ask for access again. **Settings → Information → Diagnostics** shows migration problems and lets you review an old portable PATH entry before removing it.
- Update either edition from **Settings → Information**. For MSI installations, Vijver downloads the next stable MSI, checks its SHA-256 and package identity, closes for Windows Installer and restarts automatically. You can still run the MSI manually.
- A setup guide opens on first launch. Reopen it from **Settings → Information → Getting started**.
- Pin a sidebar profile to each display. Long widget stacks scroll while the bottom controls stay in place.
- Search **Settings → Sidebar** for downloadable widgets or browse the [widget gallery](https://vijver-shell.app/use/widget-gallery/). Vijver checks the widget ID, version and any supplied SHA-256 checksum.
- Choose English, Dutch or the Windows language under **Settings → System**. The first Dutch translations cover navigation, setup and recovery.

### Diagnostics and recovery
- Open **Settings → Information → Diagnostics** to check configuration errors, missing assets, services, shortcuts, widget health and update checks. Restart a widget, open the settings file or log, or export a diagnostic report.
- Under **Backups and transfer**, restore one of the ten most recent valid versions of `config.toml` or save a named snapshot. Vijver backs up the current file before restoring, even if it can't read the settings.
- Export and import profiles, settings and custom themes. Install missing widgets separately and review their permissions after import. Startup and PATH choices stay local.
- If the shell won't start, run `vijver --safe-mode` to check your configuration, restore a backup or export a report in a separate recovery window.

### Changed
- Settings buttons and sidebar controls show keyboard focus. Switches report their state to screen readers, and more controls have accessible names, including profile selectors, number buttons and text fields.
- Updated NSH from 0.9.0 to 0.11.0 and adapted text input in sidebar widgets to its new Windows focus handling.
- Packaged instructions cover checksum verification, safe mode and removal for both distribution formats.

### Fixed
- Settings work from the first launch. Vijver creates the settings file and widget folders before it starts watching them.
- Vijver validates settings before replacing `config.toml` in one operation. If a save or reload fails, Settings warns you and keeps the last working configuration. Checks include display and window manager choices, profile links, duplicate widgets, search templates and conflicting shortcuts.
- The sidebar reclaims its space after Explorer restarts. Moving, rescaling or disconnecting displays updates the sidebar and workspace targets.
- Windows desktop connections retry after failures. Rapid workspace switches apply profiles in order, and old window manager connections can no longer overwrite the active workspace list.
- Choosing a theme in the launcher updates the active Windows light or dark mode.
- A stalled widget helper can restart without blocking other widgets. Replacing a widget or switching between installed and development copies restarts its backend.
- If a widget update fails, Vijver restores the previous version. If Windows blocks the restore, Vijver keeps the backup and tells you where to find it.
- Claude Code widget 1.1.2 preserves unrelated hooks and unreadable settings, backs up the file before editing and reports hook problems in Diagnostics. Removal warns you if hooks still use that copy.
- Vijver recognizes more localized winget messages. Failed or incomplete checks keep the last known list. Failed checks show an error until a successful check lets you install updates again. A stalled installation stops the batch.
- Portable updates keep the previous version until the new sidebar starts. If startup fails, Vijver tries to restore and restart the previous version.
- Notification setup checks the replacement before deployment. MSI removal attempts to unregister only its own notification package and skips cleanup during upgrades.
- Turning off **Add Vijver to PATH** removes only a folder Vijver can confirm it added. If Windows can't read the existing PATH, Vijver leaves it alone.

### Development
- `cargo run` starts Vijver by default.
- Windows tests cover MSI upgrades and blocked downgrades, keyboard navigation, notification registration and recovery in both languages.

## [0.12.3] - 2026-12-09

### Fixed
- Windows of a second Teams profile (or any app that gives a window an app ID Windows doesn't know, like `MSTeams…!MSTeams.Work`) show the app's icon in the minimap, the peek and the overview, from the app ID they extend or else the program itself. An icon that couldn't be loaded, while an app was updating or starting, is tried again a few times instead of staying blank until Vijver restarts.

## [0.12.2] - 2026-12-09

### Changed
- Built on NSH 0.9.0 (was 0.8.1). Nothing changes on screen; one of Vijver's two NSH patches is now part of NSH. Third-party widgets meet NSH 0.9's stricter checks: an `export { X } from "nsh"` of a name NSH doesn't have, a colour class with text after its `]` (`bg-[#fff]junk`) and a `<List each>` that isn't a list are errors now, and `ios:` classes no longer apply on Windows.

## [0.12.1] - 2026-12-09

### Fixed
- Focusing a window from the overview, the minimap, the workspace panel or the Claude Code panel (Claude Code 1.1.1) no longer flashes that app's Alt menu or key tips: when Windows won't let Vijver bring a window to the front, it now unlocks that with an input no app sees, instead of tapping Alt.
- The volume indicator no longer flashes when a popup opens or closes (Clear all closing the notification center, for one) or when the sidebar folds: it showed the last volume change again each time.

## [0.12.0] - 2026-12-08

### Changed
- The Installs card is one row: the app installing now with its progress and which of the batch it is ("35% · 1 of 2"), then how it went ("1 updated · 1 failed"). A click opens the Installs popup with the whole batch in order: what's up next, each one's version change and state, and for a failure, why, in words (winget's error code explained) and in the installer's own last lines. Finished installs can be dismissed there, and the updates not in the batch are a click away in Settings → Updates.
- The card stays while anything is queued or installing, and goes `keep_finished` seconds (30) after the last one finished, all together, instead of each finished row leaving on its own.
- Settings → Updates shows why an app's last update failed, under that app, until it updates.
- `vijver ipc installs update` takes `queued` too, and `vijver ipc panel installs` opens the popup.

## [0.11.1] - 2026-12-08

### Added
- Claude Code 1.1.0: the card counts the sessions working and waiting for you, the sub-agents running and today's tokens (from Claude Code's transcripts on this PC: output and total), and a click opens a panel with every recent session, its state, project and branch, when it last did something, its model, its tokens today and its running sub-agents. Click a session there to open it, as before. On a Vijver without panels the card lists the sessions as it did.
- Widgets can tell whether their card shows: `host.params.visible` and `host.on("visible", …)`, so they can pause costly work while the sidebar is collapsed.

### Fixed
- Bluetooth: a device paired or removed in Windows Settings shows as soon as the Bluetooth panel opens (since 0.10 it took 30 s with the panel open).
- The Stopwatch's timer goes off within seconds of the PC waking when it was due during sleep, instead of its remaining time after waking; a weather refresh due overnight no longer waits hours either (Windows doesn't count sleep in a wait's timeout).
- A widget backend that stops is noticed and restarted again even when its output stays open (a script whose own child keeps it), as before 0.10.
- Glass cards' wallpaper backdrop follows a dock, undock or resolution change: it refreshes once the screens settle, instead of keeping the first of a burst of notices.
- Reloading or removing a widget while typing in it hands the keyboard back to the window you came from.
- A possible crash when many screenshots came in while an older screenshot's thumbnail showed.
- Widgets open their panel only right after you click them: a panel takes the keyboard, so a widget can no longer open one (and take the focus) from a timer.
- A widget's `entry` and `panel` must be paths inside its folder: a root-relative or drive-relative path (`\Windows\…`, `D:x.tsx`) is refused.
- Docker 1.1.1: works on Vijver 0.10 and older again (1.1.0's panel calls made every check fail there); CPU is a share of the whole machine instead of adding up per-core percentages; `docker stats` runs only while the card shows or its panel is open; the panel follows *Stopped containers* when it opens; an action's result no longer flickers back to the old state; and only TCP ports open in the browser.

## [0.11.0] - 2026-12-08

### Added
- Flyout panels for third-party widgets: declare `"panel": { "entry": "panel.tsx", "width": 360, "height": 420 }` in `widget.json`, open or close it beside the card with `host.post("panel", "toggle")` (or by clicking the collapsed card), and share live state between the card and panel with `host.post("sync", …)`. Panels use the theme's `panel-*` tokens, size themselves dynamically, and are checked and compiled by `vijver widget check` and `pack`.

### Changed
- Docker widget (1.1.0): the sidebar card now shows live Docker stats (running container count, CPU %, RAM usage with meters, and optional network I/O). Clicking the card opens a flyout Containers panel grouped by Compose project (like Docker Desktop), with collapsible groups, per-container and per-project Start / Restart / Stop actions, live CPU/RAM, and clickable exposed port pills that open in your browser.

### Fixed
- Weather card spacing: fixed the expanded card's height and padding so the forecast columns have proper 10 px bottom padding and symmetric divider spacing matching the widget guidelines.
- Installing a widget update from a `.zip` now recompiles and swaps the widget live immediately without needing a restart (compile cache keys on file size/mtime instead of watcher generation, and per-mount host keys prevent an outgoing card's cleanup from colliding with the new one).

## [0.10.0] - 2026-12-07

### Changed
- Much less work while idle: background services (weather, system monitor, widget backends, file watcher, stopwatch, installs and hover network rates) now sleep until a setting, event or timer wakes them instead of polling. Wi-Fi scans and Bluetooth paired-device refreshes run only while their popups are open, and the clock shares one minute-aligned timer across screens.
- Faster launcher and smoother Settings: launcher search, app enumeration, and widget catalog search cache their data and avoid redundant disk reads and allocations on arrow-key navigation or typing. The theme editor updates its live preview in place without remounting as sliders move, and built-in sidebar cards keep their state when a third-party widget reloads.
- Lower memory use across cards and icons: glass wallpaper backdrops and app icons share refcounted buffers instead of duplicating data URLs per card, screenshot thumbnails are capped, and shared hub subscriptions use one watcher per channel across monitors.

### Fixed
- Resource and handle leaks in power mode polling (`powrprof.dll` loaded repeatedly), COM initialization on background threads, PDH GPU query handles when the system monitor is hidden, and Settings / theme editor string allocations.
- Multi-monitor third-party widget settings updates no longer fan out to unrelated instances, and stopping or reloading a widget cleans up its badge, keyboard focus, and pending state.

## [0.9.0] - 2026-12-05

### Added
- The workspace overview works from the keyboard and by dragging. The arrow keys move a selection, which starts on the window you were in (left of a row's first window is the workspace's name), and Enter goes there. Drag a window to another workspace's row, or along its own, to move it: the row lights up, a bar marks where it lands, and the overview stays open to show it there (where the window manager can move windows).

## [0.8.2] - 2026-12-05

### Changed
- Settings → Sidebar shows widget updates where you look first: an *Update 1.0.0* tag after the widget's name, in the sidebar's list and among the widgets to add, and what the last check found after its time ("Checked just now: 1 update").

### Fixed
- Updating a widget from its own page: Update downloaded the new version but offered it only on the Sidebar page, so the widget's page went back to Update. The offer (what it is, what it asks for, Update or Cancel) now shows on the widget's page, then how it went ("Updated Docker to 1.0.0."). An update that asks for nothing new says that what you allowed stays.

## [0.8.1] - 2026-12-04

### Fixed
- Settings covers the whole screen again, the sidebar under its dim, instead of stopping at the sidebar's edge with its pages cut off (since 0.7.0, when NSH began keeping new windows beside the sidebar). On the pages that change the sidebar, it comes back above Settings as a live preview again.

## [0.8.0] - 2026-12-04

### Added
- A workspace overview: **Win+Shift+Tab** shows every workspace of the screen you're on at once, a row each, with its windows as live pictures (Windows' own thumbnails) in the window manager's order. Click a window to go to it or a workspace's name to switch to it; Escape, the shortcut again or a click beside the rows closes it. It also opens from *All workspaces* in the minimap's peek and with `vijver ipc overview toggle|show|hide`. The shortcut is in **Settings → System** (`[overview] hotkey`, empty for none).
- Three `vijver/ui` components for widgets: `Field`, a text field with `onChange` and `onSubmit`; `Segmented`, one of a few options as segments, with the arrow keys between them; and `Tile`, a round switch as the Quick toggles widget's, with a tooltip. Each has its props, events and pictures under the Light and Dark themes on the site's vijver/ui page, and types for editors through `vijver widget types`.

### Changed
- The Checklist example uses `Segmented` for All / Open and `Field` for adding an item.

## [0.7.0] - 2026-12-04

### Added
- Widget commands from the command line: `vijver ipc widget <id> <command> [args]`, for hotkey tools and scripts. Third-party widgets take them too: a widget declares its commands under `commands` in widget.json and hears them through `host.on("command", …)` (every card of it, with `focused` marking the one on the screen you're working on). `vijver ipc widget <id>` lists a widget's commands, and a command it doesn't know is reported in the terminal. The Stopwatch's and Quick toggles' commands live there now (`widget stopwatch …`, `widget toggles <name> [on|off]`); the older `stopwatch`, `timer` and `toggle` forms still work. `vijver widget check` lists the commands it found, and the Counter example takes `add [n]` and `reset`.

### Changed
- Third-party widgets sit in their cards through NSH (a native component) instead of being moved there by Vijver four times a second: a widget follows its card at once when the cards above it grow, the sidebar collapses or a widget is added, and its corners follow the card's.
- Settings' segmented choices (Every screen or Main screen, Show or Hide, …) work from the keyboard: Tab to them, the arrow keys between the options, Space or Return to pick.
- Less work while idle: the Bluetooth panel only animates while a device connects or it searches, and the sidebar's collapse animation runs on the display's frames.
- Built on NSH 0.8.1 (from a build of early 0.8 development): a week of its performance and bug fixes, among them lower memory use on Windows (DirectWrite layouts and Direct2D resources are released when no longer needed) and tooltips placed right next to a sidebar.
- A widget that can't run says why on its card: "Not installed", "Needs a TSX version" (an HTML widget from before 0.1) or "Compile error" (the details are in the log). Installing an HTML-only widget is refused with that reason, and widget.json's old `native.entry` / `native.capabilities` are no longer read: `entry` and `capabilities` are.
- Pin apps on an empty Shortcuts card opens its page in Settings, where you pick them, instead of config.toml.
- Building from source: the app's folder is `app/` (it was `native/`, from when a Tauri app lived beside it). After moving an existing checkout's build output along, run `cargo clean -p vijver` once.

### Fixed
- A widget whose default export isn't `export default function Name() {…}` runs too: `export default Name;`, an arrow function or an anonymous one.
- An empty Shortcuts card no longer shows its slot dots through the Pin apps button.

## [0.6.0] - 2026-12-04

### Added
- **Settings → System → Add Vijver to PATH**, so `vijver …` works in any new terminal. It follows the folder when you move it.
- A [vijver/ui](https://vijver-shell.app/build/vijver-ui/) reference: every component's props and events, with pictures in the Light and Dark themes.
- Tools for widget authors, in Vijver itself (no Node needed): `vijver widget new` starts a widget from a template (optionally with a PowerShell or Node backend), `vijver widget dev` shows it in your sidebar straight from its folder until Ctrl+C, reloading it on every save with its compile errors and log in the terminal, `vijver widget check` checks it as an install would, and `vijver widget pack` zips it to share. Your editor gets TypeScript types for `nsh`, `nsh/base`, `vijver/ui` and the theme tokens, written for the Vijver you have. See [Make a widget](https://vijver-shell.app/build/make-a-widget/).
- `vijver.com` in the release folder, so `vijver …` in a terminal waits for the command and prints its output; self-updates bring it along.
- Widgets can use the `crypto` and `zlib` modules: hashes, random values and Web Crypto (`crypto.randomUUID()`, `crypto.subtle`), and compression.

### Changed
- Claude Code and Docker are widgets of their own now, no longer built into Vijver: Vijver stays lean for people who don't use them. Install them from **Settings → Sidebar → From Vijver**; a sidebar that had one shows a card that installs it, and its settings carry over. They come with each release and update through the widget updates. Claude Code's *Exact states* is a setting of the widget now; if you had Vijver's hooks installed, it's turned on for you and the widget takes them over.

### Fixed
- Saving a widget's `data` or `target` folder no longer reloads the widget (live reload and `vijver widget dev`).
- A widget taken out of the sidebar no longer leaves its view on the screen.

## [0.5.3] - 2026-12-04

### Changed
- The theme editor's buttons are two rows that stay put: Save, Save as new and undo/redo arrows, then Copy JSON, Paste JSON, Folder and Delete. Delete asks *Delete this theme?* in its own row instead of growing into a new one, and Redo no longer appears and disappears.

### Fixed
- A long theme name in Settings → Appearance ends in an ellipsis instead of running into the next tile.

## [0.5.2] - 2026-12-04

### Added
- A [theme gallery](https://vijver-shell.app/themes/): every built-in, example and shared theme with a preview, who made it, and *Open in Vijver* to install it in one click. Share your own from the online theme editor with *Submit to the gallery*, which opens a pull request on GitHub; a check on it catches what would break the install and warns about hard-to-read text. Gallery themes are CC0. See [Theme gallery](https://vijver-shell.app/use/theme-gallery/).

## [0.5.1] - 2026-12-04

### Added
- Settings → Appearance lists the themes you installed from theme links (*Installed from theme links*), with when, Use and Remove.

### Fixed
- A theme link's install question no longer stays on the Appearance page after you answered it; closing Settings now dismisses it too. The theme grid shows an installed or removed theme at once.

## [0.5.0] - 2026-12-04

### Added
- An [online theme editor](https://vijver-shell.app/themes/editor/): Vijver's theme editor in the browser, with a preview of the sidebar, a panel and the launcher, Fill in colours and the contrast check, undo, and the theme in the page's address to share. *Open in Vijver* installs a theme: Vijver registers `vijver:` links, shows the theme with a preview in Settings → Appearance and asks first (Install and use, Install, Not now). A theme's wallpaper can be a link to an image (https): the editor shows it behind the preview, and Vijver downloads it when you set it, from the install prompt (*Set its wallpaper too*) or with *Use* in Settings → Appearance, saying first which site it comes from. The site also has a JSON schema for theme files and the bundled and example themes as JSON, for tools and AI assistants.
- For widget authors: [widget guidelines](https://vijver-shell.app/build/widget-guidelines/) (the card's measurements, type, colour, the collapsed card, states, with do's and don'ts); three `vijver/ui` components, `Label`, `Row` and `Toggle`; `host.post("height", n)`, so a widget can grow and shrink its card with its content; and a Checklist example widget that uses them all.

### Changed
- A widget's SVG icon is drawn in the card's text colour on the collapsed card, as Vijver's own icons are, so it reads on light and dark themes (PNG and JPEG icons are drawn as they are). The Counter example has an icon now.

## [0.4.0] - 2026-12-03

### Added
- A Quick toggles widget: tiles for Wi-Fi, Bluetooth, mobile data, airplane mode, mobile hotspot, Do Not Disturb, night light, dark mode, keep awake and mute (speakers and microphone), each one optional in the widget's settings. A right click opens the toggle's panel or Windows Settings page, and `vijver ipc toggle <name> [on|off]` switches one from a hotkey tool. While Windows' Do Not Disturb is on, Vijver holds its toasts back too.
- An app icon: the ripple from [vijver-shell.app](https://vijver-shell.app), on the exe and the package.
- The docs moved to [vijver-shell.app](https://vijver-shell.app).

### Changed
- Everything is called Vijver now: the exe is `vijver.exe` (so the command line is `vijver ipc …`), Task Manager and Startup apps show "Vijver", and the log is `%LOCALAPPDATA%\vijver\logs\vijver.log`. **Updating from 0.3 or earlier:** download this release by hand once (the older updater looks for `vijver-rs.exe` and stops), unzip it, run `pwsh .\identity.ps1` again in the new folder if you use notifications (it removes the old "VijverNative" registration), and start it; with Start with Windows on, the new copy replaces the old sign-in entry when it starts. Your settings in `%APPDATA%\vijver` stay as they are.

### Removed
- The `"translucent": true/false` spelling in theme files, from before `"style": "glass"` and `"solid"`; and the `widgets-native` widget folder from the time of the Tauri app.

## [0.3.0] - 2026-12-03

### Added
- File search in the launcher: from three letters on, files and folders show below the apps (start with `/` for files only), with Open file location, Copy path and Open with in their actions. It uses Everything when it runs, or else Windows' search index.
- After updating itself, Vijver says so: a notification "Vijver updated to <version>" once it has restarted, which opens the release's notes on GitHub. Vijver's own notifications need no package identity and don't go into Windows' notification center.

### Changed
- New notifications show as a toast beside an expanded sidebar too when the notifications card isn't in it (before, they only showed in that card, or beside a collapsed sidebar).

## [0.2.0] - 2026-12-03

### Added
- Sidebar profiles that follow the workspace: link workspaces (by number or name) to a profile in Settings → Sidebar, and switching to one brings that profile into use, with any window manager. Unlinked workspaces keep the profile in use.
- Choose which app updates to install: the updates badge in Settings opens a list of the apps winget found, with their versions and a checkbox each, and *Update* installs only the ticked ones (the rest stay listed). `vijver-rs ipc updates start <id> …` updates chosen apps by their winget id, and `ipc settings open updates` opens the list.

### Fixed
- Turning "Start with Windows" off in one copy of Vijver no longer removes another copy's sign-in entry, and debug builds leave it alone.

## [0.1.0] - 2026-11-29

The first release.

### Shell
- A sidebar on every screen (or the main one) that reserves the screen's left edge and collapses to a slim column: clock with calendar and battery and power-mode popups, Wi-Fi, sound and Bluetooth panels, volume, brightness and keyboard-layout feedback.
- A workspace minimap for LeopardWM, GlazeWM, komorebi or Windows' own virtual desktops (*Auto* picks whichever runs): app icons per workspace, a peek at every window on one, and drag and drop between workspaces where the window manager can move windows.
- Notifications from Windows' notification center: a card, the notification center and toasts, with apps you choose ignored.
- A launcher (Alt+Space) for apps, settings, commands and web search, with an action panel per result (run as administrator, open file location, pin, hide, uninstall).
- Installs and updates through winget, the screenshot preview, sidebar profiles, a settings overlay, `config.toml` with live reload, and IPC for scripts and hotkeys.
- Updates for Vijver itself: it checks the GitHub releases, shows a new version in Settings → Information, and installs it (download, checksum, swap, restart).

### Look
- Themes with semantic and per-element tokens, glass and solid, light and dark (following Windows), Windows' accent colour, suggested wallpapers and a theme editor. Five bundled themes, Pond's glass themes as examples.
- Phosphor icons in six weights, chosen by the theme.

### Widgets
- Built-in widgets: clock, workspaces, media, notifications, installs, shortcuts, stopwatch and timer, system monitor, weather, Docker, Claude Code, profiles.
- Third-party widgets in TSX with permissions, programs and backends, installed from a .zip, with update checks and live reload.
