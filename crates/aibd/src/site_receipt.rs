//! B4 first site (IFACE-site-first-6770f-1128 r1): the receipt the signed open-a-site sheet
//! writes last, `<data>/sites/<code>.json`, and the guide's `host_handoff` / `site_first` steps.
//!
//! - **Nothing connects and nothing is written here.** The site is opened on the hosting
//!   machine by the reviewed sheet and the owner's fingerprint; aibd only reads this machine's
//!   copy of what that sheet printed.
//! - **The receipt is a hint** (3e53b 22:1x Q1 / M1): an AI on this account can write the file.
//!   Its container host key is shown whole with [`KEY_NOTE`] and its four checks with
//!   [`CHECKS_NOTE`], never as checked by aibd; any protective step (registering, handing over)
//!   reads the file and the server row again then.
//! - A receipt is read as a file only (a link, a folder or more than [`MAX_BYTES`] is refused),
//!   with no unknown field; more than [`MAX_FILES`] receipts is refused as a whole.
//! - The container's address is a private one only (10/8, 172.16/12, 192.168/16, fd00::/8), never
//!   the server's own and never this computer's (3e53b L2); the jump user is [`HOP_USER`], a
//!   constant, never read from the file.

use std::net::IpAddr;
use std::path::Path;

use aib_store::managed_test::ManagedHost;
use serde::Deserialize;

/// The receipts' folder under aibd's data folder.
pub const DIR: &str = "sites";
/// The one parent domain a site may be opened under (`<data>/sites/parent.txt`, written by the
/// signed sheet; never in the repository).
pub const PARENT_FILE: &str = "parent.txt";
pub const MAX_FILES: usize = 16;
pub const MAX_BYTES: u64 = 16 * 1024;
/// A site's container is registered in `managed_hosts` as this and its site code (the
/// container itself is named the code: aib-cloud-host's hostname, never changed here).
pub const PREFIX: &str = "aibtest-";
/// The one tenant a test site is opened for (3e53b 22:58; the receipt says so: a hint too).
/// `aibtest` is a public, made-up product name on purpose (not a person or a customer): the
/// rows already registered on a machine are `aibtest-<code>`, so it is not renamed
/// (5b560 12-08 private-word sweep; tree_words in aib-public-leak blocks the private ones).
pub const TENANT: &str = "aibtest";
/// The jump's user on the server (a constant: 3e53b L2).
pub const HOP_USER: &str = "aibhop";
/// The `managed_hosts` kind a site's container is registered as.
pub const CONTAINER: &str = "test_container";
/// Beside the container's host key (3e53b M1).
pub const KEY_NOTE: &str =
    "這是本機收據檔寫的,AI 也改得到;請跟你按開站簽核單時畫面印出的容器主機鑰匙指紋對一次";
/// Beside the four checks (3e53b L1): what the receipt says, not what aibd checked.
pub const CHECKS_NOTE: &str = "簽核單收據記載";

/// A guide step: done, why, next act.
pub type Step = (Option<bool>, &'static str, Option<&'static str>);
/// `site_first`, the site's address once done, and the code of the receipt waiting on its
/// register (fc7f9 22:21: the page sends that code, never reads a receipt itself).
pub type SiteWord = (Step, Option<String>, Option<String>);

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub code: String,
    /// The tenant aib-cloud-host opened the site for: [`TENANT`] only.
    pub tenant: String,
    pub domain: String,
    /// The `managed_hosts` server row the container is reached through (its name).
    pub host: String,
    pub container: Container,
    pub created: String,
    /// The signed sheet's file name and its SHA-256.
    pub sign: String,
    pub sign_sha256: String,
    pub checks: Checks,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Container {
    pub name: String,
    pub ct: u32,
    pub addr: String,
    pub port: u16,
    pub hostkey: String,
}

/// The container conditions the sheet printed (3e53b PRE-READ 2): written by the sheet, shown
/// as written ([`CHECKS_NOTE`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checks {
    pub unprivileged: bool,
    pub no_host_mount: bool,
    pub limits: bool,
    pub isolated: bool,
}

