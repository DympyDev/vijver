# Rust experiment: Vijver on NSH

> **History.** This is the log of the native port as it happened. It succeeded: the native app reached feature parity
> on 2026-11-28, became the daily driver, and the Tauri app was removed ([history.md](history.md)). "The Tauri app"
> below refers to that earlier version, which is in the git history; paths into `src-tauri/` and `src/` no longer
> exist, and `examples/native-widgets` is now `examples/widgets`.

Branch `feature/rust-experiment`, started 2026-11-27. The question: what would a fully native Rust Vijver be like —
faster and lighter than Tauri + WebView2, and would it change how third-party widgets work for the better? The
prototype is in [`native/`](../app/README.md) (now `app/`); the Tauri app is untouched.

## The pick: NSH

[NSH](https://nsh.dev) (Longbridge, Apache-2.0, v0.7.2, pre-1.0, very active) is a Rust UI framework with a real
Windows backend: Win32 windows drawn with Direct2D, text with DirectWrite, Taffy layout, a signals-based reactive
core. It was chosen over Slint, GPUI and iced because it covers both halves of the question:

- **The shell**: its window model is close to a desktop shell's: `popup` / `overlay` kinds, `transparent`,
  `level` (floating, above the taskbar), no taskbar button, `pointerEvents: "box-none"` (clicks pass through
  everything that isn't a view — the sidebar's card-shaped window region, for free), Mica/Acrylic backdrops, a
  per-view system backdrop blur, displays as a reactive list, tray, global shortcuts.
- **Widgets**: it runs TSX in sandboxed QuickJS VMs with limits and capability grants enforced in Rust, and a Rust
  app can expose its own components to that TSX with generated types. That is exactly "steer widgets into using our
  solution".

## What was built

| | |
|---|---|
| Sidebar | One transparent, click-through, topmost AppBar per display (both screens), DPI-correct, card stacks from `config.toml` (`cards`, `bottom`, `hide_collapsed`), collapse with Pond's two-stage motion |
| Theme | Same theme files and `config.toml` `theme`; semantic tokens become one typed `Theme` signal; live switching; a light and a dark theme following Windows' app mode (`[appearance]`, services/appmode.rs); bundled fonts (Onest, Advent Pro, Instrument Serif) |
| Cards | Clock (with battery bar), Workspaces minimap (live LeopardWM, app icons, focus), Media, System monitor, Notifications (count, senders, inline preview), Shortcuts (pinned apps), Installs, Claude Code, bottom controls (mute, collapse); the rest show "not ported" |
| Popups | One popup beside the sidebar that asked (an NSH `popup` window: takes the focus, closes on Escape or blur, gives the focus back, sizes to its content); the calendar (6-week grid, PageUp / PageDown / Home, names in the Windows display language), opened from the clock; the battery panel (level, charge state, rate and time estimate, charge bar, Eco / Balanced / Performance), opened from the clock's battery strip; the sound panel (Output / Input tabs, Pond's volume slider, the device list), opened from Sound in the bottom controls and anchored to the bottom; the Wi-Fi panel (on/off toggle, networks, join with a password, connecting status, details with Disconnect / Forget), opened from Wi-Fi in the bottom controls, whose icon shows the connection state; the Bluetooth panel (paired devices, nearby and pairing, details, PIN confirmation), opened from Settings' Bluetooth card or IPC; the notification center (the Action Center's notifications, header with Clear all, cards), from the notifications card, centred on it |
| Settings | Pond's overlay: category cards, session buttons, power modes, updates badge; Appearance (themes, brightness), Sidebar (widgets, order, widget settings), System and Information pages; the theme editor (live preview, every semantic and per-element token, NSH's colour picker, undo / redo, contrast warnings and seed colours in `settings/palette.rs`, save / copy / paste / delete) |
| IPC | `vijver-rs ipc sidebar\|panel\|settings\|launcher\|volume\|media\|theme\|installs\|updates\|feedback\|app …` (the Tauri app's syntax) through NSH's single instance |
| Services | leopard, media, power, audio, sysmon, icons, wmi, win, wifi, radios, bluetooth, notifications, apps, clipboard, installs, claude, claude_hooks, procs, brightness, keyboard: **copied from `src-tauri` with only their imports changed** (Bluetooth's async commands became plain functions) |
| Widgets | Third-party TSX widgets (from the installed widgets folder, or `examples/widgets`): compiled in-process and run sandboxed inside their card, themed, using Vijver's own Rust components; HTML-only widgets get a "needs a native version" card |

About 4,100 lines of Rust in `native/src`, of which ~1,700 are the copied services.

## Findings

### 1. The Rust half carries over almost for free

The services publish through one function (`state::publish`). A 60-line `hub.rs` gives it the same signature,
backed by a typed `tokio::watch` channel per state that the UI reads as a signal. Seven services compiled
unchanged after `sed`-ing `use tauri::AppHandle` → `use crate::hub::AppHandle` and dropping `#[tauri::command]`;
their actions become plain function calls instead of IPC. No JSON between the services and the UI any more.

### 2. The UI is the real work, and it's pleasant

Cards are Rust functions with GPUI/Tailwind-like builders bound to signals (`.w(move || px(card_width()))`,
`.bg(tok(|t| t.card_fill))`). The Svelte cards translate nearly line for line; the clock card is about the same
size in Rust as in Svelte. Things that took effort in the WebView are native here: the click-through gaps are one
window attribute, the AppBar is the same Win32 code without fighting tao over window styles.

Rough edges met (all solved or worked around in the prototype):
- Layout properties don't transition natively (paint properties do); the collapse runs as a per-frame progress
  signal, as the Svelte cards already did.
- Reactive ownership: an app-wide signal created inside a row dies with that row; create it under
  `Owner::detached()`.
- NSH keeps its HWNDs private; the sidebars find theirs by a unique title (`win.rs`) for the AppBar.
- Capabilities apply to the shell too: `windows.overlay` must be declared for click-through windows, and image files
  need an `fs` grant (icons are compiled in as `data:` URLs instead).

### 3. Widgets: this is where it changes the most

A widget is a folder with `widget.json` and **one TSX module that exports its component**:

```tsx
import { host, signal, Storage, Text, token, View } from "nsh";
import { StepButton } from "vijver/ui";            // Vijver's own Rust components

export default function Counter() {
  const count = signal(0);
  Storage.getItem("count").then((v) => count.set(Number(v ?? 0)));
  return (
    <View style={{ flexDirection: "row", gap: 6, padding: 12 }}>
      <Text style={{ fontSize: 32, color: token("card-text"), fontFamily: token("font-clock") }}>{String(count())}</Text>
      <StepButton glyph="+" selected onPress={() => count.set(count() + 1)} />
    </View>
  );
}
```

- **No toolchain for authors.** Vijver compiles the module itself with `nsh_bundler::compile_module` (oxc, in
  process): 2–4 ms. Compile errors come back with a code frame. Imports are checked against the UI sets Vijver serves.
- **Our solution by construction.** There is no DOM or CSS to escape to: a widget is built from NSH's views and
  Vijver's `vijver/ui` components, styled with Vijver's tokens (`token("card-text")`, `status-good`, …), which Vijver
  hands every widget as theme overrides and updates live. Theme changes restyle widgets with no work from authors.
- **A real sandbox.** Each widget is an NSH `AppView`: its own QuickJS VM with limits (256 MB heap, 2 s per call,
  200k nodes), release hardening (no `eval`), and only the capabilities its manifest declares (network hosts,
  `openUrl`, host calls), enforced natively. This replaces the iframe sandbox and the consent plumbing of API 2
  with NSH's own model. Storage is per widget (own app id and data folder).
- **Vijver owns the frame.** Because the widget exports a component instead of mounting itself, Vijver mounts it in a
  frame it controls (background now; error and loading states, the collapsed form later).

Limits found:
- NSH draws an embedded view (a child window) opaque, so a widget's card is the card colour over a dark base, not
  glass. On North it's indistinguishable; on very transparent themes it would show.
- Windows `AppView` had no way to render a JS app inside the view: `mount()` opened its own top-level window.
  NSH's GPUI backend has `inline_root`; [`native/patches/nsh-windows-inline-root.patch`](../native/patches/nsh-windows-inline-root.patch)
  adds the same to Windows (7 lines; NSH 0.9 does this itself for embedded views, #4143, so the patch is gone). This should go upstream, with
  [`nsh-windows-widget-focus.patch`](../native/patches/nsh-windows-widget-focus.patch) (a view telling its host
  that a field has the keyboard, for fields in widgets).
- Tailwind classes need NSH's full bundler (rolldown); single-module widgets style with `style={{}}` and `token()`.
- A widget's child window follows its card slot through `measure()` on layout and a 250 ms timer; good enough for a
  prototype, but the collapse animation would want a per-frame follow.

### 4. Popups

The calendar is two files: `popup.rs` (state, placement, the window, ~150 lines) and `popups/calendar.rs`
(about the size of `Calendar.svelte`). Compared with the WebView popup:

- **No size round-trip.** The page no longer measures itself and calls `popup_resize`: the window has
  `sizeToContent`.
- **Real acrylic under the panel's own corners.** `windows_backdrop` draws the system blur under one view's rounded
  box in a transparent window, instead of DWM acrylic over a whole window with DWM's 0 / 4 / 8 px corners. The same
  call fixes the roadmap's "glass cards can't blur the windows behind the sidebar": tried on the cards, the host
  backdrop brush keeps drawing although the sidebar is never focused (see the glass cards item below).
- **Focus by window kind.** `popup` windows take the focus, close on Escape and blur; Vijver only remembers the
  previous foreground window and gives it back when the popup closes by Escape or a second click on the clock.
- **Placement from the real AppBar rect.** NSH reports window moves once they settle, so the popup reads the
  sidebar's rectangle when it opens (it may sit beside another AppBar on that edge).
- **Language.** Date names come from `GetDateFormatEx` in the Windows display language, which is what the
  WebView's `Intl` used (the regional format can differ: here English vs Dutch).

Checked: opening, PageDown (next month, back-to-today button), Escape (closes, focus back to the previous app),
placement beside the strip on a 150 % screen. Not checked: closing by clicking another window, toggling from the
clock with the mouse.

The battery panel (`popups/battery.rs`, about the size of `BatteryPanel.svelte`) reuses the same window and the
power service as it was; it opens from the clock's battery strip (or the level in the collapsed clock). Checked
while charging; its power-mode buttons weren't pressed, as they change the Windows power mode.

The sound panel (`popups/audio.rs`, 147 lines against 143 for `AudioPanel.svelte`) brought two shared pieces:
- **Pond's slider** (`ui::slider`, ~140 lines against `Slider.svelte`'s 185): the value in the handle, the bubble while
  hovering or dragging, the muted look. Dragging uses NSH's touch events, which carry mouse drags too; the Svelte
  version's per-frame coalescing isn't needed, as NSH delivers moves at most once a frame.
- **Bottom-anchored popups**: the control panels hang from the bottom of the strip. The popup opens at the height the
  panel will have (the panel knows it: 114 + 40 per device row) and keeps its bottom edge with `set_bounds` when its
  height changes, where the WebView version resized and moved the window from Rust after every measure.

Checked: it opens at the bottom margin, shows the muted output and the default device. Not checked: dragging the
slider, switching devices and the Input tab (they change the real audio setup), and the bottom edge holding when the
height changes.

The Wi-Fi panel (`popups/wifi.rs`, 448 lines against 369 for `WifiPanel.svelte`, on the Wi-Fi and radio services
copied as they were) is the first with pages and a text field:
- **Pages** are a signal; each page is made when it comes up, so the join page's password field takes the focus
  (`auto_focus`) as it appears. NSH's `input()` gives the masked field, `on_change` and `on_submit` (Enter connects).
- **Pond's toggle** (`ui::toggle`): the knob slides and turns from a dash to a bar with a native 200 ms transition.
- **A pitfall**: NSH's `background()` needs a Tokio context, which event handlers and tasks have but code run while
  a component is built doesn't; calling it there (the first scan) panicked the app root. Short blocking service
  calls now go to a plain thread.
- The bottom controls gained Wi-Fi, its icon Pond's connection state (Wi-Fi, no internet, ethernet, disconnected).

Checked: the networks page on real data (toggle on, the connected network with Disconnect, locks, scrolling),
placement on the bottom margin, the Wi-Fi button selected while open. Not checked: the join, status and details
pages, the toggle, connecting, disconnecting and forgetting (all need clicks and most change the real connection).
A popup opened by the test switch while the user is typing in another app can't take the focus (Windows' foreground
rules), so it doesn't close on blur then; a real click on the sidebar gives it the focus.

The Bluetooth panel (`popups/bluetooth.rs`, 429 lines against 366 for `BluetoothPanel.svelte`) has the paired
devices (device-type icons, connected check, details on hover), Nearby (discovery only while that page shows, pairing
with Pond's two-frame connecting animation), details (Windows settings, Remove device) and the PIN confirmation. Its
service ported with one real change: `bt_set_enabled`, `bt_pair` and `bt_unpair` were async Tauri commands around
`spawn_blocking`; natively they are plain blocking functions the panel runs on a thread.

In Vijver the Bluetooth panel opens from Settings (ported later) or IPC, so this also brought **IPC** (`ipc.rs`):
`vijver-rs ipc sidebar|panel|volume|media|app …` in the Tauri app's syntax, on NSH's single instance
(`AppOptions::single_instance`: a second launch hands its command line over and exits). Two things to know: NSH
hands the arguments over *without* the program's path, and a launch that only forwards must not start the services
(`lwm subscribe` would outlive it), so `main` checks NSH's instance mutex first. It also found a placement bug: the
sidebar's origin was following the window *and* the popup added the strip's offset again, which the test switch hid
by opening before NSH reported the AppBar's move.

Checked: `ipc` with nothing running (refused, exit 1); `ipc panel bluetooth` (opens beside the strip on the bottom
margin, again closes it); `ipc sidebar collapse` / `expand`; an unknown command (logged); `ipc app quit` (exits, its
`lwm` with it); the paired-devices page on real data. Not checked: Nearby, pairing, the PIN page, details and the
toggle (they need clicks and change the real devices).

The notification center (`popups/notifications.rs`, 221 lines against 340 for `NotificationCenter.svelte` and
`NotificationCard.svelte`) mirrors the Action Center through the notifications service, copied with its imports
swapped. That service also reached into Tauri's shell (the open popup, the focused sidebar, toasts); a 50-line
`shell.rs` gives it the same functions, so the file stayed as it was apart from `notifications_activate` (it was async
around `spawn_blocking`, and awaits LeopardWM's focus: now blocking, with a small Tokio runtime for that await). It
also needed the Start-menu index (`services/apps.rs`, the launcher's backend) for crisp sender icons.

**Package identity** is what Windows requires to read notifications. The native exe gets its own sparse package,
`VijverNative` (`native/package`, `native/scripts/identity.ps1`), next to the Tauri app's `Vijver`, and an embedded
`app.manifest` whose `<msix>` element names it (`build.rs`, `embed-manifest`); without the manifest the
registration does nothing, which is the first thing that went wrong. Without identity the center explains what to do.

Checked with self-sent PowerShell toasts (tagged, removed afterwards; real notifications were neither shown nor
touched): identity and access ("mirroring the Action Center"), the header with the count and Clear all, the list's
height cap, a card (sender icon, title, time in the Windows format, message), removals and arrivals while the
center is open (5 → 3 → 4 → 3). Not checked: hover, dismiss, activate and Clear all (they need the mouse, and Clear
all would remove the real notifications too). It opens from the notifications card (below)
and through `ipc panel notifications`.

The notifications card (`cards/notifications.rs`, 252 lines against 199 for `NotificationsCard.svelte`) is Pond's
48 px summary (bell, count, the five latest senders' icons, `[widgets.notifications] app_icons`) plus the inline
preview of a new arrival on the focused screen, which grows the card for the service's 8 s and goes again. It opens
the center centred on itself: the popup gained a third anchor (`Anchor::Center`, kept between the margins, as the
Tauri popup's `center`), alongside top and bottom. Checked with self-sent toasts: the summary row (count and
sender icons, newest at full strength), the preview appearing ("Now") and leaving after 8 s, the collapsed form.
Not checked: opening the center from the card, and the preview's dismiss and click (they need the mouse).

### 5. Performance

Release builds side by side on the same machine (two screens, North theme, 16 cores), measured over the same 60 s
with the sidebar idle, each process tree summed (`Get-Process` of the app and every descendant):

| | Tauri (`src-tauri`, release) | Native (`native`, release) |
|---|---|---|
| Processes | 16 (WebView2: browser, GPU, renderers…) | 3 (the app, `lwm subscribe`, its console host) |
| Working set | 926 MB | 137 MB |
| Private memory | 701 MB | 68 MB |
| CPU, idle sidebar | 27.5 % of one core | 1.3 % of one core |
| Executable | 8.3 MB (+ the system's WebView2) | 35.8 MB (all of NSH, QuickJS, oxc, resvg) |
| Widget compile | — (HTML, served as is) | 2–4 ms per TSX widget |

Not apples to apples: the Tauri app shows more cards (Claude Code, notifications, shortcuts, installs, its own
always-alive popup, launcher, toast and OSD windows) and its system card draws SVG sparklines. Even so, the gap is an
order of magnitude in memory: the native app's whole tree is smaller than one WebView2 renderer. The Tauri CPU figure
looked high for an idle sidebar and is worth a look on main independently of this experiment. The native binary
could shrink a lot (NSH features off, `opt-level = "s"`, no `nsh-bundler` in the shell if widgets were compiled at
install time).

### 6. The launcher

`launcher/` (678 + 311 lines against 706 across `Launcher.svelte`, `fuzzy.ts`, `calc.ts` and `shell/launcher.rs`):
Start-menu apps with fuzzy matching and frecency (the same `launcher-history.json` as the Tauri app), the
calculator (with the decimal comma), lock / sleep / restart / shut down / sign out with a second Enter for the
destructive ones, toggle sidebar, open config, Windows Settings, a command per theme (bundled and the user's; it
writes `theme` into config.toml with `toml_edit`, keeping comments), and web search. The search logic is Rust with
unit tests (`cargo test search`). The hotkey is `[launcher] hotkey` through NSH's global shortcuts; while the Tauri
app ran it held Alt+Space, so the native one opened with `vijver-rs ipc launcher toggle` until the Tauri app was
removed.

Compared with the WebView version: the window is made fresh each time it opens instead of kept warm and hidden (no
visible delay); keys go through NSH's keymap (`When::Always`, so arrows and Enter work while the field has the focus);
the selected row is kept in view with `scroll_to` from the fixed row heights.

Checked on the primary screen (`VIJVER_LAUNCHER_PRIMARY=1`): recents with icons, typing, the calculator, Escape
clearing then closing (focus back to the previous window), the theme search with a user theme, moving and scrolling
the selection, the restart confirmation (one Enter only). Not checked: launching anything, Enter on the calculator
(it would overwrite the clipboard), the hotkey itself.

## Not done

- A successful widget update download (only a failed check was tried).
- `ipc notifications clear` is in (the IPC now takes everything the Tauri app's does) but wasn't run: it
  clears every Windows notification.
- Bluetooth pairing with a real device.
- Opening a Claude Code session only brings the Claude app forward, not that chat, in both apps (the
  same code): the app has no known way to be told which chat to open. Terminal sessions with the hooks
  focus their own terminal.

## Checked by hand (2026-11-28)

On the real desktop, with the mouse: click-through between the cards; the notification center's dismiss
and Clear all; switching Wi-Fi; launching an app from the launcher (Alt+Space); the stopwatch's timer
counting down and pulsing the card in the accent when done; app updates through the updates badge.
Fixed from that round:
- Settings' close button had the page's outline running through it: a view's border draws over its
  children, so the outline is now a layer of its own under the button.
- The bottom controls' glyphs were larger than Pond's and at full strength: now Pond's sizes (Wi-Fi 14 ×
  10.2, sound 14, settings 13.7 × 11.9, collapse 10.2 × 12.3) and 60 % on solid themes until hovered or
  selected, as in the Tauri app.
- Popups (calendar, battery, sound, Wi-Fi, notifications…) didn't close on a click outside: Windows
  refused their activation (the sidebar never has the focus), and a popup without the focus never loses
  it. The popup now takes the focus as the Tauri app's does (`services::win::foreground`); checked: the
  calendar has the focus after a click on the clock and closes when another app takes it.
- The installs card: a long name ran over the state icon (now cut with "…"), and an install without
  progress showed a still, empty ring (in the Tauri app too): now a quarter arc turning in 45° steps, 8 a
  second, only while such an install runs.
- The system monitor was a simpler card than the Tauri one and ignored its settings: now the Tauri card's
  rows (CPU, Memory used / total, GPU when on and available; collapsed, short labels with a value and a
  bar), following `[widgets.system]` live; the rows and values have tests. By choice, unlike the Tauri
  card: one Network row (download and upload together, the Tauri card has a row each) whose split shows in
  a tooltip after the pointer rests on it (NSH's `tooltip`, also on the collapsed "NET"), and the native
  card's own graphs, a bar per sample under each row in its own colour (network to its recent peak, so
  idle traffic still shows), none with `graphs` off. Checked with the real pointer: the tooltip shows
  over the row with live values and leaves with the pointer. (The `gpu` setting is off in this config; with
  it on, the GPU row showed after `ipc config reload`.)
- Not changed: the screenshot card's "Copy'd" badge sits across the card's border, so the same outline may
  cross it for the moment it shows.

Found while removing the Tauri app (writing the widget API down):
- Third-party widgets only ever got their manifest's defaults: what you set in Settings never reached them.
  Now the view starts with `[widgets.<id>]` over the defaults (`host.params.settings`) and hears each change
  (`host.on("settings", …)`), as the Tauri SDK did; checked by setting the Counter's label in config.toml
  and reloading: the running widget showed it at once.
- Since the glass cards' real blur, a widget on a glass theme looked washed out: with backdrop views NSH
  draws the window's own content above its child windows, so the card's tint covered the widget. Its card
  now leaves the fill to the widget while the view shows (the widget paints `card-fill` itself); checked on
  North, expanded (crisp) and collapsed (icon cards still filled).

## Road to replacing the Tauri app

What the Tauri app does that the native one doesn't yet, in the order that matters for using it daily (the
`config.toml` it was built against: clock, workspaces, shortcuts, media, notifications, installs, claude, counter;
system at the bottom).

**Daily use**
- [x] Launcher (Alt+Space: apps with fuzzy search and recents, calculator, session actions, themes, web search);
  checked on the primary screen
- [x] Shortcuts card (pinned apps; `cards/shortcuts.rs`, 171 lines against 157): checked with the pinned apps in one
  row of four; launching and the collapsed column (folded away by `hide_collapsed` here) not checked
- [x] Installs card (`cards/installs.rs`, 138 lines against 170 with the indicator): rows with Pond's progress ring
  (an SVG drawn natively), check, failure and dismiss; checked with jobs fed through `ipc installs update`
- [ ] App updates: the service, `winget upgrade` checks, the elevated `update-worker` and `ipc updates check|start`
  are ported; the worker was checked with an empty plan (it exits without starting a shell), not with a real
  update, which installs software. The updates badge is in Settings now (it showed "8 updates available"); not
  clicked
- [x] Claude Code card (`cards/claude.rs`, 221 lines against 237) and `vijver-rs hook`: checked with the real
  sessions (titles, states, "waiting" count, pulsing dots, collapsed dots); it reads the state files the hooks the
  Tauri app installed keep writing. Not checked: opening a session (a click). Settings' Claude Code widget
  settings install the hooks, point them at `vijver-rs` or remove them (not clicked: it edits Claude's settings).
  Fixed since: the pulsing dot was an endless opacity transition, so the sidebar drew at the display's full
  120 frames a second for as long as a session worked (release build: 12 s of CPU per 20 s, 0.3 s without the
  card). The pulse now moves in 12 steps per 1.4 s cycle, only while a session pulses: 8–9 frames a second
  and 1.2 s of CPU per 20 s with a session working (`pulse_opacity` has a test)
- [x] Toasts beside the collapsed sidebar (`toast.rs`, 93 lines against 123): a window that never takes the focus,
  sized to its card, reusing the center's card; checked with a test toast (placement, no focus taken, gone after
  8 s, none while expanded). Not checked: its hover, dismiss and click
- [x] The volume / brightness / keyboard-layout indicators (`osd.rs`, 250 lines against 275 with the indicator
  components): inline in the expanded sidebar (slider in the controls, brightness above them, layouts after the top
  stack) or a click-through window beside or under the collapsed one; the brightness and keyboard services copied,
  the audio service back to the Tauri original's `shell::osd::show`. Checked with `ipc feedback <kind>` (new, shows
  the current value without changing it): all three inline and in the window, at Pond's places, focus kept. Not
  checked: real key presses (they change the volume, brightness or layout), the fullscreen case
- [x] Settings overlay (`settings/`, 1,809 lines: the overlay, its controls, the widget-settings registry ported
  from `widgets.ts`, the pages): Pond's full-screen dim over the system blur, the category cards and session
  buttons in a shuffled 28 ms reveal, the power-mode selector, the updates badge, and the pages as a modal
  (Escape goes back, then closes; a click on the dim closes). Appearance (theme grid, brightness, Wallpaper and
  Display links), Sidebar (every widget with order arrows, show toggle, top / bottom, collapsed, and its own
  settings: toggles, choices, numbers, text, the pinned-apps picker, Claude hooks), System (Start with Windows as
  the Run key "Vijver (native)", launcher hotkey, web search, toasts, indicators, notification access, Windows
  links, config.toml) and Information (system info). Opens from Settings in the bottom controls (now Pond's
  joined four-button row) or `ipc settings toggle|open [page]|close`. Checked: every page renders with live
  values, Escape back and close, the Settings button's selected state. Not clicked: anything that changes the
  system or config (session buttons, power modes, toggles, theme tiles)
- [x] Third-party widgets: TSX only, by choice (no WebView2 host: it would cost ~100 MB of browser processes
  while an HTML widget shows, and the point is to move widgets to the native model). The native app now
  loads widgets from the installed widgets folder (`%APPDATA%\vijver\widgets`, where the Tauri app installs
  them), then `widgets-native` and the repo's examples. A folder runs natively when it has a TSX entry:
  `native.entry`, a TSX `entry`, or an `index.tsx` beside the HTML one, so one folder can serve both apps.
  Its capabilities are `native.capabilities` / `capabilities`, or else its Tauri `permissions` as far as they
  need no consent (`open` → `openUrl`); `fetch` (the network) after your consent (platform part 2). A widget with
  only HTML gets a "Needs a native version" card (unless a native form of it exists further on, as the
  Counter example does). Checked on a scratch config: an HTML-only copy of the Counter shows the card, the
  same folder with the example's `index.tsx` added runs natively. The installed Counter got the example's
  `index.tsx` beside its `index.html`: it now compiles from the installed folder (checked), and the Tauri
  app keeps using the HTML

**Also in the Tauri app**
- [x] Theme editor (`settings/editor.rs` and `settings/derive.rs`, 1,211 lines against 1,112 for `ThemeEditor`,
  `TokenRow` and `derive.ts`; the library side is in `theme.rs`): New theme / Customize /
  Edit from the theme grid or `ipc settings open theme-editor`; name, description, base, glass or solid; every
  semantic token by section and every per-element token under Advanced (derived unless set), with a filter;
  colours through NSH's colour picker (area, hue, opacity) under the swatch, numbers on a slider, fonts with a
  sample, gradients as text; reset to inherited; Save, Save as new, Copy / Paste JSON, Themes folder, Delete.
  Changes show across the shell live (coalesced to 60 ms) and leaving restores the saved theme. Checked: it
  opens with the right base values, the picker, a live change (panel text) and its reset on leaving, the
  filter reaching Advanced; `derive` has tests against derive.ts's output. Not clicked: Save / Delete / Paste
  (they write theme files or config.toml). Font suggestions since: while a font token is edited, the
  families matching what's typed (Vijver's bundled ones first, then the installed ones from
  `services/fonts.rs`, DirectWrite's list copied from the Tauri app and read once, on a thread) show under
  the row, each in its own face; clicking one sets the token, as the Tauri editor's datalist does. Checked
  on a scratch config: "seg" listed the Segoe families (189 installed), clicking Segoe Print set Text and
  the shell switched to it live, typing Georgia and Enter set Headings, and leaving restored the theme
- [x] `ipc config reload`: reads config.toml again and publishes it if it changed (`config::reload`, which the
  file watcher now uses too), and the theme, launcher hotkey and autostart follow as they do for the
  watcher. Checked on a scratch config: no change publishes nothing; after an edit one reload lands
  (`min_rows` 6 → 4 resized the minimap)
- [x] Docker card (`cards/docker.rs`, 306 lines with tests against 269 for `DockerCard.svelte`; the service
  copied with `docker_action` made blocking): containers with status dots and Docker's status shortened, running
  first, compose prefixes dropped, Start / Stop on hover, Start Docker Desktop when the engine is down, the count
  and a dot per container collapsed; `all` and `rows` from its widget settings. Checked against the real engine
  (23 stopped containers) through `VIJVER_EXTRA_CARDS=docker` and a scratch `APPDATA` with `all = true`:
  expanded, collapsed and the hover button. Not clicked: Start / Stop (they change containers)
- [x] Stopwatch card (`cards/stopwatch.rs`, 371 lines with tests against 314; the service copied whole, with
  `ipc stopwatch toggle|reset|label <text>` and `ipc timer start [minutes]|cancel`): the label, elapsed time
  (dimmed while paused), today's total opening the work log, reset and start / pause; timer mode with the
  countdown, Time's up pulsing until dismissed; collapsed, a dot and the time, click to start or pause.
  Checked against a scratch `APPDATA` (it writes `stopwatch.json` and the work log, which the Tauri app
  shares): idle, running, paused and collapsed, with the stretch in the log. Not checked: timer mode, Time's
  up (it beeps), editing the label in place (checked since, with the keyboard item below).
  Running both apps at once, each keeps its own copy of the state: time with one of them
- [x] Weather card (`cards/weather.rs`, 313 lines with tests against 197 for `WeatherCard.svelte` plus 118 for
  its conditions and icon; the Open-Meteo service copied whole): place, icon and temperature, the condition
  and feels-like, the next four hours or days (weekdays in the Windows display language, as the calendar);
  collapsed, icon and temperature; without a place, "Set your place" opens Settings' Sidebar page. The icons
  are the Svelte port's shapes, built as an SVG per condition. Checked with a scratch config and a neutral
  place (London, so no configured place was sent anywhere): no place, hours, days, collapsed
- [x] Screenshot preview (`screenshot.rs`, 119 lines against 132 for `ScreenshotPreview.svelte`; the service
  copied with `screenshot_copy` made blocking): a new image in the Screenshots folder shows above the bottom
  controls on the screen that took it for 30 s, with "Copy'd" for its first 2 s; hover darkens it and shows
  dismiss and copy; a click opens it (copies it, collapsed). Checked with a generated image in a scratch
  folder (`VIJVER_SCREENSHOTS_DIR`): the thumbnail, "Copy'd", hover and dismiss. Not clicked: copy (it
  replaces your clipboard) and open (it opens a viewer)
- [x] Brightness: everything the Tauri app does with it is native already, ported with the indicators and
  Settings: the service (WMI, `brightness_set`), its indicator inline above the controls or in the OSD
  window (`osd.rs`), Settings' Screen brightness slider (`settings/pages.rs`) and the indicators toggle. The
  Tauri app has no brightness card or IPC
- [x] Glass cards blur the windows behind them, which the Tauri app can't: on a glass theme without the
  wallpaper backdrop (`card-backdrop: "none"`, Daylight, North, Hazel, Wisteria, Linen), each card has NSH's
  `windows_backdrop` (the system blur under its own box and corners, `ui::card`), under its tint. The Tauri
  app shows those windows sharp; themes keep working in both. The blur radius is the system's
  (`card-blur` and `card-saturation` only shape the wallpaper backdrop). Checked on a scratch config with
  35 % cards over a terminal: sharp text through the cards without it, frosted with it, while another app
  had the focus; collapsed and expanded; North's 82 % cards frosted. Cost, release build, idle, 20 s:
  0.4–0.5 s of CPU for Vijver either way, dwm's load unchanged within its noise. Wallpaper fit modes and
  per-monitor wallpapers (below) matter less now: the system blur shows whatever is really behind
- [x] Glass cards over the blurred wallpaper (`card-backdrop: wallpaper`; `backdrop.rs` and
  `services/wallpaper.rs`, 290 lines with tests against 161 for `backdrop.svelte.ts` and `shell/wallpaper.rs`):
  each sidebar renders its strip of the wallpaper in Rust (decoded by the shell, so any format; placed as
  Windows' "Fill"; three box blurs for CSS `blur()`, CSS's `saturate()` matrix; at a quarter resolution past
  16 px of blur), and each card shows the part behind it (measured, so it lines up as
  `background-attachment: fixed` does) under its tint, which still follows hover. Rebuilt on a new wallpaper
  or screen (the AppBar's notices, now listened to) and on `card-blur` / `card-saturation`, coalesced while
  the theme editor drags. Checked with test themes on a scratch config: blur 24 / saturation 1.3, then blur 0
  / saturation 0 (a sharp grey copy that lines up with the wallpaper around the card), expanded and
  collapsed; blur and saturation have tests. Not done: fit modes other than Fill, per-monitor wallpapers (as
  in the Tauri app)
- [x] Minimap drag-and-drop between workspaces (`cards/workspaces.rs`, now 457 lines with tests; the expanded
  rows are absolute slots, as in the Svelte card): past 6 px the icon lifts and rides under the pointer, its
  row closes the hole, the row under it opens a gap and lights up, a circle marks the spot; on release
  `leopard::wm_move_window` (ported before, unused until now) moves it, as LeopardWM can't move windows live.
  A click is still a click (focuses the window). Checked with `VIJVER_DRY_MOVES=1` (logs the move instead):
  a window into another row between two others, and one onto an empty workspace, each logged with the right
  workspace and slot. A real move was then checked by hand
- [x] Carousel scrolling (`cards/workspaces.rs`, 504 lines with tests): each row remembers where its carousel
  was (and the window there), moving only as far as keeps the last-focused window in view, as Pond's
  `updateWindowStart`; the whole row of icons slides there with `translate_x` over 220 ms on Pond's motion
  curve (not while the sidebar collapses, when the pitch closes up instead). Checked: the start logic by
  tests (scrolls just enough, stays put, follows its first window when one before it closes), the layout and
  a dry-run drag unchanged. Not watched: the slide itself (it needs focusing one of your windows out of view)
- [x] The minimap's slot dots and "+": a row has at least three slots and one past its windows; empty ones show
  a dot (an empty active workspace a ringed circle), and the first holds the "+", which grows in while the
  pointer is on the row and switches to that workspace, then opens the launcher there. Checked by hovering
  rows: the "+" after a window and on an empty workspace. Not clicked (it switches your workspace)
- [x] The minimap's workspace numbers: while the pointer is on the minimap each row gets Pond's number pill in
  the gutter left of the card (the minimap card no longer clips: `ui::card_unclipped`, its glass sheen now
  rounded itself), brighter on hover, switching to that workspace on click. Checked: shown on hover, kept
  while on a pill, gone after leaving. Not clicked (it switches your workspace)
- [x] The minimap's filler rows and spare row: the card keeps room for `min_rows` rows (default 3), the unused
  ones three quiet dots; with `spare_row` the first unused workspace joins as a row to start a new one from,
  its "+" showing without hover while the screen has no windows. Checked against a scratch config
  (`min_rows = 6`, the spare row off and on): six rows tall, and hovering row 4 shows filler (off) or
  workspace 4 with its number and "+" (on); the spare row's pick has a test

The minimap now matches the Tauri one feature for feature (`cards/workspaces.rs`, 681 lines with tests,
against 541 for `MinimapCard.svelte`).
- The widget platform (the Tauri app's five `plugin*` services, about 1,700 lines), in parts:
  - [x] 1. The collapsed form: collapsed, a widget's card shows its manifest `icon` (a file in its own folder)
    or its name's initial, with its badge under it (`host.post("badge", …)`, up to 4 characters, per instance;
    64 tall with a badge, 48 without), and its own view hides once the card starts narrowing; widgets with
    `"collapsed": "custom"` keep their view. Checked on a scratch config with the Counter: two clicks on "+",
    then collapsed shows the icon and "2"; one without an icon shows "C"; expanding brings the views back
  - [x] 2. Permission consent: what a widget asks for that needs your OK (`permissions.fetch`, `exec`, a
    `backend`, and a native widget's own `capabilities.network`) shows in Settings → Sidebar under the widget,
    in the Tauri app's words, with Allow or Withdraw, and a "Needs permission" tag on its row; the card gets
    a "Needs permission · Review" bar that opens that page. Consent is the Tauri app's `widget-consent.json`
    and signature (exactly this list; asking for more waits again), watched, so allowing in either app
    counts in both. `network.hosts` is granted only once allowed (native `capabilities.network` included,
    which was granted without asking before), and the widget's view restarts with the new grants. Checked on
    a scratch config with a widget asking for api.github.com: the bar, Settings opening on the page, Allow
    (file in the Tauri format, the widget restarted with the host), Withdraw (back without), and a write to
    the file from outside (picked up live); the signature and the gating have tests
  - [x] 3. Programs and backends (API 3) for TSX widgets (`services/widget_backend.rs`, 457 lines with tests,
    from the Tauri app's `plugin_api.rs` exec and `plugin_backend.rs`), over NSH's host channel:
    `await host.call("exec", { program, args })` → `{ code, stdout, stderr, timedOut }` (listed programs
    only, no shell, 30 s, output capped); a manifest `backend` runs while the widget is shown and allowed,
    speaking the Tauri app's JSON lines (so one backend serves both apps): its state arrives as
    `host.on("backend", …)` (the last one also reaches views that start later), `await host.call(
    "backend.call", { method, params })` resolves with its reply, settings go to it at start and on every
    change; crash restarts with back-off, giving up after 5 quick crashes ("Backend stopped: …" on the
    card); a job object ends it with Vijver; `host.post("log", …)` writes to Vijver's log. Checked on a
    scratch config with a PowerShell backend and `where`: nothing before consent, the backend started on
    allowing and its state reached the widget, a ping answered, `where` ran (code 0), a settings change
    reached it, withdrawing stopped it, and quitting Vijver ended it. Not checked: the crash back-off
  - [x] 4. Installs, removal and updates (`services/widget_install.rs`, 730 lines with tests, from the
    Tauri app's `plugin_install.rs` and `plugin_updates.rs`), in Settings → Sidebar under the widgets:
    "Install from .zip…" (Windows' file dialog; Settings closes for it and opens again scrolled to the
    offer) unpacks with limits (1,000 files, 50 MB, no paths leaving the folder) into a staging folder of
    its own, checks `widget.json`, and offers it: name, version, author, size, new or replacing which
    version, what it will ask for; Install moves it into the widgets folder and the cards rebuild. A widget
    installed in the widgets folder gets "Remove widget" (click twice; its folder goes to the Recycle Bin,
    its consent is forgotten, settings and data stay). Widgets with an `updates` URL (https only) are
    checked a minute after start and daily, or with "Check for updates"; a newer version shows under the
    widget with Update, which downloads it and offers it the same way; a failed check says why. Checked on
    a scratch config with a test .zip: the dialog, the offer, Install (folder in place, row added, message),
    the check (its 404 shown under the widget), Remove (folder in the Recycle Bin, row gone, message). Not
    checked: a successful update download (needs an https host); unpacking, the manifest checks and version
    order have tests
  - [x] 5. Text fields inside widgets take the keyboard, as in the Tauri app: a plain `Input` from
    `nsh/base` is enough. NSH's Windows `AppView` had no way to tell its host that a field has the keyboard;
    [`native/patches/nsh-windows-widget-focus.patch`](../native/patches/nsh-windows-widget-focus.patch)
    adds `AppView::on_keyboard_focus` (about 50 lines): true once a field is focused while the view's window has
    the keyboard focus, false when it blurs or the window loses it. On true the sidebar takes the keyboard
    (`shell::sidebar_keyboard`) and gives it to the widget's window, on false it hands the focus back;
    taking the foreground moves the focus to the sidebar and back to the widget, so the requests settle
    for 10 ms first (`widgets.rs`). Checked with real clicks and keys on a scratch config with a "Quick
    note" widget: clicking the field takes the focus, typing lands, Enter submits (a one-line `Input` blurs
    on submit) and Escape both give the focus back to the window that had it, switching to another app
    turns the keyboard off without taking the focus back, and clicking the field again takes it again
- [x] Keyboard input in the sidebar: `shell::sidebar_keyboard` (the Tauri app's) lets the sidebar take the
  focus while a field in it is edited, past Windows' foreground lock, and hands it back to the window that
  had it. The stopwatch label (the sidebar's only text field) uses it: Enter saves, leaving the field
  saves, Escape cancels (through the window's Escape shortcut: key events don't reach the input's own
  listeners, and the input blurs itself on Escape first, so the blur's save waits a moment). Checked with
  real clicks and keys on a scratch config: the sidebar takes the focus, typing lands, Enter saves and
  Escape doesn't, and both times the focus returns to the window that had it. Fields inside third-party
  widgets use it too (the widget platform's part 5). Small gap: the field doesn't select
  its text on focus (`select_text_on_focus` has no effect here), so typing appends; Ctrl+A works
- [x] A log file and a release build that runs from anywhere (`logging.rs`). The instance that runs the shell
  logs to `%LOCALAPPDATA%\vijver\logs\vijver-native.log` as well as the console (past 2 MB at start, it starts
  over and keeps the previous one as `vijver-native.old.log`; panics are logged); `RUST_LOG` filters as
  before. A release build has no console, so `ipc` with nothing running writes its error to the console it
  was started from. Themes, icons and fonts were compiled in already; the repo's example widgets are now
  read only by debug builds. Checked with a copy of `vijver-rs.exe` in an unrelated folder, started from
  elsewhere: the sidebar, the services (notifications included) and the log file, `ipc app quit` from that
  copy, and its "not running" message and exit code 1 after. (Autostart at sign-in came with Settings: the
  "Vijver (native)" Run key)

**Known issues**
- [x] The second screen (resolved): it drew an empty sidebar and the launcher at the wrong scale and place
  while NSH took that screen's scale from `GetDpiForMonitor` (100 %) and Windows gave windows on it 144 DPI
  (`GetDpiForWindow`), after the screen's setup changed. It no longer reproduces: the screen (1920 × 1080 at
  100 %) and the sidebar window on it (166 × 1080 at 96 DPI) agree, and both sidebars draw fully there,
  confirmed by hand too. Most likely a transient state after a display change; not reproduced on purpose.
  (Capturing a mixed-DPI desktop needs a per-monitor DPI-aware process: a system-aware one gets virtualised
  coordinates and captures the wrong area)
- [x] Settings' dim, side by side with the Tauri overlay (Unthemed, `overlay-dim` 0.7, the same windows
  behind, mean brightness over the dim): desktop 77.8, Tauri 69.0, native 43.7. The earlier note had it the
  wrong way round. The Tauri acrylic draws a flat, uniform grey that hides what's behind; the native dim is
  the system blur under the theme's tint, so it's darker and the windows show through faintly. Left as it
  is (Pond's blur); the Tauri look would mean a flat fill. What did differ: the sidebars stayed bright above
  the native overlay. Windows reports it as a fullscreen app and takes that back at once, so the AppBars
  returned to the topmost band above it. The sidebar on Settings' screen now steps below it while it's open
  (`appbar::set_covered`) and returns after; checked with its topmost flag (off while open, back on after)
  and a capture (the native sidebar blurred and dimmed under the overlay; the Tauri app's own sidebar,
  when both run, stays above it).
- [x] `user.css` (the Tauri app appends it to every window): dropped in the native app, which has no CSS to
  append it to; the file is ignored. Themes (`themes\*.json`) are the way to restyle both apps.

## Recommendation

Worth continuing. The three things the experiment was for all came out positive: roughly 10× less memory and
far less idle CPU; the Rust services move over nearly untouched; and the widget story gets *better*, not just
different — authors write one TSX file against Vijver's own components and tokens, Vijver compiles and sandboxes
it, and every theme applies.

The costs are real but bounded:
- **Porting the UI** is the bulk of the work: about 12k lines of Svelte, of which the popups, the launcher and the
  settings/theme editor are the largest pieces. The cards ported here took roughly the same number of lines as
  their Svelte versions.
- **NSH is pre-1.0** and moves fast (commits daily). Pin a rev, as `native/Cargo.toml` does, and upstream the
  `inline_root` and keyboard-focus patches so no fork is needed.
- **Third-party HTML widgets** stop working; they'd need porting to TSX (the examples are small: Counter went from
  102 lines of HTML to 43 of TSX).
- **Glass behind widgets** needs either NSH support for see-through child views or widgets laid over the card in
  their own transparent window.

Suggested next steps, in order: popups (calendar first, it exercises a popup window with its own layout), the
notifications card and toasts (the service is the biggest), settings, then the launcher; in parallel, TSX widget
settings and backends (API 3's JSON-lines processes, reachable through `host.call`).
