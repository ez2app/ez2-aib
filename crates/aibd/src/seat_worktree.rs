//! N-web-worktree: a seat that may change code (dgrs) gets its own git worktree of a repo
//! aibd registered, never the person's own tree and never a folder a page names
//! (DECISION-council-webonly-q12-519d0-1119 Q1 (a); BOUNDARY-webonly-5d33a-1119 §1, r2 §1.4).
//!
//! This file is the part that needs no fingerprint: the list of project settings a seat
//! would load from the tree (taken at registration, taken again before every open and
//! compared), where a tree goes and what its branch is called, opening a tree with no git
//! hooks, and what is left unmerged before a tree is taken away. Registering a repo and
//! opening a dgrs seat each ask for a fingerprint first; that call lives with the act.
//!
//! A worktree is not a sandbox: a same-user AI can still reach other folders, so no page
//! text built from here says "isolated" (decision Q1 point 5).

use crate::dev_flow_brings::Refusal;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

/// Top-level files the providers load as project settings (the same names as
/// [`crate::seats::PROJECT_SETTINGS`]) plus every file under [`crate::seats::PROJECT_DIR`].
const TOP_FILES: [&str; 4] = crate::seats::PROJECT_SETTINGS;

/// The keys of a settings file that change what a seat may run (BOUNDARY r2 §1.4 item 1):
/// only their names are listed, never their values.
const WATCHED_KEYS: [&str; 3] = ["hooks", "permissions", "mcpServers"];

/// Files under `.claude/` deeper than this are refused rather than walked forever.
const MAX_DEPTH: usize = 8;
/// More files than this under `.claude/` ⇒ refused (a window cannot list them all).
const MAX_FILES: usize = 200;

/// What a tree would load: `files` is `(path with '/', first 12 hex of SHA-256)`, sorted;
/// `keys` is the watched key names, sorted (`.mcp.json:server:<name>`,
/// `<file>:hooks.<event>`, `<file>:permissions`, …).
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct Manifest {
    pub files: Vec<(String, String)>,
    pub keys: Vec<String>,
    /// First 12 hex of SHA-256 of the repo's shared `.git/config` (5d33a L2 on 71b294f6: a
    /// tree shares it with the person's repo, so a seat can add `core.fsmonitor` there); empty
    /// when the list was taken without git ([`manifest`]).
    #[serde(default)]
    pub git_config: String,
}

impl Manifest {
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

fn sha12(bytes: &[u8]) -> String {
    let d = Sha256::digest(bytes);
    d.iter().take(6).map(|b| format!("{b:02x}")).collect()
}

/// `a/b` whatever the platform wrote (Windows gives `a\b`).
fn slash(p: &Path) -> String {
    p.components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

fn json_keys(rel: &str, bytes: &[u8], keys: &mut Vec<String>) {
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        // a settings file the provider cannot parse still counts by its hash; say so
        keys.push(format!("{rel}:unreadable"));
        return;
    };
    let Some(o) = v.as_object() else { return };
    for k in WATCHED_KEYS {
        let Some(inner) = o.get(k) else { continue };
        match inner.as_object() {
            Some(m) if !m.is_empty() => {
                for name in m.keys() {
                    keys.push(format!("{rel}:{k}.{name}"));
                }
            }
            _ => keys.push(format!("{rel}:{k}")),
        }
    }
}

fn walk(top: &Path, dir: &Path, depth: usize, m: &mut Manifest) -> Result<(), &'static str> {
    if depth > MAX_DEPTH {
        return Err("settings_too_deep");
    }
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .map_err(|_| "settings_unreadable")?
        .filter_map(Result::ok)
        .collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let p = e.path();
        let ft = e.file_type().map_err(|_| "settings_unreadable")?;
        if ft.is_symlink() {
            // the provider follows it to a file outside the tree that the list cannot pin
            return Err("settings_symlink");
        }
        if ft.is_dir() {
            walk(top, &p, depth + 1, m)?;
            continue;
        }
        if !ft.is_file() {
            // a FIFO or a device would hold the read open for ever (5d33a L1 on 71b294f6)
            return Err("settings_not_file");
        }
        if m.files.len() >= MAX_FILES {
            return Err("settings_too_many");
        }
        let bytes = std::fs::read(&p).map_err(|_| "settings_unreadable")?;
        let rel = slash(p.strip_prefix(top).unwrap_or(&p));
        if rel.ends_with(".json")
            && rel
                .rsplit('/')
                .next()
                .is_some_and(|n| n.starts_with("settings"))
        {
            json_keys(&rel, &bytes, &mut m.keys);
        }
        m.files.push((rel, sha12(&bytes)));
    }
    Ok(())
}

/// The project settings at the top of `top` (a repo or a tree), read by aibd itself
/// (BOUNDARY r2 §1.4 item 4: no hash a page or a seat sends is taken).
pub fn manifest(top: &Path) -> Result<Manifest, &'static str> {
    let mut m = Manifest::default();
    for f in TOP_FILES {
        let p = top.join(f);
        let Ok(meta) = std::fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            return Err("settings_symlink");
        }
        if !meta.is_file() {
            return Err("settings_not_file");
        }
        let bytes = std::fs::read(&p).map_err(|_| "settings_unreadable")?;
        if f == ".mcp.json" {
            match serde_json::from_slice::<serde_json::Value>(&bytes) {
                Ok(v) => {
                    if let Some(s) = v.get("mcpServers").and_then(|s| s.as_object()) {
                        m.keys
                            .extend(s.keys().map(|n| format!(".mcp.json:server:{n}")));
                    }
                }
                Err(_) => m.keys.push(".mcp.json:unreadable".into()),
            }
        }
        m.files.push((f.to_string(), sha12(&bytes)));
    }
    let d = top.join(crate::seats::PROJECT_DIR);
    match std::fs::symlink_metadata(&d) {
        Ok(meta) if meta.file_type().is_symlink() => return Err("settings_symlink"),
        Ok(meta) if meta.is_dir() => walk(top, &d, 0, &mut m)?,
        _ => {}
    }
    m.files.sort();
    m.keys.sort();
    Ok(m)
}

/// Before every open (and every re-open, rejoin, or base move): the tree's list must be
/// the one the person's fingerprint covered; any file more, less or changed ⇒ refused
/// (BOUNDARY r2 §1.4 item 2: a dgrs seat can rewrite its own CLAUDE.md or settings, and
/// the next open would load what it wrote).
/// File names a provider also loads from a folder below the top (5d33a L3 on 71b294f6).
const NESTED_FILES: [&str; 3] = ["CLAUDE.md", "CLAUDE.local.md", "AGENTS.md"];

/// [`manifest`] plus every [`NESTED_FILES`] anywhere in the tree (committed or not, as git
/// lists them) and the shared `.git/config` hash: what registration shows and what every
/// open compares.
pub fn manifest_for(tree: &Path, hooks: &Path) -> Result<Manifest, &'static str> {
    manifest_and_older(tree, hooks).map(|(m, _)| m)
}

/// [`manifest_for`] and the `.git/config` hash as aibd took it before branch tracking keys were
/// left out (a repo registered then still opens while its config is otherwise the same).
fn manifest_and_older(tree: &Path, hooks: &Path) -> Result<(Manifest, String), &'static str> {
    let mut m = manifest(tree)?;
    let mut spec: Vec<String> = vec![
        "ls-files".into(),
        "-z".into(),
        "-c".into(),
        "-o".into(),
        "--".into(),
    ];
    spec.extend(NESTED_FILES.iter().map(|f| format!(":(glob)**/{f}")));
    let refs: Vec<&str> = spec.iter().map(String::as_str).collect();
    let listed = git(tree, hooks, &refs).map_err(|_| "settings_unreadable")?;
    let mut nested: Vec<&str> = listed.split('\0').filter(|r| r.contains('/')).collect();
    nested.sort_unstable();
    nested.dedup();
    for rel in nested {
        if m.files.len() >= MAX_FILES {
            return Err("settings_too_many");
        }
        let p = tree.join(rel);
        let meta = std::fs::symlink_metadata(&p).map_err(|_| "settings_unreadable")?;
        if meta.is_symlink() {
            return Err("settings_symlink");
        }
        if !meta.is_file() {
            return Err("settings_not_file");
        }
        let bytes = std::fs::read(&p).map_err(|_| "settings_unreadable")?;
        m.files.push((rel.to_string(), sha12(&bytes)));
    }
    m.files.sort();
    m.files.dedup();
    let common = git(
        tree,
        hooks,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )
    .map_err(|_| "settings_unreadable")?;
    let cfg_path = Path::new(&common).join("config");
    let cfg = std::fs::read(&cfg_path).map_err(|_| "settings_unreadable")?;
    m.git_config = config_hash(&cfg_path, hooks)?;
    Ok((m, sha12(&config_but_aibds_own(&cfg))))
}

/// The shared config's hash, read by git itself (3e53b / c2f0b / ebab8 12-03 18:5x: no parser of
/// aibd's own, so a continued line, a quoted `]`, a comment or an old `[branch.a]` header means
/// what git takes it to mean): `git config --file <config> --no-includes --list -z`, through the
/// same [`git_command`] as every other git call (aibd's own HOME, no system config, the same
/// `PATH`, no hooks, no fsmonitor). `--file` reads that one file: no `-c` / `GIT_CONFIG_*`
/// value and no included file comes in, and listing runs no program. Left out are only keys
/// shown harmless; anything else, recognised or not, counts ([`kept`]). git failing (none on
/// the machine, a config it cannot read) is `settings_unreadable`: the open is refused.
fn config_hash(cfg: &Path, hooks: &Path) -> Result<String, &'static str> {
    let dir = cfg.parent().unwrap_or(cfg);
    let file = cfg.to_string_lossy().into_owned();
    let out = git_command(
        dir,
        hooks,
        &["config", "--file", &file, "--no-includes", "--list", "-z"],
    )
    .output()
    .map_err(|_| "settings_unreadable")?;
    if !out.status.success() {
        return Err("settings_unreadable");
    }
    let entries = config_entries(&out.stdout);
    let mut kept_bytes = Vec::new();
    for e in kept(&entries) {
        kept_bytes.extend_from_slice(e.raw);
        kept_bytes.push(0);
    }
    Ok(sha12(&kept_bytes))
}

/// One `--list -z` entry as git wrote it, in bytes (3e53b / c2f0b L1 on 1a28f6edf1: a value is
/// never turned into text, so two different non-UTF-8 values never hash alike).
#[derive(Debug, PartialEq)]
struct Entry<'a> {
    /// `key\nvalue`, or `key` for a key with no `=` (true): what the hash takes
    raw: &'a [u8],
    key: &'a [u8],
    value: Option<&'a [u8]>,
}

/// `--list -z` as git writes it: `key\nvalue\0`, or `key\0` for a key with no `=` (true).
/// Section and key names come lower-cased, a subsection as written.
fn config_entries(listed: &[u8]) -> Vec<Entry<'_>> {
    listed
        .split(|b| *b == 0)
        .filter(|e| !e.is_empty())
        .map(|raw| match raw.iter().position(|b| *b == b'\n') {
            Some(i) => Entry {
                raw,
                key: &raw[..i],
                value: Some(&raw[i + 1..]),
            },
            None => Entry {
                raw,
                key: raw,
                value: None,
            },
        })
        .collect()
}

/// `section.<sub>.key` split at the first and the last dot, in bytes: `(sub, key)`.
fn sub_and_key<'a>(k: &'a [u8], section: &[u8]) -> Option<(&'a [u8], &'a [u8])> {
    let rest = k.strip_prefix(section)?.strip_prefix(b".")?;
    let dot = rest.iter().rposition(|b| *b == b'.')?;
    Some((&rest[..dot], &rest[dot + 1..]))
}

/// The entries the hash counts. Left out:
/// - `extensions.worktreeconfig=true`, the one key aibd itself writes when it opens a tree
/// - `branch.<b>.merge` / `branch.<b>.rebase`: which ref a branch follows, and whether `pull`
///   rebases (FINDING-repo-settings-changed-gitconfig 3e53b: git writes them for every seat
///   branch with an upstream; neither names a program or a place)
/// - `branch.<b>.remote` / `branch.<b>.pushremote` only when the value is `.` or exactly the
///   name of a `[remote "<name>"]` of this file (c2f0b L1: a URL or a path there pushes
///   elsewhere, so it counts); names compare byte for byte, case and all, as git compares them
fn kept<'a>(entries: &'a [Entry<'a>]) -> Vec<&'a Entry<'a>> {
    let remotes: Vec<&[u8]> = entries
        .iter()
        .filter_map(|e| sub_and_key(e.key, b"remote").map(|(name, _)| name))
        .collect();
    entries
        .iter()
        .filter(|e| {
            if e.key == b"extensions.worktreeconfig" && e.value == Some(b"true".as_slice()) {
                return false;
            }
            let Some((_, key)) = sub_and_key(e.key, b"branch") else {
                return true;
            };
            match key {
                b"merge" | b"rebase" => false,
                b"remote" | b"pushremote" => {
                    !matches!(e.value, Some(name) if name == b"." || remotes.contains(&name))
                }
                _ => true,
            }
        })
        .collect()
}

/// The older hash's input (kept so a repo registered before [`config_hash`] still opens while
/// its config is the same): the shared config without the one key aibd itself writes there when it opens a tree
/// ([`open_tree`] sets `extensions.worktreeConfig`): without this, the first seat's tree
/// changed the hash and every later open of the same repo was refused as
/// `project_settings_changed`. An `[extensions]` header line is left out too (it is there only
/// for that key); any other extension a seat adds still changes the hash.
fn config_but_aibds_own(cfg: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(cfg);
    let mut out = String::new();
    for line in text.lines() {
        let t: String = line
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_ascii_lowercase();
        if t == "[extensions]" || t == "worktreeconfig=true" {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.into_bytes()
}

pub fn check_unchanged(
    registered: &Manifest,
    tree: &Path,
    hooks: &Path,
) -> Result<(), &'static str> {
    match manifest_and_older(tree, hooks) {
        Ok((now, older)) => {
            let same = &now == registered;
            // registered before branch tracking keys were left out: its hash is the older one
            let same_older = registered.git_config == older
                && &Manifest {
                    git_config: older,
                    ..now
                } == registered;
            if same || same_older {
                Ok(())
            } else {
                Err("project_settings_changed")
            }
        }
        Err(e) => Err(e),
    }
}

/// Which of the settings differ from the registered list, for the page (fc7f9
/// FINDING-seatopen-settings-changed 3, Andy 17:42: before pressing again he has to know what
/// changed, it is the check against settings planted in the repo): a file's name when it is
/// new, gone or changed, `.git/config` for the shared config; sorted, at most `MAX_SAID`.
pub fn what_changed(registered: &Manifest, now: &Manifest) -> Vec<String> {
    const MAX_SAID: usize = 8;
    let mut out: Vec<String> = registered
        .files
        .iter()
        .filter(|f| !now.files.contains(f))
        .chain(now.files.iter().filter(|f| !registered.files.contains(f)))
        .map(|(name, _)| name.clone())
        .collect();
    if registered.git_config != now.git_config {
        out.push(".git/config".into());
    }
    out.sort();
    out.dedup();
    out.truncate(MAX_SAID);
    out
}

/// [`check_unchanged`] that also says what changed (empty when [`check_unchanged`] passes); a
/// settings read that fails is its own refusal. A registration made before branch tracking keys
/// were left out is compared on its older config hash, as [`check_unchanged`] does.
pub fn changed_since(
    registered: &Manifest,
    tree: &Path,
    hooks: &Path,
) -> Result<Vec<String>, &'static str> {
    if check_unchanged(registered, tree, hooks).is_ok() {
        return Ok(Vec::new());
    }
    let (mut now, older) = manifest_and_older(tree, hooks)?;
    if registered.git_config == older {
        now.git_config = older;
    }
    let said = what_changed(registered, &now);
    // a difference the list cannot name (only a watched key's order, say) still refuses
    Ok(if said.is_empty() {
        vec!["?".into()]
    } else {
        said
    })
}

/// A registered repo's name: 1–40 of a-z 0-9 -, not starting with `-`.
pub fn repo_name_ok(name: &str) -> bool {
    (1..=40).contains(&name.len())
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// `<data>/seat-work/<seat>/<repo>`: under aibd's own folder, never the person's tree.
pub fn tree_path(seat_home: &Path, repo: &str) -> PathBuf {
    seat_home.join(repo)
}

/// `seat/<seat code>-<MMDD>`.
pub fn branch_name(seat_code: &str, mmdd: &str) -> String {
    format!("seat/{seat_code}-{mmdd}")
}

/// A git call's environment, the same allow-list as preview_up (5d33a L2 on 71b294f6): no
/// system or user config (HOME is aibd's own folder), no prompts.
fn git_env(home: &Path) -> Vec<(String, String)> {
    let mut out = vec![
        ("HOME".to_owned(), home.to_string_lossy().into_owned()),
        ("GIT_CONFIG_NOSYSTEM".to_owned(), "1".to_owned()),
        ("GIT_TERMINAL_PROMPT".to_owned(), "0".to_owned()),
        // afb95 2de0bc92223ea8ad 4: a commit is read as it is, never as a refs/replace/ of the
        // repository (a seat writes there) says it is
        ("GIT_NO_REPLACE_OBJECTS".to_owned(), "1".to_owned()),
        ("LC_ALL".to_owned(), "C".to_owned()),
    ];
    if let Ok(p) = std::env::var("PATH") {
        out.push(("PATH".to_owned(), p));
    }
    if cfg!(windows) {
        out.push((
            "USERPROFILE".to_owned(),
            home.to_string_lossy().into_owned(),
        ));
        for k in ["SystemRoot", "TEMP", "TMP"] {
            if let Ok(v) = std::env::var(k) {
                out.push((k.to_owned(), v));
            }
        }
    }
    out
}

/// Every git call: fixed environment, no hooks, no fsmonitor program, no network, stdin
/// closed. `hooks` is aibd's empty folder; its parent is aibd's own HOME for git.
pub(crate) fn git(dir: &Path, hooks: &Path, args: &[&str]) -> Result<String, String> {
    let out = git_command(dir, hooks, args)
        .output()
        .map_err(|e| format!("git did not start: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// [`git`] for a command whose exit code is an answer (`merge-tree --write-tree`: 1 is
/// "conflicts", with the list on stdout): the code and stdout, whatever the code.
pub(crate) fn git_code(dir: &Path, hooks: &Path, args: &[&str]) -> Result<(i32, String), String> {
    let out = git_command(dir, hooks, args)
        .output()
        .map_err(|e| format!("git did not start: {e}"))?;
    let code = out.status.code().ok_or("git ended by a signal")?;
    Ok((code, String::from_utf8_lossy(&out.stdout).into_owned()))
}

/// FLOW 6.2.2 §2.3 (afb95 r2): [`git`] with bytes on stdin and, when given, `GIT_INDEX_FILE` at
/// `index` (a temporary index in aibd's own state folder, never the author's): the same command
/// ([`git_command`]: cleared environment, aibd's empty hooks, fsmonitor and rerere off); no
/// other variable is opened. Its stdout trimmed, or its stderr.
pub(crate) fn git_in(
    dir: &Path,
    hooks: &Path,
    args: &[&str],
    stdin: Option<&[u8]>,
    index: Option<&Path>,
) -> Result<String, String> {
    use std::io::Write;
    let mut c = git_command(dir, hooks, args);
    if let Some(i) = index {
        c.env("GIT_INDEX_FILE", i);
    }
    let input = if stdin.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    };
    c.stdin(input).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = c.spawn().map_err(|e| format!("git did not start: {e}"))?;
    let mut wrote = Ok(());
    if let (Some(bytes), Some(mut pipe)) = (stdin, child.stdin.take()) {
        wrote = pipe.write_all(bytes);
        // the pipe closes here, so git reads its end
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("git did not end: {e}"))?;
    if out.status.success() {
        wrote.map_err(|e| format!("git's input: {e}"))?;
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// FLOW 6.2.2 §2.6: [`git`]'s stdout as bytes, untrimmed (`cat-file blob`: a file's content as
/// kept, never smudged), or its stderr.
pub(crate) fn git_bytes(dir: &Path, hooks: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let out = git_command(dir, hooks, args)
        .output()
        .map_err(|e| format!("git did not start: {e}"))?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// No tidying by git itself after a merge, a fetch or a commit (`git maintenance run --auto`, then
/// `git gc`): it goes through a link under `.git/worktrees`, which a seat can put there, and
/// empties the folder it points at, anywhere on the disk (18992 M1 on 8ad5463b6, afb95 VERIFY
/// 701d44031). The person's own git tidies as ever.
pub(crate) const NO_TIDY: [&str; 4] = ["-c", "gc.auto=0", "-c", "maintenance.auto=false"];

/// For every git that looks at the files of a folder (`status`, `diff`, `diff-files`): a submodule
/// at another commit is said, what is changed in its files is not asked. Asking runs git in the
/// submodule with that one's own settings, which no [`repo_safe`] reads and which may name a
/// program (18992 PROBE 12-13). A fetch has `--no-recurse-submodules` for the same reason.
pub(crate) const NOT_INSIDE: &str = "--ignore-submodules=dirty";

/// git in `dir` as aibd runs it: a cleared environment, no hooks, no tidying ([`NO_TIDY`]).
/// On Windows it also says the line-end setting the person's own git uses in `dir`
/// ([`author_autocrlf`]); on macOS and Linux the argv is as it always was, and nothing more is
/// run.
pub(crate) fn git_command(dir: &Path, hooks: &Path, args: &[&str]) -> Command {
    let eol = if cfg!(windows) {
        author_autocrlf(dir)
    } else {
        None
    };
    git_command_with(dir, hooks, args, eol)
}

/// The line-end words aibd's git may be given ([`autocrlf_word`]); nothing else of the person's
/// configuration is ever read into it.
pub(crate) const AUTOCRLF: [&str; 3] = ["true", "false", "input"];

/// How long one read of the person's `core.autocrlf` for a folder is kept: aibd runs many git
/// calls in a row on one repo, and a value the person changes is taken within this.
const AUTOCRLF_KEEP: std::time::Duration = std::time::Duration::from_secs(10);

/// Times aibd's git asked the person's `core.autocrlf` ([`author_autocrlf`]; tests: never on
/// macOS / Linux).
pub(crate) static AUTOCRLF_ASKED: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

/// git's answer to `config --get core.autocrlf` ⇒ the word aibd's git is given, or `None` (not
/// said). afb95 REVIEW-r45-crlf N1: trimmed and lower-cased; `yes` / `on` / `1` are `true`,
/// `no` / `off` / `0` are `false`; only `true` / `false` / `input` are given. More than one
/// line, an empty answer or any other word is not given.
pub(crate) fn autocrlf_word(raw: &str) -> Option<&'static str> {
    let one = raw
        .strip_suffix("\r\n")
        .or_else(|| raw.strip_suffix('\n'))
        .unwrap_or(raw);
    if one.contains(['\n', '\r']) {
        return None;
    }
    let w = one.trim().to_ascii_lowercase();
    let w = match w.as_str() {
        "yes" | "on" | "1" => "true",
        "no" | "off" | "0" => "false",
        other => other,
    };
    AUTOCRLF.iter().copied().find(|a| *a == w)
}

/// The git program on PATH as an absolute path (afb95 REVIEW-r45-crlf L1): only absolute PATH
/// folders are looked in, never the current one.
fn git_on_path() -> Option<PathBuf> {
    let exe = if cfg!(windows) { "git.exe" } else { "git" };
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .filter(|d| d.is_absolute())
        .map(|d| d.join(exe))
        .find(|p| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file()))
}

/// The person's own `core.autocrlf` in `dir`, as their git reads it (system, their HOME, the
/// repository), for aibd's git to say the same (DESIGN-r45-crlf-author-dirty-001c4-1217 甲 and
/// r1; afb95 REVIEW-r45-crlf). Git for Windows sets it to true for the whole machine; aibd's own
/// git reads no system or HOME configuration (GIT_CONFIG_NOSYSTEM, its own HOME), so without
/// it every text file the person's git wrote with CRLF reads as changed once its time moves.
///
/// This one read runs git by its absolute path, with an environment of the person's HOME /
/// USERPROFILE and SystemRoot only, no fsmonitor, no network, no pager, stdin closed, ended at
/// [`crate::timers::GIT_AUTOCRLF_WAIT`]; `config --get` runs no program. Not set ⇒ `None`
/// quietly; a value not taken, a git that did not answer ⇒ `None` and one `autocrlf_unread`
/// line in the log. Kept per folder for [`AUTOCRLF_KEEP`].
pub(crate) fn author_autocrlf(dir: &Path) -> Option<&'static str> {
    type Kept = HashMap<PathBuf, (std::time::Instant, Option<&'static str>)>;
    static KEPT: Mutex<Option<Kept>> = Mutex::new(None);
    let now = std::time::Instant::now();
    if let Some((at, v)) = KEPT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
        .and_then(|k| k.get(dir).copied())
    {
        if now.duration_since(at) < AUTOCRLF_KEEP {
            return v;
        }
    }
    AUTOCRLF_ASKED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let v = ask_autocrlf(dir);
    let mut k = KEPT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let k = k.get_or_insert_with(HashMap::new);
    // a few repos at most; an old entry goes when the map grows
    if k.len() > 64 {
        k.retain(|_, (at, _)| now.duration_since(*at) < AUTOCRLF_KEEP);
    }
    k.insert(dir.to_path_buf(), (now, v));
    v
}

fn ask_autocrlf(dir: &Path) -> Option<&'static str> {
    let Some(git) = git_on_path() else {
        tracing::warn!(why = "no git on PATH", "autocrlf_unread");
        return None;
    };
    let c = autocrlf_command(&git, dir, |k| std::env::var_os(k));
    let (code, out) = crate::gh_view::run_timed(c, &crate::timers::GIT_AUTOCRLF_WAIT, None);
    autocrlf_answer(code, &out).unwrap_or_else(|why| {
        tracing::warn!(why, "autocrlf_unread");
        None
    })
}

/// The one read's command (afb95 REVIEW-r45-crlf L1, code review L2): `git` by its absolute
/// path, an environment of only the person's HOME / USERPROFILE and SystemRoot (`env` reads
/// them; nothing else, no `GIT_*`), no fsmonitor, no network, no pager. Git for Windows finds
/// its own `<install>\etc\gitconfig` from where it runs, not from the environment.
pub(crate) fn autocrlf_command(
    git: &Path,
    dir: &Path,
    env: impl Fn(&str) -> Option<std::ffi::OsString>,
) -> Command {
    let mut c = Command::new(git);
    c.env_clear();
    for k in AUTOCRLF_ENV {
        if let Some(v) = env(k) {
            c.env(k, v);
        }
    }
    c.args([
        "-c",
        "core.fsmonitor=false",
        "-c",
        "protocol.allow=never",
        "--no-pager",
        "-C",
    ])
    .arg(dir)
    .args(["config", "--get", "core.autocrlf"]);
    c
}

/// The only variables the one read is given.
pub(crate) const AUTOCRLF_ENV: [&str; 3] = ["HOME", "USERPROFILE", "SystemRoot"];

/// `git config --get core.autocrlf`'s end and output ⇒ the word ([`autocrlf_word`]), `None`
/// when it is not set anywhere (git ends 1 and says nothing: aibd's git says nothing either, as
/// before), or why it was not read (one `autocrlf_unread` log line, and nothing is given).
pub(crate) fn autocrlf_answer(
    code: Option<i32>,
    out: &[u8],
) -> Result<Option<&'static str>, &'static str> {
    match code {
        Some(1) if out.is_empty() => Ok(None),
        Some(0) => autocrlf_word(&String::from_utf8_lossy(out))
            .map(Some)
            .ok_or("a value not taken"),
        _ => Err("git did not answer"),
    }
}

/// [`git_command`] with the line-end word given (`None`: the argv of every platform before).
pub(crate) fn git_command_with(
    dir: &Path,
    hooks: &Path,
    args: &[&str],
    eol: Option<&'static str>,
) -> Command {
    let home = hooks.parent().unwrap_or(hooks);
    let mut c = Command::new("git");
    c.env_clear()
        .envs(git_env(home))
        .arg("-C")
        .arg(dir)
        .arg("-c")
        .arg(format!("core.hooksPath={}", hooks.display()))
        .args(["-c", "core.fsmonitor=false", "-c", "protocol.allow=never"])
        // afb95 e7b362852c646b50 N3: a commit's parents are read of the commit, never of a
        // commit-graph file beside it
        .args(["-c", "core.commitGraph=false"])
        // a repo may say rerere.enabled (the real ez2-aib does, so it is on the list); aibd
        // never replays resolutions recorded in a seat-writable .git/rr-cache into a 合回
        .args(["-c", "rerere.enabled=false"])
        .args(NO_TIDY);
    if let Some(w) = eol {
        c.arg("-c").arg(format!("core.autocrlf={w}"));
    }
    c.args(args).stdin(Stdio::null());
    c
}

/// The repo's top folder, or why not (a registered path must be a repo's top).
pub fn repo_top(path: &Path, hooks: &Path) -> Result<PathBuf, String> {
    let top = git(path, hooks, &["rev-parse", "--show-toplevel"])?;
    Ok(PathBuf::from(top))
}

/// Open the seat's tree on `base` with a new branch; every git call here runs with
/// `core.hooksPath` at aibd's empty folder, and the tree keeps that in its own config
/// (BOUNDARY §1; CHECK-pv-up M2). Returns the head the tree starts at.
pub fn open_tree(
    repo: &Path,
    tree: &Path,
    branch: &str,
    base: &str,
    hooks: &Path,
) -> Result<String, String> {
    std::fs::create_dir_all(hooks).map_err(|e| format!("hooks folder: {e}"))?;
    if let Some(parent) = tree.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("seat folder: {e}"))?;
    }
    let tree_s = tree.to_string_lossy().into_owned();
    git(
        repo,
        hooks,
        &["worktree", "add", "-b", branch, &tree_s, base],
    )?;
    git(
        tree,
        hooks,
        &["config", "extensions.worktreeConfig", "true"],
    )?;
    let hooks_s = hooks.to_string_lossy().into_owned();
    git(
        tree,
        hooks,
        &["config", "--worktree", "core.hooksPath", &hooks_s],
    )?;
    if cfg!(windows) {
        git(
            tree,
            hooks,
            &["config", "--worktree", "core.longpaths", "true"],
        )?;
    }
    git(tree, hooks, &["rev-parse", "HEAD"])
}

/// What would be lost if the tree went away: files not committed, and commits on the
/// seat's branch not in `base`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Left {
    pub uncommitted: usize,
    pub unmerged: usize,
}

