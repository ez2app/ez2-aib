// SPDX-License-Identifier: Apache-2.0
//! The SSH keys a customer may register for a site (DESIGN-customer-sshkey r7 §4, §10.6),
//! and the fixed text of the jump accounts' sshd block on the host (§2, §10.2).
//!
//! A key reaches a site through a jump account on the host (`ez2j-<code>`), then the site
//! user inside the container. [`crate::roster::jump_lines`] and [`crate::roster::ct_lines`]
//! write the two `authorized_keys` files; this module reads one key.
//!
//! - **Three kinds**: `ssh-ed25519`, and the two security-key kinds
//!   `sk-ssh-ed25519@openssh.com` and `sk-ecdsa-sha2-nistp256@openssh.com` (a USB / FIDO key,
//!   Touch ID / Secure Enclave). RSA, plain ECDSA, DSS and certificates are refused.
//! - **The kind and the base64, nothing else**: no options in front and no comment behind, so
//!   nothing a member sends becomes part of the line around it.
//! - **The structure is read**, not only the prefix: the inner kind equals the outer one, an
//!   ed25519 point is 32 bytes, a nistp256 point is 65 bytes starting with `0x04`, a security
//!   key's application starts with `ssh:`, and nothing follows.
//! - **The base64 is the host's**: decoded, then encoded again in the standard alphabet with
//!   padding; a key whose text is not exactly that encoding is refused (§10.6), so the text in
//!   a file is always the one the host wrote. The fingerprint is taken from [`SshKey::blob`]
//!   by the caller (this crate has no hash).
//!
//! No I/O. Every refusal is a fixed word ([`KeyBad::as_str`]): nothing of the key is echoed.

use alloc::string::String;
use alloc::vec::Vec;

/// The longest key line taken, in bytes (one line; §3 check 3).
pub const MAX_KEY_LINE: usize = 1024;

/// The host group of every jump account: the one `Match Group` block of [`JUMP_DROPIN`].
pub const JUMP_GROUP: &str = "ez2jump";

/// A site's jump account is this and the site code (`ez2j-<code>`).
pub const JUMP_ACCOUNT_PREFIX: &str = "ez2j-";

/// Where [`JUMP_DROPIN`] goes on the host (root:root 0644, a regular file).
pub const JUMP_DROPIN_PATH: &str = "/etc/ssh/sshd_config.d/40-ez2-jump.conf";

/// The folder of the per-account key files, on the host and in a site's container.
pub const KEYS_DIR: &str = "/etc/ssh/authorized_keys";

/// The shell of a jump account, and the command forced on each of its lines.
pub const NOLOGIN: &str = "/usr/sbin/nologin";

/// The host's address on the container bridge: the only source a site user's line takes.
pub const HOP_FROM: &str = "10.77.0.1";

/// The sshd block for every jump account, word for word (§2, §10.2). Installed once per host;
/// login-gate report compares the file with this text, so a change here is a change there.
/// Each line is checked with `sshd -t` on the host before it is installed (sheet 1).
pub const JUMP_DROPIN: &str = "\
# Ez2 jump accounts (ez2j-<code>): forward to their own site's port 22, nothing else. Generated; do not edit by hand.
Match Group ez2jump
\tAuthorizedKeysFile /etc/ssh/authorized_keys/%u
\tAuthorizedKeysCommand none
\tAuthorizedPrincipalsFile none
\tAuthenticationMethods publickey
\tPasswordAuthentication no
\tKbdInteractiveAuthentication no
\tHostbasedAuthentication no
\tAllowTcpForwarding local
\tAllowStreamLocalForwarding no
\tPermitTunnel no
\tGatewayPorts no
\tPermitListen none
\tPermitTTY no
\tX11Forwarding no
\tAllowAgentForwarding no
\tPermitUserRC no
\tMaxSessions 1
\tForceCommand /usr/sbin/nologin
";

/// The jump account of a site.
pub fn jump_account(code: &str) -> String {
    let mut out = String::from(JUMP_ACCOUNT_PREFIX);
    out.push_str(code);
    out
}

/// A key's kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyKind {
    /// `ssh-ed25519`.
    Ed25519,
    /// `sk-ssh-ed25519@openssh.com`: a security key.
    SkEd25519,
    /// `sk-ecdsa-sha2-nistp256@openssh.com`: a security key (Touch ID / Secure Enclave).
    SkEcdsa,
}

