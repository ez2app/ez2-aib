//! The AIB icon in `aib-start.exe` (a Windows MSVC build only): `assets/aib.ico` (the page's
//! `favicon.ico`, the same bytes) as a resource file the linker takes (`src/icon_res.rs`). No
//! crate, no program run.

use std::path::PathBuf;

include!("src/icon_res.rs");

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/icon_res.rs");
    let var = |k: &str| std::env::var(k).unwrap_or_default();
    let ico = PathBuf::from(var("CARGO_MANIFEST_DIR")).join("assets/aib.ico");
    println!("cargo:rerun-if-changed={}", ico.display());
    if var("CARGO_CFG_TARGET_OS") != "windows" || var("CARGO_CFG_TARGET_ENV") != "msvc" {
        return;
    }
    let bytes = std::fs::read(&ico).unwrap_or_else(|e| panic!("{}: {e}", ico.display()));
    let res = icon_res(&bytes).unwrap_or_else(|| panic!("{}: not an icon", ico.display()));
    let out = PathBuf::from(var("OUT_DIR")).join("aib.res");
    std::fs::write(&out, res).unwrap_or_else(|e| panic!("{}: {e}", out.display()));
    println!("cargo:rustc-link-arg-bins={}", out.display());
}
