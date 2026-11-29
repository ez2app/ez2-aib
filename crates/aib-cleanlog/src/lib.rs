//! The clean log (DESIGN-cleanlog-6770f-1128 r1; 3e53b PRE-READ-cleanlog-patrol-3e53b-1128):
//! one JSON line per item a clean moved to the trash, deleted, only listed, kept or skipped, so
//! the disk-clean page can show what was cleaned when, and why something was not.
//!
//! - **Shown only (M1).** The file is a local file the same account can write: anyone can add a
//!   line "cleaned /Users/x/important" or change a size. Nothing that moves, deletes, restores or
//!   decides to stop reads it; a restore goes by the trash's own items, never by a path here.
//! - **Closed codes (M2 / CL8).** `scope`, `kind`, `result` and `reason` are from the lists below;
//!   a line with any other value is an unreadable line, never a guess.
//! - **Bounded (L4).** Each host writes its own `<AIB home>/state/disk-clean/log/<YYYY-MM>.jsonl`
//!   (UTC month), at most [`FILE_MAX`] bytes a file and [`PARTS_MAX`] files a month; a line is at
//!   most [`LINE_MAX`] bytes and is written with one append, so two programs adding lines at once
//!   do not mix them. A line that does not read is counted and skipped, never taken as 0 bytes.
//! - **No link (as the trash).** The log folder and the two above it (`state/disk-clean/log`)
//!   must not be links, nor any log file: a link there would write, or read, somewhere else.
//! - **Sizes in three (L3).** `trashed` (moved to the trash: same disk, nothing freed yet),
//!   `freed` (deleted), `estimated` (what a listed or skipped item would free).
//!
//! Same on Mac and Windows: std paths and files only; a path is kept as given (a Windows
//! `\\?\` path is not folded here, the page shortens it).

use serde_json::{json, Map, Value};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// The line format.
pub const V: u64 = 1;
/// The cleaning rules the line was written under (DECISION-autoclean-after-merge §二 rules_v).
pub const RULES_V: u64 = 1;
/// The most bytes one log file holds; the next line goes to the month's next file.
pub const FILE_MAX: u64 = 5 * 1024 * 1024;
/// The most bytes one line takes, its newline included (under PIPE_BUF: one append, not mixed).
pub const LINE_MAX: usize = 4000;
/// The most files one month has (`<YYYY-MM>.jsonl`, `<YYYY-MM>-2.jsonl` … `-9`).
pub const PARTS_MAX: u32 = 9;
/// The most months read back.
pub const MONTHS_READ: usize = 24;

/// A: the build machines' receipt trees (S82); B: the user's machine (the plugin's switches).
pub const SCOPES: &[&str] = &["A", "B"];
/// What cleaned: the page's clean (`manual`), emptying the trash by the owner (`empty`) or at
/// seven days (`empty_auto`), the six-hour patrol (`patrol`), and the build machines' cleans.
pub const KINDS: &[&str] = &[
    "manual",
    "empty",
    "empty_auto",
    "patrol",
    "receipt_tree",
    "target",
    "red_receipt",
    "merged_tree",
];
/// What happened to the item.
pub const RESULTS: &[&str] = &[
    "trashed",
    "removed",
    "listed",
    "kept",
    "skipped",
    "remove_failed",
];
/// Why an item was not cleaned (or, for `listed`, why it was only listed): the disk-clean scan's
/// own skip codes and the patrol's / the build machines' (3e53b M2).
pub const REASONS: &[&str] = &[
    // the patrol and the build machines (DESIGN-cleanlog r1)
    "not_merged",
    "merge_not_confirmed",
    "dirty",
    "ignored_files",
    "lease_held",
    "queued",
    "not_done",
    "red_receipt",
    "verdict_unreadable",
    "seat_open",
    "kept_by_owner",
    "list_only",
    "unknown_state",
    // the disk-clean scan and apply
    "app_running",
    "changed",
    "ident_unreadable",
    "in_use",
    "keep_unknown",
    "link",
    "move_failed",
    "no_rollback_verified",
    "not_candidate",
    "not_cargo",
    "not_cargo_shape",
    "not_trusted",
    "other_volume",
    "previews_unreadable",
    "procs_unreadable",
    "pycache",
    "recent",
    "rollback_unknown",
    "root_link",
    "running",
    "seats_unreadable",
    "source_tree",
    "too_big_not_measured",
    "unknown_id",
    "unreadable",
    "update_running",
];

