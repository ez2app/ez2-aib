//! Root's worker for a v2 `push` operation (DESIGN-site-push-worker-001c4-1208): the checks
//! (record ↔ plan ↔ consumed marker, root's own tables and stage marker, the staged package read
//! again and hashed again) and the order of the steps in the container, behind [`PushHost`].
//! Every write into the site's folder is the host's, as the site's own user; root writes only its
//! own `site-pushes/<code>/` (the old files, the ledger).

use crate::gate::{self, TableRule};
use crate::site_operation_dispatch as d;
use crate::site_operation_worker::{op_time, Done, WorkPlace, SITE_TENANTS, START_GRACE_SECS};
use crate::site_push_back::{self as back, Kept, Mark};
use crate::site_push_plan::{self as plan, PlanV2};
use crate::site_push_stage::{self as stage, Stage, Who};
use crate::site_push_tar as tar;
use std::path::{Path, PathBuf};

/// Root's push folder under the host state (`/var/lib/ez2-host-state`).
pub const PUSHES: &str = plan::PUSHES_DIR;
/// The ledger the gate's `site-push-list` reads ([`plan::ledger_path`]).
pub const LEDGER: &str = "ledger";

/// What [`check`] found good: the site, the package, the plan's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushJob {
    pub gate_tenant: String,
    /// the card that asked
    pub serial: String,
    pub tenant: String,
    pub plan_id: String,
    /// the container code (the table's 2nd word, the plan's target): root's ledger folder and stage marker
    pub code: String,
    /// the host's site code (the table's 4th word, `s-…` / `site…`, checked by the gate's `site_ok`): the
    /// site's own user and `/var/www/<site>` in its container, as `site create` made them (aeb5c X1)
    pub site: String,
    pub vmid: u32,
    pub domain: String,
    pub kind: String,
    pub slug: String,
    pub guard: bool,
    pub pkg_sha256: String,
    pub pkg_bytes: u64,
}

/// A checked package: its bytes and root's own reading of it.
pub struct Package {
    pub bytes: Vec<u8>,
    /// the files in it (`<slug>/…`), sorted
    pub files: Vec<String>,
    /// each file with the SHA-256 of its bytes in the package (the last entry of a name wins, as
    /// tar -x leaves it), sorted: what must be on the site after the unpack
    pub sums: Vec<(String, String)>,
    /// the folders in it or above its files, `<slug>` too, the deepest first
    pub dirs: Vec<String>,
}

/// Every folder of a package, named in it or only above a file, the deepest first.
fn folders(r: &tar::Read) -> Vec<String> {
    let mut v = std::collections::BTreeSet::new();
    for e in &r.entries {
        if e.dir {
            v.insert(e.path.clone());
        }
        v.extend(
            e.path
                .match_indices('/')
                .map(|(i, _)| e.path[..i].to_owned()),
        );
    }
    v.into_iter().rev().collect()
}

fn sha_hex(b: &[u8]) -> String {
    use sha2::Digest;
    d::hex(&sha2::Sha256::digest(b))
}

/// The staged file, read through a descriptor that follows no link, owned by the stage's account,
/// no larger than the plan said.
fn read_staged(st: Stage, tenant: &str, put_id: &str, size: u64) -> Option<Vec<u8>> {
    use std::io::Read;
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
        .open(st.dir.join(tenant).join(put_id))
        .ok()?;
    let m = f.metadata().ok()?;
    if !m.is_file() || m.uid() != st.uid || m.mode() & 0o077 != 0 || m.len() != size {
        return None;
    }
    let mut b = Vec::new();
    f.take(size + 1).read_to_end(&mut b).ok()?;
    (b.len() as u64 == size).then_some(b)
}

/// The checks a push and an undo share (design §2 steps 1–2): record ↔ plan ↔ consumed marker,
/// the plan's time, root's own tables and stage marker, the plan's kind and slug.
struct Head {
    p: PlanV2,
    gate_tenant: String,
    serial: String,
    plan_id: String,
    tenant: String,
    vmid: u32,
    site: String,
    domain: String,
    guard: bool,
    now: u64,
}

fn check_head(at: &WorkPlace, op: &str) -> Result<Head, &'static str> {
    let rec =
        d::read_small(&at.store.join("ops").join(op), at.store_uid, 512).ok_or("no_record")?;
    let l: Vec<&str> = rec.lines().collect();
    let [rop, gate_tenant, serial, plan_id] = l[..] else {
        return Err("bad_record");
    };
    if rop != op || rec != format!("{op}\n{gate_tenant}\n{serial}\n{plan_id}\n") {
        return Err("bad_record");
    }
    let text = d::read_small(&at.store.join("plans").join(plan_id), at.store_uid, 2048)
        .ok_or("no_plan")?;
    let p = PlanV2::parse(&text).ok_or("bad_plan")?;
    if p.id() != plan_id || p.tenant != gate_tenant || p.serial != serial {
        return Err("plan_changed");
    }
    let marker = d::read_small(&at.store.join("consumed").join(plan_id), at.store_uid, 64)
        .ok_or("not_consumed")?;
    if marker != format!("{op}\n") {
        return Err("not_consumed");
    }
    // only the unsigned stage push and its undo come this way (the gate's stage-push-apply)
    if !matches!(p.action.as_str(), "push" | "push-undo") || p.get("sign") != Some("none") {
        return Err("bad_plan");
    }
    let t = op_time(op).ok_or("bad_record")?;
    let now = (at.now)();
    if t < p.issued || t > p.expires || t > now {
        return Err("plan_expired");
    }
    if now < p.issued || now > p.expires.saturating_add(START_GRACE_SECS) {
        return Err("plan_expired");
    }
    // root's own files from here
    let tenant = (at.read_policy)(
        &at.etc.join(SITE_TENANTS).join(gate_tenant),
        at.root_uid,
        64,
    )
    .and_then(|t| t.strip_suffix('\n').map(str::to_owned))
    .filter(|t| aib_cloud::site::valid_code(t))
    .ok_or("no_tenant")?;
    let rule = TableRule {
        owner_uid: at.root_uid,
        read_policy: at.read_policy,
    };
    let (mine, _) = gate::own_table(at.tables, gate_tenant, rule).ok_or("no_table")?;
    let row = mine
        .into_iter()
        .find(|c| c.code == p.target)
        .ok_or("site_not_yours")?;
    let domain = p.get("domain").unwrap_or_default();
    if row.domain != domain {
        return Err("state_changed");
    }
    let guard = plan::stage_marker(
        (at.read_policy)(&plan::marker_path(at.etc, &p.target), at.root_uid, 64).as_deref(),
    )
    .ok_or("push_live_refused")?;
    if p.get("guard") != Some(if guard { "yes" } else { "no" }) {
        return Err("push_live_refused");
    }
    // afb95 M2: no guard is built yet, so a site that asks for one is not pushed onto at all
    if guard {
        return Err("push_guard_not_ready");
    }
    let (kind, slug) = (
        p.get("kind").unwrap_or_default(),
        p.get("slug").unwrap_or_default(),
    );
    if !matches!(kind, "plugin" | "theme") || !aib_cloud_host::site_operation_proof::slug_ok(slug) {
        return Err("bad_plan");
    }
    Ok(Head {
        gate_tenant: gate_tenant.to_owned(),
        serial: serial.to_owned(),
        plan_id: plan_id.to_owned(),
        tenant,
        site: row.site.clone(),
        vmid: row.vmid,
        domain: domain.to_owned(),
        guard,
        now,
        p,
    })
}

impl Head {
    fn job(&self, pkg_sha256: &str, pkg_bytes: u64) -> PushJob {
        PushJob {
            gate_tenant: self.gate_tenant.clone(),
            serial: self.serial.clone(),
            tenant: self.tenant.clone(),
            plan_id: self.plan_id.clone(),
            code: self.p.target.clone(),
            site: self.site.clone(),
            vmid: self.vmid,
            domain: self.domain.clone(),
            kind: self.p.get("kind").unwrap_or_default().to_owned(),
            slug: self.p.get("slug").unwrap_or_default().to_owned(),
            guard: self.guard,
            pkg_sha256: pkg_sha256.to_owned(),
            pkg_bytes,
        }
    }
}

/// A checked undo: the site, and the push it takes back as the plan names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoJob {
    /// the site (no package: `pkg_sha256` empty, `pkg_bytes` 0)
    pub job: PushJob,
    pub push_id: String,
    pub pushed_at: String,
}

/// What [`check_v2`] found good, by the plan's action.
pub enum Checked {
    Push(PushJob, Package),
    Undo(UndoJob),
}

/// Every check before anything is changed (design §2 steps 1–3, §3). `Err` is the result code.
pub fn check_v2(at: &WorkPlace, st: Stage, op: &str) -> Result<Checked, &'static str> {
    let h = check_head(at, op)?;
    match h.p.action.as_str() {
        "push" => check_push(&h, st).map(|(j, p)| Checked::Push(j, p)),
        "push-undo" => check_undo(&h).map(Checked::Undo),
        _ => Err("bad_plan"),
    }
}

/// [`check_v2`] for a push only (an undo plan is `bad_plan` here).
pub fn check(at: &WorkPlace, st: Stage, op: &str) -> Result<(PushJob, Package), &'static str> {
    match check_v2(at, st, op)? {
        Checked::Push(j, p) => Ok((j, p)),
        Checked::Undo(_) => Err("bad_plan"),
    }
}

/// The undo's own words: a push id and a time as root writes them in the ledger. Whether that
/// push is still the site's last and standing is [`undo`]'s, under the site's lock.
fn check_undo(h: &Head) -> Result<UndoJob, &'static str> {
    let row = plan::Row {
        push_id: h.p.get("push_id").unwrap_or_default().to_owned(),
        at: h.p.get("pushed_at").unwrap_or_default().to_owned(),
        kind: h.p.get("kind").unwrap_or_default().to_owned(),
        slug: h.p.get("slug").unwrap_or_default().to_owned(),
        state: "applied".into(),
    };
    if plan::ledger_rows(&row.line()).as_deref() != Some(std::slice::from_ref(&row)) {
        return Err("bad_plan");
    }
    Ok(UndoJob {
        job: h.job("", 0),
        push_id: row.push_id,
        pushed_at: row.at,
    })
}

/// The package: the stage's word on it, then its bytes read again and hashed again.
fn check_push(h: &Head, st: Stage) -> Result<(PushJob, Package), &'static str> {
    let p = &h.p;
    let slug = p.get("slug").unwrap_or_default();
    let sha = p.get("pkg_sha256").unwrap_or_default();
    let size: u64 = p
        .get("pkg_bytes")
        .and_then(|s| s.parse().ok())
        .ok_or("bad_plan")?;
    let who = Who {
        tenant: &h.gate_tenant,
        serial: &h.serial,
    };
    let put_id = p.get("put_id").unwrap_or_default();
    // the stage's own words (its meta), then the bytes themselves hashed again: the gate's
    // account could have changed the file after the gate checked it
    let s = stage::staged(st, who, put_id, h.now).ok_or("push_put_unknown")?;
    if s.code != p.target || s.sha256 != sha || s.size != size {
        return Err("push_put_unknown");
    }
    let bytes = read_staged(st, &h.gate_tenant, put_id, size).ok_or("push_put_unknown")?;
    if sha_hex(&bytes) != sha {
        return Err("push_put_unknown");
    }
    let r = tar::read(&bytes, slug)?;
    let mut files: Vec<String> = r
        .entries
        .iter()
        .filter(|e| !e.dir)
        .map(|e| e.path.clone())
        .collect();
    files.sort();
    files.dedup();
    let sums: Vec<(String, String)> = r
        .entries
        .iter()
        .filter(|e| !e.dir)
        .map(|e| (e.path.clone(), sha_hex(&bytes[e.start..e.start + e.len])))
        .collect::<std::collections::BTreeMap<_, _>>()
        .into_iter()
        .collect();
    let dirs = folders(&r);
    let pkg = Package {
        bytes,
        files,
        sums,
        dirs,
    };
    Ok((h.job(sha, size), pkg))
}

