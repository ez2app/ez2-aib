//! Skill 分頁 (Andy 11-27 22:0x「對於 SKILL 要多一個 新增,然後每一個skill 要能
//! 編輯/啟用/關閉/刪除」; DESIGN-skill-manage-ebab8-1127 r1, 3e53b PRE-READ-skill-manage r1):
//! the built-in page in this pairing lists the skills and reads one; writing one, turning one
//! on or off for Claude and moving one to the bin each take the owner's fingerprint.
//!
//! - `{"type":"skill_list"}` → `{state:"ok", skills:[{name, description, in_source,
//!   enabled_for, kind, sha256}], note}`, or `{state:"no_folder"}`. `kind` is `linked` (Claude
//!   reads it through aibd's link), `local` (an old copy in Claude's folder, not a link),
//!   `source_only` (off) or `other` (something aibd did not make).
//! - `{"type":"skill_read","name"}` → `{name, text, sha256, from}` (at most [`MAX_TEXT`]).
//! - `{"type":"skill_save","name","text","base_sha"?}` → the ask. aibd keeps the name, the
//!   text's bytes and their SHA-256 under the ticket it hands back with `sha8`;
//!   `{"type":"skill_save","ticket"}` then writes the kept text, never one the page sends again
//!   (3e53b r1 1b). A folder that has a `SKILL.md` needs `base_sha`, its SHA-256 now (r1 §3).
//! - `{"type":"skill_toggle","name","provider":"claude","on","ticket"?}`: on makes the link,
//!   off takes away only aibd's own link (a link to this very folder); turning off needs the
//!   fingerprint too (r1 1d).
//! - `{"type":"skill_delete","name","ticket"?}`: the folder is moved to the bin and aibd's link
//!   taken away; nothing is deleted.
//!
//! The window says what is done, the name and the first 8 of the text's SHA-256; the page shows
//! the same 8 (`sha8` in the answer). Toggle and delete bind the text's SHA-256 at the ask too,
//! so a text changed before the press is a different request and the ticket does not fit.
//!
//! The source is `<home>/.agents/skills/<name>/SKILL.md`, a git repo the seats share: aibd runs
//! no git on it (3e53b M1: its `.git/config` can name programs git would run) and commits
//! nothing ([`NOTE`]). Claude reads `<home>/.claude/skills/<name>`: a symlink on macOS, a
//! junction on Windows ([`aib_sys::winlink`]). Neither root may itself be a link. The bin is
//! outside the repo, `<home>/.agents/.skills-trash/<name>-<UTC>` (r1 §5: a bin inside it would
//! be pushed by the next `git add -A`). Home is `AIBD_SEAT_HOME` inside a preview only, else
//! `HOME` (macOS) or the Profile known folder (Windows, asked of the OS).
//!
//! Names, descriptions and texts are words anybody of this account can write: the page shows
//! them as plain text (r1 §2), and aibd puts only a checked name in the window.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::api::AppState;
use crate::owner_ok::{Ask, Asked};

pub const LIST: &str = "skill_list";
pub const READ: &str = "skill_read";
pub const SAVE: &str = "skill_save";
pub const TOGGLE: &str = "skill_toggle";
pub const DELETE: &str = "skill_delete";
/// A skill's versions (DECISION-itemcard §八; [`crate::item_versions`]).
pub const VERSIONS: &str = "skill_versions";
pub const VERSION_READ: &str = "skill_version_read";
pub const VERSION_REVERT: &str = "skill_version_revert";
pub const VERSION_DELETE: &str = "skill_version_delete";
/// The page's 「有新版」 button: a skill turned on is given to new seats as this content
/// (Andy 12-16 「甲」; [`crate::seat_plugins::accept`]). No fingerprint, the built-in page only.
pub const ACCEPT: &str = "skill_accept";
/// The operations the owner approves.
pub const OP_SAVE: &str = "skill.save";
pub const OP_TOGGLE: &str = "skill.toggle";
pub const OP_DELETE: &str = "skill.delete";
pub const OP_REVERT: &str = "skill.revert";
pub const OP_VERSION_DELETE: &str = "skill.version_delete";
/// The most of a `SKILL.md` read or written.
pub const MAX_TEXT: usize = 256 * 1024;
/// The most skills listed.
pub const MAX_SKILLS: usize = 500;
/// The most of a description listed (characters).
pub const MAX_DESCRIPTION: usize = 300;
/// The most a description may be (characters): it is read at the start of every seat's every
/// conversation (3e53b OPINION-itemcard M / GS37).
pub const MAX_DESCRIPTION_TEXT: usize = 1024;
/// The most texts kept for a fingerprint at once (oldest dropped).
pub const MAX_KEPT: usize = 16;
/// The one provider with a skills folder aibd links today (DESIGN: others when they have one).
pub const PROVIDER: &str = "claude";
/// What the page says after a write (3e53b M1: aibd does not look at the repo's state).
pub const NOTE: &str = "改動不會自動推上共用倉";
const FILE: &str = "SKILL.md";

type Fail = (StatusCode, &'static str);

/// The folders one request works in.
#[derive(Debug, Clone)]
pub struct Roots {
    /// `<home>/.agents/skills`, canonical.
    pub source: PathBuf,
    /// `<home>/.claude/skills` (may not exist yet).
    pub claude: PathBuf,
    /// `<home>/.agents/.skills-trash` (may not exist yet).
    pub bin: PathBuf,
    /// `<home>/.ez2-aib/state/item-versions/skill` (may not exist yet; [`crate::item_versions`]).
    pub versions: PathBuf,
    /// `<home>/.ez2-aib/state/item-icons`: the owner's yes to each skill's own icon
    /// ([`crate::item_icons`]).
    pub icons: PathBuf,
}

/// A skill name: `[a-z0-9][a-z0-9-]{0,63}`, not ending in `-`, not a name Windows keeps.
pub fn name_ok(n: &str) -> bool {
    let b = n.as_bytes();
    (1..=64).contains(&b.len())
        && b[0] != b'-'
        && !n.ends_with('-')
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
        && !reserved_name(n)
}

/// A name Windows keeps for a device, with or without an extension, in any case (refused on
/// both platforms, so a skill made on the Mac can be used on Windows).
pub fn reserved_name(n: &str) -> bool {
    let stem = n.split('.').next().unwrap_or(n).to_ascii_lowercase();
    let numbered = stem.len() == 4
        && (stem.starts_with("com") || stem.starts_with("lpt"))
        && matches!(stem.as_bytes()[3], b'1'..=b'9');
    numbered || matches!(stem.as_str(), "con" | "prn" | "aux" | "nul")
}

/// A text that may be written as `<name>/SKILL.md`: at most [`MAX_TEXT`], no NUL, starting
/// `---\nname: <name>\n` (a `\r\n` read as `\n`).
pub fn text_ok(name: &str, text: &str) -> Result<(), &'static str> {
    if text.len() > MAX_TEXT {
        return Err("too_big");
    }
    if text.contains('\0') {
        return Err("text");
    }
    let n = text.replace("\r\n", "\n");
    if !n.starts_with(&format!("---\nname: {name}\n")) {
        return Err("front_matter");
    }
    if !front_matter_ok(&n) {
        return Err("front_matter");
    }
    // 3e53b PRE-READ-item-card M1 M6: a pasted text is held to the same rules as one read in
    checked(name, &n).map(|_| ()).map_err(|r| r.word())
}

/// The top-level keys a `SKILL.md` front matter may have (3e53b PRE-READ-item-card M1). Any
/// other (`allowed-tools`: tools the AI may use without asking; `hooks`: commands run around
/// it; `model`, `context`, `agent`, …) makes aibd refuse the skill: writing it, turning it on.
pub const FRONT_KEYS: [&str; 4] = ["name", "description", "license", "metadata"];
/// The most `metadata:` lines read.
pub const MAX_METADATA: usize = 64;

/// What the front matter says besides the name and description.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Front {
    pub license: Option<String>,
    /// `metadata:` as `key ⇒ value`, one indented line each.
    pub metadata: std::collections::BTreeMap<String, String>,
}

/// Why a skill's text is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// A top-level key outside [`FRONT_KEYS`] (its name, cut to plain characters).
    Key(String),
    /// A line that is not of the plain shape this reader takes.
    Shape,
    /// A card word that is not shown text (`aib_plugin::card`).
    Card,
    /// A character people do not see and the AI reads (M6, [`is_invisible`]).
    Invisible,
    /// A description longer than [`MAX_DESCRIPTION_TEXT`].
    DescriptionTooLong,
}

impl Refused {
    pub fn word(&self) -> &'static str {
        match self {
            Refused::Key(_) => "front_matter_key",
            Refused::Shape => "front_matter",
            Refused::Card => "card",
            Refused::Invisible => "invisible",
            Refused::DescriptionTooLong => "description_too_long",
        }
    }

    /// The word and what it is about, as the list shows it (`front_matter_key:allowed-tools`).
    pub fn detail(&self) -> String {
        match self {
            Refused::Key(k) => format!("front_matter_key:{k}"),
            _ => self.word().to_owned(),
        }
    }
}

/// A key's name as it may be shown: `a-z A-Z 0-9 _ -`, at most 32, else `other`.
fn key_shown(k: &str) -> String {
    let plain = !k.is_empty()
        && k.len() <= 32
        && k.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if plain {
        k.to_owned()
    } else {
        "other".to_owned()
    }
}

/// A one-line YAML value as written: `"…"` / `'…'` unquoted, a plain one only when YAML reads
/// it as the same text (the rule [`front_matter_ok`] holds a description to).
fn scalar(v: &str) -> Option<String> {
    let v = v.trim();
    for q in ['"', '\''] {
        if v.starts_with(q) {
            let inner = v.strip_prefix(q)?.strip_suffix(q)?;
            return (!inner.contains(q) && !inner.contains('\\')).then(|| inner.to_owned());
        }
    }
    let bad_start = v
        .chars()
        .next()
        .is_none_or(|c| "[]{}*&!%@`,#?:|>-'\"".contains(c));
    (!bad_start && !v.contains(": ") && !v.contains(" #") && !v.ends_with(':'))
        .then(|| v.to_owned())
}

/// The front matter of `n` (`\n` line ends) read line by line: a top-level line is `key:` with
/// the key in [`FRONT_KEYS`] and each at most once; an indented line belongs to `description`
/// (a block) or to `metadata` (`  key: value`, two spaces, one line); blank lines and `#`
/// comments are passed over. Nothing of YAML beyond that is taken (no anchors, no flow maps,
/// no quoted keys: a key YAML would read and this reader cannot is refused, not guessed).
pub fn front(n: &str) -> Result<Front, Refused> {
    let body = n.strip_prefix("---\n").ok_or(Refused::Shape)?;
    let end = body
        .find("\n---\n")
        .or_else(|| body.strip_suffix("\n---").map(str::len))
        .ok_or(Refused::Shape)?;
    let mut out = Front::default();
    let mut seen: Vec<&str> = Vec::new();
    let mut under = "";
    for line in body[..end].lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('\t') {
            return Err(Refused::Shape);
        }
        if line.starts_with(' ') {
            match under {
                "description" => {}
                "metadata" => {
                    let kv = line.strip_prefix("  ").ok_or(Refused::Shape)?;
                    let (k, v) = kv.split_once(':').ok_or(Refused::Shape)?;
                    let key_ok = !k.is_empty()
                        && k.len() <= 64
                        && k.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
                    if !key_ok || out.metadata.len() >= MAX_METADATA {
                        return Err(Refused::Shape);
                    }
                    let v = scalar(v).ok_or(Refused::Shape)?;
                    if out.metadata.insert(k.to_owned(), v).is_some() {
                        return Err(Refused::Shape);
                    }
                }
                _ => return Err(Refused::Shape),
            }
            continue;
        }
        let (k, v) = line.split_once(':').ok_or(Refused::Shape)?;
        let Some(key) = FRONT_KEYS.iter().copied().find(|f| *f == k) else {
            return Err(Refused::Key(key_shown(k)));
        };
        if seen.contains(&key) {
            return Err(Refused::Shape);
        }
        seen.push(key);
        under = key;
        match key {
            "license" => out.license = Some(scalar(v).ok_or(Refused::Shape)?),
            "metadata" if !v.trim().is_empty() => return Err(Refused::Shape),
            _ => {}
        }
    }
    Ok(out)
}

/// The card of the skill `name` whose text is `n` (`\n` line ends), or why it is refused.
pub fn card_of(name: &str, n: &str) -> Result<aib_plugin::card::Card, Refused> {
    let f = front(n)?;
    aib_plugin::card::of_skill(name, &description_of(n), f.license.as_deref(), &f.metadata)
        .map_err(|_| Refused::Card)
}

/// A character a person does not see and a model reads (3e53b OPINION-itemcard M6: "ASCII
/// smuggling" with tag characters, zero-width and direction controls, a BOM past the start).
pub fn is_invisible(c: char) -> bool {
    matches!(c,
        '\u{E0000}'..='\u{E007F}'
        | '\u{200B}'..='\u{200F}'
        | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{2064}'
        | '\u{2066}'..='\u{2069}'
        | '\u{FEFF}'
        // f163c REVIEW-itemcard N1: the Arabic letter mark, the Mongolian vowel separator, the
        // soft hyphen, the line and paragraph separators
        | '\u{061C}'
        | '\u{180E}'
        | '\u{00AD}'
        | '\u{2028}'
        | '\u{2029}')
}

/// How many such characters `n` has (a BOM at the very start is not counted).
pub fn invisible_count(n: &str) -> usize {
    n.strip_prefix('\u{FEFF}')
        .unwrap_or(n)
        .chars()
        .filter(|c| is_invisible(*c))
        .count()
}

/// The whole text's rules (M1 keys, M6 hidden characters, the description's length, the card's
/// words): the card, or why the skill is refused.
pub fn checked(name: &str, n: &str) -> Result<aib_plugin::card::Card, Refused> {
    if invisible_count(n) > 0 {
        return Err(Refused::Invisible);
    }
    if description_full(n).chars().count() > MAX_DESCRIPTION_TEXT {
        return Err(Refused::DescriptionTooLong);
    }
    card_of(name, n)
}

/// The most entries looked at when counting a skill's scripts.
const MAX_WALK: usize = 2000;

/// What [`walk`] counted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Walked {
    pub files: usize,
    pub scripts: usize,
    /// The SHA-256 over every file's path and sum, in path order; `None` when the folder was
    /// not read whole (more than [`MAX_WALK`] entries, a file over [`MAX_TEXT`] × 16, or one
    /// that could not be read).
    pub tree: Option<String>,
}

