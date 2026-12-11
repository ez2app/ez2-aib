// SPDX-License-Identifier: Apache-2.0
//! Stopping a customer's entry key (DESIGN-card-revoke r4 §3d, §3e; afb95 REVIEW r4 L1, L2):
//!
//! ```text
//! stop entry-key <tenant> <SHA256:…> --ref <word>
//! stop computer <c-…> --entry-key <SHA256:…>… | --entry-key all | --entry-key none --ref <word>
//! ```
//! 1. its `entry` line on the stopped list, read back (the entry refuses it from then on);
//! 2. then its line out of the entry's key file ([`crate::entryfile`]), so that a host put back to a
//!    version that reads no `entry` line does not let it in either. A line that will not go: 8,
//!    and `stop resume` takes it out later: every `entry` line of the list whose key file line is
//!    still there.
//!
//! The host does not know which entry key is on which computer, so `stop computer` must say:
//! keys of that computer's member (`--entry-key` again for more), `all` of them, or `none`. A key
//! that is not that member's stops nothing at all, not even the computer (L1): a sheet with a
//! wrong fingerprint is a sheet to write again. `none` while the member has entry keys that are
//! not revoked: each is named in what it says (L2). The computer's line and the keys' lines go on
//! the list in one write. `stop member` stops every entry key of the member. Linux host only;
//! nothing here is for Windows.

use crate::entryfile::EntryLine;
use crate::stoplist::{Kind, Stopped};
use serde_json::{json, Value};

/// What a stop of an entry key needs of the host.
pub trait EntryHost {
    /// Takes the lines of `fp` at `tenant` out of the entry's key file, read back; how many went.
    fn take_entry(&mut self, tenant: &str, fp: &str) -> Result<usize, String>;
    /// Whether the entry's key file still has a line of `fp` at `tenant`.
    fn entry_in(&self, tenant: &str, fp: &str) -> Result<bool, String>;
    /// The entry's key file lines at `tenant` that may let `member` in: naming them, or naming
    /// no member (see [`crate::entryfile::member_keys`]).
    fn member_entries(&self, tenant: &str, member: &str) -> Result<Vec<EntryLine>, String>;
}

/// What a `stop computer` sheet says of the entry keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryAsk {
    Keys(Vec<String>),
    All,
    None,
}

impl EntryAsk {
    /// `--entry-key` words: fingerprints, or `all` alone, or `none` alone.
    pub fn of(words: &[&str]) -> Option<EntryAsk> {
        match words {
            [] => None,
            ["all"] => Some(EntryAsk::All),
            ["none"] => Some(EntryAsk::None),
            fps => {
                let mut keys: Vec<String> = Vec::new();
                for fp in fps {
                    if !crate::gate::fp_ok(fp) || keys.iter().any(|k| k == fp) {
                        return None;
                    }
                    keys.push((*fp).to_owned());
                }
                Some(EntryAsk::Keys(keys))
            }
        }
    }
}

/// One entry key of a member, as the roster has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryKey {
    pub fp: String,
    pub device: Option<String>,
    pub added: Option<String>,
    /// It, or its member, is revoked: it has no line in the key file.
    pub revoked: bool,
}

impl EntryKey {
    pub fn json(&self) -> Value {
        json!({ "key_end": end_of(&self.fp), "fp": self.fp, "device": self.device, "added": self.added, "revoked": self.revoked })
    }
}

/// The last 12 letters: what a person compares.
pub fn end_of(fp: &str) -> &str {
    &fp[fp.len().saturating_sub(12)..]
}

