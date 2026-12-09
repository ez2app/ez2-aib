//! `site ssh-key sweep [--dry-run]` (customer ssh P2b-2; DESIGN-p2b-sshkey-sweep r1-r4, P2a-0
//! interface r4): every jump account, judged by [`aib_cloud::sshkeysweep::plan_site`], its files
//! narrowed under the host lock.
//!
//! The order per site is the plan's (r1 §3.3): the jump file first (the real boundary), then the
//! container's, then the hop, then the sessions. If the container's write fails after the jump
//! file was written, the jump file is already the narrower one and is left so: only the failed
//! container write is rolled back (by the writer). Do not "fix" this into `add`'s order.
//!
//! What was found goes to the summary lines; only a failure is an exit code (5b560 §H):
//! 2 = refused before anything (arguments, `not_cut_over`, lock busy), 3 = something could not
//! be read, 4 = a write failed and was rolled back, 7 = a write failed and could not be.
//! Nothing a file holds is written to the log: keys by fingerprint, lines by count.
//!
//! Every host step is behind [`SweepHost`]; the host's own implementation reads and writes the
//! jump file with P2a-1 (`sshkeywrite`), the rest through P2a-2 (`sshkeycmd`).

use crate::opstore::Held;
use crate::sshkeycmd::{SiteSsh, SshHost};
use crate::sshkeywrite::{Before, WriteBad};
use aib_cloud::roster::Roster;
use aib_cloud::sshkeysweep::{
    cut_over, plan_site, worse, CutOver, File, Note, RosterIn, SiteNow, Summary, SweepPlan,
};

/// A tenant's roster as the host found it.
pub enum RosterRead {
    /// Read and passed every check.
    Read(Roster),
    /// Not there, unreadable or refused: the word for the log.
    Unreadable(&'static str),
}

/// The host steps a sweep takes. `Err` carries no text: the sweep logs its own fixed word.
pub trait SweepHost {
    /// The jump block's file, `None` when it is not there.
    fn dropin(&mut self) -> Result<Option<String>, ()>;
    /// Whether the host's sshd is 9.1 or newer (`None`: could not tell). Never stops a sweep.
    fn sshd_new_enough(&mut self) -> Option<bool>;
    /// The site codes of every `ez2j-*` account in passwd (the same list as `add` step 3).
    fn accounts(&mut self) -> Result<Vec<String>, ()>;
    /// The site's record; `Ok(None)`: no record (an orphan account).
    fn site(&mut self, code: &str) -> Result<Option<SiteSsh>, ()>;
    /// The tenant's roster.
    fn roster(&mut self, tenant: &str) -> RosterRead;
    /// The jump file's lines (an absent file has none).
    fn jump_lines(&mut self, code: &str) -> Result<Vec<String>, ()>;
    /// The container file's lines; `None` when the container is not running or could not be
    /// read.
    fn ct_lines(&mut self, site: &SiteSsh, code: &str) -> Option<Vec<String>>;
    /// Write the jump file whole (P2a-1 `write_key_file`).
    fn write_jump(&mut self, held: &Held, code: &str, text: &str) -> Result<(), WriteBad>;
    /// Write the container's file whole (P2a-2, inside the container).
    fn write_ct(
        &mut self,
        held: &Held,
        site: &SiteSsh,
        code: &str,
        text: &str,
    ) -> Result<(), WriteBad>;
    /// Close the hop and read it back closed.
    fn hop_off(&mut self, held: &Held, code: &str) -> Result<(), ()>;
    /// End the account's sessions on the host and the site user's from the hop in the container
    /// (P2a-0 §7c).
    fn disconnect(&mut self, code: &str, site: Option<&SiteSsh>) -> Result<(), ()>;
    /// The SHA-256 fingerprint of a key's bytes (`SHA256:…`).
    fn fingerprint(&mut self, blob: &[u8]) -> String;
    /// One line into the ssh-key log.
    fn log(&mut self, line: &str);
    /// One line to standard output (the dry run's plan).
    fn out(&mut self, line: &str);
}

/// A file's text from its lines: each ends with a newline, none at all for no line.
fn text(lines: &[String]) -> String {
    let mut t = String::new();
    for l in lines {
        t.push_str(l);
        t.push('\n');
    }
    t
}

/// The code a failed write ends the run with: a refused write changed nothing but did not
/// narrow either (3), a rolled-back one is 4, a stuck one 7.
fn write_rc(bad: &WriteBad) -> u8 {
    match bad {
        WriteBad::Refused(_) => 3,
        WriteBad::RolledBack(_) => 4,
        WriteBad::Stuck(..) => 7,
    }
}

fn file_word(f: File) -> &'static str {
    match f {
        File::Jump => "jump",
        File::Ct => "ct",
    }
}

