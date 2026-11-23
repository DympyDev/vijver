// Sidebar widgets as Settings sees them: a title, a line about what it shows, and the
// settings it declares (with defaults). Values live in config.toml under
// [widgets.<name>]; anything not set there uses the default here.
//
// Kept apart from registry.ts (the card components) so the settings window doesn't load
// every card. A new widget adds an entry here and one in registry.ts; Settings picks up
// its settings automatically. Settings Rust reads too (media, installs) pass the same
// default to config::widget_number.
import { call } from "$lib/bridge";
import { config, plugins, type Plugin } from "$lib/services";

type Base = { key: string; label: string; note?: string };
export type WidgetSetting =
  | (Base & { kind: "toggle"; default: boolean })
  | (Base & { kind: "choice"; default: string; options: { value: string; label: string }[] })
  | (Base & { kind: "number"; default: number; min: number; max: number; step: number; unit?: string; zero?: string })
  | (Base & { kind: "text"; default: string; placeholder?: string })
  /** Pinned apps (Start-menu app ids), edited with a search-and-add list. */
  | (Base & { kind: "apps"; default: string[]; max: number })
  /** A control of its own that isn't a config.toml value (e.g. installing Claude Code hooks). */
  | (Base & { kind: "custom"; component: "claude-hooks" });

export type WidgetInfo = {
  name: string;
  title: string;
  description: string;
  settings: WidgetSetting[];
  /** Set for third-party widgets (from the widgets folder). */
  plugin?: Plugin;
};

export const WIDGETS: WidgetInfo[] = [
  {
    name: "clock",
    title: "Clock",
    description: "Time, day and battery. Click the time for the calendar, the battery for power.",
    settings: [
      {
        key: "hours",
        label: "Hours",
        kind: "choice",
        default: "system",
        options: [
          { value: "system", label: "As Windows" },
          { value: "24", label: "24-hour" },
          { value: "12", label: "12-hour" },
        ],
      },
      { key: "battery", label: "Show battery", note: "On devices with a battery.", kind: "toggle", default: true },
    ],
  },
  {
    name: "workspaces",
    title: "Workspaces",
    description: "LeopardWM's workspaces and their windows. Drag a window to move it.",
    settings: [
      { key: "spare_row", label: "Empty workspace row", note: "A row to start a new workspace from.", kind: "toggle", default: true },
      { key: "min_rows", label: "Minimum rows", kind: "number", default: 3, min: 1, max: 6, step: 1 },
    ],
  },
  {
    name: "media",
    title: "Media",
    description: "What's playing, with previous, play/pause and next.",
    settings: [
      {
        key: "hide_after",
        label: "Hide after stopping",
        note: "Minutes the card stays once playback stops.",
        kind: "number",
        default: 10,
        min: 0,
        max: 60,
        step: 1,
        unit: "min",
        zero: "Never",
      },
    ],
  },
  {
    name: "notifications",
    title: "Notifications",
    description: "How many notifications there are; click for the notification center.",
    settings: [{ key: "app_icons", label: "Recent app icons", kind: "toggle", default: true }],
  },
  {
    name: "installs",
    title: "Installs",
    description: "Apps installing or updating through winget. Hidden while nothing installs.",
    settings: [
      {
        key: "keep_finished",
        label: "Keep finished installs",
        note: "Seconds a finished install stays on the card.",
        kind: "number",
        default: 30,
        min: 5,
        max: 300,
        step: 5,
        unit: "s",
      },
    ],
  },
];

WIDGETS.push({
  name: "shortcuts",
  title: "Shortcuts",
  description: "Pinned apps for one-click starts. Collapsed, they stack in one column.",
  settings: [
    { key: "apps", label: "Pinned apps", kind: "apps", default: [], max: 16 },
    { key: "rows", label: "Rows", kind: "number", default: 2, min: 1, max: 4, step: 1 },
    { key: "columns", label: "Columns", note: "Icons get smaller with four.", kind: "number", default: 3, min: 2, max: 4, step: 1 },
  ],
});

WIDGETS.push({
  name: "stopwatch",
  title: "Stopwatch",
  description: "Time what you work on (every stretch goes to stopwatch-log.csv in the config folder), or count down.",
  settings: [
    {
      key: "mode",
      label: "Mode",
      kind: "choice",
      default: "stopwatch",
      options: [
        { value: "stopwatch", label: "Stopwatch" },
        { value: "timer", label: "Timer" },
      ],
    },
    { key: "seconds", label: "Show seconds", note: "Stopwatch.", kind: "toggle", default: true },
    { key: "today", label: "Today's total", note: "Stopwatch; click it for the work log.", kind: "toggle", default: true },
    { key: "minutes", label: "Timer length", kind: "number", default: 25, min: 1, max: 120, step: 1, unit: "min" },
  ],
});

WIDGETS.push({
  name: "system",
  title: "System monitor",
  description: "CPU, memory, GPU and network load with small graphs. Sampled only while the widget is shown.",
  settings: [
    { key: "interval", label: "Update every", kind: "number", default: 2, min: 1, max: 10, step: 1, unit: "s" },
    { key: "gpu", label: "GPU", note: "3D engine load, as in Task Manager.", kind: "toggle", default: true },
    { key: "network", label: "Network", note: "Download and upload on your network adapters.", kind: "toggle", default: true },
    { key: "graphs", label: "Graphs", kind: "toggle", default: true },
  ],
});

