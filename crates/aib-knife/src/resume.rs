//! Per-knife JSONL timing ledger, 5-state tree-hash resume, fail-first ordering,
//! and cross-script baseline deduplication (PV22 P0 #1, #2, #12).
//!
//! Safety invariants:
//! - Red outcomes (`SURVIVED`, `NOT-FALLEN`, `NOT-RUN`, `TIMEOUT`) are NEVER reused.
//! - Reuse requires exact `tree_hash` match (script + knife spec + the WHOLE tree under test:
//!   the commit's git tree, or every file of a working tree) AND age within TTL (default 14
//!   days). A test reads more than its target's crate (a page knife cuts `apps/web` and is
//!   judged by `crates/aibd`), so a hash of one crate is not enough (001c4 12-16, 9ad07 M1).
//! - A green baseline is never carried to another run, and inside a run only for
//!   [`BASELINE_FRESH_SECS`]: a test can be red at some hours alone (ws-static after 23:00,
//!   001c4 12-16, 9ad07 M2). There is no baseline file.
//! - **The ledger saves time; it is not evidence** (afb95 N3, 12-16). It is a file the same
//!   user (and any AI running as that user) can write, and the tree hash is a public recipe:
//!   a `status: BIT` line is easy to forge. A BIT taken from it is counted apart as `reused`
//!   (each script's line and the closing line say `reused=<n>`, and a script that is all bit
//!   with some reused says `ALL-BIT(reused n)`); a knife receipt for a merge or a swap counts
//!   only with `reused=0`, or with `AIB_KNIFE_TREE_CACHE=off` (DEV-RULES R18).
//! - Every executed knife flushes one JSONL record immediately so a timeout or kill
//!   preserves all previously completed knives for instant breakpoint resume.
//! - Controlled by independent Kill Switch env vars:
//!   - `AIB_KNIFE_TREE_CACHE=on|off`
//!   - `AIB_KNIFE_BASELINE_ONCE=on|off`
//!   - `AIB_KNIFE_FAIL_FIRST=on|off`

use crate::spec::Knife;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

const DEFAULT_TTL_DAYS: u64 = 14;

/// How long, inside one run, a green baseline of a command on a tree stands for the next knife
/// of that command (9ad07 M2): long enough for the knives of one script, short of an hour.
pub const BASELINE_FRESH_SECS: u64 = 600;

#[derive(Debug, Clone)]
pub struct ResumeConfig {
    pub tree_cache_on: bool,
    pub baseline_once_on: bool,
    pub fail_first_on: bool,
    pub ledger_path: Option<PathBuf>,
    pub progress_path: Option<PathBuf>,
    pub run_id: Option<String>,
    pub shard_total: Option<usize>,
    pub ttl_secs: u64,
}

impl ResumeConfig {
    pub fn from_env() -> Self {
        let is_on = |k: &str| {
            std::env::var(k).ok().is_some_and(|v| {
                matches!(v.trim().to_ascii_lowercase().as_str(), "on" | "1" | "true")
            })
        };
        let ledger_path = std::env::var("AIB_KNIFE_LEDGER_FILE")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from);
        if std::env::var("AIB_KNIFE_BASELINE_CACHE_FILE").is_ok_and(|s| !s.trim().is_empty()) {
            println!("note: AIB_KNIFE_BASELINE_CACHE_FILE is not read: a green baseline is never carried to another run");
        }
        let progress_path = std::env::var("AIB_KNIFE_PROGRESS_FILE")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                ledger_path
                    .as_ref()
                    .and_then(|p| p.parent())
                    .map(|dir| dir.join("latest-progress.json"))
            });
        let run_id = std::env::var("AIB_KNIFE_RUN_ID")
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        let shard_total = std::env::var("AIB_KNIFE_SHARD_TOTAL")
            .ok()
            .and_then(|s| s.trim().parse::<usize>().ok())
            .filter(|&n| n > 0);
        let ttl_days = std::env::var("AIB_KNIFE_CACHE_TTL_DAYS")
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok())
            .filter(|&d| d > 0)
            .unwrap_or(DEFAULT_TTL_DAYS);
        Self {
            tree_cache_on: is_on("AIB_KNIFE_TREE_CACHE"),
            baseline_once_on: is_on("AIB_KNIFE_BASELINE_ONCE"),
            fail_first_on: is_on("AIB_KNIFE_FAIL_FIRST"),
            ledger_path,
            progress_path,
            run_id,
            shard_total,
            ttl_secs: ttl_days.saturating_mul(86_400),
        }
    }

    /// The switches as they are in this run, for the receipt (9ad07 12-16: printed, not assumed).
    pub fn describe(&self) -> String {
        let on = |b: bool| if b { "on" } else { "off" };
        format!(
            "RESUME-CONFIG tree_cache={} baseline_once={} fail_first={} ledger={} progress={}",
            on(self.tree_cache_on),
            on(self.baseline_once_on),
            on(self.fail_first_on),
            if self.ledger_path.is_some() {
                "set"
            } else {
                "unset"
            },
            if self.progress_path.is_some() {
                "set"
            } else {
                "unset"
            },
        )
    }

    pub fn is_active(&self) -> bool {
        self.tree_cache_on
            || self.baseline_once_on
            || self.ledger_path.is_some()
            || self.progress_path.is_some()
    }
}

/// Shorten long knife names (default 24 chars) keeping both prefix and suffix so similar tests stay distinct.
pub fn short_knife_name(name: &str, max_chars: usize) -> String {
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= max_chars || max_chars < 6 {
        return name.to_owned();
    }
    let tail = (max_chars / 3).max(4);
    let head = max_chars.saturating_sub(tail + 1);
    let h: String = chars[..head].iter().collect();
    let t: String = chars[chars.len() - tail..].iter().collect();
    format!("{h}…{t}")
}

#[derive(Debug, Clone, PartialEq)]
pub enum ResumeState {
    BitReusable { prev_secs: f64 },
    FailMustRerun,
    TimeoutBreakpoint,
    DepMustRerun,
    ExpiredMustRerun,
    NewKnife,
}

impl ResumeState {
    pub fn priority_rank(&self) -> u8 {
        match self {
            Self::FailMustRerun => 0,
            Self::TimeoutBreakpoint => 1,
            Self::DepMustRerun => 2,
            Self::ExpiredMustRerun => 3,
            Self::NewKnife => 4,
            Self::BitReusable { .. } => 5,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::BitReusable { .. } => "BIT_REUSABLE",
            Self::FailMustRerun => "FAIL_RERUN",
            Self::TimeoutBreakpoint => "TIMEOUT_BREAKPOINT",
            Self::DepMustRerun => "DEP_RERUN",
            Self::ExpiredMustRerun => "EXPIRED_RERUN",
            Self::NewKnife => "NEW",
        }
    }
}