/// How much a kind of item matters (DECISION-cleanup-catalog-ebab8-1128 r1 定案 3): 1 safe
/// (comes back by itself), 2 build output (can be rebuilt, slower next time), 3 look first, 4 the
/// owner's own (deleted only one at a time after the risk page, the typed phrase and the
/// fingerprint: DECISION-cleanup-catalog r2, Andy 15:3x; `clean_apply_red`). Decided here by the rule's `why`, never by the page or by a
/// line's own word (OPINION-cleancatalog-6770f §總原則); a `why` not in the table is 3.
pub const LEVELS: &[(&str, u8)] = &[
    // 🟢 1 safe: C1–C6
    ("old_version", 1),
    ("download_cache", 1),
    ("app_cache", 1),
    ("log", 1),
    ("old_release", 1),
    ("trash_emptied", 1),
    ("trash_seven_days", 1),
    // 🔵 2 build output: D1 D2 D3 D5 D6 D7
    ("build_cache", 2),
    ("merged_tree", 2),
    ("green_done", 2),
    ("idle_2h", 2),
    ("emergency", 2),
    ("node_modules", 2),
    ("test_browser_profile", 2),
    ("xcode_cache", 2),
    // 🟠 3 look first: D4 W1 W3 W4
    ("old_bundle", 3),
    ("red_48h", 3),
    ("container_image", 3),
    ("snapshot", 3),
    ("old_evidence", 3),
    // 🔴 4 the owner's own (AIB lists them only): P1–P4, W2
    ("unmerged_tree", 4),
    ("backup", 4),
    ("vm_image", 4),
    ("video", 4),
    ("browser_data", 4),
    ("device_backup", 4),
];

/// The level of an item cleaned for `why` ([`LEVELS`]; not listed: 3).
pub fn level_of(why: &str) -> u8 {
    LEVELS
        .iter()
        .find(|(w, _)| *w == why)
        .map_or(3, |(_, l)| *l)
}

/// The three sizes of a line (L3).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bytes {
    /// What a listed / kept / skipped item would free.
    pub estimated: u64,
    /// Deleted.
    pub freed: u64,
    /// Moved to the trash (same disk: nothing freed yet).
    pub trashed: u64,
}

/// One item of one clean.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    /// The clean this item was part of: `<unix>-<4 hex>` ([`event_id`]).
    pub event: String,
    /// When, unix seconds.
    pub at: u64,
    /// The host as the writer names itself: shown for its own lines only; a line read back from
    /// another host is labelled by the connection it came over (3e53b L1).
    pub host: String,
    pub scope: String,
    pub kind: String,
    pub path: String,
    /// The seat the tree was registered to (empty: none).
    pub seat: String,
    /// Who cleaned: `page:…`, `timer:clean_patrol`, `seat:90856`, `tool:aib-lease`.
    pub by: String,
    pub run_id: String,
    pub commit: String,
    /// The rule that made it a candidate (a code: `old_version`, `green_done`, `idle_2h` …).
    pub why: String,
    pub result: String,
    /// Empty when `trashed` / `removed`; one of [`REASONS`] otherwise.
    pub reason: String,
    pub bytes: Bytes,
    /// The trash item (`<unix>-<id>-<n>`) a `trashed` line moved to, or an `empty` /
    /// `empty_auto` line deleted: what ties the two so an item is counted once.
    pub trash_item: String,
    /// How to get it back: `trash`, `bundle`, `rerun_receipt` … (a code).
    pub restore: String,
}

impl Line {
    /// This line's level, from [`LEVELS`] by its `why` (a `level` written in the line is not read).
    pub fn level(&self) -> u8 {
        level_of(&self.why)
    }
}

fn code_ok(s: &str, max: usize) -> bool {
    !s.is_empty()
        && s.len() <= max
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn word_ok(s: &str, max: usize) -> bool {
    s.len() <= max
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':' | b'@'))
}

/// `<unix>-<4 hex>`.
fn event_ok(s: &str) -> bool {
    let Some((t, h)) = s.split_once('-') else {
        return false;
    };
    !t.is_empty()
        && t.len() <= 20
        && t.bytes().all(|b| b.is_ascii_digit())
        && h.len() == 4
        && h.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// `<unix>-<id>-<n>`, as the trash names an item.
fn trash_item_ok(s: &str) -> bool {
    word_ok(s, 120)
        && s.split('-')
            .next()
            .is_some_and(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()))
}

