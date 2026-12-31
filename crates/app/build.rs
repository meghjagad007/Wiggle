//! Gives the program its icon and its manifest.
fn main() {
    println!("cargo:rerun-if-changed=res");
    let mut r = winresource::WindowsResource::new();
    if std::path::Path::new("res/wiggle.ico").exists() {
        r.set_icon("res/wiggle.ico");
    }
    r.set_manifest_file("res/wiggle.manifest").set("ProductName", "Wiggle").set("FileDescription", "Wiggle").set("OriginalFilename", "wiggle.exe").set("InternalName", "wiggle");
    if let Err(e) = r.compile() {
        println!("cargo:warning=no icon: {e}");
    }
}
