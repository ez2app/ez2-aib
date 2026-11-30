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
//!   not of that shape ⇒ everything is refused (90856 13).
//! - Actions (MVP, read-only, every known role): `status`, `ct-status <code>`, `disk`. Anything else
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
    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split(' ').collect();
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
    Some(out)
}

/// The customer's table checked against every other table in the folder (3e53b M2, 90856): a vmid
/// or a code of this customer found in another customer's table, or another table not kept safe /
/// not readable, ⇒ `None` (refuse everything; a wrong setup refuses, never shares). The same work
/// is done whatever is asked, so the answer says nothing of the other tables.
pub fn own_table(dir: &Path, customer: &str, rule: TableRule) -> Option<Vec<Ct>> {
    let mine = read_table(dir, customer, rule)?;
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
    Some(mine)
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
    let Some(mine) = own_table(table_dir, customer, rule) else {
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
        }
    }
    (out, 0, audit)
}

/// The certificate's key id and serial from the file `SSH_USER_AUTH` names (sshd `ExposeAuthInfo`):
/// its `publickey ssh-ed25519-cert-v01@openssh.com <base64>` line, those two fields only.
pub fn cert_id(auth: &str) -> Option<(String, u64)> {
    let b64 = auth.lines().find_map(|l| {
        let f: Vec<&str> = l.split(' ').collect();
        match f.as_slice() {
            ["publickey", "ssh-ed25519-cert-v01@openssh.com", b, ..] => Some(*b),
            _ => None,
        }
    })?;
    let blob = b64_decode(b64)?;
    let mut at = 0usize;
    let mut take = |n: usize| -> Option<&[u8]> {
        let s = blob.get(at..at.checked_add(n)?)?;
        at += n;
        Some(s)
    };
    let len = |b: &[u8]| -> Option<usize> { Some(u32::from_be_bytes(b.try_into().ok()?) as usize) };
    let n = len(take(4)?)?;
    if take(n)? != b"ssh-ed25519-cert-v01@openssh.com" {
        return None;
    }
    let n = len(take(4)?)?;
    take(n)?; // nonce
    let n = len(take(4)?)?;
    take(n)?; // public key
    let serial = u64::from_be_bytes(take(8)?.try_into().ok()?);
    take(4)?; // type
    let n = len(take(4)?)?;
    let id = std::str::from_utf8(take(n)?).ok()?;
    let id: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'))
        .take(64)
        .collect();
    Some((id, serial))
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

/// The audit line: closed words and codes only, no client text, no vmid.
pub fn audit_line(
    customer: &str,
    role: &str,
    cert: Option<&(String, u64)>,
    a: &Audit,
    rc: u8,
) -> String {
    let customer = if name_ok(customer) { customer } else { "-" };
    let role = if ROLES.contains(&role) { role } else { "-" };
    let (id, serial) = cert.map_or(("-".to_owned(), "-".to_owned()), |(i, s)| {
        (i.clone(), s.to_string())
    });
    format!(
        "customer={customer} role={role} key_id={id} serial={serial} action={} ct={} cmd_len={} rc={rc}",
        a.action,
        a.ct.as_deref().unwrap_or("-"),
        a.cmd_len
    )
}

/// One run with its audit line written first (M1): the line cannot be written ⇒ nothing is
/// answered but the refusal.
#[allow(clippy::too_many_arguments)]
pub fn serve(
    customer: &str,
    role: &str,
    command: Option<&str>,
    cert: Option<&(String, u64)>,
    table_dir: &Path,
    rule: TableRule,
    pct: &dyn Pct,
    log: &mut dyn FnMut(&str) -> bool,
) -> (String, u8) {
    let (out, rc, a) = decide(customer, role, command, table_dir, rule, pct);
    if !log(&audit_line(customer, role, cert, &a, rc)) {
        return (format!("{REFUSED}\n"), 2);
    }
    (out, rc)
}

/// The host's log (journald / syslog, which ez2host can add to but not change): `logger` with a
/// fixed path and no environment.
pub fn syslog(line: &str) -> bool {
    std::process::Command::new("/usr/bin/logger")
        .args(["-t", "ez2-host-gate", "-p", "authpriv.info", "--", line])
        .env_clear()
        .stdin(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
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

    fn cert_blob(id: &str, serial: u64) -> String {
        let mut b = Vec::new();
        let mut put = |x: &[u8]| {
            b.extend_from_slice(&(x.len() as u32).to_be_bytes());
            b.extend_from_slice(x);
        };
        put(b"ssh-ed25519-cert-v01@openssh.com");
        put(&[7u8; 32]);
        put(&[9u8; 32]);
        b.extend_from_slice(&serial.to_be_bytes());
        b.extend_from_slice(&1u32.to_be_bytes());
        let mut put2 = |x: &[u8]| {
            b.extend_from_slice(&(x.len() as u32).to_be_bytes());
            b.extend_from_slice(x);
        };
        put2(id.as_bytes());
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

    #[test]
    fn the_certificates_key_id_and_serial_are_read_from_the_auth_file() {
        let auth = format!(
            "publickey ssh-ed25519-cert-v01@openssh.com {} \n",
            cert_blob("ez2-abcd2345-ab12cd34", 41)
        );
        assert_eq!(cert_id(&auth), Some(("ez2-abcd2345-ab12cd34".into(), 41)));
        let odd = format!(
            "publickey ssh-ed25519-cert-v01@openssh.com {}\n",
            cert_blob("a b;$(x)", 1)
        );
        assert_eq!(cert_id(&odd), Some(("abx".into(), 1)));
        assert_eq!(cert_id("publickey ssh-ed25519 AAAA\n"), None);
        assert_eq!(
            cert_id("publickey ssh-ed25519-cert-v01@openssh.com AAAA\n"),
            None
        );
    }

    /// M1: every run, a refusal too, writes one line first; closed words and codes only (no client
    /// text, no vmid); a line that cannot be written ⇒ only the refusal is answered.
    #[test]
    fn every_run_writes_one_audit_line_before_it_answers() {
        let (d, rule) = tables();
        let cert = ("ez2-k1".to_owned(), 7u64);
        let mut lines: Vec<String> = Vec::new();
        let mut log = |l: &str| {
            lines.push(l.to_owned());
            true
        };
        let p = d.path();
        let ok = serve(
            "jiangneng",
            "owner",
            Some("ct-status qrst6723"),
            Some(&cert),
            &p,
            rule,
            &Fake,
            &mut log,
        );
        assert_eq!(ok, ("qrst6723 stopped\n".into(), 0));
        let no = serve(
            "jiangneng",
            "owner",
            Some("ct-status zzzz7777; id"),
            Some(&cert),
            &p,
            rule,
            &NeverAsked,
            &mut log,
        );
        assert_eq!(no.1, 2);
        let _ = serve(
            "jiangneng",
            "root",
            Some("status"),
            None,
            &p,
            rule,
            &NeverAsked,
            &mut log,
        );
        assert_eq!(
            lines,
            [
                "customer=jiangneng role=owner key_id=ez2-k1 serial=7 action=ct-status ct=qrst6723 cmd_len=18 rc=0",
                "customer=jiangneng role=owner key_id=ez2-k1 serial=7 action=refused ct=- cmd_len=22 rc=2",
                "customer=jiangneng role=- key_id=- serial=- action=refused ct=- cmd_len=6 rc=2",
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
                Some(&cert),
                &p,
                rule,
                &Fake,
                &mut broken
            ),
            (format!("{REFUSED}\n"), 2),
            "reason: answered_without_a_record"
        );
    }
}
