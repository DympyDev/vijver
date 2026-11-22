# Port log: how Vijver started as a Windows port of Pond

> **Historical record.** Vijver began as a port of Butterfly Pond's Quickshell shell (phases 0 to 7 below, November 2026) and has since become a Pond-*inspired* Windows shell. This file keeps the original analysis, the phase-by-phase notes and the Windows lessons learned along the way. Upcoming work lives in [ROADMAP.md](../ROADMAP.md); this log is no longer updated for new features.

Source analysed: `bflycomputer/pond-interface` @ `7825829` (2026-11-20), `shell/` folder (~17k lines QML + Python).
License: **BSD-3-Clause** (© Butterfly Interaction Inc.). Porting is allowed. Keep the copyright notice in `LICENSE`/about screen, and don't use "Butterfly" or "Pond" to brand or endorse this project.

---

## 1. What Pond's shell actually is

A Quickshell (Qt/QML) app on niri (Wayland). `shell.qml` creates these windows **per screen**:

| Window | Role |
|---|---|
| `Sidebar` | Left layer-shell panel, exclusive zone, expanded 156 px / collapsed 48 px card width, 10 px margin |
| `Notifications.ToastWindow` / `CenterWindow` | Toasts + notification center, anchored to the sidebar |
| `Calendar.Window`, `Battery.Window`, `Battery.Notification` | Popups next to the sidebar |
| `PanelDismissWindow` | Catches outside clicks to close popups |
| `Settings.Window` | Settings modal (appearance, display, system, information, manual) |
| `Wallpaper.Window` | Pond draws its own wallpaper (C++ module) |

**Sidebar contents** (`Sidebar.qml`), top stack → bottom stack:
1. `Calendar.Clock`: time/date card; click → calendar popup, battery icon → battery popup
2. `Minimap.Map` (751 lines): **workspace grid with window icons**, focus workspace/window, drag windows between workspaces, "+" opens launcher on that workspace
3. `Media.Player`: MPRIS now-playing with marquee + controls
4. `Notifications.SidebarCard`: count/latest, opens the center
5. `Installs.SidebarCard`: package install progress (fed over IPC)
6. `KeyboardFeedback` / `BrightnessFeedback`: inline OSDs (replace system OSD)
7. `Screenshot.Preview`: last screenshot thumbnail
8. `BottomControls`: Wi-Fi, Sound, Settings, Collapse buttons → slide-out **panels** (`Wifi.Panel`, `Audio.Panel`, `Bluetooth.Panel`)

**Architecture pattern:** every integration is a `State.qml` singleton (data + actions) plus view components. External control goes through `IpcHandler` targets (`sidebar`, `settings`, `volume`, `media`, `brightness`, `installs`), invoked by niri keybinds as `qs -c pond-shell ipc call <target> <fn>`.

**Theming:** `Theme.qml` holds sizing tokens and 5 color schemes (`unthemed`, `daylight`, `hazel`, `wisteria`, `north`), picked from `~/.config/pond-interface/theme.json` (file-watched). Translucent themes blur the wallpaper behind the cards.

**The launcher is NOT part of the shell.** Pond uses **Vicinae** (a separate Raycast-style launcher), bound to `Mod+Space` / `Mod+V` (clipboard). The shell only calls `vicinae open/close`, and the settings app sets a `pond-<theme>` Vicinae theme. So "porting the launcher" means **building our own** in the Vicinae style, themed by the same tokens.

---

## 2. LeopardWM: the niri stand-in (checked on this machine, v0.3.3)

- Named pipe: `\\.\pipe\leopardwm_allspark_<user>`. CLI: `lwm.exe` / `leopardwm-cli.exe`.
- `lwm subscribe --events workspace,focused_window,layout,workspace_state` gives **NDJSON**, the equivalent of `niri msg -j event-stream`. Sample events:
  - `workspace_changed {monitor, old_index, new_index, name}`
  - `focused_window_changed {hwnd, title, class_name, executable}`
  - `layout_changed {workspace_index, focused_column, columns:[{window_ids, width_px, height_weights, mode}]}`
- `lwm query workspaces` returns a full snapshot (monitors → workspaces (names!) → windows with hwnd/floating/sticky).
- Actions: `workspace N`, `move-to-workspace N`, `toggle-overview`, focus left/right/start/end, etc.
- **Gaps vs niri:** no *focus-window-by-id* and no *move-window-X-to-workspace* (only "focused window"). Workaround: `SetForegroundWindow(hwnd)` (LeopardWM has `track_focus_changes = true`), then `move-to-workspace N`. Worth a feature request upstream later; drag-and-drop in the minimap depends on it.
- Workspaces are fixed 1–9 per monitor (names from config: Main / Client / Personal). Pond's minimap shows a dynamic grid, so we show non-empty + named + active workspaces.

