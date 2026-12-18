//! 「AIB 主機」's sampler (DRAFT-aib-plugin-spec-v1 r3 §5 / §8; 9ad07 12-15): how busy each
//! aib-lease test machine is, read only while a page looks at the host bar.
//!
//! - One long-lived ssh per machine (the system's own ssh by absolute path, the hosts file's
//!   arguments: BatchMode, no agent, no forwarding, connect timeout [`CONNECT_S`]), with
//!   [`FORCED`] before `--` over whatever `~/.ssh/config` says: no ControlMaster (a master it
//!   forks would outlive the close; one someone else opened would carry their forwardings), no
//!   new host key taken by a background aibd, no local or remote command of the config's
//!   (afb95 REVIEW-host-sampler-96bfbdb729 M1–M3). Before each new connection `ssh -G` with the
//!   same arguments ([`config_ok`], [`CONFIG_LIMIT`]): the forced values took, no ProxyCommand,
//!   else no connection; where it really goes (`reach`: host, port, user, jump) is shown to the
//!   built-in page. These reduce harm and show it; the config and the hosts file are the same
//!   user's files, so they are no line of defence. Its process group is killed at the close (a
//!   `-J` jump's ssh is a grandchild). The remote side runs
//!   [`REMOTE_LOOP`], a fixed read-a-line loop: each round aibd writes `s` and reads lines up to
//!   [`END`]. The remote command is this constant only: no word of the hosts file (name,
//!   address, user) is put in it (afb95 spec r2 review N6).
//! - This machine (9ad07 12-18, Andy 「主機至少要有本機」): always the bar's first row, in a
//!   preview too, read with no ssh: macOS / Linux run [`REMOTE_LOOP`] by [`LOCAL_SHELL`] here
//!   ([`local_cmd`]); Windows reads aib-lease's sysinfo round in this process (no program
//!   started). A preview samples it alone ([`hosts_for`] is empty there).
//! - Cadence: [`CADENCE`]; the host whose panel is open [`FOCUS`]; one that did not answer
//!   [`AWAY`]. Nobody looking (`host_plugin::looking_now` is `None`, [`crate::host_plugin::WATCH_TTL`])
//!   or the plugin off ⇒ every ssh is closed and the thread ends.
//! - A round over [`SLOW`] is counted slow; no [`END`] within [`ROUND_LIMIT`] (the first round
//!   of a new connection [`FIRST_ROUND_LIMIT`]: it also connects) ⇒ that ssh is killed and the
//!   machine shown offline.
//! - Read: macOS `sysctl`, `ps`, `vm_stat`, `pmset -g therm`, `vm.swapusage`, `df`; Linux
//!   `/proc/stat` (busy ticks between two rounds, so the remote never waits), `/proc/meminfo`
//!   (with swap), the thermal zones, `df`; both `aib lease status --json` (who holds the
//!   machine, since when, how many wait: [`LEASE_WHAT_MAX`]). A Windows machine is not sampled:
//!   `not_yet_windows_verified`.
//! - macOS heat without admin rights is no degrees (9ad07 measured 12-17 22:38 on three Macs):
//!   `pmset -g therm`'s three "No … has been recorded" notes and no speed limit under 100 is
//!   `normal`; a speed limit under 100 is `throttled`; a recorded warning level `warning`
//!   (the recorded-level line's words are not measured yet: any "warning level" line that is
//!   not a "No …" note counts). Anything else: no `temp`.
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
pub const LINES_MAX: usize = 512;
/// `why` when the round had no answer in time.
pub const NO_ANSWER: &str = "no answer in time";
/// `why` when the ssh ended.
pub const GONE: &str = "connection ended";
/// `why` when it did not start.
pub const NOT_STARTED: &str = "ssh did not start";
/// `why` for a Windows machine (spec r3 §8).
pub const NOT_WINDOWS: &str = "not_yet_windows_verified";
/// `why` when ssh said the host's key is not in known_hosts (StrictHostKeyChecking=yes: the
/// owner connects once first; afb95 dfec798762 N9).
pub const HOST_KEY_UNKNOWN: &str = "host key not known";
/// The most of a connection's stderr kept (the rest is read and dropped, so ssh never blocks).
pub const ERR_MAX: usize = 2048;

/// What an ended connection's stderr says ⇒ its `why`.
pub fn why_from_stderr(text: &str) -> &'static str {
    if text.contains("Host key verification failed") {
        HOST_KEY_UNKNOWN
    } else {
        GONE
    }
}
/// Forced over `~/.ssh/config` on every sampler ssh and its `-G`, before `--` (the first value
/// on the command line wins).
pub const FORCED: [&str; 11] = [
    "ControlMaster=no",
    "ControlPath=none",
    "ControlPersist=no",
    "PermitLocalCommand=no",
    "RemoteCommand=none",
    "RequestTTY=no",
    "ForwardX11=no",
    "StrictHostKeyChecking=yes",
    "UpdateHostKeys=no",
    // only the keys named for this host, never the account's defaults (9ad07 R33)
    "IdentitiesOnly=yes",
    // the local agent never offered to the far end (9ad07 12-15 q_ff226)
    "ForwardAgent=no",
];
/// `ssh -G`'s answer by then, or no connection.
pub const CONFIG_LIMIT: Duration = Duration::from_secs(3);
/// The most of `ssh -G`'s answer read.
pub const CONFIG_MAX: u64 = 64 * 1024;
/// `why`: `-G` shows a forced value did not take.
pub const OVERRIDE_FAILED: &str = "ssh_config_override_failed";
/// `why`: the config gives this host a ProxyCommand (a program of the config's, run locally).
pub const PROXY_COMMAND: &str = "ssh_config_proxy_command";
/// `why`: the connection would offer the owner's own key `id_rsa` (9ad07 12-15, R33: a seat
/// reaches a test machine by its own key's alias, never the owner's).
pub const OWNER_KEY: &str = "ssh_config_owner_key";
/// The owner's own key's file name.
pub const OWNER_KEY_FILE: &str = "id_rsa";
/// `why`: `-G` failed, timed out or was not understood.
pub const CONFIG_UNREAD: &str = "ssh_config_not_read";

