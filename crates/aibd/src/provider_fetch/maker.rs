//! L2 (IFACE-provider-lifecycle-c2f0b-1126 §3.2 S, L1 / L2 接點): who made the program.
//!
//! - [`signed_by_maker`] is the one signature check the production path uses, in L1a's
//!   `provider_fetch::Signer` shape. Windows: Authenticode through a trusted root and the leaf
//!   certificate's O exactly the maker's (aib-sys wintrust, L1b), the whole chain checked for
//!   revocation on a download. macOS: `/usr/bin/codesign --verify --strict` against a
//!   requirement naming Apple's root and the maker's Team ID. Anything else: refused.
//! - [`fetch_measured`] downloads one row of the measured table with that check fixed inside:
//!   no caller can hand it another signer (3e53b N2 on the L1 interface). The fetch itself is
//!   passed in so tests can give bytes; the signer cannot be.
//! - A row from the table ([`aib_seatopen::Measured`]) becomes L1's [`FetchRow`] here, never
//!   from a request, a page or a file.
//!
//! UNVERIFIED on a real machine: the claude.exe leaf O and the darwin Team ID are from the
//! maker's published signing details, not measured here (W0 / W-14).

use crate::provider_fetch::{self, Fetch, FetchRow, Progress};
use aib_seatopen::Measured;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

/// Who signs each provider's program: Windows leaf O, macOS Team ID.
const MAKERS: &[(&str, &str, &str)] = &[("claude", "Anthropic, PBC", "Q6L2SF6YDW")];

/// The refusal when the platform has no signature check here.
pub const ERR_NOT_OFFERED: &str = "not_offered";

impl From<&Measured> for FetchRow {
    fn from(m: &Measured) -> Self {
        FetchRow {
            provider: m.provider.to_owned(),
            version: m.version.to_owned(),
            platform: m.platform.to_owned(),
            url: m.url.to_owned(),
            sha256: m.sha256.to_owned(),
            size: m.size,
        }
    }
}

fn maker(provider: &str) -> Option<(&'static str, &'static str)> {
    MAKERS
        .iter()
        .find(|(p, _, _)| *p == provider)
        .map(|(_, org, team)| (*org, *team))
}

/// The code requirement a macOS program of `team` must meet: Apple's root, the Developer ID
/// intermediate, a Developer ID Application leaf of that Team ID (Apple's own Developer ID
/// requirement plus the Team ID; 3e53b REVIEW-l2-maker N2). No revocation check on macOS here
/// (N3; IFACE §3.2).
pub fn mac_requirement(team: &str) -> String {
    format!(
        "anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] exists \
         and certificate leaf[field.1.2.840.113635.100.6.1.13] exists \
         and certificate leaf[subject.OU] = \"{team}\""
    )
}

/// S for `provider`'s program at `path` (open as `file`): `Ok` only when the platform says the
/// maker signed it. The error words are fixed; nothing read from the file reaches them.
pub fn signed_by_maker(provider: &str, path: &Path, file: &File) -> Result<(), &'static str> {
    let Some((org, team)) = maker(provider) else {
        return Err(ERR_NOT_OFFERED);
    };
    // the open file's own metadata and content: the very file checked, once until it changes
    // (3e53b M10: content, not only times, for a check that lets a program run)
    let stamp = || content_stamp_of(file);
    #[cfg(windows)]
    {
        let _ = team;
        checked_once(
            "win_org",
            org,
            path,
            stamp,
            std::time::Instant::now(),
            || {
                aib_sys::wintrust::signed_by_org(
                    path,
                    file,
                    org,
                    aib_sys::wintrust::Revocation::WholeChain,
                )
            },
        )
    }
    #[cfg(target_os = "macos")]
    {
        let _ = org;
        checked_once(
            "mac_maker",
            team,
            path,
            stamp,
            std::time::Instant::now(),
            || mac_codesign(path, &mac_requirement(team)),
        )
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        // no check here: a no, never kept
        let _ = (org, team);
        checked_once("none", "", path, stamp, std::time::Instant::now(), || {
            Err(ERR_NOT_OFFERED)
        })
    }
}

/// The macOS Team ID each program a session policy may name is signed with (the values `aibd
/// ctl policy init` has always checked; claude's is also [`MAKERS`]'). 3e53b PLAN-mac-firstrun
/// r1 f: one table for the terminal and the page.
/// grok (BUG-addai-picker B3, 08de5 11-28): xAI's Team ID, read off this Mac's grok 1.0.70 with
/// `codesign --verify --strict -R="anchor apple generic and certificate leaf[subject.OU] = …"`.
/// copilot (6770f 11-28, f163c NARROW-copilot-install-ways): GitHub's, read the same way off
/// this Mac's npm install's own native file, `@github/copilot-darwin-arm64/copilot` 1.0.97
/// (Developer ID Application: GitHub (VEKTX9H2N7)); npm's `npm-loader.js` only spawns it.
pub const POLICY_TEAMS: [(&str, &str); 5] = [
    ("claude", "Q6L2SF6YDW"),
    ("codex", "2DC432GLL2"),
    ("grok", "5Y6N3AJ54S"),
    // B4 (08de5 11-28): /opt/homebrew/bin/agy 1.5.19, Developer ID Application: Google LLC
    // (EQHXZ8M8AV) -> Developer ID CA -> Apple Root CA, the requirement checked with codesign
    ("agy", "EQHXZ8M8AV"),
    ("copilot", "VEKTX9H2N7"),
];

/// `name`'s Team ID in [`POLICY_TEAMS`].
pub fn policy_team(name: &str) -> Option<&'static str> {
    POLICY_TEAMS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, t)| *t)
}

/// The Windows Authenticode leaf subject O each program a session policy may name with a signer
/// is signed with, compared whole (3e53b 11-28: not a thumbprint or a CA, GitHub's leaf lives
/// days). copilot (f163c NARROW-copilot-install-ways, andywin copilot.exe 1.0.117): `GitHub,
/// Inc.`, its leaf's O read as it is (PrintableString 4769744875622c20496e632e). The other
/// providers wait for their own measure (path only on Windows, as before).
pub const POLICY_ORGS: [(&str, &str); 1] = [("copilot", "GitHub, Inc.")];

/// `name`'s Windows signer in [`POLICY_ORGS`].
pub fn policy_org(name: &str) -> Option<&'static str> {
    POLICY_ORGS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, o)| *o)
}

/// Whether the file at `path` (its real path) is Authenticode-signed through a root Windows
/// trusts, its leaf's subject O exactly `org` (`WinVerifyTrust`, no UI). `revocation` as the
/// caller says (the policy's writing checks the whole chain; a seat start, as a download's
/// start, none).
#[cfg(windows)]
pub fn win_signed_by_org(
    path: &Path,
    org: &str,
    revocation: aib_sys::wintrust::Revocation,
) -> Result<(), &'static str> {
    let file = File::open(path).map_err(|_| "not_trusted")?;
    aib_sys::wintrust::signed_by_org(path, &file, org, revocation)
}

