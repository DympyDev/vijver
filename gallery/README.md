# Theme gallery

Themes people share, shown at [vijver-shell.app/themes](https://vijver-shell.app/themes/) with a preview and *Open in Vijver*. Each is one file in `themes/`: a Vijver theme file ([format and tokens](https://vijver-shell.app/reference/theme-tokens/)) with an `author`.

## Submitting a theme

The easiest way: make it in the [theme editor](https://vijver-shell.app/themes/editor/), fill in *Author*, and choose **Submit to the gallery**. GitHub opens this folder with your theme filled in; commit it and GitHub opens a pull request (it makes a fork for you if needed).

By hand: add `themes/<id>.json`, where the id is lowercase letters, digits and dashes:

```json
{
  "format": 2,
  "label": "Harbour Night",
  "description": "Deep navy glass with a warm orange accent.",
  "author": { "name": "Your name", "url": "https://github.com/you" },
  "style": "glass",
  "extends": "dark",
  "wallpaper": "https://example.com/harbour.jpg",
  "tokens": { "accent": "#FFB86B" }
}
```

## The rules

A check runs on every pull request; it fails on the first group and warns on the second.

- **Must**: valid JSON, `format` 2, a `label` (up to 60 characters; a `description` up to 200), an `author.name` (and an `https://` `author.url`, if any), a `tokens` object of at most 400 strings and numbers; an id that's free (not a bundled or example theme); `extends`, if any, names a bundled, example or gallery theme; `style` is `glass` or `solid`; a `wallpaper` is a `linear-gradient(…)` or an `https://` link to a JPEG, PNG or BMP (no paths on your PC); at most 64 KB.
- **Should**: readable text (4.5:1 against its background, as the editor's contrast check), only tokens Vijver knows, and a name no other theme has.

To run the check yourself: `node scripts/check-gallery.ts` in `site/` (Node 24 or later). More in the docs: [Theme gallery](https://vijver-shell.app/use/theme-gallery/).

Keep to one theme per pull request, and don't change other people's themes (send them a suggestion instead).

## Licence

Themes here are [CC0](LICENSE): anyone may use, change and share them without asking. A wallpaper link points at an image that stays its owner's; only link images you may share.
