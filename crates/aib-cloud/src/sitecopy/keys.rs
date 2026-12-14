// SPDX-License-Identifier: Apache-2.0
//! The known keys of the main site, looked for in what would go to its test site (COPY r7's
//! `keys.php` and `copyfiles.py` `read_keys` / `needles` / `hits`, rule for rule; MOD r7's
//! key exemption list).
//!
//! The host's PHP reads the main site (read only) and writes one JSON line per source; it
//! opens stored values itself ([`super::tree`]) and judges nothing:
//!
//! ```text
//! {"constant": "<b64 name>", "s": "<b64>"}     a text constant wp-config.php defined
//! {"config": "<b64>"}                          wp-config.php itself, once
//! {"row": "option"|"usermeta"|"postmeta"|"formmeta", "n": "<b64 name>", "raw": "<b64>", "t": tree?}
//!                                              a row's name and value as stored; `t` when PHP opened it
//! {"users": ["<b64>", …]}                      a users row: user_pass, user_activation_key, user_email
//! {"end": {"constants": N, "rows": N, "users": N}}   last: how many lines of each it wrote
//! ```
//!
//! The rules ([`read`]):
//! - a constant is a key when its name says so ([`k_name`]) and it is 8 bytes or more;
//! - a row's value (or a field of it, at any depth) is a key when its name or a field name
//!   above it says so and the value looks like one ([`k_like`]);
//! - a field the key exemption list names (an option's name and a path, word for word) is
//!   passed over only when it is a plain text (not a stored or JSON value): its place is
//!   kept for an `EXEMPT` line, never its value; the same value found anywhere else is
//!   still a key;
//! - each users field of 6 bytes or more is a key;
//! - a value is a key once, at the first place it was found;
//! - the search ([`needles`]) must find every key in the source it came from, and there
//!   must be at least as many keys and constants as the list says.
//!
//! Then [`hits`] says where in what would go a key is: by its place and the place it was
//! found in, never by its value.

use super::b64;
use super::list::{List, NotFrom};
use super::names;
use super::secret::Secret;
use super::tree::{self, Key, Node};
use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;
use serde_json::Value;

/// keys.php's `K_NAME`: `~key|salt|pass|secret|token|licen[cs]e|auth|nonce|credential|private|webhook|smtp|api|serial~i`.
const K_NAME: [&str; 15] = [
    "key",
    "salt",
    "pass",
    "secret",
    "token",
    "licence",
    "license",
    "auth",
    "nonce",
    "credential",
    "private",
    "webhook",
    "smtp",
    "api",
    "serial",
];

/// Whether a name says it holds a key (ASCII, either case).
pub fn k_name(name: &[u8]) -> bool {
    let low: Vec<u8> = name.iter().map(u8::to_ascii_lowercase).collect();
    K_NAME
        .iter()
        .any(|w| low.windows(w.len()).any(|x| x == w.as_bytes()))
}

/// PCRE's `\s` without the `u` flag.
fn space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

/// keys.php's `k_like`: 8 to 8192 bytes without a space; not a bare web address; not only
/// small letters, `_` and `-`, nor only digits and dots — unless 20 bytes or more.
pub fn k_like(v: &[u8]) -> bool {
    if !(8..=8192).contains(&v.len()) || v.iter().any(|c| space(*c)) {
        return false;
    }
    let low: Vec<u8> = v.iter().map(u8::to_ascii_lowercase).collect();
    let rest = low
        .strip_prefix(b"https://")
        .or_else(|| low.strip_prefix(b"http://"));
    if let Some(rest) = rest {
        let host = rest.strip_suffix(b"/").unwrap_or(rest);
        if !host.is_empty()
            && host
                .iter()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'.' || *c == b'-')
        {
            return false;
        }
    }
    let plain_word = v
        .iter()
        .all(|c| c.is_ascii_lowercase() || *c == b'_' || *c == b'-');
    let plain_number = v.iter().all(|c| c.is_ascii_digit() || *c == b'.');
    !(plain_word || plain_number) || v.len() >= 20
}

/// common.php's `c_looks_stored`: `~^\s*([abdisOCE]:|N;)~`.
pub fn looks_stored(v: &[u8]) -> bool {
    let start = v.iter().position(|c| !space(*c)).unwrap_or(v.len());
    let r = &v[start..];
    (r.len() >= 2 && b"abdisOCE".contains(&r[0]) && r[1] == b':') || r.starts_with(b"N;")
}

/// PHP's `ltrim` set: `" \t\n\r\0\x0B"`.
fn starts_like_json(v: &[u8]) -> bool {
    let first = v
        .iter()
        .find(|c| !matches!(**c, b' ' | b'\t' | b'\n' | b'\r' | 0 | 0x0b));
    matches!(first, Some(b'{' | b'['))
}

