---
title: Install
description: Download Vijver, run it, and set up notifications and start at sign-in.
---

Vijver needs Windows 11. A tiling window manager is optional: Vijver uses LeopardWM, GlazeWM or komorebi when one runs, and Windows' own virtual desktops otherwise ([Window managers](/use/window-managers/)).

## Download and run

For a per-user installation, download the **Windows x64 MSI** from a [stable release](https://github.com/DympyDev/vijver/releases/latest) that offers one. Verify the download as described below, then run it and open Vijver from Start. It installs to `%LOCALAPPDATA%\Programs\Vijver Desktop`. Windows lists it under **Settings → Apps → Installed apps**.

For a portable copy or a prerelease, use the ZIP.

1. Download `vijver-<version>-windows-x64.zip` from the [latest release](https://github.com/DympyDev/vijver/releases/latest). Next to it is a `.sha256` file with its checksum.
2. Verify the download, then unzip it anywhere you like to keep it, for example `%LOCALAPPDATA%\Programs\Vijver`.
3. Start `vijver.exe`. It's one self-contained exe that runs from any folder.

Both downloads are unsigned. Check that you downloaded the file from the project’s release page and compare its SHA-256 hash with the accompanying checksum. In PowerShell, replace the example filename with your MSI or ZIP name.

```powershell
Get-FileHash -Algorithm SHA256 .\vijver-0.12.3-windows-x64.zip
```

Compare the hash with the first value in the matching `.sha256` file. Stop if they differ or you are unsure of the source.

## Switch from portable to MSI

1. Quit the portable copy. Leave its notification registration in place and skip the old folder's `identity.ps1 -Remove` command.
2. Install the MSI under the same Windows account and open Vijver from Start. Both copies use the same settings, profiles, themes, widgets and widget data in `%APPDATA%\vijver`. You can leave those files where they are.
3. If Windows has an older notification registration, Vijver tries to move it to the installed copy and restarts once. Allow access if Windows asks again. Check **Settings → Information → Diagnostics** for any problems. If registration failed, check Developer Mode and follow the [notification setup steps](#notifications) from the MSI folder.
4. When upgrading to 0.13.0, review and reapprove widgets that run a backend in **Settings → Sidebar**.

## Getting started

Vijver opens a guide the first time it creates `config.toml`. Check your launcher and overview shortcuts, the detected window manager and notification access. Taskbar auto-hide is optional. Press **Esc** to go back. Reopen the guide from **Settings → Information → Getting started** or with `vijver ipc settings open welcome`.

Vijver reserves the left edge of every screen for its sidebar, so maximised windows end where it begins. **Alt+Space** opens the launcher; the gear at the bottom of the sidebar opens Settings.

## Start with Windows

Turn on **Settings → System → Start with Windows**. It registers the copy you're running, so turn it on again after moving the folder.

## From a terminal

Turn on **Settings → System → Add Vijver to PATH** to type `vijver …` in any new terminal (`vijver ipc …` to control it, `vijver widget …` to [make widgets](/build/make-a-widget/)). Without it, run `.\vijver …` in Vijver's folder.

Vijver adds its folder to your user `PATH` if needed. When you move Vijver or turn the option off, it automatically removes only entries it can confirm it added. Versions through 0.12.3 recorded the folder even if you added it yourself. After switching to MSI, check **Settings → Information → Diagnostics** for that old entry. If other programs still need the folder, leave it in place. Otherwise, choose **Remove old PATH entry**, confirm and open a new terminal. The files stay on disk.

## Notifications

Reading notifications requires *package identity*. Vijver ships a small sparse package for that. Quit Vijver, turn on Developer Mode in Windows Settings, run this once in the folder containing `vijver.exe`, and restart Vijver.

```powershell
pwsh .\identity.ps1
```

Then allow notification access when Windows asks, or in **Settings → System → Notification access**. `pwsh .\identity.ps1 -Remove` unregisters this folder’s package. Everything else works without it. If you move a portable copy, unregister it before moving the folder, then repeat setup from the new location. If Windows reports a conflicting registration, check the old copy before removing it.

## Recovery

Open **Settings → Information → Diagnostics** to check service status. If the shell won’t start, open PowerShell in the folder containing `vijver.exe` and run `.\vijver.exe --safe-mode`. This opens a separate recovery window with widgets disabled. You can check the settings file, export a diagnostic report or confirm a [backup restore](/reference/configuration/#backups-and-transfer). Close the recovery window and start Vijver normally.

## Where Vijver keeps things

- Settings, themes and widgets: `%APPDATA%\vijver` ([Configuration](/reference/configuration/)).
- The log: `%LOCALAPPDATA%\vijver\logs\vijver.log`.

## Uninstall

**MSI installation** — Quit Vijver. Select Vijver in **Windows Settings → Apps → Installed apps** and choose **Uninstall**. The uninstaller attempts to remove the notification registration only if both the executable and package belong to this installation. Upgrades skip this cleanup. Your settings and widgets stay in place.

**Portable installation**

1. In **Settings → System**, turn off **Start with Windows** and **Add Vijver to PATH**. Then quit Vijver by running `vijver ipc app quit` in a terminal in its folder.
2. If you registered the package: `pwsh .\identity.ps1 -Remove` in Vijver's folder.
3. Delete Vijver's folder, and `%APPDATA%\vijver` and `%LOCALAPPDATA%\vijver` if you don't want to keep your settings.