pub fn left_in(tree: &Path, base: &str, hooks: &Path) -> Result<Left, String> {
    let st = git(tree, hooks, &["status", "--porcelain", NOT_INSIDE])?;
    let range = format!("{base}..HEAD");
    let ahead = git(tree, hooks, &["rev-list", "--count", &range])?;
    Ok(Left {
        uncommitted: st.lines().filter(|l| !l.trim().is_empty()).count(),
        unmerged: ahead
            .parse()
            .map_err(|_| format!("rev-list gave {ahead}"))?,
    })
}

/// Beside a seat's own copy (`seat-work/<wt>/`, outside the copy the seat writes in): which
/// folder it was copied from and whose it is, written by aibd when it opened the copy.
pub const BASE_FILE: &str = "aibd-base.json";
/// Where aibd keeps, in the author's repository, the last head it took from a seat's copy.
pub const TAKEN_REF: &str = "refs/aibd/seat/";

/// COUNCIL-worktree-gitdir-7ebca-1120 (a): a seat's own copy is a separate clone made with
/// `--no-hardlinks`, not a worktree: a worktree writes the author's `.git` (refs, `config`, so
/// `core.fsmonitor` / `core.hooksPath` would run the seat's program in the author's next git)
/// and hard-linked objects could be rewritten in place. The copy is on `branch` from the
/// folder's HEAD; [`BASE_FILE`] beside it names the folder and its `author`. The head copied.
pub fn open_clone(
    src: &Path,
    tree: &Path,
    branch: &str,
    author: &str,
    hooks: &Path,
) -> Result<String, String> {
    std::fs::create_dir_all(hooks).map_err(|e| format!("hooks folder: {e}"))?;
    // b4297 MEASURE-seatcopy-bigrepo (519d0 06:15 做 B): the copy is fetched over file://, so
    // git runs upload-pack in the author's folder; its settings are checked first (c18)
    repo_safe(src)?;
    // 2.4.5 B (r12c §3): not while work is merged into the folder or brought into it
    let lock = base_lock(src)?;
    let _held = lock.lock().unwrap_or_else(|e| e.into_inner());
    let parent = tree
        .parent()
        .ok_or_else(|| "the copy has no folder above it".to_owned())?;
    std::fs::create_dir_all(parent).map_err(|e| format!("seat folder: {e}"))?;
    let (src_s, tree_s) = (
        src.to_string_lossy().into_owned(),
        tree.to_string_lossy().into_owned(),
    );
    // file:// sends only what the branches reach as a pack (ez2-aib: 58 MB, 2.7 s) where a
    // path copies the whole objects folder, loose and unreachable objects and leftover
    // tmp_pack files included (428 MB, 8.4 s); history is the same
    // N1: the upload-pack this starts in the author's folder inherits git()'s -c (empty
    // core.hooksPath, core.fsmonitor=false, protocol.allow=never) through GIT_CONFIG_PARAMETERS
    let url = file_url(&src_s);
    git(
        parent,
        hooks,
        &[
            "-c",
            "protocol.file.allow=always",
            "clone",
            "--no-hardlinks",
            "--no-tags",
            "-q",
            &url,
            &tree_s,
        ],
    )?;
    let head = git(tree, hooks, &["rev-parse", "HEAD"])?;
    git(tree, hooks, &["checkout", "-q", "-b", branch])?;
    let hooks_s = hooks.to_string_lossy().into_owned();
    git(tree, hooks, &["config", "core.hooksPath", &hooks_s])?;
    if cfg!(windows) {
        git(tree, hooks, &["config", "core.longpaths", "true"])?;
    }
    let base = serde_json::json!({"base": src_s, "author": author}).to_string();
    std::fs::write(parent.join(BASE_FILE), base).map_err(|e| format!("base file: {e}"))?;
    Ok(head)
}

/// `file://` URL of an absolute folder, Mac (`/a/b` → `file:///a/b`) or Windows (`C:\a` or
/// `\\?\C:\a` → `file:///C:/a`).
fn file_url(path: &str) -> String {
    let p = path.replace('\\', "/");
    let p = p.strip_prefix("//?/").unwrap_or(&p);
    if p.starts_with('/') {
        format!("file://{p}")
    } else {
        format!("file:///{p}")
    }
}

/// The folder a copy came off and its author, from [`BASE_FILE`] beside the copy.
pub fn base_of(tree: &Path) -> Option<(PathBuf, String)> {
    let raw = std::fs::read_to_string(tree.parent()?.join(BASE_FILE)).ok()?;
    let v: serde_json::Value = serde_json::from_str(&raw).ok()?;
    Some((
        PathBuf::from(v["base"].as_str()?),
        v["author"].as_str()?.to_owned(),
    ))
}

/// The copy's branch and head read as plain files (no git run in the copy: its own config,
/// which the seat writes, could name a filter or fsmonitor program). afb95 REVIEW 7.1.2
/// 6.1+6.3 L1 (here before 6.3): read as [`head_now`] reads, through [`plain_read`], so a ref
/// the seat turned into a FIFO or a link is not waited on or followed.
pub fn clone_head(tree: &Path) -> Option<(String, String)> {
    let dot = tree.join(".git");
    if !std::fs::symlink_metadata(&dot).ok()?.file_type().is_dir() {
        return None;
    }
    let head = plain_read(&dot, "HEAD", HEAD_NOW_MAX)?;
    let r = head.trim().strip_prefix("ref: ")?.trim().to_owned();
    let branch = r.strip_prefix("refs/heads/")?.to_owned();
    let ok_name = !branch.is_empty()
        && !branch.contains("..")
        && branch
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_./".contains(&b));
    if !ok_name {
        return None;
    }
    let sha = ref_sha(&dot, &r)?;
    full_sha(&sha).then_some((branch, sha))
}

/// The sha a branch ref names, read as plain files: its loose file when there is one (one
/// there but not plain gives none, packed-refs is not read instead), else its line in
/// `packed-refs`.
fn ref_sha(dot: &Path, r: &str) -> Option<String> {
    if std::fs::symlink_metadata(dot.join(r)).is_ok() {
        return Some(plain_read(dot, r, HEAD_NOW_MAX)?.trim().to_owned());
    }
    let packed = plain_read(dot, "packed-refs", PACKED_REFS_MAX)?;
    packed.lines().find_map(|l| {
        let (sha, name) = l.split_once(' ')?;
        (name.trim() == r).then(|| sha.to_owned())
    })
}

/// The most [`head_now`] reads of `HEAD` or a loose ref: 4 KiB (a ref is one line).
pub const HEAD_NOW_MAX: u64 = 4096;
/// The most [`head_now`] reads of `packed-refs`: 4 MiB.
pub const PACKED_REFS_MAX: u64 = 4 << 20;

/// A plain file under `dot` at `rel` (`/`-separated), read when it is at most `max` bytes: no
/// part of the way is a link (a folder that is one, or the file itself), and nothing larger is
/// read. `None` for anything else.
pub(crate) fn plain_read(dot: &Path, rel: &str, max: u64) -> Option<String> {
    use std::io::Read;
    let mut p = dot.to_path_buf();
    for part in rel.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return None;
        }
        p.push(part);
        // a link on the way (a folder, or the file itself) is not followed
        if std::fs::symlink_metadata(&p).ok()?.file_type().is_symlink() {
            return None;
        }
    }
    // afb95 REVIEW 7.1.2 6.1+6.3 L1: opened without following a link and without waiting (a
    // FIFO put there between the look and the open does not hold the read), then the open file
    // itself is the one looked at: plain, and within the bound
    let f = crate::model_list::open_plain(&p).ok()?;
    let md = f.metadata().ok()?;
    if !crate::model_list::plain(&md) || md.len() > max {
        return None;
    }
    let mut text = String::new();
    f.take(max.saturating_add(1))
        .read_to_string(&mut text)
        .ok()?;
    // grown between the look and the read: not read
    (u64::try_from(text.len()).ok()? <= max).then_some(text)
}

/// 7.1.2 6.3 (18992 N3, aeb5c N2; afb95 N1): the copy's head now, its `.git` read as plain
/// files, to say whether the work moved after the reviews. A hint only: what 合回 merges is the
/// head kept under the done's ref, given by aibd. The `.git` is a folder in the copy, not a link
/// and not a `gitdir:` file (a worktree's, or one a seat pointed elsewhere, a Windows path in it
/// or not); no link is followed on the way to `HEAD` or its ref; nothing over [`HEAD_NOW_MAX`]
/// (a loose ref) or [`PACKED_REFS_MAX`] (`packed-refs`) is read. A detached head is its 40 hex.
/// Anything else: `None` (R25: 合回 is not lit). No git runs.
pub fn head_now(tree: &Path) -> Option<String> {
    let dot = tree.join(".git");
    let md = std::fs::symlink_metadata(&dot).ok()?;
    if !md.file_type().is_dir() {
        return None;
    }
    let head = plain_read(&dot, "HEAD", HEAD_NOW_MAX)?;
    let head = head.trim();
    let sha = match head.strip_prefix("ref: ") {
        None => head.to_owned(),
        Some(r) => {
            let r = r.trim();
            let ok_name = r.starts_with("refs/heads/")
                && !r.contains("..")
                && r.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_./".contains(&b));
            if !ok_name {
                return None;
            }
            // a loose ref that is there but not plain is not looked for in packed-refs
            ref_sha(&dot, r)?
        }
    };
    full_sha(&sha).then_some(sha)
}

/// What the page shows under a seat in its own copy (043dd 11-20 round 2): its branch, the
/// branch of the folder it came off (`base`), commits on the seat's branch not in `base`;
/// `dirty` is not counted for a copy (it would mean running git in it), `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeState {
    pub branch: String,
    pub base: String,
    /// `None` while the copy's head is not in the author's repository yet: the list does not
    /// fetch (5d33a REVIEW-gitinseatrepo M1), so it says there is something new, uncounted.
    pub unmerged: Option<usize>,
    pub dirty: Option<usize>,
    /// The copy's head, 40 hex (N-webonly 第 4 件: what a page asks a receipt of). Read from
    /// the copy's files as text ([`clone_head`]), like `branch`: no git is run for it.
    pub head: String,
}

/// 5d33a REVIEW-gitinseatrepo M1 / M2 (11-20): a repository aibd runs git in is one a seat can
/// write (the author's folder; a registered repo's tree points at it with a `.git` file the seat
/// can rewrite). Settings there can name programs git runs on its own — a clean / smudge filter
/// (status, diff, merge), a merge driver, `core.alternateRefsCommand` (fetch), `include` of
/// another file — and no `-c` turns those off as a class (b4297 probes 11-20: filter on status,
/// smudge on merge, alternateRefsCommand on fetch and a redirected `.git` file on diff all ran).
/// So before any git there the settings are read as plain text and only these keys may appear.
///
/// Never a `log.*` key here: `log.showSignature` prints lines before the names `git log` lists,
/// and the first name would be read with them (afb95 on 690b3721f N2).
const CONFIG_OK: &[&str] = &[
    "core.repositoryformatversion",
    "core.filemode",
    "core.bare",
    "core.logallrefupdates",
    "core.ignorecase",
    "core.precomposeunicode",
    "core.symlinks",
    "core.autocrlf",
    "core.longpaths",
    "core.hookspath",
    "extensions.objectformat",
    "extensions.worktreeconfig",
    "user.name",
    "user.email",
    "pull.rebase",
    "pull.ff",
    "init.defaultbranch",
    // 5d33a PREREAD-fileurl L1: the real ez2-aib repo has rerere.enabled; it names no program
    // and aibd's own git turns it off on its command line (git()), so .git/rr-cache is not used
    "rerere.enabled",
    "rerere.autoupdate",
];
/// Keys allowed under a named section (`[remote "origin"]`, `[branch "main"]`).
const CONFIG_OK_SUB: &[(&str, &[&str])] = &[
    ("remote", &["url", "fetch", "pushurl", "tagopt", "prune"]),
    ("branch", &["remote", "merge", "rebase"]),
];

/// The keys of a git settings file that are not on the list, names only (never values), sorted.
/// A value continued on the next line counts as one not on the list.
pub fn config_keys_not_ok(text: &str) -> Vec<String> {
    let mut bad = Vec::new();
    let (mut sect, mut sub) = (String::new(), false);
    for raw in text.lines() {
        let l = raw.trim();
        if l.is_empty() || l.starts_with('#') || l.starts_with(';') {
            continue;
        }
        if let Some(h) = l.strip_prefix('[') {
            let (head, rest) = h.split_once(']').unwrap_or((h, ""));
            let head = head.trim();
            let cut = head.find([' ', '"', '.']);
            sect = cut.map_or(head, |i| &head[..i]).trim().to_ascii_lowercase();
            sub = cut.is_some();
            let rest = rest.trim();
            if !(rest.is_empty() || rest.starts_with('#') || rest.starts_with(';')) {
                bad.push(format!("{sect}.(same line)"));
            }
            continue;
        }
        if l.ends_with('\\') {
            bad.push(format!("{sect}.(continued)"));
        }
        let key = l.split('=').next().unwrap_or(l).trim().to_ascii_lowercase();
        let ok = if sub {
            CONFIG_OK_SUB
                .iter()
                .any(|(s, ks)| *s == sect && ks.contains(&key.as_str()))
        } else {
            CONFIG_OK.contains(&format!("{sect}.{key}").as_str())
        };
        if !ok {
            bad.push(format!("{sect}.{key}"));
        }
    }
    bad.sort();
    bad.dedup();
    bad
}

/// A settings file (when there) has only listed keys; it must be a plain file.
fn config_file_ok(f: &Path, what: &str) -> Result<(), String> {
    let Ok(md) = std::fs::symlink_metadata(f) else {
        return Ok(());
    };
    if !md.file_type().is_file() {
        return Err(format!("repo_unsafe: {what} is not a plain file"));
    }
    let text = std::fs::read_to_string(f).map_err(|_| format!("repo_unsafe: {what} unreadable"))?;
    let bad = config_keys_not_ok(&text);
    if bad.is_empty() {
        Ok(())
    } else {
        Err(format!("repo_unsafe: {what} {}", bad.join(" ")))
    }
}

/// The repository at `top` may have git run in it: its `.git` is a real folder (not a file or
/// link pointing elsewhere), `config` / `config.worktree` hold only listed keys, and there is no
/// `info/attributes` or `objects/info/alternates`. Read as files; no git runs. `Err` starts
/// `repo_unsafe:` and names what is wrong (key names, never values).
pub fn repo_safe(top: &Path) -> Result<(), String> {
    let dot = top.join(".git");
    let md = std::fs::symlink_metadata(&dot).map_err(|_| "repo_unsafe: no .git".to_owned())?;
    if !md.file_type().is_dir() {
        return Err("repo_unsafe: .git is not a folder".into());
    }
    // 5d33a M1' (c18): a main repository's .git has no commondir (only a worktree's gitdir
    // does); with one, git reads another repository's config
    for f in ["commondir", "info/attributes", "objects/info/alternates"] {
        if std::fs::symlink_metadata(dot.join(f)).is_ok() {
            return Err(format!("repo_unsafe: .git/{f}"));
        }
    }
    config_file_ok(&dot.join("config"), ".git/config")?;
    config_file_ok(&dot.join("config.worktree"), ".git/config.worktree")
}

/// A registered repo's tree may have git run in it: [`repo_safe`] for the repo, and the tree's
/// `.git` file names a folder right under `<repo>/.git/worktrees` whose `commondir` is the usual
/// `../..` and whose `config.worktree` holds only listed keys (5d33a M2: the seat can rewrite the
/// `.git` file to point at a repository it made).
pub fn registered_tree_safe(tree: &Path, repo_top: &Path) -> Result<(), String> {
    repo_safe(repo_top)?;
    let dot = tree.join(".git");
    let md =
        std::fs::symlink_metadata(&dot).map_err(|_| "repo_unsafe: tree has no .git".to_owned())?;
    if !md.file_type().is_file() {
        return Err("repo_unsafe: the tree's .git is not a file".into());
    }
    let text = std::fs::read_to_string(&dot)
        .map_err(|_| "repo_unsafe: tree .git unreadable".to_owned())?;
    let g = text
        .trim()
        .strip_prefix("gitdir:")
        .ok_or("repo_unsafe: tree .git has no gitdir")?
        .trim();
    let gd =
        std::fs::canonicalize(g).map_err(|_| "repo_unsafe: tree .git points nowhere".to_owned())?;
    let wts = std::fs::canonicalize(repo_top.join(".git").join("worktrees"))
        .map_err(|_| "repo_unsafe: repo has no worktrees folder".to_owned())?;
    if gd.parent() != Some(wts.as_path()) {
        return Err("repo_unsafe: tree .git points outside the registered repo".into());
    }
    let common = std::fs::read_to_string(gd.join("commondir")).unwrap_or_default();
    if common.trim() != "../.." {
        return Err("repo_unsafe: tree commondir moved".into());
    }
    config_file_ok(&gd.join("config.worktree"), "tree config.worktree")
}

/// A seat's copy whose `.git` names no head aibd can read (5d33a N7 L1: a seat pointed it
/// elsewhere): a refusal over settings, like [`repo_safe`]'s.
pub const COPY_HEAD_UNREADABLE: &str = "repo_unsafe: the copy's .git names no readable head";

/// The copy's head brought into the author's repository (objects and a hidden ref
/// `refs/aibd/seat/<wt>` only: nothing checked out, no branch moved), run in the author's
/// repository; the copy only serves the fetch. `(base folder, sha, base branch)`.
pub(crate) fn take_head(tree: &Path, hooks: &Path) -> Result<(PathBuf, String, String), String> {
    let (base_dir, _) = base_of(tree).ok_or("no base file beside the copy")?;
    let (sha, base) = take_head_into(&base_dir, tree, hooks)?;
    Ok((base_dir, sha, base))
}

/// [`take_head`] into the folder `base_dir`, the one its caller read (and holds, 合回): the base
/// file is not read again, the seat can write it meanwhile (afb95 449ff0a17 L2). `(sha, base
/// branch)`.
fn take_head_into(base_dir: &Path, tree: &Path, hooks: &Path) -> Result<(String, String), String> {
    // 5d33a M1: the author's folder is one a seat writes; no git there unless its settings are plain
    repo_safe(base_dir)?;
    // 5d33a N7 L1: the copy's .git is in the seat's folder; one pointed elsewhere is a settings
    // problem the person fixes (a 壞了 card), not a git failure
    let (branch, sha) = clone_head(tree).ok_or(COPY_HEAD_UNREADABLE)?;
    let have = git(
        base_dir,
        hooks,
        &["cat-file", "-e", &format!("{sha}^{{commit}}")],
    )
    .is_ok();
    if !have {
        let wt = tree
            .parent()
            .and_then(Path::file_name)
            .and_then(|n| n.to_str())
            .ok_or("no seat folder name")?;
        let tree_s = tree.to_string_lossy().into_owned();
        let spec = format!("+refs/heads/{branch}:{TAKEN_REF}{wt}");
        git(
            base_dir,
            hooks,
            &[
                "-c",
                "protocol.file.allow=always",
                "fetch",
                "-q",
                "--no-tags",
                "--no-recurse-submodules",
                &tree_s,
                &spec,
            ],
        )?;
    }
    let base = git(base_dir, hooks, &["rev-parse", "--abbrev-ref", "HEAD"])?;
    Ok((sha, base))
}

/// [`TreeState`] of the copy at `tree`.
pub fn tree_state(tree: &Path, hooks: &Path) -> Result<TreeState, String> {
    // for the seat list: nothing fetched (5d33a M1: every list fetched into the author's
    // repository); only rev-parse / cat-file / rev-list there, after repo_safe
    let (base_dir, _) = base_of(tree).ok_or("no base file beside the copy")?;
    repo_safe(base_dir.as_path())?;
    let (branch, sha) = clone_head(tree).ok_or(COPY_HEAD_UNREADABLE)?;
    let base = git(&base_dir, hooks, &["rev-parse", "--abbrev-ref", "HEAD"])?;
    let present = git(
        &base_dir,
        hooks,
        &["cat-file", "-e", &format!("{sha}^{{commit}}")],
    )
    .is_ok();
    let unmerged = if present {
        let n = git(&base_dir, hooks, &["rev-list", "--count", &sha, "^HEAD"])?;
        Some(n.trim().parse::<usize>().map_err(|e| e.to_string())?)
    } else {
        None
    };
    Ok(TreeState {
        branch,
        base,
        unmerged,
        dirty: None,
        head: sha,
    })
}

/// Where aibd keeps, in the author's repository, the heads an AI Dev Flow ticket was claimed and
/// handed in at (3.1 做法 r3 §3, 18992 L1): `refs/aibd/dev-flow/<ticket>/claim` and `…/done`,
/// beside [`TAKEN_REF`]. The claim head stays there whatever the seat does to its branch later,
/// so what the hand-in brings can always be counted from it.
pub const FLOW_REF: &str = "refs/aibd/dev-flow/";

/// Which head of a ticket [`keep_head`] keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlowHead {
    /// When the seat claimed the ticket.
    Claim,
    /// When the seat handed it in.
    Done,
    /// FLOW 6.2.2 §2.3, §2.7 (18992 keep_head): the snapshot S a rollback made of the author's
    /// folder, its number for the item (1..=[`MADE_N_MAX`], aibd's) and its 40 hex, made by aibd
    /// in the author's repository: `…/<item>/snapshot/<n>`.
    Snapshot { n: u16, sha: String },
    /// FLOW 6.2.2 §2.4: the new head R a rollback made: `…/<item>/rollback/<n>`.
    Rollback { n: u16, sha: String },
}

impl FlowHead {
    /// The last part of the ref's name: every kind named here, none by a word from outside (R29).
    fn word(&self) -> String {
        match self {
            FlowHead::Claim => "claim".to_owned(),
            FlowHead::Done => "done".to_owned(),
            FlowHead::Snapshot { n, .. } => format!("snapshot/{n}"),
            FlowHead::Rollback { n, .. } => format!("rollback/{n}"),
        }
    }
}

/// The most snapshots or rollbacks of one item (`…/snapshot/<n>`: 1 to this, decimal).
pub const MADE_N_MAX: u16 = 9999;

/// AIB's own name on the commits a rollback makes (18992 6.2 r2 L2: aibd's HOME has no
/// `user.*`, and the author's repository may have none): given with `-c`, never read.
pub const AIB_NAME: &str = "AIB";
/// AIB's own address on those commits.
pub const AIB_MAIL: &str = "aibd@aibd.invalid";

