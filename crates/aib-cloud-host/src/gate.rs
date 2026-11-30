//! `ez2-host-gate`: the only program the Ez2 host account (`ez2host`) may run (DESIGN-ez2-host-serial-
//! mvp-c2f0b-1130 r1.1 §1; 3e53b M1–M3, N1–N5; Andy 11-30 14:1x「不是 root、只看得到自己買的套組、
//! 別人連存在都不能推測」).
//!
//! sshd runs it as the forced command of one line of the separate sshd's principal file:
//! `command="ez2-host-gate --customer <c> --role <r>",… ez2:<c>:<r>` ⇒ the customer and the role come
//! from the host's own file, never from the client; the client gives only `SSH_ORIGINAL_COMMAND`.
//!
//! - The customer's containers come from a root-owned table (`<dir>/<customer>.list`, one
//!   `ct <code> <vmid>` per line): a code is 8 random base32 letters, never the vmid (N1 / M7).
//!   A table missing, not a plain file, not root-owned, writable by anyone else, or with one line
//!   not of that shape ⇒ everything is refused (90856 13). One more line may say what the customer
//!   bought, `plan <bytes>` (all their containers together; ebab8 11-30 甲, Andy 16:1x: the plan is
//!   a cap shared by the containers, not a reservation); a second one, or bytes not plain digits
//!   above 0, refuses everything too.
//! - Actions (MVP, read-only, every known role): `status`, `ct-status <code>`, `disk` (its last line
//!   `plan <bytes>` when the table has one, nothing when not: the card then says the cap is not
//!   given, it never guesses one). Anything else
//!   — another word, one more argument, a second space, a code not in this customer's table, a code
//!   of another customer, a code that does not exist — is the same one line `gate_refused`, exit 2,
//!   decided from the table before any container is asked (N3 / M8: no "found it, then refused").
//! - Every answer lists only this customer's codes; no vmid, no count of anything else, no host
//!   total (N2 / M9).
//! - The container calls go through [`Pct`], so the same rules are tested with a fake (N5).

use std::path::Path;

/// The one refusal, whatever the reason (M8).
pub const REFUSED: &str = "gate_refused";

/// The Ez2.PAGE roles (ez2-ai shared/ez2-page-tenant-authorization.js; ebab8 11-30 14:10).
pub const ROLES: [&str; 6] = ["owner", "admin", "editor", "publisher", "analyst", "viewer"];

/// What a container answers, asked by vmid.
pub trait Pct {
    /// `running` / `stopped` / … as the host says it.
    fn status(&self, vmid: u32) -> Result<String, ()>;
    /// The container's own root disk: (used bytes, size bytes).
    fn disk(&self, vmid: u32) -> Result<(u64, u64), ()>;
}

/// One container of a customer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ct {
    pub code: String,
    pub vmid: u32,
}

/// Who may own the table and how it may be read.
#[derive(Debug, Clone, Copy)]
pub struct TableRule {
    pub owner_uid: u32,
}

fn name_ok(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !s.starts_with('-')
}

/// A container code: 8 lowercase base32 letters (a–z, 2–7).
pub fn code_ok(s: &str) -> bool {
    s.len() == 8
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || (b'2'..=b'7').contains(&b))
}

/// The customer's table, or `None` (refuse everything).
pub fn read_table(dir: &Path, customer: &str, rule: TableRule) -> Option<Vec<Ct>> {
    read_table_plan(dir, customer, rule).map(|(cts, _)| cts)
}

/// `plan <bytes>`: plain digits (no sign, no space), above 0.
fn plan_bytes(s: &str) -> Option<u64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok().filter(|v| *v > 0)
}

/// The customer's table and the plan it names (`None` when the table has no `plan` line), or
/// `None` (refuse everything).
fn read_table_plan(dir: &Path, customer: &str, rule: TableRule) -> Option<(Vec<Ct>, Option<u64>)> {
    use std::os::unix::fs::MetadataExt;
    if !name_ok(customer) {
        return None;
    }
    // one rule for the folder above, the folder and the file: the right kind, root's, nobody
    // else may write; read without following a link
    let kept = |m: &std::fs::Metadata, want_dir: bool| {
        let kind_ok = if want_dir {
            m.file_type().is_dir()
        } else {
            m.file_type().is_file()
        };
        kind_ok && m.uid() == rule.owner_uid && m.mode() & 0o022 == 0
    };
    let safe_dir = |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|m| kept(&m, true));
    let path = dir.join(format!("{customer}.list"));
    // L1 (3e53b): the folder above (/etc/ez2) is checked too
    let parent_ok = dir.parent().is_some_and(safe_dir);
    if !parent_ok || !safe_dir(dir) {
        return None;
    }
    // L2 (3e53b): the name is checked without following a link, then the file read is the one
    // checked (same device and inode, read through the opened handle)
    let before = std::fs::symlink_metadata(&path).ok()?;
    if !kept(&before, false) {
        return None;
    }
    let mut f = std::fs::File::open(&path).ok()?;
    let now = f.metadata().ok()?;
    if now.dev() != before.dev() || now.ino() != before.ino() {
        return None;
    }
    let mut text = String::new();
    std::io::Read::read_to_string(&mut f, &mut text).ok()?;
    let mut out: Vec<Ct> = Vec::new();
    let mut plan: Option<u64> = None;
    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split(' ').collect();
        if let ["plan", bytes] = f.as_slice() {
            if plan.is_some() {
                return None;
            }
            plan = Some(plan_bytes(bytes)?);
            continue;
        }
        let ["ct", code, vmid] = f.as_slice() else {
            return None;
        };
        let vmid: u32 = vmid.parse().ok().filter(|v| *v > 0)?;
        if !code_ok(code) || out.iter().any(|c| c.code == *code || c.vmid == vmid) {
            return None;
        }
        out.push(Ct {
            code: (*code).to_owned(),
            vmid,
        });
    }
    out.sort_by(|a, b| a.code.cmp(&b.code));
    Some((out, plan))
}

/// The customer's table checked against every other table in the folder (3e53b M2, 90856): a vmid
/// or a code of this customer found in another customer's table, or another table not kept safe /
/// not readable, ⇒ `None` (refuse everything; a wrong setup refuses, never shares). The same work
/// is done whatever is asked, so the answer says nothing of the other tables.
pub fn own_table(dir: &Path, customer: &str, rule: TableRule) -> Option<(Vec<Ct>, Option<u64>)> {
    let (mine, plan) = read_table_plan(dir, customer, rule)?;
    for e in std::fs::read_dir(dir).ok()? {
        let name = e.ok()?.file_name();
        let name = name.to_str()?;
        let Some(other) = name.strip_suffix(".list") else {
            continue;
        };
        if other == customer {
            continue;
        }
        let theirs = read_table(dir, other, rule)?;
        if theirs
            .iter()
            .any(|t| mine.iter().any(|m| m.vmid == t.vmid || m.code == t.code))
        {
            return None;
        }
    }
    Some((mine, plan))
}