/// The site's home page as the host reads it inside the container.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Health {
    Ok,
    /// 5xx, no answer, or WordPress's fatal error page
    Broken,
}

/// The most root keeps of a site's old files on the host (afb95 M1): counted by root as the
/// bytes arrive, never the container's own word.
pub const OLD_MAX: u64 = 64 * 1024 * 1024;

/// The container steps (design §2). The host runs every one that touches the site's folder as
/// the site's own user, each with its own time limit (afb95 N1); tests record. `Err(())` = the
/// step could not be carried out.
pub trait PushHost {
    /// Asked once the lock is held: whether the card that asked may still. `Err` is the result
    /// code; nothing is changed.
    fn still(&mut self) -> Result<(), &'static str>;
    fn health(&mut self, job: &PushJob) -> Result<Health, ()>;
    /// free KiB on the site's file system
    fn free_kib(&mut self, job: &PushJob) -> Result<u64, ()>;
    /// `sha256sum -z` of every file under `<kind>s/<slug>/` as the container printed it (read
    /// with [`sums`]); `None` when the folder is not there
    fn files(&mut self, job: &PushJob) -> Result<Option<Vec<u8>>, ()>;
    /// what under `<kind>s/<slug>` is no plain file: find's letter and the path, NUL-ended
    fn shape(&mut self, job: &PushJob) -> Result<Vec<u8>, ()>;
    /// these files (`<slug>/…`) as a tar, written into `to` (root's own file; [`save_old`] counts
    /// and stops it)
    fn save_old(
        &mut self,
        job: &PushJob,
        names: &[String],
        to: &mut dyn std::io::Write,
    ) -> Result<(), ()>;
    /// root's tar compared with the site: its names, a line each; an error when a file differs
    fn same(&mut self, job: &PushJob, from: &Path) -> Result<Vec<u8>, ()>;
    /// whether the plugin / theme is active (wp, read-only form, as the site's user)
    fn active(&mut self, job: &PushJob) -> Result<bool, ()>;
    /// the package into `<kind>s/`
    fn unpack(&mut self, job: &PushJob, pkg: &[u8]) -> Result<(), ()>;
    fn reload(&mut self, job: &PushJob) -> Result<(), ()>;
    /// a moment for PHP to see changed files by itself, after a reload refused
    fn settle(&mut self);
    /// remove these files, then those of these folders that are empty; no link is followed
    fn remove(&mut self, job: &PushJob, files: &[String], dirs: &[String]) -> Result<(), ()>;
    /// root's old tar back into `<kind>s/`
    fn put_back(&mut self, job: &PushJob, from: &Path) -> Result<(), ()>;
    /// free bytes on the host's own file system under root's push folder `dir` (statvfs, root's
    /// own look: never the container's word)
    fn root_free(&mut self, dir: &Path) -> Result<u64, ()>;
}

/// The room root wants on its own push folder's file system before it keeps old files (afb95 M2):
/// the standing push's, this one's, and `after.tar`, each at its most.
pub const ROOT_ROOM: u64 = 3 * OLD_MAX;

/// `sha256sum -z` output (`<64 hex>  <name>\0` each) as untrusted words: every name under
/// `<slug>/`, valid UTF-8, no newline (afb95 N2), sorted. `push_bad_name` otherwise.
pub fn sums(out: &[u8], slug: &str) -> Result<Vec<(String, String)>, &'static str> {
    const BAD: &str = "push_bad_name";
    let mut v = Vec::new();
    if out.is_empty() {
        return Ok(v);
    }
    let body = out.strip_suffix(b"\0").ok_or(BAD)?;
    for rec in body.split(|&b| b == 0) {
        let rec = std::str::from_utf8(rec).map_err(|_| BAD)?;
        let (sum, name) = rec.split_at_checked(64).ok_or(BAD)?;
        let name = name.strip_prefix("  ").ok_or(BAD)?;
        if !sum
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            || name.contains('\n')
            || name
                .strip_prefix(slug)
                .and_then(|r| r.strip_prefix('/'))
                .is_none_or(str::is_empty)
        {
            return Err(BAD);
        }
        v.push((name.to_owned(), sum.to_owned()));
    }
    v.sort();
    if v.windows(2).any(|w| w[0].0 == w[1].0) {
        return Err(BAD);
    }
    Ok(v)
}

/// What [`sums`] reads: `<sum>  <name>\0` each.
pub fn printed(v: &[(String, String)]) -> Vec<u8> {
    v.iter()
        .flat_map(|(n, s)| format!("{s}  {n}\0").into_bytes())
        .collect()
}

/// One of root's own files in a keep folder, made new (0600, no link followed) and synced.
pub fn keep_new(keep: &Path, name: &str, body: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(keep.join(name))?;
    f.write_all(body)?;
    f.sync_all()
}

/// One of root's own files in a keep folder read back: a plain file, never a link.
pub fn keep_read(keep: &Path, name: &str) -> Option<Vec<u8>> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
        .open(keep.join(name))
        .ok()?;
    if !f.metadata().ok()?.is_file() {
        return None;
    }
    let mut b = Vec::new();
    // afb95 M1: longer than root ever writes is refused, never read in part
    f.take(OLD_MAX + 1).read_to_end(&mut b).ok()?;
    (b.len() as u64 <= OLD_MAX).then_some(b)
}

/// Root's own file, made new, that takes no more than [`OLD_MAX`] bytes.
struct Capped {
    f: std::fs::File,
    n: u64,
    over: bool,
}

impl std::io::Write for Capped {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        if self.n.saturating_add(b.len() as u64) > OLD_MAX {
            self.over = true;
            return Err(std::io::Error::other("old folder over the limit"));
        }
        let k = self.f.write(b)?;
        self.n += k as u64;
        Ok(k)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.f.flush()
    }
}

/// These files into `to` through [`Capped`]: `Err(code)` leaves no file behind.
pub fn save_old(
    host: &mut dyn PushHost,
    job: &PushJob,
    names: &[String],
    to: &Path,
) -> Result<(), &'static str> {
    use std::os::unix::fs::OpenOptionsExt;
    let f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(to)
        .map_err(|_| "unavailable")?;
    let mut c = Capped {
        f,
        n: 0,
        over: false,
    };
    let got = host.save_old(job, names, &mut c);
    let synced = c.f.sync_all();
    if got.is_ok() && !c.over && synced.is_ok() {
        return Ok(());
    }
    let _ = std::fs::remove_file(to);
    Err(if c.over {
        "push_old_too_big"
    } else {
        "unavailable"
    })
}

