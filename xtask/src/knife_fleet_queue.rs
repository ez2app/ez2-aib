//! `aib-xtask knife-fleet queue`: ⑦ a host that drops out is taken over by another (001c4
//! DESIGN-r45-knife-fleet-queue-handoff r0; afb95 REVIEW …-r0 M1–M4, L1–L4).
//!
//! The unit is a script: one host runs all of a script's knives (`knife-fleet run --only-script`),
//! and a script counts only as one host's whole ledger. One coordinator (the Mac that hands out
//! the work) is the only writer of `events.jsonl`; the test machines never write it. The hosts
//! each take the next script when the one before is over.
//!
//! - **init**: the scripts of a plan, longest first, each with its knife count, `os=` and the sha
//!   of the script at the commit; ttl per script is twice its estimate plus ten minutes, or one
//!   hour when the plan has none (L1).
//! - **drive**: one loop per host: CLAIM → run it there → fetch the ledger and its meta → DONE or
//!   LOST. A host whose script went LOST takes nothing more until that run is surely over (its
//!   ssh came back, or its lease is gone): FREE; never known ⇒ the host is out of this round
//!   (M1). DONE only for a whole ledger of the planned head and script, every row once, NOT-RUN 0
//!   (M2). A run that comes back after its LOST and is whole is LATE, and merge compares it (M3).
//!   A coordinator started on events already there writes RESUME and asks each open claim's host
//!   whether that run is over before anything else (L2).
//! - **merge**: from the ledgers only (events just say where they are): each script judged again,
//!   its sha against the DONE event's, a LATE one against the DONE one knife by knife (M4, M3).
//!
//! `events.jsonl` is in a folder an AI can write: it is the work list, not evidence (afb95).

use crate::knife_fleet::{one, opts, read_plan, sha_hex, unknown_statuses};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// One script of the queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Script {
    pub name: String,
    pub os: String,
    /// The knife names of the plan in this script.
    pub knives: BTreeSet<String>,
    pub est_secs: u64,
    /// sha256 of the script's text at the commit.
    pub sha: String,
}

/// How long a claim may take before it is LOST: twice the estimate and ten minutes to get ready;
/// a plan without an estimate gets one hour, never 0 (afb95 L1).
pub fn ttl_secs(est_secs: u64) -> u64 {
    if est_secs == 0 {
        3600
    } else {
        est_secs.saturating_mul(2).saturating_add(600)
    }
}

/// Where a script stands, from the events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum St {
    Waiting,
    Claimed { host: String, run_id: String },
    Done { host: String, run_id: String },
}

/// Where a host stands, from the events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostSt {
    Free,
    /// Runs this claim.
    Busy(String),
    /// Its claim went LOST and that run is not known to be over (M1): takes nothing.
    Unsure(String),
    /// Out of this round.
    Out,
}

/// The events replayed.
#[derive(Debug, Default, Clone)]
pub struct Board {
    pub commit: String,
    pub scripts: Vec<Script>,
    pub st: BTreeMap<String, St>,
    pub hosts: BTreeMap<String, HostSt>,
    /// run_id ⇒ (script, host) of every CLAIM.
    pub claims: BTreeMap<String, (String, String)>,
}

impl Board {
    pub fn host(&self, h: &str) -> HostSt {
        self.hosts.get(h).cloned().unwrap_or(HostSt::Free)
    }

    /// Every script DONE, or none left that a host still in the round could run.
    pub fn over(&self, live_os: &[String]) -> bool {
        self.scripts.iter().all(|s| match &self.st[&s.name] {
            St::Done { .. } => true,
            St::Claimed { .. } => false,
            St::Waiting => !live_os
                .iter()
                .any(|o| crate::knife_fleet::runs_on(&s.os, o)),
        })
    }
}

/// The board from the events, in order. An event that does not fit (a DONE for a claim not
/// open, …) is an error: the list was not written by the coordinator alone.
pub fn replay(events: &[serde_json::Value]) -> Result<Board, String> {
    let mut b = Board::default();
    for (i, e) in events.iter().enumerate() {
        let at = |m: &str| format!("event {}: {m}", i + 1);
        let s = |k: &str| e[k].as_str().unwrap_or("").to_owned();
        match e["ev"].as_str().unwrap_or("") {
            "PLAN" => {
                if i != 0 {
                    return Err(at("PLAN is not the first event"));
                }
                b.commit = s("commit");
                for x in e["scripts"].as_array().ok_or(at("PLAN without scripts"))? {
                    let sc = Script {
                        name: x["name"].as_str().unwrap_or("").into(),
                        os: x["os"].as_str().unwrap_or("").into(),
                        knives: x["knives"]
                            .as_array()
                            .map(|a| {
                                a.iter()
                                    .filter_map(|k| k.as_str().map(str::to_owned))
                                    .collect()
                            })
                            .unwrap_or_default(),
                        est_secs: x["est_secs"].as_u64().unwrap_or(0),
                        sha: x["sha"].as_str().unwrap_or("").into(),
                    };
                    b.st.insert(sc.name.clone(), St::Waiting);
                    b.scripts.push(sc);
                }
            }
            "CLAIM" => {
                let (sc, h, id) = (s("script"), s("host"), s("run_id"));
                if b.st.get(&sc) != Some(&St::Waiting) {
                    return Err(at(&format!("CLAIM of {sc}, which is not waiting")));
                }
                if b.host(&h) != HostSt::Free {
                    return Err(at(&format!("CLAIM by {h}, which is not free")));
                }
                b.st.insert(
                    sc.clone(),
                    St::Claimed {
                        host: h.clone(),
                        run_id: id.clone(),
                    },
                );
                b.hosts.insert(h.clone(), HostSt::Busy(id.clone()));
                b.claims.insert(id, (sc, h));
            }
            "DONE" | "LOST" => {
                let id = s("run_id");
                let (sc, h) = b
                    .claims
                    .get(&id)
                    .cloned()
                    .ok_or(at(&format!("{} of an unknown claim {id}", s("ev"))))?;
                let open = matches!(&b.st[&sc], St::Claimed { run_id, .. } if *run_id == id);
                if !open {
                    return Err(at(&format!("{} of {id}, not the open claim", s("ev"))));
                }
                if e["ev"] == "DONE" {
                    b.st.insert(
                        sc,
                        St::Done {
                            host: h.clone(),
                            run_id: id,
                        },
                    );
                    b.hosts.insert(h, HostSt::Free);
                } else {
                    b.st.insert(sc, St::Waiting);
                    b.hosts.insert(h, HostSt::Unsure(id));
                }
            }
            "FREE" => {
                let (h, id) = (s("host"), s("run_id"));
                if b.host(&h) != HostSt::Unsure(id.clone()) {
                    return Err(at(&format!("FREE of {h} for {id}, not its lost claim")));
                }
                b.hosts.insert(h, HostSt::Free);
            }
            "OUT" => {
                b.hosts.insert(s("host"), HostSt::Out);
            }
            "RESUME" | "LATE" | "PROBLEM" | "STOP" => {}
            other => return Err(at(&format!("unknown event {other:?}"))),
        }
    }
    if b.commit.is_empty() {
        return Err("no PLAN event".into());
    }
    Ok(b)
}

