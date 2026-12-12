// SPDX-License-Identifier: Apache-2.0
//! `aib-cloud-host site-op-run <operation_id>`: the root worker the gate starts (with
//! `sudo -n`, the one shape its sudoers line allows) after it consumed an owner's site plan
//! ([`crate::site_operation_dispatch`]). DISPATCH-acmetrade-subsites-parallel-216d5-1201,
//! CONTRACT-acmetrade-site-ops-216d5-1201, 08de5 REVIEW L1 (no worker ⇒ every operation
//! stays queued).
//!
//! The gate's store belongs to the gate account, so nothing in it is taken on its word:
//!
//! 1. The result file `results/<op>` is made new (`running`) before anything else: an
//!    operation is carried out once, whoever starts the worker again.
//! 2. The operation record, the plan, the consumption marker and the proof
//!    (`ops/<op>.proof`, `<plan_id> <signature hex>`) must all name each other: the record's
//!    plan id is the sha256 of the plan text, the marker holds this operation, the proof names
//!    this plan, and the operation id's own time lies inside the plan's life.
//! 3. The owner's Hello signature is verified again here, against root's own owner file and
//!    zone file (`/etc/ez2`), never the gate's copy.
//! 4. The gate identity is mapped to the site records' tenant by root's own one-line file
//!    `/etc/ez2/site-tenants/<gate identity>`; the target is checked again against root's
//!    tables (`/etc/ez2/customers`).
//! 5. Only then: `create` opens the site through the customer opening (E1,
//!    [`crate::sitecreaterun`]: the customer key's approval, the host lock, ct-mask2) and
//!    publishes the new container line in the tenant's table; `archive` stops and archives the
//!    site ([`crate::site_archive`]), which keeps the container.
//!
//! Every refusal before step 5 writes `failed` and changes nothing else. The result file's first
//! line is the state the gate's `site-op-status` reads (`running`, `succeeded`, `failed`,
//! `needs_recovery`); a success adds `action` / `site_code` / `domain` / `retain_until` lines,
//! any other state one `code <word>` line.

use std::io::Write;
use std::path::Path;

use aib_cloud_host::site_operation_proof as proof;

use crate::cardcall::{self, Planned};
use crate::gate::{self, TableRule};
use crate::site_operation_dispatch as d;

/// Root's customer tables (the gate reads the same folder).
pub const TABLES: &str = "/etc/ez2/customers";
/// Root's map from a gate identity to the site records' tenant (one line, `t-…`).
pub const SITE_TENANTS: &str = "site-tenants";
/// Root's host state folder (the gate reads parts of it).
pub const STATE: &str = "/var/lib/ez2-host-state";

/// Where the worker reads and writes; tests point it at scratch folders.
pub struct WorkPlace<'a> {
    /// the gate account's store (`plans/`, `consumed/`, `ops/`)
    pub store: &'a Path,
    /// root's results folder, read by the gate's `site-op-status`
    pub results: &'a Path,
    /// `/etc/ez2`: `owners/`, `site-create-zones/`, [`SITE_TENANTS`]
    pub etc: &'a Path,
    /// `/etc/ez2/customers`
    pub tables: &'a Path,
    pub store_uid: u32,
    pub root_uid: u32,
    /// reads a root policy file: [`proof::read_host_policy`] on the host
    pub read_policy: fn(&Path, u32, usize) -> Option<String>,
    /// Root's own clock (unix seconds): [`crate::probe::unix_now`] on the host; tests fix it.
    pub now: fn() -> u64,
    /// the gate account's push stage (owned by `store_uid`): a v2 push's package
    pub stage: &'a Path,
    /// root's host state folder (`site-pushes/<code>/` under it)
    pub state: &'a Path,
    /// whether the card behind the plan may still do it: [`crate::cardcall::planned_here`]
    pub card: fn(&Planned) -> Result<(), &'static str>,
}

/// How long after a plan's end its operation may still start (3e53b M1: the gate consumed it
/// before the end; the worker starts right after).
pub const START_GRACE_SECS: u64 = 120;

/// How an operation ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Done {
    /// result lines (`site_code`, `domain`, `retain_until`)
    Succeeded(Vec<(&'static str, String)>),
    /// stopped before anything was changed
    Failed(&'static str),
    /// something was changed and the rest could not be finished: a person looks
    NeedsRecovery(&'static str),
    /// an owner's own domain opened up to its licences and published, waiting for the owner's
    /// A and TXT records (SPEC-custom-domain-fields §2): its lines as for a success, plus the
    /// four DNS lines the page shows again
    WaitingDns(Vec<(&'static str, String)>),
}

/// What carries an operation out. [`HostDoes`] on the host; tests record.
pub trait Does {
    /// The card behind the operation, told before it is carried out: the host asks about it
    /// again once it holds its lock.
    fn for_card(&mut self, card: &Planned) {
        let _ = card;
    }
    /// Carry a checked v2 push out ([`crate::site_push_run::push`] on the host's container).
    /// Not wired ⇒ nothing changed.
    fn push(
        &mut self,
        state: &Path,
        job: &crate::site_push_run::PushJob,
        pkg: &crate::site_push_run::Package,
        push_id: &str,
        now: u64,
    ) -> Done {
        let _ = (state, job, pkg, push_id, now);
        Done::Failed("unavailable")
    }
    /// Take back a checked push ([`crate::site_push_run::undo`] on the host's container).
    /// Not wired ⇒ nothing changed.
    fn push_undo(&mut self, state: &Path, u: &crate::site_push_run::UndoJob) -> Done {
        let _ = (state, u);
        Done::Failed("unavailable")
    }
    /// Carry out one of the three on a customer's own access, its signature checked
    /// ([`crate::signedrun::check`]). Not wired ⇒ nothing changed.
    fn access(&mut self, signed: &crate::signedrun::Signed, op: &str) -> Done {
        let _ = (signed, op);
        Done::Failed("unavailable")
    }
    /// Open `domain` for the records' tenant `tenant`; publish it in `gate_tenant`'s table.
    fn create(&mut self, tenant: &str, gate_tenant: &str, domain: &str, op: &str) -> Done;
    /// Stop and archive the site behind container code `code` (the container is kept).
    fn archive(&mut self, tenant: &str, gate_tenant: &str, code: &str, op: &str) -> Done;
    /// Remove an archived site behind code `code` for good (container, records, DNS, licences).
    fn remove(&mut self, tenant: &str, gate_tenant: &str, code: &str, op: &str) -> Done;
    /// Open an owner's own `domain` up to its licences (no DNS of ours, no entry): published
    /// in `gate_tenant`'s table, [`Done::WaitingDns`]. Not carried out ⇒ nothing changed.
    /// Go-live step 0 (3e53b SPEC r1, plan A): the platform's own site blocks take only
    /// Cloudflare's source ranges, so publishing the entry address bypasses nothing. What
    /// keeps the entry from that, each naming its block; empty = guarded. `own_live`: the
    /// live own-domain sites (site code, domain) from the tables, the only blocks reached
    /// directly, and only under those names.
    fn shielded(&mut self, own_live: &[(String, String)]) -> Vec<String> {
        let _ = own_live;
        vec!["shield check not wired".to_owned()]
    }
    /// Root's own look at `_ez2-verify.<domain>` on both resolvers (never the gate's or the
    /// page's dns-check): `Err` = the code the page shows, nothing changed.
    fn txt_seen(&mut self, domain: &str, token: &str) -> Result<(), &'static str> {
        let _ = (domain, token);
        Err("unavailable")
    }
    /// Go-live is open ([`proof::GOLIVE_OPEN`]); test fakes that carry go-live out say yes.
    fn golive_open(&self) -> bool {
        proof::GOLIVE_OPEN
    }
    /// Put an own domain's site waiting for DNS on the entry (SPEC-custom-domain-fields §4.2):
    /// the one-time file fetched back through the owner's DNS, the entry block, the
    /// certificate, the outside health. Called with the name already claimed in
    /// `site-domains`. `Failed` ⇒ nothing of the entry left (the claim is given back).
    /// `own_live`: step 0's live own sites, for step 0 again once the one-time block is off.
    fn golive(
        &mut self,
        tenant: &str,
        gate_tenant: &str,
        go: &GoLive,
        own_live: &[(String, String)],
    ) -> Done {
        let _ = (tenant, gate_tenant, go, own_live);
        Done::Failed("unavailable")
    }
    /// `dns` = the four DNS lines read before anything (root's target, the gate's token).
    fn create_own(
        &mut self,
        tenant: &str,
        gate_tenant: &str,
        domain: &str,
        www: &str,
        dns: Vec<(&'static str, String)>,
    ) -> Done {
        let _ = (tenant, gate_tenant, domain, www, dns);
        Done::Failed("unavailable")
    }
}

/// What go-live needs, read by root before anything: the site, its names by the signed www
/// mode, the entry address, the TXT value the owner set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoLive {
    pub code: String,
    /// the host's site code of the row (`s-…`): the entry block's marker
    pub site: String,
    pub domain: String,
    pub names: Vec<String>,
    pub dns_target: String,
    pub token: String,
}

/// What was checked and may be carried out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub gate_tenant: String,
    pub serial: String,
    pub tenant: String,
    pub action: String,
    pub target: String,
    pub plan_id: String,
    /// `create` of an owner's own domain: the signed www mode
    pub www: Option<String>,
    /// `remove` / `golive`: the domain the owner signed (the plan's ninth line)
    pub domain: Option<String>,
}

/// Unix seconds of an operation id's own time (`YYYYMMDDTHHMMSSZ-…`).
pub fn op_time(op: &str) -> Option<u64> {
    if !d::op_id_ok(op) {
        return None;
    }
    let n = |a: usize, b: usize| op.get(a..b)?.parse::<i64>().ok();
    let (y, m, dd) = (n(0, 4)?, n(4, 6)?, n(6, 8)?);
    let (hh, mm, ss) = (n(9, 11)?, n(11, 13)?, n(13, 15)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&dd) || hh > 23 || mm > 59 || ss > 59 {
        return None;
    }
    // days from the civil date (Howard Hinnant's algorithm)
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + dd - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    u64::try_from(days * 86_400 + hh * 3600 + mm * 60 + ss).ok()
}

/// An operation's record as the gate left it and its plan's text: `(customer, serial, plan id,
/// text)`.
pub(crate) fn recorded(
    at: &WorkPlace,
    op: &str,
) -> Result<(String, String, String, String), &'static str> {
    let rec =
        d::read_small(&at.store.join("ops").join(op), at.store_uid, 512).ok_or("no_record")?;
    let l: Vec<&str> = rec.lines().collect();
    let [rop, gate_tenant, serial, plan_id] = l[..] else {
        return Err("bad_record");
    };
    if rop != op || rec != format!("{op}\n{gate_tenant}\n{serial}\n{plan_id}\n") {
        return Err("bad_record");
    }
    let text = d::read_small(
        &at.store.join("plans").join(plan_id),
        at.store_uid,
        d::PLAN_MAX,
    )
    .ok_or("no_plan")?;
    Ok((gate_tenant.into(), serial.into(), plan_id.into(), text))
}

/// The plan was consumed by this very operation and is still alive by root's clock: when its
/// signature is checked, and the signature.
pub(crate) fn alive(
    at: &WorkPlace,
    op: &str,
    plan_id: &str,
    issued: u64,
    expires: u64,
) -> Result<(u64, Vec<u8>), &'static str> {
    let marker = d::read_small(&at.store.join("consumed").join(plan_id), at.store_uid, 64)
        .ok_or("not_consumed")?;
    if marker != format!("{op}\n") {
        return Err("not_consumed");
    }
    let t = op_time(op).ok_or("bad_record")?;
    let now = (at.now)();
    if t < issued || t > expires || t > now {
        return Err("plan_expired");
    }
    // 3e53b M1: the operation id's time is the gate account's word; root's own clock decides
    // whether the plan is still alive, or a signed plan never applied could be run days later
    if now < issued || now > expires.saturating_add(START_GRACE_SECS) {
        return Err("plan_expired");
    }
    let proof_line = d::read_small(
        &at.store.join("ops").join(format!("{op}.proof")),
        at.store_uid,
        400,
    )
    .ok_or("no_proof")?;
    let der = proof_line
        .strip_suffix('\n')
        .and_then(|l| l.strip_prefix(plan_id))
        .and_then(|l| l.strip_prefix(' '))
        .and_then(unhex)
        .ok_or("bad_proof")?;
    // root's time; inside the start grace (checked above) at the plan's last second, since the
    // signature check itself refuses from the plan's end on
    Ok((now.min(expires.saturating_sub(1)), der))
}

/// Root's map from the gate's customer to the records' tenant.
pub(crate) fn records_tenant(at: &WorkPlace, gate_tenant: &str) -> Result<String, &'static str> {
    (at.read_policy)(
        &at.etc.join(SITE_TENANTS).join(gate_tenant),
        at.root_uid,
        64,
    )
    .and_then(|t| t.strip_suffix('\n').map(str::to_owned))
    .filter(|t| aib_cloud::site::valid_code(t))
    .ok_or("no_tenant")
}