/// The files under `dir`: how many, how many are scripts (by their ending) or, on unix,
/// executables (DECISION-itemcard §四 2: the AI that follows the skill may run them), and the
/// folder's content sum. Links are not followed; at most [`MAX_WALK`] entries are looked at.
pub fn walk(dir: &Path) -> Walked {
    const ENDS: [&str; 8] = ["sh", "bash", "zsh", "ps1", "py", "js", "bat", "cmd"];
    let mut todo = vec![dir.to_path_buf()];
    let mut seen = 0usize;
    let mut out = Walked::default();
    let mut sums: Vec<(String, String)> = Vec::new();
    let mut whole = true;
    while let Some(d) = todo.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            whole = false;
            continue;
        };
        for e in rd.flatten() {
            seen += 1;
            if seen > MAX_WALK {
                return Walked { tree: None, ..out };
            }
            let p = e.path();
            let Ok(m) = std::fs::symlink_metadata(&p) else {
                whole = false;
                continue;
            };
            if m.is_dir() {
                todo.push(p);
                continue;
            }
            if !m.is_file() {
                whole = false;
                continue;
            }
            out.files += 1;
            let by_end = p
                .extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| ENDS.contains(&x.to_ascii_lowercase().as_str()));
            // fc7f9 IFACE-skill-import-versions §10: anything under the skill's own scripts/ is
            // one too, on both systems (Windows has no execute bit)
            let in_scripts = p
                .strip_prefix(dir)
                .ok()
                .and_then(|r| r.components().next())
                .is_some_and(|c| c.as_os_str() == "scripts");
            if by_end || in_scripts || executable(&m) {
                out.scripts += 1;
            }
            let rel = p
                .strip_prefix(dir)
                .ok()
                .and_then(|r| r.to_str())
                .map(|r| r.replace('\\', "/"));
            let small = m.len() <= (MAX_TEXT as u64) * 16;
            match (rel, small.then(|| std::fs::read(&p).ok()).flatten()) {
                (Some(r), Some(b)) => sums.push((r, sha(&b))),
                _ => whole = false,
            }
        }
    }
    if whole {
        sums.sort();
        let joined: String = sums.iter().map(|(p, h)| format!("{p}\0{h}\n")).collect();
        out.tree = Some(sha(joined.as_bytes()));
    }
    out
}

#[cfg(unix)]
fn executable(m: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    m.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn executable(_m: &std::fs::Metadata) -> bool {
    false
}

/// The front matter (`\n` line ends) closes with a `---` line and its description is one the
/// AI programs read as written (f163c REVIEW-skillpage L1: a page or any caller writing an
/// unquoted `description: a: b`, `[x`, `*x` breaks the YAML and the skill is not loaded).
pub fn front_matter_ok(n: &str) -> bool {
    let Some(body) = n.strip_prefix("---\n") else {
        return false;
    };
    let Some(end) = body
        .find("\n---\n")
        .or_else(|| body.strip_suffix("\n---").map(str::len))
    else {
        return false;
    };
    let lines: Vec<&str> = body[..end].lines().collect();
    // 3e53b REVIEW-skills4 N1: YAML takes the last of two keys, so a second `name:` would show the
    // AI another name than the folder's
    let once = |k: &str| lines.iter().filter(|l| l.starts_with(k)).count() == 1;
    if !once("name:") || !once("description:") {
        return false;
    }
    let Some(i) = lines.iter().position(|l| l.starts_with("description:")) else {
        return false;
    };
    let v = lines[i]["description:".len()..].trim();
    if v.starts_with('>') || v.starts_with('|') {
        // a block: at least one indented line under it
        return lines
            .get(i + 1)
            .is_some_and(|l| l.starts_with(' ') && !l.trim().is_empty());
    }
    let quoted = |q: char| v.len() >= 2 && v.starts_with(q) && v.ends_with(q);
    if v.starts_with('"') || v.starts_with('\'') {
        return quoted('"') || quoted('\'');
    }
    let bad_start = v
        .chars()
        .next()
        .is_none_or(|c| "[]{}*&!%@`,#?:|>-'\"".contains(c));
    !bad_start && !v.contains(": ") && !v.contains(" #") && !v.ends_with(':')
}

/// The SHA-256 of `b`, lower-case hex.
pub fn sha(b: &[u8]) -> String {
    crate::owner_ok::params_sha256(b)
}

fn sha8(full: &str) -> String {
    full.chars().take(8).collect()
}

/// `p` as a root: a folder itself (not a link to one), canonical.
pub fn plain_root(p: &Path) -> Result<PathBuf, &'static str> {
    let root_meta = std::fs::symlink_metadata(p).map_err(|_| "no_folder")?;
    if root_meta.file_type().is_symlink() {
        return Err("root_is_link");
    }
    if !root_meta.is_dir() {
        return Err("no_folder");
    }
    std::fs::canonicalize(p).map_err(|_| "no_folder")
}

/// The roots under `home`; the source must be there.
pub fn roots(home: &Path) -> Result<Roots, &'static str> {
    let source = plain_root(&home.join(".agents").join("skills"))?;
    let bin = home.join(".agents").join(".skills-trash");
    Ok(Roots {
        claude: home.join(".claude").join("skills"),
        bin,
        source,
        versions: crate::item_versions::root_of(home, aib_plugin::card::Kind::Skill),
        icons: crate::item_icons::store_of(&home.join(".ez2-aib")),
    })
}

/// This aibd's home for skills (see the module text).
pub fn home() -> Option<PathBuf> {
    // 3e53b REVIEW-skills4 N2: the handed home only inside a preview, as
    // workspace::seat_login_home; a real aibd always uses its own
    let handed = crate::preview::is_preview()
        .then(|| std::env::var_os(crate::platform::session::SEAT_HOME_ENV))
        .flatten()
        .map(PathBuf::from)
        .filter(|p| p.is_absolute());
    handed.or_else(own_home)
}

#[cfg(windows)]
fn own_home() -> Option<PathBuf> {
    aib_sys::winshortcut::profile_folder()
}

#[cfg(not(windows))]
fn own_home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

/// What is at `<claude>/<name>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    Empty,
    /// A link (symlink or junction) to this skill's own source folder: aibd's.
    Ours,
    /// A plain folder: an old copy; aibd never touches it.
    Local,
    /// Anything else (a link elsewhere, a file).
    Other,
}

/// Whether the link target `t` (read from `link`) is `want`.
fn same_place(link: &Path, t: &Path, want: &Path) -> bool {
    let t = match link.parent() {
        Some(dir) if t.is_relative() => dir.join(t),
        _ => t.to_path_buf(),
    };
    t == want || std::fs::canonicalize(&t).is_ok_and(|c| c == want)
}

/// What Claude's folder has for `name`.
pub fn entry(r: &Roots, name: &str) -> Entry {
    let link = r.claude.join(name);
    let Ok(meta) = std::fs::symlink_metadata(&link) else {
        return Entry::Empty;
    };
    if !meta.file_type().is_symlink() {
        return if meta.is_dir() {
            Entry::Local
        } else {
            Entry::Other
        };
    }
    let want = r.source.join(name);
    let points_here = std::fs::read_link(&link).is_ok_and(|t| same_place(&link, &t, &want));
    if points_here {
        Entry::Ours
    } else {
        Entry::Other
    }
}

/// Make `link` point at the folder `target`: a symlink on unix.
#[cfg(unix)]
pub fn make_link(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

/// Make `link` point at the folder `target`: a junction on Windows (no privilege needed).
#[cfg(windows)]
pub fn make_link(target: &Path, link: &Path) -> std::io::Result<()> {
    aib_sys::winlink::junction(link, target)
}

/// Take away a link [`entry`] called [`Entry::Ours`]: only the link, never what it points at
/// (no `remove_dir_all`, 3e53b r1 §2).
#[cfg(windows)]
fn remove_link(link: &Path) -> std::io::Result<()> {
    std::fs::remove_dir(link)
}

/// Take away a link [`entry`] called [`Entry::Ours`]: only the link (a symlink is a file entry).
#[cfg(not(windows))]
fn remove_link(link: &Path) -> std::io::Result<()> {
    std::fs::remove_file(link)
}

/// The skill folder `<source>/<name>` when it is a plain folder.
pub(crate) fn source_dir(r: &Roots, name: &str) -> Result<PathBuf, Fail> {
    let d = r.source.join(name);
    match std::fs::symlink_metadata(&d) {
        Ok(m) if m.is_dir() && !m.file_type().is_symlink() => Ok(d),
        Ok(_) => Err((StatusCode::CONFLICT, "not_a_folder")),
        Err(_) => Err((StatusCode::NOT_FOUND, "no_skill")),
    }
}

/// The bytes of `<dir>/SKILL.md` when it is a plain file of at most [`MAX_TEXT`]; `None` when
/// there is none.
fn read_file(dir: &Path) -> Result<Option<Vec<u8>>, Fail> {
    let f = dir.join(FILE);
    match std::fs::symlink_metadata(&f) {
        Err(_) => Ok(None),
        Ok(m) if !m.is_file() => Err((StatusCode::CONFLICT, "not_a_file")),
        Ok(m) if m.len() > MAX_TEXT as u64 => Err((StatusCode::CONFLICT, "too_big")),
        Ok(_) => std::fs::read(&f)
            .map(Some)
            .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "read")),
    }
}

/// The current text's SHA-256 of `name`, or `none` when it has no folder or no file.
fn current_sha(r: &Roots, name: &str) -> Result<String, Fail> {
    match source_dir(r, name) {
        Ok(d) => Ok(read_file(&d)?.map_or_else(|| "none".to_owned(), |b| sha(&b))),
        Err((StatusCode::NOT_FOUND, _)) => Ok("none".to_owned()),
        Err(e) => Err(e),
    }
}

/// The description in a text's front matter, cut to [`MAX_DESCRIPTION`] characters.
pub fn description_of(text: &str) -> String {
    description_full(text)
        .chars()
        .take(MAX_DESCRIPTION)
        .collect()
}

/// The description in a text's front matter, whole (a block's lines joined by spaces).
pub fn description_full(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    let Some(body) = text.strip_prefix("---\n") else {
        return String::new();
    };
    let head = body.split("\n---").next().unwrap_or("");
    let lines: Vec<&str> = head.lines().collect();
    let Some(i) = lines.iter().position(|l| l.starts_with("description:")) else {
        return String::new();
    };
    let v = lines[i]["description:".len()..].trim();
    let out = if v.is_empty() || v.starts_with('>') || v.starts_with('|') {
        let more: Vec<&str> = lines[i + 1..]
            .iter()
            .take_while(|m| m.starts_with(' ') || m.starts_with('\t'))
            .map(|m| m.trim())
            .collect();
        more.join(" ")
    } else {
        v.trim_matches(|c| c == '"' || c == '\'').to_owned()
    };
    out
}

/// The language a list is shown in when the page names none.
pub const DEFAULT_LANG: &str = aib_plugin::card::DEFAULT_LANG;

/// `skill_list`; `lang` is the page's language for each `card`'s shown words.
pub fn list(r: &Roots, lang: &str) -> Value {
    let mut names = std::collections::BTreeSet::new();
    let mut from_source = std::collections::BTreeSet::new();
    for (root, is_source) in [(&r.source, true), (&r.claude, false)] {
        let Ok(rd) = std::fs::read_dir(root) else {
            continue;
        };
        for e in rd.flatten() {
            let Some(n) = e.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if !name_ok(&n) || names.len() >= MAX_SKILLS {
                continue;
            }
            if is_source {
                if source_dir(r, &n).is_err() {
                    continue;
                }
                from_source.insert(n.clone());
            } else if entry(r, &n) != Entry::Local {
                continue;
            }
            names.insert(n);
        }
    }
    // the owner's own ratings and tags sit next to the icons' yes list (state/picks)
    let mine = &crate::picks_page::mine_at(&r.icons.with_file_name("picks"));
    let skills: Vec<Value> = names
        .iter()
        .map(|n| {
            let in_source = from_source.contains(n);
            let e = entry(r, n);
            let dir = if in_source {
                r.source.join(n)
            } else {
                r.claude.join(n)
            };
            let text = read_file(&dir).ok().flatten();
            let kind = match e {
                Entry::Ours => "linked",
                Entry::Local => "local",
                Entry::Empty => "source_only",
                Entry::Other => "other",
            };
            let on = matches!(e, Entry::Ours | Entry::Local);
            let n_text = text
                .as_deref()
                .map(|b| String::from_utf8_lossy(b).replace("\r\n", "\n"));
            let w = walk(&dir);
            let got = n_text.as_deref().map(|t| checked(n, t));
            let wants = match &got {
                Some(Err(Refused::Key(k))) => vec![k.clone()],
                _ => Vec::new(),
            };
            let measured = aib_plugin::card::Measured {
                source: aib_plugin::card::Source::Local,
                files: w.files,
                scripts: w.scripts,
                tree: w.tree,
                invisible: n_text.as_deref().map_or(0, invisible_count),
                wants,
            };
            let (card, refused) = match got {
                Some(Ok(c)) => (c, None),
                got => {
                    let why = match got {
                        Some(Err(w)) => w.detail(),
                        _ => "no_text".to_owned(),
                    };
                    let bare = aib_plugin::card::of_skill(n, "", None, &Default::default());
                    match bare {
                        Ok(c) => (c, Some(why)),
                        Err(_) => return json!({"name": n, "kind": "other"}),
                    }
                }
            };
            let mut card = card.to_json(lang, &measured, refused.as_deref());
            // Andy 09:3x: its own icon.svg only once the owner said yes (item_icons)
            if in_source {
                let item = crate::item_icons::Item {
                    kind: aib_plugin::card::Kind::Skill,
                    source: "local",
                    id: n.clone(),
                };
                crate::item_icons::add_to_card(&mut card, &r.icons, &item, &dir);
            }
            // IFACE-github-picks-data r1 §1: the owner's own rating and tags
            crate::picks_page::add_mine(&mut card, mine);
            json!({
                "card": card,
                "name": n,
                "description": text.as_deref().map(|b| description_of(&String::from_utf8_lossy(b))),
                "in_source": in_source,
                "enabled_for": if on { vec![PROVIDER] } else { vec![] },
                "kind": kind,
                "sha256": text.as_deref().map(sha),
            })
        })
        .collect();
    json!({"state": "ok", "skills": skills, "note": NOTE})
}

/// `skill_read`: the source's text, or an old copy's when the source has none.
pub fn read(r: &Roots, body: &Value) -> Result<Value, Fail> {
    let name = checked_name(body)?;
    let (dir, from) = skill_dir(r, name)?;
    let b = read_file(&dir)?.ok_or((StatusCode::NOT_FOUND, "no_skill"))?;
    let text = String::from_utf8(b).map_err(|_| (StatusCode::CONFLICT, "text"))?;
    Ok(json!({"name": name, "sha256": sha(text.as_bytes()), "text": text, "from": from}))
}

/// Andy 12-16 「甲」 (9ad07): what the owner saved is approved; turned on with the content shown
/// (`sha`), that content is, only while it still is that SHA.
fn approve_after(data: &Path, r: &Roots, body: &Value, done: &Result<Done, Fail>) {
    match done {
        Ok(Done::Saved { name, .. }) => {
            crate::seat_plugins::approve_saved(data, r, name);
        }
        Ok(Done::Toggled { name, on: true, .. }) => {
            if let Some(c) = body["sha"].as_str() {
                if crate::seat_plugins::accept(data, r, name, c).is_err() {
                    tracing::warn!(skill = %name, "skill turned on, its content not approved");
                }
            }
        }
        _ => {}
    }
}

