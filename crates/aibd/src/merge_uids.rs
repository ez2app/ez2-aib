//! The uids of the notes a brain merge copies ([`crate::merge_notes`]). A note's uid is its name
//! in the whole library (1.x: `uid:` in its head, `<uid>.md` its file, `[[uid]]` its links), so
//! a copy that kept it left two notes with one uid: Obsidian opened whichever it liked, and 1.x
//! `aib vault doctor` listed both for a person to sort out.
//!
//! - The note in the merged brain keeps its uid (that folder is only read). Its copy gets a new
//!   one and says whose copy it is in `duplicate_of`, as 1.x does for a copy it finds
//!   (`aib/tools/vault/uid_layout_convert.py`); `append_route` and `record_id` leave the copy,
//!   which is not that record (`vault_cli.py` doctor).
//! - A link from one copied note to another follows to the copy: `[[uid]]` with or without a
//!   heading or words, `](…/uid.md)`, and the uids listed in [`LINK_KEYS`]. A link to a note that
//!   was not copied stays as it is, and so does one written another way (`[x]: uid.md`, `<a>`):
//!   it goes to the note in the merged brain, which is still there.
//! - All of it happens in the copy's own hidden folder before it is put in place, so the
//!   manifest's sha256 is the finished file's and an undo works as before.
//! - Left as they were: a note with no `uid:` in its head (a file name of six letters or digits
//!   may be a person's own, `202612.md`), and a `.md` that is not UTF-8.

use std::collections::{BTreeMap, HashSet};
use std::io::Write;
use std::path::Path;

/// 1.x `ez2-note-time-base36-v1`: seconds since 2020-01-01, base 36, six characters.
const EPOCH_SECS: u64 = 1_577_836_800;
/// Head keys that list other notes' uids.
const LINK_KEYS: [&str; 4] = [
    "custom.aib.overview_sources",
    "custom.aib.related_uids",
    "custom.aib.supersedes",
    "previous_uid",
];
/// Head keys a copy does not take over; `duplicate_of` is written anew.
const NOT_COPIED: [&str; 4] = [
    "append_route",
    "record_id",
    "duplicate_of",
    "custom.aib.note_id",
];

/// Six of 0-9 a-z.
pub fn uid_ok(s: &str) -> bool {
    s.len() == 6
        && s.bytes()
            .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase())
}

/// Where a note's head ends (its closing `---` line included), when it has one. As the repo's
/// other readers take it: a byte order mark before it and spaces after a `---` are nothing.
fn head_end(text: &str) -> Option<usize> {
    let mut at = 0;
    for (i, line) in text.split_inclusive('\n').enumerate() {
        at += line.len();
        let line = if i == 0 {
            line.trim_start_matches('\u{feff}')
        } else {
            line
        };
        let is_rule = line.trim_end() == "---";
        if i == 0 && !is_rule {
            return None;
        }
        if i > 0 && is_rule {
            return Some(at);
        }
    }
    None
}

/// The key a head line starts (`None`: a line that belongs to the key above it).
fn key_of(line: &str) -> Option<&str> {
    if line.starts_with([' ', '\t', '-', '#']) {
        return None;
    }
    line.split_once(':')
        .map(|(k, _)| k.trim().trim_matches(['"', '\'']))
}

/// The uid a note's head says.
pub fn uid_of(text: &str) -> Option<&str> {
    text[..head_end(text)?]
        .lines()
        .filter(|l| key_of(l) == Some("uid"))
        .find_map(|l| l.split_once(':'))
        .map(|(_, v)| v.split(" #").next().unwrap_or(v))
        .map(|v| v.trim().trim_matches(['"', '\'']))
        .filter(|u| uid_ok(u))
}

/// A head line's list with each whole item `new_of` knows replaced; the rest byte for byte.
fn swap_items<'n>(line: &str, new_of: &dyn Fn(&str) -> Option<&'n str>) -> String {
    let (key, value) = match key_of(line) {
        Some(_) => line.split_at(line.find(':').map_or(0, |i| i + 1)),
        None => ("", line),
    };
    let mut out = key.to_owned();
    for piece in value.split_inclusive(['[', ']', ',', '"', '\'', '\n']) {
        let word = piece
            .trim_start_matches([' ', '\t', '-'])
            .trim_end_matches(['[', ']', ',', '"', '\'', '\n', '\r', ' ', '\t']);
        match new_of(word) {
            Some(new) => out.push_str(&piece.replacen(word, new, 1)),
            None => out.push_str(piece),
        }
    }
    out
}

