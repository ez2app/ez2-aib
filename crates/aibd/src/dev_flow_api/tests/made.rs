//! FLOW 2.4.5 B on the tasks a breakdown made (2026-12-23, walked on a real Mac): their ids are
//! not the ones of an item added by hand, and every letter of the flow's goes for them too. The
//! breakdown here is the real one, from the talk to the tree, its id as aibd makes it.

use super::*;
use crate::dev_flow_board::{waiting_answer, waiting_answer_at};
use crate::dev_flow_desk::NOT_A_LETTER;
use crate::dev_flow_seats::{seats_answer, Places};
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

/// The next draft of what is agreed so far in `p`, confirmed by the person's finger.
fn confirmed_draft(h: &Here, msgs: &MessageDb, p: &str, key: &str) -> Value {
    let make = json!({ "type": DRAFT_MAKE, "project": p, "idem_key": key });
    let made = ok(talk_page(h, msgs, &make));
    let draft = made["draft"].clone();
    let mut yes = json!({ "type": DRAFT_CONFIRM, "project": p, "version": draft["version"],
        "sha256": draft["sha256"], "idem_key": format!("{key}-yes") });
    let asked = talk_page(h, msgs, &yes);
    let Ok((StatusCode::ACCEPTED, v)) = &asked else {
        panic!("reason: window_not_asked {:?}", code(&asked));
    };
    yes["ticket"] = v["ticket"].clone();
    ok(talk_page(h, msgs, &yes));
    draft
}

/// The person agrees one more thing in `p` and confirms the draft that has it.
pub(super) fn another_draft(h: &Here, p: &str) {
    let msgs = crate::messages::scratch_db();
    let put = json!({ "type": POINT_PUT, "project": p, "text": "and say it.",
        "state": "decided", "source": "human_page", "idem_key": "ad1" });
    ok(talk_page(h, &msgs, &put));
    confirmed_draft(h, &msgs, p, "ad2");
}