/// The script a free host takes next: waiting, runnable on its os, the longest first (LPT), then
/// name order. None for a host that is not free (M1).
pub fn next_for(b: &Board, host: &str, os: &str) -> Option<String> {
    if b.host(host) != HostSt::Free {
        return None;
    }
    b.scripts
        .iter()
        .filter(|s| b.st[&s.name] == St::Waiting && crate::knife_fleet::runs_on(&s.os, os))
        .max_by(|x, y| x.est_secs.cmp(&y.est_secs).then(y.name.cmp(&x.name)))
        .map(|s| s.name.clone())
}

/// A run as it came back: the remote rc (None: no rc, e.g. ssh could not even start) and the
/// fetched ledger and meta bytes, when there.
#[derive(Debug, Clone, Default)]
pub struct Back {
    pub rc: Option<i32>,
    pub ledger: Option<Vec<u8>>,
    pub meta: Option<Vec<u8>>,
}

/// What a run back is worth (M2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Judged {
    /// Whole: the planned head and script, every knife once, no NOT-RUN. Red knives are still
    /// DONE (a knife not biting is a result).
    Done {
        sha: String,
        rows: usize,
        red: usize,
    },
    /// Not whole; `problem` when the engine said rc 0/1 all the same.
    Lost { why: String, problem: bool },
}

/// Judge a run of `sc` for `commit` from its ledger and meta only.
pub fn judge(sc: &Script, commit: &str, back: &Back) -> Judged {
    let finished = matches!(back.rc, Some(0 | 1));
    let lost = |why: String| Judged::Lost {
        why,
        problem: finished,
    };
    let Some(meta) = back.meta.as_deref() else {
        return lost("no meta".into());
    };
    let Ok(m) = serde_json::from_slice::<serde_json::Value>(meta) else {
        return lost("meta not JSON".into());
    };
    if m["commit"].as_str() != Some(commit) {
        return lost(format!("meta head {} is not the plan's", m["commit"]));
    }
    if m["script"].as_str() != Some(sc.name.as_str()) {
        return lost(format!("meta script {} is not {}", m["script"], sc.name));
    }
    if m["script_sha256"].as_str() != Some(sc.sha.as_str()) {
        return lost("script sha is not the plan's".into());
    }
    if m["tree"].as_str() != Some("commit") {
        return lost("not run from a clean root of the commit".into());
    }
    let Some(ledger) = back.ledger.as_deref() else {
        return lost("no ledger".into());
    };
    let Ok(text) = std::str::from_utf8(ledger) else {
        return lost("ledger not UTF-8".into());
    };
    let mut seen = BTreeSet::new();
    let mut statuses = Vec::new();
    for l in text.lines().filter(|l| !l.trim().is_empty()) {
        let Ok(r) = serde_json::from_str::<serde_json::Value>(l) else {
            return lost("a ledger row is not JSON".into());
        };
        let k = r["knife"].as_str().unwrap_or("").to_owned();
        if !sc.knives.contains(&k) {
            return lost(format!("row {k} is not a knife of {}", sc.name));
        }
        if !seen.insert(k.clone()) {
            return lost(format!("row {k} twice"));
        }
        statuses.push(r["status"].as_str().unwrap_or("").to_owned());
    }
    if seen.len() != sc.knives.len() {
        return lost(format!("{} rows of {} knives", seen.len(), sc.knives.len()));
    }
    let not_run = statuses.iter().filter(|s| *s == "NOT-RUN").count();
    if not_run > 0 {
        return lost(format!("{not_run} NOT-RUN"));
    }
    let st: Vec<&str> = statuses.iter().map(String::as_str).collect();
    if !unknown_statuses(&st).is_empty() {
        return lost("a status the engine does not write".into());
    }
    if !finished {
        // a whole ledger whatever the rc said: the engine or the link failed after it
        return lost(format!("rc {:?} with a whole ledger", back.rc));
    }
    Judged::Done {
        sha: sha_hex(ledger),
        rows: seen.len(),
        red: statuses.iter().filter(|s| *s != "BIT").count(),
    }
}

/// The events file: only the coordinator appends; one JSON line per event, flushed each time.
pub struct Events {
    path: PathBuf,
    pub all: Vec<serde_json::Value>,
}

impl Events {
    pub fn open(path: &Path) -> Result<Self, String> {
        let all = if path.exists() {
            crate::knife_fleet::read_jsonl(&[path.display().to_string()])?
        } else {
            Vec::new()
        };
        Ok(Self {
            path: path.into(),
            all,
        })
    }

    pub fn push(&mut self, mut e: serde_json::Value) -> Result<(), String> {
        e["t"] = serde_json::Value::from(now());
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|x| format!("{}: {x}", self.path.display()))?;
        writeln!(f, "{e}").map_err(|x| format!("{}: {x}", self.path.display()))?;
        f.sync_data()
            .map_err(|x| format!("{}: {x}", self.path.display()))?;
        self.all.push(e);
        Ok(())
    }
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// A test machine as the coordinator sees it.
pub trait Remote: Send + Sync {
    fn name(&self) -> &str;
    fn os(&self) -> &str;
    /// Run every knife of `script` there under `run_id` (its own lease), wait, fetch back.
    fn run(&self, script: &str, run_id: &str) -> Back;
    /// Is the run `run_id` over there (its lease gone)? None: could not tell.
    fn over(&self, run_id: &str) -> Option<bool>;
    /// Fetch what `run_id` left there (after a coordinator restart).
    fn fetch(&self, run_id: &str) -> Back;
}

/// How long to wait: per script (from its estimate) and between looks at a host that is unsure.
pub struct Timing {
    pub ttl: Box<dyn Fn(&Script) -> Duration + Send + Sync>,
    pub recheck: Duration,
    /// Looks at an unsure host before it is OUT for the round.
    pub rechecks: u32,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            ttl: Box::new(|s| Duration::from_secs(ttl_secs(s.est_secs))),
            recheck: Duration::from_secs(60),
            rechecks: 30,
        }
    }
}

