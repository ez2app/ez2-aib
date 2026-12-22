//! `aib-timesave`: the base of the time-saving plugins from the command line.
//!
//! ```text
//! aib-timesave detect [--root DIR]          what the project is and how it is checked (only reads)
//! aib-timesave check  [--root DIR] [--confirm SUM]   run the project's own checks
//! aib-timesave knives [--root REPO] (--from-commit SHA | --from-worktree) [--workers N] FILE…
//! aib-timesave show   [--root DIR]          the last round, every item with its state
//! aib-timesave pack --bins DIR --out DIR [NAME…]     the plugins as folders to install
//! ```
//! For all: `--json` (one object a line), `--lang en|zh-TW|ja|ko`. For a run: `--stop-at-red`,
//! `--continue` (go on with a round that broke off, when nothing at all changed), `--release`
//! (② and ③ are not asked), `--timeout SECONDS`.
//!
//! Exit: 0 every one passed; 1 something red; 2 a bad call, or nothing to check; 3 not run (the
//! commands were not confirmed, another round is running, or the record could not be written);
//! 4 nothing red, and something did not run or is not sure.

use aib_timesave::ask::{program, Area, Heard, HOSTS};
use aib_timesave::detect::{detect, items, settings, sum, untested, Seen};
use aib_timesave::engines::{Commands, Knives};
use aib_timesave::item::{Item, State, What};
use aib_timesave::ledger::{history, now_ms, running, Past, BUSY};
use aib_timesave::round::{
    changed, commit, no_password, output_file, run, Engine, Event, Here, Opts, Row, Summary,
};
use aib_timesave::words::{say, say_with, Lang};
use aib_timesave::{aib_home, pack, project_dir, tree};
use aib_timesave_api::{Host, Need};
use serde_json::json;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

const USAGE: &str = "usage:
  aib-timesave detect [--root DIR]
  aib-timesave check  [--root DIR] [--confirm SUM]
  aib-timesave knives [--root REPO] (--from-commit SHA | --from-worktree) [--workers N] FILE...
  aib-timesave show   [--root DIR]
  aib-timesave pack --bins DIR --out DIR [NAME...]
knives runs the commands written in the knife files, with no question first: use your own files.
all: [--json] [--lang en|zh-TW|ja|ko]
a run: [--stop-at-red] [--continue] [--release] [--timeout SECONDS]";

#[derive(Default)]
struct Args {
    root: Option<PathBuf>,
    confirm: Option<String>,
    commit: Option<String>,
    worktree: bool,
    workers: Option<usize>,
    bins: Option<PathBuf>,
    out: Option<PathBuf>,
    json: bool,
    lang: Option<String>,
    timeout: Option<u64>,
    opts: Opts,
    rest: Vec<String>,
}

fn args(words: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut it = words.iter();
    while let Some(w) = it.next() {
        let mut value = || it.next().cloned().ok_or(format!("{w} wants a value"));
        match w.as_str() {
            "--root" => a.root = Some(value()?.into()),
            "--confirm" => a.confirm = Some(value()?),
            "--from-commit" => a.commit = Some(value()?),
            "--from-worktree" => a.worktree = true,
            "--workers" => {
                a.workers = Some(
                    value()?
                        .parse()
                        .ok()
                        .filter(|n| *n > 0)
                        .ok_or("--workers")?,
                )
            }
            "--bins" => a.bins = Some(value()?.into()),
            "--out" => a.out = Some(value()?.into()),
            "--json" => a.json = true,
            "--lang" => {
                let l = value()?;
                let two = l.get(..2).unwrap_or("").to_ascii_lowercase();
                if !["en", "zh", "ja", "ko"].contains(&two.as_str()) {
                    return Err(format!("--lang en, zh-TW, ja or ko, not {l}"));
                }
                a.lang = Some(l);
            }
            "--timeout" => {
                a.timeout = Some(
                    value()?
                        .parse()
                        .ok()
                        .filter(|n| *n > 0)
                        .ok_or("--timeout")?,
                )
            }
            "--stop-at-red" => a.opts.stop_at_red = true,
            "--continue" => a.opts.go_on = true,
            "--release" => a.opts.release = true,
            w if w.starts_with('-') => return Err(format!("unknown {w}")),
            w => a.rest.push(w.to_owned()),
        }
    }
    Ok(a)
}

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    if words.iter().any(|w| w == "--help" || w == "-h") {
        line(USAGE);
        return ExitCode::SUCCESS;
    }
    let Some((verb, rest)) = words.split_first() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let done = args(rest).and_then(|a| match verb.as_str() {
        "detect" | "check" | "show" | "pack" if a.workers.is_some() => {
            Err("--workers goes with knives".into())
        }
        // only these take names
        "detect" | "check" | "show" if !a.rest.is_empty() => {
            Err(say_with(lang(&a), "what-is", &[&clean(&a.rest[0])]))
        }
        "detect" => cmd_detect(&a),
        "check" => cmd_check(&a),
        "knives" => cmd_knives(&a),
        "show" => cmd_show(&a),
        "pack" => cmd_pack(&a),
        _ => Err(USAGE.to_owned()),
    });
    match done {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("aib-timesave: {e}");
            ExitCode::from(2)
        }
    }
}