/// [`win_signed_by_org`] with the whole chain, once per file until it changes, kept by its
/// metadata as [`mac_signed_by_team`] `Look` is (the page's and the guide's look, and the
/// policy's writing, which on macOS reads the same kept answer). A seat open does not use it.
#[cfg(windows)]
pub fn win_signed_by_org_look(path: &Path, org: &str) -> Result<(), &'static str> {
    checked_once(
        "win_org_look",
        org,
        path,
        || std::fs::metadata(path).ok().map(|m| stamp_of(&m)),
        std::time::Instant::now(),
        || win_signed_by_org(path, org, aib_sys::wintrust::Revocation::WholeChain),
    )
}

/// [`win_signed_by_org_look`] made now, never from a kept answer, its answer kept for the
/// looks after (the policy's writing; 3e53b REVIEW-copilotnode r7 L1).
#[cfg(windows)]
pub fn win_signed_by_org_now(path: &Path, org: &str) -> Result<(), &'static str> {
    checked_now(
        "win_org_look",
        org,
        path,
        || std::fs::metadata(path).ok().map(|m| stamp_of(&m)),
        std::time::Instant::now(),
        || win_signed_by_org(path, org, aib_sys::wintrust::Revocation::WholeChain),
    )
}

/// [`win_signed_by_org_look`] from what is kept only: `None` ⇒ not known yet (the caller
/// checks off its own thread and answers `checking`; 3e53b REVIEW-integ-n55 N1: before, a
/// Windows look said native with no check at all). A file that cannot be read is a no.
#[cfg(windows)]
pub fn win_signed_by_org_cached(path: &Path, org: &str) -> Option<Result<(), &'static str>> {
    let Some(st) = std::fs::metadata(path).ok().map(|m| stamp_of(&m)) else {
        return Some(Err("not_trusted"));
    };
    cached_answer("win_org_look", org, path, &st, std::time::Instant::now())
}

/// Whether the file at `path` (its real path: a link is resolved by the caller) is signed
/// through Apple's root with a Developer ID leaf of `team`, in one codesign call with the
/// requirement (3e53b r1 f g: not `--verify` then reading `-dv`, which a self-signed file
/// passes). `Err("not_trusted")` otherwise.
///
/// One codesign per file until it changes (ebab8 11-28 09:54: GET /guide took 7-15 s). `Look`
/// (the page's and the guide's look) keys the file by its metadata; `Open` (a seat open, the
/// check that stands) by its content's SHA-256 too, so a file rewritten in place with its times
/// put back is checked again (3e53b OPINION-guide M10). The two never share an answer.
#[cfg(target_os = "macos")]
pub fn mac_signed_by_team(path: &Path, team: &str, strength: Strength) -> Result<(), &'static str> {
    let check = || mac_codesign(path, &mac_requirement(team));
    let now = std::time::Instant::now();
    match strength {
        Strength::Look => checked_once(
            "mac_team_look",
            team,
            path,
            || std::fs::metadata(path).ok().map(|m| stamp_of(&m)),
            now,
            check,
        ),
        Strength::Open => checked_once(
            "mac_team_open",
            team,
            path,
            || content_stamp_at(path),
            now,
            check,
        ),
    }
}

/// [`mac_signed_by_team`] `Look` made now, never from a kept answer, its answer kept for the
/// looks after (the policy's writing; 3e53b REVIEW-copilotnode r7 L1).
#[cfg(target_os = "macos")]
pub fn mac_signed_by_team_now(path: &Path, team: &str) -> Result<(), &'static str> {
    checked_now(
        "mac_team_look",
        team,
        path,
        || std::fs::metadata(path).ok().map(|m| stamp_of(&m)),
        std::time::Instant::now(),
        || mac_codesign(path, &mac_requirement(team)),
    )
}

/// [`mac_signed_by_team`] `Look` from what is kept only: `None` ⇒ not known yet (the caller
/// checks off its own thread and answers `checking`; DECISION-guide-nonblocking §二 2). A file
/// that cannot be read is a no.
#[cfg(target_os = "macos")]
pub fn mac_signed_by_team_cached(path: &Path, team: &str) -> Option<Result<(), &'static str>> {
    let Some(st) = std::fs::metadata(path).ok().map(|m| stamp_of(&m)) else {
        return Some(Err("not_trusted"));
    };
    cached_answer("mac_team_look", team, path, &st, std::time::Instant::now())
}

/// [`mac_signed_by_team`] `Look`'s kept answer whatever its age, and whether it is fresh
/// ([`kept_answer_any_age`]: what a page shows only). `None` ⇒ never checked, or the file changed.
#[cfg(target_os = "macos")]
pub fn mac_signed_by_team_kept(
    path: &Path,
    team: &str,
) -> Option<(Result<(), &'static str>, bool)> {
    let st = std::fs::metadata(path).ok().map(|m| stamp_of(&m))?;
    kept_answer_any_age("mac_team_look", team, path, &st, std::time::Instant::now())
}

/// [`win_signed_by_org_look`]'s kept answer whatever its age ([`mac_signed_by_team_kept`]).
#[cfg(windows)]
pub fn win_signed_by_org_kept(path: &Path, org: &str) -> Option<(Result<(), &'static str>, bool)> {
    let st = std::fs::metadata(path).ok().map(|m| stamp_of(&m))?;
    kept_answer_any_age("win_org_look", org, path, &st, std::time::Instant::now())
}

/// How a signature check's answer is kept ([`mac_signed_by_team`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strength {
    /// The file's metadata: a look that shows, never one that lets a program run.
    Look,
    /// The metadata and the content's SHA-256: what a seat open (the check that stands) uses.
    Open,
}

/// [`stamp_of`] with the SHA-256 of everything `r` gives (the file's content).
pub fn content_stamp(m: &std::fs::Metadata, r: &mut impl std::io::Read) -> Option<Stamp> {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let k = r.read(&mut buf).ok()?;
        if k == 0 {
            break;
        }
        h.update(buf.get(..k)?);
    }
    let mut s = stamp_of(m);
    s.sha = Some(h.finalize().into());
    Some(s)
}

/// [`content_stamp`] of the file at `path`.
pub fn content_stamp_at(path: &Path) -> Option<Stamp> {
    let mut f = File::open(path).ok()?;
    let m = f.metadata().ok()?;
    content_stamp(&m, &mut f)
}

/// [`content_stamp`] of an open file, read from its start and put back at its start.
pub fn content_stamp_of(file: &File) -> Option<Stamp> {
    use std::io::{Seek, SeekFrom};
    let mut f = file;
    f.seek(SeekFrom::Start(0)).ok()?;
    let m = f.metadata().ok()?;
    let s = content_stamp(&m, &mut f);
    f.seek(SeekFrom::Start(0)).ok()?;
    s
}

/// How long a signature found good is taken as good for the very same file (ebab8 11-28 09:54).
pub const SIG_TTL: std::time::Duration = std::time::Duration::from_secs(600);

