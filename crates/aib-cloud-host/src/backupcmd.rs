// SPDX-License-Identifier: Apache-2.0
//! `aib-cloud-host backup check [--remote <rclone remote>] [--records dir] [--json]`
//! (4.4.1 §10 / §12). Lists the off-site backup with `rclone lsjson` — listing only, no
//! object is read, written or deleted — and hands the listing to `aib_cloud::backup`.
//!
//! The CTs that must be in a backup are the ones the site records name plus the edge. The
//! remote comes from `--remote` or from `REMOTE=` in `/etc/ez2-cloud/backup.env` (the file
//! the backup job itself reads). Exit status as `site verify`: 0 green, 1 red, 3 unknown
//! (including "nothing could be checked"), 2 warnings only.
//!
//! `aib-cloud-host backup fresh <code> [--max-minutes N] [--records dir] [--dumps dir]`
//! (E10, backup before an update): does the site have a finished local dump from the last
//! N minutes (default 10080, one week: Andy 11-11 20:13 「一週內算新」)? Reads the site record and the names, times and sizes in the
//! local dump folder — no dump is opened, nothing is written. The rule is
//! `aib_cloud::fresh`. Prints one JSON object; exit 0 fresh (an update may go ahead),
//! 1 stale or no backup, 3 could not tell, 2 usage. Starting a backup is not part of it.

use std::fs;
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use aib_cloud::backup::{self, Object};
use aib_cloud::fresh::{self, DumpFile, Fresh};
use aib_cloud::site::{spec_from_record, valid_code, EDGE_CT};
use aib_cloud::verify;
use serde_json::{json, Value};

use crate::probe::run_capture;

const RECORDS: &str = "/var/lib/ez2-cloud/sites";
const BACKUP_ENV: &str = "/etc/ez2-cloud/backup.env";
/// Where vzdump leaves the local dumps (the `local` storage).
const DUMPS: &str = "/var/lib/vz/dump";

/// One literal shell assignment value, optionally followed by a comment, read as `bash`
/// reads it when the backup job sources the file (ebab8 16:22: an inline comment after
/// RCLONE_BIND made rclone refuse the bind address, so `backup last` said `unknown` while
/// the backup itself listed fine). Not trimmed in front: a blank right after `=` ends the
/// value there, as in bash, so `X= # c` is the empty value and `X= v` (bash would run `v`)
/// is no value at all.
fn assignment_value(value: &str) -> Option<&str> {
    let value = value.trim_end();
    if let Some(quote @ ('"' | '\'')) = value.chars().next() {
        let body = &value[1..];
        let end = body.find(quote)?;
        let tail = &body[end + 1..];
        return (tail.is_empty()
            || (tail.starts_with(char::is_whitespace) && tail.trim_start().starts_with('#')))
        .then_some(&body[..end]);
    }
    let end = value
        .char_indices()
        .find(|(at, ch)| ch.is_whitespace() && value[*at..].trim_start().starts_with('#'))
        .map_or(value.len(), |(at, _)| at);
    let literal = &value[..end];
    (!literal.chars().any(char::is_whitespace)).then_some(literal)
}

/// `REMOTE=` out of an env file: the last assignment wins, quotes are dropped, `export`
/// is allowed. Nothing is expanded.
pub fn remote_from_env(text: &str) -> Option<String> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim();
            let l = l.strip_prefix("export ").unwrap_or(l).trim_start();
            Some(assignment_value(l.strip_prefix("REMOTE=")?))
        })
        .next_back()
        .flatten()
        .filter(|v| valid_remote(v))
        .map(str::to_owned)
}

/// `RCLONE_*` settings out of the same env file, for `rclone` itself. The backup job
/// sources the file, so its `rclone` runs with them; on the first host that is
/// `RCLONE_BIND`, the address the storage token is locked to — without it the listing
/// leaves over IPv6 and is refused (ebb36, #631 seg. 4 M1). Read like
/// [`remote_from_env`]: the last assignment wins, quotes are dropped, nothing is
/// expanded; a value that would need expanding is left out.
pub fn rclone_env(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for l in text.lines() {
        let l = l.trim();
        let l = l.strip_prefix("export ").unwrap_or(l).trim_start();
        let Some((k, v)) = l.split_once('=') else {
            continue;
        };
        if !k.starts_with("RCLONE_")
            || !k
                .bytes()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
        {
            continue;
        }
        out.retain(|(name, _)| name != k);
        let Some(v) = assignment_value(v) else {
            continue;
        };
        if v.is_empty() || v.contains(['$', '`', '\\']) {
            continue;
        }
        out.push((k.to_owned(), v.to_owned()));
    }
    out
}

/// Root's rclone config, where the platform backup's remote is written (c2f0b's rclone
/// read r2, 12-02: the only config on the host; `RCLONE_CONFIG` not set).
const ROOT_RCLONE_CONF: &str = "/root/.config/rclone/rclone.conf";

/// The config file rclone is told to read: `RCLONE_CONFIG` from the backup job's env file
/// when it names an absolute path, else [`ROOT_RCLONE_CONF`]. Named on the command line so
/// the listing does not depend on the caller's `HOME` (the hourly `backup last` timer runs
/// with none). Not the cause of the timer's `unknown` on 12-02: with `HOME=/root` it was
/// `unknown` too (c2f0b's read r2, f163c M1 on 230951f745).
fn rclone_config(env: &[(String, String)]) -> &str {
    env.iter()
        .rev()
        .find(|(k, _)| k == "RCLONE_CONFIG")
        .map(|(_, v)| v.as_str())
        .filter(|v| v.starts_with('/') && !v.contains(char::is_whitespace))
        .unwrap_or(ROOT_RCLONE_CONF)
}

/// The `rclone lsjson` that lists `remote`, run with the backup job's rclone settings.
fn rclone_lsjson(remote: &str, env: &[(String, String)]) -> Command {
    let mut cmd = Command::new("rclone");
    cmd.args([
        "lsjson",
        "--config",
        rclone_config(env),
        "--no-modtime",
        "--no-mimetype",
        remote,
    ])
    .env("LC_ALL", "C");
    cmd.envs(env.iter().map(|(k, v)| (k, v)));
    cmd
}

