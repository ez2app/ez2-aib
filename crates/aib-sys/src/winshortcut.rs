//! "AIB" shortcuts on the desktop and in the Start menu (ebab8 11-26 12:20, Andy「要最快讓用戶一鍵
//! 可用」): after the setup the customer had no way back to the workbench but typing
//! `aibd.exe ctl web` into cmd. The shortcut runs exactly that.
//!
//! Windows only: `SHGetKnownFolderPath` (Desktop / Programs, so a desktop moved to OneDrive is
//! still found), `IShellLinkW` + `IPersistFile` to write and read a `.lnk`. A shortcut is a file
//! the same account can write anyway: it is no new power, and nothing reads it but the shell.
//! Which shortcut is ours (and may be replaced or removed) is decided by the setup from
//! [`read`]; this module never deletes.

use std::path::{Path, PathBuf};

/// The desktop and the Start menu's Programs folder of this user.
#[cfg(windows)]
pub fn folders() -> Result<Vec<PathBuf>, String> {
    use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Programs};
    Ok(vec![
        known(&FOLDERID_Desktop).map_err(|e| format!("desktop folder: {e}"))?,
        known(&FOLDERID_Programs).map_err(|e| format!("Start menu folder: {e}"))?,
    ])
}

/// One program folder the OS reports (ebab8 11-27, 3e53b REVIEW-acu N2: asked of the OS, not read
/// from the environment): `ProgramFiles`, `ProgramFiles(x86)`, `ProgramData`, `LOCALAPPDATA` or `APPDATA` (the
/// roaming one, where npm keeps its global folder: 3e53b REVIEW-copilotnode N2); any other name,
/// or a folder the OS does not give, is `None`.
#[cfg(windows)]
pub fn program_folder(name: &str) -> Option<PathBuf> {
    use windows::Win32::UI::Shell::{
        FOLDERID_LocalAppData, FOLDERID_ProgramData, FOLDERID_ProgramFiles,
        FOLDERID_ProgramFilesX86, FOLDERID_RoamingAppData,
    };
    let id = match name {
        "ProgramFiles" => &FOLDERID_ProgramFiles,
        "ProgramFiles(x86)" => &FOLDERID_ProgramFilesX86,
        "LOCALAPPDATA" => &FOLDERID_LocalAppData,
        "APPDATA" => &FOLDERID_RoamingAppData,
        // where Windows' own OpenSSH keeps its files: ssh.exe does not start without the name
        // (aibd host_ssh::system_env, andywin 11-29; hosts::child_env, 3e53b REVIEW-ez2stack-card L3)
        "ProgramData" => &FOLDERID_ProgramData,
        _ => return None,
    };
    known(id).ok()
}

/// No program folders off Windows.
#[cfg(not(windows))]
pub fn program_folder(_: &str) -> Option<PathBuf> {
    None
}

/// This user's profile folder as the OS reports it (`FOLDERID_Profile`): the skills page's home
/// on Windows (DESIGN-skill-manage-ebab8-1127: asked of the OS, not read from the environment,
/// as 3e53b REVIEW-acu N2).
#[cfg(windows)]
pub fn profile_folder() -> Option<PathBuf> {
    use windows::Win32::UI::Shell::FOLDERID_Profile;
    known(&FOLDERID_Profile).ok()
}

/// No profile folder asked of the OS off Windows.
#[cfg(not(windows))]
pub fn profile_folder() -> Option<PathBuf> {
    None
}

/// This user's Videos folder as the OS reports it (`FOLDERID_Videos`): disk-clean lists its
/// size only (DESIGN-diskclean-release-leftovers-ebab8-1128 r3 2).
#[cfg(windows)]
pub fn videos_folder() -> Option<PathBuf> {
    use windows::Win32::UI::Shell::FOLDERID_Videos;
    known(&FOLDERID_Videos).ok()
}

/// No Videos folder asked of the OS off Windows (macOS has `~/Movies`).
#[cfg(not(windows))]
pub fn videos_folder() -> Option<PathBuf> {
    None
}

