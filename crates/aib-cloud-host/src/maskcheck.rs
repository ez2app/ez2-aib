// SPDX-License-Identifier: Apache-2.0
//! `aib-cloud-host ct mask-check <ct>` / `ct mask-check-all` / `ct mask-status` — the host's
//! root measures, from outside, whether each site CT is masked, and writes it down
//! (`aib_cloud::mask::RESULT_DIR`), so a mask that did not take is seen instead of silent
//! (S23 12-04: the hook's wrapper exits 0 whatever happens; Andy 12-04 20:0x: 甲 — the site
//! starts, the failure is shown).
//!
//! Which CTs (f163c r0 L1): every CT a site record names (not removed, not archived), and
//! every CT whose configuration carries the mask's hook line. A CT a record names
//! but that has no hook line is `fail hook_missing` (a hand-made CT, a restore that lost the
//! line); one that is gone is `fail ct_missing`; a stopped one is `stopped`. When the files
//! the hook mounts are missing they are prepared again on the way (the next start is masked);
//! a CT already running unmasked stays `fail` until it is started again.
//!
//! Nothing is read from inside a CT but what `site verify` already reads there
//! (`sitemaskcmd::still_masked`). Each verdict is one line; the file's time is when.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use aib_cloud::mask;
use serde_json::Value;

use crate::sitecreatecmd::Runner;

/// Site records (`aib_cloud::site`).
pub const RECORDS: &str = "/var/lib/ez2-cloud/sites";
/// The CTs' own configuration files.
const PVE_CONF: &str = "/etc/pve/lxc";
/// The platform's own CTs (one number a line, `#` comments): the only running CTs not
/// measured. Without the file every running CT is measured (ebab8 20:11, f163c r1 L2).
pub const PLATFORM_CTS: &str = "/etc/ez2-cloud/platform-cts";

/// What was measured of one CT.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// `ok <n>`: n covers in place and user namespaces closed.
    Masked(usize),
    /// One of `mask::FAIL_CODES`.
    Fail(&'static str),
    Stopped,
}

impl Verdict {
    /// The result file's one line.
    pub fn line(&self) -> String {
        match self {
            Verdict::Masked(n) => mask::result_ok(*n),
            Verdict::Fail(code) => format!("fail {code}\n"),
            Verdict::Stopped => "stopped\n".to_owned(),
        }
    }
}

/// The main section of a CT's configuration (snapshots come after the first `[`).
fn main_section(conf: &str) -> impl Iterator<Item = &str> {
    conf.lines()
        .take_while(|l| !l.starts_with('['))
        .map(str::trim)
}

/// Whether the configuration carries the mask's hook line.
pub fn has_hook_line(conf: &str) -> bool {
    main_section(conf).any(|l| l == mask::HOOK_LINE)
}

/// The code of a `still_masked` refusal (`mask_userns_open: …` → `mask_userns_open`); any
/// other text is `mask_unchecked`.
/// The measure's answer is "`/proc/pressure/<f>` has nothing over it" and nothing else.
fn psi_only_uncovered(measured: &str) -> bool {
    measured
        .trim()
        .strip_prefix("NOT MASKED /proc/pressure/")
        .and_then(|rest| rest.strip_suffix(" is not covered"))
        .is_some_and(|f| {
            mask::PROC_PSI
                .iter()
                .any(|p| p.strip_prefix("pressure/") == Some(f))
        })
}

fn code_of(why: &str) -> &'static str {
    let head = why.split(':').next().unwrap_or("");
    mask::FAIL_CODES
        .iter()
        .find(|c| **c == head)
        .copied()
        .unwrap_or("mask_unchecked")
}