/// Where a row came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Option,
    Usermeta,
    Postmeta,
    Formmeta,
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Kind::Option => "option",
            Kind::Usermeta => "usermeta",
            Kind::Postmeta => "postmeta",
            Kind::Formmeta => "formmeta",
        }
    }
}

/// One known key: where it was found first (as it may be shown), and the key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub at: String,
    pub value: Secret,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keys {
    pub found: Vec<Found>,
    /// How many of them are constants.
    pub constants: usize,
    /// The places the key exemption list passed over, sorted, each once: `option <name> <path>`.
    pub exempt: Vec<String>,
}

/// The row a walk is in: its kind, its name, its place as written, and its source.
struct Row<'r> {
    kind: Kind,
    name: &'r [u8],
    at: &'r [u8],
    source: usize,
}

struct Walk<'a> {
    exempt_list: &'a [NotFrom],
    found: Vec<Found>,
    /// the source each key was found in (an index into `sources`)
    from: Vec<usize>,
    sources: Vec<Secret>,
    exempt: BTreeSet<String>,
}

impl Walk<'_> {
    fn out(&mut self, at: &[u8], v: &Secret, source: usize) {
        if self.found.iter().any(|f| f.value == *v) {
            return;
        }
        self.found.push(Found {
            at: names::row_name(at),
            value: v.clone(),
        });
        self.from.push(source);
    }

    fn exempted(&self, kind: Kind, name: &[u8], path: &str) -> bool {
        kind == Kind::Option
            && self
                .exempt_list
                .iter()
                .any(|x| x.option.as_bytes() == name && x.path == path)
    }

    /// keys.php's `k_walk`, on a tree PHP opened.
    /// `opened`: the node is under one PHP opened from a text (`{"o": …}`), where nothing is
    /// passed over (afb95 1a L1, 1c N1).
    fn walk(&mut self, row: &Row<'_>, node: &Node, hit: bool, path: &str, opened: bool) -> bool {
        match node {
            Node::Text(v) => {
                if hit && k_like(v.expose()) {
                    self.out(row.at, v, row.source);
                    return true;
                }
                false
            }
            Node::Other => false,
            Node::Opened(inner) => self.walk(row, inner, hit, path, true),
            Node::List(items) => {
                let mut got = false;
                for (k, w) in items {
                    let seg = match k {
                        Key::Index => String::from("#"),
                        Key::Name(s) => {
                            let b = s.expose();
                            if (1..=40).contains(&b.len())
                                && b.iter()
                                    .all(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'-')
                            {
                                String::from_utf8(b.to_vec()).unwrap_or_default()
                            } else {
                                String::from("<odd>")
                            }
                        }
                    };
                    let p = if path.is_empty() {
                        seg
                    } else {
                        format!("{path}.{seg}")
                    };
                    let h = hit || matches!(k, Key::Name(s) if k_name(s.expose()));
                    // only a text PHP left as it was is ever passed over, never one it opened
                    let left = match w {
                        Node::Text(s) => Some(s),
                        Node::Opened(_) => None, // afb95 1a L1: opened, so walked
                        Node::Other | Node::List(_) => None,
                    };
                    // nothing under a node PHP opened is passed over either (afb95 1c N1)
                    if let Some(s) = left.filter(|_| !opened) {
                        let plain = !looks_stored(s.expose()) && !starts_like_json(s.expose());
                        if plain && self.exempted(row.kind, row.name, &p) {
                            if h && k_like(s.expose()) {
                                self.exempt
                                    .insert(format!("{} {p}", names::row_name(row.at)));
                            }
                            continue;
                        }
                    }
                    got = self.walk(row, w, h, &p, opened) || got;
                }
                got
            }
        }
    }
}

fn b64_field(
    o: &serde_json::Map<alloc::string::String, Value>,
    k: &str,
) -> Result<Secret, &'static str> {
    let s = o.get(k).and_then(Value::as_str).ok_or("keys_do_not_read")?;
    b64::decode(s.as_bytes())
        .map(Secret::new)
        .ok_or("keys_do_not_read")
}

