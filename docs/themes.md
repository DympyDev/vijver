# Themes

A theme is a JSON file of design tokens. Vijver turns every token into a CSS variable (`--<token>`) in all its windows, so a theme restyles the sidebar, popups, panels, the launcher, toasts and the settings overlay at once.

- **Bundled themes** live in [`src-tauri/themes`](../src-tauri/themes): `daylight` (the default), `hazel`, `wisteria`, `north`, `linen` (light) and `unthemed`.
- **Your themes** go in `%APPDATA%\vijver\themes\<id>.json` (the file name is the id). The easiest way to make one is the theme editor (below); files you drop in that folder show up in **Settings → Appearance** right away too. A user theme with a bundled id replaces the bundled one.
- `%APPDATA%\vijver\user.css` is applied after every theme, for anything tokens don't cover.

## The theme editor

In **Settings → Appearance**, hover a theme and choose **Customize** (bundled themes) or **Edit** (yours), or pick the **New theme** tile.

- Name, description, the theme it's based on, and glass or solid style on the left, with a live preview.
- On the right, the semantic tokens in five sections (Base, Cards, Panels, Overlay, Controls), and a collapsed **Advanced** section with every per-element token, with a search box over both. Colours have a swatch (the system colour picker), an opacity slider and the CSS value; radii, roundness and dim have a slider; gradients are edited as text. A dot marks tokens this theme sets; the reset arrow goes back to the inherited value (for an advanced token: back to following the semantic ones).
- Changes show across the whole shell right away. Leave the editor (Escape or the back button) without saving and everything returns to the saved theme.
- **Save** writes a user theme with only the tokens you changed (customizing a bundled theme always makes a new one); **Save as new** forks a theme of yours; **Delete** removes it (click twice). **Copy JSON** and **Paste JSON** share themes through the clipboard; **Themes folder** opens the folder.

## Format 2

```json
{
  "format": 2,
  "label": "Ember",
  "description": "Glass with a warm red tint.",
  "style": "glass",
  "extends": "hazel",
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
| `format` | `2` (semantic tokens). Format 1 files still load: their per-element tokens act as overrides (see below). |
| `label` | Name shown in the picker. Defaults to the id. |
| `description` | One line, shown as the tile's tooltip. |
| `style` | `"glass"`: sidebar cards are translucent over the blurred wallpaper, popups and the settings overlay get acrylic. `"solid"`: opaque cards. Inherited when left out. (`"translucent": true/false` from before format 1 still works.) |
| `extends` | Another theme id (bundled or yours) to start from. |
| `tokens` | Only what this theme changes. |

**Inheritance:** a theme starts from `extends`, and anything still missing comes from Daylight, so every theme covers every surface even if it sets one token. Ids starting with `_` are hidden from the picker, for building blocks other themes extend.

Values are CSS: colours (`#RRGGBB`, `rgba(…)`), gradients (`linear-gradient(…)` or `none`) and numbers. Radii are numbers in pixels.

## Semantic tokens

A theme sets a small set of semantic tokens; everything else follows from them. Daylight's values are in [`daylight.json`](../src-tauri/themes/daylight.json).

| Section | Tokens | Used by |
|---|---|---|
| Base | `text`, `accent`, `on-accent` (text on the accent), `outline` | everywhere |
| Type | `font` (text), `font-display` (headings and serif labels), `font-clock` (the sidebar clock) | every window |
| Cards | `card-fill`, `card-hover-fill`, `card-outline`, `card-text`, `card-control`, `card-control-hover`, `card-control-selected`, `card-radius`, `card-sheen`, `card-backdrop`, `card-blur`, `card-saturation` | everything in the sidebar: clock, minimap, media, notifications, bottom controls |
| Panels | `panel-fill`, `panel-gradient` (replaces the fill when not `none`), `panel-outline`, `panel-text`, `panel-row`, `panel-row-hover`, `panel-control`, `panel-radius` | popups (calendar, battery, Wi-Fi, sound, Bluetooth, notification center), the launcher, toasts, feedback and the settings pages |
| Overlay | `overlay-dim` (0–1) | the settings overlay's backdrop |
| Controls | `control-fill`, `control-track`, `control-roundness` | sliders, toggles, buttons and minimap icons |
| Status | `status-good`, `status-warning`, `status-caution`, `status-danger`, `status-special` | battery (charging, low, very low, critical), power modes (Eco, Performance, Balanced), session buttons, toggles (on, off), widget states (running, waiting, paused, errors) and the update badge |

