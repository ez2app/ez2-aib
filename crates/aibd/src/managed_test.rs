//! Test machines handed to a partner (DESIGN-hostmode-3e53b-1123 §13 r5: 13.3, 13.7, 13.8; f163c
//! pre-read 745d1341 passed, 13.7 0/0/3/0; Andy 11-23 06:0x「把測試機交給夥伴管」).
//!
//! First slice, the deciding only: which of the machines aibd already trusts are offered, what the
//! page is told about them, and which one an add names. The managed_hosts table, the verification
//! window, the partner's key and host_exec are the next slices.
//!
//! - Candidates come only from aibd's own pinned list (`<data>/trusted/hosts.json`, written only
//!   through the owner's fingerprint by `receipt.host_add`, host key pinned), never from
//!   `~/.ez2-aib/hosts.json` or `~/.ssh/config`, which anything running as this account can write.
//! - A machine whose address is this computer, or one aibd never connects to
//!   ([`crate::host_addr::classify`]), is listed as refused and cannot be added; a `HostName` that
//!   is not an address literal is refused too (the first version resolves nothing for a partner).
//! - The page is told a name, the OS, whether it is already handed over and why not, never the
//!   address, the user or a key path (13.3, HM14); those are shown only in the verification window.
//! - An add names a machine of that list (`from: "trusted"`); a name that is not on it, a server's
//!   (a production server …) included, is `host_not_in_list` (HM15).

use crate::host_addr::{classify, Class};
use crate::trusted_hosts::TrustedHost;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

/// What a managed host is (13.2): only aibd writes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Test,
    Server,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Test => "test",
            Kind::Server => "server",
        }
    }
}

/// Where a managed host's row came from (13.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Trusted,
    Manual,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Source::Trusted => "trusted",
            Source::Manual => "manual",
        }
    }
}

/// Why a trusted machine cannot be handed to a partner, or `None`.
pub fn refused(h: &TrustedHost, own: &[IpAddr]) -> Option<&'static str> {
    // this computer's addresses not read: refuse rather than take one of them as a LAN machine
    // (c2f0b PREREAD-egress-chain E5)
    if own.is_empty() {
        return Some("interfaces_unreadable");
    }
    let Ok(ip) = h.hostname.parse::<IpAddr>() else {
        return Some("not_an_address");
    };
    match classify(ip, own) {
        Class::Own(_) => Some("this_computer"),
        Class::Refuse(why) => Some(why),
        Class::Private | Class::Public => None,
    }
}

/// `managed_host_candidates {kind:"test"}`: name, os, already handed over, refused why. No
/// address, user, port or key.
pub fn candidates(trusted: &[TrustedHost], own: &[IpAddr], managed: &[&str]) -> serde_json::Value {
    let items: Vec<serde_json::Value> = trusted
        .iter()
        .map(|h| {
            let mut v = serde_json::json!({
                "name": h.name,
                "os": h.os,
                "already": managed.contains(&h.name.as_str()),
            });
            if let Some(why) = refused(h, own) {
                v["refused"] = serde_json::json!(why);
            }
            v
        })
        .collect();
    // the page reads `hosts` (ws.js hsCandLoad, IFACE-host-handoff-c2f0b-1128)
    serde_json::json!({ "hosts": items })
}

/// `managed_host_add {from:"trusted", name}`: the trusted row it names, or why not.
pub fn from_trusted<'a>(
    trusted: &'a [TrustedHost],
    own: &[IpAddr],
    name: &str,
) -> Result<&'a TrustedHost, &'static str> {
    let h = trusted
        .iter()
        .find(|h| h.name == name)
        .ok_or("host_not_in_list")?;
    match refused(h, own) {
        Some(_) => Err("host_addr_refused"),
        None => Ok(h),
    }
}

/// B3 slice 2 (13.7 / 13.8 L5 L6): run through the owner's login by `/bin/sh` on the test
/// machine, like `test_host_add`'s fixed commands. What the partner's line replaces nothing on:
/// the machine's `~/.ssh/authorized_keys` as it is now (at most 60 KB, under what aibd reads of an answer), for the snapshot taken
/// before the line is written.
pub const AK_READ: &str = r#"F="$HOME/.ssh/authorized_keys"
if [ -f "$F" ]; then head -c 60000 "$F"; fi
exit 0"#;