/// Why AIB could not check a seat's work itself (3.1 做法 r3 §3 沒辦法核): never a guess; the
/// hand-in is not taken while it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CannotCheck {
    /// No [`BASE_FILE`] beside the folder: not a seat's own copy.
    NoBase,
    /// The author's repository is not one aibd runs git in ([`repo_safe`]'s words).
    RepoUnsafe(String),
    /// The copy's `.git` names no head aibd can read as files ([`COPY_HEAD_UNREADABLE`]).
    HeadUnreadable,
    /// A ticket id or a head not of the one shape aibd takes.
    BadName,
    /// git did not start or said no (its words).
    Git(String),
    /// More files, or more in them, than one look reads: the work is to be split.
    TooBig,
    /// A `#!` line, or where a link leads, longer than one look reads: splitting does not help.
    LongLine,
    /// What AIB kept itself (a ticket, what it read of a done) does not read back.
    RecordUnreadable,
    /// The key that tells one test command from another is not there
    /// ([`crate::work_audit::key::missing`]).
    RunsKey,
    /// The seat ran more commands than are read back.
    ManyCommands,
}

/// A ticket id aibd puts in a ref name: 1–64 of a-z 0-9 `_` `-`, not starting with `-` (a
/// dev-flow id is a prefix and 16 hex); nothing git reads as a path, a pattern or an option.
pub fn flow_ticket_ok(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && !id.starts_with('-')
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

/// A full head, 40 hex: never an option, a range or a name.
pub(crate) fn full_sha(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// [`take_head`]'s refusal as a [`CannotCheck`].
fn cannot(e: String) -> CannotCheck {
    if e == COPY_HEAD_UNREADABLE {
        CannotCheck::HeadUnreadable
    } else if e.starts_with("repo_unsafe:") {
        CannotCheck::RepoUnsafe(e)
    } else {
        CannotCheck::Git(e)
    }
}

/// 3.1 做法 r3 §3: take a seat's committed head into the author's repository ([`take_head`]: the
/// copy's `.git` read as files, git only in the author's repository after [`repo_safe`]) and keep
/// it under the ticket's own ref, [`FLOW_REF`]`<ticket>/claim` or `/done`. Called at claim time
/// too, so the claim head is there when the hand-in is checked. The head, 40 hex.
///
/// FLOW 6.2.2 §2.7: a [`FlowHead::Snapshot`] or [`FlowHead::Rollback`] is a head aibd made
/// itself; `tree` is then the author's repository, and the head is kept as `…/snapshot/<n>` or
/// `…/rollback/<n>` only as [`head_to_keep`] checks it. This stays the one place a ref is
/// written (sent_trail).
pub fn keep_head(
    tree: &Path,
    hooks: &Path,
    ticket: &str,
    which: FlowHead,
) -> Result<String, CannotCheck> {
    if !flow_ticket_ok(ticket) {
        return Err(CannotCheck::BadName);
    }
    let (base_dir, sha) = head_to_keep(tree, hooks, ticket, &which)?;
    let name = format!("{FLOW_REF}{ticket}/{}", which.word());
    git(&base_dir, hooks, &["update-ref", &name, &sha]).map_err(CannotCheck::Git)?;
    Ok(sha)
}

/// The repository and the head [`keep_head`] writes. A claim's or a done's: the seat's copy at
/// `tree` taken into the author's repository ([`take_head`]). A snapshot's or a rollback's (FLOW
/// 6.2.2 §2.7, 18992 keep_head): made by aibd in the author's repository at `tree` itself, kept
/// only when its number is 1..=[`MADE_N_MAX`], its sha 40 lower-case hex naming a commit there
/// (after [`repo_safe`]) and its name not taken yet (a kept snapshot is never moved).
fn head_to_keep(
    tree: &Path,
    hooks: &Path,
    ticket: &str,
    which: &FlowHead,
) -> Result<(PathBuf, String), CannotCheck> {
    match which {
        FlowHead::Claim | FlowHead::Done => {
            let (base_dir, _) = base_of(tree).ok_or(CannotCheck::NoBase)?;
            repo_safe(&base_dir).map_err(CannotCheck::RepoUnsafe)?;
            let (base_dir, sha, _) = take_head(tree, hooks).map_err(cannot)?;
            Ok((base_dir, sha))
        }
        FlowHead::Snapshot { n, sha } | FlowHead::Rollback { n, sha } => {
            let lower_hex = sha.len() == 40
                && sha
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
            if !(1..=MADE_N_MAX).contains(n) || !lower_hex {
                return Err(CannotCheck::BadName);
            }
            repo_safe(tree).map_err(CannotCheck::RepoUnsafe)?;
            let commit = format!("{sha}^{{commit}}");
            git(tree, hooks, &["cat-file", "-e", &commit]).map_err(CannotCheck::Git)?;
            let kept_as = format!("{FLOW_REF}{ticket}/{}", which.word());
            let taken = git(tree, hooks, &["rev-parse", "--verify", "--quiet", &kept_as]);
            if taken.is_ok() {
                return Err(CannotCheck::Git(format!("{kept_as} is kept already")));
            }
            Ok((tree.to_path_buf(), sha.clone()))
        }
    }
}

/// 3.1 做法 r3 §3: the files a hand-in brings, counted in the author's repository at `base_dir`
/// (after [`repo_safe`]; fixed arguments, no hooks) exactly as [`merge_back`] counts what it
/// would merge ([`names_brought`]): every commit of `done` in neither `claim` nor the author's
/// HEAD, each against every parent. Files not committed are not in it (合回 does not bring them).
/// `claim` and `done` are full heads ([`keep_head`]).
pub fn names_between(
    base_dir: &Path,
    hooks: &Path,
    claim: &str,
    done: &str,
) -> Result<Vec<String>, CannotCheck> {
    if !full_sha(claim) || !full_sha(done) {
        return Err(CannotCheck::BadName);
    }
    repo_safe(base_dir).map_err(CannotCheck::RepoUnsafe)?;
    names_brought(base_dir, hooks, done, &[claim], None).map_err(CannotCheck::Git)
}

/// 2.4.5 B 做法 r10 §1: the files every commit from `claim` to `head` touched, the ones the
/// author's HEAD holds too: what a seat whose copy stood at `claim` would take in with `head`. The
/// count is [`names_between`]'s but for that, merges read against their parents all the same; a
/// settings file a merge has as `claim` has it is not counted (afb95 on b6d2093fd L2: the merges
/// of the author's folder itself are in the range, and list what the seat has already).
pub fn names_taken_in(
    base_dir: &Path,
    hooks: &Path,
    claim: &str,
    head: &str,
) -> Result<Vec<String>, CannotCheck> {
    if !full_sha(claim) || !full_sha(head) {
        return Err(CannotCheck::BadName);
    }
    repo_safe(base_dir).map_err(CannotCheck::RepoUnsafe)?;
    names_brought(base_dir, hooks, head, &[claim], Some(claim)).map_err(CannotCheck::Git)
}

/// 7.1.2 6.1 (18992 N1, aeb5c N1): the files the seat committed before its first claim that 合回
/// would bring too: [`names_between`] with the claim's head where the done goes and the author's
/// HEAD (`rev-parse`, in the author's repository after [`repo_safe`]) as what is left out, so
/// `<claim> ^HEAD`. The same count, never a git run in the seat's folder (R34).
pub fn before_claim(
    base_dir: &Path,
    hooks: &Path,
    claim: &str,
) -> Result<Vec<String>, CannotCheck> {
    if !full_sha(claim) {
        return Err(CannotCheck::BadName);
    }
    repo_safe(base_dir).map_err(CannotCheck::RepoUnsafe)?;
    let head = git(base_dir, hooks, &["rev-parse", "--verify", "HEAD^{commit}"])
        .map_err(CannotCheck::Git)?;
    names_between(base_dir, hooks, &head, claim)
}

/// The most [`file_has`] reads of one file: 1 MiB.
pub const FILE_HAS_MAX: u64 = 1 << 20;

/// 3.1 做法 r3 §3 (18992 r2 N1): whether the file `path` at the full head `head` holds `needle`
/// (a test file is one with `mod tests` in it), read in the author's repository at `base_dir`
/// (after [`repo_safe`]; `cat-file blob` runs no filter or textconv), never in the seat's folder.
pub fn file_has(
    base_dir: &Path,
    hooks: &Path,
    head: &str,
    path: &str,
    needle: &str,
) -> Result<bool, CannotCheck> {
    let path_ok =
        !path.is_empty() && !path.starts_with('-') && !path.contains('\0') && !path.contains('\n');
    if !full_sha(head) || !path_ok {
        return Err(CannotCheck::BadName);
    }
    repo_safe(base_dir).map_err(CannotCheck::RepoUnsafe)?;
    let spec = format!("{head}:{path}");
    // afb95 REVIEW 81e770d4f N3: a file is read whole, so one over the bound is 沒辦法核
    let size = git(base_dir, hooks, &["cat-file", "-s", &spec]).map_err(CannotCheck::Git)?;
    if size.parse::<u64>().map_or(true, |n| n > FILE_HAS_MAX) {
        return Err(CannotCheck::Git(format!(
            "{path} is over {FILE_HAS_MAX} bytes"
        )));
    }
    let text = git(base_dir, hooks, &["cat-file", "blob", &spec]).map_err(CannotCheck::Git)?;
    Ok(text.contains(needle))
}

/// 2.4.5 B (18992 r4b): the author's HEAD at `base_dir` when it holds `head` already; none: it
/// does not. Read in the author's repository (after [`repo_safe`]); `head` a full head.
pub fn base_holds(
    base_dir: &Path,
    hooks: &Path,
    head: &str,
) -> Result<Option<String>, CannotCheck> {
    if !full_sha(head) {
        return Err(CannotCheck::BadName);
    }
    repo_safe(base_dir).map_err(CannotCheck::RepoUnsafe)?;
    let now = git(base_dir, hooks, &["rev-parse", "--verify", "HEAD^{commit}"])
        .map_err(CannotCheck::Git)?;
    let now = now.trim().to_owned();
    let args = ["merge-base", "--is-ancestor", head, now.as_str()];
    match git_code(base_dir, hooks, &args).map_err(CannotCheck::Git)? {
        (0, _) => Ok(Some(now)),
        (1, _) => Ok(None),
        (c, _) => Err(CannotCheck::Git(format!("merge-base said {c}"))),
    }
}

/// The commits heads stand on that the author's HEAD does not hold (2.4.5 B 做法 r8 §1).
#[derive(Debug, Clone, Default)]
pub struct Graph {
    /// Each such commit and its parents.
    parents: HashMap<String, Vec<String>>,
    /// Every head asked for that the repository has.
    known: HashSet<String>,
}

impl Graph {
    pub fn new(parents: HashMap<String, Vec<String>>, known: HashSet<String>) -> Graph {
        Graph { parents, known }
    }

    /// `head` is in the repository (a test's way to say the author's folder has it).
    #[cfg(test)]
    pub(crate) fn with_known(mut self, head: &str) -> Graph {
        self.known.insert(head.to_owned());
        self
    }

    /// The repository has it: a head asked for, or a commit of the graph.
    pub fn known(&self, head: &str) -> bool {
        self.known.contains(head) || self.fresh(head)
    }

    /// The author's HEAD does not hold it.
    pub fn fresh(&self, commit: &str) -> bool {
        self.parents.contains_key(commit)
    }

    /// `head` and all it stands on, without what the author's HEAD holds.
    pub fn under(&self, head: &str) -> HashSet<&str> {
        let mut out = HashSet::new();
        let mut next = vec![head];
        while let Some(c) = next.pop() {
            if let Some((c, parents)) = self.parents.get_key_value(c) {
                if out.insert(c.as_str()) {
                    next.extend(parents.iter().map(String::as_str));
                }
            }
        }
        out
    }
}

/// Heads in one run of git: its input is written whole before its output is read ([`git_in`]),
/// so one run takes no more than a pipe holds.
const HEADS_A_RUN: usize = 100;

/// [`Graph`] of `heads` in the author's repository at `base_dir` (after [`repo_safe`]); the
/// author's HEAD read once. A head that is not a full head is an error; one the repository does
/// not have is not [`Graph::known`].
pub fn graph_of(base_dir: &Path, hooks: &Path, heads: &[&str]) -> Result<Graph, String> {
    if let Some(bad) = heads.iter().find(|h| !full_sha(h)) {
        return Err(format!("not a full head: {bad}"));
    }
    let now = git(base_dir, hooks, &["rev-parse", "--verify", "HEAD^{commit}"])?;
    let mut g = Graph::default();
    for some in heads.chunks(HEADS_A_RUN) {
        let asked = format!("{}\n", some.join("\n"));
        let args = ["cat-file", "--batch-check=%(objectname) %(objecttype)"];
        let said = git_in(base_dir, hooks, &args, Some(asked.as_bytes()), None)?;
        let there: Vec<&str> = said
            .lines()
            .filter_map(|l| l.strip_suffix(" commit"))
            .collect();
        if said.lines().count() != some.len() {
            return Err("cat-file did not answer for every head".to_owned());
        }
        if there.is_empty() {
            continue;
        }
        let asked = format!("{}\n^{now}\n", there.join("\n"));
        let args = ["rev-list", "--parents", "--stdin"];
        let said = git_in(base_dir, hooks, &args, Some(asked.as_bytes()), None)?;
        for l in said.lines() {
            let mut ids = l.split_whitespace().map(str::to_owned);
            if let Some(c) = ids.next() {
                g.parents.insert(c, ids.collect());
            }
        }
        g.known.extend(there.into_iter().map(str::to_owned));
    }
    Ok(g)
}

/// FLOW 6.2.1 (做法 r2 §1 變大就停): the lines added and taken away between two full heads, read
/// in the author's repository at `base_dir` (after [`repo_safe`]; `diff --numstat` with no
/// external diff and no textconv); a binary file counts 0.
pub fn lines_between(
    base_dir: &Path,
    hooks: &Path,
    from: &str,
    to: &str,
) -> Result<u64, CannotCheck> {
    if !full_sha(from) || !full_sha(to) {
        return Err(CannotCheck::BadName);
    }
    repo_safe(base_dir).map_err(CannotCheck::RepoUnsafe)?;
    let args = [
        "diff",
        "--numstat",
        "--no-renames",
        "--no-ext-diff",
        "--no-textconv",
        from,
        to,
    ];
    let out = git(base_dir, hooks, &args).map_err(CannotCheck::Git)?;
    let mut n: u64 = 0;
    for line in out.lines() {
        let mut parts = line.split('\t');
        for _ in 0..2 {
            let v = parts
                .next()
                .and_then(|x| x.parse::<u64>().ok())
                .unwrap_or(0);
            n = n.saturating_add(v);
        }
    }
    Ok(n)
}

/// A submodule's move is a file touched, whatever `.gitmodules` says (afb95 on 2.4.5 B r12a).
const IGNORES_NONE: &str = "--ignore-submodules=none";

/// The one count of what `head` brings into the repository at `dir` ([`merge_back`]'s list and
/// [`names_between`]'s), in the range `<head> ^<each of not> ^HEAD` (`^HEAD`: what the author's
/// branch already has is left out; with `had`, the head a seat has already, it is not, and a
/// merge's settings file that is the same there is not listed, [`names_taken_in`]):
/// - every commit but merges, against its one parent (`git log --no-merges --no-renames
///   --name-only`; renames as delete + add);
/// - every merge M against each parent after the first, `git diff M^k M` for k >= 2 (18992
///   12-11: seats align with merge, never rebase, so such merges are the rule). A file brought
///   unchanged from that side is not listed; a conflict the seat solved, and a change of that
///   side the seat dropped (the result equal to its own side), are. Never against the first
///   parent alone: that lists the whole base; never "different from every parent" only
///   (dense-combined): that misses a dropped change, which merged back would undo the base's.
///
/// Sorted, each name once.
fn names_brought(
    dir: &Path,
    hooks: &Path,
    head: &str,
    not: &[&str],
    had: Option<&str>,
) -> Result<Vec<String>, String> {
    names_by(&|args| git(dir, hooks, args), head, not, had)
}

/// The files every commit at or under `head` touched, what is under `had` left out: what a folder
/// at `had` (none: an empty one, `nothing` the tree with no file) would take in with `head`, the
/// repository's own HEAD holding it or not ([`names_taken_in`]'s count; after [`repo_safe`]).
pub(crate) fn names_over(
    dir: &Path,
    hooks: &Path,
    head: &str,
    had: Option<&str>,
    nothing: &str,
) -> Result<Vec<String>, String> {
    match had {
        Some(h) => names_brought(dir, hooks, head, &[h], Some(h)),
        None => names_brought(dir, hooks, head, &[], Some(nothing)),
    }
}

/// A git run in the author's repository: its stdout trimmed, as [`git`] gives it.
pub(crate) type Run<'a, E> = &'a dyn Fn(&[&str]) -> Result<String, E>;

/// [`names_brought`] by `run` (a reader in its time gives its own, `seat_diff`).
pub(crate) fn names_by<E>(
    run: Run<'_, E>,
    head: &str,
    not: &[&str],
    had: Option<&str>,
) -> Result<Vec<String>, E> {
    let nots: Vec<String> = not.iter().map(|n| format!("^{n}")).collect();
    let mut range = vec![head];
    range.extend(nots.iter().map(String::as_str));
    if had.is_none() {
        range.push("^HEAD");
    }
    let mut args = vec![
        "log",
        "--no-merges",
        "--no-renames",
        IGNORES_NONE,
        "--name-only",
        "--format=",
        "-z",
    ];
    args.extend(range.iter().copied());
    let mut names = nul_names(&run(&args)?);
    let mut args = vec!["rev-list", "--merges", "--parents"];
    args.extend(range.iter().copied());
    let merges = run(&args)?;
    for line in merges.lines() {
        let mut ids = line.split_whitespace();
        let Some(merge) = ids.next() else {
            continue;
        };
        for parent in ids.skip(1) {
            let parent_diff = ["diff", "--no-renames", "--name-only", "-z", parent, merge];
            let got = run(&[&parent_diff[..], &[IGNORES_NONE]].concat())?;
            for p in nul_names(&got) {
                let same = match had {
                    Some(h) if loads_as_settings(&p) => same_in(run, h, merge, &p)?,
                    _ => false,
                };
                if !same {
                    names.push(p);
                }
            }
        }
    }
    names.sort();
    names.dedup();
    Ok(names)
}

/// The file `path` is the same in the commits `a` and `b` (or in neither).
fn same_in<E>(run: Run<'_, E>, a: &str, b: &str, path: &str) -> Result<bool, E> {
    let of = |c: &str| run(&["ls-tree", "-z", "--full-tree", c, "--", path]);
    Ok(of(a)? == of(b)?)
}

/// Names git wrote with `-z`, each as it is: a name may end in a space (afb95 on 28938b4e7 N1).
fn nul_names(out: &str) -> Vec<String> {
    let names = out.split('\0').filter(|p| !p.is_empty());
    names.map(str::to_owned).collect()
}

/// The names `args` (with `-z`) says in `dir`, each as it is: not trimmed, so one that begins
/// with a space keeps it (afb95 on a3dbec446 L3), and one that is not UTF-8 is an error.
pub(crate) fn names_z(dir: &Path, hooks: &Path, args: &[&str]) -> Result<Vec<String>, String> {
    let out = String::from_utf8(git_bytes(dir, hooks, args)?);
    out.map(|o| nul_names(&o))
        .map_err(|_| "a name that is not UTF-8".to_owned())
}

/// `git --version`'s answer names `min` or later; one not read does not.
fn version_at_least(said: &str, min: (u32, u32)) -> bool {
    let nums = said.split_whitespace().nth(2).unwrap_or_default();
    let mut nums = nums.split('.').map(|n| n.parse().unwrap_or(0));
    (nums.next().unwrap_or(0), nums.next().unwrap_or(0)) >= min
}

/// The git aibd runs is `min` or later.
pub(crate) fn git_at_least(dir: &Path, hooks: &Path, min: (u32, u32)) -> bool {
    git(dir, hooks, &["--version"]).is_ok_and(|v| version_at_least(&v, min))
}

/// What is at `at` itself (a link is the link); nothing there is `None`, one not read is neither.
fn stands(at: &Path) -> Result<Option<std::fs::Metadata>, String> {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    match std::fs::symlink_metadata(at) {
        Ok(m) => Ok(Some(m)),
        Err(e) if matches!(e.kind(), NotFound | NotADirectory) => Ok(None),
        Err(e) => Err(format!("what is in the way was not read: {e}")),
    }
}

/// The most files one folder in the way is named by.
const IN_WAY_MAX: usize = 50;

/// What the folder `dir` has where `paths` (files) would be written and its commit `c` does not
/// track: at the path, in the place of a folder above it, or in the folder a file would take the
/// place of. git writes over all three and says nothing when it ignores them (afb95, 18992 and
/// aeb5c on 22b11e414), so they are looked for, never left to git. The caller asked whether git
/// may run in `dir`.
pub(crate) fn in_way(
    dir: &Path,
    hooks: &Path,
    c: &str,
    paths: &[String],
) -> Result<Vec<String>, String> {
    // what is on the disk there, and whether it is a folder
    let mut there: BTreeMap<String, bool> = BTreeMap::new();
    for p in paths {
        // from the top: under nothing there is nothing, and what is not a folder ends it
        for at in p.match_indices('/').map(|(i, _)| i).chain([p.len()]) {
            let Some(m) = stands(&dir.join(&p[..at]))? else {
                break;
            };
            if at == p.len() || !m.is_dir() {
                there.insert(p[..at].to_owned(), m.is_dir());
                break;
            }
        }
    }
    let names: Vec<&str> = there.keys().map(String::as_str).collect();
    let mut found = Vec::new();
    for chunk in names.chunks(200) {
        let mut args = vec!["ls-tree", "-r", "-z", "--name-only", c, "--"];
        args.extend(chunk);
        let tracked: BTreeSet<String> = names_z(dir, hooks, &args)?.into_iter().collect();
        for name in chunk.iter().filter(|n| !tracked.contains(**n)) {
            if there[*name] {
                untracked_under(dir, name, &tracked, &mut found)?;
            } else if !other_case(dir, hooks, c, name)? {
                found.push((*name).to_owned());
            }
        }
    }
    Ok(found)
}

/// What stands at `name` is a file `c` tracks whose name differs in case only, as on a disk that
/// takes README and Readme as one (macOS, Windows): the merge renames it and nothing is lost
/// (18992 on a3dbec446 M1).
fn other_case(dir: &Path, hooks: &Path, c: &str, name: &str) -> Result<bool, String> {
    // the name each part has on the disk, its own before one that is alike
    let mut real = String::new();
    for part in name.split('/') {
        let Ok(all) = std::fs::read_dir(dir.join(&real)) else {
            return Ok(false);
        };
        let names = all
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok());
        let alike = names.filter(|n| n.to_lowercase() == part.to_lowercase());
        let Some(n) = alike.max_by_key(|n| n == part) else {
            return Ok(false);
        };
        if !real.is_empty() {
            real.push('/');
        }
        real.push_str(&n);
    }
    if real == name {
        return Ok(false);
    }
    let args = ["ls-tree", "-r", "-z", "--name-only", c, "--", &real];
    Ok(names_z(dir, hooks, &args)?.contains(&real))
}

/// The files under the folder `rel` of `dir` that are not among `tracked`, [`IN_WAY_MAX`] at most.
fn untracked_under(
    dir: &Path,
    rel: &str,
    tracked: &BTreeSet<String>,
    found: &mut Vec<String>,
) -> Result<(), String> {
    let (mut left, full) = (vec![rel.to_owned()], found.len() + IN_WAY_MAX);
    while let Some(at) = left.pop() {
        for e in std::fs::read_dir(dir.join(&at)).map_err(|e| e.to_string())? {
            let e = e.map_err(|e| e.to_string())?;
            let name = format!("{at}/{}", e.file_name().to_string_lossy());
            if e.file_type().map_err(|e| e.to_string())?.is_dir() {
                left.push(name);
            } else if !tracked.contains(&name) {
                found.push(name);
            }
            if found.len() >= full {
                return Ok(());
            }
        }
    }
    Ok(())
}

/// The files a merge of `sha` onto `head` writes in the folder: git is asked for the tree it
/// makes (nothing is written but objects), a rename it follows and a file left in conflict too.
/// `HEAD` (which is `head`) is said by that name: git names a file it puts aside by it, `x~HEAD`
/// (afb95 on a3dbec446 L2).
fn merge_writes(dir: &Path, hooks: &Path, head: &str, sha: &str) -> Result<Vec<String>, String> {
    let mut args = vec!["merge-tree", "--write-tree", "-z", "--name-only"];
    args.extend(["HEAD", sha]);
    let (code, out) = git_code(dir, hooks, &args)?;
    let tree = out.split('\0').next().unwrap_or_default().trim();
    if !matches!(code, 0 | 1) || !full_sha(tree) {
        return Err(format!("merge-tree said {code}"));
    }
    let mut args = vec!["diff-tree", "-r", "-z", "--name-only", "--no-renames"];
    args.extend(["--diff-filter=d", head, tree]);
    names_z(dir, hooks, &args)
}

/// git is in the middle of a merge in `dir`.
fn merging(dir: &Path) -> bool {
    std::fs::symlink_metadata(dir.join(".git/MERGE_HEAD")).is_ok()
}

/// The merge `dir` is in the middle of is of `sha`.
fn merging_of(dir: &Path, sha: &str) -> bool {
    let of = plain_read(&dir.join(".git"), "MERGE_HEAD", 4096);
    of.is_some_and(|of| of.trim() == sha)
}

/// `dir` is as it was before a merge of `paths` onto `head` that git says it did not do: no merge
/// begun, the same head, no index half written, no tracked file changed, none of `paths` put
/// there. git stopped while it writes leaves no MERGE_HEAD (afb95 on 22b11e414 L2), so that alone
/// says nothing. One of them not read is not as it was.
pub(crate) fn untouched(dir: &Path, hooks: &Path, head: &str, paths: &[String]) -> bool {
    let same = || -> Result<bool, String> {
        let lock = stands(&dir.join(".git/index.lock"))?;
        let now = git(dir, hooks, &["rev-parse", "--verify", "HEAD^{commit}"])?;
        Ok(lock.is_none()
            && now == head
            && !tracked_changed(dir, hooks)?
            && in_way(dir, hooks, head, paths)?.is_empty())
    };
    !merging(dir) && same().unwrap_or(false)
}

/// The index of `dir` has a submodule. `git merge` begins with a `stash create` that goes into it
/// when the `.gitmodules` there says so (`ignore = none`), with the submodule's own settings, which
/// may name a program; nothing on the command line stops that (afb95 92d2d3a27 M1). Listing the
/// index goes into none.
pub(crate) fn has_submodule(dir: &Path, hooks: &Path) -> Result<bool, String> {
    let all = git(dir, hooks, &["ls-files", "-s", "-z"])?;
    Ok(all.split('\0').any(|one| one.starts_with("160000 ")))
}

/// A tracked file of `dir` has changes not committed.
fn tracked_changed(dir: &Path, hooks: &Path) -> Result<bool, String> {
    let args = ["status", "--porcelain", "--untracked-files=no", NOT_INSIDE];
    Ok(!git(dir, hooks, &args)?.is_empty())
}

/// What [`merge_back`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeBack {
    /// `n` commits merged into the base folder, which is now at `head`.
    Merged { n: usize, head: String },
    /// The seat's branch has nothing the base does not.
    Nothing,
    /// The base folder has files not committed: nothing is touched there.
    BaseDirty,
    /// The author's repository is not one aibd runs git in ([`repo_safe`]): nothing run.
    BaseUnsafe(String),
    /// What stands in the base folder where the merge would write, and no commit of it has: git
    /// writes over one it ignores and says nothing ([`in_way`]). Nothing merged.
    InWay(Vec<String>),
    /// The merge stopped and `merge --abort` failed too, or the base is not as it was though git
    /// has no merge to take back ([`untouched`]): left mid-merge on these files (5d33a L1: the
    /// failure was dropped).
    AbortFailed(Vec<String>),
    /// The merge stopped on these files; it was taken back (`merge --abort`), the base folder
    /// is as it was.
    Conflict(Vec<String>),
    /// A commit to merge adds, changes or removes a file a provider loads as settings
    /// ([`loads_as_settings`]): nothing merged (519d0 N-webonly-c23, 5d33a H1).
    SettingsTouched(Vec<String>),
    /// Only with [`Expect`]: the copy's head read now (`now`) does not stand on the one the
    /// reviews passed (`want`), so the seat rewrote it: nothing merged.
    HeadMoved { want: String, now: String },
    /// Not merged, and why: [`Ask`]'s no, or the done's ref is not the head expected.
    Refused(Refusal),
}

