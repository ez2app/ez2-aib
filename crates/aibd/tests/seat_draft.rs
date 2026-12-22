#![allow(clippy::unwrap_used)] // test code: a panic is the failure report

//! What a seat hands in at the end of its answer (`seat_draft`): only its own code counts, only
//! for what that code is for, and a block that is not whole is refused as a whole. All data here
//! is made up. Taken in by path, as in `note_fmt.rs`: not wired yet.

#[allow(dead_code)]
#[path = "../src/note_fmt.rs"]
mod note_fmt;
#[allow(dead_code)]
#[path = "../src/note_fmt_body.rs"]
mod note_fmt_body;
#[path = "../src/seat_draft.rs"]
mod seat_draft;

use seat_draft::*;

const TALK: &str = "k7m2q9x4w8tn";
const LETTER: &str = "p3x8d1v6b0zz";
const OTHER: &str = "aaaaaaaaaaaa";

fn codes() -> [Code<'static>; 2] {
    [
        Code::Talk {
            code: TALK,
            seat: "ab12c",
        },
        Code::Letter {
            code: LETTER,
            seat: "ab12c",
            turn: 7,
            used: false,
        },
    ]
}

fn go(text: &str) -> Taken {
    take(
        &Answer {
            seat: "ab12c",
            turn: 7,
            text,
            whole: true,
        },
        &codes(),
    )
}

fn block(code: &str, items: &str) -> String {
    format!("```json\n{{\"aib\": \"{code}\", \"v\": 1, \"items\": [{items}]}}\n```")
}

const MEMO: &str = r#"{"kind": "memory", "text": "做到第二步"}"#;

fn memo(t: &str) -> Result<Item, Refused> {
    Ok(Item::Memory(t.into()))
}

/// The one thing that came with the conversation's code, or why nothing did.
fn talk(text: &str) -> Result<Vec<Result<Item, Refused>>, &'static str> {
    let mut t = go(text);
    assert_eq!(t.got.len(), 1, "reason: not_one {t:?}");
    assert_eq!(t.got[0].0, 0);
    t.got.remove(0).1
}

/// SD1: the shape of the design, taken out of the answer; the page shows the rest.
#[test]
fn a_draft_is_taken_out_of_the_answer() {
    let text = r#"好，付款頁先不動。

```json
{"a": 1}
```

```json
{"aib": "k7m2q9x4w8tn", "v": 1, "items": [
  {"kind": "note", "type": "decision", "title": "付款頁先不動",
   "tags": ["website/checkout"],
   "links": [{"to": "3mx7k0", "rel": "basis", "why": "退款還沒測，現在改會分不出錯在哪"}],
   "text": "等金流 7 項都測完再改。\n```\n程式\n```"},
  {"kind": "read", "uids": ["3mywo0"]},
  {"kind": "note", "type": "term", "title": "上架", "text": "審稿後公開"}
]}
```
"#;
    let t = go(text);
    assert_eq!(
        t.shown, "好，付款頁先不動。\n\n```json\n{\"a\": 1}\n```",
        "reason: shown_wrong"
    );
    assert_eq!((t.strange, t.got.len(), t.older), (0, 1, 0));
    let got = t.got[0].1.clone().unwrap();
    let [Ok(Item::Note {
        about,
        title,
        text,
        tags,
        links,
    }), Ok(Item::Read(uids)), Ok(Item::Note {
        tags: none,
        links: no,
        ..
    })] = got.as_slice()
    else {
        panic!("reason: items {got:?}");
    };
    assert_eq!(
        (about.as_str(), title.as_str()),
        ("decision", "付款頁先不動")
    );
    assert_eq!(text, "等金流 7 項都測完再改。\n```\n程式\n```");
    assert_eq!(tags, &["website/checkout"]);
    let l = &links[0];
    assert_eq!((l.to.as_str(), l.rel.as_str()), ("3mx7k0", "basis"));
    assert_eq!(uids, &["3mywo0"]);
    assert!(none.is_empty() && no.is_empty());
    // an answer with none is shown as it is
    let t = go("只有話。\n");
    assert_eq!(
        t,
        Taken {
            shown: "只有話。\n".into(),
            ..Taken::default()
        }
    );
}

