//! What the clean-install check needs from aibd (DESIGN-clean-check-aibd-cmds-c2f0b-1128 r0 + §G;
//! 3e53b PRE-READ-clean-check-aibd-cmds-3e53b-1128 0/0/2/3):
//!
//! - `aibd setup --status [--json]` (Windows): what the setup left on this account, read only
//!   ([`status`]): the Run value, the Settings > Apps entry, the installed program, a running
//!   aibd. No window, nothing written or started, no token.
//! - `aibd ctl pair-key remove --test-dir D` ([`remove_test_key`]): the pairing key of a test
//!   folder the check made, and only that one. Seven refusals, then (Windows) the Windows Hello
//!   key is deleted and looked for again before the two files go.
//!
//! Threat model (§C): the refusals are against slips, not a defence — the same account can
//! delete the real key files or write a marker anywhere. What they do hold: the default folder
//! and the real key's name are never touched through this command. Losing the real key only
//! means pairing again; nobody gains anything, so no owner check is asked.
use std::path::{Path, PathBuf};

/// The marker the check writes in its test data folder (S1); a real folder never has it.
pub const MARKER: &str = "CLEAN-CHECK";
/// Its first line starts with this, then the check's run id.
pub const MARKER_HEAD: &str = "aib clean-install test ";
/// A Windows Hello pairing key's name (`aibd ctl pair-key init`): this plus 32 hex digits.
pub const KEY_NAME_PREFIX: &str = "aibd-pair-";

/// What removing a test key needs from the machine; tests hand in a stand-in.
pub trait KeyOps {
    /// Is `p` a symbolic link, junction or other reparse point (not followed)?
    fn is_link(&self, p: &Path) -> bool;
    /// `p` with every link resolved, if it exists.
    fn canonical(&self, p: &Path) -> Option<PathBuf>;
    /// The marker's first line, if the file is there.
    fn marker(&self, data: &Path) -> Option<String>;
    /// Does an aibd hold this folder (its lock, or health answering at its run info)?
    fn running(&self, data: &Path) -> bool;
    /// `key.blob` of `<data>/pair-key`, when both key files are there and this account's own.
    fn key_blob(&self, data: &Path) -> Result<Vec<u8>, &'static str>;
    /// Delete the platform key named by `blob` (Windows Hello); nothing on macOS.
    fn delete_key(&self, blob: &[u8]) -> Result<(), String>;
    /// Can the key named by `blob` still be opened (Windows); always false on macOS.
    fn key_still_there(&self, blob: &[u8]) -> bool;
    /// Remove the two key files of `<data>/pair-key`.
    fn remove_files(&self, data: &Path) -> Result<(), String>;
}

/// Why a removal was refused (the line says the code first).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    NotAbsolute,
    Link(PathBuf),
    DefaultUnknown,
    IsDefault,
    NotNamedTwice,
    NoMarker,
    Running,
    NoKey(&'static str),
    BadKeyName,
    SameAsReal,
    StillThere,
    DeleteFailed(String),
}

