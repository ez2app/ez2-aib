//! `aib-xtask knife-groups`: the knife scripts of a CI job over as many cells as their real time
//! asks for, so that no cell runs into its limit (Andy 12-23: the knives on GitHub have to be
//! split, or they always hit the limit).
//!
//! Before: fourteen cells planned from a table that knew 327 of 835 scripts. Twelve of them were
//! cut at 300 minutes (#1038 05f4a215: 5,297 of 15,072 knives never reached), and a cut cell and
//! a knife that did not bite were the same red.
//!
//! ```text
//! aib-xtask knife-groups plan [--github] [--cap-mins N] (--list FILE | --job JOB --only-os OS,...) [ROOT]
//! aib-xtask knife-groups run --plan FILE --group N --runner AIB-KNIFE --results FILE --stop-mins N
//! aib-xtask knife-groups report --plan FILE [--group N] [--jobs FILE] [--counts FILE] [--github] RESULTS...
//! aib-xtask knife-groups learn (--list FILE | --job JOB --only-os OS,...) [--root DIR] RESULTS...
//! ```
//!
//! - **plan**: reads the listed scripts (what run-knives.sh prints with `AIB_KNIVES_LIST=1`; it
//!   stays the reader of the headers), weighs each by `xtask/knife-times.tsv`, cuts a
//!   script over [`WHOLE_MINS`] into parts of at most [`PART_MINS`], and takes the fewest groups
//!   that keep every group under the cap. Nobody writes a list and nobody sets the number: a new
//!   script changes the plan by itself. A script the table does not know weighs a third more
//!   than it looks, so a new one makes the groups more, not longer. The same tree gives
//!   the same plan in every cell. Every item of every script is in exactly one part, or rc 2.
//! - **run**: one group, each script by aib-knife as it is. A part is the script with the lines
//!   of the other parts' knives left empty, so every knife keeps its line; the parser that runs
//!   it has to read exactly the knives of the part from it, word for word, or nothing is run.
//!   What aib-knife prints is shown and kept, and read for what became of each knife. No script
//!   is begun after the stop time, and what was not reached is named.
//!   aib-knife looks at a command without a knife once, before the first knife of it. A test that
//!   goes red by itself after that would read as a bite, so every command of the group is run
//!   once more at the end, on the tree as it is: red, and none of its knives of this group counts.
//!   A knife with `# knife-zone: Asia/Taipei` on the line above it cannot bite on a computer that
//!   is on UTC. With `--zone-cmd PROGRAM` such knives are run after the others of their part:
//!   the program is called with the zone, they run and are looked at once more, and it is called
//!   with nothing to put the computer's own zone back. All other knives keep the computer's zone.
//! - **report**: should run, ran, bit, did not bite, could not be judged, not reached, for a
//!   group or for all; the names of whatever is not a bite; and which of the two reds it is, a
//!   hole or no time. With `--jobs` (`<name>\t<status>\t<conclusion>`) a group that waits for a
//!   computer is said to wait, not to have failed.
//! - **again**: a cell run again on GitHub ("re-run failed jobs") leaves the groups that passed
//!   alone, and the report takes them in: of each group the last attempt counts. Every results
//!   file says the commit and the tree checked out, the pull request's own commit, RUSTFLAGS, the
//!   image, the plan and the group; when any but the image is another one, the file is named and
//!   not counted, not one knife of it.
//! - **learn**: a new table from results files.
//!
//! rc: 0 good; 1 a hole, or something not judged; 2 usage, a file not read, a plan that is not
//! whole; 3 no hole seen and not everything reached (or not finished yet).

use aib_knife::outcome::{Noop, Run};
use aib_knife::read_sh::{parse_sh, ShItem};
use aib_knife::runner::{baseline, effective_cmd, group_knives_by_cmd, run_plain};
use aib_knife::spec::Knife;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, Write};
use std::path::Path;

/// A script that takes longer than this is cut…
pub const WHOLE_MINS: u64 = 30;
/// …into parts of at most this. One knife is never cut, however long it takes.
pub const PART_MINS: u64 = 25;
/// A group is planned to take at most this. The same script took up to 1.4 times as long on a
/// slow computer as on a fast one (513 scripts, five rounds), so a slow group ends in about
/// three hours, well inside the step's five.
pub const CAP_MINS: u64 = 158;
/// What a group takes before its first knife: the checkout, the tools and the first build.
const START_S: u64 = 240;
/// A script's own start.
const SCRIPT_S: u64 = 2;
/// GitHub starts no more than 256 jobs from one matrix.
const MOST_GROUPS: usize = 250;
/// Tenths of a second a knife is taken to need when nothing like it was measured.
const UNKNOWN: u64 = 300;
/// A control runs a whole list of tests, twice.
const CONTROL: u64 = 1200;

const TABLE: &str = "xtask/knife-times.tsv";

/// One thing a script does, by the name aib-knife has for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    /// The command of a knife; `None` for a control or a line that could not be read.
    pub cmd: Option<String>,
}

/// An item's name: a knife's as aib-knife gives it (`k012@L44`), else its line (`line=7`).
fn item_name(i: &ShItem) -> Option<String> {
    match i {
        ShItem::Knife(k) => Some(k.name.clone()),
        ShItem::Control { line, .. }
        | ShItem::Unparseable { line, .. }
        | ShItem::NonKnifeAction { line, .. } => Some(format!("line={line}")),
        ShItem::EndsHere { .. } => None,
    }
}

/// The line of an item, by its name.
fn line_of(name: &str) -> Option<usize> {
    let n = name.strip_prefix("line=");
    n.or_else(|| Some(name.split_once("@L")?.1))?.parse().ok()
}

/// The script of a part: the same lines, those of the items not in `names` left empty. Read by
/// aib-knife's own parser it is these items and no other, each on its line and word for word,
/// or it is no part.
pub fn part_text(text: &str, names: &[String]) -> Result<String, String> {
    let keep: BTreeSet<&str> = names.iter().map(String::as_str).collect();
    let all = parse_sh(text);
    let mut starts: BTreeMap<usize, bool> = BTreeMap::new();
    for i in &all {
        if let Some(n) = item_name(i) {
            let line = line_of(&n).ok_or_else(|| format!("{n}: no line in the name"))?;
            if starts.insert(line, keep.contains(n.as_str())).is_some() {
                return Err(format!("line {line}: two items on it"));
            }
        }
    }
    let mut lines: Vec<&str> = text.lines().collect();
    let logical = crate::knife_anchors::logical_lines(text);
    for (at, (from, _)) in logical.iter().enumerate() {
        if starts.get(from) == Some(&false) {
            let to = logical.get(at + 1).map_or(lines.len(), |(n, _)| n - 1);
            lines[from - 1..to].fill("");
        }
    }
    let out = lines.join("\n") + "\n";
    reads_as(&out, &all, &keep)?;
    Ok(out)
}

/// The part reads as the items it is to keep, each as it was, and as no other.
fn reads_as(part: &str, all: &[ShItem], keep: &BTreeSet<&str>) -> Result<(), String> {
    // a knife's number counts the knives before it: only its line stays the same
    let same = |i: &ShItem| match i {
        ShItem::Knife(k) => {
            let mut k = k.clone();
            k.name = line_of(&k.name).unwrap_or(0).to_string();
            format!("{k:?}")
        }
        other => format!("{other:?}"),
    };
    let want: Vec<String> = all
        .iter()
        .filter(|i| item_name(i).is_none_or(|n| keep.contains(n.as_str())))
        .map(same)
        .collect();
    let have: Vec<String> = parse_sh(part).iter().map(same).collect();
    if want != have {
        return Err("it cannot be cut: a part does not read as its own knives".into());
    }
    Ok(())
}

/// What became of one item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Said {
    Bit,
    Survived,
    NotFallen,
    /// It could not be judged: its tests are red without it, its path is refused, …
    NotRun,
    /// The time was up before it. Says nothing about the knife.
    NotReached,
    ControlGreen,
    ControlRed,
    /// The knife's command, once more at the end of the group with no knife in: still green…
    EndGreen,
    /// …or red by itself: what it said before was no bite of the knife's.
    EndRed,
}

impl Said {
    const ALL: [Said; 9] = [
        Said::Bit,
        Said::Survived,
        Said::NotFallen,
        Said::NotRun,
        Said::NotReached,
        Said::ControlGreen,
        Said::ControlRed,
        Said::EndGreen,
        Said::EndRed,
    ];

    /// As aib-knife prints it (`NOT-REACHED` and `END-…` are our own).
    fn word(self) -> &'static str {
        match self {
            Said::Bit => "BIT",
            Said::Survived => "SURVIVED",
            Said::NotFallen => "NOT-FALLEN",
            Said::NotRun => "NOT-RUN",
            Said::NotReached => "NOT-REACHED",
            Said::ControlGreen => "CONTROL-GREEN",
            Said::ControlRed => "CONTROL-RED",
            Said::EndGreen => "END-GREEN",
            Said::EndRed => "END-RED",
        }
    }

    fn read(word: &str) -> Option<Said> {
        Said::ALL.into_iter().find(|s| s.word() == word)
    }
}

/// One line of a results file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub file: String,
    pub name: String,
    pub said: Said,
    /// Tenths of a second the knife's own command took; 0 when it was not run.
    pub tenths: u64,
}

impl Line {
    fn text(&self) -> String {
        let (word, t) = (self.said.word(), self.tenths);
        format!("{}\t{}\t{word}\t{t}\n", self.file, self.name)
    }
}

/// Reads the lines of a results file. A last one with no end was cut while written: left out, so
/// its item counts as not reached. Any other that is not a result is an error.
fn read_lines(text: &str) -> Result<Vec<Line>, String> {
    let whole = text.rfind('\n').map_or("", |at| &text[..at]);
    let read = |l: &str| {
        let bad = || format!("not a result: {l}");
        let f: Vec<&str> = l.trim_end_matches('\r').split('\t').collect();
        let [file, name, word, tenths] = f[..] else {
            return Err(bad());
        };
        Ok(Line {
            file: file.to_owned(),
            name: name.to_owned(),
            said: Said::read(word).ok_or_else(bad)?,
            tenths: tenths.parse().map_err(|_| bad())?,
        })
    };
    whole.lines().filter(|l| !l.is_empty()).map(read).collect()
}

/// A line aib-knife printed, when it says what became of an item: its line in the file, the word
/// and the tenths of a second.
fn printed(line: &str) -> Option<(usize, Said, u64)> {
    let mut words = line.split(' ');
    let ours = [Said::NotReached, Said::EndGreen, Said::EndRed];
    let said = Said::read(words.next()?).filter(|s| !ours.contains(s))?;
    let at = line_of(words.next()?)?;
    let secs = words.next().and_then(|w| w.strip_prefix("secs="));
    let secs: f64 = secs.and_then(|s| s.parse().ok()).unwrap_or(0.0);
    Some((at, said, (secs * 10.0).round() as u64))
}

/// The items of a script, in the order aib-knife runs them: controls first, then the knives by
/// their command (each change of command costs one run without a knife).
pub fn items(text: &str) -> Vec<Item> {
    let (mut out, mut knives) = (Vec::new(), Vec::new());
    for i in parse_sh(text) {
        match (item_name(&i), i) {
            (_, ShItem::Knife(k)) => knives.push(k),
            (Some(name), _) => out.push(Item { name, cmd: None }),
            (None, _) => {}
        }
    }
    for k in group_knives_by_cmd(knives) {
        let cmd = effective_cmd(&k)
            .0
            .join(" ")
            .replace(['\t', '\n', '\r'], " ");
        out.push(Item {
            name: k.name,
            cmd: Some(cmd),
        });
    }
    out
}

