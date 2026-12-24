## Install

Vijver requires Windows 11. Stable releases include a per-user MSI with a Start menu shortcut and removal through Windows **Installed apps**. For a portable copy or prerelease, unzip `vijver-<version>-windows-x64.zip` and start `vijver.exe`.

**These downloads are unsigned.** Compare the SHA-256 of your download with its accompanying checksum.

**Notifications** need package identity. Quit Vijver, turn on Developer Mode, run `pwsh .\identity.ps1` in the folder containing `vijver.exe`, and restart Vijver.

Use **Settings → Information** to check for and install updates. Vijver verifies the download and restarts. MSI installations receive stable releases through Windows Installer. You can also run a newer MSI manually.

For recovery, run `.\vijver.exe --safe-mode` from the application folder. Check the configuration, restore a backup or export a diagnostic report.

Remove an installed copy through **Installed apps**. MSI removal attempts to unregister its own notification package. Before deleting a portable copy, run `pwsh .\identity.ps1 -Remove` in its folder. Your settings and widgets stay in your profile.

Vijver’s minimap works with LeopardWM, GlazeWM or komorebi, and with Windows' own virtual desktops when none of them runs.

See the [installation and recovery guide](https://vijver-shell.app/start/install/) for detailed instructions.
