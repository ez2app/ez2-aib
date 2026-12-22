//! What the recorder in the test wrote (`hook/record.cjs`), judged.

use crate::ledger::Seen;
use crate::print::Tree;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Line {
    e: String,
    pid: u64,
    /// path
    p: Option<String>,
    /// sum
    h: Option<String>,
    /// kind of thing that is there
    s: Option<String>,
    /// name of a stem
    n: Option<String>,
    /// where the first bytes were kept
    k: Option<String>,
    was: Option<String>,
    why: Option<String>,
    of: u64,
}

/// A file of the project that the test wrote, with its first bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wrote {
    pub file: String,
    pub kept: PathBuf,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Trace {
    pub seen: Seen,
    pub cannot: BTreeSet<String>,
    pub wrote: Vec<Wrote>,
}

/// Read the whole trace. `tree` is the project; the paths come out as [`Tree::name`] has them.
pub fn read(text: &str, tree: &Tree) -> Trace {
    let mut t = Trace::default();
    let mut lines = Vec::new();
    for l in text.split_inclusive('\n') {
        match serde_json::from_str::<Line>(l) {
            Ok(l) => lines.push(l),
            Err(_) => {
                t.cannot.insert("ended-early".into());
            }
        }
    }
    whole(&lines, &mut t.cannot);
    // folders this run made for itself outside the project; what is in them is its own
    let made: Vec<PathBuf> = lines
        .iter()
        .filter(|l| l.e == "made")
        .filter_map(|l| l.p.as_ref().map(PathBuf::from))
        .filter(|p| !p.starts_with(tree.root()))
        .collect();
    let own = |p: &str| made.iter().any(|m| Path::new(p).starts_with(m));
    let mut stems = BTreeMap::new();
    for l in &lines {
        if l.e == "cannot" {
            t.cannot
                .insert(l.why.clone().unwrap_or_else(|| "recorder".into()));
        }
        let Some(p) = l.p.as_deref() else { continue };
        if l.e == "made" {
            if Path::new(p).starts_with(tree.root()) {
                t.cannot.insert("writes-outside".into());
            }
            continue;
        }
        if own(p) {
            continue;
        }
        let name = tree.name(p);
        // the same question with two answers in one run: something moved under it
        let twice = match l.e.as_str() {
            "file" => t
                .seen
                .files
                .insert(name, l.h.clone())
                .is_some_and(|w| w != l.h),
            "dir" => {
                let h = l.h.clone().unwrap_or_default();
                t.seen.dirs.insert(name, h.clone()).is_some_and(|w| w != h)
            }
            "stat" => {
                let s = l.s.clone().unwrap_or_default();
                t.seen.asked.insert(name, s.clone()).is_some_and(|w| w != s)
            }
            "stem" => {
                let h = l.h.clone().unwrap_or_default();
                let at = (name, l.n.clone().unwrap_or_default());
                stems.insert(at, h.clone()).is_some_and(|w| w != h)
            }
            "write" => {
                t.cannot.insert("writes-outside".into());
                if let (Some(k), Some("file")) = (&l.k, l.was.as_deref()) {
                    t.wrote.push(Wrote {
                        file: name,
                        kept: PathBuf::from(k),
                    });
                }
                false
            }
            "gone" => {
                t.cannot.insert("writes-outside".into());
                false
            }
            _ => false,
        };
        if twice {
            t.cannot.insert("changed-while-running".into());
        }
    }
    t.seen.stems = stems.into_iter().map(|((p, n), h)| (p, n, h)).collect();
    // a file that was read is not also asked about
    let read: Vec<String> = t.seen.files.keys().cloned().collect();
    for f in read {
        if t.seen.asked.get(&f).is_some_and(|s| s == "file") {
            t.seen.asked.remove(&f);
        }
    }
    t
}

/// Every process has a begin and an end, and every program started is one of them.
fn whole(lines: &[Line], cannot: &mut BTreeSet<String>) {
    let mut open: BTreeMap<u64, (u32, u32)> = BTreeMap::new();
    for l in lines {
        let c = open.entry(l.pid).or_default();
        c.0 += u32::from(l.e == "begin");
        c.1 += u32::from(l.e == "end");
    }
    for l in lines.iter().filter(|l| l.e == "child") {
        open.entry(l.of).or_default();
    }
    if open.is_empty() || open.values().any(|(b, e)| *b == 0 || b != e) {
        cannot.insert("ended-early".into());
    }
}

