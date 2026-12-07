//! The run ticket a root login must carry (SPEC-host-login-ticket-3e53b-1205 v2.1;
//! PLAN-host-login-gate-6770f-1205 r1 D2 D3 D4 D5). No I/O: the gate binary reads the
//! environment and files, this module only parses, verifies and judges.
//!
//! - **Wire:** `base64url(text) . base64url(p256 DER) . base64url(ML-DSA-65)` (no padding).
//! - **Text:** exactly these lines in this order, each `key=value\n`:
//!   `v=2`, `rid=`, `sheet=` (sha256, 64 lower hex), `run=` (16 random bytes, 32 lower hex),
//!   `hosts=` (comma list, D2), `hostkey=` (sha256 of the target's ssh-ed25519 host key blob, 64
//!   lower hex: [`hostkey_of_blob`]), `nbf=`, `exp=` (UTC seconds; `exp − nbf` in
//!   [`TTL_MIN`]..=[`TTL_MAX`], D5), `max=` (1..=[`MAX_DEFAULT`]). Anything else is
//!   `malformed`: unknown, missing, repeated or reordered fields, a missing last newline. A v1
//!   ticket (no `hostkey=`) is malformed here.
//! - **Host key (v2, PLAN-ticket-cap-line r1 / f163c M1):** aibd puts in the sha256 of the host
//!   key the sheet's `# gate-ssh:` line names; the gate compares it with its own
//!   `/etc/ssh/ssh_host_ed25519_key.pub` ([`hostkey_of_pub`]). A ticket a fake host collected names
//!   the fake host's key, so the real host refuses it (`wrong-hostkey`).
//! - **Signatures:** both over the text bytes, both required (Andy 12-04 16:17). P-256 is the
//!   owner's Secure Enclave key (DER, SHA-256); ML-DSA-65 is a software key, checked with the
//!   context [`CTX`] — it is there for post-quantum, not against a same-account program (spec §2).
//! - **Mode:** a missing or unreadable mode file, or any word but `enforce`, is [`Mode::Log`]
//!   (spec §3: one missing file must never lock anyone out). In log mode every outcome runs and
//!   is coloured; in enforce mode only a good ticket runs (D4).
//!
//! Its own crate since slice 3 (PLAN-login-ticket-issue-aibd-08de5-1205 r1 §4 commit 1): the host gate
//! verifies and aibd will issue with the same format code. Moved from aib-cloud-host's
//! `login_ticket.rs` / `login_mldsa.rs` unchanged; the gate's tests use [`testkit`] through the
//! `testkit` feature.

#![forbid(unsafe_code)]

pub mod mldsa;

use crate::mldsa as login_mldsa;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use p256::ecdsa::{signature::Verifier, Signature, VerifyingKey};
use sha2::{Digest, Sha256};

/// ML-DSA context string: a signature made for anything else does not verify here.
pub const CTX: &[u8] = b"ez2-login-ticket-v1";
/// Shortest and longest life of a ticket in seconds (D5, c2f0b M1).
pub const TTL_MIN: u64 = 1200;
pub const TTL_MAX: u64 = 3600;
/// Clock difference allowed on both ends (spec §3 step 3).
pub const SKEW: u64 = 120;
/// Connections per host when the sheet declares nothing; a sheet may only go lower.
pub const MAX_DEFAULT: u32 = 32;
/// A runs file whose ticket ended this long ago is removed (spec §3 step 4).
pub const RUN_KEEP: u64 = 24 * 3600;
/// Longest wire accepted (spec: about 4.5 KB); anything longer is malformed, not parsed.
pub const WIRE_MAX: usize = 8192;

const FIELDS: [&str; 9] = [
    "v", "rid", "sheet", "run", "hosts", "hostkey", "nbf", "exp", "max",
];
/// The one version this code reads and writes.
pub const VERSION: &str = "2";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ticket {
    pub rid: String,
    pub sheet: String,
    pub run: String,
    pub hosts: Vec<String>,
    /// sha256 of the target's ssh-ed25519 host key blob, 64 lower hex.
    pub hostkey: String,
    pub nbf: u64,
    pub exp: u64,
    pub max: u32,
}

/// Why a login is not green. The word is what goes into logins.log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    NoTicket,
    Malformed,
    BadP256,
    BadMlDsa,
    /// The gate's own fault: a public key file missing, unreadable or invalid (D4).
    KeysUnusable,
    WrongHost,
    NotYetValid,
    Expired,
    TooMany,
    /// The gate's own fault: the runs folder could not be locked or written (D4).
    CountUnusable,
    /// The gate's own fault: this host's name file is missing or not a name.
    HostUnset,
    /// The ticket names another host key than this host's (v2).
    WrongHostkey,
    /// The gate's own fault: this host's ed25519 host key file is missing or not one key.
    HostkeyUnset,
}

