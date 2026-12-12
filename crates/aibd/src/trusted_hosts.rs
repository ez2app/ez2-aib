//! The pinned list of test machines aibd's delegated receipts may reach (ORDER-webonly-today
//! 第 5 項 G1; f1fae PLAN-trusted-delegate-hosts-token r1 §1, 5d33a PREREAD-trusted-g1g4 L1).
//!
//! - The list is `<aibd data>/trusted/hosts.json`, one entry per machine: `name`, `hostname`,
//!   `port`, `user`, `hostkey` (the whole public key line, not a fingerprint), `os`. JSON, not the
//!   plan's TOML: the workspace has no TOML crate and a new dependency is its own review.
//! - Every ssh aibd runs for a delegate is built here from that list only: `-F none` (no
//!   `~/.ssh/config`), the address spelled out, a known-hosts file aibd writes holding only the
//!   listed keys (looked up by the entry's name: `HostKeyAlias`), the global one off,
//!   `StrictHostKeyChecking=yes`, no proxy, no forwarding, `IdentitiesOnly` with aibd's own agent
//!   socket. Editing `~/.ssh/config` or `~/.ssh/known_hosts` changes nothing here.
//! - [`digest`] is what the T2 approval records; aibd compares it before each delegate and stops
//!   on a change (a guard against a mistaken edit, not a defence: the same account can write the
//!   file — GUIDE-same-user-ai-threat-model).
//!
//! This first slice only reads, checks and builds arguments; nothing connects yet.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;

pub const DIR: &str = "trusted";
pub const FILE: &str = "hosts.json";
/// The largest list file read.
const MAX_FILE: u64 = 64 * 1024;
/// At most this many machines.
pub const MAX_HOSTS: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)] // a proxy or jump field is refused, not ignored
pub struct TrustedHost {
    pub name: String,
    pub hostname: String,
    pub port: u16,
    pub user: String,
    pub hostkey: String,
    pub os: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct List {
    hosts: Vec<TrustedHost>,
}

pub(crate) fn name_ok(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !s.starts_with('-')
}

/// A host name or address: letters, digits, `.`, `-`, `:` (IPv6); never an option (`-…`).
pub(crate) fn hostname_ok(s: &str) -> bool {
    (1..=253).contains(&s.len())
        && s.as_bytes()[0] != b'-'
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-:".contains(&b))
}

pub(crate) fn user_ok(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.bytes()
            .next()
            .is_some_and(|b| b.is_ascii_lowercase() || b == b'_')
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-.".contains(&b))
}

/// `ssh-ed25519 <base64>` with nothing after it (a comment is dropped by the list's writer).
pub(crate) fn hostkey_ok(s: &str) -> bool {
    let mut p = s.split(' ');
    match (p.next(), p.next(), p.next()) {
        (Some("ssh-ed25519"), Some(k), None) => {
            (60..=120).contains(&k.len())
                && k.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b))
        }
        _ => false,
    }
}

/// Why `h` is refused, if it is.
pub fn check(h: &TrustedHost) -> Result<(), &'static str> {
    if !name_ok(&h.name) {
        return Err("name");
    }
    if !hostname_ok(&h.hostname) {
        return Err("hostname");
    }
    if h.port == 0 {
        return Err("port");
    }
    if !user_ok(&h.user) {
        return Err("user");
    }
    if !hostkey_ok(&h.hostkey) {
        return Err("hostkey");
    }
    if !matches!(h.os.as_str(), "mac" | "windows") {
        return Err("os");
    }
    Ok(())
}

/// The list in `bytes`: every entry must pass [`check`], names are distinct, at most
/// [`MAX_HOSTS`]; anything else refuses the whole file (a list half read is not pinned).
pub fn parse(bytes: &[u8]) -> Result<Vec<TrustedHost>, String> {
    let l: List = serde_json::from_slice(bytes).map_err(|e| format!("not a host list: {e}"))?;
    if l.hosts.is_empty() || l.hosts.len() > MAX_HOSTS {
        return Err(format!("1 to {MAX_HOSTS} machines"));
    }
    for (i, h) in l.hosts.iter().enumerate() {
        check(h).map_err(|f| format!("machine {i}: bad {f}"))?;
        if l.hosts[..i].iter().any(|o| o.name == h.name) {
            return Err(format!("machine {i}: name {} twice", h.name));
        }
    }
    Ok(l.hosts)
}

