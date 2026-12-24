---
title: Updates
description: How Vijver updates itself, and what its version numbers mean.
---

Vijver updates itself from its [GitHub releases](https://github.com/DympyDev/vijver/releases). It checks shortly after it starts and every six hours, and a new version shows on **Settings → Information**, with an *Update* badge on that card.

**MSI installation** — Choose **Update** to download the new stable MSI. Vijver checks the SHA-256 checksum, package identity and version before it closes. Windows Installer upgrades the application, then Vijver restarts. Your settings, widgets and notification registration stay in place. Only portable installations offer prereleases.

If verification fails, Vijver stays open. If installation fails, Vijver tries to reopen the installed copy and reports the error. To update manually, open **Release page**, download the stable MSI, [verify its checksum](/start/install/#download-and-run), quit Vijver and run the installer.

**Portable installation** — **Update** downloads the release's zip, checks it against the release's `.sha256`, puts the new `vijver.exe` in place of the running one and restarts. Vijver keeps the previous executable until the new sidebar appears and stays running for three seconds. If the new version exits during startup or fails to confirm startup within 90 seconds, Vijver tries to restore and restart the previous version. If Windows blocks restoration, the error shows where to find the backup.

```toml
[updates]
check = true        # false: never look for new versions
prerelease = false  # true: also offer pre-releases such as 0.4.0-beta.1
```

What changed in each version is in the [changelog](https://github.com/DympyDev/vijver/blob/main/CHANGELOG.md) and on each release's page.

## Version numbers

Vijver follows [semantic versioning](https://semver.org), below 1.0 for now: a minor version (0.4.0) brings features and may change config or behaviour, a patch version (0.4.1) only fixes, and a `-` makes a pre-release (`0.4.0-beta.1`).

## App updates

Open **Settings → Information → App updates** to check again at any time. If winget is missing, fails or returns a list Vijver can't read, the page shows the problem. Any results from the last successful check stay visible. A new check must succeed before you can install from the list. If winget reports no progress for 30 minutes during installation, Vijver stops waiting and cancels the rest of the batch. A separate installer may still be running. Check it before retrying.

Separate from Vijver's own updates, Vijver also finds updates for your other apps through winget. The updates badge in **Settings** opens a list of them with a checkbox each; **Update** installs the ticked ones (one administrator prompt for all of them), and their progress shows in the Installs widget: the app installing now, how far it is, and which of the batch it is. Click the card for the whole batch: what's up next, what's done, and for anything that failed, why, in words and in the installer's own last lines. The card stays until the last one is done, then a little longer (`keep_finished`, 30 seconds); an update that failed also shows its reason in this list until it succeeds.
