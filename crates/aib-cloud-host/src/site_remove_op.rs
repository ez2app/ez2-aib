// SPDX-License-Identifier: Apache-2.0
//! `site-op-run` for a signed `remove`: an archived site taken off the host for good
//! (Andy 12-02 02:09: removal only after an archive; 04:37: the delete button made real).
//!
//! The same steps, in the same order, as the two reviewed sign sheets that removed the
//! rehearsal sites on 12-02 (dnsrm + siterm r3): the paid licence given back at its vendor,
//! the site's marked DNS records taken off, the site's block taken off the entry, the
//! container and its disks destroyed, then the records. Everything the steps need is
//! checked first and must be there; a step that does not read back as done stops the run
//! there and leaves the rest for a person (`needs_recovery` with the step's word). Nothing
//! is retried and no step is skipped over.

use crate::gate::Ct;
use crate::site_operation_worker::Done;
use aib_cloud::sitecreate::Probe;
use serde_json::{json, Value};

/// What removing needs of the host. [`HostRemoveOp`] on the host; tests record.
pub trait RemoveOpHost {
    /// The host lock, the one site openings and archives take.
    fn lock(&mut self) -> Result<(), &'static str>;
    fn unlock(&mut self);
    /// The site record (`sites/<site>.json`).
    fn record(&mut self, site: &str) -> Result<Value, String>;
    /// The archive record of a container code; `Ok(None)`: none.
    fn archive_record(&mut self, code: &str) -> Result<Option<Value>, String>;
    /// `running`, `stopped`, … (`pct status`).
    fn ct_status(&mut self, ct: u32) -> Result<String, String>;
    /// The SEOPress vendor's word on its activation for `https://<domain>` (`valid`,
    /// `site_inactive`, …). `Err`: it could not be asked.
    fn seopress_word(&mut self, domain: &str) -> Result<String, String>;
    /// The SEOPress activation for `https://<domain>` given back at the vendor.
    fn seopress_give_back(&mut self, domain: &str) -> Result<(), String>;
    /// The DNS records carrying this site's mark taken off and none left (read back).
    fn dns_off(&mut self, record: &Value) -> Result<(), String>;
    /// The edge configuration.
    fn entry(&mut self) -> Result<String, String>;
    /// The edge configuration replaced, validated and reloaded; put back when it does not
    /// validate.
    fn write_entry(&mut self, text: &str) -> Result<(), String>;
    /// The backup schedules' text (`None`: could not be read).
    fn backup_schedule(&mut self) -> Option<String>;
    /// `pct destroy <ct> --purge 1 --destroy-unreferenced-disks 1`.
    fn destroy(&mut self, ct: u32) -> Result<(), String>;
    /// Whether container `ct` is gone from the host's list (`Err`: could not tell).
    fn ct_gone(&mut self, ct: u32) -> Result<bool, String>;
    /// The gate table's one line for this row taken out, under the tables' lock, read back.
    fn unlist(&mut self, gate_tenant: &str, row: &Ct) -> Result<(), String>;
    /// The firewall file, the export list's line, the record moved to the removed records,
    /// the archived marker and archive record and the site's admin files put aside.
    fn records_off(&mut self, row: &Ct, removed: &Value) -> Result<(), String>;
    /// The site's ssh keys taken away under the lock this holds ([`crate::sshkeycmd::drop_site`],
    /// P2a-0 r3 §H; done again after an archive: it finds nothing left to take).
    fn drop_ssh(&mut self, site: &str) -> Result<(), crate::sshkeycmd::DropBad>;
}

/// Whether a backup schedule line that names guests (`vmid …` in jobs.cfg, a `vzdump <ids>`
/// cron line) names container `ct`.
fn names_ct(schedule: &str, ct: u32) -> bool {
    let id = ct.to_string();
    schedule.lines().any(|l| {
        let t = l.trim_start();
        (t.starts_with("vmid") || (t.contains("vzdump") && !t.contains("--all")))
            && t.split(|c: char| !c.is_ascii_digit()).any(|w| w == id)
    })
}

/// The vendor's words that say this address holds no activation.
fn seopress_off(word: &str) -> bool {
    matches!(word, "site_inactive" | "inactive")
}

