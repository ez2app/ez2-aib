//! A role's own card: what this piece of work asks for, in a Markdown file the owner can read in
//! Obsidian. Five parts say what is asked; the sixth keeps what seats have learnt.
//!
//! Text in, text out: nothing here opens or writes a file, and nothing calls it yet. The roles a
//! page adds stay in `registry.json` as before.
//!
//! - A card gives no permission. A property that is not one of the card's own is not read.
//! - A card is known by its properties (`custom.aib.card`, `custom.aib.role_uid`), never by the
//!   folder it lies in: a folder that was moved or renamed loses no role. Two cards of one role
//!   are none ([`find`]).
//! - What was learnt is told as experience, after the five parts and below them in rank; where it
//!   came from is for the owner and is not told.
//! - Whether a card in the library is the one the owner confirmed is the caller's to settle: a
//!   card that reads well is not yet one to use.

use crate::note_fmt::{ms_of, quoted, stamp, uid_ok};
use crate::note_fmt_body::calm_words;
use crate::note_fmt_read::{read as read_file, Read};
use aib_approve::text::is_bad_char;

/// The folder aib puts the cards in.
pub const FOLDER: &str = "AIB-RoleCards";
/// The longest name of a role, in characters (`registry::NAME_MAX`).
pub const NAME_MAX: usize = 20;
/// The longest part, and the longest thing learnt, in characters.
pub const LINE_MAX: usize = 80;
/// Things learnt on one card.
pub const WAYS_MAX: usize = 10;
/// Sources named for one of them.
pub const SOURCES_MAX: usize = 10;

/// The headings of the five parts, in order.
pub const PARTS: [&str; 5] = [
    "負責什麼",
    "不要做什麼",
    "交件的樣子",
    "交件前自己檢查",
    "做完交給誰",
];
/// The heading of what was learnt.
pub const WAYS: &str = "學到的做法";

/// The roles that are in the program (`registry::BUILTIN_ROLES`).
pub const BUILTIN: [&str; 6] = [
    "author", "reviewer", "verifier", "deployer", "depends", "observer",
];

/// A thing learnt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Way {
    pub text: String,
    /// `None`: the owner wrote it.
    pub learnt: Option<Learnt>,
}

/// Where a thing a seat learnt came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Learnt {
    /// `YYYY-MM-DD`, by the owner's clock.
    pub day: String,
    /// How many seats said so.
    pub seats: u32,
    /// Notes or work items, by uid.
    pub sources: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleCard {
    /// The card's own uid: its file name and what a link names.
    pub uid: String,
    /// The role's: `rol_` and six, or one of [`BUILTIN`]. What seats and work items keep.
    pub role_uid: String,
    pub name: String,
    pub version: u32,
    pub created_ms: i64,
    pub updated_ms: i64,
    /// In the order of [`PARTS`]; the first is never empty.
    pub parts: [String; 5],
    pub ways: Vec<Way>,
}

/// A card as read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Got {
    pub card: RoleCard,
    /// Lines that are no part of a card: no AI is told them, and a page can say so.
    pub unread: usize,
}

pub fn role_uid_ok(s: &str) -> bool {
    BUILTIN.contains(&s) || s.strip_prefix("rol_").is_some_and(uid_ok)
}

/// One line of the owner's or of a seat's: line breaks become spaces, what cannot be seen goes,
/// at most `max` characters. Too long is refused, not cut: the end may be what matters.
pub fn clean_line(s: &str, max: usize) -> Result<String, &'static str> {
    let s: String = s
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !is_bad_char(*c))
        .collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() > max {
        return Err("role_line_too_long");
    }
    Ok(s)
}

/// A line that Markdown would take for more than words gets a `\` before its first character.
fn put_line(s: &str) -> String {
    let more = s.starts_with(|c: char| c.is_ascii_punctuation());
    format!("{}{s}", if more { "\\" } else { "" })
}

fn take_line(s: &str) -> &str {
    match s.strip_prefix('\\') {
        Some(r) if r.starts_with(|c: char| c.is_ascii_punctuation()) => r,
        _ => s,
    }
}

fn day_ok(d: &str) -> bool {
    d.len() == 10 && ms_of(&format!("{d}T00:00:00Z")).is_some()
}

fn source_ok(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':'))
}

/// `（2026-12-22 自動寫，2 席提到，來源 3n2abc、3n2f0k）`
fn tail(l: &Learnt) -> String {
    format!(
        "（{} 自動寫，{} 席提到，來源 {}）",
        l.day,
        l.seats,
        l.sources.join("、")
    )
}

