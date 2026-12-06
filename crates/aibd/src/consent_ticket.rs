//! The root login run ticket consent issues for a SIGN sheet (PLAN-login-ticket-issue-aibd-08de5-1205
//! r1 §1, r2; slice 3 commit 3). The pure half: which sheets get one, its text, the ML-DSA half,
//! the self-check and what the done record keeps. [`crate::consent_run`] wires it in.
//!
//! - **Who gets one:** a sheet whose `HOST=` / `H1=` / `H2=` lines name a gate host: one whose
//!   entry in this Mac's `~/.ez2-aib/hosts.json` has `login_gate` ([`aib_signlint::gates`];
//!   ebab8 22:36 A: no host word in the public code; Andy 12-05 16:28: only the host that runs the
//!   gate). The rescue system is its own entry without one (it runs no gate, c2f0b N1). An
//!   unreadable book names no gate host: no ticket, the sheet runs as before (log period). Any
//!   other sheet goes on as before: the finger signs [`super::consent_run::binding`].
//! - **One finger:** the owner key (Secure Enclave, P-256, ECDSA over SHA-256, DER) signs the
//!   ticket text itself instead of the binding; the text carries the sheet's sha256 and the
//!   request id, so what is bound only grows (D3). `nbf` is the moment the owner is asked, so the
//!   ticket lives [`TTL_FLOOR`]..=[`aib_login_ticket::TTL_MAX`] from then (甲, r0 §1.4): a slow
//!   finger shortens it by at most the window's 300 s.
//! - **ML-DSA half:** signed with the key of `aibd ctl login-key init` ([`crate::login_key`]),
//!   hedged: 32 fresh random bytes each time (c2f0b 07:40); never the deterministic variant here.
//! - **Self-check:** the wire is read back by the gate's own [`aib_login_ticket::check`] with this
//!   Mac's two public keys, host and `nbf` as now; a ticket that would not pass is not handed out.
//! - **Not a gate before S2:** a sheet runs whether or not a ticket could be made (log period);
//!   the done record says which ([`TICKET_STATE`]). The ticket goes into the run's environment
//!   only ([`TICKET_ENV`]), never into the sheet's parameters; no sheet sends it before S2.
//! - **The done record keeps no signature** (c2f0b L2 r1): the text, both signatures' sha256 and
//!   [`SIG_KIND`]; the signatures themselves would be the pass while the ticket lives.
//! - Unix only in practice: Windows has no consent finger path yet, so no ticket there.

use std::path::Path;

use aib_login_ticket::mldsa::SigningKey;
use aib_login_ticket::{Keys, Reason};
use aib_signlint::gates::GateBook;
use serde_json::Value;

/// The environment name the wire goes in, in the environment of the `/usr/bin/ssh` consent itself
/// starts only (PLAN-ticket-cap-line 乙′; the gate reads the same name). Never the sheet's.
pub const TICKET_ENV: &str = "EZ2_RUN_TICKET";
/// The done record's `sig_kind` when the finger signed a ticket (none: the binding).
pub const SIG_KIND: &str = "ticket-v2";
/// The done record's key that says what became of the ticket for this sheet.
pub const TICKET_STATE: &str = "login_ticket";
/// `# login-max: N`, 1..=[`aib_login_ticket::MAX_DEFAULT`]: the logins this sheet really makes
/// (RULING-ticket-env 4: no spare, no default). A gate host sheet without it gets no ticket.
pub const MAX_LINE: &str = "# login-max:";
/// `# login-ttl: N` seconds, held in [`TTL_FLOOR`]..=[`aib_login_ticket::TTL_MAX`].
pub const TTL_LINE: &str = "# login-ttl:";
/// A ticket's life when the sheet does not say.
pub const TTL_DEFAULT: u64 = 1800;
/// The shortest life asked: the gate's floor plus the longest the finger window waits, so a
/// ticket is never shorter than the gate allows when it reaches the host (甲, r0 §1.4).
pub const TTL_FLOOR: u64 = aib_login_ticket::TTL_MIN + crate::consent_run::ASK_LIMIT.as_secs();
/// Lines of the sheet read for the two header lines.
const HEAD_LINES: usize = 60;

