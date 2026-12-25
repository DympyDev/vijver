---
title: Sidebar and panels
description: The sidebar, its panels, notifications and the settings overlay.
---

The sidebar reserves the left edge by default. [Displays](/use/displays/) lets you choose either edge on each monitor. You can show the sidebar on every screen (or only the main one: `[sidebar] screens = "primary"`). Maximised windows end where it begins, and while it's collapsed to a slim column, windows scroll in behind it. The arrow at the bottom collapses and expands it; `vijver ipc sidebar toggle` toggles all sidebars from a hotkey tool.

It holds widgets in two stacks, one at the top and one at the bottom, above the controls ([Widgets](/use/widgets/)), and a strip of controls at the very bottom: network, sound, Settings and collapse.

## Panels

Clicking a part of the sidebar opens a panel beside it:

- **Clock**: the calendar. The battery opens battery and power mode (Eco, Balanced, Performance).
- **Network**: Wi-Fi networks to connect to, forget or disconnect, and the wired connection. Rest the pointer on the network button to see download and upload rates.
- **Sound**: output and input volume and devices.
- **Bluetooth**: paired devices to connect or remove, and a search for nearby ones to pair.
- **Notifications**: the notification center.

Escape or a click elsewhere closes a panel.

Changing the volume, the brightness or the keyboard layout shows a small indicator beside the sidebar (`[feedback] enabled = false` turns them off).

## Notifications

Vijver mirrors Windows' notification center ([this needs package identity](/start/install/#notifications)). The Notifications widget shows the count and the latest senders; a click opens the notification center. A new notification previews inline in the expanded sidebar, or shows as a toast beside the collapsed one; the toast stays while the pointer is on it. Toasts wait while a fullscreen app runs and while Windows' Do Not Disturb is on.

**Ignore app** on a notification leaves that app out of Vijver (no card, toast or count); **Settings → System** lists ignored apps. Windows still shows its own banners too: turn them off per app in Windows Settings, or use Do Not Disturb.

## Settings

The gear opens Settings over the screen: **Appearance** (themes, the theme editor, screen brightness), **Sidebar** (the widgets, their order and settings, and sidebar profiles), **System** (window manager, launcher shortcut and web search, notification access and toasts, ignored and hidden apps, the indicators, Start with Windows), **Information** (this PC, and Vijver's version and updates), and session buttons (lock, sleep, restart, shut down). Escape, the corner button or a click outside goes back one level.

Everything Settings changes lives in `config.toml`, which you can also edit by hand; Vijver applies a saved change at once ([Configuration](/reference/configuration/)).