/// A member's entry keys out of the roster's text; `Err` when it does not read.
pub fn entry_keys_of(roster: &str, member: &str) -> Result<Vec<EntryKey>, &'static str> {
    use base64::Engine as _;
    let r: Value = serde_json::from_str(roster).map_err(|_| "roster_unread")?;
    let members = r
        .get("members")
        .and_then(Value::as_array)
        .ok_or("roster_unread")?;
    let mut out = Vec::new();
    for m in members {
        if m.get("identity_id").and_then(Value::as_str) != Some(member) {
            continue;
        }
        let member_revoked = m.get("revoked").is_some_and(|v| !v.is_null());
        for k in m
            .get("keys")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if k.get("use").and_then(Value::as_str) != Some("entry") {
                continue;
            }
            let body = k
                .get("public_key")
                .and_then(Value::as_str)
                .and_then(|p| p.split(' ').nth(1))
                .and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok())
                .ok_or("roster_unread")?;
            let text = |f: &str| k.get(f).and_then(Value::as_str).map(str::to_owned);
            out.push(EntryKey {
                fp: crate::gate::fingerprint(&body),
                device: text("device"),
                added: text("added"),
                revoked: member_revoked || k.get("revoked").is_some_and(|v| !v.is_null()),
            });
        }
    }
    Ok(out)
}

/// The keys a sheet's ask comes to, out of the member's: `Err` names a key that is not theirs (L1),
/// and nothing may be stopped then.
pub fn asked_keys(ask: &EntryAsk, theirs: &[EntryKey]) -> Result<Vec<String>, String> {
    match ask {
        EntryAsk::None => Ok(Vec::new()),
        EntryAsk::All => Ok(theirs.iter().map(|k| k.fp.clone()).collect()),
        EntryAsk::Keys(fps) => match fps.iter().find(|f| !theirs.iter().any(|k| &k.fp == *f)) {
            Some(f) => Err(format!("entry_key_not_members:{}", end_of(f))),
            None => Ok(fps.clone()),
        },
    }
}

/// `none` while the member has keys that are not revoked: those (L2).
pub fn left_open(ask: &EntryAsk, theirs: &[EntryKey]) -> Vec<EntryKey> {
    match ask {
        EntryAsk::None => theirs.iter().filter(|k| !k.revoked).cloned().collect(),
        _ => Vec::new(),
    }
}

/// What still lets a member in at a tenant once a stop is written, out of the key file itself and
/// not the roster (afb95 REVIEW 8bacb383fd L1): each line of the member, or of no member, that the
/// customer command still lets in, by its own rule ([`lets_in`], 0e6a93df0b L1): a stopped member
/// closes only the lines naming them, a stopped key only the lines naming it with `--key`.
/// `list`: the stopped list read after the write. The exit code: 0 when none, 4 when one is
/// open, 8 when the file or the list does not read.
pub fn open_in_file(
    host: &dyn EntryHost,
    list: Option<&Stopped>,
    tenant: &str,
    member: &str,
) -> (Vec<Value>, u8) {
    let Some(list) = list else {
        return (vec![json!({ "unread": "stopped_list" })], 8);
    };
    match host.member_entries(tenant, member) {
        Err(w) => (vec![json!({ "unread": w })], 8),
        Ok(lines) => {
            let mut open: Vec<Value> = Vec::new();
            for l in lines.iter().filter(|l| lets_in(list, tenant, l)) {
                if open.iter().any(|v| v["fp"] == json!(l.fp)) {
                    continue;
                }
                let mut v = json!({ "key_end": end_of(&l.fp), "fp": l.fp, "in_file": true });
                if l.member.is_none() {
                    v["member_unread"] = json!(true);
                }
                if l.key.is_none() {
                    v["key_unread"] = json!(true);
                }
                open.push(v);
            }
            let rc = if open.is_empty() { 0 } else { 4 };
            (open, rc)
        }
    }
}

/// Whether the customer command lets this line in: the same rule, not a second one.
fn lets_in(list: &Stopped, tenant: &str, l: &EntryLine) -> bool {
    let (m, k) = (l.member.as_deref(), l.key.as_deref());
    crate::customercmd::line_gate(list, tenant, m, k).is_ok()
}

/// The `entry` lines of keys at a tenant.
pub fn rows(tenant: &str, fps: &[String]) -> Vec<(Kind, String)> {
    fps.iter()
        .map(|fp| (Kind::Entry, format!("{tenant}/{fp}")))
        .collect()
}

/// How far one entry key's stop came.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryEnded {
    pub tenant: String,
    pub fp: String,
    /// Its line is on the stopped list.
    pub listed: bool,
    /// How many lines went from the key file this time.
    pub lines: usize,
    /// Why it is not done.
    pub why: Option<String>,
    /// Neither on the list before nor in the key file: maybe a fingerprint one letter off.
    pub unknown: bool,
}

