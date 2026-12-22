//! FLOW 2.1.5 (做法 r2 §1): 「AIB 開發」 added to the person's list as their own rulebook, with the
//! cells it uses.

use super::*;
use crate::dev_flow_template::{body, AIB_DEV, OWN, WORDS};
use crate::dev_flow_timeline::timeline_answer;
use aib_store::flow::custom::KIND_CUSTOM;

const NAME: &str = "AIB 開發";

fn add_it(name: &str, lang: &str, key: &str) -> Value {
    let mut b = book_create(name, key);
    b["template"] = json!(AIB_DEV);
    b["lang"] = json!(lang);
    b
}

/// The new rulebook's id in `v`.
fn made(v: &Value) -> String {
    text(&v["written"][0]["rulebook"]["id"])
}

/// The cells of `rulebook` now.
fn kept_cells(h: &Here, rulebook: &str) -> Vec<aib_store::flow::Cell> {
    let v = h.db.rulebook_version(rulebook, None).expect("read");
    let v = v.expect("reason: no_version");
    cells_of_json(&v.cells_json).expect("reason: cells_do_not_read")
}

/// The person's cells `rulebook` uses, in its order.
fn uses(h: &Here, rulebook: &str) -> Vec<String> {
    let cells = kept_cells(h, rulebook);
    let own = cells.iter().filter(|c| c.kind == KIND_CUSTOM);
    let id = |c: &aib_store::flow::Cell| match &c.settings[..] {
        [(_, aib_core::graph::Setting::Text(id))] => id.clone(),
        other => panic!("reason: not_one_cell {other:?}"),
    };
    own.map(id).collect()
}

fn counts(h: &Here) -> (usize, usize) {
    let snap = h.db.snapshot().expect("snapshot");
    let own = h.db.custom_latest().expect("read");
    (snap.rulebooks.len(), own.len())
}

// TPL1 one press: the rulebook and its five cells, each at version 1, worked by the one that tests
// and right after the hand in; it passes the checks an edit passes; the same key again is the
// first answer
#[test]
fn one_press_adds_the_rulebook_and_its_cells() {
    let h = here();
    let (books, own) = counts(&h);
    let v = ok(h.page(&add_it(NAME, "zh-TW", "t1")));
    let id = made(&v);
    assert_eq!(counts(&h), (books + 1, own + OWN.len()));
    let cells = kept_cells(&h, &id);
    let kinds: Vec<&str> = cells.iter().map(|c| c.kind.as_str()).collect();
    let want = [
        "claim",
        "plan",
        "review_plan",
        "code",
        "hand_in",
        "custom",
        "custom",
        "custom",
        "custom",
        "custom",
        "review_other",
        "review_person",
        "lookback",
    ];
    assert_eq!(kinds, want);
    assert_eq!(rb::check(&cells, &[]).map_err(|w| w.code), Ok(()));
    assert_eq!(rb::joined(&cells).map_err(|w| w.code), Ok(()));
    assert!(
        crate::dev_flow_custom::bodies_joined(&h.db, &cells).is_ok(),
        "reason: a_cell_the_flow_does_not_stop_at"
    );
    let same = crate::dev_flow_custom::guarded(&h.db, cells.clone());
    assert!(
        same.is_ok_and(|c| c == cells),
        "reason: asks_before_a_cell_with_no_action"
    );
    for (cell, part) in uses(&h, &id).iter().zip(OWN) {
        let v = h.db.custom_version(cell, None).expect("read");
        let v = v.expect("reason: cell_not_written");
        assert_eq!(v.version, 1);
        let b: crate::dev_flow_custom::Body = serde_json::from_str(&v.body_json).expect("json");
        assert_eq!(b.worker.as_deref(), Some("tester"), "{part}");
    }
    let again = ok(h.page(&add_it(NAME, "zh-TW", "t1")));
    assert_eq!(made(&again), id, "reason: added_twice");
    assert_eq!(counts(&h), (books + 1, own + OWN.len()));
}