/// A tree SHA as the page sends it: 64 lowercase hex.
fn sha_ok(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// A skill's folder and where it is (`source` / `local`).
fn skill_dir(r: &Roots, name: &str) -> Result<(PathBuf, &'static str), Fail> {
    match source_dir(r, name) {
        Ok(d) => Ok((d, "source")),
        Err((StatusCode::NOT_FOUND, _)) if entry(r, name) == Entry::Local => {
            Ok((r.claude.join(name), "local"))
        }
        Err(e) => Err(e),
    }
}

/// Each file of a skill: its path, SHA-256 and size (b58db 12-16: the page lists what is added,
/// gone or changed before the 「有新版」 button).
fn file_rows(files: &crate::seat_plugins::Files) -> Vec<Value> {
    files
        .iter()
        .map(|(p, b)| json!({"path": p, "sha256": sha(b), "size": b.len()}))
        .collect()
}

/// `skill_read`; with `approved: true` the copy Andy approved (Andy 12-16 「甲」): its SKILL.md
/// as `text` (null with `too_big` over [`MAX_TEXT`]), its tree SHA and when, `from: "approved"`;
/// with `files: true` (either) every file's path, SHA and size too.
fn read_more(r: &Roots, data: &Path, body: &Value) -> Result<Value, Fail> {
    let name = checked_name(body)?;
    let rows = body["files"] == true;
    if body["approved"] == true {
        let (a, files) = crate::seat_plugins::approved_files(data, name)
            .ok_or((StatusCode::NOT_FOUND, "not_approved"))?;
        let md = files
            .get("SKILL.md")
            .ok_or((StatusCode::NOT_FOUND, "no_skill"))?;
        let big = md.len() > MAX_TEXT;
        let text = (!big).then(|| String::from_utf8(md.clone()).ok()).flatten();
        let mut v = json!({
            "name": name,
            "sha256": sha(md),
            "text": text,
            "too_big": big,
            "from": "approved",
            "tree": a.sha,
            "at": a.at,
        });
        if rows {
            v["files"] = json!(file_rows(&files));
        }
        return Ok(v);
    }
    let mut v = read(r, body)?;
    if rows {
        let (dir, _) = skill_dir(r, name)?;
        v["files"] = json!(crate::seat_plugins::read_tree(&dir).map(|f| file_rows(&f)));
    }
    Ok(v)
}

fn checked_name(body: &Value) -> Result<&str, Fail> {
    body["name"]
        .as_str()
        .filter(|n| name_ok(n))
        .ok_or((StatusCode::BAD_REQUEST, "name"))
}

/// A text waiting for its fingerprint.
#[derive(Debug, Clone)]
pub struct Kept {
    pub by: String,
    pub name: String,
    pub text: Vec<u8>,
    pub sha256: String,
    pub base: Option<String>,
    /// For a revert: the version whose bytes these are.
    pub v: Option<u64>,
    pub at: Instant,
}

/// Texts waiting for their fingerprint, by ticket (memory only; never a file).
static KEPT: Mutex<Vec<(String, Kept)>> = Mutex::new(Vec::new());

fn kept() -> &'static Mutex<Vec<(String, Kept)>> {
    &KEPT
}

fn keep(ticket: String, k: Kept) {
    let mut g = kept()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let life = std::time::Duration::from_secs(crate::owner_ok::TICKET_SECS);
    g.retain(|(_, k)| k.at.elapsed() < life);
    while g.len() >= MAX_KEPT {
        g.remove(0);
    }
    g.push((ticket, k));
}

/// The text kept under `ticket` for the page `by`, still kept.
fn kept_for(ticket: &str, by: &str) -> Option<Kept> {
    let life = std::time::Duration::from_secs(crate::owner_ok::TICKET_SECS);
    kept()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .find(|(t, k)| t == ticket && k.by == by && k.at.elapsed() < life)
        .map(|(_, k)| k.clone())
}

/// One fingerprint, one write: the kept text is gone once used.
fn drop_kept(ticket: &str) {
    kept()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .retain(|(t, _)| t != ticket);
}

/// Whether a text may be written as `name` over what is there now, given the page's `base`.
pub fn check_save(r: &Roots, name: &str, base: Option<&str>) -> Result<bool, Fail> {
    let dir = r.source.join(name);
    let now = match std::fs::symlink_metadata(&dir) {
        Err(_) => None,
        Ok(m) if !m.is_dir() || m.file_type().is_symlink() => {
            return Err((StatusCode::CONFLICT, "not_a_folder"))
        }
        Ok(_) => read_file(&dir)?,
    };
    match (now, base) {
        // a new skill, or a folder with no SKILL.md yet
        (None, None) => Ok(!dir.exists()),
        (None, Some(_)) => Err((StatusCode::CONFLICT, "changed")),
        (Some(_), None) => Err((StatusCode::CONFLICT, "base_sha_needed")),
        (Some(cur), Some(b)) if sha(&cur) == b => Ok(false),
        (Some(_), Some(_)) => Err((StatusCode::CONFLICT, "changed")),
    }
}

/// Write `text` as `<dir>/SKILL.md`: a new file beside it, then renamed over it.
fn write_file(dir: &Path, text: &[u8]) -> Result<(), Fail> {
    use std::io::Write;
    let tmp_id =
        crate::sessions::new_id("").map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "write"))?;
    let tmp = dir.join(format!(".{FILE}.{tmp_id}.tmp"));
    let wrote = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .and_then(|mut f| f.write_all(text).and_then(|()| f.sync_all()))
        .and_then(|()| std::fs::rename(&tmp, dir.join(FILE)));
    if wrote.is_err() {
        let _ = std::fs::remove_file(&tmp);
        return Err((StatusCode::INTERNAL_SERVER_ERROR, "write"));
    }
    Ok(())
}

/// What a save or a revert does besides writing (3e53b PRE-READ-item-card-git-skill r6): the
/// oldest version it drops (L13: in the ask's params, so a change before the press refuses it)
/// and whether it turns the skill off (r6 1: the text Claude was given is no longer the one
/// turned on).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct After {
    pub drop: Option<u64>,
    pub disables: bool,
}

/// [`After`] of a save or a revert of `name` now.
fn after_of(r: &Roots, name: &str) -> Result<After, Fail> {
    let i = crate::item_versions::load(&r.versions, name).map_err(|w| (StatusCode::CONFLICT, w))?;
    Ok(After {
        drop: crate::item_versions::drop_next(&i, true),
        disables: entry(r, name) == Entry::Ours,
    })
}

/// r6 1: once the text Claude reads is changed, aibd's link is taken away (turned on again by
/// the owner); whether it is still on after (an old copy that is not aibd's stays).
fn off_after_change(r: &Roots, name: &str) -> Result<bool, Fail> {
    match entry(r, name) {
        Entry::Ours => {
            let claude = plain_root(&r.claude).map_err(|w| (StatusCode::CONFLICT, w))?;
            let link = claude.join(name);
            remove_link(&link).map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "link"))?;
            Ok(false)
        }
        Entry::Local => Ok(true),
        Entry::Empty | Entry::Other => Ok(false),
    }
}

/// What a request did.
#[derive(Debug)]
pub enum Done {
    Asked {
        asked: Asked,
        /// What the page's card says on top (the window's own words come from aibd's table).
        what: &'static str,
        /// The card's warning line, the same as the window's (f163c REVIEW-skills3 N1).
        say: &'static str,
        name: String,
        sha8: String,
        /// For a revert, the version it goes from and to; for deleting a version, that one
        /// (`from_v`): the window's and card's words come from aibd (f163c REVIEW L3).
        from_v: Option<u64>,
        to_v: Option<u64>,
        after: After,
    },
    Saved {
        name: String,
        sha8: String,
        created: bool,
        /// The version it made, and the one dropped to keep ten.
        v: u64,
        dropped: Option<u64>,
        /// Still on after (r6 1: aibd's link is taken away).
        on: bool,
    },
    Reverted {
        name: String,
        sha8: String,
        v: u64,
        from_v: u64,
        dropped: Option<u64>,
        on: bool,
    },
    VersionDeleted {
        name: String,
        sha8: String,
        v: u64,
    },
    Toggled {
        name: String,
        on: bool,
        sha8: String,
    },
    Deleted {
        name: String,
        sha8: String,
        bin: String,
        claude: &'static str,
    },
    /// Nothing to do: no fingerprint asked (AUDIT-empty-finger-f163c-1128 §五 1).
    Nothing {
        name: String,
        reason: &'static str,
    },
}

const NOT_APPROVED: &str = "owner_check_not_approved";

fn save_ask(
    by: &str,
    name: &str,
    sha256: &str,
    base: Option<&str>,
    created: bool,
    after: After,
) -> Ask {
    let s8 = sha8(sha256);
    Ask {
        category: aib_approve::category::Category::Command,
        operation: OP_SAVE,
        resource: format!("技能 {name} · 內文 {s8}"),
        params: serde_json::to_vec(&json!({"name": name, "sha256": sha256, "sha8": s8,
            "base_sha": base, "new": created, "drop": after.drop, "disables": after.disables}))
        .unwrap_or_default(),
        by: by.to_owned(),
    }
}

/// `skill_save`: without a ticket, keep the text and ask; with one, write the kept text.
pub fn save(
    r: &Roots,
    body: &Value,
    by: &str,
    ask: impl FnOnce(&Ask) -> Asked,
    approved: impl FnOnce(&str, &Ask) -> bool,
) -> Result<Done, Fail> {
    if let Some(ticket) = body["ticket"].as_str() {
        let k = kept_for(ticket, by).ok_or((StatusCode::NOT_FOUND, "ticket"))?;
        let created = check_save(r, &k.name, k.base.as_deref())?;
        // L13: what it drops and whether it turns off, as the ask said
        let after = after_of(r, &k.name)?;
        let a = save_ask(by, &k.name, &k.sha256, k.base.as_deref(), created, after);
        if !approved(ticket, &a) {
            return Err((StatusCode::FORBIDDEN, NOT_APPROVED));
        }
        drop_kept(ticket);
        let dir = r.source.join(&k.name);
        if created {
            std::fs::create_dir(&dir).map_err(|e| match e.kind() {
                std::io::ErrorKind::AlreadyExists => (StatusCode::CONFLICT, "exists"),
                _ => (StatusCode::INTERNAL_SERVER_ERROR, "write"),
            })?;
        }
        let text = &k.text;
        // 3e53b REVIEW-r6 r2 L1: turned off before the text is changed, so a failure leaves it
        // off with its old text, never on with the new one
        let on = off_after_change(r, &k.name)?;
        let (v, dropped) = record(r, &k.name, &dir, text, NewFrom::Paste)?;
        write_file(&dir, text)?;
        return Ok(Done::Saved {
            name: k.name,
            sha8: sha8(&sha(text)),
            created,
            v,
            dropped,
            on,
        });
    }
    let name = checked_name(body)?;
    let text = body["text"]
        .as_str()
        .ok_or((StatusCode::BAD_REQUEST, "text"))?;
    text_ok(name, text).map_err(|w| (StatusCode::BAD_REQUEST, w))?;
    let base = body["base_sha"].as_str();
    let created = check_save(r, name, base)?;
    let full = sha(text.as_bytes());
    // AUDIT-empty-finger #1: the text is the one there now ⇒ nothing to save, nothing asked
    if base == Some(full.as_str()) {
        return Ok(Done::Nothing {
            name: name.to_owned(),
            reason: "unchanged",
        });
    }
    let after = after_of(r, name)?;
    let asked = ask(&save_ask(by, name, &full, base, created, after));
    if let Asked::Ticket(t) = &asked {
        keep(
            t.clone(),
            Kept {
                by: by.to_owned(),
                name: name.to_owned(),
                text: text.as_bytes().to_vec(),
                sha256: full.clone(),
                base: base.map(str::to_owned),
                v: None,
                at: Instant::now(),
            },
        );
    }
    Ok(Done::Asked {
        asked,
        from_v: None,
        to_v: None,
        after,
        what: if created {
            "新增技能"
        } else {
            "改寫技能"
        },
        say: "所有 AI 都會照這份指令做",
        name: name.to_owned(),
        sha8: sha8(&full),
    })
}

/// `skill_toggle` for Claude.
pub fn toggle(
    r: &Roots,
    body: &Value,
    by: &str,
    ask: impl FnOnce(&Ask) -> Asked,
    approved: impl FnOnce(&str, &Ask) -> bool,
) -> Result<Done, Fail> {
    let name = checked_name(body)?;
    if body["provider"].as_str() != Some(PROVIDER) {
        return Err((StatusCode::BAD_REQUEST, "provider"));
    }
    let on = body["on"]
        .as_bool()
        .ok_or((StatusCode::BAD_REQUEST, "on"))?;
    // 9ad07 12-16 (「甲」): turning on may name the content shown (its tree SHA), approved with
    // it when it still is; in the ask, so the fingerprint binds it
    let carry = match &body["sha"] {
        Value::Null => None,
        v => Some(
            v.as_str()
                .filter(|s| on && sha_ok(s))
                .ok_or((StatusCode::BAD_REQUEST, "bad_sha"))?,
        ),
    };
    let target = source_dir(r, name)?;
    // at the ask and again at the press (this runs on both): a text changed in between is
    // read again here
    if on {
        refuse_to_enable(&target, name)?;
    }
    // AUDIT-empty-finger #6: already on (aibd's link) or already off ⇒ nothing asked
    if body["ticket"].is_null()
        && matches!(
            (on, entry(r, name)),
            (true, Entry::Ours) | (false, Entry::Empty)
        )
    {
        return Ok(Done::Nothing {
            name: name.to_owned(),
            reason: "already",
        });
    }
    let full = current_sha(r, name)?;
    let s8 = sha8(&full);
    let words = if on { "啟用" } else { "關閉" };
    let mut params = json!({"name": name, "provider": PROVIDER, "on": on,
        "sha256": full, "sha8": s8});
    let mut resource = format!("技能 {name} · {words} · 內文 {s8}");
    if let Some(c) = carry {
        params["carry_sha"] = json!(c);
        resource.push_str(&format!(" · 帶進席 {}", &c[..12]));
    }
    let a = Ask {
        category: aib_approve::category::Category::Command,
        operation: OP_TOGGLE,
        resource,
        params: serde_json::to_vec(&params).unwrap_or_default(),
        by: by.to_owned(),
    };
    let Some(ticket) = body["ticket"].as_str() else {
        return Ok(Done::Asked {
            asked: ask(&a),
            from_v: None,
            to_v: None,
            after: After::default(),
            what: if on { "啟用技能" } else { "關閉技能" },
            say: if on {
                "Claude 會照這份指令做"
            } else {
                "Claude 不再讀它(守門的技能關掉,它守的事也一起停)"
            },
            name: name.to_owned(),
            sha8: s8,
        });
    };
    if !approved(ticket, &a) {
        return Err((StatusCode::FORBIDDEN, NOT_APPROVED));
    }
    match (on, entry(r, name)) {
        (true, Entry::Ours) | (false, Entry::Empty) => {}
        (true, Entry::Empty) => {
            if !r.claude.exists() {
                std::fs::create_dir_all(&r.claude)
                    .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "link"))?;
            }
            let claude = plain_root(&r.claude).map_err(|w| (StatusCode::CONFLICT, w))?;
            make_link(&target, &claude.join(name))
                .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "link"))?;
        }
        (true, Entry::Local) | (false, Entry::Local) => {
            return Err((StatusCode::CONFLICT, "local_copy"))
        }
        (true, Entry::Other) => return Err((StatusCode::CONFLICT, "exists")),
        (false, Entry::Other) => return Err((StatusCode::CONFLICT, "not_ours")),
        (false, Entry::Ours) => {
            // 3e53b REVIEW-skills4 N2: Claude's folder is a plain root here too
            let claude = plain_root(&r.claude).map_err(|w| (StatusCode::CONFLICT, w))?;
            remove_link(&claude.join(name))
                .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "link"))?;
        }
    }
    Ok(Done::Toggled {
        name: name.to_owned(),
        on,
        sha8: s8,
    })
}

