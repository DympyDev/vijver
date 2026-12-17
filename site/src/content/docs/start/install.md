---
title: Install
description: Download Vijver, run it, and set up notifications and start at sign-in.
---

Vijver needs Windows 11. A tiling window manager is optional: Vijver uses LeopardWM, GlazeWM or komorebi when one runs, and Windows' own virtual desktops otherwise ([Window managers](/use/window-managers/)).

## Download and run

For a per-user installation, download the **Windows x64 MSI** from a [stable release](https://github.com/DympyDev/vijver/releases/latest) that offers one. Run it, then open Vijver from Start. It installs to `%LOCALAPPDATA%\Programs\Vijver Desktop`. Windows lists it under **Settings → Apps → Installed apps**.

For a portable copy or a prerelease, use the ZIP.

1. Download `vijver-<version>-windows-x64.zip` from the [latest release](https://github.com/DympyDev/vijver/releases/latest). Next to it is a `.sha256` file with its checksum.
2. Unzip it anywhere you like to keep it, for example `%LOCALAPPDATA%\Programs\Vijver`.
3. Start `vijver.exe`. It's one self-contained exe that runs from any folder.

Both downloads are unsigned. Check that you downloaded the file from the project’s release page and compare its SHA-256 hash with the accompanying checksum.

## Getting started

Vijver opens a guide the first time it creates `config.toml`. Check your launcher and overview shortcuts, the detected window manager and notification access. Taskbar auto-hide is optional. Press **Esc** to go back. Reopen the guide from **Settings → Information → Getting started** or with `vijver ipc settings open welcome`.

Vijver reserves the left edge of every screen for its sidebar, so maximised windows end where it begins. **Alt+Space** opens the launcher; the gear at the bottom of the sidebar opens Settings.

## Start with Windows

Turn on **Settings → System → Start with Windows**. It registers the copy you're running, so turn it on again after moving the folder.

## From a terminal

Turn on **Settings → System → Add Vijver to PATH** to type `vijver …` in any new terminal (`vijver ipc …` to control it, `vijver widget …` to [make widgets](/build/make-a-widget/)). Without it, run `.\vijver …` in Vijver's folder.

Vijver adds its folder to your user `PATH` if needed. When you move Vijver or turn the option off, it removes only entries it can confirm it added. Entries already present when you upgrade from 0.12.3 or earlier stay in place, because those versions recorded the folder even if you added it yourself.

## Notifications

Reading notifications requires *package identity*. Vijver ships a small sparse package for that. Turn on Developer Mode in Windows Settings, run this once in the folder containing `vijver.exe`, and restart Vijver.

```powershell
pwsh .\identity.ps1
```

Then allow notification access when Windows asks, or in **Settings → System → Notification access**. `pwsh .\identity.ps1 -Remove` undoes it. Everything else works without it.

## Where Vijver keeps things

- Settings, themes and widgets: `%APPDATA%\vijver` ([Configuration](/reference/configuration/)).
- The log: `%LOCALAPPDATA%\vijver\logs\vijver.log`.

## Uninstall

**MSI installation** — Quit Vijver. If you registered the optional notification package, run `pwsh .\identity.ps1 -Remove` from the installation directory. Select Vijver in **Windows Settings → Apps → Installed apps** and choose **Uninstall**. Your settings and widgets stay in place.

**Portable installation**

1. In **Settings → System**, turn off **Start with Windows** and **Add Vijver to PATH**. Then quit Vijver by running `vijver ipc app quit` in a terminal in its folder.
2. If you registered the package: `pwsh .\identity.ps1 -Remove` in Vijver's folder.
3. Delete Vijver's folder, and `%APPDATA%\vijver` and `%LOCALAPPDATA%\vijver` if you don't want to keep your settings.
