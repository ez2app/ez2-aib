// SPDX-License-Identifier: Apache-2.0
//! `entry site <code> info` (DESIGN-site-info-final-18992 and its r2): a site's own container read
//! into [`aib_cloud::siteinfo::Info`], every field by itself, and written anew as JSON.
//!
//! * Each cell is one command in the site's container as the site's own user, its words given one
//!   by one (no shell), at most [`CELL`] and [`SMALL`] bytes, all of them within [`WHOLE`]. A cell
//!   that fails, is cut or does not read is `unread`: no reason, no text, no second way.
//! * **Our commands write nothing.** `wp plugin list` loads the customer's own WordPress
//!   (`wp-config.php`, must-use plugins, drop-ins): what that code does is theirs.
//! * The plugin list is asked with `--skip-update-check`. A `wp` that does not know the flag fails
//!   and the list is `unread`; there is no call without it (afb95 r1 M1).
//! * From the host only two rulers are read, never an answer: the site's record, and the size of
//!   the container's own disk (`pct config`). Its storage and volume names go nowhere.
//! * One reading of a site at a time (`flock`, let go when the process ends), so asking twice does
//!   not load the site twice.
//!
//! A quarantined site, or one whose firewall file does not read, is not gone into: `unavailable`.
//! Linux host only; nothing here is for Windows.

use std::fs::{File, OpenOptions};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use aib_cloud::site::{self, SiteSpec};
use aib_cloud::siteinfo::{self as si, Info};
use aib_cloud::svc::HostHide;
use serde_json::Value;

use crate::probe::{capture_bounded, Says};

/// One cell's time, and that of them all.
const CELL: Duration = Duration::from_secs(10);
const WHOLE: Duration = Duration::from_secs(60);
/// The bytes of a cell, and of the plugin list.
const SMALL: usize = 4 * 1024;
const LIST: usize = 256 * 1024;

/// One command run, its output (or its standard error): `None` when it failed, was cut or had no
/// time left.
trait Cells {
    fn say(&mut self, argv: &[String], says: Says, most: usize) -> Option<String>;
}

/// On this host, until `end`.
struct Host {
    end: Instant,
}

impl Cells for Host {
    fn say(&mut self, argv: &[String], says: Says, most: usize) -> Option<String> {
        let time = self.end.saturating_duration_since(Instant::now()).min(CELL);
        if time.is_zero() {
            return None;
        }
        let (first, rest) = argv.split_first()?;
        let mut cmd = Command::new(first);
        cmd.args(rest).env("LC_ALL", "C");
        let (text, cut) = capture_bounded(&mut cmd, time, most, says).ok()?;
        (!cut).then_some(text)
    }
}

/// The record's own numbers: only what is written there (the spec fills a missing one with a
/// default, and a default is no ruler).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Rulers {
    cpulimit_x100: Option<u32>,
    memory_mb: Option<u32>,
    disk_gb: Option<u32>,
}

fn rulers(rec: &Value) -> Rulers {
    let num = |v: &Value| v.as_u64().and_then(|n| u32::try_from(n).ok());
    Rulers {
        cpulimit_x100: num(&rec["limits"]["cpulimit_x100"]),
        memory_mb: num(&rec["limits"]["memory_mb"]),
        // there but no number: no disk is of that size
        disk_gb: match &rec["disk_gb"] {
            Value::Null => None,
            v => Some(num(v).unwrap_or(0)),
        },
    }
}

/// `words` in the site's container as the site's user.
fn inside(spec: &SiteSpec, words: &[&str]) -> Vec<String> {
    let ct = spec.ct.to_string();
    ["pct", "exec", &ct, "--", "sudo", "-u", &spec.code, "--"]
        .iter()
        .chain(words)
        .map(|w| (*w).to_owned())
        .collect()
}

/// The plugin list of the site, `path` its `--path=`.
fn plugins_words(path: &str) -> [&str; 10] {
    [
        "wp",
        path,
        "--skip-plugins",
        "--skip-themes",
        "--skip-packages",
        "plugin",
        "list",
        "--skip-update-check",
        "--fields=name,status,version",
        "--format=json",
    ]
}

