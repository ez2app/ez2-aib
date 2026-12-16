#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! r41 #13 aib-brain-lib end to end (afb95 REVIEW-r41-13-brain-lib-plan, appendices 1–3): with
//! the plugin on, the status says the default is missing; a library made from the page asks the
//! owner's key window (202), is made with its empty index only with that ticket, and reads back
//! as the owner's, checked; the same path again is refused before any window; a row whose path
//! is changed in the database is `owner_set_unverified` (never the default), and checks out
//! again once put back; home itself, a path outside home, `~/.ssh`, a link and a folder with no
//! index are refused before any window; the default again is a fingerprint too. Its own binary:
//! the owner (a fake key that signs, says yes and counts) is set once.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{data_path, Daemon, Reply};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// Signs every window with a fake key (the signature is the message), and counts them.
struct Signs(Arc<AtomicUsize>);

impl aibd::touch::Presence for Signs {
    fn ask(&self, _reason: &str, _msg: &[u8]) -> Result<(), &'static str> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
    fn ask_until_keep(
        &self,
        _reason: &str,
        msg: &[u8],
        _limit: std::time::Duration,
        keep: &mut Vec<u8>,
    ) -> Result<(), &'static str> {
        self.0.fetch_add(1, Ordering::SeqCst);
        *keep = msg.to_vec();
        Ok(())
    }
    fn verify(&self, msg: &[u8], sig: &[u8]) -> bool {
        !sig.is_empty() && sig == msg
    }
    fn signs(&self) -> bool {
        true
    }
    fn public(&self) -> Option<[u8; aibd::touch::PUBLIC_KEY_LEN]> {
        Some([7; aibd::touch::PUBLIC_KEY_LEN])
    }
}

struct Open;

impl aibd::owner_ok::WindowGate for Open {
    fn open(&self) -> Result<(), &'static str> {
        Ok(())
    }
    fn closed(&self, _yes: bool) {}
}

