//! `aib-test list | why | run`: the library as a command. README.md has the whole contract.

use aib_test::{Error, Event, Item, Level, Opts, Project, State, Stop};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

const USAGE: &str =
    "usage: aib-test list|why|run [--root DIR] [--json] [--level dev|release] [--fresh]
                [--stop-at-red] [--timeout S] [--lanes N|auto] [--ids FILE] [--] [FILE...]
  list  what there is to run            why  would it run, and why (runs nothing)
  run   run it, or use the last green again when nothing the test read has changed
  --lanes N   up to N files at once (auto = one for each core; without it, one after another): those
              that kept to themselves the last time. A first run, what writes or starts programs, other
              commands and a release run one after another. What is not green beside others, or may
              have been disturbed, is run once more alone, and that counts
exit: 0 all green, 1 red, 2 wrong use or no test, 3 the record failed, 4 something was not run";

struct Cli {
    act: String,
    root: Option<PathBuf>,
    json: bool,
    lanes: usize,
    ids: Option<String>,
    files: Vec<String>,
    opts: Opts,
}

fn parse(args: &[String]) -> Result<Cli, String> {
    let (act, rest) = args.split_first().ok_or("say list, why or run")?;
    if !["list", "why", "run"].contains(&act.as_str()) {
        return Err(format!("unknown word {act}"));
    }
    let mut c = Cli {
        act: act.clone(),
        root: None,
        json: false,
        lanes: 1,
        ids: None,
        files: Vec::new(),
        opts: Opts::new(Level::Dev),
    };
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().cloned().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "--root" => c.root = Some(value()?.into()),
            "--json" => c.json = true,
            "--level" => c.opts.level = Level::parse(&value()?),
            "--fresh" => c.opts.fresh = true,
            "--stop-at-red" => c.opts.stop = Stop::FirstRed,
            "--lanes" => {
                let n = value()?;
                c.lanes = match n.as_str() {
                    "auto" => std::thread::available_parallelism().map_or(1, usize::from),
                    n => n.parse().map_err(|_| "--lanes needs a number, or auto")?,
                };
                if c.lanes == 0 {
                    return Err("--lanes needs at least 1".into());
                }
            }
            "--ids" => c.ids = Some(value()?),
            "--timeout" => {
                let s: u64 = value()?.parse().map_err(|_| "--timeout needs seconds")?;
                if s == 0 {
                    return Err("--timeout needs at least 1 second".into());
                }
                c.opts.timeout = Duration::from_secs(s);
            }
            "--" => c.files.extend(it.by_ref().cloned()),
            _ if a.starts_with('-') => return Err(format!("unknown option {a}")),
            _ => c.files.push(a.clone()),
        }
    }
    Ok(c)
}

/// The items with these ids, in the order the ids come.
fn by_ids(all: Vec<Item>, from: &str) -> Result<Vec<Item>, Error> {
    let text = if from == "-" {
        std::io::read_to_string(std::io::stdin())
    } else {
        std::fs::read_to_string(from)
    }
    .map_err(|e| Error::Usage(format!("{from}: {e}")))?;
    text.split_whitespace()
        .map(|id| {
            all.iter()
                .find(|i| i.id == id)
                .cloned()
                .ok_or_else(|| Error::Usage(format!("no test has the id {id}")))
        })
        .collect()
}

/// The project we stand in: the nearest folder up from here that has a package or a repository
/// of its own, else this one.
fn here() -> Result<PathBuf, Error> {
    let cwd = std::env::current_dir().map_err(|e| Error::Usage(e.to_string()))?;
    let marks = ["package.json", ".git", "pyproject.toml", "composer.json"];
    let up = cwd
        .ancestors()
        .find(|d| marks.iter().any(|m| d.join(m).exists()));
    Ok(up.map_or_else(|| cwd.clone(), Path::to_path_buf))
}

/// Named files are looked for from where the person stands, not from the project's top.
fn named(files: &[String]) -> Result<Vec<String>, Error> {
    let cwd = std::env::current_dir().map_err(|e| Error::Usage(e.to_string()))?;
    let whole = |f: &String| {
        let dir = cwd
            .join(f)
            .parent()
            .and_then(|d| std::fs::canonicalize(d).ok());
        match (dir, Path::new(f).file_name()) {
            (Some(d), Some(n)) => d.join(n).to_string_lossy().into_owned(),
            _ => f.clone(),
        }
    };
    Ok(files.iter().map(whole).collect())
}

fn state_dir() -> Result<PathBuf, Error> {
    let env = |n: &str| std::env::var_os(n);
    let home = env("HOME")
        .or_else(|| env("USERPROFILE"))
        .map(PathBuf::from);
    aib_ledger::events::state_root(
        env("EZ2_AIB_STATE_ROOT").as_deref(),
        env("EZ2_AIB_HOME").as_deref(),
        home.as_deref(),
    )
    .map(|r| r.join("aib2-test"))
    .ok_or_else(|| Error::Ledger("no home folder".into()))
}

fn now() -> String {
    aib_ledger::envelope::rfc3339_ms(aib_test::run::now_ms())
}

fn put(line: &str) {
    // a reader that went away ends the output, not the tests
    let _ = writeln!(std::io::stdout(), "{line}");
}