fn lang(a: &Args) -> Lang {
    let set = |k| std::env::var(k).ok().filter(|v| !v.is_empty());
    let tag = a
        .lang
        .clone()
        .or_else(|| set("LC_ALL"))
        .or_else(|| set("LC_MESSAGES"))
        .or_else(|| set("LANG"));
    Lang::of(&tag.unwrap_or_default())
}

fn root(a: &Args) -> Result<PathBuf, String> {
    let r = match &a.root {
        Some(r) => r.clone(),
        None => std::env::current_dir().map_err(|e| e.to_string())?,
    };
    if !r.is_dir() {
        let r = r.display().to_string();
        return Err(say_with(lang(a), "not-a-folder", &[&clean(&r)]));
    }
    // programs start in folders below it: a way that begins here would not be found from there
    std::path::absolute(&r).map_err(|e| format!("{}: {e}", r.display()))
}

/// Text of the project's own, fit for a line on a screen.
fn clean(s: &str) -> String {
    aib_ledger::events::clean_text(s)
}

/// What is agreed to: never cut, and a mark that would hide a part of it is shown as what it is.
/// A line break counts for the shell, so it is seen here too.
fn whole(s: &str) -> String {
    s.chars()
        .map(|c| match clean(&c.to_string()) {
            t if t.is_empty() => c.escape_default().to_string(),
            // a line break of another kind, and letters that show nothing
            _ if "\u{2028}\u{2029}\u{3164}\u{115f}\u{1160}\u{ffa0}\u{2800}".contains(c) => {
                c.escape_unicode().to_string()
            }
            t => t,
        })
        .collect()
}

/// A folder's name as one word of a line to paste: nothing in it is a command.
fn quoted(p: &Path) -> String {
    let p = p.display().to_string();
    if !cfg!(windows) {
        return format!("'{}'", p.replace('\'', r"'\''"));
    }
    // cmd knows only the double ones, where PowerShell looks for `$` and `` ` ``
    if p.contains(['$', '`']) {
        format!("'{}'", p.replace('\'', "''"))
    } else {
        format!("\"{p}\"")
    }
}

/// Never fails: a reader that has gone away ends the showing, not the run.
fn line(s: &str) {
    let mut o = std::io::stdout().lock();
    let _ = writeln!(o, "{s}");
    let _ = o.flush();
}

fn cmd_detect(a: &Args) -> Result<u8, String> {
    let root = root(a)?;
    let seen = detect(&root);
    show_seen(a, &seen);
    if a.json {
        let s = sum(&root, &seen);
        let o = json!({"v": 1, "kind": "sum", "sum": s, "found": seen.found.len()});
        line(&o.to_string());
    }
    Ok(if seen.found.is_empty() { 2 } else { 0 })
}