/// The known keys, from the PHP's lines, by the list's rules.
pub fn read(lines: &str, list: &List) -> Result<Keys, &'static str> {
    let mut w = Walk {
        exempt_list: &list.keys_not_from,
        found: Vec::new(),
        from: Vec::new(),
        sources: Vec::new(),
        exempt: BTreeSet::new(),
    };
    let (mut constants_seen, mut rows_seen, mut users_seen) = (0usize, 0usize, 0usize);
    let mut config: Option<usize> = None;
    let mut constants_at: Vec<usize> = Vec::new();
    let mut ended = false;
    let mut phase = 0u8; // constants, then config, then rows and users: as keys.php wrote them
    for line in lines.split('\n').filter(|l| !l.is_empty()) {
        if ended {
            return Err("keys_do_not_read");
        }
        let v: Value = serde_json::from_str(line).map_err(|_| "keys_do_not_read")?;
        let o = v.as_object().ok_or("keys_do_not_read")?;
        if let Some(end) = o.get("end") {
            let n = |k: &str| end.get(k).and_then(Value::as_u64);
            if o.len() != 1
                || n("constants") != Some(constants_seen as u64)
                || n("rows") != Some(rows_seen as u64)
                || n("users") != Some(users_seen as u64)
                || config.is_none()
            {
                return Err("keys_not_read_whole");
            }
            ended = true;
        } else if o.contains_key("constant") {
            if phase > 0 || o.len() != 2 {
                return Err("keys_do_not_read");
            }
            constants_seen += 1;
            let name = b64_field(o, "constant")?;
            let s = b64_field(o, "s")?;
            if k_name(name.expose()) && s.len() >= 8 {
                // the source of a constant is wp-config.php: filled in when it comes
                let before = w.found.len();
                let mut at = b"constant ".to_vec();
                at.extend_from_slice(name.expose());
                w.out(&at, &s, usize::MAX);
                if w.found.len() > before {
                    constants_at.push(w.found.len() - 1);
                }
            }
        } else if o.contains_key("config") {
            if phase > 0 || o.len() != 1 {
                return Err("keys_do_not_read");
            }
            phase = 1;
            w.sources.push(b64_field(o, "config")?);
            let c = w.sources.len() - 1;
            config = Some(c);
            for i in &constants_at {
                w.from[*i] = c;
            }
        } else if let Some(kind) = o.get("row") {
            if phase == 0 || !(3..=4).contains(&o.len()) || (o.len() == 4 && !o.contains_key("t")) {
                return Err("keys_do_not_read");
            }
            rows_seen += 1;
            let kind = match kind.as_str() {
                Some("option") => Kind::Option,
                Some("usermeta") => Kind::Usermeta,
                Some("postmeta") => Kind::Postmeta,
                Some("formmeta") => Kind::Formmeta,
                _ => return Err("keys_do_not_read"),
            };
            let name = b64_field(o, "n")?;
            let raw = b64_field(o, "raw")?;
            let node = match o.get("t") {
                Some(t) => tree::from_json(t)?,
                None => Node::Text(raw.clone()),
            };
            let mut at = kind.word().as_bytes().to_vec();
            at.push(b' ');
            at.extend_from_slice(name.expose());
            w.sources.push(raw);
            let source = w.sources.len() - 1;
            let hit = k_name(name.expose());
            let row = Row {
                kind,
                name: name.expose(),
                at: &at,
                source,
            };
            w.walk(&row, &node, hit, "", false);
        } else if let Some(u) = o.get("users") {
            if phase == 0 || o.len() != 1 {
                return Err("keys_do_not_read");
            }
            users_seen += 1;
            // user_pass, user_activation_key, user_email: always these three (aeb5c 1a L2)
            let fields = u
                .as_array()
                .filter(|a| a.len() == 3)
                .ok_or("keys_do_not_read")?;
            for f in fields {
                let s = f
                    .as_str()
                    .and_then(|s| b64::decode(s.as_bytes()))
                    .map(Secret::new)
                    .ok_or("keys_do_not_read")?;
                if s.len() >= 6 {
                    w.sources.push(s.clone());
                    let source = w.sources.len() - 1;
                    w.out(b"users row", &s, source);
                }
            }
        } else {
            return Err("keys_do_not_read");
        }
    }
    if !ended {
        return Err("keys_not_read_whole");
    }
    let constants = constants_at.len();
    if w.found.len() < (list.keys_at_least as usize).max(1) {
        return Err("fewer_keys_than_expected");
    }
    if constants < (list.constants_at_least as usize).max(1) {
        return Err("fewer_constants_than_expected");
    }
    // the same search must find every key where it came from (COPY r7 "blind-search")
    for (f, s) in w.found.iter().zip(&w.from) {
        let source = w
            .sources
            .get(*s)
            .ok_or("search_does_not_find_a_known_key")?;
        if !needles(f.value.expose())
            .iter()
            .any(|n| contains(source.expose(), n))
        {
            return Err("search_does_not_find_a_known_key");
        }
    }
    Ok(Keys {
        found: w.found,
        constants,
        exempt: w.exempt.into_iter().collect(),
    })
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || needle.len() > hay.len() {
        return needle.is_empty();
    }
    let first = needle[0];
    let last = hay.len() - needle.len();
    let mut i = 0;
    while i <= last {
        match hay[i..=last].iter().position(|c| *c == first) {
            Some(n) => {
                i += n;
                if &hay[i..i + needle.len()] == needle {
                    return true;
                }
                i += 1;
            }
            None => return false,
        }
    }
    false
}