/// Commands of one kind take about as long: the package of a cargo command, else the program.
fn kind(cmd: &str) -> &str {
    let mut words = cmd.split(' ');
    let first = words.next().unwrap_or("");
    if first != "cargo" {
        return first;
    }
    while let Some(w) = words.next() {
        if w == "-p" || w == "--package" {
            return words.next().unwrap_or(first);
        }
    }
    first
}

/// The measured times, in tenths of a second.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Times {
    /// By command, those far from their kind's.
    pub cmd: BTreeMap<String, u64>,
    pub kind: BTreeMap<String, u64>,
    /// Scripts every knife of which was measured: how many knives it had, and its time.
    pub script: BTreeMap<String, (usize, u64)>,
}

impl Times {
    /// `kind\t<tenths>\t<kind>`, `cmd\t<tenths>\t<command>`, `script\t<tenths>\t<knives>\t<path>`;
    /// `#` lines and empty ones are left out. Anything else, and a line that comes twice, is an
    /// error with its number.
    pub fn read(text: &str) -> Result<Times, String> {
        let mut t = Times::default();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim_end_matches('\r');
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let bad = || format!("line {}: not a time: {line}", n + 1);
            let num = |s: &str| s.parse::<u64>().map_err(|_| bad());
            let f: Vec<&str> = line.split('\t').collect();
            let twice = match f[..] {
                ["kind", s, k] => t.kind.insert(k.into(), num(s)?).is_some(),
                ["cmd", s, c] => t.cmd.insert(c.into(), num(s)?).is_some(),
                ["script", s, k, p] => {
                    let k = k.parse().map_err(|_| bad())?;
                    t.script.insert(p.into(), (k, num(s)?)).is_some()
                }
                _ => return Err(bad()),
            };
            if twice {
                return Err(format!("line {}: in the table twice: {line}", n + 1));
            }
        }
        Ok(t)
    }

    pub fn write(&self) -> String {
        let mut s = String::new();
        for (k, t) in &self.kind {
            s.push_str(&format!("kind\t{t}\t{k}\n"));
        }
        for (c, t) in &self.cmd {
            s.push_str(&format!("cmd\t{t}\t{c}\n"));
        }
        for (p, (k, t)) in &self.script {
            s.push_str(&format!("script\t{t}\t{k}\t{p}\n"));
        }
        s
    }

    /// One run of a command.
    fn one(&self, cmd: &str) -> u64 {
        let of_kind = || self.kind.get(kind(cmd));
        let t = self.cmd.get(cmd).or_else(of_kind);
        t.copied().unwrap_or(UNKNOWN)
    }

    /// Every command among the items once more at the end, with nothing changed since the one
    /// before: its time without what building takes, which is about its kind's.
    fn end(&self, items: &[Item]) -> u64 {
        let cmds: BTreeSet<&String> = items.iter().filter_map(|i| i.cmd.as_ref()).collect();
        let build = |c: &str| self.kind.get(kind(c)).copied().unwrap_or(0);
        cmds.iter()
            .map(|c| self.one(c).saturating_sub(build(c)).max(20))
            .sum()
    }

    /// The items in a row: a run of each, and one more, without a knife, wherever the command is
    /// another than before.
    pub fn row(&self, items: &[Item]) -> u64 {
        let mut before = None;
        let mut sum = SCRIPT_S * 10;
        for i in items {
            sum += match &i.cmd {
                None => CONTROL,
                Some(c) if before == Some(c) => self.one(c),
                Some(c) => 2 * self.one(c),
            };
            before = i.cmd.as_ref().or(before);
        }
        sum
    }

    /// A whole script, and whether it was measured. One that grew takes as much more. One not
    /// measured is taken to need a third more than it looks.
    pub fn whole(&self, path: &str, items: &[Item]) -> (u64, bool) {
        let now = items.iter().filter(|i| i.cmd.is_some()).count();
        match self.script.get(path) {
            Some(&(then, t)) if then > 0 => (t.max(t * now as u64 / then as u64), true),
            _ => (self.row(items) * 4 / 3, false),
        }
    }
}

/// Some items of one script, all of them when it is the only part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    pub path: String,
    /// `at` of `of`, from 1.
    pub at: usize,
    pub of: usize,
    /// Tenths of a second.
    pub tenths: u64,
    pub names: Vec<String>,
}

/// The items in a row, a new piece wherever the next item would take one over `most`.
fn pieces(items: &[Item], most: u64, real: impl Fn(&[Item]) -> u64) -> Vec<&[Item]> {
    let (mut out, mut from) = (Vec::new(), 0);
    for to in 1..=items.len() {
        if to == items.len() || real(&items[from..=to]) > most {
            out.push(&items[from..to]);
            from = to;
        }
    }
    out
}

/// A script as one unit, or cut into parts in the order it is run.
pub fn cut(path: &str, items: &[Item], times: &Times) -> Vec<Unit> {
    let (all, _) = times.whole(path, items);
    let names = |part: &[Item]| part.iter().map(|i| i.name.clone()).collect::<Vec<_>>();
    // the script's real time over what its commands say: a part takes its share of it
    let row = times.row(items).max(1);
    let real = |part: &[Item]| times.row(part).saturating_mul(all.max(row)) / row;
    let rows = if all <= WHOLE_MINS * 600 {
        vec![(all + times.end(items), names(items))]
    } else {
        let most = PART_MINS * 600;
        let count = pieces(items, most, real).len();
        // as many parts as that takes, and as even as they go: none of two minutes at the end
        let even = (1..PART_MINS)
            .map(|m| pieces(items, m * 600, real))
            .find(|p| p.len() <= count);
        let parts = even.unwrap_or_else(|| pieces(items, most, real));
        let of = |p| (real(p) + times.end(p), names(p));
        parts.into_iter().map(of).collect()
    };
    let of = rows.len();
    let unit = |(n, (tenths, names))| Unit {
        path: path.to_owned(),
        at: n + 1,
        of,
        tenths,
        names,
    };
    rows.into_iter().enumerate().map(unit).collect()
}

/// The heaviest first, each to the group with the least so far. The same input gives the same
/// groups, in every cell.
fn place(units: &[Unit], groups: usize) -> Vec<Vec<Unit>> {
    let mut order: Vec<&Unit> = units.iter().collect();
    order.sort_by(|a, b| {
        let key = |u: &Unit| (u.path.clone(), u.at);
        b.tenths.cmp(&a.tenths).then_with(|| key(a).cmp(&key(b)))
    });
    let mut out: Vec<(u64, Vec<Unit>)> = vec![(START_S * 10, Vec::new()); groups];
    for u in order {
        if let Some(g) = out.iter_mut().min_by_key(|g| g.0) {
            g.0 += u.tenths;
            g.1.push(u.clone());
        }
    }
    let sorted = |(_, mut us): (u64, Vec<Unit>)| {
        us.sort_by(|a, b| (&a.path, a.at).cmp(&(&b.path, b.at)));
        us
    };
    out.into_iter().map(sorted).collect()
}

/// Tenths of a second a group is planned to take.
fn load(group: &[Unit]) -> u64 {
    START_S * 10 + group.iter().map(|u| u.tenths).sum::<u64>()
}

/// The fewest groups that all stay under the cap. A cap no plan can keep (one long knife) gives
/// the groups where more of them would not help.
pub fn groups(units: &[Unit], cap_mins: u64) -> Result<Vec<Vec<Unit>>, String> {
    if units.is_empty() {
        return Err("no knife script is listed".into());
    }
    let longest = units.iter().map(|u| u.tenths).max().unwrap_or(0);
    let cap = (cap_mins * 600).max(START_S * 10 + longest);
    for n in 1..=units.len().min(MOST_GROUPS) {
        let g = place(units, n);
        if g.iter().all(|g| load(g) <= cap) {
            return Ok(g);
        }
    }
    Err(format!(
        "more than {MOST_GROUPS} groups of {cap_mins} minutes are needed: more than one matrix can hold"
    ))
}

/// Every item of every script in exactly one unit, and none that is not there.
pub fn whole(plan: &[Vec<Unit>], scripts: &BTreeMap<String, Vec<Item>>) -> Result<(), String> {
    let mut got: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for u in plan.iter().flatten() {
        let names = got.entry(&u.path).or_default();
        names.extend(u.names.iter().map(String::as_str));
    }
    let strange: Vec<&&str> = got.keys().filter(|p| !scripts.contains_key(**p)).collect();
    if !strange.is_empty() {
        return Err(format!("the plan has scripts not listed: {strange:?}"));
    }
    for (path, items) in scripts {
        let mut want: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
        let Some(mut have) = got.remove(path.as_str()) else {
            return Err(format!("the plan leaves out {path}"));
        };
        want.sort_unstable();
        have.sort_unstable();
        if want != have {
            return Err(format!(
                "{path}: {} items in the plan, {} in the file, or not the same ones",
                have.len(),
                want.len()
            ));
        }
    }
    Ok(())
}

/// `<group>\t<path>\t<at>/<of>\t<tenths>\t<names, comma between>` a unit.
pub fn write_plan(plan: &[Vec<Unit>]) -> String {
    let mut s = String::new();
    for (g, us) in plan.iter().enumerate() {
        for u in us {
            let names = u.names.join(",");
            s.push_str(&format!(
                "{}\t{}\t{}/{}\t{}\t{names}\n",
                g + 1,
                u.path,
                u.at,
                u.of,
                u.tenths
            ));
        }
    }
    s
}

pub fn read_plan(text: &str) -> Result<Vec<Vec<Unit>>, String> {
    let mut out: Vec<Vec<Unit>> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let bad = || format!("line {}: not a line of a plan: {line}", n + 1);
        let f: Vec<&str> = line.trim_end_matches('\r').split('\t').collect();
        let [g, path, part, tenths, names] = f[..] else {
            return Err(bad());
        };
        let num = |s: &str| s.parse::<usize>().map_err(|_| bad());
        let (at, of) = part.split_once('/').ok_or_else(bad)?;
        let (g, at, of) = (num(g)?, num(at)?, num(of)?);
        if g == 0 || g > MOST_GROUPS || at == 0 || at > of {
            return Err(bad());
        }
        if out.len() < g {
            out.resize(g, Vec::new());
        }
        out[g - 1].push(Unit {
            path: path.to_owned(),
            at,
            of,
            tenths: tenths.parse().map_err(|_| bad())?,
            names: names
                .split(',')
                .filter(|n| !n.is_empty())
                .map(str::to_owned)
                .collect(),
        });
    }
    if out.is_empty() || out.iter().any(Vec::is_empty) {
        return Err("a plan with an empty group, or none".into());
    }
    Ok(out)
}

/// What the results say about the units of a group (or of all).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Tally {
    /// Knives planned.
    pub knives: usize,
    pub bit: usize,
    /// Its test did not go red, or another one did: a hole until somebody has looked.
    pub missed: Vec<String>,
    /// Could not be judged, whatever the time: red before the knife, a path refused, a red
    /// control, a line not read. Knives and controls.
    pub not_judged: Vec<String>,
    /// How many of `not_judged` are knives.
    pub not_judged_knives: usize,
    /// The time was up before them, or the cell was cut and left nothing about them.
    pub not_reached: Vec<String>,
    pub not_reached_knives: usize,
    /// Results that do not belong here: two for one item, or one the plan does not have.
    pub wrong: Vec<String>,
}

impl Tally {
    /// Judged one way or the other.
    pub fn ran(&self) -> usize {
        self.bit + self.missed.len()
    }

