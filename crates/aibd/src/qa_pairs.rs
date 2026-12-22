//! 問答: the person's question and the seat's answer to it, kept as a pair (Andy 12-17; 9ad07
//! DESIGN-qa-pair r6; 18992 DESIGN-qa-pair-aibd r4; afb95 REVIEW-qa-pair-aibd-r0 + appendix 1).
//!
//! - **A question** is a text the person typed to a seat on the built-in page in this pairing
//!   (`seat_input`), or a pending card the person pressed ([`Source::Card`]). The writer says so
//!   with the write itself ([`crate::sessions::Sessions::write_input_as`], afb95 appendix 1 L1:
//!   a parameter, never a mark left for whoever writes next); a write that fails leaves nothing.
//! - **The answer** is what the seat's turns say until the person asks again: the first turn end
//!   makes the pair `answered`, a later one replaces the answer (`turn_n` counts them). A write
//!   to the seat that is not the person's (a seat's letter, a relay, aibd's own first line)
//!   freezes the pair first: the turn it starts is not an answer to the person.
//! - **Kept** in one file in aibd's data folder ([`FILE`]), owner only, written whole and put in
//!   place by a rename ([`crate::platform::write_private_file`]); no table, no migration. A
//!   text that looks like a password or a token is not kept (`chat_keep::secretish`). Neither
//!   texts nor paths are logged; the event ([`EVENT`]) carries the id, the seat and the state.
//! - **Cards** (commit 1): the pictures, files and links a pair names, as text. A file is looked
//!   at only under `<home>/.ez2-aib/pending` (afb95 L2), never aibd's own folder; a picture the
//!   person attached is the person's own. A link is shown exactly as it would be fetched (query
//!   and fragment taken off, the host in punycode: appendix 1 N1); nothing here looks a name up
//!   or connects anywhere.
//! - **Outline**: taken from the answer by rule, never by a model: its first sentence, then
//!   headings, list items, bold, a table's first column; code fences skipped; at most
//!   [`OUTLINE_MAX`] points of [`POINT_MAX`] characters.
//! - The built-in page in this pairing only; a seat token is refused (`page_only`).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

pub const LIST: &str = "qa_list";
pub const PIN: &str = "qa_pin";
pub const DELETE: &str = "qa_delete";
/// Every act of this module (a seat token is refused all of them).
pub const ACTS: [&str; 3] = [LIST, PIN, DELETE];
/// The file, in aibd's data folder.
pub const FILE: &str = "qa-pairs.json";
/// Pairs kept for one seat at most; one more is not made (`full`), none is dropped unasked.
pub const SEAT_MAX: usize = 500;
/// Pairs kept in all at most.
pub const ALL_MAX: usize = 5000;
/// A question's or an answer's length kept at most (bytes); the rest is cut and said so.
pub const TEXT_MAX: usize = 64 * 1024;
/// Pairs one `qa_list` gives at most, and by default.
pub const LIST_MAX: usize = 50;
pub const LIST_DEFAULT: usize = 20;
/// A search's length at most (characters).
pub const Q_MAX: usize = 200;
/// Outline points at most, and each one's length (characters, never bytes).
pub const OUTLINE_MAX: usize = 5;
pub const POINT_MAX: usize = 12;
/// Link cards one pair has at most (afb95 L1); more links stay text.
pub const LINKS_MAX: usize = 3;
/// Cards one pair has at most.
pub const CARDS_MAX: usize = 12;
/// A link longer than this is not shown whole on the card, and gets no preview (N1).
pub const URL_SHOWN_MAX: usize = 120;
/// The event a change gives: `{id, seat, state}`, no text.
pub const EVENT: &str = "qa.changed";

/// Why an act was refused: status, code, message (the message never quotes a text).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused(pub u16, pub &'static str, pub &'static str);

fn bad(m: &'static str) -> Refused {
    Refused(400, "invalid_request", m)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// The person typed it in the chat box.
    Input,
    /// The person pressed a pending card.
    Card,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Asked,
    Answered,
    Superseded,
    NoAnswer,
}

impl State {
    fn word(self) -> &'static str {
        match self {
            State::Asked => "asked",
            State::Answered => "answered",
            State::Superseded => "superseded",
            State::NoAnswer => "no_answer",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Q,
    A,
}

/// A question as the write to the seat carries it: the person's own words, and the whole text
/// that was written (attachment lines too), which the cards are read from.
#[derive(Debug, Clone)]
pub struct Ask {
    pub source: Source,
    pub words: String,
    pub full: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Card {
    Image {
        sha: Option<String>,
        name: String,
        w: Option<u32>,
        h: Option<u32>,
        bytes: Option<u64>,
        from: Side,
    },
    File {
        path: String,
        name: String,
        ext: String,
        bytes: Option<u64>,
        in_scope: bool,
        thumb_sha: Option<String>,
        from: Side,
    },
    Link {
        url: String,
        host: String,
        shown_whole: bool,
        can_preview: bool,
        preview: Option<Value>,
        from: Side,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Pair {
    id: String,
    seat: String,
    source: Source,
    asked_at: String,
    q: String,
    #[serde(default)]
    q_added: u32,
    #[serde(default)]
    attach_only: bool,
    a: Option<String>,
    answered_at: Option<String>,
    #[serde(default)]
    turn_n: u32,
    state: State,
    #[serde(default)]
    frozen: bool,
    no_answer_why: Option<String>,
    #[serde(default)]
    q_cut: bool,
    #[serde(default)]
    a_cut: bool,
    #[serde(default)]
    q_secret: bool,
    #[serde(default)]
    a_secret: bool,
    #[serde(default)]
    pinned: bool,
    #[serde(default)]
    outline: Vec<String>,
    #[serde(default)]
    cards: Vec<Card>,
    /// Another's words went into the same turn (b58db / 9ad07 12-18): a letter written into the
    /// turn under way, or the pair asked inside a turn another's write started. Its answer may
    /// answer the letter as much as the person (the page: 「可能已在這則回答」).
    #[serde(default)]
    mixed: bool,
    /// How many letters were written into its turns while it was open (afb95 L1).
    #[serde(default)]
    letters_in_turn: u32,
    /// Who answered, as that seat was when its turn wrote the answer (the owner 12-18:
    /// 「問答 也要帶出 回答的 當時席位是誰」). Display only (afb95 REVIEW-r45-qa-AB B4): it never
    /// decides who may see or change anything, nor whose work a thing is; only [`view`] reads
    /// it (a_seats_answer_carries_who_answered_then checks this file's source). Absent on a
    /// pair answered before r45, never filled in later; an r44 aibd reads the file and drops it
    /// when it writes the file again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    by: Option<By>,
}

/// [`Pair::by`]: `code` is the identity, `name` and `model` are hints (afb95 B2, B3).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct By {
    seat: String,
    code: String,
    name: String,
    provider: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    at: String,
}

/// A seat as it is now: its code, display name and provider ([`QaPairs::set_who`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Who {
    pub code: String,
    pub name: String,
    pub provider: String,
}

/// How aibd tells who a seat is now (`None`: no such seat).
pub type WhoOf = Arc<dyn Fn(&str) -> Option<Who> + Send + Sync>;

/// [`By::name`]'s most characters; a longer one is cut and ends in `…` (afb95 B2).
pub const BY_NAME_MAX: usize = 40;

/// A character a name loses (afb95 B1, the class of the page's toolPlain): every Cc and Cf, and
/// the line and paragraph separators.
fn name_drops(c: char) -> bool {
    c.is_control()
        || crate::skills_page::is_invisible(c)
        || matches!(c,
            '\u{0600}'..='\u{0605}'
            | '\u{06DD}'
            | '\u{070F}'
            | '\u{0890}'..='\u{0891}'
            | '\u{08E2}'
            | '\u{206A}'..='\u{206F}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{110BD}'
            | '\u{110CD}'
            | '\u{13430}'..='\u{1343F}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}')
}

/// A seat's name as [`By`] keeps it: the characters [`name_drops`] are gone, at most
/// [`BY_NAME_MAX`] kept, a cut marked with `…`.
pub fn by_name(name: &str) -> String {
    let kept: Vec<char> = name.chars().filter(|c| !name_drops(*c)).collect();
    let mut out: String = kept.iter().take(BY_NAME_MAX).collect();
    if kept.len() > BY_NAME_MAX {
        out.push('…');
    }
    out
}

#[derive(Debug, Default, Serialize, Deserialize, PartialEq)]
struct Doc {
    version: u32,
    /// Oldest first.
    #[serde(default)]
    pairs: Vec<Pair>,
    /// Each seat's pair that still takes the answers of its turns.
    #[serde(default)]
    open: BTreeMap<String, String>,
}

/// What a write to the seat changed before it was written; given back when the write fails
/// (appendix 1 L1: a failed write leaves nothing).
#[derive(Debug, Clone, PartialEq)]
pub enum Undo {
    /// A new pair was made; the seat's open pair before it, and its state then.
    Made {
        seat: String,
        id: String,
        before: Option<(String, State)>,
    },
    /// The words were added to the open pair (a text typed into the turn under way).
    Added { id: String, q: String, q_added: u32 },
    /// A write not the person's froze the open pair.
    Froze {
        seat: String,
        id: String,
        state: State,
        why: Option<String>,
    },
    /// A letter went into the turn under way: the open pair was marked mixed.
    Mixed {
        id: String,
        mixed: bool,
        letters_in_turn: u32,
    },
    /// Nothing was changed.
    Nothing,
}

/// What the list reads of the rest of aibd.
pub trait Look {
    /// The seat's display name now and whether it is archived (`None`: no such seat).
    fn seat(&self, seat: &str) -> Option<(String, bool)>;
    /// The seat has a session running now.
    fn live(&self, seat: &str) -> bool;
}

/// The pairs of one aibd.
pub struct QaPairs {
    dir: PathBuf,
    pending: Option<PathBuf>,
    doc: Mutex<Option<Doc>>,
    /// Each seat's last words in its turn under way, and whether that turn failed (codex says
    /// so in its turn's end).
    said: Mutex<HashMap<String, (String, bool)>>,
    /// Each seat's model in its turn under way, as its transcript says (claude's assistant
    /// lines); none when it says none.
    models: Mutex<HashMap<String, String>>,
    events: Option<std::sync::Arc<aib_store::Store>>,
    who: OnceLock<WhoOf>,
}

impl QaPairs {
    /// `dir`: aibd's data folder; `pending`: the one folder file cards look into.
    pub fn new(
        dir: &Path,
        pending: Option<PathBuf>,
        events: Option<std::sync::Arc<aib_store::Store>>,
    ) -> Self {
        QaPairs {
            dir: dir.to_path_buf(),
            pending,
            doc: Mutex::new(None),
            said: Mutex::new(HashMap::new()),
            models: Mutex::new(HashMap::new()),
            events,
            who: OnceLock::new(),
        }
    }