/// Why `l` is not a line to write or to count (`None`: it is one).
pub fn check(l: &Line) -> Option<&'static str> {
    if !event_ok(&l.event) {
        return Some("bad_event");
    }
    if !SCOPES.contains(&l.scope.as_str()) {
        return Some("bad_scope");
    }
    if !KINDS.contains(&l.kind.as_str()) {
        return Some("bad_kind");
    }
    if !RESULTS.contains(&l.result.as_str()) {
        return Some("bad_result");
    }
    let done = matches!(l.result.as_str(), "trashed" | "removed");
    if done != l.reason.is_empty() || (!done && !REASONS.contains(&l.reason.as_str())) {
        return Some("bad_reason");
    }
    if !code_ok(&l.why, 48) {
        return Some("bad_why");
    }
    if !(l.restore.is_empty() || code_ok(&l.restore, 48)) {
        return Some("bad_restore");
    }
    if l.path.is_empty() || l.path.len() > 2048 || l.path.contains(['\0', '\n', '\r']) {
        return Some("bad_path");
    }
    for w in [&l.host, &l.seat, &l.by, &l.run_id, &l.commit] {
        if !word_ok(w, 120) {
            return Some("bad_word");
        }
    }
    let b = &l.bytes;
    let sizes = match l.result.as_str() {
        "trashed" => b.freed == 0,
        "removed" => b.trashed == 0,
        _ => b.freed == 0 && b.trashed == 0,
    };
    if !sizes {
        return Some("bad_bytes");
    }
    // a trash item is named only where the trash took it in or emptied it
    let emptying = matches!(l.kind.as_str(), "empty" | "empty_auto");
    let item_here = l.result == "trashed" || (l.result == "removed" && emptying);
    if !l.trash_item.is_empty() && (!item_here || !trash_item_ok(&l.trash_item)) {
        return Some("bad_trash_item");
    }
    if item_here && l.trash_item.is_empty() {
        return Some("bad_trash_item");
    }
    None
}

/// The line as written.
pub fn to_json(l: &Line) -> Value {
    json!({
        "v": V,
        "event": l.event,
        "at": l.at,
        "host": l.host,
        "scope": l.scope,
        "kind": l.kind,
        "path": l.path,
        "seat": l.seat,
        "by": l.by,
        "run_id": l.run_id,
        "commit": l.commit,
        "why": l.why,
        "result": l.result,
        "reason": l.reason,
        "bytes": {"estimated": l.bytes.estimated, "freed": l.bytes.freed, "trashed": l.bytes.trashed},
        "trash_item": l.trash_item,
        "restore": l.restore,
        "level": l.level(),
        "rules_v": RULES_V,
    })
}

fn text(o: &Map<String, Value>, k: &str) -> Option<String> {
    match o.get(k) {
        None => Some(String::new()),
        Some(v) => v.as_str().map(str::to_string),
    }
}

/// A line read back; `None` when it is not one (a wrong version, a missing or wrong field, a code
/// off the lists): counted as unreadable by [`read_dir`].
pub fn from_json(v: &Value) -> Option<Line> {
    let o = v.as_object()?;
    if o.get("v")?.as_u64()? != V {
        return None;
    }
    let b = o.get("bytes")?.as_object()?;
    let n = |k: &str| match b.get(k) {
        None => Some(0),
        Some(x) => x.as_u64(),
    };
    let l = Line {
        event: text(o, "event")?,
        at: o.get("at")?.as_u64()?,
        host: text(o, "host")?,
        scope: text(o, "scope")?,
        kind: text(o, "kind")?,
        path: text(o, "path")?,
        seat: text(o, "seat")?,
        by: text(o, "by")?,
        run_id: text(o, "run_id")?,
        commit: text(o, "commit")?,
        why: text(o, "why")?,
        result: text(o, "result")?,
        reason: text(o, "reason")?,
        bytes: Bytes {
            estimated: n("estimated")?,
            freed: n("freed")?,
            trashed: n("trashed")?,
        },
        trash_item: text(o, "trash_item")?,
        restore: text(o, "restore")?,
    };
    check(&l).is_none().then_some(l)
}

