---
title: Make a widget
description: Start a widget, see it live in your sidebar while you write it, and pack it to share, with Vijver's own widget tools.
---

Vijver comes with the tools to make widgets: `vijver widget` starts one from a template, shows it in your sidebar while you work on it, checks it and packs it to share. They're part of Vijver itself, so you need nothing else: no Node, no build step, and the types and compiler always match the Vijver you run. What a widget can do is on the [Widget API](/build/widget-api/) page; how to make it look and behave like part of Vijver, in the [Widget guidelines](/build/widget-guidelines/).

## The commands

Run them from a terminal. In Vijver's folder that's `.\vijver widget …`; add the folder to your `PATH` to type `vijver` anywhere.

```text
vijver widget new <folder> [--name "My widget"] [--backend powershell|node]
vijver widget dev [folder]
vijver widget check [folder]
vijver widget pack [folder] [--out <folder>]
vijver widget types [folder]
```

The folder is the current one unless you give one. `vijver widget help` lists them.

## Start one

```powershell
vijver widget new my-clock
cd my-clock
vijver widget dev
```

`new` makes the folder with everything a widget needs:

| File | What |
|---|---|
| `widget.json` | Its id (the folder's name), name, version, icon, height and a *Title* setting. |
| `index.tsx` | The widget: a label and a row that counts clicks, kept in `Storage`, with the count as the collapsed card's badge. |
| `icon.svg` | The collapsed card's icon (Phosphor's puzzle piece): make it yours. |
| `README.md` | These commands, for the next person. |
| `tsconfig.json`, `.vijver/` | The TypeScript setup for your editor (below). |
| `.gitignore` | Leaves out `.vijver/` and packed zips. |

`--name` sets its name (else it's made from the folder's). `--backend powershell` or `--backend node` adds a [backend](/build/widget-api/#programs-and-backends): a `backend.ps1` or `backend.mjs` that already speaks the JSON-lines protocol, sending the time every 5 seconds and answering a `hello` request, with the widget showing both. Delete what you don't need and build from there.

## Work on it

`vijver widget dev` shows the widget at the top of your sidebar, straight from its folder, for as long as the command runs:

- **Every save reloads it.** The terminal says whether it compiled, with the error and the line when it didn't, and the card shows the error too. A backend restarts with it.
- **Its log is in the terminal:** what it writes with `host.post("log", …)`, its backend's `log` messages and errors, and Vijver's lines about it (the backend starting and stopping).
- **Ctrl+C** takes it out of the sidebar again. Closing the terminal does too: Vijver notices.

The running Vijver needs to be 0.6 or later. `dev` doesn't install the widget or touch your `config.toml`: it's shown, not added. If you have the same widget installed (the same `id`), the one you're working on takes its place while `dev` runs. What it asks for (the network, programs, a backend) needs your OK as for any widget: the card shows *Needs permission · Review* until you allow it in **Settings → Sidebar**.

## Types in your editor

Any editor that speaks TypeScript (VS Code, for one) checks the widget and completes as you type, from declarations Vijver writes into `.vijver/`: `nsh`, `nsh/base`, `vijver/ui` with every component's props, and the theme tokens `token()` takes. Your `tsconfig.json` extends `.vijver/tsconfig.json`; put your own settings in yours.

`new`, `dev` and `check` write the declarations; `vijver widget types` writes them on their own, for instance after cloning a widget or updating Vijver. They describe the Vijver you have, so they're not worth committing (`.gitignore` leaves them out). The editor needs nothing installed for this, though checking the whole project on the command line (`tsc`) needs Node and TypeScript.

## Check and share it

```powershell
vijver widget check
vijver widget pack
```

`check` reads `widget.json` as Vijver does when it installs a widget (an id that isn't a built-in widget's, a name, valid permissions), compiles the module, and lists what the widget asks for. It exits with code 1 when something's wrong, so it can run in CI.

`pack` checks it, then zips the folder as `<id>-<version>.zip`, ready for **Settings → Sidebar → Install from .zip…** on any PC. It leaves out what isn't the widget's: dot files and folders (`.vijver`, `.git`), `node_modules`, `data`, `cache` and `logs`, logs, temporary files and other zips. `--out` puts the zip elsewhere. Bump `version` in `widget.json` for each release you share; with an `updates` URL, installed copies [update themselves](/build/widget-api/#widgetjson).

## Questions

**`vijver` isn't found.** Run it from Vijver's folder as `.\vijver`, or add that folder to your `PATH` (Settings → System → About → Advanced system settings → Environment Variables).

**`dev` says Vijver isn't running, or that it didn't confirm the link.** Start Vijver first; `dev` needs Vijver 0.6 or later.

**The widget shows, but its backend doesn't start.** Allow it in **Settings → Sidebar** (click the *Review* bar on its card). For a Node backend, `node` must be on your `PATH`.
