---
title: Widget API
description: Make a third-party widget for Vijver's sidebar in TSX.
---

A third-party widget is a folder with a `widget.json` and one TSX module. Vijver compiles the module itself (no Node, no build step), runs it in a sandboxed engine of its own inside its card, and gives it Vijver's theme and controls, so it looks like the built-in cards under every theme. The [Counter example](https://github.com/DympyDev/vijver/tree/main/examples/widgets/counter) is a complete one in about 40 lines, and the [Checklist](https://github.com/DympyDev/vijver/tree/main/examples/widgets/checklist) uses every `vijver/ui` component. To start one, see it live in your sidebar while you write it, and pack it to share: [Make a widget](/build/make-a-widget/) (`vijver widget new`, `dev`, `check`, `pack`). How to make one look and behave like part of Vijver: [Widget guidelines](/build/widget-guidelines/).

## The folder

Widgets live in `%APPDATA%\vijver\widgets\<folder>\`, picked up live. Install one from a .zip in **Settings → Sidebar** (it's unpacked and checked first, and shown with what it will ask for), or copy the folder there. Add it under *Add widgets* on the same page; click it for its page, with its permissions and settings.

```text
counter\
  widget.json   the manifest
  index.tsx     the widget
  icon.svg      optional: shown on the collapsed card
```

## widget.json

```json
{
  "id": "counter",
  "name": "Counter",
  "version": "2.0.0",
  "author": "Vijver example",
  "description": "A tally counter that remembers its count.",
  "entry": "index.tsx",
  "height": 84,
  "settings": [
    { "key": "label", "label": "Label", "kind": "text", "default": "Counter" },
    { "key": "step", "label": "Step", "kind": "number", "default": 1, "min": 1, "max": 10, "step": 1 }
  ],
  "capabilities": { "openUrl": { "schemes": ["https"] } }
}
```

| Field | What |
|---|---|
| `id`, `name`, `version`, `author`, `description` | Who it is. `id` is lowercase letters, digits, `-` or `_` (at most 40), not a built-in widget's name; `name` is required. |
| `entry` | The TSX module (default `index.tsx` beside the manifest). |
| `panel` | Optional flyout panel beside the card: `"panel.tsx"` or `{ "entry": "panel.tsx", "width": 360, "height": 420 }` (340 × 380 by default; width 200 to 640, height 120 to 680). Opened from the widget with `host.post("panel", "toggle")` (and by clicking the collapsed card). |
| `height` | The card's height while expanded, in points (default 84); the widget can change it while it runs (`host.post("height", n)`, below). |
| `icon` | An image in the folder, shown on the collapsed card (its name's initial otherwise). An SVG is drawn in the card's text colour, as Vijver's own icons are; a PNG or JPEG as it is. |
| `collapsed` | `"custom"` keeps the widget's own view while the sidebar is collapsed, instead of the icon and badge. |
| `settings` | Its settings, shown in Settings and stored in `config.toml` under `[widgets.<id>]`: `toggle`, `text`, `number` (with `min`, `max`, `step`) or `choice` (with `options`), each with a `default` and optionally a `note`. |
| `capabilities` | What the engine may do beyond drawing: `openUrl` (with `schemes`), `network` (with `hosts`, after you allow it). |
| `permissions` | What needs your OK: `fetch` (https hosts), `exec` (programs it may run), and `open: true` for opening links. |
| `backend` | `{ "program": "…", "args": [ … ] }`: a helper program Vijver keeps running while the widget is shown (below). |
| `commands` | Commands it takes from the command line, name → what it does: `{ "refresh": "Fetch the list again" }` (below). Names are lowercase letters, digits, `-` or `_`. |
| `updates` | An HTTPS URL for a small JSON file such as `{ "version": "2.1.0", "download": "https://…/counter.zip", "notes": "…" }`. Optionally add `sha256` with the ZIP’s 64 hexadecimal digest characters. Vijver checks the digest when supplied and requires the downloaded widget’s ID and version to match. |

## The module

The module's default export is the widget's component. It imports from three UI sets: `nsh` (views, text, signals, `Storage`, `host`, `token`, `openUrl`), `nsh/base` (controls such as `Input`) and `vijver/ui` (Vijver's own components); and from the standard modules such as `crypto` (hashes, random values, Web Crypto: `crypto.randomUUID()`, `crypto.subtle`) and `zlib`. `vijver widget types` writes the TypeScript declarations of all of them for your editor ([Make a widget](/build/make-a-widget/#types-in-your-editor)). Style with `style={{ … }}` and theme tokens; Tailwind classes aren't available to single-module widgets.

```tsx
import { host, signal, Storage, Text, token, View } from "nsh";
import { StepButton } from "vijver/ui";