/// One log line for one site, in the interface's §8 shape.
fn line(now: &str, code: &str, member: &str, fp: &str, result: &str) -> String {
    format!("{now} action=sweep site={code} member={member} fp={fp} ticket=- result={result}")
}

/// The log lines of a note.
fn note_line(host: &mut dyn SweepHost, now: &str, code: &str, n: &Note) -> String {
    let fp = host.fingerprint(&n.blob);
    let member = n.member.as_deref().unwrap_or("-");
    line(
        now,
        code,
        member,
        &fp,
        &format!("ok:{} file={}", n.what.as_str(), file_word(n.file)),
    )
}

/// The dry run's line for a site's plan.
fn plan_line(code: &str, p: &SweepPlan) -> String {
    let file = |f: &Option<Vec<String>>| {
        f.as_ref()
            .map_or("keep".to_owned(), |l| format!("write:{}", l.len()))
    };
    format!(
        "PLAN site={code} jump={} ct={} hop_off={} disconnect={} skip={} ct_legacy={} ct_unread={} rc={}",
        file(&p.jump),
        file(&p.ct),
        p.hop_off,
        p.disconnect,
        p.skip.as_ref().map_or("-", |s| s.as_str()),
        p.ct_legacy,
        p.ct_unread,
        p.rc
    )
}

