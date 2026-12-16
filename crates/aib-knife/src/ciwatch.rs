//! `aib-knife ci-watch` (PV22 甲段 A7, DESIGN-pv22-a7-ci-watch-001c4-1217; 9ad07 12-17): one
//! look at a CI run, down to the knife. It only reads GitHub (`gh api` GETs through
//! aib-ghread) and never writes there. A finished job's log is read once and what it says is
//! kept in a cache file (`<job_id>-<attempt>.json`); the cache only saves time, it is no
//! evidence, and the output says which jobs came from it. Anything that cannot be read is
//! said, never taken as green.
//!
//! The parsing here is pure (no GitHub, no files): [`parse_log`] reads one job's log,
//! [`JobKnives`] is what it found.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// Bumped when [`JobKnives`] or the parsing changes: a cache file of another version is read
/// again from the log.
pub const CACHE_VERSION: u64 = 1;

/// One knife (or script) the log says is red.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Red {
    /// The knives script, as `KNIVES-SCRIPT <file>:` named it; `?` when the log ended first.
    pub script: String,
    /// `k012@L41`, `line=12` or a knife.py test name; empty for a red of the whole script.
    pub knife: String,
    /// `SURVIVED`, `NOT-FALLEN`, `NOT-RUN`, `MISSES`, `pattern found 2 times`, `CONTROL-RED`,
    /// `rc=1`, `missed=2`, `timeout`, `COUNT-BAD no_count`, `HEADER-BAD …`.
    pub kind: String,
}

impl Red {
    /// The knife's line in its script when its name carries one (`k012@L41`, `line=12`).
    pub fn line(&self) -> Option<u64> {
        let n = self
            .knife
            .rsplit_once("@L")
            .map(|(_, l)| l)
            .or_else(|| self.knife.strip_prefix("line="))?;
        n.parse().ok()
    }
}

/// What one job's log says about its knives.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct JobKnives {
    pub bit: u64,
    /// Every knife line with an outcome: bit, survived, not fallen, not run, missed.
    pub total: u64,
    /// The last knife that bit: its first failed test, else its name.
    pub last_bit: String,
    /// The time stamp GitHub put on that line.
    pub last_bit_ts: String,
    pub reds: Vec<Red>,
}

/// The line without GitHub's time stamp and without colour codes: (stamp, text). `None` for a
/// line GitHub echoes from the step's own script (it starts with the cyan `ESC[36;1m`): the
/// script's text is not its output.
fn clean(line: &str) -> Option<(&str, String)> {
    let (ts, rest) = match line.split_once(' ') {
        Some((t, r)) if t.len() > 20 && t.ends_with('Z') && t.as_bytes()[4] == b'-' => (t, r),
        _ => ("", line),
    };
    if rest.starts_with("\u{1b}[36;1m") {
        return None;
    }
    let mut out = String::with_capacity(rest.len());
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            // ESC [ … final letter
            for d in chars.by_ref() {
                if d.is_ascii_alphabetic() {
                    break;
                }
            }
            continue;
        }
        out.push(c);
    }
    Some((ts, out))
}

/// `--- tail 20 lines ---`, `--- baseline tail 8 lines ---`, `--- run 2 tail 12 lines ---`:
/// how many lines of a test's own output follow (they are not this run's knife lines).
fn tail_len(t: &str) -> Option<usize> {
    let inner = t.strip_prefix("--- ")?.strip_suffix(" lines ---")?;
    let (head, n) = inner.rsplit_once(' ')?;
    if head == "tail" || head.ends_with(" tail") {
        n.parse().ok()
    } else {
        None
    }
}

/// The first test in `failed=["a::b", …]`, after its last `::`.
fn first_failed(t: &str) -> Option<String> {
    let rest = t.split_once("failed=[\"")?.1;
    let name = rest.split('"').next()?;
    let short = name.rsplit("::").next().unwrap_or(name);
    (!short.is_empty()).then(|| short.to_owned())
}