---

## 3. Integration map: Pond (Linux) → Windows

| Pond feature | Linux source | Windows source | Effort | Phase |
|---|---|---|---|---|
| Workspaces minimap | niri event-stream + socket | LeopardWM subscribe/pipe + `lwm` actions | M | 2 |
| Window icons in minimap | `.desktop` entries | hwnd → `WM_GETICON` / exe icon (`SHGetFileInfo`); UWP via AUMID → package logo | M | 2 |
| Clock + calendar popup | — | pure frontend | S | 2 |
| Media player | MPRIS | WinRT `GlobalSystemMediaTransportControlsSessionManager` (metadata, thumbnail, timeline, controls) | S–M | 2 |
| Audio panel + volume | PipeWire / `pactl` | Core Audio: `IMMDeviceEnumerator`, `IAudioEndpointVolume` (+callbacks), per-app `IAudioSessionManager2`; default-device switch via undocumented `IPolicyConfig` (as EarTrumpet/SoundSwitch do) | M | 3 |
| Wi-Fi panel | NetworkManager | Native WLAN API (`WlanGetAvailableNetworkList`, `WlanConnect` w/ profile XML). **Win11 24H2+: SSID scans need Location permission.** Enterprise/802.1X → deep-link `ms-settings:network-wifi` | M–L | 3 |
| Bluetooth panel | BlueZ (`actions.py`) | WinRT `Windows.Devices.Bluetooth` + `DeviceInformation` pairing, `Windows.Devices.Radios` toggle. Connecting classic audio devices is limited → fallback to `ms-settings:bluetooth` | M–L | 3 |
| Battery + power profiles | UPower | `GetSystemPowerStatus` / WinRT `Battery`; power mode via `PowerSetActiveOverlayScheme` (Efficiency / Balanced / Performance) | S–M | 3 |
| Notifications (card, center, toasts) | Acts as notification **server** | WinRT `UserNotificationListener`: **read-only mirror, needs package identity** (sparse MSIX + self-signed cert) and user consent. Windows still shows its own toasts unless Focus/DND is on (verify the listener still receives them) | **L, biggest risk** | 5 |
| Volume/brightness/keyboard OSD | Pond replaces OSD | Listen via Core Audio callbacks, WMI `WmiMonitorBrightness` (internal) / DDC-CI `dxva2` (external), input-language change. The native Windows OSD can't be cleanly suppressed | M | 5 |
| Launcher (Vicinae) | separate app | Own launcher: Start Menu `.lnk` + `shell:AppsFolder`/`PackageManager` for Store apps, fuzzy (`nucleo`), icons, calculator; later files (Windows Search / Everything) | M–L | 4 |
| Installs card | IPC from Pond's `pm` | winget (`Microsoft.WinGet.Client` COM or parse CLI) | M | 7 |
| Updates badge | `pm -a` | `winget upgrade` + Windows Update Agent COM (`IUpdateSearcher`) | M | 7 |
| Screenshot preview | Pond.Screenshot C++ | Watch `Pictures\Screenshots` + clipboard listener | S | 7 |
| Settings window | 5 pages | Keep **Appearance** (theme, sidebar layout) + About. Everything else deep-links to `ms-settings:` | S–M | 6 |
| Wallpaper, lockscreen, idle, logind, tray | Pond-owned | **Skip.** Windows handles these. (Hosting tray icons needs us to *be* the taskbar, so not worth it) | — | — |

---

## 4. Windows-specific mechanics (the non-obvious parts)

