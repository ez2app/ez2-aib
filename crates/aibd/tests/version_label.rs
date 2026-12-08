#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout

//! The page reads its version from `/api/v1/version` (with the page's credential), so the local
//! candidate's label and the install time must be on that route (5b560 12-08 18:3x: r1 / r2 put
//! the label only in the tokenless health, the page never saw it, and the page tests were green
//! because they fed `S.version` themselves). This asks the real route.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::Daemon;

#[tokio::test(flavor = "multi_thread")]
async fn the_version_route_carries_the_label_and_the_install_time() {
    let dir = tempfile::tempdir().unwrap();
    let d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;

    let v = d.call("GET", "/api/v1/version", Some(&page), None).await;
    assert_eq!(v.code, 200, "{}", v.body);
    let o = v.json.as_object().unwrap();

    // the label: the build's own (null unless built with AIBD_LOCAL_LABEL), present either way
    assert!(o.contains_key("local_label"), "no local_label: {}", v.body);
    assert_eq!(
        v.json["local_label"].as_str(),
        aibd::selfcheck::LOCAL_LABEL,
        "{}",
        v.body
    );

    // the install time: this process's executable's mtime (in-process daemon: the test binary)
    let exe = std::env::current_exe().unwrap();
    let secs = std::fs::metadata(&exe)
        .unwrap()
        .modified()
        .unwrap()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    assert_eq!(
        v.json["installed_at"].as_str(),
        Some(aibd::install::rfc3339(secs).as_str()),
        "{}",
        v.body
    );

    // with a wrong credential: refused, and neither field is said (`None` here would send the
    // harness's own token)
    let n = d
        .call("GET", "/api/v1/version", Some("not-a-token"), None)
        .await;
    assert_ne!(n.code, 200, "{}", n.body);
    assert!(
        !n.body.contains("installed_at") && !n.body.contains("local_label"),
        "{}",
        n.body
    );
}