/// Where the coordinator keeps what came back: `<dir>/<run_id>.ledger.jsonl` and `.meta.json`.
fn keep(dir: &Path, run_id: &str, back: &Back) -> Result<(), String> {
    for (b, ext) in [(&back.ledger, "ledger.jsonl"), (&back.meta, "meta.json")] {
        if let Some(b) = b {
            let p = dir.join(format!("{run_id}.{ext}"));
            std::fs::write(&p, b).map_err(|e| format!("{}: {e}", p.display()))?;
        }
    }
    Ok(())
}

/// The coordinator's only two waits (a named exception to ADR 0005: aib-xtask is a dev tool run
/// by a seat, not aibd; aibd's timers are not here). A run's answer for at most `d`, …
#[allow(clippy::disallowed_methods)] // ADR 0005 named exception: xtask coordinator, see above
fn wait_back(rx: &mpsc::Receiver<Back>, d: Duration) -> Result<Back, mpsc::RecvTimeoutError> {
    rx.recv_timeout(d)
}

/// … and a change of the events (another host's DONE / LOST) for at most `d`.
#[allow(clippy::disallowed_methods)] // ADR 0005 named exception: xtask coordinator, see above
fn wait_change(sh: &Shared, d: Duration) -> Result<(), String> {
    let g = sh.ev.lock().map_err(|_| "events lock poisoned")?;
    let _ = sh
        .changed
        .wait_timeout(g, d)
        .map_err(|_| "events lock poisoned")?;
    Ok(())
}

struct Shared {
    ev: Mutex<Events>,
    changed: Condvar,
}

impl Shared {
    fn push(&self, e: serde_json::Value) -> Result<Board, String> {
        let mut g = self.ev.lock().map_err(|_| "events lock poisoned")?;
        g.push(e)?;
        let b = replay(&g.all)?;
        drop(g);
        self.changed.notify_all();
        Ok(b)
    }

    /// Pick and CLAIM in one hold of the lock, so two hosts never claim the same script.
    fn claim(
        &self,
        r: &dyn Remote,
        n: u32,
        t: &Timing,
    ) -> Result<Option<(String, String, Duration, Board)>, String> {
        let mut g = self.ev.lock().map_err(|_| "events lock poisoned")?;
        let b = replay(&g.all)?;
        let Some(sc) = next_for(&b, r.name(), r.os()) else {
            return Ok(None);
        };
        let stem = Path::new(&sc)
            .file_stem()
            .map_or("s".into(), |s| s.to_string_lossy().into_owned());
        let run_id = format!("{}-{stem}-{n}-{}", r.name(), now());
        let script = b
            .scripts
            .iter()
            .find(|s| s.name == sc)
            .expect("planned")
            .clone();
        let ttl = (t.ttl)(&script);
        g.push(
            serde_json::json!({"ev": "CLAIM", "script": sc, "host": r.name(),
            "run_id": run_id, "ttl_secs": ttl.as_secs()}),
        )?;
        let b = replay(&g.all)?;
        drop(g);
        self.changed.notify_all();
        Ok(Some((sc, run_id, ttl, b)))
    }

    /// Write `e` (FREE / OUT) only while `host` is still unsure of `run_id`: the watcher of a
    /// late run and the host loop may both come to it.
    fn if_unsure(&self, host: &str, run_id: &str, e: serde_json::Value) -> Result<(), String> {
        let mut g = self.ev.lock().map_err(|_| "events lock poisoned")?;
        if replay(&g.all)?.host(host) != HostSt::Unsure(run_id.to_owned()) {
            return Ok(());
        }
        g.push(e)?;
        drop(g);
        self.changed.notify_all();
        Ok(())
    }

    fn board(&self) -> Result<Board, String> {
        let g = self.ev.lock().map_err(|_| "events lock poisoned")?;
        replay(&g.all)
    }
}

/// Record what a run came back with: DONE, or LOST (+ PROBLEM when the engine said it finished).
fn settle(sh: &Shared, b: &Board, run_id: &str, back: &Back, dir: &Path) -> Result<(), String> {
    keep(dir, run_id, back)?;
    let (sc, host) = b.claims[run_id].clone();
    let script = b
        .scripts
        .iter()
        .find(|s| s.name == sc)
        .expect("a claim is of a planned script");
    match judge(script, &b.commit, back) {
        Judged::Done { sha, rows, red } => {
            sh.push(
                serde_json::json!({"ev": "DONE", "script": sc, "host": host, "run_id": run_id,
                "ledger_sha": sha, "rows": rows, "red": red, "rc": back.rc}),
            )?;
        }
        Judged::Lost { why, problem } => {
            sh.push(
                serde_json::json!({"ev": "LOST", "script": sc, "host": host, "run_id": run_id,
                "why": why, "rc": back.rc}),
            )?;
            if problem {
                sh.push(serde_json::json!({"ev": "PROBLEM", "run_id": run_id,
                    "what": format!("rc {:?} but the ledger is not whole: {why}", back.rc)}))?;
            }
            // the run is over (it came back): the host may take another
            sh.push(serde_json::json!({"ev": "FREE", "host": host, "run_id": run_id}))?;
        }
    }
    Ok(())
}

/// A run that came back after its claim went LOST: kept; LATE when whole (merge compares it).
fn late(sh: &Shared, b: &Board, run_id: &str, back: &Back, dir: &Path) -> Result<(), String> {
    keep(dir, run_id, back)?;
    let (sc, host) = b.claims[run_id].clone();
    let script = b
        .scripts
        .iter()
        .find(|s| s.name == sc)
        .expect("a claim is of a planned script");
    if let Judged::Done { sha, rows, .. } = judge(script, &b.commit, back) {
        sh.push(
            serde_json::json!({"ev": "LATE", "script": sc, "host": host, "run_id": run_id,
            "ledger_sha": sha, "rows": rows}),
        )?;
    }
    sh.if_unsure(
        &host,
        run_id,
        serde_json::json!({"ev": "FREE", "host": host,
        "run_id": run_id, "how": "its run came back"}),
    )
}