/// One CT, its configuration as read (`None`: there is none). The covers measured by the
/// host's root, then the user-namespace limit read and tried (`still_masked`).
pub fn check(runner: &mut impl Runner, ct: u32, conf: Option<&str>) -> Verdict {
    let Some(conf) = conf else {
        return Verdict::Fail("ct_missing");
    };
    if !has_hook_line(conf) {
        return Verdict::Fail("hook_missing");
    }
    let status = runner.run(&own(&["pct", "status", &ct.to_string()]));
    match status.as_deref().map(str::trim) {
        Ok("status: stopped") => return Verdict::Stopped,
        Ok("status: running") => {}
        _ => return Verdict::Fail("mask_unchecked"),
    }
    let measured = match runner.run(&crate::sitemaskcmd::measure_argv(ct)) {
        Ok(m) => m,
        Err(_) => return Verdict::Fail("mask_unchecked"),
    };
    let covers = measured
        .trim()
        .strip_prefix("ok ")
        .and_then(|n| n.parse::<usize>().ok())
        .filter(|n| *n > 0);
    let Some(covers) = covers else {
        // b-2: only a pressure file with nothing over it (the first point measured that
        // fails) is its own code: the CT ran through the update and needs a restart. Covered
        // by something else (lxcfs over ours) or covered writable stays mask_not_masked: a
        // restart would not fix it (f163c / 3e53b L1)
        if psi_only_uncovered(&measured) {
            return Verdict::Fail("mask_psi_open");
        }
        return Verdict::Fail("mask_not_masked");
    };
    match crate::sitemaskcmd::still_masked(runner, ct) {
        Ok(()) => Verdict::Masked(covers),
        Err(why) => Verdict::Fail(code_of(&why)),
    }
}

fn own(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|p| (*p).to_owned()).collect()
}

/// The numbers of the platform's own CTs from [`PLATFORM_CTS`]'s text.
pub fn platform_cts(text: &str) -> BTreeSet<u32> {
    text.lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter_map(mask::valid_ct_name)
        .collect()
}

/// The running CTs of `pct list` (VMID Status Lock Name); `None` when it is not that shape.
pub fn running_cts(list: &str) -> Option<Vec<u32>> {
    let mut lines = list.lines().filter(|l| !l.trim().is_empty());
    let Some(header) = lines.next() else {
        return Some(Vec::new());
    };
    if !header.trim_start().starts_with("VMID") {
        return None;
    }
    let mut out = Vec::new();
    for l in lines {
        let mut f = l.split_whitespace();
        let ct = f.next().and_then(mask::valid_ct_name)?;
        if f.next() == Some("running") {
            out.push(ct);
        }
    }
    Some(out)
}

/// Every CT to measure: the CTs of the site records that are not removed or archived,
/// every CT whose configuration carries the mask's hook line, and every running
/// CT that is not the platform's own (`running`, already without those).
pub fn to_check(records: &Path, conf_dir: &Path, running: &[u32]) -> (BTreeSet<u32>, usize) {
    let mut out: BTreeSet<u32> = running.iter().copied().collect();
    // 3e53b N3: a record that cannot be read is counted, not silently skipped
    let mut unreadable = 0;
    if let Ok(dir) = fs::read_dir(records) {
        for e in dir.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("json") {
                continue;
            }
            let Some(rec) = fs::read_to_string(&p)
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            else {
                unreadable += 1;
                continue;
            };
            if rec.get("removed").is_some()
                || matches!(rec["state"].as_str(), Some("archived" | "removed"))
            {
                continue;
            }
            if let Some(ct) = rec["ct"].as_u64().and_then(|c| u32::try_from(c).ok()) {
                out.insert(ct);
            }
        }
    }
    if let Ok(dir) = fs::read_dir(conf_dir) {
        for e in dir.flatten() {
            let name = e.file_name();
            let Some(ct) = name
                .to_str()
                .and_then(|n| n.strip_suffix(".conf"))
                .and_then(mask::valid_ct_name)
            else {
                continue;
            };
            if fs::read_to_string(e.path()).is_ok_and(|c| has_hook_line(&c)) {
                out.insert(ct);
            }
        }
    }
    (out, unreadable)
}

