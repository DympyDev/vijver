#!/usr/bin/env node
// Ports Pond's QML colour schemes (shell/themes/*.qml) to flat Vijver theme JSON.
//
//   node tools/port-themes.mjs <path-to-pond-interface> [out-dir]
//
// QML theme files are a chain of objects (Unthemed <- Daylight <- Hazel ...) whose
// property values are JS expressions that reference each other and call Qt.alpha,
// Qt.rgba and Qt.tint. Like QML bindings, a child's override changes every base
// expression that references it, so we merge the expression maps first and only then
// evaluate, lazily, with the merged map as scope.
//
// Source: https://github.com/bflycomputer/pond-interface (BSD-3-Clause,
// © Butterfly Interaction Inc.; see third_party/pond-interface/LICENSE).

import { readFileSync, writeFileSync, mkdirSync, readdirSync } from "node:fs";
import { join, basename } from "node:path";
import { execSync } from "node:child_process";

const [pondDir, outDir = "src-tauri/themes"] = process.argv.slice(2);
if (!pondDir) {
  console.error("usage: node tools/port-themes.mjs <pond-interface checkout> [out-dir]");
  process.exit(1);
}
const themeDir = join(pondDir, "shell", "themes");

// ---------- colours ----------
class Color {
  constructor(r, g, b, a = 1) { Object.assign(this, { r, g, b, a }); }
  css() {
    const c = (v) => Math.round(Math.min(1, Math.max(0, v)) * 255);
    const a = Math.round(this.a * 1000) / 1000;
    if (a === 1) return "#" + [this.r, this.g, this.b].map((v) => c(v).toString(16).padStart(2, "0")).join("").toUpperCase();
    return `rgba(${c(this.r)}, ${c(this.g)}, ${c(this.b)}, ${a})`;
  }
}
const NAMED = { white: "#FFFFFF", black: "#000000", transparent: "#00FFFFFF" };
function toColor(v) {
  if (v instanceof Color) return v;
  if (typeof v !== "string") throw new Error(`not a colour: ${v}`);
  let hex = (NAMED[v.toLowerCase()] ?? v).replace("#", "");
  if (!/^[0-9a-f]+$/i.test(hex)) throw new Error(`unknown colour: ${v}`);
  const n = (i) => parseInt(hex.slice(i, i + 2), 16) / 255;
  if (hex.length === 6) return new Color(n(0), n(2), n(4), 1);
  if (hex.length === 8) return new Color(n(2), n(4), n(6), n(0)); // Qt: #AARRGGBB
  throw new Error(`bad hex colour: ${v}`);
}
const Qt = {
  rgba: (r, g, b, a) => new Color(r, g, b, a),
  alpha: (c, a) => { const x = toColor(c); return new Color(x.r, x.g, x.b, a); },
  // QColor tint(): alpha-composite `tint` over `base`.
  tint: (base, tint) => {
    const b = toColor(base), t = toColor(tint);
    if (t.a >= 1) return t;
    if (t.a <= 0) return b;
    const inv = 1 - t.a;
    return new Color(t.r * t.a + b.r * inv, t.g * t.a + b.g * inv, t.b * t.a + b.b * inv, t.a + inv * b.a);
  },
  gradient: (stops) => ({ gradient: stops }),
};

// ---------- QML parsing ----------
function parse(file) {
  const src = readFileSync(join(themeDir, file), "utf8")
    .replace(/\/\/.*$/gm, "")
    .replace(/^import .*$/gm, "");
  const m = src.match(/^\s*(\w+)\s*\{([\s\S]*)\}\s*$/);
  if (!m) throw new Error(`can't parse ${file}`);
  const [, base, body] = m;
  const props = {}; // name -> { type, expr }
  let i = 0;
  while (i < body.length) {
    const rest = body.slice(i);
    const head = rest.match(/^\s*(?:property\s+(\w+)\s+)?(\w+)\s*:\s*/);
    if (!head) { if (/^\s*$/.test(rest)) break; throw new Error(`${file}: unexpected "${rest.slice(0, 40)}"`); }
    i += head[0].length;
    // Value runs to end of line, or to the matching brace for `Gradient { ... }`.
    let expr;
    if (/^Gradient\s*\{/.test(body.slice(i))) {
      let depth = 0, j = body.indexOf("{", i);
      do { if (body[j] === "{") depth++; else if (body[j] === "}") depth--; j++; } while (depth > 0);
      const stops = [...body.slice(i, j).matchAll(/GradientStop\s*\{\s*position:\s*([\d.]+)\s*;\s*color:\s*([^}]+?)\s*\}/g)]
        .map((s) => `[${s[1]}, ${s[2]}]`);
      expr = `Qt.gradient([${stops.join(", ")}])`;
      i = j;
    } else {
      const end = body.indexOf("\n", i);
      expr = body.slice(i, end < 0 ? undefined : end).trim().replace(/;$/, "");
      i = end < 0 ? body.length : end;
    }
    props[head[2]] = { type: head[1], expr };
  }
  return { name: basename(file, ".qml"), base, props };
}

const files = readdirSync(themeDir).filter((f) => f.endsWith(".qml"));
const parsed = Object.fromEntries(files.map((f) => { const p = parse(f); return [p.name, p]; }));

function chain(name) {
  const out = [];
  for (let t = parsed[name]; t; t = parsed[t.base]) out.unshift(t);
  return out;
}

function evaluate(name) {
  const merged = {}, types = {};
  for (const t of chain(name))
    for (const [k, { type, expr }] of Object.entries(t.props)) {
      merged[k] = expr;
      if (type) types[k] = type;
    }
  const cache = {}, resolving = new Set();
  const scope = new Proxy({}, {
    has: (_, k) => k in merged,
    get: (_, k) => resolve(k),
  });
  function resolve(k) {
    if (k in cache) return cache[k];
    if (resolving.has(k)) throw new Error(`${name}: cycle at ${k}`);
    resolving.add(k);
    const fn = new Function("Qt", "scope", `with (scope) { return (${merged[k]}); }`);
    let v = fn(Qt, scope);
    if (types[k] === "color") v = toColor(v);
    resolving.delete(k);
    return (cache[k] = v);
  }
  const tokens = {};
  let translucent = false;
  for (const k of Object.keys(merged).sort()) {
    const v = resolve(k);
    const key = k.replace(/[A-Z]/g, (c) => "-" + c.toLowerCase());
    if (k === "translucent") translucent = !!v;
    else if (v instanceof Color) tokens[key] = v.css();
    else if (v === null) tokens[key] = "none";
    else if (v?.gradient)
      tokens[key] = `linear-gradient(180deg, ${v.gradient.map(([p, c]) => `${toColor(c).css()} ${p * 100}%`).join(", ")})`;
    else if (typeof v === "number") tokens[key] = v;
    else throw new Error(`${name}.${k}: unsupported value ${v}`);
  }
  return { translucent, tokens };
}

let commit = "unknown";
try { commit = execSync("git rev-parse --short HEAD", { cwd: pondDir }).toString().trim(); } catch {}

mkdirSync(outDir, { recursive: true });
for (const name of Object.keys(parsed)) {
  const id = name.toLowerCase();
  const { translucent, tokens } = evaluate(name);
  const theme = {
    id,
    label: name,
    source: `pond-interface@${commit} shell/themes/${name}.qml (BSD-3-Clause, Butterfly Interaction Inc.)`,
    translucent,
    tokens,
  };
  writeFileSync(join(outDir, `${id}.json`), JSON.stringify(theme, null, 2) + "\n");
  console.log(`${id}: ${Object.keys(tokens).length} tokens${translucent ? ", translucent" : ""}`);
}
