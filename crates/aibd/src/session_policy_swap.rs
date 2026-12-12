//! 「補登」換掉版本不對的那一筆 (Andy's n=60 try 11-29: Antigravity never opened; 3e53b 04:51 定稿;
//! PLAN-n60four-08de5-1129 第 1 件). The session policy named `~/.local/bin/agy`, an old 1.2.17
//! left there; the one AIB measured then, 1.5.19, sat in `/opt/homebrew/bin`. Both are signed by the
//! same maker, the look takes the first signed one it meets, and a name already in the file is
//! never changed by an add (session_policy_add N2): the seat was refused at every open
//! (`agy_version`) and nothing on the page could put it right.
//!
//! What this adds to a 補登, in the same window and under the same owner's approval:
//!
//! - Only brands AIB starts at one measured version ([`BRANDS`]), and only an entry whose
//!   program does not print that version ([`says_measured`], the very check the seat's gate
//!   makes, so what is chosen here opens).
//! - Candidates come from a fixed table of folders ([`fixed_dirs`]), never from `PATH`: the same
//!   file name there, another real file than the entry's.
//! - A candidate is asked its version only after its maker's signature passed
//!   ([`crate::session_policy_setup::signed`]), with an empty environment, an empty home of its
//!   own and a short wait ([`version_printed`]); only the version's words are kept.
//! - The entry's signer must be the candidate's (the entry keeps its `signer`, only its `path`
//!   changes): an entry naming no signer, or another, is left alone.
//! - The file changes at one place per entry, the `path` string's own bytes ([`path_span`]);
//!   everything else stays byte for byte, checked before the text is handed on ([`swapped`]).
//! - The window lists each one old → new with path, version and the new file's sha256
//!   ([`words`]). Nothing is changed without that approval; an open never looks anywhere.
//!
//! Same-user file, as init and add: the owner check stops the AI on the page from pressing the
//! button, not a local program from editing the file.

use crate::allowlist;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

/// The brands a swap is looked for: started at one measured version, found by their own name
/// in a folder. (copilot is found through npm's platform package and runs the pinned copy AIB
/// gives it; claude has no version rule.)
pub const BRANDS: [&str; 3] = ["agy", "grok", "codex"];

/// How long one `--version` may take.
pub const VERSION_WAIT: Duration = Duration::from_secs(3);

/// At most this much of what `--version` prints is read.
const VERSION_MAX_BYTES: u64 = 4096;

/// Whether `printed` (a program's `--version` output) is the version AIB starts `name` at:
/// the seat gate's own check. `None` for a brand with no such rule.
pub fn says_measured(name: &str, printed: &str) -> Option<bool> {
    match name {
        "agy" => Some(aib_seatopen::agy_version_ok(printed)),
        "grok" => Some(aib_seatopen::grok_version_ok(printed)),
        "codex" => Some(aib_seatopen::codex_version_ok(printed)),
        _ => None,
    }
}

/// The folders a candidate may be in (3e53b 04:51: a fixed table, never `PATH`): Homebrew's
/// and the system's local `bin`, and the user's `~/.local/bin` (where the makers' own
/// installers put claude, codex, grok and agy); on Windows the last only.
pub fn fixed_dirs(home: Option<&Path>, windows: bool) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if !windows {
        dirs.push(PathBuf::from("/opt/homebrew/bin"));
        dirs.push(PathBuf::from("/usr/local/bin"));
    }
    if let Some(h) = home.filter(|h| h.is_absolute()) {
        dirs.push(h.join(".local").join("bin"));
    }
    dirs
}

/// [`fixed_dirs`] of this computer's user (inside a preview the real home it was handed, as
/// the look's own folders are). A test that set its own folders for the look
/// ([`crate::session_policy_setup::test_search_dirs`]) gets those and no machine's install; a
/// unit test that set none gets none.
pub fn fixed_dirs_here() -> Vec<PathBuf> {
    if let Some(d) = crate::session_policy_setup::test_dirs() {
        return d;
    }
    if cfg!(test) {
        return Vec::new();
    }
    let home = crate::seats::home_dir(|k: &str| std::env::var(k).ok());
    fixed_dirs(home.as_deref(), cfg!(windows))
}

