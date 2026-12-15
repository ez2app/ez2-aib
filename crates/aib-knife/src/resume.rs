//! Per-knife JSONL timing ledger, 5-state tree-hash resume, fail-first ordering,
//! and cross-script baseline deduplication (PV22 P0 #1, #2, #12).
//!
//! Safety invariants:
//! - Red outcomes (`SURVIVED`, `NOT-FALLEN`, `NOT-RUN`, `TIMEOUT`) are NEVER reused.
//! - Reuse requires exact `tree_hash` match (script + knife spec + target crate sources +
//!   `Cargo.lock` + `rust-toolchain.toml`) AND age within TTL (default 14 days).
//! - Every executed knife flushes one JSONL record immediately so a timeout or kill
//!   preserves all previously completed knives for instant breakpoint resume.
//! - Controlled by independent Kill Switch env vars:
//!   - `AIB_KNIFE_TREE_CACHE=on|off`
//!   - `AIB_KNIFE_BASELINE_ONCE=on|off`
//!   - `AIB_KNIFE_FAIL_FIRST=on|off`

use crate::spec::Knife;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const DEFAULT_TTL_DAYS: u64 = 14;

#[derive(Debug, Clone)]
pub struct ResumeConfig {
    pub tree_cache_on: bool,
    pub baseline_once_on: bool,
    pub fail_first_on: bool,
    pub ledger_path: Option<PathBuf>,
    pub baseline_cache_path: Option<PathBuf>,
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
        let baseline_cache_path = std::env::var("AIB_KNIFE_BASELINE_CACHE_FILE")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from);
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
            baseline_cache_path,
            progress_path,
            run_id,
            shard_total,
            ttl_secs: ttl_days.saturating_mul(86_400),
        }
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
    crate_hashes: Mutex<HashMap<String, String>>,
    baseline_done: Mutex<HashSet<String>>,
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

