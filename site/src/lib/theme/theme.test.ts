// The TypeScript port against the Rust: vectors.json is written by
// native/src/settings/vectors.rs from the shell's own theme code. Run `npm test`.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

import { contrast, fillIn } from './palette.ts';
import { ELEMENTS, PAIRS, SEMANTIC } from './meta.ts';
import { derive, isLight, resolveKeywords, type Tokens } from './theme.ts';

const vectors = JSON.parse(readFileSync(new URL('./vectors.json', import.meta.url), 'utf8'));

interface Case {
	name: string;
	glass: boolean;
	input: Tokens;
	derived: Tokens;
	resolved: Tokens;
	light: boolean;
	contrast: Record<string, number>;
}

function check(c: Case) {
	assert.deepEqual(derive(c.input, c.glass), c.derived, `${c.name}: derived tokens`);
	assert.deepEqual(resolveKeywords(c.input), c.resolved, `${c.name}: keywords`);
	assert.equal(isLight(c.input), c.light, `${c.name}: light`);
	const resolved = resolveKeywords(c.input);
	const ratios: Record<string, number> = {};
	for (const p of PAIRS) {
		const r = contrast(resolved, p);
		if (r !== null) ratios[p.label] = Math.round(r * 1000) / 1000;
	}
	assert.deepEqual(ratios, c.contrast, `${c.name}: contrast`);
}

test('the token lists match the shell', () => {
	assert.deepEqual(
		SEMANTIC.map((g) => ({ name: g.name, tokens: g.tokens.map((m) => m.token) })),
		vectors.semantic,
	);
	assert.deepEqual(
		ELEMENTS.map((g) => ({ name: g.name, tokens: g.tokens.map((e) => e.token) })),
		vectors.elements,
	);
});

test('bundled and example themes derive as the shell does', () => {
	for (const c of vectors.themes as Case[]) check(c);
});

test('Fill in colours matches the shell', () => {
	for (const v of vectors.fills) {
		assert.deepEqual(fillIn(v.background, v.accent, v.text, v.glass), v.out, `fill ${v.background} ${v.accent} glass=${v.glass}`);
		check(v.theme as Case);
	}
});