fn show_seen(a: &Args, seen: &Seen) {
    let l = lang(a);
    if a.json {
        for f in &seen.found {
            let checks: Vec<_> = f
                .checks
                .iter()
                .map(|c| {
                    json!({
                        "job": c.job.word(), "argv": c.argv,
                        "script": c.script.as_deref().map(no_password),
                        "around": c.around.iter().map(|x| no_password(x)).collect::<Vec<_>>(),
                    })
                })
                .collect();
            let o = json!({
                "others": f.others,
                "v": 1, "kind": "found", "dir": f.dir, "is": f.kind.word(), "marks": f.marks,
                "known": f.known(), "checks": checks,
                "lacks": f.lacks.iter().map(|l| l.word()).collect::<Vec<_>>(),
                "tips": f.tips.iter().map(|t| t.word()).collect::<Vec<_>>(),
                "preview": f.preview,
            });
            line(&o.to_string());
        }
        if seen.cut || seen.found.is_empty() {
            let word = if seen.cut {
                "not-all-seen"
            } else {
                "nothing-known"
            };
            line(&json!({"v": 1, "kind": "note", "note": word}).to_string());
        }
        line(&not_run_json(seen).to_string());
        return;
    }
    if seen.found.is_empty() {
        line(say(l, "nothing-known"));
    }
    for f in &seen.found {
        let dir = if f.dir.is_empty() {
            String::new()
        } else {
            format!("  {}/", whole(&f.dir))
        };
        let marks = whole(&f.marks.join(", "));
        line(&format!("{}{dir}  ({marks})", whole(&f.name())));
        for c in &f.checks {
            let behind = c.script.as_ref();
            let behind = behind.map_or(String::new(), |s| {
                format!("   → {}", whole(&no_password(s)))
            });
            let argv = whole(&c.argv.join(" "));
            line(&format!("  {}: {argv}{behind}", say(l, c.job.word())));
            for x in &c.around {
                line(&format!("      + {}", whole(&no_password(x))));
            }
        }
        if let Some(p) = &f.preview {
            line(&format!("  {}: {}", say(l, "preview"), whole(p)));
        }
        for x in &f.lacks {
            line(&format!("  ! {}", say(l, x.word())));
        }
        if !f.tips.is_empty() {
            line(&format!("  {}:", say(l, "tips")));
            for t in &f.tips {
                line(&format!("    - {}", say(l, t.word())));
            }
        }
    }
    if seen.cut {
        line(&format!("! {}", say(l, "not-all-seen")));
    }
    show_not_run(seen, l);
}

/// The same as [`show_not_run`], for programs.
fn not_run_json(seen: &Seen) -> serde_json::Value {
    let all = seen.found.iter().filter(|f| !f.others.is_empty());
    let others: Vec<_> = all
        .map(|f| json!({"dir": f.dir, "names": f.others}))
        .collect();
    json!({
        "v": 1, "kind": "not-run-here", "others": others, "untested": untested(seen),
        "passed_over": seen.over,
    })
}

/// Checks the project has and nobody runs here, parts without tests, and folders nobody looked
/// into.
fn show_not_run(seen: &Seen, l: Lang) {
    let others: Vec<String> = seen
        .found
        .iter()
        .flat_map(|f| f.others.iter().map(move |o| (f, o)))
        .map(|(f, o)| match f.dir.as_str() {
            "" => whole(o),
            dir => whole(&format!("{dir}: {o}")),
        })
        .collect();
    if !others.is_empty() {
        line(&format!(
            "{}: {}",
            say(l, "not-run-here"),
            others.join(", ")
        ));
    }
    for (word, dirs) in [("untested", &untested(seen)), ("over", &seen.over)] {
        if !dirs.is_empty() {
            let some: Vec<String> = dirs.iter().take(5).map(|o| whole(o)).collect();
            let more = if dirs.len() > 5 { ", …" } else { "" };
            line(&format!("{}: {}{more}", say(l, word), some.join(", ")));
        }
    }
}

