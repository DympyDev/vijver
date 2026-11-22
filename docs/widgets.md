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
| `shortcuts` | `apps` | pinned apps, Start-menu app ids (pick them in Settings), up to 16 | `[]` |
| | `rows`, `columns` | grid size, 1–4 rows and 2–4 columns | `2`, `3` |
| `stopwatch` | `mode` | `"stopwatch"` or `"timer"` | `"stopwatch"` |
| | `seconds` | show seconds on the stopwatch | `true` |
| | `today` | show today's total (click it to open the work log) | `true` |
| | `minutes` | timer length, 1–120 | `25` |
| `system` | `interval` | seconds between samples, 1–10 | `2` |
| | `gpu`, `network`, `graphs` | GPU row, download/upload rows, sparklines | `true` |
| `weather` | `place` | a town or city, looked up with Open-Meteo | `""` |
| | `units` | `"metric"` (°C, km/h) or `"imperial"` (°F, mph) | `"metric"` |
| | `forecast` | `"hours"`, `"days"` or `"none"` | `"hours"` |

New widgets start hidden: turn them on in Settings → Appearance → Sidebar (or add their names to `[sidebar] cards`).

## Widget notes

- **Shortcuts** launches pinned apps the way the launcher does. Pin them in the widget's settings (search, then Enter or click); an app that's no longer installed shows faded.
- **Stopwatch** keeps running across restarts (`stopwatch.json` in the config folder). Every stretch between start and pause (or reset, or a label change) is appended to `stopwatch-log.csv` there: start and end in UTC, hours, and the label you typed ("What are you working on?"). The card's "Today" total counts today's stretches. The timer beeps and flashes when it's done; click it to dismiss. Both can be driven from a hotkey: `vijver.exe ipc stopwatch toggle|reset|label <text>` and `vijver.exe ipc timer start [minutes]|cancel`.
- **System monitor** samples CPU (system times), memory, the GPU's 3D engine (the performance counter Task Manager uses) and network throughput on physical adapters, only while the widget is in the sidebar.
- **Weather** comes from [Open-Meteo](https://open-meteo.com) (free, no account): the place name goes to its geocoding API, the coordinates to its forecast API, every 30 minutes while the widget is shown. Nothing else is sent.

## Adding a widget or a setting

1. The card component goes in `src/lib/cards/` and gets a name in `registry.ts`.
2. Its title, description and settings go in `src/lib/cards/widgets.ts`. Each setting is a `toggle`, a `choice` (with options), a `number` (with a range, and optionally a unit and a label for 0), `text`, or `apps` (a list of pinned Start-menu apps). Settings shows them without further work.
3. The card reads its values with `widgetSettings("<name>")` inside a `$derived`, so changes apply live.
4. A setting that Rust needs (like `media.hide_after`) is read with `config::widget_number(app, "<name>", "<key>", default)`, with the same default as in `widgets.ts`.

Rust stores `[widgets.*]` without knowing the settings, so a new widget needs no Rust change unless its behaviour lives there. Writes from Settings are limited to `widgets.<name>.<key>` with plain lowercase names and a boolean, short string, number or a list of up to 64 short strings.