/// What was read is still what is there: the first thing that is not, by name.
pub fn first_change(seen: &Seen, tree: &Tree) -> Option<(&'static str, String)> {
    for (p, h) in &seen.files {
        if tree.file(p) != *h {
            return Some(("file-changed", p.clone()));
        }
    }
    for (p, h) in &seen.dirs {
        if tree.dir(p).as_ref() != Some(h) {
            return Some(("folder-changed", p.clone()));
        }
    }
    for (p, s) in &seen.asked {
        let now = tree.stat(p);
        if now != s {
            let why = if s == "none" {
                "new-file"
            } else {
                "file-changed"
            };
            return Some((why, p.clone()));
        }
    }
    for (p, n, h) in &seen.stems {
        if tree.stem(p, n) != *h {
            let at = if p == "." {
                n.clone()
            } else {
                format!("{p}/{n}")
            };
            return Some(("new-file", at));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(root: &Path, text: &str) -> Trace {
        let r = root.to_string_lossy().replace('\\', "\\\\");
        read(&text.replace("ROOT", &r), &Tree::new(root))
    }

    const B: &str = "{\"e\":\"begin\",\"pid\":1}\n";
    const E: &str = "{\"e\":\"end\",\"pid\":1}\n";

    #[test]
    fn a_whole_trace_has_nothing_it_cannot_tell() {
        let d = tempfile::tempdir().unwrap();
        let t = at(
            d.path(),
            &format!("{B}{{\"e\":\"file\",\"pid\":1,\"p\":\"ROOT/a\",\"h\":\"1\"}}\n{E}"),
        );
        assert_eq!(t.cannot, BTreeSet::new());
        assert_eq!(t.seen.files["a"], Some("1".into()));
    }

    #[test]
    fn a_missing_end_or_child_is_not_whole() {
        let d = tempfile::tempdir().unwrap();
        for text in [
            String::new(),
            B.into(),
            E.into(),
            format!("{B}{{\"e\":\"child\",\"pid\":1,\"of\":2}}\n{E}"),
            format!("{B}{{\"e\":\"child\",\"pid\":1,\"of\":0}}\n{E}"),
            format!(
                "{B}{{\"e\":\"child\",\"pid\":1,\"of\":2}}\n{{\"e\":\"begin\",\"pid\":2}}\n{E}"
            ),
            format!("{B}{E}{{\"e\":\"fi"),
        ] {
            assert!(at(d.path(), &text).cannot.contains("ended-early"), "{text}");
        }
        let both = format!(
            "{B}{{\"e\":\"begin\",\"pid\":2}}\n{{\"e\":\"end\",\"pid\":2}}\n{{\"e\":\"child\",\"pid\":1,\"of\":2}}\n{E}"
        );
        assert_eq!(at(d.path(), &both).cannot, BTreeSet::new());
    }

    #[test]
    fn its_own_scratch_is_no_input_and_the_project_is_no_scratch() {
        let d = tempfile::tempdir().unwrap();
        let t = at(
            d.path(),
            &format!(
                "{B}{{\"e\":\"made\",\"pid\":1,\"p\":\"/scratch/x\"}}\n\
                 {{\"e\":\"write\",\"pid\":1,\"p\":\"/scratch/x/w\",\"was\":\"none\"}}\n\
                 {{\"e\":\"file\",\"pid\":1,\"p\":\"/scratch/x/w\",\"h\":\"1\"}}\n{E}"
            ),
        );
        assert_eq!(t.cannot, BTreeSet::new());
        assert!(t.seen.files.is_empty());
        let t = at(
            d.path(),
            &format!("{B}{{\"e\":\"made\",\"pid\":1,\"p\":\"ROOT/x\"}}\n{E}"),
        );
        assert!(t.cannot.contains("writes-outside"));
        let t = at(
            d.path(),
            &format!(
                "{B}{{\"e\":\"write\",\"pid\":1,\"p\":\"/scratch/xy\",\"was\":\"none\"}}\n{E}"
            ),
        );
        assert!(t.cannot.contains("writes-outside"));
    }

    #[test]
    fn two_answers_in_one_run_cannot_be_told() {
        let d = tempfile::tempdir().unwrap();
        let f = |h: &str| format!("{{\"e\":\"file\",\"pid\":1,\"p\":\"ROOT/a\",\"h\":\"{h}\"}}\n");
        let t = at(d.path(), &format!("{B}{}{}{E}", f("1"), f("1")));
        assert_eq!(t.cannot, BTreeSet::new());
        let t = at(d.path(), &format!("{B}{}{}{E}", f("1"), f("2")));
        assert!(t.cannot.contains("changed-while-running"));
    }
}
