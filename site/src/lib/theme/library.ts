// What the online theme editor and the gallery work with: Vijver's bundled themes, the
// example themes and the gallery's (read from the repo at build time), its icons in
// every weight, and a theme's file, share link and "Open in Vijver" link.

import type { ThemeFile, Tokens } from './theme.ts';

const bundledFiles = import.meta.glob('../../../../native/themes/*.json', { eager: true, import: 'default' }) as Record<string, ThemeFile>;
const exampleFiles = import.meta.glob('../../../../examples/themes/*.json', { eager: true, import: 'default' }) as Record<string, ThemeFile>;
const galleryFiles = import.meta.glob('../../../../gallery/themes/*.json', { eager: true, import: 'default' }) as Record<string, ThemeFile>;
const iconFiles = import.meta.glob('../../../../native/assets/icons/*/*.svg', { eager: true, query: '?raw', import: 'default' }) as Record<string, string>;

const idOf = (path: string) => path.split('/').pop()!.replace(/\.(json|svg)$/, '');

/** Bundled themes in Vijver's order, then the examples. */
const ORDER = ['unthemed', 'light', 'dark', 'sepia', 'grayscale'];

/** Where a theme comes from: built into Vijver, one of the repo's examples, or the gallery. */
export type Kind = 'built-in' | 'example' | 'gallery';

export interface Listed {
	id: string;
	label: string;
	description: string;
	bundled: boolean;
	kind: Kind;
}

export const THEMES: Record<string, ThemeFile> = {};
export const KIND: Record<string, Kind> = {};
for (const [path, file] of Object.entries(bundledFiles)) (THEMES[idOf(path)] = file), (KIND[idOf(path)] = 'built-in');
for (const [path, file] of Object.entries(exampleFiles)) if (!THEMES[idOf(path)]) (THEMES[idOf(path)] = file), (KIND[idOf(path)] = 'example');
// A gallery theme can't take an id that's built in or an example (its check refuses it).
for (const [path, file] of Object.entries(galleryFiles)) if (!THEMES[idOf(path)]) (THEMES[idOf(path)] = file), (KIND[idOf(path)] = 'gallery');

const byLabel = (ids: string[]) => ids.sort((a, b) => (THEMES[a].label ?? a).localeCompare(THEMES[b].label ?? b));
export const LISTED: Listed[] = [
	...ORDER.filter((id) => THEMES[id]),
	...byLabel(Object.keys(THEMES).filter((id) => KIND[id] === 'example')),
	...byLabel(Object.keys(THEMES).filter((id) => KIND[id] === 'gallery')),
].map((id) => ({ id, label: THEMES[id].label ?? id, description: THEMES[id].description ?? '', bundled: ORDER.includes(id), kind: KIND[id] }));

/** The examples extend other examples (Hazel extends Daylight), so installing one means its base too. */
export function isBundled(id: string): boolean {
	return ORDER.includes(id);
}

export const WEIGHTS = ['thin', 'light', 'regular', 'bold', 'fill', 'duotone'] as const;
export type Weight = (typeof WEIGHTS)[number];

/** An icon's SVG in `weight` (or its one fixed weight), drawn in the current text colour. */
export function icon(name: string, weight: string): string {
	const find = (dir: string) => Object.entries(iconFiles).find(([p]) => p.endsWith(`/${dir}/${name}.svg`))?.[1];
	const svg = find(weight) ?? find('fixed') ?? find('regular') ?? '';
	return svg.replaceAll('fill="white"', 'fill="currentColor"').replaceAll('"white"', '"currentColor"');
}

/** What the editor edits: a theme file's fields, with only the theme's own tokens. */
export interface Draft {
	label: string;
	description: string;
	glass: boolean;
	extends: string | null;
	wallpaper: string;
	/** Who made it, for the gallery (optional). */
	author?: string;
	tokens: Tokens;
}

/** The draft as a theme file, as Vijver writes it (theme.rs `to_json`). */
export function toFile(d: Draft): ThemeFile {
	const file: ThemeFile = { format: 2, label: d.label.trim() || 'My theme' };
	if (d.description.trim()) file.description = d.description.trim();
	file.style = d.glass ? 'glass' : 'solid';
	if (d.extends) file.extends = d.extends;
	if (d.wallpaper.trim()) file.wallpaper = d.wallpaper.trim();
	if (d.author?.trim()) file.author = { name: d.author.trim() };
	file.tokens = { ...d.tokens };
	return file;
}

export function toJson(d: Draft): string {
	return JSON.stringify(toFile(d), null, 2);
}

/** A theme file as a draft; null if it isn't one. */
export function fromFile(v: unknown): Draft | null {
	if (!v || typeof v !== 'object') return null;
	const f = v as ThemeFile;
	if (!f.tokens || typeof f.tokens !== 'object') return null;
	return {
		label: typeof f.label === 'string' ? f.label : 'Pasted theme',
		description: typeof f.description === 'string' ? f.description : '',
		glass: f.style !== 'solid',
		extends: typeof f.extends === 'string' ? f.extends : null,
		wallpaper: typeof f.wallpaper === 'string' ? f.wallpaper : '',
		author: typeof f.author?.name === 'string' ? f.author.name : '',
		tokens: { ...f.tokens },
	};
}

/** UTF-8 text as base64url (URL- and command-line-safe, no padding). */
export function encode(text: string): string {
	const bytes = new TextEncoder().encode(text);
	let bin = '';
	for (const b of bytes) bin += String.fromCharCode(b);
	return btoa(bin).replaceAll('+', '-').replaceAll('/', '_').replace(/=+$/, '');
}

export function decode(b64: string): string {
	const bin = atob(b64.replaceAll('-', '+').replaceAll('_', '/'));
	return new TextDecoder().decode(Uint8Array.from(bin, (c) => c.charCodeAt(0)));
}

/** A share link: this page with the theme in its hash. */
export function shareHash(d: Draft): string {
	return '#theme=' + encode(JSON.stringify(toFile(d)));
}

export function fromHash(hash: string): Draft | null {
	const m = /theme=([A-Za-z0-9_-]+)/.exec(hash);
	if (!m) return null;
	try {
		return fromFile(JSON.parse(decode(m[1])));
	} catch {
		return null;
	}
}

/**
 * The "Open in Vijver" link: Vijver (0.5 and later) registers `vijver:` and asks before
 * it installs the theme. An example theme's base goes with it, so it loads the same.
 */
export function installLink(d: Draft): string {
	const file = toFile(d);
	const bases: Record<string, ThemeFile> = {};
	let base = d.extends;
	while (base && !isBundled(base) && THEMES[base] && !bases[base]) {
		bases[base] = THEMES[base];
		base = THEMES[base].extends ?? null;
	}
	const payload = Object.keys(bases).length ? { theme: file, bases } : { theme: file };
	return 'vijver://theme?data=' + encode(JSON.stringify(payload));
}

/** A file name for the theme: its label, lowercase, dashed. */
export function idFor(label: string): string {
	return (
		label
			.toLowerCase()
			.normalize('NFKD')
			.replace(/[^\w\s-]/g, '')
			.trim()
			.replace(/[\s_]+/g, '-')
			.replace(/-+/g, '-')
			.slice(0, 40) || 'my-theme'
	);
}
