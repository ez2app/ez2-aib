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

    // whether the AI Dev Flow file reads (2.4; aeb5c 577d0f3cf L2): said with the plugin as it
    // comes, on the route the page reads
    assert_eq!(
        v.json["dev_flow_file"].as_str(),
        Some("ok"),
        "reason: file_state_not_on_the_route {}",
        v.body
    );

    // the install time: this process's executable's own time (in-process daemon: the test
    // binary): the ctime on Mac / Linux (a rename into place sets it), the mtime on Windows,
    // with no setup stamp beside it (one an interrupted run left is taken away first)
    let exe = std::env::current_exe().unwrap();
    let _ = std::fs::remove_file(exe.parent().unwrap().join(aibd::winsetup::INSTALLED_AT));
    #[cfg(unix)]
    let secs = {
        use std::os::unix::fs::MetadataExt;
        u64::try_from(std::fs::metadata(&exe).unwrap().ctime()).unwrap()
    };
    #[cfg(not(unix))]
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

    // 5b560 12-08: the setup's stamp beside the program (the test binary here) comes first on
    // Windows, when it names this program's SHA-256; Mac / Linux keep the ctime. The stamp
    // naming another program is not read anywhere.
    let mtime = aibd::install::rfc3339(secs);
    let stamp = exe.parent().unwrap().join(aibd::winsetup::INSTALLED_AT);
    let _gone = Gone(stamp.clone());
    let sha = aibd::install::sha256_file(&exe).unwrap();
    // 2026-12-08T11:00:00Z, not the file's mtime
    std::fs::write(
        &stamp,
        aibd::winsetup::stamp_text(1_796_727_600, &"0".repeat(64)),
    )
    .unwrap();
    let other = d.call("GET", "/api/v1/version", Some(&page), None).await;
    assert_eq!(
        other.json["installed_at"].as_str(),
        Some(mtime.as_str()),
        "another program's stamp: {}",
        other.body
    );
    std::fs::write(&stamp, aibd::winsetup::stamp_text(1_796_727_600, &sha)).unwrap();
    let s = d.call("GET", "/api/v1/version", Some(&page), None).await;
    assert_eq!(s.code, 200, "{}", s.body);
    let want = if cfg!(windows) {
        "2026-12-08T11:00:00Z"
    } else {
        mtime.as_str()
    };
    assert_eq!(s.json["installed_at"].as_str(), Some(want), "{}", s.body);
    drop(_gone);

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

/// The stamp written beside the test binary, taken away however the test ends.
struct Gone(std::path::PathBuf);
impl Drop for Gone {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
