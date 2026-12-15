//! 「AIB 主機」's sampler (DRAFT-aib-plugin-spec-v1 r3 §5 / §8; 9ad07 12-15): how busy each
//! aib-lease test machine is, read only while a page looks at the host bar.
//!
//! - One long-lived ssh per machine (the system's own ssh by absolute path, the hosts file's
//!   arguments: BatchMode, no agent, no forwarding, connect timeout [`CONNECT_S`]); not
//!   ControlMaster (none on Windows, and `host_ssh` turns it off). The remote side runs
//!   [`REMOTE_LOOP`], a fixed read-a-line loop: each round aibd writes `s` and reads lines up to
//!   [`END`]. The remote command is this constant only: no word of the hosts file (name,
//!   address, user) is put in it (afb95 spec r2 review N6).
//! - Cadence: [`CADENCE`]; the host whose panel is open [`FOCUS`]; one that did not answer
//!   [`AWAY`]. Nobody looking (`host_plugin::looking_now` is `None`, [`crate::host_plugin::WATCH_TTL`])
//!   or the plugin off ⇒ every ssh is closed and the thread ends.
//! - A round over [`SLOW`] is counted slow; no [`END`] within [`ROUND_LIMIT`] (the first round
//!   of a new connection [`FIRST_ROUND_LIMIT`]: it also connects) ⇒ that ssh is killed and the
//!   machine shown offline.
//! - Read: macOS `sysctl`, `ps`, `vm_stat`, `pmset -g therm`, `df`; Linux `/proc/stat` (busy
//!   ticks between two rounds, so the remote never waits), `/proc/meminfo`, the thermal zones,
//!   `df`. A Windows machine is not sampled: `not_yet_windows_verified`.
//! - The managed hosts and the Ez2 hosts' status are their own commit; until then they stay
//!   `waiting` in the stream.

use aib_lease::hosts::HostCfg;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Every machine's cadence while a page looks (spec r3 §5).
pub const CADENCE: Duration = Duration::from_secs(30);
/// The host whose panel is open.
pub const FOCUS: Duration = Duration::from_secs(10);
/// A machine that did not answer, or one not sampled (Windows).
pub const AWAY: Duration = Duration::from_secs(120);
/// A round slower than this is counted slow (spec r3 §5: < 0.2 s each).
pub const SLOW: Duration = Duration::from_millis(200);
/// A round's answer by then, or its ssh is killed (spec r3 §5).
pub const ROUND_LIMIT: Duration = Duration::from_secs(5);
/// A new connection's first round: connecting too ([`CONNECT_S`] + [`ROUND_LIMIT`]).
pub const FIRST_ROUND_LIMIT: Duration = Duration::from_secs(10);
/// ssh connect timeout, seconds.
pub const CONNECT_S: u32 = 5;
/// The line that ends a round's answer.
pub const END: &str = "@@end";
/// The longest line read; a longer one is cut into pieces (none of which parses).
pub const LINE_MAX: usize = 512;
/// The most lines kept for one round; past it only [`END`] is kept.
pub const LINES_MAX: usize = 64;
/// `why` when the round had no answer in time.
pub const NO_ANSWER: &str = "no answer in time";
/// `why` when the ssh ended.
pub const GONE: &str = "connection ended";
/// `why` when it did not start.
pub const NOT_STARTED: &str = "ssh did not start";
/// `why` for a Windows machine (spec r3 §8).
pub const NOT_WINDOWS: &str = "not_yet_windows_verified";

