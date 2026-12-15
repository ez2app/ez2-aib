// SPDX-License-Identifier: Apache-2.0
//! What a site's own container may say of itself, for its 管理網站 seat (`entry site <code> info`;
//! DESIGN-site-info-final-18992 with its r2): what it was given, what it uses, which versions it
//! runs. Every field is a number, a plain version or a fixed word. The host reads each cell of the
//! container into [`Info`] and writes it anew with [`Info::to_json`]; aibd reads that back with
//! [`Info::of_json`] through the same checks. No text of a cell is ever handed on, so nothing has
//! to be masked: what is not of the shape is `unread`, with no reason beside it.
//!
//! A cell is the customer's to change (their own `php`, their own `wp`): whatever it prints can
//! only land in these shapes, and only their own AI reads it. The site's record and the size of the
//! container's own disk are rulers ([`memory`], [`disk`], [`cpu`]): a number past them is the
//! host's, so it is not said; they never fill a field in. The one field from the record is
//! [`Info::cpu_plan`], which says so by its name. No I/O.

use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;

use serde_json::{json, Map, Value};

use crate::svc::HostHide;

/// The first line of an answer; the JSON is the second and last (exit 0).
pub const INFO_OK: &str = "info ok";
/// Another reading of this site is under way: nothing was read (exit 3).
pub const INFO_BUSY: &str = "info busy";
/// A field that could not be read, or was not of its shape.
pub const UNREAD: &str = "unread";
/// The most plugins one answer lists.
pub const PLUGINS_MAX: usize = 200;
/// The most bytes of an answer: [`PLUGINS_MAX`] of the longest rows, and room.
pub const ANSWER_MAX: u64 = 64 * 1024;
/// `"v"`.
const V: u64 = 1;
const SLUG_MAX: usize = 63;
/// A CPU quota past this many thousandths of a core is nobody's.
const CPU_MILLI_MAX: u64 = 1_000_000;
/// Bytes past this are nobody's site.
const BYTES_MAX: u64 = 1 << 50;

/// Digits joined by dots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version(String);

impl Version {
    /// `least` to four parts of 1 to 4 digits. Four parts of at most 255 read as an address, not
    /// a version, whatever wrote them.
    fn new(text: &str, least: usize) -> Option<Version> {
        let parts: Vec<&str> = text.split('.').collect();
        let digits = |p: &&str| (1..=4).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit());
        let ok = (least..=4).contains(&parts.len()) && parts.iter().all(digits);
        (ok && !address_like(text)).then(|| Version(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Four numbers of at most 255 joined by dots.
fn address_like(text: &str) -> bool {
    let parts: Vec<&str> = text.split('.').collect();
    parts.len() == 4
        && parts
            .iter()
            .all(|p| p.parse::<u32>().is_ok_and(|n| n <= 255))
}

/// One of `names`, and its version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    pub name: &'static str,
    pub version: Version,
}

const OSES: [&str; 2] = ["debian", "ubuntu"];
const DBS: [&str; 2] = ["mariadb", "mysql"];

impl Named {
    fn new(names: &[&'static str], name: &str, version: &str, least: usize) -> Option<Named> {
        let name = names.iter().find(|n| **n == name)?;
        Version::new(version, least).map(|version| Named { name, version })
    }

    /// `debian 13`, as [`Named::json`] writes it.
    fn read(names: &[&'static str], text: &str, least: usize) -> Option<Named> {
        let (name, version) = text.split_once(' ')?;
        Named::new(names, name, version, least)
    }

    fn json(&self) -> Value {
        json!(alloc::format!("{} {}", self.name, self.version.as_str()))
    }
}

/// What was given and what is used of it, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Used {
    pub quota: u64,
    pub used: u64,
}

impl Used {
    fn new(quota: u64, used: u64) -> Option<Used> {
        ((1..=BYTES_MAX).contains(&quota) && used <= quota).then_some(Used { quota, used })
    }
}

/// How a plugin is on the site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Active,
    ActiveNetwork,
    Inactive,
    MustUse,
    Dropin,
}

impl State {
    const ALL: [State; 5] = [
        State::Active,
        State::ActiveNetwork,
        State::Inactive,
        State::MustUse,
        State::Dropin,
    ];

    pub fn word(self) -> &'static str {
        match self {
            State::Active => "active",
            State::ActiveNetwork => "active-network",
            State::Inactive => "inactive",
            State::MustUse => "must-use",
            State::Dropin => "dropin",
        }
    }

    fn parse(word: &str) -> Option<State> {
        State::ALL.into_iter().find(|s| s.word() == word)
    }
}

/// One plugin. `version`: `None` when it has none that reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plugin {
    pub slug: String,
    pub version: Option<String>,
    pub state: State,
}

