//! Time-saving ledger v2 (DESIGN-pv22-three-plugins-001c4-1215 T3; 9ad07 12-18: "how much each of
//! the three really saves"). The three savers write their own kind of line, and only that kind:
//! - `reuse` (shadow resume): a BIT taken from an earlier run, and whether a spot check agreed;
//! - `stop` (pre-check): a knife not run, or cut short, and the seconds that saved;
//! - `plan` (fleet): one host's share, predicted and taken.
//!
//! **Honest numbers.** A second figure is `Some` only when it was measured. When no earlier timing
//! is known it is `None`, and the page says 「未驗 / 沒有紀錄」, never 0 or 100%. A saving that was
//! measured (`saved_conf_s`) is kept apart from one that was estimated from an earlier run
//! (`saved_est_s`).
//!
//! The lines go to `<ledger>.v2.jsonl` next to the run's ledger, not into it: the fleet merge
//! takes every line of a ledger as one knife (one line each, all knives), and a `stop` line there
//! would be counted as a knife. Each line is flushed as it is written. Common fields: `v: 2`,
//! `kind`, `ts`, `run_id`, `host`, `uid`.

use std::io::Write;
use std::path::{Path, PathBuf};

/// The v2 file of a run's ledger.
pub fn v2_path(ledger: &Path) -> PathBuf {
    let mut s = ledger.as_os_str().to_owned();
    s.push(".v2.jsonl");
    PathBuf::from(s)
}

/// Seconds rounded to 0.01, or null when not known.
fn secs(v: Option<f64>) -> serde_json::Value {
    v.map_or(serde_json::Value::Null, |s| {
        serde_json::json!((s * 100.0).round() / 100.0)
    })
}

/// Why the pre-check stopped a knife (T3 `reason`, `class`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    /// the knife's command is red before the knife: its knives are not run (class 1)
    BaselineRed,
    /// the anchor is not in the file exactly once: nothing is built (class 3)
    Anchor,
    /// the mutant does not build: the tests never ran (class 2)
    MutantNoBuild,
}

impl StopReason {
    pub fn word(self) -> &'static str {
        match self {
            StopReason::BaselineRed => "baseline_red",
            StopReason::Anchor => "anchor",
            StopReason::MutantNoBuild => "mutant_no_build",
        }
    }
    pub fn class(self) -> u8 {
        match self {
            StopReason::BaselineRed => 1,
            StopReason::MutantNoBuild => 2,
            StopReason::Anchor => 3,
        }
    }
}

/// One `stop` line.
#[derive(Debug, Clone, PartialEq)]
pub struct Stop {
    pub uid: String,
    pub knife: String,
    pub reason: StopReason,
    /// estimated from this knife's last timing in the ledger; None = no timing known
    pub saved_est_s: Option<f64>,
    /// measured in this run; None = not measured
    pub saved_conf_s: Option<f64>,
}

/// One `plan` line: a host's share of a fleet run.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub cell: String,
    pub knives: usize,
    pub pred_s: Option<f64>,
    pub actual_s: Option<f64>,
    pub queue_wait_s: Option<f64>,
    /// epoch seconds: when its first knife started, when its last ended (from the rows)
    pub first_start: Option<u64>,
    pub last_end: Option<u64>,
}

/// One `reuse` line: a BIT taken from an earlier run; `audit` is `none` until a spot check ran
/// it again (`match` / `mismatch`).
#[derive(Debug, Clone, PartialEq)]
pub struct Reuse {
    pub uid: String,
    pub knife: String,
    pub from_run: String,
    pub prev_secs: Option<f64>,
    pub audit: &'static str,
    /// epoch seconds of the run that reused it (not when the knife first ran: the page counts
    /// a saving on the day it was made)
    pub reused_at: Option<u64>,
}

/// What a line holds, kind by kind. Sealed: only the three kinds here.
pub trait Kind: private::Sealed {
    const KIND: &'static str;
    fn fields(&self) -> serde_json::Map<String, serde_json::Value>;
}

mod private {
    pub trait Sealed {}
    impl Sealed for super::Stop {}
    impl Sealed for super::Plan {}
    impl Sealed for super::Reuse {}
}