/// A skill is turned on only when its text has a front matter aibd takes (M1: it would give the
/// AI tools or hooks the owner did not see); turning off and the bin stay open to any.
pub(crate) fn refuse_to_enable(dir: &Path, name: &str) -> Result<(), Fail> {
    let b = read_file(dir)?.ok_or((StatusCode::NOT_FOUND, "no_skill"))?;
    let n = String::from_utf8_lossy(&b).replace("\r\n", "\n");
    checked(name, &n)
        .map(|_| ())
        .map_err(|w| (StatusCode::CONFLICT, w.word()))
}

/// The bin folder's name for `name` now: `<name>-<UTC>` (`-2` … when that second has one).
fn bin_name(r: &Roots, name: &str) -> Option<String> {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let at: String = crate::sessions::rfc3339_of_unix(i64::try_from(secs).unwrap_or(0))
        .chars()
        .filter(|c| c.is_ascii_digit() || matches!(c, 'T' | 'Z'))
        .collect();
    (1..10)
        .map(|i| {
            if i == 1 {
                format!("{name}-{at}")
            } else {
                format!("{name}-{at}-{i}")
            }
        })
        .find(|n| std::fs::symlink_metadata(r.bin.join(n)).is_err())
}

/// `skill_delete`: the folder to the bin (a rename, never a copy and delete), then aibd's link.
pub fn delete(
    r: &Roots,
    body: &Value,
    by: &str,
    ask: impl FnOnce(&Ask) -> Asked,
    approved: impl FnOnce(&str, &Ask) -> bool,
) -> Result<Done, Fail> {
    let name = checked_name(body)?;
    let dir = source_dir(r, name)?;
    let full = current_sha(r, name)?;
    let s8 = sha8(&full);
    let a = Ask {
        category: aib_approve::category::Category::DeleteData,
        operation: OP_DELETE,
        resource: format!("技能 {name} · 內文 {s8}"),
        params: serde_json::to_vec(&json!({"name": name, "sha256": full, "sha8": s8,
            "versions": crate::item_versions::count(&r.versions, name)}))
        .unwrap_or_default(),
        by: by.to_owned(),
    };
    let Some(ticket) = body["ticket"].as_str() else {
        return Ok(Done::Asked {
            asked: ask(&a),
            from_v: None,
            to_v: None,
            after: After::default(),
            what: "刪除技能",
            say: "搬到垃圾桶、拿掉 Claude 的連結",
            name: name.to_owned(),
            sha8: s8,
        });
    };
    if !approved(ticket, &a) {
        return Err((StatusCode::FORBIDDEN, NOT_APPROVED));
    }
    let was = entry(r, name);
    if std::fs::symlink_metadata(&r.bin).is_err() {
        std::fs::create_dir(&r.bin).map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "bin"))?;
    }
    let bin = plain_root(&r.bin).map_err(|w| (StatusCode::CONFLICT, w))?;
    let to = bin_name(r, name).ok_or((StatusCode::CONFLICT, "bin"))?;
    std::fs::rename(&dir, bin.join(&to)).map_err(|_| (StatusCode::CONFLICT, "bin_move"))?;
    // SV12: its versions go to the bin beside it (a version left behind would come back with a
    // new skill of the same name)
    crate::item_versions::move_all(&r.versions, name, &bin.join(format!("{to}.versions")))
        .map_err(|w| (StatusCode::CONFLICT, w))?;
    let claude = match was {
        // 3e53b REVIEW-skills4 N2: through a plain Claude root only
        Entry::Ours => match plain_root(&r.claude).map(|c| remove_link(&c.join(name))) {
            Ok(Ok(())) => "removed",
            _ => "link_left",
        },
        Entry::Local => "local_copy",
        Entry::Other => "not_ours",
        Entry::Empty => "none",
    };
    Ok(Done::Deleted {
        name: name.to_owned(),
        sha8: s8,
        bin: to,
        claude,
    })
}

/// What a new version comes from.
enum NewFrom {
    Paste,
    Revert(u64),
}

/// Keeps `text` as `name`'s next version before it is written to `dir` (DECISION §八): the
/// text there now is kept first as a `found` version when there are none yet, so the first
/// edit can be undone. Taken after the owner's fingerprint (save, revert), so it is confirmed.
fn record(
    r: &Roots,
    name: &str,
    dir: &Path,
    text: &[u8],
    from: NewFrom,
) -> Result<(u64, Option<u64>), Fail> {
    use crate::item_versions as sv;
    let busy = |w: &'static str| (StatusCode::CONFLICT, w);
    let i = sv::load(&r.versions, name).map_err(busy)?;
    sv::room_for(&r.versions, name, text.len()).map_err(busy)?;
    let at = sv::now();
    if i.versions.is_empty() {
        if let Some(was) = read_file(dir).ok().flatten() {
            let found = sv::New {
                bytes: &was,
                source: sv::FROM_FOUND,
                from_v: None,
                confirmed: false,
                author_version: author_version(name, &was),
                at,
            };
            sv::add(&r.versions, name, &found).map_err(busy)?;
        }
    }
    let (source, from_v) = match from {
        NewFrom::Paste => (sv::FROM_PASTE, None),
        NewFrom::Revert(v) => (sv::FROM_REVERT, Some(v)),
    };
    let new = sv::New {
        bytes: text,
        source,
        from_v,
        confirmed: true,
        author_version: author_version(name, text),
        at,
    };
    sv::add(&r.versions, name, &new).map_err(busy)
}

/// The maker's version word in a text (`metadata: version:`).
fn author_version(name: &str, b: &[u8]) -> Option<String> {
    let n = String::from_utf8_lossy(b).replace("\r\n", "\n");
    card_of(name, &n).ok().and_then(|c| c.version)
}

/// `skill_versions`: newest first. `external` = the text in the folder is not the current
/// version (changed from outside aibd: shown, never kept as a version, SV10).
pub fn versions(r: &Roots, body: &Value) -> Result<Value, Fail> {
    use crate::item_versions as sv;
    let name = checked_name(body)?;
    let i = sv::load(&r.versions, name).map_err(|w| (StatusCode::CONFLICT, w))?;
    let now = current_sha(r, name)?;
    let external = i.current_version().is_some_and(|c| c.sha256 != now);
    let list: Vec<Value> = i
        .versions
        .iter()
        .rev()
        .map(|x| {
            let mut source = json!({"type": x.source});
            if let Some(f) = x.from_v {
                source["from_v"] = json!(f);
            }
            json!({
                "v": x.v, "author_version": x.author_version, "at": x.at, "source": source,
                "hash8": sha8(&x.sha256), "add": x.add, "del": x.del, "bytes": x.bytes,
                "current": i.current == Some(x.v), "confirmed": i.confirmed == Some(x.v),
                "last_confirmed": i.confirmed == Some(x.v),
            })
        })
        .collect();
    Ok(
        // what the next save or revert drops (both are confirmed: only the new one is kept back)
        json!({"name": name, "max": sv::MAX_VERSIONS, "current": i.current,
        "external": external, "drop_next": sv::drop_next(&i, true), "versions": list}),
    )
}

fn version_of(body: &Value) -> Result<u64, Fail> {
    body["v"]
        .as_u64()
        .filter(|v| *v > 0)
        .ok_or((StatusCode::BAD_REQUEST, "v"))
}

/// `skill_version_read`: one version's text, checked against its sum (SV3).
pub fn version_read(r: &Roots, body: &Value) -> Result<Value, Fail> {
    use crate::item_versions as sv;
    let name = checked_name(body)?;
    let v = version_of(body)?;
    let i = sv::load(&r.versions, name).map_err(|w| (StatusCode::CONFLICT, w))?;
    let b = sv::read_version(&r.versions, name, &i, v).map_err(|w| (StatusCode::CONFLICT, w))?;
    let text = String::from_utf8(b).map_err(|_| (StatusCode::CONFLICT, "text"))?;
    Ok(json!({"name": name, "v": v, "hash8": sha8(&sha(text.as_bytes())), "text": text}))
}

fn revert_ask(by: &str, name: &str, v: (u64, u64), sha256: &str, cur: &str, after: After) -> Ask {
    let (v, from) = v;
    let s8 = sha8(sha256);
    Ask {
        category: aib_approve::category::Category::Command,
        operation: OP_REVERT,
        resource: format!("技能 {name} · 回退 v{from}→v{v} · 內文 {s8}"),
        params: serde_json::to_vec(&json!({"name": name, "v": v, "from_v": from,
            "sha256": sha256, "sha8": s8, "current_sha": cur, "drop": after.drop,
            "disables": after.disables}))
        .unwrap_or_default(),
        by: by.to_owned(),
    }
}

/// `skill_version_revert`: without a ticket, read the version's bytes, check them (sum, and the
/// rules a pasted text is held to), keep them and ask; with one, write the kept bytes when the
/// text there is still the one seen at the ask (SV2, SV9), as a new version.
pub fn revert(
    r: &Roots,
    body: &Value,
    by: &str,
    ask: impl FnOnce(&Ask) -> Asked,
    approved: impl FnOnce(&str, &Ask) -> bool,
) -> Result<Done, Fail> {
    use crate::item_versions as sv;
    let busy = |w: &'static str| (StatusCode::CONFLICT, w);
    if let Some(ticket) = body["ticket"].as_str() {
        let k = kept_for(ticket, by).ok_or((StatusCode::NOT_FOUND, "ticket"))?;
        let v = k.v.ok_or((StatusCode::NOT_FOUND, "ticket"))?;
        // SV5: a ticket for one version is not one for another
        if body.get("v").is_some_and(|x| x.as_u64() != Some(v)) {
            return Err((StatusCode::BAD_REQUEST, "ticket"));
        }
        let i = sv::load(&r.versions, &k.name).map_err(busy)?;
        let from = i.current.unwrap_or(0);
        let cur = k.base.clone().unwrap_or_default();
        let after = after_of(r, &k.name)?;
        let a = revert_ask(by, &k.name, (v, from), &k.sha256, &cur, after);
        if !approved(ticket, &a) {
            return Err((StatusCode::FORBIDDEN, NOT_APPROVED));
        }
        // SV9: the text there must still be the one the ask saw
        let dir = source_dir(r, &k.name)?;
        if current_sha(r, &k.name)? != cur {
            return Err((StatusCode::CONFLICT, "changed"));
        }
        drop_kept(ticket);
        // REVIEW-r6 r2 L1: off first, as in a save
        let still_on = off_after_change(r, &k.name)?;
        let (new_v, dropped) = record(r, &k.name, &dir, &k.text, NewFrom::Revert(v))?;
        write_file(&dir, &k.text)?;
        return Ok(Done::Reverted {
            name: k.name,
            sha8: sha8(&k.sha256),
            v: new_v,
            from_v: v,
            dropped,
            on: still_on,
        });
    }
    let name = checked_name(body)?;
    let v = version_of(body)?;
    source_dir(r, name)?;
    let i = sv::load(&r.versions, name).map_err(busy)?;
    if i.current == Some(v) {
        return Err((StatusCode::CONFLICT, "current"));
    }
    let b = sv::read_version(&r.versions, name, &i, v).map_err(busy)?;
    let text = String::from_utf8(b.clone()).map_err(|_| (StatusCode::CONFLICT, "text"))?;
    // an old version is held to today's rules (M1 M6)
    text_ok(name, &text).map_err(|w| (StatusCode::CONFLICT, w))?;
    let full = sha(&b);
    let cur = current_sha(r, name)?;
    let from = i.current.unwrap_or(0);
    let after = after_of(r, name)?;
    let asked = ask(&revert_ask(by, name, (v, from), &full, &cur, after));
    if let Asked::Ticket(t) = &asked {
        keep(
            t.clone(),
            Kept {
                by: by.to_owned(),
                name: name.to_owned(),
                text: b,
                sha256: full.clone(),
                base: Some(cur),
                v: Some(v),
                at: Instant::now(),
            },
        );
    }
    Ok(Done::Asked {
        asked,
        from_v: Some(from),
        to_v: Some(v),
        after,
        what: "回退技能",
        say: "所有 AI 都會照這份指令做",
        name: name.to_owned(),
        sha8: sha8(&full),
    })
}

/// `skill_version_delete`: one version taken away (never the current one, SV6).
pub fn version_delete(
    r: &Roots,
    body: &Value,
    by: &str,
    ask: impl FnOnce(&Ask) -> Asked,
    approved: impl FnOnce(&str, &Ask) -> bool,
) -> Result<Done, Fail> {
    use crate::item_versions as sv;
    let busy = |w: &'static str| (StatusCode::CONFLICT, w);
    let name = checked_name(body)?;
    let v = version_of(body)?;
    let i = sv::load(&r.versions, name).map_err(busy)?;
    if i.current == Some(v) {
        return Err((StatusCode::CONFLICT, "current_kept"));
    }
    let x = i.get(v).ok_or((StatusCode::NOT_FOUND, "no_version"))?;
    let s8 = sha8(&x.sha256);
    let a = Ask {
        category: aib_approve::category::Category::DeleteData,
        operation: OP_VERSION_DELETE,
        resource: format!("技能 {name} · 刪除版本 v{v} · 內文 {s8}"),
        params: serde_json::to_vec(&json!({"name": name, "v": v, "sha256": x.sha256, "sha8": s8}))
            .unwrap_or_default(),
        by: by.to_owned(),
    };
    let Some(ticket) = body["ticket"].as_str() else {
        return Ok(Done::Asked {
            asked: ask(&a),
            from_v: Some(v),
            to_v: None,
            after: After::default(),
            what: "刪除技能版本",
            say: "這一版刪了不能救回",
            name: name.to_owned(),
            sha8: s8,
        });
    };
    if !approved(ticket, &a) {
        return Err((StatusCode::FORBIDDEN, NOT_APPROVED));
    }
    sv::delete(&r.versions, name, v).map_err(busy)?;
    Ok(Done::VersionDeleted {
        name: name.to_owned(),
        sha8: s8,
        v,
    })
}

/// One write at a time.
fn write_lock() -> std::sync::MutexGuard<'static, ()> {
    static W: Mutex<()> = Mutex::new(());
    W.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A skills act from the built-in page `by` (the gate is in seat_input).
pub async fn page_act(st: AppState, kind: &str, body: Value, by: String) -> Response {
    let Some(home) = home() else {
        return refuse(StatusCode::NOT_FOUND, "no_folder");
    };
    let r = match roots(&home) {
        Ok(r) => r,
        Err("no_folder") if kind == LIST => {
            return Json(json!({"state": "no_folder", "skills": [], "note": NOTE})).into_response()
        }
        Err(w) => return refuse(StatusCode::CONFLICT, w),
    };
    let done = match kind {
        LIST => {
            let lang = body["lang"]
                .as_str()
                .filter(|l| aib_plugin::card::lang_ok(l))
                .unwrap_or(DEFAULT_LANG)
                .to_owned();
            let data = crate::registry::data_of(&st);
            let listed = move || {
                let mut v = list(&r, &lang);
                crate::seat_plugins::add_carry(&data, &r, &mut v);
                v
            };
            return match tokio::task::spawn_blocking(listed).await {
                Ok(v) => Json(v).into_response(),
                Err(_) => refuse(StatusCode::INTERNAL_SERVER_ERROR, "read"),
            };
        }
        ACCEPT => return accept_act(&st, r, &body).await,
        READ | VERSIONS | VERSION_READ => {
            let got = match kind {
                READ => read_more(&r, &crate::registry::data_of(&st), &body),
                VERSIONS => versions(&r, &body),
                _ => version_read(&r, &body),
            };
            return match got {
                Ok(v) => Json(v).into_response(),
                Err((s, w)) => refuse(s, w),
            };
        }
        VERSION_REVERT => {
            let _w = write_lock();
            revert(
                &r,
                &body,
                &by,
                crate::owner_ok::ask,
                crate::owner_ok::approved_for,
            )
        }
        VERSION_DELETE => {
            let _w = write_lock();
            version_delete(
                &r,
                &body,
                &by,
                crate::owner_ok::ask,
                crate::owner_ok::approved_for,
            )
        }
        // the ask is made here, not on a blocking thread: a batch of asks is collected per task
        SAVE => {
            let _w = write_lock();
            save(
                &r,
                &body,
                &by,
                crate::owner_ok::ask,
                crate::owner_ok::approved_for,
            )
        }
        TOGGLE => {
            let _w = write_lock();
            toggle(
                &r,
                &body,
                &by,
                crate::owner_ok::ask,
                crate::owner_ok::approved_for,
            )
        }
        DELETE => {
            let _w = write_lock();
            delete(
                &r,
                &body,
                &by,
                crate::owner_ok::ask,
                crate::owner_ok::approved_for,
            )
        }
        _ => Err((StatusCode::BAD_REQUEST, "type")),
    };
    approve_after(&crate::registry::data_of(&st), &r, &body, &done);
    match done {
        Ok(d) => answer(&st, d, &by).await,
        Err((_, NOT_APPROVED)) => crate::repos::not_approved(),
        Err((s, w)) => refuse(s, w),
    }
}