/// The fixed remote loop: `s` ⇒ one sample, then [`END`]; anything else ⇒ exit. Each round's
/// commands read `/dev/null`, never the line aibd writes next. POSIX sh, also run as is by a
/// zsh or bash login shell (no glob: zsh stops at one that matches nothing).
pub const REMOTE_LOOP: &str = r#"while read -r w; do case "$w" in s) { o=$(uname -s); echo "AIB os $o"; if [ "$o" = Darwin ]; then echo "AIB ncpu $(sysctl -n hw.ncpu)"; echo "AIB cpu_ps $(ps -A -o %cpu= | awk '{s+=$1} END {print s+0}')"; echo "AIB memsize $(sysctl -n hw.memsize)"; vm_stat | awk '/page size of/ {print "AIB pagesize", $8} /^Pages (free|inactive|speculative):/ {gsub(/\./, "", $NF); print "AIB vm_free", $NF}'; pmset -g therm | awk -F= '/CPU_Speed_Limit/ {gsub(/ /, "", $2); print "AIB speed_limit", $2}'; else head -n 1 /proc/stat | sed 's/^cpu */AIB cpu_ticks /'; awk '/^MemTotal:/ {print "AIB mem_total_kb", $2} /^MemAvailable:/ {print "AIB mem_avail_kb", $2}' /proc/meminfo; find -L /sys/class/thermal -maxdepth 2 -name temp -path '*thermal_zone*' | xargs cat | sort -n | tail -n 1 | sed 's/^/AIB temp_milli_c /'; fi; df -Pk "$HOME" | awk 'NR==2 {print "AIB disk_kb", $2, $4}'; } </dev/null 2>/dev/null; echo @@end;; *) exit 0;; esac; done"#;

/// Linux CPU ticks: busy and all, from `/proc/stat`'s first line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ticks {
    pub busy: u64,
    pub total: u64,
}

fn one_place(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

fn pct(part: f64, whole: f64) -> Option<f64> {
    (whole > 0.0 && part.is_finite()).then(|| one_place((part / whole * 100.0).clamp(0.0, 100.0)))
}

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

/// One round's lines ⇒ its fields (`os`, `cpu`, `mem`, `disk`, `temp`, `low`: free space under
/// the owner's `low_free_gb`, [`crate::host_limits`]) and the CPU ticks to keep for the next
/// round. A value not read is left out, never 0.
pub fn read_round(
    lines: &[String],
    prev: Option<Ticks>,
    low_free_gb: u64,
) -> (Map<String, Value>, Option<Ticks>) {
    let mut f = Map::new();
    let (mut ncpu, mut cpu_ps, mut memsize, mut pagesize) = (None, None, None, None);
    let mut vm_free: Option<f64> = None;
    let (mut mem_total, mut mem_avail) = (None, None);
    let mut ticks = None;
    for l in lines {
        let Some(rest) = l.strip_prefix("AIB ") else {
            continue;
        };
        let (k, v) = rest.split_once(' ').unwrap_or((rest, ""));
        let num = |s: &str| {
            s.trim()
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite() && *n >= 0.0)
        };
        match k {
            "os" => {
                let os = match v.trim() {
                    "Darwin" => "macos",
                    "Linux" => "linux",
                    _ => "other",
                };
                f.insert("os".into(), json!(os));
            }
            "ncpu" => ncpu = num(v).filter(|n| *n > 0.0),
            "cpu_ps" => cpu_ps = num(v),
            "memsize" => memsize = num(v),
            "pagesize" => pagesize = num(v),
            "vm_free" => {
                if let Some(n) = num(v) {
                    vm_free = Some(vm_free.unwrap_or(0.0) + n);
                }
            }
            "mem_total_kb" => mem_total = num(v),
            "mem_avail_kb" => mem_avail = num(v),
            "cpu_ticks" => {
                let n: Vec<u64> = v
                    .split_whitespace()
                    .map_while(|x| x.parse::<u64>().ok())
                    .collect();
                if n.len() >= 8 {
                    let total: u64 = n[..8].iter().sum();
                    let idle = n[3] + n[4];
                    ticks = Some(Ticks {
                        busy: total.saturating_sub(idle),
                        total,
                    });
                }
            }
            "speed_limit" => {
                if let Some(n) = num(v) {
                    f.insert("temp".into(), json!({"speed_limit_pct": n}));
                }
            }
            "temp_milli_c" => {
                if let Some(n) = num(v) {
                    f.insert("temp".into(), json!({"max_c": one_place(n / 1000.0)}));
                }
            }
            "disk_kb" => {
                let n: Vec<f64> = v.split_whitespace().filter_map(num).collect();
                if let [total, free] = n[..] {
                    let free_gb = free / (1024.0 * 1024.0);
                    f.insert(
                        "disk".into(),
                        json!({"total_gb": one_place(total / (1024.0 * 1024.0)),
                               "free_gb": one_place(free_gb),
                               "used_pct": pct(total - free, total)}),
                    );
                    f.insert("low".into(), json!(free_gb < low_free_gb as f64));
                }
            }
            _ => {}
        }
    }
    // macOS: the processes' own %CPU over the cores; Linux: busy ticks since the last round
    let cpu = match (cpu_ps, ncpu, ticks, prev) {
        (Some(p), Some(n), _, _) => pct(p, n * 100.0),
        (_, _, Some(now), Some(was)) if now.total > was.total && now.busy >= was.busy => {
            pct((now.busy - was.busy) as f64, (now.total - was.total) as f64)
        }
        _ => None,
    };
    if let Some(c) = cpu {
        f.insert("cpu".into(), json!({"used_pct": c}));
    }
    let mem = match (memsize, pagesize, vm_free, mem_total, mem_avail) {
        (Some(all), Some(page), Some(free), _, _) => Some((all, all - free * page)),
        (_, _, _, Some(t), Some(a)) => Some((t * 1024.0, (t - a) * 1024.0)),
        _ => None,
    };
    if let Some((all, used)) = mem {
        f.insert(
            "mem".into(),
            json!({"total_gb": one_place(all / GIB), "used_pct": pct(used.max(0.0), all)}),
        );
    }
    (f, ticks)
}

