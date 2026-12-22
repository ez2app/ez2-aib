//! Reads the notes a second brain holds, whichever way they were written: the form of
//! [`crate::note_fmt`], a 1.x note, `brain_note`'s form, or a file with no properties. Reading
//! only: nothing here changes a note or turns an old one into the new form.
//!
//! What a file says of itself is its writer's word (any program of this account can write one):
//! [`Read::form`] and every property tell what is written there, never that aib wrote it.
//!
//! What cannot be read is not guessed: a head that does not close, a property given twice or a
//! mark of privacy nobody knows leaves the note out of what an AI is given ([`Read::for_ai`]).

use crate::note_fmt::{uid_ok, Kind, Privacy, Rel, BOX_HEAD, PERSONA_LABEL, ROLE_LABEL};
use crate::note_fmt_body::RELATED;
use sha2::Digest;
use std::collections::BTreeMap;

/// The largest file read, in bytes.
pub const FILE_MAX: usize = 1024 * 1024;

/// Which way a note was written, by its shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// [`crate::note_fmt`]'s.
    Aib2,
    /// 1.x's: a uid, and none of what only 2.0 writes.
    Old,
    /// `brain_note`'s: `aib_note: 1`, the text in one fence.
    BrainNote,
    /// Properties of another kind, or none.
    Other,
}

/// A property's value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    One(String),
    Many(Vec<String>),
    /// Written in a way not read here (a block text, an object): the lines as they stand.
    Raw(String),
}

/// Every property, in the order written.
pub type Props = Vec<(String, Value)>;

/// Where a note links to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Linked {
    /// `None`: only a `[[…]]` in the text, or in 1.x's list.
    pub rel: Option<Rel>,
    pub to: String,
    pub title: String,
    pub why: String,
}

/// A note as read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    /// Of the file as it was given, in hex: what aib's own record of a note is held against.
    pub sha256: String,
    pub form: Form,
    pub props: Props,
    /// The text without aib's box and without its `related` part.
    pub text: String,
    /// Whether the text stood in one fence.
    pub fenced: bool,
    pub links: Vec<Linked>,
}

