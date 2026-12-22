#![allow(clippy::unwrap_used, clippy::expect_used)] // test code: a panic is the failure report

//! 測試座(aeb5c 12-16,COUNCIL-r40-chat-next6 開工前第 5 項):錄好的撞上限 / 429 / 400 輸出。
//! `apps/web/test/fixtures/testbed/engine-lines.tsv` 每一行是程式在這台真的印過的原文,
//! 加上兩個欄位:`account_relay::is_usage_limit_text` 與 `is_rate_limit_line` 該回什麼。
//! 卡住提醒(「撞到額度上限」)與換帳號都靠這兩支認字;這裡逐行核,檔裡少一行或讀不到也算紅,
//! 不會因為檔是空的就綠。

use aibd::account_relay::{is_rate_limit_line, is_usage_limit_text};
use std::path::Path;

fn rows() -> Vec<(bool, bool, String)> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/web/test/fixtures/testbed/engine-lines.tsv");
    let text = std::fs::read_to_string(&p).expect("engine-lines.tsv");
    let mut out = Vec::new();
    for (i, l) in text.lines().enumerate() {
        if l.starts_with('#') || l.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = l.splitn(5, '\t').collect();
        assert_eq!(f.len(), 5, "line {}: five tab-separated fields", i + 1);
        let bit = |s: &str| match s {
            "1" => true,
            "0" => false,
            x => panic!("line {}: {x:?} is not 1 or 0", i + 1),
        };
        out.push((bit(f[0]), bit(f[1]), f[4].to_owned()));
    }
    out
}

#[test]
fn every_recorded_engine_line_is_read_as_recorded() {
    let rows = rows();
    // 至少要有:用量滿(claude、codex、API 400 各一)、429、非額度的錯誤;少了就不算測過
    assert!(
        rows.iter().filter(|r| r.0).count() >= 4,
        "usage-limit lines"
    );
    assert!(
        rows.iter().any(|r| !r.0 && r.1),
        "a rate-limit line that is not a used-up account"
    );
    assert!(
        rows.iter().filter(|r| !r.0 && !r.1).count() >= 3,
        "errors that are no limit"
    );
    let mut bad = Vec::new();
    for (usage, rate, line) in &rows {
        let (u, r) = (is_usage_limit_text(line), is_rate_limit_line(line));
        if u != *usage || r != *rate {
            bad.push(format!(
                "usage {u} (want {usage}) rate {r} (want {rate}): {line}"
            ));
        }
    }
    assert!(
        bad.is_empty(),
        "read otherwise than recorded:\n{}",
        bad.join("\n")
    );
}

#[test]
fn a_used_up_account_is_always_also_a_rate_limit() {
    // 換帳號(saw_rate_limit)走 is_rate_limit_line;用量滿而它不認 ⇒ 卡住提醒亮了卻不會換
    for (usage, _, line) in rows() {
        if usage {
            assert!(
                is_rate_limit_line(&line),
                "used up but not a rate limit: {line}"
            );
        }
    }
    // 同一段 API 原文的第一句(「regain access on」在第二句,可能印在下一行):單看這句還不能說
    // 用量滿,換帳號那支仍要自己認得「usage limit」
    let first = "API Error: You have reached your specified API usage limits.";
    assert!(!is_usage_limit_text(first), "the end day is not said yet");
    assert!(
        is_rate_limit_line(first),
        "used up but not a rate limit: {first}"
    );
}
