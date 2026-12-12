//! Puts the version information into og.exe on Windows.

#[path = "../windows_version.rs"]
mod windows_version;

fn main() {
    println!("cargo:rerun-if-changed=../windows_version.rs");
    windows_version::embed("og.exe", "Ographis command line");
}