/// What tells one file from another for [`checked_once`]: its size and last write, and on
/// unix its inode, device and status-change time (ctime: set by the system on any write,
/// rename or mode change, not by a program); on Windows its creation and last write times.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stamp {
    len: u64,
    modified: Option<std::time::SystemTime>,
    a: u64,
    b: u64,
    c: i64,
    /// The content's SHA-256 ([`content_stamp`]); none for a look ([`Strength::Look`]).
    sha: Option<[u8; 32]>,
}

/// [`Stamp`] of a file's metadata.
pub fn stamp_of(m: &std::fs::Metadata) -> Stamp {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Stamp {
            len: m.len(),
            modified: m.modified().ok(),
            a: m.ino(),
            b: m.dev(),
            c: m.ctime()
                .wrapping_mul(1_000_000_000)
                .wrapping_add(m.ctime_nsec()),
            sha: None,
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        Stamp {
            len: m.len(),
            modified: m.modified().ok(),
            a: m.creation_time(),
            b: m.last_write_time(),
            c: 0,
            sha: None,
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        Stamp {
            len: m.len(),
            modified: m.modified().ok(),
            a: 0,
            b: 0,
            c: 0,
            sha: None,
        }
    }
}

type SeenKey = (&'static str, String, PathBuf);
type Seen =
    std::collections::HashMap<SeenKey, (Stamp, std::time::Instant, Result<(), &'static str>)>;
static SIG_SEEN: std::sync::Mutex<Option<Seen>> = std::sync::Mutex::new(None);

/// How long a no is answered again without a new check (DECISION-guide-nonblocking §二 2: a
/// broken program is not checked on every read; it is still a no, never a yes).
pub const NO_TTL: std::time::Duration = std::time::Duration::from_secs(30);

/// The kept answer for `path` whose stamp is `now_stamp`: a yes younger than [`SIG_TTL`], a no
/// younger than [`NO_TTL`]; none ⇒ it has to be checked.
pub fn cached_answer(
    what: &'static str,
    who: &str,
    path: &Path,
    now_stamp: &Stamp,
    now: std::time::Instant,
) -> Option<Result<(), &'static str>> {
    let key = (what, who.to_owned(), path.to_path_buf());
    let g = SIG_SEEN.lock().unwrap_or_else(|e| e.into_inner());
    cached_answer_in(g.as_ref(), &key, now_stamp, now)
}

/// [`cached_answer`] in `seen` (its lock held by the caller).
fn cached_answer_in(
    seen: Option<&Seen>,
    key: &SeenKey,
    now_stamp: &Stamp,
    now: std::time::Instant,
) -> Option<Result<(), &'static str>> {
    let (s, at, got) = seen?.get(key)?;
    let age = now.saturating_duration_since(*at);
    let fresh = if got.is_ok() {
        age < SIG_TTL
    } else {
        age < NO_TTL
    };
    (*s == *now_stamp && fresh).then_some(*got)
}

/// The kept answer for `path` whose stamp is `now_stamp` whatever its age, and whether it is
/// still within [`SIG_TTL`] / [`NO_TTL`] (08de5 11-28, n=55: the page's GET session-policy
/// waited seconds for codesign once the 10 minutes were up). For what a page shows only, never
/// for what is written or run: the policy's writing checks now ([`checked_now`]), a seat open by
/// content ([`Strength::Open`]). Another file, or this one changed, has no answer.
pub fn kept_answer_any_age(
    what: &'static str,
    who: &str,
    path: &Path,
    now_stamp: &Stamp,
    now: std::time::Instant,
) -> Option<(Result<(), &'static str>, bool)> {
    let key = (what, who.to_owned(), path.to_path_buf());
    let g = SIG_SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let (s, _, got) = g.as_ref()?.get(&key)?;
    if *s != *now_stamp {
        return None;
    }
    Some((
        *got,
        cached_answer_in(g.as_ref(), &key, now_stamp, now).is_some(),
    ))
}

/// `check` (a signature check of `path` for signer `who`) once per file: the answer is kept
/// while the file's [`Stamp`] (read by `stamp`) is the same, a yes for [`SIG_TTL`], a no for
/// [`NO_TTL`]; another file, a changed one or a later time checks again, and a file that
/// changed while it was checked, or a check that gave no answer ([`ERR_UNCHECKED`]), is not
/// kept. Not a looser check: the same file gets the same
/// answer the platform gave it.
pub fn checked_once(
    what: &'static str,
    who: &str,
    path: &Path,
    stamp: impl Fn() -> Option<Stamp>,
    now: std::time::Instant,
    check: impl FnOnce() -> Result<(), &'static str>,
) -> Result<(), &'static str> {
    let Some(before) = stamp() else {
        return check();
    };
    if let Some(got) = cached_answer(what, who, path, &before, now) {
        return got;
    }
    kept_check(what, who, path, before, &stamp, now, check)
}

/// `check` made now whatever is kept, its answer kept as [`checked_once`] keeps one (for the
/// looks after). The policy's writing (3e53b REVIEW-copilotnode r7 L1): a kept yes is keyed by
/// metadata the same account can put back, and the writing is the one check of revocation, so
/// it never takes one.
pub fn checked_now(
    what: &'static str,
    who: &str,
    path: &Path,
    stamp: impl Fn() -> Option<Stamp>,
    now: std::time::Instant,
    check: impl FnOnce() -> Result<(), &'static str>,
) -> Result<(), &'static str> {
    match stamp() {
        Some(before) => kept_check(what, who, path, before, &stamp, now, check),
        None => check(),
    }
}

fn kept_check(
    what: &'static str,
    who: &str,
    path: &Path,
    before: Stamp,
    stamp: &impl Fn() -> Option<Stamp>,
    now: std::time::Instant,
    check: impl FnOnce() -> Result<(), &'static str>,
) -> Result<(), &'static str> {
    let got = check();
    if got != Err(ERR_UNCHECKED) && stamp().as_ref() == Some(&before) {
        SIG_SEEN
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert_with(Default::default)
            .insert(
                (what, who.to_owned(), path.to_path_buf()),
                (before, now, got),
            );
    }
    got
}

/// `/usr/bin/codesign --verify --strict -R=<requirement> <path>`, empty environment, nothing
/// read back but the exit. (macOS has no read-only lock: the hash before and after is the
/// narrowing, IFACE §3.3, said as is.)
#[cfg(target_os = "macos")]
fn mac_codesign(path: &Path, requirement: &str) -> Result<(), &'static str> {
    use std::os::unix::process::CommandExt;
    let mut c = std::process::Command::new("/usr/bin/codesign");
    c.arg("--verify")
        .arg("--strict")
        .arg(format!("-R={requirement}"))
        .arg("--")
        .arg(path)
        .env_clear()
        .process_group(0);
    // out of the darwin background tier aibd's children inherit: the same codesign took
    // 7.2-12.3 s background against 1.8-2.0 s (6770f 11-28 10:40; ebab8 10:41, B1)
    aib_sys::background::foreground_child(&mut c);
    // a bound, and at the bound its group is killed and reaped (DECISION-guide-nonblocking §二 2)
    let (code, _) = crate::gh_view::run_timed(c, &crate::timers::CODESIGN_WAIT, None);
    match code {
        Some(0) => Ok(()),
        Some(_) => Err("not_trusted"),
        // not started, or killed at the bound: no answer, never kept as a no
        None => Err(ERR_UNCHECKED),
    }
}

