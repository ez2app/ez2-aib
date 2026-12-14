//! Verify a Windows Hello owner signature over a plan stored by the hosting machine.
//!
//! The transport must authenticate the SSH principal, load the plan under the operation
//! lock and consume it durably before dispatch. This module performs no I/O and grants
//! no command access.

use std::fmt::Write;

use crate::site_operation_people as people;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use p256::ecdsa::{signature::Verifier, Signature, VerifyingKey};
use sha2::{Digest, Sha256};

const PREFIX: &str = "ez2-site-op-v1";
/// The pushes' bytes (PLAN-site-pv19 r26 §1, afb95 Q2): a prefix of their own, never a v1 tail,
/// so a v1 signature never verifies a v2 action nor the other way round. The action's parameters
/// are fixed lines between the target and the plan id.
const PREFIX_V2: &str = "ez2-site-op-v2";
/// The actions on a customer's own access (DESIGN-gate-signed-ops r6 §2): again a prefix
/// of their own. A program that does not know it refuses the plan.
const PREFIX_V3: &str = "ez2-site-op-v3";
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
    /// v2 (IFACE-site-push r0 §2): one plugin or theme folder from a staged package onto a site
    Push {
        code: &'a str,
        /// `plugin` / `theme` (never a must-use plugin, r26 §3)
        kind: &'a str,
        slug: &'a str,
        pkg_sha256: &'a str,
    },
    /// v2: put back what one push changed
    PushUndo {
        code: &'a str,
        push_id: &'a str,
    },
    /// v3: one ssh key onto one site until `until`
    SshKeyAdd {
        of: Access<'a>,
        fingerprint: &'a str,
        until: &'a str,
    },
    /// v3: one ssh key away from every site
    SshKeyRemove {
        of: Access<'a>,
        fingerprint: &'a str,
    },
    /// v3: one login to the site's administration; only the token's hash leaves the page.
    /// `login` is the WordPress user it logs in ([`login_ok`]; SPEC-site-login-card r8, afb95
    /// r4 L2), signed after the hash.
    LoginLink {
        of: Access<'a>,
        token_sha256: &'a str,
        login: &'a str,
    },
    /// v3: a new person let into one site by ssh, with this key until `until`
    SshUserAdd {
        of: Access<'a>,
        who: people::Person<'a>,
        until: &'a str,
    },
    /// v3: a person let in by ssh, the same key until `until`
    SshUserExtend {
        of: Access<'a>,
        who: people::Person<'a>,
        until: &'a str,
    },
    /// v3: a person let in by ssh, out for good
    SshUserStop {
        of: Access<'a>,
        who: people::Person<'a>,
    },
    /// v3: a person let in by ssh, kept out until they are resumed
    SshUserPause {
        of: Access<'a>,
        who: people::Person<'a>,
    },
    /// v3: the same person, no longer paused
    SshUserResume {
        of: Access<'a>,
        who: people::Person<'a>,
    },
    /// v3: the computer that signs answers for these people from now on
    SshUserVouch {
        member: &'a str,
        people: &'a [people::Vouched<'a>],
    },
    /// v3: a computer of the customer, out for good; it is of no site (`-` in the site's place)
    ComputerStop {
        member: &'a str,
        computer: people::Computer<'a>,
        because: people::Because,
    },
}

/// What every v3 action names: the site, its domain (what the person reads) and who signs.
#[derive(Clone, Copy)]
pub struct Access<'a> {
    pub code: &'a str,
    pub member: &'a str,
    pub domain: &'a str,
}

impl Access<'_> {
    fn ok(&self) -> bool {
        code_ok(self.code)
            && aib_cloud::site::valid_code(self.member)
            && aib_cloud::edge::valid_domain(self.domain)
    }

    /// `None` when one of the three is not what it must be.
    pub(crate) fn lines(&self) -> Option<String> {
        self.ok()
            .then(|| format!("member {}\ndomain {}\n", self.member, self.domain))
    }
}

/// `SHA256:` and 43 of unpadded base64, as `ssh-keygen -lf` prints it.
pub fn fingerprint_ok(fp: &str) -> bool {
    fp.strip_prefix("SHA256:").is_some_and(|b| {
        b.len() == 43
            && b.bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/')
    })
}

