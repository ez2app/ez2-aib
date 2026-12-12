//! Being asked to stop (Ctrl-C, a closed window, a plain `kill`) as a word the program reads
//! itself, so it puts back what it changed before it ends (aib-knife in place, afb95 12-12 M2).
//!
//! [`catch`] only records: no work is done in a handler (ADR 0008). [`crate::run_group`] looks at
//! it while a command runs and stops the command's whole tree. A hard kill (`SIGKILL`, End task,
//! a power cut) is seen by nobody, and Ctrl-\\ (`SIGQUIT`) is left to end the program at once: what must survive that is noted on the disk first.

use std::sync::atomic::{AtomicBool, Ordering};

static ASKED: AtomicBool = AtomicBool::new(false);

/// Whether this process was asked to stop since [`catch`].
pub fn asked() -> bool {
    ASKED.load(Ordering::SeqCst)
}

#[cfg(unix)]
extern "C" fn note(_signal: i32) {
    ASKED.store(true, Ordering::SeqCst);
}

/// From here on `SIGINT`, `SIGTERM` and `SIGHUP` (unless it was ignored: `nohup`) are recorded and
/// end nothing themselves. A program started later has its own again: `exec` sets them back.
#[cfg(unix)]
pub fn catch() -> std::io::Result<()> {
    const SIGHUP: i32 = 1;
    const SIGINT: i32 = 2;
    const SIGTERM: i32 = 15;
    const SIG_IGN: usize = 1;
    const SIG_ERR: usize = usize::MAX;
    unsafe extern "C" {
        fn signal(signal: i32, handler: usize) -> usize;
    }
    let ours = note as *const () as usize;
    for s in [SIGINT, SIGTERM, SIGHUP] {
        // SAFETY: `note` is an `extern "C" fn(i32)` that only stores to an atomic, which is
        // async-signal-safe; it lives as long as the program.
        let was = unsafe { signal(s, ours) };
        if was == SIG_ERR {
            return Err(std::io::Error::last_os_error());
        }
        if s == SIGHUP && was == SIG_IGN {
            // SAFETY: the same call, back to what it was.
            let _ = unsafe { signal(s, SIG_IGN) };
        }
    }
    Ok(())
}

/// Ctrl-C and Ctrl-Break are recorded and end nothing themselves. A closed window, a log-off or a
/// shutdown is recorded too; Windows ends the process once the handler returns, so it does not:
/// the program ends itself, or Windows does after its own limit (about 5 s).
#[cfg(windows)]
pub fn catch() -> std::io::Result<()> {
    use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
    // SAFETY: `note` has the handler's signature, only stores to an atomic (and sleeps) and lives
    // as long as the program.
    let ok = unsafe { SetConsoleCtrlHandler(Some(note), 1) };
    if ok == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(windows)]
#[allow(clippy::disallowed_methods)] // the handler's own thread, waiting for the process to end
unsafe extern "system" fn note(kind: u32) -> windows_sys::core::BOOL {
    use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, CTRL_C_EVENT};
    ASKED.store(true, Ordering::SeqCst);
    if kind == CTRL_C_EVENT || kind == CTRL_BREAK_EVENT {
        return 1;
    }
    loop {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}