/// SD2: another's code, a made-up one and one of another seat hand in nothing; it is counted, the
/// block stays where it was, and nothing says why.
#[test]
fn anothers_code_hands_in_nothing() {
    for code in [OTHER, "", "K7M2Q9X4W8TN", "k7m2q9x4w8t", "k7m2q9x4w8tn "] {
        let text = format!("字\n{}", block(code, MEMO));
        let t = go(&text);
        assert_eq!((t.got.len(), t.strange), (0, 1), "reason: let_in {code:?}");
        assert_eq!(t.shown, text);
    }
    let text = block(TALK, MEMO);
    let t = take(
        &Answer {
            seat: "zz999",
            turn: 7,
            text: &text,
            whole: true,
        },
        &codes(),
    );
    assert_eq!(
        (t.got.len(), t.strange),
        (0, 1),
        "reason: another_seats_code"
    );
    // a code aib would never draw is no code, even when it is in the list
    let t = take(
        &Answer {
            seat: "ab12c",
            turn: 7,
            text: &block("", MEMO),
            whole: true,
        },
        &[Code::Talk {
            code: "",
            seat: "ab12c",
        }],
    );
    assert_eq!(t.got.len(), 0, "reason: empty_code");
    // a copied block after the seat's own: its own is not the last thing said
    let text = format!("{}\n{}", block(TALK, MEMO), block(OTHER, MEMO));
    assert_eq!(talk(&text), Err("draft_not_last"));
}

/// SD3: a letter's code is for its own turn, once, and one block of it.
#[test]
fn a_letters_code_is_for_one_turn_and_once() {
    let review = r#"{"kind": "review_plan", "text": "可以"}"#;
    let with = |turn, used, text: &str| {
        let c = [Code::Letter {
            code: LETTER,
            seat: "ab12c",
            turn,
            used,
        }];
        let mut t = take(
            &Answer {
                seat: "ab12c",
                turn: 7,
                text,
                whole: true,
            },
            &c,
        );
        assert_eq!(t.shown, "", "reason: json_shown");
        t.got.remove(0).1
    };
    let one = block(LETTER, review);
    // this far it is let in; the fields of a review are not settled yet
    assert_eq!(with(7, false, &one), Err("draft_kind_not_ready"));
    assert_eq!(with(7, true, &one), Err("draft_code_used"));
    assert_eq!(with(6, false, &one), Err("draft_code_over"));
    assert_eq!(with(8, false, &one), Err("draft_code_over"));
    assert_eq!(with(7, false, &format!("{one}\n{one}")), Err("draft_twice"));
}