/// The size of the container's own disk in GiB.
fn own_disk_gb(spec: &SiteSpec, cells: &mut dyn Cells) -> Option<u32> {
    let argv = ["pct", "config", &spec.ct.to_string()].map(str::to_owned);
    disk_of_config(&cells.say(&argv, Says::Output, SMALL)?, spec.ct)
}

/// The size in GiB `pct config` (`shown`) gives the disk of container `ct`. Another container's
/// disk, or more than one, is none.
pub fn disk_of_config(shown: &str, ct: u32) -> Option<u32> {
    let rows = site::parse_pct_config(shown).ok()?;
    let mut all = rows.iter().filter(|(k, _)| k == "rootfs");
    let (_, value) = all.next()?;
    let own = all.next().is_none() && site::rootfs_is_own(value, ct);
    let gb = own.then(|| aib_cloud::usage::rootfs_gb(value)).flatten();
    gb.filter(|g| (1..=1024).contains(g))
}

/// The field of a record that names its container's disk, in GiB. Written for a site opened from
/// 12-12 on; a record from before is left as it is.
const DISK: &str = "disk_gb";

/// Opening a site, its settings just read back: the disk its container really has goes into the
/// opening's record. One that does not read leaves no field, and stops no opening.
pub fn note_disk(shown: &str, ct: u32, opening: &mut Value) {
    if let Some(gb) = disk_of_config(shown, ct) {
        opening[DISK] = serde_json::json!(gb);
    }
}

/// From the opening's record into the new site's.
pub fn carry_disk(opening: &Value, record: &mut Value) {
    if let Some(gb) = opening.get(DISK).and_then(Value::as_u64) {
        record[DISK] = serde_json::json!(gb);
    }
}

/// Every cell. `hide`: `None` when the host's own list of words does not read, and then no plugin
/// is asked for.
fn read(spec: &SiteSpec, rule: Rulers, hide: Option<&HostHide>, cells: &mut dyn Cells) -> Info {
    let mut ask =
        |words: &[&str], says: Says, most: usize| cells.say(&inside(spec, words), says, most);
    let mut small = |words: &[&str]| ask(words, Says::Output, SMALL);
    let cpu = small(&["cat", "/sys/fs/cgroup/cpu.max"]);
    let mem = small(&["cat", "/proc/meminfo"]);
    let (total, free) = mem
        .as_deref()
        .map_or((None, None), crate::hostread::meminfo);
    let stat = small(&["stat", "-f", "-c", "%S %b %f", "/"]);
    let os = small(&["cat", "/etc/os-release"]);
    let php = small(&["php", "-r", "echo PHP_VERSION;"]);
    let db = small(&["mariadbd", "--version"]).or_else(|| small(&["mysqld", "--version"]));
    let path = format!("--path=/var/www/{}", spec.code);
    let wordpress = spec
        .wp
        .then(|| {
            small(&[
                "wp",
                &path,
                "--skip-plugins",
                "--skip-themes",
                "core",
                "version",
            ])
        })
        .flatten();
    let nginx = ask(&["nginx", "-v"], Says::Error, SMALL);
    let hide = hide.filter(|_| spec.wp);
    let plugins = hide.and_then(|h| {
        let text = ask(&plugins_words(&path), Says::Output, LIST)?;
        si::plugins(&text, h)
    });
    // only when there is a disk to hold against it
    let size = stat.as_ref().and_then(|_| own_disk_gb(spec, cells));
    Info {
        cpu_quota: si::cpu(
            cpu.as_deref().and_then(crate::gate::parse_cpu_max),
            rule.cpulimit_x100,
        ),
        cpu_plan: si::cpu_plan(rule.cpulimit_x100),
        memory: si::memory(total, free, rule.memory_mb),
        disk: si::disk(stat.as_deref(), size, rule.disk_gb),
        os: os.as_deref().and_then(si::os),
        php: php.as_deref().and_then(si::plain),
        nginx: nginx.as_deref().and_then(si::nginx),
        db: db.as_deref().and_then(si::db),
        wordpress: wordpress.as_deref().and_then(si::plain),
        plugins,
    }
}

