# Vijver's own widgets

Widgets for software not everyone has, so they aren't built into Vijver: they're made with the [widget tools](https://vijver-shell.app/build/make-a-widget/) like anyone's, and installed from **Settings → Sidebar → From Vijver**.

| Folder | Widget | What it needs |
|---|---|---|
| `claude-code/` | Claude Code (`claude`) | Claude Code; its backend is `backends/vijver-claude` |
| `docker/` | Docker (`docker`) | the `docker` CLI |

Their ids are the ones they had as built-in cards (until Vijver 0.6), so sidebars, settings and stored data carry over.

## Working on one

```powershell
vijver widget dev widgets\docker
```

shows it in your sidebar from this folder while you work on it (see the [docs](https://vijver-shell.app/build/make-a-widget/#work-on-it)). For Claude Code, build its backend first, which puts `vijver-claude.exe` in its folder:

```powershell
cargo build --release --manifest-path widgets\backends\vijver-claude\Cargo.toml
Copy-Item widgets\backends\vijver-claude\target\release\vijver-claude.exe widgets\claude-code\
```

Turning on *Exact states* while it runs from here points Claude Code's hooks at this folder's `vijver-claude.exe`; turn it off again (or reinstall the released widget) before you clean up.

## Releasing

The release workflow runs `widgets/build.ps1` after building Vijver: it builds the backends, packs each widget with `vijver widget pack`, and writes `dist\widgets\<id>.zip` and `<id>.json` (the update file), which the release attaches. `releases/latest/download/<id>.json` then names the newest, for Settings and for each widget's `updates`. Bump a widget's `version` in its `widget.json` when it changes, so installed copies update.