/// The asked action, parsed against this customer's own codes only.
#[derive(Debug, PartialEq, Eq)]
enum Action<'a> {
    Status,
    Disk,
    CtStatus(&'a Ct),
}

fn parse<'a>(command: &str, mine: &'a [Ct]) -> Option<Action<'a>> {
    let words: Vec<&str> = command.split(' ').collect();
    match words.as_slice() {
        ["status"] => Some(Action::Status),
        ["disk"] => Some(Action::Disk),
        ["ct-status", code] => mine.iter().find(|c| c.code == *code).map(Action::CtStatus),
        _ => None,
    }
}

fn word(s: &str) -> String {
    let w: String = s
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(16)
        .collect();
    if w.is_empty() {
        "unknown".into()
    } else {
        w
    }
}

#[cfg(test)]
/// One run: `(stdout, exit code)`. `command` is `SSH_ORIGINAL_COMMAND` (`None` = a login with no
/// command: refused, there is no shell).
pub fn run(
    customer: &str,
    role: &str,
    command: Option<&str>,
    table_dir: &Path,
    rule: TableRule,
    pct: &dyn Pct,
) -> (String, u8) {
    let (out, rc, _) = decide(customer, role, command, table_dir, rule, pct);
    (out, rc)
}

/// What one run did, for the audit line (M1): a closed action word, the container's code only,
/// the length of what the client sent (never its text).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Audit {
    pub action: &'static str,
    pub ct: Option<String>,
    pub cmd_len: usize,
}

fn decide(
    customer: &str,
    role: &str,
    command: Option<&str>,
    table_dir: &Path,
    rule: TableRule,
    pct: &dyn Pct,
) -> (String, u8, Audit) {
    let cmd_len = command.map_or(0, str::len);
    let refuse = || {
        (
            format!("{REFUSED}\n"),
            2u8,
            Audit {
                action: "refused",
                ct: None,
                cmd_len,
            },
        )
    };
    if !ROLES.contains(&role) {
        return refuse();
    }
    let Some((mine, plan)) = own_table(table_dir, customer, rule) else {
        return refuse();
    };
    let Some(action) = command.and_then(|c| parse(c, &mine)) else {
        return refuse();
    };
    let audit = Audit {
        action: match action {
            Action::Status => "status",
            Action::Disk => "disk",
            Action::CtStatus(_) => "ct-status",
        },
        ct: match action {
            Action::CtStatus(c) => Some(c.code.clone()),
            _ => None,
        },
        cmd_len,
    };
    let mut out = String::new();
    match action {
        Action::Status => {
            for c in &mine {
                let s = pct.status(c.vmid).map(|s| word(&s));
                out.push_str(&format!(
                    "{} {}\n",
                    c.code,
                    s.unwrap_or_else(|()| "unknown".into())
                ));
            }
        }
        Action::CtStatus(c) => {
            let s = pct.status(c.vmid).map(|s| word(&s));
            out.push_str(&format!(
                "{} {}\n",
                c.code,
                s.unwrap_or_else(|()| "unknown".into())
            ));
        }
        Action::Disk => {
            for c in &mine {
                match pct.disk(c.vmid) {
                    Ok((used, size)) => out.push_str(&format!("{} {used} {size}\n", c.code)),
                    Err(()) => out.push_str(&format!("{} unknown\n", c.code)),
                }
            }
            if let Some(p) = plan {
                out.push_str(&format!("plan {p}\n"));
            }
        }
    }
    (out, 0, audit)
}

/// What the gate takes from the certificate sshd accepted (`ExposeAuthInfo`, the file named by
/// `SSH_USER_AUTH`), never from the client: key id, serial, the customer's key and the CA that
/// signed it (3e53b r2 N7: which of the three exchangers).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cert {
    pub key_id: String,
    pub serial: u64,
    /// `SHA256:…` of the customer's public key in the certificate (what a serial is bound to)
    pub key_fp: String,
    /// `SHA256:…` of the signing CA, as `ssh-keygen -lf` prints it
    pub ca_fp: String,
    pub valid_after: u64,
    pub valid_before: u64,
}

/// The certificate in sshd's auth-info text (`publickey ssh-ed25519-cert-v01@openssh.com <b64>`),
/// read field by field (PROTOCOL.certkeys); anything else ⇒ `None`.
pub fn cert_of(auth: &str) -> Option<Cert> {
    let b64 = auth.lines().find_map(|l| {
        let f: Vec<&str> = l.split(' ').collect();
        match f.as_slice() {
            ["publickey", "ssh-ed25519-cert-v01@openssh.com", b, ..] => Some(*b),
            _ => None,
        }
    })?;
    let blob = b64_decode(b64)?;
    let mut r = Wire(&blob);
    if r.string()? != b"ssh-ed25519-cert-v01@openssh.com" {
        return None;
    }
    r.string()?; // nonce
    let pk = r.string()?;
    if pk.len() != 32 {
        return None;
    }
    let serial = u64::from_be_bytes(r.take(8)?.try_into().ok()?);
    r.take(4)?; // type
    let id: String = std::str::from_utf8(r.string()?)
        .ok()?
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'))
        .take(64)
        .collect();
    r.string()?; // principals
    let valid_after = u64::from_be_bytes(r.take(8)?.try_into().ok()?);
    let valid_before = u64::from_be_bytes(r.take(8)?.try_into().ok()?);
    r.string()?; // critical options
    r.string()?; // extensions
    r.string()?; // reserved
    let ca = r.string()?;
    let mut key = Vec::with_capacity(51);
    for part in [&b"ssh-ed25519"[..], pk] {
        key.extend_from_slice(&(part.len() as u32).to_be_bytes());
        key.extend_from_slice(part);
    }
    Some(Cert {
        key_id: id,
        serial,
        key_fp: fingerprint(&key),
        ca_fp: fingerprint(ca),
        valid_after,
        valid_before,
    })
}

/// Reads SSH wire fields front to back.
struct Wire<'a>(&'a [u8]);

impl<'a> Wire<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = (self.0.get(..n)?, self.0.get(n..)?);
        self.0 = rest;
        Some(head)
    }
    fn string(&mut self) -> Option<&'a [u8]> {
        let n = u32::from_be_bytes(self.take(4)?.try_into().ok()?) as usize;
        self.take(n)
    }
}

