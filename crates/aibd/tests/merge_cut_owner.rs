#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep

//! A merge whose aibd was ended midway (killed, a crash, the machine off), through real requests:
//! the state each cut leaves (journal, archive rows, folders) is written while no aibd runs,
//! then aibd starts on it. The batch is said to have stopped midway and an undo takes it: what
//! the run did goes back, a half copy is gone, and the merged brain's own folder is as it was.
//! One test in this binary: it sets HOME (the library is its Ez2/Vault) for the daemon in this process.

#[path = "support/seat_input_harness.rs"]
mod harness;
use aib_store::registry_archive::{ArchivedItem, MergeBatch, MergeStep};
use harness::{Daemon, Reply};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

struct Yes(Arc<AtomicUsize>);

impl aibd::touch::Presence for Yes {
    fn ask(&self, _reason: &str, _msg: &[u8]) -> Result<(), &'static str> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

struct Gate;

impl aibd::owner_ok::WindowGate for Gate {
    fn open(&self) -> Result<(), &'static str> {
        Ok(())
    }
    fn closed(&self, _yes: bool) {}
}

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

/// Ask without a ticket (202), let the window answer, send again with the ticket.
async fn with_ticket(d: &Daemon, cred: &str, n: &AtomicUsize, body: Value) -> Reply {
    let before = n.load(Ordering::SeqCst);
    let r = act(d, cred, body.clone()).await;
    assert_eq!(r.code, 202, "reason: not_asked {}", r.body);
    let mut b = body;
    b["ticket"] = r.json["ticket"].clone();
    for _ in 0..100 {
        if n.load(Ordering::SeqCst) > before {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            return act(d, cred, b).await;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("reason: window_never_asked");
}

/// Every file under `d` with its bytes, and every folder.
fn all(d: &Path) -> Vec<(String, Vec<u8>)> {
    let mut v = Vec::new();
    let mut dirs = vec![d.to_path_buf()];
    while let Some(x) = dirs.pop() {
        for e in std::fs::read_dir(&x).unwrap().flatten() {
            let p = e.path();
            let rel = p.strip_prefix(d).unwrap().to_string_lossy().into_owned();
            if p.is_dir() {
                v.push((rel, Vec::new()));
                dirs.push(p);
            } else {
                v.push((rel, std::fs::read(&p).unwrap()));
            }
        }
    }
    v.sort();
    v
}

fn library_home(dir: &Path) -> std::path::PathBuf {
    let home = dir.join("home");
    for (d, f) in [(".claude", ".credentials.json"), (".codex", "auth.json")] {
        std::fs::create_dir_all(home.join(d)).unwrap();
        std::fs::write(home.join(d).join(f), "{}").unwrap();
    }
    std::env::set_var("HOME", &home);
    std::env::set_var("USERPROFILE", &home);
    std::env::remove_var("CODEX_HOME");
    home.join("Ez2").join("Vault")
}

fn sha(text: &str) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(text.as_bytes())
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

/// A batch as a run writes it: begun, and its steps in order, each `pending` or `done`.
struct Cut<'a> {
    db: &'a aib_store::MessageDb,
    id: &'a str,
}

impl Cut<'_> {
    fn begin(&self, at: i64, merged: &[&str]) {
        self.db
            .merge_batch_begin(MergeBatch {
                batch_id: self.id.into(),
                kind: "brain".into(),
                by_key: "page:test".into(),
                at,
                state: "run".into(),
                plan_json: json!({"kind": "brain", "groups": [{"keep": "b_one", "merge": merged,
                    "seat_to": {}, "notes": "copy", "days": 30}]})
                .to_string(),
                plan_sha: "0".repeat(64),
                keep_until: Some(at + 30 * 86_400),
            })
            .unwrap();
    }

    fn step(&self, seq: i64, op: &str, target: &str, after: &Value, done: bool) {
        self.db
            .merge_step_pending(MergeStep {
                batch_id: self.id.into(),
                seq,
                op: op.into(),
                target: target.into(),
                before_json: match op {
                    "archive" => json!({"archived": false}),
                    _ => json!({"copied": false}),
                }
                .to_string(),
                planned_after_json: after.to_string(),
                state: "pending".into(),
            })
            .unwrap();
        if done {
            assert!(self.db.merge_step_state(self.id, seq, "done").unwrap());
        }
    }

    fn archive(&self, uid: &str, at: i64) {
        self.db
            .archive_add(ArchivedItem {
                kind: "brain".into(),
                uid: uid.into(),
                archived_at: at,
                keep_until: Some(at + 30 * 86_400),
                reason: "merge".into(),
                batch_id: Some(self.id.into()),
                copy_dir: None,
                sha256: None,
                restored_at: None,
            })
            .unwrap();
    }

    fn staging(&self, seq: i64) -> String {
        format!(".merge-staging-{}-{seq}", self.id)
    }

    fn copied(&self, seq: i64) -> Value {
        json!({"copied": true, "into": "b_one", "route": "rk-one", "staging": self.staging(seq)})
    }

    fn manifest(&self, data: &Path, seq: i64, folder: &str, files: &[(&str, &str)]) {
        let at = data.join("archive").join("merge-notes");
        std::fs::create_dir_all(&at).unwrap();
        let files: Vec<_> = files.iter().map(|(r, t)| json!([r, sha(t)])).collect();
        std::fs::write(
            at.join(format!("{}-{seq}.json", self.id)),
            json!({"keep_route": "rk-one", "folder": folder, "files": files}).to_string(),
        )
        .unwrap();
    }
}

