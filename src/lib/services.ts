// Typed handles to the Rust services. One instance per window.
import { ServiceState } from "./state.svelte";

export type Config = {
  theme: string;
  sidebar: { expanded: boolean; cards: string[]; bottom?: string[]; hide_collapsed?: string[]; screens?: "all" | "primary" };
  launcher: { hotkey: string; search_url: string };
  notifications: { toasts: boolean };
  feedback: { enabled: boolean };
  startup: { autostart: boolean };
  /** [widgets.<name>] tables (see src/lib/cards/widgets.ts). */
  widgets?: Record<string, Record<string, boolean | string | number | string[]>>;
};

export type Theme = {
  id: string;
  label: string;
  translucent: boolean;
  tokens: Record<string, string | number>;
  userCss: string;
  available: { id: string; label: string }[];
};

export type Sidebar = { expanded: boolean };
export type Wallpaper = { path: string; revision: number };

/** src-tauri/src/services/stopwatch.rs; times are Unix milliseconds. */
export type Stopwatch = {
  since: number | null;
  bankedMs: number;
  label: string;
  recent: [number, number][];
  timer: { endsAt: number; durationMs: number; done: boolean } | null;
};

export type WmWindow = { hwnd: number; title: string; app: string; iconKey: string; floating: boolean };
export type WmWorkspace = { index: number; name: string | null; windows: WmWindow[]; activeWindow: number | null };
export type WmMonitor = { device: string; active: number; workspaces: WmWorkspace[] };
export type Workspaces = {
  available: boolean;
  focusedMonitor: string;
  focusedWindow: number | null;
  monitors: WmMonitor[];
};

export type Media = {
  visible: boolean;
  playing: boolean;
  title: string;
  subtitle: string;
  app: string;
  canPlayPause: boolean;
  canNext: boolean;
  canPrevious: boolean;
  artKey: string | null;
};

export type Battery = {
  present: boolean;
  percentage: number;
  charging: boolean;
  status: "charging" | "charged" | "discharging" | "unknown";
  rateWatts: number;
  timeToEmpty: number | null;
  timeToFull: number | null;
  profile: "eco" | "balanced" | "performance" | null;
};
export type Popup = { name: string | null; monitor: string | null };

export type AudioDevice = { id: string; name: string };
export type AudioEndpoint = { available: boolean; devices: AudioDevice[]; defaultId: string | null; volume: number; muted: boolean };
export type Audio = { output: AudioEndpoint; input: AudioEndpoint };

export type WifiNetwork = {
  ssid: string;
  signal: number;
  bars: number;
  secure: boolean;
  known: boolean;
  connected: boolean;
  auth: "open" | "psk" | "sae" | "owe" | "wep" | "enterprise";
};
export type Wifi = {
  available: boolean;
  enabled: boolean;
  locationBlocked: boolean;
  networks: WifiNetwork[];
  connected: string | null;
  wired: { name: string } | null;
  internet: boolean;
  phase: "idle" | "connecting" | "connected" | "failed";
  statusText: string;
};

export type BtDevice = { id: string; name: string; icon: string; connected: boolean };
export type Bluetooth = {
  available: boolean;
  enabled: boolean;
  discovering: boolean;
  paired: BtDevice[];
  nearby: BtDevice[];
  busy: string[];
  failed: string[];
  pairing: { id: string; name: string; pin: string } | null;
  errorText: string;
};

export const config = new ServiceState<Config>("config");
export const theme = new ServiceState<Theme>("theme");
export const sidebar = new ServiceState<Sidebar>("sidebar");
export const wallpaper = new ServiceState<Wallpaper>("wallpaper");
export const workspaces = new ServiceState<Workspaces>("workspaces");
export const media = new ServiceState<Media>("media");
export const battery = new ServiceState<Battery>("battery");
export const popup = new ServiceState<Popup>("popup");
export type Launcher = { open: boolean; revision: number };
export const launcher = new ServiceState<Launcher>("launcher");
export const audio = new ServiceState<Audio>("audio");
export const wifi = new ServiceState<Wifi>("wifi");
export const bluetooth = new ServiceState<Bluetooth>("bluetooth");

export type NotificationItem = { id: number; app: string; aumid: string; title: string; body: string; time: number };
export type Notifications = {
  status: "starting" | "ok" | "no-identity" | "denied" | "error";
  items: NotificationItem[];
  icons: Record<string, { key: string | null; url: string | null }>;
  transient: number | null;
  transientMonitor: string | null;
};
export const notifications = new ServiceState<Notifications>("notifications");

export type Feedback = { kind: "volume" | "brightness" | "keyboard" | null; monitor: string | null; inline: boolean; revision: number };
export const feedback = new ServiceState<Feedback>("feedback");
export type Brightness = { available: boolean; value: number };
export const brightness = new ServiceState<Brightness>("brightness");
export type Keyboard = { layouts: string[]; index: number };
export const keyboard = new ServiceState<Keyboard>("keyboard");