WIDGETS.push({
  name: "weather",
  title: "Weather",
  description: "Conditions and forecast from Open-Meteo (free, no account). Only the place name and its coordinates are sent; it updates every 30 minutes while shown.",
  settings: [
    { key: "place", label: "Place", note: "A town or city, e.g. Utrecht.", kind: "text", default: "", placeholder: "Town or city" },
    {
      key: "units",
      label: "Units",
      kind: "choice",
      default: "metric",
      options: [
        { value: "metric", label: "°C, km/h" },
        { value: "imperial", label: "°F, mph" },
      ],
    },
    {
      key: "forecast",
      label: "Forecast",
      kind: "choice",
      default: "hours",
      options: [
        { value: "hours", label: "Hours" },
        { value: "days", label: "Days" },
        { value: "none", label: "None" },
      ],
    },
  ],
});

WIDGETS.push({
  name: "docker",
  title: "Docker",
  description: "Your containers through the docker CLI, with start and stop on hover. Checked only while shown.",
  settings: [
    { key: "all", label: "Stopped containers", note: "Also list containers that aren't running.", kind: "toggle", default: true },
    { key: "rows", label: "Rows", kind: "number", default: 6, min: 1, max: 12, step: 1 },
    { key: "interval", label: "Check every", kind: "number", default: 5, min: 2, max: 60, step: 1, unit: "s" },
  ],
});

WIDGETS.push({
  name: "claude",
  title: "Claude Code",
  description: "Recent Claude Code sessions and what they're doing, read from Claude Code's own session files on this PC. Nothing is sent anywhere.",
  settings: [
    { key: "recent", label: "Sessions from the last", kind: "number", default: 3, min: 1, max: 48, step: 1, unit: "h" },
    { key: "max", label: "At most", kind: "number", default: 4, min: 1, max: 10, step: 1, unit: "sessions" },
    { key: "idle", label: "Idle sessions", note: "Quiet for 15 minutes without finishing.", kind: "toggle", default: true },
    { key: "hooks", label: "Exact states", kind: "custom", component: "claude-hooks" },
  ],
});

/** A third-party widget's declared settings, keeping only well-formed toggle, choice,
 *  number and text settings (the manifest is someone else's JSON). */
function sanitize(raw: unknown[]): WidgetSetting[] {
  const out: WidgetSetting[] = [];
  const keys = new Set<string>();
  for (const r of raw) {
    if (!r || typeof r !== "object") continue;
    const s = r as Record<string, unknown>;
    const key = s.key, label = s.label;
    if (typeof key !== "string" || !/^[a-z0-9_-]{1,40}$/.test(key) || keys.has(key) || typeof label !== "string") continue;
    const note = typeof s.note === "string" ? s.note.slice(0, 200) : undefined;
    const base = { key, label: label.slice(0, 60), note };
    if (s.kind === "toggle" && typeof s.default === "boolean") out.push({ ...base, kind: "toggle", default: s.default });
    else if (s.kind === "text" && typeof s.default === "string")
      out.push({ ...base, kind: "text", default: s.default, placeholder: typeof s.placeholder === "string" ? s.placeholder : undefined });
    else if (s.kind === "number" && [s.default, s.min, s.max, s.step].every((n) => typeof n === "number" && Number.isFinite(n)))
      out.push({
        ...base,
        kind: "number",
        default: s.default as number,
        min: s.min as number,
        max: s.max as number,
        step: s.step as number,
        unit: typeof s.unit === "string" ? s.unit.slice(0, 12) : undefined,
      });
    else if (
      s.kind === "choice" &&
      typeof s.default === "string" &&
      Array.isArray(s.options) &&
      s.options.every((o) => o && typeof o.value === "string" && typeof o.label === "string")
    )
      out.push({ ...base, kind: "choice", default: s.default, options: (s.options as { value: string; label: string }[]).slice(0, 6) });
    else continue;
    keys.add(key);
  }
  return out;
}

/** Built-in widgets, then the usable third-party ones. Reactive (reads the plugins state). */
export function allWidgets(): WidgetInfo[] {
  const third = (plugins.value?.widgets ?? [])
    .filter((p) => !p.error)
    .map((p) => ({ name: p.id, title: p.name, description: p.description, settings: sanitize(p.settings), plugin: p }));
  return [...WIDGETS, ...third];
}

export const widgetInfo = (name: string) => allWidgets().find((w) => w.name === name);

export type WidgetValue = boolean | string | number | string[];
export type WidgetValues = Record<string, WidgetValue>;

/** A widget's settings: its defaults, overridden by config.toml. Reactive when read in a
 *  $derived or template (it reads the config state). Values of the wrong type are
 *  ignored, so a typo in config.toml falls back to the default. */
export function widgetSettings(name: string): WidgetValues {
  const saved = config.value?.widgets?.[name] ?? {};
  const out: WidgetValues = {};
  for (const s of widgetInfo(name)?.settings ?? []) {
    if (s.kind === "custom") continue;
    const v = saved[s.key];
    const ok =
      s.kind === "toggle"
        ? typeof v === "boolean"
        : s.kind === "number"
          ? typeof v === "number"
          : s.kind === "apps"
            ? Array.isArray(v) && v.every((x) => typeof x === "string")
            : typeof v === "string";
    out[s.key] = ok ? (v as WidgetValue) : s.default;
  }
  return out;
}

export function setWidgetSetting(name: string, key: string, value: WidgetValue) {
  return call("config_set", { key: `widgets.${name}.${key}`, value });
}