/// The plugins. `complete` false: some are not listed (which ones is not said).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plugins {
    pub complete: bool,
    pub items: Vec<Plugin>,
}

/// The answer. `None`: that field is [`UNREAD`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Info {
    /// Thousandths of a core, as the container sees its own limit.
    pub cpu_quota: Option<u64>,
    /// Thousandths of a core of the site's plan: from its record, not measured.
    pub cpu_plan: Option<u64>,
    pub memory: Option<Used>,
    pub disk: Option<Used>,
    pub os: Option<Named>,
    pub php: Option<Version>,
    pub nginx: Option<Version>,
    pub db: Option<Named>,
    pub wordpress: Option<Version>,
    pub plugins: Option<Plugins>,
}

/// The container's CPU limit: `cpu.max` as read (`Some(None)`: no limit seen there, which is not
/// "no limit": it is set where the container cannot see it) against the record's `cpulimit_x100`.
pub fn cpu(seen: Option<Option<u64>>, limit_x100: Option<u32>) -> Option<u64> {
    let milli = seen??;
    let ruler = u64::from(limit_x100?) * 10;
    (milli > 0 && milli <= ruler).then_some(milli)
}

/// The plan's CPU from the record's `cpulimit_x100`; a record without one has no plan to say.
pub fn cpu_plan(limit_x100: Option<u32>) -> Option<u64> {
    limit_x100
        .map(|x| u64::from(x) * 10)
        .filter(|m| (1..=CPU_MILLI_MAX).contains(m))
}

/// `MemTotal` and `MemAvailable` (bytes) against the record's `memory_mb`: a total past it is the
/// machine's, not the site's.
pub fn memory(total: Option<u64>, available: Option<u64>, memory_mb: Option<u32>) -> Option<Used> {
    let (total, available) = (total?, available?);
    if total > u64::from(memory_mb?) * 1024 * 1024 {
        return None;
    }
    Used::new(total, total.checked_sub(available)?)
}

/// `stat -f -c '%S %b %f' /`: a block's bytes, all blocks, free blocks, against the size of the
/// container's own disk `size_gb`: a total outside 90%–100% of it is a pool's. A record that names
/// another size than the disk has (`record_gb`): neither is taken.
pub fn disk(stat: Option<&str>, size_gb: Option<u32>, record_gb: Option<u32>) -> Option<Used> {
    let size_gb = size_gb?;
    if record_gb.is_some_and(|r| r != size_gb) {
        return None;
    }
    let mut n = stat?.trim_end_matches('\n').split(' ').map(number);
    let (Some(block), Some(all), Some(free), None) = (n.next(), n.next(), n.next(), n.next())
    else {
        return None;
    };
    let total = block?.checked_mul(all?)?;
    let size = u64::from(size_gb) << 30;
    if total > size || u128::from(total) * 100 < u128::from(size) * 90 {
        return None;
    }
    Used::new(total, total.checked_sub(block?.checked_mul(free?)?)?)
}

/// A number written as a number: digits only, no leading zero.
fn number(w: &str) -> Option<u64> {
    let ok = w == "0" || (!w.starts_with('0') && w.bytes().all(|b| b.is_ascii_digit()));
    ok.then(|| w.parse().ok()).flatten()
}

/// `/etc/os-release`: `ID` and `VERSION_ID`, each there once.
pub fn os(text: &str) -> Option<Named> {
    let one = |key: &str| {
        let mut all = text
            .lines()
            .filter_map(|l| l.strip_prefix(key)?.strip_prefix('='));
        let v = all.next()?;
        all.next().is_none().then(|| unquoted(v))
    };
    Named::new(&OSES, one("ID")?, one("VERSION_ID")?, 1)
}

