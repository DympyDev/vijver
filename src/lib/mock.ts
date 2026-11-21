// In-browser stand-in for the Rust core (see bridge.ts). Mirrors the `state://<name>`
// + command shape of src-tauri/src/state.rs so services can be developed against it.
import daylight from "../../src-tauri/themes/daylight.json";

type Handler = (payload: any) => void;
const listeners = new Map<string, Set<Handler>>();

const store: Record<string, any> = {
  config: {
    theme: "daylight",
    sidebar: { expanded: true, cards: ["clock", "workspaces", "media", "notifications", "installs"] },
    launcher: { hotkey: "Alt+Space" },
    startup: { autostart: false },
  },
  theme: { ...daylight, userCss: "", available: [{ id: "daylight", label: "Daylight" }] },
  sidebar: { expanded: true },
  wallpaper: { path: "", revision: 1 },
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
  battery: { present: true, percentage: 64, charging: false },
  popup: { name: null, monitor: null },
};

function publish(name: string, value: any) {
  store[name] = value;
  listeners.get(`state://${name}`)?.forEach((h) => h(value));
}

const commands: Record<string, (args: any) => any> = {
  state_get: ({ name }) => store[name] ?? null,
  sidebar_toggle: () => publish("sidebar", { expanded: !store.sidebar.expanded }),
  sidebar_settled: () => {},
  wallpaper_data: () => null,
  theme_set: ({ id }) => publish("config", { ...store.config, theme: id }),
  sidebar_monitor: () => "MOCK",
  app_icon: () => null,
  wm_focus_workspace: ({ index }) => {
    const m = store.workspaces.monitors[0];
    publish("workspaces", { ...store.workspaces, monitors: [{ ...m, active: index }] });
  },
  wm_focus_window: () => true,
  media_play_pause: () => publish("media", { ...store.media, playing: !store.media.playing }),
  media_next: () => {},
  media_previous: () => {},
  media_art: () => null,
  popup_toggle: ({ name }) => publish("popup", { name: store.popup.name === name ? null : name, monitor: "MOCK" }),
  popup_close: () => publish("popup", { name: null, monitor: null }),
  popup_resize: () => {},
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
