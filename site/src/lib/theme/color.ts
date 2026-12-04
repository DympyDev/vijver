// Colours, as Vijver's theme code handles them (a TypeScript port, checked against
// native/src/settings/vectors.rs through vectors.json).
//
// Two scales, as in the Rust:
// - `Rgba` (0–1 channels, single precision): theme.rs, where the shell draws with
//   them. `f` (Math.fround) keeps each step in f32, so values round as they do there.
// - `C` (0–255 channels, double precision): the editor's derive.rs and palette.rs.

export const f = Math.fround;

export interface Rgba {
	r: number;
	g: number;
	b: number;
	a: number;
}

export interface C {
	r: number;
	g: number;
	b: number;
	a: number;
}

export const WHITE: Rgba = { r: 1, g: 1, b: 1, a: 1 };
export const BLACK: Rgba = { r: 0, g: 0, b: 0, a: 1 };
export const CLEAR: Rgba = { r: 0, g: 0, b: 0, a: 0 };

/** `#RGB[A]`, `#RRGGBB[AA]`, `rgb()` / `rgba()` (theme.rs `parse_color`). */
export function parseColor(value: string): Rgba | null {
	const v = value.trim();
	if (v.startsWith('#')) {
		let hex = v.slice(1);
		if (hex.length === 3 || hex.length === 4) hex = [...hex].map((c) => c + c).join('');
		if (hex.length !== 6 && hex.length !== 8) return null;
		const n = (i: number) => {
			const s = hex.slice(i, i + 2);
			if (!/^[0-9a-fA-F]{2}$/.test(s)) return null;
			return f(parseInt(s, 16) / 255);
		};
		const [r, g, b] = [n(0), n(2), n(4)];
		const a = hex.length === 8 ? n(6) : 1;
		if (r === null || g === null || b === null || a === null) return null;
		return { r, g, b, a };
	}
	const m = /^rgba?\((.*)\)$/.exec(v);
	if (!m) return null;
	const parts = m[1].split(/[,/ ]/).filter((p) => p !== '');
	if (parts.length < 3) return null;
	const num = (p: string) => (/^[-+]?(\d+\.?\d*|\.\d+)([eE][-+]?\d+)?$/.test(p) ? f(parseFloat(p)) : null);
	const ch = (p: string) => {
		const x = num(p);
		return x === null ? null : f(x / 255);
	};
	let a: number | null = 1;
	if (parts[3] !== undefined) {
		const p = parts[3];
		if (p.endsWith('%')) {
			const x = num(p.slice(0, -1));
			a = x === null ? null : f(x / 100);
		} else a = num(p);
	}
	const [r, g, b] = [ch(parts[0]), ch(parts[1]), ch(parts[2])];
	if (r === null || g === null || b === null || a === null) return null;
	return { r, g, b, a: Math.min(Math.max(a, 0), 1) };
}

/** Relative luminance, in single precision (theme.rs `luminance`). */
export function luminance(c: Rgba): number {
	const lin = (s: number) => (s <= f(0.04045) ? f(s / f(12.92)) : f(Math.pow(f(f(s + f(0.055)) / f(1.055)), f(2.4))));
	return f(f(f(f(0.2126) * lin(c.r)) + f(f(0.7152) * lin(c.g))) + f(f(0.0722) * lin(c.b)));
}

/** `c` with its opacity scaled by `by` (theme.rs `fade`). */
export function fade(c: Rgba, by: number): Rgba {
	return { ...c, a: f(c.a * f(by)) };
}

/** `c` moved `t` of the way towards `to`, opaque (theme.rs `toward`). */
export function toward(c: Rgba, to: Rgba, t: number): Rgba {
	const step = (x: number, y: number) => f(x + f(f(y - x) * f(t)));
	return { r: step(c.r, to.r), g: step(c.g, to.g), b: step(c.b, to.b), a: 1 };
}

/** The first colour in a CSS gradient (theme.rs `first_gradient_color`). */
export function firstGradientColor(g: string): Rgba | null {
	const at = g.indexOf('rgb') >= 0 ? g.indexOf('rgb') : g.indexOf('#');
	if (at < 0) return null;
	const rest = g.slice(at);
	let end: number;
	if (rest.startsWith('#')) {
		const i = rest.search(/[ ,)]/);
		end = i < 0 ? rest.length : i;
	} else {
		const i = rest.indexOf(')');
		if (i < 0) return null;
		end = i + 1;
	}
	return parseColor(rest.slice(0, end));
}

/** Every colour in a CSS gradient, in order (theme.rs `gradient_colors`). */
export function gradientColors(g: string): Rgba[] {
	const out: Rgba[] = [];
	let rest = g;
	for (;;) {
		const a = rest.indexOf('rgb');
		const b = rest.indexOf('#');
		const start = a >= 0 && b >= 0 ? Math.min(a, b) : a >= 0 ? a : b;
		if (start < 0) break;
		const tail = rest.slice(start);
		let end: number;
		if (tail.startsWith('#')) {
			const i = tail.search(/[ ,)]/);
			end = i < 0 ? tail.length : i;
		} else {
			const i = tail.indexOf(')');
			end = i < 0 ? tail.length : i + 1;
		}
		const c = parseColor(tail.slice(0, end));
		if (c) out.push(c);
		rest = tail.slice(end);
	}
	return out;
}

// ---------- the editor's scale (derive.rs, palette.rs) ----------

/** A token's value as text, numbers as written (derive.rs `text`). */
export function text(v: unknown): string {
	if (typeof v === 'string') return v;
	if (v === null || v === undefined) return '';
	return JSON.stringify(v);
}

/** derive.rs `parse`: 0–255 channels, the opacity to three places. */
export function parse(v: string): C | null {
	const c = parseColor(v);
	if (!c) return null;
	return { r: c.r * 255, g: c.g * 255, b: c.b * 255, a: Math.round(c.a * 1000) / 1000 };
}

/** `#RRGGBB` when opaque, else `rgba(r, g, b, a)` (derive.rs `format`). */
export function format(c: C): string {
	const a = Math.round(c.a * 1000) / 1000;
	const ch = (n: number) => Math.round(Math.min(Math.max(n, 0), 255));
	const hex = (n: number) => ch(n).toString(16).toUpperCase().padStart(2, '0');
	if (a >= 1) return `#${hex(c.r)}${hex(c.g)}${hex(c.b)}`;
	return `rgba(${ch(c.r)}, ${ch(c.g)}, ${ch(c.b)}, ${a})`;
}

/** An `Rgba` as the editor writes it (derive.rs `to_value`). */
export function formatRgba(c: Rgba): string {
	return format({ r: c.r * 255, g: c.g * 255, b: c.b * 255, a: c.a });
}