    pub fn of(units: &[Unit], results: &[Line]) -> Tally {
        let mut said: BTreeMap<(&str, &str), Vec<Said>> = BTreeMap::new();
        for r in results {
            let at = (r.file.as_str(), r.name.as_str());
            said.entry(at).or_default().push(r.said);
        }
        let mut t = Tally::default();
        for u in units {
            for name in &u.names {
                let knife = !name.starts_with("line=");
                let shown = format!("{} {name}", u.path);
                t.knives += usize::from(knife);
                let got = said.remove(&(u.path.as_str(), name.as_str()));
                match got.as_deref().unwrap_or_default() {
                    [Said::Bit, Said::EndGreen] if knife => t.bit += 1,
                    // cut before the end: it bit, and nobody knows whether by itself
                    [Said::Bit] if knife => {
                        t.not_reached.push(format!("{shown} 咬了，結尾沒複查到"));
                        t.not_reached_knives += 1;
                    }
                    [Said::Bit, Said::EndRed] if knife => {
                        let red = Said::EndRed.word();
                        t.not_judged
                            .push(format!("{shown} {red} 結尾複查時測試自己就紅"));
                        t.not_judged_knives += 1;
                    }
                    [Said::ControlGreen] if !knife => {}
                    [s @ (Said::Survived | Said::NotFallen)] if knife => {
                        t.missed.push(format!("{shown} {}", s.word()));
                    }
                    [] | [Said::NotReached] => {
                        t.not_reached.push(shown);
                        t.not_reached_knives += usize::from(knife);
                    }
                    [s] => {
                        t.not_judged.push(format!("{shown} {}", s.word()));
                        t.not_judged_knives += usize::from(knife);
                    }
                    many => {
                        t.wrong.push(format!("{shown}: {} results", many.len()));
                        // not one that can be believed: it is not counted as run
                        t.not_judged_knives += usize::from(knife);
                    }
                }
            }
        }
        for (path, name) in said.into_keys() {
            t.wrong.push(format!("{path} {name}: not in this plan"));
        }
        t
    }

    pub fn rc(&self) -> u8 {
        if !(self.missed.is_empty() && self.not_judged.is_empty() && self.wrong.is_empty()) {
            1
        } else if self.not_reached.is_empty() {
            0
        } else {
            3
        }
    }

    /// 該跑 = 跑了 + 跑不成 + 沒跑到, or a knife was lost on the way.
    pub fn adds_up(&self) -> bool {
        self.knives == self.ran() + self.not_judged_knives + self.not_reached_knives
    }

    fn counts(&self) -> String {
        format!(
            "該跑={} 跑了={} 咬住={} 沒咬={} 跑不成={} 沒跑到={}",
            self.knives,
            self.ran(),
            self.bit,
            self.missed.len(),
            self.not_judged_knives,
            self.not_reached_knives
        )
    }

    /// Which red it is, in one line.
    fn verdict(&self) -> String {
        let mut why = Vec::new();
        if !self.missed.is_empty() {
            why.push(format!("有洞：{} 把沒咬住，要看", self.missed.len()));
        }
        if !self.not_judged.is_empty() {
            why.push(format!(
                "{} 項跑不成（下刀前就紅、路徑不收或對照刀不對），跟時間無關",
                self.not_judged.len()
            ));
        }
        if !self.wrong.is_empty() {
            why.push(format!("{} 筆紀錄對不起來", self.wrong.len()));
        }
        if !self.not_reached.is_empty() {
            let rest = if why.is_empty() {
                "，已經跑的沒有發現洞"
            } else {
                ""
            };
            let n = self.not_reached.len();
            why.push(format!("時間不夠：{n} 項沒跑到{rest}"));
        }
        if why.is_empty() {
            "綠：全部跑了，全部咬住".into()
        } else {
            format!("紅：{}", why.join("；"))
        }
    }

    /// The short title a red gets on GitHub's own page.
    fn title(&self) -> &'static str {
        if !self.missed.is_empty() {
            "有洞"
        } else if self.rc() == 1 {
            "跑不成"
        } else {
            "時間不夠"
        }
    }

    fn lists(&self) -> String {
        let mut s = String::new();
        for (head, names) in [
            ("沒咬（有洞，要看）", &self.missed),
            ("跑不成（不是時間）", &self.not_judged),
            ("對不起來的紀錄", &self.wrong),
            ("沒跑到（時間不夠，不是洞）", &self.not_reached),
        ] {
            if !names.is_empty() {
                s.push_str(&format!("{head}，{} 項：\n", names.len()));
                for n in names {
                    s.push_str(&format!("  {n}\n"));
                }
            }
        }
        s
    }
}

/// Where a group is, by its job on GitHub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Job {
    /// No computer yet. Not broken: it starts when one before it ends.
    Waits,
    Runs,
    Ended,
    Cancelled,
}

/// The groups' jobs from `<name>\t<status>\t<conclusion>` lines; the group is the `N` of the
/// `(Linux, N/M)` a cell's name ends with. Other jobs, the macOS cells too, are not looked at.
/// A group's last line counts.
pub fn jobs(text: &str) -> BTreeMap<usize, Job> {
    let mut out = BTreeMap::new();
    for line in text.lines() {
        let f: Vec<&str> = line.trim_end_matches('\r').split('\t').collect();
        let [name, status, conclusion] = f[..] else {
            continue;
        };
        let group = name
            .strip_suffix(')')
            .and_then(|n| n.split_once("(Linux, "))
            .and_then(|(_, part)| part.split_once('/'))
            .and_then(|(n, _)| n.parse().ok());
        if let Some(g) = group {
            let job = match (status, conclusion) {
                ("completed", "cancelled" | "skipped") => Job::Cancelled,
                ("completed", _) => Job::Ended,
                ("in_progress", _) => Job::Runs,
                _ => Job::Waits,
            };
            out.insert(g, job);
        }
    }
    out
}

/// The whole round: a line for each group, then all of them together.
fn round(
    plan: &[Vec<Unit>],
    results: &[Line],
    jobs: Option<&BTreeMap<usize, Job>>,
) -> (u8, String) {
    let mut s = String::new();
    let mut open = 0;
    let units: Vec<Unit> = plan.concat();
    for (n, us) in plan.iter().enumerate() {
        let own: BTreeSet<(&str, &str)> = us
            .iter()
            .flat_map(|u| u.names.iter().map(|n| (u.path.as_str(), n.as_str())))
            .collect();
        let of = |r: &&Line| own.contains(&(r.file.as_str(), r.name.as_str()));
        let got: Vec<Line> = results.iter().filter(of).cloned().collect();
        let t = Tally::of(us, &got);
        // a group nobody asked GitHub about, or that GitHub does not know, has ended for us
        let job = jobs.map_or(Job::Ended, |j| {
            j.get(&(n + 1)).copied().unwrap_or(Job::Ended)
        });
        let how = match job {
            Job::Waits => "還在排隊，不是壞了；前面的跑完就會開始".into(),
            Job::Runs => "還在跑，還沒交結果".into(),
            Job::Cancelled if got.is_empty() => {
                "被取消，一把都沒跑；不是刀的問題，重跑這一組就好".into()
            }
            Job::Ended if got.is_empty() => "沒有交出任何結果：這一組自己壞了，看它的紀錄".into(),
            _ => t.verdict(),
        };
        open += usize::from(matches!(job, Job::Waits | Job::Runs));
        s.push_str(&format!(
            "第 {}/{} 組 {} {how}\n",
            n + 1,
            plan.len(),
            t.counts()
        ));
    }
    let t = Tally::of(&units, results);
    let sum = if t.adds_up() {
        "對得起來"
    } else {
        "對不起來"
    };
    s.push_str(&t.lists());
    s.push_str(&format!(
        "全部 {} 組 {} {sum}（該跑 = 跑了 + 跑不成 + 沒跑到）\n",
        plan.len(),
        t.counts()
    ));
    if open > 0 {
        s.push_str(&format!(
            "還沒跑完：{open} 組在排隊或在跑，這時的「沒跑到」不算數\n"
        ));
        return (if t.rc() == 1 { 1 } else { 3 }, s);
    }
    s.push_str(&t.verdict());
    s.push('\n');
    (if t.adds_up() { t.rc() } else { 1 }, s)
}

/// The lower median.
fn median(v: &mut [u64]) -> u64 {
    v.sort_unstable();
    v.get(v.len().saturating_sub(1) / 2).copied().unwrap_or(0)
}

/// A table from what was measured: by knife the median of its runs, by command that of all of
/// its runs. A script is in it when each of its knives, or its command, was measured. A command
/// has a line of its own only when it is a quarter away from its kind's.
pub fn learn(scripts: &BTreeMap<String, Vec<Item>>, results: &[Line]) -> Times {
    let mut knife: BTreeMap<(&str, &str), Vec<u64>> = BTreeMap::new();
    for r in results {
        if matches!(r.said, Said::Bit | Said::Survived | Said::NotFallen) {
            let at = (r.file.as_str(), r.name.as_str());
            knife.entry(at).or_default().push(r.tenths.max(1));
        }
    }
    let mut by_cmd: BTreeMap<&str, Vec<u64>> = BTreeMap::new();
    for (path, items) in scripts {
        for i in items {
            if let (Some(c), Some(v)) = (&i.cmd, knife.get(&(path.as_str(), i.name.as_str()))) {
                by_cmd.entry(c).or_default().extend(v);
            }
        }
    }
    let cmd: BTreeMap<&str, u64> = by_cmd
        .into_iter()
        .map(|(c, mut v)| (c, median(&mut v)))
        .collect();
    let mut kinds: BTreeMap<&str, Vec<u64>> = BTreeMap::new();
    for (c, t) in &cmd {
        kinds.entry(kind(c)).or_default().push(*t);
    }
    let mut out = Times::default();
    for (k, mut v) in kinds {
        out.kind.insert(k.to_owned(), median(&mut v));
    }
    for (c, &t) in &cmd {
        let usual = out.kind.get(kind(c)).copied().unwrap_or(0);
        if t.abs_diff(usual) * 4 > usual {
            out.cmd.insert((*c).to_owned(), t);
        }
    }
    for (path, items) in scripts {
        let (mut sum, mut before, mut knives) = (SCRIPT_S * 10, None, 0);
        let mut known = true;
        for i in items {
            let Some(c) = &i.cmd else {
                sum += CONTROL;
                continue;
            };
            let Some(&usual) = cmd.get(c.as_str()) else {
                known = false;
                break;
            };
            let own = knife.get_mut(&(path.as_str(), i.name.as_str()));
            sum += own.map_or(usual, |v| median(v));
            if before != Some(c) {
                sum += usual;
            }
            before = Some(c);
            knives += 1;
        }
        if known && knives > 0 {
            out.script.insert(path.clone(), (knives, sum));
        }
    }
    out
}

/// The first lines of a group's results: what they are results of. GitHub checks a pull request
/// out as a merge into its base, so the commit and the tree here are not the pull request's: when
/// the base moves the tree is another one, and nothing measured on the old one is of it.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Head {
    /// What was checked out, whole.
    pub commit: String,
    /// Its tree, whole.
    pub tree: String,
    /// The pull request's own last commit, `-` when there is none.
    pub pr_head: String,
    pub rustflags: String,
    /// The computer's image and its version.
    pub image: String,
    /// The plan's print ([`print_of`]).
    pub plan: String,
    pub group: usize,
}

const HEAD: &str = "# knife-groups results 1";

impl Head {
    fn text(&self) -> String {
        format!(
            "{HEAD}\n# commit={}\n# tree={}\n# pr_head={}\n# rustflags={}\n# image={}\n# plan={}\n# group={}\n",
            self.commit, self.tree, self.pr_head, self.rustflags, self.image, self.plan, self.group
        )
    }

