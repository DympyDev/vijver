---
title: Configuration
description: Vijver's files in %APPDATA%\vijver and every config.toml setting.
---

Settings live in `%APPDATA%\vijver`. Most changes apply as soon as you save. Restart Vijver to apply a language change. You rarely need to open these files: almost everything below can be changed in Vijver's own **Settings**, which writes each change to the same files at once, so a change made either way is the other's starting point.

| Settings | What it changes in `config.toml` |
|---|---|
| **Appearance** | `theme`, `[appearance]` (following Windows light and dark); the theme editor writes `themes\<id>.json` |
| **Displays** | `[displays]` (default edge), `[displays.monitors.<id>]` (per-screen preferences), `[displays.setups.<ids>]` (automatic layouts and pins) |
| **Sidebar** | `[sidebar]` (screens, expanded at start, the widgets in each stack, profiles), `[sidebar.workspace_profiles]`, `[sidebar.monitor_profiles]`, and each widget's `[widgets.<name>]` on its own page |
| **System** | `language`, `window_manager`, `[launcher]` (shortcut, web search, hidden apps), `[overview]` (shortcut), `[notifications]` (toasts, ignored apps), `[feedback]`, `[startup]` |
| **Information** | `[updates]` |

Editing the file by hand works just as well: Vijver notices the save and applies it, and Settings shows the new values.

| File | What |
|---|---|
| `config.toml` | everything below (created with comments on first run) |
| `backups\` | automatic settings history, named snapshots and copies of unreadable settings saved before a restore |
| `exports\` | exported settings (`.vijver`) and diagnostic reports (`.txt`) |
| `themes\*.json` | your own themes ([Theme tokens](/reference/theme-tokens/)) |
| `widgets\<folder>\` | third-party widgets ([Widget API](/build/widget-api/)); `widget-consent.json` holds what you allowed them, `widget-data\` their storage |
| `launcher-history.json` | launch counts used to rank the launcher (safe to delete) |
| `stopwatch.json`, `stopwatch-log.csv` | the stopwatch's state and its work log |

The log is `%LOCALAPPDATA%\vijver\logs\vijver.log`.

## Backups and transfer

Open **Settings → Information → Diagnostics → Backups and transfer**. Vijver keeps the ten most recent valid versions of `config.toml`, including the current one. Use **Save snapshot** to keep a named copy until you delete its file. Both types preserve comments. They cover the settings file only.

Choose **Restore** and **Confirm restore** to replace the settings file. Vijver first saves the previous file, even if it is unreadable. You can also restore from [safe mode](/reference/command-line/#diagnostics-and-safe-mode).

**Export settings** packages the settings file, profiles and custom themes. Keep the export private because comments and widget settings can contain personal data. On the other PC, choose **Import…**, select the file and review the summary before confirming. Vijver backs up the old settings, keeps local startup and PATH choices and gives conflicting themes new names. Install missing widgets separately and review their permissions in Sidebar. Widget code, stored data and permission grants stay on the original PC.

## Interface language

Choose **Settings → System → Interface language** and restart Vijver. English is the default. The Dutch translation covers Settings navigation, the first-run guide and recovery controls. Other screens, technical errors and exported reports can still appear in English. **Windows** follows the Windows display language and falls back to English. Safe mode uses English if the configuration is invalid.

## config.toml

Vijver checks the window manager and display choices, profile links, duplicate widgets, search URL and shortcut conflicts. Missing themes and widgets appear in Diagnostics so you can install them later.

Vijver uses the default for any setting you leave out. If it can't read a change, for example because a value has the wrong type, it keeps the last working settings for this session. Click the warning in Settings to open `config.toml`, fix the problem and save again.

If the file is already invalid when Vijver starts, the interface uses defaults and Vijver leaves your Windows startup and PATH entries alone until it can read a valid file.

```toml
language = "en"             # "en", "nl" or "system" (applies after restart)
theme = "unthemed"          # a bundled theme (unthemed, light, dark, sepia, grayscale) or one of yours
window_manager = "auto"     # "auto", "leopardwm", "glazewm", "komorebi" or "windows"

[appearance]
follow_windows = false      # switch between the two themes below with Windows' app mode
light = "light"
dark = "dark"

[sidebar]
expanded = true             # expanded when Vijver starts
screens = "all"             # "all", or "primary" for the main screen only
cards = ["clock", "workspaces", "media", "notifications", "installs"]   # the top stack, in order
bottom = []                 # the bottom stack, above the controls
hide_collapsed = []         # widgets that fold away while the sidebar is collapsed
profile = "Default"         # the sidebar profile in use

[launcher]
hotkey = "Alt+Space"
search_url = "https://www.google.com/search?q={query}"
hidden = []                 # app ids left out of the launcher

[launcher.aliases]
focus = "timer 25"          # type focus in the launcher to preview a 25-minute timer
quiet = "dnd on"

[overview]
hotkey = "Win+Shift+Tab"    # every workspace at once; "" for none

[notifications]
toasts = true               # show new notifications in Vijver
ignore = []                 # apps left out, by name ("Discord") or AUMID

[feedback]
enabled = true              # volume, brightness and keyboard-layout indicators

[startup]
autostart = false           # start this copy of Vijver at sign-in
path = false                # its folder in your user PATH, for vijver in any terminal

[updates]
check = true                # look for new Vijver releases
prerelease = false          # also offer pre-releases
```

| Table | Where it's explained |
|---|---|
| `[widgets.<name>]` | each widget's settings: [Widgets → Settings](/use/widgets/#settings) |
| `[sidebar.profiles.<name>]`, `[sidebar.workspace_profiles]`, `[sidebar.monitor_profiles]` | [Widgets → Profiles](/use/widgets/#profiles) |
| `[displays]` | [Displays and automatic sidebar layouts](/use/displays/) |
| `[appearance]` | [Themes](/use/themes/#following-windows-light-and-dark) |
| `[updates]` | [Updates](/start/updates/) |