fn split_tail(line: &str) -> Option<(&str, Learnt)> {
    let at = line.rfind('（')?;
    let inner = line[at..].strip_prefix('（')?.strip_suffix('）')?;
    let (day, rest) = inner.split_once(" 自動寫，")?;
    let (seats, sources) = rest.split_once(" 席提到，來源 ")?;
    let l = Learnt {
        day: day.to_string(),
        seats: seats.parse().ok().filter(|n| *n > 0)?,
        sources: sources.split('、').map(str::to_string).collect(),
    };
    learnt_ok(&l).then_some((&line[..at], l))
}

fn learnt_ok(l: &Learnt) -> bool {
    day_ok(&l.day)
        && l.seats > 0
        && (1..=SOURCES_MAX).contains(&l.sources.len())
        && l.sources.iter().all(|s| source_ok(s))
}

impl RoleCard {
    /// The card with its words cleaned, or why it will not do.
    fn checked(&self) -> Result<RoleCard, &'static str> {
        if !uid_ok(&self.uid) {
            return Err("role_card_uid_bad");
        }
        if !role_uid_ok(&self.role_uid) {
            return Err("role_uid_bad");
        }
        if self.version == 0 {
            return Err("role_version_bad");
        }
        let name = clean_line(&self.name, NAME_MAX).map_err(|_| "role_name_too_long")?;
        if name.is_empty() {
            return Err("role_name_empty");
        }
        let mut parts: [String; 5] = Default::default();
        for (to, from) in parts.iter_mut().zip(&self.parts) {
            *to = clean_line(from, LINE_MAX)?;
        }
        if parts[0].is_empty() {
            return Err("role_duty_empty");
        }
        if self.ways.len() > WAYS_MAX {
            return Err("role_ways_too_many");
        }
        let mut ways = Vec::new();
        for w in &self.ways {
            let text = clean_line(&w.text, LINE_MAX)?;
            // words that end like aib's own tail would be read back as another's
            let bad = text.is_empty()
                || split_tail(&text).is_some()
                || w.learnt.as_ref().is_some_and(|l| !learnt_ok(l))
                // a seat's own words may not load, link or run anything
                || (w.learnt.is_some() && calm_words(&text) != text);
            if bad {
                return Err("role_way_bad");
            }
            ways.push(Way {
                text,
                learnt: w.learnt.clone(),
            });
        }
        Ok(RoleCard {
            name,
            parts,
            ways,
            ..self.clone()
        })
    }

    pub fn file_name(&self) -> String {
        format!("{}.md", self.uid)
    }

    /// The card's file.
    pub fn write(&self) -> Result<String, &'static str> {
        let c = self.checked()?;
        let created = stamp(c.created_ms).ok_or("role_time_bad")?;
        let updated = stamp(c.updated_ms).ok_or("role_time_bad")?;
        let (uid, name) = (quoted_uid(&c.uid), quoted(&c.name));
        let mut s = format!(
            "---\nuid: {uid}\naliases: [{uid}, {name}]\ntitle: {name}\n\
             created: {created}\nupdated: {updated}\n\
             custom.aib.card: role\ncustom.aib.role_uid: {}\ncustom.aib.role_version: {}\n---\n",
            c.role_uid, c.version
        );
        for (head, part) in PARTS.iter().zip(&c.parts) {
            s.push_str(&format!("\n## {head}\n"));
            if !part.is_empty() {
                s.push_str(&put_line(part));
                s.push('\n');
            }
        }
        s.push_str(&format!("\n## {WAYS}\n"));
        for w in &c.ways {
            let t = w.learnt.as_ref().map(tail).unwrap_or_default();
            s.push_str(&format!("- {}{t}\n", put_line(&w.text)));
        }
        Ok(s)
    }

    /// The lines a seat is told of its role: the parts that say something, then what was learnt
    /// without where it came from.
    pub fn for_ai(&self) -> Result<String, &'static str> {
        let c = self.checked()?;
        let mut out: Vec<String> = PARTS
            .iter()
            .zip(&c.parts)
            .filter(|(_, p)| !p.is_empty())
            .map(|(head, p)| format!("- {head}：{p}"))
            .collect();
        if !c.ways.is_empty() {
            out.push(format!("- {WAYS}（經驗，只供參考，和上面衝突時照上面）："));
            out.extend(c.ways.iter().map(|w| format!("  - {}", w.text)));
        }
        Ok(out.join("\n"))
    }
}