#[derive(Debug, Clone)]
pub struct LedgerEntry {
    pub knife_uid: String,
    pub status: String,
    pub tree_hash: String,
    pub total_secs: f64,
    pub finished_at: u64,
}

#[derive(Debug, Default, Clone)]
pub struct ResumeStats {
    pub total: usize,
    pub reused_bit: usize,
    pub ran: usize,
    pub failed: usize,
    pub baseline_saved: usize,
    pub clock_saved_secs: f64,
    pub last_bit_uid: Option<String>,
    pub last_bit_name: Option<String>,
    pub last_bit_epoch: u64,
    pub resume_from_uid: Option<String>,
    pub resume_from_name: Option<String>,
}

#[derive(Debug, Clone)]
struct InFlightKnife {
    uid: String,
    knife_name: String,
    crate_key: String,
    tree_hash: String,
}

pub struct ResumeLedger {
    pub cfg: ResumeConfig,
    script_label: String,
    shard_done_offset: usize,
    entries: HashMap<String, LedgerEntry>,
    /// What is under test ([`hash_whole_tree`], or a commit's git tree); empty: not known, and
    /// then nothing is reused.
    tree_id: String,
    /// Green baselines of this run: key -> when (epoch secs). Never read from or written to a file.
    baseline_done: Arc<Mutex<HashMap<String, u64>>>,
    in_flight: Mutex<Option<InFlightKnife>>,
    write_lock: Mutex<()>,
    pub stats: Mutex<ResumeStats>,
}

fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn hex_digest(h: Sha256) -> String {
    let bytes = h.finalize();
    let mut out = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Extract crate directory key (e.g. `crates/aibd`) from a repo-relative target path.
pub fn crate_key_for(rel_file: &str) -> String {
    let norm = rel_file.replace('\\', "/");
    let parts: Vec<&str> = norm.split('/').collect();
    if parts.len() >= 2 && parts[0] == "crates" {
        format!("crates/{}", parts[1])
    } else if !parts.is_empty() {
        parts[0].to_owned()
    } else {
        "root".to_owned()
    }
}

/// Stable unique knife identifier across commits & shards.
pub fn knife_uid(script_label: &str, k: &Knife, idx: usize) -> String {
    let clean_name = k.name.trim();
    if clean_name.is_empty() {
        format!("{script_label}::k{:03}", idx + 1)
    } else {
        format!("{script_label}::{clean_name}#{:03}", idx + 1)
    }
}

/// Every file of the tree at `root`, by path and bytes, in a fixed order: what a knife's test can
/// read, whichever crate it is in. `.git`, `target` and `node_modules` are not the tree;
/// a symlink is hashed by where it points, never followed. Keep the ledger outside `root`.
///
/// Empty (the tree is not known, and then nothing is reused) when the root cannot be resolved
/// or any symlink in it resolves outside the root or not at all (afb95 N2, 12-16): what such a
/// link points at can change while the hash stays the same, and a BIT would then be reused on
/// a tree it never bit on. A link that stays inside the root is still hashed by its path only;
/// what it points at is hashed where it lies.
pub fn hash_whole_tree(root: &Path) -> String {
    /// `Err(())`: a symlink resolves outside `croot` or not at all; stop, the tree is not known.
    fn walk(root: &Path, croot: &Path, dir: &Path, h: &mut Sha256) -> Result<(), ()> {
        let Ok(rd) = fs::read_dir(dir) else {
            h.update(b"D?");
            return Ok(());
        };
        let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|x| x.path())).collect();
        entries.sort();
        for p in entries {
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if matches!(name, ".git" | "target" | "node_modules") {
                continue;
            }
            let rel = p
                .strip_prefix(root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            let Ok(md) = fs::symlink_metadata(&p) else {
                continue;
            };
            if md.file_type().is_symlink() {
                match fs::canonicalize(&p) {
                    Ok(t) if t.starts_with(croot) => {}
                    _ => return Err(()),
                }
                h.update(b"L:");
                h.update(rel.as_bytes());
                h.update(b"\0");
                if let Ok(t) = fs::read_link(&p) {
                    h.update(t.to_string_lossy().as_bytes());
                }
                h.update(b"\n");
            } else if md.is_dir() {
                walk(root, croot, &p, h)?;
            } else if md.is_file() {
                h.update(b"F:");
                h.update(rel.as_bytes());
                h.update(b"\0");
                match fs::read(&p) {
                    Ok(bytes) => h.update(&bytes),
                    Err(_) => h.update(b"\0unreadable"),
                }
                h.update(b"\n");
            }
        }
        Ok(())
    }
    let Ok(croot) = fs::canonicalize(root) else {
        return String::new();
    };
    let mut h = Sha256::new();
    match walk(root, &croot, root, &mut h) {
        Ok(()) => format!("fs:{}", hex_digest(h)),
        Err(()) => String::new(),
    }
}

impl ResumeLedger {
    pub fn open(cfg: ResumeConfig, script_label: String) -> Self {
        let mut entries = HashMap::new();
        if let Some(p) = &cfg.ledger_path {
            if let Ok(txt) = fs::read_to_string(p) {
                for line in txt.lines() {
                    let line = line.trim();
                    if line.is_empty() {
                        continue;
                    }
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(line) {
                        if let (Some(uid), Some(status), Some(tree_hash)) = (
                            v.get("knife_uid").and_then(|x| x.as_str()),
                            v.get("status").and_then(|x| x.as_str()),
                            v.get("tree_hash").and_then(|x| x.as_str()),
                        ) {
                            let total_secs =
                                v.get("total_secs").and_then(|x| x.as_f64()).unwrap_or(0.0);
                            let finished_at =
                                v.get("finished_at").and_then(|x| x.as_u64()).unwrap_or(0);
                            entries.insert(
                                uid.to_owned(),
                                LedgerEntry {
                                    knife_uid: uid.to_owned(),
                                    status: status.to_owned(),
                                    tree_hash: tree_hash.to_owned(),
                                    total_secs,
                                    finished_at,
                                },
                            );
                        }
                    }
                }
            }
        }

        let mut shard_done_offset = 0usize;
        if let (Some(pp), Some(rid)) = (&cfg.progress_path, &cfg.run_id) {
            if let Ok(bytes) = fs::read(pp) {
                if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                    if v.get("run_id").and_then(|x| x.as_str()) == Some(rid.as_str()) {
                        shard_done_offset =
                            v.get("done_knives").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
                    }
                }
            }
        }

