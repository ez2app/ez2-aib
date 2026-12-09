// SPDX-License-Identifier: Apache-2.0
//! The daily ssh-key sweep of a site's two `authorized_keys` files: what to take out
//! (DESIGN-p2b-sshkey-sweep r1 + r2, P2a-0 interface r4). The host reads the files, holds the
//! host lock and writes; this module only decides, with no I/O.
//!
//! - **It only narrows.** A line is taken out, or kept; no line is ever added or rewritten, and
//!   the hop is only ever closed. Opening goes through `site ssh-key add` (ticket, fingerprint,
//!   two checks).
//! - **A line it did not write stops the site** (r2 §A, aeb5c M1): a line in either file that is
//!   not in the exact shape of [`crate::roster::jump_lines`] / [`crate::roster::ct_lines`] (an
//!   old line with no end, a hand-placed key, a customer's own line) may be someone's working
//!   access the sweep cannot judge, so the site is left as it is and reported.
//! - **The jump file first** (r1 §3.3): when both files change, the host writes the jump file
//!   (the real boundary) before the container's, the reverse of `add`. If the second write
//!   fails, the jump file is already the narrower one and only the container's needs undoing.
//!   Do not "fix" this into the same order as `add`.
//! - Nothing a file holds is echoed: a dropped line is reported by its key's bytes (the host
//!   takes the fingerprint) and the member, never its text (r1 §5, 18992 N1).

use alloc::string::String;
use alloc::vec::Vec;

use crate::roster::{self, KeyUse, LinesBad, Roster};
use crate::sshkey::{valid_ssh_key, HOP_FROM, JUMP_DROPIN, NOLOGIN};

/// The sweep's systemd service, word for word (r1 §7). Installed by sheet 2, step 4 (r2 §B), not
/// before: it takes no arguments and reads no environment. A day with findings (a customer's
/// own line, a stale line) still ends 0: they go to the [`Summary`] lines, and only a real
/// failure (2 / 3 / 4 / 7) makes systemd mark the unit failed (5b560 §H, aeb5c L2 on r2).
pub const SWEEP_SERVICE: &str = "\
# Ez2 site ssh-key sweep: takes out ended, revoked and unwanted lines; never adds one. Generated; do not edit by hand.
[Unit]
Description=Ez2 site ssh-key sweep

[Service]
Type=oneshot
ExecStart=/usr/local/sbin/aib-cloud-host site ssh-key sweep
";

/// The sweep's systemd timer, word for word: every day at 00:15 UTC (most ends fall on the
/// hour; a quarter past, they have passed) and 5 minutes after a boot (5b560 12-10), caught up
/// after a stop, never moved at random.
pub const SWEEP_TIMER: &str = "\
# Ez2 site ssh-key sweep, daily. Generated; do not edit by hand.
[Unit]
Description=Ez2 site ssh-key sweep, daily

[Timer]
OnCalendar=*-*-* 00:15:00 UTC
OnBootSec=5min
Persistent=true
RandomizedDelaySec=0
Unit=ez2-sshkey-sweep.service

[Install]
WantedBy=timers.target
";

/// The unit name the two texts above are installed as (`<name>.service`, `<name>.timer`).
pub const SWEEP_UNIT: &str = "ez2-sshkey-sweep";

/// Whether the host has been cut over to jump accounts (r2 §C, afb95 L1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutOver {
    /// No [`crate::sshkey::JUMP_DROPIN_PATH`]: sheet 1B has not run. The whole sweep refuses
    /// (`not_cut_over`, 2): every container line is still the old shape and would stop or go.
    Missing,
    /// There, but not [`JUMP_DROPIN`] word for word: logged (`dropin_differs`, 1), the sweep
    /// still narrows; only `add` refuses on it.
    Differs,
    /// There, word for word.
    Same,
}

/// Read the host's jump block: `None` when the file is not there.
pub fn cut_over(dropin: Option<&str>) -> CutOver {
    match dropin {
        None => CutOver::Missing,
        Some(text) if text == JUMP_DROPIN => CutOver::Same,
        Some(_) => CutOver::Differs,
    }
}

/// Which of a site's two files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum File {
    /// The jump account's file on the host.
    Jump,
    /// The site user's file in the container.
    Ct,
}

/// What became of one line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    /// Taken out: its key is in no member's keys of the roster.
    Removed,
    /// Taken out: its key, or its member, is revoked.
    Revoked,
    /// Taken out: its end has passed.
    Expired,
    /// Taken out: the account belongs to no site.
    Orphan,
    /// Taken out: its key still opens the site, but the line says more than the roster's
    /// line (a later end, another forward, another source).
    StaleRemoved,
    /// Kept: its key opens the site and the line is the roster's except for an earlier end.
    StaleKept,
}

impl What {
    /// The word logged after `result=ok:`.
    pub fn as_str(self) -> &'static str {
        match self {
            What::Removed => "removed",
            What::Revoked => "revoked",
            What::Expired => "expired",
            What::Orphan => "orphan",
            What::StaleRemoved => "stale_removed",
            What::StaleKept => "stale_line",
        }
    }
}