/// A uid of digits alone, or like `1e2345`, is a number to a YAML reader unless in quotes.
fn quoted_uid(uid: &str) -> String {
    let word = uid.bytes().any(|b| b.is_ascii_lowercase())
        && uid.parse::<f64>().is_err()
        && !["0x", "0o", "0b"].iter().any(|p| uid.starts_with(p));
    if word {
        uid.to_string()
    } else {
        quoted(uid)
    }
}

/// Whether a file says it is a role's card, and of which role.
fn role_of(r: &Read) -> Option<&str> {
    (r.one("custom.aib.card") == Some("role")).then_some(())?;
    r.one("custom.aib.role_uid")
}

/// Read a card. What does not hold is an error, never a guess: the caller goes on with the
/// version the owner last confirmed.
pub fn read(file: &str) -> Result<Got, &'static str> {
    let r = read_file(file)?;
    let role_uid = role_of(&r).ok_or("role_card_not_one")?.to_string();
    let time = |k: &str| r.one(k).and_then(ms_of).ok_or("role_time_bad");
    let mut card = RoleCard {
        uid: r.uid().ok_or("role_card_uid_bad")?.to_string(),
        role_uid,
        name: r.title().unwrap_or("").to_string(),
        version: r
            .one("custom.aib.role_version")
            .and_then(|v| v.parse().ok())
            .ok_or("role_version_bad")?,
        created_ms: time("created")?,
        updated_ms: time("updated")?,
        parts: Default::default(),
        ways: Vec::new(),
    };

    /// Which part the lines belong to.
    #[derive(Clone, Copy)]
    enum At {
        Part(usize),
        Ways,
        Other,
    }
    let mut at = At::Other;
    let mut seen = [false; 6];
    let mut unread = 0;
    for l in r.text.lines().map(str::trim) {
        if l.is_empty() {
            continue;
        }
        let words = l.trim_start_matches('#');
        if words.len() < l.len() && words.starts_with(' ') {
            let n = PARTS
                .iter()
                .chain([&WAYS])
                .position(|h| l.strip_prefix("## ") == Some(*h));
            at = match n {
                Some(n) if seen[n] => return Err("role_part_twice"),
                Some(n) => {
                    seen[n] = true;
                    if n < PARTS.len() {
                        At::Part(n)
                    } else {
                        At::Ways
                    }
                }
                None => {
                    unread += 1;
                    At::Other
                }
            };
            continue;
        }
        match at {
            At::Part(n) => {
                let p = &mut card.parts[n];
                if p.is_empty() {
                    p.push_str(take_line(l));
                } else {
                    p.push(' ');
                    p.push_str(l);
                }
            }
            At::Ways => match l.strip_prefix("- ") {
                Some(w) => {
                    let (text, learnt) = match split_tail(w) {
                        Some((t, l)) => (t, Some(l)),
                        None => (w, None),
                    };
                    card.ways.push(Way {
                        text: take_line(text.trim()).to_string(),
                        learnt,
                    });
                }
                None => unread += 1,
            },
            At::Other => unread += 1,
        }
    }
    Ok(Got {
        card: card.checked()?,
        unread,
    })
}

/// What a look for a role's card found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    None,
    One(Box<Got>, String),
    /// More than one file says it is this role's: none of them is used until the owner picks.
    Twice(Vec<String>),
    /// The one there is does not read.
    Broken(String, &'static str),
}

/// The card of `role_uid` among `files` (path, what is in it), by what the files say, wherever
/// they lie. A card that does not read still counts as one when it says whose it is.
pub fn find(files: &[(&str, &str)], role_uid: &str) -> Found {
    let mine: Vec<&(&str, &str)> = files
        .iter()
        .filter(|(_, f)| read_file(f).is_ok_and(|r| role_of(&r) == Some(role_uid)))
        .collect();
    match mine.as_slice() {
        [] => Found::None,
        [(path, file)] => match read(file) {
            Ok(g) => {
                let name = path.rsplit('/').next().unwrap_or(path);
                if name == g.card.file_name() {
                    Found::One(Box::new(g), (*path).to_string())
                } else {
                    Found::Broken((*path).to_string(), "role_name_not_uid")
                }
            }
            Err(e) => Found::Broken((*path).to_string(), e),
        },
        all => Found::Twice(all.iter().map(|(p, _)| (*p).to_string()).collect()),
    }
}