    /// How aibd tells who a seat is (once; the server sets it). Unset: answers carry no `by`.
    pub fn set_who(&self, f: WhoOf) {
        let _ = self.who.set(f);
    }

    fn path(&self) -> PathBuf {
        self.dir.join(FILE)
    }

    /// `f` on the file's pairs (read once, kept); written back when `f` says it changed them.
    /// A file that cannot be read is left as it is and nothing is done.
    fn with<R>(&self, f: impl FnOnce(&mut Doc) -> (R, bool)) -> Result<R, Refused> {
        let mut g = self.doc.lock().unwrap_or_else(|e| e.into_inner());
        if g.is_none() {
            *g = Some(load(&self.path())?);
        }
        let d = g.as_mut().ok_or(Refused(500, "internal", "not read"))?;
        let (r, changed) = f(d);
        if changed {
            save(&self.path(), d)?;
        }
        Ok(r)
    }

    fn emit(&self, id: &str, seat: &str, state: &str) {
        let Some(store) = &self.events else {
            return;
        };
        let Ok(event_id) = crate::sessions::new_id("ev_") else {
            return;
        };
        let e = aib_store::NewEvent {
            event_id: event_id.clone(),
            aggregate_type: "qa".into(),
            aggregate_id: event_id,
            sequence: 1,
            event_type: EVENT.into(),
            correlation_id: None,
            occurred_at: crate::sessions::now_rfc3339(),
            payload: json!({"id": id, "seat": seat, "state": state}),
        };
        let _ = store.append(vec![e]);
    }

    /// The person's text is about to be written to `seat`. `fresh`: it starts a turn (the seat
    /// was not in one); else it goes into the turn under way and is added to the open pair.
    /// Done before the write, so a turn that ends before the write returns finds it; given
    /// back with [`QaPairs::undo`] when the write fails.
    pub fn asked(&self, seat: &str, ask: &Ask, fresh: bool) -> Undo {
        let home = home_dir();
        let pending = self.pending.clone();
        let r = self.with(|d| {
            let words = ask.words.trim();
            let secret = crate::chat_keep::secretish(words);
            let (q, q_cut) = if secret {
                (String::new(), false)
            } else {
                cut(words)
            };
            if !fresh {
                if let Some(p) = d
                    .open
                    .get(seat)
                    .cloned()
                    .and_then(|id| d.pairs.iter_mut().find(|p| p.id == id))
                    .filter(|p| !p.frozen)
                {
                    let undo = Undo::Added {
                        id: p.id.clone(),
                        q: p.q.clone(),
                        q_added: p.q_added,
                    };
                    if !q.is_empty() {
                        let mut joined = format!("{}\n{}", p.q, q);
                        if joined.len() > TEXT_MAX {
                            joined = cut(&joined).0;
                            p.q_cut = true;
                        }
                        p.q = joined;
                    }
                    p.q_added += 1;
                    p.q_secret |= secret;
                    return ((undo, Some((p.id.clone(), p.state))), true);
                }
            }
            let mine = d.pairs.iter().filter(|p| p.seat == seat).count();
            if mine >= SEAT_MAX || d.pairs.len() >= ALL_MAX {
                return ((Undo::Nothing, None), false);
            }
            let Ok(id) = crate::sessions::new_id("qa_") else {
                return ((Undo::Nothing, None), false);
            };
            let before = d.open.get(seat).cloned().and_then(|old| {
                let p = d.pairs.iter_mut().find(|p| p.id == old)?;
                let was = p.state;
                if p.state == State::Asked {
                    p.state = State::Superseded;
                }
                Some((old, was))
            });
            let mut cards = Vec::new();
            if !secret {
                cards_of(
                    &ask.full,
                    Side::Q,
                    pending.as_deref(),
                    home.as_deref(),
                    &mut cards,
                );
            }
            let attach_only = words.is_empty() && ask.full.trim() != words;
            d.pairs.push(Pair {
                id: id.clone(),
                seat: seat.to_owned(),
                source: ask.source,
                asked_at: crate::sessions::now_rfc3339(),
                q,
                q_added: 0,
                attach_only,
                a: None,
                answered_at: None,
                turn_n: 0,
                state: State::Asked,
                frozen: false,
                no_answer_why: None,
                q_cut,
                a_cut: false,
                q_secret: secret,
                a_secret: false,
                pinned: false,
                outline: Vec::new(),
                cards,
                // asked inside a turn another's write started (the person's own turn has its
                // pair open)
                mixed: !fresh,
                letters_in_turn: 0,
                by: None,
            });
            d.open.insert(seat.to_owned(), id.clone());
            let undo = Undo::Made {
                seat: seat.to_owned(),
                id: id.clone(),
                before,
            };
            ((undo, Some((id, State::Asked))), true)
        });
        match r {
            Ok((undo, changed)) => {
                if let Some((id, state)) = changed {
                    self.emit(&id, seat, state.word());
                }
                undo
            }
            Err(_) => Undo::Nothing,
        }
    }

    /// A write to `seat` that is not the person's. `fresh`: it starts a turn (the seat was not
    /// in one): the open pair takes no more answers (that turn is not an answer to the person),
    /// and a pair still asked has no answer. Written into a turn under way it starts none: that
    /// turn's end still answers the open pair (9ad07 12-18: a letter delivered into the owner's
    /// turn froze the pair as other_write and dropped the answer), which is marked mixed and
    /// counts the letter.
    pub fn other_writes(&self, seat: &str, fresh: bool) -> Undo {
        if !fresh {
            return self.letter_in_turn(seat);
        }
        let r = self.with(|d| {
            let Some(id) = d.open.remove(seat) else {
                return (None, false);
            };
            let Some(p) = d.pairs.iter_mut().find(|p| p.id == id) else {
                return (None, true);
            };
            let undo = Undo::Froze {
                seat: seat.to_owned(),
                id: id.clone(),
                state: p.state,
                why: p.no_answer_why.clone(),
            };
            p.frozen = true;
            if p.state == State::Asked {
                p.state = State::NoAnswer;
                p.no_answer_why = Some("other_write".into());
            }
            (Some((undo, id, p.state)), true)
        });
        match r {
            Ok(Some((undo, id, state))) => {
                self.emit(&id, seat, state.word());
                undo
            }
            _ => Undo::Nothing,
        }
    }

    /// A letter written into `seat`'s turn under way: its open pair, if any, is mixed.
    fn letter_in_turn(&self, seat: &str) -> Undo {
        let r = self.with(|d| {
            let Some(p) = d
                .open
                .get(seat)
                .cloned()
                .and_then(|id| d.pairs.iter_mut().find(|p| p.id == id))
                .filter(|p| !p.frozen)
            else {
                return (None, false);
            };
            let undo = Undo::Mixed {
                id: p.id.clone(),
                mixed: p.mixed,
                letters_in_turn: p.letters_in_turn,
            };
            p.mixed = true;
            p.letters_in_turn = p.letters_in_turn.saturating_add(1);
            (Some((undo, p.id.clone(), p.state)), true)
        });
        match r {
            Ok(Some((undo, id, state))) => {
                self.emit(&id, seat, state.word());
                undo
            }
            _ => Undo::Nothing,
        }
    }

