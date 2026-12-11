// SPDX-License-Identifier: Apache-2.0
//! `site copy-main --plan` on a fake host: every check stops with its own word and exit code, the
//! main site is read once, the plan reads back, and no value of a site is ever printed.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::gate::{Ct, Mark};
use serde_json::{json, Value};
use std::collections::HashMap;

/// A site check: its name, what is changed in the fake host, the word, the exit.
type SiteCase = (&'static str, Box<dyn Fn(&mut Fake)>, &'static str, u8);
/// A trial: its name, the step, what the step says, the word.
type TrialCase = (
    &'static str,
    &'static str,
    Result<&'static [u8], ()>,
    &'static str,
);

const MAIN: &str = "main0001";
const TEST: &str = "test0001";
/// A value of the main site that must never be printed (DESIGN r2 §4: one in each kind of place).
const UNIQUE: &str = "Zx9UniqueValueQ7";

fn b(s: &str) -> String {
    String::from_utf8(aib_cloud::sitecopy::b64::encode(s.as_bytes())).unwrap()
}

fn list() -> Value {
    json!({
        "format": "ez2-stage-copy-list-1", "filled": true,
        "tables": {}, "tables_shape_only": [], "tables_left": ["users", "usermeta", "comments", "commentmeta", "links"],
        "tables_must_be_empty": [],
        "post_types": ["post", "page", "attachment"], "post_types_left": ["revision"],
        "order_types": ["shop_order"], "taxonomies": ["category"],
        "postmeta": {"_wp_attached_file": "plain", "_wp_attachment_metadata": ["file", "sizes.*.file"]},
        "termmeta": {},
        "options": {"blogname": "plain"},
        "plugins": ["fluentform"], "plugins_left": [], "plugins_on": ["fluentform/fluentform.php"],
        "themes": ["blocksy"], "themes_left": [], "uploads": [], "uploads_ends": ["png"],
        "keys_at_least": 1, "constants_at_least": 1,
        "keys_not_from": []
    })
}

/// One GNU archive of these files, as the host's tar writes it (mode 0644, owner 0, time 0).
fn gnu_tar(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    for (name, data) in files {
        let mut h = [0u8; 512];
        h[..name.len()].copy_from_slice(name.as_bytes());
        h[100..108].copy_from_slice(b"0000644\0");
        h[108..116].copy_from_slice(b"0000000\0");
        h[116..124].copy_from_slice(b"0000000\0");
        h[124..136].copy_from_slice(format!("{:011o}\0", data.len()).as_bytes());
        h[136..148].copy_from_slice(b"00000000000\0");
        h[156] = b'0';
        h[257..265].copy_from_slice(b"ustar  \0");
        h[148..156].copy_from_slice(b"        ");
        let sum: u32 = h.iter().map(|&c| u32::from(c)).sum();
        h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        out.extend_from_slice(&h);
        out.extend_from_slice(data);
        out.resize(out.len().div_ceil(512) * 512, 0);
    }
    out.resize(out.len() + 1024, 0);
    out
}

/// The main site's files: (find's kind, path under wp-content, content).
fn files() -> Vec<(u8, &'static str, Vec<u8>)> {
    vec![
        (b'd', "plugins", vec![]),
        (b'd', "plugins/fluentform", vec![]),
        (
            b'f',
            "plugins/fluentform/fluentform.php",
            b"<?php // Plugin Name: F".to_vec(),
        ),
        (b'd', "themes", vec![]),
        (b'd', "themes/blocksy", vec![]),
        (
            b'f',
            "themes/blocksy/style.css",
            format!("/* {UNIQUE}-file */").into_bytes(),
        ),
        (b'd', "uploads", vec![]),
        (b'd', "uploads/2026", vec![]),
        (b'd', "uploads/2026/12", vec![]),
        (b'f', "uploads/2026/12/a.png", b"PNG".to_vec()),
    ]
}

fn find_out(fs: &[(u8, &str, Vec<u8>)]) -> Vec<u8> {
    let mut o = Vec::new();
    for (k, p, d) in fs {
        o.extend_from_slice(format!("{} {} {p}", char::from(*k), d.len()).as_bytes());
        o.push(0);
    }
    o
}

fn lines(v: &[Value]) -> Vec<u8> {
    let mut o = Vec::new();
    for l in v {
        o.extend_from_slice(l.to_string().as_bytes());
        o.push(b'\n');
    }
    o
}

fn about(domain: &str) -> Value {
    json!({"about": {"core": "6.8.1", "prefix": "wp_", "db_version": "60421",
        "siteurl": format!("https://{domain}"), "home": format!("https://{domain}"),
        "plugins_on": 0, "users": 1, "admins": 1, "shop": 0, "accept": false,
        "php": "8.5.0", "db": "11.8.2-MariaDB-1"}})
}

/// The rows read.php writes for the main site: a page, its picture's two rows, the site's name.
fn read_lines() -> Vec<Value> {
    vec![
        json!({"t": "posts", "r": {"ID": b("3"), "post_title": b("Hello"), "post_parent": b("0")}}),
        json!({"t": "postmeta", "r": {"meta_id": b("7"), "post_id": b("4"), "meta_key": b("_wp_attached_file"),
            "meta_value": b("2026/12/a.png")}, "v": {"s": b("2026/12/a.png")}}),
        json!({"t": "postmeta", "r": {"meta_id": b("8"), "post_id": b("4"), "meta_key": b("_wp_attachment_metadata"),
            "meta_value": b(&format!("a:1:{{s:4:\"note\";s:16:\"{UNIQUE}\";}}"))},
            "v": {"a": [[{"k": b("note")}, {"s": b(UNIQUE)}]]}}),
        json!({"t": "options", "r": {"option_name": b("blogname"), "option_value": b("Shop"), "autoload": b("yes")}}),
        json!({"end": {"posts": 1, "postmeta": 2, "options": 1}, "left": [b("option secret_thing")]}),
    ]
}