impl Read {
    pub fn value(&self, key: &str) -> Option<&Value> {
        self.props.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub fn one(&self, key: &str) -> Option<&str> {
        match self.value(key)? {
            Value::One(s) if !s.is_empty() => Some(s),
            _ => None,
        }
    }

    /// The values of a list; one value alone is a list of one.
    pub fn many(&self, key: &str) -> Vec<&str> {
        match self.value(key) {
            Some(Value::Many(v)) => v.iter().map(String::as_str).collect(),
            Some(Value::One(s)) if !s.is_empty() => vec![s],
            _ => Vec::new(),
        }
    }

    pub fn uid(&self) -> Option<&str> {
        self.one("uid").filter(|u| uid_ok(u))
    }

    pub fn title(&self) -> Option<&str> {
        self.one("title")
    }

    pub fn kind(&self) -> Option<Kind> {
        Kind::of(self.one("custom.aib.memory_kind")?)
    }

    /// The tags without `#`: 1.x writes it, the new form does not.
    pub fn tags(&self) -> Vec<&str> {
        self.many("tags")
            .into_iter()
            .map(|t| t.trim_start_matches('#'))
            .collect()
    }

    pub fn persona_uid(&self) -> Option<&str> {
        self.one("custom.aib.persona_uid")
            .or_else(|| self.one("persona_uid").filter(|v| *v != "-"))
    }

    pub fn seat(&self) -> Option<&str> {
        self.one("custom.aib.seat").or_else(|| self.one("by_seat"))
    }

    pub fn note_id(&self) -> Option<&str> {
        self.one("custom.aib.note_id")
            .or_else(|| self.one("note_id"))
    }

    pub fn created(&self) -> Option<&str> {
        self.one("created").or_else(|| self.one("written_at"))
    }

    /// Whether an AI may be given this note, by its own marks: privacy, `ai_readable`, and not
    /// sent back by a reviewer. A mark that is there and cannot be read says no. The brain's own
    /// marks and aib's record of taken-back notes are the caller's to look at.
    pub fn for_ai(&self) -> bool {
        let marks = ["privacylevel", "aireadable", "reviewstatus"];
        self.props.iter().all(|(key, v)| {
            let key = letters(key);
            match (marks.iter().position(|m| *m == key), v) {
                (Some(0), Value::One(p)) => Privacy::of(p).is_some_and(Privacy::for_ai),
                (Some(1), Value::One(r)) => r == "true",
                (Some(2), Value::One(r)) => {
                    matches!(r.as_str(), "" | "draft" | "pending" | "approved")
                }
                (Some(_), _) => false,
                // a mark that slipped in under another property is still one
                (None, Value::Raw(raw)) => {
                    let raw = letters(raw);
                    !marks.iter().any(|m| raw.contains(m))
                }
                (None, _) => true,
            }
        })
    }

    /// The first paragraph as plain words, at most `max` characters: what stands for a note
    /// while its brain has no summary. A link shows the title `title_of` answers now; one it has
    /// no answer for shows as `…`, not even its words.
    pub fn first_words(&self, max: usize, title_of: &dyn Fn(&str) -> Option<String>) -> String {
        first_words(&self.text, max, title_of)
    }
}

/// A property's name however it was written: `Privacy-Level` and `privacyLevel` are one.
fn letters(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Read a note's file.
pub fn read(file: &str) -> Result<Read, &'static str> {
    if file.len() > FILE_MAX {
        return Err("note_file_too_large");
    }
    if file.contains('\0') {
        return Err("note_file_bad");
    }
    let sha256 = sha2::Sha256::digest(file.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let file = file.strip_prefix('\u{feff}').unwrap_or(file);
    let file = file.replace("\r\n", "\n").replace('\r', "\n");
    let (props, body) = head(&file)?;
    let mut r = Read {
        sha256,
        form: Form::Other,
        props,
        text: String::new(),
        fenced: false,
        links: Vec::new(),
    };
    r.form = if r.one("aib_note").is_some() {
        Form::BrainNote
    } else if r.uid().is_none() {
        Form::Other
    } else if r.one("custom.aib.trust").is_some() && r.one("custom.aib.note_id").is_some() {
        Form::Aib2
    } else {
        Form::Old
    };
    match r.form {
        Form::Aib2 => aib2(&mut r, body),
        Form::BrainNote => brain_note(&mut r, body),
        Form::Old | Form::Other => plain(&mut r, body),
    }
    Ok(r)
}

/// The properties and what comes after them. A file whose first line is not `---` has none.
fn head(file: &str) -> Result<(Props, &str), &'static str> {
    let rest = match file.split_once('\n') {
        Some((first, rest)) if first.trim_end() == "---" => rest,
        _ => return Ok((Vec::new(), file)),
    };
    let mut end = 0;
    let mut lines: Vec<&str> = Vec::new();
    for l in rest.split_inclusive('\n') {
        end += l.len();
        let l = l.trim_end();
        if l == "---" {
            return Ok((properties(&lines)?, &rest[end..]));
        }
        lines.push(l);
    }
    Err("note_head_not_closed")
}

fn properties(lines: &[&str]) -> Result<Props, &'static str> {
    let mut out: Props = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        i += 1;
        if l.trim().is_empty() || l.trim_start().starts_with('#') {
            continue;
        }
        let (key, value) = key_value(l).ok_or("note_head_bad")?;
        if out.iter().any(|(k, _)| *k == key) {
            return Err("note_head_twice");
        }
        // the lines that belong to this key: further in, or a list's own
        let from = i;
        while i < lines.len() && (lines[i].starts_with([' ', '\t', '-']) || lines[i].is_empty()) {
            i += 1;
        }
        let more: Vec<&str> = lines[from..i]
            .iter()
            .copied()
            .filter(|x| !x.is_empty())
            .collect();
        let v = if more.is_empty() {
            one_line(value)
        } else {
            block_list(value, &more)
        };
        let v = v.unwrap_or_else(|| Value::Raw([&[value], more.as_slice()].concat().join("\n")));
        out.push((key, v));
    }
    Ok(out)
}

/// `key: value` at the start of a line; the key bare or in quotes.
fn key_value(l: &str) -> Option<(String, &str)> {
    let (key, rest) = match l.chars().next()? {
        '"' | '\'' => quoted(l)?,
        ' ' | '\t' | '-' | '[' | '{' => return None,
        _ => {
            let at = l
                .char_indices()
                .find(|(i, c)| {
                    *c == ':' && l[i + 1..].chars().next().is_none_or(char::is_whitespace)
                })?
                .0;
            (l[..at].trim_end().to_string(), &l[at..])
        }
    };
    let v = rest.trim_start().strip_prefix(':')?;
    (!key.is_empty()).then_some((key, v.trim()))
}