impl Reason {
    pub fn word(self) -> &'static str {
        match self {
            Reason::NoTicket => "no-ticket",
            Reason::Malformed => "malformed",
            Reason::BadP256 => "bad-p256",
            Reason::BadMlDsa => "bad-mldsa",
            Reason::KeysUnusable => "gate-error-keys",
            Reason::WrongHost => "wrong-host",
            Reason::NotYetValid => "not-yet-valid",
            Reason::Expired => "expired",
            Reason::TooMany => "too-many",
            Reason::CountUnusable => "gate-error-count",
            Reason::HostUnset => "gate-error-host",
            Reason::WrongHostkey => "wrong-hostkey",
            Reason::HostkeyUnset => "gate-error-hostkey",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Log,
    Enforce,
}

/// The mode file's content; `None` = missing or unreadable. Only the exact word `enforce`
/// (surrounding whitespace allowed) enforces.
pub fn parse_mode(content: Option<&str>) -> Mode {
    match content.map(str::trim) {
        Some("enforce") => Mode::Enforce,
        _ => Mode::Log,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    Green,
    Yellow,
    Red,
}

impl Color {
    pub fn word(self) -> &'static str {
        match self {
            Color::Green => "green",
            Color::Yellow => "yellow",
            Color::Red => "red",
        }
    }
}

/// What the gate does with one login.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Verdict {
    pub run: bool,
    pub color: Color,
    pub reason: Option<Reason>,
}

/// D4: in log mode everything runs (a missing ticket yellow, anything else red); in enforce
/// mode only a good ticket runs.
pub fn decide(mode: Mode, outcome: Result<(), Reason>) -> Verdict {
    match (outcome, mode) {
        (Ok(()), _) => Verdict {
            run: true,
            color: Color::Green,
            reason: None,
        },
        (Err(r), Mode::Log) => Verdict {
            run: true,
            color: if r == Reason::NoTicket {
                Color::Yellow
            } else {
                Color::Red
            },
            reason: Some(r),
        },
        (Err(r), Mode::Enforce) => Verdict {
            run: false,
            color: Color::Red,
            reason: Some(r),
        },
    }
}

pub struct Keys {
    p256: VerifyingKey,
    mldsa: login_mldsa::PublicKey,
}

