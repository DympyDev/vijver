// Pond notifications/State.qml helpers: title/message fallbacks, time labels, icons.
import { appIcon } from "$lib/icons.svelte";
import type { NotificationItem, Notifications } from "$lib/services";

/** Pond: the summary, else the app name. */
export const title = (n: NotificationItem) => n.title || n.app;
/** Pond: the body, else the summary. */
export const message = (n: NotificationItem) => n.body || n.title;

/** A clock for relative labels ("Now", "5m", "2h", "3d"), ticking every 30 s. */
class Now {
  value = $state(Date.now());
  constructor() {
    setInterval(() => (this.value = Date.now()), 30_000);
  }
}
export const now = new Now();

export function relativeTime(time: number) {
  const minutes = Math.max(0, Math.floor((now.value - time) / 60_000));
  if (minutes < 1) return "Now";
  if (minutes < 60) return `${minutes}m`;
  if (minutes < 1440) return `${Math.floor(minutes / 60)}h`;
  return `${Math.floor(minutes / 1440)}d`;
}

/** Pond shows "h:mm AM"; Vijver follows the Windows 12/24 h setting like the clock. */
export const timeLabel = (time: number) => new Date(time).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });

/** The sender's Start-menu icon (crisp), else its package logo or registered icon file. */
export function iconFor(state: Notifications | undefined, aumid: string): string | null {
  const icon = state?.icons[aumid];
  return appIcon(icon?.key ?? undefined)?.url ?? icon?.url ?? null;
}

/** Pond recentApps: up to five distinct senders, newest first. */
export function recentApps(items: NotificationItem[]) {
  const seen = new Set<string>();
  const out: { key: string; name: string; aumid: string }[] = [];
  for (const n of items) {
    const key = (n.aumid || n.app).toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    out.push({ key, name: n.app, aumid: n.aumid });
    if (out.length >= 5) break;
  }
  return out;
}
