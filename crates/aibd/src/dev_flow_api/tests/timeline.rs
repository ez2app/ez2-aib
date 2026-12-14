//! FLOW 3.3.3 (做法 r3 §4): the 紀錄 of an item, read of what the real acts wrote.

use super::*;
use crate::dev_flow_timeline::{timeline_answer, AGREE, COUNCIL, KINDS, REVIEW, TICKET, WORDS};
use aib_store::flow::{CouncilMarkRow, CouncilRow, CouncilWrite, CN_TOO_FEW};

fn read(h: &Here, item: &str, q: &[(&str, &str)]) -> Said {
    let q = q.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned()));
    timeline_answer(true, Ok(h.db.clone()), &h.store, item, &q.collect())
}

fn lines(v: &Value) -> Vec<Value> {
    v["lines"].as_array().expect("reason: no_lines").clone()
}

fn council(h: &Here, id: &str, item: &str, at: &str) {
    let row = CouncilRow {
        id: id.to_owned(),
        project: h.project(),
        item: item.to_owned(),
        cell: None,
        station: None,
        settings_json: "{}".to_owned(),
        by: BY.to_owned(),
        opened_ms: T0,
        opened_at: at.to_owned(),
    };
    h.db.open_council(row, Vec::new()).expect("council");
}

// DTL-1 (§4) each thing is one line of one kind with who did it; the person's words of a 不對 are
// there in full; what is asked of one kind is that kind alone, the counts of all the same
#[test]
fn each_thing_is_one_line_of_one_kind() {
    let h = here();
    let item = h.item(&[A], &[B]);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    ok(h.seat(B, &file(&item, "review", "fine", "r1")));
    let no = accept(&item, VERDICT_NOT_OK, "n1");
    ok(h.page(&no));
    council(&h, "dfc_1", &item, AT);
    let v = ok(read(&h, &item, &[]));
    let want = json!({ "words": 1, "agree": 0, "ticket": 2, "review": 1, "council": 1 });
    assert_eq!(v["counts"], want);
    assert_eq!(v["next"], Value::Null);
    let all = lines(&v);
    assert_eq!(all.len(), 5);
    let of = |kind: &str| -> Vec<&Value> { all.iter().filter(|l| l["kind"] == kind).collect() };
    assert_eq!(of(WORDS)[0]["text"], no["saw"], "reason: words_not_whole");
    assert_eq!(of(WORDS)[0]["what"], "not_ok");
    assert_eq!(of(REVIEW)[0]["by"], json!(B), "reason: not_who_did_it");
    assert_eq!(of(REVIEW)[0]["verdict"], "pass");
    assert_eq!(of(COUNCIL)[0]["council"], "dfc_1");
    assert!(of(AGREE).is_empty(), "reason: a_no_taken_as_a_yes");
    for k in KINDS {
        let one = ok(read(&h, &item, &[("kind", k)]));
        assert_eq!(one["counts"], want, "reason: counts_of_the_kind_alone");
        assert_eq!(lines(&one).len(), of(k).len());
        assert!(lines(&one).iter().all(|l| l["kind"] == k), "reason: {k}");
    }
    assert_eq!(of(TICKET).len(), 2);
}

// DTL-2 an item above has what is under it, and nothing of another beside it
#[test]
fn an_item_above_has_what_is_under_it_and_not_what_is_beside() {
    let h = here();
    let p = h.project();
    let fruit = id_of(h.page(&add(&p, "Fruit", "s1")));
    let pear = id_of(h.page(&add_under(&p, &fruit, "Pear", "u1")));
    let kale = id_of(h.page(&add(&p, "Kale", "s2")));
    council(&h, "dfc_1", &pear, "2026-12-11T09:00:01.000Z");
    council(&h, "dfc_2", &kale, "2026-12-11T09:00:02.000Z");
    let ids = |item: &str| -> Vec<String> {
        let v = ok(read(&h, item, &[]));
        lines(&v).iter().map(|l| text(&l["id"])).collect()
    };
    assert_eq!(ids(&fruit), ["dfc_1"], "reason: not_what_is_under");
    assert_eq!(ids(&pear), ["dfc_1"]);
    assert_eq!(ids(&kale), ["dfc_2"]);
}