/// What a failed listing said, for the journal: its first line and, when it is another
/// one, its last (rclone's first line is often a NOTICE, the cause its last `Failed to
/// lsjson: …`; c2f0b L1), joined with ` | `, 200 characters in all, the last line kept
/// whole first (c2f0b L on e0526bb631). Masked before cutting: an IPv4
/// address as `x.x.x.x`, an IPv6 one as `x:x::x` (c2f0b L2), any run of 20 or more letters
/// and digits (a key, a token, an account id) as `#`. The state file still says only
/// `unknown`.
fn rclone_error_line(err: &str) -> String {
    let mut lines = err.lines().map(str::trim).filter(|l| !l.is_empty());
    let first = mask_line(lines.next().unwrap_or(""));
    let Some(last) = lines
        .next_back()
        .filter(|l| mask_line(l) != first)
        .map(mask_line)
    else {
        return first.chars().take(200).collect();
    };
    // the cause is in the last line: it keeps its room, the first line is cut first (c2f0b L
    // on e0526bb631); both are masked before they are cut, so no key is left half-shown
    let last: String = last.chars().take(200).collect();
    let room = 200usize.saturating_sub(last.chars().count() + 3);
    if room == 0 {
        return last;
    }
    let first: String = first.chars().take(room).collect();
    format!("{first} | {last}")
}

