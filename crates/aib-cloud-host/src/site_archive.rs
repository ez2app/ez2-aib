// SPDX-License-Identifier: Apache-2.0
//! An owner's "stop and archive" of one site (`site-op-run`, action `archive`; ebab8 21:51,
//! CONTRACT-acmetrade-site-ops-216d5-1201 §29–30). Nothing is destroyed and nothing deleted:
//!
//! 1. The site's table row, its site record and its archive record must agree: the record's
//!    tenant is the operation's, its container and main domain are the row's; a site with an
//!    archive record already is refused (`already_archived`).
//! 2. The archive record is written first (`archiving`, with the site's Caddy block as it was
//!    and whether the container ran), so every later step can be read back and undone by a
//!    person.
//! 3. The site's block on the edge is swapped for the suspension block (HTTP 503, the Edge's
//!    suspension page, nothing reaches the CT — the same block `site suspend` writes; ebab8
//!    12-02 04:00: a removed block left Cloudflare answering 525, the page the customer must
//!    see is the suspension page), validated, reloaded, put back when it does not validate;
//!    then the container is stopped. The container, its disks, the
//!    site record and the tenant table row stay; DNS is not touched (Cloudflare writes are
//!    closed for this path tonight; the name stays the tenant's while the row stays).
//! 4. Read back: the edge serves the name only with the suspension block (or not at all) and
//!    the container is stopped. Then the
//!    record says `archived` with `retain_until` (30 days). Anything changed and not read back
//!    is `needs_recovery`; nothing changed is `failed`.

use std::path::Path;

use aib_cloud::sitecreate::Probe;
use serde_json::{json, Value};

use crate::gate::Ct;
use crate::site_operation_worker::Done;

/// Root's archive records, one per container code (`<code>.json`, 0600).
pub const ARCHIVE_STATE: &str = "/var/lib/ez2-host-state/site-archives";
/// How long an archived site is kept before a person may destroy it (contract: 30 days).
pub const RETAIN_DAYS: u64 = 30;

/// What archiving needs of the host. [`HostArchive`] on the host; tests record.
pub trait ArchiveHost {
    /// The host lock, the one site openings take (ebab8 21:59: two Caddyfile reloads must
    /// not cross). `Err` is the result code; nothing is changed.
    fn lock(&mut self) -> Result<(), &'static str>;
    fn unlock(&mut self);
    /// The gate's marker that this site is archived ([`crate::gate::ARCHIVED_DIR`]): its
    /// owner's site list no longer offers the archive button.
    fn mark_archived(&mut self, code: &str) -> Result<(), String>;
    /// The site record (`<records>/<site>.json`).
    fn record(&mut self, site: &str) -> Result<Value, String>;
    /// The archive record of a container code; `Ok(None)`: none.
    fn archive_record(&mut self, code: &str) -> Result<Option<Value>, String>;
    /// Written whole and read back.
    fn write_archive_record(&mut self, code: &str, rec: &Value) -> Result<(), String>;
    /// `running`, `stopped`, … (`pct status`).
    fn ct_status(&mut self, ct: u32) -> Result<String, String>;
    /// Shut down, or stopped hard when a shutdown does not end it (08de5 L5: the database
    /// inside gets its chance to close). `Ok` says which: `shutdown` or `stop`.
    fn stop(&mut self, ct: u32) -> Result<&'static str, String>;
    /// Whether the entry can serve the suspension page ([`crate::probe::edge_page_ready`]):
    /// asked before anything changes, only when the suspension block is to be put in.
    fn page_ready(&mut self) -> Result<(), String>;
    /// The edge configuration.
    fn entry(&mut self) -> Result<String, String>;
    /// The edge configuration replaced, validated and reloaded; put back when it does not
    /// validate.
    fn write_entry(&mut self, text: &str) -> Result<(), String>;
    /// The site's ssh keys taken away under the lock this holds ([`crate::sshkeycmd::drop_site`],
    /// P2a-0 r3 §H): the roster, the jump file emptied, the hop off, its sessions cut, the
    /// jump account removed.
    fn drop_ssh(&mut self, site: &str) -> Result<(), crate::sshkeycmd::DropBad>;
}

