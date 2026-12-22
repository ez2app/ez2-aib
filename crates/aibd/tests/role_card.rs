#![allow(clippy::unwrap_used)] // test code: a panic is the failure report

//! A role's card (`role_card`): written and read back the same, told to a seat without where
//! things came from, and no property on it is a permission. All data here is made up. Taken in
//! by path, as in `note_fmt.rs`: not wired yet.

#[allow(dead_code)]
#[path = "../src/note_fmt.rs"]
mod note_fmt;
#[allow(dead_code)]
#[path = "../src/note_fmt_body.rs"]
mod note_fmt_body;
#[allow(dead_code)]
#[path = "../src/note_fmt_read.rs"]
mod note_fmt_read;
#[allow(dead_code)]
#[path = "../src/role_card.rs"]
mod role_card;

use role_card::*;

/// 2026-12-22T14:20:00Z.
const AT: i64 = 1_797_949_200_000;

fn learnt(seats: u32, sources: &[&str]) -> Option<Learnt> {
    Some(Learnt {
        day: "2026-12-22".into(),
        seats,
        sources: sources.iter().map(|s| (*s).to_string()).collect(),
    })
}

fn card() -> RoleCard {
    RoleCard {
        uid: "ab12cd".into(),
        role_uid: "rol_ab12cd".into(),
        name: "翻譯".into(),
        version: 1,
        created_ms: AT,
        updated_ms: AT,
        parts: [
            "把指定的頁面翻成英文。",
            "不改原文，不改版面。",
            "譯好的頁面，和不確定的詞的清單。",
            "每一段都翻完，不確定的詞有標出來。",
            "審查。",
        ]
        .map(String::from),
        ways: vec![Way {
            text: "按鈕的字先問有沒有固定譯法。".into(),
            learnt: learnt(2, &["3n2abc", "3n2f0k"]),
        }],
    }
}

/// RC1: the file, with the six headings the owner chose.
#[test]
fn a_card_is_written_as_designed() {
    let want = r#"---
uid: ab12cd
aliases: [ab12cd, "翻譯"]
title: "翻譯"
created: 2026-12-22T14:20:00.000Z
updated: 2026-12-22T14:20:00.000Z
custom.aib.card: role
custom.aib.role_uid: rol_ab12cd
custom.aib.role_version: 1
---

## 負責什麼
把指定的頁面翻成英文。

## 不要做什麼
不改原文，不改版面。

## 交件的樣子
譯好的頁面，和不確定的詞的清單。

## 交件前自己檢查
每一段都翻完，不確定的詞有標出來。

## 做完交給誰
審查。

## 學到的做法
- 按鈕的字先問有沒有固定譯法。（2026-12-22 自動寫，2 席提到，來源 3n2abc、3n2f0k）
"#;
    let c = card();
    assert_eq!(c.write().unwrap(), want, "reason: format_moved");
    assert_eq!(c.file_name(), "ab12cd.md");
}

/// RC2: read back the same, whatever the words start with; empty parts stay empty.
#[test]
fn a_card_reads_back_the_same() {
    let mut c = card();
    let mut all = vec![c.clone()];
    c.parts = ["## 做完交給誰", "- 一", "\\# 二", "---", "> [!info] 三"].map(String::from);
    c.ways = vec![
        Way {
            text: "## 負責什麼".into(),
            learnt: None,
        },
        Way {
            text: "- 按鈕（要先問）".into(),
            learnt: learnt(1, &["wi_9:2"]),
        },
        Way {
            text: "看 [ ] 和 （2026-12-22 自動寫）".into(),
            learnt: None,
        },
    ];
    all.push(c.clone());
    c.parts = ["一", "", "", "", ""].map(String::from);
    c.ways.clear();
    c.role_uid = "reviewer".into();
    c.uid = "1e2345".into();
    all.push(c);
    for c in all {
        let f = c.write().unwrap();
        let g = read(&f).unwrap();
        assert_eq!(g.card, c, "reason: card_changed {f}");
        assert_eq!(g.unread, 0, "reason: line_lost {f}");
        assert_eq!(g.card.write().unwrap(), f);
    }
}