impl Kind for Stop {
    const KIND: &'static str = "stop";
    fn fields(&self) -> serde_json::Map<String, serde_json::Value> {
        let v = serde_json::json!({"uid": self.uid, "knife": self.knife,
            "reason": self.reason.word(), "class": self.reason.class(),
            "saved_est_s": secs(self.saved_est_s), "saved_conf_s": secs(self.saved_conf_s)});
        v.as_object().cloned().unwrap_or_default()
    }
}

impl Kind for Plan {
    const KIND: &'static str = "plan";
    fn fields(&self) -> serde_json::Map<String, serde_json::Value> {
        let v = serde_json::json!({"uid": self.cell, "cell": self.cell, "knives": self.knives,
            "pred_s": secs(self.pred_s), "actual_s": secs(self.actual_s),
            "queue_wait_s": secs(self.queue_wait_s),
            "first_start": self.first_start, "last_end": self.last_end});
        v.as_object().cloned().unwrap_or_default()
    }
}

impl Kind for Reuse {
    const KIND: &'static str = "reuse";
    fn fields(&self) -> serde_json::Map<String, serde_json::Value> {
        let v = serde_json::json!({"uid": self.uid, "knife": self.knife,
            "from_run": self.from_run, "prev_secs": secs(self.prev_secs), "audit": self.audit,
            "reused_at": self.reused_at});
        v.as_object().cloned().unwrap_or_default()
    }
}

/// A writer of one kind only (T3: the pre-check cannot write a `reuse` line; LG1).
pub struct Writer<K: Kind> {
    path: PathBuf,
    run_id: String,
    host: String,
    _k: std::marker::PhantomData<K>,
}

impl<K: Kind> Writer<K> {
    pub fn new(path: PathBuf, run_id: &str, host: &str) -> Self {
        Self {
            path,
            run_id: run_id.to_owned(),
            host: host.to_owned(),
            _k: std::marker::PhantomData,
        }
    }

    /// The line as written (for tests and the run's own log).
    pub fn line(&self, row: &K, ts: u64) -> String {
        let mut m = serde_json::Map::new();
        m.insert("v".into(), serde_json::json!(2));
        m.insert("kind".into(), serde_json::json!(K::KIND));
        m.insert("ts".into(), serde_json::json!(ts));
        m.insert("run_id".into(), serde_json::json!(self.run_id));
        m.insert("host".into(), serde_json::json!(self.host));
        m.extend(row.fields());
        serde_json::Value::Object(m).to_string()
    }

    /// Append one line and flush it. A line that cannot be written is said, not fatal: the
    /// ledger saves time, it never decides a knife.
    pub fn write(&self, row: &K) {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let line = self.line(row, ts);
        let r = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .and_then(|mut f| {
                writeln!(f, "{line}")?;
                f.flush()
            });
        if let Err(e) = r {
            eprintln!("ledger v2: {} not written: {e}", self.path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_writes_its_own_line_and_unknown_seconds_stay_null() {
        let t = tempfile::tempdir().unwrap();
        let p = v2_path(&t.path().join("a.ledger.jsonl"));
        assert!(p.to_string_lossy().ends_with("a.ledger.jsonl.v2.jsonl"));
        let w: Writer<Stop> = Writer::new(p.clone(), "r1", "lin");
        w.write(&Stop {
            uid: "u#1".into(),
            knife: "k1".into(),
            reason: StopReason::Anchor,
            saved_est_s: None,
            saved_conf_s: None,
        });
        let w2: Writer<Plan> = Writer::new(p.clone(), "r1", "lin");
        w2.write(&Plan {
            cell: "lin".into(),
            knives: 3,
            pred_s: Some(10.0),
            actual_s: Some(12.345),
            queue_wait_s: None,
            first_start: Some(100),
            last_end: None,
        });
        let rows: Vec<serde_json::Value> = std::fs::read_to_string(&p)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(rows.len(), 2, "reason: lines");
        assert_eq!(rows[0]["kind"], "stop", "reason: kind");
        assert_eq!(rows[0]["class"], 3, "reason: class");
        assert!(
            rows[0]["saved_est_s"].is_null(),
            "reason: unknown_written_as_number"
        );
        assert_eq!(rows[1]["actual_s"], 12.35, "reason: secs");
        assert_eq!(rows[1]["v"], 2, "reason: v");
        assert_eq!(rows[1]["first_start"], 100, "reason: start");
        assert!(rows[1]["last_end"].is_null(), "reason: end_made_up");
    }
}