/// The fixed remote loop: `s` ⇒ one sample, `p` ⇒ the clean plan's sizes under `~/wt.noindex`
/// ([`crate::host_clean`]: `tgt-*` and `*.bundle` only, listed, nothing deleted), each then
/// [`END`]; anything else ⇒ exit. Each round's
/// commands read `/dev/null`, never the line aibd writes next. POSIX sh, also run as is by a
/// zsh or bash login shell (no glob: zsh stops at one that matches nothing).
pub const REMOTE_LOOP: &str = r#"while read -r w; do case "$w" in p) { W="$HOME/wt.noindex"; L=$(PATH="$HOME/.local/bin:/opt/homebrew/bin:/usr/local/bin:$PATH" aib lease status --json | tr -d '\n' | head -c 16384); echo "AIBP lease $L"; find "$W" -mindepth 1 -maxdepth 1 -type d -name 'tgt-*' | while IFS= read -r d; do r=$(find "$d" -mmin -1440 -print | head -n 1 | wc -l | tr -d ' '); if pgrep -f "$d" >/dev/null; then u=1; else u=0; fi; k=$(du -sk "$d" | cut -f1); echo "AIBP tgt ${d##*/} ${k:-x} $r $u"; find "$d" -maxdepth 1 -type f -name 'IN-USE-BY-*.txt' | while IFS= read -r f; do echo "AIBP inuse ${d##*/} $(head -c 300 "$f" | tr -c 'A-Za-z0-9._:=@-' ' ')"; done; done; find "$W" -mindepth 1 -maxdepth 1 -type f -name '*.bundle' -mmin +10080 | while IFS= read -r b; do k=$(du -sk "$b" | cut -f1); echo "AIBP bundle ${b##*/} ${k:-x}"; done; } </dev/null 2>/dev/null; echo @@end;; s) { o=$(uname -s); echo "AIB os $o"; if [ "$o" = Darwin ]; then echo "AIB ncpu $(sysctl -n hw.ncpu)"; echo "AIB cpu_ps $(ps -A -o %cpu= | awk '{s+=$1} END {print s+0}')"; echo "AIB memsize $(sysctl -n hw.memsize)"; vm_stat | awk '/page size of/ {print "AIB pagesize", $8} /^Pages (free|inactive|speculative):/ {gsub(/\./, "", $NF); print "AIB vm_free", $NF}'; pmset -g therm | awk -F= '/CPU_Speed_Limit/ {gsub(/ /, "", $2); print "AIB speed_limit", $2} /^Note: No (thermal warning level|performance warning level|CPU power status) has been recorded/ {n++; next} /[Ww]arning [Ll]evel/ {print "AIB therm_warn"; next} /^CPU_[A-Za-z_]+ *=/ || /^[ \t]*$/ {next} {o++} END {print "AIB therm_notes", n+0; print "AIB therm_other", o+0}'; sysctl -n vm.swapusage | awk '{print "AIB swap_mac", $3, $6}'; b=$(sysctl -n kern.boottime | sed -n 's/^{ sec = \([0-9]*\),.*/\1/p'); [ -n "$b" ] && echo "AIB up_s $(( $(date +%s) - b ))"; else head -n 1 /proc/stat | sed 's/^cpu */AIB cpu_ticks /'; awk '/^MemTotal:/ {print "AIB mem_total_kb", $2} /^MemAvailable:/ {print "AIB mem_avail_kb", $2} /^SwapTotal:/ {print "AIB swap_total_kb", $2} /^SwapFree:/ {print "AIB swap_free_kb", $2}' /proc/meminfo; awk '{print "AIB up_s", int($1)}' /proc/uptime; find -L /sys/class/thermal -maxdepth 2 -name temp -path '*thermal_zone*' | xargs cat | sort -n | tail -n 1 | sed 's/^/AIB temp_milli_c /'; fi; df -Pk "$HOME" | awk 'NR==2 {print "AIB disk_kb", $2, $4}'; PATH="$HOME/.local/bin:/opt/homebrew/bin:/usr/local/bin:$PATH" aib lease status --json | awk '/^  "state": |^    "(owner|what|acquired_at)": / {sub(/^ +"/, ""); sub(/,$/, ""); k = $0; sub(/".*/, "", k); v = $0; sub(/^[^"]*": /, "", v); print "AIB lease_" k, v} /^  "queue": \[\],?$/ {print "AIB lease_queue 0"} /^  "queue": \[$/ {q = 1; c = 0; next} q && /^    \{/ {c++} q && /^  \]/ {print "AIB lease_queue", c; q = 0}'; } </dev/null 2>/dev/null; echo @@end;; *) exit 0;; esac; done"#;

/// A lease's `what` shown at most, in characters (the panel reads the whole lease).
pub const LEASE_WHAT_MAX: usize = 60;
/// Direction marks dropped from a lease's `what` (they turn text around on the page).
const BIDI: [char; 9] = [
    '\u{200e}', '\u{200f}', '\u{202a}', '\u{202b}', '\u{202c}', '\u{202d}', '\u{202e}', '\u{2066}',
    '\u{2067}',
];
/// Swap used from this share on is said `high` (SPEC-hostbar-look-9ad07-1217: 80 %).
pub const SWAP_HIGH_PCT: f64 = 80.0;
/// `pmset -g therm`'s notes when nothing is recorded (thermal, performance, CPU power).
pub const THERM_NOTES: u64 = 3;

/// macOS `vm.swapusage`'s `1024.00M`-style size ⇒ bytes.
fn swap_size(s: &str) -> Option<f64> {
    let s = s.trim();
    let unit = match s.chars().last()? {
        'K' => 1024.0,
        'M' => 1024.0 * 1024.0,
        'G' => GIB,
        'T' => GIB * 1024.0,
        _ => return None,
    };
    s[..s.len() - 1]
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n >= 0.0)
        .map(|n| n * unit)
}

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

/// `<total> <part>` as two finite non-negative numbers with the total over 0 and the part not
/// over it (afb95 appendix 2 condition 4: else the field is dropped, never clamped).
fn total_used(v: &str) -> Option<(f64, f64)> {
    let n: Vec<f64> = v
        .split_whitespace()
        .map(|x| x.parse::<f64>().ok().filter(|n| n.is_finite() && *n >= 0.0))
        .collect::<Option<_>>()?;
    match n[..] {
        [total, part] if total > 0.0 && part <= total => Some((total, part)),
        _ => None,
    }
}

/// Where the Windows sampler is installed, relative to the ssh login folder (as
/// `aib_lease::hosts::WINDOWS_PROBE`).
pub const WIN_EXE: &str = r".ez2-aib\bin\aib-lease.exe";
/// certutil's last line when it hashed the file.
pub const CERTUTIL_TAIL: &str = "CertUtil: -hashfile command completed successfully.";
/// The line the Windows loop prints after certutil: its exit code.
pub const CERTUTIL_RC: &str = "AIB certutil_rc ";
/// certutil missing, failed, or printed anything but its fixed lines.
pub const CERTUTIL_UNREAD: &str = "certutil output not read";

/// certutil's answer for [`WIN_EXE`] ⇒ its SHA-256 in lowercase, or [`CERTUTIL_UNREAD`]
/// (afb95 appendix 2 condition 1): exactly the fixed head (`SHA256 hash of <file>:`; older
/// Windows `SHA256 hash of file <file>:`), one line of 64 hex (spaces taken out: older Windows
/// prints a space every two; either case), the fixed tail, and an exit code of 0. A line more
/// or less, another language, a missing certutil, a non-zero code ⇒ not read, never a guess.
pub fn certutil_hash(lines: &[String]) -> Result<String, &'static str> {
    let [head, hex, tail, rc] = lines else {
        return Err(CERTUTIL_UNREAD);
    };
    let heads = [
        format!("SHA256 hash of {WIN_EXE}:"),
        format!("SHA256 hash of file {WIN_EXE}:"),
    ];
    let hex: String = hex.chars().filter(|c| *c != ' ').collect();
    let ok = heads.contains(head)
        && tail == CERTUTIL_TAIL
        && rc.strip_prefix(CERTUTIL_RC) == Some("0")
        && hex.len() == 64
        && hex.chars().all(|c| c.is_ascii_hexdigit());
    if !ok {
        return Err(CERTUTIL_UNREAD);
    }
    Ok(hex.to_ascii_lowercase())
}