/// After a LOST the host is unsure (M1): it takes nothing until that run is over — its run came
/// back (the watcher writes FREE), or its lease is gone — or, never known, it is OUT.
fn wait_over(sh: &Shared, r: &dyn Remote, run_id: &str, t: &Timing) -> Result<(), String> {
    let unsure = HostSt::Unsure(run_id.to_owned());
    for _ in 0..t.rechecks.max(1) {
        if sh.board()?.host(r.name()) != unsure {
            return Ok(());
        }
        if r.over(run_id) == Some(true) {
            return sh.if_unsure(
                r.name(),
                run_id,
                serde_json::json!({"ev": "FREE",
                "host": r.name(), "run_id": run_id, "how": "its lease is gone"}),
            );
        }
        wait_change(sh, t.recheck)?;
    }
    sh.if_unsure(
        r.name(),
        run_id,
        serde_json::json!({"ev": "OUT", "host": r.name(),
        "why": format!("{run_id} not known to be over")}),
    )
}

/// One host's loop.
fn host_loop(
    sh: &Arc<Shared>,
    r: Arc<dyn Remote>,
    t: &Timing,
    dir: &Path,
    live_os: &[(String, String)],
) -> Result<(), String> {
    let mut n = 0u32;
    loop {
        let b = sh.board()?;
        match b.host(r.name()) {
            HostSt::Out => return Ok(()),
            HostSt::Unsure(id) => {
                wait_over(sh, &*r, &id, t)?;
                continue;
            }
            HostSt::Busy(id) => {
                // only after a restart: a claim of the old coordinator, still open (L2)
                match r.over(&id) {
                    Some(true) => settle(sh, &b, &id, &r.fetch(&id), dir)?,
                    _ => {
                        sh.push(serde_json::json!({"ev": "LOST", "script": b.claims[&id].0,
                            "host": r.name(), "run_id": id, "why": "open at a restart, not known to be over"}))?;
                    }
                }
                continue;
            }
            HostSt::Free => {}
        }
        // a host that went OUT runs nothing more: its os counts only through the others
        let live: Vec<String> = live_os
            .iter()
            .filter(|(h, _)| b.host(h) != HostSt::Out)
            .map(|(_, o)| o.clone())
            .collect();
        if b.over(&live) {
            return Ok(());
        }
        n += 1;
        let Some((sc, run_id, ttl, b)) = sh.claim(&*r, n, t)? else {
            // nothing to take now: another host's claim may still come back LOST
            wait_change(sh, t.recheck)?;
            continue;
        };
        let (tx, rx) = mpsc::channel();
        let (r2, id2, sc2) = (Arc::clone(&r), run_id.clone(), sc.clone());
        std::thread::spawn(move || {
            let _ = tx.send(r2.run(&sc2, &id2));
        });
        match wait_back(&rx, ttl) {
            Ok(back) => settle(sh, &b, &run_id, &back, dir)?,
            Err(_) => {
                sh.push(
                    serde_json::json!({"ev": "LOST", "script": sc, "host": r.name(),
                    "run_id": run_id, "why": format!("no answer in {} s", ttl.as_secs())}),
                )?;
                // the run may still come back: a watcher keeps it (LATE when whole) and frees the
                // host; until then the loop's top finds the host unsure (M1)
                let (sh2, dir2, id2) = (Arc::clone(sh), dir.to_path_buf(), run_id.clone());
                std::thread::spawn(move || {
                    if let Ok(back) = rx.recv() {
                        if let Ok(b) = sh2.board() {
                            let _ = late(&sh2, &b, &id2, &back, &dir2);
                        }
                    }
                });
            }
        }
    }
}

/// Drive every host until the board is over; STOP at the end.
pub fn drive(
    events: &Path,
    dir: &Path,
    remotes: Vec<Arc<dyn Remote>>,
    t: Timing,
) -> Result<Board, String> {
    let ev = Events::open(events)?;
    let resumed = ev.all.len() > 1;
    let sh = Arc::new(Shared {
        ev: Mutex::new(ev),
        changed: Condvar::new(),
    });
    if resumed {
        sh.push(serde_json::json!({"ev": "RESUME", "hosts": remotes.iter().map(|r| r.name()).collect::<Vec<_>>()}))?;
    }
    let live_os: Vec<(String, String)> = remotes
        .iter()
        .map(|r| (r.name().to_owned(), r.os().to_owned()))
        .collect();
    let t = Arc::new(t);
    let mut joins = Vec::new();
    for r in remotes {
        let (sh, t, dir, live_os) = (
            Arc::clone(&sh),
            Arc::clone(&t),
            dir.to_path_buf(),
            live_os.clone(),
        );
        joins.push(std::thread::spawn(move || {
            let name = r.name().to_owned();
            host_loop(&sh, r, &t, &dir, &live_os).map_err(|e| format!("{name}: {e}"))
        }));
    }
    let mut errs = Vec::new();
    for j in joins {
        match j.join() {
            Ok(Ok(())) => {}
            Ok(Err(e)) => errs.push(e),
            Err(_) => errs.push("a host loop panicked".into()),
        }
    }
    let b = sh.push(serde_json::json!({"ev": "STOP", "errors": errs}))?;
    if errs.is_empty() {
        Ok(b)
    } else {
        Err(errs.join("; "))
    }
}