fn one_line(v: &str) -> Option<Value> {
    if v.starts_with('[') {
        return flow_list(v).map(Value::Many);
    }
    scalar(v).map(Value::One)
}

/// `- item` lines under a key that has no value of its own.
fn block_list(value: &str, more: &[&str]) -> Option<Value> {
    if !(value.is_empty() || value.starts_with('#')) {
        return None;
    }
    let item = |l: &&str| {
        let l = l.trim_start();
        scalar(if l == "-" { "" } else { l.strip_prefix("- ")? }.trim())
    };
    more.iter()
        .map(item)
        .collect::<Option<Vec<_>>>()
        .map(Value::Many)
}

/// A bare or quoted word, with nothing but a comment after it. `None` for a value of a kind not
/// read here.
fn scalar(v: &str) -> Option<String> {
    let v = v.trim();
    match v.chars().next() {
        None | Some('#') => Some(String::new()),
        Some('"' | '\'') => {
            let (s, rest) = quoted(v)?;
            only_comment(rest).then_some(s)
        }
        Some('{' | '[' | '|' | '>' | '&' | '*' | '!' | '%' | '@' | '`') => None,
        Some(_) => {
            let v = v.find(" #").map_or(v, |at| &v[..at]).trim_end();
            let empty = matches!(v, "~" | "null" | "Null" | "NULL");
            (!v.contains(": ") && !v.ends_with(':')).then(|| {
                if empty {
                    String::new()
                } else {
                    v.to_string()
                }
            })
        }
    }
}

fn only_comment(rest: &str) -> bool {
    let r = rest.trim_start();
    r.is_empty() || (r.starts_with('#') && r.len() < rest.len())
}

/// The text of a quoted word at the start of `v`, and what comes after it.
fn quoted(v: &str) -> Option<(String, &str)> {
    let q = v.chars().next()?;
    let mut out = String::new();
    let mut it = v.char_indices().skip(1).peekable();
    while let Some((i, c)) = it.next() {
        match c {
            '\'' if q == '\'' && it.peek().is_some_and(|(_, n)| *n == '\'') => {
                it.next();
                out.push('\'');
            }
            '\\' if q == '"' => {
                let (_, e) = it.next()?;
                let wide = match e {
                    'x' => 2,
                    'u' => 4,
                    'U' => 8,
                    _ => 0,
                };
                if wide == 0 {
                    out.push(escape(e)?);
                    continue;
                }
                let mut n = hex(&mut it, wide)?;
                if (0xd800..0xdc00).contains(&n) {
                    // JSON writes a character past U+FFFF as two of these
                    if it.next()?.1 != '\\' || it.next()?.1 != 'u' {
                        return None;
                    }
                    let low = hex(&mut it, 4)?
                        .checked_sub(0xdc00)
                        .filter(|l| *l < 0x400)?;
                    n = 0x10000 + ((n - 0xd800) << 10) + low;
                }
                out.push(char::from_u32(n)?);
            }
            c if c == q => return Some((out, &v[i + 1..])),
            c => out.push(c),
        }
    }
    None
}

fn hex(it: &mut impl Iterator<Item = (usize, char)>, digits: usize) -> Option<u32> {
    (0..digits).try_fold(0u32, |n, _| {
        n.checked_mul(16)?.checked_add(it.next()?.1.to_digit(16)?)
    })
}

fn escape(e: char) -> Option<char> {
    Some(match e {
        '"' | '\\' | '/' | ' ' => e,
        'n' => '\n',
        't' => '\t',
        'r' => '\r',
        'b' => '\u{8}',
        'f' => '\u{c}',
        '0' => '\0',
        _ => return None,
    })
}

/// `[a, "b, c", 'd']`.
fn flow_list(v: &str) -> Option<Vec<String>> {
    let mut rest = v.strip_prefix('[')?.trim_start();
    let mut out = Vec::new();
    loop {
        if let Some(r) = rest.strip_prefix(']') {
            return only_comment(r).then_some(out);
        }
        let word = if rest.starts_with(['"', '\'']) {
            let (s, r) = quoted(rest)?;
            rest = r;
            s
        } else {
            let at = rest.find([',', ']'])?;
            let s = scalar(&rest[..at])?;
            rest = &rest[at..];
            s
        };
        out.push(word);
        rest = rest.trim_start();
        match rest.strip_prefix(',') {
            Some(r) => rest = r.trim_start(),
            None if rest.starts_with(']') => {}
            None => return None,
        }
    }
}