/// `YYYY-MM-DD` of unix seconds (UTC).
pub fn ymd(secs: u64) -> String {
    let days = i64::try_from(secs / 86_400).unwrap_or(0) + 719_468;
    let era = days.div_euclid(146_097);
    let doe = days - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Archive the site behind `row` for the records' tenant `tenant`, under operation `op`.
pub fn archive(host: &mut dyn ArchiveHost, tenant: &str, row: &Ct, op: &str, now: u64) -> Done {
    if let Err(c) = host.lock() {
        return Done::Failed(c);
    }
    let done = archive_locked(host, tenant, row, op, now);
    host.unlock();
    done
}

fn archive_locked(host: &mut dyn ArchiveHost, tenant: &str, row: &Ct, op: &str, now: u64) -> Done {
    // 1. agree, nothing changed yet
    let Ok(rec) = host.record(&row.site) else {
        return Done::Failed("unavailable");
    };
    if aib_cloud::site::record_tenant(&rec) != Some(tenant) {
        return Done::Failed("forbidden");
    }
    let Ok(spec) = aib_cloud::site::spec_from_record_strict(&rec) else {
        return Done::Failed("unavailable");
    };
    if spec.ct != row.vmid || spec.primary() != row.domain || spec.code != row.site {
        return Done::Failed("forbidden");
    }
    match host.archive_record(&row.code) {
        Ok(None) => {}
        Ok(Some(a)) if a["state"] == "archived" => {
            // the marker may not have been written last time (08de5 L8): write it again, or
            // the owner keeps being offered a button that always fails
            let _ = host.mark_archived(&row.code);
            return Done::Failed("already_archived");
        }
        // a run that stopped half way (08de5 L6): a person looks, never "archived"
        Ok(Some(_)) => return Done::NeedsRecovery("archive_unverified"),
        Err(_) => return Done::Failed("unavailable"),
    }
    let Ok(entry) = host.entry() else {
        return Done::Failed("unavailable");
    };
    let Ok(status) = host.ct_status(row.vmid) else {
        return Done::Failed("unavailable");
    };
    let served = aib_cloud::siteremove::unserve_probe(Some(&entry), &row.site, &row.domain)
        == Probe::NotDone;
    let block = aib_cloud::quarantine::caddy_block_text(&entry, &row.site).ok();
    let new_entry = if served {
        match aib_cloud::site::caddy_block_is_suspended(&entry, &row.site) {
            Ok(true) => None,
            Ok(false) => {
                // pv15: without the page the block answers 404, not the 503 page; refused
                // before the record, so nothing is changed (the owner reads "host setup is
                // not ready, contact us")
                // the owner's code stays the same; the reason goes to results/<op>.err
                // (crate::worker_err; c2f0b / 3e53b N1: page missing, caddy cannot read it,
                // or the entry did not answer)
                if let Err(why) = host.page_ready() {
                    eprintln!(
                        "archive {}: platform_not_shielded: suspension page not ready: {why}",
                        row.site
                    );
                    return Done::Failed("platform_not_shielded");
                }
                let page =
                    aib_cloud::site::caddy_block_suspended(&spec, crate::probe::SUSPENDED_PAGE);
                match aib_cloud::site::caddy_swap_block(&entry, &row.site, &page) {
                    Ok(t) => Some(t),
                    Err(_) => return Done::Failed("unavailable"),
                }
            }
            Err(_) => return Done::Failed("unavailable"),
        }
    } else {
        None
    };
    let retain_until = ymd(now + RETAIN_DAYS * 86_400);
    let mut record = json!({
        "state": "archiving",
        "operation": op,
        "code": row.code,
        "site": row.site,
        "ct": row.vmid,
        "domain": row.domain,
        "tenant": tenant,
        "started_at": now,
        "retain_until": retain_until,
        "before": { "ct_status": status, "caddy_block": block },
    });
    // 1b. the site's ssh keys, before anything else changes (P2a-0 r1 §4, r3 §H): a stop
    // here leaves the site as it was (rolled back) or its keys for a person (stuck)
    if let Err(bad) = host.drop_ssh(&row.site) {
        eprintln!("archive {}: ssh keys: {}", row.site, bad.word());
        return match bad {
            crate::sshkeycmd::DropBad::RolledBack(_) => Done::Failed("unavailable"),
            crate::sshkeycmd::DropBad::Stuck(_) => Done::NeedsRecovery("archive_unverified"),
        };
    }
    // 2. the record before anything changes
    if host.write_archive_record(&row.code, &record).is_err() {
        return Done::Failed("unavailable");
    }
    // 3. the suspension page on the edge, then stopped
    if let Some(t) = &new_entry {
        if host.write_entry(t).is_err() {
            return Done::NeedsRecovery("archive_unverified");
        }
    }
    let mut stopped_by = Value::Null;
    if status.trim() != "stopped" {
        match host.stop(row.vmid) {
            Ok(how) => stopped_by = Value::from(how),
            Err(_) => return Done::NeedsRecovery("archive_unverified"),
        }
    }
    // 4. read back
    let off = host.entry().is_ok_and(|e| {
        aib_cloud::site::caddy_block_is_suspended(&e, &row.site) == Ok(true)
            || aib_cloud::siteremove::unserve_probe(Some(&e), &row.site, &row.domain) == Probe::Done
    });
    let stopped = host
        .ct_status(row.vmid)
        .is_ok_and(|s| s.trim() == "stopped");
    if !off || !stopped {
        return Done::NeedsRecovery("archive_unverified");
    }
    record["state"] = Value::from("archived");
    record["stopped_by"] = stopped_by;
    if host.write_archive_record(&row.code, &record).is_err()
        || host.mark_archived(&row.code).is_err()
    {
        return Done::NeedsRecovery("archive_unverified");
    }
    Done::Succeeded(vec![
        ("site_code", row.code.clone()),
        ("domain", row.domain.clone()),
        ("retain_until", retain_until),
    ])
}

/// Take the host lock for archive / permanent removal as operation `op`: asked again while
/// a live operation holds it (up to [`crate::sitecreaterun::LOCK_TRIES`]), `host_busy` after.
/// A cut-off holder is never taken over: refused at once as `host_cut_off` (not busy: waiting
/// does not end it, a person does; ebab8 12:46 二), its lock file left as it is; so is one
/// whose lock file cannot be proven free (damaged, 3e53b L1). Archive and permanent
/// removal keep no journal, so that file is the only trace
/// of the cut-off operation (ebab8 12:39 三 A); a person finishes it first
/// ([`crate::opstore::CUT_OFF_HELP`]).
pub(crate) fn lock_at(
    paths: &crate::opstore::LockPaths,
    op: &str,
    pid: u32,
    pause: &mut impl FnMut(),
) -> Result<(), &'static str> {
    use crate::opstore as o;
    let mut tries = 1;
    loop {
        match o::acquire_with(paths, op, pid, o::TakeOver::Never) {
            Ok(o::Got::Taken) => return Ok(()),
            // never with TakeOver::Never; refused all the same, nothing written
            Ok(o::Got::TookOver(_)) => return Err("host_busy"),
            Err(e) if e.contains(o::CUT_OFF) => return Err("host_cut_off"),
            // a lock file that cannot be proven free: a person looks, as for a cut-off one
            Err(e) if e.contains(o::NOT_PROVEN_FREE) => return Err("host_cut_off"),
            Err(e)
                if e.starts_with("host is locked by operation")
                    && tries < crate::sitecreaterun::LOCK_TRIES =>
            {
                tries += 1;
                pause();
            }
            Err(_) => return Err("host_busy"),
        }
    }
}