/// Read one job's log (run-knives.sh, aib-knife and scripts/knife.py lines).
pub fn parse_log(log: &str) -> JobKnives {
    let mut k = JobKnives::default();
    // reds seen since the last KNIVES-SCRIPT line: they belong to the next one
    let mut pending: Vec<Red> = Vec::new();
    let mut skip = 0usize;
    let red = |pending: &mut Vec<Red>, knife: &str, kind: &str| {
        pending.push(Red {
            script: String::new(),
            knife: knife.to_owned(),
            kind: kind.to_owned(),
        });
    };
    for raw in log.lines() {
        let Some((ts, text)) = clean(raw) else {
            continue;
        };
        if skip > 0 {
            skip -= 1;
            continue;
        }
        let t = text.trim_end();
        if let Some(n) = tail_len(t) {
            skip = n;
            continue;
        }
        let word = |p: &str| t.strip_prefix(p).and_then(|r| r.split_whitespace().next());
        if let Some(name) = word("BIT ") {
            k.bit += 1;
            k.total += 1;
            k.last_bit = first_failed(t).unwrap_or_else(|| name.to_owned());
            k.last_bit_ts = ts.to_owned();
        } else if let Some(name) = word("SURVIVED ") {
            k.total += 1;
            red(&mut pending, name, "SURVIVED");
        } else if let Some(name) = word("NOT-FALLEN ") {
            k.total += 1;
            red(&mut pending, name, "NOT-FALLEN");
        } else if let Some(name) = word("NOT-RUN ") {
            k.total += 1;
            red(&mut pending, name, "NOT-RUN");
        } else if let Some(name) = word("CONTROL-RED ") {
            red(&mut pending, name, "CONTROL-RED");
        } else if let Some(rest) = t.strip_prefix("KNIFE ") {
            let Some((test, said)) = rest.split_once(": ") else {
                continue;
            };
            if said.starts_with("BITES") {
                k.bit += 1;
                k.total += 1;
                k.last_bit = test.to_owned();
                k.last_bit_ts = ts.to_owned();
            } else if said.starts_with("MISSES") {
                k.total += 1;
                red(&mut pending, test, "MISSES");
            } else if let Some(n) = said.strip_prefix("pattern found ") {
                k.total += 1;
                let n = n.split_whitespace().next().unwrap_or("?");
                red(&mut pending, test, &format!("pattern found {n} times"));
            }
        } else if let Some(rest) = t.strip_prefix("KNIVES-SCRIPT ") {
            let Some((file, said)) = rest.split_once(": ") else {
                continue;
            };
            let mut own: Vec<Red> = std::mem::take(&mut pending);
            let field = |f: &str| {
                said.split_whitespace()
                    .find_map(|w| w.strip_prefix(f))
                    .map(str::to_owned)
            };
            if said.starts_with("not_run") {
                own.push(Red {
                    script: String::new(),
                    knife: String::new(),
                    kind: field("why_not=").unwrap_or_else(|| "not_run".to_owned()),
                });
            } else if let Some(m) = field("missed=") {
                own.push(Red {
                    script: String::new(),
                    knife: String::new(),
                    kind: format!("missed={m}"),
                });
            } else if let Some(rc) = field("rc=") {
                if rc != "0" && own.is_empty() {
                    own.push(Red {
                        script: String::new(),
                        knife: String::new(),
                        kind: format!("rc={rc}"),
                    });
                }
            }
            for mut r in own {
                r.script = file.to_owned();
                k.reds.push(r);
            }
        } else if let Some(rest) = t
            .strip_prefix("KNIVES-COUNT-BAD ")
            .map(|r| ("COUNT-BAD", r))
            .or_else(|| {
                t.strip_prefix("KNIVES-HEADER-BAD ")
                    .map(|r| ("HEADER-BAD", r))
            })
        {
            let (tag, rest) = rest;
            let (file, what) = rest.split_once(": ").unwrap_or((rest, ""));
            k.reds.push(Red {
                script: file.to_owned(),
                knife: String::new(),
                kind: format!("{tag} {what}").trim_end().to_owned(),
            });
        }
    }
    for mut r in pending {
        r.script = "?".to_owned();
        k.reds.push(r);
    }
    k
}

