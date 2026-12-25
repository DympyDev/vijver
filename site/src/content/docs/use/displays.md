---
title: Displays
description: Choose where Vijver shows a sidebar on each screen.
---

Open **Settings → Displays** or search for **Displays** in the launcher. The numbered rectangles follow your Windows desktop arrangement. Select one to see its monitor name, main display status and scaling.

## Sidebar placement

Choose **Left** or **Right** as the default. For example, on a pair of displays choose **Left** for the left monitor and **Right** for the right monitor to keep the middle clear. Panels open towards the desktop and maximised windows respect the reserved edge.

Use **Show** or **Hide** to override **Settings → Sidebar** for a monitor. **Default** returns to the shared setting. If every connected screen would be hidden, Vijver keeps the main sidebar available so you can get back into Settings.

Vijver saves these choices under `[displays]` and `[displays.monitors.<id>]` in config.toml. The ID comes from the Windows monitor interface when available. Moving to a different port or changing drivers may give a monitor a new ID.

## Independent sidebars

Choose a **Sidebar theme**, an **Expanded width** from 156 to 240 logical pixels and a **Start** state. Default follows the shared theme and startup preference. Reset returns the width to 156. The arrow folds just that sidebar for the session. Launcher and IPC collapse commands still affect every sidebar. Settings and separate popup windows use the shared theme.

Choose a **Sidebar profile** to pin its widget stacks here. **Follow active** restores workspace-driven switching. Existing Windows device-name pins still work, and new pins use the monitor ID.

## Brightness

The built-in slider controls the laptop panel when Windows exposes it through WMI. For an external monitor, select its rectangle, enable DDC/CI in the monitor menu and click **Detect**. The slider appears only when the monitor reports a usable brightness range. **Refresh** reads changes made with the monitor buttons.

DDC/CI depends on the monitor, cable and dock. Try a direct connection if detection fails. Vijver skips ambiguous groups with more than one physical target. Brightness changes go straight to the hardware and are never replayed on startup.

## Wallpaper

Select a display and choose **Choose image…** for a local JPG, PNG or BMP. You can also enter a gradient such as `linear-gradient(135deg, #163057, #759BA4)` and press Enter. Gradients follow the target monitor’s aspect ratio.

If the selected sidebar theme suggests a wallpaper, **Use theme wallpaper** applies it to that display. For an online image the button shows the download host first. Windows keeps the result. Wallpaper-backed glass cards sample that monitor’s image. The wallpaper action in **Appearance** still applies to the whole desktop.
