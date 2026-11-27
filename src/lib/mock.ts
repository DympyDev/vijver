// In-browser stand-in for the Rust core (see bridge.ts). Mirrors the `state://<name>`
// + command shape of src-tauri/src/state.rs so services can be developed against it.
import daylight from "../../src-tauri/themes/daylight.json";
import hazel from "../../src-tauri/themes/hazel.json";
import wisteria from "../../src-tauri/themes/wisteria.json";
import north from "../../src-tauri/themes/north.json";
import unthemed from "../../src-tauri/themes/unthemed.json";
import linen from "../../src-tauri/themes/linen.json";

const bundledThemes = { daylight, hazel, wisteria, north, linen, unthemed } as Record<string, any>;
const resolveTheme = (id: string) => ({ ...daylight.tokens, ...bundledThemes[id].tokens });
const themeState = (id: string) => ({
  id,
  label: bundledThemes[id].label,
  translucent: bundledThemes[id].style !== "solid",
  tokens: resolveTheme(id),
  userCss: "",
  available: Object.entries(bundledThemes).map(([id, t]) => ({ id, label: t.label })),
});
// ?theme=<id> starts the mock on another bundled theme.
const startTheme = (() => {
  const id = new URLSearchParams(globalThis.location?.search ?? "").get("theme");
  return id && bundledThemes[id] ? id : "daylight";
})();

type Handler = (payload: any) => void;
const listeners = new Map<string, Set<Handler>>();

