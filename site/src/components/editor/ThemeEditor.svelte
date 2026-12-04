<script lang="ts">
	// The online theme editor: Vijver's own editor (Settings → Appearance) in the
	// browser. A draft is a theme file's fields with only the tokens it sets; the rest
	// come from the theme it extends, and the per-element ones from how the shell draws
	// them (lib/theme, a port of the shell's code). The draft lives in the URL's hash,
	// so the address is a share link, and in localStorage between visits.
	import { onMount } from 'svelte';
	import Preview from './Preview.svelte';
	import { format, parse, text } from '../../lib/theme/color.ts';
	import { ELEMENTS, MIN_CONTRAST, SEMANTIC, type Kind } from '../../lib/theme/meta.ts';
	import { fillIn, lowContrast } from '../../lib/theme/palette.ts';
	import { derive, isLight, loadTokens, resolveKeywords, type Tokens } from '../../lib/theme/theme.ts';
	import { type Draft, fromFile, fromHash, icon, idFor, installLink, LISTED, shareHash, THEMES, toJson } from '../../lib/theme/library.ts';

	const blank = (base = 'unthemed'): Draft => ({
		label: 'My theme',
		description: '',
		glass: THEMES[base]?.style !== 'solid',
		extends: base,
		wallpaper: '',
		tokens: {},
	});

	let draft: Draft = $state(blank());
	let filter = $state('');
	let open: string | null = $state('Base');
	let behind: 'wallpaper' | 'light' | 'dark' = $state('wallpaper');
	let flash = $state('');
	let importing = $state(false);
	let pasted = $state('');
	let seeds = $state({ background: '#202020', accent: '#CBA6F7', text: '', auto: true });

	// ---------- what the draft makes ----------

	/** The tokens the draft inherits: its `extends` chain over Unthemed. */
	let inherited = $derived(loadTokens(draft.extends ?? 'unthemed', THEMES).tokens);
	let merged: Tokens = $derived({ ...inherited, ...draft.tokens });
	let light = $derived(isLight(merged));
	let complete = $derived({ ...derive(merged, draft.glass), ...resolveKeywords(merged) });
	let low = $derived(lowContrast(resolveKeywords(merged)));
	/** The wallpaper it suggests: its own, else the one of the theme it extends. */
	let wallpaper = $derived(draft.wallpaper || chainWallpaper(draft.extends));
	let own = $derived(Object.keys(draft.tokens).length);

	function chainWallpaper(id: string | null): string {
		for (let i = 0, at = id; at && i < 8; i++, at = THEMES[at]?.extends ?? null) if (THEMES[at]?.wallpaper) return THEMES[at].wallpaper!;
		return '';
	}

	// ---------- undo ----------

	let past: string[] = $state([]);
	let future: string[] = $state([]);
	let lastPush = 0;
	/** Remember the draft before a change; a run of changes within half a second is one step. */
	function remember() {
		const now = Date.now();
		if (now - lastPush > 500) {
			past.push(JSON.stringify(draft));
			if (past.length > 200) past.shift();
			future = [];
		}
		lastPush = now;
	}
	function undo() {
		const prev = past.pop();
		if (!prev) return;
		future.push(JSON.stringify(draft));
		draft = JSON.parse(prev);
		lastPush = 0;
	}
	function redo() {
		const next = future.pop();
		if (!next) return;
		past.push(JSON.stringify(draft));
		draft = JSON.parse(next);
		lastPush = 0;
	}

	// ---------- editing ----------

	function set(token: string, value: unknown) {
		remember();
		draft.tokens[token] = value;
	}
	function reset(token: string) {
		remember();
		delete draft.tokens[token];
	}
	function setBase(id: string) {
		remember();
		draft.extends = id;
		draft.glass = loadTokens(id, THEMES).glass;
	}
	function fill() {
		remember();
		Object.assign(draft.tokens, fillIn(seeds.background, seeds.accent, seeds.auto ? null : seeds.text || null, draft.glass));
		say('Filled in every colour from your seeds');
	}
	function startOver() {
		remember();
		draft = blank(draft.extends ?? 'unthemed');
	}

	/** The value a row shows: the theme's own, else what it inherits (or the shell draws), as written ("windows" stays a word). */
	const shown = (token: string) => (token in draft.tokens ? draft.tokens[token] : token in merged ? merged[token] : complete[token]);

	/** `#rrggbb` and opacity of a colour value, for the picker. */
	function pickable(value: unknown): { hex: string; alpha: number } | null {
		const c = parse(text(value));
		if (!c) return null;
		const h = (n: number) => Math.round(n).toString(16).padStart(2, '0');
		return { hex: `#${h(c.r)}${h(c.g)}${h(c.b)}`, alpha: c.a };
	}
	function pick(token: string, hex: string, alpha: number) {
		const c = parse(hex);
		if (c) set(token, format({ ...c, a: alpha }));
	}

	/** A section's summary, as Vijver's editor writes it: its size, or how many this theme sets. */
	const setOf = (tokens: string[], verb = 'set') => {
		const n = tokens.filter((t) => t in draft.tokens).length;
		return n ? `${n} ${verb}` : String(tokens.length);
	};

	const matches = (token: string, label: string, group: string) => {
		const q = filter.trim().toLowerCase();
		return !q || token.includes(q) || label.toLowerCase().includes(q) || group.toLowerCase().includes(q);
	};
	const FONTS = ['Onest', 'Instrument Serif', 'Advent Pro', 'Segoe UI Variable Text', 'Segoe UI Variable Display', 'Segoe UI', 'Bahnschrift', 'Cascadia Code', 'Consolas', 'Georgia', 'Arial', 'Verdana'];

	// ---------- in and out ----------

	function say(message: string) {
		flash = message;
		setTimeout(() => flash === message && (flash = ''), 2500);
	}
	async function copy() {
		await navigator.clipboard.writeText(toJson(draft));
		say('Copied the theme as JSON');
	}
	function download() {
		const url = URL.createObjectURL(new Blob([toJson(draft) + '\n'], { type: 'application/json' }));
		const a = Object.assign(document.createElement('a'), { href: url, download: `${idFor(draft.label)}.json` });
		a.click();
		URL.revokeObjectURL(url);
		say(`Saved ${idFor(draft.label)}.json: put it in %APPDATA%\\vijver\\themes`);
	}
	/**
	 * Share it in the gallery: GitHub's page for a new file in gallery/themes, with this
	 * theme filled in; committing it opens a pull request (from a fork, made for you).
	 */
	function submit() {
		if (!draft.author?.trim()) return say('Add your name as Author first: the gallery credits it');
		const w = draft.wallpaper.trim();
		if (w && !w.startsWith('linear-gradient(') && !/^https:\/\/[^\s/][^\s]*$/.test(w))
			return say('The gallery takes a gradient or an https link as wallpaper, not a file on your PC');
		const id = idFor(draft.label);
		if (THEMES[id]) return say(`The gallery already has a theme called "${THEMES[id].label ?? id}": give yours another name`);
		const file = `${id}.json`;
		const url = `https://github.com/DympyDev/vijver/new/main/gallery/themes?filename=${encodeURIComponent(file)}&value=${encodeURIComponent(toJson(draft) + '\n')}`;
		window.open(url, '_blank', 'noopener');
		say(`Opened GitHub with ${file}: commit it there to open a pull request`);
	}

	async function share() {
		await navigator.clipboard.writeText(location.origin + location.pathname + shareHash(draft));
		say('Copied a link to this theme');
	}
	function load() {
		try {
			const d = fromFile(JSON.parse(pasted));
			if (!d) throw new Error();
			remember();
			draft = d;
			importing = false;
			pasted = '';
			say(`Opened ${d.label}`);
		} catch {
			say("That isn't a theme file (it needs a \"tokens\" object)");
		}
	}
	async function openFile(e: Event) {
		const file = (e.target as HTMLInputElement).files?.[0];
		if (!file) return;
		pasted = await file.text();
		load();
	}

	onMount(() => {
		const fromLink = fromHash(location.hash);
		const saved = localStorage.getItem('vijver-theme-draft');
		if (fromLink) draft = fromLink;
		else if (saved) {
			try {
				draft = JSON.parse(saved);
			} catch {}
		}
		const keys = (e: KeyboardEvent) => {
			const field = (e.target as HTMLElement).closest('input, textarea, select');
			if (field || !(e.ctrlKey || e.metaKey)) return;
			if (e.key === 'z' && !e.shiftKey) (undo(), e.preventDefault());
			else if (e.key === 'y' || (e.key === 'z' && e.shiftKey) || e.key === 'Z') (redo(), e.preventDefault());
		};
		addEventListener('keydown', keys);
		return () => removeEventListener('keydown', keys);
	});

	// The hash and localStorage follow the draft.
	$effect(() => {
		const json = JSON.stringify(draft);
		localStorage.setItem('vijver-theme-draft', json);
		history.replaceState(null, '', location.pathname + shareHash(draft));
	});
