// SPDX-License-Identifier: Apache-2.0
//! aib-capture — the one program that holds macOS Screen Recording for AIB (afb95
//! DESIGN-screen-perm-seat-inherit-fix r0; 5b560 VERIFY-screen-perm-seat-inherit 12-09: with
//! aibd ticked, any seat under aibd could read the screen). aibd starts it disclaimed (it
//! answers for itself to the system), and the person ticks it, never aibd.
//!
//!   aib-capture preflight           exit 0 allowed, 3 not, 2 no such permission here
//!   aib-capture ask                 the system's own window (once); the same codes
//!   aib-capture select <abs path>   the system crosshair (`screencapture -i`) into that fresh
//!                                   name in an existing 0700 folder of this user; exit 0 picked,
//!                                   1 did not end well (Esc may be this), 4 name refused
//!
//! Anything else exits 64. It reads no environment and opens nothing but the crosshair
//! program; the whole contract is `aib_sys::capture::capture_main`.

/// The signed aibd's cdhash this build is for (`aib_sys::capture::PARENT_CDHASH_VAR` at build
/// time; scripts/release/aib-capture-mac.sh sets it). Read here, not in aib-sys, so building
/// aib-capture never changes aibd.
const PARENT_CDHASH: Option<&str> = option_env!("AIB_CAPTURE_PARENT_CDHASH");

fn main() -> std::process::ExitCode {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    std::process::ExitCode::from(aib_sys::capture::capture_main(&args, PARENT_CDHASH))
}
