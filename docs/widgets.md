# Widgets

The sidebar shows widgets (cards) in two stacks: one at the top, and one at the bottom, above the controls. Which ones show, where, in what order, whether they stay while the sidebar is collapsed, and each one's own settings are in **Settings → Sidebar**, and in `config.toml`. That page has two columns: on the left the widgets in the sidebar, Top then Bottom (the arrows change the order, also from one stack to the other, and − takes a widget out); on the right the widgets to add, with a search. Click a widget for its own page. While Settings shows the Sidebar or Appearance page, the sidebar itself shows above the blur, so you see each change on it as you make it.

```toml
[sidebar]
cards = ["clock", "workspaces", "media", "notifications", "installs"]   # top stack
bottom = ["system"]                                                   # bottom stack
hide_collapsed = ["system"]   # fold away while the sidebar is collapsed

[widgets.clock]
hours = "24"

[widgets.media]
hide_after = 0
```

In Settings, the arrows move a widget through both stacks (down from the last top widget goes to the bottom stack), and Place on its page switches it directly. A widget listed in both `cards` and `bottom` shows in the top stack.

## Profiles

A profile is a sidebar layout: which widgets show, in which stack and order, and which fold away while collapsed. Widget settings (the weather place, the clock's hours…) are shared by every profile. Make them at the top of **Settings → Sidebar**: *New* copies the profile in use, *Rename* and *Delete* change it, and the page edits whichever is in use.

Switch with the **Profiles** widget (a strip of tiles with each profile's initials and its name on hover, or with `layout = "list"` a row per name), the initials on the left edge of the Settings overlay (the power modes are on the right), the launcher (*Profile: Work*), or `vijver-rs ipc profile set <name>` / `profile next` / `profile previous`. In `config.toml` the layout in use stays in `[sidebar]`; switching saves it under its profile first:

```toml
[sidebar]
profile = "Work"
cards = ["clock", "docker", "claude"]

[sidebar.profiles.Home]
cards = ["clock", "media", "weather"]
bottom = []
hide_collapsed = []
```

**Profiles per workspace.** Under the profile bar, *Workspaces* links workspaces to the profile in use: their numbers as the minimap shows them, or their names, separated by commas (Enter saves). Switching to a linked workspace on the screen you're working on brings its profile into use, with any window manager. A workspace without a link keeps the profile in use, and a profile you pick by hand stays until you move to another workspace or screen. A workspace links to one profile at a time; linking it to another moves it.

```toml
[sidebar.workspace_profiles]
1 = "Work"
3 = "Work"
Web = "Home"
```

A setting you never changed isn't written; the widget uses its default. A value of the wrong type (a typo in the file) also falls back to the default.

## Settings

| Widget | Setting | Values | Default |
|---|---|---|---|
| `clock` | `hours` | `"system"` (as Windows), `"24"`, `"12"` | `"system"` |
| | `battery` | show the battery on devices that have one | `true` |
| `workspaces` | `spare_row` | an empty workspace row to start a new workspace from | `true` |
| | `min_rows` | rows of room the card keeps, 1–6 | `3` |
| `media` | `hide_after` | minutes the card stays after playback stops; `0` keeps it while a player is open | `10` |
| `notifications` | `app_icons` | icons of the apps with recent notifications | `true` |
| `installs` | `keep_finished` | seconds a finished install stays on the card, 5–300 | `30` |
| `shortcuts` | `apps` | pinned apps, Start-menu app ids (pick them in Settings), up to 16 | `[]` |
| | `rows`, `columns` | grid size, 1–4 rows and 2–4 columns | `2`, `3` |
| `stopwatch` | `mode` | `"stopwatch"` or `"timer"` | `"stopwatch"` |
| | `seconds` | show seconds on the stopwatch | `true` |
| | `today` | show today's total (click it to open the work log) | `true` |
| | `minutes` | timer length, 1–120 | `25` |
| `system` | `interval` | seconds between samples, 1–10 | `2` |
| | `gpu`, `network`, `graphs` | GPU row, network row (download and upload together, the split on hover), bar graphs | `true` |
| `weather` | `place` | a town or city, looked up with Open-Meteo | `""` |
| | `units` | `"metric"` (°C, km/h) or `"imperial"` (°F, mph) | `"metric"` |
| | `forecast` | `"hours"`, `"days"` or `"none"` | `"hours"` |
| `docker` | `all` | also list containers that aren't running | `true` |
| | `rows` | containers shown, 1–12 | `6` |
| | `interval` | seconds between checks, 2–60 | `5` |
| `toggles` | `wifi`, `bluetooth`, `mobile`, `airplane`, `dnd`, `night_light`, `dark_mode`, `keep_awake` | show that toggle (one the PC lacks stays away anyway) | `true` |
| | `hotspot`, `mute`, `mic_mute` | show that toggle | `false` |
| `claude` | `recent` | hours a session counts as recent, 1–48 | `3` |
| | `max` | sessions shown, 1–10 | `4` |
| | `idle` | also show sessions quiet for 15 minutes without finishing | `true` |

New widgets start hidden: add them in Settings → Sidebar (or add their names to `[sidebar] cards` or `bottom`).

## Widget notes

- **Shortcuts** launches pinned apps the way the launcher does. Pin them in the widget's settings (search, then Enter or click); an app that's no longer installed shows faded.
- **Stopwatch** keeps running across restarts (`stopwatch.json` in the config folder). Every stretch between start and pause (or reset, or a label change) is appended to `stopwatch-log.csv` there: start and end in UTC, hours, and the label you typed ("What are you working on?"). The card's "Today" total counts today's stretches. The timer beeps and flashes when it's done; click it to dismiss. Both can be driven from a hotkey: `vijver-rs.exe ipc stopwatch toggle|reset|label <text>` and `vijver-rs.exe ipc timer start [minutes]|cancel`.
- **System monitor** samples CPU (system times), memory, the GPU's 3D engine (the performance counter Task Manager uses) and network throughput on physical adapters, only while the widget is in the sidebar. A click opens Task Manager (`click = "nothing"` turns that off).
- **Workspaces** (the minimap) shows up to three windows per workspace; rest the pointer on a workspace (expanded or collapsed) to see every window on it beside the sidebar, with its title and app, and click one to focus it. It works with the window manager in **Settings → System → Window manager** (`window_manager` in `config.toml`). *Auto* picks LeopardWM, GlazeWM or komorebi, whichever is running, and otherwise Windows' own virtual desktops:

  | Window manager | Workspaces | Drag windows | How Vijver talks to it |
  |---|---|---|---|
  | LeopardWM | the nine workspaces, those in use | yes | `lwm query` / `lwm subscribe` |
  | GlazeWM | its active workspaces, in its order; the spare row is the next free number | yes | the `glazewm` CLI (`query monitors`, `sub`, `command`) |
  | komorebi | every workspace on each screen, empty ones too | yes | `komorebic state`, and a named pipe it writes changes to (`komorebic subscribe-pipe`) |
  | Windows desktops | every desktop, on every screen with that screen's windows; the spare row starts a new desktop | no: Windows has no documented way to move another app's window to a desktop | the registry (desktops and names) and `IVirtualDesktopManager` |

  The spare row (`spare_row`) is the empty workspace after the ones in use, to start a new one from.
- **Docker** uses the `docker` CLI (on PATH, or Docker Desktop's own copy): `docker ps -a` while the widget is shown, and `docker start`/`stop` from the row's hover button. When the CLI can't reach an engine the card says Docker isn't running and offers to start Docker Desktop.
- **Claude Code** reads Claude Code's own session files (`%USERPROFILE%\.claude\projects\*\*.jsonl`), only the last 256 KB of each recently changed one, every 3 seconds while shown. It shows the session's title (or last prompt), project and branch, and its state from the newest message: *Working* (Claude is replying or a tool is running), *Tool or approval* (a tool call has been quiet for 25 seconds: a long-running tool, or Claude Code waiting for you to allow it), *Your turn* (Claude finished) or *Idle* (quiet for 15 minutes without finishing). Nothing is sent anywhere. The state is inferred, so a slow tool can read as *Tool or approval*.

  **Exact states with Claude Code hooks.** The widget's settings can install Vijver's hooks into Claude Code's user settings (`%USERPROFILE%\.claude\settings.json`; a one-time backup is kept as `settings.json.vijver-backup`). Claude Code then runs `vijver-rs.exe hook` in the background on these events, which records the session's state in `%LOCALAPPDATA%\vijver\claude-state\<session>.json` and exits without output, so it can't block or change anything Claude does:

  | Event | State |
  |---|---|
  | `UserPromptSubmit`, `PreToolUse`, `PostToolUse`, `PostToolUseFailure` | Working |
  | `PermissionRequest`, `Notification` (`permission_prompt`, `elicitation_dialog`) | Needs approval |
  | `Stop`, `StopFailure`, `SessionStart`, `Notification` (`idle_prompt`) | Your turn |
  | `SessionEnd` | left out of the list |

  A hook state is used while it's at least as new as the transcript, so sessions from before the install (or after removing the hooks) fall back to inference. The hook command is this copy of `vijver-rs.exe` with forward slashes and no spaces (so it runs in Git Bash and PowerShell alike); after moving Vijver, the settings offer *Reinstall*. *Remove* takes out only Vijver's hooks and leaves your own.

  **Opening a session.** Click a session on the card. With hook data, Vijver knows the processes behind the session (each hook records the chain of processes above it): while Claude Code's process still runs, the window hosting it comes to the front (the terminal, editor or Claude desktop app). A desktop-app session that isn't running brings up the Claude app, where it's in the session list; no documented link opens a specific local session there. Any other session that has ended (`SessionEnd`, or its process is gone) resumes in a new terminal in its folder: `claude --resume <id>` in Windows Terminal, or a console window without it. Without hook data Vijver never resumes a terminal session, because it can't tell whether it's still open somewhere, and two processes on one session lose messages.
- **Quick toggles** is a tile per Windows switch, filled in the accent while it's on: Wi-Fi, Bluetooth, mobile data, airplane mode, mobile hotspot, Do Not Disturb, night light, dark mode, keep awake, and mute for the speakers and the microphone. Click a tile to turn it on or off; a right click opens the Wi-Fi, Bluetooth or Sound panel, or the toggle's page in Windows Settings. A toggle the PC doesn't have (mobile data without a cellular modem, a hotspot without an internet connection to share) stays away. Notes per toggle:

  | Toggle | How |
  |---|---|
  | Wi-Fi, Bluetooth, mobile data | the radios, as the Wi-Fi and Bluetooth panels switch them |
  | Airplane mode | Windows' radio manager, as the quick settings flyout (no documented API) |
  | Mobile hotspot | shares the current internet connection over Wi-Fi, with the name and password set in Windows Settings |
  | Do Not Disturb | Windows' own (no documented API); while it's on, Vijver holds its toasts back too |
  | Night light | Windows' night light, with its strength and schedule from Windows Settings (no documented API) |
  | Dark mode | Windows' app and system modes together; themes that follow Windows follow it |
  | Keep awake | no sleep and no screen off while it's on, until you turn it off or Vijver quits |

  The state is read every 3 seconds while the widget is in the sidebar, so a change made elsewhere shows within a moment. From a hotkey tool or script: `vijver-rs ipc toggle <name> [on|off]` with the names in the settings table above (`dnd`, `night_light`, `keep_awake`…); without `on` or `off` it switches to the other state.
- **Weather** comes from [Open-Meteo](https://open-meteo.com) (free, no account): the place name goes to its geocoding API, the coordinates to its forecast API, every 30 minutes while the widget is shown. Nothing else is sent.

## Adding a widget or a setting

Built-in widgets live in the native app; third-party ones are folders with a `widget.json` and an `index.tsx` ([widget-api.md](widget-api.md)).

1. The card goes in `native/src/cards/` and gets its name in `card_for` (`native/src/cards/mod.rs`).
2. Its title, description and settings go in `native/src/settings/widgets.rs`. Each setting is a `toggle`, a `choice` (with options), a `number` (with a range, and optionally a unit), text, or a list of pinned Start-menu apps. Settings shows them without further work.
3. The card reads its values from the `config` hub signal (`config.widgets.get("<name>")`, as `cards/shortcuts.rs` or `cards/system.rs` do), so changes apply live. A service that needs one uses `config::widget_number(app, "<name>", "<key>", default)`, with the same default.

The config stores `[widgets.*]` without knowing the settings. Writes from Settings are limited to `widgets.<name>.<key>` with plain lowercase names and a boolean, short string, number or a list of up to 64 short strings.