/// How long until `name` is sampled again.
pub fn cadence(answered: bool, focus: &BTreeSet<String>, name: &str) -> Duration {
    if !answered {
        AWAY
    } else if focus.contains(name) {
        FOCUS
    } else {
        CADENCE
    }
}

#[derive(Default)]
struct Inbox {
    lines: Vec<String>,
    eof: bool,
}

#[derive(Default)]
struct Shared {
    inbox: Mutex<Inbox>,
    seq: Mutex<u64>,
    cv: Condvar,
}

impl Shared {
    fn inbox(&self) -> std::sync::MutexGuard<'_, Inbox> {
        self.inbox
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn bump(&self) {
        let mut n = self
            .seq
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *n += 1;
        self.cv.notify_all();
    }

    fn seen(&self) -> u64 {
        *self
            .seq
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// One long-lived connection running [`REMOTE_LOOP`]; dropped ⇒ killed and reaped.
pub struct Conn {
    child: Child,
    stdin: Option<ChildStdin>,
    shared: Arc<Shared>,
    /// Rounds answered on this connection.
    pub rounds: u64,
}

impl Conn {
    /// Start `cmd` (its environment cleared to what a probe child keeps,
    /// `crate::hosts::child_env`) with a reader of its lines.
    pub fn open(mut cmd: Command) -> Option<Conn> {
        crate::hosts::child_env(&mut cmd);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = cmd.spawn().ok()?;
        let stdin = child.stdin.take();
        let Some(out) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        };
        let shared = Arc::new(Shared::default());
        let s = shared.clone();
        let reader = std::thread::Builder::new()
            .name("aib-host-sample-read".into())
            .spawn(move || {
                let mut r = BufReader::new(out);
                loop {
                    let mut buf = Vec::new();
                    match r.by_ref().take(LINE_MAX as u64).read_until(b'\n', &mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {}
                    }
                    let line = String::from_utf8_lossy(&buf).trim_end().to_owned();
                    {
                        let mut ib = s.inbox();
                        if ib.lines.len() < LINES_MAX || line == END {
                            ib.lines.push(line);
                        }
                    }
                    s.bump();
                }
                s.inbox().eof = true;
                s.bump();
            });
        let mut conn = Conn {
            child,
            stdin,
            shared,
            rounds: 0,
        };
        if reader.is_err() {
            conn.close();
            return None;
        }
        Some(conn)
    }

    /// One round: write `s`, read lines up to [`END`] within `limit` (the registered timer
    /// `host.sample_wait`, woken by each line). The lines and how long it took, or why not.
    pub fn round(&mut self, limit: Duration) -> Result<(Vec<String>, Duration), &'static str> {
        let start = Instant::now();
        self.shared.inbox().lines.clear();
        let mut seen = self.shared.seen();
        let wrote = self
            .stdin
            .as_mut()
            .map(|w| w.write_all(b"s\n").and_then(|()| w.flush()));
        if !matches!(wrote, Some(Ok(()))) {
            return Err(GONE);
        }
        let op = crate::timers::HOST_SAMPLE_WAIT.begin(Some(start + limit));
        loop {
            {
                let mut ib = self.shared.inbox();
                if let Some(i) = ib.lines.iter().position(|l| l == END) {
                    let mut got: Vec<String> = ib.lines.drain(..=i).collect();
                    got.pop();
                    self.rounds += 1;
                    return Ok((got, start.elapsed()));
                }
                if ib.eof {
                    return Err(GONE);
                }
            }
            if !op.tick_or_wake(&self.shared.seq, &self.shared.cv, &mut seen) {
                return Err(NO_ANSWER);
            }
        }
    }

