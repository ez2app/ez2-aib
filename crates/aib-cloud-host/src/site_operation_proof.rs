//! Verify a Windows Hello owner signature over a plan stored by the hosting machine.
//!
//! The transport must authenticate the SSH principal, load the plan under the operation
//! lock and consume it durably before dispatch. This module performs no I/O and grants
//! no command access.

use std::fmt::Write;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use p256::ecdsa::{signature::Verifier, Signature, VerifyingKey};
use sha2::{Digest, Sha256};

const PREFIX: &str = "ez2-site-op-v1";
const MAX_VALIDITY: u64 = 600;

#[derive(Clone, Copy)]
pub enum Target<'a> {
    Create {
        domain: &'a str,
    },
    /// An owner's own domain (SPEC-custom-domain-fields-6770f-1202): signed as `create` like
    /// any other; outside every platform zone, so the zone check is the caller's own-domain
    /// policy check instead (gate, dispatch and worker each run it before this)
    CreateOwn {
        domain: &'a str,
    },
    Archive {
        code: &'a str,
    },
    /// Remove an archived site for good (Andy 12-02 02:09 / 04:37): the same code shape
    Remove {
        code: &'a str,
    },
    /// Put an own domain's site waiting for DNS on the entry (SPEC-custom-domain-fields §4)
    Golive {
        code: &'a str,
    },
}

/// Loaded from host-controlled plan storage. Times are Unix seconds.
#[derive(Clone, Copy)]
pub struct Plan<'a> {
    pub tenant: &'a str,
    pub serial_code: &'a str,
    pub target: Target<'a>,
    pub plan_sha256: [u8; 32],
    pub nonce: [u8; 32],
    pub issued_at: u64,
    pub expires_at: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    InvalidPlan,
    WrongOwner,
    DomainOutsideZone,
    Expired,
    InvalidOwnerFile,
    InvalidSignature,
}

/// Only values needed to retrieve and verify the host's own plan are accepted.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ApplyWire {
    plan_id: String,
    signature: String,
}

pub struct ApplyProof {
    pub plan_id: String,
    pub signature: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct InvalidApplyProof;

/// Bound the input before parsing. Serde rejects repeated and unknown fields.
pub fn parse_apply_proof(json: &[u8]) -> Result<ApplyProof, InvalidApplyProof> {
    if json.len() > 512 || json.iter().copied().find(|b| !b.is_ascii_whitespace()) != Some(b'{') {
        return Err(InvalidApplyProof);
    }
    let wire: ApplyWire = serde_json::from_slice(json).map_err(|_| InvalidApplyProof)?;
    if !lower_hex(&wire.plan_id, 64) {
        return Err(InvalidApplyProof);
    }
    let signature = STANDARD
        .decode(&wire.signature)
        .map_err(|_| InvalidApplyProof)?;
    Signature::from_der(&signature).map_err(|_| InvalidApplyProof)?;
    Ok(ApplyProof {
        plan_id: wire.plan_id,
        signature,
    })
}

fn lower_hex(s: &str, len: usize) -> bool {
    s.len() == len
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(text, "{byte:02x}").expect("writing hexadecimal to String cannot fail");
    }
    text
}

/// Fixed UTF-8 fields, each ending with LF, including the last one.
pub fn signing_payload(plan: &Plan<'_>) -> Result<String, Refusal> {
    let (action, target) = match plan.target {
        Target::Create { domain } | Target::CreateOwn { domain }
            if aib_cloud::edge::valid_domain(domain) =>
        {
            ("create", domain)
        }
        Target::Archive { code }
            if code.len() == 8
                && code
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || (b'2'..=b'7').contains(&b)) =>
        {
            ("archive", code)
        }
        Target::Golive { code }
            if code.len() == 8
                && code
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || (b'2'..=b'7').contains(&b)) =>
        {
            ("golive", code)
        }
        Target::Remove { code }
            if code.len() == 8
                && code
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || (b'2'..=b'7').contains(&b)) =>
        {
            ("remove", code)
        }
        _ => return Err(Refusal::InvalidPlan),
    };
    if plan.tenant.is_empty()
        || plan.tenant.len() > 32
        || !plan
            .tenant
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        || !lower_hex(plan.serial_code, 16)
        || !(1..=MAX_VALIDITY).contains(&plan.expires_at.saturating_sub(plan.issued_at))
    {
        return Err(Refusal::InvalidPlan);
    }
    Ok(format!(
        "{PREFIX}\n{}\n{}\n{action}\n{target}\n{}\n{}\n{}\n",
        plan.tenant,
        plan.serial_code,
        hex(&plan.plan_sha256),
        hex(&plan.nonce),
        plan.expires_at
    ))
}