fn unquoted(v: &str) -> &str {
    v.strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .unwrap_or(v)
}

/// One line that is a version and nothing else (`php`, `wp core version`).
pub fn plain(text: &str) -> Option<Version> {
    Version::new(text.trim_end_matches('\n'), 2)
}

/// `nginx -v`, which says it on its standard error: `nginx version: nginx/1.26.3 (…)`. Other lines
/// may stand before it (sudo's).
pub fn nginx(text: &str) -> Option<Version> {
    let v = text
        .lines()
        .find_map(|l| l.strip_prefix("nginx version: nginx/"))?;
    Version::new(v.split(' ').next()?, 2)
}

/// `mariadbd --version` / `mysqld --version`: `… Ver 11.8.3-MariaDB-… for …`.
pub fn db(text: &str) -> Option<Named> {
    let word = text.lines().next()?.split_once(" Ver ")?.1.trim_start();
    let word = word.split(' ').next()?;
    let end = word
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(word.len());
    let name = if word[end..].contains("MariaDB") {
        "mariadb"
    } else {
        "mysql"
    };
    Named::new(&DBS, name, &word[..end], 2)
}

/// Whether `text` has one of the host's own words anywhere in it, inside a longer word too
/// (afb95 r2 L1).
fn names_the_host(text: &str, hide: &HostHide) -> bool {
    let low = text.to_ascii_lowercase();
    hide.words().iter().any(|w| low.contains(w.as_str()))
}

fn slug_ok(s: &str) -> bool {
    let first = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    let more = |b: u8| first(b) || b == b'-' || b == b'_';
    (1..=SLUG_MAX).contains(&s.len()) && s.bytes().all(more) && s.bytes().next().is_some_and(first)
}

/// A plugin's version: one to four numbers of at most 8 digits, then at most one `alpha` / `beta` /
/// `rc` / `dev` / `pre` with its number. Not one that reads as an address.
fn plugin_version_ok(v: &str) -> bool {
    let end = v
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(v.len());
    let (numbers, mut tail) = (&v[..end], &v[end..]);
    // `2.1.beta2`: the dot before the word is the word's
    let numbers = match numbers.strip_suffix('.') {
        Some(n) if !tail.is_empty() => n,
        _ => {
            tail = tail.strip_prefix('-').unwrap_or(tail);
            numbers
        }
    };
    let parts: Vec<&str> = numbers.split('.').collect();
    let numbers_ok = (1..=4).contains(&parts.len())
        && parts
            .iter()
            .all(|p| (1..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()));
    let low = tail.to_ascii_lowercase();
    let word = ["alpha", "beta", "rc", "dev", "pre"]
        .iter()
        .find_map(|w| low.strip_prefix(w));
    let tail_ok = v.len() == end
        || word.is_some_and(|n| {
            let n = n.strip_prefix(['.', '-']).unwrap_or(n);
            n.len() <= 4 && n.bytes().all(|b| b.is_ascii_digit())
        });
    numbers_ok && tail_ok && !address_like(numbers)
}

/// `wp plugin list --fields=name,status,version --format=json`. `None`: not that list at all.
/// A row whose name or state is not of its shape, or whose name has a word of the host's, is left
/// out and `complete` is false; a version that does not read leaves its plugin in.
pub fn plugins(text: &str, hide: &HostHide) -> Option<Plugins> {
    let rows: Value = serde_json::from_str(text).ok()?;
    let mut out = Plugins {
        complete: true,
        items: Vec::new(),
    };
    for r in rows.as_array()? {
        let row = plugin(
            r["name"].as_str(),
            r["status"].as_str(),
            r["version"].as_str(),
            Some(hide),
        );
        match row {
            Some(p) if out.items.len() < PLUGINS_MAX => out.items.push(p),
            _ => out.complete = false,
        }
    }
    Some(out)
}

fn plugin(
    name: Option<&str>,
    state: Option<&str>,
    version: Option<&str>,
    hide: Option<&HostHide>,
) -> Option<Plugin> {
    let name = name?;
    // a drop-in and a must-use file are named by their file
    let slug = name.strip_suffix(".php").unwrap_or(name);
    if !slug_ok(slug) || hide.is_some_and(|h| names_the_host(slug, h)) {
        return None;
    }
    let version =
        version.filter(|v| plugin_version_ok(v) && !hide.is_some_and(|h| names_the_host(v, h)));
    Some(Plugin {
        slug: slug.to_owned(),
        version: version.map(str::to_owned),
        state: State::parse(state?)?,
    })
}