// DTL-3 the latest first, 50 a page; the next page goes on after the last line, none twice and
// none left out though one was written meanwhile
#[test]
fn the_pages_go_on_where_the_one_before_ended() {
    let h = here();
    let item = h.item(&[A], &[B]);
    let at = |n: usize| format!("2026-12-11T09:{:02}:{:02}.000Z", n / 60, n % 60);
    for n in 0..60 {
        council(&h, &format!("dfc_{n:02}"), &item, &at(n));
    }
    let one = ok(read(&h, &item, &[]));
    let first: Vec<String> = lines(&one).iter().map(|l| text(&l["id"])).collect();
    assert_eq!(first.len(), 50);
    assert_eq!(first[0], "dfc_59", "reason: not_the_latest_first");
    council(&h, "dfc_99", &item, &at(99));
    let two = ok(read(&h, &item, &[("before", &text(&one["next"]))]));
    let rest: Vec<String> = lines(&two).iter().map(|l| text(&l["id"])).collect();
    let want: Vec<String> = (0..10).rev().map(|n| format!("dfc_{n:02}")).collect();
    assert_eq!(rest, want, "reason: a_line_twice_or_left_out");
    assert_eq!(two["next"], Value::Null);
}

// DTL-5 (18992 讀取碼 r1 L2) a council that ended with no conclusion says so; a note of the
// person's is there with its words
#[test]
fn a_council_that_ended_with_no_conclusion_and_a_note_are_lines_too() {
    let h = here();
    let item = h.item(&[A], &[B]);
    council(&h, "dfc_1", &item, AT);
    let m = CouncilMarkRow {
        id: "dfk_1".to_owned(),
        council: "dfc_1".to_owned(),
        member: String::new(),
        kind: CN_TOO_FEW.to_owned(),
        by: "aibd".to_owned(),
        at_ms: T0 + 1,
        at: "2026-12-11T09:00:01.000Z".to_owned(),
    };
    let w = CouncilWrite {
        marks: vec![m],
        ..CouncilWrite::default()
    };
    let done = h.db.council_apply("dfc_1", move |_| Ok(w));
    done.expect("write").expect("reason: not_marked");
    let note = json!({
        "type": crate::dev_flow_notes::NOTE_ADD,
        "item": item,
        "text": "blue, not red",
        "idem_key": "n1",
    });
    ok(h.page(&note));
    let all = lines(&ok(read(&h, &item, &[])));
    assert_eq!(all[0]["what"], CN_TOO_FEW, "reason: still_open");
    assert_eq!(all[0]["council"], "dfc_1");
    let said = all.iter().find(|l| l["kind"] == WORDS);
    let said = said.expect("reason: no_note");
    assert_eq!(
        (&said["what"], &said["text"]),
        (&json!("note"), &json!("blue, not red"))
    );
}

// DTL-4 what is asked in another shape is refused, an item that is not there is 404, the plugin
// off is refused as every read
#[test]
fn what_is_not_a_timeline_read_is_refused() {
    let h = here();
    let item = h.item(&[A], &[B]);
    for (k, v, why) in [
        ("kind", "letters", "kind"),
        ("before", "yesterday", "before"),
        ("before", "~", "before"),
        ("page", "2", "unknown_field"),
    ] {
        let got = code(&read(&h, &item, &[(k, v)]));
        assert_eq!(got, (StatusCode::BAD_REQUEST, why.to_owned()));
    }
    let none = code(&read(&h, "dfi_nope", &[]));
    assert_eq!(none, (StatusCode::NOT_FOUND, "not_found".to_owned()));
    let off = timeline_answer(false, Ok(h.db.clone()), &h.store, &item, &HashMap::new());
    assert_eq!(code(&off).1, "plugin_off");
}
