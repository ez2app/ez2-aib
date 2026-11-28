#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! 預覽試跑 (ebab8 23:20 (a); 3e53b REVIEW-pvtry59 C2 C3; fc7f9 23:24: the page reads these on
//! opening): while dry the tree, the hosts and the previews are read as usual (200) and the
//! folder is the same, file for file, before and after; the tree's outside-write check and the
//! hosts' round to the test machines wait for the switch off. Its own test binary: it runs as a
//! preview (`AIBD_PREVIEW`) with the tree in aibd (`AIBD_TREE_IN_DB`).

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::Daemon;
use std::collections::BTreeMap;
use std::path::Path;

const ID: &str = "pv_dryreads";
const TREE: &str = r#"{"asof": "11-28", "nodes": [
  {"id": "V", "parent": null, "kind": "vision", "title": "總綱"}
]}"#;

/// Every file under `dir` and its bytes (SQLite's shared-memory index aside: a read maps it).
fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            let m = p.symlink_metadata().unwrap();
            if m.is_dir() {
                todo.push(p);
            } else if !p.to_string_lossy().ends_with("-shm") {
                let name = p.strip_prefix(dir).unwrap().to_string_lossy().into_owned();
                out.insert(name, std::fs::read(&p).unwrap_or_default());
            }
        }
    }
    out
}

fn changed(a: &BTreeMap<String, Vec<u8>>, b: &BTreeMap<String, Vec<u8>>) -> Vec<String> {
    let mut names: Vec<String> = a.keys().chain(b.keys()).cloned().collect();
    names.sort();
    names.dedup();
    names.retain(|n| a.get(n) != b.get(n));
    names
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

#[tokio::test(flavor = "multi_thread")]
async fn while_dry_the_page_reads_the_tree_hosts_and_previews_and_nothing_is_written() {
    std::env::set_var("AIBD_TREE_IN_DB", "1");
    std::env::set_var(aibd::preview::ENV_PREVIEW, "1");
    std::env::set_var(aibd::preview::ENV_PREVIEW_ID, ID);
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("tree.json"), TREE).unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;

    // the tree comes into aibd while the switch is off, marked as aibd's own
    let r = d.call("GET", "/api/v1/tree", None, None).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["source"], "aibd", "reason: not_imported {}", r.body);
    let mark = data.join("tree.json.aibd");
    assert!(mark.exists(), "reason: no_marker");

    // dry on (the switch a parent writes), then a write to the tree file from outside
    std::fs::write(
        data.join(aibd::dryrun::FILE),
        aibd::dryrun::switch_text(ID, now()),
    )
    .unwrap();
    std::fs::write(data.join("tree.json"), r#"{"nodes": []}"#).unwrap();
    let before = files(dir.path());

    let r = d.call("GET", "/api/v1/tree", None, None).await;
    assert_eq!(r.code, 200, "reason: tree_not_read_dry {}", r.body);
    assert_eq!(r.json["dry_run"], true, "reason: not_dry {}", r.body);
    assert_eq!(
        r.json["source"], "aibd",
        "reason: let_go_while_dry {}",
        r.body
    );
    let r = d.call("GET", "/api/v1/hosts", Some(&page), None).await;
    assert_eq!(r.code, 200, "reason: hosts_not_read_dry {}", r.body);
    assert_eq!(
        r.json["why"],
        aibd::hosts::DRY_NOT_ASKED,
        "reason: machines_asked_while_dry {}",
        r.body
    );
    let r = d.call("GET", "/api/v1/previews", Some(&page), None).await;
    assert_eq!(r.code, 200, "reason: previews_not_read_dry {}", r.body);

    let after = files(dir.path());
    assert!(
        changed(&before, &after).is_empty(),
        "reason: written_while_dry {:?}",
        changed(&before, &after)
    );
    assert!(mark.exists(), "reason: marker_gone_while_dry");

    // once off the outside write is seen as before: the file is the tree again
    std::fs::remove_file(data.join(aibd::dryrun::FILE)).unwrap();
    let r = d.call("GET", "/api/v1/tree", None, None).await;
    assert_eq!(
        r.json["source"], "file",
        "reason: not_let_go_once_off {}",
        r.body
    );
    assert!(!mark.exists(), "reason: marker_left_once_off");
    d.shutdown().await;
}
