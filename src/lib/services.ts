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

export const config = new ServiceState<Config>("config");
export const theme = new ServiceState<Theme>("theme");
export const sidebar = new ServiceState<Sidebar>("sidebar");
export const wallpaper = new ServiceState<Wallpaper>("wallpaper");
