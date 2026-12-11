// SPDX-License-Identifier: Apache-2.0
//! COPY r7 tests2.py "files" and tests5.py `pick`, with the same files and the same answers.

use super::super::attach::{att_files, Attached, Meta, ATTACHED_FILE};
use super::super::list::{parse, tests::small};
use super::super::secret::Secret;
use super::super::tree::Node;
use super::*;
use alloc::string::ToString;
use alloc::vec;
use serde_json::json;

fn list(v: serde_json::Value) -> List {
    let mut l = small();
    for (k, x) in v.as_object().unwrap() {
        l[k] = x.clone();
    }
    parse(&l.to_string()).unwrap()
}

/// tests2.py's B.
fn b() -> List {
    list(
        json!({"plugins": ["good"], "plugins_left": ["akismet", "hello.php"], "themes": ["blocksy"],
                "themes_left": ["twentytwentyfive"], "uploads": ["fonts"], "uploads_ends": ["png", "jpg", "pdf", "woff2"]}),
    )
}

/// What find gives for these, as tests2.py's `find()` (the folders first, as os.walk lists them).
fn find(entries: &[(u8, &str)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (k, p) in entries {
        out.extend_from_slice(&[*k, b' ']);
        out.extend_from_slice(p.len().to_string().as_bytes());
        out.push(b' ');
        out.extend_from_slice(p.as_bytes());
        out.push(0);
    }
    out
}

/// tests2.py's wp-content: every file holds its own path, so its size is its path's length.
fn tree() -> Vec<(u8, &'static str)> {
    let mut v = vec![];
    for d in [
        "plugins",
        "plugins/good",
        "plugins/good/inc",
        "plugins/akismet",
        "themes",
        "themes/blocksy",
        "themes/twentytwentyfive",
        "uploads",
        "uploads/2026",
        "uploads/2026/12",
        "uploads/fonts",
        "uploads/fluentform",
        "mu-plugins",
    ] {
        v.push((b'd', d));
    }
    for f in [
        "index.php",
        "plugins/index.php",
        "plugins/hello.php",
        "plugins/good/good.php",
        "plugins/good/inc/a b 中.php",
        "plugins/good/.env",
        "plugins/good/x.log",
        "plugins/akismet/a.php",
        "themes/blocksy/style.css",
        "themes/twentytwentyfive/style.css",
        "uploads/2026/12/a.PNG",
        "uploads/2026/12/a.php",
        "uploads/2026/12/x.php.jpg",
        "uploads/fonts/f.woff2",
        "uploads/fluentform/kate.pdf",
        "uploads/top.png",
        "uploads/2026/12/.h.png",
        "uploads/fonts/.f.woff2",
        "mu-plugins/ez2-x.php",
        "debug.log",
        "object-cache.php",
    ] {
        v.push((b'f', f));
    }
    v
}

fn att(paths: &[&str]) -> Attached {
    let nodes: Vec<Node> = paths
        .iter()
        .map(|p| {
            Node::Text(Secret::new(
                p.strip_prefix("uploads/").unwrap().as_bytes().to_vec(),
            ))
        })
        .collect();
    let rows: Vec<Meta<'_>> = nodes
        .iter()
        .map(|n| Meta {
            table: "postmeta",
            key: ATTACHED_FILE,
            value: n,
        })
        .collect();
    att_files(&rows).unwrap()
}

fn a() -> Attached {
    att(&[
        "uploads/2026/12/a.PNG",
        "uploads/2026/12/x.php.jpg",
        "uploads/2026/12/a.php",
        "uploads/2026/12/l.png",
    ])
}

fn go(p: &Picked) -> Vec<&str> {
    p.go.keys()
        .map(|k| core::str::from_utf8(k).unwrap())
        .collect()
}

#[test]
fn only_what_is_on_the_list_is_picked() {
    let p = pick(&find(&tree()), &b(), &a()).unwrap();
    assert_eq!(
        go(&p),
        [
            "plugins/good/good.php",
            "plugins/good/inc/a b 中.php",
            "themes/blocksy/style.css",
            "uploads/2026/12/a.PNG",
            "uploads/2026/12/x.php.jpg",
            "uploads/fonts/f.woff2"
        ]
    );
    assert_eq!(p.go[&b"plugins/good/good.php"[..]], 21);
}

#[test]
fn what_stays_is_counted_and_no_file_name_is_shown() {
    let p = pick(&find(&tree()), &b(), &a()).unwrap();
    let left: Vec<(&str, u64)> = p.left.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    assert_eq!(
        left,
        [
            ("other debug.log", 1),
            ("other index.php", 1),
            ("other mu-plugins", 1),
            ("other object-cache.php", 1),
            ("plugins akismet", 1),
            ("plugins good: hidden, log, archive or key files", 2),
            ("plugins hello.php", 1),
            ("plugins index.php", 1),
            ("themes twentytwentyfive", 1),
            ("uploads (top) .png", 1),
            ("uploads 2026 .php", 1),
            ("uploads 2026 .png", 1),
            ("uploads fluentform .pdf", 1),
            ("uploads fonts .woff2", 1),
        ]
    );
    assert!(!alloc::format!("{:?}", p.left).contains("kate"));
}

#[test]
fn a_link_in_a_folder_of_the_list_stops_a_link_in_the_uploads_stays() {
    let mut t = tree();
    t.push((b'l', "plugins/good/l"));
    assert_eq!(
        pick(&find(&t), &b(), &a()),
        Err("link_in_a_folder_of_the_list")
    );
    let mut t = tree();
    t.push((b'l', "uploads/2026/12/l.png"));
    let p = pick(&find(&t), &b(), &a()).unwrap();
    assert!(!p.go.contains_key(&b"uploads/2026/12/l.png"[..]));
    assert_eq!(p.left["uploads 2026 .png"], 2);
}

#[test]
fn a_plugin_or_theme_nobody_knows_stops() {
    for (k, path, why) in [
        (b'd', "plugins/new-one", "folder_not_on_the_list"),
        (b'f', "plugins/x.php", "file_not_on_the_list"),
        (b'd', "themes/other", "folder_not_on_the_list"),
        (b'f', "themes/x.php", "file_not_on_the_list"),
    ] {
        let mut t = tree();
        t.push((k, path));
        assert_eq!(pick(&find(&t), &b(), &a()), Err(why), "{path}");
    }
    // the same names on the list's *_left stay, the plugins' index.php stays
    let mut t = tree();
    t.push((b'd', "plugins/two-factor"));
    t.push((b'f', "themes/index.php"));
    let l = list(
        json!({"plugins": ["good"], "plugins_left": ["akismet", "hello.php", "two-factor"], "themes": ["blocksy"],
                        "themes_left": ["twentytwentyfive"], "uploads": ["fonts"], "uploads_ends": ["png", "jpg", "pdf", "woff2"]}),
    );
    assert!(pick(&find(&t), &l, &a()).is_ok());
}

#[test]
fn a_folder_of_the_list_that_is_not_there_stops() {
    let l = list(
        json!({"plugins": ["good", "more"], "plugins_left": ["akismet", "hello.php"], "themes": ["blocksy"],
                        "themes_left": ["twentytwentyfive"], "uploads": ["fonts"], "uploads_ends": ["png", "jpg", "pdf", "woff2"]}),
    );
    assert_eq!(
        pick(&find(&tree()), &l, &a()),
        Err("folder_of_the_list_not_there")
    );
    let l = list(
        json!({"plugins": ["good"], "plugins_left": ["akismet", "hello.php"], "themes": ["blocksy", "more"],
                        "themes_left": ["twentytwentyfive"], "uploads": ["fonts"], "uploads_ends": ["png", "jpg", "pdf", "woff2"]}),
    );
    assert_eq!(
        pick(&find(&tree()), &l, &a()),
        Err("folder_of_the_list_not_there")
    );
}

#[test]
fn the_list_of_files_cut_or_odd_stops() {
    let f = find(&tree());
    assert_eq!(
        pick(&f[..f.len() - 3], &b(), &a()),
        Err("files_list_not_whole")
    );
    for bad in [
        &b"f x plugins/good/good.php\0"[..],
        b"f 1plugins/good/good.php\0",
        b"7 1 plugins/good/good.php\0",
        b"f 99999999999999999999999 plugins/good/good.php\0",
        b"\0",
    ] {
        assert_eq!(
            pick(bad, &b(), &a()),
            Err("files_line_does_not_read"),
            "{bad:?}"
        );
    }
    for bad in [
        &b"f 1 plugins/good//a.php\0"[..],
        b"f 1 plugins/good/../a.php\0",
        b"f 1 plugins/good/./a.php\0",
        b"f 1 plugins/good/a.php\0f 1 plugins/good/a.php\0",
    ] {
        let mut x = find(&[(b'd', "plugins/good"), (b'd', "themes/blocksy")]);
        x.extend_from_slice(bad);
        assert_eq!(
            pick(&x, &b(), &a()),
            Err("file_name_does_not_read"),
            "{bad:?}"
        );
    }
}

/// tests5.py: of the year / month folders only the attachments' own files go.
#[test]
fn only_the_attachments_files_of_the_year_folders_go() {
    let l = list(
        json!({"plugins": [], "plugins_left": [], "themes": [], "themes_left": [],
                        "uploads": ["fonts"], "uploads_ends": ["png", "pdf", "woff2"]}),
    );
    let files = [
        "uploads/2026/12/shot.png",
        "uploads/2026/12/shot-150x150.png",
        "uploads/2026/12/shot-300x225.png",
        "uploads/2026/12/draft.png",
        "uploads/2026/12/draft-150x150.png",
        "uploads/2025/01/flat.pdf",
        "uploads/2025/01/private.pdf",
        "uploads/fonts/f.woff2",
        "uploads/2026/12/shot.log",
    ];
    let mut found = Vec::new();
    for p in files {
        found.extend_from_slice(b"f 10 ");
        found.extend_from_slice(p.as_bytes());
        found.push(0);
    }
    let want = att(&[
        "uploads/2026/12/shot.png",
        "uploads/2026/12/shot-150x150.png",
        "uploads/2026/12/shot-300x225.png",
        "uploads/2025/01/flat.pdf",
    ]);
    let p = pick(&found, &l, &want).unwrap();
    assert_eq!(
        go(&p),
        [
            "uploads/2025/01/flat.pdf",
            "uploads/2026/12/shot-150x150.png",
            "uploads/2026/12/shot-300x225.png",
            "uploads/2026/12/shot.png",
            "uploads/fonts/f.woff2"
        ]
    );
    assert_eq!(p.left["uploads 2026: not of a page that goes"], 2);
    assert_eq!(p.left["uploads 2025: not of a page that goes"], 1);
    assert_eq!(p.left["uploads 2026 .log"], 1);
    let shown = alloc::format!("{:?}", p.left);
    assert!(!shown.contains("draft") && !shown.contains("private"));
    // no attachment going: none of the year folders goes, the named folder still does
    let none = pick(&found, &l, &Attached::default()).unwrap();
    assert_eq!(go(&none), ["uploads/fonts/f.woff2"]);
    // an attachment's file of a kind that never goes still stays
    let odd = att(&[
        "uploads/2026/12/shot.log",
        "uploads/2026/12/../12/draft.png",
    ]);
    let p3 = pick(&found, &l, &odd).unwrap();
    assert!(go(&p3)
        .iter()
        .all(|g| !g.contains("draft") && !g.ends_with(".log")));
}

#[test]
fn a_year_folder_is_twenty_something_and_a_month() {
    let l = list(
        json!({"plugins": [], "plugins_left": [], "themes": [], "themes_left": [],
                        "uploads": [], "uploads_ends": ["png"]}),
    );
    let paths = [
        "uploads/2026/12/a.png",
        "uploads/1999/12/a.png",
        "uploads/2026/22/a.png",
        "uploads/2026/1/a.png",
        "uploads/2026/12",
    ];
    let mut found = Vec::new();
    for p in paths {
        found.extend_from_slice(b"f 1 ");
        found.extend_from_slice(p.as_bytes());
        found.push(0);
    }
    let all = att(&paths);
    let p = pick(&found, &l, &all).unwrap();
    assert_eq!(go(&p), ["uploads/2026/12/a.png"]);
    assert_eq!(p.left["uploads 1999 .png"], 1);
    assert_eq!(p.left["uploads 2026 .png"], 2);
    // a file where a month folder should be: no end
    assert_eq!(p.left["uploads 2026 .<odd>"], 1);
}

#[test]
fn what_goes_is_never_shown() {
    let p = pick(&find(&tree()), &b(), &a()).unwrap();
    assert_eq!(alloc::format!("{p:?}"), "Picked(6 go, 14 left)");
}
