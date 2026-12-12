// SPDX-License-Identifier: Apache-2.0
//! `aib-cloud-host host-swap`: this build puts itself in place of the host program, the way
//! the HOSTNEXT swap sheets did it in bash (r5, 12-11), so that the sheet is a thin shell
//! (5b560 12-12 丙: the snapshot comparison, the timed undo, the lock and the build-info check
//! move into the program; the comparison rule is code, not a perl filter).
//!
//! ```text
//! aib-cloud-host host-swap check --old-sha <64 hex> --new-sha <64 hex> --commit <40 hex> [--known "<id> …"]
//! aib-cloud-host host-swap apply --old-sha <64 hex> --new-sha <64 hex> --commit <40 hex> --undo-min <3..=30> [--known "<id> …"]
//! aib-cloud-host host-swap undo <kept dir> --sha <64 hex>        (what the undo timer runs)
//! ```
//!
//! The sheet sends this binary to the host, checks its sha256 there, and runs it from where it
//! landed. It is the new build: it checks that its own bytes (`/proc/self/exe`) are `--new-sha`
//! and that it says `--commit` with `dirty=0`, and it reads the host program now in place
//! (`/usr/local/sbin/aib-cloud-host`, `--old-sha`) only by running it.
//!
//! The steps, each as in r5 (`B0`…`B7` are printed, so a log reads like r5's):
//!
//! * **B0**, reads only (`check` and `apply`): run as root; no undo timer of an earlier sheet is
//!   waiting or running; the host program is a plain file: `--new-sha` ⇒ `ALREADY-THERE`
//!   (owner and mode must be `0:0 755`), else it must be `--old-sha` with `0:0 755`; nobody is
//!   working with the host program (`host.lock`, or a process running `aib-cloud-host` with a
//!   working word, up to 30 s); `/`, `/var`, `/var/lib` and the stopped list as the new program
//!   needs them; nothing is half done and no plan the program now in place made is lying about
//!   ([`work`]: `op status`, page operations, the plan files; `--known` ids are said, not
//!   stopped on); the rosters and the sites are read and the old build's [`snap`] is whole.
//! * **B1** (`apply`): a kept folder `/var/lib/ez2-sheet-hostswap/<UTC stamp>` (root, 700), this
//!   binary copied into `new/` and run from there (`--version`, `build-info`: a folder on a
//!   `noexec` file system stops here).
//! * **B1b** (`apply`): the empty stopped list `ez2-stopped-v1` when there is none.
//! * **B2**: the new build's snapshot, compared with the old one's by [`compare`].
//!   `check` ends here: `CHECK-OK`.
//! * **B3**: the old binary kept in the folder (`--old-sha`).
//! * **B4**: the undo timer, before any change: `systemd-run --on-active=<n>m` runs the kept new
//!   binary with `host-swap undo <folder> --sha <new>` ([`undo`]); the check for old undo
//!   timers must see it.
//! * **B5**: nobody started to work meanwhile; the new bytes staged next to the host program
//!   with its owner and mode, the old file kept as `.prev`, one rename.
//! * **B6**: read back from the real place; a roster somebody changed meanwhile is compared with
//!   what the kept old build says now.
//! * **B7**: under the folder's lock: the timer has not fired, the program is still the new one,
//!   `CANCELLED` written, then the timer stopped. `SWAP-OK`.
//!
//! Any stop after B4 puts the old binary back first ([`undo`] under the lock), then cancels the
//! timer: `ROLLED-BACK`; if that fails, `UNDO-FAILED` and the timer stays armed.
//!
//! Exit codes, as the r5 sheet maps them: 0 `SWAP-OK` / `ALREADY-THERE` / `CHECK-OK`; 10
//! `STOPPED-BEFORE-CHANGE` (only the empty stopped list may have been made); 50 `ROLLED-BACK`;
//! 60 `UNDO-FAILED`; 64 usage. `undo`: 0 put back or nothing to do, 2 not put back, 3 another
//! program is there (left as it is), 4 not the binary the timer was armed with.
//!
//! Two things a sheet must know: `check` on a host without the stopped list always stops at B2
//! (the new build refuses to read rosters without it; `apply` makes the empty list first, B1b); and
//! host-swap is run directly, never wrapped (`timeout … aib-cloud-host host-swap`): a wrapper's
//! command line names `aib-cloud-host host-swap` too and is counted as at work (aeb5c N1, N2).
//!
//! Differences from r5, on purpose: the process check reads `/proc` itself, and counts a second
//! `host-swap` (another sheet, or an undo running) as at work; the comparison is [`compare`]
//! (r5 took `--key` away first: that build added it, this one changes no roster line).
//! Linux host only.

use crate::probe::Ran;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const USAGE: &str = "usage: aib-cloud-host host-swap check --old-sha <64 hex> --new-sha <64 hex> --commit <40 hex> [--known \"<id> …\"] | host-swap apply … --undo-min <3..=30> | host-swap undo <kept dir> --sha <64 hex>";

/// The first line of the stopped list the new program reads (`stoplist`).
const STOPPED_HEAD: &str = "ez2-stopped-v1\n";
/// Our own devsite, for the two refused key calls in the snapshot.
const PROBE_SITE: &str = "s-0kp9ho";
/// What a process running the host program with one of these words is doing: the swap waits.
/// `customer` and `roster` are left out (a customer's connection may stay; the swap reads
/// rosters itself). `host-swap`: another sheet, or an undo running.
const BUSY_WORDS: [&str; 11] = [
    "site",
    "site-op-run",
    "restore",
    "backup",
    "ct",
    "edge",
    "op",
    "probe",
    "self-update",
    "root-password",
    "host-swap",
];
/// A page operation younger than this may still be taken up by a worker (900 s in the program).
const PAGE_OP_YOUNG: u64 = 960;
/// Plan files larger than this are not read.
const PLAN_FILE_MAX: u64 = 2_000_000;
/// How long the plan files may be looked for.
const WORK_TIME: Duration = Duration::from_secs(120);
/// Each call of a build in a snapshot.
const CALL_TIME: Duration = Duration::from_secs(20);

/// Every place the swap reads or writes. [`Places::host`] is the real host; tests use a folder.
#[derive(Debug, Clone)]
pub struct Places {
    pub hc: PathBuf,
    pub rosters: PathBuf,
    pub customers: PathBuf,
    pub stopped_dir: PathBuf,
    /// Each must be a folder only its owner (root) may write in, for the stopped list to be read.
    pub root_dirs: Vec<PathBuf>,
    /// Where `ez2-sheet-*` folders are (plans may lie in them) and the kept folder goes.
    pub var_lib: PathBuf,
    pub host_lock: PathBuf,
    pub proc_root: PathBuf,
    pub self_exe: PathBuf,
    pub journals: PathBuf,
    pub page_store: PathBuf,
    pub page_results: PathBuf,
    /// Looked through for plan files, with the `ez2-sheet-*` folders under [`Places::var_lib`].
    pub plan_dirs: Vec<PathBuf>,
    pub systemd_run: PathBuf,
    pub systemctl: PathBuf,
    /// The owner every root file here has: `(0, 0)` on the host.
    pub owner: (u32, u32),
    /// What this build says: `--version` and `build-info`.
    pub version_line: String,
    pub build_info: String,
}

impl Places {
    pub fn host() -> Self {
        let p = PathBuf::from;
        Places {
            hc: p("/usr/local/sbin/aib-cloud-host"),
            rosters: p("/etc/ez2-cloud/rosters"),
            customers: p("/etc/ez2/customers"),
            stopped_dir: p("/var/lib/ez2-stopped"),
            root_dirs: vec![p("/"), p("/var"), p("/var/lib")],
            var_lib: p("/var/lib"),
            host_lock: p(crate::opstore::LOCK_FILE),
            proc_root: p("/proc"),
            self_exe: p("/proc/self/exe"),
            journals: p(crate::opstore::OPS_DIR),
            page_store: p("/var/lib/ez2-host-gate/site-ops"),
            page_results: p("/var/lib/ez2-host-state/site-ops"),
            plan_dirs: vec![
                p("/root"),
                p("/tmp"),
                p("/var/tmp"),
                p("/var/lib/aib-cloud"),
                p("/var/lib/ez2-cloud"),
                p("/var/lib/ez2-host-state"),
            ],
            systemd_run: p("/usr/bin/systemd-run"),
            systemctl: p("/usr/bin/systemctl"),
            owner: (0, 0),
            version_line: crate::update::own_version_line(),
            build_info: crate::update::BUILD_INFO.to_owned(),
        }
    }