/// One sweep at `now` (`2026-12-10T00:15:00Z`), holding the host lock. Returns the exit code.
pub fn sweep(host: &mut dyn SweepHost, held: &Held, now: &str, dry: bool) -> u8 {
    match host.dropin() {
        Err(()) => {
            host.log(&line(now, "*", "-", "-", "refused:dropin_unread"));
            return 3;
        }
        Ok(d) => match cut_over(d.as_deref()) {
            CutOver::Missing => {
                host.log(&line(now, "*", "-", "-", "refused:not_cut_over"));
                return 2;
            }
            CutOver::Differs => host.log(&line(now, "*", "-", "-", "ok:dropin_differs")),
            CutOver::Same => {}
        },
    }
    if host.sshd_new_enough() == Some(false) {
        host.log(&line(now, "*", "-", "-", "ok:sshd_too_old"));
    }
    let Ok(accounts) = host.accounts() else {
        host.log(&line(now, "*", "-", "-", "refused:accounts_unread"));
        return 3;
    };
    let mut rc = 0;
    let mut total = Summary::default();
    for code in &accounts {
        let site = match host.site(code) {
            Ok(s) => s,
            Err(()) => {
                host.log(&line(now, code, "-", "-", "refused:site_record_unread"));
                rc = worse(rc, 3);
                continue;
            }
        };
        let read = site.as_ref().map(|s| host.roster(&s.tenant));
        let roster = match (&site, &read) {
            (None, _) => RosterIn::Orphan,
            (Some(_), Some(RosterRead::Unreadable(w))) => RosterIn::Unreadable(w),
            (Some(s), Some(RosterRead::Read(r))) if r.tenant_id != s.tenant => {
                RosterIn::TenantMismatch
            }
            (Some(_), Some(RosterRead::Read(r))) => RosterIn::Read(r),
            (Some(_), None) => RosterIn::Unreadable("roster_unread"),
        };
        let Ok(jump_actual) = host.jump_lines(code) else {
            host.log(&line(now, code, "-", "-", "refused:key_file_unreadable"));
            rc = worse(rc, 3);
            continue;
        };
        let ct_actual = site.as_ref().and_then(|s| host.ct_lines(s, code));
        let jump_refs: Vec<&str> = jump_actual.iter().map(String::as_str).collect();
        let ct_refs: Option<Vec<&str>> = ct_actual
            .as_ref()
            .map(|c| c.iter().map(String::as_str).collect());
        let now_site = SiteNow {
            code,
            ct: site.as_ref().map(|s| s.ct_addr.as_str()),
            // an orphan has no record, so no container and no firewall file to close: only its
            // jump file is emptied and its sessions on the host cut
            hop_on: site.as_ref().is_some_and(|s| s.hop_on),
            jump_actual: &jump_refs,
            ct_actual: ct_refs.as_deref(),
        };
        let plan = plan_site(roster, &now_site, now);
        rc = worse(rc, plan.rc);
        let sum = Summary::of(&plan);
        total.add(sum);
        if let Some(skip) = &plan.skip {
            host.log(&line(
                now,
                code,
                "-",
                "-",
                &format!("refused:{}", skip.as_str()),
            ));
        }
        if plan.ct_legacy > 0 {
            host.log(&line(
                now,
                code,
                "-",
                "-",
                &format!("refused:legacy_lines file=ct n={}", plan.ct_legacy),
            ));
        }
        if dry {
            host.out(&plan_line(code, &plan));
            host.log(&sum.line(code, now));
            continue;
        }
        rc = worse(rc, carry_out(host, held, now, code, site.as_ref(), &plan));
        host.log(&sum.line(code, now));
    }
    host.log(&total.line("*", now));
    rc
}

/// Write what the plan says, in its order; the exit code of what failed (0 when nothing did).
fn carry_out(
    host: &mut dyn SweepHost,
    held: &Held,
    now: &str,
    code: &str,
    site: Option<&SiteSsh>,
    plan: &SweepPlan,
) -> u8 {
    let mut rc = 0;
    // the jump file first: the boundary. A failed write leaves the site's other steps undone
    if let Some(lines) = &plan.jump {
        if let Err(bad) = host.write_jump(held, code, &text(lines)) {
            host.log(&line(now, code, "-", "-", &bad.word()));
            return write_rc(&bad);
        }
    }
    // then the container's: if this fails the jump file stays the narrower one (r1 §3.3)
    if let (Some(lines), Some(s)) = (&plan.ct, site) {
        if let Err(bad) = host.write_ct(held, s, code, &text(lines)) {
            host.log(&line(now, code, "-", "-", &bad.word()));
            rc = worse(rc, write_rc(&bad));
        }
    }
    for n in &plan.notes {
        let l = note_line(host, now, code, n);
        host.log(&l);
    }
    if plan.hop_off {
        if host.hop_off(held, code).is_ok() {
            host.log(&line(now, code, "-", "-", "ok:hop_off"));
        } else {
            host.log(&line(now, code, "-", "-", "rolledback:hop_failed"));
            rc = worse(rc, 4);
        }
    }
    if plan.disconnect && host.disconnect(code, site).is_err() {
        // the files are written: no key of theirs comes in again, an old session may still be on
        host.log(&line(now, code, "-", "-", "rolledback:disconnect_failed"));
        rc = worse(rc, 4);
    }
    rc
}

/// [`SweepHost`] on the host every `site ssh-key` command shares ([`SshHost`], 18992's
/// trait; [`crate::sshkeyhost::RealHost`] on the machine). The host's site codes, read once,
/// are what each roster is checked against (`roster check`'s rule).
pub struct Bridge<'a> {
    pub host: &'a mut dyn SshHost,
    pub codes: Result<Vec<String>, String>,
    pub print: &'a mut dyn FnMut(&str),
}

