# {{name}}

A widget for [Vijver](https://vijver-shell.app)'s sidebar.

## Working on it

```powershell
vijver widget dev
```

Shows the widget at the top of your sidebar, straight from this folder, until you press Ctrl+C. Every save reloads it{{backend_restart}}; compile errors and its log lines show in the terminal.

- `index.tsx`: the widget, in TSX. Imports come from `nsh`, `nsh/base` and `vijver/ui`.
- `widget.json`: its name, settings{{backend_file}} and what it asks permission for.
- `icon.svg`: shown on the collapsed card (Phosphor's puzzle piece, MIT: make it yours).
- `tsconfig.json` and `.vijver/types`: for your editor. `vijver widget types` writes the types again, for the Vijver you have.

## Sharing it

```powershell
vijver widget check
vijver widget pack
```

`check` reports what Vijver would refuse; `pack` makes `{{id}}-<version>.zip`, which anyone installs from **Settings → Sidebar → Install from .zip…**.

The API, the manifest and the guidelines: [vijver-shell.app/build/widget-api](https://vijver-shell.app/build/widget-api/).
