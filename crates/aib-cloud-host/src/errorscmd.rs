// SPDX-License-Identifier: Apache-2.0
//! `aib-cloud-host site errors <code> [--records dir]` — a site's error logs as a summary a
//! customer may see (DECISION-council-ez2scope F4a; the rules are [`aib_cloud::errsum`]).
//!
//! * **Read only, bounded, inside the CT.** WordPress's `debug.log` as the site's user and
//!   PHP-FPM's journal, both the way `customer logs` reads them
//!   ([`aib_cloud::svc::logs_argv`]); the web server's own error log at a path of ours
//!   ([`NGINX_LOG`]). Each read is cut on the host at [`svc::log_bytes_max`] and 30
//!   seconds. Nothing is written anywhere.
//! * **No line leaves.** Every line read is handed to the summary and dropped; only rows
//!   (`err <kind> <source> <slug|-> <count_24h> <last_at>`) are printed, plus one
//!   `unread <wp|php|nginx>` for a source that could not be read.
//! * **The slug keeps out** the host's words (its names and its own list, as `customer
//!   logs` hides them), and every CT number, site code and customer id in the site
//!   records: a plugin folder named after any of them is sent empty.
//! * Nothing is run inside a quarantined CT, and nothing is answered when what to keep
//!   out could not be read: `provider_check` / `could not read …`, exit 3.
//!
//! 〔沒驗:主機上站容器裡 nginx 的錯誤檔是不是 [`NGINX_LOG`]、PHP 錯誤進 journal 還是另一個檔;
//! 批 2 的單在 DRY 段先在一個站量,不對就改這個常數,不改形狀。〕

use std::fs;
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use aib_cloud::errsum::{self, Summary};
use aib_cloud::svc::{self, LogSource};
use serde_json::Value;

use crate::probe::run_capture_bounded;
use crate::quarantinecmd::load_spec;

const RECORDS: &str = "/var/lib/ez2-cloud/sites";
const FIREWALL_DIR: &str = "/etc/pve/firewall";
/// The web server's error log inside a site's CT. Ours, never the site's.
pub const NGINX_LOG: &str = "/var/log/nginx/error.log";
/// Lines read from each source.
const LINES: u32 = 2000;
/// The look-back asked of the journal, in minutes (the summary counts the last day).
const MINUTES: u32 = 24 * 60;

pub fn cmd(args: &[String]) -> Result<u8, String> {
    let mut code: Option<&str> = None;
    let mut records = RECORDS.to_owned();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--records" => records = it.next().ok_or("--records needs a dir")?.clone(),
            c if code.is_none() && !c.starts_with('-') => code = Some(c),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let code = code.ok_or("site errors needs <code>")?;
    let spec = match load_spec(code, &records) {
        Ok(s) => s,
        Err(_) => {
            eprintln!("could not read the site record");
            return Ok(3);
        }
    };
    let fw = fs::read_to_string(format!("{FIREWALL_DIR}/{}.fw", spec.ct)).ok();
    match fw {
        Some(fw) if !aib_cloud::quarantine::is_quarantined(&fw) => {}
        _ => {
            eprintln!("provider_check");
            return Ok(3);
        }
    }
    let Some(hide) = crate::customercmd::read_host_hide(spec.ct) else {
        eprintln!("could not read what to keep out");
        return Ok(3);
    };
    let Some(mut forbidden) = record_words(&records) else {
        eprintln!("could not read what to keep out");
        return Ok(3);
    };
    forbidden.extend(hide.words().iter().cloned());
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs();
    let mut summary = Summary::new(now, forbidden);
    let mut unread: Vec<&str> = Vec::new();
    for (name, argv) in sources(&spec) {
        let read = argv.and_then(|argv| {
            let mut cmd = Command::new(&argv[0]);
            cmd.args(&argv[1..]).env("LC_ALL", "C");
            run_capture_bounded(&mut cmd, Duration::from_secs(30), svc::log_bytes_max(LINES)).ok()
        });
        match read {
            Some((out, _cut)) => out.lines().for_each(|l| summary.add(l)),
            None => unread.push(name),
        }
    }
    for line in rows(&summary, &unread) {
        println!("{line}");
    }
    Ok(0)
}