impl Info {
    /// Every field, those not read as [`UNREAD`].
    pub fn to_json(&self) -> Value {
        let num = |n: Option<u64>| n.map_or(json!(UNREAD), |n| json!(n));
        let used = |u: Option<Used>| json!({"quota_bytes": num(u.map(|u| u.quota)), "used_bytes": num(u.map(|u| u.used))});
        let ver = |v: &Option<Version>| v.as_ref().map_or(json!(UNREAD), |v| json!(v.as_str()));
        let named = |n: &Option<Named>| n.as_ref().map_or(json!(UNREAD), Named::json);
        let plugins = self.plugins.as_ref().map_or(json!(UNREAD), |p| {
            let row = |p: &Plugin| {
                json!({"slug": p.slug, "version": p.version.as_deref().unwrap_or(UNREAD),
                    "state": p.state.word()})
            };
            json!({"complete": p.complete, "items": p.items.iter().map(row).collect::<Vec<_>>()})
        });
        json!({
            "v": V,
            "cpu": {"quota_millicores": num(self.cpu_quota), "plan_cpu_millicores": num(self.cpu_plan)},
            "memory": used(self.memory),
            "disk": used(self.disk),
            "versions": {"os": named(&self.os), "php": ver(&self.php), "nginx": ver(&self.nginx),
                "db": named(&self.db), "wordpress": ver(&self.wordpress)},
            "plugins": plugins,
        })
    }

    /// [`Info::to_json`] read back, each field through its own check (the host's own words are
    /// known on the host only): one that does not pass is `None`, one this does not know is gone.
    /// `None`: not an answer of this version.
    pub fn of_json(v: &Value) -> Option<Info> {
        if v["v"].as_u64() != Some(V) {
            return None;
        }
        let milli = |n: &Value| n.as_u64().filter(|n| (1..=CPU_MILLI_MAX).contains(n));
        let used = |u: &Value| Used::new(u["quota_bytes"].as_u64()?, u["used_bytes"].as_u64()?);
        let of = &v["versions"];
        let ver = |k: &str| of[k].as_str().and_then(|t| Version::new(t, 2));
        let items = v["plugins"]["items"].as_array();
        let plugins = v["plugins"]["complete"]
            .as_bool()
            .zip(items)
            .map(|(complete, rows)| {
                let one = |r: &Value| {
                    let r: &Map<String, Value> = r.as_object()?;
                    let word = |k: &str| r.get(k).and_then(Value::as_str);
                    plugin(word("slug"), word("state"), word("version"), None)
                };
                let items: Vec<Plugin> = rows.iter().filter_map(one).take(PLUGINS_MAX).collect();
                Plugins {
                    complete: complete && items.len() == rows.len(),
                    items,
                }
            });
        Some(Info {
            cpu_quota: milli(&v["cpu"]["quota_millicores"]),
            cpu_plan: milli(&v["cpu"]["plan_cpu_millicores"]),
            memory: used(&v["memory"]),
            disk: used(&v["disk"]),
            os: of["os"].as_str().and_then(|t| Named::read(&OSES, t, 1)),
            php: ver("php"),
            nginx: ver("nginx"),
            db: of["db"].as_str().and_then(|t| Named::read(&DBS, t, 2)),
            wordpress: ver("wordpress"),
            plugins,
        })
    }

