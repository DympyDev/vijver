// Per-sidebar facts cards may need (which monitor this sidebar is on).
import { getContext, setContext } from "svelte";
import { call, isTauri } from "$lib/bridge";

export class SidebarContext {
  /** LeopardWM / Windows monitor device name, e.g. `\\.\DISPLAY1`. */
  monitor = $state<string | null>(null);
  /** This sidebar's window label (popups record which sidebar opened them). */
  label = $state("MOCK");

  constructor() {
    call<string | null>("sidebar_monitor").then((m) => (this.monitor = m)).catch(() => {});
    if (isTauri) import("@tauri-apps/api/window").then(({ getCurrentWindow }) => (this.label = getCurrentWindow().label));
  }
}

const KEY = Symbol("sidebar");
export const provideSidebar = () => setContext(KEY, new SidebarContext()) as SidebarContext;
export const useSidebar = () => getContext<SidebarContext>(KEY);
