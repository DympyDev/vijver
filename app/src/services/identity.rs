//! Move an existing notification identity on first MSI launch. Never opt a
//! new user in or remove another copy's sparse package.
use std::path::{Path, PathBuf};
use windows::Management::Deployment::PackageManager;
use windows::core::HSTRING;

fn owns(root: &Path, external: &Path, manifest_dir: &Path) -> bool {
    if !external.is_absolute() || !manifest_dir.is_absolute() { return false; }
    let same = |a: &Path, b: &Path| matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b);
    same(root, external) && same(&root.join("package"), manifest_dir)
}

struct Registration {
    legacy: bool,
    full_name: HSTRING,
    external: PathBuf,
    location: PathBuf,
}

fn registrations(manager: &PackageManager) -> windows::core::Result<Vec<Registration>> {
    let mut found = Vec::new();
    for name in ["Vijver", "VijverNative"] {
        let packages = manager.FindPackagesByUserSecurityIdNamePublisher(
            &HSTRING::new(), &name.into(), &"CN=VijverDev".into(),
        )?;
        for package in packages {
            // These are the recorded paths even if the old folders disappeared
            // and Get-AppxPackage's InstallLocation is blank.
            found.push(Registration {
                legacy: name == "VijverNative",
                full_name: package.Id()?.FullName()?,
                external: package.EffectiveExternalPath()?.to_os_string().into(),
                location: package.InstalledPath()?.to_os_string().into(),
            });
        }
    }
    Ok(found)
}

#[derive(Debug, PartialEq, Eq)]
enum Migration { None, Current, Move }

fn migration(root: &Path, found: &[Registration]) -> Migration {
    if found.is_empty() { return Migration::None; }
    if found.iter().any(|r| !r.legacy && owns(root, &r.external, &r.location)) {
        return Migration::Current;
    }
    Migration::Move
}

// Even an executable outside the old registration directory can have that
// identity. Wait for this process to exit before asking Windows to replace it.
fn hand_off() -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
    let pid = std::process::id();
    let name = format!(r"Local\VijverIdentity-{pid}");
    let system = PathBuf::from(std::env::var_os("SystemRoot").ok_or("Missing Windows folder")?).join("System32");
    // SAFETY: this process owns the event and closes it after the handshake.
    let event = unsafe { CreateEventW(None, false, false, &HSTRING::from(&name)) }.map_err(|e| e.to_string())?;
    let result = (|| {
        let mut worker = std::process::Command::new(system.join(r"WindowsPowerShell\v1.0\powershell.exe"))
            .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command",
                concat!(include_str!("msi-migration.ps1"),
                    "\nInvoke-VijverMigration ([Diagnostics.Process]::GetProcessById([int]$env:VIJVER_MIGRATION_PID))")])
            .current_dir(system).env_remove("PSModulePath")
            .env("VIJVER_MIGRATION_PID", pid.to_string())
            .creation_flags(0x0800_0000).spawn().map_err(|e| e.to_string())?;
        for _ in 0..150 {
            if let Some(status) = worker.try_wait().map_err(|e| e.to_string())? {
                return Err(format!("Notification migration helper exited early ({status})."));
            }
            if unsafe { WaitForSingleObject(event, 100) } == WAIT_OBJECT_0 { return Ok(()); }
        }
        let _ = worker.kill();
        let _ = worker.wait();
        Err("Timed out preparing notification migration.".into())
    })();
    unsafe { let _ = CloseHandle(event); }
    result
}

/// Only a normal MSI launch may request a handoff. A returning worker
/// verifies the result and must never trigger a loop.
fn prepare(action: Migration, resumed: bool, deploy: impl FnOnce() -> Result<(), String>) -> Result<bool, String> {
    match (action, resumed) {
        (Migration::Current, _) | (Migration::None, false) => Ok(false),
        (_, true) => Err("Windows did not register the installed copy for notifications.".into()),
        (Migration::Move, false) => deploy().map(|()| true),
    }
}