/// The cache file's text for one finished job.
pub fn to_cache(job_id: u64, attempt: u64, k: &JobKnives) -> String {
    let reds: Vec<Value> = k
        .reds
        .iter()
        .map(|r| json!({"script": r.script, "knife": r.knife, "kind": r.kind}))
        .collect();
    json!({
        "v": CACHE_VERSION,
        "job_id": job_id,
        "attempt": attempt,
        "bit": k.bit,
        "total": k.total,
        "last_bit": k.last_bit,
        "last_bit_ts": k.last_bit_ts,
        "reds": reds,
    })
    .to_string()
}

/// A cache file read back: `None` when it is not this job and attempt, not this version, or
/// not whole (then the log is read again).
pub fn from_cache(text: &str, job_id: u64, attempt: u64) -> Option<JobKnives> {
    let v: Value = serde_json::from_str(text).ok()?;
    let n = |f: &str| v.get(f).and_then(Value::as_u64);
    let s = |f: &str| v.get(f).and_then(Value::as_str).map(str::to_owned);
    if n("v")? != CACHE_VERSION || n("job_id")? != job_id || n("attempt")? != attempt {
        return None;
    }
    let mut reds = Vec::new();
    for r in v.get("reds")?.as_array()? {
        let g = |f: &str| r.get(f).and_then(Value::as_str).map(str::to_owned);
        reds.push(Red {
            script: g("script")?,
            knife: g("knife")?,
            kind: g("kind")?,
        });
    }
    Some(JobKnives {
        bit: n("bit")?,
        total: n("total")?,
        last_bit: s("last_bit")?,
        last_bit_ts: s("last_bit_ts")?,
        reds,
    })
}

/// Where a job's cache file goes: `<dir>/<owner>__<name>/<job_id>-<attempt>.json`.
pub fn cache_path(dir: &Path, repo: &str, job_id: u64, attempt: u64) -> PathBuf {
    dir.join(repo.replace('/', "__"))
        .join(format!("{job_id}-{attempt}.json"))
}

/// What ci-watch reads GitHub with (tests give a fake that counts calls).
pub trait Gh {
    /// A JSON GET (`repos/…`).
    fn json(&self, path: &str) -> Result<Value, String>;
    /// A text GET (a job's log).
    fn text(&self, path: &str) -> Result<String, String>;
}

/// The run that is read and why it is that one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunPick {
    pub id: u64,
    pub branch: String,
    pub sha: String,
    pub started: String,
    pub attempt: u64,
    pub status: String,
}

fn run_pick(v: &Value) -> Option<RunPick> {
    let s = |f: &str| v.get(f).and_then(Value::as_str).unwrap_or("").to_owned();
    Some(RunPick {
        id: v.get("id")?.as_u64()?,
        branch: s("head_branch"),
        sha: s("head_sha"),
        started: v
            .get("run_started_at")
            .and_then(Value::as_str)
            .map_or_else(|| s("created_at"), str::to_owned),
        attempt: v.get("run_attempt").and_then(Value::as_u64).unwrap_or(1),
        status: s("status"),
    })
}

/// Which run to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Want {
    Run(u64),
    Pr(u64),
    Branch(String),
}

/// The run `want` names. Err says why there is none; no other run is guessed.
pub fn find_run(gh: &dyn Gh, repo: &str, workflow: &str, want: &Want) -> Result<RunPick, String> {
    let latest = |q: &str, what: &str| -> Result<RunPick, String> {
        let v = gh.json(&format!(
            "repos/{repo}/actions/workflows/{workflow}/runs?{q}&per_page=1"
        ))?;
        v.get("workflow_runs")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(run_pick)
            .ok_or_else(|| format!("{what} has no {workflow} run; none other is guessed"))
    };
    match want {
        Want::Run(id) => {
            let v = gh.json(&format!("repos/{repo}/actions/runs/{id}"))?;
            run_pick(&v).ok_or_else(|| format!("run {id} could not be read"))
        }
        Want::Branch(b) => latest(&format!("branch={b}"), &format!("branch {b}")),
        Want::Pr(n) => {
            let v = gh.json(&format!("repos/{repo}/pulls/{n}"))?;
            let sha = v
                .pointer("/head/sha")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("pull request #{n} could not be read"))?;
            latest(
                &format!("head_sha={sha}"),
                &format!("pull request #{n} (head {})", short(sha)),
            )
        }
    }
}