/// SD4: a conversation's code never hands in a review, a letter's never a note.
#[test]
fn each_code_has_its_own_kinds() {
    let note = r#"{"kind": "note", "type": "note", "title": "字", "text": "字"}"#;
    for kind in ["review_plan", "review_result"] {
        let i = format!(r#"{{"kind": "{kind}", "text": "可以"}}"#);
        assert_eq!(talk(&block(TALK, &i)), Err("draft_kind_not_with_this_code"));
        // one of them and the good one goes too
        assert_eq!(
            talk(&block(TALK, &format!("{note},{i}"))),
            Err("draft_kind_not_with_this_code")
        );
        assert_eq!(
            go(&block(LETTER, &i)).got,
            [(1, Err("draft_kind_not_ready"))]
        );
    }
    for kind in [
        "note", "read", "handoff", "memory", "progress", "persona", "role_way",
    ] {
        let i = format!(r#"{{"kind": "{kind}", "text": "字"}}"#);
        assert_eq!(
            go(&block(LETTER, &i)).got,
            [(1, Err("draft_kind_not_with_this_code"))]
        );
    }
    for kind in ["progress", "persona", "role_way"] {
        let i = format!(r#"{{"kind": "{kind}", "text": "字"}}"#);
        assert_eq!(talk(&block(TALK, &i)), Err("draft_kind_not_ready"));
    }
    assert_eq!(
        talk(&block(TALK, r#"{"kind": "Note", "text": "字"}"#)),
        Err("draft_kind_unknown")
    );
    // both codes in one answer: each by itself
    let t = go(&format!(
        "字\n{}\n\n{}\n",
        block(LETTER, note),
        block(TALK, MEMO)
    ));
    assert_eq!(t.shown, "字");
    assert_eq!(
        t.got,
        [
            (0, Ok(vec![memo("做到第二步")])),
            (1, Err("draft_kind_not_with_this_code"))
        ]
    );
}

/// SD5: as large as it may be is taken; one byte or one thing more is refused as a whole.
#[test]
fn how_much_may_be_handed_in() {
    let sized = |n: usize| {
        let i = r#"{"kind": "note", "type": "note", "title": "字", "text": "字"}"#;
        let b = block(TALK, i);
        let inside = b.len() - "```json\n```".len();
        b.replace("\n```", &format!("{}\n```", " ".repeat(n - inside)))
    };
    assert!(talk(&sized(BLOCK_MAX)).is_ok(), "reason: largest_refused");
    assert_eq!(talk(&sized(BLOCK_MAX + 1)), Err("draft_too_large"));
    let note = r#"{"kind": "note", "type": "note", "title": "字", "text": "字"}"#;
    let many = |n| block(TALK, &vec![note; n].join(","));
    assert_eq!(talk(&many(ITEMS_MAX)).unwrap().len(), ITEMS_MAX);
    assert_eq!(talk(&many(ITEMS_MAX + 1)), Err("draft_too_many"));
    assert_eq!(talk(&block(TALK, "")), Ok(vec![]));

    // one text too long: that one, and the others stand
    let long = |kind: &str, n: usize| match kind {
        "note" => format!(
            r#"{{"kind": "note", "type": "note", "title": "字", "text": "{}"}}"#,
            "x".repeat(n)
        ),
        k => format!(r#"{{"kind": "{k}", "text": "{}"}}"#, "x".repeat(n)),
    };
    for (kind, max) in [
        ("note", note_fmt_body::TEXT_MAX),
        ("handoff", LONG_MAX),
        ("memory", LONG_MAX),
    ] {
        assert!(talk(&block(TALK, &long(kind, max))).unwrap()[0].is_ok());
        let got = talk(&block(TALK, &format!("{},{note}", long(kind, max + 1)))).unwrap();
        assert_eq!(
            got[0],
            Err(Refused {
                kind,
                why: "draft_text_too_large"
            })
        );
        assert!(got[1].is_ok(), "reason: all_refused_for_one");
    }
    // more than one hand-over, or more notes to see than may be: none of them
    let read = |u: &str| format!(r#"{{"kind": "read", "uids": [{u}]}}"#);
    assert!(talk(&block(TALK, &read(r#""a","b","c""#))).unwrap()[0].is_ok());
    for (i, kind) in [
        (format!("{MEMO},{MEMO}"), "memory"),
        (format!("{0},{0}", long("handoff", 1)), "handoff"),
        (read(r#""a","b","c","d""#), "read"),
        (
            format!("{},{}", read(r#""a","b""#), read(r#""c","d""#)),
            "read",
        ),
    ] {
        let got = talk(&block(TALK, &format!("{i},{note}"))).unwrap();
        let (last, rest) = got.split_last().unwrap();
        assert!(last.is_ok());
        let no = Err(Refused {
            kind,
            why: "draft_more_than_may_be",
        });
        assert!(rest.iter().all(|r| *r == no), "reason: one_picked {rest:?}");
    }
}

/// SD6: json that does not read, or is not the shape, is refused as a whole and is not shown.
#[test]
fn what_is_not_the_shape() {
    let good = block(TALK, MEMO);
    for (from, to, want) in [
        ("]}", "]", "draft_not_json"),
        ("]}", "],}", "draft_not_json"),
        ("]}", "]} 完", "draft_not_json"),
        ("\"v\": 1", "\"v\": 1, \"v\": 1", "draft_not_json"),
        (
            "\"text\":",
            "\"kind\": \"note\", \"text\":",
            "draft_not_json",
        ),
        ("\"v\": 1", "\"v\": 2", "draft_shape"),
        ("\"v\": 1", "\"v\": \"1\"", "draft_shape"),
        ("\"v\": 1", "\"v\": 1.0", "draft_shape"),
        ("\"v\": 1, ", "", "draft_shape"),
        ("\"v\": 1", "\"v\": 1, \"seat\": \"zz999\"", "draft_shape"),
        ("\"items\"", "\"item\"", "draft_shape"),
        ("[{", "{\"a\": [{", "draft_not_json"),
        ("\"text\":", "\"seat\": \"zz999\", \"text\":", "draft_shape"),
        ("\"text\":", "\"words\":", "draft_shape"),
        ("\"做到第二步\"", "[\"字\"]", "draft_shape"),
        ("{\"kind\"", "1, {\"kind\"", "draft_shape"),
    ] {
        let text = good.replacen(from, to, 1);
        assert_ne!(text, good);
        assert_eq!(talk(&text), Err(want), "reason: {from} as {to}");
        assert_eq!(go(&text).shown, "");
    }
    // the keys in another order, and a line break in between
    let turned =
        format!("```json\n{{\"items\": [{MEMO}],\n\"v\": 1,\n\"aib\"\n: \"{TALK}\"}}\n```");
    assert_eq!(talk(&turned), Ok(vec![memo("做到第二步")]));
    for bad in [
        r#"{"kind": "note", "title": "字", "text": "字"}"#,
        r#"{"kind": "note", "type": "note", "title": "字", "text": "字", "uid": "3n1620"}"#,
        r#"{"kind": "note", "type": "note", "title": "字", "text": "字", "tags": "a"}"#,
        r#"{"kind": "note", "type": "note", "title": "字", "text": "字", "tags": [1]}"#,
        r#"{"kind": "note", "type": "note", "title": "字", "text": "字", "links": ["a"]}"#,
        r#"{"kind": "note", "type": "note", "title": "字", "text": "字", "links": [{"to": "a", "rel": "basis"}]}"#,
        r#"{"kind": "note", "type": "note", "title": "字", "text": "字", "links": [{"to": "a", "rel": "basis", "why": "b", "title": "c"}]}"#,
        r#"{"kind": "read", "uids": "a"}"#,
        r#"{"text": "字"}"#,
    ] {
        assert_eq!(
            talk(&block(TALK, &format!("{MEMO},{bad}"))),
            Err("draft_shape"),
            "reason: {bad}"
        );
    }
    // so deep that a reader could fall over
    let deep = block(TALK, &format!("{}{}", "[".repeat(5000), "]".repeat(5000)));
    assert_eq!(talk(&deep), Err("draft_not_json"));
}

/// SD7: a block inside another one, in a quote or in a list is text; one that never closes, or
/// has words after it, is refused.
#[test]
fn only_a_block_that_stands_by_itself() {
    let b = block(TALK, MEMO);
    let quoted: String = b.lines().map(|l| format!("> {l}\n")).collect();
    let listed: String = b.lines().map(|l| format!("  {l}\n")).collect();
    for text in [
        format!("````text\n{b}\n````"),
        format!("````text\n```\n{b}\n````"),
        format!("~~~\n{b}\n~~~"),
        format!("```\n{}", b.replace("```json", "")),
        format!("  ````\n{b}\n  ````"),
        format!("````json\n{b}\n````"),
        quoted,
        format!("- 項目\n{listed}"),
        b.replace("```json", "```"),
        b.replace("```json", "```json5"),
        b.replace("```json", "``json"),
        format!("字 {b}"),
    ] {
        let t = go(&text);
        assert!(t.got.is_empty(), "reason: taken {text}");
        assert_eq!(t.shown, text);
    }
    assert_eq!(talk(&format!("{b}\n\n \n")), Ok(vec![memo("做到第二步")]));
    assert_eq!(talk(&b.replace('\n', "\r\n")), Ok(vec![memo("做到第二步")]));
    assert_eq!(talk(&format!("{b}\n以上。")), Err("draft_not_last"));
    assert_eq!(go(&format!("字\n{b}\n以上。")).shown, "字\n以上。");
    for open in [
        b.strip_suffix("\n```").unwrap().to_string(),
        b.replace("\n```", "```"),
        b.replace("\n```", "\n``"),
        b.replace("\n```", "\n``` 完"),
        b.replace("\n```", "\n~~~"),
    ] {
        assert_eq!(talk(&open), Err("draft_not_closed"), "reason: {open}");
        assert_eq!(go(&format!("字\n{open}")).shown, "字");
    }
    // an answer aib has not all of
    let t = take(
        &Answer {
            seat: "ab12c",
            turn: 7,
            text: &b,
            whole: false,
        },
        &codes(),
    );
    assert_eq!(t.got, [(0, Err("draft_answer_cut"))]);
}

/// SD8: the same block twice, or an old one shown again: the last counts, once.
#[test]
fn the_same_block_twice_is_one() {
    let b = block(TALK, MEMO);
    let t = go(&format!("{b}\n{b}"));
    assert_eq!(
        t.got,
        [(0, Ok(vec![memo("做到第二步")]))],
        "reason: taken_twice"
    );
    assert_eq!(t.shown, "");
    let newer = b.replace("第二步", "第三步");
    assert_eq!(
        talk(&format!("剛才的：\n{b}\n現在的：\n{newer}")),
        Ok(vec![memo("做到第三步")])
    );
    // the last does not read: the one before does not stand in for it
    let broken = newer.replace("]}", "]");
    assert_eq!(talk(&format!("{b}\n{broken}")), Err("draft_not_json"));
}

/// SD9: any mix of marks is an answer: no panic, and what is shown has no block of a known code.
#[test]
fn any_mix_is_an_answer() {
    let b = block(TALK, MEMO);
    let l = block(LETTER, MEMO);
    let pieces = [
        "```",
        "````",
        "~~~",
        "```json",
        "\n",
        "\n",
        "\n",
        " ",
        "  ",
        "> ",
        "字",
        "{",
        "}",
        "\"aib\"",
        ":",
        "\"",
        TALK,
        b.as_str(),
        l.as_str(),
        "\r\n",
        "[",
        "]",
        "- ",
    ];
    let mut x: u64 = 0x1223;
    let mut next = |n: usize| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        usize::try_from(x % u64::try_from(n).unwrap()).unwrap()
    };
    let mut taken = 0;
    for _ in 0..20_000 {
        let text: String = (0..1 + next(12))
            .map(|_| pieces[next(pieces.len())])
            .collect();
        let t = go(&text);
        taken += t.got.iter().filter(|(_, g)| g.is_ok()).count();
        assert!(t.shown.len() <= text.len());
        for (_, g) in &t.got {
            if let Ok(items) = g {
                assert_eq!(items, &[memo("做到第二步")], "reason: made_up {text:?}");
            }
        }
        if !t.got.is_empty() {
            assert!(t.shown.len() < text.len(), "reason: still_shown {text:?}");
        }
    }
    assert!(taken > 100, "reason: the_mix_never_hands_in {taken}");
}

/// Handed in twice in one answer: the last one counts, and that there was another is told.
#[test]
fn an_earlier_hand_in_is_counted() {
    let one = |kind: &str| {
        format!("```json\n{{\"aib\":\"{TALK}\",\"v\":1,\"items\":[{{\"kind\":\"{kind}\",\"text\":\"字\"}}]}}\n```\n")
    };
    let text = format!(
        "好。\n{}再來。\n{}{}",
        one("memory"),
        one("handoff"),
        one("memory")
    );
    let a = Answer {
        seat: "ab12c",
        turn: 7,
        text: &text,
        whole: true,
    };
    let t = take(&a, &codes());
    assert_eq!(t.older, 2, "reason: lost_without_a_word");
    assert_eq!(t.got.len(), 1);
    assert_eq!(
        t.got[0].1.as_ref().unwrap(),
        &[Ok(Item::Memory("字".into()))]
    );
    // a letter's code is refused for it, and says so by itself
    let text = text.replace(TALK, LETTER);
    let t = take(&Answer { text: &text, ..a }, &codes());
    assert_eq!((t.older, t.got[0].1.clone()), (0, Err("draft_twice")));
}
