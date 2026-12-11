// SPDX-License-Identifier: Apache-2.0
//! A value as PHP opened it (afb95 r1 L1: PHP's own `unserialize` with
//! `allowed_classes => false` and `json_decode` do the opening, in the site's container;
//! nothing here reads PHP's serialize format). The host's PHP hands each value over as a
//! JSON tree, every text in base64:
//!
//! ```text
//! node = {"s": "<base64>"}            a text (a value PHP did not open, or could not)
//!      | {"x": null}                  a number, true / false or null: never a key
//!      | {"a": [[key, node], …]}      an array, or an object PHP turned into one
//!      | {"o": node}                  what PHP opened a text leaf into (a stored or JSON
//!                                     text inside the value, at any depth): never passed
//!                                     over as a plain text, even when it opened to one
//!                                     (afb95 sitecopy 1a L1)
//! key  = {"k": "<base64>"}            a named key
//!      | {"i": <integer>}             a numbered key (shown as `#`)
//! ```
//!
//! Anything else — another member, a second member, base64 that does not read, deeper
//! than [`MAX_DEPTH`] — is an error, never skipped.

use super::b64;
use super::secret::Secret;
use alloc::vec::Vec;
use serde_json::Value;

/// How deep a tree may be (PHP's own `json_encode` stops at 512; a setting deeper than
/// this is not one of ours to look into, so it stops the copy).
pub const MAX_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Text(Secret),
    Other,
    List(Vec<(Key, Node)>),
    /// a text leaf PHP opened (`{"o": node}`)
    Opened(alloc::boxed::Box<Node>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Key {
    Name(Secret),
    Index,
}

fn text(v: &Value) -> Result<Secret, &'static str> {
    let s = v.as_str().ok_or("tree_does_not_read")?;
    b64::decode(s.as_bytes())
        .map(Secret::new)
        .ok_or("tree_base64_does_not_read")
}

fn only(v: &Value) -> Result<(&str, &Value), &'static str> {
    let o = v.as_object().ok_or("tree_does_not_read")?;
    let mut it = o.iter();
    match (it.next(), it.next()) {
        (Some((k, v)), None) => Ok((k.as_str(), v)),
        _ => Err("tree_does_not_read"),
    }
}

fn key(v: &Value) -> Result<Key, &'static str> {
    match only(v)? {
        ("k", t) => Ok(Key::Name(text(t)?)),
        ("i", n) if n.is_i64() || n.is_u64() => Ok(Key::Index),
        _ => Err("tree_does_not_read"),
    }
}

fn node(v: &Value, depth: usize) -> Result<Node, &'static str> {
    if depth > MAX_DEPTH {
        return Err("tree_too_deep");
    }
    match only(v)? {
        ("s", t) => Ok(Node::Text(text(t)?)),
        ("x", Value::Null) => Ok(Node::Other),
        ("o", n) => Ok(Node::Opened(alloc::boxed::Box::new(node(n, depth + 1)?))),
        ("a", Value::Array(items)) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                match item.as_array().map(Vec::as_slice) {
                    Some([k, n]) => out.push((key(k)?, node(n, depth + 1)?)),
                    _ => return Err("tree_does_not_read"),
                }
            }
            Ok(Node::List(out))
        }
        _ => Err("tree_does_not_read"),
    }
}

/// One tree, from the JSON PHP wrote.
pub fn from_json(v: &Value) -> Result<Node, &'static str> {
    node(v, 0)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use alloc::string::String;
    use serde_json::json;

    /// A tree written as PHP would write it, for the tests here and in `keys`.
    pub(crate) fn t(s: &str) -> Value {
        json!({ "s": String::from_utf8(b64::encode(s.as_bytes())).unwrap() })
    }

    pub(crate) fn k(s: &str) -> Value {
        json!({ "k": String::from_utf8(b64::encode(s.as_bytes())).unwrap() })
    }

    #[test]
    fn a_tree_reads_as_php_wrote_it() {
        let v = json!({"a": [[{"i": 0}, {"a": [[k("key"), t("scheme-1")], [k("n"), {"x": null}], [k("o"), {"o": t("sk")}]]}]]});
        let want = Node::List(alloc::vec![(
            Key::Index,
            Node::List(alloc::vec![
                (
                    Key::Name(Secret::new(b"key".to_vec())),
                    Node::Text(Secret::new(b"scheme-1".to_vec()))
                ),
                (Key::Name(Secret::new(b"n".to_vec())), Node::Other),
                (
                    Key::Name(Secret::new(b"o".to_vec())),
                    Node::Opened(alloc::boxed::Box::new(Node::Text(Secret::new(
                        b"sk".to_vec()
                    ))))
                ),
            ])
        )]);
        assert_eq!(from_json(&v), Ok(want));
    }

    #[test]
    fn a_tree_that_does_not_read_stops() {
        for (bad, why) in [
            (json!({"s": "Zg="}), "tree_base64_does_not_read"),
            (json!({"s": "Zg==", "x": null}), "tree_does_not_read"),
            (json!({"y": null}), "tree_does_not_read"),
            (json!({"x": 1}), "tree_does_not_read"),
            (json!({"o": {"x": 1}}), "tree_does_not_read"),
            (json!({"o": "Zg=="}), "tree_does_not_read"),
            (json!({"a": [[{"k": "Zg=="}]]}), "tree_does_not_read"),
            (
                json!({"a": [[{"i": "0"}, {"x": null}]]}),
                "tree_does_not_read",
            ),
            (json!("Zg=="), "tree_does_not_read"),
        ] {
            assert_eq!(from_json(&bad), Err(why), "{bad}");
        }
        let mut deep = json!({"x": null});
        for _ in 0..=MAX_DEPTH {
            deep = json!({"a": [[{"i": 0}, deep]]});
        }
        assert_eq!(from_json(&deep), Err("tree_too_deep"));
    }
}
