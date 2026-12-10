fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");
    // Only a Windows *target* gets a resource block; a Windows host building
    // for another system must not try.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_windows_resources();
    }
}

#[cfg(windows)]
fn embed_windows_resources() {
    // The file icon and the version block Explorer shows for the .exe.
    let mut res = winresource::WindowsResource::new();
    if std::path::Path::new("assets/icon.ico").is_file() {
        res.set_icon("assets/icon.ico");
    }
    res.set("ProductName", "ClaudeSwitcher");
    res.set("FileDescription", "ClaudeSwitcher: several Claude Desktop profiles side by side");
    res.set("LegalCopyright", "Copyright © 2026 João Sousa. PolyForm Noncommercial 1.0.0.");
    if let Err(e) = res.compile() {
        println!("cargo:warning=could not embed the Windows icon: {e}");
    }
}

#[cfg(not(windows))]
fn embed_windows_resources() {}