/// What keys.php writes: one constant, the settings file it is in, a users row.
fn key_lines() -> Vec<Value> {
    vec![
        json!({"constant": b("DB_PASSWORD"), "s": b("Kq7-pass-word-Long")}),
        json!({"config": b("define('DB_PASSWORD', 'Kq7-pass-word-Long');")}),
        json!({"row": "option", "n": b("blogname"), "raw": b("Shop")}),
        json!({"users": [b(&format!("$P$B{UNIQUE}pw")), b(&format!("{UNIQUE}act")), b("a@shop.example")]}),
        json!({"end": {"constants": 1, "rows": 1, "users": 1}}),
    ]
}

fn sum() -> Value {
    json!({"sum": {"wp_options": {"n": 120, "sha256": "a".repeat(64)}, "wp_posts": {"n": 2, "sha256": "b".repeat(64)}}})
}

/// Which step, for the fake's answers and its count of what was run.
fn key(site: &Site, step: Step<'_>) -> String {
    let s = match step {
        Step::Php(p) => format!("php {p:?}"),
        Step::Find => "find".into(),
        Step::Tar(_) => "tar".into(),
        Step::Client => "client".into(),
        Step::TryExport => "export".into(),
        Step::TryQuery => "query".into(),
        Step::Free => "free".into(),
    };
    format!("{} {s}", site.code)
}

struct Fake {
    table: Option<Vec<Ct>>,
    markers: HashMap<String, String>,
    list: Option<String>,
    answers: HashMap<String, Result<Vec<u8>, ()>>,
    files: Vec<(u8, &'static str, Vec<u8>)>,
    /// the archive the host's tar gives; `None`: made from `files` and the names asked
    archive: Option<Vec<u8>>,
    room: Result<Room, ()>,
    ran: Vec<String>,
    /// what each step was handed on its standard input
    fed: HashMap<String, Vec<u8>>,
}

impl Fake {
    fn new() -> Fake {
        let ct = |code: &str, vmid, site: &str, domain: &str| Ct {
            code: code.into(),
            vmid,
            site: site.into(),
            domain: domain.into(),
            mark: Mark::Live,
        };
        let mut answers = HashMap::new();
        let mut put = |k: &str, v: Vec<u8>| {
            answers.insert(k.to_owned(), Ok(v));
        };
        put(
            &format!("{MAIN} php About"),
            lines(&[about("shop.example.com")]),
        );
        put(
            &format!("{TEST} php About"),
            lines(&[about("test.shop.example.com")]),
        );
        put(
            &format!("{TEST} client"),
            b"/usr/bin/mariadb-dump\n".to_vec(),
        );
        put(
            &format!("{TEST} export"),
            b"-- MariaDB dump\nCREATE TABLE x;\n".to_vec(),
        );
        put(&format!("{TEST} query"), b"1\n".to_vec());
        put(&format!("{TEST} php Sum"), lines(&[sum()]));
        put(&format!("{MAIN} php Read"), lines(&read_lines()));
        put(&format!("{MAIN} php Keys"), lines(&key_lines()));
        put(
            &format!("{TEST} free"),
            b"Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/x 900000000 1 800000000 1% /\n"
                .to_vec(),
        );
        Fake {
            table: Some(vec![
                ct(MAIN, 101, "s-main01", "shop.example.com"),
                ct(TEST, 102, "s-test01", "test.shop.example.com"),
            ]),
            markers: HashMap::from([(TEST.to_owned(), "guard no\n".to_owned())]),
            list: Some(list().to_string()),
            answers,
            files: files(),
            archive: None,
            room: Ok(Room {
                host: 1 << 40,
                mem: 1 << 40,
            }),
            ran: Vec::new(),
            fed: HashMap::new(),
        }
    }

    fn say(mut self, k: &str, v: Result<&[u8], ()>) -> Fake {
        self.answers.insert(k.to_owned(), v.map(<[u8]>::to_vec));
        self
    }

    fn count(&self, k: &str) -> usize {
        self.ran.iter().filter(|r| *r == k).count()
    }
}

impl CopyHost for Fake {
    fn sites(&mut self, customer: &str) -> Option<Vec<Ct>> {
        assert_eq!(customer, "acme");
        self.table.clone()
    }

    fn marker(&mut self, code: &str) -> Option<String> {
        self.markers.get(code).cloned()
    }

    fn list(&mut self, path: &Path) -> Option<String> {
        assert_eq!(path, Path::new("/etc/ez2/stage-copy-lists/test0001.json"));
        self.list.clone()
    }

    fn run(&mut self, site: &Site, step: Step<'_>, input: &[u8], _cap: u64) -> Result<Ran, ()> {
        let k = key(site, step);
        self.ran.push(k.clone());
        self.fed.insert(k.clone(), input_of(step, input).to_vec());
        match step {
            Step::Find if !self.answers.contains_key(&k) => Ok(Ran(find_out(&self.files))),
            Step::Tar(names) if !self.answers.contains_key(&k) => {
                if let Some(a) = &self.archive {
                    return Ok(Ran(a.clone()));
                }
                let asked: Vec<&[u8]> =
                    names.split(|&c| c == 0).filter(|n| !n.is_empty()).collect();
                let picked: Vec<(&str, &[u8])> = self
                    .files
                    .iter()
                    .filter(|(_, p, _)| asked.contains(&p.as_bytes()))
                    .map(|(_, p, d)| (*p, d.as_slice()))
                    .collect();
                Ok(Ran(gnu_tar(&picked)))
            }
            _ => self.answers.get(&k).cloned().unwrap_or(Err(())).map(Ran),
        }
    }