fn write(dir: &Path, files: &[(&str, &str)]) {
    for (r, t) in files {
        let p = dir.join(r);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, t).unwrap();
    }
}

async fn batch(d: &Daemon, page: &str, id: &str) -> Value {
    let r = act(d, page, json!({"type": "merge_log", "batch_id": id})).await;
    assert_eq!(r.code, 200, "{}", r.body);
    r.json["batches"][0].clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_merge_cut_midway_is_said_so_after_a_restart_and_can_be_undone_whole() {
    let n = Arc::new(AtomicUsize::new(0));
    aibd::owner_ok::set_presence(Arc::new(Yes(n.clone())), Arc::new(Gate));
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    let lib = library_home(dir.path());
    let brains = lib.join("Brains");
    let one = brains.join("one");
    write(&one, &[("mine.md", "kept")]);
    let two = [("a.md", "alpha"), ("sub/b.md", "beta")];
    for b in ["two", "three", "four", "five"] {
        write(&brains.join(b), &two);
    }
    let sources: Vec<_> = ["two", "three", "four", "five"]
        .iter()
        .map(|b| all(&brains.join(b)))
        .collect();
    let kept = all(&one);
    let five = ["one", "two", "three", "four", "five"];
    let index = five.map(|b| {
        json!({"status": "active", "routeKey": format!("rk-{b}"),
               "folderPath": format!("Brains/{b}")})
    });
    write(
        &lib,
        &[(
            ".ez2/index/folder-id-index.json",
            &json!({ "items": index }).to_string(),
        )],
    );

    // the first aibd makes its stores, then is gone
    let mut d = Daemon::start(dir.path()).await;
    let data = dir.path().join("data");
    let rows = five.map(|b| {
        json!({"uid": format!("b_{b}"), "name": format!("筆記 {b}"),
               "route_key": format!("rk-{b}")})
    });
    std::fs::write(
        data.join("registry.json"),
        json!({"roles": [], "brains": rows}).to_string(),
    )
    .unwrap();
    d.shutdown().await;
    drop(d);

    let now = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs(),
    )
    .unwrap()
        - 60;
    {
        let db = aib_store::MessageDb::open(&data.join(aib_store::MESSAGES_FILE)).unwrap();
        let archived = json!({"archived": true, "keep": "b_one"});
        // cut while archiving: the notes are in, one brain is archived, the step not marked done
        let c = Cut {
            db: &db,
            id: "mb_arch",
        };
        c.begin(now, &["b_two"]);
        c.step(0, "notes_copy", "b_two", &c.copied(0), true);
        write(&one.join("merged-from-rk-two"), &two);
        c.manifest(&data, 0, "merged-from-rk-two", &two);
        c.step(1, "archive", "b_two", &archived, false);
        c.archive("b_two", now);
        // cut while copying: half the notes in the hidden folder
        let c = Cut {
            db: &db,
            id: "mb_half",
        };
        c.begin(now + 1, &["b_three"]);
        c.step(0, "notes_copy", "b_three", &c.copied(0), false);
        write(&one.join(c.staging(0)), &two[..1]);
        // cut right after the copy took its name: whole, the step not marked done
        let c = Cut {
            db: &db,
            id: "mb_named",
        };
        c.begin(now + 2, &["b_four"]);
        c.step(0, "notes_copy", "b_four", &c.copied(0), false);
        write(&one.join("merged-from-rk-four"), &two);
        c.manifest(&data, 0, "merged-from-rk-four", &two);
        // cut before the archive step did anything; the brain was archived by hand since
        let c = Cut {
            db: &db,
            id: "mb_hand",
        };
        c.begin(now + 3, &["b_five"]);
        c.step(0, "archive", "b_five", &archived, false);
        Cut {
            db: &db,
            id: "mb_other",
        }
        .archive("b_five", now + 4);
        // cut before its first step
        Cut {
            db: &db,
            id: "mb_none",
        }
        .begin(now + 5, &["b_five"]);
    }

    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;
    // nothing was done, so nothing is left to put back
    let b = batch(&d, &page, "mb_none").await;
    assert_eq!(b["state"], "failed", "reason: cut_batch_stuck {b}");
    assert_eq!(b["can_undo"], false, "{b}");
    for (id, steps) in [
        ("mb_hand", 1),
        ("mb_named", 1),
        ("mb_half", 1),
        ("mb_arch", 2),
    ] {
        let b = batch(&d, &page, id).await;
        assert_eq!(b["can_undo"], true, "reason: cut_batch_stuck {b}");
        assert_eq!(b["stopped_midway"], true, "reason: cut_not_said {b}");
        assert_eq!(b["retry"], steps, "reason: cut_steps_not_counted {b}");
        let r = with_ticket(&d, &page, &n, json!({"type": "merge_undo", "batch_id": id})).await;
        assert_eq!(r.code, 200, "{id} {}", r.body);
        assert_eq!(
            r.json["state"], "undone",
            "reason: cut_not_undone {id} {}",
            r.body
        );
        let b = batch(&d, &page, id).await;
        assert!(b["stopped_midway"].is_null(), "reason: still_cut {b}");
        assert_eq!(b["can_undo"], false, "{b}");
    }
    // the kept brain has its own note and nothing else; the merged ones are as they were
    assert_eq!(all(&one), kept, "reason: half_copy_left");
    for (b, was) in ["two", "three", "four", "five"].iter().zip(&sources) {
        assert_eq!(&all(&brains.join(b)), was, "reason: source_changed {b}");
    }
    let db = aib_store::MessageDb::open(&data.join(aib_store::MESSAGES_FILE)).unwrap();
    assert_eq!(
        db.archived_uids("brain").unwrap(),
        vec!["b_five"],
        "reason: archive_not_put_back_or_a_persons_taken"
    );
    // the copies taken back are kept in aibd's archive
    assert!(data
        .join("archive/merge-undo/mb_named/merged-from-rk-four/sub/b.md")
        .is_file());
    // a further start changes nothing
    d.shutdown().await;
    drop(d);
    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;
    assert_eq!(batch(&d, &page, "mb_arch").await["state"], "undone");
    d.shutdown().await;
}
