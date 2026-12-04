//! Linux: one pipe end handed to a child as its fd 3, and taken by that child (aibd's seat
//! reaper, 3e53b REVIEW-subreaper r2 C1 / C3). aibd's own copy stays close-on-exec, so only
//! the child it is given to holds it; the child makes it close-on-exec again at once, so what
//! it starts does not.

use std::fs::File;
use std::os::fd::{FromRawFd, RawFd};
use std::os::unix::process::CommandExt;
use std::process::Command;

/// The descriptor number the child finds the pipe at.
pub const FD: RawFd = 3;

/// `fd` becomes `cmd`'s child's fd 3, kept across its exec.
pub fn give_as_fd3(cmd: &mut Command, fd: RawFd) {
    // SAFETY: the hook runs in the forked child before `exec`; it makes `dup2` / `fcntl`
    // calls only, which are async-signal-safe and allocate nothing.
    unsafe { cmd.pre_exec(move || to_fd3(fd)) };
}

fn to_fd3(fd: RawFd) -> std::io::Result<()> {
    if fd != FD {
        // SAFETY: `dup2` on two descriptor numbers; the new one is not close-on-exec.
        if unsafe { libc::dup2(fd, FD) } < 0 {
            return Err(std::io::Error::last_os_error());
        }
        return Ok(());
    }
    // already fd 3: `dup2` would leave it close-on-exec, so the flag is cleared instead
    // SAFETY: `fcntl` on a descriptor number; no pointers.
    let flags = unsafe { libc::fcntl(FD, libc::F_GETFD) };
    if flags < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: as above.
    if unsafe { libc::fcntl(FD, libc::F_SETFD, flags & !libc::FD_CLOEXEC) } < 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// In the child, first thing: fd 3 as a `File`, made close-on-exec; `None` when fd 3 is not
/// open. Call it once: the `File` owns the descriptor.
pub fn take_fd3() -> Option<File> {
    // SAFETY: `fcntl` on a descriptor number; no pointers.
    let flags = unsafe { libc::fcntl(FD, libc::F_GETFD) };
    if flags < 0 {
        return None;
    }
    // SAFETY: as above.
    if unsafe { libc::fcntl(FD, libc::F_SETFD, flags | libc::FD_CLOEXEC) } < 0 {
        return None;
    }
    // SAFETY: fd 3 is open (F_GETFD succeeded) and nothing else in this process owns it: the
    // reaper takes it once, before anything else runs.
    Some(unsafe { File::from_raw_fd(FD) })
}
