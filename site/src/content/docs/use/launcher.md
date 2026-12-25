---
title: Launcher
description: Start apps, search files, calculate and run commands from the keyboard.
---

**Alt+Space** opens the launcher (change the shortcut in **Settings → System**, or `[launcher] hotkey`). Type, then Enter to run the selected result; Escape closes it.

## What it finds

- **Vijver Settings** by page, widget name or topic. Try `settings appearance`, `backup` or `settings weather`. Enter opens that page on the current screen.
- **Running windows** by title, app or workspace. Type `@` for windows only, or try `@notes`. Enter switches to the selected window, including on another workspace.
- **Apps** from the Start menu, with fuzzy search. The apps you start most rank first, and with nothing typed the launcher shows your recent ones.
- **A calculator**: type a sum (`12 * 7 + 3`) and Enter copies the result.
- **Session commands**: lock, sleep, restart, shut down.
- **Themes** (`Theme: Sepia`) and **sidebar profiles** (`Profile: Work`).
- **Web search** for anything else, with the search engine in **Settings → System → Web search** (`[launcher] search_url`, where `{query}` stands for what you typed).
- **Files and folders**, from three letters on, below the apps. Start with `/` for files only.

## Quick commands

Type a command and press Enter to apply it.

| Input | Effect |
|---|---|
| `timer 15` | Start a 15-minute timer. Accepts 0.1 to 1440 minutes. |
| `timer cancel` | Cancel the timer. |
| `dnd on` or `dnd off` | Turn Do not disturb on or off. |
| `volume 50` or `volume 50%` | Set the default audio output to 50%. Accepts whole numbers from 0 to 100. |

## Widget commands

Type `widget` to browse Stopwatch, Quick toggles and the commands declared by widgets running in your sidebar. Search by name or enter `widget <id> <command> [arguments]`. For example, `widget stopwatch label Project A` labels the stopwatch and `widget stopwatch timer cancel` cancels a timer.

Enter sends the selected command. Spaces separate arguments. The launcher keeps explicit widget queries out of file and web search.

## Custom command aliases

Add shortcuts to `config.toml`. Type the exact alias (case-insensitive) to preview its action, then press Enter.

```toml
[launcher.aliases]
focus = "timer 25"
quiet = "dnd on"
endtimer = "widget stopwatch timer cancel"
looks = "settings:appearance"
away = "lock"
```

Use a lowercase letter first, followed by lowercase letters, digits, `-` or `_` (up to 40 characters). The name `widget` is reserved. Targets can also be `theme:<id>`, `profile:<name>`, `settings:widget:<id>` or a built-in command such as `sidebar`, `config`, `winsettings`, `sleep`, `restart`, `shutdown` or `signout`. Keep the exact case of profile names and IDs.

Aliases preserve confirmation prompts. Missing targets show no result. Alias targets cannot run shell scripts or chain to other aliases.

## Results from widgets

Widgets can publish searchable items such as a favourite project or a saved task. Look under **From widgets** for the widget ID and title. Selecting an item sends its ID back to the card. Your search text stays in Vijver during matching.

## File search

Files come from [Everything](https://www.voidtools.com) when it runs (every drive, instantly), or else from Windows' search index: the folders Windows indexes, your user folders by default, and more in Windows Settings → Privacy & security → Searching Windows. AppData, `node_modules`, hidden dot folders and Windows' own folder are left out.

## Actions

**Ctrl+K**, or a right click on a result, opens its actions:

| Result | Actions |
|---|---|
| App | run as administrator (also **Ctrl+Shift+Enter**), open file location, add to the Shortcuts widget, remove from recent (**Ctrl+Del**), hide (**Ctrl+H**), uninstall |
| File or folder | open file location, copy path, Open with |

A hidden app stays out of the launcher; a search still finds it under *Hidden*, where you can unhide it, as in **Settings → System**.