    fn keep_root(&self) -> PathBuf {
        self.var_lib.join("ez2-sheet-hostswap")
    }

    fn stopped_list(&self) -> PathBuf {
        self.stopped_dir.join("list")
    }

    fn with_suffix(&self, s: &str) -> PathBuf {
        PathBuf::from(format!("{}{s}", self.hc.display()))
    }
}

/// The clock and the children: real on the host, made up in tests.
pub trait Sys {
    /// Run a child once.
    fn run_once(&mut self, argv: &[String], time: Duration) -> Ran;
    /// Run a child; a program file just written may still be held open for writing by a
    /// child another thread forked meanwhile (`ETXTBSY` until that child execs): asked again,
    /// up to five times, a second apart.
    fn run(&mut self, argv: &[String], time: Duration) -> Ran {
        let mut r = self.run_once(argv, time);
        for _ in 0..4 {
            if !(r.rc == 127 && r.err.contains("Text file busy")) {
                break;
            }
            self.pause(1);
            r = self.run_once(argv, time);
        }
        r
    }
    /// Wait about `secs` seconds (through a child: ADR 0005, this program has no timers).
    fn pause(&mut self, secs: u64);
    fn now(&self) -> u64;
    /// Seconds since the swap started, for the undo time budget.
    fn elapsed(&self) -> u64;
    fn is_root(&self) -> bool;
    /// One line of what the swap says (standard output on the host).
    fn say(&mut self, line: &str);
}

macro_rules! say {
    ($sys:expr, $($a:tt)*) => {
        $sys.say(&format!($($a)*))
    };
}

pub struct HostSys {
    started: Instant,
}

impl Sys for HostSys {
    fn run_once(&mut self, argv: &[String], time: Duration) -> Ran {
        let Some((prog, rest)) = argv.split_first() else {
            return Ran {
                rc: 127,
                out: String::new(),
                err: String::new(),
            };
        };
        let mut cmd = Command::new(prog);
        cmd.args(rest).env("LC_ALL", "C");
        crate::probe::run_rc(&mut cmd, time)
    }

    fn pause(&mut self, secs: u64) {
        if let Ok(mut child) = Command::new("/usr/bin/sleep").arg(secs.to_string()).spawn() {
            let _ = crate::probe::wait_with_timeout(&mut child, Duration::from_secs(secs + 5));
        }
    }

    fn now(&self) -> u64 {
        crate::probe::unix_now()
    }

    fn elapsed(&self) -> u64 {
        self.started.elapsed().as_secs()
    }

    fn is_root(&self) -> bool {
        nix::unistd::geteuid().is_root()
    }

    fn say(&mut self, line: &str) {
        println!("{line}");
    }
}

// ------------------------------------------------------------------ arguments

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    Check(Want),
    Apply(Want, u64),
    Undo { dir: PathBuf, sha: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Want {
    pub old_sha: String,
    pub new_sha: String,
    pub commit: String,
    pub known: BTreeSet<String>,
}

fn hex_of(s: &str, n: usize) -> bool {
    s.len() == n
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn known_id(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".:_-".contains(&b))
}

pub fn parse(args: &[String]) -> Option<Ask> {
    let (word, rest) = args.split_first()?;
    if word == "undo" {
        let [dir, flag, sha] = rest else { return None };
        if flag != "--sha" || !hex_of(sha, 64) || !dir.starts_with('/') {
            return None;
        }
        return Some(Ask::Undo {
            dir: PathBuf::from(dir),
            sha: sha.clone(),
        });
    }
    let mut seen: BTreeMap<&str, &str> = BTreeMap::new();
    let mut it = rest.iter();
    while let Some(k) = it.next() {
        let k = k.as_str();
        if ![
            "--old-sha",
            "--new-sha",
            "--commit",
            "--known",
            "--undo-min",
        ]
        .contains(&k)
        {
            return None;
        }
        let v = it.next()?;
        if seen.insert(k, v.as_str()).is_some() {
            return None;
        }
    }
    let old_sha = (*seen.get("--old-sha")?).to_owned();
    let new_sha = (*seen.get("--new-sha")?).to_owned();
    let commit = (*seen.get("--commit")?).to_owned();
    if !hex_of(&old_sha, 64) || !hex_of(&new_sha, 64) || old_sha == new_sha || !hex_of(&commit, 40)
    {
        return None;
    }
    let mut known = BTreeSet::new();
    for id in seen.get("--known").copied().unwrap_or("").split(' ') {
        if id.is_empty() {
            continue;
        }
        // r5 never let "no-hash" be known: it would let every plan without a hash pass (afb95 L1)
        if !known_id(id) || id == "no-hash" {
            return None;
        }
        known.insert(id.to_owned());
    }
    let want = Want {
        old_sha,
        new_sha,
        commit,
        known,
    };
    match (word.as_str(), seen.get("--undo-min")) {
        ("check", None) => Some(Ask::Check(want)),
        ("apply", Some(text)) => {
            let m: u64 = text.parse().ok().filter(|m| (3..=30).contains(m))?;
            // digits only, as written: no sign, no leading zero
            (m.to_string() == *text).then_some(Ask::Apply(want, m))
        }
        _ => None,
    }
}

pub fn cmd(args: &[String]) -> Result<u8, String> {
    let Some(ask) = parse(args) else {
        eprintln!("{USAGE}");
        return Ok(64);
    };
    let places = Places::host();
    let mut sys = HostSys {
        started: Instant::now(),
    };
    Ok(match ask {
        Ask::Undo { dir, sha } => undo_timer(&places, &dir, &sha),
        Ask::Check(w) => run(&places, &mut sys, &w, None),
        Ask::Apply(w, m) => run(&places, &mut sys, &w, Some(m)),
    })
}

// ------------------------------------------------------------------ small reads

fn sha_file(p: &Path) -> Option<String> {
    use sha2::Digest;
    let b = fs::read(p).ok()?;
    Some(crate::site_operation_dispatch::hex(&sha2::Sha256::digest(
        &b,
    )))
}

fn sha_bytes(b: &[u8]) -> String {
    use sha2::Digest;
    crate::site_operation_dispatch::hex(&sha2::Sha256::digest(b))
}

/// `uid:gid mode` as `stat -c '%u:%g %a'` says it, without following a link.
fn own(p: &Path) -> Option<String> {
    let m = fs::symlink_metadata(p).ok()?;
    Some(format!("{}:{} {:o}", m.uid(), m.gid(), m.mode() & 0o7777))
}

fn want_own(places: &Places, mode: u32) -> String {
    format!("{}:{} {mode:o}", places.owner.0, places.owner.1)
}

/// The owner's (root's) and nobody else may write it. Not following a link.
fn rootown(places: &Places, p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.uid() == places.owner.0 && m.mode() & 0o022 == 0)
}

/// And a real folder, not a link.
fn rootdir(places: &Places, p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_dir()) && rootown(places, p)
}

fn there(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

fn plain_file(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_file())
}