/// One round's lines ⇒ its fields (`os`, `cpu`, `mem`, `disk`, `temp`, `swap`, `lease`, `up_s`, `low`:
/// free space under the owner's `low_free_gb`, [`crate::host_limits`]) and the CPU ticks to keep
/// for the next round. A value not read is left out, never 0.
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
    let (mut speed, mut notes, mut warned, mut other) = (None, None, false, None);
    let (mut swap_all, mut swap_used, mut swap_free_kb) = (None, None, None);
    let (mut cpu_pct, mut mem_b) = (None, None);
    let mut lease = Map::new();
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
                    "Windows" => "windows",
                    _ => "other",
                };
                f.insert("os".into(), json!(os));
            }
            "ncpu" => ncpu = num(v).filter(|n| *n > 0.0),
            // Windows' `aib-lease sample-loop` (afb95 appendix 2 condition 4): a number out of
            // its range drops its field, never clamped into it
            "cpu_pct" => cpu_pct = num(v).filter(|p| *p <= 100.0),
            "mem_b" => mem_b = total_used(v),
            "swap_b" => {
                if let Some((all, used)) = total_used(v) {
                    (swap_all, swap_used) = (Some(all), Some(used));
                }
            }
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
            "speed_limit" => speed = num(v),
            "therm_notes" => notes = v.trim().parse::<u64>().ok(),
            "therm_other" => other = v.trim().parse::<u64>().ok(),
            // 9ad07 12-17: how long the machine has been up, every OS (the large layer shows it)
            "up_s" => {
                if let Ok(n) = v.trim().parse::<u64>() {
                    f.insert("up_s".into(), json!(n));
                }
            }
            "therm_warn" => warned = true,
            "swap_mac" => {
                let n: Vec<f64> = v.split_whitespace().filter_map(swap_size).collect();
                if let [all, used] = n[..] {
                    (swap_all, swap_used) = (Some(all), Some(used));
                }
            }
            "swap_total_kb" => swap_all = num(v).map(|n| n * 1024.0),
            "swap_free_kb" => swap_free_kb = num(v),
            "lease_state" | "lease_queue" | "lease_owner" | "lease_what" | "lease_acquired_at" => {
                let key = &k["lease_".len()..];
                let val = serde_json::from_str::<Value>(v.trim()).ok();
                let val = match (key, val) {
                    ("queue", Some(q)) => q.as_u64().map(Value::from),
                    // foreign text (9ad07 12-17: it may hold a path or a host's name): cut, and
                    // no control or direction character kept
                    ("what", Some(Value::String(w))) => Some(Value::from(
                        w.chars()
                            .filter(|c| !c.is_control() && !BIDI.contains(c))
                            .take(LEASE_WHAT_MAX)
                            .collect::<String>(),
                    )),
                    (_, Some(Value::String(t))) => Some(Value::from(t)),
                    _ => None,
                };
                if let Some(val) = val {
                    let key = if key == "acquired_at" { "since" } else { key };
                    lease.entry(key).or_insert(val);
                }
            }
            "temp_milli_c" => {
                if let Some(n) = num(v) {
                    f.insert("temp".into(), json!({"max_c": one_place(n / 1000.0)}));
                }
            }
            "disk_kb" => {
                // afb95 appendix 2 condition 4 on every OS: free over the total, or no total ⇒ no disk
                if let Some((total, free)) = total_used(v) {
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
        _ if cpu_pct.is_some() => cpu_pct.map(one_place),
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
        _ if mem_b.is_some() => mem_b,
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
    // macOS heat: no degrees without admin rights; what pmset says, or nothing
    // 9ad07 12-17: pmset not read, or a line it printed not known ⇒ not read, never normal
    let state = if other != Some(0) {
        None
    } else if speed.is_some_and(|p| p < 100.0) {
        Some("throttled")
    } else if warned {
        Some("warning")
    } else if speed.is_some() || notes == Some(THERM_NOTES) {
        Some("normal")
    } else {
        None
    };
    if let Some(state) = state {
        let mut t = json!({"state": state});
        if let Some(p) = speed {
            t["speed_limit_pct"] = json!(p);
        }
        f.insert("temp".into(), t);
    }
    if let (None, Some(all), Some(free)) = (swap_used, swap_all, swap_free_kb) {
        swap_used = Some((all - free * 1024.0).max(0.0));
    }
    if let (Some(all), Some(used)) = (swap_all.filter(|a| *a > 0.0), swap_used) {
        let p = pct(used, all);
        f.insert(
            "swap".into(),
            json!({"total_gb": one_place(all / GIB), "used_gb": one_place(used / GIB),
                   "used_pct": p, "high": p.is_some_and(|p| p >= SWAP_HIGH_PCT)}),
        );
    }
    if lease.contains_key("state") {
        f.insert("lease".into(), Value::Object(lease));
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
    /// The first [`ERR_MAX`] bytes of its stderr, once it has ended.
    err: Option<std::thread::JoinHandle<String>>,
}

impl Conn {
    /// Start `cmd` (its environment cleared to what a probe child keeps,
    /// `crate::hosts::child_env`) with a reader of its lines.
    pub fn open(mut cmd: Command) -> Option<Conn> {
        crate::hosts::child_env(&mut cmd);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        own_group(&mut cmd);
        let mut child = cmd.spawn().ok()?;
        let stdin = child.stdin.take();
        let err = child.stderr.take().and_then(|mut e| {
            std::thread::Builder::new()
                .name("aib-host-sample-err".into())
                .spawn(move || {
                    let mut kept = Vec::new();
                    let mut buf = [0u8; 512];
                    while let Ok(n) = e.read(&mut buf) {
                        if n == 0 {
                            break;
                        }
                        let room = ERR_MAX.saturating_sub(kept.len());
                        kept.extend_from_slice(&buf[..n.min(room)]);
                    }
                    String::from_utf8_lossy(&kept).into_owned()
                })
                .ok()
        });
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
            err,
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
        self.ask(b"s\n", limit, &crate::timers::HOST_SAMPLE_WAIT)
    }

    /// One fixed word of [`REMOTE_LOOP`] (`s` a sample, `p` a clean plan), its lines read up to
    /// [`END`] within `limit` on `timer`.
    pub fn ask(
        &mut self,
        word: &'static [u8],
        limit: Duration,
        timer: &'static crate::timers::Timer,
    ) -> Result<(Vec<String>, Duration), &'static str> {
        let start = Instant::now();
        self.shared.inbox().lines.clear();
        let mut seen = self.shared.seen();
        let wrote = self
            .stdin
            .as_mut()
            .map(|w| w.write_all(word).and_then(|()| w.flush()));
        if !matches!(wrote, Some(Ok(()))) {
            return Err(GONE);
        }
        let op = timer.begin(Some(start + limit));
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

    /// Why an ended connection ended: closed (its group killed), then its stderr read
    /// ([`why_from_stderr`]).
    pub fn ended_why(&mut self) -> &'static str {
        self.close();
        let text = self
            .err
            .take()
            .and_then(|j| j.join().ok())
            .unwrap_or_default();
        why_from_stderr(&text)
    }

    fn close(&mut self) {
        // closing its stdin ends the remote loop; the kill is for one that hangs, its group
        // for a `-J` jump's ssh under it
        self.stdin = None;
        kill_group(&self.child);
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Conn {
    fn drop(&mut self) {
        self.close();
    }
}

/// A child in its own process group (Unix), so [`kill_group`] reaches what it started.
fn own_group(c: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        c.process_group(0);
    }
    #[cfg(not(unix))]
    let _ = c;
}

/// SIGKILL to the child's group (Unix; Windows: the child alone, not_yet_windows_verified).
fn kill_group(child: &Child) {
    #[cfg(unix)]
    if let Ok(pid) = i32::try_from(child.id()) {
        let _ = nix::sys::signal::killpg(
            nix::unistd::Pid::from_raw(pid),
            nix::sys::signal::Signal::SIGKILL,
        );
    }
    #[cfg(not(unix))]
    let _ = child;
}

/// The ssh arguments to one machine through `jump`: the hosts file's own, [`FORCED`] put in
/// before `--`, and the remote command (the last one) replaced by [`REMOTE_LOOP`].
pub fn ssh_args(h: &HostCfg, jump: Option<&str>) -> Vec<String> {
    let mut a = aib_lease::hosts::ssh_args_timeout(h, jump, CONNECT_S);
    if let Some(last) = a.last_mut() {
        *last = REMOTE_LOOP.to_owned();
    }
    let at = a.iter().position(|x| x == "--").unwrap_or(a.len());
    let forced = FORCED
        .iter()
        .flat_map(|f| ["-o".to_owned(), (*f).to_owned()]);
    a.splice(at..at, forced);
    a
}

/// [`ssh_args`] for `ssh -G`: the same options, `-G`, `--` and the host; no remote command.
pub fn config_args(h: &HostCfg, jump: Option<&str>) -> Vec<String> {
    let a = ssh_args(h, jump);
    let at = a.iter().position(|x| x == "--").unwrap_or(a.len());
    let mut g: Vec<String> = a[..at].to_vec();
    g.extend(["-G".to_owned(), "--".to_owned(), h.ssh.clone()]);
    g
}

/// Where a connection really goes, as `ssh -G` says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reach {
    pub host: String,
    pub port: String,
    pub user: String,
    /// The config's or the hosts file's jump, if any.
    pub via: Option<String>,
}

/// `ssh -G`'s answer ⇒ where it goes, or why not to connect: a forced value that did not take
/// ([`OVERRIDE_FAILED`]), a ProxyCommand ([`PROXY_COMMAND`]), the owner's `id_rsa` among the
/// keys offered ([`OWNER_KEY`]; with no IdentityFile of its own ssh offers the defaults, id_rsa
/// among them), no host name ([`CONFIG_UNREAD`]).
pub fn config_ok(text: &str) -> Result<Reach, &'static str> {
    let mut kv: BTreeMap<String, String> = BTreeMap::new();
    let mut keys: Vec<String> = Vec::new();
    for l in text.lines() {
        if let Some((k, v)) = l.split_once(' ') {
            let k = k.to_ascii_lowercase();
            if k == "identityfile" {
                keys.push(v.trim().to_owned());
            }
            kv.entry(k).or_insert_with(|| v.trim().to_owned());
        }
    }
    let is = |k: &str, ok: &[&str]| kv.get(k).is_some_and(|v| ok.contains(&v.as_str()));
    let unset = |k: &str| kv.get(k).is_none_or(|v| v == "none");
    let forced = is("controlmaster", &["no", "false"])
        && unset("controlpath")
        && is("permitlocalcommand", &["no", "false"])
        && is("stricthostkeychecking", &["true", "yes"])
        && is("identitiesonly", &["yes", "true"])
        && is("forwardagent", &["no", "false"])
        && unset("remotecommand");
    if !forced {
        return Err(OVERRIDE_FAILED);
    }
    if !unset("proxycommand") {
        return Err(PROXY_COMMAND);
    }
    let owner_key = keys
        .iter()
        .any(|f| f.rsplit(['/', '\\']).next() == Some(OWNER_KEY_FILE));
    if owner_key {
        return Err(OWNER_KEY);
    }
    let host = kv
        .get("hostname")
        .filter(|h| !h.is_empty())
        .ok_or(CONFIG_UNREAD)?;
    Ok(Reach {
        host: host.clone(),
        port: kv.get("port").cloned().unwrap_or_default(),
        user: kv.get("user").cloned().unwrap_or_default(),
        via: kv.get("proxyjump").filter(|v| *v != "none").cloned(),
    })
}

