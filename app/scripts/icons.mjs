// Builds Vijver's icons from Phosphor Icons (MIT, https://phosphoricons.com):
// assets/icons/<weight>/<name>.svg for every weight, and src/icons.rs, the table
// `ui::icon_path` reads them from. A theme picks the weight (`icon-weight`).
//
//   npm pack @phosphor-icons/core      (in an empty folder; then untar it)
//   node scripts/icons.mjs <that folder>/package
//
// Vijver's own names stay, so the code doesn't change when an icon does.

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const WEIGHTS = ["thin", "light", "regular", "bold", "fill", "duotone"];

// Vijver name → Phosphor name. "name@weight" keeps one weight whatever the theme says
// (tiny glyphs, and the selected power mode, which is filled). `{ dim, over }` draws
// `dim` faintly with `over` on top (Wi-Fi strength).
const MAP = {
    // Sidebar controls
    wifi: "wifi-high",
    "no-internet": "wifi-x",
    disconnected: "wifi-slash",
    ethernet: "network",
    "ethernet-no-internet": "network-x",
    sound: "speaker-high",
    "volume-mute": "speaker-slash",
    settings: "gear-six",
    collapse: "arrow-line-down",
    // Wi-Fi panel
    "signal-1": { dim: "wifi-high", over: "wifi-low" },
    "signal-2": { dim: "wifi-high", over: "wifi-medium" },
    "signal-3": "wifi-high",
    lock: "lock-simple",
    add: "plus",
    // Battery and power modes
    bolt: "lightning@fill",
    "battery-plus": "plus@bold",
    eco: "leaf",
    "eco-active": "leaf@fill",
    balanced: "scales",
    "balanced-active": "scales@fill",
    performance: "gauge",
    "performance-active": "gauge@fill",
    brightness: "sun",
    // Bluetooth panel
    "bt-bluetooth": "bluetooth",
    "bt-search": "magnifying-glass",
    "bt-info": "info",
    "bt-check": "check@bold",
    "bt-failed": "warning-circle",
    "bt-connecting-1": "hourglass-simple-high",
    "bt-connecting-2": "hourglass-simple-low",
    "bt-searching-1": "hourglass-high",
    "bt-searching-2": "hourglass-low",
    "bt-headphone": "headphones",
    "bt-speaker": "speaker-hifi",
    "bt-keyboard": "keyboard",
    "bt-mouse": "mouse",
    "bt-phone": "device-mobile",
    // Media and stopwatch
    play: "play",
    pause: "pause",
    next: "skip-forward",
    previous: "skip-back",
    "stopwatch-start": "play",
    "stopwatch-pause": "pause",
    "stopwatch-reset": "arrow-counter-clockwise",
    "stopwatch-cancel": "stop",
    // Calendar
    "chevron-up": "caret-up",
    "chevron-down": "caret-down",
    return: "arrow-u-up-left",
    // Settings overlay and launcher
    "session-appearance": "palette",
    "session-sidebar": "sidebar-simple",
    "session-system": "sliders-horizontal",
    "session-lock": "lock-simple",
    "session-sleep": "moon",
    "session-restart": "arrow-clockwise",
    "session-power": "power",
    "settings-bluetooth": "bluetooth",
    "settings-information": "info",
    "updates-available": "download-simple",
    "updates-complete": "check-circle",
    "updates-restart": "arrow-clockwise",
    "accordion-chevron": "caret-down",
    search: "magnifying-glass",
    // Cards
    bell: "bell",
    plus: "plus",
    check: "check@bold",
    close: "x",
    "install-check": "check-circle",
    "install-cross": "x-circle",
    "screenshot-close": "x",
    "screenshot-copy": "copy",
    // Theme editor
    "editor-undo": "arrow-u-up-left",
    "editor-redo": "arrow-u-up-right",
    // Quick toggles
    "qt-wifi": "wifi-high",
    "qt-bluetooth": "bluetooth",
    "qt-mobile": "cell-signal-full",
    "qt-airplane": "airplane",
    "qt-hotspot": "broadcast",
    "qt-dnd": "bell-z",
    "qt-night-light": "moon-stars",
    "qt-dark-mode": "circle-half",
    "qt-keep-awake": "coffee",
    "qt-mute": "speaker-slash",
    "qt-mic-mute": "microphone-slash",
};

const pkg = process.argv[2];
if (!pkg || !fs.existsSync(path.join(pkg, "assets", "regular"))) {
    console.error("usage: node scripts/icons.mjs <@phosphor-icons/core package folder>");
    process.exit(1);
}
const root = path.join(path.dirname(fileURLToPath(import.meta.url)), "..");
const out = path.join(root, "assets", "icons");

const source = (name, weight) => {
    const file = weight === "regular" ? `${name}.svg` : `${name}-${weight}.svg`;
    const p = path.join(pkg, "assets", weight, file);
    if (!fs.existsSync(p)) throw new Error(`Phosphor has no ${weight} ${name}`);
    return fs.readFileSync(p, "utf8");
};
// The shapes inside the <svg>, white: the shell tints icons as it draws them.
const inner = (svg) => svg.replace(/^<svg[^>]*>/, "").replace(/<\/svg>\s*$/, "").replaceAll("currentColor", "white");
const wrap = (body) => `<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256" fill="white">${body}</svg>\n`;

const svg = (spec, weight) => {
    if (typeof spec === "object") {
        // Duotone already draws the whole fan faintly behind the bars.
        if (weight === "duotone") return wrap(inner(source(spec.over, weight)));
        return wrap(`<g opacity="0.3">${inner(source(spec.dim, weight))}</g>${inner(source(spec.over, weight))}`);
    }
    const [name, fixed] = spec.split("@");
    return wrap(inner(source(name, fixed ?? weight)));
};

fs.rmSync(out, { recursive: true, force: true });
const rows = [];
for (const [name, spec] of Object.entries(MAP).sort(([a], [b]) => a.localeCompare(b))) {
    const fixed = typeof spec === "string" && spec.includes("@");
    const files = WEIGHTS.map((w) => {
        const dir = fixed ? "fixed" : w;
        fs.mkdirSync(path.join(out, dir), { recursive: true });
        fs.writeFileSync(path.join(out, dir, `${name}.svg`), svg(spec, w));
        return `include_str!("../assets/icons/${dir}/${name}.svg")`;
    });
    rows.push(fixed ? `    ("${name}", [${Array(6).fill(files[0]).join(", ")}]),` : `    ("${name}", [\n        ${files.join(",\n        ")},\n    ]),`);
}
fs.copyFileSync(path.join(pkg, "LICENSE"), path.join(out, "LICENSE"));

const rust = `//! Generated by \`scripts/icons.mjs\` from Phosphor Icons (MIT, assets/icons/LICENSE).
//! Don't edit: change the map in the script and run it again.

/// The weights, in the order of each icon's files.
pub const WEIGHTS: [&str; 6] = ${JSON.stringify(WEIGHTS).replaceAll(",", ", ")};

/// Every icon by Vijver's name, one SVG per weight.
pub const ICONS: &[(&str, [&str; 6])] = &[
${rows.join("\n")}
];
`;
fs.writeFileSync(path.join(root, "src", "icons.rs"), rust);
console.log(`${rows.length} icons, ${WEIGHTS.length} weights`);