/// Write the shortcut `link` to `exe` with `args`, working folder = `exe`'s folder. Nothing else
/// is set (no hotkey, no run-as, no icon or text of ours: the shell shows `exe`'s own icon;
/// 3e53b PREREAD-win-shortcut-wake r1).
#[cfg(windows)]
pub fn make(link: &Path, exe: &Path, args: &str) -> Result<(), String> {
    use windows::core::{Interface, HSTRING};
    use windows::Win32::System::Com::IPersistFile;
    let _com = Com::init();
    let l = shell_link()?;
    let dir = exe.parent().unwrap_or(exe);
    // SAFETY: `l` is a live IShellLinkW; the string is an owned HSTRING that outlives the call
    // (same for the two calls below).
    unsafe { l.SetPath(&HSTRING::from(exe)) }.map_err(|e| format!("path: {e}"))?;
    // SAFETY: as above.
    unsafe { l.SetArguments(&HSTRING::from(args)) }.map_err(|e| format!("arguments: {e}"))?;
    // SAFETY: as above.
    unsafe { l.SetWorkingDirectory(&HSTRING::from(dir)) }.map_err(|e| format!("folder: {e}"))?;
    let f: IPersistFile = l.cast().map_err(|e| format!("save: {e}"))?;
    // SAFETY: `f` is the same object's IPersistFile; the file name is an owned HSTRING.
    unsafe { f.Save(&HSTRING::from(link), true) }.map_err(|e| format!("save: {e}"))
}

/// The target and arguments written in the shortcut `link` (as written, not expanded).
#[cfg(windows)]
pub fn read(link: &Path) -> Result<(PathBuf, String), String> {
    use windows::core::{Interface, HSTRING};
    use windows::Win32::System::Com::{IPersistFile, STGM_READ};
    let _com = Com::init();
    let l = shell_link()?;
    let f: IPersistFile = l.cast().map_err(|e| format!("load: {e}"))?;
    // SAFETY: `f` is a live IPersistFile; the file name is an owned HSTRING.
    unsafe { f.Load(&HSTRING::from(link), STGM_READ) }.map_err(|e| format!("load: {e}"))?;
    let mut path = vec![0u16; 32768];
    let mut args = vec![0u16; 32768];
    // SAFETY: `path` is writable for its whole length; no find data is asked for.
    // 4 = SLGP_RAWPATH: the path as written, environment variables not expanded.
    unsafe { l.GetPath(&mut path, std::ptr::null_mut(), 4) }.map_err(|e| format!("target: {e}"))?;
    // SAFETY: `args` is writable for its whole length.
    unsafe { l.GetArguments(&mut args) }.map_err(|e| format!("arguments: {e}"))?;
    Ok((PathBuf::from(wide(&path)), wide(&args)))
}

/// No shortcuts off Windows.
#[cfg(not(windows))]
pub fn folders() -> Result<Vec<PathBuf>, String> {
    Err("not_windows".into())
}

/// No shortcuts off Windows.
#[cfg(not(windows))]
pub fn make(_: &Path, _: &Path, _: &str) -> Result<(), String> {
    Err("not_windows".into())
}

/// No shortcuts off Windows.
#[cfg(not(windows))]
pub fn read(_: &Path) -> Result<(PathBuf, String), String> {
    Err("not_windows".into())
}

/// The text up to the first NUL.
#[cfg(windows)]
fn wide(b: &[u16]) -> String {
    let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf16_lossy(&b[..n])
}

#[cfg(windows)]
fn shell_link() -> Result<windows::Win32::UI::Shell::IShellLinkW, String> {
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::ShellLink;
    // SAFETY: the shell's own in-process ShellLink class; COM is initialised by the caller.
    unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }
        .map_err(|e| format!("shell link: {e}"))
}

#[cfg(windows)]
fn known(id: &windows::core::GUID) -> Result<PathBuf, String> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{SHGetKnownFolderPath, KF_FLAG_DEFAULT};
    // SAFETY: `id` is a known-folder GUID; the returned string is freed once below.
    let p =
        unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.map_err(|e| e.to_string())?;
    // SAFETY: `p` is the NUL-terminated string the call returned.
    let s = unsafe { p.to_string() };
    // SAFETY: `p` was allocated by the shell with CoTaskMemAlloc and is freed exactly once.
    unsafe { CoTaskMemFree(Some(p.0 as *const core::ffi::c_void)) };
    s.map(PathBuf::from).map_err(|e| e.to_string())
}

/// COM for this thread while it lives; uninitialised only when this call initialised it.
#[cfg(windows)]
struct Com(bool);

#[cfg(windows)]
impl Com {
    fn init() -> Com {
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
        // SAFETY: plain call; S_OK / S_FALSE are paired with CoUninitialize in Drop, a thread
        // already in another apartment (RPC_E_CHANGED_MODE) is used as it is.
        Com(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
    }
}

#[cfg(windows)]
impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: pairs the successful CoInitializeEx above on this same thread.
            unsafe { windows::Win32::System::Com::CoUninitialize() };
        }
    }
}