/// `SHA256:` + unpadded base64 of the key blob's sha256, the `ssh-keygen -lf` form.
pub fn fingerprint(blob: &[u8]) -> String {
    use sha2::Digest;
    let d = sha2::Sha256::digest(blob);
    let t = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::from("SHA256:");
    for ch in d.chunks(3) {
        let v = u32::from(ch[0]) << 16
            | u32::from(*ch.get(1).unwrap_or(&0)) << 8
            | u32::from(*ch.get(2).unwrap_or(&0));
        for i in 0..=ch.len() {
            o.push(t[(v >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    o
}

fn fp_ok(s: &str) -> bool {
    s.strip_prefix("SHA256:").is_some_and(|b| {
        b.len() == 43
            && b.bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/')
    })
}

fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let mut v = 0u32;
    let mut n = 0u32;
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    for c in s.bytes() {
        let d = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => return None,
        };
        v = (v << 6) | u32::from(d);
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((v >> n) as u8);
        }
    }
    Some(out)
}

/// The serial's code in the key id `ez2s-<16 hex>-<…>` (the exchanger writes sha256(serial)'s first
/// 16 hex there; the serial itself never reaches the host).
pub fn serial_code(key_id: &str) -> Option<&str> {
    let rest = key_id.strip_prefix("ez2s-")?;
    let code = rest.get(..16)?;
    let hex = code.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    (hex && rest.as_bytes().get(16) == Some(&b'-')).then_some(code)
}

/// Where the host keeps "serial code → the first customer key that logged in with it" (design
/// 3pass §2, D): one file per code under a folder only the gate's account may write (it runs
/// nothing but the gate).
#[derive(Clone, Copy)]
pub struct Serials<'a> {
    pub dir: &'a Path,
    pub owner_uid: u32,
    /// `false` (the host, 3e53b REVIEW-sign-eu02-ez2host-apply): only a code the signed sheet
    /// bound beforehand lets anyone in; a first login binds nothing. `true` is the exchanger
    /// design's first-login binding, kept for later.
    pub bind_new: bool,
}

/// The longest certificate the gate takes: 7 days and the 5 minutes it starts back (3e53b: who
/// keeps a CA key could sign one for years).
pub const MAX_LIFE: u64 = 7 * 86_400 + 300;

/// What the host's book says about this serial and this key.
#[derive(Debug, PartialEq, Eq)]
pub enum Bound {
    /// first login with this serial: may be bound (after the intent is written)
    Free,
    /// bound to this same key: let in
    Same,
    /// bound to another key, or the book cannot be trusted: refuse
    No,
}

impl Serials<'_> {
    fn kept(&self, p: &Path, want_dir: bool) -> bool {
        use std::os::unix::fs::MetadataExt;
        std::fs::symlink_metadata(p).is_ok_and(|m| {
            let kind_ok = if want_dir {
                m.file_type().is_dir()
            } else {
                m.file_type().is_file()
            };
            kind_ok && m.uid() == self.owner_uid && m.mode() & 0o077 == 0
        })
    }

    fn folder_ok(&self) -> bool {
        self.dir.parent().is_some_and(|p| self.kept(p, true)) && self.kept(self.dir, true)
    }

    /// Look the code up without writing anything.
    pub fn look(&self, code: &str, key_fp: &str) -> Bound {
        if !self.folder_ok() || !fp_ok(key_fp) {
            return Bound::No;
        }
        let p = self.dir.join(code);
        match std::fs::symlink_metadata(&p) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Bound::Free,
            Err(_) => Bound::No,
            Ok(_) if !self.kept(&p, false) => Bound::No,
            Ok(_) => match std::fs::read_to_string(&p) {
                Ok(t) if t.strip_suffix('\n').is_some_and(fp_ok) => {
                    if t.trim_end() == key_fp {
                        Bound::Same
                    } else {
                        Bound::No
                    }
                }
                _ => Bound::No,
            },
        }
    }

    /// Bind the code to this key: the whole line goes into a new temporary file in the same folder,
    /// then a hard link gives it its name (fails when the name exists), then the temporary name goes
    /// (90856 14:50). Two first logins at once: one link wins, the other reads it back. The name
    /// never shows a half-written file.
    pub fn bind(&self, code: &str, key_fp: &str) -> Bound {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        if !self.folder_ok() || !fp_ok(key_fp) {
            return Bound::No;
        }
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        let tmp = self
            .dir
            .join(format!(".tmp-{}-{nanos}", std::process::id()));
        let wrote = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)
            .and_then(|mut f| {
                f.write_all(format!("{key_fp}\n").as_bytes())?;
                f.sync_all()
            });
        let linked = wrote.and_then(|()| std::fs::hard_link(&tmp, self.dir.join(code)));
        let _ = std::fs::remove_file(&tmp);
        match linked {
            Ok(()) => Bound::Same,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => self.look(code, key_fp),
            Err(_) => Bound::No,
        }
    }
}

/// One audit line: closed words, codes and fingerprints only; `-` where unknown.
pub fn audit_line(
    customer: &str,
    role: &str,
    cert: Option<&Cert>,
    bind: &str,
    a: &Audit,
    rc: Option<u8>,
) -> String {
    let customer = if name_ok(customer) { customer } else { "-" };
    let role = if ROLES.contains(&role) { role } else { "-" };
    let dash = || "-".to_owned();
    let (id, serial, ca, key) = cert.map_or((dash(), dash(), dash(), dash()), |c| {
        (
            c.key_id.clone(),
            c.serial.to_string(),
            c.ca_fp.clone(),
            c.key_fp.clone(),
        )
    });
    let rc = rc.map_or_else(dash, |r| r.to_string());
    format!(
        "customer={customer} role={role} key_id={id} serial={serial} ca={ca} key={key} bind={bind} action={} ct={} cmd_len={} rc={rc}",
        a.action,
        a.ct.as_deref().unwrap_or("-"),
        a.cmd_len
    )
}

/// Where a run reads and writes on the host.
#[derive(Clone, Copy)]
pub struct Place<'a> {
    pub tables: &'a Path,
    pub rule: TableRule,
    pub serials: Serials<'a>,
}