/// One line masked word by word (see [`rclone_error_line`]).
fn mask_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        let colons = word.matches(':').count();
        let v6 = (word.contains("::") || colons >= 5)
            && word
                .chars()
                .all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.');
        if v6 {
            out.push_str("x:x::x");
        } else {
            let parts: Vec<String> = word.split(':').map(mask_part).collect();
            out.push_str(&parts.join(":"));
        }
        word.clear();
    };
    for c in line.chars() {
        if c.is_ascii_alphanumeric() || c == '.' || c == ':' {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

/// One piece of a word between colons: an IPv4 address as `x.x.x.x`, else each dotted part
/// of 20 or more characters as `#`.
fn mask_part(p: &str) -> String {
    let parts: Vec<&str> = p.split('.').collect();
    if parts.len() == 4
        && parts
            .iter()
            .all(|p| (1..=3).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
    {
        return "x.x.x.x".to_owned();
    }
    parts
        .iter()
        .map(|p| if p.chars().count() >= 20 { "#" } else { p })
        .collect::<Vec<_>>()
        .join(".")
}

/// A listing as [`parse_lsjson`] gives it: (name, size, is a directory).
type Listing = Vec<(String, u64, bool)>;

/// rclone's answer as a listing, and the line for the journal when there is none (c2f0b
/// L3: a pure part, so the note is tested).
fn listing_or_note(remote: &str, ran: Result<String, String>) -> (Option<Listing>, Option<String>) {
    match ran {
        Err(e) => (
            None,
            Some(format!(
                "backup: listing {remote} failed: {}",
                rclone_error_line(&e)
            )),
        ),
        Ok(out) => match parse_lsjson(&out) {
            Some(l) => (Some(l), None),
            None => (
                None,
                Some(format!("backup: listing {remote}: not rclone's JSON")),
            ),
        },
    }
}

/// An rclone remote path as we write them: `name:bucket/path`, plain characters only. It
/// becomes one argument of `rclone`; this keeps it from being read as an option or from
/// pointing at a local path.
pub fn valid_remote(remote: &str) -> bool {
    let Some((name, path)) = remote.split_once(':') else {
        return false;
    };
    let plain = |s: &str, extra: &[u8]| {
        s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || extra.contains(&c))
    };
    !name.is_empty()
        && !name.starts_with('-')
        && plain(name, b"_-")
        && !path.is_empty()
        && plain(path, b"_-./")
        && !path.split('/').any(|seg| seg == "..")
}

/// `rclone lsjson` output as (name, size, is a directory). `None` when it is not the JSON
/// rclone writes.
pub fn parse_lsjson(out: &str) -> Option<Vec<(String, u64, bool)>> {
    let v: Value = serde_json::from_str(out).ok()?;
    v.as_array()?
        .iter()
        .map(|e| {
            let name = e.get("Name")?.as_str()?.to_owned();
            let is_dir = e.get("IsDir")?.as_bool()?;
            // directories report -1
            let size = e.get("Size").and_then(Value::as_u64).unwrap_or(0);
            Some((name, size, is_dir))
        })
        .collect()
}

/// The listing of `remote`, `None` when it could not be had; then why goes to standard
/// error (the timer's journal), masked, so an `unknown` says where it came from.
fn lsjson(remote: &str, env: &[(String, String)]) -> Option<Vec<(String, u64, bool)>> {
    let mut cmd = rclone_lsjson(remote, env);
    let (got, note) = listing_or_note(remote, run_capture(&mut cmd, Duration::from_secs(60)));
    if let Some(n) = note {
        eprintln!("{n}");
    }
    got
}

fn objects(listing: Vec<(String, u64, bool)>) -> Vec<Object> {
    listing
        .into_iter()
        .filter(|(_, _, is_dir)| !is_dir)
        .map(|(name, size, _)| Object { name, size })
        .collect()
}

/// CT ids the site records name, plus the edge. An unreadable directory, an unreadable
/// record or no record at all is an error: a list that silently leaves a site out is how
/// a site goes without backup unnoticed.
fn must_have(records: &str) -> Result<Vec<u32>, String> {
    let mut cts = vec![EDGE_CT];
    for entry in fs::read_dir(records).map_err(|e| format!("{records}: {e}"))? {
        let path = entry.map_err(|e| format!("{records}: {e}"))?.path();
        if path.extension().is_none_or(|x| x != "json") {
            continue;
        }
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let rec: Value =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        // lenient on purpose: only the CT id is needed here, and a record with gaps still
        // names a CT that must be backed up
        let spec = spec_from_record(&rec).map_err(|e| format!("{}: {e}", path.display()))?;
        cts.push(spec.ct);
    }
    if cts.len() == 1 {
        return Err(format!("{records}: no site records"));
    }
    Ok(cts)
}

/// The remote to list (named on the command line, else `REMOTE=` of the backup job's env
/// file) and rclone's settings from that file, read once.
fn remote_and_env(remote: Option<String>) -> Result<(String, Vec<(String, String)>), String> {
    let env_text = fs::read_to_string(BACKUP_ENV).ok();
    let env = env_text.as_deref().map(rclone_env).unwrap_or_default();
    let remote = match remote {
        Some(r) if valid_remote(&r) => r,
        Some(r) => return Err(format!("--remote {r:?} is not <name>:<path>")),
        None => env_text
            .as_deref()
            .and_then(remote_from_env)
            .ok_or_else(|| format!("no usable REMOTE= in {BACKUP_ENV}; pass --remote"))?,
    };
    Ok((remote, env))
}

/// `aib-cloud-host backup last [--remote <name>:<path>] [--records dir] [--write <name>]`
/// (DECISION-council-ez2scope F6a): for every CT the site records name, the day folder of
/// its newest usable off-site dump ([`backup::last_dumps`]). Lists the remote only: no
/// object is read. Stops listing older folders once every CT is found, and looks at no
/// more than [`backup::LAST_DAYS_MAX`]. Prints, or with `--write` writes whole (a file
/// beside it, then renamed over; 0644, for the customer gate to read):
///
/// ```text
/// ct <vmid> <YYYY-MM-DD|none>
/// ```
///
/// or the one line `unknown` when any CT's is not known (the remote could not be listed, a
/// folder newer than the one found could not be): the gate then shows every site as
/// `unknown`, never an older day. How old the file is, the gate reads from its time
/// (c2f0b's gate, DESIGN-ez2host-batch1-shapes: older than 26 hours = `unknown`). Exit 0
/// every CT known, 3 the file says `unknown` (it is still written).
pub fn last_cmd(args: &[String]) -> Result<u8, String> {
    let mut remote: Option<String> = None;
    let mut records = RECORDS.to_owned();
    let mut write: Option<String> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--remote" => remote = Some(it.next().ok_or("--remote needs <name>:<path>")?.clone()),
            "--records" => records = it.next().ok_or("--records needs a dir")?.clone(),
            "--write" => write = Some(it.next().ok_or("--write needs a file name")?.clone()),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let (remote, env) = remote_and_env(remote)?;
    let cts = must_have(&records)?;
    let last = match lsjson(&remote, &env) {
        None => cts.iter().map(|&ct| (ct, backup::Last::Unknown)).collect(),
        Some(top) => {
            let mut dated: Vec<String> = top
                .into_iter()
                .filter(|(name, _, is_dir)| *is_dir && backup::day_number(name).is_some())
                .map(|(name, _, _)| name)
                .collect();
            dated.sort_by(|a, b| b.cmp(a));
            let all = dated.len();
            let mut days: Vec<(String, Option<Vec<Object>>)> = Vec::new();
            for d in dated.into_iter().take(backup::LAST_DAYS_MAX) {
                let objs = lsjson(&format!("{remote}/{d}"), &env).map(objects);
                days.push((d, objs));
                let found = backup::last_dumps(&days, &cts, false);
                if found.iter().all(|(_, l)| matches!(l, backup::Last::Day(_))) {
                    break;
                }
            }
            backup::last_dumps(&days, &cts, days.len() == all)
        }
    };
    let text = last_text(&last);
    match write {
        None => print!("{text}"),
        Some(name) => {
            let path = state_path(&name)
                .ok_or("--write takes a plain file name (it goes in the state folder)")?;
            write_whole(&path, &text).map_err(|e| format!("{path}: {e}"))?
        }
    }
    let unknown = last.iter().any(|(_, l)| *l == backup::Last::Unknown);
    Ok(if unknown { 3 } else { 0 })
}

/// The text `backup last` prints or writes: `ct <vmid> <day|none>` a CT, or the one line
/// `unknown` when any is not known.
pub fn last_text(last: &[(u32, backup::Last)]) -> String {
    let mut out = String::new();
    for (ct, l) in last {
        let v = match l {
            backup::Last::Day(d) => d.as_str(),
            backup::Last::None => "none",
            backup::Last::Unknown => return "unknown\n".to_owned(),
        };
        out.push_str(&format!("ct {ct} {v}\n"));
    }
    out
}

/// Where the root timers write what the customer gate reads (3e53b M1 on c2f0b batch 1):
/// a folder of root's, 0755 — never the gate user's home, where a link it plants would turn
/// root's write onto any file.
pub(crate) const STATE_DIR: &str = "/var/lib/ez2-host-state";

/// `<STATE_DIR>/<name>` for a plain name (`[a-z0-9-]{1,32}`); `None` for anything else, so
/// a timer's `--write` can name no other place.
pub(crate) fn state_path(name: &str) -> Option<String> {
    let ok = (1..=32).contains(&name.len())
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-');
    ok.then(|| format!("{STATE_DIR}/{name}"))
}

/// Whether a folder may take a file root writes for others to read: a real folder (not a
/// link), owned by `want_uid`, writable by its owner only.
pub(crate) fn dir_safe(meta: &fs::Metadata, want_uid: u32) -> bool {
    use std::os::unix::fs::MetadataExt;
    !meta.file_type().is_symlink()
        && meta.is_dir()
        && meta.uid() == want_uid
        && meta.mode() & 0o022 == 0
}

/// `text` written whole to `path`: its folder must pass [`dir_safe`] for root; a new file
/// beside it is created exclusively (an entry already there, link or not, is refused, never
/// followed), 0644, synced, then renamed over `path`.
pub(crate) fn write_whole(path: &str, text: &str) -> std::io::Result<()> {
    write_whole_as(path, text, 0)
}

pub(crate) fn write_whole_as(path: &str, text: &str, want_uid: u32) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let p = std::path::Path::new(path);
    let (Some(dir), Some(name)) = (p.parent(), p.file_name().and_then(|n| n.to_str())) else {
        return Err(std::io::Error::other("not a file path"));
    };
    let dir = if dir.as_os_str().is_empty() {
        std::path::Path::new(".")
    } else {
        dir
    };
    if !dir_safe(&fs::symlink_metadata(dir)?, want_uid) {
        return Err(std::io::Error::other("the folder is not root's alone"));
    }
    let tmp = dir.join(format!(".{name}.{}.new", std::process::id()));
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(&tmp)?;
    // the mode asked of open() is cut by the umask (a root timer with 077 would leave a
    // 0600 file the gate cannot read): set it on the open file itself (fchmod)
    let done = f
        .set_permissions(fs::Permissions::from_mode(0o644))
        .and_then(|()| f.write_all(text.as_bytes()))
        .and_then(|()| f.sync_all())
        .and_then(|()| fs::rename(&tmp, p));
    if done.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    done
}

pub fn cmd(args: &[String]) -> Result<u8, String> {
    match run(args) {
        Ok(code) => Ok(code),
        Err(why) => {
            eprintln!("aib-cloud-host backup check: {why}");
            Ok(3)
        }
    }
}

fn run(args: &[String]) -> Result<u8, String> {
    let mut remote: Option<String> = None;
    let mut records = RECORDS.to_owned();
    let mut as_json = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--remote" => remote = Some(it.next().ok_or("--remote needs <name>:<path>")?.clone()),
            "--records" => records = it.next().ok_or("--records needs a dir")?.clone(),
            "--json" => as_json = true,
            other => return Err(format!("unknown argument {other}")),
        }
    }
    // read once: the remote (unless named on the command line) and rclone's settings
    let (remote, env) = remote_and_env(remote)?;
    let cts = must_have(&records)?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs();

    let top = lsjson(&remote, &env);
    let days: Option<Vec<String>> = top.map(|l| {
        l.into_iter()
            .filter(|(_, _, is_dir)| *is_dir)
            .map(|(name, _, _)| name)
            .collect()
    });
    // newest and the one before it, among the folders that are dates
    let mut dated: Vec<&String> = days
        .iter()
        .flatten()
        .filter(|d| backup::day_number(d).is_some())
        .collect();
    dated.sort();
    let newest = dated
        .last()
        .and_then(|d| lsjson(&format!("{remote}/{d}"), &env))
        .map(objects);
    let previous = match dated.len() {
        0 | 1 => Some(Vec::new()),
        n => lsjson(&format!("{remote}/{}", dated[n - 2]), &env).map(objects),
    };
    let results = backup::check(
        now,
        days.as_deref(),
        newest.as_deref(),
        previous.as_deref(),
        &cts,
    );
    let exit = verify::exit_code(&results);
    if as_json {
        let doc = json!({ "exit": exit, "cts": cts, "backup": verify::report(None, &results) });
        println!(
            "{}",
            serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?
        );
    } else {
        for r in &results {
            let (word, code) = match r.outcome {
                verify::Outcome::Green => ("ok     ", "ok"),
                verify::Outcome::Warn(c) => ("warn   ", c),
                verify::Outcome::Red(c) => ("RED    ", c),
                verify::Outcome::Unknown(c) => ("unknown", c),
            };
            eprintln!("{word} {} {code}", r.id);
        }
        eprintln!("{} CT(s) must be in the backup: exit {exit}", cts.len());
    }
    Ok(exit)
}

