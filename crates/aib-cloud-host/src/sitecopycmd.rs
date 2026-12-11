// SPDX-License-Identifier: Apache-2.0
//! `aib-cloud-host site copy-main <customer> <test code> --main <main code> --plan [--list <file>]`
//! (DESIGN-ez2pm-site-copy-rust-18992-1211 r2 §2, slice 2; PLAN-sitecopy-s2 r1 with afb95's
//! C1–C7): reads the main site and its test site, changes nothing, and prints the plan of the
//! copy, one JSON line (`aib_cloud::sitecopy::plan`). `--apply` and `--undo` are slice 3.
//!
//! - **Read only.** No lock is taken: `--apply` makes the whole plan again under the host lock
//!   and compares it word for word (afb95 s2 C6). Nothing is written in either container or on
//!   the host; the main site's rows and files stay in memory, up to
//!   [`plan::MAX_ROWS_BYTES`] / [`plan::MAX_TAR_BYTES`] (more stops, nothing is cut).
//! - **As the site's own account.** Every step runs in the site's container as its account,
//!   both environments emptied ([`crate::site_push_host::in_site`]). PHP is
//!   [`COMMON_PHP`] and one part, fixed here (no word from outside goes into it), run by
//!   `wp eval --skip-wordpress`: WordPress, its plugins, its must-load plugins and drop-ins are
//!   never loaded (afb95 s2 C7), but the site's wp-config.php is run for the database login
//!   (WP-CLI's `get_wp_config_code`, less its `wp-settings.php` line), and it may require other
//!   files. So every word out is the site's and read strictly (afb95 s2 C5).
//! - **Values never leave.** What may hold a value (`Ran`, the rows, the archive, the keys) is
//!   not shown: `Debug` gives lengths only. Standard output is the plan; standard error is one
//!   fixed word ([`Stop::code`]).
//! - **The order of things** is the reviewed COPY r6 `checks_copy` one: the two sites and their
//!   marker, what each says it is, the test site empty and without the acceptance plugin, the
//!   test site's database client and trial export (DESIGN r2 §1), its sum, then the main site
//!   read once (rows, files, keys) and the room for it.
//!
//! Exit codes (DESIGN r2 §2): 0 the plan is printed; 30 a check did not hold, nothing changed;
//! 3 something could not be read, nothing changed; 2 a wrong use.
//!
//! The host's own steps are Linux only; on another system this compiles and runs its tests
//! against [`CopyHost`] fakes (not_yet_windows_verified: never run on Windows).

use aib_cloud::sitecopy::{attach, keys, list, pick, plan, rows, tar};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const COMMON_PHP: &str = include_str!("sitecopy-common.php");
pub const READ_PHP: &str = include_str!("sitecopy-read.php");
pub const KEYS_PHP: &str = include_str!("sitecopy-keys.php");
pub const ABOUT_PHP: &str = include_str!("sitecopy-about.php");
pub const SUM_PHP: &str = include_str!("sitecopy-sum.php");

/// A check did not hold.
pub const EXIT_CHECK: u8 = 30;
/// Something could not be read.
pub const EXIT_UNREAD: u8 = 3;
/// A wrong use.
pub const EXIT_USE: u8 = 2;

/// Where root keeps a test site's list when `--list` names none: one file a test site.
pub const LISTS: &str = "/etc/ez2/stage-copy-lists";
/// The largest list read.
pub const LIST_MAX: usize = 256 * 1024;
/// The most `find` may say of the main site's wp-content.
pub const FIND_MAX: u64 = 16 * 1024 * 1024;
/// The most a small answer (about, sum, the trial query) may be.
pub const SMALL_MAX: u64 = 1024 * 1024;
/// The most the keys PHP may say (every option, meta and users row of the main site).
pub const KEYS_MAX: u64 = plan::MAX_ROWS_BYTES;
/// The most the trial export (`--no-data`) is read to.
pub const DUMP_MAX: u64 = 64 * 1024 * 1024;
/// How long one step may take.
pub const STEP_SECS: u64 = 280;