    /// Whether nothing at all was read in the container (the plan is the record's, not read
    /// there).
    pub fn empty(&self) -> bool {
        let plan_only = Info {
            cpu_plan: self.cpu_plan,
            ..Info::default()
        };
        *self == plan_only
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use alloc::format;
    use alloc::string::ToString;

    /// What a host prints where a container is not closed to it.
    const HOST_SAYS: [&str; 7] = [
        "pve-manager/9.1.2/abcdef (running kernel: 7.0.14-28-pve)",
        "VMID       Status     Lock         Name",
        "Name             Type     Status           Total            Used",
        "Linux node02host 7.0.14-28-pve #1 SMP build@proxmox x86_64",
        "10.77.0.5",
        "/dev/mapper/pve-vm--112--disk--0",
        "node02host.example.test",
    ];

    fn hide() -> HostHide {
        HostHide::new(&["node02host".to_string()], "rackword\n", 112)
    }

    fn good() -> Info {
        Info {
            cpu_quota: cpu(Some(Some(2000)), Some(200)),
            cpu_plan: cpu_plan(Some(200)),
            memory: memory(Some(2048 << 20), Some(1024 << 20), Some(2048)),
            disk: disk(Some("4096 5000000 4000000\n"), Some(20), None),
            os: os("ID=debian\nVERSION_ID=\"13\"\nID_LIKE=x\n"),
            php: plain("8.4.11"),
            nginx: nginx("nginx version: nginx/1.26.3 (Debian)\n"),
            db: db("mariadbd  Ver 11.8.3-MariaDB-0+deb13u1 from Debian for debian-linux-gnu\n"),
            wordpress: plain("6.8.3\n"),
            plugins: plugins(
                r#"[{"name":"woocommerce","status":"active","version":"10.1.2"},
                    {"name":"object-cache.php","status":"dropin","version":""}]"#,
                &hide(),
            ),
        }
    }

    #[test]
    fn a_whole_answer_has_the_agreed_fields_only_and_reads_back() {
        let i = good();
        let v = i.to_json();
        let want = json!({"v":1,
            "cpu":{"quota_millicores":2000,"plan_cpu_millicores":2000},
            "memory":{"quota_bytes":2147483648u64,"used_bytes":1073741824},
            "disk":{"quota_bytes":20480000000u64,"used_bytes":4096000000u64},
            "versions":{"os":"debian 13","php":"8.4.11","nginx":"1.26.3","db":"mariadb 11.8.3","wordpress":"6.8.3"},
            "plugins":{"complete":true,"items":[
                {"slug":"woocommerce","version":"10.1.2","state":"active"},
                {"slug":"object-cache","version":"unread","state":"dropin"}]}});
        assert_eq!(v, want, "reason: info_whole");
        assert_eq!(Info::of_json(&v), Some(i), "reason: info_read_back");
        // what the host adds later, or another program says, is gone
        let mut more = v.clone();
        more["host"] = json!("node02host");
        more["versions"]["kernel"] = json!("7.0.14-28-pve");
        more["plugins"]["items"][0]["path"] = json!("/etc/pve");
        let back = Info::of_json(&more).unwrap().to_json();
        assert_eq!(back, v, "reason: info_extra_field");
        assert_eq!(
            Info::of_json(&json!({"v": 2})),
            None,
            "reason: info_version"
        );
    }

    #[test]
    fn nothing_read_is_unread_in_every_field() {
        let v = Info::default().to_json();
        let u = json!("unread");
        let used = json!({"quota_bytes": u, "used_bytes": u});
        let want = json!({"v":1, "cpu":{"quota_millicores":u,"plan_cpu_millicores":u},
            "memory":used, "disk":used,
            "versions":{"os":u,"php":u,"nginx":u,"db":u,"wordpress":u}, "plugins":u});
        assert_eq!(v, want, "reason: info_unread");
        assert_eq!(Info::of_json(&v), Some(Info::default()));
        assert!(Info::default().empty());
        let plan = Info {
            cpu_plan: Some(2000),
            ..Info::default()
        };
        assert!(plan.empty(), "reason: info_empty_plan");
        assert!(!good().empty(), "reason: info_empty");
    }

    #[test]
    fn what_a_host_prints_is_in_no_field() {
        for t in HOST_SAYS {
            let lines = format!("{t}\n");
            let bare = [plain(t), plain(&lines), nginx(t)];
            assert!(bare.iter().all(Option::is_none), "reason: host_text {t}");
            assert_eq!(os(t), None, "reason: host_text {t}");
            assert_eq!(db(t), None, "reason: host_text {t}");
            assert_eq!(plugins(t, &hide()), None, "reason: host_text {t}");
            assert_eq!(disk(Some(t), Some(20), None), None, "reason: host_text {t}");
            // below a good line: nothing of it comes out
            assert_eq!(plain(&format!("8.4.11\n{t}\n")), None, "reason: host_below");
            let mut i = good();
            i.os = os(&format!("ID=debian\nVERSION_ID=13\n{t}\n"));
            i.nginx = nginx(&format!("nginx version: nginx/1.26.3\n{t}\n"));
            i.db = db(&format!("mariadbd  Ver 11.8.3-MariaDB for x\n{t}\n"));
            assert_eq!(i, good(), "reason: host_below {t}");
        }
    }