fn cmd_check(a: &Args) -> Result<u8, String> {
    let root = root(a)?;
    let l = lang(a);
    let seen = detect(&root);
    let items = items(&seen);
    // nothing to start: what is there and what is missing is all there is to say
    if items.iter().all(|i| matches!(i.what, What::Cannot { .. })) {
        show_seen(a, &seen);
        if a.json {
            line(&json!({"v": 1, "kind": "nothing-to-check"}).to_string());
        }
        return Ok(2);
    }
    let home = aib_home().ok_or("no home folder is known")?;
    let dir = project_dir(&home, &root).map_err(|e| e.to_string())?;
    // what runs is the project's own words: looked at by a person once, and again when changed.
    // It stops a slip, not a program of the same user (DEV-RULES R24)
    let now = sum(&root, &seen);
    let kept = dir.join("confirmed");
    let known = std::fs::read_to_string(&kept).is_ok_and(|t| t.trim() == now);
    let yes = |c: &str| c.len() >= 12 && now.starts_with(c);
    if a.confirm.as_deref().is_some_and(yes) {
        aib_ledger::ensure_dir(&dir)?;
        std::fs::write(&kept, &now).map_err(|e| format!("{}: {e}", kept.display()))?;
    } else if !known {
        show_seen(a, &seen);
        if a.json {
            line(&json!({"v": 1, "kind": "confirm", "sum": &now[..12]}).to_string());
        } else {
            line("");
            line(say(l, "confirm-first"));
            // as it can be typed again, whatever is in the folder's name
            line(&format!(
                "  aib-timesave check --root {} --confirm {}",
                quoted(&root),
                &now[..12]
            ));
        }
        return Ok(3);
    }
    let engine = Commands {
        root: root.clone(),
        limit: Duration::from_secs(a.timeout.unwrap_or(1800)),
        agreed: {
            let (root, now) = (root.clone(), now.clone());
            let then = settings(&root, &seen);
            Box::new(move || {
                let seen = detect(&root);
                if sum(&root, &seen) == now {
                    return Ok(());
                }
                let is = settings(&root, &seen);
                let mut names: Vec<&String> = then.keys().chain(is.keys()).collect();
                names.retain(|n| then.get(*n) != is.get(*n));
                names.sort();
                names.dedup();
                let names: Vec<&str> = names.into_iter().map(String::as_str).collect();
                Err(names.join(", "))
            })
        },
    };
    // before the summary: that one stays the last line for programs
    if a.json {
        line(&not_run_json(&seen).to_string());
    }
    let code = go(a, &root, &home, &dir, items, &engine, None)?;
    if !a.json && code != 3 {
        show_not_run(&seen, l);
        // broken off: how to go on is not to be looked up
        let open = history(&dir, now_ms()).newest.is_some_and(|r| !r.closed);
        if open {
            let root = quoted(&root);
            line(&format!(
                "{}: aib-timesave check --root {root} --continue",
                say(l, "go-on")
            ));
        }
    }
    Ok(code)
}

fn cmd_knives(a: &Args) -> Result<u8, String> {
    use aib_knife::read_sh::{parse_sh, ShItem};
    use aib_knife::runner::Source;
    let root = root(a)?;
    let source = match (&a.commit, a.worktree) {
        // by its whole name: `HEAD` may be another one the next time
        (Some(c), false) => {
            Source::Commit(commit(&root, c).ok_or(format!("git does not know the commit {c}"))?)
        }
        (None, true) => Source::Worktree,
        _ => return Err("one of --from-commit SHA, --from-worktree".into()),
    };
    if a.rest.is_empty() {
        return Err("no knife file".into());
    }
    let (mut items, mut knives) = (Vec::new(), Vec::new());
    for f in &a.rest {
        let text = std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?;
        if f.ends_with(".json") {
            let spec = aib_knife::spec::parse(&text).map_err(|e| format!("{f}: {e}"))?;
            knives.extend(spec.knives.into_iter().map(Item::knife));
            continue;
        }
        let file = Path::new(f).file_name().unwrap_or_default();
        let file = file.to_string_lossy().into_owned();
        let mut no = |line: usize, text: String, why: &'static str| {
            items.push(Item::cannot(format!("{f}:{line}"), why, text));
        };
        for i in parse_sh(&text) {
            match i {
                ShItem::Knife(k) => {
                    let mut i = Item::knife(k);
                    // its place alone says nothing where several files are run
                    i.label = format!("{file} {}", i.label);
                    knives.push(i);
                }
                ShItem::Unparseable { line, raw, why } => {
                    no(line, format!("{raw}\n{why}"), "knife-unread")
                }
                // not a knife, and this command does not run it: it stays in the total
                ShItem::NonKnifeAction { line, raw } => no(line, raw, "no-knife"),
                ShItem::Control { line, cmd } => no(line, cmd.join(" "), "a-control"),
                ShItem::EndsHere { .. } => {}
            }
        }
    }
    items.extend(knives);
    if items.is_empty() {
        return Err("no knife in these files for this system".into());
    }
    let home = aib_home().ok_or("no home folder is known")?;
    let dir = project_dir(&home, &root).map_err(|e| e.to_string())?;
    let dir = dir.join("knives");
    let engine = Knives {
        repo: root.clone(),
        source,
        workers: a.workers.unwrap_or(1),
    };
    let of = match &engine.source {
        Source::Commit(c) => Some(c.clone()),
        _ => None,
    };
    go(a, &root, &home, &dir, items, &engine, of.as_deref())
}