impl Refused {
    pub fn code(&self) -> &'static str {
        match self {
            Refused::NotAbsolute => "test_dir_not_absolute",
            Refused::Link(_) => "test_dir_link",
            Refused::DefaultUnknown => "test_dir_default_unknown",
            Refused::IsDefault => "test_dir_is_default",
            Refused::NotNamedTwice => "test_dir_not_named_twice",
            Refused::NoMarker => "test_dir_no_marker",
            Refused::Running => "test_dir_aibd_running",
            Refused::NoKey(_) => "test_dir_no_key",
            Refused::BadKeyName => "test_key_bad_name",
            Refused::SameAsReal => "test_key_same_as_real",
            Refused::StillThere => "test_key_still_there",
            Refused::DeleteFailed(_) => "test_key_delete_failed",
        }
    }

    pub fn line(&self) -> String {
        let why = match self {
            Refused::NotAbsolute => "the test folder must be an absolute path".to_string(),
            Refused::Link(p) => format!("{} is a link or junction", p.display()),
            Refused::DefaultUnknown => {
                "aibd's default data folder is not known here, so nothing is compared".to_string()
            }
            Refused::IsDefault => {
                "this is aibd's default data folder, or in it, or holds it".to_string()
            }
            Refused::NotNamedTwice => {
                "--test-dir and AIBD_DATA_DIR must both name this same folder".to_string()
            }
            Refused::NoMarker => format!("no {MARKER} marker from the clean-install check"),
            Refused::Running => "an aibd still runs on this folder; stop it first".to_string(),
            Refused::NoKey(why) => format!("no key of this account's own here ({why})"),
            Refused::BadKeyName => format!("the key name is not {KEY_NAME_PREFIX}<32 hex>"),
            Refused::SameAsReal => {
                "this key has the same name as the default folder's key".to_string()
            }
            Refused::StillThere => "the key still opens after it was deleted".to_string(),
            Refused::DeleteFailed(e) => format!("could not delete the key: {e}"),
        };
        format!("PAIR-KEY refused {}: {why}", self.code())
    }
}

/// Same folder? Windows paths do not care about case.
fn same(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

/// Is `inner` `outer` or inside it?
fn within(inner: &Path, outer: &Path) -> bool {
    inner.ancestors().any(|a| same(a, outer))
}

/// A Windows Hello key name `aibd ctl pair-key init` makes.
pub fn key_name_ok(blob: &[u8]) -> bool {
    blob.strip_prefix(KEY_NAME_PREFIX.as_bytes())
        .is_some_and(|h| h.len() == 32 && h.iter().all(|b| b.is_ascii_hexdigit()))
}

/// The default data folder to keep away from (3e53b REVIEW L1): on macOS `directories` builds
/// it from `$HOME`, and the clean-install check runs with `HOME=<run>/home`, so the folder is
/// built here from the account's own home (`getpwuid_r`) instead; elsewhere the platform's
/// answer stands (Windows Known Folders do not read the environment).
pub fn default_to_keep(
    macos: bool,
    account_home: Option<&Path>,
    platform_default: Option<PathBuf>,
) -> Option<PathBuf> {
    if macos {
        account_home.map(|h| h.join("Library/Application Support/app.Ez2.AIB"))
    } else {
        platform_default
    }
}

/// `aibd ctl pair-key remove --test-dir D`: the test key of `d`, or why not.
///
/// `data_env` is `AIBD_DATA_DIR`, `default` the platform's default data folder; `windows` says
/// whether the key is a Windows Hello key (its name is checked, it is deleted and looked for).
pub fn remove_test_key(
    d: &Path,
    data_env: Option<&Path>,
    default: Option<&Path>,
    windows: bool,
    ops: &dyn KeyOps,
) -> Result<String, Refused> {
    // 1. absolute, and no link on the way
    if !d.is_absolute() {
        return Err(Refused::NotAbsolute);
    }
    if let Some(l) = d.ancestors().find(|a| ops.is_link(a)) {
        return Err(Refused::Link(l.to_path_buf()));
    }
    let here = ops.canonical(d).ok_or(Refused::NoKey("pair_key_missing"))?;
    // 2. never the default folder, in it, or above it; no default known ⇒ nothing to compare
    // against, so nothing is removed (3e53b REVIEW L2)
    let default = default.ok_or(Refused::DefaultUnknown)?;
    let def = ops
        .canonical(default)
        .unwrap_or_else(|| default.to_path_buf());
    if within(&here, &def) || within(&def, &here) {
        return Err(Refused::IsDefault);
    }
    // 3. named twice
    let env = data_env.and_then(|e| ops.canonical(e));
    if !env.as_deref().is_some_and(|e| same(e, &here)) {
        return Err(Refused::NotNamedTwice);
    }
    // 4. the check's marker
    if !ops.marker(&here).is_some_and(|l| {
        l.strip_prefix(MARKER_HEAD)
            .is_some_and(|rid| !rid.trim().is_empty())
    }) {
        return Err(Refused::NoMarker);
    }
    // 5. nothing runs on it
    if ops.running(&here) {
        return Err(Refused::Running);
    }
    // 6. the key files are this account's own
    let blob = ops.key_blob(&here).map_err(Refused::NoKey)?;
    if windows && !key_name_ok(&blob) {
        return Err(Refused::BadKeyName);
    }
    // 7. §G L1: a test key.blob written with the real key's name would delete the real key
    if ops.key_blob(default).is_ok_and(|real| real == blob) {
        return Err(Refused::SameAsReal);
    }
    if windows {
        ops.delete_key(&blob).map_err(Refused::DeleteFailed)?;
        if ops.key_still_there(&blob) {
            return Err(Refused::StillThere);
        }
    }
    ops.remove_files(&here).map_err(Refused::DeleteFailed)?;
    Ok("PAIR-KEY removed (test folder)".to_string())
}

/// Who holds a value the setup writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Held {
    None,
    Ours,
    /// Somebody else's: the value itself.
    Other(String),
}

