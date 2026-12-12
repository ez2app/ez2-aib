//! FLOW 3.3.2 (做法 r3 §3): the card of an item, read of what the real acts wrote. 真人需求 is
//! tested beside the breakdown it comes from (`dev_flow_split`, DSP-card).

use super::*;
use crate::dev_flow_card::card_answer;

fn read(h: &Here, item: &str) -> Value {
    let got = card_answer(true, Ok(h.db.clone()), &h.store, item, &|_| None);
    ok(got)
}

/// The station of `cell` in a task's card.
fn station(v: &Value, cell: &str) -> Value {
    let all = v["stations"].as_array().expect("reason: no_stations");
    let one = all.iter().find(|s| s["cell"] == cell);
    one.expect("reason: no_such_station").clone()
}

// DCD-1 (§3) a task with nothing done yet: its cells in the order of its rulebook and who writes
// and reviews it; what has nothing to say is not in the answer, and no 「?」 for a brand
#[test]
fn a_part_with_nothing_to_say_is_not_in_the_card() {
    let h = here();
    let item = h.item(&[A], &[B]);
    let v = read(&h, &item);
    assert_eq!(v["number"], "1");
    for k in ["ask", "up", "at", "places", "below", "skip_why"] {
        assert!(v.get(k).is_none(), "reason: {k}_with_nothing_to_say");
    }
    for k in [
        "worked_ms",
        "waited_ms",
        "stopped_ms",
        "last_at",
        "needs",
        "sent_back",
        "est_min",
    ] {
        assert!(
            v["basics"].get(k).is_none(),
            "reason: {k}_with_nothing_to_say"
        );
    }
    assert_eq!(v["basics"]["write"], json!([{ "seat": A, "brand": null }]));
    assert_eq!(v["basics"]["review"], json!([{ "seat": B, "brand": null }]));
    assert!(!v.to_string().contains('?'), "reason: a_question_mark");
    let cells = v["stations"].as_array().expect("reason: no_stations");
    assert!(cells
        .iter()
        .all(|c| c.get("times").is_none() && c.get("passed_by").is_none()));
    let book = &v["basics"]["rulebook"];
    assert_eq!(book["id"], aib_store::flow::RULEBOOK_FAST);
    assert_eq!(book["builtin"], true);
}

// DCD-2 how long each cell was worked, and the running one by when it began, never a length
#[test]
fn a_cell_says_how_long_it_was_worked_and_a_running_one_since_when() {
    let (h, hands, _k) = here_timed();
    let item = h.item(&[A], &[B]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    let v = read(&h, &item);
    let code = station(&v, CODE);
    assert_eq!(v["at"]["cell"], CODE);
    assert_eq!(code["now"], true);
    assert_eq!(code["since"]["kind"], "work", "reason: running_not_said");
    assert!(code.get("worked_ms").is_none(), "reason: a_running_length");
    hands.pass(30_000);
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    let v = read(&h, &item);
    let code = station(&v, CODE);
    assert_eq!(code["worked_ms"], 30_000, "reason: not_how_long");
    assert!(code.get("since").is_none() && code.get("now").is_none());
    assert_eq!(v["basics"]["worked_ms"], 30_000);
    assert!(v["basics"]["last_at"].is_string());
}

// DCD-3 a review that sends it back is counted where it went back to, and on the line of 怎麼試
#[test]
fn what_was_sent_back_is_counted_where_it_went() {
    let h = here();
    let item = h.item(&[A], &[B]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    let before = read(&h, &item);
    assert!(before["basics"].get("sent_back").is_none());
    ok(h.seat(B, &fail(&item, "r1")));
    let v = read(&h, &item);
    let now = h.cell(&item).expect("reason: no_cell");
    assert_eq!(
        station(&v, &now)["sent_back"],
        1,
        "reason: not_where_it_went"
    );
    assert_eq!(v["basics"]["sent_back"], 1);
    assert_eq!(v["basics"]["tests"][0]["sent_back"], 1);
}

// DCD-4 an item above has the tasks under it by the cell they stand in, not stations of its own;
// a task its trail and number; another item's are not counted
#[test]
fn an_item_above_says_where_the_tasks_under_it_stand() {
    let h = here();
    let p = h.project();
    let fruit = id_of(h.page(&add(&p, "Fruit", "s1")));
    let pear = id_of(h.page(&add_under(&p, &fruit, "Pear", "u1")));
    let plum = id_of(h.page(&add_under(&p, &fruit, "Plum", "u2")));
    let kale = id_of(h.page(&add(&p, "Kale", "s2")));
    id_of(h.page(&add_under(&p, &kale, "Stem", "u3")));
    ok(h.page(&assign(&pear, "write", A, "w1")));
    ok(h.page(&assign(&pear, "review", B, "r1")));
    ok(h.seat(A, &file(&pear, "claim", "mine", "c1")));
    let v = read(&h, &fruit);
    assert!(
        v.get("stations").is_none(),
        "reason: stations_of_an_item_above"
    );
    let places = &v["places"];
    assert_eq!(places["total"], 2, "reason: counts_what_is_beside");
    assert_eq!(places["not_begun"], 1);
    assert_eq!(places["cells"][0]["cell"], CODE);
    assert_eq!(places["cells"][0]["tasks"], 1);
    let below: Vec<&Value> = v["below"].as_array().expect("below").iter().collect();
    assert_eq!(below.len(), 2);
    assert_eq!(below[0]["id"], json!(pear));
    let stands = json!({ "cell": CODE, "kind": CODE });
    assert_eq!(below[0]["at"], stands, "reason: below_has_no_kind");
    assert!(below[1].get("at").is_none(), "reason: not_begun_stands");
    let v = read(&h, &plum);
    assert_eq!(v["number"], "1.2", "reason: not_its_place");
    assert_eq!(
        v["up"],
        json!([{ "id": fruit, "name": "Fruit", "level": 1, "layer": "minor" }])
    );
}

// DCD-5 an item that is not there is 404, the plugin off is refused as every read
#[test]
fn what_is_not_there_has_no_card() {
    let h = here();
    let item = h.item(&[A], &[B]);
    let got = |on: bool, id: &str| card_answer(on, Ok(h.db.clone()), &h.store, id, &|_| None);
    let none = code(&got(true, "dfi_nope"));
    assert_eq!(none, (StatusCode::NOT_FOUND, "not_found".to_owned()));
    let off = code(&got(false, &item));
    assert_eq!(off.1, "plugin_off");
}