fn go(
    a: &Args,
    root: &Path,
    home: &Path,
    dir: &Path,
    items: Vec<Item>,
    engine: &dyn Engine,
    commit: Option<&str>,
) -> Result<u8, String> {
    // asked to stop: what runs is ended and what it changed is put back, then we end
    aib_sys::stop::catch().map_err(|e| format!("a stop could not be listened for: {e}"))?;
    let l = lang(a);
    let programs: std::collections::BTreeSet<PathBuf> = items
        .iter()
        .flat_map(|i| &i.ask.needs)
        .filter_map(|n| match n {
            Need::Program { name } => program(name, root),
            _ => None,
        })
        .collect();
    let programs: Vec<PathBuf> = programs.into_iter().collect();
    // a commit's knives are of the commit, not of the folder: what is in the folder says nothing
    let here = Here {
        tree: match commit {
            Some(c) => Some(tree::hash_parts([b"commit".as_slice(), c.as_bytes()])),
            None => tree::hash(root),
        },
        env: Some(tree::env_hash(std::env::vars_os(), &programs)),
        changed: changed(root),
        of_commit: commit.is_some(),
    };
    let opts = Opts {
        hosts: vec![Host {
            name: "here".into(),
            slots: 1,
        }],
        ..a.opts.clone()
    };
    let knives = items.iter().any(|i| matches!(i.what, What::Knife(_)));
    let mut screen = Screen {
        json: a.json,
        lang: l,
        total: items.len(),
        listed: 0,
        plan: BTreeMap::new(),
    };
    let mut show = move |e: &Event<'_>| screen.show(e);
    let mut area = Area::read(home);
    let s = match run(root, dir, items, &here, &mut area, engine, &opts, &mut show) {
        Ok(s) => s,
        Err(e) => {
            let e = if e == BUSY { say(l, "running-now") } else { &e };
            eprintln!("aib-timesave: {e}");
            return Ok(3);
        }
    };
    if a.json {
        line(&s.json().to_string());
    } else {
        show_summary(&s, knives, l);
    }
    Ok(s.exit())
}

/// What is said while it runs: first the list with what is known of each before it starts, then
/// each change.
struct Screen {
    json: bool,
    lang: Lang,
    total: usize,
    listed: usize,
    /// A long list by reason: how many have it.
    plan: BTreeMap<String, usize>,
}

/// A list up to this long is said one by one.
const ONE_BY_ONE: usize = 60;

impl Screen {
    fn show(&mut self, e: &Event<'_>) {
        if self.json {
            line(&event_json(e).to_string());
            return;
        }
        if self.listed == self.total {
            line(&event_line(e, self.total, self.lang));
            return;
        }
        // every item comes once before anything runs
        self.listed += 1;
        let text = before(e, self.lang);
        if self.total <= ONE_BY_ONE {
            line(&format!("  · {}  ({text})", clean(&e.item.label)));
        } else {
            *self.plan.entry(text).or_default() += 1;
        }
        if self.listed == self.total {
            for (text, n) in &self.plan {
                line(&format!("  · {n}  ({text})"));
            }
            line("");
        }
    }
}

/// What is known of an item before it runs: why it does, and what the plugins said of it.
fn before(e: &Event<'_>, l: Lang) -> String {
    if let What::Cannot { why, .. } = &e.item.what {
        return say(l, why).to_owned();
    }
    let r = e.row;
    let mut s = say(l, r.why.as_deref().unwrap_or("wait")).to_owned();
    if r.same {
        s.push_str(&format!("; {}", say(l, "would-same")));
    }
    if let Some(m) = missing(r, l) {
        s.push_str(&format!("; {m}"));
    }
    s
}

/// What ② says is missing for it.
fn missing(r: &Row, l: Lang) -> Option<String> {
    let (kind, what) = r.cannot.as_deref()?.split_once(' ')?;
    let what = say_with(l, &format!("need-{kind}"), &[&clean(what)]);
    Some(format!("{}: {what}", say(l, "would-not-run")))
}

fn event_json(e: &Event<'_>) -> serde_json::Value {
    let r = e.row;
    let mut o = json!({
        "v": 1, "kind": "state", "id": e.item.id(), "label": clean(&e.item.label),
        "state": r.state.word(), "counts": e.counts,
    });
    let file = e.item.ask.files.first();
    let mut put = |k: &str, v: serde_json::Value| {
        if !v.is_null() {
            o[k] = v;
        }
    };
    put("file", json!(file));
    put("why", json!(r.why));
    put("seconds", json!(r.secs));
    put("would_not_run", json!(r.cannot));
    put("host", json!(r.host));
    if r.same {
        put("would_same", json!(true));
    }
    if r.left_out > 0 {
        put("left_out", json!(r.left_out));
    }
    if !r.last_lines.is_empty() {
        put("last_lines", json!(r.last_lines));
    }
    if !r.spots.is_empty() || !r.failed.is_empty() {
        let spots: Vec<_> = r
            .spots
            .iter()
            .map(|s| json!({"file": s.file, "line": s.line}))
            .collect();
        put("spots", json!(spots));
        put("failed", json!(r.failed));
    }
    o
}