/// Why it stopped: a fixed word, and the exit code it ends with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stop {
    pub code: &'static str,
    pub exit: u8,
}

fn check(code: &'static str) -> Stop {
    Stop {
        code,
        exit: EXIT_CHECK,
    }
}

fn unread(code: &'static str) -> Stop {
    Stop {
        code,
        exit: EXIT_UNREAD,
    }
}

/// One site, as root's table names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    /// the table's public code (8 letters)
    pub code: String,
    /// its container
    pub ct: u32,
    /// the host's code of it: the container's account and `/var/www/<site>`
    pub site: String,
    pub domain: String,
}

/// One of this program's PHP parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    About,
    Sum,
    Read,
    Keys,
}

impl Part {
    pub fn code(self) -> String {
        let part = match self {
            Part::About => ABOUT_PHP,
            Part::Sum => SUM_PHP,
            Part::Read => READ_PHP,
            Part::Keys => KEYS_PHP,
        };
        format!("{COMMON_PHP}{part}")
    }
}

/// One step in a site's container.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step<'a> {
    Php(Part),
    /// `find wp-content -mindepth 1 -printf '%y %s %P\0'` ([`pick`])
    Find,
    /// these names (each ended by NUL, sorted) as one GNU archive ([`tar`]); afb95 s2 C1: never
    /// following a link
    Tar(&'a [u8]),
    /// whether the database client is there (`mariadb-dump` or `mysqldump`)
    Client,
    /// `wp db export - --no-data`: only its length is kept
    TryExport,
    /// `wp db query "SELECT 1"`
    TryQuery,
    /// `df -Pk` of the site's folder
    Free,
}

/// What a step printed; it may hold values of the site, so only its length is ever shown.
pub struct Ran(pub Vec<u8>);

impl std::fmt::Debug for Ran {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Ran({} bytes)", self.0.len())
    }
}

/// The host's room, as root reads it itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Room {
    /// free bytes on the host's file system under `/root` (statvfs)
    pub host: u64,
    /// MemAvailable
    pub mem: u64,
}

/// The host as this command sees it; tests hand in their own (no `pct`, no files of root's).
pub trait CopyHost {
    /// root's table of the customer's sites
    fn sites(&mut self, customer: &str) -> Option<Vec<crate::gate::Ct>>;
    /// root's marker of a site (`guard yes|no\n`), `None` when there is none
    fn marker(&mut self, code: &str) -> Option<String>;
    /// a list file of root's, read the trusted way
    fn list(&mut self, path: &Path) -> Option<String>;
    /// `step` in `site`'s container as its account, `input` on its standard input; `Err` when it
    /// did not end with 0 in time, or said more than `cap`
    fn run(&mut self, site: &Site, step: Step<'_>, input: &[u8], cap: u64) -> Result<Ran, ()>;
    fn room(&mut self) -> Result<Room, ()>;
}

/// What was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub customer: String,
    pub test: String,
    pub main: String,
    pub list: Option<PathBuf>,
}

/// The words of the command after `site copy-main`.
pub fn parse(args: &[String]) -> Result<Ask, &'static str> {
    let [customer, test, rest @ ..] = args else {
        return Err("usage");
    };
    let (mut main, mut list, mut plan_asked) = (None, None, false);
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--main" if main.is_none() => main = Some(it.next().ok_or("usage")?.clone()),
            "--list" if list.is_none() => {
                list = Some(PathBuf::from(it.next().ok_or("usage")?));
            }
            "--plan" if !plan_asked => plan_asked = true,
            "--apply" | "--undo" => return Err("not_open_yet"),
            _ => return Err("usage"),
        }
    }
    let main = main.ok_or("usage")?;
    let code = |s: &str| {
        s.len() == 8
            && s.bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    };
    if !plan_asked
        || !crate::gate::name_ok(customer)
        || !code(test)
        || !code(&main)
        || *test == main
        || list.as_ref().is_some_and(|p| !p.is_absolute())
    {
        return Err("usage");
    }
    Ok(Ask {
        customer: customer.clone(),
        test: test.clone(),
        main,
        list,
    })
}