/// Steps 2–4: every check, nothing changed. `Err` is the result code.
pub fn check(at: &WorkPlace, op: &str) -> Result<Job, &'static str> {
    let (gate_tenant, serial, plan_id, text) = recorded(at, op)?;
    let (gate_tenant, serial) = (gate_tenant.as_str(), serial.as_str());
    let s = d::Stored::parse(&text).ok_or("bad_plan")?;
    if s.id() != plan_id || s.tenant != gate_tenant || s.serial != serial {
        return Err("plan_changed");
    }
    let (verify_at, der) = alive(at, op, &plan_id, s.issued, s.expires)?;
    // root's own files from here
    let owner = (at.read_policy)(
        &at.etc.join("owners").join(gate_tenant),
        at.root_uid,
        proof::OWNER_FILE_MAX,
    )
    .ok_or("no_owner")?;
    let zone = (at.read_policy)(
        &at.etc.join("site-create-zones").join(gate_tenant),
        at.root_uid,
        254,
    )
    .and_then(|z| proof::parse_create_zone(&z).map(str::to_owned));
    let plan = s.proof_plan().ok_or("bad_plan")?;
    proof::verify(
        &plan,
        gate_tenant,
        serial,
        verify_at,
        &owner,
        zone.as_deref(),
        &der,
    )
    .map_err(|_| "forbidden")?;
    let tenant = records_tenant(at, gate_tenant)?;
    let rule = TableRule {
        owner_uid: at.root_uid,
        read_policy: at.read_policy,
    };
    let (mine, _) = gate::own_table(at.tables, gate_tenant, rule).ok_or("no_table")?;
    match s.action.as_str() {
        // an owner's own domain: root's own policy, deny list and other tenants' live
        // domains, as the gate checked them
        "create" if s.www.is_some() => {
            let place = d::OpPlace {
                store: at.store,
                results: at.results,
                etc: at.etc,
                enabled: at.etc,
                root_uid: at.root_uid,
                store_uid: at.store_uid,
                read_policy: at.read_policy,
            };
            if !d::own_policy_ok(place, gate_tenant, &s.target) {
                return Err("invalid_domain");
            }
            // 3e53b M1: another tenant's row waiting for its DNS does not hold the name (only
            // a live one does, checked above); this tenant's own row does
            if mine.iter().any(|c| c.domain == s.target) {
                return Err("already_used");
            }
            // 3e53b L6: another tenant's live row on the name (an old site, or one added by
            // hand, not in site-domains) stops it here, before a container is made
            if all_tables(at.tables, rule)
                .ok_or("no_table")?
                .iter()
                .any(|c| c.domain == s.target && c.mark == gate::Mark::Live)
            {
                return Err("already_used");
            }
        }
        "create" => {
            let z = zone.as_deref().ok_or("invalid_domain")?;
            if !proof::create_domain_allowed(&s.target, z) || s.target == z {
                return Err("invalid_domain");
            }
            if taken(at.tables, rule, &s.target).ok_or("no_table")? {
                return Err("already_used");
            }
        }
        "archive" => {
            let Some(row) = mine.iter().find(|c| c.code == s.target) else {
                return Err("forbidden");
            };
            if !archive_as_signed(&s, &row.domain) {
                return Err("state_changed");
            }
        }
        "golive" => {
            let Some(row) = mine.iter().find(|c| c.code == s.target) else {
                return Err("forbidden");
            };
            // 3e53b L9: only a row still waiting goes live (never a lost or a live one)
            if s.domain.as_deref() != Some(row.domain.as_str()) || row.mark != gate::Mark::Waiting {
                return Err("state_changed");
            }
            let place = d::OpPlace {
                store: at.store,
                results: at.results,
                etc: at.etc,
                enabled: at.etc,
                root_uid: at.root_uid,
                store_uid: at.store_uid,
                read_policy: at.read_policy,
            };
            let archived = (at.read_policy)(
                &at.etc.join(crate::gate::ARCHIVED_DIR).join(&s.target),
                at.root_uid,
                64,
            )
            .is_some();
            let live = (at.read_policy)(
                &at.etc.join(d::VERIFIED_DIR).join(&row.domain),
                at.root_uid,
                64,
            )
            .is_some();
            if archived || live || !d::own_policy_ok(place, gate_tenant, &row.domain) {
                return Err("state_changed");
            }
        }
        // root's own reading of its archived marker: a site that is not archived is refused
        // here too, whatever the gate let through
        "remove" => {
            let Some(row) = mine.iter().find(|c| c.code == s.target) else {
                return Err("forbidden");
            };
            // 3e53b M1: the domain the owner signed (through the plan id) is still the row's
            if s.domain.as_deref() != Some(row.domain.as_str()) {
                return Err("state_changed");
            }
            let mark = (at.read_policy)(
                &at.etc.join(crate::gate::ARCHIVED_DIR).join(&s.target),
                at.root_uid,
                64,
            );
            if mark.as_deref() != Some("archived\n") {
                return Err("not_archived");
            }
        }
        _ => return Err("bad_plan"),
    }
    Ok(Job {
        gate_tenant: gate_tenant.to_owned(),
        serial: serial.to_owned(),
        tenant,
        action: s.action,
        target: s.target,
        plan_id,
        www: s.www,
        domain: s.domain,
    })
}

// the days the card shows (and the owner signs) are the days the archive keeps (f163c N on
// 59edd2926a): one number, two crates' constants
const _: () = assert!(d::RETENTION_DAYS as u64 == crate::site_archive::RETAIN_DAYS);

/// 216d5 N2 (ebab8 12-03 11:32 d): an archive plan's ninth line — the domain and days the
/// owner signed — is still the row's domain and the days the archive keeps it.
fn archive_as_signed(s: &d::Stored, row_domain: &str) -> bool {
    s.domain.as_deref() == Some(row_domain)
        && s.retention_days.map(u64::from) == Some(crate::site_archive::RETAIN_DAYS)
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.is_empty() || !s.len().is_multiple_of(2) || s.len() > 300 {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| {
            let p = s.get(i..i + 2)?;
            p.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                .then(|| u8::from_str_radix(p, 16).ok())?
        })
        .collect()
}

/// A domain in any table (`None`: a table could not be read: refuse).
fn taken(tables: &Path, rule: TableRule, domain: &str) -> Option<bool> {
    Some(all_tables(tables, rule)?.iter().any(|c| c.domain == domain))
}

fn all_tables(tables: &Path, rule: TableRule) -> Option<Vec<gate::Ct>> {
    let mut all = Vec::new();
    for e in std::fs::read_dir(tables).ok()? {
        let name = e.ok()?.file_name();
        if let Some(c) = name.to_str().and_then(|n| n.strip_suffix(".list")) {
            all.extend(gate::read_table(tables, c, rule)?);
        }
    }
    Some(all)
}

/// Write `text` to `dir/name` through a new file in the same folder, synced, then renamed. Its
/// mode is `mode` whatever the umask is: a sheet run with 077 would else leave a file the gate's
/// account cannot read, and root, who reads it back, would not notice.
pub(crate) fn replace(dir: &Path, name: &str, text: &str, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let tmp = dir.join(format!(".{name}.new"));
    let _ = std::fs::remove_file(&tmp);
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(&tmp)?;
    f.set_permissions(std::fs::Permissions::from_mode(mode))?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    std::fs::rename(&tmp, dir.join(name))?;
    std::fs::File::open(dir)?.sync_all()
}

fn result_text(done: &Done, action: &str) -> String {
    match done {
        Done::Succeeded(lines) => {
            let mut t = format!("succeeded\naction {action}\n");
            for (k, v) in lines {
                t.push_str(&format!("{k} {v}\n"));
            }
            t
        }
        Done::Failed(c) => format!("failed\ncode {c}\n"),
        Done::NeedsRecovery(c) => format!("needs_recovery\ncode {c}\n"),
        Done::WaitingDns(lines) => {
            let mut t = format!("waiting_dns\naction {action}\n");
            for (k, v) in lines {
                t.push_str(&format!("{k} {v}\n"));
            }
            t
        }
    }
}

/// The four DNS lines of an own domain's job (§2): root's entry address, the names by the
/// signed www mode, the gate's current TXT value; `None` when one cannot be read.
fn own_dns(at: &WorkPlace, job: &Job) -> Option<Vec<(&'static str, String)>> {
    let place = d::OpPlace {
        store: at.store,
        results: at.results,
        etc: at.etc,
        enabled: at.etc,
        root_uid: at.root_uid,
        store_uid: at.store_uid,
        read_policy: at.read_policy,
    };
    let target = d::dns_target(place)?;
    let token = d::token_of(place, &job.gate_tenant, &job.target)?;
    let mut names = job.target.clone();
    match job.www.as_deref()? {
        "with_www" => names.push_str(&format!(",www.{}", job.target)),
        "apex_only" | "none" => {}
        _ => return None,
    }
    Some(vec![
        ("dns_target", target),
        ("dns_names", names),
        ("verify_txt_name", format!("_ez2-verify.{}", job.target)),
        ("verify_txt_value", token),
    ])
}

/// Go-live's inputs from root's files and the gate's (§4.2); `None` when one cannot be read.
fn go_live_of(at: &WorkPlace, job: &Job) -> Option<GoLive> {
    let place = d::OpPlace {
        store: at.store,
        results: at.results,
        etc: at.etc,
        enabled: at.etc,
        root_uid: at.root_uid,
        store_uid: at.store_uid,
        read_policy: at.read_policy,
    };
    let domain = job.domain.clone()?;
    let rule = TableRule {
        owner_uid: at.root_uid,
        read_policy: at.read_policy,
    };
    let (mine, _) = gate::own_table(at.tables, &job.gate_tenant, rule)?;
    let site = mine.iter().find(|c| c.code == job.target)?.site.clone();
    let www = d::opened_www(place, &job.gate_tenant, &domain)?;
    let mut names = vec![domain.clone()];
    if www == "with_www" {
        names.push(format!("www.{domain}"));
    }
    Some(GoLive {
        code: job.target.clone(),
        site,
        dns_target: d::dns_target(place)?,
        token: d::token_of(place, &job.gate_tenant, &domain)?,
        names,
        domain,
    })
}

pub(crate) fn op_place<'a>(at: &WorkPlace<'a>) -> d::OpPlace<'a> {
    d::OpPlace {
        store: at.store,
        results: at.results,
        etc: at.etc,
        enabled: at.etc,
        root_uid: at.root_uid,
        store_uid: at.store_uid,
        read_policy: at.read_policy,
    }
}

/// Go-live (SPEC-custom-domain-fields §4, 3e53b M2): the shield first, root's own TXT look,
/// then the name claimed in `site-domains` once (O_EXCL, under the tables lock, other
/// tenants' live parents and children looked at again), and only then the entry. A failed
/// entry gives the claim back; a carried-out one makes the row live, marks other tenants'
/// rows waiting on the name (or its parent / child) `lost` and drops the TXT value.
fn go_live(at: &WorkPlace, op: &str, job: &Job, go: &GoLive, does: &mut dyn Does) -> Done {
    // not before a live own site becomes a full record in the export list (ebab8 12:18 one):
    // nothing looked at, nothing claimed
    if !does.golive_open() {
        return Done::Failed("golive_not_ready");
    }
    // 0. never before the platform's own blocks take only Cloudflare (6c plan A): every
    // block but a live own domain's, each one named when it is not (ebab8 10:07 2)
    let Some(own) = own_live_codes(at) else {
        return Done::Failed("no_table");
    };
    let left = does.shielded(&own);
    if !left.is_empty() {
        eprintln!(
            "go-live {}: platform_not_shielded: {}",
            go.site,
            left.join(", ")
        );
        return Done::Failed("platform_not_shielded");
    }
    // 1. root looks itself
    if let Err(code) = does.txt_seen(&go.domain, &go.token) {
        return Done::Failed(code);
    }
    // 2. the name, once — and, under the same lock, the site still waiting for it (f163c
    // dispatch L1, ebab8 12-03 11:32 b): the checks before step 0 ran before any lock
    let lock = at.results.join(".tables.lock");
    let still = || golive_still_waiting(at, op, job);
    if let Err(code) = claim_domain(at, &lock, &job.gate_tenant, &go.domain, &still) {
        return Done::Failed(code);
    }
    // 3. the entry
    match does.golive(&job.tenant, &job.gate_tenant, go, &own) {
        Done::Succeeded(lines) => match settle_live(at, &lock, &job.gate_tenant, go) {
            Ok(()) => Done::Succeeded(lines),
            // live and claimed, the books not all written: a person finishes them
            Err(_) => Done::NeedsRecovery("golive_books"),
        },
        Done::Failed(code) => match give_back(at, &lock, &job.gate_tenant, &go.domain) {
            Ok(()) => Done::Failed(code),
            Err(_) => Done::NeedsRecovery("golive_claim_left"),
        },
        // something of the entry may be there: the claim stays, a person looks
        other => other,
    }
}

/// The live own-domain sites as (site code, domain): a live row of any table whose domain
/// has its `site-domains` record (only a go-live writes one). `None` when a table or the
/// folder cannot be read (then nothing counts as own, and go-live stops).
fn own_live_codes(at: &WorkPlace) -> Option<Vec<(String, String)>> {
    let rule = TableRule {
        owner_uid: at.root_uid,
        read_policy: at.read_policy,
    };
    let dir = at.etc.join(d::VERIFIED_DIR);
    let rows = all_tables(at.tables, rule)?;
    Some(own_live_of(&rows, |domain| {
        (at.read_policy)(&dir.join(domain), at.root_uid, 64).is_some()
    }))
}

/// [`own_live_codes`] over rows read: a row that is live and has its record, when every row
/// with its site code is that same live own row (3e53b M1: a code also on a waiting row,
/// another domain or a platform row is not left out). Sorted, once each.
fn own_live_of(rows: &[gate::Ct], has_record: impl Fn(&str) -> bool) -> Vec<(String, String)> {
    let own = |c: &gate::Ct| c.mark == gate::Mark::Live && has_record(&c.domain);
    let mut out: Vec<(String, String)> = rows
        .iter()
        .filter(|c| own(c))
        .filter(|c| {
            rows.iter()
                .filter(|o| o.site == c.site)
                .all(|o| own(o) && o.domain == c.domain)
        })
        .map(|c| (c.site.clone(), c.domain.clone()))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Go-live's own site, read again under the tables lock (the lock `unpublish` takes a removed
/// row out under): not archived (root's marker), its row still in the tenant's table with the
/// signed domain and waiting, and no other operation on the site not over yet. Anything else
/// is `state_changed`; a table or the gate's store that cannot be read is too (the tight side).
fn golive_still_waiting(at: &WorkPlace, op: &str, job: &Job) -> Result<(), &'static str> {
    let archived = (at.read_policy)(
        &at.etc.join(crate::gate::ARCHIVED_DIR).join(&job.target),
        at.root_uid,
        64,
    )
    .is_some();
    if archived {
        return Err("state_changed");
    }
    let rule = TableRule {
        owner_uid: at.root_uid,
        read_policy: at.read_policy,
    };
    let (mine, _) = gate::own_table(at.tables, &job.gate_tenant, rule).ok_or("state_changed")?;
    let waiting = mine.iter().any(|c| {
        c.code == job.target
            && job.domain.as_deref() == Some(c.domain.as_str())
            && c.mark == gate::Mark::Waiting
    });
    if !waiting || d::others_open(op_place(at), "golive", &job.target, op) {
        return Err("state_changed");
    }
    Ok(())
}

/// Write `site-domains/<domain>` = `<gate_tenant>\n` once: refused when `still` (run first,
/// under the lock) refuses, when the name, its parent or its child is another tenant's live
/// domain, or the record is already there.
fn claim_domain(
    at: &WorkPlace,
    lock: &Path,
    gate_tenant: &str,
    domain: &str,
    still: &dyn Fn() -> Result<(), &'static str>,
) -> Result<(), &'static str> {
    use std::os::unix::fs::OpenOptionsExt;
    let _held = take_lock(lock).ok_or("unavailable")?;
    still()?;
    if !d::own_policy_ok(op_place(at), gate_tenant, domain) {
        return Err("domain_taken");
    }
    let dir = at.etc.join(d::VERIFIED_DIR);
    match std::fs::create_dir(&dir) {
        Ok(()) => {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755))
                .map_err(|_| "unavailable")?;
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(_) => return Err("unavailable"),
    }
    let mut f = match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(dir.join(domain))
    {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Err("domain_taken"),
        Err(_) => return Err("unavailable"),
    };
    f.write_all(format!("{gate_tenant}\n").as_bytes())
        .and_then(|()| f.sync_all())
        .map_err(|_| "unavailable")?;
    // read back the way every reader reads it
    let back = (at.read_policy)(&dir.join(domain), at.root_uid, 64);
    if back.as_deref() != Some(format!("{gate_tenant}\n").as_str()) {
        return Err("unavailable");
    }
    Ok(())
}

/// Take back this tenant's own claim on `domain` (a go-live that put nothing on the entry).
fn give_back(
    at: &WorkPlace,
    lock: &Path,
    gate_tenant: &str,
    domain: &str,
) -> Result<(), &'static str> {
    let _held = take_lock(lock).ok_or("unavailable")?;
    let p = at.etc.join(d::VERIFIED_DIR).join(domain);
    match (at.read_policy)(&p, at.root_uid, 64) {
        Some(t) if t == format!("{gate_tenant}\n") => {
            std::fs::remove_file(&p).map_err(|_| "unavailable")
        }
        // not ours (or gone): nothing of ours to give back
        _ => Err("unavailable"),
    }
}