/// Write `<dir>/<ct>/result` as the host's root: the folder made 0755 if it is not there,
/// refused if it is a link or not a directory; the line written to a new file, then renamed
/// over the old one.
pub fn write_result(dir: &Path, ct: u32, v: &Verdict, uid: u32) -> Result<(), String> {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
    let at = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    // 3e53b L2: a folder already there must be the writer's own (`uid`: root on the host) and
    // writable by no one else, or someone else could swap what is under it after the check
    let real_dir = |p: &Path| -> Result<(), String> {
        match fs::symlink_metadata(p) {
            Ok(m) if m.file_type().is_dir() && m.uid() == uid && m.mode() & 0o022 == 0 => Ok(()),
            Ok(m) if m.file_type().is_dir() => Err(format!(
                "{}: not the writer's own or writable by others",
                p.display()
            )),
            Ok(_) => Err(format!("{}: not a directory", p.display())),
            Err(_) => {
                fs::create_dir(p).map_err(|e| at(p, e))?;
                fs::set_permissions(p, fs::Permissions::from_mode(0o755)).map_err(|e| at(p, e))
            }
        }
    };
    if let Some(parent) = dir.parent() {
        if !parent.exists() {
            fs::create_dir_all(parent).map_err(|e| at(parent, e))?;
            fs::set_permissions(parent, fs::Permissions::from_mode(0o755))
                .map_err(|e| at(parent, e))?;
        }
        real_dir(parent)?;
    }
    real_dir(dir)?;
    let own_dir = dir.join(ct.to_string());
    real_dir(&own_dir)?;
    let tmp = own_dir.join("result.new");
    let _ = fs::remove_file(&tmp);
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(&tmp)
        .map_err(|e| at(&tmp, e))?;
    // the mode above is cut by the writer's umask (a unit's UMask=0077, the self-hosted
    // runner's 077): its readers need 0644 whatever it is, so it is set on the open file
    {
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(fs::Permissions::from_mode(0o644))
            .map_err(|e| at(&tmp, e))?;
    }
    std::io::Write::write_all(&mut f, v.line().as_bytes()).map_err(|e| at(&tmp, e))?;
    drop(f);
    fs::rename(&tmp, own_dir.join("result")).map_err(|e| at(&tmp, e))
}

/// Whether the files the hook mounts for `ct` are all there.
fn prepared(ct: u32) -> bool {
    let base = PathBuf::from(format!("{}/{ct}", mask::PREPARED));
    ["empty", "none", "cpuinfo", "cpu"]
        .iter()
        .all(|n| base.join(n).exists())
}

/// `ct mask-check <ct>`: measure one CT, write it down, print the line.
pub fn check_one(ct: u32) -> Result<u8, String> {
    let conf = fs::read_to_string(format!("{PVE_CONF}/{ct}.conf")).ok();
    if conf.is_some() && !prepared(ct) {
        let _ = crate::maskcmd::prepare(ct, Path::new(mask::PREPARED), Path::new(PVE_CONF));
    }
    let v = check(&mut crate::sitecreatecmd::HostRunner, ct, conf.as_deref());
    write_result(Path::new(mask::RESULT_DIR), ct, &v, 0)?;
    print!("{ct} {}", v.line());
    Ok(u8::from(!matches!(
        v,
        Verdict::Masked(_) | Verdict::Stopped
    )))
}

/// The reason code of a failed [`crate::maskcmd::prepare`]: `conf_unreadable` when the CT's
/// configuration could not be read (`/etc/pve` not yet mounted by pmxcfs, or the CT gone),
/// `prepare_failed` otherwise.
pub fn prepare_code(why: &str) -> &'static str {
    if why.starts_with("conf:") {
        "conf_unreadable"
    } else {
        "prepare_failed"
    }
}

