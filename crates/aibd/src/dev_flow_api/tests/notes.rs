//! FLOW 3.3.3 記一筆 (3.3 做法 r3 §4, 補 r4-r5): the person's note handed to the writer with its
//! next answer, and answered on its 回頭看單. How often and to whom is tested in the file
//! (`aib_store::flow`, NTS2 and NTS3).

use super::*;
use crate::dev_flow_card::card_answer;
use crate::dev_flow_lookback::{Inbox, Letter, LOOKBACK_ID_PREFIX, SUBMIT};
use crate::dev_flow_notes::{answered, put_in, NOTE_ADD};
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
    ok(card_answer(true, Ok(h.db.clone()), &h.store, item))["notes"].clone()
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
    assert_eq!(h.cell(&pear).as_deref(), Some(LOOKBACK), "precondition: not_there");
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
    let mut blank = note(&item, "n2");
    blank["text"] = json!(" ");
    assert_eq!(code(&h.page(&blank)).1, "text");
    let none = code(&h.page(&note("dfi_nope", "n3")));
    assert_eq!(none.0, StatusCode::NOT_FOUND);
    let on_card = card_notes(&h, &item);
    assert_eq!(on_card.as_array().map(Vec::len), Some(1), "reason: written_twice");
    assert!(on_card[0].get("with").is_none(), "reason: said_as_handed_over");
}

// DNT2 the writer's next answer carries it, said as again the second time; a reviewer's, a
// refusal and a 202 do not and count as none; the card says whom it was handed to
#[test]
fn the_writers_next_answer_carries_the_note() {
    let h = here();
    let item = h.item(&[A], &[B]);
    ok(h.page(&note(&item, "n1")));
    let said = || json!({ "ticket": {} });
    assert!(left_with(&h, B, StatusCode::OK, said()).is_null(), "reason: to_a_reviewer");
    let refused = json!({ "code": "not_at_step" });
    assert!(left_with(&h, A, StatusCode::CONFLICT, refused).is_null(), "reason: on_a_refusal");
    assert!(left_with(&h, A, StatusCode::ACCEPTED, said()).is_null(), "reason: on_a_202");
    let got = left_with(&h, A, StatusCode::OK, said());
    assert_eq!(got[0]["text"], WORDS, "reason: no_note");
    assert_eq!(got[0]["again"], false);
    assert_eq!(left_with(&h, A, StatusCode::OK, said())[0]["again"], true);
    assert!(left_with(&h, A, StatusCode::OK, said()).is_null(), "reason: a_third_time");
    let with = card_notes(&h, &item)[0]["with"].clone();
    assert_eq!(with, json!([{ "seat": A, "sent_at": AT }]), "reason: not_whom_or_when");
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
    assert!(card_notes(&h, &item)[0].get("with").is_none(), "reason: handed_to_nobody");
    let r = answered("dnt3b", kind(), Some(A.to_owned()), at(), async move { said() }).await;
    let bytes = axum::body::to_bytes(r.into_body(), usize::MAX).await.expect("body");
    let v: Value = serde_json::from_slice(&bytes).expect("json");
    assert_eq!(v["done"], true, "reason: the_acts_own_answer_changed");
    assert_eq!(v["notes"][0]["text"], WORDS, "reason: no_note");
    assert_eq!(v["notes"][0]["again"], false, "reason: the_lost_one_counted");
}

// DNT4 (補 r4a, r5 L1, L2) the sheet is refused while a note was not handed over; then it names
// the note, and one that leaves it out gets its words; the answer is on the card
#[test]
fn the_sheet_waits_for_the_note_and_answers_it() {
    let (h, pear) = at_lookback();
    let n = text(&ok(h.page(&note(&pear, "n1")))["note"]["id"]);
    let got = hand_in(&h, &pear, json!([]), "s1");
    assert_eq!(code(&got), (StatusCode::CONFLICT, "notes_first".to_owned()));
    let v = got.expect("answer").1;
    assert_eq!(v["waiting"], 1);
    let carried = left_with(&h, A, StatusCode::CONFLICT, v);
    assert_eq!(carried[0]["id"], json!(n), "reason: refused_without_the_note");
    let got = hand_in(&h, &pear, json!([]), "s2");
    assert_eq!(code(&got).1, "read_mismatch");
    let v = got.expect("answer").1;
    assert_eq!(v["missing_notes"][0]["text"], WORDS, "reason: an_id_alone");
    let odd = json!([{ "kind": "note", "id": n, "rev": 1, "how": "改藍色" }]);
    assert_eq!(code(&hand_in(&h, &pear, odd, "s3")).1, "invalid_request");
    let read = json!([{ "kind": "note", "id": n, "how": "改藍色" }]);
    let r = ok(hand_in(&h, &pear, read, "s4"));
    assert_eq!(r["lookback"]["status"], "ok");
    let with = card_notes(&h, &pear)[0]["with"][0].clone();
    assert_eq!(with["how"], "改藍色", "reason: not_answered");
    assert_eq!(with["lookback"], r["lookback"]["id"]);
    let more = left_with(&h, A, StatusCode::OK, json!({ "done": true }));
    assert!(more.is_null(), "reason: an_answered_note_again");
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