fn json(mut v: serde_json::Value) {
    v["v"] = 1.into();
    put(&v.to_string());
}

/// `many`: others go on between two lines of one file, so each line names its own.
fn words(e: &Event, many: bool) {
    match e {
        Event::State(s) => {
            let of = if many {
                format!("{}: ", s.file)
            } else {
                String::new()
            };
            let alone = match s.together.as_str() {
                "" => "",
                "red-together" => ", alone (not green beside others)",
                "ran-beside" => ", alone (one that hung ran beside it)",
                _ => ", alone (something changed while others ran beside it)",
            };
            let why = s.why.as_deref().unwrap_or("");
            let about = if s.detail.is_empty() {
                String::new()
            } else {
                format!(": {}", s.detail.join(", "))
            };
            match s.state {
                "reused" => put(&format!(
                    "= {}  still green, {} files unchanged",
                    s.file,
                    s.read.unwrap_or(0)
                )),
                "wait" => put(&format!("> {}  runs ({why}{about})", s.file)),
                "bit" => put(&format!(
                    "  {of}passed in {} s{alone}",
                    s.seconds.unwrap_or(0.0)
                )),
                "miss" => {
                    put(&format!("  {of}RED ({why})"));
                    for f in &s.fails {
                        let at = match (&f.file, f.line) {
                            (Some(p), Some(l)) => format!("{p}:{l}  "),
                            (Some(p), None) => format!("{p}  "),
                            _ => String::new(),
                        };
                        put(&format!("    {at}{}", f.name));
                        if let (Some(x), Some(a)) = (&f.expected, &f.actual) {
                            put(&format!("      expected {x}, got {a}"));
                        } else if let Some(m) = &f.message {
                            put(&format!("      {}", m.replace('\n', "\n      ")));
                        }
                    }
                    if s.fails.is_empty() {
                        put(s.output.as_deref().unwrap_or(""));
                    }
                }
                "norun" => put(&format!("  {of}NOT RUN ({why}{about})")),
                _ => {}
            }
        }
        Event::Note { text } => put(&format!("  note: {text}")),
        Event::Summary(s) => {
            put(&format!(
                "{} tests: {} passed, {} still green, {} red, {} not run, {} left",
                s.total,
                s.bit,
                s.reused,
                s.miss + s.wrong,
                s.norun,
                s.wait + s.base + s.run
            ));
            if s.forecast_held + s.forecast_wrong > 0 {
                put(&format!(
                    "{} of them had read nothing that changed; that would have been right {} times, wrong {} times",
                    s.forecast_held + s.forecast_wrong, s.forecast_held, s.forecast_wrong
                ));
            }
            if !s.release_ok {
                put("An everyday check, not one to release on (that is --level release, all green).");
            }
        }
    }
}

fn go(c: &Cli) -> Result<u8, Error> {
    let (root, files) = match &c.root {
        Some(r) => (r.clone(), c.files.clone()),
        None => (here()?, named(&c.files)?),
    };
    let mut p = Project::open(&root, &state_dir()?)?;
    for note in p.notes() {
        if c.json {
            put(&serde_json::json!({"v": 1, "kind": "note", "text": note}).to_string());
        } else {
            eprintln!("aib-test: {note}");
        }
    }
    let mut items = p.list(&files)?;
    if let Some(from) = &c.ids {
        items = by_ids(items, from)?;
    }
    if items.is_empty() {
        return Err(Error::Usage("no test found".into()));
    }
    match c.act.as_str() {
        "list" => {
            for i in &items {
                if c.json {
                    json(
                        serde_json::json!({"kind": "item", "id": i.id, "file": i.file, "runner": i.runner.word()}),
                    );
                } else {
                    put(&format!("{}  {}", &i.id[..12], i.file));
                }
            }
            Ok(0)
        }
        "why" => {
            for (i, a) in items.iter().zip(p.why_all(&items, c.opts.level)?) {
                let state = if a.reuse { State::Reused } else { State::Wait };
                if c.json {
                    json(
                        serde_json::json!({"kind": "state", "at": now(), "id": i.id, "file": i.file,
                        "state": state.code(), "why": a.why, "detail": a.detail, "by_record": a.by_record}),
                    );
                } else {
                    let about = if a.detail.is_empty() {
                        String::new()
                    } else {
                        format!(": {}", a.detail.join(", "))
                    };
                    let what = if a.reuse { "still green" } else { "would run" };
                    put(&format!("{}  {what} ({}{about})", i.file, a.why));
                }
            }
            Ok(0)
        }
        _ => {
            let sum = p.run_lanes(&items, c.lanes, &c.opts, &mut |e| {
                if c.json {
                    json(serde_json::to_value(e).unwrap_or_default());
                } else {
                    words(e, c.lanes > 1);
                }
            })?;
            Ok(sum.exit)
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cli = match parse(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("aib-test: {e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    if let Err(e) = aib_sys::stop::catch() {
        eprintln!("aib-test: a stop will not be waited for: {e}");
    }
    match go(&cli) {
        Ok(n) => ExitCode::from(n),
        Err(e) => {
            eprintln!("aib-test: {e}");
            ExitCode::from(match e {
                Error::Usage(_) => 2,
                Error::Ledger(_) => 3,
            })
        }
    }
}