/// One line taken out, or kept as stale: never its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// The file it is in.
    pub file: File,
    /// The decoded key, for the fingerprint.
    pub blob: Vec<u8>,
    /// The member whose key it is, when the roster says.
    pub member: Option<String>,
    /// What became of it.
    pub what: What,
}

/// Why a site was left as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Skip {
    /// The roster could not be read or was refused (the word of the refusal), or the site's own
    /// record could not be used (its container address).
    Unreadable(&'static str),
    /// The site's record names another tenant than the roster.
    TenantMismatch,
    /// The roster has ssh keys not migrated yet (P2a-0 §5, `roster_not_migrated`).
    NotMigrated,
    /// A line in the jump file in a shape the sweep did not write: how many, in each file
    /// (r2 §A). Lines of that kind in the container's file alone are [`SweepPlan::ct_legacy`].
    Legacy {
        /// In the jump file.
        jump: usize,
        /// In the container's file.
        ct: usize,
    },
}

impl Skip {
    /// The word logged after `refused:`.
    pub fn as_str(&self) -> &'static str {
        match self {
            Skip::Unreadable(word) => word,
            Skip::TenantMismatch => "tenant_mismatch",
            Skip::NotMigrated => "roster_not_migrated",
            Skip::Legacy { .. } => "legacy_lines",
        }
    }
}

/// The roster as the host found it for one site.
#[derive(Debug, Clone, Copy)]
pub enum RosterIn<'a> {
    /// Read, and the site's record names its tenant.
    Read(&'a Roster),
    /// Not read or refused: the word.
    Unreadable(&'static str),
    /// The site's record names another tenant.
    TenantMismatch,
    /// The account has no site record at all.
    Orphan,
}

/// One site as the host found it.
#[derive(Debug, Clone, Copy)]
pub struct SiteNow<'a> {
    /// The site code (the account is `ez2j-<code>`).
    pub code: &'a str,
    /// The container's bridge address from the site record, if it has one.
    pub ct: Option<&'a str>,
    /// Whether the hop into the container is open.
    pub hop_on: bool,
    /// The jump file's lines (empty lines are not lines).
    pub jump_actual: &'a [&'a str],
    /// The container file's lines; `None` when the container is not running or `pct exec`
    /// failed (`ct=unread`).
    pub ct_actual: Option<&'a [&'a str]>,
}

/// What to do for one site.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SweepPlan {
    /// The jump file's new lines, in their old order; `None`: leave it. Written first.
    pub jump: Option<Vec<String>>,
    /// The container file's new lines; `None`: leave it. Written after the jump file.
    pub ct: Option<Vec<String>>,
    /// Every line taken out, and every stale line kept.
    pub notes: Vec<Note>,
    /// Close the hop.
    pub hop_off: bool,
    /// End the account's sessions (P2a-0 §7c) once the files are written.
    pub disconnect: bool,
    /// Lines the roster wants that neither file has: never added (`drift_missing`).
    pub missing: usize,
    /// The account belongs to no site.
    pub orphan: bool,
    /// Why the site was left as it is, but for ended lines.
    pub skip: Option<Skip>,
    /// The container file was not read.
    pub ct_unread: bool,
    /// Lines in the container file the sweep did not write: that file and the hop are left as
    /// they are (`legacy_lines file=ct`), the jump file still narrows.
    pub ct_legacy: usize,
    /// 0, or 3 when the roster could not be used (unreadable, another tenant's, keys not
    /// migrated, the site's record unusable): what was found goes to [`Summary`], not here
    /// (5b560 §H). The host raises it to 4 / 7 when a write fails.
    pub rc: u8,
}

/// The worse of two exit codes, in the order 7 > 4 > 3 > 0 (r1 §4, r2 §E, 5b560 §H). 2 is the
/// whole run's alone (arguments, `not_cut_over`, `busy`) and never comes from a site.
pub fn worse(a: u8, b: u8) -> u8 {
    let rank = |c: u8| match c {
        7 => 3,
        4 => 2,
        3 => 1,
        _ => 0,
    };
    if rank(b) > rank(a) {
        b
    } else {
        a
    }
}

/// After how long without a new summary line the host's health says the sweep did not run.
pub const SUMMARY_STALE_HOURS: u32 = 26;

/// What the sweep found at one site, or at all of them: the one line `site verify` and the
/// host's health read (5b560 §H). Counts only: no key, no member, no line text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Summary {
    /// Lines in a shape the sweep did not write (a customer's own, a hand-placed key).
    pub foreign: usize,
    /// Lines of a live key that differ from the roster's (kept or taken out).
    pub stale: usize,
    /// Lines taken out at their end.
    pub expired: usize,
    /// Lines taken out because no live key of the roster opens the site with them: revoked,
    /// in no roster, or an orphan account's.
    pub revoked: usize,
    /// Lines the roster wants that are not there (never added).
    pub drift: usize,
}

