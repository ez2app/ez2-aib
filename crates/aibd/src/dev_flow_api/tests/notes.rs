//! FLOW 3.3.3 記一筆 (3.3 做法 r3 §4, 補 r4-r5): the person's note handed to the writer with its
//! next answer, and answered on its 回頭看單. How often and to whom is tested in the file
//! (`aib_store::flow`, NTS2 and NTS3).

use super::*;
use crate::dev_flow_card::card_answer;
use crate::dev_flow_lookback::{Inbox, Letter, LOOKBACK_ID_PREFIX, SUBMIT};
use crate::dev_flow_notes::{answered, put_in, wake, NOTE_ADD, WAKE_KEY_PREFIX};
use aib_core::flowrec::event::{NOTE_PUT, NOTE_SENT};
use axum::response::IntoResponse;
use std::future::Future;
use std::task::Poll;

const WORDS: &str = "Mango-7731: the lid is blue, not red";

fn note(item: &str, key: &str) -> Value {
    json!({ "type": NOTE_ADD, "item": item, "text": WORDS, "idem_key": key })
}

/// The notes an answer of `status` with `body` to `seat` leaves with.
fn left_with(h: &Here, seat: &str, status: StatusCode, mut body: Value) -> Value {
    put_in(&h.db, &h.store, seat, status, &mut body, AT);
    body["notes"].clone()
}

fn card_notes(h: &Here, item: &str) -> Value {
    let got = card_answer(true, Ok(h.db.clone()), &h.store, item, &|_| None);
    ok(got)["notes"].clone()
}

/// Whether a letter told `seat` now that notes wait for it.
fn woken(h: &Here, seat: &str) -> bool {
    wake(&h.db, &h.store, &*h.notes, seat, AT).expect("wake")
}

