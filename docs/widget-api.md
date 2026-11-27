# Third-party widgets (API 3)

A third-party widget is a folder in `%APPDATA%\vijver\widgets\` with a `widget.json` and a web page. Vijver picks up new and changed folders right away; turn a widget on in **Settings → Appearance → Sidebar**, where it's marked *Third-party*. The **Widgets folder** button there opens the folder, and widgets that can't load are listed with the reason.

Working examples: [`examples/widgets/counter`](../examples/widgets/counter) (settings, storage, badge, `open`) [`examples/widgets/containers`](../examples/widgets/containers) (Docker containers through `exec`, with consent) and [`examples/widgets/ping`](../examples/widgets/ping) (a PowerShell backend streaming results). Copy a folder into the widgets folder to try it.

## Installing, updating and removing

**Install from .zip…** (Settings → Appearance → Sidebar, under the widget list) installs a zipped widget: `widget.json` at the top of the zip, or in its one top-level folder (zipping the widget's folder itself works). Before anything is installed Vijver unpacks it into a separate staging folder and shows what it is: name, version, author, whether it replaces an installed version, and what it will ask permission for. **Install** (or **Update**) moves it into the widgets folder; **Cancel** throws it away.

You can also **drop the .zip** on the sidebar or on Settings: Settings opens at the widget list with the same overview. Only a `.zip` is taken (the first one, if you drop several files).

A zip is refused when an entry points outside the widget (`..`, absolute paths) or is a link, or when it has more than 1000 files, more than 50 MB unpacked, or is over 20 MB itself, and when its `widget.json` doesn't pass the same checks as a widget in the folder.

An update keeps the widget's settings and storage (they're kept by id). Consent covers exact permissions, so an update that asks for different ones waits for your OK again. If installing the new version fails, the installed one is put back.

### Update checks

A widget can name a small JSON file that says what its newest version is:

```json
"updates": "https://example.com/my-widget/update.json"
```

```json
{ "version": "1.3.0", "download": "https://example.com/my-widget/my-widget-1.3.0.zip", "notes": "What changed, in a line." }
```

Vijver reads it a minute after starting and then once a day, or when you press **Check for updates** in Settings (shown once a widget has an `updates` URL). Both URLs must be https; redirects are followed, to https only (release downloads on GitHub redirect), and the file may be at most 64 KB. Versions compare by number (`1.10.0` is newer than `1.9.3`, a leading `v` is ignored, `1.3.0-beta.1` comes before `1.3.0`).

A newer version shows as a tag on the widget and, under its arrow, as **Update**: Vijver downloads the zip (at most 20 MB) and shows the same overview as installing from a .zip, so a new version that asks for other permissions is visible before you install it. The download must be the same widget (same `id`). Settings → Appearance also shows the number of updates on the Sidebar row. [`examples/widgets/counter/update.json`](../examples/widgets/counter/update.json) shows the file's shape.

**Remove widget** (under a third-party widget's arrow) moves its folder to the Recycle Bin and forgets your consent; its settings and storage stay, in case you install it again.

To share a widget, zip its folder.

## How a widget runs

The page runs in an iframe on its sidebar card, sandboxed to scripts only. It has its own opaque origin: it can't reach Vijver's page, Vijver's commands (Tauri IPC), cookies or `localStorage`. Everything it can do goes through the small API below, which its card answers over `postMessage`, checking the permissions in its manifest. A widget that crashes or hangs only affects its own card.

Checked with a probe widget: reading Vijver's page and `localStorage` are blocked, and IPC calls are rejected because the frame's origin is opaque (Tauri's own script object is still visible inside the frame, but every call through it fails that origin check). `open` without the permission is refused.

Files are served from the widget's own folder only, as `http://vwidget.localhost/<id>/<path>`; relative links in the page (`app.js`, `style.css`, `img/x.png`) just work.

## `widget.json`