// TPL2 deleted and added again: the same five cells are used, none made twice (18992 r1 L1)
#[test]
fn added_again_after_it_was_deleted_the_same_cells_are_used() {
    let h = here();
    let first = made(&ok(h.page(&add_it(NAME, "en", "t1"))));
    let cells = uses(&h, &first);
    ok(h.page(&book_delete(&first, None, "d1")));
    let (_, own) = counts(&h);
    let second = made(&ok(h.page(&add_it(NAME, "en", "t2"))));
    assert_ne!(first, second);
    assert_eq!(uses(&h, &second), cells, "reason: cells_made_twice");
    assert_eq!(counts(&h).1, own);
}

// TPL3 one of the names has other words: refused, that name said, nothing written, the cells
// before it neither; a rulebook's name taken is not said as a cell's
#[test]
fn a_name_of_other_words_is_said_and_nothing_is_written() {
    let h = here();
    let lang = rb::Lang::parse("en").expect("a language");
    let linux = body("linux", lang).name;
    h.own(&linux, &[]);
    let before = counts(&h);
    let v = match h.page(&add_it(NAME, "en", "t1")) {
        Ok((status, v)) => {
            assert_eq!(status, StatusCode::BAD_REQUEST);
            v
        }
        Err(r) => panic!("refused before it was looked at: {}", r.code),
    };
    assert_eq!(v["code"], "name_taken");
    assert_eq!((&v["what"], &v["name"]), (&json!("cell"), &json!(linux)));
    assert_eq!(counts(&h), before, "reason: written_by_half");
    // in another language its names are others: added
    ok(h.page(&add_it(NAME, "ja", "t2")));
    let r = h.page(&add_it(NAME, "ko", "t3"));
    assert_eq!(code(&r).1, "name_taken");
    let said = r.map(|(_, v)| v).unwrap_or_default();
    assert_eq!(said["what"], Value::Null, "reason: said_as_a_cells_name");
}

// TPL4 (R24) the person's alone; a template there is not, a language there is not, or both a
// template and a rulebook to copy: refused
#[test]
fn only_the_person_adds_one_there_is() {
    let h = here();
    let before = counts(&h);
    let r = h.seat(A, &add_it(NAME, "en", "s1"));
    assert_eq!(code(&r), (StatusCode::FORBIDDEN, "page_only".to_owned()));
    let mut none = add_it(NAME, "en", "t1");
    none["template"] = json!("strict");
    assert_eq!(code(&h.page(&none)).1, "template_unknown");
    let odd = add_it(NAME, "fr", "t2");
    assert_eq!(code(&h.page(&odd)).1, "invalid_request");
    let mut both = add_it(NAME, "en", "t3");
    both["from"] = json!(GENERAL);
    assert_eq!(code(&h.page(&both)).1, "invalid_request");
    let mut alone = book_create(NAME, "t4");
    alone["lang"] = json!("en");
    assert_eq!(code(&h.page(&alone)).1, "invalid_request");
    assert_eq!(counts(&h), before);
}

// TPL5 (R22) its words are the glossary's in four languages, and a cell of each is one the person
// could have made; the rules it names are rules there are
#[test]
fn its_words_are_in_four_languages_and_fit_a_cell() {
    let doc = include_str!("../../../../../docs/i18n/GLOSSARY-aib2.json");
    let v: Value = serde_json::from_str(doc).expect("reason: glossary_not_json");
    let terms = v["terms"].as_array().expect("reason: no_terms");
    for (key, w) in WORDS {
        let t = terms.iter().find(|t| t["key"] == *key);
        let t = t.unwrap_or_else(|| panic!("reason: not_in_glossary {key}"));
        for (l, word) in rb::LANGS.iter().zip(w) {
            assert_eq!(t[*l], *word, "reason: glossary_differs {key} {l}");
        }
    }
    for l in rb::LANGS {
        let lang = rb::Lang::parse(l).expect("a language");
        for part in OWN {
            let b = body(part, lang);
            let sent: Value = serde_json::from_str(&b.json()).expect("json");
            let got = crate::dev_flow_custom::check_body(&sent);
            assert!(got.is_ok_and(|g| g == b), "reason: not_a_cell {part} {l}");
        }
    }
    // what each of them is about is in the DEV-RULES, whose numbers do not move; not read
    // here: a change of docs alone runs no Rust test (xtask's docs_only_ci holds it so)
    let claim = WORDS.iter().find(|(k, _)| k.ends_with(".rule.claim"));
    let said = claim.expect("reason: no_rule").1[0];
    for rule in ["R16", "R18", "R19", "R21", "R22", "R23"] {
        assert!(said.contains(rule), "reason: not_named {rule}");
    }
}