impl Held {
    fn of(v: Option<String>, ours: &str) -> Held {
        match v {
            None => Held::None,
            Some(v) if v == ours => Held::Ours,
            Some(v) => Held::Other(v),
        }
    }
    fn word(&self) -> &'static str {
        match self {
            Held::None => "none",
            Held::Ours => "ours",
            Held::Other(_) => "other",
        }
    }
}

/// `aibd setup --status`: what the setup left on this account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub run: Held,
    pub uninstall: Held,
    /// SHA-256 (hex) of the installed program, when it is there.
    pub installed: Option<String>,
    pub running: bool,
}

/// Read it: `run` / `uninstall` against what [`crate::winsetup`] writes for `p`.
pub fn status(
    p: &crate::winsetup::Places,
    ops: &dyn crate::winsetup::Ops,
    running: bool,
) -> Result<Status, String> {
    let c = crate::winsetup::commands(p)?;
    // an older setup's value (the quoted aibd.exe) is ours too (無終端機第 4 段)
    let run = match ops.run_get(crate::winsetup::RUN_NAME)? {
        Some(v) if c.run_ours(&v) => Held::Ours,
        v => Held::of(v, &c.run),
    };
    let uninstall = Held::of(
        ops.settings_get("UninstallString")?,
        &crate::winsetup::uninstall_command(&c.exe),
    );
    let installed = if ops.exists(&p.exe) {
        Some(ops.hash(&p.exe)?)
    } else {
        None
    };
    Ok(Status {
        run,
        uninstall,
        installed,
        running,
    })
}

fn sha8(s: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(s.as_bytes())
        .iter()
        .take(4)
        .map(|b| format!("{b:02x}"))
        .collect()
}

impl Status {
    /// The JSON line: somebody else's value only as its kind and the first 8 hex of its
    /// SHA-256 (§G Q3); the program version is not read (running it is not this command's).
    pub fn json(&self) -> serde_json::Value {
        let held = |h: &Held| match h {
            Held::Other(v) => serde_json::json!({"kind": "other", "sha8": sha8(v)}),
            h => serde_json::json!({"kind": h.word()}),
        };
        serde_json::json!({
            "run": held(&self.run),
            "uninstall": held(&self.uninstall),
            "installed": self.installed.as_ref().map(|s| serde_json::json!({"sha256": s, "version": "unknown"})),
            "running": self.running,
        })
    }

    /// The terminal lines: somebody else's value shows its first 80 characters.
    pub fn lines(&self) -> Vec<String> {
        let held = |name: &str, h: &Held| match h {
            Held::Other(v) => format!("{name}: other ({})", v.chars().take(80).collect::<String>()),
            h => format!("{name}: {}", h.word()),
        };
        vec![
            held("run value AIB", &self.run),
            held("Settings > Apps entry", &self.uninstall),
            match &self.installed {
                Some(s) => format!("installed program: there, SHA-256 {s}"),
                None => "installed program: none".to_string(),
            },
            format!(
                "running aibd: {}",
                if self.running { "answers" } else { "none" }
            ),
        ]
    }