/// The one reading of `site` at a time, let go when dropped.
struct Turn {
    _file: File,
}

impl Turn {
    /// `Ok(None)`: another one is under way. `dir`: root's, no site reaches it.
    fn take(dir: &Path, site: &str) -> std::io::Result<Option<Turn>> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(nix::libc::O_NOFOLLOW)
            .open(dir.join(format!("site-info-{site}.lock")))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Turn { _file: file })),
            Err(std::fs::TryLockError::WouldBlock) => Ok(None),
            Err(std::fs::TryLockError::Error(e)) => Err(e),
        }
    }
}

fn said(info: &Info) -> (String, u8) {
    (format!("{}\n{}\n", si::INFO_OK, info.to_json()), 0)
}

/// The site's record and spec: the record's own site, or none.
fn recorded(site: &str, records: &Path) -> Option<(SiteSpec, Rulers)> {
    if !site::valid_code(site) {
        return None;
    }
    let text = std::fs::read_to_string(records.join(format!("{site}.json"))).ok()?;
    let rec: Value = serde_json::from_str(&text).ok()?;
    let spec = site::spec_from_record(&rec).ok()?;
    (spec.code == site).then(|| (spec, rulers(&rec)))
}

/// What is read where: the host's own, or a test's.
struct Places<'a> {
    records: &'a Path,
    locks: &'a Path,
    may_enter: &'a dyn Fn(u32) -> bool,
    hide: &'a dyn Fn(u32) -> Option<HostHide>,
}

fn answer_at(site: &str, at: &Places, cells: &mut dyn Cells) -> (String, u8) {
    let no = || ("unavailable\n".to_owned(), 3);
    let Some((spec, rule)) = recorded(site, at.records) else {
        return no();
    };
    if !(at.may_enter)(spec.ct) {
        return no();
    }
    match Turn::take(at.locks, site) {
        Ok(Some(_turn)) => said(&read(&spec, rule, (at.hide)(spec.ct).as_ref(), cells)),
        Ok(None) => (format!("{}\n", si::INFO_BUSY), 3),
        Err(_) => no(),
    }
}