        Self {
            cfg,
            script_label,
            shard_done_offset,
            entries,
            tree_id: String::new(),
            baseline_done: Arc::new(Mutex::new(HashMap::new())),
            in_flight: Mutex::new(None),
            write_lock: Mutex::new(()),
            stats: Mutex::new(ResumeStats::default()),
        }
    }

    /// The tree under test, as [`hash_whole_tree`] or `git-tree:<id>` names it; empty is "not
    /// known" and then no BIT is reused.
    pub fn on_tree(mut self, tree_id: String) -> Self {
        self.tree_id = tree_id;
        self
    }

    /// The green baselines of `other`, the same run (one `aib-knife run` over many scripts).
    pub fn sharing_baselines(mut self, other: &ResumeLedger) -> Self {
        self.baseline_done = other.baseline_done.clone();
        self
    }

    /// The knife on the whole tree under test: empty when the tree is not known.
    pub fn knife_tree_hash(&self, k: &Knife) -> String {
        if self.tree_id.is_empty() {
            return String::new();
        }
        let mut h = Sha256::new();
        h.update(b"V2\0");
        h.update(self.tree_id.as_bytes());
        h.update(b"\0");
        h.update(k.file.as_bytes());
        h.update(b"\0");
        h.update(k.old.as_bytes());
        h.update(b"\0");
        h.update(k.new.as_bytes());
        h.update(b"\0");
        for c in &k.cmd {
            h.update(c.as_bytes());
            h.update(b"\x1f");
        }
        h.update(k.expect_fail.as_bytes());
        h.update(b"\x1e");
        hex_digest(h)
    }

    pub fn classify(&self, uid: &str, current_hash: &str) -> ResumeState {
        let Some(prev) = self.entries.get(uid) else {
            return ResumeState::NewKnife;
        };
        match prev.status.as_str() {
            "BIT" => {
                if current_hash.is_empty() || prev.tree_hash != current_hash {
                    ResumeState::DepMustRerun
                } else {
                    let age = now_epoch_secs().saturating_sub(prev.finished_at);
                    if age > self.cfg.ttl_secs {
                        ResumeState::ExpiredMustRerun
                    } else if self.cfg.tree_cache_on {
                        ResumeState::BitReusable {
                            prev_secs: prev.total_secs,
                        }
                    } else {
                        ResumeState::NewKnife
                    }
                }
            }
            "TIMEOUT" => ResumeState::TimeoutBreakpoint,
            _ => ResumeState::FailMustRerun,
        }
    }

    /// One command on the tree under test; empty (never deduplicated) when the tree is not known.
    pub fn baseline_key(&self, cmd: &[String]) -> String {
        if self.tree_id.is_empty() {
            return String::new();
        }
        let mut h = Sha256::new();
        h.update(self.tree_id.as_bytes());
        h.update(b"\0");
        for part in cmd {
            h.update(part.as_bytes());
            h.update(b"\x1f");
        }
        hex_digest(h)
    }

    pub fn is_baseline_cached(&self, bkey: &str) -> bool {
        self.is_baseline_cached_at(bkey, now_epoch_secs())
    }

    /// Green in this run, at most [`BASELINE_FRESH_SECS`] before `now`.
    pub fn is_baseline_cached_at(&self, bkey: &str, now: u64) -> bool {
        if !self.cfg.baseline_once_on || bkey.is_empty() {
            return false;
        }
        let g = self.baseline_done.lock().unwrap_or_else(|e| e.into_inner());
        g.get(bkey)
            .is_some_and(|&at| now.saturating_sub(at) <= BASELINE_FRESH_SECS)
    }

    pub fn mark_baseline_ok(&self, bkey: &str) {
        self.mark_baseline_ok_at(bkey, now_epoch_secs());
    }

    /// In memory only: the next run runs its baselines again.
    pub fn mark_baseline_ok_at(&self, bkey: &str, now: u64) {
        if !self.cfg.baseline_once_on || bkey.is_empty() {
            return;
        }
        let mut g = self.baseline_done.lock().unwrap_or_else(|e| e.into_inner());
        g.insert(bkey.to_owned(), now);
    }

    /// This knife's last timing in the ledger read at the start; None = no timing known.
    pub fn prev_secs(&self, uid: &str) -> Option<f64> {
        self.entries
            .get(uid)
            .map(|e| e.total_secs)
            .filter(|s| *s > 0.0)
    }

    /// Ledger v2 (`crate::ledger`): one `stop` line next to the ledger, when there is a ledger.
    /// `saved_est_s` comes from `est`, `saved_conf_s` from `conf` (None = not known).
    pub fn record_stop(
        &self,
        uid: &str,
        knife_name: &str,
        reason: crate::ledger::StopReason,
        est: Option<f64>,
        conf: Option<f64>,
    ) {
        let Some(p) = &self.cfg.ledger_path else {
            return;
        };
        let w: crate::ledger::Writer<crate::ledger::Stop> = crate::ledger::Writer::new(
            crate::ledger::v2_path(p),
            self.cfg.run_id.as_deref().unwrap_or(""),
            &self.script_label,
        );
        let _wg = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
        w.write(&crate::ledger::Stop {
            uid: uid.to_owned(),
            knife: knife_name.to_owned(),
            reason,
            saved_est_s: est,
            saved_conf_s: conf,
        });
    }

    pub fn record_reused(&self, uid: &str, knife_name: &str, prev_secs: f64) {
        let now = now_epoch_secs();
        {
            let mut s = self.stats.lock().unwrap_or_else(|e| e.into_inner());
            s.reused_bit += 1;
            s.clock_saved_secs += prev_secs;
            s.last_bit_uid = Some(uid.to_owned());
            s.last_bit_name = Some(knife_name.to_owned());
            s.last_bit_epoch = now;
        }
        self.write_progress_snapshot();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_result(
        &self,
        uid: &str,
        knife_name: &str,
        crate_key: &str,
        baseline_secs: f64,
        mutate_secs: f64,
        status: &str,
        tree_hash: &str,
    ) {
        self.record_result_failed(
            uid,
            knife_name,
            crate_key,
            baseline_secs,
            mutate_secs,
            status,
            tree_hash,
            &[],
        );
    }

    /// [`Self::record_result`] with what the run said failed: the test names of a cargo knife,
    /// the `reason:` names of a page knife. Kept in the row as `failed` so a receipt can hold
    /// each bite against the reason its knife expects, without the run's `.out` (9ad07 12-18).
    #[allow(clippy::too_many_arguments)]
    pub fn record_result_failed(
        &self,
        uid: &str,
        knife_name: &str,
        crate_key: &str,
        baseline_secs: f64,
        mutate_secs: f64,
        status: &str,
        tree_hash: &str,
        failed: &[String],
    ) {
        let (kept, dropped) = ledger_failed(failed);
        let total_secs = baseline_secs + mutate_secs;
        let finished_at = now_epoch_secs();
        {
            let mut s = self.stats.lock().unwrap_or_else(|e| e.into_inner());
            s.ran += 1;
            if status == "BIT" {
                s.last_bit_uid = Some(uid.to_owned());
                s.last_bit_name = Some(knife_name.to_owned());
                s.last_bit_epoch = finished_at;
            } else {
                s.failed += 1;
                if s.resume_from_uid.is_none() {
                    s.resume_from_uid = Some(uid.to_owned());
                    s.resume_from_name = Some(knife_name.to_owned());
                }
            }
        }
        if let Some(p) = &self.cfg.ledger_path {
            let row = serde_json::json!({
                "knife_uid": uid,
                "script": self.script_label,
                "knife": knife_name,
                "crate": crate_key,
                "baseline_secs": (baseline_secs * 100.0).round() / 100.0,
                "mutate_secs": (mutate_secs * 100.0).round() / 100.0,
                "total_secs": (total_secs * 100.0).round() / 100.0,
                "status": status,
                "tree_hash": tree_hash,
                "finished_at": finished_at,
                "failed": kept,
                "failed_dropped": dropped,
            });
            let _wg = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(parent) = p.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(p) {
                let _ = writeln!(f, "{row}");
                let _ = f.flush();
            }
        }
        self.write_progress_snapshot();
    }

    pub fn set_in_flight(&self, uid: &str, knife_name: &str, crate_key: &str, tree_hash: &str) {
        let mut g = self.in_flight.lock().unwrap_or_else(|e| e.into_inner());
        *g = Some(InFlightKnife {
            uid: uid.to_owned(),
            knife_name: knife_name.to_owned(),
            crate_key: crate_key.to_owned(),
            tree_hash: tree_hash.to_owned(),
        });
    }

    pub fn clear_in_flight(&self) {
        let mut g = self.in_flight.lock().unwrap_or_else(|e| e.into_inner());
        *g = None;
    }

    /// On SIGTERM/SIGINT stop, persist the currently running knife as TIMEOUT so Fail-First hits it first.
    pub fn record_in_flight_timeout(&self, elapsed_secs: f64) {
        let maybe = {
            let mut g = self.in_flight.lock().unwrap_or_else(|e| e.into_inner());
            g.take()
        };
        if let Some(f) = maybe {
            self.record_result(
                &f.uid,
                &f.knife_name,
                &f.crate_key,
                0.0,
                elapsed_secs,
                "TIMEOUT",
                &f.tree_hash,
            );
        }
    }

    /// Deduplicate ledger JSONL to latest record per knife_uid and drop entries past TTL.
    pub fn compact_ledger(&self) {
        let Some(p) = &self.cfg.ledger_path else {
            return;
        };
        let _wg = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(txt) = fs::read_to_string(p) else {
            return;
        };
        let now = now_epoch_secs();
        let mut latest: HashMap<String, (u64, String)> = HashMap::new();
        for line in txt.lines() {
            let t = line.trim();
            if t.is_empty() {
                continue;
            }
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(t) {
                let Some(uid) = v.get("knife_uid").and_then(|x| x.as_str()) else {
                    continue;
                };
                let ts = v.get("finished_at").and_then(|x| x.as_u64()).unwrap_or(0);
                if ts > 0 && now.saturating_sub(ts) > self.cfg.ttl_secs {
                    continue;
                }
                latest.insert(uid.to_owned(), (ts, t.to_owned()));
            }
        }
        let mut rows: Vec<(u64, String, String)> = latest
            .into_iter()
            .map(|(uid, (ts, raw))| (ts, uid, raw))
            .collect();
        rows.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let mut buf = String::new();
        for (_, _, raw) in rows {
            buf.push_str(&raw);
            buf.push('\n');
        }
        let tmp = p.with_extension("jsonl.tmp");
        if fs::write(&tmp, buf).is_ok() {
            let _ = aib_sys::durable::replace(&tmp, p);
        }
    }

    pub fn format_progress_subline(&self, s: &ResumeStats) -> String {
        let done = self.shard_done_offset + s.reused_bit + s.ran;
        let total = self.cfg.shard_total.unwrap_or(s.total).max(done);
        let pct = if total > 0 {
            (done as f64 * 100.0 / total as f64).min(100.0)
        } else {
            100.0
        };
        let last_short = s
            .last_bit_name
            .as_deref()
            .map(|n| short_knife_name(n, 24))
            .unwrap_or_else(|| "—".to_owned());
        if let Some(rf) = s.resume_from_name.as_deref() {
            let rf_short = short_knife_name(rf, 24);
            format!(
                "↳ 小刀：{done}/{total} 刀 ({pct:.0}%)｜最新：`{last_short}`｜❌ 中斷：`{rf_short}`｜續跑：下次 Fail-First 從此刀接續"
            )
        } else if done >= total && total > 0 {
            format!("↳ 小刀：{done}/{total} 刀 (100%)｜最新：`{last_short}`｜已入帳，未變 0 秒續跑")
        } else {
            format!(
                "↳ 小刀：{done}/{total} 刀 ({pct:.0}%)｜最新：`{last_short}`｜斷點續跑：若中斷從第 {} 刀接續",
                done + 1
            )
        }
    }

    /// Atomically persist latest knife progress under the project/shard even when all knives pass.
    pub fn write_progress_snapshot(&self) {
        let Some(p) = &self.cfg.progress_path else {
            return;
        };
        let s = self.stats.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let done = self.shard_done_offset + s.reused_bit + s.ran;
        let total = self.cfg.shard_total.unwrap_or(s.total).max(done);
        let pct = if total > 0 {
            ((done as f64 * 100.0 / total as f64) * 10.0).round() / 10.0
        } else {
            100.0
        };
        let progress_line = self.format_progress_subline(&s);
        let doc = serde_json::json!({
            "run_id": self.cfg.run_id,
            "script": self.script_label,
            "done_knives": done,
            "total_knives": total,
            "pct": pct,
            "reused_bit": s.reused_bit,
            "ran": s.ran,
            "failed": s.failed,
            "last_ok_uid": s.last_bit_uid,
            "last_ok_name": s.last_bit_name,
            "last_ok_short": s.last_bit_name.as_deref().map(|n| short_knife_name(n, 24)),
            "last_ok_epoch": s.last_bit_epoch,
            "resume_from_uid": s.resume_from_uid,
            "resume_from_short": s.resume_from_name.as_deref().map(|n| short_knife_name(n, 24)),
            "progress_line": progress_line,
        });
        let _wg = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let tmp = p.with_extension("json.tmp");
        if let Ok(bytes) = serde_json::to_vec_pretty(&doc) {
            if fs::write(&tmp, bytes).is_ok() {
                let _ = aib_sys::durable::replace(&tmp, p);
            }
        }
    }

    pub fn print_summary(&self) {
        if !self.cfg.is_active() {
            return;
        }
        self.compact_ledger();
        let s = self.stats.lock().unwrap_or_else(|e| e.into_inner());
        let last_bit = s.last_bit_uid.as_deref().unwrap_or("-");
        let resume_from = s.resume_from_uid.as_deref().unwrap_or("-");
        println!(
            "KNIVES-RESUME-SUMMARY: total={} reused_bit={} ran={} failed={} baseline_saved={} clock_saved_secs={:.1} last_bit={} resume_from={}",
            s.total,
            s.reused_bit,
            s.ran,
            s.failed,
            s.baseline_saved,
            s.clock_saved_secs,
            last_bit,
            resume_from
        );
        println!("{}", self.format_progress_subline(&s));
    }
}