const store: Record<string, any> = {
  config: {
    theme: startTheme,
    sidebar: { expanded: true, cards: ["clock", "workspaces", "media", "notifications", "installs"], bottom: [], hide_collapsed: [], screens: "all" },
    launcher: { hotkey: "Alt+Space", search_url: "https://www.google.com/search?q={query}" },
    notifications: { toasts: true },
    feedback: { enabled: true },
    startup: { autostart: false },
    widgets: {},
  },
  theme: themeState(startTheme),
  sidebar: { expanded: true },
  wallpaper: { path: "", revision: 1 },
  stopwatch: { since: null, bankedMs: 0, label: "", recent: [], timer: null },
  weather: {
    status: "ok",
    place: "Utrecht, NL",
    units: "metric",
    current: { temp: 7.4, feels: 4.1, code: 2, day: true, wind: 14, humidity: 81 },
    hours: [
      { time: "15:00", temp: 8, code: 2, day: true, precip: 10 },
      { time: "16:00", temp: 7, code: 3, day: true, precip: 20 },
      { time: "17:00", temp: 6, code: 61, day: false, precip: 60 },
      { time: "18:00", temp: 6, code: 61, day: false, precip: 70 },
    ],
    days: [
      { date: "2026-11-22", max: 9, min: 3, code: 2, precip: 40 },
      { date: "2026-11-23", max: 8, min: 2, code: 61, precip: 80 },
      { date: "2026-11-24", max: 6, min: 0, code: 71, precip: 50 },
      { date: "2026-11-25", max: 7, min: 1, code: 0, precip: 0 },
      { date: "2026-11-26", max: 10, min: 4, code: 95, precip: 70 },
    ],
    updated: Date.now(),
    error: "",
  },
  plugins: {
    widgets: [
      {
        id: "counter", name: "Counter", version: "1.0.0", description: "Counts clicks.", author: "Example",
        entry: "/counter/index.html", icon: null, height: 80, collapsed: "icon", settings: [],
        permissions: { open: false, fetch: [], exec: [], backend: null }, consent: "none", folder: "counter",
        updates: "https://example.com/counter/update.json", error: null,
      },
    ],
    folder: "C:\\Users\\you\\AppData\\Roaming\\vijver\\widgets",
    revision: 1,
  },
  "plugin-updates": { checking: false, checked: Math.floor(Date.now() / 1000) - 600, available: { counter: { version: "1.1.0", notes: "Counts down too." } }, errors: {} },
  "widget-offer": { revision: 0, inspection: null, error: null },
  docker: {
    status: "ok",
    error: "",
    containers: [
      { id: "a1b2c3d4e5f6", name: "postgres", image: "postgres:17", state: "running", status: "Up 3 hours", project: "app", ports: "5432/tcp" },
      { id: "b2c3d4e5f6a1", name: "redis", image: "redis:8", state: "running", status: "Up 3 hours", project: "app", ports: "" },
      { id: "c3d4e5f6a1b2", name: "minio", image: "minio/minio", state: "exited", status: "Exited (0) 2 days ago", project: "", ports: "" },
    ],
  },
  claude: {
    available: true,
    sessions: [
      { id: "s1", title: "Add Docker widget", project: "vijver", branch: "main", state: "working", updated: Date.now() - 5000, exact: true },
      { id: "s2", title: "Fix login redirect", project: "web", branch: "fix/login", state: "approval", updated: Date.now() - 240000, exact: true },
    ],
  },
  sysmon: { cpu: 0.18, gpu: 0.05, memUsed: 9.6 * 1024 ** 3, memTotal: 32 * 1024 ** 3, down: 420 * 1024, up: 35 * 1024, interval: 2 },
  workspaces: {
    available: true,
    focusedMonitor: "MOCK",
    focusedWindow: 3,
    monitors: [
      {
        device: "MOCK",
        active: 0,
        workspaces: Array.from({ length: 9 }, (_, index) => ({
          index,
          name: ["Main", "Client", "Personal"][index] ?? null,
          activeWindow: index === 0 ? 3 : null,
          windows:
            index === 0
              ? ["Telegram", "Slack", "Terminal", "Chrome", "Claude"].map((app, i) => ({
                  hwnd: i + 1, title: app, app, iconKey: "", floating: false,
                }))
              : index === 1
                ? [{ hwnd: 9, title: "Terminal", app: "Terminal", iconKey: "", floating: false }]
                : [],
        })),
      },
    ],
  },
  media: {
    visible: true, playing: true, title: "A fairly long track title that scrolls", subtitle: "Album • Artist",
    app: "Spotify", canPlayPause: true, canNext: true, canPrevious: true, artKey: null,
  },
  battery: {
    present: true, percentage: 64, charging: false, status: "discharging", rateWatts: -9.4,
    timeToEmpty: 14_400, timeToFull: null, profile: "balanced",
  },
  // ?popup=<name> opens a popup (battery, wifi, calendar, …) in the popup page.
  popup: { name: new URLSearchParams(globalThis.location?.search ?? "").get("popup"), monitor: "MOCK" },
  launcher: { open: true, revision: 1 },
  audio: {
    output: {
      available: true, volume: 0.42, muted: false, defaultId: "a",
      devices: [{ id: "a", name: "Speakers (Realtek Audio)" }, { id: "b", name: "Headphones (WH-1000XM5)" }],
    },
    input: { available: true, volume: 0.8, muted: false, defaultId: "c", devices: [{ id: "c", name: "Microphone Array" }] },
  },
  wifi: {
    available: true, enabled: true, locationBlocked: false, connected: "Vijver", wired: null, internet: true,
    phase: "idle", statusText: "",
    networks: [
      { ssid: "Vijver", signal: 90, bars: 3, secure: true, known: true, connected: true, auth: "psk" },
      { ssid: "Neighbours 5G", signal: 55, bars: 2, secure: true, known: false, connected: false, auth: "sae" },
      { ssid: "Cafe", signal: 20, bars: 1, secure: false, known: false, connected: false, auth: "open" },
    ],
  },
  bluetooth: {
    available: true, enabled: true, discovering: false, busy: [], failed: [], pairing: null, errorText: "",
    paired: [{ id: "x", name: "WH-1000XM5", icon: "headphone", connected: true }, { id: "y", name: "MX Keys", icon: "keyboard", connected: false }],
    nearby: [{ id: "z", name: "JBL Flip 6", icon: "speaker", connected: false }],
  },
  notifications: {
    status: "ok", icons: {}, transient: 3, transientMonitor: "MOCK",
    items: [
      { id: 3, app: "Telegram", aumid: "Telegram", title: "Anna", body: "Are we still on for lunch tomorrow? I found a new place near the station.", time: Date.now() - 30_000 },
      { id: 2, app: "Outlook", aumid: "Outlook", title: "Weekly sync moved", body: "The meeting moved to Thursday 10:00.", time: Date.now() - 3_600_000 },
      { id: 1, app: "Windows Security", aumid: "Security", title: "", body: "Scan finished. No threats found.", time: Date.now() - 86_400_000 },
    ],
  },
  feedback: { kind: null, monitor: "MOCK", inline: true, revision: 0 },
  settings: { open: true, page: "", monitor: "MOCK", revision: 1 },
  brightness: { available: true, value: 0.8 },
  installs: {
    jobs: [
      { id: "a", name: "Visual Studio Code", status: "installing", progress: 0.42, message: "", iconKey: null },
      { id: "b", name: "Node.js", status: "installed", progress: -1, message: "", iconKey: null },
    ],
    updates: { status: "available", packages: [{ id: "OpenJS.NodeJS.24", name: "Node.js", version: "24.15.0", available: "24.22.3" }] },
  },
  screenshot: { path: null, monitor: "MOCK", revision: 0, copied: false },
  keyboard: { layouts: ["English (United States)", "Dutch (Netherlands)"], index: 0 },
};

