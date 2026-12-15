//! The Ez2 host test code (PLAN-ez2-testcode-min-aib-side-c2f0b-1130 §1, 3e53b BOTTOMLINE): a
//! one-time Ed25519 CA, created from a seed in memory, signs OpenSSH user certificates
//! (PROTOCOL.certkeys) for one public key of Andy's machine, then is dropped (`SigningKey` wipes
//! itself). The certificate is the test code: without the matching private key it opens nothing.
//! No critical options and no extensions (no pty, no forwarding, no agent): the host's principal
//! line runs the gate.
use ed25519_dalek::{Signer, SigningKey};
use zeroize::Zeroizing;

/// Ez2.PAGE roles (the gate's list).
const ROLES: [&str; 6] = ["owner", "admin", "editor", "publisher", "analyst", "viewer"];

fn put(o: &mut Vec<u8>, b: &[u8]) {
    o.extend_from_slice(&(b.len() as u32).to_be_bytes());
    o.extend_from_slice(b);
}

fn ed_blob(pk: &[u8; 32]) -> Vec<u8> {
    let mut b = Vec::with_capacity(51);
    put(&mut b, b"ssh-ed25519");
    put(&mut b, pk);
    b
}

/// `ez2:<customer>:<role>`, the only principal shape the host knows.
pub fn principal_ok(p: &str) -> bool {
    let f: Vec<&str> = p.split(':').collect();
    match f.as_slice() {
        ["ez2", c, r] => {
            (1..=32).contains(&c.len())
                && c.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                && ROLES.contains(r)
        }
        _ => false,
    }
}

pub fn b64(b: &[u8], pad: bool) -> String {
    let t = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::with_capacity(b.len().div_ceil(3) * 4);
    for ch in b.chunks(3) {
        let v = u32::from(ch[0]) << 16
            | u32::from(*ch.get(1).unwrap_or(&0)) << 8
            | u32::from(*ch.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= ch.len() {
                o.push(t[(v >> (18 - 6 * i) & 63) as usize] as char);
            } else if pad {
                o.push('=');
            }
        }
    }
    o
}

fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let (mut v, mut n) = (0u32, 0u32);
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

/// The 32-byte key in an `ssh-ed25519 <b64> [comment]` public-key line; anything else (another key
/// type, a private key, a certificate) ⇒ `None`.
pub fn read_pub(text: &str) -> Option<[u8; 32]> {
    let mut f = text.trim().split(' ');
    if f.next()? != "ssh-ed25519" {
        return None;
    }
    let blob = b64_decode(f.next()?)?;
    let pk: [u8; 32] = blob.get(19..)?.try_into().ok()?;
    (blob.len() == 51 && blob[..19] == ed_blob(&pk)[..19]).then_some(pk)
}

/// `SHA256:…` as `ssh-keygen -lf` prints it.
pub fn fingerprint(blob: &[u8]) -> String {
    use sha2::Digest;
    format!("SHA256:{}", b64(&sha2::Sha256::digest(blob), false))
}

/// What one certificate says besides the keys.
pub struct Spec<'a> {
    pub nonce: [u8; 32],
    pub serial: u64,
    pub key_id: &'a str,
    pub principal: &'a str,
    pub valid_after: u64,
    pub valid_before: u64,
}

/// The certificate blob for `user`, signed by `ca`.
pub fn user_cert(ca: &SigningKey, user: &[u8; 32], s: &Spec) -> Vec<u8> {
    let mut c = Vec::with_capacity(400);
    put(&mut c, b"ssh-ed25519-cert-v01@openssh.com");
    put(&mut c, &s.nonce);
    put(&mut c, user);
    c.extend_from_slice(&s.serial.to_be_bytes());
    c.extend_from_slice(&1u32.to_be_bytes()); // SSH_CERT_TYPE_USER
    put(&mut c, s.key_id.as_bytes());
    let mut p = Vec::new();
    put(&mut p, s.principal.as_bytes());
    put(&mut c, &p);
    c.extend_from_slice(&s.valid_after.to_be_bytes());
    c.extend_from_slice(&s.valid_before.to_be_bytes());
    put(&mut c, b""); // critical options: none
    put(&mut c, b""); // extensions: none
    put(&mut c, b""); // reserved
    put(&mut c, &ed_blob(&ca.verifying_key().to_bytes()));
    let sig = ca.sign(&c);
    let mut sb = Vec::with_capacity(83);
    put(&mut sb, b"ssh-ed25519");
    put(&mut sb, &sig.to_bytes());
    put(&mut c, &sb);
    c
}

