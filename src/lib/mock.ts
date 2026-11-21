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