/// A key's end as it is signed, `YYYY-MM-DDThh:mm:00Z`, in Unix seconds.
pub fn until_secs(until: &str) -> Option<u64> {
    let t = aib_cloud::fresh::created_secs(until)?;
    (t % 60 == 0 && aib_cloud::fresh::utc_stamp(t) == until).then_some(t)
}

/// A WordPress `user_login` as a login card names one (SPEC-site-login-card r8, afb95 r4 L2):
/// 1 to 60 of `A-Z a-z 0-9 _ . @ -`. Nothing else, so it is one word of a plan line and may
/// stand inside a single-quoted PHP string.
pub fn login_ok(login: &str) -> bool {
    (1..=60).contains(&login.len())
        && login
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.@-".contains(&b))
}

/// A site code: 8 of `a-z` / `2-7`.
fn code_ok(code: &str) -> bool {
    code.len() == 8
        && code
            .bytes()
            .all(|b| b.is_ascii_lowercase() || (b'2'..=b'7').contains(&b))
}

/// A plugin's or theme's folder name (r26 §1): `[a-z0-9-]{1,64}`.
pub fn slug_ok(slug: &str) -> bool {
    (1..=64).contains(&slug.len())
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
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
    let mut params = String::new();
    let (prefix, action, target) = match plan.target {
        Target::Push {
            code,
            kind,
            slug,
            pkg_sha256,
        } if code_ok(code)
            && matches!(kind, "plugin" | "theme")
            && slug_ok(slug)
            && lower_hex(pkg_sha256, 64) =>
        {
            params = format!("kind {kind}\nslug {slug}\npkg_sha256 {pkg_sha256}\n");
            (PREFIX_V2, "push", code)
        }
        Target::PushUndo { code, push_id } if code_ok(code) && lower_hex(push_id, 32) => {
            params = format!("push_id {push_id}\n");
            (PREFIX_V2, "push-undo", code)
        }
        Target::SshKeyAdd {
            of,
            fingerprint,
            until,
        } if fingerprint_ok(fingerprint) && until_secs(until).is_some() => {
            let of_lines = of.lines().ok_or(Refusal::InvalidPlan)?;
            params = format!("{of_lines}fingerprint {fingerprint}\nuntil {until}\n");
            (PREFIX_V3, "ssh-key-add", of.code)
        }
        Target::SshKeyRemove { of, fingerprint } if fingerprint_ok(fingerprint) => {
            let of_lines = of.lines().ok_or(Refusal::InvalidPlan)?;
            params = format!("{of_lines}fingerprint {fingerprint}\n");
            (PREFIX_V3, "ssh-key-remove", of.code)
        }
        // the login after the hash (39ac5 12-12): aibd's payload_v3 writes the same lines
        Target::LoginLink {
            of,
            token_sha256,
            login,
        } if lower_hex(token_sha256, 64) && login_ok(login) => {
            let of_lines = of.lines().ok_or(Refusal::InvalidPlan)?;
            params = format!("{of_lines}token_sha256 {token_sha256}\nlogin {login}\n");
            (PREFIX_V3, "login-link", of.code)
        }
        Target::SshUserAdd { of, who, until } => {
            params = people::until(&of, &who, until).ok_or(Refusal::InvalidPlan)?;
            (PREFIX_V3, "ssh-user-add", of.code)
        }
        Target::SshUserExtend { of, who, until } => {
            params = people::until(&of, &who, until).ok_or(Refusal::InvalidPlan)?;
            (PREFIX_V3, "ssh-user-extend", of.code)
        }
        Target::SshUserStop { of, who } => {
            params = people::stop(&of, &who).ok_or(Refusal::InvalidPlan)?;
            (PREFIX_V3, "ssh-user-stop", of.code)
        }
        Target::SshUserPause { of, who } => {
            params = people::whom(&of, &who).ok_or(Refusal::InvalidPlan)?;
            (PREFIX_V3, "ssh-user-pause", of.code)
        }
        Target::SshUserResume { of, who } => {
            params = people::whom(&of, &who).ok_or(Refusal::InvalidPlan)?;
            (PREFIX_V3, "ssh-user-resume", of.code)
        }
        Target::SshUserVouch {
            member,
            people: list,
        } => {
            params = people::vouch(member, list).ok_or(Refusal::InvalidPlan)?;
            let first = list.first().ok_or(Refusal::InvalidPlan)?;
            (PREFIX_V3, "ssh-user-vouch", first.site)
        }
        Target::ComputerStop {
            member,
            computer,
            because,
        } => {
            params =
                people::computer_stop(member, &computer, because).ok_or(Refusal::InvalidPlan)?;
            (PREFIX_V3, "computer-stop", "-")
        }
        Target::Create { domain } | Target::CreateOwn { domain }
            if aib_cloud::edge::valid_domain(domain) =>
        {
            (PREFIX, "create", domain)
        }
        Target::Archive { code }
            if code.len() == 8
                && code
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || (b'2'..=b'7').contains(&b)) =>
        {
            (PREFIX, "archive", code)
        }
        Target::Golive { code }
            if code.len() == 8
                && code
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || (b'2'..=b'7').contains(&b)) =>
        {
            (PREFIX, "golive", code)
        }
        Target::Remove { code }
            if code.len() == 8
                && code
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || (b'2'..=b'7').contains(&b)) =>
        {
            (PREFIX, "remove", code)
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
        "{prefix}\n{}\n{}\n{action}\n{target}\n{params}{}\n{}\n{}\n",
        plan.tenant,
        plan.serial_code,
        hex(&plan.plan_sha256),
        hex(&plan.nonce),
        plan.expires_at
    ))
}