fn sha256_hex(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

fn sha(b: &[u8]) -> Result<plan::Sha, Stop> {
    plan::Sha::new(&sha256_hex(b)).map_err(|_| unread("sha"))
}

/// What a site says it is (`sitecopy-about.php`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct About {
    pub core: String,
    pub prefix: String,
    pub db_version: String,
    pub siteurl: String,
    pub home: String,
    /// how many plugins are on; `None`: the setting does not read
    pub plugins_on: Option<u64>,
    pub users: u64,
    pub admins: u64,
    pub shop: u64,
    /// the acceptance plugin's folder is there
    pub accept: bool,
    pub db: String,
}

/// The one `{"about": …}` line, every member there and of its kind; anything else does not read.
pub fn about_of(out: &[u8]) -> Result<About, &'static str> {
    const BAD: &str = "about_unread";
    let body = out.strip_suffix(b"\n").ok_or(BAD)?;
    if body.contains(&b'\n') {
        return Err(BAD);
    }
    let v: serde_json::Value = serde_json::from_slice(body).map_err(|_| BAD)?;
    let o = v
        .as_object()
        .filter(|o| o.len() == 1)
        .and_then(|o| o.get("about"))
        .and_then(serde_json::Value::as_object)
        .filter(|a| a.len() == 12)
        .ok_or(BAD)?;
    let s = |k: &str| {
        o.get(k)
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
            .ok_or(BAD)
    };
    let n = |k: &str| o.get(k).and_then(serde_json::Value::as_u64).ok_or(BAD);
    let on = o
        .get("plugins_on")
        .and_then(serde_json::Value::as_i64)
        .ok_or(BAD)?;
    Ok(About {
        core: s("core")?,
        prefix: s("prefix")?,
        db_version: s("db_version")?,
        siteurl: s("siteurl")?,
        home: s("home")?,
        plugins_on: match on {
            -1 => None,
            n if n >= 0 => Some(n as u64),
            _ => return Err(BAD),
        },
        users: n("users")?,
        admins: n("admins")?,
        shop: n("shop")?,
        accept: o
            .get("accept")
            .and_then(serde_json::Value::as_bool)
            .ok_or(BAD)?,
        db: s("db")?,
        // "php" is read for its kind only: it is not part of the plan
    })
    .and_then(|a| s("php").map(|_| a))
}

/// `{"sum": {"<table>": {"n": N, "sha256": "<64 hex>"}}}` as the plan's `test_sum`.
pub fn sum_of(out: &[u8]) -> Result<BTreeMap<String, plan::Part>, &'static str> {
    const BAD: &str = "sum_unread";
    let body = out.strip_suffix(b"\n").ok_or(BAD)?;
    let one_line = !body.contains(&b'\n');
    if !one_line {
        return Err(BAD);
    }
    let v: serde_json::Value = serde_json::from_slice(body).map_err(|_| BAD)?;
    let o = v
        .as_object()
        .filter(|o| o.len() == 1)
        .and_then(|o| o.get("sum"))
        .and_then(serde_json::Value::as_object)
        .ok_or(BAD)?;
    let mut out = BTreeMap::new();
    for (t, p) in o {
        let p = p.as_object().filter(|p| p.len() == 2).ok_or(BAD)?;
        let n = p.get("n").and_then(serde_json::Value::as_u64).ok_or(BAD)?;
        let h = p
            .get("sha256")
            .and_then(serde_json::Value::as_str)
            .ok_or(BAD)?;
        let sha256 = plan::Sha::new(h).map_err(|_| BAD)?;
        out.insert(t.clone(), plan::Part { n, sha256 });
    }
    Ok(out)
}

