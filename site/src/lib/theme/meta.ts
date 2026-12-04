// The editor's list of tokens: the semantic ones by section (derive.rs `SEMANTIC`),
// the per-element ones by area with how the shell draws each when a theme leaves it
// out (theme.rs `elements!`), and the pairs the contrast check looks at (palette.rs).

import { type Rgba, fade, luminance, toward, WHITE, BLACK, CLEAR } from './color.ts';

export type Kind =
	| { type: 'color' }
	| { type: 'gradient' }
	| { type: 'number'; min: number; max: number; step: number }
	| { type: 'choice'; options: [string, string][] }
	| { type: 'font' };

export interface Meta {
	token: string;
	label: string;
	kind: Kind;
}

export interface Group {
	name: string;
	note: string;
	tokens: Meta[];
}

const color = (token: string, label: string): Meta => ({ token, label, kind: { type: 'color' } });
const number = (token: string, label: string, min: number, max: number, step: number): Meta => ({
	token,
	label,
	kind: { type: 'number', min, max, step },
});

export const SEMANTIC: Group[] = [
	{
		name: 'Base',
		note: 'Text and accent used everywhere. A colour set to "windows" follows the Windows accent colour (in the shade Windows uses on light or dark surfaces); Text on accent set to "auto" picks black or white.',
		tokens: [color('text', 'Text'), color('accent', 'Accent'), color('on-accent', 'Text on accent'), color('outline', 'Outline')],
	},
	{
		name: 'Type',
		note: "Typefaces (any installed font or one Vijver bundles; a face that isn't installed falls back to Segoe UI) and the icons' weight.",
		tokens: [
			{ token: 'font', label: 'Text', kind: { type: 'font' } },
			{ token: 'font-display', label: 'Headings', kind: { type: 'font' } },
			{ token: 'font-clock', label: 'Clock', kind: { type: 'font' } },
			{
				token: 'icon-weight',
				label: 'Icons',
				kind: {
					type: 'choice',
					options: [
						['thin', 'Thin'],
						['light', 'Light'],
						['regular', 'Regular'],
						['bold', 'Bold'],
						['fill', 'Fill'],
						['duotone', 'Duotone'],
					],
				},
			},
		],
	},
	{
		name: 'Cards',
		note: "Everything in the sidebar: clock, minimap, media, notifications, controls. On glass themes the fill's opacity is the cards' transparency; the blurred wallpaper can go behind them instead of the windows.",
		tokens: [
			color('card-fill', 'Fill'),
			color('card-hover-fill', 'Hover fill'),
			color('card-outline', 'Outline'),
			color('card-text', 'Text'),
			color('card-control', 'Button'),
			color('card-control-hover', 'Button hover'),
			color('card-control-selected', 'Button selected'),
			number('card-radius', 'Corner radius', 0, 28, 1),
			number('card-sheen', 'Glass sheen', 0, 1, 0.05),
			{
				token: 'card-backdrop',
				label: 'Behind glass',
				kind: {
					type: 'choice',
					options: [
						['none', 'Windows'],
						['wallpaper', 'Wallpaper'],
					],
				},
			},
			number('card-blur', 'Wallpaper blur', 0, 60, 1),
			number('card-saturation', 'Wallpaper saturation', 0, 2, 0.05),
		],
	},
	{
		name: 'Panels',
		note: 'Popups (calendar, battery, Wi-Fi, sound, Bluetooth, notifications), the launcher, toasts and settings pages.',
		tokens: [
			color('panel-fill', 'Fill'),
			{ token: 'panel-gradient', label: 'Gradient (replaces fill)', kind: { type: 'gradient' } },
			color('panel-outline', 'Outline'),
			color('panel-text', 'Text'),
			color('panel-row', 'Row'),
			color('panel-row-hover', 'Row hover'),
			color('panel-control', 'Button'),
			number('panel-radius', 'Corner radius', 0, 16, 1),
		],
	},
	{ name: 'Overlay', note: 'The settings overlay.', tokens: [number('overlay-dim', 'Dim', 0, 1, 0.01)] },
	{
		name: 'Controls',
		note: 'Sliders, toggles, buttons and minimap icons.',
		tokens: [color('control-fill', 'Fill'), color('control-track', 'Track'), number('control-roundness', 'Roundness', 0, 1, 0.05)],
	},
	{
		name: 'Status',
		note: 'States and modes: battery, power modes, session buttons, toggles, widget states and the update badge. On a light theme, use deeper shades so they read on light cards.',
		tokens: [
			color('status-good', 'Good (charging, running, on, Eco)'),
			color('status-warning', 'Warning (waiting, paused, Performance)'),
			color('status-caution', 'Caution (battery low)'),
			color('status-danger', 'Danger (errors, battery critical, off)'),
			color('status-special', 'Special (Balanced, Sleep)'),
		],
	},
];

/** What the shell needs of a theme to draw the per-element defaults. */
export interface ThemeColors {
	glass: boolean;
	light: boolean;
	accent: Rgba;
	cardFill: Rgba;
	cardOutline: Rgba;
	cardText: Rgba;
	panelFill: Rgba;
	panelText: Rgba;
	controlFill: Rgba;
	controlTrack: Rgba;
	statusGood: Rgba;
	statusWarning: Rgba;
	statusDanger: Rgba;
	statusSpecial: Rgba;
}

