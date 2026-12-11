//! `site ssh-key list | add | remove` on the host (P2a-2; P2a-0 r1 §4 / §7, r2–r5b), and
//! `drop_site` for site-remove / archive (P2b).
//!
//! Everything the command does to the host goes through [`SshHost`]: the flow here (what is
//! read, checked, written, read back, and put back in which order) is tested against a fake;
//! the real host ([`SshHost`] for the Linux host: `pct exec`, the site record's `hop` and
//! its firewall file, `useradd`, `sshd -T` / `-V`, ending connections) is shared with the
//! sweep (P2b-2). Linux host only; nothing here is for Windows.

#![allow(dead_code)] // the command line and the real host come in the next commits

use crate::jumpfile::TakenOut;
use crate::opstore::Held;
use crate::sshkeyopen::{Act, AddNote, Book, Found, KeyState, Open};
use crate::sshkeywrite::{Before, WriteBad};
use crate::stoplist::Stopped;
use aib_cloud::sshkeysweep::{tool_shaped_ct, tool_shaped_jump};

/// What the host knows of one site for its keys (001c4's P2b-2 ask).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteSsh {
    /// The tenant the site record names.
    pub tenant: String,
    /// The container.
    pub vmid: u32,
    /// The container's address on the bridge (the jump lines' `permitopen`).
    pub ct_addr: String,
    /// Whether the record says the host may reach the container's 22 (`hop: true`).
    pub hop_on: bool,
}

/// Why nobody may be let into a site now (site container design r2 §2a). What could not be
/// read is the same as what is not so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginBad {
    /// The site's user can become root in the container, or write what sshd reads.
    NotConfined,
    /// The container's sshd does not read root's key folder alone: its settings, the folder,
    /// an unfinished `site ssh-login`, or an sshd started before the settings were written.
    CtNotReady,
    /// The host's limit of connections into one site is not in force as written.
    LimitOff,
}

impl LoginBad {
    /// The word for the answer and the log.
    pub fn as_str(self) -> &'static str {
        match self {
            LoginBad::NotConfined => "site_user_not_confined",
            LoginBad::CtNotReady => "ct_login_not_ready",
            LoginBad::LimitOff => "login_limit_off",
        }
    }
}

/// The host, as `site ssh-key` and the sweep see it. Every method that changes something
/// takes [`Held`]: it runs only under the host lock. Errors are a fixed word or a short
/// reason for the log; nothing of a key's body or a token is put in them.
pub trait SshHost {
    /// The site's record: `Ok(None)` when there is no such site, `Err` when it cannot be read.
    fn site_ssh(&self, code: &str) -> Result<Option<SiteSsh>, String>;
    /// Whether the site was removed: it has no live record, and its record is among those of the
    /// removed sites, where `site remove` moves it last, once the container is destroyed. A record
    /// that is only not there is not enough.
    fn site_removed(&self, code: &str) -> bool;
    /// The tenant's roster text (`ROSTERS/<tenant>.json`); `Ok(None)` when there is none.
    fn roster_text(&self, tenant: &str) -> Result<Option<String>, String>;
    /// Writes the tenant's roster whole (temporary file, rename, read back), keeping what was
    /// there for [`SshHost::put_back_roster`].
    fn write_roster(&mut self, held: &Held, tenant: &str, text: &str) -> Result<Before, WriteBad>;
    /// Puts the roster back as it was, read back.
    fn put_back_roster(&mut self, held: &Held, tenant: &str, before: &Before) -> Result<(), ()>;
    /// The site code of every `ez2j-<code>` account in the host's passwd (only valid codes;
    /// sorted, once each): add's step 3 and the sweep read the same.
    fn jump_accounts(&self) -> Result<Vec<String>, String>;
    /// Makes `ez2j-<code>` (group `ez2jump`, shell nologin, no password) if it is not there;
    /// `Ok` once it is, read back.
    fn ensure_jump_account(&mut self, held: &Held, code: &str) -> Result<(), String>;
    /// `sshd -T`, for `user` (`-C user=<u>,host=x,addr=127.0.0.1`) or for the host as a whole.
    fn sshd_t(&self, user: Option<&str>) -> Result<String, String>;
    /// `sshd -V` on the host (stderr and stdout together).
    fn sshd_v_host(&self) -> Result<String, String>;
    /// `sshd -V` inside the container.
    fn sshd_v_ct(&self, vmid: u32) -> Result<String, String>;
    /// Whether somebody may be let into the site now; it only reads. Asked through
    /// [`site_login_ready`].
    fn site_login(&self, code: &str, site: &SiteSsh) -> Result<(), LoginBad>;
    /// Whether the host's jump block is installed: `None` = no file, else its text.
    fn jump_dropin(&self) -> Result<Option<String>, String>;
    /// The jump account's key file as it is ([`crate::sshkeywrite::read_before`]).
    fn read_jump_keys(&self, code: &str) -> Result<Before, &'static str>;
    /// What may never come in again ([`crate::stoplist`]), as it is now.
    fn stopped(&self) -> Result<Stopped, String>;
    /// Takes the lines of the key with this body out of the jump account's key file, whatever else
    /// it holds ([`crate::jumpfile::take_out`]).
    fn take_out_jump_key(
        &mut self,
        held: &Held,
        code: &str,
        base64: &str,
    ) -> Result<TakenOut, WriteBad>;
    /// Writes the jump account's key file whole ([`crate::jumpfile::write_whole`]): refused when a
    /// line holds a key stopped at the site's tenant.
    fn write_jump_keys(&mut self, held: &Held, code: &str, text: &str) -> Result<Before, WriteBad>;
    /// Puts the jump account's key file back, without a key stopped meanwhile
    /// ([`crate::jumpfile::put_back`]).
    fn put_back_jump_keys(&mut self, held: &Held, code: &str, before: &Before) -> Result<(), ()>;
    /// The site user's key file inside the container, line by line (`pct exec`, read with a
    /// cap and an RC trailer); `Ok(None)` when the container is not running.
    fn read_ct_keys(&self, vmid: u32, code: &str) -> Result<Option<Vec<String>>, String>;
    /// Takes the container's next turn: from here on no write of an earlier operation, however
    /// late it lands, changes the key file. `Ok(false)` when the container is not running. What
    /// the file held is read **after** this; one write uses the turn up.
    fn claim_ct(&mut self, held: &Held, vmid: u32, code: &str) -> Result<bool, String>;
    /// Writes the site user's key file inside the container, by the container itself
    /// (`pct exec … sh` with the text on stdin: temporary file, rename, read back); never
    /// through the container's root path from the host.
    fn write_ct_keys(
        &mut self,
        held: &Held,
        vmid: u32,
        code: &str,
        text: &str,
    ) -> Result<(), WriteBad>;
    /// Turns the hop on (record `hop: true` and its firewall rule), read back.
    fn hop_on(&mut self, held: &Held, code: &str) -> Result<(), String>;
    /// Turns the hop off, read back.
    fn hop_off(&mut self, held: &Held, code: &str) -> Result<(), String>;
    /// The hop as it is: on or off when the record, the firewall file and the compiled rules all
    /// say the same, `Ok(None)` when they do not.
    fn hop_state(&self, code: &str) -> Result<Option<bool>, String>;
    /// Removes the temporary files operation `op` left on the host for this site: the tenant's
    /// roster, the jump file, the site's record. Only those names, only regular files. (The
    /// container's go when a turn is taken, [`SshHost::claim_ct`].)
    fn clear_temps(
        &mut self,
        held: &Held,
        tenant: &str,
        code: &str,
        op: &str,
    ) -> Result<(), String>;
    /// Ends the jump account's sshd sessions on the host (that one account, never a wide
    /// pkill) and the site user's sessions from the host address inside the container; `Ok`
    /// once none are left.
    fn disconnect(&mut self, code: &str, vmid: u32) -> Result<(), String>;
    /// One line of `SSH_KEY_LOG` (r1 §8).
    fn log(&mut self, line: &str);
}

/// Why `drop_site` stopped: what site-remove / archive maps to 4 or 7 (P2a-0 r1 §4, r3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DropBad {
    /// Stopped with the site as it was (exit 4).
    RolledBack(&'static str),
    /// Stopped half way: a person looks (exit 7).
    Stuck(&'static str),
}

impl DropBad {
    /// The exit code site-remove / archive ends with.
    pub fn exit_code(&self) -> i32 {
        match self {
            DropBad::RolledBack(_) => 4,
            DropBad::Stuck(_) => 7,
        }
    }

    /// The word for the log (`rolledback:<w>` / `stuck:<w>`).
    pub fn word(&self) -> String {
        match self {
            DropBad::RolledBack(w) => format!("rolledback:{w}"),
            DropBad::Stuck(w) => format!("stuck:{w}"),
        }
    }
}

/// Takes a site's keys away before the site is removed or archived (P2a-0 r3: roster →
/// empty jump file read back → hop off → disconnect → remove the account → disconnect again
/// and read back no process → container disconnect). The caller holds the host lock.
///
/// A shell for now (P2a-0 r1 §4: P2b writes its callers and knives against it): it does
/// nothing and says so.
pub fn drop_site(_held: &Held, _code: &str) -> Result<(), DropBad> {
    Ok(())
}

// ------------------------------------------------------------------ add / remove

/// How a command ended when it did not end well: the exit code and the word for stderr and
/// the log (P2a-0 r2 §C, r5b).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CmdBad {
    /// Nothing was changed (2).
    Refused(String),
    /// A file or the site record could not be read; nothing was changed (3).
    Unread(String),
    /// Something was written and taken back; read back as it was (4).
    RolledBack(String),
    /// Taken back only in part, or a removal that could not finish: a person looks (7).
    Stuck(String),
}

impl CmdBad {
    /// The exit code.
    pub fn exit_code(&self) -> i32 {
        match self {
            CmdBad::Refused(_) => 2,
            CmdBad::Unread(_) => 3,
            CmdBad::RolledBack(_) => 4,
            CmdBad::Stuck(_) => 7,
        }
    }

    /// `refused:<w>` / `unread:<w>` / `rolledback:<w>` / `stuck:<w>`.
    pub fn word(&self) -> String {
        match self {
            CmdBad::Refused(w) => format!("refused:{w}"),
            CmdBad::Unread(w) => format!("unread:{w}"),
            CmdBad::RolledBack(w) => format!("rolledback:{w}"),
            CmdBad::Stuck(w) => format!("stuck:{w}"),
        }
    }
}

pub(crate) fn refused(w: &str) -> CmdBad {
    CmdBad::Refused(w.to_owned())
}

/// What `add` was asked (after the command line was read and the key file decoded).
pub struct AddArgs<'a> {
    pub ask: aib_cloud::sshkeyplan::AddAsk<'a>,
    /// Our own tenants (`INTERNAL_TENANTS`).
    pub internal: &'a [&'a str],
}

/// What an add did, for stdout and the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Added {
    pub kind: aib_cloud::sshkeyplan::AddKind,
    pub end: String,
}

/// The key lines of a jump or container file: the text one line per entry, ended.
fn text_of(lines: &[String]) -> String {
    lines.iter().map(|l| format!("{l}\n")).collect()
}

/// The lines a file holds now.
fn lines_of(before: &Before) -> Vec<String> {
    match before {
        Before::Absent => Vec::new(),
        Before::Was(b) => String::from_utf8_lossy(b)
            .lines()
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect(),
    }
}

/// The site's record, refused / unread as `site ssh-key` says it.
fn site_of(host: &dyn SshHost, code: &str) -> Result<SiteSsh, CmdBad> {
    match host.site_ssh(code) {
        Ok(Some(s)) => Ok(s),
        Ok(None) => Err(refused("bad_site")),
        Err(_) => Err(CmdBad::Unread("site_record".to_owned())),
    }
}

/// Whether somebody may be let into the site now (site container design r2 §2a): refused (2)
/// with [`LoginBad`]'s word when not. **Every action that writes a key line asks this** under
/// the host lock, before its first write: add, extend, vouch again, resume, change of
/// computer. What only takes away never asks: remove, stop, pause, expiry, putting back.
/// `_held` is the proof of the lock; nothing is written.
pub fn site_login_ready(
    host: &dyn SshHost,
    _held: &Held,
    code: &str,
    site: &SiteSsh,
) -> Result<(), CmdBad> {
    host.site_login(code, site).map_err(|b| refused(b.as_str()))
}

/// The tenant's roster as JSON.
pub(crate) fn roster_of(host: &dyn SshHost, tenant: &str) -> Result<serde_json::Value, CmdBad> {
    match host.roster_text(tenant) {
        Ok(Some(t)) => {
            serde_json::from_str(&t).map_err(|_| CmdBad::Unread("roster_unread".to_owned()))
        }
        Ok(None) => Err(refused("roster_missing")),
        Err(_) => Err(CmdBad::Unread("roster_unread".to_owned())),
    }
}

/// The container's key lines, read once the turn to write them is taken ([`SshHost::claim_ct`]);
/// `Ok(None)` when the container is not running.
pub(crate) fn ct_in_turn(
    host: &mut dyn SshHost,
    held: &Held,
    vmid: u32,
    code: &str,
) -> Result<Option<Vec<String>>, String> {
    if !host.claim_ct(held, vmid, code)? {
        return Ok(None);
    }
    host.read_ct_keys(vmid, code)
}

/// Every check `add` makes on the host before anything is written (r1 §7a 1–3, r2 §B, r4
/// §J): the jump block installed word for word; OpenSSH 9.1 or later on the host and in the
/// container; the site's jump account there (afb95 N2 on 2263720e24: `-C user=` of an
/// account not there differs for ever), then every `ez2j-*` account's `sshd -T` and the
/// host's own as expected.
fn host_ready(host: &mut dyn SshHost, held: &Held, code: &str, vmid: u32) -> Result<(), CmdBad> {
    match host.jump_dropin() {
        Ok(Some(t)) if t == aib_cloud::sshkey::JUMP_DROPIN => {}
        Ok(Some(_)) => return Err(refused("jump_sshd_differ")),
        Ok(None) => return Err(refused("not_cut_over")),
        Err(_) => return Err(CmdBad::Unread("jump_dropin".to_owned())),
    }
    let ok = |v: Result<String, String>| v.is_ok_and(|t| aib_cloud::sshkey::sshd_version_ok(&t));
    if !ok(host.sshd_v_host()) {
        return Err(refused("host_sshd_too_old"));
    }
    if !ok(host.sshd_v_ct(vmid)) {
        return Err(refused("ct_sshd_too_old"));
    }
    host.ensure_jump_account(held, code)
        .map_err(|_| refused("jump_account"))?;
    let sites = host
        .jump_accounts()
        .map_err(|_| CmdBad::Unread("passwd".to_owned()))?;
    if !sites.iter().any(|c| c == code) {
        return Err(refused("jump_account"));
    }
    for c in &sites {
        let t = host
            .sshd_t(Some(&aib_cloud::sshkey::jump_account(c)))
            .map_err(|_| refused("jump_sshd_differ"))?;
        if !aib_cloud::sshkey::judge_sshd_t(&t, aib_cloud::sshkey::jump_sshd_expect()).is_empty() {
            return Err(refused("jump_sshd_differ"));
        }
    }
    let t = host.sshd_t(None).map_err(|_| refused("user_ca_on"))?;
    if !aib_cloud::sshkey::judge_sshd_t(&t, aib_cloud::sshkey::GLOBAL_EXPECT).is_empty() {
        return Err(refused("user_ca_on"));
    }
    Ok(())
}

/// `site ssh-key add` (r1 §7a, r2 §B, r4 §J, r5 A): checks, then roster → container file →
/// jump file (each read back) → hop on. A step that fails puts back, in reverse, what the
/// steps before it wrote: rolled back (4) when all of it reads back, stuck (7) otherwise.
pub fn add(host: &mut dyn SshHost, held: &Held, args: &AddArgs) -> Result<Added, CmdBad> {
    let r = add_steps(host, held, args);
    let a = &args.ask;
    let result = match &r {
        Ok(d) => format!("ok kind={} until={}", kind_word(d.kind), d.end),
        Err(e) => e.word(),
    };
    let ticket = ticket_word(a.ticket);
    let line = log_line(
        a.now,
        "add",
        a.code,
        a.member,
        a.fingerprint,
        ticket,
        &result,
    );
    host.log(&line);
    r
}

fn kind_word(k: aib_cloud::sshkeyplan::AddKind) -> &'static str {
    match k {
        aib_cloud::sshkeyplan::AddKind::New => "new",
        aib_cloud::sshkeyplan::AddKind::Renew => "renew",
        aib_cloud::sshkeyplan::AddKind::NewSite => "new_site",
    }
}

fn add_steps(host: &mut dyn SshHost, held: &Held, args: &AddArgs) -> Result<Added, CmdBad> {
    let ask = &args.ask;
    let code = ask.code;
    let site = site_of(host, code)?;
    // an operation not finished may hold half of a key: nothing is added over it (pv21 §5d)
    let book = Book::beside(&held.paths().lock);
    match book.of_tenant(&site.tenant) {
        Ok(open) if open.is_empty() => {}
        Ok(_) => return Err(refused("unfinished")),
        Err(()) => return Err(CmdBad::Unread("open_records".to_owned())),
    }
    let stopped = host
        .stopped()
        .map_err(|_| CmdBad::Unread("stopped_list".to_owned()))?;
    if stopped.member(&site.tenant, ask.member) {
        return Err(refused("member_stopped"));
    }
    if stopped.ssh_key(&site.tenant, ask.fingerprint) {
        return Err(refused("key_stopped"));
    }
    let roster = roster_of(host, &site.tenant)?;
    let (new_roster, kind, end) =
        aib_cloud::sshkeyplan::plan_add(&roster, Some(site.tenant.as_str()), args.internal, ask)
            .map_err(|b| refused(b.as_str()))?;
    let change = Change {
        site: &site,
        code,
        fp: ask.fingerprint,
        by: ask.member,
        now: ask.now,
        ticket: ticket_word(ask.ticket),
        kind: kind_word(kind),
        roster: &roster,
        new_roster: &new_roster,
        stopped: &stopped,
    };
    carry_out(host, held, &change, &mut || Ok(()))?;
    Ok(Added { kind, end })
}

/// A key let in, or for longer, once the new roster is planned.
pub(crate) struct Change<'a> {
    pub site: &'a SiteSsh,
    pub code: &'a str,
    pub fp: &'a str,
    /// The member it is done for.
    pub by: &'a str,
    pub now: &'a str,
    pub ticket: &'a str,
    pub kind: &'a str,
    pub roster: &'a serde_json::Value,
    pub new_roster: &'a serde_json::Value,
    pub stopped: &'a Stopped,
}

/// Every look at the host, the record of what is about to change, then the changes. `first` is
/// asked when nothing but a write would refuse it any more; its `Err` leaves all as it was.
pub(crate) fn carry_out(
    host: &mut dyn SshHost,
    held: &Held,
    c: &Change,
    first: &mut dyn FnMut() -> Result<(), CmdBad>,
) -> Result<(), CmdBad> {
    let (code, site) = (c.code, c.site);
    site_login_ready(host, held, code, site)?;
    host_ready(host, held, code, site.vmid)?;
    // on in the record only (a run killed in the middle of it, a site shut off): nobody would get in
    if site.hop_on && host.hop_state(code) != Ok(Some(true)) {
        return Err(refused("hop_between"));
    }
    // the files as they are: a line this tool did not write leaves the site alone (r5 A)
    let jump_before = host
        .read_jump_keys(code)
        .map_err(|w| CmdBad::Unread(w.to_owned()))?;
    let ct_before = ct_in_turn(host, held, site.vmid, code)
        .map_err(|_| CmdBad::Unread("ct_keys".to_owned()))?
        .ok_or_else(|| refused("ct_not_running"))?;
    let legacy = lines_of(&jump_before).iter().any(|l| !tool_shaped_jump(l))
        || ct_before
            .iter()
            .any(|l| !l.is_empty() && !tool_shaped_ct(l));
    if legacy {
        return Err(refused("legacy_lines"));
    }
    let text = serde_json::to_string_pretty(c.new_roster).map_err(|_| refused("roster_unread"))?;
    let mut read =
        aib_cloud::roster::parse(&text, &[code]).map_err(|_| refused("roster_unread"))?;
    without_stopped(&mut read, &site.tenant, c.stopped);
    let jump = aib_cloud::roster::jump_lines(&read, code, &site.ct_addr, c.now)
        .map_err(|b| refused(b.as_str()))?;
    let ct = aib_cloud::roster::ct_lines(&read, code, c.now).map_err(|b| refused(b.as_str()))?;
    // 0. what is about to change, on disk before the first change
    let (base64, _) = key_of(c.new_roster, c.fp).ok_or_else(|| refused("roster_unread"))?;
    let record = Open {
        op: held.op().to_owned(),
        tenant: site.tenant.clone(),
        site: code.to_owned(),
        fp: c.fp.to_owned(),
        by: c.by.to_owned(),
        act: Act::Add(AddNote {
            ticket: c.ticket.to_owned(),
            kind: c.kind.to_owned(),
            before: key_state(c.roster, c.fp),
            after: key_state(c.new_roster, c.fp).ok_or_else(|| refused("roster_unread"))?,
            jump: with_key(&lines_of(&jump_before), &base64),
            ct: with_key(&ct_before, &base64),
            hop: site.hop_on,
        }),
        base64,
    };
    first()?;
    let book = Book::beside(&held.paths().lock);
    book.put(held, &record)
        .map_err(|_| refused("open_record"))?;
    let r = add_writes(host, held, code, site, &text, &ct_before, &ct, &jump);
    // done, or put back as it was: the record goes; stuck: it stays, and says so to the next
    if !matches!(r, Err(CmdBad::Stuck(_))) && book.close(held, &site.tenant, held.op()).is_err() {
        let how = if r.is_ok() { "done" } else { "put_back" };
        return Err(CmdBad::Stuck(format!("{how}_record_kept")));
    }
    r
}

/// The ssh keys of `read` that are stopped, or whose member or sponsor is, as revoked: a roster put back
/// from before the stop has them live, and the lines made out of it would bring them in again
/// (DESIGN-stop-computer-member r3 §6).
fn without_stopped(read: &mut aib_cloud::roster::Roster, tenant: &str, stopped: &Stopped) {
    for m in &mut read.members {
        let member = stopped.member(tenant, &m.identity_id)
            || m.sponsor.as_ref().is_some_and(|s| stopped.computer(s));
        for k in &mut m.keys {
            k.revoked |= member
                || crate::jumpfile::fingerprints(&k.public_key)
                    .iter()
                    .any(|f| stopped.ssh_key(tenant, f));
        }
    }
}

/// Add's changes, in order; a step that fails puts back what the steps before it wrote.
#[allow(clippy::too_many_arguments)]
fn add_writes(
    host: &mut dyn SshHost,
    held: &Held,
    code: &str,
    site: &SiteSsh,
    text: &str,
    ct_before: &[String],
    ct: &[String],
    jump: &[String],
) -> Result<(), CmdBad> {
    // 1. the roster
    let roster_before = match host.write_roster(held, &site.tenant, &format!("{text}\n")) {
        Ok(b) => b,
        Err(e) => return Err(write_failed(e)),
    };
    let mut undo: Vec<Undo> = vec![Undo::Roster(roster_before)];
    // 2. the container's file
    if let Err(e) = host.write_ct_keys(held, site.vmid, code, &text_of(ct)) {
        // stuck: the new lines may be there; put back as well, though the end stays stuck
        // (18992 L1: else the container keeps a line the roster does not have)
        if matches!(e, WriteBad::Stuck(..)) {
            undo.push(Undo::Ct(text_of(ct_before)));
        }
        return Err(undo_all(host, held, site, code, undo, e));
    }
    let ct_back = Undo::Ct(text_of(ct_before));
    undo.push(ct_back);
    // 3. the jump file
    match host.write_jump_keys(held, code, &text_of(jump)) {
        Ok(b) => undo.push(Undo::Jump(b)),
        Err(e) => return Err(undo_all(host, held, site, code, undo, e)),
    }
    // 4. the hop; one that did not come on is off again, or somebody has to look
    if !site.hop_on && host.hop_on(held, code).is_err() {
        let why = match host.hop_state(code) {
            Ok(Some(false)) => WriteBad::RolledBack("hop_failed"),
            _ => WriteBad::Stuck("hop_failed", std::path::PathBuf::new()),
        };
        return Err(undo_all(host, held, site, code, undo, why));
    }
    // never done while the firewall keeps them out (afb95 L1 on 78fe03e5e7)
    match host.hop_state(code) {
        Ok(Some(true)) => Ok(()),
        _ => Err(CmdBad::Stuck("hop_between".to_owned())),
    }
}

fn ticket_word(t: aib_cloud::sshkeyplan::Ticket<'_>) -> &str {
    match t {
        aib_cloud::sshkeyplan::Ticket::Request(w) | aib_cloud::sshkeyplan::Ticket::Sign(w) => w,
    }
}

/// What one step of add wrote, and how it is taken back.
enum Undo {
    Roster(Before),
    Ct(String),
    Jump(Before),
}

/// A write that failed with nothing of add's own to take back.
fn write_failed(e: WriteBad) -> CmdBad {
    match e {
        WriteBad::Refused(w) => CmdBad::Refused(w.to_owned()),
        WriteBad::RolledBack(w) => CmdBad::RolledBack(w.to_owned()),
        WriteBad::Stuck(w, _) => CmdBad::Stuck(w.to_owned()),
    }
}

