// /themes/index.json: the themes at /themes/<id>.json, with what each is.
import type { APIRoute } from 'astro';
import { creditOf } from '../../lib/theme/gallery.ts';
import { LISTED } from '../../lib/theme/library.ts';

export const GET: APIRoute = ({ site }) => {
	const themes = LISTED.map((t) => {
		const credit = creditOf(t.id);
		return {
			id: t.id,
			label: t.label,
			description: t.description,
			bundled: t.bundled,
			/** "built-in", "example" or "gallery". */
			kind: t.kind,
			author: credit.author,
			license: credit.license,
			url: new URL(`/themes/${t.id}.json`, site).href,
		};
	});
	return new Response(JSON.stringify({ schema: new URL('/schema/theme.json', site).href, themes }, null, 2) + '\n', {
		headers: { 'Content-Type': 'application/json' },
	});
};
