#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep
#![cfg(unix)]

//! 9ad07 12-15 (Andy's r40o screenshot: every seat's answer was 「沒做成:You've hit your weekly
//! limit · resets Dec 18 at 8pm (Asia/Taipei) · out of usage credits」): a turn that failed on
//! its account's limit comes back to the conversation in aibd's words, with when it frees in the
//! page's zone and `usage_limit` on the post; none of the program's English. Any other failure
//! keeps 「沒做成:<原因>」.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{seat_dir, Daemon, Reply};
use serde_json::{json, Value};

/// The month (1-12) and day of the civil date `days` after 1970-01-01 (H. Hinnant's
/// civil_from_days), so the test needs no calendar crate.
fn month_day(days: i64) -> (i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (m, d)
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// A limit sentence as the program says it, resetting at 8pm Taipei two days after `now` (the
/// Taipei day of `now` plus two: never a fixed date, which reads as no time once past and as next
/// year's past the 40-day cap), and the time the page shows for that same instant in aibd's own
/// display zone ([`aibd::display::display_tz`], Taipei unless set): the host's zone plays no part.
fn reset_in_two_days(now: i64) -> (String, String) {
    const TAIPEI: i64 = 8 * 3600;
    let day = (now + TAIPEI).div_euclid(86_400) + 2;
    let (m, d) = month_day(day);
    let name = usize::try_from(m - 1)
        .ok()
        .and_then(|i| MONTHS.get(i))
        .unwrap();
    let at = day * 86_400 + 20 * 3600 - TAIPEI;
    let off = aibd::display::display_tz()["offset_hours"]
        .as_i64()
        .unwrap();
    let local = at + off * 3600;
    let (sm, sd) = month_day(local.div_euclid(86_400));
    let secs = local.rem_euclid(86_400);
    (
        format!("resets {name} {d} at 8pm (Asia/Taipei)"),
        format!("{sm}/{sd} {:02}:{:02}", secs / 3600, secs % 3600 / 60),
    )
}

/// The control on a fixed clock (afb95 appendix 2): the screenshot's sentence three days early,
/// and a reset said in late December for January 1, read as next year's and shown as 1/1.
#[test]
fn a_reset_sentence_on_a_fixed_clock_is_read_and_shown() {
    use aibd::account_relay::{reset_from_text, LimitSaid};
    let line = "You've hit your weekly limit \u{b7} resets Dec 18 at 8pm (Asia/Taipei) \u{b7} out of usage credits";
    // 2026-12-15 00:00 UTC ⇒ 2026-12-18 12:00 UTC
    assert_eq!(
        reset_from_text(line, 1_797_292_800),
        Some(1_797_595_200),
        "reason: fixed_reset_misread"
    );
    // 2026-12-30 00:00 UTC, "Jan 1" ⇒ 2027-01-01 12:00 UTC
    let at = reset_from_text("resets Jan 1 at 8pm (Asia/Taipei)", 1_798_588_800);
    assert_eq!(at, Some(1_798_804_800), "reason: new_year_misread");
    let tz = serde_json::json!({"name": "Asia/Taipei", "offset_hours": 8, "label": "台北"});
    let said = LimitSaid {
        family: None,
        label: None,
        resets_at: at,
        trouble: None,
        relay_off: None,
    };
    assert!(
        aibd::reply_back::limit_words(&said, &tz).contains("1/1 20:00"),
        "reason: new_year_not_shown"
    );
    // the helper the live test builds from, on the same days
    assert_eq!(
        reset_in_two_days(1_797_292_800 - 2 * 86_400).0,
        "resets Dec 15 at 8pm (Asia/Taipei)"
    );
    assert_eq!(
        reset_in_two_days(1_798_588_800).0,
        "resets Jan 1 at 8pm (Asia/Taipei)",
        "reason: helper_year_end"
    );
}

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

/// The seat's brought-back post answering `pid`, once it is there.
async fn answer(d: &Daemon, page: &str, t: &str, pid: &str) -> Value {
    let mut last = String::new();
    for _ in 0..50 {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let v = d
            .call("GET", &format!("/api/v1/threads/{t}"), Some(page), None)
            .await;
        assert_eq!(v.code, 200, "{}", v.body);
        let posts = v.json["posts"].as_array().cloned().unwrap_or_default();
        if let Some(p) = posts
            .into_iter()
            .find(|p| p["reply_to"] == pid && p["auto"] == "turn_failed")
        {
            return p;
        }
        last = v.body;
    }
    panic!("reason: nothing_brought_back {last}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_turn_at_its_accounts_limit_comes_back_in_aibds_words() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let (a, _) = d.open("safe", &seat_dir(dir.path(), "a")).await;
    let page = d.page(true).await;
    let r = act(
        &d,
        &page,
        json!({"type": "thread_open", "title": "上限",
               "members": [{"seat": a, "role": "observer"}]}),
    )
    .await;
    assert_eq!(r.code, 201, "{}", r.body);
    let t = r.json["thread"]["thread_id"].as_str().unwrap().to_string();
    // no `to`: nothing is delivered, so no turn of the test's program answers first; the
    // origin is noted by hand as seat_send::redeliver would
    let ask = |text: &str| json!({"type": "thread_send", "thread_id": t, "body": text});
    let now = || {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64
    };

    let r = act(&d, &page, ask("做一件事")).await;
    assert_eq!(r.code, 201, "{}", r.body);
    let pid = r.json["post"]["message_id"].as_str().unwrap().to_owned();
    aibd::reply_back::note(&a, &t, &pid, now() - 1);
    let (said, shown) = reset_in_two_days(now());
    let result = format!("You've hit your weekly limit \u{b7} {said} \u{b7} out of usage credits");
    aibd::reply_back::heard(
        &a,
        json!({"type": "result", "subtype": "success", "is_error": true, "result": result})
            .to_string()
            .as_bytes(),
    );
    let p = answer(&d, &page, &t, &pid).await;
    let body = p["body"].as_str().unwrap_or_default();
    assert!(!body.contains("hit your"), "reason: english_posted {p}");
    assert!(
        !body.starts_with("沒做成"),
        "reason: limit_as_any_failure {p}"
    );
    assert!(body.contains("用量到上限"), "reason: limit_not_said {p}");
    assert!(body.contains(&shown), "reason: reset_not_said {shown} {p}");
    assert!(
        p["usage_limit"]["resets_at"].as_u64().is_some(),
        "reason: usage_limit_not_on_post {p}"
    );
    assert_eq!(p["failed"], p["body"], "reason: failed_kept_english {p}");
    assert!(p["calls"].as_array().is_none_or(|c| c.is_empty()));

    // any other failure keeps its own words
    let r = act(&d, &page, ask("再一件")).await;
    assert_eq!(r.code, 201, "{}", r.body);
    let pid = r.json["post"]["message_id"].as_str().unwrap().to_owned();
    aibd::reply_back::note(&a, &t, &pid, now() - 1);
    aibd::reply_back::heard(
        &a,
        br#"{"type":"result","subtype":"success","is_error":true,"result":"API Error: 429 Too Many Requests"}"#,
    );
    let p = answer(&d, &page, &t, &pid).await;
    assert_eq!(
        p["body"], "沒做成:API Error: 429 Too Many Requests",
        "reason: other_failure_said_limit {p}"
    );
    assert!(
        p.get("usage_limit").is_none(),
        "reason: usage_limit_on_other {p}"
    );
    d.shutdown().await;
}
