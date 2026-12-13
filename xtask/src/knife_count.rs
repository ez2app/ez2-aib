//! Whether every knife that should have run did (DESIGN-knife-count-18992-1213 r2 §3, r3): what the
//! three crate-knife cells printed is held against what this program reads off the files, and the
//! files against those of the commit before. Reads text only; runs no knife.
//!
//! Which cell runs a file comes from the workflow itself (`knife_anchors::script_owners_os`), never
//! from what a cell says. Groups that other steps run one line at a time are counted and compared
//! with before, not held against a run.

use crate::knife_anchors::{knives_job, knives_os, lf, scan_text, script_owners_os};
use crate::knife_here::{here, Os};
use aib_knife::runner::TempRoot;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

pub const USAGE: &str =
    "aib-xtask knife-count check --cells DIR [--root DIR] [--not-run OS=WHY]... [--main]
         DIR/linux, DIR/macos, DIR/windows: *.txt, the KNIVES- lines of run-knives.sh
         compared with the first parent of HEAD; --main: that is said, never red";

const ALL: [Os; 3] = [Os::Linux, Os::Macos, Os::Windows];
/// How a commit of the pull request says that knives were taken out on purpose.
const REMOVED: &str = "Knives-removed:";

fn word(os: Os) -> &'static str {
    match os {
        Os::Linux => "linux",
        Os::Macos => "macos",
        Os::Windows => "windows",
    }
}

/// The cell of a step that runs `run-knives.sh`, `None` for any other step.
fn cell(job: &str, step: &str) -> Option<Os> {
    match (job, step) {
        ("crate-knives", _) => Some(Os::Linux),
        ("crate-knives-macos", _) => Some(Os::Macos),
        ("rust", "crate knives (Windows)") => Some(Os::Windows),
        _ => None,
    }
}

/// What a file holds on one system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Own {
    pub knives: usize,
    pub controls: usize,
    /// It leaves on this system before its first knife, so nothing run is right.
    pub left: bool,
}