/// The merge from the ledgers kept in `dir`; events only say which run_id is which (M4). Returns
/// the receipt text and whether it is red.
pub fn merge(events: &[serde_json::Value], dir: &Path) -> Result<(String, bool), String> {
    let b = replay(events)?;
    let mut problems = Vec::new();
    let mut lines = Vec::new();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut total = 0usize;
    let mut unknown = 0usize;
    let read = |id: &str| Back {
        rc: Some(0),
        ledger: std::fs::read(dir.join(format!("{id}.ledger.jsonl"))).ok(),
        meta: std::fs::read(dir.join(format!("{id}.meta.json"))).ok(),
    };
    let rows_of = |bytes: &[u8]| -> BTreeMap<String, String> {
        String::from_utf8_lossy(bytes)
            .lines()
            .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
            .map(|r| {
                (
                    r["knife"].as_str().unwrap_or("").to_owned(),
                    r["status"].as_str().unwrap_or("").to_owned(),
                )
            })
            .collect()
    };
    for sc in &b.scripts {
        let done: Vec<&serde_json::Value> = events
            .iter()
            .filter(|e| e["ev"] == "DONE" && e["script"] == sc.name.as_str())
            .collect();
        let lates: Vec<&serde_json::Value> = events
            .iter()
            .filter(|e| e["ev"] == "LATE" && e["script"] == sc.name.as_str())
            .collect();
        for e in events
            .iter()
            .filter(|e| e["ev"] == "LOST" && e["script"] == sc.name.as_str())
        {
            let id = e["run_id"].as_str().unwrap_or("");
            let n = read(id).ledger.map_or(0, |l| rows_of(&l).len());
            lines.push(format!(
                "STOPPED-AT {} on {} after {n} of {} knives ({id}: {})",
                sc.name,
                e["host"].as_str().unwrap_or(""),
                sc.knives.len(),
                e["why"].as_str().unwrap_or("")
            ));
        }
        let Some(d) = done.first() else {
            problems.push(format!("MISSING-SCRIPT {} (no DONE)", sc.name));
            continue;
        };
        if done.len() > 1 {
            problems.push(format!("DONE-TWICE {}", sc.name));
        }
        let id = d["run_id"].as_str().unwrap_or("");
        let back = read(id);
        let chosen = match judge(sc, &b.commit, &back) {
            Judged::Done { sha, .. } => {
                if d["ledger_sha"].as_str() != Some(sha.as_str()) {
                    problems.push(format!(
                        "SHA-MISMATCH {} ({id}): the ledger is not the one DONE named",
                        sc.name
                    ));
                }
                rows_of(back.ledger.as_deref().unwrap_or(&[]))
            }
            Judged::Lost { why, .. } => {
                problems.push(format!("NOT-WHOLE {} ({id}): {why}", sc.name));
                continue;
            }
        };
        for e in lates.iter().chain(done.iter().skip(1)) {
            let lid = e["run_id"].as_str().unwrap_or("");
            let lb = read(lid);
            match judge(sc, &b.commit, &lb) {
                Judged::Done { .. } => {
                    let other = rows_of(lb.ledger.as_deref().unwrap_or(&[]));
                    let diff: Vec<&String> = chosen
                        .iter()
                        .filter(|(k, s)| other.get(*k) != Some(*s))
                        .map(|(k, _)| k)
                        .collect();
                    if !diff.is_empty() {
                        problems.push(format!(
                            "TWICE-DIFFERENT {} ({id} vs {lid}): {}",
                            sc.name,
                            diff.iter()
                                .map(|s| s.as_str())
                                .collect::<Vec<_>>()
                                .join(" ")
                        ));
                    } else {
                        lines.push(format!("TWICE-SAME {} ({id} = {lid})", sc.name));
                    }
                }
                Judged::Lost { why, .. } => {
                    lines.push(format!("LATE-NOT-WHOLE {} ({lid}): {why}", sc.name))
                }
            }
        }
        for s in chosen.values() {
            total += 1;
            if crate::knife_fleet::STATUSES.contains(&s.as_str()) {
                *counts.entry(s.clone()).or_default() += 1;
            } else {
                unknown += 1;
            }
        }
        lines.push(format!(
            "SCRIPT {} on {} rows={} ({id})",
            sc.name,
            d["host"].as_str().unwrap_or(""),
            chosen.len()
        ));
    }
    let c = |k: &str| counts.get(k).copied().unwrap_or(0);
    let resumed = events.iter().filter(|e| e["ev"] == "RESUME").count();
    let mut text = format!(
        "KNIFE-FLEET queue (cache=off) commit={} scripts={} resumed={resumed}\nCOUNT total={total} RAN={total} CACHED=0 BIT={} SURVIVED={} NOT-FALLEN={} TIMEOUT={} NOT-RUN={} OTHER={unknown}\n",
        b.commit,
        b.scripts.len(),
        c("BIT"),
        c("SURVIVED"),
        c("NOT-FALLEN"),
        c("TIMEOUT"),
        c("NOT-RUN"),
    );
    for l in &lines {
        text.push_str(l);
        text.push('\n');
    }
    for p in &problems {
        text.push_str(&format!("PROBLEM {p}\n"));
    }
    let red = !problems.is_empty() || c("BIT") != total;
    Ok((text, red))
}

/// The scripts of a plan, with their knives, os, estimate and sha at the commit.
pub fn scripts_of(
    plan: &serde_json::Value,
    repo: &Path,
    commit: &str,
) -> Result<Vec<Script>, String> {
    let mut by: BTreeMap<String, Script> = BTreeMap::new();
    for (k, v) in plan["knives"].as_object().ok_or("plan without knives")? {
        let name = v["script"]
            .as_str()
            .ok_or(format!("{k}: no script"))?
            .to_owned();
        let e = by.entry(name.clone()).or_insert_with(|| Script {
            name,
            os: v["os"].as_str().unwrap_or("").into(),
            knives: BTreeSet::new(),
            est_secs: 0,
            sha: String::new(),
        });
        e.knives.insert(k.clone());
        e.est_secs += v["secs"].as_u64().unwrap_or(0);
    }
    for s in by.values_mut() {
        let text = crate::knife_fleet::git(repo, &["show", &format!("{commit}:{}", s.name)])?;
        s.sha = sha_hex(text.as_bytes());
    }
    let mut v: Vec<Script> = by.into_values().collect();
    v.sort_by(|a, b| b.est_secs.cmp(&a.est_secs).then(a.name.cmp(&b.name)));
    Ok(v)
}

/// The PLAN event.
pub fn plan_event(commit: &str, plan_sha: &str, scripts: &[Script]) -> serde_json::Value {
    serde_json::json!({"ev": "PLAN", "commit": commit, "plan_sha256": plan_sha,
        "scripts": scripts.iter().map(|s| serde_json::json!({"name": s.name, "os": s.os,
            "knives": s.knives.iter().collect::<Vec<_>>(), "est_secs": s.est_secs, "sha": s.sha,
            "ttl_secs": ttl_secs(s.est_secs)})).collect::<Vec<_>>()})
}

/// Quote for a POSIX shell on the far side (paths with spaces, L4).
pub fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// The script a test machine runs for one claim: its own lease, the engine, the ledger and meta
/// left in the work folder. Unix line ends whatever this file was checked out with (L4).
pub const ONE: &str = "#!/bin/bash\n\
# knife-fleet queue: one script on this host (written by the coordinator; args: WORK XTASK REPO RUN_ID SCRIPT HOST OWNER)\n\
set -u\n\
W=$1; X=$2; R=$3; ID=$4; S=$5; H=$6; OWN=$7\n\
export PATH=\"$HOME/.local/bin:$HOME/.cargo/bin:/opt/homebrew/bin:$PATH\"\n\
until aib lease acquire --owner \"$OWN\" --what \"knife-fleet queue $ID\" --run-id \"$ID\" --ttl 14400 --pid $$ >/dev/null 2>&1; do sleep 30; done\n\
trap 'aib lease release --run-id \"$ID\" >/dev/null 2>&1' EXIT\n\
cd \"$R\" || exit 3\n\
\"$X\" knife-fleet run --plan \"$W/plan.json\" --host \"$H\" --only-script \"$S\" --repo \"$R\" --ledger \"$W/$ID.ledger.jsonl\" --run-id \"$ID\" > \"$W/$ID.out\" 2>&1\n";