fn same_bytes(a: &Path, b: &Path) -> bool {
    match (fs::read(a), fs::read(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

/// Printable, one line, at most `n` characters.
fn shown(s: &str, n: usize) -> String {
    s.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .take(n)
        .collect()
}

fn first_line(s: &str, n: usize) -> String {
    shown(s.lines().next().unwrap_or(""), n)
}

/// The names in a folder that do not start with `.`, sorted; none when it is not there.
fn names(d: &Path) -> Result<Vec<String>, ()> {
    if !d.exists() {
        return Ok(Vec::new());
    }
    let mut v = Vec::new();
    for e in fs::read_dir(d).map_err(|_| ())? {
        let n = e
            .map_err(|_| ())?
            .file_name()
            .to_string_lossy()
            .into_owned();
        if !n.starts_with('.') {
            v.push(n);
        }
    }
    v.sort();
    Ok(v)
}

/// The rosters, as `"$R"/*.json` lists them.
fn rosters(places: &Places) -> Vec<PathBuf> {
    names(&places.rosters)
        .unwrap_or_default()
        .into_iter()
        .filter(|n| n.ends_with(".json"))
        .map(|n| places.rosters.join(n))
        .filter(|p| p.exists())
        .collect()
}

/// The sites in the customers' lists: `ct <…> <number> <site>` lines, each site once.
fn sites(places: &Places) -> Vec<String> {
    let mut s = BTreeSet::new();
    for n in names(&places.customers).unwrap_or_default() {
        if !n.ends_with(".list") {
            continue;
        }
        let Ok(b) = fs::read(places.customers.join(&n)) else {
            continue;
        };
        for line in String::from_utf8_lossy(&b).lines() {
            if let Some(site) = site_of_line(line) {
                s.insert(site.to_owned());
            }
        }
    }
    s.into_iter().collect()
}

fn site_of_line(line: &str) -> Option<&str> {
    let f: Vec<&str> = line.split_whitespace().collect();
    let ok = f.len() >= 4
        && f[0] == "ct"
        && !f[2].is_empty()
        && f[2].bytes().all(|b| b.is_ascii_digit())
        && !f[3].is_empty()
        && f[3].len() <= 40
        && f[3]
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    // asked for only when `ok`: a `plan 4` line has no fourth word (panicked on EU02, 12-12)
    ok.then(|| f[3])
}

/// Each roster's sha256, to see whether somebody changed one while the swap ran.
fn rsha(files: &[PathBuf]) -> Option<Vec<(PathBuf, String)>> {
    files
        .iter()
        .map(|f| sha_file(f).map(|s| (f.clone(), s)))
        .collect()
}

// ------------------------------------------------------------------ the snapshot

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Check,
    Entry,
    Ssh,
    Sudoers,
    KeyAdd,
    KeyRemove,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rec {
    pub kind: Kind,
    pub rc: i32,
    pub text: String,
}

/// What a build says about the rosters, every exit code with it; the text is r5's, byte for
/// byte (`@` starts a line of the swap's own).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Snap {
    pub recs: Vec<Rec>,
    pub text: String,
    pub err: String,
}

fn trimmed(s: &str) -> &str {
    s.trim_end_matches('\n')
}

fn s(x: &str) -> String {
    x.to_owned()
}

/// Run `bin` on every roster and site, as r5's `snap` did. Reads only.
pub fn snap(sys: &mut dyn Sys, bin: &Path, rf: &[PathBuf], st: &[String]) -> Snap {
    let b = bin.display().to_string();
    let mut out = Snap::default();
    let call = |sys: &mut dyn Sys, args: &[String]| -> Ran {
        let mut argv = vec![b.clone()];
        argv.extend_from_slice(args);
        sys.run(&argv, CALL_TIME)
    };
    for f in rf {
        let name = f
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let fp = f.display().to_string();
        let r = call(sys, &[s("roster"), s("check"), fp.clone()]);
        out.err.push_str(&r.err);
        out.text.push_str(&format!("@check {name} rc={}\n", r.rc));
        out.recs.push(Rec {
            kind: Kind::Check,
            rc: r.rc,
            text: String::new(),
        });
        let r = call(sys, &[s("roster"), s("entry-lines"), fp.clone()]);
        out.err.push_str(&r.err);
        out.text
            .push_str(&format!("@entry {name} rc={}\n{}\n", r.rc, trimmed(&r.out)));
        out.recs.push(Rec {
            kind: Kind::Entry,
            rc: r.rc,
            text: r.out,
        });
        for site in st {
            let r = call(
                sys,
                &[s("roster"), s("ssh-lines"), fp.clone(), site.clone()],
            );
            out.err.push_str(&r.err);
            out.text.push_str(&format!(
                "@ssh {name} {site} rc={}\n{}\n",
                r.rc,
                trimmed(&r.out)
            ));
            out.recs.push(Rec {
                kind: Kind::Ssh,
                rc: r.rc,
                text: r.out,
            });
        }
    }
    let mut a = vec![s("roster"), s("sudoers")];
    a.extend(rf.iter().map(|f| f.display().to_string()));
    let r = call(sys, &a);
    out.err.push_str(&r.err);
    out.text
        .push_str(&format!("@sudoers rc={}\n{}\n", r.rc, trimmed(&r.out)));
    out.recs.push(Rec {
        kind: Kind::Sudoers,
        rc: r.rc,
        text: r.out,
    });
    // the two key calls are refused before they touch anything; what they say on stderr is
    // compared (r5: `2>&1 >/dev/null`)
    let r = call(
        sys,
        &[
            s("site"),
            s("ssh-key"),
            s("add"),
            s(PROBE_SITE),
            s("--member"),
            s("nobody"),
            s("--key-file"),
            s("/dev/null"),
            s("--days"),
            s("1"),
            s("--until"),
            s("209901010000Z"),
        ],
    );
    out.text
        .push_str(&format!("@key-add rc={} {}\n", r.rc, trimmed(&r.err)));
    out.recs.push(Rec {
        kind: Kind::KeyAdd,
        rc: r.rc,
        text: r.err,
    });
    let r = call(
        sys,
        &[
            s("site"),
            s("ssh-key"),
            s("remove"),
            s(PROBE_SITE),
            s("SHA256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"),
        ],
    );
    out.text
        .push_str(&format!("@key-remove rc={} {}\n", r.rc, trimmed(&r.err)));
    out.recs.push(Rec {
        kind: Kind::KeyRemove,
        rc: r.rc,
        text: r.err,
    });
    out
}

/// Whether a snapshot is whole, as r5's awk judged it: every roster checks and its entry lines
/// are read, the sudoers are read, at least one site read ends 0 and none was cut or failed to
/// start, the two key calls are refused with their own words. The first thing wrong, or `None`.
pub fn not_whole(sn: &Snap) -> Option<&'static str> {
    let mut bad: Option<&'static str> = None;
    let mut no = |w: &'static str| {
        if bad.is_none() {
            bad = Some(w);
        }
    };
    let (mut c, mut e, mut sites_ok, mut u, mut a, mut d) = (0, 0, 0, 0, 0, 0);
    for r in &sn.recs {
        match r.kind {
            Kind::Check => {
                c += 1;
                if r.rc != 0 {
                    no("a roster does not check");
                }
            }
            Kind::Entry => {
                e += 1;
                if r.rc != 0 {
                    no("entry-lines unread");
                }
            }
            Kind::Ssh => {
                if r.rc == 0 {
                    sites_ok += 1;
                } else if r.rc >= 124 {
                    no("a call was cut or did not start");
                }
            }
            Kind::Sudoers => {
                u += 1;
                if r.rc != 0 {
                    no("sudoers unread");
                }
            }
            Kind::KeyAdd => {
                let w = ["ticket_missing", "expect_fp_missing", "days_and_until"];
                if r.rc == 2 && w.iter().any(|w| r.text.contains(w)) {
                    a += 1;
                } else {
                    no("no site ssh-key add / remove");
                }
            }
            Kind::KeyRemove => {
                if r.rc == 2 && r.text.contains("bad_args") {
                    d += 1;
                } else {
                    no("no site ssh-key add / remove");
                }
            }
        }
    }
    if c < 1 || e != c || u != 1 || a != 1 || d != 1 {
        no("not whole");
    }
    if sites_ok < 1 {
        no("no site reads with rc 0");
    }
    bad
}

/// The comparison rule: what the new build says about the rosters must be what the old one
/// says, byte for byte, exit codes included. From the build it replaces (890215abc8) to 724ecce49f
/// no roster, ssh-lines, sudoers or ssh-key code changed, so no line may differ; the head that is
/// swapped in is checked the same way when it is made (afb95 N2), and its sheet runs `check`
/// first. A later build that changes one of those lines writes here which line and how, and that
/// is reviewed with it. `Err`: how many lines differ.
pub fn compare(old: &Snap, new: &Snap) -> Result<(), usize> {
    if old.text == new.text {
        return Ok(());
    }
    let a: Vec<&str> = old.text.lines().collect();
    let b: Vec<&str> = new.text.lines().collect();
    let n = a.len().max(b.len());
    Err((0..n).filter(|i| a.get(*i) != b.get(*i)).count())
}

/// For a person: the roster calls that did not end 0, and the first lines the build wrote on
/// standard error.
fn whyb(sys: &mut dyn Sys, sn: &Snap) {
    let mut n = 0;
    for line in sn.text.lines() {
        let ours = ["@check ", "@entry ", "@sudoers "]
            .iter()
            .any(|p| line.starts_with(p));
        if ours && !line.ends_with(" rc=0") && n < 5 {
            say!(sys, "RC {}", shown(line, 160));
            n += 1;
        }
    }
    for line in sn.err.lines().take(5) {
        say!(sys, "STDERR {}", shown(line, 160));
    }
}

// ------------------------------------------------------------------ busy, old timers, work