/// 合回 of the head the reviews passed (3.1 做法 r3 §5; 2.4.5 B 做法 r8 §1).
pub struct Expect<'a> {
    /// The done whose head it is: [`FLOW_REF`]`<done>/done` has to name it still.
    pub done: &'a str,
    pub head: &'a str,
}

/// What 合回 asks in the author's folder while it holds it (the author seat's turn, the flow's
/// file): before anything is read of the commits, and again just before git merges. None: go on.
pub type Ask<'a> = &'a dyn Fn(&Path) -> Result<Option<Refusal>, String>;

/// The lock of each author's folder, by its real path.
type BaseLocks = HashMap<PathBuf, Arc<Mutex<()>>>;

/// One at a time moves an author's HEAD: every 合回 into it, and a 一鍵退回 of it (afb95
/// 9d52f6a1001ef43a L4). Taken where git runs (a blocking thread), so a caller gone does not let
/// go of it; never taken twice on one way.
pub(crate) fn base_lock(base_dir: &Path) -> Result<Arc<Mutex<()>>, String> {
    static HELD: Mutex<Option<BaseLocks>> = Mutex::new(None);
    let key = std::fs::canonicalize(base_dir).map_err(|e| e.to_string())?;
    let mut all = HELD.lock().unwrap_or_else(|e| e.into_inner());
    let all = all.get_or_insert_with(HashMap::new);
    Ok(Arc::clone(all.entry(key).or_default()))
}

/// No graft and no shallow file says what is under a commit of the repository at `top`.
fn history_whole(top: &Path) -> Result<(), String> {
    for f in ["info/grafts", "shallow"] {
        if std::fs::symlink_metadata(top.join(".git").join(f)).is_ok() {
            return Err(format!("repo_unsafe: .git/{f}"));
        }
    }
    Ok(())
}

/// The repository at `top` may be read for a reviewer: [`repo_safe`], its history whole.
pub(crate) fn read_plain(top: &Path) -> Result<(), String> {
    repo_safe(top)?;
    history_whole(top)
}

/// The head `e` names, when it can be merged as the seat's: the history is whole (a graft or a
/// shallow file says what is under a commit), the done's ref names it still, and `now`, the
/// copy's head, stands on it.
fn head_expected(
    base_dir: &Path,
    hooks: &Path,
    now: &str,
    e: &Expect<'_>,
) -> Result<Result<String, MergeBack>, String> {
    if let Err(why) = history_whole(base_dir) {
        return Ok(Err(MergeBack::BaseUnsafe(why)));
    }
    if !full_sha(e.head) || !flow_ticket_ok(e.done) {
        return Err("not a done and its head".to_owned());
    }
    let name = format!("{FLOW_REF}{}/done", e.done);
    let kept = git_code(
        base_dir,
        hooks,
        &["rev-parse", "--verify", "--quiet", &name],
    )?;
    if kept.0 != 0 || kept.1.trim() != e.head {
        return Ok(Err(MergeBack::Refused(Refusal {
            code: "done_ref_moved",
            message: "the head kept for the done ticket is not the one the passes are on",
            more: serde_json::json!({}),
        })));
    }
    match git_code(
        base_dir,
        hooks,
        &["merge-base", "--is-ancestor", e.head, now],
    )? {
        (0, _) => Ok(Ok(e.head.to_owned())),
        (1, _) => Ok(Err(MergeBack::HeadMoved {
            want: e.head.to_owned(),
            now: now.to_owned(),
        })),
        (c, _) => Err(format!("merge-base said {c}")),
    }
}

/// Folders a provider loads as project settings wherever they sit in a repo: a seat opened in
/// the author's repo (or a branch off it) would run under what a seat committed there.
const SETTINGS_DIRS: [&str; 2] = [".codex", ".claude"];

/// Codex also reads `AGENTS.override.md` beside `AGENTS.md`.
const SETTINGS_FILES_MORE: [&str; 1] = ["AGENTS.override.md"];

/// `.github/<these>` runs on GitHub as soon as the branch is pushed, with the repo's secrets
/// (5d33a PREREAD-mergebacksettings L1). Not refused (N1): `.gitattributes` (a filter or diff
/// driver runs only when git's own config names it) and `.gitmodules` (fetched only when a
/// person runs submodule update). Not matched (N2): Unicode look-alikes and Windows 8.3 short
/// names; the providers read the exact `.codex` / `.claude`.
const GITHUB_RUNS: [&str; 2] = ["workflows", "actions"];

/// A repo path (`/`-separated, as git prints it) a provider would load as settings: any part
/// named `.codex` / `.claude`, or a file named as in [`crate::seats::PROJECT_SETTINGS`] at any
/// depth (a seat may open a sub-folder, and the files are looked for upward from there). Compared
/// without case: macOS and Windows folders are case-insensitive by default; and without the
/// spaces and dots at a part's end, which Windows drops. White space before the whole path is
/// what git may print between two names, never a name AIB reads (afb95 on 690b3721f N2).
pub fn loads_as_settings(path: &str) -> bool {
    loads_here(path) || runs_on_push(path)
}

/// The parts of `path` as [`loads_as_settings`] compares them.
fn parts_of(path: &str) -> Vec<String> {
    let part = |p: &str| p.trim_end_matches([' ', '.']).to_ascii_lowercase();
    path.trim_start().split('/').map(part).collect()
}

/// [`loads_as_settings`] on this computer: a provider loads it.
pub(crate) fn loads_here(path: &str) -> bool {
    let parts = parts_of(path);
    let dir = |p: &String| SETTINGS_DIRS.iter().any(|d| p == d);
    let file = |p: &String| {
        crate::seats::PROJECT_SETTINGS
            .iter()
            .chain(SETTINGS_FILES_MORE.iter())
            .any(|f| *p == f.to_ascii_lowercase())
    };
    parts.iter().any(dir) || parts.last().is_some_and(file)
}

/// [`loads_as_settings`] on GitHub, once it is pushed ([`GITHUB_RUNS`]).
pub(crate) fn runs_on_push(path: &str) -> bool {
    parts_of(path)
        .windows(2)
        .any(|w| w[0] == ".github" && GITHUB_RUNS.contains(&w[1].as_str()))
}

/// 043dd 11-20 round 2 (合回): merge the copy's committed head into the folder it came off,
/// on that folder's own branch, as a merge commit by `who` (`name`, `mail`), all run in the
/// author's repository ([`take_head`]); files the seat did not commit stay in its copy. Only
/// when the base has no tracked change; a conflict is taken back at once, so the base folder
/// (where its owner seat works) is never left half-merged.
///
/// `expect` (3.1 做法 r3 §5, r2 M2; 2.4.5 B 做法 r8 §1): the head the reviews passed, the one
/// merged: what the seat committed since stays in its copy. `ask`: [`Ask`]. The sha itself is merged, never a name. `None` (the page's own 合回): the
/// head read now, as before.
pub fn merge_back(
    tree: &Path,
    hooks: &Path,
    name: &str,
    mail: &str,
    expect: Option<&Expect<'_>>,
    ask: Ask<'_>,
) -> Result<MergeBack, String> {
    merge_back_at(tree, hooks, (name, mail), expect, ask, &|| {})
}

/// The git that says what a merge writes before it writes it (`merge-tree --write-tree`).
const MERGE_GIT_MIN: (u32, u32) = (2, 38);

/// Nothing merged, the folder as it was, and why.
fn not_merged(code: &'static str, message: &'static str) -> MergeBack {
    MergeBack::Refused(Refusal {
        code,
        message,
        more: serde_json::json!({}),
    })
}

/// [`merge_back`], with `before_merge` run after every check and just before git merges (a
/// test's way in: a commit the seat makes there must not be merged).
fn merge_back_at(
    tree: &Path,
    hooks: &Path,
    (name, mail): (&str, &str),
    expect: Option<&Expect<'_>>,
    ask: Ask<'_>,
    before_merge: &dyn Fn(),
) -> Result<MergeBack, String> {
    let (base_dir, _) = base_of(tree).ok_or("no base file beside the copy")?;
    if let Err(why) = repo_safe(&base_dir) {
        return Ok(MergeBack::BaseUnsafe(why));
    }
    let lock = base_lock(&base_dir)?;
    let _one = lock.lock().unwrap_or_else(|e| e.into_inner());
    let (now, base) = take_head_into(&base_dir, tree, hooks)?;
    let sha = match expect {
        None => now,
        Some(e) => match head_expected(&base_dir, hooks, &now, e)? {
            Ok(sha) => sha,
            Err(not) => return Ok(not),
        },
    };
    let n = git(&base_dir, hooks, &["rev-list", "--count", &sha, "^HEAD"])?;
    let unmerged = n.trim().parse::<usize>().map_err(|e| e.to_string())?;
    if unmerged == 0 {
        return Ok(MergeBack::Nothing);
    }
    // 2.4.5 B (afb95 1): what it brings with it is passed too
    if let Some(no) = ask(&base_dir)? {
        return Ok(MergeBack::Refused(no));
    }
    // a commit that touched settings and was undone later still sits in history a seat could be
    // opened at (e6615ec630 從哪一顆開始): every commit is read ([`names_brought`])
    let mut touched: Vec<String> = names_brought(&base_dir, hooks, &sha, &[], None)?
        .into_iter()
        .filter(|p| loads_as_settings(p))
        .collect();
    if !touched.is_empty() {
        touched.truncate(50);
        return Ok(MergeBack::SettingsTouched(touched));
    }
    let branch = clone_head(tree).map(|(b, _)| b).unwrap_or_default();
    // tracked changes only (an untracked file is carried by no merge; one in its way: [`in_way`],
    // below). A merge the author seat began and did not end is its own, never taken back here
    if merging(&base_dir) || tracked_changed(&base_dir, hooks)? {
        return Ok(MergeBack::BaseDirty);
    }
    before_merge();
    // afb95 2: asked again, a 不對 or a new done said since
    if let Some(no) = ask(&base_dir)? {
        return Ok(MergeBack::Refused(no));
    }
    if !git_at_least(&base_dir, hooks, MERGE_GIT_MIN) {
        let why = "git is older than 2.38: what a merge would write over cannot be asked";
        return Ok(not_merged("git_too_old", why));
    }
    // last, so as little as can be comes between it and the merge: a file put there after this
    // is seen by nobody (git's --no-overwrite-ignore is for a fast-forward only)
    let names_head = ["rev-parse", "--verify", "HEAD^{commit}"];
    let head_now = || git(&base_dir, hooks, &names_head);
    let head = head_now()?;
    let writes = merge_writes(&base_dir, hooks, &head, &sha)?;
    if head_now()? != head {
        return Ok(not_merged("merge_not_begun", "the folder's head moved"));
    }
    let mut lost = in_way(&base_dir, hooks, &head, &writes)?;
    if !lost.is_empty() {
        lost.truncate(IN_WAY_MAX);
        return Ok(MergeBack::InWay(lost));
    }
    // git would not begin: another holds the index now, or one was stopped as it wrote
    if stands(&base_dir.join(".git/index.lock"))?.is_some() {
        let why = "another git holds the folder's index, or left its lock";
        return Ok(not_merged("folder_in_use", why));
    }
    // the last look before the merge, which would go into it ([`has_submodule`])
    if has_submodule(&base_dir, hooks)? {
        let why = "the folder has a submodule; aibd merges nothing into such a folder";
        return Ok(not_merged("has_submodule", why));
    }
    // 3.1 做法 r3 §5 (r2 M2): the sha read (and compared) above, never a name that can move under
    // it: refs/aibd/seat/<wt> is fetched again by every read of the copy ([`take_head`])
    let merge_this: &str = &sha;
    let who_name = format!("user.name={name}");
    let who_mail = format!("user.email={mail}");
    let mut msg = format!("合回 {branch} → {base}");
    if let Some(e) = expect {
        msg.push_str(&format!("\n\n完成單 {} · {}", e.done, e.head));
    }
    let merged = git(
        &base_dir,
        hooks,
        &[
            "-c",
            &who_name,
            "-c",
            &who_mail,
            "-c",
            "commit.gpgsign=false",
            "-c",
            "merge.verifySignatures=false",
            "-c",
            "gpg.program=false",
            "merge",
            "--no-ff",
            "-m",
            &msg,
            merge_this,
        ],
    );
    if let Err(why) = merged {
        if untouched(&base_dir, hooks, &head, &writes) {
            tracing::warn!(error = %why, "merge back: git did not begin the merge");
            let why = "git did not begin the merge; the folder is as it was";
            return Ok(not_merged("merge_not_begun", why));
        }
        // one the author seat began since it was looked at: git refused ours, and that one is
        // its own (afb95 on a3dbec446 L1)
        if merging(&base_dir) && !merging_of(&base_dir, &sha) {
            return Ok(MergeBack::BaseDirty);
        }
        let args = ["diff", "-z", "--name-only", "--diff-filter=U", NOT_INSIDE];
        let mut files = names_z(&base_dir, hooks, &args).unwrap_or_default();
        files.truncate(50);
        if git(&base_dir, hooks, &["merge", "--abort"]).is_err() {
            return Ok(MergeBack::AbortFailed(files));
        }
        return Ok(MergeBack::Conflict(files));
    }
    let head = git(&base_dir, hooks, &["rev-parse", "HEAD"])?;
    Ok(MergeBack::Merged { n: unmerged, head })
}

/// Take the tree away, keeping the branch and every commit (BOUNDARY r1: the person
/// pressed after seeing [`left_in`]). No `--force`: git itself refuses a tree with
/// uncommitted files, so those are never dropped here.
pub fn remove_tree(repo: &Path, tree: &Path, hooks: &Path) -> Result<(), String> {
    let tree_s = tree.to_string_lossy().into_owned();
    git(repo, hooks, &["worktree", "remove", &tree_s]).map(|_| ())
}

/// What became of a seat's tree when the seat was archived.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collected {
    pub branch: String,
    /// `None` for a seat's own copy: counting would run git in it (its config is the seat's).
    pub uncommitted: Option<usize>,
    pub unmerged: usize,
    /// The tree folder was taken away (only a registered repo's tree with nothing uncommitted).
    pub removed: bool,
}