impl Summary {
    /// One site's.
    pub fn of(plan: &SweepPlan) -> Summary {
        let count = |w: &[What]| plan.notes.iter().filter(|n| w.contains(&n.what)).count();
        let foreign = match plan.skip {
            Some(Skip::Legacy { jump, ct }) => jump + ct,
            _ => plan.ct_legacy,
        };
        Summary {
            foreign,
            stale: count(&[What::StaleKept, What::StaleRemoved]),
            expired: count(&[What::Expired]),
            revoked: count(&[What::Revoked, What::Removed, What::Orphan]),
            drift: plan.missing,
        }
    }

    /// Adds another site's.
    pub fn add(&mut self, o: Summary) {
        self.foreign += o.foreign;
        self.stale += o.stale;
        self.expired += o.expired;
        self.revoked += o.revoked;
        self.drift += o.drift;
    }

    /// Whether the site's card shows yellow: a foreign line or drift. Expired and revoked lines
    /// are the sweep doing its work and light nothing.
    pub fn lights(&self) -> bool {
        self.foreign > 0 || self.drift > 0
    }

    /// The log line: `site` is a code, or `*` for the whole run; `ts` the run's time.
    pub fn line(&self, site: &str, ts: &str) -> String {
        alloc::format!(
            "action=sweep_summary site={site} foreign={} stale={} expired={} revoked={} drift={} ts={ts}",
            self.foreign, self.stale, self.expired, self.revoked, self.drift
        )
    }
}

/// A line the sweep wrote, read back: its end (`YYYYMMDDhhmmZ`) and the key. The rest of the
/// line is compared whole against the roster's.
struct Shaped<'a> {
    end: &'a str,
    key: crate::sshkey::SshKey,
}

/// `<12 digits>Z`.
fn is_end(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 13 && b[..12].iter().all(u8::is_ascii_digit) && b[12] == b'Z'
}

/// `10.77.x.y`-like: digits and dots, nothing else.
fn is_address(s: &str) -> bool {
    !s.is_empty() && s.len() <= 15 && s.bytes().all(|c| c.is_ascii_digit() || c == b'.')
}

/// A jump-file line in exactly the shape of [`crate::roster::jump_lines`], any forward address
/// and end, one key and nothing after it.
fn shaped_jump(line: &str) -> Option<Shaped<'_>> {
    let (options, key) = line.split_once(' ')?;
    let rest = options.strip_prefix("restrict,port-forwarding,permitopen=\"")?;
    let (forward, rest) = rest.split_once(":22\",expiry-time=\"")?;
    let (end, rest) = rest.split_once('"')?;
    let tail = rest.strip_prefix(",command=\"")?;
    if tail.strip_suffix('"')? != NOLOGIN || !is_address(forward) || !is_end(end) {
        return None;
    }
    let key = valid_ssh_key(key).ok()?;
    Some(Shaped { end, key })
}

/// A container-file line in exactly the shape of [`crate::roster::ct_lines`].
fn shaped_ct(line: &str) -> Option<Shaped<'_>> {
    let (options, key) = line.split_once(' ')?;
    let rest = options.strip_prefix("from=\"")?;
    let (from, rest) = rest.split_once("\",restrict,pty,expiry-time=\"")?;
    let end = rest.strip_suffix('"')?;
    if from != HOP_FROM || !is_end(end) {
        return None;
    }
    let key = valid_ssh_key(key).ok()?;
    Some(Shaped { end, key })
}

/// Whether a jump-file line is one the sweep may judge (r2 §G).
pub fn tool_shaped_jump(line: &str) -> bool {
    shaped_jump(line).is_some()
}

/// Whether a container-file line is one the sweep may judge (r2 §G).
pub fn tool_shaped_ct(line: &str) -> bool {
    shaped_ct(line).is_some()
}

/// The member of a key in the roster, and whether the key (or member) is revoked.
fn whose(roster: &Roster, key_line: &str) -> Option<(String, bool)> {
    roster.members.iter().find_map(|m| {
        m.keys
            .iter()
            .find(|k| k.usage == KeyUse::Ssh && k.public_key == key_line)
            .map(|k| (m.identity_id.clone(), k.revoked))
    })
}

/// How one file's lines go: kept lines in their order, and the notes.
struct Judged {
    kept: Vec<String>,
    notes: Vec<Note>,
    present: Vec<String>,
}

