// /themes/<id>.json: Vijver's bundled themes, the example themes and the gallery's as
// plain theme files, at stable addresses (for tools, AI assistants and the editor's links).
import type { APIRoute, GetStaticPaths } from 'astro';
import { THEMES } from '../../lib/theme/library.ts';

export const getStaticPaths: GetStaticPaths = () => Object.keys(THEMES).map((id) => ({ params: { id } }));

export const GET: APIRoute = ({ params }) => {
	const file = THEMES[params.id!];
	return new Response(JSON.stringify(file, null, 2) + '\n', { headers: { 'Content-Type': 'application/json' } });
};