```json
{
  "id": "counter",
  "name": "Counter",
  "version": "1.0.0",
  "author": "You",
  "description": "One line for Settings.",
  "api": 1,
  "entry": "index.html",
  "icon": "icon.svg",
  "height": 84,
  "collapsed": "icon",
  "settings": [
    { "key": "label", "label": "Label", "kind": "text", "default": "Counter" }
  ],
  "permissions": { "open": true }
}
```

| Field | |
|---|---|
| `id` | Lowercase letters, digits, `-`, `_` (at most 40). Unique, and not a built-in widget's name. It's the name in `[sidebar] cards` and the settings table `[widgets.<id>]`. |
| `name`, `description`, `author`, `version` | Shown in Settings. |
| `api` | The widget API it was written for (1, 2 or 3). A widget for a newer API than Vijver's isn't loaded. |
| `entry` | The page, relative to the folder (default `index.html`). |
| `icon` | Shown when the sidebar is collapsed (24 px; SVG or PNG). Without one, the name's first letter. |
| `height` | The card's starting height (32–480 px); the SDK then sizes it to the content. |
| `collapsed` | `"icon"` (default): collapsed, Vijver shows the icon and the badge. `"custom"`: the page stays visible at 48 px wide and gets `collapsed: true` to draw its own layout. |
| `settings` | Same kinds as the built-in widgets: `toggle` (`default` true/false), `choice` (`options: [{ value, label }]`), `number` (`min`, `max`, `step`, optional `unit`), `text` (optional `placeholder`). Each has `key`, `label` and optional `note`. Settings shows them; values are saved in `config.toml` under `[widgets.<id>]`. Malformed entries are skipped. |
| `permissions` | `open`: may open http(s) links in the browser. `fetch`: hosts it may request over https (`"api.github.com"`, or `"*.example.com"` for subdomains). `exec`: programs it may run, by name on PATH (`"docker"`) or as an absolute path to an `.exe`. `fetch` and `exec` need your consent (below). |
| `updates` | An https URL of the widget's update file (see *Update checks*). Optional. |
| `backend` | `{ "program", "args" }`: a helper Vijver keeps running while the widget is shown (see *Backends*). `program` is a name on PATH (`"powershell"`, `"node"`) or an `.exe` in the widget's folder; it starts in the widget's folder. Needs your consent. |

## Consent

A widget whose manifest asks for `fetch`, `exec` or a `backend` can't use them until you allow it. Its card shows *Needs permission · Review*, and in **Settings → Appearance → Sidebar** its row is marked *Needs permission*; under its arrow Vijver lists exactly what it asks for ("connect to api.github.com", "run docker, with any arguments, as you") with **Allow**. **Withdraw** takes it back. Consent covers that exact list: when an update asks for a different one, the widget waits for your OK again. Consent is kept in `%APPDATA%\vijver\widget-consent.json`.

Allowing `exec` is a real grant: the widget may run that program with any arguments, as you (`docker` can start any container, for instance). Only allow widgets you trust.

## Backends

A backend is for what one `exec` call can't do: keep watching something, hold a connection, stream updates. Vijver starts it once you allowed the widget and while the widget is in the sidebar, and stops it when you hide the widget or withdraw consent. It runs without a window, in the widget's folder, with `VIJVER_WIDGET_ID` set, inside a job object that ends it (and anything it starts) when Vijver exits.

They talk in JSON lines, one object per line:

| Direction | Message |
|---|---|
| Vijver → backend | `{"type":"settings","data":{…}}` when it starts and whenever a setting changes (defaults filled in) |
| Vijver → backend | `{"type":"request","id":7,"method":"refresh","params":{…}}` from `vijver.backend.call` |
| backend → Vijver | `{"type":"state","data":…}`: pushed to the page (and kept for pages that load later) |
| backend → Vijver | `{"type":"reply","id":7,"result":…}`, or `"error":"…"` |
| backend → Vijver | `{"type":"log","message":"…"}`, into Vijver's log; stderr goes there too |

