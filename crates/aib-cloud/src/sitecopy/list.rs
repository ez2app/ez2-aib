// SPDX-License-Identifier: Apache-2.0
//! The list of what may go from the main site to its test site (`ez2-stage-copy-list-1`,
//! LIST-ez2pm-copy-18992-1211-r6). Read strictly: a key that is not known, a key that is
//! missing, a value of the wrong kind or a name outside its letters is an error; the list
//! is never read in part. An empty list (`"filled": false`) is [`ListError`]
//! `list_not_filled`: the sheet is not finished.
//!
//! The names' letters are the ones the reviewed PHP put into its queries and paths
//! (`read.php`, `keys.php`): a table `[a-z0-9_]`, a column `[A-Za-z0-9_]`, a plugin or theme
//! folder `[A-Za-z0-9._-]` not starting with a dot, a path of a setting's fields
//! `#` / `*` / `[A-Za-z0-9_-]` joined by dots, and the key exemption list's option
//! `[a-z0-9_]{1,64}` with its path `(#|[A-Za-z0-9_-]{1,40})(.…){0,7}` (keys.php line 13).

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use serde_json::{Map, Value};

pub const FORMAT: &str = "ez2-stage-copy-list-1";

/// How a setting's value may go: as it is (`plain`: a text or number, never a stored
/// array), or only the fields these paths name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum How {
    Plain,
    Paths(Vec<String>),
}

/// One place of the key exemption list: an option's name and a path, word for word.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct NotFrom {
    pub option: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct List {
    pub tables: BTreeMap<String, Vec<String>>,
    pub tables_shape_only: Vec<String>,
    pub tables_left: Vec<String>,
    pub tables_must_be_empty: Vec<String>,
    pub post_types: Vec<String>,
    pub post_types_left: Vec<String>,
    pub order_types: Vec<String>,
    pub taxonomies: Vec<String>,
    pub postmeta: BTreeMap<String, How>,
    pub termmeta: BTreeMap<String, How>,
    pub options: BTreeMap<String, How>,
    pub plugins: Vec<String>,
    pub plugins_left: Vec<String>,
    pub plugins_on: Vec<String>,
    pub themes: Vec<String>,
    pub themes_left: Vec<String>,
    pub uploads: Vec<String>,
    pub uploads_ends: Vec<String>,
    pub keys_at_least: u32,
    pub constants_at_least: u32,
    pub keys_not_from: Vec<NotFrom>,
}

/// Every key of the list. ("only", COPY r7's "zero" reading, is not one: the host reads
/// that itself.)
const KEYS: [&str; 23] = [
    "format",
    "filled",
    "tables",
    "tables_shape_only",
    "tables_left",
    "tables_must_be_empty",
    "post_types",
    "post_types_left",
    "order_types",
    "taxonomies",
    "postmeta",
    "termmeta",
    "options",
    "plugins",
    "plugins_left",
    "plugins_on",
    "themes",
    "themes_left",
    "uploads",
    "uploads_ends",
    "keys_at_least",
    "constants_at_least",
    "keys_not_from",
];

fn letters(s: &str, max: usize, ok: impl Fn(u8) -> bool) -> bool {
    (1..=max).contains(&s.len()) && s.bytes().all(ok)
}

fn table(s: &str) -> bool {
    letters(s, 64, |c| {
        c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_'
    })
}

fn column(s: &str) -> bool {
    letters(s, 64, |c| c.is_ascii_alphanumeric() || c == b'_')
}

fn kind(s: &str) -> bool {
    letters(s, 40, |c| {
        c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'-'
    })
}

