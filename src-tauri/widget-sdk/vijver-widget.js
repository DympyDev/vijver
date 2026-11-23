// Vijver widget SDK, API 1 (docs/widget-api.md). Include it in a widget's page:
//
//   <script src="/_sdk/vijver-widget.js"></script>
//
// The page runs in a sandboxed frame on its sidebar card and talks to Vijver only
// through this API (postMessage to the card). On load it:
// - applies the current theme as CSS variables on :root (--card-text, --accent,
//   --card-radius, --font-ui, …) and keeps them current;
// - gives the page a transparent background, the theme's text colour and UI font;
// - sizes the card to the page's content (until the widget calls setHeight itself).
//
//   const v = await vijver.ready();      // { settings, theme, collapsed, api }
//   vijver.on("settings", (s) => …);     // also "theme", "collapsed"
//   vijver.setBadge("3");                // shown with the icon when collapsed
//   vijver.open("https://example.com");  // needs "permissions": { "open": true }
//   await vijver.storage.set({ … });     // a small JSON object, kept per widget
//   const data = await vijver.storage.get();
//
// API 2, after you allowed the widget's permissions in Settings:
//   const r = await vijver.fetch("https://api.github.com/…", { headers: { … } });
//   r.status, r.ok, r.text, r.json()     // only https, only "permissions.fetch" hosts
//   const p = await vijver.exec("docker", ["ps", "-a"]);
//   p.code, p.stdout, p.stderr           // only "permissions.exec" programs, no shell
//
// API 3, with a "backend" in the manifest (also after your OK):
//   vijver.on("backend", (state) => …);  // what the backend last sent as {"type":"state"}
//   await vijver.backend.call("refresh", { … });  // a request it answers with a reply
//   vijver.log("something happened");    // into Vijver's log, tagged with the widget id
(function () {
  "use strict";
  const pending = new Map();
  const listeners = { settings: [], theme: [], collapsed: [], backend: [] };
  let next = 1;
  let manualHeight = false;

  function send(method, params) {
    const id = next++;
    return new Promise((resolve, reject) => {
      pending.set(id, { resolve, reject });
      window.parent.postMessage({ vijver: 1, id, method, params }, "*");
    });
  }

  const style = document.createElement("style");
  style.id = "vijver-theme";
  function applyTheme(theme) {
    if (!theme) return;
    style.textContent =
      `:root { ${theme.vars}; color-scheme: dark; }\n` +
      `html, body { margin: 0; background: transparent; color: var(--card-text, #f8f9f9);` +
      ` font-family: ${theme.fonts.ui}; font-size: 13px; -webkit-font-smoothing: antialiased;` +
      ` user-select: none; cursor: default; overflow: hidden; }`;
    document.documentElement.dataset.translucent = String(theme.translucent);
  }
  (document.head || document.documentElement).prepend(style);

  window.addEventListener("message", (e) => {
    if (e.source !== window.parent) return;
    const m = e.data;
    if (!m || m.vijver !== 1) return;
    if (m.reply) {
      const p = pending.get(m.reply);
      if (!p) return;
      pending.delete(m.reply);
      if ("error" in m) p.reject(new Error(m.error));
      else p.resolve(m.result);
      return;
    }
    if (m.event) {
      if (m.event === "theme") {
        api.theme = m.data;
        applyTheme(m.data);
      }
      if (m.event === "settings") api.settings = m.data;
      if (m.event === "collapsed") api.collapsed = m.data;
      if (m.event === "backend") api.backend.state = m.data;
      for (const fn of listeners[m.event] || []) {
        try {
          fn(m.data);
        } catch (err) {
          console.error(err);
        }
      }
    }
  });

  // Keyboard input: the sidebar only takes focus while a text field has it, and the
  // card can't see into this frame, so tell it when one gains or loses focus.
  const NOT_TYPEABLE = ["range", "checkbox", "radio", "color", "button", "submit", "reset", "file", "image", "hidden"];
  const typeable = (el) =>
    !!el && (el.isContentEditable || el.tagName === "TEXTAREA" || (el.tagName === "INPUT" && !NOT_TYPEABLE.includes(el.type) && !el.readOnly && !el.disabled));
  let wantsKeyboard = false;
  function keyboard() {
    const want = typeable(document.activeElement);
    if (want === wantsKeyboard) return;
    wantsKeyboard = want;
    send("keyboard", { on: want }).catch(() => {});
  }
  // No focus events arrive while the sidebar doesn't have focus, so check right after
  // every press, and four times a second.
  document.addEventListener("focusin", keyboard);
  document.addEventListener("focusout", () => setTimeout(keyboard, 50));
  document.addEventListener("pointerdown", () => [0, 30, 100, 250].forEach((ms) => setTimeout(keyboard, ms)), true);
  setInterval(keyboard, 250);

  // Size the card to the content until the widget takes over with setHeight.
  let lastHeight = 0;
  function measure() {
    if (manualHeight || !document.body) return;
    const h = Math.ceil(document.body.scrollHeight);
    if (h && h !== lastHeight) {
      lastHeight = h;
      send("setHeight", { height: h }).catch(() => {});
    }
  }

  let readyPromise = null;
  const api = {
    api: 3,
    settings: {},
    theme: null,
    collapsed: false,
    /** Handshake; resolves with the current settings, theme and collapsed state. */
    ready() {
      if (!readyPromise) {
        readyPromise = send("hello", {}).then((init) => {
          api.settings = init.settings;
          api.theme = init.theme;
          api.collapsed = init.collapsed;
          api.backend.state = init.backend ?? null;
          applyTheme(init.theme);
          const start = () => {
            new ResizeObserver(measure).observe(document.body);
            measure();
          };
          if (document.body) start();
          else document.addEventListener("DOMContentLoaded", start);
          return init;
        });
      }
      return readyPromise;
    },
    on(event, fn) {
      if (!listeners[event]) throw new Error(`no event "${event}"`);
      listeners[event].push(fn);
      return () => (listeners[event] = listeners[event].filter((f) => f !== fn));
    },
    /** Set the card's height in px (32–480); turns off automatic sizing. */
    setHeight(px) {
      manualHeight = true;
      return send("setHeight", { height: px });
    },
    /** Short text shown with the icon while the sidebar is collapsed; null clears it. */
    setBadge(text) {
      return send("setBadge", { text: text == null ? null : String(text).slice(0, 4) });
    },
    /** Open an http(s) link in the browser (needs "permissions": { "open": true }). */
    open(url) {
      return send("open", { url: String(url) });
    },
    /** An https request to a host in the manifest's permissions.fetch. */
    async fetch(url, options = {}) {
      const r = await send("fetch", {
        url: String(url),
        method: options.method,
        headers: options.headers,
        body: options.body == null ? undefined : typeof options.body === "string" ? options.body : JSON.stringify(options.body),
      });
      return {
        status: r.status,
        ok: r.status >= 200 && r.status < 300,
        contentType: r.contentType,
        text: r.body,
        truncated: r.truncated,
        json() {
          return JSON.parse(r.body);
        },
      };
    },
    /** Run a program in the manifest's permissions.exec (no shell); { code, stdout, stderr, timedOut }. */
    exec(program, args = []) {
      return send("exec", { program: String(program), args: args.map(String) });
    },
    backend: {
      /** What the backend last sent as state (also delivered as the "backend" event). */
      state: null,
      /** Call a method on the backend; resolves with its reply's result. */
      call(method, params = {}) {
        return send("backend.call", { method: String(method), params });
      },
    },
    /** A line into Vijver's log, tagged with this widget's id. */
    log(...parts) {
      return send("log", { message: parts.map((p) => (typeof p === "string" ? p : JSON.stringify(p))).join(" ") }).catch(() => {});
    },
    storage: {
      get() {
        return send("storage.get", {});
      },
      set(value) {
        return send("storage.set", { value });
      },
    },
  };
  window.vijver = api;
  api.ready();
})();