/// A signature check that gave no answer (not started, or killed at its bound): a refusal
/// where it is asked, never kept by [`checked_once`] (a slow check is not a broken program).
pub const ERR_UNCHECKED: &str = "not_checked";

/// The refusal when a program in aibd's providers folder has no row in the measured table.
pub const ERR_UNMEASURED: &str = "provider_unmeasured";

/// The refusal when the data folder, the providers folder or a provider / version folder on
/// the way to a placed program is a link or junction (3e53b r10): aibd starts its programs
/// only from its own folders. A customer who made the data folder a link gets this word.
pub const ERR_LINKED: &str = "provider_path_linked";

/// One line on what to do about a refusal word, for the seat's reply and the API message;
/// empty when there is nothing the customer can do (f163c REVIEW-…-1c836c88 N1).
pub fn what_to_do(word: &str) -> &'static str {
    match word {
        ERR_LINKED => "(AIB 的資料夾或其下的 providers / 品牌 / 版本夾是連結(symlink / junction);請把 AIB 的資料夾設成實際位置，不要指向連結)",
        ERR_UNMEASURED => "(這個版本不在 AIB 驗過的清單上;請聯絡我們協助換成驗過的版本)",
        provider_fetch::ERR_VERIFY => "(放好的程式和量過的不一樣，或開席設定指到的不是那支程式;請讓 AIB 重新安裝;若重裝後仍是這個錯，開席設定指錯了，請聯絡我們協助重設)",
        _ => "",
    }
}

/// Opening a seat (L1 / L2 接點; 3e53b REVIEW-w2policy-90856 L1): when the program the policy
/// names is one aibd placed (`<data>/providers/<provider>/<version>/<name>`), check it against
/// this machine's row of the measured table again, now, and give back the checked handle; the
/// caller keeps it until the seat's program has started (on Windows nobody can change the file
/// meanwhile). A program found elsewhere is the customer's own: `None`, the policy rules it.
pub fn placed_for_seat(data: &Path, program: &Path) -> Result<Option<File>, &'static str> {
    let row = |p: &str, v: &str| {
        let m = aib_seatopen::measured_for(p, provider_fetch::this_platform()?)?;
        (m.version == v).then(|| FetchRow::from(m))
    };
    placed_check(data, program, &row)
}

fn placed_check(
    data: &Path,
    program: &Path,
    row_for: &dyn Fn(&str, &str) -> Option<FetchRow>,
) -> Result<Option<File>, &'static str> {
    // the folder placed_dir puts every provider under, as written and as the disk names it
    let root = data.join("providers");
    let root_real = std::fs::canonicalize(&root).ok();
    let real = std::fs::canonicalize(program).ok();
    let under =
        |p: &Path| p.starts_with(&root) || root_real.as_ref().is_some_and(|r| p.starts_with(r));
    // in the folder by its own name or by where it really is (a link out of the folder, a
    // link into it, another letter case on Windows): either way it must be a placed program
    if !under(program) && !real.as_deref().is_some_and(under) {
        return Ok(None);
    }
    let (Some(root_real), Some(real)) = (root_real, real) else {
        return Err(provider_fetch::ERR_VERIFY);
    };
    let Ok(rest) = real.strip_prefix(&root_real) else {
        return Err(provider_fetch::ERR_VERIFY);
    };
    let parts: Vec<&str> = rest.iter().filter_map(|c| c.to_str()).collect();
    let [provider, version, _] = parts.as_slice() else {
        return Err(provider_fetch::ERR_VERIFY);
    };
    let row = row_for(provider, version).ok_or(ERR_UNMEASURED)?;
    // the policy names exactly this row's placed program, as written (3e53b 05:13 point 1),
    // and no step of that path from the providers folder down is a link or junction: a step
    // changed after the check would change what argv[0] runs (3e53b r6 L2)
    let dir = provider_fetch::placed_dir(data, &row);
    let want = dir.join(provider_fetch::program_name(&row.provider));
    let same = program == want && std::fs::canonicalize(&want).is_ok_and(|w| w == real);
    // <data> itself too (3e53b r8 N1)
    let steps = [
        data.to_path_buf(),
        root.clone(),
        root.join(&row.provider),
        dir,
    ];
    let no_link = steps.iter().all(|d| {
        std::fs::symlink_metadata(d).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
    });
    let plain = std::fs::symlink_metadata(program).is_ok_and(|m| m.file_type().is_file());
    if !no_link {
        return Err(ERR_LINKED);
    }
    if !same || !plain {
        return Err(provider_fetch::ERR_VERIFY);
    }
    provider_fetch::verify_placed(&row, &real).map(Some)
}