/// Takes back what add wrote, last first; rolled back when every step reads back as it was,
/// stuck when one does not (or the failed write itself was stuck).
fn undo_all(
    host: &mut dyn SshHost,
    held: &Held,
    site: &SiteSsh,
    code: &str,
    undo: Vec<Undo>,
    why: WriteBad,
) -> CmdBad {
    let (word, mut stuck) = match &why {
        WriteBad::Refused(w) | WriteBad::RolledBack(w) => (*w, false),
        WriteBad::Stuck(w, _) => (*w, true),
    };
    for u in undo.into_iter().rev() {
        let back = match u {
            Undo::Jump(b) => host.put_back_jump_keys(held, code, &b),
            Undo::Ct(t) => match host.claim_ct(held, site.vmid, code) {
                Ok(true) => host
                    .write_ct_keys(held, site.vmid, code, &t)
                    .map_err(|_| ()),
                _ => Err(()),
            },
            Undo::Roster(b) => host.put_back_roster(held, &site.tenant, &b),
        };
        stuck |= back.is_err();
    }
    if stuck {
        CmdBad::Stuck(word.to_owned())
    } else {
        CmdBad::RolledBack(word.to_owned())
    }
}

/// What a remove did. `legacy_lines`: lines left that this tool did not write, at every site
/// the key opened (the page says support will look at them; P4 API r2 §3). `ct_skipped`: sites
/// whose container was not running, so its file still holds the key's line until a sweep
/// (afb95 N2 on bc543f24ed; the jump file no longer lets it in).
///
/// `unfinished`: the tenant's operations still not finished once this is done. `hop_unfinished`:
/// sites whose hop stayed on only for a key such an operation half added (afb95 N3 on pv21 r2).
/// `sites_removed`: sites the roster still names that were removed since.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Removed {
    pub legacy_lines: usize,
    pub ct_skipped: usize,
    pub unfinished: usize,
    pub hop_unfinished: usize,
    pub sites_removed: usize,
}

impl Removed {
    /// The counts not always said: only those that are not 0.
    fn more(&self) -> Vec<(&'static str, usize)> {
        [
            ("unfinished", self.unfinished),
            ("hop_unfinished", self.hop_unfinished),
            ("sites_removed", self.sites_removed),
        ]
        .into_iter()
        .filter(|(_, n)| *n > 0)
        .collect()
    }

    pub(crate) fn log_word(&self) -> String {
        let mut s = format!(
            "ok legacy_lines={} ct_skipped={}",
            self.legacy_lines, self.ct_skipped
        );
        for (k, n) in self.more() {
            s.push_str(&format!(" {k}={n}"));
        }
        s
    }

    fn json(&self) -> serde_json::Value {
        let mut v = serde_json::json!({"done": true, "legacy_lines": self.legacy_lines, "ct_skipped": self.ct_skipped});
        for (k, n) in self.more() {
            v[k] = serde_json::json!(n);
        }
        v
    }
}

/// The lines of `before` that do not hold `base64` as one of their words: what is left of a
/// file once a key is taken out of it (r2 §A: maybe more, never less). A line this tool did
/// not write goes too when it holds the key: a revoked key opens nothing, whoever wrote the
/// line (5b560 12-10, interface r6); other such lines are left and counted.
fn without_key(lines: &[String], base64: &str) -> Vec<String> {
    lines
        .iter()
        .filter(|l| !l.split_whitespace().any(|w| w == base64))
        .cloned()
        .collect()
}

/// The lines that hold the key: what [`without_key`] leaves out.
fn with_key(lines: &[String], base64: &str) -> Vec<String> {
    lines
        .iter()
        .filter(|l| holds_key(l, base64))
        .cloned()
        .collect()
}

fn holds_key(line: &str, base64: &str) -> bool {
    line.split_whitespace().any(|w| w == base64)
}

/// Who a remove is for.
#[derive(Debug, Clone, Copy)]
enum Who<'a> {
    /// `--by`, judged against the roster now.
    By(&'a str),
    /// A remove that was cut off, finished as it was allowed when it began (afb95 L3 on pv21 r2).
    Recorded,
}

/// `site ssh-key remove` (r2 §A, §E, r4 §K; 5b560 12-10 on afb95 M1 of bc543f24ed): the
/// roster writes the key revoked; then, at **every site the key opens**, its lines go from
/// the jump file (from then on it cannot come in) and from the container's file, its sessions
/// are ended, and the hop goes off when no key of that site is left, or when the jump file
/// could not be narrowed (afb95 L1 on bc543f24ed). Never stopped by keys not migrated. A step
/// that cannot be done does not stop the ones after it, nor the other sites (afb95 L1 on
/// 9d522cf7a8); the command then ends stuck (7), never as done.
pub fn remove(
    host: &mut dyn SshHost,
    held: &Held,
    code: &str,
    fp: &str,
    by: &str,
    now: &str,
) -> Result<Removed, CmdBad> {
    let r = remove_steps(host, held, code, fp, Who::By(by), now);
    let result = match &r {
        Ok(d) => d.log_word(),
        Err(e) => e.word(),
    };
    let line = log_line(now, "remove", code, by, fp, "-", &result);
    host.log(&line);
    r
}

/// Notes the first step that failed; the steps after it still run.
pub(crate) fn note(failed: &mut Option<String>, w: &str) {
    failed.get_or_insert_with(|| w.to_owned());
}

fn remove_steps(
    host: &mut dyn SshHost,
    held: &Held,
    code: &str,
    fp: &str,
    who: Who,
    now: &str,
) -> Result<Removed, CmdBad> {
    let site = site_of(host, code)?;
    let roster = roster_of(host, &site.tenant)?;
    let tenant = Some(site.tenant.as_str());
    let new_roster = match who {
        Who::By(by) => aib_cloud::sshkeyplan::plan_remove(&roster, tenant, code, fp, by, now),
        Who::Recorded => aib_cloud::sshkeyplan::plan_finish_remove(&roster, tenant, code, fp, now),
    }
    .map_err(|b| refused(b.as_str()))?;
    let (base64, mut sites) = key_of(&new_roster, fp).ok_or_else(|| refused("fp_unknown"))?;
    // an add of this key put back only in part may have left its line at a site the roster does
    // not name: those sites too, or closing its record would lose that line
    let book = Book::beside(&held.paths().lock);
    let open = book.of_tenant(&site.tenant).unwrap_or_default();
    sites.extend(
        open.iter()
            .flatten()
            .filter(|o| o.fp == fp)
            .flat_map(Open::sites),
    );
    // this site first; then the others the key opens, each once
    sites.retain(|s| s != code);
    sites.sort();
    sites.dedup();
    sites.insert(0, code.to_owned());
    let text = serde_json::to_string_pretty(&new_roster).map_err(|_| refused("roster_unread"))?;
    let codes: Vec<&str> = sites.iter().map(String::as_str).collect();
    let read = aib_cloud::roster::parse(&text, &codes).map_err(|_| refused("roster_unread"))?;
    let mut failed: Option<String> = None;
    let mut done = Removed::default();
    // 0. what is about to change; a record that cannot be written never holds a revoke back, the
    // end is stuck
    let recorded = match who {
        Who::By(by) => {
            let record = Open {
                op: held.op().to_owned(),
                tenant: site.tenant.clone(),
                site: code.to_owned(),
                fp: fp.to_owned(),
                base64: base64.clone(),
                by: by.to_owned(),
                act: Act::Remove(sites.clone()),
            };
            book.put(held, &record).is_ok()
        }
        Who::Recorded => true,
    };
    // 1. the roster: from here on no rewrite brings the key back; when it cannot be written
    // the key's lines still go (taking access away is never held back), and the end is stuck
    if host
        .write_roster(held, &site.tenant, &format!("{text}\n"))
        .is_err()
    {
        note(&mut failed, "roster_write");
    }
    // 2.–5. every site the key opens
    for opened in &sites {
        revoke_at(
            host,
            held,
            &read,
            &site.tenant,
            opened,
            &base64,
            &open,
            now,
            Cutting::Always,
            &mut failed,
            &mut done,
        );
    }
    if !recorded {
        note(&mut failed, "open_record");
    }
    close_records(&book, held, &site.tenant, fp, &mut failed, &mut done);
    match failed {
        None => Ok(done),
        Some(w) => Err(CmdBad::Stuck(w)),
    }
}

/// The key is gone everywhere: every record of it is closed, an add's too (afb95 N1 on r3).
/// Nothing is closed when a step failed.
pub(crate) fn close_records(
    book: &Book,
    held: &Held,
    tenant: &str,
    fp: &str,
    failed: &mut Option<String>,
    done: &mut Removed,
) {
    if failed.is_some() {
        return;
    }
    for o in &book.of_tenant(tenant).unwrap_or_default() {
        match o {
            Ok(o) if o.fp == fp => {
                if book.close(held, tenant, &o.op).is_err() {
                    note(failed, "done_record_kept");
                }
            }
            _ => done.unfinished += 1,
        }
    }
}

/// When [`revoke_at`] ends a site's connections: everybody's there, not only the key's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cutting {
    Always,
    /// Only when a line of the key went just now: a clean-up the timer does again must not cut the
    /// others every minute.
    WhenALineWent,
}

/// One site of a remove: the jump file narrowed, the container's file narrowed, the sessions
/// ended, the hop off when no live key of the site is left or the jump file still holds the
/// key. A site whose record cannot be read, or names another tenant, still has its jump file
/// narrowed; its container and hop are left to a person (stuck). A site removed since
/// ([`SshHost::site_removed`]) has nothing but its jump file (18992 M1 on dc990f13dd: else the
/// remove never ends, and its record stops the tenant's adds for good).
#[allow(clippy::too_many_arguments)]
pub(crate) fn revoke_at(
    host: &mut dyn SshHost,
    held: &Held,
    read: &aib_cloud::roster::Roster,
    tenant: &str,
    code: &str,
    base64: &str,
    open: &Found,
    now: &str,
    cutting: Cutting,
    failed: &mut Option<String>,
    done: &mut Removed,
) {
    // 2. the jump file
    let removed = host.site_removed(code);
    let mut jump_failed = false;
    let mut went = false;
    match host.take_out_jump_key(held, code, base64) {
        Ok(t) if removed && t.lines == 0 => {}
        Ok(t) => {
            went = t.lines > 0;
            done.legacy_lines += t.left.iter().filter(|l| !tool_shaped_jump(l)).count();
        }
        Err(_) => jump_failed = true,
    }
    if jump_failed {
        note(failed, "jump_keys");
    }
    let site = match host.site_ssh(code) {
        Ok(Some(s)) if s.tenant == tenant => s,
        Ok(None) if removed => {
            done.sites_removed += 1;
            return;
        }
        _ => {
            note(failed, "site_record");
            return;
        }
    };
    // 3. the container's file
    match ct_in_turn(host, held, site.vmid, code) {
        Ok(Some(lines)) => {
            let kept = without_key(&lines, base64);
            let here = kept.len() < lines.len();
            went |= here;
            done.legacy_lines += kept
                .iter()
                .filter(|l| !l.is_empty() && !tool_shaped_ct(l))
                .count();
            if (here || cutting == Cutting::Always)
                && host
                    .write_ct_keys(held, site.vmid, code, &text_of(&kept))
                    .is_err()
            {
                note(failed, "ct_keys");
            }
        }
        // a stopped container lets nobody in (the jump file no longer does); said in the
        // result, its file is narrowed by the sweep
        Ok(None) => done.ct_skipped += 1,
        Err(_) => note(failed, "ct_keys"),
    }
    // 4. the sessions
    if (went || cutting == Cutting::Always) && host.disconnect(code, site.vmid).is_err() {
        note(failed, "disconnect_failed");
    }
    // 5. the hop: off when the site has no live key left, or when the jump file may still
    // let the removed key through
    let live = aib_cloud::roster::jump_lines(read, code, &site.ct_addr, now);
    if live
        .as_ref()
        .is_ok_and(|l| !l.is_empty() && l.iter().all(|l| half_added(open, code, l)))
    {
        done.hop_unfinished += 1;
    }
    let none_left = match live {
        Ok(still) => still.is_empty(),
        Err(_) => {
            note(failed, "jump_lines");
            false
        }
    };
    if (none_left || jump_failed) && site.hop_on && host.hop_off(held, code).is_err() {
        note(failed, "hop_failed");
    }
}

/// Whether the key of `line` opens `code` only by an add not finished.
fn half_added(open: &Found, code: &str, line: &str) -> bool {
    open.iter().flatten().any(|o| match &o.act {
        Act::Add(a) => {
            let had = a
                .before
                .as_ref()
                .is_some_and(|b| b.sites.iter().any(|s| s == code));
            o.site == code && !had && holds_key(line, &o.base64)
        }
        Act::Remove(_) => false,
    })
}

/// How the ssh key `fp` stands in a roster's JSON; `None` when it is not there.
fn key_state(roster: &serde_json::Value, fp: &str) -> Option<KeyState> {
    let k = key_json(roster, fp)?;
    let sites = k.get("sites").and_then(serde_json::Value::as_array);
    Some(KeyState {
        expires: k
            .get("expires")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned),
        sites: sites
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
            .map(str::to_owned)
            .collect(),
        revoked: k.get("revoked").is_some_and(|r| !r.is_null()),
    })
}

fn key_json<'r>(roster: &'r serde_json::Value, fp: &str) -> Option<&'r serde_json::Value> {
    roster
        .get("members")?
        .as_array()?
        .iter()
        .filter_map(|m| m.get("keys")?.as_array())
        .flatten()
        .find(|k| k.get("fingerprint").and_then(serde_json::Value::as_str) == Some(fp))
}

/// The ssh key `fp` in a roster's JSON: its base64 word (of `<kind> <base64>`) and the sites
/// it opens.
pub(crate) fn key_of(roster: &serde_json::Value, fp: &str) -> Option<(String, Vec<String>)> {
    let k = key_json(roster, fp)?;
    let base64 = k
        .get("public_key")?
        .as_str()?
        .split_whitespace()
        .nth(1)?
        .to_owned();
    let sites = k
        .get("sites")?
        .as_array()?
        .iter()
        .filter_map(serde_json::Value::as_str)
        .filter(|s| aib_cloud::site::valid_code(s))
        .map(str::to_owned)
        .collect();
    Some((base64, sites))
}

/// Whether `fp` is `SHA256:` and 43 base64 characters, as `ssh-keygen -l` prints it.
fn fp_shaped(fp: &str) -> bool {
    fp.strip_prefix("SHA256:").is_some_and(|b| {
        b.len() == 43
            && b.bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/')
    })
}

/// One `SSH_KEY_LOG` line (r1 §8): `<now> action= site= member= fp= ticket= result=`. A
/// value from the command line is written only when it has its shape, `-` otherwise (afb95
/// L3 on bc543f24ed: a word with a line break would write a line of its own). `now` is the
/// host's clock; `result` is a fixed word, or `ok` and `key=number` / `key=word` pairs.
pub(crate) fn log_line(
    now: &str,
    action: &str,
    code: &str,
    member: &str,
    fp: &str,
    ticket: &str,
    result: &str,
) -> String {
    let code_ok = |w: &str| aib_cloud::site::valid_code(w);
    let shaped = |w: &str, ok: bool| if ok { w.to_owned() } else { "-".to_owned() };
    let plain = |w: &str| !w.is_empty() && w.bytes().all(|c| c.is_ascii_graphic() || c == b' ');
    format!(
        "{} action={action} site={} member={} fp={} ticket={} result={}",
        shaped(now, plain(now) && !now.contains(' ')),
        shaped(code, code_ok(code)),
        shaped(member, code_ok(member)),
        shaped(fp, fp_shaped(fp)),
        shaped(ticket, aib_cloud::sshkeyplan::Ticket::parse(ticket).is_ok()),
        shaped(result, plain(result)),
    )
}

// ------------------------------------------------------------------------ settle

/// What `settle` finds of an add's key at its site.
#[derive(Debug, Clone)]
struct Seen {
    /// The key in the roster now.
    key: Option<KeyState>,
    /// Its lines in the two files now.
    jump: Vec<String>,
    ct: Vec<String>,
    /// The lines the roster gives it, as of the add.
    want_jump: Vec<String>,
    want_ct: Vec<String>,
    /// Whether it is still in time.
    live: bool,
    /// The hop now ([`SshHost::hop_state`]), and whether the site has a live key.
    hop: Option<bool>,
    hop_wanted: bool,
}

/// Whether an add not finished may be closed: nothing of it is there (fewer lines than before is
/// fine, more is not), all of it is there, or the key was revoked since. The other words say what
/// to do first (pv21 §5d; afb95 L1 / L2 on r3):
/// `sweep_first` the roster does not have the key and a file does (until the sweep is a command,
/// the host's root takes the line with that key out of the file by hand); `remove_again` revoked, with a
/// line left; `half_done_remove_key` half of a new key: `remove` it; `half_done_restore` half of a
/// change to a key that was live before: a signed sheet puts it back as the record says.
fn judge_add(a: &AddNote, s: &Seen) -> Result<&'static str, &'static str> {
    let none = s.jump.is_empty() && s.ct.is_empty();
    let within = |have: &[String], had: &[String]| have.iter().all(|l| had.contains(l));
    let whole = if s.live {
        s.jump == s.want_jump && s.ct == s.want_ct
    } else {
        within(&s.jump, &s.want_jump) && within(&s.ct, &s.want_ct)
    };
    let how = match &s.key {
        None if none => "nothing_written",
        None => return Err("sweep_first"),
        Some(k) if k.revoked && none => "revoked",
        Some(k) if k.revoked => return Err("remove_again"),
        Some(k) if *k == a.after && whole => "done",
        Some(k)
            if a.before.as_ref() == Some(k) && within(&s.jump, &a.jump) && within(&s.ct, &a.ct) =>
        {
            "nothing_written"
        }
        Some(_) if a.before.is_none() => return Err("half_done_remove_key"),
        Some(_) => return Err("half_done_restore"),
    };
    // the hop is the whole site's: judged by the roster as it is, not by how it was (afb95 L1);
    // as it was is fine too, but for an add that must have turned it on
    let hop = s.hop.ok_or("hop_between")?;
    if hop == s.hop_wanted || (hop == a.hop && !(how == "done" && s.hop_wanted)) {
        Ok(how)
    } else {
        Err("hop_differs")
    }
}

/// `site ssh-key settle <site> <operation>`: closes the record of an operation not finished, when
/// the host shows there is nothing left to do. It changes no key, no roster and no hop. At each
/// site it first takes a new turn in the container, so nothing of that operation can land after
/// the look, and clears that operation's temporary files. A site removed since has only its jump
/// file to look at (`site_removed`; `removed_site_line_left` when the key is still in it: the host's
/// root empties that file by hand). `site_removed` does not say the key is revoked: of a remove cut
/// before it wrote the roster, all its sites removed since, the roster may still have the key as
/// live, though it opens no site (18992 N2 on dc54fb3c8b). `took` is the operation whose lock this
/// run took over, and whether it was a remove now finished ([`finish_old`]).
pub fn settle(
    host: &mut dyn SshHost,
    held: &Held,
    code: &str,
    op: &str,
    now: &str,
    took: Option<(&str, bool)>,
) -> Result<&'static str, CmdBad> {
    let mut fp = "-".to_owned();
    let r = settle_steps(host, held, code, op, now, took, &mut fp);
    let result = match &r {
        Ok(how) => format!("ok how={how} op={op}"),
        Err(e) => format!("{} op={op}", e.word()),
    };
    let line = log_line(now, "settle", code, "-", &fp, "-", &result);
    host.log(&line);
    r
}

fn settle_steps(
    host: &mut dyn SshHost,
    held: &Held,
    code: &str,
    op: &str,
    now: &str,
    took: Option<(&str, bool)>,
    fp: &mut String,
) -> Result<&'static str, CmdBad> {
    let unread = |w: &str| CmdBad::Unread(w.to_owned());
    let book = Book::beside(&held.paths().lock);
    let Some(open) = book.find(op).map_err(|()| unread("open_record"))? else {
        // its lock was all it left: cut before its first change, or finished just now
        return match took {
            Some((o, true)) if o == op => Ok("revoked"),
            Some((o, false)) if o == op => Ok("lock_only"),
            _ => Err(refused("no_record")),
        };
    };
    let site = if host.site_removed(code) {
        None
    } else {
        Some(site_of(host, code)?)
    };
    if open.site != code || site.as_ref().is_some_and(|s| s.tenant != open.tenant) {
        return Err(refused("other_site"));
    }
    let tenant = open.tenant.as_str();
    fp.clone_from(&open.fp);
    let how = match (&open.act, &site) {
        (Act::Add(_), None) => {
            if left_at_removed(host, held, &open, code)? {
                return Err(refused("removed_site_line_left"));
            }
            "site_removed"
        }
        (Act::Add(a), Some(site)) => {
            let (jump, ct) = look(host, held, site, &open, code)?;
            let roster = roster_of(host, tenant)?;
            let seen = seen_of(host, &roster, site, &open, code, now, jump, ct)?;
            judge_add(a, &seen).map_err(refused)?
        }
        (Act::Remove(sites), _) => {
            let roster = roster_of(host, tenant)?;
            let mut sites = sites.clone();
            sites.extend(key_of(&roster, &open.fp).into_iter().flat_map(|(_, s)| s));
            sites.sort();
            sites.dedup();
            // with no site left there is nowhere to ask for the remove again
            let none_left = sites.iter().all(|s| host.site_removed(s));
            if !none_left && !key_state(&roster, &open.fp).is_some_and(|k| k.revoked) {
                return Err(refused("remove_again"));
            }
            let text = roster.to_string();
            let codes: Vec<&str> = sites.iter().map(String::as_str).collect();
            let read =
                aib_cloud::roster::parse(&text, &codes).map_err(|_| unread("roster_unread"))?;
            for s in &sites {
                if host.site_removed(s) {
                    if left_at_removed(host, held, &open, s)? {
                        return Err(refused(if none_left {
                            "removed_site_line_left"
                        } else {
                            "remove_again"
                        }));
                    }
                    continue;
                }
                let at = match host.site_ssh(s) {
                    Ok(Some(at)) if at.tenant == tenant => at,
                    _ => return Err(unread("site_record")),
                };
                let (jump, ct) = look(host, held, &at, &open, s)?;
                if !jump.is_empty() || !ct.is_empty() {
                    return Err(refused("remove_again"));
                }
                let live = aib_cloud::roster::jump_lines(&read, s, &at.ct_addr, now)
                    .map_err(|b| refused(b.as_str()))?;
                match host.hop_state(s) {
                    Ok(Some(on)) if !on || !live.is_empty() => {}
                    Ok(_) => return Err(refused("remove_again")),
                    Err(_) => return Err(unread("hop")),
                }
            }
            // a remove owes one thing no file shows: the sessions the key had open
            for s in &sites {
                if let Ok(Some(at)) = host.site_ssh(s) {
                    if host.disconnect(s, at.vmid).is_err() {
                        return Err(CmdBad::Stuck("disconnect_failed".to_owned()));
                    }
                }
            }
            if none_left {
                "site_removed"
            } else {
                "revoked"
            }
        }
    };
    book.close(held, tenant, op)
        .map_err(|_| CmdBad::Stuck("record_kept".to_owned()))?;
    Ok(how)
}

/// Whether a removed site's jump file still holds the key; the operation's temporary files go.
fn left_at_removed(
    host: &mut dyn SshHost,
    held: &Held,
    open: &Open,
    code: &str,
) -> Result<bool, CmdBad> {
    host.clear_temps(held, &open.tenant, code, &open.op)
        .map_err(|_| CmdBad::Unread("temp_files".to_owned()))?;
    let jump = host
        .read_jump_keys(code)
        .map_err(|w| CmdBad::Unread(w.to_owned()))?;
    Ok(!with_key(&lines_of(&jump), &open.base64).is_empty())
}

/// The key's lines in the site's two files, read once no write of the operation can land any more
/// and its temporary files are gone.
fn look(
    host: &mut dyn SshHost,
    held: &Held,
    site: &SiteSsh,
    open: &Open,
    code: &str,
) -> Result<(Vec<String>, Vec<String>), CmdBad> {
    let ct = ct_in_turn(host, held, site.vmid, code)
        .map_err(|_| CmdBad::Unread("ct_keys".to_owned()))?
        .ok_or_else(|| refused("settle_ct_not_running"))?;
    host.clear_temps(held, &site.tenant, code, &open.op)
        .map_err(|_| CmdBad::Unread("temp_files".to_owned()))?;
    let jump = host
        .read_jump_keys(code)
        .map_err(|w| CmdBad::Unread(w.to_owned()))?;
    Ok((
        with_key(&lines_of(&jump), &open.base64),
        with_key(&ct, &open.base64),
    ))
}

#[allow(clippy::too_many_arguments)]
fn seen_of(
    host: &dyn SshHost,
    roster: &serde_json::Value,
    site: &SiteSsh,
    open: &Open,
    code: &str,
    now: &str,
    jump: Vec<String>,
    ct: Vec<String>,
) -> Result<Seen, CmdBad> {
    let read = aib_cloud::roster::parse(&roster.to_string(), &[code])
        .map_err(|_| CmdBad::Unread("roster_unread".to_owned()))?;
    let then = time_of_op(&open.op).ok_or_else(|| CmdBad::Unread("open_record".to_owned()))?;
    let bad = |b: aib_cloud::roster::LinesBad| refused(b.as_str());
    let at_now = aib_cloud::roster::jump_lines(&read, code, &site.ct_addr, now).map_err(bad)?;
    let at_then = aib_cloud::roster::jump_lines(&read, code, &site.ct_addr, &then).map_err(bad)?;
    let ct_then = aib_cloud::roster::ct_lines(&read, code, &then).map_err(bad)?;
    Ok(Seen {
        key: key_state(roster, &open.fp),
        jump,
        ct,
        want_jump: with_key(&at_then, &open.base64),
        want_ct: with_key(&ct_then, &open.base64),
        live: at_now.iter().any(|l| holds_key(l, &open.base64)),
        hop: host
            .hop_state(code)
            .map_err(|_| CmdBad::Unread("hop".to_owned()))?,
        hop_wanted: !at_now.is_empty(),
    })
}