    #[test]
    fn a_number_past_the_site_s_own_is_not_said() {
        let mb = |n: u64| Some(n << 20);
        assert!(
            memory(mb(2048), mb(1), Some(2048)).is_some(),
            "reason: mem_equal"
        );
        let past = Some((2048 << 20) + 1024);
        assert_eq!(
            memory(past, mb(1), Some(2048)),
            None,
            "reason: mem_past_record"
        );
        assert_eq!(memory(mb(2048), mb(1), None), None, "reason: mem_no_record");
        assert_eq!(
            memory(mb(1024), mb(1025), Some(2048)),
            None,
            "reason: mem_avail_past"
        );
        assert_eq!(memory(mb(1024), None, Some(2048)), None);

        assert_eq!(
            cpu(Some(Some(1500)), Some(200)),
            Some(1500),
            "reason: cpu_within"
        );
        assert_eq!(
            cpu(Some(Some(2000)), Some(200)),
            Some(2000),
            "reason: cpu_equal"
        );
        assert_eq!(
            cpu(Some(Some(2001)), Some(200)),
            None,
            "reason: cpu_past_record"
        );
        // no limit seen is not "no limit", and the plan does not stand in for it
        assert_eq!(
            cpu(Some(None), Some(200)),
            None,
            "reason: cpu_max_is_unread"
        );
        assert_eq!(cpu(Some(Some(1500)), None), None, "reason: cpu_no_record");
        assert_eq!(cpu(None, Some(200)), None);
        assert_eq!(cpu_plan(Some(150)), Some(1500), "reason: cpu_plan");
        assert_eq!(cpu_plan(None), None, "reason: cpu_plan_no_record");
    }

    #[test]
    fn a_disk_is_taken_only_at_its_own_size() {
        // 100 GiB in blocks of 1 MiB
        let at = |percent: u64| format!("1048576 {} 1024\n", percent * 1024);
        let size = Some(100);
        for (percent, taken) in [(89, false), (90, true), (100, true), (101, false)] {
            let got = disk(Some(&at(percent)), size, None).is_some();
            assert_eq!(got, taken, "reason: disk_window {percent}");
        }
        let whole = at(95);
        assert_eq!(disk(Some(&whole), None, None), None, "reason: disk_no_size");
        assert_eq!(
            disk(Some(&whole), size, Some(80)),
            None,
            "reason: disk_record_differs"
        );
        assert!(
            disk(Some(&whole), size, Some(100)).is_some(),
            "reason: disk_record_same"
        );
        let got = disk(Some(&whole), size, None).unwrap();
        assert_eq!(got.quota, 95 << 30, "reason: disk_measured");
        assert_eq!(got.used, 94 << 30, "reason: disk_used");
        for bad in [
            "1048576 97280 97281",
            "1048576 97280",
            "1048576 97280 1 1",
            "x 97280 1",
            "",
        ] {
            assert_eq!(
                disk(Some(bad), size, None),
                None,
                "reason: disk_shape {bad:?}"
            );
        }
        let huge = format!("{} {} 1", u64::MAX, u64::MAX);
        assert_eq!(
            disk(Some(&huge), size, None),
            None,
            "reason: disk_shape huge"
        );
    }