/// The PHP's own words for why it stopped (`c_stop`), each to a code of this program's; a word
/// not here is the site's, never repeated.
const PHP_STOPS: [(&str, &str); 18] = [
    ("no_database", "site_no_database"),
    ("no_read_only", "site_no_read_only"),
    ("not_single_site", "site_not_single"),
    ("query_failed", "site_query_failed"),
    ("too_deep", "site_value_too_deep"),
    ("encode", "site_value_unread"),
    ("list_unread", "list_unread"),
    ("list_way_unknown", "list_unread"),
    ("table_of_another_kind", "main_table_of_another_kind"),
    ("table_not_on_list", "main_table_not_on_list"),
    ("tables_missing", "main_tables_missing"),
    ("post_type_not_on_list", "main_post_type_not_on_list"),
    ("people_things", "main_has_peoples_things"),
    ("option_not_as_list", "main_option_not_as_list"),
    ("config_unread", "site_config_unread"),
    ("table_name_unread", "site_sum_unread"),
    ("table_unread", "site_sum_unread"),
    ("table_not_read_whole", "site_sum_unread"),
];

/// A PHP part's answer: a `STOP <word>` line ends it as a check that did not hold.
fn php_said(out: &[u8]) -> Result<&[u8], Stop> {
    let last = out
        .strip_suffix(b"\n")
        .map(|b| b.rsplit(|&c| c == b'\n').next().unwrap_or(b))
        .unwrap_or_default();
    match last.strip_prefix(b"STOP ") {
        Some(w) => Err(check(
            PHP_STOPS
                .iter()
                .find(|(said, _)| said.as_bytes() == w)
                .map_or("site_stopped", |(_, c)| c),
        )),
        None => Ok(out),
    }
}

fn php(
    host: &mut dyn CopyHost,
    site: &Site,
    part: Part,
    input: &[u8],
    cap: u64,
) -> Result<Vec<u8>, Stop> {
    let ran = host
        .run(site, Step::Php(part), input, cap)
        .map_err(|()| unread("site_unread"))?;
    php_said(&ran.0)?;
    Ok(ran.0)
}

fn site_of(rows: &[crate::gate::Ct], code: &str) -> Result<Site, Stop> {
    let c = rows
        .iter()
        .find(|c| c.code == code)
        .ok_or(check("site_not_theirs"))?;
    if c.mark != crate::gate::Mark::Live {
        return Err(check("site_not_live"));
    }
    Ok(Site {
        code: c.code.clone(),
        ct: c.vmid,
        site: c.site.clone(),
        domain: c.domain.clone(),
    })
}

/// The two sites say the same WordPress, and each its own address (COPY r6 `checks_copy`).
fn same_wordpress(main: &About, test: &About, m: &Site, t: &Site) -> Result<(), Stop> {
    let at =
        |a: &About, s: &Site| a.siteurl == format!("https://{}", s.domain) && a.home == a.siteurl;
    if !at(main, m) || !at(test, t) {
        return Err(check("site_address_not_its_own"));
    }
    if main.core.is_empty()
        || (&main.core, &main.prefix, &main.db_version)
            != (&test.core, &test.prefix, &test.db_version)
    {
        return Err(check("wordpress_not_the_same"));
    }
    Ok(())
}

/// The test site is empty (the install sheet's `EMPTY 0 0 0`) and holds nothing of the
/// acceptance (`no_acceptance_plugin`: STEPS r3 step 0 stands on it, aeb5c).
fn test_empty(test: &About) -> Result<(), Stop> {
    if test.accept {
        return Err(check("acceptance_plugin_there"));
    }
    let on = test.plugins_on.ok_or(check("test_plugins_unread"))?;
    if test.users.saturating_sub(test.admins) != 0 || on != 0 || test.shop != 0 {
        return Err(check("test_not_empty"));
    }
    Ok(())
}

/// The test site's database client and its trial export and query (DESIGN r2 §1): a plan is
/// written only when the export said something and the query read 1 (aeb5c / afb95 1c L1, here
/// before any plan is made, not only when one is read back).
fn trial(host: &mut dyn CopyHost, test: &Site) -> Result<(u64, u64), Stop> {
    host.run(test, Step::Client, b"", SMALL_MAX)
        .map_err(|()| check("no_db_client"))?;
    let dump = host
        .run(test, Step::TryExport, b"", DUMP_MAX)
        .map_err(|()| check("try_export_failed"))?;
    let bytes = dump.0.len() as u64;
    if bytes == 0 {
        return Err(check("try_export_empty"));
    }
    let q = host
        .run(test, Step::TryQuery, b"", SMALL_MAX)
        .map_err(|()| check("try_query_failed"))?;
    if q.0 != b"1\n" {
        return Err(check("try_query_not_one"));
    }
    Ok((bytes, 1))
}