// DNT8 (補 r5 L3) an idle seat is told that notes wait, one letter for all, how many and never a
// word; three times for the same ones, anew for one more; not in a turn, not a reviewer, and no
// more once they are handed over
#[test]
fn an_idle_writer_is_told_notes_wait_and_not_what_they_say() {
    let h = here();
    let item = h.item(&[A], &[B]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    ok(h.page(&note(&item, "n1")));
    ok(h.page(&note(&item, "n2")));
    h.notes.busy.lock().expect("busy").push(A.to_owned());
    assert!(!woken(&h, A), "reason: told_in_a_turn");
    h.notes.busy.lock().expect("busy").clear();
    assert!(!woken(&h, B), "reason: a_reviewer_told");
    let letters = || h.notes.to(WAKE_KEY_PREFIX).len();
    assert!(woken(&h, A) && letters() == 1, "reason: not_told");
    let text = h.notes.texts().pop().expect("a letter");
    assert!(text.contains(&item) && text.contains("2 則"), "{text}");
    assert!(!text.contains("Mango-7731"), "reason: words_in_a_letter");
    assert!(card_notes(&h, &item)[0].get("woken").is_none());
    assert!(woken(&h, A) && woken(&h, A), "reason: not_told_again");
    assert!(!woken(&h, A) && letters() == 3, "reason: told_without_end");
    let card = card_notes(&h, &item);
    assert_eq!(card[1]["woken"], 3, "reason: card_does_not_say");
    ok(h.page(&note(&item, "n3")));
    assert!(woken(&h, A) && letters() == 4, "reason: one_more_not_told");
    let left = left_with(&h, A, StatusCode::OK, json!({ "done": true }));
    assert_eq!(left.as_array().map(Vec::len), Some(3));
    assert!(!woken(&h, A), "reason: told_of_what_it_has");
}

// DNT9 (補 r5 L4) a seat whose task has not begun and that is not called to it is not told; the
// call there, it is. A letter that did not go is not counted
#[test]
fn a_seat_whose_turn_it_is_not_is_not_told() {
    let h = here();
    let msgs = crate::messages::scratch_db();
    let item = h.item(&[A], &[B]);
    let pear = h.another("Pear", &[C], &[D]);
    ok(h.split(&msgs, &called::need(&item, &pear, true, "w1")));
    assert!(h.steps.desk().now_for(A), "precondition: not_judged");
    ok(h.page(&note(&item, "n1")));
    assert!(!woken(&h, A), "reason: told_before_its_turn");
    ok(h.split(&msgs, &called::need(&item, &pear, false, "w2")));
    assert!(h.steps.desk().now_for(A), "precondition: not_judged");
    *h.notes.mute.lock().expect("mute") = true;
    assert!(!woken(&h, A), "reason: one_not_sent_counted");
    *h.notes.mute.lock().expect("mute") = false;
    for n in 0..3 {
        assert!(woken(&h, A), "reason: not_told {n}");
    }
    assert!(!woken(&h, A));
    assert_eq!(
        h.db.writers_under(&item).expect("writers"),
        std::collections::BTreeSet::from([A.to_owned()])
    );
}

/// No letter of another seat's.
struct NoLetters;

impl Inbox for NoLetters {
    fn open(&self, _: &str) -> Result<Vec<Letter>, String> {
        Ok(Vec::new())
    }

    fn ready(&self, _: &str, _: &str) -> Result<i64, String> {
        Err("no letter".to_owned())
    }

    fn close(&self, _: &str, _: &str, _: i64, _: &str) -> Result<(), String> {
        Err("no letter".to_owned())
    }
}

/// A's task at its 回頭看, another one beside it not begun.
fn at_lookback() -> (Here, String) {
    let h = here();
    h.steps.set_inbox(Arc::new(NoLetters));
    let p = h.project();
    let main = id_of(h.page(&add(&p, "Main", "m")));
    let pear = id_of(h.page(&add_under(&p, &main, "Pear", "t1")));
    let plum = id_of(h.page(&add_under(&p, &main, "Plum", "t2")));
    for (t, w) in [(&pear, A), (&plum, C)] {
        ok(h.page(&assign(t, "write", w, &format!("w-{t}"))));
        ok(h.page(&assign(t, "review", B, &format!("r-{t}"))));
    }
    ok(h.seat(A, &file(&pear, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&pear, "done", DONE_TEXT, "d1")));
    assert_eq!(
        h.cell(&pear).as_deref(),
        Some(LOOKBACK),
        "precondition: not_there"
    );
    (h, pear)
}

fn hand_in(h: &Here, task: &str, read: Value, key: &str) -> Said {
    let body = json!({
        "type": SUBMIT,
        "task": task,
        "adjust": "不用改,因為別席沒有動到這一塊",
        "no_suggestions": true,
        "read": read,
        "summary": "這一格做完了,下一個任務照原計畫接著做,不偏離主項目",
        "idem_key": key,
    });
    seat_answer(&h.cx(true), A, &body, h.fresh_as(LOOKBACK_ID_PREFIX))
}

// DNT1 the page writes a note and a seat does not; the same key once; what is no note is refused
#[test]
fn the_page_writes_a_note_and_a_seat_does_not() {
    let h = here();
    let item = h.item(&[A], &[B]);
    let by_seat = code(&h.seat(A, &note(&item, "n1")));
    assert_eq!(by_seat, (StatusCode::FORBIDDEN, "page_only".to_owned()));
    let v = ok(h.page(&note(&item, "n1")));
    assert_eq!(v["note"]["text"], WORDS);
    assert_eq!(ok(h.page(&note(&item, "n1"))), v, "reason: another_answer");
    let on_text = |words: &str, k: &str| {
        let mut b = note(&item, k);
        b["text"] = json!(words);
        h.page(&b)
    };
    for (k, words, why) in [
        ("t1", " ".to_owned(), "text"),
        ("t2", "字".repeat(2001), "text"),
        ("t3", "blue\u{202e}der".to_owned(), "text_hidden"),
        ("t4", "blue\u{1b}[2J".to_owned(), "text_hidden"),
        ("t5", "blue\u{200b}".to_owned(), "text_hidden"),
        ("t6", "blue\u{e0041}".to_owned(), "text_hidden"),
    ] {
        assert_eq!(code(&on_text(&words, k)).1, why, "reason: text_taken {k}");
    }
    let none = code(&h.page(&note("dfi_nope", "n3")));
    assert_eq!(none.0, StatusCode::NOT_FOUND);
    let on_card = card_notes(&h, &item);
    assert_eq!(
        on_card.as_array().map(Vec::len),
        Some(1),
        "reason: written_twice"
    );
    ok(on_text(&"字".repeat(2000), "t7"));
    ok(on_text("first\n\tsecond 👨\u{200d}👩 ❤\u{fe0f}", "t8"));
    assert!(
        on_card[0].get("with").is_none(),
        "reason: said_as_handed_over"
    );
}

// DNT2 the writer's next answer carries it, said as again the second time; a reviewer's, a
// refusal and a 202 do not and count as none; the card says whom it was handed to
#[test]
fn the_writers_next_answer_carries_the_note() {
    let h = here();
    let item = h.item(&[A], &[B]);
    ok(h.page(&note(&item, "n1")));
    let said = || json!({ "ticket": {} });
    assert!(
        left_with(&h, B, StatusCode::OK, said()).is_null(),
        "reason: to_a_reviewer"
    );
    let refused = json!({ "code": "not_at_step" });
    assert!(
        left_with(&h, A, StatusCode::CONFLICT, refused).is_null(),
        "reason: on_a_refusal"
    );
    assert!(
        left_with(&h, A, StatusCode::ACCEPTED, said()).is_null(),
        "reason: on_a_202"
    );
    let got = left_with(&h, A, StatusCode::OK, said());
    assert_eq!(got[0]["text"], WORDS, "reason: no_note");
    assert_eq!(got[0]["again"], false);
    let twice = left_with(&h, A, StatusCode::OK, said());
    assert_eq!(twice[0]["again"], true, "reason: again_not_said");
    assert!(
        left_with(&h, A, StatusCode::OK, said()).is_null(),
        "reason: a_third_time"
    );
    let with = card_notes(&h, &item)[0]["with"].clone();
    assert_eq!(
        with,
        json!([{ "seat": A, "sent_at": AT }]),
        "reason: not_whom_or_when"
    );
}

// DNT3 (補 r5 M1) the asker hung up: the act is done, and no note is written as handed over; one
// that waits gets it
#[tokio::test]
async fn a_note_is_not_handed_to_an_asker_that_hung_up() {
    let h = here();
    let item = h.item(&[A], &[B]);
    ok(h.page(&note(&item, "n1")));
    let at = || (Ok(h.db.clone()), h.store.clone());
    let said = || (StatusCode::OK, axum::Json(json!({ "done": true }))).into_response();
    let (go, wait) = tokio::sync::oneshot::channel::<()>();
    let (tell, told) = tokio::sync::oneshot::channel::<()>();
    let act = async move {
        let _ = wait.await;
        let _ = tell.send(());
        said()
    };
    let kind = || TICKET_FILE.to_owned();
    let mut asked = Box::pin(answered("dnt3", kind(), Some(A.to_owned()), at(), act));
    let polled = std::future::poll_fn(|cx| Poll::Ready(asked.as_mut().poll(cx)));
    assert!(polled.await.is_pending(), "precondition: not_done_yet");
    drop(asked);
    go.send(()).expect("reason: dropped_with_the_asker");
    told.await.expect("reason: the_act_not_done");
    // what follows the act is done too before the look
    for n in 0.. {
        if crate::dev_flow_desk::running("dnt3") == 0 {
            break;
        }
        assert!(n < 5_000, "reason: the_act_never_ended");
        // a test's short poll of at most 10 s, no timer to register (ADR 0005 named exception)
        #[allow(clippy::disallowed_methods)]
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }
    assert!(
        card_notes(&h, &item)[0].get("with").is_none(),
        "reason: handed_to_nobody"
    );
    // one that waits has it, once more with its next, and no third time
    let mut got = Vec::new();
    for _ in 0..3 {
        let act = async move { said() };
        let r = answered("dnt3b", kind(), Some(A.to_owned()), at(), act).await;
        let bytes = axum::body::to_bytes(r.into_body(), usize::MAX).await;
        let v: Value = serde_json::from_slice(&bytes.expect("body")).expect("json");
        assert_eq!(v["done"], true, "reason: the_acts_own_answer_changed");
        got.push(v["notes"].clone());
    }
    assert_eq!(got[0][0]["text"], WORDS, "reason: no_note");
    assert_eq!(got[0][0]["again"], false, "reason: the_lost_one_counted");
    assert_eq!(got[1][0]["again"], true, "reason: not_once_more");
    assert!(got[2].is_null(), "reason: a_third_time");
}

// DNT7 (補 r4 2; aeb5c cb8179402 L1) a note on an item above goes to each seat that writes a
// task under it, each with its own count; not for a task put aside or done
#[test]
fn a_note_above_goes_to_each_writer_under_it() {
    let h = here();
    let p = h.project();
    let main = id_of(h.page(&add(&p, "Main", "m")));
    let pear = id_of(h.page(&add_under(&p, &main, "Pear", "t1")));
    let plum = id_of(h.page(&add_under(&p, &main, "Plum", "t2")));
    let fig = id_of(h.page(&add_under(&p, &main, "Fig", "t3")));
    for (t, w) in [(&pear, A), (&plum, C), (&fig, D)] {
        ok(h.page(&assign(t, "write", w, &format!("w-{t}"))));
    }
    ok(h.page(&skip(&fig, 1, "later", "k1")));
    let n = text(&ok(h.page(&note(&main, "n1")))["note"]["id"]);
    let next = |seat: &str| left_with(&h, seat, StatusCode::OK, json!({ "done": true }));
    for seat in [A, C] {
        let got = next(seat);
        assert_eq!(got[0]["id"], json!(n), "reason: not_from_above {seat}");
        assert_eq!(got[0]["item"], json!(main));
        assert_eq!(got[0]["again"], false, "reason: anothers_count {seat}");
    }
    assert!(next(D).is_null(), "reason: for_a_task_put_aside");
    // accepted: nothing more goes to its writer
    let h = here();
    let item = h.done_item();
    ok(h.page(&note(&item, "n1")));
    let yes = accept(&item, VERDICT_OK, "v1");
    let ticket = asked(h.page(&yes));
    ok(h.page(&with_ticket(&yes, &ticket)));
    let got = left_with(&h, A, StatusCode::OK, json!({ "done": true }));
    assert!(got.is_null(), "reason: for_a_task_done");
}

// DSK6 (3.3.8; aeb5c on its 做法 r1 M1) a task put aside on the page: no note is written on it, its
// writer gets none and is not woken; brought back, both
#[test]
fn a_task_put_aside_takes_and_gives_no_note_until_it_is_back() {
    use super::called::put;
    use crate::dev_flow_split::{ITEM_DEFER, ITEM_UNDEFER};
    let h = here();
    let msgs = crate::messages::scratch_db();
    let pear = h.another("Pear", &[A], &[B]);
    h.another("Fig", &[C], &[B]);
    ok(h.page(&note(&pear, "n1")));
    put(&h, &msgs, ITEM_DEFER, &pear, "d1");
    let no = code(&h.page(&note(&pear, "n2")));
    assert_eq!(no.1, "already_skipped", "reason: note_taken_while_aside");
    assert!(!woken(&h, A), "reason: woken_for_a_task_put_aside");
    let next = || left_with(&h, A, StatusCode::OK, json!({ "done": true }));
    assert!(next().is_null(), "reason: given_for_a_task_put_aside");
    put(&h, &msgs, ITEM_UNDEFER, &pear, "u1");
    assert_eq!(next()[0]["text"], WORDS, "reason: lost_with_it");
    ok(h.page(&note(&pear, "n3")));
}

// DNT4 (補 r4a, r5 L1, L2) the sheet is refused while a note was not handed over; then it names
// the note, and one that leaves it out gets its words; the answer is on the card
#[test]
fn the_sheet_waits_for_the_note_and_answers_it() {
    let (h, pear) = at_lookback();
    let n = text(&ok(h.page(&note(&pear, "n1")))["note"]["id"]);
    let got = hand_in(&h, &pear, json!([]), "s1");
    let first = (StatusCode::CONFLICT, "notes_first".to_owned());
    assert_eq!(code(&got), first, "reason: a_note_not_seen_let_by");
    let v = got.expect("answer").1;
    assert_eq!(v["waiting"], 1);
    let carried = left_with(&h, A, StatusCode::CONFLICT, v);
    assert_eq!(
        carried[0]["id"],
        json!(n),
        "reason: refused_without_the_note"
    );
    let got = hand_in(&h, &pear, json!([]), "s2");
    assert_eq!(code(&got).1, "read_mismatch", "reason: a_note_left_out");
    let v = got.expect("answer").1;
    assert_eq!(v["missing_notes"][0]["text"], WORDS, "reason: an_id_alone");
    let odd = json!([{ "kind": "note", "id": n, "rev": 1, "how": "改藍色" }]);
    let odd = code(&hand_in(&h, &pear, odd, "s3")).1;
    assert_eq!(odd, "invalid_request", "reason: a_note_with_a_rev");
    let read = json!([{ "kind": "note", "id": n, "how": "改藍色" }]);
    let r = ok(hand_in(&h, &pear, read, "s4"));
    assert_eq!(r["lookback"]["status"], "ok");
    let with = card_notes(&h, &pear)[0]["with"][0].clone();
    assert_eq!(with["how"], "改藍色", "reason: not_answered");
    assert_eq!(with["lookback"], r["lookback"]["id"]);
    let more = left_with(&h, A, StatusCode::OK, json!({ "done": true }));
    assert!(more.is_null(), "reason: an_answered_note_again");
}

// DNT6 (18992 r2 L1; afb95 cb8179402 L2, L4) many long notes: the writer's read and the refused
// sheet name each, with the words of those that fit in one answer and how many have none; the
// rest is read one by one; a reviewer has none of it
#[test]
fn many_notes_are_all_named_and_their_words_held_to_one_answer() {
    let (h, pear) = at_lookback();
    let mut ids = Vec::new();
    for n in 0..4 {
        let mut b = note(&pear, &format!("n{n}"));
        b["text"] = json!("字".repeat(1900));
        ids.push(text(&ok(h.page(&b))["note"]["id"]));
    }
    for _ in 0..4 {
        left_with(&h, A, StatusCode::OK, json!({ "done": true }));
    }
    let see = |seat: &str, more: Value| {
        let mut b = json!({ "type": TASK_READ, "item": pear });
        for (k, v) in more.as_object().expect("object") {
            b[k.as_str()] = v.clone();
        }
        h.seat(seat, &b)
    };
    let held = |list: &Value, cut: &Value| {
        let list = list.as_array().expect("reason: no_list").clone();
        let named: HashSet<String> = list.iter().map(|n| text(&n["id"])).collect();
        assert_eq!(
            named,
            ids.iter().cloned().collect(),
            "reason: a_note_not_named"
        );
        let whole = list.iter().filter(|n| n["text"].is_string()).count();
        assert_eq!(
            (whole, cut),
            (2, &json!(2)),
            "reason: not_held_to_one_answer"
        );
        text(&list[3]["id"])
    };
    let v = ok(see(A, json!({})));
    let last = held(&v["notes_unanswered"], &v["notes_unanswered_cut"]);
    let one = ok(see(A, json!({ "note": last })));
    assert_eq!(
        one["note"]["text"],
        "字".repeat(1900),
        "reason: the_rest_not_read"
    );
    let got = hand_in(&h, &pear, json!([]), "s1").expect("answer").1;
    assert_eq!(got["code"], "read_mismatch");
    held(&got["missing_notes"], &got["missing_notes_cut"]);
    let theirs = ok(see(B, json!({})));
    assert!(
        theirs.get("notes_unanswered").is_none(),
        "reason: to_a_reviewer"
    );
    assert!(
        see(B, json!({ "note": ids[0] })).is_err(),
        "reason: to_a_reviewer"
    );
}

// DNT5 (R32) the events of a note have its id and never its words
#[test]
fn a_notes_events_have_none_of_its_words() {
    let h = here();
    let item = h.item(&[A], &[B]);
    ok(h.page(&note(&item, "n1")));
    assert!(!left_with(&h, A, StatusCode::OK, json!({ "done": true })).is_null());
    let of = crate::dev_flow::aggregate_of(&h.project());
    let all = h.store.events_of(&of, 0, 100).expect("events");
    for kind in [NOTE_PUT, NOTE_SENT] {
        let one = all.iter().filter(|e| e.event_type == kind).count();
        assert_eq!(one, 1, "reason: not_told_once {kind}");
    }
    let words = all.iter().any(|e| e.payload.to_string().contains("Mango"));
    assert!(!words, "reason: words_in_an_event");
}