/// Run `ssh -G` for `h` (the same cleared environment, [`CONFIG_LIMIT`], the registered timer
/// `host.sample_config_wait`) and [`config_ok`] its answer.
pub fn read_config(ssh: &Path, h: &HostCfg, jump: Option<&str>) -> Result<Reach, &'static str> {
    let mut c = Command::new(ssh);
    c.args(config_args(h, jump));
    crate::hosts::child_env(&mut c);
    c.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    own_group(&mut c);
    let mut child = c.spawn().map_err(|_| CONFIG_UNREAD)?;
    let reader = child.stdout.take().map(|out| {
        std::thread::spawn(move || {
            let mut s = String::new();
            let _ = out.take(CONFIG_MAX).read_to_string(&mut s);
            s
        })
    });
    let op = crate::timers::HOST_SAMPLE_CONFIG_WAIT.begin(Some(Instant::now() + CONFIG_LIMIT));
    let ok = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s.success(),
            Ok(None) => {}
            Err(_) => break false,
        }
        if !op.tick() {
            kill_group(&child);
            let _ = child.kill();
            let _ = child.wait();
            break false;
        }
    };
    let text = reader.and_then(|r| r.join().ok()).unwrap_or_default();
    if !ok {
        return Err(CONFIG_UNREAD);
    }
    config_ok(&text)
}

/// The ssh to one machine through `jump` ([`ssh_args`]).
pub fn ssh_cmd(ssh: &Path, h: &HostCfg, jump: Option<&str>) -> Command {
    let mut c = Command::new(ssh);
    c.args(ssh_args(h, jump));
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
    /// Where the open connection goes (`ssh -G`, read before it was opened).
    reach: Option<Reach>,
    /// This machine on Windows: the sysinfo round kept across rounds ([`local_sys_round`]).
    sys: Option<aib_lease::sampler::SysSource>,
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
        // ssh -G first: the forced values took and no ProxyCommand, else no connection
        match read_config(ssh, h, jump) {
            Ok(r) => st.reach = Some(r),
            Err(why) => {
                st.reach = None;
                return away(why, st);
            }
        }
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
            if let Some(r) = &st.reach {
                f.insert(
                    "reach".into(),
                    json!({"host": r.host, "port": r.port, "user": r.user, "via": r.via}),
                );
            }
            Value::Object(f)
        }
        Err(why) => {
            // an ended ssh says why on stderr (a host key not known); then killed and reaped,
            // the next try is a new connection, by the fallback jump once
            let why = match (why, st.conn.as_mut()) {
                (GONE, Some(c)) => c.ended_why(),
                (w, _) => w,
            };
            st.conn = None;
            st.ticks = None;
            st.by_fallback = !st.by_fallback && h.jump_fallback.is_some();
            away(why, st)
        }
    }
}

/// The local machine's row name when the hosts file has no `"ssh": "local"` machine (the page
/// shows its own words for this machine, never this name).
pub const LOCAL: &str = "local";
/// The page's kind of this machine's row ([`crate::host_plugin::rows`]).
pub const LOCAL_KIND: &str = "local";
/// This machine's sysinfo could not be read (Windows' in-process round).
pub const LOCAL_UNREAD: &str = "this machine could not be read";
/// The shell the local round runs [`REMOTE_LOOP`] with, by absolute path (no PATH lookup).
pub const LOCAL_SHELL: &str = "/bin/sh";

