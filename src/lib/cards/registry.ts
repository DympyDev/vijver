// Card registry: the names usable in config.toml `[sidebar] cards = [...]`.
// Future widgets become new entries here (first built-in, later loaded from a folder),
// with their title and settings in widgets.ts.
import type { Component } from "svelte";
import ClockCard from "./ClockCard.svelte";
import MediaCard from "./MediaCard.svelte";
import MinimapCard from "./MinimapCard.svelte";
import NotificationsCard from "./NotificationsCard.svelte";
import InstallsCard from "./InstallsCard.svelte";
import ShortcutsCard from "./ShortcutsCard.svelte";
import StopwatchCard from "./StopwatchCard.svelte";
import SystemCard from "./SystemCard.svelte";
import WeatherCard from "./WeatherCard.svelte";
import DockerCard from "./DockerCard.svelte";
import ClaudeCard from "./ClaudeCard.svelte";

export type CardEntry = { component: Component<any>; props?: Record<string, unknown> };

export const registry: Record<string, CardEntry | null> = {
  clock: { component: ClockCard },
  workspaces: { component: MinimapCard },
  // Hidden while nothing has played for 10 minutes (Pond).
  media: { component: MediaCard },
  notifications: { component: NotificationsCard },
  // Hidden while nothing installs (Pond).
  installs: { component: InstallsCard },
  shortcuts: { component: ShortcutsCard },
  stopwatch: { component: StopwatchCard },
  system: { component: SystemCard },
  weather: { component: WeatherCard },
  docker: { component: DockerCard },
  claude: { component: ClaudeCard },
};