/// `YYYYMMDDtHHMMSSz` of unix seconds, the ledger's time.
fn ledger_time(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // civil from days (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let dd = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}{m:02}{dd:02}t{:02}{:02}{:02}z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// Root's own folder for one site's pushes: `<state>/site-pushes/<code>/` (0755: the gate reads
/// the ledger), made by root, never a link.
fn site_dir(state: &Path, code: &str) -> Option<PathBuf> {
    use std::os::unix::fs::DirBuilderExt;
    let mut p = state.to_path_buf();
    for (part, mode) in [(PUSHES, 0o755), (code, 0o755)] {
        p.push(part);
        match std::fs::symlink_metadata(&p) {
            Ok(m) if m.is_dir() => {}
            Ok(_) => return None,
            Err(_) => std::fs::DirBuilder::new().mode(mode).create(&p).ok()?,
        }
    }
    Some(p)
}

/// A site's ledger as root wrote it: empty when there is none, an error when it is not a file.
pub fn ledger_text(dir: &Path) -> std::io::Result<String> {
    let p = dir.join(LEDGER);
    match std::fs::symlink_metadata(&p) {
        Ok(m) if m.is_file() => std::fs::read_to_string(&p),
        Ok(_) => Err(std::io::Error::other("ledger is not a file")),
        Err(_) => Ok(String::new()),
    }
}

/// One more ledger line (the whole file written again through a new file).
fn ledger_add(dir: &Path, line: &str) -> std::io::Result<()> {
    let mut t = ledger_text(dir)?;
    t.push_str(line);
    crate::site_operation_worker::replace(dir, LEDGER, &t, 0o644)
}

/// One push's state changed, under the lock.
pub fn ledger_set(dir: &Path, push_id: &str, state: &str) -> std::io::Result<()> {
    let bad = || std::io::Error::other("ledger is not root's");
    let mut rows = plan::ledger_rows(&ledger_text(dir)?).ok_or_else(bad)?;
    let row = rows.iter_mut().find(|r| r.push_id == push_id);
    state.clone_into(&mut row.ok_or_else(bad)?.state);
    let t: String = rows.iter().map(plan::Row::line).collect();
    crate::site_operation_worker::replace(dir, LEDGER, &t, 0o644)
}

/// Whether `op`'s record names a v2 plan (a stage push). Anything unreadable is not: the v1
/// path then refuses it with its own codes.
pub fn is_v2(at: &WorkPlace, op: &str) -> bool {
    let Some(rec) = d::read_small(&at.store.join("ops").join(op), at.store_uid, 512) else {
        return false;
    };
    let Some(plan_id) = rec.lines().nth(3) else {
        return false;
    };
    d::read_small(&at.store.join("plans").join(plan_id), at.store_uid, 2048)
        .is_some_and(|t| t.starts_with("ez2-site-plan-v2\n"))
}

/// `site-op-run` for a v2 plan: [`check_v2`], root's own claim on the plan (one plan carried out
/// once, whatever the operation id), then the host's steps: a push under a fresh push id, or the
/// undo of the push the plan names. Also the action for the result (`push` when the plan could
/// not be read as one).
pub fn run_v2(
    at: &WorkPlace,
    op: &str,
    does: &mut dyn crate::site_operation_worker::Does,
) -> (Done, String) {
    let st = Stage {
        dir: at.stage,
        uid: at.store_uid,
    };
    let checked = match check_v2(at, st, op) {
        Ok(c) => c,
        Err(code) => return (Done::Failed(code), "push".into()),
    };
    let (job, action) = match &checked {
        Checked::Push(j, _) => (j, "push"),
        Checked::Undo(u) => (&u.job, "push-undo"),
    };
    let card = crate::cardcall::Planned {
        customer: job.gate_tenant.clone(),
        serial: job.serial.clone(),
        code: Some(job.code.clone()),
        signed: false,
        member: None,
    };
    does.for_card(&card);
    let claimed = (at.card)(&card)
        .and_then(|()| crate::site_operation_worker::claim_plan(at.results, &job.plan_id));
    if let Err(code) = claimed {
        return (Done::Failed(code), action.into());
    }
    let done = match checked {
        Checked::Push(job, pkg) => {
            let mut id = [0u8; 16];
            if getrandom::fill(&mut id).is_err() {
                return (Done::Failed("unavailable"), action.into());
            }
            does.push(at.state, &job, &pkg, &d::hex(&id), (at.now)())
        }
        Checked::Undo(u) => does.push_undo(at.state, &u),
    };
    (done, action.into())
}

/// Take back the site's standing push (design §3; [`crate::site_push_back`]), after [`check_v2`]:
/// under the site's lock the ledger must still say that push stands, and its files must be as it
/// left them. Those go, the old ones come back, each is read back and the home page is asked
/// again. The ledger line becomes `undone`, or `needs_recovery` when something does not match.
pub fn undo(host: &mut dyn PushHost, state: &Path, u: &UndoJob) -> Done {
    let job = &u.job;
    if job.guard {
        return Done::Failed("push_guard_not_ready");
    }
    let Some(dir) = site_dir(state, &job.code) else {
        return Done::Failed("unavailable");
    };
    let Some(_lock) = crate::site_operation_worker::take_lock(&dir.join(".lock")) else {
        return Done::Failed("unavailable");
    };
    if let Err(word) = host.still() {
        return Done::Failed(word);
    }
    // the gate's look at the ledger was before this lock: look again
    let Ok(text) = ledger_text(&dir) else {
        return Done::Failed("unavailable");
    };
    let Some(rows) = plan::ledger_rows(&text) else {
        return Done::Failed("unavailable");
    };
    if plan::needs_recovery(&rows) {
        return Done::Failed("push_needs_recovery");
    }
    let row = match plan::undoable(&rows, &u.push_id) {
        Ok(r) => r,
        Err(code) => return Done::Failed(code),
    };
    if row.kind != job.kind || row.slug != job.slug || row.at != u.pushed_at {
        return Done::Failed("push_not_latest");
    }
    let keep = dir.join(&u.push_id);
    let Some(kept) = Kept::read(&keep, &job.slug) else {
        return Done::Failed("push_undo_not_kept");
    };
    let before = Mark {
        undo: true,
        home_ok: matches!(host.health(job), Ok(Health::Ok)),
        active: host.active(job).ok(),
    };
    let Some(seen) = back::look(host, job) else {
        return Done::Failed("unavailable");
    };
    if let Err(code) = kept.may_undo(&seen) {
        back::refuse(&keep);
        return Done::Failed(code);
    }
    let Some(before) = back::begin(&keep, &kept, &seen, before) else {
        return Done::Failed("unavailable");
    };
    // a person looks: pushes and undos of the site stop until then
    let person = |code| {
        let _ = ledger_set(&dir, &u.push_id, "needs_recovery");
        prune(&dir);
        Done::NeedsRecovery(code)
    };
    let Some((removed, now)) = kept.back(host, job, &keep, &seen, false) else {
        return person("push_restore_failed");
    };
    // afb95 N1: the old files compiled again; a reload refused is said, not an undo failed
    let reloaded = host.reload(job).is_ok();
    if !reloaded {
        host.settle();
    }
    let home_ok = matches!(host.health(job), Ok(Health::Ok));
    if before.home_ok && !home_ok {
        return person("push_undo_site_broken");
    }
    let gone = back::others_gone(&keep, &now);
    if ledger_set(&dir, &u.push_id, "undone").is_err() {
        return Done::NeedsRecovery("unavailable");
    }
    prune(&dir);
    Done::Succeeded(vec![
        // the record's "site_code" is the container code (the gate's word, as before), not the
        // table's site code in `job.site` (aeb5c X1 N2)
        ("site_code", job.code.clone()),
        ("push_id", u.push_id.clone()),
        ("files_removed", removed.to_string()),
        ("files_put_back", kept.replaced().len().to_string()),
        ("reload", if reloaded { "ok" } else { "not_ready" }.into()),
        ("check", "undone".into()),
        // for a person on the host: the gate passes none of these on
        ("files_left", kept.files_left(&now).to_string()),
        (
            "others_gone",
            gone.map_or("unknown".into(), |n| n.to_string()),
        ),
        ("home", if home_ok { "ok" } else { "broken" }.into()),
        ("active_before", back::active_word(before.active).into()),
        (
            "active_after",
            back::active_word(host.active(job).ok()).into(),
        ),
    ])
}

/// afb95 M2: root keeps only what an undo can still use: the keep folder of the push that stands
/// ([`plan::standing`]), or will once those a person looks at are over, and of every push a person must look at (`needs_recovery`). Called
/// under the site's lock after the ledger is written; a folder it cannot read leaves all.
pub fn prune(dir: &Path) {
    let Some(rows) = ledger_text(dir).ok().and_then(|t| plan::ledger_rows(&t)) else {
        return;
    };
    let over = |r: &&plan::Row| !matches!(r.state.as_str(), "restored" | "needs_recovery");
    let last = rows.iter().rev().find(over).map(|r| r.push_id.as_str());
    let wanted = |id: &str| {
        rows.iter().any(|r| {
            r.push_id == id
                && (r.state == "needs_recovery" || (r.state == "applied" && Some(id) == last))
        })
    };
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let name = e.file_name();
        let Some(id) = name.to_str() else { continue };
        let is_id = back::id_ok(id);
        // root's own folders only: never a link, never the ledger or the lock
        let is_dir = std::fs::symlink_metadata(e.path()).is_ok_and(|m| m.is_dir());
        if is_id && is_dir && !wanted(id) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// The steps in the container (design §2 steps 4–11), after [`check`]. `state` is root's host
/// state folder; `push_id` 32 hex, fresh.
pub fn push(
    host: &mut dyn PushHost,
    state: &Path,
    job: &PushJob,
    pkg: &Package,
    push_id: &str,
    now: u64,
) -> Done {
    use std::os::unix::fs::DirBuilderExt;
    // check() refuses these already; never a write onto a site that asks for a guard (afb95 M2)
    if job.guard {
        return Done::Failed("push_guard_not_ready");
    }
    let Some(dir) = site_dir(state, &job.code) else {
        return Done::Failed("unavailable");
    };
    // one push of a site at a time, whatever the gate let through
    let Some(_lock) = crate::site_operation_worker::take_lock(&dir.join(".lock")) else {
        return Done::Failed("unavailable");
    };
    // no signature stands behind a stage push: the card is all there is, asked again here
    if let Err(code) = host.still() {
        return Done::Failed(code);
    }
    // afb95 M4: root looks again under the lock: a push a person must look at stops this one
    let mixed = match ledger_text(&dir).ok().and_then(|t| plan::ledger_rows(&t)) {
        Some(rows) if plan::needs_recovery(&rows) => return Done::Failed("push_needs_recovery"),
        // afb95 L1: an undo not ended is ended first, unless it was refused since
        Some(rows) => match back::half_undone(&dir, &rows) {
            Some(false) => return Done::Failed("push_undo_unfinished"),
            half => half.is_some(),
        },
        None => return Done::Failed("unavailable"),
    };
    // 4. a site already broken is not pushed onto: nothing is changed
    match host.health(job) {
        Ok(Health::Ok) => {}
        Ok(Health::Broken) => return Done::Failed("push_site_broken"),
        Err(()) => return Done::Failed("unavailable"),
    }
    // 5. room for the package unpacked next to the old files
    match host.free_kib(job) {
        Ok(k) if k.saturating_mul(1024) >= job.pkg_bytes.saturating_mul(2) => {}
        Ok(_) => return Done::Failed("push_disk_low"),
        Err(()) => return Done::Failed("unavailable"),
    }
    // 5b. afb95 M2: room on the host for root's own copy of the old folder; a site's keep
    // folders are at most one standing push and the needs_recovery ones, OLD_MAX each
    match host.root_free(&dir) {
        Ok(b) if b >= ROOT_ROOM => {}
        Ok(_) => return Done::Failed("push_disk_low"),
        Err(()) => return Done::Failed("unavailable"),
    }
    // 6. what is there: a link, or a folder where a file goes, is not written through or over
    let Some(seen) = back::look(host, job) else {
        return Done::Failed("unavailable");
    };
    let mut paths = pkg.files.iter();
    if paths.any(|f| seen.in_the_way(f).is_some())
        || pkg
            .dirs
            .iter()
            .any(|d| !seen.has_folder(d) && (seen.sum(d).is_some() || seen.in_the_way(d).is_some()))
    {
        return Done::Failed("push_path_taken");
    }
    // the old files' list and sums; those the package replaces in root's own 0700 folder
    let old = match seen.as_old() {
        Ok(old) => old,
        Err(code) => return Done::Failed(code),
    };
    let Ok(active) = host.active(job) else {
        return Done::Failed("unavailable");
    };
    let keep = dir.join(push_id);
    if std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&keep)
        .is_err()
    {
        return Done::Failed("unavailable");
    }
    if back::say_what(&keep, job).is_err() {
        let _ = std::fs::remove_dir_all(&keep);
        return Done::Failed("unavailable");
    }
    let kept = Kept {
        pushed: pkg.sums.iter().cloned().collect(),
        old,
        dirs: {
            let new = pkg.dirs.iter().filter(|d| !seen.has_folder(d));
            new.cloned().collect()
        },
    };
    let replaced = kept.replaced();
    // whatever goes wrong before the site is written leaves nothing behind
    let nothing = |code| {
        let _ = std::fs::remove_dir_all(&keep);
        Done::Failed(code)
    };
    if !replaced.is_empty() {
        if let Err(code) = save_old(host, job, &replaced, &keep.join(back::OLD_TAR)) {
            return nothing(code);
        }
        // afb95 L2: not the files that were listed, or changed while they were read
        if !back::saved_whole(host, job, &keep, &kept) {
            return nothing("push_old_changed");
        }
    }
    let counts = Counts {
        existing: kept.old.is_some(),
        active,
        added: pkg.files.len() - replaced.len(),
        replaced: replaced.len(),
        // afb95 N5: the old files the package does not have stay, and are said
        kept: kept.old.as_ref().map_or(0, |m| m.len()) - replaced.len(),
    };
    if kept.write(&keep).is_err() {
        return nothing("unavailable");
    }
    // 7–9. unpack, read every package file back as it landed (5b560 01:4x: what is seen is
    // checked, not assumed), reload, look again
    let wrote = host.unpack(job, &pkg.bytes).is_ok();
    let landed = wrote && landed(host, job, pkg);
    let passed = landed && host.reload(job).is_ok() && matches!(host.health(job), Ok(Health::Ok));
    let at = ledger_time(now);
    let ledger = |st: &str| format!("push {push_id} {at} {} {} {st}\n", job.kind, job.slug);
    if passed {
        if ledger_add(&dir, &ledger("applied")).is_err() {
            return Done::NeedsRecovery("unavailable");
        }
        prune(&dir);
        let mut lines = result(job, push_id, &counts, "ok");
        if mixed {
            // for a person on the host: an undo of this push goes back to a folder half undone
            lines.push(("old_mixed", "yes".into()));
        }
        return Done::Succeeded(lines);
    }
    // 10. put the old files back and read them again. The ledger says first that a person is
    // needed: cut on the way back, push-recheck finds the push
    let said = ledger_add(&dir, &ledger("needs_recovery")).is_ok();
    let Some(after) = back::restore(host, job, &dir, &keep, &kept, active) else {
        if !said {
            let _ = ledger_add(&dir, &ledger("needs_recovery"));
        }
        prune(&dir);
        return Done::NeedsRecovery("push_restore_failed");
    };
    if !said {
        // afb95 N: the site is back all the same; never said as a success
        let _ = ledger_add(&dir, &ledger("restored"));
        prune(&dir);
        return Done::NeedsRecovery("unavailable");
    }
    if ledger_set(&dir, push_id, "restored").is_err() {
        return Done::NeedsRecovery("unavailable");
    }
    prune(&dir);
    if after == Some(false) {
        eprintln!("site push: files changed after the unpack were put back and not kept");
    }
    if !wrote {
        return Done::Failed("unavailable");
    }
    if !landed {
        return Done::Failed("push_unpack_mismatch");
    }
    let mut lines = result(job, push_id, &counts, "restored");
    if let Some(saved) = after {
        lines.push(("after_kept", if saved { "yes" } else { "no" }.into()));
    }
    Done::Succeeded(lines)
}

/// Every file of the package is on the site with the package's bytes.
fn landed(host: &mut dyn PushHost, job: &PushJob, pkg: &Package) -> bool {
    let Ok(Some(out)) = host.files(job) else {
        return false;
    };
    let Ok(now) = sums(&out, &job.slug) else {
        return false;
    };
    pkg.sums.iter().all(|f| now.binary_search(f).is_ok())
}

/// What a push found and did, for its result lines.
struct Counts {
    existing: bool,
    active: bool,
    added: usize,
    replaced: usize,
    kept: usize,
}

fn result(job: &PushJob, push_id: &str, c: &Counts, check: &str) -> Vec<(&'static str, String)> {
    vec![
        // the record's "site_code" is the container code (the gate's word, as before), not the
        // table's site code in `job.site` (aeb5c X1 N2)
        ("site_code", job.code.clone()),
        ("push_id", push_id.to_owned()),
        (
            "overwrite",
            if c.existing { "existing" } else { "new" }.into(),
        ),
        ("active", if c.active { "yes" } else { "no" }.into()),
        ("files_added", c.added.to_string()),
        ("files_replaced", c.replaced.to_string()),
        // files not in the package stay (design §2)
        ("files_removed", "0".into()),
        ("files_kept", c.kept.to_string()),
        ("check", check.into()),
    ]
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    pub struct Dirs(pub PathBuf);
    impl Drop for Dirs {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn mkdir(p: &Path, mode: u32) {
        std::fs::create_dir_all(p).unwrap();
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    fn write(p: &Path, t: &[u8], mode: u32) {
        std::fs::write(p, t).unwrap();
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    fn me(b: &Path) -> u32 {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(b).unwrap().uid()
    }

    pub const OP: &str = "20261208T000000Z-0a1b2c3d";
    /// the operation id's own time: the gate applied then
    pub fn t0() -> u64 {
        op_time(OP).unwrap()
    }
    const SERIAL: &str = "0123456789abcdef";
    pub const CODE: &str = "abcdefgh";
    /// the site code on the fixture table's line (not the container code: aeb5c X1)
    const SITE: &str = "s-aaaaaa";

    pub fn dirs() -> Dirs {
        let base = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!(
                "ez2-pushrun-{}-{:08x}",
                std::process::id(),
                getrandom::u32().unwrap()
            ));
        mkdir(&base, 0o755);
        for s in ["store/plans", "store/consumed", "store/ops", "stage"] {
            mkdir(&base.join(s), 0o700);
        }
        for s in [
            "state",
            "etc/site-tenants",
            "etc/customers",
            "etc/stage-sites",
        ] {
            mkdir(&base.join(s), 0o755);
        }
        write(
            &base.join("etc/site-tenants/acmetrade"),
            b"t-zz9zz9\n",
            0o644,
        );
        write(
            &base.join("etc/customers/acmetrade.list"),
            b"plan 50000000000\nct abcdefgh 115 s-aaaaaa dev.example.test\n",
            0o644,
        );
        write(&base.join("etc/stage-sites/abcdefgh"), b"guard no\n", 0o644);
        Dirs(base)
    }

    fn policy(p: &Path, uid: u32, max: usize) -> Option<String> {
        d::read_small(p, uid, max as u64)
    }

    pub fn work(b: &Path) -> WorkPlace<'_> {
        WorkPlace {
            store: Box::leak(b.join("store").into_boxed_path()),
            results: Box::leak(b.join("results").into_boxed_path()),
            etc: Box::leak(b.join("etc").into_boxed_path()),
            tables: Box::leak(b.join("etc/customers").into_boxed_path()),
            store_uid: me(b),
            root_uid: me(b),
            read_policy: policy,
            now: || t0() + 5,
            stage: Box::leak(b.join("stage").into_boxed_path()),
            state: Box::leak(b.join("state").into_boxed_path()),
            card: |_| Ok(()),
        }
    }

    fn st(b: &Path) -> Stage<'_> {
        Stage {
            dir: Box::leak(b.join("stage").into_boxed_path()),
            uid: me(b),
        }
    }

    /// A ustar package of `(path, body)` (`None` body: a folder).
    fn tarball(items: &[(&str, Option<&[u8]>)]) -> Vec<u8> {
        let mut out = Vec::new();
        for (path, body) in items {
            let mut h = [0u8; 512];
            h[..path.len()].copy_from_slice(path.as_bytes());
            let (mode, size, kind) = match body {
                Some(b) => ("0000644\0", b.len(), b'0'),
                None => ("0000755\0", 0, b'5'),
            };
            h[100..108].copy_from_slice(mode.as_bytes());
            h[108..116].copy_from_slice(b"0000000\0");
            h[116..124].copy_from_slice(b"0000000\0");
            h[124..136].copy_from_slice(format!("{size:011o}\0").as_bytes());
            h[136..148].copy_from_slice(b"00000000000\0");
            h[156] = kind;
            h[257..263].copy_from_slice(b"ustar\0");
            h[263..265].copy_from_slice(b"00");
            h[148..156].copy_from_slice(b"        ");
            let sum: u32 = h.iter().map(|&x| u32::from(x)).sum();
            h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
            out.extend_from_slice(&h);
            if let Some(b) = body {
                out.extend_from_slice(b);
                out.resize(out.len().div_ceil(512) * 512, 0);
            }
        }
        out.resize(out.len() + 1024, 0);
        out
    }

    pub fn pkg() -> Vec<u8> {
        tarball(&[
            ("shop-tools/", None),
            ("shop-tools/inc/", None),
            ("shop-tools/shop-tools.php", Some(b"<?php // v2\n")),
            ("shop-tools/inc/new.php", Some(b"<?php // new\n")),
        ])
    }

    /// The gate's side done by hand: the staged package, the plan, the consumed marker, the
    /// operation record. Returns the operation id.
    pub fn applied(b: &Path, bytes: &[u8], edit: impl Fn(&mut PlanV2)) -> String {
        let tenant_stage = b.join("stage/acmetrade");
        mkdir(&tenant_stage, 0o700);
        let put_id = "0123456789abcdef0123456789abcdef";
        let sha = sha_hex(bytes);
        write(&tenant_stage.join(put_id), bytes, 0o600);
        write(
            &tenant_stage.join(format!("{put_id}.meta")),
            format!("{CODE} {SERIAL} {sha} {} {}\n", bytes.len(), t0() + 3600).as_bytes(),
            0o600,
        );
        let mut p = PlanV2 {
            tenant: "acmetrade".into(),
            serial: SERIAL.into(),
            action: "push".into(),
            target: CODE.into(),
            nonce: [7; 32],
            issued: t0() - 10,
            expires: t0() + 290,
            rest: [
                ("domain", "dev.example.test".to_owned()),
                ("site_kind", "stage".into()),
                ("guard", "no".into()),
                ("kind", "plugin".into()),
                ("slug", "shop-tools".into()),
                ("pkg_sha256", sha),
                ("pkg_bytes", bytes.len().to_string()),
                ("put_id", put_id.into()),
                ("sign", "none".into()),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect(),
        };
        edit(&mut p);
        let id = p.id();
        let op = OP.to_owned();
        write(&b.join("store/plans").join(&id), p.text().as_bytes(), 0o600);
        write(
            &b.join("store/consumed").join(&id),
            format!("{op}\n").as_bytes(),
            0o600,
        );
        write(
            &b.join("store/ops").join(&op),
            format!("{op}\nacmetrade\n{SERIAL}\n{id}\n").as_bytes(),
            0o600,
        );
        op
    }

    #[test]
    fn check_finds_the_job_and_the_package() {
        let dd = dirs();
        let op = applied(&dd.0, &pkg(), |_| {});
        let (job, p) = check(&work(&dd.0), st(&dd.0), &op).unwrap();
        assert_eq!(job.code, CODE);
        assert_eq!(
            job.site, SITE,
            "the site user and folder come from the table line, not the container code"
        );
        assert_eq!(job.vmid, 115);
        assert_eq!(
            (job.kind.as_str(), job.slug.as_str()),
            ("plugin", "shop-tools")
        );
        assert!(!job.guard);
        assert_eq!(job.tenant, "t-zz9zz9");
        assert_eq!(
            p.files,
            ["shop-tools/inc/new.php", "shop-tools/shop-tools.php"]
        );
        assert_eq!(p.sums, package().sums, "reason: pkg_sums");
        assert_eq!(p.dirs, package().dirs, "reason: pkg_dirs");
    }

    #[test]
    fn check_refuses() {
        // W1: the staged bytes changed after the gate checked them (same size)
        let dd = dirs();
        let op = applied(&dd.0, &pkg(), |_| {});
        let f =
            dd.0.join("stage/acmetrade/0123456789abcdef0123456789abcdef");
        let mut b = std::fs::read(&f).unwrap();
        let i = b.windows(2).position(|w| w == b"v2").unwrap();
        b[i + 1] = b'3';
        write(&f, &b, 0o600);
        assert_eq!(
            check(&work(&dd.0), st(&dd.0), &op).err(),
            Some("push_put_unknown"),
            "reason: w1_rehash"
        );
        // W2: the staged file is a link to the same bytes elsewhere
        let dd = dirs();
        let op = applied(&dd.0, &pkg(), |_| {});
        let f =
            dd.0.join("stage/acmetrade/0123456789abcdef0123456789abcdef");
        let elsewhere = dd.0.join("elsewhere");
        std::fs::rename(&f, &elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &f).unwrap();
        assert_eq!(
            check(&work(&dd.0), st(&dd.0), &op).err(),
            Some("push_put_unknown"),
            "reason: w2_link"
        );
        // W3: the stage marker taken away (now a live site) / guard changed since the plan
        let dd = dirs();
        let op = applied(&dd.0, &pkg(), |_| {});
        std::fs::remove_file(dd.0.join("etc/stage-sites/abcdefgh")).unwrap();
        assert_eq!(
            check(&work(&dd.0), st(&dd.0), &op).err(),
            Some("push_live_refused"),
            "reason: w3_marker"
        );
        let dd = dirs();
        let op = applied(&dd.0, &pkg(), |_| {});
        write(
            &dd.0.join("etc/stage-sites/abcdefgh"),
            b"guard yes\n",
            0o644,
        );
        assert_eq!(
            check(&work(&dd.0), st(&dd.0), &op).err(),
            Some("push_live_refused"),
            "reason: w3_guard"
        );
        // a plan that asks for a signature never runs unsigned
        let dd = dirs();
        let op = applied(&dd.0, &pkg(), |p| {
            p.rest.last_mut().unwrap().1 = "owner".into();
        });
        assert_eq!(
            check(&work(&dd.0), st(&dd.0), &op).err(),
            Some("bad_plan"),
            "reason: sign_none"
        );
        // the site no longer the tenant's
        let dd = dirs();
        let op = applied(&dd.0, &pkg(), |_| {});
        write(
            &dd.0.join("etc/customers/acmetrade.list"),
            b"plan 50000000000\nct bcdefghi 115 s-aaaaaa dev.example.test\n",
            0o644,
        );
        assert_eq!(
            check(&work(&dd.0), st(&dd.0), &op).err(),
            Some("site_not_yours"),
            "reason: site_mine"
        );
        // past the plan and its start grace
        let dd = dirs();
        let op = applied(&dd.0, &pkg(), |_| {});
        let mut w = work(&dd.0);
        w.now = || t0() + 290 + START_GRACE_SECS + 1;
        assert_eq!(
            check(&w, st(&dd.0), &op).err(),
            Some("plan_expired"),
            "reason: start_grace"
        );
        // a package root reads as bad, whatever the gate said
        let dd = dirs();
        let bad = tarball(&[("shop-tools/.htaccess", Some(b"x"))]);
        let op = applied(&dd.0, &bad, |_| {});
        assert_eq!(
            check(&work(&dd.0), st(&dd.0), &op).err(),
            Some("push_pkg_bad"),
            "reason: pkg_read"
        );
    }

    // ------------------------------------------------------------- the fake host

    pub type Files = std::collections::BTreeMap<String, Vec<u8>>;

    /// Where a host call is cut, as by a worker killed there.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum When {
        Before,
        /// a step of several files: after the first
        Half,
        After,
    }

    #[derive(Default)]
    pub struct Fake {
        /// the slug folder: file → content
        pub site: Option<Files>,
        /// its folders beside those its files are in
        pub folders: std::collections::BTreeSet<String>,
        /// its links
        pub links: std::collections::BTreeSet<String>,
        pub before: Vec<Health>,
        /// after the first write
        pub after: Vec<Health>,
        pub free: u64,
        /// put_back leaves this file changed (W6)
        pub bad_put_back: bool,
        pub steps: Vec<String>,
        /// each tar made, named by the first eight bytes of root's file
        pub tars: Vec<Files>,
        pub writes: usize,
        /// bytes the old files' tar comes to (0: the eight)
        pub old_bytes: u64,
        /// the unpack lands one file with other bytes than the package's
        pub bad_unpack: bool,
        /// reload refused (as on the host until the A8 readback)
        pub no_reload: bool,
        /// free bytes on root's push folder (`None`: plenty)
        pub root_free: Option<u64>,
        /// the card was stopped while this waited for the site's lock
        pub stopped: bool,
        /// what the plugin does once its new code is there: a file's new bytes, `None`: gone
        pub plugin: Vec<(String, Option<Vec<u8>>)>,
        /// …and a link it makes
        pub plugin_link: Option<String>,
        /// a file the plugin writes while root's tar is made
        pub while_saved: Option<String>,
        /// the tar leaves its last file out
        pub short_tar: bool,
        /// no tar can be made any more, once the site was written
        pub no_after: bool,
        /// made a folder at the first write: root's ledger cannot be written then
        pub ledger_block: Option<PathBuf>,
        /// `(n, when)`: the n-th call from now is cut
        pub cut: Option<(usize, When)>,
    }

    /// What `sha256sum -z` prints for the folder.
    fn shown(m: &Files) -> Vec<u8> {
        m.iter()
            .flat_map(|(k, v)| format!("{}  {k}\0", sha_hex(v)).into_bytes())
            .collect()
    }

    fn above(path: &str) -> impl Iterator<Item = String> + '_ {
        path.match_indices('/').map(|(i, _)| path[..i].to_owned())
    }

    impl Fake {
        /// `true`: do half of it, then [`Fake::leave`] cuts
        fn enter(&mut self) -> bool {
            let Some((n, when)) = &mut self.cut else {
                return false;
            };
            *n -= 1;
            assert!(*n > 0 || *when != When::Before, "cut");
            *n == 0 && *when == When::Half
        }
        fn leave(&mut self) {
            assert!(!matches!(self.cut, Some((0, _))), "cut");
        }
        pub fn all_folders(&self) -> std::collections::BTreeSet<String> {
            let mut v = self.folders.clone();
            if let Some(m) = &self.site {
                v.insert("shop-tools".into());
                v.extend(m.keys().flat_map(|k| above(k)));
            }
            v.extend(self.links.iter().flat_map(|k| above(k)));
            v
        }
        fn linked(&self, path: &str) -> bool {
            self.links.contains(path) || above(path).any(|p| self.links.contains(&p))
        }
    }

    impl PushHost for Fake {
        fn still(&mut self) -> Result<(), &'static str> {
            if self.stopped {
                Err("card_stopped")
            } else {
                Ok(())
            }
        }
        fn health(&mut self, _: &PushJob) -> Result<Health, ()> {
            self.enter();
            self.steps.push("health".into());
            let q = if self.writes == 0 {
                &mut self.before
            } else {
                &mut self.after
            };
            let h = if q.is_empty() {
                Health::Ok
            } else {
                q.remove(0)
            };
            self.leave();
            Ok(h)
        }
        fn free_kib(&mut self, _: &PushJob) -> Result<u64, ()> {
            Ok(self.free)
        }
        fn files(&mut self, _: &PushJob) -> Result<Option<Vec<u8>>, ()> {
            self.enter();
            self.leave();
            Ok(self.site.as_ref().map(shown))
        }
        fn shape(&mut self, _: &PushJob) -> Result<Vec<u8>, ()> {
            self.enter();
            self.leave();
            let dirs = self.all_folders().into_iter().map(|d| format!("d{d}\0"));
            let links = self.links.iter().map(|l| format!("l{l}\0"));
            Ok(dirs.chain(links).collect::<String>().into_bytes())
        }
        fn save_old(
            &mut self,
            _: &PushJob,
            names: &[String],
            to: &mut dyn std::io::Write,
        ) -> Result<(), ()> {
            self.enter();
            self.steps.push(format!("save_old {}", names.len()));
            if self.no_after && self.writes > 0 {
                return Err(());
            }
            let site = self.site.as_mut().ok_or(())?;
            let mut tar = Files::new();
            for n in names {
                tar.insert(n.clone(), site.get(n).ok_or(())?.clone());
            }
            if self.short_tar {
                tar.pop_last();
            }
            if let Some(n) = &self.while_saved {
                site.insert(n.clone(), b"written meanwhile".to_vec());
                // the tar read it just after
                tar.entry(n.clone())
                    .and_modify(|b| *b = b"written meanwhile".to_vec());
            }
            to.write_all(format!("{:08}", self.tars.len()).as_bytes())
                .map_err(|_| ())?;
            self.tars.push(tar);
            let chunk = vec![0u8; 1 << 20];
            let mut left = self.old_bytes.saturating_sub(8);
            while left > 0 {
                let k = left.min(chunk.len() as u64);
                to.write_all(&chunk[..k as usize]).map_err(|_| ())?;
                left -= k;
            }
            self.leave();
            Ok(())
        }
        fn same(&mut self, _: &PushJob, from: &Path) -> Result<Vec<u8>, ()> {
            self.enter();
            self.leave();
            let tar = self.tar(from)?;
            let site = self.site.as_ref().ok_or(())?;
            if tar.iter().any(|(n, b)| site.get(n) != Some(b)) {
                return Err(());
            }
            Ok(tar
                .keys()
                .flat_map(|n| format!("{n}\n").into_bytes())
                .collect())
        }
        fn active(&mut self, _: &PushJob) -> Result<bool, ()> {
            Ok(true)
        }
        fn unpack(&mut self, _: &PushJob, pkg: &[u8]) -> Result<(), ()> {
            self.enter();
            self.steps.push("unpack".into());
            self.writes += 1;
            if let Some(p) = &self.ledger_block {
                std::fs::create_dir_all(p).unwrap();
            }
            let r = tar::read(pkg, "shop-tools").map_err(|_| ())?;
            let m = self.site.get_or_insert_with(Default::default);
            for e in &r.entries {
                if e.dir {
                    self.folders.insert(e.path.clone());
                } else {
                    self.folders.extend(above(&e.path));
                    m.insert(e.path.clone(), pkg[e.start..e.start + e.len].to_vec());
                }
            }
            if self.bad_unpack {
                m.insert(
                    "shop-tools/shop-tools.php".into(),
                    b"<?php // other".to_vec(),
                );
            }
            self.leave();
            Ok(())
        }
        fn root_free(&mut self, _: &Path) -> Result<u64, ()> {
            Ok(self.root_free.unwrap_or(u64::MAX))
        }
        fn reload(&mut self, _: &PushJob) -> Result<(), ()> {
            self.enter();
            self.steps.push("reload".into());
            self.links.extend(self.plugin_link.take());
            if let Some(m) = &mut self.site {
                for (n, b) in self.plugin.drain(..) {
                    match b {
                        Some(b) => drop(m.insert(n, b)),
                        None => drop(m.remove(&n)),
                    }
                }
            }
            self.leave();
            if self.no_reload {
                return Err(());
            }
            Ok(())
        }
        fn settle(&mut self) {
            self.steps.push("settle".into());
        }
        fn remove(&mut self, _: &PushJob, files: &[String], dirs: &[String]) -> Result<(), ()> {
            let half = self.enter();
            self.steps.push(format!("remove {}", files.len()));
            for (i, f) in files.iter().enumerate() {
                if self.linked(f) {
                    return Err(());
                }
                if half && i > 0 {
                    break;
                }
                self.folders.extend(above(f));
                self.site.as_mut().ok_or(())?.remove(f);
            }
            for d in dirs.iter().filter(|_| !half) {
                let inside = format!("{d}/");
                let held = self.all_folders().iter().any(|p| p.starts_with(&inside))
                    || self.links.iter().any(|p| p.starts_with(&inside))
                    || self
                        .site
                        .iter()
                        .flatten()
                        .any(|(p, _)| p.starts_with(&inside));
                if !held && !self.linked(d) {
                    self.folders.remove(d);
                    if d == "shop-tools" {
                        self.site = None;
                    }
                }
            }
            self.leave();
            Ok(())
        }
        fn put_back(&mut self, _: &PushJob, from: &Path) -> Result<(), ()> {
            let half = self.enter();
            self.steps.push("put_back".into());
            // tar -x writes the tar's files over what is there and leaves the rest
            let tar = self.tar(from)?;
            let m = self.site.get_or_insert_with(Default::default);
            m.extend(tar.into_iter().take(if half { 1 } else { usize::MAX }));
            if self.bad_put_back {
                m.insert("shop-tools/shop-tools.php".into(), b"half".to_vec());
            }
            self.leave();
            Ok(())
        }
    }

    impl Fake {
        /// The tar root's file is.
        pub fn tar(&self, from: &Path) -> Result<Files, ()> {
            let b = std::fs::read(from).map_err(|_| ())?;
            let n = std::str::from_utf8(b.get(..8).ok_or(())?).map_err(|_| ())?;
            let n: usize = n.parse().map_err(|_| ())?;
            self.tars.get(n).cloned().ok_or(())
        }
    }

    pub fn job(guard: bool) -> PushJob {
        PushJob {
            gate_tenant: "acmetrade".into(),
            serial: "0123456789abcdef".into(),
            tenant: "t-zz9zz9".into(),
            plan_id: "00".repeat(32),
            code: CODE.into(),
            site: SITE.into(),
            vmid: 115,
            domain: "dev.example.test".into(),
            kind: "plugin".into(),
            slug: "shop-tools".into(),
            guard,
            pkg_sha256: sha_hex(&pkg()),
            pkg_bytes: pkg().len() as u64,
        }
    }

    pub fn package() -> Package {
        Package {
            bytes: pkg(),
            files: vec![
                "shop-tools/inc/new.php".into(),
                "shop-tools/shop-tools.php".into(),
            ],
            sums: vec![
                ("shop-tools/inc/new.php".into(), sha_hex(b"<?php // new\n")),
                (
                    "shop-tools/shop-tools.php".into(),
                    sha_hex(b"<?php // v2\n"),
                ),
            ],
            dirs: vec!["shop-tools/inc".into(), "shop-tools".into()],
        }
    }

    pub fn old_site() -> Option<Files> {
        Some(
            [
                ("shop-tools/shop-tools.php", b"<?php // v1\n".to_vec()),
                ("shop-tools/data/kept.json", b"{}".to_vec()),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect(),
        )
    }

    pub const PID: &str = "fedcba9876543210fedcba9876543210";

    pub fn line(done: &Done, k: &str) -> String {
        let Done::Succeeded(l) = done else {
            return format!("{done:?}");
        };
        l.iter().find(|(a, _)| *a == k).unwrap().1.clone()
    }

    pub fn ledger(b: &Path) -> String {
        std::fs::read_to_string(b.join("state/site-pushes/abcdefgh/ledger")).unwrap()
    }

    #[test]
    fn a_good_push_lands_and_is_in_the_ledger() {
        let dd = dirs();
        let mut h = Fake {
            site: old_site(),
            free: 1 << 20,
            ..Fake::default()
        };
        let done = push(
            &mut h,
            &dd.0.join("state"),
            &job(false),
            &package(),
            PID,
            t0(),
        );
        assert_eq!(line(&done, "check"), "ok", "reason: good_ok");
        assert_eq!(line(&done, "overwrite"), "existing");
        assert_eq!(line(&done, "files_added"), "1", "reason: files_added");
        assert_eq!(line(&done, "files_replaced"), "1");
        assert_eq!(line(&done, "files_removed"), "0");
        assert_eq!(line(&done, "files_kept"), "1", "reason: n5_kept");
        // files not in the package stay
        assert!(h
            .site
            .as_ref()
            .unwrap()
            .contains_key("shop-tools/data/kept.json"));
        assert_eq!(
            ledger(&dd.0),
            format!("push {PID} 20261208t000000z plugin shop-tools applied\n")
        );
        let m = std::fs::metadata(dd.0.join("state/site-pushes/abcdefgh").join(PID)).unwrap();
        assert_eq!(m.permissions().mode() & 0o777, 0o700);
    }

    #[test]
    fn w5_a_push_that_breaks_the_site_is_put_back() {
        let dd = dirs();
        let mut h = Fake {
            site: old_site(),
            free: 1 << 20,
            after: vec![Health::Broken],
            ..Fake::default()
        };
        let done = push(
            &mut h,
            &dd.0.join("state"),
            &job(false),
            &package(),
            PID,
            t0(),
        );
        assert_eq!(line(&done, "check"), "restored", "reason: w5_put_back");
        assert_eq!(h.site, old_site());
        assert!(ledger(&dd.0).ends_with(" restored\n"));
        // a new folder broken: the whole folder goes
        let dd = dirs();
        let mut h = Fake {
            free: 1 << 20,
            after: vec![Health::Broken],
            ..Fake::default()
        };
        let done = push(
            &mut h,
            &dd.0.join("state"),
            &job(false),
            &package(),
            PID,
            t0(),
        );
        assert_eq!(line(&done, "check"), "restored", "reason: w5_new_put_back");
        assert_eq!(line(&done, "overwrite"), "new");
        // (W5b: a new folder only half removed is caught by the read-back above)
        assert_eq!(h.site, None);
        assert!(!h
            .steps
            .iter()
            .any(|s| s.starts_with("save_old") || s == "put_back"));
    }

    #[test]
    fn w11_a_package_that_does_not_land_as_sent_is_put_back() {
        let dd = dirs();
        let mut h = Fake {
            site: old_site(),
            free: 1 << 20,
            bad_unpack: true,
            ..Fake::default()
        };
        let done = push(
            &mut h,
            &dd.0.join("state"),
            &job(false),
            &package(),
            PID,
            t0(),
        );
        assert_eq!(
            done,
            Done::Failed("push_unpack_mismatch"),
            "reason: w11_landed"
        );
        assert_eq!(h.site, old_site(), "reason: w11_put_back");
        assert!(ledger(&dd.0).ends_with(" restored\n"));
        // the health check is not even asked: what landed is wrong already
        assert_eq!(h.steps.iter().filter(|s| *s == "health").count(), 1);
    }

    #[test]
    fn w6_a_put_back_that_does_not_read_back_needs_a_person() {
        let dd = dirs();
        let mut h = Fake {
            site: old_site(),
            free: 1 << 20,
            after: vec![Health::Broken],
            bad_put_back: true,
            ..Fake::default()
        };
        let done = push(
            &mut h,
            &dd.0.join("state"),
            &job(false),
            &package(),
            PID,
            t0(),
        );
        assert_eq!(
            done,
            Done::NeedsRecovery("push_restore_failed"),
            "reason: w6_read_back"
        );
        assert!(ledger(&dd.0).ends_with(" needs_recovery\n"));
    }

    #[test]
    fn w7_guard_yes_is_refused_before_the_site_is_touched() {
        // the gate's plan and root's marker agree on guard yes: refused at the check
        let dd = dirs();
        write(
            &dd.0.join("etc/stage-sites/abcdefgh"),
            b"guard yes\n",
            0o644,
        );
        let op = applied(&dd.0, &pkg(), |p| p.rest[2].1 = "yes".into());
        assert_eq!(
            check(&work(&dd.0), st(&dd.0), &op).err(),
            Some("push_guard_not_ready"),
            "reason: w7_guard"
        );
        // and push() itself never writes for such a job
        let dd = dirs();
        let mut h = Fake {
            site: old_site(),
            free: 1 << 20,
            ..Fake::default()
        };
        let done = push(
            &mut h,
            &dd.0.join("state"),
            &job(true),
            &package(),
            PID,
            t0(),
        );
        assert_eq!(
            done,
            Done::Failed("push_guard_not_ready"),
            "reason: w7_push_guard"
        );
        assert!(h.steps.is_empty());
        assert_eq!(h.site, old_site());
    }

    #[test]
    fn w10_an_old_folder_over_the_limit_stops_before_a_write_and_leaves_no_file() {
        let dd = dirs();
        let mut h = Fake {
            site: old_site(),
            free: 1 << 20,
            old_bytes: OLD_MAX + 1,
            ..Fake::default()
        };
        let done = push(
            &mut h,
            &dd.0.join("state"),
            &job(false),
            &package(),
            PID,
            t0(),
        );
        assert_eq!(
            done,
            Done::Failed("push_old_too_big"),
            "reason: w10_old_cap"
        );
        assert_eq!(h.writes, 0);
        assert!(
            std::fs::symlink_metadata(dd.0.join("state/site-pushes/abcdefgh").join(PID)).is_err(),
            "reason: w10_no_file_left"
        );
        // exactly at the limit: pushed
        let dd = dirs();
        let mut h = Fake {
            site: old_site(),
            free: 1 << 20,
            old_bytes: OLD_MAX,
            ..Fake::default()
        };
        let done = push(
            &mut h,
            &dd.0.join("state"),
            &job(false),
            &package(),
            PID,
            t0(),
        );
        assert_eq!(line(&done, "check"), "ok", "reason: w10_at_limit");
        let kept =
            dd.0.join("state/site-pushes/abcdefgh")
                .join(PID)
                .join("old.tar");
        assert_eq!(std::fs::metadata(kept).unwrap().len(), OLD_MAX);
    }

    #[test]
    fn sums_reads_only_names_under_the_slug_without_newlines() {
        let h = "ab".repeat(32);
        let ok = format!("{h}  shop-tools/b.php\0{h}  shop-tools/a b.php\0");
        assert_eq!(
            sums(ok.as_bytes(), "shop-tools").unwrap(),
            [
                ("shop-tools/a b.php".to_owned(), h.clone()),
                ("shop-tools/b.php".to_owned(), h.clone())
            ]
        );
        assert_eq!(sums(b"", "shop-tools").unwrap(), []);
        for bad in [
            format!("{h}  shop-tools/a\nb.php\0"),
            format!("{h}  other/a.php\0"),
            format!("{h}  shop-tools/\0"),
            format!("{h}  shop-tools-x/a.php\0"),
            format!("{h}  shop-tools/a.php"),
            format!("{h} shop-tools/a.php\0"),
            format!("{}  shop-tools/a.php\0", "AB".repeat(32)),
            format!("{h}  shop-tools/a.php\0{h}  shop-tools/a.php\0"),
        ] {
            assert_eq!(
                sums(bad.as_bytes(), "shop-tools"),
                Err("push_bad_name"),
                "reason: n2_names {bad:?}"
            );
        }
        assert_eq!(
            sums(
                &[b"ab".repeat(32), b"  shop-tools/\xff\0".to_vec()].concat(),
                "shop-tools"
            ),
            Err("push_bad_name")
        );
    }

    #[test]
    fn a_bad_name_in_the_old_folder_stops_the_push() {
        let dd = dirs();
        let mut m = old_site().unwrap();
        m.insert("shop-tools/a\nb.php".into(), b"x".to_vec());
        let mut h = Fake {
            site: Some(m),
            free: 1 << 20,
            ..Fake::default()
        };
        let done = push(
            &mut h,
            &dd.0.join("state"),
            &job(false),
            &package(),
            PID,
            t0(),
        );
        assert_eq!(done, Done::Failed("push_bad_name"), "reason: n2_push");
        assert_eq!(h.writes, 0);
    }

    #[test]
    fn w8_a_broken_site_or_a_full_disk_is_not_touched() {
        let dd = dirs();
        let mut h = Fake {
            site: old_site(),
            free: 1 << 20,
            before: vec![Health::Broken],
            ..Fake::default()
        };
        let done = push(
            &mut h,
            &dd.0.join("state"),
            &job(false),
            &package(),
            PID,
            t0(),
        );
        assert_eq!(done, Done::Failed("push_site_broken"), "reason: w8_broken");
        assert_eq!(h.writes, 0);
        assert_eq!(h.steps, ["health"]);
        // just room for twice the package / one byte short
        let dd = dirs();
        let need = (pkg().len() as u64 * 2).div_ceil(1024);
        let mut h = Fake {
            site: old_site(),
            free: need,
            ..Fake::default()
        };
        let done = push(
            &mut h,
            &dd.0.join("state"),
            &job(false),
            &package(),
            PID,
            t0(),
        );
        assert_eq!(line(&done, "check"), "ok", "reason: w8_room");
        let dd = dirs();
        let mut h = Fake {
            site: old_site(),
            free: need - 1,
            ..Fake::default()
        };
        let done = push(
            &mut h,
            &dd.0.join("state"),
            &job(false),
            &package(),
            PID,
            t0(),
        );
        assert_eq!(done, Done::Failed("push_disk_low"), "reason: w8_disk_low");
        assert_eq!(h.writes, 0);
    }

    /// §3.3: a card stopped while its push, or its undo, waited for the site's lock: no step of
    /// the container's is taken.
    #[test]
    fn a_card_stopped_while_it_waited_changes_no_site() {
        let dd = dirs();
        let mut h = Fake {
            site: old_site(),
            free: 1 << 20,
            stopped: true,
            ..Fake::default()
        };
        let state = dd.0.join("state");
        let done = push(&mut h, &state, &job(false), &package(), PID, t0());
        assert_eq!(done, Done::Failed("card_stopped"), "reason: push");
        assert!(h.steps.is_empty() && h.writes == 0, "reason: push_steps");
        h.stopped = false;
        let done = push(&mut h, &state, &job(false), &package(), PID, t0());
        assert_eq!(line(&done, "check"), "ok");
        (h.stopped, h.steps) = (true, Vec::new());
        let site = h.site.clone();
        let done = undo(&mut h, &state, &undo_job(PID, &ledger_time(t0())));
        assert_eq!(done, Done::Failed("card_stopped"), "reason: undo");
        assert!(h.steps.is_empty() && h.site == site, "reason: undo_steps");
    }

    /// The worker's own entry with a fake host behind `Does::push`.
    pub struct Doer(pub Fake, pub Vec<String>);
    impl crate::site_operation_worker::Does for Doer {
        fn create(&mut self, _: &str, _: &str, _: &str, _: &str) -> Done {
            self.1.push("create".into());
            Done::Failed("unavailable")
        }
        fn archive(&mut self, _: &str, _: &str, _: &str, _: &str) -> Done {
            self.1.push("archive".into());
            Done::Failed("unavailable")
        }
        fn remove(&mut self, _: &str, _: &str, _: &str, _: &str) -> Done {
            self.1.push("remove".into());
            Done::Failed("unavailable")
        }
        fn push(&mut self, state: &Path, job: &PushJob, pkg: &Package, id: &str, now: u64) -> Done {
            self.1.push(format!("push {id}"));
            push(&mut self.0, state, job, pkg, id, now)
        }
        fn push_undo(&mut self, state: &Path, u: &UndoJob) -> Done {
            self.1.push(format!("undo {}", u.push_id));
            undo(&mut self.0, state, u)
        }
    }

    // ------------------------------------------------------------- push-undo (design §3)

    pub const AT0: &str = "20261208t000000z";
    pub const PID2: &str = "00112233445566778899aabbccddeeff";

    pub fn undo_job(push_id: &str, at: &str) -> UndoJob {
        let mut j = job(false);
        j.pkg_sha256 = String::new();
        j.pkg_bytes = 0;
        UndoJob {
            job: j,
            push_id: push_id.into(),
            pushed_at: at.into(),
        }
    }

    /// A fake site after one good push `PID` at `t0()` (`site`: the folder before it).
    pub fn pushed(b: &Path, site: Option<Files>) -> Fake {
        let mut h = Fake {
            site,
            free: 1 << 20,
            ..Fake::default()
        };
        let done = push(&mut h, &b.join("state"), &job(false), &package(), PID, t0());
        assert_eq!(line(&done, "check"), "ok");
        h.steps.clear();
        h
    }

    #[test]
    fn u1_an_undo_puts_the_old_folder_back_and_marks_the_ledger() {
        let dd = dirs();
        let mut h = pushed(&dd.0, old_site());
        assert_ne!(h.site, old_site());
        let done = undo(&mut h, &dd.0.join("state"), &undo_job(PID, AT0));
        assert_eq!(line(&done, "check"), "undone", "reason: u1_undone");
        assert_eq!(line(&done, "push_id"), PID);
        assert_eq!(line(&done, "files_removed"), "1", "reason: u1_removed");
        assert_eq!(line(&done, "files_put_back"), "1", "reason: u1_put_back_n");
        assert_eq!(h.site, old_site(), "reason: u1_site");
        assert_eq!(
            h.steps,
            ["health", "put_back", "remove 1", "reload", "health"],
            "reason: u1_steps"
        );
        assert_eq!(line(&done, "reload"), "ok", "reason: u1_reload");
        assert_eq!(
            ledger(&dd.0),
            format!("push {PID} {AT0} plugin shop-tools undone\n"),
            "reason: u1_ledger"
        );
        // afb95 M2: an undone push's keep folder goes
        assert!(
            !dd.0.join("state/site-pushes/abcdefgh").join(PID).exists(),
            "reason: u1_keep_pruned"
        );
        // the gate reads the ledger where root writes it
        assert_eq!(
            plan::ledger_path(&dd.0.join("state"), CODE),
            dd.0.join("state").join(PUSHES).join(CODE).join(LEDGER),
            "reason: u1_ledger_path"
        );
        // undone once: never again
        let again = undo(&mut h, &dd.0.join("state"), &undo_job(PID, AT0));
        assert_eq!(again, Done::Failed("push_not_latest"), "reason: u1_twice");
    }

    #[test]
    fn u2_an_undo_of_a_new_folder_removes_the_whole_folder() {
        let dd = dirs();
        let mut h = pushed(&dd.0, None);
        let done = undo(&mut h, &dd.0.join("state"), &undo_job(PID, AT0));
        assert_eq!(line(&done, "check"), "undone", "reason: u2_undone");
        assert_eq!(line(&done, "files_removed"), "2");
        assert_eq!(line(&done, "files_put_back"), "0");
        assert_eq!(h.site, None, "reason: u2_whole");
        assert!(
            h.steps.contains(&"remove 2".into()) && !h.steps.contains(&"put_back".into()),
            "reason: u2_no_put_back"
        );
    }

    #[test]
    fn u3_only_the_last_standing_push_is_taken_back() {
        // a later push stands on top: the earlier one is not the last
        let dd = dirs();
        let mut h = pushed(&dd.0, old_site());
        let done = push(
            &mut h,
            &dd.0.join("state"),
            &job(false),
            &package(),
            PID2,
            t0() + 60,
        );
        assert_eq!(line(&done, "check"), "ok");
        h.steps.clear();
        let before = h.site.clone();
        let got = undo(&mut h, &dd.0.join("state"), &undo_job(PID, AT0));
        assert_eq!(got, Done::Failed("push_not_latest"), "reason: u3_not_last");
        assert!(h.steps.is_empty(), "reason: u3_untouched");
        assert_eq!(h.site, before);
        // an id the site never had
        let got = undo(
            &mut h,
            &dd.0.join("state"),
            &undo_job("0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f", AT0),
        );
        assert_eq!(got, Done::Failed("push_id_unknown"), "reason: u3_unknown");
        // the last push, but the plan's time is not the ledger's
        let got = undo(&mut h, &dd.0.join("state"), &undo_job(PID2, AT0));
        assert_eq!(got, Done::Failed("push_not_latest"), "reason: u3_pushed_at");
        assert!(h.steps.is_empty());
    }

    #[test]
    fn u3b_a_push_put_back_by_itself_is_not_undone_again() {
        let dd = dirs();
        let mut h = Fake {
            site: old_site(),
            free: 1 << 20,
            after: vec![Health::Broken],
            ..Fake::default()
        };
        let done = push(
            &mut h,
            &dd.0.join("state"),
            &job(false),
            &package(),
            PID,
            t0(),
        );
        assert_eq!(line(&done, "check"), "restored");
        h.steps.clear();
        let got = undo(&mut h, &dd.0.join("state"), &undo_job(PID, AT0));
        assert_eq!(got, Done::Failed("push_not_latest"), "reason: u3_restored");
        assert!(h.steps.is_empty());
    }

    #[test]
    fn u4_an_undo_that_does_not_read_back_needs_a_person() {
        let dd = dirs();
        let mut h = pushed(&dd.0, old_site());
        h.bad_put_back = true;
        let done = undo(&mut h, &dd.0.join("state"), &undo_job(PID, AT0));
        assert_eq!(
            done,
            Done::NeedsRecovery("push_restore_failed"),
            "reason: u4_read_back"
        );
        assert!(
            ledger(&dd.0).ends_with(" needs_recovery\n"),
            "reason: u4_ledger"
        );
    }

    #[test]
    fn u5_what_the_push_kept_is_needed_before_anything_is_touched() {
        for gone in ["pushed.sums", "old.sums", "dirs", "old.tar"] {
            let dd = dirs();
            let mut h = pushed(&dd.0, old_site());
            let keep = dd.0.join("state/site-pushes/abcdefgh").join(PID);
            std::fs::remove_file(keep.join(gone)).unwrap();
            let got = undo(&mut h, &dd.0.join("state"), &undo_job(PID, AT0));
            assert_eq!(got, Done::Failed("push_undo_not_kept"), "reason: u5 {gone}");
            assert!(h.steps.is_empty(), "reason: u5_untouched {gone}");
            assert!(ledger(&dd.0).ends_with(" applied\n"));
        }
        // both markers (or neither) is not as root wrote it
        let dd = dirs();
        let mut h = pushed(&dd.0, old_site());
        let keep = dd.0.join("state/site-pushes/abcdefgh").join(PID);
        write(&keep.join("old.none"), b"", 0o600);
        let got = undo(&mut h, &dd.0.join("state"), &undo_job(PID, AT0));
        assert_eq!(got, Done::Failed("push_undo_not_kept"), "reason: u5_both");
        assert!(h.steps.is_empty());
        // the new-folder push keeps old.none and no old.tar
        let dd = dirs();
        let _ = pushed(&dd.0, None);
        let keep = dd.0.join("state/site-pushes/abcdefgh").join(PID);
        assert!(keep.join("old.none").is_file(), "reason: u5_none_marker");
        assert!(!keep.join("old.sums").exists() && !keep.join("old.tar").exists());
        assert_eq!(
            sums(&std::fs::read(keep.join("added")).unwrap(), "shop-tools").unwrap(),
            package().sums,
            "reason: u5_added_kept"
        );
    }

    #[test]
    fn u7_a_keep_file_longer_than_root_writes_is_refused_not_cut() {
        // afb95 M1, both ways: exactly OLD_MAX is read whole, one byte more is refused
        for (extra, ok, why) in [(0u64, true, "u7_at_max"), (1, false, "u7_over_max")] {
            let dd = dirs();
            let mut h = pushed(&dd.0, old_site());
            let keep = dd.0.join("state/site-pushes/abcdefgh").join(PID);
            let mut b = std::fs::read(keep.join("pushed.sums")).unwrap();
            // one more record whose name fills the file to OLD_MAX (+ extra)
            let rec = 64 + 2 + 1 + "shop-tools/".len() as u64;
            let pad = OLD_MAX + extra - b.len() as u64 - rec;
            b.extend_from_slice(&format!("{}  shop-tools/", "0".repeat(64)).into_bytes());
            b.resize(b.len() + pad as usize, b'a');
            b.push(0);
            assert_eq!(b.len() as u64, OLD_MAX + extra);
            std::fs::remove_file(keep.join("pushed.sums")).unwrap();
            write(&keep.join("pushed.sums"), &b, 0o600);
            let got = undo(&mut h, &dd.0.join("state"), &undo_job(PID, AT0));
            if ok {
                assert_eq!(line(&got, "check"), "undone", "reason: {why}");
                assert_eq!(line(&got, "files_removed"), "1");
            } else {
                assert_eq!(got, Done::Failed("push_undo_not_kept"), "reason: {why}");
                assert!(h.steps.is_empty(), "reason: {why}_untouched");
            }
        }
    }

    #[test]
    fn u8_root_keeps_only_the_folders_an_undo_or_a_person_can_use() {
        let dd = dirs();
        let pushes = dd.0.join("state/site-pushes/abcdefgh");
        let mut h = pushed(&dd.0, old_site());
        let done = push(
            &mut h,
            &dd.0.join("state"),
            &job(false),
            &package(),
            PID2,
            t0() + 60,
        );
        assert_eq!(line(&done, "check"), "ok");
        assert!(!pushes.join(PID).exists(), "reason: u8_older_pruned");
        assert!(pushes.join(PID2).is_dir(), "reason: u8_last_kept");
        // a push that needs a person keeps its folder through later pushes
        let pid3 = "33333333333333333333333333333333";
        // (the first look is before the push: the site is fine then)
        h.after = vec![Health::Ok, Health::Broken];
        h.bad_put_back = true;
        let done = push(
            &mut h,
            &dd.0.join("state"),
            &job(false),
            &package(),
            pid3,
            t0() + 120,
        );
        assert_eq!(done, Done::NeedsRecovery("push_restore_failed"));
        assert!(pushes.join(pid3).is_dir(), "reason: u8_recovery_kept");
        // and the one before it, which stands again once that one is over
        assert!(pushes.join(PID2).is_dir(), "reason: u8_before_it_kept");
        // afb95 M4: nothing more onto the site until a person has looked: no push, no undo,
        // nothing written, no keep folder made (the pushes above, with no needs_recovery, went on)
        h.bad_put_back = false;
        h.steps.clear();
        let writes = h.writes;
        let pid4 = "44444444444444444444444444444444";
        let done = push(
            &mut h,
            &dd.0.join("state"),
            &job(false),
            &package(),
            pid4,
            t0() + 180,
        );
        assert_eq!(
            done,
            Done::Failed("push_needs_recovery"),
            "reason: m4_worker_push"
        );
        assert!(
            h.steps.is_empty() && h.writes == writes,
            "reason: m4_untouched"
        );
        assert!(!pushes.join(pid4).exists());
        assert!(pushes.join(pid3).is_dir());
        // a push put back by itself keeps nothing
        let dd = dirs();
        let mut h = Fake {
            site: old_site(),
            free: 1 << 20,
            after: vec![Health::Broken],
            ..Fake::default()
        };
        let done = push(
            &mut h,
            &dd.0.join("state"),
            &job(false),
            &package(),
            PID,
            t0(),
        );
        assert_eq!(line(&done, "check"), "restored");
        assert!(
            !dd.0.join("state/site-pushes/abcdefgh").join(PID).exists(),
            "reason: u8_restored_pruned"
        );
        // the ledger and the lock stay
        assert!(dd.0.join("state/site-pushes/abcdefgh/ledger").is_file());
    }

    #[test]
    fn u9_a_refused_reload_is_not_a_failure() {
        // afb95 N1: the host refuses the reload (before the A8 readback): still undone, said
        let dd = dirs();
        let mut h = pushed(&dd.0, old_site());
        h.no_reload = true;
        let got = undo(&mut h, &dd.0.join("state"), &undo_job(PID, AT0));
        assert_eq!(
            line(&got, "check"),
            "undone",
            "reason: u9_reload_not_failure"
        );
        assert_eq!(line(&got, "reload"), "not_ready", "reason: u9_reload_said");
        // the home page is asked once the files are sure to be seen
        assert!(
            h.steps.ends_with(&["settle".into(), "health".into()]),
            "reason: u9_settle"
        );
    }

    #[test]
    fn u10_an_older_push_needing_a_person_stops_the_undo_of_the_last() {
        // afb95 M4, both ways: the last push stands and is undoable on its own (u1); with an
        // older needs_recovery line above it the undo is refused and nothing is touched
        let dd = dirs();
        let mut h = pushed(&dd.0, old_site());
        let led = dd.0.join("state/site-pushes/abcdefgh/ledger");
        let now = std::fs::read_to_string(&led).unwrap();
        let older = format!("push {PID2} 20261207t230000z plugin shop-tools needs_recovery\n");
        std::fs::write(&led, format!("{older}{now}")).unwrap();
        let before = h.site.clone();
        let got = undo(&mut h, &dd.0.join("state"), &undo_job(PID, AT0));
        assert_eq!(
            got,
            Done::Failed("push_needs_recovery"),
            "reason: m4_worker_undo"
        );
        assert!(h.steps.is_empty(), "reason: m4_undo_untouched");
        assert_eq!(h.site, before);
        assert!(ledger(&dd.0).ends_with(" applied\n"));
    }

    #[test]
    fn w12_no_room_on_the_host_for_root_s_copy_stops_before_a_write() {
        // afb95 M2, both ways: ROOT_ROOM free goes on, one byte less is push_disk_low
        for (free, ok, why) in [
            (ROOT_ROOM, true, "w12_room"),
            (ROOT_ROOM - 1, false, "w12_root_disk_low"),
        ] {
            let dd = dirs();
            let mut h = Fake {
                site: old_site(),
                free: 1 << 20,
                root_free: Some(free),
                ..Fake::default()
            };
            let done = push(
                &mut h,
                &dd.0.join("state"),
                &job(false),
                &package(),
                PID,
                t0(),
            );
            if ok {
                assert_eq!(line(&done, "check"), "ok", "reason: {why}");
            } else {
                assert_eq!(done, Done::Failed("push_disk_low"), "reason: {why}");
                assert_eq!(h.writes, 0, "reason: {why}_no_write");
                assert!(
                    !dd.0.join("state/site-pushes/abcdefgh").join(PID).exists(),
                    "reason: {why}_no_keep"
                );
            }
        }
        // the host's own look is statvfs on root's folder: a real number here
        let dd = dirs();
        let b = crate::site_push_host::HostPush::default()
            .root_free(&dd.0)
            .unwrap();
        assert!(b > 0, "reason: w12_statvfs");
    }

    /// The gate's side of an undo by hand: the plan the gate made from the ledger.
    pub fn undo_applied(b: &Path, push_id: &str, at: &str) -> String {
        let (push_id, at) = (push_id.to_owned(), at.to_owned());
        applied(b, &pkg(), move |p| {
            p.action = "push-undo".into();
            p.rest = [
                ("domain", "dev.example.test".to_owned()),
                ("site_kind", "stage".into()),
                ("guard", "no".into()),
                ("push_id", push_id.clone()),
                ("kind", "plugin".into()),
                ("slug", "shop-tools".into()),
                ("pushed_at", at.clone()),
                ("sign", "none".into()),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect();
        })
    }

    #[test]
    fn u6_check_reads_an_undo_plan() {
        let dd = dirs();
        let op = undo_applied(&dd.0, PID, AT0);
        let Ok(Checked::Undo(u)) = check_v2(&work(&dd.0), st(&dd.0), &op) else {
            panic!("reason: u6_undo_checked");
        };
        assert_eq!(u, {
            let mut j = undo_job(PID, AT0);
            j.job.plan_id.clone_from(&u.job.plan_id);
            j
        });
        // an undo plan is never a push
        assert_eq!(
            check(&work(&dd.0), st(&dd.0), &op).err(),
            Some("bad_plan"),
            "reason: u6_not_a_push"
        );
        // a push id or a time root never writes
        for (id, at, why) in [
            ("FEDCBA9876543210FEDCBA9876543210", AT0, "u6_id_case"),
            ("fedcba9876543210", AT0, "u6_id_len"),
            (PID, "20261208T000000Z", "u6_at_form"),
        ] {
            let dd = dirs();
            let op = undo_applied(&dd.0, id, at);
            assert_eq!(
                check_v2(&work(&dd.0), st(&dd.0), &op).err(),
                Some("bad_plan"),
                "reason: {why}"
            );
        }
        // the same head checks as a push: a live site is refused
        let dd = dirs();
        let op = undo_applied(&dd.0, PID, AT0);
        std::fs::remove_file(dd.0.join("etc/stage-sites/abcdefgh")).unwrap();
        assert_eq!(
            check_v2(&work(&dd.0), st(&dd.0), &op).err(),
            Some("push_live_refused"),
            "reason: u6_live"
        );
    }

    #[test]
    fn site_op_run_carries_a_v2_undo_to_the_host() {
        let dd = dirs();
        mkdir(&dd.0.join("results"), 0o755);
        let fake = pushed(&dd.0, old_site());
        let op = undo_applied(&dd.0, PID, AT0);
        let mut doer = Doer(fake, Vec::new());
        let done = crate::site_operation_worker::run(&work(&dd.0), &op, &mut doer).unwrap();
        assert_eq!(line(&done, "check"), "undone", "reason: run_undo_routed");
        assert_eq!(doer.1, [format!("undo {PID}")]);
        let r = std::fs::read_to_string(dd.0.join("results").join(&op)).unwrap();
        assert_eq!(
            r.replace(PID, &"44".repeat(16)),
            include_str!("../fixtures/site-ops/result-push-undo-succeeded.txt"),
            "reason: run_undo_result"
        );
        assert_eq!(doer.0.site, old_site());
    }

    /// The way without a signature asks about the card too (afb95 M2 of the roster design).
    #[test]
    fn a_v2_push_of_a_stopped_card_never_reaches_the_host() {
        let dd = dirs();
        mkdir(&dd.0.join("results"), 0o755);
        let op = applied(&dd.0, &pkg(), |_| {});
        let mut w = work(&dd.0);
        w.card = |p| {
            if p.customer == "acmetrade" && p.code.as_deref() == Some(CODE) && !p.signed {
                Err("card_stopped")
            } else {
                Ok(())
            }
        };
        let mut doer = Doer(Fake::default(), Vec::new());
        assert_eq!(
            crate::site_operation_worker::run(&w, &op, &mut doer).unwrap(),
            Done::Failed("card_stopped")
        );
        assert!(doer.1.is_empty() && doer.0.steps.is_empty());
    }

    #[test]
    fn site_op_run_carries_a_v2_push_to_the_host_once() {
        let dd = dirs();
        mkdir(&dd.0.join("results"), 0o755);
        let op = applied(&dd.0, &pkg(), |_| {});
        let mut doer = Doer(
            Fake {
                site: old_site(),
                free: 1 << 20,
                ..Fake::default()
            },
            Vec::new(),
        );
        let done = crate::site_operation_worker::run(&work(&dd.0), &op, &mut doer).unwrap();
        assert_eq!(line(&done, "check"), "ok", "reason: run_v2_routed");
        assert_eq!(doer.1.len(), 1);
        let id = doer.1[0].strip_prefix("push ").unwrap();
        assert!(
            id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()),
            "reason: run_v2_push_id"
        );
        let r = std::fs::read_to_string(dd.0.join("results").join(&op)).unwrap();
        // the result file aibd reads (push id pinned to 44×16 as in fixtures/site-ops/README.md)
        assert_eq!(
            r.replace(id, &"44".repeat(16)),
            include_str!("../fixtures/site-ops/result-push-succeeded.txt"),
            "reason: run_v2_result"
        );
        // the same plan under another operation id: root's own claim stops it
        let op2 = "20261208T000001Z-0a1b2c3e";
        let rec = std::fs::read_to_string(dd.0.join("store/ops").join(&op)).unwrap();
        write(
            &dd.0.join("store/ops").join(op2),
            rec.replace(&op, op2).as_bytes(),
            0o600,
        );
        let plan_id = rec.lines().nth(3).unwrap();
        write(
            &dd.0.join("store/consumed").join(plan_id),
            format!("{op2}\n").as_bytes(),
            0o600,
        );
        let again = crate::site_operation_worker::run(&work(&dd.0), op2, &mut doer).unwrap();
        assert_eq!(again, Done::Failed("already_used"), "reason: run_v2_claim");
        assert_eq!(doer.1.len(), 1);
        // a v1 plan never reaches the push
        assert!(!is_v2(&work(&dd.0), "20261208T000002Z-00000000"));
    }

    #[test]
    fn ledger_time_is_utc() {
        assert_eq!(ledger_time(0), "19700101t000000z");
        assert_eq!(ledger_time(951_782_400), "20000229t000000z");
        assert_eq!(
            ledger_time(op_time("20261208T013059Z-0a1b2c3d").unwrap()),
            "20261208t013059z"
        );
    }
}