/// Carry the removal out under the host lock.
pub fn remove(
    host: &mut dyn RemoveOpHost,
    gate_tenant: &str,
    row: &Ct,
    op: &str,
    removed_at: &str,
) -> Done {
    if let Err(c) = host.lock() {
        return Done::Failed(c);
    }
    let done = remove_locked(host, gate_tenant, row, op, removed_at);
    host.unlock();
    done
}

fn remove_locked(
    host: &mut dyn RemoveOpHost,
    gate_tenant: &str,
    row: &Ct,
    op: &str,
    removed_at: &str,
) -> Done {
    // 1. everything must be there and agree; nothing is changed yet
    let Ok(rec) = host.record(&row.site) else {
        return Done::Failed("unavailable");
    };
    let Ok(spec) = aib_cloud::site::spec_from_record_strict(&rec) else {
        return Done::Failed("unavailable");
    };
    if spec.ct != row.vmid || spec.primary() != row.domain || spec.code != row.site {
        return Done::Failed("forbidden");
    }
    match host.archive_record(&row.code) {
        Ok(Some(a))
            if a["state"] == "archived"
                && a["code"] == row.code.as_str()
                && a["site"] == row.site.as_str()
                && a["ct"] == row.vmid => {}
        Ok(_) => return Done::Failed("not_archived"),
        Err(_) => return Done::Failed("unavailable"),
    }
    match host.ct_status(row.vmid) {
        Ok(s) if s.trim() == "stopped" => {}
        Ok(_) => return Done::Failed("not_archived"),
        Err(_) => return Done::Failed("unavailable"),
    }
    let Ok(entry) = host.entry() else {
        return Done::Failed("unavailable");
    };
    let new_entry = match aib_cloud::siteremove::unserve_probe(Some(&entry), &row.site, &row.domain)
    {
        Probe::Done => None,
        // only the suspension page is taken off; a block that serves the site is not an
        // archived site's and is left for a person
        Probe::NotDone => match aib_cloud::site::caddy_block_is_suspended(&entry, &row.site) {
            Ok(true) => match crate::siteremovecmd::entry_without(&entry, &row.site, &row.domain) {
                Ok(t) => Some(t),
                Err(_) => return Done::Failed("unavailable"),
            },
            Ok(false) => return Done::Failed("not_archived"),
            Err(_) => return Done::Failed("unavailable"),
        },
        Probe::Unknown => return Done::Failed("unavailable"),
    };
    let Some(schedule) = host.backup_schedule() else {
        return Done::Failed("unavailable");
    };
    // c2f0b L1: `--purge` takes the container out of any backup job that names it, and the
    // schedules are compared after the destroy: a job naming it is left for a person first
    if names_ct(&schedule, row.vmid) {
        return Done::Failed("unavailable");
    }
    // 2. the paid licence given back: until the vendor says it is off, nothing is taken down
    let given_back = match host.seopress_word(&row.domain) {
        Ok(w) if seopress_off(&w) => false,
        Ok(w) if w == "valid" => {
            let back = host.seopress_give_back(&row.domain).is_ok()
                && host
                    .seopress_word(&row.domain)
                    .is_ok_and(|w| seopress_off(&w));
            if !back {
                return Done::Failed("licences_not_given_back");
            }
            true
        }
        _ => return Done::Failed("licences_unknown"),
    };
    // 2b. the site's ssh keys while the container is still there (P2a-0 r1 §4, r3 §H): rolled
    // back is as it was; stuck is for a person
    if let Err(bad) = host.drop_ssh(&row.site) {
        eprintln!("remove {}: ssh keys: {}", row.site, bad.word());
        return match bad {
            crate::sshkeycmd::DropBad::RolledBack(_) => Done::Failed("unavailable"),
            crate::sshkeycmd::DropBad::Stuck(_) => Done::NeedsRecovery("remove_ssh"),
        };
    }
    // 3. DNS: from here on a stop leaves a part done, for a person
    if host.dns_off(&rec).is_err() {
        return Done::NeedsRecovery("remove_dns");
    }
    // 4. the entry
    if let Some(t) = new_entry {
        let off = host.write_entry(&t).is_ok()
            && host.entry().is_ok_and(|e| {
                aib_cloud::siteremove::unserve_probe(Some(&e), &row.site, &row.domain)
                    == Probe::Done
            });
        if !off {
            return Done::NeedsRecovery("remove_entry");
        }
    }
    // 5. the container and its disks; the backup schedules must be as they were
    let gone = host.destroy(row.vmid).is_ok()
        && host.ct_gone(row.vmid) == Ok(true)
        && host.backup_schedule().as_deref() == Some(schedule.as_str());
    if !gone {
        return Done::NeedsRecovery("remove_destroy");
    }
    // 6. the records
    let mut removed = rec;
    if let Some(o) = removed.as_object_mut() {
        o.insert("removed".into(), json!(removed_at));
        o.insert("removed_by_operation".into(), json!(op));
        o.insert("archive".into(), Value::Null);
        o.insert(
            "licences_given_back".into(),
            json!(if given_back { vec!["seopress"] } else { vec![] }),
        );
        o.insert("dns".into(), json!("removed_here"));
    } else {
        return Done::NeedsRecovery("remove_records");
    }
    if host.unlist(gate_tenant, row).is_err() || host.records_off(row, &removed).is_err() {
        return Done::NeedsRecovery("remove_records");
    }
    // f163c M2: only lines the page's status reader already takes (`action remove` says what)
    Done::Succeeded(vec![
        ("site_code", row.code.clone()),
        ("domain", row.domain.clone()),
    ])
}