/// The 202 of an ask: the page's card rows (ws.js fingerAct: [{k, v, up}]; f163c N2), a
/// version's numbers and the text's 8 from aibd, not from the page's own list (f163c
/// REVIEW-itemcard L3).
fn asked_json(
    t: &str,
    what: &str,
    say: &str,
    name: &str,
    sha8: &str,
    v: (Option<u64>, Option<u64>),
    after: After,
) -> Value {
    let (from_v, to_v) = v;
    let mut shown = vec![json!({"k": "技能", "v": name})];
    match (from_v, to_v) {
        (Some(f), Some(t)) => shown.push(json!({"k": "版本", "v": format!("v{f} → v{t}")})),
        (Some(f), None) => shown.push(json!({"k": "版本", "v": format!("v{f}")})),
        _ => {}
    }
    shown.push(json!({"k": "內文", "v": sha8, "up": true}));
    shown.push(json!({"k": "", "v": say}));
    // 3e53b r6 L13 / r6 1: what cannot be undone and what it turns off, said by aibd
    if let Some(d) = after.drop {
        shown.push(json!({"k": "", "v": format!(
            "已有 {} 版：最舊的 v{d} 會刪掉，不能救回",
            crate::item_versions::MAX_VERSIONS
        )}));
    }
    if after.disables {
        shown.push(json!({"k": "", "v": "完成後會停用，要再按啟用"}));
    }
    json!({"done": false, "drop_v": after.drop, "disables": after.disables, "ticket": t, "reason": "owner_check_pending",
        "name": name, "sha8": sha8, "hash8": sha8, "words": what,
        "from_v": from_v, "to_v": to_v, "v": to_v.or(from_v), "shown": shown})
}

async fn answer(st: &AppState, d: Done, by: &str) -> Response {
    let (kind, v) = match d {
        Done::Asked {
            asked,
            what,
            say,
            name,
            sha8,
            from_v,
            to_v,
            after,
        } => {
            return match asked {
                Asked::Ticket(t) => (
                    StatusCode::ACCEPTED,
                    Json(asked_json(
                        &t,
                        what,
                        say,
                        &name,
                        &sha8,
                        (from_v, to_v),
                        after,
                    )),
                )
                    .into_response(),
                Asked::Unavailable(why) => {
                    let mut v = crate::owner_ok::refusal(why);
                    v["request_id"] = json!(crate::guard::request_id());
                    (StatusCode::FORBIDDEN, Json(v)).into_response()
                }
            };
        }
        Done::Saved {
            name,
            sha8,
            created,
            v,
            dropped,
            on,
        } => (
            "skill.saved",
            json!({"done": true, "name": name, "sha8": sha8, "created": created, "note": NOTE,
                "v": v, "dropped_v": dropped, "on": on}),
        ),
        Done::Reverted {
            name,
            sha8,
            v,
            from_v,
            dropped,
            on,
        } => (
            "skill.reverted",
            json!({"done": true, "name": name, "sha8": sha8, "v_new": v, "from_v": from_v,
                "dropped_v": dropped, "on": on, "note": NOTE}),
        ),
        Done::Nothing { name, reason } => {
            return Json(json!({"done": true, "nothing": true, "reason": reason, "name": name}))
                .into_response();
        }
        Done::VersionDeleted { name, sha8, v } => (
            "skill.version_deleted",
            json!({"done": true, "name": name, "sha8": sha8, "v": v}),
        ),
        Done::Toggled { name, on, sha8 } => (
            "skill.toggled",
            json!({"done": true, "name": name, "on": on, "provider": PROVIDER, "sha8": sha8}),
        ),
        Done::Deleted {
            name,
            sha8,
            bin,
            claude,
        } => (
            "skill.deleted",
            json!({"done": true, "name": name, "sha8": sha8, "bin": bin, "claude": claude,
                "note": NOTE}),
        ),
    };
    // names, who and the 8 only: never the text (DESIGN r1, 3e53b 其他)
    let ev = json!({"name": v["name"], "by": by, "sha8": v["sha8"], "on": v.get("on"),
        "v": v.get("v").or_else(|| v.get("v_new"))});
    crate::seats::side_event(st, "skills", kind, ev).await;
    Json(v).into_response()
}

/// `skill_accept {name, sha}`: 200 `{name, sha, at}`; 409 `skill_changed` with `now_sha` when
/// the content is no longer what the page showed; 404 `not_on`.
async fn accept_act(st: &AppState, r: Roots, body: &Value) -> Response {
    let Some(name) = body["name"]
        .as_str()
        .filter(|n| name_ok(n))
        .map(str::to_owned)
    else {
        return refuse(StatusCode::BAD_REQUEST, "name");
    };
    let Some(sha) = body["sha"]
        .as_str()
        .filter(|s| sha_ok(s))
        .map(str::to_owned)
    else {
        return refuse(StatusCode::BAD_REQUEST, "bad_sha");
    };
    let data = crate::registry::data_of(st);
    let done =
        tokio::task::spawn_blocking(move || crate::seat_plugins::accept(&data, &r, &name, &sha))
            .await;
    use crate::seat_plugins::AcceptRefused as A;
    match done {
        Ok(Ok(a)) => Json(json!({"name": body["name"], "sha": a.sha, "at": a.at})).into_response(),
        Ok(Err((A::Changed, now))) => (
            StatusCode::CONFLICT,
            Json(json!({
                "code": "conflict",
                "reason": "skill_changed",
                "now_sha": now,
                "request_id": crate::guard::request_id(),
            })),
        )
            .into_response(),
        Ok(Err((A::NotOn, _))) => refuse(StatusCode::NOT_FOUND, "not_on"),
        Ok(Err((A::Io, _))) | Err(_) => refuse(StatusCode::INTERNAL_SERVER_ERROR, "write"),
    }
}