1. **Reserving the left edge.** Register the sidebar as an **AppBar** (`SHAppBarMessage` `ABM_NEW`/`ABM_SETPOS`, left edge) so the monitor work area shrinks, the Windows version of the layer-shell exclusive zone. *Verify LeopardWM tiles inside the work area*; fallback: set LeopardWM `outer_gap_left` to the sidebar width. LeopardWM must also **not tile the sidebar** (tool-window style `WS_EX_TOOLWINDOW` + a window rule if needed).
2. **Collapse animation vs. reserved width.** Pond animates card width but snaps the exclusive zone. Same here: animate in CSS, update the AppBar rect once at the end (LeopardWM re-layouts once).
3. **Translucency.** DWM acrylic/mica applies to the whole window rectangle, but Pond's cards are separate rounded shapes with gaps. Trick: behind the reserved strip there is *always the wallpaper*, so read it (`IDesktopWallpaper`) and render it blurred **inside the webview** behind each card (crisp corners, transparent gaps, no DWM hacks). Flyout windows that float over apps use real Acrylic (`window-vibrancy`) + `DWMWA_WINDOW_CORNER_PREFERENCE`.
4. **Window set (mirrors Pond).** Per monitor: `sidebar`. Shared: `flyout` (Wi-Fi/Audio/Bluetooth/Calendar/Battery/Notification center), `toast`, `launcher`, `settings`. Create all at startup and keep them **hidden-but-warm**: WebView2 cold start is ~200–400 ms, which is too slow for a launcher.
5. **Click-through.** WebView2 can't do per-pixel input masks like Pond's `Region`. So: size the sidebar window to the strip; panels live in separate windows; outside-click dismissal via focus loss (`WM_ACTIVATE`) instead of `PanelDismissWindow`.
6. **Hotkeys.** `Win+Space` is reserved by Windows (input switcher), so the launcher uses **Alt+Space** (decided, see §7), configurable. LeopardWM already uses `Ctrl+Alt+Space` for overview.
7. **IPC like `qs ipc call`.** `vijver.exe ipc <target> <fn> [args]` forwarded through `tauri-plugin-single-instance`. Lets LeopardWM/AutoHotkey/Stream Deck drive it exactly like niri binds drive Pond.
8. **Taskbar.** Pond has none. Decision: the Windows taskbar is set to **auto-hide** (by the user, in Windows settings), so tray icons stay reachable at the bottom edge.
9. **Multi-monitor / DPI.** One sidebar per monitor (Pond's `Variants { model: screens }`), per-monitor DPI aware. LeopardWM identifies monitors by `\\.\DISPLAYn` / monitor id, so map those to Tauri monitors.

---

## 5. Stack

- **Tauri 2** + **Svelte 5** (runes) + **Vite**, multi-page (one HTML entry per window type; no SvelteKit routing needed). pnpm.
- Rust: `windows` crate (Win32 + WinRT), `tokio`, `serde`, `notify` (config/theme watch), `nucleo` (fuzzy), `toml`, `window-vibrancy`.
- Tauri plugins: `single-instance`, `autostart`, `global-shortcut`, `log`.
- Toolchain on this machine: Rust 1.100, Node 24, pnpm installed. Bun not installed (not needed).
- Cost to accept: ~5 WebView2 windows ≈ 150–250 MB RAM. Native alternatives (Slint, WinUI 3) were weighed. Web tech wins for theming, user CSS and future widgets, which you said you want.

### Repo layout

```
vijver/
  src-tauri/src/
    main.rs, lib.rs          app setup, window creation, ipc CLI
    shell/                   appbar.rs, windows.rs, hotkeys.rs, wallpaper.rs
    services/                one module per integration (see pattern below)
      wm_leopard.rs  media.rs  audio.rs  wifi.rs  bluetooth.rs
      power.rs  notifications.rs  brightness.rs  apps.rs (launcher index)
    config.rs                vijver.toml + themes/*.json, file-watched
  src/
    windows/                 sidebar/, flyout/, launcher/, toast/, settings/  (entries)
    lib/theme/               tokens.css (CSS vars), themes/*.json (ported 5 schemes)
    lib/services/            one Svelte store per Rust service
    lib/cards/               Clock, Minimap, Media, Notifications, Installs
    lib/panels/              Wifi, Audio, Bluetooth, Calendar, Battery
    lib/ui/                  Card, Toggle, Slider, IconButton… (port of shell/*.qml primitives)
  docs/PLAN.md
```

### Service pattern (port of Pond's `State.qml` singletons)

- Rust service owns state, emits `service://<name>` with a **full serde snapshot** on change, exposes Tauri commands (`audio_set_volume`, `wifi_connect`, …).
- Svelte store per service: `invoke('<name>_get')` on mount + listen for the event. Views stay dumb.
- All services are behind a trait, so a `mock` impl can drive the UI in a browser during design work.

### Configurability (designed in now, built later)

- `%APPDATA%\vijver\config.toml`: `[sidebar] cards = ["clock","workspaces","media","notifications","installs"]`, collapsed default, hotkeys, launcher options.
- Themes = JSON token files → CSS variables (ship the 5 Pond schemes; users drop new files in `themes/`), plus optional `user.css`.
- Cards resolve through a **registry**: `name → Svelte component`. Widgets later = new registry entries (first built-in, later external ES modules / web components loaded from a widgets folder).

---

## 6. Build phases

**Phase 0: Spikes (de-risk first, throwaway code). DONE, see §6b.**
- a. Tauri transparent, undecorated window registered as a left AppBar. Does LeopardWM respect the work area and leave the window alone? DPI ok?
- b. Rust reads `lwm subscribe` (child process first, named pipe later) → model; focus-by-hwnd via `SetForegroundWindow` behaves with LeopardWM.
- c. `UserNotificationListener` with sparse-package identity. **Go/no-go for notifications.**
- d. Wallpaper-blur-in-webview trick looks right.

**Phase 1: Skeleton. DONE (2026-11-21).** Scaffold, service pattern + mock, theme tokens (port 5 schemes + `Theme.qml` sizes), sidebar layout with Pond's collapse animation (`collapseWidth` ramp 0–0.56, `collapseHeight` 0.56–1), config watch, single-instance IPC, autostart.
- Verified live: AppBar with pinned styles (tool-window / no-activate / topmost survive tao's `show()` via `WM_STYLECHANGING`), not tiled by LeopardWM, clicks don't steal focus; collapse via button and `vijver ipc sidebar collapse` (strip stays wide during the animation, shrinks on settle; LeopardWM re-centres); theme switch via IPC (comments in config.toml preserved); live reload of `config.toml` and `user.css` (user.css overrides tokens).
- Themes are generated from Pond's QML by `tools/port-themes.mjs` (evaluates the `Qt.alpha/rgba/tint` bindings with QML inheritance semantics; 98 tokens each).
- Leftovers: sidebar per monitor at startup only (no hot-plug yet); wallpaper fit modes other than Fill.
- **Memory (release, one sidebar):** 249 MB private: `vijver.exe` 7 MB, six WebView2 processes 242 MB (dev mode: ~320–345 MB). Above the §5 estimate, which was meant for *all* windows. Extra windows share WebView2's browser/GPU processes and add a renderer each, so measure again when the flyout and launcher land (Phases 3–4). Levers if needed: `ICoreWebView2_19::MemoryUsageTargetLevel = Low` for hidden windows; WebView2 browser args (e.g. disable unused features); keep hidden windows few.
- Release binary: 5.6 MB (`pnpm tauri build --no-bundle`).

**Phase 2: Core cards. DONE (2026-11-21).** Clock + calendar popup, workspaces minimap (LeopardWM), media player, bottom controls.
- Rust services: `leopard` (snapshot + `subscribe`, column order from `layout_changed` seeded by LeopardWM's `workspace-state.json`, per-workspace last-focused window), `icons` (AUMID → `shell:AppsFolder`, else exe; STA worker; PNG data URLs, cached; handles UWP frames and PWAs), `media` (GSMTC, event-driven + 5 s safety poll, art fetched by key), `power` (battery for the clock).
- Shared `popup` window: one activatable window that moves beside the calling sidebar, DWM acrylic + 8 px DWM rounded corners (Pond uses 16 px; DWM can't round larger with antialiasing), closes on blur/Escape. Phase 3 panels reuse it.
- Verified live: real app icons in the minimap; carousel keeps the focused window in view; workspace numbers in the gutter on hover; clicking an icon focuses that window even though the sidebar never activates; calendar opens/pages/closes and returns focus; collapsed layout (stacked clock + battery glyph, active workspace's windows listed vertically, app-tinted dots on others).
- Media card verified only against the browser mock (layout, marquee, hover controls): no media session was active during testing. **Check with real playback.**
- Deliberate deviations: clock follows the system 12/24 h setting; calendar month/weekday names follow the system language; the minimap shows LeopardWM's used workspaces + one spare row (niri has dynamic workspaces, LeopardWM a fixed 9).
- Not ported yet: minimap drag-and-drop (added after Phase 7 for windows; reordering workspaces still needs LeopardWM support); "+" only switches workspace until the launcher exists (Phase 4); battery click (popup) is Phase 3.
- Memory (dev): sidebar + popup 347 MB, about +25–30 MB for the second window.

**Phase 3: Panels. DONE (2026-11-21), partly unverified (see below).** Audio → Battery/power mode → Wi-Fi → Bluetooth.
- Rust services: `audio` (Core Audio: devices, default, volume/mute, IMMNotificationClient + IAudioEndpointVolumeCallback for live updates; default switch via undocumented IPolicyConfig), `power` (+ WinRT battery report for rate and time estimates; power mode = Windows overlay scheme via powrprof, resolved at runtime because the SDK import lib lacks it), `wifi` (wlanapi thread: scan/list/connect/disconnect/forget, temporary profile deleted after a failed join, ACM notifications; radio via Windows.Devices.Radios; internet/wired via NetworkInformation; `locationBlocked` for 24H2+), `bluetooth` (WinRT: paired classic + LE with live status, dual-mode duplicates merged, DeviceWatcher discovery, custom pairing with PIN confirmation, unpair, radio).
- Panels live in the shared popup window. Wi-Fi/Sound/Bluetooth are anchored to the bottom like Pond, calendar/battery to the top. The popup remembers the previously focused window and gives focus back on close.
- Pond controls ported: rolling-ball Toggle, Slider (inline value + bubble, muted look), password Field.
- IPC added: `panel <name>`, `volume increase|decrease|muteOutput|muteInput` (5% steps, like Pond), `media playPause|next|previous`.
- **Verified live:** each panel opens from its button and closes with Escape, and focus returns to the app; audio panel with the real device and live volume updates (IPC step 40→45→40); Wi-Fi list with real networks, signal, lock, Disconnect; Bluetooth paired list (phone, mouse), deduplicated; battery popup with real level, rate, time to full and power mode.
- **Not verified (would disrupt the machine or needs hardware):** joining/disconnecting/forgetting Wi-Fi, Wi-Fi/Bluetooth radio toggles, power-mode switching, Bluetooth pairing + PIN flow, switching the default audio device (only one output present), location-blocked state.
- Deviations: no floating close button (Pond's hangs outside the panel; an acrylic window can't have that notch, so Escape/click-away/the button close it); the Settings button opens Bluetooth until the Settings window exists (Phase 6); connecting/disconnecting a paired *classic* Bluetooth device opens Windows Settings (no public API; the known workaround toggles driver services and could disturb a real headset); enterprise Wi-Fi and "Add a network" go to Windows Settings; no page-slide animation between panel pages yet.
- Bug fixed during testing: hiding the popup through Win32 behind tao's back made every later `show()` a no-op (focused but invisible).

**Phase 4: Launcher. DONE (2026-11-21).** App index + icons, fuzzy search, keyboard nav, hotkey, minimap "+" → switch workspace then open launcher, calculator.
- Rust: `apps` (indexes `shell:AppsFolder`, the Start menu's own list: Win32, Store/UWP and PWAs, ~170 apps in 0.6–1 s on an STA worker, re-indexed when opened after 30 s; launches through the same folder; history in `launcher-history.json`; system actions lock/sleep/restart/shut down/sign out). Icons pre-rendered in the background after indexing. `shell/launcher.rs`: warm hidden window, Alt+Space via tauri-plugin-global-shortcut (re-registered when `launcher.hotkey` changes), centred in the work area of the monitor you're working on, focus handed back on dismiss (not after launching). `shell/floating.rs` now holds the shared popup/launcher window setup.
- Frontend: fzf-style scorer (prefix, word prefix, initials incl. camel humps, substring, subsequence) + frecency; sections Recent / Applications / Commands, or Calculator / Results / Web while typing; calculator (operators, functions, Dutch decimal comma, result in your locale, Enter copies); commands (session actions with a second-Enter confirm for restart/shut down/sign out, theme switching, toggle sidebar, open config, Windows Settings); web search fallback (`launcher.search_url`).
- IPC: `vijver ipc launcher toggle|show|hide`.
- Verified live: Alt+Space opens focused; calculator `12*3,5` = 42; fuzzy `term` → Terminal first; Enter on "Rekenmachine" launched Calculator in front and recorded history; Escape returns focus to the previous app; minimap "+" on the spare row switched to workspace 4 and opened the launcher.
- Not done (Vicinae has these): file search, clipboard history (Windows has Win+V), extensions, an action panel (⌘K) per item.
- Memory (dev): sidebar + popup + launcher 441 MB private, about +95 MB for the launcher's renderer. Measure a release build and trim in Phase 6 (e.g. `MemoryUsageTargetLevel = Low` for hidden windows).

**Phase 5: Notifications + feedback. DONE (2026-11-21).** Sidebar card, center, toasts; volume/brightness/keyboard feedback.
- Identity: `src-tauri/app.manifest` (embedded by build.rs, Tauri's Common Controls dependency kept) carries the `<msix>` element; `src-tauri/package/AppxManifest.xml` is the sparse package (`userNotificationListener`, `runFullTrust`, `unvirtualizedResources`, mediumIL/win32App); `pnpm identity [-Release|-Remove]` registers it unsigned against `target\debug` or `target\release` (Developer Mode). Without the registration the exe runs normally and notifications report `no-identity`. Config and WebView2 data stay where they were.
- Rust: `services/notifications.rs` mirrors the Action Center through `UserNotificationListener` (change events, no polling); newest first; Windows keeps the history, dismissing in Vijver removes it there too; arrivals newer than 60 s become Pond's transient for 8 s on the monitor that has focus (none over a fullscreen app or while the center is open). Sender icons: Start-menu icon by AUMID, else a Start-menu app with the sender's display name, else the package logo or the `IconUri` the sender registered. Activating focuses the sender's window (matched by AUMID or the shortcut's target exe via the LeopardWM model) or launches it, then dismisses; a toast's own click action can't be invoked from a listener. Notification text is never logged. `shell/toast.rs` (collapsed sidebar's arrival card, never activated), `shell/osd.rs` (`feedback` state + click-through OSD window), `services/brightness.rs` (WMI level + change events, built-in display only), `services/keyboard.rs` (samples the foreground layout every 250 ms, only with 2+ layouts), audio change events carry Vijver's own context GUID so only outside changes (keys, IPC, other apps) flash feedback.
- Frontend: NotificationsCard (bell, count, five latest senders; inline preview while expanded), NotificationCenter popup (single card, or header + Clear all + list up to 647 px; centred on the card), Toast and Osd windows, compact Sound slider revealed on hover or volume change (Pond's 48 → 80 px controls), brightness dots above the controls, keyboard layout card at the end of the top stack.
- Config: `[notifications] toasts`, `[feedback] enabled`. IPC: `panel notifications`, `notifications clear`.
- Verified live: 25 Action Center notifications mirrored with icons; center opens on the card, hover shows dismiss; a test toast previewed inline (expanded) and as a toast window (collapsed) without taking focus, expired after 8 s, dismissed from both (removed from the Action Center); activating a Terminal-sent test notification focused the existing Terminal window; volume feedback inline (expanded) and beside the collapsed controls; brightness feedback inline and centred at the bottom (collapsed).
- Not verified: keyboard-layout feedback (this machine has one layout); whether the listener keeps receiving while Do Not Disturb hides Windows' own banners; release build with identity.
- Deviations: Windows still shows its own banners and volume/brightness flyout (turn banners off per app or use DND); the close button sits inside the card; a notification's own click action (reply, open a specific chat) isn't available, so activating focuses the app.
- Memory (dev): 5 windows 481 MB private (+40 MB for toast and OSD).

**Phase 6: Configurability. DONE (2026-11-22).** Card order/visibility, theme files + user CSS, Appearance settings window.
- Settings (Pond's settings/Window.qml): the sidebar's Settings button (or `vijver ipc settings toggle|open [page]`) opens a full-monitor overlay on that monitor: dim + acrylic blur behind it, Appearance / Bluetooth / System / Information cards and the Lock / Sleep / Restart / Power off buttons revealed in Pond's shuffled stagger, the power-mode selector on the right edge. Pages are a centred 580 px modal with Pond's floating back button; Escape goes back, then closes; clicking the dim or switching away closes. Session buttons close the overlay first, then act (Pond behaviour: no confirmation).
- Appearance: Pond's five theme discs (hover preview label), extra themes from the themes folder, screen brightness slider (WMI `WmiSetBrightness`; Vijver's own changes don't flash the indicator), sidebar cards (show/hide, reorder, expanded at start), Wallpaper and Display link to Windows Settings. System: start with Windows, launcher shortcut, web search, notification toasts and access, the indicators, links to Windows Settings (mouse, keyboard language, lock screen, power and sleep, date and time), open config.toml. Information: OS, host, board, CPU, GPU, memory, disk (WMI + Win32) and credits. Pond's wallpaper picker, display arrangement, idle/lock and manual pages are left to Windows.
- Rust: `shell/settings.rs` (warm hidden window since the post-Phase-7 fixes; it was created on open at first), `config::config_set` (whitelisted keys, written with toml_edit so comments stay; missing tables are added), `services/wmi.rs` (shared WMI helpers), `services/sysinfo.rs`, `brightness_set`.
- Two Windows lessons: a webview must not be built inside a *sync* Tauri command (those run on the main thread; WebView2 creation deadlocks), and a window subclass can only be installed from the window's own thread (the style pin silently failed from a worker, tao's `show()` restored `WS_EX_APPWINDOW`, and LeopardWM tiled the overlay).
- Memory: hidden popup/launcher/toast/OSD windows set WebView2 `MemoryUsageTargetLevel = Low` (Normal while shown); the settings window is warm too (see the fixes below). Dev: 475 MB private with 5 windows (was 481 MB), working set 855 MB (was 960 MB). Release: 410–480 MB private; the GPU process is the largest (154 MB), WebView2 browser 60 MB, each renderer only 23–39 MB, so trimming hidden renderers saves little. Further savings would need fewer windows (e.g. toast + OSD in one) or less GPU compositing; not worth it yet. Release exe 6.7 MB.
- Verified live: overlay, blur and stagger; Appearance page; moving a sidebar card (config.toml updated, comments kept, sidebar reflowed; put back); brightness slider (set 70%, restored 80%); Information values; System page toggles write config; Escape back/close; focus returns.
- Not verified by me: the session buttons (lock/sleep/restart/power off: left for the user), the Windows Settings links from the new pages (same `open_settings` as Phase 3), editing the hotkey/search URL from the System page.

**Phase 7: Extras. DONE (2026-11-22).** winget installs/updates, screenshot preview, LeopardWM upstream requests (focus-by-hwnd, move-window-by-hwnd).
- Installs card (Pond installs/SidebarCard.qml): one row per job with a progress ring, check or "!"; finished rows dismiss on hover and leave by themselves after 30 s; an installed app opens from its name (matched to the Start menu by name). Fed by Vijver's winget upgrades and by `vijver ipc installs update <id> <name> <status> <percent> [message]` (Pond's IPC shape), so scripts can report their own installs.
- Updates (Pond updates/Badge.qml) at the bottom of the settings overlay: `winget upgrade` parsed by the header's column positions (localised headers, CRLF lines, spinner redraws), checked a minute after start and every 12 h (`vijver ipc updates check|start`); "N updates available" upgrades each package in turn with `winget upgrade --id … --exact --silent`, one Installs row each with download progress; then "Update complete" or, when Windows Update's RebootRequired key exists, "Restart recommended" (click restarts, like Pond).
- Screenshot preview (Pond screenshot/Preview.qml) above the bottom controls on the focused monitor for 30 s: watches the Screenshots known folder (Snipping Tool / Win+PrtScn auto-save), thumbnail from the shell's thumbnailer, "Copy'd" tag (Snipping Tool already copied it), hover dismiss and copy (PNG + DIB on the clipboard); clicking the image opens it. Pond's drag-out isn't ported.
- LeopardWM requests drafted in [leopardwm-requests.md](leopardwm-requests.md) (focus-window by HWND, move-window-to-workspace by HWND, stable ids, workspace reordering). Not filed.
- Verified live: IPC jobs (icon, progress ring, unknown ring, check, "!", hover dismiss); the badge found the same 16 upgrades `winget upgrade` lists; a test image in the Screenshots folder showed the preview with "Copy'd", hover buttons, and dismiss (test file deleted afterwards). A bug found this way: winget's CRLF line ends made every line look empty to the parser (unit tests now cover it).
- Not verified: actually running the upgrades (changes your installed apps; left to you), screenshot copy (would overwrite your clipboard), "Restart recommended".

**Fixes after the first full test (2026-11-22).**
- Collapsed clock card: the battery glyph is its own button again (it opened the calendar) and draws Pond's 5x10 bolt beside the outline instead of stretching it over the glyph.
- Settings overlay: a warm hidden window (created at startup on the main thread, trimmed while hidden) instead of a fresh webview per open, so the cards appear with the blur instead of after a cold start (fully revealed within ~250 ms).
- Sidebar strip is transparent like Pond's, so LeopardWM columns scroll in behind it and show around the cards; the sharp wallpaper copy that used to hide them is gone. The gap between the top and bottom card stacks is click-through too (Pond's input mask), via a window region the sidebar keeps in sync with its stacks (`sidebar_input_region`).
- Updates: the batch runs in an elevated helper (`vijver.exe update-worker`, started with "runas": one UAC prompt) that reports per-package progress through a JSON-lines file, because machine-wide installers failed from the normal process. Declining the prompt puts the badge back to "available".
- Closing Settings opened the focused app's menu bar: focus was handed back from a timer thread after hiding, Windows refused, and `win::foreground` fell back to its synthetic Alt tap. Focus now goes back from the window's own thread before it hides (Settings, popup, launcher), and `win::foreground` tries `AttachThreadInput` before ever tapping Alt.
- Minimap drag-and-drop (Pond minimap/DragSession.qml): drag a window icon to another slot or workspace row (expanded sidebar). A lifted icon follows the pointer, the row under it highlights and opens a gap, and a dashed or tinted circle marks the drop slot; a plain click still focuses. On drop, `wm_move_window` focuses the window, runs `lwm move-to-workspace N` if needed, steps its column into place with `lwm move left/right`, then gives focus back. LeopardWM 0.3.3 can only move the focused window, so focus visibly hops during the move, and there's no live preview like Pond's overview. Reordering whole workspaces isn't possible yet (see leopardwm-requests.md). Verified: a window moved between workspaces 2 and 3 and back, and reordered within workspace 1 and back (checked against LeopardWM's saved state).
- Alt+Enter opening Windows Terminal fullscreen: not reproduced through the launcher (Enter and Alt+Enter both open it tiled). Alt+Enter is Windows Terminal's own fullscreen shortcut, and nothing found (LeopardWM, PowerToys, Vijver) binds it to launching a terminal.

---

## 6b. Phase 0 results (2026-11-21): all four spikes pass

Code was in `spikes/` (removed during the post-port cleanup; see git history). Machine: 2880×1800 at 150%, LeopardWM 0.3.3, Windows 26H2 build 26300.

**A: AppBar sidebar: PASS, with three required tweaks.**
- `ABM_NEW` + `ABM_SETPOS` (left edge) shrinks the work area as expected: 166 logical → 249 physical px, collapsed 58 → 87 px.
- **LeopardWM respects the work area** and re-layouts live on change: the centred column sits exactly in the middle of the work area, before and after collapse. No `outer_gap_left` workaround needed.
- Killing the process without `ABM_REMOVE` does **not** leak the reservation; Explorer drops it with the window.
- Tweak 1, **tool-window style:** tao's `show()` re-applies its own extended styles, wiping `WS_EX_TOOLWINDOW` (and adding `WS_EX_APPWINDOW`), so LeopardWM tiled the sidebar as a column. Fix: set `WS_EX_TOOLWINDOW` after creation and show via `ShowWindow(SW_SHOWNOACTIVATE)` ourselves, never `window.show()`. Belt and braces for the real app: LeopardWM supports `[[window_rules]] match_executable = "vijver.exe"`, `action = "ignore"`.
- Tweak 2, **topmost:** in a scrolling layout, neighbour columns peek in *behind* the strip, and clicking one would cover the sidebar. The sidebar must be `HWND_TOPMOST` (drop it on `ABN_FULLSCREENAPP`, which needs a window-proc subclass for the AppBar callback message).
- Tweak 3, **no activation:** clicking the sidebar activates it and steals focus from the app. The real app needs `WS_EX_NOACTIVATE` on the sidebar. Anything needing keyboard input (Wi-Fi password, launcher) lives in separate activatable windows, which matches the planned window set.

**B: LeopardWM bridge: PASS.**
- `lwm query workspaces` snapshot + `lwm subscribe --events workspace,focused_window,layout,workspace_state` (child process, NDJSON) is enough to drive a live minimap. Window title/exe for non-focused windows come from Win32 (`GetWindowTextW`, `QueryFullProcessImageNameW`).
- **Focus-by-hwnd works without LeopardWM support:** `SetForegroundWindow(hwnd)` from the sidebar's click handler is allowed, and LeopardWM follows (scrolls to the column and marks it focused). Cross-workspace: `lwm workspace N` first, then foreground.
- Minimap needs real icons: initials are ambiguous (two "C" tiles). Icon extraction is Phase 2 work, as planned.

**C: Notifications: PASS (go).**
- Sparse package (`AllowExternalContent`, `userNotificationListener` capability) + exe manifest `<msix>` element, registered **unsigned** as loose files with `Add-AppxPackage -Register … -ExternalLocation` (Developer Mode). That's enough for package identity during development. A signed sparse MSIX is only needed for distribution / non-dev-mode machines.
- Access status was **Allowed** without a prompt (system-wide "let apps access notifications" is on).
- `GetNotificationsAsync(Toast)` reads the whole Action Center (app display name + toast text).
- **`NotificationChanged` works for this Win32 process**: Added and Removed events arrive within milliseconds. No polling needed.
- Still open: whether the listener keeps receiving while Do Not Disturb hides Windows' own toasts (to avoid double toasts); `RemoveNotification` (dismiss from our UI); a notification's click action **can't** be invoked through the listener, so clicking one in Vijver can only focus or launch the source app.
- Privacy: the Action Center holds private message content, so logs must never print notification text (the spike redacts by default).

**D: Wallpaper backdrop: PASS.**
- `SPI_GETDESKWALLPAPER` → bytes → canvas: blurred copy (quarter-res) behind cards, sharp copy (device-res) across the whole strip, both with `background-attachment: fixed` at monitor size. Strip pixels match the wallpaper exactly (sampled), so the strip reads as bare desktop and hides peeking columns.
- Still to handle in the real app: wallpaper fit modes other than Fill, slideshow/Spotlight changes (`WM_SETTINGCHANGE`/`SPI_SETDESKWALLPAPER`), per-monitor wallpapers (`IDesktopWallpaper`).

**Toolchain:** VS Build Tools 2026 (VCTools + Windows SDK) installed for MSVC linking.

## 7. Decisions (settled 2026-11-21)

1. **Launcher hotkey: Alt+Space** (global shortcut via `tauri-plugin-global-shortcut`), overridable in `vijver.toml`. No keyboard hook.
2. **Windows taskbar: auto-hide.** The user turns on taskbar auto-hide in Windows settings; Vijver doesn't change that system setting itself. The AppBar logic must cope with an auto-hide taskbar at the bottom: reserve only the left edge and leave the bottom alone.
3. **Notifications: yes, spike it in Phase 0.** If `UserNotificationListener` works, Vijver ships with package identity (sparse MSIX + self-signed dev cert). That packaging step becomes part of the dev/build scripts.
4. **Fonts:** bundle Onest + IBM Plex Mono (OFL). Titles use a **free OFL serif substitute** for "Pond Gramercy" (pick in Phase 1; candidates: Instrument Serif, Newsreader, Fraunces), exposed as a `--font-title` theme token.
5. **Project name: Vijver** (default; not explicitly confirmed).
