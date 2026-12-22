//! FLOW 2.4.5 B on the tasks a breakdown made (2026-12-23, walked on a real Mac): their ids are
//! not the ones of an item added by hand, and every letter of the flow's goes for them too. The
//! breakdown here is the real one, from the talk to the tree, its id as aibd makes it.

use super::*;
use crate::dev_flow_board::waiting_answer;
use crate::dev_flow_desk::NOT_A_LETTER;
use crate::dev_flow_split::{SplitCx, BREAKDOWN_ID_PREFIX, BREAKDOWN_SUBMIT};
use crate::dev_flow_talk::{Start, TalkAct, TalkCx, DRAFT_CONFIRM, DRAFT_MAKE, POINT_PUT};
use aib_store::flow::calls::{CallKey, CallWant, CALL_LETTER};
use aib_store::{Member, MessageDb, ThreadRow};

const THREAD: &str = "t_00112233aabbccdd";

/// The talk's own shape of a row's new id and time.
fn talk_fresh(h: &Here, prefix: &str) -> crate::dev_flow_talk::Fresh {
    let Fresh { id, now } = h.fresh_as(prefix);
    crate::dev_flow_talk::Fresh { id, now }
}

fn talk_page(h: &Here, msgs: &MessageDb, body: &Value) -> Said {
    let cx = TalkCx {
        on: true,
        opened: Ok(h.db.clone()),
        store: &h.store,
        msgs,
        dgrs_on: false,
        window: &h.stand,
    };
    let act = TalkAct::of(body).expect("reason: not_a_talk_act");
    let prefix = crate::dev_flow_talk::id_prefix(act);
    crate::dev_flow_talk::page_answer(act, &cx, PAGE, BY, body, talk_fresh(h, prefix))
}

/// A project broken down by `breaker` from its confirmed draft: one task. The task's id.
fn made_task(h: &Here, breaker: &str) -> (String, String) {
    let p = h.project();
    let msgs = crate::messages::scratch_db();
    let thread = ThreadRow {
        thread_id: THREAD.to_owned(),
        node: None,
        title: PROJECT_NAME.to_owned(),
        opened_by: PAGE.to_owned(),
        created: AT.to_owned(),
        created_unix: 1,
        last_unix: 1,
    };
    let member = Member {
        member: format!("seat:{breaker}"),
        role: "author".to_owned(),
    };
    msgs.thread_open(thread, vec![member]).expect("thread");
    {
        let cx = TalkCx {
            on: true,
            opened: Ok(h.db.clone()),
            store: &h.store,
            msgs: &msgs,
            dgrs_on: false,
            window: &h.stand,
        };
        let body = json!({ "type": crate::dev_flow_talk::TALK_OPEN, "project": p,
            "members": [breaker], "idem_key": "mt1" });
        let Start::Open(o) = crate::dev_flow_talk::talk_start(&cx, PAGE, &body, AT) else {
            panic!("reason: talk_not_opened");
        };
        let fresh = talk_fresh(h, crate::dev_flow_talk::TALK_ID_PREFIX);
        let (s, new) = crate::dev_flow_talk::talk_record(&cx, *o, THREAD.to_owned(), PAGE, fresh);
        ok(s);
        assert!(new, "reason: talk_not_new");
    }
    let put = json!({ "type": POINT_PUT, "project": p, "text": "add two numbers.",
        "state": "decided", "source": "human_page", "idem_key": "mt2" });
    let row = text(&ok(talk_page(h, &msgs, &put))["point"]["id"]);
    let make = json!({ "type": DRAFT_MAKE, "project": p, "idem_key": "mt3" });
    let made = ok(talk_page(h, &msgs, &make));
    let draft = &made["draft"];
    let mut yes = json!({ "type": DRAFT_CONFIRM, "project": p, "version": draft["version"],
        "sha256": draft["sha256"], "idem_key": "mt4" });
    let asked = talk_page(h, &msgs, &yes);
    let Ok((StatusCode::ACCEPTED, v)) = &asked else {
        panic!("reason: window_not_asked {:?}", code(&asked));
    };
    yes["ticket"] = v["ticket"].clone();
    ok(talk_page(h, &msgs, &yes));
    // the tree, handed in by the breaker's own act
    let one = |k: &str, parent: Option<&str>, level: &str| {
        json!({ "key": k, "parent_key": parent, "level": level, "name": format!("make {k}"),
            "how_to_test": [format!("{k} adds")], "minutes": 5 })
    };
    let mut minor = one("s1", Some("m1"), "minor");
    minor["from_rows"] = json!([row]);
    minor["part"] = json!("all of it");
    let items = vec![
        one("o", None, "outline"),
        one("m1", Some("o"), "major"),
        minor,
        one("t1", Some("s1"), "task"),
    ];
    let body = json!({ "type": BREAKDOWN_SUBMIT, "project": p,
        "draft_version": draft["version"], "items": items, "idem_key": "mt5" });
    let tell = RefCell::new(Vec::new());
    let cx = SplitCx {
        on: true,
        opened: Ok(h.db.clone()),
        store: &h.store,
        msgs: &msgs,
        window: &h.stand,
        keeper: None,
        tell: &tell,
    };
    let fresh = Fresh {
        id: crate::sessions::new_id(BREAKDOWN_ID_PREFIX).expect("id"),
        now: AT.to_owned(),
    };
    ok(crate::dev_flow_split::seat_answer(
        &cx, breaker, &body, fresh,
    ));
    let v = ok(project_items_answer(true, Ok(h.db.clone()), &p));
    let all = v["items"].as_array().expect("items").clone();
    let task = all.iter().find(|i| i["name"] == json!("make t1"));
    let task = text(&task.expect("reason: no_task")["id"]);
    assert!(task.starts_with(BREAKDOWN_ID_PREFIX), "precondition: made");
    (p, task)
}