export type Settings = { open: boolean; page: string; monitor: string | null; revision: number };
export const settings = new ServiceState<Settings>("settings");

export type InstallJob = { id: string; name: string; status: "installing" | "installed" | "failed"; progress: number; message: string; iconKey: string | null };
export type Installs = {
  jobs: InstallJob[];
  updates: { status: "" | "available" | "updating" | "complete" | "restart"; packages: { id: string; name: string; version: string; available: string }[] };
};
export const installs = new ServiceState<Installs>("installs");
export type Screenshot = { path: string | null; monitor: string | null; revision: number; copied: boolean };
export const screenshot = new ServiceState<Screenshot>("screenshot");
export const stopwatch = new ServiceState<Stopwatch>("stopwatch");
/** src-tauri/src/services/sysmon.rs: CPU/GPU 0..1, memory bytes, network bytes per second. */
export type SysMon = { cpu: number; gpu: number | null; memUsed: number; memTotal: number; down: number; up: number; interval: number };
export const sysmon = new ServiceState<SysMon>("sysmon");
/** src-tauri/src/services/weather.rs (Open-Meteo). */
export type Weather = {
  status: "off" | "no-place" | "loading" | "ok" | "not-found" | "error";
  place: string;
  units: "metric" | "imperial";
  current: { temp: number; feels: number; code: number; day: boolean; wind: number; humidity: number } | null;
  hours: { time: string; temp: number; code: number; day: boolean; precip: number }[];
  days: { date: string; max: number; min: number; code: number; precip: number }[];
  updated: number;
  error: string;
};
export const weather = new ServiceState<Weather>("weather");
/** src-tauri/src/services/docker.rs */
export type DockerContainer = { id: string; name: string; image: string; state: string; status: string; project: string; ports: string };
export type Docker = { status: "ok" | "stopped" | "missing" | "off"; containers: DockerContainer[]; error: string };
export const docker = new ServiceState<Docker>("docker");
/** src-tauri/src/services/claude.rs */
export type ClaudeSession = {
  id: string;
  title: string;
  project: string;
  branch: string;
  /** approval: exact, from Claude Code hooks; tool: inferred (a tool runs, or approval). */
  state: "working" | "approval" | "tool" | "done" | "idle";
  updated: number;
  /** From a hook rather than inferred from the transcript. */
  exact: boolean;
};
export type Claude = { available: boolean; sessions: ClaudeSession[] };
export const claude = new ServiceState<Claude>("claude");
/** src-tauri/src/services/plugins.rs: third-party widgets from the widgets folder. */
export type Plugin = {
  id: string;
  name: string;
  version: string;
  description: string;
  author: string;
  entry: string;
  icon: string | null;
  height: number;
  collapsed: "icon" | "custom";
  settings: unknown[];
  permissions: { open: boolean; fetch: string[]; exec: string[]; backend: { program: string; args: string[] } | null };
  /** none: asks for nothing that needs consent; pending: waits for your OK; granted. */
  consent: "none" | "pending" | "granted";
  folder: string;
  /** Where Vijver looks for a newer version (the manifest's "updates"). */
  updates: string | null;
  error: string | null;
};
export type Plugins = { widgets: Plugin[]; folder: string; revision: number };
export const plugins = new ServiceState<Plugins>("plugins");
/** src-tauri/src/services/plugin_updates.rs: newer versions of third-party widgets. */
export type PluginUpdates = {
  checking: boolean;
  /** Unix seconds of the last check. */
  checked: number | null;
  available: Record<string, { version: string; notes: string }>;
  errors: Record<string, string>;
};
export const pluginUpdates = new ServiceState<PluginUpdates>("plugin-updates");
/** What `plugin_zip_inspect` returns: a widget unpacked for installing. */
export type Inspection = {
  token: string;
  id: string;
  name: string;
  version: string;
  author: string;
  description: string;
  permissions: { open: boolean; fetch: string[]; exec: string[]; backend: { program: string; args: string[] } | null };
  replaces: string | null;
  permissionsChanged: boolean;
  files: number;
  bytes: number;
};
/** A .zip dropped on a sidebar or Settings, waiting for Settings to take it (plugin_install.rs). */
export type WidgetOffer = { revision: number; inspection: Inspection | null; error: string | null };
export const widgetOffer = new ServiceState<WidgetOffer>("widget-offer");
/** src-tauri/src/services/plugin_backend.rs: status of each widget backend that should run. */
export type BackendStatus = { status: "running" | "restarting" | "failed"; error: string; restarts: number };
export const pluginBackends = new ServiceState<Record<string, BackendStatus>>("plugin-backends");