/// The knife files of one tree.
#[derive(Debug, Default)]
pub struct Tree {
    /// By cell: the files it runs.
    pub cells: BTreeMap<&'static str, BTreeMap<String, Own>>,
    /// Every knife file there is, by system: how many knives.
    pub all: BTreeMap<(String, &'static str), usize>,
    /// Those no cell of ours runs: the group, its files and knives.
    pub others: BTreeMap<String, (usize, usize)>,
    /// The `os=any` files a cell runs, by that cell: how many.
    pub any_os: BTreeMap<&'static str, usize>,
    /// Knives written straight into a workflow: said, not yet held against anything.
    pub inline: usize,
    /// Not read, owned by nobody or by two.
    pub wrong: Vec<String>,
}

/// Reads a tree: `workflows` and `files` are (path from the root, text).
pub fn tree(workflows: &[(String, String)], files: &[(String, String)]) -> Tree {
    let mut out = Tree {
        inline: workflows
            .iter()
            .map(|(f, t)| scan_text(f, t).knives.len())
            .sum(),
        ..Tree::default()
    };
    let names: Vec<String> = files.iter().map(|(f, _)| f.clone()).collect();
    let (mut jobs, mut oses) = (BTreeMap::new(), BTreeMap::new());
    for (f, t) in files.iter().filter(|(f, _)| f.starts_with("crates/")) {
        match knives_job(t) {
            Ok(j) => {
                jobs.insert(f.clone(), j);
                oses.insert(f.clone(), knives_os(t));
            }
            Err(e) => out.wrong.push(format!("{f}: {e}")),
        }
    }
    let (own, twice) = script_owners_os(workflows, &names, &jobs, &oses);
    out.wrong.extend(twice);
    for (f, t) in files {
        let by_hand = jobs.get(f).is_some_and(|j| j == "mac-by-hand");
        let mine = own.get(f).and_then(|(job, step)| cell(job, step));
        let header = knives_os(t);
        let on: Vec<Os> = match mine {
            Some(os) if !os.takes(&header) => {
                let os = word(os);
                out.wrong.push(format!(
                    "{f}: run by the {os} cell, its header says {header}"
                ));
                continue;
            }
            Some(os) => vec![os],
            // run by a line of its own: counted once, on the first system that takes it
            None => {
                let first = [Os::Macos, Os::Linux, Os::Windows];
                first
                    .into_iter()
                    .find(|o| o.takes(&header))
                    .into_iter()
                    .collect()
            }
        };
        if on.is_empty() {
            out.wrong.push(format!("{f}: no system takes os={header}"));
        }
        for os in on {
            let h = here(f, t, os);
            out.wrong.extend(h.unread);
            let n = Own {
                knives: h.knives,
                controls: h.controls,
                left: h.left,
            };
            out.all.insert((f.clone(), word(os)), n.knives);
            if mine.is_some() {
                if header == "any" {
                    *out.any_os.entry(word(os)).or_insert(0) += 1;
                }
                let files = out.cells.entry(word(os)).or_default();
                files.insert(f.clone(), n);
                continue;
            }
            let group = match own.get(f) {
                Some((job, step)) => format!("{job} / {step}"),
                None if by_hand => "by hand".to_owned(),
                None => {
                    out.wrong.push(format!("{f}: no step runs it"));
                    continue;
                }
            };
            let g = out.others.entry(group).or_default();
            g.0 += 1;
            g.1 += n.knives;
        }
    }
    out
}

/// `KEY=N` words, in this order and no others.
fn numbers<const N: usize>(text: &str, keys: [&str; N]) -> Option<[usize; N]> {
    let mut words = text.split(' ');
    let mut out = [0; N];
    for (at, key) in out.iter_mut().zip(keys) {
        let n = words.next()?.strip_prefix(key)?.strip_prefix('=')?;
        *at = n.parse().ok()?;
    }
    words.next().is_none().then_some(out)
}

/// One cell's lines against the files it should have run: what is wrong, and how many knives bit.
pub fn check_cell(os: &str, files: &BTreeMap<String, Own>, lines: &str) -> (Vec<String>, usize) {
    let (mut wrong, mut bit_all) = (Vec::new(), 0);
    let (mut ran, mut counts) = (BTreeMap::new(), BTreeMap::new());
    for line in lines.lines().map(|l| l.trim_end_matches('\r')) {
        if let Some((f, said)) = after(line, "KNIVES-SCRIPT ") {
            if said.starts_with("rc=") {
                *ran.entry(f).or_insert(0) += 1;
                if !said.starts_with("rc=0 ") {
                    wrong.push(format!("{os} {f}: {said}"));
                }
            } else if !said.starts_with("SKIPPED why=not_this_os")
                && !said.starts_with("SKIPPED why=other_shard")
            {
                // its limit, a missed knife; and `unaffected`, which no cell may say today
                wrong.push(format!("{os} {f}: {said}"));
            }
        } else if let Some((f, said)) = after(line, "KNIVES-COUNT ") {
            match numbers(said, ["bit", "total", "controls"]) {
                Some(n) => counts.entry(f).or_insert_with(Vec::new).push(n),
                None => wrong.push(format!("{os} {f}: a count not read: {said}")),
            }
        } else if line.starts_with("KNIVES-COUNT-BAD ") {
            wrong.push(format!("{os} {line}"));
        }
    }
    for (f, own) in files {
        let times = ran.get(f.as_str()).copied().unwrap_or(0);
        if times != 1 {
            wrong.push(format!("{os} {f}: run {times} times, not once"));
        }
        let said = counts.get(f.as_str()).map_or(&[][..], Vec::as_slice);
        let &[[bit, total, controls]] = said else {
            wrong.push(format!("{os} {f}: {} counts, not one", said.len()));
            continue;
        };
        bit_all += bit;
        if bit != total {
            wrong.push(format!("{os} {f}: {bit} bit of {total}"));
        }
        if (total, controls) != (own.knives, own.controls) {
            wrong.push(format!(
                "{os} {f}: {total} knives and {controls} controls run, the file has {} and {}",
                own.knives, own.controls
            ));
        }
        if own.knives + own.controls == 0 && !own.left {
            wrong.push(format!("{os} {f}: no knife and no control in it"));
        }
    }
    let known = |f: &&&str| !files.contains_key(**f);
    let strange: BTreeSet<&&str> = ran.keys().chain(counts.keys()).filter(known).collect();
    for f in strange {
        wrong.push(format!("{os} {f}: run here, and not one of this cell's"));
    }
    (wrong, bit_all)
}

/// `KEY<file>: <said>`
fn after<'a>(line: &'a str, key: &str) -> Option<(&'a str, &'a str)> {
    line.strip_prefix(key)?.split_once(": ")
}