fn folder(s: &str) -> bool {
    !s.starts_with('.') && letters(s, 120, |c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}

fn meta_name(s: &str) -> bool {
    s == "{prefix}user_roles"
        || letters(s, 191, |c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
}

fn segment(s: &str) -> bool {
    s == "#"
        || s == "*"
        || letters(s, 64, |c| {
            c.is_ascii_alphanumeric() || c == b'_' || c == b'-'
        })
}

fn plugin_file(s: &str) -> bool {
    matches!(s.split_once('/'), Some((d, f)) if folder(d) && folder(f) && f.ends_with(".php"))
}

fn end(s: &str) -> bool {
    letters(s, 6, |c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

/// keys.php line 13: `~^[a-z0-9_]{1,64}$~` and `~^(#|[A-Za-z0-9_-]{1,40})(\.(#|[A-Za-z0-9_-]{1,40})){0,7}$~`.
fn not_from(v: &Value) -> Result<NotFrom, &'static str> {
    let o = v.as_object().ok_or("list_exemption_does_not_read")?;
    if o.len() != 2 {
        return Err("list_exemption_does_not_read");
    }
    let option = o.get("option").and_then(Value::as_str).unwrap_or_default();
    let path = o.get("path").and_then(Value::as_str).unwrap_or_default();
    let seg_ok = |s: &str| {
        s == "#"
            || letters(s, 40, |c| {
                c.is_ascii_alphanumeric() || c == b'_' || c == b'-'
            })
    };
    let parts: Vec<&str> = path.split('.').collect();
    if !letters(option, 64, |c| {
        c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_'
    }) || parts.len() > 8
        || !parts.iter().all(|s| seg_ok(s))
    {
        return Err("list_exemption_does_not_read");
    }
    Ok(NotFrom {
        option: String::from(option),
        path: String::from(path),
    })
}

fn names(
    o: &Map<String, Value>,
    k: &str,
    ok: fn(&str) -> bool,
) -> Result<Vec<String>, &'static str> {
    let a = o
        .get(k)
        .and_then(Value::as_array)
        .ok_or("list_does_not_read")?;
    let mut out: Vec<String> = Vec::with_capacity(a.len());
    for v in a {
        let s = v
            .as_str()
            .filter(|s| ok(s))
            .ok_or("list_name_does_not_read")?;
        if out.iter().any(|x| x == s) {
            return Err("list_name_twice");
        }
        out.push(String::from(s));
    }
    Ok(out)
}

fn hows(o: &Map<String, Value>, k: &str) -> Result<BTreeMap<String, How>, &'static str> {
    let m = o
        .get(k)
        .and_then(Value::as_object)
        .ok_or("list_does_not_read")?;
    let mut out = BTreeMap::new();
    for (name, how) in m {
        if !meta_name(name) {
            return Err("list_name_does_not_read");
        }
        let how = match how {
            Value::String(s) if s == "plain" => How::Plain,
            Value::Array(paths) if !paths.is_empty() => {
                let mut p = Vec::with_capacity(paths.len());
                for x in paths {
                    let s = x
                        .as_str()
                        .filter(|s| s.split('.').all(segment))
                        .ok_or("list_path_does_not_read")?;
                    p.push(String::from(s));
                }
                How::Paths(p)
            }
            _ => return Err("list_path_does_not_read"),
        };
        out.insert(name.clone(), how);
    }
    Ok(out)
}

fn count(o: &Map<String, Value>, k: &str) -> Result<u32, &'static str> {
    o.get(k)
        .and_then(Value::as_u64)
        .filter(|n| *n <= 10_000)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or("list_does_not_read")
}