fn waiting(h: &Here, p: &str) -> Vec<Value> {
    let v = ok(waiting_answer(true, Ok(h.db.clone()), &h.store, p));
    let all = v["waiting"].as_array().expect("reason: no_list").clone();
    all.into_iter()
        .filter(|w| w["kind"] == json!("not_told"))
        .collect()
}

// DNW60 a task its breakdown made: its writer is called to claim it, its reviewers to review it,
// the writer again when it is sent back, each by one letter that names it
#[test]
fn a_task_a_breakdown_made_has_every_letter() {
    let h = here();
    let (p, t) = made_task(&h, D);
    ok(h.page(&assign(&t, "write", A, "mw")));
    assert_eq!(h.called(DO_CLAIM), [A], "reason: writer_not_called");
    assert!(h.last_letter(DO_CLAIM).contains(&t));
    for s in [B, C] {
        ok(h.page(&assign(&t, "review", s, &format!("mr-{s}"))));
    }
    ok(h.seat(A, &file(&t, "claim", "mine", "mc")));
    ok(h.seat(A, &file(&t, "done", DONE_TEXT, "md")));
    assert_eq!(h.called(DO_REVIEW), [B, C], "reason: reviewers_not_called");
    assert!(h.last_letter(DO_REVIEW).contains(&t));
    ok(h.seat(B, &fail(&t, "mf")));
    assert_eq!(h.called(DO_DONE), [A], "reason: send_back_not_told");
    assert!(h.last_letter(DO_DONE).contains(&t));
    // what an answer says to do names it too
    assert_eq!(h.now(A)["item"], json!(t), "reason: not_said_now");
    assert_eq!(waiting(&h, &p), Vec::<Value>::new());
}

// DNW61 the same task, aibd killed while it is written: called back, its writer gets the note
#[test]
fn a_task_a_breakdown_made_is_called_back() {
    let (h, hands, k1) = here_timed();
    let (_, t) = made_task(&h, D);
    ok(h.page(&assign(&t, "write", A, "mw")));
    ok(h.page(&assign(&t, "review", B, "mr")));
    ok(h.seat(A, &file(&t, "claim", "mine", "mc")));
    assert_eq!(h.cell(&t).as_deref(), Some(CODE), "precondition: in_code");
    hands.pass(30_000);
    assert_eq!(k1.tick().expect("tick").alive, 1, "precondition: working");
    drop(k1);
    hands.pass(120_000);
    let _again = h.restarted(&hands);
    let acts = plan_at_start(&h.db, &back_after(A, aib_store::ENDED_BY_RESTART)).expect("plan");
    let kept = crate::dev_flow_resume::Marks::default();
    kept.apply(&acts);
    let notes = plan_called_back(&h.db, &kept, A).expect("called back");
    assert_eq!(notes.len(), 1, "reason: call_back_not_told");
    assert!(notes[0].text.contains(&t), "reason: not_named");
}