/// The longest owner file anybody reads: the gate, the worker, root's look at a card, and
/// registering, which adds no row past it (one too many would stop the customer's every signature).
pub const OWNER_FILE_MAX: usize = 8192;

/// A serial's row for the owner file out of the key's uncompressed point in base64, as
/// [`owner_hash`] and the signature check read it; `None` when it is not such a key.
pub fn owner_row(serial: &str, point: &str) -> Option<String> {
    let bytes = STANDARD.decode(point).ok()?;
    let row = format!(
        "{serial} p256 {point} sha256:{}\n",
        hex(&Sha256::digest(&bytes))
    );
    owner_key(&row, serial).is_ok().then_some(row)
}

/// `sha256:<64 hex>` of the owner key a serial signs with, out of a whole and valid owner file.
pub fn owner_hash(owner_file: &str, serial: &str) -> Option<String> {
    owner_key(owner_file, serial).ok().map(|k| {
        let point = k.to_encoded_point(false);
        format!("sha256:{}", hex(&Sha256::digest(point.as_bytes())))
    })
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
            tenant: "acmetrade",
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

    /// A person let in by ssh: the bytes aibd signs are these files.
    #[test]
    fn ssh_user_payloads_are_the_shared_fixtures() {
        let of = Access {
            code: "abcd2345",
            member: "m-01",
            domain: "shop.example.com",
        };
        let who = people::Person {
            user: "u-00000000000000aa",
            name: "546L5bCP576O",
            fingerprint: "SHA256:98A4H59s1QVGhU0lnG8FVnTT/b9NllrOYpX4ba0Ku2U",
        };
        let until = "2027-03-01T00:00:00Z";
        for (target, want) in [
            (
                Target::SshUserAdd { of, who, until },
                include_str!("../fixtures/site-ops/payload-ssh-user-add.txt"),
            ),
            (
                Target::SshUserExtend { of, who, until },
                include_str!("../fixtures/site-ops/payload-ssh-user-extend.txt"),
            ),
            (
                Target::SshUserStop { of, who },
                include_str!("../fixtures/site-ops/payload-ssh-user-stop.txt"),
            ),
        ] {
            assert_eq!(signing_payload(&push_plan(target)).unwrap(), want);
        }
    }

    /// The login card's v3 bytes (SPEC-site-login-card r8 §二.2, 39ac5 12-12): the login line
    /// comes after `token_sha256`. aibd's `site_op_sign` payload_v3 pins this same vector, here
    /// written out in full and also kept as `fixtures/site-ops/payload-login-link.txt`:
    ///
    /// ```text
    /// ez2-site-op-v3
    /// acmetrade
    /// 0123456789abcdef
    /// login-link
    /// abcd2345
    /// member m-01
    /// domain shop.example.com
    /// token_sha256 abab…ab (64)
    /// login Ops.Admin@shop-1
    /// 1111…11 (64, the plan id)
    /// 2222…22 (64, the nonce)
    /// 1796130605
    /// ```
    #[test]
    fn login_link_payload_is_the_pinned_vector() {
        let of = Access {
            code: "abcd2345",
            member: "m-01",
            domain: "shop.example.com",
        };
        let hash = "ab".repeat(32);
        let plan = push_plan(Target::LoginLink {
            of,
            token_sha256: &hash,
            login: "Ops.Admin@shop-1",
        });
        let want = format!(
            "ez2-site-op-v3\nacmetrade\n0123456789abcdef\nlogin-link\nabcd2345\nmember m-01\ndomain shop.example.com\ntoken_sha256 {hash}\nlogin Ops.Admin@shop-1\n{}\n{}\n1796130605\n",
            "11".repeat(32),
            "22".repeat(32)
        );
        let got = signing_payload(&plan).unwrap();
        assert_eq!(got, want, "reason: login_payload_v3");
        assert_eq!(
            got,
            include_str!("../fixtures/site-ops/payload-login-link.txt"),
            "reason: fixture_payload_login_link"
        );
    }

    /// Only a WordPress login's shape is signed, and a signature names one login: the same plan
    /// for another login does not verify.
    #[test]
    fn login_link_fields_outside_their_shapes_are_refused() {
        let of = Access {
            code: "abcd2345",
            member: "m-01",
            domain: "shop.example.com",
        };
        let hash = "ab".repeat(32);
        let at = |token_sha256: &str, login: &str| {
            signing_payload(&push_plan(Target::LoginLink {
                of,
                token_sha256,
                login,
            }))
        };
        let sixty = "a".repeat(60);
        let sixty_one = "a".repeat(61);
        for good in [
            "a",
            "ops",
            "Ops.Admin@shop-1",
            "x_y-z.w@v",
            "0",
            sixty.as_str(),
        ] {
            assert!(login_ok(good), "reason: login_ok {good}");
            assert!(at(&hash, good).is_ok(), "reason: signed {good}");
        }
        for bad in [
            "",
            sixty_one.as_str(),
            "a b",
            "a'b",
            "a\\b",
            "a\nb",
            "a/b",
            "a+b",
            "\u{e9}t\u{e9}",
            "a\tb",
        ] {
            assert!(!login_ok(bad), "reason: login_ok {bad:?}");
            assert_eq!(
                at(&hash, bad),
                Err(Refusal::InvalidPlan),
                "reason: login_refused {bad:?}"
            );
        }
        for bad in [
            "AB".repeat(32),
            "ab".repeat(31),
            format!("{}a", "ab".repeat(32)),
            format!("{}g", "a".repeat(63)),
        ] {
            assert_eq!(
                at(&bad, "ops"),
                Err(Refusal::InvalidPlan),
                "reason: hash_refused {bad}"
            );
        }
        // one login's signature is not another's
        let key = SigningKey::from_slice(&[9; 32]).unwrap();
        let point = STANDARD.encode(key.verifying_key().to_encoded_point(false).as_bytes());
        let serial = fixture().serial_code;
        let owner = owner_row(serial, &point).unwrap();
        let signed = at(&hash, "ops").unwrap();
        let der: Signature = key.sign(signed.as_bytes());
        let der = der.to_der();
        for (login, ok) in [("ops", true), ("ops2", false), ("Ops", false)] {
            let plan = push_plan(Target::LoginLink {
                of,
                token_sha256: &hash,
                login,
            });
            let r = verify(
                &plan,
                "acmetrade",
                serial,
                1_796_130_601,
                &owner,
                None,
                der.as_bytes(),
            );
            assert_eq!(r.is_ok(), ok, "reason: signed_for {login}");
        }
    }

    /// A signature for one of them is for that one alone: another reason, another end, another
    /// action over the same values are other bytes.
    #[test]
    fn people_and_computers_are_signed_each_as_itself() {
        let of = Access {
            code: "abcd2345",
            member: "m-01",
            domain: "shop.example.com",
        };
        let who = people::Person {
            user: "u-00000000000000aa",
            name: "S29iYXlhc2hp",
            fingerprint: "SHA256:98A4H59s1QVGhU0lnG8FVnTT/b9NllrOYpX4ba0Ku2U",
        };
        let list = [people::Vouched {
            site: of.code,
            domain: of.domain,
            person: who,
        }];
        let computer = people::Computer {
            id: "c-00000000000000bb",
            member: "m-02",
            end: "2027-02-08T09:10:11Z",
        };
        let stop = |because| Target::ComputerStop {
            member: "m-01",
            computer,
            because,
        };
        let extend = |until| Target::SshUserExtend { of, who, until };
        let key = SigningKey::from_slice(&[9; 32]).unwrap();
        let point = STANDARD.encode(key.verifying_key().to_encoded_point(false).as_bytes());
        let serial = fixture().serial_code;
        let owner = owner_row(serial, &point).unwrap();
        let all = [
            (stop(people::Because::Replaced), "computer-stop\n-"),
            (stop(people::Because::Lost), "computer-stop\n-"),
            (
                Target::SshUserAdd {
                    of,
                    who,
                    until: "2027-03-01T00:00:00Z",
                },
                "ssh-user-add\nabcd2345",
            ),
            (extend("2027-03-01T00:00:00Z"), "ssh-user-extend\nabcd2345"),
            (extend("2027-03-02T00:00:00Z"), "ssh-user-extend\nabcd2345"),
            (Target::SshUserStop { of, who }, "ssh-user-stop\nabcd2345"),
            (Target::SshUserPause { of, who }, "ssh-user-pause\nabcd2345"),
            (
                Target::SshUserResume { of, who },
                "ssh-user-resume\nabcd2345",
            ),
            (
                Target::SshUserVouch {
                    member: "m-01",
                    people: &list,
                },
                "ssh-user-vouch\nabcd2345",
            ),
        ];
        for (i, (signed, head)) in all.iter().enumerate() {
            let payload = signing_payload(&push_plan(*signed)).unwrap();
            let start = format!("ez2-site-op-v3\nacmetrade\n{serial}\n{head}\nmember m-01\n");
            assert!(payload.starts_with(&start), "reason: head_{i} {payload}");
            let der: Signature = key.sign(payload.as_bytes());
            for (j, (shown, _)) in all.iter().enumerate() {
                let plan = push_plan(*shown);
                let der = der.to_der();
                let r = verify(
                    &plan,
                    "acmetrade",
                    serial,
                    1_796_130_601,
                    &owner,
                    None,
                    der.as_bytes(),
                );
                assert_eq!(r.is_ok(), i == j, "reason: signed_{i}_shown_{j}");
            }
        }
    }

    fn push_plan(target: Target<'_>) -> Plan<'_> {
        Plan {
            tenant: "acmetrade",
            serial_code: "0123456789abcdef",
            target,
            plan_sha256: [0x11; 32],
            nonce: [0x22; 32],
            issued_at: 1_796_130_600,
            expires_at: 1_796_130_605,
        }
    }

    const PKG: &str = "3333333333333333333333333333333333333333333333333333333333333333";

    /// IFACE-site-push r0 §2: the push plans sign these bytes; aibd's site_op_sign signs the same
    /// files (the gate moves first, aibd follows the fixtures).
    #[test]
    fn push_payloads_are_the_shared_fixtures() {
        let push = push_plan(Target::Push {
            code: "cdefghij",
            kind: "plugin",
            slug: "my-shop-tools",
            pkg_sha256: PKG,
        });
        assert_eq!(
            signing_payload(&push).unwrap(),
            include_str!("../fixtures/site-ops/payload-push.txt"),
            "reason: fixture_payload_push"
        );
        let undo = push_plan(Target::PushUndo {
            code: "cdefghij",
            push_id: "44444444444444444444444444444444",
        });
        assert_eq!(
            signing_payload(&undo).unwrap(),
            include_str!("../fixtures/site-ops/payload-push-undo.txt"),
            "reason: fixture_payload_push_undo"
        );
    }

    /// r26 §1 / §3: only `plugin` / `theme`, a `[a-z0-9-]{1,64}` slug, a 64-hex package hash and
    /// a 32-hex push id are signable; each with its good neighbour so the rule, not any change, is
    /// what refuses.
    #[test]
    fn push_fields_outside_their_shapes_are_refused() {
        let p = |kind: &str, slug: &str, sha: &str| {
            signing_payload(&push_plan(Target::Push {
                code: "cdefghij",
                kind,
                slug,
                pkg_sha256: sha,
            }))
        };
        assert!(p("plugin", "a", PKG).is_ok());
        assert!(p("theme", &"a".repeat(64), PKG).is_ok());
        assert_eq!(
            p("mu-plugin", "a", PKG),
            Err(Refusal::InvalidPlan),
            "reason: push_kind_mu"
        );
        assert_eq!(
            p("plugin", &"a".repeat(65), PKG),
            Err(Refusal::InvalidPlan),
            "reason: push_slug_long"
        );
        for bad in ["", "A", "a_b", "a/b", "a b", "..", "a.b"] {
            assert_eq!(
                p("plugin", bad, PKG),
                Err(Refusal::InvalidPlan),
                "reason: push_slug_shape {bad:?}"
            );
        }
        assert_eq!(
            p("plugin", "a", &PKG[..63]),
            Err(Refusal::InvalidPlan),
            "reason: push_pkg_short"
        );
        assert_eq!(
            p("plugin", "a", &PKG.to_uppercase().replace('3', "A")),
            Err(Refusal::InvalidPlan),
            "reason: push_pkg_upper"
        );
        let u = |id: &str| {
            signing_payload(&push_plan(Target::PushUndo {
                code: "cdefghij",
                push_id: id,
            }))
        };
        assert!(u("0123456789abcdef0123456789abcdef").is_ok());
        assert_eq!(
            u("0123456789abcdef0123456789abcde"),
            Err(Refusal::InvalidPlan),
            "reason: push_id_short"
        );
        assert_eq!(
            u("0123456789abcdef0123456789abcdeG"),
            Err(Refusal::InvalidPlan),
            "reason: push_id_shape"
        );
        assert_eq!(
            signing_payload(&push_plan(Target::Push {
                code: "cdefghi1",
                kind: "plugin",
                slug: "a",
                pkg_sha256: PKG,
            })),
            Err(Refusal::InvalidPlan),
            "reason: push_code_shape"
        );
    }

    /// afb95 Q2: v1 and v2 refuse each other. A signature over the push's lines under the v1
    /// prefix does not verify the push; a signature over the v2 bytes does.
    #[test]
    fn v1_and_v2_signatures_refuse_each_other() {
        let key = SigningKey::from_slice(&[9; 32]).unwrap();
        let plan = push_plan(Target::Push {
            code: "cdefghij",
            kind: "plugin",
            slug: "my-shop-tools",
            pkg_sha256: PKG,
        });
        let v2 = signing_payload(&plan).unwrap();
        let now = 1_796_130_601;
        let good: Signature = key.sign(v2.as_bytes());
        assert_eq!(
            verify(
                &plan,
                "acmetrade",
                "0123456789abcdef",
                now,
                &owner(&key),
                None,
                good.to_der().as_bytes()
            ),
            Ok(())
        );
        let v1_bytes = v2.replacen(PREFIX_V2, PREFIX, 1);
        let as_v1: Signature = key.sign(v1_bytes.as_bytes());
        assert_eq!(
            verify(
                &plan,
                "acmetrade",
                "0123456789abcdef",
                now,
                &owner(&key),
                None,
                as_v1.to_der().as_bytes()
            ),
            Err(Refusal::InvalidSignature),
            "reason: v1_signs_v2"
        );
        // a v1 create signed under the v2 prefix does not verify the create
        let create = fixture();
        let v1 = signing_payload(&create).unwrap();
        let as_v2: Signature = key.sign(v1.replacen(PREFIX, PREFIX_V2, 1).as_bytes());
        let ok_v1: Signature = key.sign(v1.as_bytes());
        let zone = Some("example.com");
        assert_eq!(
            verify(
                &create,
                "tenant-one",
                "0123456789abcdef",
                1001,
                &owner(&key),
                zone,
                ok_v1.to_der().as_bytes()
            ),
            Ok(())
        );
        assert_eq!(
            verify(
                &create,
                "tenant-one",
                "0123456789abcdef",
                1001,
                &owner(&key),
                zone,
                as_v2.to_der().as_bytes()
            ),
            Err(Refusal::InvalidSignature),
            "reason: v2_signs_v1"
        );
        // a push signed over another package does not verify this one
        let other_pkg = "34".repeat(32);
        let other = push_plan(Target::Push {
            code: "cdefghij",
            kind: "plugin",
            slug: "my-shop-tools",
            pkg_sha256: &other_pkg,
        });
        let theirs: Signature = key.sign(signing_payload(&other).unwrap().as_bytes());
        assert_eq!(
            verify(
                &plan,
                "acmetrade",
                "0123456789abcdef",
                now,
                &owner(&key),
                None,
                theirs.to_der().as_bytes()
            ),
            Err(Refusal::InvalidSignature),
            "reason: push_pkg_not_signed"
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
