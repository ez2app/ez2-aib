//! Customer site operations through the gate (CONTRACT-acmetrade-site-ops-216d5-1201; DISPATCH-
//! acmetrade-subsites-parallel-216d5-1201 c2f0b part): `site-plan`, `site-apply`, `site-op-status`.
//!
//! - Only the owner role, only after the gate accepted the certificate and the serial binding; the
//!   tenant is the gate's `--customer` (host file), the serial code is the certificate key id's.
//! - Writing is closed unless the root-owned switch [`ENABLED_FILE`] exists (a signed sheet puts it
//!   there after the refusal knives pass); closed ⇒ every write action is the gate's one refusal.
//! - `site-plan create <domain>` / `site-plan archive <code>`: the gate writes the plan in its own
//!   store (gate account 0700) and answers its fields; `plan_id` = sha256 of the stored plan text.
//! - `site-apply <json>` (`{"plan_id","signature"}` only): under the store lock: the plan is read
//!   back from the store (never from the request), its hash checked, the Hello signature verified
//!   against the root-owned owner file, the target checked again against the tenant table, then the
//!   plan is consumed durably (fsync) and the operation record written before the root worker is
//!   started. The same plan again ⇒ the same operation id.
//! - `site-op-status <operation_id>`: this tenant's and this serial's operations only.

use std::io::Write;
use std::path::Path;

use aib_cloud_host::site_operation_proof as proof;
use aib_cloud_host::site_operation_replay as replay;

/// Root-owned, 0644 / 0755 path: its existence opens writing (contents ignored; at most 64 bytes).
pub const ENABLED_FILE: &str = "/etc/ez2/site-ops-enabled";
/// The gate account's store (0700): `plans/`, `consumed/`, `ops/`, `lock`.
pub const STORE: &str = "/var/lib/ez2-host-gate/site-ops";
/// Where the root worker writes what it did (root 0755 folder, 0644 files).
pub const RESULTS: &str = "/var/lib/ez2-host-state/site-ops";
/// The root worker: the only command the gate account may start with sudo for writing.
pub const WORKER: &str = "/usr/local/sbin/aib-cloud-host";
/// A plan is good for this long (contract: at most 10 minutes).
pub const PLAN_SECS: u64 = 600;

/// How long an operation may stay `queued` (no result from root, no `.nostart`) before it
/// is answered `needs_recovery` with `code worker_silent` (f163c L, 12-02): past a plan's
/// whole life and the worker's start grace no worker can take it up any more, so a spawn
/// whose `sudo` failed, or a gate stopped between the record and the proof, would
/// otherwise poll forever. Nothing is written: the answer is worked out each time.
pub const QUEUED_LIMIT_SECS: u64 = PLAN_SECS + 300;
// past a plan's whole life and the worker's start grace (site_operation_worker::START_GRACE_SECS)
const _: () = assert!(QUEUED_LIMIT_SECS > PLAN_SECS + 120);
/// Archived sites are kept this many days (contract).
pub const RETENTION_DAYS: u32 = 30;

/// Where the gate keeps and checks things (tests point it at temporary folders).
#[derive(Clone, Copy)]
pub struct OpPlace<'a> {
    pub store: &'a Path,
    pub results: &'a Path,
    /// `/etc/ez2`: `owners/<tenant>`, `site-create-zones/<tenant>`, the switch
    pub etc: &'a Path,
    pub enabled: &'a Path,
    /// owner of the root files (0 on the host)
    pub root_uid: u32,
    /// owner of the store (the gate account)
    pub store_uid: u32,
    /// reads a root policy file (the switch, owners, zones): [`proof::read_host_policy`] on the
    /// host, which also checks every folder above it
    pub read_policy: fn(&Path, u32, usize) -> Option<String>,
}

/// Starts the root worker for one operation; `Err` = it could not be started.
pub trait Worker {
    fn start(&self, operation_id: &str) -> Result<(), ()>;
}

/// `sudo -n <WORKER> site-op-run <operation_id>`, detached; the sudoers line allows only this shape.
pub struct HostWorker;

impl Worker for HostWorker {
    fn start(&self, operation_id: &str) -> Result<(), ()> {
        use std::os::unix::process::CommandExt;
        if !op_id_ok(operation_id) {
            return Err(());
        }
        let mut c = std::process::Command::new("/usr/bin/sudo");
        c.arg("-n")
            .arg(WORKER)
            .arg("site-op-run")
            .arg(operation_id)
            .env_clear()
            .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        // its own process group, stdio closed: the SSH connection closing does not end the operation
        c.process_group(0);
        c.spawn().map(|_| ()).map_err(|_| ())
    }
}

/// `YYYYMMDDTHHMMSSZ-` + 8 lowercase hex (the replay module's form).
pub fn op_id_ok(id: &str) -> bool {
    let b = id.as_bytes();
    b.len() == 25
        && b[8] == b'T'
        && &b[15..17] == b"Z-"
        && b[..8].iter().chain(&b[9..15]).all(u8::is_ascii_digit)
        && b[17..]
            .iter()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(c))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(s, "{b:02x}");
    }
    s
}

pub(crate) fn unhex32(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64
        || !s
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

/// UTC civil time of a Unix second (Howard Hinnant's days-to-civil).
fn utc(secs: u64) -> (i64, u32, u32, u32, u32, u32) {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (
        y,
        m,
        d,
        (rem / 3600) as u32,
        (rem % 3600 / 60) as u32,
        (rem % 60) as u32,
    )
}

pub fn new_op_id(now: u64) -> Option<String> {
    let (y, m, d, h, mi, s) = utc(now);
    let r = getrandom::u32().ok()?;
    Some(format!("{y:04}{m:02}{d:02}T{h:02}{mi:02}{s:02}Z-{r:08x}"))
}

/// A folder or file kept by `uid` and closed to everyone else (`mask` bits must be 0).
fn kept(p: &Path, uid: u32, dir: bool, mask: u32) -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(p).is_ok_and(|m| {
        (if dir {
            m.file_type().is_dir()
        } else {
            m.file_type().is_file()
        }) && m.uid() == uid
            && m.mode() & mask == 0
    })
}

/// Writing open: the root-owned switch is there and every folder above it is root's and not
/// writable by others ([`proof::read_host_policy`]).
pub fn enabled(at: OpPlace) -> bool {
    (at.read_policy)(at.enabled, at.root_uid, 64).is_some()
}

pub(crate) fn store_ok(at: OpPlace) -> bool {
    kept(at.store, at.store_uid, true, 0o077)
        && ["plans", "consumed", "ops"]
            .iter()
            .all(|s| kept(&at.store.join(s), at.store_uid, true, 0o077))
}

/// Whole file in a new temporary name in the same folder, fsync, then a hard link to its name
/// (fails when the name is taken), fsync the folder.
pub(crate) fn put_new(dir: &Path, name: &str, text: &str) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let tmp = dir.join(format!(
        ".tmp-{}-{:08x}",
        std::process::id(),
        getrandom::u32().unwrap_or(0)
    ));
    let wrote = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(&tmp)
        .and_then(|mut f| {
            f.write_all(text.as_bytes())?;
            f.sync_all()
        });
    let linked = wrote.and_then(|()| std::fs::hard_link(&tmp, dir.join(name)));
    let _ = std::fs::remove_file(&tmp);
    linked?;
    std::fs::File::open(dir)?.sync_all()
}

pub(crate) fn read_small(p: &Path, uid: u32, max: u64) -> Option<String> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    if !kept(p, uid, false, 0o022) {
        return None;
    }
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
        .open(p)
        .ok()?;
    let mut s = String::new();
    f.take(max + 1).read_to_string(&mut s).ok()?;
    (s.len() as u64 <= max).then_some(s)
}

/// Exclusive `flock` on the store's lock file for the life of the value.
pub struct StoreLock {
    _file: std::fs::File,
}

impl StoreLock {
    pub fn take(at: OpPlace) -> Option<StoreLock> {
        use std::os::unix::fs::OpenOptionsExt;
        let p = at.store.join("lock");
        let f = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(nix::libc::O_NOFOLLOW)
            .open(&p)
            .ok()?;
        if !kept(&p, at.store_uid, false, 0o077) {
            return None;
        }
        // blocking: operations wait their turn; the worker does not hold this lock
        f.lock().ok()?;
        Some(StoreLock { _file: f })
    }
}

/// What a stored plan says (the text the plan id hashes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    pub tenant: String,
    pub serial: String,
    pub action: String,
    pub target: String,
    pub nonce: [u8; 32],
    pub issued: u64,
    pub expires: u64,
    /// `remove` only (3e53b M1): the site's domain as the table had it when planned, a ninth
    /// line, so the plan id (which the owner signs) covers it too
    pub domain: Option<String>,
    /// `create` of an owner's own domain only (SPEC-custom-domain-fields-6770f-1202 §1.2): the
    /// www mode as a ninth line, so the plan id (which the owner signs) covers it too
    pub www: Option<String>,
    /// `archive` only (216d5 N2, ebab8 12-03 11:32 d): the days the archive is kept, on the
    /// ninth line after the domain (`<domain> <days>`), so the plan id covers what the card
    /// says; root refuses a plan whose days are not the archive's own
    pub retention_days: Option<u32>,
}

impl Stored {
    pub fn text(&self) -> String {
        let mut t = format!(
            "ez2-site-plan-v1\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n",
            self.tenant,
            self.serial,
            self.action,
            self.target,
            hex(&self.nonce),
            self.issued,
            self.expires
        );
        match (&self.domain, self.retention_days, &self.www) {
            (Some(d), Some(r), _) => t.push_str(&format!("{d} {r}\n")),
            (Some(d), None, _) | (None, _, Some(d)) => {
                t.push_str(d);
                t.push('\n');
            }
            (None, _, None) => {}
        }
        t
    }

    pub fn id(&self) -> String {
        use sha2::Digest;
        hex(&sha2::Sha256::digest(self.text().as_bytes()))
    }

    pub(crate) fn parse(t: &str) -> Option<Stored> {
        let l: Vec<&str> = t.strip_suffix('\n')?.split('\n').collect();
        // a remove / golive plan has the domain as a ninth line (and must); an archive plan the
        // domain and its days (and must); a create plan of an owner's own domain has its www
        // mode there; nothing else has one
        let (head, domain, www, retention_days) = match l.split_at_checked(8) {
            Some((h, [d])) if matches!(h.get(3), Some(&("remove" | "golive"))) => {
                (h, Some((*d).to_owned()), None, None)
            }
            Some((h, [dr])) if h.get(3) == Some(&"archive") => {
                let (d, r) = dr.split_once(' ')?;
                let r: u32 = r.parse().ok()?;
                (h, Some(d.to_owned()), None, Some(r))
            }
            Some((h, [m])) if h.get(3) == Some(&"create") && WWW_MODES.contains(m) => {
                (h, None, Some((*m).to_owned()), None)
            }
            Some((h, [])) if !matches!(h.get(3), Some(&("remove" | "golive" | "archive"))) => {
                (h, None, None, None)
            }
            _ => return None,
        };
        let ["ez2-site-plan-v1", tenant, serial, action, target, nonce, issued, expires] = head
        else {
            return None;
        };
        if domain
            .as_deref()
            .is_some_and(|d| !aib_cloud::edge::valid_domain(d))
        {
            return None;
        }
        let s = Stored {
            tenant: (*tenant).into(),
            serial: (*serial).into(),
            action: (*action).into(),
            target: (*target).into(),
            nonce: unhex32(nonce)?,
            issued: issued.parse().ok()?,
            expires: expires.parse().ok()?,
            domain,
            www,
            retention_days,
        };
        (s.text() == t).then_some(s)
    }

    pub(crate) fn proof_plan(&self) -> Option<proof::Plan<'_>> {
        let target = match self.action.as_str() {
            "create" if self.www.is_some() => proof::Target::CreateOwn {
                domain: &self.target,
            },
            "create" => proof::Target::Create {
                domain: &self.target,
            },
            "archive" => proof::Target::Archive { code: &self.target },
            "remove" => proof::Target::Remove { code: &self.target },
            "golive" => proof::Target::Golive { code: &self.target },
            _ => return None,
        };
        Some(proof::Plan {
            tenant: &self.tenant,
            serial_code: &self.serial,
            target,
            plan_sha256: unhex32(&self.id())?,
            nonce: self.nonce,
            issued_at: self.issued,
            expires_at: self.expires,
        })
    }
}

/// The tenant's own targets, read by the gate from its tables before calling in here.
pub struct Tenant<'a> {
    pub name: &'a str,
    pub serial: &'a str,
    /// `(public code, domain)` of every row in the tenant table
    pub sites: Vec<(&'a str, &'a str)>,
    /// every domain in every table (a new name must not be one of them)
    pub taken_domains: Vec<&'a str>,
}

fn zone(at: OpPlace, tenant: &str) -> Option<String> {
    let p = at.etc.join("site-create-zones").join(tenant);
    let t = (at.read_policy)(&p, at.root_uid, 254)?;
    proof::parse_create_zone(&t).map(str::to_owned)
}

/// The domain of the tenant's row with public code `code` (empty when there is none).
fn domain_of<'a>(t: &Tenant<'a>, code: &str) -> &'a str {
    t.sites
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("", |(_, d)| *d)
}

/// The target is still this tenant's to act on (checked at planning and again under the lock).
fn target_ok(at: OpPlace, t: &Tenant, action: &str, target: &str) -> bool {
    match action {
        "create" => {
            zone(at, t.name)
                .is_some_and(|z| proof::create_domain_allowed(target, &z) && target != z)
                && !t.taken_domains.contains(&target)
        }
        "archive" => t.sites.iter().any(|(code, _)| *code == target),
        // removal for good: only a site of this tenant that root has marked archived; a
        // running site, a missing or other marker, a marker that cannot be read = refused
        "remove" => t.sites.iter().any(|(code, _)| *code == target) && archived(at, target),
        // an own domain's site of this tenant, opened from a used own plan, not live yet and
        // not archived (SPEC-custom-domain-fields §4)
        "golive" => {
            let dom = domain_of(t, target);
            !dom.is_empty()
                && !archived(at, target)
                && !zone(at, t.name).is_some_and(|z| proof::create_domain_allowed(dom, &z))
                && opened_www(at, t.name, dom).is_some()
                && (at.read_policy)(&at.etc.join(VERIFIED_DIR).join(dom), at.root_uid, 64).is_none()
                && own_policy_ok(at, t.name, dom)
        }
        _ => false,
    }
}

/// Root's marker `site-archived/<code>` is there and says `archived` (the gate's own reading).
pub(crate) fn archived(at: OpPlace, code: &str) -> bool {
    aib_cloud::site::valid_code(code)
        && (at.read_policy)(
            &at.etc.join(crate::gate::ARCHIVED_DIR).join(code),
            at.root_uid,
            64,
        )
        .is_some_and(|t| t == "archived\n")
}