    /// The head and the lines after it.
    fn read(text: &str) -> Result<(Head, Vec<Line>), String> {
        let mut lines = text.split_inclusive('\n');
        let end = |l: &str| l.trim_end_matches(['\n', '\r']).to_owned();
        if lines.next().map(end).as_deref() != Some(HEAD) {
            return Err("does not begin with what it is of".into());
        }
        let mut next = |key: &str| {
            let l = lines.next().map(end).unwrap_or_default();
            let v = l.strip_prefix("# ").and_then(|l| l.strip_prefix(key));
            let v = v.and_then(|v| v.strip_prefix('='));
            v.map(str::to_owned).ok_or(format!("no {key} at its head"))
        };
        let head = Head {
            commit: next("commit")?,
            tree: next("tree")?,
            pr_head: next("pr_head")?,
            rustflags: next("rustflags")?,
            image: next("image")?,
            plan: next("plan")?,
            group: next("group")?.parse().map_err(|_| "its group")?,
        };
        Ok((head, read_lines(&lines.collect::<String>())?))
    }

    /// Whether results with this head may be counted with those of `of`, or why not. The image
    /// is only said: GitHub changes it in the middle of a round.
    fn differs(&self, of: &Head) -> Option<String> {
        let one = |what: &str, a: &str, b: &str| (a != b).then(|| format!("{what} {a}"));
        one("提交", &self.commit, &of.commit)
            .or_else(|| one("樹", &self.tree, &of.tree))
            .or_else(|| one("PR 頭", &self.pr_head, &of.pr_head))
            .or_else(|| one("RUSTFLAGS", &self.rustflags, &of.rustflags))
            .or_else(|| one("分法", &self.plan, &of.plan))
    }
}

/// A group's results as they lie on the disk: the attempt is of the file's name.
pub struct Cell {
    pub at: String,
    pub attempt: u32,
    pub head: Head,
    pub lines: Vec<Line>,
}

/// The results of the same commit, tree, flags and plan as `of`, of each group its last attempt,
/// and what was left out.
pub fn of_this(cells: Vec<Cell>, of: &Head) -> (Vec<Line>, Vec<String>) {
    let mut last: BTreeMap<usize, Cell> = BTreeMap::new();
    let mut out = Vec::new();
    for c in cells {
        if let Some(why) = c.head.differs(of) {
            out.push(format!("{}：它是別的{why}，一把都不算", c.at));
        } else if last
            .get(&c.head.group)
            .is_none_or(|was| was.attempt < c.attempt)
        {
            last.insert(c.head.group, c);
        }
    }
    (last.into_values().flat_map(|c| c.lines).collect(), out)
}

/// `linux-3-a2`: the second attempt. A name that does not end so is a first one.
fn attempt(stem: &str) -> u32 {
    let n = stem.rsplit_once("-a").and_then(|(_, n)| n.parse().ok());
    n.unwrap_or(1)
}

const USAGE: &str = "usage: aib-xtask knife-groups plan [--github] [--cap-mins N] (--list FILE | --job JOB --only-os OS,...) [ROOT]\n       aib-xtask knife-groups run --plan FILE --group N --runner AIB-KNIFE --results FILE --stop-mins N [--zone-cmd PROGRAM]\n       aib-xtask knife-groups report --plan FILE [--group N] [--jobs FILE] [--counts FILE] [--github] RESULTS...\n       aib-xtask knife-groups learn (--list FILE | --job JOB --only-os OS,...) [--root DIR] RESULTS...";

/// `--key value` words, flags and the rest.
#[derive(Default)]
struct Args<'a> {
    of: BTreeMap<&'a str, &'a str>,
    rest: Vec<&'a str>,
}

fn args<'a>(words: &'a [String], keys: &[&str], flags: &[&str]) -> Result<Args<'a>, String> {
    let mut out = Args::default();
    let mut it = words.iter().map(String::as_str);
    while let Some(w) = it.next() {
        let value = if flags.contains(&w) {
            ""
        } else if keys.contains(&w) {
            it.next()
                .ok_or_else(|| format!("{w} needs a value\n{USAGE}"))?
        } else if w.starts_with("--") {
            return Err(format!("{w}: not an option\n{USAGE}"));
        } else {
            out.rest.push(w);
            continue;
        };
        if out.of.insert(w, value).is_some() {
            return Err(format!("{w} is given twice\n{USAGE}"));
        }
    }
    Ok(out)
}

impl<'a> Args<'a> {
    fn need(&self, key: &str) -> Result<&'a str, String> {
        let v = self.of.get(key).copied();
        v.ok_or_else(|| format!("{key} is missing\n{USAGE}"))
    }

    fn number(&self, key: &str) -> Result<Option<u64>, String> {
        let read = |v: &&str| v.parse().ok().filter(|n| *n > 0);
        match self.of.get(key) {
            None => Ok(None),
            Some(v) => match read(v) {
                Some(n) => Ok(Some(n)),
                None => Err(format!("{key} {v}: not a whole number from 1")),
            },
        }
    }
}

fn read(path: impl AsRef<Path>) -> Result<String, String> {
    let path = path.as_ref();
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn scripts(root: &Path, list: &str) -> Result<BTreeMap<String, Vec<Item>>, String> {
    let mut out = BTreeMap::new();
    for p in crate::knife_shards::parse_list(list)? {
        let its = items(&read(root.join(&p))?);
        out.insert(p, its);
    }
    Ok(out)
}

/// The scripts to take, one path a line: `--list FILE`, or those of `--job` for the systems of
/// `--only-os`, by their headers as run-knives.sh reads them.
fn listed(root: &Path, a: &Args<'_>) -> Result<String, String> {
    if let Some(at) = a.of.get("--list") {
        if a.of.contains_key("--job") || a.of.contains_key("--only-os") {
            return Err(format!("--list goes alone\n{USAGE}"));
        }
        return read(at);
    }
    let (job, os) = (a.need("--job")?, a.need("--only-os")?);
    let of = |e: std::io::Error| format!("crates: {e}");
    let mut out = BTreeSet::new();
    for krate in std::fs::read_dir(root.join("crates")).map_err(of)? {
        let dir = krate.map_err(of)?.path().join("knives");
        if !dir.is_dir() {
            continue;
        }
        for f in std::fs::read_dir(dir).map_err(of)? {
            let f = f.map_err(of)?.path();
            if f.extension().is_none_or(|x| x != "sh") {
                continue;
            }
            let text = read(&f)?;
            let own = crate::knife_anchors::knives_job(&text);
            let own = own.map_err(|e| format!("{}: {e}", f.display()))?;
            let on = crate::knife_anchors::knives_os(&text);
            if own == job && os.split(',').any(|o| o == on) {
                let rel = f.strip_prefix(root).unwrap_or(&f).to_string_lossy();
                out.insert(rel.replace('\\', "/"));
            }
        }
    }
    Ok(out.into_iter().map(|p| p + "\n").collect())
}

fn hours(tenths: u64) -> String {
    format!("{}.{}", tenths / 36_000, tenths % 36_000 / 3_600)
}

fn plan_cmd(words: &[String]) -> Result<(u8, String), String> {
    let keys = ["--cap-mins", "--list", "--job", "--only-os"];
    let a = args(words, &keys, &["--github"])?;
    let root = match a.rest[..] {
        [] => ".",
        [r] => r,
        _ => return Err(USAGE.into()),
    };
    let root = Path::new(root);
    let all = scripts(root, &listed(root, &a)?)?;
    let times = Times::read(&read(root.join(TABLE))?).map_err(|e| format!("{TABLE}: {e}"))?;
    let mut units = Vec::new();
    for (p, its) in &all {
        let parts = cut(p, its, &times);
        let text = read(root.join(p))?;
        let can = |u: &Unit| u.of == 1 || part_text(&text, &u.names).is_ok();
        if parts.iter().all(can) {
            units.extend(parts);
        } else {
            // written in a way no part of it reads as its own: one unit, however long
            eprintln!("KNIVES-NOT-CUT {p}");
            units.push(Unit {
                path: p.clone(),
                at: 1,
                of: 1,
                tenths: times.whole(p, its).0 + times.end(its),
                names: its.iter().map(|i| i.name.clone()).collect(),
            });
        }
    }
    let plan = groups(&units, a.number("--cap-mins")?.unwrap_or(CAP_MINS))?;
    whole(&plan, &all)?;
    let knives = all.values().flatten().filter(|i| i.cmd.is_some()).count();
    let new = all.iter().filter(|(p, i)| !times.whole(p, i).1).count();
    let longest = plan.iter().map(|g| load(g)).max().unwrap_or(0);
    let sum: u64 = plan.iter().map(|g| load(g)).sum();
    eprintln!(
        "KNIVES-GROUPS groups={} scripts={} parts={} knives={knives} not_measured={new} longest_h={} all_h={}",
        plan.len(),
        all.len(),
        units.len(),
        hours(longest),
        hours(sum)
    );
    if a.of.contains_key("--github") {
        // the matrix of the cells, `groups=["1/56","2/56",…]`, for $GITHUB_OUTPUT
        let n = plan.len();
        let cells: Vec<String> = (1..=n).map(|k| format!("\"{k}/{n}\"")).collect();
        let sum = print_of(&write_plan(&plan))?;
        let cells = cells.join(",");
        return Ok((0, format!("groups=[{cells}]\ncount={n}\nplan={sum}\n")));
    }
    Ok((0, write_plan(&plan)))
}

/// The `env=NAME=value` lines of a script's header, as run-knives.sh gives them to the script.
fn header_env(text: &str) -> Vec<(String, String)> {
    let of = |l: &str| {
        let kv = l.strip_prefix("# aib-knives: env=")?;
        let (n, v) = kv.split_whitespace().next()?.split_once('=')?;
        Some((n.to_owned(), v.to_owned()))
    };
    text.lines().take(10).filter_map(of).collect()
}

/// The zone each knife asks for: its name, and the zone on the line right above it.
fn zones(text: &str) -> BTreeMap<String, String> {
    let lines: Vec<&str> = text.lines().collect();
    let of = |i: &Item| {
        let above = line_of(&i.name)?.checked_sub(2)?;
        let zone = lines.get(above)?.strip_prefix("# knife-zone: ")?;
        Some((i.name.clone(), zone.trim().to_owned()))
    };
    items(text).iter().filter_map(of).collect()
}

/// A zone, none for the computer's own, and the names to run on it.
type Pass = (Option<String>, Vec<String>);

/// The names of a unit in the passes they are run in: first those that ask for no zone.
fn passes(names: &[String], zones: &BTreeMap<String, String>) -> Vec<Pass> {
    let mut by: BTreeMap<Option<String>, Vec<String>> = BTreeMap::new();
    for n in names {
        by.entry(zones.get(n).cloned()).or_default().push(n.clone());
    }
    by.into_iter().collect()
}

/// The computer onto a zone, or back onto its own.
fn set_zone(program: &str, zone: Option<&str>) -> Result<(), String> {
    println!("KNIVES-ZONE {}", zone.unwrap_or("back"));
    let done = std::process::Command::new(program).args(zone).status();
    let done = done.map_err(|e| format!("{program}: {e}"))?;
    match done.success() {
        true => Ok(()),
        false => Err(format!("{program} {}: {done}", zone.unwrap_or_default())),
    }
}

fn one_group<'a>(
    plan: &'a [Vec<Unit>],
    a: &Args<'_>,
) -> Result<Option<(usize, &'a [Unit])>, String> {
    let Some(n) = a.number("--group")? else {
        return Ok(None);
    };
    let n = n as usize;
    let us = plan.get(n - 1);
    let us = us.ok_or_else(|| format!("--group {n}: the plan has {}", plan.len()))?;
    Ok(Some((n, us)))
}