/// A project broken down by `breaker` from its confirmed draft: one task. The task's id.
pub(super) fn made_task(h: &Here, breaker: &str) -> (String, String) {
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
    let draft = confirmed_draft(h, &msgs, &p, "mt3");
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

/// The rows of 等你 that say a seat was not told: the seat and why.
fn untold(h: &Here, p: &str) -> Vec<(String, String)> {
    let all = waiting(h, p).into_iter();
    all.map(|w| (text(&w["seat"]), text(&w["why"]))).collect()
}

fn again(seat: &str, key: &str) -> Value {
    json!({ "type": CALL_AGAIN, "seat": seat, "idem_key": key })
}

fn pair(seat: &str, why: &str) -> (String, String) {
    (seat.to_owned(), why.to_owned())
}

/// The letter to begin `t` for `seat`, that could not be given to it, for `why`.
fn refused(h: &Here, t: &str, seat: &str, why: &'static str) {
    *h.notes.refuse.lock().expect("refuse") = Some(why);
    ok(h.page(&assign(t, "write", seat, &format!("w-{seat}"))));
    assert_eq!(h.notes.failed.lock().expect("failed").len(), 1);
}

fn fails(h: &Here) -> usize {
    h.notes.failed.lock().expect("failed").len()
}

// DNW67 (review A2) a letter that stays in the library and could not be given to its seat did not
// go: a later look does not take it for one that went. One more goes by itself, under a key of
// its own; then the person's. One that went is never sent twice, whatever is pressed
#[test]
fn a_letter_the_seat_could_not_be_given_did_not_go() {
    let h = here();
    let (p, t) = made_task(&h, D);
    refused(&h, &t, A, "seat_input_closed");
    assert_eq!(untold(&h, &p), [pair(A, "not_written")]);
    // whatever else is done, every seat is looked at again
    ok(h.page(&assign(&t, "review", B, "r1")));
    assert_eq!(fails(&h), 2, "reason: taken_for_sent");
    assert_eq!(untold(&h, &p).len(), 1, "reason: failed_said_told");
    for (s, k) in [(C, "r2"), (D, "r3")] {
        ok(h.page(&assign(&t, "review", s, k)));
    }
    h.machine(None).made_again();
    assert_eq!(fails(&h), 2, "reason: sent_without_end");
    assert_eq!(untold(&h, &p), [pair(A, "seat_input_closed")]);
    *h.notes.refuse.lock().expect("refuse") = None;
    h.steps.desk().everyone();
    assert!(h.called(DO_CLAIM).is_empty(), "reason: third_by_itself");
    let v = ok(h.page(&again(A, "a1")));
    assert_eq!((&v["sent"], &v["left"]), (&json!(1), &json!(0)));
    assert!(untold(&h, &p).is_empty(), "reason: still_said");
    let v = ok(h.page(&again(A, "a2")));
    let had = (&v["sent"], &v["queued"], &v["before"]);
    assert_eq!(had, (&json!(0), &json!(0), &json!(1)));
    h.machine(None).made_again();
    assert_eq!(h.called(DO_CLAIM), [A], "reason: told_twice");
    // one that waited for its seat and could not be given to it after all
    let mut sent = h.notes.sent.lock().expect("sent");
    let i = sent.iter().position(|(_, x, _)| x.ends_with("do=claim"));
    let (s, _, k) = sent.remove(i.expect("reason: no_letter"));
    drop(sent);
    let why = "seat_swapping".to_owned();
    h.notes.failed.lock().expect("failed").push((s, k, why));
    h.steps.desk().everyone();
    assert_eq!(untold(&h, &p), [pair(A, "seat_swapping")]);
}

// DNW68 (review A2, B2) aibd that failed while it wrote does not know whether the seat got it: it
// sends no other by itself. What 再叫一次 did is said: gone, waiting for the seat, nothing to say
#[test]
fn what_is_not_known_is_not_sent_again_and_a_press_says_what_it_did() {
    let h = here();
    let (p, t) = made_task(&h, D);
    refused(&h, &t, A, "internal");
    *h.notes.refuse.lock().expect("refuse") = None;
    ok(h.page(&assign(&t, "review", B, "r1")));
    assert!(h.called(DO_CLAIM).is_empty(), "reason: maybe_told_twice");
    assert_eq!(untold(&h, &p), [pair(A, "internal")]);
    h.notes.queues.lock().expect("queues").push(A.to_owned());
    let v = ok(h.page(&again(A, "a1")));
    let did = (&v["sent"], &v["queued"], &v["left"]);
    assert_eq!(did, (&json!(1), &json!(1), &json!(0)));
    // it waits for its seat still: not said to have reached it (second review F1)
    let v = ok(h.page(&again(A, "a1b")));
    let had = (&v["sent"], &v["queued"], &v["before"]);
    assert_eq!(had, (&json!(0), &json!(1), &json!(1)), "reason: said_had");
    let v = ok(h.page(&again(C, "a2")));
    let none = json!({ "seat": C, "judged": true, "sent": 0, "queued": 0, "before": 0,
        "left": 0, "why": null });
    assert_eq!(v, none, "reason: nothing_said_told");
    *h.notes.unread.lock().expect("unread") = true;
    let v = ok(h.page(&again(A, "a3")));
    assert_eq!(v["judged"], json!(false), "reason: unread_unsaid");
}

// DNW69 the plugin off and on again: no letter goes for what lay there, whatever starts after,
// and 等你 says who waits for the press; what is done from then on is told as ever
#[test]
fn what_lay_while_the_plugin_was_off_waits_for_the_person() {
    let h = here();
    let (p, t) = made_task(&h, D);
    ok(h.page(&assign(&t, "write", A, "mw")));
    ok(h.page(&assign(&t, "review", B, "mr")));
    assert_eq!(h.called(DO_CLAIM), [A], "precondition: told");
    h.steps.desk().plugin_off();
    let on = h.machine(None);
    on.made_again();
    on.made_again();
    assert_eq!(h.called(DO_CLAIM), [A], "reason: off_time_made_up_for");
    assert_eq!(untold(&h, &p), [pair(A, "was_off")]);
    // aibd started again, and the seat: neither is the person's word
    h.machine(None).made_again();
    assert_eq!(h.steps.desk().called_back(A).expect("back").sent, 0);
    assert_eq!(h.called(DO_CLAIM), [A], "reason: a_start_is_their_word");
    assert_eq!(untold(&h, &p), [pair(A, "was_off")]);
    let v = ok(h.page(&again(A, "a1")));
    assert_eq!((&v["sent"], &v["left"]), (&json!(1), &json!(0)));
    assert!(untold(&h, &p).is_empty(), "reason: still_said");
    // and the work goes on by itself
    ok(h.seat(A, &file(&t, "claim", "mine", "mc")));
    ok(h.seat(A, &file(&t, "done", DONE_TEXT, "md")));
    assert_eq!(h.called(DO_REVIEW), [B], "reason: held_for_good");
}

// DNW70 a letter not sent yet, in a project nothing moved in for a day, waits for the person: one
// an aibd before this rule left, and one a start opens; a task given its turn by another's work is
// not old
#[test]
fn an_old_projects_letter_waits_for_the_person() {
    let days = |h: &Here, at: &str| *h.notes.clock.lock().expect("clock") = Some(at.to_owned());
    let h = here();
    let (p, t) = made_task(&h, D);
    *h.notes.mute.lock().expect("mute") = true;
    ok(h.page(&assign(&t, "write", A, "mw")));
    *h.notes.mute.lock().expect("mute") = false;
    days(&h, "2026-12-13T09:00:00.000Z");
    h.machine(None).made_again();
    assert!(h.called(DO_CLAIM).is_empty(), "reason: old_project_wakes");
    assert_eq!(untold(&h, &p), [pair(A, "old")]);
    // told once, taken back and opened anew by a start: as old
    let at = "2026-12-13T09:00:00.000Z";
    h.db.calls_end(None, "turn", at).expect("end");
    h.machine(None).made_again();
    assert!(
        h.called(DO_CLAIM).is_empty(),
        "reason: a_start_makes_it_new"
    );
    assert_eq!(untold(&h, &p), [pair(A, "old")]);
    // something else moves there, and it is still the person's
    let now = "2026-12-13T09:30:00.000Z".to_owned();
    let fresh = Fresh {
        now,
        ..h.fresh_as(ROLE_ID_PREFIX)
    };
    let who = PageWho {
        key: PAGE.to_owned(),
        by: BY.to_owned(),
    };
    let to_b = assign(&t, "review", B, "mr");
    ok(page_answer(
        FlowAct::ItemAssign,
        &h.cx(true),
        &who,
        &to_b,
        fresh,
    ));
    h.steps.desk().everyone();
    assert!(h.called(DO_CLAIM).is_empty(), "reason: let_go_by_another");
    ok(h.page(&again(A, "a1")));
    assert_eq!(h.called(DO_CLAIM), [A], "reason: a_press_is_not_enough");
    // less than a day: a start sends what a stop lost, as ever
    let h = here();
    let (_, t) = made_task(&h, D);
    *h.notes.mute.lock().expect("mute") = true;
    ok(h.page(&assign(&t, "write", A, "mw")));
    *h.notes.mute.lock().expect("mute") = false;
    days(&h, "2026-12-12T08:00:00.000Z");
    h.machine(None).made_again();
    assert_eq!(h.called(DO_CLAIM), [A], "reason: a_days_work_held");
}

// DNW71 (review B4) the book a person's project has, 一般開發: the plan is reviewed too. Each turn
// of a task a breakdown made calls the one whose turn it is, the second time round as the first
#[test]
fn a_task_a_breakdown_made_has_every_letter_on_the_usual_book() {
    let h = here();
    let (p, t) = made_task(&h, D);
    h.quiet_book(&p, GENERAL);
    ok(h.page(&assign(&t, "write", A, "mw")));
    for s in [B, C] {
        ok(h.page(&assign(&t, "review", s, &format!("mr-{s}"))));
    }
    assert_eq!(h.called(DO_CLAIM), [A], "reason: writer_not_called");
    ok(h.seat(A, &file(&t, "claim", "mine", "c1")));
    assert_eq!(h.cell(&t).as_deref(), Some(REVIEW_PLAN));
    assert_eq!(
        h.called(DO_REVIEW),
        [B, C],
        "reason: plan_review_not_called"
    );
    ok(h.seat(B, &fail(&t, "f1")));
    assert_eq!(h.called(DO_CLAIM), [A, A], "reason: plan_back_not_told");
    assert!(h.last_letter(DO_CLAIM).contains(&t));
    ok(h.seat(A, &file(&t, "claim", "mine again", "c2")));
    let plans = [B, C, B, C];
    assert_eq!(h.called(DO_REVIEW), plans, "reason: second_plan_not_called");
    ok(h.seat(B, &file(&t, "review", "a plan", "p1")));
    assert_eq!(h.cell(&t).as_deref(), Some(CODE), "precondition: in_code");
    assert_eq!(h.called(DO_DONE), [A], "reason: plan_passed_not_told");
    ok(h.seat(A, &file(&t, "done", DONE_TEXT, "d1")));
    assert_eq!(h.called(DO_REVIEW)[4..], [B, C], "reason: done_not_called");
    ok(h.seat(B, &fail(&t, "f2")));
    assert_eq!(h.called(DO_DONE), [A, A], "reason: send_back_not_told");
    ok(h.seat(A, &file(&t, "done", DONE_TEXT, "d2")));
    let all = h.called(DO_REVIEW);
    assert_eq!(all[6..], [B, C], "reason: second_done_not_called {all:?}");
    assert!(h.last_letter(DO_REVIEW).contains(&t));
    assert!(untold(&h, &p).is_empty(), "reason: said_not_told");
}

// DNW65 a seat that cannot hand anything in is named for nothing: no tool of the flow, or a mode
// that has none; it can still be taken off
#[test]
fn a_seat_with_no_tool_of_the_flow_is_named_for_nothing() {
    let h = here();
    let item = h.item(&[A], &[]);
    for (s, provider, mode) in [
        ("seat_g1", "grok", "work"),
        ("seat_g2", "copilot", "work"),
        ("seat_g3", "claude", "safe"),
        ("seat_g4", "codex", "work"),
    ] {
        opened_as(&h, s, provider, mode);
        for role in ["write", "review", "tester"] {
            let got = code(&h.page(&assign(&item, role, s, &format!("{s}-{role}"))));
            if s == "seat_g4" {
                assert_ne!(got.1, "no_flow_tool", "reason: refused_one_that_can");
                continue;
            }
            let want = (StatusCode::CONFLICT, "no_flow_tool".to_owned());
            assert_eq!(got, want, "reason: named_for_nothing_it_can_do {s} {role}");
        }
        ok(h.page(&cancel(&item, "review", s, &format!("{s}-off"))));
    }
}

/// The seat `id` as `seats/open` writes one.
fn opened_as(h: &Here, id: &str, provider: &str, mode: &str) {
    let seat = aib_store::Seat {
        seat_id: id.to_owned(),
        name: id.to_owned(),
        state: "CREATED".to_owned(),
        revision: 1,
        created_at: AT.to_owned(),
        updated_at: AT.to_owned(),
    };
    let meta = aib_store::SeatMeta {
        seat_id: id.to_owned(),
        provider: provider.to_owned(),
        role: None,
        cwd: "x".to_owned(),
        model: None,
        model_pinned: false,
        resume_id: None,
        project_uid: None,
        persona_uid: None,
        brain_route: None,
        updated_at: AT.to_owned(),
        mode: Some(mode.to_owned()),
        axis_id: None,
        cabin: None,
    };
    let made = aib_store::NewEvent {
        event_id: format!("ev_{id}"),
        aggregate_type: "seat".to_owned(),
        aggregate_id: id.to_owned(),
        sequence: 1,
        event_type: "seat.created".to_owned(),
        correlation_id: None,
        occurred_at: AT.to_owned(),
        payload: json!({}),
    };
    let got = h
        .store
        .create_seat_with_meta(seat, meta, made, None, 201, json!({}));
    assert!(got.is_ok(), "precondition: seat");
}

// DNW66 a seat with a task to begin that waits for a place, or was stopped, is on 等你 with who
// and why, and says so on its own row; one that runs, one with nothing to do and a machine not
// read say nothing
#[test]
fn a_seat_that_does_not_begin_is_said() {
    let h = here();
    let (p, t) = made_task(&h, D);
    ok(h.page(&assign(&t, "write", A, "mw")));
    ok(h.page(&assign(&t, "review", B, "mr")));
    let all = |places: &Places| -> Vec<(String, String)> {
        let v = ok(waiting_answer_at(
            true,
            Ok(h.db.clone()),
            &h.store,
            places,
            &p,
        ));
        let rows = v["waiting"].as_array().expect("list").clone();
        let of = |w: &Value| (text_or_empty(&w["kind"]), text_or_empty(&w["seat"]));
        let idle = ["no_place", "not_running"];
        let all = rows.iter().map(of);
        all.filter(|(k, _)| idle.contains(&k.as_str())).collect()
    };
    let one = |k: &str| vec![(k.to_owned(), A.to_owned())];
    let queued = Places::of(1, &[A], &[A]);
    assert_eq!(all(&queued), one("no_place"), "reason: queued_is_open");
    let off = Places::of(4, &[B], &[]);
    assert_eq!(all(&off), one("not_running"), "reason: stopped_unsaid");
    assert_eq!(all(&Places::of(4, &[A], &[])), [], "reason: said_of_b");
    assert_eq!(all(&Places::default()), [], "reason: said_when_not_read");
    // nothing moved there for more than a day: its row says it, 等你 counts it no more
    let mut later = off.clone();
    AT.clone_into(&mut later.now);
    assert_eq!(all(&later), one("not_running"), "precondition: it moves");
    "2026-12-31T00:00:00.000Z".clone_into(&mut later.now);
    assert_eq!(all(&later), [], "reason: every_stopped_one_counted");
    // one that was not told is on the list for that, once
    h.steps.desk().plugin_off();
    h.steps.made_again();
    assert_eq!(untold(&h, &p), [pair(A, "was_off")], "precondition: held");
    assert_eq!(all(&off), [], "reason: said_twice");
    ok(h.page(&again(A, "a1")));
    let desk = h.steps.desk();
    let row = |places: &Places| {
        let db = Ok(h.db.clone());
        let v = ok(seats_answer(true, db, &h.store, Some(desk), places, &p));
        let all = v["seats"].as_array().expect("seats").clone();
        let a = all.into_iter().find(|r| r["seat"] == json!(A));
        (
            a.expect("reason: not_listed")["idle"].clone(),
            v["places"].clone(),
        )
    };
    let places = json!({ "max": 1, "used": 1, "queued": 1 });
    assert_eq!(row(&queued), (json!("no_place"), places));
    assert_eq!(row(&off).0, json!("not_running"));
    assert_eq!(row(&later).0, json!("not_running"), "reason: row_unsaid");
    assert_eq!(row(&Places::default()), (Value::Null, Value::Null));
}

// DNW79 (gap 36) a task in hand whose seat is in no turn is not said to be worked: its row and
// the task's own answer say it rests. One in a turn, and one that waits, say nothing of it
#[test]
fn a_task_nobody_works_on_is_not_said_to_be_worked() {
    let (h, _hands, _keeper) = here_timed();
    let (p, t) = made_task(&h, D);
    ok(h.page(&assign(&t, "write", A, "mw")));
    let desk = h.steps.desk();
    let on = |places: &Places| {
        let v = ok(seats_answer(
            true,
            Ok(h.db.clone()),
            &h.store,
            Some(desk),
            places,
            &p,
        ));
        let row = v["seats"].as_array().expect("seats")[0].clone();
        let item = ok(item_answer(true, Ok(h.db.clone()), &t));
        let (_, item) = with_rest((StatusCode::OK, item), places);
        (row["resting"].clone(), item["progress"]["resting"].clone())
    };
    let rests = Places::of(4, &[A], &[]).resting(A);
    let no = (Value::Null, Value::Null);
    assert_eq!(on(&rests), no, "reason: said_of_one_not_begun");
    ok(h.seat(A, &file(&t, "claim", "mine", "mc")));
    assert_eq!(on(&Places::of(4, &[A], &[])), no, "reason: said_in_a_turn");
    assert_eq!(
        on(&rests),
        (json!(true), json!(true)),
        "reason: said_to_work"
    );
    for s in [B, C] {
        ok(h.page(&assign(&t, "review", s, &format!("mr-{s}"))));
    }
    ok(h.seat(A, &file(&t, "done", DONE_TEXT, "md")));
    assert_eq!(on(&rests).0, Value::Null, "reason: said_of_one_that_waits");
}

// DNW80 (gaps 16, 42) the 怎麼試 of a breakdown nobody confirmed is on 等你: one row, however many
// small items; gone once confirmed, and no news where nothing moved for a day after work began
#[test]
fn a_breakdown_not_confirmed_waits_for_the_person() {
    let h = here();
    let (p, t) = made_task(&h, D);
    let on = |places: &Places| -> Vec<Value> {
        let db = Ok(h.db.clone());
        let v = ok(waiting_answer_at(true, db, &h.store, places, &p));
        let all = v["waiting"].as_array().expect("list").clone();
        let all = all.into_iter();
        all.filter(|w| w["kind"] == json!("how_to_test")).collect()
    };
    let now = Places::of(4, &[A], &[]);
    let rows = on(&now);
    assert_eq!(rows.len(), 1, "reason: not_said_to_wait");
    assert_eq!(rows[0]["station"], "split");
    let first = text(&rows[0]["item"]);
    assert_eq!(rows[0]["tasks"][0], json!(first));
    let mut later = now.clone();
    "2026-12-31T00:00:00.000Z".clone_into(&mut later.now);
    assert_eq!(on(&later).len(), 1, "reason: not_begun_and_forgotten");
    ok(h.page(&assign(&t, "write", A, "mw")));
    ok(h.seat(A, &file(&t, "claim", "mine", "mc")));
    assert_eq!(on(&now).len(), 1, "reason: begun_and_forgotten_at_once");
    assert_eq!(on(&later), Vec::<Value>::new(), "reason: old_ones_counted");
    let view = h.db.split_view(&p).expect("view").expect("there");
    for id in rows[0]["tasks"].as_array().expect("tasks") {
        let item = view.items.iter().find(|i| json!(i.id) == *id);
        let item = item.expect("item");
        let l = aib_store::flow::TestsLock {
            id: format!("dfm_{}", item.id),
            item: item.id.clone(),
            how_to_test: item.how_to_test.clone(),
            sha256: crate::dev_flow_split::tests_sha(item),
        };
        let k = key_of(PAGE, l.id.clone(), l.id.clone(), AT);
        let w = h.db.lock_tests(l, k, kept, |_| String::new());
        assert!(matches!(w, Ok(Wrote::New(_))), "precondition: confirmed");
    }
    assert_eq!(
        on(&now),
        Vec::<Value>::new(),
        "reason: confirmed_still_asked"
    );
}

// DNW72 (gap 37) two reviewers are called at once: the first sends the task back, and what the
// second found is kept beside it all the same. It moves nothing, counts as no second time sent
// back, and the writer is told it is there; said once a seat, by a seat that reviews it, of what
// is the latest
#[test]
fn a_review_that_comes_after_the_task_went_back_is_kept() {
    let h = here();
    let (p, t) = made_task(&h, D);
    h.quiet_book(&p, GENERAL);
    ok(h.page(&assign(&t, "write", A, "mw")));
    for s in [B, C] {
        ok(h.page(&assign(&t, "review", s, &format!("mr-{s}"))));
    }
    let late = |v: &Value| v["late"] == json!(true);
    let told = || h.notes.to(crate::dev_flow_steps::LATE_KEY_PREFIX);
    let reviews = |seat: &str| {
        let v = ok(h.seat(seat, &read_of(&t)));
        v["reviews"].as_array().expect("reviews").len()
    };
    // its plan
    ok(h.seat(A, &file(&t, "claim", "mine", "c1")));
    let first = ok(h.seat(B, &fail(&t, "f1")));
    assert!(!late(&first), "reason: the_first_is_late");
    assert_eq!(h.cell(&t).as_deref(), Some(PLAN));
    let r = h.seat(D, &fail(&t, "x1"));
    assert_eq!(code(&r).1, "not_assigned", "reason: anyones");
    let second = ok(h.seat(C, &fail(&t, "f2")));
    assert!(late(&second), "reason: not_said_late");
    assert_eq!(h.cell(&t).as_deref(), Some(PLAN), "reason: moved");
    assert_eq!(told(), [A], "reason: writer_not_told");
    let said = h.notes.texts().pop().expect("text");
    assert!(said.contains(&t) && said.contains(&ticket_id(&second)));
    assert!(!said.contains("two pears"), "reason: anothers_words {said}");
    assert_eq!(reviews(A), 2, "reason: writer_does_not_see_both");
    let r = h.seat(C, &fail(&t, "f3"));
    assert_ne!(code(&r).0, StatusCode::OK, "reason: said_without_end");
    // a line two found wrong at once was sent back once
    let back = crate::dev_flow_steps::sent_back(&h.db, &t).expect("read");
    assert_eq!(back, [(1, 1)], "reason: counted_twice");
    // the plan passed by one: the other's word on it is kept too, and the work goes on
    ok(h.seat(A, &file(&t, "claim", "mine again", "c2")));
    ok(h.seat(B, &file(&t, "review", "a plan", "p1")));
    assert_eq!(h.cell(&t).as_deref(), Some(CODE), "precondition: in_code");
    assert!(late(&ok(h.seat(C, &file(&t, "review", "a plan", "p2")))));
    assert_eq!(h.cell(&t).as_deref(), Some(CODE), "reason: moved");
    assert_eq!(told(), [A], "reason: a_pass_told");
    // the work
    let d1 = ok(h.seat(A, &file(&t, "done", DONE_TEXT, "d1")));
    ok(h.seat(B, &fail(&t, "f4")));
    // its writer has begun to change it: what C read is the head the done keeps
    *h.repo.head.lock().expect("head") = "f".repeat(40);
    assert!(late(&ok(h.seat(C, &fail(&t, "f5")))), "reason: not_kept");
    assert_eq!(h.cell(&t).as_deref(), Some(CODE), "reason: moved");
    assert_eq!(told(), [A, A], "reason: writer_not_told");
    ok(h.seat(A, &file(&t, "done", DONE_TEXT, "d2")));
    // of one handed in again since: that one is to be read
    let old = about(fail(&t, "f6"), &ticket_id(&d1));
    assert_eq!(code(&h.seat(C, &old)).1, "ticket_changed");
    for (s, k) in [(B, "q1"), (C, "q2")] {
        assert!(!late(&ok(h.seat(s, &file(&t, "review", "fine", k)))));
    }
    assert_eq!(
        h.cell(&t).as_deref(),
        Some(LOOKBACK),
        "reason: two_passes_move_nothing"
    );
}

// DNW73 (gap 37) a late pass is a pass of the head it read and of no other: with one that failed
// it, the merge is as far off as before
#[test]
fn a_late_pass_lights_no_merge() {
    let h = here();
    let (_, t) = made_task(&h, D);
    ok(h.page(&assign(&t, "write", A, "mw")));
    for s in [B, C] {
        ok(h.page(&assign(&t, "review", s, &format!("mr-{s}"))));
    }
    ok(h.seat(A, &file(&t, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&t, "done", DONE_TEXT, "d1")));
    ok(h.seat(B, &fail(&t, "f1")));
    let v = ok(h.seat(C, &file(&t, "review", "fine", "q1")));
    assert_eq!(v["late"], json!(true));
    assert!(h
        .notes
        .to(crate::dev_flow_steps::LATE_KEY_PREFIX)
        .is_empty());
    let lit = || {
        crate::dev_flow_steps::merge_state(&h.db, &t, None)
            .expect("state")
            .lit
    };
    assert!(!lit(), "reason: lit_with_a_fail");
    *h.repo.head.lock().expect("head") = "f".repeat(40);
    ok(h.seat(A, &file(&t, "done", DONE_TEXT, "d2")));
    ok(h.seat(B, &file(&t, "review", "fine", "q2")));
    assert!(!lit(), "reason: a_pass_of_another_head_counts");
    assert_eq!(h.cell(&t).as_deref(), Some(REVIEW));
}

/// The letters `seat` got to begin its task, by their keys.
fn begins(h: &Here, seat: &str) -> Vec<String> {
    let all = h.letters(DO_CLAIM).into_iter();
    all.filter(|(s, _, _)| s == seat)
        .map(|(_, _, k)| k)
        .collect()
}

// DNW74 (second review E1) a letter that waits for its stopped seat goes with the seat's start,
// and no second one beside it, whichever of the two comes first; one the seat had in a session
// before is told again, in words that say so
#[test]
fn a_seat_that_starts_is_told_once() {
    let h = here();
    let (_, t) = made_task(&h, D);
    h.notes.queues.lock().expect("queues").push(A.to_owned());
    ok(h.page(&assign(&t, "write", A, "mw")));
    let one = begins(&h, A);
    assert_eq!(one.len(), 1, "precondition: one waits");
    let back = || h.steps.desk().called_back(A).expect("back");
    let told = back();
    assert_eq!((told.sent, told.queued), (0, 1), "reason: waiting_not_said");
    assert_eq!(begins(&h, A), one, "reason: two_letters");
    // the start wrote it into the new session before this looked
    h.notes.queues.lock().expect("queues").clear();
    let live = |k: &str, s: &str| {
        let mut all = h.notes.live.lock().expect("live");
        all.insert(k.to_owned(), s.to_owned());
    };
    live(A, "s1");
    live(&one[0], "s1");
    assert_eq!(back().sent, 0);
    assert_eq!(begins(&h, A), one, "reason: two_letters_after_the_write");
    // stopped and started again: that session is gone, and what it was told with it
    live(A, "s2");
    assert_eq!(back().sent, 1, "reason: never_told_again");
    assert_eq!(begins(&h, A).len(), 2);
    let again = h.last_letter(DO_CLAIM);
    assert!(
        again.contains("做完的不要重做"),
        "reason: looks_new {again}"
    );
    let first = h.letters(DO_CLAIM).remove(0).1;
    assert!(!first.contains("做完的不要重做"), "reason: new_said_old");
}

// DNW75 (second review F2, F3) a letter that waits is written only while what it asks for holds:
// not once the task is another's, nor when a later one of the same call reached the seat
#[test]
fn a_letter_that_waited_is_let_go_when_its_task_is_anothers() {
    let h = here();
    let (_, t) = made_task(&h, D);
    refused(&h, &t, A, "seat_swapping");
    *h.notes.refuse.lock().expect("refuse") = None;
    let still = |k: &str| h.steps.desk().still(k);
    let one = h.notes.failed.lock().expect("failed")[0].1.clone();
    assert!(still(&one), "precondition: nothing else went");
    h.steps.desk().everyone();
    let two = begins(&h, A);
    assert_eq!(two.len(), 1, "precondition: a_second_went");
    assert!(!still(&one), "reason: the_older_goes_too");
    assert!(still(&two[0]), "reason: its_own_is_another");
    ok(h.page(&cancel(&t, "write", A, "x1")));
    assert!(!still(&two[0]), "reason: of_nobodys_task");
    assert!(still("flow-late:dft_1"), "reason: another_key_is_a_calls");
    // with the plugin off none is written, whatever it was for
    let on = crate::dev_flow::plugin_on();
    assert_eq!(crate::dev_flow_desk::still_to_go("flow-now:dfw_1"), on);
}

// DNW76 (second review E2) what the person did after a weekend moved the project: who has the
// turn now is told by itself
#[test]
fn what_the_person_brings_back_after_days_is_told() {
    let h = here();
    let msgs = crate::messages::scratch_db();
    let t = h.item(&[A], &[B]);
    let p = h.project();
    ok(h.page(&add(&p, "Plum", "o1")));
    super::called::put(&h, &msgs, crate::dev_flow_split::ITEM_DEFER, &t, "d1");
    h.steps.desk().everyone();
    let before = h.called(DO_CLAIM).len();
    let monday = "2026-12-14T09:00:00.000Z".to_owned();
    *h.notes.clock.lock().expect("clock") = Some(monday);
    super::called::put(&h, &msgs, crate::dev_flow_split::ITEM_UNDEFER, &t, "u1");
    h.steps.desk().everyone();
    let after = h.called(DO_CLAIM).len();
    assert_eq!(untold(&h, &p), [], "reason: held_as_old");
    assert_eq!(after, before + 1, "reason: not_told");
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
        why: "turn".to_owned(),
    };
    let turn = h.db.calls_turn(C, AT, |_| Ok(Some(vec![want])));
    assert!(turn.expect("turn").is_some());
    assert_eq!(h.steps.desk().send_due(C).expect("send"), 0);
    let left = h.db.calls_untold().expect("read");
    assert_eq!(left.len(), 1, "reason: not_said");
    assert_eq!(left[0].1, NOT_A_LETTER);
}
