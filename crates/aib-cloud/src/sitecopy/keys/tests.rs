// SPDX-License-Identifier: Apache-2.0
//! COPY r7's tests6.py (the key exemption list, 13 cases), the knives-r7 cases that bit, and
//! read_keys / needles / hits, on lines written as the host's PHP writes them.

use super::*;
use crate::sitecopy::list::{self, tests::small};
use alloc::string::ToString;
use alloc::vec;
use serde_json::json;

fn b(s: &[u8]) -> String {
    String::from_utf8(b64::encode(s)).unwrap()
}

/// A plain JSON value as the host's PHP hands it over once opened.
fn php_tree(v: &Value) -> Value {
    match v {
        Value::String(s) => json!({"s": b(s.as_bytes())}),
        Value::Array(a) => {
            json!({"a": a.iter().enumerate().map(|(i, x)| json!([{"i": i}, php_tree(x)])).collect::<Vec<_>>()})
        }
        Value::Object(o) => json!({"a": o.iter().map(|(k, x)| {
            let key = if !k.is_empty() && k.bytes().all(|c| c.is_ascii_digit()) { json!({"i": 0}) } else { json!({"k": b(k.as_bytes())}) };
            json!([key, php_tree(x)])
        }).collect::<Vec<_>>()}),
        _ => json!({"x": null}),
    }
}

const BASE_KEY: &str = "SECRETkey-abcdef12";

struct Lines {
    constants: Vec<String>,
    rows: Vec<String>,
    users: Vec<String>,
}

impl Lines {
    fn new() -> Self {
        Lines {
            constants: vec![
                json!({"constant": b(b"AUTH_KEY"), "s": b(BASE_KEY.as_bytes())}).to_string(),
            ],
            rows: Vec::new(),
            users: Vec::new(),
        }
    }

    /// A row whose value is stored as JSON (so PHP opened it) or as a plain text.
    fn row(mut self, kind: &str, name: &str, v: Value) -> Self {
        let line = match &v {
            Value::String(s) => {
                json!({"row": kind, "n": b(name.as_bytes()), "raw": b(s.as_bytes())})
            }
            _ => {
                json!({"row": kind, "n": b(name.as_bytes()), "raw": b(v.to_string().as_bytes()), "t": php_tree(&v)})
            }
        };
        self.rows.push(line.to_string());
        self
    }

    fn raw_row(mut self, line: Value) -> Self {
        self.rows.push(line.to_string());
        self
    }

    fn text(&self) -> String {
        let mut out = self.constants.clone();
        out.push(
            json!({"config": b(format!("define( 'AUTH_KEY', '{BASE_KEY}' );").as_bytes())})
                .to_string(),
        );
        out.extend(self.rows.iter().cloned());
        out.extend(self.users.iter().cloned());
        out.push(json!({"end": {"constants": self.constants.len(), "rows": self.rows.len(), "users": self.users.len()}}).to_string());
        out.join("\n") + "\n"
    }
}

fn the_list(mark: Value) -> List {
    let mut v = small();
    v["keys_at_least"] = json!(1);
    v["constants_at_least"] = json!(1);
    v["keys_not_from"] = mark;
    list::parse(&v.to_string()).unwrap()
}

fn mark() -> Value {
    json!([{"option": "stackable_global_color_schemes", "path": "#.key"}])
}

fn scheme() -> Value {
    json!([{"name": "Mine", "key": "scheme-1", "colorScheme": {"backgroundColor": {"desktop": "#ffffff"}}}, {"name": "Two", "key": "scheme-12"}])
}

/// The keys found in rows (not the base constant), by place.
fn row_keys(k: &Keys) -> Vec<(String, String)> {
    k.found
        .iter()
        .filter(|f| !f.at.starts_with("constant "))
        .map(|f| {
            (
                f.at.clone(),
                String::from_utf8(f.value.expose().to_vec()).unwrap(),
            )
        })
        .collect()
}

const S: &str = "option stackable_global_color_schemes";

#[test]
fn the_marked_place_scheme_values_are_not_keys() {
    let k = read(
        &Lines::new()
            .row("option", "stackable_global_color_schemes", scheme())
            .text(),
        &the_list(mark()),
    )
    .unwrap();
    assert_eq!(row_keys(&k), vec![]);
    assert_eq!(k.exempt, vec![format!("{S} #.key")]);
}

