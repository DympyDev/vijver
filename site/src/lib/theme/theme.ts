// Themes as Vijver reads them: the `extends` chain over Unthemed, the "windows" and
// "auto" keywords, whether a theme is light, and the per-element tokens it leaves to
// the shell (theme.rs and derive.rs, ported; vectors.json keeps them in step).

import { type Rgba, f, firstGradientColor, formatRgba, luminance, parseColor, WHITE } from './color.ts';
import { ELEMENTS, ELEMENT_TOKENS, type ThemeColors } from './meta.ts';

export type Tokens = Record<string, unknown>;

/** A theme file (format 2). */
export interface ThemeFile {
	format?: number;
	label?: string;
	description?: string;
	style?: 'glass' | 'solid';
	extends?: string;
	wallpaper?: string;
	/** Who made it (gallery themes); Vijver itself ignores it. */
	author?: { name: string; url?: string };
	tokens?: Tokens;
}

/** The value that makes a colour token follow Windows' accent colour. */
export const WINDOWS = 'windows';
/** The value that lets `on-accent` pick black or white. */
export const AUTO = 'auto';

/**
 * Windows 11's default accent palette (appmode.rs `default_blue`), which the browser
 * stands in for "windows" with: Light 3 … Dark 3, the accent in the middle.
 */
export const DEFAULT_ACCENT = ['#99EBFF', '#4CC2FF', '#0091F8', '#0078D4', '#0067C0', '#003E92', '#001A68'];

/** The shade Windows 11 fills accent controls with: Dark 1 on light surfaces, Light 2 on dark ones. */
export function accentForSurface(light: boolean, palette: string[] = DEFAULT_ACCENT): string {
	return light ? palette[4] : palette[1];
}

/** `tokens`' complete set: Unthemed, then each theme of the `extends` chain, `id` last. */
export function loadTokens(id: string, files: Record<string, ThemeFile>, fallback = 'unthemed'): { tokens: Tokens; glass: boolean; label: string } {
	const chain: [string, ThemeFile][] = [];
	let next: string | undefined = id;
	while (next && !chain.some(([c]) => c === next) && chain.length <= 8) {
		const file: ThemeFile | undefined = files[next];
		if (!file) break;
		chain.push([next, file]);
		next = file.extends;
	}
	if (!chain.some(([c]) => c === fallback) && files[fallback]) chain.push([fallback, files[fallback]]);
	const tokens: Tokens = {};
	let glass: boolean | undefined;
	for (const [, file] of [...chain].reverse()) {
		Object.assign(tokens, file.tokens ?? {});
		if (file.style === 'glass') glass = true;
		else if (file.style === 'solid') glass = false;
	}
	return { tokens, glass: glass ?? true, label: chain[0]?.[1].label ?? id };
}

function str(t: Tokens, k: string): string | undefined {
	const v = t[k];
	if (v === undefined || v === null) return undefined;
	return typeof v === 'string' ? v : JSON.stringify(v);
}

/** The panel's colour as the shell takes it: a gradient's first stop, else the fill. */
function panelColor(t: Tokens): Rgba | null {
	const g = typeof t['panel-gradient'] === 'string' ? (t['panel-gradient'] as string) : undefined;
	if (g && g !== 'none') {
		const c = firstGradientColor(g);
		if (c) return c;
	}
	const fill = typeof t['panel-fill'] === 'string' ? (t['panel-fill'] as string) : undefined;
	return fill ? parseColor(fill) : null;
}

/** `t` with "windows" and `on-accent: "auto"` turned into colours (theme.rs `resolve_keywords`). */
export function resolveKeywords(t: Tokens, palette: string[] = DEFAULT_ACCENT): Tokens {
	const uses = (word: string) => Object.values(t).some((v) => v === word);
	if (!uses(WINDOWS) && !uses(AUTO)) return { ...t };
	const pc = panelColor(t);
	const light = pc !== null && luminance(pc) > f(0.4);
	const accent = accentForSurface(light, palette);
	const out: Tokens = {};
	for (const [k, v] of Object.entries(t)) out[k] = v === WINDOWS ? accent : v;
	if (out['on-accent'] === AUTO) {
		const a = typeof out['accent'] === 'string' ? parseColor(out['accent'] as string) : null;
		let on = '#FFFFFF';
		if (a) {
			const l = luminance(a);
			on = f(f(l + f(0.05)) / f(0.05)) >= f(f(1.05) / f(l + f(0.05))) ? '#000000' : '#FFFFFF';
		}
		out['on-accent'] = on;
	}
	return out;
}

/** What the shell makes of complete tokens: the colours the defaults need, and whether it's light. */
export function themeColors(input: Tokens, glass: boolean, palette?: string[]): ThemeColors {
	const t = resolveKeywords(input, palette);
	const c = (k: string) => {
		const s = str(t, k);
		return (s !== undefined && parseColor(s)) || WHITE;
	};
	const g = str(t, 'panel-gradient');
	const panelFill = (g && g !== 'none' && firstGradientColor(g)) || c('panel-fill');
	return {
		glass,
		light: luminance(panelFill) > f(0.4),
		accent: c('accent'),
		cardFill: c('card-fill'),
		cardOutline: c('card-outline'),
		cardText: c('card-text'),
		panelFill,
		panelText: c('panel-text'),
		controlFill: c('control-fill'),
		controlTrack: c('control-track'),
		statusGood: c('status-good'),
		statusWarning: c('status-warning'),
		statusDanger: c('status-danger'),
		statusSpecial: c('status-special'),
	};
}

/** Whether complete tokens make a light theme (its panel is light). */
export function isLight(input: Tokens, palette?: string[]): boolean {
	return themeColors(input, true, palette).light;
}

/**
 * Complete tokens: as given, plus every per-element token the theme doesn't set, at the
 * colour the shell draws it with (derive.rs `derive`).
 */
export function derive(input: Tokens, glass: boolean, palette?: string[]): Tokens {
	const theme = themeColors(input, glass, palette);
	const out: Tokens = { ...input };
	for (const group of ELEMENTS)
		for (const e of group.tokens) if (!(e.token in input)) out[e.token] = formatRgba(e.default(theme));
	return out;
}

/** One per-element token's default, ignoring any override (derive.rs `derived_value`). */
export function derivedValue(input: Tokens, token: string, glass: boolean, palette?: string[]): string | undefined {
	const e = ELEMENTS.flatMap((g) => g.tokens).find((x) => x.token === token);
	return e ? formatRgba(e.default(themeColors(input, glass, palette))) : undefined;
}

export { ELEMENT_TOKENS };
