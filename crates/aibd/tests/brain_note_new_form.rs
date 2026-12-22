#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! `brain_note` through real requests: what work seats write is kept in the 1.x form, straight
//! in the brain's folder, each under a uid of its own however many write at once; the page's
//! 收回 takes back what they wrote, and nothing a person did; a brain 1.x has no id for still
//! takes notes, in the earlier form.
//! Its own binary: the brain library is the default under HOME, set once before aibd starts.

#[path = "support/seat_input_harness.rs"]
mod harness;
use aibd::note_fmt_read::{read, Form};
use harness::{Daemon, Reply};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const AT: &str = "2026-12-23T00:00:00.000Z";

fn library_home(dir: &Path) -> PathBuf {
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

/// A work seat bound to `route`, as opening it leaves its record; its token.
fn work_seat(store: &aib_store::Store, seat: &str, route: &str) -> String {
    store
        .create_seat_with_meta(
            aib_store::Seat {
                seat_id: seat.into(),
                name: seat.into(),
                state: "CREATED".into(),
                revision: 1,
                created_at: AT.into(),
                updated_at: AT.into(),
            },
            aib_store::SeatMeta {
                seat_id: seat.into(),
                provider: "claude".into(),
                role: None,
                cwd: "/w".into(),
                model: None,
                model_pinned: false,
                resume_id: None,
                project_uid: None,
                persona_uid: Some("un0eba".into()),
                brain_route: Some(route.into()),
                updated_at: AT.into(),
                mode: Some("work".into()),
                axis_id: None,
                cabin: None,
            },
            aib_store::NewEvent {
                event_id: format!("ev_c_{seat}"),
                aggregate_type: "seat".into(),
                aggregate_id: seat.into(),
                sequence: 1,
                event_type: "seat.created".into(),
                correlation_id: None,
                occurred_at: AT.into(),
                payload: json!({}),
            },
            None,
            201,
            json!({}),
        )
        .unwrap();
    aibd::seat_token::tokens().issue(seat).unwrap()
}

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

fn files(d: &Path) -> BTreeSet<String> {
    std::fs::read_dir(d)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn work_seats_notes_are_1x_notes_each_with_a_uid_of_its_own() {
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    let lib = library_home(dir.path());
    let index = lib.join(".ez2").join("index");
    std::fs::create_dir_all(&index).unwrap();
    std::fs::write(
        index.join("folder-id-index.json"),
        json!({"items": [
            {"routeKey": "proj.core", "folderId": "fld_core01", "folderPath": "p/core", "status": "active"},
            {"routeKey": "proj.other", "folderId": "fld_other1", "folderPath": "p/other", "status": "active"},
            {"routeKey": "plain", "folderPath": "p/plain", "status": "active"}
        ]})
        .to_string(),
    )
    .unwrap();
    for f in ["core", "other", "plain"] {
        std::fs::create_dir_all(lib.join("p").join(f)).unwrap();
    }
    let core = lib.join("p").join("core");
    let theirs = "---\nuid: 3aaaa1\ntitle: \"我的\"\n---\n自己寫的\n";
    std::fs::write(core.join("3aaaa1.md"), theirs).unwrap();
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;
    let data = dir.path().join("data");
    let store = aib_store::Store::open(&data.join("aibd.sqlite")).unwrap();

    // twenty seats, two brains, all at once
    let seats: Vec<(String, String)> = (0..20)
        .map(|i| {
            let route = if i % 2 == 0 {
                "proj.core"
            } else {
                "proj.other"
            };
            let seat = format!("seat_w{i:02}abxyz");
            (work_seat(&store, &seat, route), seat)
        })
        .collect();
    let (addr, _) = d.addr_token();
    let asks: Vec<_> = seats
        .iter()
        .map(|(tok, seat)| {
            let (tok, seat) = (tok.clone(), seat.clone());
            std::thread::spawn(move || {
                let body = json!({"type": "brain_note", "title": format!("{seat} 記的"),
                                  "text": format!("由 {seat} 寫")})
                .to_string();
                post(addr, &tok, &body)
            })
        })
        .collect();
    let mut names = BTreeSet::new();
    for a in asks {
        let said = tokio::task::spawn_blocking(|| a.join().unwrap())
            .await
            .unwrap();
        let name = said["file"]
            .as_str()
            .unwrap_or_else(|| panic!("reason: not_kept {said}"));
        assert!(names.insert(name.to_owned()), "reason: uid_twice {name}");
    }
    let mut there = files(&core);
    assert!(there.remove("3aaaa1.md"));
    there.extend(files(&lib.join("p").join("other")));
    assert_eq!(there, names, "reason: not_straight_in_the_brains_folder");
    let mut uids = BTreeSet::new();
    for brain in ["core", "other"] {
        for name in files(&lib.join("p").join(brain)) {
            let text = std::fs::read_to_string(lib.join("p").join(brain).join(&name)).unwrap();
            let r = read(&text).unwrap();
            assert_eq!(Some(r.uid().unwrap()), name.strip_suffix(".md"));
            assert!(
                uids.insert(r.uid().unwrap().to_owned()),
                "reason: uid_twice"
            );
            if name != "3aaaa1.md" {
                assert_eq!(r.form, Form::Aib2, "reason: old_form {text}");
                assert_eq!(r.one("routeKey"), Some(format!("proj.{brain}").as_str()));
                assert!(r.fenced && r.text.starts_with("由 seat_w"), "{text}");
            }
        }
    }

    // one note taken back, then a whole seat's; a person's own stays as it was
    let (tok, seat) = &seats[0];
    let more = act(
        &d,
        tok,
        json!({"type": "brain_note", "text": "## 第二則\n內文"}),
    )
    .await;
    assert_eq!(more.code, 200, "{}", more.body);
    assert_eq!(
        more.json["title"], "第二則",
        "reason: no_title {}",
        more.body
    );
    let f = core.join(more.json["file"].as_str().unwrap());
    assert!(f.exists());
    let id = &more.json["note_id"];
    let r = act(
        &d,
        &page,
        json!({"type": "brain_note_delete", "note_id": id}),
    )
    .await;
    assert_eq!(r.json["results"][0]["result"], "archived", "{}", r.body);
    assert!(!f.exists(), "reason: note_left");
    let r = act(
        &d,
        &page,
        json!({"type": "brain_note_delete", "seat": seat}),
    )
    .await;
    assert_eq!(r.json["results"][0]["result"], "archived", "{}", r.body);
    assert_eq!(files(&core).len(), 10, "reason: more_than_one_seats");
    assert_eq!(
        std::fs::read_to_string(core.join("3aaaa1.md")).unwrap(),
        theirs,
        "reason: a_persons_note_moved"
    );

    // a brain 1.x has no id for, and then uids that cannot be read: kept, in the earlier form
    let tok = work_seat(&store, "seat_plainxyz", "plain");
    let r = act(&d, &tok, json!({"type": "brain_note", "text": "一"})).await;
    assert_eq!(r.code, 200, "reason: note_lost {}", r.body);
    assert_eq!(
        files(&lib.join("p").join("plain")),
        ["AIB-notes".to_owned()].into()
    );
    std::fs::write(index.join("uid-index.json"), "{").unwrap();
    let r = act(&d, &seats[1].0, json!({"type": "brain_note", "text": "二"})).await;
    assert_eq!(r.code, 200, "reason: note_lost {}", r.body);
    assert!(lib.join("p").join("other").join("AIB-notes").is_dir());
    let r = act(
        &d,
        &page,
        json!({"type": "brain_note_delete", "seat": "seat_plainxyz"}),
    )
    .await;
    assert_eq!(r.json["results"][0]["result"], "archived", "{}", r.body);
    d.shutdown().await;
}

/// One request, from a thread of its own.
fn post(addr: std::net::SocketAddr, tok: &str, body: &str) -> Value {
    use std::io::{Read, Write};
    let mut s = std::net::TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(std::time::Duration::from_secs(60)))
        .unwrap();
    write!(
        s,
        "POST /api/v1/act HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\
         Authorization: Bearer {tok}\r\nIdempotency-Key: k-{:?}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        addr.port(),
        std::thread::current().id(),
        body.len()
    )
    .unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    let body = out.split_once("\r\n\r\n").map_or("", |x| x.1);
    serde_json::from_str(body).unwrap_or_else(|_| panic!("reason: no_answer {out}"))
}