/// The list at `path`: a regular file (not a link) of at most 64 KB.
pub fn load(path: &Path) -> Result<(Vec<TrustedHost>, String), String> {
    let m = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !m.file_type().is_file() || m.len() > MAX_FILE {
        return Err("the host list is not a plain file of at most 64 KB".into());
    }
    let b = std::fs::read(path).map_err(|e| e.to_string())?;
    Ok((parse(&b)?, digest(&b)))
}

/// SHA-256 of the list file as read: what the T2 approval records.
pub fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The known-hosts file aibd writes beside the list: one line per machine, keyed by its name
/// (each ssh says `HostKeyAlias=<name>`), so nothing else is trusted for it.
pub fn known_hosts_text(hosts: &[TrustedHost]) -> String {
    hosts
        .iter()
        .map(|h| format!("{} {}\n", h.name, h.hostkey))
        .collect()
}

/// The null file for `GlobalKnownHostsFile` on this platform.
fn null_file() -> &'static str {
    if cfg!(windows) {
        "NUL"
    } else {
        "/dev/null"
    }
}

/// A path ssh takes as one word with nothing expanded: absolute, no blank, quote, `%` (ssh's
/// tokens), `$` or leading `~` (5d33a PREREAD-trustedhosts L1: a Windows user name with a blank).
/// Refused, not escaped: aibd picks these paths, so one that needs escaping is a wrong place.
pub fn path_ok(p: &Path) -> bool {
    let Some(s) = p.to_str() else {
        return false;
    };
    p.is_absolute()
        && !s.starts_with('~')
        && !s
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "%$\"'#".contains(c))
}

/// A path ssh reads as one option value, written in double quotes ([`ssh_quoted`]): absolute,
/// blanks allowed (a Mac's `~/Library/Application Support/…`, a Windows user name with a blank:
/// 3e53b / ebab8 11-28, widening 5d33a's one-word rule for blanks only). Still refused, not
/// escaped: a quote of either kind, a control character, `%` / `$` (ssh's expansions), `#`, a
/// leading `~`, and a backslash that ssh's word splitting would read as an escape (`\\`, or
/// one at the end, which would eat the closing quote).
pub fn config_path_ok(p: &Path) -> bool {
    let Some(s) = p.to_str() else {
        return false;
    };
    p.is_absolute()
        && !s.starts_with('~')
        && !s.ends_with('\\')
        && !s.contains("\\\\")
        && !s.chars().any(|c| c.is_control() || "%$\"'#".contains(c))
}

/// `p` as one ssh option value (`-o K="…"` or a config line): in double quotes, which ssh's
/// word splitting takes off. Only for a path [`config_path_ok`] passed.
pub fn ssh_quoted(p: &Path) -> String {
    format!("\"{}\"", p.display())
}

/// aibd's own key for a delegate: the one-use agent socket holding it and its public key file
/// (which tells ssh the one key to offer).
pub struct OwnKey<'a> {
    pub agent: &'a Path,
    pub public: &'a Path,
}

/// The ssh arguments for `h` (destination last; the command goes after them). `key` is aibd's
/// own key; `None` offers no key at all. `IdentityFile` is always set: with `IdentitiesOnly`
/// alone ssh still tries the account's `~/.ssh/id_*` (5d33a PREREAD-trustedhosts M1, measured on
/// 9.9p2 with `ssh -G`), which would log in with Andy's key past the receipt gate's `command=`.
pub fn ssh_args(
    h: &TrustedHost,
    known_hosts: &Path,
    key: Option<&OwnKey<'_>>,
    connect_s: u32,
) -> Result<Vec<String>, &'static str> {
    let mut paths = vec![known_hosts];
    if let Some(k) = key {
        paths.push(k.agent);
        paths.push(k.public);
    }
    if !paths.iter().all(|p| config_path_ok(p)) {
        return Err("path_not_one_word");
    }
    let shown = |p: Option<&Path>| p.map_or_else(|| "none".to_owned(), ssh_quoted);
    let mut a: Vec<String> = vec!["-F".into(), "none".into()];
    let opts = [
        format!("HostName={}", h.hostname),
        format!("Port={}", h.port),
        format!("User={}", h.user),
        format!("HostKeyAlias={}", h.name),
        format!("UserKnownHostsFile={}", ssh_quoted(known_hosts)),
        format!("GlobalKnownHostsFile={}", null_file()),
        "StrictHostKeyChecking=yes".into(),
        "UpdateHostKeys=no".into(),
        "ProxyCommand=none".into(),
        "ProxyJump=none".into(),
        "ForwardAgent=no".into(),
        "ForwardX11=no".into(),
        "ClearAllForwardings=yes".into(),
        "PermitLocalCommand=no".into(),
        "BatchMode=yes".into(),
        "IdentitiesOnly=yes".into(),
        format!("IdentityFile={}", shown(key.map(|k| k.public))),
        format!("IdentityAgent={}", shown(key.map(|k| k.agent))),
        format!("ConnectTimeout={connect_s}"),
    ];
    for o in opts {
        a.push("-o".into());
        a.push(o);
    }
    a.push("--".into());
    a.push(h.name.clone());
    Ok(a)
}