export default function Counter() {
  const settings = signal(host.params.settings ?? {});
  host.on("settings", (s) => settings.set(s));
  const count = signal(0);
  Storage.getItem("count").then((v) => count.set(Number(v ?? 0) || 0));
  const add = () => {
    count.set(count() + 1);
    Storage.setItem("count", String(count()));
    host.post("badge", String(count()));
  };
  return (
    <View style={{ flex: 1, padding: 12, gap: 4 }}>
      <Text style={{ fontSize: 11, color: token("card-text"), opacity: 0.6 }}>{settings().label || "Counter"}</Text>
      <StepButton glyph="+" selected onPress={add} />
    </View>
  );
}
```

- **Theme.** `token("<name>")` gives Vijver's tokens, updated live when the theme changes: `card-fill`, `card-text`, `card-outline`, `card-control`, `card-control-hover`, `card-control-selected`, `card-radius`, `panel-fill`, `panel-text`, `panel-outline`, `panel-radius`, `control-roundness`, `accent`, `on-accent`, `text`, `font`, `font-display`, `font-clock`, `status-good`, `status-warning`, `status-caution`, `status-danger`, `status-special` (and the shadcn-style `background`, `foreground`, `primary`, `muted-foreground`, `border`, `radius`). The card is drawn opaque behind the widget in `card-fill` (and a panel in `panel-fill`).
- **`vijver/ui`.** The sidebar's own controls, in the theme's colours (every prop and event, with pictures: [vijver/ui](/build/vijver-ui/)): `Label` (`text`, `variant`: `caption`, `body`, `title`, `value`; `lines`, `status`), text in the sidebar's type scale. `Row` (`title`, `detail`, `status`, `selected`, `onPress`): a 28 px list row. `Toggle` (`value`, `onChange` with `{ value }`): Vijver's switch. `StepButton` (`glyph`, `selected`, `onPress`): the round step button. `Meter` (`value` 0–1, `status`: `good`, `warning`, `caution`, `danger`, `special`): a 4 px level bar. `Field` (`value`, `placeholder`, `onChange` and `onSubmit` with `{ value }`): a text field. `Segmented` (`options`, `value`, `onChange` with `{ value }`): one of a few options. `Tile` (`glyph`, `on`, `title`, `onPress`): a round switch, four to a card.
- **Settings.** `host.params.settings` holds the values when it starts (defaults under what you set); `host.on("settings", …)` hears every change.
- **Badge.** `host.post("badge", "3")` shows up to four characters on the collapsed card; `null` clears it.
- **Height.** `host.post("height", 160)` sets the card's height while expanded, from 32 to 480 points (the view inside is 2 points shorter: the card's outline); inside a panel, it sets the panel's height from 120 to 680 points; `null` goes back to the manifest's `height`. For content that grows and shrinks, such as a list.
- **Panel & sync.** A widget with `"panel"` in `widget.json` opens, closes or toggles its flyout panel beside its card with `host.post("panel", "toggle")` (or `true`, `false`, or `{ action: "toggle" | "open" | "close", state }`). A panel takes the keyboard, so opening one works only right after you click the widget (on its card or in its panel); a request from a timer is ignored, and closing works any time. The panel closes when it loses the focus, on Escape, and when another panel or popup opens. It's the same widget, with the same permissions; `host.params.surface` is `"panel"` there (`"card"` on the card), and `badge` does nothing in it. `host.post("sync", data)` sends `data` to the widget's other views (`host.on("sync", …)`): its panel, and its cards on other screens. The card's last synced state is passed to a newly opened panel as `host.params.state`. Panels and `sync` are new in Vijver 0.11: on an older Vijver, `host.post` of either throws, so a widget meant for both wraps them in `try`.
- **Shown or not.** `host.params.visible` says whether the card shows when the widget starts, and `host.on("visible", (shown) => …)` hears when that changes: a collapsed sidebar shows its icon and badge instead (unless `"collapsed": "custom"`). The widget keeps running meanwhile, so pause what costs something, such as polling a program for stats, while it isn't shown.
- **Storage.** `Storage.getItem` / `setItem` keep data per widget, in `%APPDATA%\vijver\widget-data\<id>`.
- **Log.** `host.post("log", "…")` writes a line to Vijver's log (`%LOCALAPPDATA%\vijver\logs\vijver.log`).
- **Keyboard.** Text fields (`Input`) take the keyboard while they're focused and give it back to the window you came from afterwards.
- **Commands.** `vijver ipc widget <id> <command> [args]` reaches the widget as `host.on("command", (c) => …)` with `{ name, args, focused }`, so a hotkey tool or script can drive it. Only the commands declared under `commands` in `widget.json` go through; `vijver ipc widget <id>` lists them, and a mistake is reported in the terminal. Every card of the widget hears the command (one per screen it's on); `focused` is true on exactly one, the card on the screen you're working on (or the first, when that screen doesn't show the widget), so do anything that should happen once there:

  ```tsx
  host.on("command", (c) => {
    const { name, args, focused } = c as { name: string; args: string[]; focused: boolean };
    if (focused && name === "add") change(count() + (Number(args[0]) || 1));
  });
  ```

## Launcher results

Publish a list from a sidebar card with `host.post("launcher", rows)`. For example, a project widget can expose a favourite without receiving the user's search text.

```tsx
host.on("launcher", (data) => {
  const { id } = data as { id: string };
  if (id === "roadmap") host.post("badge", "Plan");
});
host.post("launcher", [
  { id: "roadmap", title: "Show roadmap", keywords: "planning milestones" },
]);
```

Each post replaces the card's previous list. Send `[]` to clear it. A list can hold up to 32 entries. Give each a stable, unique `id` of 1–64 ASCII letters, digits, hyphens or underscores, a nonempty `title` of up to 160 UTF-8 bytes and optional `keywords` as a single string of up to 256 bytes. Use single-line text. Invalid lists leave the previous list in place.

Vijver searches titles, keywords and widget IDs locally. It labels results with your widget ID and sends only the selected ID to the publishing card. If the same widget publishes the same ID on several monitors, the card on the launcher's screen takes precedence. Results expire when the card unmounts. Panels cannot publish results. Wrap the post in `try` when supporting older releases.

## Programs and backends

Both need your OK first (below).

**Programs.** `await host.call("exec", { program: "docker", args: ["ps"] })` resolves with `{ code, stdout, stderr, timedOut }`. Only programs listed in `permissions.exec` (a name on PATH or an absolute .exe) run, without a shell or a window, for at most 30 s, with their output capped.

**Backends.** A `backend` program runs in the widget's folder while the widget is in the sidebar, without a window, and ends with Vijver. It restarts after a crash (after 1, 2, 4 … 30 s) and gives up after 5 quick crashes in a row ("Backend stopped" on the card). Vijver also restarts a backend if a request goes unanswered for 30 seconds, a write stalls or the 16-message queue fills up. Read stdin continuously. It talks JSON lines over stdin and stdout.

| Direction | Message | Widget side |
|---|---|---|
| to the backend | `{"type":"settings","data":{…}}` at start and on every change | |
| from the backend | `{"type":"state","data":…}` | `host.on("backend", …)`; the last state also reaches views that start later |
| to the backend | `{"type":"request","id":1,"method":"…","params":…}` | `await host.call("backend.call", { method, params })` |
| from the backend | `{"type":"reply","id":1,"result":…}` or `{…,"error":"…"}` | resolves or rejects that call |
| from the backend | `{"type":"log","message":"…"}` | a line in Vijver's log |

**Live reload.** Saving a file in the widget's folder builds its card again and restarts its backend, so you see a change at once (a backend that had given up gets a fresh start). This holds for a widget in the widgets folder and for one shown with [`vijver widget dev`](/build/make-a-widget/#work-on-it) from wherever you keep it. Changes under a dot folder, `data`, `cache`, `logs`, `node_modules`, `target` or `__pycache__`, and `.log`, `.tmp`, `.zip` and editor swap files, don't count: keep what your backend writes for itself there.

## Permissions

What a widget asks for that needs your OK (`permissions.fetch`, `permissions.exec`, a `backend`, `capabilities.network`) shows under it in Settings with **Allow** and **Withdraw**, and its card shows a "Needs permission · Review" bar until you decide. Nothing in that list works before you allow it. Changes to the requested permissions, backend executable, arguments or local script files passed as arguments require a new approval. Existing backend approvals from older versions need renewing once. A development link has its own approval for that folder. Unlinking restores the installed widget's permissions. Consents live in `%APPDATA%\vijver\widget-consent.json`.

## Sandbox

Each widget runs in an engine of its own with limits (256 MB of heap, 2 s per call into it), no `eval`, and only the capabilities its manifest declares, enforced by Vijver rather than by the widget. It can't reach Vijver's windows, files or other widgets.

## Removing

**Remove widget** under it in Settings (click twice) moves its folder to the Recycle Bin and forgets your consent; its settings and stored data stay, in case you install it again.