// ------------------------------------------------------------------ the host

/// The host. Holds the host lock between `lock` and `unlock`.
#[derive(Default)]
pub struct HostRemoveOp {
    archive: crate::site_archive::HostArchive,
    stamp: String,
}

/// The container's host-information mask folder (`<ct>`), put aside like the sheets did.
const MASK_STATE: &str = "/var/lib/ez2-host-state/mask";

/// Where what is put aside of a removed site goes (root 0700; never read back by a program).
const ASIDE: &str = "/root/ez2-site-removed";

fn run(program: &str, args: &[&str], secs: u64) -> Result<String, String> {
    let mut c = crate::dns_check::host_command(program);
    c.args(args);
    crate::probe::run_capture(&mut c, std::time::Duration::from_secs(secs))
        .map_err(|e| format!("{program}: {e}"))
}

/// The SEOPress key from the package keys file: never in an argument, never printed.
fn seopress_key() -> Result<String, String> {
    let text = std::fs::read_to_string(crate::sitelive::KEYS)
        .map_err(|e| format!("{}: {}", crate::sitelive::KEYS, e.kind()))?;
    text.lines()
        .find_map(|l| l.strip_prefix("SEOPRESS_PRO_LICENSE_KEY="))
        .map(|v| v.trim().trim_matches(|c| c == '"' || c == '\'').to_owned())
        .filter(|k| !k.is_empty() && k.bytes().all(|b| b.is_ascii_alphanumeric()))
        .ok_or_else(|| "the SEOPress key is not set".into())
}

/// One EDD call for `https://<domain>`; the key goes in on standard input. The vendor's
/// `license` word, letters and `_` only.
fn edd(action: &str, domain: &str) -> Result<String, String> {
    use std::io::Write;
    if !aib_cloud::edge::valid_domain(domain) {
        return Err("not a domain".into());
    }
    let key = seopress_key()?;
    let url = format!("url=https://{domain}");
    // f163c / ebab8 06:19: root sends the licence key; the crate's one curl (full path, empty
    // environment), no curlrc, https only, no proxy
    let mut child = crate::dns_check::curl_cmd()
        .args([
            "--proto",
            "=https",
            "--noproxy",
            "*",
            "-sS",
            "-m",
            "20",
            "https://www.seopress.org/",
            "--data",
            &format!("edd_action={action}"),
            "--data",
            "item_id=113",
            "--data-urlencode",
            &url,
            "--data-urlencode",
            "license@-",
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("curl: {e}"))?;
    child
        .stdin
        .take()
        .ok_or("curl: no input")?
        .write_all(key.as_bytes())
        .map_err(|e| format!("curl: {e}"))?;
    let out = child.wait_with_output().map_err(|e| format!("curl: {e}"))?;
    if !out.status.success() {
        return Err("the vendor could not be asked".into());
    }
    let v: Value =
        serde_json::from_slice(&out.stdout).map_err(|_| "the vendor's answer is not JSON")?;
    let w: String = v["license"]
        .as_str()
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_lowercase() || *c == '_')
        .collect();
    if w.is_empty() {
        return Err("the vendor's answer has no licence word".into());
    }
    Ok(w)
}