// TPL6 a task of a project that follows it goes from the hand in to the first of its cells, where
// the one named to test is called
#[test]
fn a_task_stops_at_its_first_cell_for_the_tester() {
    let h = here();
    let (_, t) = h.minor("Fruit", &[A]);
    let id = made(&ok(h.page(&add_it(NAME, "en", "t1"))));
    h.quiet_book(&h.project(), &id);
    h.tester(&t[0], C);
    at_code(&h, &t[0]);
    h.hand_in(A, &t[0], "d1");
    assert_eq!(h.at(&t[0]), "own_mac");
    ok(h.report(C, &t[0], "ok", "r1"));
    assert_eq!(h.at(&t[0]), "own_knives");
}

// TPL14 (§3) its four cells that run tests take an ok once AIB heard them green there, 故意弄壞 a
// knife script too; 真的畫面 is the tester's word. The walk of them all to the review
#[test]
fn its_cells_are_walked_one_by_one_on_tests_aib_heard() {
    use crate::dev_flow_tickets::Ran;
    const TEST: &str = "cargo test -p basket";
    const KNIVES: &str = "bash knives/knives-basket.sh";
    let h = here();
    let (_, t) = h.minor("Fruit", &[A]);
    let id = made(&ok(h.page(&add_it(NAME, "en", "t1"))));
    h.quiet_book(&h.project(), &id);
    h.tester(&t[0], C);
    at_code(&h, &t[0]);
    h.hand_in(A, &t[0], "d1");
    for part in OWN {
        let here = format!("own_{part}");
        assert_eq!(h.at(&t[0]), here, "reason: not_one_after_the_other");
        let try_it = |runs: &[(&str, bool)], key: &str| {
            let runs = runs.iter().map(|(c, red)| Ran::new(c, *red));
            *h.repo.runs.lock().expect("runs") = runs.collect();
            code(&h.report(C, &t[0], "ok", &format!("{part}-{key}"))).1
        };
        if part == "screen" {
            assert_eq!(try_it(&[], "1"), "", "reason: a_look_needs_a_test");
            continue;
        }
        assert_eq!(try_it(&[(TEST, true)], "1"), "tests_red", "{part}");
        if part == "knives" {
            assert_eq!(try_it(&[(TEST, false)], "2"), "knives_not_heard");
        }
        let all = [(TEST, true), (TEST, false), (KNIVES, false)];
        let runs = if part == "knives" {
            &all[..]
        } else {
            &all[..2]
        };
        assert_eq!(try_it(runs, "3"), "", "reason: green_not_taken {part}");
    }
    assert_eq!(h.at(&t[0]), REVIEW);
}

/// The rules the template asks a claim for.
const LEAST: [&str; 3] = ["R16", "R18", "R21"];

/// A ticket of `kind` on `item` with these lists of rules in it.
fn with_rules(item: &str, kind: &str, rules: &[&str], not_yet: &[&str], key: &str) -> Value {
    let body = form(item, kind, "seen");
    let mut v: Value = serde_json::from_str(&body).expect("reason: form_not_json");
    v["rules"] = json!(rules);
    if !not_yet.is_empty() {
        v["rules_not_yet"] = json!(not_yet);
    }
    file_form(item, kind, &v, key)
}

/// The rules of [`at_code`]'s claim.
const NAMED: [&str; 4] = ["R16", "R18", "R21", "R25"];

/// `A` claims `item` with the rules asked for and one more, and the plan is passed.
fn at_code(h: &Here, item: &str) {
    let named = NAMED;
    ok(h.seat(A, &with_rules(item, "claim", &named, &[], "c1")));
    ok(h.seat(B, &with_rules(item, "review", &named, &[], "p1")));
    assert_eq!(h.at(item), CODE_CELL, "reason: plan_not_passed");
}

