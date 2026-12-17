---
title: Configuration
description: Vijver's files in %APPDATA%\vijver and every config.toml setting.
---

Everything lives in `%APPDATA%\vijver` and applies as soon as you save. You rarely need to open these files: almost everything below can be changed in Vijver's own **Settings**, which writes each change to the same files at once, so a change made either way is the other's starting point.

| Settings | What it changes in `config.toml` |
|---|---|
| **Appearance** | `theme`, `[appearance]` (following Windows light and dark); the theme editor writes `themes\<id>.json` |
| **Sidebar** | `[sidebar]` (screens, expanded at start, the widgets in each stack, profiles), `[sidebar.workspace_profiles]`, and each widget's `[widgets.<name>]` on its own page |
| **System** | `window_manager`, `[launcher]` (shortcut, web search, hidden apps), `[overview]` (shortcut), `[notifications]` (toasts, ignored apps), `[feedback]`, `[startup]` |
| **Information** | `[updates]` |

Editing the file by hand works just as well: Vijver notices the save and applies it, and Settings shows the new values.

| File | What |
|---|---|
| `config.toml` | everything below (created with comments on first run) |
| `themes\*.json` | your own themes ([Theme tokens](/reference/theme-tokens/)) |
| `widgets\<folder>\` | third-party widgets ([Widget API](/build/widget-api/)); `widget-consent.json` holds what you allowed them, `widget-data\` their storage |
| `launcher-history.json` | launch counts used to rank the launcher (safe to delete) |
| `stopwatch.json`, `stopwatch-log.csv` | the stopwatch's state and its work log |

The log is `%LOCALAPPDATA%\vijver\logs\vijver.log`.

## config.toml

Vijver uses the default for any setting you leave out. If it can't read a change, for example because a value has the wrong type, it keeps the last working settings for this session. Click the warning in Settings to open `config.toml`, fix the problem and save again.

If the file is already invalid when Vijver starts, the interface uses defaults and Vijver leaves your Windows startup and PATH entries alone until it can read a valid file.

```toml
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
| `[sidebar.profiles.<name>]`, `[sidebar.workspace_profiles]` | [Widgets → Profiles](/use/widgets/#profiles) |
| `[appearance]` | [Themes](/use/themes/#following-windows-light-and-dark) |
| `[updates]` | [Updates](/start/updates/) |
