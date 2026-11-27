// Theme tokens, format 2 (docs/themes.md).
//
// A theme sets a small set of *semantic* tokens: base colours, "cards" (everything in
// the sidebar), "panels" (popups, launcher, toasts, settings pages), the overlay and
// controls. Every per-element token the components use (`sidebar-divider`,
// `workspace-active-ring`, `notification-close-fill`, …) is *derived* from those here,
// unless the theme sets it itself (the editor's Advanced section). New features should
// use the semantic tokens directly, so they follow every theme for free.

export type Tokens = Record<string, string | number>;

// ---------- colour helpers ----------

export type Rgba = { r: number; g: number; b: number; a: number };

export function parseColor(value: string): Rgba | null {
  const v = String(value).trim();
  const hex = /^#([0-9a-f]{3,8})$/i.exec(v);
  if (hex) {
    let h = hex[1];
    if (h.length === 3 || h.length === 4) h = [...h].map((c) => c + c).join("");
    if (h.length !== 6 && h.length !== 8) return null;
    const n = (i: number) => parseInt(h.slice(i, i + 2), 16);
    return { r: n(0), g: n(2), b: n(4), a: h.length === 8 ? Math.round((n(6) / 255) * 1000) / 1000 : 1 };
  }
  const fn = /^rgba?\(\s*([\d.]+)[\s,]+([\d.]+)[\s,]+([\d.]+)(?:[\s,/]+([\d.]+%?))?\s*\)$/i.exec(v);
  if (fn) {
    const a = fn[4] === undefined ? 1 : fn[4].endsWith("%") ? parseFloat(fn[4]) / 100 : parseFloat(fn[4]);
    return { r: +fn[1], g: +fn[2], b: +fn[3], a: Math.max(0, Math.min(1, a)) };
  }
  return null;
}

const hex2 = (n: number) => Math.round(Math.max(0, Math.min(255, n))).toString(16).padStart(2, "0").toUpperCase();

export function formatColor(c: Rgba): string {
  const a = Math.round(c.a * 1000) / 1000;
  return a >= 1
    ? `#${hex2(c.r)}${hex2(c.g)}${hex2(c.b)}`
    : `rgba(${Math.round(c.r)}, ${Math.round(c.g)}, ${Math.round(c.b)}, ${a})`;
}

export const toHex = (c: Rgba) => `#${hex2(c.r)}${hex2(c.g)}${hex2(c.b)}`.toLowerCase();

const BLACK: Rgba = { r: 0, g: 0, b: 0, a: 1 };
const WHITE: Rgba = { r: 255, g: 255, b: 255, a: 1 };
const color = (v: string | number | undefined, fallback = WHITE) => parseColor(String(v ?? "")) ?? fallback;
/** The colour at opacity `a` (e.g. text at 10% for a divider). */
const alpha = (v: string | number | undefined, a: number) => formatColor({ ...color(v), a });
/** Opaque mix: `t` of `v` over `base`. */
const mix = (v: string | number | undefined, base: Rgba, t: number) => {
  const c = color(v);
  return formatColor({ r: base.r + (c.r - base.r) * t, g: base.g + (c.g - base.g) * t, b: base.b + (c.b - base.b) * t, a: 1 });
};

/** Relative luminance (WCAG), 0 = black, 1 = white; alpha ignored. */
export function luminance(v: string | number | undefined) {
  const c = color(v, BLACK);
  const lin = (n: number) => {
    const s = n / 255;
    return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b);
}
/** A light surface (a light theme's cards or panels). */
export const isLight = (v: string | number | undefined) => luminance(v) > 0.4;
/** What shades are mixed towards on a surface: black on dark ones, white on light ones. */
const ground = (surface: string | number | undefined) => (isLight(surface) ? WHITE : BLACK);
/** A companion for a status colour, for a glyph on it or a fill under it: a deep shade
 *  of a bright colour (Pond's dark brown on yellow), a pale one of a dark colour. */
const deep = (v: string | number | undefined) => (luminance(v) > 0.3 ? mix(v, BLACK, 0.3) : mix(v, WHITE, 0.22));