pub fn migrate(args: &[String]) -> bool {
    let resumed = args.get(1).is_some_and(|s| s == "--after-msi-migration");
    if !super::self_update::managed() || (!resumed && args.len() != 1) { return false; }
    let result = (|| {
        let _com = super::win::ComGuard::mta();
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let root = exe.parent().ok_or("Missing installation folder")?;
        let found = PackageManager::new().and_then(|manager| registrations(&manager)).map_err(|e| e.to_string())?;
        prepare(migration(root, &found), resumed, hand_off)
    })();
    match result {
        Ok(true) => true,
        Ok(false) => {
            if resumed {
                crate::hub::publish("identity-migration", &Ok::<_, String>("Notification registration moved to this installation.".to_string()));
            }
            false
        }
        Err(e) => {
            log::warn!("notification migration: {e}");
            let code = args.get(2).and_then(|s| u32::from_str_radix(s, 16).ok())
                .map(|code| format!(" Windows error 0x{code:08X}.")).unwrap_or_default();
            let message = format!("{e}{code} Check Developer Mode, quit Vijver and run identity.ps1 from the MSI folder.");
            crate::hub::publish("identity-migration", &Err::<String, _>(message));
            false
        }
    }
}

pub fn remove_owned() -> Result<(), Box<dyn std::error::Error>> {
    let _com = super::win::ComGuard::mta();
    let manager = PackageManager::new()?;
    let exe = std::env::current_exe()?;
    let root = exe.parent().ok_or("Missing application folder")?;
    for r in registrations(&manager)? {
        if !owns(root, &r.external, &r.location) { continue; }
        let result = manager.RemovePackageAsync(&r.full_name)?.join()?;
        result.ExtendedErrorCode()?.ok()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_only_existing_registrations_and_verify_both_paths() {
        let dir = crate::paths::TestDir::new();
        let msi = dir.join("Vijver Desktop");
        let old = dir.join("removed portable folder");
        std::fs::create_dir_all(msi.join("package")).unwrap();
        let package = |external: &Path, location: &Path, legacy| Registration {
            legacy, full_name: HSTRING::new(), external: external.into(), location: location.into(),
        };
        assert_eq!(migration(&msi, &[]), Migration::None);
        for stale in [
            package(&old, &old.join("package"), false),
            package(&old, &msi.join("package"), false),
            package(&msi, &old.join("package"), false),
            package(&msi, &msi.join("package"), true),
        ] {
            assert_eq!(migration(&msi, std::slice::from_ref(&stale)), Migration::Move);
            let current = package(&msi, &msi.join("package"), false);
            assert_eq!(migration(&msi, &[stale, current]), Migration::Current);
        }
    }

    #[test]
    fn migration_hands_off_once_and_continues_on_failure_without_relaunching_again() {
        let never = || panic!("unexpected handoff");
        assert!(!prepare(Migration::None, false, never).unwrap());
        assert!(!prepare(Migration::Current, false, never).unwrap());
        assert!(prepare(Migration::Move, false, || Ok(())).unwrap());
        assert!(prepare(Migration::Move, false, || Err("blocked".into())).is_err());
        assert!(!prepare(Migration::Current, true, never).unwrap());
        assert!(prepare(Migration::Move, true, never).is_err());
        assert!(prepare(Migration::None, true, never).is_err());
    }

    #[test]
    fn both_package_and_executable_must_belong_to_this_install() {
        let dir = crate::paths::TestDir::new();
        let msi = dir.join("Vijver Desktop");
        let zip = dir.join("Vijver");
        for root in [&msi, &zip] { std::fs::create_dir_all(root.join("package")).unwrap(); }
        assert!(owns(&msi, &msi, &msi.join("package")));
        assert!(!owns(&msi, &zip, &msi.join("package")));
        assert!(!owns(&msi, &msi, &zip.join("package")));
        assert!(!owns(&msi, Path::new(""), &msi.join("package")));
        assert!(!owns(&msi, &msi, &msi.join("missing")));
    }

    #[test]
    #[ignore = "read-only check of the current user's Windows package registrations"]
    fn live_notification_identity() {
        let _com = super::super::win::ComGuard::mta();
        let dir = crate::paths::TestDir::new();
        let found = registrations(&PackageManager::new().unwrap()).unwrap();
        assert!(found.iter().all(|r| !owns(&dir.join("uninstalled"), &r.external, &r.location)));
    }
}
