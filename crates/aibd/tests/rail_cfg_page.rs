#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! The glass sidebar's settings over the real act route: the built-in page reads and changes
//! them; a seat's own token and a user folder page are refused (403 page_only) and change nothing.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{data_path, seat_dir, Daemon};

const STATUS: &str = r#"{"type":"rail_status"}"#;
const SET: &str = r#"{"type":"rail_set","idle":5,"dock":"right"}"#;

#[tokio::test(flavor = "multi_thread")]
async fn only_the_built_in_page_changes_the_sidebar() {
    let dir = tempfile::tempdir().unwrap();
    let d = Daemon::start(dir.path()).await;
    let cred = d.page(true).await;
    let user = d.page_form(true, "&to=user").await;
    let (seat, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    let act = |c: String, b: &'static str| {
        let d = &d;
        async move { d.call("POST", "/api/v1/act", Some(&c), Some(b)).await }
    };
    let kept = || aibd::rail_cfg::read(&data_path(dir.path()));
    for b in [SET, STATUS] {
        let r = act(tok.clone(), b).await;
        assert_eq!(r.code, 403, "reason: seat_changed_the_sidebar {}", r.body);
        assert!(
            r.body.contains("page_only"),
            "reason: seat_not_told_page_only {}",
            r.body
        );
        let r = act(user.clone(), b).await;
        assert_eq!(
            r.code, 403,
            "reason: user_page_changed_the_sidebar {}",
            r.body
        );
    }
    assert_eq!(
        kept(),
        aibd::rail_cfg::Rail::default(),
        "reason: refused_set_written"
    );
    let r = act(cred.clone(), STATUS).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["idle"], 3, "{}", r.body);
    let r = act(cred.clone(), r#"{"type":"rail_set","idle":4}"#).await;
    assert_eq!(r.code, 400, "reason: odd_idle_taken {}", r.body);
    let r = act(cred.clone(), SET).await;
    assert_eq!(r.code, 200, "{}", r.body);
    assert_eq!(r.json["dock"], "right", "{}", r.body);
    assert_eq!((kept().idle, kept().dock), (5, "right"), "reason: not_kept");
    // the page finds both acts in the capabilities
    let v = d.call("GET", "/api/v1/version", Some(&cred), None).await;
    for a in ["rail_set", "rail_status"] {
        assert!(
            v.body.contains(&format!("\"{a}\"")),
            "reason: act_not_listed {a}"
        );
    }
}