/// The version's words for a window or a row: the first line that says anything, letters,
/// digits and ` . _ - ( )` only, at most 40 characters; "" when nothing was printed.
pub fn version_word(printed: &str) -> String {
    printed
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || " ._-()".contains(*c))
        .take(40)
        .collect()
}

static PROBE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// What `real --version` prints: nothing of aibd's environment, a new empty folder as its home
/// and where it runs (codex makes a folder in its home even for this), no stdin, stderr dropped,
/// stopped after [`VERSION_WAIT`]. "" when it does not start, fails, or takes too long. Only
/// ever called on a file whose maker's signature passed.
pub fn version_printed(real: &Path) -> String {
    let home = std::env::temp_dir().join(format!(
        "aibd-version-{}-{}",
        std::process::id(),
        PROBE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    if private_dir(&home).is_err() {
        return String::new();
    }
    let printed = version_printed_in(real, &home);
    let _ = std::fs::remove_dir_all(&home);
    printed
}

/// A new folder only this user may enter (0700).
#[cfg(unix)]
fn private_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new().mode(0o700).create(dir)
}

/// A new folder; on Windows it takes the temporary folder's own access rules (the user's).
#[cfg(not(unix))]
fn private_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir(dir)
}

fn version_printed_in(real: &Path, home: &Path) -> String {
    let mut c = std::process::Command::new(real);
    c.arg("--version")
        .env_clear()
        .env("HOME", home)
        .env("USERPROFILE", home)
        .current_dir(home)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    // a Windows program does not start without it
    if let Some(root) = std::env::var_os("SystemRoot").filter(|_| cfg!(windows)) {
        c.env("SystemRoot", root);
    }
    let Ok(mut child) = c.spawn() else {
        return String::new();
    };
    let Some(out) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return String::new();
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new()
        .name("aibd-version".into())
        .spawn(move || {
            let mut b = Vec::new();
            let _ = std::io::Read::read_to_end(
                &mut std::io::Read::take(out, VERSION_MAX_BYTES),
                &mut b,
            );
            let _ = tx.send(b);
        });
    // one wake-up for the answer or at the bound's end: not a periodic timer (ADR 0005 named
    // exception, as `sessions::probe_listed`)
    #[allow(clippy::disallowed_methods)]
    let got = rx.recv_timeout(VERSION_WAIT);
    match got {
        Ok(b) if child.wait().is_ok_and(|s| s.success()) => {
            String::from_utf8_lossy(&b).into_owned()
        }
        Ok(_) => String::new(),
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            String::new()
        }
    }
}

/// A file as it is: its real path, size and time of change.
type Seen = (PathBuf, u64, Option<std::time::SystemTime>);
type Kept = Mutex<Option<HashMap<Seen, String>>>;
static VERSIONS: Kept = Mutex::new(None);
static SHAS: Kept = Mutex::new(None);

/// `real` as it is now; `None` when it cannot be looked at.
fn seen(real: &Path) -> Option<Seen> {
    let m = std::fs::metadata(real).ok()?;
    Some((real.to_path_buf(), m.len(), m.modified().ok()))
}

fn had(kept: &Kept, key: &Seen) -> Option<String> {
    kept.lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|k| k.get(key).cloned())
}

fn keep(kept: &Kept, key: Seen, made: &str) {
    kept.lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(HashMap::new)
        .insert(key, made.to_owned());
}

/// `make(real)`, made once for a file as it is and kept in `kept`: the page reads the policy's
/// state often, a large file is read through once. Nothing made ("": a file not read) is not
/// kept, and is made again next time.
fn kept_for(kept: &Kept, real: &Path, make: impl FnOnce(&Path) -> String) -> String {
    let Some(key) = seen(real) else {
        return String::new();
    };
    if let Some(v) = had(kept, &key) {
        return v;
    }
    let made = make(real);
    if !made.is_empty() {
        keep(kept, key, &made);
    }
    made
}

/// How many times in a row a file as it is may print nothing for its version before it is
/// not asked again while this aibd runs (3e53b 05:13 on 9c6fa50bb4: the page's read of the
/// policy's state would wait [`VERSION_WAIT`] on every call for a program that never answers).
pub const VERSION_TRIES: u32 = 2;

/// One version is asked at a time in the whole of aibd (3e53b 05:13).
static ASKING: Mutex<()> = Mutex::new(());
static SILENT: Mutex<Option<HashMap<Seen, u32>>> = Mutex::new(None);