/// The working word of a command line that runs the host program, if it is one of
/// [`BUSY_WORDS`] (r5: `pgrep -af 'aib-cloud-host (site|…)( |$)'`).
pub fn busy_word(cmdline: &str) -> Option<&str> {
    let key = "aib-cloud-host ";
    let mut from = 0;
    while let Some(i) = cmdline[from..].find(key) {
        let start = from + i + key.len();
        let word = cmdline[start..].split(' ').next().unwrap_or("");
        if BUSY_WORDS.contains(&word) {
            return Some(word);
        }
        from = start;
    }
    None
}

/// `Ok` when nobody is working with the host program; waits up to `secs` for it to end.
fn busy(places: &Places, sys: &mut dyn Sys, secs: u64) -> Result<(), String> {
    let end = sys.elapsed() + secs;
    loop {
        let why = match fs::read(&places.host_lock) {
            Ok(b) => {
                let t: String = b
                    .iter()
                    .take(120)
                    .map(|&c| {
                        if c.is_ascii_alphanumeric() || b"._:=-".contains(&c) {
                            c as char
                        } else {
                            ' '
                        }
                    })
                    .collect();
                format!("host.lock held: {t}")
            }
            Err(_) if there(&places.host_lock) => "host.lock held: unread".to_owned(),
            Err(_) => match working(places) {
                Ok(w) if w.is_empty() => return Ok(()),
                Ok(w) => format!(
                    "aib-cloud-host is at work: {}",
                    w.into_iter().collect::<Vec<_>>().join(" ")
                ),
                Err(e) => e,
            },
        };
        if sys.elapsed() >= end {
            return Err(why);
        }
        sys.pause(3);
    }
}

/// The working words of every process but this one.
fn working(places: &Places) -> Result<BTreeSet<String>, String> {
    let me = std::process::id().to_string();
    let mut w = BTreeSet::new();
    let dir = fs::read_dir(&places.proc_root).map_err(|_| "processes unread".to_owned())?;
    for e in dir.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name == me || name.is_empty() || !name.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        // a process that ended meanwhile has no command line any more
        let Ok(b) = fs::read(e.path().join("cmdline")) else {
            continue;
        };
        let line = String::from_utf8_lossy(&b).replace('\0', " ");
        if let Some(word) = busy_word(line.trim_end()) {
            w.insert(word.to_owned());
        }
    }
    Ok(w)
}

/// The undo units of any sheet: `name state` of each, as systemctl lists them.
fn undo_units(places: &Places, sys: &mut dyn Sys) -> Option<Vec<(String, String)>> {
    let argv = [
        places.systemctl.display().to_string(),
        s("list-units"),
        s("--all"),
        s("--plain"),
        s("--no-legend"),
        s("ez2-sheet-*-undo-*"),
    ];
    let r = sys.run(&argv, CALL_TIME);
    if r.rc != 0 {
        return None;
    }
    Some(
        r.out
            .lines()
            .filter_map(|l| {
                // a status dot before the name, if this systemd prints one
                let l = l.trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
                let f: Vec<&str> = l.split_whitespace().collect();
                f.first()
                    .map(|n| ((*n).to_owned(), f.get(2).copied().unwrap_or("").to_owned()))
            })
            .collect(),
    )
}

/// An undo of an earlier sheet that waits or runs would take this swap's ground away later.
fn noold(places: &Places, sys: &mut dyn Sys) -> bool {
    let Some(units) = undo_units(places, sys) else {
        say!(sys, "OLD-UNDO unread");
        return false;
    };
    let live: Vec<_> = units
        .iter()
        .filter(|(_, st)| st != "failed" && st != "inactive")
        .collect();
    for (n, st) in &live {
        say!(sys, "OLD-UNDO {n} {st}");
    }
    live.is_empty()
}

/// Up to 120 characters of what a JSON value says, other characters as `?`; `?` for what is
/// not a string or a number.
fn c(v: Option<&Value>) -> String {
    let t = match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => "?".to_owned(),
    };
    c_text(&t)
}

fn c_text(t: &str) -> String {
    t.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || "._:/-".contains(ch) {
                ch
            } else {
                '?'
            }
        })
        .take(120)
        .collect()
}

/// `YYYY-MM-DDTHH:MMZ`.
fn when(t: u64) -> String {
    let id = crate::opstore::op_id(t, [0; 4]);
    let b = id.as_bytes();
    let f = |r: std::ops::Range<usize>| String::from_utf8_lossy(&b[r]).into_owned();
    format!(
        "{}-{}-{}T{}:{}Z",
        f(0..4),
        f(4..6),
        f(6..8),
        f(9..11),
        f(11..13)
    )
}

fn mtime(p: &Path) -> Option<u64> {
    let m = fs::metadata(p).ok()?;
    u64::try_from(m.mtime()).ok()
}

/// What is half done on this host, one line each (`WORK` stops the swap; `KNOWN` are the ids
/// the sheet says may be left; `USED` plans a journal says were carried out), then
/// `LOOKED files=<n>`. `Err`: not read whole.
pub fn work_lines(
    places: &Places,
    status: &str,
    version: &str,
    known: &BTreeSet<String>,
    now: u64,
) -> Result<Vec<String>, ()> {
    let mut lines = Vec::new();
    let out = |lines: &mut Vec<String>, id: &str, what: &str| {
        let head = if known.contains(id) { "KNOWN" } else { "WORK" };
        lines.push(format!("{head} {what} id={id}"));
    };
    let j: Value = serde_json::from_str(status).map_err(|_| ())?;
    let o = j.as_object().ok_or(())?;
    let lock = o.get("lock").ok_or(())?;
    let unfinished = o.get("unfinished").and_then(Value::as_object).ok_or(())?;
    let opening = o.get("opening").and_then(Value::as_array).ok_or(())?;
    if !lock.is_null() {
        let l = lock.as_object().ok_or(())?;
        out(&mut lines, &c(l.get("op")), "lock");
    }
    for (t, l) in unfinished {
        for e in l.as_array().ok_or(())? {
            let e = e.as_object().ok_or(())?;
            out(
                &mut lines,
                &c(e.get("op")),
                &format!(
                    "unfinished target={} command={} state={}",
                    c_text(t),
                    c(e.get("command")),
                    c(e.get("state"))
                ),
            );
        }
    }
    for e in opening {
        let e = e.as_object().ok_or(())?;
        out(
            &mut lines,
            &c(e.get("site")),
            &format!("opening step={} at={}", c(e.get("step")), c(e.get("at"))),
        );
    }
    // an operation the page handed in and root has not taken up: no result, not marked as not
    // started, and young enough that a worker may still take it
    let ops = places.page_store.join("ops");
    for op in names(&ops)? {
        if op.contains('.')
            || places.page_results.join(&op).exists()
            || ops.join(format!("{op}.nostart")).exists()
        {
            continue;
        }
        let m = mtime(&ops.join(&op)).ok_or(())?;
        if now.saturating_sub(m) < PAGE_OP_YOUNG {
            out(&mut lines, &c_text(&op), "page-operation waiting");
        }
    }
    // plans a journal says are carried out
    let mut used = BTreeSet::new();
    for f in names(&places.journals)? {
        let p = places.journals.join(&f);
        if !p.is_file() {
            continue;
        }
        let t = fs::read(&p).map_err(|_| ())?;
        for l in String::from_utf8_lossy(&t).lines() {
            if field_is(l, "state", "verified", false) {
                if let Some(h) = field_hex(l, "plan_sha256", false).into_iter().next() {
                    used.insert(h);
                }
            }
        }
    }
    let mut dirs: Vec<PathBuf> = places.plan_dirs.clone();
    for n in names(&places.var_lib)? {
        if n.starts_with("ez2-sheet-") {
            dirs.push(places.var_lib.join(n));
        }
    }
    let mut look = Look {
        version,
        used: &used,
        lines: Vec::new(),
        files: 0,
        bad: false,
        end: Instant::now() + WORK_TIME,
    };
    for d in dirs.iter().filter(|d| d.is_dir()) {
        look.dir(d)?;
    }
    for (id, what) in std::mem::take(&mut look.lines) {
        match what {
            Found::Used(w) => lines.push(format!("USED plan {w} id={id}")),
            Found::Plan(w) => out(&mut lines, &id, &format!("plan {w}")),
        }
    }
    lines.push(format!("LOOKED files={}", look.files));
    if look.bad {
        return Err(());
    }
    Ok(lines)
}

enum Found {
    Used(String),
    Plan(String),
}