/// `ct mask-prepare-all` (before guests start): the files the hook mounts, prepared for every
/// site record's CT and every CT carrying the hook line; each CT on its own. One that cannot
/// be prepared is printed with its reason code and the exit is 1 (ebab8 20:30), so the
/// service shows failed; nothing requires the unit, so that never holds up the host's start.
pub fn prepare_all() -> Result<u8, String> {
    let mut bad = 0;
    if fs::read_dir(PVE_CONF).is_err() {
        println!("pve config absent ({PVE_CONF})");
        bad = 1;
    }
    let (cts, unreadable) = to_check(Path::new(RECORDS), Path::new(PVE_CONF), &[]);
    if unreadable > 0 {
        println!("records unreadable {unreadable}");
        bad = 1;
    }
    for ct in cts {
        match crate::maskcmd::prepare(ct, Path::new(mask::PREPARED), Path::new(PVE_CONF)) {
            Ok(n) => println!("{ct} prepared {n}"),
            Err(why) => {
                println!("{ct} fail {} {why}", prepare_code(&why));
                bad = 1;
            }
        }
    }
    Ok(bad)
}

/// `ct mask-check-all`: every CT of [`to_check`]. Exit 1 when any CT is not masked, a
/// result cannot be written, a record cannot be read or the running list is unknown.
pub fn check_all() -> Result<u8, String> {
    // f163c r2 N1: no list at all is said (every platform CT is then measured and red)
    let platform = match fs::read_to_string(PLATFORM_CTS) {
        Ok(t) => platform_cts(&t),
        Err(_) => {
            println!("platform list absent ({PLATFORM_CTS})");
            BTreeSet::new()
        }
    };
    let mut runner = crate::sitecreatecmd::HostRunner;
    // a list that cannot be read is said and the rest still measured (f163c r1 L2: a gap
    // that is seen)
    let listed = runner
        .run(&own(&["pct", "list"]))
        .ok()
        .and_then(|l| running_cts(&l));
    let running: Vec<u32> = listed
        .clone()
        .unwrap_or_default()
        .into_iter()
        .filter(|c| !platform.contains(c))
        .collect();
    match &listed {
        Some(l) => println!(
            "running {} platform-skipped {}",
            l.len(),
            l.len() - running.len()
        ),
        None => println!("running unknown (pct list unreadable): only records and hooked CTs"),
    }
    let (cts, unreadable) = to_check(Path::new(RECORDS), Path::new(PVE_CONF), &running);
    if unreadable > 0 {
        println!("records unreadable {unreadable}");
    }
    let mut bad = u8::from(listed.is_none() || unreadable > 0);
    let mut book = String::new();
    for ct in cts {
        let conf = fs::read_to_string(format!("{PVE_CONF}/{ct}.conf")).ok();
        if conf.is_some() && !prepared(ct) {
            let _ = crate::maskcmd::prepare(ct, Path::new(mask::PREPARED), Path::new(PVE_CONF));
        }
        let v = check(&mut crate::sitecreatecmd::HostRunner, ct, conf.as_deref());
        // 3e53b L1: one CT that cannot be written down does not stop the round
        book.push_str(&mask::book_line(ct, &v.line()));
        if let Err(why) = write_result(Path::new(mask::RESULT_DIR), ct, &v, 0) {
            println!("{ct} fail write_failed {why}");
            bad = 1;
            continue;
        }
        print!("{ct} {}", v.line());
        if !matches!(v, Verdict::Masked(_) | Verdict::Stopped) {
            bad = 1;
        }
    }
    // ebab8 20:43 第 3 項: the whole round in one file the gate reads (an empty round too: its
    // time says the check ran)
    if let Err(why) = write_book(Path::new(mask::BOOK_DIR), &book, 0) {
        println!("book fail write_failed {why}");
        bad = 1;
    }
    Ok(bad)
}