/// The ssh arguments for `h` with aibd's own key as a file (the first version of the
/// delegate key, 5d33a 11-21: `<data>/trusted/delegate_ed25519`, never under `~/.ssh`, never
/// in an agent). Everything [`ssh_args`] sets stays; the one key offered is this file and no
/// agent is asked (`IdentityAgent=none`, `IdentitiesOnly=yes`).
pub fn ssh_args_file_key(
    h: &TrustedHost,
    known_hosts: &Path,
    private_key: &Path,
    connect_s: u32,
) -> Result<Vec<String>, &'static str> {
    if !config_path_ok(private_key) {
        return Err("path_not_one_word");
    }
    let mut a = ssh_args(h, known_hosts, None, connect_s)?;
    let slot = a
        .iter_mut()
        .find(|w| *w == "IdentityFile=none")
        .ok_or("no_identity_option")?;
    *slot = format!("IdentityFile={}", ssh_quoted(private_key));
    Ok(a)
}

/// The key exchanges a customer's sealed key connects with (PLAN-onekey-per-customer §3): the
/// post-quantum hybrids only; a host that offers neither is not connected to, never a classical
/// exchange in their place.
pub const PQ_KEX: &str = "mlkem768x25519-sha256,sntrup761x25519-sha512@openssh.com";