fn hash_dir_sources(root: &Path, dir: &Path, h: &mut Sha256) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|x| x.path())).collect();
    entries.sort();
    for p in entries {
        let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if matches!(name, "target" | "node_modules" | ".git" | "knives") {
            continue;
        }
        if p.is_dir() {
            hash_dir_sources(root, &p, h);
        } else if p.is_file() {
            let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("");
            if matches!(
                ext,
                "rs" | "toml" | "js" | "cjs" | "mjs" | "ts" | "py" | "sh" | "html" | "css" | "json"
            ) {
                let rel = p.strip_prefix(root).unwrap_or(&p).to_string_lossy();
                h.update(b"F:");
                h.update(rel.as_bytes());
                h.update(b"\0");
                if let Ok(bytes) = fs::read(&p) {
                    h.update(&bytes);
                }
                h.update(b"\n");
            }
        }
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

        let mut baseline_done = HashSet::new();
        if cfg.baseline_once_on {
            if let Some(bp) = &cfg.baseline_cache_path {
                if let Ok(txt) = fs::read_to_string(bp) {
                    for line in txt.lines() {
                        let t = line.trim();
                        if !t.is_empty() {
                            baseline_done.insert(t.to_owned());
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
            crate_hashes: Mutex::new(HashMap::new()),
            baseline_done: Mutex::new(baseline_done),
            in_flight: Mutex::new(None),
            write_lock: Mutex::new(()),
            stats: Mutex::new(ResumeStats::default()),
        }
    }

    pub fn crate_tree_hash(&self, repo: &Path, crate_key: &str) -> String {
        {
            let g = self.crate_hashes.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(cached) = g.get(crate_key) {
                return cached.clone();
            }
        }
        let mut h = Sha256::new();
        for global_file in ["Cargo.lock", "rust-toolchain.toml", "Cargo.toml"] {
            let gp = repo.join(global_file);
            if let Ok(b) = fs::read(&gp) {
                h.update(b"G:");
                h.update(global_file.as_bytes());
                h.update(b"\0");
                h.update(&b);
            }
        }
        let crate_dir = repo.join(crate_key);
        if crate_dir.is_dir() {
            hash_dir_sources(repo, &crate_dir, &mut h);
        } else if crate_dir.is_file() {
            if let Ok(b) = fs::read(&crate_dir) {
                h.update(&b);
            }
        }
        let digest = hex_digest(h);
        let mut g = self.crate_hashes.lock().unwrap_or_else(|e| e.into_inner());
        g.insert(crate_key.to_owned(), digest.clone());
        digest
    }

    pub fn knife_tree_hash(&self, repo: &Path, k: &Knife) -> String {
        let ckey = crate_key_for(&k.file);
        let crate_digest = self.crate_tree_hash(repo, &ckey);
        let mut h = Sha256::new();
        h.update(b"V1\0");
        h.update(crate_digest.as_bytes());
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
        // Also hash target file directly in case it lives outside `crates/<name>`
        if let Ok(b) = fs::read(repo.join(&k.file)) {
            h.update(b"\0T:");
            h.update(&b);
        }
        hex_digest(h)
    }

    pub fn classify(&self, uid: &str, current_hash: &str) -> ResumeState {
        let Some(prev) = self.entries.get(uid) else {
            return ResumeState::NewKnife;
        };
        match prev.status.as_str() {
            "BIT" => {
                if prev.tree_hash != current_hash {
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

    pub fn baseline_key(&self, repo: &Path, k: &Knife, cmd: &[String]) -> String {
        let ckey = crate_key_for(&k.file);
        let c_hash = self.crate_tree_hash(repo, &ckey);
        let mut h = Sha256::new();
        h.update(c_hash.as_bytes());
        h.update(b"\0");
        for part in cmd {
            h.update(part.as_bytes());
            h.update(b"\x1f");
        }
        hex_digest(h)
    }

    pub fn is_baseline_cached(&self, bkey: &str) -> bool {
        if !self.cfg.baseline_once_on {
            return false;
        }
        let g = self.baseline_done.lock().unwrap_or_else(|e| e.into_inner());
        g.contains(bkey)
    }

    pub fn mark_baseline_ok(&self, bkey: &str) {
        if !self.cfg.baseline_once_on {
            return;
        }
        {
            let mut g = self.baseline_done.lock().unwrap_or_else(|e| e.into_inner());
            if !g.insert(bkey.to_owned()) {
                return;
            }
        }
        if let Some(bp) = &self.cfg.baseline_cache_path {
            let _wg = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(parent) = bp.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(bp) {
                let _ = writeln!(f, "{bkey}");
                let _ = f.flush();
            }
        }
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
        let ledger_file = dir.path().join("ledger.jsonl");

        let cfg = ResumeConfig {
            tree_cache_on: true,
            baseline_once_on: true,
            fail_first_on: true,
            ledger_path: Some(ledger_file.clone()),
            baseline_cache_path: None,
            progress_path: None,
            run_id: None,
            shard_total: None,
            ttl_secs: 14 * 86_400,
        };
        let k = sample_knife("k001", "crates/demo/src/lib.rs");
        let uid = knife_uid("demo.sh", &k, 0);

        // Run 1: new knife -> record BIT
        let l1 = ResumeLedger::open(cfg.clone(), "demo.sh".into());
        let h1 = l1.knife_tree_hash(dir.path(), &k);
        assert_eq!(l1.classify(&uid, &h1), ResumeState::NewKnife);
        l1.record_result(&uid, &k.name, "crates/demo", 1.2, 3.4, "BIT", &h1);

        // Run 2 (same commit): BIT is reusable (0s skip)
        let l2 = ResumeLedger::open(cfg.clone(), "demo.sh".into());
        let h2 = l2.knife_tree_hash(dir.path(), &k);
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
        let l3 = ResumeLedger::open(cfg.clone(), "demo.sh".into());
        let h3 = l3.knife_tree_hash(dir.path(), &k);
        assert_ne!(h1, h3);
        assert_eq!(l3.classify(&uid, &h3), ResumeState::DepMustRerun);
    }

    #[test]
    fn red_and_timeout_are_never_reused_and_sort_first() {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("crates/demo/src")).unwrap();
        fs::write(dir.path().join("crates/demo/src/lib.rs"), "pub fn x() {}\n").unwrap();
        let ledger_file = dir.path().join("ledger.jsonl");

        let cfg = ResumeConfig {
            tree_cache_on: true,
            baseline_once_on: false,
            fail_first_on: true,
            ledger_path: Some(ledger_file),
            baseline_cache_path: None,
            progress_path: None,
            run_id: None,
            shard_total: None,
            ttl_secs: 14 * 86_400,
        };
        let k_fail = sample_knife("k_fail", "crates/demo/src/lib.rs");
        let k_to = sample_knife("k_to", "crates/demo/src/lib.rs");
        let u_fail = knife_uid("demo.sh", &k_fail, 0);
        let u_to = knife_uid("demo.sh", &k_to, 1);

        let l1 = ResumeLedger::open(cfg.clone(), "demo.sh".into());
        let h = l1.knife_tree_hash(dir.path(), &k_fail);
        l1.record_result(&u_fail, "k_fail", "crates/demo", 0.0, 2.0, "SURVIVED", &h);
        l1.record_result(&u_to, "k_to", "crates/demo", 0.0, 30.0, "TIMEOUT", &h);

        let l2 = ResumeLedger::open(cfg, "demo.sh".into());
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
        let ledger_file = dir.path().join("ledger.jsonl");
        let progress_file = dir.path().join("latest-progress.json");

        let cfg = ResumeConfig {
            tree_cache_on: true,
            baseline_once_on: false,
            fail_first_on: true,
            ledger_path: Some(ledger_file),
            baseline_cache_path: None,
            progress_path: Some(progress_file.clone()),
            run_id: None,
            shard_total: None,
            ttl_secs: 14 * 86_400,
        };
        let l = ResumeLedger::open(cfg, "demo.sh".into());
        l.stats.lock().unwrap().total = 2;
        let k1 = sample_knife(
            "a_plan_that_is_not_word_for_word_one_does_not_read",
            "crates/demo/src/lib.rs",
        );
        let u1 = knife_uid("demo.sh", &k1, 0);
        let h1 = l.knife_tree_hash(dir.path(), &k1);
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
        let ledger_file = dir.path().join("ledger.jsonl");
        let progress_file = dir.path().join("latest-progress.json");

        let cfg = ResumeConfig {
            tree_cache_on: true,
            baseline_once_on: false,
            fail_first_on: true,
            ledger_path: Some(ledger_file.clone()),
            baseline_cache_path: None,
            progress_path: Some(progress_file.clone()),
            run_id: Some("run-999-1".into()),
            shard_total: Some(10),
            ttl_secs: 14 * 86_400,
        };

        // Script 1 finishes 2 knives (written twice to test compaction)
        let l1 = ResumeLedger::open(cfg.clone(), "s1.sh".into());
        let k1 = sample_knife("k1", "crates/demo/src/lib.rs");
        let u1 = knife_uid("s1.sh", &k1, 0);
        let h1 = l1.knife_tree_hash(dir.path(), &k1);
        l1.record_result(&u1, "k1", "crates/demo", 0.1, 0.2, "BIT", &h1);
        l1.record_result(&u1, "k1", "crates/demo", 0.1, 0.3, "BIT", &h1);

        // Script 2 in same run_id picks up offset=2 and simulates SIGTERM on k2
        let l2 = ResumeLedger::open(cfg.clone(), "s2.sh".into());
        let k2 = sample_knife("k2", "crates/demo/src/lib.rs");
        let u2 = knife_uid("s2.sh", &k2, 0);
        let h2 = l2.knife_tree_hash(dir.path(), &k2);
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
        let l3 = ResumeLedger::open(cfg, "s2.sh".into());
        assert_eq!(l3.classify(&u2, &h2), ResumeState::TimeoutBreakpoint);
    }
}
