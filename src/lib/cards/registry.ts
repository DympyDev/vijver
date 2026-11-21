// Card registry: the names usable in config.toml `[sidebar] cards = [...]`.
// Future widgets become new entries here (first built-in, later loaded from a folder).
import type { Component } from "svelte";
import ClockCard from "./ClockCard.svelte";
import PlaceholderCard from "./PlaceholderCard.svelte";

export type CardEntry = { component: Component<any>; props?: Record<string, unknown> };

export const registry: Record<string, CardEntry | null> = {
  clock: { component: ClockCard },
  // Pond's minimap grid: 3 rows of 40 px controls + padding = 160 px minimum.
  workspaces: {
    component: PlaceholderCard,
    props: { label: "Workspaces", note: "Phase 2 · LeopardWM", height: 160, collapsedHeight: 136 },
  },
  notifications: {
    component: PlaceholderCard,
    props: { label: "Notifications", note: "Phase 5", height: 48 },
  },
  // Pond hides these while idle (nothing playing / no installs), so until their
  // phases land they simply don't render.
  media: null,
  installs: null,
};