/// A test machine over ssh (BatchMode; the alias's own key and host check).
pub struct Ssh {
    pub name: String,
    pub os: String,
    pub alias: String,
    /// On the host: the work folder (plan.json, the run script, ledgers), the aib-xtask to run,
    /// the repo.
    pub work: String,
    pub xtask: String,
    pub repo: String,
    pub owner: String,
}

impl Ssh {
    fn ssh(&self, remote: &str, stdin: Option<&[u8]>) -> (Option<i32>, Vec<u8>) {
        use std::process::{Command, Stdio};
        let mut c = Command::new("ssh");
        c.args([
            "-o",
            "BatchMode=yes",
            "-o",
            "ServerAliveInterval=15",
            "-o",
            "ServerAliveCountMax=4",
        ])
        .arg(&self.alias)
        .arg(remote)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
        let Ok(mut ch) = c.spawn() else {
            return (None, Vec::new());
        };
        if let (Some(b), Some(mut i)) = (stdin, ch.stdin.take()) {
            let _ = i.write_all(b);
        }
        match ch.wait_with_output() {
            Ok(o) => (o.status.code(), o.stdout),
            Err(_) => (None, Vec::new()),
        }
    }

    fn cat(&self, p: &str) -> Option<Vec<u8>> {
        let (rc, out) = self.ssh(&format!("cat {}", sh_quote(p)), None);
        (rc == Some(0)).then_some(out)
    }

    /// Put the plan and the run script in the work folder.
    pub fn prepare(&self, plan: &[u8]) -> Result<(), String> {
        let w = sh_quote(&self.work);
        for (name, body) in [("plan.json", plan), ("fleet-one.sh", ONE.as_bytes())] {
            let (rc, _) = self.ssh(&format!("mkdir -p {w} && cat > {w}/{name}"), Some(body));
            if rc != Some(0) {
                return Err(format!("{}: put {name} rc {rc:?}", self.name));
            }
        }
        Ok(())
    }
}

impl Remote for Ssh {
    fn name(&self) -> &str {
        &self.name
    }

    fn os(&self) -> &str {
        &self.os
    }

    fn run(&self, script: &str, run_id: &str) -> Back {
        let cmd = [
            "bash".to_owned(),
            sh_quote(&format!("{}/fleet-one.sh", self.work)),
            sh_quote(&self.work),
            sh_quote(&self.xtask),
            sh_quote(&self.repo),
            sh_quote(run_id),
            sh_quote(script),
            sh_quote(&self.name),
            sh_quote(&self.owner),
        ]
        .join(" ");
        let (rc, _) = self.ssh(&cmd, None);
        let mut b = self.fetch(run_id);
        b.rc = rc;
        b
    }

    fn over(&self, run_id: &str) -> Option<bool> {
        let (rc, out) = self.ssh("PATH=\"$HOME/.local/bin:$PATH\" aib lease status", None);
        if rc != Some(0) {
            return None;
        }
        Some(!String::from_utf8_lossy(&out).contains(&format!("run_id {run_id}")))
    }

    fn fetch(&self, run_id: &str) -> Back {
        Back {
            rc: None,
            ledger: self.cat(&format!("{}/{run_id}.ledger.jsonl", self.work)),
            meta: self.cat(&format!("{}/{run_id}.ledger.jsonl.meta.json", self.work)),
        }
    }
}

