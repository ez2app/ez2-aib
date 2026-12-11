// SPDX-License-Identifier: Apache-2.0
//! Which of the main site's files may go (COPY r7 `copyfiles.py` `pick`, rule for rule).
//!
//! The host lists `wp-content` with `find wp-content -mindepth 1 -printf '%y %s %P\0'`
//! (a kind letter, a size, a path, each line ending in NUL). Out come the files that go,
//! with their sizes, and what stays, counted under a name that may be shown (the plan's
//! LEFT). The rules:
//! - `plugins` / `themes`: a file at their top is `index.php` or one of the list's
//!   `*_left`, else stop; a folder of the list goes, but not its hidden parts nor its log,
//!   archive or key files, and never a link; a folder of `*_left` stays; any other stops;
//!   every folder of the list must be there.
//! - `uploads`: a file in a year / month folder (`20yy/mm/…`) or in a folder of the list,
//!   with an end of `uploads_ends`, not hidden; of the year / month folders only the files
//!   of the attachments that go ([`super::attach`]).
//! - anything else in `wp-content` stays.
//!
//! The digits of a year / month are ASCII only (r7's Python took any Unicode digit there:
//! stricter here, such a folder's files stay).

use super::attach::Attached;
use super::list::List;
use super::names;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Ends of files of a plugin or theme of the list that never go.
pub const SKIP_END: [&str; 13] = [
    "log", "sql", "bak", "old", "zip", "gz", "tar", "wpress", "env", "pem", "key", "p12", "pfx",
];

/// What goes (`go`: path under `wp-content` → size) and what stays (`left`: a shown name
/// → how many).
#[derive(PartialEq, Eq)]
pub struct Picked {
    pub go: BTreeMap<Vec<u8>, u64>,
    pub left: BTreeMap<String, u64>,
}

impl core::fmt::Debug for Picked {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Picked({} go, {} left)", self.go.len(), self.left.len())
    }
}

struct Line<'a> {
    kind: u8,
    size: u64,
    path: &'a [u8],
}

fn line(e: &[u8]) -> Option<Line<'_>> {
    let (&kind, rest) = e.split_first()?;
    let rest = rest.strip_prefix(b" ")?;
    let sp = rest.iter().position(|&c| c == b' ')?;
    let (digits, path) = (&rest[..sp], &rest[sp + 1..]);
    if !kind.is_ascii_alphabetic() || digits.is_empty() || path.is_empty() {
        return None;
    }
    let mut size: u64 = 0;
    for &d in digits {
        if !d.is_ascii_digit() {
            return None;
        }
        size = size.checked_mul(10)?.checked_add(u64::from(d - b'0'))?;
    }
    Some(Line { kind, size, path })
}

fn on(list: &[String], name: &[u8]) -> bool {
    list.iter().any(|x| x.as_bytes() == name)
}

fn ascii_digits(s: &[u8]) -> bool {
    s.iter().all(u8::is_ascii_digit)
}

/// The end of a file's name, as r7 took it: after the last dot, lowered; none without a dot.
fn end_of(name: &[u8]) -> Vec<u8> {
    match name.iter().rposition(|&c| c == b'.') {
        Some(at) => name[at + 1..].to_ascii_lowercase(),
        None => Vec::new(),
    }
}

fn shown_end(end: &[u8]) -> String {
    match core::str::from_utf8(end) {
        Ok(s)
            if (1..=6).contains(&s.len())
                && s.bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()) =>
        {
            String::from(s)
        }
        _ => String::from("<odd>"),
    }
}

/// `pick`: `found` is what `find` gave, `att` the files of the attachments that go.
pub fn pick(found: &[u8], list: &List, att: &Attached) -> Result<Picked, &'static str> {
    let Some(body) = found.strip_suffix(b"\0") else {
        return Err("files_list_not_whole");
    };
    let mut go = BTreeMap::new();
    let mut left: BTreeMap<String, u64> = BTreeMap::new();
    let mut seen: [BTreeSet<&[u8]>; 2] = [BTreeSet::new(), BTreeSet::new()];
    for e in body.split(|&c| c == 0) {
        let Line { kind, size, path } = line(e).ok_or("files_line_does_not_read")?;
        let part: Vec<&[u8]> = path.split(|&c| c == b'/').collect();
        if part
            .iter()
            .any(|p| p.is_empty() || *p == b"." || *p == b"..")
            || go.contains_key(path)
        {
            return Err("file_name_does_not_read");
        }
        let top = part[0];
        let end = end_of(part[part.len() - 1]);
        let hidden = |from: usize| part[from..].iter().any(|p| p.starts_with(b"."));
        let pt = match top {
            b"plugins" => Some((0, "plugins", &list.plugins, &list.plugins_left)),
            b"themes" => Some((1, "themes", &list.themes, &list.themes_left)),
            _ => None,
        };
        let why: Option<String> = if let Some((i, name, these, those)) = pt {
            if part.len() == 1 {
                continue;
            }
            let shown = names::file_name(part[1]);
            if part.len() == 2 && kind == b'f' {
                if part[1] != b"index.php" && !on(those, part[1]) {
                    return Err("file_not_on_the_list");
                }
                Some(format!("{name} {shown}"))
            } else if on(these, part[1]) {
                seen[i].insert(part[1]);
                if kind != b'f' && kind != b'd' {
                    return Err("link_in_a_folder_of_the_list");
                }
                let skip = kind == b'f' && SKIP_END.iter().any(|s| s.as_bytes() == end.as_slice());
                if hidden(2) || skip {
                    Some(format!("{name} {shown}: hidden, log, archive or key files"))
                } else {
                    None
                }
            } else if on(those, part[1]) {
                Some(format!("{name} {shown}"))
            } else {
                return Err("folder_not_on_the_list");
            }
        } else if top == b"uploads" {
            let dated = part.len() > 3
                && part[1].len() == 4
                && part[1].starts_with(b"20")
                && ascii_digits(part[1])
                && part[2].len() == 2
                && (part[2][0] == b'0' || part[2][0] == b'1')
                && ascii_digits(part[2]);
            let listed = part.len() > 2 && on(&list.uploads, part[1]);
            if kind == b'd' {
                continue;
            }
            let end_ok = list
                .uploads_ends
                .iter()
                .any(|x| x.as_bytes() == end.as_slice());
            if kind != b'f' || !(dated || listed) || !end_ok || hidden(0) {
                let folder = if part.len() > 2 {
                    names::file_name(part[1])
                } else {
                    String::from("(top)")
                };
                Some(format!("uploads {folder} .{}", shown_end(&end)))
            } else if !on(&list.uploads, part[1]) && !att.contains(path) {
                Some(format!(
                    "uploads {}: not of a page that goes",
                    names::file_name(part[1])
                ))
            } else {
                None
            }
        } else {
            Some(format!("other {}", names::file_name(top)))
        };
        if kind == b'd' {
            continue;
        }
        match why {
            Some(w) => *left.entry(w).or_insert(0) += 1,
            None => {
                go.insert(path.to_vec(), size);
            }
        }
    }
    for (i, these) in [&list.plugins, &list.themes].into_iter().enumerate() {
        if these.iter().any(|x| !seen[i].contains(x.as_bytes())) {
            return Err("folder_of_the_list_not_there");
        }
    }
    Ok(Picked { go, left })
}

#[cfg(test)]
mod tests;
