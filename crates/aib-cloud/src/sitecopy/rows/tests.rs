// SPDX-License-Identifier: Apache-2.0
//! The rows `read.php` writes, read strictly: every shape it writes reads, every other stops.

use super::super::attach::{att_files, Meta};
use super::super::list::{parse, tests::small};
use super::*;
use alloc::string::ToString;
use alloc::vec;
use serde_json::json;

fn list() -> List {
    parse(&small().to_string()).unwrap()
}

fn b(s: &str) -> String {
    String::from_utf8(b64::encode(s.as_bytes())).unwrap()
}

fn row(t: &str, r: Value) -> Value {
    json!({"t": t, "r": r})
}

fn meta(key: &str, v: Value) -> Value {
    json!({"t": "postmeta", "r": {"meta_id": b("7"), "post_id": b("3"), "meta_key": b(key),
        "meta_value": b("x")}, "v": v})
}

fn out(lines: &[Value]) -> Vec<u8> {
    let mut o = Vec::new();
    for l in lines {
        o.extend_from_slice(l.to_string().as_bytes());
        o.push(b'\n');
    }
    o
}

/// A whole answer: a post, its attachment's two rows, an option, a shape, the list's own table.
fn whole() -> Vec<Value> {
    vec![
        row(
            "shape",
            json!({"name": b("fluentform_forms"), "sql": b("CREATE TABLE x")}),
        ),
        row(
            "posts",
            json!({"ID": b("3"), "post_title": b("Hi"), "post_parent": b("0")}),
        ),
        meta("_wp_attached_file", json!({"s": b("2026/12/a.png")})),
        meta(
            "_wp_attachment_metadata",
            json!({"a": [[{"k": b("file")}, {"s": b("2026/12/b.png")}]]}),
        ),
        row(
            "options",
            json!({"option_name": b("blogname"), "option_value": b("Shop"), "autoload": b("yes")}),
        ),
        row("fluentform_forms", json!({"id": b("1"), "title": null})),
        json!({"end": {"shape": 1, "posts": 1, "postmeta": 2, "options": 1, "fluentform_forms": 1},
            "left": [b("option secret_thing"), b("postmeta _edit_lock"), b("option secret_thing")]}),
    ]
}

#[test]
fn a_whole_answer_reads_each_table_as_its_lines() {
    let o = out(&whole());
    let r = read(&o, &list()).unwrap();
    let n: Vec<(&str, usize)> = r.lines.iter().map(|(k, v)| (k.as_str(), v.len())).collect();
    assert_eq!(
        n,
        [
            ("fluentform_forms", 1),
            ("options", 1),
            ("postmeta", 2),
            ("posts", 1),
            ("shape", 1)
        ],
        "reason: rows_by_table"
    );
    // the lines are the bytes PHP wrote, in its order: what the host hashes and later writes
    let first = whole()[2].to_string();
    assert_eq!(
        r.lines["postmeta"][0],
        first.as_bytes(),
        "reason: rows_lines_as_written"
    );
    assert_eq!(r.meta.len(), 2);
    // two places came to one shown name, another to its own
    assert_eq!(
        r.left
            .iter()
            .map(|(k, v)| (k.as_str(), *v))
            .collect::<Vec<_>>(),
        [("option secret_thing", 2), ("postmeta _edit_lock", 1)],
        "reason: rows_left_counted"
    );
    // nothing of a value in what may be printed
    let shown = alloc::format!("{r:?} {:?}", r.meta[0]);
    assert!(
        !shown.contains("png") && !shown.contains("Shop"),
        "reason: rows_debug_no_value"
    );
}