// ---------- the semantic tokens ----------

export type TokenMeta = {
  token: string;
  label: string;
  kind: "color" | "gradient" | "number" | "choice" | "font";
  min?: number;
  max?: number;
  step?: number;
  /** For "choice": the values and their labels. */
  options?: { value: string; label: string }[];
};

export const SEMANTIC: { name: string; note: string; tokens: TokenMeta[] }[] = [
  {
    name: "Base",
    note: "Text and accent used everywhere.",
    tokens: [
      { token: "text", label: "Text", kind: "color" },
      { token: "accent", label: "Accent", kind: "color" },
      { token: "on-accent", label: "Text on accent", kind: "color" },
      { token: "outline", label: "Outline", kind: "color" },
    ],
  },
  {
    name: "Type",
    note: "Typefaces: any installed font or one Vijver bundles. A face that isn't installed falls back to Segoe UI.",
    tokens: [
      { token: "font", label: "Text", kind: "font" },
      { token: "font-display", label: "Headings", kind: "font" },
      { token: "font-clock", label: "Clock", kind: "font" },
    ],
  },
  {
    name: "Cards",
    note: "Everything in the sidebar: clock, minimap, media, notifications, controls. On glass themes the fill's opacity is the cards' transparency; the blurred wallpaper can go behind them instead of the windows.",
    tokens: [
      { token: "card-fill", label: "Fill", kind: "color" },
      { token: "card-hover-fill", label: "Hover fill", kind: "color" },
      { token: "card-outline", label: "Outline", kind: "color" },
      { token: "card-text", label: "Text", kind: "color" },
      { token: "card-control", label: "Button", kind: "color" },
      { token: "card-control-hover", label: "Button hover", kind: "color" },
      { token: "card-control-selected", label: "Button selected", kind: "color" },
      { token: "card-radius", label: "Corner radius", kind: "number", min: 0, max: 28, step: 1 },
      { token: "card-sheen", label: "Glass sheen", kind: "number", min: 0, max: 1, step: 0.05 },
      {
        token: "card-backdrop",
        label: "Behind glass",
        kind: "choice",
        options: [
          { value: "none", label: "Windows" },
          { value: "wallpaper", label: "Wallpaper" },
        ],
      },
      { token: "card-blur", label: "Wallpaper blur", kind: "number", min: 0, max: 60, step: 1 },
      { token: "card-saturation", label: "Wallpaper saturation", kind: "number", min: 0, max: 2, step: 0.05 },
    ],
  },
  {
    name: "Panels",
    note: "Popups (calendar, battery, Wi-Fi, sound, Bluetooth, notifications), the launcher, toasts and settings pages.",
    tokens: [
      { token: "panel-fill", label: "Fill", kind: "color" },
      { token: "panel-gradient", label: "Gradient (replaces fill)", kind: "gradient" },
      { token: "panel-outline", label: "Outline", kind: "color" },
      { token: "panel-text", label: "Text", kind: "color" },
      { token: "panel-row", label: "Row", kind: "color" },
      { token: "panel-row-hover", label: "Row hover", kind: "color" },
      { token: "panel-control", label: "Button", kind: "color" },
      { token: "panel-radius", label: "Corner radius", kind: "number", min: 0, max: 16, step: 1 },
    ],
  },
  {
    name: "Overlay",
    note: "The settings overlay.",
    tokens: [{ token: "overlay-dim", label: "Dim", kind: "number", min: 0, max: 1, step: 0.01 }],
  },
  {
    name: "Controls",
    note: "Sliders, toggles, buttons and minimap icons.",
    tokens: [
      { token: "control-fill", label: "Fill", kind: "color" },
      { token: "control-track", label: "Track", kind: "color" },
      { token: "control-roundness", label: "Roundness", kind: "number", min: 0, max: 1, step: 0.05 },
    ],
  },
  {
    name: "Status",
    note: "States and modes: battery, power modes, session buttons, toggles, widget states and the update badge. On a light theme, use deeper shades so they read on light cards.",
    tokens: [
      { token: "status-good", label: "Good (charging, running, on, Eco)", kind: "color" },
      { token: "status-warning", label: "Warning (waiting, paused, Performance)", kind: "color" },
      { token: "status-caution", label: "Caution (battery low)", kind: "color" },
      { token: "status-danger", label: "Danger (errors, battery critical, off)", kind: "color" },
      { token: "status-special", label: "Special (Balanced, Sleep)", kind: "color" },
    ],
  },
];

