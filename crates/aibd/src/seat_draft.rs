//! What a seat hands in at the end of its answer for aib to keep: one fenced json block with a
//! code aib gave it. One way for every brand, since every one of them can answer.
//!
//! This reads the answer and nothing else: it writes nothing, asks nothing, and nothing calls it
//! yet. Whether the seat may hand in a thing, and whether the thing itself will do, is looked at
//! by what keeps it.
//!
//! - Only a block that stands by itself counts: one inside another block, a quote or a list is
//!   somebody's text. It is the last thing in the answer.
//! - A code says what may be handed in with it ([`Code`]): the code of a conversation never
//!   hands in a review, the code of one letter hands in nothing else, once, in the turn that
//!   letter began.
//! - Nothing is cut to fit and nothing is guessed: a block that is not whole, too large or not of
//!   the shape is refused as a whole, with why. A block with another's code is not answered for.
//! - [`Taken::shown`] is the answer without the blocks, for the page.

use serde::de::{Deserialize, Deserializer, Error, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};

/// The largest block, in bytes (`dev_flow_summary::REPLY_MAX`).
pub const BLOCK_MAX: usize = 64 * 1024;
/// Things in one block.
pub const ITEMS_MAX: usize = 8;
/// The text of a hand-over, and of what a seat keeps for itself, in bytes.
pub const LONG_MAX: usize = 32 * 1024;
/// Notes a seat asks to see at a time.
pub const READ_MAX: usize = 3;
/// The version of the shape.
const VERSION: u64 = 1;
const CODE_LEN: usize = 12;

/// Which code a kind goes with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum With {
    Talk,
    Letter,
}

/// Every kind there is. [`one`] knows the fields of those that are settled; the others are refused
/// until theirs are.
const KINDS: [(&str, With); 9] = [
    ("note", With::Talk),
    ("read", With::Talk),
    ("handoff", With::Talk),
    ("memory", With::Talk),
    ("progress", With::Talk),
    ("persona", With::Talk),
    ("role_way", With::Talk),
    ("review_plan", With::Letter),
    ("review_result", With::Letter),
];

/// A code aib gave a seat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Code<'a> {
    /// For as long as the conversation.
    Talk { code: &'a str, seat: &'a str },
    /// For one letter: the turn it began, once.
    Letter {
        code: &'a str,
        seat: &'a str,
        turn: u64,
        used: bool,
    },
}

impl<'a> Code<'a> {
    fn code(&self) -> &'a str {
        match self {
            Code::Talk { code, .. } | Code::Letter { code, .. } => code,
        }
    }

    fn seat(&self) -> &'a str {
        match self {
            Code::Talk { seat, .. } | Code::Letter { seat, .. } => seat,
        }
    }
}

/// An answer, once its turn is over.
#[derive(Debug, Clone, Copy)]
pub struct Answer<'a> {
    pub seat: &'a str,
    pub turn: u64,
    pub text: &'a str,
    /// Whether aib has all of it: a line too long is cut on its way.
    pub whole: bool,
}

/// A link a note asks for, as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskedLink {
    pub to: String,
    pub rel: String,
    pub why: String,
}

/// One thing handed in, its words as written: not yet looked at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Note {
        /// What it is about, in the word given.
        about: String,
        title: String,
        text: String,
        tags: Vec<String>,
        links: Vec<AskedLink>,
    },
    /// The notes it asks to see, by uid.
    Read(Vec<String>),
    Handoff(String),
    /// What the seat keeps for itself.
    Memory(String),
}

/// A thing that will not do by itself, while the others stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refused {
    pub kind: &'static str,
    pub why: &'static str,
}

/// The things of one block, in order: each to be looked at, or refused by itself.
pub type Items = Vec<Result<Item, Refused>>;

/// What was in an answer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Taken {
    /// The answer without the blocks that carry one of the seat's codes.
    pub shown: String,
    /// For each code that was used, by its place in the list given: what came with it, or why
    /// all of it is refused.
    pub got: Vec<(usize, Result<Items, &'static str>)>,
    /// Blocks with the code of a conversation that a later one in the answer took the place of: the
    /// seat is told that only the last counted.
    pub older: usize,
    /// Blocks that look like a hand-in and carry no code of this seat's: to be written down, not
    /// answered.
    pub strange: usize,
}