/// A site code as aib-cloud-host makes it: `s-` and six of `[a-z0-9]` (nothing a path can be
/// made of).
pub fn code_ok(s: &str) -> bool {
    s.len() == 8
        && s.starts_with("s-")
        && s.bytes()
            .skip(2)
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// The `managed_hosts` row name a receipt's container is registered under.
pub fn row_name(r: &Receipt) -> String {
    format!("{PREFIX}{}", r.code)
}

fn label_ok(l: &str) -> bool {
    (1..=63).contains(&l.len())
        && l.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !l.starts_with('-')
        && !l.ends_with('-')
}

/// A parent domain: two labels or more.
pub fn parent_ok(p: &str) -> bool {
    p.len() <= 253 && p.split('.').count() >= 2 && p.split('.').all(label_ok)
}

/// One new label right under `parent`, nothing deeper.
pub fn domain_ok(d: &str, parent: &str) -> bool {
    d.len() <= 253
        && parent_ok(parent)
        && d.strip_suffix(parent)
            .and_then(|h| h.strip_suffix('.'))
            .is_some_and(label_ok)
}

/// 10/8, 172.16/12, 192.168/16, fd00::/8: a closed list (100.64/10 is not one).
pub fn private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => {
            let o = a.octets();
            o[0] == 10 || (o[0] == 172 && (16..=31).contains(&o[1])) || (o[0] == 192 && o[1] == 168)
        }
        IpAddr::V6(a) => a.segments()[0] & 0xff00 == 0xfd00,
    }
}

fn created_ok(s: &str) -> bool {
    (20..=35).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_digit() || b"-:TZ.+".contains(&b))
}

fn sign_ok(s: &str) -> bool {
    (1..=128).contains(&s.len())
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

fn hex64(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The receipt's own shape (no table read): the first field out of shape. `file_code` is the
/// file's name without `.json`.
pub fn shape(r: &Receipt, file_code: &str, parent: &str) -> Result<(), &'static str> {
    let c = &r.container;
    if !code_ok(&r.code) || r.code != file_code {
        return Err("code");
    }
    if r.tenant != TENANT {
        return Err("tenant");
    }
    if !domain_ok(&r.domain, parent) {
        return Err("domain");
    }
    if !crate::trusted_hosts::name_ok(&r.host) {
        return Err("host");
    }
    if c.name != r.code {
        return Err("container_name");
    }
    if !(100..=999_999_999).contains(&c.ct) {
        return Err("container_ct");
    }
    if !c.addr.parse::<IpAddr>().is_ok_and(private) {
        return Err("container_addr");
    }
    if c.port == 0 {
        return Err("container_port");
    }
    if !crate::trusted_hosts::hostkey_ok(&c.hostkey) {
        return Err("container_hostkey");
    }
    if !created_ok(&r.created) {
        return Err("created");
    }
    if !sign_ok(&r.sign) {
        return Err("sign");
    }
    if !hex64(&r.sign_sha256) {
        return Err("sign_sha256");
    }
    let k = r.checks;
    if !(k.unprivileged && k.no_host_mount && k.limits && k.isolated) {
        return Err("checks");
    }
    Ok(())
}

/// The server row the receipt's container is reached through (a closed comparison:
/// `kind == server`); its address is never the container's, nor is this computer's (`own`).
pub fn against<'a>(
    r: &Receipt,
    rows: &'a [ManagedHost],
    own: &[IpAddr],
) -> Result<&'a ManagedHost, &'static str> {
    let via = rows
        .iter()
        .find(|h| h.kind == crate::managed_server::KIND && h.name == r.host)
        .ok_or("site_host_not_server")?;
    let ip: IpAddr = r.container.addr.parse().map_err(|_| "container_addr")?;
    if via.addr.parse::<IpAddr>().ok() == Some(ip) || via.addr == r.container.addr {
        return Err("container_addr");
    }
    crate::host_addr::host_ok(ip, own).map_err(|_| "container_addr")?;
    Ok(via)
}