impl EntryEnded {
    /// 0 done, 4 listed and nowhere in the key file, 8 may still get in.
    pub fn exit_code(&self) -> u8 {
        match (&self.why, self.unknown) {
            (Some(_), _) => 8,
            (None, true) => 4,
            (None, false) => 0,
        }
    }

    pub fn json(&self) -> Value {
        let state = match self.exit_code() {
            0 => "done",
            4 => "not_in_file",
            _ => "may_get_in",
        };
        json!({
            "tenant": self.tenant, "key_end": end_of(&self.fp), "state": state,
            "listed": self.listed, "lines": self.lines, "why": self.why,
        })
    }
}

/// After the list has the key's line: its line out of the key file, and looked at again.
pub fn end_entry(host: &mut dyn EntryHost, tenant: &str, fp: &str, listed: bool) -> EntryEnded {
    let mut e = EntryEnded {
        tenant: tenant.to_owned(),
        fp: fp.to_owned(),
        listed,
        lines: 0,
        why: None,
        unknown: false,
    };
    if !listed {
        e.why = Some("unlisted".to_owned());
        return e;
    }
    match host.take_entry(tenant, fp) {
        Ok(n) => e.lines = n,
        Err(w) => {
            e.why = Some(w);
            return e;
        }
    }
    match host.entry_in(tenant, fp) {
        Ok(false) => {}
        Ok(true) => e.why = Some("line_still_there".to_owned()),
        Err(w) => e.why = Some(w),
    }
    e
}

/// `stop entry-key`, once its line was written (`listed`): out of the key file. `before`: the line
/// was on the list already.
pub fn stop_entry_key(
    host: &mut dyn EntryHost,
    before: bool,
    listed: bool,
    tenant: &str,
    fp: &str,
) -> EntryEnded {
    let mut e = end_entry(host, tenant, fp, listed);
    e.unknown = e.why.is_none() && e.lines == 0 && !before;
    e
}

