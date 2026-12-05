// No console window of its own on Windows: see the crate's lib.rs.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    std::process::exit(aib_start::run(&args));
}