export const SEMANTIC_TOKENS = new Set(SEMANTIC.flatMap((g) => g.tokens.map((t) => t.token)));

// ---------- derived (per-element) tokens ----------

const offKnob = (t: Tokens) => (isLight(t["panel-fill"]) ? String(t["status-danger"]) : mix(t["status-danger"], WHITE, 0.65));

type Rule = (t: Tokens) => string | number;

/** Per-element tokens by area, each derived from the semantic ones. Order = the editor's Advanced section. */
export const DERIVED: { name: string; rules: Record<string, Rule> }[] = [
  {
    name: "Base",
    rules: {
      selection: (t) => t.accent,
      border: (t) => mix(t["panel-text"], ground(t["panel-fill"]), 0.24),
      surface: (t) => mix(t["panel-text"], ground(t["panel-fill"]), 0.11),
      "error-text": (t) => t.accent,
      "row-hover": (t) => alpha(t["panel-text"], 0.06),
      "select-fill": (t) => alpha(t["panel-text"], 0.12),
      "control-hover": (t) => t["panel-row-hover"],
      "field-focus": (t) => alpha(t["panel-text"], 0.08),
      "accordion-row": (t) => t["panel-row"],
    },
  },
  {
    name: "Sidebar",
    rules: {
      "sidebar-background": (t) => t["card-fill"],
      "sidebar-card-fill": (t) => t["card-fill"],
      "sidebar-card-hover-fill": (t) => t["card-hover-fill"],
      "sidebar-card-outline": (t) => t["card-outline"],
      "sidebar-foreground": (t) => t["card-text"],
      "sidebar-border": (t) => mix(t["card-text"], ground(t["card-fill"]), 0.19),
      "sidebar-divider": (t) => alpha(t["card-text"], 0.1),
      "sidebar-inner-outline": (t) => alpha(t["card-text"], 0.2),
      "sidebar-slider-track": (t) => alpha(t["card-text"], 0.2),
      "sidebar-button-rest": (t) => t["card-control"],
      "sidebar-button-hover": (t) => t["card-control-hover"],
      "sidebar-button-selected": (t) => t["card-control-selected"],
      "clock-chip-border": (t) => alpha(t["card-text"], 0.2),
      "install-hover": (t) => alpha(t["card-text"], 0.05),
      "feedback-dot-off": (t) => alpha(t["card-text"], 0.2),
      "inline-fill": (t) => alpha(t["card-text"], 0.1),
      "inline-hover-fill": (t) => alpha(t["card-text"], 0.14),
    },
  },
  {
    name: "Minimap",
    rules: {
      "workspace-active-indicator-color": (t) => alpha(t["card-text"], 0.05),
      "workspace-active-ring": (t) => t["card-outline"],
      "workspace-collapsed-active": (t) => alpha(t["card-text"], 0.08),
      "workspace-control-hover": (t) => t["card-control-hover"],
      "workspace-icon-outline": (t) => t["card-outline"],
      "workspace-launcher-active": (t) => alpha(t["card-text"], 0.05),
      "workspace-placeholder-color": (t) => alpha(t["card-text"], 0.3),
      "workspace-number-background": (t) => mix(t["card-text"], ground(t["card-fill"]), 0.36),
      "workspace-number-text": (t) => t["card-text"],
      "workspace-number-drag-background": (t) => mix(t["card-text"], ground(t["card-fill"]), 0.47),
      "workspace-drag-background": (t) => mix(t["card-text"], ground(t["card-fill"]), 0.33),
      "workspace-drop-fill": (t) => alpha(t["card-text"], 0.2),
      "workspace-drop-stroke": (t) => alpha(t["card-text"], 0.2),
    },
  },
  {
    name: "Panels",
    rules: {
      "panel-surface": (t) => t["panel-fill"],
      "panel-border": (t) => t["panel-outline"],
      "drawer-fill": (t) => alpha(t["panel-text"], 0.08),
      "drawer-hover": (t) => alpha(t["panel-text"], 0.12),
      "drawer-row-hover": (t) => t["panel-row-hover"],
      "drawer-slider-track": (t) => alpha(t["panel-text"], 0.1),
      "close-fill": (t) => t["panel-control"],
      "close-border": (t) => t["panel-outline"],
      "close-glyph": (t) => t["panel-text"],
      "close-hover": (t) => t.accent,
      "close-hover-border": (t) => alpha(t.accent, 0.5),
      "close-hover-glyph": (t) => t["on-accent"],
      "calendar-gradient": (t) => t["panel-gradient"],
      "today-fill": (t) => t.accent,
      "week-fill": (t) => alpha(t["panel-text"], 0.06),
    },
  },
  {
    name: "Notifications",
    rules: {
      "notification-text": (t) => t["panel-text"],
      "notification-title": (t) => t["panel-text"],
      "notification-hover": (t) => alpha(t["panel-text"], 0.08),
      "notification-close-fill": (t) => mix(t.accent, WHITE, 0.75),
      "notification-close-hover": (t) => t.accent,
      "dismiss-glyph": (t) => t["on-accent"],
      "dismiss-hover-glyph": (t) => t["on-accent"],
    },
  },
  {
    name: "Settings overlay",
    rules: {
      "overlay-opacity": (t) => t["overlay-dim"],
      "overlay-tint": (t) => (isLight(t["panel-fill"]) ? "#F4F3F0" : "#101010"),
      // Light themes: pale cards over the pale dim (a tint of the text would read as grey).
      "menu-card": (t) => (isLight(t["panel-fill"]) ? alpha(t["panel-fill"], 0.6) : alpha(t["panel-text"], 0.12)),
      "menu-card-hover": (t) => (isLight(t["panel-fill"]) ? alpha(t["panel-fill"], 0.85) : alpha(t["panel-text"], 0.2)),
      "menu-card-border": (t) => t["panel-outline"],
      "menu-card-hover-border": (t) => alpha(t.accent, 0.45),
      "menu-card-hover-gradient": () => "none",
      "menu-control": (t) => alpha(t["panel-text"], 0.14),
      "modal-surface": (t) => t["panel-fill"],
      "modal-gradient": (t) => t["panel-gradient"],
      "modal-border": (t) => t["panel-outline"],
      "session-control": (t) => alpha(t["panel-text"], isLight(t["panel-fill"]) ? 0.07 : 0.15),
    },
  },
  {
    name: "Controls",
    rules: {
      "slider-fill": (t) => t["control-fill"],
      "slider-track": (t) => t["control-track"],
      "slider-bubble": (t) => mix(t["control-fill"], ground(t["panel-fill"]), 0.9),
      "slider-bubble-text": (t) => (isLight(mix(t["control-fill"], ground(t["panel-fill"]), 0.9)) ? "#000000" : "#FFFFFF"),
      // Pond's toggles: a green knob when on, a salmon one when off, each with a dash
      // in a deep shade of itself.
      "toggle-on": (t) => t["status-good"],
      "toggle-on-glyph": (t) => deep(t["status-good"]),
      // (Off: the danger colour lightened on dark themes, as is on light ones.)
      "toggle-off": (t) => offKnob(t),
      "toggle-off-glyph": (t) => deep(offKnob(t)),
    },
  },
  {
    name: "Status",
    rules: {
      "battery-charging": (t) => t["status-good"],
      "battery-low": (t) => t["status-warning"],
      "battery-very-low": (t) => t["status-caution"],
      "battery-critical": (t) => t["status-danger"],
      "power-eco": (t) => t["status-good"],
      "power-balanced": (t) => t["status-special"],
      "power-performance": (t) => t["status-warning"],
      "session-lock": (t) => t["status-warning"],
      "session-sleep": (t) => t["status-special"],
      "session-restart": (t) => t["status-good"],
      "session-power": (t) => t["status-danger"],
      "session-lock-control": (t) => deep(t["status-warning"]),
      "session-sleep-control": (t) => deep(t["status-special"]),
      "session-restart-control": (t) => deep(t["status-good"]),
      "session-power-control": (t) => deep(t["status-danger"]),
      // The glyph on a hovered session button sits on its deep control colour.
      "session-glyph": (t) => (isLight(deep(t["status-good"])) ? "#1C1B19" : "#FFFFFF"),
      // Text on a status colour (the clock's battery badge, a widget's warning bar).
      "on-status": (t) => (luminance(t["status-warning"]) > 0.3 ? "#2B2410" : "#FFFFFF"),
      "update-available": (t) => t.accent,
      "update-complete": (t) => t["status-good"],
    },
  },
];

