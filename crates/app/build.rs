//! Gives the program its icon and its manifest.
fn main() {
    println!("cargo:rerun-if-changed=res");
    // Libraries come from Windows only, not from the folder Wiggle was downloaded to.
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    // These bring others along, which would not follow that rule. They wait until `main` has set it for everything.
    for l in ["d3d11", "d2d1", "dwrite"] {
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{l}.dll");
    }
    println!("cargo:rustc-link-arg-bins=delayimp.lib");
    let mut r = winresource::WindowsResource::new();
    if std::path::Path::new("res/wiggle.ico").exists() {
        r.set_icon("res/wiggle.ico");
    }
    r.set_manifest_file("res/wiggle.manifest").set("ProductName", "Wiggle").set("FileDescription", "Wiggle").set("OriginalFilename", "wiggle.exe").set("InternalName", "wiggle");
    if let Err(e) = r.compile() {
        println!("cargo:warning=no icon: {e}");
    }
}