**Glass.** On a glass theme a card is `card-fill` at its own opacity over whatever is behind the sidebar: the opacity is the transparency (Daylight 0.82, readable over a white window). `card-sheen` (0–1) adds a light diagonal highlight. With `card-backdrop` set to `"wallpaper"` (the editor's *Behind glass: Wallpaper*) the cards show a blurred copy of your wallpaper instead of the windows behind, as Pond does, drawn with `card-blur` (px) and `card-saturation` (1 = unchanged). The windows behind the sidebar can't be blurred: a page's `backdrop-filter` can't reach outside its own window, and Windows' own blur (acrylic, blur-behind) ignores the card-shaped window region and turns flat grey on a window that is never focused.

**Type.** Font tokens are family names, e.g. `"font": "Bahnschrift"`, or a list with fallbacks (`"Bahnschrift, Segoe UI"`); Vijver quotes each name. Use any installed font (the editor suggests them) or one Vijver bundles: Onest, Instrument Serif, Advent Pro, IBM Plex Mono. A family that isn't installed falls back to Segoe UI (Georgia for headings), so a theme shared with someone who lacks the font still works. Daylight uses Onest, Instrument Serif and Advent Pro. Code-like values (the editor's fields, the update log) keep IBM Plex Mono.

**Shape.** `card-radius` (0–28 px, Daylight 16) rounds the sidebar cards and the buttons on them in proportion. `panel-radius` (0–16 px, Daylight 8) rounds rows, fields and cards inside panels and settings. `control-roundness` runs from `0` (square toggles, sliders and icons) to `1` (round, as in Pond).

Popup windows themselves are rounded by Windows (DWM), which only draws 0, 4 or 8 px corners: `panel-radius` 0 gives square windows, 1–6 small (4 px) corners, 7 and up round (8 px) corners. Their contents use the same value (`--panel-window-radius`) so the edges line up.

**Light themes.** A theme is light when its `panel-fill` is (relative luminance above 0.4); nothing else needs setting. Shades derived from the text then mix towards white instead of black, the settings overlay dims to a pale tint, native controls and scrollbars switch to light, Pond's white illustrations are inverted, and Windows' blur behind the settings overlay gets a light tint. Give a light theme deeper status colours than Daylight's (Linen uses `#4C8A1C` for good, `#CC3B3B` for danger) so they read on light cards; glyphs and text on them follow automatically. [`linen.json`](../src-tauri/themes/linen.json) is a complete example.

A new feature should use the semantic variables (`--card-fill`, `--panel-row`, `--card-radius`, …) directly, so every theme covers it without new tokens.

## Advanced: per-element tokens

Every element's own colour (`sidebar-divider`, `workspace-active-ring`, `notification-close-fill`, …) is derived from the semantic tokens in [`src/lib/theme/derive.ts`](../src/lib/theme/derive.ts), mostly as a semantic colour at some opacity. A theme can still set any of them itself, which overrides the derived value; the editor lists them under **Advanced**. By area:

| Area | Tokens |
|---|---|
| Base | `selection`, `border`, `surface`, `error-text`, `row-hover`, `select-fill`, `control-hover`, `field-focus`, `accordion-row` |
| Sidebar | `sidebar-background` (solid cards), `sidebar-card-fill`, `sidebar-card-hover-fill`, `sidebar-card-outline`, `sidebar-foreground`, `sidebar-border`, `sidebar-divider`, `sidebar-inner-outline`, `sidebar-slider-track`, `sidebar-button-rest`, `sidebar-button-hover`, `sidebar-button-selected`, `clock-chip-border`, `install-hover`, `feedback-dot-off`, `inline-fill`, `inline-hover-fill` |
| Minimap | `workspace-active-indicator-color`, `workspace-active-ring`, `workspace-collapsed-active`, `workspace-control-hover`, `workspace-icon-outline`, `workspace-launcher-active`, `workspace-placeholder-color`, `workspace-number-background`, `workspace-number-text`, `workspace-number-drag-background`, `workspace-drag-background`, `workspace-drop-fill`, `workspace-drop-stroke` |
| Panels | `panel-surface`, `panel-border`, `drawer-fill`, `drawer-hover`, `drawer-row-hover`, `drawer-slider-track`, `close-fill`, `close-border`, `close-glyph`, `close-hover`, `close-hover-border`, `close-hover-glyph`, `calendar-gradient`, `today-fill`, `week-fill` |
| Notifications | `notification-text`, `notification-title`, `notification-hover`, `notification-close-fill`, `notification-close-hover`, `dismiss-glyph`, `dismiss-hover-glyph` |
| Settings overlay | `overlay-opacity`, `overlay-tint`, `menu-card`, `menu-card-hover`, `menu-card-border`, `menu-card-hover-border`, `menu-card-hover-gradient`, `menu-control`, `modal-surface`, `modal-gradient`, `modal-border`, `session-control` |
| Controls | `slider-fill`, `slider-track`, `slider-bubble`, `slider-bubble-text`, `toggle-on`, `toggle-on-glyph`, `toggle-off`, `toggle-off-glyph` |
| Status | `on-status` (text on a status colour), `battery-charging`, `battery-low`, `battery-very-low`, `battery-critical`, `power-eco`, `power-balanced`, `power-performance`, `session-lock`, `session-sleep`, `session-restart`, `session-power`, `session-lock-control`, `session-sleep-control`, `session-restart-control`, `session-power-control`, `session-glyph`, `update-available`, `update-complete` |
