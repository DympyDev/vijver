---
title: Widget gallery
description: Find optional widgets published with Vijver and review the programs they run.
---

Open **Settings → Sidebar** and search by name or activity. **Review** downloads a widget for inspection. You can cancel before installing. After installation, add the widget to a stack and review its permissions.

## Claude Code

Follow working sessions, approvals and token use. Open a session from the widget panel or resume it in Windows Terminal.

**Requires Claude Code.** The native backend runs under your Windows account and reads local session files. **Exact states** is optional. It adds hooks to Claude Code’s settings. Turn it off with the widget running before you uninstall it.

[Download Claude Code ZIP](https://github.com/DympyDev/vijver/releases/latest/download/claude.zip) · [Inspect the source](https://github.com/DympyDev/vijver/tree/main/widgets/claude-code) · [Settings and hooks](/use/widgets/#widget-notes)

## Docker

Track running containers, CPU, memory and network activity. Open the panel to start, stop or restart containers and visit exposed ports.

**Requires the Docker CLI and a running Docker engine.** This widget asks to run `docker` and can open links in your browser.

[Download Docker ZIP](https://github.com/DympyDev/vijver/releases/latest/download/docker.zip) · [Inspect the source](https://github.com/DympyDev/vijver/tree/main/widgets/docker)

## Installing a ZIP

Choose **Settings → Sidebar → Install from .zip…** and select the archive. Review the publisher, version and requested permissions. Widget interfaces run in a sandbox. Native programs run with your Windows account’s access.

For widgets shipped with Vijver, the in-app download checks the archive against the checksum in the release feed when provided. A checksum catches damaged or mismatched files. Only install widgets from publishers you trust.

[Browse built-in widgets](/use/widgets/) · [Make a widget](/build/make-a-widget/)