/// Parse the owner file read from the authenticated tenant's root-owned directory.
/// Reject an invalid record anywhere in it and duplicate serial codes.
fn owner_key(owner_file: &str, serial: &str) -> Result<VerifyingKey, Refusal> {
    let mut serials = std::collections::BTreeSet::new();
    let mut found = None;
    for line in owner_file.lines() {
        let fields: Vec<_> = line.split_ascii_whitespace().collect();
        let [code, "p256", public, fingerprint] = fields.as_slice() else {
            return Err(Refusal::InvalidOwnerFile);
        };
        if !lower_hex(code, 16) || !serials.insert(*code) {
            return Err(Refusal::InvalidOwnerFile);
        }
        let bytes = STANDARD
            .decode(public)
            .map_err(|_| Refusal::InvalidOwnerFile)?;
        let fingerprint = fingerprint
            .strip_prefix("sha256:")
            .ok_or(Refusal::InvalidOwnerFile)?;
        if bytes.len() != 65
            || bytes[0] != 4
            || !lower_hex(fingerprint, 64)
            || hex(&Sha256::digest(&bytes)) != fingerprint
        {
            return Err(Refusal::InvalidOwnerFile);
        }
        let key = VerifyingKey::from_sec1_bytes(&bytes).map_err(|_| Refusal::InvalidOwnerFile)?;
        if *code == serial {
            found = Some(key);
        }
    }
    found.ok_or(Refusal::WrongOwner)
}

/// Go-live is open on this host (ebab8 12:18 one): not until a live own site becomes a full
/// record and goes into the export list. Until then the worker refuses `golive_not_ready`
/// before it looks at anything and the gate's owner `sites` says `golive <domain> <code> no`
/// for every site (the page's button reads that, fc7f9 12:20). The commit that does those two
/// things is the one that turns this on.
pub const GOLIVE_OPEN: bool = false;

/// Read a short policy file held by the hosting machine. Every directory in
/// its path must be owned by the trusted user and protected against writes.
#[cfg(unix)]
pub fn read_host_policy(
    path: &std::path::Path,
    owner_uid: u32,
    max_bytes: usize,
) -> Option<String> {
    use std::io::Read;
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    use std::path::Component;

    if !path.is_absolute()
        || path
            .components()
            .any(|part| matches!(part, Component::ParentDir))
    {
        return None;
    }
    let trusted = |m: &std::fs::Metadata| m.uid() == owner_uid && m.mode() & 0o022 == 0;
    for dir in path.ancestors().skip(1) {
        let meta = std::fs::symlink_metadata(dir).ok()?;
        if !meta.is_dir() || !trusted(&meta) {
            return None;
        }
    }
    let before = std::fs::symlink_metadata(path).ok()?;
    if !before.is_file() || !trusted(&before) {
        return None;
    }
    let opened = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    let meta = opened.metadata().ok()?;
    if !meta.is_file()
        || !trusted(&meta)
        || meta.dev() != before.dev()
        || meta.ino() != before.ino()
    {
        return None;
    }
    let mut out = String::new();
    opened
        .take(u64::try_from(max_bytes).ok()?.checked_add(1)?)
        .read_to_string(&mut out)
        .ok()?;
    (out.len() <= max_bytes).then_some(out)
}

/// The provisioned format is one canonical lowercase DNS zone ending in LF.
pub fn parse_create_zone(policy: &str) -> Option<&str> {
    let zone = policy.strip_suffix('\n')?;
    aib_cloud::edge::valid_domain(zone).then_some(zone)
}

/// Allow the exact zone and one direct child from the hosting machine policy.
pub fn create_domain_allowed(domain: &str, zone: &str) -> bool {
    aib_cloud::edge::valid_domain(domain)
        && aib_cloud::edge::valid_domain(zone)
        && (domain == zone
            || domain
                .split_once('.')
                .is_some_and(|(_, parent)| parent == zone))
}