#[test]
fn the_places_are_each_columns_values_opened() {
    let mut w = whole();
    w.insert(
        2,
        row(
            "posts",
            json!({"ID": b("4"), "post_title": b("Two"), "post_parent": null}),
        ),
    );
    w[7]["end"]["posts"] = json!(2);
    let o = out(&w);
    let r = read(&o, &list()).unwrap();
    let p = r.places().unwrap();
    let names: Vec<&str> = p.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(
        names,
        [
            "fluentform_forms.id",
            "options.autoload",
            "options.option_name",
            "options.option_value",
            "postmeta.meta_id",
            "postmeta.meta_key",
            "postmeta.meta_value",
            "postmeta.post_id",
            "posts.ID",
            "posts.post_parent",
            "posts.post_title",
            "shape.name",
            "shape.sql",
        ],
        "reason: places_by_table_column"
    );
    let title = &p.iter().find(|(k, _)| k == "posts.post_title").unwrap().1;
    // opened from base64, one row's value a line; a null is no value
    assert_eq!(title.expose(), b"Hi\nTwo", "reason: places_opened_joined");
    let parent = &p.iter().find(|(k, _)| k == "posts.post_parent").unwrap().1;
    assert_eq!(parent.expose(), b"0", "reason: places_null_skipped");
}

#[test]
fn the_attachments_rows_give_their_files() {
    let o = out(&whole());
    let r = read(&o, &list()).unwrap();
    let m: Vec<Meta<'_>> = r
        .meta
        .iter()
        .map(|x| Meta {
            table: x.table,
            key: x.key.expose(),
            value: &x.value,
        })
        .collect();
    let a = att_files(&m).unwrap();
    assert!(
        a.contains(b"uploads/2026/12/a.png"),
        "reason: rows_attached_file"
    );
    assert!(
        a.contains(b"uploads/2026/12/b.png"),
        "reason: rows_attachment_metadata"
    );
    assert_eq!(a.len(), 2);
}

#[test]
fn a_count_that_does_not_add_up_stops() {
    for (what, end) in [
        (
            "one less",
            json!({"shape": 1, "posts": 1, "postmeta": 1, "options": 1, "fluentform_forms": 1}),
        ),
        (
            "one more",
            json!({"shape": 1, "posts": 1, "postmeta": 3, "options": 1, "fluentform_forms": 1}),
        ),
        (
            "a table missing",
            json!({"shape": 1, "posts": 1, "postmeta": 2, "options": 1}),
        ),
        (
            "a table more",
            json!({"shape": 1, "posts": 1, "postmeta": 2, "options": 1, "fluentform_forms": 1, "terms": 0}),
        ),
    ] {
        let mut w = whole();
        w[6]["end"] = end;
        assert_eq!(
            read(&out(&w), &list())
                .err()
                .unwrap_or("read_where_it_must_stop"),
            "rows_not_read_whole",
            "{what}"
        );
    }
    // and the same counts read (the other side of the rule)
    assert!(
        read(&out(&whole()), &list()).is_ok(),
        "reason: rows_counts_hold"
    );
}

#[test]
fn an_answer_not_whole_stops() {
    let w = whole();
    // no last line
    assert_eq!(
        read(&out(&w[..6]), &list())
            .err()
            .unwrap_or("read_where_it_must_stop"),
        "rows_not_read_whole"
    );
    // cut inside its last line
    let mut o = out(&w);
    o.truncate(o.len() - 5);
    assert!(read(&o, &list()).is_err(), "reason: rows_cut");
    // no end of line at the end
    let mut o = out(&w);
    o.pop();
    assert_eq!(
        read(&o, &list()).err().unwrap_or("read_where_it_must_stop"),
        "rows_not_read_whole"
    );
    // a line after the last
    let mut w2 = w.clone();
    w2.push(row("posts", json!({"ID": b("4")})));
    assert_eq!(
        read(&out(&w2), &list())
            .err()
            .unwrap_or("read_where_it_must_stop"),
        BAD,
        "reason: rows_after_end"
    );
    // an empty line, a PHP word (STOP …), a mu-plugin's line (afb95 s2 C5): never passed over
    for extra in [
        &b""[..],
        &b"STOP no database"[..],
        &b"<!-- cache -->"[..],
        &b"ok"[..],
    ] {
        let mut o = out(&w[..1]);
        o.extend_from_slice(extra);
        o.push(b'\n');
        o.extend_from_slice(&out(&w[1..]));
        assert_eq!(
            read(&o, &list()).err().unwrap_or("read_where_it_must_stop"),
            BAD,
            "{extra:?}"
        );
    }
}