/// `knife-fleet queue init|drive|merge`.
pub fn cmd(args: &[String]) -> Result<u8, String> {
    let (o, _) = opts(args.get(1..).unwrap_or(&[]))?;
    let dir = PathBuf::from(one(&o, "dir")?);
    let events = dir.join("events.jsonl");
    match args.first().map(String::as_str) {
        Some("init") => {
            let plan_path = one(&o, "plan")?;
            let (commit, plan) = read_plan(plan_path)?;
            let repo = PathBuf::from(one(&o, "repo")?);
            if events.exists() {
                return Err(format!("{}: already there (a queue is one run's)", events.display()));
            }
            std::fs::create_dir_all(dir.join("ledgers")).map_err(|e| format!("{}: {e}", dir.display()))?;
            let bytes = std::fs::read(plan_path).map_err(|e| format!("{plan_path}: {e}"))?;
            std::fs::write(dir.join("plan.json"), &bytes).map_err(|e| e.to_string())?;
            let scripts = scripts_of(&plan, &repo, &commit)?;
            let mut ev = Events::open(&events)?;
            ev.push(plan_event(&commit, &sha_hex(&bytes), &scripts))?;
            println!("QUEUE {} scripts={} knives={}", dir.display(), scripts.len(),
                scripts.iter().map(|s| s.knives.len()).sum::<usize>());
            for s in &scripts {
                println!("  {} knives={} est={}s ttl={}s os={}", s.name, s.knives.len(), s.est_secs, ttl_secs(s.est_secs), s.os);
            }
            Ok(0)
        }
        Some("drive") => {
            // --host NAME=ALIAS:OS:WORK:XTASK:REPO (one per host)
            let owner = one(&o, "owner")?.to_owned();
            let plan = std::fs::read(dir.join("plan.json")).map_err(|e| format!("plan.json: {e}"))?;
            let mut remotes: Vec<Arc<dyn Remote>> = Vec::new();
            for h in o.get("host").map(Vec::as_slice).unwrap_or(&[]) {
                let (name, rest) = h.split_once('=').ok_or(format!("--host {h}: NAME=ALIAS:OS:WORK:XTASK:REPO"))?;
                let p: Vec<&str> = rest.splitn(5, ':').collect();
                let [alias, os, work, xtask, repo] = p[..] else {
                    return Err(format!("--host {h}: NAME=ALIAS:OS:WORK:XTASK:REPO"));
                };
                let s = Ssh { name: name.into(), os: os.into(), alias: alias.into(), work: work.into(),
                    xtask: xtask.into(), repo: repo.into(), owner: owner.clone() };
                s.prepare(&plan)?;
                remotes.push(Arc::new(s));
            }
            if remotes.is_empty() {
                return Err("no --host".into());
            }
            let b = drive(&events, &dir.join("ledgers"), remotes, Timing::default())?;
            let done = b.st.values().filter(|s| matches!(s, St::Done { .. })).count();
            println!("DRIVE over: {done} of {} scripts DONE", b.scripts.len());
            Ok(u8::from(done != b.scripts.len()))
        }
        Some("merge") => {
            let out = one(&o, "out")?;
            let ev = Events::open(&events)?;
            let (text, red) = merge(&ev.all, &dir.join("ledgers"))?;
            std::fs::write(out, &text).map_err(|e| format!("{out}: {e}"))?;
            print!("{text}");
            Ok(u8::from(red))
        }
        _ => Err("usage: knife-fleet queue init --dir D --plan PLAN.json --repo CHECKOUT | drive --dir D --owner SEAT --host NAME=ALIAS:OS:WORK:XTASK:REPO… | merge --dir D --out RECEIPT".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const C: &str = "1111111111111111111111111111111111111111";

    fn sc(name: &str, knives: &[&str], est: u64) -> Script {
        Script {
            name: name.into(),
            os: "unix".into(),
            knives: knives.iter().map(|k| (*k).to_owned()).collect(),
            est_secs: est,
            sha: format!("sha-{name}"),
        }
    }

    fn ledger(rows: &[(&str, &str)]) -> Vec<u8> {
        rows.iter()
            .map(|(k, s)| serde_json::json!({"knife": k, "status": s}).to_string() + "\n")
            .collect::<String>()
            .into_bytes()
    }

    fn meta(s: &Script, commit: &str) -> Vec<u8> {
        serde_json::json!({"commit": commit, "script": s.name, "script_sha256": s.sha, "tree": "commit"})
            .to_string()
            .into_bytes()
    }

    fn whole(s: &Script, status: &str) -> Back {
        let rows: Vec<(&str, &str)> = s.knives.iter().map(|k| (k.as_str(), status)).collect();
        Back {
            rc: Some(if status == "BIT" { 0 } else { 1 }),
            ledger: Some(ledger(&rows)),
            meta: Some(meta(s, C)),
        }
    }

    #[test]
    fn ttl_is_never_zero() {
        assert_eq!(ttl_secs(0), 3600, "no_estimate");
        assert_eq!(ttl_secs(100), 800);
    }

    /// M2: DONE only for a whole ledger of the planned head and script with no NOT-RUN; a red
    /// knife is still DONE.
    #[test]
    fn done_needs_the_head_every_row_and_no_not_run() {
        let s = sc("a.sh", &["k1", "k2"], 10);
        assert!(matches!(
            judge(&s, C, &whole(&s, "BIT")),
            Judged::Done { red: 0, .. }
        ));
        assert!(
            matches!(
                judge(&s, C, &whole(&s, "SURVIVED")),
                Judged::Done { red: 2, .. }
            ),
            "red_is_done"
        );
        let mut b = whole(&s, "BIT");
        b.meta = Some(meta(&s, "2222222222222222222222222222222222222222"));
        assert!(
            matches!(judge(&s, C, &b), Judged::Lost { problem: true, .. }),
            "wrong_head"
        );
        let b = Back {
            rc: Some(1),
            ledger: Some(ledger(&[("k1", "BIT"), ("k2", "NOT-RUN")])),
            meta: Some(meta(&s, C)),
        };
        assert!(
            matches!(judge(&s, C, &b), Judged::Lost { problem: true, .. }),
            "not_run_taken"
        );
        let b = Back {
            rc: Some(0),
            ledger: Some(ledger(&[("k1", "BIT")])),
            meta: Some(meta(&s, C)),
        };
        assert!(
            matches!(judge(&s, C, &b), Judged::Lost { problem: true, .. }),
            "short_taken"
        );
        let mut b = whole(&s, "BIT");
        b.rc = Some(255);
        assert!(
            matches!(judge(&s, C, &b), Judged::Lost { problem: false, .. }),
            "link_error_taken"
        );
    }

    /// A host made of answers: each run waits for `gate` (when given) and returns `back(script)`.
    struct Fake {
        name: String,
        gate: Option<Mutex<mpsc::Receiver<()>>>,
        /// Told when a run starts (lets another fake's gate open).
        started: Option<Mutex<mpsc::Sender<()>>>,
        backs: BTreeMap<String, Back>,
        runs: AtomicUsize,
        over: Mutex<bool>,
    }

    impl Remote for Fake {
        fn name(&self) -> &str {
            &self.name
        }
        fn os(&self) -> &str {
            "macos"
        }
        fn run(&self, script: &str, _: &str) -> Back {
            let first = self.runs.fetch_add(1, Ordering::SeqCst) == 0;
            if let Some(s) = &self.started {
                let _ = s.lock().unwrap().send(());
            }
            // only the first run waits at the gate
            if let Some(g) = self.gate.as_ref().filter(|_| first) {
                let _ = g.lock().unwrap().recv();
            }
            self.backs.get(script).cloned().unwrap_or_default()
        }
        fn over(&self, _: &str) -> Option<bool> {
            Some(*self.over.lock().unwrap())
        }
        fn fetch(&self, _: &str) -> Back {
            Back::default()
        }
    }

    fn fake(
        name: &str,
        gate: Option<mpsc::Receiver<()>>,
        started: Option<mpsc::Sender<()>>,
        scripts: &[Script],
    ) -> Arc<Fake> {
        Arc::new(Fake {
            name: name.into(),
            gate: gate.map(Mutex::new),
            started: started.map(Mutex::new),
            backs: scripts
                .iter()
                .map(|s| (s.name.clone(), whole(s, "BIT")))
                .collect(),
            runs: AtomicUsize::new(0),
            over: Mutex::new(false),
        })
    }

    fn quick() -> Timing {
        Timing {
            ttl: Box::new(|_| Duration::from_millis(300)),
            recheck: Duration::from_millis(50),
            rechecks: 4,
        }
    }

    fn start(dir: &Path, scripts: &[Script]) -> PathBuf {
        let p = dir.join("events.jsonl");
        let mut ev = Events::open(&p).unwrap();
        ev.push(plan_event(C, "p", scripts)).unwrap();
        p
    }

    /// ⑦ + M1: host A's first script hangs past its ttl; B takes it over; A takes nothing more
    /// while that run is not known to be over (its fake lease never goes) and is OUT.
    #[test]
    fn a_stuck_host_takes_no_second_script_and_another_takes_over() {
        let d = tempfile::tempdir().unwrap();
        let scripts = [
            sc("big.sh", &["k1", "k2"], 100),
            sc("small.sh", &["k3"], 10),
        ];
        let ev = start(d.path(), &scripts);
        let (_hold, gate) = mpsc::channel::<()>();
        // B waits in its first run until A has started one: A always holds exactly one claim
        let (a_started, b_gate) = mpsc::channel::<()>();
        let a = fake("a", Some(gate), Some(a_started), &scripts);
        let b = fake("b", Some(b_gate), None, &scripts);
        let board = drive(&ev, d.path(), vec![a.clone(), b.clone()], quick()).unwrap();
        assert!(
            board
                .st
                .values()
                .all(|s| matches!(s, St::Done { host, .. } if host == "b")),
            "not_taken_over: {:?}",
            board.st
        );
        assert_eq!(a.runs.load(Ordering::SeqCst), 1, "stuck_host_took_another");
        assert_eq!(board.host("a"), HostSt::Out, "stuck_host_not_out");
        let (text, red) = merge(&Events::open(&ev).unwrap().all, d.path()).unwrap();
        assert!(!red, "{text}");
        assert!(
            text.contains("COUNT total=3 RAN=3 CACHED=0 BIT=3"),
            "{text}"
        );
        assert!(text.contains(" on a after 0 of "), "{text}");
    }

    /// M3: a run that comes back whole after its LOST is LATE; its host is FREE again and runs
    /// the script once more (DONE). Merge compares the two knife by knife: the same is fine, a
    /// late ledger with another result is red, never the green one picked.
    #[test]
    #[allow(clippy::disallowed_methods)] // test pacing only
    fn a_late_whole_run_is_compared_and_a_different_one_is_red() {
        let d = tempfile::tempdir().unwrap();
        let scripts = [sc("one.sh", &["k1", "k2"], 100)];
        let ev = start(d.path(), &scripts);
        let (open, gate) = mpsc::channel::<()>();
        let a = fake("a", Some(gate), None, &scripts);
        let opener = std::thread::spawn(move || {
            // the first run answers after its ttl; the second finds the gate closed and answers
            std::thread::park_timeout(Duration::from_millis(700));
            let _ = open.send(());
        });
        let t = Timing {
            ttl: Box::new(|_| Duration::from_millis(300)),
            recheck: Duration::from_millis(100),
            rechecks: 20,
        };
        drive(&ev, d.path(), vec![a], t).unwrap();
        opener.join().unwrap();
        let all = Events::open(&ev).unwrap().all;
        let late: Vec<&serde_json::Value> = all.iter().filter(|e| e["ev"] == "LATE").collect();
        assert_eq!(late.len(), 1, "no_late: {all:?}");
        let (text, red) = merge(&all, d.path()).unwrap();
        assert!(!red && text.contains("TWICE-SAME one.sh"), "{text}");
        let lid = late[0]["run_id"].as_str().unwrap();
        std::fs::write(
            d.path().join(format!("{lid}.ledger.jsonl")),
            ledger(&[("k1", "BIT"), ("k2", "SURVIVED")]),
        )
        .unwrap();
        let (text, red) = merge(&all, d.path()).unwrap();
        assert!(
            red && text.contains("PROBLEM TWICE-DIFFERENT one.sh") && text.contains("k2"),
            "{text}"
        );
    }

    /// M4: an events file whose DONE names another ledger sha: merge is red.
    #[test]
    fn merge_checks_the_ledger_against_the_done_event() {
        let d = tempfile::tempdir().unwrap();
        let scripts = [sc("one.sh", &["k1"], 10)];
        let ev = start(d.path(), &scripts);
        let b = fake("b", None, None, &scripts);
        drive(&ev, d.path(), vec![b], quick()).unwrap();
        let mut all = Events::open(&ev).unwrap().all;
        let (text, red) = merge(&all, d.path()).unwrap();
        assert!(!red, "{text}");
        for e in all.iter_mut().filter(|e| e["ev"] == "DONE") {
            e["ledger_sha"] = serde_json::Value::from("0".repeat(64));
        }
        let (text, red) = merge(&all, d.path()).unwrap();
        assert!(
            red && text.contains("PROBLEM SHA-MISMATCH one.sh"),
            "{text}"
        );
    }

    /// L2 / L3: a coordinator restarted on a claim it left open asks the host, writes RESUME,
    /// and the run goes on to the same merge.
    #[test]
    fn a_restart_resumes_an_open_claim() {
        let d = tempfile::tempdir().unwrap();
        let scripts = [sc("one.sh", &["k1"], 10), sc("two.sh", &["k2"], 5)];
        let ev = start(d.path(), &scripts);
        let mut e = Events::open(&ev).unwrap();
        e.push(
            serde_json::json!({"ev": "CLAIM", "script": "one.sh", "host": "b", "run_id": "old-1"}),
        )
        .unwrap();
        let b = fake("b", None, None, &scripts);
        *b.over.lock().unwrap() = true;
        drive(&ev, d.path(), vec![b], quick()).unwrap();
        let all = Events::open(&ev).unwrap().all;
        assert!(all.iter().any(|e| e["ev"] == "RESUME"), "no_resume");
        assert!(
            all.iter()
                .any(|e| e["ev"] == "LOST" && e["run_id"] == "old-1"),
            "open_claim_not_settled"
        );
        let (text, red) = merge(&all, d.path()).unwrap();
        assert!(
            !red && text.contains("resumed=1") && text.contains("BIT=2"),
            "{text}"
        );
    }

    #[test]
    fn a_claim_by_a_busy_host_is_refused() {
        let scripts = [sc("one.sh", &["k1"], 10), sc("two.sh", &["k2"], 5)];
        let ev = vec![
            plan_event(C, "p", &scripts),
            serde_json::json!({"ev": "CLAIM", "script": "one.sh", "host": "a", "run_id": "1"}),
            serde_json::json!({"ev": "CLAIM", "script": "two.sh", "host": "a", "run_id": "2"}),
        ];
        assert!(replay(&ev).unwrap_err().contains("not free"));
        let b = replay(&ev[..2]).unwrap();
        assert_eq!(next_for(&b, "a", "macos"), None, "busy_host_given_work");
        assert_eq!(next_for(&b, "b", "macos").as_deref(), Some("two.sh"));
    }

    #[test]
    fn quoting_keeps_spaces_and_quotes() {
        assert_eq!(sh_quote("C:/Users/a b/it's"), r"'C:/Users/a b/it'\''s'");
        assert!(!ONE.contains('\r'), "crlf");
    }
}