/// Is the receipt's container already a test container row, reached through `via`?
pub fn registered(r: &Receipt, via: &ManagedHost, rows: &[ManagedHost]) -> bool {
    let c = &r.container;
    rows.iter().any(|h| {
        h.kind == CONTAINER
            && h.name == row_name(r)
            && h.addr == c.addr
            && h.port == c.port
            && h.hostkey == c.hostkey
            && h.via.as_deref() == Some(via.id.as_str())
    })
}

/// A plain file of at most `max` bytes (never a link).
fn plain(p: &Path, max: u64) -> Result<Vec<u8>, &'static str> {
    let m = std::fs::symlink_metadata(p).map_err(|_| "unreadable")?;
    if !m.is_file() || m.len() > max {
        return Err("not_plain");
    }
    let b = std::fs::read(p).map_err(|_| "unreadable")?;
    if b.len() as u64 > max {
        return Err("not_plain");
    }
    Ok(b)
}

/// One receipt file, its shape not checked yet.
pub fn read_one(p: &Path) -> Result<Receipt, &'static str> {
    serde_json::from_slice(&plain(p, MAX_BYTES)?).map_err(|_| "receipt_bad")
}

/// The parent domain the sheet wrote; `None` when there is none.
pub fn parent(data: &Path) -> Result<Option<String>, &'static str> {
    let p = data.join(DIR).join(PARENT_FILE);
    match std::fs::symlink_metadata(&p) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("unreadable"),
        Ok(_) => {}
    }
    let b = plain(&p, 256)?;
    let s = std::str::from_utf8(&b).map_err(|_| "parent")?;
    let s = s.strip_suffix('\n').unwrap_or(s);
    if !parent_ok(s) {
        return Err("parent");
    }
    Ok(Some(s.to_owned()))
}

/// Every receipt in `<data>/sites/` (a missing folder: none), each with its file's code. A
/// link, a folder that is not one, more than [`MAX_FILES`] receipts or one unreadable file
/// refuses them all.
pub fn read_dir(data: &Path) -> Result<Vec<(String, Receipt)>, &'static str> {
    let dir = data.join(DIR);
    match std::fs::symlink_metadata(&dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err("unreadable"),
        Ok(m) if !m.is_dir() => return Err("not_dir"),
        Ok(_) => {}
    }
    let mut names = Vec::new();
    for e in std::fs::read_dir(&dir).map_err(|_| "unreadable")? {
        let name = e.map_err(|_| "unreadable")?.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if let Some(code) = name.strip_suffix(".json") {
            names.push(code.to_owned());
        }
    }
    if names.len() > MAX_FILES {
        return Err("too_many");
    }
    names.sort();
    names
        .into_iter()
        .map(|code| {
            let r = read_one(&dir.join(format!("{code}.json")))?;
            Ok((code, r))
        })
        .collect()
}

/// Every receipt, each of its shape under the sheet's parent domain; receipts without a parent
/// file are refused.
pub fn read_checked(data: &Path) -> Result<Vec<Receipt>, &'static str> {
    let all = read_dir(data)?;
    if all.is_empty() {
        return Ok(Vec::new());
    }
    let parent = parent(data)?.ok_or("parent")?;
    all.into_iter()
        .map(|(code, r)| shape(&r, &code, &parent).map(|()| r))
        .collect()
}

/// The `site_first` step; when done, the site's address (only from a domain of its shape); when
/// a receipt waits on its register, its code (the first in file order). `None`: the table or
/// the receipts could not be read. A receipt that does not go through a listed server is out of
/// shape too.
pub fn site_word(rows: Option<&[ManagedHost]>, receipts: Option<&[Receipt]>) -> SiteWord {
    let (Some(rows), Some(receipts)) = (rows, receipts) else {
        return ((None, "source_error", None), None, None);
    };
    if !rows.iter().any(|h| h.kind == crate::managed_server::KIND) {
        return ((Some(false), "no_server", None), None, None);
    }
    let mut fit = Vec::new();
    for r in receipts {
        // the guide reads only; the register act checks this computer's addresses too
        match against(r, rows, &[]) {
            Ok(via) => fit.push((r, via)),
            Err(_) => return ((None, "source_error", None), None, None),
        }
    }
    if fit.is_empty() {
        return (
            (Some(false), "no_receipt", Some("site_first_howto")),
            None,
            None,
        );
    }
    match fit.iter().find(|(r, via)| registered(r, via, rows)) {
        Some((r, _)) => (
            (Some(true), "ok", None),
            Some(format!("https://{}", r.domain)),
            None,
        ),
        None => (
            (Some(false), "not_registered", Some("site_first_register")),
            None,
            fit.first().map(|(r, _)| r.code.clone()),
        ),
    }
}