#[test]
fn each_one_passed_over_says_exempt_with_its_place_never_its_value() {
    let k = read(
        &Lines::new()
            .row("option", "stackable_global_color_schemes", scheme())
            .text(),
        &the_list(mark()),
    )
    .unwrap();
    assert!(
        k.exempt.iter().all(|e| !e.contains("scheme-")),
        "{:?}",
        k.exempt
    );
    assert!(!format!("{k:?}").contains("scheme-1"), "{k:?}");
}

#[test]
fn an_option_not_marked_the_same_shape_still_keys() {
    let k = read(
        &Lines::new().row("option", "other_schemes", scheme()).text(),
        &the_list(mark()),
    )
    .unwrap();
    let v: Vec<String> = row_keys(&k).into_iter().map(|x| x.1).collect();
    assert_eq!(v, vec!["scheme-1".to_string(), "scheme-12".to_string()]);
    assert!(k.exempt.is_empty());
}

#[test]
fn another_field_of_the_marked_option_with_a_value_like_it_still_a_key() {
    let v = json!([{"name": "Mine", "key": "scheme-1", "api_key": "scheme-7"}]);
    let k = read(
        &Lines::new()
            .row("option", "stackable_global_color_schemes", v)
            .text(),
        &the_list(mark()),
    )
    .unwrap();
    assert_eq!(row_keys(&k), vec![(S.to_string(), "scheme-7".to_string())]);
    assert_eq!(k.exempt.len(), 1);
}

#[test]
fn the_marked_option_another_path_still_a_key() {
    let k = read(
        &Lines::new()
            .row(
                "option",
                "stackable_global_color_schemes",
                json!({"key": "scheme-1"}),
            )
            .text(),
        &the_list(mark()),
    )
    .unwrap();
    assert_eq!(row_keys(&k), vec![(S.to_string(), "scheme-1".to_string())]);
    assert!(k.exempt.is_empty());
}

#[test]
fn under_the_marked_place_deeper_still_a_key() {
    let k = read(
        &Lines::new()
            .row(
                "option",
                "stackable_global_color_schemes",
                json!([{"key": {"key": "scheme-1"}}]),
            )
            .text(),
        &the_list(mark()),
    )
    .unwrap();
    assert_eq!(row_keys(&k), vec![(S.to_string(), "scheme-1".to_string())]);
    assert!(k.exempt.is_empty());
}

#[test]
fn a_stored_array_at_the_marked_place_is_walked_not_passed_over() {
    // PHP opened the stored text at #.key: it comes as an array, never as a plain text
    let inner = json!({"key": "sk-live-a8f3k2j9x7q1"});
    let raw = json!([{"key": "a:1:{s:3:\"key\";s:20:\"sk-live-a8f3k2j9x7q1\";}"}]).to_string();
    let t = json!({"a": [[{"i": 0}, {"a": [[{"k": b(b"key")}, php_tree(&inner)]]}]]});
    let line = json!({"row": "option", "n": b(b"stackable_global_color_schemes"), "raw": b(raw.as_bytes()), "t": t});
    let k = read(&Lines::new().raw_row(line).text(), &the_list(mark())).unwrap();
    assert_eq!(
        row_keys(&k),
        vec![(S.to_string(), "sk-live-a8f3k2j9x7q1".to_string())]
    );
    assert!(k.exempt.is_empty());
    // and one PHP could not open stays a stored-looking text: not passed over either
    let v = json!([{"key": "a:1:{s:3:\"key\";s:2:\"x\";}"}]);
    let k = read(
        &Lines::new()
            .row("option", "stackable_global_color_schemes", v)
            .text(),
        &the_list(mark()),
    )
    .unwrap();
    assert_eq!(row_keys(&k).len(), 1);
    assert!(k.exempt.is_empty());
}

