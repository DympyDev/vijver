---
title: Displays
description: Choose where Vijver shows a sidebar on each screen.
---

Open **Settings → Displays** or search for **Displays** in the launcher. The numbered rectangles follow your Windows desktop arrangement. Select one to see its monitor name, main display status and scaling.

## Sidebar placement

Choose **Left** or **Right** as the default. For example, on a pair of displays choose **Left** for the left monitor and **Right** for the right monitor to keep the middle clear. Panels open towards the desktop and maximised windows respect the reserved edge.

Use **Show** or **Hide** to override **Settings → Sidebar** for a monitor. **Default** returns to the shared setting. If every connected screen would be hidden, Vijver keeps the main sidebar available so you can get back into Settings.

Vijver saves these choices under `[displays]` and `[displays.monitors.<id>]` in config.toml. The ID comes from the Windows monitor interface when available. Moving to a different port or changing drivers may give a monitor a new ID.
