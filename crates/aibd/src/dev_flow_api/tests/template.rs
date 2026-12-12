//! FLOW 2.1.5 (做法 r2 §1): 「AIB 開發」 added to the person's list as their own rulebook, with the
//! cells it uses.

use super::*;
use crate::dev_flow_template::{body, AIB_DEV, OWN, WORDS};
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
    let rules = include_str!("../../../../../docs/DEV-RULES.zh-TW.md");
    let claim = WORDS.iter().find(|(k, _)| k.ends_with(".rule.claim"));
    let said = claim.expect("reason: no_rule").1[0];
    for (rule, about) in [
        ("R16", "macOS 與 Windows"),
        ("R18", "測試與刀"),
        ("R19", "實際開過才算驗過"),
        ("R21", "交件最後三行"),
        ("R22", "英、繁中、日、韓四種"),
        ("R23", "畫面用產品名"),
    ] {
        assert!(said.contains(rule), "reason: not_named {rule}");
        let line = rules.lines().find(|l| l.contains(&format!("**{rule}**")));
        let line = line.unwrap_or_else(|| panic!("reason: no_such_rule {rule}"));
        assert!(line.contains(about), "reason: another_rule_now {rule}");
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
    h.plan_passed(A, &t[0], "1");
    h.hand_in(A, &t[0], "d1");
    assert_eq!(h.at(&t[0]), "own_mac");
    ok(h.report(C, &t[0], "ok", "r1"));
    assert_eq!(h.at(&t[0]), "own_knives", "reason: not_one_after_the_other");
}