/// Judge one file whose every line is shaped. `want` = the roster's lines for it (`None`: no
/// roster to judge by, only ended lines go).
fn judge(
    file: File,
    actual: &[&str],
    shape: fn(&str) -> Option<Shaped<'_>>,
    want: Option<&[String]>,
    roster: Option<&Roster>,
    now_word: &str,
    orphan: bool,
) -> Judged {
    let mut out = Judged {
        kept: Vec::new(),
        notes: Vec::new(),
        present: Vec::new(),
    };
    for line in actual.iter().filter(|l| !l.is_empty()) {
        let Some(s) = shape(line) else { continue };
        let member = roster.and_then(|r| whose(r, &s.key.line));
        let note = |what| Note {
            file,
            blob: s.key.blob.clone(),
            member: member.as_ref().map(|(m, _)| m.clone()),
            what,
        };
        if orphan {
            out.notes.push(note(What::Orphan));
            continue;
        }
        if s.end <= now_word {
            out.notes.push(note(What::Expired));
            continue;
        }
        let Some(want) = want else {
            out.kept.push(String::from(*line));
            continue;
        };
        if want.iter().any(|w| w.as_str() == *line) {
            out.present.push(s.key.line.clone());
            out.kept.push(String::from(*line));
            continue;
        }
        // the same key, the roster's line but for the end (r1 §3.2(d), r2 §D, afb95 N1): put
        // the roster's end in its place and compare the whole line
        let same_key = want.iter().find_map(|w| {
            let ws = shape(w)?;
            (ws.key.line == s.key.line).then_some((w, ws.end))
        });
        match same_key {
            Some((w, want_end)) => {
                let as_wanted = line.replacen(
                    &alloc::format!("expiry-time=\"{}\"", s.end),
                    &alloc::format!("expiry-time=\"{want_end}\""),
                    1,
                );
                if as_wanted == **w && s.end <= want_end {
                    out.present.push(s.key.line.clone());
                    out.notes.push(note(What::StaleKept));
                    out.kept.push(String::from(*line));
                } else {
                    out.notes.push(note(What::StaleRemoved));
                }
            }
            None => {
                let what = if member.as_ref().is_some_and(|m| m.1) {
                    What::Revoked
                } else {
                    What::Removed
                };
                out.notes.push(note(what));
            }
        }
    }
    out
}

/// What the sweep does for one site at `now` (`2026-12-10T00:15:00Z`).
pub fn plan_site(roster: RosterIn<'_>, site: &SiteNow<'_>, now: &str) -> SweepPlan {
    let mut plan = SweepPlan::default();
    let Some(now_word) = roster::expiry_now(now) else {
        plan.skip = Some(Skip::Unreadable(LinesBad::Now.as_str()));
        plan.rc = 3;
        return plan;
    };
    // a line the sweep did not write (r2 §A, afb95 L1 on r2): in the jump file (the host's) it
    // leaves the whole site as it is, orphan or not; in the container's (the customer's) only that
    // file is left, and the hop with it, while the jump file still narrows: a customer's own line
    // must not stop the host's boundary from narrowing
    let legacy = |lines: &[&str], shape: fn(&str) -> Option<Shaped<'_>>| {
        lines
            .iter()
            .filter(|l| !l.is_empty() && shape(l).is_none())
            .count()
    };
    let legacy_jump = legacy(site.jump_actual, shaped_jump);
    let legacy_ct = site.ct_actual.map_or(0, |c| legacy(c, shaped_ct));
    if legacy_jump > 0 {
        plan.skip = Some(Skip::Legacy {
            jump: legacy_jump,
            ct: legacy_ct,
        });
        plan.ct_unread = site.ct_actual.is_none();
        return plan;
    }
    plan.ct_unread = site.ct_actual.is_none();
    plan.ct_legacy = legacy_ct;
    let ct_held = legacy_ct > 0;
    let (read, orphan) = match roster {
        RosterIn::Read(r) if roster::unmigrated_ssh_keys(r) > 0 => {
            plan.skip = Some(Skip::NotMigrated);
            (None, false)
        }
        RosterIn::Read(r) => (Some(r), false),
        RosterIn::Unreadable(word) => {
            plan.skip = Some(Skip::Unreadable(word));
            (None, false)
        }
        RosterIn::TenantMismatch => {
            plan.skip = Some(Skip::TenantMismatch);
            (None, false)
        }
        RosterIn::Orphan => (None, true),
    };
    plan.orphan = orphan;
    // the roster's lines, when there is a roster to judge by
    let mut want: Option<(Vec<String>, Vec<String>)> = None;
    if let Some(r) = read {
        let lines = match site.ct {
            Some(ct) => roster::jump_lines(r, site.code, ct, now)
                .and_then(|j| Ok((j, roster::ct_lines(r, site.code, now)?))),
            None => Err(LinesBad::CtAddress),
        };
        match lines {
            Ok(l) => want = Some(l),
            Err(bad) => plan.skip = Some(Skip::Unreadable(bad.as_str())),
        }
    }
    // whose a line's key is, for the log: any roster that was read, migrated or not
    let lookup = match roster {
        RosterIn::Read(r) => Some(r),
        _ => None,
    };
    let jump = judge(
        File::Jump,
        site.jump_actual,
        shaped_jump,
        want.as_ref().map(|w| w.0.as_slice()),
        lookup,
        &now_word,
        orphan,
    );
    let ct = site.ct_actual.filter(|_| !ct_held).map(|actual| {
        judge(
            File::Ct,
            actual,
            shaped_ct,
            want.as_ref().map(|w| w.1.as_slice()),
            lookup,
            &now_word,
            orphan,
        )
    });
    let changed = |actual: &[&str], kept: &[String]| {
        actual.iter().filter(|l| !l.is_empty()).count() != kept.len()
    };
    let jump_changes = changed(site.jump_actual, &jump.kept);
    if jump_changes {
        plan.jump = Some(jump.kept.clone());
    }
    plan.notes.extend(jump.notes);
    let mut ct_changes = false;
    if let (Some(judged), Some(actual)) = (ct, site.ct_actual) {
        ct_changes = changed(actual, &judged.kept);
        if ct_changes {
            plan.ct = Some(judged.kept);
        }
        plan.notes.extend(judged.notes);
        if let Some((_, want_ct)) = &want {
            plan.missing += missing(want_ct, &judged.present, shaped_ct);
        }
    }
    if let Some((want_jump, _)) = &want {
        plan.missing += missing(want_jump, &jump.present, shaped_jump);
        plan.hop_off = site.hop_on && want_jump.is_empty() && !ct_held;
    }
    if orphan {
        plan.hop_off = site.hop_on && !ct_held;
    }
    plan.disconnect = jump_changes || ct_changes || orphan;
    // a roster that could not be used is a failure; anything found is the summary's
    if plan.skip.is_some() {
        plan.rc = 3;
    }
    plan
}