/// [`version_printed`], asked once for a file as it is: kept when it printed anything, one
/// asking at a time in all of aibd, and a file that printed nothing [`VERSION_TRIES`] times in
/// a row is not run again while this aibd runs ("" for it).
pub fn version_kept(real: &Path) -> String {
    let Some(key) = seen(real) else {
        return String::new();
    };
    if let Some(v) = had(&VERSIONS, &key) {
        return v;
    }
    let _one = ASKING.lock().unwrap_or_else(|e| e.into_inner());
    // asked by another while this one waited its turn
    if let Some(v) = had(&VERSIONS, &key) {
        return v;
    }
    let tries = SILENT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|k| k.get(&key).copied())
        .unwrap_or(0);
    if tries >= VERSION_TRIES {
        return String::new();
    }
    let printed = version_printed(real);
    if printed.is_empty() {
        SILENT
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert_with(HashMap::new)
            .insert(key, tries + 1);
    } else {
        keep(&VERSIONS, key, &printed);
    }
    printed
}

/// The file's sha256, read once for a file as it is; "" when it cannot be read.
pub fn sha256_kept(real: &Path) -> String {
    kept_for(&SHAS, real, |p| {
        crate::install::sha256_file(p).unwrap_or_default()
    })
}

/// The maker's signature of `(name, real file)`: the signer, or why not.
type SignedBy<'a> = &'a dyn Fn(&str, &Path) -> Result<Option<String>, String>;

/// What a swap asks of this computer; a test gives its own.
pub struct Ask<'a> {
    /// [`crate::session_policy_setup::signed`].
    pub signed: SignedBy<'a>,
    /// What the real file prints for `--version` ([`version_kept`]).
    pub version: &'a dyn Fn(&Path) -> String,
    /// The file's sha256, "" when it cannot be read ([`sha256_kept`]).
    pub sha256: &'a dyn Fn(&Path) -> String,
}

/// [`Ask`] of this computer.
pub fn ask_here<T>(f: impl FnOnce(&Ask<'_>) -> T) -> T {
    f(&Ask {
        signed: &crate::session_policy_setup::signed,
        version: &version_kept,
        sha256: &sha256_kept,
    })
}

/// One entry to change: `name`'s `path` from `old` to `new`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Swap {
    pub name: String,
    pub old: String,
    pub new: String,
    /// The signer both the entry names and the new file has (`None`: this system checks none).
    pub signer: Option<String>,
    /// [`version_word`] of each; the old one's is "" when its signature did not pass (it is
    /// not run).
    pub old_version: String,
    pub new_version: String,
    pub new_sha256: String,
}

/// `name`'s file in each of `dirs` that has one (`name.exe` on Windows).
fn candidates(name: &str, dirs: &[PathBuf], windows: bool) -> Vec<PathBuf> {
    let file = if windows {
        format!("{name}.exe")
    } else {
        name.to_owned()
    };
    dirs.iter()
        .filter(|d| d.is_absolute())
        .map(|d| d.join(&file))
        .filter(|c| c.is_file())
        .collect()
}

/// What should take the place of `name`'s program at `listed` (signed as `signer` says, or it
/// is not run): nothing when `name` is not of [`BRANDS`], when `dirs` has no file of that name
/// (nothing is then asked of anyone), or when `listed` prints the measured version; else the
/// first candidate that is another real file, signed by the maker as `signer` says, and prints
/// the measured version. `(the file as found, what the listed one printed, what it printed)`.
fn choose(
    name: &str,
    listed: &Path,
    signer: Option<&str>,
    dirs: &[PathBuf],
    windows: bool,
    ask: &Ask<'_>,
) -> Option<(PathBuf, String, String)> {
    if !BRANDS.contains(&name) {
        return None;
    }
    let found = candidates(name, dirs, windows);
    if found.is_empty() {
        return None;
    }
    let listed_real = std::fs::canonicalize(listed).ok();
    // the listed program: run only when its signature passes as its entry says
    let listed_printed = listed_real
        .as_deref()
        .filter(|real| (ask.signed)(name, real).is_ok_and(|s| s.as_deref() == signer))
        .map(|real| (ask.version)(real))
        .unwrap_or_default();
    if says_measured(name, &listed_printed) != Some(false) {
        return None;
    }
    found
        .into_iter()
        .find_map(|c| {
            let real = std::fs::canonicalize(&c).ok()?;
            if listed_real.as_deref() == Some(real.as_path()) {
                return None;
            }
            // signed first: a file that is not its maker's is never run
            if (ask.signed)(name, &real).ok()?.as_deref() != signer {
                return None;
            }
            let printed = (ask.version)(&real);
            (says_measured(name, &printed) == Some(true)).then_some((c, printed))
        })
        .map(|(c, printed)| (c, listed_printed, printed))
}