// ---- an owner's own domain (SPEC-custom-domain-fields-6770f-1202; Andy 12-02 04:46: the
// customer points an A record at the host) ----

/// The three www modes (§1.1); the page's words, the stored plan's ninth line.
pub const WWW_MODES: [&str; 3] = ["with_www", "apex_only", "none"];
/// Root policy `<etc>/site-custom-domains/<tenant>` = `on\n`: this tenant may plan its own domains.
pub const CUSTOM_POLICY_DIR: &str = "site-custom-domains";
/// Root policy `<etc>/site-dns-target` = the entry's public IPv4 + LF (the A record's value; the
/// copy in the DNS tool's env file sits next to a key the gate must never read).
pub const DNS_TARGET_FILE: &str = "site-dns-target";
/// Root records `<etc>/site-domains/<domain>` = `<tenant>\n`: written by the root worker only
/// after the site went live (TXT seen by both resolvers); another tenant's ⇒ `domain_taken`.
pub const VERIFIED_DIR: &str = "site-domains";
/// The gate's own `domain-tokens/<tenant>@<domain>` (store, 0700): `<token>\n<issued>\n`.
pub const TOKENS_DIR: &str = "domain-tokens";
/// A token not used by a site is renewed after this long (3e53b §3: 24 hours).
pub const TOKEN_SECS: u64 = 86_400;

/// What a plan of an owner's own domain adds (§1.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnDomain {
    pub www: &'static str,
    pub dns_target: String,
    pub token: String,
}

impl OwnDomain {
    /// The names the A record is for: the domain, and `www.` too for `with_www`.
    pub fn names(&self, domain: &str) -> Vec<String> {
        let mut n = vec![domain.to_owned()];
        if self.www == "with_www" {
            n.push(format!("www.{domain}"));
        }
        n
    }
}

/// A registrable domain itself (`brand.com.tw`, not `shop.brand.com.tw` nor `com.tw`), by the
/// ICANN public suffix snapshot built in.
pub fn is_root(domain: &str) -> bool {
    // one PSL reading (08b0e 659ca485a4 icann_suffix_len, the same rule as its is_apex_domain;
    // the name here is already checked, so no zones are needed)
    let labels: Vec<&str> = domain.split('.').collect();
    labels.len() == aib_cloud::custom_domain::icann_suffix_len(&labels) + 1
}

/// Every platform zone on this host (each tenant's `site-create-zones` file).
fn all_zones(at: OpPlace) -> Option<Vec<String>> {
    let dir = at.etc.join("site-create-zones");
    let mut out = Vec::new();
    for e in std::fs::read_dir(&dir).ok()?.flatten() {
        let name = e.file_name();
        let name = name.to_str()?;
        if name.starts_with('.') {
            continue;
        }
        let t = (at.read_policy)(&dir.join(name), at.root_uid, 254)?;
        out.push(proof::parse_create_zone(&t)?.to_owned());
    }
    Some(out)
}

/// Other tenants' live own domains (root's records); `None` = a record could not be read.
fn others_verified(at: OpPlace, me: &str) -> Option<Vec<String>> {
    let dir = at.etc.join(VERIFIED_DIR);
    let Ok(rd) = std::fs::read_dir(&dir) else {
        // no record yet is no domain yet; anything else (not a folder, unreadable) refuses
        return (!dir.exists()).then(Vec::new);
    };
    let mut out = Vec::new();
    for e in rd.flatten() {
        let name = e.file_name();
        let name = name.to_str()?;
        if name.starts_with('.') {
            continue;
        }
        let t = (at.read_policy)(&dir.join(name), at.root_uid, 64)?;
        let owner = t.strip_suffix('\n')?;
        if owner != me {
            out.push(name.to_owned());
        }
    }
    Some(out)
}

fn token_ok(s: &str) -> bool {
    s.len() == 22
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The tenant's TXT value for `domain`: the same one within [`TOKEN_SECS`] of its issue (a record
/// the customer already set stays good when they plan again), else a new 128-bit one.
fn token_for(at: OpPlace, tenant: &str, domain: &str, now: u64) -> Option<String> {
    use base64::Engine;
    let dir = at.store.join(TOKENS_DIR);
    if !kept(&dir, at.store_uid, true, 0o077) {
        return None;
    }
    let name = format!("{tenant}@{domain}");
    let p = dir.join(&name);
    if let Some(old) = read_small(&p, at.store_uid, 64) {
        if let Some((tok, issued)) = old
            .strip_suffix('\n')
            .and_then(|o| o.split_once('\n'))
            .and_then(|(k, i)| Some((k, i.parse::<u64>().ok()?)))
        {
            if token_ok(tok) && issued <= now && now - issued < TOKEN_SECS {
                return Some(tok.to_owned());
            }
        }
        std::fs::remove_file(&p).ok()?;
    }
    let mut raw = [0u8; 16];
    getrandom::fill(&mut raw).ok()?;
    let tok = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw);
    put_new(&dir, &name, &format!("{tok}\n{now}\n")).ok()?;
    Some(tok)
}

/// An own domain planned before is still the tenant's to open (apply, under the lock): the
/// policy, the deny list, our tables and other tenants' live domains, as at planning.
fn own_still_ok(at: OpPlace, t: &Tenant, domain: &str) -> bool {
    !t.sites.iter().any(|(_, d)| *d == domain) && own_policy_ok(at, t.name, domain)
}

/// The tenant's policy is on, the name passes the deny list as it is, and no other tenant's
/// live domain is it, its parent or its child (the worker runs this on root's own files).
pub(crate) fn own_policy_ok(at: OpPlace, tenant: &str, domain: &str) -> bool {
    let Some(zones) = all_zones(at) else {
        return false;
    };
    let zrefs: Vec<&str> = zones.iter().map(String::as_str).collect();
    let on = (at.read_policy)(&at.etc.join(CUSTOM_POLICY_DIR).join(tenant), at.root_uid, 8);
    aib_cloud::custom_domain::normalize_and_validate_domain(domain, &zrefs).as_deref() == Ok(domain)
        && crate::gate::domain_ok(domain)
        && on.as_deref() == Some("on\n")
        && others_verified(at, tenant).is_some_and(|o| {
            !o.iter()
                .any(|x| aib_cloud::custom_domain::is_parent_or_child(domain, x))
        })
}

/// The entry's public IPv4 from root's [`DNS_TARGET_FILE`] (never private, never loopback).
pub(crate) fn dns_target(at: OpPlace) -> Option<String> {
    (at.read_policy)(&at.etc.join(DNS_TARGET_FILE), at.root_uid, 16).and_then(|s| {
        let ip = s.strip_suffix('\n')?;
        let v4: std::net::Ipv4Addr = ip.parse().ok()?;
        (v4.to_string() == ip && !v4.is_private() && !v4.is_loopback()).then(|| ip.to_owned())
    })
}

/// The tenant's current TXT value for `domain` as the gate issued it (read only; the worker's).
#[allow(dead_code)] // the gate binary does not read these back
pub(crate) fn token_of(at: OpPlace, tenant: &str, domain: &str) -> Option<String> {
    let t = read_small(
        &at.store.join(TOKENS_DIR).join(format!("{tenant}@{domain}")),
        at.store_uid,
        64,
    )?;
    let (tok, _) = t.strip_suffix('\n')?.split_once('\n')?;
    token_ok(tok).then(|| tok.to_owned())
}

/// The platform's own domains, beside `/etc/ez2` (`/etc/ez2-cloud/platform-domains`, the list
/// site creation reads).
pub const PLATFORM_DOMAINS_FILE: &str = "ez2-cloud/platform-domains";

/// (ANS-s6-platform-block, ebab8 21:45) Is `domain` one of the platform's own or under one
/// (ez2.page once it is listed)? No list on the host: nothing more is checked, as before; a
/// list there that does not read whole refuses (`Err(None)`).
fn platform_own(at: OpPlace, domain: &str) -> Result<bool, Option<&'static str>> {
    let Some(f) = at.etc.parent().map(|p| p.join(PLATFORM_DOMAINS_FILE)) else {
        return Err(None);
    };
    if !f.exists() {
        return Ok(false);
    }
    let ours = (at.read_policy)(&f, at.root_uid, 4096)
        .as_deref()
        .and_then(aib_cloud::sitecreate::platform_domains)
        .ok_or(None)?;
    Ok(aib_cloud::sitecreate::is_platform(domain, &ours))
}

/// The checks of §1.4 in order; `Err(Some(code))` names a domain-only reason.
fn own_domain(
    at: OpPlace,
    t: &Tenant,
    domain: &str,
    www: Option<&str>,
    now: u64,
) -> Result<OwnDomain, Option<&'static str>> {
    use aib_cloud::custom_domain::{normalize_and_validate_domain, DomainReject as R};
    let zones = all_zones(at).ok_or(None)?;
    let zrefs: Vec<&str> = zones.iter().map(String::as_str).collect();
    match normalize_and_validate_domain(domain, &zrefs) {
        // the gate's words are already lowercase and trimmed: any change is a shape it refuses
        // 08de5 05:53: a name the table cannot hold (gate::DOMAIN_MAX) would make the whole
        // table unreadable once published; refused as a shape until the table takes 253
        Ok(d) if d == domain && crate::gate::domain_ok(domain) => {}
        Ok(_) => return Err(Some("domain_shape")),
        Err(R::IpLiteral) => return Err(Some("domain_ip_literal")),
        Err(R::PlatformZone) => return Err(Some("domain_platform_zone")),
        Err(R::PublicSuffix) => return Err(Some("domain_public_suffix")),
        Err(_) => return Err(Some("domain_shape")),
    }
    if platform_own(at, domain)? {
        return Err(Some("domain_platform_zone"));
    }
    let on = (at.read_policy)(&at.etc.join(CUSTOM_POLICY_DIR).join(t.name), at.root_uid, 8);
    if on.as_deref() != Some("on\n") {
        return Err(Some("custom_domain_off"));
    }
    // 3e53b M1: across tenants only a live (verified) domain holds a name; this tenant's own
    // rows (a site of it, or one waiting for its DNS) hold it for this tenant
    if t.sites.iter().any(|(_, d)| *d == domain) {
        return Err(Some("dns_name_taken"));
    }
    let others = others_verified(at, t.name).ok_or(None)?;
    if others
        .iter()
        .any(|o| aib_cloud::custom_domain::is_parent_or_child(domain, o))
    {
        return Err(Some("domain_taken"));
    }
    let www = match (is_root(domain), www) {
        (true, None) => return Err(Some("www_mode_required")),
        (true, Some(m @ ("with_www" | "apex_only"))) => {
            if m == "with_www" {
                "with_www"
            } else {
                "apex_only"
            }
        }
        (false, None | Some("none")) => "none",
        (false, Some("with_www" | "apex_only")) => return Err(Some("www_mode_not_root")),
        _ => return Err(None),
    };
    let target = dns_target(at).ok_or(None)?;
    let token = token_for(at, t.name, domain, now).ok_or(None)?;
    Ok(OwnDomain {
        www,
        dns_target: target,
        token,
    })
}

// ---- `site-dns-check <domain>` (SPEC-custom-domain-fields §3): read only, owner and viewer ----

/// The gate's own `dns-checks/` (store, 0700): `<domain>` = the last check's unix second,
/// `<tenant>.hour` = `<hour start> <count>`.
pub const CHECKS_DIR: &str = "dns-checks";
/// One check of a domain per this many seconds.
pub const CHECK_EVERY_SECS: u64 = 10;
/// Checks per tenant per hour (3e53b N2).
pub const CHECKS_PER_HOUR: u64 = 120;

/// What the check asks the two public resolvers ([`DoH`] on the host; tests answer).
pub trait Look {
    fn txt(&self, domain: &str, token: &str) -> crate::dns_check::TxtCheckResult;
    fn addr(&self, domain: &str) -> crate::dns_check::AddrCheckResult;
}

/// The host's look: Cloudflare and Google DoH through curl, 5 seconds each.
pub struct DoH;

impl Look for DoH {
    fn txt(&self, domain: &str, token: &str) -> crate::dns_check::TxtCheckResult {
        crate::dns_check::verify_txt_dual(domain, token)
    }
    fn addr(&self, domain: &str) -> crate::dns_check::AddrCheckResult {
        crate::dns_check::resolve_addr_dual(domain)
    }
}

/// Replace a small gate-owned file (new temporary name, fsync, rename).
fn replace_small(dir: &Path, name: &str, text: &str) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let tmp = dir.join(format!(
        ".tmp-{}-{:08x}",
        std::process::id(),
        getrandom::u32().unwrap_or(0)
    ));
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(&tmp)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    std::fs::rename(&tmp, dir.join(name))
}

/// Within both limits ⇒ the check is counted now; `false` = too fast.
fn check_allowed(at: OpPlace, tenant: &str, domain: &str, now: u64) -> Option<bool> {
    let dir = at.store.join(CHECKS_DIR);
    if !kept(&dir, at.store_uid, true, 0o077) {
        return None;
    }
    let last = read_small(&dir.join(domain), at.store_uid, 32)
        .and_then(|t| t.strip_suffix('\n')?.parse::<u64>().ok());
    if last.is_some_and(|l| l <= now && now - l < CHECK_EVERY_SECS) {
        return Some(false);
    }
    let hour = now - now % 3600;
    let hname = format!("{tenant}.hour");
    let count = read_small(&dir.join(&hname), at.store_uid, 64)
        .and_then(|t| {
            let (h, c) = t.strip_suffix('\n')?.split_once(' ')?;
            (h.parse::<u64>().ok()? == hour).then(|| c.parse::<u64>().ok())?
        })
        .unwrap_or(0);
    if count >= CHECKS_PER_HOUR {
        return Some(false);
    }
    replace_small(&dir, domain, &format!("{now}\n")).ok()?;
    replace_small(&dir, &hname, &format!("{hour} {}\n", count + 1)).ok()?;
    Some(true)
}

/// The www mode this tenant's site of `domain` was opened with: its newest used own plan.
pub(crate) fn opened_www(at: OpPlace, tenant: &str, domain: &str) -> Option<String> {
    let mut best: Option<(u64, String)> = None;
    for e in std::fs::read_dir(at.store.join("plans")).ok()?.flatten() {
        let name = e.file_name();
        let Some(id) = name.to_str().filter(|n| unhex32(n).is_some()) else {
            continue;
        };
        let Some(s) = read_small(&e.path(), at.store_uid, 1024).and_then(|t| Stored::parse(&t))
        else {
            continue;
        };
        let used = std::fs::symlink_metadata(at.store.join("consumed").join(id)).is_ok();
        if used && s.id() == id && s.tenant == tenant && s.action == "create" && s.target == domain
        {
            if let Some(w) = s.www {
                if best.as_ref().is_none_or(|(i, _)| s.issued > *i) {
                    best = Some((s.issued, w));
                }
            }
        }
    }
    best.map(|(_, w)| w)
}