/// `<dir>/site-mask` written whole as the host's root: the folder must already be there, a real
/// folder, the writer's own and writable by no one else (it is the gate's state folder, made by
/// the install; never made here); the text written to a new file beside it, 0644, then renamed
/// over the old one, so the gate never reads half a round.
pub fn write_book(dir: &Path, text: &str, uid: u32) -> Result<(), String> {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let at = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    match fs::symlink_metadata(dir) {
        Ok(m) if m.file_type().is_dir() && m.uid() == uid && m.mode() & 0o022 == 0 => {}
        Ok(_) => {
            return Err(format!(
                "{}: not a folder of the writer's own that only it can write",
                dir.display()
            ))
        }
        Err(e) => return Err(at(dir, e)),
    }
    // 3e53b faabe75b80 N1: two rounds at once (the timer and a hand run) each write their own
    // file; the last rename wins whole
    let tmp = dir.join(format!("{}.new.{}", mask::BOOK_NAME, std::process::id()));
    let _ = fs::remove_file(&tmp);
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(&tmp)
        .map_err(|e| at(&tmp, e))?;
    // the mode above is cut by the writer's umask (a unit's UMask=0077, the self-hosted
    // runner's 077): its readers need 0644 whatever it is, so it is set on the open file
    {
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(fs::Permissions::from_mode(0o644))
            .map_err(|e| at(&tmp, e))?;
    }
    std::io::Write::write_all(&mut f, text.as_bytes()).map_err(|e| at(&tmp, e))?;
    f.sync_all().map_err(|e| at(&tmp, e))?;
    drop(f);
    fs::rename(&tmp, dir.join(mask::BOOK_NAME)).map_err(|e| at(&tmp, e))
}