fn short(sha: &str) -> &str {
    sha.get(..10).unwrap_or(sha)
}

/// One job as the jobs list gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub id: u64,
    pub attempt: u64,
    pub name: String,
    pub status: String,
    pub conclusion: String,
    pub started: String,
}

/// Every job of the run's latest attempt (pages of 100). Err when a page cannot be read or
/// fewer jobs come back than GitHub says there are.
pub fn list_jobs(gh: &dyn Gh, repo: &str, run: u64) -> Result<Vec<Job>, String> {
    let mut jobs = Vec::new();
    for page in 1..=10u32 {
        let v = gh.json(&format!(
            "repos/{repo}/actions/runs/{run}/jobs?per_page=100&page={page}"
        ))?;
        let total = v.get("total_count").and_then(Value::as_u64).unwrap_or(0);
        let got = v
            .get("jobs")
            .and_then(Value::as_array)
            .ok_or_else(|| format!("run {run}: the jobs list could not be read"))?;
        for j in got {
            let s = |f: &str| j.get(f).and_then(Value::as_str).unwrap_or("").to_owned();
            jobs.push(Job {
                id: j
                    .get("id")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| format!("run {run}: a job without an id"))?,
                attempt: j.get("run_attempt").and_then(Value::as_u64).unwrap_or(1),
                name: s("name"),
                status: s("status"),
                conclusion: s("conclusion"),
                started: s("started_at"),
            });
        }
        if jobs.len() as u64 >= total {
            return Ok(jobs);
        }
        if got.is_empty() {
            break;
        }
    }
    Err(format!(
        "run {run}: fewer jobs came back than GitHub counts"
    ))
}

/// How one job stands after this look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    /// Finished; what its log says, and whether that came from the cache.
    Done { knives: JobKnives, cached: bool },
    /// Queued or running: its log is not whole yet and is not read.
    Running,
    /// Finished without running (skipped): there is no log to read.
    Skipped,
    /// Its log could not be read: not green.
    Unreadable(String),
}

/// One job's state: from its cache file when it has a whole one, else from its log (then
/// written to the cache, through a new file and a rename, kept only if it reads back the same).
pub fn see_job(gh: &dyn Gh, repo: &str, job: &Job, cache: Option<&Path>) -> Seen {
    if job.status != "completed" {
        return Seen::Running;
    }
    if job.conclusion == "skipped" {
        return Seen::Skipped;
    }
    let file = cache.map(|d| cache_path(d, repo, job.id, job.attempt));
    if let Some(f) = &file {
        if let Some(k) = std::fs::read_to_string(f)
            .ok()
            .and_then(|t| from_cache(&t, job.id, job.attempt))
        {
            return Seen::Done {
                knives: k,
                cached: true,
            };
        }
    }
    let log = match gh.text(&format!("repos/{repo}/actions/jobs/{}/logs", job.id)) {
        Ok(l) => l,
        Err(e) => return Seen::Unreadable(e),
    };
    let k = parse_log(&log);
    if let Some(f) = &file {
        let text = to_cache(job.id, job.attempt, &k);
        let tmp = f.with_extension("json.new");
        let kept = f
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&tmp, &text))
            .and_then(|()| std::fs::rename(&tmp, f))
            .and_then(|()| std::fs::read_to_string(f))
            .is_ok_and(|back| back == text);
        if !kept {
            let _ = std::fs::remove_file(&tmp);
            let _ = std::fs::remove_file(f);
        }
    }
    Seen::Done {
        knives: k,
        cached: false,
    }
}

/// Whether a finished job is red: its conclusion is not a green one, or its log names a red
/// knife.
pub fn job_red(job: &Job, k: &JobKnives) -> bool {
    !matches!(job.conclusion.as_str(), "success" | "neutral" | "skipped") || !k.reds.is_empty()
}