/// The plan and its print.
fn plan_of(a: &Args<'_>) -> Result<(Vec<Vec<Unit>>, String), String> {
    let at = a.need("--plan")?;
    let text = read(at)?;
    let plan = read_plan(&text).map_err(|e| format!("{at}: {e}"))?;
    Ok((plan, print_of(&text)?))
}

fn git(words: &[&str]) -> Result<String, String> {
    let bad = |why: String| format!("git {}: {why}", words.join(" "));
    let out = std::process::Command::new("git").args(words).output();
    let out = out.map_err(|e| bad(e.to_string()))?;
    if !out.status.success() {
        return Err(bad(String::from_utf8_lossy(&out.stderr).trim().to_owned()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// The print of a text: git's own (`git hash-object`), so a shell can take it too and no more
/// packages are needed.
fn print_of(text: &str) -> Result<String, String> {
    use std::process::{Command, Stdio};
    let bad = |e: std::io::Error| format!("git hash-object: {e}");
    let mut git = Command::new("git")
        .args(["hash-object", "--no-filters", "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(bad)?;
    if let Some(mut to) = git.stdin.take() {
        to.write_all(text.as_bytes()).map_err(bad)?;
    }
    let out = git.wait_with_output().map_err(bad)?;
    let print = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if !out.status.success() || print.is_empty() {
        return Err("git hash-object: no print".into());
    }
    Ok(print)
}

/// What the tree here is and how it is built, for the head of results and to hold them against.
fn head_here(plan: &str, group: usize) -> Result<Head, String> {
    let env = |k: &str| {
        let v = std::env::var(k).unwrap_or_default();
        v.replace(['\n', '\r'], " ")
    };
    let or = |v: String| if v.is_empty() { "-".to_owned() } else { v };
    Ok(Head {
        commit: git(&["rev-parse", "HEAD"])?,
        tree: git(&["rev-parse", "HEAD^{tree}"])?,
        pr_head: or(env("KNIFE_PR_HEAD")),
        rustflags: or(env("RUSTFLAGS")),
        image: or(format!("{} {}", env("ImageOS"), env("ImageVersion"))
            .trim()
            .to_owned()),
        plan: plan.to_owned(),
        group,
    })
}

fn run_cmd(words: &[String]) -> Result<(u8, String), String> {
    let keys = [
        "--plan",
        "--group",
        "--runner",
        "--results",
        "--stop-mins",
        "--zone-cmd",
    ];
    let a = args(words, &keys, &[])?;
    if !a.rest.is_empty() {
        return Err(USAGE.into());
    }
    let (plan, print) = plan_of(&a)?;
    let (n, us) = one_group(&plan, &a)?.ok_or(USAGE)?;
    let (runner, at) = (a.need("--runner")?, a.need("--results")?);
    let stop = a.number("--stop-mins")?.ok_or(USAGE)? * 60;
    let zone_cmd = a.of.get("--zone-cmd").copied();
    let changed = git(&["status", "--porcelain", "--untracked-files=no"])?;
    if !changed.is_empty() {
        return Err(format!("the tree is not as committed:\n{changed}"));
    }
    let head = head_here(&print, n)?;
    print!("{}", head.text());
    let bad = |e: std::io::Error| format!("{at}: {e}");
    // an older run's lines would be read as this one's
    let new = std::fs::File::options()
        .write(true)
        .create_new(true)
        .open(at);
    let mut out = new.map_err(bad)?;
    out.write_all(head.text().as_bytes()).map_err(bad)?;
    let part_at = format!("{at}.part.sh");
    let began = std::time::Instant::now();
    let mut all = Vec::new();
    for u in us {
        println!("== {} part={}/{}", u.path, u.at, u.of);
        let text = read(&u.path)?;
        let mut own = Vec::new();
        let mut ends = Vec::new();
        let (mut rc, t0) = ("not_begun".to_owned(), std::time::Instant::now());
        if began.elapsed().as_secs() < stop {
            let asked = zone_cmd.map_or(BTreeMap::new(), |_| zones(&text));
            let passes = passes(&u.names, &asked);
            let whole = u.of == 1 && passes.len() == 1;
            if !whole {
                println!("KNIVES-PART-OF {} git={}", u.path, print_of(&text)?);
            }
            for (zone, names) in passes {
                let file = if whole {
                    u.path.as_str()
                } else {
                    let part = part_text(&text, &names).map_err(|e| format!("{}: {e}", u.path))?;
                    std::fs::write(&part_at, part).map_err(|e| format!("{part_at}: {e}"))?;
                    &part_at
                };
                let mut cmd = std::process::Command::new(runner);
                cmd.args(["--in-place", "--workers", "1", file]);
                cmd.envs(header_env(&text));
                let mut some = Vec::new();
                let one = Unit { names, ..u.clone() };
                let said = match (&zone, zone_cmd) {
                    (Some(z), Some(program)) => {
                        set_zone(program, Some(z))?;
                        let did = follow(cmd, &one, &mut out, &mut some).and_then(|rc| {
                            // looked at once more on the zone they bit on
                            ends.extend(end_check(std::slice::from_ref(&one), &some)?);
                            Ok(rc)
                        });
                        set_zone(program, None)?;
                        did?
                    }
                    _ => follow(cmd, &one, &mut out, &mut some)?,
                };
                if rc == "not_begun" || rc == "0" {
                    rc = said;
                }
                own.extend(some);
            }
            let lines: String = ends.iter().map(Line::text).collect();
            out.write_all(lines.as_bytes()).map_err(bad)?;
        } else {
            for name in &u.names {
                println!("NOT-REACHED {} {name}", u.path);
                own.push(Line {
                    file: u.path.clone(),
                    name: name.clone(),
                    said: Said::NotReached,
                    tenths: 0,
                });
            }
            let lines: String = own.iter().map(Line::text).collect();
            out.write_all(lines.as_bytes()).map_err(bad)?;
        }
        println!("{}", said_line(u, &own, &rc, t0.elapsed().as_secs()));
        all.extend(own);
        all.extend(ends);
    }
    let _ = std::fs::remove_file(&part_at);
    for l in end_check(us, &all)? {
        out.write_all(l.text().as_bytes()).map_err(bad)?;
        all.push(l);
    }
    let t = Tally::of(us, &all);
    Ok((t.rc(), one(n, plan.len(), &t)))
}

/// What one command says with no knife in, for each knife of it that bit (script and knife):
/// aib-knife's own word ([`baseline`]), as before the first knife. And why, for each that is red.
fn looked_at(knives: Vec<(String, Knife)>, run: &Run) -> (Vec<Line>, Vec<String>) {
    let (mut out, mut why) = (Vec::new(), Vec::new());
    for (file, k) in knives {
        let noop = baseline(&k, run);
        let said = match noop {
            Noop::Green => Said::EndGreen,
            _ => Said::EndRed,
        };
        if said == Said::EndRed {
            why.push(format!("{file} {}: {noop:?} rc={:?}", k.name, run.rc));
        }
        out.push(Line {
            file,
            name: k.name,
            said,
            tenths: 0,
        });
    }
    (out, why)
}

/// The knives that bit and were not looked at once more yet: script and name.
fn bites(results: &[Line]) -> BTreeSet<(&str, &str)> {
    let of = |said: &[Said]| -> BTreeSet<(&str, &str)> {
        let these = results.iter().filter(|l| said.contains(&l.said));
        these.map(|l| (l.file.as_str(), l.name.as_str())).collect()
    };
    let (bit, ended) = (of(&[Said::Bit]), of(&[Said::EndGreen, Said::EndRed]));
    bit.difference(&ended).copied().collect()
}

/// A command's own limit, and the knives of it that bit, each with its script.
type Bites = (u64, Vec<(String, Knife)>);

/// Each command whose knives bit, once more on the tree as it is, and for each of those knives
/// what came of it. Not of those that were looked at already.
fn end_check(us: &[Unit], results: &[Line]) -> Result<Vec<Line>, String> {
    let bit = bites(results);
    let mut by_cmd: BTreeMap<Vec<String>, Bites> = BTreeMap::new();
    for u in us {
        for i in parse_sh(&read(&u.path)?) {
            if let ShItem::Knife(k) = i {
                if u.names.contains(&k.name) && bit.contains(&(u.path.as_str(), k.name.as_str())) {
                    let (cmd, limit) = effective_cmd(&k);
                    let of = by_cmd.entry(cmd).or_default();
                    of.0 = of.0.max(limit);
                    of.1.push((u.path.clone(), k));
                }
            }
        }
    }
    let changed = git(&["status", "--porcelain", "--untracked-files=no"])?;
    if !changed.is_empty() {
        return Err(format!("the knives left the tree changed:\n{changed}"));
    }
    println!("== once more with no knife in: {} commands", by_cmd.len());
    let mut out = Vec::new();
    for (cmd, (limit, knives)) in by_cmd {
        let t0 = std::time::Instant::now();
        let run = run_plain(Path::new("."), &cmd, limit);
        let run = run.map_err(|e| format!("{}: {e}", cmd.join(" ")))?;
        let secs = t0.elapsed().as_secs_f64();
        let (lines, why) = looked_at(knives, &run);
        for said in [Said::EndGreen, Said::EndRed] {
            let n = lines.iter().filter(|l| l.said == said).count();
            if n > 0 {
                let word = said.word();
                println!("{word} secs={secs:.1} knives={n} {}", cmd.join(" "));
            }
        }
        for l in &why {
            println!("  {l}");
        }
        if !why.is_empty() {
            for l in crate::knife_baseline::red_tail(&run) {
                println!("  {l}");
            }
        }
        out.extend(lines);
    }
    Ok(out)
}

/// Runs aib-knife on a unit, shows every line as it comes, and keeps what became of each item at
/// once, so a run that is cut leaves what it did. Its exit code.
fn follow(
    mut cmd: std::process::Command,
    u: &Unit,
    out: &mut std::fs::File,
    own: &mut Vec<Line>,
) -> Result<String, String> {
    let bad = |e: std::io::Error| format!("{}: {e}", u.path);
    let at: BTreeMap<usize, &String> = u
        .names
        .iter()
        .filter_map(|n| Some((line_of(n)?, n)))
        .collect();
    let mut child = cmd
        .stdout(std::process::Stdio::piped())
        .spawn()
        .map_err(bad)?;
    let pipe = child.stdout.take().ok_or("no output to read")?;
    let mut from = std::io::BufReader::new(pipe);
    let (mut raw, mut sum) = (Vec::new(), None);
    loop {
        raw.clear();
        if from.read_until(b'\n', &mut raw).map_err(bad)? == 0 {
            break;
        }
        let line = String::from_utf8_lossy(&raw);
        let line = line.trim_end_matches(['\n', '\r']);
        println!("{line}");
        if let Some(s) = line.strip_prefix("SUMMARY bit=") {
            sum = s.split(' ').next().and_then(|n| n.parse::<usize>().ok());
        }
        if let Some((n, said, tenths)) = printed(line) {
            // a line of no item of this unit is kept under its own number, and is red later
            let name = at.get(&n).map_or(format!("line={n}?"), |n| (*n).clone());
            let l = Line {
                file: u.path.clone(),
                name,
                said,
                tenths,
            };
            out.write_all(l.text().as_bytes()).map_err(bad)?;
            own.push(l);
        }
    }
    let rc = child.wait().map_err(bad)?.code();
    let rc = rc.map_or("stopped".to_owned(), |c| c.to_string());
    let bit = own.iter().filter(|l| l.said == Said::Bit).count();
    if sum.is_some_and(|s| s != bit) {
        return Err(format!("{}: it says {sum:?} bit, {bit} lines read", u.path));
    }
    Ok(rc)
}

/// The lines `knife-count` reads for a whole script; for a part, its share of them.
fn said_line(u: &Unit, own: &[Line], rc: &str, secs: u64) -> String {
    let [bit, total, controls] = numbers(own);
    let f = &u.path;
    if u.of == 1 {
        format!("KNIVES-SCRIPT {f}: rc={rc} secs={secs}\nKNIVES-COUNT {f}: bit={bit} total={total} controls={controls}")
    } else {
        let part = format!("part={}/{}", u.at, u.of);
        format!("KNIVES-PART {f}: {part} rc={rc} secs={secs} bit={bit} total={total} controls={controls}")
    }
}

/// Bit, knives and controls, as run-knives.sh counts them.
fn numbers(own: &[Line]) -> [usize; 3] {
    let count = |s: &[Said]| own.iter().filter(|l| s.contains(&l.said)).count();
    let controls = count(&[Said::ControlGreen, Said::ControlRed]);
    [count(&[Said::Bit]), own.len() - controls, controls]
}

/// For `knife-count`, which knows whole scripts: each script of the plan that every item of was
/// reached, its parts added up, as run-knives.sh says one.
fn whole_scripts(plan: &[Vec<Unit>], results: &[Line]) -> String {
    let mut want: BTreeMap<&str, usize> = BTreeMap::new();
    for u in plan.iter().flatten() {
        *want.entry(&u.path).or_default() += u.names.len();
    }
    let mut got: BTreeMap<String, Vec<Line>> = BTreeMap::new();
    let red: BTreeSet<(&str, &str)> = results
        .iter()
        .filter(|r| r.said == Said::EndRed)
        .map(|r| (r.file.as_str(), r.name.as_str()))
        .collect();
    let none = [Said::NotReached, Said::EndGreen, Said::EndRed];
    for r in results.iter().filter(|r| !none.contains(&r.said)) {
        let mut r = r.clone();
        // not a bite any more: the counter knows no word for it but one that did not
        if red.contains(&(r.file.as_str(), r.name.as_str())) {
            r.said = Said::NotRun;
        }
        got.entry(r.file.clone()).or_default().push(r);
    }
    let mut s = String::new();
    for (f, n) in want {
        let own = got.remove(f).unwrap_or_default();
        if own.len() != n {
            s.push_str(&format!(
                "KNIVES-SCRIPT {f}: not_run why_not=time {} of {n}\n",
                own.len()
            ));
            continue;
        }
        let [bit, total, controls] = numbers(&own);
        let red = own.iter().any(|l| l.said == Said::ControlRed);
        let rc = u8::from(bit != total || red);
        let secs = own.iter().map(|l| l.tenths).sum::<u64>() / 10;
        s.push_str(&format!("KNIVES-SCRIPT {f}: rc={rc} secs={secs}\nKNIVES-COUNT {f}: bit={bit} total={total} controls={controls}\n"));
    }
    s
}

fn one(n: usize, of: usize, t: &Tally) -> String {
    let counts = t.counts();
    let (lists, verdict) = (t.lists(), t.verdict());
    format!("{lists}KNIVES-GROUP {n}/{of} {counts}\n第 {n}/{of} 組 {verdict}\n")
}

fn report_cmd(words: &[String]) -> Result<(u8, String), String> {
    let keys = ["--plan", "--group", "--jobs", "--counts"];
    let a = args(words, &keys, &["--github"])?;
    let (plan, print) = plan_of(&a)?;
    let mut cells = Vec::new();
    for at in &a.rest {
        // a cell cut before its first knife leaves no file, and that is said below, not here
        if !Path::new(at).exists() {
            continue;
        }
        let (head, lines) = Head::read(&read(at)?).map_err(|e| format!("{at}: {e}"))?;
        let stem = Path::new(at).file_stem().unwrap_or_default();
        cells.push(Cell {
            at: stem.to_string_lossy().into_owned(),
            attempt: attempt(&stem.to_string_lossy()),
            head,
            lines,
        });
    }
    let of = head_here(&print, 0)?;
    let (results, left_out) = of_this(cells, &of);
    if let Some(at) = a.of.get("--counts") {
        std::fs::write(at, whole_scripts(&plan, &results)).map_err(|e| format!("{at}: {e}"))?;
    }
    let (rc, said, title) = match one_group(&plan, &a)? {
        Some((n, us)) => {
            let t = Tally::of(us, &results);
            (t.rc(), one(n, plan.len(), &t), t.title())
        }
        None => {
            let jobs = a.of.get("--jobs").map(read).transpose()?;
            let jobs = jobs.map(|t| jobs_or_none(&t)).transpose()?;
            let (rc, text) = round(&plan, &results, jobs.as_ref());
            (rc, text, Tally::of(&plan.concat(), &results).title())
        }
    };
    let mut text = format!(
        "檢出的提交 {}\n它的樹 {}\nPR 頭 {}\nRUSTFLAGS {}\n分法 {}\n",
        of.commit, of.tree, of.pr_head, of.rustflags, of.plan
    );
    for l in &left_out {
        text.push_str(&format!("沒算進來 {l}\n"));
    }
    text.push_str(&said);
    if a.of.contains_key("--github") && rc != 0 {
        let last = said.lines().last().unwrap_or_default();
        text.push_str(&format!("::error title={title}::{last}\n"));
    }
    Ok((rc, text))
}

/// [`jobs`], and an error when no line is one of a group: a wrong file would read as "all ended".
fn jobs_or_none(text: &str) -> Result<BTreeMap<usize, Job>, String> {
    let j = jobs(text);
    if j.is_empty() {
        return Err("--jobs: no line of a group (`<name>\\t<status>\\t<conclusion>`)".into());
    }
    Ok(j)
}

fn learn_cmd(words: &[String]) -> Result<(u8, String), String> {
    let a = args(words, &["--list", "--job", "--only-os", "--root"], &[])?;
    let root = Path::new(a.of.get("--root").copied().unwrap_or("."));
    let all = scripts(root, &listed(root, &a)?)?;
    let mut results = Vec::new();
    for at in &a.rest {
        let (_, lines) = Head::read(&read(at)?).map_err(|e| format!("{at}: {e}"))?;
        results.extend(lines);
    }
    let t = learn(&all, &results);
    if t.kind.is_empty() {
        return Err("nothing measured in the results".into());
    }
    eprintln!(
        "KNIVES-TIMES scripts={} of={} commands={} kinds={}",
        t.script.len(),
        all.len(),
        t.cmd.len(),
        t.kind.len()
    );
    Ok((0, t.write()))
}

pub fn run(words: &[String]) -> u8 {
    let done = match words {
        [c, rest @ ..] if c == "plan" => plan_cmd(rest),
        [c, rest @ ..] if c == "run" => run_cmd(rest),
        [c, rest @ ..] if c == "report" => report_cmd(rest),
        [c, rest @ ..] if c == "learn" => learn_cmd(rest),
        _ => Err(USAGE.into()),
    };
    match done {
        Ok((rc, text)) => {
            print!("{text}");
            rc
        }
        Err(e) => {
            eprintln!("knife-groups: {e}");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn knife(n: usize, cmd: &str) -> Item {
        Item {
            name: format!("k{n:03}@L{n}"),
            cmd: Some(cmd.to_owned()),
        }
    }

    fn times(text: &str) -> Times {
        Times::read(text).unwrap()
    }

    fn unit(path: &str, tenths: u64, names: &[&str]) -> Unit {
        Unit {
            path: path.to_owned(),
            at: 1,
            of: 1,
            tenths,
            names: names.iter().map(|n| (*n).to_owned()).collect(),
        }
    }

    fn line(file: &str, name: &str, said: Said) -> Line {
        Line {
            file: file.to_owned(),
            name: name.to_owned(),
            said,
            tenths: 10,
        }
    }

    /// Every bite looked at once more at the end, and green.
    fn ended(l: &[Line]) -> Vec<Line> {
        let bit = l.iter().filter(|l| l.said == Said::Bit);
        let green = |l: &Line| Line {
            said: Said::EndGreen,
            ..l.clone()
        };
        l.iter().cloned().chain(bit.map(green)).collect()
    }

    const SLOW: &str = "cargo test -p aibd --locked --lib slow::";

    #[test]
    fn items_are_in_the_order_they_are_run_and_a_control_is_first() {
        let k = |f: &str, c: &str| {
            format!("python3 -I scripts/knife.py {f} a b --expect-fail t -- {c}\n")
        };
        let text = [
            k("x.rs", "cargo test -p b"),
            k("x.rs", "cargo test -p a"),
            k("x.rs", "cargo test -p b"),
            "cargo run -q --locked -p aib-xtask -- knife-control --name X0 --file x.rs --mark m -- cargo test -p a\n".into(),
        ]
        .concat();
        let its = items(&text);
        let names: Vec<&str> = its.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["line=4", "k002@L2", "k001@L1", "k003@L3"]);
        assert_eq!(its[0].cmd, None);
        assert_eq!(its[1].cmd.as_deref(), Some("cargo test -p a"));
    }

    #[test]
    fn a_command_takes_its_own_time_else_its_kinds_and_a_new_one_costs_a_run_more() {
        let t = times(&format!("# c\n\nkind\t20\taibd\ncmd\t3000\t{SLOW}\n"));
        let other = "cargo test -p aibd --locked --lib x::";
        assert_eq!(
            t.row(&[knife(1, SLOW)]),
            20 + 6000,
            "a run without a knife first"
        );
        assert_eq!(t.row(&[knife(1, SLOW), knife(2, SLOW)]), 20 + 9000);
        assert_eq!(
            t.row(&[knife(1, other), knife(2, other)]),
            20 + 60,
            "its kind's"
        );
        let strange = "cargo test --package nobody";
        assert_eq!(t.row(&[knife(1, strange)]), 20 + 2 * UNKNOWN);
        assert_eq!(kind("node x.cjs"), "node");
        let control = Item {
            name: "line=1".into(),
            cmd: None,
        };
        assert_eq!(t.row(&[control]), 20 + CONTROL);
    }

    #[test]
    fn a_table_line_not_understood_or_twice_is_an_error_with_its_number() {
        for (text, n) in [
            ("kind\tx\taibd\n", 1),
            ("\nkind\t2\n", 2),
            ("script\t2\tmany\ta.sh\n", 1),
            ("cmd\t2\ta b\ncmd\t3\ta b\n", 2),
            ("other\t2\ta\n", 1),
        ] {
            let e = Times::read(text).unwrap_err();
            assert!(e.starts_with(&format!("line {n}: ")), "{text:?}: {e}");
        }
        let t = times("kind\t2\ta\ncmd\t9\tb c\nscript\t7\t3\ta.sh\n");
        assert_eq!(times(&t.write()), t);
    }

    #[test]
    fn a_script_not_measured_is_taken_to_need_a_third_more_and_one_that_grew_its_share() {
        let its = [
            knife(1, "cargo test -p aibd"),
            knife(2, "cargo test -p aibd"),
        ];
        let t = times("kind\t290\taibd\nscript\t600\t1\tgrew.sh\nscript\t600\t4\tshrank.sh\n");
        assert_eq!(t.whole("new.sh", &its), ((20 + 870) * 4 / 3, false));
        assert_eq!(t.whole("grew.sh", &its), (1200, true));
        assert_eq!(
            t.whole("shrank.sh", &its),
            (600, true),
            "never less than it took"
        );
    }

    #[test]
    fn a_long_script_is_cut_into_even_parts_and_a_short_one_is_not() {
        let t = times(&format!("kind\t20\taibd\ncmd\t3000\t{SLOW}\n"));
        let its: Vec<Item> = (1..=20).map(|n| knife(n, SLOW)).collect();
        let parts = cut("a.sh", &its, &t);
        assert!(parts.len() > 1);
        let names: Vec<String> = parts.iter().flat_map(|u| u.names.clone()).collect();
        let want: Vec<String> = its.iter().map(|i| i.name.clone()).collect();
        assert_eq!(names, want, "each once, in the order they are run");
        for (n, u) in parts.iter().enumerate() {
            assert_eq!((u.at, u.of), (n + 1, parts.len()));
            assert!(
                u.tenths - t.end(&its) <= PART_MINS * 600,
                "{} too long",
                u.at
            );
        }
        let (least, most) = (
            parts.iter().map(|u| u.names.len()).min().unwrap(),
            parts.iter().map(|u| u.names.len()).max().unwrap(),
        );
        assert!(most - least <= 2, "even: {least} to {most}");
        let short = cut("b.sh", &its[..3], &t);
        assert_eq!((short.len(), short[0].names.len()), (1, 3));
        let long = times(&format!("kind\t20\taibd\ncmd\t90000\t{SLOW}\n"));
        let one = cut("c.sh", &its[..2], &long);
        assert_eq!(one.len(), 2, "one knife is never cut");
    }

    #[test]
    fn as_many_groups_as_the_time_asks_for_and_no_more() {
        let us: Vec<Unit> = (0..20)
            .map(|n| unit(&format!("s{n:02}.sh"), 30 * 600, &["k001@L1"]))
            .collect();
        // ten hours of scripts: three groups of 200 minutes are too few by their starts
        let g = groups(&us, 200).unwrap();
        assert_eq!(g.len(), 4);
        assert!(g.iter().all(|g| load(g) <= 200 * 600));
        assert_eq!(g.concat().len(), 20);
        let more: Vec<Unit> = us.iter().chain(&us).cloned().collect();
        assert!(
            groups(&more, 200).unwrap().len() > 4,
            "new scripts, more groups"
        );
        assert_eq!(groups(&us, 200).unwrap(), g, "the same plan in every cell");
        let long = [unit("a.sh", 400 * 600, &["k001@L1"]), us[0].clone()];
        assert_eq!(
            groups(&long, 200).unwrap().len(),
            1 + 1,
            "a knife over the cap"
        );
        assert!(groups(&[], 200).is_err());
        let many: Vec<Unit> = (0..300)
            .map(|n| unit(&format!("s{n}.sh"), 100 * 600, &["k001@L1"]))
            .collect();
        assert!(groups(&many, 120).is_err(), "more than a matrix holds");
    }

    #[test]
    fn a_plan_that_loses_a_knife_or_has_one_twice_is_refused() {
        let all: BTreeMap<String, Vec<Item>> = [
            ("a.sh".to_owned(), vec![knife(1, "x"), knife(2, "x")]),
            ("b.sh".to_owned(), vec![knife(1, "x")]),
        ]
        .into();
        let a = |names: &[&str]| unit("a.sh", 1, names);
        let b = unit("b.sh", 1, &["k001@L1"]);
        let good = vec![vec![a(&["k002@L2"]), b.clone()], vec![a(&["k001@L1"])]];
        assert_eq!(whole(&good, &all), Ok(()));
        for (bad, why) in [
            (vec![vec![a(&["k001@L1"]), b.clone()]], "one lost"),
            (
                vec![
                    vec![a(&["k001@L1", "k002@L2"]), b.clone()],
                    vec![a(&["k002@L2"])],
                ],
                "one twice",
            ),
            (
                vec![vec![a(&["k001@L1", "k009@L9"]), b.clone()]],
                "one strange",
            ),
            (vec![vec![a(&["k001@L1", "k002@L2"])]], "a script lost"),
            (
                vec![vec![a(&["k001@L1", "k002@L2"]), b, unit("c.sh", 1, &[])]],
                "a script too many",
            ),
        ] {
            assert!(whole(&bad, &all).is_err(), "{why}");
        }
        assert_eq!(read_plan(&write_plan(&good)).unwrap(), good);
        for bad in [
            "",
            "0\ta\t1/1\t2\tk\n",
            "2\ta\t1/1\t2\tk\n",
            "1\ta\t2/1\t2\tk\n",
        ] {
            assert!(read_plan(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn no_time_and_a_hole_are_two_reds() {
        let us = [unit(
            "a.sh",
            1,
            &["line=1", "k001@L1", "k002@L2", "k003@L3"],
        )];
        let base = [
            line("a.sh", "line=1", Said::ControlGreen),
            line("a.sh", "k001@L1", Said::Bit),
            line("a.sh", "k002@L2", Said::Bit),
        ];
        let with = |more: &[Line]| Tally::of(&us, &ended(&[&base[..], more].concat()));
        let good = with(&[line("a.sh", "k003@L3", Said::Bit)]);
        assert_eq!((good.rc(), good.knives, good.ran()), (0, 3, 3));
        // cut before it, or said not reached: the same
        for t in [
            with(&[]),
            with(&[line("a.sh", "k003@L3", Said::NotReached)]),
        ] {
            assert_eq!(
                (t.rc(), t.not_reached_knives, t.title()),
                (3, 1, "時間不夠")
            );
            assert!(t.verdict().contains("沒有發現洞"), "{}", t.verdict());
            assert!(t.lists().contains("a.sh k003@L3"), "{}", t.lists());
            assert!(t.adds_up());
        }
        for said in [Said::Survived, Said::NotFallen] {
            let t = with(&[line("a.sh", "k003@L3", said)]);
            assert_eq!((t.rc(), t.missed.len(), t.title()), (1, 1, "有洞"));
            assert!(!t.verdict().contains("時間不夠"), "{}", t.verdict());
        }
        let t = with(&[line("a.sh", "k003@L3", Said::NotRun)]);
        assert_eq!((t.rc(), t.not_judged_knives, t.title()), (1, 1, "跑不成"));
        assert!(t.adds_up());
    }

    #[test]
    fn a_red_control_and_a_result_that_does_not_belong_are_never_green() {
        let us = [unit("a.sh", 1, &["line=1", "k001@L1"])];
        let bit = line("a.sh", "k001@L1", Said::Bit);
        let green = line("a.sh", "line=1", Said::ControlGreen);
        let of = |l: &[&Line]| {
            let l: Vec<Line> = l.iter().map(|l| (*l).clone()).collect();
            Tally::of(&us, &ended(&l))
        };
        assert_eq!(of(&[&bit, &green]).rc(), 0);
        let red = line("a.sh", "line=1", Said::ControlRed);
        assert_eq!(of(&[&bit, &red]).rc(), 1, "a red control");
        assert_eq!(of(&[&bit]).rc(), 3, "a control not reached");
        assert_eq!(of(&[&bit, &bit, &green]).rc(), 1, "two results for one");
        let strange = line("a.sh", "k009@L9", Said::Bit);
        assert_eq!(of(&[&bit, &green, &strange]).rc(), 1, "one not in the plan");
        assert_eq!(
            of(&[&green, &line("a.sh", "k001@L1", Said::ControlGreen)]).rc(),
            1
        );
    }

    /// Each knife is asked for the test it names, whatever the exit; only the page's own test is
    /// asked for the page's words.
    #[test]
    fn a_bite_counts_at_the_end_only_when_its_own_test_is_seen_passing() {
        let knife = |test: &str| Knife {
            name: "k001@L1".into(),
            file: "apps/web/dist/a.js".into(),
            old: "a".into(),
            new: "b".into(),
            expect_fail: test.into(),
            cmd: vec!["node".into()],
            timeout_s: 60,
        };
        let said = |out: &str, tests: &[&str]| -> (Vec<Said>, usize) {
            let run = Run {
                rc: Some(0),
                timed_out: false,
                leftovers: aib_knife::outcome::Leftovers::NoneSeen,
                output: Some(out.to_owned()),
            };
            let knives = tests.iter().map(|t| ("a.sh".to_owned(), knife(t)));
            let (lines, why) = looked_at(knives.collect(), &run);
            (lines.iter().map(|l| l.said).collect(), why.len())
        };
        let (a, page) = ("lamp::a", "the_page_is_checked_without_a_browser");
        let (green, red) = ((vec![Said::EndGreen], 0), (vec![Said::EndRed], 1));
        assert_eq!(said("test lamp::a ... ok\nlamp: all ok\n", &[a]), green);
        assert_eq!(said("test lamp::b ... ok\n", &[a]), red, "stopped_half_way");
        assert_eq!(said("", &[a]), red, "nothing_ran");
        assert_eq!(said("test lamp::a ... FAILED\n", &[a]), red, "said_failed");
        assert_eq!(said("12 項全部通過\n", &[page]), green);
        assert_eq!(said("12\n", &[page]), red, "a page that did not say it");
        let both = said("test lamp::a ... ok\n", &[a, "lamp::b"]);
        assert_eq!(
            both,
            (vec![Said::EndGreen, Said::EndRed], 1),
            "each_its_own"
        );
    }

    #[test]
    fn a_bite_counts_when_its_command_is_still_green_at_the_end() {
        let us = [unit("a.sh", 1, &["k001@L1"])];
        let bit = line("a.sh", "k001@L1", Said::Bit);
        let end = |said| Tally::of(&us, &[bit.clone(), line("a.sh", "k001@L1", said)]);
        assert_eq!((end(Said::EndGreen).rc(), end(Said::EndGreen).bit), (0, 1));
        let red = end(Said::EndRed);
        assert_eq!((red.rc(), red.bit, red.title()), (1, 0, "跑不成"));
        assert!(red.adds_up());
        let cut = Tally::of(&us, std::slice::from_ref(&bit));
        assert_eq!((cut.rc(), cut.bit, cut.title()), (3, 0, "時間不夠"));
        assert!(cut.adds_up() && cut.lists().contains("沒複查到"));
        let plan = [us.to_vec()];
        let red = [bit, line("a.sh", "k001@L1", Said::EndRed)];
        let s = whole_scripts(&plan, &red);
        assert!(
            s.contains("KNIVES-SCRIPT a.sh: rc=1 ") && s.contains("bit=0 total=1"),
            "{s}"
        );
    }

    #[test]
    fn a_group_that_waits_is_said_to_wait_and_one_that_left_nothing_to_be_broken() {
        let plan: Vec<Vec<Unit>> = (0..5)
            .map(|n| vec![unit(&format!("{n}.sh"), 1, &["k001@L1"])])
            .collect();
        let text = "crate knives (Linux, 1/5)\tcompleted\tsuccess\n\
                    crate knives (Linux, 2/5)\tqueued\t\n\
                    crate knives (Linux, 3/5)\tin_progress\t\n\
                    crate knives (Linux, 4/5)\tcompleted\tcancelled\n\
                    crate knives (Linux, 5/5)\tcompleted\tfailure\n\
                    crate knives (macOS, 2/3)\tcompleted\tsuccess\n";
        let j = jobs(text);
        assert_eq!(j.len(), 5);
        assert_eq!(
            (j[&1], j[&2], j[&4]),
            (Job::Ended, Job::Waits, Job::Cancelled)
        );
        let got = [line("0.sh", "k001@L1", Said::Bit)];
        let (rc, said) = round(&plan, &ended(&got), Some(&j));
        assert_eq!(rc, 3, "{said}");
        let of = |n: usize| said.lines().nth(n).unwrap_or("").to_owned();
        assert!(of(0).contains("綠"), "{said}");
        assert!(
            of(1).contains("排隊") && of(1).contains("不是壞了"),
            "{said}"
        );
        assert!(of(2).contains("還在跑"), "{said}");
        assert!(of(3).contains("被取消"), "{said}");
        assert!(of(4).contains("沒有交出任何結果"), "{said}");
        assert!(
            said.contains("該跑=5 跑了=1 咬住=1 沒咬=0 跑不成=0 沒跑到=4"),
            "{said}"
        );
        let all: Vec<Line> = (0..5)
            .map(|n| line(&format!("{n}.sh"), "k001@L1", Said::Bit))
            .collect();
        assert_eq!(round(&plan, &ended(&all), None).0, 0);
        let mut hole = all.clone();
        hole[2].said = Said::Survived;
        assert_eq!(
            round(&plan, &ended(&hole), Some(&j)).0,
            1,
            "a hole is said while others wait"
        );
    }

    #[test]
    fn results_of_another_commit_or_plan_are_not_counted_and_the_last_attempt_is() {
        let of = Head {
            commit: "C".into(),
            tree: "T".into(),
            pr_head: "H".into(),
            rustflags: "-D warnings".into(),
            image: "ubuntu24 1".into(),
            plan: "P".into(),
            group: 0,
        };
        let cell = |at: &str, group, said, head: &dyn Fn(&mut Head)| {
            let mut h = Head {
                group,
                ..of.clone()
            };
            head(&mut h);
            Cell {
                at: at.into(),
                attempt: attempt(at),
                head: h,
                lines: vec![line("a.sh", &format!("k{group}"), said)],
            }
        };
        let same = |_: &mut Head| {};
        let (got, out) = of_this(
            vec![
                cell("1-a2", 1, Said::Bit, &same),
                cell("1-a1", 1, Said::NotReached, &same),
                cell("2-a1", 2, Said::Bit, &same),
                cell("3-a1", 3, Said::Bit, &|h| h.commit = "D".into()),
                cell("4-a1", 4, Said::Bit, &|h| h.tree = "U".into()),
                cell("5-a1", 5, Said::Bit, &|h| h.pr_head = "I".into()),
                cell("6-a1", 6, Said::Bit, &|h| h.rustflags = "-".into()),
                cell("7-a1", 7, Said::Bit, &|h| h.plan = "Q".into()),
            ],
            &of,
        );
        let want = [("k1", Said::Bit), ("k2", Said::Bit)];
        let have: Vec<(&str, Said)> = got.iter().map(|l| (l.name.as_str(), l.said)).collect();
        assert_eq!(have, want, "group 2 passed before and is not run again");
        assert_eq!(out.len(), 5, "{out:?}");
        let other = Head {
            image: "ubuntu24 2".into(),
            ..of.clone()
        };
        assert_eq!(other.differs(&of), None, "the image is only said");
        let text = format!("{}a.sh\tk1\tBIT\t3\n", of.text());
        let (read, lines) = Head::read(&text).unwrap();
        assert_eq!((read, lines.len()), (of.clone(), 1));
        let cut = &text[..text.len() - 2];
        assert_eq!(Head::read(cut).unwrap().1.len(), 0, "cut in its last line");
        for bad in [
            "a.sh\tk1\tBIT\t3\n".to_owned(),
            of.text().replace("# tree=T\n", ""),
            format!("{}a.sh\tk1\tBITTEN\t3\n", of.text()),
        ] {
            assert!(Head::read(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn what_aib_knife_prints_is_read_and_nothing_else() {
        for (text, want) in [
            (
                "BIT k016@L42 secs=21.1 failed=[\"a\"]",
                Some((42, Said::Bit, 211)),
            ),
            (
                "SURVIVED k1@L7 secs=0.3 rc=Some(0) failed=[]",
                Some((7, Said::Survived, 3)),
            ),
            (
                "NOT-FALLEN k3@L17 secs=6.9 rc=Some(1)",
                Some((17, Said::NotFallen, 69)),
            ),
            (
                "NOT-RUN k2@L4 reason=unsafe_path(x)",
                Some((4, Said::NotRun, 0)),
            ),
            (
                "NOT-RUN line=9 reason=control rc=None",
                Some((9, Said::NotRun, 0)),
            ),
            ("CONTROL-GREEN line=5", Some((5, Said::ControlGreen, 0))),
            ("  PANIC thread 'BIT k016@L42'", None),
            ("SUMMARY bit=5 survived=0", None),
            ("BITS k016@L42 secs=1.0", None),
            ("BIT by a dog", None),
            ("NOT-REACHED a.sh k1@L2", None),
        ] {
            assert_eq!(printed(text), want, "{text}");
        }
    }

    #[test]
    fn a_part_keeps_each_line_in_its_place_and_reads_as_its_own_knives() {
        let text = "#!/usr/bin/env bash\n\
                    set -euo pipefail\n\
                    k() { python3 -I scripts/knife.py x.rs \"$1\" \"$2\" --expect-fail \"$3\" \\\n    -- cargo test -p a; }\n\
                    # one\n\
                    k 'one' \\\n  'two' t1\n\
                    k 'three' 'four' t2\n\
                    k 'five' 'six' t3\n";
        let its = items(text);
        assert_eq!(its.len(), 3);
        let name = |n: usize| its[n].name.clone();
        let a = part_text(text, &[name(0)]).unwrap();
        let b = part_text(text, &[name(1), name(2)]).unwrap();
        assert_eq!(a.lines().count(), text.lines().count());
        let at = |t: &str| {
            items(t)
                .iter()
                .filter_map(|i| line_of(&i.name))
                .collect::<Vec<_>>()
        };
        assert_eq!((at(&a), at(&b)), (vec![6], vec![8, 9]));
        assert!(a.contains("'two' t1") && !a.contains("three"), "{a}");
        assert!(!b.contains("'two' t1") && b.contains("# one"), "{b}");
        // what still reads as another part's knife, or lost one of its own, is no part
        let (all, one) = (parse_sh(text), name(0));
        let keep: BTreeSet<&str> = [one.as_str()].into();
        assert_eq!(reads_as(&a, &all, &keep), Ok(()));
        for no in [text, &b, "", &a.replace("two", "2")] {
            assert!(reads_as(no, &all, &keep).is_err(), "{no}");
        }
    }

    #[test]
    fn a_knife_that_asks_for_a_zone_is_run_after_the_others_and_looked_at_there() {
        let k = |t: &str| {
            format!("python3 -I scripts/knife.py x.rs {t} b --expect-fail t -- cargo test -p a\n")
        };
        let text = [
            "# knife-zone: Asia/Taipei\n".to_owned(),
            k("one"),
            k("two"),
            "# knife-zone: Asia/Taipei\n# not right above\n".into(),
            k("three"),
            "# knife-zone: America/New_York\n".into(),
            k("four"),
            "# CK1 x\n# knife-zone: Asia/Taipei\n".into(),
            k("five"),
        ]
        .concat();
        let names: Vec<String> = items(&text).into_iter().map(|i| i.name).collect();
        assert_eq!(names.len(), 5);
        let z = zones(&text);
        let zone = |n: usize| z.get(&names[n]).map(String::as_str);
        assert_eq!(
            (zone(0), zone(1), zone(2)),
            (Some("Asia/Taipei"), None, None)
        );
        let got = passes(&names, &z);
        let at = |n: &[usize]| n.iter().map(|n| names[*n].clone()).collect::<Vec<_>>();
        let want = vec![
            (None, at(&[1, 2])),
            (Some("America/New_York".to_owned()), at(&[3])),
            (Some("Asia/Taipei".to_owned()), at(&[0, 4])),
        ];
        assert_eq!(got, want);
        let own = passes(&names, &BTreeMap::new());
        assert_eq!(own, vec![(None, names.clone())], "no program, one pass");
        // looked at once more there, and not again on the computer's own zone at the end
        let bit = |n: &str| line("a.sh", n, Said::Bit);
        let all = [bit("k1"), bit("k2"), line("a.sh", "k1", Said::EndGreen)];
        assert_eq!(
            bites(&all).into_iter().collect::<Vec<_>>(),
            [("a.sh", "k2")]
        );
    }

    #[test]
    fn parts_are_added_up_for_the_counter_and_a_script_half_done_is_not_said_to_have_run() {
        let part = |at, names: &[&str]| Unit {
            at,
            of: 2,
            ..unit("a.sh", 1, names)
        };
        let plan = [
            vec![
                part(1, &["line=1", "k001@L2"]),
                unit("b.sh", 1, &["k001@L1"]),
            ],
            vec![part(2, &["k002@L3"])],
        ];
        let all = [
            line("a.sh", "line=1", Said::ControlGreen),
            line("a.sh", "k001@L2", Said::Bit),
            line("a.sh", "k002@L3", Said::Bit),
            line("b.sh", "k001@L1", Said::Survived),
        ];
        let s = whole_scripts(&plan, &all);
        assert!(s.contains("KNIVES-SCRIPT a.sh: rc=0 "), "{s}");
        assert!(
            s.contains("KNIVES-COUNT a.sh: bit=2 total=2 controls=1\n"),
            "{s}"
        );
        assert!(s.contains("KNIVES-SCRIPT b.sh: rc=1 "), "{s}");
        let s = whole_scripts(&plan, &all[..2]);
        assert!(
            s.contains("KNIVES-SCRIPT a.sh: not_run why_not=time 2 of 3\n"),
            "{s}"
        );
        assert!(!s.contains("KNIVES-COUNT a.sh"), "{s}");
    }

    #[test]
    fn the_table_is_the_median_and_a_script_half_measured_is_not_in_it() {
        let quick = "cargo test -p aibd --locked --lib quick::";
        let odd = "cargo test -p aibd --locked --lib odd::";
        let all: BTreeMap<String, Vec<Item>> = [
            (
                "a.sh".to_owned(),
                vec![knife(1, quick), knife(2, SLOW), knife(3, SLOW)],
            ),
            ("b.sh".to_owned(), vec![knife(1, quick), knife(2, odd)]),
            ("c.sh".to_owned(), vec![knife(1, quick)]),
        ]
        .into();
        let r = |f: &str, n: usize, tenths| Line {
            tenths,
            ..line(f, &format!("k{n:03}@L{n}"), Said::Bit)
        };
        let not = Line {
            said: Said::NotReached,
            ..r("b.sh", 2, 5)
        };
        let t = learn(
            &all,
            &[
                r("a.sh", 1, 100),
                r("a.sh", 1, 104),
                r("a.sh", 1, 900),
                r("a.sh", 2, 3000),
                r("a.sh", 3, 3100),
                not,
            ],
        );
        assert_eq!(t.kind["aibd"], 104, "the lower median of its commands");
        assert_eq!(
            t.cmd.keys().collect::<Vec<_>>(),
            [SLOW],
            "the usual one needs no line"
        );
        assert_eq!(t.script["a.sh"], (3, 20 + 104 * 2 + 3000 + 3000 + 3100));
        assert_eq!(
            t.script["c.sh"].0, 1,
            "its command was measured in another script"
        );
        assert!(
            !t.script.contains_key("b.sh"),
            "a knife nobody has measured"
        );
    }

    /// The table in the tree is read, and every script the Linux cells run has its place.
    #[test]
    fn the_scripts_of_this_tree_are_planned_whole_and_no_group_is_over_the_cap() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let t = Times::read(&read(root.join(TABLE)).unwrap()).unwrap();
        let words = ["--job", "rust", "--only-os", "unix,any"].map(str::to_owned);
        let a = args(&words, &["--job", "--only-os"], &[]).unwrap();
        let all = scripts(root, &listed(root, &a).unwrap()).unwrap();
        assert!(all.len() > 500, "{} scripts", all.len());
        let us: Vec<Unit> = all.iter().flat_map(|(p, i)| cut(p, i, &t)).collect();
        for u in us.iter().filter(|u| u.of > 1) {
            let text = read(root.join(&u.path)).unwrap();
            let part = part_text(&text, &u.names);
            assert!(part.is_ok(), "{} {}/{}", u.path, u.at, u.of);
        }
        let plan = groups(&us, CAP_MINS).unwrap();
        assert_eq!(whole(&plan, &all), Ok(()));
        assert!(plan.iter().all(|g| load(g) <= CAP_MINS * 600));
    }
}