/// A task of a project that follows the template without its own cells: what AIB checks by itself
/// is left.
fn checked_task(h: &Here) -> String {
    checked_tasks(h, &[A]).remove(0)
}

/// [`checked_task`], one for each of `writers` in one small item.
fn checked_tasks(h: &Here, writers: &[&str]) -> Vec<String> {
    let (_, t) = h.minor("Fruit", writers);
    let id = made(&ok(h.page(&add_it(NAME, "en", "t1"))));
    let v = h.db.rulebook_version(&id, None).expect("read");
    let text = v.expect("reason: no_version").cells_json;
    let mut cells: Vec<Value> = serde_json::from_str(&text).expect("reason: cells_not_json");
    cells.retain(|c| c["kind"] != KIND_CUSTOM);
    ok(h.page(&book_edit(&id, &cells, "e1")));
    h.quiet_book(&h.project(), &id);
    t
}

/// The rules a 400 `rules_short` names.
fn missing(s: &Said) -> Value {
    match s {
        Ok((StatusCode::BAD_REQUEST, v)) if v["code"] == "rules_short" => v["missing"].clone(),
        other => panic!("reason: not_rules_short {:?}", code(other)),
    }
}

fn python(h: &Here, found: Option<&[(&str, &'static str)]>) {
    let of = |(path, why): &(&str, &'static str)| crate::dev_flow_new_python::Refused {
        path: (*path).to_owned(),
        why,
    };
    *h.repo.python.lock().expect("python") = found.map(|all| all.iter().map(of).collect());
}

// TPL7 (2.1.5 §2, R1) a done that brings Python is refused naming it, no ticket, the task still
// with its writer; not read is 沒辦法核; none: taken, and the done says what AIB read it for
#[test]
fn a_done_that_brings_python_is_not_taken() {
    let h = here();
    let t = checked_task(&h);
    at_code(&h, &t);
    let before = h.tickets(&t);
    python(&h, Some(&[("a.py", "python"), ("run", "python_line")]));
    match h.seat(A, &file(&t, "done", DONE_TEXT, "d1")) {
        Ok((StatusCode::CONFLICT, v)) => {
            assert_eq!(v["code"], "rule_broken", "reason: python_taken");
            let files = json!([{ "path": "a.py", "why": "python" },
                { "path": "run", "why": "python_line" }]);
            let rule = json!([{ "rule": "R1", "files": files, "more": 0 }]);
            assert_eq!(v["rules"], rule, "reason: python_not_named");
        }
        other => panic!("reason: python_taken {:?}", code(&other)),
    }
    python(&h, None);
    let s = h.seat(A, &file(&t, "done", DONE_TEXT, "d2"));
    let not_read = (StatusCode::CONFLICT, "cannot_check".to_owned());
    assert_eq!(code(&s), not_read, "reason: not_read_passed");
    assert_eq!(h.tickets(&t), before, "reason: a_refused_done_kept");
    assert_eq!(h.at(&t), CODE_CELL, "reason: moved_on");
    // the person sees why it is still with its writer, once for the same work and reason
    python(&h, Some(&[("a.py", "python"), ("run", "python_line")]));
    let again = h.seat(A, &file(&t, "done", DONE_TEXT, "d2b"));
    assert_eq!(code(&again).1, "rule_broken");
    let seen = || -> Vec<Value> {
        let (db, q) = (Ok(h.db.clone()), HashMap::new());
        let v = ok(timeline_answer(true, db, &h.store, &t, &q));
        assert_eq!(v["counts"]["ticket"], 3, "reason: not_counted");
        let mut all = v["lines"].as_array().expect("reason: no_lines").clone();
        all.retain(|l| l["what"] == "not_taken");
        all
    };
    let why = |l: &Value| json!([l["why"], l["files"]]);
    let mut whys: Vec<Value> = seen().iter().map(why).collect();
    whys.sort_by_key(Value::to_string);
    let want = [json!(["not_read", 0]), json!(["python", 2])];
    assert_eq!(whys, want, "reason: not_on_the_card");
    let whole = json!(seen()).to_string();
    assert!(!whole.contains("a.py"), "reason: a_file_named");
    assert!(seen().iter().all(|l| l["by"] == A && l["item"] == json!(t)));
    python(&h, Some(&[]));
    ok(h.seat(A, &file(&t, "done", DONE_TEXT, "d3")));
    let f = h.fields(&t, &h.done(&t));
    let read = json!({ "kind": "checked", "value": ["R1"] });
    assert_eq!(f["rules_checked"], read, "reason: not_said");
    let asked = h.repo.asked.lock().expect("asked").clone();
    let heads = asked.iter().filter(|(what, _)| *what == "python");
    assert_eq!(heads.count(), 4, "reason: not_read_again");
}

// TPL8 (R18, the other side) a rulebook that does not ask for it: AIB does not read it
#[test]
fn a_rulebook_without_the_check_takes_the_done_as_before() {
    let h = here();
    let t = h.another("Pears", &[A], &[B]);
    python(&h, Some(&[("a.py", "python")]));
    ok(h.seat(A, &file(&t, "claim", "mine", "c1")));
    ok(h.seat(A, &file(&t, "done", DONE_TEXT, "d1")));
    let asked = h.repo.asked.lock().expect("asked").clone();
    assert!(
        asked.iter().all(|(what, _)| *what != "python"),
        "reason: read_when_not_asked"
    );
}

// TPL9 (§3) a claim names at least the rules the cell asks for, by number and not by how many
#[test]
fn a_claim_without_the_rules_asked_for_is_refused() {
    let h = here();
    let t = checked_task(&h);
    let three = ["R16", "R25", "R26"];
    let s = h.seat(A, &with_rules(&t, "claim", &three, &[], "c1"));
    assert_eq!(missing(&s), json!(["R18", "R21"]), "reason: short_claim");
    assert_eq!(h.tickets(&t), 0);
    ok(h.seat(A, &with_rules(&t, "claim", &LEAST, &[], "c2")));
}

// RUL3 the seat that has to name rules is told the numbers and what each asks, before it claims:
// those this rulebook asks for at least, and a claim made of them is taken; after it, the reviewer
// is told those the claim names and a page's; a project of the person's own gets no "Rust only"
#[test]
fn a_seat_is_told_the_rules_it_has_to_name() {
    let h = here();
    let t = checked_task(&h);
    let read = |h: &Here, seat: &str, item: &str| {
        let body = json!({ "type": crate::dev_flow_read::TASK_READ, "item": item });
        ok(h.seat(seat, &body))["rules"].clone()
    };
    let numbers = |v: &Value| -> Vec<String> {
        let list = v["list"].as_array().expect("reason: no_list");
        list.iter().map(|r| text_or_empty(&r["rule"])).collect()
    };
    let before = read(&h, A, &t);
    assert_eq!(before["need"], json!(LEAST), "reason: least_not_told");
    let all = numbers(&before);
    assert!(all.contains(&"R1".to_owned()), "reason: aibs_own_not_told");
    assert!(LEAST.iter().all(|r| all.contains(&(*r).to_owned())));
    let need: Vec<&str> = LEAST.to_vec();
    ok(h.seat(A, &with_rules(&t, "claim", &need, &[], "c1")));
    let after = numbers(&read(&h, B, &t));
    assert_eq!(
        after,
        ["R16", "R18", "R19", "R21", "R22", "R23"],
        "reason: not_what_a_review_is_held_to"
    );
    // this project follows the checked rulebook: another one, as a person makes it
    let h = here();
    let plain = h.another("Pears", &[C], &[]);
    let told = numbers(&read(&h, C, &plain));
    assert!(told.contains(&"R18".to_owned()), "reason: nothing_to_pick");
    assert!(!told.contains(&"R1".to_owned()), "reason: aibs_own_given");
}

// TPL10 (§3) a plan's review names every rule of the claim, in one list or the other; the same
// in both is refused
#[test]
fn a_plans_review_names_every_rule_of_the_claim() {
    let h = here();
    let t = checked_task(&h);
    ok(h.seat(A, &with_rules(&t, "claim", &LEAST, &[], "c1")));
    let review = |rules: &[&str], later: &[&str], key: &str| {
        h.seat(B, &with_rules(&t, "review", rules, later, key))
    };
    let s = review(&["R16", "R1", "R2"], &["R18"], "p1");
    assert_eq!(missing(&s), json!(["R21"]), "reason: short_review");
    let s = review(&["R16", "R18"], &["R18", "R21"], "p2");
    let twice = (StatusCode::BAD_REQUEST, "ticket_rules".to_owned());
    assert_eq!(code(&s), twice, "reason: in_both_lists");
    ok(review(&["R16"], &["R18", "R21"], "p3"));
    assert_eq!(h.at(&t), CODE_CELL);
}

// TPL11 (§3, afb95 r2 L3) the work's review: the claim's rules now, none left for later, and a
// page's when the work touches one, committed before the claim too and said in the claim or not
#[test]
fn the_works_review_names_the_claims_rules_and_a_pages() {
    let h = here();
    let t = checked_task(&h);
    at_code(&h, &t);
    let page = vec!["apps/web/dist/dev-flow.js".to_owned()];
    *h.repo.before.lock().expect("before") = page;
    h.hand_in(A, &t, "d1");
    let named = NAMED;
    let s = h.seat(B, &with_rules(&t, "review", &named[..3], &["R25"], "v1"));
    let later = (StatusCode::BAD_REQUEST, "ticket_rules".to_owned());
    assert_eq!(code(&s), later, "reason: left_for_later");
    let s = h.seat(B, &with_rules(&t, "review", &named[..3], &[], "v2"));
    let want = json!(["R25", "R19", "R22", "R23"]);
    assert_eq!(missing(&s), want, "reason: short_review_taken");
    let all = [&named[..], &["R19", "R22", "R23"]].concat();
    ok(h.seat(B, &with_rules(&t, "review", &all, &[], "v3")));
}

// TPL13 (§3, afb95 on 7742a6679 M1) a task handed in before the last of its small item is reviewed
// at 回頭看: that review counts for 合回, and names every rule all the same
#[test]
fn a_review_before_the_small_item_is_whole_names_every_rule() {
    let h = here();
    let t = checked_tasks(&h, &[A, C]);
    at_code(&h, &t[0]);
    h.hand_in(A, &t[0], "d1");
    assert_eq!(h.at(&t[0]), "lookback", "reason: not_waiting_for_the_other");
    let review = |rules: &[&str], key: &str| {
        let form = with_rules(&t[0], "review", rules, &[], key);
        h.seat(B, &form)
    };
    let s = review(&NAMED[..3], "v1");
    assert_eq!(missing(&s), json!(["R25"]), "reason: short_review_taken");
    ok(review(&NAMED, "v2"));
}

// TPL12 what AIB checks at a cell is in the words the AI reads there, and only there; that the
// person may turn it off is not
#[test]
fn the_ai_reads_what_is_checked_before_it_files() {
    let h = here();
    let id = made(&ok(h.page(&add_it(NAME, "en", "t1"))));
    let words = |book: &str, cell: &str| {
        let w = rule_words(&h.db, book, &h.project(), cell, &[]).expect("read");
        w.text.expect("reason: no_cell")
    };
    let label = rb::words(rb::LABEL_CHECK).expect("reason: no_words")[0];
    for (cell, says) in [
        ("claim", "R16 R18 R21"),
        ("review_plan", "rules_not_yet"),
        ("hand_in", ".pyw"),
        ("review_other", "R19、R22、R23"),
        ("lookback", "R19、R22、R23"),
    ] {
        let w = words(&id, cell);
        let told = w.contains(label) && w.contains(says);
        assert!(told, "reason: not_told {cell} {w}");
    }
    for (book, cell) in [(id.as_str(), CODE_CELL), (GENERAL, "hand_in")] {
        let w = words(book, cell);
        assert!(!w.contains(label), "reason: told_of_no_check {cell}");
    }
}
