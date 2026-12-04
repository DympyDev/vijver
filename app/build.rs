fn main() {
    // app.manifest: the <msix> element for sparse-package identity (notifications).
    embed_manifest::embed_manifest_file("app.manifest").expect("embed app.manifest");
    println!("cargo:rerun-if-changed=app.manifest");

    // The exe's icon (the ripple, scripts/app-icon.mjs) and its version details: the
    // name Explorer, Task Manager and the Run key's Startup apps entry show for it.
    println!("cargo:rerun-if-changed=assets/app/vijver.ico");
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/app/vijver.ico")
        .set("FileDescription", "Vijver")
        .set("ProductName", "Vijver")
        .set("InternalName", "vijver")
        .set("OriginalFilename", "vijver.exe")
        .set("LegalCopyright", "© 2026 Dymion Fritz, MIT licence");
    res.compile().expect("embed the icon and version details");
}