fn aib2(r: &mut Read, body: &str) {
    let body = body.trim_start_matches('\n');
    // aib's box: its first line, and the quoted lines right under it
    let body = match body.strip_prefix(BOX_HEAD) {
        Some(b) if b.starts_with('\n') => {
            let mut at = 1;
            for l in b[1..].split_inclusive('\n') {
                if !l.starts_with('>') {
                    break;
                }
                at += l.len();
            }
            b[at..].trim_start_matches('\n')
        }
        _ => body,
    };
    // aib writes its part last, and keeps the seat's text from having a line like its heading
    let mark = format!("\n{RELATED}\n");
    let (text, related) = match body.rfind(&mark) {
        Some(at) => (&body[..at], &body[at + mark.len()..]),
        None => (body, ""),
    };
    let text = text.trim_end();
    match unfence(text) {
        Some(t) => {
            r.text = t;
            r.fenced = true;
        }
        None => r.text = text.to_string(),
    }
    r.links = related.lines().filter_map(related_line).collect();
}

/// `- 依據：[[uid|title]]。why。`
fn related_line(l: &str) -> Option<Linked> {
    let l = l.trim_end().strip_prefix("- ")?;
    let (label, rest) = l.split_once('：')?;
    if matches!(label, PERSONA_LABEL | ROLE_LABEL) {
        return None;
    }
    let rel = Rel::ALL.into_iter().find(|r| r.label() == label)?;
    let (to, title, after) = link_at(rest)?;
    let why = after.strip_prefix('。').unwrap_or(after);
    let why = why.strip_suffix('。').unwrap_or(why);
    Some(Linked {
        rel: Some(rel),
        to: to.to_string(),
        title: title.to_string(),
        why: why.to_string(),
    })
}

/// The target and the words of a `[[target|words]]` at the start of `s`, and what comes after.
fn link_at(s: &str) -> Option<(&str, &str, &str)> {
    let (inner, after) = s.strip_prefix("[[")?.split_once("]]")?;
    if inner.contains(['[', ']', '\n']) {
        return None;
    }
    let (to, title) = inner.split_once('|').unwrap_or((inner, ""));
    let to = to.split('#').next().unwrap_or("").trim();
    (!to.is_empty()).then_some((to, title, after))
}

/// The text inside, when the whole of `text` is one fence of the kind aib puts round it.
fn unfence(text: &str) -> Option<String> {
    let len = text.bytes().take_while(|b| *b == b'`').count();
    let inner = text[len..].strip_prefix("text\n")?;
    let (inner, last) = inner.rsplit_once('\n').unwrap_or(("", inner));
    let whole = len >= 3
        && last.len() == len
        && last.bytes().all(|b| b == b'`')
        && !inner
            .lines()
            .any(|l| crate::note_fmt_body::closes(l, '`', len));
    whole.then(|| inner.to_string())
}

fn brain_note(r: &mut Read, body: &str) {
    // the line that says it is data, then the fence
    let body = body.trim_start_matches('\n');
    let after = match body.split_once('\n') {
        Some((l, rest)) if l.starts_with("> ⚠") => rest.trim_start_matches('\n'),
        _ => body,
    };
    match unfence(after.trim_end()) {
        Some(t) => {
            r.fenced = true;
            r.text = t;
        }
        None => r.text = after.trim_end().to_string(),
    }
    // its title is the first line inside
    if r.value("title").is_none() {
        if let Some(t) = r.text.strip_prefix("標題:") {
            let (title, rest) = t.split_once('\n').unwrap_or((t, ""));
            let (title, rest) = (title.to_string(), rest.to_string());
            r.props.push(("title".to_string(), Value::One(title)));
            r.text = rest;
        }
    }
}

/// A 1.x note: its text as it stands. The links are those of its lists and those in its text.
fn plain(r: &mut Read, body: &str) {
    r.text = body.trim_matches('\n').trim_end().to_string();
    let mut links: Vec<Linked> = Vec::new();
    let mut put = |rel: Option<Rel>, to: &str, title: &str| {
        if uid_ok(to) && !links.iter().any(|l| l.to == to) {
            links.push(Linked {
                rel,
                to: to.to_string(),
                title: title.to_string(),
                why: String::new(),
            });
        }
    };
    if let Some(u) = r.one("custom.aib.supersedes") {
        put(Some(Rel::Supersedes), u, "");
    }
    let mut rest = r.text.as_str();
    while let Some(at) = rest.find("[[") {
        rest = &rest[at..];
        rest = match link_at(rest) {
            Some((to, title, after)) => {
                put(None, to, title);
                after
            }
            None => &rest[2..],
        };
    }
    for u in r.many("custom.aib.related_uids") {
        put(None, u, "");
    }
    r.links = links;
}

