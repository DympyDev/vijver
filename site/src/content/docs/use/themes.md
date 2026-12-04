---
title: Themes
description: Picking, following and editing themes.
---

A theme is a JSON file of design tokens. One theme restyles the sidebar, popups, panels, the launcher, toasts and the settings overlay at once.

- **Bundled themes** live in [`native/themes`](https://github.com/DympyDev/vijver/tree/main/native/themes) (compiled into the app): `unthemed` (the default: solid dark, Pond's classic look), `light` and `dark` (close to Windows 11's light and dark mode, glass, Segoe UI Variable), `sepia` (warm brown glass) and `grayscale` (solid neutral greys).
- **More themes** to copy into your themes folder are in [`examples/themes`](https://github.com/DympyDev/vijver/tree/main/examples/themes): `daylight`, `hazel`, `wisteria` and `north` (Pond's glass themes, Vijver's bundled set until November 2026) and `linen` (light glass). Hazel, Wisteria and North extend Daylight, so copy that one too.
- **The [theme gallery](/themes/)** shows all of these and the themes people share, each with a preview and **Open in Vijver** to install it in one click. Sharing your own: [Theme gallery](/use/theme-gallery/).
- **Your themes** go in `%APPDATA%\vijver\themes\<id>.json` (the file name is the id). The easiest way to make one is the theme editor (below); files you drop in that folder show up in **Settings → Appearance** the next time you open it. A user theme with a bundled id replaces the bundled one.

## Following Windows light and dark

**Settings → Appearance → Follow Windows light and dark** switches between two themes when Windows' app mode changes (Settings → Personalization → Colors → *Choose your app mode*). Turning it on puts the theme in use into the slot that suits it (a light theme into Light mode); *Choose the theme for* then picks which slot a click on a theme fills, and the tiles in either slot are marked. While following, saving a theme in the editor or `vijver ipc theme set <id>` fills the slot of the current mode. In `config.toml`:

```toml
theme = "unthemed"        # used while follow_windows is off

[appearance]
follow_windows = true
light = "light"
dark = "dark"
```

## The theme editor

In **Settings → Appearance**, hover a theme and choose **Customize** (bundled themes) or **Edit** (yours), or pick the **New theme** tile.

- Name, description, suggested wallpaper, the theme it's based on, and glass or solid style on the left, with a live preview.
- On the right, the semantic tokens in their sections (Base, Type, Cards, Panels, Overlay, Controls, Status), and a collapsed **Advanced** section with the per-element tokens (below), with a search box over all of them. Colours have a swatch with a colour picker (area, hue, opacity) and the value as text; radii, roundness and dim have a slider; fonts show a sample and suggest bundled and installed families as you type; gradients are edited as text. A dot marks tokens this theme sets; the reset arrow goes back to the inherited value (for an advanced token: back to following the semantic ones).
- **Start from colours** (above the sections): pick a background and an accent (and a text colour, automatic by default), and **Fill in colours** sets every colour from them in the theme's glass or solid style: text tinted by the background, cards, panels, controls, and status colours deep on a light background and bright on a dark one. Fine-tune from there.
- **Contrast:** text that's hard to read on its background (below 4.5:1, WCAG AA) gets a note under its row and a line under the buttons; clicking the line opens that token. Pairs checked: text and panel text on the panel fill, card text on the card fill, text on the accent. A see-through fill is checked over both a white and a black window behind it, and the worse counts.
- Changes show across the whole shell right away. **Undo** and **Redo** (the arrows next to Save, or Ctrl+Z, Ctrl+Y or Ctrl+Shift+Z, outside text fields) step through them; a slider drag or a run of typing is one step, and so is Fill in or Paste JSON. Leave the editor (Escape or the back button) without saving and everything returns to the saved theme.
- **Save** writes a user theme with only the tokens you changed (customizing a bundled theme always makes a new one); **Save as new** forks a theme of yours. Below them, **Copy JSON** and **Paste JSON** share themes through the clipboard, **Folder** opens the themes folder, and **Delete** removes a theme of yours after asking in the same place.

## In your browser

The [online theme editor](/themes/editor/) is the same editor in a web page, with a preview of the sidebar, a panel and the launcher: start from any bundled or example theme, or from two colours, and see the contrast check as you go. The page's address holds your theme, so copying it shares the theme. When it's ready:

- **Open in Vijver** installs it: Vijver (0.5 or later) shows the theme's name and asks before it saves it to your themes folder, then you can use it at once. If the theme suggests a wallpaper (a gradient, or a link to an image the preview shows), *Install and use* sets that too, unless you turn off *Set its wallpaper too*. The question stays until you answer it or close Settings. Afterwards, **Settings → Appearance → Installed from theme links** lists the themes you installed this way, with when, **Use** and **Remove**.
- **Download** saves the file, to put in `%APPDATA%\vijver\themes` yourself.
- **Copy JSON** puts it on the clipboard, for **Paste JSON** in Vijver's own editor.
- **Submit to the gallery** shares it with everyone: see [Theme gallery](/use/theme-gallery/).

The file format and every token: [Theme tokens](/reference/theme-tokens/).