/// `name…` cut to `n` characters.
fn cut(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_owned()
    } else {
        let mut t: String = s.chars().take(n).collect();
        t.push('…');
        t
    }
}

/// Minutes from an RFC 3339 `…T12:34:56Z` start to `now` (seconds since the epoch); `None`
/// when the stamp cannot be read.
pub fn minutes_since(start: &str, now: u64) -> Option<u64> {
    let (d, t) = start.strip_suffix('Z')?.split_once('T')?;
    let mut dp = d.split('-').map(|x| x.parse::<i64>().ok());
    let (y, m, dd) = (dp.next()??, dp.next()??, dp.next()??);
    let mut tp = t
        .split(':')
        .map(|x| x.split('.').next()?.parse::<i64>().ok());
    let (h, mi, s) = (tp.next()??, tp.next()??, tp.next()??);
    // days from 1970-01-01 (civil to days, H. Hinnant)
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + dd - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let at = days * 86_400 + h * 3600 + mi * 60 + s;
    u64::try_from(at).ok().map(|at| now.saturating_sub(at) / 60)
}

/// The job's line: a light, its name, and the knives it saw.
pub fn job_line(job: &Job, seen: &Seen, now: u64) -> String {
    let name = cut(&job.name, 32);
    match seen {
        Seen::Running => {
            let how = if job.status == "queued" || job.started.is_empty() {
                "排隊中".to_owned()
            } else {
                minutes_since(&job.started, now)
                    .map_or_else(|| "進行中".to_owned(), |m| format!("進行中 {m}m"))
            };
            format!("🟡 {name}   {how}")
        }
        Seen::Skipped => format!("⚪ {name}   跳過"),
        Seen::Unreadable(e) => format!("⚫ {name}   讀不到紀錄(不算綠):{e}"),
        Seen::Done { knives: k, cached } => {
            let red = job_red(job, k);
            let light = if red { "🔴" } else { "🟢" };
            let state = if !k.reds.is_empty() {
                format!("紅 {}", k.reds.len())
            } else if red {
                format!("job {}", job.conclusion)
            } else {
                "完成".to_owned()
            };
            let from = if *cached { " (from cache)" } else { "" };
            if k.total == 0 && k.reds.is_empty() {
                return format!("{light} {name}   ↳ 沒有刀|{state}{from}");
            }
            let pct = (k.bit * 100).checked_div(k.total).unwrap_or(0);
            let last = if k.last_bit.is_empty() {
                "-".to_owned()
            } else {
                cut(&k.last_bit, 24)
            };
            format!(
                "{light} {name}   ↳ 小刀:{}/{} 刀({pct}%)|最新:{last}|{state}{from}",
                k.bit, k.total
            )
        }
    }
}

/// The line under a red: what is red and the `aib-knife one` that runs that knife alone at the
/// run's commit (A1). `line` is the knife's line when its name has none (a knife.py test name
/// looked up in the script); without a line the knife is named and has to be picked by hand.
pub fn red_line(r: &Red, sha: &str, line: Option<u64>) -> String {
    let what = if r.knife.is_empty() {
        format!("   RED {} {}", r.script, r.kind)
    } else {
        format!("   RED {}::{} {}", r.script, r.knife, r.kind)
    };
    if r.knife.is_empty() || r.script == "?" || r.kind == "CONTROL-RED" {
        return what;
    }
    match r.line().or(line) {
        Some(l) => format!(
            "{what} → aib-knife one --from-commit {} {} L{l}",
            short(sha),
            r.script
        ),
        None => format!(
            "{what} → aib-knife one --from-commit {} {} <刀的行號:測試 {} 對不到唯一一把>",
            short(sha),
            r.script,
            r.knife
        ),
    }
}

