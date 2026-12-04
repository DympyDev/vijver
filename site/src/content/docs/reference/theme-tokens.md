---
title: Theme tokens
description: The theme file format and every token a theme can set.
---

A theme is a JSON file in `%APPDATA%\vijver\themes\<id>.json`; the file name is its id. How to pick and edit themes: [Themes](/use/themes/); to make one in your browser: the [theme editor](/themes/editor/).

## The theme file

```json
{
  "format": 2,
  "label": "Ember",
  "description": "Glass with a warm red tint.",
  "style": "glass",
  "extends": "sepia",
  "tokens": {
    "accent": "#FF8A65",
    "card-fill": "rgba(60, 20, 12, 0.34)",
    "card-radius": 12,
    "control-roundness": 0.3
  }
}
```

| Field | |
|---|---|
| `format` | The version of the file format: `2`, the current one (`1` was the format of Vijver's early prototype). Vijver writes it in every theme it saves, so a later format can tell files apart; leave it as it is. |
| `label` | Name shown in the picker. Defaults to the id. |
| `description` | One line, shown as the tile's tooltip. |
| `style` | `"glass"`: sidebar cards are translucent over a blur of what's behind them, popups and the settings overlay get the system blur too. `"solid"`: opaque cards. Inherited when left out. |
| `extends` | Another theme id (bundled or yours) to start from. |
| `wallpaper` | A wallpaper that suits the theme (optional): an image file, absolute (`%SystemRoot%`-style variables work) or next to the theme file, a CSS `linear-gradient(<angle>deg, <colour> <pos>%, …)` that Vijver renders at the screen's size, or an `https://` link to a JPEG, PNG or BMP image. **Settings → Appearance** shows it for the theme in use, with **Use** to make it the desktop wallpaper; nothing changes until you click it. A link's image is downloaded only then (up to 25 MB, https only, checked to be an image), into `%LOCALAPPDATA%\vijver\wallpapers`, and the row says which site it comes from before you do. Themes installed from a link may suggest a gradient or a link, never a file on your PC. A theme without one suggests the wallpaper of the theme it extends. Light and Dark suggest Windows 11's own Bloom wallpapers; the others suggest gradients in their colours. |
| `author` | Who made it: `{ "name": "…", "url": "https://…" }` (`url` optional). The [theme gallery](/use/theme-gallery/) needs it to credit you; Vijver itself ignores it. |
| `tokens` | Only what this theme changes. |

**Inheritance:** a theme starts from `extends`, and anything still missing comes from Unthemed (which sets every semantic token), so every theme covers every surface even if it sets one token. Ids starting with `_` are hidden from the picker, for building blocks other themes extend.

Values are CSS: colours (`#RRGGBB`, `rgba(…)`), gradients (`linear-gradient(…)` or `none`) and numbers. Radii are numbers in pixels.

## Semantic tokens

A theme sets a small set of semantic tokens; everything else follows from them. Unthemed's values, the base for every theme, are in [`unthemed.json`](https://github.com/DympyDev/vijver/blob/main/native/themes/unthemed.json).

| Section | Tokens | Used by |
|---|---|---|
| Base | `text`, `accent`, `on-accent` (text on the accent), `outline` | everywhere |
| Type | `font` (text), `font-display` (headings and serif labels), `font-clock` (the sidebar clock), `icon-weight` (`thin`, `light`, `regular`, `bold`, `fill` or `duotone`) | every window |
| Cards | `card-fill`, `card-hover-fill`, `card-outline`, `card-text`, `card-control`, `card-control-hover`, `card-control-selected`, `card-radius`, `card-sheen`, `card-backdrop`, `card-blur`, `card-saturation` | everything in the sidebar: clock, minimap, media, notifications, bottom controls |
| Panels | `panel-fill`, `panel-gradient` (replaces the fill when not `none`), `panel-outline`, `panel-text`, `panel-row`, `panel-row-hover`, `panel-control`, `panel-radius` | popups (calendar, battery, Wi-Fi, sound, Bluetooth, notification center), the launcher, toasts, feedback and the settings pages |
| Overlay | `overlay-dim` (0–1) | the settings overlay's backdrop |
| Controls | `control-fill`, `control-track`, `control-roundness` | sliders, toggles, buttons and minimap icons |
| Status | `status-good`, `status-warning`, `status-caution`, `status-danger`, `status-special` | battery (charging, low, very low, critical), power modes (Eco, Performance, Balanced), session buttons, toggles (on, off), widget states (running, waiting, paused, errors) and the update badge |

**Glass.** On a glass theme a card is `card-fill` at its own opacity over whatever is behind the sidebar: the opacity is the transparency (Dark uses 0.84, readable over a white window). `card-sheen` (0–1) adds a light diagonal highlight. Under the tint, each card has the system's blur of whatever is behind it (Windows 11), cut to the card's own shape. With `card-backdrop` set to `"wallpaper"` (the editor's *Behind glass: Wallpaper*) the cards show a blurred copy of your wallpaper instead of the windows behind, as Pond does, drawn with `card-blur` (px) and `card-saturation` (1 = unchanged); those two only shape the wallpaper copy.

**Windows accent.** Any colour token can be `"windows"`: it takes the accent colour from Windows (Settings → Personalization → Colors), in the shade Windows 11 uses on the theme's surfaces (a darker one on light themes, a lighter one on dark themes), and changes with it live. `"on-accent": "auto"` picks black or white, whichever reads better on the accent. Light and Dark use both for `accent`, `on-accent` and `control-fill`.

**Type.** Font tokens are family names, e.g. `"font": "Bahnschrift"`, or a list with fallbacks (`"Bahnschrift, Segoe UI"`); Vijver quotes each name. Use any installed font (the editor suggests them) or one Vijver bundles: Onest, Instrument Serif, Advent Pro. A family that isn't installed falls back to Segoe UI, so a theme shared with someone who lacks the font still works. Unthemed, Sepia and Grayscale use Onest, Instrument Serif and Advent Pro; Light and Dark use Segoe UI Variable Text and Display, as Windows 11 does. Code-like values (the editor's fields) use Consolas.

**Icons.** Vijver's icons are [Phosphor](https://phosphoricons.com) (MIT), in the weight `icon-weight` names: `"regular"` by default (Unthemed, Light, Dark, Sepia, Grayscale), `"fill"` in the Pond example themes (closest to Pond's solid glyphs). A few tiny glyphs keep one weight whatever the theme says (the battery's bolt and plus, the checkmarks), and the selected power mode is always filled.

**Shape.** `card-radius` (0–28 px, Unthemed 16, Light and Dark 8) rounds the sidebar cards and the buttons on them in proportion. `panel-radius` (0–16 px, Unthemed 8) rounds rows, fields and cards inside panels and settings. `control-roundness` runs from `0` (square toggles, sliders and icons) to `1` (round, as in Pond).

Popups draw their own rounded panel (and the blur under it on glass themes), so `panel-radius` rounds them exactly, at any value.

**Light themes.** A theme is light when its `panel-fill` is (relative luminance above 0.4); nothing else needs setting. Shades derived from the text then mix towards white instead of black, the settings overlay dims to a pale tint, and the white icons turn dark. Give a light theme deeper status colours than a dark one's (Light uses `#0F7B0F` for good, `#C42B1C` for danger) so they read on light cards; glyphs and text on them follow automatically. [`light.json`](https://github.com/DympyDev/vijver/blob/main/native/themes/light.json) is a complete example.


## Advanced: per-element tokens

A theme can also restyle single parts of the shell with these per-element colours (the editor's **Advanced** section). Each one, left unset, is drawn from the semantic tokens as shown, so a theme only sets the ones it wants to change. They're defined in one table, `elements!` in [`native/src/theme.rs`](https://github.com/DympyDev/vijver/blob/main/native/src/theme.rs).

| Area | Token | Part | Default |
|---|---|---|---|
| Sidebar | `sidebar-divider` | Divider lines in cards | `card-text` at 0.1 |
| | `sidebar-row-hover` | Hovered rows (installs, Docker, Claude Code) | `card-text` at 0.05 |
| | `clock-chip-border` | The clock's date chip | `card-text` at 0.15 |
| | `sidebar-slider-track` | The volume feedback slider's track | `card-text` at 0.2 |
| Minimap | `workspace-focus-ring` | Ring around the focused window | `accent` |
| | `workspace-active-ring` | Ring on an empty active workspace | `card-outline` |
| | `workspace-number-background`, `workspace-number-text` | The workspace number | `card-text` mixed into the card's ground; `card-text` |
| | `workspace-drop-fill`, `workspace-drop-stroke` | Drop target while dragging a window | `card-text` at 0.2 (fill on glass only) |
| Controls | `slider-fill`, `slider-track` | Sliders in panels and settings | `control-fill`, `control-track` |
| | `toggle-on`, `toggle-off` | Toggle knobs | `status-good`; `status-danger` (paler on dark themes) |
| | `meter-fill`, `meter-track` | System monitor meters | `accent`; `card-text` at 0.15 |
| Panels | `today-fill`, `week-fill` | Calendar: today, this week | `accent`; `panel-text` at 0.06 |
| | `launcher-selected` | The launcher's selected row | `panel-text` at 0.12 |
| | `notification-close-fill`, `notification-close-hover` | A notification's dismiss button | pale `accent`; `accent` |
| Settings | `overlay-tint` | The overlay's dim colour (its strength is `overlay-dim`) | near black, or a pale tint on light themes |
| | `menu-card`, `menu-card-hover` | Category cards and session buttons | `panel-text` at 0.12 / 0.2 (light themes: `panel-fill`) |
| | `session-lock`, `session-sleep`, `session-restart`, `session-power` | Session buttons | `status-warning`, `status-special`, `status-good`, `status-danger` |
| Status | `battery-charging`, `battery-critical` | Battery bar and panel; critical is 10% or less | `status-good`, `status-danger` |
| | `power-eco`, `power-balanced`, `power-performance` | Power modes | `status-good`, `status-special`, `status-warning` |
| | `update-available` | The updates badge | `accent` |

Any colour value works here, including `"windows"`. A token Vijver doesn't know (a typo, say) changes nothing; the editor lists it under *Not used*, where you can reset it.

## For tools and AI assistants

Everything here is also available as plain data, so a script or an AI assistant can make a theme without reading this page:

- **The schema**: [`/schema/theme.json`](/schema/theme.json), a JSON Schema of a theme file with every token, its kind, range and what it styles. It's built from the same token list Vijver uses.
- **The themes**: [`/themes/index.json`](/themes/index.json) lists Vijver's bundled themes and the examples, each as a plain theme file at `/themes/<id>.json` (for example [`/themes/sepia.json`](/themes/sepia.json)), to read or start from.
- **This documentation as text**: [`/llms.txt`](/llms.txt) and [`/llms-full.txt`](/llms-full.txt).

To try a theme, paste its JSON into the [theme editor](/themes/editor/) (*Open a theme…*): the preview shows it, the contrast check runs, and *Open in Vijver* installs it.

A good prompt names the file format and points at the schema: *"Make a Vijver theme (JSON, format 2, see https://vijver-shell.app/schema/theme.json) that extends `dark`, with a deep green accent and warm card text."*