/// Add the partner line read from standard input once; prints `ADDED <n>`. Only the whole
/// partner shape is written (HM17 on the machine's side too, 3e53b N1 on 358528e996): the
/// fixed options, `from="<address>"`, then one space, `ssh-ed25519 <base64>` and the
/// `aib-partner` mark, nothing in between (a later option would override an earlier `no-*`).
pub const PARTNER_ADD: &str = r#"IFS= read -r L || exit 3
P="no-agent-forwarding,no-port-forwarding,no-X11-forwarding,no-user-rc,from=\""
case "$L" in "$P"*) ;; *) exit 3;; esac
R="${L#"$P"}"
A="${R%%\"*}"
case "$A" in ""|*[!0-9A-Fa-f.:]*) exit 3;; esac
R="${R#"$A"}"
case "$R" in "\" ssh-ed25519 "*" aib-partner") ;; *) exit 3;; esac
B="${R#"\" ssh-ed25519 "}"
B="${B%" aib-partner"}"
case "$B" in ""|*[!A-Za-z0-9+/=]*) exit 3;; esac
umask 077
mkdir -p "$HOME/.ssh" && chmod 700 "$HOME/.ssh" || exit 4
F="$HOME/.ssh/authorized_keys"
touch "$F" || exit 4
if [ -s "$F" ] && [ -n "$(tail -c1 "$F")" ]; then printf "\n" >> "$F" || exit 4; fi
grep -qxF -- "$L" "$F" || printf "%s\n" "$L" >> "$F" || exit 4
chmod 600 "$F" || exit 4
echo "ADDED $(grep -cxF -- "$L" "$F")""#;

/// Take every `aib-partner` line of the partner key read from standard input
/// (`ssh-ed25519 <base64>`) out of `~/.ssh/authorized_keys`, keep every other line, then print
/// `REMOVED <such lines left>` (0 is success) and what the file holds now (at most 60 KB, under what aibd reads of an answer), for
/// the comparison with the snapshot (L6).
pub const PARTNER_REMOVE: &str = r#"IFS= read -r K || exit 3
case "$K" in "ssh-ed25519 "*) ;; *) exit 3;; esac
case "$K" in *" "*" "*) exit 3;; esac
F="$HOME/.ssh/authorized_keys"
[ -f "$F" ] || { echo "REMOVED 0"; exit 0; }
M=" $K aib-partner"
T="$F.aib.$$"
grep -vF -- "$M" "$F" > "$T"
r=$?
[ "$r" -le 1 ] || { rm -f "$T"; exit 4; }
chmod 600 "$T" && mv "$T" "$F" || { rm -f "$T"; exit 4; }
echo "REMOVED $(grep -cF -- "$M" "$F")"
head -c 60000 "$F""#;

/// [`PARTNER_REMOVE`]'s answer: what the file holds after the removal, or `None` when a
/// partner line is left (or the answer is not that shape).
pub fn removed_then_file(out: &str) -> Option<&str> {
    let (first, rest) = out.split_once('\n').unwrap_or((out, ""));
    (first.trim() == "REMOVED 0").then_some(rest)
}

/// `ssh-ed25519 <base64>` of a public key line, its comment dropped (what a partner line holds
/// and what [`PARTNER_REMOVE`] is given).
pub fn key_words(public_line: &str) -> Option<String> {
    let mut w = public_line.split_whitespace();
    match (w.next(), w.next()) {
        (Some("ssh-ed25519"), Some(b)) if valid_b64_key(b) => Some(format!("ssh-ed25519 {b}")),
        _ => None,
    }
}

/// The only kind of managed host that is ever offered, assigned to a seat or run on (3e53b
/// PRE-READ-host-b2b4 r1, ebab8 11-28 21:50): a test container this flow made. A closed
/// comparison: every other kind, `server` (the host it runs on) included, is never one.
pub const KIND_TEST_CONTAINER: &str = "test_container";

/// Whether a managed host of `kind` may be handed to a partner (offered, assigned, run on).
pub fn handoff_target(kind: &str) -> bool {
    kind == KIND_TEST_CONTAINER
}

/// Where a row a partner is given now came from: a person added it (`trusted`, `manual`). A site's
/// container (`site`, registered by the open-a-site flow, also before this release) and any source
/// this aibd does not know are not given (5b560 12-11, from the owner's rule that an AI gets no
/// command line of a host or a container): not at the open, the reopen, or any run.
pub const PARTNER_SOURCES: [&str; 2] = ["trusted", "manual"];
/// The one word for such a row.
pub const SITE_CLOSED: &str = "host_site_container_closed";

/// Whether `h` may be given to a partner by where it came from ([`PARTNER_SOURCES`]).
pub fn partner_source(h: &aib_store::managed_test::ManagedHost) -> bool {
    PARTNER_SOURCES.contains(&h.source.as_str())
}

pub const PARTNER_KEY_FILE: &str = "partner_test_ed25519";
pub const PARTNER_TAG: &str = "aib-partner";

/// HM19: dedicated private key path for `kind=test` (`<data>/trusted/partner_test_ed25519`).
pub fn partner_key_path(data: &Path) -> PathBuf {
    data.join("trusted").join(PARTNER_KEY_FILE)
}

/// HM19: `-i <key>` argument pair for `kind=test` `host_exec`.
pub fn test_host_identity_args(data: &Path) -> [String; 2] {
    [
        "-i".to_owned(),
        partner_key_path(data).to_string_lossy().into_owned(),
    ]
}

/// Check that `partner_test_ed25519` exists as a regular file with `0600` permissions on Unix
/// (or owner-only DACL on Windows).
pub fn partner_key_perms_ok(path: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    if !meta.file_type().is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o777 == 0o600
    }
    #[cfg(windows)]
    {
        crate::platform::windows::verify_owner_only(path).is_ok()
    }
    #[cfg(not(any(unix, windows)))]
    {
        false
    }
}

