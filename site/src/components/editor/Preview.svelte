<script lang="ts">
	// A replica of Vijver's shell in HTML, drawn from complete theme tokens with the
	// shell's own measurements (156-point cards, 10-point margins, 28-point controls)
	// and icons: a sidebar, the calendar panel and the launcher, over a wallpaper or a
	// window so glass shows what it does. Close to the shell, not pixel-exact.
	import { icon } from '../../lib/theme/library.ts';
	import type { Tokens } from '../../lib/theme/theme.ts';

	interface Props {
		tokens: Tokens;
		glass: boolean;
		light: boolean;
		behind: 'wallpaper' | 'light' | 'dark';
		wallpaper: string;
	}
	let { tokens, glass, light, behind, wallpaper }: Props = $props();

	const v = (k: string, d = '') => {
		const x = tokens[k];
		return x === undefined || x === null ? d : String(x);
	};
	const num = (k: string, d: number) => {
		const x = Number(tokens[k]);
		return Number.isFinite(x) ? x : d;
	};
	/** A font token as a CSS list: each family quoted, Segoe UI after them, as Vijver falls back. */
	const family = (k: string, d: string) =>
		[...v(k, d).split(','), 'Segoe UI', 'sans-serif']
			.map((s) => s.trim().replace(/^["']|["']$/g, ''))
			.filter(Boolean)
			.map((s) => (s === 'sans-serif' ? s : `"${s}"`))
			.join(', ');

	let weight = $derived(v('icon-weight', 'regular'));
	let roundness = $derived(num('control-roundness', 1));
	let cardRadius = $derived(num('card-radius', 16));
	let panelRadius = $derived(num('panel-radius', 8));
	let backdrop = $derived(v('card-backdrop', 'none') === 'wallpaper');
	let gradient = $derived(v('panel-gradient', 'none'));
	let panelBg = $derived(gradient && gradient !== 'none' ? gradient : v('panel-fill'));
	let blur = $derived(glass ? (backdrop ? `blur(${num('card-blur', 24)}px) saturate(${num('card-saturation', 1)})` : 'blur(28px) saturate(1.2)') : 'none');
	let sheen = $derived(glass ? num('card-sheen', 0) * 0.16 : 0);
	/** An https image, as Vijver accepts one (no spaces), for CSS's url(). */
	const imageUrl = (w: string) =>
		/^https:\/\/[^\s/][^\s]*$/.test(w) ? `url("${w.replaceAll('"', '%22').replaceAll('\\', '%5C')}") center / cover no-repeat` : null;
	let scene = $derived(
		wallpaper && wallpaper.trim().startsWith('linear-gradient')
			? wallpaper
			: wallpaper && imageUrl(wallpaper.trim())
				? imageUrl(wallpaper.trim())!
				: light
				? 'linear-gradient(160deg, #dfe6ee 0%, #b9c7d6 55%, #8fa3b8 100%)'
				: 'linear-gradient(160deg, #2b2534 0%, #18161c 55%, #0c0b0e 100%)',
	);

	let style = $derived(
		[
			['--scene', scene],
			['--text', v('text')],
			['--accent', v('accent')],
			['--on-accent', v('on-accent')],
			['--card-fill', v('card-fill')],
			['--card-outline', v('card-outline')],
			['--card-text', v('card-text')],
			['--card-control', v('card-control')],
			['--card-control-hover', v('card-control-hover')],
			['--card-control-selected', v('card-control-selected')],
			['--card-radius', `${cardRadius}px`],
			['--panel-bg', panelBg],
			['--panel-outline', v('panel-outline')],
			['--panel-text', v('panel-text')],
			['--panel-row', v('panel-row')],
			['--panel-row-hover', v('panel-row-hover')],
			['--panel-control', v('panel-control')],
			['--panel-radius', `${panelRadius}px`],
			['--control-fill', v('control-fill')],
			['--control-track', v('control-track')],
			['--round', String(roundness)],
			['--font', family('font', 'Segoe UI')],
			['--font-display', family('font-display', 'Georgia')],
			['--font-clock', family('font-clock', 'Segoe UI')],
			['--blur', blur],
			['--sheen', `rgba(255, 255, 255, ${sheen})`],
			['--good', v('status-good')],
			['--warning', v('status-warning')],
			['--danger', v('status-danger')],
			['--special', v('status-special')],
			['--divider', v('sidebar-divider')],
			['--chip', v('clock-chip-border')],
			['--focus-ring', v('workspace-focus-ring')],
			['--number-bg', v('workspace-number-background')],
			['--number-text', v('workspace-number-text')],
			['--meter-fill', v('meter-fill')],
			['--meter-track', v('meter-track')],
			['--today', v('today-fill')],
			['--week', v('week-fill')],
			['--launcher-selected', v('launcher-selected')],
			['--charging', v('battery-charging')],
			['--slider-track', v('sidebar-slider-track')],
		]
			.map(([k, x]) => `${k}: ${x}`)
			.join('; '),
	);

	const days = ['Mo', 'Tu', 'We', 'Th', 'Fr', 'Sa', 'Su'];
	// December 2026 from Monday 30 November; today is Friday the 4th.
	const month = Array.from({ length: 35 }, (_, i) => i);
	const dayOf = (i: number) => (i === 0 ? { n: 30, out: true } : i > 31 ? { n: i - 31, out: true } : { n: i, out: false });
	const apps = [
		['#4285F4', '#34A853', '#EA4335'],
		['#7B61FF', '#2AABEE'],
		['#F25022', '#7FBA00', '#00A4EF'],
	];
	const toggles: [string, boolean][] = [
		['qt-wifi', true],
		['qt-bluetooth', true],
		['qt-airplane', false],
		['qt-dnd', false],
		['qt-night-light', true],
		['qt-dark-mode', false],
		['qt-keep-awake', false],
		['qt-mute', false],
	];
</script>

<div class="scene" class:glass {style}>
	{#if behind !== 'wallpaper'}
		<div class="window" class:dark={behind === 'dark'}>
			<div class="window-bar"></div>
			<div class="window-lines">
				{#each Array(9) as _, i}<span style="width: {60 + ((i * 37) % 35)}%"></span>{/each}
			</div>
		</div>
	{/if}

	<aside class="sidebar">
		<div class="card clock">
			<div class="time">10:42</div>
			<div class="chip"><span>Fri</span><span>4</span></div>
			<div class="battery"><span style="width: 72%"></span></div>
		</div>

		<div class="card minimap">
			{#each apps as row, r}
				<div class="ws" class:active={r === 0}>
					<span class="num">{r + 1}</span>
					{#each row as c, i}
						<span class="app" class:focused={r === 0 && i === 0} style="background: {c}"></span>
					{/each}
				</div>
			{/each}
		</div>

		<div class="card tiles">
			{#each toggles as [name, on]}
				<span class="tile" class:on>{@html icon(name, weight)}</span>
			{/each}
		</div>

		<div class="card media">
			<div class="caption">Now playing</div>
			<div class="title">Slow water</div>
			<div class="row-controls">
				<span class="step">{@html icon('previous', weight)}</span>
				<span class="step selected">{@html icon('pause', weight)}</span>
				<span class="step">{@html icon('next', weight)}</span>
			</div>
		</div>

		<div class="spacer"></div>

		<div class="card system">
			{#each [['CPU', '14%', 0.14], ['Memory', '9 / 16 GB', 0.56]] as [name, value, level]}
				<div class="metric">
					<span class="caption">{name}</span><span class="value">{value}</span>
				</div>
				<div class="meter"><span style="width: {Number(level) * 100}%"></span></div>
			{/each}
		</div>

		<div class="card controls">
			<span>{@html icon('wifi', weight)}</span>
			<span>{@html icon('sound', weight)}</span>
			<span>{@html icon('settings', weight)}</span>
			<span>{@html icon('collapse', weight)}</span>
		</div>
	</aside>

	<div class="panels">
		<section class="panel calendar">
			<header>
				<span>December, 2026</span>
				<span class="arrows">{@html icon('chevron-up', weight)}{@html icon('chevron-down', weight)}</span>
			</header>
			<div class="grid">
				{#each days as d}<span class="head">{d}</span>{/each}
				{#each month as i}
					{@const day = dayOf(i)}
					<span class="day" class:out={day.out} class:week={i >= 0 && i < 7} class:today={!day.out && day.n === 4}>{day.n}</span>
				{/each}
			</div>
		</section>

		<section class="panel launcher">
			<div class="search">{@html icon('search', weight)}<span>no</span></div>
			<div class="results">
				<div class="section">Results</div>
				{#each [['Notepad', 'Application'], ['Notifications', 'Settings'], ['Node.js', 'Application'], ['Night light', 'Toggle']] as [name, kind], i}
					<div class="result" class:selected={i === 0}>
						<span class="app-icon" style="background: {['#3B9DDB', '#8A8A8A', '#5FA04E', '#E8A33C'][i]}"></span>
						<span class="name">{name}</span>
						<span class="kind">{kind}</span>
					</div>
				{/each}
			</div>
			<footer><span class="brand">Vijver</span><span>Actions <kbd>Ctrl+K</kbd></span><span>Open ↵</span></footer>
		</section>
	</div>
</div>

<style>
	.scene {
		position: relative;
		display: flex;
		gap: 10px;
		padding: 10px;
		min-height: 560px;
		background: var(--scene);
		border-radius: 12px;
		overflow: hidden;
		font-family: var(--font);
		isolation: isolate;
	}
	.window {
		position: absolute;
		inset: 40px 30px 60px 70px;
		background: #f6f6f6;
		border-radius: 8px;
		box-shadow: 0 10px 40px rgba(0, 0, 0, 0.35);
		z-index: -1;
	}
	.window.dark {
		background: #1f1f1f;
	}
	.window-bar {
		height: 34px;
		background: rgba(0, 0, 0, 0.06);
		border-radius: 8px 8px 0 0;
	}
	.window-lines {
		padding: 24px;
		display: grid;
		gap: 14px;
	}
	.window-lines span {
		height: 10px;
		border-radius: 5px;
		background: #3b6fd8;
		opacity: 0.55;
	}
	.window.dark .window-lines span {
		background: #e5c07b;
	}

	/* The sidebar: 156-point cards, 6 apart, 10 from the screen's edge. */
	.sidebar {
		width: 156px;
		display: flex;
		flex-direction: column;
		gap: 6px;
		flex: none;
	}
	.spacer {
		flex: 1;
	}
	.card {
		position: relative;
		background: var(--card-fill);
		border: 1px solid var(--card-outline);
		border-radius: var(--card-radius);
		color: var(--card-text);
		overflow: hidden;
	}
	.glass .card {
		backdrop-filter: var(--blur);
		background-image: linear-gradient(135deg, var(--sheen), transparent 60%);
		background-color: var(--card-fill);
	}
	.card :global(svg) {
		width: 16px;
		height: 16px;
		display: block;
	}
	.caption {
		font-size: 11px;
		opacity: 0.55;
	}

	.clock {
		height: 72px;
		padding: 10px 12px;
	}
	.time {
		font-family: var(--font-clock);
		font-size: 34px;
		line-height: 38px;
	}
	.chip {
		position: absolute;
		top: 10px;
		right: 10px;
		width: 34px;
		height: 34px;
		border: 1px solid var(--chip);
		border-radius: calc(var(--card-radius) * 0.5);
		display: grid;
		place-items: center;
		font-size: 11px;
		line-height: 12px;
		padding: 4px 0;
	}
	.battery {
		position: absolute;
		left: 12px;
		right: 12px;
		bottom: 10px;
		height: 3px;
		border-radius: 2px;
		background: var(--slider-track);
	}
	.battery span {
		display: block;
		height: 100%;
		border-radius: 2px;
		background: var(--charging);
	}

	.minimap {
		padding: 10px 10px 10px 22px;
		display: grid;
		gap: 10px;
	}
	.ws {
		position: relative;
		display: flex;
		gap: 8px;
		padding: 4px;
		border-radius: calc(var(--card-radius) * 0.6);
	}
	.ws.active {
		background: var(--card-control-selected);
	}
	.num {
		position: absolute;
		left: -18px;
		top: 9px;
		width: 14px;
		height: 14px;
		border-radius: 7px;
		background: var(--number-bg);
		color: var(--number-text);
		font-size: 9px;
		display: grid;
		place-items: center;
	}
	.app {
		width: 24px;
		height: 24px;
		border-radius: calc(12px * var(--round));
		opacity: 0.9;
	}
	.app.focused {
		outline: 2px solid var(--focus-ring);
		outline-offset: 2px;
	}

	.tiles {
		padding: 10px;
		display: grid;
		grid-template-columns: repeat(4, 28px);
		gap: 8px;
	}
	.tile {
		width: 28px;
		height: 28px;
		border-radius: calc(14px * var(--round));
		border: 1px solid var(--card-outline);
		display: grid;
		place-items: center;
	}
	.tile.on {
		background: var(--accent);
		border-color: var(--accent);
		color: var(--on-accent);
	}

	.media {
		padding: 10px 12px;
	}
	.media .title {
		font-size: 13px;
		font-weight: 500;
		margin: 2px 0 8px;
	}
	.row-controls {
		display: flex;
		gap: 8px;
	}
	.step {
		width: 28px;
		height: 28px;
		border-radius: calc(14px * var(--round));
		display: grid;
		place-items: center;
		background: var(--card-control);
	}
	.step.selected {
		background: var(--card-control-selected);
	}
	.step:hover {
		background: var(--card-control-hover);
	}

	.system {
		padding: 10px 12px;
	}
	.metric {
		display: flex;
		justify-content: space-between;
		font-size: 12px;
		margin-top: 2px;
	}
	.meter {
		height: 4px;
		border-radius: 2px;
		background: var(--meter-track);
		margin: 5px 0 6px;
	}
	.meter span {
		display: block;
		height: 100%;
		border-radius: 2px;
		background: var(--meter-fill);
	}

	.controls {
		height: 44px;
		display: flex;
		justify-content: space-around;
		align-items: center;
	}

	/* Panels: the calendar beside the clock, the launcher below. */
	.panels {
		flex: 1;
		display: flex;
		flex-direction: column;
		gap: 14px;
		min-width: 0;
	}
	.panel {
		background: var(--panel-bg);
		border: 1px solid var(--panel-outline);
		border-radius: var(--panel-radius);
		color: var(--panel-text);
		box-shadow: 0 8px 30px rgba(0, 0, 0, 0.25);
	}
	.glass .panel {
		backdrop-filter: blur(30px) saturate(1.2);
	}
	.panel :global(svg) {
		width: 16px;
		height: 16px;
	}
	.calendar {
		width: 268px;
		padding: 12px;
	}
	.calendar header {
		display: flex;
		justify-content: space-between;
		align-items: center;
		font-size: 13px;
		font-weight: 500;
		margin-bottom: 8px;
	}
	.arrows {
		display: flex;
		gap: 8px;
	}
	.grid {
		display: grid;
		grid-template-columns: repeat(7, 1fr);
		row-gap: 4px;
		text-align: center;
		font-size: 12px;
	}
	.head {
		opacity: 0.55;
		font-size: 11px;
		padding: 4px 0;
	}
	.day {
		padding: 5px 0;
		border-radius: calc(var(--panel-radius) * 0.75);
	}
	.day.week {
		background: var(--week);
	}
	.day.out {
		opacity: 0.35;
	}
	.day.today {
		background: var(--today);
		color: var(--on-accent);
	}

	.launcher {
		max-width: 420px;
		overflow: hidden;
	}
	.search {
		display: flex;
		gap: 10px;
		align-items: center;
		padding: 12px 14px;
		font-size: 14px;
		border-bottom: 1px solid var(--panel-outline);
	}
	.search :global(svg) {
		opacity: 0.6;
	}
	.results {
		padding: 6px;
	}
	.section {
		font-size: 11px;
		opacity: 0.55;
		padding: 6px 8px 4px;
	}
	.result {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 7px 8px;
		border-radius: var(--panel-radius);
		font-size: 13px;
	}
	.result:hover {
		background: var(--panel-row-hover);
	}
	.result.selected {
		background: var(--launcher-selected);
	}
	.app-icon {
		width: 18px;
		height: 18px;
		border-radius: 4px;
	}
	.name {
		flex: 1;
	}
	.kind {
		font-size: 11px;
		opacity: 0.55;
	}
	.launcher footer {
		display: flex;
		gap: 16px;
		align-items: center;
		padding: 8px 12px;
		font-size: 11px;
		border-top: 1px solid var(--panel-outline);
		background: var(--panel-row);
	}
	.brand {
		font-family: var(--font-display);
		font-size: 13px;
		flex: 1;
		opacity: 0.8;
	}
	kbd {
		font: inherit;
		opacity: 0.55;
	}
</style>
