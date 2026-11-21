# Phase 0 spikes (throwaway)

Prototype code to de-risk the plan in `../docs/PLAN.md`. Not the real app: don't build on it, copy what works.

## `sidebar/`: spikes A, B, D (Tauri 2 + SvelteKit)

```powershell
cd spikes\sidebar
pnpm install
pnpm tauri dev
```

- **A: AppBar.** The window registers as a left-edge AppBar (`src-tauri/src/appbar.rs`), 166 logical px expanded, 58 collapsed. The work-area change is printed as `[appbar] ...` and shown in the debug card.
- **B: LeopardWM.** `lwm query workspaces` snapshot + `lwm subscribe` stream (`lwm.rs`, `src/lib/leopard.svelte.ts`). Click a workspace number to switch; click a window tile to focus it (`SetForegroundWindow`, switching workspace first if needed).
- **D: Wallpaper blur.** The wallpaper is read via `SPI_GETDESKWALLPAPER`, pre-blurred in a canvas at monitor size, and drawn behind each card with `background-attachment: fixed` (`src/lib/wallpaper.ts`).

If the app is killed without a clean exit and the left strip stays reserved, run it once more and close it normally (that removes the AppBar).

## `notifications/`: spike C (console)

```powershell
cd spikes\notifications
cargo build
.\register.ps1          # sparse package registration (Developer Mode, unsigned loose files)
.\target\debug\notifications.exe 60
.\register.ps1 -Remove  # clean up
```

It prints whether the process has package identity, the listener access status, whether `NotificationChanged` works for a Win32 process, and then polls for new toasts.
