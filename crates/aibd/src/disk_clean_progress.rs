//! `clean_scan`'s real progress (Andy 11-28 19:3x on n=55: 「磁碟清理空間 掃描時太久了，應該要有個真實的
//! 進度條」; IFACE-diskclean-progress-6770f-1128 r0, ebab8 19:41).
//!
//! - The scan says each step as it ends: every rule, every big place, the red level; the build
//!   caches' search also says each folder it looks in. Nothing is guessed or animated: a step is
//!   counted when it is done.
//! - `clean_scan_progress` reads it (built-in page only, as the scan); the page asks every 500 ms
//!   while it waits for `clean_scan`. `clean_scan` itself answers as before.
//! - One scan at a time: another `clean_scan` while one runs is `409 scan_running`.
//! - Each stage's time (`stage_ms`) is kept: the first scan after a swap measures where the time
//!   goes.
//! - The scan reaches its progress through [`on`] (this thread's); the patrol and the tests that
//!   scan without one say nothing.

use std::cell::Cell;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

/// The page act.
pub const KIND: &str = "clean_scan_progress";

/// The stages, in the order a scan goes through them (`build` and `rules` take turns as the
/// rules come).
pub const STAGES: [&str; 7] = ["start", "purge", "rules", "build", "big", "red", "done"];