    fn close(&mut self) {
        // closing its stdin ends the remote loop; the kill is for one that hangs
        self.stdin = None;
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Conn {
    fn drop(&mut self) {
        self.close();
    }
}

/// The ssh to one machine through `jump`, running [`REMOTE_LOOP`] instead of the hosts
/// file's status command: the hosts file's own arguments, the last one (the remote command)
/// replaced by the constant.
pub fn ssh_cmd(ssh: &Path, h: &HostCfg, jump: Option<&str>) -> Command {
    let mut a = aib_lease::hosts::ssh_args_timeout(h, jump, CONNECT_S);
    if let Some(last) = a.last_mut() {
        *last = REMOTE_LOOP.to_owned();
    }
    let mut c = Command::new(ssh);
    c.args(a);
    c
}

/// One machine's sampling state, kept between rounds.
#[derive(Default)]
pub struct HostState {
    conn: Option<Conn>,
    next_at: Option<Instant>,
    ticks: Option<Ticks>,
    slow: u64,
    /// The last try went the direct way and failed: the next goes by `jump_fallback`.
    by_fallback: bool,
}

/// One round for `h`: its sample (stored by the caller) and when to come back.
fn sample_host(
    h: &HostCfg,
    st: &mut HostState,
    focus: &BTreeSet<String>,
    ssh: Option<&Path>,
    low_free_gb: u64,
) -> Value {
    let now = crate::sessions::now_rfc3339();
    let epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    let away = |why: &str, st: &mut HostState| {
        st.next_at = Some(Instant::now() + AWAY);
        json!({"state": "offline", "why": why, "sampled_at": now, "sampled_epoch": epoch,
               "cadence_s": AWAY.as_secs()})
    };
    if h.os == "windows" {
        st.next_at = Some(Instant::now() + AWAY);
        return json!({"state": "unsupported", "why": NOT_WINDOWS, "sampled_at": now,
                      "sampled_epoch": epoch, "cadence_s": AWAY.as_secs()});
    }
    let Some(ssh) = ssh else {
        return away(crate::hosts::NO_SYSTEM_SSH, st);
    };
    let first = st.conn.is_none();
    if first {
        let jump = match (st.by_fallback, h.jump_fallback.as_deref()) {
            (true, Some(fb)) => Some(fb),
            _ => h.jump.as_deref(),
        };
        st.conn = Conn::open(ssh_cmd(ssh, h, jump));
    }
    let Some(conn) = st.conn.as_mut() else {
        return away(NOT_STARTED, st);
    };
    let limit = if first {
        FIRST_ROUND_LIMIT
    } else {
        ROUND_LIMIT
    };
    match conn.round(limit) {
        Ok((lines, took)) => {
            if !first && took > SLOW {
                st.slow += 1;
            }
            let (mut f, ticks) = read_round(&lines, st.ticks, low_free_gb);
            st.ticks = ticks;
            let every = cadence(true, focus, &h.name);
            st.next_at = Some(Instant::now() + every);
            f.insert("state".into(), json!("ok"));
            f.insert("sampled_at".into(), json!(now));
            f.insert("sampled_epoch".into(), json!(epoch));
            f.insert("cadence_s".into(), json!(every.as_secs()));
            f.insert("round_ms".into(), json!(took.as_millis() as u64));
            f.insert("slow_rounds".into(), json!(st.slow));
            Value::Object(f)
        }
        Err(why) => {
            // killed and reaped; the next try is a new connection, by the fallback jump once
            st.conn = None;
            st.ticks = None;
            st.by_fallback = !st.by_fallback && h.jump_fallback.is_some();
            away(why, st)
        }
    }
}

/// `age_s` of each kept sample, from its `sampled_epoch`, for the stream's answer.
pub fn aged(kept: &mut BTreeMap<String, Value>, now_epoch: f64) {
    for v in kept.values_mut() {
        if let Some(e) = v.get("sampled_epoch").and_then(Value::as_f64) {
            v["age_s"] = json!((now_epoch - e).max(0.0).round() as u64);
        }
    }
}

static RUNNING: AtomicBool = AtomicBool::new(false);
static WAKE: Mutex<u64> = Mutex::new(0);
static WAKE_CV: Condvar = Condvar::new();

/// A heartbeat came: the sampler looks again now (a panel opened is sampled at once).
pub fn nudge() {
    let mut n = WAKE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *n += 1;
    WAKE_CV.notify_all();
}

/// Whether the sampler thread runs now.
pub fn running() -> bool {
    RUNNING.load(Ordering::SeqCst)
}

fn plugin_on() -> bool {
    crate::plugins_page::home_now()
        .is_some_and(|h| crate::plugins_page::builtin_on(&h, crate::host_plugin::PLUGIN))
}

/// Start the sampler thread unless it runs (called by a visible heartbeat).
pub fn ensure() {
    if RUNNING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    let started = std::thread::Builder::new()
        .name("aib-host-sampler".into())
        .spawn(run);
    if started.is_err() {
        RUNNING.store(false, Ordering::SeqCst);
    }
}

/// The hosts file's machines other than this one (`"ssh": "local"`).
fn lease_hosts() -> Vec<HostCfg> {
    aib_lease::hosts::load_config()
        .map(|(_, cfg)| cfg.into_iter().filter(|h| h.ssh != "local").collect())
        .unwrap_or_default()
}

fn run() {
    let mut hosts: BTreeMap<String, HostState> = BTreeMap::new();
    let ssh = crate::host_ssh::system_ssh().ok();
    let mut seen = *WAKE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    loop {
        let looking = crate::host_plugin::looking_now(crate::host_plugin::PLUGIN);
        let Some(focus) = looking.filter(|_| plugin_on()) else {
            // nobody looks or the plugin is off: every ssh closed, the thread ends; a
            // heartbeat that came while this decided starts it again here
            hosts.clear();
            RUNNING.store(false, Ordering::SeqCst);
            let again = crate::host_plugin::looking_now(crate::host_plugin::PLUGIN).is_some()
                && plugin_on()
                && RUNNING
                    .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok();
            if again {
                continue;
            }
            return;
        };
        let low = crate::plugins_page::home_now()
            .map(|h| crate::host_limits::read_limits(&h).0.low_free_gb)
            .unwrap_or(crate::host_limits::LOW_DEFAULT);
        let cfg = lease_hosts();
        hosts.retain(|name, _| cfg.iter().any(|h| &h.name == name));
        let now = Instant::now();
        let due: Vec<&HostCfg> = cfg
            .iter()
            .filter(|h| {
                let st = hosts.entry(h.name.clone()).or_default();
                // a panel just opened is sampled at once, then every FOCUS
                let opened = focus.contains(&h.name) && st.next_at.is_some_and(|t| t > now + FOCUS);
                opened || st.next_at.is_none_or(|t| t <= now)
            })
            .collect();
        if !due.is_empty() {
            let mut work: Vec<(&HostCfg, HostState)> = due
                .into_iter()
                .map(|h| (h, hosts.remove(&h.name).unwrap_or_default()))
                .collect();
            let got: Vec<Value> = std::thread::scope(|s| {
                let js: Vec<_> = work
                    .iter_mut()
                    .map(|(h, st)| {
                        let (h, focus, ssh) = (*h, &focus, ssh.as_deref());
                        s.spawn(move || sample_host(h, st, focus, ssh, low))
                    })
                    .collect();
                js.into_iter()
                    .map(|j| {
                        j.join().unwrap_or_else(
                            |_| json!({"state": "offline", "why": "sampler failed"}),
                        )
                    })
                    .collect()
            });
            let mut kept = crate::host_plugin::samples();
            for ((h, st), v) in work.into_iter().zip(got) {
                kept.insert(h.name.clone(), v);
                hosts.insert(h.name.clone(), st);
            }
        }
        let next = hosts
            .values()
            .filter_map(|s| s.next_at)
            .min()
            .unwrap_or_else(|| Instant::now() + CADENCE);
        let op = crate::timers::HOST_SAMPLE_CADENCE.begin(Some(next));
        let _ = op.tick_or_wake(&WAKE, &WAKE_CV, &mut seen);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(s: &str) -> Vec<String> {
        s.lines().map(str::to_owned).collect()
    }

    /// Spec r3 §5 / §8: a macOS round and a Linux round read into the same fields; Linux CPU is
    /// the busy ticks between two rounds (none on the first); a value not read is left out, never
    /// 0; free space under 25 GB is low; the panel's host is sampled every 10 s, the rest every
    /// 30 s, one that did not answer every 120 s.
    #[test]
    fn a_host_round_reads_cpu_memory_space_and_heat_on_macos_and_linux() {
        let mac = lines(
            "AIB os Darwin\nAIB ncpu 10\nAIB cpu_ps 250\nAIB memsize 17179869184\n\
             AIB pagesize 16384\nAIB vm_free 100000\nAIB vm_free 200000\nAIB vm_free 24288\n\
             AIB speed_limit 100\nAIB disk_kb 494384795 20971520\nnoise",
        );
        let (f, t) = read_round(&mac, None, 25);
        assert_eq!(f["os"], "macos");
        assert_eq!(f["cpu"]["used_pct"], 25.0, "reason: mac_cpu");
        assert_eq!(f["mem"]["total_gb"], 16.0);
        // free pages 324288 × 16 KiB = 4.95 GiB of 16 ⇒ 69.1 % used
        assert_eq!(f["mem"]["used_pct"], 69.1, "reason: mac_mem");
        assert_eq!(f["temp"]["speed_limit_pct"], 100.0);
        assert_eq!(f["disk"]["free_gb"], 20.0);
        assert_eq!(f["low"], true, "reason: low_not_said");
        assert_eq!(t, None);
        let linux1 = lines(
            "AIB os Linux\nAIB cpu_ticks 100 0 100 700 100 0 0 0 0 0\nAIB mem_total_kb 8000000\n\
             AIB mem_avail_kb 2000000\nAIB temp_milli_c 54321\nAIB disk_kb 100000000 52428800",
        );
        let (f1, t1) = read_round(&linux1, None, 25);
        assert!(f1.get("cpu").is_none(), "reason: first_round_cpu_guessed");
        assert_eq!(f1["mem"]["used_pct"], 75.0);
        assert_eq!(f1["temp"]["max_c"], 54.3);
        assert_eq!(f1["low"], false);
        assert_eq!(
            t1,
            Some(Ticks {
                busy: 200,
                total: 1000
            })
        );
        let linux2 = lines("AIB os Linux\nAIB cpu_ticks 400 0 100 900 100 0 0 0");
        let (f2, _) = read_round(&linux2, t1, 25);
        // busy 200 → 500, all 1000 → 1500 ⇒ 60 %
        assert_eq!(f2["cpu"]["used_pct"], 60.0, "reason: linux_cpu");
        assert!(f2.get("mem").is_none() && f2.get("disk").is_none() && f2.get("low").is_none());
        // nothing read ⇒ nothing said
        let (none, _) = read_round(&lines("AIB ncpu x\nAIB disk_kb 1\nAIB cpu_ps -3"), None, 25);
        assert!(none.is_empty(), "reason: unread_value_said {none:?}");
        let focus = BTreeSet::from(["andymini".to_owned()]);
        assert_eq!(cadence(true, &focus, "andymini"), FOCUS);
        assert_eq!(cadence(true, &focus, "linmini"), CADENCE);
        assert_eq!(
            cadence(false, &focus, "andymini"),
            AWAY,
            "reason: offline_fast"
        );
        let mut kept = BTreeMap::from([("a".to_owned(), json!({"sampled_epoch": 100.0}))]);
        aged(&mut kept, 130.4);
        assert_eq!(kept["a"]["age_s"], 30);
    }

    /// Spec r3 §8: one connection answers round after round (this computer's own `/bin/sh` runs
    /// the same fixed loop the remote does, so the commands themselves are checked here: a
    /// macOS or Linux test machine reads its own numbers); a loop that never ends its answer is
    /// killed at the limit; the remote command is the constant, never a hosts-file word.
    #[cfg(unix)]
    #[test]
    fn a_host_connection_answers_each_round_and_one_that_hangs_is_cut() {
        let mut sh = Command::new("/bin/sh");
        sh.args(["-c", REMOTE_LOOP]);
        let mut c = Conn::open(sh).expect("sh started");
        let (first, _) = c.round(FIRST_ROUND_LIMIT).expect("reason: first_round");
        let (f, t) = read_round(&first, None, 25);
        let here = if cfg!(target_os = "macos") {
            "macos"
        } else {
            "linux"
        };
        assert_eq!(f["os"], here, "reason: own_os {first:?}");
        assert!(
            f["disk"]["total_gb"].as_f64().is_some_and(|g| g > 0.0),
            "reason: no_disk {first:?}"
        );
        assert!(
            f["mem"]["total_gb"].as_f64().is_some_and(|g| g > 0.0),
            "reason: no_mem {first:?}"
        );
        // macOS reads CPU each round; Linux keeps the ticks for the next one
        if cfg!(target_os = "macos") {
            assert!(f.get("cpu").is_some(), "reason: no_cpu {first:?}");
        } else {
            assert!(t.is_some(), "reason: no_ticks {first:?}");
        }
        let (second, _) = c.round(ROUND_LIMIT).expect("reason: second_round");
        let (f2, _) = read_round(&second, t, 25);
        assert_eq!(f2["os"], here, "reason: second_round_read {second:?}");
        assert_eq!(c.rounds, 2, "reason: not_one_connection");
        drop(c);
        // a loop that never says END: cut at the limit, the child reaped
        let mut hang = Command::new("/bin/sh");
        hang.args(["-c", "while read -r w; do echo AIB os Linux; done"]);
        let mut c = Conn::open(hang).expect("sh started");
        let t0 = Instant::now();
        assert_eq!(
            c.round(Duration::from_millis(300)),
            Err(NO_ANSWER),
            "reason: hang_not_cut"
        );
        assert!(t0.elapsed() < Duration::from_secs(3), "reason: hang_waited");
        // one that exits is gone, not waited for
        let mut ends = Command::new("/bin/sh");
        ends.args(["-c", "exit 0"]);
        let mut c = Conn::open(ends).expect("sh started");
        assert_eq!(
            c.round(ROUND_LIMIT).map(|_| ()),
            Err(GONE),
            "reason: ended_not_seen"
        );
        // the ssh's remote command is the constant: no hosts-file word in it
        let h = HostCfg {
            name: "nick$(id)".into(),
            ssh: "user@10.0.0.9".into(),
            jump: None,
            jump_fallback: None,
            os: "macos".into(),
            order: 0,
            kinds: None,
            identity: None,
            last_resort: false,
        };
        let cmd = ssh_cmd(Path::new("/usr/bin/ssh"), &h, None);
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args.last().map(String::as_str),
            Some(REMOTE_LOOP),
            "reason: remote_not_constant"
        );
        assert!(!REMOTE_LOOP.contains("nick") && !REMOTE_LOOP.contains("10.0.0.9"));
        assert_eq!(args[args.len() - 2], "user@10.0.0.9");
    }
}