    /// The write that [`QaPairs::asked`] or [`QaPairs::other_writes`] was for failed: put
    /// everything back as it was.
    pub fn undo(&self, u: &Undo) {
        let _ = self.with(|d| match u {
            Undo::Nothing => ((), false),
            Undo::Made { seat, id, before } => {
                d.pairs.retain(|p| &p.id != id);
                d.open.remove(seat);
                if let Some((old, was)) = before {
                    if let Some(p) = d.pairs.iter_mut().find(|p| &p.id == old) {
                        p.state = *was;
                    }
                    d.open.insert(seat.clone(), old.clone());
                }
                ((), true)
            }
            Undo::Added { id, q, q_added } => {
                if let Some(p) = d.pairs.iter_mut().find(|p| &p.id == id) {
                    p.q = q.clone();
                    p.q_added = *q_added;
                }
                ((), true)
            }
            Undo::Mixed {
                id,
                mixed,
                letters_in_turn,
            } => {
                if let Some(p) = d.pairs.iter_mut().find(|p| &p.id == id) {
                    p.mixed = *mixed;
                    p.letters_in_turn = *letters_in_turn;
                }
                ((), true)
            }
            Undo::Froze {
                seat,
                id,
                state,
                why,
            } => {
                if let Some(p) = d.pairs.iter_mut().find(|p| &p.id == id) {
                    p.frozen = false;
                    p.state = *state;
                    p.no_answer_why = why.clone();
                    d.open.insert(seat.clone(), id.clone());
                }
                ((), true)
            }
        });
    }

    /// A stdout line of `seat`'s session: its words in the turn under way are kept (a Claude
    /// `assistant` text, a codex `agentMessage`), and a codex turn that failed is noted. No
    /// file, no event.
    pub fn heard(&self, seat: &str, line: &[u8], cut_line: bool) {
        if cut_line {
            return;
        }
        let claude = contains(line, br#""type":"assistant""#);
        let codex_said = contains(line, br#""agentMessage""#);
        let codex_end = contains(line, br#""turn/completed""#);
        if !(claude || codex_said || codex_end) {
            return;
        }
        let Ok(v) = serde_json::from_slice::<Value>(line) else {
            return;
        };
        let mut said = self.said.lock().unwrap_or_else(|e| e.into_inner());
        if v.get("type").and_then(Value::as_str) == Some("assistant") {
            // a hint (afb95 B3): kept only in the model words' own form, else none
            if let Some(m) = v
                .pointer("/message/model")
                .and_then(Value::as_str)
                .filter(|m| crate::model_live::value_ok(m))
            {
                self.models
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(seat.to_owned(), m.to_owned());
            }
            let text = claude_text(&v);
            if !text.is_empty() {
                said.insert(seat.to_owned(), (text, false));
            }
            return;
        }
        match v.get("method").and_then(Value::as_str) {
            Some("item/completed")
                if v.pointer("/params/item/type").and_then(Value::as_str)
                    == Some("agentMessage") =>
            {
                let text = v
                    .pointer("/params/item/text")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if !text.is_empty() {
                    said.insert(seat.to_owned(), (text.to_owned(), false));
                }
            }
            Some("turn/completed") => {
                let failed = v.pointer("/params/turn/status").and_then(Value::as_str)
                    == Some("failed")
                    || v.pointer("/params/turn/error")
                        .is_some_and(|e| !e.is_null());
                if failed {
                    said.entry(seat.to_owned()).or_default().1 = true;
                }
            }
            _ => {}
        }
    }

    /// `seat`'s turn ended. `result`: Claude's `result` line (with `cut` as read); `None` for
    /// codex, whose answer is its turn's last `agentMessage`. The open pair takes the answer.
    pub fn turn_ended(&self, seat: &str, result: Option<&[u8]>, cut_line: bool) {
        let (last, failed) = self
            .said
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(seat)
            .unwrap_or_default();
        let (text, failed, a_cut) = match result {
            Some(line) if !cut_line => match crate::reply_back::error_of(line) {
                Some(_) => (None, true, false),
                None => (
                    crate::reply_back::answer_of(line).or((!last.is_empty()).then_some(last)),
                    false,
                    false,
                ),
            },
            // a result line cut at the reader's cap: the last whole words of the turn
            Some(_) => ((!last.is_empty()).then_some(last), false, true),
            None => ((!last.is_empty()).then_some(last), failed, false),
        };
        let model = self
            .models
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(seat);
        let who = self.who.get().and_then(|f| f(seat));
        let home = home_dir();
        let pending = self.pending.clone();
        let r = self.with(|d| {
            let Some(id) = d.open.get(seat).cloned() else {
                return (None, false);
            };
            let Some(p) = d.pairs.iter_mut().find(|p| p.id == id && !p.frozen) else {
                return (None, false);
            };
            let Some(text) = text else {
                if failed && p.state == State::Asked {
                    p.state = State::NoAnswer;
                    p.no_answer_why = Some("failed".into());
                    d.open.remove(seat);
                    return (Some((id, State::NoAnswer)), true);
                }
                return (None, false);
            };
            let text = text.trim();
            let at = crate::sessions::now_rfc3339();
            p.turn_n += 1;
            p.answered_at = Some(at.clone());
            // the answer's seat as it is now; a later answer replaces it whole
            p.by = who.map(|w| By {
                seat: seat.to_owned(),
                code: w.code,
                name: by_name(&w.name),
                provider: w.provider,
                model,
                at,
            });
            p.state = State::Answered;
            p.no_answer_why = None;
            p.cards.retain(|c| card_side(c) == Side::Q);
            if crate::chat_keep::secretish(text) {
                p.a = None;
                p.a_secret = true;
                p.a_cut = false;
                p.outline = Vec::new();
            } else {
                let (a, long) = cut(text);
                p.outline = outline(&a);
                cards_of(
                    &a,
                    Side::A,
                    pending.as_deref(),
                    home.as_deref(),
                    &mut p.cards,
                );
                p.a = Some(a);
                p.a_secret = false;
                p.a_cut = long || a_cut;
            }
            (Some((id, State::Answered)), true)
        });
        if let Ok(Some((id, state))) = r {
            self.emit(&id, seat, state.word());
        }
    }

    /// `seat`'s session ended. `by`: why (`api` = a stop someone asked for: the pair still
    /// asked has no answer). Any other end (aibd stopping for a swap, the program exiting) keeps
    /// the pair asked: a session that comes back and ends its turn fills it; the list says the
    /// session is not running (the page shows 「沒等到答」, appendix 1 N2).
    pub fn session_ended(&self, seat: &str, by: &str) {
        self.said
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(seat);
        self.models
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(seat);
        if by != "api" {
            return;
        }
        let r = self.with(|d| {
            let Some(id) = d.open.get(seat).cloned() else {
                return (None, false);
            };
            let Some(p) = d.pairs.iter_mut().find(|p| p.id == id) else {
                return (None, false);
            };
            if p.state != State::Asked {
                return (None, false);
            }
            p.state = State::NoAnswer;
            p.no_answer_why = Some("stopped".into());
            d.open.remove(seat);
            (Some(id), true)
        });
        if let Ok(Some(id)) = r {
            self.emit(&id, seat, State::NoAnswer.word());
        }
    }

    /// One act of this module. The caller has checked the page (built-in page in this
    /// pairing).
    pub fn act(&self, kind: &str, body: &Value, look: &dyn Look) -> Result<Value, Refused> {
        match kind {
            LIST => self.list(body, look),
            PIN => self.pin(body),
            DELETE => self.delete(body),
            _ => Err(bad("not a qa act")),
        }
    }

    /// The seat's newest `n` questions with their answers, oldest first: what the person asked it
    /// from the built-in page, never other seats' letters. One that looked like it held a secret
    /// is left out.
    pub fn last_pairs(
        &self,
        seat: &str,
        n: usize,
    ) -> Result<Vec<(String, Option<String>)>, Refused> {
        self.with(|d| {
            let mut rows: Vec<_> = d
                .pairs
                .iter()
                .rev()
                .filter(|p| p.seat == seat && !p.q_secret && !p.a_secret)
                .take(n)
                .map(|p| (p.q.clone(), p.a.clone()))
                .collect();
            rows.reverse();
            (rows, false)
        })
    }

    fn list(&self, body: &Value, look: &dyn Look) -> Result<Value, Refused> {
        only(body, &["scope", "seat", "q", "limit", "before"])?;
        let all = match body.get("scope").and_then(Value::as_str) {
            Some("all") => true,
            Some("seat") => false,
            _ => return Err(bad("scope must be seat or all")),
        };
        let seat = match body.get("seat") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) if id_like(s) => Some(s.clone()),
            Some(_) => return Err(bad("bad seat")),
        };
        if !all && seat.is_none() {
            return Err(bad("scope seat needs seat"));
        }
        let q = match body.get("q") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) if s.chars().count() <= Q_MAX => {
                Some(s.trim().to_lowercase()).filter(|s| !s.is_empty())
            }
            Some(_) => return Err(bad("q must be text of at most 200 characters")),
        };
        let limit = match body.get("limit") {
            None | Some(Value::Null) => LIST_DEFAULT,
            Some(v) => match v.as_u64() {
                Some(n) if (1..=LIST_MAX as u64).contains(&n) => n as usize,
                _ => return Err(bad("limit must be 1 to 50")),
            },
        };
        let before = match body.get("before") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) if s.len() <= 40 => Some(s.clone()),
            Some(_) => return Err(bad("before must be a time")),
        };
        let (rows, count_seat, count_all) = self.with(|d| {
            // newest first (by the order they were made: two in one millisecond too), pinned
            // ones before the rest
            let mut rows: Vec<(usize, Pair)> = d
                .pairs
                .iter()
                .enumerate()
                .filter(|(_, p)| all || seat.as_deref() == Some(p.seat.as_str()))
                .filter(|(_, p)| before.as_deref().is_none_or(|b| p.asked_at.as_str() < b))
                .filter(|(_, p)| {
                    q.as_deref().is_none_or(|q| {
                        p.q.to_lowercase().contains(q)
                            || p.a.as_deref().is_some_and(|a| a.to_lowercase().contains(q))
                    })
                })
                .map(|(i, p)| (i, p.clone()))
                .collect();
            rows.sort_by(|(ia, a), (ib, b)| {
                b.pinned
                    .cmp(&a.pinned)
                    .then_with(|| b.asked_at.cmp(&a.asked_at))
                    .then_with(|| ib.cmp(ia))
            });
            let rows: Vec<Pair> = rows.into_iter().map(|(_, p)| p).collect();
            let count_seat = seat
                .as_deref()
                .map(|s| d.pairs.iter().filter(|p| p.seat == s).count());
            ((rows, count_seat, d.pairs.len()), false)
        })?;
        let more = rows.len() > limit;
        let mut names: HashMap<String, (String, bool)> = HashMap::new();
        let mut lives: HashMap<String, bool> = HashMap::new();
        let items: Vec<Value> = rows
            .into_iter()
            .take(limit)
            .map(|p| {
                let (name, archived) = names
                    .entry(p.seat.clone())
                    .or_insert_with(|| look.seat(&p.seat).unwrap_or((p.seat.clone(), true)))
                    .clone();
                let live = *lives
                    .entry(p.seat.clone())
                    .or_insert_with(|| look.live(&p.seat));
                view(&p, &name, archived, live)
            })
            .collect();
        Ok(json!({
            "items": items,
            "more": more,
            "count": {"seat": count_seat, "all": count_all},
            "full": {
                "seat": count_seat.map(|n| n >= SEAT_MAX),
                "all": count_all >= ALL_MAX,
            },
            "link_preview": false,
        }))
    }

    fn pin(&self, body: &Value) -> Result<Value, Refused> {
        only(body, &["id", "on"])?;
        let id = pair_id(body)?;
        let on = body
            .get("on")
            .and_then(Value::as_bool)
            .ok_or(bad("on must be true or false"))?;
        let found = self.with(|d| match d.pairs.iter_mut().find(|p| p.id == id) {
            Some(p) => {
                let changed = p.pinned != on;
                p.pinned = on;
                (true, changed)
            }
            None => (false, false),
        })?;
        if !found {
            return Err(Refused(404, "qa_not_found", "no such pair"));
        }
        Ok(json!({"ok": true, "id": id, "pinned": on}))
    }

    fn delete(&self, body: &Value) -> Result<Value, Refused> {
        only(body, &["id"])?;
        let id = pair_id(body)?;
        let gone = self.with(|d| {
            let Some(i) = d.pairs.iter().position(|p| p.id == id) else {
                return (None, false);
            };
            let p = d.pairs.remove(i);
            // a turn that ends after this never brings it back (b58db 「已刪除 × 輪結束」)
            if d.open.get(&p.seat) == Some(&p.id) {
                d.open.remove(&p.seat);
            }
            (Some(p.seat), true)
        })?;
        let Some(seat) = gone else {
            return Err(Refused(404, "qa_not_found", "no such pair"));
        };
        self.emit(&id, &seat, "deleted");
        Ok(json!({"ok": true, "id": id}))
    }
}

