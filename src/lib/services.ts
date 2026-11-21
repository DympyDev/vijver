// Typed handles to the Rust services. One instance per window.
import { ServiceState } from "./state.svelte";

export type Config = {
  theme: string;
  sidebar: { expanded: boolean; cards: string[] };
  launcher: { hotkey: string };
  startup: { autostart: boolean };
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

export type Battery = { present: boolean; percentage: number; charging: boolean };
export type Popup = { name: string | null; monitor: string | null };

export const config = new ServiceState<Config>("config");
export const theme = new ServiceState<Theme>("theme");
export const sidebar = new ServiceState<Sidebar>("sidebar");
export const wallpaper = new ServiceState<Wallpaper>("wallpaper");
export const workspaces = new ServiceState<Workspaces>("workspaces");
export const media = new ServiceState<Media>("media");
export const battery = new ServiceState<Battery>("battery");
export const popup = new ServiceState<Popup>("popup");