impl KeyKind {
    /// The kind as a key line spells it.
    pub fn as_str(self) -> &'static str {
        match self {
            KeyKind::Ed25519 => "ssh-ed25519",
            KeyKind::SkEd25519 => "sk-ssh-ed25519@openssh.com",
            KeyKind::SkEcdsa => "sk-ecdsa-sha2-nistp256@openssh.com",
        }
    }

    fn parse(s: &str) -> Option<KeyKind> {
        [KeyKind::Ed25519, KeyKind::SkEd25519, KeyKind::SkEcdsa]
            .into_iter()
            .find(|k| k.as_str() == s)
    }

    /// Whether it is a security key (each login needs a touch).
    pub fn is_security_key(self) -> bool {
        !matches!(self, KeyKind::Ed25519)
    }
}

/// Why a key was refused. A fixed word: nothing of the key is echoed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyBad {
    /// Longer than [`MAX_KEY_LINE`], or more than one line.
    TooLong,
    /// Not exactly the kind, one space and the base64.
    Shape,
    /// A kind this version does not take.
    Kind,
    /// A character outside the base64 alphabet, or the padding is wrong.
    Base64,
    /// The base64 decodes, but is not the one standard encoding of those bytes.
    NotCanonical,
    /// The decoded key is not the structure of its kind.
    Structure,
    /// A security key's application does not start with `ssh:`.
    Application,
}

impl KeyBad {
    /// The word shown.
    pub fn as_str(self) -> &'static str {
        match self {
            KeyBad::TooLong => "key_too_long",
            KeyBad::Shape => "key_shape",
            KeyBad::Kind => "key_kind",
            KeyBad::Base64 => "key_base64",
            KeyBad::NotCanonical => "key_not_canonical",
            KeyBad::Structure => "key_structure",
            KeyBad::Application => "key_application",
        }
    }
}

/// A key that passed every check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshKey {
    /// Its kind.
    pub kind: KeyKind,
    /// The decoded key (what the SHA256 fingerprint is taken of).
    pub blob: Vec<u8>,
    /// `<kind> <base64>`: the text a line holds, encoded by this module.
    pub line: String,
}

/// Read one key: `<kind> <base64>` and nothing else (§4, §10.6).
pub fn valid_ssh_key(line: &str) -> Result<SshKey, KeyBad> {
    if line.len() > MAX_KEY_LINE || line.contains(['\n', '\r']) {
        return Err(KeyBad::TooLong);
    }
    let mut parts = line.split(' ');
    let (Some(kind), Some(text), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err(KeyBad::Shape);
    };
    if text.is_empty() {
        return Err(KeyBad::Shape);
    }
    let kind = KeyKind::parse(kind).ok_or(KeyBad::Kind)?;
    let blob = base64_decode(text).ok_or(KeyBad::Base64)?;
    if base64_encode(&blob) != text {
        return Err(KeyBad::NotCanonical);
    }
    structure(kind, &blob)?;
    let mut out = String::from(kind.as_str());
    out.push(' ');
    out.push_str(text);
    Ok(SshKey {
        kind,
        blob,
        line: out,
    })
}

/// One SSH wire string: a big-endian u32 length and that many bytes.
fn wire_string<'a>(rest: &mut &'a [u8]) -> Option<&'a [u8]> {
    let (len, tail) = rest.split_first_chunk::<4>()?;
    let len = usize::try_from(u32::from_be_bytes(*len)).ok()?;
    if tail.len() < len {
        return None;
    }
    let (s, tail) = tail.split_at(len);
    *rest = tail;
    Some(s)
}

