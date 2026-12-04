---
title: Theme gallery
description: Installing themes from the gallery, and sharing your own.
---

The [theme gallery](/themes/) shows every theme Vijver knows: the ones built in, the [examples](https://github.com/DympyDev/vijver/tree/main/examples/themes), and themes people share. Each card has a preview of the sidebar, a panel and the launcher over the theme's suggested wallpaper, and says who made it. Filter by dark or light, and by glass or solid.

- **Open in Vijver** installs the theme. Vijver (0.5 or later) asks before it saves it to your themes folder, as for any [theme link](/use/themes/#in-your-browser). Built-in themes don't need it: pick them in **Settings → Appearance**.
- **Edit** opens it in the [online theme editor](/themes/editor/): a built-in theme as a new theme based on it, any other as it is, to change and save as your own.
- **JSON** is the theme file, at `https://vijver-shell.app/themes/<id>.json`. [`/themes/index.json`](/themes/index.json) lists them all, with who made each.

## Sharing your theme

The gallery lives in the repository's [`gallery/themes`](https://github.com/DympyDev/vijver/tree/main/gallery) folder; adding a theme is a pull request. You need a GitHub account.

1. Make the theme in the [online theme editor](/themes/editor/), or open one of yours there (**Open a theme…** takes its JSON: **Copy JSON** in Vijver's own editor).
2. Fill in **Author**: the gallery shows the name under the theme.
3. Choose **Submit to the gallery**. GitHub opens with your theme as a new file, named after it. Commit it there (**Commit changes…**, then **Propose changes**): GitHub makes a copy of the repository for you if needed and opens the pull request.
4. A check runs on the pull request (below). When it passes and the theme is merged, the gallery shows it within a few minutes.

By hand works too: add `gallery/themes/<id>.json` (lowercase letters, digits and dashes) in a pull request, a [theme file](/reference/theme-tokens/) with an `author`:

```json
{
  "format": 2,
  "label": "Harbour Night",
  "description": "Deep navy glass with a warm orange accent.",
  "author": { "name": "Your name", "url": "https://github.com/you" },
  "style": "glass",
  "extends": "dark",
  "wallpaper": "linear-gradient(160deg, #0B1626 0%, #1D3047 100%)",
  "tokens": { "accent": "#FFB86B" }
}
```

## What the check looks at

It fails the pull request when the theme can't go in as it is:

- valid JSON, at most 64 KB, `format` 2;
- a `label` (up to 60 characters; a `description`, if any, up to 200);
- an `author` with a `name` (and an `https://` link as `url`, if any);
- `tokens`: at most 400, names in lowercase letters, digits and dashes, values text or numbers;
- a free id: not one of Vijver's themes or an example;
- `extends`, if any, names a built-in, example or gallery theme;
- `style`, if any, is `glass` or `solid`;
- `wallpaper`, if any, is a `linear-gradient(…)` or an `https://` link to an image. Not a file on your PC: nobody else has it.

It warns, and leaves it to you and the reviewer, when:

- text is hard to read on its background (under 4.5:1, the same check as the editor's: text and panel text on panels, card text on cards, text on the accent);
- a token isn't one Vijver knows (a typo, or a token from a newer version);
- the name is already another theme's.

To run it yourself before you submit, from a clone of the repository: `node scripts/check-gallery.ts` in `site/` (Node 24 or later).

Keep to one theme per pull request, and suggest changes to other people's themes rather than making them.

## Licence

Themes in the gallery are [CC0](https://creativecommons.org/publicdomain/zero/1.0/): by submitting one you give it away, so anyone may use, change and share it without asking. A wallpaper link points at an image that stays its owner's: only link images you may share.

The themes that come from Butterfly's [Pond](https://github.com/bflycomputer/pond-interface) (Unthemed, Daylight, Hazel, Wisteria and North, and Sepia, made after Hazel) keep Pond's BSD-3-Clause licence, and the gallery credits Butterfly Interaction for them.
