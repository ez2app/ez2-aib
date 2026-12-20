//! A safe or work seat answers, once, a letter a full-permission seat sent it (r46;
//! DESIGN-r46-reply-once-18992-1218 r2, afb95 REVIEW-r46-reply-once c3ba46d928a6cc79 + appendix
//! 4ec15e2aa4cd4363).
//!
//! The allowance is data on the letter aibd recorded, `reply_allow {left, max_bytes, until,
//! used_by}`, written only on a dgrs seat's letter to a safe or work seat. An answer names it
//! with `reply_to`; it is spent on the row by its revision (compare-and-set) before the answer
//! is stored, and not given back when the delivery later fails (L2). The answer itself carries
//! no allowance, so nothing is a channel: one letter, one answer.
//!
//! What reaches the dgrs seat's terminal is never the answer: one line with no content, aibd's
//! own words, the sender's code and the letter's id from aibd's rows (M1). The dgrs seat reads
//! the answer with message_read, as data.
//!
//! Who may edit the row (M3): safe seats have chat only; work seats run in claude's sandbox with
//! writes in their own folder and the data folder's reads denied (seats.rs work_deny_list), so
//! messages.sqlite is outside every seat's reach. The Windows work-seat sandbox is
//! not_yet_windows_verified (afb95 appendix 1). A program of the same account outside any seat
//! can do anything that account can (GUIDE-same-user-ai-threat-model); this does not pretend
//! otherwise.
use serde_json::{json, Map, Value};

/// The most bytes an answer has.
pub const MAX_BYTES: usize = 4096;
/// How long a letter can be answered, from when it was sent.
pub const KEEP_SECS: i64 = 24 * 60 * 60;
/// The modes that may answer a dgrs seat's letter once.
pub const ANSWERING_MODES: [&str; 2] = ["safe", "work"];
/// The sender's answer when the receiver may answer once (beside `reply_path: "once"`).
pub const ONCE_WORDS: &str =
    "this seat can answer this letter once (up to 4096 bytes, within 24 hours); its answer waits in your inbox";

/// The allowance a letter from `from_mode` to `to_mode` sent at `sent_at` carries, or none.
pub fn allowance(from_mode: Option<&str>, to_mode: Option<&str>, sent_at: i64) -> Option<Value> {
    let answers = to_mode.is_some_and(|m| ANSWERING_MODES.contains(&m));
    (from_mode == Some("dgrs") && answers).then(
        || json!({"left": 1, "max_bytes": MAX_BYTES, "until": sent_at + KEEP_SECS, "used_by": []}),
    )
}

/// Whether `from` (the answering seat's id) may answer `orig` (the letter aibd recorded) by a
/// letter to `to` of `len` bytes at `now`. The codes are the refusal's.
pub fn may_answer(
    orig: &aib_store::MessageRow,
    from: &str,
    to: &str,
    now: i64,
    len: usize,
) -> Result<(), &'static str> {
    // the letter came to this seat
    if orig.to_key != format!("seat:{from}") {
        return Err("reply_not_found");
    }
    // M2: the answer goes back to the letter's sender, by the sender aibd recorded
    if orig.from_key != format!("seat:{to}") {
        return Err("reply_not_allowed");
    }
    // a seat's letter only: no page's, system's, flow's or imported row grants an answer
    let by_seat = orig.item.get("sender_kind").and_then(Value::as_str) == Some("seat");
    let Some(allow) = orig.item.get("reply_allow").filter(|_| by_seat) else {
        return Err("reply_not_allowed");
    };
    if allow.get("left").and_then(Value::as_i64).unwrap_or(0) < 1 {
        return Err("reply_used");
    }
    let until = allow.get("until").and_then(Value::as_i64).unwrap_or(0);
    if now > until {
        return Err("reply_expired");
    }
    if len > MAX_BYTES {
        return Err("reply_too_long");
    }
    Ok(())
}

/// The letter's item with one answer spent: `left` down by one, `answer_id` added to `used_by`.
pub fn spent(item: &Map<String, Value>, answer_id: &str) -> Option<Map<String, Value>> {
    let mut item = item.clone();
    let allow = item.get_mut("reply_allow")?.as_object_mut()?;
    let left = allow.get("left").and_then(Value::as_i64)?;
    allow.insert("left".into(), json!(left - 1));
    let used = allow.entry("used_by").or_insert_with(|| json!([]));
    used.as_array_mut()?.push(json!(answer_id));
    Some(item)
}

/// Whether `answer_id` is one this letter's allowance was spent on (a queued answer is
/// delivered again only then).
pub fn spent_on(orig: &aib_store::MessageRow, answer_id: &str) -> bool {
    orig.item
        .get("reply_allow")
        .and_then(|a| a.get("used_by"))
        .and_then(Value::as_array)
        .is_some_and(|u| u.iter().any(|x| x.as_str() == Some(answer_id)))
}

/// The one line typed into the dgrs seat for an answer (M1): no word of the answer, only who
/// answered (its code from aibd's seat row) and which letter (aibd's id).
pub fn notice_text(sender_code: &str, letter_id: &str) -> String {
    format!("{sender_code} answered your letter {letter_id}; read it with message_read")
}