/// What the commits say was taken out, by file and system, and the lines that do not read.
/// Several lines of one file add up, so a wrong one is put right by another with a minus.
pub fn removed(commits: &str) -> (BTreeMap<(String, &'static str), i64>, Vec<String>) {
    let (mut out, mut wrong) = (BTreeMap::new(), Vec::new());
    for line in commits.lines().filter(|l| l.starts_with(REMOVED)) {
        let read = || {
            let mut words = line.strip_prefix(REMOVED)?.split_whitespace();
            let file = words.next()?;
            let mut n = [0i64; 3];
            for (at, os) in n.iter_mut().zip(ALL) {
                let said = words.next()?.strip_prefix(word(os))?.strip_prefix('=')?;
                *at = said.parse().ok()?;
            }
            // and why
            words.next().map(|_| (file, n))
        };
        match read() {
            Some((file, n)) => {
                for (os, n) in ALL.into_iter().zip(n) {
                    *out.entry((file.to_owned(), word(os))).or_insert(0) += n;
                }
            }
            None => wrong.push(format!(
                "not read, it is `{REMOVED} <file> linux=<n> macos=<n> windows=<n> <why>`: {line}"
            )),
        }
    }
    (out, wrong)
}

/// The files of now against those of before: every knife less is said by a commit, to the number.
/// New knives elsewhere make up for none.
pub fn fewer(
    before: &BTreeMap<(String, &'static str), usize>,
    now: &BTreeMap<(String, &'static str), usize>,
    said: &BTreeMap<(String, &'static str), i64>,
) -> Vec<String> {
    let keys: BTreeSet<_> = before.keys().chain(said.keys()).collect();
    let mut wrong = Vec::new();
    for key in keys {
        let was = before.get(key).copied().unwrap_or(0);
        let is = now.get(key).copied().unwrap_or(0);
        let less = was.saturating_sub(is);
        let told = said.get(key).copied().unwrap_or(0);
        if i64::try_from(less) != Ok(told) {
            let (f, os) = key;
            wrong.push(format!(
                "{f}: {os} had {was} knives and has {is}, {less} less; the commits say {told}"
            ));
        }
    }
    wrong
}

/// Files by their path from the root, each with its text.
type Texts = Vec<(String, String)>;

/// The workflows and the knife files under `root`.
fn read(root: &Path) -> Result<(Texts, Texts), String> {
    let dir = |rel: &str| -> Result<Vec<String>, String> {
        let at = root.join(rel);
        if !at.is_dir() {
            return Ok(Vec::new());
        }
        let bad = |e: std::io::Error| format!("{rel}: {e}");
        let mut out = Vec::new();
        for e in std::fs::read_dir(at).map_err(bad)? {
            let name = e.map_err(bad)?.file_name();
            out.push(format!("{rel}/{}", name.to_string_lossy()));
        }
        out.sort();
        Ok(out)
    };
    let mut names = dir("xtask/knives")?;
    names.extend(
        dir("scripts")?
            .into_iter()
            .filter(|f| f.contains("/knives-")),
    );
    for c in dir("crates")? {
        names.extend(dir(&format!("{c}/knives"))?);
    }
    names.retain(|f| f.ends_with(".sh"));
    let mut flows = dir(".github/workflows")?;
    flows.retain(|f| f.ends_with(".yml") || f.ends_with(".yaml"));
    let text = |all: Vec<String>| -> Result<Texts, String> {
        all.into_iter()
            .map(|f| {
                let t = std::fs::read_to_string(root.join(&f)).map_err(|e| format!("{f}: {e}"))?;
                Ok((f, lf(&t)))
            })
            .collect()
    };
    let (flows, files) = (text(flows)?, text(names)?);
    if flows.is_empty() || files.is_empty() {
        return Err("no workflow or no knife file (the scan is broken, not clean)".into());
    }
    Ok((flows, files))
}

fn git(root: &Path, index: Option<&Path>, args: &[&str]) -> Result<String, String> {
    let mut c = Command::new("git");
    c.arg("-C").arg(root).args(args);
    if let Some(i) = index {
        c.env("GIT_INDEX_FILE", i);
    }
    let o = c.output().map_err(|e| format!("git: {e}"))?;
    if !o.status.success() {
        let why = String::from_utf8_lossy(&o.stderr);
        return Err(format!("git {}: {}", args.join(" "), why.trim()));
    }
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}

/// The commit before HEAD and its tree, put in `at` (a folder of its own; HEAD's files and index
/// are not touched).
fn before(root: &Path, at: &Path) -> Result<(String, Tree), String> {
    let base = git(
        root,
        None,
        &["rev-parse", "--verify", "-q", "HEAD^1^{commit}"],
    )
    .map_err(|_| "the commit before HEAD is not here (fetch the whole history)".to_owned())?;
    let index = at.join("index");
    git(root, Some(&index), &["read-tree", base.trim()])?;
    let to = format!("--prefix={}/", at.join("tree").display()).replace('\\', "/");
    git(root, Some(&index), &["checkout-index", "-a", &to])?;
    let (flows, files) = read(&at.join("tree"))?;
    Ok((base.trim().to_owned(), tree(&flows, &files)))
}

/// Every message of the pull request's own commits: HEAD is its merge into what was there before,
/// so what came in from there is not among them. No merge: HEAD's own.
fn commits(root: &Path) -> Result<String, String> {
    let merge = git(root, None, &["rev-parse", "--verify", "-q", "HEAD^2"]).is_ok();
    let of = if merge {
        "HEAD^1..HEAD^2"
    } else {
        "HEAD^1..HEAD"
    };
    git(root, None, &["log", "--format=%B", of])
}

/// A cell's name and the attempt its lines are of: `linux-3-a2` is the second of `linux-3`; a name
/// that does not end so is a first one.
fn attempt(stem: &str) -> (&str, u32) {
    let of = |(cell, n)| Some((cell, str::parse(n).ok()?));
    stem.rsplit_once("-a").and_then(of).unwrap_or((stem, 1))
}

/// The lines every cell of `os` left, the last attempt of each (a cell run again leaves both);
/// `None`: there is no such folder or nothing in it.
fn lines_of(cells: &Path, os: &str) -> Result<Option<String>, String> {
    let at = cells.join(os);
    if !at.is_dir() {
        return Ok(None);
    }
    let bad = |e: std::io::Error| format!("{}: {e}", at.display());
    let mut last: BTreeMap<String, (u32, std::path::PathBuf)> = BTreeMap::new();
    for e in std::fs::read_dir(&at).map_err(bad)? {
        let p = e.map_err(bad)?.path();
        if p.extension().is_none_or(|x| x != "txt") {
            continue;
        }
        let stem = p.file_stem().unwrap_or_default().to_string_lossy();
        let (cell, n) = attempt(&stem);
        if last.get(cell).is_none_or(|(was, _)| *was < n) {
            last.insert(cell.to_owned(), (n, p.clone()));
        }
    }
    let mut out = String::new();
    for (_, p) in last.into_values() {
        out.push_str(&std::fs::read_to_string(p).map_err(bad)?);
        out.push('\n');
    }
    Ok((!out.trim().is_empty()).then_some(out))
}

struct Opts {
    root: String,
    cells: String,
    not_run: BTreeMap<String, String>,
    main: bool,
}

fn opts(args: &[String]) -> Option<Opts> {
    let mut o = Opts {
        root: ".".into(),
        cells: String::new(),
        not_run: BTreeMap::new(),
        main: false,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--main" => o.main = true,
            "--root" => o.root.clone_from(it.next()?),
            "--cells" => o.cells.clone_from(it.next()?),
            "--not-run" => {
                let (os, why) = it.next()?.split_once('=')?;
                Os::parse(os).filter(|_| !why.is_empty())?;
                o.not_run.insert(os.to_owned(), why.to_owned());
            }
            _ => return None,
        }
    }
    (!o.cells.is_empty()).then_some(o)
}

/// What did not read in the files of before: still so for that file (wrong), and no longer so, the
/// file mended or gone (said only: no commit can change what was there before, afb95 12-13 L2).
/// Its knives are held against before all the same.
fn unread_before(was: &[String], now: &[String]) -> (Vec<String>, Vec<String>) {
    let file = |w: &str| w.find(".sh:").map(|at| w[..at].to_owned());
    let today: BTreeSet<_> = now.iter().map(|w| file(w)).collect();
    let said = |w: &String| (format!("before this: {w}"), file(w));
    let all = was.iter().map(said);
    let (mended, still): (Vec<_>, Vec<_>) =
        all.partition(|(_, f)| f.is_some() && !today.contains(f));
    let text = |v: Vec<(String, _)>| v.into_iter().map(|(w, _)| w).collect();
    (text(still), text(mended))
}

/// Every cell's lines and the files of before; what is wrong.
fn all(o: &Opts, now: &Tree) -> Result<Vec<String>, String> {
    let root = Path::new(&o.root);
    let mut wrong = now.wrong.clone();
    for os in ALL.map(word) {
        let files = now.cells.get(os).cloned().unwrap_or_default();
        let lines = lines_of(Path::new(&o.cells), os)?;
        match (o.not_run.get(os), lines) {
            (Some(why), None) => println!("KNIFE-COUNT os={os} not_run why={why}"),
            (Some(_), Some(_)) => wrong.push(format!("{os}: said not to run, and it left lines")),
            (None, None) => wrong.push(format!("{os}: the cells left nothing")),
            (None, Some(_)) if files.is_empty() => {
                wrong.push(format!("{os}: no step of the workflow runs its files"));
            }
            (None, Some(lines)) => {
                let (bad, bit) = check_cell(os, &files, &lines);
                let total: usize = files.values().map(|n| n.knives).sum();
                let n = files.len();
                println!("KNIFE-COUNT os={os} files={n} bit={bit} of={total}");
                wrong.extend(bad);
            }
        }
    }
    // `os=any` runs on every system; the workflow gives such a file to one cell only
    let any = now.any_os.iter().map(|(os, n)| format!("{os}={n}"));
    let any = any.collect::<Vec<_>>().join(" ");
    println!("KNIFE-COUNT os=any files, each run by one cell only: {any}");
    for (group, (files, knives)) in &now.others {
        println!("KNIFE-COUNT not_checked group={group:?} files={files} knives={knives}");
    }
    let t = TempRoot::create("aib-knife-count")
        .map_err(|e| format!("a folder for the files of before: {e}"))?;
    let (base, was) = before(root, &t.path)?;
    // on a branch's own head this is not the commit a pull request is held against
    println!("KNIFE-COUNT before={base}");
    let (then, is) = (was.inline, now.inline);
    println!("KNIFE-COUNT written_in_workflows before={then} now={is} not_checked");
    let (still, mended) = unread_before(&was.wrong, &now.wrong);
    wrong.extend(still);
    mended.iter().for_each(|w| println!("BEFORE  {w}"));
    let said = commits(root)?;
    for line in said.lines().filter(|l| l.starts_with(REMOVED)) {
        println!("SAID  {line}");
    }
    let (told, unread) = removed(&said);
    let less = [unread, fewer(&was.all, &now.all, &told)].concat();
    if o.main {
        less.iter().for_each(|l| println!("FEWER  {l}"));
    } else {
        wrong.extend(less);
    }
    Ok(wrong)
}

/// rc 0: every knife that should have run bit, and none is gone without a word; 1: one line for
/// each thing that is not so; 2: a bad call, or something not read.
pub fn run(args: &[String]) -> u8 {
    let Some(o) = opts(args) else {
        eprintln!("usage: {USAGE}");
        return 2;
    };
    let got = read(Path::new(&o.root)).and_then(|(flows, files)| all(&o, &tree(&flows, &files)));
    match got {
        Ok(wrong) => {
            wrong.iter().for_each(|w| println!("WRONG  {w}"));
            println!("KNIFE-COUNT wrong={}", wrong.len());
            u8::from(!wrong.is_empty())
        }
        Err(e) => {
            eprintln!("knife-count: {e}");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLOW: &str = "jobs:
  crate-knives:
    steps:
      - name: crate knives
        env:
          AIB_KNIVES_ONLY_OS: \"unix,any\"
        run: bash crates/aib-knife/run-knives.sh rust
  crate-knives-macos:
    steps:
      - name: crate knives
        env:
          AIB_KNIVES_ONLY_OS: \"macos\"
        run: bash crates/aib-knife/run-knives.sh rust
  rust:
    steps:
      - name: crate knives (Windows)
        run: bash crates/aib-knife/run-knives.sh rust-windows
      - name: xtask knives
        run: for f in xtask/knives/*.sh; do bash \"$f\"; done
";
    const K: &str = "k() { python3 -I scripts/knife.py a.rs \"$1\" \"$2\" --expect-fail \"$3\" -- cargo test \"$3\"; }\n";

    /// A knife file of header `head` with `n` knives.
    fn file(name: &str, head: &str, n: usize) -> (String, String) {
        let knives = "k a b c\n".repeat(n);
        (name.into(), format!("# aib-knives: {head}\n{K}{knives}"))
    }

    fn read_of(files: &[(String, String)]) -> Tree {
        tree(&[("aibd.yml".into(), FLOW.into())], files)
    }

    fn four() -> Vec<(String, String)> {
        vec![
            file("crates/a/knives/u.sh", "os=unix", 2),
            file("crates/a/knives/m.sh", "os=macos", 3),
            file(
                "crates/a/knives/w.sh",
                "os=windows\n# aib-knives: job=rust-windows",
                1,
            ),
            file("xtask/knives/x.sh", "os=macos", 4),
        ]
    }

    #[test]
    fn each_file_is_in_the_cell_the_workflow_gives_it() {
        let t = read_of(&four());
        assert_eq!(t.wrong, [""; 0], "reason: wrong");
        let of = |os: &str| -> Vec<(&str, usize)> {
            let files = t.cells[os].iter();
            files.map(|(f, n)| (f.as_str(), n.knives)).collect()
        };
        assert_eq!(of("linux"), [("crates/a/knives/u.sh", 2)]);
        assert_eq!(of("macos"), [("crates/a/knives/m.sh", 3)]);
        assert_eq!(of("windows"), [("crates/a/knives/w.sh", 1)]);
        let others = BTreeMap::from([("rust / xtask knives".to_owned(), (1, 4))]);
        assert_eq!(t.others, others, "reason: not_checked");
        assert_eq!(t.all.len(), 4, "reason: all");
    }

    #[test]
    fn a_file_of_no_cell_or_of_two_is_wrong() {
        let lost = read_of(&[file("crates/a/knives/l.sh", "job=nowhere", 1)]);
        assert!(lost.wrong.concat().contains("no step runs it"), "{lost:?}");
        let hand = read_of(&[file("crates/a/knives/h.sh", "job=mac-by-hand", 1)]);
        assert!(
            hand.wrong.is_empty() && hand.others.contains_key("by hand"),
            "{hand:?}"
        );
        let twice = FLOW.replace("macos\"", "macos,unix\"");
        let t = tree(&[("aibd.yml".into(), twice)], &four());
        assert!(t.wrong.concat().contains("also run by"), "{t:?}");
        let loops = format!("{K}for f in a b; do\nk a b c\ndone\n");
        let t = read_of(&[("xtask/knives/x.sh".into(), loops)]);
        assert_eq!(t.wrong.len(), 1, "reason: a_loop_is_read {t:?}");
    }

    const GOOD: &str = "KNIVES-SCRIPT f.sh: rc=0 secs=3\nKNIVES-COUNT f.sh: bit=2 total=2 controls=1\nKNIVES-SCRIPT g.sh: SKIPPED why=other_shard shard=1/2\n";

    /// `lines` against one file of 2 knives and 1 control.
    fn cell_says(lines: &str) -> Vec<String> {
        let own = Own {
            knives: 2,
            controls: 1,
            left: false,
        };
        check_cell("linux", &BTreeMap::from([("f.sh".to_owned(), own)]), lines).0
    }

    #[test]
    fn a_cell_is_right_only_when_each_file_ran_once_and_whole() {
        assert_eq!(cell_says(GOOD), [""; 0]);
        assert_eq!(
            cell_says(&GOOD.replace('\n', "\r\n")),
            [""; 0],
            "reason: crlf"
        );
        let count = "KNIVES-COUNT f.sh: bit=2 total=2 controls=1\n";
        for (lines, n, why) in [
            (String::new(), 2, "missing"),
            (format!("{GOOD}{GOOD}"), 2, "twice"),
            (GOOD.replace(count, ""), 1, "no_count"),
            (GOOD.replace("rc=0", "rc=1"), 1, "red"),
            (
                GOOD.replace("rc=0 secs=3", "not_run why_not=timeout secs=3 limit=1m"),
                2,
                "limit",
            ),
            (
                GOOD.replace("rc=0 secs=3", "SKIPPED why=unaffected"),
                2,
                "unaffected",
            ),
            (GOOD.replace("bit=2", "bit=1"), 1, "one_did_not_bite"),
            (GOOD.replace("=2", "=1"), 1, "fewer_run"),
            (GOOD.replace("controls=1", "controls=0"), 1, "no_control"),
            (GOOD.replace("controls=1", "controls=1 x"), 2, "not_read"),
            (format!("{GOOD}KNIVES-COUNT-BAD f.sh: none_ran\n"), 1, "bad"),
            (
                format!("{GOOD}KNIVES-SCRIPT h.sh: rc=0 secs=1\n"),
                1,
                "anothers",
            ),
        ] {
            let got = cell_says(&lines);
            assert_eq!(got.len(), n, "reason: {why} {got:?}");
        }
    }

    #[test]
    fn a_cell_run_again_is_read_from_its_last_attempt() {
        let t = TempRoot::create("aib-knife-count-test").unwrap();
        let at = t.path.join("linux");
        std::fs::create_dir(&at).unwrap();
        for (name, said) in [
            ("linux-0-a2.txt", "zero, second"),
            ("linux-0-a1.txt", "zero, first"),
            ("linux-0-a10.txt", "zero, tenth"),
            ("linux-1-a1.txt", "one, first"),
            ("linux-1-a3.out", "not ours"),
        ] {
            std::fs::write(at.join(name), said).unwrap();
        }
        let got = lines_of(&t.path, "linux").unwrap().unwrap();
        assert_eq!(
            got, "zero, tenth\none, first\n",
            "reason: last_attempt_of_each"
        );
        assert_eq!(lines_of(&t.path, "macos").unwrap(), None, "reason: none");
        assert_eq!(attempt("windows-0"), ("windows-0", 1), "reason: no_attempt");
    }

    #[test]
    fn a_file_with_nothing_in_it_is_right_only_when_it_leaves_here() {
        let lines =
            "KNIVES-SCRIPT f.sh: rc=0 secs=3\nKNIVES-COUNT f.sh: bit=0 total=0 controls=0\n";
        for (controls, left, n) in [(0, true, 0), (0, false, 1), (1, false, 1)] {
            let own = Own {
                knives: 0,
                controls,
                left,
            };
            let files = BTreeMap::from([("f.sh".to_owned(), own)]);
            let got = check_cell("linux", &files, lines).0;
            assert_eq!(got.len(), n, "reason: {controls} {left} {got:?}");
        }
    }

    #[test]
    fn a_knife_less_is_said_to_the_number() {
        let all = |n: &[(&str, &'static str, usize)]| -> BTreeMap<(String, &'static str), usize> {
            n.iter()
                .map(|(f, os, n)| (((*f).to_owned(), *os), *n))
                .collect()
        };
        let was = all(&[("a.sh", "linux", 5), ("b.sh", "macos", 3)]);
        let line = |f: &str, l: i64, m: i64| {
            format!("{REMOVED} {f} linux={l} macos={m} windows=0 no such code any more\n")
        };
        let both = all(&[("a.sh", "linux", 5), ("b.sh", "macos", 3)]);
        let less = all(&[
            ("a.sh", "linux", 3),
            ("b.sh", "macos", 3),
            ("new.sh", "linux", 9),
        ]);
        let gone = all(&[("a.sh", "linux", 6)]);
        for (now, said, n, why) in [
            (&both, String::new(), 0, "the_same"),
            (&less, String::new(), 1, "new_ones_make_up_for_none"),
            (&less, line("a.sh", 2, 0), 0, "said"),
            (&less, line("a.sh", 1, 0), 1, "too_few_said"),
            (&less, line("a.sh", 1, 0).repeat(2), 0, "two_lines_add_up"),
            (
                &less,
                format!("{}{}", line("a.sh", 3, 0), line("a.sh", -1, 0)),
                0,
                "put_right",
            ),
            (&gone, String::new(), 1, "a_file_gone"),
            (&gone, line("b.sh", 0, 3), 0, "a_file_gone_said"),
            (&both, line("a.sh", 1, 0), 1, "said_and_not_so"),
            (
                &both,
                format!("{}{}", line("a.sh", 1, 0), line("a.sh", -1, 0)),
                0,
                "taken_back",
            ),
        ] {
            let (told, unread) = removed(&said);
            assert_eq!(unread, [""; 0], "reason: {why}");
            let got = fewer(&was, now, &told);
            assert_eq!(got.len(), n, "reason: {why} {got:?}");
        }
        for bad in [
            "a.sh linux=1 macos=0 windows=0",
            "a.sh linux=x macos=0 windows=0 w",
            "a.sh why",
        ] {
            let (told, unread) = removed(&format!("one\n{REMOVED} {bad}\n"));
            assert!(told.is_empty() && unread.len() == 1, "reason: read {bad}");
        }
    }

    /// The tree of git's own commits: what was before, whose messages count, and a history cut short.
    #[test]
    fn before_is_the_first_parent_and_only_its_own_commits_speak() {
        let t = tempfile::tempdir().unwrap();
        let at = t.path();
        let g = |args: &[&str]| {
            let fixed = ["-c", "user.name=t", "-c", "user.email=t@localhost"];
            git(at, None, &[&fixed[..], args].concat()).unwrap()
        };
        let put = |files: &[(String, String)]| {
            for (f, text) in files {
                let f = at.join(f);
                std::fs::create_dir_all(f.parent().unwrap()).unwrap();
                std::fs::write(f, text).unwrap();
            }
        };
        let commit = |say: &str| {
            g(&["add", "-A"]);
            g(&["commit", "-q", "-m", say]);
        };
        g(&["init", "-q", "-b", "main"]);
        put(&[(".github/workflows/aibd.yml".into(), FLOW.into())]);
        put(&four());
        commit("one");
        assert!(before(at, t.path()).is_err(), "reason: no_commit_before");
        g(&["checkout", "-q", "-b", "work"]);
        put(&[file("crates/a/knives/u.sh", "os=unix", 1)]);
        commit("less\n\nKnives-removed: mine");
        g(&["checkout", "-q", "main"]);
        put(&[file("crates/a/knives/m.sh", "os=macos", 7)]);
        commit("main\n\nKnives-removed: not mine");
        g(&["merge", "-q", "--no-ff", "-m", "Merge", "work"]);
        let dir = tempfile::tempdir().unwrap();
        let (base, was) = before(at, dir.path()).unwrap();
        assert_eq!(base, g(&["rev-parse", "HEAD^1"]).trim(), "reason: base");
        let of = |f: &str, os| was.all[&(format!("crates/a/knives/{f}"), os)];
        assert_eq!((of("u.sh", "linux"), of("m.sh", "macos")), (2, 7));
        let said = commits(at).unwrap();
        assert!(said.contains("Knives-removed: mine"), "{said}");
        assert!(!said.contains("not mine"), "reason: anothers_word {said}");
        assert_eq!(g(&["status", "--porcelain"]), "", "reason: touched");
    }

    /// What [`all`] puts together (afb95 on fcbb4efd7e L2): a system whose cells left nothing, one
    /// said not to run that did, knives less (said only on main), and a commit before that does
    /// not read.
    #[test]
    fn every_part_is_put_together() {
        let t = tempfile::tempdir().unwrap();
        let at = t.path().join("repo");
        let g = |args: &[&str]| {
            let fixed = ["-c", "user.name=t", "-c", "user.email=t@localhost"];
            git(&at, None, &[&fixed[..], args].concat()).unwrap();
        };
        let put = |files: &[(String, String)]| {
            for (f, text) in files {
                let f = at.join(f);
                std::fs::create_dir_all(f.parent().unwrap()).unwrap();
                std::fs::write(f, text).unwrap();
            }
        };
        std::fs::create_dir(&at).unwrap();
        g(&["init", "-q", "-b", "main"]);
        put(&[(".github/workflows/aibd.yml".into(), FLOW.into())]);
        put(&four());
        for f in ["lost", "mended", "still"] {
            put(&[file(&format!("crates/a/knives/{f}.sh"), "job=nowhere", 1)]);
        }
        g(&["add", "-A"]);
        g(&["commit", "-q", "-m", "one"]);
        std::fs::remove_file(at.join("crates/a/knives/lost.sh")).unwrap();
        put(&[file("crates/a/knives/u.sh", "os=unix", 1)]);
        put(&[file("crates/a/knives/mended.sh", "job=mac-by-hand", 1)]);
        g(&["add", "-A"]);
        g(&["commit", "-q", "-m", "less"]);

        let cells = t.path().join("cells");
        let left = |os: &str, f: &str, n: usize| {
            let says = format!(
                "KNIVES-SCRIPT crates/a/knives/{f}: rc=0 secs=1\n\
                 KNIVES-COUNT crates/a/knives/{f}: bit={n} total={n} controls=0\n"
            );
            std::fs::create_dir_all(cells.join(os)).unwrap();
            std::fs::write(cells.join(os).join("x-0-a1.txt"), says).unwrap();
        };
        left("linux", "u.sh", 1);
        left("windows", "w.sh", 1);
        let now = || {
            let (flows, files) = read(&at).unwrap();
            tree(&flows, &files)
        };
        let ask = |not_run: &[&str], main: bool| {
            let o = Opts {
                root: at.display().to_string(),
                cells: cells.display().to_string(),
                not_run: not_run
                    .iter()
                    .map(|os| ((*os).to_owned(), "draft".to_owned()))
                    .collect(),
                main,
            };
            all(&o, &now()).unwrap()
        };
        let still = "crates/a/knives/still.sh: no step runs it";
        let before = "before this: crates/a/knives/still.sh: no step runs it";
        let nothing = "macos: the cells left nothing";
        let less = "crates/a/knives/u.sh: linux had 2 knives and has 1, 1 less; the commits say 0";
        let gone =
            "crates/a/knives/lost.sh: macos had 1 knives and has 0, 1 less; the commits say 0";
        assert_eq!(
            ask(&["macos"], true),
            [still, before],
            "reason: main_says_only"
        );
        assert_eq!(
            ask(&[], true),
            [still, nothing, before],
            "reason: nothing_left"
        );
        let both = ask(&["macos", "windows"], true);
        let ran = "windows: said not to run, and it left lines";
        assert_eq!(both, [still, ran, before], "reason: ran_all_the_same");
        let pr = ask(&["macos"], false);
        assert_eq!(pr, [still, before, gone, less], "reason: less_is_red");
        left("linux", "u.sh", 2);
        let two = ask(&["macos"], true);
        assert_eq!(two.len(), 3, "reason: a_cells_own_count {two:?}");
    }

    /// afb95 12-13 L2: main's own old file did not read, and this pull request mends it.
    #[test]
    fn what_did_not_read_before_is_wrong_only_while_it_still_does_not() {
        let was = [
            "a/x.sh:9: a loop".to_owned(),
            "a/y.sh: no step runs it".to_owned(),
            "no file named".to_owned(),
        ];
        let told = |w: &str| format!("before this: {w}");
        let now = ["a/x.sh:30: another line of it".to_owned()];
        let (still, mended) = unread_before(&was, &now);
        assert_eq!(still, [told(&was[0]), told(&was[2])], "reason: still");
        assert_eq!(mended, [told(&was[1])], "reason: mended");
        let (still, mended) = unread_before(&was[..2], &[]);
        assert_eq!((still.len(), mended.len()), (0, 2), "reason: all_mended");
    }

    /// Knives in a workflow's own lines, and the files of every system, are counted to be said.
    #[test]
    fn what_is_not_held_against_a_run_is_counted() {
        let line =
            "        run: python3 -I scripts/knife.py a.rs 'a' 'b' --expect-fail c -- true\n";
        let flow = format!("{FLOW}      - name: one of its own\n{line}");
        let mut files = four();
        files.push(file("crates/a/knives/y.sh", "os=any", 1));
        let t = tree(&[("aibd.yml".into(), flow)], &files);
        assert_eq!(t.inline, 1, "reason: written_in_the_workflow");
        assert_eq!(t.any_os, BTreeMap::from([("linux", 1)]), "reason: any");
        assert_eq!(read_of(&four()).inline, 0, "reason: none_there");
    }

    /// The real files: each in one place, none unread; what each cell would say is right.
    #[test]
    fn the_repo_is_read_and_its_own_count_is_right() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let (flows, files) = read(&root).unwrap();
        let t = tree(&flows, &files);
        assert!(t.wrong.is_empty(), "reason: wrong\n{}", t.wrong.join("\n"));
        for os in ALL.map(word) {
            let files = &t.cells[os];
            assert!(files.values().any(|n| n.knives > 0), "reason: {os}_empty");
            let mut lines = String::new();
            for (f, n) in files {
                let (k, c) = (n.knives, n.controls);
                lines.push_str(&format!("KNIVES-SCRIPT {f}: rc=0 secs=1\n"));
                lines.push_str(&format!(
                    "KNIVES-COUNT {f}: bit={k} total={k} controls={c}\n"
                ));
            }
            let (wrong, _) = check_cell(os, files, &lines);
            assert!(wrong.is_empty(), "reason: {os}\n{}", wrong.join("\n"));
        }
    }
}
