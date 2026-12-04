// /schema/theme.json: a JSON Schema for Vijver's theme files, built from the same
// token list the editor and the shell use (lib/theme/meta.ts, checked against the Rust).
import type { APIRoute } from 'astro';
import { ELEMENTS, SEMANTIC, type Kind } from '../../lib/theme/meta.ts';

const COLOR = 'A CSS colour: #RGB, #RGBA, #RRGGBB, #RRGGBBAA, rgb(r, g, b) or rgba(r, g, b, a).';

function schemaOf(kind: Kind, label: string, note: string): Record<string, unknown> {
	const description = `${label}. ${note}`;
	switch (kind.type) {
		case 'color':
			return { type: 'string', description: `${description} ${COLOR} Or "windows" for the Windows accent colour.` };
		case 'gradient':
			return { type: 'string', description: `${description} "none", or a CSS linear-gradient(<angle>deg, <colour> <position>%, …).` };
		case 'number':
			return { type: 'number', minimum: kind.min, maximum: kind.max, description };
		case 'choice':
			return { enum: kind.options.map(([v]) => v), description: `${description} ${kind.options.map(([v, l]) => `"${v}": ${l}`).join('; ')}.` };
		case 'font':
			return { type: 'string', description: `${description} A font family, or a comma-separated list with fallbacks.` };
	}
}

export const GET: APIRoute = ({ site }) => {
	const properties: Record<string, unknown> = {};
	for (const g of SEMANTIC) for (const m of g.tokens) properties[m.token] = schemaOf(m.kind, `${g.name}: ${m.label}`, g.note);
	// "auto" picks black or white text on the accent.
	(properties['on-accent'] as { description: string }).description += ' Or "auto" for black or white, whichever reads better.';
	for (const g of ELEMENTS)
		for (const e of g.tokens)
			properties[e.token] = {
				type: 'string',
				description: `Per-element (${g.name}): ${e.label}. Leave it out to follow the semantic tokens. ${COLOR} Or "windows".`,
			};

	const schema = {
		$schema: 'https://json-schema.org/draft/2020-12/schema',
		$id: new URL('/schema/theme.json', site).href,
		title: 'Vijver theme',
		description:
			'A theme for Vijver, a desktop shell for Windows 11: a JSON file of design tokens in %APPDATA%\\vijver\\themes\\<id>.json, the file name being its id. A theme sets only what it changes; the rest comes from the theme it extends and from Unthemed. Docs: https://vijver-shell.app/reference/theme-tokens/',
		type: 'object',
		required: ['tokens'],
		properties: {
			format: { const: 2, description: 'The file format: 2.' },
			label: { type: 'string', description: 'The name shown in the theme picker. Defaults to the id.' },
			description: { type: 'string', description: "One line, shown as the theme tile's tooltip." },
			style: { enum: ['glass', 'solid'], description: '"glass": translucent cards over a blur of what is behind them; "solid": opaque cards. Inherited when left out.' },
			extends: { type: 'string', description: 'The id of a theme to start from: a bundled one (unthemed, light, dark, sepia, grayscale) or another file in the themes folder.' },
			wallpaper: {
				type: 'string',
				description: 'A suggested wallpaper: an https:// link to a JPEG, PNG or BMP image (downloaded when the user sets it), a CSS linear-gradient(<angle>deg, <colour> <position>%, …) that Vijver renders, or an image file on the PC (absolute, or next to the theme file; not for themes shared as links).',
			},
			author: {
				type: 'object',
				description: 'Who made it, for themes in the gallery (https://vijver-shell.app/themes/), which credits it. Vijver itself ignores it.',
				required: ['name'],
				properties: {
					name: { type: 'string', description: 'The name the gallery shows.' },
					url: { type: 'string', pattern: '^https://', description: 'A page of theirs the name links to (https).' },
				},
			},
			tokens: { type: 'object', description: 'Only the tokens this theme changes.', properties, additionalProperties: true },
		},
		additionalProperties: true,
	};
	return new Response(JSON.stringify(schema, null, 2) + '\n', { headers: { 'Content-Type': 'application/schema+json' } });
};