    /// Nothing of the setup is on this account.
    pub fn clean(&self) -> bool {
        self.run == Held::None
            && self.uninstall == Held::None
            && self.installed.is_none()
            && !self.running
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::{HashMap, HashSet};

    #[derive(Default)]
    struct Fake {
        links: HashSet<PathBuf>,
        markers: HashMap<PathBuf, String>,
        running: HashSet<PathBuf>,
        blobs: HashMap<PathBuf, Vec<u8>>,
        /// key names that open (Windows Hello)
        keys: RefCell<HashSet<Vec<u8>>>,
        /// delete answers ok but leaves the key
        sticky: bool,
        removed: RefCell<Vec<PathBuf>>,
        deleted: RefCell<Vec<Vec<u8>>>,
    }

    impl KeyOps for Fake {
        fn is_link(&self, p: &Path) -> bool {
            self.links.contains(p)
        }
        fn canonical(&self, p: &Path) -> Option<PathBuf> {
            Some(p.to_path_buf())
        }
        fn marker(&self, d: &Path) -> Option<String> {
            self.markers.get(d).cloned()
        }
        fn running(&self, d: &Path) -> bool {
            self.running.contains(d)
        }
        fn key_blob(&self, d: &Path) -> Result<Vec<u8>, &'static str> {
            self.blobs.get(d).cloned().ok_or("pair_key_missing")
        }
        fn delete_key(&self, blob: &[u8]) -> Result<(), String> {
            self.deleted.borrow_mut().push(blob.to_vec());
            if !self.sticky {
                self.keys.borrow_mut().remove(blob);
            }
            Ok(())
        }
        fn key_still_there(&self, blob: &[u8]) -> bool {
            self.keys.borrow().contains(blob)
        }
        fn remove_files(&self, d: &Path) -> Result<(), String> {
            self.removed.borrow_mut().push(d.to_path_buf());
            Ok(())
        }
    }

    /// An absolute path on the platform the test runs on (Windows needs a drive).
    fn abs(p: &str) -> String {
        format!("{}{p}", if cfg!(windows) { "C:" } else { "" })
    }
    fn test_dir() -> String {
        abs("/w/clean-1/data")
    }
    fn real_dir() -> String {
        abs("/home/me/AIB")
    }
    const TEST_KEY: &[u8] = b"aibd-pair-00112233445566778899aabbccddeeff";
    const REAL_KEY: &[u8] = b"aibd-pair-ffeeddccbbaa99887766554433221100";

    fn ready() -> Fake {
        let mut f = Fake::default();
        f.markers
            .insert(test_dir().into(), format!("{MARKER_HEAD}1128-170000-1"));
        f.blobs.insert(test_dir().into(), TEST_KEY.to_vec());
        f.blobs.insert(real_dir().into(), REAL_KEY.to_vec());
        f.keys.borrow_mut().insert(TEST_KEY.to_vec());
        f.keys.borrow_mut().insert(REAL_KEY.to_vec());
        f
    }

    fn go(f: &Fake, d: &str, env: Option<&str>, win: bool) -> Result<String, Refused> {
        remove_test_key(
            Path::new(d),
            env.map(Path::new),
            Some(Path::new(&real_dir())),
            win,
            f,
        )
    }

    #[test]
    fn a_test_key_is_deleted_looked_for_and_then_its_files_go() {
        let f = ready();
        assert_eq!(
            go(&f, &test_dir(), Some(&test_dir()), true).unwrap(),
            "PAIR-KEY removed (test folder)"
        );
        assert_eq!(*f.deleted.borrow(), vec![TEST_KEY.to_vec()]);
        assert_eq!(*f.removed.borrow(), vec![PathBuf::from(test_dir())]);
        assert!(f.keys.borrow().contains(REAL_KEY));
        // macOS: only the files (the Secure Enclave key is not kept anywhere)
        let f = ready();
        assert!(go(&f, &test_dir(), Some(&test_dir()), false).is_ok());
        assert!(f.deleted.borrow().is_empty());
        assert_eq!(f.removed.borrow().len(), 1);
    }