fn first_words(text: &str, max: usize, title_of: &dyn Fn(&str) -> Option<String>) -> String {
    let mut words = String::new();
    for l in text.lines() {
        let l = l.trim();
        // a heading, a rule, a table or a block's mark is no sentence
        let skip = l.starts_with(['#', '|', '`', '~'])
            || l.chars().all(|c| matches!(c, '-' | '*' | '_' | '=' | ' '));
        if l.is_empty() || skip {
            if words.is_empty() {
                continue;
            }
            break;
        }
        let l = l.trim_start_matches(['>', ' ']);
        let l = l
            .strip_prefix("- ")
            .or_else(|| l.strip_prefix("* "))
            .unwrap_or(l);
        if !words.is_empty() && words.ends_with(|c: char| c.is_ascii()) {
            words.push(' ');
        }
        words.push_str(&unmarked(l, title_of));
    }
    let short: String = words.chars().take(max).collect();
    if short.len() < words.len() {
        format!("{}…", short.trim_end())
    } else {
        short
    }
}

/// A line without its marks: a link's words for the link, no `**`, no `\` before a mark.
fn unmarked(l: &str, title_of: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = l;
    while let Some(c) = rest.chars().next() {
        if let Some((to, _, after)) = link_at(rest) {
            out.push_str(title_of(to).as_deref().unwrap_or("…"));
            rest = after;
            continue;
        }
        let next = rest.chars().nth(1).filter(char::is_ascii_punctuation);
        if let ('\\', Some(n)) = (c, next) {
            out.push(n);
            rest = &rest[2..];
            continue;
        }
        if !matches!(c, '*' | '`') {
            out.push(c);
        }
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// The notes of one brain, by uid: which ones there are, and what a link may show. Made from
/// what the caller read; two files with one uid are a uid nobody can link to.
#[derive(Debug, Default)]
pub struct Shelf {
    notes: BTreeMap<String, Vec<Kept>>,
    /// Files that could not be read, or whose name is not the uid written in them.
    pub odd: Vec<(String, &'static str)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Kept {
    path: String,
    title: String,
    for_ai: bool,
}

impl Shelf {
    /// Take in one file: its path in the brain (`/` between folders) and what is in it.
    pub fn put(&mut self, path: &str, file: &str) {
        let name = path.rsplit('/').next().unwrap_or(path);
        let stem = name.strip_suffix(".md").unwrap_or(name);
        let read = match read(file) {
            Ok(r) => r,
            Err(e) => {
                // its name still has the uid: a link would open this file
                if uid_ok(stem) {
                    self.keep(stem, path, String::new(), false);
                }
                self.odd.push((path.to_string(), e));
                return;
            }
        };
        let uid = read.uid().unwrap_or("").to_string();
        if uid != stem {
            if uid_ok(stem) {
                self.keep(stem, path, String::new(), false);
            }
            self.odd.push((path.to_string(), "note_name_not_uid"));
            return;
        }
        let title = read.title().unwrap_or("").to_string();
        self.keep(&uid, path, title, read.for_ai());
    }

    fn keep(&mut self, uid: &str, path: &str, title: String, for_ai: bool) {
        self.notes.entry(uid.to_string()).or_default().push(Kept {
            path: path.to_string(),
            title,
            for_ai,
        });
    }

    /// The title a link to `uid` shows. Not there, there twice and not for an AI are one answer.
    pub fn title_of(&self, uid: &str) -> Option<String> {
        match self.notes.get(uid)?.as_slice() {
            [k] if k.for_ai => Some(k.title.clone()),
            _ => None,
        }
    }

    /// The uids more than one file has, and those files.
    pub fn twice(&self) -> Vec<(&str, Vec<&str>)> {
        self.notes
            .iter()
            .filter(|(_, k)| k.len() > 1)
            .map(|(u, k)| (u.as_str(), k.iter().map(|k| k.path.as_str()).collect()))
            .collect()
    }
}