/// What the run writes: two certificate lines, the CA public-key line and its fingerprint.
pub struct TestCode {
    pub week: String,
    pub ten_min: String,
    pub ca_pub: String,
    pub ca_fp: String,
}

/// Fresh randomness for one run (from the operating system in the binary; fixed in tests).
pub struct Fresh {
    pub seed: Zeroizing<[u8; 32]>,
    pub nonces: [[u8; 32]; 2],
    pub code: [u8; 8],
}

pub const WEEK: u64 = 7 * 86_400;
/// What a gate with cards takes; one without them refuses it (`life_too_long`).
pub const YEAR: u64 = 365 * 86_400;
pub const TEN_MIN: u64 = 600;
/// Both start 5 minutes back, for a host clock a little behind.
pub const SKEW: u64 = 300;

/// How long the first certificate lasts, in the words of `--days`.
pub fn life_of(days: &str) -> Option<u64> {
    match days {
        "7" => Some(WEEK),
        "365" => Some(YEAR),
        _ => None,
    }
}

/// Make the CA from the seed, sign both certificates (the first for `life`), drop the CA (it wipes itself) before returning.
pub fn make(
    user: &[u8; 32],
    principal: &str,
    life: u64,
    now: u64,
    fresh: Fresh,
) -> Option<TestCode> {
    if !principal_ok(principal) {
        return None;
    }
    let code: String = fresh.code.iter().map(|b| format!("{b:02x}")).collect();
    let key_id = format!("ez2s-{code}-test");
    let ca = SigningKey::from_bytes(&fresh.seed);
    drop(fresh.seed);
    let line = |blob: &[u8], tag: &str| {
        format!(
            "ssh-ed25519-cert-v01@openssh.com {} ez2-{tag}",
            b64(blob, true)
        )
    };
    let cert = |n: usize, life: u64| {
        let s = Spec {
            nonce: fresh.nonces[n],
            serial: n as u64 + 1,
            key_id: &key_id,
            principal,
            valid_after: now.saturating_sub(SKEW),
            valid_before: now.saturating_add(life),
        };
        user_cert(&ca, user, &s)
    };
    let tag = format!("test-{}d", life / 86_400);
    let week = line(&cert(0, life), &tag);
    let ten_min = line(&cert(1, TEN_MIN), "test-10m");
    let ca_blob = ed_blob(&ca.verifying_key().to_bytes());
    drop(ca);
    Some(TestCode {
        week,
        ten_min,
        ca_pub: format!("ssh-ed25519 {} ez2-test-ca", b64(&ca_blob, true)),
        ca_fp: fingerprint(&ca_blob),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signature, Verifier, VerifyingKey};

    /// A throwaway public key made for this test and what `ssh-keygen -lf` printed for it.
    const PUB: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIPW6J+8Kcb9DzDq2/Eg9cOruVAEpknSGP4ysyp2Fw9q3 t";
    const PUB_FP: &str = "SHA256:sqlUBlszRbNDfRRIBI+AqbmDIau0LLiDAgQqRWVnHYg";
    const NOW: u64 = 1_795_000_000;

    fn fresh() -> Fresh {
        Fresh {
            seed: Zeroizing::new([5u8; 32]),
            nonces: [[1u8; 32], [2u8; 32]],
            code: [0xab, 0xcd, 0, 1, 2, 3, 4, 0xef],
        }
    }

    struct Wire<'a>(&'a [u8]);

    impl<'a> Wire<'a> {
        fn take(&mut self, n: usize) -> &'a [u8] {
            let (h, r) = self.0.split_at(n);
            self.0 = r;
            h
        }
        fn s(&mut self) -> &'a [u8] {
            let n = u32::from_be_bytes(self.take(4).try_into().unwrap()) as usize;
            self.take(n)
        }
        fn u64(&mut self) -> u64 {
            u64::from_be_bytes(self.take(8).try_into().unwrap())
        }
    }

    /// Every field read back from the line; the CA's signature checked over the body.
    fn read_back(line: &str, user: &[u8; 32]) -> (String, String, u64, u64, String) {
        let mut f = line.split(' ');
        assert_eq!(f.next(), Some("ssh-ed25519-cert-v01@openssh.com"));
        let blob = b64_decode(f.next().unwrap()).unwrap();
        let mut w = Wire(&blob);
        assert_eq!(w.s(), b"ssh-ed25519-cert-v01@openssh.com");
        w.s();
        assert_eq!(w.s(), user, "reason: user_key");
        w.u64();
        assert_eq!(w.take(4), 1u32.to_be_bytes(), "reason: user_cert_type");
        let id = String::from_utf8(w.s().to_vec()).unwrap();
        let mut ps = Wire(w.s());
        let p = String::from_utf8(ps.s().to_vec()).unwrap();
        assert!(ps.0.is_empty(), "reason: one_principal");
        let (a, b) = (w.u64(), w.u64());
        assert_eq!(w.s(), b"", "reason: no_critical_options");
        assert_eq!(w.s(), b"", "reason: no_extensions");
        assert_eq!(w.s(), b"", "reason: reserved");
        let ca = w.s().to_vec();
        let body = &blob[..blob.len() - w.0.len()];
        let mut sig = Wire(w.s());
        assert_eq!(sig.s(), b"ssh-ed25519");
        let sig = Signature::from_slice(sig.s()).unwrap();
        let vk = VerifyingKey::from_bytes(ca[19..].try_into().unwrap()).unwrap();
        vk.verify(body, &sig).expect("reason: ca_signature");
        assert!(w.0.is_empty(), "reason: trailing_bytes");
        (id, p, a, b, fingerprint(&ca))
    }

    #[test]
    fn the_test_code_is_two_plain_certificates_from_one_dropped_ca() {
        let user = read_pub(PUB).unwrap();
        let t = make(&user, "ez2:sonar:owner", WEEK, NOW, fresh()).unwrap();
        let (id, p, a, b, ca) = read_back(&t.week, &user);
        assert_eq!(id, "ez2s-abcd0001020304ef-test");
        assert_eq!(p, "ez2:sonar:owner");
        assert_eq!(
            (a, b),
            (NOW - 300, NOW + 7 * 86_400),
            "reason: week_validity"
        );
        assert_eq!(ca, t.ca_fp, "reason: ca_printed_is_the_signer");
        let (id2, _, a2, b2, ca2) = read_back(&t.ten_min, &user);
        assert_eq!(id2, id);
        assert_eq!(
            (a2, b2),
            (NOW - 300, NOW + 600),
            "reason: ten_minute_validity"
        );
        assert_eq!(ca2, ca);
        assert_eq!(
            fingerprint(&b64_decode(t.ca_pub.split(' ').nth(1).unwrap()).unwrap()),
            ca
        );
        assert_eq!(
            fingerprint(&ed_blob(&user)),
            PUB_FP,
            "reason: fingerprint_form"
        );
        assert_ne!(t.week, t.ten_min);
    }

    #[test]
    fn a_year_is_the_longest_and_nothing_between_is_taken() {
        let user = read_pub(PUB).unwrap();
        assert_eq!(life_of("7"), Some(WEEK));
        for bad in ["", "0", "07", "30", "366", "-1"] {
            assert_eq!(life_of(bad), None, "reason: {bad:?}");
        }
        let life = life_of("365").unwrap();
        let t = make(&user, "ez2:sonar:owner", life, NOW, fresh()).unwrap();
        let (_, _, a, b, _) = read_back(&t.week, &user);
        assert_eq!((a, b), (NOW - 300, NOW + 365 * 86_400));
        assert!(t.week.ends_with(" ez2-test-365d"), "{}", t.week);
    }

    #[test]
    fn only_an_ed25519_public_key_line_and_a_known_principal_are_taken() {
        assert!(read_pub(PUB).is_some());
        for bad in [
            "ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABAQ t",
            "-----BEGIN OPENSSH PRIVATE KEY-----",
            "ssh-ed25519-cert-v01@openssh.com AAAA t",
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIPW6J+8Kcb9DzDq2/Eg9cOruVAEpknSGP4ysyp2Fw9 t",
            "ssh-ed25519 AAAAB3NzaC1yc2EAAAAgPW6J+8Kcb9DzDq2/Eg9cOruVAEpknSGP4ysyp2Fw9q3 t",
            "",
        ] {
            assert_eq!(read_pub(bad), None, "reason: {bad}");
        }
        let user = read_pub(PUB).unwrap();
        // same length as an ed25519 key, another type word
        let mut odd = Vec::new();
        put(&mut odd, b"ssh-ed25518");
        put(&mut odd, &user);
        let odd = format!("ssh-ed25519 {} t", b64(&odd, true));
        assert_eq!(read_pub(&odd), None, "reason: other_type_same_length");
        for bad in [
            "ez2:sonar:root",
            "ez2:Sonar:owner",
            "ez2-hop",
            "ez2:sonar:owner,ez2:x:owner",
            "ez2::owner",
            "ez2:sonar:owner:x",
            "root",
        ] {
            assert!(
                make(&user, bad, WEEK, NOW, fresh()).is_none(),
                "reason: {bad}"
            );
        }
        for r in ROLES {
            assert!(principal_ok(&format!("ez2:acmetrade:{r}")));
        }
    }
}
