#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout
#![cfg(unix)]

//! 「AIB 主機」's stream `GET /api/v1/plugins/aib-host/data/host.samples@1` (plugin spec r4 §8;
//! 9ad07 12-15): where a machine really is (`reach`, from `ssh -G`) is read by the built-in page
//! on this computer only; a seat's token and a user folder page (one an AI can write) get 403.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon};

const DATA: &str = "/api/v1/plugins/aib-host/data/host.samples@1";

#[tokio::test(flavor = "multi_thread")]
async fn the_host_stream_is_read_by_the_built_in_page_only() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("hosts.json");
    std::fs::write(
        &file,
        r#"{"hosts": [{"name": "nick", "ssh": "probe-user@nohost.invalid"}]}"#,
    )
    .unwrap();
    std::env::set_var("AIB_HOSTS_FILE", &file);
    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;
    let r = d.call("GET", DATA, Some(&page), None).await;
    assert_eq!(r.code, 200, "reason: built_in_page_refused {}", r.body);
    assert_eq!(r.json["stream"], "host.samples@1", "{}", r.body);
    assert!(
        !r.body.contains("nohost") && !r.body.contains("probe-user"),
        "reason: where_shown_unsampled {}",
        r.body
    );
    // a user folder page: the handler's own check
    let user = d.page_form(true, "&to=user").await;
    let r = d.call("GET", DATA, Some(&user), None).await;
    assert_eq!(r.code, 403, "reason: user_page_reads {}", r.body);
    assert_eq!(
        r.json["code"], "plugin_data_built_in_page_only",
        "{}",
        r.body
    );
    // a seat's token: refused before the handler (a seat reads no plugin data)
    let (seat, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let tok = aibd::seat_token::tokens().issue(&seat).unwrap();
    let r = d.call("GET", DATA, Some(&tok), None).await;
    assert_eq!(r.code, 403, "reason: seat_reads {}", r.body);
    assert_eq!(
        r.json["code"], "page_write_not_allowed",
        "reason: seat_reads {}",
        r.body
    );
    // another stream or plugin: nothing
    let r = d
        .call(
            "GET",
            "/api/v1/plugins/aib-host/data/other@1",
            Some(&page),
            None,
        )
        .await;
    assert_eq!(r.code, 404, "{}", r.body);
    d.shutdown().await;
}
