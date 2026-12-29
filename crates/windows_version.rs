//! The version information of the Windows programs, which Windows shows under Properties →
//! Details and which code signing reads: the product is Ographis in each program, with the
//! same version, the version of the workspace, and the icon of Ographis. Shared by the build scripts of og-gui and
//! og-cli. Only a build for Windows gets it.

/// Puts the version information into the program being built, `file` with `description`.
/// It needs the resource compiler of the Windows SDK (rc.exe), which comes with the build
/// tools of Visual Studio. Without it the program is built without the information, with a
/// warning, except on a build server (CI set), where a release must have it.
pub fn embed(file: &str, description: &str) {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let mut res = winresource::WindowsResource::new();
    res.set("ProductName", "Ographis")
        .set("ProductVersion", &version)
        .set("FileVersion", &version)
        .set("FileDescription", description)
        .set("OriginalFilename", file)
        .set("InternalName", file)
        .set("LegalCopyright", "Copyright (c) 2026 Magnus Nilsson. MIT OR Apache-2.0")
        .set("Comments", "https://github.com/gishubio/Ographis");
    // The icon of both programs, made by tools/make_icons.py from its drawing.
    let icon = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default()).join("../og-gui/assets/brand/ographis.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    res.set_icon(&icon.to_string_lossy());
    if let Err(e) = res.compile() {
        if std::env::var_os("CI").is_some() {
            panic!("The version information of {} could not be made: {}", file, e);
        }
        println!("cargo:warning=The version information of {} could not be made, so it is built without it: {}", file, e);
    }
}