fn state_word(knife: bool, s: State) -> String {
    match (knife, s) {
        (true, State::Bit | State::Miss) => format!("knife-{}", s.word()),
        _ => s.word().to_owned(),
    }
}

/// One change: how far, what it is now, which one, and for a red one why and where.
fn event_line(e: &Event<'_>, total: usize, l: Lang) -> String {
    let done: usize = e.counts[1] + e.counts[4..].iter().sum::<usize>();
    let r = e.row;
    let word = state_word(matches!(e.item.what, What::Knife(_)), r.state);
    let mut s = format!(
        "[{done}/{total}] {}  {}",
        say(l, &word),
        clean(&e.item.label)
    );
    if let Some(t) = r.secs {
        s.push_str(&format!("  {t:.1}s"));
    }
    if r.left_out > 0 {
        let n = r.left_out.to_string();
        s.push_str(&format!("  ({})", say_with(l, "left-out", &[&n])));
    }
    if r.state.ended() {
        s.push_str(&detail(r.why.as_deref(), &r.failed, &r.spots, l));
        for t in &r.last_lines {
            s.push_str(&format!("\n      > {t}"));
        }
        // it was said to be missing, and it went wrong: the first thing to look at
        if let Some(m) = missing(r, l).filter(|_| r.state.red()) {
            s.push_str(&format!("\n      {m}"));
        }
    }
    if let (State::Wrong | State::Miss, What::Knife(k)) = (r.state, &e.item.what) {
        // what it changes, on one line
        let one = |t: &str| {
            let t = clean(&t.split_whitespace().collect::<Vec<_>>().join(" "));
            let cut: String = t.chars().take(80).collect();
            if cut.len() < t.len() {
                format!("{cut}…")
            } else {
                t
            }
        };
        s.push_str(&format!("\n      {} → {}", one(&k.old), one(&k.new)));
        s.push_str(&format!(
            "\n      {}: {}",
            say(l, "expected"),
            clean(&k.expect_fail)
        ));
    }
    s
}

fn detail(
    why: Option<&str>,
    failed: &[String],
    spots: &[aib_timesave::wrong::Spot],
    l: Lang,
) -> String {
    let mut s = String::new();
    if let Some(w) = why {
        s.push_str(&format!("\n      {}", say(l, w)));
    }
    if !failed.is_empty() {
        s.push_str(&format!("\n      {}", failed.join(", ")));
    }
    for p in spots {
        s.push_str(&format!("\n      {}:{}", clean(&p.file), p.line));
    }
    s
}