/// The words of each refusal.
pub fn refusal_words(code: &str) -> &'static str {
    match code {
        "reply_not_found" => "no letter with that id came to you",
        "reply_not_allowed" => {
            "that letter gives no answer back (it was not a full-permission seat's letter to you, or the answer is not to its sender)"
        }
        "reply_used" => "you already answered that letter once",
        "reply_expired" => "the time to answer that letter has ended",
        "reply_too_long" => "an answer to a full-permission seat is at most 4096 bytes",
        _ => "not sent",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "seat_aaaaaaaaaaaaaaaa";
    const B: &str = "seat_bbbbbbbbbbbbbbbb";
    const C: &str = "seat_cccccccccccccccc";
    const T: i64 = 1_800_000_000;

    fn letter(from: &str, to: &str, allow: Option<Value>) -> aib_store::MessageRow {
        let mut item = Map::new();
        item.insert("sender_kind".into(), json!("seat"));
        if let Some(a) = allow {
            item.insert("reply_allow".into(), a);
        }
        aib_store::MessageRow {
            message_id: "q_0000000000000001".into(),
            thread_id: "t".into(),
            from_key: format!("seat:{from}"),
            to_key: format!("seat:{to}"),
            created: String::new(),
            created_unix: T,
            updated: String::new(),
            rev: 1,
            item,
            body: None,
            body_sha256: String::new(),
            len: 0,
            idem_owner: None,
            idem_key: None,
            journaled: false,
        }
    }

    #[test]
    fn only_a_dgrs_seats_letter_to_a_safe_or_work_seat_carries_one_answer() {
        let a = allowance(Some("dgrs"), Some("safe"), T).expect("reason: dgrs_to_safe_none");
        assert_eq!(a["left"], 1);
        assert_eq!(a["max_bytes"], 4096);
        assert_eq!(a["until"], T + 86_400, "reason: until_wrong");
        assert_eq!(a["used_by"], json!([]));
        assert!(
            allowance(Some("dgrs"), Some("work"), T).is_some(),
            "reason: work_none"
        );
        for (f, t) in [
            (Some("safe"), Some("safe")),
            (Some("work"), Some("dgrs")),
            (Some("dgrs"), Some("dgrs")),
            (Some("dgrs"), Some("host")),
            (None, Some("safe")),
        ] {
            assert!(
                allowance(f, t, T).is_none(),
                "reason: allowance_on {f:?} {t:?}"
            );
        }
    }

    #[test]
    fn an_answer_goes_to_the_letters_sender_once_within_its_time_and_size() {
        let allow = allowance(Some("dgrs"), Some("safe"), T);
        let l = letter(A, B, allow);
        assert_eq!(may_answer(&l, B, A, T, 10), Ok(()));
        // M2: to another seat than the sender
        assert_eq!(
            may_answer(&l, B, C, T, 10),
            Err("reply_not_allowed"),
            "reason: to_c_taken"
        );
        // a letter that came to another seat
        assert_eq!(
            may_answer(&l, C, A, T, 10),
            Err("reply_not_found"),
            "reason: not_mine_taken"
        );
        // time: until is in, one second after is out
        assert_eq!(
            may_answer(&l, B, A, T + KEEP_SECS, 10),
            Ok(()),
            "reason: until_out"
        );
        assert_eq!(
            may_answer(&l, B, A, T + KEEP_SECS + 1, 10),
            Err("reply_expired"),
            "reason: late_taken"
        );
        // size: 4096 bytes in, 4097 out
        assert_eq!(may_answer(&l, B, A, T, 4096), Ok(()), "reason: max_out");
        assert_eq!(
            may_answer(&l, B, A, T, 4097),
            Err("reply_too_long"),
            "reason: long_taken"
        );
        // spent once: the second is refused
        let item = spent(&l.item, "q_answer1").expect("spent");
        let used = aib_store::MessageRow { item, ..l.clone() };
        assert_eq!(
            may_answer(&used, B, A, T, 10),
            Err("reply_used"),
            "reason: twice_taken"
        );
        assert!(spent_on(&used, "q_answer1"), "reason: used_by_not_kept");
        assert!(!spent_on(&used, "q_other"), "reason: any_answer_spent");
        assert!(!spent_on(&l, "q_answer1"));
    }

    #[test]
    fn a_letter_without_an_allowance_or_not_a_seats_grants_nothing() {
        let l = letter(A, B, None);
        assert_eq!(
            may_answer(&l, B, A, T, 1),
            Err("reply_not_allowed"),
            "reason: no_allow_taken"
        );
        let mut page = letter(A, B, allowance(Some("dgrs"), Some("safe"), T));
        page.item.insert("sender_kind".into(), json!("person"));
        assert_eq!(
            may_answer(&page, B, A, T, 1),
            Err("reply_not_allowed"),
            "reason: page_letter_grants"
        );
    }

    #[test]
    fn the_typed_notice_carries_no_word_of_the_answer() {
        // afb95 appendix 1: a long, distinctive answer in several scripts and full width; none of
        // its words is one of the notice's own (the notice says "answered")
        let answer = "回覆ＡＢＣ：検証の結果は良好です。결과는 좋습니다. The finding: NOT typed — 全形テキスト１２３";
        let n = notice_text("bbbbb", "q_0000000000000001");
        for w in answer.split_whitespace() {
            assert!(!n.contains(w), "reason: answer_typed {w}");
        }
        assert!(n.contains("bbbbb") && n.contains("q_0000000000000001"));
        assert!(n.contains("message_read"));
    }
}