/// The partner key's `.pub` line as the system's ssh-keygen writes it for this key:
/// `ssh-ed25519 <base64> aib-partner`.
fn partner_public_ok(line: &str) -> bool {
    let mut w = line.trim_end().split(' ');
    let (kind, blob, comment, more) = (w.next(), w.next(), w.next(), w.next());
    kind == Some("ssh-ed25519")
        && blob.is_some_and(|b| (40..=120).contains(&b.len()) && valid_b64_key(b))
        && comment == Some(PARTNER_TAG)
        && more.is_none()
}

/// n=62 site take-back: the partner key's `.pub` line as it is now, never made (a take-back of a
/// key that is not there has nothing to take back: `no_partner_key`); the same checks as
/// [`ensure_partner_key`] (owner-only plain file, this key's shape). Only the `.pub` is read.
pub fn partner_public_now(data: &Path) -> Result<String, &'static str> {
    let key = partner_key_path(data);
    let public = key.with_file_name(format!("{PARTNER_KEY_FILE}.pub"));
    // written unlike ensure_partner_key's two lines, which knives-host-b3-1-c2f0b.sh HB3 / HB5
    // pin as found once
    std::fs::symlink_metadata(&key).map_err(|_| "no_partner_key")?;
    partner_key_perms_ok(&key)
        .then_some(())
        .ok_or("key_unsafe")?;
    let line = std::fs::read_to_string(&public).map_err(|_| "bad_public_key")?;
    if !partner_public_ok(&line) {
        return Err("bad_public_key");
    }
    Ok(line.trim_end().to_owned())
}

/// B3 slice 1 (3e53b Q3, PRE-READ-host-b2b4-3e53b-1128): the partner key's public line, the
/// pair made once by the system's ssh-keygen (absolute path, argv fixed, no passphrase: aibd
/// uses it unattended). It is made only when neither file is there (a `.pub` left alone is
/// `partner_key_half`, never overwritten); after that only a plain owner-only file is used
/// (`key_unsafe`), and only a `.pub` of this key's shape is read (`bad_public_key`).
pub fn ensure_partner_key(data: &Path, keygen: &Path) -> Result<String, &'static str> {
    static PARTNER_KEY_SETUP: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _setup = PARTNER_KEY_SETUP.lock().map_err(|_| "store")?;
    let key = partner_key_path(data);
    let public = key.with_file_name(format!("{PARTNER_KEY_FILE}.pub"));
    if std::fs::symlink_metadata(&key).is_err() {
        if std::fs::symlink_metadata(&public).is_ok() {
            return Err("partner_key_half");
        }
        let dir = key.parent().ok_or("keygen_failed")?;
        std::fs::create_dir_all(dir).map_err(|_| "keygen_failed")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
        }
        let made = crate::host_ssh::system_env(&mut std::process::Command::new(keygen))
            .args(["-q", "-t", "ed25519", "-N", "", "-C", PARTNER_TAG, "-f"])
            .arg(&key)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !made {
            return Err("keygen_failed");
        }
        // 3e53b REVIEW-hostb3 N1: Windows ssh-keygen leaves the folder's inherited ACL on the
        // file; narrow it to the owner before it is checked (UNVERIFIED on Windows hardware)
        #[cfg(windows)]
        crate::platform::windows::restrict_file(&key).map_err(|e| {
            tracing::warn!(key = "partner", step = "restrict_file", error = %e, "key_unsafe");
            "key_unsafe"
        })?;
    }
    if !partner_key_perms_ok(&key) {
        // which check said no, and on Windows the access list it saw (HANDIN-hostwin4 r10)
        #[cfg(windows)]
        if let Err(e) = crate::platform::windows::verify_owner_only(&key) {
            tracing::warn!(key = "partner", step = "verify_owner_only", error = %e, "key_unsafe");
        }
        return Err("key_unsafe");
    }
    let line = std::fs::read_to_string(&public).map_err(|_| "bad_public_key")?;
    if !partner_public_ok(&line) {
        return Err("bad_public_key");
    }
    Ok(line.trim_end().to_owned())
}

pub fn valid_b64_key(b64: &str) -> bool {
    !b64.is_empty()
        && b64
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
}

/// Format a partner `authorized_keys` line:
/// `no-agent-forwarding,no-port-forwarding,no-X11-forwarding,no-user-rc,from="<from_ip>" <pubkey> aib-partner`
pub fn format_partner_line(from_ip: &str, pubkey: &str) -> Result<String, &'static str> {
    let parsed_ip: std::net::IpAddr = from_ip.parse().map_err(|_| "bad_partner_line_ip")?;
    if pubkey.contains(['\n', '\r']) {
        return Err("bad_partner_line_input");
    }
    let mut fields = pubkey.split_whitespace();
    let (Some("ssh-ed25519"), Some(b64), None) = (fields.next(), fields.next(), fields.next())
    else {
        return Err("bad_partner_line_pubkey");
    };
    if !valid_b64_key(b64) {
        return Err("bad_partner_line_pubkey");
    }
    Ok(format!(
        "no-agent-forwarding,no-port-forwarding,no-X11-forwarding,no-user-rc,from=\"{parsed_ip}\" ssh-ed25519 {b64} {PARTNER_TAG}"
    ))
}