fn show_summary(s: &Summary, knives: bool, l: Lang) {
    line("");
    let count = |x: State| format!("{} {}", say(l, &state_word(knives, x)), s.count(x));
    let states = [
        State::Bit,
        State::Miss,
        State::Wrong,
        State::NoRun,
        State::Unsure,
        State::Wait,
    ];
    let states: Vec<String> = states
        .into_iter()
        // one that only a knife can have
        .filter(|x| knives || *x != State::Wrong)
        .map(count)
        .collect();
    line(&format!(
        "{} {}: {}",
        say(l, "total"),
        s.total,
        states.join(", ")
    ));
    let stopped = s.failed.is_some() && aib_sys::stop::asked();
    if stopped {
        line(say(l, "stopped"));
        line(say(l, "go-on-knives"));
    } else if let Some(e) = &s.failed {
        line(&format!("{}: {}", say(l, "engine-failed"), clean(e)));
    }
    if let Some(n) = s.stopped_at {
        let (n, all) = (n.to_string(), s.total.to_string());
        line(&say_with(l, "stopped-at", &[&n, &all]));
    }
    let (wait, no) = (s.count(State::Wait), s.count(State::NoRun));
    if wait > 0 {
        line(&say_with(l, "not-all-ran", &[&wait.to_string()]));
    }
    if no > 0 {
        line(&say_with(l, "some-not-run", &[&no.to_string()]));
    }
    let red = s.count(State::Miss) + s.count(State::Wrong);
    if red > 0 {
        line(&say_with(l, "some-failed", &[&red.to_string()]));
    }
    let unsure = s.count(State::Unsure);
    if unsure > 0 {
        let passed = s.count(State::Bit).to_string();
        line(&say_with(l, "confirmed", &[&passed, &unsure.to_string()]));
    } else if s.exit() == 0 {
        line(say(l, "all-passed"));
    } else if wait + no + red == 0 && s.failed.is_none() {
        line(say(l, "all-ran"));
    }
    if let Some(w) = s.not_gone_on {
        let mut t = format!("{} ({})", say(l, "not-gone-on"), say(l, w));
        if w == "file-changed" {
            t.push_str(&format!("; {}", say(l, "again-from-start")));
        }
        line(&t);
    }
    if !s.moved.is_empty() {
        let some: Vec<String> = s.moved.iter().take(3).map(|f| clean(f)).collect();
        let more = if s.moved.len() > 3 { ", …" } else { "" };
        line(&format!("{}: {}{more}", say(l, "moved"), some.join(", ")));
    }
    if s.unwatched {
        line(say(l, "unwatched"));
    }
    line(say(l, "not-release"));
    let none = s.heard.iter().all(|(_, h)| *h == Heard::NotInstalled);
    if none {
        line(say(l, "none-installed"));
    }
    for (name, h) in s.heard.iter().filter(|_| !none) {
        let why = |w: &str| {
            let p = format!("p-{w}");
            match say(l, &p) {
                // one that is not in the list is shown as it is
                t if t == p => w.to_owned(),
                t => t.to_owned(),
            }
        };
        let said = match h {
            // with one computer there is nothing to share out
            Heard::Taken(_) if *name == HOSTS && s.hosts < 2 => say(l, "one-computer").to_owned(),
            Heard::Taken(0) => say(l, "taken-none").to_owned(),
            Heard::Taken(n) => say_with(l, "taken", &[&n.to_string()]),
            Heard::NotInstalled | Heard::Off | Heard::Release | Heard::NoTime => {
                say(l, h.word()).to_owned()
            }
            Heard::NotRun(w, _) => format!("{}: {}", say(l, "not-used"), why(w)),
            Heard::Dropped(w, _) => format!("{}: {}", say(l, "dropped"), why(w)),
        };
        line(&format!("  {}: {said}", say(l, name)));
    }
    if !s.wrong.is_empty() {
        let names: Vec<String> = s.wrong.iter().take(10).map(|n| clean(n)).collect();
        let more = if s.wrong.len() > 10 { ", …" } else { "" };
        let head = say(l, "guess-wrong");
        line(&format!(
            "  {head} ({}): {}{more}",
            s.wrong.len(),
            names.join(", ")
        ));
    }
    if s.bad_rows > 0 {
        line(&format!("  {}: {}", say(l, "bad-rows"), s.bad_rows));
    }
    if s.count(State::Miss) + s.count(State::Wrong) + no + unsure > 0 {
        line(&format!("{}: {}", say(l, "outputs"), s.out.display()));
    }
}

fn ago(ms: i64, l: Lang) -> String {
    let min = (now_ms() - ms).max(0) / 60_000;
    if min == 0 {
        return say(l, "ago-now").to_owned();
    }
    let (word, n) = match min {
        0..120 => ("ago-min", min),
        120..2_880 => ("ago-hour", min / 60),
        _ => ("ago-day", min / 1_440),
    };
    say_with(l, word, &[&n.to_string()])
}