/// Where `mark` next is, asked for places that only grow: each byte is looked at once however
/// many times it is asked, so a note of nothing but open brackets takes no longer than another.
struct Next<'a> {
    text: &'a str,
    mark: &'static str,
    /// The answer for every place up to it (`None`: no more of them).
    at: Option<usize>,
}

impl<'a> Next<'a> {
    fn new(text: &'a str, mark: &'static str) -> Self {
        let at = text.find(mark);
        Next { text, mark, at }
    }

    fn from(&mut self, place: usize) -> Option<usize> {
        if self.at.is_some_and(|a| a < place) {
            self.at = self.text[place..].find(self.mark).map(|i| place + i);
        }
        self.at
    }
}

/// `text` with every link to a uid in `map` going to the copy.
fn swap_links(text: &str, map: &BTreeMap<String, String>) -> String {
    let mut out = String::with_capacity(text.len());
    let next = |mark| Next::new(text, mark);
    let (mut wiki, mut plain) = (next("[["), next("]("));
    let (mut wiki_end, mut plain_end, mut line_end) = (next("]]"), next(")"), next("\n"));
    let mut done = 0;
    let mut place = 0;
    while let Some(at) = wiki.from(place).into_iter().chain(plain.from(place)).min() {
        let is_wiki = wiki.at == Some(at);
        let start = at + 2;
        place = start;
        let end = if is_wiki {
            &mut wiki_end
        } else {
            &mut plain_end
        }
        .from(start);
        let line = line_end.from(start).unwrap_or(text.len());
        let Some(end) = end.filter(|e| *e < line) else {
            continue;
        };
        // up to the next opening mark at most: what a link goes to has none in it
        let open = wiki.from(start).into_iter().chain(plain.from(start)).min();
        let to = &text[start..end.min(open.unwrap_or(end))];
        let stops: &[char] = if is_wiki {
            &['|', '#']
        } else {
            &['#', '?', '>', ' ']
        };
        let target = match to.find(stops) {
            Some(i) => &to[..i],
            None if start + to.len() == end => to,
            None => continue,
        };
        // a link in a sentence's own brackets goes to a file, not to a site
        let name_at = if is_wiki {
            0
        } else {
            target.rfind('/').map_or(0, |i| i + 1)
        };
        let name = target[name_at..].trim();
        let uid = name
            .strip_suffix(".md")
            .or(is_wiki.then_some(name))
            .filter(|_| !target.contains("://"))
            .unwrap_or_default();
        if let Some(new) = map.get(uid) {
            let from = start + name_at + target[name_at..].find(uid).unwrap_or(0);
            out.push_str(&text[done..from]);
            out.push_str(new);
            done = from + uid.len();
            place = done;
        }
    }
    out.push_str(&text[done..]);
    out
}

/// A copied note as it is kept: `own` is its uid and the new one (`None`: a note with no uid,
/// only its links move), `map` every copied note's.
pub fn renumbered(text: &str, own: Option<(&str, &str)>, map: &BTreeMap<String, String>) -> String {
    let Some(end) = head_end(text) else {
        return swap_links(text, map);
    };
    let (head, body) = text.split_at(end);
    let lines: Vec<&str> = head.split_inclusive('\n').collect();
    let mut out = String::with_capacity(text.len() + 32);
    let mut key = "";
    for (i, line) in lines.iter().enumerate() {
        let eol = if line.ends_with("\r\n") { "\r\n" } else { "\n" };
        if i == 0 {
            out.push_str(line);
            continue;
        }
        if i + 1 == lines.len() {
            if let Some((old, _)) = own {
                out.push_str(&format!("duplicate_of: {old}{eol}"));
            }
            out.push_str(line);
            continue;
        }
        key = key_of(line).unwrap_or(key);
        match own {
            Some((_, new)) if key == "uid" => out.push_str(&format!("uid: {new}{eol}")),
            Some(_) if NOT_COPIED.contains(&key) => {}
            Some((old, new)) if key == "aliases" => {
                out.push_str(&swap_items(line, &|w| (w == old).then_some(new)));
            }
            _ if LINK_KEYS.contains(&key) => {
                out.push_str(&swap_items(line, &|w| map.get(w).map(String::as_str)));
            }
            _ => out.push_str(line),
        }
    }
    out.push_str(&swap_links(body, map));
    out
}