/// Verify DER ECDSA/SHA-256 in the Hello format. The principal values must come
/// from the gate's authenticated owner identity, never from the request payload.
pub fn verify(
    plan: &Plan<'_>,
    authenticated_tenant: &str,
    authenticated_serial: &str,
    now: u64,
    owner_file: &str,
    create_zone: Option<&str>,
    der: &[u8],
) -> Result<(), Refusal> {
    if plan.tenant != authenticated_tenant || plan.serial_code != authenticated_serial {
        return Err(Refusal::WrongOwner);
    }
    let payload = signing_payload(plan)?;
    if matches!(
        plan.target,
        Target::Create { domain } if !create_zone.is_some_and(|zone| create_domain_allowed(domain, zone))
    ) {
        return Err(Refusal::DomainOutsideZone);
    }
    if now < plan.issued_at || now >= plan.expires_at {
        return Err(Refusal::Expired);
    }
    let key = owner_key(owner_file, authenticated_serial)?;
    let signature = Signature::from_der(der).map_err(|_| Refusal::InvalidSignature)?;
    key.verify(payload.as_bytes(), &signature)
        .map_err(|_| Refusal::InvalidSignature)
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::{signature::Signer, SigningKey};

    fn fixture() -> Plan<'static> {
        Plan {
            tenant: "tenant-one",
            serial_code: "0123456789abcdef",
            target: Target::Create {
                domain: "shop.example.com",
            },
            plan_sha256: [3; 32],
            nonce: [7; 32],
            issued_at: 1000,
            expires_at: 1600,
        }
    }

    /// The same bytes aibd signs (crates/aibd/src/site_op_sign.rs
    /// payload_is_the_gate_s_test_vector): the two ends pin one vector (CONTRACT line 20).
    #[test]
    fn payload_is_aibd_s_test_vector() {
        let id = "03".repeat(32);
        let nonce = "07".repeat(32);
        assert_eq!(
            signing_payload(&fixture()).unwrap(),
            format!("ez2-site-op-v1\ntenant-one\n0123456789abcdef\ncreate\nshop.example.com\n{id}\n{nonce}\n1600\n")
        );
    }

    /// 08de5 r2: the go-live plan in fixtures/site-ops/plan-golive.txt signs these bytes;
    /// aibd's site_op_sign test signs the same file from that plan.
    #[test]
    fn golive_payload_is_the_shared_fixture() {
        let plan = Plan {
            tenant: "jiangneng",
            serial_code: "0123456789abcdef",
            target: Target::Golive { code: "cdefghij" },
            plan_sha256: [0x11; 32],
            nonce: [0x22; 32],
            issued_at: 1_796_130_600,
            expires_at: 1_796_130_605,
        };
        assert_eq!(
            signing_payload(&plan).unwrap(),
            include_str!("../fixtures/site-ops/payload-golive.txt"),
            "reason: fixture_payload_golive"
        );
    }

    fn owner(key: &SigningKey) -> String {
        let point = key.verifying_key().to_encoded_point(false);
        let bytes = point.as_bytes();
        format!(
            "0123456789abcdef p256 {} sha256:{}\n",
            STANDARD.encode(bytes),
            hex(&Sha256::digest(bytes))
        )
    }

    #[test]
    fn apply_proof_refuses_unknown_and_duplicate_fields() {
        let key = SigningKey::from_bytes((&[1; 32]).into()).unwrap();
        let signature: Signature = key.sign(b"example");
        let signature = STANDARD.encode(signature.to_der().as_bytes());
        let id = "12".repeat(32);
        let valid = format!(r#"{{"plan_id":"{id}","signature":"{signature}"}}"#);
        assert_eq!(parse_apply_proof(valid.as_bytes()).unwrap().plan_id, id);
        for wrong in [
            format!(r#"{{"plan_id":"{id}","signature":"{signature}","tenant":"other"}}"#),
            format!(r#"{{"plan_id":"{id}","plan_id":"{id}","signature":"{signature}"}}"#),
            format!(r#"{{"plan_id":"{id}"}}"#),
            format!(r#"["{id}","{signature}"]"#),
        ] {
            assert!(matches!(
                parse_apply_proof(wrong.as_bytes()),
                Err(InvalidApplyProof)
            ));
        }
    }

    #[test]
    fn create_zone_policy_requires_one_canonical_line() {
        assert_eq!(parse_create_zone("example.com\n"), Some("example.com"));
        for bad in [
            "",
            "example.com",
            "example.com\nother.net\n",
            "example.com\n\n",
            "Example.com\n",
        ] {
            assert_eq!(parse_create_zone(bad), None);
        }
    }

    #[test]
    fn create_allows_the_apex_and_one_label_inside_the_host_zone() {
        let zone = "example.com";
        assert!(create_domain_allowed("shop.example.com", zone));
        assert!(create_domain_allowed("example.com", zone));
        for domain in [
            "shop.eu.example.com",
            "shop.other.com",
            "shop.example.com.other.com",
            "example.com.evil.com",
            "shop.example.com.",
            "-shop.example.com",
            "SHOP.example.com",
        ] {
            assert!(!create_domain_allowed(domain, zone), "{domain}");
        }
        let plan = fixture();
        let key = SigningKey::from_bytes((&[1; 32]).into()).unwrap();
        let payload = signing_payload(&plan).unwrap();
        let signature: Signature = key.sign(payload.as_bytes());
        assert_eq!(
            verify(
                &plan,
                plan.tenant,
                plan.serial_code,
                1001,
                &owner(&key),
                None,
                signature.to_der().as_bytes()
            ),
            Err(Refusal::DomainOutsideZone)
        );
    }

    #[test]
    fn payload_wire_format_and_refusals() {
        let plan = fixture();
        let key = SigningKey::from_bytes((&[1; 32]).into()).unwrap();
        let other = SigningKey::from_bytes((&[2; 32]).into()).unwrap();
        let owners = owner(&key);
        let payload = signing_payload(&plan).unwrap();
        assert_eq!(
            payload,
            format!("ez2-site-op-v1\ntenant-one\n0123456789abcdef\ncreate\nshop.example.com\n{}\n{}\n1600\n", "03".repeat(32), "07".repeat(32))
        );
        let sign = |message: &str| -> Signature { key.sign(message.as_bytes()) };
        let signature = sign(&payload).to_der();
        let verify_plan = |p: &Plan<'_>, now, file: &str, der: &[u8]| {
            verify(
                p,
                plan.tenant,
                plan.serial_code,
                now,
                file,
                Some("example.com"),
                der,
            )
        };
        assert_eq!(
            verify_plan(&plan, 1001, &owners, signature.as_bytes()),
            Ok(())
        );
        assert_eq!(
            verify_plan(&plan, 1001, &owners, &[]),
            Err(Refusal::InvalidSignature)
        );
        assert_eq!(
            verify_plan(&plan, 1600, &owners, signature.as_bytes()),
            Err(Refusal::Expired)
        );
        assert_eq!(
            verify(
                &plan,
                "tenant-two",
                plan.serial_code,
                1001,
                &owners,
                Some("example.com"),
                signature.as_bytes()
            ),
            Err(Refusal::WrongOwner)
        );
        assert_eq!(
            verify_plan(&plan, 1001, &owner(&other), signature.as_bytes()),
            Err(Refusal::InvalidSignature)
        );
        for changed in [
            Plan {
                nonce: [6; 32],
                ..plan
            },
            Plan {
                plan_sha256: [4; 32],
                ..plan
            },
            Plan {
                target: Target::Create {
                    domain: "other.example.com",
                },
                ..plan
            },
            Plan {
                target: Target::Archive { code: "abcd2345" },
                ..plan
            },
            Plan {
                target: Target::Remove { code: "abcd2345" },
                ..plan
            },
        ] {
            assert_eq!(
                verify_plan(&changed, 1001, &owners, signature.as_bytes()),
                Err(Refusal::InvalidSignature)
            );
        }
        assert_eq!(
            verify(
                &plan,
                plan.tenant,
                "fedcba9876543210",
                1001,
                &owners,
                Some("example.com"),
                signature.as_bytes()
            ),
            Err(Refusal::WrongOwner)
        );
        assert_eq!(
            verify_plan(&plan, 999, &owners, signature.as_bytes()),
            Err(Refusal::Expired)
        );
        assert!(matches!(
            signing_payload(&Plan {
                expires_at: 1601,
                ..plan
            }),
            Err(Refusal::InvalidPlan)
        ));
        let wrong_protocol = sign(&payload.replacen(PREFIX, "ez2-site-op-v2", 1)).to_der();
        assert_eq!(
            verify_plan(&plan, 1001, &owners, wrong_protocol.as_bytes()),
            Err(Refusal::InvalidSignature)
        );
        assert_eq!(
            verify_plan(&plan, 1001, &owners.repeat(2), signature.as_bytes()),
            Err(Refusal::InvalidOwnerFile)
        );
    }
}
