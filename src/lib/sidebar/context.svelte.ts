// Per-sidebar facts cards may need (which monitor this sidebar is on).
import { getContext, setContext } from "svelte";
import { call } from "$lib/bridge";

export class SidebarContext {
  /** LeopardWM / Windows monitor device name, e.g. `\\.\DISPLAY1`. */
  monitor = $state<string | null>(null);

  constructor() {
    call<string | null>("sidebar_monitor").then((m) => (this.monitor = m)).catch(() => {});
  }
}

const KEY = Symbol("sidebar");
export const provideSidebar = () => setContext(KEY, new SidebarContext());
export const useSidebar = () => getContext<SidebarContext>(KEY);