impl SweepHost for Bridge<'_> {
    fn dropin(&mut self) -> Result<Option<String>, ()> {
        self.host.jump_dropin().map_err(|_| ())
    }
    fn sshd_new_enough(&mut self) -> Option<bool> {
        self.host
            .sshd_v_host()
            .ok()
            .map(|v| aib_cloud::sshkey::sshd_version_ok(&v))
    }
    fn accounts(&mut self) -> Result<Vec<String>, ()> {
        self.host.jump_accounts().map_err(|_| ())
    }
    fn site(&mut self, code: &str) -> Result<Option<SiteSsh>, ()> {
        self.host.site_ssh(code).map_err(|_| ())
    }
    fn roster(&mut self, tenant: &str) -> RosterRead {
        let Ok(codes) = &self.codes else {
            return RosterRead::Unreadable("roster_unread");
        };
        let codes: Vec<&str> = codes.iter().map(String::as_str).collect();
        match self.host.roster_text(tenant) {
            Ok(Some(text)) => match aib_cloud::roster::parse(&text, &codes) {
                Ok(r) => RosterRead::Read(r),
                Err(_) => RosterRead::Unreadable("roster_refused"),
            },
            Ok(None) => RosterRead::Unreadable("roster_missing"),
            Err(_) => RosterRead::Unreadable("roster_unread"),
        }
    }
    fn jump_lines(&mut self, code: &str) -> Result<Vec<String>, ()> {
        match self.host.read_jump_keys(code).map_err(|_| ())? {
            Before::Absent => Ok(Vec::new()),
            Before::Was(b) => {
                let t = String::from_utf8(b).map_err(|_| ())?;
                Ok(t.lines().map(str::to_owned).collect())
            }
        }
    }
    fn ct_lines(&mut self, site: &SiteSsh, code: &str) -> Option<Vec<String>> {
        self.host.read_ct_keys(site.vmid, code).ok().flatten()
    }
    fn write_jump(&mut self, held: &Held, code: &str, text: &str) -> Result<(), WriteBad> {
        self.host.write_jump_keys(held, code, text).map(|_| ())
    }
    fn write_ct(
        &mut self,
        held: &Held,
        site: &SiteSsh,
        code: &str,
        text: &str,
    ) -> Result<(), WriteBad> {
        self.host.write_ct_keys(held, site.vmid, code, text)
    }
    fn hop_off(&mut self, held: &Held, code: &str) -> Result<(), ()> {
        self.host.hop_off(held, code).map_err(|_| ())
    }
    fn disconnect(&mut self, code: &str, site: Option<&SiteSsh>) -> Result<(), ()> {
        // an orphan has no container: 0 is no container ([`crate::sshkeyhost`])
        self.host
            .disconnect(code, site.map_or(0, |s| s.vmid))
            .map_err(|_| ())
    }
    fn fingerprint(&mut self, blob: &[u8]) -> String {
        crate::gate::fingerprint(blob)
    }
    fn log(&mut self, line: &str) {
        self.host.log(line);
    }
    fn out(&mut self, line: &str) {
        (self.print)(line);
    }
}