/// A code as aib draws it.
pub fn code_ok(c: &str) -> bool {
    c.len() == CODE_LEN
        && c.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// Take what is handed in out of an answer. `codes`: those aib gave out and keeps.
pub fn take(a: &Answer<'_>, codes: &[Code<'_>]) -> Taken {
    let blocks = blocks(a.text);
    let mine = |b: &Block<'_>| {
        let word = code_of(b.inside)?;
        codes
            .iter()
            .position(|c| code_ok(c.code()) && c.code() == word && c.seat() == a.seat)
    };
    let mut out = Taken::default();
    let mut found: Vec<(usize, Block<'_>)> = Vec::new();
    for b in blocks {
        match mine(&b) {
            Some(c) => found.push((c, b)),
            None => out.strange += usize::from(code_of(b.inside).is_some()),
        }
    }

    // what is left when they are taken out, and where the seat's last own words end
    let mut at = 0;
    let mut words_end = 0;
    for (_, b) in &found {
        out.shown.push_str(&a.text[at..b.from]);
        if !a.text[at..b.from].trim().is_empty() {
            words_end = b.from;
        }
        at = b.to;
    }
    out.shown.push_str(&a.text[at..]);
    if !a.text[at..].trim().is_empty() {
        words_end = a.text.len();
    }
    if !found.is_empty() {
        out.shown.truncate(out.shown.trim_end().len());
    }

    for (n, c) in codes.iter().enumerate() {
        let of: Vec<&Block<'_>> = found
            .iter()
            .filter(|(m, _)| *m == n)
            .map(|(_, b)| b)
            .collect();
        let Some(last) = of.last() else {
            continue;
        };
        if matches!(c, Code::Talk { .. }) {
            out.older += of.len() - 1;
        }
        let got = if !a.whole {
            Err("draft_answer_cut")
        } else if !last.closed {
            Err("draft_not_closed")
        } else {
            match c {
                Code::Letter { turn, .. } if *turn != a.turn => Err("draft_code_over"),
                Code::Letter { used: true, .. } => Err("draft_code_used"),
                Code::Letter { .. } if of.len() > 1 => Err("draft_twice"),
                _ if last.from < words_end => Err("draft_not_last"),
                Code::Letter { .. } => items(last.inside, c.code(), With::Letter),
                Code::Talk { .. } => items(last.inside, c.code(), With::Talk),
            }
        };
        out.got.push((n, got));
    }
    out
}

/// A fenced json block that stands by itself.
struct Block<'a> {
    from: usize,
    to: usize,
    inside: &'a str,
    closed: bool,
}

/// The json blocks that start at the very beginning of a line and are inside no other block, in
/// order. The last may be one that never closes.
fn blocks(text: &str) -> Vec<Block<'_>> {
    let mut out = Vec::new();
    /// The block we are in: its mark and length, and where a json one and its inside start.
    struct Open {
        mark: u8,
        len: usize,
        json: Option<(usize, usize)>,
    }
    let mut open: Option<Open> = None;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let (from, to) = (at, at + line.len());
        at = to;
        let l = line.trim_end();
        let indent = l.len() - l.trim_start_matches(' ').len();
        let l = &l[indent..];
        let mark = l.bytes().next().unwrap_or(0);
        let len = l.bytes().take_while(|b| *b == mark).count();
        let fence = matches!(mark, b'`' | b'~') && len >= 3 && indent < 4;
        match &open {
            Some(o) => {
                // the closing marks stand in a line of their own
                if fence && o.mark == mark && len >= o.len && len == l.len() {
                    if let Some((start, inside)) = o.json {
                        out.push(Block {
                            from: start,
                            to,
                            inside: &text[inside..from],
                            closed: true,
                        });
                    }
                    open = None;
                }
            }
            None if fence && !(mark == b'`' && l[len..].contains('`')) => {
                let json = indent == 0 && mark == b'`' && l[len..].trim() == "json";
                open = Some(Open {
                    mark,
                    len,
                    json: json.then_some((from, to)),
                });
            }
            None => {}
        }
    }
    if let Some((start, inside)) = open.and_then(|o| o.json) {
        out.push(Block {
            from: start,
            to: text.len(),
            inside: &text[inside..],
            closed: false,
        });
    }
    out
}

/// The code a block carries. One that does not read is looked through for it, so that it can be
/// told apart from a block that has nothing to do with aib.
fn code_of(inside: &str) -> Option<String> {
    let at = inside.find("\"aib\"")?;
    if !inside.trim_start().starts_with('{') {
        return None;
    }
    if let Ok(Strict(v)) = serde_json::from_str(inside) {
        return v.get("aib")?.as_str().map(str::to_string);
    }
    let s = inside[at + 5..].trim_start().strip_prefix(':')?;
    let s = s.trim_start().strip_prefix('"')?;
    s.split('"').next().map(str::to_string)
}