/// Whether `body` is one of this module's acts (a seat token is refused them).
pub fn is_act(body: &Value) -> bool {
    body.get("type")
        .and_then(Value::as_str)
        .is_some_and(|k| ACTS.contains(&k))
}

fn view(p: &Pair, name: &str, archived: bool, live: bool) -> Value {
    let mut v = json!({
        "id": p.id,
        "seat": p.seat,
        "seat_name": name,
        "archived": archived,
        "source": p.source,
        "asked_at": p.asked_at,
        "q": p.q,
        "q_added": p.q_added,
        "attach_only": p.attach_only,
        "a": p.a,
        "answered_at": p.answered_at,
        "turn_n": p.turn_n,
        "state": p.state,
        "frozen": p.frozen,
        "session_live": live,
        "no_answer_why": p.no_answer_why,
        "truncated": {"q": p.q_cut, "a": p.a_cut},
        "secret_withheld": {"q": p.q_secret, "a": p.a_secret},
        "pinned": p.pinned,
        "outline": p.outline,
        "cards": p.cards,
    });
    // absent = false / 0, so an older page reads the item as before
    if let Some(o) = v.as_object_mut() {
        if p.mixed {
            o.insert("mixed".into(), json!(true));
        }
        if p.letters_in_turn > 0 {
            o.insert("letters_in_turn".into(), json!(p.letters_in_turn));
        }
        if let Some(b) = &p.by {
            o.insert("by".into(), json!(b));
        }
    }
    v
}

fn load(path: &Path) -> Result<Doc, Refused> {
    let unreadable = Refused(
        500,
        "qa_unreadable",
        "the question and answer file cannot be read; it was left as it is",
    );
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Doc {
                version: 1,
                ..Doc::default()
            })
        }
        Err(e) => {
            // the file's name and why only, never what it holds
            tracing::warn!(file = FILE, error = %e.kind(), "qa-pairs unreadable: left as it is");
            return Err(unreadable);
        }
    };
    match serde_json::from_slice::<Doc>(&bytes) {
        Ok(d) if d.version == 1 => Ok(d),
        Ok(_) | Err(_) => {
            tracing::warn!(file = FILE, "qa-pairs not this format: left as it is");
            Err(unreadable)
        }
    }
}

fn save(path: &Path, d: &Doc) -> Result<(), Refused> {
    let bytes = serde_json::to_vec(d).map_err(|_| Refused(500, "internal", "not written"))?;
    crate::platform::write_private_file(path, &bytes).map_err(|_| {
        Refused(
            500,
            "internal",
            "the question and answer file was not written",
        )
    })
}

/// Only these keys (and `type`).
fn only(body: &Value, keys: &[&str]) -> Result<(), Refused> {
    let o = body.as_object().ok_or(bad("body must be a JSON object"))?;
    if o.keys().all(|k| k == "type" || keys.contains(&k.as_str())) {
        Ok(())
    } else {
        Err(bad("a key this act does not take"))
    }
}