/// The timer: every `entry` line of the list whose key file line is still there.
pub fn resume_entries(host: &mut dyn EntryHost, list: &Stopped) -> Vec<EntryEnded> {
    let mut out = Vec::new();
    for r in list.rows().iter().filter(|r| r.kind == Kind::Entry) {
        let Some((t, k)) = r.value.split_once('/') else {
            continue;
        };
        match host.entry_in(t, k) {
            Ok(false) => {}
            Ok(true) => out.push(end_entry(host, t, k, true)),
            Err(w) => out.push(EntryEnded {
                tenant: t.to_owned(),
                fp: k.to_owned(),
                listed: true,
                lines: 0,
                why: Some(w),
                unknown: false,
            }),
        }
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    const A: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIAEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEB";
    const B: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIAICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgIC";
    const C: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIAMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMD";

    fn fp(body: &str) -> String {
        crate::jumpfile::fingerprints(&format!("ssh-ed25519 {body}"))[0].clone()
    }

    /// m-01 has A and a revoked C; m-02 has B.
    fn roster() -> String {
        json!({"tenant_id": "t-aaa", "members": [
            {"identity_id": "m-01", "keys": [
                {"public_key": format!("ssh-ed25519 {A}"), "use": "entry", "device": "Mac", "added": "2026-12-01T00:00:00Z"},
                {"public_key": format!("ssh-ed25519 {C}"), "use": "entry", "revoked": "2026-12-02T00:00:00Z"},
                {"use": "ssh", "fingerprint": fp(B)}]},
            {"identity_id": "m-02", "keys": [{"public_key": format!("ssh-ed25519 {B}"), "use": "entry"}]}]})
        .to_string()
    }

    /// The key file as tenant/key lines, and whose each is.
    #[derive(Default)]
    struct File {
        lines: BTreeSet<(String, String)>,
        /// tenant, member ("" for none), key, and whether the line names it with `--key`
        members: Vec<(String, String, String, bool)>,
        stuck: bool,
    }

    impl EntryHost for File {
        fn take_entry(&mut self, tenant: &str, fp: &str) -> Result<usize, String> {
            if self.stuck {
                return Err("swap_failed".to_owned());
            }
            Ok(usize::from(
                self.lines.remove(&(tenant.to_owned(), fp.to_owned())),
            ))
        }
        fn entry_in(&self, tenant: &str, fp: &str) -> Result<bool, String> {
            Ok(self.lines.contains(&(tenant.to_owned(), fp.to_owned())))
        }
        fn member_entries(&self, tenant: &str, member: &str) -> Result<Vec<EntryLine>, String> {
            if self.stuck {
                return Err("entry_unread".to_owned());
            }
            Ok(self
                .members
                .iter()
                .filter(|(t, m, ..)| t == tenant && (m == member || m.is_empty()))
                .map(|(_, m, f, keyed)| EntryLine {
                    fp: f.clone(),
                    member: (!m.is_empty()).then(|| m.clone()),
                    key: keyed.then(|| crate::entryfile::hex_of_fp(f)),
                })
                .collect())
        }
    }

    fn list_of(rows: &[(Kind, String)]) -> Stopped {
        let text: String = rows
            .iter()
            .map(|(_, v)| format!("7 entry {v} ref-1\n"))
            .collect();
        Stopped::parse(format!("ez2-stopped-v1\n{text}")).unwrap()
    }

    /// The member's keys, revoked ones said, other members' and ssh keys not.
    #[test]
    fn a_members_entry_keys_are_read() {
        let k = entry_keys_of(&roster(), "m-01").unwrap();
        assert_eq!(k.len(), 2);
        assert_eq!((k[0].fp.as_str(), k[0].revoked), (fp(A).as_str(), false));
        assert_eq!(k[0].device.as_deref(), Some("Mac"));
        assert!(k[1].revoked, "reason: revoked_said");
        assert!(entry_keys_of("{", "m-01").is_err());
    }

    /// L1: a key that is not that member's stops nothing; L2: `none` names their open keys.
    #[test]
    fn a_sheet_holds_to_the_member() {
        let k = entry_keys_of(&roster(), "m-01").unwrap();
        let other = EntryAsk::Keys(vec![fp(A), fp(B)]);
        assert!(asked_keys(&other, &k)
            .unwrap_err()
            .starts_with("entry_key_not_members:"));
        assert_eq!(
            asked_keys(&EntryAsk::Keys(vec![fp(A)]), &k),
            Ok(vec![fp(A)])
        );
        assert_eq!(asked_keys(&EntryAsk::All, &k).unwrap().len(), 2);
        assert!(asked_keys(&EntryAsk::None, &k).unwrap().is_empty());
        let open = left_open(&EntryAsk::None, &k);
        assert_eq!(open.len(), 1, "reason: revoked_not_open");
        assert_eq!(open[0].fp, fp(A));
        assert!(left_open(&EntryAsk::All, &k).is_empty());
        assert_eq!(EntryAsk::of(&[]), None, "reason: must_say");
        assert_eq!(EntryAsk::of(&["all", "none"]), None);
        assert_eq!(EntryAsk::of(&["SHA256:x"]), None);
        let a = fp(A);
        assert_eq!(
            EntryAsk::of(&[a.as_str(), a.as_str()]),
            None,
            "reason: twice"
        );
    }

    /// The list first, then the line; a second run is 0; a key nowhere is 4; a stuck file is 8
    /// until the timer takes it out.
    #[test]
    fn an_entry_key_is_listed_then_taken_out() {
        let mut f = File::default();
        f.lines.insert(("t-aaa".into(), fp(A)));
        f.lines.insert(("t-bbb".into(), fp(A)));
        let e = stop_entry_key(&mut f, false, true, "t-aaa", &fp(A));
        assert_eq!((e.exit_code(), e.lines), (0, 1), "{e:?}");
        assert!(
            f.lines.contains(&("t-bbb".into(), fp(A))),
            "reason: other_tenant_kept"
        );
        let again = stop_entry_key(&mut f, true, true, "t-aaa", &fp(A));
        assert_eq!(again.exit_code(), 0, "reason: rerun_is_done");
        let typo = stop_entry_key(&mut f, false, true, "t-aaa", &fp(B));
        assert_eq!(typo.exit_code(), 4, "reason: nowhere_not_0");
        let mut f = File {
            stuck: true,
            ..File::default()
        };
        f.lines.insert(("t-aaa".into(), fp(B)));
        let e = stop_entry_key(&mut f, false, true, "t-aaa", &fp(B));
        assert_eq!(e.exit_code(), 8);
        let unlisted = stop_entry_key(&mut f, false, false, "t-aaa", &fp(B));
        assert_eq!(
            unlisted.why.as_deref(),
            Some("unlisted"),
            "reason: list_first"
        );
        f.stuck = false;
        let r = resume_entries(&mut f, &list_of(&rows("t-aaa", &[fp(B), fp(C)])));
        assert_eq!(r.len(), 1, "reason: only_what_is_still_there");
        assert_eq!(r[0].exit_code(), 0);
        assert!(resume_entries(&mut f, &list_of(&rows("t-aaa", &[fp(B)]))).is_empty());
    }

    /// L1 (afb95 REVIEW 8bacb383fd): with no roster, `all` stopped no key, and the member's line
    /// still in the key file is named, 4, not 0; a stopped key or member is not; a file that
    /// does not read is 8.
    #[test]
    fn the_key_file_says_what_is_still_open() {
        let mut f = File::default();
        f.members.push(("t-aaa".into(), "m-01".into(), fp(A), true));
        f.members.push(("t-aaa".into(), "m-01".into(), fp(B), true));
        f.members.push(("t-aaa".into(), "m-02".into(), fp(C), true));
        f.members.push(("t-bbb".into(), "m-01".into(), fp(C), true));
        let none = Stopped::parse("ez2-stopped-v1\n".to_owned()).unwrap();
        let (open, rc) = open_in_file(&f, Some(&none), "t-aaa", "m-01");
        assert_eq!((open.len(), rc), (2, 4), "reason: roster_absent_not_0");
        assert_eq!(open[0]["fp"], json!(fp(A)));
        let a_gone = list_of(&rows("t-aaa", &[fp(A)]));
        let (open, rc) = open_in_file(&f, Some(&a_gone), "t-aaa", "m-01");
        assert_eq!((open.len(), rc), (1, 4));
        assert_eq!(open[0]["fp"], json!(fp(B)), "reason: stopped_key_not_open");
        let both = list_of(&rows("t-aaa", &[fp(A), fp(B)]));
        assert_eq!(
            open_in_file(&f, Some(&both), "t-aaa", "m-01"),
            (Vec::new(), 0)
        );
        let member = "ez2-stopped-v1\n7 member t-aaa/m-01 ref-1\n".to_owned();
        let member = Stopped::parse(member).unwrap();
        assert_eq!(
            open_in_file(&f, Some(&member), "t-aaa", "m-01"),
            (Vec::new(), 0),
            "reason: stopped_member_not_open"
        );
        let mut old = File::default();
        old.members
            .push(("t-aaa".into(), String::new(), fp(C), false));
        let (open, rc) = open_in_file(&old, Some(&none), "t-aaa", "m-01");
        assert_eq!((open.len(), rc), (1, 4), "reason: old_line_not_0");
        assert_eq!(open[0]["member_unread"], json!(true));
        // 0e6a93df0b L1: closed only as the customer command closes it
        let (open, rc) = open_in_file(&old, Some(&member), "t-aaa", "m-01");
        assert_eq!((open.len(), rc), (1, 4), "reason: member_old_open");
        let mut keyless = File::default();
        keyless
            .members
            .push(("t-aaa".into(), "m-01".into(), fp(A), false));
        let (open, rc) = open_in_file(&keyless, Some(&a_gone), "t-aaa", "m-01");
        assert_eq!((open.len(), rc), (1, 4), "reason: keyless_open");
        assert_eq!(open[0]["key_unread"], json!(true));
        assert_eq!(open_in_file(&f, None, "t-aaa", "m-01").1, 8);
        f.stuck = true;
        assert_eq!(open_in_file(&f, Some(&none), "t-aaa", "m-01").1, 8);
    }
}
