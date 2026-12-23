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
    /// its number among the lines of this process, from 1
    q: u64,
    /// path
    p: Option<String>,
    /// sum
    h: Option<String>,
    /// kind of thing that is there
    s: Option<String>,
    /// its size, and when it was changed (ns since 1970)
    z: Option<String>,
    t: Option<String>,
    /// what a link says
    l: Option<String>,
    /// the Node that wrote this
    node: Option<String>,
    /// name of a stem
    n: Option<String>,
    /// where the first bytes were kept
    k: Option<String>,
    was: Option<String>,
    why: Option<String>,
    /// it has another name too: "over" = it is written under both, "off" = only this one goes
    two: Option<String>,
    /// the program started; in a `begin`: the one that started this
    of: u64,
    /// the other names of `p`, through links
    r: Vec<String>,
    /// the file has more names that are no links
    m: bool,
}

/// A file of the project that the test wrote, with its first bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wrote {
    pub file: String,
    /// Where the bytes it had are; `None` = they could not be kept.
    pub kept: Option<PathBuf>,
    /// It was not there before, or it was most likely the test itself that had written it.
    pub new: bool,
    /// Nothing had this name when the test began.
    pub born: bool,
    /// Size and time it had.
    pub was: Option<(String, String)>,
    /// The line of the trace that says so.
    pub line: usize,
    /// Size and time when a process of the test itself last wrote it, one for each that did.
    pub left: Vec<(String, String)>,
    /// The names it had before in this run, when it was moved here.
    pub names: Vec<String>,
    /// A program that was started writes to it as well.
    pub lent: bool,
    /// Taken for output, with nothing that proves it, and too much to be copied.
    pub unsure: bool,
}

/// What stands for the sum of a file that is too big to be read each time.
pub fn big_sum(size: &str, time: &str) -> String {
    format!("{size} bytes of {time}")
}

impl Wrote {
    /// The sum of the bytes it had.
    pub fn sum(&self) -> Option<String> {
        let b = std::fs::read(self.kept.as_ref()?).ok()?;
        Some(crate::print::sum(&b))
    }