/// `looks` with each native one of [`BRANDS`] that is not the measured version put aside for
/// the measured one of `dirs` ([`choose`]): a program not yet in the file is added as the one
/// that opens, in one approval, not as the old one first.
pub fn prefer(
    looks: &[crate::session_policy_setup::Look],
    dirs: &[PathBuf],
    windows: bool,
    ask: &Ask<'_>,
) -> Vec<crate::session_policy_setup::Look> {
    looks
        .iter()
        .cloned()
        .map(|mut l| {
            let native = l.kind == crate::session_policy_setup::LookKind::Native;
            let better = l
                .path
                .as_deref()
                .filter(|_| native)
                .and_then(|p| choose(&l.name, p, l.signer.as_deref(), dirs, windows, ask));
            if let Some((new, _, _)) = better {
                l.path = Some(new);
            }
            l
        })
        .collect()
}

/// The entries of the policy `text` to change, in the file's order: for each of [`BRANDS`] it
/// names, see the module's rules. An entry whose program is the measured version, or for
/// which `dirs` holds nothing better, is not listed.
pub fn find(text: &str, dirs: &[PathBuf], windows: bool, ask: &Ask<'_>) -> Vec<Swap> {
    let Ok(policy) = allowlist::parse(text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for e in &policy.programs {
        let Some(old) = e.path.to_str() else {
            continue;
        };
        let Some((new, old_printed, printed)) =
            choose(&e.name, &e.path, e.signer.as_deref(), dirs, windows, ask)
        else {
            continue;
        };
        let Some(new_text) = new.to_str() else {
            continue;
        };
        let new_sha256 = std::fs::canonicalize(&new)
            .map(|real| (ask.sha256)(&real))
            .unwrap_or_default();
        out.push(Swap {
            name: e.name.clone(),
            old: old.to_owned(),
            new: new_text.to_owned(),
            signer: e.signer.clone(),
            old_version: version_word(&old_printed),
            new_version: version_word(&printed),
            new_sha256,
        });
    }
    out
}

/// The index after the JSON value starting at `b[i]` (white space before it skipped), strings
/// and their escapes passed over; `None` when the text ends inside it.
fn value_end(b: &[u8], i: usize) -> Option<usize> {
    let mut i = skip_ws(b, i);
    match *b.get(i)? {
        b'"' => string_end(b, i),
        b'{' | b'[' => {
            let mut depth = 0usize;
            while i < b.len() {
                match b[i] {
                    b'"' => {
                        i = string_end(b, i)?;
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth = depth.checked_sub(1)?;
                        if depth == 0 {
                            return Some(i + 1);
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
            None
        }
        _ => {
            while i < b.len() && !matches!(b[i], b',' | b'}' | b']') && !b[i].is_ascii_whitespace()
            {
                i += 1;
            }
            Some(i)
        }
    }
}

fn skip_ws(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && b[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

/// The index after the closing quote of the string starting at `b[at] == '"'`.
fn string_end(b: &[u8], at: usize) -> Option<usize> {
    let mut j = at + 1;
    while j < b.len() {
        match b[j] {
            b'\\' => j += 2,
            b'"' => return Some(j + 1),
            _ => j += 1,
        }
    }
    None
}

/// The members of the JSON object starting at `b[open] == '{'`: each key's text (as written,
/// quotes included) and its value's span; `None` when it is not a well-formed object.
fn members(text: &str, open: usize) -> Option<Vec<(&str, (usize, usize))>> {
    let b = text.as_bytes();
    if b.get(open) != Some(&b'{') {
        return None;
    }
    let mut out = Vec::new();
    let mut i = skip_ws(b, open + 1);
    if b.get(i) == Some(&b'}') {
        return Some(out);
    }
    loop {
        if b.get(i) != Some(&b'"') {
            return None;
        }
        let key_end = string_end(b, i)?;
        let key = text.get(i..key_end)?;
        let colon = skip_ws(b, key_end);
        if b.get(colon) != Some(&b':') {
            return None;
        }
        let start = skip_ws(b, colon + 1);
        let end = value_end(b, start)?;
        out.push((key, (start, end)));
        i = skip_ws(b, end);
        match b.get(i) {
            Some(b',') => i = skip_ws(b, i + 1),
            Some(b'}') => return Some(out),
            _ => return None,
        }
    }
}

/// The span in `text` of the `path` string (quotes included) of the root `programs` entry
/// named `name`; `None` when the file is not shaped so, or names it twice.
pub fn path_span(text: &str, name: &str) -> Option<(usize, usize)> {
    let b = text.as_bytes();
    let root = members(text, skip_ws(b, 0))?;
    let mut lists = root.iter().filter(|(k, _)| *k == "\"programs\"");
    let (_, (open, close)) = *lists.next()?;
    if lists.next().is_some() || b.get(open) != Some(&b'[') {
        return None;
    }
    let want = serde_json::to_string(name).ok()?;
    let mut found = None;
    let mut i = skip_ws(b, open + 1);
    while i < close && b.get(i) != Some(&b']') {
        let end = value_end(b, i)?;
        let entry = members(text, i)?;
        let named = entry
            .iter()
            .filter(|(k, _)| *k == "\"name\"")
            .any(|(_, (s, e))| text.get(*s..*e) == Some(want.as_str()));
        if named {
            let mut paths = entry.iter().filter(|(k, _)| *k == "\"path\"");
            let (_, span) = *paths.next()?;
            if paths.next().is_some() || found.is_some() || b.get(span.0) != Some(&b'"') {
                return None;
            }
            found = Some(span);
        }
        i = skip_ws(b, end);
        match b.get(i) {
            Some(b',') => i = skip_ws(b, i + 1),
            Some(b']') => break,
            _ => return None,
        }
    }
    found
}

/// `old` with each of `swaps` made: the entry's `path` string replaced by the new path, at
/// its own bytes only. Checked before it is returned: the text loads as aibd's policy, each
/// change is one string, and its value is the old file's with those paths and nothing else
/// changed. `None` when any of it does not hold (nothing is then written).
pub fn swapped(old: &str, swaps: &[Swap]) -> Option<String> {
    let mut want: Value = serde_json::from_str(old).ok()?;
    let mut text = old.to_owned();
    for s in swaps {
        let (a, b) = path_span(&text, &s.name)?;
        if serde_json::from_str::<String>(text.get(a..b)?)
            .ok()?
            .as_str()
            != s.old
        {
            return None;
        }
        let put = serde_json::to_string(&s.new).ok()?;
        text = format!("{}{put}{}", text.get(..a)?, text.get(b..)?);
        let entry = want["programs"]
            .as_array_mut()?
            .iter_mut()
            .find(|p| p["name"] == s.name.as_str())?;
        if entry["path"] != s.old.as_str()
            || entry.get("signer").and_then(Value::as_str) != s.signer.as_deref()
        {
            return None;
        }
        entry["path"] = Value::String(s.new.clone());
    }
    let got: Value = serde_json::from_str(&text).ok()?;
    (got == want && allowlist::parse(&text).is_ok()).then_some(text)
}

/// The window's words for `swaps`, each old → new with what the owner is approving: path,
/// version, the signer, the new file's sha256 (its first 16 characters).
pub fn words(swaps: &[Swap]) -> String {
    swaps
        .iter()
        .map(|s| {
            let was = if s.old_version.is_empty() {
                "版本讀不到".to_owned()
            } else {
                s.old_version.clone()
            };
            let who = s
                .signer
                .as_deref()
                .map_or_else(|| "只認位置".to_owned(), |t| format!("簽章 {t}"));
            let sha: String = s.new_sha256.chars().take(16).collect();
            format!(
                "換掉 {}:{}({was})→ {}({},{who},sha256 {sha}…)",
                s.name, s.old, s.new, s.new_version
            )
        })
        .collect::<Vec<_>>()
        .join("、")
}

/// The page's row for a swap (`GET /api/v1/session-policy` `would_add`, beside the added
/// ones): the entry as it will be, and what it replaces.
pub fn row(s: &Swap) -> Value {
    json!({"name": s.name, "path": s.new, "signer": s.signer,
           "replaces": s.old, "version": s.new_version, "was_version": s.old_version})
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn abs(p: &str) -> String {
        format!("{}{p}", if cfg!(windows) { "C:" } else { "" })
    }

    /// A folder with `name` in it (`name.exe` on Windows), its content `says`.
    fn put(dir: &Path, name: &str, says: &str) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let f = dir.join(if cfg!(windows) {
            format!("{name}.exe")
        } else {
            name.to_owned()
        });
        std::fs::write(&f, says).unwrap();
        f
    }

    /// The stand-in computer: a file's content is what it prints for `--version`; a file whose
    /// content starts `UNSIGNED` is not its maker's, and is never asked its version.
    fn asked<T>(ran: &Mutex<Vec<String>>, f: impl FnOnce(&Ask<'_>) -> T) -> T {
        let signed = |_: &str, real: &Path| {
            if std::fs::read_to_string(real)
                .unwrap_or_default()
                .starts_with("UNSIGNED")
            {
                Err("not signed by its maker".to_owned())
            } else {
                Ok(Some("TEAM123456".to_owned()))
            }
        };
        let version = |real: &Path| {
            let says = std::fs::read_to_string(real).unwrap_or_default();
            ran.lock().unwrap().push(says.clone());
            says
        };
        let sha256 = |_: &Path| "ab".repeat(32);
        f(&Ask {
            signed: &signed,
            version: &version,
            sha256: &sha256,
        })
    }

    fn policy(entries: &[(&str, &Path, Option<&str>)]) -> String {
        let programs: Vec<Value> = entries
            .iter()
            .map(|(n, p, s)| {
                let mut o = json!({"name": n, "path": p.to_str().unwrap()});
                if let Some(s) = s {
                    o["signer"] = json!(s);
                }
                o
            })
            .collect();
        json!({"programs": programs, "env": ["SSH_AUTH_SOCK"]}).to_string()
    }

    /// Andy 11-29 (n=60): the policy names an old agy, the measured one is in another fixed
    /// folder: it is the swap. The measured one already named, a better one that is not its
    /// maker's, an entry naming another signer, a brand with no rule: nothing.
    #[test]
    fn an_entry_of_an_unmeasured_version_is_swapped_for_the_measured_one_in_a_fixed_folder() {
        let d = tempfile::tempdir().unwrap();
        let old = put(&d.path().join("local"), "agy", "1.2.17\n");
        let new = put(&d.path().join("brew"), "agy", "1.5.29\n");
        let dirs = vec![d.path().join("local"), d.path().join("brew")];
        let ran = Mutex::new(Vec::new());
        let text = policy(&[("agy", old.as_path(), Some("TEAM123456"))]);
        let got = asked(&ran, |a| find(&text, &dirs, cfg!(windows), a));
        assert_eq!(got.len(), 1, "reason: old_entry_not_swapped {got:?}");
        let s = &got[0];
        assert_eq!(
            (s.name.as_str(), s.old.as_str(), s.new.as_str()),
            ("agy", old.to_str().unwrap(), new.to_str().unwrap())
        );
        assert_eq!(
            (s.old_version.as_str(), s.new_version.as_str()),
            ("1.2.17", "1.5.29"),
            "reason: versions_not_said"
        );
        assert_eq!(s.signer.as_deref(), Some("TEAM123456"));
        assert_eq!(s.new_sha256, "ab".repeat(32), "reason: sha_not_kept");
        // the measured one is the entry: nothing to do, whatever else is around
        let text = policy(&[("agy", new.as_path(), Some("TEAM123456"))]);
        assert!(
            asked(&ran, |a| find(&text, &dirs, cfg!(windows), a)).is_empty(),
            "reason: measured_entry_swapped"
        );
        // the only better one is not its maker's: not taken, and never run
        std::fs::write(&new, "UNSIGNED 1.5.29\n").unwrap();
        ran.lock().unwrap().clear();
        let text = policy(&[("agy", old.as_path(), Some("TEAM123456"))]);
        assert!(
            asked(&ran, |a| find(&text, &dirs, cfg!(windows), a)).is_empty(),
            "reason: unsigned_file_taken"
        );
        assert_eq!(
            *ran.lock().unwrap(),
            ["1.2.17\n"],
            "reason: unsigned_file_run"
        );
        std::fs::write(&new, "1.5.29\n").unwrap();
        // the entry names another signer than the file has: left alone
        let text = policy(&[("agy", old.as_path(), Some("OTHERTEAM1"))]);
        assert!(
            asked(&ran, |a| find(&text, &dirs, cfg!(windows), a)).is_empty(),
            "reason: another_signers_entry_swapped"
        );
        // a brand with no version rule is never looked at
        let claude = put(&d.path().join("local"), "claude", "0.1\n");
        put(&d.path().join("brew"), "claude", "9.9\n");
        let text = policy(&[("claude", claude.as_path(), Some("TEAM123456"))]);
        assert!(
            asked(&ran, |a| find(&text, &dirs, cfg!(windows), a)).is_empty(),
            "reason: brand_without_rule_swapped"
        );
    }

    /// The fixed table, never `PATH` (3e53b 04:51).
    #[test]
    fn candidates_come_from_the_fixed_folders_only() {
        let home = PathBuf::from(abs("/Users/u"));
        let unix = fixed_dirs(Some(&home), false);
        assert_eq!(
            unix,
            [
                PathBuf::from("/opt/homebrew/bin"),
                PathBuf::from("/usr/local/bin"),
                home.join(".local").join("bin")
            ],
            "reason: fixed_table_changed"
        );
        assert_eq!(
            fixed_dirs(Some(&home), true),
            [home.join(".local").join("bin")]
        );
        assert_eq!(fixed_dirs(None, true), Vec::<PathBuf>::new());
        assert_eq!(fixed_dirs(Some(Path::new("relative")), false).len(), 2);
        let src = include_str!("session_policy_swap.rs");
        let code = src.split("\nmod tests {").next().unwrap();
        assert!(
            !code.contains(concat!("\"PA", "TH\"")) && !code.contains("split_paths"),
            "reason: candidates_from_path"
        );
    }

    /// The file changes at the `path` string of the named entry only: every other byte, the
    /// odd spacing and key order included, stays; the result loads as aibd's policy.
    #[test]
    fn a_swap_changes_the_entrys_path_string_and_nothing_else() {
        let (old_p, new_p) = (abs("/Users/u/.local/bin/agy"), abs("/opt/homebrew/bin/agy"));
        let claude = abs("/Users/u/.local/bin/claude");
        let old = format!(
            "{{\"programs\": [\n  {{\"name\": \"claude\", \"path\": \"{claude}\", \"signer\": \"Q6L2SF6YDW\"}},\n  {{ \"signer\":\"EQHXZ8M8AV\" ,\"path\" :  \"{old_p}\", \"name\": \"agy\"}}\n ],\n \"env\": [\"SSH_AUTH_SOCK\"]}}\n"
        );
        let s = Swap {
            name: "agy".into(),
            old: old_p.clone(),
            new: new_p.clone(),
            signer: Some("EQHXZ8M8AV".into()),
            old_version: "1.2.17".into(),
            new_version: "1.5.29".into(),
            new_sha256: "cd".repeat(32),
        };
        let (a, b) = path_span(&old, "agy").expect("reason: entry_path_not_found");
        assert_eq!(&old[a..b], format!("\"{old_p}\""), "reason: wrong_span");
        let text = swapped(&old, std::slice::from_ref(&s)).expect("reason: swap_refused");
        assert_eq!(
            text,
            old.replace(&format!("\"{old_p}\""), &format!("\"{new_p}\"")),
            "reason: more_than_the_path_changed"
        );
        let p = allowlist::parse(&text).unwrap();
        assert_eq!(p.programs[1].path, PathBuf::from(&new_p));
        assert_eq!(p.programs[0].path, PathBuf::from(&claude));
        // the file moved on since the look (another path, another signer): no text
        let other = Swap {
            old: abs("/elsewhere/agy"),
            ..s.clone()
        };
        assert_eq!(swapped(&old, &[other]), None, "reason: stale_swap_made");
        let other = Swap {
            signer: Some("OTHERTEAM1".into()),
            ..s.clone()
        };
        assert_eq!(
            swapped(&old, &[other]),
            None,
            "reason: signer_changed_swap_made"
        );
        let gone = Swap {
            name: "grok".into(),
            ..s.clone()
        };
        assert_eq!(
            swapped(&old, &[gone]),
            None,
            "reason: missing_entry_swap_made"
        );
        // the owner reads old → new with version, signer and the new file's sha256
        let w = words(std::slice::from_ref(&s));
        for part in [
            old_p.as_str(),
            new_p.as_str(),
            "1.2.17",
            "1.5.29",
            "EQHXZ8M8AV",
            "cdcdcdcdcdcdcdcd",
        ] {
            assert!(w.contains(part), "reason: window_leaves_out {part} in {w}");
        }
    }

    /// 3e53b 05:13 (d): a program is run once for a file as it is when it answers, and at
    /// most [`VERSION_TRIES`] times while this aibd runs when it never does; a file that
    /// changed is another file and is asked again.
    #[cfg(unix)]
    #[test]
    fn a_version_is_asked_once_and_a_silent_program_is_given_up() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let runs = |p: &Path| {
            std::fs::read_to_string(p.with_extension("runs"))
                .unwrap_or_default()
                .lines()
                .count()
        };
        let prog = |name: &str, last: &str| {
            let p = d.path().join(name);
            std::fs::write(
                &p,
                format!("#!/bin/sh\necho run >> \"${{0%.*}}.runs\"\n{last}\n"),
            )
            .unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            p
        };
        let good = prog("good.sh", "echo 1.5.29");
        for _ in 0..3 {
            assert_eq!(version_kept(&good), "1.5.29\n");
        }
        assert_eq!(runs(&good), 1, "reason: answering_program_run_again");
        let silent = prog("silent.sh", "exit 3");
        for _ in 0..4 {
            assert_eq!(version_kept(&silent), "");
        }
        assert_eq!(
            runs(&silent),
            VERSION_TRIES as usize,
            "reason: silent_program_run_without_end"
        );
        // the file changed (its size): it is asked as a new one
        let silent = prog("silent.sh", "echo 9.9.9 now");
        assert_eq!(
            version_kept(&silent),
            "9.9.9 now\n",
            "reason: changed_file_not_asked"
        );
    }

    #[test]
    fn a_versions_words_are_short_and_plain() {
        assert_eq!(
            version_word("\n grok 1.0.70 (f50904eaee6c)\nmore\n"),
            "grok 1.0.70 (f50904eaee6c)"
        );
        assert_eq!(version_word("1.5.29\u{1b}[31m\u{202e}"), "1.5.2931m");
        assert_eq!(version_word(""), "");
        assert_eq!(version_word(&"9".repeat(200)).len(), 40);
        assert_eq!(says_measured("agy", "1.5.29\n"), Some(true));
        assert_eq!(says_measured("agy", "1.2.17\n"), Some(false));
        assert_eq!(says_measured("agy", ""), Some(false));
        assert_eq!(says_measured("claude", "2.1.332"), None);
    }

    /// The real asking, of a stand-in program: nothing of aibd's environment reaches it, and
    /// its home is an empty folder of its own that is gone afterwards.
    #[cfg(unix)]
    #[test]
    fn a_version_is_asked_with_an_empty_environment_and_a_home_of_its_own() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let prog = d.path().join("agy");
        std::fs::write(
            &prog,
            "#!/bin/sh\n[ \"$1\" = --version ] || exit 3\necho \"home=$HOME\"\necho \"seen=${AIBD_SWAP_SECRET:-none}\"\nfor f in \"$HOME\"/* \"$HOME\"/.[!.]*; do [ -e \"$f\" ] && echo \"file=$f\"; done\necho end\n",
        )
        .unwrap();
        std::fs::set_permissions(&prog, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::env::set_var("AIBD_SWAP_SECRET", "s3cret");
        let printed = version_printed(&prog);
        let line = |k: &str| {
            printed
                .lines()
                .find_map(|l| l.strip_prefix(k))
                .unwrap_or_else(|| panic!("reason: not_run {printed}"))
                .to_owned()
        };
        assert_eq!(line("seen="), "none", "reason: aibd_environment_reached_it");
        let home = line("home=");
        assert!(
            home.contains("aibd-version-") && !Path::new(&home).exists(),
            "reason: own_home_not_removed {home}"
        );
        assert!(
            !printed.lines().any(|l| l.starts_with("file="))
                && printed.lines().last() == Some("end"),
            "reason: home_not_empty {printed}"
        );
        assert_eq!(version_printed(&d.path().join("nothing-here")), "");
    }
}