const RULES: Record<string, Rule> = Object.assign({}, ...DERIVED.map((g) => g.rules));
export const DERIVED_TOKENS = new Set(Object.keys(RULES));

/** Corner radius of popup windows as Windows can draw it (none, small 4 px, round 8 px). */
export function windowRadius(panelRadius: number) {
  return panelRadius <= 0 ? 0 : panelRadius <= 6 ? 4 : 8;
}

/**
 * Complete tokens for a theme: semantic ones as given, every per-element token derived
 * unless the theme sets it itself, plus `panel-window-radius`.
 */
export function deriveTokens(input: Tokens): Tokens {
  const out: Tokens = { ...input };
  for (const [token, rule] of Object.entries(RULES)) {
    if (!(token in input)) out[token] = rule(input);
  }
  out["panel-window-radius"] = windowRadius(Number(input["panel-radius"] ?? 8));
  return out;
}

/** The derived value of one per-element token, ignoring any override (the editor's "inherited"). */
export function derivedValue(input: Tokens, token: string) {
  return RULES[token]?.(input);
}

const GENERIC = new Set(["serif", "sans-serif", "monospace", "cursive", "fantasy", "system-ui", "math", "emoji"]);

/** A font token as a CSS family list: each name quoted (so "Bahnschrift SemiBold" or a
 *  name starting with a digit works), generic families and quoted names left alone. */