/// One entry of the local dump folder: name, plain file, modification time, size.
type DumpEntry = (String, bool, Option<u64>, Option<u64>);

/// The local dump folder; `None` when it cannot be listed. Links are not followed: a link
/// is not a plain file.
fn list_dumps(dir: &str) -> Option<Vec<DumpEntry>> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).ok()? {
        let entry = entry.ok()?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let meta = fs::symlink_metadata(entry.path()).ok();
        out.push(dump_entry(name, meta.as_ref()));
    }
    Some(out)
}

/// One folder entry from its name and what could be read about it. An entry whose
/// details could not be read is handed on as a file without time or size, so a dump of
/// the site among them makes the answer "could not tell" instead of being skipped
/// (ebb36 N1).
fn dump_entry(name: String, meta: Option<&fs::Metadata>) -> DumpEntry {
    let Some(m) = meta else {
        return (name, true, None, None);
    };
    let mtime = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs());
    (name, m.is_file(), mtime, Some(m.len()))
}

/// The answer to `backup fresh`: (exit status, JSON). Every input is a parameter, so the
/// whole path from the record to the verdict is tested without a host.
fn fresh_answer(code: &str, max_minutes: u32, records: &str, dumps: &str, now: u64) -> (u8, Value) {
    let unknown = |why: &str| {
        (
            3,
            json!({ "site": code, "verdict": why, "update_allowed": false, "max_minutes": max_minutes }),
        )
    };
    let Ok(text) = fs::read_to_string(format!("{records}/{code}.json")) else {
        return unknown("record_unreadable");
    };
    let Ok(rec) = serde_json::from_str::<Value>(&text) else {
        return unknown("record_unreadable");
    };
    let Ok(spec) = spec_from_record(&rec) else {
        return unknown("record_unreadable");
    };
    let floor = match fresh::record_floor(&rec) {
        Ok(t) => t,
        Err(why) => return unknown(why),
    };
    let listed = list_dumps(dumps);
    let files: Option<Vec<DumpFile<'_>>> = listed.as_ref().map(|l| {
        l.iter()
            .map(|(name, is_file, mtime, size)| DumpFile {
                name,
                is_file: *is_file,
                mtime: *mtime,
                size: *size,
            })
            .collect()
    });
    let got = fresh::judge(
        spec.ct,
        Some(floor),
        files.as_deref(),
        now,
        u64::from(max_minutes) * 60,
    );
    let age = match got {
        Fresh::Fresh { age } | Fresh::Stale { age } => Some(age),
        Fresh::NoBackup | Fresh::Unknown(_) => None,
    };
    let exit = match got {
        Fresh::Fresh { .. } => 0,
        Fresh::Stale { .. } | Fresh::NoBackup => 1,
        Fresh::Unknown(_) => 3,
    };
    (
        exit,
        json!({
            "site": code,
            "ct": spec.ct,
            "verdict": got.as_str(),
            "update_allowed": fresh::update_allowed(got),
            "age_seconds": age,
            "max_minutes": max_minutes,
        }),
    )
}