/// After the entry carried a name: this tenant's row `live`, other tenants' rows waiting on
/// the name, its parent or its child `lost` (left for a person, the container kept), the
/// TXT value dropped. Every table is read whole first; any table not read = nothing written.
fn settle_live(
    at: &WorkPlace,
    lock: &Path,
    gate_tenant: &str,
    go: &GoLive,
) -> Result<(), &'static str> {
    let rule = TableRule {
        owner_uid: at.root_uid,
        read_policy: at.read_policy,
    };
    let _held = take_lock(lock).ok_or("table_unavailable")?;
    let mut tenants = Vec::new();
    for e in std::fs::read_dir(at.tables).map_err(|_| "table_unreadable")? {
        let name = e.map_err(|_| "table_unreadable")?.file_name();
        if let Some(c) = name.to_str().and_then(|n| n.strip_suffix(".list")) {
            let rows = gate::read_table(at.tables, c, rule).ok_or("table_unreadable")?;
            tenants.push((c.to_owned(), rows));
        }
    }
    // 3e53b L8: every change worked out first; nothing written unless this tenant's own row
    // is exactly one of them
    let mut plan = Vec::new();
    for (c, rows) in &tenants {
        let mut changes = Vec::new();
        for r in rows {
            let to = if c == gate_tenant {
                (r.code == go.code && r.mark == gate::Mark::Waiting).then_some(gate::Mark::Live)
            } else {
                (r.mark == gate::Mark::Waiting
                    && aib_cloud::custom_domain::is_parent_or_child(&r.domain, &go.domain))
                .then_some(gate::Mark::Lost)
            };
            if let Some(mark) = to {
                changes.push((r.line(), gate::Ct { mark, ..r.clone() }.line()));
            }
        }
        if c == gate_tenant && changes.len() != 1 {
            return Err("table_conflict");
        }
        if !changes.is_empty() {
            plan.push((c, changes));
        }
    }
    if !plan.iter().any(|(c, _)| *c == gate_tenant) {
        return Err("table_conflict");
    }
    // this tenant's row first: once it is live the claim is whole even if another write fails
    plan.sort_by_key(|(c, _)| *c != gate_tenant);
    for (c, changes) in &plan {
        let name = format!("{c}.list");
        let old = std::fs::read_to_string(at.tables.join(&name)).map_err(|_| "table_unreadable")?;
        let new: String = old
            .lines()
            .map(|l| {
                let l = l.trim_end();
                let n = changes
                    .iter()
                    .find(|(from, _)| from == l)
                    .map_or(l, |(_, to)| to.as_str());
                format!("{n}\n")
            })
            .collect();
        replace(at.tables, &name, &new, 0o644).map_err(|_| "table_write")?;
        let back = gate::read_table(at.tables, c, rule).ok_or("table_readback")?;
        if !changes
            .iter()
            .all(|(_, to)| back.iter().any(|b| b.line() == *to))
        {
            return Err("table_readback");
        }
    }
    // the TXT value has done its work (SPEC r1 §3): a later plan issues a new one
    let tok = at
        .store
        .join(d::TOKENS_DIR)
        .join(format!("{gate_tenant}@{}", go.domain));
    match std::fs::remove_file(&tok) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("token_left"),
    }
}

/// The whole run. `Err` only when this run may not carry the operation at all (a bad id, or a
/// result already there: someone ran it); every other end is in the result file.
pub fn run(at: &WorkPlace, op: &str, does: &mut dyn Does) -> Result<Done, String> {
    use std::os::unix::fs::OpenOptionsExt;
    if !d::op_id_ok(op) {
        return Err("not an operation id".into());
    }
    // 1. claim: a new result file, or this run does nothing
    let path = at.results.join(op);
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(&path)
        .map_err(|e| format!("{}: {e} (already run?)", path.display()))?;
    f.write_all(b"running\n")
        .and_then(|()| f.sync_all())
        .and_then(|()| std::fs::File::open(at.results)?.sync_all())
        .map_err(|e| format!("{}: {e}", path.display()))?;
    drop(f);
    // a v2 plan (a stage push) has its own checks and its own host steps
    let (done, action) = if crate::site_push_run::is_v2(at, op) {
        crate::site_push_run::run_v2(at, op, does)
    } else if crate::signedrun::is_v3(at, op) {
        crate::signedrun::run_v3(at, op, does)
    } else {
        match check(at, op) {
            Err(code) => (Done::Failed(code), String::new()),
            // 08de5 M2: the operation id is the gate account's to choose; root keeps its own
            // claim per plan, so one Hello carries one plan out once, under whatever id
            Ok(job) => {
                let card = Planned {
                    customer: job.gate_tenant.clone(),
                    serial: job.serial.clone(),
                    code: (job.action != "create").then(|| job.target.clone()),
                    signed: true,
                    member: None,
                };
                does.for_card(&card);
                let claimed = (at.card)(&card).and_then(|()| claim_plan(at.results, &job.plan_id));
                let done = match claimed {
                    Err(code) => Done::Failed(code),
                    Ok(()) => match job.action.as_str() {
                        "create" if job.www.is_some() => match own_dns(at, &job) {
                            Some(dns) => does.create_own(
                                &job.tenant,
                                &job.gate_tenant,
                                &job.target,
                                job.www.as_deref().unwrap_or("none"),
                                dns,
                            ),
                            None => Done::Failed("unavailable"),
                        },
                        "create" => does.create(&job.tenant, &job.gate_tenant, &job.target, op),
                        "archive" => does.archive(&job.tenant, &job.gate_tenant, &job.target, op),
                        "remove" => does.remove(&job.tenant, &job.gate_tenant, &job.target, op),
                        "golive" => match go_live_of(at, &job) {
                            Some(go) => go_live(at, op, &job, &go, does),
                            None => Done::Failed("unavailable"),
                        },
                        // an action check() let through but nothing here carries out: never a
                        // fall-through to another action
                        _ => Done::Failed("bad_plan"),
                    },
                };
                (done, job.action)
            }
        }
    };
    replace(at.results, op, &result_text(&done, &action), 0o644)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(done)
}

// ------------------------------------------------------------------ the host

/// Root's claim on a plan: `results/plan-<plan_id>`, made new (a name no operation id has).
pub(crate) fn claim_plan(results: &Path, plan_id: &str) -> Result<(), &'static str> {
    use std::os::unix::fs::OpenOptionsExt;
    let p = results.join(format!("plan-{plan_id}"));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(&p)
    {
        Ok(f) => f
            .sync_all()
            .and_then(|()| std::fs::File::open(results)?.sync_all())
            .map_err(|_| "unavailable"),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err("already_used"),
        Err(_) => Err("unavailable"),
    }
}

/// A new container code for the tenant's table: 8 lowercase base32 letters.
pub fn ct_code(random: [u8; 5]) -> String {
    const A: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";
    let n = random.iter().fold(0u64, |a, b| (a << 8) | u64::from(*b));
    (0..8)
        .map(|i| char::from(A[((n >> (35 - i * 5)) & 31) as usize]))
        .collect()
}

/// Publish a new site in `gate_tenant`'s table: a fresh container code, no vmid / site code /
/// domain any table already names, the line written through a new file and read back.
pub fn publish(
    tables: &Path,
    lock: &Path,
    rule: TableRule,
    gate_tenant: &str,
    (vmid, site, domain): (u32, &str, &str),
    own_domain: bool,
    mut random: impl FnMut() -> Option<[u8; 5]>,
) -> Result<String, &'static str> {
    // 08de5 M1: read, append, write and read back under one lock, or two openings for the
    // same tenant each write the list without the other's line
    let _held = take_lock(lock).ok_or("table_unavailable")?;
    // 08de5 05:53: a row the gate would not read is never written (written, it would make
    // the tenant's whole table unreadable)
    if vmid == 0 || !gate::site_ok(site) || !gate::domain_ok(domain) {
        return Err("table_row_bad");
    }
    let all = all_tables(tables, rule).ok_or("table_unreadable")?;
    // 3e53b M1: an owner's own domain may wait for its DNS under two tenants at once (who
    // proves it first goes live, `site-domains`); within one tenant a name is listed once
    let mine = if own_domain {
        gate::own_table(tables, gate_tenant, rule)
            .ok_or("table_unreadable")?
            .0
    } else {
        Vec::new()
    };
    let same_name = |c: &gate::Ct| {
        c.domain == domain
            && (!own_domain || c.mark == gate::Mark::Live || mine.iter().any(|m| m.code == c.code))
    };
    if all
        .iter()
        .any(|c| c.vmid == vmid || c.site == site || same_name(c))
    {
        return Err("table_conflict");
    }
    let code = (0..8)
        .find_map(|_| {
            let c = ct_code(random()?);
            (!all.iter().any(|t| t.code == c)).then_some(c)
        })
        .ok_or("table_conflict")?;
    let name = format!("{gate_tenant}.list");
    let old = std::fs::read_to_string(tables.join(&name)).map_err(|_| "table_unreadable")?;
    let sep = if old.is_empty() || old.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    let row = gate::Ct {
        code: code.clone(),
        vmid,
        site: site.to_owned(),
        domain: domain.to_owned(),
        mark: if own_domain {
            gate::Mark::Waiting
        } else {
            gate::Mark::Live
        },
    };
    let new = format!("{old}{sep}{}\n", row.line());
    replace(tables, &name, &new, 0o644).map_err(|_| "table_write")?;
    // read back the way the gate reads it: against every other table too
    let back = gate::own_table(tables, gate_tenant, rule)
        .ok_or("table_readback")?
        .0;
    if !back.contains(&row) {
        return Err("table_readback");
    }
    Ok(code)
}

/// Take a removed site's one line out of `gate_tenant`'s table, under the same lock as
/// [`publish`]: exactly the row's line (`ct <code> <vmid> <site> <domain>`), every other
/// line as it was, read back without it. No line or two lines = refused, nothing written.
pub fn unpublish(
    tables: &Path,
    lock: &Path,
    rule: TableRule,
    gate_tenant: &str,
    row: &gate::Ct,
) -> Result<(), &'static str> {
    let _held = take_lock(lock).ok_or("table_unavailable")?;
    // the table must read whole first, the way the gate reads it
    gate::read_table(tables, gate_tenant, rule).ok_or("table_unreadable")?;
    let name = format!("{gate_tenant}.list");
    let old = std::fs::read_to_string(tables.join(&name)).map_err(|_| "table_unreadable")?;
    let line = row.line();
    if old.lines().filter(|l| l.trim_end() == line).count() != 1 {
        return Err("table_conflict");
    }
    let new: String = old
        .lines()
        .filter(|l| l.trim_end() != line)
        .map(|l| format!("{l}\n"))
        .collect();
    replace(tables, &name, &new, 0o644).map_err(|_| "table_write")?;
    let back = gate::read_table(tables, gate_tenant, rule).ok_or("table_readback")?;
    if back
        .iter()
        .any(|c| c.code == row.code || c.vmid == row.vmid)
    {
        return Err("table_readback");
    }
    Ok(())
}

/// A blocking lock on `p` (root 0600, made when missing), held while the file lives.
pub(crate) fn take_lock(p: &Path) -> Option<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    let f = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(p)
        .ok()?;
    f.lock().ok()?;
    Some(f)
}

/// The host's way of carrying operations out.
#[derive(Default)]
pub struct HostDoes {
    card: Option<Planned>,
}

/// Whose code carries a v3 action out on the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hand {
    /// [`crate::loginlink::signed_on_host`]: the plan's hash kept by the site
    Login,
    /// [`crate::sshpeople::on_host`]: keys, people and computers
    People,
    /// no action of these: nothing is done
    Unknown,
}

/// Each action by name: none falls to another's hand (SPEC-site-login-card r8 §六 1).
pub(crate) fn hand(action: &str) -> Hand {
    use crate::signedplan as p;
    match action {
        p::LOGIN => Hand::Login,
        p::ADD
        | p::REMOVE
        | p::USER_ADD
        | p::USER_EXTEND
        | p::USER_STOP
        | p::USER_PAUSE
        | p::USER_RESUME
        | p::USER_VOUCH
        | p::COMPUTER_STOP => Hand::People,
        _ => Hand::Unknown,
    }
}

/// The card again, under the lock; nobody told which card it is ⇒ refused.
pub(crate) fn card_still(card: Option<&Planned>) -> Result<(), &'static str> {
    card.ok_or(cardcall::CARD_STOPPED)
        .and_then(cardcall::planned_here)
}

/// What an opening asks under its lock: always the card, also when nobody told which one it is.
fn opening_still(card: Option<Planned>) -> Option<crate::sitecreaterun::Still> {
    Some(Box::new(move || card_still(card.as_ref())))
}

impl Does for HostDoes {
    fn for_card(&mut self, card: &Planned) {
        self.card = Some(card.clone());
    }
    fn push(
        &mut self,
        state: &Path,
        job: &crate::site_push_run::PushJob,
        pkg: &crate::site_push_run::Package,
        push_id: &str,
        now: u64,
    ) -> Done {
        crate::site_push_run::push(
            &mut crate::site_push_host::HostPush {
                card: self.card.clone(),
            },
            state,
            job,
            pkg,
            push_id,
            now,
        )
    }
    fn push_undo(&mut self, state: &Path, u: &crate::site_push_run::UndoJob) -> Done {
        let mut host = crate::site_push_host::HostPush {
            card: self.card.clone(),
        };
        crate::site_push_run::undo(&mut host, state, u)
    }

    fn access(&mut self, signed: &crate::signedrun::Signed, _op: &str) -> Done {
        match hand(signed.action()) {
            Hand::Login => crate::loginlink::signed_on_host(signed, self.card.as_ref()),
            Hand::People => crate::sshpeople::on_host(signed, self.card.as_ref()),
            Hand::Unknown => Done::Failed("unavailable"),
        }
    }