fn id_like(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// `qa_` and 16 lowercase hex digits.
fn pair_id(body: &Value) -> Result<String, Refused> {
    body.get("id")
        .and_then(Value::as_str)
        .filter(|s| {
            s.strip_prefix("qa_").is_some_and(|h| {
                h.len() == 16 && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
            })
        })
        .map(str::to_owned)
        .ok_or(bad("id must be qa_ and 16 hex digits"))
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

/// A Claude `assistant` line's text parts, joined.
fn claude_text(v: &Value) -> String {
    let Some(parts) = v.pointer("/message/content").and_then(Value::as_array) else {
        return v
            .pointer("/message/content")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
    };
    parts
        .iter()
        .filter(|c| c.get("type").and_then(Value::as_str) == Some("text"))
        .filter_map(|c| c.get("text").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("\n")
}

/// At most [`TEXT_MAX`] bytes, on a character's edge; whether it was cut.
fn cut(t: &str) -> (String, bool) {
    if t.len() <= TEXT_MAX {
        return (t.to_owned(), false);
    }
    let mut end = TEXT_MAX;
    while !t.is_char_boundary(end) {
        end -= 1;
    }
    (t[..end].to_owned(), true)
}

fn card_side(c: &Card) -> Side {
    match c {
        Card::Image { from, .. } | Card::File { from, .. } | Card::Link { from, .. } => *from,
    }
}

fn home_dir() -> Option<PathBuf> {
    directories::BaseDirs::new().map(|b| b.home_dir().to_path_buf())
}

const IMAGE_EXT: [&str; 5] = ["png", "jpg", "jpeg", "webp", "gif"];
/// Characters that end a link or a path written in running text.
const ENDS: &[char] = &[
    ')', '(', '>', '<', ']', '[', '」', '『', '』', '「', '"', '\'', '，', '。', '、', '）', '（',
    '`', '|',
];

/// The cards `text` names, added to `out` (each once, links at most [`LINKS_MAX`] a pair).
fn cards_of(
    text: &str,
    side: Side,
    pending: Option<&Path>,
    home: Option<&Path>,
    out: &mut Vec<Card>,
) {
    for raw in text.split(|c: char| c.is_whitespace() || ENDS.contains(&c)) {
        if out.len() >= CARDS_MAX {
            return;
        }
        let tok = raw.trim_end_matches(['.', ',', ':', ';', '!', '?']);
        if tok.starts_with("https://") || tok.starts_with("http://") {
            let links = out
                .iter()
                .filter(|c| matches!(c, Card::Link { .. }))
                .count();
            if links >= LINKS_MAX {
                continue;
            }
            if let Some((url, host)) = link_shown(tok) {
                if out
                    .iter()
                    .any(|c| matches!(c, Card::Link { url: u, .. } if *u == url))
                {
                    continue;
                }
                let shown_whole = url.chars().count() <= URL_SHOWN_MAX;
                out.push(Card::Link {
                    url,
                    host,
                    shown_whole,
                    can_preview: false,
                    preview: None,
                    from: side,
                });
            }
            continue;
        }
        let Some(path) = path_of(tok, home) else {
            continue;
        };
        if out.iter().any(|c| match c {
            Card::File { path: p, .. } => p == tok,
            Card::Image { name, .. } => Some(name.as_str()) == file_name(&path).as_deref(),
            Card::Link { .. } => false,
        }) {
            continue;
        }
        let name = file_name(&path).unwrap_or_default();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let in_scope = pending.is_some_and(|r| under(&path, r));
        let picture = IMAGE_EXT.contains(&ext.as_str());
        // a picture the person attached is the person's own; anything else only in pending
        if picture && (side == Side::Q || in_scope) {
            out.push(Card::Image {
                sha: None,
                name,
                w: None,
                h: None,
                bytes: plain_len(&path),
                from: side,
            });
        } else {
            out.push(Card::File {
                path: tok.to_owned(),
                name,
                ext,
                bytes: if in_scope { plain_len(&path) } else { None },
                in_scope,
                thumb_sha: None,
                from: side,
            });
        }
    }
}

fn file_name(p: &Path) -> Option<String> {
    p.file_name().and_then(|n| n.to_str()).map(str::to_owned)
}

/// A token that is a path: absolute, `~/…`, or `X:\…`; no `.` / `..` part.
fn path_of(tok: &str, home: Option<&Path>) -> Option<PathBuf> {
    let p = if let Some(rest) = tok.strip_prefix("~/") {
        home?.join(rest)
    } else if tok.starts_with('/')
        || (tok.len() > 3
            && tok.as_bytes()[0].is_ascii_alphabetic()
            && tok.as_bytes().get(1..3) == Some(&b":\\"[..]))
    {
        PathBuf::from(tok)
    } else {
        return None;
    };
    let plain = p.components().all(|c| {
        !matches!(
            c,
            std::path::Component::CurDir | std::path::Component::ParentDir
        )
    });
    (plain && tok.len() > 2 && p.file_name().is_some()).then_some(p)
}

/// `p` is inside `root` (by parts, nothing resolved).
fn under(p: &Path, root: &Path) -> bool {
    p != root && p.starts_with(root)
}

/// A plain file's length, the link itself never followed (a link gives none).
fn plain_len(p: &Path) -> Option<u64> {
    let m = std::fs::symlink_metadata(p).ok()?;
    (m.is_file() && !m.file_type().is_symlink()).then_some(m.len())
}

/// A link as it would be fetched (afb95 N1 / appendix 1 N1): the scheme, the host lowercased
/// and in punycode, the path; query, fragment and any `user@` refused or taken off. The host
/// alone too.
pub fn link_shown(tok: &str) -> Option<(String, String)> {
    let (scheme, rest) = tok.split_once("://")?;
    if scheme != "https" && scheme != "http" {
        return None;
    }
    let rest = rest.split(['?', '#']).next().unwrap_or_default();
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let (name, port) = match authority.rsplit_once(':') {
        Some((n, p)) if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) => (n, Some(p)),
        _ => (authority, None),
    };
    let mut labels = Vec::new();
    for label in name.split('.') {
        if label.is_empty() {
            return None;
        }
        let l = label.to_lowercase();
        if l.is_ascii() {
            if !l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                return None;
            }
            labels.push(l);
        } else {
            labels.push(punycode(&l)?);
        }
    }
    let mut host = labels.join(".");
    if let Some(p) = port {
        host = format!("{host}:{p}");
    }
    let path = if path.is_empty() { "/" } else { path };
    Some((format!("{scheme}://{host}{path}"), host))
}

/// RFC 3492 punycode of one label, with `xn--` (IDNA's ASCII form; the label lowercased first).
pub fn punycode(label: &str) -> Option<String> {
    const BASE: u32 = 36;
    const TMIN: u32 = 1;
    const TMAX: u32 = 26;
    const SKEW: u32 = 38;
    const DAMP: u32 = 700;
    fn digit(d: u32) -> char {
        if d < 26 {
            char::from(b'a' + d as u8)
        } else {
            char::from(b'0' + (d - 26) as u8)
        }
    }
    fn adapt(delta: u32, num: u32, first: bool) -> u32 {
        let mut delta = if first { delta / DAMP } else { delta / 2 };
        delta += delta / num;
        let mut k = 0;
        while delta > ((BASE - TMIN) * TMAX) / 2 {
            delta /= BASE - TMIN;
            k += BASE;
        }
        k + (BASE - TMIN + 1) * delta / (delta + SKEW)
    }
    let cps: Vec<u32> = label.chars().map(u32::from).collect();
    let mut out: String = label.chars().filter(char::is_ascii).collect();
    let b = out.len() as u32;
    let mut h = b;
    if b > 0 {
        out.push('-');
    }
    let (mut n, mut delta, mut bias) = (128u32, 0u32, 72u32);
    let total = cps.len() as u32;
    while h < total {
        let m = *cps.iter().filter(|&&c| c >= n).min()?;
        delta = delta.checked_add((m - n).checked_mul(h + 1)?)?;
        n = m;
        for &c in &cps {
            if c < n {
                delta = delta.checked_add(1)?;
            }
            if c == n {
                let mut q = delta;
                let mut k = BASE;
                loop {
                    let t = if k <= bias {
                        TMIN
                    } else if k >= bias + TMAX {
                        TMAX
                    } else {
                        k - bias
                    };
                    if q < t {
                        break;
                    }
                    out.push(digit(t + (q - t) % (BASE - t)));
                    q = (q - t) / (BASE - t);
                    k += BASE;
                }
                out.push(digit(q));
                bias = adapt(delta, h + 1, h == b);
                delta = 0;
                h += 1;
            }
        }
        delta = delta.checked_add(1)?;
        n = n.checked_add(1)?;
    }
    Some(format!("xn--{out}"))
}

/// The outline of an answer, by rule (r6 §4; 39ac5 / aeb5c): ① its first sentence, then its
/// headings, list items, bold parts and a table's first column, in that order; code fences
/// skipped; each point once, at most [`OUTLINE_MAX`] of at most [`POINT_MAX`] characters.
pub fn outline(a: &str) -> Vec<String> {
    let (mut first, mut heads, mut items, mut bolds, mut cols) =
        (None, Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut fence, mut table_row) = (false, 0usize);
    for line in a.lines() {
        let t = line.trim();
        if t.starts_with("```") {
            fence = !fence;
            continue;
        }
        if fence || t.is_empty() {
            table_row = 0;
            continue;
        }
        if t.starts_with('|') {
            let sep = t.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '));
            if !sep {
                if table_row > 0 {
                    if let Some(cell) = t.trim_matches('|').split('|').next() {
                        cols.push(plain(cell));
                    }
                }
                table_row += 1;
            }
            continue;
        }
        table_row = 0;
        let hashes = t.chars().take_while(|c| *c == '#').count();
        if hashes > 0 && t[hashes..].starts_with(' ') {
            heads.push(plain(&t[hashes..]));
            continue;
        }
        if first.is_none() {
            first = Some(first_sentence(&plain(t)));
        }
        if let Some(item) = list_item(t) {
            items.push(plain(item));
        }
        let mut rest = t;
        while let Some(i) = rest.find("**") {
            let after = &rest[i + 2..];
            let Some(j) = after.find("**") else {
                break;
            };
            bolds.push(plain(&after[..j]));
            rest = &after[j + 2..];
        }
    }
    let mut out: Vec<String> = Vec::new();
    for p in first
        .into_iter()
        .chain(heads)
        .chain(items)
        .chain(bolds)
        .chain(cols)
    {
        let p: String = p.chars().take(POINT_MAX).collect();
        let p = p.trim().to_owned();
        if !p.is_empty() && !out.contains(&p) {
            out.push(p);
        }
        if out.len() == OUTLINE_MAX {
            break;
        }
    }
    out
}

fn list_item(t: &str) -> Option<&str> {
    if let Some(r) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
        return Some(r);
    }
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    (digits > 0 && t[digits..].starts_with(". ")).then(|| &t[digits + 2..])
}

/// Markdown marks taken off a point.
fn plain(t: &str) -> String {
    let t = list_item(t.trim()).unwrap_or(t.trim());
    t.replace("**", "").replace('`', "").trim().to_owned()
}