/// The newest round as it stands, every item on its list: the ones to look at first, then those
/// that did not get their turn.
fn cmd_show(a: &Args) -> Result<u8, String> {
    let root = root(a)?;
    let l = lang(a);
    let home = aib_home().ok_or("no home folder is known")?;
    let dir = project_dir(&home, &root).map_err(|e| e.to_string())?;
    let mut any = false;
    for (dir, knives) in [(dir.clone(), false), (dir.join("knives"), true)] {
        let h = history(&dir, now_ms());
        let Some(r) = &h.newest else {
            // there is a record, and it does not say anything: not the same as never ran
            if h.bad_rows > 0 {
                any = true;
                if a.json {
                    let o = json!({"v": 1, "kind": "round", "round": null, "knives": knives,
                        "bad_rows": h.bad_rows});
                    line(&o.to_string());
                } else {
                    line(&format!("{}: {}", say(l, "bad-rows"), h.bad_rows));
                }
            }
            continue;
        };
        any = true;
        let now = running(&dir);
        // since it was last at work: what its own checks wrote is no change. Knives may be of a
        // commit: then the folder says nothing about them
        let last = r.marks.last().and_then(Option::as_ref);
        let same = || last.is_some() && last == tree::mark(&root).as_ref();
        let changed = !r.head.of_commit && !now && !same();
        let moved = !r.head.of_commit && r.moved();
        if a.json {
            let o = json!({
                "v": 1, "kind": "round", "round": r.name, "knives": knives, "running": now,
                "closed": r.closed, "total": r.head.count, "changed_since": changed,
                "moved": moved, "bad_rows": h.bad_rows,
            });
            line(&o.to_string());
        } else {
            line(&ago(r.at_ms, l));
            if now {
                line(say(l, "running-now"));
            }
            if changed {
                line(say(l, "files-since"));
            }
            if moved {
                line(say(l, "moved"));
            }
            if h.bad_rows > 0 {
                line(&format!("{}: {}", say(l, "bad-rows"), h.bad_rows));
            }
        }
        let listed: std::collections::BTreeSet<&String> = r.listed.iter().map(|x| &x.0).collect();
        let lost = r.items.iter().filter(|(id, _)| !listed.contains(id));
        let mut rows: Vec<_> = r
            .listed
            .iter()
            .map(|(id, n)| (id, n, r.items.get(id)))
            // one whose place in the list was lost with a damaged row is still shown
            .chain(lost.map(|(id, p)| (id, &p.label, Some(p))))
            .collect();
        // red ones, then those that wait, then the rest, each in the order listed
        rows.sort_by_key(|(_, _, p)| {
            p.map_or(1, |p| match p.state {
                s if s.red() => 0,
                State::Unsure => 1,
                _ => 2,
            })
        });
        for (id, label, p) in rows {
            // while the round runs, the one that has begun and not ended is at work
            let at_work = now && p.is_some_and(|p| p.why.as_deref() == Some("interrupted"));
            let p = p.filter(|_| !at_work);
            let state = match p {
                _ if at_work => State::Run,
                p => p.map_or(State::Wait, |p| p.state),
            };
            // one that did not get its turn: what it was before, and that it is from before
            let old = h.last.get(id).filter(|_| p.is_none() && !at_work);
            if a.json {
                let o = json!({
                    "v": 1, "kind": "item", "id": id, "state": state.word(),
                    "why": p.and_then(|p| p.why.clone()), "seconds": p.and_then(|p| p.secs),
                    "label": label, "round": r.name, "earlier": old.map(|o| o.state.word()),
                    "failed": p.map(|p| &p.failed), "last_lines": p.map(|p| &p.last_lines),
                    "spots": p.into_iter().flat_map(|p| &p.spots)
                        .map(|s| json!({"file": s.file, "line": s.line})).collect::<Vec<_>>(),
                });
                line(&o.to_string());
                continue;
            }
            let mut s = format!("{}  {}", say(l, &state_word(knives, state)), clean(label));
            let look = |p: &Past| p.state.red() || p.state == State::Unsure;
            if let Some(p) = p.filter(|p| look(p) || p.why.is_some()) {
                s.push_str(&detail(p.why.as_deref(), &p.failed, &p.spots, l));
                for t in &p.last_lines {
                    s.push_str(&format!("\n      > {}", clean(t)));
                }
                let f = output_file(&dir.join("out").join(&r.name), id);
                if look(p) && f.is_file() {
                    s.push_str(&format!("\n      {}", f.display()));
                }
            }
            if let Some(o) = old {
                let word = state_word(knives, o.state);
                s.push_str(&format!("  ({}: {})", say(l, "earlier"), say(l, &word)));
            }
            line(&s);
        }
        // what a round of the project's checks leaves out, also when it is looked at later
        if !knives {
            let seen = detect(&root);
            if a.json {
                line(&not_run_json(&seen).to_string());
            } else {
                show_not_run(&seen, l);
            }
        }
    }
    if !any {
        if a.json {
            line(&json!({"v": 1, "kind": "no-round"}).to_string());
        } else {
            line(say(l, "no-round"));
        }
    }
    Ok(0)
}

fn cmd_pack(a: &Args) -> Result<u8, String> {
    let (Some(bins), Some(out)) = (&a.bins, &a.out) else {
        return Err("pack wants --bins and --out".into());
    };
    let names: Vec<&str> = if a.rest.is_empty() {
        aib_timesave::ask::PLUGINS.to_vec()
    } else {
        a.rest.iter().map(String::as_str).collect()
    };
    pack::pack(bins, out, &names)?;
    for n in names {
        line(&out.join(n).display().to_string());
    }
    Ok(0)
}