/// The sources read, each with its command (`None`: the command could not be made).
fn sources(spec: &aib_cloud::site::SiteSpec) -> Vec<(&'static str, Option<Vec<String>>)> {
    let ct = spec.ct.to_string();
    let lines = LINES.to_string();
    vec![
        (
            "wp",
            svc::logs_argv(spec, LogSource::Wp, LINES, MINUTES).ok(),
        ),
        (
            "php",
            svc::logs_argv(spec, LogSource::Php, LINES, MINUTES).ok(),
        ),
        (
            "nginx",
            Some(
                [
                    "pct", "exec", &ct, "--", "tail", "-n", &lines, "--", NGINX_LOG,
                ]
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
            ),
        ),
    ]
}

/// What is printed: the rows, then one `unread <source>` a source not read.
pub fn rows(summary: &Summary, unread: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = summary.rows().iter().map(errsum::render).collect();
    out.extend(unread.iter().map(|s| format!("unread {s}")));
    out
}

/// Every site code, CT number and customer id the records name: words no slug may hold.
/// `None` when the folder or a record could not be read (then what to keep out is not
/// known, and nothing is answered).
pub fn record_words(records: &str) -> Option<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for e in fs::read_dir(records).ok()? {
        let path = e.ok()?.path();
        if path.extension().is_none_or(|x| x != "json") {
            continue;
        }
        let rec: Value = serde_json::from_str(&fs::read_to_string(&path).ok()?).ok()?;
        out.extend(words_of(&rec));
    }
    Some(out)
}

fn words_of(rec: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for k in ["site", "tenant_id"] {
        if let Some(v) = rec.get(k).and_then(Value::as_str) {
            out.push(v.to_owned());
        }
    }
    if let Some(ct) = rec.get("ct").and_then(Value::as_u64) {
        out.push(ct.to_string());
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn a_record_gives_its_code_ct_and_customer_as_words_to_keep_out() {
        let rec: Value = serde_json::from_str(
            r#"{"site":"s-abc123","ct":112,"tenant_id":"acme","hosts":"shop.example.test"}"#,
        )
        .unwrap();
        assert_eq!(words_of(&rec), vec!["s-abc123", "acme", "112"]);
    }

    #[test]
    fn a_records_folder_that_cannot_be_read_gives_no_words_at_all() {
        let dir = std::env::temp_dir().join(format!("errsum-recs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.json"), r#"{"site":"site2","ct":118}"#).unwrap();
        std::fs::write(dir.join("note.txt"), "not a record").unwrap();
        let d = dir.to_str().unwrap();
        assert_eq!(
            record_words(d),
            Some(vec!["site2".to_owned(), "118".to_owned()])
        );
        std::fs::write(dir.join("b.json"), "{ broken").unwrap();
        assert_eq!(record_words(d), None);
        assert_eq!(record_words(&format!("{d}/missing")), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_is_printed_is_rows_and_unread_sources_only() {
        let mut s = Summary::new(1_796_040_000, vec!["node7".to_owned()]);
        s.add("[30-Nov-2026 11:00:00 UTC] PHP Fatal error: on node7 in /var/www/s-abc123/wp-content/plugins/foo/x.php");
        let out = rows(&s, &["nginx"]);
        assert_eq!(
            out,
            vec![
                "err fatal plugin foo 1 1796036400".to_owned(),
                "unread nginx".to_owned()
            ]
        );
        assert!(out
            .iter()
            .all(|l| !l.contains("node7") && !l.contains("/var")));
    }

    #[test]
    fn the_sources_are_ours_and_bounded() {
        let rec: Value = serde_json::from_str(
            r#"{"site":"s-abc123","ct":112,"ip":"10.77.0.12","hosts":"shop.example.test"}"#,
        )
        .unwrap();
        let spec = aib_cloud::site::spec_from_record(&rec).unwrap();
        let s = sources(&spec);
        assert_eq!(
            s.iter().map(|(n, _)| *n).collect::<Vec<_>>(),
            ["wp", "php", "nginx"]
        );
        assert!(s
            .iter()
            .all(|(_, a)| a.as_ref().is_some_and(|a| a[0] == "pct" && a[2] == "112")));
        let wp = s[0].1.as_ref().unwrap();
        assert!(wp.contains(&"sudo".to_owned()) && wp.contains(&"s-abc123".to_owned()));
        assert_eq!(
            s[2].1.as_ref().unwrap().last().map(String::as_str),
            Some(NGINX_LOG)
        );
    }
}