/// Download `m` (this machine's row of the measured table), check P then the maker's
/// signature, place it; the placed path. The signer is [`signed_by_maker`], fixed here.
pub fn fetch_measured(
    data: &Path,
    m: &Measured,
    fetch: &dyn Fetch,
    cancel: &AtomicBool,
    progress: &Progress,
) -> Result<PathBuf, &'static str> {
    let row = FetchRow::from(m);
    let provider = row.provider.clone();
    let sign = move |p: &Path, f: &File| signed_by_maker(&provider, p, f);
    provider_fetch::run(data, &row, fetch, &sign, cancel, progress)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ebab8 11-28 09:54: a signature is checked once per file; the same file again (the
    /// guide's next GET, a seat open) starts no check; a changed or replaced file, ten minutes
    /// later, or a no checks again.
    /// GO1 (3e53b 11-28 10:01, OPINION-guide M10): a file rewritten in place with its write time
    /// put back keeps every metadata field a program can set; the content key still differs, so
    /// a seat open checks it again. A look's answer is never a seat open's.
    #[test]
    fn a_file_rewritten_in_place_with_its_time_put_back_is_checked_again_at_open() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("claude");
        std::fs::write(&p, b"aaaa").unwrap();
        let m = std::fs::metadata(&p).unwrap();
        // the same metadata, other bytes: other keys
        let a = content_stamp(&m, &mut &b"aaaa"[..]).unwrap();
        let b = content_stamp(&m, &mut &b"bbbb"[..]).unwrap();
        assert_ne!(a, b, "reason: content_not_in_the_key");
        assert_eq!(a, content_stamp(&m, &mut &b"aaaa"[..]).unwrap());
        assert_ne!(a, stamp_of(&m), "reason: look_key_is_an_open_key");
        // the real file: rewritten in place, its write time put back
        let n = std::sync::atomic::AtomicUsize::new(0);
        let yes = || {
            n.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        };
        let st = || content_stamp_at(&p);
        let t0 = std::time::Instant::now();
        checked_once("test_go1", "T", &p, st, t0, yes).unwrap();
        let was = m.modified().unwrap();
        {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new().write(true).open(&p).unwrap();
            f.write_all(b"bbbb").unwrap();
            f.set_modified(was).unwrap();
        }
        assert_eq!(std::fs::metadata(&p).unwrap().modified().unwrap(), was);
        checked_once("test_go1", "T", &p, st, t0, yes).unwrap();
        assert_eq!(
            n.load(std::sync::atomic::Ordering::SeqCst),
            2,
            "reason: rewritten_file_not_checked_again"
        );
        // an open file is read from its start and left at its start
        let f = std::fs::File::open(&p).unwrap();
        assert!(content_stamp_of(&f).is_some());
        {
            use std::io::Read;
            let mut back = String::new();
            (&f).read_to_string(&mut back).unwrap();
            assert_eq!(back, "bbbb", "reason: file_left_past_its_start");
        }
    }

    /// 3e53b REVIEW-copilotnode r7 L1: the policy's writing checks now even with a yes kept,
    /// and keeps its own answer for the looks after; a no it gets replaces the kept yes.
    #[test]
    fn a_check_made_now_takes_nothing_kept_and_keeps_its_answer() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("copilot");
        std::fs::write(&p, b"a").unwrap();
        let st = || std::fs::metadata(&p).ok().map(|m| stamp_of(&m));
        let n = std::sync::atomic::AtomicUsize::new(0);
        let yes = || {
            n.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        };
        let t0 = std::time::Instant::now();
        checked_once("test_now", "T1", &p, st, t0, yes).unwrap();
        assert_eq!(checked_now("test_now", "T1", &p, st, t0, yes), Ok(()));
        assert_eq!(
            n.load(std::sync::atomic::Ordering::SeqCst),
            2,
            "reason: write_took_kept_yes"
        );
        assert_eq!(
            checked_now("test_now", "T1", &p, st, t0, || Err("not_trusted")),
            Err("not_trusted")
        );
        let s = st().unwrap();
        assert_eq!(
            cached_answer("test_now", "T1", &p, &s, t0),
            Some(Err("not_trusted")),
            "reason: write_answer_not_kept"
        );
    }

    /// 08de5 11-28 (n=55 GET session-policy slow): a kept answer past its time is still the
    /// very same file's (fresh false), and none at all once the file changed.
    #[test]
    fn a_shown_answer_past_its_time_is_the_same_files_only() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("grok");
        std::fs::write(&p, b"a").unwrap();
        let st = || std::fs::metadata(&p).ok().map(|m| stamp_of(&m));
        let t0 = std::time::Instant::now();
        assert_eq!(
            kept_answer_any_age("test_any", "T1", &p, &st().unwrap(), t0),
            None,
            "reason: answer_never_checked"
        );
        checked_once("test_any", "T1", &p, st, t0, || Ok(())).unwrap();
        let s = st().unwrap();
        assert_eq!(
            kept_answer_any_age("test_any", "T1", &p, &s, t0),
            Some((Ok(()), true))
        );
        let late = t0 + SIG_TTL + std::time::Duration::from_secs(1);
        assert_eq!(cached_answer("test_any", "T1", &p, &s, late), None);
        assert_eq!(
            kept_answer_any_age("test_any", "T1", &p, &s, late),
            Some((Ok(()), false)),
            "reason: stale_answer_not_shown"
        );
        std::fs::write(&p, b"bb").unwrap();
        assert_eq!(
            kept_answer_any_age("test_any", "T1", &p, &st().unwrap(), late),
            None,
            "reason: changed_file_shown_old_answer"
        );
    }

    #[test]
    fn a_signature_is_checked_once_per_file_until_it_changes() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("claude");
        std::fs::write(&p, b"a").unwrap();
        let st = || std::fs::metadata(&p).ok().map(|m| stamp_of(&m));
        let n = std::sync::atomic::AtomicUsize::new(0);
        let yes = || {
            n.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        };
        let count = || n.load(std::sync::atomic::Ordering::SeqCst);
        let t0 = std::time::Instant::now();
        assert_eq!(checked_once("test_once", "T1", &p, st, t0, yes), Ok(()));
        assert_eq!(checked_once("test_once", "T1", &p, st, t0, yes), Ok(()));
        assert_eq!(count(), 1, "reason: checked_again_for_the_same_file");
        // another signer is its own answer
        checked_once("test_once", "T2", &p, st, t0, yes).unwrap();
        assert_eq!(count(), 2, "reason: other_signer_taken_from_cache");
        // a file put in its place (same size, another file) is checked again
        let q = t.path().join("new");
        std::fs::write(&q, b"b").unwrap();
        // the new file's own write time, as one put there later has. A look's stamp on Windows
        // is the size and the times alone (no file identity as a Unix inode gives), and two
        // files written within one tick of the clock read the same there (#904 windows-latest,
        // 11-29: "left 2 right 3" once in 34 runs). A look only shows; the check that lets a
        // program run goes by the content too (content_stamp, the test above).
        let was = std::fs::metadata(&p).unwrap().modified().unwrap();
        std::fs::OpenOptions::new()
            .write(true)
            .open(&q)
            .unwrap()
            .set_modified(was + std::time::Duration::from_secs(2))
            .unwrap();
        std::fs::rename(&q, &p).unwrap();
        checked_once("test_once", "T1", &p, st, t0, yes).unwrap();
        assert_eq!(count(), 3, "reason: replaced_file_taken_from_cache");
        // a longer one too
        std::fs::write(&p, b"bigger").unwrap();
        checked_once("test_once", "T1", &p, st, t0, yes).unwrap();
        assert_eq!(count(), 4, "reason: changed_file_taken_from_cache");
        checked_once("test_once", "T1", &p, st, t0, yes).unwrap();
        assert_eq!(count(), 4);
        // ten minutes on: checked again
        checked_once("test_once", "T1", &p, st, t0 + SIG_TTL, yes).unwrap();
        assert_eq!(count(), 5, "reason: kept_past_the_ttl");
        // a no is kept for NO_TTL only (DECISION-guide-nonblocking §二 2), and still a no
        let m = std::sync::atomic::AtomicUsize::new(0);
        let no = || {
            m.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Err("not_trusted")
        };
        let r = t.path().join("other");
        std::fs::write(&r, b"x").unwrap();
        let st2 = || std::fs::metadata(&r).ok().map(|m| stamp_of(&m));
        assert_eq!(
            checked_once("test_once", "T1", &r, st2, t0, no),
            Err("not_trusted")
        );
        assert_eq!(
            checked_once("test_once", "T1", &r, st2, t0, no),
            Err("not_trusted")
        );
        assert_eq!(
            m.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "reason: a_no_checked_on_every_read"
        );
        assert_eq!(
            checked_once("test_once", "T1", &r, st2, t0 + NO_TTL, no),
            Err("not_trusted")
        );
        assert_eq!(
            m.load(std::sync::atomic::Ordering::SeqCst),
            2,
            "reason: a_no_kept_past_its_ttl"
        );
        // a check with no answer (killed at its bound) is never kept, not even as a no
        let k = std::sync::atomic::AtomicUsize::new(0);
        let unchecked = || {
            k.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Err(ERR_UNCHECKED)
        };
        let u = t.path().join("slow");
        std::fs::write(&u, b"s").unwrap();
        let st3 = || std::fs::metadata(&u).ok().map(|m| stamp_of(&m));
        for _ in 0..2 {
            assert_eq!(
                checked_once("test_once", "T1", &u, st3, t0, unchecked),
                Err(ERR_UNCHECKED)
            );
        }
        assert_eq!(
            k.load(std::sync::atomic::Ordering::SeqCst),
            2,
            "reason: an_unanswered_check_was_kept"
        );
        // the production checks go through it (macOS codesign for the policy and seat open,
        // the maker check with Windows Authenticode)
        let src = include_str!("maker.rs").replace("\r\n", "\n");
        for want in [
            "Strength::Open => checked_once(\n            \"mac_team_open\",\n            team,\n            path,\n            || content_stamp_at(path),",
            "let stamp = || content_stamp_of(file);",
            "checked_once(\n            \"win_org\",",
            "checked_once(\n            \"mac_maker\",",
        ] {
            assert!(src.contains(want), "reason: check_not_cached {want}");
        }
    }

    /// GO7 (3e53b): codesign runs in its own group under a registered bound; at the bound the
    /// group is killed and reaped by `run_timed` (its kill is proved in gh_view's
    /// a_child_left_holding_the_output_is_killed_at_the_limit) and the answer is "no answer"
    #[test]
    fn codesign_is_bounded_and_killed_with_its_group() {
        let src = include_str!("maker.rs").replace("\r\n", "\n");
        let code = src.split("#[cfg(test)]").next().unwrap();
        let f = code
            .split("fn mac_codesign(")
            .nth(1)
            .and_then(|s| s.split("\n}\n").next())
            .unwrap();
        for want in [
            ".process_group(0);",
            "crate::gh_view::run_timed(c, &crate::timers::CODESIGN_WAIT, None);",
            "None => Err(ERR_UNCHECKED),",
            "aib_sys::background::foreground_child(&mut c);",
        ] {
            assert!(f.contains(want), "reason: codesign_unbounded {want}");
        }
        assert!(
            !f.contains(".output()") && !f.contains(".status()"),
            "reason: codesign_waits_unbounded"
        );
        assert!(
            crate::timers::ALL
                .iter()
                .any(|t| std::ptr::eq(*t, &crate::timers::CODESIGN_WAIT)),
            "reason: codesign_timer_unregistered"
        );
    }
    use sha2::{Digest, Sha256};

    /// 3e53b PLAN-mac-firstrun r1 f: the terminal and the page check the same Team IDs, each
    /// one a Team ID the requirement may carry (r2 h4); nothing else has one.
    #[test]
    fn a_policy_program_has_its_makers_team_id() {
        assert_eq!(policy_team("claude"), Some("Q6L2SF6YDW"));
        assert_eq!(policy_team("codex"), Some("2DC432GLL2"));
        // B3 (08de5 11-28): grok is checked against xAI's team, not left unchecked
        assert_eq!(policy_team("grok"), Some("5Y6N3AJ54S"));
        // B4 (08de5 11-28): agy against Google's team
        assert_eq!(policy_team("agy"), Some("EQHXZ8M8AV"));
        // copilot's native file is GitHub's, however it was installed (npm among them)
        assert_eq!(policy_team("copilot"), Some("VEKTX9H2N7"));
        for other in ["sh", "Agy", "Grok", "Claude", "Copilot", ""] {
            assert_eq!(policy_team(other), None, "{other}");
        }
        // Windows: GitHub's leaf O, whole (f163c andywin)
        assert_eq!(policy_org("copilot"), Some("GitHub, Inc."));
        for other in ["claude", "codex", "grok", "Copilot", ""] {
            assert_eq!(policy_org(other), None, "{other}");
        }
        for (_, t) in POLICY_TEAMS {
            assert!(crate::allowlist::team_id_ok(t), "{t}");
        }
    }

    struct Bytes(&'static [u8]);
    impl Fetch for Bytes {
        fn fetch(
            &self,
            _row: &FetchRow,
            out: &Path,
            _cancel: &AtomicBool,
            _progress: &Progress,
        ) -> Result<(), &'static str> {
            std::fs::write(out, self.0).map_err(|_| provider_fetch::ERR_OFFLINE)
        }
    }

    fn hex(b: &[u8]) -> String {
        Sha256::digest(b)
            .iter()
            .map(|x| format!("{x:02x}"))
            .collect()
    }

    #[test]
    fn a_measured_row_becomes_the_same_fetch_row() {
        let m = aib_seatopen::MEASURED.first().unwrap();
        let r = FetchRow::from(m);
        assert_eq!(
            (r.provider.as_str(), r.version.as_str(), r.platform.as_str()),
            (m.provider, m.version, m.platform)
        );
        assert_eq!(
            (r.url.as_str(), r.sha256.as_str(), r.size),
            (m.url, m.sha256, m.size)
        );
        // every table row is one L1 would fetch
        for m in aib_seatopen::MEASURED {
            assert!(provider_fetch::source_ok(&FetchRow::from(m)), "{m:?}");
        }
    }

    #[test]
    fn only_a_known_maker_is_checked_and_the_requirement_names_its_team() {
        let f = File::open(std::env::current_exe().unwrap()).unwrap();
        assert_eq!(
            signed_by_maker("grok", Path::new("/nonexistent"), &f),
            Err(ERR_NOT_OFFERED)
        );
        let r = mac_requirement("Q6L2SF6YDW");
        assert!(r.starts_with("anchor apple generic and "), "{r}");
        assert!(
            r.contains("certificate 1[field.1.2.840.113635.100.6.2.6] exists"),
            "{r}"
        );
        assert!(
            r.contains("certificate leaf[field.1.2.840.113635.100.6.1.13] exists"),
            "{r}"
        );
        assert!(
            r.ends_with("certificate leaf[subject.OU] = \"Q6L2SF6YDW\""),
            "{r}"
        );
    }

    /// How many times `text` (a Rust file) names `provider_fetch::run` outside comments: by
    /// path, through a glob or a renamed module, or in a `use` list, across lines and spaces
    /// (3e53b REVIEW-l2-maker r2 N).
    fn names_of_the_download(text: &str) -> usize {
        let code: String = text
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .flat_map(str::chars)
            .filter(|c| !c.is_whitespace())
            .collect();
        let m = concat!("provider_", "fetch");
        let mut n = code.matches(&format!("{m}::run")).count()
            + code.matches(&format!("{m}::*")).count()
            + code.matches(&format!("{m}as")).count();
        for (i, _) in code.match_indices(&format!("{m}::{{")) {
            // the whole list up to its own closing brace, nested lists included
            let rest = code.get(i + m.len() + 3..).unwrap_or("");
            let mut depth = 1usize;
            let end = rest
                .char_indices()
                .find(|&(_, c)| {
                    match c {
                        '{' => depth += 1,
                        '}' => depth -= 1,
                        _ => {}
                    }
                    depth == 0
                })
                .map_or(rest.len(), |(k, _)| k);
            n += rest
                .get(..end)
                .unwrap_or("")
                .split([',', '{', '}'])
                .filter(|t| *t == "run" || t.starts_with("runas") || t.starts_with("selfas"))
                .count();
        }
        n
    }

    #[test]
    fn every_way_of_naming_the_download_is_counted() {
        let m = concat!("provider_", "fetch");
        for (src, want) in [
            (format!("use crate::{m}::*;\nrun(a);"), 1),
            (format!("use crate::{m} as pf;\npf::run(a);"), 1),
            (format!("use crate::{m}::{{\n    self,\n    run,\n}};"), 1),
            (format!("use crate::{m}::{{run as go}};"), 1),
            (format!("let f = crate::{m} :: run;"), 1),
            (format!("use crate::{m}::{{self as pf}};\npf::run(a);"), 1),
            (
                format!("use crate::{m}::{{maker::{{fetch_measured}}, run}};"),
                1,
            ),
            (format!("// {m}::run\nuse crate::{m}::{{self, Fetch}};"), 0),
        ] {
            assert_eq!(names_of_the_download(&src), want, "reason: missed {src}");
        }
    }

    /// Nothing but `fetch_measured` can call `provider_fetch::run`: it is private to that module,
    /// this file is its child, and in aibd's sources this file is its one caller (the scan is a
    /// second guard; 3e53b / f163c REVIEW-l2-maker r3).
    #[test]
    fn only_fetch_measured_calls_the_download_with_a_signer() {
        let fetch = include_str!("../provider_fetch.rs");
        assert!(fetch.contains("\nfn run("), "reason: run_public");
        assert!(!fetch.contains("\npub fn run("), "reason: run_public");
        assert!(
            !fetch.contains("\npub(crate) fn run("),
            "reason: run_public"
        );
        // every child of provider_fetch sees run: the only ones are this file and the tests
        // (3e53b r3)
        let mut kids: Vec<String> = Vec::new();
        for l in fetch.lines().map(str::trim_start) {
            if l.starts_with("//") {
                continue;
            }
            for piece in l.split([';', '{']) {
                let p = piece.trim_start();
                let p = p
                    .strip_prefix("pub(crate) ")
                    .or_else(|| p.strip_prefix("pub(super) "))
                    .or_else(|| p.strip_prefix("pub "))
                    .unwrap_or(p);
                if let Some(name) = p.strip_prefix("mod ") {
                    kids.push(name.trim().to_owned());
                }
            }
        }
        assert_eq!(kids, ["maker", "tests"], "reason: another_child");
        // every aibd source file: only this one names the download, once (3e53b Nb)
        let mut callers = Vec::new();
        let mut dirs = vec![std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")];
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(&d).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    dirs.push(p);
                    continue;
                }
                if p.extension().is_none_or(|x| x != "rs") || p.ends_with("provider_fetch.rs") {
                    continue;
                }
                let text = std::fs::read_to_string(&p).unwrap();
                let name = p.file_name().unwrap().to_string_lossy().into_owned();
                for _ in 0..names_of_the_download(&text) {
                    callers.push(name.clone());
                }
            }
        }
        assert_eq!(callers, ["maker.rs"], "reason: more_callers");
    }

    /// The production path refuses a file whose hash is measured but which the maker did not
    /// sign: the signer inside cannot be swapped for one that says yes (3e53b N2).
    #[test]
    fn the_production_fetch_refuses_an_unsigned_file_with_a_measured_hash() {
        let Some(platform) = provider_fetch::this_platform() else {
            return; // not offered on this platform: run refuses before any check
        };
        let body: &'static [u8] = b"not a program the maker signed\n";
        let sha = hex(body);
        let name = if platform.starts_with("win32-") {
            "claude.exe"
        } else {
            "claude"
        };
        let url: &'static str = Box::leak(
            format!("https://downloads.claude.ai/claude-code-releases/9.9.9/{platform}/{name}")
                .into_boxed_str(),
        );
        let m = Measured {
            provider: "claude",
            version: "9.9.9",
            platform,
            url,
            sha256: Box::leak(sha.into_boxed_str()),
            size: body.len() as u64,
        };
        let data = tempfile::tempdir().unwrap();
        let got = fetch_measured(
            data.path(),
            &m,
            &Bytes(body),
            &AtomicBool::new(false),
            &Progress::default(),
        );
        assert_eq!(
            got,
            Err(provider_fetch::ERR_UNSIGNED),
            "reason: kept_unsigned"
        );
        assert!(
            !provider_fetch::placed_dir(data.path(), &FetchRow::from(&m))
                .join(name)
                .exists(),
            "reason: placed_unsigned"
        );
    }

    /// Each refusal word a customer can act on says what to do; others say nothing
    /// (f163c REVIEW-…-1c836c88 N1, 3e53b r11).
    #[test]
    fn a_refusal_the_customer_can_fix_says_how() {
        assert!(
            what_to_do(ERR_LINKED).contains("實際位置"),
            "reason: linked_no_hint"
        );
        assert!(
            !what_to_do(ERR_UNMEASURED).is_empty(),
            "reason: unmeasured_no_hint"
        );
        assert!(
            !what_to_do(provider_fetch::ERR_VERIFY).is_empty(),
            "reason: verify_no_hint"
        );
        assert_eq!(what_to_do("program_not_allowed"), "");
    }

    /// Opening a seat checks a program aibd placed against the table again and hands back the
    /// checked handle; a changed file, an unlisted version or a wrong shape is refused; a
    /// program elsewhere is left to the policy (3e53b REVIEW-w2policy-90856 L1).
    #[test]
    fn a_seat_open_checks_a_placed_program_again_and_leaves_others_to_the_policy() {
        let body: &[u8] = b"placed program bytes\n";
        let data = tempfile::tempdir().unwrap();
        let name = provider_fetch::program_name("claude");
        let dir = data.path().join("providers").join("claude").join("9.9.9");
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join(&name);
        std::fs::write(&exe, body).unwrap();
        let sha = hex(body);
        let row_for = |p: &str, v: &str| {
            (p == "claude" && v == "9.9.9").then(|| FetchRow {
                provider: "claude".into(),
                version: "9.9.9".into(),
                platform: "darwin-arm64".into(),
                url: String::new(),
                sha256: sha.clone(),
                size: body.len() as u64,
            })
        };
        let held = placed_check(data.path(), &exe, &row_for);
        assert!(
            matches!(held, Ok(Some(_))),
            "reason: placed_refused {held:?}"
        );
        drop(held);

        // a version the table does not list
        let other = data.path().join("providers").join("claude").join("1.0.0");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join(&name), body).unwrap();
        assert_eq!(
            placed_check(data.path(), &other.join(&name), &row_for).map(|f| f.is_some()),
            Err(ERR_UNMEASURED),
            "reason: unlisted_version_opened"
        );

        // a placed file changed after it was placed
        std::fs::write(&exe, b"changed after it was placed\n").unwrap();
        assert_eq!(
            placed_check(data.path(), &exe, &row_for).map(|f| f.is_some()),
            Err(provider_fetch::ERR_VERIFY),
            "reason: changed_file_opened"
        );

        // not the provider/version/name shape
        let odd = data.path().join("providers").join("claude").join("stray");
        std::fs::write(&odd, body).unwrap();
        assert_eq!(
            placed_check(data.path(), &odd, &row_for).map(|f| f.is_some()),
            Err(provider_fetch::ERR_VERIFY),
            "reason: odd_shape_opened"
        );

        // another file in the version folder: not the row's program
        let stray = dir.join("not-the-program");
        std::fs::write(&stray, body).unwrap();
        assert_eq!(
            placed_check(data.path(), &stray, &row_for).map(|f| f.is_some()),
            Err(provider_fetch::ERR_VERIFY),
            "reason: other_name_opened"
        );

        // a link in the providers folder that leads out of it, and a name that climbs out
        #[cfg(unix)]
        {
            std::fs::write(&exe, body).unwrap();
            let evil = data.path().join("evil");
            std::fs::write(&evil, body).unwrap();
            let link = dir.join("link");
            std::os::unix::fs::symlink(&evil, &link).unwrap();
            assert_eq!(
                placed_check(data.path(), &link, &row_for).map(|f| f.is_some()),
                Err(provider_fetch::ERR_VERIFY),
                "reason: link_out_opened"
            );
            // a link to the placed program itself, from outside: still a link, refused
            let alias = data.path().join("alias");
            std::os::unix::fs::symlink(&exe, &alias).unwrap();
            assert_eq!(
                placed_check(data.path(), &alias, &row_for).map(|f| f.is_some()),
                Err(provider_fetch::ERR_VERIFY),
                "reason: link_in_opened"
            );
            let climb = data.path().join("providers").join("..").join("evil");
            assert_eq!(
                placed_check(data.path(), &climb, &row_for).map(|f| f.is_some()),
                Err(provider_fetch::ERR_VERIFY),
                "reason: climb_opened"
            );

            // the providers folder itself a link (a junction on Windows): the path as written
            // and the file it reaches both look right, but the link could be pointed elsewhere
            // between the check and the start (3e53b r6 L2)
            let other = tempfile::tempdir().unwrap();
            let store = other.path().join("store");
            let vdir = store.join("claude").join("9.9.9");
            std::fs::create_dir_all(&vdir).unwrap();
            std::fs::write(vdir.join(&name), body).unwrap();
            std::os::unix::fs::symlink(&store, other.path().join("providers")).unwrap();
            let via = other
                .path()
                .join("providers")
                .join("claude")
                .join("9.9.9")
                .join(&name);
            assert_eq!(
                placed_check(other.path(), &via, &row_for).map(|f| f.is_some()),
                Err(ERR_LINKED),
                "reason: linked_step_opened"
            );
        }
        // the program itself a link to another file in its own version folder with the same
        // bytes: the path as written is the row's, and so is where it leads, but the name the
        // policy gives is a link that could be re-pointed after the check (only `plain` stops it)
        #[cfg(unix)]
        {
            let other = tempfile::tempdir().unwrap();
            let vdir = other.path().join("providers").join("claude").join("9.9.9");
            std::fs::create_dir_all(&vdir).unwrap();
            let twin = vdir.join("twin");
            std::fs::write(&twin, body).unwrap();
            let named = vdir.join(&name);
            std::os::unix::fs::symlink(&twin, &named).unwrap();
            assert_eq!(
                placed_check(other.path(), &named, &row_for).map(|f| f.is_some()),
                Err(provider_fetch::ERR_VERIFY),
                "reason: program_link_opened"
            );
        }
        // the data folder itself a link: everything under it looks right, still refused with
        // the word that says so (3e53b r10)
        #[cfg(unix)]
        {
            let other = tempfile::tempdir().unwrap();
            let real_data = other.path().join("real");
            let vdir = real_data.join("providers").join("claude").join("9.9.9");
            std::fs::create_dir_all(&vdir).unwrap();
            std::fs::write(vdir.join(&name), body).unwrap();
            let linked = other.path().join("data");
            std::os::unix::fs::symlink(&real_data, &linked).unwrap();
            let via = linked
                .join("providers")
                .join("claude")
                .join("9.9.9")
                .join(&name);
            assert_eq!(
                placed_check(&linked, &via, &row_for).map(|f| f.is_some()),
                Err(ERR_LINKED),
                "reason: linked_data_opened"
            );
        }
        // the same on Windows, with a directory link (a junction is a reparse point too, and
        // `is_symlink` is true for both; the runner can make links, so no skip)
        #[cfg(windows)]
        {
            let other = tempfile::tempdir().unwrap();
            let store = other.path().join("store");
            let vdir = store.join("claude").join("9.9.9");
            std::fs::create_dir_all(&vdir).unwrap();
            std::fs::write(vdir.join(&name), body).unwrap();
            std::os::windows::fs::symlink_dir(&store, other.path().join("providers"))
                .expect("make a directory link (the Windows runner allows it)");
            let via = other
                .path()
                .join("providers")
                .join("claude")
                .join("9.9.9")
                .join(&name);
            assert_eq!(
                placed_check(other.path(), &via, &row_for).map(|f| f.is_some()),
                Err(ERR_LINKED),
                "reason: linked_step_opened"
            );
        }

        // the customer's own program elsewhere: the policy rules it
        let own = data.path().join("elsewhere");
        std::fs::write(&own, body).unwrap();
        assert_eq!(
            placed_check(data.path(), &own, &row_for).map(|f| f.is_some()),
            Ok(false),
            "reason: own_program_checked"
        );
    }

    /// Opening a seat goes through the check above before the program starts (source check:
    /// the call sits in `start_session` before the session is started).
    #[test]
    fn opening_a_seat_calls_the_placed_check_before_the_program_starts() {
        let seats = include_str!("../seats.rs");
        let start = seats
            .find("async fn start_session(")
            .expect("start_session");
        let body = seats.get(start..).unwrap_or("");
        let check = body.find(concat!("maker::placed_for_", "seat(&data, &program)"));
        let run = body.find("start_gated(");
        assert!(
            matches!((check, run), (Some(c), Some(r)) if c < r),
            "reason: seat_open_unchecked"
        );
    }
}
