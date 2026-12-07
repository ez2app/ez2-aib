//! Root's worker for a v2 `push` operation (DESIGN-site-push-worker-001c4-1208): the checks
//! (record ↔ plan ↔ consumed marker, root's own tables and stage marker, the staged package read
//! again and hashed again) and the order of the steps in the container, behind [`PushHost`].
//! Every write into the site's folder is the host's, as the site's own user; root writes only its
//! own `site-pushes/<code>/` (the old files, the ledger).

use crate::gate::{self, TableRule};
use crate::site_operation_dispatch as d;
use crate::site_operation_worker::{op_time, Done, WorkPlace, SITE_TENANTS, START_GRACE_SECS};
use crate::site_push_plan::{self as plan, PlanV2};
use crate::site_push_stage::{self as stage, Stage, Who};
use crate::site_push_tar as tar;
use std::path::{Path, PathBuf};

/// Root's push folder under the host state (`/var/lib/ez2-host-state`).
pub const PUSHES: &str = "site-pushes";
/// The ledger the gate's `site-push-list` reads.
pub const LEDGER: &str = "ledger";

/// What [`check`] found good: the site, the package, the plan's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushJob {
    pub gate_tenant: String,
    pub tenant: String,
    pub plan_id: String,
    pub code: String,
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

/// Every check before anything is changed (design §2 steps 1–3). `Err` is the result code.
pub fn check(at: &WorkPlace, st: Stage, op: &str) -> Result<(PushJob, Package), &'static str> {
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
    // only the unsigned stage push comes this way (the gate's stage-push-apply)
    if p.action != "push" || p.get("sign") != Some("none") {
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
    let sha = p.get("pkg_sha256").unwrap_or_default();
    let size: u64 = p
        .get("pkg_bytes")
        .and_then(|s| s.parse().ok())
        .ok_or("bad_plan")?;
    let who = Who {
        tenant: gate_tenant,
        serial,
    };
    let put_id = p.get("put_id").unwrap_or_default();
    // the stage's own words (its meta), then the bytes themselves hashed again: the gate's
    // account could have changed the file after the gate checked it
    let s = stage::staged(st, who, put_id, now).ok_or("push_put_unknown")?;
    if s.code != p.target || s.sha256 != sha || s.size != size {
        return Err("push_put_unknown");
    }
    let bytes = read_staged(st, gate_tenant, put_id, size).ok_or("push_put_unknown")?;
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
    let job = PushJob {
        gate_tenant: gate_tenant.to_owned(),
        tenant,
        plan_id: plan_id.to_owned(),
        code: p.target.clone(),
        vmid: row.vmid,
        domain: domain.to_owned(),
        kind: kind.to_owned(),
        slug: slug.to_owned(),
        guard,
        pkg_sha256: sha.to_owned(),
        pkg_bytes: size,
    };
    Ok((job, Package { bytes, files, sums }))
}

/// The site's home page as the host reads it inside the container.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Health {
    Ok,
    /// 5xx, no answer, or WordPress's fatal error page
    Broken,
}

/// The most root keeps of a site's old folder on the host (afb95 M1): counted by root as the
/// bytes arrive, never the container's own word.
pub const OLD_MAX: u64 = 64 * 1024 * 1024;

/// The container steps (design §2). The host runs every one that touches the site's folder as
/// the site's own user, each with its own time limit (afb95 N1); tests record. `Err(())` = the
/// step could not be carried out.
pub trait PushHost {
    fn health(&mut self, job: &PushJob) -> Result<Health, ()>;
    /// free KiB on the site's file system
    fn free_kib(&mut self, job: &PushJob) -> Result<u64, ()>;
    /// `sha256sum -z` of every file under `<kind>s/<slug>/` as the container printed it (read
    /// with [`sums`]); `None` when the folder is not there
    fn files(&mut self, job: &PushJob) -> Result<Option<Vec<u8>>, ()>;
    /// the old folder as a tar, written into `to` (root's own file; [`push`] counts and stops it)
    fn save_old(&mut self, job: &PushJob, to: &mut dyn std::io::Write) -> Result<(), ()>;
    /// whether the plugin / theme is active (wp, read-only form, as the site's user)
    fn active(&mut self, job: &PushJob) -> Result<bool, ()>;
    /// the package into `<kind>s/`
    fn unpack(&mut self, job: &PushJob, pkg: &[u8]) -> Result<(), ()>;
    fn reload(&mut self, job: &PushJob) -> Result<(), ()>;
    /// remove these files (`<slug>/…`); `whole`: the slug's folder was not there before, remove it
    fn remove(&mut self, job: &PushJob, files: &[String], whole: bool) -> Result<(), ()>;
    /// root's old tar back into `<kind>s/`
    fn put_back(&mut self, job: &PushJob, from: &Path) -> Result<(), ()>;
}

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