    #[test]
    fn the_default_folder_is_never_a_test_folder() {
        let mut f = ready();
        f.markers
            .insert(real_dir().into(), format!("{MARKER_HEAD}planted"));
        for d in [real_dir(), abs("/home/me/AIB/sub"), abs("/home/me")] {
            let d = d.as_str();
            let mut g = ready();
            g.markers.insert(d.into(), format!("{MARKER_HEAD}planted"));
            g.blobs.insert(d.into(), TEST_KEY.to_vec());
            assert_eq!(go(&g, d, Some(d), true), Err(Refused::IsDefault), "{d}");
            assert!(g.removed.borrow().is_empty() && g.deleted.borrow().is_empty());
        }
        assert_eq!(
            go(&f, &real_dir(), Some(&real_dir()), false),
            Err(Refused::IsDefault)
        );
    }

    #[test]
    fn no_known_default_folder_no_removal() {
        let f = ready();
        assert_eq!(
            remove_test_key(
                Path::new(&test_dir()),
                Some(Path::new(&test_dir())),
                None,
                true,
                &f,
            ),
            Err(Refused::DefaultUnknown)
        );
        assert!(f.removed.borrow().is_empty() && f.deleted.borrow().is_empty());
    }

    #[test]
    fn the_folder_kept_away_from_is_the_accounts_own_not_homes() {
        // the check runs with HOME=<run>/home: the platform answer would point there
        let from_home = Some(PathBuf::from(
            "/w/clean-1/home/Library/Application Support/app.Ez2.AIB",
        ));
        assert_eq!(
            default_to_keep(true, Some(Path::new("/Users/me")), from_home.clone()),
            Some(PathBuf::from(
                "/Users/me/Library/Application Support/app.Ez2.AIB"
            ))
        );
        assert_eq!(default_to_keep(true, None, from_home.clone()), None);
        assert_eq!(
            default_to_keep(false, Some(Path::new("/Users/me")), from_home.clone()),
            from_home
        );
    }

    #[test]
    fn the_folder_must_be_named_twice() {
        let f = ready();
        assert_eq!(go(&f, &test_dir(), None, true), Err(Refused::NotNamedTwice));
        assert_eq!(
            go(&f, &test_dir(), Some(&abs("/w/clean-2/data")), true),
            Err(Refused::NotNamedTwice)
        );
        assert!(f.removed.borrow().is_empty());
    }

    #[test]
    fn no_marker_no_removal() {
        let mut f = ready();
        f.markers.clear();
        assert_eq!(
            go(&f, &test_dir(), Some(&test_dir()), true),
            Err(Refused::NoMarker)
        );
        f.markers.insert(test_dir().into(), MARKER_HEAD.to_string());
        assert_eq!(
            go(&f, &test_dir(), Some(&test_dir()), true),
            Err(Refused::NoMarker)
        );
        f.markers
            .insert(test_dir().into(), "aib clean install test 1".to_string());
        assert_eq!(
            go(&f, &test_dir(), Some(&test_dir()), true),
            Err(Refused::NoMarker)
        );
        assert!(f.removed.borrow().is_empty());
    }

    #[test]
    fn a_running_aibd_keeps_its_key() {
        let mut f = ready();
        f.running.insert(test_dir().into());
        assert_eq!(
            go(&f, &test_dir(), Some(&test_dir()), true),
            Err(Refused::Running)
        );
        assert!(f.deleted.borrow().is_empty() && f.removed.borrow().is_empty());
    }

    #[test]
    fn a_relative_or_linked_folder_is_refused() {
        let f = ready();
        assert_eq!(
            go(&f, "w/data", Some("w/data"), true),
            Err(Refused::NotAbsolute)
        );
        let mut f = ready();
        f.links.insert(abs("/w").into());
        assert_eq!(
            go(&f, &test_dir(), Some(&test_dir()), true),
            Err(Refused::Link(abs("/w").into()))
        );
    }