/// `site-dns-check <domain>`: only an own domain of this tenant's table; both resolvers.
pub fn dns_check(
    at: OpPlace,
    t: &Tenant,
    domain: &str,
    now: u64,
    look: &dyn Look,
) -> Result<String, Option<&'static str>> {
    if !t.sites.iter().any(|(_, d)| *d == domain) {
        return Err(Some("not_registered"));
    }
    if zone(at, t.name).is_some_and(|z| proof::create_domain_allowed(domain, &z)) {
        // a platform zone site: its DNS is ours, nothing for the owner to set
        return Err(Some("not_registered"));
    }
    let www = opened_www(at, t.name, domain).ok_or(Some("not_registered"))?;
    let target = dns_target(at).ok_or(None)?;
    let live = (at.read_policy)(&at.etc.join(VERIFIED_DIR).join(domain), at.root_uid, 64)
        .is_some_and(|o| o == format!("{}\n", t.name));
    match check_allowed(at, t.name, domain, now) {
        Some(true) => {}
        Some(false) => return Err(Some("too_fast")),
        None => return Err(None),
    }
    let mut names = vec![domain.to_owned()];
    if www == "with_www" {
        names.push(format!("www.{domain}"));
    }
    let (txt_ok, why) = if live {
        (true, None)
    } else {
        let tok = token_of(at, t.name, domain).ok_or(None)?;
        let r = look.txt(domain, &tok);
        let why = match (r.ok, r.cloudflare_ok || r.google_ok) {
            (true, _) => None,
            (false, true) => Some("one_resolver"),
            _ if r.cloudflare_err.is_some() && r.google_err.is_some() => Some("resolver_error"),
            _ if r.any_value => Some("wrong_value"),
            _ => Some("missing"),
        };
        (r.ok, why)
    };
    let mut missing = Vec::new();
    let mut all_resolve = true;
    for n in &names {
        let r = look.addr(n);
        all_resolve &= r.both_ok;
        if !r.common_a.contains(&target) {
            missing.push(n.as_str());
        }
    }
    let yn = |b: bool| if b { "yes" } else { "no" };
    let mut out = format!(
        "domain {domain}\nstate {}\ntxt_ok {}\n",
        if live { "running" } else { "waiting_dns" },
        yn(txt_ok)
    );
    if let Some(w) = why {
        out.push_str(&format!("txt_why {w}\n"));
    }
    out.push_str(&format!("a_ok {}\n", yn(missing.is_empty())));
    if !missing.is_empty() {
        out.push_str(&format!("a_names_missing {}\n", missing.join(",")));
    }
    out.push_str(&format!(
        "ready {}\nlive {}\nchecked_at {now}\n",
        yn(txt_ok && all_resolve),
        yn(live)
    ));
    Ok(out)
}

/// One answer: `Ok(text)` exit 0; `Err(())` = the gate's one refusal.
pub type Answer = Result<String, ()>;

/// `site-plan <create|archive|remove> <target>`
pub fn plan(at: OpPlace, t: &Tenant, action: &str, target: &str, now: u64) -> Answer {
    plan_with(at, t, action, target, None, now).map_err(|_| ())
}

/// [`plan`] with the owner's www choice (`site-plan create <domain> <www_mode>`); a refusal may
/// carry a domain-only code (§1.4: `gate_refused` then `code <x>`), every other refusal none.
pub fn plan_with(
    at: OpPlace,
    t: &Tenant,
    action: &str,
    target: &str,
    www: Option<&str>,
    now: u64,
) -> Result<String, Option<&'static str>> {
    if !enabled(at) || !store_ok(at) {
        return Err(None);
    }
    // 3e53b L10 (ebab8 06:03): a platform-zone name the table cannot hold is refused here,
    // the same code as an own domain's, before anything is stored or published
    if action == "create" && target.len() > crate::gate::DOMAIN_MAX {
        return Err(Some("domain_shape"));
    }
    // an owner's own domain: everything that is not the platform zone's (create only)
    let own = if action == "create" && !target_ok(at, t, action, target) {
        Some(own_domain(at, t, target, www, now)?)
    } else if www.is_some() && action == "create" {
        // the platform zone's names are never a root of their own
        return Err(Some("www_mode_not_root"));
    } else if www.is_some() || !target_ok(at, t, action, target) {
        return Err(None);
    } else {
        None
    };
    plan_stored(at, t, action, target, own, now).map_err(|()| None)
}

fn plan_stored(
    at: OpPlace,
    t: &Tenant,
    action: &str,
    target: &str,
    own: Option<OwnDomain>,
    now: u64,
) -> Answer {
    let mut nonce = [0u8; 32];
    getrandom::fill(&mut nonce).map_err(|_| ())?;
    let s = Stored {
        tenant: t.name.into(),
        serial: t.serial.into(),
        action: action.into(),
        target: target.into(),
        nonce,
        issued: now,
        expires: now + PLAN_SECS,
        domain: matches!(action, "remove" | "golive" | "archive")
            .then(|| domain_of(t, target).to_owned()),
        www: own.as_ref().map(|o| o.www.to_owned()),
        retention_days: (action == "archive").then_some(RETENTION_DAYS),
    };
    // the proof module's own shape checks, before anything is stored
    proof::signing_payload(&s.proof_plan().ok_or(())?).map_err(|_| ())?;
    let id = s.id();
    put_new(&at.store.join("plans"), &id, &s.text()).map_err(|_| ())?;
    let mut out = format!(
        "plan_id {id}\nplan_sha256 {id}\ntenant {}\nserial {}\naction {action}\ntarget {target}\nnonce {}\nexpires_at {}\n",
        s.tenant,
        s.serial,
        hex(&s.nonce),
        s.expires
    );
    if action == "archive" {
        // both lines are the ones the plan id covers (216d5 N2)
        out.push_str(&format!(
            "domain {}\nretention_days {}\n",
            s.domain.as_deref().unwrap_or_default(),
            s.retention_days.unwrap_or_default()
        ));
    } else if action == "golive" {
        // the domain line is the one the plan id covers
        out.push_str(&format!(
            "domain {}\nstate waiting_dns\n",
            s.domain.as_deref().unwrap_or_default()
        ));
    } else if action == "remove" {
        // the gate's own reading of root's marker (target_ok refused anything else); the
        // domain line is the one the plan id covers
        out.push_str(&format!(
            "domain {}\nstate archived\n",
            s.domain.as_deref().unwrap_or_default()
        ));
    } else if let Some(o) = &own {
        // §1.2: the www mode (signed: the ninth stored line) and the four DNS lines (shown only)
        out.push_str(&format!(
            "www_mode {}\ndns_target {}\ndns_names {}\nverify_txt_name _ez2-verify.{target}\nverify_txt_value {}\n",
            o.www,
            o.dns_target,
            o.names(target).join(","),
            o.token
        ));
    }
    Ok(out)
}

/// `ops/<op>.proof`: `<plan_id> <signature DER in hex>`, one line.
pub(crate) fn proof_text(plan_id: &str, der: &[u8]) -> String {
    format!("{plan_id} {}\n", hex(der))
}

fn op_text(t: &Tenant, plan_id: &str, op: &str) -> String {
    format!("{op}\n{}\n{}\n{plan_id}\n", t.name, t.serial)
}

/// The operation's state: the root worker's result file when there is one, else what the gate wrote.
pub(crate) fn state_of(at: OpPlace, op: &str, now: u64) -> String {
    let worker = read_small(&at.results.join(op), at.root_uid, 1024).and_then(|t| {
        let first = t.lines().next()?.to_owned();
        matches!(
            first.as_str(),
            "running" | "succeeded" | "failed" | "needs_recovery" | "waiting_dns"
        )
        .then_some(first)
    });
    if let Some(w) = worker {
        return w;
    }
    if std::fs::symlink_metadata(at.store.join("ops").join(format!("{op}.nostart"))).is_ok() {
        return "needs_recovery".into();
    }
    if silent(at, op, now) {
        return "needs_recovery".into();
    }
    "queued".into()
}

/// No result from root and the record older than [`QUEUED_LIMIT_SECS`]; a record whose time
/// cannot be read is not called silent (it stays `queued`, as before).
fn silent(at: OpPlace, op: &str, now: u64) -> bool {
    std::fs::symlink_metadata(at.store.join("ops").join(op))
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .is_some_and(|t| now >= t.as_secs().saturating_add(QUEUED_LIMIT_SECS))
}

/// A used plan's operation: its record, or — when the gate stopped between consuming the plan
/// and writing the record (08de5 REVIEW L2) — the record written now and the operation marked
/// needs_recovery, so the page and `site-op-status` stop at an answer instead of `queued`.
pub(crate) fn existing(at: OpPlace, t: &Tenant, plan_id: &str, op: &str, now: u64) -> Answer {
    let ops = at.store.join("ops");
    if std::fs::symlink_metadata(ops.join(op)).is_err() {
        let _ = put_new(&ops, op, &op_text(t, plan_id, op));
        let _ = put_new(&ops, &format!("{op}.nostart"), "nostart\n");
    }
    let st = state_of(at, op, now);
    Ok(format!("operation {op} {st}\n{}", stop_code(at, op, &st)))
}

/// A stop's one code line (c2f0b L2, ebab8 05:19 / 05:24: each stop its own word for the
/// page): the root worker's `code <word>` for failed / needs_recovery, `worker_not_started`
/// when the gate itself marked the operation; empty for every other state, or a code that is
/// not one word of `[a-z_]` (≤ 40).
pub(crate) fn stop_code(at: OpPlace, op: &str, st: &str) -> String {
    if st != "failed" && st != "needs_recovery" {
        return String::new();
    }
    let result = read_small(&at.results.join(op), at.root_uid, 512);
    let code = match result {
        // root's own word; a result that stopped without one (f163c L, 12-02): the worker
        // ran and may have changed the site, so never `worker_not_started`
        Some(r) => {
            let mut l = r.lines();
            if l.next() != Some(st) {
                return String::new();
            }
            match l.next().and_then(|c| c.strip_prefix("code ")) {
                Some(c) => c.to_owned(),
                None if st == "needs_recovery" => "recovery_no_code".to_owned(),
                None => return String::new(),
            }
        }
        // no result: the gate marked it not started, or it went silent past the limit
        None if st == "needs_recovery" => {
            let nostart = at.store.join("ops").join(format!("{op}.nostart"));
            if std::fs::symlink_metadata(nostart).is_ok() {
                "worker_not_started".to_owned()
            } else {
                "worker_silent".to_owned()
            }
        }
        None => return String::new(),
    };
    if !code.is_empty()
        && code.len() <= 40
        && code.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
    {
        format!("code {code}\n")
    } else {
        String::new()
    }
}

/// The most of a stored plan anybody reads: five people vouched for, every name and domain as long
/// as it may be, fit.
pub(crate) const PLAN_MAX: u64 = 4096;

/// Plan actions whose target is a site code (f163c dispatch L1, ebab8 12-03 11:32 a): two of
/// them on one site are never in flight together, whatever the actions — an archive still
/// running and a go-live of the same site would otherwise both start.
const CODE_ACTIONS: [&str; 5] = ["archive", "remove", "golive", "push", "push-undo"];

/// One plan holds another's target: the same target, and the same action or both actions on
/// a site code. A `create` target is a domain (it has a dot), never a site code.
fn same_target(a: &str, a_target: &str, b: &str, b_target: &str) -> bool {
    a_target == b_target && (a == b || (CODE_ACTIONS.contains(&a) && CODE_ACTIONS.contains(&b)))
}

/// An operation not yet over (not succeeded / failed) on the same target (08de5 REVIEW M2):
/// a new opening is on no table until its worker finishes, so the table check alone would
/// let two plans for one new name each start a worker; on a site code any action counts
/// ([`same_target`]). A record or plan that cannot be read counts as busy (08de5 re-review
/// L5): a person looks, nothing starts. So does an operations folder or entry that cannot be
/// read, and a plan whose text is not its id (216d5 76ef669c55, f163c D-head D1).
pub(crate) fn busy(at: OpPlace, action: &str, target: &str) -> bool {
    busy_except(at, action, target, None)
}

/// The root worker's look at the same thing for its own running operation `op` (ebab8 12-03
/// 11:32 b): another operation on the target not over yet.
#[allow(dead_code)] // the gate binary has no worker
pub(crate) fn others_open(at: OpPlace, action: &str, target: &str, op: &str) -> bool {
    busy_except(at, action, target, Some(op))
}

fn busy_except(at: OpPlace, action: &str, target: &str, except: Option<&str>) -> bool {
    let ops_dir = at.store.join("ops");
    let Ok(entries) = std::fs::read_dir(&ops_dir) else {
        return true;
    };
    for entry in entries {
        let Ok(entry) = entry else {
            return true;
        };
        let name = entry.file_name();
        let Some(op) = name.to_str().filter(|n| op_id_ok(n)) else {
            continue;
        };
        if except == Some(op) {
            continue;
        }
        let Some(record) = read_small(&entry.path(), at.store_uid, 512) else {
            return true;
        };
        let Some(plan_id) = record.lines().nth(3).filter(|id| unhex32(id).is_some()) else {
            return true;
        };
        // an operation that is over holds nothing, whatever its plan reads as now (f163c /
        // 3e53b M1 on 59edd2926a: an archive applied before the ninth line, or a plan cleaned
        // up later); a silent one is not over (needs_recovery): time 0
        if matches!(state_of(at, op, 0).as_str(), "succeeded" | "failed") {
            continue;
        }
        let Some((a, t)) = plan_target(at, plan_id) else {
            return true;
        };
        if same_target(&a, &t, action, target) {
            return true;
        }
    }
    // 216d5 L6: a plan consumed (fsynced) whose record was never written — the gate stopped
    // between the two — is on no record above; its worker never started, so it is not over
    // either (`existing` marks it needs_recovery when the plan comes back): it holds its target
    let Ok(used) = std::fs::read_dir(at.store.join("consumed")) else {
        return true;
    };
    for entry in used {
        let Ok(entry) = entry else {
            return true;
        };
        let name = entry.file_name();
        let Some(plan_id) = name.to_str().filter(|n| unhex32(n).is_some()) else {
            continue;
        };
        let Some(op) = read_small(&entry.path(), at.store_uid, 64)
            .and_then(|t| t.strip_suffix('\n').map(str::to_owned))
            .filter(|o| op_id_ok(o))
        else {
            return true;
        };
        if except == Some(op.as_str()) || std::fs::symlink_metadata(ops_dir.join(&op)).is_ok() {
            continue;
        }
        let Some((a, t)) = plan_target(at, plan_id) else {
            return true;
        };
        if same_target(&a, &t, action, target) {
            return true;
        }
    }
    false
}