async fn answered(n: &AtomicUsize, want: usize) {
    for _ in 0..100 {
        if n.load(Ordering::SeqCst) >= want {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("reason: window_never_asked");
}

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

#[tokio::test(flavor = "multi_thread")]
async fn the_owner_makes_and_chooses_the_library_and_a_changed_row_is_not_taken() {
    let n = Arc::new(AtomicUsize::new(0));
    aibd::owner_ok::set_presence(Arc::new(Signs(n.clone())), Arc::new(Open));
    // a short home: the window shows the whole path, and a temp folder's long random name
    // (macOS /var/folders/…) reads as a sha the window would hide, so it is refused
    let dir = Box::leak(Box::new(
        tempfile::Builder::new().tempdir_in("/tmp").unwrap(),
    ));
    let home = dir.path().join("home");
    for (d, f) in [(".claude", ".credentials.json"), (".codex", "auth.json")] {
        std::fs::create_dir_all(home.join(d)).unwrap();
        std::fs::write(home.join(d).join(f), "{}").unwrap();
    }
    std::env::set_var("HOME", &home);
    std::env::set_var("USERPROFILE", &home);
    std::env::remove_var("CODEX_HOME");
    let ez = dir.path().join("ez");
    std::env::set_var("EZ2_AIB_HOME", &ez);
    let mut d = Daemon::start(dir.path()).await;
    let cred = d.page(true).await;
    let home_c = std::fs::canonicalize(&home).unwrap();

    // off: nothing answers
    let r = act(&d, &cred, json!({"type": "brain_lib_status"})).await;
    assert_eq!(r.code, 403, "{}", r.body);
    assert_eq!(r.json["code"], "plugin_off", "{}", r.body);
    let off = json!({"type": "brain_lib_create", "path": "~/Ez2/Vault"});
    let r = act(&d, &cred, off).await;
    assert_eq!(r.code, 403, "reason: made_while_off {}", r.body);
    assert_eq!(r.json["code"], "plugin_off", "{}", r.body);
    aib_plugin::set_switch(&aib_plugin::switches_file(&ez), "aib-brain-lib", true).unwrap();

    // on: the default is not there
    let r = act(&d, &cred, json!({"type": "brain_lib_status"})).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["source"], "default", "{}", r.body);
    assert_eq!(r.json["ok"], false, "{}", r.body);
    assert_eq!(r.json["why"], "missing", "{}", r.body);
    assert_eq!(r.json["confirm"], "fingerprint", "{}", r.body);

    // made: the window first, nothing made before the ticket
    let make = |t: Option<&str>| {
        let mut b = json!({"type": "brain_lib_create", "path": "~/Ez2/Vault"});
        if let Some(t) = t {
            b["ticket"] = json!(t);
        }
        b
    };
    let r = act(&d, &cred, make(None)).await;
    assert_eq!(r.code, 202, "reason: create_not_asked {}", r.body);
    let t = r.json["ticket"].as_str().unwrap().to_owned();
    answered(&n, 1).await;
    assert!(
        !home.join("Ez2/Vault").exists(),
        "reason: made_before_ticket"
    );
    let r = act(&d, &cred, make(Some("tk_not_this_one"))).await;
    assert_ne!(r.code, 200, "reason: other_ticket_taken {}", r.body);
    assert!(
        !home.join("Ez2/Vault").exists(),
        "reason: made_on_other_ticket"
    );
    let r = act(&d, &cred, make(Some(&t))).await;
    assert_eq!(r.code, 200, "reason: create_refused {}", r.body);
    let lib = home_c.join("Ez2").join("Vault");
    assert_eq!(r.json["source"], "owner_set", "{}", r.body);
    assert_eq!(r.json["verified"], true, "{}", r.body);
    assert_eq!(r.json["ok"], true, "{}", r.body);
    assert_eq!(r.json["brains"], 0, "{}", r.body);
    assert_eq!(r.json["path"], lib.to_str().unwrap(), "{}", r.body);
    assert!(r.json["set_at"].is_u64(), "{}", r.body);
    assert!(lib.join(".ez2/index/folder-id-index.json").is_file());
    // the ticket is used up
    let r = act(&d, &cred, make(Some(&t))).await;
    assert_ne!(r.code, 200, "reason: ticket_used_twice {}", r.body);

    // made again: refused before a window
    let asked = n.load(Ordering::SeqCst);
    let r = act(&d, &cred, make(None)).await;
    assert_eq!(r.code, 409, "{}", r.body);
    assert_eq!(r.json["code"], "library_exists", "{}", r.body);
    // places a library is never in, refused before a window
    std::fs::create_dir_all(home.join("plain")).unwrap();
    std::fs::create_dir_all(home.join(".ssh")).unwrap();
    std::os::unix::fs::symlink(&lib, home.join("lnk")).unwrap();
    for (p, why) in [
        ("~", "library_is_home"),
        ("/tmp", "library_outside_home"),
        ("~/.ssh", "library_protected"),
        ("~/lnk", "library_path_link"),
        ("~/plain", "not_vault"),
    ] {
        let r = act(&d, &cred, json!({"type": "brain_lib_use", "path": p})).await;
        assert_eq!(r.json["code"], why, "reason: {p} {}", r.body);
    }
    assert_eq!(
        n.load(Ordering::SeqCst),
        asked,
        "reason: window_for_a_refused_place"
    );
    // the library in use again: unchanged, no window
    let r = act(
        &d,
        &cred,
        json!({"type": "brain_lib_use", "path": "~/Ez2/Vault"}),
    )
    .await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["unchanged"], true, "{}", r.body);
    assert_eq!(n.load(Ordering::SeqCst), asked);

    // the row's path changed in the database: not the owner's, never the default
    let db =
        rusqlite::Connection::open(data_path(dir.path()).join(aib_store::MESSAGES_FILE)).unwrap();
    let plain = home_c.join("plain");
    std::fs::create_dir_all(plain.join(".ez2/index")).unwrap();
    std::fs::copy(
        lib.join(".ez2/index/folder-id-index.json"),
        plain.join(".ez2/index/folder-id-index.json"),
    )
    .unwrap();
    let was: Vec<u8> = db
        .query_row("SELECT path FROM brain_library WHERE id = 1", [], |r| {
            r.get(0)
        })
        .unwrap();
    db.execute(
        "UPDATE brain_library SET path = ?1 WHERE id = 1",
        [plain.to_str().unwrap().as_bytes()],
    )
    .unwrap();
    let r = act(&d, &cred, json!({"type": "brain_lib_status"})).await;
    assert_eq!(
        r.json["verified"], false,
        "reason: changed_row_taken {}",
        r.body
    );
    assert_eq!(r.json["ok"], false, "{}", r.body);
    assert_eq!(r.json["why"], "owner_set_unverified", "{}", r.body);
    assert_eq!(
        aibd::registry::owner_set(),
        Some(Err("owner_set_unverified"))
    );
    db.execute("UPDATE brain_library SET path = ?1 WHERE id = 1", [&was])
        .unwrap();
    let r = act(&d, &cred, json!({"type": "brain_lib_status"})).await;
    assert_eq!(
        r.json["verified"], true,
        "reason: own_row_refused {}",
        r.body
    );
    assert_eq!(aibd::registry::owner_set(), Some(Ok(lib.clone())));

    // the default again: a window too, then the row is gone
    let r = act(&d, &cred, json!({"type": "brain_lib_use", "path": null})).await;
    assert_eq!(r.code, 202, "reason: clear_not_asked {}", r.body);
    let t = r.json["ticket"].as_str().unwrap().to_owned();
    answered(&n, asked + 1).await;
    let r = act(
        &d,
        &cred,
        json!({"type": "brain_lib_use", "path": null, "ticket": t}),
    )
    .await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["source"], "default", "{}", r.body);
    assert_eq!(aibd::registry::owner_set(), None);
    // the library made stays where it was (nothing is deleted)
    assert!(lib.join(".ez2/index/folder-id-index.json").is_file());
    d.shutdown().await;
}
