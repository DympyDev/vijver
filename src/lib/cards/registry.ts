// Card registry: the names usable in config.toml `[sidebar] cards = [...]`.
// Future widgets become new entries here (first built-in, later loaded from a folder).
import type { Component } from "svelte";
import ClockCard from "./ClockCard.svelte";
import MediaCard from "./MediaCard.svelte";
import MinimapCard from "./MinimapCard.svelte";
import PlaceholderCard from "./PlaceholderCard.svelte";

export type CardEntry = { component: Component<any>; props?: Record<string, unknown> };

export const registry: Record<string, CardEntry | null> = {
  clock: { component: ClockCard },
  workspaces: { component: MinimapCard },
  // Hidden while nothing has played for 10 minutes (Pond).
  media: { component: MediaCard },
  notifications: {
    component: PlaceholderCard,
    props: { label: "Notifications", note: "Phase 5", height: 48 },
  },
  // Pond hides this while no installs run; it lands in Phase 7.
  installs: null,
};