/// New uids no note of the library has. Always of a second gone by, looked for backwards: a uid
/// is the second its note was written, so one ahead of now would be the next new note's.
struct Mint {
    /// The last second to give out.
    last: u64,
    taken: HashSet<String>,
}

/// The uid of a second since 2020.
fn uid_at(mut n: u64) -> String {
    let mut b = [b'0'; 6];
    for c in b.iter_mut().rev() {
        *c = b"0123456789abcdefghijklmnopqrstuvwxyz"[usize::try_from(n % 36).unwrap_or(0)];
        n /= 36;
    }
    b.iter().map(|c| char::from(*c)).collect()
}

impl Mint {
    /// A free uid just before `old`'s second, or before now for one of a time to come.
    fn uid(&mut self, old: &str) -> Result<String, &'static str> {
        let near = u64::from_str_radix(old, 36).map_or(self.last, |n| n.min(self.last));
        for n in (0..=near).rev().chain((near..=self.last).rev()) {
            let uid = uid_at(n);
            // one YAML would read as a number (`123456`, `12e456`) is passed over
            if uid.bytes().all(|c| c.is_ascii_digit() || c == b'e') {
                continue;
            }
            if self.taken.insert(uid.clone()) {
                return Ok(uid);
            }
        }
        Err("notes_copy_failed")
    }
}

/// Every uid the library uses: its `<uid>.md` files (hidden folders and links not entered) and
/// what 1.x lists in `.ez2/index/uid-index.json`. An index or a folder that is there and cannot
/// be read is not one that uses none: refused.
fn taken_in(library: &Path) -> Result<HashSet<String>, &'static str> {
    const UNREAD: &str = "notes_library_unread";
    let mut out: HashSet<String> = HashSet::new();
    let index = library.join(".ez2").join("index").join("uid-index.json");
    match std::fs::read(index) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(UNREAD),
        Ok(b) => {
            let listed: serde_json::Value = serde_json::from_slice(&b).map_err(|_| UNREAD)?;
            for i in listed["items"].as_array().ok_or(UNREAD)? {
                out.extend(i["uid"].as_str().map(str::to_owned));
            }
        }
    }
    let mut dirs = vec![library.to_path_buf()];
    while let Some(d) = dirs.pop() {
        let entries = match std::fs::read_dir(&d) {
            // gone since its own folder was listed
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && d != library => continue,
            r => r.map_err(|_| UNREAD)?,
        };
        for e in entries {
            let e = e.map_err(|_| UNREAD)?;
            let name = e.file_name().to_string_lossy().into_owned();
            // of the entry itself, so a link is neither
            let kind = e.file_type().map_err(|_| UNREAD)?;
            if kind.is_dir() && !name.starts_with('.') {
                dirs.push(e.path());
            } else if let Some(stem) = name.strip_suffix(".md").filter(|s| uid_ok(s)) {
                out.insert(stem.to_owned());
            }
        }
    }
    Ok(out)
}

fn write_new(at: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(at)?;
    f.write_all(bytes)?;
    f.sync_all()
}

/// One copied `.md`: which file, its text, its old uid and its new one (`None`: it has none).
struct Note {
    file: usize,
    text: String,
    own: Option<(String, String)>,
}

