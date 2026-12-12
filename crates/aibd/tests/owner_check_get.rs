#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep

//! ebab8 11-26 03:28: the page reads this machine's owner-check class from a GET (the
//! "check again" button is the same GET). Only a paired page reads it; it changes nothing.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::Daemon;

#[tokio::test(flavor = "multi_thread")]
async fn a_paired_page_reads_the_owner_check_class_and_nothing_else_does() {
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    let mut d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;

    let r = d
        .call("GET", "/api/v1/owner-check", Some(&page), None)
        .await;
    assert_eq!(r.code, 200, "{}", r.body);
    if cfg!(windows) {
        // which class depends on the machine and on who started the test (over ssh: not_at_desk):
        // one of the six is said (owner_probe_win WinClass::word), with its words
        assert_eq!(r.json["platform"], "windows", "{}", r.body);
        assert!(
            matches!(
                r.json["class"].as_str(),
                Some(
                    "not_at_desk"
                        | "hello_hardware"
                        | "hello_software"
                        | "hello_key_unknown"
                        | "no_hello"
                        | "unknown"
                )
            ),
            "reason: class_not_one_of_the_six {}",
            r.body
        );
        assert!(
            r.json["words"].as_str().is_some_and(|w| !w.is_empty()),
            "reason: no_words_on_windows {}",
            r.body
        );
    } else {
        // not Windows: the platform, no class, no words
        assert_ne!(r.json["platform"], "windows", "{}", r.body);
        assert!(
            r.json["class"].is_null(),
            "reason: class_off_windows {}",
            r.body
        );
    }
    assert_eq!(r.json["class_is_final"], false, "{}", r.body);

    // (the harness sends its start-up token when given none: a wrong one is the case here)
    let r = d
        .call("GET", "/api/v1/owner-check", Some("not-a-token"), None)
        .await;
    assert_eq!(r.code, 401, "reason: read_with_a_wrong_token {}", r.body);
    // 3e53b on 5921f6e14f (c2f0b N1): how many fingerprint windows are left is read only with a
    // confirmed page credential; a wrong token and an unconfirmed page get no touch field.
    // No positive control here (f163c N1 on 7e2118594a): this test aibd has no owner check set
    // up (no fingerprint key), so even a confirmed page reads no touch; what guards the route is
    // the refusal itself (code != 200), and the knife AG1 bites on that. The touch fields are
    // checked where they are made: owner_ok a_no_cools_the_window_and_an_hour_holds_six.
    assert!(
        r.json["touch"].is_null(),
        "reason: touch_without_a_credential {}",
        r.body
    );
    let unconfirmed = d.page(false).await;
    let r = d
        .call("GET", "/api/v1/owner-check", Some(&unconfirmed), None)
        .await;
    assert!(
        r.code != 200 && r.json["touch"].is_null(),
        "reason: touch_to_an_unconfirmed_page {} {}",
        r.code,
        r.body
    );
    let r = d
        .call("POST", "/api/v1/owner-check", Some(&page), Some("{}"))
        .await;
    // refused either way: the guard stops a page write first (403 page_write_not_allowed),
    // and the route has no POST (405)
    assert!(matches!(r.code, 403 | 405), "reason: written_to {}", r.body);

    d.shutdown().await;
}