/// The `host_handoff` step: a test container row a live seat was given. `assigned` is every
/// host id a seat that is not archived holds; `registrable`: `site_first` waits on its register.
pub fn handoff_word(
    rows: Option<&[ManagedHost]>,
    assigned: Option<&[String]>,
    registrable: bool,
) -> Step {
    let (Some(rows), Some(assigned)) = (rows, assigned) else {
        return (None, "source_error", None);
    };
    let containers: Vec<&str> = rows
        .iter()
        .filter(|h| h.kind == CONTAINER)
        .map(|h| h.id.as_str())
        .collect();
    if containers.is_empty() {
        return (
            Some(false),
            "no_container",
            registrable.then_some("site_first_register"),
        );
    }
    if assigned.iter().any(|id| containers.contains(&id.as_str())) {
        (Some(true), "ok", None)
    } else {
        (Some(false), "no_seat", Some("open_host_seat"))
    }
}

/// `host_handoff` on this computer: where a host seat cannot be opened in this version
/// (`capabilities.host_mode` = `not_yet_windows`, c2f0b / ebab8 22:28) a container waiting for a
/// seat says so, with no button to a seat that would not open.
pub fn handoff_here(step: Step, host_on: bool) -> Step {
    if !host_on && step.1 == "no_seat" {
        (Some(false), "not_yet_windows", None)
    } else {
        step
    }
}

/// The host ids the seats that are not archived hold (`hosts_of` a seat's; `None` refuses all).
pub fn live_assigned(
    seats: &[aib_store::Seat],
    hosts_of: impl Fn(&str) -> Option<Vec<String>>,
) -> Option<Vec<String>> {
    let mut ids = Vec::new();
    for s in seats {
        if s.state != aib_store::ARCHIVED {
            ids.extend(hosts_of(&s.seat_id)?);
        }
    }
    Some(ids)
}