struct Look<'a> {
    version: &'a str,
    used: &'a BTreeSet<String>,
    lines: Vec<(String, Found)>,
    files: u64,
    bad: bool,
    end: Instant,
}

impl Look<'_> {
    /// Every plain file below `d`, links not followed; a file the version now in place sealed
    /// a plan with is said.
    fn dir(&mut self, d: &Path) -> Result<(), ()> {
        if Instant::now() > self.end {
            return Err(());
        }
        // a folder that went away meanwhile (/tmp changes all the time) holds no plan; any other
        // folder not read stops the swap (r5's find only warned)
        let list = match fs::read_dir(d) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            r => r.map_err(|_| ())?,
        };
        let mut entries: Vec<PathBuf> = Vec::new();
        for e in list {
            entries.push(e.map_err(|_| ())?.path());
        }
        entries.sort();
        for p in entries {
            let Ok(m) = fs::symlink_metadata(&p) else {
                continue;
            };
            if m.file_type().is_symlink() {
                continue;
            }
            if m.is_dir() {
                self.dir(&p)?;
            } else if m.is_file() && m.len() < PLAN_FILE_MAX {
                self.file(&p, &m);
            }
        }
        Ok(())
    }

    fn file(&mut self, p: &Path, m: &fs::Metadata) {
        let Ok(b) = fs::read(p) else {
            if there(p) {
                self.bad = true;
            }
            return;
        };
        self.files += 1;
        let t = String::from_utf8_lossy(&b);
        if !field_is(&t, "crate_version", self.version, true) {
            return;
        }
        let mut ids = field_hex(&t, "plan_sha256", true);
        if ids.is_empty() {
            ids.push("no-hash".to_owned());
        }
        let plans = plans_in(&t);
        let ft = u64::try_from(m.mtime()).unwrap_or(0);
        let mut seen = BTreeSet::new();
        for id in ids {
            if !seen.insert(id.clone()) {
                continue;
            }
            let w = format!(
                "{} file={}",
                about(plans.get(&id), ft),
                c_text(&p.display().to_string())
            );
            let f = if self.used.contains(&id) {
                Found::Used(w)
            } else {
                Found::Plan(w)
            };
            self.lines.push((id, f));
        }
    }
}

/// Where `"<name>"` (or `\"<name>\"` inside a string) is followed by `:` and a value: the byte
/// offset just after the opening quote of the value.
fn values_of(t: &str, name: &str, escaped: bool) -> Vec<usize> {
    let b = t.as_bytes();
    let mut v = Vec::new();
    let key = name;
    let mut from = 0;
    while let Some(i) = t[from..].find(key) {
        let at = from + i;
        from = at + key.len();
        let quote_before = at >= 1 && b[at - 1] == b'"';
        if !quote_before {
            continue;
        }
        let mut k = at + key.len();
        let skip_bs = |k: &mut usize| {
            if escaped && b.get(*k) == Some(&b'\\') {
                *k += 1;
            }
        };
        skip_bs(&mut k);
        if b.get(k) != Some(&b'"') {
            continue;
        }
        k += 1;
        while b.get(k).is_some_and(u8::is_ascii_whitespace) {
            k += 1;
        }
        if b.get(k) != Some(&b':') {
            continue;
        }
        k += 1;
        while b.get(k).is_some_and(u8::is_ascii_whitespace) {
            k += 1;
        }
        skip_bs(&mut k);
        if b.get(k) != Some(&b'"') {
            continue;
        }
        v.push(k + 1);
    }
    v
}

/// The field `name` has the value `want` somewhere in `t`.
fn field_is(t: &str, name: &str, want: &str, escaped: bool) -> bool {
    values_of(t, name, escaped).into_iter().any(|k| {
        let rest = &t.as_bytes()[k..];
        rest.starts_with(want.as_bytes()) && {
            let after = &rest[want.len()..];
            after.starts_with(b"\"") || (escaped && after.starts_with(b"\\\""))
        }
    })
}

/// Every 64-hex value of the field `name` in `t`, in order.
fn field_hex(t: &str, name: &str, escaped: bool) -> Vec<String> {
    values_of(t, name, escaped)
        .into_iter()
        .filter_map(|k| {
            let h = t.get(k..k + 64)?;
            hex_of(h, 64).then(|| h.to_owned())
        })
        .collect()
}

/// Every object that carries a `plan_sha256`, by it (the first one met), from the whole text
/// as JSON or else from each line that names one; JSON inside strings is looked into too.
fn plans_in(t: &str) -> BTreeMap<String, Value> {
    let mut p = BTreeMap::new();
    if let Ok(v) = serde_json::from_str::<Value>(t) {
        plans(&v, 0, &mut p);
        return p;
    }
    for l in t.lines().filter(|l| l.contains("plan_sha256")) {
        if let Ok(v) = serde_json::from_str::<Value>(l) {
            plans(&v, 0, &mut p);
        }
    }
    p
}

fn plans(v: &Value, depth: u32, p: &mut BTreeMap<String, Value>) {
    if depth > 12 {
        return;
    }
    match v {
        Value::Object(o) => {
            if let Some(Value::String(h)) = o.get("plan_sha256") {
                p.entry(h.clone()).or_insert_with(|| v.clone());
            }
            for x in o.values() {
                plans(x, depth + 1, p);
            }
        }
        Value::Array(a) => {
            for x in a {
                plans(x, depth + 1, p);
            }
        }
        Value::String(s) if s.contains("plan_sha256") => {
            if let Ok(i) = serde_json::from_str::<Value>(s) {
                plans(&i, depth + 1, p);
            }
        }
        _ => {}
    }
}

/// For a person: what a plan is for and when it was made, from its own outermost fields.
fn about(plan: Option<&Value>, file_time: u64) -> String {
    let empty = Value::Null;
    let p = plan.unwrap_or(&empty);
    let what = c(p.get("plan").or_else(|| p.get("command")));
    let mut sites: Vec<String> = Vec::new();
    for k in ["domain", "address", "site", "target"] {
        if let Some(v @ (Value::String(_) | Value::Number(_))) = p.get(k) {
            let x = c(Some(v));
            if !sites.contains(&x) {
                sites.push(x);
            }
        }
    }
    let op = p.get("op").and_then(Value::as_str).unwrap_or("");
    // op.stop names the operation it stops, not its own time
    let made = match op.as_bytes() {
        b if what != "op.stop"
            && b.len() > 16
            && b[..8].iter().all(u8::is_ascii_digit)
            && b[8] == b'T'
            && b[9..15].iter().all(u8::is_ascii_digit)
            && b[15] == b'Z'
            && b[16] == b'-' =>
        {
            format!(
                "{}-{}-{}T{}:{}Z",
                &op[0..4],
                &op[4..6],
                &op[6..8],
                &op[9..11],
                &op[11..13]
            )
        }
        _ => "?".to_owned(),
    };
    format!(
        "what={what} site={} made={made} file-time={}",
        if sites.is_empty() {
            "?".to_owned()
        } else {
            sites.join(",")
        },
        when(file_time)
    )
}

/// `Ok` when nothing is half done and no plan the program now in place made is there.
fn work(places: &Places, sys: &mut dyn Sys, known: &BTreeSet<String>) -> bool {
    let hc = places.hc.display().to_string();
    let v = sys.run(&[hc.clone(), s("--version")], CALL_TIME);
    let version = v
        .out
        .strip_prefix("aib-cloud-host ")
        .and_then(|r| r.split(' ').next())
        .unwrap_or("")
        .trim()
        .to_owned();
    let shape =
        version.split('.').count() >= 2 && version.starts_with(|ch: char| ch.is_ascii_digit());
    if v.rc != 0 || !shape {
        say!(sys, "WORK the version now is unread");
        return false;
    }
    let st = sys.run(&[hc, s("op"), s("status")], Duration::from_secs(60));
    if st.rc != 0 {
        say!(sys, "WORK op status unread");
        return false;
    }
    match work_lines(places, &st.out, &version, known, sys.now()) {
        Ok(lines) => {
            for l in lines.iter().take(40) {
                say!(sys, "{l}");
            }
            !lines.iter().any(|l| l.starts_with("WORK "))
        }
        Err(()) => {
            say!(sys, "WORK not read whole");
            false
        }
    }
}

// ------------------------------------------------------------------ the stopped list

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListNow {
    There,
    NoList,
    NoDir,
}