/// The decoded key is the structure of `kind`, with nothing after it.
fn structure(kind: KeyKind, blob: &[u8]) -> Result<(), KeyBad> {
    let mut rest = blob;
    let bad = KeyBad::Structure;
    if wire_string(&mut rest).ok_or(bad)? != kind.as_str().as_bytes() {
        return Err(bad);
    }
    match kind {
        KeyKind::Ed25519 | KeyKind::SkEd25519 => {
            if wire_string(&mut rest).ok_or(bad)?.len() != 32 {
                return Err(bad);
            }
        }
        KeyKind::SkEcdsa => {
            if wire_string(&mut rest).ok_or(bad)? != b"nistp256" {
                return Err(bad);
            }
            let point = wire_string(&mut rest).ok_or(bad)?;
            if point.len() != 65 || point.first() != Some(&0x04) {
                return Err(bad);
            }
        }
    }
    if kind.is_security_key() {
        let application = wire_string(&mut rest).ok_or(bad)?;
        if !application.starts_with(b"ssh:") {
            return Err(KeyBad::Application);
        }
    }
    if rest.is_empty() {
        Ok(())
    } else {
        Err(bad)
    }
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn sextet(c: u8) -> Option<u32> {
    ALPHABET
        .iter()
        .position(|a| *a == c)
        .and_then(|p| u32::try_from(p).ok())
}

/// Standard base64 with `=` padding; `None` for any other character, a bad length or
/// padding anywhere but the end. Whether it is the one encoding is checked by encoding again.
fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let b = text.as_bytes();
    if b.is_empty() || !b.len().is_multiple_of(4) {
        return None;
    }
    let pad = b.iter().rev().take_while(|c| **c == b'=').count();
    if pad > 2 {
        return None;
    }
    let body = b.get(..b.len() - pad)?;
    let mut out = Vec::with_capacity(b.len() / 4 * 3);
    let mut acc: u32 = 0;
    let mut bits = 0u32;
    for c in body {
        acc = (acc << 6) | sextet(*c)?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((acc >> bits) & 0xff).ok()?);
        }
    }
    Some(out)
}

/// Standard base64 with `=` padding.
fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let mut n: u32 = 0;
        for (i, byte) in chunk.iter().enumerate() {
            n |= u32::from(*byte) << (16 - 8 * i);
        }
        for i in 0..4 {
            if i <= chunk.len() {
                let idx = usize::try_from((n >> (18 - 6 * i)) & 63).unwrap_or(0);
                out.push(char::from(ALPHABET.get(idx).copied().unwrap_or(b'A')));
            } else {
                out.push('=');
            }
        }
    }
    out
}

// ------------------------------------------------------------------ what sshd says it does

/// What `sshd -T -C user=ez2j-<code>,host=x,addr=127.0.0.1` must print for every jump
/// account (P2a-0 r1 §3, §7a step 3): [`JUMP_DROPIN`]'s settings, each key lower case as
/// `sshd -T` prints it and its value as written there. A test reads the two against each
/// other line by line. 〔量〕until sheet 0 shows the host's own `sshd -T`.
pub fn jump_sshd_expect() -> &'static [(&'static str, &'static str)] {
    &[
        ("authorizedkeysfile", "/etc/ssh/authorized_keys/%u"),
        ("authorizedkeyscommand", "none"),
        ("authorizedprincipalsfile", "none"),
        ("authenticationmethods", "publickey"),
        ("passwordauthentication", "no"),
        ("kbdinteractiveauthentication", "no"),
        ("hostbasedauthentication", "no"),
        ("allowtcpforwarding", "local"),
        ("allowstreamlocalforwarding", "no"),
        ("permittunnel", "no"),
        ("gatewayports", "no"),
        ("permitlisten", "none"),
        ("permittty", "no"),
        ("x11forwarding", "no"),
        ("allowagentforwarding", "no"),
        ("permituserrc", "no"),
        ("maxsessions", "1"),
        ("forcecommand", "/usr/sbin/nologin"),
    ]
}

/// What `sshd -T` without `-C` must print for the host as a whole: no user CA, so no
/// certificate opens a jump account behind its key file's back (P2a-0 r1 §3).
pub const GLOBAL_EXPECT: &[(&str, &str)] = &[("trustedusercakeys", "none")];

/// One setting `sshd -T` printed otherwise than expected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshdDiffer {
    /// The key, as expected.
    pub key: &'static str,
    /// The value it must have.
    pub want: &'static str,
    /// What sshd printed: `None` = the key was not there; two or more values = it was there
    /// more than once, each value as printed, joined by ` | `.
    pub got: Option<String>,
}