/// Move `from` into the aside folder under `name` when it is there.
fn aside(from: &std::path::Path, stamp: &str, name: &str) -> Result<(), String> {
    use std::os::unix::fs::DirBuilderExt;
    let dir = std::path::Path::new(ASIDE).join(stamp);
    if !dir.is_dir() {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    match std::fs::symlink_metadata(from) {
        Ok(m) => match std::fs::rename(from, dir.join(name)) {
            Ok(()) => Ok(()),
            // another file system: a plain file is copied and then taken away
            Err(_) if m.is_file() => std::fs::copy(from, dir.join(name))
                .and_then(|_| std::fs::remove_file(from))
                .map_err(|e| format!("{}: {e}", from.display())),
            Err(e) => Err(format!("{}: {e}", from.display())),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{}: {e}", from.display())),
    }
}

impl RemoveOpHost for HostRemoveOp {
    fn drop_ssh(&mut self, site: &str) -> Result<(), crate::sshkeycmd::DropBad> {
        use crate::site_archive::ArchiveHost;
        self.archive.drop_ssh(site)
    }
    fn lock(&mut self) -> Result<(), &'static str> {
        use crate::site_archive::ArchiveHost;
        self.stamp = crate::opstore::op_id(crate::probe::unix_now(), [0; 4])
            .split('-')
            .next()
            .unwrap_or_default()
            .to_owned();
        self.archive.lock()
    }
    fn unlock(&mut self) {
        use crate::site_archive::ArchiveHost;
        self.archive.unlock();
    }
    fn record(&mut self, site: &str) -> Result<Value, String> {
        use crate::site_archive::ArchiveHost;
        self.archive.record(site)
    }
    fn archive_record(&mut self, code: &str) -> Result<Option<Value>, String> {
        use crate::site_archive::ArchiveHost;
        self.archive.archive_record(code)
    }
    fn ct_status(&mut self, ct: u32) -> Result<String, String> {
        use crate::site_archive::ArchiveHost;
        self.archive.ct_status(ct)
    }
    fn seopress_word(&mut self, domain: &str) -> Result<String, String> {
        edd("check_license", domain)
    }
    fn seopress_give_back(&mut self, domain: &str) -> Result<(), String> {
        edd("deactivate_license", domain).map(|_| ())
    }
    fn dns_off(&mut self, record: &Value) -> Result<(), String> {
        let spec =
            aib_cloud::site::spec_from_record_strict(record).map_err(|e| format!("{e:?}"))?;
        let names: Vec<&str> = spec.hosts.iter().map(String::as_str).collect();
        crate::cfdns::remove_marked(
            &mut crate::sitecreatecmd::HostRunner,
            &crate::sitecreatecmd::HostPaths::host(),
            &spec.code,
            spec.primary(),
            &names,
            record,
        )
    }
    fn entry(&mut self) -> Result<String, String> {
        use crate::site_archive::ArchiveHost;
        self.archive.entry()
    }
    fn write_entry(&mut self, text: &str) -> Result<(), String> {
        use crate::site_archive::ArchiveHost;
        self.archive.write_entry(text)
    }
    fn backup_schedule(&mut self) -> Option<String> {
        crate::siteremovecmd::schedule_text(
            &crate::siteremovecmd::BACKUP_SCHEDULES.map(std::path::Path::new),
        )
    }
    fn destroy(&mut self, ct: u32) -> Result<(), String> {
        let ct = ct.to_string();
        run(
            "pct",
            &[
                "destroy",
                &ct,
                "--purge",
                "1",
                "--destroy-unreferenced-disks",
                "1",
            ],
            600,
        )
        .map(|_| ())
    }
    fn ct_gone(&mut self, ct: u32) -> Result<bool, String> {
        let list = run("pct", &["list"], 30)?;
        let id = ct.to_string();
        if !list
            .lines()
            .next()
            .is_some_and(|l| l.trim_start().starts_with("VMID"))
        {
            return Err("pct list: not understood".into());
        }
        Ok(!list
            .lines()
            .skip(1)
            .any(|l| l.split_whitespace().next() == Some(id.as_str())))
    }
    fn unlist(&mut self, gate_tenant: &str, row: &Ct) -> Result<(), String> {
        crate::site_operation_worker::unpublish(
            std::path::Path::new(crate::site_operation_worker::TABLES),
            &std::path::Path::new(crate::site_operation_dispatch::RESULTS).join(".tables.lock"),
            crate::gate::TableRule {
                owner_uid: 0,
                read_policy: aib_cloud_host::site_operation_proof::read_host_policy,
            },
            gate_tenant,
            row,
        )
        .map_err(str::to_owned)
    }
    fn records_off(&mut self, row: &Ct, removed: &Value) -> Result<(), String> {
        use std::path::Path;
        // the removed record carries the removal's own keys, which the strict reading refuses
        let spec = aib_cloud::site::spec_from_record(removed).map_err(|e| format!("{e:?}"))?;
        let mut r = crate::siteremovecmd::HostRemover {
            spec,
            records: crate::sitecreatecmd::RECORDS.to_owned(),
            stamp: self.stamp.clone(),
        };
        use crate::siteremovecmd::RemoveHost;
        r.remove_firewall()?;
        let list = std::fs::read_to_string(crate::siteremovecmd::EXPORT_LIST)
            .map_err(|e| format!("{}: {e}", crate::siteremovecmd::EXPORT_LIST))?;
        let without = crate::siteremovecmd::export_list_without(&list, &row.site);
        if without != list {
            r.write_export_list(&without)?;
        }
        r.move_record(removed)?;
        let marks = Path::new(crate::site_operation_worker::TABLES)
            .parent()
            .ok_or("no tables folder")?
            .join(crate::gate::ARCHIVED_DIR);
        let stamp = format!("{}-{}", row.site, self.stamp);
        aside(&marks.join(&row.code), &stamp, "site-archived")?;
        aside(
            &Path::new(crate::site_archive::ARCHIVE_STATE).join(format!("{}.json", row.code)),
            &stamp,
            "site-archive.json",
        )?;
        aside(
            &Path::new(crate::sitecreatecmd::OPENED).join(format!("{}.json", row.site)),
            &stamp,
            "opened.json",
        )?;
        aside(
            &Path::new(MASK_STATE).join(row.vmid.to_string()),
            &stamp,
            "mask",
        )?;
        // the site's admin password files (`sites/<site>.admin.<name>`): deleted, as the sheets did
        let dir = Path::new("/etc/ez2-cloud/sites");
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n.starts_with(&format!("{}.", row.site)) {
                    std::fs::remove_file(e.path()).map_err(|er| format!("{n}: {er}"))?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SITE: &str = "s-aaaaaa";
    const CODE: &str = "abcdefgh";
    const DOMAIN: &str = "shop.example.test";

    fn row() -> Ct {
        Ct {
            code: CODE.into(),
            vmid: 115,
            site: SITE.into(),
            domain: DOMAIN.into(),
            mark: crate::gate::Mark::Live,
        }
    }

    fn record() -> Value {
        let spec = aib_cloud::site::SiteSpec {
            code: SITE.into(),
            ct: 115,
            ip_last: 15,
            hosts: vec![DOMAIN.into()],
            wp: true,
            locale: "zh_TW".into(),
            limits: aib_cloud::site::Limits::START,
            fw_group: "ez2-site-v2".into(),
            ssh_port: None,
            hop: false,
        };
        let mut r = aib_cloud::site::record(&spec, "2026-11-10T01:00:00Z");
        r["tenant_id"] = Value::from("t-zz9zz9");
        r
    }

    fn served_entry() -> String {
        format!(
            "{{\n\temail x@example.test\n}}\n\n# site:{SITE}\n{DOMAIN} {{\n\timport ez2_whitelabel\n\treverse_proxy 10.77.0.15:80\n}}\n\n# site:s-bbbbbb\nother.example.test {{\n\treverse_proxy 10.77.0.16:80\n}}\n"
        )
    }

    fn empty_entry() -> String {
        "{\n\temail x@example.test\n}\n\n# site:s-bbbbbb\nother.example.test {\n\treverse_proxy 10.77.0.16:80\n}\n".into()
    }

    struct Fake {
        calls: Vec<String>,
        record: Option<Value>,
        archive: Option<Value>,
        status: String,
        entry: String,
        seopress: Vec<Result<String, String>>,
        give_back_ok: bool,
        dns_ok: bool,
        destroy_ok: bool,
        gone: Result<bool, String>,
        schedule_after: Option<String>,
        destroyed: bool,
        unlist_ok: bool,
        named: bool,
        drop: Option<crate::sshkeycmd::DropBad>,
    }

    impl Default for Fake {
        fn default() -> Self {
            Fake {
                calls: vec![],
                record: Some(record()),
                archive: Some(json!({"state": "archived", "code": CODE, "site": SITE, "ct": 115})),
                status: "stopped".into(),
                entry: empty_entry(),
                seopress: vec![Ok("valid".into()), Ok("site_inactive".into())],
                give_back_ok: true,
                dns_ok: true,
                destroy_ok: true,
                gone: Ok(true),
                schedule_after: None,
                destroyed: false,
                unlist_ok: true,
                named: false,
                drop: None,
            }
        }
    }

    impl RemoveOpHost for Fake {
        fn lock(&mut self) -> Result<(), &'static str> {
            self.calls.push("lock".into());
            Ok(())
        }
        fn unlock(&mut self) {
            self.calls.push("unlock".into());
        }
        fn record(&mut self, _: &str) -> Result<Value, String> {
            self.record.clone().ok_or_else(|| "none".into())
        }
        fn archive_record(&mut self, _: &str) -> Result<Option<Value>, String> {
            Ok(self.archive.clone())
        }
        fn ct_status(&mut self, _: u32) -> Result<String, String> {
            Ok(self.status.clone())
        }
        fn seopress_word(&mut self, _: &str) -> Result<String, String> {
            self.calls.push("seopress_word".into());
            if self.seopress.is_empty() {
                return Err("no more".into());
            }
            self.seopress.remove(0)
        }
        fn seopress_give_back(&mut self, _: &str) -> Result<(), String> {
            self.calls.push("seopress_give_back".into());
            if self.give_back_ok {
                Ok(())
            } else {
                Err("x".into())
            }
        }
        fn drop_ssh(&mut self, site: &str) -> Result<(), crate::sshkeycmd::DropBad> {
            self.calls.push(format!("drop_ssh {site}"));
            self.drop.clone().map_or(Ok(()), Err)
        }
        fn dns_off(&mut self, _: &Value) -> Result<(), String> {
            self.calls.push("dns_off".into());
            if self.dns_ok {
                Ok(())
            } else {
                Err("x".into())
            }
        }
        fn entry(&mut self) -> Result<String, String> {
            Ok(self.entry.clone())
        }
        fn write_entry(&mut self, t: &str) -> Result<(), String> {
            self.calls.push("write_entry".into());
            self.entry = t.to_owned();
            Ok(())
        }
        fn backup_schedule(&mut self) -> Option<String> {
            if self.destroyed {
                if let Some(s) = &self.schedule_after {
                    return Some(s.clone());
                }
            }
            if self.named {
                return Some("vzdump: backup-1\n\tvmid 115\n".into());
            }
            Some("0 3 * * * vzdump --all\n".into())
        }
        fn destroy(&mut self, _: u32) -> Result<(), String> {
            self.calls.push("destroy".into());
            self.destroyed = true;
            if self.destroy_ok {
                Ok(())
            } else {
                Err("x".into())
            }
        }
        fn ct_gone(&mut self, _: u32) -> Result<bool, String> {
            self.gone.clone()
        }
        fn unlist(&mut self, g: &str, r: &Ct) -> Result<(), String> {
            self.calls.push(format!("unlist {g} {}", r.code));
            if self.unlist_ok {
                Ok(())
            } else {
                Err("x".into())
            }
        }
        fn records_off(&mut self, r: &Ct, removed: &Value) -> Result<(), String> {
            self.calls.push(format!(
                "records_off {} removed={} op={} lic={}",
                r.code,
                removed["removed"],
                removed["removed_by_operation"],
                removed["licences_given_back"]
            ));
            Ok(())
        }
    }

    fn go(f: &mut Fake) -> Done {
        remove(f, "acmetrade", &row(), "OP1", "2026-12-02T00:00:00Z")
    }

    #[test]
    fn the_ssh_keys_go_before_dns_and_a_stop_there_leaves_the_container() {
        for (bad, want) in [
            (
                crate::sshkeycmd::DropBad::RolledBack("hop_failed"),
                Done::Failed("unavailable"),
            ),
            (
                crate::sshkeycmd::DropBad::Stuck("disconnect_failed"),
                Done::NeedsRecovery("remove_ssh"),
            ),
        ] {
            let mut f = Fake {
                drop: Some(bad),
                ..Fake::default()
            };
            assert_eq!(go(&mut f), want, "reason: remove_drop_stops");
            assert!(
                !f.calls.iter().any(|c| c == "dns_off" || c == "destroy"),
                "reason: remove_drop_before_dns {:?}",
                f.calls
            );
            assert_eq!(f.calls.last().map(String::as_str), Some("unlock"));
        }
    }

    #[test]
    fn an_archived_site_is_removed_in_the_sheets_order() {
        let mut f = Fake::default();
        let done = go(&mut f);
        assert_eq!(
            done,
            Done::Succeeded(vec![("site_code", CODE.into()), ("domain", DOMAIN.into()),]),
            "reason: remove_ok"
        );
        assert_eq!(
            f.calls,
            vec![
                "lock",
                "seopress_word",
                "seopress_give_back",
                "seopress_word",
                "drop_ssh s-aaaaaa",
                "dns_off",
                "destroy",
                "unlist acmetrade abcdefgh",
                "records_off abcdefgh removed=\"2026-12-02T00:00:00Z\" op=\"OP1\" lic=[\"seopress\"]",
                "unlock",
            ],
            "reason: remove_order"
        );
    }

    #[test]
    fn the_suspension_block_is_taken_off_and_read_back() {
        let mut f = Fake {
            entry: aib_cloud::site::caddy_swap_block(
                &served_entry(),
                SITE,
                &aib_cloud::site::caddy_block_suspended(
                    &aib_cloud::site::spec_from_record_strict(&record()).unwrap(),
                    "/srv/errors/suspended.html",
                ),
            )
            .unwrap_or_else(|_| served_entry()),
            ..Fake::default()
        };
        if aib_cloud::site::caddy_block_is_suspended(&f.entry, SITE) != Ok(true) {
            // the fixture must be a suspended block, or this test proves nothing
            panic!("reason: fixture_not_suspended");
        }
        let done = go(&mut f);
        assert!(
            matches!(done, Done::Succeeded(_)),
            "reason: remove_suspended_ok {done:?}"
        );
        assert!(
            f.calls.contains(&"write_entry".to_owned()),
            "reason: remove_entry_written"
        );
        assert!(
            !f.entry.contains(&format!("# site:{SITE}")),
            "reason: remove_entry_gone"
        );
        assert!(
            f.entry.contains("# site:s-bbbbbb"),
            "reason: remove_entry_others_kept"
        );
    }

    /// Refused before anything is touched: no licence call, no DNS, nothing destroyed.
    fn refused_untouched(f: &mut Fake, code: &'static str) {
        let done = go(f);
        assert_eq!(done, Done::Failed(code), "reason: remove_refused_{code}");
        assert!(
            f.calls
                .iter()
                .all(|c| c == "lock" || c == "unlock" || c == "seopress_word"),
            "reason: remove_refused_{code}_untouched {:?}",
            f.calls
        );
        assert_eq!(
            f.calls.last().map(String::as_str),
            Some("unlock"),
            "reason: remove_unlocks"
        );
    }

    #[test]
    fn a_running_site_is_refused() {
        refused_untouched(
            &mut Fake {
                status: "running".into(),
                ..Fake::default()
            },
            "not_archived",
        );
    }

    #[test]
    fn no_archive_record_is_refused() {
        refused_untouched(
            &mut Fake {
                archive: None,
                ..Fake::default()
            },
            "not_archived",
        );
    }

    #[test]
    fn an_archive_record_not_finished_is_refused() {
        refused_untouched(
            &mut Fake {
                archive: Some(json!({"state": "archiving", "code": CODE, "site": SITE, "ct": 115})),
                ..Fake::default()
            },
            "not_archived",
        );
    }

    #[test]
    fn an_archive_record_of_another_container_is_refused() {
        refused_untouched(
            &mut Fake {
                archive: Some(json!({"state": "archived", "code": CODE, "site": SITE, "ct": 116})),
                ..Fake::default()
            },
            "not_archived",
        );
    }

    #[test]
    fn a_record_of_another_site_is_refused() {
        let mut r = record();
        r["ct"] = json!(116);
        refused_untouched(
            &mut Fake {
                record: Some(r),
                ..Fake::default()
            },
            "forbidden",
        );
    }

    #[test]
    fn a_block_still_serving_the_site_is_refused() {
        refused_untouched(
            &mut Fake {
                entry: served_entry(),
                ..Fake::default()
            },
            "not_archived",
        );
    }

    #[test]
    fn a_licence_the_vendor_cannot_be_asked_about_stops_before_anything() {
        refused_untouched(
            &mut Fake {
                seopress: vec![Err("x".into())],
                ..Fake::default()
            },
            "licences_unknown",
        );
        refused_untouched(
            &mut Fake {
                seopress: vec![Ok("expired".into())],
                ..Fake::default()
            },
            "licences_unknown",
        );
    }

    #[test]
    fn a_licence_not_given_back_stops_before_dns_and_destroy() {
        let mut f = Fake {
            seopress: vec![Ok("valid".into()), Ok("valid".into())],
            ..Fake::default()
        };
        assert_eq!(
            go(&mut f),
            Done::Failed("licences_not_given_back"),
            "reason: remove_lic_stop"
        );
        assert!(
            !f.calls.iter().any(|c| c == "dns_off" || c == "destroy"),
            "reason: remove_lic_stop_untouched {:?}",
            f.calls
        );
    }

    #[test]
    fn nothing_to_give_back_carries_on() {
        let mut f = Fake {
            seopress: vec![Ok("site_inactive".into())],
            ..Fake::default()
        };
        assert!(
            matches!(go(&mut f), Done::Succeeded(_)),
            "reason: remove_no_lic_ok"
        );
        assert!(
            !f.calls.iter().any(|c| c == "seopress_give_back"),
            "reason: remove_no_lic_no_call"
        );
        assert!(
            f.calls.iter().any(|c| c.ends_with("lic=[]")),
            "reason: remove_no_lic_record"
        );
    }

    #[test]
    fn a_dns_step_that_fails_stops_before_destroy() {
        let mut f = Fake {
            dns_ok: false,
            ..Fake::default()
        };
        assert_eq!(
            go(&mut f),
            Done::NeedsRecovery("remove_dns"),
            "reason: remove_dns_stop"
        );
        assert!(
            !f.calls.iter().any(|c| c == "destroy"),
            "reason: remove_dns_stop_no_destroy"
        );
    }

    #[test]
    fn a_destroy_not_read_back_stops_before_the_records() {
        for f in [
            Fake {
                destroy_ok: false,
                ..Fake::default()
            },
            Fake {
                gone: Ok(false),
                ..Fake::default()
            },
            Fake {
                gone: Err("x".into()),
                ..Fake::default()
            },
            Fake {
                schedule_after: Some("changed\n".into()),
                ..Fake::default()
            },
        ] {
            let mut f = f;
            assert_eq!(
                go(&mut f),
                Done::NeedsRecovery("remove_destroy"),
                "reason: remove_destroy_stop"
            );
            assert!(
                !f.calls
                    .iter()
                    .any(|c| c.starts_with("unlist") || c.starts_with("records_off")),
                "reason: remove_destroy_stop_no_records {:?}",
                f.calls
            );
        }
    }

    #[test]
    fn a_backup_job_naming_the_container_is_left_for_a_person_before_anything() {
        assert!(
            names_ct("vzdump: backup-1\n\tvmid 101,115,120\n", 115),
            "reason: names_ct_jobs"
        );
        assert!(
            names_ct("0 3 * * * root vzdump 115 --quiet 1\n", 115),
            "reason: names_ct_cron"
        );
        assert!(
            !names_ct("0 3 * * * root vzdump --all 1 --quiet 1\n", 115),
            "reason: names_ct_all"
        );
        assert!(
            !names_ct("\tvmid 1150,2115\n", 115),
            "reason: names_ct_exact"
        );
        refused_untouched(
            &mut Fake {
                named: true,
                ..Fake::default()
            },
            "unavailable",
        );
    }

    #[test]
    fn a_table_line_not_taken_out_is_left_for_a_person() {
        let mut f = Fake {
            unlist_ok: false,
            ..Fake::default()
        };
        assert_eq!(
            go(&mut f),
            Done::NeedsRecovery("remove_records"),
            "reason: remove_unlist_stop"
        );
    }
}