/// The line of the knife in `script_text` whose test is `test`, when exactly one has it.
pub fn line_of_test(script_text: &str, test: &str) -> Option<u64> {
    let hits: Vec<u64> = crate::read_sh::parse_sh(script_text)
        .into_iter()
        .filter_map(|i| match i {
            crate::read_sh::ShItem::Knife(k) if k.expect_fail == test => {
                k.name.rsplit_once("@L").and_then(|(_, l)| l.parse().ok())
            }
            _ => None,
        })
        .collect();
    match hits.as_slice() {
        [one] => Some(*one),
        _ => None,
    }
}

/// How the whole look ends: 0 every job finished green; 1 a red; 2 something could not be
/// read (and nothing red); 4 still running (nothing red, nothing unreadable).
pub fn exit_code(jobs: &[(Job, Seen)]) -> u8 {
    let red = jobs.iter().any(|(j, s)| match s {
        Seen::Done { knives, .. } => job_red(j, knives),
        _ => false,
    });
    if red {
        1
    } else if jobs.iter().any(|(_, s)| matches!(s, Seen::Unreadable(_))) || jobs.is_empty() {
        2
    } else if jobs.iter().any(|(_, s)| matches!(s, Seen::Running)) {
        4
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TS: &str = "2026-12-15T21:14:21.4142921Z ";

    fn log(lines: &[&str]) -> String {
        lines
            .iter()
            .map(|l| format!("{TS}{l}\n"))
            .collect::<String>()
    }

    #[test]
    fn knife_lines_of_both_runners_are_counted_and_reds_go_to_their_script() {
        let l = log(&[
            "\u{1b}[36;1mSURVIVED k099@L9 echoed from the step's script\u{1b}[0m",
            "BIT k001@L12 secs=0.3 failed=[\"browser::tests::a_broken_frame_is_refused\"]",
            "SURVIVED k002@L15 secs=0.4 rc=Some(0) failed=[]",
            "NOT-FALLEN k003@L17 secs=0.4 rc=Some(101)",
            "--- tail 2 lines ---",
            "SURVIVED k777@L1 a test's own output",
            "BIT k778@L2 a test's own output",
            "NOT-RUN k004@L20 secs=0.0 anchor missing",
            "KNIVES-SCRIPT crates/a/knives/k1.sh: rc=1 secs=13",
            "KNIFE the_test: BITES rc=101 failed=['x::the_test']",
            "KNIFE other_test: MISSES rc=0 failed=[]",
            "KNIFE gone_test: pattern found 0 times in crates/b/src/x.rs; nothing changed",
            "\u{1b}[31mKNIVES-SCRIPT crates/b/knives/k2.sh: missed=1 rc=0\u{1b}[0m",
            "KNIVES-SCRIPT crates/c/knives/k3.sh: rc=0 secs=3",
            "KNIVES-SCRIPT crates/d/knives/k4.sh: SKIPPED why=other_shard shard=4/14",
            "KNIVES-SCRIPT crates/e/knives/k5.sh: not_run why_not=timeout secs=14401 limit=240m",
            "KNIVES-SCRIPT crates/f/knives/k6.sh: rc=2 secs=1",
            "KNIVES-COUNT-BAD crates/g/knives/k7.sh: no_count",
            "CONTROL-RED line=5",
        ]);
        let k = parse_log(&l);
        assert_eq!((k.bit, k.total), (2, 7), "{k:?}");
        assert_eq!(k.last_bit, "the_test");
        assert_eq!(k.last_bit_ts, TS.trim_end());
        let said: Vec<String> = k
            .reds
            .iter()
            .map(|r| format!("{} {} {}", r.script, r.knife, r.kind))
            .collect();
        assert_eq!(
            said,
            [
                "crates/a/knives/k1.sh k002@L15 SURVIVED",
                "crates/a/knives/k1.sh k003@L17 NOT-FALLEN",
                "crates/a/knives/k1.sh k004@L20 NOT-RUN",
                "crates/b/knives/k2.sh other_test MISSES",
                "crates/b/knives/k2.sh gone_test pattern found 0 times",
                "crates/b/knives/k2.sh  missed=1",
                "crates/e/knives/k5.sh  timeout",
                "crates/f/knives/k6.sh  rc=2",
                "crates/g/knives/k7.sh  COUNT-BAD no_count",
                "? line=5 CONTROL-RED",
            ]
        );
        // a green script says nothing
        let k = parse_log(&log(&[
            "BIT k001@L12 secs=0.3 failed=[\"t::a\"]",
            "KNIVES-SCRIPT crates/a/knives/k1.sh: rc=0 secs=1",
        ]));
        assert!(k.reds.is_empty(), "{k:?}");
        assert_eq!((k.bit, k.total, k.last_bit.as_str()), (1, 1, "a"));
    }

    #[test]
    fn the_cache_is_this_job_and_attempt_or_nothing() {
        let k = parse_log(&log(&[
            "BIT k001@L12 secs=0.3 failed=[\"t::a\"]",
            "SURVIVED k002@L15 secs=0.4 rc=Some(0) failed=[]",
            "KNIVES-SCRIPT s.sh: rc=1 secs=1",
        ]));
        let t = to_cache(7, 2, &k);
        assert_eq!(from_cache(&t, 7, 2), Some(k.clone()));
        assert_eq!(from_cache(&t, 7, 1), None, "another attempt");
        assert_eq!(from_cache(&t, 8, 2), None, "another job");
        assert_eq!(from_cache(&t[..t.len() - 2], 7, 2), None, "cut short");
        let old = t.replace(&format!("\"v\":{CACHE_VERSION}"), "\"v\":0");
        assert_ne!(old, t);
        assert_eq!(from_cache(&old, 7, 2), None, "another version");
        assert_eq!(
            cache_path(Path::new("c"), "o/r", 7, 2),
            Path::new("c").join("o__r").join("7-2.json")
        );
    }

    #[test]
    fn a_red_says_the_one_command_only_with_a_line() {
        let r = Red {
            script: "crates/a/knives/k.sh".into(),
            knife: "k012@L41".into(),
            kind: "SURVIVED".into(),
        };
        let sha = "c03bd6ad6a6f7cf216d6f51355ef04c3d652c130";
        assert_eq!(
            red_line(&r, sha, None),
            "   RED crates/a/knives/k.sh::k012@L41 SURVIVED → aib-knife one --from-commit c03bd6ad6a crates/a/knives/k.sh L41"
        );
        let t = Red {
            knife: "the_test".into(),
            kind: "MISSES".into(),
            ..r.clone()
        };
        assert!(red_line(&t, sha, Some(9)).ends_with("/k.sh L9"));
        assert!(red_line(&t, sha, None).contains("對不到唯一一把"));
        let s = Red {
            knife: String::new(),
            kind: "timeout".into(),
            ..r
        };
        assert_eq!(
            red_line(&s, sha, None),
            "   RED crates/a/knives/k.sh timeout"
        );
        // a knife.py test name is found in its script only when one knife has it
        let sh = "#!/usr/bin/env bash\nset -euo pipefail\npython3 -I scripts/knife.py a.rs 'x' 'y' --expect-fail one_t -- cargo test one_t\npython3 -I scripts/knife.py a.rs 'p' 'q' --expect-fail two_t -- cargo test two_t\npython3 -I scripts/knife.py a.rs 'r' 's' --expect-fail two_t -- cargo test two_t\n";
        assert_eq!(line_of_test(sh, "one_t"), Some(3));
        assert_eq!(line_of_test(sh, "two_t"), None, "two knives");
        assert_eq!(line_of_test(sh, "no_t"), None);
    }

    #[test]
    fn only_a_whole_green_look_is_zero() {
        let job = |c: &str, s: &str| Job {
            id: 1,
            attempt: 1,
            name: "j".into(),
            status: s.into(),
            conclusion: c.into(),
            started: "2026-12-15T21:00:00Z".into(),
        };
        let done = |k: JobKnives| Seen::Done {
            knives: k,
            cached: false,
        };
        let green = (job("success", "completed"), done(JobKnives::default()));
        assert_eq!(exit_code(std::slice::from_ref(&green)), 0);
        assert_eq!(exit_code(&[]), 2, "no job read is not green");
        let failed = (job("failure", "completed"), done(JobKnives::default()));
        assert_eq!(exit_code(&[green.clone(), failed]), 1);
        let red_in_green = JobKnives {
            reds: vec![Red {
                script: "s".into(),
                knife: "k1@L1".into(),
                kind: "SURVIVED".into(),
            }],
            ..JobKnives::default()
        };
        assert_eq!(
            exit_code(&[(job("success", "completed"), done(red_in_green))]),
            1,
            "a red knife in a green job is red"
        );
        let unread = (job("success", "completed"), Seen::Unreadable("x".into()));
        assert_eq!(exit_code(&[green.clone(), unread]), 2);
        let running = (job("", "in_progress"), Seen::Running);
        assert_eq!(exit_code(&[green.clone(), running.clone()]), 4);
        let skipped = (job("skipped", "completed"), Seen::Skipped);
        assert_eq!(exit_code(&[green, skipped]), 0);
        // 2026-12-15T21:00:00Z is 1_797_368_400 s after the epoch
        assert_eq!(
            minutes_since("2026-12-15T21:00:00Z", 1_797_368_400 + 23 * 60),
            Some(23)
        );
        assert_eq!(
            job_line(&running.0, &running.1, 1_797_368_400 + 23 * 60),
            "🟡 j   進行中 23m"
        );
    }

    /// A GitHub that only has logs, and counts how often one is asked for.
    struct FakeGh {
        logs: std::cell::Cell<u32>,
    }

    impl Gh for FakeGh {
        fn json(&self, path: &str) -> Result<Value, String> {
            Err(format!("no json here: {path}"))
        }
        fn text(&self, _path: &str) -> Result<String, String> {
            self.logs.set(self.logs.get() + 1);
            Ok(log(&[
                "BIT k001@L12 secs=0.3 failed=[\"t::a\"]",
                "KNIVES-SCRIPT s.sh: rc=0 secs=1",
            ]))
        }
    }

    #[test]
    fn a_finished_log_is_read_once_per_attempt_and_a_running_one_never() {
        let dir = tempfile::tempdir().expect("dir");
        let gh = FakeGh {
            logs: std::cell::Cell::new(0),
        };
        let mut job = Job {
            id: 7,
            attempt: 1,
            name: "j".into(),
            status: "in_progress".into(),
            conclusion: String::new(),
            started: String::new(),
        };
        let c = Some(dir.path());
        assert_eq!(see_job(&gh, "o/r", &job, c), Seen::Running);
        assert_eq!(gh.logs.get(), 0, "running: no log read");
        assert!(
            !cache_path(dir.path(), "o/r", 7, 1).exists(),
            "running: nothing kept"
        );

        job.status = "completed".into();
        job.conclusion = "success".into();
        let first = see_job(&gh, "o/r", &job, c);
        assert!(
            matches!(&first, Seen::Done { cached: false, knives } if knives.bit == 1),
            "{first:?}"
        );
        let second = see_job(&gh, "o/r", &job, c);
        assert!(
            matches!(&second, Seen::Done { cached: true, knives } if knives.bit == 1),
            "{second:?}"
        );
        assert_eq!(gh.logs.get(), 1, "the same job and attempt: one download");

        job.attempt = 2;
        assert!(matches!(
            see_job(&gh, "o/r", &job, c),
            Seen::Done { cached: false, .. }
        ));
        assert_eq!(gh.logs.get(), 2, "another attempt is read again");

        std::fs::write(cache_path(dir.path(), "o/r", 7, 2), "{\"v\":1,").expect("spoil");
        assert!(matches!(
            see_job(&gh, "o/r", &job, c),
            Seen::Done { cached: false, .. }
        ));
        assert_eq!(gh.logs.get(), 3, "a spoilt cache file is read again");
        assert!(matches!(
            see_job(&gh, "o/r", &job, c),
            Seen::Done { cached: true, .. }
        ));

        job.conclusion = "skipped".into();
        assert_eq!(see_job(&gh, "o/r", &job, c), Seen::Skipped);
        assert_eq!(gh.logs.get(), 3);
    }
}