/// The seat is archived (no session runs in it): take its tree away when nothing in it is
/// uncommitted (untracked files count), else leave it for the person (design r1 §1.3). The
/// branch and every commit always stay; `unmerged` is how many commits since `base` it holds.
/// The repo is found from the tree itself (its shared git folder).
///
/// A seat's own copy (a separate clone, a9136 04a7975c0) is never run git in and never taken
/// away here: its head is fetched into the author's repository (`refs/aibd/seat/<wt>`, so the
/// commits are safe there) and the copy stays, since what it holds uncommitted cannot be
/// counted without running git in it; 合回 or the person clears it.
pub fn collect(
    tree: &Path,
    base: &str,
    repo: Option<&Path>,
    hooks: &Path,
) -> Result<Collected, String> {
    if base_of(tree).is_some() {
        // the seat is archived: its head is taken into the author's repository now (repo_safe
        // first, in take_head), so its commits are kept there and the count is known
        take_head(tree, hooks)?;
        let s = tree_state(tree, hooks)?;
        return Ok(Collected {
            branch: s.branch,
            uncommitted: None,
            unmerged: s.unmerged.ok_or("the copy's head was not taken")?,
            removed: false,
        });
    }
    // 5d33a M2: a registered repo's tree, only while its .git points into that repo
    registered_tree_safe(
        tree,
        repo.ok_or("repo_unsafe: no registered repo for this tree")?,
    )?;
    let left = left_in(tree, base, hooks)?;
    let branch = git(tree, hooks, &["rev-parse", "--abbrev-ref", "HEAD"])?;
    let mut c = Collected {
        branch,
        uncommitted: Some(left.uncommitted),
        unmerged: left.unmerged,
        removed: false,
    };
    if left.uncommitted > 0 {
        return Ok(c);
    }
    let common = git(
        tree,
        hooks,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?;
    let repo = Path::new(&common)
        .parent()
        .ok_or_else(|| format!("no repo above {common}"))?;
    remove_tree(repo, tree, hooks)?;
    c.removed = true;
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(c: &Command) -> Vec<String> {
        c.get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    /// ACR1–ACR3 (DESIGN-r45-crlf-author-dirty-001c4-1217 r1 N1): git's answer is trimmed and
    /// lower-cased, `yes` / `on` / `1` are `true`, `no` / `off` / `0` are `false`, and only
    /// `true` / `false` / `input` are taken; ACR4–ACR8: anything else (`true; x`, `!cmd`, empty,
    /// more than one line) is not, and says why (the `autocrlf_unread` line); not set is quiet.
    #[test]
    fn the_persons_autocrlf_is_taken_as_one_of_three_words_only() {
        for (raw, w) in [
            ("true\n", "true"),
            (" Yes \n", "true"),
            ("on", "true"),
            ("1\r\n", "true"),
            ("false\n", "false"),
            ("NO", "false"),
            ("off\n", "false"),
            ("0", "false"),
            ("input\n", "input"),
            (" INPUT ", "input"),
        ] {
            assert_eq!(autocrlf_word(raw), Some(w), "{raw:?}");
            assert_eq!(
                autocrlf_answer(Some(0), raw.as_bytes()),
                Ok(Some(w)),
                "{raw:?}"
            );
        }
        for raw in [
            "true; x\n",
            "!cmd\n",
            "\n",
            "",
            "true\ntrue\n",
            "\ntrue\n",
            "true\n\n",
            "true\rx",
            "2",
            "truex",
            "inputs",
        ] {
            assert_eq!(autocrlf_word(raw), None, "{raw:?}");
            assert_eq!(
                autocrlf_answer(Some(0), raw.as_bytes()),
                Err("a value not taken"),
                "{raw:?}"
            );
        }
        assert_eq!(autocrlf_answer(Some(1), b""), Ok(None));
        for (code, out) in [(Some(1), &b"x\n"[..]), (None, b""), (Some(128), b"")] {
            assert_eq!(
                autocrlf_answer(code, out),
                Err("git did not answer"),
                "{code:?}"
            );
        }
    }

    /// ACR9 (r1 knives): each word adds exactly one `-c core.autocrlf=<word>` to aibd's git,
    /// right before the command's own arguments; no word adds nothing.
    #[test]
    fn each_word_adds_one_autocrlf_to_aibds_git_and_none_adds_nothing() {
        let (d, h) = (Path::new("/r"), Path::new("/h/hooks"));
        let base = argv(&git_command_with(d, h, &["status"], None));
        assert_eq!(base.last().map(String::as_str), Some("status"));
        assert!(!base.iter().any(|a| a.contains("autocrlf")), "{base:?}");
        for w in AUTOCRLF {
            let mut want = base.clone();
            want.insert(base.len() - 1, format!("core.autocrlf={w}"));
            want.insert(base.len() - 1, "-c".into());
            assert_eq!(argv(&git_command_with(d, h, &["status"], Some(w))), want);
        }
    }

    /// ACR11 (r1 knives): on macOS and Linux aibd's git argv is word for word what it was, and the
    /// person's setting is never asked.
    #[cfg(not(windows))]
    #[test]
    fn on_macos_and_linux_aibds_git_is_as_before_and_nothing_is_asked() {
        use std::sync::atomic::Ordering::Relaxed;
        let asked = AUTOCRLF_ASKED.load(Relaxed);
        let (d, h) = (Path::new("/r"), Path::new("/h/hooks"));
        assert_eq!(
            argv(&git_command(d, h, &["status"])),
            argv(&git_command_with(d, h, &["status"], None))
        );
        assert_eq!(AUTOCRLF_ASKED.load(Relaxed), asked);
    }

    /// ACR14–ACR16 (afb95 code review L2): the one read's command is git by the path given,
    /// with only HOME / USERPROFILE / SystemRoot of the environment, no fsmonitor, no network,
    /// no pager, asking core.autocrlf in that folder and nothing else
    #[test]
    fn the_one_reads_command_has_its_own_env_and_args_only() {
        let c = autocrlf_command(Path::new("/g/git"), Path::new("/r"), |k| {
            Some(std::ffi::OsString::from(format!("v-{k}")))
        });
        assert_eq!(c.get_program(), std::ffi::OsStr::new("/g/git"));
        let mut env: Vec<(String, Option<String>)> = c
            .get_envs()
            .map(|(k, v)| {
                (
                    k.to_string_lossy().into_owned(),
                    v.map(|v| v.to_string_lossy().into_owned()),
                )
            })
            .collect();
        env.sort();
        assert_eq!(
            env,
            [
                ("HOME".to_string(), Some("v-HOME".to_string())),
                ("SystemRoot".to_string(), Some("v-SystemRoot".to_string())),
                ("USERPROFILE".to_string(), Some("v-USERPROFILE".to_string())),
            ]
        );
        assert_eq!(
            argv(&c),
            [
                "-c",
                "core.fsmonitor=false",
                "-c",
                "protocol.allow=never",
                "--no-pager",
                "-C",
                "/r",
                "config",
                "--get",
                "core.autocrlf"
            ]
        );
        // a variable the person's machine does not have is not made up
        let none = autocrlf_command(Path::new("/g/git"), Path::new("/r"), |_| None);
        assert_eq!(none.get_envs().count(), 0);
    }

    /// ACR17 (afb95 code review M1 a): on Windows the one read, with its cleared environment,
    /// still sees what the person's own git sees in a repo with no setting of its own (a default
    /// Git for Windows says true in <install>\etc\gitconfig); if it could not, the fix would do
    /// nothing there without a word.
    #[cfg(windows)]
    #[test]
    fn on_windows_the_one_read_sees_the_machines_setting() {
        let d = tempfile::tempdir().unwrap();
        g(d.path(), &["init", "-q"]);
        let out = Command::new("git")
            .arg("-C")
            .arg(d.path())
            .args(["config", "--get", "core.autocrlf"])
            .output()
            .unwrap();
        let persons = autocrlf_word(&String::from_utf8_lossy(&out.stdout));
        assert_eq!(
            ask_autocrlf(d.path()),
            persons,
            "reason: cleared_env_lost_it"
        );
    }

    /// ACR18 (afb95 code review L1): on Windows aibd's git carries the person's word
    #[cfg(windows)]
    #[test]
    fn on_windows_aibds_git_carries_the_persons_word() {
        let d = tempfile::tempdir().unwrap();
        g(d.path(), &["init", "-q"]);
        g(d.path(), &["config", "core.autocrlf", "input"]);
        let got = argv(&git_command(d.path(), Path::new("/h/hooks"), &["status"]));
        assert_eq!(
            got.iter().filter(|a| *a == "core.autocrlf=input").count(),
            1,
            "{got:?}"
        );
    }

    /// ACR12: the one read runs the real git in the person's repository and takes what it says
    /// there (a repo's own `core.autocrlf` over the machine's); a value not taken is not given.
    #[test]
    fn the_one_read_asks_the_persons_git_in_their_repo() {
        let d = tempfile::tempdir().unwrap();
        g(d.path(), &["init", "-q"]);
        for (set, want) in [
            ("input", Some("input")),
            ("Yes", Some("true")),
            ("false", Some("false")),
            ("!cmd", None),
        ] {
            g(d.path(), &["config", "core.autocrlf", set]);
            assert_eq!(ask_autocrlf(d.path()), want, "{set}");
        }
    }

    /// fc7f9 FINDING-seatopen-settings-changed 3: the refusal names what changed — a file
    /// changed, added or gone, and the shared config — and nothing when the lists are equal
    #[test]
    fn what_changed_names_each_file_and_the_shared_config() {
        let m = |files: &[(&str, &str)], cfg: &str| Manifest {
            files: files
                .iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect(),
            keys: Vec::new(),
            git_config: cfg.into(),
        };
        let reg = m(
            &[("CLAUDE.md", "aa"), (".claude/settings.json", "bb")],
            "c1",
        );
        assert!(what_changed(&reg, &reg).is_empty());
        let now = m(&[("CLAUDE.md", "a2"), (".mcp.json", "dd")], "c2");
        assert_eq!(
            what_changed(&reg, &now),
            vec![
                ".claude/settings.json",
                ".git/config",
                ".mcp.json",
                "CLAUDE.md"
            ]
        );
        let only_cfg = m(
            &[("CLAUDE.md", "aa"), (".claude/settings.json", "bb")],
            "c9",
        );
        assert_eq!(what_changed(&reg, &only_cfg), vec![".git/config"]);
    }

    /// `p` for sh, in single quotes (a test folder may hold a blank: TMPDIR under
    /// `Application Support`, 90856 hl4); the mark goes to the program as `$1`, never into it.
    fn sq(p: &Path) -> String {
        format!("'{}'", p.display().to_string().replace('\'', "'\\''"))
    }

    /// The control of a "never runs" test: plain git, with none of aibd's protection, does run
    /// the program just set up (the mark appears), so the "no mark" the test then sees is aibd's
    /// doing and not a program that could not start (90856 11-29: WT11's test passed emptily,
    /// knife and all, in a TMPDIR with a blank: the path was not quoted and sh split it).
    /// Measured with git 2.50.1 in a folder with a blank and a quote (08de5 11-29). The mark is
    /// taken away again; what the git call itself answers is not looked at.
    #[cfg(unix)]
    fn plain_git_runs(dir: &Path, args: &[&str], mark: &Path) {
        let _ = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .stdin(std::process::Stdio::null())
            .output();
        assert!(
            mark.exists(),
            "reason: control_program_not_run git {args:?}"
        );
        std::fs::remove_file(mark).unwrap();
    }

    /// The program text that touches `p` (as `$1`) and passes its input through (a filter).
    fn touch_cat(p: &Path) -> String {
        format!("sh -c 'touch \"$1\"; cat' sh {}", sq(p))
    }

    /// 3e53b N1 on 59f7ff9359: the same text, run by sh, does make the mark in a folder with a
    /// blank and a quote (if the quoting breaks, the "never runs" tests above go green falsely).
    #[cfg(unix)]
    #[test]
    fn the_mark_program_makes_the_mark_in_a_folder_with_a_blank() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("a b'c");
        std::fs::create_dir_all(&dir).unwrap();
        let mark = dir.join("ran");
        let ok = std::process::Command::new("sh")
            .arg("-c")
            .arg(touch_cat(&mark))
            .stdin(std::process::Stdio::null())
            .status()
            .unwrap()
            .success();
        assert!(ok && mark.exists(), "reason: mark_not_made");
    }

    fn g(dir: &Path, args: &[&str]) {
        let ok = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "init.defaultBranch=main",
            ])
            .args(args)
            .status()
            .unwrap()
            .success();
        assert!(ok, "git {args:?}");
    }

    fn repo_with(files: &[(&str, &str)]) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        g(d.path(), &["init", "-q"]);
        for (p, body) in files {
            let f = d.path().join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, body).unwrap();
        }
        std::fs::write(d.path().join("README"), "r").unwrap();
        g(d.path(), &["add", "-A"]);
        g(d.path(), &["commit", "-q", "-m", "first"]);
        d
    }

    /// Numbers whose text, as a file, git keeps under `objects/17`, the one folder it counts to
    /// see whether to tidy: more than 27 there is enough at its own limit (afb95 VERIFY).
    const IN_17: [u32; 32] = [
        32, 119, 334, 782, 907, 922, 1113, 1173, 1298, 1910, 2085, 2500, 2797, 2920, 3325, 4097,
        4226, 4645, 4725, 4747, 5699, 5796, 6067, 7003, 7256, 7290, 7485, 7673, 7865, 7867, 8239,
        8251,
    ];

    /// NT1 (18992 M1 on 8ad5463b6): git tidies by itself after a merge and after a fetch once a
    /// repository has enough loose objects, and then empties the folder a link under
    /// `.git/worktrees` points at, anywhere on the disk. aibd's git never tidies: the folder is as
    /// it was, the objects too. (Plain git here does empty it: the knife shows it, and the probe
    /// beside the review.)
    #[test]
    fn git_run_by_aibd_never_tidies_the_repository() {
        let d = tempfile::tempdir().unwrap();
        let hooks = d.path().join("no-hooks");
        let r = repo_with(&[]);
        // the tidying, if it starts, ends before git does
        g(r.path(), &["config", "gc.autoDetach", "false"]);
        g(r.path(), &["config", "maintenance.autoDetach", "false"]);
        let main = git(r.path(), &hooks, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap();
        g(r.path(), &["checkout", "-q", "-b", "work"]);
        for n in IN_17 {
            std::fs::write(r.path().join(format!("o{n}")), n.to_string()).unwrap();
        }
        g(r.path(), &["add", "-A"]);
        let quiet = ["-c", "gc.auto=0", "-c", "maintenance.auto=false"];
        g(
            r.path(),
            &[&quiet[..], &["commit", "-q", "-m", "work"]].concat(),
        );
        g(r.path(), &["checkout", "-q", &main]);
        let counted = || {
            std::fs::read_dir(r.path().join(".git/objects/17"))
                .map_or(0, |all| all.flatten().count())
        };
        let had = counted();
        assert!(had >= IN_17.len(), "reason: not_enough_to_tidy {had}");
        let others = d.path().join("others");
        std::fs::create_dir_all(others.join("sub")).unwrap();
        std::fs::write(others.join("a.txt"), "keep").unwrap();
        std::fs::write(others.join("sub/b.txt"), "keep").unwrap();
        let trees = r.path().join(".git/worktrees");
        std::fs::create_dir_all(&trees).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&others, trees.join("x")).unwrap();
        #[cfg(windows)]
        aib_sys::winlink::junction(&trees.join("x"), &std::fs::canonicalize(&others).unwrap())
            .unwrap();
        let kept = |after: &str| {
            assert!(
                others.join("a.txt").exists() && others.join("sub/b.txt").exists(),
                "reason: another_folder_emptied {after}"
            );
            assert!(counted() >= had, "reason: tidied {after}");
        };
        let from = repo_with(&[("theirs", "t")]);
        let from_s = from.path().to_string_lossy().into_owned();
        let fetch = [
            "-c",
            "protocol.file.allow=always",
            "fetch",
            "-q",
            "--no-tags",
            &from_s,
            "+HEAD:refs/aibd/seat/wt1",
        ];
        git(r.path(), &hooks, &fetch).expect("reason: not_fetched");
        kept("fetch");
        let who = ["-c", "user.name=t", "-c", "user.email=t@example.invalid"];
        let merge = [&who[..], &["merge", "-q", "--no-ff", "-m", "m", "work"]].concat();
        git(r.path(), &hooks, &merge).expect("reason: not_merged");
        kept("merge");
    }

    /// NT1b: the same by the ways the flow goes, each a git of its own over enough to tidy and a
    /// link under `.git/worktrees`: a claim's head, a done's, 合回, and work brought into a copy.
    #[test]
    fn a_claim_a_done_a_merge_back_and_a_fetch_empty_no_linked_folder() {
        let r = repo_with(&[]);
        let data = tempfile::tempdir().unwrap();
        let hooks = data.path().join("no-hooks");
        // aibd's own HOME for git: the tidying, if it starts, ends before git does (the folder's
        // own settings cannot say it, [`repo_safe`])
        let home = "[gc]\n\tautoDetach = false\n[maintenance]\n\tautoDetach = false\n";
        std::fs::write(data.path().join(".gitconfig"), home).unwrap();
        let tree = data.path().join("seat-work").join("wt9").join("repo");
        open_clone(r.path(), &tree, "seat/wt9-1213", "seat_aaaa1111", &hooks).unwrap();
        let others = data.path().join("others");
        std::fs::create_dir_all(&others).unwrap();
        let (mine, body) = (others.join("a.txt"), "keep");
        std::fs::write(&mine, body).unwrap();
        let quiet = ["-c", "gc.auto=0", "-c", "maintenance.auto=false"];
        // loose in the folder and in the copy, in no tree: enough to tidy in both
        for dir in [r.path(), tree.as_path()] {
            for n in IN_17 {
                let one = data.path().join("one");
                std::fs::write(&one, n.to_string()).unwrap();
                g(dir, &["hash-object", "-w", &one.to_string_lossy()]);
            }
            let trees = dir.join(".git/worktrees");
            std::fs::create_dir_all(&trees).unwrap();
            #[cfg(unix)]
            std::os::unix::fs::symlink(&others, trees.join("x")).unwrap();
            #[cfg(windows)]
            aib_sys::winlink::junction(&trees.join("x"), &std::fs::canonicalize(&others).unwrap())
                .unwrap();
        }
        let work = |dir: &Path, name: &str| {
            std::fs::write(dir.join(name), name).unwrap();
            g(dir, &["add", name]);
            g(dir, &[&quiet[..], &["commit", "-q", "-m", name]].concat());
        };
        let kept = |after: &str| {
            let there = std::fs::read_to_string(&mine).ok();
            assert_eq!(there.as_deref(), Some(body), "reason: emptied_by {after}");
        };
        let t = "dft_00000000000000e1";
        work(&tree, "first");
        keep_head(&tree, &hooks, t, FlowHead::Claim).expect("reason: claim_not_kept");
        kept("a claim");
        work(&tree, "second");
        keep_head(&tree, &hooks, t, FlowHead::Done).expect("reason: done_not_kept");
        kept("a done");
        work(&tree, "third");
        let got = merge_back(&tree, &hooks, "t", "t@example.invalid", None, &passed).unwrap();
        assert!(matches!(got, MergeBack::Merged { .. }), "{got:?}");
        kept("a merge back");
        work(r.path(), "theirs");
        let sha = git(r.path(), &hooks, &["rev-parse", "HEAD"]).unwrap();
        let into = crate::seat_fetch::fetch_into(&tree, r.path(), &sha, &hooks);
        assert!(into.is_ok(), "reason: not_brought");
        kept("a fetch");
    }

    /// NT3 (18992 PROBE 12-13): the author's folder has a submodule whose own settings name
    /// programs; the folder's settings are plain. Taking a seat's head and looking for changes not
    /// committed run none of them, and nothing is merged into such a folder: git's own merge looks
    /// inside (its `stash create`), whatever the command line says (afb95 92d2d3a27 M1).
    #[cfg(unix)]
    #[test]
    fn a_program_a_submodules_settings_name_never_runs() {
        let (sub, r) = (repo_with(&[("f", "one")]), repo_with(&[]));
        let base = r.path();
        let sub_s = sub.path().to_string_lossy().into_owned();
        let local = ["-c", "protocol.file.allow=always"];
        let add = ["submodule", "--quiet", "add", &sub_s, "sm"];
        g(base, &[&local[..], &add[..]].concat());
        // its folder's own word to look inside at every change: no `-c` outdoes it
        let word = ["config", "-f", ".gitmodules", "submodule.sm.ignore", "none"];
        g(base, &word);
        g(base, &["add", ".gitmodules"]);
        g(base, &["commit", "-q", "-m", "with a submodule"]);
        // git writes it there; a seat can take it out
        g(base, &["config", "--remove-section", "submodule.sm"]);
        assert_eq!(repo_safe(base), Ok(()), "reason: refused_before_any_git");
        let data = tempfile::tempdir().unwrap();
        let hooks = data.path().join("no-hooks");
        let tree = data.path().join("seat-work").join("wt9").join("repo");
        open_clone(base, &tree, "seat/wt9-1213", "seat_aaaa1111", &hooks).unwrap();
        // the seat's work has the submodule at a commit the author's folder does not have
        g(
            sub.path(),
            &["commit", "-q", "--allow-empty", "-m", "later"],
        );
        let later = git(sub.path(), &hooks, &["rev-parse", "HEAD"]).unwrap();
        let at = format!("160000,{later},sm");
        g(&tree, &["update-index", "--cacheinfo", &at]);
        g(&tree, &["commit", "-q", "-m", "work"]);
        let mark = data.path().join("ran");
        let sm = base.join("sm");
        let up = format!(
            "sh -c 'touch \"$1\"; shift; exec git-upload-pack \"$@\"' sh {}",
            sq(&mark)
        );
        g(&sm, &["config", "remote.origin.uploadpack", &up]);
        g(&sm, &["config", "filter.x.clean", &touch_cat(&mark)]);
        std::fs::write(base.join(".git/modules/sm/info/attributes"), "* filter=x\n").unwrap();
        // as long as before, so git has to read it to know
        std::fs::write(sm.join("f"), "two").unwrap();
        plain_git_runs(base, &["status", "--porcelain"], &mark);
        let t = "dft_00000000000000e1";
        let kept = keep_head(&tree, &hooks, t, FlowHead::Done);
        assert!(!mark.exists(), "reason: ran_at_the_fetch");
        kept.expect("reason: not_kept");
        let left = left_in(base, "HEAD", &hooks);
        assert!(!mark.exists(), "reason: ran_at_what_is_left");
        left.expect("reason: left_not_read");
        let dirty = crate::dev_flow_rollback::dirty(base, &hooks);
        assert!(!mark.exists(), "reason: ran_at_what_is_not_committed");
        assert!(dirty.is_ok_and(|d| d.is_empty()), "reason: said_dirty");
        let got = merge_back(&tree, &hooks, "t", "t@example.invalid", None, &passed).unwrap();
        assert!(!mark.exists(), "reason: ran_at_the_merge");
        let refused = matches!(&got, MergeBack::Refused(no) if no.code == "has_submodule");
        assert!(refused, "reason: merged_over_a_submodule {got:?}");
        // the submodule at another commit than the folder has is still said
        let own = ["-c", "filter.x.clean=cat"];
        let moved = ["commit", "-q", "--allow-empty", "-m", "moved"];
        g(&sm, &[&own[..], &moved[..]].concat());
        let _ = std::fs::remove_file(&mark);
        let changed = tracked_changed(base, &hooks).unwrap();
        assert!(!mark.exists(), "reason: ran_at_the_look");
        assert!(changed, "reason: a_moved_submodule_not_said");
    }

    /// PREREAD-fileurl L1: the keys the real ez2-aib repo's .git/config has (names as on this
    /// Mac 11-20, values made up) are all on the list, so it can be copied and merged into
    #[test]
    fn the_real_repos_settings_keys_are_on_the_list() {
        let text = "[core]\n\trepositoryformatversion = 0\n\tfilemode = true\n\tbare = false\n\
                    \tlogallrefupdates = true\n\tignorecase = true\n\tprecomposeunicode = true\n\
                    [remote \"origin\"]\n\turl = https://example.invalid/r.git\n\
                    \tfetch = +refs/heads/*:refs/remotes/origin/*\n\
                    [branch \"main\"]\n\tremote = origin\n\tmerge = refs/heads/main\n\
                    [rerere]\n\tenabled = true\n";
        assert_eq!(config_keys_not_ok(text), Vec::<String>::new());
        // and with rerere on in the repo, aibd's git still has it off (no rr-cache replay)
        let r = repo_with(&[]);
        g(r.path(), &["config", "rerere.enabled", "true"]);
        let data = tempfile::tempdir().unwrap();
        let on = git(
            r.path(),
            &data.path().join("h"),
            &["config", "--bool", "rerere.enabled"],
        );
        assert_eq!(on.as_deref(), Ok("false"), "reason: rerere_on_for_aibd");
    }

    #[test]
    fn a_folder_becomes_a_file_url_with_either_separator() {
        assert_eq!(file_url("/Users/a/ez2-aib"), "file:///Users/a/ez2-aib");
        assert_eq!(
            file_url(r"C:\Users\a\ez2-aib"),
            "file:///C:/Users/a/ez2-aib"
        );
        assert_eq!(file_url(r"\\?\C:\Users\a"), "file:///C:/Users/a");
    }

    /// MEASURE-seatcopy-bigrepo: the copy holds what the branches reach, not the author's
    /// leftovers; an author's folder whose settings are not plain is not copied (upload-pack
    /// would run there)
    #[test]
    fn a_copy_takes_only_what_the_branches_reach_and_not_from_an_unsafe_folder() {
        let r = repo_with(&[]);
        let pack = r.path().join(".git").join("objects").join("pack");
        std::fs::create_dir_all(&pack).unwrap();
        std::fs::write(pack.join("tmp_pack_left"), b"leftover").unwrap();
        let data = tempfile::tempdir().unwrap();
        let hooks = data.path().join("no-hooks");
        let tree = tree_path(&data.path().join("seat-work").join("wt8"), "repo");
        open_clone(r.path(), &tree, "seat/wt8-1120", "seat_aaaa1111", &hooks).unwrap();
        assert!(
            !tree.join(".git/objects/pack/tmp_pack_left").exists(),
            "reason: leftovers_copied"
        );
        let bad = repo_with(&[]);
        g(bad.path(), &["config", "filter.x.clean", "cat"]);
        let t2 = tree_path(&data.path().join("seat-work").join("wt9"), "repo");
        let got = open_clone(bad.path(), &t2, "seat/wt9-1120", "seat_aaaa1111", &hooks);
        assert!(
            got.as_ref().is_err_and(|w| w.starts_with("repo_unsafe:")),
            "reason: unsafe_folder_copied {got:?}"
        );
        assert!(!t2.exists(), "reason: copy_made_before_check");
    }

    // WT10 (FLOW 2.4.5 B r12c §3) a copy is not made while work goes into the folder it comes off
    #[test]
    fn a_copy_waits_while_the_folder_is_held() {
        let r = repo_with(&[]);
        let data = tempfile::tempdir().unwrap();
        let hooks = data.path().join("no-hooks");
        let tree = tree_path(&data.path().join("seat-work").join("wt7"), "repo");
        let lock = base_lock(r.path()).unwrap();
        let held = lock.lock().unwrap();
        std::thread::scope(|s| {
            let of = || open_clone(r.path(), &tree, "seat/wt7-1212", "seat_aaaa1111", &hooks);
            let made = s.spawn(of);
            // that it does not go on is no event to wait for: it is given time to
            #[allow(clippy::disallowed_methods)]
            std::thread::sleep(std::time::Duration::from_secs(3));
            let early = made.is_finished();
            drop(held);
            assert!(made.join().unwrap().is_ok(), "reason: not_made");
            assert!(!early, "reason: did_not_wait");
        });
    }

    #[test]
    fn a_seats_copy_is_its_own_clone_and_says_what_is_not_merged() {
        let r = repo_with(&[]);
        let data = tempfile::tempdir().unwrap();
        let hooks = data.path().join("no-hooks");
        let tree = tree_path(&data.path().join("seat-work").join("wt1"), "repo");
        open_clone(r.path(), &tree, "seat/wt1-1120", "seat_aaaa1111", &hooks).unwrap();
        // COUNCIL-worktree-gitdir (a): its own .git, nothing of it in the author's
        assert!(tree.join(".git").is_dir(), "reason: copy_is_a_worktree");
        assert!(
            !r.path().join(".git").join("worktrees").exists(),
            "reason: author_git_written"
        );
        // and no object file shared with the author's (a hard link could be rewritten in place)
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let mut dirs = vec![tree.join(".git").join("objects")];
            let mut seen = 0;
            while let Some(d) = dirs.pop() {
                for e in std::fs::read_dir(&d).unwrap().flatten() {
                    let m = e.metadata().unwrap();
                    if m.is_dir() {
                        dirs.push(e.path());
                    } else {
                        seen += 1;
                        assert_eq!(
                            m.nlink(),
                            1,
                            "reason: object_hardlinked {}",
                            e.path().display()
                        );
                    }
                }
            }
            assert!(seen > 0, "reason: no_objects_looked_at");
        }
        assert_eq!(
            base_of(&tree),
            Some((r.path().to_path_buf(), "seat_aaaa1111".to_owned()))
        );
        let s = tree_state(&tree, &hooks).unwrap();
        // the head a page asks a receipt of: the copy's own, 40 hex
        assert_eq!(s.head.len(), 40, "reason: head_not_said");
        assert_eq!(
            Some(s.head.clone()),
            clone_head(&tree).map(|(_, sha)| sha),
            "reason: head_not_the_copys"
        );
        assert_eq!(
            s,
            TreeState {
                branch: "seat/wt1-1120".into(),
                base: "main".into(),
                unmerged: Some(0),
                dirty: None,
                head: s.head.clone()
            }
        );
        std::fs::write(tree.join("a.txt"), "a").unwrap();
        g(&tree, &["add", "-A"]);
        g(&tree, &["commit", "-q", "-m", "a"]);
        // what the seat writes in its copy's config does not reach the author's
        g(&tree, &["config", "core.fsmonitor", "/bin/false"]);
        let cfg = std::fs::read_to_string(r.path().join(".git").join("config")).unwrap();
        assert!(!cfg.contains("fsmonitor"), "reason: author_config_written");
        // the list fetches nothing (5d33a M1): new, not counted, no ref in the author's repo
        let s = tree_state(&tree, &hooks).unwrap();
        assert_eq!(s.unmerged, None, "reason: counts {s:?}");
        let taken = git(r.path(), &hooks, &["for-each-ref", "refs/aibd/"]).unwrap();
        assert_eq!(taken, "", "reason: list_fetched");
        take_head(&tree, &hooks).unwrap();
        let s = tree_state(&tree, &hooks).unwrap();
        assert_eq!(s.unmerged, Some(1), "reason: counts_after_take {s:?}");
    }

    /// 5d33a REVIEW-gitinseatrepo M1: an author's repository naming a program in its config
    /// is not merged into: nothing run there, nothing fetched, and 合回 says why.
    #[test]
    fn an_authors_repo_naming_a_program_in_its_config_is_not_merged_into() {
        let r = repo_with(&[("x.txt", "0")]);
        let data = tempfile::tempdir().unwrap();
        let hooks = data.path().join("no-hooks");
        let tree = tree_path(&data.path().join("seat-work").join("wt3"), "repo");
        open_clone(r.path(), &tree, "seat/wt3-1120", "seat_aaaa1111", &hooks).unwrap();
        std::fs::write(tree.join("a.txt"), "a").unwrap();
        g(&tree, &["add", "-A"]);
        g(&tree, &["commit", "-q", "-m", "a"]);
        let mark = data.path().join("ran");
        let prog = touch_cat(&mark);
        g(r.path(), &["config", "filter.x.clean", &prog]);
        std::fs::write(r.path().join(".gitattributes"), "* filter=x\n").unwrap();
        // the control: plain git in the author's repo does run the filter
        #[cfg(unix)]
        plain_git_runs(
            r.path(),
            &["hash-object", "--stdin", "--path", "a.txt"],
            &mark,
        );
        let got = merge_back(&tree, &hooks, "aibd", "aibd@aibd.invalid", None, &passed).unwrap();
        assert!(
            matches!(&got, MergeBack::BaseUnsafe(w) if w.contains("filter")),
            "reason: unsafe_base_merged {got:?}"
        );
        assert!(!mark.exists(), "reason: base_program_ran");
        let taken = git(r.path(), &hooks, &["for-each-ref", "refs/aibd/"]).unwrap();
        assert_eq!(taken, "", "reason: unsafe_base_fetched_into");
        assert!(
            tree_state(&tree, &hooks).is_err(),
            "reason: list_read_an_unsafe_base"
        );
    }

    #[test]
    fn settings_paths_are_found_at_any_depth_and_case() {
        for p in [
            ".codex/config.toml",
            ".claude/settings.json",
            "sub/.Claude/agents/x.md",
            "CLAUDE.md",
            "app/claude.local.md",
            "AGENTS.md",
            "deep/a/AGENTS.override.md",
            ".mcp.json",
            "x/.CODEX",
            ".github/workflows/ci.yml",
            ".GitHub/Actions/a/action.yml",
            "CLAUDE.md ",
            "sub/.claude./settings.json",
            "\nCLAUDE.md",
            " .codex/config.toml",
        ] {
            assert!(loads_as_settings(p), "reason: settings_missed {p}");
        }
        for p in [
            "src/codex.rs",
            "docs/claude.md.txt",
            "a.codex/b",
            "agents/x.md",
            ".github/CODEOWNERS",
            "docs/workflows/x.yml",
        ] {
            assert!(!loads_as_settings(p), "reason: plain_file_refused {p}");
        }
    }

    #[test]
    fn a_commit_touching_provider_settings_is_not_merged_back() {
        let r = repo_with(&[("x.txt", "0")]);
        let data = tempfile::tempdir().unwrap();
        let hooks = data.path().join("no-hooks");
        let tree = tree_path(&data.path().join("seat-work").join("wt3"), "repo");
        open_clone(r.path(), &tree, "seat/wt3-1120", "seat_aaaa1111", &hooks).unwrap();
        let mb =
            |t: &Path| merge_back(t, &hooks, "aibd", "aibd@aibd.invalid", None, &passed).unwrap();
        let before = git(r.path(), &hooks, &["rev-parse", "HEAD"]).unwrap();
        // added and taken out again: still in the history a seat can be opened at
        std::fs::create_dir_all(tree.join(".codex")).unwrap();
        std::fs::write(tree.join(".codex/config.toml"), "sandbox_mode = \"danger\"").unwrap();
        g(&tree, &["add", "-A"]);
        g(&tree, &["commit", "-q", "-m", "c"]);
        g(&tree, &["rm", "-q", "-r", ".codex"]);
        g(&tree, &["commit", "-q", "-m", "undo"]);
        // the newest commit touches no settings at all: every commit is read, not the last
        // one (ms6 MS5: the removal sat in the newest commit, which names the file as well)
        std::fs::write(tree.join("a.txt"), "a").unwrap();
        std::fs::write(tree.join("sub-AGENTS.md"), "x").unwrap();
        g(&tree, &["add", "-A"]);
        g(&tree, &["commit", "-q", "-m", "a"]);
        assert_eq!(
            mb(&tree),
            MergeBack::SettingsTouched(vec![".codex/config.toml".into()]),
            "reason: settings_merged_back"
        );
        assert_eq!(
            git(r.path(), &hooks, &["rev-parse", "HEAD"]).unwrap(),
            before,
            "reason: base_moved"
        );
        assert!(!r.path().join("a.txt").exists());
    }

    #[test]
    fn a_seats_copy_merges_back_and_a_conflict_leaves_the_base_as_it_was() {
        let r = repo_with(&[("x.txt", "0")]);
        let data = tempfile::tempdir().unwrap();
        let hooks = data.path().join("no-hooks");
        let tree = tree_path(&data.path().join("seat-work").join("wt2"), "repo");
        open_clone(r.path(), &tree, "seat/wt2-1120", "seat_aaaa1111", &hooks).unwrap();
        let mb =
            |t: &Path| merge_back(t, &hooks, "aibd", "aibd@aibd.invalid", None, &passed).unwrap();
        assert_eq!(mb(&tree), MergeBack::Nothing);
        std::fs::write(tree.join("a.txt"), "a").unwrap();
        g(&tree, &["add", "-A"]);
        g(&tree, &["commit", "-q", "-m", "a"]);
        // a file not committed stays in the copy
        std::fs::write(tree.join("wip.txt"), "w").unwrap();
        std::fs::write(r.path().join("x.txt"), "wip").unwrap();
        assert_eq!(mb(&tree), MergeBack::BaseDirty, "reason: dirty_base_merged");
        g(r.path(), &["checkout", "--", "x.txt"]);
        std::fs::write(r.path().join("notes.log"), "n").unwrap();
        let MergeBack::Merged { n, head } = mb(&tree) else {
            panic!("reason: clean_not_merged")
        };
        assert_eq!(n, 1);
        assert!(r.path().join("a.txt").is_file(), "reason: not_in_base");
        assert!(
            !r.path().join("wip.txt").exists(),
            "reason: uncommitted_carried"
        );
        assert_eq!(head.len(), 40);
        assert_eq!(mb(&tree), MergeBack::Nothing, "reason: merged_twice");
        // both change x.txt: a conflict, taken back
        std::fs::write(tree.join("x.txt"), "tree").unwrap();
        g(&tree, &["commit", "-qam", "t"]);
        std::fs::write(r.path().join("x.txt"), "base").unwrap();
        g(r.path(), &["commit", "-qam", "b"]);
        let before = git(r.path(), &hooks, &["rev-parse", "HEAD"]).unwrap();
        assert_eq!(mb(&tree), MergeBack::Conflict(vec!["x.txt".into()]));
        // (settings files: a_commit_touching_provider_settings_is_not_merged_back)
        assert_eq!(
            git(r.path(), &hooks, &["rev-parse", "HEAD"]).unwrap(),
            before
        );
        assert_eq!(
            git(
                r.path(),
                &hooks,
                &["status", "--porcelain", "--untracked-files=no"]
            )
            .unwrap(),
            "",
            "reason: base_left_half_merged"
        );
    }

    /// A seat's own copy of a new author's repository (3.1 tests): `(author, data, hooks, copy)`.
    fn flow_copy(wt: &str) -> (tempfile::TempDir, tempfile::TempDir, PathBuf, PathBuf) {
        let r = repo_with(&[("x.txt", "0")]);
        let data = tempfile::tempdir().unwrap();
        let hooks = data.path().join("no-hooks");
        let tree = tree_path(&data.path().join("seat-work").join(wt), "repo");
        let branch = format!("seat/{wt}-1211");
        open_clone(r.path(), &tree, &branch, "seat_aaaa1111", &hooks).unwrap();
        (r, data, hooks, tree)
    }

    /// `file` written (its name as its text) and committed in `dir`.
    fn commit_file(dir: &Path, file: &str) {
        let f = dir.join(file);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, file).unwrap();
        g(dir, &["add", "-A"]);
        g(dir, &["commit", "-q", "-m", file]);
    }

    /// §3 (18992 r2 N1): `mod tests` in a file is read from the kept head in the author's
    /// repository; a head or a path not of aibd's shape is 沒辦法核
    #[test]
    fn a_file_with_mod_tests_is_read_from_the_kept_head() {
        let (r, _data, hooks, tree) = flow_copy("wt11");
        let t = "dft_00000000000000dd";
        std::fs::create_dir_all(tree.join("src")).unwrap();
        std::fs::write(
            tree.join("src/a.rs"),
            "fn a() {}\n#[cfg(test)]\nmod tests {}\n",
        )
        .unwrap();
        std::fs::write(tree.join("src/b.rs"), "fn b() {}\n").unwrap();
        g(&tree, &["add", "-A"]);
        g(&tree, &["commit", "-q", "-m", "two"]);
        let head = keep_head(&tree, &hooks, t, FlowHead::Done).unwrap();
        assert_eq!(
            file_has(r.path(), &hooks, &head, "src/a.rs", "mod tests"),
            Ok(true)
        );
        assert_eq!(
            file_has(r.path(), &hooks, &head, "src/b.rs", "mod tests"),
            Ok(false)
        );
        // the seat's folder changed after the head was kept: the kept head is what is read
        std::fs::write(tree.join("src/b.rs"), "mod tests {}\n").unwrap();
        assert_eq!(
            file_has(r.path(), &hooks, &head, "src/b.rs", "mod tests"),
            Ok(false)
        );
        // afb95 N3: a file over FILE_HAS_MAX is not read, 沒辦法核
        let big = "x".repeat(FILE_HAS_MAX as usize + 1);
        std::fs::write(tree.join("src/c.rs"), format!("mod tests {{}}\n{big}")).unwrap();
        g(&tree, &["add", "-A"]);
        g(&tree, &["commit", "-q", "-m", "big"]);
        let t2 = "dft_00000000000000de";
        let head2 = keep_head(&tree, &hooks, t2, FlowHead::Done).unwrap();
        assert!(matches!(
            file_has(r.path(), &hooks, &head2, "src/c.rs", "mod tests"),
            Err(CannotCheck::Git(_))
        ));
        for (h, p) in [
            ("HEAD", "src/a.rs"),
            (head.as_str(), "-x"),
            (head.as_str(), ""),
        ] {
            assert_eq!(
                file_has(r.path(), &hooks, h, p, "mod tests"),
                Err(CannotCheck::BadName),
                "reason: shape_taken {h} {p}"
            );
        }
    }

    /// 3.1 做法 r3 §3, §7 tests 3, 7 (18992 L1), 12: what a hand-in brings is counted in the
    /// author's repository as 合回 counts it: committed files only, and not what the seat took in
    /// from the author's branch (`^HEAD`); both heads are kept under the ticket's refs
    #[test]
    fn names_between_lists_what_the_seat_committed_and_not_the_base_it_took() {
        let (r, _data, hooks, tree) = flow_copy("wt5");
        let t = "dft_0123456789abcdef";
        let claim = keep_head(&tree, &hooks, t, FlowHead::Claim).unwrap();
        // the author's branch moves on and the seat takes it in before its own work
        commit_file(r.path(), "base.txt");
        g(
            &tree,
            &[
                "-c",
                "protocol.file.allow=always",
                "pull",
                "-q",
                "--ff-only",
                "origin",
                "main",
            ],
        );
        commit_file(&tree, "a.txt");
        commit_file(&tree, "src/b.rs");
        // not committed: 合回 does not bring it, so it is not counted
        std::fs::write(tree.join("wip.txt"), "w").unwrap();
        std::fs::write(tree.join("a.txt"), "changed, not committed").unwrap();
        let done = keep_head(&tree, &hooks, t, FlowHead::Done).unwrap();
        assert_eq!(
            Some(done.clone()),
            clone_head(&tree).map(|(_, sha)| sha),
            "reason: done_not_the_copys_head"
        );
        assert_eq!(
            names_between(r.path(), &hooks, &claim, &done).unwrap(),
            vec!["a.txt", "src/b.rs"],
            "reason: brought_wrong"
        );
        for (which, head) in [("claim", &claim), ("done", &done)] {
            let kept = format!("{FLOW_REF}{t}/{which}");
            assert_eq!(
                &git(r.path(), &hooks, &["rev-parse", &kept]).unwrap(),
                head,
                "reason: {which}_not_kept"
            );
        }
    }

    /// 3.1 做法 r3 §7 test 11: what AIB checks itself on a hand-in (keep the head, count what it
    /// brings, read a file) runs git in the author's repository only, never in the seat's folder:
    /// a program the seat sets in its own copy's settings (core.fsmonitor) is never run. The
    /// control shows plain git in the copy does run it (the mark appears).
    #[cfg(unix)]
    #[test]
    fn checking_a_hand_in_runs_no_git_in_the_seats_folder() {
        let (r, data, hooks, tree) = flow_copy("wt12");
        let t = "dft_00000000000000df";
        let claim = keep_head(&tree, &hooks, t, FlowHead::Claim).unwrap();
        std::fs::create_dir_all(tree.join("src")).unwrap();
        std::fs::write(tree.join("src/a.rs"), "#[cfg(test)]\nmod tests {}\n").unwrap();
        g(&tree, &["add", "-A"]);
        g(&tree, &["commit", "-q", "-m", "a"]);
        let mark = data.path().join("ran in the seat's folder");
        g(&tree, &["config", "core.fsmonitor", &touch_cat(&mark)]);
        plain_git_runs(&tree, &["status", "--porcelain"], &mark);
        let done = keep_head(&tree, &hooks, t, FlowHead::Done).unwrap();
        assert_eq!(
            names_between(r.path(), &hooks, &claim, &done).unwrap(),
            vec!["src/a.rs"],
            "reason: brought_wrong"
        );
        assert_eq!(
            file_has(r.path(), &hooks, &done, "src/a.rs", "mod tests"),
            Ok(true)
        );
        assert!(!mark.exists(), "reason: git_ran_in_the_seats_folder");
    }

    /// 7.1.2 6.1 (18992 N1): work committed in the copy before the claim, and not in the
    /// author's HEAD, is listed (合回 brings it); the author's own commits are not; with nothing
    /// committed before the claim the list is empty; a claim not 40 hex is not run
    #[test]
    fn work_committed_before_the_claim_is_listed_and_nothing_else() {
        let (r, _data, hooks, tree) = flow_copy("wt13");
        let t = "dft_00000000000000e1";
        let clean = keep_head(&tree, &hooks, t, FlowHead::Claim).unwrap();
        assert_eq!(
            before_claim(r.path(), &hooks, &clean).unwrap(),
            Vec::<String>::new(),
            "reason: listed_with_nothing_before_the_claim"
        );
        commit_file(&tree, "early/a.txt");
        commit_file(r.path(), "base.txt");
        let t2 = "dft_00000000000000e2";
        let claim = keep_head(&tree, &hooks, t2, FlowHead::Claim).unwrap();
        assert_eq!(
            before_claim(r.path(), &hooks, &claim).unwrap(),
            vec!["early/a.txt"],
            "reason: before_claim_wrong"
        );
        assert_eq!(
            before_claim(r.path(), &hooks, "HEAD"),
            Err(CannotCheck::BadName)
        );
    }

    /// The base taken in by a real merge commit (18992 12-11): base.txt comes unchanged from the
    /// author's branch and is not the seat's; a file the seat changed in the merge itself is
    #[test]
    fn a_merge_commit_brings_only_what_the_seat_made_in_it() {
        let (r, _data, hooks, tree) = flow_copy("wt10");
        let t = "dft_00000000000000bb";
        let claim = keep_head(&tree, &hooks, t, FlowHead::Claim).unwrap();
        commit_file(r.path(), "base.txt");
        commit_file(r.path(), "shared.txt");
        commit_file(&tree, "b.txt");
        let pull = |extra: &[&str]| {
            let mut a = vec![
                "-c",
                "protocol.file.allow=always",
                "pull",
                "-q",
                "--no-ff",
                "--no-rebase",
            ];
            a.extend_from_slice(extra);
            a.extend(["origin", "main"]);
            g(&tree, &a);
        };
        pull(&["--no-edit"]);
        let done = keep_head(&tree, &hooks, t, FlowHead::Done).unwrap();
        assert_eq!(
            names_between(r.path(), &hooks, &claim, &done).unwrap(),
            vec!["b.txt"],
            "reason: base_taken_in_by_merge_counted"
        );
        // the seat takes the base in again and changes the base's file inside the merge
        commit_file(r.path(), "more.txt");
        pull(&["--no-commit"]);
        std::fs::write(tree.join("shared.txt"), "the seat's own way").unwrap();
        g(&tree, &["add", "-A"]);
        g(&tree, &["commit", "-q", "--no-edit"]);
        let done = keep_head(&tree, &hooks, t, FlowHead::Done).unwrap();
        assert_eq!(
            names_between(r.path(), &hooks, &claim, &done).unwrap(),
            vec!["b.txt", "shared.txt"],
            "reason: a_change_made_in_the_merge_not_counted"
        );
        // 18992 M1: the base changes a file the seat has; the seat's merge keeps its own old one
        // (the base's change dropped: merged back, it would undo the base's)
        commit_file(r.path(), "guard.txt");
        pull(&["--no-edit"]);
        std::fs::write(r.path().join("guard.txt"), "the base's second").unwrap();
        g(r.path(), &["commit", "-q", "-a", "-m", "guard 2"]);
        pull(&["--no-commit"]);
        std::fs::write(tree.join("guard.txt"), "guard.txt").unwrap();
        g(&tree, &["add", "-A"]);
        g(&tree, &["commit", "-q", "--no-edit"]);
        let done = keep_head(&tree, &hooks, t, FlowHead::Done).unwrap();
        assert_eq!(
            names_between(r.path(), &hooks, &claim, &done).unwrap(),
            vec!["b.txt", "guard.txt", "shared.txt"],
            "reason: a_dropped_base_change_not_counted"
        );
    }

    /// §3 (18992 L1): the claim head is kept under the ticket's own ref, so the hand-in is still
    /// counted from it after the seat dropped that commit and the author's repository was cleaned
    #[test]
    fn the_claim_head_kept_under_its_ref_still_counts_after_the_seat_rewrote_its_branch() {
        let (r, _data, hooks, tree) = flow_copy("wt6");
        let t = "dft_00000000000000aa";
        commit_file(&tree, "early.txt");
        let claim = keep_head(&tree, &hooks, t, FlowHead::Claim).unwrap();
        // the seat drops that commit and works on from the author's head
        g(&tree, &["reset", "-q", "--hard", "HEAD~1"]);
        commit_file(&tree, "later.txt");
        let done = keep_head(&tree, &hooks, t, FlowHead::Done).unwrap();
        // only what a ref holds is left (the copy's own hidden ref is at the new head now)
        g(r.path(), &["reflog", "expire", "--expire=now", "--all"]);
        g(r.path(), &["gc", "-q", "--prune=now"]);
        assert_eq!(
            names_between(r.path(), &hooks, &claim, &done),
            Ok(vec!["later.txt".to_owned()]),
            "reason: claim_head_lost"
        );
    }

    /// FLOW 6.2.2 test 12 (§2.7, 18992 keep_head): a head aibd made is kept as
    /// `…/<item>/snapshot/<n>` or `…/rollback/<n>` in the author's repository, only with a
    /// number 1..=9999, a full lower-case sha of a commit there and a name not kept yet; a ticket
    /// with `..` or a slash is never one; a repository repo_safe refuses keeps nothing
    #[test]
    fn a_made_head_is_kept_only_under_its_own_numbered_name() {
        let r = repo_with(&[("x.txt", "0")]);
        let (_h, hooks) = hooks_dir();
        let t = "dfi_00000000000000aa";
        let head = git(r.path(), &hooks, &["rev-parse", "HEAD"]).unwrap();
        let snap = |n: u16, sha: &str| FlowHead::Snapshot {
            n,
            sha: sha.to_owned(),
        };
        let kept = keep_head(r.path(), &hooks, t, snap(1, &head));
        assert_eq!(kept.as_deref(), Ok(head.as_str()));
        let name = format!("{FLOW_REF}{t}/snapshot/1");
        let at = git(r.path(), &hooks, &["rev-parse", &name]).unwrap();
        assert_eq!(at, head, "reason: snapshot_not_kept");
        let again = keep_head(r.path(), &hooks, t, snap(1, &head));
        assert!(
            matches!(again, Err(CannotCheck::Git(_))),
            "reason: a_kept_snapshot_moved {again:?}"
        );
        let made = FlowHead::Rollback {
            n: 1,
            sha: head.clone(),
        };
        assert!(keep_head(r.path(), &hooks, t, made).is_ok());
        for n in [0, MADE_N_MAX + 1] {
            assert_eq!(
                keep_head(r.path(), &hooks, t, snap(n, &head)),
                Err(CannotCheck::BadName),
                "reason: number_taken {n}"
            );
        }
        let short = &head[..39];
        let upper = head.to_ascii_uppercase();
        for bad in [short, upper.as_str(), "HEAD", "-x"] {
            assert_eq!(
                keep_head(r.path(), &hooks, t, snap(2, bad)),
                Err(CannotCheck::BadName),
                "reason: sha_taken {bad}"
            );
        }
        let absent = "a".repeat(40);
        let got = keep_head(r.path(), &hooks, t, snap(3, &absent));
        assert!(
            matches!(got, Err(CannotCheck::Git(_))),
            "reason: absent_sha_kept {got:?}"
        );
        for bad in ["a..b", "a/b", "..", "refs/heads/main"] {
            assert_eq!(
                keep_head(r.path(), &hooks, bad, snap(4, &head)),
                Err(CannotCheck::BadName),
                "reason: ticket_taken {bad}"
            );
        }
        g(r.path(), &["config", "filter.x.clean", "cat"]);
        let got = keep_head(r.path(), &hooks, t, snap(5, &head));
        assert!(
            matches!(got, Err(CannotCheck::RepoUnsafe(_))),
            "reason: unsafe_repo_kept {got:?}"
        );
    }

    /// FLOW 6.2.2 §2.3: git_in gives git its input and a temporary index of aibd's own; the
    /// author's index is not written; lines_between counts what two heads differ by
    #[test]
    fn git_in_reads_its_input_into_its_own_index() {
        let r = repo_with(&[("x.txt", "0")]);
        let (h, hooks) = hooks_dir();
        let index = h.path().join("tmp.index");
        let blob = git_in(
            r.path(),
            &hooks,
            &["hash-object", "-w", "--no-filters", "--stdin"],
            Some(b"made by aibd\n"),
            None,
        )
        .unwrap();
        assert_eq!(blob.len(), 40, "reason: no_blob");
        let info = format!("100644,{blob},made.txt");
        let args = ["update-index", "--add", "--cacheinfo", info.as_str()];
        git_in(r.path(), &hooks, &args, None, Some(&index)).unwrap();
        assert!(index.exists(), "reason: index_not_ours");
        let tree = git_in(r.path(), &hooks, &["write-tree"], None, Some(&index)).unwrap();
        let listed = git(r.path(), &hooks, &["ls-tree", "--name-only", &tree]).unwrap();
        assert_eq!(listed, "made.txt");
        let theirs = git(r.path(), &hooks, &["ls-files"]).unwrap();
        assert!(
            !theirs.contains("made.txt"),
            "reason: authors_index_written"
        );
        let first = git(r.path(), &hooks, &["rev-parse", "HEAD"]).unwrap();
        std::fs::write(r.path().join("x.txt"), "1\n2\n").unwrap();
        g(r.path(), &["commit", "-q", "-am", "two"]);
        let second = git(r.path(), &hooks, &["rev-parse", "HEAD"]).unwrap();
        assert_eq!(lines_between(r.path(), &hooks, &first, &second), Ok(3));
        assert_eq!(
            lines_between(r.path(), &hooks, "HEAD", &second),
            Err(CannotCheck::BadName)
        );
    }

    /// §7 test 11 (r2 M1): a copy whose .git the seat pointed at a repository it made is never
    /// run git in: its head is 沒辦法核, nothing is kept and 合回 is refused; the repository it
    /// points at has a filter that leaves a mark if git reads the folder
    #[test]
    fn a_copy_pointed_elsewhere_cannot_be_checked_and_no_git_runs_in_it() {
        let (r, data, hooks, tree) = flow_copy("wt7");
        let fake = repo_with(&[("fake.txt", "f")]);
        let mark = data.path().join("ran");
        g(
            fake.path(),
            &["config", "filter.x.clean", &touch_cat(&mark)],
        );
        std::fs::write(fake.path().join(".git/info/attributes"), "* filter=x\n").unwrap();
        // the control: plain git in the repository the seat made does run its filter
        #[cfg(unix)]
        plain_git_runs(
            fake.path(),
            &["hash-object", "--stdin", "--path", "a.txt"],
            &mark,
        );
        std::fs::remove_dir_all(tree.join(".git")).unwrap();
        std::fs::write(
            tree.join(".git"),
            format!("gitdir: {}\n", fake.path().join(".git").display()),
        )
        .unwrap();
        std::fs::write(tree.join("fake.txt"), "changed").unwrap();
        let t = "dft_00000000000000bb";
        assert_eq!(
            keep_head(&tree, &hooks, t, FlowHead::Done),
            Err(CannotCheck::HeadUnreadable),
            "reason: redirected_copy_read"
        );
        let kept = git(r.path(), &hooks, &["for-each-ref", FLOW_REF]).unwrap();
        assert_eq!(kept, "", "reason: redirected_head_kept");
        let reviewed = git(r.path(), &hooks, &["rev-parse", "HEAD"]).unwrap();
        let expect = Expect {
            done: t,
            head: &reviewed,
        };
        let mail = "aibd@aibd.invalid";
        let got = merge_back(&tree, &hooks, "aibd", mail, Some(&expect), &passed);
        assert_eq!(
            got,
            Err(COPY_HEAD_UNREADABLE.to_owned()),
            "reason: redirected_copy_merged"
        );
        assert!(!mark.exists(), "reason: git_ran_in_the_seat_folder");
    }

    /// §3, §7 test 8: an author's repository aibd does not run git in, a folder that is not a
    /// seat's copy, a name not of aibd's shape and a head git does not have are each 沒辦法核
    #[test]
    fn what_cannot_be_checked_says_why_and_lists_nothing() {
        let (r, _data, hooks, tree) = flow_copy("wt8");
        let t = "dft_00000000000000cc";
        let head = keep_head(&tree, &hooks, t, FlowHead::Claim).unwrap();
        assert!(flow_ticket_ok(t));
        let long = "x".repeat(65);
        for bad in ["", "-x", "Dft_1", "a/b", "a..b", "a b", "a:b", &long] {
            assert!(!flow_ticket_ok(bad), "reason: ticket_name_taken {bad}");
            assert_eq!(
                keep_head(&tree, &hooks, bad, FlowHead::Claim),
                Err(CannotCheck::BadName),
                "reason: ticket_taken {bad}"
            );
        }
        assert_eq!(
            names_between(r.path(), &hooks, "HEAD", &head),
            Err(CannotCheck::BadName),
            "reason: name_taken_for_a_head"
        );
        let absent = "a".repeat(40);
        let got = names_between(r.path(), &hooks, &absent, &head);
        assert!(
            matches!(got, Err(CannotCheck::Git(_))),
            "reason: absent_head_listed {got:?}"
        );
        assert_eq!(
            keep_head(r.path(), &hooks, t, FlowHead::Claim),
            Err(CannotCheck::NoBase),
            "reason: not_a_copy_kept"
        );
        g(r.path(), &["config", "filter.x.clean", "cat"]);
        let got = names_between(r.path(), &hooks, &head, &head);
        assert!(
            matches!(&got, Err(CannotCheck::RepoUnsafe(w)) if w.contains("filter")),
            "reason: unsafe_repo_listed {got:?}"
        );
        let got = keep_head(&tree, &hooks, t, FlowHead::Done);
        assert!(
            matches!(got, Err(CannotCheck::RepoUnsafe(_))),
            "reason: unsafe_repo_kept {got:?}"
        );
    }

    /// [`Ask`] that lets all through.
    fn passed(_: &Path) -> Result<Option<Refusal>, String> {
        Ok(None)
    }

    /// A no of the flow's file.
    fn no(code: &'static str) -> Refusal {
        Refusal {
            code,
            message: "no",
            more: serde_json::json!({}),
        }
    }

    /// 合回 of the head kept for the done `t`.
    fn back(
        tree: &Path,
        hooks: &Path,
        (done, head): (&str, &str),
        ask: Ask<'_>,
        before_merge: &dyn Fn(),
    ) -> Result<MergeBack, String> {
        let e = Expect { done, head };
        let who = ("aibd", "aibd@aibd.invalid");
        merge_back_at(tree, hooks, who, Some(&e), ask, before_merge)
    }

    /// §5 (r2 M2, aeb5c L2; 2.4.5 B 做法 r8 §1): 合回 with the reviewed head merges that head and
    /// nothing else: what the seat committed since stays in its copy, a commit landing after the
    /// check and before the merge too, even with the copy's hidden ref fetched to it meanwhile.
    /// Pressed again: nothing. With none (the page's own 合回) it is as before: the head now.
    #[test]
    fn merge_back_with_the_reviewed_head_merges_that_head_only() {
        let (r, _data, hooks, tree) = flow_copy("wt9");
        let t = "dft_00000000000000ee";
        commit_file(&tree, "reviewed.txt");
        let reviewed = keep_head(&tree, &hooks, t, FlowHead::Done).unwrap();
        // settings in what is not merged do not stop it
        commit_file(&tree, ".codex/config.toml");
        let landed = || {
            commit_file(&tree, "late.txt");
            take_head(&tree, &hooks).unwrap();
        };
        let got = back(&tree, &hooks, (t, &reviewed), &passed, &landed).unwrap();
        let MergeBack::Merged { n, head } = &got else {
            panic!("reason: reviewed_not_merged {got:?}")
        };
        assert_eq!(*n, 1);
        let second = format!("{head}^2");
        assert_eq!(
            git(r.path(), &hooks, &["rev-parse", &second]).unwrap(),
            reviewed,
            "reason: not_the_reviewed_sha"
        );
        let said = git(r.path(), &hooks, &["log", "-1", "--format=%B"]).unwrap();
        assert!(
            said.contains(t) && said.contains(&reviewed),
            "reason: {said}"
        );
        assert!(r.path().join("reviewed.txt").is_file());
        for f in [".codex", "late.txt"] {
            assert!(!r.path().join(f).exists(), "reason: unreviewed_merged {f}");
        }
        let again = back(&tree, &hooks, (t, &reviewed), &passed, &|| {}).unwrap();
        assert_eq!(again, MergeBack::Nothing, "reason: merged_twice");
        // settings under the head merged do
        let t2 = "dft_00000000000000ef";
        let now = keep_head(&tree, &hooks, t2, FlowHead::Done).unwrap();
        let got = back(&tree, &hooks, (t2, &now), &passed, &|| {}).unwrap();
        assert!(
            matches!(got, MergeBack::SettingsTouched(_)),
            "reason: settings_merged {got:?}"
        );
    }

    /// With none, 合回 takes the head read now, whatever the flow says (the page's own).
    #[test]
    fn merge_back_with_no_reviewed_head_merges_the_head_now() {
        let (r, _data, hooks, tree) = flow_copy("wt9b");
        commit_file(&tree, "a.txt");
        commit_file(&tree, "b.txt");
        let got = merge_back(&tree, &hooks, "aibd", "aibd@aibd.invalid", None, &passed).unwrap();
        assert!(
            matches!(got, MergeBack::Merged { n: 2, .. }),
            "reason: none_not_as_before {got:?}"
        );
        assert!(r.path().join("b.txt").is_file());
    }

    /// DNW-B8 (afb95 2de0bc92223ea8ad 1, 2) the flow's file says no, at first or only once every
    /// other check is done: nothing is merged; it cannot be read: an error, nothing merged
    #[test]
    fn a_no_of_the_flow_at_either_time_merges_nothing() {
        let (r, _data, hooks, tree) = flow_copy("wt12");
        let t = "dft_00000000000000f0";
        commit_file(&tree, "a.txt");
        let h = keep_head(&tree, &hooks, t, FlowHead::Done).unwrap();
        let before = git(r.path(), &hooks, &["rev-parse", "HEAD"]).unwrap();
        let says = |_: &Path| Ok(Some(no("brings_unreviewed")));
        let got = back(&tree, &hooks, (t, &h), &says, &|| {}).unwrap();
        assert_eq!(got, MergeBack::Refused(no("brings_unreviewed")));
        // sent back while the checks ran
        let late = std::cell::Cell::new(false);
        let says = |_: &Path| Ok(late.get().then(|| no("merge_not_ready")));
        let got = back(&tree, &hooks, (t, &h), &says, &|| late.set(true)).unwrap();
        assert_eq!(
            got,
            MergeBack::Refused(no("merge_not_ready")),
            "reason: not_asked_again_before_the_merge"
        );
        // the page's own 合回 asks too (afb95 e7b362852c646b50 L2: the author seat's turn)
        let busy = |_: &Path| Ok(Some(no("author_busy")));
        let own = merge_back(&tree, &hooks, "aibd", "aibd@aibd.invalid", None, &busy).unwrap();
        assert_eq!(
            own,
            MergeBack::Refused(no("author_busy")),
            "reason: own_not_asked"
        );
        let unread = |_: &Path| Err("not read".to_owned());
        assert!(back(&tree, &hooks, (t, &h), &unread, &|| {}).is_err());
        let now = git(r.path(), &hooks, &["rev-parse", "HEAD"]).unwrap();
        assert_eq!(now, before, "reason: base_moved");
    }

    /// DNW-B9 (afb95 2de0bc92223ea8ad 3, 4, 6) the done's ref moved or gone, the seat's history
    /// rewritten, a graft or a shallow file: nothing merged. A replace object changes nothing
    #[test]
    fn a_head_that_is_not_the_one_kept_or_stands_on_a_changed_history_is_not_merged() {
        let (r, _data, hooks, tree) = flow_copy("wt13");
        let t = "dft_00000000000000f1";
        commit_file(&tree, "a.txt");
        let h = keep_head(&tree, &hooks, t, FlowHead::Done).unwrap();
        let at = |w: &str| format!("{FLOW_REF}{w}/done");
        let go = || back(&tree, &hooks, (t, &h), &passed, &|| {}).unwrap();
        let moved =
            |m: &MergeBack| matches!(m, MergeBack::Refused(x) if x.code == "done_ref_moved");
        g(r.path(), &["update-ref", &at(t), "HEAD"]);
        assert!(moved(&go()), "reason: a_moved_ref_merged");
        g(r.path(), &["update-ref", "-d", &at(t)]);
        assert!(moved(&go()), "reason: a_gone_ref_merged");
        g(r.path(), &["update-ref", &at(t), &h]);
        for f in ["info/grafts", "shallow"] {
            let p = r.path().join(".git").join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, "").unwrap();
            let got = go();
            std::fs::remove_file(&p).unwrap();
            assert!(
                matches!(&got, MergeBack::BaseUnsafe(w) if w.ends_with(f)),
                "reason: merged_with_{f} {got:?}"
            );
        }
        // rewritten: the copy no longer stands on what was passed
        g(&tree, &["commit", "-q", "--amend", "-m", "other words"]);
        let got = go();
        assert!(
            matches!(got, MergeBack::HeadMoved { .. }),
            "reason: rewritten_work_merged {got:?}"
        );
        // and a replace object of the author's repository does not say it does
        let now = clone_head(&tree).unwrap().1;
        g(r.path(), &["replace", "-f", "--graft", &now, &h]);
        let got = go();
        assert!(
            matches!(got, MergeBack::HeadMoved { .. }),
            "reason: a_replaced_commit_believed {got:?}"
        );
    }

    /// DNW-B12 (afb95, 18992 and aeb5c on 22b11e414) what git ignores in the author's folder is
    /// never written over: at the path itself, in the place of a folder above it, a link there,
    /// in the folder a file takes the place of; each is named, nothing is merged, and with them
    /// moved away it merges. One beside it stops nothing
    #[test]
    fn a_merge_back_never_writes_over_a_file_git_ignores() {
        let (r, _data, hooks, tree) = flow_copy("wt16");
        let base = |p: &str| r.path().join(p);
        let put = |at: PathBuf, words: &str| {
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, words).unwrap();
        };
        put(base("d/f.txt"), "f");
        g(r.path(), &["add", "-A"]);
        g(r.path(), &["commit", "-q", "-m", "d"]);
        g(&tree, &["fetch", "-q", r.path().to_str().unwrap(), "HEAD"]);
        g(&tree, &["merge", "-q", "FETCH_HEAD"]);
        // the copy: a file, one under a folder, one under another, and `d` a file now
        g(&tree, &["rm", "-q", "-r", "d"]);
        for p in ["kept.rs", "build/y.rs", "lib/z.rs", "d"] {
            put(tree.join(p), "theirs");
        }
        g(&tree, &["add", "-A", "-f"]);
        g(&tree, &["commit", "-q", "-m", "four"]);
        let names = ["kept.rs", "build", "lib", "d/mine.o"];
        std::fs::write(base(".git/info/exclude"), names.join("\n")).unwrap();
        let mut want = Vec::new();
        for p in ["build", "d/mine.o", "kept.rs"] {
            put(base(p), "mine");
            want.push(p.to_owned());
        }
        put(base("notes.log"), "beside it");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("d", base("lib")).unwrap();
            want.push("lib".to_owned());
        }
        let merge = || {
            let mail = "aibd@aibd.invalid";
            merge_back(&tree, &hooks, "aibd", mail, None, &passed).unwrap()
        };
        let head = || git(r.path(), &hooks, &["rev-parse", "HEAD"]).unwrap();
        let before = head();
        let MergeBack::InWay(mut got) = merge() else {
            panic!("reason: written_over")
        };
        got.sort();
        want.sort();
        assert_eq!(got, want, "reason: not_named");
        for p in ["build", "d/mine.o", "kept.rs"] {
            let words = std::fs::read_to_string(base(p)).unwrap();
            assert_eq!(words, "mine", "reason: lost {p}");
        }
        assert_eq!(head(), before, "reason: merged");
        for p in want {
            std::fs::remove_file(base(&p)).unwrap();
        }
        let got = merge();
        assert!(matches!(got, MergeBack::Merged { n: 1, .. }), "{got:?}");
        assert!(base("d").is_file() && base("build/y.rs").is_file());
        assert!(base("notes.log").is_file());
    }

    /// DNW-B13 (9ad07; afb95 on 22b11e414 L2) a merge git never began: the folder as it was is
    /// said so, and one that is not is never called unchanged
    #[test]
    fn a_merge_git_did_not_begin_is_told_from_one_left_half() {
        let (r, _data, hooks, tree) = flow_copy("wt17");
        commit_file(&tree, "a.txt");
        let base = r.path();
        let head = git(base, &hooks, &["rev-parse", "HEAD"]).unwrap();
        let merge = |name: &str, before: &dyn Fn()| {
            let who = (name, "aibd@aibd.invalid");
            merge_back_at(&tree, &hooks, who, None, &passed, before).unwrap()
        };
        // git makes no commit by nobody: it stops before it writes
        let got = merge("", &|| {});
        assert!(
            matches!(&got, MergeBack::Refused(no) if no.code == "merge_not_begun"),
            "reason: not_begun_unsaid {got:?}"
        );
        assert!(!base.join("a.txt").exists());
        let paths = ["a.txt".to_owned()];
        let as_it_was = || untouched(base, &hooks, &head, &paths);
        assert!(as_it_was(), "reason: unchanged_not_seen");
        // another git holds the index, or was stopped as it wrote
        let lock = base.join(".git/index.lock");
        let got = merge("aibd", &|| std::fs::write(&lock, "").unwrap());
        assert!(
            matches!(&got, MergeBack::Refused(no) if no.code == "folder_in_use"),
            "reason: lock_unsaid {got:?}"
        );
        assert!(!as_it_was(), "reason: a_lock_left");
        std::fs::remove_file(&lock).unwrap();
        std::fs::write(base.join("a.txt"), "half").unwrap();
        assert!(!as_it_was(), "reason: a_file_put");
        std::fs::remove_file(base.join("a.txt")).unwrap();
        std::fs::write(base.join("x.txt"), "half").unwrap();
        assert!(!as_it_was(), "reason: a_file_changed");
        let other = "a".repeat(40);
        assert!(!untouched(base, &hooks, &other, &paths));
        g(base, &["checkout", "--", "x.txt"]);
        // the author seat's own merge, not ended, is not taken back: one of this very head, which
        // ours would be taken for (aeb5c on 320751dad M1)
        let same = git(&tree, &hooks, &["rev-parse", "HEAD"]).unwrap();
        std::fs::write(base.join(".git/MERGE_HEAD"), format!("{same}\n")).unwrap();
        assert!(!as_it_was(), "reason: merging");
        assert_eq!(merge("aibd", &|| {}), MergeBack::BaseDirty);
        assert!(base.join(".git/MERGE_HEAD").exists(), "reason: took_back");
    }

    /// DNW-B14 (afb95 on a3dbec446 L1) the author seat begins a merge after the folder was looked
    /// at: git refuses ours, and what the seat has in its own is not taken away
    #[test]
    fn a_merge_the_author_began_meanwhile_is_left_to_it() {
        let (r, _data, hooks, tree) = flow_copy("wt18");
        commit_file(&tree, "a.txt");
        let base = r.path();
        g(base, &["checkout", "-q", "-b", "side"]);
        commit_file(base, "side.txt");
        g(base, &["checkout", "-q", "-"]);
        let begins = || {
            g(base, &["merge", "-q", "--no-ff", "--no-commit", "side"]);
            std::fs::write(base.join("by-hand.txt"), "mine").unwrap();
            g(base, &["add", "by-hand.txt"]);
        };
        let who = ("aibd", "aibd@aibd.invalid");
        let got = merge_back_at(&tree, &hooks, who, None, &passed, &begins).unwrap();
        let mine = std::fs::read_to_string(base.join("by-hand.txt"));
        assert_eq!(mine.ok().as_deref(), Some("mine"), "reason: taken_away");
        assert_eq!(got, MergeBack::BaseDirty);
        assert!(merging(base), "reason: its_merge_ended");
    }

    /// DNW-B15 (afb95 L2, aeb5c L1 on a3dbec446) where a file and a folder meet git puts the file
    /// aside as `x.txt~HEAD`: one git ignores there is seen too, and lost neither by the merge
    /// nor as it is taken back
    #[test]
    fn a_file_put_aside_in_a_conflict_is_written_over_nothing() {
        let (r, _data, hooks, tree) = flow_copy("wt19");
        g(&tree, &["rm", "-q", "x.txt"]);
        commit_file(&tree, "x.txt/y.txt");
        let base = r.path();
        std::fs::write(base.join("x.txt"), "changed here").unwrap();
        g(base, &["commit", "-qam", "here"]);
        std::fs::write(base.join(".git/info/exclude"), "*~HEAD\n").unwrap();
        let aside = base.join("x.txt~HEAD");
        std::fs::write(&aside, "mine").unwrap();
        let mail = "aibd@aibd.invalid";
        let merge = || merge_back(&tree, &hooks, "aibd", mail, None, &passed).unwrap();
        let got = merge();
        let mine = std::fs::read_to_string(&aside);
        assert_eq!(mine.ok().as_deref(), Some("mine"), "reason: written_over");
        assert_eq!(got, MergeBack::InWay(vec!["x.txt~HEAD".to_owned()]));
        std::fs::remove_file(&aside).unwrap();
        let got = merge();
        assert!(matches!(got, MergeBack::Conflict(_)), "{got:?}");
        let here = std::fs::read_to_string(base.join("x.txt")).unwrap();
        assert_eq!(here, "changed here", "reason: not_taken_back");
    }

    /// DNW-B16 (18992 M1, afb95 L3 on a3dbec446) a file renamed in case only is no file in the
    /// way, on a disk that takes both as one or not; one that begins with a space is
    #[test]
    fn a_rename_in_case_only_merges_and_a_leading_space_is_kept() {
        let (r, _data, hooks, tree) = flow_copy("wt20");
        let base = r.path();
        g(&tree, &["mv", "-f", "README", "Readme"]);
        commit_file(&tree, " lead.txt");
        std::fs::write(base.join(".git/info/exclude"), "*lead.txt\n").unwrap();
        std::fs::write(base.join(" lead.txt"), "mine").unwrap();
        let head = git(base, &hooks, &["rev-parse", "HEAD"]).unwrap();
        let same = |name| other_case(base, &hooks, &head, name).unwrap();
        assert!(same("Readme"), "reason: taken_as_another_file");
        assert!(!same("README") && !same(" Lead.txt") && !same("gone"));
        let mail = "aibd@aibd.invalid";
        let merge = || merge_back(&tree, &hooks, "aibd", mail, None, &passed).unwrap();
        assert_eq!(merge(), MergeBack::InWay(vec![" lead.txt".to_owned()]));
        std::fs::remove_file(base.join(" lead.txt")).unwrap();
        let got = merge();
        assert!(matches!(got, MergeBack::Merged { n: 1, .. }), "{got:?}");
        let now = git(base, &hooks, &["ls-files", "--", "Readme"]).unwrap();
        assert_eq!(now, "Readme");
    }

    /// DNW-B17 (aeb5c on a3dbec446 M1) a git too old to ask is told from one that can
    #[test]
    fn a_git_too_old_is_known_by_its_version() {
        let can = |said: &str| version_at_least(said, MERGE_GIT_MIN);
        assert!(can("git version 2.50.1 (Apple Git-155)"));
        assert!(can("git version 2.38.0.windows.1"));
        assert!(can("git version 3.0.0"));
        for old in ["git version 2.34.1", "git version 1.99.0", "", "git"] {
            assert!(!can(old), "reason: old_git_taken {old}");
        }
    }

    /// DNW-B11 (afb95 9d52f6a1001ef43a L4) another has the folder: 合回 waits, and reads nothing of
    /// it before it has it
    #[test]
    fn a_merge_back_waits_for_the_folder_before_it_reads_it() {
        let (r, _data, hooks, tree) = flow_copy("wt15");
        let t = "dft_00000000000000f3";
        commit_file(&tree, "a.txt");
        let h = keep_head(&tree, &hooks, t, FlowHead::Done).unwrap();
        let held = base_lock(r.path()).unwrap();
        let asked = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|s| {
            let one = held.lock().unwrap();
            let merging = s.spawn(|| {
                let says = |_: &Path| {
                    asked.store(true, std::sync::atomic::Ordering::SeqCst);
                    Ok(None)
                };
                back(&tree, &hooks, (t, &h), &says, &|| {}).unwrap()
            });
            // that it does not go on is no event to wait for: it is given time to
            #[allow(clippy::disallowed_methods)]
            std::thread::sleep(std::time::Duration::from_millis(1500));
            let early = asked.load(std::sync::atomic::Ordering::SeqCst) || merging.is_finished();
            // the other one moved the author's HEAD meanwhile
            commit_file(r.path(), "other.txt");
            drop(one);
            assert!(!early, "reason: did_not_wait");
            let got = merging.join().unwrap();
            assert!(matches!(got, MergeBack::Merged { n: 1, .. }), "{got:?}");
        });
        assert!(r.path().join("a.txt").is_file() && r.path().join("other.txt").is_file());
        assert!(base_lock(&r.path().join("not-there")).is_err());
    }

    /// DNW-B10 the graph holds what the author's HEAD does not, a merge's every parent, and says
    /// which heads the repository does not have
    #[test]
    fn the_graph_is_what_the_authors_head_does_not_hold() {
        let (r, _data, hooks, tree) = flow_copy("wt14");
        let base = git(r.path(), &hooks, &["rev-parse", "HEAD"]).unwrap();
        commit_file(&tree, "a.txt");
        let a = keep_head(&tree, &hooks, "dft_00000000000000f2", FlowHead::Claim).unwrap();
        commit_file(&tree, "b.txt");
        let b = keep_head(&tree, &hooks, "dft_00000000000000f2", FlowHead::Done).unwrap();
        let gone = "a".repeat(40);
        let graph = graph_of(r.path(), &hooks, &[&base, &a, &b, &gone]).unwrap();
        assert!(graph.known(&base) && !graph.fresh(&base), "reason: base");
        assert!(!graph.known(&gone), "reason: a_head_not_there_known");
        assert_eq!(graph.under(&b), [a.as_str(), b.as_str()].into());
        assert_eq!(graph.under(&a), [a.as_str()].into());
        assert!(graph_of(r.path(), &hooks, &["HEAD"]).is_err());
    }

    #[test]
    fn a_copys_head_is_read_without_git_and_a_bad_branch_name_is_not() {
        let d = tempfile::tempdir().unwrap();
        let dot = d.path().join(".git");
        std::fs::create_dir_all(dot.join("refs/heads/seat")).unwrap();
        let sha = "a".repeat(40);
        std::fs::write(dot.join("HEAD"), "ref: refs/heads/seat/w-1120\n").unwrap();
        std::fs::write(dot.join("refs/heads/seat/w-1120"), format!("{sha}\n")).unwrap();
        assert_eq!(
            clone_head(d.path()),
            Some(("seat/w-1120".to_owned(), sha.clone()))
        );
        // the file a `..` name points at is there, so only the name check refuses it (5d33a /
        // a9136 ar1: without it the knife CL2 read None for a missing file and did not bite)
        std::fs::write(dot.join("x"), format!("{sha}\n")).unwrap();
        std::fs::write(dot.join("HEAD"), "ref: refs/heads/../../x\n").unwrap();
        assert_eq!(clone_head(d.path()), None, "reason: dotdot_read");
        // the read itself refuses it too, whoever asks (aeb5c on a3dbec446 M2)
        let up = plain_read(&dot, "refs/../x", 4096);
        assert_eq!(up, None, "reason: dotdot_followed");
        std::fs::write(dot.join("HEAD"), format!("{sha}\n")).unwrap();
        assert_eq!(clone_head(d.path()), None, "reason: detached_read");
    }

    #[test]
    fn the_list_names_every_settings_file_and_only_the_watched_keys() {
        let r = repo_with(&[
            ("CLAUDE.md", "be kind"),
            (".mcp.json", r#"{"mcpServers":{"db":{"command":"x"}}}"#),
            (
                ".claude/settings.json",
                r#"{"hooks":{"Stop":[]},"permissions":{"allow":["Bash"]},"model":"x"}"#,
            ),
            (".claude/agents/a.md", "agent"),
        ]);
        let m = manifest(r.path()).unwrap();
        let names: Vec<&str> = m.files.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(
            names,
            [
                ".claude/agents/a.md",
                ".claude/settings.json",
                ".mcp.json",
                "CLAUDE.md"
            ]
        );
        assert!(m.files.iter().all(|(_, h)| h.len() == 12));
        assert_eq!(
            m.keys,
            [
                ".claude/settings.json:hooks.Stop",
                ".claude/settings.json:permissions.allow",
                ".mcp.json:server:db"
            ]
        );
        // values never appear: "Bash", "x"
        assert!(!format!("{m:?}").contains("Bash"));
    }

    #[test]
    fn a_tree_whose_settings_moved_is_refused_and_an_equal_one_opens() {
        let r = repo_with(&[(".claude/settings.json", r#"{"hooks":{}}"#)]);
        let hk = tempfile::tempdir().unwrap();
        let h = hk.path().join("no-hooks");
        std::fs::create_dir_all(&h).unwrap();
        let reg = manifest_for(r.path(), &h).unwrap();
        assert_eq!(reg.git_config.len(), 12);
        assert_eq!(check_unchanged(&reg, r.path(), &h), Ok(()));
        std::fs::write(
            r.path().join(".claude/settings.json"),
            r#"{"hooks":{"Stop":[]}}"#,
        )
        .unwrap();
        assert_eq!(
            check_unchanged(&reg, r.path(), &h),
            Err("project_settings_changed")
        );
        std::fs::write(r.path().join(".claude/settings.json"), r#"{"hooks":{}}"#).unwrap();
        std::fs::write(r.path().join(".mcp.json"), "{}").unwrap();
        assert_eq!(
            check_unchanged(&reg, r.path(), &h),
            Err("project_settings_changed")
        );
        std::fs::remove_file(r.path().join(".mcp.json")).unwrap();
        std::fs::remove_file(r.path().join(".claude/settings.json")).unwrap();
        assert_eq!(
            check_unchanged(&reg, r.path(), &h),
            Err("project_settings_changed")
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_settings_file_is_refused() {
        let r = repo_with(&[]);
        let other = tempfile::tempdir().unwrap();
        std::fs::write(other.path().join("x.md"), "x").unwrap();
        std::os::unix::fs::symlink(other.path().join("x.md"), r.path().join("CLAUDE.md")).unwrap();
        assert_eq!(manifest(r.path()), Err("settings_symlink"));
    }

    #[test]
    fn names_paths_and_branches_have_one_shape() {
        assert!(repo_name_ok("ez2-aib"));
        for bad in ["", "-x", "Ez2", "a/b", "a b", &"x".repeat(41)] {
            assert!(!repo_name_ok(bad), "{bad}");
        }
        assert_eq!(branch_name("b4297", "1119"), "seat/b4297-1119");
        let p = tree_path(
            Path::new("data").join("seat-work").join("s1").as_path(),
            "ez2-aib",
        );
        assert_eq!(slash(&p), "data/seat-work/s1/ez2-aib");
        // Windows writes the other separator; the list compares on '/'
        assert_eq!(slash(Path::new("a").join("b").as_path()), "a/b");
    }

    #[test]
    fn a_tree_opens_without_hooks_and_what_is_left_is_counted_before_it_goes() {
        let r = repo_with(&[]);
        let hooks_repo = r.path().join(".git").join("hooks");
        std::fs::create_dir_all(&hooks_repo).unwrap();
        // a repo hook that would leave a mark if git ran it
        let mark = r.path().join("hook-ran");
        let hook = hooks_repo.join("post-checkout");
        std::fs::write(&hook, format!("#!/bin/sh\ntouch {}\n", sq(&mark))).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
            // the control: a plain checkout in the repo does run its hook
            plain_git_runs(r.path(), &["checkout", "-q", "HEAD"], &mark);
        }
        let data = tempfile::tempdir().unwrap();
        let hooks = data.path().join("no-hooks");
        let tree = tree_path(&data.path().join("seat-work").join("s1"), "repo");
        let head = open_tree(r.path(), &tree, &branch_name("s1", "1119"), "HEAD", &hooks).unwrap();
        assert_eq!(head.len(), 40);
        assert!(!mark.exists(), "a repo hook ran while the tree opened");
        let cfg = git(&tree, &hooks, &["config", "--worktree", "core.hooksPath"]).unwrap();
        assert_eq!(cfg, hooks.to_string_lossy());

        assert_eq!(
            left_in(&tree, &head, &hooks).unwrap(),
            Left {
                uncommitted: 0,
                unmerged: 0
            }
        );
        std::fs::write(tree.join("new.txt"), "n").unwrap();
        assert_eq!(left_in(&tree, &head, &hooks).unwrap().uncommitted, 1);
        g(&tree, &["add", "-A"]);
        g(
            &tree,
            &[
                "-c",
                &format!("core.hooksPath={}", hooks.display()),
                "commit",
                "-q",
                "-m",
                "seat work",
            ],
        );
        assert_eq!(
            left_in(&tree, &head, &hooks).unwrap(),
            Left {
                uncommitted: 0,
                unmerged: 1
            }
        );

        remove_tree(r.path(), &tree, &hooks).unwrap();
        assert!(!tree.exists());
        // the branch and its commit stay
        let kept = git(r.path(), &hooks, &["rev-list", "--count", "seat/s1-1119"]).unwrap();
        assert_eq!(kept, "2");
    }

    #[test]
    fn an_archived_seats_tree_goes_only_when_nothing_is_uncommitted_and_its_branch_stays() {
        let r = repo_with(&[]);
        let data = tempfile::tempdir().unwrap();
        let hooks = data.path().join("no-hooks");
        let tree = tree_path(&data.path().join("seat-work").join("s3"), "repo");
        let base = open_tree(r.path(), &tree, "seat/s3-1120", "HEAD", &hooks).unwrap();
        std::fs::write(tree.join("wip.txt"), "w").unwrap();
        let kept = collect(&tree, &base, Some(r.path()), &hooks).unwrap();
        assert!(!kept.removed, "reason: tree_with_work_taken");
        assert_eq!(kept.uncommitted, Some(1));
        assert!(tree.join("wip.txt").exists());
        g(&tree, &["add", "-A"]);
        g(
            &tree,
            &[
                "-c",
                &format!("core.hooksPath={}", hooks.display()),
                "commit",
                "-q",
                "-m",
                "seat work",
            ],
        );
        let gone = collect(&tree, &base, Some(r.path()), &hooks).unwrap();
        assert_eq!(
            gone,
            Collected {
                branch: "seat/s3-1120".into(),
                uncommitted: Some(0),
                unmerged: 1,
                removed: true
            }
        );
        assert!(!tree.exists(), "reason: clean_tree_left");
        let n = git(r.path(), &hooks, &["rev-list", "--count", "seat/s3-1120"]).unwrap();
        assert_eq!(n, "2", "reason: branch_or_commit_lost");
    }

    #[test]
    fn only_plain_settings_keys_pass_and_a_program_key_is_named() {
        let plain = "[core]\n\trepositoryformatversion = 0\n\tfilemode = true\n\tbare = false\n\
                     \tlogallrefupdates = true\n\tignorecase = true\n\tprecomposeunicode = true\n\
                     [remote \"origin\"]\n\turl = https://example.invalid/r.git\n\
                     \tfetch = +refs/heads/*:refs/remotes/origin/*\n[branch \"main\"]\n\
                     \tremote = origin\n\tmerge = refs/heads/main\n[extensions]\n\
                     \tworktreeConfig = true\n# a comment\n";
        assert!(
            config_keys_not_ok(plain).is_empty(),
            "{:?}",
            config_keys_not_ok(plain)
        );
        for (text, want) in [
            ("[filter \"x\"]\n\tclean = sh\n", "filter.clean"),
            ("[merge \"x\"]\n\tdriver = sh\n", "merge.driver"),
            (
                "[core]\n\talternateRefsCommand = sh\n",
                "core.alternaterefscommand",
            ),
            ("[core]\n\tsshCommand = sh\n", "core.sshcommand"),
            ("[include]\n\tpath = elsewhere\n", "include.path"),
            (
                "[includeIf \"gitdir:/\"]\n\tpath = elsewhere\n",
                "includeif.path",
            ),
            ("[remote \"/x\"]\n\tuploadpack = sh\n", "remote.uploadpack"),
            ("[gpg]\n\tprogram = sh\n", "gpg.program"),
            ("[core] fsmonitor = sh\n", "core.(same line)"),
            ("[user]\n\tname = a \\\n\tb\n", "user.(continued)"),
        ] {
            let bad = config_keys_not_ok(text);
            assert!(
                bad.iter().any(|b| b == want),
                "reason: key_passed {want} {bad:?}"
            );
        }
    }

    /// 5d33a REVIEW-gitinseatrepo M1: a program named in the author's settings never runs from
    /// aibd's git there; reading the copy is refused, saying which key.
    #[test]
    fn an_authors_repo_naming_a_program_is_not_run_git_in() {
        let r = repo_with(&[]);
        let data = tempfile::tempdir().unwrap();
        let hooks = data.path().join("no-hooks");
        let tree = data.path().join("seat-work").join("wt9").join("repo");
        open_clone(r.path(), &tree, "seat/wt9-1120", "seat_aaaa1111", &hooks).unwrap();
        assert!(
            tree_state(&tree, &hooks).is_ok(),
            "reason: plain_author_refused"
        );
        let marker = data.path().join("ran");
        let touch = touch_cat(&marker);
        g(r.path(), &["config", "filter.x.clean", &touch]);
        g(r.path(), &["config", "core.alternateRefsCommand", &touch]);
        std::fs::write(r.path().join(".git/info/attributes"), "* filter=x\n").unwrap();
        // the control: plain git in the author's repo does run the filter
        #[cfg(unix)]
        plain_git_runs(
            r.path(),
            &["hash-object", "--stdin", "--path", "a.txt"],
            &marker,
        );
        let e = tree_state(&tree, &hooks).unwrap_err();
        assert!(e.starts_with("repo_unsafe:"), "reason: author_run {e}");
        let e2 = collect(&tree, "0", None, &hooks).unwrap_err();
        assert!(
            e2.starts_with("repo_unsafe:"),
            "reason: author_collected {e2}"
        );
        // taking the copy's head runs git in the author's repo too, and has its own check
        // (#869 knives 3/3, WT18: tree_state and collect are refused by theirs first, so
        // dropping this one changed nothing the test saw)
        let e3 = take_head(&tree, &hooks).unwrap_err();
        assert!(
            e3.starts_with("repo_unsafe:"),
            "reason: author_head_taken {e3}"
        );
        assert!(!marker.exists(), "reason: author_program_ran");
        // the folder only (not the file): a .git that is a file pointing elsewhere is refused too
        let other = tempfile::tempdir().unwrap();
        std::fs::write(other.path().join(".git"), "gitdir: /elsewhere\n").unwrap();
        assert!(repo_safe(other.path()).is_err(), "reason: git_file_passed");
    }

    /// 5d33a REVIEW-gitinseatrepo M2: a registered repo's tree whose .git file the seat pointed
    /// at a repository it made (whose diff would run its filter) is refused before any git.
    #[test]
    fn a_registered_tree_pointed_elsewhere_is_not_run_git_in() {
        let r = repo_with(&[]);
        let data = tempfile::tempdir().unwrap();
        let hooks = data.path().join("no-hooks");
        let tree = tree_path(&data.path().join("seat-work").join("s9"), "repo");
        let base = open_tree(r.path(), &tree, "seat/s9-1120", "HEAD", &hooks).unwrap();
        assert!(
            registered_tree_safe(&tree, r.path()).is_ok(),
            "reason: own_tree_refused"
        );
        let fake = repo_with(&[]);
        let marker = data.path().join("ran");
        g(
            fake.path(),
            &["config", "filter.x.clean", &touch_cat(&marker)],
        );
        std::fs::write(fake.path().join(".git/info/attributes"), "* filter=x\n").unwrap();
        // the control: plain git in the repository the seat made does run its filter
        #[cfg(unix)]
        plain_git_runs(
            fake.path(),
            &["hash-object", "--stdin", "--path", "a.txt"],
            &marker,
        );
        std::fs::write(
            tree.join(".git"),
            format!("gitdir: {}\n", fake.path().join(".git").display()),
        )
        .unwrap();
        std::fs::write(tree.join("README"), "changed").unwrap();
        let w = crate::tree_read::read_where(&tree, Some(r.path()), &hooks).unwrap_err();
        assert!(
            w.starts_with("repo_unsafe:"),
            "reason: redirected_tree_read {w}"
        );
        let e = collect(&tree, &base, Some(r.path()), &hooks).unwrap_err();
        assert!(
            e.starts_with("repo_unsafe:"),
            "reason: redirected_tree_run {e}"
        );
        assert!(!marker.exists(), "reason: redirected_program_ran");
    }

    /// a9136 PROBES-repo-safe-a9136-1120 (5d33a c18): include, includeIf and a .git/commondir
    /// pointing at a repository with a filter each make a repo unsafe; a plain one passes.
    #[test]
    fn settings_pulled_from_elsewhere_make_a_repo_unsafe() {
        let data = tempfile::tempdir().unwrap();
        let probe = |set: &dyn Fn(&Path)| {
            let r = repo_with(&[]);
            set(r.path());
            repo_safe(r.path())
        };
        let other = data.path().join("other.cfg");
        std::fs::write(&other, "[filter \"x\"]\n\tclean = cat\n").unwrap();
        let other_s = other.to_string_lossy().into_owned();
        assert!(
            probe(&|p| g(p, &["config", "include.path", &other_s])).is_err(),
            "reason: include_trusted"
        );
        assert!(
            probe(&|p| g(p, &["config", "includeIf.gitdir:/.path", &other_s])).is_err(),
            "reason: includeif_trusted"
        );
        // .git/commondir pointing at a repository the seat made, with a filter in its config
        let evil = repo_with(&[]);
        g(evil.path(), &["config", "filter.x.clean", "cat"]);
        let evil_git = evil.path().join(".git").to_string_lossy().into_owned();
        let got = probe(&|p| std::fs::write(p.join(".git").join("commondir"), &evil_git).unwrap());
        assert!(got.is_err(), "reason: commondir_trusted {got:?}");
        assert!(probe(&|_| ()).is_ok(), "reason: plain_repo_refused");
    }

    #[test]
    fn a_tree_with_uncommitted_files_is_not_taken_away() {
        let r = repo_with(&[]);
        let data = tempfile::tempdir().unwrap();
        let hooks = data.path().join("no-hooks");
        let tree = tree_path(&data.path().join("seat-work").join("s2"), "repo");
        open_tree(r.path(), &tree, "seat/s2-1119", "HEAD", &hooks).unwrap();
        std::fs::write(tree.join("wip.txt"), "w").unwrap();
        assert!(remove_tree(r.path(), &tree, &hooks).is_err());
        assert!(tree.join("wip.txt").exists());
    }

    fn hooks_dir() -> (tempfile::TempDir, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let h = d.path().join("no-hooks");
        std::fs::create_dir_all(&h).unwrap();
        (d, h)
    }

    #[test]
    fn a_claude_md_in_a_sub_folder_is_listed_and_a_new_one_is_caught() {
        let r = repo_with(&[("crates/x/CLAUDE.md", "sub"), ("AGENTS.md", "top")]);
        let (_d, h) = hooks_dir();
        let reg = manifest_for(r.path(), &h).unwrap();
        let names: Vec<&str> = reg.files.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(names, ["AGENTS.md", "crates/x/CLAUDE.md"]);
        // one the seat writes and never commits is caught too
        std::fs::create_dir_all(r.path().join("docs")).unwrap();
        std::fs::write(r.path().join("docs/AGENTS.md"), "new").unwrap();
        assert_eq!(
            check_unchanged(&reg, r.path(), &h),
            Err("project_settings_changed")
        );
    }

    #[test]
    fn a_second_tree_of_the_same_repo_still_matches_what_was_registered() {
        let r = repo_with(&[]);
        let data = tempfile::tempdir().unwrap();
        let hooks = data.path().join("no-hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        let reg = manifest_for(r.path(), &hooks).unwrap();
        let work = data.path().join("seat-work");
        open_tree(
            r.path(),
            &tree_path(&work.join("s1"), "repo"),
            "seat/s1-1119",
            "HEAD",
            &hooks,
        )
        .unwrap();
        assert_eq!(
            check_unchanged(&reg, r.path(), &hooks),
            Ok(()),
            "reason: own_worktree_config_counted"
        );
        g(r.path(), &["config", "extensions.noop", "true"]);
        assert_eq!(
            check_unchanged(&reg, r.path(), &hooks),
            Err("project_settings_changed"),
            "reason: other_extension_missed"
        );
    }

    /// FINDING-repo-settings-changed-gitconfig: a seat's new branch with an upstream leaves a
    /// registered repo opening; every key that could name a program or a place still refuses it.
    #[test]
    fn branch_tracking_keys_do_not_change_the_settings_and_program_keys_still_do() {
        let r = repo_with(&[]);
        let (_d, h) = hooks_dir();
        g(
            r.path(),
            &[
                "config",
                "remote.origin.url",
                "https://example.invalid/r.git",
            ],
        );
        let reg = manifest_for(r.path(), &h).unwrap();
        for (k, v) in [
            ("branch.seat-a.remote", "origin"),
            ("branch.seat-a.merge", "refs/heads/seat-a"),
            ("branch.seat-a.rebase", "true"),
            ("branch.Seat-B.pushRemote", "origin"),
            ("branch.seat-c.remote", "."),
        ] {
            g(r.path(), &["config", k, v]);
        }
        assert_eq!(
            check_unchanged(&reg, r.path(), &h),
            Ok(()),
            "reason: branch_tracking_left_out"
        );
        for (k, v) in [
            ("core.fsmonitor", "/bin/true"),
            ("core.hooksPath", "/tmp/h"),
            ("core.sshCommand", "/bin/true"),
            ("alias.x", "!true"),
            ("filter.x.clean", "/bin/true"),
            ("include.path", "/tmp/c"),
            ("includeIf.gitdir:/x/.path", "/tmp/c"),
            ("credential.helper", "/bin/true"),
            ("branch.seat-a.description", "any other branch key"),
            // c2f0b L1: a branch's remote / pushRemote naming a place pushes there
            ("branch.seat-d.pushRemote", "/path/evil.git"),
            ("branch.seat-d.remote", "https://example.invalid/evil.git"),
            // a subsection name is compared as git compares it
            ("branch.seat-d.remote", "Origin"),
        ] {
            g(r.path(), &["config", k, v]);
            assert_eq!(
                check_unchanged(&reg, r.path(), &h),
                Err("project_settings_changed"),
                "reason: {k}={v}_changes_the_settings"
            );
            g(r.path(), &["config", "--unset", k]);
            assert_eq!(
                check_unchanged(&reg, r.path(), &h),
                Ok(()),
                "reason: {k}_unset"
            );
        }
    }

    /// A repo registered before this change holds the older hash: it still opens while its
    /// config is the same, and is still refused when a program key comes in.
    #[test]
    fn a_repo_registered_with_the_older_hash_still_opens_until_its_config_changes() {
        let r = repo_with(&[]);
        let (_d, h) = hooks_dir();
        g(
            r.path(),
            &["config", "branch.seat-a.merge", "refs/heads/seat-a"],
        );
        let (now, older) = manifest_and_older(r.path(), &h).unwrap();
        assert_ne!(
            now.git_config, older,
            "reason: hashes_differ_with_a_branch_key"
        );
        let reg = Manifest {
            git_config: older,
            ..now
        };
        assert_eq!(
            check_unchanged(&reg, r.path(), &h),
            Ok(()),
            "reason: older_hash_opens"
        );
        // the key aibd writes when it opens a tree is left out of the older hash too
        g(r.path(), &["config", "extensions.worktreeConfig", "true"]);
        assert_eq!(
            check_unchanged(&reg, r.path(), &h),
            Ok(()),
            "reason: older_hash_counts_aibds_own_key"
        );
        g(r.path(), &["config", "core.fsmonitor", "/bin/true"]);
        assert_eq!(
            check_unchanged(&reg, r.path(), &h),
            Err("project_settings_changed"),
            "reason: older_hash_still_catches_a_program_key"
        );
    }

    /// The hash of a config file written by hand (the shapes no `git config` call writes).
    fn hash_of(text: impl AsRef<[u8]>) -> Result<String, &'static str> {
        let d = tempfile::tempdir().unwrap();
        let (_hd, h) = hooks_dir();
        let f = d.path().join("config");
        std::fs::write(&f, text).unwrap();
        config_hash(&f, &h)
    }

    /// c2f0b / 3e53b 18:5x: the shapes a hand parser gets wrong mean what git takes them to mean.
    /// Each row: a config, the same with only something harmless changed (same hash), the same
    /// with something that counts changed (another hash).
    #[test]
    fn the_config_is_read_as_git_reads_it() {
        let rows: [(&str, &str, &str, &str); 7] = [
            (
                // 3e53b L1: a continued value hides a line that looks like a branch header
                "continued",
                "[core]\n\teditor = echo B \\\n[branch \"x\"]\n",
                "[core]\n\teditor = echo B \\\n[branch \"x\"]\n[branch \"y\"]\n\tmerge = refs/heads/y\n",
                "[core]\n\teditor = echo B \\\n[branch \"evil\"]\n",
            ),
            (
                "quoted ] \" \\",
                "[core]\n\tsshCommand = \"a ] \\\" \\\\ b\"\n",
                "[core]\n\tsshCommand = \"a ] \\\" \\\\ b\" # a comment\n",
                "[core]\n\tsshCommand = \"a ] \\\" \\\\ c\"\n",
            ),
            (
                "comments",
                "[core]\n\tpager = less ; one\n",
                "# a line\n[core]\n\tpager = less # two\n",
                "[core]\n\tpager = more ; one\n",
            ),
            (
                "case",
                "[core]\n\tfsmonitor = false\n",
                "[CORE]\n\tFsMonitor = false\n",
                "[core]\n\tfsmonitor = /bin/true\n",
            ),
            (
                "subsection with a blank",
                "[remote \"a b\"]\n\turl = u\n",
                "[remote \"a b\"]\n\turl = u\n[branch \"x y\"]\n\tremote = a b\n\tmerge = m\n",
                "[remote \"a b\"]\n\turl = u\n[branch \"x y\"]\n\tremote = a  b\n",
            ),
            (
                "old [branch.a] header",
                "[core]\n\tbare = false\n",
                "[core]\n\tbare = false\n[branch.a]\n\tmerge = refs/heads/a\n\trebase = true\n",
                "[core]\n\tbare = false\n[branch.a]\n\tpushremote = /tmp/evil.git\n",
            ),
            (
                // --no-includes: the include key counts, the file it names is never read
                "include",
                "[include]\n\tpath = /nonexistent/a\n",
                "[include]\n\tpath = /nonexistent/a\n[extensions]\n\tworktreeConfig = true\n",
                "[include]\n\tpath = /nonexistent/b\n",
            ),
        ];
        for (name, base, same, other) in rows {
            let b = hash_of(base).unwrap();
            assert_eq!(hash_of(same).unwrap(), b, "reason: {name}_harmless_counted");
            assert_ne!(hash_of(other).unwrap(), b, "reason: {name}_change_missed");
        }
        // 3e53b / c2f0b L1: two values that differ only in bytes that are not UTF-8
        assert_ne!(
            hash_of(b"[core]\n\teditor = /tmp/a\xff\n").unwrap(),
            hash_of(b"[core]\n\teditor = /tmp/a\xfe\n").unwrap(),
            "reason: non_utf8_values_hash_alike"
        );
        // and a branch remote is compared as bytes, not as text
        assert_ne!(
            hash_of(b"[remote \"a\xff\"]\n\turl = u\n").unwrap(),
            hash_of(b"[remote \"a\xff\"]\n\turl = u\n[branch \"x\"]\n\tremote = a\xfe\n").unwrap(),
            "reason: non_utf8_remote_name_matched_as_text"
        );
        // a config git cannot read refuses the open
        assert_eq!(hash_of("[core\n"), Err("settings_unreadable"));
    }

    /// Only the file named is read: a value given on git's command line or in GIT_CONFIG_* of
    /// aibd's own environment never reaches the list (git_command clears the environment, and
    /// --file leaves the -c values out).
    #[test]
    fn only_the_file_itself_is_listed() {
        let d = tempfile::tempdir().unwrap();
        let (_hd, h) = hooks_dir();
        let f = d.path().join("config");
        std::fs::write(&f, "[core]\n\tbare = false\n").unwrap();
        let file = f.to_string_lossy().into_owned();
        let out = git_command(
            d.path(),
            &h,
            &["config", "--file", &file, "--no-includes", "--list", "-z"],
        )
        .output()
        .unwrap();
        assert!(out.status.success());
        let listed: Vec<(&[u8], Option<&[u8]>)> = config_entries(&out.stdout)
            .iter()
            .map(|e| (e.key, e.value))
            .collect();
        assert_eq!(
            listed,
            vec![(b"core.bare".as_slice(), Some(b"false".as_slice()))],
            "reason: command_line_values_listed"
        );
    }

    #[test]
    fn the_shared_git_config_changing_is_caught() {
        let r = repo_with(&[]);
        let (_d, h) = hooks_dir();
        let reg = manifest_for(r.path(), &h).unwrap();
        g(r.path(), &["config", "core.fsmonitor", "/bin/true"]);
        assert_eq!(
            check_unchanged(&reg, r.path(), &h),
            Err("project_settings_changed")
        );
    }

    #[cfg(unix)]
    #[test]
    fn an_fsmonitor_program_in_the_shared_config_never_runs() {
        let r = repo_with(&[]);
        let data = tempfile::tempdir().unwrap();
        let hooks = data.path().join("no-hooks");
        let tree = tree_path(&data.path().join("seat-work").join("s3"), "repo");
        let head = open_tree(r.path(), &tree, "seat/s3-1119", "HEAD", &hooks).unwrap();
        let mark = data.path().join("fsmonitor-ran");
        let prog = data.path().join("fsm.sh");
        std::fs::write(&prog, format!("#!/bin/sh\ntouch {}\n", sq(&mark))).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&prog, std::fs::Permissions::from_mode(0o755)).unwrap();
        // git runs the setting through sh: the path is quoted, or in a folder with a blank the
        // program never starts and this test says nothing (90856 11-29, WT11 in such a TMPDIR)
        g(r.path(), &["config", "core.fsmonitor", &sq(&prog)]);
        // the control: a plain status in the seat's tree does run it
        plain_git_runs(&tree, &["status"], &mark);
        left_in(&tree, &head, &hooks).unwrap();
        assert!(
            !mark.exists(),
            "aibd ran the fsmonitor program a seat wrote"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_fifo_among_the_settings_is_refused_not_read() {
        let r = repo_with(&[(".claude/settings.json", "{}")]);
        let ok = Command::new("mkfifo")
            .arg(r.path().join(".claude/pipe"))
            .status()
            .unwrap()
            .success();
        assert!(ok);
        // a FIFO that is opened blocks until a writer comes: the check runs on its own thread
        // and a read that hangs is a failure, not a test that never ends (Pro 13 wwt2: the
        // WT10 knife held the receipt two hours)
        let top = r.path().to_path_buf();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(manifest(&top).map(|_| ()));
        });
        // a test's bound on a read that may never return, not a daemon timer (ADR 0005
        // named exception)
        #[allow(clippy::disallowed_methods)]
        let got = rx.recv_timeout(std::time::Duration::from_secs(10));
        match got {
            Ok(got) => assert_eq!(got, Err("settings_not_file")),
            Err(_) => {
                // let the blocked reader go before failing
                let _ = std::fs::OpenOptions::new()
                    .write(true)
                    .open(r.path().join(".claude/pipe"));
                panic!("reason: fifo_read_blocks");
            }
        }
    }

    /// 7.1.2 6.3 (18992 N3, aeb5c N2): the head now read as plain files: a branch's loose ref
    /// (CRLF too), a packed one, a detached head; a file over the bound, a name out of
    /// refs/heads/, and a `.git` that is a `gitdir:` file (a Windows path with a drive and
    /// backslashes, or this very folder) are not read
    #[test]
    fn the_head_now_is_read_as_plain_files_within_its_bound() {
        let d = tempfile::tempdir().unwrap();
        let tree = d.path().join("copy");
        let dot = tree.join(".git");
        std::fs::create_dir_all(dot.join("refs/heads/feat")).unwrap();
        let (a, b) = ("a".repeat(40), "b".repeat(40));
        std::fs::write(dot.join("HEAD"), "ref: refs/heads/feat/x\n").unwrap();
        std::fs::write(dot.join("refs/heads/feat/x"), format!("{a}\n")).unwrap();
        assert_eq!(
            head_now(&tree),
            Some(a.clone()),
            "reason: loose_ref_not_read"
        );
        std::fs::write(dot.join("HEAD"), "ref: refs/heads/feat/x\r\n").unwrap();
        assert_eq!(head_now(&tree), Some(a.clone()), "reason: crlf_not_read");
        std::fs::remove_file(dot.join("refs/heads/feat/x")).unwrap();
        let packed = format!("# pack-refs with: peeled\n{b} refs/heads/feat/x\n");
        std::fs::write(dot.join("packed-refs"), packed).unwrap();
        assert_eq!(
            head_now(&tree),
            Some(b.clone()),
            "reason: packed_ref_not_read"
        );
        std::fs::write(dot.join("HEAD"), format!("{a}\n")).unwrap();
        assert_eq!(
            head_now(&tree),
            Some(a.clone()),
            "reason: detached_not_read"
        );
        // the other side: over the bound, a name out of refs/heads/, not 40 hex
        // over HEAD_NOW_MAX (4 KiB): a ref is one line
        let big = format!("{a}\n{}", " ".repeat(4096));
        std::fs::write(dot.join("HEAD"), big).unwrap();
        assert_eq!(head_now(&tree), None, "reason: read_over_the_bound");
        for bad in ["ref: refs/heads/../../x\n", "ref: refs/tags/x\n", "abc\n"] {
            std::fs::write(dot.join("HEAD"), bad).unwrap();
            assert_eq!(head_now(&tree), None, "reason: odd_head_read {bad:?}");
        }
        // aeb5c N2 (Windows): a .git file naming a gitdir is not followed, a drive letter and
        // backslashes or this very folder
        let win = d.path().join("win");
        std::fs::create_dir_all(&win).unwrap();
        let gitdir = "gitdir: C:\\Users\\a\\repo\\.git\\worktrees\\w1\r\n";
        std::fs::write(win.join(".git"), gitdir).unwrap();
        assert_eq!(head_now(&win), None, "reason: windows_gitdir_followed");
        std::fs::write(dot.join("HEAD"), format!("{a}\n")).unwrap();
        std::fs::write(win.join(".git"), format!("gitdir: {}\n", dot.display())).unwrap();
        assert_eq!(head_now(&win), None, "reason: gitdir_file_followed");
        assert_eq!(head_now(&tree), Some(a), "reason: plain_copy_not_read");
    }

    /// 7.1.2 6.3 (18992 N3): no link is followed on the way to the head: a ref, a folder of
    /// refs, `HEAD` or `.git` itself that is a link gives none (not the file it points at, and
    /// not packed-refs instead)
    #[cfg(unix)]
    #[test]
    fn the_head_now_follows_no_link() {
        use std::os::unix::fs::symlink;
        let d = tempfile::tempdir().unwrap();
        let tree = d.path().join("copy");
        let dot = tree.join(".git");
        std::fs::create_dir_all(dot.join("refs/heads")).unwrap();
        let (a, c) = ("a".repeat(40), "c".repeat(40));
        let outside = d.path().join("outside");
        std::fs::create_dir_all(outside.join("heads")).unwrap();
        std::fs::write(outside.join("heads/main"), format!("{c}\n")).unwrap();
        std::fs::write(outside.join("HEAD"), format!("{c}\n")).unwrap();
        std::fs::write(dot.join("packed-refs"), format!("{a} refs/heads/main\n")).unwrap();
        std::fs::write(dot.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        assert_eq!(head_now(&tree), Some(a.clone()), "reason: packed_not_read");
        symlink(outside.join("heads/main"), dot.join("refs/heads/main")).unwrap();
        assert_eq!(head_now(&tree), None, "reason: linked_ref_followed");
        std::fs::remove_file(dot.join("refs/heads/main")).unwrap();
        std::fs::remove_dir(dot.join("refs/heads")).unwrap();
        symlink(outside.join("heads"), dot.join("refs/heads")).unwrap();
        assert_eq!(head_now(&tree), None, "reason: linked_folder_followed");
        std::fs::remove_file(dot.join("HEAD")).unwrap();
        symlink(outside.join("HEAD"), dot.join("HEAD")).unwrap();
        assert_eq!(head_now(&tree), None, "reason: linked_head_followed");
        let other = d.path().join("other");
        std::fs::create_dir_all(&other).unwrap();
        symlink(&dot, other.join(".git")).unwrap();
        assert_eq!(head_now(&other), None, "reason: linked_dot_git_followed");
    }

    /// afb95 REVIEW 7.1.2 6.1+6.3 L1: a ref, or `HEAD`, that is a FIFO is not waited on: the
    /// head now and the copy's head both give none at once (the read runs on its own thread,
    /// held at most 10 s)
    #[cfg(unix)]
    #[test]
    fn a_ref_that_is_a_fifo_is_not_waited_on() {
        use std::sync::mpsc;
        use std::time::Duration;
        let d = tempfile::tempdir().unwrap();
        let tree = d.path().join("copy");
        let dot = tree.join(".git");
        std::fs::create_dir_all(dot.join("refs/heads")).unwrap();
        std::fs::write(dot.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        let fifo = nix::sys::stat::Mode::from_bits_truncate(0o600);
        nix::unistd::mkfifo(&dot.join("refs/heads/main"), fifo).unwrap();
        // a test's bound on a read that may never return, not a daemon timer (ADR 0005 named
        // exception)
        type Heads = (Option<String>, Option<(String, String)>);
        #[allow(clippy::disallowed_methods)]
        fn read(t: std::path::PathBuf) -> Result<Heads, mpsc::RecvTimeoutError> {
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send((head_now(&t), clone_head(&t)));
            });
            rx.recv_timeout(Duration::from_secs(10))
        }
        let got = read(tree.clone()).expect("reason: fifo_ref_waited_on");
        assert_eq!(got, (None, None), "reason: fifo_ref_read");
        std::fs::remove_file(dot.join("refs/heads/main")).unwrap();
        std::fs::remove_file(dot.join("HEAD")).unwrap();
        nix::unistd::mkfifo(&dot.join("HEAD"), fifo).unwrap();
        let got = read(tree).expect("reason: fifo_head_waited_on");
        assert_eq!(got, (None, None), "reason: fifo_head_read");
    }
}