/// The plan, made from what is read now; nothing is changed.
pub fn make(host: &mut dyn CopyHost, ask: &Ask) -> Result<plan::Plan, Stop> {
    let path = ask
        .list
        .clone()
        .unwrap_or_else(|| Path::new(LISTS).join(format!("{}.json", ask.test)));
    let list_text = host.list(&path).ok_or(unread("list_unread"))?;
    let lst = list::parse(&list_text).map_err(check)?;
    let table = host.sites(&ask.customer).ok_or(unread("table_unread"))?;
    let (main, test) = (site_of(&table, &ask.main)?, site_of(&table, &ask.test)?);
    // the test site is a stage site ready for a copy; the main site is none
    match crate::site_push_plan::stage_marker(host.marker(&test.code).as_deref()) {
        Some(false) => {}
        Some(true) => return Err(check("test_guard_on")),
        None => return Err(check("test_no_marker")),
    }
    if host.marker(&main.code).is_some() {
        return Err(check("main_is_a_stage_site"));
    }
    let main_about = about_of(&php(host, &main, Part::About, b"", SMALL_MAX)?).map_err(unread)?;
    let test_about = about_of(&php(host, &test, Part::About, b"", SMALL_MAX)?).map_err(unread)?;
    same_wordpress(&main_about, &test_about, &main, &test)?;
    test_empty(&test_about)?;
    let (try_dump_bytes, try_query) = trial(host, &test)?;
    let test_sum = sum_of(&php(host, &test, Part::Sum, b"", SMALL_MAX)?).map_err(unread)?;
    // the main site, read once (DESIGN r2 §3): what is hashed and searched is what would go
    let read_out = host
        .run(
            &main,
            Step::Php(Part::Read),
            list_text.as_bytes(),
            plan::MAX_ROWS_BYTES,
        )
        .map_err(|()| check("main_rows_too_big_or_unread"))?;
    php_said(&read_out.0)?;
    let rows = rows::read(&read_out.0, &lst).map_err(check)?;
    let metas: Vec<attach::Meta<'_>> = rows
        .meta
        .iter()
        .map(|m| attach::Meta {
            table: m.table,
            key: m.key.expose(),
            value: &m.value,
        })
        .collect();
    let att = attach::att_files(&metas).map_err(check)?;
    let found = host
        .run(&main, Step::Find, b"", FIND_MAX)
        .map_err(|()| unread("main_files_unread"))?;
    // aeb5c s2 N1: a wp-content that is itself a link gives find nothing (it does not follow
    // where it starts); a site always has files there, so nothing found is not read
    if found.0.is_empty() {
        return Err(unread("main_files_unread"));
    }
    let picked = pick::pick(&found.0, &lst, &att).map_err(check)?;
    let mut names = Vec::new();
    for n in picked.go.keys() {
        names.extend_from_slice(n);
        names.push(0);
    }
    let archive = host
        .run(&main, Step::Tar(&names), b"", plan::MAX_TAR_BYTES)
        .map_err(|()| check("main_files_too_big_or_unread"))?;
    let files_bytes = tar::check(&archive.0, &picked.go).map_err(check)?;
    let key_lines = php(host, &main, Part::Keys, b"", KEYS_MAX)?;
    let key_text = std::str::from_utf8(&key_lines).map_err(|_| unread("keys_do_not_read"))?;
    let known = keys::read(key_text, &lst).map_err(check)?;
    let places = rows.places().map_err(check)?;
    let mut look: Vec<(&str, &[u8])> = places
        .iter()
        .map(|(k, v)| (k.as_str(), v.expose()))
        .collect();
    look.push(("files", &archive.0));
    if !keys::hits(&known, &look).is_empty() {
        return Err(check("key_in_what_would_go"));
    }
    // room for what is held and what is kept (COPY r6 checks_copy)
    let size = files_bytes + read_out.0.len() as u64;
    let free = host
        .run(&test, Step::Free, b"", SMALL_MAX)
        .map_err(|()| unread("test_free_unread"))?;
    let ct_free = std::str::from_utf8(&free.0)
        .ok()
        .and_then(crate::site_push_host::free_of)
        .ok_or(unread("test_free_unread"))?
        .saturating_mul(1024);
    let room = host.room().map_err(|()| unread("host_room_unread"))?;
    const GIB: u64 = 1 << 30;
    if ct_free < 3 * size + GIB || room.host < 2 * size + 4 * GIB || room.mem < 5 * size + 2 * GIB {
        return Err(check("too_little_room"));
    }
    let mut main_parts = BTreeMap::new();
    for (t, lines) in &rows.lines {
        let mut h = Sha256::new();
        for l in lines {
            h.update(l);
            h.update(b"\n");
        }
        let hex: String = h.finalize().iter().map(|x| format!("{x:02x}")).collect();
        main_parts.insert(
            t.clone(),
            plan::Part {
                n: lines.len() as u64,
                sha256: plan::Sha::new(&hex).map_err(|_| unread("sha"))?,
            },
        );
    }
    let mut left = rows.left.clone();
    for (k, n) in &picked.left {
        *left.entry(k.clone()).or_default() += n;
    }
    let p = plan::Plan {
        test: ask.test.clone(),
        main_code: ask.main.clone(),
        main_ct: u64::from(main.ct),
        test_ct: u64::from(test.ct),
        main_wp: main_about.core,
        test_wp: test_about.core,
        main_db: main_about.db,
        test_db: test_about.db,
        try_dump_bytes,
        try_query,
        program: env!("CARGO_PKG_VERSION").to_owned(),
        list_sha256: sha(list_text.as_bytes())?,
        main: main_parts,
        files: plan::Part {
            n: picked.go.len() as u64,
            sha256: sha(&archive.0)?,
        },
        files_bytes,
        test_sum,
        left,
        exempt: known.exempt.clone(),
        keys: known.found.len() as u64,
        constants: known.constants as u64,
        max_rows_bytes: plan::MAX_ROWS_BYTES,
        max_tar_bytes: plan::MAX_TAR_BYTES,
    };
    // the plan this host writes is one the same reader takes, or none is written
    plan::parse(&p.to_json()).map_err(|_| unread("plan_does_not_read"))?;
    Ok(p)
}

