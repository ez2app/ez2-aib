#![allow(clippy::unwrap_used)] // test code: a panic is the failure report

//! The six roles in the program (`role_builtin`), in four languages, and what a seat is told of
//! its role. Taken in by path, as in `note_fmt.rs`: not wired yet.

#[allow(dead_code)]
#[path = "../src/note_fmt.rs"]
mod note_fmt;
#[allow(dead_code)]
#[path = "../src/note_fmt_body.rs"]
mod note_fmt_body;
#[allow(dead_code)]
#[path = "../src/note_fmt_read.rs"]
mod note_fmt_read;
#[path = "../src/role_builtin.rs"]
mod role_builtin;
#[allow(dead_code)]
#[path = "../src/role_card.rs"]
mod role_card;

use role_builtin::*;
use role_card::*;

fn card(role_uid: &str) -> RoleCard {
    RoleCard {
        uid: "ab12cd".into(),
        role_uid: role_uid.into(),
        name: "翻譯".into(),
        version: 1,
        created_ms: 0,
        updated_ms: 0,
        parts: ["把頁面翻成英文。", "", "譯好的頁面。", "", "審查。"].map(String::from),
        ways: vec![
            Way {
                text: "先問有沒有固定譯法。".into(),
                learnt: Some(Learnt {
                    day: "2026-12-22".into(),
                    seats: 2,
                    sources: vec!["3n2abc".into()],
                }),
            },
            Way {
                text: "自己寫的。".into(),
                learnt: None,
            },
        ],
    }
}

/// RB1: the roles and the languages are those the program already has.
#[test]
fn the_roles_and_languages_are_the_programs() {
    let registry = include_str!("../src/registry.rs");
    let from = registry.find("pub const BUILTIN_ROLES").unwrap();
    let list = &registry[from..from + registry[from..].find("];").unwrap()];
    for uid in BUILTIN {
        let row = format!("(\"{uid}\", \"{}\",", name(uid, "zh-TW").unwrap());
        assert!(list.contains(&row), "reason: not_the_registrys {row}");
    }
    assert_eq!(list.matches("(\"").count(), BUILTIN.len());
    let langs = format!("pub const LANGS: [&str; 4] = {LANGS:?};");
    assert!(include_str!("../src/dev_flow_rulebook.rs").contains(&langs));
}

/// RB2: every word is there in every language, in that language, and would do on a card.
#[test]
fn every_word_in_every_language() {
    let kana = |s: &str| s.chars().any(|c| ('\u{3040}'..='\u{30ff}').contains(&c));
    let hangul = |s: &str| s.chars().any(|c| ('\u{ac00}'..='\u{d7a3}').contains(&c));
    let check = |s: &str, l: usize| {
        let ok = match l {
            1 => s.is_ascii(),
            2 => !hangul(s),
            3 => hangul(s) && !kana(s),
            _ => !kana(s) && !hangul(s) && !s.is_ascii(),
        };
        assert!(ok && !s.trim().is_empty(), "reason: wrong_language {l} {s}");
        assert_eq!(
            clean_line(s, LINE_MAX).as_deref(),
            Ok(s),
            "reason: not_a_line {s}"
        );
    };
    for (l, lang) in LANGS.iter().enumerate() {
        for h in HEADS.iter() {
            check(h[l], l);
        }
        for uid in BUILTIN {
            let n = name(uid, lang).unwrap();
            check(n, l);
            assert!(n.chars().count() <= NAME_MAX);
            let p = parts(uid, lang).unwrap();
            for part in p {
                check(part, l);
                assert!(l != 2 || kana(part), "reason: not_japanese {part}");
            }
            // written as a card for the owner to read, it reads back
            let mut c = card(uid);
            c.name = n.into();
            c.parts = p.map(String::from);
            assert_eq!(read(&c.write().unwrap()).unwrap().card, c);
        }
    }
    assert_eq!(name("author", "fr"), Some("作者"));
    assert_eq!(
        (name("rol_ab12cd", "en"), parts("root", "en")),
        (None, None)
    );
}

/// RB3: what a seat is told, word for word.
#[test]
fn what_a_seat_is_told() {
    assert_eq!(
        told("author", None, "zh-TW").unwrap(),
        "- 負責什麼：把這一項做出來。看不懂的地方先問再做。\n\
         - 不要做什麼：不審自己的東西，不順手改別項，不自己換上。\n\
         - 交件的樣子：成品，加上改了什麼、為什麼、怎麼確認過。\n\
         - 交件前自己檢查：要求的每一點都做了，自己照著用過一次；沒確認的有寫出來。\n\
         - 做完交給誰：審查。沒有審查，就交給主人。"
    );
    // a role of the owner's: empty parts are left out, sources are not told
    assert_eq!(
        told("rol_ab12cd", Some(&card("rol_ab12cd")), "zh-TW").unwrap(),
        "- 負責什麼：把頁面翻成英文。\n\
         - 交件的樣子：譯好的頁面。\n\
         - 做完交給誰：審查。\n\
         - 學到的做法（經驗，只供參考，和上面衝突時照上面）：\n  \
           - 先問有沒有固定譯法。\n  \
           - 自己寫的。"
    );
    let en = told("rol_ab12cd", Some(&card("rol_ab12cd")), "en").unwrap();
    assert!(en.starts_with("- What to do: 把頁面翻成英文。\n- What to hand in: "));
    assert!(en.contains("\n- What was learnt (experience, for reference;"));
}

/// RB4: the parts of a role in the program are the program's, whatever its card says; only what
/// was learnt comes from the card.
#[test]
fn a_card_does_not_change_a_role_in_the_program() {
    let t = told("reviewer", Some(&card("reviewer")), "zh-TW").unwrap();
    let bare = told("reviewer", None, "zh-TW").unwrap();
    assert!(t.starts_with(&bare), "reason: parts_from_the_card {t}");
    assert!(!t.contains("翻成英文"));
    assert!(t.contains("  - 先問有沒有固定譯法。"));
    // another role's card, one that will not do, and a role with no card
    assert_eq!(told("reviewer", Some(&card("author")), "zh-TW"), None);
    let mut bad = card("rol_ab12cd");
    bad.parts[0].clear();
    assert_eq!(told("rol_ab12cd", Some(&bad), "zh-TW"), None);
    assert_eq!(told("rol_ab12cd", None, "zh-TW"), None);
}