/// The host. Holds the host lock between `lock` and `unlock`.
#[derive(Default)]
pub struct HostArchive {
    held: Option<(crate::opstore::LockPaths, String)>,
}

fn pct(args: &[&str], secs: u64) -> Result<String, String> {
    let mut c = std::process::Command::new("pct");
    c.args(args);
    crate::probe::run_capture(&mut c, std::time::Duration::from_secs(secs))
}

impl ArchiveHost for HostArchive {
    fn lock(&mut self) -> Result<(), &'static str> {
        use crate::opstore as o;
        let paths = o::LockPaths::host().map_err(|_| "unavailable")?;
        let op = o::op_id(
            crate::probe::unix_now(),
            o::random4().map_err(|_| "unavailable")?,
        );
        let pid = std::process::id();
        lock_at(&paths, &op, pid, &mut crate::sitecreaterun::pause)?;
        self.held = Some((paths, op));
        Ok(())
    }

    fn mark_archived(&mut self, code: &str) -> Result<(), String> {
        use std::os::unix::fs::DirBuilderExt;
        let dir = Path::new(crate::site_operation_worker::TABLES)
            .parent()
            .ok_or("no tables folder")?
            .join(crate::gate::ARCHIVED_DIR);
        if !dir.is_dir() {
            std::fs::DirBuilder::new()
                .mode(0o755)
                .create(&dir)
                .map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        crate::site_operation_worker::replace(&dir, code, "archived\n", 0o644)
            .map_err(|e| format!("{}/{code}: {e}", dir.display()))?;
        if std::fs::read_to_string(dir.join(code)).ok().as_deref() != Some("archived\n") {
            return Err(format!("{}/{code}: not as written", dir.display()));
        }
        Ok(())
    }

    fn drop_ssh(&mut self, site: &str) -> Result<(), crate::sshkeycmd::DropBad> {
        use crate::sshkeycmd::DropBad;
        let (paths, op) = self
            .held
            .as_ref()
            .ok_or(DropBad::RolledBack("not_locked"))?;
        let held = crate::opstore::held_by(paths, op, std::process::id())
            .map_err(|_| DropBad::RolledBack("not_locked"))?;
        crate::sshkeycmd::drop_site(&held, site)
    }

    fn unlock(&mut self) {
        if let Some((paths, op)) = self.held.take() {
            let _ = crate::opstore::release(&paths, &op, std::process::id());
        }
    }

    fn record(&mut self, site: &str) -> Result<Value, String> {
        if !aib_cloud::site::valid_code(site) {
            return Err("not a site code".into());
        }
        let p = Path::new(crate::sitecreatecmd::RECORDS).join(format!("{site}.json"));
        let t = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        serde_json::from_str(&t).map_err(|e| e.to_string())
    }

    fn archive_record(&mut self, code: &str) -> Result<Option<Value>, String> {
        let p = Path::new(ARCHIVE_STATE).join(format!("{code}.json"));
        match std::fs::read_to_string(&p) {
            Ok(t) => serde_json::from_str(&t)
                .map(Some)
                .map_err(|e| e.to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{}: {e}", p.display())),
        }
    }

    fn write_archive_record(&mut self, code: &str, rec: &Value) -> Result<(), String> {
        use std::os::unix::fs::DirBuilderExt;
        let dir = Path::new(ARCHIVE_STATE);
        if !dir.is_dir() {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)
                .map_err(|e| format!("{ARCHIVE_STATE}: {e}"))?;
        }
        let text = serde_json::to_string_pretty(rec).map_err(|e| e.to_string())? + "\n";
        let name = format!("{code}.json");
        crate::site_operation_worker::replace(dir, &name, &text, 0o600)
            .map_err(|e| format!("{ARCHIVE_STATE}/{name}: {e}"))?;
        if std::fs::read_to_string(dir.join(&name)).ok().as_deref() != Some(text.as_str()) {
            return Err(format!("{ARCHIVE_STATE}/{name}: not as written"));
        }
        Ok(())
    }

    fn ct_status(&mut self, ct: u32) -> Result<String, String> {
        let out = pct(&["status", &ct.to_string()], 20)?;
        out.trim()
            .strip_prefix("status: ")
            .map(str::to_owned)
            .ok_or_else(|| "pct status: not understood".into())
    }

    fn stop(&mut self, ct: u32) -> Result<&'static str, String> {
        let ct = ct.to_string();
        if pct(&["shutdown", &ct, "--timeout", "60"], 90).is_ok() {
            return Ok("shutdown");
        }
        pct(&["stop", &ct], 180).map(|_| "stop")
    }

    fn page_ready(&mut self) -> Result<(), String> {
        crate::probe::edge_page_ready(crate::probe::SUSPENDED_PAGE)
    }

    fn entry(&mut self) -> Result<String, String> {
        crate::probe::edge_caddyfile()
    }

    fn write_entry(&mut self, text: &str) -> Result<(), String> {
        crate::probe::edge_apply_caddyfile(text).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENTRY: &str = "{\n\temail ops@example.com\n}\n\n# site:s-aaaaaa\nshop.example.test {\n\treverse_proxy 10.77.0.15:80\n}\n\n# site:s-bbbbbb\nother.example.com {\n\treverse_proxy 10.77.0.20:80\n}\n";

    #[derive(Default)]
    struct Fake {
        calls: Vec<String>,
        rec: Option<Value>,
        archived: Option<Value>,
        entry: String,
        status: String,
        fail: &'static str,
    }

    impl ArchiveHost for Fake {
        fn lock(&mut self) -> Result<(), &'static str> {
            self.calls.push("lock".into());
            Ok(())
        }
        fn unlock(&mut self) {
            self.calls.push("unlock".into());
        }
        fn mark_archived(&mut self, code: &str) -> Result<(), String> {
            self.calls.push(format!("mark {code}"));
            Ok(())
        }
        fn record(&mut self, site: &str) -> Result<Value, String> {
            self.calls.push(format!("record {site}"));
            self.rec.clone().ok_or_else(|| "none".into())
        }
        fn archive_record(&mut self, _: &str) -> Result<Option<Value>, String> {
            Ok(self.archived.clone())
        }
        fn write_archive_record(&mut self, _: &str, rec: &Value) -> Result<(), String> {
            self.calls.push(format!("archive_record {}", rec["state"]));
            self.archived = Some(rec.clone());
            Ok(())
        }
        fn ct_status(&mut self, _: u32) -> Result<String, String> {
            Ok(self.status.clone())
        }
        fn stop(&mut self, ct: u32) -> Result<&'static str, String> {
            self.calls.push(format!("stop {ct}"));
            if self.fail == "stop" {
                return Err("no".into());
            }
            self.status = "stopped".into();
            Ok("shutdown")
        }
        fn drop_ssh(&mut self, site: &str) -> Result<(), crate::sshkeycmd::DropBad> {
            self.calls.push(format!("drop_ssh {site}"));
            match self.fail {
                "drop" => Err(crate::sshkeycmd::DropBad::RolledBack("hop_failed")),
                "drop_stuck" => Err(crate::sshkeycmd::DropBad::Stuck("disconnect_failed")),
                _ => Ok(()),
            }
        }
        fn page_ready(&mut self) -> Result<(), String> {
            self.calls.push("page".into());
            if self.fail == "page" {
                return Err("no page".into());
            }
            Ok(())
        }
        fn entry(&mut self) -> Result<String, String> {
            Ok(self.entry.clone())
        }
        fn write_entry(&mut self, text: &str) -> Result<(), String> {
            self.calls.push("write_entry".into());
            if self.fail == "entry" {
                return Err("validate".into());
            }
            self.entry = text.to_owned();
            Ok(())
        }
    }

    fn rec(tenant: &str) -> Value {
        let spec = aib_cloud::site::SiteSpec {
            code: "s-aaaaaa".into(),
            ct: 115,
            ip_last: 15,
            hosts: vec!["shop.example.test".into()],
            wp: true,
            locale: "zh_TW".into(),
            limits: aib_cloud::site::Limits::START,
            fw_group: "ez2-site-v2".into(),
            ssh_port: None,
            hop: false,
        };
        let mut r = aib_cloud::site::record(&spec, "2026-11-10T01:00:00Z");
        r["tenant_id"] = Value::from(tenant);
        r
    }

    fn fake(tenant: &str) -> Fake {
        Fake {
            rec: Some(rec(tenant)),
            entry: ENTRY.into(),
            status: "running".into(),
            ..Fake::default()
        }
    }

    fn row() -> Ct {
        Ct {
            code: "abcdefgh".into(),
            vmid: 115,
            site: "s-aaaaaa".into(),
            domain: "shop.example.test".into(),
            mark: crate::gate::Mark::Live,
        }
    }

    const NOW: u64 = 1_796_130_000;

    #[test]
    fn archive_takes_the_site_s_ssh_keys_first_and_a_stop_there_changes_nothing() {
        let mut h = fake("t-zz9zz9");
        h.fail = "drop";
        assert_eq!(
            archive(&mut h, "t-zz9zz9", &row(), "op1", NOW),
            Done::Failed("unavailable"),
            "reason: archive_drop_rolled_back"
        );
        assert_eq!(
            h.calls,
            vec![
                "lock",
                "record s-aaaaaa",
                "page",
                "drop_ssh s-aaaaaa",
                "unlock"
            ],
            "reason: archive_drop_before_anything"
        );
        assert!(h.archived.is_none(), "reason: archive_drop_no_record");
        let mut h = fake("t-zz9zz9");
        h.fail = "drop_stuck";
        assert_eq!(
            archive(&mut h, "t-zz9zz9", &row(), "op1", NOW),
            Done::NeedsRecovery("archive_unverified"),
            "reason: archive_drop_stuck"
        );
        assert!(!h.calls.iter().any(|c| c.starts_with("stop")));
    }

    #[test]
    fn archive_takes_the_site_off_the_edge_stops_it_and_keeps_it() {
        // the fixture record must be a whole record, or every other test passes for nothing
        assert!(
            aib_cloud::site::spec_from_record_strict(&rec("t-zz9zz9")).is_ok(),
            "reason: archive_fixture_record_whole {:?}",
            aib_cloud::site::spec_from_record_strict(&rec("t-zz9zz9")).err()
        );
        let mut h = fake("t-zz9zz9");
        let done = archive(&mut h, "t-zz9zz9", &row(), "op1", NOW);
        assert_eq!(
            done,
            Done::Succeeded(vec![
                ("site_code", "abcdefgh".into()),
                ("domain", "shop.example.test".into()),
                ("retain_until", ymd(NOW + 30 * 86_400)),
            ]),
            "reason: archive_ok"
        );
        assert_eq!(
            h.calls,
            vec![
                "lock",
                "record s-aaaaaa",
                "page",
                "drop_ssh s-aaaaaa",
                "archive_record \"archiving\"",
                "write_entry",
                "stop 115",
                "archive_record \"archived\"",
                "mark abcdefgh",
                "unlock",
            ],
            "reason: archive_order_record_first"
        );
        assert!(
            !h.entry.contains("reverse_proxy 10.77.0.15"),
            "reason: archive_off_edge"
        );
        assert_eq!(
            aib_cloud::site::caddy_block_is_suspended(&h.entry, "s-aaaaaa").ok(),
            Some(true),
            "reason: archive_suspension_page"
        );
        assert!(
            h.entry.contains("status 503") && h.entry.contains("/srv/errors"),
            "reason: archive_suspension_page_503"
        );
        assert!(
            h.entry.contains("other.example.com"),
            "reason: archive_other_sites_kept"
        );
        let a = h.archived.unwrap();
        assert_eq!(
            a["before"]["ct_status"], "running",
            "reason: archive_before_kept"
        );
        assert_eq!(a["stopped_by"], "shutdown", "reason: archive_stopped_by");
        assert!(
            a["before"]["caddy_block"]
                .as_str()
                .unwrap()
                .contains("reverse_proxy 10.77.0.15"),
            "reason: archive_block_kept"
        );
    }

    #[test]
    fn another_tenants_site_is_not_touched() {
        let mut h = fake("t-other1");
        assert_eq!(
            archive(&mut h, "t-zz9zz9", &row(), "op1", NOW),
            Done::Failed("forbidden"),
            "reason: archive_other_tenant"
        );
        assert_eq!(
            h.calls,
            vec!["lock", "record s-aaaaaa", "unlock"],
            "reason: archive_other_tenant nothing done"
        );
    }

    #[test]
    fn a_row_that_names_another_container_is_not_touched() {
        let mut h = fake("t-zz9zz9");
        let mut r = row();
        r.vmid = 116;
        assert_eq!(
            archive(&mut h, "t-zz9zz9", &r, "op1", NOW),
            Done::Failed("forbidden"),
            "reason: archive_row_mismatch"
        );
        assert_eq!(
            h.calls.len(),
            3,
            "reason: archive_row_mismatch nothing done"
        );
    }

    #[test]
    fn an_archived_site_is_not_archived_again() {
        let mut h = fake("t-zz9zz9");
        h.archived = Some(json!({"state": "archived"}));
        assert_eq!(
            archive(&mut h, "t-zz9zz9", &row(), "op2", NOW),
            Done::Failed("already_archived"),
            "reason: archive_twice"
        );
        assert_eq!(
            h.calls,
            vec!["lock", "record s-aaaaaa", "mark abcdefgh", "unlock"],
            "reason: archive_twice only the marker again"
        );
    }

    #[test]
    fn a_site_left_half_archived_is_not_called_archived() {
        let mut h = fake("t-zz9zz9");
        h.archived = Some(json!({"state": "archiving"}));
        assert_eq!(
            archive(&mut h, "t-zz9zz9", &row(), "op2", NOW),
            Done::NeedsRecovery("archive_unverified"),
            "reason: archive_half_done"
        );
        assert_eq!(h.calls.len(), 3, "reason: archive_half_done nothing done");
    }

    #[test]
    fn a_step_that_fails_after_the_record_needs_a_person() {
        for (fail, stopped) in [("entry", false), ("stop", false)] {
            let mut h = fake("t-zz9zz9");
            h.fail = fail;
            assert_eq!(
                archive(&mut h, "t-zz9zz9", &row(), "op1", NOW),
                Done::NeedsRecovery("archive_unverified"),
                "reason: archive_fail_{fail}"
            );
            assert_eq!(
                h.archived.as_ref().unwrap()["state"],
                "archiving",
                "reason: archive_fail_{fail} record stays archiving"
            );
            assert_eq!(
                h.status == "stopped",
                stopped,
                "reason: archive_fail_{fail}"
            );
        }
    }

    #[test]
    fn a_missing_suspension_page_refuses_before_anything_changes() {
        let mut h = fake("t-zz9zz9");
        h.fail = "page";
        let done = archive(&mut h, "t-zz9zz9", &row(), "op1", NOW);
        assert_eq!(
            done,
            Done::Failed("platform_not_shielded"),
            "reason: archive_page_missing_refused"
        );
        assert_eq!(
            h.calls,
            vec!["lock", "record s-aaaaaa", "page", "unlock"],
            "reason: archive_page_missing_nothing_changed"
        );
        assert_eq!(h.entry, ENTRY, "reason: archive_page_missing_entry_kept");
        assert!(
            h.archived.is_none(),
            "reason: archive_page_missing_no_record"
        );
    }

    #[test]
    fn ymd_reads_the_date() {
        assert_eq!(ymd(0), "1970-01-01", "reason: ymd_epoch");
        assert_eq!(ymd(1_796_083_200), "2026-12-01", "reason: ymd_date");
        assert_eq!(ymd(1_709_164_800), "2024-02-29", "reason: ymd_leap");
    }
}
