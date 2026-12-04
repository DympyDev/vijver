// Checks the gallery's themes (gallery/themes/*.json) the way the gallery README asks:
// errors for what would break the gallery or Vijver's install (bad JSON, a missing
// label or author, an id that's taken, an unknown base, a wallpaper on someone's PC),
// warnings for what's only a shame (text that's hard to read, tokens Vijver doesn't
// know). Exits 1 on errors only.
//
//   node scripts/check-gallery.ts [dir]      (from site/; dir defaults to ../gallery/themes)
//
// On GitHub Actions, findings become annotations on the files and a step summary.

import { appendFileSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { basename, dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { ELEMENT_TOKENS, MIN_CONTRAST, SEMANTIC_TOKENS } from '../src/lib/theme/meta.ts';
import { lowContrast } from '../src/lib/theme/palette.ts';
import { loadTokens, resolveKeywords, type ThemeFile } from '../src/lib/theme/theme.ts';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const dir = resolve(process.argv[2] ?? join(ROOT, 'gallery/themes'));

// The limits Vijver's install keeps to (theme_install.rs `check_theme`, wallpaper.rs `is_url`).
const MAX_BYTES = 64 * 1024;
const MAX_TOKENS = 400;
const MAX_LABEL = 60;
const MAX_DESCRIPTION = 200;
const MAX_VALUE = 400;
const MAX_WALLPAPER = 2000;
const ID = /^[a-z0-9][a-z0-9-]{0,39}$/;
const TOKEN = /^[a-z0-9-]{1,60}$/;
const FIELDS = new Set(['format', 'label', 'description', 'style', 'extends', 'wallpaper', 'author', 'tokens']);

const readThemes = (d: string): Record<string, ThemeFile> =>
	Object.fromEntries(
		readdirSync(d)
			.filter((f) => f.endsWith('.json'))
			.map((f) => [basename(f, '.json'), JSON.parse(readFileSync(join(d, f), 'utf8'))]),
	);
const bundled = readThemes(join(ROOT, 'native/themes'));
const examples = readThemes(join(ROOT, 'examples/themes'));
const taken = new Set([...Object.keys(bundled), ...Object.keys(examples)]);

interface Finding {
	file: string;
	level: 'error' | 'warning';
	message: string;
}
const findings: Finding[] = [];

const isUrl = (w: string) => w.length <= MAX_WALLPAPER && /^https:\/\/[^\s/][^\s]*$/.test(w);
const isGradient = (w: string) => w.length <= MAX_WALLPAPER && w.startsWith('linear-gradient(');

// First pass: read every file; the second checks bases and contrast against all of them.
const files = readdirSync(dir).filter((f) => !f.startsWith('.'));
const gallery: Record<string, ThemeFile> = {};
const paths: Record<string, string> = {};

for (const name of files) {
	const path = join(dir, name);
	// As GitHub annotates it (from the repo's root); a folder elsewhere as given.
	const rel = relative(ROOT, path).replaceAll('\\', '/');
	const file = rel.startsWith('..') ? path : rel;
	const error = (message: string) => findings.push({ file, level: 'error', message });
	const warn = (message: string) => findings.push({ file, level: 'warning', message });

	if (!name.endsWith('.json')) {
		error('Only theme files (.json) go in gallery/themes');
		continue;
	}
	const id = basename(name, '.json');
	if (!ID.test(id)) error(`"${id}" isn't a usable id: lowercase letters, digits and dashes, at most 40, as the file name`);
	if (taken.has(id)) error(`"${id}" is taken by a theme ${bundled[id] ? 'built into Vijver' : 'in examples/themes'}: rename the file`);
	if (statSync(path).size > MAX_BYTES) {
		error(`The file is over ${MAX_BYTES / 1024} KB`);
		continue;
	}

	let v: unknown;
	try {
		v = JSON.parse(readFileSync(path, 'utf8'));
	} catch (e) {
		error(`Not valid JSON: ${(e as Error).message}`);
		continue;
	}
	if (!v || typeof v !== 'object' || Array.isArray(v)) {
		error('Not a theme file: it should be a JSON object');
		continue;
	}
	const t = v as Record<string, unknown>;

	if (t.format !== 2) error('"format" should be 2');
	if (typeof t.label !== 'string' || !t.label.trim()) error('It needs a "label", the name the gallery and Vijver show');
	else if (t.label.length > MAX_LABEL) error(`"label" is over ${MAX_LABEL} characters (Vijver cuts it)`);
	if (t.description !== undefined && typeof t.description !== 'string') error('"description" should be text');
	else if (typeof t.description === 'string' && t.description.length > MAX_DESCRIPTION)
		error(`"description" is over ${MAX_DESCRIPTION} characters (Vijver cuts it)`);
	if (t.style !== undefined && t.style !== 'glass' && t.style !== 'solid') error('"style" should be "glass" or "solid"');
	if (t.extends !== undefined && typeof t.extends !== 'string') error('"extends" should be a theme id');

	const author = t.author as Record<string, unknown> | undefined;
	if (!author || typeof author !== 'object' || typeof author.name !== 'string' || !author.name.trim())
		error('It needs "author": { "name": … }, who the gallery credits');
	else if (author.url !== undefined && (typeof author.url !== 'string' || !isUrl(author.url))) error('"author.url" should be an https link');

	if (t.wallpaper !== undefined) {
		if (typeof t.wallpaper !== 'string' || !(isGradient(t.wallpaper) || isUrl(t.wallpaper)))
			error('"wallpaper" should be a linear-gradient(…) or an https link to an image, not a file on your PC');
	}

	const tokens = t.tokens as Record<string, unknown> | undefined;
	if (!tokens || typeof tokens !== 'object' || Array.isArray(tokens)) error('It needs "tokens", an object of token names and values');
	else {
		const keys = Object.keys(tokens);
		if (keys.length > MAX_TOKENS) error(`Over ${MAX_TOKENS} tokens`);
		const bad = keys.filter((k) => !TOKEN.test(k));
		if (bad.length) error(`Token names are lowercase letters, digits and dashes: ${bad.join(', ')}`);
		const values = keys.filter((k) => !(typeof tokens[k] === 'number' || (typeof tokens[k] === 'string' && (tokens[k] as string).length <= MAX_VALUE)));
		if (values.length) error(`Token values are text (at most ${MAX_VALUE} characters) or numbers: ${values.join(', ')}`);
		const unknown = keys.filter((k) => TOKEN.test(k) && !SEMANTIC_TOKENS.has(k) && !ELEMENT_TOKENS.has(k));
		if (unknown.length) warn(`Vijver doesn't know these tokens, so they do nothing: ${unknown.join(', ')}`);
	}

	const extra = Object.keys(t).filter((k) => !FIELDS.has(k));
	if (extra.length) warn(`Vijver ignores these fields: ${extra.join(', ')}`);

	gallery[id] = t as ThemeFile;
	paths[id] = file;
}

// Second pass: bases, then contrast over the complete tokens (as the editor checks them).
const all: Record<string, ThemeFile> = { ...gallery, ...examples, ...bundled };
const labels = new Map<string, string>();
for (const [id, t] of Object.entries({ ...bundled, ...examples })) if (t.label) labels.set(t.label.toLowerCase(), id);

for (const [id, t] of Object.entries(gallery)) {
	const file = paths[id];
	const error = (message: string) => findings.push({ file, level: 'error', message });
	const warn = (message: string) => findings.push({ file, level: 'warning', message });

	const seen = [id];
	for (let at = t.extends; typeof at === 'string'; at = all[at]?.extends) {
		if (!all[at]) {
			error(`It extends "${at}", which isn't a theme Vijver has, an example or in the gallery`);
			break;
		}
		if (seen.includes(at)) {
			error(`Its "extends" goes round in a circle: ${[...seen, at].join(' → ')}`);
			break;
		}
		seen.push(at);
	}

	if (typeof t.label === 'string') {
		const other = labels.get(t.label.trim().toLowerCase());
		if (other) warn(`"${t.label}" is also the name of ${other === id ? 'another theme' : `"${other}"`}: people will mix them up`);
		else labels.set(t.label.trim().toLowerCase(), id);
	}

	if (t.tokens && typeof t.tokens === 'object') {
		const { tokens } = loadTokens(id, all);
		for (const { pair, ratio } of lowContrast(resolveKeywords(tokens)))
			warn(`${pair.label} is hard to read: ${ratio.toFixed(2)}:1, under ${MIN_CONTRAST}:1 (${pair.text} on ${pair.background})`);
	}
}

// Report.
const errors = findings.filter((f) => f.level === 'error');
const warnings = findings.filter((f) => f.level === 'warning');
const actions = !!process.env.GITHUB_ACTIONS;
const escape = (s: string) => s.replaceAll('%', '%25').replaceAll('\r', '%0D').replaceAll('\n', '%0A');
for (const f of findings) {
	if (actions) console.log(`::${f.level} file=${f.file},title=Gallery theme::${escape(f.message)}`);
	else console.log(`${f.level === 'error' ? 'error  ' : 'warning'}  ${f.file}: ${f.message}`);
}
const checked = Object.keys(gallery).length;
const verdict = errors.length
	? `${errors.length} ${errors.length === 1 ? 'error' : 'errors'} to fix`
	: warnings.length
		? 'Fine to merge, with warnings worth a look'
		: 'All good';
console.log(`\n${files.length} ${files.length === 1 ? 'file' : 'files'} checked. ${verdict}.`);

if (process.env.GITHUB_STEP_SUMMARY) {
	const rows = findings.map((f) => `| ${f.level === 'error' ? '❌ Error' : '⚠️ Warning'} | \`${f.file}\` | ${f.message.replaceAll('|', '\\|')} |`);
	const summary = [
		'## Gallery check',
		'',
		`${checked} ${checked === 1 ? 'theme' : 'themes'} read. **${verdict}.**`,
		'',
		...(rows.length ? ['| | File | Finding |', '|---|---|---|', ...rows, ''] : []),
		errors.length ? 'Errors block the merge; warnings are for the author and reviewer to weigh (see gallery/README.md).' : '',
		'',
	];
	appendFileSync(process.env.GITHUB_STEP_SUMMARY, summary.join('\n'));
}

process.exit(errors.length ? 1 : 0);