/// The ssh arguments for `h` with a customer's sealed key (PLAN-onekey-per-customer §3): as
/// [`ssh_args_file_key`], but the key file is encrypted, so ssh asks for its passphrase once
/// (`BatchMode=no`, `NumberOfPasswordPrompts=1`) and gets it from aib-askpass (the caller sets
/// `SSH_ASKPASS` and `SSH_ASKPASS_REQUIRE=force`, stdin null). The public key is the only way
/// in (no password, no keyboard-interactive), and only [`PQ_KEX`] is offered.
pub fn ssh_args_sealed_key(
    h: &TrustedHost,
    known_hosts: &Path,
    private_key: &Path,
    connect_s: u32,
) -> Result<Vec<String>, &'static str> {
    let mut a = ssh_args_file_key(h, known_hosts, private_key, connect_s)?;
    let batch = a
        .iter_mut()
        .find(|w| *w == "BatchMode=yes")
        .ok_or("no_batch_option")?;
    *batch = "BatchMode=no".to_owned();
    let dest = a.split_off(a.len() - 2);
    for o in [
        "PreferredAuthentications=publickey".to_owned(),
        "PasswordAuthentication=no".to_owned(),
        "KbdInteractiveAuthentication=no".to_owned(),
        "NumberOfPasswordPrompts=1".to_owned(),
        format!("KexAlgorithms={PQ_KEX}"),
    ] {
        a.push("-o".into());
        a.push(o);
    }
    a.extend(dest);
    Ok(a)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;
    use serde_json::json;
    use std::path::PathBuf;

    const KEY: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";

    fn host(name: &str) -> serde_json::Value {
        json!({"name": name, "hostname": "192.0.2.10", "port": 22, "user": "receipts",
               "hostkey": KEY, "os": "mac"})
    }

    fn list(hosts: Vec<serde_json::Value>) -> Vec<u8> {
        serde_json::to_vec(&json!({ "hosts": hosts })).unwrap()
    }

    #[test]
    fn a_list_is_taken_whole_or_not_at_all() {
        let l = parse(&list(vec![host("lin"), host("mini")])).unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].hostname, "192.0.2.10");
        // one bad entry refuses the file
        let mut bad = host("x");
        bad["hostname"] = json!("-oProxyCommand=sh");
        assert!(
            parse(&list(vec![host("lin"), bad])).is_err(),
            "reason: option_host_taken"
        );
        assert!(
            parse(&list(vec![host("lin"), host("lin")])).is_err(),
            "reason: twice_taken"
        );
        assert!(parse(&list(vec![])).is_err(), "reason: empty_taken");
        let many: Vec<_> = (0..=MAX_HOSTS).map(|i| host(&format!("m{i}"))).collect();
        assert!(parse(&list(many)).is_err(), "reason: too_many_taken");
        // an unknown field (a proxy, a jump) is refused, not ignored
        let mut extra = host("lin");
        extra["jump"] = json!("bastion");
        assert!(
            parse(&list(vec![extra])).is_err(),
            "reason: unknown_field_taken"
        );
        assert!(parse(b"not json").is_err());
    }

    #[test]
    fn each_field_has_one_shape() {
        let ok: TrustedHost = serde_json::from_value(host("lin")).unwrap();
        assert_eq!(check(&ok), Ok(()));
        let with = |f: &str, v: serde_json::Value| {
            let mut h = host("lin");
            h[f] = v;
            check(&serde_json::from_value(h).unwrap())
        };
        assert_eq!(with("name", json!("Lin")), Err("name"));
        assert_eq!(with("name", json!("-x")), Err("name"));
        assert_eq!(with("hostname", json!("a b")), Err("hostname"));
        assert_eq!(with("hostname", json!("-oX=y")), Err("hostname"));
        assert_eq!(with("hostname", json!("-p2222")), Err("hostname"));
        assert_eq!(with("port", json!(0)), Err("port"));
        assert_eq!(with("user", json!("root;id")), Err("user"));
        assert_eq!(with("user", json!("-l")), Err("user"));
        assert_eq!(with("hostkey", json!("SHA256:abc")), Err("hostkey"));
        assert_eq!(
            with("hostkey", json!(format!("{KEY} comment"))),
            Err("hostkey")
        );
        assert_eq!(
            with("hostkey", json!(KEY.replace("ed25519", "rsa"))),
            Err("hostkey")
        );
        assert_eq!(with("os", json!("linux")), Err("os"));
        assert!(with("hostname", json!("2001:db8::1")).is_ok());
    }

    #[test]
    fn every_ssh_reads_only_the_list_and_trusts_only_its_keys() {
        let h: TrustedHost = serde_json::from_value(host("lin")).unwrap();
        // an absolute path on either platform (Windows has no root without a drive)
        let r = |s: &str| PathBuf::from(format!("{}{s}", if cfg!(windows) { "C:" } else { "" }));
        let (agent, public, known) = (r("/k/agent.sock"), r("/k/aibd.pub"), r("/k/known"));
        let own = OwnKey {
            agent: &agent,
            public: &public,
        };
        let a = ssh_args(&h, &known, Some(&own), 5).unwrap();
        assert_eq!(&a[..2], ["-F", "none"], "reason: ssh_config_read");
        let joined = a.join(" ");
        let wants = [
            "HostName=192.0.2.10".to_owned(),
            "Port=22".into(),
            "User=receipts".into(),
            "HostKeyAlias=lin".into(),
            format!("UserKnownHostsFile=\"{}\"", known.display()),
            "StrictHostKeyChecking=yes".to_owned(),
            "UpdateHostKeys=no".into(),
            "ProxyCommand=none".to_owned(),
            "ProxyJump=none".into(),
            "ForwardAgent=no".into(),
            "ClearAllForwardings=yes".into(),
            "PermitLocalCommand=no".into(),
            "BatchMode=yes".into(),
            "IdentitiesOnly=yes".into(),
            format!("IdentityAgent=\"{}\"", agent.display()),
            format!("IdentityFile=\"{}\"", public.display()),
            "ConnectTimeout=5".into(),
        ];
        for want in &wants {
            assert!(
                a.iter().any(|x| x == want),
                "reason: missing_{want} {joined}"
            );
        }
        assert!(
            a.iter().any(|x| x.starts_with("GlobalKnownHostsFile=")),
            "reason: global_known_hosts_read"
        );
        assert_eq!(
            &a[a.len() - 2..],
            ["--", "lin"],
            "reason: destination_not_last"
        );
        let none = ssh_args(&h, &known, None, 5).unwrap();
        assert!(
            none.iter().any(|x| x == "IdentityAgent=none"),
            "reason: default_agent_used"
        );
        // no key given: no ~/.ssh/id_* either (5d33a M1)
        assert!(
            none.iter().any(|x| x == "IdentityFile=none"),
            "reason: default_keys_tried"
        );
        // a path ssh would expand or that would break the quotes is refused (5d33a L1); a blank
        // is quoted, not refused (11-28)
        for bad in [
            r("/Users/A\"B/known"),
            r("/k/%h"),
            PathBuf::from("relative/known"),
            PathBuf::from("~/known"),
            r("/k/$HOME"),
        ] {
            assert_eq!(
                ssh_args(&h, &bad, None, 5),
                Err("path_not_one_word"),
                "reason: path_taken {}",
                bad.display()
            );
        }
        let spaced_pub = r("/Users/A B/Library/Application Support/app.Ez2.AIB/aibd.pub");
        let spaced = OwnKey {
            agent: &agent,
            public: &spaced_pub,
        };
        let a = ssh_args(&h, &known, Some(&spaced), 5).unwrap();
        assert!(
            a.iter()
                .any(|x| *x == format!("IdentityFile=\"{}\"", spaced_pub.display())),
            "reason: blank_path_not_quoted"
        );
        assert_eq!(known_hosts_text(&[h]), format!("lin {KEY}\n"));
    }

    #[test]
    fn the_list_is_a_plain_small_file_and_its_digest_changes_with_it() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join(FILE);
        let b = list(vec![host("lin")]);
        std::fs::write(&p, &b).unwrap();
        let (l, dg) = load(&p).unwrap();
        assert_eq!((l.len(), dg.len()), (1, 64));
        assert_eq!(dg, digest(&b));
        assert_ne!(
            digest(&list(vec![host("mini")])),
            dg,
            "reason: digest_blind"
        );
        std::fs::write(&p, vec![b' '; usize::try_from(MAX_FILE).unwrap() + 1]).unwrap();
        assert!(load(&p).is_err(), "reason: big_file_read");
        #[cfg(unix)]
        {
            let real = d.path().join("real.json");
            std::fs::write(&real, &b).unwrap();
            let link = d.path().join("link.json");
            std::os::unix::fs::symlink(&real, &link).unwrap();
            assert!(load(&link).is_err(), "reason: link_followed");
        }
    }

    /// 3e53b / ebab8 11-28: a Mac's aibd folder is under `Application Support` and a Windows
    /// user name may hold a blank; such a path is taken, quoted, and nothing else is.
    #[test]
    fn a_path_with_a_blank_is_quoted_and_a_quote_is_refused() {
        let r = |s: &str| PathBuf::from(format!("{}{s}", if cfg!(windows) { "C:" } else { "" }));
        let mac = r("/Users/First Last/Library/Application Support/app.Ez2.AIB/run/hk/kh-01");
        assert!(config_path_ok(&mac), "reason: blank_refused");
        assert_eq!(ssh_quoted(&mac), format!("\"{}\"", mac.display()));
        if cfg!(windows) {
            assert!(config_path_ok(Path::new(
                r"C:\Users\First Last\AppData\Local\Ez2\AIB\run\hk\kh-01"
            )));
        }
        for bad in [
            r("/a\"b"),
            r("/a'b"),
            r("/a%h"),
            r("/a$HOME"),
            r("/a#b"),
            r("/a\nb"),
            r("/a\\"),
            r("/a\\\\b"),
            PathBuf::from("~/k"),
            PathBuf::from("rel/k"),
        ] {
            assert!(!config_path_ok(&bad), "reason: taken {bad:?}");
        }
    }

    /// ssh itself reads the quoted values back as one path each (`ssh -G`, nothing connects):
    /// unquoted, a key path with a blank is "extra arguments" to ssh.
    #[cfg(unix)]
    #[test]
    fn ssh_reads_a_quoted_path_with_a_blank_as_one_path() {
        let d = tempfile::tempdir().unwrap();
        let base = d
            .path()
            .join("Library")
            .join("Application Support")
            .join("app.Ez2.AIB");
        let (kh, key) = (base.join("known hosts"), base.join("delegate key"));
        let l = parse(&list(vec![host("lin")])).unwrap();
        let a = ssh_args_file_key(&l[0], &kh, &key, 20).unwrap();
        let o = std::process::Command::new("/usr/bin/ssh")
            .arg("-G")
            .args(&a)
            .env_clear()
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&o.stdout);
        assert!(
            o.status.success(),
            "reason: ssh_refused {}",
            String::from_utf8_lossy(&o.stderr)
        );
        assert!(
            out.lines()
                .any(|l| l == format!("identityfile {}", key.display())),
            "reason: key_path_split {out}"
        );
        assert!(
            out.lines()
                .any(|l| l == format!("userknownhostsfile {}", kh.display())),
            "reason: known_hosts_path_split {out}"
        );
    }

    #[test]
    fn the_file_key_is_the_one_key_offered_and_no_agent_is_asked() {
        let l = parse(&list(vec![host("lin")])).unwrap();
        let kh = PathBuf::from(if cfg!(windows) { "C:\\d\\kh" } else { "/d/kh" });
        let key = PathBuf::from(if cfg!(windows) {
            "C:\\d\\trusted\\delegate_ed25519"
        } else {
            "/d/trusted/delegate_ed25519"
        });
        let a = ssh_args_file_key(&l[0], &kh, &key, 20).unwrap();
        let has = |o: &str| a.windows(2).any(|w| w[0] == "-o" && w[1] == o);
        assert!(
            has(&format!("IdentityFile=\"{}\"", key.display())),
            "reason: key_not_offered"
        );
        assert!(has("IdentityAgent=none"), "reason: agent_asked");
        assert!(has("IdentitiesOnly=yes"));
        assert!(has("ForwardAgent=no") && has("ClearAllForwardings=yes"));
        assert!(!a.iter().any(|w| w == "IdentityFile=none"));
        assert_eq!(&a[..2], ["-F", "none"]);
        assert_eq!(a.last().map(String::as_str), Some("lin"));
        // a key path that would break the quotes is refused, not escaped
        let bad = PathBuf::from(if cfg!(windows) {
            "C:\\d\"x\\k"
        } else {
            "/d\"x/k"
        });
        assert_eq!(
            ssh_args_file_key(&l[0], &kh, &bad, 20),
            Err("path_not_one_word")
        );
    }

    /// PLAN-onekey-per-customer T4: a customer's sealed key is the one key offered, its
    /// passphrase asked once, the public key the only way in, post-quantum exchanges only.
    #[test]
    fn a_sealed_key_connects_by_its_key_alone_and_post_quantum_only() {
        let l = parse(&list(vec![host("lin")])).unwrap();
        let kh = PathBuf::from(if cfg!(windows) { "C:\\d\\kh" } else { "/d/kh" });
        let key = PathBuf::from(if cfg!(windows) {
            "C:\\d\\trusted\\ez2host-aibtest_ed25519"
        } else {
            "/d/trusted/ez2host-aibtest_ed25519"
        });
        let a = ssh_args_sealed_key(&l[0], &kh, &key, 20).unwrap();
        let has = |o: &str| a.windows(2).any(|w| w[0] == "-o" && w[1] == o);
        assert!(has("BatchMode=no"), "reason: batch_mode_kept");
        assert!(!has("BatchMode=yes"), "reason: batch_mode_kept");
        assert!(
            has(&format!("KexAlgorithms={PQ_KEX}")),
            "reason: classical_exchange_allowed"
        );
        assert!(
            has(&format!("IdentityFile=\"{}\"", key.display())),
            "reason: key_not_offered"
        );
        assert!(
            has("PreferredAuthentications=publickey"),
            "reason: other_auth"
        );
        assert!(has("PasswordAuthentication=no"), "reason: other_auth");
        assert!(has("KbdInteractiveAuthentication=no"), "reason: other_auth");
        assert!(has("NumberOfPasswordPrompts=1"), "reason: prompts");
        assert!(has("IdentityAgent=none") && has("IdentitiesOnly=yes"));
        assert_eq!(
            &a[a.len() - 2..],
            ["--", "lin"],
            "reason: destination_not_last"
        );
        // the classical file-key arguments are unchanged beside it
        let plain = ssh_args_file_key(&l[0], &kh, &key, 20).unwrap();
        let plain_has = |o: &str| plain.windows(2).any(|w| w[0] == "-o" && w[1] == o);
        assert!(
            plain_has("BatchMode=yes") && !plain.iter().any(|w| w.starts_with("KexAlgorithms"))
        );
    }
}