/// HM17: strictly validate a partner `authorized_keys` line (exact 3 forwarding restrictions +
/// `no-user-rc`, `from="<IpAddr>"`, no `command=`, `ssh-ed25519` key, trailing `aib-partner`).
pub fn valid_partner_line(line: &str) -> bool {
    if line.contains('\n') || line.contains('\r') {
        return false;
    }
    let Some((opts, rest)) = line.split_once(' ') else {
        return false;
    };
    let parts: Vec<&str> = opts.split(',').collect();
    if parts.len() != 5 {
        return false;
    }
    if parts[0] != "no-agent-forwarding"
        || parts[1] != "no-port-forwarding"
        || parts[2] != "no-X11-forwarding"
        || parts[3] != "no-user-rc"
    {
        return false;
    }
    if !parts[4].starts_with("from=\"") || !parts[4].ends_with('"') || parts[4].len() <= 7 {
        return false;
    }
    let ip_str = &parts[4][6..parts[4].len() - 1];
    if ip_str.parse::<std::net::IpAddr>().is_err() {
        return false;
    }
    if opts.contains("command=") {
        return false;
    }
    let mut fields = rest.split_whitespace();
    let Some(alg) = fields.next() else {
        return false;
    };
    let Some(b64) = fields.next() else {
        return false;
    };
    let Some(tag) = fields.next() else {
        return false;
    };
    alg == "ssh-ed25519" && valid_b64_key(b64) && tag == PARTNER_TAG && fields.next().is_none()
}

fn line_sha(line: &str) -> String {
    let d = Sha256::digest(line.as_bytes());
    d.iter().map(|b| format!("{b:02x}")).collect()
}

/// HM18: snapshot normalized non-empty lines of `~/.ssh/authorized_keys` as SHA-256 hex hashes.
pub fn snapshot_lines(authorized_keys: &str) -> Vec<String> {
    authorized_keys
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(line_sha)
        .collect()
}

/// Outcome status of revoking partner access: blocks `"completed"` when non-partner keys
/// were added during handoff so a human must decide whether to keep or delete them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevokeStatus {
    Completed,
    PendingHumanDecision,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevokeOutcome {
    pub remaining: String,
    pub added: Vec<String>,
    pub status: RevokeStatus,
}

impl RevokeOutcome {
    pub fn event_payload(&self, host_name: &str) -> serde_json::Value {
        serde_json::json!({
            "host": host_name,
            "status": match self.status {
                RevokeStatus::Completed => "completed",
                RevokeStatus::PendingHumanDecision => "pending_human_decision",
            },
            "added_count": self.added.len(),
            "added_lines": self.added,
        })
    }
}

/// HM18: revoke partner lines (`aib-partner`) and return [`RevokeOutcome`].
/// If non-partner lines were added during handoff, `status` is `PendingHumanDecision`
/// (never marks `"completed"` silently).
pub fn revoke_and_diff(authorized_keys: &str, before_hashes: &[String]) -> RevokeOutcome {
    let before: BTreeSet<&str> = before_hashes.iter().map(String::as_str).collect();
    let mut kept = Vec::new();
    let mut added = Vec::new();
    for raw in authorized_keys.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if valid_partner_line(trimmed) {
            continue;
        }
        let h = line_sha(trimmed);
        if !before.contains(h.as_str()) {
            added.push(trimmed.to_owned());
        }
        kept.push(raw);
    }
    let remaining = if kept.is_empty() {
        String::new()
    } else {
        format!("{}\n", kept.join("\n"))
    };
    let status = if added.is_empty() {
        RevokeStatus::Completed
    } else {
        RevokeStatus::PendingHumanDecision
    };
    RevokeOutcome {
        remaining,
        added,
        status,
    }
}

/// The SSH private key a host seat uses for a host kind: a handoff target ([`handoff_target`])
/// uses `partner_test_ed25519`; any other kind gets none (3e53b B3-2 r2 N1: a server is only
/// checked with its own reach key, never through this, and never with `delegate_ed25519`).
pub fn key_for_kind(data: &Path, kind: &str) -> Option<PathBuf> {
    handoff_target(kind).then(|| partner_key_path(data))
}

/// Persist the pre-handoff `~/.ssh/authorized_keys` line-hash snapshot in `aib_store`.
pub fn save_snapshot(
    db: &aib_store::MessageDb,
    host_name: &str,
    authorized_keys: &str,
    now: i64,
) -> Result<(), aib_store::StoreError> {
    let lines = snapshot_lines(authorized_keys);
    db.test_host_snapshot_set(host_name, &lines, now)
}

