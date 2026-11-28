# History

## Tauri (November 2026)

Vijver started on 2026-11-21 as a port of [Butterfly Pond](https://github.com/bflycomputer/pond-interface)'s Quickshell shell to Windows, built with **Tauri 2, Svelte 5 and Rust**: the Rust side held the Windows integrations (LeopardWM, audio, Wi-Fi, Bluetooth, notifications, winget, …) and every window (sidebar, popups, launcher, settings, toasts) was a WebView2 page. Within a week it had the whole shell: sidebar and widgets, popups, launcher, settings with a theme editor, third-party widgets as sandboxed HTML pages with an SDK, programs and backends for them, installs and updates.

## Rust on NSH (from 2026-11-27)

On 2026-11-27 an experiment started on the `feature/rust-experiment` branch: the same shell as one native Rust process on [NSH](https://nsh.dev) (Win32, Direct2D, DirectWrite; no WebView2). It reached feature parity on 2026-11-28, became the daily driver that day, and the Tauri app was removed. Why:

- **Resources.** Measured idle, release builds, same machine: 137 MB working set and 68 MB private memory against 926 MB and 701 MB; 1.3 % of a core against 27.5 %; 3 processes against 16 (WebView2's browser, GPU and renderer processes).
- **The Rust half carried over.** The services moved over almost unchanged (only their Tauri imports swapped), so the port was mostly the UI.
- **Things the WebView couldn't do.** Glass cards blur the windows behind them (a page can't reach outside its window, and Windows' blur ignored the card-shaped region); popups draw the system blur under their own rounded corners instead of DWM's 0/4/8 px; text fields in the never-focused sidebar take and hand back the keyboard cleanly.
- **Better widgets.** A widget is one TSX file that Vijver compiles itself and runs sandboxed in its card, using Vijver's own components and theme tokens, instead of an HTML page in an iframe talking through a message SDK.

Left behind with Tauri: HTML-only third-party widgets (they need a TSX version) and `user.css` (there's no CSS to add it to).

The details of the native port, part by part with what was checked and measured, are in [rust-experiment.md](rust-experiment.md). The Tauri app itself is in the git history: up to commit `b7446d9` on `feature/rust-experiment`, and on `main` until this branch is merged.