#[test]
fn an_opened_text_at_the_marked_place_is_walked_not_passed_over() {
    // afb95 1a L1: PHP opened #0.key (`s:20:"sk-live-…";`) into a plain text; it comes marked
    // as opened and is a key, while #1.key, a text PHP left as it was, is passed over
    let opened = json!({"o": {"s": b(b"sk-live-a8f3k2j9x7q1")}});
    let t = json!({"a": [
        [{"i": 0}, {"a": [[{"k": b(b"key")}, opened]]}],
        [{"i": 1}, {"a": [[{"k": b(b"key")}, {"s": b(b"scheme-12")}]]}],
    ]});
    let raw = json!([{"key": "s:20:\"sk-live-a8f3k2j9x7q1\";"}, {"key": "scheme-12"}]).to_string();
    let line = json!({"row": "option", "n": b(b"stackable_global_color_schemes"), "raw": b(raw.as_bytes()), "t": t});
    let k = read(&Lines::new().raw_row(line).text(), &the_list(mark())).unwrap();
    assert_eq!(
        row_keys(&k),
        vec![(S.to_string(), "sk-live-a8f3k2j9x7q1".to_string())]
    );
    assert_eq!(k.exempt, vec![format!("{S} #.key")]);
}

#[test]
fn nothing_under_a_node_php_opened_is_passed_over() {
    // afb95 1c N1: PHP opened #0 from a stored text into an array; its key, a plain text at the
    // marked place, is walked all the same, while #1's (an array of the row itself) is passed over
    let opened = json!({"o": {"a": [[{"k": b(b"key")}, {"s": b(b"sk-live-a8f3k2j9x7q1")}]]}});
    let t = json!({"a": [
        [{"i": 0}, opened],
        [{"i": 1}, {"a": [[{"k": b(b"key")}, {"s": b(b"scheme-12")}]]}],
    ]});
    let raw = json!(["a:1:{s:3:\"key\";s:20:\"sk-live-a8f3k2j9x7q1\";}", {"key": "scheme-12"}])
        .to_string();
    let line = json!({"row": "option", "n": b(b"stackable_global_color_schemes"), "raw": b(raw.as_bytes()), "t": t});
    let k = read(&Lines::new().raw_row(line).text(), &the_list(mark())).unwrap();
    assert_eq!(
        row_keys(&k),
        vec![(S.to_string(), "sk-live-a8f3k2j9x7q1".to_string())]
    );
    assert_eq!(k.exempt, vec![format!("{S} #.key")]);
}

#[test]
fn a_json_looking_text_at_the_marked_place_is_walked_not_passed_over() {
    // afb95 1a N1: a text PHP did not open that starts like JSON is walked; the plain one beside
    // it is passed over
    let v = json!([{"key": "{\"key\":\"sk-live-a8f3k2j9x7q1\""}, {"key": "scheme-12"}]);
    let k = read(
        &Lines::new()
            .row("option", "stackable_global_color_schemes", v)
            .text(),
        &the_list(mark()),
    )
    .unwrap();
    assert_eq!(
        row_keys(&k),
        vec![(
            S.to_string(),
            "{\"key\":\"sk-live-a8f3k2j9x7q1\"".to_string()
        )]
    );
    assert_eq!(k.exempt, vec![format!("{S} #.key")]);
}

#[test]
fn the_value_is_not_let_through_found_elsewhere_it_is_a_key() {
    let l = Lines::new()
        .row("option", "stackable_global_color_schemes", scheme())
        .row("option", "x_license", json!("scheme-1"));
    let k = read(&l.text(), &the_list(mark())).unwrap();
    assert_eq!(
        row_keys(&k),
        vec![("option x_license".to_string(), "scheme-1".to_string())]
    );
    assert_eq!(k.exempt.len(), 1);
    // and the search then finds it in the marked option too
    let places = [("options.option_value", scheme().to_string())];
    let p: Vec<(&str, &[u8])> = places.iter().map(|(n, d)| (*n, d.as_bytes())).collect();
    assert_eq!(
        hits(&k, &p),
        vec![(
            "option x_license".to_string(),
            "options.option_value".to_string()
        )]
    );
}

#[test]
fn a_usermeta_row_of_the_same_name_is_not_the_marked_option() {
    let k = read(
        &Lines::new()
            .row("usermeta", "stackable_global_color_schemes", scheme())
            .text(),
        &the_list(mark()),
    )
    .unwrap();
    assert_eq!(row_keys(&k).len(), 2);
    assert!(k.exempt.is_empty());
}