/// The log folder under the AIB home.
pub fn log_dir(home: &Path) -> PathBuf {
    home.join("state").join("disk-clean").join("log")
}

/// A new clean's id: `<unix>-<4 hex>` (the hex from the clock's nanoseconds and the process).
pub fn event_id(now: SystemTime) -> String {
    let d = now.duration_since(UNIX_EPOCH).unwrap_or_default();
    let mix = (d.subsec_nanos() ^ std::process::id().rotate_left(16)) & 0xffff;
    format!("{}-{mix:04x}", d.as_secs())
}

/// The UTC year and month of a unix time (civil from days, H. Hinnant).
pub fn year_month(at: u64) -> (u64, u64) {
    let z = at / 86_400 + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + u64::from(m <= 2);
    (y, m)
}

fn file_name(at: u64, part: u32) -> String {
    let (y, m) = year_month(at);
    if part <= 1 {
        format!("{y:04}-{m:02}.jsonl")
    } else {
        format!("{y:04}-{m:02}-{part}.jsonl")
    }
}

/// A log file's month (`(y, m)`) from its name; `None` = not a log file.
fn month_of_name(name: &str) -> Option<(u64, u64)> {
    let stem = name.strip_suffix(".jsonl")?;
    let (ym, part) = match stem.len() {
        7 => (stem, None),
        // f163c REVIEW-cleanlog L1: by `get`, never a byte index (a name cut inside a character)
        9 => (stem.get(..7)?, Some(stem.get(7..)?)),
        _ => return None,
    };
    if let Some(p) = part {
        let d = p.strip_prefix('-')?;
        if !matches!(d.as_bytes(), [b'2'..=b'9']) {
            return None;
        }
    }
    let (y, m) = ym.split_once('-')?;
    if y.len() != 4 || m.len() != 2 || !y.bytes().chain(m.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (y, m) = (y.parse().ok()?, m.parse().ok()?);
    (1..=12).contains(&m).then_some((y, m))
}

fn is_link(p: &Path) -> bool {
    p.symlink_metadata()
        .is_ok_and(|m| m.file_type().is_symlink())
}

/// `dir` and each folder above it up to (not counting) `top` is no link.
fn no_link_below(top: &Path, dir: &Path) -> bool {
    dir.starts_with(top)
        && dir
            .ancestors()
            .take_while(|p| *p != top)
            .all(|p| !is_link(p))
}

/// Adds `l` to this host's log under `home`; the file written, or why not.
pub fn append(home: &Path, l: &Line) -> Result<PathBuf, &'static str> {
    if let Some(why) = check(l) {
        return Err(why);
    }
    let mut text = to_json(l).to_string();
    text.push('\n');
    if text.len() > LINE_MAX {
        return Err("line_too_long");
    }
    let dir = log_dir(home);
    if !no_link_below(home, &dir) {
        return Err("link");
    }
    std::fs::create_dir_all(&dir).map_err(|_| "unwritable")?;
    if !no_link_below(home, &dir) || !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Err("link");
    }
    let add = text.len() as u64;
    for part in 1..=PARTS_MAX {
        let f = dir.join(file_name(l.at, part));
        match f.symlink_metadata() {
            Ok(m) if !m.file_type().is_file() => return Err("link"),
            Ok(m) if m.len().saturating_add(add) > FILE_MAX => continue,
            _ => {}
        }
        let mut out = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&f)
            .map_err(|_| "unwritable")?;
        // one write of the whole line: appends from two programs do not mix
        let n = out.write(text.as_bytes()).map_err(|_| "unwritable")?;
        if n != text.len() {
            return Err("short_write");
        }
        return Ok(f);
    }
    Err("log_full")
}

/// What was read back.
#[derive(Debug, Default)]
pub struct Read {
    /// Newest first.
    pub lines: Vec<Line>,
    /// Lines that did not read (shown as a count, never added to a total).
    pub unreadable: usize,
    /// Older files left unread: [`READ_MAX`] was reached (newest months are read first).
    pub cut: bool,
}

/// The most bytes one read takes in (f163c REVIEW-cleanlog N4: 24 months of nine full files is
/// about 1 GB).
pub const READ_MAX: u64 = 64 * 1024 * 1024;