fn refuse(status: StatusCode, reason: &str) -> Response {
    let code = match status {
        StatusCode::BAD_REQUEST => "invalid_request",
        StatusCode::NOT_FOUND => "not_found",
        StatusCode::CONFLICT => "conflict",
        StatusCode::INTERNAL_SERVER_ERROR => "internal",
        _ => "forbidden",
    };
    (
        status,
        Json(json!({"code": code, "reason": reason, "request_id": crate::guard::request_id()})),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BY: &str = "page:0011223344556677";

    fn home_with(skills: &[(&str, &str)]) -> (tempfile::TempDir, Roots) {
        let h = tempfile::tempdir().unwrap();
        let src = h.path().join(".agents").join("skills");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(src.join(".git")).unwrap();
        for (n, t) in skills {
            std::fs::create_dir(src.join(n)).unwrap();
            std::fs::write(src.join(n).join(FILE), t).unwrap();
        }
        let r = roots(h.path()).unwrap();
        (h, r)
    }

    fn text(name: &str, words: &str) -> String {
        format!("---\nname: {name}\ndescription: {words}\n---\n\n# {name}\n")
    }

    fn names_in(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    /// Asks get a fresh ticket each; the closure records the ask.
    fn asker(seen: &Mutex<Vec<Ask>>) -> impl FnOnce(&Ask) -> Asked + '_ {
        move |a: &Ask| {
            seen.lock().unwrap().push(a.clone());
            Asked::Ticket(crate::sessions::new_id("t_").unwrap())
        }
    }

    fn ticket_of(d: &Done) -> String {
        match d {
            Done::Asked {
                asked: Asked::Ticket(t),
                ..
            } => t.clone(),
            other => panic!("reason: not_asked {other:?}"),
        }
    }

    /// K3: names are `[a-z0-9][a-z0-9-]{0,63}`, no `-` at the end, never a Windows device name.
    #[test]
    fn names_are_checked_and_windows_device_names_refused() {
        let (long, too_long) = ("a".repeat(64), "a".repeat(65));
        for ok in ["a", "ez2-aib-ship", "x9", long.as_str()] {
            assert!(name_ok(ok), "reason: refused {ok}");
        }
        for bad in [
            "",
            "-a",
            "a-",
            "A",
            "a_b",
            "a.b",
            "a/b",
            "..",
            too_long.as_str(),
            "con",
            "nul",
            "prn",
            "aux",
            "com1",
            "lpt9",
        ] {
            assert!(!name_ok(bad), "reason: allowed {bad}");
        }
        assert!(reserved_name("CON.txt") && reserved_name("Lpt3") && !reserved_name("com0"));
    }

    /// The text must start with its own name's front matter; `\r\n` is read as `\n`.
    #[test]
    fn a_text_starts_with_its_own_name() {
        assert_eq!(text_ok("a", &text("a", "d")), Ok(()));
        assert_eq!(
            text_ok("a", "---\r\nname: a\r\ndescription: d\r\n---\r\n"),
            Ok(())
        );
        // f163c REVIEW-skillpage L1: a description the YAML would not read as written
        for bad in [
            "---\nname: a\n---\n",
            "---\nname: a\ndescription: d\n",
            "---\nname: a\ndescription: a: b\n---\n",
            "---\nname: a\ndescription: [x\n---\n",
            "---\nname: a\ndescription: *x\n---\n",
            "---\nname: a\ndescription: \"open\n---\n",
            "---\nname: a\ndescription: x #y\n---\n",
            "---\nname: a\ndescription:\n---\n",
            "---\nname: a\ndescription: d\nname: b\n---\n",
            "---\nname: a\ndescription: d\ndescription: e\n---\n",
        ] {
            assert_eq!(text_ok("a", bad), Err("front_matter"), "{bad:?}");
        }
        for good in [
            "---\nname: a\ndescription: \"a: b\"\n---\n",
            "---\nname: a\ndescription: 用 Rust 寫,不用 Python\n---\nbody",
            "---\nname: a\ndescription: >\n  two\n  lines\n---\n",
        ] {
            assert_eq!(text_ok("a", good), Ok(()), "{good:?}");
        }
        assert_eq!(text_ok("a", &text("b", "d")), Err("front_matter"));
        assert_eq!(text_ok("a", "---\nname: a\n\0"), Err("text"));
        let big = format!("{}{}", text("a", "d"), "x".repeat(MAX_TEXT));
        assert_eq!(text_ok("a", &big), Err("too_big"));
    }

    /// K1 (3e53b r1 1b, 1c): the fingerprint writes the text kept at the ask, never one the
    /// page sends with the ticket, and one ticket writes once.
    #[test]
    fn the_kept_text_is_written_once_and_never_the_one_sent_with_the_ticket() {
        let (_h, r) = home_with(&[]);
        let seen = Mutex::new(Vec::new());
        let a = text("new-one", "first");
        let d = save(
            &r,
            &json!({"name": "new-one", "text": a}),
            BY,
            asker(&seen),
            |_, _| panic!("reason: approved_at_ask"),
        )
        .unwrap();
        let t = ticket_of(&d);
        let asked = seen.lock().unwrap()[0].clone();
        assert_eq!(asked.operation, OP_SAVE);
        let p: Value = serde_json::from_slice(&asked.params).unwrap();
        assert_eq!(p["sha256"], sha(a.as_bytes()), "reason: content_not_bound");
        assert_eq!(p["new"], true);
        assert!(asked.resource.contains(&sha(a.as_bytes())[..8]));
        // the window's top line: what, the name, the same 8 the page shows (3e53b r1 1a)
        let top = crate::owner_ok::top_words(&asked);
        assert!(
            top.starts_with("新增技能 new-one(所有 AI 都會照這份指令做)"),
            "{top}"
        );
        assert!(top.ends_with(&sha(a.as_bytes())[..8]), "{top}");
        let other = text("new-one", "swapped after the press");
        let ok = |tk: &str, x: &Ask| tk == t && x.params == asked.params;
        let d = save(
            &r,
            &json!({"ticket": t, "text": other}),
            BY,
            |_| unreachable!(),
            ok,
        )
        .unwrap();
        assert!(matches!(d, Done::Saved { created: true, .. }), "{d:?}");
        let on_disk = std::fs::read_to_string(r.source.join("new-one").join(FILE)).unwrap();
        assert_eq!(on_disk, a, "reason: wrote_the_page_text_after_the_press");
        let again = save(
            &r,
            &json!({"ticket": t}),
            BY,
            |_| unreachable!(),
            |_, _| true,
        );
        assert_eq!(again.unwrap_err(), (StatusCode::NOT_FOUND, "ticket"));
    }

    /// Another page's ticket finds no kept text; an unapproved ticket writes nothing.
    #[test]
    fn another_page_or_no_approval_writes_nothing() {
        let (_h, r) = home_with(&[]);
        let seen = Mutex::new(Vec::new());
        let d = save(
            &r,
            &json!({"name": "s1", "text": text("s1", "d")}),
            BY,
            asker(&seen),
            |_, _| false,
        )
        .unwrap();
        let t = ticket_of(&d);
        let other = save(
            &r,
            &json!({"ticket": t}),
            "page:ffffffffffffffff",
            |_| unreachable!(),
            |_, _| true,
        );
        assert_eq!(other.unwrap_err(), (StatusCode::NOT_FOUND, "ticket"));
        let no = save(
            &r,
            &json!({"ticket": t}),
            BY,
            |_| unreachable!(),
            |_, _| false,
        );
        assert_eq!(no.unwrap_err(), (StatusCode::FORBIDDEN, NOT_APPROVED));
        assert!(
            !r.source.join("s1").exists(),
            "reason: wrote_without_approval"
        );
    }

    /// K2 (3e53b r1 §3): over a SKILL.md that is there, `base_sha` must be given and be its
    /// SHA-256 now; at the ask and again at the write.
    #[test]
    fn overwriting_needs_the_current_sha_at_the_ask_and_at_the_write() {
        let old = text("s", "old");
        let (_h, r) = home_with(&[("s", &old)]);
        let seen = Mutex::new(Vec::new());
        let new = text("s", "new");
        let blind = save(
            &r,
            &json!({"name": "s", "text": new}),
            BY,
            asker(&seen),
            |_, _| true,
        );
        assert_eq!(
            blind.unwrap_err(),
            (StatusCode::CONFLICT, "base_sha_needed")
        );
        let wrong = save(
            &r,
            &json!({"name": "s", "text": new, "base_sha": sha(b"x")}),
            BY,
            asker(&seen),
            |_, _| true,
        );
        assert_eq!(wrong.unwrap_err(), (StatusCode::CONFLICT, "changed"));
        let d = save(
            &r,
            &json!({"name": "s", "text": new, "base_sha": sha(old.as_bytes())}),
            BY,
            asker(&seen),
            |_, _| true,
        )
        .unwrap();
        let t = ticket_of(&d);
        // someone else writes it between the ask and the press
        std::fs::write(r.source.join("s").join(FILE), text("s", "theirs")).unwrap();
        let late = save(
            &r,
            &json!({"ticket": t}),
            BY,
            |_| unreachable!(),
            |_, _| true,
        );
        assert_eq!(late.unwrap_err(), (StatusCode::CONFLICT, "changed"));
        assert!(std::fs::read_to_string(r.source.join("s").join(FILE))
            .unwrap()
            .contains("theirs"));
        assert_eq!(
            check_save(&r, "s", None),
            Err((StatusCode::CONFLICT, "base_sha_needed"))
        );
    }

    /// A new skill made by someone else between the ask and the press is not written over.
    #[test]
    fn a_new_name_taken_meanwhile_is_not_written_over() {
        let (_h, r) = home_with(&[]);
        let seen = Mutex::new(Vec::new());
        let d = save(
            &r,
            &json!({"name": "n", "text": text("n", "mine")}),
            BY,
            asker(&seen),
            |_, _| true,
        )
        .unwrap();
        let t = ticket_of(&d);
        std::fs::create_dir(r.source.join("n")).unwrap();
        std::fs::write(r.source.join("n").join(FILE), "theirs").unwrap();
        let late = save(
            &r,
            &json!({"ticket": t}),
            BY,
            |_| unreachable!(),
            |_, _| true,
        );
        assert!(late.is_err(), "reason: wrote_over_a_new_skill");
        assert_eq!(
            std::fs::read_to_string(r.source.join("n").join(FILE)).unwrap(),
            "theirs"
        );
    }

    /// K4 (3e53b r1 §3): a skills root that is itself a link is refused and nothing is written
    /// where it points.
    #[cfg(unix)]
    #[test]
    fn a_root_that_is_a_link_is_refused() {
        let h = tempfile::tempdir().unwrap();
        let elsewhere = h.path().join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::fs::create_dir_all(h.path().join(".agents")).unwrap();
        std::os::unix::fs::symlink(&elsewhere, h.path().join(".agents").join("skills")).unwrap();
        assert_eq!(roots(h.path()).unwrap_err(), "root_is_link");
        assert!(names_in(&elsewhere).is_empty());
        let (_h2, r) = home_with(&[("s", &text("s", "d"))]);
        std::fs::create_dir_all(r.claude.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &r.claude).unwrap();
        let seen = Mutex::new(Vec::new());
        let d = toggle(
            &r,
            &json!({"name": "s", "provider": "claude", "on": true}),
            BY,
            asker(&seen),
            |_, _| true,
        )
        .unwrap();
        let t = ticket_of(&d);
        let on = toggle(
            &r,
            &json!({"name": "s", "provider": "claude", "on": true, "ticket": t}),
            BY,
            |_| unreachable!(),
            |_, _| true,
        );
        assert_eq!(on.unwrap_err(), (StatusCode::CONFLICT, "root_is_link"));
        assert!(
            names_in(&elsewhere).is_empty(),
            "reason: linked_through_a_root_link"
        );
    }

    fn toggled(r: &Roots, name: &str, on: bool) -> Result<Done, Fail> {
        let body = json!({"name": name, "provider": "claude", "on": on});
        let seen = Mutex::new(Vec::new());
        let d = toggle(r, &body, BY, asker(&seen), |_, _| true)?;
        if matches!(d, Done::Nothing { .. }) {
            return Ok(d);
        }
        let mut b2 = body.clone();
        b2["ticket"] = json!(ticket_of(&d));
        toggle(r, &b2, BY, |_| unreachable!(), |_, _| true)
    }

    /// On makes aibd's link (symlink / junction), Claude reads the source through it; off takes
    /// only that link away and the source stays.
    #[test]
    fn on_links_the_source_and_off_takes_only_that_link() {
        let t = text("s", "d");
        let (_h, r) = home_with(&[("s", &t)]);
        assert_eq!(entry(&r, "s"), Entry::Empty);
        toggled(&r, "s", true).unwrap();
        assert_eq!(entry(&r, "s"), Entry::Ours);
        assert_eq!(
            std::fs::read_to_string(r.claude.join("s").join(FILE)).unwrap(),
            t
        );
        toggled(&r, "s", true).unwrap();
        toggled(&r, "s", false).unwrap();
        assert_eq!(entry(&r, "s"), Entry::Empty);
        assert_eq!(
            std::fs::read_to_string(r.source.join("s").join(FILE)).unwrap(),
            t
        );
    }

    /// K7 (3e53b r1 §2): a plain folder in Claude's folder (an old copy) and a link to another
    /// folder are not aibd's: off leaves both, on does not write over them.
    #[test]
    fn an_old_copy_and_a_link_elsewhere_are_left_alone() {
        let (h, r) = home_with(&[("s", &text("s", "d")), ("t", &text("t", "d"))]);
        std::fs::create_dir_all(r.claude.join("s")).unwrap();
        std::fs::write(r.claude.join("s").join(FILE), "old copy").unwrap();
        assert_eq!(entry(&r, "s"), Entry::Local);
        assert_eq!(
            toggled(&r, "s", false).unwrap_err(),
            (StatusCode::CONFLICT, "local_copy")
        );
        assert_eq!(
            toggled(&r, "s", true).unwrap_err(),
            (StatusCode::CONFLICT, "local_copy")
        );
        assert_eq!(
            std::fs::read_to_string(r.claude.join("s").join(FILE)).unwrap(),
            "old copy"
        );
        let elsewhere = std::fs::canonicalize(h.path()).unwrap().join("elsewhere");
        std::fs::create_dir(&elsewhere).unwrap();
        std::fs::write(elsewhere.join(FILE), "theirs").unwrap();
        make_link(&elsewhere, &r.claude.join("t")).unwrap();
        assert_eq!(entry(&r, "t"), Entry::Other);
        assert_eq!(
            toggled(&r, "t", false).unwrap_err(),
            (StatusCode::CONFLICT, "not_ours")
        );
        assert_eq!(
            toggled(&r, "t", true).unwrap_err(),
            (StatusCode::CONFLICT, "exists")
        );
        assert!(
            std::fs::symlink_metadata(r.claude.join("t")).is_ok(),
            "reason: took_their_link"
        );
        assert_eq!(
            std::fs::read_to_string(elsewhere.join(FILE)).unwrap(),
            "theirs"
        );
    }

    /// Toggle and delete bind the text: a text changed after the ask is another request.
    #[test]
    fn a_text_changed_after_the_ask_does_not_fit_the_ticket() {
        let (_h, r) = home_with(&[("s", &text("s", "d"))]);
        let seen = Mutex::new(Vec::new());
        let body = json!({"name": "s", "provider": "claude", "on": true});
        let d = toggle(&r, &body, BY, asker(&seen), |_, _| true).unwrap();
        let asked = seen.lock().unwrap()[0].clone();
        let top = crate::owner_ok::top_words(&asked);
        assert!(
            top.starts_with("啟用技能 s(") && top.contains(")· 內文 "),
            "{top}"
        );
        std::fs::write(r.source.join("s").join(FILE), text("s", "changed")).unwrap();
        let mut b2 = body.clone();
        b2["ticket"] = json!(ticket_of(&d));
        let r2 = toggle(
            &r,
            &b2,
            BY,
            |_| unreachable!(),
            |_, a| a.params == asked.params,
        );
        assert_eq!(r2.unwrap_err(), (StatusCode::FORBIDDEN, NOT_APPROVED));
        assert_eq!(entry(&r, "s"), Entry::Empty);
    }

    fn deleted(r: &Roots, name: &str) -> Result<Done, Fail> {
        let seen = Mutex::new(Vec::new());
        let d = delete(r, &json!({"name": name}), BY, asker(&seen), |_, _| true)?;
        assert_eq!(
            seen.lock().unwrap()[0].category,
            aib_approve::category::Category::DeleteData
        );
        delete(
            r,
            &json!({"name": name, "ticket": ticket_of(&d)}),
            BY,
            |_| unreachable!(),
            |_, _| true,
        )
    }

    /// K5 (3e53b r1 §5): delete moves the folder to the bin outside the repo (nothing new in
    /// the repo for a `git add -A`) and takes aibd's link away; an old copy is left.
    #[test]
    fn delete_moves_to_the_bin_outside_the_repo() {
        let t = text("s", "d");
        let (h, r) = home_with(&[("s", &t), ("keep", &text("keep", "d"))]);
        toggled(&r, "s", true).unwrap();
        let before = names_in(&r.source);
        let d = deleted(&r, "s").unwrap();
        let Done::Deleted { bin, claude, .. } = d else {
            panic!("reason: not_deleted")
        };
        assert_eq!(claude, "removed");
        let mut want: Vec<String> = before.into_iter().filter(|n| n != "s").collect();
        want.sort();
        assert_eq!(
            names_in(&r.source),
            want,
            "reason: something_new_in_the_repo"
        );
        let bin_dir = h.path().join(".agents").join(".skills-trash");
        assert!(bin.starts_with("s-") && bin.ends_with('Z'), "{bin}");
        assert_eq!(
            std::fs::read_to_string(bin_dir.join(&bin).join(FILE)).unwrap(),
            t
        );
        assert_eq!(entry(&r, "s"), Entry::Empty);
        // an old copy in Claude's folder is not aibd's to take
        std::fs::create_dir_all(r.claude.join("keep")).unwrap();
        let Done::Deleted { claude, .. } = deleted(&r, "keep").unwrap() else {
            panic!("reason: not_deleted")
        };
        assert_eq!(claude, "local_copy");
        assert!(r.claude.join("keep").is_dir());
    }

    /// The list: source skills with their state, old copies, no `.git`; words as written.
    #[test]
    fn the_list_says_each_skills_state() {
        let (_h, r) = home_with(&[
            ("on", &text("on", "<b>as written</b>")),
            (
                "off",
                "---\nname: off\ndescription: >\n  two\n  lines\n---\n",
            ),
        ]);
        toggled(&r, "on", true).unwrap();
        std::fs::create_dir_all(r.claude.join("old")).unwrap();
        std::fs::write(r.claude.join("old").join(FILE), text("old", "copy")).unwrap();
        let v = list(&r, DEFAULT_LANG);
        let s = v["skills"].as_array().unwrap();
        let names: Vec<&str> = s.iter().map(|x| x["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["off", "old", "on"]);
        assert_eq!(s[0]["kind"], "source_only");
        assert_eq!(s[0]["description"], "two lines");
        assert_eq!(s[1]["kind"], "local");
        assert_eq!(s[1]["in_source"], false);
        assert_eq!(s[2]["kind"], "linked");
        assert_eq!(s[2]["enabled_for"], json!(["claude"]));
        assert_eq!(s[2]["description"], "<b>as written</b>");
        assert_eq!(v["note"], NOTE);
        let rd = read(&r, &json!({"name": "on"})).unwrap();
        assert_eq!(rd["sha256"], s[2]["sha256"]);
        assert_eq!(read(&r, &json!({"name": "old"})).unwrap()["from"], "local");
        assert_eq!(read(&r, &json!({"name": "con"})).unwrap_err().1, "name");
    }

    /// The gate (DESIGN r1): every skills act from the built-in page in this pairing only, not a
    /// user folder page, not a pairing carried over an update.
    #[test]
    fn every_skills_act_is_for_the_built_in_page_in_this_pairing_only() {
        let src = include_str!("seat_input.rs").replace("\r\n", "\n");
        let at = src
            .find("            crate::skills_page::LIST\n")
            .expect("reason: arm_moved");
        let arm = &src[at..at + src[at..].find("page_act(").expect("reason: no_call")];
        for want in [
            "| crate::skills_page::DELETE\n",
            "| crate::skills_page::VERSIONS\n",
            "| crate::skills_page::VERSION_READ\n",
            "| crate::skills_page::VERSION_REVERT\n",
            "| crate::skills_page::VERSION_DELETE\n",
            "| crate::skills_page::ACCEPT,",
            "held_as_user_page(&page).await",
            "            if skills_from_user_page || page.carried {\n",
            "|| page.carried",
            "skills_built_in_page_only",
        ] {
            assert!(arm.contains(want), "reason: gate_lost {want}");
        }
    }

    /// Andy 12-16 「甲」 (b58db 12-16): `skill_read {approved: true}` reads the copy Andy approved,
    /// not the content now; `files: true` lists each file of either.
    #[test]
    fn the_approved_copy_is_read_beside_the_content_now() {
        let (h, r) = home_with(&[("s", &text("s", "d"))]);
        std::fs::create_dir_all(&r.claude).unwrap();
        make_link(&r.source.join("s"), &r.claude.join("s")).unwrap();
        let data = h.path().join("data");
        let approved = json!({"name": "s", "approved": true, "files": true});
        assert_eq!(
            read_more(&r, &data, &approved).unwrap_err(),
            (StatusCode::NOT_FOUND, "not_approved")
        );
        // the upgrade approves what is on, then the source changes
        assert!(crate::seat_plugins::sync(&data, Some(&r)).is_some());
        std::fs::write(r.source.join("s").join(FILE), text("s", "changed")).unwrap();
        std::fs::write(r.source.join("s").join("extra.md"), "x").unwrap();
        let a = read_more(&r, &data, &approved).unwrap();
        assert_eq!(a["text"], text("s", "d"), "reason: approved_not_read {a}");
        assert_eq!(a["from"], "approved");
        assert_eq!(a["too_big"], false);
        assert_eq!(a["files"][0]["path"], FILE, "reason: approved_files {a}");
        assert_eq!(a["files"].as_array().map(Vec::len), Some(1));
        let n = read_more(&r, &data, &json!({"name": "s", "files": true})).unwrap();
        assert_eq!(n["text"], text("s", "changed"), "reason: now_not_read");
        assert_eq!(
            n["files"].as_array().map(Vec::len),
            Some(2),
            "reason: files_now {n}"
        );
        assert!(read_more(&r, &data, &json!({"name": "s"}))
            .unwrap()
            .get("files")
            .is_none());
        crate::seat_plugins::remove_all(&data).unwrap();
    }

    /// 9ad07 12-16 (「甲」): the owner's save approves what was saved (not a file it did not
    /// show); a turn-on with the SHA shown approves it, with another SHA it does not.
    #[test]
    fn a_save_or_a_turn_on_with_its_sha_is_approved() {
        let (h, r) = home_with(&[("s", &text("s", "d")), ("t", &text("t", "d"))]);
        std::fs::create_dir_all(&r.claude).unwrap();
        make_link(&r.source.join("s"), &r.claude.join("s")).unwrap();
        let data = h.path().join("data");
        let tree = |n: &str| {
            crate::seat_plugins::tree_of(
                &crate::seat_plugins::read_tree(&r.source.join(n)).unwrap(),
            )
        };
        let state = |n: &str| crate::seat_plugins::carry_of(&data, n, &tree(n)).0.word();
        let save_as = |n: &str, t: &str| {
            let base = sha(&std::fs::read(r.source.join(n).join(FILE)).unwrap());
            let seen = Mutex::new(Vec::new());
            let body = json!({"name": n, "text": t, "base_sha": base});
            let tk = ticket_of(&save(&r, &body, BY, asker(&seen), |_, _| true).unwrap());
            let done = save(
                &r,
                &json!({"ticket": tk}),
                BY,
                |_| unreachable!(),
                |_, _| true,
            );
            assert!(matches!(done, Ok(Done::Saved { .. })), "{done:?}");
            approve_after(&data, &r, &json!({"ticket": tk}), &done);
        };
        assert!(crate::seat_plugins::sync(&data, Some(&r)).is_some());
        // saved from the page: approved, not 「有新版」
        save_as("s", &text("s", "saved"));
        assert_eq!(state("s"), "same", "reason: saved_said_newer");
        // a file the save did not show changed too: not approved by the save
        std::fs::write(r.source.join("s").join("run.sh"), "x").unwrap();
        save_as("s", &text("s", "saved again"));
        assert_eq!(state("s"), "newer", "reason: unseen_file_approved");
        // turned on with another SHA: not approved; with the SHA shown: approved
        let turn_on = |c: &str| {
            let seen = Mutex::new(Vec::new());
            let body = json!({"name": "t", "provider": PROVIDER, "on": true, "sha": c});
            let tk = ticket_of(&toggle(&r, &body, BY, asker(&seen), |_, _| true).unwrap());
            let asked = seen.lock().unwrap()[0].clone();
            assert!(asked.resource.contains(&c[..12]), "reason: sha_not_in_ask");
            let mut press = body.clone();
            press["ticket"] = json!(tk);
            let done = toggle(&r, &press, BY, |_| unreachable!(), |_, _| true);
            assert!(
                matches!(done, Ok(Done::Toggled { on: true, .. })),
                "{done:?}"
            );
            approve_after(&data, &r, &press, &done);
            remove_link(&r.claude.join("t")).unwrap();
        };
        turn_on("0".repeat(64).as_str());
        assert_eq!(state("t"), "new", "reason: wrong_sha_approved");
        turn_on(tree("t").as_str());
        assert_eq!(state("t"), "same", "reason: shown_sha_not_approved");
        let bad = json!({"name": "t", "provider": PROVIDER, "on": true, "sha": "ABC"});
        let e = toggle(&r, &bad, BY, |_| unreachable!(), |_, _| true).unwrap_err();
        assert_eq!(e, (StatusCode::BAD_REQUEST, "bad_sha"));
        crate::seat_plugins::remove_all(&data).unwrap();
    }

    /// Only Claude is linked today.
    #[test]
    fn another_provider_is_refused() {
        let (_h, r) = home_with(&[("s", &text("s", "d"))]);
        let seen = Mutex::new(Vec::new());
        let e = toggle(
            &r,
            &json!({"name": "s", "provider": "codex", "on": true}),
            BY,
            asker(&seen),
            |_, _| true,
        );
        assert_eq!(e.unwrap_err(), (StatusCode::BAD_REQUEST, "provider"));
    }

    /// GS1 GS2 GS3 (3e53b PRE-READ-item-card M1): a front matter with a key outside the four
    /// is refused when pasted, whatever the key; a quoted or odd-shaped key is refused too, not
    /// guessed.
    #[test]
    fn a_front_matter_key_outside_the_four_is_refused_when_pasted() {
        for (bad, key) in [
            (
                "---\nname: a\ndescription: d\nallowed-tools: Bash(rm:*)\n---\n",
                "allowed-tools",
            ),
            (
                "---\nname: a\ndescription: d\nhooks:\n  PreToolUse: x\n---\n",
                "hooks",
            ),
            ("---\nname: a\ndescription: d\nmodel: opus\n---\n", "model"),
            (
                "---\nname: a\ndescription: d\n\"allowed-tools\": Bash\n---\n",
                "other",
            ),
            ("---\nname: a\ndescription: d\n<<: *x\n---\n", "other"),
        ] {
            assert_eq!(
                text_ok("a", bad),
                Err("front_matter_key"),
                "reason: taken {bad:?}"
            );
            let n = bad.to_owned();
            assert_eq!(front(&n), Err(Refused::Key(key.to_owned())), "{bad:?}");
        }
        let (_h, r) = home_with(&[]);
        let bad = "---\nname: new-one\ndescription: d\nallowed-tools: Bash\n---\n";
        let e = save(
            &r,
            &json!({"name": "new-one", "text": bad}),
            BY,
            |_| panic!("reason: asked_for_a_refused_text"),
            |_, _| true,
        );
        assert_eq!(
            e.unwrap_err(),
            (StatusCode::BAD_REQUEST, "front_matter_key")
        );
        for shape in [
            "---\nname: a\ndescription: d\nlicense: MIT\nlicense: MIT\n---\n",
            "---\nname: a\ndescription: d\nmetadata: {x: 1}\n---\n",
            "---\nname: a\ndescription: d\nmetadata:\n\tauthor: x\n---\n",
            "---\nname: a\ndescription: d\nmetadata:\n    author: x\n---\n",
            "---\nname: a\ndescription: d\nmetadata:\n  author: a: b\n---\n",
            "---\nname: a\n  more: x\ndescription: d\n---\n",
        ] {
            assert_eq!(
                text_ok("a", shape),
                Err("front_matter"),
                "reason: taken {shape:?}"
            );
        }
        let good = "---\nname: a\ndescription: d\nlicense: MIT\n# a comment\nmetadata:\n  title.zh-TW: 推送串\n  author: \"Ez2\"\n---\n";
        assert_eq!(text_ok("a", good), Ok(()));
        let f = front(good).unwrap();
        assert_eq!(f.license.as_deref(), Some("MIT"));
        assert_eq!(f.metadata["author"], "Ez2");
        // a card word that is not shown text refuses the text too (a control character; a
        // direction control is refused before that, as hidden: M6)
        let bell = "---\nname: a\ndescription: d\nmetadata:\n  title.en: x\u{7}y\n---\n";
        assert_eq!(text_ok("a", bell), Err("card"));
        let rtl = "---\nname: a\ndescription: d\nmetadata:\n  title.en: x\u{202E}y\n---\n";
        assert_eq!(text_ok("a", rtl), Err("invisible"));
    }

    /// M1: a skill already in the folder with such a key is listed with why, and is not turned
    /// on; turning it off and the bin stay open.
    #[test]
    fn a_skill_with_a_refused_key_is_listed_with_why_and_not_turned_on() {
        let bad = "---\nname: s\ndescription: d\nallowed-tools: Bash\n---\n";
        let (_h, r) = home_with(&[("s", bad)]);
        let v = list(&r, DEFAULT_LANG);
        let row = &v["skills"][0];
        assert_eq!(
            row["card"]["refused"], "front_matter_key:allowed-tools",
            "{row}"
        );
        let e = toggle(
            &r,
            &json!({"name": "s", "provider": "claude", "on": true}),
            BY,
            |_| panic!("reason: asked_to_enable_a_refused_skill"),
            |_, _| true,
        );
        assert_eq!(e.unwrap_err(), (StatusCode::CONFLICT, "front_matter_key"));
        assert_eq!(entry(&r, "s"), Entry::Empty);
        // the text is changed to a refused one after the ask: the take refuses it as well
        let (_h2, r2) = home_with(&[("s", &text("s", "d"))]);
        let seen = Mutex::new(Vec::new());
        let body = json!({"name": "s", "provider": "claude", "on": true});
        let d = toggle(&r2, &body, BY, asker(&seen), |_, _| true).unwrap();
        std::fs::write(r2.source.join("s").join(FILE), bad).unwrap();
        let mut b2 = body.clone();
        b2["ticket"] = json!(ticket_of(&d));
        let e = toggle(&r2, &b2, BY, |_| unreachable!(), |_, _| true);
        assert_eq!(e.unwrap_err(), (StatusCode::CONFLICT, "front_matter_key"));
        assert_eq!(entry(&r2, "s"), Entry::Empty);
    }

    /// DECISION-itemcard §六 1: each row has its card, shown in the page's language, with what
    /// aibd measured apart from what the text says.
    #[test]
    fn each_listed_skill_has_its_card() {
        let t = "---\nname: s\ndescription: Push chains\nmetadata:\n  title.zh-TW: 推送串\n  source_url: https://github.com/ez2app/skills\n---\n";
        let (_h, r) = home_with(&[("s", t)]);
        std::fs::create_dir(r.source.join("s").join("scripts")).unwrap();
        std::fs::write(r.source.join("s").join("scripts").join("go.sh"), "echo").unwrap();
        // under scripts/ with no ending is one too (Windows has no execute bit to tell)
        std::fs::write(r.source.join("s").join("scripts").join("run"), "echo").unwrap();
        std::fs::write(r.source.join("s").join("notes.md"), "x").unwrap();
        let c = &list(&r, "zh-TW")["skills"][0]["card"];
        assert_eq!(c["kind"], "skill");
        assert_eq!(c["shown"]["title"], "推送串");
        assert_eq!(c["shown"]["summary"], "Push chains");
        assert_eq!(
            c["author"]["source_url"],
            "https://github.com/ez2app/skills"
        );
        assert_eq!(c["measured"]["source"]["type"], "local");
        assert_eq!(c["measured"]["scripts"], 2);
        assert_eq!(c["measured"]["files"], 4);
        assert_eq!(c["measured"]["tree8"].as_str().map(str::len), Some(8));
        // the folder's sum changes with any file in it
        let before = c["measured"]["tree8"].clone();
        std::fs::write(r.source.join("s").join("notes.md"), "y").unwrap();
        let c2 = &list(&r, "zh-TW")["skills"][0]["card"];
        assert_ne!(c2["measured"]["tree8"], before);
        assert_eq!(c["refused"], Value::Null);
        assert_eq!(list(&r, "ja")["skills"][0]["card"]["shown"]["title"], "s");
    }

    /// GS35 GS36 (M6): a hidden character anywhere refuses the text, pasted or in the folder; a
    /// BOM at the very start is not one. GS37: a description over 1024 characters is refused.
    #[test]
    fn hidden_characters_and_a_long_description_refuse_the_text() {
        for c in [
            '\u{E0041}',
            '\u{200B}',
            '\u{2060}',
            '\u{202E}',
            '\u{2066}',
            '\u{FEFF}',
            '\u{061C}',
            '\u{180E}',
            '\u{00AD}',
            '\u{2028}',
            '\u{2029}',
        ] {
            let t = format!("---\nname: a\ndescription: d\n---\n\nrun{c} this\n");
            assert_eq!(
                text_ok("a", &t),
                Err("invisible"),
                "reason: taken U+{:04X}",
                c as u32
            );
        }
        assert_eq!(invisible_count("\u{FEFF}x"), 0);
        let long = format!(
            "---\nname: a\ndescription: {}\n---\n",
            "x".repeat(MAX_DESCRIPTION_TEXT + 1)
        );
        assert_eq!(text_ok("a", &long), Err("description_too_long"));
        let fits = format!(
            "---\nname: a\ndescription: {}\n---\n",
            "x".repeat(MAX_DESCRIPTION_TEXT)
        );
        assert_eq!(text_ok("a", &fits), Ok(()));
        let hid = "---\nname: s\ndescription: d\n---\n\u{E0041}\n";
        let (_h, r) = home_with(&[("s", hid)]);
        let c = &list(&r, DEFAULT_LANG)["skills"][0]["card"];
        assert_eq!(
            (c["refused"].as_str(), c["measured"]["invisible"].as_u64()),
            (Some("invisible"), Some(1))
        );
        let e = toggle(
            &r,
            &json!({"name": "s", "provider": "claude", "on": true}),
            BY,
            |_| panic!("reason: asked_to_enable_hidden_text"),
            |_, _| true,
        );
        assert_eq!(e.unwrap_err(), (StatusCode::CONFLICT, "invisible"));
    }

    fn saved(r: &Roots, name: &str, t: &str, base: Option<String>) -> Done {
        let mut body = json!({"name": name, "text": t});
        if let Some(b) = base {
            body["base_sha"] = json!(b);
        }
        let seen = Mutex::new(Vec::new());
        let d = save(r, &body, BY, asker(&seen), |_, _| true).unwrap();
        save(
            r,
            &json!({"ticket": ticket_of(&d)}),
            BY,
            |_| unreachable!(),
            |_, _| true,
        )
        .unwrap()
    }

    fn versions_of(r: &Roots, name: &str) -> Value {
        versions(r, &json!({"name": name})).unwrap()
    }

    /// DECISION §八: a save makes a version; the text there before the first is kept as `found`;
    /// SV10: a text changed from outside is shown, not kept.
    #[test]
    fn a_save_makes_a_version_and_the_first_keeps_what_was_there() {
        let a = text("s", "first");
        let (_h, r) = home_with(&[("s", &a)]);
        let b = text("s", "second");
        let d = saved(&r, "s", &b, Some(sha(a.as_bytes())));
        assert!(
            matches!(
                d,
                Done::Saved {
                    v: 2,
                    dropped: None,
                    ..
                }
            ),
            "{d:?}"
        );
        let v = versions_of(&r, "s");
        assert_eq!(v["current"], 2);
        assert_eq!(v["versions"][0]["v"], 2);
        assert_eq!(v["versions"][0]["source"]["type"], "paste");
        assert_eq!(v["versions"][0]["confirmed"], true);
        assert_eq!(v["versions"][1]["source"]["type"], "found");
        assert_eq!(v["versions"][1]["confirmed"], false);
        assert_eq!(v["external"], false);
        std::fs::write(r.source.join("s").join(FILE), text("s", "outside")).unwrap();
        let v = versions_of(&r, "s");
        assert_eq!(v["external"], true, "reason: outside_change_not_shown");
        assert_eq!(
            v["versions"].as_array().map(Vec::len),
            Some(2),
            "reason: outside_change_kept"
        );
        let read = version_read(&r, &json!({"name": "s", "v": 1})).unwrap();
        assert_eq!(read["text"], a);
    }

    fn revert_ask_for(r: &Roots, name: &str, v: u64) -> (String, Ask) {
        let seen = Mutex::new(Vec::new());
        let d = revert(
            r,
            &json!({"name": name, "v": v}),
            BY,
            asker(&seen),
            |_, _| panic!("reason: approved_at_ask"),
        )
        .unwrap();
        let a = seen.lock().unwrap()[0].clone();
        (ticket_of(&d), a)
    }

    /// SV2 SV4 SV5: a revert writes the bytes read at the ask, needs the fingerprint, and a
    /// ticket for one version is not one for another; it is a new version.
    #[test]
    fn a_revert_writes_the_bytes_read_at_the_ask_as_a_new_version() {
        let a = text("s", "first");
        let (_h, r) = home_with(&[("s", &a)]);
        let b = text("s", "second");
        saved(&r, "s", &b, Some(sha(a.as_bytes())));
        let (t, asked) = revert_ask_for(&r, "s", 1);
        assert_eq!(asked.operation, OP_REVERT);
        let top = crate::owner_ok::top_words(&asked);
        assert!(top.starts_with("回退技能 s v2→v1"), "{top}");
        assert!(top.ends_with(&sha(a.as_bytes())[..8]), "{top}");
        // SV4: no fingerprint, nothing written
        let no = revert(
            &r,
            &json!({"ticket": t}),
            BY,
            |_| unreachable!(),
            |_, _| false,
        );
        assert_eq!(no.unwrap_err(), (StatusCode::FORBIDDEN, NOT_APPROVED));
        // SV5: the ticket names v1, not v2
        let wrong = revert(
            &r,
            &json!({"ticket": t, "v": 2}),
            BY,
            |_| unreachable!(),
            |_, _| true,
        );
        assert_eq!(wrong.unwrap_err(), (StatusCode::BAD_REQUEST, "ticket"));
        // SV2: the version file changed after the ask: what is written is what was read then
        std::fs::write(r.versions.join("s").join("v1.md"), text("s", "swapped")).unwrap();
        let ok = |tk: &str, x: &Ask| tk == t && x.params == asked.params;
        let d = revert(&r, &json!({"ticket": t}), BY, |_| unreachable!(), ok).unwrap();
        assert!(
            matches!(
                d,
                Done::Reverted {
                    v: 3,
                    from_v: 1,
                    ..
                }
            ),
            "{d:?}"
        );
        assert_eq!(
            std::fs::read_to_string(r.source.join("s").join(FILE)).unwrap(),
            a
        );
        let v = versions_of(&r, "s");
        assert_eq!(
            (
                v["current"].as_u64(),
                v["versions"][0]["source"]["from_v"].as_u64()
            ),
            (Some(3), Some(1))
        );
        // SV3: the changed v1 is now refused when read
        let e = revert(
            &r,
            &json!({"name": "s", "v": 1}),
            BY,
            |_| unreachable!(),
            |_, _| true,
        );
        assert_eq!(e.unwrap_err(), (StatusCode::CONFLICT, "version_changed"));
    }

    /// SV9: two pages revert at once: the second finds the text changed (CAS).
    #[test]
    fn of_two_reverts_at_once_the_second_is_refused() {
        let a = text("s", "first");
        let (_h, r) = home_with(&[("s", &a)]);
        saved(&r, "s", &text("s", "second"), Some(sha(a.as_bytes())));
        saved(
            &r,
            "s",
            &text("s", "third"),
            Some(sha(text("s", "second").as_bytes())),
        );
        let (t1, _) = revert_ask_for(&r, "s", 1);
        let (t2, _) = revert_ask_for(&r, "s", 2);
        revert(
            &r,
            &json!({"ticket": t1}),
            BY,
            |_| unreachable!(),
            |_, _| true,
        )
        .unwrap();
        let e = revert(
            &r,
            &json!({"ticket": t2}),
            BY,
            |_| unreachable!(),
            |_, _| true,
        );
        assert_eq!(e.unwrap_err(), (StatusCode::CONFLICT, "changed"));
    }

    /// M1 M6 hold for an old version too: one that would be refused today is not reverted to.
    #[test]
    fn an_old_version_is_held_to_todays_rules() {
        let a = text("s", "first");
        let (_h, r) = home_with(&[("s", &a)]);
        saved(&r, "s", &text("s", "second"), Some(sha(a.as_bytes())));
        // v1 as it would be if written by an older AIB: rewrite it and its sum in the index
        let bad = "---\nname: s\ndescription: d\nallowed-tools: Bash\n---\n";
        std::fs::write(r.versions.join("s").join("v1.md"), bad).unwrap();
        let ix = r.versions.join("s").join("index.json");
        let mut i: Value = serde_json::from_slice(&std::fs::read(&ix).unwrap()).unwrap();
        i["versions"][0]["sha256"] = json!(sha(bad.as_bytes()));
        std::fs::write(&ix, serde_json::to_vec(&i).unwrap()).unwrap();
        let e = revert(
            &r,
            &json!({"name": "s", "v": 1}),
            BY,
            |_| panic!("reason: asked"),
            |_, _| true,
        );
        assert_eq!(e.unwrap_err(), (StatusCode::CONFLICT, "front_matter_key"));
    }

    /// SV6: the current version is not deleted; another one is, with the fingerprint.
    #[test]
    fn the_current_version_is_kept_and_another_is_deleted_with_the_fingerprint() {
        let a = text("s", "first");
        let (_h, r) = home_with(&[("s", &a)]);
        saved(&r, "s", &text("s", "second"), Some(sha(a.as_bytes())));
        let cur = version_delete(
            &r,
            &json!({"name": "s", "v": 2}),
            BY,
            |_| panic!("reason: asked"),
            |_, _| true,
        );
        assert_eq!(cur.unwrap_err(), (StatusCode::CONFLICT, "current_kept"));
        let seen = Mutex::new(Vec::new());
        let d = version_delete(
            &r,
            &json!({"name": "s", "v": 1}),
            BY,
            asker(&seen),
            |_, _| true,
        )
        .unwrap();
        assert_eq!(seen.lock().unwrap()[0].operation, OP_VERSION_DELETE);
        let mut b = json!({"name": "s", "v": 1});
        b["ticket"] = json!(ticket_of(&d));
        let no = version_delete(&r, &b, BY, |_| unreachable!(), |_, _| false);
        assert_eq!(no.unwrap_err(), (StatusCode::FORBIDDEN, NOT_APPROVED));
        version_delete(&r, &b, BY, |_| unreachable!(), |_, _| true).unwrap();
        assert_eq!(
            versions_of(&r, "s")["versions"].as_array().map(Vec::len),
            Some(1)
        );
    }

    /// SV12: deleting the skill moves its versions to the bin beside it; the window says how many.
    #[test]
    fn deleting_a_skill_moves_its_versions_to_the_bin() {
        let a = text("s", "first");
        let (_h, r) = home_with(&[("s", &a)]);
        saved(&r, "s", &text("s", "second"), Some(sha(a.as_bytes())));
        let seen = Mutex::new(Vec::new());
        let d = delete(&r, &json!({"name": "s"}), BY, asker(&seen), |_, _| true).unwrap();
        let top = crate::owner_ok::top_words(&seen.lock().unwrap()[0]);
        assert!(top.contains("連同 2 個版本"), "{top}");
        let d = delete(
            &r,
            &json!({"name": "s", "ticket": ticket_of(&d)}),
            BY,
            |_| unreachable!(),
            |_, _| true,
        )
        .unwrap();
        let Done::Deleted { bin, .. } = d else {
            panic!("reason: not_deleted")
        };
        assert!(r
            .bin
            .join(format!("{bin}.versions"))
            .join("index.json")
            .is_file());
        assert!(
            !r.versions.join("s").exists(),
            "reason: versions_left_behind"
        );
    }

    /// AUDIT-empty-finger-f163c-1128 #1 #6: saving the text that is there, or turning on what is
    /// on / off what is off, asks for no fingerprint and says there was nothing to do.
    #[test]
    fn nothing_to_do_asks_for_no_fingerprint() {
        let a = text("s", "d");
        let (_h, r) = home_with(&[("s", &a)]);
        let same = save(
            &r,
            &json!({"name": "s", "text": a, "base_sha": sha(a.as_bytes())}),
            BY,
            |_| panic!("reason: asked_to_save_the_same_text"),
            |_, _| unreachable!(),
        )
        .unwrap();
        assert!(
            matches!(
                same,
                Done::Nothing {
                    reason: "unchanged",
                    ..
                }
            ),
            "{same:?}"
        );
        let off = toggle(
            &r,
            &json!({"name": "s", "provider": "claude", "on": false}),
            BY,
            |_| panic!("reason: asked_to_turn_off_what_is_off"),
            |_, _| unreachable!(),
        )
        .unwrap();
        assert!(
            matches!(
                off,
                Done::Nothing {
                    reason: "already",
                    ..
                }
            ),
            "{off:?}"
        );
        toggled(&r, "s", true).unwrap();
        let on = toggle(
            &r,
            &json!({"name": "s", "provider": "claude", "on": true}),
            BY,
            |_| panic!("reason: asked_to_turn_on_what_is_on"),
            |_, _| unreachable!(),
        )
        .unwrap();
        assert!(
            matches!(
                on,
                Done::Nothing {
                    reason: "already",
                    ..
                }
            ),
            "{on:?}"
        );
        // a changed text is still asked for
        let seen = Mutex::new(Vec::new());
        let b = text("s", "changed");
        let d = save(
            &r,
            &json!({"name": "s", "text": b, "base_sha": sha(a.as_bytes())}),
            BY,
            asker(&seen),
            |_, _| unreachable!(),
        )
        .unwrap();
        assert!(matches!(d, Done::Asked { .. }), "{d:?}");
    }

    /// f163c REVIEW-itemcard L3: the 202 of a revert and of deleting a version carries the
    /// version numbers and the text's 8 from aibd; fc7f9 r1: the list says what the next one drops.
    #[test]
    fn a_version_ask_says_its_numbers_and_the_list_what_goes_next() {
        let a = text("s", "first");
        let (_h, r) = home_with(&[("s", &a)]);
        saved(&r, "s", &text("s", "second"), Some(sha(a.as_bytes())));
        let seen = Mutex::new(Vec::new());
        let d = revert(
            &r,
            &json!({"name": "s", "v": 1}),
            BY,
            asker(&seen),
            |_, _| unreachable!(),
        )
        .unwrap();
        let Done::Asked {
            what,
            say,
            name,
            sha8,
            from_v,
            to_v,
            after,
            asked: Asked::Ticket(t),
        } = d
        else {
            panic!("reason: not_asked")
        };
        assert_eq!((from_v, to_v), (Some(2), Some(1)));
        let j = asked_json(&t, what, say, &name, &sha8, (from_v, to_v), after);
        assert_eq!(
            (j["from_v"].as_u64(), j["to_v"].as_u64(), j["v"].as_u64()),
            (Some(2), Some(1), Some(1))
        );
        assert_eq!(j["hash8"], sha(a.as_bytes())[..8]);
        assert_eq!(j["shown"][1], json!({"k": "版本", "v": "v2 → v1"}));
        let seen2 = Mutex::new(Vec::new());
        let d = version_delete(
            &r,
            &json!({"name": "s", "v": 1}),
            BY,
            asker(&seen2),
            |_, _| unreachable!(),
        )
        .unwrap();
        let Done::Asked { from_v, to_v, .. } = d else {
            panic!("reason: not_asked")
        };
        assert_eq!((from_v, to_v), (Some(1), None));
        assert_eq!(
            versions_of(&r, "s")["drop_next"],
            Value::Null,
            "reason: room_left_but_drop_named"
        );
        for k in 3..=10 {
            let cur = read(&r, &json!({"name": "s"})).unwrap()["sha256"]
                .as_str()
                .unwrap()
                .to_owned();
            saved(&r, "s", &text("s", &format!("number {k}")), Some(cur));
        }
        let v = versions_of(&r, "s");
        assert_eq!(v["versions"].as_array().map(Vec::len), Some(10));
        // ten now: the next save drops the oldest, v1 (the found one)
        assert_eq!(v["drop_next"], 1);
        assert_eq!(v["versions"][0]["last_confirmed"], true);
    }

    /// 3e53b PRE-READ r6 1 (UV2) and M7: saving or reverting a skill that is on turns it off
    /// (the text Claude was given is not the one turned on), and the ask says so.
    #[test]
    fn changing_the_text_of_a_skill_that_is_on_turns_it_off() {
        let a = text("s", "first");
        let (_h, r) = home_with(&[("s", &a)]);
        toggled(&r, "s", true).unwrap();
        let seen = Mutex::new(Vec::new());
        let body = json!({"name": "s", "text": text("s", "second"), "base_sha": sha(a.as_bytes())});
        let d = save(&r, &body, BY, asker(&seen), |_, _| true).unwrap();
        let Done::Asked { after, .. } = &d else {
            panic!("reason: not_asked")
        };
        assert!(after.disables, "reason: turning_off_not_said");
        let p: Value = serde_json::from_slice(&seen.lock().unwrap()[0].params).unwrap();
        assert_eq!(p["disables"], true);
        let done = save(
            &r,
            &json!({"ticket": ticket_of(&d)}),
            BY,
            |_| unreachable!(),
            |_, _| true,
        )
        .unwrap();
        assert!(matches!(done, Done::Saved { on: false, .. }), "{done:?}");
        assert_eq!(entry(&r, "s"), Entry::Empty, "reason: still_on_after_save");
        toggled(&r, "s", true).unwrap();
        let (t, _) = revert_ask_for(&r, "s", 1);
        let done = revert(
            &r,
            &json!({"ticket": t, "v": 1}),
            BY,
            |_| unreachable!(),
            |_, _| true,
        )
        .unwrap();
        assert!(matches!(done, Done::Reverted { on: false, .. }), "{done:?}");
        assert_eq!(
            entry(&r, "s"),
            Entry::Empty,
            "reason: still_on_after_revert"
        );
    }

    /// 3e53b r6 L13 (UV4): the version a save drops is in the ask; when another one would go at
    /// the press, the press is refused.
    #[test]
    fn the_version_dropped_is_bound_to_the_ask() {
        let a = text("s", "number 1");
        let (_h, r) = home_with(&[("s", &a)]);
        let mut cur = sha(a.as_bytes());
        for k in 2..=10 {
            let t = text("s", &format!("number {k}"));
            saved(&r, "s", &t, Some(cur));
            cur = sha(t.as_bytes());
        }
        let seen = Mutex::new(Vec::new());
        let body = json!({"name": "s", "text": text("s", "eleven"), "base_sha": cur});
        let d = save(&r, &body, BY, asker(&seen), |_, _| true).unwrap();
        let Done::Asked { after, .. } = &d else {
            panic!("reason: not_asked")
        };
        assert_eq!(after.drop, Some(1));
        let asked = seen.lock().unwrap()[0].clone();
        let p: Value = serde_json::from_slice(&asked.params).unwrap();
        assert_eq!(p["drop"], 1);
        let j = asked_json("t", "改寫技能", "x", "s", "abcd1234", (None, None), *after);
        assert!(
            j["shown"].to_string().contains("最舊的 v1 會刪掉"),
            "reason: drop_not_on_card"
        );
        // before the press v1 is taken away: nothing would be dropped now, not what was asked
        crate::item_versions::delete(&r.versions, "s", 1).unwrap();
        let e = save(
            &r,
            &json!({"ticket": ticket_of(&d)}),
            BY,
            |_| unreachable!(),
            |_, a| a.params == asked.params,
        )
        .unwrap_err();
        assert_eq!(e, (StatusCode::FORBIDDEN, NOT_APPROVED));
    }

    /// 3e53b REVIEW-r6 r2 L1: when the skill cannot be turned off, its text is not changed (it is
    /// never left on with a text the owner did not turn on).
    #[cfg(unix)]
    #[test]
    fn a_skill_that_cannot_be_turned_off_keeps_its_text() {
        let a = text("s", "first");
        let (h, r) = home_with(&[("s", &a)]);
        toggled(&r, "s", true).unwrap();
        // Claude's folder becomes a link to where it was: aibd will not take a link away there
        let real = h.path().join(".claude").join("skills-real");
        std::fs::rename(&r.claude, &real).unwrap();
        std::os::unix::fs::symlink(&real, &r.claude).unwrap();
        assert_eq!(entry(&r, "s"), Entry::Ours);
        let seen = Mutex::new(Vec::new());
        let body = json!({"name": "s", "text": text("s", "second"), "base_sha": sha(a.as_bytes())});
        let d = save(&r, &body, BY, asker(&seen), |_, _| true).unwrap();
        let e = save(
            &r,
            &json!({"ticket": ticket_of(&d)}),
            BY,
            |_| unreachable!(),
            |_, _| true,
        )
        .unwrap_err();
        assert_eq!(e, (StatusCode::CONFLICT, "root_is_link"));
        assert_eq!(
            std::fs::read_to_string(r.source.join("s").join(FILE)).unwrap(),
            a,
            "reason: written_while_still_on"
        );
    }
}