    /// Plan A's read-back on the entry ([`crate::sitelive::shield_check`]).
    fn shielded(&mut self, own_live: &[(String, String)]) -> Vec<String> {
        crate::sitelive::shield_check(&mut crate::sitecreatecmd::HostRunner, own_live)
    }
    /// The entry's part of go-live ([`crate::sitelive::golive_entry`]): the site's container
    /// from its opening record (an own site waiting for DNS has no full record yet), a fresh
    /// nonce, root's own fetch through the public DNS.
    fn golive(
        &mut self,
        _tenant: &str,
        _gate_tenant: &str,
        go: &GoLive,
        own_live: &[(String, String)],
    ) -> Done {
        use crate::sitelive::{golive_entry, GoLiveEnd, OwnGo};
        let Ok(places) = crate::sitecreaterun::Places::host() else {
            return Done::Failed("unavailable");
        };
        let Ok(opening) =
            crate::sitecreatecmd::read_opening(&places.creating, &go.site, &go.domain)
        else {
            return Done::Failed("record_unreadable");
        };
        let mut raw = [0u8; 16];
        if getrandom::fill(&mut raw).is_err() {
            return Done::Failed("unavailable");
        }
        let nonce = crate::owndomain_entry::nonce_hex(raw);
        let upstream = opening.spec.ip();
        let own = OwnGo {
            site: &go.site,
            domain: &go.domain,
            names: &go.names,
            upstream: &upstream,
            nonce: &nonce,
        };
        let Ok(paths) = crate::opstore::LockPaths::host() else {
            return Done::Failed("unavailable");
        };
        let Ok(r4) = crate::opstore::random4() else {
            return Done::Failed("unavailable");
        };
        let op = crate::opstore::op_id(crate::probe::unix_now(), r4);
        // the whole of it, the way back too, holding the host lock (f163c M1, 3e53b L8)
        let lock = (&paths, op.as_str(), std::process::id());
        let still = || card_still(self.card.as_ref());
        let end = crate::sitelive::golive_locked(lock, &still, || {
            golive_entry(
                &mut crate::sitecreatecmd::HostRunner,
                &mut crate::owndomain_entry::CurlHttp,
                &own,
                own_live,
            )
        });
        match end {
            GoLiveEnd::Live => Done::Succeeded(vec![
                ("site_code", go.code.clone()),
                ("domain", go.domain.clone()),
            ]),
            GoLiveEnd::Failed(code, why) => {
                eprintln!("go-live {}: {code}: {why}", go.site);
                Done::Failed(code)
            }
            GoLiveEnd::Left(why) => {
                eprintln!("go-live {}: ENTRY LEFT: {why}", go.site);
                Done::NeedsRecovery("golive_entry_left")
            }
        }
    }
    fn txt_seen(&mut self, domain: &str, token: &str) -> Result<(), &'static str> {
        // root's own look, both resolvers (never the gate's or the page's answer)
        if crate::dns_check::verify_txt_dual(domain, token).ok {
            Ok(())
        } else {
            Err("dns_txt_not_ready")
        }
    }
    fn create(&mut self, tenant: &str, gate_tenant: &str, domain: &str, _op: &str) -> Done {
        use crate::sitecreaterun as e1;
        let Ok(places) = e1::Places::host() else {
            return Done::Failed("unavailable");
        };
        let records = places.records.to_string_lossy().into_owned();
        let mut code = None;
        let asked = e1::start(
            &places,
            tenant,
            domain,
            false,
            || {
                crate::sitecreatecmd::sealed_plan(
                    domain,
                    false,
                    Some(tenant.to_owned()),
                    &records,
                    true,
                )
            },
            crate::opstore::random4,
            |c| {
                code = Some(c.to_owned());
                Ok(())
            },
            crate::probe::unix_now(),
        );
        let site = match asked {
            e1::Asked::Opening(c) => c,
            e1::Asked::Refused("already_opening" | "domain_taken", _) => {
                return Done::Failed("already_used")
            }
            e1::Asked::Refused("quota_exceeded", _) => return Done::Failed("quota_exceeded"),
            _ => return Done::Failed("unavailable"),
        };
        if code.as_deref() != Some(site.as_str()) {
            // an opening was asked for: something is written (08de5 L1)
            return Done::NeedsRecovery("unavailable");
        }
        let Ok(place) = crate::opstore::OpPlace::host() else {
            return Done::NeedsRecovery("unavailable");
        };
        let mut steps = e1::HostSteps {
            place,
            paths: crate::sitecreatecmd::HostPaths::host(),
            still: opening_still(self.card.clone()),
            refused: None,
        };
        let end = e1::run(
            &places,
            &site,
            domain,
            std::process::id(),
            &mut steps,
            &mut e1::pause,
            crate::probe::unix_now,
        );
        // refused under the lock, before the clone: nothing was made
        if let Some(code) = steps.refused {
            return Done::Failed(code);
        }
        match end {
            Ok("open") => {}
            // the opening record says how far it got; nothing published
            _ => return Done::NeedsRecovery("open_stopped"),
        }
        let rec = std::fs::read_to_string(places.records.join(format!("{site}.json")))
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
        let Some(spec) = rec
            .as_ref()
            .and_then(|r| aib_cloud::site::spec_from_record_strict(r).ok())
        else {
            return Done::NeedsRecovery("record_unreadable");
        };
        let rule = TableRule {
            owner_uid: 0,
            read_policy: proof::read_host_policy,
        };
        let published = publish(
            Path::new(TABLES),
            &Path::new(d::RESULTS).join(".tables.lock"),
            rule,
            gate_tenant,
            (spec.ct, &site, domain),
            false,
            || {
                let mut b = [0u8; 5];
                getrandom::fill(&mut b).ok().map(|()| b)
            },
        );
        match published {
            Ok(code) => Done::Succeeded(vec![("site_code", code), ("domain", domain.to_owned())]),
            Err(w) => Done::NeedsRecovery(w),
        }
    }

    fn create_own(
        &mut self,
        tenant: &str,
        gate_tenant: &str,
        domain: &str,
        www: &str,
        dns: Vec<(&'static str, String)>,
    ) -> Done {
        use crate::sitecreaterun as e1;
        let Ok(places) = e1::Places::host() else {
            return Done::Failed("unavailable");
        };
        let records = places.records.to_string_lossy().into_owned();
        let mut code = None;
        let asked = e1::start_with(
            &places,
            tenant,
            domain,
            false,
            Some(www),
            || {
                crate::sitecreatecmd::sealed_plan(
                    domain,
                    false,
                    Some(tenant.to_owned()),
                    &records,
                    true,
                )
            },
            crate::opstore::random4,
            |c| {
                code = Some(c.to_owned());
                Ok(())
            },
            crate::probe::unix_now(),
        );
        let site = match asked {
            e1::Asked::Opening(c) => c,
            e1::Asked::Refused("already_opening" | "domain_taken", _) => {
                return Done::Failed("already_used")
            }
            e1::Asked::Refused("quota_exceeded", _) => return Done::Failed("quota_exceeded"),
            _ => return Done::Failed("unavailable"),
        };
        if code.as_deref() != Some(site.as_str()) {
            return Done::NeedsRecovery("unavailable");
        }
        let Ok(place) = crate::opstore::OpPlace::host() else {
            return Done::NeedsRecovery("unavailable");
        };
        let mut steps = e1::HostSteps {
            place,
            paths: crate::sitecreatecmd::HostPaths::host(),
            still: opening_still(self.card.clone()),
            refused: None,
        };
        let end = e1::run(
            &places,
            &site,
            domain,
            std::process::id(),
            &mut steps,
            &mut e1::pause,
            crate::probe::unix_now,
        );
        if let Some(code) = steps.refused {
            return Done::Failed(code);
        }
        if end != Ok("waiting_dns") {
            // the opening record says how far it got; nothing published
            return Done::NeedsRecovery("open_stopped");
        }
        // not a site record yet: the container from the opening record
        let Ok(opening) = crate::sitecreatecmd::read_opening(&places.creating, &site, domain)
        else {
            return Done::NeedsRecovery("record_unreadable");
        };
        let rule = TableRule {
            owner_uid: 0,
            read_policy: proof::read_host_policy,
        };
        let published = publish(
            Path::new(TABLES),
            &Path::new(d::RESULTS).join(".tables.lock"),
            rule,
            gate_tenant,
            (opening.spec.ct, &site, domain),
            true,
            || {
                let mut b = [0u8; 5];
                getrandom::fill(&mut b).ok().map(|()| b)
            },
        );
        match published {
            Ok(code) => {
                let mut lines = vec![("site_code", code), ("domain", domain.to_owned())];
                lines.extend(dns);
                Done::WaitingDns(lines)
            }
            Err(w) => Done::NeedsRecovery(w),
        }
    }

    fn archive(&mut self, tenant: &str, gate_tenant: &str, code: &str, op: &str) -> Done {
        let rule = TableRule {
            owner_uid: 0,
            read_policy: proof::read_host_policy,
        };
        let Some((mine, _)) = gate::own_table(Path::new(TABLES), gate_tenant, rule) else {
            return Done::Failed("unavailable");
        };
        let Some(row) = mine.into_iter().find(|c| c.code == code) else {
            return Done::Failed("forbidden");
        };
        crate::site_archive::archive(
            &mut crate::site_archive::HostArchive::of(self.card.clone()),
            tenant,
            &row,
            op,
            crate::probe::unix_now(),
        )
    }

    fn remove(&mut self, _tenant: &str, gate_tenant: &str, code: &str, op: &str) -> Done {
        let rule = TableRule {
            owner_uid: 0,
            read_policy: proof::read_host_policy,
        };
        let Some((mine, _)) = gate::own_table(Path::new(TABLES), gate_tenant, rule) else {
            return Done::Failed("unavailable");
        };
        let Some(row) = mine.into_iter().find(|c| c.code == code) else {
            return Done::Failed("forbidden");
        };
        let at = crate::opstore::op_id(crate::probe::unix_now(), [0; 4]);
        crate::site_remove_op::remove(
            &mut crate::site_remove_op::HostRemoveOp::of(self.card.clone()),
            gate_tenant,
            &row,
            op,
            at.split('-').next().unwrap_or_default(),
        )
    }
}

/// `site-op-run <operation_id>` on this host.
pub fn cmd(args: &[String]) -> Result<u8, String> {
    let [op] = args else {
        return Err("site-op-run <operation_id>".into());
    };
    let at = WorkPlace {
        store: Path::new(d::STORE),
        results: Path::new(d::RESULTS),
        etc: Path::new("/etc/ez2"),
        tables: Path::new(TABLES),
        store_uid: store_uid()?,
        root_uid: 0,
        read_policy: proof::read_host_policy,
        now: crate::probe::unix_now,
        stage: Path::new(crate::site_push_stage::STAGE),
        state: Path::new(STATE),
        card: cardcall::planned_here,
    };
    // the gate starts this with stderr on /dev/null: the worker's own words go to
    // results/<op>.err instead (pv15, ebab8 13:43), cut and masked at the end
    let err = crate::worker_err::open(at.results, op, at.root_uid);
    if let Some(f) = &err {
        let _ = nix::unistd::dup2_stderr(f);
    }
    let out = run(&at, op, &mut HostDoes::default());
    if err.is_some() {
        if let Err(e) = &out {
            eprintln!("site-op-run {op}: {e}");
        }
        crate::worker_err::finish(at.results, op);
    }
    match out? {
        Done::Succeeded(_) => Ok(0),
        _ => Ok(1),
    }
}

/// The live own-domain site codes on this host (`edge shield`): the tables and
/// `site-domains` as go-live reads them.
pub fn host_own_live() -> Option<Vec<(String, String)>> {
    let at = WorkPlace {
        store: Path::new(d::STORE),
        results: Path::new(d::RESULTS),
        etc: Path::new("/etc/ez2"),
        tables: Path::new(TABLES),
        store_uid: 0,
        root_uid: 0,
        read_policy: proof::read_host_policy,
        now: crate::probe::unix_now,
        stage: Path::new(crate::site_push_stage::STAGE),
        state: Path::new(STATE),
        card: cardcall::planned_here,
    };
    own_live_codes(&at)
}

/// The site of a container code as the tables have it, for `push-recheck`: `None` unless exactly
/// one row does. No customer, card, plan or package with it.
pub(crate) fn push_site(code: &str) -> Option<crate::site_push_run::PushJob> {
    let rule = TableRule {
        owner_uid: 0,
        read_policy: proof::read_host_policy,
    };
    let mut rows = all_tables(Path::new(TABLES), rule)?;
    rows.retain(|c| c.code == code);
    let [c] = &rows[..] else {
        return None;
    };
    Some(crate::site_push_run::PushJob {
        gate_tenant: String::new(),
        serial: String::new(),
        tenant: String::new(),
        plan_id: String::new(),
        code: c.code.clone(),
        site: c.site.clone(),
        vmid: c.vmid,
        domain: c.domain.clone(),
        kind: String::new(),
        slug: String::new(),
        guard: false,
        pkg_sha256: String::new(),
        pkg_bytes: 0,
    })
}