/// The answer for `site` (the host's code of it), and its exit code.
pub fn answer(site: &str) -> (String, u8) {
    let at = Places {
        records: Path::new(crate::sitecreatecmd::RECORDS),
        locks: Path::new(crate::backupcmd::STATE_DIR),
        may_enter: &crate::customercmd::may_enter,
        hide: &crate::customercmd::read_host_hide,
    };
    let end = Instant::now() + WHOLE;
    answer_at(site, &at, &mut Host { end })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Each command by the words after the user, and what it says.
    #[derive(Default)]
    struct Stand {
        says: Vec<(&'static str, Option<String>)>,
        asked: Vec<(Vec<String>, Says)>,
    }

    impl Cells for Stand {
        fn say(&mut self, argv: &[String], says: Says, most: usize) -> Option<String> {
            self.asked.push((argv.to_vec(), says));
            let line = argv.join(" ");
            let (_, text) = self.says.iter().find(|(w, _)| line.contains(w))?;
            text.clone().filter(|t| t.len() <= most)
        }
    }

    const PCT: &str = "arch: amd64\ncores: 2\nrootfs: local-lvm:vm-112-disk-0,size=20G\n";
    const PLUGINS: &str = r#"[{"name":"woocommerce","status":"active","version":"10.1.2"}]"#;

    fn good() -> Stand {
        let s = |t: &str| Some(t.to_owned());
        Stand {
            says: vec![
                ("cpu.max", s("200000 100000\n")),
                (
                    "/proc/meminfo",
                    s("MemTotal:  1048576 kB\nMemFree: 1 kB\nMemAvailable:  524288 kB\n"),
                ),
                ("stat -f", s("4096 5000000 4000000\n")),
                ("os-release", s("ID=debian\nVERSION_ID=\"13\"\n")),
                ("php -r", s("8.4.11")),
                (
                    "mariadbd",
                    s("mariadbd  Ver 11.8.3-MariaDB-0+deb13u1 from Debian for x\n"),
                ),
                ("core version", s("6.8.3\n")),
                ("nginx -v", s("nginx version: nginx/1.26.3\n")),
                ("plugin list", s(PLUGINS)),
                ("pct config", s(PCT)),
            ],
            asked: Vec::new(),
        }
    }

    impl Stand {
        fn with(mut self, cell: &str, text: Option<&str>) -> Stand {
            let row = self.says.iter_mut().find(|(w, _)| *w == cell);
            row.expect("a cell").1 = text.map(str::to_owned);
            self
        }
    }

    struct Dirs(std::path::PathBuf);
    impl Drop for Dirs {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn dirs(name: &str, rec: &Value) -> Dirs {
        let d = std::env::temp_dir().join(format!("site-info-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("s-abc123.json"), rec.to_string()).unwrap();
        Dirs(d)
    }

    fn record() -> Value {
        json!({"site": "s-abc123", "ct": 112, "ip": "10.77.0.12", "hosts": "shop.example.test",
            "wp": 1, "limits": {"cores": 2, "cpulimit_x100": 200, "memory_mb": 1024,
                "swap_mb": 512, "pids_max": 512}})
    }

    fn hidden(_ct: u32) -> Option<HostHide> {
        Some(HostHide::new(&["node02host".to_owned()], "", 112))
    }

    fn ask(d: &Dirs, cells: &mut Stand) -> (String, u8) {
        let at = Places {
            records: &d.0,
            locks: &d.0,
            may_enter: &|_| true,
            hide: &hidden,
        };
        // another test of this program starting a child has our lock's file until that child is
        // another program: busy for a moment, and nothing was asked yet
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            let said = answer_at("s-abc123", &at, cells);
            if said.0 != "info busy\n" || std::time::Instant::now() > end {
                return said;
            }
            std::thread::yield_now();
        }
    }

    fn json_of(answer: &(String, u8)) -> Value {
        assert_eq!(answer.1, 0, "{answer:?}");
        let rest = answer.0.strip_prefix("info ok\n").expect("first line");
        let line = rest.strip_suffix('\n').expect("an ended line");
        assert!(!line.contains('\n'), "reason: info_one_line");
        serde_json::from_str(line).unwrap()
    }

    #[test]
    fn the_container_is_read_as_the_site_s_user_word_by_word() {
        let d = dirs("whole", &record());
        let mut cells = good();
        let got = json_of(&ask(&d, &mut cells));
        let want = json!({"v":1,
            "cpu":{"quota_millicores":2000,"plan_cpu_millicores":2000},
            "memory":{"quota_bytes":1073741824,"used_bytes":536870912},
            "disk":{"quota_bytes":20480000000u64,"used_bytes":4096000000u64},
            "versions":{"os":"debian 13","php":"8.4.11","nginx":"1.26.3","db":"mariadb 11.8.3","wordpress":"6.8.3"},
            "plugins":{"complete":true,"items":[{"slug":"woocommerce","version":"10.1.2","state":"active"}]}});
        assert_eq!(got, want, "reason: info_cells");
        let config = ["pct", "config", "112"];
        for (argv, says) in &cells.asked {
            if argv[..] == config {
                continue;
            }
            let head = ["pct", "exec", "112", "--", "sudo", "-u", "s-abc123", "--"];
            assert_eq!(argv[..8], head, "reason: info_not_as_the_site");
            let nginx = argv[8] == "nginx";
            assert_eq!(*says == Says::Error, nginx, "reason: info_stderr");
            assert!(!argv
                .iter()
                .any(|w| w == "sh" || w == "-c" && argv[8] != "stat"));
            if argv[8] == "wp" {
                let has = |w: &str| argv.iter().any(|a| a == w);
                assert!(has("--skip-plugins") && has("--skip-themes"));
                assert!(has("--path=/var/www/s-abc123"), "reason: info_other_site");
                if has("plugin") {
                    assert!(has("--skip-update-check"), "reason: info_update_check");
                }
            }
        }
        assert_eq!(cells.asked.len(), 10, "reason: info_asked_twice");
    }

    #[test]
    fn a_cell_that_does_not_read_is_unread_and_not_asked_another_way() {
        let d = dirs("cells", &record());
        for (cell, at) in [
            ("cpu.max", "/cpu/quota_millicores"),
            ("/proc/meminfo", "/memory/quota_bytes"),
            ("stat -f", "/disk/quota_bytes"),
            ("pct config", "/disk/quota_bytes"),
            ("os-release", "/versions/os"),
            ("php -r", "/versions/php"),
            ("nginx -v", "/versions/nginx"),
            ("mariadbd", "/versions/db"),
            ("core version", "/versions/wordpress"),
            ("plugin list", "/plugins"),
        ] {
            for text in [
                None,
                Some("Linux node02host 7.0.14-28-pve build@proxmox\n"),
                Some(""),
            ] {
                let mut cells = good().with(cell, text);
                let (said, rc) = ask(&d, &mut cells);
                assert!(
                    !said.contains("node02") && !said.contains("pve"),
                    "reason: info_host_text {cell}"
                );
                let v = json_of(&(said, rc));
                assert_eq!(
                    v.pointer(at),
                    Some(&json!("unread")),
                    "reason: info_cell_unread {cell}"
                );
                let lists = cells
                    .asked
                    .iter()
                    .filter(|(a, _)| a.contains(&"plugin".to_owned()));
                assert_eq!(lists.count(), 1, "reason: info_second_way");
            }
        }
        // a limit the container does not see is unread; the plan beside it says what it is
        let v = json_of(&ask(&d, &mut good().with("cpu.max", Some("max 100000\n"))));
        assert_eq!(
            v["cpu"],
            json!({"quota_millicores": "unread", "plan_cpu_millicores": 2000}),
            "reason: info_cpu_max"
        );
        // more than a cell may say
        let long = format!("8.4.11{}", "\n".repeat(SMALL));
        let v = json_of(&ask(&d, &mut good().with("php -r", Some(&long))));
        assert_eq!(v["versions"]["php"], "unread", "reason: info_cell_cut");
    }

    #[test]
    fn the_record_and_the_own_disk_are_rulers_and_fill_nothing() {
        let at = |name: &str, change: &dyn Fn(&mut Value), cells: &mut Stand| {
            let mut rec = record();
            change(&mut rec);
            json_of(&ask(&dirs(name, &rec), cells))
        };
        let v = at(
            "nomem",
            &|r| r["limits"]["memory_mb"] = Value::Null,
            &mut good(),
        );
        assert_eq!(
            v["memory"]["quota_bytes"], "unread",
            "reason: info_default_ruler"
        );
        let v = at(
            "nocpu",
            &|r| r["limits"]["cpulimit_x100"] = Value::Null,
            &mut good(),
        );
        let both = json!({"quota_millicores": "unread", "plan_cpu_millicores": "unread"});
        assert_eq!(v["cpu"], both, "reason: info_default_plan");
        let v = at("disk", &|r| r["disk_gb"] = json!(16), &mut good());
        assert_eq!(
            v["disk"]["quota_bytes"], "unread",
            "reason: info_disk_record"
        );
        let v = at("disk20", &|r| r["disk_gb"] = json!(20), &mut good());
        assert_eq!(v["disk"]["quota_bytes"], 20480000000u64);
        let v = at("diskodd", &|r| r["disk_gb"] = json!("20"), &mut good());
        assert_eq!(
            v["disk"]["quota_bytes"], "unread",
            "reason: info_disk_record"
        );
        for other in [
            "rootfs: local-lvm:vm-900-disk-0,size=20G\n",
            "rootfs: local-lvm:vm-112-disk-0\n",
            "rootfs: local-lvm:vm-112-disk-0,size=20G\nrootfs: x:vm-112-disk-1,size=20G\n",
        ] {
            let v = at(
                "other",
                &|_| (),
                &mut good().with("pct config", Some(other)),
            );
            assert_eq!(
                v["disk"]["quota_bytes"], "unread",
                "reason: info_other_disk"
            );
        }
    }

    #[test]
    fn a_site_not_gone_into_is_asked_nothing_and_one_is_read_once_at_a_time() {
        let d = dirs("gate", &record());
        let no = ("unavailable\n".to_owned(), 3);
        let mut cells = good();
        let mut at = Places {
            records: &d.0,
            locks: &d.0,
            may_enter: &|_| false,
            hide: &hidden,
        };
        assert_eq!(
            answer_at("s-abc123", &at, &mut cells),
            no,
            "reason: info_quarantined"
        );
        at.may_enter = &|_| true;
        assert_eq!(
            answer_at("s-zzz999", &at, &mut cells),
            no,
            "reason: info_no_record"
        );
        assert_eq!(answer_at("../s-abc123", &at, &mut cells), no);
        assert!(cells.asked.is_empty(), "reason: info_quarantined");
        let held = Turn::take(&d.0, "s-abc123").unwrap();
        assert!(held.is_some());
        let busy = ("info busy\n".to_owned(), 3);
        assert_eq!(
            answer_at("s-abc123", &at, &mut cells),
            busy,
            "reason: info_twice_at_once"
        );
        assert!(cells.asked.is_empty(), "reason: info_twice_at_once");
        drop(held);
        // a child another test starts holds every open file of this process until it runs its own
        // program, so a lock let go can look held for a moment
        let when_free = |at: &Places<'_>, cells: &mut Stand| {
            let end = Instant::now() + Duration::from_secs(10);
            loop {
                let a = answer_at("s-abc123", at, cells);
                if a != busy {
                    return a;
                }
                assert!(Instant::now() < end, "reason: info_lock_left");
                std::thread::yield_now();
            }
        };
        assert_eq!(when_free(&at, &mut cells).1, 0, "reason: info_lock_left");
        // the host's words do not read: no plugin is asked for, the rest is
        at.hide = &|_| None;
        let mut cells = good();
        let v = json_of(&when_free(&at, &mut cells));
        assert_eq!(v["plugins"], "unread", "reason: info_no_words");
        assert_eq!(v["versions"]["wordpress"], "6.8.3");
        assert!(
            !cells
                .asked
                .iter()
                .any(|(a, _)| a.contains(&"plugin".to_owned())),
            "reason: info_no_words"
        );
    }

    #[test]
    fn a_cell_is_cut_by_its_time_and_by_the_time_of_all() {
        let sh = |t: &str| ["/bin/sh", "-c", t].map(str::to_owned);
        let mut host = Host {
            end: Instant::now() + WHOLE,
        };
        let said = host.say(&sh("echo out; echo err >&2"), Says::Output, 99);
        assert_eq!(said.as_deref(), Some("out\n"), "reason: info_which_output");
        let said = host.say(&sh("echo out; echo err >&2"), Says::Error, 99);
        assert_eq!(said.as_deref(), Some("err\n"), "reason: info_which_output");
        assert_eq!(
            host.say(&sh("echo 8.4.11; exit 1"), Says::Output, 99),
            None,
            "reason: info_failed_taken"
        );
        assert_eq!(
            host.say(&sh("echo 123456789"), Says::Output, 4),
            None,
            "reason: info_cut_taken"
        );
        let mut host = Host {
            end: Instant::now(),
        };
        assert_eq!(
            host.say(&sh("echo out"), Says::Output, 99),
            None,
            "reason: info_past_the_time"
        );
        let mut host = Host {
            end: Instant::now() + Duration::from_millis(300),
        };
        let t0 = Instant::now();
        assert_eq!(host.say(&sh("sleep 5; echo out"), Says::Output, 99), None);
        assert!(
            t0.elapsed() < Duration::from_secs(4),
            "reason: info_past_the_time"
        );
    }
}