    #[test]
    fn a_test_key_named_like_the_real_one_is_refused() {
        let mut f = ready();
        f.blobs.insert(test_dir().into(), REAL_KEY.to_vec());
        for win in [true, false] {
            assert_eq!(
                go(&f, &test_dir(), Some(&test_dir()), win),
                Err(Refused::SameAsReal)
            );
        }
        assert!(f.deleted.borrow().is_empty() && f.removed.borrow().is_empty());
        assert!(f.keys.borrow().contains(REAL_KEY));
        // a Windows key name that is not one aibd makes
        let mut f = ready();
        f.blobs
            .insert(test_dir().into(), b"Microsoft Passport key".to_vec());
        assert_eq!(
            go(&f, &test_dir(), Some(&test_dir()), true),
            Err(Refused::BadKeyName)
        );
    }

    #[test]
    fn a_key_still_there_after_delete_is_a_failure() {
        let mut f = ready();
        f.sticky = true;
        assert_eq!(
            go(&f, &test_dir(), Some(&test_dir()), true),
            Err(Refused::StillThere)
        );
        // the files stay, so the check can say what is left
        assert!(f.removed.borrow().is_empty());
    }

    struct Setup {
        run: Option<String>,
        entry: Option<String>,
        exe: bool,
    }

    impl crate::winsetup::Ops for Setup {
        fn elevated(&self) -> Result<bool, String> {
            Ok(false)
        }
        fn exists(&self, _: &Path) -> bool {
            self.exe
        }
        fn is_link(&self, _: &Path) -> bool {
            false
        }
        fn same_file(&self, _: &Path, _: &Path) -> bool {
            false
        }
        fn make_dir(&self, _: &Path) -> Result<(), String> {
            panic!("status writes nothing")
        }
        fn copy_new(&self, _: &Path, _: &Path) -> Result<String, String> {
            panic!("status writes nothing")
        }
        fn hash(&self, _: &Path) -> Result<String, String> {
            Ok("ab".repeat(32))
        }
        fn remove(&self, _: &Path) {
            panic!("status writes nothing")
        }
        fn rename(&self, _: &Path, _: &Path) -> Result<(), String> {
            panic!("status writes nothing")
        }
        fn hello_ready(&self) -> Result<(), String> {
            panic!("status asks nothing")
        }
        fn run_get(&self, _: &str) -> Result<Option<String>, String> {
            Ok(self.run.clone())
        }
        fn run_set(&self, _: &str, _: &str) -> Result<(), String> {
            panic!("status writes nothing")
        }
        fn run_delete_if(&self, _: &str, _: &str) -> Result<bool, String> {
            panic!("status writes nothing")
        }
        fn healthy(&self) -> bool {
            false
        }
        fn ask_end_running(&self, _: &str) -> bool {
            panic!("status asks nothing")
        }
        fn end_running(&self, _: &Path) -> Result<(), String> {
            panic!("status ends nothing")
        }
        fn start(&self, _: &Path) -> Result<(), String> {
            panic!("status starts nothing")
        }
        fn pace(&self, _: std::time::Duration) {}
        fn open_page(&self) -> Result<(), String> {
            panic!("status opens nothing")
        }
        fn settings_get(&self, _: &str) -> Result<Option<String>, String> {
            Ok(self.entry.clone())
        }
        fn settings_set(&self, _: &str, _: &str) -> Result<(), String> {
            panic!("status writes nothing")
        }
        fn settings_delete_if(&self, _: &str, _: &str) -> Result<bool, String> {
            panic!("status writes nothing")
        }
        fn remove_dir_if_empty(&self, _: &Path) {
            panic!("status removes nothing")
        }
        fn shortcut_dirs(&self) -> Result<Vec<PathBuf>, String> {
            panic!("status reads no shortcut")
        }
        fn shortcut_read(&self, _: &Path) -> Result<(PathBuf, String), String> {
            panic!("status reads no shortcut")
        }
        fn shortcut_make(&self, _: &Path, _: &Path, _: &str) -> Result<(), String> {
            panic!("status writes nothing")
        }
        fn path_env(&self) -> Option<std::ffi::OsString> {
            None
        }
        fn env_var(&self, _: &str) -> Option<String> {
            None
        }
        fn user_path_read(&self) -> Result<Option<(String, aib_sys::winrun::PathKind)>, String> {
            Ok(None)
        }
        fn user_path_write(
            &self,
            _: &str,
            _: aib_sys::winrun::PathKind,
            _: Option<(&str, aib_sys::winrun::PathKind)>,
        ) -> Result<(), String> {
            panic!("status writes nothing")
        }
        fn env_changed(&self) {
            panic!("status changes nothing")
        }
        fn note_read(&self, _: &Path) -> Option<String> {
            None
        }
        fn note_write(&self, _: &Path, _: &str) -> Result<(), String> {
            panic!("status writes nothing")
        }
        fn starter(&self) -> crate::winstart::Starter {
            crate::winstart::embedded()
        }
        fn write_new(&self, _: &Path, _: &[u8]) -> Result<String, String> {
            panic!("status writes nothing")
        }
    }