/// After a lock taken over: the remove that was cut off holding it is finished as it was allowed
/// then, and its record closed. An add is left to a person ([`settle`]). How it goes is only in
/// the host's log: it may be another tenant's, and does not change how this command ends. Gives
/// whether a remove was finished.
pub(crate) fn finish_old(host: &mut dyn SshHost, held: &Held, op: &str, now: &str) -> bool {
    let mut finished = false;
    let book = Book::beside(&held.paths().lock);
    let (code, fp, result) = match book.find(op) {
        Ok(None) => return false,
        Err(()) => (
            "-".to_owned(),
            "-".to_owned(),
            "unread:open_record".to_owned(),
        ),
        Ok(Some(o)) => {
            let result = match o.act {
                Act::Add(_) => "left:add_needs_settle".to_owned(),
                Act::Remove(_) => {
                    match remove_steps(host, held, &o.site, &o.fp, Who::Recorded, now) {
                        Ok(d) => {
                            finished = true;
                            d.log_word()
                        }
                        Err(e) => e.word(),
                    }
                }
            };
            (o.site, o.fp, result)
        }
    };
    let result = format!("{result} op={op}");
    host.log(&log_line(now, "finish", &code, "-", &fp, "-", &result));
    finished
}

// --------------------------------------------------------------- the command line

/// The longest key file `--key-file` reads: a `.pub` file is one line.
pub const KEY_FILE_READ_MAX: usize = 8 * 1024;

/// What `site ssh-key add | remove` was asked (P2a-0 r1 §4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    /// `add <code> --member <id> --key-file <path|-> (--days <n> | --until <YYYYMMDDhhmmZ>)
    /// --ticket <R-…|sheet> --expect-fp <SHA256:…>`
    Add {
        code: String,
        member: String,
        key_file: String,
        days: Option<u16>,
        until: Option<String>,
        ticket: String,
        expect_fp: String,
    },
    /// `remove <code> <SHA256:…> --by <id>`
    Remove {
        code: String,
        fp: String,
        by: String,
    },
    /// `settle <code> <operation>`
    Settle { code: String, op: String },
}

/// Reads the words after `site ssh-key`. A word the command does not take, a flag given
/// twice or without its value, is refused `bad_args`; a missing `--ticket` / `--expect-fp`
/// is `ticket_missing` / `expect_fp_missing` (r1 §4: neither has a default).
pub fn parse_args(args: &[String]) -> Result<Asked, &'static str> {
    let (verb, rest) = args.split_first().ok_or("bad_args")?;
    let (code, rest) = rest.split_first().ok_or("bad_args")?;
    if !aib_cloud::site::valid_code(code) {
        return Err("bad_site");
    }
    let mut flags: Vec<(&str, &str)> = Vec::new();
    let mut words: Vec<&str> = Vec::new();
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        if let Some(name) = a.strip_prefix("--") {
            let v = it.next().ok_or("bad_args")?;
            if flags.iter().any(|(n, _)| *n == name) {
                return Err("bad_args");
            }
            flags.push((name, v.as_str()));
        } else {
            words.push(a.as_str());
        }
    }
    let take = |name: &str| flags.iter().find(|(n, _)| *n == name).map(|(_, v)| *v);
    let only = |names: &[&str]| flags.iter().all(|(n, _)| names.contains(n));
    match verb.as_str() {
        "add" => {
            if !words.is_empty() {
                return Err("bad_args");
            }
            let all = ["member", "key-file", "days", "until", "ticket", "expect-fp"];
            if !only(&all) {
                return Err("bad_args");
            }
            let days = match take("days") {
                None => None,
                Some(d) => Some(d.parse::<u16>().map_err(|_| "days_range")?),
            };
            Ok(Asked::Add {
                code: code.clone(),
                member: take("member").ok_or("bad_args")?.to_owned(),
                key_file: take("key-file").ok_or("bad_args")?.to_owned(),
                days,
                until: take("until").map(str::to_owned),
                ticket: take("ticket").ok_or("ticket_missing")?.to_owned(),
                expect_fp: take("expect-fp").ok_or("expect_fp_missing")?.to_owned(),
            })
        }
        "remove" => {
            let [fp] = words.as_slice() else {
                return Err("bad_args");
            };
            if !only(&["by"]) {
                return Err("bad_args");
            }
            Ok(Asked::Remove {
                code: code.clone(),
                fp: (*fp).to_owned(),
                by: take("by").ok_or("bad_args")?.to_owned(),
            })
        }
        "settle" => match words.as_slice() {
            [op] if flags.is_empty() && aib_cloud::op::valid_op_id(op) => Ok(Asked::Settle {
                code: code.clone(),
                op: (*op).to_owned(),
            }),
            _ => Err("bad_args"),
        },
        _ => Err("bad_args"),
    }
}

/// The key in a `.pub` file's text: one line, `<kind> <base64>` and an optional comment,
/// encoded again by [`aib_cloud::sshkey::valid_ssh_key`]. A private key is refused without
/// a word of it shown (`private_key_refused`).
pub fn key_of_file(text: &str) -> Result<aib_cloud::sshkey::SshKey, &'static str> {
    let private = ["PRIVATE KEY", "PuTTY-User-Key-File", "b3BlbnNzaC1rZXktdjE"];
    if private.iter().any(|p| text.contains(p)) {
        return Err("private_key_refused");
    }
    let body = text.strip_suffix('\n').unwrap_or(text);
    let body = body.strip_suffix('\r').unwrap_or(body);
    if body.contains(['\n', '\r']) {
        return Err(aib_cloud::sshkey::KeyBad::TooLong.as_str());
    }
    let mut w = body.split(' ');
    let line = match (w.next(), w.next()) {
        (Some(kind), Some(b64)) => format!("{kind} {b64}"),
        _ => body.to_owned(),
    };
    aib_cloud::sshkey::valid_ssh_key(&line).map_err(|b| b.as_str())
}

/// What the command reads besides the host: the clock, our own tenants, the key file and a
/// request file. The real ones read the host's files; tests give their own.
pub struct Env<'a> {
    /// Now, `YYYY-MM-DDThh:mm:ssZ`.
    pub now: &'a str,
    /// `INTERNAL_TENANTS`; `None` when that file cannot be read (a signed sheet's ticket is
    /// then `unread:internal_tenants`).
    pub internal: Option<&'a [&'a str]>,
    /// `--key-file`'s text (`-` = stdin), at most [`KEY_FILE_READ_MAX`].
    pub read_key: &'a dyn Fn(&str) -> Result<String, &'static str>,
    /// The request `R-…` of a tenant, as JSON; `None` when there is none.
    pub request: &'a dyn Fn(&str, &str) -> Option<serde_json::Value>,
    /// The operation that was cut off holding the host lock, when this run took it over.
    pub took: Option<&'a str>,
}

/// Runs what was asked; the exit code and what goes out: stdout's JSON when it is done,
/// stderr's word otherwise (r1 §5, r5b).
pub fn run(host: &mut dyn SshHost, held: &Held, asked: &Asked, env: &Env) -> (u8, String) {
    let out = match asked {
        Asked::Add {
            code,
            member,
            key_file,
            days,
            until,
            ticket,
            expect_fp,
        } => run_add(
            host, held, env, code, member, key_file, *days, until, ticket, expect_fp,
        ),
        Asked::Remove { code, fp, by } => {
            let r = remove(host, held, code, fp, by, env.now).map(|d| d.json());
            // this revoke first, then the one that was cut off (afb95 L3 on pv21 r2)
            if let Some(op) = env.took {
                finish_old(host, held, op, env.now);
            }
            r
        }
        Asked::Settle { code, op } => {
            let took = env
                .took
                .map(|old| (old, finish_old(host, held, old, env.now)));
            settle(host, held, code, op, env.now, took)
                .map(|how| serde_json::json!({"settled": true, "how": how}))
        }
    };
    match out {
        Ok(v) => (0, v.to_string()),
        Err(e) => (u8::try_from(e.exit_code()).unwrap_or(7), e.word()),
    }
}

#[allow(clippy::too_many_arguments)]
fn run_add(
    host: &mut dyn SshHost,
    held: &Held,
    env: &Env,
    code: &str,
    member: &str,
    key_file: &str,
    days: Option<u16>,
    until: &Option<String>,
    ticket: &str,
    expect_fp: &str,
) -> Result<serde_json::Value, CmdBad> {
    let ticket = aib_cloud::sshkeyplan::Ticket::parse(ticket).map_err(|b| refused(b.as_str()))?;
    let internal = match (ticket, env.internal) {
        (aib_cloud::sshkeyplan::Ticket::Sign(_), None) => {
            return Err(CmdBad::Unread("internal_tenants".to_owned()))
        }
        (_, i) => i.unwrap_or(&[]),
    };
    let text = (env.read_key)(key_file).map_err(|w| CmdBad::Unread(w.to_owned()))?;
    let key = key_of_file(&text).map_err(refused)?;
    let fingerprint = crate::gate::fingerprint(&key.blob);
    let request = match ticket {
        aib_cloud::sshkeyplan::Ticket::Request(id) => {
            let site = site_of(host, code)?;
            (env.request)(&site.tenant, id)
        }
        aib_cloud::sshkeyplan::Ticket::Sign(_) => None,
    };
    let args = AddArgs {
        ask: aib_cloud::sshkeyplan::AddAsk {
            code,
            member,
            key: &key,
            fingerprint: &fingerprint,
            days,
            until: until.as_deref(),
            ticket,
            expect_fp: Some(expect_fp),
            now: env.now,
            request: request.as_ref(),
        },
        internal,
    };
    let done = add(host, held, &args)?;
    Ok(serde_json::json!({
        "done": true,
        "kind": kind_word(done.kind),
        "until": done.end,
        "fingerprint": fingerprint,
    }))
}

/// Our own tenants: a signed sheet's ticket is only for them (r1 §1).
pub const INTERNAL_TENANTS: &str = "/etc/ez2-cloud/ssh-key-internal-tenants";
/// The requests P4-a writes: `<dir>/<tenant>/R-<id>.json` (r1 §1).
pub const REQUESTS_DIR: &str = "/var/lib/ez2-cloud/ssh-key-requests";
/// The largest request file read.
const REQUEST_READ_MAX: u64 = 64 * 1024;

/// `2026-12-10T08:30:15Z` out of an operation id (`20261210T083015Z-…`): the command's one
/// clock, the same instant its journal names.
pub fn time_of_op(op: &str) -> Option<String> {
    let b = op.as_bytes();
    let digits =
        |r: std::ops::Range<usize>| b.get(r).is_some_and(|d| d.iter().all(u8::is_ascii_digit));
    let shaped =
        digits(0..8) && b.get(8) == Some(&b'T') && digits(9..15) && b.get(15) == Some(&b'Z');
    shaped.then(|| {
        format!(
            "{}-{}-{}T{}:{}:{}Z",
            &op[0..4],
            &op[4..6],
            &op[6..8],
            &op[9..11],
            &op[11..13],
            &op[13..15]
        )
    })
}

/// The tenant codes of [`INTERNAL_TENANTS`]' text, one a line; anything else is not one.
pub fn internal_of(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| aib_cloud::site::valid_code(l))
        .map(str::to_owned)
        .collect()
}

/// How long `--key-file -` may take to come whole.
pub const KEY_STDIN_SECS: u64 = 10;

/// `--key-file`'s text: `-` is stdin, given at most [`KEY_STDIN_SECS`]; anything else must be
/// a regular file (a FIFO, a device or a folder is `key_file_not_regular`, opened without
/// waiting for a writer). Read before the host lock is taken.
fn read_key_file(p: &str) -> Result<String, &'static str> {
    if p == "-" {
        return read_within(std::io::stdin(), KEY_FILE_READ_MAX as u64, KEY_STDIN_SECS);
    }
    use std::os::unix::fs::OpenOptionsExt as _;
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(nix::libc::O_NONBLOCK)
        .open(p)
        .map_err(|_| "key_file_unread")?;
    if !f.metadata().is_ok_and(|m| m.is_file()) {
        return Err("key_file_not_regular");
    }
    read_capped(f, KEY_FILE_READ_MAX as u64)
}

/// [`read_capped`] on its own thread, given at most `secs`: a reader that does not end in
/// time is `key_file_slow` (the thread is left to the process's end).
// a named exception to ADR 0005 (recv_timeout): one bounded read of stdin before the host lock,
// in a one-shot command with no timer loop of its own (afb95 #1012 L1)
#[allow(clippy::disallowed_methods)]
fn read_within(
    r: impl std::io::Read + Send + 'static,
    max: u64,
    secs: u64,
) -> Result<String, &'static str> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("ssh-key-stdin".to_owned())
        .spawn(move || {
            let _ = tx.send(read_capped(r, max));
        })
        .map_err(|_| "key_file_unread")?;
    rx.recv_timeout(std::time::Duration::from_secs(secs))
        .unwrap_or(Err("key_file_slow"))
}

/// At most `max` bytes of `r`; more is `too_big`.
fn read_capped(r: impl std::io::Read, max: u64) -> Result<String, &'static str> {
    use std::io::Read as _;
    let mut s = String::new();
    r.take(max + 1)
        .read_to_string(&mut s)
        .map_err(|_| "key_file_unread")?;
    if s.len() as u64 > max {
        return Err("key_file_too_big");
    }
    Ok(s)
}

/// TERM, HUP and INT wait from here on, for this program and the programs it starts: a write cut
/// half way leaves the host lock, half a change and perhaps a write still running in a container
/// (afb95 on sheet 2b r9). The work done under the lock is bounded in time; the signal is not
/// taken again before the program ends, so its exit code is still the command's own. KILL and a
/// power cut are not covered by this.
pub(crate) fn hold_signals() -> bool {
    held_signals().thread_block().is_ok()
}

/// Takes them again (no lock is held): one that came meanwhile ends the program here.
pub(crate) fn let_signals() {
    let _ = held_signals().thread_unblock();
}

fn held_signals() -> nix::sys::signal::SigSet {
    use nix::sys::signal::{SigSet, Signal};
    let mut s = SigSet::empty();
    for x in [Signal::SIGTERM, Signal::SIGHUP, Signal::SIGINT] {
        s.add(x);
    }
    s
}

/// `site ssh-key add | remove …` on the host, with `host` the real one (the caller hands in
/// `RealHost::host()`; P2b-2): the words read, then under the host lock (taken at once; held
/// by another operation ⇒ `refused:busy`) the command run with this host's clock, our own
/// tenants, the key file (`-` = stdin) and the request files. Prints stdout's JSON or
/// stderr's word; gives the exit code.
pub fn cmd_with(args: &[String], host: &mut dyn SshHost) -> u8 {
    let asked = match parse_args(args) {
        Ok(a) => a,
        Err(w) => {
            eprintln!("refused:{w}");
            return 2;
        }
    };
    let paths = match crate::opstore::LockPaths::host() {
        Ok(p) => p,
        Err(_) => {
            eprintln!("unread:host_lock");
            return 3;
        }
    };
    let op = match crate::opstore::random4() {
        Ok(r) => crate::opstore::op_id(crate::probe::unix_now(), r),
        Err(_) => {
            eprintln!("unread:random");
            return 3;
        }
    };
    let internal = std::fs::read_to_string(INTERNAL_TENANTS)
        .ok()
        .map(|t| internal_of(&t));
    // ADR 0005: no sleep in this command; a child `sleep 1` is the one wait
    let wait = || {
        let _ = std::process::Command::new("/bin/sleep")
            .arg("1")
            .env_clear()
            .status();
    };
    let at = Place {
        lock: &paths,
        op: &op,
        pid: std::process::id(),
        internal,
        requests: std::path::Path::new(REQUESTS_DIR),
        read_key: &read_key_file,
        wait: &wait,
    };
    let out = cmd_in(&asked, host, &at);
    // whoever asked may be gone (HUP): the exit code still says how it ended
    use std::io::Write as _;
    if !out.out.is_empty() {
        let _ = writeln!(std::io::stdout(), "{}", out.out);
    }
    if !out.err.is_empty() {
        let _ = writeln!(std::io::stderr(), "{}", out.err);
    }
    out.rc
}

/// How many one-second waits a remove gives a host lock another live operation holds before it
/// is `refused:busy` (aeb5c #1012 N1: a revoke must not lose to another tenant's add). An add
/// does not wait.
pub const REMOVE_LOCK_TRIES: u32 = 60;

/// Where the command reads and waits: the host's files in [`cmd_with`], a scratch folder in
/// tests.
pub struct Place<'a> {
    pub lock: &'a crate::opstore::LockPaths,
    /// This run's operation id; its clock ([`time_of_op`]).
    pub op: &'a str,
    pub pid: u32,
    /// [`INTERNAL_TENANTS`] read; `None` when it could not be.
    pub internal: Option<Vec<String>>,
    /// [`REQUESTS_DIR`].
    pub requests: &'a std::path::Path,
    /// `--key-file`'s text ([`read_key_file`]).
    pub read_key: &'a dyn Fn(&str) -> Result<String, &'static str>,
    /// One wait between two tries for the host lock.
    pub wait: &'a dyn Fn(),
}

/// What the command prints: stdout's JSON (when done), stderr's word, and the exit code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub rc: u8,
    pub out: String,
    pub err: String,
}

impl Said {
    fn of(rc: u8, text: String) -> Said {
        if rc == 0 {
            Said {
                rc,
                out: text,
                err: String::new(),
            }
        } else {
            Said {
                rc,
                out: String::new(),
                err: text,
            }
        }
    }
}