export function fontFamilies(value: string) {
  return value
    .split(",")
    .map((f) => f.trim())
    .filter(Boolean)
    .map((f) => (/^["']/.test(f) || GENERIC.has(f) || f.startsWith("ui-") ? f : `"${f.replace(/"/g, "")}"`))
    .join(", ");
}

export const isFontToken = (token: string) => token === "font" || token === "font-display" || token === "font-clock";

/** A token as a CSS value: radii and blur are pixels, fonts quoted family lists,
 *  everything else as written. */
export function cssValue(token: string, value: string | number) {
  if (isFontToken(token)) return fontFamilies(String(value));
  return (token.endsWith("-radius") || token.endsWith("-blur")) && typeof value === "number" ? `${value}px` : String(value);
}

/** `--token: value` declarations for a set of tokens (a theme, or a scoped preview). */
export function cssVars(tokens: Tokens) {
  return Object.entries(tokens)
    .map(([k, v]) => `--${k}: ${cssValue(k, v)}`)
    .join("; ");
}

// ---------- editor helpers ----------

/** What kind of control a value needs when no metadata says so. */
export function kindOf(value: string | number | undefined): TokenMeta["kind"] {
  if (typeof value === "number" || /^-?[\d.]+$/.test(String(value ?? "").trim())) return "number";
  return parseColor(String(value ?? "")) ? "color" : "gradient";
}

/** A readable label for a per-element token ("sidebar-divider" in Sidebar → "Divider"). */
export function tokenLabel(token: string, group: string) {
  const prefixes: Record<string, string[]> = {
    Sidebar: ["sidebar-"],
    Minimap: ["workspace-"],
    Notifications: ["notification-"],
    "Settings overlay": ["menu-"],
  };
  let t = token;
  for (const p of prefixes[group] ?? []) if (t.startsWith(p)) t = t.slice(p.length);
  t = t.replace(/-color$/, "").replace(/-/g, " ");
  return t.charAt(0).toUpperCase() + t.slice(1);
}