    /// The same for one that was too big to be copied: its size and time.
    pub fn sum_or_size(&self) -> Option<String> {
        let big = |(z, t): &(String, String)| big_sum(z, t);
        self.sum().or_else(|| self.was.as_ref().map(big))
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Trace {
    pub seen: Seen,
    pub cannot: BTreeSet<String>,
    pub wrote: Vec<Wrote>,
    /// The version of every Node that was in it.
    pub nodes: BTreeSet<String>,
    /// How many lines were read.
    pub lines: usize,
    /// The sums a file had when it was read before the test wrote it, by its name.
    pub first: BTreeMap<String, BTreeSet<String>>,
    /// What was moved: when, from where and to where.
    pub moves: Vec<(usize, String, String)>,
    /// What it read and is not so any more (`changed-while-running`).
    pub unsteady: BTreeSet<String>,
}

impl Trace {
    /// The names that had what has this one now, or had it at this line.
    pub fn names(&self, file: &str, line: usize) -> Vec<String> {
        let (mut now, mut out) = (file.to_owned(), Vec::new());
        for (_, from, to) in self.moves.iter().rev().filter(|m| m.0 < line) {
            if let Ok(rest) = Path::new(&now).strip_prefix(to) {
                let rest = rest.to_string_lossy();
                now = match cfg!(windows) {
                    _ if rest.is_empty() => from.clone(),
                    true => format!("{from}/{}", rest.replace('\\', "/")),
                    false => format!("{from}/{rest}"),
                };
                out.push(now.clone());
            }
        }
        out
    }
}

/// Nothing had this name, or one above it, when the test asked, and nobody's file was moved there.
fn made_here(name: &str, absent: &BTreeSet<String>, brought: &[(String, bool)]) -> bool {
    let at = Path::new(name);
    match brought.iter().rev().find(|(to, _)| at.starts_with(to)) {
        Some((_, made)) => *made,
        None => at
            .ancestors()
            .any(|d| d.to_str().is_some_and(|d| absent.contains(d))),
    }
}

/// Something that was there before this run was moved to this name, or to one above it.
fn came(name: &str, brought: &[(String, bool)]) -> bool {
    let at = Path::new(name);
    let last = brought.iter().rev().find(|(to, _)| at.starts_with(to));
    last.is_some_and(|(_, made)| !made)
}

/// With this in a trace something may have written that nobody saw write.
pub fn unseen(why: &str) -> bool {
    ["worker", "native-addon", "ended-early"].contains(&why)
        || why.starts_with("program:")
        || why.starts_with("builtin:")
}

/// What says nothing about reading or writing that was not seen. Every other word may.
pub const HARMLESS: [&str; 4] = ["clock", "random", "machine", PORT];

/// It took a port by its number.
const PORT: &str = "fixed-port";

/// With this word something may have been read or written that nobody saw.
pub fn blinds(why: &str) -> bool {
    // what was seen, and what is said of a test without a report or of one that was run again
    let seen = [WRITES, "changed-while-running", "no-report", "red-together"];
    !HARMLESS.contains(&why) && !seen.contains(&why)
}

const WRITES: &str = "writes-outside";

/// With this word in the record of a run that came out like this it did not keep to itself: others may
/// have met it, or it them. One that hung or was stopped was seen until it was ended.
pub fn strays(how: &str, why: &str) -> bool {
    let cut_short = why == "ended-early" && ["timed-out", "stopped"].contains(&how);
    why == WRITES || why == PORT || (blinds(why) && !cut_short)
}

/// It wrote, made, moved or took away something, or was about to, that is in no temporary folder of its
/// own (`mkdtemp`: nobody else knows its name), or it listed a folder outside the project, where others
/// make theirs. The names are looked at in small letters, as some systems do.
pub fn outside(text: &str, ours: &Path, root: &Path) -> bool {
    let small = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let real = |p: &Path| small(&std::fs::canonicalize(p).unwrap_or_else(|_| p.to_owned()));
    let ours = small(ours);
    let roots = [small(root), real(root)];
    let mut temp: Vec<PathBuf> = Vec::new();
    for l in text.lines() {
        let Ok(l) = serde_json::from_str::<Line>(l) else {
            continue; // said elsewhere
        };
        let names: Vec<PathBuf> =
            l.p.iter()
                .chain(&l.r)
                .map(|p| small(Path::new(p)))
                .collect();
        if names.first().is_none_or(|p| p.starts_with(&ours)) {
            continue;
        }
        let its = names.iter().all(|p| temp.iter().any(|t| p.starts_with(t)));
        match l.e.as_str() {
            "made" if l.n.as_deref() == Some("temp") => temp.extend(names),
            "will" if l.n.as_deref() == Some("temp") => {}
            "write" | "gone" | "will" | "made" | "lent" | "left" | "moved" => {
                if !its || l.m {
                    return true;
                }
            }
            "dir" => {
                let here = |p: &PathBuf| roots.iter().any(|r| p.starts_with(r));
                if !its && !names.iter().all(here) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// Read the whole trace, right after the run. `tree` is the project; the paths come out as
/// [`Tree::name`] has them. What the recorder saw is compared with what is there now, and what
/// is kept is what is there now, so a record is always asked in the same words.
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
    t.lines = lines.len();
    whole(&lines, &mut t.cannot);
    t.nodes = lines.iter().filter_map(|l| l.node.clone()).collect();
    let mut stems = BTreeMap::new();
    let mut wrote: BTreeMap<String, Vec<Wrote>> = BTreeMap::new();
    // folders this run made for itself outside the project: from then on what is in them is its
    // own. What it asked there before is an input like any other.
    let mut made: Vec<PathBuf> = Vec::new();
    // and inside it: what is in them was never anybody else's
    // and a folder that was moved is still whose it was. The last word on a place counts.
    let mut whose: Vec<(PathBuf, bool)> = Vec::new();
    let its_own = |whose: &[(PathBuf, bool)], p: &str| {
        let of = whose
            .iter()
            .rev()
            .find(|(m, _)| Path::new(p).starts_with(m));
        of.is_some_and(|(_, own)| *own)
    };
    let why = |l: &Line| l.e == "cannot" && l.why.as_deref().is_none_or(unseen);
    let blind = t.cannot.iter().any(|c| unseen(c)) || lines.iter().any(why);
    let mut born = BTreeSet::new();
    let mut lent = BTreeSet::new();
    // names that led nowhere when the test asked, before it wrote there
    let mut absent: BTreeSet<String> = BTreeSet::new();
    // where something was moved to, and whether that was made in this run; the last word counts
    let mut brought: Vec<(String, bool)> = Vec::new();
    let mut left: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for (line, l) in lines.iter().enumerate() {
        if l.e == "cannot" {
            t.cannot
                .insert(l.why.clone().unwrap_or_else(|| "recorder".into()));
        }
        let Some(p) = l.p.as_deref() else { continue };
        if l.e == "left" {
            // also outside the project: it may be moved in
            let sizes = left.entry(tree.name(p)).or_default();
            sizes.extend(l.z.clone().zip(l.t.clone()));
            continue;
        }
        // (what it was about to make: only those that run beside it ask for that)
        if l.e == "will" || made.iter().any(|m| Path::new(p).starts_with(m)) {
            continue;
        }
        let name = tree.name(p);
        let what = name.clone();
        let steady = match l.e.as_str() {
            "made" if Path::new(p).starts_with(tree.root()) => {
                whose.push((PathBuf::from(p), true));
                t.cannot.insert("writes-outside".into());
                true
            }
            "made" => {
                made.push(PathBuf::from(p));
                true
            }
            "file" => {
                let same = tree.file(&name) == l.h;
                if !wrote.contains_key(&name) && !left.contains_key(&name) {
                    let all = t.first.entry(name.clone()).or_default();
                    all.extend(l.h.clone());
                }
                t.seen.files.insert(name, l.h.clone());
                same
            }
            "dir" => {
                let same = tree.names(&name) == l.h;
                t.seen
                    .dirs
                    .insert(name.clone(), tree.dir(&name).unwrap_or_default());
                same
            }
            "there" => {
                let s = l.s.clone().unwrap_or_default();
                let same = tree.there(&name) == s;
                if s == "none" && !wrote.contains_key(&name) {
                    absent.insert(name.clone());
                }
                t.seen.asked.insert(name, s);
                same
            }
            "stat" => {
                let was =
                    l.z.as_ref()
                        .zip(l.t.as_ref())
                        .map(|(z, t)| (z.clone(), t.clone()));
                let is = tree
                    .size_and_time(&name)
                    .map(|(z, t)| (z.to_string(), t.to_string()));
                t.seen.stats.insert(name.clone(), tree.like(&name));
                was == is
            }
            "link" => {
                let same = tree.link(&name) == l.l;
                t.seen.links.insert(name, l.l.clone().unwrap_or_default());
                same
            }
            "stem" => {
                let h = l.h.clone().unwrap_or_default();
                let n = l.n.clone().unwrap_or_default();
                let same = tree.stem(&name, &n) == h;
                stems.insert((name, n), h);
                same
            }
            "mode" => {
                let same = tree.rights(&name) == l.s;
                t.seen.rights.insert(name, l.s.clone().unwrap_or_default());
                same
            }
            "write" => {
                t.cannot.insert("writes-outside".into());
                let inside = Path::new(p).starts_with(tree.root());
                if let (true, Some(was @ ("file" | "none" | "many"))) = (inside, l.was.as_deref()) {
                    let is = l.z.clone().zip(l.t.clone());
                    // another process of this test may have written it just so
                    let left = left.get(&name);
                    let nowhere = made_here(&name, &absent, &brought);
                    if was == "none" && !wrote.contains_key(&name) {
                        born.insert(name.clone());
                    }
                    let here = nowhere || (born.contains(&name) && !came(&name, &brought));
                    let dim = blind || lent.contains(&name);
                    let known = left.zip(is.as_ref()).is_some_and(|(l, i)| l.contains(i));
                    let new = known
                        || (here && dim)
                        // in a folder of its own: another program it started, or a person
                        || (its_own(&whose, p)
                            && l.two.as_deref().map_or(blind, |t| t == "off"));
                    let w = Wrote {
                        file: name.clone(),
                        kept: l.k.as_ref().map(PathBuf::from),
                        born: false,
                        new: was == "none" || new,
                        unsure: was != "none" && new && !known && l.k.is_none(),
                        was: is,
                        line,
                        left: Vec::new(),
                        names: Vec::new(),
                        lent: false,
                    };
                    let all = wrote.entry(name).or_default();
                    // somebody's bytes count more than that there were none, whichever came first
                    if !w.new {
                        all.retain(|w| !w.new || w.kept.is_some() || w.unsure);
                    }
                    if !w.new || w.kept.is_some() || w.unsure || all.is_empty() {
                        all.push(w);
                    }
                }
                true
            }
            "lent" => {
                lent.insert(name);
                true
            }
            "moved" => {
                let (from, to) = (l.n.as_deref().unwrap_or_default(), Path::new(p));
                let below = whose.iter().filter_map(|(m, own)| {
                    let rest = m.strip_prefix(from).ok()?;
                    (!rest.as_os_str().is_empty()).then(|| (to.join(rest), *own))
                });
                let mut now = vec![(to.to_path_buf(), its_own(&whose, from))];
                now.extend(below);
                whose.extend(now);
                // what was written there under its old name is output here
                let (from, to) = (tree.name(from), tree.name(p));
                t.moves.push((line, from.clone(), to.clone()));
                let made = born.contains(&from) || made_here(&from, &absent, &brought);
                let below = brought.iter().filter_map(|(at, made)| {
                    let rest = Path::new(at).strip_prefix(&from).ok()?;
                    let inside = !rest.as_os_str().is_empty();
                    let at = Path::new(&to).join(rest);
                    inside.then(|| (at.to_string_lossy().into_owned(), *made))
                });
                let below: Vec<_> = below.collect();
                brought.push((to.clone(), made));
                brought.extend(below);
                let old: Vec<String> = left.keys().cloned().collect();
                for was in old {
                    let Ok(rest) = Path::new(&was).strip_prefix(&from) else {
                        continue;
                    };
                    let now = if rest.as_os_str().is_empty() {
                        to.clone()
                    } else {
                        tree.name(&Path::new(p).join(rest).to_string_lossy())
                    };
                    let sizes = left.remove(&was).unwrap_or_default();
                    left.entry(now.clone()).or_default().extend(sizes);
                    if Path::new(p).starts_with(tree.root()) {
                        let new = || {
                            vec![Wrote {
                                file: now.clone(),
                                kept: None,
                                new: true,
                                born: false,
                                was: None,
                                line,
                                left: Vec::new(),
                                names: Vec::new(),
                                lent: false,
                                unsure: false,
                            }]
                        };
                        if !wrote.contains_key(&now) {
                            born.insert(now.clone());
                        }
                        wrote.entry(now.clone()).or_insert_with(new);
                    }
                }
                true
            }
            "gone" => {
                t.cannot.insert("writes-outside".into());
                true
            }
            _ => true,
        };
        if !steady {
            t.cannot.insert("changed-while-running".into());
            t.unsteady.insert(what);
        }
    }
    t.seen.stems = stems.into_iter().map(|((p, n), h)| (p, n, h)).collect();
    t.wrote = wrote.into_values().flatten().collect();
    for w in &mut t.wrote {
        w.left = left.get(&w.file).cloned().unwrap_or_default();
        w.born = born.contains(&w.file);
        w.lent = lent.contains(&w.file);
    }
    let names: Vec<_> = t.wrote.iter().map(|w| t.names(&w.file, w.line)).collect();
    for (w, names) in t.wrote.iter_mut().zip(names) {
        w.names = names;
    }
    // a file that was read is not also asked about
    let read: Vec<String> = t.seen.files.keys().cloned().collect();
    for f in read {
        if t.seen.asked.get(&f).is_some_and(|s| s == "file") {
            t.seen.asked.remove(&f);
        }
    }
    t
}

/// The processes that wrote a begin and no end (killed, or still running), and whether every one
/// that was started has written its begin.
pub fn open(text: &str) -> (BTreeSet<u32>, bool) {
    let mut on = BTreeSet::new();
    let (mut begun, mut started) = (BTreeSet::new(), BTreeSet::new());
    let lines = text
        .lines()
        .filter_map(|l| serde_json::from_str::<Line>(l).ok());
    for l in lines {
        let pid = u32::try_from(l.pid).unwrap_or(0);
        match l.e.as_str() {
            "begin" => {
                begun.insert(l.pid);
                on.insert(pid);
            }
            "end" => {
                on.remove(&pid);
            }
            "child" => {
                // (0: one without a number was waited for, or never was)
                started.extend(Some(l.of).filter(|n| *n > 0));
            }
            _ => {}
        }
    }
    let all = !begun.is_empty() && started.is_subset(&begun);
    (on, all)
}

/// Every process has a begin and an end, and every program started is one of them.
fn whole(lines: &[Line], cannot: &mut BTreeSet<String>) {
    let mut open: BTreeMap<u64, (u32, u32)> = BTreeMap::new();
    for l in lines {
        let c = open.entry(l.pid).or_default();
        c.0 += u32::from(l.e == "begin");
        c.1 += u32::from(l.e == "end");
    }
    // a child is known by its number, or (of 0) only as one more that this process started
    let mut unnamed: BTreeMap<u64, usize> = BTreeMap::new();
    let mut named = BTreeSet::new();
    for l in lines.iter().filter(|l| l.e == "child") {
        if l.of == 0 {
            *unnamed.entry(l.pid).or_default() += 1;
        } else {
            open.entry(l.of).or_default();
            named.insert(l.of);
        }
    }
    let lost = unnamed.iter().any(|(pid, n)| {
        let by = |l: &&Line| l.e == "begin" && l.of == *pid && !named.contains(&l.pid);
        lines.iter().filter(by).count() < *n
    });
    let mut count: BTreeMap<u64, (u64, u64)> = BTreeMap::new();
    for l in lines {
        let c = count.entry(l.pid).or_default();
        *c = (c.0 + 1, c.1.max(l.q));
    }
    let lost = lost || count.values().any(|(n, last)| *last != 0 && n != last);
    if lost || open.is_empty() || open.values().any(|(b, e)| *b == 0 || b != e) {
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
        let now = tree.there(p);
        if now != *s {
            let why = if s.starts_with("none") {
                "new-file"
            } else {
                "file-changed"
            };
            return Some((why, p.clone()));
        }
    }
    for (p, s) in &seen.stats {
        if tree.like(p) != *s {
            return Some(("file-changed", p.clone()));
        }
    }
    for (p, l) in &seen.links {
        if tree.link(p).as_ref() != Some(l) {
            return Some(("file-changed", p.clone()));
        }
    }
    for (p, m) in &seen.rights {
        if tree.rights(p).as_ref() != Some(m) {
            return Some(("file-changed", p.clone()));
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

    const ONE: &str = "6b86b273ff34fce19d6b804eff5a3f5747ada4eaa22f1d49c01e52ddb7875b4b"; // "1"

    fn with_a() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a"), "1").unwrap();
        d
    }

    fn read_a(h: &str) -> String {
        format!("{{\"e\":\"file\",\"pid\":1,\"p\":\"ROOT/a\",\"h\":\"{h}\"}}\n")
    }

    #[test]
    fn what_keeps_to_itself() {
        let of = |lines: &[&str]| {
            let all: Vec<String> = lines
                .iter()
                .map(|l| format!("{{{l},\"pid\":1}}\n"))
                .collect();
            outside(&all.concat(), Path::new("/ours"), Path::new("/p"))
        };
        let will = r#""e":"will","p":"/tmp/z-XXXXXX","n":"temp""#;
        let temp = r#""e":"made","p":"/tmp/z-1","r":["/private/tmp/z-1"],"n":"temp""#;
        for l in [
            r#""e":"write","p":"/tmp/z-1/f""#,
            r#""e":"write","p":"/TMP/z-1/f""#,
            r#""e":"write","p":"/private/tmp/z-1/f""#,
            r#""e":"gone","p":"/tmp/z-1""#,
            r#""e":"dir","p":"/tmp/z-1""#,
            r#""e":"dir","p":"/p/d""#,
            r#""e":"dir","p":"/P""#,
            r#""e":"file","p":"/q""#,
            r#""e":"stat","p":"/q""#,
            r#""e":"left","p":"/ours/report""#,
            r#""e":"cannot","why":"clock""#,
        ] {
            assert!(!of(&[will, temp, l]), "{l}");
        }
        for l in [
            r#""e":"write","p":"/tmp/z-2/f""#,
            r#""e":"write","p":"/tmp/z-1/link/f","r":["/p/f"]"#,
            r#""e":"write","p":"/tmp/z-1/f","m":true"#,
            r#""e":"write","p":"/p/f""#,
            r#""e":"gone","p":"/p/f""#,
            r#""e":"moved","p":"/p/f","n":"/p/g""#,
            r#""e":"left","p":"/p/f""#,
            r#""e":"lent","p":"/p/f""#,
            r#""e":"made","p":"/tmp/y""#,
            r#""e":"will","p":"/tmp/y""#,
            r#""e":"dir","p":"/tmp""#,
            r#""e":"dir","p":"/p/link","r":["/tmp"]"#,
        ] {
            assert!(of(&[will, temp, l]), "{l}");
        }
        for (how, why, want) in [
            ("", "writes-outside", true),
            ("", "fixed-port", true),
            ("", "program:x", true),
            ("", "ended-early", true),
            ("timed-out", "ended-early", false),
            ("timed-out", "program:x", true),
            ("", "clock", false),
            ("", "red-together", false),
        ] {
            assert_eq!(strays(how, why), want, "{how} {why}");
        }
    }

    #[test]
    fn a_whole_trace_has_nothing_it_cannot_tell() {
        let d = with_a();
        let t = at(d.path(), &format!("{B}{}{E}", read_a(ONE)));
        assert_eq!(t.cannot, BTreeSet::new());
        assert_eq!(t.seen.files["a"], Some(ONE.into()));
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
    fn what_was_there_before_its_scratch_is_an_input() {
        let d = tempfile::tempdir().unwrap();
        let s = d.path().parent().unwrap().join("no-such-scratch");
        let s = s.to_string_lossy().replace('\\', "\\\\");
        let there = format!("{{\"e\":\"there\",\"pid\":1,\"p\":\"{s}\",\"s\":\"none\"}}\n");
        let made = format!("{{\"e\":\"made\",\"pid\":1,\"p\":\"{s}\"}}\n");
        let t = at(d.path(), &format!("{B}{there}{made}{there}{E}"));
        assert_eq!(t.seen.asked.len(), 1);
        let t = at(d.path(), &format!("{B}{made}{there}{E}"));
        assert_eq!(t.seen.asked.len(), 0);
    }

    #[test]
    fn what_is_there_now_is_not_what_it_read() {
        let d = with_a();
        for h in [&["2"][..], &[ONE, "2"], &["2", ONE]] {
            let all: String = h.iter().map(|h| read_a(h)).collect();
            let t = at(d.path(), &format!("{B}{all}{E}"));
            assert!(t.cannot.contains("changed-while-running"), "{h:?}");
        }
    }
}