/// Reads `sshd -T`'s output against `expect`: empty = every key is there exactly once with
/// exactly its value. A key not there, or there twice (never "the first one counts"), or
/// with another value differs (P2a-0 r1 §3, afb95 L1). Keys `expect` does not name are not
/// looked at; a line's key is lower cased, its value compared as printed (trailing blanks
/// dropped; `lines` already drops the carriage return of a `\r\n` line).
pub fn judge_sshd_t(text: &str, expect: &[(&'static str, &'static str)]) -> Vec<SshdDiffer> {
    let mut out = Vec::new();
    for &(key, want) in expect {
        let mut seen: Vec<&str> = Vec::new();
        for line in text.lines() {
            let line = line.trim_end_matches([' ', '\t']);
            let (k, v) = line.split_once(' ').unwrap_or((line, ""));
            if k.eq_ignore_ascii_case(key) {
                seen.push(v);
            }
        }
        let got = match seen.as_slice() {
            [one] if *one == want => continue,
            [] => None,
            many => Some(many.join(" | ")),
        };
        out.push(SshdDiffer { key, want, got });
    }
    out
}

/// Whether `sshd -V` (or, on an sshd too old to know `-V`, the usage it prints instead)
/// names OpenSSH 9.1 or later: an `expiry-time` ending in `Z` is refused by every 8.x and
/// 9.0, and that would shut every key of the file out (P2a-0 r2 §B). The text must name
/// `OpenSSH_<major>.<minor>` exactly once; anything else is "too old".
pub fn sshd_version_ok(text: &str) -> bool {
    let mut found = text.match_indices("OpenSSH_");
    let (Some((at, _)), None) = (found.next(), found.next()) else {
        return false;
    };
    let rest = &text[at + "OpenSSH_".len()..];
    let digits = |s: &str| -> Option<(u32, usize)> {
        let n = s.bytes().take_while(u8::is_ascii_digit).count();
        if n == 0 || n > 3 {
            return None;
        }
        s[..n].parse().ok().map(|v| (v, n))
    };
    let Some((major, n)) = digits(rest) else {
        return false;
    };
    let Some(after) = rest[n..].strip_prefix('.') else {
        return false;
    };
    let Some((minor, _)) = digits(after) else {
        return false;
    };
    (major, minor) >= (9, 1)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
pub(crate) mod tests {
    use super::*;
    use alloc::format;
    use alloc::string::ToString;
    use alloc::vec;

    fn wire(parts: &[&[u8]]) -> Vec<u8> {
        let mut out = Vec::new();
        for p in parts {
            out.extend_from_slice(&u32::try_from(p.len()).unwrap().to_be_bytes());
            out.extend_from_slice(p);
        }
        out
    }

    /// A made-up key of `kind`, its bytes `fill`; `app` for a security key.
    pub(crate) fn key_line(kind: KeyKind, fill: u8, app: &[u8]) -> String {
        let blob = match kind {
            KeyKind::Ed25519 => wire(&[kind.as_str().as_bytes(), &[fill; 32]]),
            KeyKind::SkEd25519 => wire(&[kind.as_str().as_bytes(), &[fill; 32], app]),
            KeyKind::SkEcdsa => {
                let mut point = vec![0x04u8];
                point.extend_from_slice(&[fill; 64]);
                wire(&[kind.as_str().as_bytes(), b"nistp256", &point, app])
            }
        };
        format!("{} {}", kind.as_str(), base64_encode(&blob))
    }

    #[test]
    fn the_three_kinds_are_taken_and_written_back_as_they_came() {
        for kind in [KeyKind::Ed25519, KeyKind::SkEd25519, KeyKind::SkEcdsa] {
            let line = key_line(kind, 7, b"ssh:");
            let k = valid_ssh_key(&line).unwrap_or_else(|e| panic!("{kind:?} {e:?}"));
            assert_eq!(k.kind, kind);
            assert_eq!(k.line, line);
            assert_eq!(base64_encode(&k.blob), line.split(' ').nth(1).unwrap());
        }
        // the shape ssh-keygen prints for ed25519 (made-up bytes: any 32 are a valid line here)
        let printed =
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFvqiDk4yCw5hOrSDu5UeeCYzwxAHFhWB0aKu1lOkaY+";
        assert_eq!(valid_ssh_key(printed).map(|k| k.kind), Ok(KeyKind::Ed25519));
    }

    #[test]
    fn options_comments_and_other_kinds_are_refused() {
        let good = key_line(KeyKind::Ed25519, 1, b"");
        for (bad, why) in [
            (format!("{good} me@laptop"), KeyBad::Shape),
            (format!("no-pty {good}"), KeyBad::Shape),
            (format!("no-pty,{good}"), KeyBad::Kind),
            (format!("{good}\n{good}"), KeyBad::TooLong),
            (format!("{good}\r"), KeyBad::TooLong),
            (good.replacen(' ', "  ", 1), KeyBad::Shape),
            (format!("{good} "), KeyBad::Shape),
            ("ssh-ed25519".to_string(), KeyBad::Shape),
            ("ssh-ed25519 ".to_string(), KeyBad::Shape),
            (good.replace("ssh-ed25519", "ssh-rsa"), KeyBad::Kind),
            (
                good.replace("ssh-ed25519", "ecdsa-sha2-nistp256"),
                KeyBad::Kind,
            ),
            (
                good.replace("ssh-ed25519", "ssh-ed25519-cert-v01@openssh.com"),
                KeyBad::Kind,
            ),
            (
                format!("ssh-ed25519 {}", "A".repeat(MAX_KEY_LINE)),
                KeyBad::TooLong,
            ),
        ] {
            assert_eq!(valid_ssh_key(&bad).map(|_| ()), Err(why), "{bad:?}");
        }
    }

    #[test]
    fn only_the_one_standard_base64_is_taken() {
        let good = key_line(KeyKind::SkEd25519, 3, b"ssh:");
        let (kind, text) = good.split_once(' ').unwrap();
        assert!(
            text.ends_with('='),
            "a security key's base64 has padding here"
        );
        let unpadded = text.trim_end_matches('=');
        for (bad, why) in [
            (format!("{kind} {unpadded}"), KeyBad::Base64),
            (format!("{kind} {text}="), KeyBad::Base64),
            (
                format!("{kind} {}", text.replacen('A', "-", 1)),
                KeyBad::Base64,
            ),
            (
                format!("{kind} {}", text.replacen('A', "\"", 1)),
                KeyBad::Base64,
            ),
            (
                format!("{kind} {}", text.replacen('A', "\0", 1)),
                KeyBad::Base64,
            ),
            (format!("{kind} ={}", &text[1..]), KeyBad::Base64),
        ] {
            assert_eq!(valid_ssh_key(&bad).map(|_| ()), Err(why), "{bad:?}");
        }
        // the same bytes with a stray low bit in the last data character (before the `=`):
        // it decodes to the same key, and is not the one encoding of it
        let at = text.len() - 2;
        let c = text.as_bytes()[at];
        let flipped = char::from(ALPHABET[usize::try_from(sextet(c).unwrap() ^ 1).unwrap()]);
        let off = format!("{kind} {}{flipped}=", &text[..at]);
        assert_eq!(
            base64_decode(off.split(' ').nth(1).unwrap()),
            base64_decode(text)
        );
        assert_eq!(valid_ssh_key(&off).map(|_| ()), Err(KeyBad::NotCanonical));
        assert_eq!(valid_ssh_key(&good).map(|_| ()), Ok(()));
    }

    #[test]
    fn the_structure_of_each_kind_is_read() {
        let e = |blob: &[u8], kind: KeyKind| {
            valid_ssh_key(&format!("{} {}", kind.as_str(), base64_encode(blob))).map(|_| ())
        };
        let ed = KeyKind::Ed25519.as_str().as_bytes();
        let sk = KeyKind::SkEd25519.as_str().as_bytes();
        let ec = KeyKind::SkEcdsa.as_str().as_bytes();
        let mut point = vec![0x04u8];
        point.extend_from_slice(&[9; 64]);
        let mut compressed = vec![0x02u8];
        compressed.extend_from_slice(&[9; 64]);
        for (blob, kind, why) in [
            // inner kind is not the outer one
            (wire(&[sk, &[1; 32]]), KeyKind::Ed25519, KeyBad::Structure),
            (
                wire(&[ed, &[1; 32], b"ssh:"]),
                KeyKind::SkEd25519,
                KeyBad::Structure,
            ),
            // point length
            (wire(&[ed, &[1; 31]]), KeyKind::Ed25519, KeyBad::Structure),
            (wire(&[ed, &[1; 33]]), KeyKind::Ed25519, KeyBad::Structure),
            // something after the key
            (
                [wire(&[ed, &[1; 32]]), vec![0]].concat(),
                KeyKind::Ed25519,
                KeyBad::Structure,
            ),
            (
                wire(&[ed, &[1; 32], b"ssh:"]),
                KeyKind::Ed25519,
                KeyBad::Structure,
            ),
            // a security key's application
            (
                wire(&[sk, &[1; 32], b"web:"]),
                KeyKind::SkEd25519,
                KeyBad::Application,
            ),
            (
                wire(&[sk, &[1; 32], b""]),
                KeyKind::SkEd25519,
                KeyBad::Application,
            ),
            (wire(&[sk, &[1; 32]]), KeyKind::SkEd25519, KeyBad::Structure),
            (
                wire(&[ec, b"nistp256", &point, b"https://x"]),
                KeyKind::SkEcdsa,
                KeyBad::Application,
            ),
            // nistp256: the curve, an uncompressed 65-byte point
            (
                wire(&[ec, b"nistp384", &point, b"ssh:"]),
                KeyKind::SkEcdsa,
                KeyBad::Structure,
            ),
            (
                wire(&[ec, b"nistp256", &compressed, b"ssh:"]),
                KeyKind::SkEcdsa,
                KeyBad::Structure,
            ),
            (
                wire(&[ec, b"nistp256", &point[..64], b"ssh:"]),
                KeyKind::SkEcdsa,
                KeyBad::Structure,
            ),
            // a length past the end
            (
                [&[0, 0, 0, 200][..], ed].concat(),
                KeyKind::Ed25519,
                KeyBad::Structure,
            ),
        ] {
            assert_eq!(e(&blob, kind), Err(why), "{kind:?} {blob:?}");
        }
        assert_eq!(
            e(&wire(&[sk, &[1; 32], b"ssh:yubikey"]), KeyKind::SkEd25519),
            Ok(())
        );
        assert_eq!(
            e(&wire(&[ec, b"nistp256", &point, b"ssh:"]), KeyKind::SkEcdsa),
            Ok(())
        );
    }

    #[test]
    fn base64_round_trips_every_length() {
        for n in 0..10usize {
            let bytes: Vec<u8> = (0..n)
                .map(|i| u8::try_from(i * 37 % 251).unwrap())
                .collect();
            let text = base64_encode(&bytes);
            assert_eq!(text.len(), n.div_ceil(3) * 4);
            if n > 0 {
                assert_eq!(base64_decode(&text), Some(bytes), "{n}");
            }
        }
        assert_eq!(base64_encode(b"Man"), "TWFu");
        assert_eq!(base64_encode(b"Ma"), "TWE=");
        assert_eq!(base64_encode(b"M"), "TQ==");
    }

    #[test]
    fn the_jump_block_has_every_line_the_design_asks_for() {
        let lines: Vec<&str> = JUMP_DROPIN.lines().collect();
        assert_eq!(lines.get(1), Some(&"Match Group ez2jump"));
        for want in [
            "AuthorizedKeysFile /etc/ssh/authorized_keys/%u",
            "AuthorizedKeysCommand none",
            "AuthorizedPrincipalsFile none",
            "AuthenticationMethods publickey",
            "PasswordAuthentication no",
            "KbdInteractiveAuthentication no",
            "HostbasedAuthentication no",
            "AllowTcpForwarding local",
            "AllowStreamLocalForwarding no",
            "PermitTunnel no",
            "GatewayPorts no",
            "PermitListen none",
            "PermitTTY no",
            "X11Forwarding no",
            "AllowAgentForwarding no",
            "PermitUserRC no",
            "MaxSessions 1",
            "ForceCommand /usr/sbin/nologin",
        ] {
            assert_eq!(
                lines.iter().filter(|l| l.trim_start() == want).count(),
                1,
                "reason: jump_dropin_line {want}"
            );
        }
        // nothing else: one comment, the Match line, the eighteen settings; no PermitOpen
        assert_eq!(lines.len(), 20, "reason: jump_dropin_extra_line");
        assert!(lines.first().is_some_and(|l| l.starts_with("# ")));
        assert!(lines[2..].iter().all(|l| l.starts_with('\t')));
        assert!(JUMP_DROPIN.ends_with('\n') && !JUMP_DROPIN.contains("PermitOpen"));
        assert_eq!(jump_account("site3"), "ez2j-site3");
    }
    /// The expectation is JUMP_DROPIN's own settings, key for key and value for value.
    #[test]
    fn the_jump_expectation_is_the_dropin_word_for_word() {
        let set: Vec<(String, &str)> = JUMP_DROPIN
            .lines()
            .filter_map(|l| l.strip_prefix('\t'))
            .map(|l| {
                let (k, v) = l.split_once(' ').unwrap();
                (k.to_ascii_lowercase(), v)
            })
            .collect();
        let want: Vec<(String, &str)> = jump_sshd_expect()
            .iter()
            .map(|(k, v)| ((*k).to_string(), *v))
            .collect();
        assert_eq!(set, want);
        assert_eq!(GLOBAL_EXPECT, &[("trustedusercakeys", "none")]);
    }

    fn sshd_t_all_right() -> String {
        let mut t = String::from("port 22\nusepam yes\n");
        for (k, v) in jump_sshd_expect() {
            t.push_str(&format!("{k} {v}\n"));
        }
        t
    }

    /// Every key once with its value ⇒ nothing differs; a missing key, one there twice (the
    /// first one right) and a wrong value each differ, with what was printed.
    #[test]
    fn sshd_t_differs_on_a_missing_doubled_or_wrong_setting() {
        let ok = sshd_t_all_right();
        assert_eq!(judge_sshd_t(&ok, jump_sshd_expect()), vec![]);
        assert_eq!(
            judge_sshd_t(&ok.replace('\n', "\r\n"), jump_sshd_expect()),
            vec![]
        );
        let gone = ok.replace("forcecommand /usr/sbin/nologin\n", "");
        assert_eq!(
            judge_sshd_t(&gone, jump_sshd_expect()),
            vec![SshdDiffer {
                key: "forcecommand",
                want: "/usr/sbin/nologin",
                got: None
            }]
        );
        let twice = format!("{ok}permittty yes\n");
        assert_eq!(
            judge_sshd_t(&twice, jump_sshd_expect()),
            vec![SshdDiffer {
                key: "permittty",
                want: "no",
                got: Some("no | yes".to_string())
            }]
        );
        let wrong = ok.replace("allowtcpforwarding local", "allowtcpforwarding yes");
        assert_eq!(
            judge_sshd_t(&wrong, jump_sshd_expect()),
            vec![SshdDiffer {
                key: "allowtcpforwarding",
                want: "local",
                got: Some("yes".to_string())
            }]
        );
        // trailing blanks are not part of the value
        let blanks = ok.replace("maxsessions 1\n", "maxsessions 1 \t\n");
        assert_eq!(judge_sshd_t(&blanks, jump_sshd_expect()), vec![]);
        // a key printed in upper case is the same key; a value is compared as printed
        let upper = ok.replace("maxsessions 1", "MaxSessions 1");
        assert_eq!(judge_sshd_t(&upper, jump_sshd_expect()), vec![]);
        // the host as a whole: a user CA differs
        assert_eq!(
            judge_sshd_t("trustedusercakeys none\n", GLOBAL_EXPECT),
            vec![]
        );
        assert_eq!(
            judge_sshd_t("trustedusercakeys /etc/ssh/ca.pub\n", GLOBAL_EXPECT)[0].got,
            Some("/etc/ssh/ca.pub".to_string())
        );
        assert_eq!(judge_sshd_t("", GLOBAL_EXPECT)[0].got, None);
    }

    /// 9.1 and later pass; 8.9, 9.0, an unread text and two versions in one text do not.
    #[test]
    fn only_openssh_9_1_or_later_takes_an_expiry_ending_in_z() {
        for ok in [
            "OpenSSH_9.1p1, OpenSSL 3.0.2 15 Mar 2022",
            "OpenSSH_9.6p1 Ubuntu-3ubuntu13.5, OpenSSL 3.0.13 30 Jan 2024",
            "OpenSSH_10.0p2 Debian-5, OpenSSL 3.5.1 1 Jul 2025",
            "OpenSSH_9.10",
        ] {
            assert!(sshd_version_ok(ok), "{ok}");
        }
        for bad in [
            "OpenSSH_8.9p1 Ubuntu-3ubuntu0.10, OpenSSL 3.0.2 15 Mar 2022",
            "OpenSSH_9.0p1, LibreSSL 3.3.6",
            "unknown option -- V\nOpenSSH_8.2p1 Ubuntu-4ubuntu0.11, OpenSSL 1.1.1f\nusage: sshd [-46DdeiqTt]",
            "",
            "sshd: command not found",
            "OpenSSH_9",
            "OpenSSH_.1",
            "OpenSSH_9.6p1 OpenSSH_8.9p1",
            "OpenSSH_9999.1",
        ] {
            assert!(!sshd_version_ok(bad), "{bad}");
        }
    }
}