    #[test]
    fn a_run_value_not_ours_is_said_so() {
        // the Windows places written out, so the Run value (a quoted Windows path) is the same
        // on every platform the test runs on
        let w = |s: &str| PathBuf::from(format!(r"C:\Users\t\AppData\Local{s}"));
        let p = crate::winsetup::Places {
            base: w(""),
            dir: w(r"\AIB"),
            exe: w(r"\AIB\aibd.exe"),
            new: w(r"\AIB\aibd.exe.new"),
            prev: w(r"\AIB\aibd.exe.prev"),
            aib: w(r"\AIB\aib.exe"),
            aib_new: w(r"\AIB\aib.exe.new"),
            path_note: w(r"\AIB\aib-path.txt"),
            installed_at: w(r"\AIB\installed-at.json"),
            start: w(r"\AIB\aib-start.exe"),
            start_new: w(r"\AIB\aib-start.exe.new"),
        };
        let c = crate::winsetup::commands(&p).unwrap();
        assert_eq!(
            c.run, r#""C:\Users\t\AppData\Local\AIB\aib-start.exe" --signin"#,
            "reason: run_is_the_starter"
        );
        // today's value and an older setup's (the quoted aibd.exe) are both ours
        for run in [c.run.clone(), c.exe.clone()] {
            let s = status(
                &p,
                &Setup {
                    run: Some(run.clone()),
                    entry: Some(crate::winsetup::uninstall_command(&c.exe)),
                    exe: true,
                },
                true,
            )
            .unwrap();
            assert_eq!(
                (s.run.clone(), s.uninstall.clone()),
                (Held::Ours, Held::Ours),
                "reason: ours {run}"
            );
            assert!(!s.clean());
        }
        let other = format!("\"C:\\Other\\aib.exe\" {}", "x".repeat(200));
        let s = status(
            &p,
            &Setup {
                run: Some(other.clone()),
                entry: None,
                exe: false,
            },
            false,
        )
        .unwrap();
        assert_eq!(s.run, Held::Other(other.clone()));
        assert!(!s.clean());
        // the JSON keeps only the kind and 8 hex of somebody else's value; the terminal 80 chars
        let j = s.json().to_string();
        assert!(!j.contains("Other") && j.contains("\"sha8\""), "{j}");
        assert!(s.lines()[0].len() < 140 && s.lines()[0].contains(r"C:\Other"));
        let s = status(
            &p,
            &Setup {
                run: None,
                entry: None,
                exe: false,
            },
            false,
        )
        .unwrap();
        assert!(s.clean());
        assert_eq!(s.json()["run"]["kind"], "none");
    }
}