/// This machine (9ad07 12-18, Andy: 「主機至少要有本機」): the hosts file's `"ssh": "local"`
/// machine, or one named [`LOCAL`]. It is read with no ssh, in a preview too.
pub fn local_host(cfg: &[HostCfg]) -> HostCfg {
    cfg.iter()
        .find(|h| h.ssh == LOCAL)
        .cloned()
        .unwrap_or_else(|| HostCfg {
            name: LOCAL.into(),
            ssh: LOCAL.into(),
            jump: None,
            jump_fallback: None,
            os: std::env::consts::OS.into(),
            order: 0,
            kinds: None,
            identity: None,
            last_resort: false,
        })
}

/// The local round's command on macOS / Linux: [`REMOTE_LOOP`] by [`LOCAL_SHELL`], the same
/// words a test machine answers over ssh, so both rows read alike. No ssh, no `ssh -G`.
pub fn local_cmd() -> Command {
    let mut c = Command::new(LOCAL_SHELL);
    c.arg("-c").arg(REMOTE_LOOP);
    c
}

/// One round of this machine: macOS / Linux by [`local_cmd`]; Windows in aibd's own process
/// (aib-lease's sysinfo round, the words `aib-lease sample-loop` prints: no program started, no
/// PowerShell). Never ssh; there is no `reach`.
fn sample_local(
    name: &str,
    st: &mut HostState,
    focus: &BTreeSet<String>,
    windows: bool,
    low_free_gb: u64,
) -> Value {
    let now = crate::sessions::now_rfc3339();
    let epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    let first = st.conn.is_none() && st.sys.is_none();
    let got = if windows {
        local_sys_round(st)
    } else {
        if st.conn.is_none() {
            st.conn = Conn::open(local_cmd());
        }
        match st.conn.as_mut() {
            Some(c) => c.round(if first {
                FIRST_ROUND_LIMIT
            } else {
                ROUND_LIMIT
            }),
            None => Err(NOT_STARTED),
        }
    };
    match got {
        Ok((lines, took)) => {
            if !first && took > SLOW {
                st.slow += 1;
            }
            let (mut f, ticks) = read_round(&lines, st.ticks, low_free_gb);
            st.ticks = ticks;
            let every = cadence(true, focus, name);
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
            st.conn = None;
            st.sys = None;
            st.ticks = None;
            st.next_at = Some(Instant::now() + AWAY);
            json!({"state": "offline", "why": why, "sampled_at": now, "sampled_epoch": epoch,
                   "cadence_s": AWAY.as_secs()})
        }
    }
}

/// Windows' local round: one sysinfo `System` kept across rounds (CPU is the change since the
/// last one: none in the first), its lines as `aib-lease sample-loop` prints them.
fn local_sys_round(st: &mut HostState) -> Result<(Vec<String>, Duration), &'static str> {
    use aib_lease::sampler::Source;
    let t = Instant::now();
    if st.sys.is_none() {
        st.sys = aib_lease::sampler::SysSource::new();
    }
    let src = st.sys.as_mut().ok_or(LOCAL_UNREAD)?;
    let lines = aib_lease::sampler::round_lines(&src.read());
    Ok((lines, t.elapsed()))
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

/// Start the sampler thread unless it runs (called by a visible heartbeat). A preview starts it
/// too, for this machine only: its hosts list is empty, so it opens no ssh (r41 #8; 9ad07 12-18).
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

/// This machine ([`local_host`]) and the hosts file's other machines (none in a preview).
fn lease_hosts() -> (HostCfg, Vec<HostCfg>) {
    let cfg = aib_lease::hosts::load_config()
        .map(|(_, cfg)| cfg)
        .unwrap_or_default();
    (
        local_host(&cfg),
        hosts_for(crate::preview::is_preview(), cfg),
    )
}

/// r41 #8 (9ad07 12-16; afb95 REVIEW-r41-plans #8, REVIEW-r41-code): the machines sampled out
/// of `cfg`, none in a preview. ssh takes this user's own keys whatever HOME says (R33), so the
/// preview's usual way connects to no host. A hint, not a wall: this check runs in the
/// preview's own (not yet reviewed) build, which as the same user can read `~/.ssh` anyway.
pub fn hosts_for(preview: bool, cfg: Vec<HostCfg>) -> Vec<HostCfg> {
    if preview {
        return Vec::new();
    }
    cfg.into_iter().filter(|h| h.ssh != "local").collect()
}