/// Python's `json.dumps(s, ensure_ascii=…)` without its quotes.
fn json_body(s: &str, ascii: bool) -> String {
    let mut o = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            '\u{8}' => o.push_str("\\b"),
            '\u{c}' => o.push_str("\\f"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c if ascii && !c.is_ascii() => {
                let mut buf = [0u16; 2];
                for u in c.encode_utf16(&mut buf) {
                    o.push_str(&format!("\\u{:04x}", u));
                }
            }
            c => o.push(c),
        }
    }
    o
}

/// Python's `html.escape(s, quote)`.
fn html(s: &str, quote: bool) -> String {
    let mut o = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' if quote => o.push_str("&quot;"),
            '\'' if quote => o.push_str("&#x27;"),
            c => o.push(c),
        }
    }
    o
}

/// Python's `urllib.parse.quote(v, safe)`: letters, digits and `_.-~` stay, and `safe`.
fn url(v: &[u8], safe: &[u8]) -> String {
    let mut o = String::with_capacity(v.len() * 3);
    for c in v {
        if c.is_ascii_alphanumeric() || b"_.-~".contains(c) || safe.contains(c) {
            o.push(char::from(*c));
        } else {
            o.push_str(&format!("%{c:02X}"));
        }
    }
    o
}

/// The ways a value may be written: as it is, in JSON, in an address, in HTML, in PHP's
/// quotes, in base64 at each of the three places it may begin (COPY r7 `needles`).
pub fn needles(v: &[u8]) -> BTreeSet<Vec<u8>> {
    let mut out = BTreeSet::new();
    out.insert(v.to_vec());
    if let Ok(s) = core::str::from_utf8(v) {
        for ascii in [true, false] {
            let j = json_body(s, ascii);
            let slashed = j.replace('/', "\\/");
            out.insert(json_body(&slashed, true).into_bytes());
            out.insert(slashed.into_bytes());
            out.insert(j.into_bytes());
        }
        let h = html(s, true);
        out.insert(h.replace("&#x27;", "&#039;").into_bytes());
        out.insert(h.into_bytes());
        out.insert(html(s, false).into_bytes());
    }
    for safe in [&b""[..], b"/", b"~"] {
        let q = url(v, safe);
        let mut lower = String::with_capacity(q.len());
        let mut it = q.chars().peekable();
        while let Some(c) = it.next() {
            lower.push(c);
            if c == '%' {
                for _ in 0..2 {
                    if let Some(h) = it.next() {
                        lower.push(h.to_ascii_lowercase());
                    }
                }
            }
        }
        out.insert(q.replace("%20", "+").into_bytes());
        out.insert(lower.into_bytes());
        out.insert(q.into_bytes());
    }
    let mut php = Vec::with_capacity(v.len() + 4);
    for c in v {
        if *c == b'\\' || *c == b'\'' {
            php.push(b'\\');
        }
        php.push(*c);
    }
    out.insert(php);
    for k in 0..3usize {
        let mut padded = alloc::vec![0u8; k];
        padded.extend_from_slice(v);
        let b = b64::encode(&padded);
        let from = [0, 2, 3][k];
        let cut = if (k + v.len()).is_multiple_of(3) {
            0
        } else {
            4
        };
        if b.len() < from + cut {
            continue;
        }
        let a = &b[from..b.len() - cut];
        if a.len() >= 8 {
            out.insert(
                a.iter()
                    .map(|c| match c {
                        b'+' => b'-',
                        b'/' => b'_',
                        c => *c,
                    })
                    .collect(),
            );
            let mut s = Vec::with_capacity(a.len() + 4);
            for c in a {
                if *c == b'/' {
                    s.push(b'\\');
                }
                s.push(*c);
            }
            out.insert(s);
            out.insert(a.to_vec());
        }
    }
    out
}

/// Where in what would go a known key is: `(the key's place, the place it is in)`, sorted,
/// each once. `places` are what would go, by name (`posts.post_content`, `files`, …).
pub fn hits(keys: &Keys, places: &[(&str, &[u8])]) -> Vec<(String, String)> {
    let mut out = BTreeSet::new();
    for f in &keys.found {
        let ns = needles(f.value.expose());
        for (name, data) in places {
            if ns.iter().any(|n| contains(data, n)) {
                out.insert((f.at.clone(), String::from(*name)));
            }
        }
    }
    out.into_iter().collect()
}

#[cfg(test)]
mod golden;
#[cfg(test)]
mod tests;
