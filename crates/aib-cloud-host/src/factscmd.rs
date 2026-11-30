// SPDX-License-Identifier: Apache-2.0
//! `aib-cloud-host site facts [--records dir] [--write <name>]` (DECISION-council-ez2scope
//! F24, 6770f 11-30): every site's WordPress and PHP versions, read inside its CT as the
//! site's user (`wp core version` without plugins or themes, `php -r 'echo PHP_VERSION;'`),
//! each bounded on the host (256 bytes, 20 seconds). One line a site, `ver <vmid> <wp>
//! <php>` ([`aib_cloud::facts`]: anything but a plain version is `unknown`); printed, or with
//! `--write` written whole (a file beside it, renamed over, 0644) for the customer gate,
//! which reads it by its time like `backup last`'s (older than 26 hours = `unknown`).
//!
//! Nothing is run inside a quarantined CT, nor one whose firewall file cannot be read: its
//! line is `unknown unknown`. Read-only. Exit 0 every version read, 3 any `unknown` (the
//! file is still written), and 3 with nothing written when the records cannot be read.

use std::fs;
use std::process::Command;
use std::time::Duration;

use aib_cloud::facts;
use aib_cloud::site::{spec_from_record, SiteSpec};
use serde_json::Value;

use crate::probe::run_capture_bounded;

const RECORDS: &str = "/var/lib/ez2-cloud/sites";
const FIREWALL_DIR: &str = "/etc/pve/firewall";

pub fn cmd(args: &[String]) -> Result<u8, String> {
    let mut records = RECORDS.to_owned();
    let mut write: Option<String> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--records" => records = it.next().ok_or("--records needs a dir")?.clone(),
            "--write" => write = Some(it.next().ok_or("--write needs a file name")?.clone()),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let Some(mut specs) = sites(&records) else {
        eprintln!("could not read the site records");
        return Ok(3);
    };
    specs.sort_by_key(|s| s.ct);
    let mut text = String::new();
    for spec in &specs {
        let fw = fs::read_to_string(format!("{FIREWALL_DIR}/{}.fw", spec.ct)).ok();
        let go = fw.is_some_and(|f| !aib_cloud::quarantine::is_quarantined(&f));
        let (wp, php) = if go {
            (read(&wp_argv(spec)), read(&php_argv(spec)))
        } else {
            (None, None)
        };
        text.push_str(&facts::line(spec.ct, wp.as_deref(), php.as_deref()));
    }
    match write {
        None => print!("{text}"),
        Some(name) => {
            let path = crate::backupcmd::state_path(&name)
                .ok_or("--write takes a plain file name (it goes in the state folder)")?;
            crate::backupcmd::write_whole(&path, &text).map_err(|e| format!("{path}: {e}"))?
        }
    }
    Ok(if text.contains(" unknown") { 3 } else { 0 })
}

/// Every site the records name. `None` when the folder or a record cannot be read: a list
/// that silently leaves a site out is not written.
fn sites(records: &str) -> Option<Vec<SiteSpec>> {
    let mut out = Vec::new();
    for e in fs::read_dir(records).ok()? {
        let path = e.ok()?.path();
        if path.extension().is_none_or(|x| x != "json") {
            continue;
        }
        let rec: Value = serde_json::from_str(&fs::read_to_string(&path).ok()?).ok()?;
        out.push(spec_from_record(&rec).ok()?);
    }
    Some(out)
}

fn read(argv: &[String]) -> Option<String> {
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..]).env("LC_ALL", "C");
    let (out, cut) = run_capture_bounded(&mut cmd, Duration::from_secs(20), 256).ok()?;
    (!cut).then_some(out)
}

fn strings(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| (*s).to_owned()).collect()
}

/// `wp core version` inside the CT, as the site's user, for the site's own path; no plugin
/// or theme is loaded.
pub fn wp_argv(spec: &SiteSpec) -> Vec<String> {
    let ct = spec.ct.to_string();
    let path = format!("--path=/var/www/{}", spec.code);
    strings(&[
        "pct",
        "exec",
        &ct,
        "--",
        "sudo",
        "-u",
        &spec.code,
        "--",
        "wp",
        &path,
        "--skip-plugins",
        "--skip-themes",
        "core",
        "version",
    ])
}

/// PHP's version inside the CT, as the site's user.
pub fn php_argv(spec: &SiteSpec) -> Vec<String> {
    let ct = spec.ct.to_string();
    strings(&[
        "pct",
        "exec",
        &ct,
        "--",
        "sudo",
        "-u",
        &spec.code,
        "--",
        "php",
        "-r",
        "echo PHP_VERSION;",
    ])
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn spec() -> SiteSpec {
        let rec: Value = serde_json::from_str(
            r#"{"site":"s-abc123","ct":112,"ip":"10.77.0.12","hosts":"shop.example.test"}"#,
        )
        .unwrap();
        spec_from_record(&rec).unwrap()
    }

    #[test]
    fn the_versions_are_read_as_the_site_s_user_in_its_own_ct() {
        let wp = wp_argv(&spec());
        assert_eq!(
            &wp[..8],
            ["pct", "exec", "112", "--", "sudo", "-u", "s-abc123", "--"]
        );
        assert!(
            wp.contains(&"--skip-plugins".to_owned())
                && wp.contains(&"--path=/var/www/s-abc123".to_owned())
        );
        let php = php_argv(&spec());
        assert_eq!(
            (&php[2], &php[6], php.last().unwrap().as_str()),
            (
                &"112".to_owned(),
                &"s-abc123".to_owned(),
                "echo PHP_VERSION;"
            )
        );
    }

    #[test]
    fn records_that_cannot_all_be_read_give_no_list() {
        let dir = std::env::temp_dir().join(format!("facts-recs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("a.json"),
            r#"{"site":"site2","ct":118,"ip":"10.77.0.18","hosts":"a.example.test"}"#,
        )
        .unwrap();
        let d = dir.to_str().unwrap();
        assert_eq!(sites(d).map(|v| v.len()), Some(1));
        std::fs::write(dir.join("b.json"), "{ broken").unwrap();
        assert!(sites(d).is_none(), "reason: facts_partial_list");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