/// What B0 finds of the stopped list, or why the new program could not read one.
fn list_now(places: &Places) -> Result<ListNow, String> {
    for d in &places.root_dirs {
        if !rootdir(places, d) {
            return Err(format!(
                "{} is not a folder only root may write in: the new program could not read the stopped list",
                d.display()
            ));
        }
    }
    let sd = &places.stopped_dir;
    let sl = places.stopped_list();
    if there(&sl) {
        if !rootdir(places, sd) {
            return Err(format!(
                "{} is not a folder only root may write in",
                sd.display()
            ));
        }
        if !plain_file(&sl) {
            return Err(format!("{} is there but is not a plain file", sl.display()));
        }
        if !rootown(places, &sl) {
            return Err(format!(
                "{} is there but is not root's, or others may write it: the new program would not read it",
                sl.display()
            ));
        }
        return Ok(ListNow::There);
    }
    if there(sd) {
        if !rootdir(places, sd) {
            return Err(format!(
                "{} is there but is not a folder only root may write in",
                sd.display()
            ));
        }
        return Ok(ListNow::NoList);
    }
    Ok(ListNow::NoDir)
}

/// B1b: the empty list, only when there is none; never written over.
fn make_list(places: &Places, sys: &mut dyn Sys, now: ListNow, stamp: &str) -> Result<(), String> {
    let sd = &places.stopped_dir;
    let sl = places.stopped_list();
    if now == ListNow::There {
        return Ok(());
    }
    if now == ListNow::NoDir {
        fs::create_dir(sd)
            .and_then(|()| fs::set_permissions(sd, fs::Permissions::from_mode(0o755)))
            .map_err(|_| format!("could not make {}", sd.display()))?;
    }
    if !rootdir(places, sd) {
        return Err(format!(
            "{} is not a folder only root may write in",
            sd.display()
        ));
    }
    let tmp = sd.join(format!(".list.sheet.{stamp}.{}", std::process::id()));
    let wrote = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(&tmp)
        .and_then(|mut f| {
            f.write_all(STOPPED_HEAD.as_bytes())
                .and_then(|()| f.sync_all())
        })
        .and_then(|()| fs::set_permissions(&tmp, fs::Permissions::from_mode(0o644)))
        // a link fails when the list is there: never written over
        .and_then(|()| fs::hard_link(&tmp, &sl));
    let _ = fs::remove_file(&tmp);
    wrote.map_err(|_| format!("could not write {}", sl.display()))?;
    say!(sys, "B1b made {}", sl.display());
    Ok(())
}

fn list_as_written(places: &Places, now: ListNow) -> bool {
    if now == ListNow::There {
        return true;
    }
    let sl = places.stopped_list();
    plain_file(&sl)
        && own(&sl).as_deref() == Some(want_own(places, 0o644).as_str())
        && fs::read(&sl).is_ok_and(|b| b == STOPPED_HEAD.as_bytes())
}

// ------------------------------------------------------------------ the kept folder and undo

/// Write `bytes` to a new file `p` with `mode` and `uid:gid`.
fn write_new(p: &Path, bytes: &[u8], mode: u32, uid: u32, gid: u32) -> Result<(), String> {
    let r = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(p)
        .and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all()))
        .and_then(|()| std::os::unix::fs::chown(p, Some(uid), Some(gid)))
        .and_then(|()| fs::set_permissions(p, fs::Permissions::from_mode(mode)));
    r.map_err(|e| format!("{}: {e}", p.display()))
}

/// [`write_new`] with the owner and mode of `like`.
fn write_like(p: &Path, bytes: &[u8], like: &Path) -> Result<(), String> {
    let m = fs::symlink_metadata(like).map_err(|e| format!("{}: {e}", like.display()))?;
    write_new(p, bytes, m.mode() & 0o7777, m.uid(), m.gid())
}

fn remove_if_there(p: &Path) {
    if there(p) {
        let _ = fs::remove_file(p);
    }
}

/// Take the folder's lock, waiting up to `secs` seconds (`None`: as long as it takes).
fn lock(sys: &mut dyn Sys, bk: &Path, secs: Option<u64>) -> Option<File> {
    let f = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(bk.join("lock"))
        .ok()?;
    match secs {
        None => f.lock().ok().map(|()| f),
        Some(secs) => {
            let end = sys.elapsed() + secs;
            loop {
                if f.try_lock().is_ok() {
                    return Some(f);
                }
                if sys.elapsed() >= end {
                    return None;
                }
                sys.pause(1);
            }
        }
    }
}

/// Put the kept old binary back, only over the one this swap placed (or when none is there);
/// the caller holds the folder's lock. 0 = the old one is there, 2 = not put back, 3 = another
/// program is there and is left as it is. Rosters are never touched. Each run is logged.
pub fn undo_held(places: &Places, bk: &Path, now: u64) -> u8 {
    let kept = bk.join("aib-cloud-host");
    let new = bk.join("new").join("aib-cloud-host");
    let hc = &places.hc;
    let rc = if same_bytes(&kept, hc) {
        0
    } else if !there(hc) || same_bytes(&new, hc) {
        let tmp = places.with_suffix(".undo");
        remove_if_there(&tmp);
        let back = fs::read(&kept)
            .map_err(|e| e.to_string())
            .and_then(|b| write_like(&tmp, &b, &kept))
            .and_then(|()| fs::rename(&tmp, hc).map_err(|e| e.to_string()));
        if back.is_ok() && same_bytes(&kept, hc) {
            0
        } else {
            remove_if_there(&tmp);
            2
        }
    } else {
        3
    };
    let line = format!(
        "{} undo rc={rc} (2 = not put back; 3 = another program is there, left as it is)\n",
        when_full(now)
    );
    let _ = OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o600)
        .open(bk.join("AUTO-UNDO.log"))
        .and_then(|mut f| f.write_all(line.as_bytes()));
    rc
}

fn when_full(t: u64) -> String {
    let id = crate::opstore::op_id(t, [0; 4]);
    let b = &id[..16];
    format!(
        "{}-{}-{}T{}:{}:{}Z",
        &b[0..4],
        &b[4..6],
        &b[6..8],
        &b[9..11],
        &b[11..13],
        &b[13..15]
    )
}

/// What the timer runs: only this kept binary (its own bytes are `sha`), under the lock, and
/// nothing when the swap cancelled it.
fn undo_timer(places: &Places, bk: &Path, sha: &str) -> u8 {
    if sha_file(&places.self_exe).as_deref() != Some(sha)
        || sha_file(&bk.join("new").join("aib-cloud-host")).as_deref() != Some(sha)
    {
        eprintln!("host-swap undo: not the binary this undo was armed with; nothing done");
        return 4;
    }
    let mut sys = HostSys {
        started: Instant::now(),
    };
    let Some(_held) = lock(&mut sys, bk, None) else {
        return 2;
    };
    if bk.join("CANCELLED").exists() {
        return 0;
    }
    undo_held(places, bk, crate::probe::unix_now())
}

/// `build-info` names this build's version and `commit`, clean. Read word by word: the whole line is
/// never written here, so the file carries no second, unreadable copy of the build-info mark
/// (`aib-release`'s `info_in_binary` reads every copy and refuses the file if one does not read;
/// the 77ccfbf893 build had `… version=?? commit=?? dirty=0;` from a format string here).
pub fn build_info_names(info: &str, version: &str, commit: &str) -> bool {
    let Some((_mark, rest)) = info.split_once(' ') else {
        return false;
    };
    let want = [
        format!("version={version}"),
        format!("commit={commit}"),
        "dirty=0;".to_owned(),
    ];
    rest.split(' ').eq(want.iter().map(String::as_str))
}

// ------------------------------------------------------------------ the swap

const STOPPED: u8 = 10;

fn stopb(sys: &mut dyn Sys, why: &str) -> u8 {
    say!(sys, "STOPPED-BEFORE-CHANGE {why}");
    STOPPED
}

fn sec(sys: &mut dyn Sys, step: &str) {
    say!(sys, "SECONDS {step} {}", sys.elapsed());
}