/// Load the stored snapshot, revoke partner lines, return [`RevokeOutcome`],
/// and delete the snapshot row only when [`RevokeStatus::Completed`].
pub fn revoke_and_diff_from_db(
    db: &aib_store::MessageDb,
    host_name: &str,
    authorized_keys: &str,
) -> Result<RevokeOutcome, aib_store::StoreError> {
    let before = db.test_host_snapshot_get(host_name)?.unwrap_or_default();
    let res = revoke_and_diff(authorized_keys, &before);
    if res.status == RevokeStatus::Completed {
        let _ = db.test_host_snapshot_del(host_name)?;
    }
    Ok(res)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    fn host(name: &str, hostname: &str) -> TrustedHost {
        TrustedHost {
            name: name.into(),
            hostname: hostname.into(),
            port: 22,
            user: "tester".into(),
            hostkey: "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExample".into(),
            os: "mac".into(),
        }
    }

    fn list() -> Vec<TrustedHost> {
        vec![
            host("andymini", "100.64.0.9"),
            host("lin-macmini", "192.168.1.20"),
            host("pro16", "127.0.0.1"),
            host("self-lan", "192.168.1.9"),
            host("named", "andymini.local"),
        ]
    }

    /// B3 slice 2: the partner scripts as `/bin/sh` runs them on a home of their own: the line
    /// goes in once and only in the partner shape; taking it away keeps every other line and
    /// says what is left, so a line added in between is listed (HM18).
    #[cfg(unix)]
    #[test]
    fn the_partner_line_goes_in_once_and_comes_out_alone() {
        use std::io::Write;
        const K: &str =
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIPartnerPartnerPartnerPartnerPartnerAB";
        let home = tempfile::tempdir().unwrap();
        let ssh = home.path().join(".ssh");
        std::fs::create_dir_all(&ssh).unwrap();
        let file = ssh.join("authorized_keys");
        std::fs::write(&file, "ssh-rsa AAAA owner").unwrap(); // no last newline
        let run = |script: &str, input: &str| {
            let mut c = std::process::Command::new("/bin/sh")
                .arg("-c")
                .arg(script)
                .env_clear()
                .env("HOME", home.path())
                .env("PATH", "/usr/bin:/bin")
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            c.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
            let o = c.wait_with_output().unwrap();
            (
                o.status.code(),
                String::from_utf8_lossy(&o.stdout).into_owned(),
            )
        };
        let before = run(AK_READ, "").1;
        assert_eq!(before, "ssh-rsa AAAA owner");
        let line = format_partner_line("192.0.2.9", K).unwrap();
        assert_eq!(
            run(PARTNER_ADD, &format!("{line}\n")),
            (Some(0), "ADDED 1\n".to_owned())
        );
        assert_eq!(
            run(PARTNER_ADD, &format!("{line}\n")),
            (Some(0), "ADDED 1\n".to_owned()),
            "reason: partner_added_twice"
        );
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            format!("ssh-rsa AAAA owner\n{line}\n"),
            "reason: glued_to_the_last_line"
        );
        for bad in [
            format!("command=\"/bin/sh\",{line}"),
            line.replace("no-agent-forwarding,", ""),
            line.replace(" aib-partner", " other"),
            line.replace("no-user-rc,", "no-user-rc,command=\"x\","),
            "ssh-rsa AAAA evil aib-partner".to_owned(),
            line.replacen("\" ssh-ed25519", "\",command=\"x\" ssh-ed25519", 1),
            line.replacen("\" ssh-ed25519", "\",permitopen=\"x:1\" ssh-ed25519", 1),
            line.replacen("\" ssh-ed25519", "\",port-forwarding ssh-ed25519", 1),
            line.replacen("\" ssh-ed25519", "\",agent-forwarding,pty ssh-ed25519", 1),
            line.replacen("192.0.2.9", "192.0.2.9,10.0.0.1", 1),
            line.replacen(" aib-partner", " x aib-partner", 1),
        ] {
            assert_eq!(
                run(PARTNER_ADD, &format!("{bad}\n")).0,
                Some(3),
                "reason: other_shape_added {bad}"
            );
        }
        // the partner adds a line of its own in between
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&file)
            .unwrap();
        writeln!(f, "ssh-ed25519 AAAAPARTNERSOWN mine").unwrap();
        drop(f);
        let (rc, out) = run(PARTNER_REMOVE, &format!("{K}\n"));
        assert_eq!(rc, Some(0));
        let now = removed_then_file(&out).expect("reason: not_removed");
        assert_eq!(
            now,
            "ssh-rsa AAAA owner\nssh-ed25519 AAAAPARTNERSOWN mine\n"
        );
        let r = revoke_and_diff(now, &snapshot_lines(&before));
        assert_eq!(
            r.added,
            vec!["ssh-ed25519 AAAAPARTNERSOWN mine".to_owned()],
            "reason: added_line_not_listed"
        );
        assert_eq!(
            removed_then_file("REMOVED 1\nx"),
            None,
            "reason: left_line_taken_as_removed"
        );
        assert_eq!(
            run(PARTNER_REMOVE, "ssh-ed25519 A B C\n").0,
            Some(3),
            "reason: any_key_taken"
        );
        assert_eq!(key_words(&format!("{K} aib-partner")).as_deref(), Some(K));
    }

    /// B3 slice 1 (3e53b Q3): the partner pair is made once by the keygen it is given, with
    /// aib-partner as its comment; an open key, a stray `.pub` or a failed keygen is refused.
    #[cfg(unix)]
    #[test]
    fn the_partner_key_is_made_once_and_only_a_private_file_is_used() {
        use std::os::unix::fs::PermissionsExt;
        const PUB: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIPartnerPartnerPartnerPartnerPartnerAB aib-partner";
        let d = tempfile::tempdir().unwrap();
        let tools = tempfile::tempdir().unwrap();
        let keygen = tools.path().join("keygen");
        std::fs::write(
            &keygen,
            format!("#!/bin/sh\nfor f; do :; done\numask 077\necho PRIVATE > \"$f\"\necho '{PUB}' > \"$f.pub\"\necho \"$*\" >> \"$f.count\"\n"),
        )
        .unwrap();
        std::fs::set_permissions(&keygen, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(ensure_partner_key(d.path(), &keygen).unwrap(), PUB);
        assert_eq!(ensure_partner_key(d.path(), &keygen).unwrap(), PUB);
        let key = partner_key_path(d.path());
        let count =
            std::fs::read_to_string(key.with_file_name(format!("{PARTNER_KEY_FILE}.count")))
                .unwrap();
        assert_eq!(count.lines().count(), 1, "reason: partner_key_made_twice");
        assert!(
            count.contains("-C aib-partner"),
            "reason: partner_comment {count}"
        );
        // readable by others: not used
        std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(
            ensure_partner_key(d.path(), &keygen),
            Err("key_unsafe"),
            "reason: open_partner_key_used"
        );
        std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).unwrap();
        // a .pub of another key (the delegate's comment)
        std::fs::write(
            key.with_file_name(format!("{PARTNER_KEY_FILE}.pub")),
            PUB.replace("aib-partner", "aibd-delegate"),
        )
        .unwrap();
        assert_eq!(
            ensure_partner_key(d.path(), &keygen),
            Err("bad_public_key"),
            "reason: other_pub_read"
        );
        // a .pub left without its key is never overwritten
        let d2 = tempfile::tempdir().unwrap();
        let k2 = partner_key_path(d2.path());
        std::fs::create_dir_all(k2.parent().unwrap()).unwrap();
        std::fs::write(k2.with_file_name(format!("{PARTNER_KEY_FILE}.pub")), "x\n").unwrap();
        assert_eq!(
            ensure_partner_key(d2.path(), &keygen),
            Err("partner_key_half"),
            "reason: half_pair_overwritten"
        );
        assert!(!k2.exists());
        // a keygen that fails makes no key
        let d3 = tempfile::tempdir().unwrap();
        assert_eq!(
            ensure_partner_key(d3.path(), Path::new("/usr/bin/false")),
            Err("keygen_failed")
        );
        assert!(!partner_key_path(d3.path()).exists());
    }

    #[test]
    fn candidates_say_name_os_and_why_not_never_where() {
        let own: Vec<IpAddr> = vec!["192.168.1.9".parse().unwrap()];
        let v = candidates(&list(), &own, &["andymini"]);
        let items = v["hosts"].as_array().unwrap();
        assert_eq!(items.len(), 5);
        assert_eq!(items[0]["name"], "andymini");
        assert_eq!(items[0]["already"], true);
        assert!(items[0].get("refused").is_none());
        assert_eq!(items[1]["already"], false);
        // this computer, loopback or one of its own addresses (HM12)
        assert_eq!(
            items[2]["refused"], "this_computer",
            "reason: this_computer_offered"
        );
        assert_eq!(
            items[3]["refused"], "this_computer",
            "reason: this_computer_offered"
        );
        assert_eq!(items[4]["refused"], "not_an_address");
        // nothing of where or as whom (HM14)
        let text = v.to_string();
        for x in [
            "100.64.0.9",
            "192.168.1.20",
            "tester",
            "ssh-ed25519",
            "\"port\"",
        ] {
            assert!(!text.contains(x), "reason: candidates_say_where {x}");
        }
    }

    #[test]
    fn an_add_names_a_trusted_machine_and_nothing_else() {
        let own: Vec<IpAddr> = vec!["192.168.1.9".parse().unwrap()];
        let l = list();
        assert_eq!(
            from_trusted(&l, &own, "lin-macmini").unwrap().hostname,
            "192.168.1.20"
        );
        // a server's name, or anything not on aibd's own list (HM15)
        for n in ["prod-1", "prod-2", "andymini ", "", "lin-macmini\n"] {
            assert_eq!(
                from_trusted(&l, &own, n).unwrap_err(),
                "host_not_in_list",
                "reason: not_listed_taken {n:?}"
            );
        }
        for n in ["pro16", "self-lan", "named"] {
            assert_eq!(
                from_trusted(&l, &own, n).unwrap_err(),
                "host_addr_refused",
                "reason: refused_taken {n}"
            );
        }
        assert_eq!(
            from_trusted(&l, &[], "lin-macmini").unwrap_err(),
            "host_addr_refused",
            "reason: no_interfaces_taken"
        );
        assert_eq!(Kind::Test.as_str(), "test");
        assert_eq!(Source::Trusted.as_str(), "trusted");
    }

    #[test]
    fn hm17_partner_line_is_strictly_validated() {
        let good =
            format_partner_line("100.64.0.2", "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAItest").unwrap();
        assert!(good.contains("no-user-rc"));
        assert!(valid_partner_line(&good));
        // Wildcard * or non-IP in from= is refused on both build and validate
        assert!(format_partner_line("*", "ssh-ed25519 AAAA").is_err());
        assert!(!valid_partner_line(
            "no-agent-forwarding,no-port-forwarding,no-X11-forwarding,no-user-rc,from=\"*\" ssh-ed25519 AAAA aib-partner"
        ));
        // Missing no-user-rc or forwarding flags is refused
        assert!(!valid_partner_line(
            "no-agent-forwarding,no-port-forwarding,no-X11-forwarding,from=\"100.64.0.2\" ssh-ed25519 AAAA aib-partner"
        ));
        assert!(!valid_partner_line(
            "no-agent-forwarding,no-port-forwarding,no-X11-forwarding,no-user-rc,from=\"100.64.0.2\",command=\"sh\" ssh-ed25519 AAAA aib-partner"
        ));
        assert!(!valid_partner_line(
            "no-agent-forwarding,no-port-forwarding,no-X11-forwarding,no-user-rc,from=\"100.64.0.2\",no-pty ssh-ed25519 AAAA aib-partner"
        ));
        // Pubkey with comment, extra fields, or non-base64 chars is refused at build/validate time
        assert!(format_partner_line("100.64.0.2", "ssh-ed25519 AAAA extra@host").is_err());
        assert!(format_partner_line("100.64.0.2", "ssh-ed25519 AAAA$bad").is_err());
        assert!(!valid_partner_line(
            "no-agent-forwarding,no-port-forwarding,no-X11-forwarding,no-user-rc,from=\"100.64.0.2\" ssh-ed25519 AAAA$bad aib-partner"
        ));
    }

    #[test]
    fn hm18_revoke_removes_partner_line_and_lists_added_lines() {
        let before = "ssh-ed25519 AAAABase owner@mac\n";
        let snap = snapshot_lines(before);
        let partner = format_partner_line("100.64.0.2", "ssh-ed25519 AAAAPartner").unwrap();
        let after_clean = format!("{before}{partner}\n");
        let clean = revoke_and_diff(&after_clean, &snap);
        assert_eq!(clean.status, RevokeStatus::Completed);
        assert!(clean.added.is_empty());

        let after_rogue = format!("{before}{partner}\nssh-ed25519 AAAAExtra rogue@seat\n");
        let out = revoke_and_diff(&after_rogue, &snap);
        assert_eq!(out.status, RevokeStatus::PendingHumanDecision);
        assert_eq!(
            out.remaining,
            "ssh-ed25519 AAAABase owner@mac\nssh-ed25519 AAAAExtra rogue@seat\n"
        );
        assert_eq!(out.added, vec!["ssh-ed25519 AAAAExtra rogue@seat"]);
        let ev = out.event_payload("mini-partner");
        assert_eq!(ev["status"], "pending_human_decision");
        assert_eq!(ev["added_count"], 1);
    }

    #[test]
    fn hm19_test_host_uses_dedicated_partner_key() {
        let data = Path::new("/tmp/aibd-data");
        let args = test_host_identity_args(data);
        assert_eq!(args[0], "-i");
        // compared by path parts: the separator is the platform's (`\` on Windows); the file
        // name is written out, not PARTNER_KEY_FILE, so the hm19-key knife still bites here
        assert!(
            Path::new(&args[1]).ends_with(Path::new("trusted").join("partner_test_ed25519")),
            "reason: not_partner_key {}",
            args[1]
        );
        assert!(!args[1].contains("delegate_ed25519"));
        assert_eq!(
            key_for_kind(data, KIND_TEST_CONTAINER),
            Some(partner_key_path(data))
        );
        for k in ["test", "server", "Test_container", "test_container ", ""] {
            assert!(
                !handoff_target(k),
                "reason: not_a_container_handed_over {k:?}"
            );
        }
        for k in ["receipts", "server", "test"] {
            assert_eq!(
                key_for_kind(data, k),
                None,
                "reason: a_non_container_gets_a_key {k}"
            );
        }
        // 0600 check on a real temp file
        let d = tempfile::tempdir().unwrap();
        let kp = d.path().join(PARTNER_KEY_FILE);
        std::fs::write(&kp, b"key").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&kp, std::fs::Permissions::from_mode(0o644)).unwrap();
            assert!(!partner_key_perms_ok(&kp));
            std::fs::set_permissions(&kp, std::fs::Permissions::from_mode(0o600)).unwrap();
            assert!(partner_key_perms_ok(&kp));
        }
    }

    /// GAP-hostmode-windows-c2f0b-1129 item 4(b) (3e53b REVIEW-hostb3 N1, till now UNVERIFIED
    /// on Windows): the pair Windows' own ssh-keygen.exe makes is narrowed to the owner, so
    /// OpenSSH loads it (it refuses a private key others may read: UNPROTECTED PRIVATE KEY
    /// FILE). The control: once anybody else may read the file, aibd stops using it, and
    /// OpenSSH refuses it too.
    #[cfg(windows)]
    #[test]
    fn windows_ssh_takes_the_partner_key_only_while_it_is_the_owners_alone() {
        let sys = aib_sys::sysdir::system_dir().expect("reason: system_dir_unreadable");
        let keygen = sys.join("OpenSSH").join("ssh-keygen.exe");
        assert!(keygen.is_file(), "reason: ssh_keygen_missing");
        let d = tempfile::tempdir().unwrap();
        let data = d.path().join("Application Support");
        // r12: the step's warn line reaches the test output, and a refusal says what the file's
        // and its folder's access lists are right after it (HANDIN-hostwin4 r13)
        let _ = tracing_subscriber::fmt()
            .with_test_writer()
            .with_ansi(false)
            .try_init();
        let key = partner_key_path(&data);
        let public = match ensure_partner_key(&data, &keygen) {
            Ok(p) => p,
            Err(why) => {
                let w = crate::platform::windows::verify_owner_only(&key);
                let f = crate::platform::windows::acl_entries(&key);
                let dir = crate::platform::windows::acl_entries(key.parent().unwrap());
                panic!(
                    "reason: partner_key_not_made: {why:?}; verify now: {:?}; file: {:?}; folder: {:?}",
                    w.err().map(|e| e.to_string()),
                    f.map_err(|e| e.to_string()),
                    dir.map_err(|e| e.to_string())
                );
            }
        };
        assert!(partner_key_perms_ok(&key), "reason: made_key_open");
        // -y: the private file is loaded (its permissions checked) and its public half printed
        let load = || {
            let o = crate::host_ssh::system_env(&mut std::process::Command::new(&keygen))
                .arg("-y")
                .arg("-f")
                .arg(&key)
                .stdin(std::process::Stdio::null())
                .output()
                .unwrap();
            (
                o.status.success(),
                String::from_utf8_lossy(&o.stdout).into_owned(),
                String::from_utf8_lossy(&o.stderr).into_owned(),
            )
        };
        let (ok, out, err) = load();
        assert!(ok, "reason: ssh_refuses_the_partner_key {err}");
        let blob = public.split(' ').nth(1).unwrap();
        assert!(out.contains(blob), "reason: another_key_read {out}");
        // the control: Everyone may read it
        let widened = std::process::Command::new(crate::platform::windows::acl_entries_tool())
            .arg(&key)
            .args(["/grant", "*S-1-1-0:R"])
            .output()
            .unwrap();
        assert!(widened.status.success(), "reason: control_not_set");
        assert!(!partner_key_perms_ok(&key), "reason: open_key_taken");
        assert_eq!(
            ensure_partner_key(&data, &keygen),
            Err("key_unsafe"),
            "reason: open_key_taken"
        );
        let (ok, _, err) = load();
        assert!(
            !ok && err.contains("UNPROTECTED"),
            "reason: control_ssh_takes_an_open_key {err}"
        );
    }

    #[test]
    fn hm18_db_snapshot_roundtrip_and_revoke_diff() {
        let d = tempfile::tempdir().unwrap();
        let db = aib_store::MessageDb::open(&d.path().join("m.db")).unwrap();
        let before = "ssh-ed25519 AAAABase owner@mac\n";
        save_snapshot(&db, "mini-partner", before, 1000).unwrap();
        let partner = format_partner_line("100.64.0.2", "ssh-ed25519 AAAAPartner").unwrap();
        let after = format!("{before}{partner}\nssh-ed25519 AAAAExtra rogue@seat\n");
        let out = revoke_and_diff_from_db(&db, "mini-partner", &after).unwrap();
        assert_eq!(out.status, RevokeStatus::PendingHumanDecision);
        assert_eq!(
            out.remaining,
            "ssh-ed25519 AAAABase owner@mac\nssh-ed25519 AAAAExtra rogue@seat\n"
        );
        assert_eq!(out.added, vec!["ssh-ed25519 AAAAExtra rogue@seat"]);
        assert!(db.test_host_snapshot_get("mini-partner").unwrap().is_some());

        let clean_after = format!("{before}{partner}\n");
        let clean = revoke_and_diff_from_db(&db, "mini-partner", &clean_after).unwrap();
        assert_eq!(clean.status, RevokeStatus::Completed);
        assert!(db.test_host_snapshot_get("mini-partner").unwrap().is_none());
    }
}