#[test]
fn with_no_place_marked_scheme_values_are_keys_again() {
    let k = read(
        &Lines::new()
            .row("option", "stackable_global_color_schemes", scheme())
            .text(),
        &the_list(json!([])),
    )
    .unwrap();
    assert_eq!(row_keys(&k).len(), 2);
    assert!(k.exempt.is_empty());
}

#[test]
fn the_exemption_list_that_does_not_read_stops() {
    // (tests6: not given / a wildcard / no path) the list itself refuses them
    for m in [
        json!([{"option": S, "path": "#.*"}]),
        json!([{"option": "stackable_global_color_schemes"}]),
        json!("x"),
    ] {
        let mut v = small();
        v["keys_not_from"] = m;
        assert!(list::parse(&v.to_string()).is_err());
    }
}

#[test]
fn keys_found_by_name_and_shape() {
    for (name, ok) in [
        (&b"AUTH_KEY"[..], true),
        (b"my_Api_thing", true),
        (b"LICENCE", true),
        (b"blogname", false),
        (b"keyless", true),
    ] {
        assert_eq!(k_name(name), ok, "{:?}", core::str::from_utf8(name));
    }
    for (v, ok) in [
        (&b"sk-live-a8f3k2j9x7q1"[..], true),
        (b"scheme-1", true),
        (b"abcdefgh", false),
        (b"abcdefghijklmnopqrst", true),
        (b"12345678", false),
        (b"https://example.com/", false),
        (b"https://example.com/x", true),
        (b"with space1", false),
        (b"short1", false),
    ] {
        assert_eq!(k_like(v), ok, "{:?}", core::str::from_utf8(v));
    }
    assert!(
        looks_stored(b"  a:1:{}")
            && looks_stored(b"N;")
            && !looks_stored(b"x:1")
            && !looks_stored(b"a")
    );
}

#[test]
fn the_keys_not_read_whole_stop() {
    let l = the_list(mark());
    let whole = Lines::new()
        .row("option", "x_license", json!("scheme-1"))
        .text();
    assert!(read(&whole, &l).is_ok());
    let no_end: String = whole
        .lines()
        .filter(|x| !x.contains("\"end\""))
        .map(|x| format!("{x}\n"))
        .collect();
    assert_eq!(read(&no_end, &l), Err("keys_not_read_whole"));
    let short = whole.replace("\"rows\":1", "\"rows\":2");
    assert_eq!(read(&short, &l), Err("keys_not_read_whole"));
    let after = format!("{whole}{}\n", json!({"users": []}));
    assert_eq!(read(&after, &l), Err("keys_do_not_read"));
    let odd = whole.replace("\"row\":\"option\"", "\"row\":\"comment\"");
    assert_eq!(read(&odd, &l), Err("keys_do_not_read"));
    let extra = whole.replace("\"row\":\"option\"", "\"row\":\"option\",\"more\":1");
    assert_eq!(read(&extra, &l), Err("keys_do_not_read"));
}

#[test]
fn fewer_keys_or_constants_than_the_list_says_stops() {
    let mut v = small();
    v["keys_at_least"] = json!(3);
    v["constants_at_least"] = json!(1);
    let l = list::parse(&v.to_string()).unwrap();
    assert_eq!(
        read(&Lines::new().text(), &l),
        Err("fewer_keys_than_expected")
    );
    v["keys_at_least"] = json!(1);
    v["constants_at_least"] = json!(2);
    let l = list::parse(&v.to_string()).unwrap();
    assert_eq!(
        read(&Lines::new().text(), &l),
        Err("fewer_constants_than_expected")
    );
}

#[test]
fn a_search_that_does_not_find_a_key_where_it_came_from_stops() {
    // the raw text says one thing, the opened tree another: the search is blind to it
    let line = json!({"row": "option", "n": b(b"x_license"), "raw": b(b"{\"k\":\"nothing\"}"), "t": php_tree(&json!({"k": "sk-live-a8f3k2j9x7q1"}))});
    assert_eq!(
        read(&Lines::new().raw_row(line).text(), &the_list(mark())),
        Err("search_does_not_find_a_known_key")
    );
}