/// The gate words of the sheet's hosts, each once, in the order first named (case-insensitive,
/// whole value; the names come from `book`).
pub fn ticket_hosts(hosts: &[String], book: &GateBook) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for h in hosts {
        if let Some(w) = book.word_of(h) {
            if !v.iter().any(|x| x == w) {
                v.push(w.to_owned());
            }
        }
    }
    v
}

fn header_number(bytes: &[u8], prefix: &str) -> Option<u64> {
    let text = String::from_utf8_lossy(bytes);
    text.lines()
        .take(HEAD_LINES)
        .find_map(|l| l.trim_start().strip_prefix(prefix))
        .map(str::trim)
        .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) && n.len() <= 6)
        .and_then(|n| n.parse().ok())
}

/// The sheet's `# login-max: N` when it is 1..=32; `None` otherwise (then no ticket).
pub fn login_max(bytes: &[u8]) -> Option<u32> {
    header_number(bytes, MAX_LINE)
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| (1..=aib_login_ticket::MAX_DEFAULT).contains(n))
}

/// The sheet's `# login-ttl: N` held in [`TTL_FLOOR`]..=TTL_MAX, else [`TTL_DEFAULT`].
pub fn login_ttl(bytes: &[u8]) -> u64 {
    header_number(bytes, TTL_LINE).map_or(TTL_DEFAULT, |n| {
        n.clamp(TTL_FLOOR, aib_login_ticket::TTL_MAX)
    })
}

/// The window's extra line for a sheet that gets a ticket (f163c N2 r0): what the host will
/// get, so what the owner presses for is what the gate sees. The life is said from the moment of
/// pressing (`nbf` is when the window opens); the done record keeps the exact `nbf` / `exp`.
///
/// v2 (PLAN-ticket-cap-line r1): a second line says where the ssh goes and which host key the
/// ticket names, so the owner sees the target before pressing (the sheet's header gives both).
pub fn window_line(p: &Plan) -> String {
    format!(
        "這次會發登入票給 {}:最多 {} 次登入、按下後 {} 分鐘內有效\n連到 {} · 主機鑰匙 SHA256 前 16:{}",
        p.host,
        p.max,
        (p.exp - p.nbf) / 60,
        p.host_name,
        &p.hostkey[..16]
    )
}

