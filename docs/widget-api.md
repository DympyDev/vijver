# Third-party widgets (API 2)

A third-party widget is a folder in `%APPDATA%\vijver\widgets\` with a `widget.json` and a web page. Vijver picks up new and changed folders right away; turn a widget on in **Settings → Appearance → Sidebar**, where it's marked *Third-party*. The **Widgets folder** button there opens the folder, and widgets that can't load are listed with the reason.

Working examples: [`examples/widgets/counter`](../examples/widgets/counter) (settings, storage, badge, `open`) and [`examples/widgets/containers`](../examples/widgets/containers) (Docker containers through `exec`, with consent). Copy a folder into the widgets folder to try it.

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
| `api` | The widget API it was written for (1 or 2). A widget for a newer API than Vijver's isn't loaded. |
| `entry` | The page, relative to the folder (default `index.html`). |
| `icon` | Shown when the sidebar is collapsed (24 px; SVG or PNG). Without one, the name's first letter. |
| `height` | The card's starting height (32–480 px); the SDK then sizes it to the content. |
| `collapsed` | `"icon"` (default): collapsed, Vijver shows the icon and the badge. `"custom"`: the page stays visible at 48 px wide and gets `collapsed: true` to draw its own layout. |
| `settings` | Same kinds as the built-in widgets: `toggle` (`default` true/false), `choice` (`options: [{ value, label }]`), `number` (`min`, `max`, `step`, optional `unit`), `text` (optional `placeholder`). Each has `key`, `label` and optional `note`. Settings shows them; values are saved in `config.toml` under `[widgets.<id>]`. Malformed entries are skipped. |
| `permissions` | `open`: may open http(s) links in the browser. `fetch`: hosts it may request over https (`"api.github.com"`, or `"*.example.com"` for subdomains). `exec`: programs it may run, by name on PATH (`"docker"`) or as an absolute path to an `.exe`. `fetch` and `exec` need your consent (below). |

## Consent

A widget whose manifest asks for `fetch` or `exec` can't use them until you allow it. Its card shows *Needs permission · Review*, and in **Settings → Appearance → Sidebar** its row is marked *Needs permission*; under its arrow Vijver lists exactly what it asks for ("connect to api.github.com", "run docker, with any arguments, as you") with **Allow**. **Withdraw** takes it back. Consent covers that exact list: when an update asks for a different one, the widget waits for your OK again. Consent is kept in `%APPDATA%\vijver\widget-consent.json`.

Allowing `exec` is a real grant: the widget may run that program with any arguments, as you (`docker` can start any container, for instance). Only allow widgets you trust.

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
| `await vijver.storage.get()` / `vijver.storage.set(obj)` | A JSON object of at most 64 KB, kept per widget in `%APPDATA%\vijver\widget-data\<id>.json`. |

Calls return promises that reject with a reason (e.g. a missing permission).

The wire format, for widgets that don't use the SDK: the page posts `{ vijver: 1, id, method, params }` to `window.parent`; the card replies `{ vijver: 1, reply: id, result }` or `{ …, error }`, and sends events as `{ vijver: 1, event, data }`. The first call must be `hello`.

## Limits in API 2

- No keyboard input: the sidebar never takes focus (so clicking it doesn't take focus from your apps), so text fields in a widget can't be typed into. Clicks, hovers and scrolling work.
- The page's own `fetch`/`XMLHttpRequest` to other sites mostly fails (the sandbox's opaque origin); use `vijver.fetch`. There's no file access yet; read files through an allowed program if you must.
- No long-running helpers yet (a program per `exec` call, 30 s at most); backend processes are planned for API 3.
- Fonts that Vijver bundles (Onest, Instrument Serif, Advent Pro) aren't available inside the frame; a theme using them falls back to Segoe UI there. Installed fonts work.
- Built-in widgets aren't on this API yet.