fn lower_hex(s: &str, len: usize) -> bool {
    s.len() == len
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// One key file: a single line `<kind> <base64 standard> sha256:<hex of the decoded bytes>`,
/// the same shape as the host's owner file.
fn key_bytes(file: &str, kind: &str, len: usize) -> Result<Vec<u8>, Reason> {
    let mut lines = file.lines().filter(|l| !l.trim().is_empty());
    let (Some(line), None) = (lines.next(), lines.next()) else {
        return Err(Reason::KeysUnusable);
    };
    let fields: Vec<_> = line.split_ascii_whitespace().collect();
    let [k, public, fingerprint] = fields.as_slice() else {
        return Err(Reason::KeysUnusable);
    };
    let bytes = STANDARD.decode(public).map_err(|_| Reason::KeysUnusable)?;
    let fp = fingerprint
        .strip_prefix("sha256:")
        .ok_or(Reason::KeysUnusable)?;
    if *k != kind || bytes.len() != len || !lower_hex(fp, 64) || hex(&Sha256::digest(&bytes)) != fp
    {
        return Err(Reason::KeysUnusable);
    }
    Ok(bytes)
}

/// The one line a key file holds, as [`parse_keys`] reads it back:
/// `<kind> <base64 standard> sha256:<hex of the bytes>\n` (slice 3 commit 2: aibd writes the
/// ML-DSA one with it; the test kit's files are made the same way).
pub fn key_line(kind: &str, bytes: &[u8]) -> String {
    format!(
        "{kind} {} sha256:{}\n",
        STANDARD.encode(bytes),
        hex(&Sha256::digest(bytes))
    )
}

/// Both public key files as read; `None` for one that could not be read.
pub fn parse_keys(p256_file: Option<&str>, mldsa_file: Option<&str>) -> Result<Keys, Reason> {
    let p = key_bytes(p256_file.ok_or(Reason::KeysUnusable)?, "p256", 65)?;
    let m = key_bytes(
        mldsa_file.ok_or(Reason::KeysUnusable)?,
        "mldsa65",
        login_mldsa::PUBLIC_LEN,
    )?;
    if p[0] != 4 {
        return Err(Reason::KeysUnusable);
    }
    let p256 = VerifyingKey::from_sec1_bytes(&p).map_err(|_| Reason::KeysUnusable)?;
    let mldsa = login_mldsa::PublicKey::from_bytes(&m).ok_or(Reason::KeysUnusable)?;
    Ok(Keys { p256, mldsa })
}

fn decimal(s: &str) -> Option<u64> {
    // ASCII digits only, no sign, no leading zero (one spelling per number)
    if s.is_empty() || s.len() > 19 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if s.len() > 1 && s.starts_with('0') {
        return None;
    }
    s.parse().ok()
}

fn host_name_ok(h: &str) -> bool {
    (1..=16).contains(&h.len())
        && h.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

fn rid_ok(r: &str) -> bool {
    (1..=64).contains(&r.len())
        && r.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The text, fields in the one fixed order.
pub fn parse_text(text: &[u8]) -> Result<Ticket, Reason> {
    let text = std::str::from_utf8(text).map_err(|_| Reason::Malformed)?;
    let body = text.strip_suffix('\n').ok_or(Reason::Malformed)?;
    let lines: Vec<&str> = body.split('\n').collect();
    if lines.len() != FIELDS.len() {
        return Err(Reason::Malformed);
    }
    let mut v = Vec::with_capacity(FIELDS.len());
    for (line, key) in lines.iter().zip(FIELDS) {
        let value = line
            .strip_prefix(key)
            .and_then(|r| r.strip_prefix('='))
            .ok_or(Reason::Malformed)?;
        v.push(value);
    }
    if v[0] != VERSION
        || !rid_ok(v[1])
        || !lower_hex(v[2], 64)
        || !lower_hex(v[3], 32)
        || !lower_hex(v[5], 64)
    {
        return Err(Reason::Malformed);
    }
    let hosts: Vec<String> = v[4].split(',').map(str::to_owned).collect();
    let mut seen = std::collections::BTreeSet::new();
    if !hosts
        .iter()
        .all(|h| host_name_ok(h) && seen.insert(h.as_str()))
    {
        return Err(Reason::Malformed);
    }
    let (Some(nbf), Some(exp), Some(max)) = (decimal(v[6]), decimal(v[7]), decimal(v[8])) else {
        return Err(Reason::Malformed);
    };
    let ttl = exp.checked_sub(nbf).ok_or(Reason::Malformed)?;
    if !(TTL_MIN..=TTL_MAX).contains(&ttl) || !(1..=u64::from(MAX_DEFAULT)).contains(&max) {
        return Err(Reason::Malformed);
    }
    Ok(Ticket {
        rid: v[1].to_owned(),
        sheet: v[2].to_owned(),
        run: v[3].to_owned(),
        hosts,
        hostkey: v[5].to_owned(),
        nbf,
        exp,
        max: u32::try_from(max).map_err(|_| Reason::Malformed)?,
    })
}

/// The text of a ticket in the one fixed order (slice 3 commit 3: aibd issues with it), checked
/// by reading it back with [`parse_text`]: anything the gate would call `malformed` is refused
/// here, before anyone is asked for a finger.
#[allow(clippy::too_many_arguments)] // one argument per field, in the ticket's order
pub fn render_text(
    rid: &str,
    sheet: &str,
    run: &str,
    hosts: &[&str],
    hostkey: &str,
    nbf: u64,
    exp: u64,
    max: u32,
) -> Result<String, Reason> {
    let t = format!(
        "v={VERSION}\nrid={rid}\nsheet={sheet}\nrun={run}\nhosts={}\nhostkey={hostkey}\nnbf={nbf}\nexp={exp}\nmax={max}\n",
        hosts.join(",")
    );
    parse_text(t.as_bytes())?;
    Ok(t)
}

/// The wire form: `base64url(text) . base64url(p256 DER) . base64url(ML-DSA-65)`, no padding.
pub fn wire(text: &[u8], der: &[u8], ml: &[u8]) -> String {
    format!(
        "{}.{}.{}",
        URL_SAFE_NO_PAD.encode(text),
        URL_SAFE_NO_PAD.encode(der),
        URL_SAFE_NO_PAD.encode(ml)
    )
}

/// The three wire parts, decoded.
/// The decoded wire: text, P-256 DER, ML-DSA-65 signature.
pub type WireParts = (Vec<u8>, Vec<u8>, Vec<u8>);

pub fn split_wire(wire: &str) -> Result<WireParts, Reason> {
    if wire.len() > WIRE_MAX {
        return Err(Reason::Malformed);
    }
    let parts: Vec<&str> = wire.split('.').collect();
    let [t, p, m] = parts.as_slice() else {
        return Err(Reason::Malformed);
    };
    let d = |s: &str| URL_SAFE_NO_PAD.decode(s).map_err(|_| Reason::Malformed);
    Ok((d(t)?, d(p)?, d(m)?))
}

/// Parse the wire and check both signatures over the text. The text is parsed before any
/// signature work, so a malformed ticket never reaches the verifiers.
pub fn verify(keys: &Keys, wire: &str) -> Result<Ticket, Reason> {
    let (text, der, ml) = split_wire(wire)?;
    let ticket = parse_text(&text)?;
    let sig = Signature::from_der(&der).map_err(|_| Reason::BadP256)?;
    keys.p256.verify(&text, &sig).map_err(|_| Reason::BadP256)?;
    if !keys.mldsa.verify(&text, CTX, &ml) {
        return Err(Reason::BadMlDsa);
    }
    Ok(ticket)
}

/// The host key half of a ticket: sha256 of an ssh-ed25519 key blob (`string "ssh-ed25519",
/// string <32 bytes>`), 64 lower hex; `None` for anything but such a blob. aibd hashes the blob
/// the sheet's `# gate-ssh:` line gives, the gate the one in its own `.pub` file: the same bytes
/// give the same value on both ends.
pub fn hostkey_of_blob(blob: &[u8]) -> Option<String> {
    (blob.len() == 51 && blob.starts_with(b"\0\0\0\x0bssh-ed25519\0\0\0\x20"))
        .then(|| hex(&Sha256::digest(blob)))
}

/// [`hostkey_of_blob`] of the base64 (standard, padded) blob as known_hosts and `.pub` files
/// spell it.
pub fn hostkey_of_b64(b64: &str) -> Option<String> {
    hostkey_of_blob(&STANDARD.decode(b64).ok()?)
}

/// This host's `ssh_host_ed25519_key.pub`: one non-empty line `ssh-ed25519 <base64> [comment]`.
/// Anything else (no file, two keys, another kind) is `None`: the gate's own fault.
pub fn hostkey_of_pub(file: Option<&str>) -> Option<String> {
    let mut lines = file?.lines().filter(|l| !l.trim().is_empty());
    let (Some(line), None) = (lines.next(), lines.next()) else {
        return None;
    };
    let mut w = line.split_ascii_whitespace();
    if w.next()? != "ssh-ed25519" {
        return None;
    }
    hostkey_of_b64(w.next()?)
}

/// This host named, this host's key named, and `now` inside `[nbf − SKEW, exp + SKEW]`.
pub fn judge_time_host(t: &Ticket, me: &str, hostkey: &str, now: u64) -> Result<(), Reason> {
    if !t.hosts.iter().any(|h| h == me) {
        return Err(Reason::WrongHost);
    }
    if t.hostkey != hostkey {
        return Err(Reason::WrongHostkey);
    }
    if now.saturating_add(SKEW) < t.nbf {
        return Err(Reason::NotYetValid);
    }
    if now > t.exp.saturating_add(SKEW) {
        return Err(Reason::Expired);
    }
    Ok(())
}

/// The runs file for one run on this host: `exp=<n>\ncount=<n>\n`.
pub fn parse_run_file(s: &str) -> Option<(u64, u32)> {
    let b = s.strip_suffix('\n')?;
    let (e, c) = b.split_once('\n')?;
    let exp = decimal(e.strip_prefix("exp=")?)?;
    let count = u32::try_from(decimal(c.strip_prefix("count=")?)?).ok()?;
    Some((exp, count))
}

pub fn render_run_file(exp: u64, count: u32) -> String {
    format!("exp={exp}\ncount={count}\n")
}

/// One more connection for this run: the new count, or `TooMany` past `max`. An existing
/// file that cannot be read back is the gate's own fault, never a fresh start (no replay).
pub fn next_count(existing: Option<&str>, t: &Ticket) -> Result<u32, Reason> {
    let before = match existing {
        None => 0,
        Some(s) => parse_run_file(s).ok_or(Reason::CountUnusable)?.1,
    };
    let count = before.checked_add(1).ok_or(Reason::TooMany)?;
    if count > t.max {
        return Err(Reason::TooMany);
    }
    Ok(count)
}

/// A runs file may be removed once its ticket ended more than [`RUN_KEEP`] ago. A file that
/// cannot be read is kept (the next login with that run is refused as the gate's fault).
pub fn run_file_stale(content: &str, now: u64) -> bool {
    parse_run_file(content).is_some_and(|(exp, _)| now > exp.saturating_add(RUN_KEEP))
}

/// Everything in order for one login: no ticket, keys, signatures, host, host key and time.
/// The count is the I/O half's (it holds the lock) and goes through [`next_count`].
pub fn check(
    wire: Option<&str>,
    keys: Result<&Keys, Reason>,
    me: &str,
    hostkey: &str,
    now: u64,
) -> Result<Ticket, Reason> {
    let wire = wire.filter(|w| !w.is_empty()).ok_or(Reason::NoTicket)?;
    let t = verify(keys?, wire)?;
    judge_time_host(&t, me, hostkey, now)?;
    Ok(t)
}

/// Test owners, key files and signed tickets, shared with the gate's tests.
#[cfg(any(test, feature = "testkit"))]
#[allow(clippy::unwrap_used)] // test support only: was cfg(test), where clippy allows unwrap
pub mod testkit {
    use super::*;
    use p256::ecdsa::{signature::Signer, SigningKey};

    pub struct Owner {
        pub p: SigningKey,
        pub m: login_mldsa::TestSigner,
    }

    pub fn owner(seed: u8) -> Owner {
        let mut b = [seed; 32];
        b[0] = 1; // never the zero scalar
        Owner {
            p: SigningKey::from_slice(&b).unwrap(),
            m: login_mldsa::TestSigner::from_seed([seed; 32]),
        }
    }

    /// The owner's P-256 public key, SEC1 uncompressed (65 bytes, as the Secure Enclave gives it).
    pub fn p256_public(o: &Owner) -> Vec<u8> {
        o.p.verifying_key()
            .to_encoded_point(false)
            .as_bytes()
            .to_vec()
    }

    pub fn key_files(o: &Owner) -> (String, String) {
        let p = o.p.verifying_key().to_encoded_point(false);
        let m = o.m.public_bytes();
        (
            key_line("p256", p.as_bytes()),
            key_line("mldsa65", m.as_slice()),
        )
    }

    /// A test host's ed25519 public key blob (key bytes all 0x11), base64 as a `.pub` file has it.
    pub const HOSTKEY_B64: &str =
        "AAAAC3NzaC1lZDI1NTE5AAAAIBERERERERERERERERERERERERERERERERERERERERER";

    /// [`HOSTKEY_B64`]'s ticket value.
    pub fn hostkey() -> String {
        hostkey_of_b64(HOSTKEY_B64).unwrap()
    }

    /// The `.pub` file of the test host.
    pub fn hostkey_pub() -> String {
        format!("ssh-ed25519 {HOSTKEY_B64} root@test\n")
    }

    pub fn text(hosts: &str, nbf: u64, exp: u64, max: u32) -> String {
        format!(
            "v=2\nrid=r1\nsheet={}\nrun={}\nhosts={hosts}\nhostkey={}\nnbf={nbf}\nexp={exp}\nmax={max}\n",
            "a".repeat(64),
            "b".repeat(32),
            hostkey()
        )
    }

    pub fn sign(o: &Owner, text: &[u8]) -> (Vec<u8>, Vec<u8>) {
        let s: Signature = o.p.sign(text);
        (s.to_der().as_bytes().to_vec(), o.m.sign(text, CTX))
    }

    pub fn signed(o: &Owner, text: &str) -> String {
        let (d, m) = sign(o, text.as_bytes());
        wire(text.as_bytes(), &d, &m)
    }
}

#[cfg(test)]
mod tests {
    use super::testkit::*;
    use super::*;

    const NBF: u64 = 1_796_450_000;

    fn keys(o: &Owner) -> Keys {
        let (p, m) = key_files(o);
        parse_keys(Some(&p), Some(&m)).unwrap()
    }

    fn good_text() -> String {
        text("hosta,hostb", NBF, NBF + 1200, 32)
    }

    /// Slice 3 commit 3: what aibd renders is what the gate parses; a field the gate would
    /// refuse is refused before signing.
    #[test]
    fn render_text_reads_back_and_refuses_what_the_gate_refuses() {
        let sheet = "a".repeat(64);
        let run = "b".repeat(32);
        let t = render_text(
            "r1",
            &sheet,
            &run,
            &["gatea"],
            &hostkey(),
            NBF,
            NBF + 1800,
            4,
        )
        .unwrap();
        assert_eq!(t, text("gatea", NBF, NBF + 1800, 4), "reason: same_as_kit");
        let back = parse_text(t.as_bytes()).unwrap();
        assert_eq!(
            (back.hosts, back.max, back.exp - back.nbf),
            (vec!["gatea".to_owned()], 4, 1800)
        );
        for bad in [
            render_text(
                "r 1",
                &sheet,
                &run,
                &["gatea"],
                &hostkey(),
                NBF,
                NBF + 1800,
                4,
            ),
            render_text("r1", "A", &run, &["gatea"], &hostkey(), NBF, NBF + 1800, 4),
            render_text(
                "r1",
                &sheet,
                &run,
                &["GATEA"],
                &hostkey(),
                NBF,
                NBF + 1800,
                4,
            ),
            render_text(
                "r1",
                &sheet,
                &run,
                &["gatea"],
                &hostkey(),
                NBF,
                NBF + 600,
                4,
            ),
            render_text(
                "r1",
                &sheet,
                &run,
                &["gatea"],
                &hostkey(),
                NBF,
                NBF + 1800,
                0,
            ),
            render_text(
                "r1",
                &sheet,
                &run,
                &["gatea"],
                &hostkey(),
                NBF,
                NBF + 1800,
                33,
            ),
        ] {
            assert_eq!(bad, Err(Reason::Malformed), "reason: render_refuses");
        }
    }

    /// Slice 3 commit 2: the line aibd writes for a public key is the line the host reads.
    #[test]
    fn key_line_is_read_back_by_parse_keys() {
        let o = owner(7);
        let p = key_line(
            "p256",
            o.p.verifying_key().to_encoded_point(false).as_bytes(),
        );
        let m = key_line("mldsa65", &o.m.public_bytes());
        assert!(
            m.ends_with('\n') && m.lines().count() == 1,
            "reason: one line"
        );
        assert!(
            parse_keys(Some(&p), Some(&m)).is_ok(),
            "reason: key_line_reads_back"
        );
        // the kinds are not interchangeable
        assert_eq!(
            parse_keys(Some(&m), Some(&p)).err(),
            Some(Reason::KeysUnusable),
            "reason: key_line_kind_checked"
        );
    }

    #[test]
    fn a_good_ticket_passes_and_reads_back() {
        let o = owner(7);
        let t = check(
            Some(&signed(&o, &good_text())),
            Ok(&keys(&o)),
            "hosta",
            &hostkey(),
            NBF + 5,
        )
        .unwrap();
        assert_eq!(t.rid, "r1", "reason: rid");
        assert_eq!(t.hosts, ["hosta", "hostb"], "reason: hosts");
        assert_eq!(
            (t.nbf, t.exp, t.max),
            (NBF, NBF + 1200, 32),
            "reason: numbers"
        );
    }

    #[test]
    fn no_ticket_is_its_own_reason() {
        let o = owner(7);
        assert_eq!(
            check(None, Ok(&keys(&o)), "hosta", &hostkey(), NBF),
            Err(Reason::NoTicket)
        );
        assert_eq!(
            check(Some(""), Ok(&keys(&o)), "hosta", &hostkey(), NBF),
            Err(Reason::NoTicket)
        );
        // no ticket is told apart even when the keys are broken (a yellow, not a gate error)
        assert_eq!(
            check(None, Err(Reason::KeysUnusable), "hosta", &hostkey(), NBF),
            Err(Reason::NoTicket)
        );
    }

    #[test]
    fn p256_one_byte_off_refuses() {
        let o = owner(7);
        let t = good_text();
        let (mut d, m) = sign(&o, t.as_bytes());
        let n = d.len() - 1;
        d[n] ^= 1;
        assert_eq!(
            check(
                Some(&wire(t.as_bytes(), &d, &m)),
                Ok(&keys(&o)),
                "hosta",
                &hostkey(),
                NBF
            ),
            Err(Reason::BadP256)
        );
    }

    #[test]
    fn mldsa_one_byte_off_refuses() {
        let o = owner(7);
        let t = good_text();
        let (d, mut m) = sign(&o, t.as_bytes());
        m[100] ^= 1;
        assert_eq!(
            check(
                Some(&wire(t.as_bytes(), &d, &m)),
                Ok(&keys(&o)),
                "hosta",
                &hostkey(),
                NBF
            ),
            Err(Reason::BadMlDsa)
        );
    }

    #[test]
    fn a_signature_by_another_owner_refuses_on_each_half() {
        let (o, x) = (owner(7), owner(9));
        let t = good_text();
        let (d, _) = sign(&x, t.as_bytes());
        let (_, m) = sign(&o, t.as_bytes());
        assert_eq!(
            verify(&keys(&o), &wire(t.as_bytes(), &d, &m)),
            Err(Reason::BadP256)
        );
        let (d, _) = sign(&o, t.as_bytes());
        let (_, m) = sign(&x, t.as_bytes());
        assert_eq!(
            verify(&keys(&o), &wire(t.as_bytes(), &d, &m)),
            Err(Reason::BadMlDsa)
        );
    }

    #[test]
    fn mldsa_with_another_context_refuses() {
        let o = owner(7);
        let t = good_text();
        let (d, _) = sign(&o, t.as_bytes());
        let m = o.m.sign(t.as_bytes(), b"other");
        assert_eq!(
            verify(&keys(&o), &wire(t.as_bytes(), &d, m.as_slice())),
            Err(Reason::BadMlDsa)
        );
    }

    #[test]
    fn a_p256_signature_passes_with_either_s() {
        // the Secure Enclave does not normalise s: (r, s) and (r, n - s) are both valid ECDSA
        // signatures and both must pass, or about half of the owner's fingers would be refused
        let o = owner(7);
        let t = good_text();
        let (d, m) = sign(&o, t.as_bytes());
        let sig = Signature::from_der(&d).unwrap();
        let other = Signature::from_scalars(sig.r().to_bytes(), (-*sig.s()).to_bytes()).unwrap();
        assert_ne!(sig, other, "reason: two encodings");
        let k = keys(&o);
        for (name, s) in [("as made", sig), ("n - s", other)] {
            let w = wire(t.as_bytes(), s.to_der().as_bytes(), &m);
            assert!(verify(&k, &w).is_ok(), "reason: {name}");
        }
    }

    #[test]
    fn a_changed_text_fails_the_signatures() {
        let o = owner(7);
        let (d, m) = sign(&o, good_text().as_bytes());
        let other = text("hosta,hostb", NBF, NBF + 3600, 32);
        assert_eq!(
            verify(&keys(&o), &wire(other.as_bytes(), &d, &m)),
            Err(Reason::BadP256)
        );
    }

    #[test]
    fn host_not_in_list_refuses() {
        let o = owner(7);
        let w = signed(&o, &text("hostb", NBF, NBF + 1200, 32));
        assert_eq!(
            check(Some(&w), Ok(&keys(&o)), "hosta", &hostkey(), NBF),
            Err(Reason::WrongHost)
        );
        assert!(
            check(Some(&w), Ok(&keys(&o)), "hostb", &hostkey(), NBF).is_ok(),
            "reason: listed host"
        );
    }

    #[test]
    fn time_edges_with_the_120_second_skew() {
        let o = owner(7);
        let (k, w) = (keys(&o), signed(&o, &good_text()));
        let at = |now| check(Some(&w), Ok(&k), "hosta", &hostkey(), now).map(|_| ());
        assert_eq!(
            at(NBF - 121),
            Err(Reason::NotYetValid),
            "reason: before nbf-skew"
        );
        assert_eq!(at(NBF - 120), Ok(()), "reason: nbf-skew edge");
        assert_eq!(at(NBF + 1200 + 120), Ok(()), "reason: exp+skew edge");
        assert_eq!(
            at(NBF + 1200 + 121),
            Err(Reason::Expired),
            "reason: after exp+skew"
        );
    }

    #[test]
    fn ttl_is_held_between_1200_and_3600() {
        let o = owner(7);
        let k = keys(&o);
        for (ttl, ok) in [(1199, false), (1200, true), (3600, true), (3601, false)] {
            let w = signed(&o, &text("hosta", NBF, NBF + ttl, 32));
            assert_eq!(verify(&k, &w).is_ok(), ok, "reason: ttl {ttl}");
        }
        let w = signed(&o, &text("hosta", NBF, NBF - 1, 32));
        assert_eq!(
            verify(&k, &w),
            Err(Reason::Malformed),
            "reason: exp before nbf"
        );
    }

    #[test]
    fn max_is_between_1_and_32() {
        let o = owner(7);
        let k = keys(&o);
        for (max, ok) in [(0, false), (1, true), (32, true), (33, false)] {
            let w = signed(&o, &text("hosta", NBF, NBF + 1200, max));
            assert_eq!(verify(&k, &w).is_ok(), ok, "reason: max {max}");
        }
    }

    /// v2 (PLAN-ticket-cap-line r1, f163c M1): a ticket made for another host key is refused
    /// even on the host it names; the gate's own key file missing is the gate's fault.
    #[test]
    fn another_host_key_refuses_on_the_named_host() {
        let o = owner(7);
        let w = signed(&o, &good_text());
        let other =
            hostkey_of_blob(&[b"\0\0\0\x0bssh-ed25519\0\0\0\x20".as_slice(), &[0x22; 32]].concat())
                .unwrap();
        assert_eq!(
            check(Some(&w), Ok(&keys(&o)), "hosta", &other, NBF),
            Err(Reason::WrongHostkey),
            "reason: wrong_hostkey"
        );
        assert!(check(Some(&w), Ok(&keys(&o)), "hosta", &hostkey(), NBF).is_ok());
    }

    #[test]
    fn hostkey_values_come_only_from_one_ed25519_key() {
        assert_eq!(
            hostkey(),
            "4907c2faf4db2d4467f5c4e4571212f1f190dc528d00959e074a35dfdfa05783",
            "reason: sha256_of_blob (shasum -a 256 of the 51 bytes)"
        );
        assert_eq!(
            hostkey_of_pub(Some(&hostkey_pub())),
            Some(hostkey()),
            "reason: pub_file"
        );
        assert_eq!(
            hostkey_of_pub(Some(&format!("\n{}", hostkey_pub()))),
            Some(hostkey()),
            "reason: blank_lines_ok"
        );
        let no_comment = format!("ssh-ed25519 {HOSTKEY_B64}");
        assert_eq!(hostkey_of_pub(Some(&no_comment)), Some(hostkey()));
        for bad in [
            None,
            Some(String::new()),
            Some(format!("{}{}", hostkey_pub(), hostkey_pub())), // two keys
            Some(format!("ssh-rsa {HOSTKEY_B64}")),              // another kind word
            Some("ssh-ed25519 QUFB".to_owned()),                 // not a key blob
            Some("ssh-ed25519".to_owned()),
        ] {
            assert_eq!(hostkey_of_pub(bad.as_deref()), None, "reason: {bad:?}");
        }
        // a blob of the right length but another kind name
        let mut b = STANDARD.decode(HOSTKEY_B64).unwrap();
        b[14] = b'X';
        assert_eq!(hostkey_of_blob(&b), None, "reason: kind_in_blob");
        assert_eq!(hostkey_of_blob(&b[..50]), None, "reason: short_blob");
    }

    #[test]
    fn malformed_texts_are_refused_before_any_signature() {
        let good = good_text();
        let mut bad = vec![
            good.trim_end().to_owned(),                         // no last newline
            good.replacen("v=2", "v=1", 1),                     // version 1 (no host key)
            good.replacen("rid=r1\n", "", 1),                   // rid missing
            good.replacen("rid=r1", "rid=r 1", 1),              // rid charset
            good.replacen("v=2\nrid=r1\n", "rid=r1\nv=2\n", 1), // order
            format!("{good}max=32\n"),                          // repeated
            good.replacen("max=32\n", "max=32\nx=1\n", 1),      // unknown
            good.replacen(&"a".repeat(64), &"A".repeat(64), 1), // sheet upper hex
            good.replacen(&"b".repeat(32), &"b".repeat(31), 1), // run short
            good.replacen("hosta,hostb", "hosta,hosta", 1),     // host twice
            good.replacen("hosta,hostb", "hosta,", 1),          // empty host
            good.replacen("hosta,hostb", "HOSTA", 1),           // host case
            good.replacen(&format!("nbf={NBF}"), &format!("nbf=0{NBF}"), 1), // leading zero
            good.replacen(&format!("nbf={NBF}"), &format!("nbf=+{NBF}"), 1), // sign
            good.replacen("\n", "\r\n", 1),                     // CR
        ];
        bad.push(good.replacen("max=32", "max=", 1));
        let hk = format!("hostkey={}\n", hostkey());
        bad.push(good.replacen(&hk, "", 1)); // host key missing (a v1 text with v=2)
        bad.push(good.replacen(&hk, "", 1).replacen("v=2", "v=1", 1)); // a whole v1 ticket
        bad.push(good.replacen(&hostkey(), &hostkey().to_uppercase(), 1)); // host key upper hex
        bad.push(good.replacen(&hostkey(), &hostkey()[..63], 1)); // host key short
        for b in bad {
            assert_eq!(
                parse_text(b.as_bytes()),
                Err(Reason::Malformed),
                "reason: {b:?}"
            );
        }
        assert!(
            parse_text(good.as_bytes()).is_ok(),
            "reason: good one parses"
        );
        // a malformed text with garbage signatures is malformed, not bad-p256
        let o = owner(7);
        let w = wire(b"v=2\n", b"x", b"y");
        assert_eq!(verify(&keys(&o), &w), Err(Reason::Malformed));
    }

    #[test]
    fn wire_shape_is_three_base64url_parts_under_the_cap() {
        assert_eq!(split_wire("a.b").map(|_| ()), Err(Reason::Malformed));
        assert_eq!(split_wire("a.b.c.d").map(|_| ()), Err(Reason::Malformed));
        assert_eq!(
            split_wire("YQ.Yg.Yw==").map(|_| ()),
            Err(Reason::Malformed),
            "reason: padding"
        );
        assert_eq!(
            split_wire("Y+.Yg.Yw").map(|_| ()),
            Err(Reason::Malformed),
            "reason: std alphabet"
        );
        assert!(split_wire("YQ.Yg.Yw").is_ok(), "reason: good shape");
        let long = format!("{}.Yg.Yw", "Y".repeat(WIRE_MAX));
        assert_eq!(
            split_wire(&long).map(|_| ()),
            Err(Reason::Malformed),
            "reason: cap"
        );
        // a real ticket fits the cap
        let o = owner(7);
        assert!(
            signed(&o, &good_text()).len() <= WIRE_MAX,
            "reason: real size"
        );
    }

    #[test]
    fn key_files_must_be_one_line_of_the_right_kind_and_fingerprint() {
        let o = owner(7);
        let (p, m) = key_files(&o);
        assert!(parse_keys(Some(&p), Some(&m)).is_ok(), "reason: good");
        assert!(
            matches!(parse_keys(None, Some(&m)), Err(Reason::KeysUnusable)),
            "reason: p256 missing"
        );
        assert!(
            matches!(parse_keys(Some(&p), None), Err(Reason::KeysUnusable)),
            "reason: mldsa missing"
        );
        assert!(
            matches!(parse_keys(Some(&m), Some(&p)), Err(Reason::KeysUnusable)),
            "reason: swapped"
        );
        let two = format!("{p}{p}");
        assert!(
            matches!(parse_keys(Some(&two), Some(&m)), Err(Reason::KeysUnusable)),
            "reason: two lines"
        );
        let mut b = p.clone().into_bytes();
        let i = p.find("sha256:").unwrap() + 7;
        b[i] = if b[i] == b'0' { b'1' } else { b'0' };
        let fp_off = String::from_utf8(b).unwrap();
        assert!(
            matches!(
                parse_keys(Some(&fp_off), Some(&m)),
                Err(Reason::KeysUnusable)
            ),
            "reason: fingerprint"
        );
    }

    #[test]
    fn log_words_are_fixed_and_distinct() {
        // logins.log and `login-gate report` match on these words: changing one is a format change
        let all = [
            Reason::NoTicket,
            Reason::Malformed,
            Reason::BadP256,
            Reason::BadMlDsa,
            Reason::KeysUnusable,
            Reason::WrongHost,
            Reason::NotYetValid,
            Reason::Expired,
            Reason::TooMany,
            Reason::CountUnusable,
            Reason::HostUnset,
            Reason::WrongHostkey,
            Reason::HostkeyUnset,
        ];
        let words: Vec<_> = all.iter().map(|r| r.word()).collect();
        assert_eq!(
            words,
            [
                "no-ticket",
                "malformed",
                "bad-p256",
                "bad-mldsa",
                "gate-error-keys",
                "wrong-host",
                "not-yet-valid",
                "expired",
                "too-many",
                "gate-error-count",
                "gate-error-host",
                "wrong-hostkey",
                "gate-error-hostkey"
            ]
        );
        let colors: Vec<_> = [Color::Green, Color::Yellow, Color::Red]
            .iter()
            .map(|c| c.word())
            .collect();
        assert_eq!(colors, ["green", "yellow", "red"]);
    }

    #[test]
    fn mode_is_log_unless_the_file_says_enforce() {
        assert_eq!(parse_mode(None), Mode::Log, "reason: missing");
        assert_eq!(parse_mode(Some("")), Mode::Log, "reason: empty");
        assert_eq!(parse_mode(Some("ENFORCE")), Mode::Log, "reason: case");
        assert_eq!(
            parse_mode(Some("enforce now")),
            Mode::Log,
            "reason: garbage"
        );
        assert_eq!(parse_mode(Some("log\n")), Mode::Log, "reason: log");
        assert_eq!(
            parse_mode(Some("enforce\n")),
            Mode::Enforce,
            "reason: enforce"
        );
    }

    #[test]
    fn decide_runs_everything_in_log_and_only_green_in_enforce() {
        let green = decide(Mode::Enforce, Ok(()));
        assert_eq!((green.run, green.color), (true, Color::Green));
        let v = decide(Mode::Log, Err(Reason::NoTicket));
        assert_eq!(
            (v.run, v.color),
            (true, Color::Yellow),
            "reason: log no ticket"
        );
        for r in [
            Reason::Malformed,
            Reason::BadP256,
            Reason::BadMlDsa,
            Reason::KeysUnusable,
            Reason::WrongHost,
            Reason::NotYetValid,
            Reason::Expired,
            Reason::TooMany,
            Reason::CountUnusable,
            Reason::HostUnset,
            Reason::WrongHostkey,
            Reason::HostkeyUnset,
        ] {
            let l = decide(Mode::Log, Err(r));
            assert_eq!((l.run, l.color), (true, Color::Red), "reason: log {r:?}");
            let e = decide(Mode::Enforce, Err(r));
            assert_eq!(
                (e.run, e.color),
                (false, Color::Red),
                "reason: enforce {r:?}"
            );
        }
        let e = decide(Mode::Enforce, Err(Reason::NoTicket));
        assert!(!e.run, "reason: enforce no ticket");
    }

    #[test]
    fn counts_go_up_to_max_and_a_broken_file_is_not_a_fresh_start() {
        let t = parse_text(text("hosta", NBF, NBF + 1200, 2).as_bytes()).unwrap();
        assert_eq!(next_count(None, &t), Ok(1));
        assert_eq!(next_count(Some(&render_run_file(t.exp, 1)), &t), Ok(2));
        assert_eq!(
            next_count(Some(&render_run_file(t.exp, 2)), &t),
            Err(Reason::TooMany)
        );
        assert_eq!(next_count(Some("garbage"), &t), Err(Reason::CountUnusable));
        assert_eq!(next_count(Some(""), &t), Err(Reason::CountUnusable));
    }

    #[test]
    fn run_files_are_cleared_only_a_day_after_their_ticket_ended() {
        let f = render_run_file(NBF + 1200, 3);
        assert!(
            !run_file_stale(&f, NBF + 1200 + RUN_KEEP),
            "reason: on the edge kept"
        );
        assert!(
            run_file_stale(&f, NBF + 1200 + RUN_KEEP + 1),
            "reason: past the edge"
        );
        assert!(
            !run_file_stale("garbage", u64::MAX),
            "reason: unreadable kept"
        );
    }
}
