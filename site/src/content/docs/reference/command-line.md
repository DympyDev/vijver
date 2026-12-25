---
title: Command line
description: Control a running Vijver from scripts, hotkey tools or your window manager.
---

A second `vijver.exe` hands its arguments to the running one and exits, so these work from scripts, hotkey tools (AutoHotkey, PowerToys) or a window manager's key bindings. With no Vijver running, they say so and exit with code 1.

```text
vijver ipc sidebar toggle|expand|collapse
vijver ipc panel calendar|battery|audio|wifi|bluetooth|notifications|installs
vijver ipc settings toggle|close|open [welcome|appearance|sidebar|system|information|diagnostics|updates|theme-editor]
vijver ipc launcher toggle|show|hide
vijver ipc overview toggle|show|hide
vijver ipc workspace previous
vijver ipc scratchpad stash|toggle
vijver ipc volume increase|decrease|muteOutput|muteInput
vijver ipc media playPause|next|previous
vijver ipc feedback volume|brightness|keyboard
vijver ipc widget <id> <command> [args]
vijver ipc notifications clear
vijver ipc installs update <id> <name> queued|installing|installed|failed <percent -1..100> [message]
vijver ipc updates check|start [id …]
vijver ipc theme set <id>
vijver ipc profile set <name>|next|previous
vijver ipc config reload
vijver ipc app quit
```

| Command | What it does |
|---|---|
| `sidebar` | collapse or expand the sidebar on the screen you're working on |
| `panel` | open or close a panel beside that sidebar |
| `settings` | open Settings, optionally on a page |
| `launcher` | the launcher (Alt+Space by default) |
| `scratchpad` | stash the foreground window or toggle the [LeopardWM scratchpad](/use/window-managers/#scratchpad) |
| `workspace previous` | return to the last workspace on the focused display, if known |
| `overview` | workspace rows from all screens ([the overview](/use/window-managers/#the-overview), Win+Shift+Tab by default) |
| `volume`, `media` | the default output and input, and whatever is playing |
| `feedback` | show an indicator without changing anything |
| `widget` | a widget's command (below); `vijver ipc widget <id>` lists the widget's commands |
| `notifications clear` | dismiss every notification |
| `installs update` | report an install on the Installs widget, for your own install scripts: `queued` puts it on the list, `installing` with a percent (or -1) shows its progress, and a `failed` one's message shows in the Installs popup |
| `updates` | look for app updates through winget, or install them (all, or the winget ids given) |
| `theme set` | use a theme (while following Windows light and dark: for the current mode) |
| `profile` | switch the sidebar profile |
| `config reload` | read `config.toml` again (Vijver also does when the file changes) |
| `app quit` | quit Vijver |

## Diagnostics and safe mode

Open **Settings → Information → Diagnostics** or run `vijver ipc settings open diagnostics` to check the active configuration, window manager, notifications, shortcuts, widget backends and updates. You can open the log and settings folder from there. **Export diagnostic report** saves version information, service status and counts in `%APPDATA%\vijver\exports`. It omits logs, paths, widget names and raw settings.

If Vijver won't start or stops responding, run `.\vijver.exe --safe-mode` in PowerShell from the folder containing Vijver. This opens a separate recovery window using the bundled theme. It checks `config.toml` without starting widgets or shell services. You can export a limited diagnostic report or select a [backup](/reference/configuration/#backups-and-transfer) and confirm a restore. Only a confirmed restore changes the settings file. A running shell will pick up the change.

Open the file to correct any errors, save it and click **Check again**. If the file is valid, try moving a suspect custom theme or widget out of the settings folder. Close the recovery window and start Vijver normally to try your changes.

## Widget commands

`vijver ipc widget <id> <command> [args]` drives a widget in the sidebar. `vijver ipc widget <id>` lists what it takes, and a command it doesn't know is reported in the terminal (exit code 1) instead of reaching Vijver.

```text
vijver ipc widget stopwatch toggle|reset|label <text>
vijver ipc widget stopwatch timer start [minutes]|cancel
vijver ipc widget toggles <name> [on|off]
vijver ipc widget <third-party id> <command> [args]
```

| Widget | Commands |
|---|---|
| `stopwatch` | start or pause the stopwatch, reset it, label what you're working on; start the timer (the widget's minutes by default) or cancel it |
| `toggles` | a quick toggle by name: `wifi`, `bluetooth`, `mobile`, `airplane`, `hotspot`, `dnd`, `night_light`, `dark_mode`, `keep_awake`, `mute` or `mic_mute`; without `on` or `off` it switches to the other state ([Widgets → Quick toggles](/use/widgets/#widget-notes)) |
| third-party | the commands its `widget.json` declares ([Widget API → Commands](/build/widget-api/#the-module)) |

The older forms `vijver ipc stopwatch …`, `vijver ipc timer …` and `vijver ipc toggle …` still work, so existing hotkeys keep going.

## Widget tools

`vijver widget` holds the tools for making widgets. Unlike `vijver ipc`, they run on their own, and only `dev` needs Vijver running. Details and a walkthrough: [Make a widget](/build/make-a-widget/).

```text
vijver widget new <folder> [--name "My widget"] [--backend powershell|node]
vijver widget dev [folder]
vijver widget check [folder]
vijver widget pack [folder] [--out <folder>]
vijver widget types [folder]
vijver widget help
```

| Command | What it does |
|---|---|
| `new` | a new widget in `<folder>`, from a template, with an optional backend |
| `dev` | show the widget in the running Vijver's sidebar from its folder until Ctrl+C, reloading it on every save; its compile errors and log show in the terminal |
| `check` | check `widget.json` and compile the widget as Vijver would; exit code 1 when something's wrong |
| `pack` | check it, then zip it as `<id>-<version>.zip` for *Install from .zip…* |
| `types` | write the TypeScript declarations for your editor into `.vijver/` |

## From a terminal

The release folder has `vijver.com` beside `vijver.exe`. A terminal runs it for `vijver …` (Windows tries `.com` before `.exe`): it runs `vijver.exe` and waits for it, so commands print their output before the prompt comes back and leave their exit code. Shortcuts and *Start with Windows* run `vijver.exe` itself, as before. To type `vijver` in any terminal, turn on **Settings → System → Add Vijver to PATH**; otherwise, in PowerShell, type `.\vijver …` in Vijver's folder.