function publish(name: string, value: any) {
  store[name] = value;
  listeners.get(`state://${name}`)?.forEach((h) => h(value));
}

const commands: Record<string, (args: any) => any> = {
  state_get: ({ name }) => store[name] ?? null,
  sidebar_toggle: () => publish("sidebar", { expanded: !store.sidebar.expanded }),
  sidebar_settled: () => {},
  sidebar_input_region: () => {},
  wallpaper_data: () => null,
  theme_set: ({ id }) => {
    publish("config", { ...store.config, theme: id });
    if (bundledThemes[id]) publish("theme", themeState(id));
  },
  sidebar_monitor: () => "MOCK",
  app_icon: () => null,
  wm_focus_workspace: ({ index }) => {
    const m = store.workspaces.monitors[0];
    publish("workspaces", { ...store.workspaces, monitors: [{ ...m, active: index }] });
  },
  wm_focus_window: () => true,
  wm_move_window: () => {},
  media_play_pause: () => publish("media", { ...store.media, playing: !store.media.playing }),
  media_next: () => {},
  media_previous: () => {},
  media_art: () => null,
  popup_toggle: ({ name }) => publish("popup", { name: store.popup.name === name ? null : name, monitor: "MOCK" }),
  popup_close: () => publish("popup", { name: null, monitor: null }),
  popup_resize: () => {},
  open_settings: () => {},
  audio_set_volume: ({ kind, volume }) => publish("audio", { ...store.audio, [kind]: { ...store.audio[kind], volume } }),
  audio_set_mute: () => {},
  audio_set_default: ({ id }) => publish("audio", { ...store.audio, output: { ...store.audio.output, defaultId: id } }),
  power_set_profile: ({ name }) => publish("battery", { ...store.battery, profile: name }),
  wifi_scan: () => {},
  wifi_set_enabled: ({ enabled }) => publish("wifi", { ...store.wifi, enabled }),
  wifi_connect: ({ ssid }) => publish("wifi", { ...store.wifi, phase: "connecting", statusText: `Connecting to ${ssid}…` }),
  wifi_disconnect: () => {},
  wifi_forget: () => {},
  bt_set_enabled: ({ enabled }) => publish("bluetooth", { ...store.bluetooth, enabled }),
  bt_discover: ({ on }) => publish("bluetooth", { ...store.bluetooth, discovering: on }),
  bt_pair: () => {},
  bt_pair_confirm: () => {},
  bt_unpair: () => {},
  bt_open_settings: () => {},
  launcher_apps: () =>
    ["Calculator", "Claude", "File Explorer", "GitKraken Desktop", "Google Chrome", "Slack", "Spotify", "Telegram Desktop", "Terminal", "Visual Studio Code"]
      .map((name) => ({ id: name, name, iconKey: "" })),
  launcher_history: () => ({ Claude: { count: 12, last: Date.now() / 1000 - 600 }, "cmd:lock": { count: 3, last: Date.now() / 1000 - 86_400 } }),
  launcher_launch: () => {},
  launcher_record: () => {},
  launcher_hide: () => {},
  launcher_show: () => publish("launcher", { open: true, revision: (store.launcher?.revision ?? 0) + 1 }),
  open_url: () => {},
  open_config: () => {},
  system_action: () => {},
  notifications_dismiss: ({ id }) => publish("notifications", { ...store.notifications, items: store.notifications.items.filter((i: any) => i.id !== id), transient: store.notifications.transient === id ? null : store.notifications.transient }),
  notifications_clear: () => publish("notifications", { ...store.notifications, items: [], transient: null }),
  notifications_activate: ({ id }) => commands.notifications_dismiss({ id }),
  toast_resize: () => {},
  themes_list: () =>
    Object.entries(bundledThemes).map(([id, t]) => ({
      id, label: t.label, description: t.description ?? "", translucent: t.style === "glass", user: false, tokens: resolveTheme(id),
    })),
  themes_open_folder: () => {},
  theme_preview: () => {},
  theme_file: ({ id }) => {
    const t = bundledThemes[id];
    return t ? { id, label: t.label, description: t.description ?? "", style: t.style, extends: t.extends ?? null, tokens: t.tokens, user: false } : null;
  },
  theme_save: ({ draft }) => draft.id ?? "my-theme",
  theme_delete: () => {},
  theme_copy: () => {},
  fonts_list: () => ["Arial", "Bahnschrift", "Consolas", "Georgia", "Segoe UI", "Segoe UI Variable Display"],
  theme_paste: () => { throw new Error("the clipboard doesn't hold a theme"); },
  installs_dismiss: ({ id }) => publish("installs", { ...store.installs, jobs: store.installs.jobs.filter((j: any) => j.id !== id) }),
  installs_launch: () => {},
  updates_check: () => {},
  updates_start: () => publish("installs", { ...store.installs, updates: { ...store.installs.updates, status: "updating" } }),
  updates_acknowledge: () => {},
  screenshot_dismiss: () => publish("screenshot", { ...store.screenshot, path: null }),
  screenshot_copy: () => {},
  screenshot_open: () => {},
  settings_toggle: () => publish("settings", { ...store.settings, open: !store.settings.open, page: "", revision: store.settings.revision + 1 }),
  settings_close: () => publish("settings", { ...store.settings, open: false, revision: store.settings.revision + 1 }),
  settings_session: () => commands.settings_close({}),
  settings_bluetooth: () => commands.settings_close({}),
  brightness_set: ({ value }) => publish("brightness", { available: true, value }),
  system_info: () => ({ os: "Windows 11 Pro 25H2 (build 26300)", host: "LENOVO ThinkPad", board: "LENOVO 21XX", cpu: "AMD Ryzen 7", gpu: "AMD Radeon", memory: "12.0 GiB / 32.0 GiB (38%)", disk: "300.0 GiB / 950.0 GiB (32%) (C:)", version: "0.1.0" }),
  settings_open_page: () => {},
  docker_action: () => {},
  claude_hooks_status: () => ({ installed: false, current: false, settingsPath: "C:\\Users\\you\\.claude\\settings.json", command: "C:/vijver.exe hook" }),
  claude_hooks_install: () => {},
  claude_open: () => "focused",
  plugin_storage_get: () => ({}),
  plugin_storage_set: () => {},
  plugins_open_folder: () => {},
  plugin_consent: () => {},
  plugin_fetch: () => ({ status: 200, contentType: "application/json", body: "{}", truncated: false }),
  plugin_exec: () => ({ code: 0, stdout: "", stderr: "", timedOut: false }),
  plugin_backend_call: () => null,
  plugin_log: () => {},
  plugin_pick_zip: () => null,
  plugin_zip_inspect: () => { throw new Error("not in the browser"); },
  plugin_zip_install: () => "",
  plugin_zip_cancel: () => {},
  plugin_remove: () => {},
  plugin_zip_dropped: () => {},
  plugin_offer_take: () => null,
  plugin_updates_check: () => publish("plugin-updates", { ...store["plugin-updates"], checked: Math.floor(Date.now() / 1000) }),
  plugin_update_download: ({ id }) => ({
    token: "mock", id, name: "Counter", version: "1.1.0", author: "Example", description: "Counts clicks.",
    permissions: { open: false, fetch: [], exec: [], backend: null }, replaces: "1.0.0", permissionsChanged: false, files: 3, bytes: 4096,
  }),
  sidebar_keyboard: () => {},
  claude_hooks_uninstall: () => {},
  docker_desktop_start: () => {},
  config_set: ({ key, value }) => {
    const [a, b, c] = key.split(".");
    if (c) {
      const tables = store.config[a] ?? {};
      return publish("config", { ...store.config, [a]: { ...tables, [b]: { ...tables[b], [c]: value } } });
    }
    publish("config", b ? { ...store.config, [a]: { ...store.config[a], [b]: value } } : { ...store.config, [a]: value });
  },
};

export const mock = {
  async call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
    const fn = commands[cmd];
    if (!fn) throw new Error(`mock: no command ${cmd}`);
    return fn(args ?? {}) as T;
  },
  async on(event: string, handler: Handler) {
    if (!listeners.has(event)) listeners.set(event, new Set());
    listeners.get(event)!.add(handler);
    return () => listeners.get(event)!.delete(handler);
  },
  publish,
};

// Handy from the devtools console: __vijverMock.publish("sidebar", { expanded: false })
(globalThis as any).__vijverMock = mock;