/// The argv of `step` in `site`'s container, as the site's account.
pub fn argv(site: &Site, step: Step<'_>) -> Vec<String> {
    let path = format!("--path=/var/www/{}", site.site);
    let wp = |rest: &[&str]| -> Vec<String> {
        let mut v = vec![
            crate::site_push_host::WP_CLI,
            "--skip-packages",
            "--skip-plugins",
            "--skip-themes",
            path.as_str(),
        ];
        v.extend_from_slice(rest);
        crate::site_push_host::in_site(site.ct, &site.site, &v)
    };
    let content = format!("/var/www/{}/wp-content", site.site);
    let dir = format!("/var/www/{}", site.site);
    match step {
        Step::Php(part) => {
            let code = part.code();
            wp(&["eval", code.as_str(), "--skip-wordpress"])
        }
        Step::Find => crate::site_push_host::in_site(
            site.ct,
            &site.site,
            &["find", &content, "-mindepth", "1", "-printf", "%y %s %P\\0"],
        ),
        // afb95 s2 C1: no -h, so a symbolic link is a link and tar::check stops on it. C2 (afb95
        // 12-12): a symbolic link, a device, `..` or an absolute path stops at 30; a hard link is
        // taken as its content (`--hard-dereference`), bounded by what the site's user may read.
        Step::Tar(_) => crate::site_push_host::in_site(
            site.ct,
            &site.site,
            &[
                "tar",
                "-C",
                &content,
                "--format=gnu",
                "--no-recursion",
                "--hard-dereference",
                "--owner=0",
                "--group=0",
                "--numeric-owner",
                "--mode=0644",
                "--mtime=@0",
                "--null",
                "--verbatim-files-from",
                "-T",
                "-",
                "-cf",
                "-",
            ],
        ),
        Step::Client => crate::site_push_host::in_site(
            site.ct,
            &site.site,
            &[
                "sh",
                "-c",
                "command -v mariadb-dump || command -v mysqldump",
            ],
        ),
        Step::TryExport => wp(&["db", "export", "-", "--no-data"]),
        Step::TryQuery => wp(&["db", "query", "SELECT 1", "--skip-column-names"]),
        Step::Free => crate::site_push_host::in_site(site.ct, &site.site, &["df", "-Pk", &dir]),
    }
}

