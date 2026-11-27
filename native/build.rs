fn main() {
    // app.manifest: the <msix> element for sparse-package identity (notifications).
    embed_manifest::embed_manifest_file("app.manifest").expect("embed app.manifest");
    println!("cargo:rerun-if-changed=app.manifest");
}
