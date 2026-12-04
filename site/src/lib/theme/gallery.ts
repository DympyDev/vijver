// The gallery: every theme the site knows (built in, the examples, gallery/themes) with
// who made it, its licence, and what the gallery card needs (its complete tokens for the
// preview, light or dark, glass or solid, its links).

import { derive, isLight, loadTokens, resolveKeywords, type Tokens } from './theme.ts';
import { type Draft, fromFile, installLink, type Kind, LISTED, shareHash, THEMES } from './library.ts';

export interface Credit {
	author: string;
	url?: string;
	license: 'CC0-1.0' | 'BSD-3-Clause';
	/** A line about where it comes from, when it's someone else's work. */
	note?: string;
}

const POND_URL = 'https://github.com/bflycomputer/pond-interface';
const pond = (note: string): Credit => ({ author: 'Butterfly Interaction', url: POND_URL, license: 'BSD-3-Clause', note });
const VIJVER: Credit = { author: 'Vijver', url: 'https://vijver-shell.app', license: 'CC0-1.0' };

/** The bundled and example themes' credits: Pond's themes stay Butterfly's (BSD-3-Clause). */
const CREDITS: Record<string, Credit> = {
	unthemed: pond("Pond's Unthemed theme"),
	light: VIJVER,
	dark: VIJVER,
	sepia: { ...VIJVER, author: 'Vijver', license: 'BSD-3-Clause', note: "After Butterfly Pond's Hazel" },
	grayscale: VIJVER,
	daylight: pond("Pond's Daylight theme"),
	hazel: pond("Pond's Hazel theme, its sidebar tint and accent by Vijver"),
	wisteria: pond("Pond's Wisteria theme, its sidebar tint and accent by Vijver"),
	north: pond("Pond's North theme, its sidebar tint and accent by Vijver"),
	linen: VIJVER,
};

export function creditOf(id: string): Credit {
	if (CREDITS[id]) return CREDITS[id];
	const a = THEMES[id]?.author;
	return { author: a?.name ?? 'Unknown', url: a?.url, license: 'CC0-1.0' };
}

export interface Entry {
	id: string;
	label: string;
	description: string;
	kind: Kind;
	credit: Credit;
	glass: boolean;
	light: boolean;
	/** Complete, resolved tokens: what the preview draws. */
	tokens: Tokens;
	/** Its suggested wallpaper (own, else from what it extends), as written. */
	wallpaper: string;
	/** Open in Vijver (not for built-in themes, which Vijver has). */
	install?: string;
	/** The editor with this theme open (a built-in theme: a new theme based on it). */
	edit: string;
	json: string;
}

function wallpaperOf(id: string): string {
	for (let i = 0, at: string | undefined = id; at && i < 8; i++, at = THEMES[at]?.extends) if (THEMES[at]?.wallpaper) return THEMES[at].wallpaper!;
	return '';
}

export function entries(): Entry[] {
	return LISTED.map((t) => {
		const { tokens, glass } = loadTokens(t.id, THEMES);
		const draft: Draft =
			t.kind === 'built-in'
				? { label: `My ${t.label}`, description: '', glass, extends: t.id, wallpaper: '', tokens: {} }
				: fromFile(THEMES[t.id])!;
		return {
			id: t.id,
			label: t.label,
			description: t.description,
			kind: t.kind,
			credit: creditOf(t.id),
			glass,
			light: isLight(tokens),
			tokens: { ...derive(tokens, glass), ...resolveKeywords(tokens) },
			wallpaper: wallpaperOf(t.id),
			install: t.kind === 'built-in' ? undefined : installLink(draft),
			edit: '/themes/editor/' + shareHash(draft),
			json: `/themes/${t.id}.json`,
		};
	});
}