/// `shown` with [`window_line`] put before its last line (the line that says when to cancel).
pub fn with_window_line(shown: &str, p: &Plan) -> String {
    match shown.rsplit_once('\n') {
        Some((head, last)) => format!("{head}\n{}\n{last}", window_line(p)),
        None => format!("{shown}\n{}", window_line(p)),
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn sha256_hex(b: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex(&Sha256::digest(b))
}

/// What issues tickets on this Mac: the ML-DSA key and both public keys for the self-check.
pub struct Issuer {
    key: SigningKey,
    keys: Keys,
    /// Fills a buffer with random bytes (`getrandom`; tests give their own).
    pub rnd: fn(&mut [u8]) -> bool,
    /// Seconds since the epoch.
    pub now: fn() -> u64,
}

fn system_rnd(b: &mut [u8]) -> bool {
    getrandom::fill(b).is_ok()
}

fn system_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// A ticket text ready for the owner's finger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub text: String,
    pub host: String,
    /// Where the ssh goes, from the sheet's `# gate-ssh:` line (shown in the window).
    pub host_name: String,
    /// The ticket's `hostkey=`: sha256 of that line's HostKey blob (v2).
    pub hostkey: String,
    pub nbf: u64,
    pub exp: u64,
    pub max: u32,
}

/// A ticket made: the wire for the run's environment and what the done record keeps.
pub struct Issued {
    pub wire: String,
    pub record: Vec<(String, Value)>,
}

impl Issuer {
    /// From the seed `aibd ctl login-key init` kept and the owner key's public bytes; the
    /// reason when either is missing or unusable.
    pub fn load(data: &Path, owner_public: Option<&[u8]>) -> Result<Self, &'static str> {
        let owner_public = owner_public.ok_or("no_owner_public_key")?;
        let p = crate::login_key::dir(data).join(crate::login_key::SEED);
        let seed = zeroize::Zeroizing::new(std::fs::read(&p).map_err(|_| "no_login_key")?);
        let seed: &[u8; SigningKey::SEED_LEN] = seed
            .as_slice()
            .try_into()
            .map_err(|_| "login_key_unusable")?;
        Self::new(SigningKey::from_seed(seed), owner_public)
    }

    /// From a key in memory (tests, fixtures).
    pub fn new(key: SigningKey, owner_public: &[u8]) -> Result<Self, &'static str> {
        let keys = aib_login_ticket::parse_keys(
            Some(&aib_login_ticket::key_line("p256", owner_public)),
            Some(&aib_login_ticket::key_line("mldsa65", &key.public_bytes())),
        )
        .map_err(|_| "login_keys_unusable")?;
        Ok(Self {
            key,
            keys,
            rnd: system_rnd,
            now: system_now,
        })
    }

    /// The ticket to ask the finger for, or `None` when the sheet names no gate host of `book`.
    pub fn plan(
        &self,
        hosts: &[String],
        book: &GateBook,
        sheet_sha: &str,
        rid: &str,
        bytes: &[u8],
    ) -> Option<Result<Plan, &'static str>> {
        let words = ticket_hosts(hosts, book);
        let host = words.first()?.clone();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        Some(self.plan_for(host, &words, sheet_sha, rid, bytes))
    }

    fn plan_for(
        &self,
        host: String,
        words: &[&str],
        sheet_sha: &str,
        rid: &str,
        bytes: &[u8],
    ) -> Result<Plan, &'static str> {
        let max = login_max(bytes).ok_or("no_login_max")?;
        // v2: the ticket names the host key the sheet's `# gate-ssh:` line pins; a sheet without
        // that line reaches the gate host by no capability line, so it gets no ticket either
        let ssh = crate::consent_cap::ssh_line(bytes)?;
        let hostkey = aib_login_ticket::hostkey_of_b64(&ssh.host_key).ok_or("gate_ssh_hostkey")?;
        let mut run = [0u8; 16];
        if !(self.rnd)(&mut run) {
            return Err("ticket_random");
        }
        let nbf = (self.now)();
        let exp = nbf + login_ttl(bytes);
        let text = aib_login_ticket::render_text(
            rid,
            sheet_sha,
            &hex(&run),
            words,
            &hostkey,
            nbf,
            exp,
            max,
        )
        .map_err(|_| "ticket_text")?;
        Ok(Plan {
            text,
            host,
            host_name: ssh.host_name,
            hostkey,
            nbf,
            exp,
            max,
        })
    }

    /// After the finger: the ML-DSA half (hedged), the wire, and the gate's own check of it.
    pub fn finish(&self, plan: &Plan, der: &[u8]) -> Result<Issued, &'static str> {
        let mut rnd = zeroize::Zeroizing::new([0u8; 32]);
        if !(self.rnd)(&mut rnd[..]) {
            return Err("ticket_random");
        }
        let ml = self
            .key
            .sign(plan.text.as_bytes(), aib_login_ticket::CTX, &rnd)
            .ok_or("ticket_mldsa")?;
        let wire = aib_login_ticket::wire(plan.text.as_bytes(), der, &ml);
        aib_login_ticket::check(
            Some(&wire),
            Ok(&self.keys),
            &plan.host,
            &plan.hostkey,
            plan.nbf,
        )
        .map_err(|r| match r {
            Reason::BadP256 => "ticket_selfcheck_p256",
            Reason::BadMlDsa => "ticket_selfcheck_mldsa",
            _ => "ticket_selfcheck",
        })?;
        let record = vec![
            ("sig_kind".to_owned(), Value::from(SIG_KIND)),
            ("ticket".to_owned(), Value::from(plan.text.clone())),
            ("host_name".to_owned(), Value::from(plan.host_name.clone())),
            ("p256_sig_sha256".to_owned(), Value::from(sha256_hex(der))),
            ("mldsa_sig_sha256".to_owned(), Value::from(sha256_hex(&ml))),
        ];
        Ok(Issued { wire, record })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_owned()).collect()
    }

    use aib_login_ticket::testkit;

    /// The cross-end fixture (PLAN r2): one ticket aibd signs, the host gate reads.
    pub(crate) const FIXTURE: &str =
        include_str!("../../aib-login-ticket/fixtures/cross-end/ticket-v2.txt");
    const SEED: u8 = 21;
    const NOW: u64 = 1_796_450_000;
    const SHA: &str = "c0ffee0000000000000000000000000000000000000000000000000000c0ffee";
    const SHEET: &[u8] = b"#!/bin/bash\nHOST=gate-a-ts\n# login-max: 3\n# login-ttl: 2400\n# gate-ssh: HostName=192.0.2.5 User=root Port=22 IdentityFile=/k HostKey=AAAAC3NzaC1lZDI1NTE5AAAAIBERERERERERERERERERERERERERERERERERERERERER\n";

    fn zeros(b: &mut [u8]) -> bool {
        b.fill(0);
        true
    }

    fn fixed_now() -> u64 {
        NOW
    }

    /// The test owner `SEED` (testkit) as an issuer: same P-256 key, same ML-DSA seed.
    fn issuer(rnd: fn(&mut [u8]) -> bool) -> (testkit::Owner, Issuer) {
        let o = testkit::owner(SEED);
        let mut i = Issuer::new(
            SigningKey::from_seed(&[SEED; SigningKey::SEED_LEN]),
            &testkit::p256_public(&o),
        )
        .unwrap();
        i.rnd = rnd;
        i.now = fixed_now;
        (o, i)
    }

    fn fixture(key: &str) -> &'static str {
        FIXTURE
            .lines()
            .find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix('=')))
            .unwrap()
    }

    /// The gate host book a test Mac's hosts.json gives (ebab8 22:36 A).
    pub(crate) fn book() -> GateBook {
        GateBook::parse(BOOK_JSON)
    }

    pub(crate) const BOOK_JSON: &str = r#"{"servers": [
        {"name": "A", "ssh": "gate-a-ts", "login_gate": "gatea"},
        {"name": "R", "ssh": "gate-a-rescue"},
        {"name": "B", "ssh": "plain-b-ts"}
    ]}"#;

    fn gate_a() -> Vec<String> {
        vec!["gate-a-ts".to_owned()]
    }

    #[test]
    fn the_ticket_carries_sheet_sha_and_rid() {
        let (_, i) = issuer(zeros);
        let p = i
            .plan(&gate_a(), &book(), SHA, "r-42", SHEET)
            .unwrap()
            .unwrap();
        let t = aib_login_ticket::parse_text(p.text.as_bytes()).unwrap();
        assert_eq!(
            (t.sheet.as_str(), t.rid.as_str()),
            (SHA, "r-42"),
            "reason: d3_binding_in_ticket"
        );
        assert_eq!(t.hosts, vec!["gatea".to_owned()]);
        assert_eq!(
            (t.nbf, t.exp - t.nbf, t.max),
            (NOW, 2400, 3),
            "reason: header_lines"
        );
        assert!(
            i.plan(&["host-a".to_owned()], &book(), SHA, "r-42", SHEET)
                .is_none(),
            "reason: not_a_gate_host"
        );
        // v2: the host key the sheet pins, the same value the gate computes from its .pub file
        let pinned = crate::consent_cap::ssh_line(SHEET).unwrap().host_key;
        let gate_side =
            aib_login_ticket::hostkey_of_pub(Some(&format!("ssh-ed25519 {pinned} root@gatea\n")));
        assert_eq!(
            (Some(t.hostkey.clone()), p.host_name.as_str()),
            (gate_side, "192.0.2.5"),
            "reason: same_ed25519_same_hostkey_both_ends"
        );
        assert_eq!(t.hostkey, testkit::hostkey());
        // a gate host sheet without the `# gate-ssh:` line, or with a bad key there: no ticket
        let no_line = b"#!/bin/bash\nHOST=gate-a-ts\n# login-max: 3\n";
        assert_eq!(
            i.plan(&gate_a(), &book(), SHA, "r1", no_line),
            Some(Err("no_gate_ssh_line")),
            "reason: v2_needs_the_ssh_line"
        );
        // an id the gate would refuse makes no ticket, it does not stop the sheet
        assert_eq!(
            i.plan(&gate_a(), &book(), SHA, "r 42", SHEET),
            Some(Err("ticket_text"))
        );
    }

    #[test]
    fn the_ticket_verifies_with_the_gate_parser() {
        let (o, i) = issuer(system_rnd);
        let p = i
            .plan(&gate_a(), &book(), SHA, "r1", SHEET)
            .unwrap()
            .unwrap();
        let (der, _) = testkit::sign(&o, p.text.as_bytes());
        let done = i.finish(&p, &der).unwrap();
        let keys = aib_login_ticket::parse_keys(
            Some(&testkit::key_files(&o).0),
            Some(&aib_login_ticket::key_line(
                "mldsa65",
                &SigningKey::from_seed(&[SEED; 32]).public_bytes(),
            )),
        )
        .unwrap();
        assert!(
            aib_login_ticket::check(
                Some(&done.wire),
                Ok(&keys),
                "gatea",
                &testkit::hostkey(),
                NOW + 60
            )
            .is_ok(),
            "reason: gate_takes_it"
        );
        // a finger that signed something else: the self-check refuses to hand it out
        let (other, _) = testkit::sign(&o, b"not the ticket");
        assert_eq!(i.finish(&p, &other).err(), Some("ticket_selfcheck_p256"));
    }

    #[test]
    fn consent_ticket_mldsa_is_hedged() {
        let (o, i) = issuer(system_rnd);
        let p = i
            .plan(&gate_a(), &book(), SHA, "r1", SHEET)
            .unwrap()
            .unwrap();
        let (der, _) = testkit::sign(&o, p.text.as_bytes());
        let ml = |w: &str| w.rsplit('.').next().unwrap().to_owned();
        let a = i.finish(&p, &der).unwrap().wire;
        let b = i.finish(&p, &der).unwrap().wire;
        assert_ne!(ml(&a), ml(&b), "reason: mldsa_hedged");
    }

    /// PLAN r2 (c2f0b 07:40, f163c L1): text and ML-DSA part compared byte for byte (the
    /// fixture uses the deterministic variant, zero rnd, tests only); the P-256 part is checked by
    /// verifying (the Secure Enclave's signatures are not deterministic). `AIB_WRITE_FIXTURE=1`
    /// writes the file instead.
    #[test]
    fn consent_ticket_wire_matches_the_fixture() {
        let (o, i) = issuer(zeros);
        let p = i
            .plan(&gate_a(), &book(), SHA, "r1", SHEET)
            .unwrap()
            .unwrap();
        let (der, _) = testkit::sign(&o, p.text.as_bytes());
        let wire = i.finish(&p, &der).unwrap().wire;
        if std::env::var_os("AIB_WRITE_FIXTURE").is_some() {
            let f = format!(
                "# Cross-end login ticket (PLAN-login-ticket-issue-aibd r2): aibd's consent_ticket test signs it\n\
                 # (owner = testkit::owner(seed), ML-DSA seed = [seed; 32], zero rnd), the host gate's test reads it.\n\
                 # Regenerate: AIB_WRITE_FIXTURE=1 cargo test -p aibd --lib consent_ticket_wire_matches_the_fixture\n\
                 # hostkey_pub = the sheet's `# gate-ssh:` HostKey as the host's .pub file has it (v2).\n\
                 seed={SEED}\nhost=gatea\nhostkey_pub=ssh-ed25519 {}\nnow={NOW}\nwire={wire}\n",
                crate::consent_cap::ssh_line(SHEET).unwrap().host_key
            );
            std::fs::write(
                concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../aib-login-ticket/fixtures/cross-end/ticket-v2.txt"
                ),
                f,
            )
            .unwrap();
            return;
        }
        let parts = |w: &str| -> Vec<String> { w.split('.').map(str::to_owned).collect() };
        let (ours, theirs) = (parts(&wire), parts(fixture("wire")));
        assert_eq!(ours[0], theirs[0], "reason: text_bytes");
        assert_eq!(ours[2], theirs[2], "reason: mldsa_bytes");
        let fixture_text = aib_login_ticket::split_wire(fixture("wire")).unwrap().0;
        let keys = aib_login_ticket::parse_keys(
            Some(&testkit::key_files(&o).0),
            Some(&aib_login_ticket::key_line(
                "mldsa65",
                &SigningKey::from_seed(&[SEED; 32]).public_bytes(),
            )),
        )
        .unwrap();
        assert!(
            aib_login_ticket::check(
                Some(fixture("wire")),
                Ok(&keys),
                "gatea",
                &testkit::hostkey(),
                NOW
            )
            .is_ok(),
            "reason: fixture_p256_verifies"
        );
        assert_eq!(fixture_text, p.text.as_bytes(), "reason: same_text");
    }

    #[test]
    fn done_record_has_no_signature_bytes() {
        use base64::Engine;
        let (o, i) = issuer(system_rnd);
        let p = i
            .plan(&gate_a(), &book(), SHA, "r1", SHEET)
            .unwrap()
            .unwrap();
        let (der, _) = testkit::sign(&o, p.text.as_bytes());
        let done = i.finish(&p, &der).unwrap();
        let rec = serde_json::to_string(&done.record).unwrap();
        let parts: Vec<&str> = done.wire.split('.').collect();
        let b64 = base64::engine::general_purpose::STANDARD.encode(&der);
        for secret in [parts[1], parts[2], &hex(&der), &b64] {
            assert!(!rec.contains(secret), "reason: no_signature_bytes");
        }
        let keys: Vec<&str> = done.record.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            keys,
            [
                "sig_kind",
                "ticket",
                "host_name",
                "p256_sig_sha256",
                "mldsa_sig_sha256"
            ]
        );
        assert_eq!(done.record[0].1, SIG_KIND);
        assert_eq!(done.record[2].1, "192.0.2.5");
        assert_eq!(done.record[3].1, sha256_hex(&der));
    }

    #[test]
    fn a_sheet_without_a_gate_host_gets_no_ticket() {
        let b = book();
        assert!(ticket_hosts(&s(&["host-a", "plain-b-ts"]), &b).is_empty());
        assert!(ticket_hosts(&[], &b).is_empty());
        assert_eq!(
            ticket_hosts(&s(&["GATE-A-TS", "gatea"]), &b),
            vec!["gatea"],
            "reason: once"
        );
        // no book (hosts.json missing or malformed): no gate host, no ticket
        assert!(ticket_hosts(&s(&["gate-a-ts"]), &GateBook::default()).is_empty());
    }

    #[test]
    fn the_rescue_entry_gets_no_ticket() {
        let b = book();
        assert!(ticket_hosts(&s(&["gate-a-rescue"]), &b).is_empty());
        assert!(
            ticket_hosts(&s(&["gate-a-tss", "xgatea"]), &b).is_empty(),
            "reason: whole value only"
        );
    }

    #[test]
    fn ttl_from_header_clamped() {
        assert_eq!(login_ttl(b"#!/bin/bash\n"), TTL_DEFAULT);
        assert_eq!(login_ttl(b"# login-ttl: 2400\n"), 2400);
        assert_eq!(login_ttl(b"# login-ttl: 60\n"), TTL_FLOOR, "reason: floor");
        assert_eq!(TTL_FLOOR, 1500, "reason: gate floor plus the window");
        assert_eq!(login_ttl(b"# login-ttl: 99999\n"), 3600, "reason: ceiling");
        assert_eq!(
            login_ttl(b"# login-ttl: -5\n"),
            TTL_DEFAULT,
            "reason: not a number"
        );
    }

    /// RULING-ticket-env 4: the sheet says the logins it makes; no default, no spare.
    #[test]
    fn login_max_is_what_the_sheet_says() {
        assert_eq!(login_max(b"#!/bin/bash\n"), None, "reason: no_default");
        assert_eq!(login_max(b"# login-max: 2\n"), Some(2));
        assert_eq!(
            login_max(b"# login-max: 32\n"),
            Some(32),
            "reason: up to the gate's cap"
        );
        assert_eq!(
            login_max(b"# login-max: 33\n"),
            None,
            "reason: past the cap"
        );
        assert_eq!(login_max(b"# login-max: 0\n"), None);
        let far = format!("{}# login-max: 9\n", "#\n".repeat(HEAD_LINES));
        assert_eq!(login_max(far.as_bytes()), None, "reason: head lines only");
        let (_, i) = issuer(zeros);
        assert_eq!(
            i.plan(
                &gate_a(),
                &book(),
                SHA,
                "r1",
                b"#!/bin/bash\nHOST=gate-a-ts\n"
            ),
            Some(Err("no_login_max")),
            "reason: gate_sheet_without_max_gets_none"
        );
    }
}