/// The old folder into `to` through [`Capped`]: `Err(code)` leaves no file behind.
fn save_old(host: &mut dyn PushHost, job: &PushJob, to: &Path) -> Result<(), &'static str> {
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
    let got = host.save_old(job, &mut c);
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

/// One more ledger line (the whole file written again through a new file).
fn ledger_add(dir: &Path, line: &str) -> std::io::Result<()> {
    let p = dir.join(LEDGER);
    let mut t = match std::fs::symlink_metadata(&p) {
        Ok(m) if m.is_file() => std::fs::read_to_string(&p)?,
        Ok(_) => return Err(std::io::Error::other("ledger is not a file")),
        Err(_) => String::new(),
    };
    t.push_str(line);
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

/// `site-op-run` for a v2 push: [`check`], root's own claim on the plan (one plan carried out
/// once, whatever the operation id), a fresh push id, then the host's steps.
pub fn run_v2(at: &WorkPlace, op: &str, does: &mut dyn crate::site_operation_worker::Does) -> Done {
    let st = Stage {
        dir: at.stage,
        uid: at.store_uid,
    };
    let (job, pkg) = match check(at, st, op) {
        Ok(j) => j,
        Err(code) => return Done::Failed(code),
    };
    if let Err(code) = crate::site_operation_worker::claim_plan(at.results, &job.plan_id) {
        return Done::Failed(code);
    }
    let mut id = [0u8; 16];
    if getrandom::fill(&mut id).is_err() {
        return Done::Failed("unavailable");
    }
    does.push(at.state, &job, &pkg, &d::hex(&id), (at.now)())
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
    // 6. the old files: their list and sums, the folder itself in root's own 0700 folder
    let old = match host.files(job) {
        Ok(None) => None,
        Ok(Some(out)) => match sums(&out, &job.slug) {
            Ok(v) => Some(v),
            Err(code) => return Done::Failed(code),
        },
        Err(()) => return Done::Failed("unavailable"),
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
    let old_tar = keep.join("old.tar");
    if old.is_some() {
        if let Err(code) = save_old(host, job, &old_tar) {
            let _ = std::fs::remove_dir(&keep);
            return Done::Failed(code);
        }
    }
    let old_names: Vec<&str> = old.iter().flatten().map(|(n, _)| n.as_str()).collect();
    let added: Vec<String> = pkg
        .files
        .iter()
        .filter(|f| !old_names.contains(&f.as_str()))
        .cloned()
        .collect();
    let counts = Counts {
        existing: old.is_some(),
        active,
        added: added.len(),
        replaced: pkg.files.len() - added.len(),
        // afb95 N5: the old files the package does not have stay, and are said
        kept: old_names.len() - (pkg.files.len() - added.len()),
    };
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
        return Done::Succeeded(result(job, push_id, &counts, "ok"));
    }
    // 10. put the old files back and read them again
    let back = host.remove(job, &added, old.is_none()).is_ok()
        && (old.is_none() || host.put_back(job, &old_tar).is_ok())
        && match host.files(job) {
            Ok(None) => old.is_none(),
            Ok(Some(out)) => sums(&out, &job.slug).ok() == old,
            Err(()) => false,
        };
    if !back {
        let _ = ledger_add(&dir, &ledger("needs_recovery"));
        return Done::NeedsRecovery("push_restore_failed");
    }
    if ledger_add(&dir, &ledger("restored")).is_err() {
        return Done::NeedsRecovery("unavailable");
    }
    if !wrote {
        return Done::Failed("unavailable");
    }
    if !landed {
        return Done::Failed("push_unpack_mismatch");
    }
    Done::Succeeded(result(job, push_id, &counts, "restored"))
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
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    struct Dirs(PathBuf);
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

    const OP: &str = "20261208T000000Z-0a1b2c3d";
    /// the operation id's own time: the gate applied then
    fn t0() -> u64 {
        op_time(OP).unwrap()
    }
    const SERIAL: &str = "0123456789abcdef";
    const CODE: &str = "abcdefgh";

    fn dirs() -> Dirs {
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
            &base.join("etc/site-tenants/jiangneng"),
            b"t-4my9g4\n",
            0o644,
        );
        write(
            &base.join("etc/customers/jiangneng.list"),
            b"plan 50000000000\nct abcdefgh 115 s-aaaaaa dev.example.test\n",
            0o644,
        );
        write(&base.join("etc/stage-sites/abcdefgh"), b"guard no\n", 0o644);
        Dirs(base)
    }

    fn policy(p: &Path, uid: u32, max: usize) -> Option<String> {
        d::read_small(p, uid, max as u64)
    }

    fn work(b: &Path) -> WorkPlace<'_> {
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

    fn pkg() -> Vec<u8> {
        tarball(&[
            ("shop-tools/", None),
            ("shop-tools/inc/", None),
            ("shop-tools/shop-tools.php", Some(b"<?php // v2\n")),
            ("shop-tools/inc/new.php", Some(b"<?php // new\n")),
        ])
    }

    /// The gate's side done by hand: the staged package, the plan, the consumed marker, the
    /// operation record. Returns the operation id.
    fn applied(b: &Path, bytes: &[u8], edit: impl Fn(&mut PlanV2)) -> String {
        let tenant_stage = b.join("stage/jiangneng");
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
            tenant: "jiangneng".into(),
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
            format!("{op}\njiangneng\n{SERIAL}\n{id}\n").as_bytes(),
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
        assert_eq!(job.vmid, 115);
        assert_eq!(
            (job.kind.as_str(), job.slug.as_str()),
            ("plugin", "shop-tools")
        );
        assert!(!job.guard);
        assert_eq!(job.tenant, "t-4my9g4");
        assert_eq!(
            p.files,
            ["shop-tools/inc/new.php", "shop-tools/shop-tools.php"]
        );
        assert_eq!(p.sums, package().sums, "reason: pkg_sums");
    }

    #[test]
    fn check_refuses() {
        // W1: the staged bytes changed after the gate checked them (same size)
        let dd = dirs();
        let op = applied(&dd.0, &pkg(), |_| {});
        let f =
            dd.0.join("stage/jiangneng/0123456789abcdef0123456789abcdef");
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
            dd.0.join("stage/jiangneng/0123456789abcdef0123456789abcdef");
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
            &dd.0.join("etc/customers/jiangneng.list"),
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

    #[derive(Default)]
    struct Fake {
        /// the slug folder: file → content
        site: Option<std::collections::BTreeMap<String, Vec<u8>>>,
        before: Vec<Health>,
        after: Vec<Health>,
        free: u64,
        /// put_back leaves this file changed (W6)
        bad_put_back: bool,
        steps: Vec<String>,
        saved: Option<std::collections::BTreeMap<String, Vec<u8>>>,
        writes: usize,
        /// bytes the old folder's tar comes to (0: the three bytes `old`)
        old_bytes: u64,
        /// the unpack lands one file with other bytes than the package's
        bad_unpack: bool,
    }

    /// What `sha256sum -z` prints for the folder.
    fn printed(m: &std::collections::BTreeMap<String, Vec<u8>>) -> Vec<u8> {
        m.iter()
            .flat_map(|(k, v)| format!("{}  {k}\0", sha_hex(v)).into_bytes())
            .collect()
    }

    impl PushHost for Fake {
        fn health(&mut self, _: &PushJob) -> Result<Health, ()> {
            self.steps.push("health".into());
            let q = if self.writes == 0 {
                &mut self.before
            } else {
                &mut self.after
            };
            Ok(if q.is_empty() {
                Health::Ok
            } else {
                q.remove(0)
            })
        }
        fn free_kib(&mut self, _: &PushJob) -> Result<u64, ()> {
            Ok(self.free)
        }
        fn files(&mut self, _: &PushJob) -> Result<Option<Vec<u8>>, ()> {
            Ok(self.site.as_ref().map(printed))
        }
        fn save_old(&mut self, _: &PushJob, to: &mut dyn std::io::Write) -> Result<(), ()> {
            self.steps.push("save_old".into());
            if self.old_bytes == 0 {
                to.write_all(b"old").map_err(|_| ())?;
            } else {
                let chunk = vec![0u8; 1 << 20];
                let mut left = self.old_bytes;
                while left > 0 {
                    let k = left.min(chunk.len() as u64);
                    to.write_all(&chunk[..k as usize]).map_err(|_| ())?;
                    left -= k;
                }
            }
            self.saved.clone_from(&self.site);
            Ok(())
        }
        fn active(&mut self, _: &PushJob) -> Result<bool, ()> {
            Ok(true)
        }
        fn unpack(&mut self, _: &PushJob, pkg: &[u8]) -> Result<(), ()> {
            self.steps.push("unpack".into());
            self.writes += 1;
            let r = tar::read(pkg, "shop-tools").map_err(|_| ())?;
            let m = self.site.get_or_insert_with(Default::default);
            for e in r.entries.iter().filter(|e| !e.dir) {
                m.insert(e.path.clone(), pkg[e.start..e.start + e.len].to_vec());
            }
            if self.bad_unpack {
                m.insert(
                    "shop-tools/shop-tools.php".into(),
                    b"<?php // other".to_vec(),
                );
            }
            Ok(())
        }
        fn reload(&mut self, _: &PushJob) -> Result<(), ()> {
            Ok(())
        }
        fn remove(&mut self, _: &PushJob, files: &[String], whole: bool) -> Result<(), ()> {
            self.steps.push(format!("remove {} {whole}", files.len()));
            if whole {
                self.site = None;
            } else if let Some(m) = &mut self.site {
                for f in files {
                    m.remove(f);
                }
            }
            Ok(())
        }
        fn put_back(&mut self, _: &PushJob, from: &Path) -> Result<(), ()> {
            self.steps.push("put_back".into());
            if self.old_bytes == 0 {
                assert_eq!(std::fs::read(from).unwrap(), b"old");
            }
            let mut m = self.saved.clone().ok_or(())?;
            if self.bad_put_back {
                m.insert("shop-tools/shop-tools.php".into(), b"half".to_vec());
            }
            self.site = Some(m);
            Ok(())
        }
    }

    fn job(guard: bool) -> PushJob {
        PushJob {
            gate_tenant: "jiangneng".into(),
            tenant: "t-4my9g4".into(),
            plan_id: "00".repeat(32),
            code: CODE.into(),
            vmid: 115,
            domain: "dev.example.test".into(),
            kind: "plugin".into(),
            slug: "shop-tools".into(),
            guard,
            pkg_sha256: sha_hex(&pkg()),
            pkg_bytes: pkg().len() as u64,
        }
    }

    fn package() -> Package {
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
        }
    }

    fn old_site() -> Option<std::collections::BTreeMap<String, Vec<u8>>> {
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

    const PID: &str = "fedcba9876543210fedcba9876543210";

    fn line(done: &Done, k: &str) -> String {
        let Done::Succeeded(l) = done else {
            return format!("{done:?}");
        };
        l.iter().find(|(a, _)| *a == k).unwrap().1.clone()
    }

    fn ledger(b: &Path) -> String {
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
        assert!(!h.steps.iter().any(|s| s == "save_old" || s == "put_back"));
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

    /// The worker's own entry with a fake host behind `Does::push`.
    struct Doer(Fake, Vec<String>);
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
        assert!(
            r.starts_with("succeeded\naction push\nsite_code abcdefgh\n"),
            "reason: run_v2_result {r}"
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