/// `site ssh-key sweep [--dry-run | --print-units]` on this host: the host lock held for the
/// whole run (busy: exit 2, nothing read or written).
pub fn run(args: &[String]) -> Result<u8, String> {
    let ask = parse(args)?;
    if ask == Ask::PrintUnits {
        print!("{}", units_text());
        return Ok(0);
    }
    use crate::opstore as o;
    let paths = o::LockPaths::host()?;
    let secs = crate::probe::unix_now();
    let op = o::op_id(secs, o::random4()?);
    let now = aib_cloud::fresh::utc_stamp(secs);
    let mut real = crate::sshkeyhost::RealHost::host();
    let codes = crate::rostercmd::site_codes(crate::rostercmd::RECORDS);
    let mut print = |l: &str| println!("{l}");
    let held = o::with_held(&paths, &op, std::process::id(), |held| {
        let mut b = Bridge {
            host: &mut real,
            codes,
            print: &mut print,
        };
        Ok(sweep(&mut b, held, &now, ask == Ask::DryRun))
    });
    match held {
        Ok(rc) => Ok(rc),
        Err(e) => {
            real.log(&line(&now, "*", "-", "-", "refused:host_busy"));
            eprintln!("aib-cloud-host: site ssh-key sweep: {e}");
            Ok(2)
        }
    }
}

/// What `site ssh-key sweep` was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// Sweep and write.
    Sweep,
    /// Sweep, write nothing, print each site's plan.
    DryRun,
    /// Print the timer's two unit files, to be installed word for word (5b560 12-10: the sheet
    /// writes them from this, not by hand).
    PrintUnits,
}

/// The arguments after `site ssh-key sweep`: none, `--dry-run` or `--print-units`; anything
/// else (or two of them) is refused with exit 2.
pub fn parse(args: &[String]) -> Result<Ask, String> {
    match args {
        [] => Ok(Ask::Sweep),
        [a] if a == "--dry-run" => Ok(Ask::DryRun),
        [a] if a == "--print-units" => Ok(Ask::PrintUnits),
        _ => Err("usage: site ssh-key sweep [--dry-run | --print-units]".to_owned()),
    }
}