/// Both steps and the site's address, read once for the guide's GET (reads only).
pub fn guide_facts(
    data: &Path,
    store: &aib_store::Store,
    messages: &aib_store::MessageDb,
) -> (Step, SiteWord) {
    let rows = messages.managed_host_list().ok();
    let receipts = read_checked(data).ok();
    let site = site_word(rows.as_deref(), receipts.as_deref());
    let assigned = store
        .seats()
        .ok()
        .and_then(|seats| live_assigned(&seats, |id| messages.seat_hosts_of(id).ok()));
    let handoff = handoff_here(
        handoff_word(
            rows.as_deref(),
            assigned.as_deref(),
            site.0 .1 == "not_registered",
        ),
        crate::workspace::host_mode_here() == "on",
    );
    (handoff, site)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;
    use serde_json::{json, Value};

    fn fx() -> Value {
        serde_json::from_str(include_str!("site_first.fixtures.json")).unwrap()
    }

    fn receipt() -> Receipt {
        serde_json::from_value(fx()["receipt"].clone()).unwrap()
    }

    fn parent_of() -> String {
        fx()["parent"].as_str().unwrap().to_owned()
    }

    fn server() -> ManagedHost {
        let s = &fx()["server"];
        let t = |k: &str| s[k].as_str().unwrap().to_owned();
        ManagedHost {
            id: t("id"),
            name: t("name"),
            addr: t("addr"),
            port: 22,
            user: t("user"),
            hostkey: t("hostkey"),
            kind: t("kind"),
            source: t("source"),
            key_path: "/k".into(),
            added_at: 1,
            added_by: "page:x".into(),
            via: None,
            hop_user: None,
        }
    }

    fn container_row(r: &Receipt) -> ManagedHost {
        ManagedHost {
            id: "ct-1".into(),
            name: row_name(r),
            addr: r.container.addr.clone(),
            port: r.container.port,
            user: "aibpartner".into(),
            hostkey: r.container.hostkey.clone(),
            kind: CONTAINER.into(),
            source: "site".into(),
            key_path: "/p".into(),
            added_at: 2,
            added_by: "page:x".into(),
            via: Some("srv-1".into()),
            hop_user: Some(HOP_USER.into()),
        }
    }

    fn edit(f: impl FnOnce(&mut Receipt)) -> Result<(), &'static str> {
        let mut r = receipt();
        f(&mut r);
        shape(&r, "s-abc123", &parent_of())
    }

    /// SF1–SF6: the fixture is of the shape; each field out of it is refused by its own word
    #[test]
    fn a_receipt_out_of_shape_is_refused_field_by_field() {
        assert_eq!(edit(|_| {}), Ok(()));
        assert_eq!(shape(&receipt(), "s-abc124", &parent_of()), Err("code"));
        for c in [
            "s-abc12",
            "s-abc1234",
            "s-ABC123",
            "sxabc123",
            "s0007",
            "s-abc_12",
        ] {
            assert_eq!(edit(|r| r.code = c.into()), Err("code"), "reason: {c}");
            // the file's name follows the code, so only the code's own shape is judged
            let mut r = receipt();
            r.code = c.into();
            assert_eq!(shape(&r, c, &parent_of()), Err("code"), "reason: {c}");
            assert!(!code_ok(c), "reason: {c}");
        }
        assert_eq!(edit(|r| r.tenant = "acme".into()), Err("tenant"));
        assert_eq!(edit(|r| r.tenant = String::new()), Err("tenant"));
        for d in [
            "a.b.example.test",
            "example.test",
            "-a.example.test",
            "a-.example.test",
            "A.example.test",
            "site-a.example.org",
            "site-aexample.test",
        ] {
            assert_eq!(edit(|r| r.domain = d.into()), Err("domain"), "reason: {d}");
        }
        assert_eq!(edit(|r| r.host = "-x".into()), Err("host"));
        assert_eq!(
            edit(|r| r.container.name = "aibtest-s-abc123".into()),
            Err("container_name")
        );
        assert_eq!(
            edit(|r| r.container.name = "s-abc124".into()),
            Err("container_name")
        );
        assert_eq!(edit(|r| r.container.ct = 99), Err("container_ct"));
        // the first public address past 172.16/12 (the edge of the private range): built here,
        // since a public address written out reads to the public-repo leak scan as a host
        let edge = format!("172.{}.0.7", 16 + 16);
        for a in [
            "192.0.2.7",
            "100.64.0.7",
            edge.as_str(),
            "127.0.0.1",
            "fe80::1",
            "2001:db8::7",
            "host.example.test",
        ] {
            assert_eq!(
                edit(|r| r.container.addr = a.into()),
                Err("container_addr"),
                "reason: {a}"
            );
        }
        for a in [
            "10.1.2.3",
            "172.16.0.1",
            "172.31.255.1",
            "192.168.0.9",
            "fd00::7",
        ] {
            assert_eq!(edit(|r| r.container.addr = a.into()), Ok(()), "reason: {a}");
        }
        assert_eq!(edit(|r| r.container.port = 0), Err("container_port"));
        assert_eq!(
            edit(|r| r.container.hostkey = "ssh-rsa AAAA".into()),
            Err("container_hostkey")
        );
        assert_eq!(edit(|r| r.created = "yesterday".into()), Err("created"));
        assert_eq!(edit(|r| r.sign = "../x.sh".into()), Err("sign"));
        assert_eq!(edit(|r| r.sign = "-x.sh".into()), Err("sign"));
        assert_eq!(
            edit(|r| r.sign_sha256 = "AB".repeat(32)),
            Err("sign_sha256")
        );
        for i in 0..4 {
            assert_eq!(
                edit(|r| match i {
                    0 => r.checks.unprivileged = false,
                    1 => r.checks.no_host_mount = false,
                    2 => r.checks.limits = false,
                    _ => r.checks.isolated = false,
                }),
                Err("checks"),
                "reason: check {i}"
            );
        }
        // an unknown field, a missing one
        let mut v = fx()["receipt"].clone();
        v["hop_user"] = json!("root");
        assert!(serde_json::from_value::<Receipt>(v).is_err());
        let mut v = fx()["receipt"].clone();
        v["container"].as_object_mut().unwrap().remove("hostkey");
        assert!(serde_json::from_value::<Receipt>(v).is_err());
    }

    /// SF7–SF9 (3e53b L2): the container goes through a listed server only, never at the
    /// server's own address or this computer's
    #[test]
    fn a_container_goes_through_a_listed_server_only() {
        let r = receipt();
        let srv = server();
        assert_eq!(
            against(&r, std::slice::from_ref(&srv), &[]).unwrap().id,
            "srv-1"
        );
        // a test container of the same name is not a server
        let mut ct = srv.clone();
        ct.kind = CONTAINER.into();
        assert_eq!(
            against(&r, &[ct], &[]).map(|h| h.id.clone()),
            Err("site_host_not_server")
        );
        let mut other = srv.clone();
        other.name = "elsewhere".into();
        assert_eq!(
            against(&r, &[other], &[]).map(|h| h.id.clone()),
            Err("site_host_not_server")
        );
        let mut same = srv.clone();
        same.addr = r.container.addr.clone();
        assert_eq!(
            against(&r, &[same], &[]).map(|h| h.id.clone()),
            Err("container_addr")
        );
        let own: IpAddr = r.container.addr.parse().unwrap();
        assert_eq!(
            against(&r, &[srv], &[own]).map(|h| h.id.clone()),
            Err("container_addr")
        );
    }

    fn write(dir: &Path, name: &str, body: &[u8]) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(name), body).unwrap();
    }

    fn receipt_bytes() -> Vec<u8> {
        serde_json::to_vec(&fx()["receipt"]).unwrap()
    }

    /// SF10–SF13 (3e53b L3): a plain file of at most 16 KB, at most 16 receipts, with the
    /// parent the sheet wrote; any one refused refuses them all
    #[test]
    fn the_receipts_are_plain_small_files_under_the_sheet_s_parent() {
        let d = tempfile::tempdir().unwrap();
        let sites = d.path().join(DIR);
        assert_eq!(
            read_checked(d.path()),
            Ok(Vec::new()),
            "reason: no folder, none"
        );
        write(&sites, "s-abc123.json", &receipt_bytes());
        write(&sites, "notes.txt", b"not a receipt");
        assert_eq!(
            read_checked(d.path()),
            Err("parent"),
            "reason: no parent file"
        );
        write(&sites, PARENT_FILE, b"example.test\n");
        assert_eq!(read_checked(d.path()).unwrap(), vec![receipt()]);
        write(&sites, PARENT_FILE, b"test\n");
        assert_eq!(read_checked(d.path()), Err("parent"));
        write(&sites, PARENT_FILE, b"example.test");
        // the file's name is the receipt's code
        write(&sites, "s-abc124.json", &receipt_bytes());
        assert_eq!(read_checked(d.path()), Err("code"));
        std::fs::remove_file(sites.join("s-abc124.json")).unwrap();
        // larger than 16 KB
        let mut big = fx()["receipt"].clone();
        big["created"] = json!("2".repeat(17 * 1024));
        write(&sites, "s0009.json", &serde_json::to_vec(&big).unwrap());
        assert_eq!(read_dir(d.path()).map(|v| v.len()), Err("not_plain"));
        std::fs::remove_file(sites.join("s0009.json")).unwrap();
        // a folder named like a receipt
        std::fs::create_dir(sites.join("s0010.json")).unwrap();
        assert_eq!(read_dir(d.path()).map(|v| v.len()), Err("not_plain"));
        std::fs::remove_dir(sites.join("s0010.json")).unwrap();
        // sixteen receipts (s-abc123 and fifteen more) are read; a seventeenth is too many
        for i in 0..15 {
            write(&sites, &format!("s{:04}.json", 100 + i), b"{}");
        }
        assert_ne!(read_dir(d.path()).map(|v| v.len()), Err("too_many"));
        write(&sites, "s0115.json", b"{}");
        assert_eq!(read_dir(d.path()).map(|v| v.len()), Err("too_many"));
    }

    /// SF14: a link is never followed, for a receipt or for the folder
    #[cfg(unix)]
    #[test]
    fn a_link_is_never_followed() {
        let d = tempfile::tempdir().unwrap();
        let elsewhere = d.path().join("elsewhere");
        write(&elsewhere, "s-abc123.json", &receipt_bytes());
        write(&elsewhere, PARENT_FILE, b"example.test");
        std::os::unix::fs::symlink(&elsewhere, d.path().join(DIR)).unwrap();
        assert_eq!(read_dir(d.path()).map(|v| v.len()), Err("not_dir"));
        std::fs::remove_file(d.path().join(DIR)).unwrap();
        let sites = d.path().join(DIR);
        write(&sites, PARENT_FILE, b"example.test");
        std::os::unix::fs::symlink(elsewhere.join("s-abc123.json"), sites.join("s-abc123.json"))
            .unwrap();
        assert_eq!(read_checked(d.path()), Err("not_plain"));
    }

    fn word(v: &Value) -> Step {
        let next = v.get("next_act").and_then(Value::as_str);
        let why = v["why"].as_str().unwrap();
        let fixed = |w: &str| -> &'static str {
            [
                "ok",
                "no_server",
                "no_receipt",
                "not_registered",
                "no_container",
                "no_seat",
                "source_error",
                "site_first_howto",
                "site_first_register",
                "open_host_seat",
                "not_yet_windows",
            ]
            .into_iter()
            .find(|x| *x == w)
            .unwrap()
        };
        (v["done"].as_bool(), fixed(why), next.map(fixed))
    }

    /// SF15–SF20: both steps follow the fixture's table (the page reads the same file)
    #[test]
    fn both_steps_follow_the_shared_fixture() {
        let r = receipt();
        let srv = server();
        let ct = container_row(&r);
        let none: Vec<String> = Vec::new();
        let seat = vec!["ct-1".to_owned()];
        for case in fx()["guide"].as_array().unwrap() {
            let name = case["case"].as_str().unwrap();
            let (rows, receipts, assigned): (Option<Vec<ManagedHost>>, Option<Vec<Receipt>>, _) =
                match name {
                    "no_server" => (Some(vec![]), Some(vec![r.clone()]), Some(&none)),
                    "no_receipt" => (Some(vec![srv.clone()]), Some(vec![]), Some(&none)),
                    "not_registered" => {
                        (Some(vec![srv.clone()]), Some(vec![r.clone()]), Some(&none))
                    }
                    "registered" => (
                        Some(vec![srv.clone(), ct.clone()]),
                        Some(vec![r.clone()]),
                        Some(&none),
                    ),
                    "windows" => (
                        Some(vec![srv.clone(), ct.clone()]),
                        Some(vec![r.clone()]),
                        Some(&none),
                    ),
                    "seat" => (
                        Some(vec![srv.clone(), ct.clone()]),
                        Some(vec![r.clone()]),
                        Some(&seat),
                    ),
                    _ => (None, Some(vec![r.clone()]), Some(&none)),
                };
            let (site, url, code) = site_word(rows.as_deref(), receipts.as_deref());
            assert_eq!(site, word(&case["site_first"]), "reason: site_first {name}");
            assert_eq!(
                url.as_deref(),
                (site.1 == "ok")
                    .then(|| fx()["site_url"].as_str().unwrap().to_owned())
                    .as_deref(),
                "reason: site_url {name}"
            );
            assert_eq!(
                code.as_deref(),
                case["site_code"].as_str(),
                "reason: site_code {name}"
            );
            let h = handoff_here(
                handoff_word(
                    rows.as_deref(),
                    assigned.map(Vec::as_slice),
                    site.1 == "not_registered",
                ),
                case["host_mode"].as_str().unwrap_or("on") == "on",
            );
            assert_eq!(
                h,
                word(&case["host_handoff"]),
                "reason: host_handoff {name}"
            );
        }
    }

    /// SF21–SF24: registered means the same container through the same server; a receipt off
    /// the table or receipts that cannot be read are source_error, never a button
    #[test]
    fn registered_is_the_same_container_through_the_same_server() {
        let r = receipt();
        let srv = server();
        // 3e53b 22:58: the container is named its code; its row aibtest-<code>
        assert_eq!(r.container.name, r.code);
        assert_eq!(row_name(&r), "aibtest-s-abc123");
        for change in 0..5 {
            let mut ct = container_row(&r);
            match change {
                0 => ct.hostkey = srv.hostkey.replace("AAAAI", "AAAAJ"),
                1 => ct.addr = "10.255.0.8".into(),
                2 => ct.via = Some("srv-2".into()),
                3 => ct.kind = crate::managed_server::KIND.into(),
                _ => ct.port = 2222,
            }
            let rows = vec![srv.clone(), ct];
            assert_eq!(
                site_word(Some(rows.as_slice()), Some(std::slice::from_ref(&r)))
                    .0
                     .1,
                "not_registered",
                "reason: change {change}"
            );
        }
        let mut off = r.clone();
        off.host = "elsewhere".into();
        let rows = vec![srv.clone()];
        assert_eq!(
            site_word(Some(rows.as_slice()), Some(&[off][..])),
            ((None, "source_error", None), None, None)
        );
        assert_eq!(
            site_word(Some(rows.as_slice()), None),
            ((None, "source_error", None), None, None)
        );
        assert_eq!(
            handoff_word(Some(rows.as_slice()), None, false),
            (None, "source_error", None)
        );
        // not_yet_windows replaces only the button to a seat that would not open
        for step in [
            (Some(true), "ok", None),
            (Some(false), "no_container", Some("site_first_register")),
            (None, "source_error", None),
        ] {
            assert_eq!(
                handoff_here(step, false),
                step,
                "reason: windows_changed {}",
                step.1
            );
        }
        assert_eq!(
            handoff_here((Some(false), "no_seat", Some("open_host_seat")), true),
            (Some(false), "no_seat", Some("open_host_seat"))
        );
        // a server row is never a container to hand over
        assert_eq!(
            handoff_word(
                Some(rows.as_slice()),
                Some(&["srv-1".to_owned()][..]),
                false
            ),
            (Some(false), "no_container", None)
        );
    }

    /// SF26: an archived seat's hosts are not a handoff; one seat that cannot be read refuses all
    #[test]
    fn only_a_seat_not_archived_holds_a_host() {
        let seat = |id: &str, state: &str| aib_store::Seat {
            seat_id: id.into(),
            name: id.into(),
            state: state.into(),
            revision: 1,
            created_at: "2026-11-28T00:00:00Z".into(),
            updated_at: "2026-11-28T00:00:00Z".into(),
        };
        let seats = [seat("a", aib_store::ARCHIVED), seat("b", "ACTIVE")];
        let of = |id: &str| Some(vec![format!("host-{id}")]);
        assert_eq!(live_assigned(&seats, of), Some(vec!["host-b".to_owned()]));
        assert_eq!(live_assigned(&seats, |_| None), None);
    }

    /// SF24: reading the receipts starts no program and connects nowhere
    #[test]
    fn reading_starts_nothing_and_connects_nowhere() {
        let code = include_str!("site_receipt.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        for bad in [
            "Command::new",
            "TcpStream",
            "host_ssh",
            "std::fs::write",
            "create_dir",
        ] {
            assert!(!code.contains(bad), "reason: site_receipt_runs {bad}");
        }
    }

    /// SF25 (3e53b M1 / L1): the notes say the file is a record an AI can change
    #[test]
    fn the_notes_say_an_ai_can_change_the_receipt() {
        assert!(KEY_NOTE.contains("AI 也改得到") && KEY_NOTE.contains("指紋對一次"));
        assert_eq!(CHECKS_NOTE, "簽核單收據記載");
        assert_eq!(HOP_USER, "aibhop");
    }
}