/// `backup fresh <code> [--max-minutes N] [--records dir] [--dumps dir]`.
pub fn fresh_cmd(args: &[String]) -> Result<u8, String> {
    let mut code: Option<&str> = None;
    let mut max_minutes = fresh::DEFAULT_MAX_MINUTES;
    let mut records = RECORDS.to_owned();
    let mut dumps = DUMPS.to_owned();
    let mut it = args.iter();
    let usage = |why: &str| {
        eprintln!("aib-cloud-host backup fresh: {why}");
        Ok(2)
    };
    while let Some(a) = it.next() {
        match a.as_str() {
            "--max-minutes" => match it.next().and_then(|n| n.parse::<u32>().ok()) {
                Some(n) if fresh::max_minutes_ok(n) => max_minutes = n,
                _ => return usage("--max-minutes needs 1 to 10080"),
            },
            "--records" => match it.next() {
                Some(d) => records = d.clone(),
                None => return usage("--records needs a dir"),
            },
            "--dumps" => match it.next() {
                Some(d) => dumps = d.clone(),
                None => return usage("--dumps needs a dir"),
            },
            other if code.is_none() && valid_code(other) => code = Some(other),
            _ => return usage("needs <code> [--max-minutes N] [--records dir] [--dumps dir]"),
        }
    }
    let Some(code) = code else {
        return usage("needs <code>");
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs();
    let (exit, doc) = fresh_answer(code, max_minutes, &records, &dumps, now);
    println!("{doc}");
    Ok(exit)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn the_last_file_names_every_ct_once_or_says_unknown_whole() {
        let mut last = vec![
            (101, backup::Last::Day("2026-11-30".to_owned())),
            (112, backup::Last::None),
        ];
        assert_eq!(last_text(&last), "ct 101 2026-11-30\nct 112 none\n");
        // one CT not known: the whole file says so, no other line is left to be believed
        last.push((118, backup::Last::Unknown));
        assert_eq!(last_text(&last), "unknown\n");
    }

    /// Run by [`the_state_file_is_readable_by_the_gate_whatever_the_umask`] in a child
    /// started under `umask 077` (the umask is the whole process's: never changed here).
    #[test]
    #[ignore = "run only as the child of the umask test"]
    fn umask_child_writes_the_state_file() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let Ok(dir) = std::env::var("AIB_WHOLEW_CHILD_DIR") else {
            return;
        };
        let base = std::path::PathBuf::from(dir);
        fs::set_permissions(&base, fs::Permissions::from_mode(0o755)).unwrap();
        let me = fs::metadata(&base).unwrap().uid();
        let f = base.join("site-facts");
        write_whole_as(f.to_str().unwrap(), "ver 112 6.8.3 8.3.21\n", me).unwrap();
        assert_eq!(
            fs::metadata(&f).unwrap().mode() & 0o777,
            0o644,
            "reason: umask_cut_mode"
        );
    }

    #[test]
    fn the_state_file_is_readable_by_the_gate_whatever_the_umask() {
        let base = std::env::temp_dir().join(format!("wholew-umask-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let exe = std::env::current_exe().unwrap();
        // the test binary's path goes as an argument ($1), never into the shell text
        let out = std::process::Command::new("/bin/sh")
            .args([
                "-c",
                "umask 077 && exec \"$1\" --exact backupcmd::tests::umask_child_writes_the_state_file --ignored --nocapture",
                "sh",
            ])
            .arg(&exe)
            .env("AIB_WHOLEW_CHILD_DIR", &base)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        let _ = fs::remove_dir_all(&base);
        assert!(said.contains("1 passed"), "the child did not run: {said}");
        assert!(
            out.status.success(),
            "{said}{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn the_state_file_is_written_only_into_a_folder_its_owner_alone_writes() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let base = std::env::temp_dir().join(format!("wholew-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        fs::set_permissions(&base, fs::Permissions::from_mode(0o755)).unwrap();
        let me = fs::metadata(&base).unwrap().uid();
        let f = base.join("backup-last");
        let fs_ = f.to_str().unwrap();
        write_whole_as(fs_, "ct 112 none\n", me).unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), "ct 112 none\n");
        assert_eq!(fs::metadata(&f).unwrap().mode() & 0o777, 0o644);
        // a folder others may write to: refused, nothing written
        fs::set_permissions(&base, fs::Permissions::from_mode(0o777)).unwrap();
        assert!(
            write_whole_as(fs_, "x\n", me).is_err(),
            "reason: state_dir_open"
        );
        fs::set_permissions(&base, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(
            state_path("backup-last").as_deref(),
            Some("/var/lib/ez2-host-state/backup-last")
        );
        for bad in ["", "../etc/shadow", "/etc/x", "a/b", "Backup", ".hidden"] {
            assert_eq!(state_path(bad), None, "reason: state_name {bad:?}");
        }
        // a folder of someone else's (root's here is not ours): refused
        assert!(
            write_whole_as(fs_, "x\n", me + 1).is_err(),
            "reason: state_dir_owner"
        );
        // a link planted where the new file goes is not followed
        let victim = base.join("victim");
        fs::write(&victim, "keep").unwrap();
        std::os::unix::fs::symlink(
            &victim,
            base.join(format!(".backup-last.{}.new", std::process::id())),
        )
        .unwrap();
        assert!(
            write_whole_as(fs_, "x\n", me).is_err(),
            "reason: state_tmp_link"
        );
        assert_eq!(fs::read_to_string(&victim).unwrap(), "keep");
        // the folder itself a link: refused
        std::os::unix::fs::symlink(&base, base.with_extension("lnk")).unwrap();
        let via = base.with_extension("lnk").join("backup-last");
        assert!(
            write_whole_as(via.to_str().unwrap(), "x\n", me).is_err(),
            "reason: state_dir_link"
        );
        fs::remove_file(base.with_extension("lnk")).unwrap();
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn remotes() {
        for ok in [
            "r2:ez2-cloud-host-a/platform",
            "b2:bucket/a/b",
            "my_remote:x",
        ] {
            assert!(valid_remote(ok), "{ok}");
        }
        for bad in [
            "",
            "/var/lib/vz",
            "r2:",
            ":bucket",
            "-o:x",
            "r 2:bucket",
            "r2;x:bucket",
            "r2:bucket/../other",
            "r2:bucket path",
            "r2:bucket;rm",
            "r2:bucket --delete-excluded",
        ] {
            assert!(!valid_remote(bad), "{bad:?}");
        }
    }

    /// ebb36, #631 seg. 4 M1: on the first host the listing is refused without RCLONE_BIND.
    #[test]
    fn rclone_runs_with_the_backup_jobs_settings() {
        let text = "# backup\nAGE_RECIPIENT=age1xyz\nREMOTE=r2:ez2-cloud-host-a/platform\n\
                    RCLONE_BIND=203.0.113.90\nexport RCLONE_RETRIES=\"5\"\nRCLONE_BIND=10.0.0.1\n\
                    RCLONE_BIND=203.0.113.90\nRCLONE_S3_ENDPOINT=$ENDPOINT\nRCLONE_lower=x\n\
                    XRCLONE_BIND=192.0.2.4\nRCLONE_EMPTY=\n";
        let env = rclone_env(text);
        assert_eq!(
            env,
            [
                ("RCLONE_RETRIES".to_owned(), "5".to_owned()),
                ("RCLONE_BIND".to_owned(), "203.0.113.90".to_owned()),
            ]
        );
        // a later assignment that cannot be used takes the earlier one with it
        assert_eq!(rclone_env("RCLONE_BIND=192.0.2.4\nRCLONE_BIND=$IP\n"), []);
        // and they reach rclone, next to the fixed arguments
        let cmd = rclone_lsjson("r2:bucket/platform", &env);
        let got: Vec<(String, String)> = cmd
            .get_envs()
            .filter_map(|(k, v)| Some((k.to_str()?.to_owned(), v?.to_str()?.to_owned())))
            .collect();
        assert!(got.contains(&("RCLONE_BIND".to_owned(), "203.0.113.90".to_owned())));
        assert!(got.contains(&("RCLONE_RETRIES".to_owned(), "5".to_owned())));
        assert!(got.contains(&("LC_ALL".to_owned(), "C".to_owned())));
        let args: Vec<_> = cmd.get_args().map(|a| a.to_str().unwrap()).collect();
        assert_eq!(
            args,
            [
                "lsjson",
                "--config",
                "/root/.config/rclone/rclone.conf",
                "--no-modtime",
                "--no-mimetype",
                "r2:bucket/platform"
            ]
        );
    }

    /// ebab8 15:50 (12-02): the hourly timer runs with no HOME, so the config is named on
    /// the command line — the env file's absolute RCLONE_CONFIG, else root's.
    #[test]
    fn rclone_is_told_its_config_and_never_hangs_on_home() {
        let args = |text: &str| -> Vec<String> {
            rclone_lsjson("r2:b/p", &rclone_env(text))
                .get_args()
                .map(|a| a.to_str().unwrap().to_owned())
                .collect()
        };
        let conf = |text: &str| args(text)[2].clone();
        assert_eq!(args("")[1], "--config", "reason: config_flag");
        assert_eq!(
            conf(""),
            "/root/.config/rclone/rclone.conf",
            "reason: root_default"
        );
        assert_eq!(
            conf("RCLONE_CONFIG=/etc/ez2-cloud/rclone.conf\n"),
            "/etc/ez2-cloud/rclone.conf",
            "reason: env_config"
        );
        assert_eq!(
            conf("RCLONE_CONFIG=/a.conf\nRCLONE_CONFIG=\"/b.conf\"\n"),
            "/b.conf",
            "reason: last_wins"
        );
        for bad in ["rclone.conf", "~/x.conf", "/a b.conf"] {
            assert_eq!(
                conf(&format!("RCLONE_CONFIG=\"{bad}\"\n")),
                "/root/.config/rclone/rclone.conf",
                "reason: not_absolute {bad}"
            );
        }
        // the remote stays the last argument, so it is never read as the config's value
        assert_eq!(
            args("").last().map(String::as_str),
            Some("r2:b/p"),
            "reason: remote_last"
        );
    }

    #[test]
    fn a_failed_listing_says_why_masked() {
        let e =
            "\"rclone\" exited exit status: 1: NOTICE: Config file not found - using defaults\n\
                 2026/12/02 07:04:01 ERROR : a middle line\n\
                 2026/12/02 07:04:01 Failed to lsjson: didn't find section in config file";
        assert_eq!(
            rclone_error_line(e),
            "\"rclone\" exited exit status: 1: NOTICE: Config file not found - using defaults | 2026/12/02 07:04:01 Failed to lsjson: didn't find section in config file",
            "reason: first_and_last"
        );
        assert_eq!(
            rclone_error_line("one line\n\n  one line  \n"),
            "one line",
            "reason: last_same_once"
        );
        assert_eq!(
            rclone_error_line("\n  dial tcp 203.0.113.90:443: refused"),
            "dial tcp x.x.x.x:443: refused",
            "reason: ipv4_masked"
        );
        assert_eq!(
            rclone_error_line(
                "dial tcp [2001:db8::1]:443: refused; via 2001:0db8:0:0:0:0:0:2 at 07:04:01"
            ),
            "dial tcp [x:x::x]:443: refused; via x:x::x at 07:04:01",
            "reason: ipv6_masked"
        );
        assert_eq!(
            rclone_error_line("https://0123456789abcdef0123456789abcdef.r2.example.test key AKIAABCDEFGHIJKLMNOP1 v1.68.2"),
            "https://#.r2.example.test key # v1.68.2",
            "reason: long_runs_masked"
        );
        assert_eq!(
            rclone_error_line(&format!("{}\n{}", "a ".repeat(150), "b ".repeat(150)))
                .chars()
                .count(),
            200,
            "reason: capped"
        );
        // a long first line gives way: the last one (the cause) stays whole
        let cut = rclone_error_line(&format!(
            "{}\nFailed to lsjson: bind refused",
            "n ".repeat(150)
        ));
        assert!(
            cut.ends_with(" | Failed to lsjson: bind refused"),
            "reason: last_kept {cut}"
        );
        assert_eq!(cut.chars().count(), 200, "reason: last_kept_capped");
        // masked before it is cut: a key at the cut is gone whole, not half shown
        let key = format!("{}AKIAABCDEFGHIJKLMNOPQRST", "w ".repeat(95));
        assert!(
            !rclone_error_line(&key).contains("AKIA"),
            "reason: mask_before_cut"
        );
        assert_eq!(rclone_error_line(""), "", "reason: empty");
    }

    /// c2f0b L3: what goes to the journal, tested apart from rclone.
    #[test]
    fn a_listing_that_could_not_be_had_leaves_a_note() {
        let (got, note) = listing_or_note(
            "r2:b/p",
            Err("rclone exited 1: Failed to lsjson: 203.0.113.9".into()),
        );
        assert!(got.is_none(), "reason: err_no_listing");
        assert_eq!(
            note.as_deref(),
            Some("backup: listing r2:b/p failed: rclone exited 1: Failed to lsjson: x.x.x.x"),
            "reason: err_note"
        );
        let (got, note) = listing_or_note("r2:b/p", Ok("not json".into()));
        assert!(got.is_none(), "reason: bad_json_no_listing");
        assert_eq!(
            note.as_deref(),
            Some("backup: listing r2:b/p: not rclone's JSON"),
            "reason: bad_json_note"
        );
        let (got, note) = listing_or_note(
            "r2:b/p",
            Ok(r#"[{"Name":"2026-12-02","Size":-1,"IsDir":true}]"#.into()),
        );
        assert_eq!(
            got,
            Some(vec![("2026-12-02".to_owned(), 0, true)]),
            "reason: listing"
        );
        assert_eq!(note, None, "reason: no_note_when_listed");
    }

    #[test]
    fn inline_env_comments_do_not_become_rclone_values() {
        let env = "REMOTE=r2:bucket/platform # the backup listing\n\
                   RCLONE_BIND=192.0.2.4 # the upload source address\n\
                   RCLONE_CONFIG='/path with # hash' # keep the quoted hash\n";
        assert_eq!(remote_from_env(env).as_deref(), Some("r2:bucket/platform"));
        assert_eq!(
            rclone_env(env),
            [
                ("RCLONE_BIND".into(), "192.0.2.4".into()),
                ("RCLONE_CONFIG".into(), "/path with # hash".into()),
            ]
        );

        let empty = "RCLONE_BIND=192.0.2.4\nRCLONE_BIND= # clear it\nRCLONE_EMPTY=\n";
        assert!(rclone_env(empty).is_empty());
        let comment = "  # REMOTE=r2:bucket/ignored\n# RCLONE_BIND=192.0.2.4\n";
        assert_eq!(remote_from_env(comment), None);
        assert!(rclone_env(comment).is_empty());

        // a blank right after `=` ends the value, as bash reads it: `X= v` is no plain
        // assignment (bash would run v) and is not used; it takes an earlier one with it
        let padded = "REMOTE=  r2:bucket/platform # comment\n\
                      RCLONE_RETRIES=3\nRCLONE_RETRIES=  5 # comment\n";
        assert_eq!(
            remote_from_env(padded),
            None,
            "reason: blank_then_word_remote"
        );
        assert!(
            rclone_env(padded).is_empty(),
            "reason: blank_then_word_rclone"
        );
        // the 12-02 shape on the host: an address, blanks, then a comment
        assert_eq!(
            rclone_env("RCLONE_BIND=203.0.113.90  # the bucket token is locked to this\n"),
            [("RCLONE_BIND".to_owned(), "203.0.113.90".to_owned())],
            "reason: inline_comment_bind"
        );
        // no blank before `#`: bash keeps it in the value
        assert_eq!(
            rclone_env("RCLONE_X=a#b\n"),
            [("RCLONE_X".to_owned(), "a#b".to_owned())],
            "reason: hash_in_word"
        );
    }

    #[test]
    fn remote_out_of_the_backup_env() {
        let env = "# backup\nAGE_RECIPIENT=age1xyz\nREMOTE=r2:ez2-cloud-host-a/platform\nKEEP_LOCAL_DAYS=3\n";
        assert_eq!(
            remote_from_env(env).as_deref(),
            Some("r2:ez2-cloud-host-a/platform")
        );
        assert_eq!(
            remote_from_env("export REMOTE=\"b2:bk/p\"\n").as_deref(),
            Some("b2:bk/p")
        );
        assert_eq!(
            remote_from_env("REMOTE='b2:bk/p'\n").as_deref(),
            Some("b2:bk/p")
        );
        // the last assignment wins; one that is not a remote is not used
        assert_eq!(
            remote_from_env("REMOTE=a:b\nREMOTE=c:d\n").as_deref(),
            Some("c:d")
        );
        assert_eq!(remote_from_env("REMOTE=$OTHER/x\n"), None);
        assert_eq!(remote_from_env("#REMOTE=a:b\nXREMOTE=a:b\n"), None);
        assert_eq!(remote_from_env(""), None);
    }

    #[test]
    fn lsjson_listings() {
        let out = r#"[{"Path":"2026-11-10","Name":"2026-11-10","Size":-1,"IsDir":true},
                      {"Path":"x.age","Name":"x.age","Size":12345,"IsDir":false}]"#;
        assert_eq!(
            parse_lsjson(out),
            Some(vec![
                ("2026-11-10".to_owned(), 0, true),
                ("x.age".to_owned(), 12345, false)
            ])
        );
        assert_eq!(parse_lsjson("[]"), Some(Vec::new()));
        assert_eq!(parse_lsjson("Failed to lsjson: directory not found"), None);
        assert_eq!(parse_lsjson(r#"[{"Name":"x"}]"#), None);
        let files = objects(parse_lsjson(out).unwrap());
        assert_eq!(files.len(), 1);
        assert_eq!((files[0].name.as_str(), files[0].size), ("x.age", 12345));
    }

    #[test]
    fn nothing_listed_is_exit_3() {
        let args = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(cmd(&args(&["--remote", "/etc"])), Ok(3));
        assert_eq!(cmd(&args(&["--bogus"])), Ok(3));
        assert_eq!(
            cmd(&args(&[
                "--remote",
                "r2:b/p",
                "--records",
                "/nonexistent/aib-bk"
            ])),
            Ok(3)
        );
        // records that name CTs, a remote nobody can list: every rule unknown, exit 3
        let dir = std::env::temp_dir().join(format!("aib-bk-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("site2.json"),
            r#"{"site":"site2","ct":112,"ip":"10.77.0.12","hosts":"s2.example.test"}"#,
        )
        .unwrap();
        assert_eq!(must_have(&dir.to_string_lossy()).unwrap(), [EDGE_CT, 112]);
        let listed = cmd(&args(&[
            "--remote",
            "nosuchremote-aib-test:b/p",
            "--records",
            &dir.to_string_lossy(),
        ]));
        assert_eq!(listed, Ok(3));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn backup_fresh_answers_from_the_record_and_the_dump_folder() {
        let root = std::env::temp_dir().join(format!("aib-fresh-{}", std::process::id()));
        let records = root.join("sites");
        let dumps = root.join("dump");
        fs::create_dir_all(&records).unwrap();
        fs::create_dir_all(&dumps).unwrap();
        fs::write(
            records.join("site2.json"),
            r#"{"site":"site2","ct":112,"ip":"10.77.0.12","hosts":"s2.example.test","created":"2026-01-01T00:00:00Z"}"#,
        )
        .unwrap();
        let (r, d) = (records.to_string_lossy(), dumps.to_string_lossy());
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let put = |name: &str, secs_ago: u64, body: &[u8]| {
            let p = dumps.join(name);
            fs::write(&p, body).unwrap();
            let t = UNIX_EPOCH + Duration::from_secs(now - secs_ago);
            fs::File::options()
                .write(true)
                .open(&p)
                .unwrap()
                .set_modified(t)
                .unwrap();
        };

        // nothing in the folder yet: no backup, no update
        let (exit, doc) = fresh_answer("site2", 30, &r, &d, now);
        assert_eq!((exit, doc["verdict"].as_str()), (1, Some("no_backup")));
        assert_eq!(doc["update_allowed"], false);
        assert_eq!(doc["ct"], 112);

        // last night's backup only: too old
        put("vzdump-lxc-112-2026_11_11-03_00_05.tar.zst", 3 * 3600, b"x");
        let (exit, doc) = fresh_answer("site2", 30, &r, &d, now);
        assert_eq!((exit, doc["verdict"].as_str()), (1, Some("stale")));

        // a link with a dump's name, to a fresh file, is not a backup in the folder
        #[cfg(unix)]
        {
            fs::write(root.join("elsewhere"), b"x").unwrap();
            std::os::unix::fs::symlink(
                root.join("elsewhere"),
                dumps.join("vzdump-lxc-112-2026_11_11-18_25_05.tar.zst"),
            )
            .unwrap();
            assert_eq!(fresh_answer("site2", 30, &r, &d, now).0, 1);
        }

        // one still being written and another site's fresh one do not count
        put("vzdump-lxc-112-2026_11_11-18_30_05.tar.dat", 60, b"x");
        put("vzdump-lxc-113-2026_11_11-18_30_05.tar.zst", 60, b"x");
        let (exit, _) = fresh_answer("site2", 30, &r, &d, now);
        assert_eq!(exit, 1);

        // a finished one from ten minutes ago: the update may go ahead
        put("vzdump-lxc-112-2026_11_11-18_20_05.tar.zst", 600, b"x");
        let (exit, doc) = fresh_answer("site2", 30, &r, &d, now);
        assert_eq!((exit, doc["verdict"].as_str()), (0, Some("fresh")));
        assert_eq!(doc["update_allowed"], true);
        assert_eq!(doc["age_seconds"], 600);
        // with a five-minute window it is not fresh enough
        assert_eq!(fresh_answer("site2", 5, &r, &d, now).0, 1);

        // what cannot be read is never "allowed"
        let (exit, doc) = fresh_answer("site9", 30, &r, &d, now);
        assert_eq!(
            (exit, doc["verdict"].as_str()),
            (3, Some("record_unreadable"))
        );
        assert_eq!(doc["update_allowed"], false);
        let gone = root.join("nosuchdir");
        let (exit, doc) = fresh_answer("site2", 30, &r, &gone.to_string_lossy(), now);
        assert_eq!(
            (exit, doc["verdict"].as_str()),
            (3, Some("dump_folder_unreadable"))
        );
        fs::write(records.join("site3.json"), "{not json").unwrap();
        assert_eq!(fresh_answer("site3", 30, &r, &d, now).0, 3);

        // the CT number was given to a new site after the fresh dump was made: not its backup
        fs::write(
            records.join("site4.json"),
            format!(
                r#"{{"site":"site4","ct":112,"ip":"10.77.0.12","hosts":"s4.example.test","created":"{}"}}"#,
                fresh::utc_stamp(now - 60)
            ),
        )
        .unwrap();
        let (exit, doc) = fresh_answer("site4", 30, &r, &d, now);
        assert_eq!((exit, doc["verdict"].as_str()), (1, Some("no_backup")));
        // a record without a readable creation time: could not tell
        fs::write(
            records.join("site5.json"),
            r#"{"site":"site5","ct":112,"ip":"10.77.0.12","hosts":"s5.example.test","created":"yesterday"}"#,
        )
        .unwrap();
        let (exit, doc) = fresh_answer("site5", 30, &r, &d, now);
        assert_eq!(
            (exit, doc["verdict"].as_str()),
            (3, Some("site_created_unreadable"))
        );
        // moved by restore --switch onto CT 112 a minute ago: the fresh dump is the earlier site's
        fs::write(
            records.join("site6.json"),
            format!(
                r#"{{"site":"site6","ct":112,"ip":"10.77.0.12","hosts":"s6.example.test","created":"2026-01-01T00:00:00Z","ct_since":"{}"}}"#,
                fresh::utc_stamp(now - 60)
            ),
        )
        .unwrap();
        let (exit, doc) = fresh_answer("site6", 30, &r, &d, now);
        assert_eq!((exit, doc["verdict"].as_str()), (1, Some("no_backup")));
        fs::write(
            records.join("site7.json"),
            r#"{"site":"site7","ct":112,"ip":"10.77.0.12","hosts":"s7.example.test","created":"2026-01-01T00:00:00Z","ct_since":"later"}"#,
        )
        .unwrap();
        let (exit, doc) = fresh_answer("site7", 30, &r, &d, now);
        assert_eq!(
            (exit, doc["verdict"].as_str()),
            (3, Some("ct_since_unreadable"))
        );

        // usage
        let args = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(fresh_cmd(&args(&[])), Ok(2));
        assert_eq!(fresh_cmd(&args(&["site2", "--max-minutes", "0"])), Ok(2));
        assert_eq!(
            fresh_cmd(&args(&["site2", "--max-minutes", "10081"])),
            Ok(2)
        );
        assert_eq!(fresh_cmd(&args(&["site2", "site3"])), Ok(2));
        assert_eq!(fresh_cmd(&args(&["../etc"])), Ok(2));
        assert_eq!(
            fresh_cmd(&args(&["site2", "--records", &r, "--dumps", &d])),
            Ok(0)
        );

        // nothing asked: a week (Andy 11-11 20:13), so a dump from two days ago will do
        fs::write(
            records.join("site8.json"),
            r#"{"site":"site8","ct":118,"ip":"10.77.0.18","hosts":"s8.example.test","created":"2026-01-01T00:00:00Z"}"#,
        )
        .unwrap();
        put(
            "vzdump-lxc-118-2026_11_09-03_00_05.tar.zst",
            2 * 86_400,
            b"x",
        );
        let (r8, d8) = (r.to_string(), d.to_string());
        assert_eq!(
            fresh_cmd(&args(&["site8", "--records", &r8, "--dumps", &d8])),
            Ok(0)
        );
        assert_eq!(
            fresh_cmd(&args(&[
                "site8",
                "--max-minutes",
                "10080",
                "--records",
                &r8,
                "--dumps",
                &d8
            ])),
            Ok(0)
        );
        assert_eq!(
            fresh_cmd(&args(&[
                "site8",
                "--max-minutes",
                "1440",
                "--records",
                &r8,
                "--dumps",
                &d8
            ])),
            Ok(1)
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn an_entry_that_cannot_be_read_spoils_the_answer() {
        let name = "vzdump-lxc-112-2026_11_11-18_30_05.tar.zst".to_owned();
        let e = dump_entry(name.clone(), None);
        assert_eq!(e, (name, true, None, None));
        let files = [DumpFile {
            name: &e.0,
            is_file: e.1,
            mtime: e.2,
            size: e.3,
        }];
        assert_eq!(
            fresh::judge(112, Some(0), Some(&files), 1_000, 1_800),
            Fresh::Unknown("dump_unreadable")
        );
    }
}