/// `ct mask-status`: every result written, with its age in seconds; prints, changes nothing.
pub fn status(dir: &Path, now: u64) -> String {
    let mut rows: Vec<(u32, String)> = Vec::new();
    if let Ok(d) = fs::read_dir(dir) {
        for e in d.flatten() {
            let Some(ct) = e.file_name().to_str().and_then(mask::valid_ct_name) else {
                continue;
            };
            let p = e.path().join("result");
            let line = fs::read_to_string(&p).unwrap_or_default();
            let age = fs::metadata(&p)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or("?".to_owned(), |t| {
                    now.saturating_sub(t.as_secs()).to_string()
                });
            let line = line.lines().next().unwrap_or("none").to_owned();
            rows.push((ct, format!("{ct} {line} {age}s\n")));
        }
    }
    rows.sort();
    rows.into_iter().map(|r| r.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Host {
        status: &'static str,
        measured: &'static str,
        userns: &'static str,
        tried: &'static str,
        ran: Vec<String>,
    }

    impl Runner for Host {
        fn run(&mut self, argv: &[String]) -> Result<String, String> {
            let line = argv.join(" ");
            self.ran.push(line.clone());
            if line.starts_with("pct status") {
                return Ok(self.status.to_owned());
            }
            if line.contains("mask-measure") {
                return Ok(self.measured.to_owned());
            }
            if line.contains(mask::USERNS_LIMIT) {
                return Ok(self.userns.to_owned());
            }
            if line.contains("exec") {
                return Ok(self.tried.to_owned());
            }
            Err(format!("unexpected {line}"))
        }
    }

    fn host(status: &'static str, measured: &'static str, tried: &'static str) -> Host {
        Host {
            status,
            measured,
            userns: "0\n",
            tried,
            ran: Vec::new(),
        }
    }

    fn conf(hook: bool) -> String {
        let mut c = "arch: amd64\ncores: 2\nhostname: s-abc123\n".to_owned();
        if hook {
            c.push_str(mask::HOOK_LINE);
            c.push('\n');
        }
        c.push_str("[snap1]\n");
        c
    }

    #[test]
    fn a_ct_without_the_hook_or_gone_is_a_failure_not_silence() {
        // f163c r0 L1: a hand-made CT or a restore that lost the line
        let mut h = host("status: running\n", "ok 40\n", "refused\n");
        assert_eq!(
            check(&mut h, 123, Some(&conf(false))),
            Verdict::Fail("hook_missing"),
            "reason: hook_missing"
        );
        assert_eq!(check(&mut h, 123, None), Verdict::Fail("ct_missing"));
        assert!(h.ran.is_empty(), "reason: nothing_run {:?}", h.ran);
        // a hook line under a snapshot is not the CT's own
        let snap_only = "cores: 2\n[snap1]\n".to_owned() + mask::HOOK_LINE + "\n";
        assert!(!has_hook_line(&snap_only), "reason: snapshot_line");
    }

    #[test]
    fn measured_by_the_host_masked_unmasked_and_stopped() {
        let mut h = host("status: running\n", "ok 40\n", "refused\n");
        assert_eq!(check(&mut h, 123, Some(&conf(true))), Verdict::Masked(40));
        let mut h = host(
            "status: running\n",
            "NOT MASKED /x not prepared\n",
            "refused\n",
        );
        assert_eq!(
            check(&mut h, 123, Some(&conf(true))),
            Verdict::Fail("mask_not_masked"),
            "reason: not_masked"
        );
        let mut h = host(
            "status: running\n",
            "NOT MASKED /proc/pressure/io is not covered\n",
            "refused\n",
        );
        assert_eq!(
            check(&mut h, 123, Some(&conf(true))),
            Verdict::Fail("mask_psi_open"),
            "reason: psi_open"
        );
        for other in [
            "NOT MASKED /proc/pressure/io is not covered by lxcfs\n",
            "NOT MASKED /proc/pressure/memory is covered writable\n",
        ] {
            let mut h = host("status: running\n", other, "refused\n");
            assert_eq!(
                check(&mut h, 123, Some(&conf(true))),
                Verdict::Fail("mask_not_masked"),
                "reason: psi_covered_by_other {other}"
            );
        }
        let mut h = host(
            "status: running\n",
            "NOT MASKED /proc/mdstat is not covered (/proc/pressure/io too)\n",
            "refused\n",
        );
        assert_eq!(
            check(&mut h, 123, Some(&conf(true))),
            Verdict::Fail("mask_not_masked"),
            "reason: other_first_not_psi"
        );
        let mut h = host("status: running\n", "ok 40\n", "made\n");
        assert_eq!(
            check(&mut h, 123, Some(&conf(true))),
            Verdict::Fail("mask_userns_open"),
            "reason: userns_open"
        );
        let mut h = host("status: stopped\n", "ok 40\n", "refused\n");
        assert_eq!(check(&mut h, 123, Some(&conf(true))), Verdict::Stopped);
        let mut h = host("weird\n", "ok 40\n", "refused\n");
        assert_eq!(
            check(&mut h, 123, Some(&conf(true))),
            Verdict::Fail("mask_unchecked"),
            "reason: unknown_status"
        );
        assert_eq!(code_of("nonsense: x"), "mask_unchecked");
    }

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "maskcheck-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        fs::create_dir_all(&d).unwrap_or(());
        d
    }

    #[test]
    fn which_cts_records_and_hooked_configs_not_removed_or_archived() {
        let d = scratch("which");
        let (rec, conf_dir) = (d.join("sites"), d.join("lxc"));
        fs::create_dir_all(&rec).unwrap_or(());
        fs::create_dir_all(&conf_dir).unwrap_or(());
        let w = |p: PathBuf, t: &str| fs::write(p, t).unwrap_or(());
        w(rec.join("s-a.json"), r#"{"ct":123,"state":"active"}"#);
        w(
            rec.join("s-b.json"),
            r#"{"ct":124,"removed":"20261204T000000Z"}"#,
        );
        w(rec.join("s-c.json"), r#"{"ct":125,"state":"archived"}"#);
        w(conf_dir.join("130.conf"), &conf(true));
        w(
            conf_dir.join("131.conf"),
            "cores: 1\nhookscript: local:snippets/x\n",
        );
        w(conf_dir.join("101.conf"), &conf(false));
        w(rec.join("s-d.json"), "not json");
        let (got, unreadable) = to_check(&rec, &conf_dir, &[]);
        assert_eq!(unreadable, 1, "reason: bad_record_counted");
        let got: Vec<u32> = got.into_iter().collect();
        assert_eq!(got, vec![123, 130], "reason: which_cts");
        // ebab8 20:11: a running CT with neither a record nor a hook is measured too, the
        // platform's own are not
        let list = "VMID       Status     Lock         Name\n101        running                 fw\n140        running                 handmade\n141        stopped                 off\n";
        let platform = platform_cts("101 # the firewall\n\nx\n");
        let running: Vec<u32> = running_cts(list)
            .unwrap_or_default()
            .into_iter()
            .filter(|c| !platform.contains(c))
            .collect();
        assert_eq!(running, vec![140], "reason: running_not_platform");
        let got: Vec<u32> = to_check(&rec, &conf_dir, &running).0.into_iter().collect();
        assert_eq!(got, vec![123, 130, 140], "reason: running_scanned");
        assert_eq!(running_cts("garbage\n"), None, "reason: not_a_list");
        assert_eq!(running_cts(""), Some(Vec::new()));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn the_result_is_one_line_in_a_real_folder_and_status_reads_it() {
        let d = scratch("write");
        let dir = d.join("mask");
        let me = {
            use std::os::unix::fs::MetadataExt;
            fs::metadata(&d).map_or(u32::MAX, |m| m.uid())
        };
        assert!(write_result(&dir, 123, &Verdict::Fail("hook_missing"), me).is_ok());
        assert!(write_result(&dir, 124, &Verdict::Masked(40), me).is_ok());
        {
            use std::os::unix::fs::PermissionsExt;
            let m = fs::metadata(dir.join("124").join("result")).unwrap();
            assert_eq!(
                m.permissions().mode() & 0o777,
                0o644,
                "reason: result_readable_whatever_the_umask"
            );
        }
        // 3e53b L2: a folder not the writer's own, or that others can write, is refused
        assert!(
            write_result(&dir, 126, &Verdict::Stopped, me.wrapping_add(1)).is_err(),
            "reason: not_own"
        );
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o777));
            let others = write_result(&dir, 127, &Verdict::Stopped, me);
            let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o755));
            assert!(others.is_err(), "reason: others_write");
        }
        let got = fs::read_to_string(dir.join("123/result")).unwrap_or_default();
        assert_eq!(got, "fail hook_missing\n", "reason: one_line");
        assert!(!mask::result_is_masked(Some(&got)));
        assert!(mask::result_is_masked(Some(
            &fs::read_to_string(dir.join("124/result")).unwrap_or_default()
        )));
        let s = status(&dir, u64::MAX / 2);
        assert!(
            s.starts_with("123 fail hook_missing "),
            "reason: status {s}"
        );
        assert!(s.contains("\n124 ok 40 "), "reason: status_ok {s}");
        // a link where the CT's folder goes is refused, nothing written through it
        #[cfg(unix)]
        {
            let elsewhere = d.join("elsewhere");
            fs::create_dir_all(&elsewhere).unwrap_or(());
            let _ = std::os::unix::fs::symlink(&elsewhere, dir.join("125"));
            assert!(
                write_result(&dir, 125, &Verdict::Stopped, me).is_err(),
                "reason: link"
            );
            assert!(!elsewhere.join("result").exists());
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn the_round_is_one_book_the_gate_reads_whole_or_not_at_all() {
        // ebab8 20:43 第 3 項: every verdict of the round in one file, written whole
        let d = scratch("book");
        let me = {
            use std::os::unix::fs::MetadataExt;
            fs::metadata(&d).map_or(u32::MAX, |m| m.uid())
        };
        let mut text = String::new();
        text.push_str(&mask::book_line(115, &Verdict::Masked(169).line()));
        text.push_str(&mask::book_line(
            116,
            &Verdict::Fail("mask_userns_open").line(),
        ));
        text.push_str(&mask::book_line(118, &Verdict::Stopped.line()));
        // another round's file being written (3e53b N1) does not stop this one
        // (a name only one writer at a time can use would be taken: a folder there cannot be removed)
        let others = [
            d.join(format!("{}.new", mask::BOOK_NAME)),
            d.join(format!("{}.new.1", mask::BOOK_NAME)),
        ];
        for o in &others {
            fs::create_dir(o).unwrap();
        }
        assert!(
            write_book(&d, &text, me).is_ok(),
            "reason: other_round_writing"
        );
        for o in &others {
            let _ = fs::remove_dir(o);
        }
        let got = fs::read_to_string(d.join(mask::BOOK_NAME)).unwrap_or_default();
        assert_eq!(
            got, "mask 115 ok 169\nmask 116 fail mask_userns_open\nmask 118 stopped\n",
            "reason: book_shape"
        );
        assert_eq!(
            mask::book_read(&got),
            Some(vec![
                (115, "ok".to_owned()),
                (116, "fail mask_userns_open".to_owned()),
                (118, "stopped".to_owned())
            ]),
            "reason: book_read"
        );
        assert!(
            !d.join(format!("{}.new.{}", mask::BOOK_NAME, std::process::id()))
                .exists(),
            "reason: renamed"
        );
        // a folder not the writer's own, or that others can write, or a link, is refused
        assert!(
            write_book(&d, &text, me.wrapping_add(1)).is_err(),
            "reason: not_own"
        );
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&d, fs::Permissions::from_mode(0o777));
            let others = write_book(&d, &text, me);
            let _ = fs::set_permissions(&d, fs::Permissions::from_mode(0o755));
            assert!(others.is_err(), "reason: others_write");
        }
        let link = d.join("linked");
        let _ = std::os::unix::fs::symlink(&d, &link);
        assert!(write_book(&link, &text, me).is_err(), "reason: link");
        assert!(
            write_book(&d.join("absent"), &text, me).is_err(),
            "reason: never_made"
        );
        // a book with any line out of shape is unread whole
        for bad in [
            "mask 115 ok 0\n",
            "mask 115 fail made_up\n",
            "mask 99 stopped\n",
            "mask 115 ok 3\nmask 115 stopped\n",
            "mask 115 masked\n",
            "ver 115 6.4 8.2\n",
        ] {
            assert_eq!(mask::book_read(bad), None, "reason: unread {bad}");
        }
        assert_eq!(mask::book_read(""), Some(vec![]), "reason: empty_round");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn boot_preparation_never_holds_up_the_host_and_no_hookscript() {
        // 3e53b / ebab8 20:16: before the guests, never a failed boot, never a hookscript
        let u = mask::PREPARE_SERVICE;
        assert!(
            u.contains("Before=pve-guests.service"),
            "reason: before_guests"
        );
        // ebab8 20:30: a configuration that cannot be read is named, not lumped in
        assert_eq!(
            prepare_code("conf: No such file or directory"),
            "conf_unreadable"
        );
        assert_eq!(
            prepare_code("no cores: in the container's configuration"),
            "prepare_failed"
        );
        // 3e53b r3 L4: /etc/pve is mounted by pmxcfs; before it every prepare fails
        assert!(
            u.contains("After=pve-cluster.service local-fs.target\n"),
            "reason: after_pmxcfs"
        );
        // f163c r5 L1: a failure must show (no `-`), and must not hold the guests back
        // (ordering only: nothing requires or binds to it)
        assert!(
            u.contains("\nExecStart=/usr/bin/timeout 300 "),
            "reason: failure_shows"
        );
        assert!(
            !u.contains("Requires=")
                && !u.contains("Requisite=")
                && !u.contains("BindsTo=")
                && !u.contains("RequiredBy="),
            "reason: never_holds_up"
        );
        assert!(u.contains("ct mask-prepare-all"));
        assert!(!mask::FAIL_CODES
            .iter()
            .any(|c| c.contains("snippet") || c.contains("hook_changed")));
    }

    /// The book the gate reads (as another account) is 0644 whatever the writer's umask.
    #[test]
    fn the_book_is_readable_whatever_the_umask() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let d = std::env::temp_dir().join(format!("aib-maskbook-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        fs::set_permissions(&d, fs::Permissions::from_mode(0o755)).unwrap();
        let me = fs::metadata(&d).unwrap().uid();
        write_book(&d, "115 ok\n", me).unwrap();
        let m = fs::metadata(d.join(mask::BOOK_NAME)).unwrap();
        let _ = fs::remove_dir_all(&d);
        assert_eq!(
            m.permissions().mode() & 0o777,
            0o644,
            "reason: book_readable_whatever_the_umask"
        );
    }
}