/// Most names a row keeps in `failed` (afb95 R1, 12-18).
pub const FAILED_MAX: usize = 32;

/// What of a run's failed list goes into a ledger row (afb95 R1, 12-18): a page knife's reason is
/// the first word after `reason:` on any line, and an assertion can print a path or a value there,
/// while the ledger lives longer and travels further than the run's `.out`. Only a name of shape
/// `^[A-Za-z0-9_:.-]{1,120}$` is kept, each once, at most [`FAILED_MAX`]; the rest is counted.
pub fn ledger_failed(failed: &[String]) -> (Vec<String>, usize) {
    let named = |n: &str| {
        (1..=120).contains(&n.len())
            && n.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b':' | b'.' | b'-'))
    };
    let mut kept: Vec<String> = Vec::new();
    let mut dropped = 0usize;
    for n in failed {
        if !named(n) {
            dropped += 1;
        } else if kept.iter().any(|k| k == n) {
            continue;
        } else if kept.len() < FAILED_MAX {
            kept.push(n.clone());
        } else {
            dropped += 1;
        }
    }
    (kept, dropped)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn sample_knife(name: &str, file: &str) -> Knife {
        Knife {
            name: name.to_owned(),
            file: file.to_owned(),
            old: "a".to_owned(),
            new: "b".to_owned(),
            cmd: vec!["cargo".into(), "test".into()],
            expect_fail: "t1".into(),
            timeout_s: 30,
        }
    }

    #[test]
    fn bit_is_reusable_until_source_changes_or_expires() {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("crates/demo/src")).unwrap();
        fs::write(
            dir.path().join("crates/demo/src/lib.rs"),
            "pub fn x() -> i32 { 1 }\n",
        )
        .unwrap();
        let state = tempdir().unwrap(); // the ledger is never in the tree it hashes
        let ledger_file = state.path().join("ledger.jsonl");

        let cfg = ResumeConfig {
            tree_cache_on: true,
            baseline_once_on: true,
            fail_first_on: true,
            ledger_path: Some(ledger_file.clone()),
            progress_path: None,
            run_id: None,
            shard_total: None,
            ttl_secs: 14 * 86_400,
        };
        let k = sample_knife("k001", "crates/demo/src/lib.rs");
        let uid = knife_uid("demo.sh", &k, 0);

        // Run 1: new knife -> record BIT
        let l1 =
            ResumeLedger::open(cfg.clone(), "demo.sh".into()).on_tree(hash_whole_tree(dir.path()));
        let h1 = l1.knife_tree_hash(&k);
        assert_eq!(l1.classify(&uid, &h1), ResumeState::NewKnife);
        l1.record_result(&uid, &k.name, "crates/demo", 1.2, 3.4, "BIT", &h1);

        // Run 2 (same commit): BIT is reusable (0s skip)
        let l2 =
            ResumeLedger::open(cfg.clone(), "demo.sh".into()).on_tree(hash_whole_tree(dir.path()));
        let h2 = l2.knife_tree_hash(&k);
        assert_eq!(h1, h2);
        assert!(matches!(
            l2.classify(&uid, &h2),
            ResumeState::BitReusable { .. }
        ));

        // Run 3 (bug injected in crate): tree_hash changes -> DEP_RERUN forces execution!
        fs::write(
            dir.path().join("crates/demo/src/lib.rs"),
            "pub fn x() -> i32 { 999 }\n",
        )
        .unwrap();
        let l3 =
            ResumeLedger::open(cfg.clone(), "demo.sh".into()).on_tree(hash_whole_tree(dir.path()));
        let h3 = l3.knife_tree_hash(&k);
        assert_ne!(h1, h3);
        assert_eq!(l3.classify(&uid, &h3), ResumeState::DepMustRerun);
    }

    #[test]
    fn a_reason_that_is_not_a_name_never_goes_into_the_ledger() {
        let f = vec!["/Users/x/secret.txt".to_owned(), "r45_cmd_enter".to_owned()];
        let (kept, dropped) = ledger_failed(&f);
        assert_eq!(kept, vec!["r45_cmd_enter".to_owned()], "reason: path_kept");
        assert_eq!(dropped, 1, "reason: path_not_counted");
    }

    #[test]
    fn a_reason_said_twice_is_kept_once() {
        let f = vec!["nt_css".to_owned(), "nt_css".to_owned(), "crown".to_owned()];
        let (kept, dropped) = ledger_failed(&f);
        assert_eq!(
            kept,
            vec!["nt_css".to_owned(), "crown".to_owned()],
            "reason: not_deduped"
        );
        assert_eq!(dropped, 0, "reason: a_repeat_is_not_dropped");
    }

    #[test]
    fn at_most_thirty_two_reasons_are_kept_and_the_rest_counted() {
        let f: Vec<String> = (0..40).map(|i| format!("r{i}")).collect();
        let (kept, dropped) = ledger_failed(&f);
        assert_eq!(kept.len(), 32, "reason: no_cap");
        assert_eq!(kept[31], "r31");
        assert_eq!(dropped, 8, "reason: overflow_not_counted");
    }

    #[test]
    fn a_row_keeps_what_its_run_said_failed() {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("crates/demo/src")).unwrap();
        fs::write(dir.path().join("crates/demo/src/lib.rs"), "pub fn x() {}\n").unwrap();
        let state = tempdir().unwrap();
        let ledger_file = state.path().join("ledger.jsonl");
        let cfg = ResumeConfig {
            tree_cache_on: false,
            baseline_once_on: true,
            fail_first_on: true,
            ledger_path: Some(ledger_file.clone()),
            progress_path: None,
            run_id: None,
            shard_total: None,
            ttl_secs: 14 * 86_400,
        };
        let l = ResumeLedger::open(cfg, "demo.sh".into()).on_tree(hash_whole_tree(dir.path()));
        let reasons = vec!["r45_cmd_enter".to_owned(), "nt_css".to_owned()];
        l.record_result_failed("u1", "k1", "apps", 0.1, 0.2, "BIT", "h", &reasons);
        l.record_result("u2", "k2", "crates/demo", 0.1, 0.2, "SURVIVED", "h");
        let rows: Vec<serde_json::Value> = fs::read_to_string(&ledger_file)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(rows.len(), 2);
        assert_eq!(
            rows[0]["failed"],
            serde_json::json!(["r45_cmd_enter", "nt_css"]),
            "reason: failed_kept_in_the_row"
        );
        assert_eq!(
            rows[1]["failed"],
            serde_json::json!([]),
            "reason: failed_is_empty_not_missing"
        );
        assert_eq!(rows[0]["failed_dropped"], 0, "reason: dropped_said");
    }

    #[test]
    fn red_and_timeout_are_never_reused_and_sort_first() {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("crates/demo/src")).unwrap();
        fs::write(dir.path().join("crates/demo/src/lib.rs"), "pub fn x() {}\n").unwrap();
        let state = tempdir().unwrap(); // the ledger is never in the tree it hashes
        let ledger_file = state.path().join("ledger.jsonl");

        let cfg = ResumeConfig {
            tree_cache_on: true,
            baseline_once_on: false,
            fail_first_on: true,
            ledger_path: Some(ledger_file),
            progress_path: None,
            run_id: None,
            shard_total: None,
            ttl_secs: 14 * 86_400,
        };
        let k_fail = sample_knife("k_fail", "crates/demo/src/lib.rs");
        let k_to = sample_knife("k_to", "crates/demo/src/lib.rs");
        let u_fail = knife_uid("demo.sh", &k_fail, 0);
        let u_to = knife_uid("demo.sh", &k_to, 1);

        let l1 =
            ResumeLedger::open(cfg.clone(), "demo.sh".into()).on_tree(hash_whole_tree(dir.path()));
        let h = l1.knife_tree_hash(&k_fail);
        l1.record_result(&u_fail, "k_fail", "crates/demo", 0.0, 2.0, "SURVIVED", &h);
        l1.record_result(&u_to, "k_to", "crates/demo", 0.0, 30.0, "TIMEOUT", &h);

        let l2 = ResumeLedger::open(cfg, "demo.sh".into()).on_tree(hash_whole_tree(dir.path()));
        let st_fail = l2.classify(&u_fail, &h);
        let st_to = l2.classify(&u_to, &h);
        assert_eq!(st_fail, ResumeState::FailMustRerun);
        assert_eq!(st_to, ResumeState::TimeoutBreakpoint);
        assert!(st_fail.priority_rank() < st_to.priority_rank());
        assert!(st_to.priority_rank() < ResumeState::NewKnife.priority_rank());
    }

    #[test]
    fn short_knife_name_keeps_head_and_tail() {
        assert_eq!(short_knife_name("k001", 24), "k001");
        let s = short_knife_name("a_plan_that_is_not_word_for_word_one_does_not_read", 24);
        assert_eq!(s.chars().count(), 24);
        assert!(s.starts_with("a_plan_that_is_"));
        assert!(s.ends_with("not_read"));
        assert!(s.contains('…'));
    }

    #[test]
    fn progress_snapshot_written_even_on_normal_bit() {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("crates/demo/src")).unwrap();
        fs::write(dir.path().join("crates/demo/src/lib.rs"), "pub fn x() {}\n").unwrap();
        let state = tempdir().unwrap(); // the ledger is never in the tree it hashes
        let ledger_file = state.path().join("ledger.jsonl");
        let progress_file = state.path().join("latest-progress.json");

        let cfg = ResumeConfig {
            tree_cache_on: true,
            baseline_once_on: false,
            fail_first_on: true,
            ledger_path: Some(ledger_file),
            progress_path: Some(progress_file.clone()),
            run_id: None,
            shard_total: None,
            ttl_secs: 14 * 86_400,
        };
        let l = ResumeLedger::open(cfg, "demo.sh".into()).on_tree(hash_whole_tree(dir.path()));
        l.stats.lock().unwrap().total = 2;
        let k1 = sample_knife(
            "a_plan_that_is_not_word_for_word_one_does_not_read",
            "crates/demo/src/lib.rs",
        );
        let u1 = knife_uid("demo.sh", &k1, 0);
        let h1 = l.knife_tree_hash(&k1);
        l.record_result(&u1, &k1.name, "crates/demo", 0.5, 1.2, "BIT", &h1);

        let doc: serde_json::Value =
            serde_json::from_slice(&fs::read(&progress_file).unwrap()).unwrap();
        assert_eq!(doc["done_knives"], 1);
        assert_eq!(doc["total_knives"], 2);
        assert_eq!(doc["failed"], 0);
        assert_eq!(doc["last_ok_short"], "a_plan_that_is_…not_read");
        assert!(doc["progress_line"]
            .as_str()
            .unwrap()
            .contains("1/2 刀 (50%)"));
    }

    #[test]
    fn cumulative_shard_progress_and_sigterm_timeout_and_compaction() {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("crates/demo/src")).unwrap();
        fs::write(dir.path().join("crates/demo/src/lib.rs"), "pub fn x() {}\n").unwrap();
        let state = tempdir().unwrap(); // the ledger is never in the tree it hashes
        let ledger_file = state.path().join("ledger.jsonl");
        let progress_file = state.path().join("latest-progress.json");

        let cfg = ResumeConfig {
            tree_cache_on: true,
            baseline_once_on: false,
            fail_first_on: true,
            ledger_path: Some(ledger_file.clone()),
            progress_path: Some(progress_file.clone()),
            run_id: Some("run-999-1".into()),
            shard_total: Some(10),
            ttl_secs: 14 * 86_400,
        };

        // Script 1 finishes 2 knives (written twice to test compaction)
        let l1 =
            ResumeLedger::open(cfg.clone(), "s1.sh".into()).on_tree(hash_whole_tree(dir.path()));
        let k1 = sample_knife("k1", "crates/demo/src/lib.rs");
        let u1 = knife_uid("s1.sh", &k1, 0);
        let h1 = l1.knife_tree_hash(&k1);
        l1.record_result(&u1, "k1", "crates/demo", 0.1, 0.2, "BIT", &h1);
        l1.record_result(&u1, "k1", "crates/demo", 0.1, 0.3, "BIT", &h1);

        // Script 2 in same run_id picks up offset=2 and simulates SIGTERM on k2
        let l2 =
            ResumeLedger::open(cfg.clone(), "s2.sh".into()).on_tree(hash_whole_tree(dir.path()));
        let k2 = sample_knife("k2", "crates/demo/src/lib.rs");
        let u2 = knife_uid("s2.sh", &k2, 0);
        let h2 = l2.knife_tree_hash(&k2);
        l2.set_in_flight(&u2, "k2", "crates/demo", &h2);
        l2.record_in_flight_timeout(42.0);
        l2.compact_ledger();

        let doc: serde_json::Value =
            serde_json::from_slice(&fs::read(&progress_file).unwrap()).unwrap();
        assert_eq!(doc["done_knives"], 3);
        assert_eq!(doc["total_knives"], 10);
        assert_eq!(doc["resume_from_uid"], u2);

        // Compacted ledger should have exactly 2 deduplicated lines (u1 + u2)
        let lines: Vec<String> = fs::read_to_string(&ledger_file)
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect();
        assert_eq!(lines.len(), 2);

        // Next run classifies u2 as TimeoutBreakpoint (Fail-First priority)
        let l3 = ResumeLedger::open(cfg, "s2.sh".into()).on_tree(hash_whole_tree(dir.path()));
        assert_eq!(l3.classify(&u2, &h2), ResumeState::TimeoutBreakpoint);
    }

    fn cfg_with(ledger: &Path, tree_cache_on: bool, baseline_once_on: bool) -> ResumeConfig {
        ResumeConfig {
            tree_cache_on,
            baseline_once_on,
            fail_first_on: true,
            ledger_path: Some(ledger.to_path_buf()),
            progress_path: None,
            run_id: None,
            shard_total: None,
            ttl_secs: 14 * 86_400,
        }
    }

    /// 9ad07 12-16 M1: a page knife cuts apps/web and is judged by crates/aibd (and flowrec in
    /// crates/aib-core). Its BIT stands only while none of those changed; a hash of the target's
    /// own top folder saw nothing of crates/aibd/src.
    #[test]
    fn a_page_knife_bit_is_not_reused_once_the_server_crate_changed() {
        let dir = tempdir().unwrap();
        let state = tempdir().unwrap();
        let w = |rel: &str, body: &str| {
            let f = dir.path().join(rel);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(f, body).unwrap();
        };
        w("apps/web/dist/ws.js", "let a = 1;\n");
        w("crates/aibd/src/lib.rs", "pub fn page() -> u8 { 1 }\n");
        w("crates/aib-core/src/flowrec.rs", "pub fn rec() {}\n");
        let cfg = cfg_with(&state.path().join("ledger.jsonl"), true, false);
        let mut k = sample_knife("EZ1", "apps/web/dist/ws.js");
        k.cmd = vec!["cargo".into(), "test".into(), "-p".into(), "aibd".into()];
        let uid = knife_uid("page.sh", &k, 0);
        let open = || {
            ResumeLedger::open(cfg.clone(), "page.sh".into()).on_tree(hash_whole_tree(dir.path()))
        };

        let l1 = open();
        let h1 = l1.knife_tree_hash(&k);
        l1.record_result(&uid, &k.name, "apps", 0.1, 0.2, "BIT", &h1);
        // nothing changed: the BIT stands
        let l2 = open();
        assert!(matches!(
            l2.classify(&uid, &l2.knife_tree_hash(&k)),
            ResumeState::BitReusable { .. }
        ));
        // the server crate the page test reads changed: run it again
        w("crates/aibd/src/lib.rs", "pub fn page() -> u8 { 2 }\n");
        let l3 = open();
        assert_eq!(
            l3.classify(&uid, &l3.knife_tree_hash(&k)),
            ResumeState::DepMustRerun
        );
        // so did one file of another crate it reads
        w("crates/aibd/src/lib.rs", "pub fn page() -> u8 { 1 }\n");
        let l4 = open();
        assert!(matches!(
            l4.classify(&uid, &l4.knife_tree_hash(&k)),
            ResumeState::BitReusable { .. }
        ));
        w(
            "crates/aib-core/src/flowrec.rs",
            "pub fn rec() { let _ = 1; }\n",
        );
        let l5 = open();
        assert_eq!(
            l5.classify(&uid, &l5.knife_tree_hash(&k)),
            ResumeState::DepMustRerun
        );
    }

    /// A tree that is not known (empty id) never lets a BIT stand, even against a BIT that was
    /// recorded on an unknown tree too.
    #[test]
    fn a_bit_on_a_tree_not_known_is_never_reused() {
        let state = tempdir().unwrap();
        let cfg = cfg_with(&state.path().join("ledger.jsonl"), true, true);
        let k = sample_knife("k1", "crates/demo/src/lib.rs");
        let uid = knife_uid("demo.sh", &k, 0);
        let l1 = ResumeLedger::open(cfg.clone(), "demo.sh".into());
        let h = l1.knife_tree_hash(&k);
        assert_eq!(h, "");
        l1.record_result(&uid, &k.name, "crates/demo", 0.1, 0.2, "BIT", &h);
        let l2 = ResumeLedger::open(cfg.clone(), "demo.sh".into());
        assert_eq!(
            l2.classify(&uid, &l2.knife_tree_hash(&k)),
            ResumeState::DepMustRerun
        );
        // and a baseline on it is never deduplicated
        let cmd = vec!["true".to_owned()];
        assert_eq!(l2.baseline_key(&cmd), "");
        l2.mark_baseline_ok_at("", 1000);
        assert!(!l2.is_baseline_cached_at("", 1000));
        // a known tree: both are
        let l3 = ResumeLedger::open(cfg, "demo.sh".into()).on_tree("git-tree:abc".into());
        let key = l3.baseline_key(&cmd);
        assert_ne!(key, "");
        l3.mark_baseline_ok_at(&key, 1000);
        assert!(l3.is_baseline_cached_at(&key, 1000));
    }

    /// 9ad07 12-16 M2: ws-static is red on its own after 23:00. A baseline green at 22:58 says
    /// nothing at 23:30, nor in the next run: it stands only in its run, only for a while.
    #[test]
    fn a_green_baseline_stands_only_in_its_run_and_only_for_a_while() {
        let state = tempdir().unwrap();
        let cfg = cfg_with(&state.path().join("ledger.jsonl"), false, true);
        let tree = "git-tree:abc".to_owned();
        let cmd = vec!["cargo".to_owned(), "test".to_owned()];
        let t0 = 1_000_000u64;
        let run1 = ResumeLedger::open(cfg.clone(), "a.sh".into()).on_tree(tree.clone());
        let key = run1.baseline_key(&cmd);
        run1.mark_baseline_ok_at(&key, t0);
        assert!(run1.is_baseline_cached_at(&key, t0 + 5));
        assert!(run1.is_baseline_cached_at(&key, t0 + BASELINE_FRESH_SECS));
        assert!(!run1.is_baseline_cached_at(&key, t0 + BASELINE_FRESH_SECS + 1));
        // another script of the same run shares it; a new run does not have it
        let same_run = ResumeLedger::open(cfg.clone(), "b.sh".into())
            .on_tree(tree.clone())
            .sharing_baselines(&run1);
        assert!(same_run.is_baseline_cached_at(&key, t0 + 5));
        let next_run = ResumeLedger::open(cfg.clone(), "a.sh".into()).on_tree(tree.clone());
        assert!(!next_run.is_baseline_cached_at(&key, t0 + 5));
        // nothing was written next to the ledger for a later run to read
        let names: Vec<_> = fs::read_dir(state.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        assert!(names.is_empty(), "{names:?}");
        // the switch off: never deduplicated
        let off = ResumeLedger::open(
            cfg_with(&state.path().join("l2"), false, false),
            "a.sh".into(),
        )
        .on_tree(tree)
        .sharing_baselines(&run1);
        assert!(!off.is_baseline_cached_at(&key, t0 + 5));
    }

    /// A BIT stands only with the tree cache on and only for the TTL; written by hand, as an
    /// older run left it.
    #[test]
    fn a_bit_stands_only_with_the_cache_on_and_inside_the_ttl() {
        let state = tempdir().unwrap();
        let ledger = state.path().join("ledger.jsonl");
        let k = sample_knife("k1", "crates/demo/src/lib.rs");
        let uid = knife_uid("demo.sh", &k, 0);
        let probe = ResumeLedger::open(cfg_with(&ledger, true, false), "demo.sh".into())
            .on_tree("git-tree:t".into());
        let h = probe.knife_tree_hash(&k);
        let ttl = 14 * 86_400;
        let at = |age: u64| {
            let row = serde_json::json!({
                "knife_uid": uid, "status": "BIT", "tree_hash": h,
                "total_secs": 3.0, "finished_at": now_epoch_secs() - age,
            });
            fs::write(&ledger, format!("{row}\n")).unwrap();
        };
        let state_of = |cache_on: bool| {
            ResumeLedger::open(cfg_with(&ledger, cache_on, false), "demo.sh".into())
                .on_tree("git-tree:t".into())
                .classify(&uid, &h)
        };
        at(60);
        assert!(matches!(state_of(true), ResumeState::BitReusable { .. }));
        assert_eq!(state_of(false), ResumeState::NewKnife);
        at(ttl + 60);
        assert_eq!(state_of(true), ResumeState::ExpiredMustRerun);
    }

    /// afb95 N2 (12-16): a symlink whose target is outside the root (or nowhere) makes the tree
    /// not known; one that stays inside is fine. Both sides of the rule, and the reuse they lead to.
    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_tree_makes_it_not_known_and_nothing_is_reused() {
        use std::os::unix::fs::symlink;
        let dir = tempdir().unwrap();
        let outside = tempdir().unwrap();
        let state = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("crates/demo/src")).unwrap();
        fs::write(dir.path().join("crates/demo/src/lib.rs"), "pub fn x() {}\n").unwrap();
        fs::write(outside.path().join("data.txt"), "one\n").unwrap();
        let plain = hash_whole_tree(dir.path());
        assert!(plain.starts_with("fs:"), "plain_tree {plain}");

        // inside: known, and the link is part of what is hashed
        symlink("crates/demo/src/lib.rs", dir.path().join("in.rs")).unwrap();
        let inside = hash_whole_tree(dir.path());
        assert!(inside.starts_with("fs:"), "inside_link {inside}");
        assert_ne!(inside, plain, "inside_link_hashed");

        // outside: not known
        symlink(outside.path().join("data.txt"), dir.path().join("out.txt")).unwrap();
        assert_eq!(hash_whole_tree(dir.path()), "", "outside_link");
        fs::remove_file(dir.path().join("out.txt")).unwrap();
        assert_eq!(hash_whole_tree(dir.path()), inside, "outside_link_gone");

        // a relative climb out, and a link to nowhere: not known either
        symlink("../../etc", dir.path().join("crates/up")).unwrap();
        assert_eq!(hash_whole_tree(dir.path()), "", "climb_out");
        fs::remove_file(dir.path().join("crates/up")).unwrap();
        symlink("no-such-file", dir.path().join("dangling")).unwrap();
        assert_eq!(hash_whole_tree(dir.path()), "", "dangling");
        fs::remove_file(dir.path().join("dangling")).unwrap();

        // the reuse: a BIT on a tree with a link out is never taken again after the target changed
        symlink(outside.path().join("data.txt"), dir.path().join("out.txt")).unwrap();
        let cfg = cfg_with(&state.path().join("ledger.jsonl"), true, false);
        let k = sample_knife("k1", "crates/demo/src/lib.rs");
        let uid = knife_uid("demo.sh", &k, 0);
        let l1 =
            ResumeLedger::open(cfg.clone(), "demo.sh".into()).on_tree(hash_whole_tree(dir.path()));
        let h1 = l1.knife_tree_hash(&k);
        l1.record_result(&uid, &k.name, "crates/demo", 0.1, 0.2, "BIT", &h1);
        fs::write(outside.path().join("data.txt"), "two\n").unwrap();
        let l2 =
            ResumeLedger::open(cfg.clone(), "demo.sh".into()).on_tree(hash_whole_tree(dir.path()));
        assert!(
            !matches!(
                l2.classify(&uid, &l2.knife_tree_hash(&k)),
                ResumeState::BitReusable { .. }
            ),
            "outside_target_changed_reused"
        );
        // and with the link gone the tree is known again: a BIT recorded on it stands
        fs::remove_file(dir.path().join("out.txt")).unwrap();
        let l3 =
            ResumeLedger::open(cfg.clone(), "demo.sh".into()).on_tree(hash_whole_tree(dir.path()));
        let h3 = l3.knife_tree_hash(&k);
        l3.record_result(&uid, &k.name, "crates/demo", 0.1, 0.2, "BIT", &h3);
        let l4 = ResumeLedger::open(cfg, "demo.sh".into()).on_tree(hash_whole_tree(dir.path()));
        assert!(
            matches!(
                l4.classify(&uid, &l4.knife_tree_hash(&k)),
                ResumeState::BitReusable { .. }
            ),
            "inside_only_reused"
        );
    }
}