/// How many of the roster's lines have no line of their key in the file.
fn missing(want: &[String], present: &[String], shape: fn(&str) -> Option<Shaped<'_>>) -> usize {
    want.iter()
        .filter(|w| shape(w).is_some_and(|s| !present.contains(&s.key.line)))
        .count()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use alloc::format;
    use alloc::string::ToString;
    use serde_json::{json, Value};

    /// A made-up key: the fixed ed25519 header and filler (as roster's tests).
    fn key(n: u8) -> String {
        let fill = char::from(b'A' + n);
        format!(
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAI{}",
            core::iter::repeat_n(fill, 43).collect::<String>()
        )
    }

    const SITES: &[&str] = &["site2", "site3"];
    const NOW: &str = "2026-12-10T00:15:00Z";
    const CT: &str = "10.77.0.12";

    fn sample() -> Value {
        json!({
            "tenant_id": "t-aaa",
            "members": [
                {"identity_id": "m-01", "roles": ["owner"], "scope": "tenant", "keys": [
                    {"public_key": key(1), "use": "ssh", "added": "2026-11-11T00:00:00Z", "expires": "2027-02-01T00:00:00Z", "sites": ["site3"]},
                    {"public_key": key(2), "use": "ssh", "added": "2026-11-11T00:00:00Z", "revoked": "2026-12-01T00:00:00Z", "expires": "2027-02-01T00:00:00Z", "sites": ["site3"]}]},
                {"identity_id": "m-02", "roles": ["admin"], "scope": ["site3"], "keys": [
                    {"public_key": key(4), "use": "ssh", "added": "2026-11-11T00:00:00Z", "expires": "2026-12-22T09:30:00Z", "sites": ["site3"]}]},
            ]
        })
    }

    fn read(v: &Value) -> Roster {
        roster::parse(&v.to_string(), SITES).unwrap()
    }

    fn jl(k: &str, end: &str) -> String {
        format!("restrict,port-forwarding,permitopen=\"{CT}:22\",expiry-time=\"{end}\",command=\"/usr/sbin/nologin\" {k}")
    }

    fn cl(k: &str, end: &str) -> String {
        format!("from=\"10.77.0.1\",restrict,pty,expiry-time=\"{end}\" {k}")
    }

    fn site<'a>(jump: &'a [&'a str], ct: Option<&'a [&'a str]>, hop_on: bool) -> SiteNow<'a> {
        SiteNow {
            code: "site3",
            ct: Some(CT),
            hop_on,
            jump_actual: jump,
            ct_actual: ct,
        }
    }

    fn whats(p: &SweepPlan) -> Vec<(File, What)> {
        p.notes.iter().map(|n| (n.file, n.what)).collect()
    }

    #[test]
    fn the_roster_s_lines_are_left_and_nothing_is_written() {
        let r = read(&sample());
        let (j1, j4) = (jl(&key(1), "202702010000Z"), jl(&key(4), "202612220930Z"));
        let (c1, c4) = (cl(&key(1), "202702010000Z"), cl(&key(4), "202612220930Z"));
        let jump = [j1.as_str(), j4.as_str()];
        let ct = [c1.as_str(), "", c4.as_str()];
        let p = plan_site(RosterIn::Read(&r), &site(&jump, Some(&ct[..]), true), NOW);
        assert_eq!(p.jump, None);
        assert_eq!(p.ct, None);
        assert!(p.notes.is_empty());
        assert!(!p.hop_off && !p.disconnect);
        assert_eq!((p.missing, p.rc), (0, 0));
    }

    #[test]
    fn revoked_unknown_and_ended_lines_go_jump_file_first_and_none_is_added() {
        let r = read(&sample());
        let j1 = jl(&key(1), "202702010000Z");
        let j2 = jl(&key(2), "202702010000Z"); // revoked in the roster
        let j7 = jl(&key(7), "202702010000Z"); // in no roster
        let j8 = jl(&key(8), "202612100015Z"); // ended at now
        let jump = [j2.as_str(), j1.as_str(), j7.as_str(), j8.as_str()];
        let c1 = cl(&key(1), "202702010000Z");
        let ct = [c1.as_str()];
        let p = plan_site(RosterIn::Read(&r), &site(&jump, Some(&ct[..]), true), NOW);
        // the kept line in its old order; key 4 is the roster's but in neither file: not added
        assert_eq!(p.jump, Some(vec![j1.clone()]));
        assert_eq!(p.ct, None);
        assert_eq!(
            whats(&p),
            [
                (File::Jump, What::Revoked),
                (File::Jump, What::Removed),
                (File::Jump, What::Expired),
            ]
        );
        let members: Vec<Option<&str>> = p.notes.iter().map(|n| n.member.as_deref()).collect();
        assert_eq!(members, [Some("m-01"), None, None]);
        assert_eq!(p.missing, 2, "key 4: one line in each file");
        assert!(p.disconnect && !p.hop_off);
        assert_eq!(p.rc, 0, "what was found is the summary's, not a failure");
        // the end is a minute: one minute before now the line still opens
        let j9 = jl(&key(1), "202612100016Z");
        let p = plan_site(RosterIn::Read(&r), &site(&[j9.as_str()], None, true), NOW);
        assert!(!whats(&p).contains(&(File::Jump, What::Expired)));
    }

    #[test]
    fn a_stale_line_stays_only_if_it_is_the_roster_s_but_for_an_earlier_end() {
        let r = read(&sample());
        let check = |line: &str| {
            let jump = [line];
            let p = plan_site(RosterIn::Read(&r), &site(&jump, None, true), NOW);
            (p.jump.clone(), whats(&p), Summary::of(&p).stale)
        };
        // earlier than the roster's end: kept, logged, 1
        let earlier = jl(&key(1), "202701010000Z");
        assert_eq!(
            check(&earlier),
            (None, vec![(File::Jump, What::StaleKept)], 1)
        );
        // the same end: not stale at all
        assert_eq!(check(&jl(&key(1), "202702010000Z")).1, []);
        // later: taken out
        let later = jl(&key(1), "202703010000Z");
        assert_eq!(
            check(&later),
            (Some(vec![]), vec![(File::Jump, What::StaleRemoved)], 1)
        );
        // an earlier end but a forward to another container: taken out
        let moved = earlier.replace(CT, "10.77.0.99");
        assert_eq!(
            check(&moved),
            (Some(vec![]), vec![(File::Jump, What::StaleRemoved)], 1)
        );
    }

    #[test]
    fn a_line_the_sweep_did_not_write_leaves_its_file_and_a_jump_one_the_site() {
        let r = read(&sample());
        let j1 = jl(&key(1), "202702010000Z");
        let j2 = jl(&key(2), "202702010000Z"); // revoked: would go
        let ok = cl(&key(1), "202702010000Z");
        let old = format!("restrict,pty {} m-01", key(1)); // no end
        let two = format!(
            "from=\"10.77.0.1\",restrict,pty,expiry-time=\"202701010000Z\",expiry-time=\"202702010000Z\" {}",
            key(1)
        );
        let comment = format!("{ok} me@laptop");
        let wide = ok.replace("10.77.0.1", "0.0.0.0/0");
        let other_from = ok.replace("10.77.0.1", "10.77.0.9");
        // in the container's file: that file and the hop stay, the jump file still narrows
        for bad in [
            old.as_str(),
            two.as_str(),
            comment.as_str(),
            wide.as_str(),
            other_from.as_str(),
            "garbage",
        ] {
            let jump = [j1.as_str(), j2.as_str()];
            let ct = [ok.as_str(), bad];
            let p = plan_site(RosterIn::Read(&r), &site(&jump, Some(&ct[..]), true), NOW);
            assert_eq!(p.skip, None, "{bad}");
            assert_eq!(p.ct_legacy, 1, "{bad}");
            assert_eq!(p.ct, None, "{bad}");
            assert_eq!(p.jump, Some(vec![j1.clone()]), "{bad}");
            assert_eq!(whats(&p), [(File::Jump, What::Revoked)], "{bad}");
            assert!(p.disconnect, "{bad}");
            assert_eq!(p.rc, 0);
            let sum = Summary::of(&p);
            assert_eq!((sum.foreign, sum.revoked), (1, 1), "{bad}");
            assert!(sum.lights());
            // an orphan: its jump file is emptied, its hop left open for the container's line
            let p = plan_site(RosterIn::Orphan, &site(&jump, Some(&ct[..]), true), NOW);
            assert_eq!(p.jump, Some(vec![]), "{bad}");
            assert!(!p.hop_off, "{bad}");
        }
        // the roster opens nothing: the hop is still left open for the container's own line
        let mut v = sample();
        v["members"][0]["keys"][0]["sites"] = json!(["site2"]);
        v["members"][1]["keys"][0]["revoked"] = json!("2026-12-01T00:00:00Z");
        let none = read(&v);
        let ct = [old.as_str()];
        let p = plan_site(RosterIn::Read(&none), &site(&[], Some(&ct[..]), true), NOW);
        assert!(!p.hop_off);
        assert_eq!(p.ct, None);
        // in the jump file: the whole site is left as it is, orphan or not
        let shell = j2.replace("/usr/sbin/nologin", "/bin/sh");
        let no_forward = format!("restrict,port-forwarding,expiry-time=\"202702010000Z\",command=\"/usr/sbin/nologin\" {}", key(2));
        // an end one character longer, a forward to a name (aeb5c #1007 L1)
        let long_end = j2.replace("202702010000Z", "202702010000ZZ");
        let to_name = j2.replace(CT, "db.example");
        for bad in [
            shell.as_str(),
            no_forward.as_str(),
            old.as_str(),
            long_end.as_str(),
            to_name.as_str(),
        ] {
            let jump = [j2.as_str(), bad];
            let ct = [ok.as_str(), old.as_str()];
            for roster in [RosterIn::Read(&r), RosterIn::Orphan] {
                let p = plan_site(roster, &site(&jump, Some(&ct[..]), true), NOW);
                assert_eq!(p.skip, Some(Skip::Legacy { jump: 1, ct: 1 }), "{bad}");
                assert_eq!((p.jump.as_ref(), p.ct.as_ref()), (None, None), "{bad}");
                assert!(p.notes.is_empty() && !p.hop_off && !p.disconnect, "{bad}");
                assert_eq!(p.rc, 0);
                assert_eq!(Summary::of(&p).foreign, 2, "{bad}");
            }
        }
        assert_eq!(Skip::Legacy { jump: 1, ct: 0 }.as_str(), "legacy_lines");
        // the other side of the rule: the same files in the sweep's shape narrow both
        let c2 = cl(&key(2), "202702010000Z");
        let ct = [ok.as_str(), c2.as_str()];
        let p = plan_site(
            RosterIn::Read(&r),
            &site(&[j2.as_str()], Some(&ct[..]), true),
            NOW,
        );
        assert_eq!((p.skip.clone(), p.ct_legacy), (None, 0));
        assert_eq!(p.jump, Some(vec![]));
        assert_eq!(p.ct, Some(vec![ok.clone()]));
        assert!(tool_shaped_ct(&ok) && !tool_shaped_ct(&old) && !tool_shaped_ct(&two));
        assert!(tool_shaped_jump(&j2) && !tool_shaped_jump(&ok) && !tool_shaped_jump(&shell));
    }

    #[test]
    fn without_a_roster_to_judge_by_only_ended_lines_go() {
        let mut v = sample();
        v["members"][1]["keys"][0]
            .as_object_mut()
            .unwrap()
            .remove("sites");
        let unmigrated = read(&v);
        let ended = jl(&key(7), "202612010000Z");
        let live = jl(&key(7), "202702010000Z"); // in no roster: would go with a roster
        let jump = [ended.as_str(), live.as_str()];
        for (roster, skip) in [
            (RosterIn::Read(&unmigrated), Skip::NotMigrated),
            (
                RosterIn::Unreadable("roster_unread"),
                Skip::Unreadable("roster_unread"),
            ),
            (RosterIn::TenantMismatch, Skip::TenantMismatch),
        ] {
            let p = plan_site(roster, &site(&jump, None, true), NOW);
            assert_eq!(p.skip.as_ref(), Some(&skip));
            assert_eq!(p.jump, Some(vec![live.clone()]));
            assert_eq!(whats(&p), [(File::Jump, What::Expired)]);
            assert!(!p.hop_off, "the hop is never closed without a roster");
            assert!(p.ct_unread);
            assert_eq!(p.rc, 3, "a roster that cannot be used is a failure");
        }
        assert_eq!(Skip::NotMigrated.as_str(), "roster_not_migrated");
        assert_eq!(Skip::TenantMismatch.as_str(), "tenant_mismatch");
        // a site record without a container address: nothing to judge by either
        let r = read(&sample());
        let mut s = site(&jump, None, true);
        s.ct = None;
        let p = plan_site(RosterIn::Read(&r), &s, NOW);
        assert_eq!(p.skip, Some(Skip::Unreadable("bad_ct_address")));
        assert_eq!(p.jump, Some(vec![live.clone()]));
    }

    #[test]
    fn an_orphan_account_is_emptied_closed_and_cut() {
        let j1 = jl(&key(1), "202702010000Z");
        let jump = [j1.as_str()];
        let p = plan_site(RosterIn::Orphan, &site(&jump, None, true), NOW);
        assert_eq!(p.jump, Some(vec![]));
        assert_eq!(whats(&p), [(File::Jump, What::Orphan)]);
        assert!(p.orphan && p.hop_off && p.disconnect);
        assert_eq!(p.rc, 0);
        assert_eq!(Summary::of(&p).revoked, 1);
        // already empty, hop closed: still cut (it may hold a session), nothing to write
        let p = plan_site(RosterIn::Orphan, &site(&[], None, false), NOW);
        assert_eq!(p.jump, None);
        assert!(p.disconnect && !p.hop_off);
    }

    #[test]
    fn the_hop_closes_when_the_roster_opens_nothing_and_never_opens() {
        let mut v = sample();
        v["members"][0]["keys"][0]["sites"] = json!(["site2"]);
        v["members"][1]["keys"][0]["revoked"] = json!("2026-12-01T00:00:00Z");
        let r = read(&v);
        let p = plan_site(RosterIn::Read(&r), &site(&[], Some(&[][..]), true), NOW);
        assert!(p.hop_off);
        let p = plan_site(RosterIn::Read(&r), &site(&[], Some(&[][..]), false), NOW);
        assert!(!p.hop_off);
        // the roster opens site3, the hop is closed: it stays closed
        let r = read(&sample());
        let p = plan_site(RosterIn::Read(&r), &site(&[], Some(&[][..]), false), NOW);
        assert!(!p.hop_off);
        assert_eq!(p.missing, 4);
    }

    #[test]
    fn the_container_not_read_still_narrows_the_jump_file() {
        let r = read(&sample());
        let j2 = jl(&key(2), "202702010000Z");
        let p = plan_site(RosterIn::Read(&r), &site(&[j2.as_str()], None, true), NOW);
        assert_eq!(p.jump, Some(vec![]));
        assert_eq!(p.ct, None);
        assert!(p.ct_unread);
        assert_eq!(p.rc, 0);
    }

    #[test]
    fn the_summary_counts_what_was_found_and_lights_only_foreign_lines_and_drift() {
        let r = read(&sample());
        let j1 = jl(&key(1), "202701010000Z"); // stale, kept
        let j2 = jl(&key(2), "202702010000Z"); // revoked
        let j7 = jl(&key(7), "202702010000Z"); // in no roster
        let j8 = jl(&key(8), "202612010000Z"); // ended
        let jump = [j1.as_str(), j2.as_str(), j7.as_str(), j8.as_str()];
        let c1 = cl(&key(1), "202702010000Z");
        let c4 = cl(&key(4), "202612220930Z");
        let ct = [c1.as_str(), c4.as_str()];
        let p = plan_site(RosterIn::Read(&r), &site(&jump, Some(&ct[..]), true), NOW);
        let one = Summary::of(&p);
        assert_eq!(
            one,
            Summary {
                foreign: 0,
                stale: 1,
                expired: 1,
                revoked: 2,
                drift: 1,
            }
        );
        assert!(one.lights(), "drift lights");
        let quiet = Summary {
            stale: 1,
            expired: 3,
            revoked: 2,
            ..Summary::default()
        };
        assert!(!quiet.lights(), "ended and revoked lines light nothing");
        let mut all = Summary::default();
        all.add(one);
        all.add(one);
        assert_eq!((all.revoked, all.drift), (4, 2));
        assert_eq!(
            all.line("*", NOW),
            "action=sweep_summary site=* foreign=0 stale=2 expired=2 revoked=4 drift=2 ts=2026-12-10T00:15:00Z"
        );
        assert_eq!(SUMMARY_STALE_HOURS, 26);
    }

    #[test]
    fn the_cut_over_is_read_and_only_its_absence_stops() {
        assert_eq!(cut_over(None), CutOver::Missing);
        assert_eq!(cut_over(Some(JUMP_DROPIN)), CutOver::Same);
        assert_eq!(
            cut_over(Some(&format!("{JUMP_DROPIN}\tPermitTTY yes\n"))),
            CutOver::Differs
        );
    }

    #[test]
    fn exit_codes_take_the_worst_in_their_order() {
        let all = |codes: &[u8]| codes.iter().fold(0, |a, b| worse(a, *b));
        assert_eq!(all(&[0, 3, 4, 7, 0]), 7);
        assert_eq!(all(&[7, 4]), 7);
        assert_eq!(all(&[4, 7]), 7);
        assert_eq!(all(&[0, 4, 3]), 4);
        assert_eq!(all(&[3, 4]), 4);
        assert_eq!(all(&[0, 3, 0]), 3);
        assert_eq!(all(&[0, 0]), 0);
    }

    #[test]
    fn the_timer_runs_daily_at_a_quarter_past_midnight_utc_without_arguments() {
        assert!(SWEEP_TIMER.contains("\nOnCalendar=*-*-* 00:15:00 UTC\n"));
        assert_eq!(SWEEP_TIMER.matches("OnCalendar=").count(), 1);
        assert!(SWEEP_TIMER.contains("\nOnBootSec=5min\n"));
        assert_eq!(SWEEP_TIMER.matches("OnBootSec=").count(), 1);
        assert_eq!(SWEEP_UNIT, "ez2-sshkey-sweep");
        assert!(SWEEP_TIMER.contains("\nPersistent=true\n"));
        assert!(SWEEP_TIMER.contains("\nRandomizedDelaySec=0\n"));
        assert!(SWEEP_TIMER.contains(&format!("\nUnit={SWEEP_UNIT}.service\n")));
        assert!(SWEEP_SERVICE
            .contains("\nExecStart=/usr/local/sbin/aib-cloud-host site ssh-key sweep\n"));
        assert!(!SWEEP_SERVICE.contains("SuccessExitStatus"));
        assert!(!SWEEP_SERVICE.contains("Environment"));
        for w in [
            What::Removed,
            What::Revoked,
            What::Expired,
            What::Orphan,
            What::StaleRemoved,
            What::StaleKept,
        ] {
            assert!(!w.as_str().is_empty());
        }
    }
}