#[test]
fn users_fields_of_six_or_more_are_keys() {
    let mut l = Lines::new();
    l.users
        .push(json!({"users": [b(b"$P$Bhash123"), b(b""), b(b"a@b.c")]}).to_string());
    let k = read(&l.text(), &the_list(mark())).unwrap();
    assert_eq!(
        row_keys(&k),
        vec![("users row".to_string(), "$P$Bhash123".to_string())]
    );
    // a users line is exactly its three fields (aeb5c 1a L2): none, two or four does not read
    for fields in [
        vec![],
        vec![b(b"$P$Bhash123"), b(b"")],
        vec![b(b"$P$Bhash123"), b(b""), b(b"a@b.c"), b(b"x")],
    ] {
        let mut l = Lines::new();
        l.users.push(json!({ "users": fields }).to_string());
        assert_eq!(
            read(&l.text(), &the_list(mark())).map(|_| ()),
            Err("keys_do_not_read")
        );
    }
}

#[test]
fn a_value_is_found_in_each_of_its_ways_of_writing() {
    let v = b"ab/c\"d'e<f>g&h i\xc3\xa9j+k";
    let n = needles(v);
    for w in [
        &b"ab/c\"d'e<f>g&h i\xc3\xa9j+k"[..],
        b"ab\\/c\\\"d'e<f>g&h i\\u00e9j+k",
        b"ab/c&quot;d&#x27;e&lt;f&gt;g&amp;h i\xc3\xa9j+k",
        b"ab/c&quot;d&#039;e&lt;f&gt;g&amp;h i\xc3\xa9j+k",
        b"ab%2Fc%22d%27e%3Cf%3Eg%26h%20i%C3%A9j%2Bk",
        b"ab%2fc%22d%27e%3cf%3eg%26h%20i%c3%a9j%2bk",
        b"ab/c%22d%27e%3Cf%3Eg%26h+i%C3%A9j%2Bk",
        b"ab/c\"d\\'e<f>g&h i\xc3\xa9j+k",
    ] {
        assert!(n.contains(w), "{:?}", String::from_utf8_lossy(w));
    }
    // base64 at each of the three places it may begin, inside a longer text
    for pre in [&b""[..], b"x", b"xy"] {
        let mut whole = pre.to_vec();
        whole.extend_from_slice(b"sk-live-a8f3k2j9x7q1");
        whole.extend_from_slice(b"tail");
        let enc = b64::encode(&whole);
        assert!(
            needles(b"sk-live-a8f3k2j9x7q1")
                .iter()
                .any(|n| contains(&enc, n)),
            "{pre:?}"
        );
    }
}

#[test]
fn hits_name_places_never_values() {
    let k = read(
        &Lines::new()
            .row("option", "x_license", json!("sk-live-a8f3k2j9x7q1"))
            .text(),
        &the_list(mark()),
    )
    .unwrap();
    let data = [
        (
            "posts.post_content",
            b"<p>see sk-live-a8f3k2j9x7q1</p>".to_vec(),
        ),
        ("files", b"nothing".to_vec()),
    ];
    let p: Vec<(&str, &[u8])> = data.iter().map(|(n, d)| (*n, d.as_slice())).collect();
    let h = hits(&k, &p);
    assert_eq!(
        h,
        vec![(
            "option x_license".to_string(),
            "posts.post_content".to_string()
        )]
    );
    assert!(!format!("{h:?}").contains("sk-live"));
}

fn unhex(h: &str) -> Vec<u8> {
    (0..h.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap())
        .collect()
}

/// aeb5c 1a L1: `needles` is COPY r7's, set for set, on values chosen to be awkward (not UTF-8,
/// quotes, slashes, backslashes, & < >, Chinese, an emoji, spaces, each length mod 3, shorter than
/// 8, + ~ = %, control bytes). One way of writing missed is a key copied over without a stop.
#[test]
fn needles_are_r7s_set_for_set() {
    for (value, ways) in super::golden::GOLDEN {
        let v = unhex(value);
        let want: BTreeSet<Vec<u8>> = ways.iter().map(|w| unhex(w)).collect();
        let got = needles(&v);
        let missing: Vec<String> = want
            .difference(&got)
            .map(|w| String::from_utf8_lossy(w).into_owned())
            .collect();
        let more: Vec<String> = got
            .difference(&want)
            .map(|w| String::from_utf8_lossy(w).into_owned())
            .collect();
        assert!(
            missing.is_empty() && more.is_empty(),
            "{value}: missing {missing:?}, more {more:?}"
        );
    }
}