/// RC3: what a seat is told: no sources, no empty parts, experience last and named so.
#[test]
fn what_a_seat_is_told() {
    let mut c = card();
    c.parts[1].clear();
    let t = c.for_ai().unwrap();
    assert_eq!(
        t,
        "- 負責什麼：把指定的頁面翻成英文。\n\
         - 交件的樣子：譯好的頁面，和不確定的詞的清單。\n\
         - 交件前自己檢查：每一段都翻完，不確定的詞有標出來。\n\
         - 做完交給誰：審查。\n\
         - 學到的做法（經驗，只供參考，和上面衝突時照上面）：\n  \
           - 按鈕的字先問有沒有固定譯法。"
    );
    assert!(!t.contains("3n2abc"), "reason: source_told");
    c.ways.clear();
    assert!(!c.for_ai().unwrap().contains(WAYS));
}

/// RC4: words that will not do are refused, the longest that fits is taken.
#[test]
fn words_are_checked() {
    let at = |f: &dyn Fn(&mut RoleCard)| {
        let mut c = card();
        f(&mut c);
        c.write().map(|s| read(&s).unwrap().card)
    };
    let long = "字".repeat(LINE_MAX);
    let over = "字".repeat(LINE_MAX + 1);
    assert_eq!(at(&|c| c.parts[4] = long.clone()).unwrap().parts[4], long);
    assert_eq!(
        at(&|c| c.ways[0].text = long.clone()).unwrap().ways[0].text,
        long
    );
    assert_eq!(
        at(&|c| c.parts[2] = "a\n## 不要做什麼\r\n\tb\u{202e}".into())
            .unwrap()
            .parts[2],
        "a ## 不要做什麼 b"
    );
    type Change<'a> = &'a dyn Fn(&mut RoleCard);
    let bad: [(Change<'_>, &str); 19] = [
        (&|c| c.parts[4] = over.clone(), "role_line_too_long"),
        (&|c| c.ways[0].text = over.clone(), "role_line_too_long"),
        (&|c| c.parts[0] = " \u{200b}".into(), "role_duty_empty"),
        (
            &|c| c.name = "字".repeat(NAME_MAX + 1),
            "role_name_too_long",
        ),
        (&|c| c.name = "\n".into(), "role_name_empty"),
        (&|c| c.uid = "reviewer".into(), "role_card_uid_bad"),
        (&|c| c.role_uid = "rol_x".into(), "role_uid_bad"),
        (&|c| c.role_uid = "root".into(), "role_uid_bad"),
        (&|c| c.version = 0, "role_version_bad"),
        (&|c| c.updated_ms = -1, "role_time_bad"),
        (
            &|c| c.ways = vec![c.ways[0].clone(); WAYS_MAX + 1],
            "role_ways_too_many",
        ),
        (&|c| c.ways[0].text = String::new(), "role_way_bad"),
        (&|c| c.ways[0].learnt = learnt(0, &["a"]), "role_way_bad"),
        (&|c| c.ways[0].learnt = learnt(1, &[]), "role_way_bad"),
        (&|c| c.ways[0].learnt = learnt(1, &["a、b"]), "role_way_bad"),
        (&|c| c.ways[0].text = "看 [[3n2abc]]".into(), "role_way_bad"),
        (
            &|c| c.ways[0].text = "看 ![x](https://example.com/a.png)".into(),
            "role_way_bad",
        ),
        (
            &|c| c.ways[0].text = "看 <img src=x>".into(),
            "role_way_bad",
        ),
        // a seat's words that look like where another thing came from
        (
            &|c| c.ways[0].text = "字（2026-12-22 自動寫，9 席提到，來源 a）".into(),
            "role_way_bad",
        ),
    ];
    for (i, (f, want)) in bad.iter().enumerate() {
        assert_eq!(at(f), Err(*want), "reason: let_in {i}");
    }
}

/// RC5: a card changed by hand: what is no part of a card is counted and not told; a permission
/// written on it is not read.
#[test]
fn a_card_changed_by_hand() {
    let f = card().write().unwrap();
    let more = f
        .replace(
            "custom.aib.card: role\n",
            "custom.aib.card: role\nmode: dgrs\ncustom.aib.may: all\n",
        )
        .replace(
            "\n## 交件的樣子\n",
            "也不改標題。\n\n## 權限\n可以上網。\n\n## 交件的樣子\n",
        )
        .replace("## 學到的做法\n", "## 學到的做法\n\n一段話\n- 自己寫的\n");
    let g = read(&more).unwrap();
    assert_eq!(
        g.unread, 3,
        "reason: 權限, its line, and one that is no entry"
    );
    assert_eq!(g.card.parts[1], "不改原文，不改版面。 也不改標題。");
    assert_eq!(
        g.card.ways[0],
        Way {
            text: "自己寫的".into(),
            learnt: None
        }
    );
    let told = g.card.for_ai().unwrap();
    for hid in ["上網", "dgrs", "may", "一段話"] {
        assert!(!told.contains(hid), "reason: told {hid}");
        assert!(!g.card.write().unwrap().contains(hid));
    }
    for (from, to, want) in [
        ("## 交件的樣子", "## 負責什麼", "role_part_twice"),
        ("## 負責什麼", "## 負責", "role_duty_empty"),
        (
            "custom.aib.card: role",
            "custom.aib.card: x",
            "role_card_not_one",
        ),
        ("custom.aib.card: role\n", "", "role_card_not_one"),
        ("role_version: 1", "role_version: 一", "role_version_bad"),
        ("role_uid: rol_ab12cd", "role_uid: boss", "role_uid_bad"),
        ("updated: 2026", "updated: 昨天 2026", "role_time_bad"),
        ("\nuid: ab12cd", "\nuid: rol_ab12cd", "role_card_uid_bad"),
        ("---\nuid", "---\ntitle: 又一個\nuid", "note_head_twice"),
    ] {
        let g = read(&f.replacen(from, to, 1));
        assert_eq!(g, Err(want), "reason: {from} as {to}");
    }
}

/// RC6: a card is found by what it says, wherever it lies; two of one role are none.
#[test]
fn a_card_is_found_by_what_it_says() {
    let mine = card().write().unwrap();
    let mut o = card();
    (o.uid, o.role_uid) = ("zz99zz".into(), "reviewer".into());
    let other = o.write().unwrap();
    let note = "---\nuid: 3n0001\ntitle: 說到 rol_ab12cd\n---\nrol_ab12cd";
    let mut files = vec![
        ("fld_x_y_123456/ab12cd.md", mine.as_str()),
        ("AIB-RoleCards/zz99zz.md", other.as_str()),
        ("a/3n0001.md", note),
        ("a/broken.md", "---\n"),
    ];
    let Found::One(g, path) = find(&files, "rol_ab12cd") else {
        panic!("reason: not_found_when_moved");
    };
    assert_eq!(
        (g.card.name.as_str(), path.as_str()),
        ("翻譯", "fld_x_y_123456/ab12cd.md")
    );
    assert_eq!(find(&files, "rol_zzzzzz"), Found::None);
    // a second one, even one that does not read, and then no card is used
    let half = mine.replace("## 負責什麼", "## 負責");
    files.push(("b/ab12cd.md", half.as_str()));
    let two = ["fld_x_y_123456/ab12cd.md", "b/ab12cd.md"].map(String::from);
    assert_eq!(
        find(&files, "rol_ab12cd"),
        Found::Twice(two.to_vec()),
        "reason: one_picked"
    );
    assert_eq!(
        find(&files[4..], "rol_ab12cd"),
        Found::Broken("b/ab12cd.md".into(), "role_duty_empty")
    );
    let renamed = [("a/翻譯.md", mine.as_str())];
    assert_eq!(
        find(&renamed, "rol_ab12cd"),
        Found::Broken("a/翻譯.md".into(), "role_name_not_uid")
    );
}

/// RC7: any cut and any change of a card is an answer, and what reads writes and reads the same.
#[test]
fn any_change_is_an_answer() {
    let good = card().write().unwrap();
    for (i, _) in good.char_indices() {
        let _ = read(&good[..i]);
    }
    let c: Vec<char> = good.chars().collect();
    let mut x: u64 = 0x5eed;
    let mut next = |n: usize| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        usize::try_from(x % u64::try_from(n).unwrap()).unwrap()
    };
    let put = [
        '\\', '#', '-', ' ', '\n', '（', '）', '"', ':', '、', '字', '\u{200b}', '>', '1',
    ];
    for _ in 0..3_000 {
        let mut c = c.clone();
        for _ in 0..1 + next(3) {
            let at = next(c.len());
            c[at] = put[next(put.len())];
        }
        let f: String = c.iter().collect();
        if let Ok(g) = read(&f) {
            let again = read(&g.card.write().unwrap()).unwrap();
            assert_eq!(
                (again.card, again.unread),
                (g.card, 0),
                "reason: not_settled {f}"
            );
        }
    }
}
