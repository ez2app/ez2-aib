// SPDX-License-Identifier: Apache-2.0
use super::*;
use alloc::format;
use alloc::string::ToString;
use alloc::vec;

fn sha(c: char) -> Sha {
    Sha::new(&c.to_string().repeat(64)).unwrap()
}

pub(crate) fn sample() -> Plan {
    let mut main = BTreeMap::new();
    main.insert(
        "options".to_string(),
        Part {
            n: 412,
            sha256: sha('a'),
        },
    );
    main.insert(
        "posts".to_string(),
        Part {
            n: 37,
            sha256: sha('b'),
        },
    );
    let mut test_sum = BTreeMap::new();
    test_sum.insert(
        "wp_options".to_string(),
        Part {
            n: 120,
            sha256: sha('c'),
        },
    );
    let mut left = BTreeMap::new();
    left.insert("uploads 2026: not of a page that goes".to_string(), 3);
    left.insert(
        "plugins good: hidden, log, archive or key files".to_string(),
        2,
    );
    left.insert("uploads (top) .<odd>".to_string(), 1);
    Plan {
        test: "h9un548x".into(),
        main_code: "k2m7q4zt".into(),
        main_ct: 201,
        test_ct: 231,
        main_wp: "6.7.1".into(),
        test_wp: "6.7.1".into(),
        main_db: "10.11.6-MariaDB-0+deb12u1".into(),
        test_db: "10.11.6-MariaDB-0+deb12u1".into(),
        try_dump_bytes: 48_211,
        try_query: 1,
        program: "0.2.0-preview.20".into(),
        list_sha256: sha('d'),
        main,
        files: Part {
            n: 6,
            sha256: sha('e'),
        },
        files_bytes: 123_456,
        test_sum,
        left,
        exempt: vec!["option stackable_global_color_schemes #.key".to_string()],
        keys: 31,
        constants: 12,
        max_rows_bytes: MAX_ROWS_BYTES,
        max_tar_bytes: MAX_TAR_BYTES,
    }
}

#[test]
fn a_plan_reads_back_as_it_was_written() {
    let p = sample();
    let text = p.to_json();
    assert_eq!(parse(&text), Ok(p.clone()));
    // the same plan made twice is the same text (aeb5c r2 L1), its members in one order
    assert_eq!(sample().to_json(), text);
    let v: Value = serde_json::from_str(&text).unwrap();
    let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys, sorted);
}

/// afb95 r2 N1: one sha256 per table and one for the archive, never one per row or value.
#[test]
fn the_plans_sha256s_are_one_a_table_and_one_for_the_files() {
    let p = sample();
    let v: Value = serde_json::from_str(&p.to_json()).unwrap();
    fn walk(v: &Value, at: &str, out: &mut Vec<String>) {
        match v {
            Value::String(s) if s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()) => {
                out.push(at.to_string())
            }
            Value::Object(o) => o
                .iter()
                .for_each(|(k, x)| walk(x, &format!("{at}.{k}"), out)),
            Value::Array(a) => a.iter().for_each(|x| walk(x, &format!("{at}.#"), out)),
            _ => {}
        }
    }
    let mut at = Vec::new();
    walk(&v, "", &mut at);
    assert_eq!(
        at,
        [
            ".files.sha256",
            ".list_sha256",
            ".main.options.sha256",
            ".main.posts.sha256",
            ".test_sum.wp_options.sha256"
        ]
    );
    assert_eq!(p.sha256s(), at.len() as u64);
    assert_eq!(v["sha256s"], 5);
    // a part with more in it (a row's sha256, its rows) does not read
    let mut bad: Value = v.clone();
    bad["main"]["posts"]["rows"] = serde_json::json!([sha('f').as_str()]);
    assert_eq!(parse(&bad.to_string()), Err("plan_does_not_read"));
    let mut bad: Value = v.clone();
    bad["files"]["each"] = serde_json::json!({"a.php": sha('f').as_str()});
    assert_eq!(parse(&bad.to_string()), Err("plan_does_not_read"));
}