fn items(block: &str, code: &str, with: With) -> Result<Items, &'static str> {
    if block.len() > BLOCK_MAX {
        return Err("draft_too_large");
    }
    let Strict(v) = serde_json::from_str(block).map_err(|_| "draft_not_json")?;
    let Value::Object(mut top) = v else {
        return Err("draft_shape");
    };
    let same = top.remove("aib") == Some(Value::from(code));
    if !same || top.remove("v") != Some(Value::from(VERSION)) {
        return Err("draft_shape");
    }
    let Some(Value::Array(list)) = top.remove("items") else {
        return Err("draft_shape");
    };
    if !top.is_empty() {
        return Err("draft_shape");
    }
    if list.len() > ITEMS_MAX {
        return Err("draft_too_many");
    }
    let mut out: Items = Vec::new();
    for i in list {
        let Value::Object(mut i) = i else {
            return Err("draft_shape");
        };
        let word = text(&mut i, "kind")?;
        let (kind, of) = KINDS
            .into_iter()
            .find(|(k, _)| *k == word)
            .ok_or("draft_kind_unknown")?;
        if of != with {
            return Err("draft_kind_not_with_this_code");
        }
        out.push(one(kind, &mut i)?);
        if !i.is_empty() {
            return Err("draft_shape");
        }
    }
    // one hand-over and one memory at a time, and so many notes to see in all: with more, nobody
    // knows which is meant
    let count = |f: &dyn Fn(&Item) -> usize| out.iter().flatten().map(f).sum::<usize>();
    let over = [
        (
            "handoff",
            count(&|i| usize::from(matches!(i, Item::Handoff(_)))) > 1,
        ),
        (
            "memory",
            count(&|i| usize::from(matches!(i, Item::Memory(_)))) > 1,
        ),
        (
            "read",
            count(&|i| if let Item::Read(u) = i { u.len() } else { 0 }) > READ_MAX,
        ),
    ];
    for i in &mut out {
        let kind = match i {
            Ok(Item::Handoff(_)) => "handoff",
            Ok(Item::Memory(_)) => "memory",
            Ok(Item::Read(_)) => "read",
            _ => continue,
        };
        if over.contains(&(kind, true)) {
            *i = Err(Refused {
                kind,
                why: "draft_more_than_may_be",
            });
        }
    }
    Ok(out)
}

/// One thing of a known kind: its fields taken out of `i`. An error is of the shape, for all.
fn one(
    kind: &'static str,
    i: &mut Map<String, Value>,
) -> Result<Result<Item, Refused>, &'static str> {
    let (item, len, max) = match kind {
        "note" => {
            let words = text(i, "text")?;
            let len = words.len();
            let note = Item::Note {
                about: text(i, "type")?,
                title: text(i, "title")?,
                text: words,
                tags: list(i, "tags", |v| match v {
                    Value::String(s) => Ok(s),
                    _ => Err("draft_shape"),
                })?,
                links: list(i, "links", link)?,
            };
            (note, len, crate::note_fmt_body::TEXT_MAX)
        }
        "read" => {
            let uids = list(i, "uids", |v| match v {
                Value::String(s) => Ok(s),
                _ => Err("draft_shape"),
            })?;
            (Item::Read(uids), 1, 1)
        }
        "handoff" | "memory" => {
            let words = text(i, "text")?;
            let len = words.len();
            let item = if kind == "handoff" {
                Item::Handoff
            } else {
                Item::Memory
            };
            (item(words), len, LONG_MAX)
        }
        _ => return Err("draft_kind_not_ready"),
    };
    Ok(if len > max {
        Err(Refused {
            kind,
            why: "draft_text_too_large",
        })
    } else {
        Ok(item)
    })
}

/// A field that has to be there, and be words.
fn text(i: &mut Map<String, Value>, key: &str) -> Result<String, &'static str> {
    match i.remove(key) {
        Some(Value::String(s)) => Ok(s),
        _ => Err("draft_shape"),
    }
}

/// A list that may be left out.
fn list<T>(
    i: &mut Map<String, Value>,
    key: &str,
    each: fn(Value) -> Result<T, &'static str>,
) -> Result<Vec<T>, &'static str> {
    match i.remove(key) {
        None => Ok(Vec::new()),
        Some(Value::Array(v)) => v.into_iter().map(each).collect(),
        Some(_) => Err("draft_shape"),
    }
}

fn link(v: Value) -> Result<AskedLink, &'static str> {
    let Value::Object(mut m) = v else {
        return Err("draft_shape");
    };
    let l = AskedLink {
        to: text(&mut m, "to")?,
        rel: text(&mut m, "rel")?,
        why: text(&mut m, "why")?,
    };
    m.is_empty().then_some(l).ok_or("draft_shape")
}

/// Json in which no object has a key twice: which of the two counts is for no reader to pick.
struct Strict(Value);

impl<'de> Deserialize<'de> for Strict {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Strict;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("json")
            }
            fn visit_unit<E>(self) -> Result<Strict, E> {
                Ok(Strict(Value::Null))
            }
            fn visit_bool<E>(self, v: bool) -> Result<Strict, E> {
                Ok(Strict(v.into()))
            }
            fn visit_u64<E>(self, v: u64) -> Result<Strict, E> {
                Ok(Strict(v.into()))
            }
            fn visit_i64<E>(self, v: i64) -> Result<Strict, E> {
                Ok(Strict(v.into()))
            }
            fn visit_f64<E>(self, v: f64) -> Result<Strict, E> {
                Ok(Strict(v.into()))
            }
            fn visit_str<E>(self, v: &str) -> Result<Strict, E> {
                Ok(Strict(v.into()))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Strict, A::Error> {
                let mut out = Vec::new();
                while let Some(Strict(v)) = a.next_element()? {
                    out.push(v);
                }
                Ok(Strict(Value::Array(out)))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Strict, A::Error> {
                let mut out = Map::new();
                while let Some(k) = a.next_key::<String>()? {
                    let Strict(v) = a.next_value()?;
                    if out.insert(k, v).is_some() {
                        return Err(A::Error::custom("a key twice"));
                    }
                }
                Ok(Strict(Value::Object(out)))
            }
        }
        d.deserialize_any(V)
    }
}
