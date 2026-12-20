# Windows integration tests

Run `cargo test --locked` in `app` for the automated suite. Four read-only tests require a live desktop. Run each with the corresponding manager already running. The tests read the current layout without switching workspaces or moving windows.

```powershell
cargo test --locked --bin vijver -- --ignored live_windows_desktops --nocapture
cargo test --locked --bin vijver -- --ignored live_leopardwm --nocapture
cargo test --locked --bin vijver -- --ignored live_glazewm --nocapture
cargo test --locked --bin vijver -- --ignored live_komorebi --nocapture
```

## Displays and accessibility

From the repository root, run `pwsh app/scripts/test-accessibility.ps1 -Exe app/target/debug/vijver.exe` after building. It uses an isolated profile, starts only the recovery window, checks the recovery buttons through Windows UI Automation, invokes **Check again**, exports a diagnostic report and verifies that the invalid settings file remains untouched until a confirmed restore saves the original and replaces it with a valid snapshot.

For manual checks on a test desktop, try the following.

1. Put a second screen to the left of the primary and use different display scales. Check the reserved strip, open Settings and a popup, then disconnect and reconnect the second display. Check each screen gets one sidebar and commands reach the focused display.
2. Switch between **Every screen** and **Main screen**, change the primary display and resume from sleep. Check that maximized windows respect the new reserved area.
3. Use **Tab**, **Shift+Tab**, **Enter**, **Space** and **Esc** through Getting started, System and Diagnostics. Check that focus stays visible and Narrator announces the button names and switch states.
4. With the manager set to **Auto**, start and quit a tiling manager on a disposable desktop. Verify the manager and availability in Diagnostics and the current workspaces on each display. Test moving a window only with a disposable window.
5. Pin a different profile on each display. Switch workspace, disconnect one screen, then unpin the other. Check the visible widgets and verify a shared helper stays alive while one display still needs it.
6. On the smaller display, add enough cards to overflow both stacks. Scroll to the last card at each scale and verify the controls stay clickable. Collapse the sidebar and switch to a short layout. The bottom stack should sit just above the controls.
7. Save a snapshot, export settings and reimport them on a disposable account. Check local startup choices, conflicting theme names and the fresh widget permission prompt. Restart one approved widget in Diagnostics and check other helpers retain their process IDs.

## Installer

Run `pwsh app/scripts/test-installer.ps1 -Msi dist/vijver-<version>-windows-x64.msi` after packaging. The default mode extracts an administrative image and compares the files with the staging folder.

The GitHub Windows jobs use `-Install` on clean runners. This mode registers a real MSI, verifies the Start shortcut, binary hashes and install record, and uninstalls it. It also checks that an unrelated file survives. Use a disposable Windows account for this mode.