</script>

{#snippet row(token: string, label: string, kind: Kind, group: string, derived: boolean)}
	{@const value = shown(token)}
	{@const set_ = token in draft.tokens}
	{#if matches(token, label, group)}
		<div class="row">
			<label for="t-{token}">
				<span class="dot" class:set={set_} title={set_ ? 'This theme sets it' : derived ? 'Follows the sections above' : 'Inherited'}></span>
				{label}
				<code>{token}</code>
			</label>
			<div class="control">
				{#if kind.type === 'color'}
					<!-- The swatch shows the colour it makes (a keyword resolved). -->
					{@const p = pickable(complete[token])}
					<input
						type="color"
						aria-label="{label} colour"
						value={p?.hex ?? '#000000'}
						oninput={(e) => pick(token, e.currentTarget.value, p?.alpha ?? 1)}
					/>
					<input
						type="range"
						aria-label="{label} opacity"
						min="0"
						max="1"
						step="0.01"
						value={p?.alpha ?? 1}
						oninput={(e) => pick(token, p?.hex ?? '#000000', Number(e.currentTarget.value))}
					/>
					<input id="t-{token}" class="text" value={text(value)} onchange={(e) => set(token, e.currentTarget.value.trim())} />
				{:else if kind.type === 'number'}
					<input
						type="range"
						aria-label={label}
						min={kind.min}
						max={kind.max}
						step={kind.step}
						value={Number(value) || 0}
						oninput={(e) => set(token, Number(e.currentTarget.value))}
					/>
					<input id="t-{token}" class="num" type="number" min={kind.min} max={kind.max} step={kind.step} value={Number(value) || 0} onchange={(e) => set(token, Number(e.currentTarget.value))} />
				{:else if kind.type === 'choice'}
					<select id="t-{token}" value={text(value)} onchange={(e) => set(token, e.currentTarget.value)}>
						{#each kind.options as [v, l]}<option value={v}>{l}</option>{/each}
					</select>
				{:else if kind.type === 'font'}
					<input id="t-{token}" class="text wide" list="fonts" value={text(value)} style="font-family: {text(value)}" onchange={(e) => set(token, e.currentTarget.value.trim())} />
				{:else}
					<input id="t-{token}" class="text wide" value={text(value)} placeholder="none, or linear-gradient(…)" onchange={(e) => set(token, e.currentTarget.value.trim() || 'none')} />
				{/if}
				<button class="reset" title="Back to {derived ? 'following the sections above' : 'the inherited value'}" disabled={!set_} onclick={() => reset(token)}>↺</button>
			</div>
			{#if low.find((l) => l.pair.text === token)}
				{@const l = low.find((x) => x.pair.text === token)!}
				<p class="warn">{l.pair.label}: {l.ratio.toFixed(1)}:1, aim for {MIN_CONTRAST}:1 or more.</p>
			{/if}
		</div>
	{/if}
{/snippet}

{#snippet head(title: string, summary: string)}
	<summary>
		<span class="title">{title}</span>
		<span class="summary">{summary}</span>
		<span class="chevron" aria-hidden="true">{@html icon('accordion-chevron', 'regular')}</span>
	</summary>
{/snippet}

<datalist id="fonts">{#each FONTS as f}<option value={f}></option>{/each}</datalist>

<div class="editor">
	<div class="side">
		<div class="fields">
			<div class="pair">
				<label>Name <input bind:value={draft.label} oninput={remember} /></label>
				<label>Author <input bind:value={draft.author} oninput={remember} placeholder="For the gallery" /></label>
			</div>
			<label>Description <input bind:value={draft.description} oninput={remember} placeholder="One line, shown as the tile's tooltip" /></label>
			<div class="pair">
				<label>
					Based on
					<select value={draft.extends ?? 'unthemed'} onchange={(e) => setBase(e.currentTarget.value)}>
						{#each LISTED as t}<option value={t.id}>{t.label}{t.kind === 'example' ? ' (example)' : t.kind === 'gallery' ? ' (gallery)' : ''}</option>{/each}
					</select>
				</label>
				<label>
					Style
					<select value={draft.glass ? 'glass' : 'solid'} onchange={(e) => (remember(), (draft.glass = e.currentTarget.value === 'glass'))}>
						<option value="glass">Glass</option>
						<option value="solid">Solid</option>
					</select>
				</label>
			</div>
			<label>
				Wallpaper
				<input bind:value={draft.wallpaper} oninput={remember} placeholder="https://… (a JPEG or PNG), or linear-gradient(…)" />
				<span class="hint">A link to an image, or a gradient. The preview shows it; Vijver offers to set it when you install the theme.</span>
			</label>
		</div>

		<details class="seeds">
			{@render head('Start from colours', 'Two colours')}
			<div class="body">
			<p class="note">Pick a background and an accent, and every colour follows in this theme's {draft.glass ? 'glass' : 'solid'} style: text tinted by the background, cards, panels, controls, and status colours deep on a light background and bright on a dark one.</p>
			<div class="seed-row">
				<label>Background <input type="color" bind:value={seeds.background} /></label>
				<label>Accent <input type="color" bind:value={seeds.accent} /></label>
				<label>Text <input type="color" bind:value={seeds.text} disabled={seeds.auto} /></label>
				<label class="check"><input type="checkbox" bind:checked={seeds.auto} /> automatic</label>
			</div>
			<button class="primary" onclick={fill}>Fill in colours</button>
			</div>
		</details>

		<input class="search" type="search" placeholder="Search tokens" bind:value={filter} />

		{#each SEMANTIC as group}
			{@const visible = group.tokens.some((m) => matches(m.token, m.label, group.name))}
			{#if visible}
				<details open={!!filter.trim() || open === group.name} ontoggle={(e) => e.currentTarget.open && (open = group.name)}>
					{@render head(group.name, setOf(group.tokens.map((m) => m.token)))}
					<div class="body">
						<p class="note">{group.note}</p>
						{#each group.tokens as m}{@render row(m.token, m.label, m.kind, group.name, false)}{/each}
					</div>
				</details>
			{/if}
		{/each}

		<details open={!!filter.trim() || open === 'Advanced'} ontoggle={(e) => e.currentTarget.open && (open = 'Advanced')}>
			{@render head('Advanced', setOf(ELEMENTS.flatMap((g) => g.tokens.map((e) => e.token)), 'overridden'))}
			<div class="body">
				<p class="note">Single parts of the shell. Each follows the sections above unless you set it here; reset goes back to following them.</p>
				{#each ELEMENTS as group}
					{#each group.tokens as e}{@render row(e.token, `${group.name}: ${e.label}`, { type: 'color' }, group.name, true)}{/each}
				{/each}
			</div>
		</details>
	</div>

	<div class="main">
		<div class="toolbar">
			<button onclick={undo} disabled={!past.length} title="Undo (Ctrl+Z)">Undo</button>
			<button onclick={redo} disabled={!future.length} title="Redo (Ctrl+Y)">Redo</button>
			<button onclick={startOver} disabled={!own && !draft.description && !draft.wallpaper}>Start over</button>
			<span class="grow"></span>
			<label class="behind">
				Behind
				<select bind:value={behind}>
					<option value="wallpaper">Wallpaper</option>
					<option value="light">A light window</option>
					<option value="dark">A dark window</option>
				</select>
			</label>
		</div>

		<Preview tokens={complete} glass={draft.glass} {light} {behind} {wallpaper} />

		{#if low.length}
			<p class="warn summary">
				Hard to read: {low.map((l) => `${l.pair.label} (${l.ratio.toFixed(1)}:1)`).join(', ')}. Aim for {MIN_CONTRAST}:1 or more.
			</p>
		{/if}

		<div class="actions">
			<a class="button primary" href={installLink(draft)} title="Vijver 0.5 or later asks before it installs the theme">Open in Vijver</a>
			<button onclick={download}>Download</button>
			<button onclick={copy}>Copy JSON</button>
			<button onclick={share}>Copy link</button>
			<button onclick={() => (importing = !importing)}>Open a theme…</button>
			<button onclick={submit} title="Opens GitHub with this theme as a new file in the gallery, for a pull request">Submit to the gallery</button>
			{#if flash}<span class="flash" role="status">{flash}</span>{/if}
		</div>

		{#if importing}
			<div class="import">
				<textarea bind:value={pasted} rows="6" placeholder="Paste a theme's JSON"></textarea>
				<div class="actions">
					<button class="primary" onclick={load} disabled={!pasted.trim()}>Open</button>
					<label class="button">Choose a file <input type="file" accept=".json,application/json" onchange={openFile} hidden /></label>
				</div>
			</div>
		{/if}

		<details class="json">
			{@render head('The theme file', `${idFor(draft.label)}.json`)}
			<div class="body">
				<pre>{toJson(draft)}</pre>
			</div>
		</details>
	</div>
</div>

<style>
	.editor {
		display: grid;
		grid-template-columns: minmax(300px, 380px) 1fr;
		gap: 1.5rem;
		align-items: start;
		font-size: 14px;
	}
	@media (max-width: 60rem) {
		.editor {
			grid-template-columns: 1fr;
		}
	}
	.side {
		display: flex;
		flex-direction: column;
		gap: 6px;
	}
	.side > .fields {
		margin-bottom: 10px;
	}
	.side > .search {
		margin: 10px 0 4px;
	}
	.main {
		position: sticky;
		top: calc(var(--sl-nav-height, 4rem) + 1rem);
		display: flex;
		flex-direction: column;
		gap: 0.75rem;
		min-width: 0;
	}
	.fields {
		display: flex;
		flex-direction: column;
		gap: 0.5rem;
	}
	.fields label,
	.behind {
		display: flex;
		flex-direction: column;
		gap: 0.2rem;
		font-size: 12px;
		color: var(--sl-color-gray-3);
	}
	.hint {
		font-size: 11px;
		color: var(--sl-color-gray-3);
	}
	.pair {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 0.5rem;
	}
	input,
	select,
	textarea,
	button,
	.button {
		font: inherit;
		font-size: 13px;
		color: var(--sl-color-white);
		background: var(--sl-color-black);
		border: 1px solid var(--sl-color-gray-5);
		border-radius: 6px;
		padding: 0.35rem 0.5rem;
	}
	button,
	.button {
		cursor: pointer;
		background: var(--sl-color-gray-6);
		text-decoration: none;
		white-space: nowrap;
	}
	button:disabled {
		opacity: 0.4;
		cursor: default;
	}
	.primary {
		background: var(--sl-color-accent);
		border-color: var(--sl-color-accent);
		color: var(--sl-color-black);
		font-weight: 600;
	}
	:global([data-theme='light']) .primary {
		color: #fff;
	}
	/* Pond's accordion, as Vijver's Settings draw it (settings/controls.rs): a 50-point
	   row on the text colour at 6 %, rounder while open, the title and a summary at 70 %,
	   a chevron that turns; the content 20 points in. */
	details {
		--row: color-mix(in srgb, var(--sl-color-white) 6%, transparent);
		background: var(--row);
		border-radius: 12px;
		overflow: hidden;
		transition: border-radius 0.15s;
	}
	details[open] {
		border-radius: 16px;
	}
	summary {
		list-style: none;
		height: 50px;
		padding: 0 20px;
		display: flex;
		align-items: center;
		gap: 12px;
		cursor: pointer;
		font-size: 15px;
		color: var(--sl-color-white);
		user-select: none;
		transition: background 0.15s;
	}
	summary::-webkit-details-marker {
		display: none;
	}
	summary:hover {
		background: color-mix(in srgb, var(--sl-color-white) 5%, transparent);
	}
	summary .title {
		flex: 1;
		opacity: 0.7;
	}
	summary .summary {
		opacity: 0.7;
		white-space: nowrap;
	}
	.chevron {
		display: flex;
		opacity: 0.85;
		transition: transform 0.2s;
	}
	.chevron :global(svg) {
		width: 16px;
		height: 16px;
	}
	details[open] .chevron {
		transform: rotate(180deg);
	}
	.body {
		padding: 0 20px 20px;
	}
	.note {
		font-size: 12px;
		color: var(--sl-color-gray-3);
		margin: 0.25rem 0 0.5rem;
	}
	.row {
		padding: 0.45rem 0;
		border-top: 1px solid color-mix(in srgb, var(--sl-color-white) 7%, transparent);
	}
	.row label {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		font-size: 13px;
	}
	.row code {
		margin-left: auto;
		font-size: 11px;
		color: var(--sl-color-gray-3);
		background: none;
	}
	.dot {
		width: 7px;
		height: 7px;
		border-radius: 50%;
		border: 1px solid var(--sl-color-gray-4);
		flex: none;
	}
	.dot.set {
		background: var(--sl-color-accent);
		border-color: var(--sl-color-accent);
	}
	.control {
		display: flex;
		gap: 0.4rem;
		align-items: center;
		margin-top: 0.3rem;
	}
	input[type='color'] {
		width: 2rem;
		height: 1.8rem;
		padding: 0.1rem;
		flex: none;
	}
	input[type='range'] {
		flex: 1;
		min-width: 4rem;
		padding: 0;
		accent-color: var(--sl-color-accent);
	}
	.text {
		width: 11rem;
		font-family: var(--sl-font-mono);
		font-size: 12px;
	}
	.wide {
		flex: 1;
		width: auto;
	}
	.num {
		width: 4.5rem;
	}
	.reset {
		padding: 0.2rem 0.45rem;
	}
	.search {
		width: 100%;
	}
	.seeds .seed-row {
		display: flex;
		gap: 0.75rem;
		align-items: end;
		flex-wrap: wrap;
		margin-bottom: 0.5rem;
	}
	.seeds label {
		display: flex;
		flex-direction: column;
		font-size: 12px;
		gap: 0.2rem;
	}
	.seeds .check {
		flex-direction: row;
		align-items: center;
	}
	.toolbar,
	.actions {
		display: flex;
		gap: 0.5rem;
		align-items: center;
		flex-wrap: wrap;
	}
	.behind {
		flex-direction: row;
		align-items: center;
		gap: 0.5rem;
	}
	.grow {
		flex: 1;
	}
	.warn {
		color: #e5484d;
		font-size: 12px;
		margin: 0.25rem 0 0;
	}
	.warn.summary {
		font-size: 13px;
	}
	.flash {
		font-size: 13px;
		color: var(--vj-good);
	}
	.import textarea {
		width: 100%;
		font-family: var(--sl-font-mono);
		font-size: 12px;
	}
	.json pre {
		font-size: 12px;
		max-height: 24rem;
		overflow: auto;
		margin: 0.5rem 0;
	}
</style>
