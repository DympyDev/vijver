# Widgets

The sidebar's top stack is a list of widgets (cards). Which ones show, in what order, and each one's own settings are in **Settings → Appearance → Sidebar**, and in `config.toml`.

```toml
[sidebar]
cards = ["clock", "workspaces", "media", "notifications", "installs"]

[widgets.clock]
hours = "24"

[widgets.media]
hide_after = 0
```

A setting you never changed isn't written; the widget uses its default. A value of the wrong type (a typo in the file) also falls back to the default.

## Settings

| Widget | Setting | Values | Default |
|---|---|---|---|
| `clock` | `hours` | `"system"` (as Windows), `"24"`, `"12"` | `"system"` |
| | `battery` | show the battery on devices that have one | `true` |
| `workspaces` | `spare_row` | an empty workspace row to start a new workspace from | `true` |
| | `min_rows` | rows of room the card keeps, 1–6 | `3` |
| `media` | `hide_after` | minutes the card stays after playback stops; `0` keeps it while a player is open | `10` |
| `notifications` | `app_icons` | icons of the apps with recent notifications | `true` |
| `installs` | `keep_finished` | seconds a finished install stays on the card, 5–300 | `30` |

## Adding a widget or a setting

1. The card component goes in `src/lib/cards/` and gets a name in `registry.ts`.
2. Its title, description and settings go in `src/lib/cards/widgets.ts`. Each setting is a `toggle`, a `choice` (with options) or a `number` (with a range, and optionally a unit and a label for 0). Settings shows them without further work.
3. The card reads its values with `widgetSettings("<name>")` inside a `$derived`, so changes apply live.
4. A setting that Rust needs (like `media.hide_after`) is read with `config::widget_number(app, "<name>", "<key>", default)`, with the same default as in `widgets.ts`.

Rust stores `[widgets.*]` without knowing the settings, so a new widget needs no Rust change unless its behaviour lives there. Writes from Settings are limited to `widgets.<name>.<key>` with plain lowercase names and a boolean, short string or number.