#[test]
fn a_table_not_on_the_list_stops() {
    let mut w = whole();
    w[5] = row("users", json!({"ID": b("1")}));
    w[6]["end"] = json!({"shape": 1, "posts": 1, "postmeta": 2, "options": 1, "users": 1});
    assert_eq!(
        read(&out(&w), &list())
            .err()
            .unwrap_or("read_where_it_must_stop"),
        "rows_table_not_on_the_list",
        "reason: table_not_on_list"
    );
    // a table only its shape goes of
    w[5] = row("fluentform_form_meta", json!({"id": b("1")}));
    w[6]["end"] =
        json!({"shape": 1, "posts": 1, "postmeta": 2, "options": 1, "fluentform_form_meta": 1});
    assert_eq!(
        read(&out(&w), &list())
            .err()
            .unwrap_or("read_where_it_must_stop"),
        "rows_table_not_on_the_list"
    );
}

#[test]
fn a_row_of_another_shape_stops() {
    let bad: Vec<(&str, Value)> = vec![
        ("no r", json!({"t": "posts"})),
        ("r not an object", json!({"t": "posts", "r": [b("1")]})),
        ("r empty", json!({"t": "posts", "r": {}})),
        (
            "a value not base64",
            json!({"t": "posts", "r": {"ID": "**"}}),
        ),
        ("a value a number", json!({"t": "posts", "r": {"ID": 3}})),
        (
            "a column of odd letters",
            json!({"t": "posts", "r": {"ID;": b("3")}}),
        ),
        (
            "a member more",
            json!({"t": "posts", "r": {"ID": b("3")}, "x": 1}),
        ),
        (
            "v on a table without",
            json!({"t": "posts", "r": {"ID": b("3")}, "v": {"s": b("x")}}),
        ),
        (
            "postmeta without v",
            json!({"t": "postmeta", "r": {"meta_key": b("k")}}),
        ),
        (
            "postmeta without meta_key",
            json!({"t": "postmeta", "r": {"meta_id": b("1")}, "v": {"s": b("x")}}),
        ),
        (
            "v not a tree",
            json!({"t": "postmeta", "r": {"meta_key": b("k")}, "v": {"q": 1}}),
        ),
        (
            "shape of three",
            json!({"t": "shape", "r": {"name": b("a"), "sql": b("b"), "x": b("c")}}),
        ),
        (
            "shape without sql",
            json!({"t": "shape", "r": {"name": b("a"), "id": b("b")}}),
        ),
        ("t not a text", json!({"t": 1, "r": {"ID": b("3")}})),
    ];
    // the row is judged where it stands, before any count: a row let through would stop only
    // later, at the end line, with another word
    for (what, line) in bad {
        let mut w = whole();
        w[1] = line;
        let want = if what == "v not a tree" {
            "tree_does_not_read"
        } else {
            "rows_do_not_read"
        };
        assert_eq!(
            read(&out(&w), &list()).err(),
            Some(want),
            "reason: row_shape {what}"
        );
    }
    // and the same places with a row of the right shape read
    let mut w = whole();
    w[1] = row(
        "posts",
        json!({"ID": b("3"), "post_title": b("Hi"), "post_parent": b("0")}),
    );
    assert!(read(&out(&w), &list()).is_ok(), "reason: row_shape_good");
}

#[test]
fn a_left_name_is_shown_only_as_a_name_may_be() {
    let mut w = whole();
    w[6]["left"] = json!([b("option sk_live_ABCDEFGH12345678xyz"), b("option a\nb")]);
    let o = out(&w);
    let r = read(&o, &list()).unwrap();
    let names: Vec<&str> = r.left.keys().map(String::as_str).collect();
    assert_eq!(names, ["<odd>", "option <long>"], "reason: rows_left_shown");
    w[6]["left"] = json!(["**"]);
    assert_eq!(
        read(&out(&w), &list())
            .err()
            .unwrap_or("read_where_it_must_stop"),
        BAD
    );
    w[6]["left"] = json!({});
    assert_eq!(
        read(&out(&w), &list())
            .err()
            .unwrap_or("read_where_it_must_stop"),
        BAD
    );
}