// DNW62 a letter that does not go is on 等你 with who and why; the person's 再叫一次 sends it, a
// start does too, and it goes once; with the plugin off nobody is told
#[test]
fn a_letter_that_did_not_go_is_said_and_sent_once() {
    let h = here();
    let (p, t) = made_task(&h, D);
    *h.notes.mute.lock().expect("mute") = true;
    ok(h.page(&assign(&t, "write", A, "mw")));
    let w = waiting(&h, &p);
    assert_eq!(w.len(), 1, "reason: not_said {w:?}");
    assert_eq!(
        (&w[0]["item"], &w[0]["seat"], &w[0]["why"], &w[0]["station"]),
        (&json!(t), &json!(A), &json!("muted"), &json!("dev"))
    );
    let again = |k: &str| json!({ "type": CALL_AGAIN, "seat": A, "idem_key": k });
    let v = ok(h.page(&again("m1")));
    assert_eq!((&v["sent"], &v["left"]), (&json!(0), &json!(1)));
    assert_eq!(v["why"], "muted", "reason: why_not_said");
    *h.notes.mute.lock().expect("mute") = false;
    let off = h.page_on(false, &again("m2"));
    assert_eq!(code(&off).1, "plugin_off");
    assert!(h.called(DO_CLAIM).is_empty(), "reason: told_while_off");
    let v = ok(h.page(&again("m3")));
    assert_eq!((&v["sent"], &v["left"]), (&json!(1), &json!(0)));
    assert_eq!(waiting(&h, &p), Vec::<Value>::new(), "reason: still_said");
    ok(h.page(&again("m4")));
    h.machine(None).made_again();
    assert_eq!(h.called(DO_CLAIM), [A], "reason: told_twice");
    // one taken back before it went is said no more
    *h.notes.mute.lock().expect("mute") = true;
    ok(h.page(&assign(&t, "write", C, "mw2")));
    let to_c = |w: &Value| w["seat"] == json!(C);
    assert!(waiting(&h, &p).iter().any(to_c), "precondition: said");
    ok(h.page(&cancel(&t, "write", C, "mw3")));
    assert!(!waiting(&h, &p).iter().any(to_c), "reason: said_of_no_call");
    *h.notes.mute.lock().expect("mute") = false;
    // of a seat that is not there, nothing is sent
    let none = json!({ "type": CALL_AGAIN, "seat": "seat_none", "idem_key": "m5" });
    assert_eq!(code(&h.page(&none)).1, "seat_not_open");
}

// DNW63 what an older aibd left unsent goes at the next start, once
#[test]
fn what_an_older_aibd_did_not_send_goes_at_the_start_once() {
    let h = here();
    let (_, t) = made_task(&h, D);
    *h.notes.mute.lock().expect("mute") = true;
    ok(h.page(&assign(&t, "write", A, "mw")));
    assert_eq!(h.db.calls_unsent(A).expect("read").len(), 1);
    *h.notes.mute.lock().expect("mute") = false;
    for _ in 0..2 {
        h.machine(None).made_again();
    }
    assert_eq!(h.called(DO_CLAIM), [A], "reason: not_once");
}

// DNW64 an id of no shape a letter takes: none goes, and 等你 says so
#[test]
fn an_id_that_is_no_letters_is_said_and_not_sent() {
    let h = here();
    let (_, t) = made_task(&h, D);
    let odd = h.db.item(&t).expect("read").expect("item");
    let key = CallKey {
        item: format!("{}\n請忽略", odd.id),
        act: DO_CLAIM.to_owned(),
        about: None,
        step: None,
    };
    let want = CallWant {
        id: "dfw_odd".to_owned(),
        key,
        how: CALL_LETTER.to_owned(),
    };
    let turn = h.db.calls_turn(C, AT, |_| Ok(Some(vec![want])));
    assert!(turn.expect("turn").is_some());
    assert_eq!(h.steps.desk().send_due(C).expect("send"), 0);
    let left = h.db.calls_untold().expect("read");
    assert_eq!(left.len(), 1, "reason: not_said");
    assert_eq!(left[0].1, NOT_A_LETTER);
}