/// One run with its audit (3e53b M1) and the serial rule (design 3pass §2, D): no certificate or no
/// serial code ⇒ refused; the serial bound to another key ⇒ refused; first login ⇒ an intent line
/// is written first, then the binding, then the run. Every answer's line is written before the
/// answer; a line that cannot be written ⇒ only the refusal.
pub fn serve(
    customer: &str,
    role: &str,
    command: Option<&str>,
    cert: Option<&Cert>,
    at: Place,
    pct: &dyn Pct,
    log: &mut dyn FnMut(&str) -> bool,
) -> (String, u8) {
    let refused = || (format!("{REFUSED}\n"), 2u8);
    let len = command.map_or(0, str::len);
    let code = cert.and_then(|c| serial_code(&c.key_id).map(|s| (c, s)));
    let mut bind = match code {
        None => "none",
        Some((c, _)) if c.valid_before.saturating_sub(c.valid_after) > MAX_LIFE => "life_too_long",
        Some((c, s)) => match at.serials.look(s, &c.key_fp) {
            Bound::Same => "same",
            Bound::Free if at.serials.bind_new => "free",
            Bound::Free => "serial_unknown",
            Bound::No => "other",
        },
    };
    if let (Some((c, s)), "free") = (code, bind) {
        let intent = Audit {
            action: "bind",
            ct: None,
            cmd_len: len,
        };
        if !log(&audit_line(customer, role, cert, "intent", &intent, None)) {
            return refused();
        }
        bind = match at.serials.bind(s, &c.key_fp) {
            Bound::Same => "new",
            _ => "other",
        };
    }
    let (out, rc, a) = if matches!(bind, "same" | "new") {
        decide(customer, role, command, at.tables, at.rule, pct)
    } else {
        let a = Audit {
            action: "refused",
            ct: None,
            cmd_len: len,
        };
        let (o, r) = refused();
        (o, r, a)
    };
    if !log(&audit_line(customer, role, cert, bind, &a, Some(rc))) {
        return refused(); // M1: no line, no answer
    }
    (out, rc)
}

/// The host journal through its native socket, so the record's `_EXE` is the gate itself (90856 /
/// 6770f 14:49; `logger` made it `logger`) and `_UID` is the gate's account; `false` when not sent.
pub fn journal(line: &str) -> bool {
    let line: String = line.chars().filter(|c| !c.is_control()).collect();
    let msg = format!(
        "SYSLOG_IDENTIFIER=ez2-host-gate\nSYSLOG_FACILITY=10\nPRIORITY=6\nMESSAGE={line}\n"
    );
    std::os::unix::net::UnixDatagram::unbound()
        .and_then(|s| s.send_to(msg.as_bytes(), "/run/systemd/journal/socket"))
        .is_ok_and(|n| n == msg.len())
}

/// The real host: `sudo -n pct …` with the vmid only (sudoers allows exactly these two, 6770f's
/// sheet C). Output parsed into a word / two numbers; the raw text never goes back.
pub struct HostPct;

impl HostPct {
    fn pct(args: &[&str]) -> Result<String, ()> {
        let o = std::process::Command::new("/usr/bin/sudo")
            .arg("-n")
            .arg("/usr/sbin/pct")
            .args(args)
            .env_clear()
            .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|_| ())?;
        if !o.status.success() {
            return Err(());
        }
        String::from_utf8(o.stdout).map_err(|_| ())
    }
}