When stdin closes, the backend should exit. If it stops by itself Vijver starts it again after 1, 2, 4 … 30 seconds; after 5 crashes in a row (each within 30 seconds of starting) it gives up and the card says *Backend stopped* with the exit code, until the widget changes or you allow it again. Calls time out after 30 seconds.

## Developing a widget

- Edit the files in place: any change in the widget's folder reloads its card and restarts its backend.
- `vijver.log(...)` and the backend's `log` messages and stderr go to Vijver's log (`%LOCALAPPDATA%\dev.vijver.shell\logs\vijver.log`), tagged `widget <id>`.
- Settings → Appearance → Sidebar lists widgets that fail to load, with the reason.

## The SDK

```html
<script src="/_sdk/vijver-widget.js"></script>
```

On load it applies the theme as CSS variables on `:root` (every theme token, e.g. `--card-text`, `--accent`, `--card-radius`, `--control-roundness`, `--sidebar-button-hover`, plus `--font-ui`, `--font-title`, `--font-clock`), gives the page a transparent background over the card, the theme's text colour and UI font, and sizes the card to the page's content. Then:

| | |
|---|---|
| `await vijver.ready()` | `{ api, settings, theme, collapsed }` once the card has answered. |
| `vijver.on("settings" \| "theme" \| "collapsed", fn)` | Called when they change (settings are edited in Settings, the theme or sidebar state changes). Returns an unsubscribe function. |
| `vijver.settings`, `vijver.theme`, `vijver.collapsed` | The latest values. |
| `vijver.setHeight(px)` | Fix the card's height (32–480); turns off automatic sizing. |
| `vijver.setBadge(text)` | Up to 4 characters shown under the icon while collapsed; `null` clears it. |
| `vijver.open(url)` | Open an http(s) link (needs `"open": true`). |
| `await vijver.fetch(url, { method, headers, body })` | An https request to a `permissions.fetch` host; returns `{ status, ok, contentType, text, truncated, json() }`. Methods GET, POST, PUT, PATCH, DELETE, HEAD; a `body` object is sent as JSON. Vijver makes the request: redirects aren't followed, 20 s limit, bodies over 2 MB are cut off. |
| `await vijver.exec(program, args)` | Run a `permissions.exec` program with these arguments, directly (no shell, no window); returns `{ code, stdout, stderr, timedOut }`. 30 s limit, output over 2 MB is cut off. |
| `vijver.on("backend", fn)`, `vijver.backend.state` | What the backend last sent as `state`. |
| `await vijver.backend.call(method, params)` | A request to the backend; resolves with its reply's `result`, rejects with its `error`. |
| `vijver.log(...parts)` | A line in Vijver's log. |
| `await vijver.storage.get()` / `vijver.storage.set(obj)` | A JSON object of at most 64 KB, kept per widget in `%APPDATA%\vijver\widget-data\<id>.json`. |

Calls return promises that reject with a reason (e.g. a missing permission).

The wire format, for widgets that don't use the SDK: the page posts `{ vijver: 1, id, method, params }` to `window.parent`; the card replies `{ vijver: 1, reply: id, result }` or `{ …, error }`, and sends events as `{ vijver: 1, event, data }`. The first call must be `hello`.

## Keyboard input

The sidebar doesn't take focus when you click it, so your app keeps it. A text field (`input`, `textarea`, `contenteditable`) is the exception: while one in a widget has focus, the SDK tells the card, the sidebar takes focus so keys reach it, and afterwards focus goes back to the window you came from (unless you clicked another one). Nothing to do in the widget beyond using normal fields with the SDK loaded.

## Limits in API 3

- The page's own `fetch`/`XMLHttpRequest` to other sites mostly fails (the sandbox's opaque origin); use `vijver.fetch`. There's no file access yet; read files through an allowed program if you must.
- One backend per widget; it runs as you, so only allow widgets you trust.
- Fonts that Vijver bundles (Onest, Instrument Serif, Advent Pro) aren't available inside the frame; a theme using them falls back to Segoe UI there. Installed fonts work.
- Built-in widgets aren't on this API yet.