fn run() {
    let mut hosts: BTreeMap<String, HostState> = BTreeMap::new();
    let mut here = HostState::default();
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
            here = HostState::default();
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
        let (local, cfg) = lease_hosts();
        hosts.retain(|name, _| cfg.iter().any(|h| &h.name == name));
        let now = Instant::now();
        // this machine first, with no ssh (9ad07 12-18): a panel just opened at once, then its cadence
        let opened = focus.contains(&local.name) && here.next_at.is_some_and(|t| t > now + FOCUS);
        if opened || here.next_at.is_none_or(|t| t <= now) {
            let v = sample_local(&local.name, &mut here, &focus, cfg!(windows), low);
            crate::host_plugin::samples().insert(local.name.clone(), v);
        }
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
            .chain(std::iter::once(&here))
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

    /// 9ad07 12-18 (Andy 「主機至少要有本機」): this machine is the hosts file's local one or one
    /// named `local`, never a host sampled over ssh, and its round is the same words a test
    /// machine answers, run by /bin/sh by absolute path.
    #[test]
    fn this_machine_is_read_without_ssh() {
        let host = |name: &str, ssh: &str| HostCfg {
            name: name.into(),
            ssh: ssh.into(),
            jump: None,
            jump_fallback: None,
            os: "macos".into(),
            order: 0,
            kinds: None,
            identity: None,
            last_resort: false,
        };
        let cfg = vec![host("box", "user@10.0.0.9"), host("me", LOCAL)];
        assert_eq!(local_host(&cfg).name, "me", "reason: local_not_the_files");
        assert_eq!(
            local_host(&cfg[..1]).name,
            LOCAL,
            "reason: local_missing_without_entry"
        );
        assert_eq!(local_host(&cfg[..1]).ssh, LOCAL, "reason: local_by_ssh");
        assert!(
            hosts_for(false, cfg.clone()).iter().all(|h| h.ssh != LOCAL),
            "reason: local_sampled_by_ssh"
        );
        let c = local_cmd();
        assert_eq!(c.get_program(), LOCAL_SHELL, "reason: local_shell_wrong");
        assert!(LOCAL_SHELL.starts_with('/'), "reason: local_shell_by_path");
        let args: Vec<_> = c
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            vec!["-c".to_owned(), REMOTE_LOOP.to_owned()],
            "reason: local_words_differ"
        );
    }

    /// Windows' local round in aibd's own process (sysinfo, no program started): its lines read
    /// as a test machine's, a field not read absent. Runs on every OS (sysinfo is everywhere).
    #[test]
    fn this_machines_own_round_reads_as_a_hosts() {
        let mut st = HostState::default();
        let focus = BTreeSet::new();
        let first = sample_local("me", &mut st, &focus, true, 1);
        assert_eq!(first["state"], "ok", "reason: local_sys_not_read {first}");
        assert!(first.get("reach").is_none(), "reason: local_has_reach");
        assert!(
            first["mem"]["total_gb"].as_f64().is_some_and(|g| g > 0.0),
            "reason: local_no_mem {first}"
        );
        assert!(first.get("cpu").is_none(), "reason: first_round_has_cpu");
        assert_eq!(
            first["os"],
            match std::env::consts::OS {
                "windows" => "windows",
                "macos" => "macos",
                "linux" => "linux",
                _ => "other",
            },
            "reason: local_os_wrong"
        );
        assert!(
            st.sys.is_some() && st.conn.is_none(),
            "reason: local_sys_not_kept"
        );
        let again = sample_local("me", &mut st, &focus, true, 1);
        assert!(
            again["cpu"]["used_pct"].as_f64().is_some(),
            "reason: second_round_no_cpu {again}"
        );
    }

    /// macOS / Linux: the local round runs the shell words for real and reads them.
    #[cfg(unix)]
    #[test]
    fn this_machines_shell_round_reads_as_a_hosts() {
        let mut st = HostState::default();
        let v = sample_local("me", &mut st, &BTreeSet::new(), false, 1);
        assert_eq!(v["state"], "ok", "reason: local_shell_not_read {v}");
        assert!(
            v["disk"]["total_gb"].as_f64().is_some(),
            "reason: local_no_disk {v}"
        );
        assert!(v.get("reach").is_none(), "reason: local_has_reach");
        assert!(
            st.conn.is_some() && st.sys.is_none(),
            "reason: local_conn_not_kept"
        );
        drop(st);
    }

    /// r41 #8: a preview samples no host (its sampler does not start, its list is empty, and a
    /// host plan is refused), never falling back to this user's keys; a parent samples every
    /// host but itself.
    #[test]
    fn a_preview_connects_to_no_host() {
        let host = |name: &str, ssh: &str| HostCfg {
            name: name.into(),
            ssh: ssh.into(),
            jump: None,
            jump_fallback: None,
            os: "macos".into(),
            order: 0,
            kinds: None,
            identity: None,
            last_resort: false,
        };
        let cfg = vec![host("me", "local"), host("box", "user@10.0.0.9")];
        assert!(
            hosts_for(true, cfg.clone()).is_empty(),
            "reason: preview_samples_hosts"
        );
        assert_eq!(
            hosts_for(false, cfg)
                .iter()
                .map(|h| h.name.as_str())
                .collect::<Vec<_>>(),
            vec!["box"],
            "reason: parent_hosts_wrong"
        );
        let src = include_str!("host_sampler.rs").replace("\r\n", "\n");
        assert!(
            src.contains(concat!(
                "        local_host(&cfg),\n        hosts_for(crate::preview::",
                "is_preview(), cfg),"
            )),
            "reason: preview_samples_hosts"
        );
        // 9ad07 12-18: a preview's sampler starts for this machine, which is read with no ssh
        let local = src
            .split("fn sample_local(")
            .nth(1)
            .and_then(|t| t.split("\n}\n").next())
            .unwrap_or_default();
        assert!(!local.is_empty(), "reason: local_round_missing");
        assert!(
            !local.contains("ssh") && !local.contains("reach"),
            "reason: local_round_uses_ssh"
        );
        let clean = include_str!("host_clean.rs").replace("\r\n", "\n");
        assert!(
            clean.contains(concat!(
                "    if crate::preview::",
                "is_preview() {\n        return Err(\"preview_no_hosts\");"
            )),
            "reason: preview_plans_hosts"
        );
        // afb95 REVIEW-r41-code N4: repo_push (ssh with no key named) and pr_open refuse too
        for (file, src) in [
            ("repo_push", include_str!("repo_push.rs")),
            ("pr_open", include_str!("pr_open.rs")),
        ] {
            let src = src.replace("\r\n", "\n");
            assert!(
                src.contains(concat!(
                    "    if crate::preview::",
                    "is_preview() {\n        return refuse(&no(StatusCode::FORBIDDEN, \"preview_no_push\"));"
                )),
                "reason: preview_pushes {file}"
            );
        }
    }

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
             AIB speed_limit 100\nAIB therm_other 0\nAIB disk_kb 494384795 20971520\nnoise",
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

    /// SPEC-hostbar-look-9ad07-1217 (Andy 22:43 「數字要真的」): macOS heat is pmset's word, no
    /// degrees; swap used and total, high from 80 %; who holds the machine, since when, how many
    /// wait, in every round. A value not read is left out.
    #[test]
    fn a_round_says_heat_swap_and_who_holds_the_machine() {
        let mac = lines(
            "AIB os Darwin\nAIB therm_notes 3\nAIB therm_other 0\nAIB swap_mac 20480.00M 18897.25M\n\
             AIB lease_state \"held\"\nAIB lease_owner \"9ad07\"\n\
             AIB lease_what \"r44\\u202e\\t preview walk 0123456789012345678901234567890123456789012345678901234567890123456789\"\n\
             AIB lease_acquired_at \"2026-12-17T23:13:48+08:00\"\nAIB lease_queue 2\n\
             AIB lease_owner \"other\"",
        );
        let (f, _) = read_round(&mac, None, 25);
        assert_eq!(
            f["temp"],
            json!({"state": "normal"}),
            "reason: notes_not_normal"
        );
        assert_eq!(
            f["swap"],
            json!({"total_gb": 20.0, "used_gb": 18.5, "used_pct": 92.3, "high": true}),
            "reason: swap"
        );
        let what: String = "r44 preview walk 0123456789012345678901234567890123456789012345678901234567890123456789"
            .chars()
            .take(LEASE_WHAT_MAX)
            .collect();
        assert_eq!(
            f["lease"],
            json!({"state": "held", "owner": "9ad07", "what": what,
                "since": "2026-12-17T23:13:48+08:00", "queue": 2}),
            "reason: lease_short"
        );
        let heat = |l: &str| read_round(&lines(l), None, 25).0.get("temp").cloned();
        assert_eq!(
            heat("AIB therm_notes 3\nAIB therm_other 0\nAIB speed_limit 70"),
            Some(json!({"state": "throttled", "speed_limit_pct": 70.0})),
            "reason: throttle_not_said"
        );
        assert_eq!(
            heat("AIB therm_notes 2\nAIB therm_other 0\nAIB therm_warn"),
            Some(json!({"state": "warning"})),
            "reason: warning_not_said"
        );
        assert_eq!(
            heat("AIB therm_notes 2\nAIB therm_other 0"),
            None,
            "reason: heat_guessed"
        );
        // 9ad07 12-17: a line pmset printed that is not known, or no count of them: not read
        assert_eq!(
            heat("AIB therm_notes 3\nAIB therm_other 1"),
            None,
            "reason: unknown_pmset_line_normal"
        );
        assert_eq!(
            heat("AIB therm_notes 3"),
            None,
            "reason: pmset_not_read_normal"
        );
        assert_eq!(heat("AIB os Darwin"), None, "reason: heat_guessed");
        let low = |l: &str| read_round(&lines(l), None, 25).0.get("swap").cloned();
        assert_eq!(
            low("AIB swap_mac 1024.00M 0.62M"),
            Some(json!({"total_gb": 1.0, "used_gb": 0.0, "used_pct": 0.1, "high": false}))
        );
        assert_eq!(
            low("AIB swap_total_kb 1048576\nAIB swap_free_kb 209715"),
            Some(json!({"total_gb": 1.0, "used_gb": 0.8, "used_pct": 80.0, "high": true})),
            "reason: linux_swap"
        );
        assert_eq!(low("AIB swap_total_kb 0\nAIB swap_free_kb 0"), None);
        assert_eq!(low("AIB swap_mac 1024.00 x"), None, "reason: swap_guessed");
        let free = read_round(
            &lines("AIB lease_state \"free\"\nAIB lease_queue 0\nAIB lease_queue x"),
            None,
            25,
        )
        .0;
        assert_eq!(free["lease"], json!({"state": "free", "queue": 0}));
        let up = |l: &str| read_round(&lines(l), None, 25).0.get("up_s").cloned();
        assert_eq!(
            up("AIB up_s 4103108"),
            Some(json!(4103108)),
            "reason: up_not_said"
        );
        for bad in ["AIB up_s -5", "AIB up_s 1.5", "AIB up_s x", "AIB up_s "] {
            assert_eq!(up(bad), None, "reason: up_guessed {bad}");
        }
        let none = read_round(&lines("AIB lease_owner \"9ad07\""), None, 25).0;
        assert!(none.get("lease").is_none(), "reason: lease_without_state");
    }

    /// afb95 appendix 2 condition 4: the Windows loop's numbers are read when sane and their
    /// field is dropped when not (used over the total, a total of 0, CPU over 100), never
    /// clamped; the edges stay; the exe's own lines (`aib_lease::sampler`) read back.
    #[test]
    fn a_windows_round_keeps_only_sane_numbers() {
        let (f, _) = read_round(
            &lines(
                "AIB os Windows\nAIB cpu_pct 12.34\nAIB mem_b 17179869184 8589934592\n\
                 AIB swap_b 4294967296 4294967296\nAIB disk_kb 1000 250\nAIB up_s 90",
            ),
            None,
            25,
        );
        assert_eq!(f["os"], "windows");
        assert_eq!(f["cpu"]["used_pct"], json!(12.3));
        assert_eq!(f["mem"], json!({"total_gb": 16.0, "used_pct": 50.0}));
        assert_eq!(f["swap"]["used_pct"], json!(100.0));
        assert_eq!(f["swap"]["high"], true);
        assert_eq!(f["disk"]["used_pct"], json!(75.0));
        assert_eq!(f["up_s"], 90);
        assert!(f.get("temp").is_none() && f.get("lease").is_none());
        for (line, field) in [
            ("AIB cpu_pct 100.5", "cpu"),
            ("AIB cpu_pct -1", "cpu"),
            ("AIB cpu_pct NaN", "cpu"),
            ("AIB mem_b 8 9", "mem"),
            ("AIB mem_b 0 0", "mem"),
            ("AIB mem_b 8", "mem"),
            ("AIB mem_b 8 4 2", "mem"),
            ("AIB swap_b 4 5", "swap"),
            ("AIB swap_b 0 0", "swap"),
            ("AIB disk_kb 100 101", "disk"),
            ("AIB disk_kb 0 0", "disk"),
        ] {
            let (f, _) = read_round(&lines(&format!("AIB os Windows\n{line}")), None, 25);
            assert!(f.get(field).is_none(), "reason: {line} kept");
        }
        for (line, field) in [
            ("AIB cpu_pct 100", "cpu"),
            ("AIB cpu_pct 0", "cpu"),
            ("AIB mem_b 8 8", "mem"),
            ("AIB swap_b 4 0", "swap"),
            ("AIB disk_kb 100 100", "disk"),
        ] {
            let (f, _) = read_round(&lines(&format!("AIB os Windows\n{line}")), None, 25);
            assert!(f.get(field).is_some(), "reason: {line} dropped");
        }
        let r = aib_lease::sampler::Round {
            cpu_pct: Some(40.0),
            mem_b: Some((8 * GIB as u64, 2 * GIB as u64)),
            swap_b: Some((GIB as u64, 0)),
            disk_kb: Some((2048, 1024)),
            up_s: Some(5),
        };
        let (f, _) = read_round(&aib_lease::sampler::round_lines(&r), None, 25);
        for k in ["cpu", "mem", "swap", "disk", "up_s"] {
            assert!(f.get(k).is_some(), "reason: {k} not read back");
        }
    }

    /// afb95 appendix 2 condition 1: certutil's answer is read only in its fixed shape (green
    /// both ways: the shape is read in either case and with the old spacing; a line more or
    /// less, another language, a non-zero code or not 64 hex is not read).
    #[test]
    fn certutil_is_read_only_in_its_fixed_shape() {
        let hex = "ab".repeat(31) + "0f";
        let spaced = hex
            .as_bytes()
            .chunks(2)
            .map(|c| String::from_utf8_lossy(c).into_owned())
            .collect::<Vec<_>>()
            .join(" ");
        let head = format!("SHA256 hash of {WIN_EXE}:");
        let out = |head: &str, mid: &str, rc: &str| {
            vec![
                head.to_owned(),
                mid.to_owned(),
                CERTUTIL_TAIL.to_owned(),
                format!("{CERTUTIL_RC}{rc}"),
            ]
        };
        assert_eq!(certutil_hash(&out(&head, &hex, "0")), Ok(hex.clone()));
        let upper = hex.to_ascii_uppercase();
        assert_eq!(certutil_hash(&out(&head, &upper, "0")), Ok(hex.clone()));
        assert_eq!(certutil_hash(&out(&head, &spaced, "0")), Ok(hex.clone()));
        let older = format!("SHA256 hash of file {WIN_EXE}:");
        assert_eq!(certutil_hash(&out(&older, &hex, "0")), Ok(hex.clone()));
        let mut more = out(&head, &hex, "0");
        more.push(String::new());
        let mut less = out(&head, &hex, "0");
        less.remove(0);
        let mut other_tail = out(&head, &hex, "0");
        other_tail[2] = "CertUtil: -hashfile 命令成功完成。".into();
        let mut no_rc = out(&head, &hex, "0");
        no_rc.pop();
        for bad in [
            more,
            less,
            other_tail,
            no_rc,
            out(&head, &hex, "1"),
            out(&head, &hex, "9009"),
            out("SHA256 雜湊 .ez2-aib:", &hex, "0"),
            out(&format!("SHA1 hash of {WIN_EXE}:"), &hex, "0"),
            out(&head, &hex[..63], "0"),
            out(&head, &format!("{}zz", &hex[..62]), "0"),
            out(&head, &format!("{hex}00"), "0"),
        ] {
            assert_eq!(
                certutil_hash(&bad),
                Err(CERTUTIL_UNREAD),
                "reason: {bad:?} read"
            );
        }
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
        assert_eq!(c.ended_why(), GONE);
        // afb95 N9: an unknown host key is said as such
        let mut key = Command::new("/bin/sh");
        key.args(["-c", "echo 'Host key verification failed.' >&2; exit 255"]);
        let mut c = Conn::open(key).expect("sh started");
        assert_eq!(c.round(ROUND_LIMIT).map(|_| ()), Err(GONE));
        assert_eq!(c.ended_why(), HOST_KEY_UNKNOWN, "reason: host_key_not_said");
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
        // every forced value, each after its -o, before `--` (afb95 M1–M3, N3)
        let dash = args
            .iter()
            .position(|a| a == "--")
            .expect("reason: no_dashdash");
        for need in [
            "ControlMaster=no",
            "ControlPath=none",
            "ControlPersist=no",
            "PermitLocalCommand=no",
            "RemoteCommand=none",
            "RequestTTY=no",
            "ForwardX11=no",
            "StrictHostKeyChecking=yes",
            "UpdateHostKeys=no",
            "IdentitiesOnly=yes",
            "ForwardAgent=no",
        ] {
            assert!(
                FORCED.contains(&need),
                "reason: forced_value_missing {need}"
            );
        }
        for f in FORCED {
            let at = args.iter().position(|a| a == f);
            assert!(
                at.is_some_and(|i| i < dash && i > 0 && args[i - 1] == "-o"),
                "reason: not_forced {f} {args:?}"
            );
        }
        let g = config_args(&h, None);
        assert_eq!(
            &g[g.len() - 3..],
            ["-G", "--", "user@10.0.0.9"],
            "reason: config_args"
        );
        assert!(
            FORCED.iter().all(|f| g.iter().any(|a| a == f)),
            "reason: config_not_forced"
        );
        assert_eq!(
            args.last().map(String::as_str),
            Some(REMOTE_LOOP),
            "reason: remote_not_constant"
        );
        assert!(!REMOTE_LOOP.contains("nick") && !REMOTE_LOOP.contains("10.0.0.9"));
        assert_eq!(args[args.len() - 2], "user@10.0.0.9");
    }

    /// afb95 REVIEW-host-sampler M3: `ssh -G` read before each new connection: the forced values
    /// took, no ProxyCommand, a host name; anything else is no connection. Measured on this
    /// computer's own ssh with a config that asks for a master, accept-new and a local command:
    /// the forced values win; without them the same config is refused.
    #[cfg(unix)]
    #[test]
    fn a_host_connection_is_opened_only_when_ssh_g_shows_the_forced_values() {
        let ok = "user bob\nhostname 10.0.0.9\nport 2222\ncontrolmaster false\n\
                  permitlocalcommand no\nstricthostkeychecking true\ncontrolpersist no\n\
                  identitiesonly yes\nforwardagent no\nidentityfile ~/.ssh/seat_key\n\
                  proxyjump jumper\n";
        assert_eq!(
            config_ok(ok),
            Ok(Reach {
                host: "10.0.0.9".into(),
                port: "2222".into(),
                user: "bob".into(),
                via: Some("jumper".into())
            })
        );
        let with = |k: &str, v: &str| {
            let key = format!("{k} ");
            let mut t: String = ok
                .lines()
                .filter(|l| !l.starts_with(&key))
                .map(|l| format!("{l}\n"))
                .collect();
            t.push_str(&format!("{k} {v}\n"));
            t
        };
        assert_eq!(
            config_ok(&with("controlmaster", "auto")),
            Err(OVERRIDE_FAILED),
            "reason: master_taken"
        );
        assert_eq!(
            config_ok(&with("stricthostkeychecking", "accept-new")),
            Err(OVERRIDE_FAILED),
            "reason: accept_new_taken"
        );
        assert_eq!(
            config_ok(&with("controlpath", "/tmp/cm")),
            Err(OVERRIDE_FAILED)
        );
        assert_eq!(
            config_ok(&with("proxycommand", "nc %h %p")),
            Err(PROXY_COMMAND),
            "reason: proxy_command_taken"
        );
        assert!(config_ok(&with("proxycommand", "none")).is_ok());
        assert_eq!(
            config_ok(&ok.replace("hostname 10.0.0.9\n", "")),
            Err(CONFIG_UNREAD)
        );
        assert_eq!(config_ok(""), Err(OVERRIDE_FAILED));
        // 9ad07 R33: the owner's id_rsa offered, named or among others, is no connection
        assert_eq!(
            config_ok(&with("identitiesonly", "no")),
            Err(OVERRIDE_FAILED),
            "reason: default_keys_taken"
        );
        assert_eq!(
            config_ok(&with("forwardagent", "yes")),
            Err(OVERRIDE_FAILED),
            "reason: agent_forward_taken"
        );
        assert_eq!(
            config_ok(&with("identityfile", "/Users/x/.ssh/id_rsa")),
            Err(OWNER_KEY),
            "reason: owner_key_taken"
        );
        let two = format!("{ok}identityfile ~/.ssh/id_rsa\n");
        assert_eq!(
            config_ok(&two),
            Err(OWNER_KEY),
            "reason: second_key_not_read"
        );
        assert!(
            config_ok(&with("identityfile", "~/.ssh/id_rsa_seat")).is_ok(),
            "reason: seat_key_refused"
        );
        // the real ssh: a config that asks for all of it
        let ssh = crate::host_ssh::system_ssh().expect("a system ssh on the test machine");
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        std::fs::write(
            &cfg,
            "Host alias\n  HostName 10.0.0.9\n  User bob\n  Port 2222\n  ControlMaster auto\n  \
             ControlPath ~/.ssh/cm-%r@%h:%p\n  ControlPersist 15m\n  StrictHostKeyChecking accept-new\n  \
             PermitLocalCommand yes\n  LocalCommand true\n  RemoteCommand ls\n  IdentityFile ~/.ssh/seat_key\n  ForwardAgent yes\n\
             Host px\n  ProxyCommand nc %h %p\nHost own\n  HostName 10.0.0.9\n  IdentityFile ~/.ssh/id_rsa\n\
             Host bare\n  HostName 10.0.0.9\n",
        )
        .unwrap();
        let host = |alias: &str| HostCfg {
            name: alias.into(),
            ssh: alias.into(),
            jump: None,
            jump_fallback: None,
            os: "macos".into(),
            order: 0,
            kinds: None,
            identity: None,
            last_resort: false,
        };
        let g = |args: Vec<String>| {
            let o = Command::new(&ssh)
                .arg("-F")
                .arg(&cfg)
                .args(args)
                .env_clear()
                .env("HOME", d.path())
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .unwrap();
            config_ok(&String::from_utf8_lossy(&o.stdout))
        };
        let got = g(config_args(&host("alias"), None));
        assert_eq!(
            got.as_ref().map(|r| r.host.as_str()),
            Ok("10.0.0.9"),
            "reason: real_g_refused {got:?}"
        );
        assert_eq!(got.map(|r| r.via), Ok(None), "reason: via_not_read");
        assert_eq!(
            g(config_args(&host("px"), None)),
            Err(PROXY_COMMAND),
            "reason: real_proxy_taken"
        );
        // 9ad07 R33: the owner's id_rsa, named or by default, is not offered
        assert_eq!(
            g(config_args(&host("own"), None)),
            Err(OWNER_KEY),
            "reason: owner_key_taken"
        );
        assert_eq!(
            g(config_args(&host("bare"), None)),
            Err(OWNER_KEY),
            "reason: default_key_taken"
        );
        let plain = vec!["-G".to_owned(), "--".to_owned(), "alias".to_owned()];
        assert_eq!(g(plain), Err(OVERRIDE_FAILED), "reason: plain_config_taken");
    }
}