/// The input a step takes: the names to pack, or what the caller gave.
fn input_of<'a>(step: Step<'a>, given: &'a [u8]) -> &'a [u8] {
    match step {
        Step::Tar(names) => names,
        _ => given,
    }
}

/// The host.
#[cfg(unix)]
pub struct HostCopy;

#[cfg(unix)]
impl CopyHost for HostCopy {
    fn sites(&mut self, customer: &str) -> Option<Vec<crate::gate::Ct>> {
        crate::gate::own_table(
            Path::new(crate::site_operation_worker::TABLES),
            customer,
            crate::gate::TableRule::host(0),
        )
        .map(|(mine, _)| mine)
    }

    fn marker(&mut self, code: &str) -> Option<String> {
        let p = crate::site_push_plan::marker_path(Path::new("/etc/ez2"), code);
        aib_cloud_host::site_operation_proof::read_host_policy(&p, 0, 64)
    }

    fn list(&mut self, path: &Path) -> Option<String> {
        aib_cloud_host::site_operation_proof::read_host_policy(path, 0, LIST_MAX)
    }

    fn run(&mut self, site: &Site, step: Step<'_>, input: &[u8], cap: u64) -> Result<Ran, ()> {
        let a = argv(site, step);
        let max = usize::try_from(cap).map_err(|_| ())?;
        match crate::probe::run_bytes_input(
            &mut crate::site_push_host::command(&a),
            std::time::Duration::from_secs(STEP_SECS),
            max,
            input_of(step, input),
        ) {
            Ok((out, false)) => Ok(Ran(out)),
            // more than the cap, a time out, an exit other than 0: never read in part
            Ok((_, true)) | Err(_) => Err(()),
        }
    }

    // statvfs field types differ by platform (fsblkcnt_t / c_ulong), as site_push_host's
    #[allow(clippy::useless_conversion)]
    fn room(&mut self) -> Result<Room, ()> {
        let s = nix::sys::statvfs::statvfs(Path::new("/root")).map_err(|_| ())?;
        let host = u64::from(s.blocks_available()).saturating_mul(u64::from(s.fragment_size()));
        let info = std::fs::read_to_string("/proc/meminfo").map_err(|_| ())?;
        let kib = info
            .lines()
            .find_map(|l| l.strip_prefix("MemAvailable:"))
            .and_then(|r| r.trim().strip_suffix(" kB"))
            .and_then(|n| n.trim().parse::<u64>().ok())
            .ok_or(())?;
        Ok(Room {
            host,
            mem: kib.saturating_mul(1024),
        })
    }
}

/// `site copy-main …`: the plan on standard output, or one fixed word on standard error.
#[cfg(unix)]
pub fn cmd(args: &[String]) -> Result<u8, String> {
    let ask = match parse(args) {
        Ok(a) => a,
        Err(w) => {
            eprintln!("{w}");
            return Ok(EXIT_USE);
        }
    };
    match make(&mut HostCopy, &ask) {
        Ok(p) => {
            println!("{}", p.to_json());
            Ok(0)
        }
        Err(s) => {
            eprintln!("{}", s.code);
            Ok(s.exit)
        }
    }
}

#[cfg(test)]
mod tests;