/// The list, from its JSON text.
pub fn parse(text: &str) -> Result<List, &'static str> {
    let v: Value = serde_json::from_str(text).map_err(|_| "list_does_not_read")?;
    let o = v.as_object().ok_or("list_does_not_read")?;
    if o.keys().any(|k| !KEYS.contains(&k.as_str())) {
        return Err("list_unknown_key");
    }
    if o.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err("list_does_not_read");
    }
    match o.get("filled") {
        Some(Value::Bool(true)) => {}
        Some(Value::Bool(false)) => return Err("list_not_filled"),
        _ => return Err("list_does_not_read"),
    }
    let t = o
        .get("tables")
        .and_then(Value::as_object)
        .ok_or("list_does_not_read")?;
    let mut tables = BTreeMap::new();
    for (name, cols) in t {
        let cols = cols
            .as_array()
            .filter(|c| !c.is_empty())
            .ok_or("list_does_not_read")?;
        let mut c = Vec::with_capacity(cols.len());
        for x in cols {
            c.push(String::from(
                x.as_str()
                    .filter(|s| column(s))
                    .ok_or("list_name_does_not_read")?,
            ));
        }
        if !table(name) {
            return Err("list_name_does_not_read");
        }
        tables.insert(name.clone(), c);
    }
    let ex = o
        .get("keys_not_from")
        .and_then(Value::as_array)
        .ok_or("list_does_not_read")?;
    let mut keys_not_from: Vec<NotFrom> = Vec::with_capacity(ex.len());
    for x in ex {
        keys_not_from.push(not_from(x)?);
    }
    Ok(List {
        tables,
        tables_shape_only: names(o, "tables_shape_only", table)?,
        tables_left: names(o, "tables_left", table)?,
        tables_must_be_empty: names(o, "tables_must_be_empty", table)?,
        post_types: names(o, "post_types", kind)?,
        post_types_left: names(o, "post_types_left", kind)?,
        order_types: names(o, "order_types", kind)?,
        taxonomies: names(o, "taxonomies", kind)?,
        postmeta: hows(o, "postmeta")?,
        termmeta: hows(o, "termmeta")?,
        options: hows(o, "options")?,
        plugins: names(o, "plugins", folder)?,
        plugins_left: names(o, "plugins_left", folder)?,
        plugins_on: names(o, "plugins_on", plugin_file)?,
        themes: names(o, "themes", folder)?,
        themes_left: names(o, "themes_left", folder)?,
        uploads: names(o, "uploads", folder)?,
        uploads_ends: names(o, "uploads_ends", end)?,
        keys_at_least: count(o, "keys_at_least")?,
        constants_at_least: count(o, "constants_at_least")?,
        keys_not_from,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use alloc::string::ToString;
    use serde_json::json;

    /// A list of the same shape as LIST r6, small.
    pub(crate) fn small() -> Value {
        json!({
            "format": FORMAT, "filled": true,
            "tables": {"fluentform_forms": ["id", "title"]},
            "tables_shape_only": ["fluentform_form_meta"], "tables_left": ["users", "2fa_webauthn_users"],
            "tables_must_be_empty": ["fluentform_submissions"],
            "post_types": ["post", "page", "attachment"], "post_types_left": ["revision"],
            "order_types": ["shop_order"], "taxonomies": ["category"],
            "postmeta": {"_wp_attached_file": "plain", "_wp_attachment_metadata": ["file", "sizes.*.file"]},
            "termmeta": {},
            "options": {"blogname": "plain", "{prefix}user_roles": ["*.name", "*.capabilities.*"],
                        "stackable_global_color_schemes": ["#"]},
            "plugins": ["fluentform"], "plugins_left": ["two-factor"], "plugins_on": ["fluentform/fluentform.php"],
            "themes": ["blocksy"], "themes_left": ["twentytwentyfive"], "uploads": [], "uploads_ends": ["png", "woff2"],
            "keys_at_least": 16, "constants_at_least": 10,
            "keys_not_from": [{"option": "stackable_global_color_schemes", "path": "#.key"}]
        })
    }

    #[test]
    fn a_whole_list_reads() {
        let l = parse(&small().to_string()).unwrap();
        assert_eq!(l.options.get("blogname"), Some(&How::Plain));
        assert_eq!(l.keys_at_least, 16);
        assert_eq!(
            l.keys_not_from,
            alloc::vec![NotFrom {
                option: "stackable_global_color_schemes".into(),
                path: "#.key".into()
            }]
        );
    }

    #[test]
    fn a_list_not_filled_is_not_finished() {
        let mut v = small();
        v["filled"] = json!(false);
        assert_eq!(parse(&v.to_string()), Err("list_not_filled"));
    }

    #[test]
    fn a_list_is_never_read_in_part() {
        type Change = fn(&mut Value);
        let cases: [(Change, &str); 12] = [
            (|v| v["only"] = json!("zero"), "list_unknown_key"),
            (|v| v["extra"] = json!(1), "list_unknown_key"),
            (
                |v| {
                    v.as_object_mut().unwrap().remove("themes");
                },
                "list_does_not_read",
            ),
            (
                |v| v["format"] = json!("ez2-stage-copy-list-2"),
                "list_does_not_read",
            ),
            (
                |v| v["tables"]["bad-table"] = json!(["id"]),
                "list_name_does_not_read",
            ),
            (
                |v| v["plugins"] = json!([".hidden"]),
                "list_name_does_not_read",
            ),
            (|v| v["plugins"] = json!(["a", "a"]), "list_name_twice"),
            (
                |v| v["options"]["x"] = json!(["a.b c"]),
                "list_path_does_not_read",
            ),
            (
                |v| v["options"]["x"] = json!("raw"),
                "list_path_does_not_read",
            ),
            (|v| v["keys_at_least"] = json!(-1), "list_does_not_read"),
            (
                |v| {
                    v["keys_not_from"] =
                        json!([{"option": "stackable_global_color_schemes", "path": "#.*"}])
                },
                "list_exemption_does_not_read",
            ),
            (
                |v| v["keys_not_from"] = json!([{"option": "stackable_global_color_schemes"}]),
                "list_exemption_does_not_read",
            ),
        ];
        for (change, why) in cases {
            let mut v = small();
            change(&mut v);
            assert_eq!(parse(&v.to_string()), Err(why), "{v}");
        }
        assert_eq!(parse("{"), Err("list_does_not_read"));
    }

    #[test]
    fn an_exemption_path_is_at_most_eight_parts() {
        let mut v = small();
        v["keys_not_from"] = json!([{"option": "o", "path": "a.b.c.d.e.f.g.h"}]);
        assert!(parse(&v.to_string()).is_ok());
        v["keys_not_from"] = json!([{"option": "o", "path": "a.b.c.d.e.f.g.h.i"}]);
        assert_eq!(parse(&v.to_string()), Err("list_exemption_does_not_read"));
    }
}
