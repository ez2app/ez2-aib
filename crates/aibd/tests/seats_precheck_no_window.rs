#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep
#![cfg(unix)]

//! 3e53b FINDING-ask-before-precheck-3e53b-1203 (ebab8 18:18 / 18:22): what refuses a page act
//! with no person needed is said before the owner's window, so a refused act asks no fingerprint
//! (each is one of a few the hour allows; Andy lost four on 12-03 to the repo open's order).
//! This machine keeps the page's dgrs switch off: 重開 / 換模型 / 清對話 of a dgrs seat are
//! refused with no window, and 換模型 writes no model; a repo whose settings moved since it was
//! registered is refused with no window, and a repo given to a host seat is refused before the
//! host seat's own window. Its own binary: the owner (a fake presence that says yes
//! and counts) is set once, before aibd starts, and the dgrs switch is never turned on.

#[path = "support/seat_input_harness.rs"]
mod harness;
#[allow(dead_code)] // only the owner and the managed host of it are used here
#[path = "support/host_seat_open.rs"]
mod host_seat;
use harness::{seat_dir, Daemon};
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};

fn git(repo: &std::path::Path, args: &[&str]) {
    let ok = std::process::Command::new("git")
        .args(args)
        .current_dir(repo)
        .status()
        .unwrap();
    assert!(ok.success(), "git {args:?}");
}

/// No window was asked: no ticket in the answer, and none counted (a window answers on its own
/// thread, so the count is read again after a while).
async fn no_window(n: &AtomicUsize, before: usize, r: &harness::Reply, why: &str) {
    assert!(
        r.json.get("ticket").is_none(),
        "reason: {why}_ticket {}",
        r.body
    );
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    assert_eq!(
        n.load(Ordering::SeqCst),
        before,
        "reason: {why}_window {}",
        r.body
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_act_that_cannot_happen_asks_no_fingerprint() {
    std::env::remove_var("AIBD_SEAT_INPUT_DGRS");
    let n = host_seat::owner_says_yes();
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    let d = Daemon::start(dir.path()).await;
    let cred = d.page(true).await;
    let post = |b: serde_json::Value| {
        let (d, cred) = (&d, cred.clone());
        async move {
            d.call("POST", "/api/v1/act", Some(&cred), Some(&b.to_string()))
                .await
        }
    };

    // a stopped dgrs seat, the page's dgrs switch off
    let wd = seat_dir(dir.path(), "dg");
    let (seat, sid) = d.open("dgrs", &wd).await;
    let r = d
        .call("DELETE", &format!("/api/v1/sessions/{sid}"), None, None)
        .await;
    assert!(r.code < 300, "{} {}", r.code, r.body);
    let model_now = || async {
        let r = d.call("GET", "/api/v1/seats", None, None).await;
        r.json["seats"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["seat_id"] == seat.as_str())
            .map(|s| s["model"].clone())
            .unwrap_or_default()
    };
    let model0 = model_now().await;

    for (what, body) in [
        (
            "restart",
            json!({"type": "seat_restart", "seat_id": seat, "idem_key": "pc-r1"}),
        ),
        (
            "model",
            json!({"type": "seat_model_set", "seat_id": seat, "model": "sonnet",
                   "idem_key": "pc-m1"}),
        ),
        (
            "clear",
            json!({"type": "seat_clear", "seat_id": seat,
                   "handoff_at": "2026-12-03T10:00:00Z", "idem_key": "pc-c1"}),
        ),
    ] {
        let before = n.load(Ordering::SeqCst);
        let r = post(body).await;
        assert_eq!(
            r.code, 403,
            "reason: {what}_dgrs_off_not_refused {}",
            r.body
        );
        assert_eq!(
            r.json["code"], "dgrs_needs_switch",
            "reason: {what} {}",
            r.body
        );
        no_window(&n, before, &r, what).await;
    }
    assert_eq!(
        model_now().await,
        model0,
        "reason: model_written_though_refused"
    );

    // a registered repo whose settings moved since: refused before any window
    let repo = dir.path().join("my-repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    std::fs::write(repo.join("a.txt"), "a").unwrap();
    git(&repo, &["add", "a.txt"]);
    git(
        &repo,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t.invalid",
            "commit",
            "-q",
            "-m",
            "a",
        ],
    );
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let hooks = dir.path().join("fixture-hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    let c = aibd::repos::check("my-repo", repo.to_str().unwrap(), &data, &hooks).unwrap();
    let reg = aibd::repos::Repo {
        name: c.name,
        path: c.top.to_string_lossy().into_owned(),
        remote: c.remote,
        manifest: c.manifest,
        added_at: 1,
    };
    std::fs::write(
        data.join("repos.json"),
        json!({"repos": [serde_json::to_value(&reg).unwrap()]}).to_string(),
    )
    .unwrap();
    std::fs::write(repo.join("CLAUDE.md"), "rules added after the registration").unwrap();
    let before = n.load(Ordering::SeqCst);
    let r = post(
        json!({"type": "seat_open", "provider": "claude", "mode": "dgrs",
                        "persona_uid": "un0eba", "idem_key": "pc-o1", "repo": "my-repo"}),
    )
    .await;
    assert_eq!(r.code, 400, "reason: changed_repo_not_refused {}", r.body);
    assert_eq!(r.json["reason"], "project_settings_changed", "{}", r.body);
    no_window(&n, before, &r, "repo").await;

    // a host seat with a repo: refused before the host seat's own window (repo_ready runs before
    // every ask of the open, not only the repo's)
    host_seat::managed_host(&data, "mh_p1");
    let before = n.load(Ordering::SeqCst);
    let r = post(
        json!({"type": "seat_open", "provider": "claude", "mode": "host",
                        "persona_uid": "un0eba", "idem_key": "pc-h1", "hosts": ["mh_p1"],
                        "repo": "my-repo"}),
    )
    .await;
    assert_eq!(r.code, 400, "reason: host_repo_not_refused {}", r.body);
    assert_eq!(r.json["reason"], "repo", "{}", r.body);
    no_window(&n, before, &r, "host_repo").await;
}