    #[test]
    fn an_address_is_no_version_in_any_field() {
        let ip = "10.77.0.5";
        assert_eq!(plain(ip), None, "reason: version_address plain");
        assert_eq!(
            nginx(&format!("nginx version: nginx/{ip}")),
            None,
            "reason: version_address nginx"
        );
        assert_eq!(
            db(&format!("mysqld  Ver {ip} for x")),
            None,
            "reason: version_address db"
        );
        assert_eq!(
            os(&format!("ID=debian\nVERSION_ID={ip}")),
            None,
            "reason: version_address os"
        );
        assert_eq!(plain("8.4.11.256").map(|v| v.0), Some("8.4.11.256".into()));
        for bad in [
            "",
            "8",
            "8.",
            ".8",
            "8..4",
            "8.4.1.2.3",
            "8.12345",
            "8.4-x",
            " 8.4",
            "8.4\r",
        ] {
            assert_eq!(plain(bad), None, "reason: version_shape {bad:?}");
        }
        let one = |v: &str| {
            let rows = json!([{"name": "aaa", "status": "active", "version": v}]).to_string();
            let p = plugins(&rows, &hide()).unwrap();
            assert!(
                p.complete && p.items.len() == 1,
                "reason: plugin_dropped {v}"
            );
            p.items[0].version.clone()
        };
        for v in [
            ip,
            "10.77.0.5-beta1",
            "7.0.14-28-pve",
            "",
            "v1.2",
            "1.2-",
            "1.2.",
            "1.2 x",
            "123456789",
            "1.2-rc12345",
        ] {
            assert_eq!(one(v), None, "reason: plugin_version_shape {v:?}");
        }
        for v in [
            "5",
            "10.1.2",
            "20251112",
            "2.1.0-rc1",
            "2.1.beta2",
            "2.1RC1",
            "1.0-dev",
            "1.2.3.400",
        ] {
            assert_eq!(
                one(v).as_deref(),
                Some(v),
                "reason: plugin_version_taken {v}"
            );
        }
    }

    #[test]
    fn a_plugin_named_by_the_host_is_left_out_and_said_to_be() {
        let row = |n: &str, s: &str| json!({"name": n, "status": s, "version": "1.0"});
        let ask = |rows: &[Value]| plugins(&json!(rows).to_string(), &hide()).unwrap();
        // in the middle of a word too (afb95 r2 L1)
        for n in [
            "node02host",
            "mynode02hostx",
            "a-rackword-b",
            "lxc-112-x",
            "act112",
            "UPPER",
            "a b",
            "-a",
            "a/b.php",
            "",
        ] {
            let p = ask(&[row("good", "active"), row(n, "active")]);
            assert!(!p.complete, "reason: plugin_left_out_not_said {n}");
            assert_eq!(p.items.len(), 1, "reason: plugin_named_by_host {n}");
        }
        let hit = json!([{"name": "aaa", "status": "active", "version": "1.0"}]).to_string();
        let digits = HostHide::new(&[], "20251112\n", 112);
        assert!(plugins(&hit, &digits).unwrap().items[0].version.is_some());
        let hit = hit.replace("1.0", "20251112");
        let p = plugins(&hit, &digits).unwrap();
        assert_eq!(p.items[0].version, None, "reason: plugin_version_hidden");
        for s in ["active", "active-network", "inactive", "must-use", "dropin"] {
            assert!(ask(&[row("aaa", s)]).complete, "reason: plugin_state {s}");
        }
        let p = ask(&[row("aaa", "hacked")]);
        assert!(
            !p.complete && p.items.is_empty(),
            "reason: plugin_state_unknown"
        );
        let many = |n: usize| {
            (0..n)
                .map(|i| row(&format!("p{i}"), "inactive"))
                .collect::<Vec<_>>()
        };
        assert!(ask(&many(200)).complete, "reason: plugins_200");
        let p = ask(&many(201));
        assert!(!p.complete && p.items.len() == 200, "reason: plugins_201");
    }

    #[test]
    fn the_longest_answer_is_within_its_size() {
        let name = |i: usize| format!("{i:0>63}");
        let rows: Vec<Value> = (0..200)
            .map(|i| json!({"name": name(i), "status": "active-network", "version": "12345678.12345678.12345678.12345678-alpha-1234"}))
            .collect();
        let mut i = good();
        i.plugins = plugins(&json!(rows).to_string(), &hide());
        assert!(i.plugins.as_ref().is_some_and(|p| p.complete));
        let len = i.to_json().to_string().len() as u64;
        assert!(
            len > 30_000 && len + 64 < ANSWER_MAX,
            "reason: info_size {len}"
        );
    }
}
