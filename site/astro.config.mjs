// @ts-check
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';
import starlightLlmsTxt from 'starlight-llms-txt';

import svelte from '@astrojs/svelte';

const repo = 'https://github.com/DympyDev/vijver';

// https://astro.build/config
export default defineConfig({
    site: 'https://vijver-shell.app',
    integrations: [starlight({
        title: 'Vijver',
        description: 'A Pond-inspired desktop shell for Windows 11: a sidebar with widgets, a launcher and themes, in one native Rust process.',
        logo: { src: './src/assets/mark.svg', alt: '' },
        favicon: '/favicon.svg',
        customCss: ['./src/styles/vijver.css'],
        social: [{ icon: 'github', label: 'GitHub', href: repo }],
        // Docs, the Gallery and the Theme editor in the header, before the GitHub icon.
        components: { SocialIcons: './src/components/HeaderLinks.astro' },
        editLink: { baseUrl: `${repo}/edit/main/site/` },
        lastUpdated: true,
        plugins: [
            starlightLlmsTxt({
                projectName: 'Vijver',
                description: 'Vijver is a desktop shell for Windows 11: a sidebar with widgets, a launcher, panels and themes, as one native Rust process. Configuration is TOML in %APPDATA%\\vijver; themes are JSON files of design tokens; third-party widgets are TSX modules with a JSON manifest.',
            }),
        ],
        sidebar: [
            {
                label: 'Start',
                items: [
                    { label: 'Install', slug: 'start/install' },
                    { label: 'Updates', slug: 'start/updates' },
                ],
            },
            {
                label: 'Use',
                items: [
                    { label: 'Sidebar and panels', slug: 'use/sidebar' },
                    { label: 'Displays', slug: 'use/displays' },
                    { label: 'Launcher', slug: 'use/launcher' },
                    { label: 'Widgets', slug: 'use/widgets' },
                    { label: 'Widget gallery', slug: 'use/widget-gallery' },
                    { label: 'Themes', slug: 'use/themes' },
                    { label: 'Theme gallery', slug: 'use/theme-gallery' },
                    { label: 'Window managers', slug: 'use/window-managers' },
                ],
            },
            {
                label: 'Reference',
                items: [
                    { label: 'Configuration', slug: 'reference/configuration' },
                    { label: 'Command line', slug: 'reference/command-line' },
                    { label: 'Theme tokens', slug: 'reference/theme-tokens' },
                ],
            },
            {
                label: 'Build',
                items: [
                    { label: 'Make a widget', slug: 'build/make-a-widget' },
                    { label: 'Widget API', slug: 'build/widget-api' },
                    { label: 'vijver/ui', slug: 'build/vijver-ui' },
                    { label: 'Widget guidelines', slug: 'build/widget-guidelines' },
                    { label: 'From source', slug: 'build/from-source' },
                ],
            },
        ],
		}), svelte()],
    // The theme editor and gallery read Vijver's own themes and icons from app/, and the
    // themes in examples/ and gallery/.
    vite: { server: { fs: { allow: ['..'] } } },
});