struct Inner {
    scanning: bool,
    scan_no: u64,
    started_at: u64,
    stage: &'static str,
    stage_at: Option<Instant>,
    deadline: Duration,
    steps_done: u64,
    steps_total: u64,
    now: String,
    now_kind: &'static str,
    build_dirs: u64,
    stage_ms: Vec<(&'static str, u64)>,
}

/// One scan's progress, as the page reads it.
pub struct Progress(Mutex<Inner>);

impl Default for Progress {
    fn default() -> Self {
        Self::new()
    }
}

impl Progress {
    /// No scan yet (`idle`).
    pub const fn new() -> Self {
        Self(Mutex::new(fresh(false, 0, 0)))
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// A scan starts at `at` (unix seconds): `false` while another runs (`scan_running`).
    pub fn claim(&self, at: u64) -> bool {
        let mut g = self.lock();
        if g.scanning {
            return false;
        }
        let no = g.scan_no + 1;
        *g = fresh(true, no, at);
        true
    }

    /// The scan's steps, once they are known.
    pub fn total(&self, steps: u64) {
        self.lock().steps_total = steps;
    }

    /// The scan is now in `stage`, which ends by `deadline` at the latest (zero: none of its
    /// own). The stage before is timed.
    pub fn stage(&self, stage: &'static str, deadline: Duration) {
        let mut g = self.lock();
        if g.stage == stage {
            return;
        }
        close_stage(&mut g);
        g.stage = stage;
        g.stage_at = Some(Instant::now());
        g.deadline = deadline;
    }

    /// One step done; `now` is its fixed name (a rule id, a big place's key), never a path, and
    /// `kind` its closed code (a row's `why`, a big item's `what`, `red`), the one the page words.
    pub fn step(&self, now: &str, kind: &'static str) {
        let mut g = self.lock();
        g.steps_done += 1;
        g.now = now.to_owned();
        g.now_kind = kind;
    }

    /// The build caches' search looked in one more folder.
    pub fn dir_seen(&self) {
        self.lock().build_dirs += 1;
    }

    /// The scan ended (done or not): the last stage is timed, another may start.
    pub fn end(&self) {
        let mut g = self.lock();
        close_stage(&mut g);
        g.stage = "done";
        g.stage_at = None;
        g.deadline = Duration::ZERO;
        g.scanning = false;
    }

    /// What `clean_scan_progress` answers.
    pub fn json(&self) -> Value {
        let g = self.lock();
        let state = if g.scanning {
            "scanning"
        } else if g.scan_no == 0 {
            "idle"
        } else {
            "done"
        };
        let left = match g.stage_at {
            Some(at) if !g.deadline.is_zero() => g.deadline.saturating_sub(at.elapsed()).as_secs(),
            _ => 0,
        };
        let ms: serde_json::Map<String, Value> = g
            .stage_ms
            .iter()
            .map(|(s, m)| ((*s).to_owned(), json!(m)))
            .collect();
        json!({
            "state": state, "scan_no": g.scan_no, "started_at": g.started_at,
            "stage": g.stage, "steps_done": g.steps_done, "steps_total": g.steps_total,
            "now": g.now, "now_kind": g.now_kind, "build_dirs": g.build_dirs,
            "build_dirs_max": crate::disk_clean_dev::DIRS_MAX, "deadline_s": left,
            "stage_ms": ms,
        })
    }
}

const fn fresh(scanning: bool, scan_no: u64, started_at: u64) -> Inner {
    Inner {
        scanning,
        scan_no,
        started_at,
        stage: "",
        stage_at: None,
        deadline: Duration::ZERO,
        steps_done: 0,
        steps_total: 0,
        now: String::new(),
        now_kind: "",
        build_dirs: 0,
        stage_ms: Vec::new(),
    }
}

fn close_stage(g: &mut Inner) {
    let (Some(at), stage) = (g.stage_at, g.stage) else {
        return;
    };
    let ms = u64::try_from(at.elapsed().as_millis()).unwrap_or(u64::MAX);
    match g.stage_ms.iter_mut().find(|(s, _)| *s == stage) {
        Some((_, m)) => *m = m.saturating_add(ms),
        None => g.stage_ms.push((stage, ms)),
    }
}

/// The progress the page reads.
pub static SCAN: Progress = Progress::new();

/// `p` claimed for one scan ([`claim`]): it ends however the scan ends, a panic too.
pub struct Claimed(&'static Progress);

impl Claimed {
    /// The progress claimed.
    pub fn progress(&self) -> &'static Progress {
        self.0
    }
}

impl Drop for Claimed {
    fn drop(&mut self) {
        self.0.end();
    }
}

/// A scan of `p` starting at `at`, in stage `start` (the processes and snapshots are read);
/// `None` while another runs (`scan_running`).
pub fn claim(p: &'static Progress, at: u64) -> Option<Claimed> {
    if !p.claim(at) {
        return None;
    }
    p.stage("start", Duration::ZERO);
    Some(Claimed(p))
}

thread_local! {
    static CURRENT: Cell<Option<&'static Progress>> = const { Cell::new(None) };
}

/// While the guard lives, the scan on this thread says its steps to `p`.
pub fn on(p: &'static Progress) -> On {
    On(CURRENT.with(|c| c.replace(Some(p))))
}

/// [`on`]'s guard: the thread is back as it was when it drops.
pub struct On(Option<&'static Progress>);

impl Drop for On {
    fn drop(&mut self) {
        CURRENT.with(|c| c.set(self.0));
    }
}

/// `f` with this thread's progress, when there is one.
pub fn with(f: impl FnOnce(&Progress)) {
    if let Some(p) = CURRENT.with(Cell::get) {
        f(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// IFACE-diskclean-progress r0: idle before any scan; a step counts when done; one scan at
    /// a time; each stage timed once it ends, a stage met again adds to its time.
    #[test]
    fn a_scan_says_each_step_and_only_one_runs() {
        let p = Progress::new();
        assert_eq!(p.json()["state"], "idle");
        assert!(p.claim(100));
        assert!(!p.claim(101), "reason: two_scans_at_once");
        p.total(3);
        p.stage("rules", Duration::ZERO);
        p.step("caches", "app_cache");
        p.stage("build", Duration::from_secs(90));
        p.dir_seen();
        p.dir_seen();
        let v = p.json();
        assert_eq!(v["state"], "scanning");
        assert_eq!(v["scan_no"], 1);
        assert_eq!(v["started_at"], 100);
        assert_eq!(v["stage"], "build");
        assert_eq!(v["steps_done"], 1, "reason: step_not_counted");
        assert_eq!(v["steps_total"], 3);
        assert_eq!(v["now"], "caches");
        assert_eq!(v["now_kind"], "app_cache");
        assert_eq!(v["build_dirs"], 2);
        assert!(v["deadline_s"].as_u64().unwrap() <= 90 && v["deadline_s"].as_u64().unwrap() >= 89);
        assert!(
            v["stage_ms"].get("rules").is_some(),
            "reason: stage_not_timed"
        );
        assert!(
            v["stage_ms"].get("build").is_none(),
            "reason: open_stage_timed"
        );
        p.step("build", "build_cache");
        p.stage("rules", Duration::ZERO);
        p.step("logs", "log");
        p.end();
        let v = p.json();
        assert_eq!(v["state"], "done");
        assert_eq!(v["stage"], "done");
        assert_eq!(v["steps_done"], 3);
        assert_eq!(v["deadline_s"], 0);
        assert_eq!(
            v["stage_ms"].as_object().unwrap().len(),
            2,
            "reason: stage_twice {v}"
        );
        assert!(p.claim(200), "reason: ended_scan_still_running");
        let v = p.json();
        assert_eq!(v["scan_no"], 2);
        assert_eq!(v["steps_done"], 0, "reason: old_steps_kept");
        assert_eq!(v["build_dirs"], 0);
    }

    /// IFACE-diskclean-progress r1: the three shared fixtures (the page's tests read the same
    /// file) have exactly the fields aibd sends, in each state.
    #[test]
    fn the_fixtures_have_the_fields_aibd_sends() {
        let f: Value =
            serde_json::from_str(include_str!("disk_clean_progress.fixtures.json")).expect("json");
        let p = Progress::new();
        let keys = |v: &Value| {
            let mut k: Vec<String> = v.as_object().expect("object").keys().cloned().collect();
            k.sort();
            k
        };
        let idle = p.json();
        assert_eq!(keys(&f["idle"]), keys(&idle), "reason: fixture_fields");
        assert!(p.claim(1));
        p.total(2);
        p.stage("build", Duration::from_secs(90));
        assert_eq!(keys(&f["scanning"]), keys(&p.json()));
        p.step("dev-build", "build_cache");
        p.end();
        assert_eq!(keys(&f["done"]), keys(&p.json()));
        for (state, v) in [
            ("idle", &f["idle"]),
            ("scanning", &f["scanning"]),
            ("done", &f["done"]),
        ] {
            assert_eq!(v["state"], state);
            assert!(STAGES.contains(&v["stage"].as_str().unwrap()) || v["stage"] == "");
        }
        assert_eq!(idle["build_dirs_max"], f["idle"]["build_dirs_max"]);
    }

    /// A claimed scan ends when its claim drops, a panic too; while it runs another is refused.
    #[test]
    fn a_claimed_scan_ends_however_it_ends() {
        static P: Progress = Progress::new();
        let c = claim(&P, 5).expect("first");
        assert_eq!(P.json()["stage"], "start");
        assert!(claim(&P, 6).is_none(), "reason: second_claim");
        drop(c);
        assert_eq!(P.json()["state"], "done");
        let _ = std::panic::catch_unwind(|| {
            let _c = claim(&P, 7).expect("again");
            panic!("scan");
        });
        assert_eq!(P.json()["state"], "done", "reason: panic_left_scanning");
        assert!(claim(&P, 8).is_some());
    }

    /// Steps said outside a scan of this thread go nowhere; inside, to its progress only.
    #[test]
    fn steps_reach_this_thread_s_progress_only() {
        static P: Progress = Progress::new();
        with(|p| p.step("nowhere", "log"));
        {
            let _on = on(&P);
            with(|p| p.step("here", "log"));
            std::thread::spawn(|| with(|p| p.step("other_thread", "log")))
                .join()
                .unwrap();
        }
        with(|p| p.step("after", "log"));
        let v = P.json();
        assert_eq!(v["now"], "here");
        assert_eq!(v["steps_done"], 1, "reason: step_reached_elsewhere {v}");
    }
}
