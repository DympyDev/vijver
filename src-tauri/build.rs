fn main() {
    // Tauri's default manifest + the <msix> element for sparse-package identity.
    let windows = tauri_build::WindowsAttributes::new().app_manifest(include_str!("app.manifest"));
    println!("cargo:rerun-if-changed=app.manifest");
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows)).expect("tauri build");
}