/// The command once its words are read: the key file first (never under the host lock, afb95
/// #1012 L1), then the host lock (a remove waits for a live holder, [`REMOVE_LOCK_TRIES`]; a
/// remove and a settle take over the lock of a `site ssh-key` that was cut off, every other holder
/// cut off is `unread:lock_cut_off`, a lock file that cannot be read `unread:host_lock`), then
/// [`run`]. A
/// lock not given back after the run is `stuck:host_lock_kept` (7), the run's JSON still said.
pub fn cmd_in(asked: &Asked, host: &mut dyn SshHost, at: &Place) -> Said {
    let Some(now) = time_of_op(at.op) else {
        return Said::of(3, "unread:clock".to_owned());
    };
    let internal: Option<Vec<&str>> = at
        .internal
        .as_ref()
        .map(|i| i.iter().map(String::as_str).collect());
    let key_read = match asked {
        Asked::Add { key_file, .. } => Some((at.read_key)(key_file)),
        Asked::Remove { .. } | Asked::Settle { .. } => None,
    };
    // before the lock: the thread of a stdin that is still open takes a TERM or a HUP the others
    // hold, and the program would end with the lock held (18992 N1)
    if let Some(Err(w)) = &key_read {
        return Said::of(3, format!("unread:{w}"));
    }
    // only what was read above: nothing is read once the lock is held (afb95 #1016 N1)
    let read_key = |_: &str| -> Result<String, &'static str> {
        key_read.clone().unwrap_or(Err("key_file_unread"))
    };
    let request = |tenant: &str, id: &str| -> Option<serde_json::Value> {
        if !aib_cloud::site::valid_code(tenant) || aib_cloud::sshkeyplan::Ticket::parse(id).is_err()
        {
            return None;
        }
        let path = at.requests.join(tenant).join(format!("{id}.json"));
        let f = std::fs::File::open(path).ok()?;
        let text = read_capped(f, REQUEST_READ_MAX).ok()?;
        serde_json::from_str(&text).ok()
    };
    let tries = match asked {
        Asked::Remove { .. } => REMOVE_LOCK_TRIES,
        Asked::Add { .. } | Asked::Settle { .. } => 0,
    };
    // an add never takes over: whoever was cut off may have left half a change
    let take_over = !matches!(asked, Asked::Add { .. });
    let mut waited = 0;
    loop {
        // TERM, HUP and INT wait while the lock is held, not while it is waited for
        if !hold_signals() {
            return Said::of(3, "unread:signals".to_owned());
        }
        let mut done = None;
        let held =
            crate::opstore::with_held_ssh_key(at.lock, at.op, at.pid, take_over, |h, took| {
                let env = Env {
                    now: &now,
                    internal: internal.as_deref(),
                    read_key: &read_key,
                    request: &request,
                    took,
                };
                done = Some(run(host, h, asked, &env));
                Ok(())
            });
        match (held, done) {
            (Ok(()), Some((rc, text))) => return Said::of(rc, text),
            (Err(_), Some((rc, text))) => {
                let (out, err) = if rc == 0 {
                    (text, "stuck:host_lock_kept".to_owned())
                } else {
                    (String::new(), format!("{text}\nstuck:host_lock_kept"))
                };
                return Said { rc: 7, out, err };
            }
            (Err(e), None) if crate::opstore::busy(&e) && waited < tries => {
                waited += 1;
                let_signals();
                (at.wait)();
            }
            (Err(e), None) if crate::opstore::busy(&e) => {
                return Said::of(2, "refused:busy".to_owned())
            }
            (Err(e), None) if e.contains(crate::opstore::CUT_OFF) => {
                return Said::of(3, "unread:lock_cut_off".to_owned())
            }
            (Err(_), None) => return Said::of(3, "unread:host_lock".to_owned()),
            (Ok(()), None) => return Said::of(7, "stuck:not_run".to_owned()),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn term_hup_and_int_wait_once_the_command_holds_the_lock() {
        use nix::sys::signal::{SigSet, Signal};
        // a thread of its own: the mask is the thread's
        std::thread::spawn(|| {
            assert!(hold_signals());
            let m = SigSet::thread_get_mask().unwrap();
            for s in [Signal::SIGTERM, Signal::SIGHUP, Signal::SIGINT] {
                assert!(m.contains(s), "{s}");
            }
            assert!(!m.contains(Signal::SIGALRM));
            let_signals();
            assert!(!SigSet::thread_get_mask().unwrap().contains(Signal::SIGHUP));
        })
        .join()
        .unwrap();
    }

    #[test]
    fn a_drop_that_stops_names_its_exit_code() {
        assert_eq!(DropBad::RolledBack("hop_failed").exit_code(), 4);
        assert_eq!(DropBad::Stuck("disconnect_failed").exit_code(), 7);
        assert_eq!(DropBad::Stuck("x").word(), "stuck:x");
        assert_eq!(DropBad::RolledBack("x").word(), "rolledback:x");
    }

    // ------------------------------------------------------------- the fake host

    use crate::opstore::{with_held, LockPaths};
    use aib_cloud::sshkeyplan::{AddAsk, AddKind, Ticket};
    use serde_json::{json, Value};
    use std::fs;
    use std::path::{Path, PathBuf};

    const BOOT: &str = "0b0b0b0b-0000-4000-8000-000000000001";
    const NOW: &str = "2026-12-10T08:30:15Z";
    pub(crate) const KEY_A: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
    pub(crate) const KEY_B: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEB";
    pub(crate) const KEY_D: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMD";
    const FP_A: &str = "SHA256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const FP_B: &str = "SHA256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const FP_D: &str = "SHA256:ddddddddddddddddddddddddddddddddddddddddddd";
    const SHEET: &str = "SIGN-devsite-2b";
    const CT: &str = "10.77.0.12";

    pub(crate) fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "aib-sshkeycmd-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("proc")).unwrap();
        d
    }

    /// The host lock under `d`, held by this process, with the fake `/proc` it needs.
    fn locked<T>(d: &Path, f: impl FnOnce(&Held) -> T) -> T {
        let p = LockPaths {
            lock: d.join("host.lock"),
            proc_root: d.join("proc"),
            boot_id: d.join("boot_id"),
        };
        fs::write(&p.boot_id, format!("{BOOT}\n")).unwrap();
        let pid = 4321;
        let pd = p.proc_root.join(pid.to_string());
        fs::create_dir_all(&pd).unwrap();
        let mut stat = format!("{pid} (aib-cloud-host) S");
        for _ in 0..18 {
            stat.push_str(" 0");
        }
        stat.push_str(" 77 0 0\n");
        fs::write(pd.join("stat"), stat).unwrap();
        let mut out = None;
        with_held(&p, "20261210T000000Z-5a5b5c5d", pid, |h| {
            out = Some(f(h));
            Ok(())
        })
        .unwrap();
        out.unwrap()
    }

    fn ssh(key: &str, fp: &str, sites: &[&str]) -> Value {
        json!({"public_key": key, "use": "ssh", "fingerprint": fp, "added": "2026-12-01T00:00:00Z",
               "expires": "2027-01-01T00:00:00Z", "sites": sites, "revoked": null})
    }

    /// Owner o1 with key A at site1; admin a1 (site1) with key B at site1 when `two`.
    pub(crate) fn roster(two: bool) -> Value {
        let b: Vec<Value> = if two {
            vec![ssh(KEY_B, FP_B, &["site1"])]
        } else {
            Vec::new()
        };
        json!({"tenant_id": "t1", "members": [
            {"identity_id": "o1", "roles": ["owner"], "scope": "tenant", "keys": [ssh(KEY_A, FP_A, &["site1"])]},
            {"identity_id": "a1", "roles": ["admin"], "scope": ["site1"], "keys": b}
        ]})
    }

    pub(crate) fn jump_line(key: &str) -> String {
        format!("restrict,port-forwarding,permitopen=\"{CT}:22\",expiry-time=\"202701010000Z\",command=\"/usr/sbin/nologin\" {key}")
    }

    pub(crate) fn ct_line(key: &str) -> String {
        format!("from=\"10.77.0.1\",restrict,pty,expiry-time=\"202701010000Z\" {key}")
    }

    /// `sshd -T` as an account with the jump block in force prints it.
    fn jump_t() -> String {
        aib_cloud::sshkey::jump_sshd_expect()
            .iter()
            .map(|(k, v)| format!("{k} {v}\n"))
            .collect()
    }

    /// A host that does what it is told, records every call, and fails the steps named in
    /// `fail` (`write_jump` = temp file already there, `put_back_roster`, `hop_on`, …).
    pub(crate) struct Fake {
        site: Option<SiteSsh>,
        pub(crate) roster: String,
        pub(crate) jump: Before,
        pub(crate) ct: Option<Vec<String>>,
        accounts: Vec<String>,
        dropin: Option<String>,
        v_host: String,
        v_ct: String,
        global_t: String,
        other_t: String,
        pub(crate) hop: bool,
        /// What [`SshHost::site_login`] answers.
        pub(crate) login: Result<(), LoginBad>,
        pub(crate) fail: Vec<&'static str>,
        pub(crate) calls: Vec<String>,
        pub(crate) logs: Vec<String>,
        /// Sites other than site1, for a key that opens more than one.
        others: std::collections::BTreeMap<String, Other>,
        /// The sites whose container write has its turn.
        turns: std::collections::BTreeSet<String>,
        /// Changes made while the tenant had no record of an operation not finished.
        pub(crate) unrecorded: Vec<String>,
        /// The call at which the process is killed, before it does anything; with `!` at the
        /// end, once it is done.
        pub(crate) cut: Option<&'static str>,
        /// The temporary files cleared, `<site> <operation>`.
        cleared: Vec<String>,
        /// The sites removed: no live record, their jump files still there.
        removed: Vec<&'static str>,
        /// Changes made while TERM, HUP or INT could still end the program.
        pub(crate) unheld: Vec<String>,
        /// The stopped list's lines; `None`: it cannot be read.
        pub(crate) stopped: Option<String>,
        /// Where a stop writes what is owed, made when it is asked for.
        owed: std::cell::OnceCell<crate::stoplist::tests::Scratch>,
        stages: std::collections::BTreeSet<String>,
        /// Whose each computer is; nobody's name: its file does not read.
        pub(crate) computers: std::collections::BTreeMap<String, String>,
        /// The entry's key file: tenant, member, key of each line.
        pub(crate) entry_file: Vec<(String, String, String)>,
        /// How often the jump account's connections were cut without the host lock.
        pub(crate) jump_cuts: usize,
        /// The roster another operation has written by the second cut.
        roster_next: Option<String>,
        /// Seconds on the clock since the moment of the operations.
        pub(crate) later: u64,
    }

    /// How many of TERM, HUP and INT this thread holds back.
    fn signals_held() -> usize {
        use nix::sys::signal::{SigSet, Signal};
        let m = SigSet::thread_get_mask().unwrap();
        [Signal::SIGTERM, Signal::SIGHUP, Signal::SIGINT]
            .into_iter()
            .filter(|s| m.contains(*s))
            .count()
    }

    /// The process ends here: nothing after it runs, the host lock and the record stay.
    fn killed() -> ! {
        std::panic::resume_unwind(Box::new("cut"))
    }

    /// Another site of the same host: its record, files and hop.
    struct Other {
        site: SiteSsh,
        jump: Before,
        ct: Option<Vec<String>>,
        hop: bool,
    }

    impl Fake {
        pub(crate) fn new(r: &Value, jump: &[String], ct: &[String], hop: bool) -> Fake {
            Fake {
                site: Some(SiteSsh {
                    tenant: "t1".into(),
                    vmid: 112,
                    ct_addr: CT.into(),
                    hop_on: hop,
                }),
                roster: serde_json::to_string_pretty(r).unwrap(),
                jump: if jump.is_empty() {
                    Before::Absent
                } else {
                    Before::Was(text_of(jump).into_bytes())
                },
                ct: Some(ct.to_vec()),
                accounts: vec!["site2".into()],
                dropin: Some(aib_cloud::sshkey::JUMP_DROPIN.into()),
                v_host: "OpenSSH_9.2p1 Debian-2+deb12u3, OpenSSL 3.0.15".into(),
                v_ct: "OpenSSH_9.6p1 Ubuntu-3ubuntu13.5, OpenSSL 3.0.13".into(),
                global_t: "port 22\ntrustedusercakeys none\n".into(),
                other_t: jump_t(),
                hop,
                login: Ok(()),
                fail: Vec::new(),
                calls: Vec::new(),
                logs: Vec::new(),
                others: std::collections::BTreeMap::new(),
                turns: std::collections::BTreeSet::new(),
                unrecorded: Vec::new(),
                cut: None,
                cleared: Vec::new(),
                unheld: Vec::new(),
                removed: Vec::new(),
                stopped: Some(String::new()),
                owed: std::cell::OnceCell::new(),
                stages: std::collections::BTreeSet::new(),
                computers: std::collections::BTreeMap::new(),
                entry_file: Vec::new(),
                jump_cuts: 0,
                roster_next: None,
                later: 0,
            }
        }

        /// A change begins: noted when no record is there for it; the cut, if it is here.
        fn change(&mut self, h: &Held, what: &'static str) {
            let book = Book::beside(&h.paths().lock);
            if !book.of_tenant("t1").is_ok_and(|o| !o.is_empty()) {
                self.unrecorded.push(what.to_owned());
            }
            if signals_held() != 3 {
                self.unheld.push(what.to_owned());
            }
            if self.cut == Some(what) {
                killed();
            }
        }

        /// Another site, `site2`, holding `jump` and `ct` lines, its hop on.
        fn with_site2(mut self, jump: &[String], ct: &[String]) -> Fake {
            let other = Other {
                site: SiteSsh {
                    tenant: "t1".into(),
                    vmid: 113,
                    ct_addr: "10.77.0.13".into(),
                    hop_on: true,
                },
                jump: Before::Was(text_of(jump).into_bytes()),
                ct: Some(ct.to_vec()),
                hop: true,
            };
            self.others.insert("site2".into(), other);
            self
        }

        fn other(&self, code: &str) -> &Other {
            self.others.get(code).unwrap()
        }

        fn fails(&self, what: &str) -> bool {
            self.fail.contains(&what)
        }

        fn wrote(&self) -> Vec<&str> {
            self.calls
                .iter()
                .map(String::as_str)
                .filter(|c| !c.starts_with("read") && !c.starts_with("sshd"))
                .collect()
        }

        pub(crate) fn jump_text(&self) -> String {
            match &self.jump {
                Before::Absent => String::new(),
                Before::Was(b) => String::from_utf8(b.clone()).unwrap(),
            }
        }
    }

    /// The stopped list's line for this key's body, or for a member.
    fn stopped_key(tenant: &str, body: &str) -> String {
        let fp = &crate::jumpfile::fingerprints(body)[0];
        format!("7 sshkey {tenant}/{fp} test\n")
    }

    impl SshHost for Fake {
        fn site_login(&self, _c: &str, _s: &SiteSsh) -> Result<(), LoginBad> {
            self.login
        }
        fn site_removed(&self, code: &str) -> bool {
            self.removed.contains(&code)
        }
        fn site_ssh(&self, code: &str) -> Result<Option<SiteSsh>, String> {
            if self.fails("no_site2") && code == "site2" || self.removed.contains(&code) {
                return Ok(None);
            }
            if self.fails("site2_unread") && code == "site2" {
                return Err("file_unreadable".into());
            }
            match self.others.get(code) {
                Some(o) => Ok(Some(o.site.clone())),
                None => Ok(self.site.clone()),
            }
        }
        fn roster_text(&self, _tenant: &str) -> Result<Option<String>, String> {
            Ok(Some(self.roster.clone()))
        }
        fn write_roster(&mut self, h: &Held, _t: &str, text: &str) -> Result<Before, WriteBad> {
            self.change(h, "write_roster");
            self.calls.push("write_roster".into());
            if self.fails("write_roster") {
                return Err(WriteBad::Refused("temp_exists"));
            }
            let was = Before::Was(self.roster.clone().into_bytes());
            self.roster = text.to_owned();
            Ok(was)
        }
        fn put_back_roster(&mut self, _h: &Held, _t: &str, b: &Before) -> Result<(), ()> {
            self.calls.push("put_back_roster".into());
            if self.fails("put_back_roster") {
                return Err(());
            }
            if let Before::Was(b) = b {
                self.roster = String::from_utf8(b.clone()).unwrap();
            }
            Ok(())
        }
        fn jump_accounts(&self) -> Result<Vec<String>, String> {
            Ok(self.accounts.clone())
        }
        fn ensure_jump_account(&mut self, _h: &Held, code: &str) -> Result<(), String> {
            self.calls.push("ensure_jump_account".into());
            if !self.accounts.iter().any(|a| a == code) {
                self.accounts.push(code.to_owned());
            }
            Ok(())
        }
        fn sshd_t(&self, user: Option<&str>) -> Result<String, String> {
            match user {
                None => Ok(self.global_t.clone()),
                // an account not in passwd: sshd -T -C prints the defaults, not the block
                Some(u)
                    if !self
                        .accounts
                        .iter()
                        .any(|a| aib_cloud::sshkey::jump_account(a) == u) =>
                {
                    Ok("port 22\n".into())
                }
                Some("ez2j-site1") => Ok(jump_t()),
                Some(_) => Ok(self.other_t.clone()),
            }
        }
        fn sshd_v_host(&self) -> Result<String, String> {
            Ok(self.v_host.clone())
        }
        fn sshd_v_ct(&self, _vmid: u32) -> Result<String, String> {
            Ok(self.v_ct.clone())
        }
        fn jump_dropin(&self) -> Result<Option<String>, String> {
            Ok(self.dropin.clone())
        }
        fn read_jump_keys(&self, code: &str) -> Result<Before, &'static str> {
            match self.others.get(code) {
                Some(o) => Ok(o.jump.clone()),
                None => Ok(self.jump.clone()),
            }
        }
        fn stopped(&self) -> Result<Stopped, String> {
            let rows = self.stopped.as_ref().ok_or("stopped_list_unread")?;
            Stopped::parse(format!("ez2-stopped-v1\n{rows}")).ok_or("bad test list".into())
        }
        fn take_out_jump_key(&mut self, h: &Held, c: &str, b: &str) -> Result<TakenOut, WriteBad> {
            let was = lines_of(&self.read_jump_keys(c).unwrap());
            let left = without_key(&was, b);
            let lines = was.len() - left.len();
            if lines > 0 || !self.removed.contains(&c) {
                self.write_jump_keys(h, c, &text_of(&left))?;
            }
            Ok(TakenOut {
                lines,
                keys: crate::jumpfile::fingerprints(b),
                left,
            })
        }
        fn write_jump_keys(&mut self, h: &Held, c: &str, text: &str) -> Result<Before, WriteBad> {
            self.change(h, "write_jump");
            if let Some(o) = self.others.get_mut(c) {
                self.calls.push(format!("write_jump@{c}"));
                let new = Before::Was(text.as_bytes().to_vec());
                return Ok(std::mem::replace(&mut o.jump, new));
            }
            self.calls.push("write_jump".into());
            if self.fails("write_jump") {
                return Err(WriteBad::Refused("temp_exists"));
            }
            Ok(std::mem::replace(
                &mut self.jump,
                Before::Was(text.as_bytes().to_vec()),
            ))
        }
        fn put_back_jump_keys(&mut self, _h: &Held, _c: &str, b: &Before) -> Result<(), ()> {
            self.calls.push("put_back_jump".into());
            self.jump = b.clone();
            Ok(())
        }
        fn claim_ct(&mut self, _h: &Held, _v: u32, code: &str) -> Result<bool, String> {
            if self.fails("claim_ct") {
                return Err("turn_busy".into());
            }
            let ct = self.others.get(code).map_or(&self.ct, |o| &o.ct);
            if ct.is_none() {
                return Ok(false);
            }
            self.turns.insert(code.to_owned());
            Ok(true)
        }
        fn read_ct_keys(&self, _vmid: u32, code: &str) -> Result<Option<Vec<String>>, String> {
            assert!(self.turns.contains(code), "read before the turn was taken");
            match self.others.get(code) {
                Some(o) => Ok(o.ct.clone()),
                None => Ok(self.ct.clone()),
            }
        }
        fn write_ct_keys(
            &mut self,
            h: &Held,
            _v: u32,
            c: &str,
            text: &str,
        ) -> Result<(), WriteBad> {
            self.change(h, "write_ct");
            assert!(self.turns.remove(c), "written without a turn");
            if let Some(o) = self.others.get_mut(c) {
                self.calls.push(format!("write_ct@{c}"));
                o.ct = Some(text.lines().map(str::to_owned).collect());
                return Ok(());
            }
            self.calls.push("write_ct".into());
            let again = self.calls.iter().filter(|c| *c == "write_ct").count() > 1;
            if self.fails("write_ct") || (again && self.fails("put_back_ct")) {
                return Err(WriteBad::RolledBack("readback_differs"));
            }
            self.ct = Some(text.lines().map(str::to_owned).collect());
            if !again && self.fails("sync_ct") {
                return Err(WriteBad::Stuck("sync_failed", "ct112".into()));
            }
            Ok(())
        }
        fn hop_on(&mut self, h: &Held, _c: &str) -> Result<(), String> {
            self.change(h, "hop_on");
            self.calls.push("hop_on".into());
            if self.fails("hop_on") {
                return Err("fw".into());
            }
            self.hop = true;
            self.site.as_mut().unwrap().hop_on = true;
            if self.cut == Some("hop_on!") {
                killed();
            }
            if self.fails("record_lost") {
                let book = Book::beside(&h.paths().lock);
                book.close(h, "t1", h.op()).unwrap();
            }
            Ok(())
        }
        fn hop_state(&self, code: &str) -> Result<Option<bool>, String> {
            if self.fails("hop_half")
                || self.fails("hop_lost") && self.calls.iter().any(|c| c == "hop_on")
            {
                return Ok(None);
            }
            Ok(Some(self.others.get(code).map_or(self.hop, |o| o.hop)))
        }
        fn clear_temps(&mut self, _h: &Held, _t: &str, c: &str, op: &str) -> Result<(), String> {
            assert!(
                self.turns.contains(c) || self.removed.contains(&c),
                "cleared before the turn was taken"
            );
            self.cleared.push(format!("{c} {op}"));
            Ok(())
        }
        fn hop_off(&mut self, h: &Held, c: &str) -> Result<(), String> {
            self.change(h, "hop_off");
            if let Some(o) = self.others.get_mut(c) {
                self.calls.push(format!("hop_off@{c}"));
                o.hop = false;
                return Ok(());
            }
            self.calls.push("hop_off".into());
            self.hop = false;
            self.site.as_mut().unwrap().hop_on = false;
            Ok(())
        }
        fn disconnect(&mut self, c: &str, _v: u32) -> Result<(), String> {
            if self.others.contains_key(c) {
                self.calls.push(format!("disconnect@{c}"));
                return Ok(());
            }
            self.calls.push("disconnect".into());
            if self.fails("disconnect") {
                return Err("left".into());
            }
            Ok(())
        }
        fn log(&mut self, line: &str) {
            self.logs.push(line.to_owned());
        }
    }

    fn key_d() -> aib_cloud::sshkey::SshKey {
        aib_cloud::sshkey::valid_ssh_key(KEY_D).unwrap()
    }

    fn add_args(key: &aib_cloud::sshkey::SshKey) -> AddArgs<'_> {
        AddArgs {
            ask: AddAsk {
                code: "site1",
                member: "o1",
                key,
                fingerprint: FP_D,
                days: None,
                until: Some("202612220000Z"),
                ticket: Ticket::Sign(SHEET),
                expect_fp: Some(FP_D),
                now: NOW,
                request: None,
            },
            internal: &["t1"],
        }
    }

    fn run_add(f: &mut Fake, name: &str) -> Result<Added, CmdBad> {
        let k = key_d();
        let d = scratch(name);
        let a = add_args(&k);
        locked(&d, |h| add(f, h, &a))
    }

    fn run_remove(f: &mut Fake, name: &str, fp: &str) -> Result<Removed, CmdBad> {
        let d = scratch(name);
        locked(&d, |h| remove(f, h, "site1", fp, "o1", NOW))
    }

    // ------------------------------------------------------------ stopclean

    fn run_clean(f: &mut Fake, d: &Path, fp: &str, marked: &[&str]) -> Result<Removed, CmdBad> {
        let marked: Vec<String> = marked.iter().map(|s| (*s).to_owned()).collect();
        locked(d, |h| {
            crate::stopclean::clean_stopped(f, h, "t1", fp, &marked, NOW)
        })
    }

    /// The only owner's key, nobody asked: revoked in the roster, out of the container, the hop off
    /// with the last key; the timer's next run changes nothing and cuts nobody.
    #[test]
    fn a_stopped_key_is_cleaned_once_whoever_s_it_is() {
        // the jump line went when it was blocked
        let mut f = Fake::new(&roster(false), &[], &[ct_line(KEY_A)], true);
        let d = scratch("clean-once");
        assert_eq!(
            run_clean(&mut f, &d, FP_A, &["site1"]),
            Ok(Removed::default())
        );
        let r: Value = serde_json::from_str(&f.roster).unwrap();
        assert!(key_state(&r, FP_A).unwrap().revoked, "reason: not_revoked");
        assert_eq!(f.ct, Some(vec![]), "reason: still_in_the_container");
        assert!(!f.hop, "reason: hop_left_on");
        assert_eq!(f.calls.iter().filter(|c| *c == "disconnect").count(), 1);
        f.calls.clear();
        assert_eq!(
            run_clean(&mut f, &d, FP_A, &["site1"]),
            Ok(Removed::default())
        );
        for c in ["write_roster", "write_ct", "disconnect"] {
            assert!(!f.calls.iter().any(|x| x == c), "reason: again {c}");
        }
    }

    /// Another key of the site keeps its line and the hop.
    #[test]
    fn cleaning_one_key_leaves_the_others_their_way_in() {
        let mut f = Fake::new(
            &roster(true),
            &[jump_line(KEY_B)],
            &[ct_line(KEY_A), ct_line(KEY_B)],
            true,
        );
        let d = scratch("clean-other");
        run_clean(&mut f, &d, FP_A, &[]).unwrap();
        assert_eq!(f.ct, Some(vec![ct_line(KEY_B)]), "reason: other_key_gone");
        assert_eq!(f.jump_text(), text_of(&[jump_line(KEY_B)]));
        assert!(f.hop, "reason: hop_off_with_a_key_left");
        let r: Value = serde_json::from_str(&f.roster).unwrap();
        assert!(!key_state(&r, FP_B).unwrap().revoked);
    }

    /// A key no roster has, its line in the container of a site only the marks name.
    #[test]
    fn a_line_no_roster_knows_goes_from_the_marked_site() {
        let fp = crate::jumpfile::fingerprints(KEY_D).remove(0);
        let mut f = Fake::new(&roster(false), &[jump_line(KEY_A)], &[ct_line(KEY_A)], true)
            .with_site2(&[], &[ct_line(KEY_D)]);
        let was = f.roster.clone();
        let d = scratch("clean-marked");
        run_clean(&mut f, &d, &fp, &["site2"]).unwrap();
        assert_eq!(
            f.other("site2").ct,
            Some(vec![]),
            "reason: marked_site_not_cleaned"
        );
        assert_eq!(f.ct, Some(vec![ct_line(KEY_A)]));
        assert_eq!(f.roster, was, "reason: roster_written_for_nothing");
    }

    /// A stopped container is said (the caller then writes no `done`), also for a key no roster
    /// has; a container that cannot be written is stuck.
    #[test]
    fn a_container_not_cleaned_is_never_said_done() {
        let d = scratch("clean-skipped");
        let mut f = Fake::new(&roster(false), &[], &[], true);
        f.ct = None;
        assert_eq!(run_clean(&mut f, &d, FP_A, &[]).unwrap().ct_skipped, 1);
        let fp = crate::jumpfile::fingerprints(KEY_D).remove(0);
        assert_eq!(
            run_clean(&mut f, &d, &fp, &["site1"]).unwrap().ct_skipped,
            1,
            "reason: stopped_container_not_said"
        );
        let mut f = Fake::new(&roster(false), &[], &[ct_line(KEY_A)], true);
        f.fail = vec!["write_ct"];
        assert_eq!(
            run_clean(&mut f, &d, FP_A, &[]),
            Err(CmdBad::Stuck("ct_keys".into()))
        );
    }

    // ------------------------------------------------------------ stopcmd

    use crate::stopcmd::{stop_keys, At, Ended, Key};
    use crate::stopwhom::Whom;

    /// The timer, where no computer or member is on the list.
    fn resume(f: &mut Fake, at: &At) -> Result<Vec<Ended>, String> {
        let (keys, whom) = crate::stopcmd::resume(f, at)?;
        assert_eq!(whom, []);
        Ok(keys)
    }
    use crate::stopkeys::{Jump, KeyStopHost};
    use crate::stopmarks::Stage;

    /// One site, site1 of t1; the marks in memory.
    const C1: &str = "c-00000000000000c1";
    const C2: &str = "c-00000000000000c2";

    impl crate::stopwhom::WhomHost for Fake {
        fn list_whom(&mut self, w: &Whom, why: &str) -> Result<(), String> {
            if self.fails("list_whom") {
                return Err("stopped_list_unwritten".to_owned());
            }
            let listed = self.stopped().is_ok_and(|l| w.listed(&l));
            let rows = self.stopped.as_mut().ok_or("stopped_list_unread")?;
            if !listed {
                let word = match w {
                    Whom::Computer(_) => "computer",
                    Whom::Member { .. } => "member",
                };
                rows.push_str(&format!("7 {word} {} {why}\n", w.row().1));
            }
            Ok(())
        }
        fn computers(&self) -> Result<Vec<String>, String> {
            Ok(self.computers.keys().cloned().collect())
        }
        fn computer(&self, id: &str) -> Result<Option<crate::cards::Computer>, String> {
            let Some(member) = self.computers.get(id) else {
                return Ok(None);
            };
            if member.is_empty() {
                return Err("computer_unread".to_owned());
            }
            Ok(Some(crate::cards::Computer {
                id: id.to_owned(),
                customer: "cust".to_owned(),
                member: member.clone(),
                role: "owner".to_owned(),
                owner: String::new(),
                end: 0,
            }))
        }
        fn tenant_word(&self, _c: &str) -> Option<String> {
            Some("t1".to_owned())
        }
        fn whom_done(&self, w: &Whom) -> bool {
            self.stages.contains(&format!("{w:?}"))
        }
        fn set_whom_done(&mut self, w: &Whom) -> bool {
            self.stages.insert(format!("{w:?}"))
        }
    }

    /// These tests hold no cards: every card file is missing, the rows go on the list as
    /// [`crate::stopwhom::WhomHost::list_whom`] puts them (and fail where it fails).
    impl crate::stopcard::CardHost for Fake {
        fn card(&self, _serial: &str) -> Result<Option<crate::cards::Card>, String> {
            Ok(None)
        }
        fn computer_file(&self, id: &str) -> Result<Option<crate::cards::Computer>, String> {
            crate::stopwhom::WhomHost::computer(self, id)
        }
        fn stopped_list(&self) -> Result<Stopped, String> {
            self.stopped()
        }
        fn serials(&self) -> Result<Vec<String>, String> {
            Ok(Vec::new())
        }
        fn list_rows(
            &mut self,
            rows: &[(crate::stoplist::Kind, String)],
            why: &str,
        ) -> Result<(), String> {
            if self.fails("list_whom") {
                return Err("stopped_list_unwritten".to_owned());
            }
            let list = self.stopped.as_mut().ok_or("stopped_list_unread")?;
            for (kind, value) in rows {
                let row = format!("{} {value} ", kind.word());
                if !list.contains(&row) {
                    list.push_str(&format!("7 {row}{why}\n"));
                }
            }
            Ok(())
        }
        fn list_lost(
            &mut self,
            rows: &[(crate::stoplist::Kind, String)],
            why: &str,
        ) -> Result<Result<(), String>, String> {
            self.list_rows(rows, why)?;
            Ok(Ok(()))
        }
    }

    /// No entry key file in these tests: no key has a line there.
    impl crate::stopentry::EntryHost for Fake {
        fn take_entry(&mut self, _tenant: &str, _fp: &str) -> Result<usize, String> {
            Ok(0)
        }
        fn entry_in(&self, _tenant: &str, _fp: &str) -> Result<bool, String> {
            Ok(false)
        }
        fn member_entries(
            &self,
            tenant: &str,
            member: &str,
        ) -> Result<Vec<crate::entryfile::EntryLine>, String> {
            Ok(self
                .entry_file
                .iter()
                .filter(|(t, m, _)| t == tenant && m == member)
                .map(|(_, m, k)| crate::entryfile::EntryLine {
                    fp: k.clone(),
                    member: Some(m.clone()),
                    key: Some(crate::entryfile::hex_of_fp(k)),
                })
                .collect())
        }
    }

    impl KeyStopHost for Fake {
        fn listed(&self, t: &str, k: &str) -> bool {
            self.stopped().map_or(true, |l| l.ssh_key(t, k))
        }
        fn jump(&self) -> Result<Jump, String> {
            let lock = crate::jumpfile::JumpLock::take(
                &self.owed_at().0,
                &crate::stoplist::tests::short_wait,
            )
            .ok()
            .filter(|_| !self.fails("jump_lock"));
            Ok(Jump { lock, word: None })
        }
        fn list_keys(&mut self, t: &str, keys: &[String], why: &str) -> Result<(), String> {
            let rows = self.stopped.as_mut().ok_or("stopped_list_unread")?;
            for k in keys {
                if !rows.contains(&format!("{t}/{k} ")) {
                    rows.push_str(&format!("7 sshkey {t}/{k} {why}\n"));
                }
            }
            Ok(())
        }
        fn accounts(&self) -> Result<Vec<String>, String> {
            Ok(vec!["site1".to_owned()])
        }
        fn tenant_of(&self, _s: &str) -> Result<Option<String>, String> {
            Ok(Some("t1".to_owned()))
        }
        fn keys_at(&self, _s: &str) -> Result<Vec<String>, String> {
            let text = self.jump_text();
            Ok(text
                .lines()
                .flat_map(crate::jumpfile::fingerprints)
                .collect())
        }
        fn take_out(&mut self, _j: &Jump, s: &str, keys: &[String]) -> Result<Vec<String>, String> {
            if self.fails("take_out") {
                return Err("jump_busy".to_owned());
            }
            let gone = self.keys_at(s)?;
            let left: Vec<String> = lines_of(&self.jump)
                .into_iter()
                .filter(|l| {
                    !crate::jumpfile::fingerprints(l)
                        .iter()
                        .any(|f| keys.contains(f))
                })
                .collect();
            self.jump = Before::Was(text_of(&left).into_bytes());
            Ok(gone.into_iter().filter(|k| keys.contains(k)).collect())
        }
        fn cut(&mut self, _s: &str) -> Result<(), String> {
            self.jump_cuts += 1;
            if self.fails("cut") {
                return Err("sessions_left".to_owned());
            }
            Ok(())
        }
        fn pause(&mut self) {
            if let Some(r) = self.roster_next.take() {
                self.roster = r;
            }
        }
        // the moment of the operations, before every key's end
        fn now(&self) -> u64 {
            1_796_860_800 + self.later
        }
        fn owed_at(&self) -> (PathBuf, PathBuf) {
            let d = self
                .owed
                .get_or_init(|| crate::stoplist::tests::Scratch::new("owed-cmd"));
            (d.0.clone(), d.0.join("run"))
        }
        fn key_at(&self, s: Stage, t: &str, k: &str) -> bool {
            self.stages.contains(&format!("{s:?} {t} {k}"))
        }
        fn set_key(&mut self, s: Stage, t: &str, k: &str) -> bool {
            self.stages.insert(format!("{s:?} {t} {k}"));
            true
        }
    }

    /// A owner's, B an admin's, both at site1 in the roster and both files.
    pub(crate) fn two_keys() -> (Fake, Key, Key) {
        let fp = |k: &str| crate::jumpfile::fingerprints(k).remove(0);
        let mut r = roster(true);
        r["members"][0]["keys"][0]["fingerprint"] = json!(fp(KEY_A));
        r["members"][1]["keys"][0]["fingerprint"] = json!(fp(KEY_B));
        let f = Fake::new(
            &r,
            &[jump_line(KEY_A), jump_line(KEY_B)],
            &[ct_line(KEY_A), ct_line(KEY_B)],
            true,
        );
        let t = "t1".to_owned();
        (f, (t.clone(), fp(KEY_A)), (t, fp(KEY_B)))
    }

    /// Runs `g` with a host lock nobody holds, or one a live operation of another kind does.
    pub(crate) fn stopping<T>(d: &Path, busy: bool, g: impl FnOnce(&At) -> T) -> T {
        locked(d, |_| ()); // makes the fake /proc and leaves the lock free
        let p = LockPaths {
            lock: d.join("host.lock"),
            proc_root: d.join("proc"),
            boot_id: d.join("boot_id"),
        };
        let at = At {
            lock: &p,
            op: "20261210T000000Z-5a5b5c5e",
            pid: 4321,
        };
        if !busy {
            return g(&at);
        }
        let mut out = None;
        with_held(&p, "20261210T000000Z-5a5b5c5d", 4321, |_| {
            out = Some(g(&at));
            Ok(())
        })
        .unwrap();
        out.unwrap()
    }

    fn codes(e: &[Ended]) -> Vec<u8> {
        e.iter().map(Ended::exit_code).collect()
    }

    /// From the list to the `done` mark in one go; the other key keeps everything. Done again: 0,
    /// and nothing is touched.
    #[test]
    fn a_key_is_stopped_from_start_to_end() {
        let (mut f, a, b) = two_keys();
        let d = scratch("stop-whole");
        let keys = [a.clone()];
        let e = stopping(&d, false, |at| stop_keys(&mut f, at, &keys, "ticket-1"));
        assert_eq!(codes(&e), [0], "{e:?}");
        assert!(f.stopped().unwrap().ssh_key("t1", &a.1));
        assert_eq!(f.jump_text(), text_of(&[jump_line(KEY_B)]));
        assert_eq!(f.ct, Some(vec![ct_line(KEY_B)]));
        let r: Value = serde_json::from_str(&f.roster).unwrap();
        assert!(key_state(&r, &a.1).unwrap().revoked && !key_state(&r, &b.1).unwrap().revoked);
        assert!(f.unheld.is_empty(), "reason: killed_by_a_signal_half_way");
        f.calls.clear();
        let (cuts, e) = (
            f.jump_cuts,
            stopping(&d, false, |at| stop_keys(&mut f, at, &keys, "ticket-1")),
        );
        assert_eq!(codes(&e), [0]);
        assert!(
            f.wrote().is_empty() && f.jump_cuts == cuts,
            "reason: done_again {:?}",
            f.calls
        );
    }

    /// The host lock held by another operation: shut out and cut at once, 7. The timer tries three
    /// times, nobody is cut again; the lock free, it ends by itself, and then there is nothing to do.
    #[test]
    fn a_busy_host_lock_keeps_nobody_in_and_the_timer_ends_it() {
        let (mut f, a, _) = two_keys();
        let d = scratch("stop-busy");
        let keys = [a.clone()];
        let e = stopping(&d, true, |at| stop_keys(&mut f, at, &keys, "ticket-1"));
        assert_eq!(codes(&e), [7], "reason: not_shut_out_while_busy {e:?}");
        assert_eq!(e[0].cleaning.as_deref(), Some("host_busy"));
        assert_eq!(f.jump_text(), text_of(&[jump_line(KEY_B)]));
        assert_eq!(f.jump_cuts, 2);
        for _ in 0..3 {
            let e = stopping(&d, true, |at| resume(&mut f, at)).unwrap();
            assert_eq!(codes(&e), [7]);
        }
        assert_eq!(f.jump_cuts, 2, "reason: the_timer_cuts_again");
        let e = stopping(&d, false, |at| resume(&mut f, at)).unwrap();
        assert_eq!(codes(&e), [0], "reason: the_timer_does_not_end_it {e:?}");
        assert_eq!(f.ct, Some(vec![ct_line(KEY_B)]));
        let e = stopping(&d, false, |at| resume(&mut f, at)).unwrap();
        assert_eq!(e, [], "reason: done_is_not_done");
    }

    /// 8 while a line may still let the key in, though everything else is cleaned; then no `done`
    /// mark, so the timer goes on.
    #[test]
    fn a_key_that_may_still_get_in_is_8_and_never_done() {
        let (mut f, a, _) = two_keys();
        let d = scratch("stop-open");
        f.fail = vec!["take_out"];
        let keys = [a.clone()];
        let e = stopping(&d, false, |at| stop_keys(&mut f, at, &keys, "ticket-1"));
        assert_eq!(codes(&e), [8], "{e:?}");
        assert!(
            !f.key_at(Stage::Done, "t1", &a.1),
            "reason: done_while_it_may_get_in"
        );
        f.fail.clear();
        let e = stopping(&d, false, |at| resume(&mut f, at)).unwrap();
        assert_eq!(codes(&e), [0], "{e:?}");
    }

    /// A stopped container is 7 until it runs again; a list that cannot be read is never "nothing
    /// to do", and a roster that cannot be read is 8.
    #[test]
    fn what_could_not_be_seen_is_not_done() {
        let (mut f, a, _) = two_keys();
        let d = scratch("stop-unseen");
        let ct = f.ct.take();
        let keys = [a.clone()];
        let e = stopping(&d, false, |at| stop_keys(&mut f, at, &keys, "ticket-1"));
        assert_eq!(codes(&e), [7], "reason: stopped_container_done {e:?}");
        f.ct = ct;
        let e = stopping(&d, false, |at| resume(&mut f, at)).unwrap();
        assert_eq!(codes(&e), [0]);
        f.stopped = None;
        assert!(
            stopping(&d, false, |at| resume(&mut f, at)).is_err(),
            "reason: unread_list_is_nothing_to_do"
        );
        let (mut f, a, _) = two_keys();
        f.roster = "{".to_owned();
        let e = stopping(&d, false, |at| stop_keys(&mut f, at, &[a], "ticket-1"));
        assert_eq!(codes(&e), [8], "reason: unread_roster_is_shut_out {e:?}");
        assert_eq!(f.jump_text(), text_of(&[jump_line(KEY_B)]));
    }

    // ------------------------------------------------------------ stopline

    fn say(f: &mut Fake, d: &Path, busy: bool, line: &str) -> Said {
        let args: Vec<String> = line.split(' ').map(str::to_owned).collect();
        stopping(d, busy, |at| {
            crate::stopline::run(&args, f, Err("no_card_book"), at)
        })
    }

    #[test]
    fn the_timer_cuts_an_end_though_the_list_does_not_read() {
        let (mut f, ..) = two_keys();
        f.roster = f
            .roster
            .replace("2027-01-01T00:00:00Z", "2026-12-09T00:00:00Z");
        let was = f.stopped.take();
        let d = scratch("timer-ends");
        // another operation holds the host lock: an end does not wait for it
        let s = say(&mut f, &d, true, "resume");
        assert_eq!((s.rc, f.jump_cuts), (3, 2), "{s:?}");
        assert!(s.err.starts_with("unread:"), "{s:?}");
        let v: Value = serde_json::from_str(&s.out).unwrap();
        assert_eq!(v["ends"], json!([{"at": "site1", "why": null}]));
        f.stopped = was;
        let s = say(&mut f, &d, false, "resume");
        assert_eq!((s.rc, s.out, f.jump_cuts), (0, String::new(), 2));
    }

    /// Busy is 7 and says so; the timer ends it with 0, then says nothing at all.
    #[test]
    fn the_stop_command_says_how_far_it_came() {
        let (mut f, a, _) = two_keys();
        let d = scratch("stop-say");
        let line = format!("ssh-key t1 {} --ref sheet-1", a.1);
        let s = say(&mut f, &d, true, &line);
        assert_eq!(s.rc, 7, "{s:?}");
        let v: Value = serde_json::from_str(&s.out).unwrap();
        assert_eq!(v["keys"][0]["state"], "shut_out");
        assert_eq!(v["keys"][0]["cleaning"], "host_busy");
        assert!(a.1.ends_with(v["keys"][0]["key_end"].as_str().unwrap()));
        assert!(!s.out.contains(&a.1), "reason: whole_fingerprint_said");
        let s = say(&mut f, &d, false, "resume");
        assert_eq!(s.rc, 0, "{s:?}");
        assert!(s.out.contains("\"done\""));
        let s = say(&mut f, &d, false, "resume");
        assert_eq!((s.rc, s.out, s.err), (0, String::new(), String::new()));
    }

    /// A key the tenant does not have is refused and nothing is written; one found only in a jump
    /// file is stopped, and so is one that cannot be looked for.
    #[test]
    fn a_key_nobody_has_is_not_listed() {
        let (mut f, ..) = two_keys();
        let d = scratch("stop-unknown");
        let fp = crate::jumpfile::fingerprints(KEY_D).remove(0);
        let line = format!("ssh-key t1 {fp} --ref sheet-1");
        let list = f.stopped.clone();
        let s = say(&mut f, &d, false, &line);
        assert_eq!((s.rc, s.err.as_str()), (2, "refused:key_unknown"));
        assert_eq!(f.stopped, list, "reason: listed_a_key_nobody_has");
        f.jump = Before::Was(text_of(&[jump_line(KEY_D)]).into_bytes());
        let s = say(&mut f, &d, false, &line);
        assert_eq!(s.rc, 0, "reason: left_in_the_jump_file {s:?}");
        assert_eq!(f.jump_text(), "");
        let (mut f, ..) = two_keys();
        f.roster = "{".to_owned();
        let s = say(&mut f, &d, false, &line);
        assert_eq!(s.rc, 8, "reason: unread_is_unknown {s:?}");
    }

    // ------------------------------------------------------------ stopwhom

    /// As [`two_keys`]; C1 is o1's and answers for a person with key D, C2 is a1's.
    fn let_in() -> (Fake, [String; 3]) {
        let fp = |k: &str| crate::jumpfile::fingerprints(k).remove(0);
        let mut r = roster(true);
        r["members"][0]["keys"][0]["fingerprint"] = json!(fp(KEY_A));
        r["members"][1]["keys"][0]["fingerprint"] = json!(fp(KEY_B));
        r["members"].as_array_mut().unwrap().push(
            json!({"identity_id": "u-00000000000000d1", "name": "Kobayashi", "roles": ["ssh"],
                   "scope": ["site1"], "sponsor": C1, "keys": [ssh(KEY_D, &fp(KEY_D), &["site1"])]}),
        );
        let all = [KEY_A, KEY_B, KEY_D];
        let mut f = Fake::new(&r, &all.map(jump_line), &all.map(ct_line), true);
        f.computers = [(C1, "o1"), (C2, "a1")]
            .map(|(c, m)| (c.to_owned(), m.to_owned()))
            .into();
        (f, all.map(fp))
    }

    const O1: &str = "member t1 o1 --ref sheet-1";

    fn computer(c: &str) -> String {
        format!("computer {c} --entry-key none --ref sheet-1")
    }

    /// Their own key and everybody they let in, out of both files; the others keep everything. Then
    /// it is done, and the timer has nothing to do.
    #[test]
    fn who_is_stopped_goes_with_everybody_they_let_in() {
        for line in [computer(C1), O1.to_owned()] {
            let (mut f, [a, b, d_fp]) = let_in();
            let d = scratch("whom-whole");
            let s = say(&mut f, &d, false, &line);
            assert_eq!(s.rc, 0, "{line}: {s:?}");
            assert_eq!(
                f.jump_text(),
                text_of(&[jump_line(KEY_B)]),
                "reason: {line} let_in_stays"
            );
            assert_eq!(f.ct, Some(vec![ct_line(KEY_B)]));
            let l = f.stopped().unwrap();
            assert!(l.ssh_key("t1", &a) && l.ssh_key("t1", &d_fp) && !l.ssh_key("t1", &b));
            assert!(l.computer(C1) != l.member("t1", "o1"));
            let s = say(&mut f, &d, false, "resume");
            assert_eq!((s.rc, s.out), (0, String::new()), "reason: never_done");
        }
        // a1 let nobody in
        let (mut f, _) = let_in();
        let s = say(&mut f, &scratch("whom-other"), false, &computer(C2));
        assert_eq!(s.rc, 0, "{s:?}");
        assert_eq!(f.jump_text(), text_of(&[KEY_A, KEY_D].map(jump_line)));
    }

    /// L1 (afb95 REVIEW 8bacb383fd): `all` goes by the roster, and the roster has no entry key of
    /// o1; the key file still has a line of o1's at t1: named in `entry_open`, 4, not 0. Once its
    /// key is on the list, or o1 is, it is 0.
    #[test]
    fn a_stopped_computer_says_what_the_key_file_still_lets_in() {
        let all = format!("computer {C1} --entry-key all --ref sheet-1");
        let (mut f, [a, ..]) = let_in();
        f.entry_file.push(("t1".into(), "o1".into(), a.clone()));
        let s = say(&mut f, &scratch("whom-entry-open"), false, &all);
        assert_eq!(s.rc, 4, "reason: key_file_open_not_0 {s:?}");
        assert!(s.out.contains("entry_open") && s.out.contains(crate::stopentry::end_of(&a)));
        let (mut f, [a, ..]) = let_in();
        f.entry_file.push(("t1".into(), "o1".into(), a.clone()));
        f.stopped = Some(format!("7 entry t1/{a} sheet-0\n"));
        let s = say(&mut f, &scratch("whom-entry-listed"), false, &all);
        assert_eq!(s.rc, 0, "reason: listed_key_not_open {s:?}");
        let (mut f, [a, ..]) = let_in();
        f.entry_file.push(("t1".into(), "o1".into(), a));
        let s = say(&mut f, &scratch("whom-entry-member"), false, O1);
        assert_eq!(s.rc, 0, "reason: stopped_member_not_open {s:?}");
    }

    /// Killed right after the line on the list: the timer finds the keys. The host lock held by
    /// another operation: out at once, 7; once it is free the timer ends it.
    #[test]
    fn the_timer_ends_the_stop_of_a_computer() {
        for killed in [true, false] {
            let (mut f, _) = let_in();
            let d = scratch("whom-timer");
            let line = computer(C1);
            if killed {
                f.stopped = Some(format!("7 computer {C1} sheet-1\n"));
            }
            let s = say(&mut f, &d, true, if killed { "resume" } else { &line });
            assert_eq!(s.rc, 7, "reason: timer_passes_over {killed} {s:?}");
            assert_eq!(f.jump_text(), text_of(&[jump_line(KEY_B)]));
            let cuts = f.jump_cuts;
            assert_eq!(say(&mut f, &d, true, "resume").rc, 7);
            assert_eq!(f.jump_cuts, cuts, "reason: cut_again");
            let s = say(&mut f, &d, false, "resume");
            assert_eq!(s.rc, 0, "{s:?}");
            assert_eq!(say(&mut f, &d, false, "resume").out, "");
        }
    }

    /// An extend by C2 has made the person with key D, whom C1 let in, C2's; it fails and puts the
    /// roster back. C1 (or its member) stopped in between, whenever the roster comes back: not done
    /// before the person is out (afb95 REVIEW-stop-computer-member M1).
    #[test]
    fn who_was_anothers_for_a_moment_is_still_put_out() {
        for line in [computer(C1), O1.to_owned()] {
            // put back while the stop is cutting
            let (mut f, [_, _, d_fp]) = let_in();
            let d = scratch("whom-moment");
            let back = f.roster.clone();
            f.roster = extended(&back);
            f.roster_next = Some(back);
            let s = say(&mut f, &d, false, &line);
            assert_eq!(s.rc, 8, "reason: done_without_looking_again {line} {s:?}");
            assert!(s.out.contains("key_not_stopped"), "{s:?}");
            put_out_by_the_timer(&mut f, &d, &d_fp);

            // the extend still going on, and C1 without a key of its own to clean up
            let (mut f, [_, _, d_fp]) = let_in();
            let d = scratch("whom-moment-busy");
            let mut r: Value = serde_json::from_str(&f.roster).unwrap();
            r["members"][0]["keys"] = json!([]);
            let back = r.to_string();
            f.roster = extended(&back);
            let s = say(&mut f, &d, true, &line);
            assert_eq!(s.rc, 7, "reason: done_without_the_lock {line} {s:?}");
            f.roster = back.clone();
            put_out_by_the_timer(&mut f, &d, &d_fp);

            // the extend killed half-way, its record there
            let (mut f, [_, _, d_fp]) = let_in();
            let d = scratch("whom-moment-killed");
            f.roster = extended(&back);
            let op = "20261210T000000Z-5a5b5c5d";
            let state = KeyState {
                expires: None,
                sites: vec!["site1".to_owned()],
                revoked: false,
            };
            let record = Open {
                op: op.to_owned(),
                tenant: "t1".to_owned(),
                site: "site1".to_owned(),
                fp: d_fp.clone(),
                base64: KEY_D.split(' ').nth(1).unwrap().to_owned(),
                by: "a1".to_owned(),
                act: Act::Add(AddNote {
                    ticket: "ticket-1".to_owned(),
                    kind: "renew".to_owned(),
                    before: Some(state.clone()),
                    after: state,
                    jump: Vec::new(),
                    ct: Vec::new(),
                    hop: true,
                }),
            };
            let book = Book::beside(&d.join("host.lock"));
            locked(&d, |h| book.put(h, &record)).unwrap();
            let s = say(&mut f, &d, false, &line);
            assert_eq!(s.rc, 7, "reason: done_with_an_open_record {line} {s:?}");
            assert!(s.out.contains("unfinished"), "{s:?}");
            f.roster = back;
            locked(&d, |h| book.close(h, "t1", op)).unwrap();
            put_out_by_the_timer(&mut f, &d, &d_fp);
        }
    }

    /// The roster as an extend by C2 writes it.
    fn extended(roster: &str) -> String {
        let mut r: Value = serde_json::from_str(roster).unwrap();
        r["members"][2]["sponsor"] = json!(C2);
        r.to_string()
    }

    fn put_out_by_the_timer(f: &mut Fake, d: &Path, fp: &str) {
        assert!(f.jump_text().contains(KEY_D));
        let s = say(f, d, false, "resume");
        assert_eq!(s.rc, 0, "{s:?}");
        assert!(
            !f.jump_text().contains(KEY_D),
            "reason: timer_never_returns"
        );
        assert!(f.stopped().unwrap().ssh_key("t1", fp));
        assert_eq!(say(f, d, false, "resume").out, "");
    }

    /// Adding somebody else to the site meanwhile writes no line for who goes with a computer.
    #[test]
    fn an_add_makes_no_line_for_whom_a_stopped_computer_let_in() {
        let (f, _) = let_in();
        let rows = format!("ez2-stopped-v1\n7 computer {C1} ref-1\n");
        let mut read = aib_cloud::roster::parse(&f.roster, &["site1"]).unwrap();
        without_stopped(&mut read, "t1", &Stopped::parse(rows).unwrap());
        let lines = aib_cloud::roster::jump_lines(&read, "site1", CT, NOW).unwrap();
        assert!(
            !lines.concat().contains(KEY_D),
            "reason: let_in_line_made_again"
        );
        assert_eq!(lines.len(), 2);
    }

    /// What cannot be read may hide somebody: the rest goes, it is 8 and never done; once it reads
    /// the timer takes them out. An entry key is another door: 8 as long as it is there.
    #[test]
    fn what_may_hide_somebody_is_never_done() {
        let (mut f, _) = let_in();
        let d = scratch("whom-unread");
        f.computers.insert(C1.to_owned(), String::new());
        let s = say(&mut f, &d, false, O1);
        assert_eq!(s.rc, 8, "reason: unread_computer_not_said {s:?}");
        assert!(s.out.contains(&format!("computer_unread:{C1}")), "{s:?}");
        assert_eq!(f.jump_text(), text_of(&[KEY_B, KEY_D].map(jump_line)));
        assert_eq!(say(&mut f, &d, false, "resume").rc, 8);
        f.computers.insert(C1.to_owned(), "o1".to_owned());
        assert_eq!(say(&mut f, &d, false, "resume").rc, 0);
        assert_eq!(f.jump_text(), text_of(&[jump_line(KEY_B)]));

        let (mut f, _) = let_in();
        let was = std::mem::replace(&mut f.roster, "{".to_owned());
        assert_eq!(say(&mut f, &d, false, &computer(C1)).rc, 8);
        f.roster = was;
        assert_eq!(say(&mut f, &d, false, "resume").rc, 0);
        assert_eq!(f.jump_text(), text_of(&[jump_line(KEY_B)]));

        let (mut f, _) = let_in();
        f.roster = f
            .roster
            .replacen("\"use\": \"ssh\"", "\"use\": \"entry\"", 1);
        let s = say(&mut f, &d, false, O1);
        assert_eq!(s.rc, 8, "reason: other_door_not_said {s:?}");
        assert!(s.out.contains("entry_key:o1"));
        assert!(!f.jump_text().contains(KEY_D));
    }

    /// The list not to be written: everybody goes all the same, and it is said.
    #[test]
    fn an_unwritten_line_for_a_computer_is_8() {
        let (mut f, _) = let_in();
        f.fail = vec!["list_whom"];
        let s = say(&mut f, &scratch("whom-unlisted"), false, &computer(C1));
        assert_eq!(s.rc, 8, "reason: unlisted_not_said {s:?}");
        assert_eq!(f.jump_text(), text_of(&[jump_line(KEY_B)]));
        let w = Whom::Computer(C1.to_owned());
        assert!(!crate::stopwhom::WhomHost::whom_done(&f, &w));
    }

    /// `--list` says who would go and changes nothing; who is not there is refused, nothing written.
    #[test]
    fn who_would_go_is_listed_and_nothing_is_changed() {
        let (mut f, [a, _, d_fp]) = let_in();
        let d = scratch("whom-list");
        let was = (f.roster.clone(), f.jump_text(), f.stopped.clone());
        let s = say(&mut f, &d, false, &format!("computer {C1} --list"));
        let v: Value = serde_json::from_str(&s.out).unwrap();
        assert_eq!((s.rc, v["people"].as_array().unwrap().len()), (0, 2));
        assert!(a.ends_with(v["people"][0]["key_end"].as_str().unwrap()));
        assert_eq!(v["people"][1]["name"], "Kobayashi");
        assert!(d_fp.ends_with(v["people"][1]["key_end"].as_str().unwrap()));
        assert_eq!(v["people"][1]["sites"], json!(["site1"]));
        for line in [
            "member t1 nobody --ref sheet-1".to_owned(),
            computer("c-00000000000000ff"),
        ] {
            let s = say(&mut f, &d, false, &line);
            assert_eq!((s.rc, s.err.as_str()), (2, "refused:whom_unknown"));
        }
        assert_eq!((f.roster.clone(), f.jump_text(), f.stopped.clone()), was);
    }

    // ------------------------------------------------------------------- add

    /// Checks first (the site's account made before any `sshd -T`), then roster → container
    /// file → jump file → hop on; the new key in both files, the old one kept; one log line.
    #[test]
    fn an_add_checks_then_writes_roster_container_jump_and_turns_the_hop_on() {
        let mut f = Fake::new(
            &roster(false),
            &[jump_line(KEY_A)],
            &[ct_line(KEY_A)],
            false,
        );
        let done = run_add(&mut f, "add-ok").unwrap();
        assert_eq!(done.kind, AddKind::New);
        assert_eq!(done.end, "2026-12-22T00:00:00Z");
        assert_eq!(
            f.wrote(),
            [
                "ensure_jump_account",
                "write_roster",
                "write_ct",
                "write_jump",
                "hop_on"
            ]
        );
        assert!(f.hop);
        let jump = f.jump_text();
        assert!(jump.contains(&format!(
            "expiry-time=\"202612220000Z\",command=\"/usr/sbin/nologin\" {KEY_D}\n"
        )));
        assert!(jump.contains(&jump_line(KEY_A)));
        let ct = f.ct.clone().unwrap();
        assert!(ct.contains(&format!(
            "from=\"10.77.0.1\",restrict,pty,expiry-time=\"202612220000Z\" {KEY_D}"
        )));
        assert!(ct.contains(&ct_line(KEY_A)));
        assert!(f.roster.contains(FP_D));
        assert_eq!(
            f.logs,
            [format!(
                "{NOW} action=add site=site1 member=o1 fp={FP_D} ticket={SHEET} result=ok kind=new until=2026-12-22T00:00:00Z"
            )]
        );
        // the hop already on is not turned on again
        let mut on = Fake::new(&roster(false), &[], &[], true);
        run_add(&mut on, "add-hop-on").unwrap();
        assert!(!on.calls.iter().any(|c| c == "hop_on"));
    }

    /// afb95 N2 on 2263720e24: the site's jump account exists before `sshd -T -C user=` of it
    /// is read; without it the account's `sshd -T` prints defaults and every add would be
    /// refused.
    #[test]
    fn an_add_makes_the_jump_account_before_reading_its_sshd_settings() {
        let mut f = Fake::new(&roster(false), &[], &[], false);
        assert!(!f.accounts.iter().any(|a| a == "site1"));
        run_add(&mut f, "add-account").unwrap();
        assert!(f.accounts.iter().any(|a| a == "site1"));
    }

    /// Each host check refuses (2) with nothing written but the account; the same fake with
    /// the check passing adds (the test above).
    #[test]
    fn an_add_is_refused_before_writing_when_the_host_is_not_ready() {
        type Bend = fn(&mut Fake);
        let cases: [(&str, Bend); 9] = [
            ("not_cut_over", |f| f.dropin = None),
            ("jump_sshd_differ", |f| {
                f.dropin = Some("Match Group ez2jump\n".into())
            }),
            ("host_sshd_too_old", |f| f.v_host = "OpenSSH_9.0p1".into()),
            ("ct_sshd_too_old", |f| {
                f.v_ct = "OpenSSH_8.9p1 Ubuntu".into()
            }),
            ("user_ca_on", |f| {
                f.global_t = "trustedusercakeys /etc/ssh/ca.pub\n".into()
            }),
            ("jump_sshd_differ", |f| {
                f.other_t = jump_t().replace("permittty no", "permittty yes")
            }),
            ("legacy_lines", |f| {
                f.jump = Before::Was(format!("{KEY_B}\n").into_bytes())
            }),
            ("legacy_lines", |f| f.ct = Some(vec![KEY_B.to_owned()])),
            ("ct_not_running", |f| f.ct = None),
        ];
        for (i, (word, bend)) in cases.iter().enumerate() {
            let mut f = Fake::new(&roster(false), &[], &[], false);
            bend(&mut f);
            let r = run_add(&mut f, &format!("add-refused-{i}"));
            assert_eq!(r, Err(CmdBad::Refused((*word).to_owned())), "case {i}");
            assert_eq!(r.unwrap_err().exit_code(), 2);
            assert!(
                f.wrote().iter().all(|c| *c == "ensure_jump_account"),
                "case {i}: {:?}",
                f.calls
            );
            assert!(!f.hop);
            assert_eq!(
                f.logs,
                [format!(
                    "{NOW} action=add site=site1 member=o1 fp={FP_D} ticket={SHEET} result=refused:{word}"
                )]
            );
        }
    }

    /// What is stopped is not added again: the key or its member, at this tenant only. A list
    /// that cannot be read adds nothing. Nothing is written, not even the jump account.
    #[test]
    fn an_add_of_what_is_stopped_is_refused_before_anything_is_written() {
        let key = format!("7 sshkey t1/{FP_D} test\n");
        let member = "7 member t1/o1 test\n".to_owned();
        for (i, (rows, want)) in [
            (Some(key.clone()), CmdBad::Refused("key_stopped".into())),
            (
                Some(member.clone()),
                CmdBad::Refused("member_stopped".into()),
            ),
            (None, CmdBad::Unread("stopped_list".into())),
        ]
        .into_iter()
        .enumerate()
        {
            let mut f = Fake::new(&roster(false), &[], &[], false);
            f.stopped = rows;
            let got = run_add(&mut f, &format!("add-stopped-{i}"));
            assert_eq!(got, Err(want), "reason: stopped_added {i}");
            assert!(f.wrote().is_empty(), "reason: written {:?}", f.calls);
        }
        let mut f = Fake::new(&roster(false), &[], &[], false);
        f.stopped = Some(format!("{key}{member}").replace("t1/", "t2/"));
        let got = run_add(&mut f, "add-stopped-other");
        assert!(got.is_ok(), "reason: other_tenant_shut_out {got:?}");
    }

    /// A roster put back from before the stop has the key live again: adding another key to the
    /// site writes it into neither file. Its member stopped: the same.
    #[test]
    fn an_add_does_not_bring_a_stopped_key_of_an_old_roster_back() {
        for (i, rows) in [stopped_key("t1", KEY_A), "7 member t1/o1 test\n".to_owned()]
            .into_iter()
            .enumerate()
        {
            let stopped = Stopped::parse(format!("ez2-stopped-v1\n{rows}")).unwrap();
            let text = roster(false).to_string();
            let mut read = aib_cloud::roster::parse(&text, &["site1"]).unwrap();
            let lines = |r: &aib_cloud::roster::Roster| {
                let mut l = aib_cloud::roster::jump_lines(r, "site1", CT, NOW).unwrap();
                l.extend(aib_cloud::roster::ct_lines(r, "site1", NOW).unwrap());
                l.iter().filter(|l| l.contains(KEY_A)).count()
            };
            assert_eq!(lines(&read), 2, "the old roster lets it in");
            without_stopped(&mut read, "t2", &stopped);
            assert_eq!(lines(&read), 2, "reason: other_tenant_shut_out {i}");
            without_stopped(&mut read, "t1", &stopped);
            assert_eq!(lines(&read), 0, "reason: stopped_line_made {i}");
        }
        let mut f = Fake::new(&roster(false), &[], &[], false);
        f.stopped = Some(stopped_key("t1", KEY_A));
        run_add(&mut f, "add-old-roster").unwrap();
        assert!(f.jump_text().contains(KEY_D));
        assert!(
            !f.jump_text().contains(KEY_A),
            "reason: stopped_key_in_jump"
        );
        let ct = f.ct.clone().unwrap().concat();
        assert!(ct.contains(KEY_D) && !ct.contains(KEY_A), "reason: in_ct");
    }

    /// Nobody is let into a site whose login is not ready: not even the jump account is made.
    /// A key is still taken away there.
    #[test]
    fn a_site_whose_login_is_not_ready_takes_no_key_and_still_gives_them_up() {
        for (bad, word) in [
            (LoginBad::NotConfined, "site_user_not_confined"),
            (LoginBad::CtNotReady, "ct_login_not_ready"),
            (LoginBad::LimitOff, "login_limit_off"),
        ] {
            let r0 = roster(false);
            let mut f = Fake::new(&r0, &[jump_line(KEY_A)], &[ct_line(KEY_A)], true);
            f.login = Err(bad);
            let r = run_add(&mut f, &format!("add-login-{word}"));
            assert_eq!(r, Err(CmdBad::Refused(word.to_owned())));
            assert!(f.wrote().is_empty(), "{word}: {:?}", f.calls);
            assert_eq!(f.roster, serde_json::to_string_pretty(&r0).unwrap());
            run_remove(&mut f, &format!("rm-login-{word}"), FP_A).unwrap();
            assert!(!f.jump_text().contains(KEY_A), "{word}");
        }
    }

    /// A step that fails puts back what the steps before it wrote, last first: rolled back (4)
    /// when each reads back, stuck (7) when one does not.
    #[test]
    fn a_failed_add_puts_back_what_it_wrote_last_first() {
        let r0 = roster(false);
        let jump0 = [jump_line(KEY_A)];
        let ct0 = [ct_line(KEY_A)];
        // the jump file's temporary file is already there
        let mut f = Fake::new(&r0, &jump0, &ct0, false);
        f.fail = vec!["write_jump"];
        let r = run_add(&mut f, "add-back-jump");
        assert_eq!(r, Err(CmdBad::RolledBack("temp_exists".into())));
        assert_eq!(r.unwrap_err().exit_code(), 4);
        assert_eq!(
            f.wrote(),
            [
                "ensure_jump_account",
                "write_roster",
                "write_ct",
                "write_jump",
                "write_ct",
                "put_back_roster"
            ]
        );
        assert_eq!(f.ct.clone().unwrap(), ct0);
        assert_eq!(f.jump_text(), text_of(&jump0));
        assert_eq!(f.roster, serde_json::to_string_pretty(&r0).unwrap());
        assert!(!f.hop);
        // the hop does not come on: the jump file too goes back
        let mut h = Fake::new(&r0, &jump0, &ct0, false);
        h.fail = vec!["hop_on"];
        assert_eq!(
            run_add(&mut h, "add-back-hop"),
            Err(CmdBad::RolledBack("hop_failed".into()))
        );
        assert_eq!(h.jump_text(), text_of(&jump0));
        assert!(h.calls.iter().any(|c| c == "put_back_jump"));
        // nor off again, or on and not in force: never "as it was", never done
        for (fail, word) in [
            (vec!["hop_on", "hop_lost"], "hop_failed"),
            (vec!["hop_lost"], "hop_between"),
        ] {
            let mut h = Fake::new(&r0, &jump0, &ct0, false);
            h.fail = fail;
            let r = run_add(&mut h, "add-hop-lost");
            assert_eq!(r, Err(CmdBad::Stuck(word.into())), "reason: {word}");
        }
        // on in the record only: nothing is written
        let mut h = Fake::new(&r0, &jump0, &ct0, true);
        h.fail = vec!["hop_half"];
        let r = run_add(&mut h, "add-hop-half");
        assert_eq!(r, Err(refused("hop_between")), "reason: hop_half");
        assert_eq!(h.wrote(), ["ensure_jump_account"]);
        // the roster does not go back: stuck
        let mut s = Fake::new(&r0, &jump0, &ct0, false);
        s.fail = vec!["write_jump", "put_back_roster"];
        let r = run_add(&mut s, "add-stuck");
        assert_eq!(r, Err(CmdBad::Stuck("temp_exists".into())));
        assert_eq!(r.unwrap_err().exit_code(), 7);
        // no turn in the container: nothing is written
        let mut t = Fake::new(&r0, &jump0, &ct0, false);
        t.fail = vec!["claim_ct"];
        assert_eq!(
            run_add(&mut t, "add-no-turn"),
            Err(CmdBad::Unread("ct_keys".into()))
        );
        assert_eq!(t.wrote(), ["ensure_jump_account"]);
        // the container's file fails first: only the roster goes back
        let mut c = Fake::new(&r0, &jump0, &ct0, false);
        c.fail = vec!["write_ct"];
        assert_eq!(
            run_add(&mut c, "add-back-ct"),
            Err(CmdBad::RolledBack("readback_differs".into()))
        );
        assert_eq!(
            c.wrote(),
            [
                "ensure_jump_account",
                "write_roster",
                "write_ct",
                "put_back_roster"
            ]
        );
    }

    // ---------------------------------------------------------------- remove

    /// Roster revoked → the key's lines out of the jump file, then the container's → sessions
    /// ended → hop off once no key of the site is left; another key keeps the hop on.
    #[test]
    fn a_remove_revokes_narrows_disconnects_and_turns_the_hop_off_when_none_is_left() {
        let mut f = Fake::new(&roster(false), &[jump_line(KEY_A)], &[ct_line(KEY_A)], true);
        run_remove(&mut f, "rm-last", FP_A).unwrap();
        assert_eq!(
            f.wrote(),
            [
                "write_roster",
                "write_jump",
                "write_ct",
                "disconnect",
                "hop_off"
            ]
        );
        let r: Value = serde_json::from_str(&f.roster).unwrap();
        assert_eq!(r["members"][0]["keys"][0]["revoked"], json!(NOW));
        assert_eq!(f.jump_text(), "");
        assert_eq!(f.ct.clone().unwrap(), Vec::<String>::new());
        assert!(!f.hop);
        assert_eq!(
            f.logs,
            [format!(
                "{NOW} action=remove site=site1 member=o1 fp={FP_A} ticket=- result=ok legacy_lines=0 ct_skipped=0"
            )]
        );
        // key B of a1 is still live: B's lines stay and the hop stays on
        let two = roster(true);
        let mut g = Fake::new(
            &two,
            &[jump_line(KEY_A), jump_line(KEY_B)],
            &[ct_line(KEY_A), ct_line(KEY_B)],
            true,
        );
        assert_eq!(
            run_remove(&mut g, "rm-one", FP_A),
            Ok(Removed {
                ..Removed::default()
            })
        );
        assert_eq!(g.jump_text(), text_of(&[jump_line(KEY_B)]));
        assert_eq!(g.ct.clone().unwrap(), [ct_line(KEY_B)]);
        assert!(g.hop);
        assert!(!g.calls.iter().any(|c| c == "hop_off"));
    }

    /// A person let into the site by ssh: an owner's add writes their line again along with the
    /// others' (not while they are held or paused), an owner's remove takes their key out of both files and
    /// ends the sessions, and the owner's own key stays.
    #[test]
    fn an_ssh_user_stays_through_an_add_and_goes_by_a_remove() {
        let with = |held: Value, paused: Value| {
            let mut r = roster(true);
            let u = &mut r["members"][1];
            u["identity_id"] = json!("u-00000000000000aa");
            u["roles"] = json!(["ssh"]);
            u["sponsor"] = json!("c-0123456789abcdef");
            u["held"] = held;
            u["paused"] = paused;
            r
        };
        let (no, since) = (Value::Null, json!("2026-12-09T00:00:00Z"));
        for (name, r, there) in [
            ("in", with(no.clone(), no.clone()), true),
            ("held", with(since.clone(), no.clone()), false),
            ("paused", with(no.clone(), since.clone()), false),
            ("both", with(since.clone(), since.clone()), false),
        ] {
            let mut f = Fake::new(&r, &[jump_line(KEY_A)], &[ct_line(KEY_A)], true);
            run_add(&mut f, &format!("ssh-user-{name}")).unwrap();
            let ct = f.ct.clone().unwrap();
            assert_eq!(
                (
                    f.jump_text().contains(&jump_line(KEY_B)),
                    ct.contains(&ct_line(KEY_B))
                ),
                (there, there),
                "reason: {name}"
            );
            assert!(f.jump_text().contains(&jump_line(KEY_A)));
            let after: Value = serde_json::from_str(&f.roster).unwrap();
            assert_eq!(
                after["members"][1], r["members"][1],
                "reason: add_kept_{name}"
            );
            // the owner's own key removed: the person stays as they were, and in or out as before
            let own = if there {
                vec![KEY_A, KEY_B]
            } else {
                vec![KEY_A]
            };
            let (j, c): (Vec<_>, Vec<_>) = own.iter().map(|k| (jump_line(k), ct_line(k))).unzip();
            let mut f = Fake::new(&r, &j, &c, true);
            run_remove(&mut f, &format!("ssh-user-own-{name}"), FP_A).unwrap();
            let after: Value = serde_json::from_str(&f.roster).unwrap();
            assert_eq!(
                after["members"][1], r["members"][1],
                "reason: remove_kept_{name}"
            );
            assert_eq!(
                f.jump_text().contains(&jump_line(KEY_B)),
                there,
                "reason: own_{name}"
            );
        }
        let mut f = Fake::new(
            &with(no.clone(), no),
            &[jump_line(KEY_A), jump_line(KEY_B)],
            &[ct_line(KEY_A), ct_line(KEY_B)],
            true,
        );
        run_remove(&mut f, "ssh-user-rm", FP_B).unwrap();
        let r: Value = serde_json::from_str(&f.roster).unwrap();
        assert_eq!(r["members"][1]["keys"][0]["revoked"], json!(NOW));
        assert_eq!(f.jump_text(), text_of(&[jump_line(KEY_A)]));
        assert_eq!(f.ct.clone().unwrap(), [ct_line(KEY_A)]);
        assert!(f.hop && f.calls.iter().any(|c| c.starts_with("disconnect")));
    }

    /// Lines the tool did not write: one holding the removed key goes all the same; the others
    /// stay, are counted, and do not stop the remove.
    #[test]
    fn a_remove_takes_the_key_from_hand_made_lines_and_counts_the_others() {
        let hand_a = format!("no-pty {KEY_A}");
        let hand_b = format!("{KEY_B} someone@laptop");
        let mut f = Fake::new(
            &roster(false),
            &[jump_line(KEY_A), hand_a.clone(), hand_b.clone()],
            &[ct_line(KEY_A), hand_b.clone()],
            true,
        );
        assert_eq!(
            run_remove(&mut f, "rm-legacy", FP_A),
            Ok(Removed {
                legacy_lines: 2,
                ..Removed::default()
            })
        );
        assert_eq!(f.jump_text(), text_of(std::slice::from_ref(&hand_b)));
        assert_eq!(f.ct.clone().unwrap(), [hand_b]);
        assert!(!f.hop);
    }

    /// afb95 L1 on 9d522cf7a8: a jump file that cannot be written (its temporary file already
    /// there) does not stop the rest: sessions ended, hop off, and the command ends stuck (7),
    /// never done. The same for sessions that do not end and a roster that cannot be written.
    #[test]
    fn a_remove_that_cannot_write_the_jump_file_still_disconnects_and_turns_the_hop_off() {
        for (i, (fail, word)) in [
            ("write_jump", "jump_keys"),
            ("disconnect", "disconnect_failed"),
            ("write_roster", "roster_write"),
            ("claim_ct", "ct_keys"),
        ]
        .iter()
        .enumerate()
        {
            let mut f = Fake::new(&roster(false), &[jump_line(KEY_A)], &[ct_line(KEY_A)], true);
            f.fail = vec![*fail];
            let r = run_remove(&mut f, &format!("rm-l1-{i}"), FP_A);
            assert_eq!(r, Err(CmdBad::Stuck((*word).to_owned())), "case {i}");
            assert_eq!(r.unwrap_err().exit_code(), 7);
            assert!(f.calls.iter().any(|c| c == "disconnect"), "case {i}");
            assert!(!f.hop, "case {i}");
            // afb95 N3 on bc543f24ed: the steps after the failed one really ran
            if *fail == "claim_ct" {
                // no turn: the container's file is not written at all
                assert_eq!(f.ct.clone().unwrap(), [ct_line(KEY_A)]);
            } else {
                assert_eq!(f.ct.clone().unwrap(), Vec::<String>::new(), "case {i}");
            }
            if *fail != "write_jump" {
                assert_eq!(f.jump_text(), "", "case {i}");
            }
            assert_eq!(
                f.logs,
                [format!(
                    "{NOW} action=remove site=site1 member=o1 fp={FP_A} ticket=- result=stuck:{word}"
                )]
            );
        }
        // afb95 L1 on bc543f24ed: another key still live, but the jump file could not drop the
        // removed one: the hop goes off all the same
        let mut g = Fake::new(
            &roster(true),
            &[jump_line(KEY_A), jump_line(KEY_B)],
            &[ct_line(KEY_A), ct_line(KEY_B)],
            true,
        );
        g.fail = vec!["write_jump"];
        assert_eq!(
            run_remove(&mut g, "rm-l1-live", FP_A),
            Err(CmdBad::Stuck("jump_keys".into()))
        );
        assert!(!g.hop);
        assert_eq!(g.ct.clone().unwrap(), [ct_line(KEY_B)]);
    }

    /// 5b560 12-10 on afb95 M1 of bc543f24ed: a key that opens two sites, removed at one, is
    /// taken out of both sites' files, both sites' sessions end, and each site's hop is
    /// judged on its own keys.
    #[test]
    fn a_remove_takes_the_key_from_every_site_it_opens() {
        let mut r = roster(true);
        r["members"][0]["keys"][0]["sites"] = json!(["site1", "site2"]);
        let j2 = |k: &str| jump_line(k).replace(CT, "10.77.0.13");
        let mut f = Fake::new(&r, &[jump_line(KEY_A)], &[ct_line(KEY_A)], true)
            .with_site2(&[j2(KEY_A)], &[ct_line(KEY_A)]);
        assert_eq!(
            run_remove(&mut f, "rm-two", FP_A),
            Ok(Removed {
                ..Removed::default()
            })
        );
        assert_eq!(f.jump_text(), "");
        assert_eq!(f.other("site2").jump, Before::Was(Vec::new()));
        assert_eq!(f.other("site2").ct, Some(Vec::new()));
        assert!(f.calls.iter().any(|c| c == "disconnect@site2"));
        // site2 has no live key left: its hop goes off; site1 still has a1's key B
        assert!(!f.other("site2").hop);
        assert!(f.hop);
    }

    /// aeb5c M1 on 53e8aeca1d: another site the key opens whose record names another tenant:
    /// its jump file is still narrowed (only taking away), but its container, sessions and hop
    /// are not this roster's to judge; the command ends stuck on `site_record`.
    #[test]
    fn a_remove_leaves_a_site_of_another_tenant_to_a_person() {
        let mut r = roster(false);
        r["members"][0]["keys"][0]["sites"] = json!(["site1", "site2"]);
        let j2 = |k: &str| jump_line(k).replace(CT, "10.77.0.13");
        let mut f = Fake::new(&r, &[jump_line(KEY_A)], &[ct_line(KEY_A)], true)
            .with_site2(&[j2(KEY_A)], &[ct_line(KEY_A)]);
        f.others.get_mut("site2").unwrap().site.tenant = "t2".into();
        assert_eq!(
            run_remove(&mut f, "rm-other-tenant", FP_A),
            Err(CmdBad::Stuck("site_record".into()))
        );
        // site2: the jump file narrowed, the rest untouched
        assert_eq!(f.other("site2").jump, Before::Was(Vec::new()));
        assert_eq!(f.other("site2").ct, Some(vec![ct_line(KEY_A)]));
        assert!(f.other("site2").hop);
        assert!(!f
            .calls
            .iter()
            .any(|c| c.ends_with("@site2") && c != "write_jump@site2"));
        // site1 done as ever
        assert_eq!(f.jump_text(), "");
        assert!(!f.hop);
    }

    /// afb95 N2 on bc543f24ed: a stopped container is skipped (the jump file already shuts the
    /// key out), not failed, and said in the result.
    #[test]
    fn a_remove_says_when_a_container_was_not_running() {
        let mut f = Fake::new(&roster(false), &[jump_line(KEY_A)], &[], true);
        f.ct = None;
        assert_eq!(
            run_remove(&mut f, "rm-stopped", FP_A),
            Ok(Removed {
                ct_skipped: 1,
                ..Removed::default()
            })
        );
        assert_eq!(f.jump_text(), "");
        assert!(f.logs[0].ends_with("result=ok legacy_lines=0 ct_skipped=1"));
    }

    /// afb95 L3 on bc543f24ed: a log line is one line in the r1 §8 shape; a word from the
    /// command line that is not in its shape is written as `-`.
    #[test]
    fn a_log_line_writes_only_words_in_their_shape() {
        let mut f = Fake::new(&roster(false), &[jump_line(KEY_A)], &[ct_line(KEY_A)], true);
        let d = scratch("rm-log");
        let r = locked(&d, |h| {
            remove(
                &mut f,
                h,
                "site1",
                FP_A,
                "o1\nremove site1 SHA256:x ok",
                NOW,
            )
        });
        assert_eq!(r, Err(CmdBad::Refused("member_unknown".into())));
        assert_eq!(
            f.logs,
            [format!(
                "{NOW} action=remove site=site1 member=- fp={FP_A} ticket=- result=refused:member_unknown"
            )]
        );
        assert_eq!(
            log_line(NOW, "add", "Site 1", "o1", "SHA256:short", "R-0", "ok"),
            format!("{NOW} action=add site=- member=o1 fp=- ticket=- result=ok")
        );
        assert_eq!(
            log_line(
                NOW,
                "add",
                "site1",
                "o1",
                FP_A,
                "R-0123456789abcdef",
                "a\tb"
            ),
            format!(
                "{NOW} action=add site=site1 member=o1 fp={FP_A} ticket=R-0123456789abcdef result=-"
            )
        );
    }

    /// A refusal from the plan (a key the roster does not hold) writes nothing.
    #[test]
    fn a_remove_of_an_unknown_key_writes_nothing() {
        let mut f = Fake::new(&roster(false), &[jump_line(KEY_A)], &[ct_line(KEY_A)], true);
        let r = run_remove(&mut f, "rm-unknown", FP_D);
        assert_eq!(r, Err(CmdBad::Refused("fp_unknown".into())));
        assert!(f.wrote().is_empty());
        assert!(f.hop);
    }

    #[test]
    fn a_command_that_stops_names_its_exit_code() {
        assert_eq!(CmdBad::Refused("x".into()).exit_code(), 2);
        assert_eq!(CmdBad::Unread("x".into()).exit_code(), 3);
        assert_eq!(CmdBad::RolledBack("x".into()).exit_code(), 4);
        assert_eq!(CmdBad::Stuck("x".into()).exit_code(), 7);
        assert_eq!(CmdBad::Unread("x".into()).word(), "unread:x");
    }

    // ------------------------------------------------------------- the command line

    fn words(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_owned()).collect()
    }

    /// The words of add and remove; each refusal before anything is read.
    #[test]
    fn the_command_line_takes_only_its_own_words() {
        let add = [
            "add",
            "site1",
            "--member",
            "o1",
            "--key-file",
            "-",
            "--until",
            "202612220000Z",
            "--ticket",
            SHEET,
            "--expect-fp",
            FP_D,
        ];
        assert_eq!(
            parse_args(&words(&add)),
            Ok(Asked::Add {
                code: "site1".into(),
                member: "o1".into(),
                key_file: "-".into(),
                days: None,
                until: Some("202612220000Z".into()),
                ticket: SHEET.into(),
                expect_fp: FP_D.into(),
            })
        );
        let without = |name: &str| {
            let i = add.iter().position(|w| *w == name).unwrap();
            let mut v = add.to_vec();
            v.drain(i..i + 2);
            parse_args(&words(&v))
        };
        assert_eq!(without("--ticket"), Err("ticket_missing"));
        assert_eq!(without("--expect-fp"), Err("expect_fp_missing"));
        assert_eq!(without("--member"), Err("bad_args"));
        let with = |extra: &[&str]| {
            let mut v = add.to_vec();
            v.extend_from_slice(extra);
            parse_args(&words(&v))
        };
        assert_eq!(with(&["--by", "o1"]), Err("bad_args"));
        assert_eq!(with(&["--member", "a1"]), Err("bad_args"));
        assert_eq!(with(&["stray"]), Err("bad_args"));
        assert_eq!(with(&["--days"]), Err("bad_args"));
        assert_eq!(with(&["--days", "x"]), Err("days_range"));
        let mut bad_site = add.to_vec();
        bad_site[1] = "Site 1";
        assert_eq!(parse_args(&words(&bad_site)), Err("bad_site"));
        assert_eq!(
            parse_args(&words(&["remove", "site1", FP_A, "--by", "o1"])),
            Ok(Asked::Remove {
                code: "site1".into(),
                fp: FP_A.into(),
                by: "o1".into(),
            })
        );
        assert_eq!(
            parse_args(&words(&["remove", "site1", FP_A, FP_B, "--by", "o1"])),
            Err("bad_args")
        );
        assert_eq!(
            parse_args(&words(&["settle", "site1", OP_CUT])),
            Ok(Asked::Settle {
                code: "site1".into(),
                op: OP_CUT.into(),
            })
        );
        for bad in [
            vec!["settle", "site1"],
            vec!["settle", "site1", "../x"],
            vec!["settle", "site1", OP_CUT, OP_CUT],
            vec!["settle", "site1", OP_CUT, "--by", "o1"],
        ] {
            assert_eq!(parse_args(&words(&bad)), Err("bad_args"), "{bad:?}");
        }
        assert_eq!(
            parse_args(&words(&[
                "remove", "site1", FP_A, "--by", "o1", "--member", "o1"
            ])),
            Err("bad_args")
        );
        assert_eq!(parse_args(&words(&["list", "site1"])), Err("bad_args"));
        assert_eq!(parse_args(&words(&[])), Err("bad_args"));
    }

    /// A `.pub` file: one line, its comment dropped, the key encoded again; a private key is
    /// refused without a word of it.
    #[test]
    fn a_key_file_holds_one_public_key() {
        let k = key_of_file(&format!("{KEY_D} me@laptop\n")).unwrap();
        assert_eq!(k.line, KEY_D);
        assert_eq!(key_of_file(&format!("{KEY_D}\r\n")).unwrap().line, KEY_D);
        assert!(key_of_file(&format!("{KEY_D}\n{KEY_A}\n")).is_err());
        for private in [
            "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAA\n",
            "PuTTY-User-Key-File-3: ssh-ed25519\n",
            "b3BlbnNzaC1rZXktdjEAAAAABG5vbmU",
        ] {
            assert_eq!(key_of_file(private).err(), Some("private_key_refused"));
        }
    }

    fn env_run(f: &mut Fake, name: &str, asked: &Asked, req: Option<Value>) -> (u8, String) {
        let key = format!("{KEY_D} me@laptop\n");
        let read_key = move |p: &str| {
            if p == "-" {
                Ok(key.clone())
            } else {
                Err("key_file_unread")
            }
        };
        let request =
            move |t: &str, id: &str| req.clone().filter(|_| t == "t1" && id.starts_with("R-"));
        let env = Env {
            now: NOW,
            internal: Some(&["t1"]),
            read_key: &read_key,
            request: &request,
            took: None,
        };
        let d = scratch(name);
        locked(&d, |h| run(f, h, asked, &env))
    }

    /// The key file is read before the host lock and in time: a stdin left open is
    /// `key_file_slow`, a folder or a device is `key_file_not_regular`; without the internal
    /// tenants' file a signed sheet's ticket is `unread:internal_tenants`, nothing written
    /// (afb95 #1012 L1, N1, N3).
    #[test]
    fn the_key_is_read_in_time_from_a_regular_file_and_a_sheet_needs_the_internal_list() {
        let (open, _writer) = std::os::unix::net::UnixStream::pair().unwrap();
        assert_eq!(read_within(open, 64, 1), Err("key_file_slow"));
        assert_eq!(
            read_within(std::io::Cursor::new(b"ssh-ed25519 AAAA\n".to_vec()), 64, 1).as_deref(),
            Ok("ssh-ed25519 AAAA\n")
        );
        let d = scratch("cli-keyfile");
        assert_eq!(
            read_key_file(d.to_str().unwrap()),
            Err("key_file_not_regular")
        );
        assert_eq!(read_key_file("/dev/null"), Err("key_file_not_regular"));
        let pubf = d.join("k.pub");
        std::fs::write(&pubf, format!("{KEY_D} me\n")).unwrap();
        assert_eq!(
            read_key_file(pubf.to_str().unwrap()),
            Ok(format!("{KEY_D} me\n"))
        );
        // no internal tenants' file: a sheet is unread, a request still goes
        let key = format!("{KEY_D}\n");
        let read_key = move |_: &str| Ok(key.clone());
        let request = |_: &str, _: &str| None;
        let env = Env {
            now: NOW,
            internal: None,
            read_key: &read_key,
            request: &request,
            took: None,
        };
        let fp = crate::gate::fingerprint(&key_d().blob);
        let mut f = Fake::new(&roster(false), &[], &[], false);
        let out = locked(&d, |h| run(&mut f, h, &asked_add(SHEET, &fp), &env));
        assert_eq!(out, (3, "unread:internal_tenants".to_owned()));
        assert!(!f.calls.iter().any(|c| c == "write_roster"));
        let mut g = Fake::new(&roster(false), &[], &[], false);
        let out = locked(&scratch("cli-keyfile-r"), |h| {
            run(&mut g, h, &asked_add("R-0123456789abcdef", &fp), &env)
        });
        assert_eq!(out, (2, "refused:ticket_unknown".to_owned()));
    }

    fn asked_add(ticket: &str, expect_fp: &str) -> Asked {
        Asked::Add {
            code: "site1".into(),
            member: "o1".into(),
            key_file: "-".into(),
            days: None,
            until: Some("202612220000Z".into()),
            ticket: ticket.into(),
            expect_fp: expect_fp.into(),
        }
    }

    /// add takes the fingerprint on the host from the key it read, never from `--expect-fp`;
    /// a request ticket is read for the site's tenant; the answer is one line of JSON.
    #[test]
    fn the_command_line_adds_with_the_hosts_own_fingerprint() {
        let fp = crate::gate::fingerprint(&key_d().blob);
        let mut f = Fake::new(&roster(false), &[], &[], false);
        let (rc, out) = env_run(&mut f, "cli-add", &asked_add(SHEET, &fp), None);
        assert_eq!(rc, 0, "{out}");
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(
            v,
            json!({"done": true, "kind": "new", "until": "2026-12-22T00:00:00Z", "fingerprint": fp})
        );
        assert!(f.roster.contains(&fp));
        // the --expect-fp of another key: refused, nothing written
        let mut g = Fake::new(&roster(false), &[], &[], false);
        assert_eq!(
            env_run(&mut g, "cli-add-fp", &asked_add(SHEET, FP_D), None),
            (2, "refused:expect_fp_mismatch".to_owned())
        );
        assert!(!g.calls.iter().any(|c| c == "write_roster"));
        // a request: read for tenant t1; none there ⇒ ticket_unknown
        let id = "R-0123456789abcdef";
        let req = json!({"id": id, "tenant": "t1", "site": "site1", "member": "o1",
            "public_key": KEY_D, "fingerprint": fp, "confirmed_at": NOW, "used_at": null});
        let mut r = Fake::new(&roster(false), &[], &[], false);
        assert_eq!(
            env_run(&mut r, "cli-add-req", &asked_add(id, &fp), Some(req)).0,
            0
        );
        let mut n = Fake::new(&roster(false), &[], &[], false);
        assert_eq!(
            env_run(&mut n, "cli-add-noreq", &asked_add(id, &fp), None),
            (2, "refused:ticket_unknown".to_owned())
        );
        let mut s = Fake::new(&roster(false), &[], &[], false);
        assert_eq!(
            env_run(&mut s, "cli-add-shape", &asked_add("R-1", &fp), None),
            (2, "refused:ticket_shape".to_owned())
        );
    }

    /// A host lock under `d` with a fake `/proc` entry for each pid.
    pub(crate) fn lock_paths(d: &Path, pids: &[u32]) -> LockPaths {
        let p = LockPaths {
            lock: d.join("host.lock"),
            proc_root: d.join("proc"),
            boot_id: d.join("boot_id"),
        };
        fs::write(&p.boot_id, format!("{BOOT}\n")).unwrap();
        for pid in pids {
            let pd = p.proc_root.join(pid.to_string());
            fs::create_dir_all(&pd).unwrap();
            let mut stat = format!("{pid} (aib-cloud-host) S");
            for _ in 0..18 {
                stat.push_str(" 0");
            }
            stat.push_str(" 77 0 0\n");
            fs::write(pd.join("stat"), stat).unwrap();
        }
        p
    }

    /// The whole command on a scratch host: the key file is read while the host lock is free;
    /// an add refuses a busy lock at once, a remove waits it out (and gives up after
    /// REMOVE_LOCK_TRIES waits); a holder cut off is unread, not waited for (afb95 / aeb5c
    /// #1012: the integration test with the wiring).
    #[test]
    fn the_command_reads_the_key_off_the_lock_and_a_remove_waits_for_a_busy_one() {
        const ME: &str = "20261210T083015Z-5a5b5c5d";
        const OTHER: &str = "20261210T083000Z-01020304";
        let d = scratch("cli-lock");
        let p = lock_paths(&d, &[4321, 5555, 6666]);
        let fp = crate::gate::fingerprint(&key_d().blob);
        let seen = std::cell::Cell::new(None);
        let lock_file = p.lock.clone();
        let read_key = |_: &str| -> Result<String, &'static str> {
            seen.set(Some(lock_file.exists()));
            Ok(format!("{KEY_D}\n"))
        };
        let waits = std::cell::Cell::new(0u32);
        let count = || waits.set(waits.get() + 1);
        macro_rules! mk {
            ($wait:expr) => {
                Place {
                    lock: &p,
                    op: ME,
                    pid: 4321,
                    internal: Some(vec!["t1".to_owned()]),
                    requests: &d,
                    read_key: &read_key,
                    wait: $wait,
                }
            };
        }
        // free: the key is read with no lock file, the add is done, the lock given back
        let mut f = Fake::new(&roster(false), &[], &[], false);
        let said = cmd_in(&asked_add(SHEET, &fp), &mut f, &mk!(&count));
        assert_eq!(said.rc, 0, "reason: key_not_read_before_the_lock {said:?}");
        assert_eq!(seen.get(), Some(false), "reason: key_read_under_the_lock");
        assert!(f.calls.iter().any(|c| c == "write_roster"));
        assert!(
            f.unheld.is_empty(),
            "reason: signals_not_held {:?}",
            f.unheld
        );
        assert!(!p.lock.exists());
        // another live operation holds it: an add does not wait
        crate::opstore::acquire_with(&p, OTHER, 5555, crate::opstore::TakeOver::Never).unwrap();
        let mut g = Fake::new(&roster(false), &[], &[], false);
        assert_eq!(
            cmd_in(&asked_add(SHEET, &fp), &mut g, &mk!(&count)).err,
            "refused:busy",
            "reason: busy_add_not_refused"
        );
        assert_eq!(waits.get(), 0, "reason: add_waited");
        assert!(!g.calls.iter().any(|c| c == "write_roster"));
        // a remove waits; the holder lets go on the third wait
        let rm = Asked::Remove {
            code: "site1".into(),
            fp: FP_A.into(),
            by: "o1".into(),
        };
        let held_waiting = std::cell::Cell::new(0);
        let let_go = || {
            count();
            held_waiting.set(held_waiting.get() + signals_held());
            if waits.get() == 3 {
                crate::opstore::release(&p, OTHER, 5555).unwrap();
            }
        };
        let mut h = Fake::new(&roster(false), &[jump_line(KEY_A)], &[ct_line(KEY_A)], true);
        let said = cmd_in(&rm, &mut h, &mk!(&let_go));
        assert_eq!(said.rc, 0, "reason: remove_did_not_wait {said:?}");
        assert_eq!(waits.get(), 3);
        assert_eq!(held_waiting.get(), 0, "reason: signals_held_while_waiting");
        assert!(
            h.unheld.is_empty(),
            "reason: signals_not_held {:?}",
            h.unheld
        );
        // a holder that never lets go: busy after every wait
        waits.set(0);
        crate::opstore::acquire_with(&p, OTHER, 5555, crate::opstore::TakeOver::Never).unwrap();
        let mut i = Fake::new(&roster(false), &[jump_line(KEY_A)], &[ct_line(KEY_A)], true);
        assert_eq!(cmd_in(&rm, &mut i, &mk!(&count)).err, "refused:busy");
        assert_eq!(waits.get(), REMOVE_LOCK_TRIES);
        assert!(!i.calls.iter().any(|c| c == "write_roster"));
        crate::opstore::release(&p, OTHER, 5555).unwrap();
        // a holder cut off (its process gone): unread at once, nothing waited for
        waits.set(0);
        crate::opstore::acquire_with(&p, OTHER, 6666, crate::opstore::TakeOver::Never).unwrap();
        fs::remove_dir_all(p.proc_root.join("6666")).unwrap();
        let mut j = Fake::new(&roster(false), &[jump_line(KEY_A)], &[ct_line(KEY_A)], true);
        assert_eq!(
            cmd_in(&rm, &mut j, &mk!(&count)),
            Said {
                rc: 3,
                out: String::new(),
                err: "unread:lock_cut_off".to_owned()
            },
            "reason: cut_off_not_unread"
        );
        assert_eq!(waits.get(), 0, "reason: a_cut_off_holder_was_waited_for");
        // a key file not read in time: said without asking for the lock, held here by another
        let slow = |_: &str| -> Result<String, &'static str> { Err("key_file_slow") };
        let at = Place {
            read_key: &slow,
            ..mk!(&count)
        };
        let mut k = Fake::new(&roster(false), &[], &[], false);
        assert_eq!(
            cmd_in(&asked_add(SHEET, &fp), &mut k, &at).err,
            "unread:key_file_slow",
            "reason: the_lock_was_asked_for"
        );
    }

    /// remove answers its counts as JSON; a stuck remove gives 7 and its word.
    #[test]
    fn the_command_line_removes_and_says_how_it_ended() {
        let rm = Asked::Remove {
            code: "site1".into(),
            fp: FP_A.into(),
            by: "o1".into(),
        };
        let mut f = Fake::new(&roster(false), &[jump_line(KEY_A)], &[ct_line(KEY_A)], true);
        let (rc, out) = env_run(&mut f, "cli-rm", &rm, None);
        assert_eq!(rc, 0);
        assert_eq!(
            serde_json::from_str::<Value>(&out).unwrap(),
            json!({"done": true, "legacy_lines": 0, "ct_skipped": 0})
        );
        let mut g = Fake::new(&roster(false), &[jump_line(KEY_A)], &[ct_line(KEY_A)], true);
        g.fail = vec!["disconnect"];
        assert_eq!(
            env_run(&mut g, "cli-rm-stuck", &rm, None),
            (7, "stuck:disconnect_failed".to_owned())
        );
    }

    /// The command's clock is its operation id's; our own tenants one a line, codes only; a
    /// key file over its cap is refused, not cut.
    #[test]
    fn the_command_reads_its_clock_tenants_and_files_in_their_shape() {
        assert_eq!(
            time_of_op("20261210T083015Z-5a5b5c5d").as_deref(),
            Some("2026-12-10T08:30:15Z")
        );
        assert_eq!(time_of_op("2026121T083015Z-5a5b5c5d"), None);
        assert_eq!(time_of_op("20261210 083015Z-5a5b5c5d"), None);
        assert_eq!(time_of_op(""), None);
        assert_eq!(
            internal_of("t1\n  ez2-own \nBad Tenant\n\n../x\n"),
            ["t1", "ez2-own"]
        );
        assert_eq!(
            read_capped(
                "x".repeat(KEY_FILE_READ_MAX).as_bytes(),
                KEY_FILE_READ_MAX as u64
            )
            .map(|s| s.len()),
            Ok(KEY_FILE_READ_MAX)
        );
        assert_eq!(
            read_capped(
                "x".repeat(KEY_FILE_READ_MAX + 1).as_bytes(),
                KEY_FILE_READ_MAX as u64
            ),
            Err("key_file_too_big")
        );
    }

    // ------------------------------------------- operations not finished (pv21 §5c, §5d)

    const OP_CUT: &str = "20261210T080000Z-00000001";
    const OP_2: &str = "20261210T083015Z-00000002";
    const OP_3: &str = "20261210T083016Z-00000003";
    const OP_4: &str = "20261210T083017Z-00000004";

    /// The whole command as operation `op`, a process of its own: `None` when it was killed
    /// ([`Fake::cut`]), its process gone then.
    fn go(d: &Path, f: &mut Fake, op: &str, asked: &Asked) -> Option<Said> {
        let pid: u32 = 7000 + u32::from(op.as_bytes()[24] - b'0');
        let p = lock_paths(d, &[pid]);
        let read_key = |_: &str| -> Result<String, &'static str> { Ok(format!("{KEY_D}\n")) };
        let at = Place {
            lock: &p,
            op,
            pid,
            internal: Some(vec!["t1".to_owned()]),
            requests: d,
            read_key: &read_key,
            wait: &|| {},
        };
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cmd_in(asked, f, &at)));
        f.cut = None;
        fs::remove_dir_all(p.proc_root.join(pid.to_string())).unwrap();
        r.ok()
    }

    fn fp_d() -> String {
        crate::gate::fingerprint(&key_d().blob)
    }

    fn add_d() -> Asked {
        asked_add(SHEET, &fp_d())
    }

    fn rm(fp: &str, by: &str) -> Asked {
        Asked::Remove {
            code: "site1".into(),
            fp: fp.into(),
            by: by.into(),
        }
    }

    fn settle_of(op: &str) -> Asked {
        Asked::Settle {
            code: "site1".into(),
            op: op.into(),
        }
    }

    fn word(s: Option<Said>) -> String {
        let s = s.unwrap();
        if s.rc == 0 {
            s.out
        } else {
            s.err
        }
    }

    fn book(d: &Path) -> Book {
        Book::beside(&d.join("host.lock"))
    }

    /// The operations of t1 with a record.
    fn open_ops(d: &Path) -> Vec<String> {
        book(d)
            .of_tenant("t1")
            .unwrap()
            .into_iter()
            .map(|o| o.unwrap().op)
            .collect()
    }

    fn held_a() -> Fake {
        Fake::new(&roster(false), &[jump_line(KEY_A)], &[ct_line(KEY_A)], true)
    }

    fn holds(f: &Fake, key: &str) -> (bool, bool, bool) {
        let ct = f.ct.clone().unwrap();
        (
            f.roster.contains(key),
            f.jump_text().contains(key),
            ct.iter().any(|l| l.contains(key)),
        )
    }

    /// The record is there before the first change and until the last; done or put back, it is
    /// gone; stuck, it stays and the next add is refused with nothing written.
    #[test]
    fn a_record_is_there_from_before_the_first_change_until_the_end() {
        use std::os::unix::fs::PermissionsExt as _;
        let d = scratch("rec");
        let mut f = Fake::new(
            &roster(false),
            &[jump_line(KEY_A)],
            &[ct_line(KEY_A)],
            false,
        );
        assert_eq!(go(&d, &mut f, OP_CUT, &add_d()).unwrap().rc, 0);
        assert_eq!(
            f.unrecorded,
            Vec::<String>::new(),
            "reason: changed_without_a_record"
        );
        assert_eq!(
            open_ops(&d),
            Vec::<String>::new(),
            "reason: done_record_kept"
        );
        assert_eq!(go(&d, &mut f, OP_2, &rm(FP_A, "o1")).unwrap().rc, 0);
        assert_eq!(
            f.unrecorded,
            Vec::<String>::new(),
            "reason: changed_without_a_record"
        );
        assert_eq!(open_ops(&d), Vec::<String>::new());
        // put back as it was: the record goes too
        let mut b = held_a();
        b.fail = vec!["write_jump"];
        assert_eq!(go(&d, &mut b, OP_3, &add_d()).unwrap().rc, 4);
        assert_eq!(b.unrecorded, Vec::<String>::new());
        assert_eq!(open_ops(&d), Vec::<String>::new());
        // stuck: it stays; only root may read it
        let mut s = held_a();
        s.fail = vec!["write_jump", "put_back_roster"];
        assert_eq!(go(&d, &mut s, OP_3, &add_d()).unwrap().rc, 7);
        assert_eq!(open_ops(&d), [OP_3]);
        let mode = |p: PathBuf| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let dir = d.join("ssh-key-open/t1");
        assert_eq!(mode(d.join("ssh-key-open")), 0o700);
        assert_eq!(mode(dir.clone()), 0o700);
        assert_eq!(mode(dir.join(format!("{OP_3}.json"))), 0o600);
        s.fail.clear();
        s.calls.clear();
        assert_eq!(word(go(&d, &mut s, OP_4, &add_d())), "refused:unfinished");
        assert_eq!(s.calls, Vec::<String>::new());
    }

    /// Done, but the record could not be removed: 7, and the word says it was done.
    #[test]
    fn an_add_done_whose_record_cannot_go_says_so() {
        let d = scratch("rec-kept");
        let mut f = Fake::new(&roster(false), &[], &[], false);
        f.fail = vec!["record_lost"];
        let said = go(&d, &mut f, OP_CUT, &add_d()).unwrap();
        assert_eq!((said.rc, said.err.as_str()), (7, "stuck:done_record_kept"));
        assert_eq!(holds(&f, KEY_D), (true, true, true));
    }

    /// add D killed after the roster: the next add does not take the lock over; remove A does,
    /// and D stays out of both files; the lock gone, add is still refused; D's half is closed by
    /// removing D.
    #[test]
    fn an_add_killed_half_way_never_comes_into_force_by_the_next_command() {
        let d = scratch("cut-add");
        let mut f = held_a();
        f.cut = Some("write_ct");
        assert_eq!(go(&d, &mut f, OP_CUT, &add_d()), None);
        assert_eq!(holds(&f, KEY_D), (true, false, false));
        let lock = fs::read_to_string(d.join("host.lock")).unwrap();
        assert!(lock.contains("ssh-key") && lock.contains(OP_CUT));
        let said = go(&d, &mut f, OP_2, &add_d()).unwrap();
        assert_eq!((said.rc, said.err.as_str()), (3, "unread:lock_cut_off"));
        assert_eq!(fs::read_to_string(d.join("host.lock")).unwrap(), lock);
        // a person moved the lock file aside: the record still says no
        fs::remove_file(d.join("host.lock")).unwrap();
        assert_eq!(
            word(go(&d, &mut f, OP_2, &add_d())),
            "refused:unfinished",
            "reason: add_over_an_unfinished_one"
        );
        fs::write(d.join("host.lock"), lock).unwrap();
        // remove A takes the lock over; D's record stays, and the hop is on only for D
        let v: Value = serde_json::from_str(&word(go(&d, &mut f, OP_3, &rm(FP_A, "o1")))).unwrap();
        assert_eq!(
            v,
            json!({"done": true, "legacy_lines": 0, "ct_skipped": 0, "unfinished": 1, "hop_unfinished": 1})
        );
        assert!(!d.join("host.lock").exists());
        assert_eq!(open_ops(&d), [OP_CUT]);
        assert_eq!(holds(&f, KEY_D), (true, false, false));
        assert!(f.logs.iter().any(|l| l.contains("action=finish")
            && l.ends_with(&format!("result=left:add_needs_settle op={OP_CUT}"))));
        assert_eq!(word(go(&d, &mut f, OP_4, &add_d())), "refused:unfinished");
        assert_eq!(
            word(go(&d, &mut f, OP_4, &settle_of(OP_CUT))),
            "refused:half_done_remove_key"
        );
        assert_eq!(go(&d, &mut f, OP_4, &rm(&fp_d(), "o1")).unwrap().rc, 0);
        assert_eq!(
            open_ops(&d),
            Vec::<String>::new(),
            "reason: add_record_kept"
        );
        assert!(!f.hop);
    }

    /// afb95 L1 on r3: add D killed before the roster, then remove A turns the hop off: settle
    /// closes it all the same. It took a turn and cleared that operation's files first.
    #[test]
    fn an_add_killed_before_its_first_change_is_settled_though_the_hop_went_off() {
        let d = scratch("cut-first");
        let mut f = held_a();
        f.cut = Some("write_roster");
        assert_eq!(go(&d, &mut f, OP_CUT, &add_d()), None);
        assert_eq!(open_ops(&d), [OP_CUT]);
        assert_eq!(go(&d, &mut f, OP_2, &rm(FP_A, "o1")).unwrap().rc, 0);
        assert!(!f.hop);
        assert_eq!(
            word(go(&d, &mut f, OP_3, &rm(&fp_d(), "o1"))),
            "refused:fp_unknown"
        );
        assert_eq!(open_ops(&d), [OP_CUT]);
        // a container that is not running can still hold a write: not closed
        let ct = f.ct.take();
        assert_eq!(
            word(go(&d, &mut f, OP_3, &settle_of(OP_CUT))),
            "refused:settle_ct_not_running"
        );
        f.ct = ct;
        f.turns.clear();
        let said = word(go(&d, &mut f, OP_3, &settle_of(OP_CUT)));
        assert_eq!(said, r#"{"how":"nothing_written","settled":true}"#);
        assert!(f.turns.contains("site1"));
        assert_eq!(f.cleared, [format!("site1 {OP_CUT}")]);
        assert_eq!(open_ops(&d), Vec::<String>::new());
        assert_eq!(
            word(go(&d, &mut f, OP_4, &settle_of(OP_CUT))),
            "refused:no_record"
        );
    }

    /// settle takes over the lock too; an add killed once all was written is closed as done.
    #[test]
    fn settle_takes_the_lock_over_and_closes_an_add_that_was_done() {
        let d = scratch("cut-done");
        let mut f = Fake::new(&roster(false), &[], &[], false);
        f.cut = Some("hop_on!");
        assert_eq!(go(&d, &mut f, OP_CUT, &add_d()), None);
        let wrong = Asked::Settle {
            code: "site2".into(),
            op: OP_CUT.into(),
        };
        f = f.with_site2(&[], &[]);
        assert_eq!(word(go(&d, &mut f, OP_2, &wrong)), "refused:other_site");
        assert!(!d.join("host.lock").exists());
        let said = word(go(&d, &mut f, OP_3, &settle_of(OP_CUT)));
        assert_eq!(said, r#"{"how":"done","settled":true}"#);
        assert_eq!(open_ops(&d), Vec::<String>::new());
        assert_eq!(holds(&f, KEY_D), (true, true, true));
        // only the lock left, no record: settle gives the lock back
        let p = lock_paths(&d, &[7009]);
        let gone = crate::opstore::with_held_ssh_key(&p, OP_4, 7009, false, |_, _| {
            fs::copy(&p.lock, d.join("kept")).map_err(|e| e.to_string())
        });
        gone.unwrap();
        fs::remove_dir_all(p.proc_root.join("7009")).unwrap();
        fs::rename(d.join("kept"), &p.lock).unwrap();
        let said = word(go(&d, &mut f, OP_2, &settle_of(OP_4)));
        assert_eq!(said, r#"{"how":"lock_only","settled":true}"#);
        assert!(!p.lock.exists());
    }

    /// afb95 L2 on r3: the container's file not put back, the roster put back: settle says the
    /// sweep goes first; after it, settle closes and the container has no D.
    #[test]
    fn a_line_left_with_no_key_in_the_roster_is_swept_then_settled() {
        let d = scratch("sweep-first");
        let mut f = held_a();
        f.fail = vec!["write_jump", "put_back_ct"];
        assert_eq!(go(&d, &mut f, OP_CUT, &add_d()).unwrap().rc, 7);
        assert_eq!(holds(&f, KEY_D), (false, false, true));
        f.fail.clear();
        assert_eq!(
            word(go(&d, &mut f, OP_2, &settle_of(OP_CUT))),
            "refused:sweep_first"
        );
        let read = aib_cloud::roster::parse(&f.roster, &["site1"]).unwrap();
        let (jump, ct) = (f.jump_text(), f.ct.clone().unwrap());
        let plan = aib_cloud::sshkeysweep::plan_site(
            aib_cloud::sshkeysweep::RosterIn::Read(&read),
            &aib_cloud::sshkeysweep::SiteNow {
                code: "site1",
                ct: Some(CT),
                hop_on: true,
                jump_actual: &jump.lines().collect::<Vec<_>>(),
                ct_actual: Some(&ct.iter().map(String::as_str).collect::<Vec<_>>()),
            },
            NOW,
        );
        f.ct = Some(plan.ct.unwrap());
        assert_eq!(go(&d, &mut f, OP_3, &settle_of(OP_CUT)).unwrap().rc, 0);
        assert_eq!(f.ct.clone().unwrap(), [ct_line(KEY_A)]);
        assert_eq!(open_ops(&d), Vec::<String>::new());
    }

    /// A key live before (a renewal killed half way) is never removed by settle: a person puts
    /// it back as the record says, then settle closes.
    #[test]
    fn half_a_renewal_is_left_to_a_person_and_the_key_stays() {
        let d = scratch("cut-renew");
        let mut r = roster(false);
        let mut k = ssh(KEY_D, &fp_d(), &["site1"]);
        k["expires"] = json!("2026-12-20T00:00:00Z");
        r["members"][0]["keys"].as_array_mut().unwrap().push(k);
        let old = |l: String| l.replace("202701010000Z", "202612200000Z");
        let mut f = Fake::new(&r, &[old(jump_line(KEY_D))], &[old(ct_line(KEY_D))], true);
        let before = f.roster.clone();
        f.cut = Some("write_ct");
        assert_eq!(go(&d, &mut f, OP_CUT, &add_d()), None);
        assert_eq!(
            word(go(&d, &mut f, OP_2, &settle_of(OP_CUT))),
            "refused:half_done_restore"
        );
        f.roster = before;
        assert_eq!(go(&d, &mut f, OP_3, &settle_of(OP_CUT)).unwrap().rc, 0);
        assert_eq!(holds(&f, KEY_D), (true, true, true));
        assert_eq!(open_ops(&d), Vec::<String>::new());
    }

    /// remove B killed half way, its member gone since: remove A takes over, does A first, then
    /// finishes B as it was allowed when it began.
    #[test]
    fn a_remove_killed_half_way_is_finished_by_the_next() {
        let d = scratch("cut-rm");
        let mut f = Fake::new(
            &roster(true),
            &[jump_line(KEY_A), jump_line(KEY_B)],
            &[ct_line(KEY_A), ct_line(KEY_B)],
            true,
        );
        f.cut = Some("write_jump");
        assert_eq!(go(&d, &mut f, OP_CUT, &rm(FP_B, "a1")), None);
        assert!(f.jump_text().contains(KEY_B));
        let mut r: Value = serde_json::from_str(&f.roster).unwrap();
        r["members"][1]["revoked"] = json!(NOW);
        f.roster = r.to_string();
        f.logs.clear();
        assert_eq!(go(&d, &mut f, OP_2, &rm(FP_A, "o1")).unwrap().rc, 0);
        assert_eq!(f.jump_text(), "", "reason: old_remove_not_finished");
        assert_eq!(f.ct.clone().unwrap(), Vec::<String>::new());
        assert!(!f.hop);
        assert_eq!(open_ops(&d), Vec::<String>::new());
        assert!(f.logs[0].contains("action=remove") && f.logs[0].contains(FP_A));
        assert!(f.logs[1].contains("action=finish") && f.logs[1].contains(FP_B));
    }

    /// The remove taken over is another tenant's: this one is done first and nothing of the
    /// other is said to whoever asked; the one that cannot be finished keeps its record.
    #[test]
    fn another_tenant_s_remove_is_only_in_the_host_log() {
        let d = scratch("cut-other");
        let mut f = held_a().with_site2(&[], &[]);
        f.others.get_mut("site2").unwrap().site.tenant = "t2".into();
        let p = lock_paths(&d, &[7008]);
        let old = Open {
            op: OP_CUT.into(),
            tenant: "t2".into(),
            site: "site2".into(),
            fp: FP_B.into(),
            base64: KEY_B.split(' ').nth(1).unwrap().into(),
            by: "o2".into(),
            act: Act::Remove(vec!["site2".into()]),
        };
        crate::opstore::with_held_ssh_key(&p, OP_CUT, 7008, false, |h, _| {
            book(&d).put(h, &old)?;
            fs::copy(&p.lock, d.join("kept")).map_err(|e| e.to_string())
        })
        .unwrap();
        fs::remove_dir_all(p.proc_root.join("7008")).unwrap();
        fs::rename(d.join("kept"), &p.lock).unwrap();
        let said = go(&d, &mut f, OP_2, &rm(FP_A, "o1")).unwrap();
        assert_eq!(
            said,
            Said {
                rc: 0,
                out: r#"{"ct_skipped":0,"done":true,"legacy_lines":0}"#.into(),
                err: String::new()
            }
        );
        assert!(f.logs[0].contains("action=remove"));
        assert!(f.logs[1].contains("action=finish site=site2"));
        assert_eq!(book(&d).find(OP_CUT), Ok(Some(old)));
    }

    /// No record can be written: an add writes nothing; a remove revokes all the same and ends
    /// 7. One tenant's damaged record holds up that tenant only.
    #[test]
    fn a_record_that_cannot_be_written_or_read_stops_adds_and_never_a_revoke() {
        let d = scratch("rec-bad");
        fs::write(d.join("ssh-key-open"), "not a folder").unwrap();
        let mut f = held_a();
        assert_eq!(word(go(&d, &mut f, OP_2, &add_d())), "unread:open_records");
        assert_eq!(f.calls, Vec::<String>::new());
        let said = go(&d, &mut f, OP_2, &rm(FP_A, "o1")).unwrap();
        assert_eq!((said.rc, said.err.as_str()), (7, "stuck:open_record"));
        assert_eq!((f.jump_text().as_str(), f.hop), ("", false));
        // a folder others can open: nothing is put in it
        fs::remove_file(d.join("ssh-key-open")).unwrap();
        fs::create_dir(d.join("ssh-key-open")).unwrap();
        let open = std::os::unix::fs::PermissionsExt::from_mode(0o755);
        fs::set_permissions(d.join("ssh-key-open"), open).unwrap();
        let mut g = held_a();
        assert_eq!(word(go(&d, &mut g, OP_2, &add_d())), "refused:open_record");
        assert!(!g.calls.iter().any(|c| c == "write_roster"));
        let closed = std::os::unix::fs::PermissionsExt::from_mode(0o700);
        fs::set_permissions(d.join("ssh-key-open"), closed).unwrap();
        // damaged: t2 is held up, t1 is not; a temporary file is no record
        let t2 = d.join("ssh-key-open/t2");
        fs::create_dir(&t2).unwrap();
        fs::write(t2.join(format!("{OP_CUT}.json")), "{\"v\":1").unwrap();
        fs::write(t2.join(format!(".{OP_3}.new")), "{").unwrap();
        assert_eq!(
            book(&d).of_tenant("t2"),
            Ok(vec![Err(format!("{OP_CUT}.json"))])
        );
        assert_eq!(book(&d).find(OP_CUT), Err(()));
        assert_eq!(
            word(go(&d, &mut g, OP_2, &settle_of(OP_CUT))),
            "unread:open_record"
        );
        assert_eq!(go(&d, &mut g, OP_2, &add_d()).unwrap().rc, 0);
    }

    /// An add of a live key to site2, put back only in part: its line is left at site2, which
    /// the roster does not name. Removing the key takes that line too before its record goes.
    #[test]
    fn a_remove_goes_to_the_sites_its_unfinished_adds_wrote_at() {
        let d = scratch("rm-left");
        let mut f = held_a().with_site2(&[], &[ct_line(KEY_A)]);
        let p = lock_paths(&d, &[7008]);
        let state = |sites: &[&str]| KeyState {
            expires: Some("2027-01-01T00:00:00Z".into()),
            sites: sites.iter().map(|s| (*s).to_owned()).collect(),
            revoked: false,
        };
        let left = Open {
            op: OP_CUT.into(),
            tenant: "t1".into(),
            site: "site2".into(),
            fp: FP_A.into(),
            base64: KEY_A.split(' ').nth(1).unwrap().into(),
            by: "o1".into(),
            act: Act::Add(AddNote {
                ticket: SHEET.into(),
                kind: "new_site".into(),
                before: Some(state(&["site1"])),
                after: state(&["site1", "site2"]),
                jump: Vec::new(),
                ct: Vec::new(),
                hop: true,
            }),
        };
        with_held(&p, OP_CUT, 7008, |h| book(&d).put(h, &left)).unwrap();
        assert_eq!(book(&d).find(OP_CUT), Ok(Some(left)));
        assert_eq!(go(&d, &mut f, OP_2, &rm(FP_A, "o1")).unwrap().rc, 0);
        assert_eq!(
            f.other("site2").ct,
            Some(Vec::new()),
            "reason: line_left_where_the_add_wrote"
        );
        assert_eq!(open_ops(&d), Vec::<String>::new());
    }

    /// A remove that ended stuck is closed by settle only once the key is gone everywhere, the
    /// hop right and the sessions ended.
    #[test]
    fn a_stuck_remove_is_settled_only_once_the_sessions_end() {
        let d = scratch("settle-rm");
        let mut f = held_a();
        f.fail = vec!["disconnect"];
        assert_eq!(go(&d, &mut f, OP_CUT, &rm(FP_A, "o1")).unwrap().rc, 7);
        let said = go(&d, &mut f, OP_2, &settle_of(OP_CUT)).unwrap();
        assert_eq!((said.rc, said.err.as_str()), (7, "stuck:disconnect_failed"));
        f.fail.clear();
        f.ct = Some(vec![ct_line(KEY_A)]);
        assert_eq!(
            word(go(&d, &mut f, OP_2, &settle_of(OP_CUT))),
            "refused:remove_again"
        );
        f.ct = Some(Vec::new());
        f.hop = true;
        assert_eq!(
            word(go(&d, &mut f, OP_2, &settle_of(OP_CUT))),
            "refused:remove_again"
        );
        assert_eq!(open_ops(&d), [OP_CUT]);
        f.hop = false;
        let said = word(go(&d, &mut f, OP_2, &settle_of(OP_CUT)));
        assert_eq!(said, r#"{"how":"revoked","settled":true}"#);
        assert_eq!(open_ops(&d), Vec::<String>::new());
    }

    /// Key A opens site1 and site2, site2 gone since.
    fn two_sites() -> Fake {
        let mut r = roster(false);
        r["members"][0]["keys"][0]["sites"] = json!(["site1", "site2"]);
        Fake::new(&r, &[jump_line(KEY_A)], &[ct_line(KEY_A)], true)
            .with_site2(&[jump_line(KEY_A)], &[ct_line(KEY_A)])
    }

    /// 18992 M1 on dc990f13dd: a site removed since does not keep a remove from ending, and the
    /// tenant's next add goes; its jump file is still narrowed, its container not asked for. A
    /// record only not there, or not readable, is stuck as ever.
    #[test]
    fn a_remove_ends_though_one_of_its_sites_was_removed() {
        let d = scratch("rm-gone");
        let mut f = two_sites();
        for fail in ["no_site2", "site2_unread"] {
            f.fail = vec![fail];
            assert_eq!(
                word(go(&d, &mut f, OP_CUT, &rm(FP_A, "o1"))),
                "stuck:site_record",
                "reason: not_removed_taken_as_removed {fail}"
            );
            assert_eq!(
                word(go(&d, &mut f, OP_2, &settle_of(OP_CUT))),
                "unread:site_record",
                "{fail}"
            );
        }
        f.fail.clear();
        f.removed = vec!["site2"];
        f.calls.clear();
        f.others.get_mut("site2").unwrap().jump =
            Before::Was(text_of(&[jump_line(KEY_A)]).into_bytes());
        assert_eq!(
            word(go(&d, &mut f, OP_2, &settle_of(OP_CUT))),
            "refused:remove_again",
            "reason: line_left_at_a_removed_site"
        );
        let said = go(&d, &mut f, OP_2, &rm(FP_A, "o1")).unwrap();
        assert_eq!(said.rc, 0, "reason: removed_site_is_a_failure {said:?}");
        assert!(said.out.contains(r#""sites_removed":1"#), "{}", said.out);
        assert_eq!(f.other("site2").jump, Before::Was(Vec::new()));
        assert!(!f.calls.iter().any(|c| c == "write_ct@site2"));
        assert_eq!(open_ops(&d), Vec::<String>::new());
        // nothing of the key there any more: the file is left as it is
        f.calls.clear();
        assert_eq!(go(&d, &mut f, OP_3, &rm(FP_A, "o1")).unwrap().rc, 0);
        assert!(!f.calls.iter().any(|c| c == "write_jump@site2"));
        assert_eq!(go(&d, &mut f, OP_4, &add_d()).unwrap().rc, 0);
    }

    /// settle closes the records of a site removed since: a remove's once the key is in no file, an
    /// add's once the removed site's jump file does not hold it; never another site's record.
    #[test]
    fn settle_closes_the_records_of_a_removed_site() {
        // a remove stuck on sessions at site1, site2 removed afterwards
        let d = scratch("settle-gone-rm");
        let mut f = two_sites();
        f.fail = vec!["disconnect"];
        assert_eq!(go(&d, &mut f, OP_CUT, &rm(FP_A, "o1")).unwrap().rc, 7);
        f.fail.clear();
        f.removed = vec!["site2"];
        assert_eq!(
            word(go(&d, &mut f, OP_2, &settle_of(OP_CUT))),
            r#"{"how":"revoked","settled":true}"#
        );
        // an add killed with its jump line written, then its site removed
        let d = scratch("settle-gone-add");
        let mut f = held_a();
        f.hop = false;
        f.site.as_mut().unwrap().hop_on = false;
        f.cut = Some("hop_on");
        assert_eq!(go(&d, &mut f, OP_CUT, &add_d()), None);
        f.removed = vec!["site1"];
        assert_eq!(
            word(go(&d, &mut f, OP_2, &settle_of(OP_CUT))),
            "refused:removed_site_line_left"
        );
        assert_eq!(open_ops(&d), [OP_CUT]);
        let other = Asked::Settle {
            code: "site2".into(),
            op: OP_CUT.into(),
        };
        f.removed = vec!["site1", "site2"];
        assert_eq!(
            word(go(&d, &mut f, OP_3, &other)),
            "refused:other_site",
            "reason: settled_by_another_removed_site"
        );
        f.jump = Before::Absent;
        assert_eq!(
            word(go(&d, &mut f, OP_4, &settle_of(OP_CUT))),
            r#"{"how":"site_removed","settled":true}"#
        );
        assert_eq!(open_ops(&d), Vec::<String>::new());
        // a remove killed before the roster said so, its only site removed: nowhere to ask again
        let d = scratch("settle-gone-all");
        let mut f = held_a();
        f.cut = Some("write_roster");
        assert_eq!(go(&d, &mut f, OP_CUT, &rm(FP_A, "o1")), None);
        f.removed = vec!["site1"];
        assert_eq!(
            word(go(&d, &mut f, OP_2, &settle_of(OP_CUT))),
            "refused:removed_site_line_left"
        );
        f.jump = Before::Absent;
        assert_eq!(
            word(go(&d, &mut f, OP_3, &settle_of(OP_CUT))),
            r#"{"how":"site_removed","settled":true}"#,
            "reason: no_way_to_close"
        );
    }

    /// 18992 L1 on dc990f13dd: a container write that ended stuck is put back too, so settle can
    /// close the add; a remove whose write was not synced writes again when it is pressed again.
    #[test]
    fn a_container_write_not_synced_is_put_back_or_written_again() {
        let d = scratch("sync-add");
        let mut f = held_a();
        f.fail = vec!["sync_ct"];
        assert_eq!(word(go(&d, &mut f, OP_CUT, &add_d())), "stuck:sync_failed");
        assert_eq!(
            holds(&f, KEY_D),
            (false, false, false),
            "reason: line_left_in_the_container"
        );
        assert_eq!(
            word(go(&d, &mut f, OP_2, &settle_of(OP_CUT))),
            r#"{"how":"nothing_written","settled":true}"#
        );
        let d = scratch("sync-rm");
        let mut f = held_a();
        f.fail = vec!["sync_ct"];
        assert_eq!(
            word(go(&d, &mut f, OP_CUT, &rm(FP_A, "o1"))),
            "stuck:ct_keys"
        );
        assert_eq!(open_ops(&d), [OP_CUT]);
        assert_eq!(go(&d, &mut f, OP_2, &rm(FP_A, "o1")).unwrap().rc, 0);
        assert_eq!(f.calls.iter().filter(|c| *c == "write_ct").count(), 2);
        assert_eq!(open_ops(&d), Vec::<String>::new());
    }

    /// 18992 N1 on dc990f13dd: settle that finished the remove it took the lock from says so.
    #[test]
    fn settle_says_revoked_when_it_finished_the_remove() {
        let d = scratch("settle-finish");
        let mut f = held_a();
        f.cut = Some("write_ct");
        assert_eq!(go(&d, &mut f, OP_CUT, &rm(FP_A, "o1")), None);
        assert_eq!(
            word(go(&d, &mut f, OP_2, &settle_of(OP_CUT))),
            r#"{"how":"revoked","settled":true}"#
        );
        assert!(!f.jump_text().contains(KEY_A));
        assert_eq!(open_ops(&d), Vec::<String>::new());
    }

    /// Every way an add not finished can look, and what settle says.
    #[test]
    fn settle_closes_an_add_only_when_nothing_or_all_of_it_is_there() {
        let state = |end: &str, revoked: bool| KeyState {
            expires: Some(end.into()),
            sites: vec!["site1".into()],
            revoked,
        };
        let l = |w: &str| vec![w.to_owned()];
        let new = AddNote {
            ticket: SHEET.into(),
            kind: "new".into(),
            before: None,
            after: state("new", false),
            jump: Vec::new(),
            ct: Vec::new(),
            hop: false,
        };
        let renew = AddNote {
            kind: "renew".into(),
            before: Some(state("old", false)),
            jump: l("j-old"),
            ct: l("c-old"),
            hop: true,
            ..new.clone()
        };
        let all = Seen {
            key: Some(state("new", false)),
            jump: l("j-new"),
            ct: l("c-new"),
            want_jump: l("j-new"),
            want_ct: l("c-new"),
            live: true,
            hop: Some(true),
            hop_wanted: true,
        };
        let none = Seen {
            key: None,
            jump: Vec::new(),
            ct: Vec::new(),
            live: false,
            hop: Some(false),
            hop_wanted: false,
            ..all.clone()
        };
        let was = Seen {
            key: Some(state("old", false)),
            jump: l("j-old"),
            ct: l("c-old"),
            ..all.clone()
        };
        type Case<'a> = (&'a AddNote, Seen, Result<&'a str, &'a str>);
        let on_before = AddNote {
            hop: true,
            ..new.clone()
        };
        let cases: Vec<Case> = vec![
            (&new, all.clone(), Ok("done")),
            (&new, none.clone(), Ok("nothing_written")),
            // half of it
            (
                &new,
                Seen {
                    jump: Vec::new(),
                    ..all.clone()
                },
                Err("half_done_remove_key"),
            ),
            (
                &new,
                Seen {
                    ct: Vec::new(),
                    ..all.clone()
                },
                Err("half_done_remove_key"),
            ),
            (
                &renew,
                Seen {
                    jump: l("j-old"),
                    ..all.clone()
                },
                Err("half_done_restore"),
            ),
            (
                &renew,
                Seen {
                    ct: l("c-new"),
                    ..was.clone()
                },
                Err("half_done_restore"),
            ),
            // the roster without it, a file with it
            (
                &new,
                Seen {
                    ct: l("c-new"),
                    ..none.clone()
                },
                Err("sweep_first"),
            ),
            // a renewal with nothing of it there; its lines gone since (ended, swept)
            (&renew, was.clone(), Ok("nothing_written")),
            (
                &renew,
                Seen {
                    jump: Vec::new(),
                    ct: Vec::new(),
                    ..was.clone()
                },
                Ok("nothing_written"),
            ),
            // all there and ended since: the lines may be gone, others may not be there
            (
                &new,
                Seen {
                    live: false,
                    jump: Vec::new(),
                    ct: Vec::new(),
                    ..all.clone()
                },
                Ok("done"),
            ),
            (
                &new,
                Seen {
                    live: false,
                    ct: l("c-other"),
                    ..all.clone()
                },
                Err("half_done_remove_key"),
            ),
            // revoked since
            (
                &new,
                Seen {
                    key: Some(state("new", true)),
                    ..none.clone()
                },
                Ok("revoked"),
            ),
            (
                &new,
                Seen {
                    key: Some(state("new", true)),
                    ..all.clone()
                },
                Err("remove_again"),
            ),
            // the hop: not yet on for an add that is done; on with no key; between
            (
                &new,
                Seen {
                    hop: Some(false),
                    ..all.clone()
                },
                Err("hop_differs"),
            ),
            (
                &new,
                Seen {
                    hop: Some(true),
                    ..none.clone()
                },
                Err("hop_differs"),
            ),
            (
                &new,
                Seen {
                    hop: None,
                    ..none.clone()
                },
                Err("hop_between"),
            ),
            // on before, for somebody else's use, and no key now
            (
                &on_before,
                Seen {
                    hop: Some(true),
                    ..none.clone()
                },
                Ok("nothing_written"),
            ),
        ];
        for (i, (a, s, want)) in cases.into_iter().enumerate() {
            assert_eq!(judge_add(a, &s), want, "case {i}");
        }
    }
}