/// The gate account owns its store: whoever owns the store folder.
pub(crate) fn store_uid() -> Result<u32, String> {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::symlink_metadata(d::STORE).map_err(|e| format!("{}: {e}", d::STORE))?;
    if !m.is_dir() || m.uid() == 0 {
        return Err(format!("{}: not the gate account's folder", d::STORE));
    }
    Ok(m.uid())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    pub(crate) struct Dirs(pub(crate) PathBuf);
    impl Drop for Dirs {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn me() -> u32 {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(".").map_or(0, |m| m.uid())
    }

    fn mkdir(p: &Path, mode: u32) {
        std::fs::create_dir_all(p).unwrap();
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    pub(crate) fn write(p: &Path, t: &str) {
        std::fs::write(p, t).unwrap();
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o644)).unwrap();
    }

    pub(crate) const NOW: u64 = 1_796_130_000;
    const SERIAL: &str = "0123456789abcdef";

    /// The gate's store and root's files in one scratch folder (under target/, see dispatch).
    pub(crate) fn dirs() -> Dirs {
        let base = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!(
                "ez2-siteop-run-{}-{:08x}",
                std::process::id(),
                getrandom::u32().unwrap()
            ));
        mkdir(&base, 0o755);
        for s in ["store", "store/plans", "store/consumed", "store/ops"] {
            mkdir(&base.join(s), 0o700);
        }
        mkdir(&base.join("results"), 0o755);
        for s in [
            "etc/owners",
            "etc/site-create-zones",
            "etc/site-tenants",
            "etc/customers",
        ] {
            mkdir(&base.join(s), 0o755);
        }
        write(&base.join("etc/site-ops-enabled"), "");
        write(
            &base.join("etc/site-create-zones/acmetrade"),
            "example.test\n",
        );
        write(&base.join("etc/site-tenants/acmetrade"), "t-zz9zz9\n");
        write(&base.join("etc/owners/acmetrade"), &key().1);
        write(
            &base.join("etc/customers/acmetrade.list"),
            "plan 50000000000\nct abcdefgh 115 s-aaaaaa shop.example.test\n",
        );
        write(
            &base.join("etc/customers/other.list"),
            "ct bcdefghi 120 s-bbbbbb other.example.com\n",
        );
        Dirs(base)
    }

    fn policy(p: &Path, uid: u32, max: usize) -> Option<String> {
        d::read_small(p, uid, max as u64)
    }

    pub(crate) fn work(b: &Path) -> WorkPlace<'_> {
        WorkPlace {
            store: Box::leak(b.join("store").into_boxed_path()),
            results: Box::leak(b.join("results").into_boxed_path()),
            etc: Box::leak(b.join("etc").into_boxed_path()),
            tables: Box::leak(b.join("etc/customers").into_boxed_path()),
            store_uid: me(),
            root_uid: me(),
            read_policy: policy,
            // the gate applied at NOW; the worker starts a moment later
            now: || NOW + 5,
            stage: Box::leak(b.join("stage").into_boxed_path()),
            state: Box::leak(b.join("state").into_boxed_path()),
            card: |_| Ok(()),
        }
    }

    pub(crate) fn gate_at(b: &Path) -> d::OpPlace<'_> {
        d::OpPlace {
            store: Box::leak(b.join("store").into_boxed_path()),
            results: Box::leak(b.join("results").into_boxed_path()),
            etc: Box::leak(b.join("etc").into_boxed_path()),
            enabled: Box::leak(b.join("etc/site-ops-enabled").into_boxed_path()),
            root_uid: me(),
            store_uid: me(),
            read_policy: policy,
        }
    }

    pub(crate) fn key() -> (p256::ecdsa::SigningKey, String) {
        use base64::Engine;
        use sha2::Digest;
        let sk = p256::ecdsa::SigningKey::from_slice(&[7u8; 32]).unwrap();
        let pt = sk.verifying_key().to_encoded_point(false);
        let raw = pt.as_bytes();
        let line = format!(
            "{SERIAL} p256 {} sha256:{}\n",
            base64::engine::general_purpose::STANDARD.encode(raw),
            d::hex(&sha2::Sha256::digest(raw))
        );
        (sk, line)
    }

    fn sign(out: &str) -> String {
        use base64::Engine;
        use p256::ecdsa::signature::Signer;
        let f = |k: &str| {
            out.lines()
                .find_map(|l| l.strip_prefix(&format!("{k} ")))
                .unwrap()
                .to_owned()
        };
        let payload = format!(
            "ez2-site-op-v1\nacmetrade\n{}\n{}\n{}\n{}\n{}\n{}\n",
            f("serial"),
            f("action"),
            f("target"),
            f("plan_sha256"),
            f("nonce"),
            f("expires_at")
        );
        let sig: p256::ecdsa::Signature = key().0.sign(payload.as_bytes());
        let b = base64::engine::general_purpose::STANDARD.encode(sig.to_der().as_bytes());
        format!(r#"{{"plan_id":"{}","signature":"{b}"}}"#, f("plan_id"))
    }

    pub(crate) fn tenant<'a>() -> d::Tenant<'a> {
        d::Tenant {
            name: "acmetrade",
            serial: SERIAL,
            sites: vec![("abcdefgh", "shop.example.test")],
            taken_domains: vec!["shop.example.test", "other.example.com"],
        }
    }

    pub(crate) struct Starts;
    impl d::Worker for Starts {
        fn start(&self, _: &str) -> Result<(), ()> {
            Ok(())
        }
    }

    /// Plan + apply through the gate's own code: the store as the gate leaves it. Returns the
    /// operation id and the plan id.
    fn applied(b: &Path, action: &str, target: &str) -> (String, String) {
        let at = gate_at(b);
        let out = d::plan(at, &tenant(), action, target, NOW).expect("plan");
        let plan_id = out
            .lines()
            .find_map(|l| l.strip_prefix("plan_id "))
            .unwrap()
            .to_owned();
        let a = d::apply(at, &tenant(), &sign(&out), NOW, &Starts).expect("apply");
        let op = a.split(' ').nth(1).unwrap().to_owned();
        (op, plan_id)
    }

    /// Calls made, an end for `create`, the shield (go-live step 0), root's TXT look.
    #[derive(Default)]
    struct Rec(Vec<String>, Option<Done>, bool, Option<&'static str>);
    impl Does for Rec {
        fn golive_open(&self) -> bool {
            true
        }
        fn create(&mut self, t: &str, g: &str, dom: &str, op: &str) -> Done {
            self.0.push(format!("create {t} {g} {dom} {op}"));
            self.1.clone().unwrap_or(Done::Succeeded(vec![
                ("site_code", "cdefghij".into()),
                ("domain", dom.into()),
            ]))
        }
        fn archive(&mut self, t: &str, g: &str, code: &str, op: &str) -> Done {
            self.0.push(format!("archive {t} {g} {code} {op}"));
            Done::Succeeded(vec![("retain_until", "2027-01-01".into())])
        }
        fn remove(&mut self, t: &str, g: &str, code: &str, op: &str) -> Done {
            self.0.push(format!("remove {t} {g} {code} {op}"));
            Done::Succeeded(vec![
                ("site_code", code.into()),
                ("domain", "shop.example.test".into()),
            ])
        }
        fn create_own(
            &mut self,
            t: &str,
            g: &str,
            dom: &str,
            www: &str,
            dns: Vec<(&'static str, String)>,
        ) -> Done {
            self.0.push(format!("create_own {t} {g} {dom} {www}"));
            let mut l = vec![("site_code", "cdefghij".into()), ("domain", dom.into())];
            l.extend(dns);
            Done::WaitingDns(l)
        }
        fn shielded(&mut self, own_live: &[(String, String)]) -> Vec<String> {
            if own_live.is_empty() {
                self.0.push("shielded".into());
            } else {
                let own: Vec<String> = own_live.iter().map(|(c, d)| format!("{c}={d}")).collect();
                self.0.push(format!("shielded {}", own.join(",")));
            }
            if self.2 {
                Vec::new()
            } else {
                vec!["s-bbbbbb block_not_guarded".into()]
            }
        }
        fn txt_seen(&mut self, dom: &str, tok: &str) -> Result<(), &'static str> {
            self.0.push(format!("txt {dom} {}", tok.len()));
            self.3.map_or(Ok(()), Err)
        }
        fn golive(&mut self, t: &str, g: &str, go: &GoLive, own: &[(String, String)]) -> Done {
            let _ = own;
            self.0.push(format!(
                "golive {t} {g} {} {} {} {} {}",
                go.code,
                go.domain,
                go.names.join(","),
                go.dns_target,
                go.token.len()
            ));
            self.1.clone().unwrap_or(Done::Succeeded(vec![
                ("site_code", go.code.clone()),
                ("domain", go.domain.clone()),
            ]))
        }
    }

    fn mark_archived(b: &Path, code: &str, text: &str) {
        let dir = b.join("etc").join(crate::gate::ARCHIVED_DIR);
        std::fs::create_dir_all(&dir).unwrap();
        write(&dir.join(code), text);
    }

    fn result(b: &Path, op: &str) -> String {
        std::fs::read_to_string(b.join("results").join(op)).unwrap()
    }

    #[test]
    fn create_runs_once_after_every_check() {
        let dd = dirs();
        let (op, _) = applied(&dd.0, "create", "new.example.test");
        assert!(
            dd.0.join("store/ops").join(format!("{op}.proof")).exists(),
            "reason: dispatch_writes_proof"
        );
        let mut r = Rec::default();
        let done = run(&work(&dd.0), &op, &mut r).unwrap();
        assert!(
            matches!(done, Done::Succeeded(_)),
            "reason: worker_create_ok {done:?}"
        );
        assert_eq!(
            r.0,
            vec![format!("create t-zz9zz9 acmetrade new.example.test {op}")],
            "reason: worker_create_mapped_tenant"
        );
        assert_eq!(
            result(&dd.0, &op),
            "succeeded\naction create\nsite_code cdefghij\ndomain new.example.test\n",
            "reason: worker_result_lines"
        );
        let st = d::status(gate_at(&dd.0), &tenant(), &op, NOW).unwrap();
        assert!(
            st.starts_with(&format!("operation {op} succeeded\n"))
                && st.contains("site_code cdefghij\n"),
            "reason: gate_reads_worker_result {st}"
        );
        // started again: nothing is done twice
        assert!(
            run(&work(&dd.0), &op, &mut r).is_err(),
            "reason: worker_runs_once"
        );
        assert_eq!(r.0.len(), 1, "reason: worker_runs_once");
    }

    #[test]
    fn archive_of_own_site_reaches_the_hook() {
        let dd = dirs();
        let (op, _) = applied(&dd.0, "archive", "abcdefgh");
        let mut r = Rec::default();
        run(&work(&dd.0), &op, &mut r).unwrap();
        assert_eq!(
            r.0,
            vec![format!("archive t-zz9zz9 acmetrade abcdefgh {op}")],
            "reason: worker_archive_hook"
        );
        assert!(
            result(&dd.0, &op).contains("retain_until 2027-01-01\n"),
            "reason: worker_archive_result"
        );
    }

    #[test]
    fn remove_of_an_archived_own_site_reaches_the_remove_hook_only() {
        let dd = dirs();
        mark_archived(&dd.0, "abcdefgh", "archived\n");
        let (op, _) = applied(&dd.0, "remove", "abcdefgh");
        let mut r = Rec::default();
        let done = run(&work(&dd.0), &op, &mut r).unwrap();
        assert!(
            matches!(done, Done::Succeeded(_)),
            "reason: worker_remove_ok {done:?}"
        );
        assert_eq!(
            r.0,
            vec![format!("remove t-zz9zz9 acmetrade abcdefgh {op}")],
            "reason: worker_remove_hook"
        );
        assert_eq!(
            result(&dd.0, &op),
            "succeeded\naction remove\nsite_code abcdefgh\ndomain shop.example.test\n",
            "reason: worker_remove_result"
        );
    }

    #[test]
    fn the_gate_plans_no_removal_of_a_site_that_is_not_archived() {
        let dd = dirs();
        let at = gate_at(&dd.0);
        assert!(
            d::plan(at, &tenant(), "remove", "abcdefgh", NOW).is_err(),
            "reason: gate_remove_needs_archived no marker"
        );
        for text in ["running\n", "archived", "archived\nx\n", ""] {
            mark_archived(&dd.0, "abcdefgh", text);
            assert!(
                d::plan(at, &tenant(), "remove", "abcdefgh", NOW).is_err(),
                "reason: gate_remove_needs_archived marker {text:?}"
            );
        }
        // another tenant's archived site
        mark_archived(&dd.0, "bcdefghi", "archived\n");
        assert!(
            d::plan(at, &tenant(), "remove", "bcdefghi", NOW).is_err(),
            "reason: gate_remove_other_tenant"
        );
        // control: the own archived site is planned, and the card says what goes
        mark_archived(&dd.0, "abcdefgh", "archived\n");
        let out = d::plan(at, &tenant(), "remove", "abcdefgh", NOW).expect("plan");
        assert!(
            out.ends_with("domain shop.example.test\nstate archived\n")
                && out.contains("action remove\n")
                && !out.contains("retention_days"),
            "reason: gate_remove_plan_card {out}"
        );
        // the domain is in the stored plan, so the plan id covers it
        let id = out
            .lines()
            .find_map(|l| l.strip_prefix("plan_id "))
            .unwrap();
        let stored = std::fs::read_to_string(dd.0.join("store/plans").join(id)).unwrap();
        assert!(
            stored.ends_with("\nshop.example.test\n") && stored.lines().count() == 9,
            "reason: gate_remove_plan_stores_domain {stored}"
        );
    }

    #[test]
    fn a_site_unarchived_since_the_plan_is_not_removed() {
        refused_after("remove", "abcdefgh", "not_archived", |b, _, _| {
            std::fs::remove_file(
                b.join("etc")
                    .join(crate::gate::ARCHIVED_DIR)
                    .join("abcdefgh"),
            )
            .unwrap();
        });
    }

    #[test]
    fn a_domain_changed_since_the_remove_plan_is_refused() {
        refused_after("remove", "abcdefgh", "state_changed", |b, _, _| {
            write(
                &b.join("etc/customers/acmetrade.list"),
                "plan 50000000000\nct abcdefgh 115 s-aaaaaa moved.example.test\n",
            );
        });
    }

    #[test]
    fn a_remove_plan_without_its_domain_line_is_not_a_plan() {
        refused_after("remove", "abcdefgh", "bad_plan", |b, _, plan_id| {
            let p = b.join("store/plans").join(plan_id);
            let t = std::fs::read_to_string(&p).unwrap();
            let cut = t
                .trim_end_matches('\n')
                .rsplit_once('\n')
                .unwrap()
                .0
                .to_owned()
                + "\n";
            std::fs::write(&p, cut).unwrap();
        });
    }

    #[test]
    fn a_site_gone_from_the_table_is_not_removed() {
        refused_after("remove", "abcdefgh", "forbidden", |b, _, _| {
            write(
                &b.join("etc/customers/acmetrade.list"),
                "plan 50000000000\n",
            );
        });
    }

    #[test]
    fn unpublish_takes_out_exactly_the_rows_line() {
        let dd = dirs();
        let tables = dd.0.join("etc/customers");
        let lock = dd.0.join("results/.tables.lock");
        let rule = TableRule {
            owner_uid: me(),
            read_policy: policy,
        };
        let row = gate::Ct {
            code: "abcdefgh".into(),
            vmid: 115,
            site: "s-aaaaaa".into(),
            domain: "shop.example.test".into(),
            mark: gate::Mark::Live,
        };
        // a row that is not the table's exactly is refused, nothing written
        let other = gate::Ct {
            vmid: 116,
            ..row.clone()
        };
        let before = std::fs::read_to_string(tables.join("acmetrade.list")).unwrap();
        assert_eq!(
            unpublish(&tables, &lock, rule, "acmetrade", &other),
            Err("table_conflict"),
            "reason: unpublish_exact_line"
        );
        assert_eq!(
            std::fs::read_to_string(tables.join("acmetrade.list")).unwrap(),
            before,
            "reason: unpublish_refused_untouched"
        );
        // control: the row's line goes, the plan line and the other table stay
        assert_eq!(
            unpublish(&tables, &lock, rule, "acmetrade", &row),
            Ok(()),
            "reason: unpublish_ok"
        );
        assert_eq!(
            std::fs::read_to_string(tables.join("acmetrade.list")).unwrap(),
            "plan 50000000000\n",
            "reason: unpublish_rest_kept"
        );
        assert_eq!(
            std::fs::read_to_string(tables.join("other.list")).unwrap(),
            "ct bcdefghi 120 s-bbbbbb other.example.com\n",
            "reason: unpublish_other_table_kept"
        );
        // again: the line is gone, refused
        assert_eq!(
            unpublish(&tables, &lock, rule, "acmetrade", &row),
            Err("table_conflict"),
            "reason: unpublish_twice"
        );
    }

    /// Change the store after the gate is done, then run: refused with `code`, nothing done.
    fn refused_after(action: &str, target: &str, code: &str, f: impl FnOnce(&Path, &str, &str)) {
        let dd = dirs();
        if action == "remove" {
            mark_archived(&dd.0, target, "archived\n");
        }
        let (op, plan_id) = applied(&dd.0, action, target);
        f(&dd.0, &op, &plan_id);
        let mut r = Rec::default();
        let done = run(&work(&dd.0), &op, &mut r).unwrap();
        assert_eq!(
            done,
            Done::Failed(code_static(code)),
            "reason: worker_refuses_{code}"
        );
        assert!(r.0.is_empty(), "reason: worker_refuses_{code} nothing done");
        assert_eq!(
            result(&dd.0, &op),
            format!("failed\ncode {code}\n"),
            "reason: worker_refuses_{code}"
        );
    }

    fn code_static(c: &str) -> &'static str {
        Box::leak(c.to_owned().into_boxed_str())
    }

    #[test]
    fn no_proof_no_work() {
        refused_after("create", "new.example.test", "no_proof", |b, op, _| {
            std::fs::remove_file(b.join("store/ops").join(format!("{op}.proof"))).unwrap();
        });
    }

    #[test]
    fn a_proof_of_another_plan_is_refused() {
        refused_after(
            "create",
            "new.example.test",
            "bad_proof",
            |b, op, plan_id| {
                let p = b.join("store/ops").join(format!("{op}.proof"));
                let t = std::fs::read_to_string(&p).unwrap();
                let other = "f".repeat(64);
                std::fs::write(&p, t.replacen(plan_id, &other, 1)).unwrap();
            },
        );
    }

    #[test]
    fn a_signature_that_is_not_the_owners_is_refused() {
        refused_after(
            "create",
            "new.example.test",
            "forbidden",
            |b, op, plan_id| {
                use p256::ecdsa::signature::Signer;
                let sk = p256::ecdsa::SigningKey::from_slice(&[9u8; 32]).unwrap();
                let sig: p256::ecdsa::Signature = sk.sign(b"x");
                let p = b.join("store/ops").join(format!("{op}.proof"));
                std::fs::write(&p, d::proof_text(plan_id, sig.to_der().as_bytes())).unwrap();
            },
        );
    }

    #[test]
    fn a_plan_changed_in_the_store_is_refused() {
        refused_after(
            "create",
            "new.example.test",
            "plan_changed",
            |b, _, plan_id| {
                let p = b.join("store/plans").join(plan_id);
                let t = std::fs::read_to_string(&p).unwrap();
                std::fs::write(&p, t.replace("new.example.test", "evil.example.test")).unwrap();
            },
        );
    }

    #[test]
    fn a_plan_consumed_by_another_operation_is_refused() {
        refused_after(
            "create",
            "new.example.test",
            "not_consumed",
            |b, _, plan_id| {
                std::fs::write(
                    b.join("store/consumed").join(plan_id),
                    "20261201T000000Z-01234567\n",
                )
                .unwrap();
            },
        );
    }

    #[test]
    fn no_tenant_map_no_work() {
        refused_after("create", "new.example.test", "no_tenant", |b, _, _| {
            std::fs::remove_file(b.join("etc/site-tenants/acmetrade")).unwrap();
        });
    }

    #[test]
    fn a_domain_taken_since_the_plan_is_refused() {
        refused_after("create", "new.example.test", "already_used", |b, _, _| {
            write(
                &b.join("etc/customers/other.list"),
                "ct bcdefghi 120 s-bbbbbb other.example.com\nct cdefghij 121 s-cccccc new.example.test\n",
            );
        });
    }

    #[test]
    fn a_site_gone_from_the_table_is_not_archived() {
        refused_after("archive", "abcdefgh", "forbidden", |b, _, _| {
            write(
                &b.join("etc/customers/acmetrade.list"),
                "plan 50000000000\n",
            );
        });
    }

    #[test]
    fn an_operation_outside_the_plans_life_is_refused() {
        let dd = dirs();
        let (op, plan_id) = applied(&dd.0, "create", "new.example.test");
        // the same plan, consumed under an operation stamped before the plan was made
        let early = "20261201T000000Z-01234567";
        let ops = dd.0.join("store/ops");
        let rec = std::fs::read_to_string(ops.join(&op))
            .unwrap()
            .replacen(&op, early, 1);
        write(&ops.join(early), &rec);
        let proof = std::fs::read_to_string(ops.join(format!("{op}.proof"))).unwrap();
        write(&ops.join(format!("{early}.proof")), &proof);
        write(
            &dd.0.join("store/consumed").join(&plan_id),
            &format!("{early}\n"),
        );
        let mut r = Rec::default();
        assert_eq!(
            run(&work(&dd.0), early, &mut r).unwrap(),
            Done::Failed("plan_expired"),
            "reason: worker_refuses_plan_expired"
        );
        assert!(
            r.0.is_empty(),
            "reason: worker_refuses_plan_expired nothing done"
        );
    }

    // a named exception to ADR 0005: a test waits a bounded time on another thread that is
    // held behind the table lock; there is no timer loop in a unit test
    #[allow(clippy::disallowed_methods)]
    #[test]
    fn publish_waits_for_the_table_lock() {
        let dd = dirs();
        let t = dd.0.join("etc/customers");
        let lk = dd.0.join("results/.tables.lock");
        let held = take_lock(&lk).expect("lock");
        let (t2, lk2) = (t.clone(), lk.clone());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let rule = TableRule {
                owner_uid: me(),
                read_policy: policy,
            };
            let r = publish(
                &t2,
                &lk2,
                rule,
                "acmetrade",
                (130, "s-cccccc", "new.example.test"),
                false,
                || Some([1, 2, 3, 4, 5]),
            );
            let _ = tx.send(r);
        });
        // while the lock is held, publish neither ends nor writes
        assert!(
            rx.recv_timeout(std::time::Duration::from_millis(400))
                .is_err(),
            "reason: publish_waits_for_lock"
        );
        let mid = std::fs::read_to_string(t.join("acmetrade.list")).unwrap();
        assert!(
            !mid.contains("new.example.test"),
            "reason: publish_waits_for_lock"
        );
        drop(held);
        let r = rx
            .recv_timeout(std::time::Duration::from_secs(20))
            .expect("publish ends once the lock is free");
        assert!(r.is_ok(), "reason: publish_after_lock {r:?}");
        let after = std::fs::read_to_string(t.join("acmetrade.list")).unwrap();
        assert!(
            after.contains("new.example.test"),
            "reason: publish_after_lock"
        );
    }

    #[test]
    fn a_card_stopped_in_the_queue_carries_nothing_out() {
        // asked about this card, this customer and the plan's site; the owner's key too
        fn refuse(p: &Planned, code: Option<&str>) -> Result<(), &'static str> {
            let asked = (
                p.customer.as_str(),
                p.serial.as_str(),
                p.code.as_deref(),
                p.signed,
            );
            if asked == ("acmetrade", SERIAL, code, true) {
                Err("card_stopped")
            } else {
                Ok(())
            }
        }
        type Card = fn(&Planned) -> Result<(), &'static str>;
        let rows: [(&str, &str, Card); 2] = [
            ("archive", "abcdefgh", |p| refuse(p, Some("abcdefgh"))),
            ("create", "new.example.test", |p| refuse(p, None)),
        ];
        for (action, target, card) in rows {
            let dd = dirs();
            let (op, plan_id) = applied(&dd.0, action, target);
            let mut w = work(&dd.0);
            w.card = card;
            let mut r = Rec::default();
            assert_eq!(
                run(&w, &op, &mut r).unwrap(),
                Done::Failed("card_stopped"),
                "reason: {action}"
            );
            assert!(r.0.is_empty(), "reason: {action} {:?}", r.0);
            assert!(!w.results.join(format!("plan-{plan_id}")).exists());
            assert_eq!(
                std::fs::read_to_string(w.results.join(&op)).unwrap(),
                "failed\ncode card_stopped\n"
            );
        }
    }

    #[test]
    fn a_host_not_told_the_card_refuses() {
        assert_eq!(card_still(None), Err("card_stopped"));
        let still = opening_still(None).map(|s| s());
        assert_eq!(still, Some(Err("card_stopped")), "reason: opening");
    }

    /// 08de5 M2.
    #[test]
    fn a_plan_is_carried_out_once_under_any_operation_id() {
        let dd = dirs();
        let (op, plan_id) = applied(&dd.0, "create", "new.example.test");
        let mut r = Rec::default();
        run(&work(&dd.0), &op, &mut r).unwrap();
        // the gate account makes up a second id for the same plan and signature
        let again = format!("{}ffffffff", &op[..17]);
        assert_ne!(again, op, "reason: worker_plan_once setup");
        let ops = dd.0.join("store/ops");
        let rec = std::fs::read_to_string(ops.join(&op))
            .unwrap()
            .replacen(&op, &again, 1);
        write(&ops.join(&again), &rec);
        let proof = std::fs::read_to_string(ops.join(format!("{op}.proof"))).unwrap();
        write(&ops.join(format!("{again}.proof")), &proof);
        write(
            &dd.0.join("store/consumed").join(&plan_id),
            &format!("{again}\n"),
        );
        assert_eq!(
            run(&work(&dd.0), &again, &mut r).unwrap(),
            Done::Failed("already_used"),
            "reason: worker_plan_once"
        );
        assert_eq!(r.0.len(), 1, "reason: worker_plan_once nothing done twice");
    }

    #[test]
    fn a_plan_run_after_its_end_on_roots_clock_is_refused() {
        let dd = dirs();
        let (op, _) = applied(&dd.0, "create", "new.example.test");
        // the operation id still names a time inside the plan: only root's clock says it is late
        let mut w = work(&dd.0);
        w.now = || NOW + 600 + START_GRACE_SECS + 1;
        let mut r = Rec::default();
        assert_eq!(
            run(&w, &op, &mut r).unwrap(),
            Done::Failed("plan_expired"),
            "reason: worker_root_clock_expired"
        );
        assert!(
            r.0.is_empty(),
            "reason: worker_root_clock_expired nothing done"
        );
        assert_eq!(
            std::fs::read_dir(dd.0.join("results"))
                .unwrap()
                .flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with("plan-"))
                .count(),
            0,
            "reason: worker_root_clock_expired plan not claimed"
        );
        // inside the start grace it still runs
        let dd2 = dirs();
        let (op2, _) = applied(&dd2.0, "create", "new.example.test");
        let mut w2 = work(&dd2.0);
        w2.now = || NOW + 600 + START_GRACE_SECS;
        let mut r2 = Rec::default();
        assert!(
            matches!(run(&w2, &op2, &mut r2).unwrap(), Done::Succeeded(_)),
            "reason: worker_root_clock_grace"
        );
    }

    #[test]
    fn op_time_reads_the_id() {
        assert_eq!(
            op_time("19700101T000000Z-01234567"),
            Some(0),
            "reason: op_time_epoch"
        );
        assert_eq!(
            op_time("20261201T000000Z-01234567"),
            Some(1_796_083_200),
            "reason: op_time_date"
        );
        assert_eq!(
            op_time("20261301T000000Z-01234567"),
            None,
            "reason: op_time_bad_month"
        );
    }

    #[test]
    fn publish_adds_one_checked_line() {
        let dd = dirs();
        let t = dd.0.join("etc/customers");
        let lk = dd.0.join("results/.tables.lock");
        let rule = TableRule {
            owner_uid: me(),
            read_policy: policy,
        };
        let code = publish(
            &t,
            &lk,
            rule,
            "acmetrade",
            (130, "s-cccccc", "new.example.test"),
            false,
            || Some([1, 2, 3, 4, 5]),
        )
        .unwrap();
        assert_eq!(code, ct_code([1, 2, 3, 4, 5]), "reason: publish_code");
        assert!(gate::code_ok(&code), "reason: publish_code_shape");
        let back = gate::read_table(&t, "acmetrade", rule).unwrap();
        assert!(
            back.iter()
                .any(|c| c.code == code && c.vmid == 130 && c.domain == "new.example.test"),
            "reason: publish_readback"
        );
        assert_eq!(
            publish(
                &t,
                &lk,
                rule,
                "acmetrade",
                (120, "s-dddddd", "x.example.test"),
                false,
                || Some([9; 5])
            ),
            Err("table_conflict"),
            "reason: publish_vmid_conflict"
        );
        assert_eq!(
            publish(
                &t,
                &lk,
                rule,
                "acmetrade",
                (131, "s-dddddd", "new.example.test"),
                false,
                || Some([9; 5])
            ),
            Err("table_conflict"),
            "reason: publish_domain_conflict"
        );
    }

    // ---- an owner's own domain (SPEC-custom-domain-fields-6770f-1202 §2) ----

    fn own_setup(b: &Path) {
        mkdir(&b.join("store").join(d::TOKENS_DIR), 0o700);
        mkdir(&b.join("etc").join(d::CUSTOM_POLICY_DIR), 0o755);
        write(
            &b.join("etc").join(d::CUSTOM_POLICY_DIR).join("acmetrade"),
            "on\n",
        );
        write(&b.join("etc").join(d::DNS_TARGET_FILE), "203.0.113.7\n");
    }

    /// Plan and apply an own domain through the gate's code; the operation id and the token.
    fn own_applied(b: &Path, domain: &str, www: Option<&str>) -> (String, String) {
        let at = gate_at(b);
        let out = d::plan_with(at, &tenant(), "create", domain, www, NOW).expect("own plan");
        let tok = out
            .lines()
            .find_map(|l| l.strip_prefix("verify_txt_value "))
            .unwrap()
            .to_owned();
        let a = d::apply(at, &tenant(), &sign(&out), NOW, &Starts).expect("own apply");
        (a.split(' ').nth(1).unwrap().to_owned(), tok)
    }

    #[test]
    fn own_domain_job_opens_to_waiting_dns_with_its_dns_lines() {
        let dd = dirs();
        own_setup(&dd.0);
        let (op, tok) = own_applied(&dd.0, "own.example", Some("with_www"));
        let mut rec = Rec::default();
        let done = run(&work(&dd.0), &op, &mut rec).expect("run");
        assert_eq!(
            rec.0,
            ["create_own t-zz9zz9 acmetrade own.example with_www"],
            "reason: own_create_own_called"
        );
        assert!(
            matches!(done, Done::WaitingDns(_)),
            "reason: own_waiting_dns"
        );
        assert_eq!(
            result(&dd.0, &op),
            format!(
                "waiting_dns\naction create\nsite_code cdefghij\ndomain own.example\n\
                 dns_target 203.0.113.7\ndns_names own.example,www.own.example\n\
                 verify_txt_name _ez2-verify.own.example\nverify_txt_value {tok}\n"
            ),
            "reason: own_result_lines"
        );
        // a subdomain: its own name only
        let (op, _) = own_applied(&dd.0, "shop.brand.example", None);
        let mut rec = Rec::default();
        run(&work(&dd.0), &op, &mut rec).expect("run");
        assert!(
            result(&dd.0, &op).contains("\ndns_names shop.brand.example\n"),
            "reason: own_sub_names"
        );
        // a platform zone create never goes the own way
        let (op, _) = applied(&dd.0, "create", "new.example.test");
        let mut rec = Rec::default();
        run(&work(&dd.0), &op, &mut rec).expect("run");
        assert!(
            rec.0[0].starts_with("create t-zz9zz9 acmetrade new.example.test"),
            "reason: zone_create_not_own"
        );
    }

    #[test]
    fn own_domain_job_stops_before_anything_on_roots_own_files() {
        // root's policy off after the gate applied ⇒ invalid_domain, nothing carried out
        let dd = dirs();
        own_setup(&dd.0);
        let (op, _) = own_applied(&dd.0, "own.example", Some("apex_only"));
        write(
            &dd.0
                .join("etc")
                .join(d::CUSTOM_POLICY_DIR)
                .join("acmetrade"),
            "off\n",
        );
        let mut rec = Rec::default();
        assert_eq!(
            run(&work(&dd.0), &op, &mut rec).expect("run"),
            Done::Failed("invalid_domain"),
            "reason: own_root_policy_off"
        );
        assert!(rec.0.is_empty(), "reason: own_policy_off_nothing");
        // no entry address to show ⇒ unavailable before anything
        let dd = dirs();
        own_setup(&dd.0);
        let (op, _) = own_applied(&dd.0, "own.example", Some("apex_only"));
        std::fs::remove_file(dd.0.join("etc").join(d::DNS_TARGET_FILE)).unwrap();
        let mut rec = Rec::default();
        assert_eq!(
            run(&work(&dd.0), &op, &mut rec).expect("run"),
            Done::Failed("unavailable"),
            "reason: own_no_target"
        );
        assert!(rec.0.is_empty(), "reason: own_no_target_nothing");
        // another tenant's live parent appeared ⇒ refused at root too
        let dd = dirs();
        own_setup(&dd.0);
        let (op, _) = own_applied(&dd.0, "shop.own.example", None);
        mkdir(&dd.0.join("etc").join(d::VERIFIED_DIR), 0o755);
        write(
            &dd.0.join("etc").join(d::VERIFIED_DIR).join("own.example"),
            "other\n",
        );
        let mut rec = Rec::default();
        assert_eq!(
            run(&work(&dd.0), &op, &mut rec).expect("run"),
            Done::Failed("invalid_domain"),
            "reason: own_root_parent_taken"
        );
        assert!(rec.0.is_empty(), "reason: own_parent_taken_nothing");
    }

    /// 3e53b M1: an own domain another tenant only waits on (its DNS never proved) holds
    /// nothing, neither the name, its parent nor its child; this tenant's own row does.
    #[test]
    fn another_tenants_waiting_own_domain_holds_nothing() {
        for (theirs, ours) in [
            ("own.example", "own.example"),
            ("own.example", "shop.own.example"),
            ("shop.own.example", "own.example"),
        ] {
            let dd = dirs();
            own_setup(&dd.0);
            write(
                &dd.0.join("etc/customers/other.list"),
                &format!(
                    "ct bcdefghi 120 s-bbbbbb other.example.com\nct bcdefghj 122 s-bbbbbc {theirs} waiting\n"
                ),
            );
            let www = (ours == "own.example").then_some("apex_only");
            let (op, _) = own_applied(&dd.0, ours, www);
            let mut rec = Rec::default();
            let done = run(&work(&dd.0), &op, &mut rec).expect("run");
            assert!(
                matches!(done, Done::WaitingDns(_)),
                "reason: m1_other_waiting_not_held {theirs} {ours} {done:?}"
            );
            assert_eq!(
                rec.0.len(),
                1,
                "reason: m1_create_own_called {theirs} {ours}"
            );
        }
        // control: the same tenant's own row (waiting or live) holds the name at the gate
        let dd = dirs();
        own_setup(&dd.0);
        let at = gate_at(&dd.0);
        let mut t = tenant();
        t.sites.push(("cdefghij", "own.example"));
        assert_eq!(
            d::plan_with(at, &t, "create", "own.example", None, NOW).err(),
            Some(Some("dns_name_taken")),
            "reason: m1_own_row_held_gate"
        );
        // ... and at root, when the row appears after the gate applied
        let (op, _) = own_applied(&dd.0, "own.example", Some("apex_only"));
        write(
            &dd.0.join("etc/customers/acmetrade.list"),
            "plan 50000000000\nct abcdefgh 115 s-aaaaaa shop.example.test\nct cdefghij 121 s-cccccc own.example\n",
        );
        let mut rec = Rec::default();
        assert_eq!(
            run(&work(&dd.0), &op, &mut rec).expect("run"),
            Done::Failed("already_used"),
            "reason: m1_own_row_held_root"
        );
        assert!(rec.0.is_empty(), "reason: m1_own_row_nothing");
    }

    /// 3e53b M1 at the table: an own domain may be listed under two tenants, never twice
    /// under one; a platform zone name stays once across all.
    #[test]
    fn publish_lets_an_own_domain_wait_under_two_tenants() {
        let dd = dirs();
        let t = dd.0.join("etc/customers");
        let lk = dd.0.join("results/.tables.lock");
        let rule = TableRule {
            owner_uid: me(),
            read_policy: policy,
        };
        write(
            &t.join("other.list"),
            "ct bcdefghi 120 s-bbbbbb other.example.com\nct bcdefghj 122 s-bbbbbc wait.example waiting\n",
        );
        let row = (131, "s-dddddd", "wait.example");
        let code = publish(&t, &lk, rule, "acmetrade", row, true, || Some([7; 5]));
        assert!(
            code.is_ok(),
            "reason: m1_publish_other_tenants_waiting {code:?}"
        );
        assert!(
            std::fs::read_to_string(t.join("acmetrade.list"))
                .unwrap()
                .ends_with(&format!(
                    "ct {} 131 s-dddddd wait.example waiting\n",
                    code.unwrap()
                )),
            "reason: m1_publish_marks_waiting"
        );
        // both tenants' tables still read whole (the gate's cross check lets two waits be)
        assert!(
            gate::own_table(&t, "acmetrade", rule).is_some(),
            "reason: m1_mine_reads"
        );
        assert!(
            gate::own_table(&t, "other", rule).is_some(),
            "reason: m1_theirs_reads"
        );
        let row = (134, "s-gggggg", "other.example.com");
        assert_eq!(
            publish(&t, &lk, rule, "acmetrade", row, true, || Some([5; 5])),
            Err("table_conflict"),
            "reason: m1_publish_live_name_held"
        );
        let row = (132, "s-eeeeee", "shop.example.test");
        assert_eq!(
            publish(&t, &lk, rule, "acmetrade", row, true, || Some([8; 5])),
            Err("table_conflict"),
            "reason: m1_publish_own_twice"
        );
        // the same tenant's own waiting name, listed again (only `mine` holds it: waiting,
        // not live, so the live check alone lets it through)
        let row = (135, "s-hhhhhh", "wait.example");
        assert_eq!(
            publish(&t, &lk, rule, "acmetrade", row, true, || Some([9; 5])),
            Err("table_conflict"),
            "reason: m1_publish_own_waiting_twice"
        );
        let row = (133, "s-ffffff", "other.example.com");
        assert_eq!(
            publish(&t, &lk, rule, "other", row, false, || Some([6; 5])),
            Err("table_conflict"),
            "reason: m1_publish_zone_once"
        );
    }

    /// Go-live with one tenant waiting on `own.example` (with www) and another tenant waiting
    /// on `rows_other` (its own row line(s)); the operation id of a fresh signed go-live.
    fn golive_ready(b: &Path, rows_other: &str) -> String {
        own_setup(b);
        let _ = own_applied(b, "own.example", Some("with_www"));
        write(
            &b.join("etc/customers/acmetrade.list"),
            "plan 50000000000\nct abcdefgh 115 s-aaaaaa shop.example.test\nct cdefghij 121 s-cccccc own.example waiting\n",
        );
        write(&b.join("etc/customers/other.list"), rows_other);
        golive_op(b)
    }

    fn golive_op(b: &Path) -> String {
        let at = gate_at(b);
        let mut t = tenant();
        t.sites.push(("cdefghij", "own.example"));
        let out = d::plan(at, &t, "golive", "cdefghij", NOW).expect("golive plan");
        let a = d::apply(at, &t, &sign(&out), NOW, &Starts).expect("golive apply");
        a.split(' ').nth(1).unwrap().to_owned()
    }

    fn verified(b: &Path, domain: &str) -> Option<String> {
        std::fs::read_to_string(b.join("etc").join(d::VERIFIED_DIR).join(domain)).ok()
    }

    fn token_file(b: &Path) -> PathBuf {
        b.join("store")
            .join(d::TOKENS_DIR)
            .join("acmetrade@own.example")
    }

    /// 08de5 05:53: a row the gate would not read (domain over gate::DOMAIN_MAX) is refused
    /// before anything is written; 47 is written.
    #[test]
    fn publish_never_writes_a_row_the_gate_cannot_read() {
        let dd = dirs();
        let t = dd.0.join("etc/customers");
        let lk = dd.0.join("results/.tables.lock");
        let rule = TableRule {
            owner_uid: me(),
            read_policy: policy,
        };
        let before = std::fs::read_to_string(t.join("acmetrade.list")).unwrap();
        let d48 = format!("{}.example", "a".repeat(40));
        assert_eq!(
            publish(
                &t,
                &lk,
                rule,
                "acmetrade",
                (140, "s-hhhhhh", &d48),
                true,
                || Some([3; 5])
            ),
            Err("table_row_bad"),
            "reason: publish_48_refused"
        );
        assert_eq!(
            std::fs::read_to_string(t.join("acmetrade.list")).unwrap(),
            before,
            "reason: publish_48_nothing_written"
        );
        let d47 = format!("{}.example", "a".repeat(39));
        assert!(
            publish(
                &t,
                &lk,
                rule,
                "acmetrade",
                (140, "s-hhhhhh", &d47),
                true,
                || Some([3; 5])
            )
            .is_ok(),
            "reason: publish_47_written"
        );
        assert!(
            gate::own_table(&t, "acmetrade", rule).is_some(),
            "reason: publish_47_reads"
        );
    }

    /// 3e53b L6: another tenant's live row on the name stops an own create at root, before
    /// anything is carried out (a waiting one does not: m1 above).
    #[test]
    fn another_tenants_live_row_stops_an_own_create_at_root() {
        let dd = dirs();
        own_setup(&dd.0);
        let (op, _) = own_applied(&dd.0, "own.example", Some("apex_only"));
        write(
            &dd.0.join("etc/customers/other.list"),
            "ct bcdefghi 120 s-bbbbbb other.example.com\nct bcdefghj 122 s-bbbbbc own.example\n",
        );
        let mut rec = Rec::default();
        assert_eq!(
            run(&work(&dd.0), &op, &mut rec).expect("run"),
            Done::Failed("already_used"),
            "reason: l6_other_live_row"
        );
        assert!(rec.0.is_empty(), "reason: l6_nothing");
    }

    /// 3e53b M1 (the tenant's own side): a name already in this tenant's own table, even only
    /// waiting, stops a second own create at root, before anything is carried out.
    #[test]
    fn the_tenants_own_row_stops_a_second_own_create_at_root() {
        let dd = dirs();
        own_setup(&dd.0);
        let (op, _) = own_applied(&dd.0, "own.example", Some("apex_only"));
        write(
            &dd.0.join("etc/customers/acmetrade.list"),
            "plan 50000000000\nct abcdefgh 115 s-aaaaaa shop.example.test\nct cdefghij 121 s-cccccc own.example waiting\n",
        );
        let mut rec = Rec::default();
        assert_eq!(
            run(&work(&dd.0), &op, &mut rec).expect("run"),
            Done::Failed("already_used"),
            "reason: m1_own_row_held"
        );
        assert!(rec.0.is_empty(), "reason: m1_own_row_nothing");
    }

    /// 3e53b L9: a lost (or live) row never goes live again.
    #[test]
    fn golive_takes_only_a_waiting_row() {
        for mark in [" lost", ""] {
            let dd = dirs();
            let op = golive_ready(&dd.0, "ct bcdefghi 120 s-bbbbbb other.example.com\n");
            write(
                &dd.0.join("etc/customers/acmetrade.list"),
                &format!(
                    "plan 50000000000\nct abcdefgh 115 s-aaaaaa shop.example.test\nct cdefghij 121 s-cccccc own.example{mark}\n"
                ),
            );
            let mut rec = Rec(Vec::new(), None, true, None);
            assert_eq!(
                run(&work(&dd.0), &op, &mut rec).expect("run"),
                Done::Failed("state_changed"),
                "reason: l9_not_waiting {mark:?}"
            );
            assert!(rec.0.is_empty(), "reason: l9_nothing {mark:?}");
        }
    }

    /// 3e53b L8: the books are worked out whole before any write: this tenant's row not
    /// waiting ⇒ nothing written, other tenants' rows stay waiting.
    #[test]
    fn settle_writes_nothing_unless_this_tenants_row_is_there() {
        let dd = dirs();
        let other = "ct bcdefghj 122 s-bbbbbc own.example waiting\n";
        write(&dd.0.join("etc/customers/other.list"), other);
        let go = GoLive {
            code: "cdefghij".into(),
            site: "s-bbbbbc".into(),
            domain: "own.example".into(),
            names: vec!["own.example".into()],
            dns_target: "203.0.113.7".into(),
            token: "x".repeat(22),
        };
        let lock = dd.0.join("results/.tables.lock");
        assert_eq!(
            settle_live(&work(&dd.0), &lock, "acmetrade", &go),
            Err("table_conflict"),
            "reason: l8_own_row_missing"
        );
        assert_eq!(
            std::fs::read_to_string(dd.0.join("etc/customers/other.list")).unwrap(),
            other,
            "reason: l8_others_untouched"
        );
    }

    /// 6b step 0 (ebab8 05:28): until the platform's own blocks take only Cloudflare (6c), no
    /// go-live gets past the first step, and nothing is looked at or written.
    #[test]
    fn golive_never_succeeds_before_the_shield() {
        let dd = dirs();
        let op = golive_ready(&dd.0, "ct bcdefghi 120 s-bbbbbb other.example.com\n");
        let mut rec = Rec::default();
        assert_eq!(
            run(&work(&dd.0), &op, &mut rec).expect("run"),
            Done::Failed("platform_not_shielded"),
            "reason: golive_step0"
        );
        assert_eq!(rec.0, ["shielded"], "reason: golive_step0_nothing_else");
        assert_eq!(
            verified(&dd.0, "own.example"),
            None,
            "reason: golive_step0_no_claim"
        );
        assert!(
            result(&dd.0, &op).starts_with("failed\n"),
            "reason: golive_step0_result"
        );
        // a carrying-out that does not say is not guarded
        struct Silent;
        impl Does for Silent {
            fn create(&mut self, _: &str, _: &str, _: &str, _: &str) -> Done {
                Done::Failed("x")
            }
            fn archive(&mut self, _: &str, _: &str, _: &str, _: &str) -> Done {
                Done::Failed("x")
            }
            fn remove(&mut self, _: &str, _: &str, _: &str, _: &str) -> Done {
                Done::Failed("x")
            }
        }
        assert!(
            !Silent.shielded(&[]).is_empty(),
            "reason: golive_default_not_shielded"
        );
    }

    /// ebab8 12:18 one: until go-live is open on the host the worker refuses
    /// `golive_not_ready` before step 0: nothing looked at, nothing claimed.
    #[test]
    fn golive_is_refused_until_it_is_open() {
        let dd = dirs();
        let op = golive_ready(&dd.0, "ct bcdefghi 120 s-bbbbbb other.example.com\n");
        struct Closed(Vec<&'static str>);
        impl Does for Closed {
            fn create(&mut self, _: &str, _: &str, _: &str, _: &str) -> Done {
                Done::Failed("x")
            }
            fn archive(&mut self, _: &str, _: &str, _: &str, _: &str) -> Done {
                Done::Failed("x")
            }
            fn remove(&mut self, _: &str, _: &str, _: &str, _: &str) -> Done {
                Done::Failed("x")
            }
            fn shielded(&mut self, _: &[(String, String)]) -> Vec<String> {
                self.0.push("shielded");
                Vec::new()
            }
            fn txt_seen(&mut self, _: &str, _: &str) -> Result<(), &'static str> {
                self.0.push("txt");
                Ok(())
            }
        }
        let mut c = Closed(Vec::new());
        assert_eq!(
            run(&work(&dd.0), &op, &mut c).expect("run"),
            Done::Failed("golive_not_ready"),
            "reason: golive_not_ready"
        );
        assert!(
            c.0.is_empty(),
            "reason: golive_not_ready_nothing_looked_at {:?}",
            c.0
        );
        assert_eq!(
            verified(&dd.0, "own.example"),
            None,
            "reason: golive_not_ready_no_claim"
        );
    }

    /// 3e53b M1: a site code is left out only when every row with it is the same live own
    /// row with its record; a code also on a waiting row, under another domain, or on a
    /// platform row (no record) is a platform block.
    #[test]
    fn own_live_codes_need_every_row_of_the_code_to_agree() {
        let ct = |site: &str, domain: &str, mark: gate::Mark| gate::Ct {
            code: "bcdefghi".into(),
            vmid: 120,
            site: site.into(),
            domain: domain.into(),
            mark,
        };
        let rec = |d: &str| d != "plat.example";
        let rows = [
            ct("s-aaaaaa", "a.example", gate::Mark::Live),
            ct("s-bbbbbb", "b.example", gate::Mark::Live),
            ct("s-bbbbbb", "b.example", gate::Mark::Waiting),
            ct("s-cccccc", "c.example", gate::Mark::Live),
            ct("s-cccccc", "c2.example", gate::Mark::Live),
            ct("s-dddddd", "d.example", gate::Mark::Live),
            ct("s-dddddd", "plat.example", gate::Mark::Live),
            ct("s-eeeeee", "e.example", gate::Mark::Live),
            ct("s-eeeeee", "e.example", gate::Mark::Live),
        ];
        assert_eq!(
            own_live_of(&rows, rec),
            [
                ("s-aaaaaa".to_owned(), "a.example".to_owned()),
                ("s-eeeeee".to_owned(), "e.example".to_owned())
            ],
            "reason: own_live_rows_agree"
        );
    }

    /// Plan A step 0 (ebab8 10:07 2): a live own domain (its row live, its `site-domains`
    /// record there) is the only block left out, passed by its site code; a row only waiting,
    /// or live without the record, is a platform block like any other.
    #[test]
    fn golive_step0_leaves_out_only_live_own_domains() {
        let dd = dirs();
        let other = "ct bcdefghi 120 s-bbbbbb other.example.com\nct bcdefghn 126 s-ownliv mine.example\nct bcdefghp 127 s-ownwai wait.example waiting\n";
        let op = golive_ready(&dd.0, other);
        mkdir(&dd.0.join("etc").join(d::VERIFIED_DIR), 0o755);
        write(
            &dd.0.join("etc").join(d::VERIFIED_DIR).join("mine.example"),
            "other\n",
        );
        // a waiting row's name with a record (another tenant's, say) is still not live
        write(
            &dd.0.join("etc").join(d::VERIFIED_DIR).join("wait.example"),
            "other\n",
        );
        let mut rec = Rec::default();
        assert_eq!(
            run(&work(&dd.0), &op, &mut rec).expect("run"),
            Done::Failed("platform_not_shielded"),
            "reason: step0_refused"
        );
        assert_eq!(
            rec.0,
            ["shielded s-ownliv=mine.example"],
            "reason: step0_own_live_only"
        );
    }

    /// 6b / 3e53b M2: root's own TXT look, the claim once, the entry, then the books.
    #[test]
    fn golive_claims_once_then_settles_the_books() {
        let dd = dirs();
        let other = "ct bcdefghi 120 s-bbbbbb other.example.com\nct bcdefghj 122 s-bbbbbc own.example waiting\nct bcdefghk 123 s-bbbbbd shop.own.example waiting\nct bcdefghm 124 s-bbbbbe notown.example waiting\n";
        let op = golive_ready(&dd.0, other);
        assert!(token_file(&dd.0).exists());
        let mut rec = Rec(Vec::new(), None, true, None);
        let done = run(&work(&dd.0), &op, &mut rec).expect("run");
        assert!(
            matches!(done, Done::Succeeded(_)),
            "reason: golive_done {done:?}"
        );
        assert_eq!(
            rec.0,
            [
                "shielded",
                "txt own.example 22",
                "golive t-zz9zz9 acmetrade cdefghij own.example own.example,www.own.example 203.0.113.7 22"
            ],
            "reason: golive_order"
        );
        assert_eq!(
            verified(&dd.0, "own.example").as_deref(),
            Some("acmetrade\n"),
            "reason: golive_claimed"
        );
        let mine = std::fs::read_to_string(dd.0.join("etc/customers/acmetrade.list")).unwrap();
        assert!(
            mine.contains("\nct cdefghij 121 s-cccccc own.example\n"),
            "reason: golive_row_live {mine}"
        );
        let theirs = std::fs::read_to_string(dd.0.join("etc/customers/other.list")).unwrap();
        assert_eq!(
            theirs,
            "ct bcdefghi 120 s-bbbbbb other.example.com\nct bcdefghj 122 s-bbbbbc own.example lost\nct bcdefghk 123 s-bbbbbd shop.own.example lost\nct bcdefghm 124 s-bbbbbe notown.example waiting\n",
            "reason: golive_others_lost"
        );
        assert!(!token_file(&dd.0).exists(), "reason: golive_token_dropped");
        // both tables still read whole
        let rule = TableRule {
            owner_uid: me(),
            read_policy: policy,
        };
        let t = dd.0.join("etc/customers");
        assert!(
            gate::own_table(&t, "acmetrade", rule).is_some(),
            "reason: golive_mine_reads"
        );
        assert!(
            gate::own_table(&t, "other", rule).is_some(),
            "reason: golive_theirs_reads"
        );
    }

    /// ebab8 06:07 (SPEC §1.4): a name under a PRIVATE-section shared suffix (`*.github.io`)
    /// is not refused by the suffix list; what stops a stranger is the TXT root reads itself.
    #[test]
    fn shared_suffix_name_plans_but_never_goes_live_without_the_txt() {
        let dd = dirs();
        let b = &dd.0;
        own_setup(b);
        // planned like any other own name: github.io is not an ICANN suffix, so the name is
        // not a root (no www choice) and not refused as a public suffix
        let at = gate_at(b);
        assert_eq!(
            d::plan_with(
                at,
                &tenant(),
                "create",
                "user.github.io",
                Some("apex_only"),
                NOW
            ),
            Err(Some("www_mode_not_root")),
            "reason: shared_suffix_not_root"
        );
        let _ = own_applied(b, "user.github.io", None);
        write(
            &b.join("etc/customers/acmetrade.list"),
            "plan 50000000000\nct abcdefgh 115 s-aaaaaa shop.example.test\nct cdefghij 121 s-cccccc user.github.io waiting\n",
        );
        write(
            &b.join("etc/customers/other.list"),
            "ct bcdefghi 120 s-bbbbbb other.example.com\n",
        );
        let mut t = tenant();
        t.sites.push(("cdefghij", "user.github.io"));
        let out = d::plan(at, &t, "golive", "cdefghij", NOW).expect("golive plan");
        let a = d::apply(at, &t, &sign(&out), NOW, &Starts).expect("golive apply");
        let op = a.split(' ').nth(1).unwrap().to_owned();
        // the TXT is not there: refused before the entry is asked, nothing claimed
        let mut rec = Rec(Vec::new(), None, true, Some("dns_txt_not_ready"));
        assert_eq!(
            run(&work(b), &op, &mut rec).expect("run"),
            Done::Failed("dns_txt_not_ready"),
            "reason: shared_suffix_txt_required"
        );
        assert_eq!(rec.0.len(), 2, "reason: shared_suffix_no_entry");
        assert_eq!(
            verified(b, "user.github.io"),
            None,
            "reason: shared_suffix_no_claim"
        );
    }

    #[test]
    fn golive_stops_without_a_trace_when_the_txt_or_the_entry_fails() {
        // root does not see the TXT: nothing claimed, the entry never asked
        let dd = dirs();
        let op = golive_ready(&dd.0, "ct bcdefghi 120 s-bbbbbb other.example.com\n");
        let mut rec = Rec(Vec::new(), None, true, Some("dns_txt_not_ready"));
        assert_eq!(
            run(&work(&dd.0), &op, &mut rec).expect("run"),
            Done::Failed("dns_txt_not_ready"),
            "reason: golive_txt"
        );
        assert_eq!(rec.0.len(), 2, "reason: golive_txt_no_entry");
        assert_eq!(
            verified(&dd.0, "own.example"),
            None,
            "reason: golive_txt_no_claim"
        );
        // the entry fails: the claim is given back, rows and token as they were
        let dd = dirs();
        let op = golive_ready(&dd.0, "ct bcdefghj 122 s-bbbbbc own.example waiting\n");
        let mut rec = Rec(Vec::new(), Some(Done::Failed("cert_failed")), true, None);
        assert_eq!(
            run(&work(&dd.0), &op, &mut rec).expect("run"),
            Done::Failed("cert_failed"),
            "reason: golive_entry_failed"
        );
        assert_eq!(
            verified(&dd.0, "own.example"),
            None,
            "reason: golive_claim_given_back"
        );
        assert!(token_file(&dd.0).exists(), "reason: golive_token_kept");
        assert!(
            std::fs::read_to_string(dd.0.join("etc/customers/other.list"))
                .unwrap()
                .ends_with("own.example waiting\n"),
            "reason: golive_other_still_waiting"
        );
        // the entry half done: the claim stays for a person
        let dd = dirs();
        let op = golive_ready(&dd.0, "ct bcdefghi 120 s-bbbbbb other.example.com\n");
        let mut rec = Rec(
            Vec::new(),
            Some(Done::NeedsRecovery("health_failed")),
            true,
            None,
        );
        assert_eq!(
            run(&work(&dd.0), &op, &mut rec).expect("run"),
            Done::NeedsRecovery("health_failed"),
            "reason: golive_half"
        );
        assert_eq!(
            verified(&dd.0, "own.example").as_deref(),
            Some("acmetrade\n"),
            "reason: golive_half_claim_kept"
        );
    }

    /// The claim is written once: a record already there (another tenant first, or a parent /
    /// child of it live) refuses before the entry.
    #[test]
    fn golive_claim_is_refused_when_the_name_went_live_meanwhile() {
        for (name, owner) in [
            ("own.example", "acmetrade\n"),
            ("own.example", "other\n"),
            ("shop.own.example", "other\n"),
        ] {
            let dd = dirs();
            let op = golive_ready(&dd.0, "ct bcdefghi 120 s-bbbbbb other.example.com\n");
            // written after the gate applied, before the worker
            mkdir(&dd.0.join("etc").join(d::VERIFIED_DIR), 0o755);
            write(&dd.0.join("etc").join(d::VERIFIED_DIR).join(name), owner);
            let mut rec = Rec(Vec::new(), None, true, None);
            let done = run(&work(&dd.0), &op, &mut rec).expect("run");
            assert!(
                matches!(done, Done::Failed(_)),
                "reason: golive_meanwhile {name} {owner} {done:?}"
            );
            assert!(
                !rec.0.iter().any(|c| c.starts_with("golive ")),
                "reason: golive_meanwhile_no_entry {name}"
            );
            assert_eq!(
                verified(&dd.0, name).as_deref(),
                Some(owner),
                "reason: golive_meanwhile_record_untouched {name}"
            );
        }
        // the claim step alone: a record already there = domain_taken, not overwritten
        let dd = dirs();
        own_setup(&dd.0);
        mkdir(&dd.0.join("etc").join(d::VERIFIED_DIR), 0o755);
        write(
            &dd.0.join("etc").join(d::VERIFIED_DIR).join("own.example"),
            "acmetrade\n",
        );
        let lock = dd.0.join("results/.tables.lock");
        assert_eq!(
            claim_domain(&work(&dd.0), &lock, "acmetrade", "own.example", &|| Ok(())),
            Err("domain_taken"),
            "reason: golive_claim_once"
        );
        assert_eq!(
            claim_domain(
                &work(&dd.0),
                &lock,
                "acmetrade",
                "fresh.example",
                &|| Ok(())
            ),
            Ok(()),
            "reason: golive_claim_fresh"
        );
        assert_eq!(
            give_back(&work(&dd.0), &lock, "other", "fresh.example"),
            Err("unavailable"),
            "reason: golive_give_back_only_own"
        );
        assert_eq!(
            give_back(&work(&dd.0), &lock, "acmetrade", "fresh.example"),
            Ok(()),
            "reason: golive_give_back_own"
        );
    }

    /// f163c M1 (12-02): the result files a remove leaves are the shared fixtures the gate's
    /// status test reads back (site_operation_dispatch) and aibd parses after it; the success
    /// lines are site_remove_op's (site code and domain).
    #[test]
    fn remove_results_are_the_shared_fixtures() {
        let ok = Done::Succeeded(vec![
            ("site_code", "abcdefgh".into()),
            ("domain", "shop.sonar-inc.dev".into()),
        ]);
        assert_eq!(
            result_text(&ok, "remove"),
            include_str!("../fixtures/site-ops/result-remove-succeeded.txt"),
            "reason: fixture_result_remove_succeeded"
        );
        assert_eq!(
            result_text(&Done::NeedsRecovery("remove_destroy"), "remove"),
            include_str!("../fixtures/site-ops/result-remove-needs-recovery.txt"),
            "reason: fixture_result_remove_needs_recovery"
        );
        // f163c L1 (0e74542d9d): the page's most common end, a refusal with its code
        assert_eq!(
            result_text(&Done::Failed("not_archived"), "remove"),
            include_str!("../fixtures/site-ops/result-remove-failed.txt"),
            "reason: fixture_result_remove_failed"
        );
    }

    /// b (f163c dispatch L1, ebab8 12-03 11:32): what changes after the checks before step 0
    /// and before the claim — the site archived, its row taken out, another operation on the
    /// site consumed — is seen again under the tables lock: `state_changed`, no claim, no
    /// entry. The fake makes the change when root looks at the TXT (step 1).
    #[test]
    fn golive_looks_at_its_site_again_under_the_lock() {
        struct Meanwhile(Rec, Box<dyn FnMut()>);
        impl Does for Meanwhile {
            fn golive_open(&self) -> bool {
                true
            }
            fn create(&mut self, t: &str, g: &str, dom: &str, op: &str) -> Done {
                self.0.create(t, g, dom, op)
            }
            fn archive(&mut self, t: &str, g: &str, code: &str, op: &str) -> Done {
                self.0.archive(t, g, code, op)
            }
            fn remove(&mut self, t: &str, g: &str, code: &str, op: &str) -> Done {
                self.0.remove(t, g, code, op)
            }
            fn shielded(&mut self, own_live: &[(String, String)]) -> Vec<String> {
                self.0.shielded(own_live)
            }
            fn txt_seen(&mut self, dom: &str, tok: &str) -> Result<(), &'static str> {
                (self.1)();
                self.0.txt_seen(dom, tok)
            }
            fn golive(&mut self, t: &str, g: &str, go: &GoLive, own: &[(String, String)]) -> Done {
                self.0.golive(t, g, go, own)
            }
        }
        let other = "ct bcdefghi 120 s-bbbbbb other.example.com\n";
        for case in ["archived", "row_gone", "other_op", "control"] {
            let dd = dirs();
            let op = golive_ready(&dd.0, other);
            let b = dd.0.clone();
            let change: Box<dyn FnMut()> = match case {
                "archived" => Box::new(move || mark_archived(&b, "cdefghij", "archived\n")),
                "row_gone" => Box::new(move || {
                    write(
                        &b.join("etc/customers/acmetrade.list"),
                        "plan 50000000000\nct abcdefgh 115 s-aaaaaa shop.example.test\n",
                    )
                }),
                // an archive of the site whose plan the gate consumed (its worker not started)
                "other_op" => Box::new(move || {
                    let at = gate_at(&b);
                    let mut t = tenant();
                    t.sites.push(("cdefghij", "own.example"));
                    let out = d::plan(at, &t, "archive", "cdefghij", NOW).expect("archive plan");
                    let id = out
                        .lines()
                        .find_map(|l| l.strip_prefix("plan_id "))
                        .unwrap()
                        .to_owned();
                    let op2 = d::new_op_id(NOW + 1).unwrap();
                    aib_cloud_host::site_operation_replay::consume(
                        &b.join("store/consumed"),
                        &id,
                        &op2,
                    )
                    .unwrap();
                }),
                _ => Box::new(|| {}),
            };
            let mut m = Meanwhile(Rec(Vec::new(), None, true, None), change);
            let done = run(&work(&dd.0), &op, &mut m).expect("run");
            if case == "control" {
                assert!(
                    matches!(done, Done::Succeeded(_)),
                    "reason: golive_lock_control {done:?}"
                );
                continue;
            }
            assert_eq!(
                done,
                Done::Failed("state_changed"),
                "reason: golive_lock_recheck {case}"
            );
            assert!(
                !m.0 .0.iter().any(|c| c.starts_with("golive ")),
                "reason: golive_lock_no_entry {case}"
            );
            assert_eq!(
                verified(&dd.0, "own.example"),
                None,
                "reason: golive_lock_no_claim {case}"
            );
        }
    }

    /// d (216d5 N2): a site whose domain changed after the archive plan is not archived.
    #[test]
    fn a_site_whose_domain_changed_is_not_archived() {
        refused_after("archive", "abcdefgh", "state_changed", |b, _, _| {
            write(
                &b.join("etc/customers/acmetrade.list"),
                "plan 50000000000\nct abcdefgh 115 s-aaaaaa else.example.test\n",
            );
        });
    }

    /// d (216d5 N2): the signed days must be the archive's own; the domain the row's.
    #[test]
    fn an_archive_plan_is_carried_out_only_as_signed() {
        let signed = |domain: Option<&str>, days: Option<u32>| d::Stored {
            tenant: "acmetrade".into(),
            serial: "0123456789abcdef".into(),
            action: "archive".into(),
            target: "abcdefgh".into(),
            nonce: [0; 32],
            issued: NOW,
            expires: NOW + 600,
            domain: domain.map(str::to_owned),
            www: None,
            retention_days: days,
        };
        let days = u32::try_from(crate::site_archive::RETAIN_DAYS).unwrap();
        assert!(
            archive_as_signed(
                &signed(Some("shop.example.test"), Some(days)),
                "shop.example.test"
            ),
            "reason: archive_signed_control"
        );
        for (dom, r, why) in [
            (Some("shop.example.test"), Some(days + 1), "other_days"),
            (Some("shop.example.test"), None, "no_days"),
            (Some("else.example.test"), Some(days), "other_domain"),
            (None, Some(days), "no_domain"),
        ] {
            assert!(
                !archive_as_signed(&signed(dom, r), "shop.example.test"),
                "reason: archive_not_as_signed {why}"
            );
        }
    }
}
