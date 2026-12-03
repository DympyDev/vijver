## Install

Download `vijver-<version>-windows-x64.zip`, unzip it anywhere and start `vijver.exe`. It needs Windows 11. To start it at sign-in, turn on **Settings → System → Start with Windows**. The `.sha256` file has the zip's checksum.

**This build is unsigned.** On first launch Windows SmartScreen may say it protected your PC: choose *More info*, then *Run anyway*.

**Notifications** (the card, the notification center and toasts) need package identity. Turn on Developer Mode (Windows Settings → System → For developers), run `pwsh .\identity.ps1` in the unzipped folder, and restart Vijver. Everything else works without it.

**Updates:** later versions show up in Settings → Information, which downloads, checks and installs them.

**Window managers:** Vijver's minimap works with LeopardWM, GlazeWM or komorebi, and with Windows' own virtual desktops when none of them runs.

**Docs:** [vijver-shell.app](https://vijver-shell.app) has the guides: install, the sidebar and launcher, widgets, themes, configuration and the command line.
