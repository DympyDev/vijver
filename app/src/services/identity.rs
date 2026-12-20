//! Best-effort MSI uninstall. Never remove another copy's sparse package.
use std::path::Path;
use windows::Management::Deployment::PackageManager;
use windows::core::HSTRING;

fn owns(root: &Path, external: &Path, manifest_dir: &Path) -> bool {
    if !external.is_absolute() || !manifest_dir.is_absolute() { return false; }
    let same = |a: &Path, b: &Path| matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b);
    same(root, external) && same(&root.join("package"), manifest_dir)
}

fn registrations(manager: &PackageManager, root: &Path) -> windows::core::Result<Vec<HSTRING>> {
    let mut owned = Vec::new();
    for name in ["Vijver", "VijverNative"] {
        let packages = manager.FindPackagesByUserSecurityIdNamePublisher(
            &HSTRING::new(), &name.into(), &"CN=VijverDev".into(),
        )?;
        for package in packages {
            let (Ok(external), Ok(location)) = (package.EffectiveExternalPath(), package.InstalledPath()) else { continue };
            if owns(root, Path::new(&external.to_os_string()), Path::new(&location.to_os_string())) {
                owned.push(package.Id()?.FullName()?);
            }
        }
    }
    Ok(owned)
}

pub fn remove_owned() -> Result<(), Box<dyn std::error::Error>> {
    let _com = super::win::ComGuard::mta();
    let manager = PackageManager::new()?;
    let exe = std::env::current_exe()?;
    let root = exe.parent().ok_or("Missing application folder")?;
    for name in registrations(&manager, root)? {
        let result = manager.RemovePackageAsync(&name)?.join()?;
        result.ExtendedErrorCode()?.ok()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(registrations(&PackageManager::new().unwrap(), &dir.join("uninstalled")).unwrap().is_empty());
    }
}