/// The lines at `since` or later in the log folder `dir` under `top` (this host's: [`log_dir`];
/// another host's: the folder it was copied to); a link on the way reads nothing.
pub fn read_dir(top: &Path, dir: &Path, since: u64) -> Read {
    let mut out = Read::default();
    if !no_link_below(top, dir) || !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return out;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return out;
    };
    let first = year_month(since);
    let mut files: Vec<((u64, u64), String)> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_str()?.to_string();
            let ym = month_of_name(&name)?;
            (ym >= first).then_some((ym, name))
        })
        .collect();
    files.sort();
    let mut months: Vec<(u64, u64)> = files.iter().map(|(ym, _)| *ym).collect();
    months.dedup();
    let keep = &months[months.len().saturating_sub(MONTHS_READ)..];
    let mut taken: u64 = 0;
    for (ym, name) in files.iter().rev() {
        if !keep.contains(ym) {
            continue;
        }
        if taken >= READ_MAX {
            out.cut = true;
            break;
        }
        let f = dir.join(name);
        if !f.symlink_metadata().is_ok_and(|m| m.file_type().is_file()) {
            continue;
        }
        let Ok(file) = std::fs::File::open(&f) else {
            continue;
        };
        let mut buf = Vec::new();
        // a file made bigger than any this module writes is read only as far as one could be
        let room = (FILE_MAX + LINE_MAX as u64).min(READ_MAX - taken);
        if file.take(room).read_to_end(&mut buf).is_err() {
            continue;
        }
        taken = taken.saturating_add(buf.len() as u64);
        for raw in buf.split(|b| *b == b'\n') {
            if raw.is_empty() {
                continue;
            }
            let line = std::str::from_utf8(raw)
                .ok()
                .and_then(|s| serde_json::from_str::<Value>(s).ok())
                .and_then(|v| from_json(&v));
            match line {
                Some(l) if l.at >= since => out.lines.push(l),
                Some(_) => {}
                None => out.unreadable += 1,
            }
        }
    }
    out.lines
        .sort_by(|a, b| (b.at, &b.event, &b.path).cmp(&(a.at, &a.event, &a.path)));
    out
}

/// This host's lines at `since` or later.
pub fn read(home: &Path, since: u64) -> Read {
    read_dir(home, &log_dir(home), since)
}

/// What a set of lines adds up to, each byte once (L3; DESIGN-cleanlog r0 §二).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    /// Deleted: emptied trash items and items removed outright.
    pub freed: u64,
    /// Moved to the trash and still there (`trash_has`).
    pub in_trash: u64,
    /// Moved to the trash and gone from it without an emptying line here (put back by hand, or
    /// emptied before these lines): neither freed nor in the trash.
    pub left_trash: u64,
    /// Only listed (the patrol): what it would free.
    pub listed: u64,
    /// Lines counted.
    pub items: u64,
    /// Cleans (distinct events).
    pub events: u64,
}

/// Adds up `lines` (one range, one host); `trash_has(item)` = the trash item is there now.
pub fn totals(lines: &[Line], trash_has: impl Fn(&str) -> bool) -> Totals {
    let mut t = Totals::default();
    let emptied: std::collections::HashSet<&str> = lines
        .iter()
        .filter(|l| l.result == "removed" && matches!(l.kind.as_str(), "empty" | "empty_auto"))
        .map(|l| l.trash_item.as_str())
        .collect();
    let trashed: std::collections::HashSet<&str> = lines
        .iter()
        .filter(|l| l.result == "trashed")
        .map(|l| l.trash_item.as_str())
        .collect();
    let mut events = std::collections::HashSet::new();
    for l in lines {
        t.items += 1;
        events.insert(l.event.as_str());
        match l.result.as_str() {
            "trashed" => {
                if trash_has(&l.trash_item) {
                    t.in_trash += l.bytes.trashed;
                } else if emptied.contains(l.trash_item.as_str()) {
                    t.freed += l.bytes.trashed;
                } else {
                    t.left_trash += l.bytes.trashed;
                }
            }
            // an emptied item already counted by the line that moved it in is not counted again
            "removed" if !l.trash_item.is_empty() && trashed.contains(l.trash_item.as_str()) => {}
            "removed" => t.freed += l.bytes.freed,
            "listed" => t.listed += l.bytes.estimated,
            _ => {}
        }
    }
    t.events = events.len() as u64;
    t
}

#[cfg(test)]
mod tests;