/// Give the notes copied into `staging` (`files`: path from it, sha256) uids of their own.
/// A refusal leaves `staging` half done: the caller removes it whole.
pub fn renumber(
    staging: &Path,
    files: &mut [(String, String)],
    library: &Path,
) -> Result<(), &'static str> {
    const BAD: &str = "notes_copy_failed";
    let mut notes: Vec<Note> = Vec::new();
    for (file, (rel, _)) in files.iter().enumerate() {
        if !rel.ends_with(".md") {
            continue;
        }
        let bytes = std::fs::read(staging.join(rel)).map_err(|_| BAD)?;
        if let Ok(text) = String::from_utf8(bytes) {
            let own = uid_of(&text).map(|u| (u.to_owned(), String::new()));
            notes.push(Note { file, text, own });
        }
    }
    if notes.iter().all(|n| n.own.is_none()) {
        return Ok(());
    }
    let mut mint = Mint {
        last: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
            .saturating_sub(EPOCH_SECS + 1),
        taken: taken_in(library)?,
    };
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    for (old, new) in notes.iter_mut().filter_map(|n| n.own.as_mut()) {
        *new = mint.uid(old)?;
        // two notes had one uid already: links go to the first, each gets its own
        map.entry(old.clone()).or_insert_with(|| new.clone());
    }
    for Note { file, text, own } in notes {
        let own = own.as_ref().map(|(a, b)| (a.as_str(), b.as_str()));
        let new_text = renumbered(&text, own, &map);
        let (rel, sha) = &mut files[file];
        let renamed = own.and_then(|(old, new)| {
            let dir = rel.strip_suffix(&format!("{old}.md"))?;
            (dir.is_empty() || dir.ends_with('/')).then(|| format!("{dir}{new}.md"))
        });
        if new_text == text && renamed.is_none() {
            continue;
        }
        if new_text.len() as u64 > crate::merge_notes::MAX_FILE_BYTES {
            return Err("notes_over_limit");
        }
        std::fs::remove_file(staging.join(&*rel)).map_err(|_| BAD)?;
        if let Some(r) = renamed {
            *rel = r;
        }
        write_new(&staging.join(&*rel), new_text.as_bytes()).map_err(|_| BAD)?;
        *sha = crate::brain_note::sha_hex(new_text.as_bytes());
    }
    files.sort();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::merge_notes::{copy_into, take_back, Copied};
    use std::path::PathBuf;

    const A: &str = "3n1620";
    const B: &str = "3n1621";

    /// `<library>/Brains/{one,two}`: two holds a uid note, one that links to it, and a plain file.
    fn library() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let t = tempfile::tempdir().unwrap();
        let (one, two) = (
            t.path().join("Brains").join("one"),
            t.path().join("Brains").join("two"),
        );
        std::fs::create_dir_all(&one).unwrap();
        std::fs::create_dir_all(two.join("sub")).unwrap();
        std::fs::write(
            two.join(format!("{A}.md")),
            format!("---\nuid: {A}\naliases: [\"{A}\", \"官網\"]\ntitle: \"官網\"\nappend_route: \"x.y\"\nrecord_id: \"r1\"\n---\n內文\n"),
        )
        .unwrap();
        std::fs::write(
            two.join("sub").join(format!("{B}.md")),
            format!(
                "---\nuid: \"{B}\"\ntitle: \"第二則\"\ncustom.aib.related_uids: [\"{A}\", \"3zzzzz\"]\ncustom.aib.supersedes:\n  - {A}\n---\n[[{A}]] [[{A}#頭|官網]] [[3zzzzz]] [看](../{A}.md)\n"
            ),
        )
        .unwrap();
        std::fs::write(two.join("plain.md"), format!("見 [[{A}|官網]]\n")).unwrap();
        (t, one, two)
    }

    /// Every file under `d` outside hidden folders: its path from `d` and its text.
    fn files(d: &Path) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        let mut dirs = vec![d.to_path_buf()];
        while let Some(x) = dirs.pop() {
            for e in std::fs::read_dir(&x).unwrap().flatten() {
                let p = e.path();
                if e.file_name().to_string_lossy().starts_with('.') {
                    continue;
                }
                if p.is_dir() {
                    dirs.push(p);
                } else {
                    let rel = p
                        .strip_prefix(d)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/");
                    out.insert(rel, std::fs::read_to_string(&p).unwrap());
                }
            }
        }
        out
    }

    /// uid in a note's head ⇒ the notes that carry it.
    fn carriers(lib: &Path) -> BTreeMap<String, Vec<String>> {
        let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (rel, text) in files(lib) {
            if let Some(u) = text.lines().find_map(|l| l.strip_prefix("uid: ")) {
                out.entry(u.trim_matches('"').to_owned())
                    .or_default()
                    .push(rel);
            }
        }
        out
    }

    #[test]
    fn a_merge_leaves_no_two_notes_with_one_uid() {
        let (t, one, two) = library();
        let before = files(&two);
        copy_into(&two, &one, "rk-two", t.path()).unwrap();
        let twice: Vec<_> = carriers(t.path())
            .into_iter()
            .filter(|(_, v)| v.len() > 1)
            .collect();
        assert!(twice.is_empty(), "reason: uid_twice {twice:?}");
        let names: Vec<String> = files(t.path())
            .keys()
            .filter_map(|r| r.rsplit('/').next().map(str::to_owned))
            .filter(|n| n == &format!("{A}.md") || n == &format!("{B}.md"))
            .collect();
        assert_eq!(names.len(), 2, "reason: uid_file_name_twice {names:?}");
        assert_eq!(files(&two), before, "reason: merged_brain_changed");
    }

    fn secs_of(uid: &str) -> u64 {
        u64::from_str_radix(uid, 36).unwrap()
    }

    #[test]
    fn a_copy_never_takes_a_uid_of_the_time_to_come() {
        let (t, one, two) = library();
        // fifty notes of this very time, and one dated far ahead
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
            - EPOCH_SECS;
        for i in 0..50 {
            let u = uid_at(now - i);
            std::fs::write(two.join(format!("{u}.md")), format!("---\nuid: {u}\n---\n")).unwrap();
        }
        std::fs::write(two.join("zzzzzz.md"), "---\nuid: zzzzzz\n---\n").unwrap();
        let c = copy_into(&two, &one, "rk-two", t.path()).unwrap();
        let made = carriers(&one.join(&c.folder));
        assert_eq!(made.len(), 53);
        for (uid, at) in &made {
            assert!(
                secs_of(uid) < now,
                "reason: uid_of_a_note_not_written_yet {uid} {at:?}"
            );
        }
        // a copy sorts near the note it is of
        let near = files(&one.join(&c.folder))
            .into_values()
            .find(|x| x.contains(&format!("duplicate_of: {A}\n")))
            .unwrap();
        assert!(secs_of(A) - secs_of(uid_of(&near).unwrap()) < 50);
    }

    #[test]
    fn a_head_written_a_little_differently_is_a_head_all_the_same() {
        let heads = [
            format!("\u{feff}---\nuid: {A}\n---\n"),
            format!("--- \nuid: {A}\n---\n"),
            format!("---\nuid: {A}\n---  \n"),
            format!("---\nuid: {A} # 官網\n---\n"),
            format!("---\n\"uid\": {A}\n---\n"),
        ];
        for h in heads {
            assert_eq!(uid_of(&h), Some(A), "reason: uid_twice {h:?}");
            let map = BTreeMap::from([(A.to_owned(), "3x0000".to_owned())]);
            let new = renumbered(&h, Some((A, "3x0000")), &map);
            assert_eq!(uid_of(&new), Some("3x0000"), "reason: uid_twice {new:?}");
            assert!(
                new.contains(&format!("\nduplicate_of: {A}\n---")),
                "{new:?}"
            );
        }
        // a rule inside a note is no head
        assert_eq!(uid_of(&format!("x\n---\nuid: {A}\n---\n")), None);
    }

    #[test]
    fn a_note_of_nothing_but_open_brackets_does_not_hold_the_merge() {
        let map = BTreeMap::from([(A.to_owned(), "3x0000".to_owned())]);
        let began = std::time::Instant::now();
        for piece in ["[[ ", "](", "[[ \n", "[[a|", "](a "] {
            let mut text = piece.repeat(1_000_000 / piece.len());
            // the closing marks at the very end, and a true link among them
            text.push_str(&format!(" [[{A}]] ]] )"));
            let new = swap_links(&text, &map);
            assert!(new.ends_with(" [[3x0000]] ]] )"), "reason: link_lost");
            assert_eq!(new.len(), text.len());
        }
        assert!(
            began.elapsed() < std::time::Duration::from_secs(20),
            "reason: time_grows_with_the_square"
        );
    }

    #[test]
    fn uids_in_use_that_cannot_be_read_stop_the_copy() {
        let (t, one, two) = library();
        let index = t.path().join(".ez2").join("index");
        std::fs::create_dir_all(&index).unwrap();
        for bad in ["{\"items\": [", "{}"] {
            std::fs::write(index.join("uid-index.json"), bad).unwrap();
            assert_eq!(
                copy_into(&two, &one, "rk-two", t.path()),
                Err("notes_library_unread"),
                "reason: unread_as_none_in_use"
            );
            assert_eq!(std::fs::read_dir(&one).unwrap().count(), 0);
        }
        std::fs::write(index.join("uid-index.json"), "{\"items\": []}").unwrap();
        assert!(copy_into(&two, &one, "rk-two", t.path()).is_ok());
    }

    #[test]
    fn a_note_grown_past_the_limit_by_its_new_head_refuses_the_copy() {
        let (t, one, two) = library();
        let head = "---\nuid: 3n1622\n---\n";
        let max = usize::try_from(crate::merge_notes::MAX_FILE_BYTES).unwrap();
        let text = format!("{head}{}", "x".repeat(max - head.len()));
        std::fs::write(two.join("3n1622.md"), text).unwrap();
        assert_eq!(
            copy_into(&two, &one, "rk-two", t.path()),
            Err("notes_over_limit"),
            "reason: undo_would_not_take_it_back"
        );
    }

    #[test]
    fn a_summarys_sources_follow_and_its_note_id_stays_with_the_first() {
        let map = BTreeMap::from([(B.to_owned(), "3x0001".to_owned())]);
        let text = format!(
            "---\nuid: {A}\ncustom.aib.note_id: n1\ncustom.aib.overview_sources: [{B}]\n---\n"
        );
        assert_eq!(
            renumbered(&text, Some((A, "3x0000")), &map),
            format!(
                "---\nuid: 3x0000\ncustom.aib.overview_sources: [3x0001]\nduplicate_of: {A}\n---\n"
            ),
            "reason: sources_left_or_note_id_twice"
        );
    }

    #[test]
    fn a_copy_says_whose_it_is_and_its_links_go_to_the_other_copies() {
        let (t, one, two) = library();
        let c = copy_into(&two, &one, "rk-two", t.path()).unwrap();
        let made = files(&one.join(&c.folder));
        let of = |old: &str| {
            let mark = format!("\nduplicate_of: {old}\n");
            let (rel, text) = made
                .iter()
                .find(|(_, x)| x.contains(&mark))
                .unwrap_or_else(|| panic!("reason: not_said_whose_copy {made:?}"));
            (rel.clone(), text.clone(), uid_of(text).unwrap().to_owned())
        };
        let (a_rel, a_text, a) = of(A);
        let (b_rel, b_text, b) = of(B);
        assert_eq!((a_rel, b_rel), (format!("{a}.md"), format!("sub/{b}.md")));
        assert_eq!(
            a_text,
            format!("---\nuid: {a}\naliases: [\"{a}\", \"官網\"]\ntitle: \"官網\"\nduplicate_of: {A}\n---\n內文\n"),
            "reason: head_wrong"
        );
        // 3zzzzz was not copied: every link to it stays
        assert_eq!(
            b_text,
            format!(
                "---\nuid: {b}\ntitle: \"第二則\"\ncustom.aib.related_uids: [\"{a}\", \"3zzzzz\"]\ncustom.aib.supersedes:\n  - {a}\nduplicate_of: {B}\n---\n[[{a}]] [[{a}#頭|官網]] [[3zzzzz]] [看](../{a}.md)\n"
            ),
            "reason: links_wrong"
        );
        assert_eq!(made["plain.md"], format!("見 [[{a}|官網]]\n"));
    }

    #[test]
    fn an_undo_still_takes_every_copy_back_and_a_second_merge_gets_uids_of_its_own() {
        let (t, one, two) = library();
        let before = files(&two);
        let c = copy_into(&two, &one, "rk-two", t.path()).unwrap();
        // the manifest is what an undo reads after a restart
        assert_eq!(Copied::from_json(&c.to_json()), Some(c.clone()));
        let c2 = copy_into(&two, &one, "rk-two", t.path()).unwrap();
        let twice: Vec<_> = carriers(t.path())
            .into_iter()
            .filter(|(_, v)| v.len() > 1)
            .collect();
        assert!(twice.is_empty(), "reason: uid_twice {twice:?}");
        let undo = tempfile::tempdir().unwrap();
        for x in [c, c2] {
            let r = take_back(&one, &x, undo.path());
            assert_eq!((r.moved, r.changed), (3, vec![]), "reason: not_taken_back");
        }
        assert!(files(&one).is_empty(), "reason: copy_left");
        assert_eq!(files(&two), before, "reason: merged_brain_changed");
    }

    #[test]
    fn two_notes_that_had_one_uid_already_each_get_their_own() {
        let (t, one, two) = library();
        std::fs::copy(
            two.join(format!("{A}.md")),
            two.join("sub").join(format!("{A}.md")),
        )
        .unwrap();
        let c = copy_into(&two, &one, "rk-two", t.path()).unwrap();
        let there = carriers(&one.join(&c.folder));
        assert_eq!(there.len(), 3, "reason: uid_twice {there:?}");
    }

    #[test]
    fn what_carries_no_uid_is_copied_byte_for_byte() {
        let (t, one, two) = library();
        // a person's own name of six digits, a head without a uid, one of another shape, no text
        let kept: [(&str, &[u8]); 4] = [
            ("202612.md", b"month"),
            ("notes.md", b"---\ntitle: x\n---\nuid: 3n1620\n"),
            ("odd.md", b"---\nuid: brn_x1\n---\r\n"),
            ("bin.md", b"\xff\xfe[[3n1620]]"),
        ];
        for (n, b) in kept {
            std::fs::write(two.join(n), b).unwrap();
        }
        let c = copy_into(&two, &one, "rk-two", t.path()).unwrap();
        for (n, b) in kept {
            assert_eq!(
                std::fs::read(one.join(&c.folder).join(n)).unwrap(),
                b,
                "reason: changed {n}"
            );
        }
    }

    #[test]
    fn a_head_keeps_its_line_ends_and_a_list_under_a_key_not_copied_goes_with_it() {
        let map = BTreeMap::from([(A.to_owned(), "3x0000".to_owned())]);
        let text =
            "---\r\nrecord_id:\r\n  - r1\r\nuid: '3n1620'\r\nduplicate_of: 3a0000\r\n---\r\nx";
        assert_eq!(
            renumbered(text, Some((A, "3x0000")), &map),
            "---\r\nuid: 3x0000\r\nduplicate_of: 3n1620\r\n---\r\nx"
        );
        // a link to a site that ends the same is not a note's
        let site = "[a](https://x.test/3n1620.md) [[b/3n1620]] [[3n1620";
        assert_eq!(
            renumbered(site, None, &map),
            site,
            "reason: site_link_moved"
        );
    }

    #[test]
    fn a_new_uid_is_one_nobody_has_and_never_reads_as_a_number() {
        let d = tempfile::tempdir().unwrap();
        let index = d.path().join(".ez2").join("index");
        std::fs::create_dir_all(&index).unwrap();
        std::fs::write(
            index.join("uid-index.json"),
            r#"{"items": [{"uid": "3n000b"}]}"#,
        )
        .unwrap();
        std::fs::create_dir_all(d.path().join("Brains")).unwrap();
        std::fs::write(d.path().join("Brains").join("3n000a.md"), "").unwrap();
        let mut m = Mint {
            last: secs_of("3n00zz"),
            taken: taken_in(d.path()).unwrap(),
        };
        assert_eq!(m.uid("3n000b").unwrap(), "3n0009", "reason: uid_taken");
        assert_eq!(m.uid("3n0009").unwrap(), "3n0008");
        // of a time to come: from now back
        assert_eq!(m.uid("3n1000").unwrap(), "3n00zz", "reason: uid_ahead");
        let mut m = Mint {
            last: secs_of("12000b"),
            taken: HashSet::from(["12000b".into(), "12000a".into()]),
        };
        assert_eq!(
            m.uid("12000b").unwrap(),
            "11zzzz",
            "reason: reads_as_a_number"
        );
        // nothing free before the note's own second: any second gone by
        let mut m = Mint {
            last: secs_of("00000b"),
            taken: HashSet::from(["00000a".into()]),
        };
        assert_eq!(m.uid("00000a").unwrap(), "00000b");
        assert!(m.uid("00000a").is_err());
    }
}