fn first_sentence(t: &str) -> String {
    let mut end = t.len();
    for (i, c) in t.char_indices() {
        if matches!(c, '。' | '！' | '？' | '!' | '?') {
            end = i;
            break;
        }
        if c == '.' && t[i + 1..].starts_with([' ', '\n']) {
            end = i;
            break;
        }
    }
    t[..end].trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct L;
    impl Look for L {
        fn seat(&self, seat: &str) -> Option<(String, bool)> {
            Some((format!("name of {seat}"), seat == "seat_gone"))
        }
        fn live(&self, seat: &str) -> bool {
            seat != "seat_dead"
        }
    }

    fn ask(words: &str) -> Ask {
        Ask {
            source: Source::Input,
            words: words.into(),
            full: words.into(),
        }
    }

    fn result(text: &str) -> Vec<u8> {
        json!({"type": "result", "subtype": "success", "is_error": false, "result": text})
            .to_string()
            .into_bytes()
    }

    fn list(q: &QaPairs, seat: &str) -> Vec<Value> {
        let v = q
            .act(
                LIST,
                &json!({"type": LIST, "scope": "seat", "seat": seat}),
                &L,
            )
            .unwrap();
        v["items"].as_array().unwrap().clone()
    }

    fn new() -> (tempfile::TempDir, QaPairs) {
        let d = tempfile::tempdir().unwrap();
        let q = QaPairs::new(d.path(), Some(d.path().join("pending")), None);
        (d, q)
    }

    #[test]
    fn a_question_takes_the_answers_of_its_turns_until_the_next_question() {
        let (_d, q) = new();
        q.asked("seat_a", &ask("first?"), true);
        q.turn_ended("seat_a", Some(&result("one")), false);
        let p = &list(&q, "seat_a")[0];
        assert_eq!(
            (p["state"].as_str(), p["a"].as_str()),
            (Some("answered"), Some("one"))
        );
        assert_eq!(p["turn_n"], 1);
        // a second turn of the same question (claude answering a text it queued) updates it
        q.turn_ended("seat_a", Some(&result("one, more")), false);
        let p = &list(&q, "seat_a")[0];
        assert_eq!(p["a"], "one, more");
        assert_eq!(p["turn_n"], 2, "reason: update_not_counted");
        // the next question: the old pair takes no more answers (9ad07 r1 condition)
        q.asked("seat_a", &ask("second?"), true);
        q.turn_ended("seat_a", Some(&result("two")), false);
        let l = list(&q, "seat_a");
        assert_eq!(l[0]["q"], "second?");
        assert_eq!(l[0]["a"], "two", "reason: answer_to_another_question");
        assert_eq!(l[1]["a"], "one, more", "reason: old_pair_updated");
        assert_eq!(l[1]["turn_n"], 2);
    }

    #[test]
    fn a_write_that_is_not_the_persons_freezes_the_pair() {
        let (_d, q) = new();
        q.asked("seat_a", &ask("q?"), true);
        q.turn_ended("seat_a", Some(&result("mine")), false);
        // a seat's letter starts a turn: its answer is not the person's
        let u = q.other_writes("seat_a", true);
        q.turn_ended("seat_a", Some(&result("the letter's answer")), false);
        let p = &list(&q, "seat_a")[0];
        assert_eq!(p["a"], "mine", "reason: foreign_turn_taken");
        assert_eq!(p["frozen"], true);
        // the letter's write failed: put back, and the person's next turn updates it again
        q.undo(&u);
        q.turn_ended("seat_a", Some(&result("mine again")), false);
        assert_eq!(
            list(&q, "seat_a")[0]["a"],
            "mine again",
            "reason: failed_write_froze"
        );
        // a pair still asked when another writes has no answer
        q.asked("seat_a", &ask("q2?"), true);
        q.other_writes("seat_a", true);
        let p = &list(&q, "seat_a")[0];
        assert_eq!(
            (p["state"].as_str(), p["no_answer_why"].as_str()),
            (Some("no_answer"), Some("other_write"))
        );
    }

    /// 9ad07 12-18 (the owner's 23:59 case): a letter written into a turn under way starts no
    /// turn and freezes nothing; that turn's end answers the person's question, every text the
    /// person typed into it too; the next turn a letter starts does not replace the answer.
    #[test]
    fn a_letter_into_a_turn_under_way_leaves_the_question_to_that_turns_answer() {
        let (_d, q) = new();
        q.asked("seat_a", &ask("剛又卡死了?"), true);
        assert!(
            matches!(q.other_writes("seat_a", false), Undo::Mixed { .. }),
            "reason: letter_in_turn_not_marked"
        );
        q.asked("seat_a", &ask("還在嗎?"), false);
        q.turn_ended("seat_a", Some(&result("處理好了")), false);
        let l = list(&q, "seat_a");
        assert_eq!(l.len(), 1, "reason: letter_made_a_pair");
        let p = &l[0];
        assert_eq!(
            (p["state"].as_str(), p["a"].as_str()),
            (Some("answered"), Some("處理好了")),
            "reason: letter_in_turn_froze"
        );
        assert_eq!(
            p["q"], "剛又卡死了?\n還在嗎?",
            "reason: texts_in_turn_split"
        );
        assert_eq!(p["frozen"], false, "reason: letter_in_turn_froze");
        assert_eq!(p["mixed"], true, "reason: mixed_not_recorded");
        assert_eq!(p["letters_in_turn"], 1, "reason: letters_not_counted");
        // the next turn, started by a letter, is not an answer to it
        q.other_writes("seat_a", true);
        q.turn_ended("seat_a", Some(&result("the letter's answer")), false);
        let p = &list(&q, "seat_a")[0];
        assert_eq!(p["a"], "處理好了", "reason: next_letter_replaced");
        assert_eq!(p["frozen"], true, "reason: fresh_letter_not_frozen");
    }

    /// b58db / 9ad07 12-18, the owner's order on seat 9ad07 (23:58–00:04, order and kind of
    /// writes only, no text): a letter starts the turn, the person types twice, another letter
    /// comes, the turn ends. One pair, mixed, answered by that turn; the pair before it keeps
    /// its answer (frozen, not superseded); a turn of the person's own is not mixed. A failed
    /// letter write puts the mark back.
    #[test]
    fn the_persons_texts_in_a_turn_a_letter_started_are_one_mixed_pair() {
        let (_d, q) = new();
        q.asked("seat_a", &ask("前一題?"), true);
        q.turn_ended("seat_a", Some(&result("前答")), false);
        assert!(
            list(&q, "seat_a")[0].get("mixed").is_none(),
            "reason: own_turn_mixed"
        );
        q.other_writes("seat_a", true);
        q.asked("seat_a", &ask("卡住了?"), false);
        q.asked("seat_a", &ask("還在嗎?"), false);
        // each of the two places that mark it, seen alone: the pair made in a letter's turn is
        // mixed before any more letters (QP23) …
        assert_eq!(
            list(&q, "seat_a")[0]["mixed"],
            true,
            "reason: mixed_not_recorded"
        );
        // … and a letter marks one made in the person's own turn (QP22)
        q.asked("seat_b", &ask("自己開的?"), true);
        assert!(
            list(&q, "seat_b")[0].get("mixed").is_none(),
            "reason: own_turn_mixed"
        );
        q.other_writes("seat_b", false);
        assert_eq!(
            list(&q, "seat_b")[0]["mixed"],
            true,
            "reason: mixed_not_recorded"
        );
        let u = q.other_writes("seat_a", false);
        q.undo(&u);
        assert!(
            list(&q, "seat_a")[0].get("letters_in_turn").is_none(),
            "reason: failed_letter_counted"
        );
        q.other_writes("seat_a", false);
        q.turn_ended("seat_a", Some(&result("都處理了")), false);
        let l = list(&q, "seat_a");
        assert_eq!(l.len(), 2, "reason: texts_in_turn_split");
        assert_eq!(l[0]["q"], "卡住了?\n還在嗎?", "reason: texts_in_turn_split");
        assert_eq!(
            (l[0]["state"].as_str(), l[0]["a"].as_str()),
            (Some("answered"), Some("都處理了")),
            "reason: letter_in_turn_froze"
        );
        assert_eq!(l[0]["mixed"], true, "reason: mixed_not_recorded");
        assert_eq!(l[0]["letters_in_turn"], 1, "reason: letters_not_counted");
        assert_eq!(
            (
                l[1]["state"].as_str(),
                l[1]["a"].as_str(),
                l[1]["frozen"].as_bool()
            ),
            (Some("answered"), Some("前答"), Some(true)),
            "reason: earlier_pair_superseded"
        );
    }

    fn said_by(model: &str, text: &str) -> Vec<u8> {
        json!({"type": "assistant", "message": {"model": model,
            "content": [{"type": "text", "text": text}]}})
        .to_string()
        .into_bytes()
    }

    /// The owner 12-18 「問答 也要帶出 回答的 當時席位是誰」, afb95 REVIEW-r45-qa-AB B1–B6: the
    /// answering turn writes who the seat was then; the name loses every hidden character and
    /// a cut is marked; a model not in the model words' form is left out; the next answering
    /// turn replaces `by` whole; a pair with no answer, and one written before r45, has none.
    #[test]
    fn a_seats_answer_carries_who_answered_then() {
        let (_d, q) = new();
        let name = std::sync::Arc::new(Mutex::new(String::from(
            "AIB2\u{200B}整合\u{202E}統籌\n\u{2028}\u{FEFF}\u{2060}\u{0007}\u{FFF9}",
        )));
        let n2 = name.clone();
        q.set_who(Arc::new(move |seat| {
            (seat == "seat_a").then(|| Who {
                code: "aaaa1".into(),
                name: n2.lock().unwrap().clone(),
                provider: "claude".into(),
            })
        }));
        q.asked("seat_a", &ask("q?"), true);
        assert!(
            list(&q, "seat_a")[0].get("by").is_none(),
            "reason: by_before_answer"
        );
        q.heard("seat_a", &said_by("claude-opus-5-5", "a"), false);
        q.turn_ended("seat_a", Some(&result("a")), false);
        let p = &list(&q, "seat_a")[0];
        assert_eq!(p["by"]["seat"], "seat_a");
        assert_eq!(p["by"]["code"], "aaaa1", "reason: by_code_missing");
        assert_eq!(
            p["by"]["name"], "AIB2整合統籌",
            "reason: hidden_kept {}",
            p["by"]
        );
        assert_eq!(p["by"]["provider"], "claude");
        assert_eq!(p["by"]["model"], "claude-opus-5-5", "reason: model_dropped");
        assert_eq!(p["by"]["at"], p["answered_at"], "reason: by_at_not_answer");
        // the seat renamed, a model not in the words' form: the next answer replaces it whole
        *name.lock().unwrap() = "一".repeat(BY_NAME_MAX + 1);
        q.heard("seat_a", &said_by("Opus 5.5 \u{202E}", "b"), false);
        q.turn_ended("seat_a", Some(&result("b")), false);
        let p = &list(&q, "seat_a")[0];
        assert_eq!(
            p["by"]["name"],
            format!("{}…", "一".repeat(BY_NAME_MAX)),
            "reason: cut_not_marked"
        );
        assert!(p["by"].get("model").is_none(), "reason: bad_model_kept");
        assert_eq!(by_name(&"一".repeat(BY_NAME_MAX)), "一".repeat(BY_NAME_MAX));
        // a pair from before r45 has no by, and reads; a field this version does not know
        // is read past (an r44 aibd reads an r45 file the same way)
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join(FILE),
            json!({"version": 1, "pairs": [{"id": "qa_0000000000000001", "seat": "seat_a",
                "source": "input", "asked_at": "2026-12-01T00:00:00Z", "q": "old?",
                "a": "old", "answered_at": "2026-12-01T00:00:01Z", "state": "answered",
                "no_answer_why": null, "later_field": 1}], "open": {}})
            .to_string(),
        )
        .unwrap();
        let old = QaPairs::new(d.path(), None, None);
        let p = &list(&old, "seat_a")[0];
        assert_eq!(p["a"], "old", "reason: old_file_unread");
        assert!(p.get("by").is_none(), "reason: by_backfilled");
        // display only (afb95 B4, M3 appendix 3): in this file's code (comments aside) the word
        // `by` and a `By {` appear only on these lines, on any receiver and in any pattern; the
        // field is private, so no other file can read it
        let src = include_str!("qa_pairs.rs");
        let body = &src[..src.find("#[cfg(test)]").unwrap()];
        let word = |l: &str, w: &str| {
            l.match_indices(w).any(|(i, _)| {
                let id = |c: char| c.is_ascii_alphanumeric() || c == '_';
                !l[..i].ends_with(id) && !l[i + w.len()..].starts_with(id)
            })
        };
        let reads: Vec<&str> = body
            .lines()
            .map(str::trim)
            .filter(|l| !l.starts_with("//"))
            .filter(|l| word(l, "by") || word(l, "By"))
            .collect();
        assert_eq!(
            reads,
            [
                "by: Option<By>,",
                "struct By {",
                "by: None,",
                "p.by = who.map(|w| By {",
                "pub fn session_ended(&self, seat: &str, by: &str) {",
                "if by != \"api\" {",
                "if let Some(b) = &p.by {",
                "o.insert(\"by\".into(), json!(b));",
            ],
            "reason: by_feeds_a_decision"
        );
    }

    #[test]
    fn a_failed_persons_write_leaves_nothing() {
        let (_d, q) = new();
        q.asked("seat_a", &ask("q?"), true);
        q.turn_ended("seat_a", Some(&result("a")), false);
        // a new question whose write fails: no pair, the old one open as before
        let u = q.asked("seat_a", &ask("lost"), true);
        q.undo(&u);
        assert_eq!(list(&q, "seat_a").len(), 1, "reason: failed_write_kept");
        // and a letter after it still freezes the old one (appendix 1 L1)
        q.other_writes("seat_a", true);
        q.turn_ended("seat_a", Some(&result("letter")), false);
        assert_eq!(
            list(&q, "seat_a")[0]["a"],
            "a",
            "reason: mark_left_for_the_letter"
        );
        // in-turn text whose write fails is taken back off the question
        q.asked("seat_b", &ask("b?"), true);
        let u = q.asked("seat_b", &ask("more"), false);
        q.undo(&u);
        let p = &list(&q, "seat_b")[0];
        assert_eq!(
            (p["q"].as_str(), p["q_added"].as_u64()),
            (Some("b?"), Some(0))
        );
    }

    #[test]
    fn text_typed_into_the_turn_is_added_and_a_new_turn_supersedes() {
        let (_d, q) = new();
        q.asked("seat_a", &ask("first"), true);
        q.asked("seat_a", &ask("and this"), false);
        let p = &list(&q, "seat_a")[0];
        assert_eq!(p["q"], "first\nand this", "reason: in_turn_text_new_pair");
        assert_eq!(p["q_added"], 1);
        q.asked("seat_a", &ask("other"), true);
        let l = list(&q, "seat_a");
        assert_eq!(l.len(), 2);
        assert_eq!(l[1]["state"], "superseded");
    }

    #[test]
    fn a_stop_ends_a_question_unanswered_and_a_swap_does_not() {
        let (_d, q) = new();
        q.asked("seat_a", &ask("q?"), true);
        // aibd stopping for a swap: the seat comes back and ends its turn (001c4)
        q.session_ended("seat_a", "shutdown");
        assert_eq!(
            list(&q, "seat_a")[0]["state"],
            "asked",
            "reason: swap_gave_up"
        );
        q.turn_ended("seat_a", Some(&result("after the swap")), false);
        assert_eq!(
            list(&q, "seat_a")[0]["a"],
            "after the swap",
            "reason: swap_resume_lost"
        );
        q.asked("seat_a", &ask("q2?"), true);
        q.session_ended("seat_a", "api");
        let p = &list(&q, "seat_a")[0];
        assert_eq!(
            (p["state"].as_str(), p["no_answer_why"].as_str()),
            (Some("no_answer"), Some("stopped"))
        );
        // nothing is guessed after it
        q.turn_ended("seat_a", Some(&result("late")), false);
        assert!(
            list(&q, "seat_a")[0]["a"].is_null(),
            "reason: answer_guessed"
        );
    }

    #[test]
    fn a_deleted_pair_is_not_brought_back_by_its_turn() {
        let (_d, q) = new();
        q.asked("seat_a", &ask("q?"), true);
        let id = list(&q, "seat_a")[0]["id"].as_str().unwrap().to_owned();
        q.act(DELETE, &json!({"type": DELETE, "id": id}), &L)
            .unwrap();
        q.turn_ended("seat_a", Some(&result("a")), false);
        assert!(list(&q, "seat_a").is_empty(), "reason: deleted_revived");
    }

    #[test]
    fn a_codex_answer_is_its_last_agent_message() {
        let (_d, q) = new();
        q.asked("seat_c", &ask("q?"), true);
        let said = json!({"method": "item/completed", "params": {"item": {"type": "agentMessage", "text": "codex says"}}});
        q.heard("seat_c", said.to_string().as_bytes(), false);
        let end = json!({"method": "turn/completed", "params": {"turn": {"status": "completed"}}});
        q.heard("seat_c", end.to_string().as_bytes(), false);
        q.turn_ended("seat_c", None, false);
        assert_eq!(
            list(&q, "seat_c")[0]["a"],
            "codex says",
            "reason: codex_answer_lost"
        );
        q.asked("seat_c", &ask("q2?"), true);
        let failed = json!({"method": "turn/completed", "params": {"turn": {"status": "failed", "error": {"message": "x"}}}});
        q.heard("seat_c", failed.to_string().as_bytes(), false);
        q.turn_ended("seat_c", None, false);
        assert_eq!(list(&q, "seat_c")[0]["no_answer_why"], "failed");
    }

    #[test]
    fn a_secret_is_not_kept_and_a_long_text_is_cut() {
        let (_d, q) = new();
        let key = concat!("sk-", "abcdefghijklmnopqrstuvwxyz012345");
        q.asked("seat_a", &ask(&format!("use {key}")), true);
        q.turn_ended("seat_a", Some(&result("ok")), false);
        let p = &list(&q, "seat_a")[0];
        assert_eq!(p["q"], "", "reason: secret_kept");
        assert_eq!(p["secret_withheld"]["q"], true);
        let raw = std::fs::read_to_string(q.path()).unwrap();
        assert!(!raw.contains(key), "reason: secret_in_file");
        let long = "字".repeat(TEXT_MAX);
        q.asked("seat_b", &ask("q"), true);
        q.turn_ended("seat_b", Some(&result(&long)), false);
        let p = &list(&q, "seat_b")[0];
        assert!(p["a"].as_str().unwrap().len() <= TEXT_MAX);
        assert_eq!(p["truncated"]["a"], true, "reason: cut_not_said");
    }

    /// N3 final rule (9ad07 / afb95): a key that starts with `/` and has `/` inside is not kept,
    /// neither as the person's question nor as the answer.
    #[test]
    fn a_key_that_starts_with_a_slash_is_not_kept_either_side() {
        let (_d, q) = new();
        let key = "/VFkjVygPE7JZvsT2uPcx7M0mc/EzqMwVt2VoKfZkFg=";
        q.asked("seat_a", &ask(key), true);
        q.turn_ended("seat_a", Some(&result(key)), false);
        let p = &list(&q, "seat_a")[0];
        assert_eq!(p["q"], "", "reason: slash_key_kept_as_question");
        assert_eq!(p["secret_withheld"]["q"], true);
        assert!(p["a"].is_null(), "reason: slash_key_kept_as_answer");
        assert_eq!(p["secret_withheld"]["a"], true);
        let raw = std::fs::read_to_string(q.path()).unwrap();
        assert!(!raw.contains(key), "reason: slash_key_in_file");
    }

    #[test]
    fn the_list_takes_only_its_keys_and_pins_first() {
        let (_d, q) = new();
        assert_eq!(
            q.act(LIST, &json!({"type": LIST, "scope": "all", "x": 1}), &L)
                .unwrap_err()
                .1,
            "invalid_request",
            "reason: unknown_key_taken"
        );
        assert!(q
            .act(LIST, &json!({"type": LIST, "scope": "seat"}), &L)
            .is_err());
        q.asked("seat_a", &ask("old"), true);
        q.asked("seat_dead", &ask("new"), true);
        let all = q
            .act(LIST, &json!({"type": LIST, "scope": "all"}), &L)
            .unwrap();
        let old = all["items"][1]["id"].as_str().unwrap().to_owned();
        assert_eq!(all["items"][0]["session_live"], false);
        q.act(PIN, &json!({"type": PIN, "id": old, "on": true}), &L)
            .unwrap();
        let all = q
            .act(LIST, &json!({"type": LIST, "scope": "all"}), &L)
            .unwrap();
        assert_eq!(
            all["items"][0]["id"],
            old.as_str(),
            "reason: pinned_not_first"
        );
        assert_eq!(all["items"][0]["seat_name"], "name of seat_a");
        assert_eq!(
            q.act(
                PIN,
                &json!({"type": PIN, "id": "qa_0000000000000000", "on": true}),
                &L
            )
            .unwrap_err()
            .1,
            "qa_not_found"
        );
        assert!(is_act(&json!({"type": DELETE})) && !is_act(&json!({"type": "seat_input"})));
    }

    #[test]
    fn a_full_seat_refuses_a_new_pair_and_drops_none() {
        let (_d, q) = new();
        q.with(|d| {
            for i in 0..SEAT_MAX {
                d.pairs.push(Pair {
                    id: format!("qa_{i:016x}"),
                    seat: "seat_a".into(),
                    source: Source::Input,
                    asked_at: format!("2026-01-01T00:00:00.{i:03}Z"),
                    q: "q".into(),
                    q_added: 0,
                    attach_only: false,
                    a: None,
                    answered_at: None,
                    turn_n: 0,
                    state: State::Answered,
                    frozen: false,
                    no_answer_why: None,
                    q_cut: false,
                    a_cut: false,
                    q_secret: false,
                    a_secret: false,
                    pinned: false,
                    outline: Vec::new(),
                    cards: Vec::new(),
                    mixed: false,
                    letters_in_turn: 0,
                    by: None,
                });
            }
            ((), true)
        })
        .unwrap();
        assert_eq!(q.asked("seat_a", &ask("one more"), true), Undo::Nothing);
        let v = q
            .act(
                LIST,
                &json!({"type": LIST, "scope": "seat", "seat": "seat_a"}),
                &L,
            )
            .unwrap();
        assert_eq!(v["count"]["seat"], SEAT_MAX, "reason: full_dropped_old");
        assert_eq!(v["full"]["seat"], true);
    }

    #[test]
    fn the_outline_is_taken_by_rule() {
        let a = "結論：可以合。後面還有\n\n## 改了什麼\n- 名字後面不再接排隊數字很長很長\n- **排隊數** 改成膠囊\n```\n# not a heading\n```\n| 欄 | 值 |\n|---|---|\n| 左欄 | 1 |";
        let o = outline(a);
        assert_eq!(o[0], "結論：可以合", "reason: first_sentence_not_first");
        assert_eq!(o[1], "改了什麼");
        assert_eq!(
            o[2], "名字後面不再接排隊數字很",
            "reason: point_not_cut_by_chars"
        );
        assert!(o.iter().all(|p| p.chars().count() <= POINT_MAX));
        assert!(
            !o.iter().any(|p| p.contains("not a heading")),
            "reason: fence_read"
        );
        assert!(o.len() <= OUTLINE_MAX);
        assert_eq!(outline("日本語の答え。次")[0], "日本語の答え");
        assert_eq!(outline("한국어 답변입니다. 다음")[0], "한국어 답변입니다");
    }

    #[test]
    fn cards_say_what_is_named_and_look_only_in_pending() {
        let d = tempfile::tempdir().unwrap();
        let pending = d.path().join("pending");
        std::fs::create_dir_all(&pending).unwrap();
        std::fs::write(pending.join("a.md"), b"hello").unwrap();
        std::fs::write(d.path().join("book.json"), b"secret book").unwrap();
        let text = format!(
            "see {}/a.md and {}/book.json and https://Example.COM/x?token=1#f and http://例え.jp and https://u@h.example/ ok",
            pending.display(),
            d.path().display()
        );
        let mut out = Vec::new();
        cards_of(&text, Side::A, Some(&pending), None, &mut out);
        let v = serde_json::to_value(&out).unwrap();
        assert_eq!(v[0]["kind"], "file");
        assert_eq!(
            (v[0]["in_scope"].as_bool(), v[0]["bytes"].as_u64()),
            (Some(true), Some(5))
        );
        assert_eq!(v[1]["in_scope"], false, "reason: data_folder_in_scope");
        assert!(v[1]["bytes"].is_null(), "reason: outside_read");
        assert_eq!(v[2]["url"], "https://example.com/x", "reason: query_kept");
        assert_eq!(v[3]["host"], "xn--r8jz45g.jp", "reason: host_not_punycode");
        assert_eq!(
            v.as_array().unwrap().len(),
            4,
            "reason: userinfo_link_taken"
        );
        assert_eq!(v[2]["can_preview"], false);
        // at most three link cards a pair
        let many = (0..6)
            .map(|i| format!("https://h{i}.example/"))
            .collect::<Vec<_>>()
            .join(" ");
        let mut out = Vec::new();
        cards_of(&many, Side::Q, None, None, &mut out);
        assert_eq!(out.len(), LINKS_MAX, "reason: links_not_capped");
    }

    /// The question is the person's own: the built-in page's send and a card the person
    /// pressed say so with the write; aibd's own lines (seat_clear, seat_brand), letters and
    /// relays write as anyone else, which freezes; a seat's token reads none of it.
    #[test]
    fn only_the_persons_send_and_a_pressed_card_are_questions() {
        let si = include_str!("seat_input.rs").replace("\r\n", "\n");
        let ss = include_str!("sessions.rs").replace("\r\n", "\n");
        let asks = include_str!("asks.rs").replace("\r\n", "\n");
        assert!(
            si.contains(concat!(
                "let person_asks = !page.carried && !held_as_user",
                "_page(&page).await;"
            )),
            "reason: hook_not_the_pages_own_send"
        );
        assert!(
            si.contains(concat!(
                "type_to_seat_as(st, page, seat_id, text, ",
                "None).await"
            )),
            "reason: shared_typing_is_a_question"
        );
        assert!(
            asks.contains(concat!("source: crate::qa_pairs::Source::", "Card,")),
            "reason: card_not_a_question"
        );
        for f in [
            include_str!("seat_clear.rs"),
            include_str!("seat_brand.rs"),
            include_str!("messages.rs"),
        ] {
            assert!(
                !f.contains(concat!("qa_pairs::", "Ask")),
                "reason: aibd_line_is_a_question"
            );
        }
        assert!(
            ss.contains(concat!(
                "(Some(q), None) => q.other_writes",
                "(seat_id, fresh),"
            )),
            "reason: other_write_not_frozen"
        );
        assert!(
            ss.contains(concat!("q.undo(&qa_", "undo2);"))
                && ss.contains(concat!("q.undo(&qa_", "undo);")),
            "reason: failed_write_left_its_mark"
        );
        let gate = si
            .find(concat!("if crate::qa_pairs::is_act", "(&body) {"))
            .expect("reason: seat_token_reads_qa");
        let fall = si
            .find(concat!(
                "return crate::seat_send::act",
                "(st, key, body).await;"
            ))
            .unwrap();
        assert!(gate < fall, "reason: seat_token_reads_qa");
    }

    #[test]
    fn punycode_matches_the_rfc() {
        assert_eq!(punycode("bücher").as_deref(), Some("xn--bcher-kva"));
        assert_eq!(punycode("中文").as_deref(), Some("xn--fiq228c"));
        assert_eq!(punycode("例え").as_deref(), Some("xn--r8jz45g"));
    }
}