/// The two unit files, each under a `== <path>` line, for `--print-units`.
pub fn units_text() -> String {
    use aib_cloud::sshkeysweep::{SWEEP_SERVICE, SWEEP_TIMER, SWEEP_UNIT};
    format!(
        "== /etc/systemd/system/{SWEEP_UNIT}.service\n{SWEEP_SERVICE}== /etc/systemd/system/{SWEEP_UNIT}.timer\n{SWEEP_TIMER}"
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::opstore::{with_held, LockPaths};
    use aib_cloud::sshkey::JUMP_DROPIN;
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};

    const NOW: &str = "2026-12-10T00:15:00Z";
    const CT: &str = "10.77.0.12";
    const BOOT: &str = "0b0b0b0b-0000-4000-8000-000000000002";

    fn key(n: u8) -> String {
        let fill = char::from(b'A' + n);
        format!(
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAI{}",
            core::iter::repeat_n(fill, 43).collect::<String>()
        )
    }

    fn jl(k: &str, end: &str) -> String {
        format!("restrict,port-forwarding,permitopen=\"{CT}:22\",expiry-time=\"{end}\",command=\"/usr/sbin/nologin\" {k}")
    }

    fn cl(k: &str, end: &str) -> String {
        format!("from=\"10.77.0.1\",restrict,pty,expiry-time=\"{end}\" {k}")
    }

    fn roster() -> Roster {
        let v = json!({
            "tenant_id": "t-aaa",
            "members": [
                {"identity_id": "m-01", "roles": ["owner"], "scope": "tenant", "keys": [
                    {"public_key": key(1), "use": "ssh", "added": "2026-11-11T00:00:00Z", "expires": "2027-02-01T00:00:00Z", "sites": ["site3"]},
                    {"public_key": key(2), "use": "ssh", "added": "2026-11-11T00:00:00Z", "revoked": "2026-12-01T00:00:00Z", "expires": "2027-02-01T00:00:00Z", "sites": ["site3"]}]}
            ]
        });
        aib_cloud::roster::parse(&v.to_string(), &["site3"]).unwrap()
    }

    /// A host in memory: what it holds, what it was asked to do, in order.
    #[derive(Default)]
    struct Fake {
        dropin: Option<String>,
        accounts: Vec<String>,
        sites: BTreeMap<String, SiteSsh>,
        jump: BTreeMap<String, Vec<String>>,
        ct: BTreeMap<String, Vec<String>>,
        fail_jump: Option<WriteBad>,
        fail_ct: Option<WriteBad>,
        fail_disconnect: bool,
        roster_unread: bool,
        steps: Vec<String>,
        logs: Vec<String>,
        outs: Vec<String>,
    }

    impl SweepHost for Fake {
        fn dropin(&mut self) -> Result<Option<String>, ()> {
            Ok(self.dropin.clone())
        }
        fn sshd_new_enough(&mut self) -> Option<bool> {
            Some(true)
        }
        fn accounts(&mut self) -> Result<Vec<String>, ()> {
            Ok(self.accounts.clone())
        }
        fn site(&mut self, code: &str) -> Result<Option<SiteSsh>, ()> {
            Ok(self.sites.get(code).cloned())
        }
        fn roster(&mut self, _tenant: &str) -> RosterRead {
            if self.roster_unread {
                RosterRead::Unreadable("roster_unread")
            } else {
                RosterRead::Read(roster())
            }
        }
        fn jump_lines(&mut self, code: &str) -> Result<Vec<String>, ()> {
            Ok(self.jump.get(code).cloned().unwrap_or_default())
        }
        fn ct_lines(&mut self, _site: &SiteSsh, code: &str) -> Option<Vec<String>> {
            self.ct.get(code).cloned()
        }
        fn write_jump(&mut self, _held: &Held, code: &str, text: &str) -> Result<(), WriteBad> {
            self.steps.push(format!("write_jump {code}"));
            if let Some(b) = self.fail_jump.clone() {
                return Err(b);
            }
            self.jump
                .insert(code.to_owned(), text.lines().map(str::to_owned).collect());
            Ok(())
        }
        fn write_ct(
            &mut self,
            _held: &Held,
            _site: &SiteSsh,
            code: &str,
            text: &str,
        ) -> Result<(), WriteBad> {
            self.steps.push(format!("write_ct {code}"));
            if let Some(b) = self.fail_ct.clone() {
                return Err(b);
            }
            self.ct
                .insert(code.to_owned(), text.lines().map(str::to_owned).collect());
            Ok(())
        }
        fn hop_off(&mut self, _held: &Held, code: &str) -> Result<(), ()> {
            self.steps.push(format!("hop_off {code}"));
            Ok(())
        }
        fn disconnect(&mut self, code: &str, _site: Option<&SiteSsh>) -> Result<(), ()> {
            self.steps.push(format!("disconnect {code}"));
            if self.fail_disconnect {
                Err(())
            } else {
                Ok(())
            }
        }
        fn fingerprint(&mut self, blob: &[u8]) -> String {
            format!("SHA256:len{}", blob.len())
        }
        fn log(&mut self, line: &str) {
            self.logs.push(line.to_owned());
        }
        fn out(&mut self, line: &str) {
            self.outs.push(line.to_owned());
        }
    }

    fn site3() -> SiteSsh {
        SiteSsh {
            tenant: "t-aaa".into(),
            vmid: 112,
            ct_addr: CT.into(),
            hop_on: true,
        }
    }

    /// One revoked line in each file of site3; an orphan account with one line.
    fn fake() -> Fake {
        let mut f = Fake {
            dropin: Some(JUMP_DROPIN.to_owned()),
            accounts: vec!["site3".into(), "gone9".into()],
            ..Fake::default()
        };
        f.sites.insert("site3".into(), site3());
        f.jump.insert(
            "site3".into(),
            vec![jl(&key(1), "202702010000Z"), jl(&key(2), "202702010000Z")],
        );
        f.ct.insert(
            "site3".into(),
            vec![cl(&key(1), "202702010000Z"), cl(&key(2), "202702010000Z")],
        );
        f.jump
            .insert("gone9".into(), vec![jl(&key(1), "202702010000Z")]);
        f
    }

    /// Run `f` holding a host lock under a scratch folder (as sshkeywrite's tests do).
    fn locked<T>(name: &str, f: impl FnOnce(&Held) -> T) -> T {
        let d: PathBuf = std::env::temp_dir().join(format!(
            "aib-sshkeysweep-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("proc")).unwrap();
        let p = LockPaths {
            lock: d.join("host.lock"),
            proc_root: d.join("proc"),
            boot_id: d.join("boot_id"),
        };
        std::fs::write(&p.boot_id, format!("{BOOT}\n")).unwrap();
        let pid = 4322;
        let pd: &Path = &p.proc_root.join(pid.to_string());
        std::fs::create_dir_all(pd).unwrap();
        let mut stat = format!("{pid} (aib-cloud-host) S");
        for _ in 0..18 {
            stat.push_str(" 0");
        }
        stat.push_str(" 77 0 0\n");
        std::fs::write(pd.join("stat"), stat).unwrap();
        let mut out = None;
        with_held(&p, "20261210T001500Z-5a5b5c5e", pid, |h| {
            out = Some(f(h));
            Ok(())
        })
        .unwrap();
        let _ = std::fs::remove_dir_all(&d);
        out.unwrap()
    }

    fn has(logs: &[String], s: &str) -> bool {
        logs.iter().any(|l| l.contains(s))
    }

    #[test]
    fn the_jump_file_is_written_before_the_container_then_the_sessions_are_cut() {
        let mut f = fake();
        let rc = locked("order", |h| sweep(&mut f, h, NOW, false));
        assert_eq!(rc, 0);
        assert_eq!(
            f.steps,
            [
                "write_jump site3",
                "write_ct site3",
                "disconnect site3",
                "write_jump gone9",
                "disconnect gone9",
            ]
        );
        assert_eq!(f.jump["site3"], [jl(&key(1), "202702010000Z")]);
        assert_eq!(f.ct["site3"], [cl(&key(1), "202702010000Z")]);
        assert!(f.jump["gone9"].is_empty());
        assert!(has(
            &f.logs,
            "site=site3 member=m-01 fp=SHA256:len51 ticket=- result=ok:revoked file=jump"
        ));
        assert!(has(
            &f.logs,
            "site=gone9 member=- fp=SHA256:len51 ticket=- result=ok:orphan file=jump"
        ));
        assert!(has(
            &f.logs,
            "action=sweep_summary site=* foreign=0 stale=0 expired=0 revoked=3 drift=0"
        ));
        // no key text in any log line
        assert!(!f.logs.iter().any(|l| l.contains("AAAAC3")));
    }

    #[test]
    fn a_failed_container_write_leaves_the_narrower_jump_file_and_says_so() {
        let mut f = fake();
        f.fail_ct = Some(WriteBad::RolledBack("readback_differs"));
        let rc = locked("ctfail", |h| sweep(&mut f, h, NOW, false));
        assert_eq!(rc, 4);
        assert_eq!(
            f.jump["site3"],
            [jl(&key(1), "202702010000Z")],
            "the jump file stays narrowed"
        );
        assert!(has(
            &f.logs,
            "site=site3 member=- fp=- ticket=- result=rolledback:readback_differs"
        ));
        // the sessions are still cut: the jump file did change
        assert!(f.steps.contains(&"disconnect site3".to_owned()));
        let mut f = fake();
        f.fail_ct = Some(WriteBad::Stuck("readback_differs", PathBuf::from("/x")));
        assert_eq!(locked("ctstuck", |h| sweep(&mut f, h, NOW, false)), 7);
    }

    #[test]
    fn a_failed_jump_write_stops_that_site_and_the_others_are_still_swept() {
        let mut f = fake();
        f.fail_jump = Some(WriteBad::Refused("temp_exists"));
        let rc = locked("jumpfail", |h| sweep(&mut f, h, NOW, false));
        assert_eq!(rc, 3);
        assert_eq!(
            f.steps.first().map(String::as_str),
            Some("write_jump site3")
        );
        assert!(
            !f.steps.contains(&"write_ct site3".to_owned()),
            "no container write after a failed jump write"
        );
        assert!(
            f.steps.contains(&"write_jump gone9".to_owned()),
            "the next site is still swept"
        );
        assert!(has(&f.logs, "result=refused:temp_exists"));
    }

    #[test]
    fn a_dry_run_writes_nothing_and_prints_each_plan() {
        let mut f = fake();
        let rc = locked("dry", |h| sweep(&mut f, h, NOW, true));
        assert_eq!(rc, 0);
        assert!(f.steps.is_empty());
        assert_eq!(
            f.outs,
            [
                "PLAN site=site3 jump=write:1 ct=write:1 hop_off=false disconnect=true skip=- ct_legacy=0 ct_unread=false rc=0",
                "PLAN site=gone9 jump=write:0 ct=keep hop_off=false disconnect=true skip=- ct_legacy=0 ct_unread=true rc=0",
            ]
        );
        assert!(has(&f.logs, "action=sweep_summary site=site3"));
    }

    #[test]
    fn no_jump_block_stops_the_run_and_a_different_one_is_only_logged() {
        let mut f = fake();
        f.dropin = None;
        assert_eq!(locked("nocut", |h| sweep(&mut f, h, NOW, false)), 2);
        assert!(f.steps.is_empty());
        assert!(has(&f.logs, "result=refused:not_cut_over"));
        let mut f = fake();
        f.dropin = Some(format!("{JUMP_DROPIN}# more\n"));
        assert_eq!(locked("differs", |h| sweep(&mut f, h, NOW, false)), 0);
        assert!(has(&f.logs, "result=ok:dropin_differs"));
        assert!(!f.steps.is_empty());
    }

    #[test]
    fn an_unreadable_roster_is_a_failure_and_still_only_ended_lines_go() {
        let mut f = fake();
        f.roster_unread = true;
        f.jump
            .get_mut("site3")
            .unwrap()
            .push(jl(&key(7), "202612010000Z"));
        let rc = locked("unread", |h| sweep(&mut f, h, NOW, false));
        assert_eq!(rc, 3);
        assert_eq!(f.jump["site3"].len(), 2, "only the ended line went");
        assert!(has(
            &f.logs,
            "site=site3 member=- fp=- ticket=- result=refused:roster_unread"
        ));
    }

    #[test]
    fn a_failed_disconnect_is_four_after_the_files_are_written() {
        let mut f = fake();
        f.fail_disconnect = true;
        assert_eq!(locked("disc", |h| sweep(&mut f, h, NOW, false)), 4);
        assert!(has(&f.logs, "result=rolledback:disconnect_failed"));
        assert_eq!(f.jump["site3"].len(), 1);
    }

    #[test]
    fn the_arguments_are_one_of_three_and_the_units_print_word_for_word() {
        let a = |v: &[&str]| parse(&v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
        assert_eq!(a(&[]), Ok(Ask::Sweep));
        assert_eq!(a(&["--dry-run"]), Ok(Ask::DryRun));
        assert_eq!(a(&["--print-units"]), Ok(Ask::PrintUnits));
        for bad in [
            &["--dry-run", "--dry-run"][..],
            &["--dryrun"],
            &["site3"],
            &["--dry-run", "x"],
        ] {
            assert!(a(bad).is_err(), "{bad:?}");
        }
        let t = units_text();
        assert!(t.starts_with("== /etc/systemd/system/aib-cloud-sshkey-sweep.service\n# Ez2"));
        assert!(t.contains(&format!(
            "\n== /etc/systemd/system/aib-cloud-sshkey-sweep.timer\n{}",
            aib_cloud::sshkeysweep::SWEEP_TIMER
        )));
        assert_eq!(t.matches("\n== ").count(), 1);
    }
}