/// The whole of `check` (`undo_min` = `None`) or `apply`. Returns the exit code.
pub fn run(places: &Places, sys: &mut dyn Sys, w: &Want, undo_min: Option<u64>) -> u8 {
    say!(
        sys,
        "HOST-SWAP {}",
        if undo_min.is_some() { "apply" } else { "check" }
    );
    if !sys.is_root() {
        return stopb(sys, "not root");
    }
    // this binary is the new build
    let me = match fs::read(&places.self_exe) {
        Ok(b) => b,
        Err(_) => return stopb(sys, "this binary cannot read itself"),
    };
    if sha_bytes(&me) != w.new_sha {
        return stopb(sys, "this binary is not --new-sha");
    }
    let version = places.version_line.split(' ').nth(1).unwrap_or("unread");
    if !build_info_names(&places.build_info, version, &w.commit) {
        return stopb(
            sys,
            &format!(
                "this binary says '{}', not commit {} with dirty=0",
                shown(&places.build_info, 160),
                w.commit
            ),
        );
    }
    // B0 reads only
    sec(sys, "B0");
    if !noold(places, sys) {
        return stopb(sys, "an undo of an earlier sheet is waiting or running, or could not be read: wait until it has run, then press again");
    }
    if !plain_file(&places.hc) {
        return stopb(sys, "the host binary is not a regular file");
    }
    let x = sha_file(&places.hc).unwrap_or_default();
    let hm = own(&places.hc).unwrap_or_default();
    if x == w.new_sha {
        if hm != want_own(places, 0o755) {
            return stopb(
                sys,
                "the released program is there, but its owner / mode is not 0:0 755",
            );
        }
        let v = sys.run(
            &[places.hc.display().to_string(), s("--version")],
            CALL_TIME,
        );
        say!(sys, "ALREADY-THERE {}", first_line(&v.out, 80));
        return 0;
    }
    if x != w.old_sha {
        return stopb(
            sys,
            &format!(
                "the host binary is neither OLDSHA nor NEWSHA: {}",
                if x.is_empty() { "unread" } else { &x }
            ),
        );
    }
    if hm != want_own(places, 0o755) {
        return stopb(
            sys,
            &format!(
                "owner / mode of the host binary: {}",
                if hm.is_empty() { "unread" } else { &hm }
            ),
        );
    }
    if let Err(why) = busy(places, sys, 30) {
        say!(sys, "BUSY {why}");
        return stopb(
            sys,
            "somebody is working with the host program: wait, then press again",
        );
    }
    let ln = match list_now(places) {
        Ok(l) => l,
        Err(why) => return stopb(sys, &why),
    };
    say!(
        sys,
        "B0 stopped list: {}",
        match ln {
            ListNow::There => "there",
            ListNow::NoList => "nolist",
            ListNow::NoDir => "nodir",
        }
    );
    if !work(places, sys, &w.known) {
        return stopb(sys, "something is half done, or a plan made before is there and may still be waiting (WORK lines above; a plan may also have been used already; what = the job, site = the domain or site code, made = when the plan was made, UTC): nothing was changed; 5b560 asks Andy first");
    }
    let mut rf = rosters(places);
    if rf.is_empty() {
        return stopb(sys, "no rosters");
    }
    let st = sites(places);
    if st.is_empty() {
        return stopb(sys, "no sites read");
    }
    let Some(r0) = rsha(&rf) else {
        return stopb(sys, "rosters unread");
    };
    let mut s0 = snap(sys, &places.hc, &rf, &st);
    if let Some(why) = not_whole(&s0) {
        say!(sys, "SNAP {why}");
        whyb(sys, &s0);
        return stopb(sys, "the binary on the host now does not read as expected");
    }
    let now_v = sys.run(
        &[places.hc.display().to_string(), s("--version")],
        CALL_TIME,
    );
    say!(
        sys,
        "B0 ok rosters={} sites={} lines={} now: {}",
        rf.len(),
        st.len(),
        s0.text.lines().filter(|l| !l.is_empty()).count(),
        first_line(&now_v.out, 80)
    );
    let Some(undo_min) = undo_min else {
        // check: the new build is this one, run where it is
        sec(sys, "B2");
        let s1 = snap(sys, &places.self_exe, &rf, &st);
        if ln != ListNow::There {
            say!(
                sys,
                "B2 note: there is no stopped list yet; apply makes an empty one first"
            );
        }
        return match (not_whole(&s1), compare(&s0, &s1)) {
            (Some(why), _) => {
                say!(sys, "SNAP {why}");
                whyb(sys, &s1);
                stopb(sys, "the new binary does not read the rosters as expected")
            }
            (None, Err(n)) => {
                say!(sys, "B2 lines that differ: {n}");
                whyb(sys, &s1);
                stopb(sys, "the two builds do not say the same about the rosters")
            }
            (None, Ok(())) => {
                say!(sys, "CHECK-OK the two builds say the same, byte for byte");
                0
            }
        };
    };
    // B1 the new binary into the kept folder (not /run: noexec)
    sec(sys, "B1");
    let stamp = crate::opstore::op_id(sys.now(), [0; 4])[..16].to_owned();
    let keep = places.keep_root();
    let bk = keep.join(&stamp);
    let made = (|| -> std::io::Result<()> {
        if !there(&keep) {
            fs::create_dir(&keep)?;
            fs::set_permissions(&keep, fs::Permissions::from_mode(0o700))?;
        }
        fs::create_dir(&bk)?;
        fs::set_permissions(&bk, fs::Permissions::from_mode(0o700))?;
        fs::create_dir(bk.join("new"))?;
        fs::set_permissions(bk.join("new"), fs::Permissions::from_mode(0o700))
    })();
    if made.is_err() {
        return stopb(sys, "keep dir");
    }
    // the undo the timer runs is in there: root's alone, every folder of it, not a link
    let new_dir = bk.join("new");
    let safe = [&keep, &bk, &new_dir].iter().all(|d| rootdir(places, d));
    if !safe {
        return stopb(sys, "the keep dir is not a folder only root may write in");
    }
    let nb = bk.join("new").join("aib-cloud-host");
    if write_new(&nb, &me, 0o755, places.owner.0, places.owner.1).is_err()
        || sha_file(&nb).as_deref() != Some(w.new_sha.as_str())
    {
        return stopb(sys, "the copy of this binary in the kept dir is not NEWSHA");
    }
    let nv = sys.run(&[nb.display().to_string(), s("--version")], CALL_TIME);
    if trimmed(&nv.out) != places.version_line {
        return stopb(
            sys,
            &format!(
                "the kept copy does not run as this binary (a noexec file system?): '{}'",
                first_line(&nv.out, 80)
            ),
        );
    }
    let nbi = sys.run(&[nb.display().to_string(), s("build-info")], CALL_TIME);
    if trimmed(&nbi.out) != places.build_info {
        return stopb(
            sys,
            &format!("the kept copy says '{}'", first_line(&nbi.out, 160)),
        );
    }
    say!(
        sys,
        "B1 new binary: {}, commit {}, kept={}",
        places.version_line,
        w.commit,
        bk.display()
    );
    // B1b the empty stopped list, only when there is none
    sec(sys, "B1b");
    if let Err(why) = make_list(places, sys, ln, &stamp) {
        return stopb(sys, &why);
    }
    if !list_as_written(places, ln) {
        return stopb(
            sys,
            &format!("{} is not as written", places.stopped_list().display()),
        );
    }
    say!(
        sys,
        "B1b stopped list: {}",
        own(&places.stopped_list()).unwrap_or_default()
    );
    // B2 both builds on the real rosters, before anything changes
    sec(sys, "B2");
    let s1 = snap(sys, &nb, &rf, &st);
    if let Some(why) = not_whole(&s1) {
        say!(sys, "SNAP {why}");
        whyb(sys, &s1);
        return stopb(sys, "the new binary does not read the rosters as expected");
    }
    if let Err(n) = compare(&s0, &s1) {
        say!(sys, "B2 lines that differ: {n}");
        whyb(sys, &s1);
        return stopb(sys, "the two builds do not say the same about the rosters");
    }
    say!(sys, "B2 the two builds say the same, byte for byte");
    // B3 keep the old one
    sec(sys, "B3");
    let kept = bk.join("aib-cloud-host");
    let kept_ok = fs::read(&places.hc)
        .map_err(|e| e.to_string())
        .and_then(|b| write_like(&kept, &b, &places.hc));
    if kept_ok.is_err() || sha_file(&kept).as_deref() != Some(w.old_sha.as_str()) {
        return stopb(sys, "kept binary is not OLDSHA");
    }
    say!(sys, "B3 kept={}", bk.display());
    // B4 the timer first, then the change
    sec(sys, "B4");
    let un = format!("ez2-sheet-hostswap-undo-{stamp}");
    let arm = sys.run(
        &[
            places.systemd_run.display().to_string(),
            s("--quiet"),
            format!("--unit={un}"),
            format!("--on-active={undo_min}m"),
            s("--property=Type=oneshot"),
            s("--"),
            nb.display().to_string(),
            s("host-swap"),
            s("undo"),
            bk.display().to_string(),
            s("--sha"),
            w.new_sha.clone(),
        ],
        CALL_TIME,
    );
    if arm.rc != 0 {
        return stopb(sys, "could not arm the undo timer");
    }
    let timer = format!("{un}.timer");
    if !timer_active(places, sys, &timer) {
        return stopb(sys, "undo timer not active");
    }
    let seen = undo_units(places, sys).is_some_and(|u| u.iter().any(|(n, _)| *n == timer));
    if !seen {
        return stopb(sys, "the check for old undo timers does not see this one, so it proves nothing. Nothing was changed; the timer stays armed and runs once, which changes nothing");
    }
    let armed = sys.elapsed();
    say!(sys, "B4 armed unit={un} minutes={undo_min}");
    let sw = Swap {
        places,
        w,
        bk: &bk,
        nb: &nb,
        timer: &timer,
        hm: &hm,
    };
    // B5 the change: one rename
    sec(sys, "B5");
    if busy(places, sys, 0).is_err() {
        // nothing was placed yet: the rollback only takes the timer away
        let x = sw.rollback(sys, "somebody started to work with the host program");
        if x != 50 {
            return x;
        }
        return stopb(sys, "somebody started to work with the host program; the new one was never put in place. Wait, then press again");
    }
    if let Err(why) = sw.place() {
        say!(sys, "B5 {why}");
        return sw.rollback(sys, "placing the new binary");
    }
    if !sw.is(&w.new_sha) {
        return sw.rollback(sys, "the binary does not read back as placed");
    }
    say!(sys, "B5 placed, owner and mode {hm}");
    // B6 read back from the real place
    sec(sys, "B6");
    let Some(r1) = rsha(&rosters(places)) else {
        return sw.rollback(sys, "rosters unread after the change");
    };
    if r0 != r1 {
        say!(sys, "B6 a roster was changed by somebody else meanwhile (not by this swap): comparing the two builds again");
        rf = rosters(places);
        s0 = snap(sys, &kept, &rf, &st);
        if rf.is_empty() || not_whole(&s0).is_some() {
            return sw.rollback(sys, "the rosters do not read with the old build any more");
        }
    }
    let s2 = snap(sys, &places.hc, &rf, &st);
    if let Some(why) = not_whole(&s2) {
        say!(sys, "SNAP {why}");
        whyb(sys, &s2);
        return sw.rollback(sys, "read back after the change");
    }
    if let Err(n) = compare(&s0, &s2) {
        say!(sys, "B6 lines that differ: {n}");
        return sw.rollback(sys, "the new build in place does not say the same");
    }
    say!(
        sys,
        "B6 in place: says the same as the old build, byte for byte"
    );
    // B7 cancel the timer, in order with a running undo (one lock)
    sec(sys, "B7");
    let budget = (undo_min * 60).saturating_sub(120);
    if sys.elapsed().saturating_sub(armed) >= budget {
        return sw.rollback(sys, "time budget before B7");
    }
    let Some(held) = lock(sys, &bk, Some(60)) else {
        return sw.rollback(sys, "could not take the undo lock");
    };
    if bk.join("AUTO-UNDO.log").exists() {
        drop(held);
        return sw.rollback(sys, "the undo timer fired before B7");
    }
    if !sw.is(&w.new_sha) {
        drop(held);
        return sw.rollback(sys, "the binary is not as placed, read before the cancel");
    }
    if write_new(
        &bk.join("CANCELLED"),
        b"",
        0o600,
        places.owner.0,
        places.owner.1,
    )
    .is_err()
    {
        drop(held);
        return sw.rollback(sys, "could not write CANCELLED");
    }
    drop(held);
    let _ = sys.run(
        &[
            places.systemctl.display().to_string(),
            s("stop"),
            timer.clone(),
        ],
        CALL_TIME,
    );
    if sha_file(&places.hc).as_deref() != Some(w.new_sha.as_str()) {
        let left = timer_left(places, sys, &timer);
        say!(
            sys,
            "UNDO-FAILED binary changed after cancel kept={}; {left}",
            bk.display()
        );
        return 60;
    }
    sec(sys, "end");
    say!(sys, "SWAP-OK {} kept={}", places.version_line, bk.display());
    0
}