/// What [`busy`] needs of a stored plan: its action and target, the text being its id. Lenient
/// on the ninth line, so a plan an older gate stored (an archive of eight lines) still names
/// its own target instead of holding every target (f163c / 3e53b M1 on 59edd2926a).
pub(crate) fn plan_target(at: OpPlace, plan_id: &str) -> Option<(String, String)> {
    use sha2::Digest;
    let text = read_small(
        &at.store.join("plans").join(plan_id),
        at.store_uid,
        PLAN_MAX,
    )?;
    if hex(&sha2::Sha256::digest(text.as_bytes())) != plan_id {
        return None;
    }
    let l: Vec<&str> = text.strip_suffix('\n')?.split('\n').collect();
    // a v2 plan (a push) names its own target too (001c4 12-08): an unreadable one would hold every
    // target, so one push waiting would stop every archive, remove and create on the host
    let v1 = l.first() == Some(&"ez2-site-plan-v1") && (8..=9).contains(&l.len());
    let v2 = l.first() == Some(&"ez2-site-plan-v2")
        && crate::site_push_plan::PlanV2::parse(&text).is_some();
    // so does a v3 plan; its actions hold no site ([`CODE_ACTIONS`]): a key is taken away whatever
    // else runs there
    let v3 = crate::signedplan::PlanV3::parse(&text).is_some();
    if !v1 && !v2 && !v3 {
        return None;
    }
    Some(((*l.get(3)?).to_owned(), (*l.get(4)?).to_owned()))
}

/// `site-apply <json>`
pub fn apply(at: OpPlace, t: &Tenant, json: &str, now: u64, worker: &dyn Worker) -> Answer {
    if !store_ok(at) {
        return Err(());
    }
    let p = proof::parse_apply_proof(json.as_bytes()).map_err(|_| ())?;
    let _lock = StoreLock::take(at).ok_or(())?;
    let text = read_small(
        &at.store.join("plans").join(&p.plan_id),
        at.store_uid,
        PLAN_MAX,
    )
    .ok_or(())?;
    // the three on a customer's own access have their own checks, the switch among them
    if text.starts_with("ez2-site-plan-v3\n") {
        return crate::signedplan::apply(at, t, &text, &p, now, worker);
    }
    if !enabled(at) {
        return Err(());
    }
    let s = Stored::parse(&text).ok_or(())?;
    if s.id() != p.plan_id || s.tenant != t.name || s.serial != t.serial {
        return Err(());
    }
    let owner = (at.read_policy)(
        &at.etc.join("owners").join(t.name),
        at.root_uid,
        proof::OWNER_FILE_MAX,
    )
    .ok_or(())?;
    let zone = zone(at, t.name);
    let plan = s.proof_plan().ok_or(())?;
    // a plan already used: prove it is still this owner's signature, then answer the same operation
    let consumed = at.store.join("consumed").join(&p.plan_id);
    if std::fs::symlink_metadata(&consumed).is_ok() {
        proof::verify(
            &plan,
            t.name,
            t.serial,
            s.issued,
            &owner,
            zone.as_deref(),
            &p.signature,
        )
        .map_err(|_| ())?;
        return match replay::consume(
            &at.store.join("consumed"),
            &p.plan_id,
            &new_op_id(now).ok_or(())?,
        ) {
            Ok(replay::Consumption::Existing(op)) => existing(at, t, &p.plan_id, &op, now),
            _ => Err(()),
        };
    }
    proof::verify(
        &plan,
        t.name,
        t.serial,
        now,
        &owner,
        zone.as_deref(),
        &p.signature,
    )
    .map_err(|_| ())?;
    // 3e53b M1: a remove plan's domain must still be the row's
    let same_domain = s
        .domain
        .as_deref()
        .is_none_or(|d| domain_of(t, &s.target) == d);
    // an own domain: the same checks as at planning, again under the lock (no new token)
    let still = match s.www.as_deref() {
        Some(_) => own_still_ok(at, t, &s.target),
        None => target_ok(at, t, &s.action, &s.target),
    };
    if !same_domain || !still || busy(at, &s.action, &s.target) {
        return Err(());
    }
    let op = new_op_id(now).ok_or(())?;
    match replay::consume(&at.store.join("consumed"), &p.plan_id, &op) {
        Ok(replay::Consumption::New) => {}
        Ok(replay::Consumption::Existing(old)) => return existing(at, t, &p.plan_id, &old, now),
        Err(_) => return Err(()),
    }
    Ok(start(at, t, &p, &op, worker))
}

/// The plan `p` was just consumed by `op`: its record and the signature, then root's worker.
pub(crate) fn start(
    at: OpPlace,
    t: &Tenant,
    p: &proof::ApplyProof,
    op: &str,
    worker: &dyn Worker,
) -> String {
    // consumed and fsynced: from here the answer is always this operation id
    let ops = at.store.join("ops");
    // the owner's signature beside the record, bound to this plan: the root worker reads it and
    // verifies it again against root's own owner file before it changes anything (ebab8 21:3x;
    // the store is the gate account's, so the worker does not take the gate's word for it)
    if put_new(&ops, op, &op_text(t, &p.plan_id, op)).is_err()
        || put_new(
            &ops,
            &format!("{op}.proof"),
            &proof_text(&p.plan_id, &p.signature),
        )
        .is_err()
        || worker.start(op).is_err()
    {
        let _ = put_new(&ops, &format!("{op}.nostart"), "nostart\n");
        return format!("operation {op} needs_recovery\ncode worker_not_started\n");
    }
    format!("operation {op} queued\n")
}

/// `site-op-status <operation_id>`
pub fn status(at: OpPlace, t: &Tenant, op: &str, now: u64) -> Answer {
    if !op_id_ok(op) || !store_ok(at) {
        return Err(());
    }
    let text = read_small(&at.store.join("ops").join(op), at.store_uid, 512).ok_or(())?;
    let l: Vec<&str> = text.lines().collect();
    if l.len() != 4 || l[0] != op || l[1] != t.name || l[2] != t.serial {
        return Err(());
    }
    let st = state_of(at, op, now);
    let mut out = format!("operation {op} {st}\n");
    if st == "succeeded" || st == "waiting_dns" {
        if let Some(r) = read_small(&at.results.join(op), at.root_uid, 1024) {
            // a v2 push / push-undo result (site_push_run) also carries its own closed lines
            // (aeb5c #944 M: without them aibd read every push as unreadable)
            let push = st == "succeeded"
                && r.lines()
                    .any(|l| matches!(l, "action push" | "action push-undo"));
            // a signed login link says until when its link works (SPEC-site-login-card r8)
            let login = st == "succeeded" && r.lines().any(|l| l == "action login-link");
            // closed result words only: action, site_code, domain, retain_until; waiting_dns
            // adds the four DNS lines (SPEC-custom-domain-fields §2), each in its own grammar
            for line in r.lines().skip(1) {
                let w: Vec<&str> = line.split(' ').collect();
                let ok = match w[..] {
                    ["push_id", v] if push => {
                        v.len() == 32
                            && v.bytes()
                                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                    }
                    ["files_added" | "files_replaced" | "files_removed" | "files_kept"
                    | "files_put_back", v]
                        if push =>
                    {
                        (1..=10).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_digit())
                    }
                    ["overwrite", v] if push => matches!(v, "existing" | "new"),
                    ["active", v] if push => matches!(v, "yes" | "no"),
                    ["reload", v] if push => matches!(v, "ok" | "not_ready"),
                    ["check", v] if push => matches!(v, "ok" | "restored" | "undone"),
                    ["expires_at", v] if login => {
                        (1..=20).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_digit())
                    }
                    ["action" | "site_code" | "domain" | "retain_until", v] => {
                        v.len() <= 64
                            && v.bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b"-.:".contains(&b))
                    }
                    ["dns_target", v] if st == "waiting_dns" => v
                        .parse::<std::net::Ipv4Addr>()
                        .is_ok_and(|ip| ip.to_string() == v),
                    ["dns_names", v] if st == "waiting_dns" => {
                        let n: Vec<&str> = v.split(',').collect();
                        n.len() <= 2 && n.iter().all(|d| aib_cloud::edge::valid_domain(d))
                    }
                    ["verify_txt_name", v] if st == "waiting_dns" => v
                        .strip_prefix("_ez2-verify.")
                        .is_some_and(aib_cloud::edge::valid_domain),
                    ["verify_txt_value", v] if st == "waiting_dns" => token_ok(v),
                    _ => false,
                };
                if ok {
                    out.push_str(line);
                    out.push('\n');
                }
            }
        }
    }
    out.push_str(&stop_code(at, op, &st));
    Ok(out)
}