#[test]
fn a_plan_that_is_not_word_for_word_one_does_not_read() {
    let text = sample().to_json();
    let v: Value = serde_json::from_str(&text).unwrap();
    type Change = fn(&mut Value);
    let cases: [(Change, &str); 19] = [
        (|v| v["try_query"] = 0.into(), "SELECT 1 read 0"),
        (
            |v| v["try_dump_bytes"] = 0.into(),
            "a trial export of nothing",
        ),
        (
            |v| v["main_code"] = "k2m7q4z/".into(),
            "a main code outside its letters",
        ),
        (|v| v["main_ct"] = 99.into(), "a CT below 100"),
        (|v| v["test_ct"] = "231".into(), "a CT as a text"),
        (
            |v| v["main_wp"] = "6.7 beta".into(),
            "a WordPress version outside its letters",
        ),
        (|v| v["test_db"] = "".into(), "a database version empty"),
        (|v| v["more"] = Value::Null, "a member not known"),
        (
            |v| {
                v.as_object_mut().unwrap().remove("keys");
            },
            "a member missing",
        ),
        (
            |v| v["format"] = "ez2-stage-copy-plan-2".into(),
            "another format",
        ),
        (
            |v| v["list_sha256"] = "A".repeat(64).into(),
            "a sha256 in capitals",
        ),
        (
            |v| v["files"]["sha256"] = "a".repeat(63).into(),
            "a sha256 short",
        ),
        (
            |v| v["test"] = "H9UN548X".into(),
            "a code outside its letters",
        ),
        (
            |v| v["program"] = "0.2 \"x\"".into(),
            "a program outside its letters",
        ),
        (
            |v| v["left"]["uploads a=b"] = 1.into(),
            "a LEFT name outside its letters",
        ),
        (
            |v| v["exempt"][0] = "option x secret'value".into(),
            "an EXEMPT place outside its letters",
        ),
        (
            |v| v["main"]["wp-posts"] = v["main"]["posts"].clone(),
            "a table outside its letters",
        ),
        (|v| v["sha256s"] = 4.into(), "the count of sha256s wrong"),
        (|v| v["keys"] = (-1).into(), "a count below 0"),
    ];
    for (change, what) in cases {
        let mut x = v.clone();
        change(&mut x);
        assert_eq!(parse(&x.to_string()), Err("plan_does_not_read"), "{what}");
    }
    // the same plan with spaces in it is not the plan
    let spaced = serde_json::to_string_pretty(&v).unwrap();
    assert_eq!(parse(&spaced), Err("plan_does_not_read"));
    assert_eq!(parse("{"), Err("plan_does_not_read"));
}

#[test]
fn apply_goes_on_only_with_the_same_plan() {
    let p = sample();
    assert_eq!(same(&p, &sample()), Ok(()));
    // a row changed, the counts the same (DESIGN r2 §3 main_changed_same_counts)
    let mut x = sample();
    x.main.get_mut("posts").unwrap().sha256 = sha('9');
    assert_eq!(same(&p, &x), Err("main_changed_same_counts"));
    let mut x = sample();
    x.files.sha256 = sha('9');
    assert_eq!(same(&p, &x), Err("main_changed_same_counts"));
    // a row more
    let mut x = sample();
    x.main.get_mut("posts").unwrap().n += 1;
    assert_eq!(same(&p, &x), Err("main_changed_after_plan"));
    let mut x = sample();
    x.left.insert("other debug.log".into(), 1);
    assert_eq!(same(&p, &x), Err("main_changed_after_plan"));
    // a key more (DESIGN r2 §3 key_added_after_plan)
    let mut x = sample();
    x.keys += 1;
    assert_eq!(same(&p, &x), Err("key_added_after_plan"));
    let mut x = sample();
    x.constants += 1;
    assert_eq!(same(&p, &x), Err("key_added_after_plan"));
    // the test site moved
    let mut x = sample();
    x.test_sum.get_mut("wp_options").unwrap().sha256 = sha('9');
    assert_eq!(same(&p, &x), Err("test_changed_after_plan"));
    let mut x = sample();
    x.try_dump_bytes += 1;
    assert_eq!(same(&p, &x), Err("test_changed_after_plan"));
    // another main site, CT or version (afb95 / aeb5c 1b: the main CT changed is exit 30)
    for change in [
        (|x: &mut Plan| x.main_ct = 202) as fn(&mut Plan),
        |x| x.test_ct = 232,
        |x| x.main_code = "k2m7q4zu".into(),
        |x| x.main_wp = "6.7.2".into(),
        |x| x.test_db = "10.11.7-MariaDB".into(),
    ] {
        let mut x = sample();
        change(&mut x);
        assert_eq!(same(&p, &x), Err("plan_not_this_one"));
    }
    // another program, list, site or limit
    for change in [
        (|x: &mut Plan| x.program = "0.2.0-preview.21".into()) as fn(&mut Plan),
        |x| x.list_sha256 = sha('9'),
        |x| x.test = "other1".into(),
        |x| x.max_tar_bytes += 1,
    ] {
        let mut x = sample();
        change(&mut x);
        assert_eq!(same(&p, &x), Err("plan_not_this_one"));
    }
}