    fn room(&mut self) -> Result<Room, ()> {
        self.room
    }
}

fn ask() -> Ask {
    parse(&["acme", TEST, "--main", MAIN, "--plan"].map(String::from)).unwrap()
}

/// The word a plan stopped with; a plan made where it must stop is this marker, so the assert
/// that reads it fails at its own line and with its own reason (afb95 / aeb5c knife N1).
const PLAN_MADE: Stop = Stop {
    code: "plan_made_where_it_must_stop",
    exit: 0,
};

fn stop(f: &mut Fake) -> Stop {
    make(f, &ask()).err().unwrap_or(PLAN_MADE)
}

#[test]
fn a_plan_is_made_from_both_sites_and_reads_back() {
    let mut f = Fake::new();
    let p = make(&mut f, &ask()).unwrap();
    assert_eq!((p.test.as_str(), p.main_code.as_str()), (TEST, MAIN));
    assert_eq!((p.main_ct, p.test_ct), (101, 102));
    assert_eq!(
        (p.main_wp.as_str(), p.main_db.as_str()),
        ("6.8.1", "11.8.2-MariaDB-1")
    );
    assert_eq!(p.try_query, 1, "reason: plan_try_query_one");
    assert!(p.try_dump_bytes > 0, "reason: plan_try_dump_some");
    assert_eq!(p.files.n, 3, "reason: plan_files_picked");
    let bytes: usize = files().iter().map(|(_, _, d)| d.len()).sum();
    assert_eq!(p.files_bytes, bytes as u64, "reason: plan_files_bytes");
    // the constant and the three fields of the users row
    assert_eq!((p.keys, p.constants), (4, 1), "reason: plan_keys_counted");
    let tables: Vec<(&str, u64)> = p.main.iter().map(|(k, v)| (k.as_str(), v.n)).collect();
    assert_eq!(tables, [("options", 1), ("postmeta", 2), ("posts", 1)]);
    assert_eq!(
        p.left.get("option secret_thing"),
        Some(&1),
        "reason: plan_left_rows"
    );
    assert_eq!(p.test_sum.len(), 2);
    assert_eq!(
        p.list_sha256.as_str(),
        sha256_hex(list().to_string().as_bytes())
    );
    // the plan is one the same reader takes, word for word
    assert_eq!(
        plan::parse(&p.to_json()).unwrap(),
        p,
        "reason: plan_reads_back"
    );
}

#[test]
fn the_same_sites_give_the_same_plan() {
    // aeb5c design r2 L1: unchanged sites, the same hashes, or every apply would stop at 30
    let a = make(&mut Fake::new(), &ask()).unwrap();
    let a2 = make(&mut Fake::new(), &ask()).unwrap();
    assert_eq!(a.to_json(), a2.to_json(), "reason: plan_same_twice");
    assert!(plan::same(&a, &a2).is_ok());
    // one row changed, its count the same: the hash says so
    let mut f = Fake::new();
    let mut r = read_lines();
    r[0]["r"]["post_title"] = json!(b("Hellp"));
    f = f.say(&format!("{MAIN} php Read"), Ok(&lines(&r)));
    let c = make(&mut f, &ask()).unwrap();
    assert_eq!(
        plan::same(&a, &c),
        Err("main_changed_same_counts"),
        "reason: plan_row_hash"
    );
}

#[test]
fn the_main_site_is_read_once_and_the_test_site_only_looked_at() {
    // DESIGN r2 §3: what is hashed and searched is what was read, one reading of each
    let mut f = Fake::new();
    make(&mut f, &ask()).unwrap();
    for k in ["php Read", "find", "tar", "php Keys", "php About"] {
        assert_eq!(f.count(&format!("{MAIN} {k}")), 1, "{k}");
    }
    let main_steps: Vec<&String> = f.ran.iter().filter(|r| r.starts_with(MAIN)).collect();
    assert_eq!(main_steps.len(), 5, "reason: main_read_once {main_steps:?}");
    // read.php is handed the list itself; the archive is asked for the picked names, sorted
    assert_eq!(
        f.fed[&format!("{MAIN} php Read")],
        list().to_string().into_bytes()
    );
    assert_eq!(
        f.fed[&format!("{MAIN} tar")],
        b"plugins/fluentform/fluentform.php\0themes/blocksy/style.css\0uploads/2026/12/a.png\0"
    );
    // the test site: what it is, its client, its trial, its sum, its room; nothing else
    let test_steps: Vec<String> = f
        .ran
        .iter()
        .filter_map(|r| r.strip_prefix(&format!("{TEST} ")).map(str::to_owned))
        .collect();
    assert_eq!(
        test_steps,
        ["php About", "client", "export", "query", "php Sum", "free"]
    );
}

#[test]
fn each_site_check_stops_with_its_word() {
    let cases: Vec<SiteCase> = vec![
        (
            "no marker",
            Box::new(|f: &mut Fake| {
                f.markers.clear();
            }),
            "test_no_marker",
            30,
        ),
        (
            "guard yes",
            Box::new(|f: &mut Fake| {
                f.markers.insert(TEST.into(), "guard yes\n".into());
            }),
            "test_guard_on",
            30,
        ),
        (
            "odd marker",
            Box::new(|f: &mut Fake| {
                f.markers.insert(TEST.into(), "guard no".into());
            }),
            "test_no_marker",
            30,
        ),
        (
            "main a stage",
            Box::new(|f: &mut Fake| {
                f.markers.insert(MAIN.into(), "guard no\n".into());
            }),
            "main_is_a_stage_site",
            30,
        ),
        (
            "not theirs",
            Box::new(|f: &mut Fake| {
                f.table.as_mut().unwrap().remove(1);
            }),
            "site_not_theirs",
            30,
        ),
        (
            "not live",
            Box::new(|f: &mut Fake| {
                f.table.as_mut().unwrap()[0].mark = Mark::Waiting;
            }),
            "site_not_live",
            30,
        ),
        (
            "no table",
            Box::new(|f: &mut Fake| {
                f.table = None;
            }),
            "table_unread",
            3,
        ),
        (
            "no list",
            Box::new(|f: &mut Fake| {
                f.list = None;
            }),
            "list_unread",
            3,
        ),
        (
            "list not filled",
            Box::new(|f: &mut Fake| {
                let mut l = list();
                l["filled"] = json!(false);
                f.list = Some(l.to_string());
            }),
            "list_not_filled",
            30,
        ),
    ];
    for (what, change, code, exit) in cases {
        let mut f = Fake::new();
        change(&mut f);
        assert_eq!(stop(&mut f), Stop { code, exit }, "{what}");
        // nothing of either site was read past where it stopped
        assert!(f.ran.iter().all(|r| !r.ends_with("php Read")), "{what}");
    }
}

fn with_about(site: &str, edit: impl Fn(&mut Value)) -> Fake {
    let mut a = about(if site == MAIN {
        "shop.example.com"
    } else {
        "test.shop.example.com"
    });
    edit(&mut a["about"]);
    Fake::new().say(&format!("{site} php About"), Ok(&lines(&[a])))
}

#[test]
fn what_each_site_says_it_is_must_hold() {
    let cases: Vec<(&str, Fake, &str, u8)> = vec![
        (
            "core differs",
            with_about(MAIN, |a| a["core"] = json!("6.8.2")),
            "wordpress_not_the_same",
            30,
        ),
        (
            "prefix differs",
            with_about(TEST, |a| a["prefix"] = json!("x_")),
            "wordpress_not_the_same",
            30,
        ),
        (
            "no core",
            with_about(MAIN, |a| a["core"] = json!("")),
            "wordpress_not_the_same",
            30,
        ),
        (
            "address",
            with_about(TEST, |a| a["siteurl"] = json!("https://shop.example.com")),
            "site_address_not_its_own",
            30,
        ),
        (
            "home",
            with_about(MAIN, |a| a["home"] = json!("http://shop.example.com")),
            "site_address_not_its_own",
            30,
        ),
        // no_acceptance_plugin (aeb5c: STEPS r3 step 0 stands on it)
        (
            "acceptance plugin",
            with_about(TEST, |a| a["accept"] = json!(true)),
            "acceptance_plugin_there",
            30,
        ),
        (
            "a person",
            with_about(TEST, |a| a["users"] = json!(2)),
            "test_not_empty",
            30,
        ),
        (
            "a plugin on",
            with_about(TEST, |a| a["plugins_on"] = json!(1)),
            "test_not_empty",
            30,
        ),
        (
            "a shop",
            with_about(TEST, |a| a["shop"] = json!(1)),
            "test_not_empty",
            30,
        ),
        (
            "plugins unread",
            with_about(TEST, |a| a["plugins_on"] = json!(-1)),
            "test_plugins_unread",
            30,
        ),
        (
            "a member more",
            with_about(TEST, |a| a["x"] = json!(1)),
            "about_unread",
            3,
        ),
        (
            "a member less",
            with_about(TEST, |a| {
                a.as_object_mut().unwrap().remove("php");
            }),
            "about_unread",
            3,
        ),
        (
            "users a text",
            with_about(TEST, |a| a["users"] = json!("0")),
            "about_unread",
            3,
        ),
    ];
    for (what, mut f, code, exit) in cases {
        assert_eq!(stop(&mut f), Stop { code, exit }, "{what}");
    }
    // the other side: the core missing on the main site but its address right stops all the same
    let mut f = with_about(MAIN, |a| {
        a["core"] = json!("");
    });
    let mut t = about("test.shop.example.com");
    t["about"]["core"] = json!("");
    f = f.say(&format!("{TEST} php About"), Ok(&lines(&[t])));
    assert_eq!(
        stop(&mut f).code,
        "wordpress_not_the_same",
        "reason: no_core_on_both"
    );
}

#[test]
fn a_must_load_plugins_line_is_never_passed_over() {
    // afb95 s2 C5: PHP's every word is the site's; a line more is not read, it is not skipped
    let mut a = b"<!-- cache: hit -->\n".to_vec();
    a.extend_from_slice(&lines(&[about("test.shop.example.com")]));
    let mut f = Fake::new().say(&format!("{TEST} php About"), Ok(&a));
    assert_eq!(
        stop(&mut f),
        Stop {
            code: "about_unread",
            exit: 3
        }
    );
    let mut r = lines(&read_lines());
    r.splice(0..0, b"Deprecated: something\n".iter().copied());
    let mut f = Fake::new().say(&format!("{MAIN} php Read"), Ok(&r));
    assert_eq!(
        stop(&mut f),
        Stop {
            code: "rows_do_not_read",
            exit: 30
        }
    );
    let mut s = lines(&[sum()]);
    s.extend_from_slice(b"ok\n");
    let mut f = Fake::new().say(&format!("{TEST} php Sum"), Ok(&s));
    assert_eq!(
        stop(&mut f),
        Stop {
            code: "sum_unread",
            exit: 3
        }
    );
    // a blank line more: JSON alone would read past it, the one-line rule does not
    let mut a = b"\n".to_vec();
    a.extend_from_slice(&lines(&[about("test.shop.example.com")]));
    let mut f = Fake::new().say(&format!("{TEST} php About"), Ok(&a));
    assert_eq!(
        stop(&mut f).code,
        "about_unread",
        "reason: about_blank_line"
    );
    let mut s = lines(&[sum()]);
    s.extend_from_slice(b"\n");
    let mut f = Fake::new().say(&format!("{TEST} php Sum"), Ok(&s));
    assert_eq!(stop(&mut f).code, "sum_unread", "reason: sum_blank_line");
}

#[test]
fn a_wp_content_that_finds_nothing_is_not_read() {
    // aeb5c s2 N1: wp-content itself a link, find lists nothing under it
    let mut f = Fake::new().say(&format!("{MAIN} find"), Ok(&b""[..]));
    assert_eq!(
        stop(&mut f),
        Stop {
            code: "main_files_unread",
            exit: 3
        },
        "reason: find_nothing"
    );
    // and the same site with its files makes a plan
    assert!(make(&mut Fake::new(), &ask()).is_ok(), "reason: find_files");
}

#[test]
fn a_part_that_said_nothing_is_not_an_empty_site() {
    // afb95 s2 C5 (12-11): wp-config.php may exit(0) before a word; nothing said is unread
    for (site, part, code, exit) in [
        (MAIN, "php About", "about_unread", 3),
        (TEST, "php About", "about_unread", 3),
        (TEST, "php Sum", "sum_unread", 3),
        (MAIN, "php Read", "rows_not_read_whole", 30),
        (MAIN, "php Keys", "keys_not_read_whole", 30),
    ] {
        let mut f = Fake::new().say(&format!("{site} {part}"), Ok(&b""[..]));
        assert_eq!(
            stop(&mut f),
            Stop { code, exit },
            "reason: nothing_said {site} {part}"
        );
    }
}

#[test]
fn the_test_sites_client_and_trial_must_hold_before_a_plan_is_written() {
    // aeb5c / afb95 1c L1: the host stops here, not only the reader of the plan
    let cases: Vec<TrialCase> = vec![
        ("no client", "client", Err(()), "no_db_client"),
        ("export failed", "export", Err(()), "try_export_failed"),
        ("export empty", "export", Ok(&b""[..]), "try_export_empty"),
        ("query failed", "query", Err(()), "try_query_failed"),
        ("query 0", "query", Ok(&b"0\n"[..]), "try_query_not_one"),
        (
            "query 1 without its end",
            "query",
            Ok(&b"1"[..]),
            "try_query_not_one",
        ),
        ("query 11", "query", Ok(&b"11\n"[..]), "try_query_not_one"),
        (
            "query two lines",
            "query",
            Ok(&b"1\n1\n"[..]),
            "try_query_not_one",
        ),
    ];
    for (what, step, said, code) in cases {
        let mut f = Fake::new().say(&format!("{TEST} {step}"), said);
        assert_eq!(stop(&mut f), Stop { code, exit: 30 }, "{what}");
        assert!(
            f.ran
                .iter()
                .all(|r| !r.starts_with(MAIN) || r.ends_with("About")),
            "{what}"
        );
    }
}

#[test]
fn the_php_words_are_its_own_or_none() {
    let cases: Vec<(&str, &[u8], &str)> = vec![
        (
            "people",
            &b"STOP people_things\n"[..],
            "main_has_peoples_things",
        ),
        (
            "a table",
            &b"{\"t\":\"posts\",\"r\":{\"ID\":\"Mw==\"}}\nSTOP table_not_on_list\n"[..],
            "main_table_not_on_list",
        ),
        (
            "not as the list",
            &b"STOP option_not_as_list\n"[..],
            "main_option_not_as_list",
        ),
        // a word not of this program's: never repeated
        ("another word", &b"STOP sk_live_shown\n"[..], "site_stopped"),
        ("an odd word", &b"STOP \xff\n"[..], "site_stopped"),
    ];
    for (what, said, code) in cases {
        let mut f = Fake::new().say(&format!("{MAIN} php Read"), Ok(said));
        assert_eq!(stop(&mut f), Stop { code, exit: 30 }, "{what}");
    }
    // every word the PHP can say has its code (a new c_stop without one shows here)
    for php in [COMMON_PHP, READ_PHP, KEYS_PHP, ABOUT_PHP, SUM_PHP] {
        for w in php.split("c_stop( \"").skip(1) {
            let word = w.split('"').next().unwrap();
            assert!(
                PHP_STOPS.iter().any(|(s, _)| *s == word),
                "reason: php_stop_known {word}"
            );
        }
    }
}

#[test]
fn the_main_site_must_be_as_the_list_says() {
    let mut f = Fake::new().say(&format!("{MAIN} php Read"), Err(()));
    assert_eq!(
        stop(&mut f),
        Stop {
            code: "main_rows_too_big_or_unread",
            exit: 30
        }
    );
    let mut f = Fake::new().say(&format!("{MAIN} find"), Err(()));
    assert_eq!(
        stop(&mut f),
        Stop {
            code: "main_files_unread",
            exit: 3
        }
    );
    let mut f = Fake::new().say(&format!("{MAIN} tar"), Err(()));
    assert_eq!(
        stop(&mut f),
        Stop {
            code: "main_files_too_big_or_unread",
            exit: 30
        }
    );
    // a folder of the list missing
    let mut f = Fake::new();
    f.files.retain(|(_, p, _)| !p.starts_with("themes/blocksy"));
    assert_eq!(stop(&mut f).exit, 30, "reason: pick_stops");
    // a file grew between find and tar
    let mut f = Fake::new();
    let mut grown: Vec<(&str, Vec<u8>)> = f
        .files
        .iter()
        .filter(|(k, _, _)| *k == b'f')
        .map(|(_, p, d)| (*p, d.clone()))
        .collect();
    grown[0].1.push(b'!');
    let refs: Vec<(&str, &[u8])> = grown.iter().map(|(p, d)| (*p, d.as_slice())).collect();
    f.archive = Some(gnu_tar(&refs));
    assert_eq!(
        stop(&mut f),
        Stop {
            code: "file_changed_while_read",
            exit: 30
        }
    );
}

#[test]
fn a_link_in_the_archive_stops() {
    // afb95 s2 C1 / C2: tar is never told to follow a link; one in the archive stops the copy
    let mut f = Fake::new();
    let mut a = gnu_tar(&[
        (
            "plugins/fluentform/fluentform.php",
            b"<?php // Plugin Name: F",
        ),
        (
            "themes/blocksy/style.css",
            format!("/* {UNIQUE}-file */").as_bytes(),
        ),
        ("uploads/2026/12/a.png", b"PNG"),
    ]);
    // the picture as a link to the settings file
    let at = a.len() - 1024 - 1024;
    let mut h = [0u8; 512];
    h[..a[at..at + 100].len()].copy_from_slice(&a[at..at + 100]);
    h[100..108].copy_from_slice(b"0000644\0");
    h[108..124].copy_from_slice(b"0000000\x000000000\x00");
    h[124..136].copy_from_slice(b"00000000000\0");
    h[136..148].copy_from_slice(b"00000000000\0");
    h[156] = b'2';
    h[157..170].copy_from_slice(b"../wp-config\0");
    h[257..265].copy_from_slice(b"ustar  \0");
    h[148..156].copy_from_slice(b"        ");
    let sum: u32 = h.iter().map(|&c| u32::from(c)).sum();
    h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    a.truncate(at);
    a.extend_from_slice(&h);
    a.resize(a.len() + 1024, 0);
    f.archive = Some(a);
    assert_eq!(
        stop(&mut f),
        Stop {
            code: "tar_has_what_was_not_picked",
            exit: 30
        },
        "reason: tar_link_stops"
    );
    // and no argument of the archive's asks to follow one
    let site = Site {
        code: MAIN.into(),
        ct: 101,
        site: "s-main01".into(),
        domain: "shop.example.com".into(),
    };
    let t = argv(&site, Step::Tar(b""));
    assert!(
        !t.iter()
            .any(|w| w == "-h" || w == "--dereference" || w == "-L"),
        "reason: tar_no_follow"
    );
}

#[test]
fn a_known_key_in_what_would_go_stops() {
    // in a row
    let mut r = read_lines();
    r[0]["r"]["post_title"] = json!(b("see Kq7-pass-word-Long here"));
    let mut f = Fake::new().say(&format!("{MAIN} php Read"), Ok(&lines(&r)));
    assert_eq!(
        stop(&mut f),
        Stop {
            code: "key_in_what_would_go",
            exit: 30
        },
        "reason: key_in_row"
    );
    // in a file
    let mut f = Fake::new();
    f.files[2].2 = b"<?php // Kq7-pass-word-Long".to_vec();
    assert_eq!(
        stop(&mut f),
        Stop {
            code: "key_in_what_would_go",
            exit: 30
        },
        "reason: key_in_file"
    );
    // fewer keys than the list says
    let mut l = list();
    l["keys_at_least"] = json!(9);
    let mut f = Fake::new();
    f.list = Some(l.to_string());
    assert_eq!(
        stop(&mut f),
        Stop {
            code: "fewer_keys_than_expected",
            exit: 30
        }
    );
}

#[test]
fn too_little_room_stops() {
    for (what, room) in [
        (
            "host",
            Room {
                host: 1 << 20,
                mem: 1 << 40,
            },
        ),
        (
            "memory",
            Room {
                host: 1 << 40,
                mem: 1 << 20,
            },
        ),
    ] {
        let mut f = Fake::new();
        f.room = Ok(room);
        assert_eq!(
            stop(&mut f),
            Stop {
                code: "too_little_room",
                exit: 30
            },
            "{what}"
        );
    }
    let mut f = Fake::new().say(
        &format!("{TEST} free"),
        Ok(b"Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/x 9 1 9 1% /\n"),
    );
    assert_eq!(
        stop(&mut f),
        Stop {
            code: "too_little_room",
            exit: 30
        },
        "reason: ct_room"
    );
    let mut f = Fake::new();
    f.room = Err(());
    assert_eq!(
        stop(&mut f),
        Stop {
            code: "host_room_unread",
            exit: 3
        }
    );
    // the other side: just enough
    let mut f = Fake::new();
    f.room = Ok(Room {
        host: (4 << 30) + (1 << 20),
        mem: (2 << 30) + (1 << 20),
    });
    assert!(make(&mut f, &ask()).is_ok(), "reason: room_enough");
}

#[test]
fn no_value_of_a_site_is_ever_printed() {
    // DESIGN r2 §4: the unique value is in a meta row, a users row, an activation key and a file
    let mut outs: Vec<String> = Vec::new();
    let p = make(&mut Fake::new(), &ask()).unwrap();
    outs.push(p.to_json());
    outs.push(format!("{p:?}"));
    let mut fails: Vec<Fake> = vec![
        Fake::new().say(
            &format!("{MAIN} php Read"),
            Ok(format!("STOP {UNIQUE}\n").as_bytes()),
        ),
        Fake::new().say(
            &format!("{TEST} query"),
            Ok(format!("{UNIQUE}\n").as_bytes()),
        ),
        with_about(TEST, |a| a["siteurl"] = json!(UNIQUE)),
    ];
    let mut k = Fake::new();
    let mut r = read_lines();
    r[0]["r"]["post_title"] = json!(b(&format!("Kq7-pass-word-Long {UNIQUE}")));
    k = k.say(&format!("{MAIN} php Read"), Ok(&lines(&r)));
    fails.push(k);
    for mut f in fails {
        let s = stop(&mut f);
        assert_ne!(s, PLAN_MADE, "reason: value_case_stops");
        outs.push(s.code.to_owned());
        outs.push(format!("{s:?}"));
    }
    outs.push(format!("{:?}", Ran(UNIQUE.as_bytes().to_vec())));
    for o in &outs {
        assert!(
            !o.contains(UNIQUE) && !o.contains("Kq7"),
            "reason: value_printed {o}"
        );
    }
}

#[test]
fn the_words_of_the_command() {
    let a = |w: &[&str]| parse(&w.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
    assert_eq!(
        a(&["acme", TEST, "--main", MAIN, "--plan"]).unwrap().list,
        None
    );
    assert_eq!(
        a(&[
            "acme",
            TEST,
            "--plan",
            "--main",
            MAIN,
            "--list",
            "/etc/ez2/x.json"
        ])
        .unwrap()
        .list,
        Some(PathBuf::from("/etc/ez2/x.json"))
    );
    for bad in [
        &["acme", TEST, "--main", MAIN][..],
        &["acme", TEST, "--plan"],
        &["acme", TEST, "--main", TEST, "--plan"],
        &["acme", "TEST0001", "--main", MAIN, "--plan"],
        &["acme", "test001", "--main", MAIN, "--plan"],
        &["acme", TEST, "--main", MAIN, "--plan", "--plan"],
        &["acme", TEST, "--main", MAIN, "--plan", "--list", "x.json"],
        &["acme", TEST, "--main", MAIN, "--plan", "--more"],
        &["a cme", TEST, "--main", MAIN, "--plan"],
        &[TEST],
    ] {
        assert_eq!(a(bad), Err("usage"), "{bad:?}");
    }
    assert_eq!(
        a(&["acme", TEST, "--main", MAIN, "--apply", "p.json"]),
        Err("not_open_yet")
    );
    assert_eq!(
        a(&["acme", TEST, "--main", MAIN, "--undo", "--plan"]),
        Err("not_open_yet")
    );
}

#[test]
fn every_step_runs_as_the_site_in_its_container() {
    let site = Site {
        code: TEST.into(),
        ct: 102,
        site: "s-test01".into(),
        domain: "t.example".into(),
    };
    for step in [
        Step::Php(Part::About),
        Step::Php(Part::Read),
        Step::Find,
        Step::Tar(b"a\0"),
        Step::Client,
        Step::TryExport,
        Step::TryQuery,
        Step::Free,
    ] {
        let v = argv(&site, step);
        let head: Vec<&str> = v.iter().take(12).map(String::as_str).collect();
        assert_eq!(
            head,
            [
                "pct",
                "exec",
                "102",
                "--",
                "env",
                "-i",
                "PATH=/usr/sbin:/usr/bin:/sbin:/bin",
                "LC_ALL=C",
                "runuser",
                "-u",
                "s-test01",
                "--"
            ],
            "{step:?}"
        );
    }
    // PHP: this program's own, WordPress never loaded (afb95 s2 C5 / C7)
    let v = argv(&site, Step::Php(Part::Keys));
    assert_eq!(
        v.last().map(String::as_str),
        Some("--skip-wordpress"),
        "reason: php_skip_wordpress"
    );
    assert!(
        v.contains(&format!("{COMMON_PHP}{KEYS_PHP}")),
        "reason: php_fixed_code"
    );
    assert!(v.iter().any(|w| w == "--path=/var/www/s-test01"));
    // the archive: names from standard input as they are, never a folder walked, owner 0, mode 0644
    let t = argv(&site, Step::Tar(b"a\0"));
    for w in [
        "--no-recursion",
        "--null",
        "--verbatim-files-from",
        "--owner=0",
        "--group=0",
        "--mode=0644",
        "--mtime=@0",
        "--format=gnu",
    ] {
        assert!(t.iter().any(|x| x == w), "reason: tar_arg {w}");
    }
    assert_eq!(
        input_of(Step::Tar(b"a\0b\0"), b"other"),
        b"a\0b\0",
        "reason: tar_names_on_input"
    );
}

/// Each `c_rows( … )` call in a PHP part, whole: parentheses inside `"…"` do not count.
fn row_queries(php: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = php;
    while let Some(at) = rest.find("c_rows(") {
        let call = &rest[at + "c_rows(".len()..];
        let (mut depth, mut quoted, mut escaped, mut end) = (1usize, false, false, None);
        for (i, c) in call.char_indices() {
            match (quoted, escaped, c) {
                (true, true, _) => escaped = false,
                (true, false, '\\') => escaped = true,
                (_, false, '"') => quoted = !quoted,
                (false, _, '(') => depth += 1,
                (false, _, ')') => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let end = end.expect("a c_rows call closes");
        out.push(&call[..end]);
        rest = &call[end..];
    }
    out
}

#[test]
fn every_rows_query_has_one_order() {
    // aeb5c design r2 L1: rows in a fixed order, or the same site hashes two ways
    let one_row = [
        "COUNT(*)",
        "WHERE ID = ",
        "WHERE meta_id = ",
        "WHERE option_id = ",
    ];
    let qs = row_queries(READ_PHP);
    assert!(qs.len() >= 15, "reason: order_reads_the_calls {}", qs.len());
    for q in qs {
        let ordered = q.contains(" ORDER BY ");
        let single = one_row.iter().any(|w| q.contains(w));
        assert!(ordered || single, "reason: order_by_missing {q}");
    }
    // the checker itself tells a call without an order
    let bare = r#"c_rows( "SELECT a FROM {$p}posts WHERE x IN " . c_in( $l ) . " AND y = 'z'" )"#;
    let q = row_queries(bare);
    assert_eq!(q.len(), 1);
    assert!(!q[0].contains(" ORDER BY ") && !one_row.iter().any(|w| q[0].contains(w)));
}

/// What the real PHP parts printed (`sitecopycmd/fx/`): php 8.4.28, MariaDB 11.8.9 and Debian's
/// WordPress 6.8.13 in a throwaway trixie container, the parts run as `wp eval` runs them with only
/// WP-CLI's `get_wp_config_code` and `locate_wp_config` stood in for (afb95 / aeb5c s2: a real
/// `{"o"}`, and a wp-config.php line more). `-extra` is the same site whose wp-config.php echoes a
/// line before `$table_prefix`; its `exit(0)` case printed 0 bytes and is
/// `a_part_that_said_nothing_is_not_an_empty_site`.
mod real_php {
    use super::*;
    use aib_cloud::sitecopy::tree::Node;

    const LIST: &str = include_str!("fx/list.json");

    fn opened(n: &Node) -> bool {
        match n {
            Node::Opened(_) => true,
            Node::List(l) => l.iter().any(|(_, w)| opened(w)),
            Node::Text(_) | Node::Other => false,
        }
    }

    #[test]
    fn what_the_real_php_printed_reads() {
        let a = about_of(include_bytes!("fx/about.out")).unwrap();
        assert_eq!(
            (a.core.as_str(), a.prefix.as_str(), a.siteurl.as_str()),
            ("6.8.13", "wp_", "https://shop.example.com"),
            "reason: real_about"
        );
        assert_eq!(
            (
                a.home == a.siteurl,
                a.users,
                a.admins,
                a.plugins_on,
                a.shop,
                a.accept
            ),
            (true, 1, 1, Some(0), 0, false),
            "reason: real_about_counts"
        );
        let s = sum_of(include_bytes!("fx/sum.out")).unwrap();
        assert!(
            s.contains_key("wp_posts") && s.contains_key("wp_options"),
            "reason: real_sum"
        );
        let lst = list::parse(LIST).unwrap();
        let r = rows::read(include_bytes!("fx/read.out"), &lst).unwrap();
        assert!(r.lines.contains_key("posts"), "reason: real_rows");
        // a stored object is not copied: it is left, by name only
        assert!(
            r.left.contains_key("postmeta _wp_attachment_metadata"),
            "reason: real_rows_object_left"
        );
        assert!(r.places().is_ok(), "reason: real_places");
        let k = keys::read(
            std::str::from_utf8(include_bytes!("fx/keys.out")).unwrap(),
            &lst,
        )
        .unwrap();
        assert!(k.constants >= 2, "reason: real_keys_constants");
    }

    #[test]
    fn a_text_php_opened_inside_a_value_is_marked_opened() {
        // the keys' rows carry every value's tree: a JSON or stored text inside one is {"o"}
        let text = std::str::from_utf8(include_bytes!("fx/keys.out")).unwrap();
        let seen = text
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap())
            .filter_map(|v| v.get("t").cloned())
            .filter(|t| opened(&aib_cloud::sitecopy::tree::from_json(t).unwrap()))
            .count();
        assert!(seen >= 2, "reason: real_opened {seen}");
    }

    #[test]
    fn a_line_more_from_wp_config_stops_every_part() {
        // afb95 s2 C5: wp-config.php is the customer's code and may print
        assert_eq!(
            about_of(include_bytes!("fx/about-extra.out")).err(),
            Some("about_unread")
        );
        assert_eq!(
            sum_of(include_bytes!("fx/sum-extra.out")).err(),
            Some("sum_unread")
        );
        let lst = list::parse(LIST).unwrap();
        assert_eq!(
            rows::read(include_bytes!("fx/read-extra.out"), &lst).err(),
            Some("rows_do_not_read"),
            "reason: real_rows_extra"
        );
        let keys_extra = std::str::from_utf8(include_bytes!("fx/keys-extra.out")).unwrap();
        assert_eq!(
            keys::read(keys_extra, &lst).err(),
            Some("keys_do_not_read"),
            "reason: real_keys_extra"
        );
    }
}