/// The store path for a plan (tests edit a stored plan through it).
#[cfg(test)]
pub fn plan_path(at: OpPlace, plan_id: &str) -> std::path::PathBuf {
    at.store.join("plans").join(plan_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    struct Dirs {
        base: PathBuf,
    }
    impl Drop for Dirs {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.base);
        }
    }

    fn me() -> u32 {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata("/proc/self")
            .or_else(|_| std::fs::metadata("."))
            .map_or(0, |m| m.uid())
    }

    fn mkdir(p: &Path, mode: u32) {
        std::fs::create_dir_all(p).unwrap();
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    fn write(p: &Path, t: &str) {
        std::fs::write(p, t).unwrap();
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o644)).unwrap();
    }

    /// A store, an etc with owners / zone / switch, all owned by the test's user under a 0755
    /// chain (the temporary folder's parents are checked by read_host_policy, so the base is
    /// made under the current directory's target folder).
    fn dirs(enabled: bool) -> Dirs {
        let base = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!(
                "ez2-siteops-{}-{:08x}",
                std::process::id(),
                getrandom::u32().unwrap()
            ));
        mkdir(&base, 0o755);
        for s in ["store", "store/plans", "store/consumed", "store/ops"] {
            mkdir(&base.join(s), 0o700);
        }
        mkdir(&base.join("results"), 0o755);
        mkdir(&base.join("etc/owners"), 0o755);
        mkdir(&base.join("etc/site-create-zones"), 0o755);
        write(
            &base.join("etc/site-create-zones/acmetrade"),
            "sonar-inc.dev\n",
        );
        if enabled {
            write(&base.join("etc/site-ops-enabled"), "");
        }
        Dirs { base }
    }

    fn place(d: &Dirs) -> (PathBuf, PathBuf, PathBuf, PathBuf) {
        (
            d.base.join("store"),
            d.base.join("results"),
            d.base.join("etc"),
            d.base.join("etc/site-ops-enabled"),
        )
    }

    /// A worker that records each start and, given the store, what was on disk at that moment.
    struct Starts(std::cell::RefCell<Vec<String>>, bool, Option<PathBuf>);
    impl Worker for Starts {
        fn start(&self, op: &str) -> Result<(), ()> {
            // 08de5 REVIEW M1: the plan is consumed under this operation before any start
            if let Some(store) = &self.2 {
                let marked = std::fs::read_dir(store.join("consumed"))
                    .unwrap()
                    .flatten()
                    .any(|e| {
                        std::fs::read_to_string(e.path()).unwrap_or_default() == format!("{op}\n")
                    });
                assert!(marked, "reason: dispatch_consumed_before_start");
                assert!(
                    store.join("ops").join(op).exists(),
                    "reason: dispatch_op_recorded_before_start"
                );
            }
            self.0.borrow_mut().push(op.into());
            if self.1 {
                Ok(())
            } else {
                Err(())
            }
        }
    }

    fn key() -> (p256::ecdsa::SigningKey, String) {
        use base64::Engine;
        use sha2::Digest;
        let sk = p256::ecdsa::SigningKey::from_slice(&[7u8; 32]).unwrap();
        let pt = sk.verifying_key().to_encoded_point(false);
        let raw = pt.as_bytes();
        let line = format!(
            "0123456789abcdef p256 {} sha256:{}\n",
            base64::engine::general_purpose::STANDARD.encode(raw),
            hex(&sha2::Sha256::digest(raw))
        );
        (sk, line)
    }

    fn sign(sk: &p256::ecdsa::SigningKey, out: &str, tenant: &str) -> String {
        use base64::Engine;
        use p256::ecdsa::signature::Signer;
        let f = |k: &str| {
            out.lines()
                .find_map(|l| l.strip_prefix(&format!("{k} ")))
                .unwrap()
                .to_owned()
        };
        let payload = format!(
            "ez2-site-op-v1\n{tenant}\n{}\n{}\n{}\n{}\n{}\n{}\n",
            f("serial"),
            f("action"),
            f("target"),
            f("plan_sha256"),
            f("nonce"),
            f("expires_at")
        );
        let sig: p256::ecdsa::Signature = sk.sign(payload.as_bytes());
        let b = base64::engine::general_purpose::STANDARD.encode(sig.to_der().as_bytes());
        format!(r#"{{"plan_id":"{}","signature":"{b}"}}"#, f("plan_id"))
    }

    fn tenant<'a>() -> Tenant<'a> {
        Tenant {
            name: "acmetrade",
            serial: "0123456789abcdef",
            sites: vec![("abcdefgh", "shop.sonar-inc.dev")],
            taken_domains: vec!["shop.sonar-inc.dev"],
        }
    }

    macro_rules! at {
        ($p:expr) => {
            OpPlace {
                store: &$p.0,
                results: &$p.1,
                etc: &$p.2,
                enabled: &$p.3,
                root_uid: me(),
                store_uid: me(),
                // the test folders sit under a user's tree: the file itself is checked, not its parents
                read_policy: |p, uid, max| read_small(p, uid, max as u64),
            }
        };
    }

    const NOW: u64 = 1_796_130_000;

    #[test]
    fn closed_switch_refuses_every_write_action() {
        let d = dirs(false);
        let p = place(&d);
        let at = at!(p);
        let t = tenant();
        assert!(
            plan(at, &t, "create", "new.sonar-inc.dev", NOW).is_err(),
            "reason: closed_plan"
        );
        assert!(
            apply(
                at,
                &t,
                r#"{"plan_id":"00","signature":"AA=="}"#,
                NOW,
                &Starts(Default::default(), true, None)
            )
            .is_err(),
            "reason: closed_apply"
        );
        assert_eq!(
            std::fs::read_dir(d.base.join("store/plans"))
                .unwrap()
                .count(),
            0,
            "reason: closed_nothing_stored"
        );
    }

    #[test]
    fn plan_sign_apply_runs_once_and_a_retry_gets_the_same_operation() {
        let d = dirs(true);
        let p = place(&d);
        let at = at!(p);
        let t = tenant();
        let (sk, line) = key();
        write(&d.base.join("etc/owners/acmetrade"), &line);
        let out = plan(at, &t, "create", "new.sonar-inc.dev", NOW).unwrap();
        let req = sign(&sk, &out, "acmetrade");
        let w = Starts(Default::default(), true, Some(d.base.join("store")));
        let a1 = apply(at, &t, &req, NOW + 5, &w).unwrap();
        assert!(
            a1.starts_with("operation ") && a1.ends_with(" queued\n"),
            "reason: first_apply_queued {a1}"
        );
        // the same request again, even after the plan expired: same id, the worker not started again
        let a2 = apply(at, &t, &req, NOW + PLAN_SECS + 60, &w).unwrap();
        assert_eq!(a1, a2, "reason: retry_same_operation");
        assert_eq!(w.0.borrow().len(), 1, "reason: worker_started_once");
        let op = a1.split(' ').nth(1).unwrap();
        assert_eq!(
            status(at, &t, op, NOW).unwrap(),
            format!("operation {op} queued\n"),
            "reason: status_queued"
        );
        // another serial of the same tenant cannot read it
        let other = Tenant {
            serial: "fedcba9876543210",
            ..tenant()
        };
        assert!(
            status(at, &other, op, NOW).is_err(),
            "reason: status_other_serial"
        );
    }

    /// 08de5 REVIEW M2: a second plan for the same new name is refused while the first
    /// operation is not over, whatever its nonce; once the first failed, the table decides.
    #[test]
    fn a_second_plan_for_a_target_in_progress_is_refused() {
        let d = dirs(true);
        let p = place(&d);
        let at = at!(p);
        let t = tenant();
        let (sk, line) = key();
        write(&d.base.join("etc/owners/acmetrade"), &line);
        let w = Starts(Default::default(), true, Some(d.base.join("store")));
        let first = plan(at, &t, "create", "new.sonar-inc.dev", NOW).unwrap();
        let a = apply(at, &t, &sign(&sk, &first, "acmetrade"), NOW + 1, &w).unwrap();
        let op = a.split(' ').nth(1).unwrap().to_owned();
        let second = plan(at, &t, "create", "new.sonar-inc.dev", NOW + 2).unwrap();
        let req2 = sign(&sk, &second, "acmetrade");
        assert!(
            apply(at, &t, &req2, NOW + 3, &w).is_err(),
            "reason: busy_target_refused"
        );
        // another name is not held up
        let other = plan(at, &t, "create", "two.sonar-inc.dev", NOW + 2).unwrap();
        assert!(
            apply(at, &t, &sign(&sk, &other, "acmetrade"), NOW + 3, &w).is_ok(),
            "reason: other_target_free"
        );
        // the root worker says the first failed: the second plan may go
        write(&d.base.join("results").join(&op), "failed\n");
        assert!(
            apply(at, &t, &req2, NOW + 4, &w).is_ok(),
            "reason: after_failed_free"
        );
        assert_eq!(w.0.borrow().len(), 3, "reason: three_starts");
        // 08de5 re-review L5: an operation record that cannot be read holds every target
        let d2 = dirs(true);
        let p2 = place(&d2);
        let at2 = at!(p2);
        write(&d2.base.join("etc/owners/acmetrade"), &line);
        std::fs::write(
            d2.base.join("store/ops").join(new_op_id(NOW).unwrap()),
            "x\n",
        )
        .unwrap();
        let fresh = plan(at2, &t, "create", "three.sonar-inc.dev", NOW).unwrap();
        assert!(
            apply(
                at2,
                &t,
                &sign(&sk, &fresh, "acmetrade"),
                NOW + 1,
                &Starts(Default::default(), true, Some(d2.base.join("store")))
            )
            .is_err(),
            "reason: unreadable_record_busy"
        );
    }

    #[test]
    fn unreadable_operation_or_missing_plan_blocks_dispatch() {
        let d = dirs(true);
        let p = place(&d);
        let at = at!(p);
        let store = d.base.join("store");
        let op = "20261201T120000Z-000000ab";
        let record_path = store.join("ops").join(op);
        std::fs::create_dir(&record_path).unwrap();
        assert!(
            busy(at, "create", "new.sonar-inc.dev"),
            "reason: unreadable_operation_busy"
        );
        std::fs::remove_dir(&record_path).unwrap();
        let id = "ab".repeat(32);
        write(
            &record_path,
            &format!("{op}\nacmetrade\n0123456789abcdef\n{id}\n"),
        );
        assert!(
            busy(at, "create", "new.sonar-inc.dev"),
            "reason: missing_plan_busy"
        );
    }

    /// 08de5 REVIEW L2: a plan consumed but with no operation record (the gate stopped in
    /// between) answers needs_recovery on a retry, and its status is readable.
    #[test]
    fn a_consumed_plan_without_a_record_answers_needs_recovery() {
        let d = dirs(true);
        let p = place(&d);
        let at = at!(p);
        let t = tenant();
        let (sk, line) = key();
        write(&d.base.join("etc/owners/acmetrade"), &line);
        let out = plan(at, &t, "create", "new.sonar-inc.dev", NOW).unwrap();
        let id = out
            .lines()
            .next()
            .unwrap()
            .strip_prefix("plan_id ")
            .unwrap();
        let op = new_op_id(NOW).unwrap();
        assert!(matches!(
            replay::consume(&d.base.join("store/consumed"), id, &op),
            Ok(replay::Consumption::New)
        ));
        let w = Starts(Default::default(), true, None);
        let a = apply(at, &t, &sign(&sk, &out, "acmetrade"), NOW + 1, &w).unwrap();
        assert_eq!(
            a,
            format!("operation {op} needs_recovery\ncode worker_not_started\n"),
            "reason: crash_gap_needs_recovery"
        );
        assert_eq!(
            status(at, &t, &op, NOW).unwrap(),
            format!("operation {op} needs_recovery\ncode worker_not_started\n"),
            "reason: crash_gap_status"
        );
        assert!(w.0.borrow().is_empty(), "reason: crash_gap_no_start");
    }

    #[test]
    fn refused_plans_and_applies() {
        let d = dirs(true);
        let p = place(&d);
        let at = at!(p);
        let t = tenant();
        let (sk, line) = key();
        write(&d.base.join("etc/owners/acmetrade"), &line);
        // outside the zone, the zone itself, two levels, a taken name, an archive of a code not mine
        for (a, x) in [
            ("create", "x.example.com"),
            ("create", "sonar-inc.dev"),
            ("create", "a.b.sonar-inc.dev"),
            ("create", "shop.sonar-inc.dev"),
            ("archive", "zzzzzzzz"),
            ("remove", "abcdefgh"),
        ] {
            assert!(
                plan(at, &t, a, x, NOW).is_err(),
                "reason: plan_refused {a} {x}"
            );
        }
        let out = plan(at, &t, "archive", "abcdefgh", NOW).unwrap();
        assert!(
            out.contains("retention_days 30\n") && out.contains("domain shop.sonar-inc.dev\n"),
            "reason: archive_plan_words"
        );
        let w = Starts(Default::default(), true, None);
        // expired
        let req = sign(&sk, &out, "acmetrade");
        assert!(
            apply(at, &t, &req, NOW + PLAN_SECS, &w).is_err(),
            "reason: expired"
        );
        // signed for another tenant's text
        let out2 = plan(at, &t, "archive", "abcdefgh", NOW + 1).unwrap();
        assert!(
            apply(at, &t, &sign(&sk, &out2, "other"), NOW + 2, &w).is_err(),
            "reason: other_tenant_signature"
        );
        // a request with an extra field / the plan id of nothing stored
        assert!(
            apply(
                at,
                &t,
                &sign(&sk, &out2, "acmetrade").replace('}', r#","tenant":"x"}"#),
                NOW + 2,
                &w
            )
            .is_err(),
            "reason: extra_field"
        );
        assert!(
            apply(
                at,
                &t,
                &format!(
                    r#"{{"plan_id":"{}","signature":"MEQCIA=="}}"#,
                    "ab".repeat(32)
                ),
                NOW + 2,
                &w
            )
            .is_err(),
            "reason: unknown_plan"
        );
        // another serial presenting this plan
        let other = Tenant {
            serial: "fedcba9876543210",
            ..tenant()
        };
        assert!(
            apply(at, &other, &sign(&sk, &out2, "acmetrade"), NOW + 2, &w).is_err(),
            "reason: other_serial"
        );
        // the site left the table between planning and applying
        let gone = Tenant {
            sites: vec![],
            ..tenant()
        };
        assert!(
            apply(at, &gone, &sign(&sk, &out2, "acmetrade"), NOW + 2, &w).is_err(),
            "reason: site_gone"
        );
        assert!(w.0.borrow().is_empty(), "reason: refused_no_start");
        // a stored plan edited after planning: the id no longer matches
        let id = out2
            .lines()
            .next()
            .unwrap()
            .strip_prefix("plan_id ")
            .unwrap();
        let pp = plan_path(at, id);
        let edited = std::fs::read_to_string(&pp)
            .unwrap()
            .replace("abcdefgh", "bbcdefgh");
        std::fs::remove_file(&pp).unwrap();
        std::fs::write(&pp, edited).unwrap();
        std::fs::set_permissions(&pp, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert!(
            apply(at, &t, &sign(&sk, &out2, "acmetrade"), NOW + 2, &w).is_err(),
            "reason: edited_plan"
        );
    }

    #[test]
    fn a_worker_that_cannot_start_leaves_needs_recovery_and_the_plan_used() {
        let d = dirs(true);
        let p = place(&d);
        let at = at!(p);
        let t = tenant();
        let (sk, line) = key();
        write(&d.base.join("etc/owners/acmetrade"), &line);
        let out = plan(at, &t, "create", "new.sonar-inc.dev", NOW).unwrap();
        let req = sign(&sk, &out, "acmetrade");
        let w = Starts(Default::default(), false, None);
        let a = apply(at, &t, &req, NOW + 1, &w).unwrap();
        assert!(
            a.ends_with(" needs_recovery\ncode worker_not_started\n"),
            "reason: nostart_needs_recovery {a}"
        );
        assert_eq!(
            apply(at, &t, &req, NOW + 2, &w).unwrap(),
            a,
            "reason: nostart_retry_same"
        );
        assert_eq!(w.0.borrow().len(), 1, "reason: nostart_started_once");
    }

    /// The random parts pinned as in fixtures/site-ops/README.md; every other byte as answered.
    fn pinned(out: &str) -> String {
        out.lines()
            .map(|l| match l.split_once(' ') {
                Some((k @ ("plan_id" | "plan_sha256"), _)) => format!("{k} {}\n", "11".repeat(32)),
                Some(("nonce", _)) => format!("nonce {}\n", "22".repeat(32)),
                // a custom domain's TXT value (base64url, 22): capitals kept, as aibd must
                Some(("verify_txt_value", _)) => "verify_txt_value AbCdEf0123456789_-xyzQ\n".into(),
                Some(("operation", rest)) => match rest.split_once(' ') {
                    Some((_, state)) => format!("operation 20261201T130000Z-0123abcd {state}\n"),
                    None => format!("{l}\n"),
                },
                _ => format!("{l}\n"),
            })
            .collect()
    }

    /// f163c M1 (12-02): the gate's own plan / apply / status answers are the files aibd's tests
    /// parse (crates/aibd/src/site_op_sign.rs, site_op_web.rs); the status answers are read from
    /// the root worker's own result files (site_operation_worker tests pin those).
    #[test]
    fn answers_are_the_shared_fixtures_aibd_reads() {
        let d = dirs(true);
        let p = place(&d);
        let at = at!(p);
        let t = tenant();
        let (sk, line) = key();
        write(&d.base.join("etc/owners/acmetrade"), &line);
        let create = plan(at, &t, "create", "new.sonar-inc.dev", NOW).unwrap();
        assert_eq!(
            pinned(&create),
            include_str!("../fixtures/site-ops/plan-create.txt"),
            "reason: fixture_plan_create"
        );
        let archive = plan(at, &t, "archive", "abcdefgh", NOW).unwrap();
        assert_eq!(
            pinned(&archive),
            include_str!("../fixtures/site-ops/plan-archive.txt"),
            "reason: fixture_plan_archive"
        );
        mkdir(&d.base.join("etc").join(crate::gate::ARCHIVED_DIR), 0o755);
        write(
            &d.base
                .join("etc")
                .join(crate::gate::ARCHIVED_DIR)
                .join("abcdefgh"),
            "archived\n",
        );
        let remove = plan(at, &t, "remove", "abcdefgh", NOW).unwrap();
        assert_eq!(
            pinned(&remove),
            include_str!("../fixtures/site-ops/plan-remove.txt"),
            "reason: fixture_plan_remove"
        );
        let w = Starts(Default::default(), true, None);
        let a = apply(at, &t, &sign(&sk, &remove, "acmetrade"), NOW + 1, &w).unwrap();
        assert_eq!(
            pinned(&a),
            include_str!("../fixtures/site-ops/apply-remove.txt"),
            "reason: fixture_apply_remove"
        );
        let op = a.split(' ').nth(1).unwrap();
        for (result, want, why) in [
            (
                include_str!("../fixtures/site-ops/result-remove-succeeded.txt"),
                include_str!("../fixtures/site-ops/status-remove-succeeded.txt"),
                "reason: fixture_status_remove_succeeded",
            ),
            (
                include_str!("../fixtures/site-ops/result-remove-needs-recovery.txt"),
                include_str!("../fixtures/site-ops/status-remove-needs-recovery.txt"),
                "reason: fixture_status_remove_needs_recovery",
            ),
            (
                include_str!("../fixtures/site-ops/result-remove-failed.txt"),
                include_str!("../fixtures/site-ops/status-remove-failed.txt"),
                "reason: fixture_status_remove_failed",
            ),
            // aeb5c #944 M: the push lines pass the gate as the worker wrote them; aibd's
            // site_push tests read these status files, not the result files
            (
                include_str!("../fixtures/site-ops/result-push-succeeded.txt"),
                include_str!("../fixtures/site-ops/status-push-succeeded.txt"),
                "reason: fixture_status_push_succeeded",
            ),
            (
                include_str!("../fixtures/site-ops/result-push-undo-succeeded.txt"),
                include_str!("../fixtures/site-ops/status-push-undo-succeeded.txt"),
                "reason: fixture_status_push_undo_succeeded",
            ),
            (
                include_str!("../fixtures/site-ops/result-login-link-succeeded.txt"),
                include_str!("../fixtures/site-ops/status-login-link-succeeded.txt"),
                "reason: fixture_status_login_link_succeeded",
            ),
        ] {
            write(&d.base.join("results").join(op), result);
            assert_eq!(pinned(&status(at, &t, op, NOW + 2).unwrap()), want, "{why}");
        }
    }

    /// The push lines pass only for a push / push-undo result: a remove result that carried
    /// them (or anything else) keeps its four closed words (aeb5c #944 M, 18992).
    #[test]
    fn push_lines_pass_for_a_push_result_only() {
        let d = dirs(true);
        let p = place(&d);
        let at = at!(p);
        let t = tenant();
        let (sk, line) = key();
        write(&d.base.join("etc/owners/acmetrade"), &line);
        mkdir(&d.base.join("etc").join(crate::gate::ARCHIVED_DIR), 0o755);
        write(
            &d.base
                .join("etc")
                .join(crate::gate::ARCHIVED_DIR)
                .join("abcdefgh"),
            "archived\n",
        );
        let remove = plan(at, &t, "remove", "abcdefgh", NOW).unwrap();
        let w = Starts(Default::default(), true, None);
        let a = apply(at, &t, &sign(&sk, &remove, "acmetrade"), NOW + 1, &w).unwrap();
        let op = a.split(' ').nth(1).unwrap();
        let tail = "push_id 44444444444444444444444444444444\nfiles_kept 1\nreload ok\ncheck ok\n";
        write(
            &d.base.join("results").join(op),
            &format!("succeeded\naction remove\nsite_code abcdefgh\n{tail}"),
        );
        let s = status(at, &t, op, NOW + 2).unwrap();
        assert!(
            !s.contains("push_id") && !s.contains("check"),
            "reason: push_lines_leak {s}"
        );
        write(
            &d.base.join("results").join(op),
            &format!("succeeded\naction push\nsite_code abcdefgh\n{tail}"),
        );
        let s = status(at, &t, op, NOW + 2).unwrap();
        assert!(s.ends_with(tail), "reason: push_lines_kept {s}");
        // a line out of its grammar is dropped, the rest still pass
        write(
            &d.base.join("results").join(op),
            "succeeded\naction push\npush_id 4444\nfiles_kept 1x\nreload maybe\ncheck ok\n",
        );
        let s = status(at, &t, op, NOW + 2).unwrap();
        assert!(
            s.ends_with("action push\ncheck ok\n"),
            "reason: push_line_grammar {s}"
        );
    }

    /// A signed login link's result says until when the link works; no other result carries
    /// that line past the gate (SPEC-site-login-card r8).
    #[test]
    fn expires_at_passes_for_a_login_link_result_only() {
        let d = dirs(true);
        let p = place(&d);
        let at = at!(p);
        let t = tenant();
        let (sk, line) = key();
        write(&d.base.join("etc/owners/acmetrade"), &line);
        mkdir(&d.base.join("etc").join(crate::gate::ARCHIVED_DIR), 0o755);
        write(
            &d.base
                .join("etc")
                .join(crate::gate::ARCHIVED_DIR)
                .join("abcdefgh"),
            "archived\n",
        );
        let remove = plan(at, &t, "remove", "abcdefgh", NOW).unwrap();
        let w = Starts(Default::default(), true, None);
        let a = apply(at, &t, &sign(&sk, &remove, "acmetrade"), NOW + 1, &w).unwrap();
        let op = a.split(' ').nth(1).unwrap();
        let results = d.base.join("results").join(op);
        write(
            &results,
            "succeeded\naction login-link\ndomain shop.example.test\nexpires_at 1800000600\n",
        );
        let s = status(at, &t, op, NOW + 2).unwrap();
        assert!(
            s.ends_with("action login-link\ndomain shop.example.test\nexpires_at 1800000600\n"),
            "reason: login_expires_at {s}"
        );
        for other in [
            "succeeded\naction remove\nexpires_at 1800000600\n",
            "succeeded\naction login-link\nexpires_at 18000006x0\n",
            "succeeded\naction login-link\nexpires_at \n",
        ] {
            write(&results, other);
            let s = status(at, &t, op, NOW + 2).unwrap();
            assert!(!s.contains("expires_at"), "reason: expires_at_kept {s}");
        }
    }

    #[test]
    fn op_ids_have_the_replay_shape() {
        let id = new_op_id(1_796_130_000).unwrap();
        assert!(op_id_ok(&id), "{id}");
        assert_eq!(&id[..16], "20261201T130000Z");
        assert_eq!(utc(951_782_400).0, 2000); // 2000-02-29
        assert_eq!((utc(951_782_400).1, utc(951_782_400).2), (2, 29));
    }

    // ---- an owner's own domain (SPEC-custom-domain-fields-6770f-1202 §1) ----

    /// `dirs(true)` plus the three things an own domain needs: the tenant's policy `on`, the
    /// entry address, the gate's token folder.
    fn own_dirs() -> Dirs {
        let d = dirs(true);
        mkdir(&d.base.join("store").join(TOKENS_DIR), 0o700);
        mkdir(&d.base.join("etc").join(CUSTOM_POLICY_DIR), 0o755);
        write(
            &d.base.join("etc").join(CUSTOM_POLICY_DIR).join("acmetrade"),
            "on\n",
        );
        write(&d.base.join("etc").join(DNS_TARGET_FILE), "203.0.113.7\n");
        d
    }

    fn line<'a>(out: &'a str, k: &str) -> &'a str {
        out.lines()
            .find_map(|l| l.strip_prefix(&format!("{k} ")))
            .unwrap_or_else(|| panic!("no {k} in {out}"))
    }

    /// f163c M1 for the custom domain (08de5 12-02): the gate's own with_www plan is the file
    /// aibd's parse_plan reads after ez2_host::clean (fixtures/site-ops/README.md).
    #[test]
    fn own_domain_plan_is_the_shared_fixture_aibd_reads() {
        let d = own_dirs();
        let p = place(&d);
        let at = at!(p);
        let out = plan_with(
            at,
            &tenant(),
            "create",
            "own.example",
            Some("with_www"),
            NOW,
        )
        .unwrap();
        assert_eq!(
            pinned(&out),
            include_str!("../fixtures/site-ops/plan-create-own.txt"),
            "reason: fixture_plan_create_own"
        );
    }

    #[test]
    fn own_root_domain_plan_answers_www_and_the_four_dns_lines_and_signs_the_www_mode() {
        let d = own_dirs();
        let p = place(&d);
        let at = at!(p);
        let t = tenant();
        let out = plan_with(at, &t, "create", "own.example", Some("with_www"), NOW)
            .expect("reason: own_with_www_planned");
        let keys: Vec<&str> = out.lines().map(|l| l.split(' ').next().unwrap()).collect();
        assert_eq!(
            keys[8..],
            [
                "www_mode",
                "dns_target",
                "dns_names",
                "verify_txt_name",
                "verify_txt_value"
            ],
            "reason: own_plan_line_order"
        );
        assert_eq!(line(&out, "www_mode"), "with_www", "reason: own_www_line");
        assert_eq!(
            line(&out, "dns_target"),
            "203.0.113.7",
            "reason: own_target"
        );
        assert_eq!(
            line(&out, "dns_names"),
            "own.example,www.own.example",
            "reason: own_names_with_www"
        );
        assert_eq!(
            line(&out, "verify_txt_name"),
            "_ez2-verify.own.example",
            "reason: own_txt_name"
        );
        assert!(
            token_ok(line(&out, "verify_txt_value")),
            "reason: own_token_shape"
        );
        // the stored plan (the text the signed id hashes) has the www mode as its ninth line
        let id = line(&out, "plan_id");
        let stored = std::fs::read_to_string(plan_path(at, id)).unwrap();
        assert_eq!(
            stored.lines().nth(8),
            Some("with_www"),
            "reason: own_www_signed"
        );
        let s = Stored::parse(&stored).expect("reason: own_stored_parses");
        assert_eq!(s.www.as_deref(), Some("with_www"));
        assert_eq!(s.id(), id, "reason: own_id_is_hash");
        let other = Stored {
            www: Some("apex_only".into()),
            ..s
        };
        assert_ne!(other.id(), id, "reason: own_www_changes_id");
        // apex_only: one name; a subdomain: www_mode none, its own name only
        let out = plan_with(at, &t, "create", "brand.com.tw", Some("apex_only"), NOW)
            .expect("reason: own_apex_only_planned");
        assert_eq!(
            line(&out, "dns_names"),
            "brand.com.tw",
            "reason: own_apex_only_names"
        );
        let out = plan_with(at, &t, "create", "shop.brand.com.tw", None, NOW)
            .expect("reason: own_sub_planned");
        assert_eq!(line(&out, "www_mode"), "none", "reason: own_sub_none");
        assert_eq!(line(&out, "dns_names"), "shop.brand.com.tw");
        // the platform zone's plan is unchanged: eight lines, no www
        let out = plan_with(at, &t, "create", "new.sonar-inc.dev", None, NOW)
            .expect("reason: zone_still_planned");
        assert_eq!(out.lines().count(), 8, "reason: zone_plan_eight_lines");
    }

    #[test]
    fn own_domain_token_is_kept_for_a_day_then_renewed() {
        let d = own_dirs();
        let p = place(&d);
        let at = at!(p);
        let t = tenant();
        let tok = |now| {
            let out = plan_with(at, &t, "create", "own.example", Some("apex_only"), now).unwrap();
            line(&out, "verify_txt_value").to_owned()
        };
        let a = tok(NOW);
        assert_eq!(
            tok(NOW + TOKEN_SECS - 1),
            a,
            "reason: token_same_within_a_day"
        );
        let b = tok(NOW + TOKEN_SECS);
        assert_ne!(b, a, "reason: token_renewed_after_a_day");
        assert_eq!(tok(NOW + TOKEN_SECS + 5), b, "reason: renewed_token_kept");
        // another domain of the same tenant has its own value
        let out = plan_with(at, &t, "create", "else.example", Some("apex_only"), NOW).unwrap();
        assert_ne!(
            line(&out, "verify_txt_value"),
            b,
            "reason: token_per_domain"
        );
    }

    #[test]
    fn own_domain_refusals_name_their_code() {
        let d = own_dirs();
        let p = place(&d);
        let at = at!(p);
        let mut t = tenant();
        // 3e53b M1: this tenant's own row holds the name; another tenant's (only waiting,
        // in no `site-domains`) does not
        t.sites.push(("usedcode", "used.example"));
        t.taken_domains.push("waits.example");
        assert!(
            plan_with(at, &t, "create", "waits.example", Some("apex_only"), NOW).is_ok(),
            "reason: m1_gate_other_waiting_not_held"
        );
        // control: exactly what the table holds is planned
        let at47 = format!("{}.example", "a".repeat(39));
        assert_eq!(at47.len(), crate::gate::DOMAIN_MAX);
        assert!(
            plan_with(at, &t, "create", &at47, Some("apex_only"), NOW).is_ok(),
            "reason: own_domain_47_ok"
        );
        // another tenant's live domain: parent and child are both taken
        mkdir(&d.base.join("etc").join(VERIFIED_DIR), 0o755);
        write(
            &d.base.join("etc").join(VERIFIED_DIR).join("theirs.example"),
            "other\n",
        );
        write(
            &d.base
                .join("etc")
                .join(VERIFIED_DIR)
                .join("deep.mine.example"),
            "other\n",
        );
        // this tenant's own live domain does not stop it
        write(
            &d.base.join("etc").join(VERIFIED_DIR).join("ours.example"),
            "acmetrade\n",
        );
        for (dom, www, code) in [
            ("203.0.113.9", None, "domain_ip_literal"),
            ("com.tw", None, "domain_public_suffix"),
            ("a.b.sonar-inc.dev", None, "domain_platform_zone"),
            ("sonar-inc.dev", Some("with_www"), "domain_platform_zone"),
            ("new.sonar-inc.dev", Some("with_www"), "www_mode_not_root"),
            ("*.own.example", None, "domain_shape"),
            ("xn--fsqu00a.example", Some("apex_only"), "domain_shape"),
            ("Own.example", Some("apex_only"), "domain_shape"),
            ("own.example", None, "www_mode_required"),
            ("shop.own.example", Some("with_www"), "www_mode_not_root"),
            ("used.example", Some("apex_only"), "dns_name_taken"),
            // 08de5 05:53: one past what the table holds (gate::DOMAIN_MAX 47)
            (
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.example",
                Some("apex_only"),
                "domain_shape",
            ),
            ("theirs.example", Some("apex_only"), "domain_taken"),
            ("shop.theirs.example", None, "domain_taken"),
            ("mine.example", Some("apex_only"), "domain_taken"),
        ] {
            assert_eq!(
                plan_with(at, &t, "create", dom, www, NOW),
                Err(Some(code)),
                "reason: own_refused {dom} {code}"
            );
        }
        // (ANS-s6-platform-block) the platform's own domains, once listed: never an owner's
        assert!(
            plan_with(at, &t, "create", "ourpage.example", Some("apex_only"), NOW).is_ok(),
            "reason: platform_unlisted_ok"
        );
        let cloud = d.base.join("ez2-cloud");
        mkdir(&cloud, 0o755);
        write(&cloud.join("platform-domains"), "# ours\nourpage.example\n");
        for (dom, www) in [
            ("ourpage.example", Some("apex_only")),
            ("shop.ourpage.example", None),
        ] {
            assert_eq!(
                plan_with(at, &t, "create", dom, www, NOW),
                Err(Some("domain_platform_zone")),
                "reason: platform_listed {dom}"
            );
        }
        // a list there that does not read whole refuses everything
        write(&cloud.join("platform-domains"), "https://x.example\n");
        assert_eq!(
            plan_with(at, &t, "create", "fine.example", Some("apex_only"), NOW),
            Err(None),
            "reason: platform_list_bad"
        );
        std::fs::remove_file(cloud.join("platform-domains")).unwrap();
        // positive control beside the refusals: the tenant's own live domain's child plans
        assert!(
            plan_with(at, &t, "create", "shop.ours.example", None, NOW).is_ok(),
            "reason: own_ok_beside_refusals"
        );
        // not a known mode ⇒ the plain refusal
        assert_eq!(
            plan_with(at, &t, "create", "own.example", Some("both"), NOW),
            Err(None),
            "reason: own_unknown_mode"
        );
        // archive / remove never take a www word
        assert_eq!(
            plan_with(at, &t, "archive", "abcdefgh", Some("none"), NOW),
            Err(None),
            "reason: archive_no_www"
        );
    }

    /// 3e53b L10 (ebab8 06:03): a platform-zone name the table cannot hold is refused at
    /// planning with the own domain's code; 47 is planned.
    #[test]
    fn platform_name_over_the_table_is_refused_at_plan() {
        let d = own_dirs();
        let p = place(&d);
        let at = at!(p);
        let t = tenant();
        let at47 = format!("{}.sonar-inc.dev", "a".repeat(33));
        assert_eq!(at47.len(), crate::gate::DOMAIN_MAX);
        assert!(
            plan_with(at, &t, "create", &at47, None, NOW).is_ok(),
            "reason: platform_47_ok"
        );
        let at48 = format!("{}.sonar-inc.dev", "a".repeat(34));
        assert_eq!(
            plan_with(at, &t, "create", &at48, None, NOW),
            Err(Some("domain_shape")),
            "reason: platform_48_shape"
        );
    }

    #[test]
    fn own_domain_needs_the_policy_the_entry_address_and_the_token_folder() {
        let d = own_dirs();
        let p = place(&d);
        let at = at!(p);
        let t = tenant();
        let go = || plan_with(at, &t, "create", "own.example", Some("apex_only"), NOW);
        assert!(go().is_ok(), "reason: own_control_ok");
        let pol = d.base.join("etc").join(CUSTOM_POLICY_DIR).join("acmetrade");
        write(&pol, "off\n");
        assert_eq!(
            go(),
            Err(Some("custom_domain_off")),
            "reason: own_policy_off"
        );
        std::fs::remove_file(&pol).unwrap();
        assert_eq!(
            go(),
            Err(Some("custom_domain_off")),
            "reason: own_policy_missing"
        );
        write(&pol, "on\n");
        assert!(go().is_ok(), "reason: own_policy_back");
        let tgt = d.base.join("etc").join(DNS_TARGET_FILE);
        for bad in [
            "10.0.0.7\n",
            "203.0.113.07\n",
            "203.0.113.7",
            "own.example\n",
        ] {
            write(&tgt, bad);
            assert_eq!(go(), Err(None), "reason: own_bad_target {bad:?}");
        }
        std::fs::remove_file(&tgt).unwrap();
        assert_eq!(go(), Err(None), "reason: own_no_target");
        write(&tgt, "203.0.113.7\n");
        assert!(go().is_ok(), "reason: own_target_back");
        let toks = d.base.join("store").join(TOKENS_DIR);
        std::fs::set_permissions(&toks, std::fs::Permissions::from_mode(0o770)).unwrap();
        assert_eq!(go(), Err(None), "reason: own_token_dir_group_open");
        std::fs::set_permissions(&toks, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(go().is_ok(), "reason: own_token_dir_back");
    }

    #[test]
    fn own_domain_apply_rechecks_the_policy_under_the_lock_then_starts_the_worker() {
        let d = own_dirs();
        let p = place(&d);
        let at = at!(p);
        let t = tenant();
        let (sk, owner) = key();
        write(&d.base.join("etc/owners/acmetrade"), &owner);
        let w = Starts(Default::default(), true, Some(d.base.join("store")));
        // the policy turned off between planning and applying ⇒ refused, nothing started
        let out = plan_with(at, &t, "create", "own.example", Some("apex_only"), NOW).unwrap();
        let pol = d.base.join("etc").join(CUSTOM_POLICY_DIR).join("acmetrade");
        write(&pol, "off\n");
        assert!(
            apply(at, &t, &sign(&sk, &out, "acmetrade"), NOW + 1, &w).is_err(),
            "reason: own_apply_policy_off"
        );
        assert!(w.0.borrow().is_empty(), "reason: own_policy_off_no_worker");
        // another tenant went live with the parent meanwhile ⇒ refused
        write(&pol, "on\n");
        let out = plan_with(at, &t, "create", "shop.own.example", None, NOW).unwrap();
        mkdir(&d.base.join("etc").join(VERIFIED_DIR), 0o755);
        write(
            &d.base.join("etc").join(VERIFIED_DIR).join("own.example"),
            "other\n",
        );
        assert!(
            apply(at, &t, &sign(&sk, &out, "acmetrade"), NOW + 1, &w).is_err(),
            "reason: own_apply_parent_taken"
        );
        assert!(w.0.borrow().is_empty(), "reason: own_taken_no_worker");
        // control: a free own domain signed the same way starts the worker
        let out = plan_with(at, &t, "create", "free.example", Some("with_www"), NOW).unwrap();
        let ans = apply(at, &t, &sign(&sk, &out, "acmetrade"), NOW + 1, &w)
            .expect("reason: own_apply_ok");
        assert_eq!(w.0.borrow().len(), 1, "reason: own_worker_started");
        let op = ans
            .lines()
            .next()
            .unwrap()
            .split(' ')
            .nth(1)
            .unwrap()
            .to_owned();
        // the worker's waiting_dns result is answered with its four DNS lines, nothing else
        std::fs::write(
            d.base.join("results").join(&op),
            "waiting_dns\naction create\nsite_code abcd2345\ndomain free.example\n\
             dns_target 203.0.113.7\ndns_names free.example,www.free.example\n\
             verify_txt_name _ez2-verify.free.example\nverify_txt_value AbCdEf0123456789_-xyzA\n\
             vmid 137\n",
        )
        .unwrap();
        let st = status(at, &t, &op, NOW).unwrap();
        assert_eq!(
            st,
            format!(
                "operation {op} waiting_dns\naction create\nsite_code abcd2345\ndomain free.example\n\
                 dns_target 203.0.113.7\ndns_names free.example,www.free.example\n\
                 verify_txt_name _ez2-verify.free.example\nverify_txt_value AbCdEf0123456789_-xyzA\n"
            ),
            "reason: own_status_waiting_dns_lines"
        );
        // a stop says its code word; a code that is not a word is left out
        std::fs::write(
            d.base.join("results").join(&op),
            "failed\ncode dns_not_reaching\n",
        )
        .unwrap();
        assert_eq!(
            status(at, &t, &op, NOW).unwrap(),
            format!("operation {op} failed\ncode dns_not_reaching\n"),
            "reason: status_failed_code"
        );
        std::fs::write(d.base.join("results").join(&op), "failed\ncode Bad word\n").unwrap();
        assert_eq!(
            status(at, &t, &op, NOW).unwrap(),
            format!("operation {op} failed\n"),
            "reason: status_failed_code_filtered"
        );
    }

    #[test]
    fn root_is_the_registrable_domain_itself() {
        for r in ["own.example", "brand.com.tw", "ez2.pm", "a.co.uk"] {
            assert!(is_root(r), "reason: root {r}");
        }
        for n in [
            "www.own.example",
            "com.tw",
            "shop.brand.com.tw",
            "co.uk",
            "example",
        ] {
            assert!(!is_root(n), "reason: not_root {n}");
        }
    }

    /// ebab8 05:19 / 05:24 (08de5's finding): a stop carries its one code word on the status and
    /// on the same plan applied again; a code that is not one word is left out; no other state
    /// carries a code; the worker's own result wins over the gate's mark.
    #[test]
    fn a_stop_answers_its_code_on_status_and_on_apply_again() {
        let d = dirs(true);
        let p = place(&d);
        let at = at!(p);
        let t = tenant();
        let (sk, owner) = key();
        write(&d.base.join("etc/owners/acmetrade"), &owner);
        let out = plan(at, &t, "create", "new.sonar-inc.dev", NOW).unwrap();
        let req = sign(&sk, &out, "acmetrade");
        let w = Starts(Default::default(), true, None);
        let a = apply(at, &t, &req, NOW + 1, &w).unwrap();
        let op = a.split(' ').nth(1).unwrap().to_owned();
        let res = d.base.join("results").join(&op);
        for (file, want) in [
            (
                "failed\ncode quota_exceeded\n",
                "failed\ncode quota_exceeded\n",
            ),
            (
                "needs_recovery\ncode open_stopped\n",
                "needs_recovery\ncode open_stopped\n",
            ),
            ("failed\ncode Bad Word\n", "failed\n"),
            ("failed\ncode ../x\n", "failed\n"),
            ("failed\n", "failed\n"),
            // f163c L: root ran and stopped without a word: never "not started"
            (
                "needs_recovery\n",
                "needs_recovery\ncode recovery_no_code\n",
            ),
            ("running\ncode quota_exceeded\n", "running\n"),
        ] {
            std::fs::write(&res, file).unwrap();
            assert_eq!(
                status(at, &t, &op, NOW).unwrap(),
                format!("operation {op} {want}"),
                "reason: status_code {file:?}"
            );
            assert_eq!(
                apply(at, &t, &req, NOW + 2, &w).unwrap(),
                format!("operation {op} {want}"),
                "reason: apply_again_code {file:?}"
            );
        }
        // a success carries its result lines and no code
        std::fs::write(
            &res,
            "succeeded\naction create\nsite_code abcd2345\ncode x\n",
        )
        .unwrap();
        assert_eq!(
            status(at, &t, &op, NOW).unwrap(),
            format!("operation {op} succeeded\naction create\nsite_code abcd2345\n"),
            "reason: success_no_code"
        );
    }

    /// f163c L (12-02): no result from root and no `.nostart` stays `queued` only up to
    /// [`QUEUED_LIMIT_SECS`] from the record; then `needs_recovery` + `code worker_silent`,
    /// worked out (nothing written), and the target stays held. `.nostart` still answers
    /// `worker_not_started`.
    #[test]
    fn a_queued_operation_past_the_limit_answers_worker_silent() {
        let d = dirs(true);
        let p = place(&d);
        let at = at!(p);
        let t = tenant();
        let (sk, owner) = key();
        write(&d.base.join("etc/owners/acmetrade"), &owner);
        let out = plan(at, &t, "create", "new.sonar-inc.dev", NOW).unwrap();
        let req = sign(&sk, &out, "acmetrade");
        let w = Starts(Default::default(), true, None);
        let a = apply(at, &t, &req, NOW + 1, &w).unwrap();
        let op = a.split(' ').nth(1).unwrap().to_owned();
        let rec = d.base.join("store/ops").join(&op);
        let at_rec = std::fs::metadata(&rec)
            .unwrap()
            .modified()
            .unwrap()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let limit = at_rec + QUEUED_LIMIT_SECS;
        assert_eq!(
            status(at, &t, &op, limit - 1).unwrap(),
            format!("operation {op} queued\n"),
            "reason: silent_not_before_limit"
        );
        assert_eq!(
            status(at, &t, &op, limit).unwrap(),
            format!("operation {op} needs_recovery\ncode worker_silent\n"),
            "reason: silent_at_limit"
        );
        assert_eq!(
            apply(at, &t, &req, limit, &w).unwrap(),
            format!("operation {op} needs_recovery\ncode worker_silent\n"),
            "reason: silent_apply_again"
        );
        assert!(
            !d.base
                .join("store/ops")
                .join(format!("{op}.nostart"))
                .exists(),
            "reason: silent_writes_nothing"
        );
        assert!(
            busy(at, "create", "new.sonar-inc.dev"),
            "reason: silent_still_holds_target"
        );
        // a result from root after all wins over the limit
        std::fs::write(d.base.join("results").join(&op), "running\n").unwrap();
        assert_eq!(
            status(at, &t, &op, limit + 999).unwrap(),
            format!("operation {op} running\n"),
            "reason: silent_result_wins"
        );
        // marked not started: its own word, whenever asked
        std::fs::remove_file(d.base.join("results").join(&op)).unwrap();
        write(
            &d.base.join("store/ops").join(format!("{op}.nostart")),
            "nostart\n",
        );
        assert_eq!(
            status(at, &t, &op, limit + 999).unwrap(),
            format!("operation {op} needs_recovery\ncode worker_not_started\n"),
            "reason: nostart_word_kept"
        );
    }

    // ---- site-dns-check (§3) ----

    struct Fake {
        /// per resolver: Some(values seen) or None = error
        cf: Option<Vec<&'static str>>,
        gg: Option<Vec<&'static str>>,
        /// A answers both resolvers agree on, per name
        a: Vec<(&'static str, Vec<&'static str>)>,
    }

    impl Look for Fake {
        fn txt(&self, _d: &str, tok: &str) -> crate::dns_check::TxtCheckResult {
            let side = |s: &Option<Vec<&str>>| s.as_ref().map(|v| v.contains(&tok));
            let (c, g) = (side(&self.cf), side(&self.gg));
            let err = || Some(crate::dns_check::DnsQueryError::DnsRcode(2));
            crate::dns_check::TxtCheckResult {
                ok: c == Some(true) && g == Some(true),
                cloudflare_ok: c == Some(true),
                google_ok: g == Some(true),
                any_value: [&self.cf, &self.gg]
                    .iter()
                    .any(|s| s.as_ref().is_some_and(|v| !v.is_empty())),
                cloudflare_err: if c.is_none() { err() } else { None },
                google_err: if g.is_none() { err() } else { None },
            }
        }
        fn addr(&self, d: &str) -> crate::dns_check::AddrCheckResult {
            let a: Vec<String> = self
                .a
                .iter()
                .find(|(n, _)| *n == d)
                .map(|(_, v)| v.iter().map(|s| (*s).to_owned()).collect())
                .unwrap_or_default();
            crate::dns_check::AddrCheckResult {
                both_ok: !a.is_empty(),
                cloudflare: None,
                google: None,
                common_a: a,
                common_aaaa: Vec::new(),
                cloudflare_err: None,
                google_err: None,
            }
        }
    }

    /// An own domain planned and applied with `www`, its row in the tenant's table; the token.
    fn opened_own(d: &Dirs, domain: &'static str, www: &str) -> String {
        let p = place(d);
        let at = at!(p);
        let (sk, owner) = key();
        write(&d.base.join("etc/owners/acmetrade"), &owner);
        mkdir(&d.base.join("store").join(CHECKS_DIR), 0o700);
        let out = plan_with(at, &tenant(), "create", domain, Some(www), NOW).unwrap();
        let w = Starts(Default::default(), true, None);
        apply(at, &tenant(), &sign(&sk, &out, "acmetrade"), NOW + 1, &w).unwrap();
        line(&out, "verify_txt_value").to_owned()
    }

    fn with_row<'a>(domain: &'a str) -> Tenant<'a> {
        let mut t = tenant();
        t.sites.push(("cdefghij", domain));
        t.taken_domains.push(domain);
        t
    }

    #[test]
    fn dns_check_tells_txt_and_a_apart_and_a_is_only_a_hint() {
        let d = own_dirs();
        let tok = opened_own(&d, "own.example", "with_www");
        let tok: &'static str = Box::leak(tok.into_boxed_str());
        let p = place(&d);
        let at = at!(p);
        let t = with_row("own.example");
        let both = |v: Vec<&'static str>| (Some(v.clone()), Some(v));
        let mut now = NOW + 100;
        let mut ask = |cf, gg, a| {
            now += CHECK_EVERY_SECS;
            dns_check(at, &t, "own.example", now, &Fake { cf, gg, a }).unwrap()
        };
        let ours = vec![
            ("own.example", vec!["203.0.113.7"]),
            ("www.own.example", vec!["203.0.113.7"]),
        ];
        // all set: txt ok, a ok, ready
        let (cf, gg) = both(vec![tok]);
        let out = ask(cf, gg, ours.clone());
        assert!(out.starts_with("domain own.example\nstate waiting_dns\ntxt_ok yes\na_ok yes\nready yes\nlive no\nchecked_at "), "reason: dns_all_set {out}");
        // the www name not pointed yet
        let (cf, gg) = both(vec![tok]);
        let out = ask(cf, gg, vec![("own.example", vec!["203.0.113.7"])]);
        assert!(
            out.contains("a_ok no\na_names_missing www.own.example\nready no\n"),
            "reason: dns_www_missing {out}"
        );
        // behind the owner's own proxy: A is someone else's, still ready (A2: a hint only)
        let (cf, gg) = both(vec![tok]);
        let out = ask(
            cf,
            gg,
            vec![
                ("own.example", vec!["198.51.100.1"]),
                ("www.own.example", vec!["198.51.100.1"]),
            ],
        );
        assert!(
            out.contains(
                "txt_ok yes\na_ok no\na_names_missing own.example,www.own.example\nready yes\n"
            ),
            "reason: dns_proxied_ready {out}"
        );
        // txt reasons
        for (cf, gg, why) in [
            (Some(vec![]), Some(vec![]), "missing"),
            (
                Some(vec!["nope-nope-nope-nope-1"]),
                Some(vec![]),
                "wrong_value",
            ),
            (Some(vec![tok]), Some(vec![]), "one_resolver"),
            (None, None, "resolver_error"),
        ] {
            let out = ask(cf, gg, ours.clone());
            assert!(
                out.contains(&format!("txt_ok no\ntxt_why {why}\n")) && out.contains("ready no\n"),
                "reason: dns_txt_why {why} {out}"
            );
        }
    }

    #[test]
    fn dns_check_is_for_the_tenants_own_domains_only_and_rate_limited() {
        let d = own_dirs();
        let _ = opened_own(&d, "own.example", "apex_only");
        let p = place(&d);
        let at = at!(p);
        let fake = Fake {
            cf: Some(vec![]),
            gg: Some(vec![]),
            a: vec![],
        };
        // not in the table, a platform zone site, never applied
        assert_eq!(
            dns_check(at, &tenant(), "own.example", NOW, &fake),
            Err(Some("not_registered")),
            "reason: dns_not_in_table"
        );
        assert_eq!(
            dns_check(at, &tenant(), "shop.sonar-inc.dev", NOW, &fake),
            Err(Some("not_registered")),
            "reason: dns_zone_site"
        );
        let t2 = with_row("else.example");
        assert_eq!(
            dns_check(at, &t2, "else.example", NOW, &fake),
            Err(Some("not_registered")),
            "reason: dns_never_applied"
        );
        // control, then too fast within 10 s, fine after
        let t = with_row("own.example");
        assert!(
            dns_check(at, &t, "own.example", NOW, &fake).is_ok(),
            "reason: dns_control"
        );
        assert_eq!(
            dns_check(at, &t, "own.example", NOW + CHECK_EVERY_SECS - 1, &fake),
            Err(Some("too_fast")),
            "reason: dns_too_fast"
        );
        assert!(
            dns_check(at, &t, "own.example", NOW + CHECK_EVERY_SECS, &fake).is_ok(),
            "reason: dns_after_wait"
        );
        // the hourly limit per tenant
        let hour = NOW - NOW % 3600;
        std::fs::write(
            d.base.join("store").join(CHECKS_DIR).join("acmetrade.hour"),
            format!("{hour} {CHECKS_PER_HOUR}\n"),
        )
        .unwrap();
        assert_eq!(
            dns_check(at, &t, "own.example", NOW + 100, &fake),
            Err(Some("too_fast")),
            "reason: dns_hour_limit"
        );
        // the next hour starts again
        assert!(
            dns_check(at, &t, "own.example", hour + 3600, &fake).is_ok(),
            "reason: dns_next_hour"
        );
        // live: no TXT asked, state running
        mkdir(&d.base.join("etc").join(VERIFIED_DIR), 0o755);
        write(
            &d.base.join("etc").join(VERIFIED_DIR).join("own.example"),
            "acmetrade\n",
        );
        let out = dns_check(at, &t, "own.example", hour + 3700, &fake).unwrap();
        assert!(
            out.contains("state running\ntxt_ok yes\n") && out.contains("live yes\n"),
            "reason: dns_live {out}"
        );
        // no checks folder ⇒ the plain refusal
        std::fs::remove_dir_all(d.base.join("store").join(CHECKS_DIR)).unwrap();
        assert_eq!(
            dns_check(at, &t, "own.example", hour + 3800, &fake),
            Err(None),
            "reason: dns_no_folder"
        );
    }

    // ---- golive plan (§4.1) ----

    #[test]
    fn golive_plans_only_an_own_site_waiting_for_dns_and_signs_its_domain() {
        let d = own_dirs();
        let _ = opened_own(&d, "own.example", "apex_only");
        let p = place(&d);
        let at = at!(p);
        let t = with_row("own.example");
        let out = plan(at, &t, "golive", "cdefghij", NOW + 5).expect("reason: golive_planned");
        assert!(
            out.contains("\naction golive\ntarget cdefghij\n")
                && out.ends_with("domain own.example\nstate waiting_dns\n"),
            "reason: golive_plan_lines {out}"
        );
        // 08de5 r2: the go-live plan aibd signs is this shared fixture (site_op_sign reads it)
        let fx = pinned(&out);
        assert_eq!(
            fx,
            include_str!("../fixtures/site-ops/plan-golive.txt"),
            "reason: fixture_plan_golive"
        );
        let stored = std::fs::read_to_string(plan_path(at, line(&out, "plan_id"))).unwrap();
        assert_eq!(
            stored.lines().nth(8),
            Some("own.example"),
            "reason: golive_domain_signed"
        );
        // a platform zone site, a code not ours, an own site never applied: refused
        assert!(
            plan(at, &t, "golive", "abcdefgh", NOW + 5).is_err(),
            "reason: golive_zone_site"
        );
        assert!(
            plan(at, &t, "golive", "zzzzzzzz", NOW + 5).is_err(),
            "reason: golive_unknown"
        );
        let t2 = {
            let mut x = with_row("own.example");
            x.sites.push(("bcdefghi", "else.example"));
            x
        };
        assert!(
            plan(at, &t2, "golive", "bcdefghi", NOW + 5).is_err(),
            "reason: golive_not_opened"
        );
        // live already, or archived: refused
        mkdir(&d.base.join("etc").join(VERIFIED_DIR), 0o755);
        write(
            &d.base.join("etc").join(VERIFIED_DIR).join("own.example"),
            "acmetrade\n",
        );
        assert!(
            plan(at, &t, "golive", "cdefghij", NOW + 5).is_err(),
            "reason: golive_live"
        );
        std::fs::remove_file(d.base.join("etc").join(VERIFIED_DIR).join("own.example")).unwrap();
        mkdir(&d.base.join("etc").join(crate::gate::ARCHIVED_DIR), 0o755);
        write(
            &d.base
                .join("etc")
                .join(crate::gate::ARCHIVED_DIR)
                .join("cdefghij"),
            "archived\n",
        );
        assert!(
            plan(at, &t, "golive", "cdefghij", NOW + 5).is_err(),
            "reason: golive_archived"
        );
        std::fs::remove_file(
            d.base
                .join("etc")
                .join(crate::gate::ARCHIVED_DIR)
                .join("cdefghij"),
        )
        .unwrap();
        assert!(
            plan(at, &t, "golive", "cdefghij", NOW + 5).is_ok(),
            "reason: golive_control_back"
        );
    }

    // ---- one site, one operation at a time (f163c dispatch L1, 216d5 L6; ebab8 12-03 11:32) ----

    /// a: an archive of a site not over yet holds the site for a go-live and a removal (any
    /// action on a site code); another site is free; once root says the archive failed, the
    /// go-live may go.
    #[test]
    fn an_unfinished_archive_holds_its_site_for_a_golive() {
        let d = own_dirs();
        let _ = opened_own(&d, "own.example", "apex_only");
        let p = place(&d);
        let at = at!(p);
        let t = with_row("own.example");
        let (sk, _) = key();
        let w = Starts(Default::default(), true, None);
        let arch = plan(at, &t, "archive", "cdefghij", NOW + 5).unwrap();
        let gol = plan(at, &t, "golive", "cdefghij", NOW + 5).unwrap();
        let a = apply(at, &t, &sign(&sk, &arch, "acmetrade"), NOW + 6, &w).unwrap();
        let op = a
            .strip_prefix("operation ")
            .and_then(|r| r.strip_suffix(" queued\n"))
            .unwrap_or_else(|| panic!("reason: archive_queued {a}"))
            .to_owned();
        assert!(
            apply(at, &t, &sign(&sk, &gol, "acmetrade"), NOW + 7, &w).is_err(),
            "reason: open_archive_refuses_golive"
        );
        assert!(
            busy(at, "remove", "cdefghij") && busy(at, "golive", "cdefghij"),
            "reason: open_archive_holds_the_code"
        );
        assert!(
            !busy(at, "golive", "bcdefghi") && !busy(at, "archive", "abcdefgh"),
            "reason: other_code_free"
        );
        write(&d.base.join("results").join(&op), "failed\n");
        assert!(
            apply(at, &t, &sign(&sk, &gol, "acmetrade"), NOW + 8, &w).is_ok(),
            "reason: archive_over_golive_goes"
        );
        assert_eq!(w.0.borrow().len(), 2, "reason: archive_golive_started");
    }

    /// c (216d5 L6): a plan consumed with no record yet (the gate stopped between the two)
    /// holds its target for another plan; once it is answered (needs_recovery) it still
    /// holds; root's failed frees it. Another target is never held.
    #[test]
    fn a_consumed_plan_without_a_record_holds_its_target() {
        let d = dirs(true);
        let p = place(&d);
        let at = at!(p);
        let t = tenant();
        let (sk, owner) = key();
        write(&d.base.join("etc/owners/acmetrade"), &owner);
        let first = plan(at, &t, "create", "new.sonar-inc.dev", NOW).unwrap();
        let op = new_op_id(NOW).unwrap();
        assert!(matches!(
            replay::consume(&d.base.join("store/consumed"), line(&first, "plan_id"), &op),
            Ok(replay::Consumption::New)
        ));
        assert!(
            busy(at, "create", "new.sonar-inc.dev"),
            "reason: orphan_consumed_busy"
        );
        assert!(
            !busy(at, "create", "two.sonar-inc.dev"),
            "reason: orphan_other_target_free"
        );
        let w = Starts(Default::default(), true, None);
        let second = plan(at, &t, "create", "new.sonar-inc.dev", NOW + 1).unwrap();
        assert!(
            apply(at, &t, &sign(&sk, &second, "acmetrade"), NOW + 2, &w).is_err(),
            "reason: orphan_refuses_second_plan"
        );
        let back = apply(at, &t, &sign(&sk, &first, "acmetrade"), NOW + 3, &w).unwrap();
        assert!(
            back.contains(" needs_recovery\n") && busy(at, "create", "new.sonar-inc.dev"),
            "reason: orphan_answered_still_holds {back}"
        );
        write(&d.base.join("results").join(&op), "failed\n");
        assert!(
            !busy(at, "create", "new.sonar-inc.dev"),
            "reason: orphan_after_failed_free"
        );
        assert!(w.0.borrow().is_empty(), "reason: orphan_nothing_started");
    }

    /// d (216d5 N2, ebab8 12-03 11:32): an archive plan's domain and days are its ninth line,
    /// so the plan id the owner signs covers what the card says; the card's two lines are the
    /// stored ones; an archive plan without them no longer reads.
    #[test]
    fn an_archive_plan_signs_its_domain_and_days() {
        let d = dirs(true);
        let p = place(&d);
        let at = at!(p);
        let t = tenant();
        let out = plan(at, &t, "archive", "abcdefgh", NOW).unwrap();
        let id = line(&out, "plan_id");
        let stored = std::fs::read_to_string(plan_path(at, id)).unwrap();
        let ninth = format!("{} {}", line(&out, "domain"), line(&out, "retention_days"));
        assert_eq!(
            stored.lines().nth(8),
            Some(ninth.as_str()),
            "reason: archive_ninth_line {stored}"
        );
        assert_eq!(
            line(&out, "retention_days"),
            RETENTION_DAYS.to_string(),
            "reason: archive_card_days"
        );
        let s = Stored::parse(&stored).expect("reason: archive_parses");
        assert_eq!(s.id(), id, "reason: archive_id_is_hash");
        let days = Stored {
            retention_days: Some(RETENTION_DAYS + 1),
            ..s.clone()
        };
        assert_ne!(days.id(), id, "reason: archive_days_change_id");
        let dom = Stored {
            domain: Some("else.sonar-inc.dev".into()),
            ..s.clone()
        };
        assert_ne!(dom.id(), id, "reason: archive_domain_change_id");
        let old: String = stored.lines().take(8).map(|l| format!("{l}\n")).collect();
        assert!(
            Stored::parse(&old).is_none(),
            "reason: archive_old_plan_unread"
        );
        let no_days = stored.replace(&format!(" {RETENTION_DAYS}\n"), "\n");
        assert!(
            Stored::parse(&no_days).is_none(),
            "reason: archive_needs_days"
        );
    }

    /// f163c / 3e53b M1 on 59edd2926a: an archive stored by the gate before the ninth line
    /// (eight lines) holds only its own site while it is not over, and nothing once it is; an
    /// operation over holds nothing even when its plan is gone.
    #[test]
    fn an_old_archive_record_holds_only_its_site_and_only_until_over() {
        use sha2::Digest;
        let d = dirs(true);
        let p = place(&d);
        let at = at!(p);
        let store = d.base.join("store");
        let old = format!(
            "ez2-site-plan-v1\nacmetrade\n0123456789abcdef\narchive\nabcdefgh\n{}\n{NOW}\n{}\n",
            "22".repeat(32),
            NOW + 600
        );
        let id = hex(&sha2::Sha256::digest(old.as_bytes()));
        assert!(
            Stored::parse(&old).is_none(),
            "reason: old_archive_strict_unread"
        );
        write(&store.join("plans").join(&id), &old);
        let op = "20261202T120000Z-000000ab";
        write(
            &store.join("ops").join(op),
            &format!("{op}\nacmetrade\n0123456789abcdef\n{id}\n"),
        );
        // not over: its own site is held, nothing else
        assert!(
            busy(at, "golive", "abcdefgh") && busy(at, "remove", "abcdefgh"),
            "reason: old_archive_open_holds_its_site"
        );
        assert!(
            !busy(at, "create", "new.sonar-inc.dev") && !busy(at, "archive", "bcdefghi"),
            "reason: old_archive_open_holds_nothing_else"
        );
        // over: nothing held
        write(&d.base.join("results").join(op), "succeeded\n");
        assert!(
            !busy(at, "create", "new.sonar-inc.dev") && !busy(at, "golive", "abcdefgh"),
            "reason: old_archive_over_holds_nothing"
        );
        // over and its plan gone: still nothing held
        std::fs::remove_file(store.join("plans").join(&id)).unwrap();
        assert!(
            !busy(at, "create", "new.sonar-inc.dev"),
            "reason: over_without_plan_holds_nothing"
        );
    }
}
