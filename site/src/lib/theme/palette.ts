// The editor's colour help: the contrast check for text on its background, and a
// palette filled in from a few seed colours (palette.rs, ported).

import { type C, format, parse, text } from './color.ts';
import { MIN_CONTRAST, PAIRS, type Pair } from './meta.ts';
import type { Tokens } from './theme.ts';

const BLACK: C = { r: 0, g: 0, b: 0, a: 1 };
const WHITE: C = { r: 255, g: 255, b: 255, a: 1 };

const color = (t: Tokens, k: string) => parse(text(t[k]));
/** `t` of the way from `a` to `b`, opaque. */
const mix = (a: C, b: C, t: number): C => ({ r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t, a: 1 });
const alpha = (c: C, a: number): C => ({ ...c, a });
/** `fg` drawn over the opaque `bg`. */
const over = (fg: C, bg: C): C => ({ ...mix(bg, fg, fg.a), a: 1 });

/** Relative luminance (WCAG), of a 0–255 colour. */
export function luminance255(c: C): number {
	const lin = (n: number) => {
		const s = Math.min(Math.max(n / 255, 0), 1);
		return s <= 0.04045 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
	};
	return 0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b);
}

/** WCAG contrast ratio of two opaque colours (1–21). */
export function ratio(a: C, b: C): number {
	const [la, lb] = [luminance255(a), luminance255(b)];
	return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

/** A translucent fill over the brightest and the darkest thing behind it: the worse for `text`. */
function worstContrast(textColor: C, fill: C): number {
	return Math.min(
		...[WHITE, BLACK].map((behind) => {
			const bg = over(fill, behind);
			return ratio(over(textColor, bg), bg);
		}),
	);
}

/** The text-on-background contrast of `pair` in complete, resolved tokens; null when a colour doesn't parse. */
export function contrast(tokens: Tokens, pair: Pair): number | null {
	const t = color(tokens, pair.text);
	if (!t) return null;
	let fill: C | null;
	if (pair.background === 'panel-fill') {
		const gradient = text(tokens['panel-gradient']).trim();
		if (!gradient || gradient === 'none') fill = color(tokens, 'panel-fill');
		else {
			const g = text(tokens['panel-gradient']);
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
			fill = parse(rest.slice(0, end));
		}
	} else fill = color(tokens, pair.background);
	return fill ? worstContrast(t, fill) : null;
}

/** The pairs below the minimum (4.5:1), with their ratio. */
export function lowContrast(tokens: Tokens): { pair: Pair; ratio: number }[] {
	return PAIRS.map((pair) => ({ pair, ratio: contrast(tokens, pair) }))
		.filter((x): x is { pair: Pair; ratio: number } => x.ratio !== null && x.ratio < MIN_CONTRAST);
}

/**
 * Every colour token (and the overlay dim) from a background, an accent and optionally a
 * text colour, in glass or solid style (palette.rs `fill_in`).
 */
export function fillIn(background: string, accent: string, textColor: string | null, glass: boolean): Tokens {
	const bg = { ...(parse(background) ?? { r: 32, g: 32, b: 32, a: 1 }), a: 1 };
	const ac = { ...(parse(accent) ?? { r: 203, g: 166, b: 247, a: 1 }), a: 1 };
	const light = luminance255(bg) > 0.4;
	const autoText = light ? mix(bg, BLACK, 0.88) : mix(bg, WHITE, 0.94);
	const given = textColor ? parse(textColor) : null;
	const fg = given ? { ...given, a: 1 } : autoText;
	// On the accent: whichever of a deep accent shade and white reads better (the later on a tie, as Rust's max_by).
	const candidates = [mix(ac, BLACK, 0.72), WHITE];
	const onAccent = candidates.reduce((best, c) => (ratio(c, ac) >= ratio(best, ac) ? c : best));
	const card = light ? bg : mix(bg, BLACK, 0.2);
	const cardHover = light ? mix(bg, WHITE, 0.5) : mix(card, fg, 0.07);
	const fill = (c: C, a: number) => (glass ? alpha(c, a) : c);

	const out: Tokens = {};
	const put = (k: string, c: C) => (out[k] = format(c));
	put('text', fg);
	put('accent', ac);
	put('on-accent', onAccent);
	put('outline', alpha(fg, 0.1));
	put('card-fill', fill(card, light ? 0.86 : 0.82));
	put('card-hover-fill', fill(cardHover, light ? 0.92 : 0.86));
	put('card-outline', alpha(fg, light ? 0.09 : 0.1));
	put('card-text', fg);
	put('card-control', alpha(fg, 0));
	put('card-control-hover', alpha(fg, light ? 0.06 : 0.1));
	put('card-control-selected', alpha(fg, light ? 0.09 : 0.12));
	put('panel-fill', fill(bg, light ? 0.9 : 0.8));
	put('panel-outline', light ? alpha(fg, 0.12) : fill(mix(bg, fg, 0.07), 0.8));
	put('panel-text', fg);
	put('panel-row', alpha(fg, light ? 0.045 : 0.08));
	put('panel-row-hover', alpha(fg, light ? 0.08 : 0.12));
	put('panel-control', light ? mix(bg, BLACK, 0.06) : mix(bg, WHITE, 0.08));
	put('control-fill', mix(fg, bg, 0.1));
	put('control-track', alpha(fg, light ? 0.1 : 0.07));
	const status: [string, string, string][] = [
		['status-good', '#4C8A1C', '#CBE25B'],
		['status-warning', '#A87400', '#FFDC67'],
		['status-caution', '#C45E1A', '#FF9F67'],
		['status-danger', '#CC3B3B', '#FD6164'],
		['status-special', '#9C44C0', '#E99FFF'],
	];
	for (const [k, onLight, onDark] of status) out[k] = light ? onLight : onDark;
	out['panel-gradient'] = 'none';
	out['overlay-dim'] = light ? 0.6 : 0.8;
	return out;
}
