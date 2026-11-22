# Themes

A theme is a JSON file of design tokens. Vijver turns every token into a CSS variable (`--<token>`) in all its windows, so a theme restyles the sidebar, popups, panels, the launcher, toasts and the settings overlay at once.

- **Bundled themes** live in [`src-tauri/themes`](../src-tauri/themes): `daylight` (the default), `hazel`, `wisteria`, `north` and `unthemed`.
- **Your themes** go in `%APPDATA%\vijver\themes\<id>.json` (the file name is the id). They show up in **Settings → Appearance** right away; the "Add a theme" tile opens that folder. A user theme with a bundled id replaces the bundled one.
- `%APPDATA%\vijver\user.css` is applied after every theme, for anything tokens don't cover.

## Format 1

```json
{
  "format": 1,
  "label": "Ember",
  "description": "Glass with a warm red tint.",
  "style": "glass",
  "extends": "hazel",
  "tokens": {
    "accent": "#FF8A65",
    "sidebar-card-fill": "rgba(60, 20, 12, 0.34)"
  }
}
```

| Field | |
|---|---|
| `format` | `1`. Lets Vijver migrate themes if the format changes. |
| `label` | Name shown in the picker. Defaults to the id. |
| `description` | One line, shown as the tile's tooltip. |
| `style` | `"glass"`: sidebar cards are translucent over the blurred wallpaper, popups and the settings overlay get acrylic. `"solid"`: opaque cards. Inherited when left out. (`"translucent": true/false` from before format 1 still works.) |
| `extends` | Another theme id (bundled or yours) to start from. |
| `tokens` | Only what this theme changes. |

**Inheritance:** a theme starts from `extends`, and anything still missing comes from Daylight, so every theme covers every surface even if it sets one token. Ids starting with `_` are hidden from the picker, for building blocks other themes extend.

Values are CSS: colours (`#RRGGBB`, `rgba(…)`), gradients (`linear-gradient(…)` or `none`) and numbers.

## Tokens

The full list with Daylight's values is [`daylight.json`](../src-tauri/themes/daylight.json). By area:

| Area | Tokens |
|---|---|
| Base | `text`, `surface`, `accent`, `selection`, `border`, `outline`, `error-text`, `row-hover`, `select-fill`, `control-hover`, `field-focus` |
| Sidebar | `sidebar-background` (solid cards), `sidebar-card-fill`, `sidebar-card-hover-fill`, `sidebar-card-outline` (glass cards), `sidebar-foreground`, `sidebar-border`, `sidebar-divider`, `sidebar-inner-outline`, `sidebar-slider-track`, `sidebar-button-rest`, `sidebar-button-hover`, `sidebar-button-selected`, `clock-chip-border` |
| Minimap | `workspace-active-indicator-color`, `workspace-active-ring`, `workspace-collapsed-active`, `workspace-control-hover`, `workspace-icon-outline`, `workspace-launcher-active`, `workspace-placeholder-color`, `workspace-number-background`, `workspace-number-text`, `workspace-number-drag-background`, `workspace-drag-background`, `workspace-drop-fill`, `workspace-drop-stroke` |
| Panels and popups | `panel-surface`, `panel-gradient`, `panel-border`, `drawer-fill`, `drawer-hover`, `drawer-row-hover`, `drawer-slider-track`, `accordion-row`, `close-fill`, `close-border`, `close-glyph`, `close-hover`, `close-hover-border`, `close-hover-glyph` |
| Calendar | `calendar-gradient`, `today-fill`, `week-fill` |
| Notifications | `notification-text`, `notification-title`, `notification-hover`, `notification-close-fill`, `notification-close-hover`, `dismiss-glyph`, `dismiss-hover-glyph`, `inline-fill`, `inline-hover-fill` |
| Settings overlay | `overlay-opacity`, `menu-card`, `menu-card-border`, `menu-card-hover`, `menu-card-hover-border`, `menu-card-hover-gradient`, `menu-control`, `modal-surface`, `modal-gradient`, `modal-border`, `session-control` |
| Controls | `slider-fill`, `slider-track`, `slider-bubble`, `install-hover`, `feedback-dot-off` |

A glass theme's sidebar character comes mostly from `sidebar-card-fill` (a dark tint over the blurred wallpaper) and the light tints in `sidebar-card-outline`, `sidebar-divider`, `sidebar-button-*` and `workspace-*`; see Hazel, Wisteria and North for examples.

Status colours (battery, power modes, session buttons, toggles, update badge) are fixed for now.
