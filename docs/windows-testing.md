# Windows integration tests

Run `cargo test --locked` in `app` for the automated suite. Five optional read-only checks query the local package manager or a live desktop. Run each with the corresponding manager already running. The tests read the current layout without switching workspaces or moving windows.

```powershell
cargo test --locked --bin vijver -- --ignored live_notification_identity --nocapture
cargo test --locked --bin vijver -- --ignored live_windows_desktops --nocapture
cargo test --locked --bin vijver -- --ignored live_leopardwm --nocapture
cargo test --locked --bin vijver -- --ignored live_glazewm --nocapture
cargo test --locked --bin vijver -- --ignored live_komorebi --nocapture
```

The live checks compare the adapter's monitor names with Windows, reject duplicate devices and check the focused workspace. Repeat them after reconnecting a display or resuming from sleep. The Windows test also reacquires the virtual desktop manager. Use one tiling manager at a time.

## Displays and accessibility

From the repository root, run `pwsh app/scripts/test-accessibility.ps1 -Exe app/target/debug/vijver.exe` after building. It uses an isolated profile, starts only the recovery window, checks the recovery buttons through Windows UI Automation, invokes **Check again**, exports a diagnostic report and verifies that the invalid settings file remains untouched until a confirmed restore saves the original and replaces it with a valid snapshot.

Repeat with `-Dutch` to exercise the translated controls and restore over a valid file. Both runs select Restore twice and cancel before confirming a separate restore. Run `pwsh app/scripts/test-keyboard.ps1` to build the isolated Settings test window. The script sends key messages only to the fixture and checks the accessible names, disabled state, navigation, switch, number buttons, choices and text submission. The ignored Rust fixture is a test host, so run it through the script.

The checks below still need an interactive test desktop.

1. Put a second screen to the left of the primary and use different display scales. Check the reserved strip, open Settings and a popup, then disconnect and reconnect the second display. Check each screen gets one sidebar and commands reach the focused display.
2. Switch between **Every screen** and **Main screen**, change the primary display and resume from sleep. Check that maximized windows respect the new reserved area.
3. Use **Tab**, **Shift+Tab**, **Enter**, **Space** and **Esc** through Getting started, System and Diagnostics. Check that focus stays visible and Narrator announces the button names and switch states.
4. With the manager set to **Auto**, start and quit a tiling manager on a disposable desktop. Verify the manager and availability in Diagnostics and the current workspaces on each display. Test moving a window only with a disposable window.
5. Pin a different profile on each display. Switch workspace, disconnect one screen, then unpin the other. Check the visible widgets and verify a shared helper stays alive while one display still needs it.
6. On the smaller display, add enough cards to overflow both stacks. Scroll to the last card at each scale and verify the controls stay clickable. Collapse the sidebar and switch to a short layout. The bottom stack should sit just above the controls.
7. Save a snapshot, export settings and reimport them on a disposable account. Check local startup choices, conflicting theme names and the fresh widget permission prompt. Restart one approved widget in Diagnostics and check other helpers retain their process IDs.

8. Restart Windows Explorer on a disposable desktop, then sleep and resume. Check one reservation per screen, the original widths, working popups and Diagnostics. Disconnect and reconnect a scaled display, then repeat in collapsed mode.
9. With Narrator, check all five Settings categories, session actions, sidebar and power profiles, launcher results, widget permission prompts, recovery confirmation and cancellation. Check reverse traversal, focus visibility, disabled controls and switch announcements at 100%, 150% and 200% scale. Avoid activating power actions.

## Notification identity

Run `pwsh app/scripts/test-identity.ps1`. It simulates deployment, a missing portable folder, registration failure and the guarded MSI restart. The live identity test above only reads the current user's registrations.

For an end-to-end test use a disposable Developer Mode account. Register from a portable copy, quit it, install the MSI and launch from Start. Verify one restart, the installed manifest and external paths, existing settings and widget data, and notification access. Check that the next launch skips migration. With a legacy PATH entry, cancel cleanup in Diagnostics, then confirm and verify that only the reviewed entry disappears. Repeat without a registration and verify that notifications stay opt-in.

Upgrade the MSI and check that registration remains. Uninstall and verify the registration is gone. Repeat after registering from a different portable folder and uninstall without launching the MSI copy again. Verify that MSI removal leaves the portable registration intact.

## Installer

Run `pwsh app/scripts/test-installer.ps1 -Msi dist/vijver-<version>-windows-x64.msi` after packaging. The default mode reads the MSI upgrade, downgrade and cleanup tables, extracts an administrative image and compares the files with the staging folder. Add `-PreviousMsi <older.msi>` to verify a pair. Keep the staging folders and checksum files beside the installers.

Both modes run the in-app update helper with a stand-in shell and simulate both successful and failed installation. They check that a mismatched package leaves the shell open, a failed install reports its error, and only a confirmed upgrade requests a restart with a success notification.

The GitHub Windows jobs use `-Install` on clean runners. This mode registers a real MSI, verifies the Start shortcut, binary hashes and install record, and uninstalls it. It also checks that an unrelated file survives. With `-PreviousMsi`, it installs the old build, upgrades through the in-app helper using real Windows Installer, checks that Windows blocks the downgrade for the expected reason, verifies that only the new product remains and removes it. Use a disposable Windows account for this mode.

The Windows tests workflow creates two debug packages. To reproduce the lifecycle test after packaging them, run the following from the repository root on that disposable account.

```powershell
$dir = 'app/target/test-package'
pwsh app/scripts/test-installer.ps1 -PreviousMsi "$dir/vijver-0.0.1-windows-x64.msi" -Msi "$dir/vijver-0.0.2-windows-x64.msi" -Install
```