/// `pct status <vmid>` → `status: running`.
pub fn parse_status(text: &str) -> Option<String> {
    text.lines()
        .find_map(|l| l.strip_prefix("status:"))
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

/// `pct df <vmid>` → the `rootfs` row's size and used (bytes or K/M/G/T suffixed, as pct prints).
/// 〔沒驗:EU02 那版 pct df 的欄位;6770f 單 C 空做時量一次〕
pub fn parse_df(text: &str) -> Option<(u64, u64)> {
    let row = text.lines().find(|l| l.starts_with("rootfs"))?;
    let f: Vec<&str> = row.split_whitespace().collect();
    // MP Volume Size Used Avail Use% Path
    let size = bytes(f.get(2)?)?;
    let used = bytes(f.get(3)?)?;
    Some((used, size))
}

fn bytes(s: &str) -> Option<u64> {
    let (num, mult) = match s.chars().last()? {
        'K' => (&s[..s.len() - 1], 1u64 << 10),
        'M' => (&s[..s.len() - 1], 1 << 20),
        'G' => (&s[..s.len() - 1], 1 << 30),
        'T' => (&s[..s.len() - 1], 1 << 40),
        c if c.is_ascii_digit() => (s, 1),
        _ => return None,
    };
    let v: f64 = num.parse().ok()?;
    (v.is_finite() && v >= 0.0).then_some((v * mult as f64) as u64)
}

impl Pct for HostPct {
    fn status(&self, vmid: u32) -> Result<String, ()> {
        parse_status(&Self::pct(&["status", &vmid.to_string()])?).ok_or(())
    }
    fn disk(&self, vmid: u32) -> Result<(u64, u64), ()> {
        parse_df(&Self::pct(&["df", &vmid.to_string()])?).ok_or(())
    }
}

/// The binary's arguments: exactly `--customer <c> --role <r>` (from the principal file).
pub fn args(a: &[String]) -> Option<(&str, &str)> {
    match a {
        [c1, customer, r1, role] if c1 == "--customer" && r1 == "--role" => {
            Some((customer.as_str(), role.as_str()))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    struct Fake;

    impl Pct for Fake {
        fn status(&self, vmid: u32) -> Result<String, ()> {
            Ok(if vmid == 137 { "stopped" } else { "running" }.into())
        }
        fn disk(&self, vmid: u32) -> Result<(u64, u64), ()> {
            Ok((u64::from(vmid) * 1000, 8_000_000))
        }
    }

    /// A pct that fails the test if asked: refusals are decided from the table alone (M8).
    struct NeverAsked;

    impl Pct for NeverAsked {
        fn status(&self, vmid: u32) -> Result<String, ()> {
            panic!("reason: asked_the_host_for {vmid}")
        }
        fn disk(&self, vmid: u32) -> Result<(u64, u64), ()> {
            panic!("reason: asked_the_host_for {vmid}")
        }
    }

    /// `<base>/ez2/customers` like the host's `/etc/ez2/customers`, removed when dropped (this crate
    /// has no tempfile).
    struct Dir(std::path::PathBuf);

    impl Dir {
        fn path(&self) -> std::path::PathBuf {
            self.0.join("ez2").join("customers")
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn tables() -> (Dir, TableRule) {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let d = Dir(std::env::temp_dir().join(format!(
            "aib-gate-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        )));
        let _ = std::fs::remove_dir_all(&d.0);
        std::fs::create_dir_all(d.path()).unwrap();
        for p in [d.0.join("ez2"), d.path()] {
            std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        std::fs::write(
            d.path().join("jiangneng.list"),
            "# 將能\nct abcd2345 101\nct qrst6723 137\n",
        )
        .unwrap();
        std::fs::write(d.path().join("other.list"), "ct zzzz7777 102\n").unwrap();
        // a table outside the folder (no cross-check sees it): what a path out of the folder or a
        // link would reach
        std::fs::write(d.0.join("ez2").join("stray.list"), "ct ssss2222 150\n").unwrap();
        for f in ["jiangneng.list", "other.list"] {
            std::fs::set_permissions(d.path().join(f), std::fs::Permissions::from_mode(0o644))
                .unwrap();
        }
        let uid = std::fs::metadata(&d.0).unwrap().uid();
        (d, TableRule { owner_uid: uid })
    }

    fn go(d: &Path, rule: TableRule, role: &str, cmd: Option<&str>, p: &dyn Pct) -> (String, u8) {
        run("jiangneng", role, cmd, d, rule, p)
    }

    /// Own containers by code: status, one code, disk; no vmid, nothing of the other customer.
    #[test]
    fn a_customer_sees_its_own_containers_by_code_only() {
        let (d, rule) = tables();
        let (out, rc) = go(&d.path(), rule, "owner", Some("status"), &Fake);
        assert_eq!(
            (out.as_str(), rc),
            ("abcd2345 running\nqrst6723 stopped\n", 0)
        );
        let (out, rc) = go(&d.path(), rule, "viewer", Some("ct-status qrst6723"), &Fake);
        assert_eq!((out.as_str(), rc), ("qrst6723 stopped\n", 0));
        let (out, rc) = go(&d.path(), rule, "owner", Some("disk"), &Fake);
        assert_eq!(
            (out.as_str(), rc),
            ("abcd2345 101000 8000000\nqrst6723 137000 8000000\n", 0)
        );
        for cmd in ["status", "disk", "ct-status abcd2345"] {
            let (out, _) = go(&d.path(), rule, "owner", Some(cmd), &Fake);
            for leak in ["101", "137", "102", "zzzz7777", "other"] {
                assert!(
                    !out.split_whitespace().any(|w| w == leak),
                    "reason: leaked {leak} in {cmd}: {out}"
                );
            }
        }
    }

    /// M8 / N3: another customer's code and a code that does not exist answer byte for byte the
    /// same, decided before the host is asked; so does every other way out of the list (90856 12).
    /// ebab8 11-30 甲: the plan the customer bought comes from the root-owned table, as the last
    /// line of `disk` only; no plan line ⇒ no plan in the answer (the card says not given).
    #[test]
    fn the_disk_answer_ends_with_the_plan_the_table_names() {
        let (d, rule) = tables();
        let t = d.path().join("jiangneng.list");
        std::fs::write(
            &t,
            "# 將能\nct abcd2345 101\nplan 343597383680\nct qrst6723 137\n",
        )
        .unwrap();
        let (out, rc) = go(&d.path(), rule, "viewer", Some("disk"), &Fake);
        assert_eq!(
            (out.as_str(), rc),
            (
                "abcd2345 101000 8000000\nqrst6723 137000 8000000\nplan 343597383680\n",
                0
            ),
            "reason: plan_not_in_disk"
        );
        let (out, rc) = go(&d.path(), rule, "owner", Some("status"), &Fake);
        assert_eq!(
            (out.as_str(), rc),
            ("abcd2345 running\nqrst6723 stopped\n", 0),
            "reason: plan_in_status"
        );
        // another customer's plan never shows; this one without a line answers without one
        std::fs::write(d.path().join("other.list"), "ct zzzz7777 102\nplan 999\n").unwrap();
        std::fs::write(&t, "ct abcd2345 101\n").unwrap();
        let (out, rc) = go(&d.path(), rule, "owner", Some("disk"), &Fake);
        assert_eq!(
            (out.as_str(), rc),
            ("abcd2345 101000 8000000\n", 0),
            "reason: plan_guessed"
        );
    }

    #[test]
    fn another_customers_code_answers_like_one_that_does_not_exist() {
        let (d, rule) = tables();
        let theirs = go(
            &d.path(),
            rule,
            "owner",
            Some("ct-status zzzz7777"),
            &NeverAsked,
        );
        let none = go(
            &d.path(),
            rule,
            "owner",
            Some("ct-status aaaa2222"),
            &NeverAsked,
        );
        assert_eq!(theirs, none, "reason: other_customer_distinguishable");
        assert_eq!(theirs, (format!("{REFUSED}\n"), 2));
        for cmd in [
            "ct-status 102",
            "ct-status abcd2345 qrst6723",
            "ct-status  abcd2345",
            "ct-status abcd*",
            "status --all",
            "status; id",
            "status && id",
            "disk 102",
            "pct list",
            "bash",
            "",
            "STATUS",
        ] {
            assert_eq!(
                go(&d.path(), rule, "owner", Some(cmd), &NeverAsked),
                theirs,
                "reason: not_refused_alike {cmd:?}"
            );
        }
        assert_eq!(
            go(&d.path(), rule, "owner", None, &NeverAsked),
            theirs,
            "reason: shell"
        );
    }

    /// M3: a role not in the Ez2.PAGE table is refused; customer names are a closed shape.
    #[test]
    fn an_unknown_role_or_customer_name_is_refused() {
        let (d, rule) = tables();
        let r = (format!("{REFUSED}\n"), 2);
        for role in ["root", "Owner", "", "owner "] {
            assert_eq!(
                go(&d.path(), rule, role, Some("status"), &NeverAsked),
                r,
                "{role:?}"
            );
        }
        for c in [
            "./other",
            "../stray",
            "../other",
            "jiangneng/../other",
            "JIANGNENG",
            "",
            "-x",
            "nobody",
        ] {
            assert_eq!(
                run(c, "owner", Some("status"), &d.path(), rule, &NeverAsked),
                r,
                "{c:?}"
            );
        }
    }

    /// 90856 13: a table not root's, writable by others, a link, or one bad line ⇒ everything
    /// refused, not everything allowed.
    #[test]
    fn a_table_not_kept_safe_refuses_everything() {
        let r = (format!("{REFUSED}\n"), 2);
        let (d, rule) = tables();
        let wrong = TableRule {
            owner_uid: rule.owner_uid.wrapping_add(1),
        };
        assert_eq!(
            go(&d.path(), wrong, "owner", Some("status"), &NeverAsked),
            r,
            "reason: owner_unchecked"
        );
        let t = d.path().join("jiangneng.list");
        std::fs::set_permissions(&t, std::fs::Permissions::from_mode(0o666)).unwrap();
        assert_eq!(
            go(&d.path(), rule, "owner", Some("status"), &NeverAsked),
            r,
            "reason: writable_table"
        );
        std::fs::set_permissions(&t, std::fs::Permissions::from_mode(0o644)).unwrap();
        std::fs::set_permissions(d.path(), std::fs::Permissions::from_mode(0o777)).unwrap();
        assert_eq!(
            go(&d.path(), rule, "owner", Some("status"), &NeverAsked),
            r,
            "reason: writable_dir"
        );
        std::fs::set_permissions(d.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::set_permissions(d.0.join("ez2"), std::fs::Permissions::from_mode(0o777)).unwrap();
        assert_eq!(
            go(&d.path(), rule, "owner", Some("status"), &NeverAsked),
            r,
            "reason: writable_parent"
        );
        std::fs::set_permissions(d.0.join("ez2"), std::fs::Permissions::from_mode(0o755)).unwrap();
        for bad in [
            "ct abcd2345 101\nct ABCD2345 102\n",
            "ct abcd2345 101\nct abcd2345 102\n",
            "ct abcd2345 101\nct efgh2345 101\n",
            "ct abcd2345 0\n",
            "ct abcd2345 101 extra\n",
            "ct abcd2345 -1\n",
            // the plan line: one at most, plain digits above 0, nothing more on the line
            "ct abcd2345 101\nplan 1000\nplan 1000\n",
            "ct abcd2345 101\nplan 0\n",
            "ct abcd2345 101\nplan +1000\n",
            "ct abcd2345 101\nplan 1e3\n",
            "ct abcd2345 101\nplan 1000 2000\n",
            "ct abcd2345 101\nplan\n",
            "ct abcd2345 101\nplan 18446744073709551616\n",
        ] {
            std::fs::write(&t, bad).unwrap();
            assert_eq!(
                go(&d.path(), rule, "owner", Some("status"), &NeverAsked),
                r,
                "{bad:?}"
            );
        }
        // M2: the same vmid (or code) in another customer's table ⇒ both refused; another table not
        // kept safe ⇒ refused too
        let o = d.path().join("other.list");
        std::fs::write(&t, "ct abcd2345 101\n").unwrap();
        std::fs::write(&o, "ct zzzz7777 101\n").unwrap();
        assert_eq!(
            go(&d.path(), rule, "owner", Some("status"), &NeverAsked),
            r,
            "reason: shared_vmid"
        );
        std::fs::write(&o, "ct abcd2345 102\n").unwrap();
        assert_eq!(
            go(&d.path(), rule, "owner", Some("status"), &NeverAsked),
            r,
            "reason: shared_code"
        );
        std::fs::write(&o, "ct zzzz7777 102\n").unwrap();
        assert_eq!(go(&d.path(), rule, "owner", Some("status"), &Fake).1, 0);
        std::fs::set_permissions(&o, std::fs::Permissions::from_mode(0o666)).unwrap();
        assert_eq!(
            go(&d.path(), rule, "owner", Some("status"), &NeverAsked),
            r,
            "reason: unsafe_other_table"
        );
        std::fs::set_permissions(&o, std::fs::Permissions::from_mode(0o644)).unwrap();
        std::fs::remove_file(&t).unwrap();
        std::os::unix::fs::symlink(d.0.join("ez2").join("stray.list"), &t).unwrap();
        assert_eq!(
            go(&d.path(), rule, "owner", Some("status"), &NeverAsked),
            r,
            "reason: link_followed"
        );
    }

    #[test]
    fn the_host_text_is_read_into_a_word_and_numbers() {
        assert_eq!(
            parse_status("status: running\n").as_deref(),
            Some("running")
        );
        assert_eq!(parse_status("nothing\n"), None);
        let df = "MP     Volume                    Size   Used  Avail  Use% Path\nrootfs local-lvm:vm-101-disk-0  7.8G   1.5G   5.9G  0.2  /\n";
        let (used, size) = parse_df(df).unwrap();
        assert_eq!(
            (used, size),
            (
                (1.5 * f64::from(1u32 << 30)) as u64,
                (7.8 * f64::from(1u32 << 30)) as u64
            )
        );
        assert_eq!(word("running; rm -rf /"), "runningrm-rf");
        assert!(args(&[
            "--customer".into(),
            "a".into(),
            "--role".into(),
            "owner".into()
        ])
        .is_some());
        assert!(args(&["--customer".into(), "a".into()]).is_none());
    }

    /// A throwaway ed25519 public key made for this test (`ssh-keygen -t ed25519`), and what
    /// `ssh-keygen -lf` printed for it.
    const PUB: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIPW6J+8Kcb9DzDq2/Eg9cOruVAEpknSGP4ysyp2Fw9q3";
    const PUB_FP: &str = "SHA256:sqlUBlszRbNDfRRIBI+AqbmDIau0LLiDAgQqRWVnHYg";

    fn b64(b: &[u8]) -> String {
        let t = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut o = String::new();
        for ch in b.chunks(3) {
            let v = u32::from(ch[0]) << 16
                | u32::from(*ch.get(1).unwrap_or(&0)) << 8
                | u32::from(*ch.get(2).unwrap_or(&0));
            for i in 0..4 {
                o.push(if i <= ch.len() {
                    t[(v >> (18 - 6 * i) & 63) as usize] as char
                } else {
                    '='
                });
            }
        }
        o
    }

    /// A certificate laid out as PROTOCOL.certkeys (the signature is not checked here: sshd did that).
    fn cert_blob(id: &str, serial: u64, pk: &[u8], ca: &[u8]) -> Vec<u8> {
        let mut b = Vec::new();
        let put = |b: &mut Vec<u8>, x: &[u8]| {
            b.extend_from_slice(&(x.len() as u32).to_be_bytes());
            b.extend_from_slice(x);
        };
        put(&mut b, b"ssh-ed25519-cert-v01@openssh.com");
        put(&mut b, &[7u8; 32]);
        put(&mut b, pk);
        b.extend_from_slice(&serial.to_be_bytes());
        b.extend_from_slice(&1u32.to_be_bytes());
        put(&mut b, id.as_bytes());
        put(&mut b, b"\0\0\0\x13ez2:jiangneng:owner");
        b.extend_from_slice(&[0, 0, 0, 0, 0x60, 0, 0, 0, 0, 0, 0, 0, 0x7f, 0, 0, 0]);
        put(&mut b, b"");
        put(&mut b, b"");
        put(&mut b, b"");
        put(&mut b, ca);
        put(&mut b, &[1u8; 83]);
        b
    }

    fn auth(blob: &[u8]) -> String {
        format!("publickey ssh-ed25519-cert-v01@openssh.com {}\n", b64(blob))
    }

    #[test]
    fn the_certificate_sshd_accepted_is_read_from_the_auth_file() {
        let real = b64_decode(PUB).unwrap();
        let pk = &real[real.len() - 32..];
        let c = cert_of(&auth(&cert_blob("ez2s-0123456789abcdef-k1", 41, pk, &real))).unwrap();
        assert_eq!(
            c,
            Cert {
                key_id: "ez2s-0123456789abcdef-k1".into(),
                serial: 41,
                key_fp: PUB_FP.into(),
                ca_fp: PUB_FP.into(),
                valid_after: 0x6000_0000,
                valid_before: 0x7f00_0000,
            },
            "reason: certificate_fields"
        );
        let odd = cert_of(&auth(&cert_blob("a b;$(x)", 1, &[3u8; 32], &real))).unwrap();
        assert_eq!((odd.key_id.as_str(), odd.serial), ("abx", 1));
        assert_ne!(odd.key_fp, PUB_FP);
        let whole = cert_blob("k", 1, pk, &real);
        assert_eq!(
            cert_of(&auth(&whole[..whole.len() - 90])),
            None,
            "reason: cut_short"
        );
        assert_eq!(cert_of(&auth(&cert_blob("k", 1, &[3u8; 31], &real))), None);
        assert_eq!(cert_of("publickey ssh-ed25519 AAAA\n"), None);
        assert_eq!(
            cert_of("publickey ssh-ed25519-cert-v01@openssh.com AAAA\n"),
            None
        );
    }

    #[test]
    fn only_a_key_id_carrying_a_serial_code_has_one() {
        assert_eq!(
            serial_code("ez2s-0123456789abcdef-k1"),
            Some("0123456789abcdef")
        );
        for bad in [
            "ez2s-0123456789abcdef",
            "ez2s-0123456789ABCDEF-k",
            "ez2s-0123456789abcde-k",
            "ez2s-0123456789abcdefa-k",
            "ez2-0123456789abcdef-k",
            "ez2s-../../etc/passwd-k",
            "",
        ] {
            assert_eq!(serial_code(bad), None, "reason: {bad}");
        }
    }

    fn key(n: u8) -> String {
        fingerprint(&[n])
    }

    fn cert(id: &str, k: u8) -> Cert {
        Cert {
            key_id: id.into(),
            serial: 7,
            key_fp: key(k),
            ca_fp: key(200),
            valid_after: 1_000,
            valid_before: 1_000 + 7 * 86_400,
        }
    }

    /// `<base>/lib/serials`, both 0700 and owned by the test's user, like
    /// `/var/lib/ez2-host-gate/serials` owned by the gate's account.
    fn book(d: &Dir) -> (std::path::PathBuf, u32) {
        let s = d.0.join("lib").join("serials");
        std::fs::create_dir_all(&s).unwrap();
        for p in [d.0.join("lib"), s.clone()] {
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        (s, std::fs::metadata(&d.0).unwrap().uid())
    }

    const CODE: &str = "0123456789abcdef";

    /// Design 3pass §2 (D): the first key to log in with a serial keeps it; another key with the same
    /// serial is refused before anything is asked; no serial code ⇒ refused.
    #[test]
    fn the_first_key_to_log_in_with_a_serial_keeps_it() {
        let (d, rule) = tables();
        let (s, uid) = book(&d);
        let p = d.path();
        let at = Place {
            tables: &p,
            rule,
            serials: Serials {
                dir: &s,
                owner_uid: uid,
                bind_new: true,
            },
        };
        let a = cert("ez2s-0123456789abcdef-a", 1);
        let b = cert("ez2s-0123456789abcdef-b", 2);
        let mut lines: Vec<String> = Vec::new();
        let mut log = |l: &str| {
            lines.push(l.to_owned());
            true
        };
        let go = |c: Option<&Cert>, p: &dyn Pct, log: &mut dyn FnMut(&str) -> bool| {
            serve("jiangneng", "owner", Some("status"), c, at, p, log)
        };
        assert_eq!(go(Some(&a), &Fake, &mut log).1, 0, "reason: first_login");
        assert_eq!(go(Some(&a), &Fake, &mut log).1, 0, "reason: same_key_again");
        let r = (format!("{REFUSED}\n"), 2);
        assert_eq!(go(Some(&b), &NeverAsked, &mut log), r, "reason: second_key");
        assert_eq!(
            go(Some(&cert("ez2-k1", 1)), &NeverAsked, &mut log),
            r,
            "reason: no_serial_code"
        );
        assert_eq!(go(None, &NeverAsked, &mut log), r, "reason: no_certificate");
        let binds: Vec<&str> = lines
            .iter()
            .map(|l| l.split(' ').find(|f| f.starts_with("bind=")).unwrap_or("?"))
            .collect();
        assert_eq!(
            binds,
            [
                "bind=intent",
                "bind=new",
                "bind=same",
                "bind=other",
                "bind=none",
                "bind=none"
            ],
            "reason: bind_words"
        );
        assert_eq!(
            std::fs::read_to_string(s.join(CODE)).unwrap(),
            format!("{}\n", key(1))
        );
        let left: Vec<_> = std::fs::read_dir(&s)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(
            left,
            [std::ffi::OsString::from(CODE)],
            "reason: temporary_left"
        );
    }

    /// A book that cannot be trusted refuses: a folder others may enter, an empty or bad line, a
    /// link; an intent line that cannot be written ⇒ refused and nothing bound.
    #[test]
    fn a_serial_book_not_kept_safe_refuses() {
        let (d, _) = tables();
        let (s, uid) = book(&d);
        let b = Serials {
            dir: &s,
            owner_uid: uid,
            bind_new: true,
        };
        assert_eq!(b.look(CODE, &key(1)), Bound::Free);
        assert_eq!(
            b.look(CODE, "SHA256:short"),
            Bound::No,
            "reason: bad_key_fp"
        );
        std::fs::set_permissions(&s, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(b.look(CODE, &key(1)), Bound::No, "reason: open_folder");
        assert_eq!(b.bind(CODE, &key(1)), Bound::No, "reason: open_folder_bind");
        std::fs::set_permissions(&s, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::set_permissions(d.0.join("lib"), std::fs::Permissions::from_mode(0o711)).unwrap();
        assert_eq!(b.look(CODE, &key(1)), Bound::No, "reason: open_parent");
        std::fs::set_permissions(d.0.join("lib"), std::fs::Permissions::from_mode(0o700)).unwrap();
        let f = s.join(CODE);
        for (text, why) in [("", "empty"), ("SHA256:x\n", "bad_line"), ("junk", "junk")] {
            std::fs::write(&f, text).unwrap();
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600)).unwrap();
            assert_eq!(b.look(CODE, &key(1)), Bound::No, "reason: {why}");
            assert_eq!(b.bind(CODE, &key(1)), Bound::No, "reason: {why}_bind");
        }
        std::fs::write(&f, format!("{}\n", key(1))).unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(
            b.look(CODE, &key(1)),
            Bound::No,
            "reason: readable_by_others"
        );
        std::fs::remove_file(&f).unwrap();
        let elsewhere = d.0.join("elsewhere");
        std::fs::write(&elsewhere, format!("{}\n", key(1))).unwrap();
        std::fs::set_permissions(&elsewhere, std::fs::Permissions::from_mode(0o600)).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &f).unwrap();
        assert_eq!(b.look(CODE, &key(1)), Bound::No, "reason: link");
        std::fs::remove_file(&f).unwrap();
        // the intent line comes first: not written ⇒ refused, not bound
        let (d2, rule) = tables();
        let p = d2.path();
        let at = Place {
            tables: &p,
            rule,
            serials: b,
        };
        let mut broken = |_: &str| false;
        let c = cert("ez2s-0123456789abcdef-a", 1);
        assert_eq!(
            serve(
                "jiangneng",
                "owner",
                Some("status"),
                Some(&c),
                at,
                &NeverAsked,
                &mut broken
            ),
            (format!("{REFUSED}\n"), 2),
            "reason: bound_without_a_record"
        );
        assert_eq!(
            b.look(CODE, &key(1)),
            Bound::Free,
            "reason: bound_without_a_record"
        );
    }

    /// 90856 14:48: two keys logging in first at once ⇒ exactly one is bound (20 rounds × 8 keys).
    #[test]
    fn keys_racing_for_one_serial_bind_exactly_one() {
        let (d, _) = tables();
        let (s, uid) = book(&d);
        let b = Serials {
            dir: &s,
            owner_uid: uid,
            bind_new: true,
        };
        for round in 0..20u8 {
            let code = format!("{round:016x}");
            let won: usize = std::thread::scope(|t| {
                let hs: Vec<_> = (0..8u8)
                    .map(|k| {
                        let code = &code;
                        t.spawn(move || b.bind(code, &key(k)) == Bound::Same)
                    })
                    .collect();
                hs.into_iter().map(|h| usize::from(h.join().unwrap())).sum()
            });
            assert_eq!(won, 1, "reason: race_round_{round}");
        }
        let names: Vec<String> = std::fs::read_dir(&s)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert!(
            names.iter().all(|n| !n.starts_with(".tmp")),
            "reason: temporary_left"
        );
    }

    /// M1 / N7: every run, a refusal too, writes its line first; closed words, codes and
    /// fingerprints only (no client text, no vmid); a line that cannot be written ⇒ only the refusal.
    #[test]
    fn every_run_writes_one_audit_line_before_it_answers() {
        let (d, rule) = tables();
        let (s, uid) = book(&d);
        let p = d.path();
        let at = Place {
            tables: &p,
            rule,
            serials: Serials {
                dir: &s,
                owner_uid: uid,
                bind_new: true,
            },
        };
        std::fs::write(s.join(CODE), format!("{}\n", key(1))).unwrap();
        std::fs::set_permissions(s.join(CODE), std::fs::Permissions::from_mode(0o600)).unwrap();
        let c = cert("ez2s-0123456789abcdef-a", 1);
        let mut lines: Vec<String> = Vec::new();
        let mut log = |l: &str| {
            lines.push(l.to_owned());
            true
        };
        let ok = serve(
            "jiangneng",
            "owner",
            Some("ct-status qrst6723"),
            Some(&c),
            at,
            &Fake,
            &mut log,
        );
        assert_eq!(ok, ("qrst6723 stopped\n".into(), 0));
        let no = serve(
            "jiangneng",
            "owner",
            Some("ct-status zzzz7777; id"),
            Some(&c),
            at,
            &NeverAsked,
            &mut log,
        );
        assert_eq!(no.1, 2);
        let _ = serve(
            "jiangneng",
            "root",
            Some("status"),
            None,
            at,
            &NeverAsked,
            &mut log,
        );
        let (k, ca) = (key(1), key(200));
        assert_eq!(
            lines,
            [
                format!("customer=jiangneng role=owner key_id=ez2s-0123456789abcdef-a serial=7 ca={ca} key={k} bind=same action=ct-status ct=qrst6723 cmd_len=18 rc=0"),
                format!("customer=jiangneng role=owner key_id=ez2s-0123456789abcdef-a serial=7 ca={ca} key={k} bind=same action=refused ct=- cmd_len=22 rc=2"),
                "customer=jiangneng role=- key_id=- serial=- ca=- key=- bind=none action=refused ct=- cmd_len=6 rc=2".to_owned(),
            ],
            "reason: audit_lines"
        );
        assert!(!lines
            .iter()
            .any(|l| l.contains("zzzz7777") || l.contains("137")));
        let mut broken = |_: &str| false;
        assert_eq!(
            serve(
                "jiangneng",
                "owner",
                Some("status"),
                Some(&c),
                at,
                &Fake,
                &mut broken
            ),
            (format!("{REFUSED}\n"), 2),
            "reason: answered_without_a_record"
        );
    }

    /// 3e53b REVIEW-sign-eu02-ez2host-apply: on the host only a code the signed sheet bound lets
    /// anyone in (a first login binds nothing), and no certificate longer than 7 days + 5 minutes.
    #[test]
    fn only_a_code_the_sheet_bound_lets_anyone_in() {
        let (d, rule) = tables();
        let (s, uid) = book(&d);
        let p = d.path();
        let at = Place {
            tables: &p,
            rule,
            serials: Serials {
                dir: &s,
                owner_uid: uid,
                bind_new: false,
            },
        };
        std::fs::write(s.join(CODE), format!("{}\n", key(1))).unwrap();
        std::fs::set_permissions(s.join(CODE), std::fs::Permissions::from_mode(0o600)).unwrap();
        let mut lines: Vec<String> = Vec::new();
        let mut log = |l: &str| {
            lines.push(l.to_owned());
            true
        };
        let go = |c: &Cert, p: &dyn Pct, log: &mut dyn FnMut(&str) -> bool| {
            serve("jiangneng", "owner", Some("status"), Some(c), at, p, log)
        };
        let r = (format!("{REFUSED}\n"), 2);
        let a = cert("ez2s-0123456789abcdef-a", 1);
        assert_eq!(go(&a, &Fake, &mut log).1, 0, "reason: bound_by_the_sheet");
        let other_key = cert("ez2s-0123456789abcdef-b", 2);
        assert_eq!(
            go(&other_key, &NeverAsked, &mut log),
            r,
            "reason: other_key"
        );
        let unknown = cert("ez2s-fedcba9876543210-a", 1);
        assert_eq!(
            go(&unknown, &NeverAsked, &mut log),
            r,
            "reason: serial_unknown"
        );
        assert!(
            !s.join("fedcba9876543210").exists(),
            "reason: first_login_bound"
        );
        let long = Cert {
            valid_before: a.valid_after + MAX_LIFE + 1,
            ..a.clone()
        };
        assert_eq!(go(&long, &NeverAsked, &mut log), r, "reason: life_too_long");
        let edge = Cert {
            valid_before: a.valid_after + MAX_LIFE,
            ..a.clone()
        };
        assert_eq!(
            go(&edge, &Fake, &mut log).1,
            0,
            "reason: seven_days_and_five_minutes"
        );
        let binds: Vec<&str> = lines
            .iter()
            .map(|l| l.split(' ').find(|f| f.starts_with("bind=")).unwrap_or("?"))
            .collect();
        assert_eq!(
            binds,
            [
                "bind=same",
                "bind=other",
                "bind=serial_unknown",
                "bind=life_too_long",
                "bind=same"
            ],
            "reason: bind_words"
        );
    }
}
