---
title: Widgets
description: The sidebar's widgets, their settings, and sidebar profiles.
---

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

When both stacks need more room than the display provides, scroll the widgets to reach the lower cards. The controls at the bottom stay in place.

In **Settings → Information → Diagnostics**, check the status of each active external widget. **Restart** reloads that widget across displays and restarts its helper if it has one. If it needs permission, review it in Sidebar first.

## Profiles

A profile is a sidebar layout: which widgets show, in which stack and order, and which fold away while collapsed. Widget settings (the weather place, the clock's hours…) are shared by every profile. Make them at the top of **Settings → Sidebar**: *New* copies the profile in use, *Rename* and *Delete* change it, and the page edits whichever is in use.

Switch with the **Profiles** widget (a strip of tiles with each profile's initials and its name on hover, or with `layout = "list"` a row per name), the initials on the left edge of the Settings overlay (the power modes are on the right), the launcher (*Profile: Work*), or `vijver ipc profile set <name>` / `profile next` / `profile previous`. In `config.toml` the layout in use stays in `[sidebar]`; switching saves it under its profile first:

```toml
[sidebar]
profile = "Work"
cards = ["clock", "docker", "claude"]

[sidebar.profiles.Home]
cards = ["clock", "media", "weather"]
bottom = []
hide_collapsed = []
```

**Pin a profile to one display.** Open **Settings → Sidebar** on that display, select a profile and choose **Pin selected profile**. Other displays follow the active profile unless pinned. Select the pinned profile again to edit its layout, or choose **Follow active profile** to remove the pin. Pins take precedence over workspace changes. Windows can assign a new device name when you reconnect a screen.

```toml
[sidebar.monitor_profiles]
'\\.\DISPLAY2' = "Work"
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
| `installs` | `keep_finished` | seconds the card stays once the last install finished, 5–300 | `30` |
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
| `toggles` | `wifi`, `bluetooth`, `mobile`, `airplane`, `dnd`, `night_light`, `dark_mode`, `keep_awake` | show that toggle (one the PC lacks stays away anyway) | `true` |
| | `hotspot`, `mute`, `mic_mute` | show that toggle | `false` |

New widgets start hidden: add them in Settings → Sidebar (or add their names to `[sidebar] cards` or `bottom`).

## Widget notes

- **Shortcuts** launches pinned apps the way the launcher does. Pin them in the widget's settings (search, then Enter or click); an app that's no longer installed shows faded.
- **Stopwatch** keeps running across restarts (`stopwatch.json` in the config folder). Every stretch between start and pause (or reset, or a label change) is appended to `stopwatch-log.csv` there: start and end in UTC, hours, and the label you typed ("What are you working on?"). The card's "Today" total counts today's stretches. The timer beeps and flashes when it's done; click it to dismiss. Both can be driven from a hotkey: `vijver ipc widget stopwatch toggle|reset|label <text>` and `vijver ipc widget stopwatch timer start [minutes]|cancel`.
- **System monitor** samples CPU (system times), memory, the GPU's 3D engine (the performance counter Task Manager uses) and network throughput on physical adapters, only while the widget is in the sidebar. A click opens Task Manager (`click = "nothing"` turns that off).
- **Workspaces** (the minimap) shows up to three windows per workspace; rest the pointer on a workspace (expanded or collapsed) to see every window on it beside the sidebar, with its title and app, and click one to focus it; *All workspaces* there opens the [overview](/use/window-managers/#the-overview) (Win+Shift+Tab). It works with LeopardWM, GlazeWM, komorebi or Windows' own virtual desktops ([Window managers](/use/window-managers/)). The spare row (`spare_row`) is the empty workspace after the ones in use, to start a new one from.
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

  The state is read every 3 seconds while the widget is in the sidebar, so a change made elsewhere shows within a moment. From a hotkey tool or script: `vijver ipc widget toggles <name> [on|off]` with the names in the settings table above (`dnd`, `night_light`, `keep_awake`…); without `on` or `off` it switches to the other state.
- **Weather** comes from [Open-Meteo](https://open-meteo.com) (free, no account): the place name goes to its geocoding API, the coordinates to its forecast API, every 30 minutes while the widget is shown. Nothing else is sent.

## Third-party widgets

Widgets made by others are folders with a `widget.json` and a TSX module, installed from a .zip in **Settings → Sidebar**. Each runs sandboxed and asks before it fetches, runs a program or keeps a helper running. Making one: [Widget API](/build/widget-api/).

## Vijver's own widgets

Browse the [widget gallery](/use/widget-gallery/) or search in **Settings → Sidebar**. Under **From Vijver**, choose **Review** to see a download’s permissions, then **Install**. These optional widgets ship with each release. Settings checks for updates. Their [source code](https://github.com/DympyDev/vijver/tree/main/widgets) uses the same [widget tools](/build/make-a-widget/) available to other authors.

Until Vijver 0.6 they were built in. A sidebar that had one shows a card for it, *Now separate · Install*, that installs it; its settings stay as they were, under the same `[widgets.<id>]`.

| Widget | Setting | What | Default |
|---|---|---|---|
| `docker` | `all` | the panel opens on all containers, not only the running ones | `true` |
| | `network` | network I/O on the card | `true` |
| | `interval` | seconds between checks, 2–60 | `5` |
| `claude` | `recent` | hours a session counts as recent (in the panel and the card's counts), 1–48 | `3` |
| | `max` | sessions in the panel, 1–10 | `6` |
| | `idle` | also show sessions quiet for 15 minutes without finishing | `true` |
| | `hooks` | Exact states: Claude Code's hooks installed (below) | `false` |

- **Docker** runs the `docker` CLI (on `PATH`; Docker Desktop puts it there), so it asks to run `docker` when you install it. The card shows how many containers run, their CPU (a share of the whole machine), memory and network: `docker ps -a` every few seconds while it's in the sidebar, and `docker stats` while the card shows (not with the sidebar collapsed) or its panel is open. A click opens the panel: the containers grouped by Compose project, with start, restart and stop for each and for a whole project, and their ports, which open in the browser. When the CLI can't reach an engine, the card says so and a click starts Docker Desktop (`docker desktop start`, Docker Desktop 4.37 or later). Collapsed, its badge counts the running containers.
- **Claude Code** has a small backend, `vijver-claude.exe` in its folder, so it asks to keep that running while it's shown. The backend reads Claude Code's own session files (`%USERPROFILE%\.claude\projects\*\*.jsonl`), only the last 256 KB of each recently changed one, every 3 seconds. The card counts the sessions working and waiting for you, the sub-agents running (those in a session's `subagents` folder that haven't finished and wrote in the last 15 minutes), and today's tokens: every reply Claude wrote today in those files, sessions' and sub-agents', counted every 30 seconds, as output and in total (input, cache and output). Nothing is sent anywhere, and these aren't your plan's limits, which only Anthropic knows. A click opens the panel, which lists each recent session's title (or last prompt), project and branch, when it last did something, the model it last used, its tokens today and its running sub-agents, and its state from the newest message: *Working* (Claude is replying or a tool is running), *Tool or approval* (a tool call has been quiet for 25 seconds: a long-running tool, or Claude Code waiting for you to allow it), *Your turn* (Claude finished) or *Idle* (quiet for 15 minutes without finishing). Nothing is sent anywhere. Collapsed, its badge counts the sessions waiting for you.

  **Exact states.** With *Exact states* on in its settings, the widget adds hooks to Claude Code's user settings (`%USERPROFILE%\.claude\settings.json`; the initial backup is `settings.json.vijver-backup` and the copy before the latest edit is `settings.json.vijver-previous`), and turning it off takes them out again, leaving your own hooks alone. If the file cannot be read or parsed, the widget leaves it alone and reports the error in Diagnostics. Claude Code then runs `vijver-claude.exe hook` in the background on these events, which records the session's state in `%LOCALAPPDATA%\vijver\claude-state\<session>.json` and exits without output, so it can't block or change anything Claude does:

  | Event | State |
  |---|---|
  | `UserPromptSubmit`, `PreToolUse`, `PostToolUse`, `PostToolUseFailure` | Working |
  | `PermissionRequest`, `Notification` (`permission_prompt`, `elicitation_dialog`) | Needs approval |
  | `Stop`, `StopFailure`, `SessionStart`, `Notification` (`idle_prompt`) | Your turn |
  | `SessionEnd` | left out of the list |

  A hook state is used while it's at least as new as the transcript, so sessions from before (or after removing the hooks) fall back to inference. The hook command is the widget's `vijver-claude.exe` with forward slashes and no spaces (so it runs in Git Bash and PowerShell alike). If you had Vijver 0.5's hooks (`vijver.exe hook`), Vijver turns *Exact states* on for you and the widget points them at itself once it runs; until then `vijver.exe hook` does nothing.

  Before removing the widget, turn off **Exact states** while its backend is running in the sidebar. Vijver checks whether Claude Code still calls this copy of the backend and asks you to retry removal if those hooks are still present.

  **Opening a session.** Click a session in the panel. With hook data, the widget knows the processes behind the session (each hook records the chain of processes above it): while Claude Code's process still runs, the window hosting it comes to the front (the terminal, editor or Claude desktop app). A desktop-app session that isn't running brings up the Claude app, where it's in the session list; no documented link opens a specific local session there. Any other session that has ended (`SessionEnd`, or its process is gone) resumes in a new terminal in its folder: `claude --resume <id>` in Windows Terminal, or a console window without it. Without hook data the widget never resumes a terminal session, because it can't tell whether it's still open somewhere, and two processes on one session lose messages.