export interface Element {
	token: string;
	label: string;
	default: (t: ThemeColors) => Rgba;
}

const el = (token: string, label: string, d: (t: ThemeColors) => Rgba): Element => ({ token, label, default: d });

export const ELEMENTS: { name: string; tokens: Element[] }[] = [
	{
		name: 'Sidebar',
		tokens: [
			el('sidebar-divider', 'Divider', (t) => fade(t.cardText, 0.1)),
			el('sidebar-row-hover', 'Row hover (installs, Docker, Claude Code)', (t) => fade(t.cardText, 0.05)),
			el('clock-chip-border', "Clock's date chip", (t) => fade(t.cardText, 0.15)),
			el('sidebar-slider-track', 'Volume slider track', (t) => fade(t.cardText, 0.2)),
		],
	},
	{
		name: 'Minimap',
		tokens: [
			el('workspace-focus-ring', 'Focused window ring', (t) => t.accent),
			el('workspace-active-ring', 'Empty active workspace ring', (t) => t.cardOutline),
			el('workspace-number-background', 'Workspace number', (t) => toward(luminance(t.cardFill) > Math.fround(0.4) ? WHITE : BLACK, t.cardText, 0.36)),
			el('workspace-number-text', 'Workspace number text', (t) => t.cardText),
			el('workspace-drop-fill', 'Drop target fill', (t) => (t.glass ? fade(t.cardText, 0.2) : CLEAR)),
			el('workspace-drop-stroke', 'Drop target outline', (t) => fade(t.cardText, 0.2)),
		],
	},
	{
		name: 'Controls',
		tokens: [
			el('slider-fill', 'Slider fill', (t) => t.controlFill),
			el('slider-track', 'Slider track (panels, settings)', (t) => t.controlTrack),
			el('toggle-on', 'Toggle on', (t) => t.statusGood),
			el('toggle-off', 'Toggle off', (t) => (t.light ? t.statusDanger : toward(t.statusDanger, WHITE, 0.65))),
			el('meter-fill', 'Meter fill (system monitor)', (t) => t.accent),
			el('meter-track', 'Meter track', (t) => fade(t.cardText, 0.15)),
		],
	},
	{
		name: 'Panels',
		tokens: [
			el('today-fill', 'Calendar today', (t) => t.accent),
			el('week-fill', 'Calendar this week', (t) => fade(t.panelText, 0.06)),
			el('launcher-selected', 'Launcher selected row', (t) => fade(t.panelText, 0.12)),
			el('notification-close-fill', 'Notification dismiss', (t) => toward(t.accent, WHITE, 0.75)),
			el('notification-close-hover', 'Notification dismiss hover', (t) => t.accent),
		],
	},
	{
		name: 'Settings',
		tokens: [
			el('overlay-tint', 'Overlay tint (dimmed by Overlay dim)', (t) =>
				t.light ? { r: Math.fround(0.957), g: Math.fround(0.953), b: Math.fround(0.941), a: 1 } : { r: Math.fround(0.063), g: Math.fround(0.063), b: Math.fround(0.063), a: 1 },
			),
			el('menu-card', 'Category card', (t) => (t.light ? fade(t.panelFill, 0.6) : fade(t.panelText, 0.12))),
			el('menu-card-hover', 'Category card hover', (t) => (t.light ? fade(t.panelFill, 0.85) : fade(t.panelText, 0.2))),
			el('session-lock', 'Lock screen', (t) => t.statusWarning),
			el('session-sleep', 'Sleep', (t) => t.statusSpecial),
			el('session-restart', 'Restart', (t) => t.statusGood),
			el('session-power', 'Power off', (t) => t.statusDanger),
		],
	},
	{
		name: 'Status',
		tokens: [
			el('battery-charging', 'Battery charging', (t) => t.statusGood),
			el('battery-critical', 'Battery critical (10% or less)', (t) => t.statusDanger),
			el('power-eco', 'Power mode: Eco', (t) => t.statusGood),
			el('power-balanced', 'Power mode: Balanced', (t) => t.statusSpecial),
			el('power-performance', 'Power mode: Performance', (t) => t.statusWarning),
			el('update-available', 'Update available', (t) => t.accent),
		],
	},
];

export const SEMANTIC_TOKENS = new Set(SEMANTIC.flatMap((g) => g.tokens.map((m) => m.token)));
export const ELEMENT_TOKENS = new Set(ELEMENTS.flatMap((g) => g.tokens.map((e) => e.token)));

/** The text-on-background pairs the contrast check looks at (palette.rs `PAIRS`). */
export interface Pair {
	text: string;
	background: string;
	label: string;
	section: string;
}

export const PAIRS: Pair[] = [
	{ text: 'text', background: 'panel-fill', label: 'Text on panels', section: 'Base' },
	{ text: 'on-accent', background: 'accent', label: 'Text on accent', section: 'Base' },
	{ text: 'card-text', background: 'card-fill', label: 'Card text', section: 'Cards' },
	{ text: 'panel-text', background: 'panel-fill', label: 'Panel text', section: 'Panels' },
];

/** Normal-size text should reach this (WCAG AA). */
export const MIN_CONTRAST = 4.5;