fn timer_active(places: &Places, sys: &mut dyn Sys, timer: &str) -> bool {
    sys.run(
        &[
            places.systemctl.display().to_string(),
            s("is-active"),
            s("--quiet"),
            timer.to_owned(),
        ],
        CALL_TIME,
    )
    .rc == 0
}

fn timer_left(places: &Places, sys: &mut dyn Sys, timer: &str) -> &'static str {
    if timer_active(places, sys, timer) {
        "the undo timer is still armed and tries again by itself"
    } else {
        "the undo timer is not armed any more: nothing tries again by itself"
    }
}

/// The swap once the timer is armed.
struct Swap<'a> {
    places: &'a Places,
    w: &'a Want,
    bk: &'a Path,
    nb: &'a Path,
    timer: &'a str,
    hm: &'a str,
}

impl Swap<'_> {
    /// The host program is `sha` with the owner and mode it had.
    fn is(&self, sha: &str) -> bool {
        sha_file(&self.places.hc).as_deref() == Some(sha)
            && own(&self.places.hc).as_deref() == Some(self.hm)
    }

    /// In the same folder: the new bytes with the old file's owner and mode, checked; the old
    /// one kept as `.prev`; one rename.
    fn place(&self) -> Result<(), String> {
        let hc = &self.places.hc;
        let staged = self.places.with_suffix(".swapnew");
        let prev_new = self.places.with_suffix(".prev.swapnew");
        remove_if_there(&staged);
        remove_if_there(&prev_new);
        let new = fs::read(self.nb).map_err(|e| e.to_string())?;
        write_like(&staged, &new, hc)?;
        if sha_file(&staged).as_deref() != Some(self.w.new_sha.as_str())
            || own(&staged).as_deref() != Some(self.hm)
        {
            return Err("the staged file is not NEWSHA with the old owner and mode".to_owned());
        }
        let old = fs::read(hc).map_err(|e| e.to_string())?;
        let kept_prev = write_like(&prev_new, &old, hc).is_ok()
            && sha_file(&prev_new).as_deref() == Some(self.w.old_sha.as_str())
            && fs::rename(&prev_new, self.places.with_suffix(".prev")).is_ok();
        if !kept_prev {
            return Err("the old binary was not kept as .prev".to_owned());
        }
        fs::rename(&staged, hc).map_err(|e| format!("rename: {e}"))
    }

    /// Inside the lock: undo, read back, and only then cancel the timer. 50 or 60.
    fn rollback(&self, sys: &mut dyn Sys, why: &str) -> u8 {
        say!(sys, "ROLLING-BACK because: {why}");
        remove_if_there(&self.places.with_suffix(".swapnew"));
        remove_if_there(&self.places.with_suffix(".prev.swapnew"));
        let Some(held) = lock(sys, self.bk, Some(60)) else {
            let left = timer_left(self.places, sys, self.timer);
            say!(sys, "UNDO-FAILED lock kept={}; {left}", self.bk.display());
            return 60;
        };
        if self.bk.join("AUTO-UNDO.log").exists() {
            say!(
                sys,
                "AUTO-UNDO-FIRED (seen inside rollback; undo runs again, it can)"
            );
        }
        let x = undo_held(self.places, self.bk, sys.now());
        let back = self.is(&self.w.old_sha);
        let cancelled = x == 0
            && back
            && write_new(
                &self.bk.join("CANCELLED"),
                b"",
                0o600,
                self.places.owner.0,
                self.places.owner.1,
            )
            .is_ok();
        drop(held);
        if cancelled {
            let _ = sys.run(
                &[
                    self.places.systemctl.display().to_string(),
                    s("stop"),
                    self.timer.to_owned(),
                ],
                CALL_TIME,
            );
            say!(sys, "ROLLED-BACK");
            return 50;
        }
        if x == 0 && back {
            say!(sys, "UNDO-NOTE the old program is in place; only the cancel mark was not written, so the timer runs once more and changes nothing");
        }
        let left = timer_left(self.places, sys, self.timer);
        say!(
            sys,
            "UNDO-FAILED undo rc={x} read-back={} kept={}; {left}",
            u8::from(!back),
            self.bk.display()
        );
        60
    }
}

#[cfg(test)]
#[path = "hostswap/tests.rs"]
mod tests;
