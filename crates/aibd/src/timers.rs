//! The only place aibd may sleep or tick (ADR 0005).
//!
//! `clippy.toml` forbids `std::thread::sleep` and the `tokio::time` sleep /
//! interval functions everywhere else, so every periodic or delayed wakeup is
//! one of the registered [`Timer`]s below. Each timer:
//!
//! - is `Resident` (may run while aibd is idle; period ≥ 30 s) or `Operation`
//!   (exists only inside one operation, has a maximum lifetime, and stops by
//!   itself; with 0 sessions and 0 operations none may be active);
//! - counts its wakeups and active operations, read on demand by
//!   [`snapshot`] (no sampling loop);
//! - is listed in `docs/perf/timers.md`; a test fails if the list and this
//!   file disagree.
//!
//! To add a timer: declare a `static` here with [`Timer::operation`] or
//! [`Timer::resident`], add it to [`ALL`], and run
//! `AIBD_WRITE_TIMERS_DOC=1 cargo test -p aibd timers` to regenerate the doc.
//! An async variant is added here when the first async timer appears.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Resident,
    Operation,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Resident => "resident",
            Kind::Operation => "operation",
        }
    }
}

pub struct Timer {
    pub name: &'static str,
    pub kind: Kind,
    pub period: Duration,
    /// Operation timers: the longest one operation may keep this timer
    /// alive. `Duration::MAX` for resident timers.
    pub max_lifetime: Duration,
    pub purpose: &'static str,
    wakeups: AtomicU64,
    active: AtomicU64,
}

impl Timer {
    const fn operation(
        name: &'static str,
        period: Duration,
        max_lifetime: Duration,
        purpose: &'static str,
    ) -> Self {
        Self {
            name,
            kind: Kind::Operation,
            period,
            max_lifetime,
            purpose,
            wakeups: AtomicU64::new(0),
            active: AtomicU64::new(0),
        }
    }

    const fn resident(name: &'static str, period: Duration, purpose: &'static str) -> Self {
        Self {
            name,
            kind: Kind::Resident,
            period,
            max_lifetime: Duration::MAX,
            purpose,
            wakeups: AtomicU64::new(0),
            active: AtomicU64::new(0),
        }
    }

    /// Start one operation that may tick this timer until `deadline` or the
    /// timer's maximum lifetime, whichever comes first.
    pub fn begin(&'static self, deadline: Option<Instant>) -> Op {
        self.active.fetch_add(1, Ordering::Relaxed);
        let cap = Instant::now().checked_add(self.max_lifetime);
        let end = match (deadline, cap) {
            (Some(d), Some(c)) => Some(d.min(c)),
            (d, c) => d.or(c),
        };
        Op { timer: self, end }
    }

    pub fn wakeups(&self) -> u64 {
        self.wakeups.load(Ordering::Relaxed)
    }

    pub fn active(&self) -> u64 {
        self.active.load(Ordering::Relaxed)
    }
}

/// One running operation of an `Operation` timer. Dropping it ends the
/// operation.
pub struct Op {
    timer: &'static Timer,
    end: Option<Instant>,
}

impl Op {
    /// Sleep one period (shorter if the end is closer). Returns `false`, without
    /// sleeping, once the end has been reached: the caller must stop.
    pub fn tick(&self) -> bool {
        let now = Instant::now();
        let step = match self.end {
            Some(end) if now >= end => return false,
            Some(end) => self.timer.period.min(end - now),
            None => self.timer.period,
        };
        self.timer.wakeups.fetch_add(1, Ordering::Relaxed);
        #[allow(clippy::disallowed_methods)] // the one permitted sleep
        std::thread::sleep(step);
        true
    }
}

impl Op {
    /// [`Op::tick`] that a state change can end early: returns as soon as
    /// the counter behind `m` is no longer `*seen` (and stores the new value
    /// in `*seen`), else after one period. Same end rule as `tick`.
    pub fn tick_or_wake(&self, m: &Mutex<u64>, cv: &Condvar, seen: &mut u64) -> bool {
        let now = Instant::now();
        let step = match self.end {
            Some(end) if now >= end => return false,
            Some(end) => self.timer.period.min(end - now),
            None => self.timer.period,
        };
        self.timer.wakeups.fetch_add(1, Ordering::Relaxed);
        let g = m.lock().unwrap_or_else(|e| e.into_inner());
        // ADR 0005 named exception: this registered timer's own tick, which
        // a state change may end early (A11-2, Codex M4)
        #[allow(clippy::disallowed_methods)]
        let (g, _) = cv
            .wait_timeout_while(g, step, |n| *n == *seen)
            .unwrap_or_else(|e| e.into_inner());
        *seen = *g;
        true
    }
}

impl Drop for Op {
    fn drop(&mut self) {
        self.timer.active.fetch_sub(1, Ordering::Relaxed);
    }
}

const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

const fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

pub static TREE_CANCEL_WAIT: Timer = Timer::operation(
    "tree.cancel_wait",
    ms(50),
    secs(30),
    "re-check a signalled process tree until it is gone (ADR 0004 cancel steps)",
);

/// Every timer aibd has. A test checks that nothing is declared but missing.
pub static SESSION_SLOT_RESCAN: Timer = Timer::operation(
    "session.slot_rescan",
    secs(2),
    secs(30),
    "re-check a stopped session whose stop could not show the tree gone, so its slot can come back (a63ab 11-09)",
);

pub static SESSION_SLOT_RESCAN_SLOW: Timer = Timer::operation(
    "session.slot_rescan_slow",
    secs(15),
    secs(30 * 60),
    "go on re-checking a stopped session only unreadable processes keep the slot of, after session.slot_rescan (Andy 12-10)",
);

pub static SELFCHECK_CHILD_WAIT: Timer = Timer::operation(
    "selfcheck.child_wait",
    ms(20),
    secs(3),
    "wait for the selfcheck tree's child to report it started, before stopping the tree (bb7dc #549)",
);

pub static SESSION_REJECT_FLUSH: Timer = Timer::operation(
    "session.reject_flush",
    secs(60),
    secs(61),
    "when a window of folded spawn rejections closes, write how many were folded (a63ab 11-09 19:23, 1ced7 #593 M1)",
);

pub static SELFCHECK_LEAF_LIFE: Timer = Timer::operation(
    "selfcheck.leaf_life",
    secs(30),
    secs(30),
    "the self-exec check tree's child stays for the stop to meet, then ends by itself (one wake-up; a9136 11-09)",
);

pub static STARTUP_LOCK_WAIT: Timer = Timer::operation(
    "startup.lock_wait",
    ms(100),
    secs(7),
    "at start, re-try aibd.lock while a program held before exec may still keep a copy of it (macOS, #614)",
);

pub static THERMAL_SAMPLE: Timer = Timer::operation(
    "thermal_sample",
    secs(5),
    secs(12 * 3600),
    "sample CPU die temperature and thermal pressure while aibd's own processes run; begun again at 12 h without a gap (ADR 0005 §1 exception, R1)",
);

pub static PERM_RAISE_LOOK: Timer = Timer::operation(
    "perm_raise.look",
    secs(30),
    secs(12 * 3600),
    "while a seat's permission is raised for a time, or asks to be: take it back when its time is over (DESIGN-perm-four r4 §一 7); begun again at 12 h, none while no raise is open",
);

pub static ALIVE_DUE_WAIT: Timer = Timer::operation(
    "alive.due_wait",
    secs(60),
    secs(86_400),
    "only while a down seat waits for its alert threshold: wake at the earliest due time, report, stop (A11 T46, 2240e 11-13)",
);

/// AI Dev Flow (甲段其餘 做法 r2 §C, 3.4.0 等資源): the tasks waiting for disk space
/// (crate::dev_flow_resource).
pub static DEV_FLOW_RESOURCE_WAIT: Timer = Timer::operation(
    "dev_flow.resource_wait",
    secs(300),
    secs(86_400),
    "only while an AI Dev Flow task waits for disk space (等資源) or its queues need a look (3.4 其餘: a seat waiting, overheated, a turn to give): its own thread, each round one operation to the nearest end, a task coming or going or a queue act wakes it; every 5 min it checks the space and the queues with the thermal guard's last round (no model, no network; a turn or a stop ask is one note to that seat); at 24 h on the wall clock a space wait turns to 等你按, a queue wait is asked at 30 min; a turn held long with someone waiting is told to the coordinators once, the round ending at its line (3.4.5: the same `held_due` the queues decide on, none while overheated or nobody waits); nothing waiting, no thread (5b560 12-11; 18992 r1 L1; 做法 r3 §2-§4)",
);

/// AI Dev Flow (FLOW 1.1 做法 r2 第 4 節 L2): the running work spans' last_alive.
pub static DEV_FLOW_ALIVE: Timer = Timer::operation(
    "dev_flow.alive",
    secs(30),
    secs(12 * 3600),
    "only while an AI Dev Flow work span is open (not while only wait spans are): write its last_alive every 30 s; two ticks more than 90 s apart on the boot clock are sleep, written as an interrupted span; begun again at 12 h without a gap (ADR 0005 §1 exception, as thermal_sample; FLOW 1.1 做法 r2 L2)",
);

/// AI Dev Flow (FLOW 乙段 5.2.1 做法 r3b; 18992 r1 L1): a round of the summary's end
/// (crate::dev_flow_summary).
pub static DEV_FLOW_SUMMARY_WAIT: Timer = Timer::operation(
    "dev_flow.summary_wait",
    secs(crate::dev_flow_summary::SUMMARY_WAIT_SECS),
    secs(crate::dev_flow_summary::SUMMARY_WAIT_SECS + 60),
    "only while a round of the AI Dev Flow summary runs (產生總結, FLOW 5.2.1): its own thread, one \
     operation to the round's end (20 min after it started, a restart keeps the same end); a \
     round ending sooner (every brand answered, unreadable, not opened or stopped) wakes it and \
     it stops; at the end each brand still reading is written 逾時 and its read-only seat closed \
     through the seat's own close path, the summary is made of what came; no round running, no \
     thread (18992 r1 L1)",
);

/// AI Dev Flow (FLOW 乙段 6.3 合版後清理 做法 r2 §2): an item's after-merge cleanup coming due
/// and the trash's seven days (crate::dev_flow_afterclean).
pub static DEV_FLOW_CLEAN_DUE: Timer = Timer::operation(
    "dev_flow.clean_due",
    secs(86_400),
    secs(86_400),
    "only while an AI Dev Flow small item waits for its after-merge cleanup (合版後清理, FLOW \
     6.3): merged and accepted, its 24 hours on the wall clock not passed, or a file or \
     branch in the trash its 7 days; its own thread, each round one operation to the earliest \
     of those, a 合回, a verdict, a confirm or a restore wakes it; at the time the item's list \
     is made (nothing deleted until the person confirms) or the trash's own purge takes the \
     file, a branch checked again in full first; nothing waiting, no thread (R2, R13; 做法 r2 \
     §2-§3)",
);

/// AI Dev Flow (FLOW 乙段 2.5 遇事不決 做法 r3 §2): a council's deadlines (crate::dev_flow_council).
pub static DEV_FLOW_COUNCIL_WAIT: Timer = Timer::operation(
    "dev_flow.council_wait",
    secs(7_200),
    secs(7_200),
    "only while an AI Dev Flow council (遇事不決, FLOW 2.5) is open with a deadline ahead: a \
     seat member's answer (from the opening), an outside member's send (from the opening) or \
     answer (from its send), the summary (from the summarizer's call); its own thread, each \
     round one operation to the earliest, an answer, a conclusion or a send wakes it; at the \
     time the member is marked timed_out or not_sent, then too_few or the summarizer called, or \
     summarizer_failed, worked out again from the file after a restart; nothing open, no \
     thread (R2, R13; 18992 r1 L1)",
);

/// The first resident timer: off unless AIBD_DRIVE_WAKE=1 (crate::drive_wake), so an idle
/// aibd that was not asked for it still has no wakeups.
pub static DRIVE_WAKE: Timer = Timer::resident(
    "drive.wake",
    secs(600),
    "only with AIBD_DRIVE_WAKE=1: run aib-drive event tick --by aibd, the 10-minute floor under aib-drive's event wakes (S79 A2, 7b81e 11-15)",
);

/// One drive wake's child: re-check it until it exits; at the limit it is killed (5d33a A2 L1).
pub static DRIVE_WAKE_CHILD_WAIT: Timer = Timer::operation(
    "drive.wake_child_wait",
    ms(200),
    secs(61),
    "only during a drive wake: re-check aib-drive event tick until it exits, kill it at 60 s so a hung child cannot stop the floor (S79 A2 L1, 7b81e 11-15)",
);

/// Keeps aib-drive's caches fresh with no window open (519d0 11-15 07:26): same switch as
/// DRIVE_WAKE; each run of `aib-drive refresh --auto` decides itself whether to scan.
pub static DRIVE_REFRESH: Timer = Timer::resident(
    "drive.refresh",
    secs(300),
    "only with AIBD_DRIVE_WAKE=1: run aib-drive refresh --auto, which scans only when the cache and the last try are 20 minutes old and GitHub has 1500 calls left (S79 B3-1, a9136 11-15)",
);

/// One drive refresh's child: a scan can take minutes; at the limit it is killed.
pub static DRIVE_REFRESH_CHILD_WAIT: Timer = Timer::operation(
    "drive.refresh_child_wait",
    secs(1),
    secs(31 * 60),
    "only during a drive refresh: re-check aib-drive refresh --auto until it exits, kill it at 31 min (its own scan limit is 30) so a hung scan cannot stop the refresh (S79 B3-1, a9136 11-15)",
);

/// One drive act's child (519d0 11-15, idea A of 56cda): after each wake the same thread runs
/// `aib-drive act --auto`, so nudges do not stop when no observe --watch runs; at the limit
/// it is killed.
pub static DRIVE_ACT_CHILD_WAIT: Timer = Timer::operation(
    "drive.act_child_wait",
    secs(1),
    secs(181),
    "only during a drive wake: re-check aib-drive act --auto (next, seat facts, one act round; every act switch off = a dry run) until it exits, kill it at 180 s so a hung round cannot stop the floor (519d0 11-15, 56cda)",
);

pub static DRIVE_ACT_OUT_WAIT: Timer = Timer::operation(
    "drive.act_out_wait",
    secs(1),
    secs(5),
    "only after a drive act round aibd reads ends: re-check that its stdout is read to the end, give up at 5 s so a grandchild holding the pipe cannot hold the round; what was read by then is kept (S79-rust 3b, a9136 11-21)",
);

pub static SEAT_INPUT_WRITE_WAIT: Timer = Timer::operation(
    "seat_input.write_wait",
    secs(5),
    secs(5),
    "only while a typed text is written to a seat's stdin: wait for the write, answer 202 delivery pending at 5 s (S89-input L1, 5d33a / 0eed7; M1 on 29e68425)",
);

pub static SEAT_FIRST_LINE_WAIT: Timer = Timer::operation(
    "seat.first_line_wait",
    ms(200),
    secs(30),
    "only right after aibd started a seat on another account: ask again whether it takes the one line that tells it to go on (a codex seat takes none until its thread is there), give up at 30 s or once its person stopped it",
);

pub static SEAT_SKILLS_WAIT: Timer = Timer::operation(
    "seat.skills_wait",
    secs(3),
    secs(3),
    "only while a claude seat's first text waits for the answer to aibd's initialize (its skill list, DESIGN-seat-skills-18992-1215): woken by the answer, give up 3 s after the session started and write the text all the same",
);

pub static BRAIN_LIB_SCAN_WAIT: Timer = Timer::operation(
    "brain_lib.scan_wait",
    secs(20),
    secs(20),
    "only while the page asks for a second-brain library scan's progress (brain_lib_scan_state, r41 #13): one long wait, woken by the scan's next step or its end, at most 20 s; no page asking, no wait",
);

/// One machine's probe for GET /api/v1/hosts: at the limit its ssh is killed.
pub static HOSTS_PROBE_WAIT: Timer = Timer::operation(
    "hosts.probe_wait",
    ms(200),
    secs(16),
    "only during GET /api/v1/hosts: re-check each machine ssh (connect timeout 5 s) until it exits, kill it at 15 s so a hung machine cannot hold the answer; one round a minute at most (N-workspace wave 3, a9136 11-18)",
);

/// 「AIB 主機」's sampler: one round's answer on a long-lived ssh (crate::host_sampler).
pub static HOST_SAMPLE_WAIT: Timer = Timer::operation(
    "host.sample_wait",
    secs(5),
    secs(10),
    "only while a page looks at the host bar: wait for one machine's sample round, woken by each line it prints; no answer at 5 s (a new connection's first round 10 s) and its ssh is killed (DRAFT-aib-plugin-spec-v1 r3 §5, 9ad07 12-15)",
);

/// 「AIB 主機」's sampler: `ssh -G` before a new connection (crate::host_sampler).
pub static HOST_SAMPLE_CONFIG_WAIT: Timer = Timer::operation(
    "host.sample_config_wait",
    ms(50),
    secs(4),
    "only before the host bar's sampler opens a new connection: re-check ssh -G until it exits, kill its group at 3 s and do not connect (afb95 REVIEW-host-sampler M3)",
);

/// 「AIB 主機」's clean plan on a test machine (crate::host_clean).
pub static HOST_PLAN_WAIT: Timer = Timer::operation(
    "host.plan_wait",
    secs(5),
    secs(121),
    "only while the page asks a test machine's clean plan (host_clean_plan, lists only): wait for its answer on a short connection of its own, woken by each line; no answer at 120 s and its ssh is killed (plugin spec r4b §8, 9ad07 12-15)",
);

/// 「AIB 主機」's sampler: the wait to its next round (crate::host_sampler).
pub static HOST_SAMPLE_CADENCE: Timer = Timer::operation(
    "host.sample_cadence",
    secs(10),
    secs(120),
    "only while a page looks at the host bar (its heartbeat within 45 s and the plugin on): wait to the next machine due, every 30 s, the open panel's host 10 s, one that did not answer 120 s; a heartbeat wakes it; nobody looking and every ssh is closed, no thread (DRAFT-aib-plugin-spec-v1 r3 §5, 9ad07 12-15)",
);

/// G4: one `gh` read for a trusted seat; at the limit it is killed.
pub static GH_VIEW_WAIT: Timer = Timer::operation(
    "gh.view_wait",
    ms(200),
    secs(20),
    "only during a trusted seat's gh_view act: re-check the one gh read until it exits, kill it at 20 s so a hung gh cannot hold the answer (DESIGN-trusted-g1g4 §1, 7b81e 11-20)",
);

/// r45 CRLF (001c4 / afb95): the one `git config --get core.autocrlf` read of the person's
/// setting before aibd's git runs on a repo, Windows only.
pub static GIT_AUTOCRLF_WAIT: Timer = Timer::operation(
    "git.autocrlf_wait",
    ms(100),
    secs(10),
    "only while aibd reads the person's core.autocrlf for a repo on Windows: re-check the one git config read until it exits, kill it at 10 s so a hung git cannot hold a git call (DESIGN-r45-crlf-author-dirty-001c4-1217 r1 L1, afb95)",
);

/// B3 slice 4: one host seat's `host_exec` ssh run; at its time (the seat's, at most 600 s),
/// a take-back or the seat's close its group is killed.
pub static HOST_EXEC_WAIT: Timer = Timer::operation(
    "host.exec_wait",
    ms(200),
    secs(crate::host_exec::TIMEOUT_MAX_S),
    "only while a host seat's host_exec runs: re-check the one ssh run until it exits, kill its group at the seat's time (at most 600 s), when the host is taken back or the seat closes (B3 slice 4, c2f0b 11-28). On Windows a stopped run then waits, outside this timer and on the calling thread, at most 5 s more for its Job to be empty (`TREE_GONE_S`, 3e53b REVIEW-hostwin4 N3)",
);

/// G2: one git (a fetch of the remote's main, the push) or the leak scan for a push.
pub static REPO_PUSH_WAIT: Timer = Timer::operation(
    "repo.push_wait",
    ms(200),
    secs(120),
    "only during a page's repo_push act: re-check the one git call or leak scan until it exits, kill its group at 120 s so a hung remote cannot hold the answer (DESIGN-repo-push-g2, 7b81e 11-20)",
);

/// N-ws-preview: the preview build writes its port.
pub static PREVIEW_PORT_WAIT: Timer = Timer::operation(
    "preview.port_wait",
    ms(100),
    secs(20),
    "only while the page turns the preview on: re-read the preview build's run/aibd.json until it names its port, give up (and stop it) at 20 s (SPEC §20, a9136 11-18)",
);

/// N-ws-preview: the preview build ends after TERM.
pub static PREVIEW_STOP_WAIT: Timer = Timer::operation(
    "preview.stop_wait",
    ms(100),
    secs(10),
    "only while the preview is stopped: re-check the preview build after TERM until it has ended, kill it at 10 s (SPEC §20, a9136 11-18)",
);

/// The ctl preview swap waits for the preview's seats to write their handoff.
/// 重新登入: how long the login program has to print its sign-in address.
pub static PROVIDER_LOGIN_URL_WAIT: Timer = Timer::operation(
    "provider.login_url_wait",
    ms(200),
    secs(20),
    "only while a page's provider_relogin starts the login program: look for the address it prints, kill its group at 20 s (DESIGN-relogin-card r2, a9136 11-21)",
);

/// 重新登入: how long the person has to sign in in the browser.
pub static PROVIDER_LOGIN_WAIT: Timer = Timer::operation(
    "provider.login_wait",
    ms(500),
    // ten minutes written as a product: knives-09-wake.sh anchors on the plain 600 one
    secs(10 * 60),
    "only while a login round runs: look whether the login program ended, kill its group at 10 min (DESIGN-relogin-card r2, a9136 11-21)",
);

/// DESIGN-model-live r1: claude's answer to aibd's own set_model, when the seat is idle.
pub static MODEL_SET_WAIT: Timer = Timer::operation(
    "seat.model_set_wait",
    ms(100),
    secs(5),
    "only while a claude seat's model is changed live with it idle: wait for claude's answer to aibd's own set_model control_request (it comes at once when idle), give up at 5 s and put the old model back (DESIGN-model-live r1, 18992)",
);

/// One codesign check: how long it may take before its group is killed.
pub static CODESIGN_WAIT: Timer = Timer::operation(
    "provider.codesign_wait",
    ms(100),
    secs(30),
    "one macOS codesign of a provider's program or of an aibd build; at 30 s its group is killed and reaped (DECISION-guide-nonblocking-ebab8-1128 §二 2; ebab8 11-28 10:37)",
);

/// disk-clean: the local snapshots counted.
pub static SNAPSHOT_COUNT_WAIT: Timer = Timer::operation(
    "disk.snapshot_count_wait",
    ms(100),
    secs(10),
    "only during a clean_scan on macOS: re-check the one /usr/bin/tmutil listlocalsnapshots / (empty environment) until it exits, kill it at 10 s; only the count is kept (3e53b PRE-READ-diskclean-dev-big N1, 6770f 11-28)",
);

/// One screen_capture: the system crosshair waits for the person; at 2 min it is killed.
pub static SCREEN_CAPTURE_WAIT: Timer = Timer::operation(
    "media.screen_capture_wait",
    ms(100),
    secs(121),
    "only while the page's 📸 crosshair is up (macOS aib-capture select, started answering for itself, runs screencapture -i; empty environment): re-check it until it exits, kill its group at 2 min (5b560 12-08; afb95 H 12-09)",
);

/// 「打開螢幕錄製設定」: the one /usr/bin/open of the Screen Recording pane, at most 10 s.
pub static SCREEN_SETTINGS_OPEN_WAIT: Timer = Timer::operation(
    "media.screen_settings_open_wait",
    ms(100),
    secs(10),
    "only after the page's 「打開螢幕錄製設定」 press (macOS /usr/bin/open of the Screen Recording pane, environment HOME only): re-check it until it exits, kill it at 10 s (18992 REVIEW r7 N2)",
);

/// Each 📸 press and 「打開螢幕錄製設定」: the fresh aibd that reads the permission, at most 5 s.
pub static SCREEN_PREFLIGHT_WAIT: Timer = Timer::operation(
    "media.screen_preflight_wait",
    ms(20),
    secs(5),
    "only on a 📸 or 「打開螢幕錄製設定」 press on macOS: re-check each fresh read (aibd screen-preflight, aib-capture preflight / ask; empty environment; they only read or ask the Screen Recording permission) until it exits, kill it at 5 s (5b560 12-09: a process keeps the answer it had at start; afb95 H)",
);

pub static PROVIDER_LOGIN_STATUS_WAIT: Timer = Timer::operation(
    "provider.login_status_wait",
    ms(200),
    secs(20),
    "only after a login round's program ended: run its status once, kill it at 20 s (DESIGN-relogin-card r2, a9136 11-21)",
);

pub static AGY_MODELS_WAIT: Timer = Timer::operation(
    "provider.agy_models_wait",
    ms(200),
    secs(20),
    "only after a page read the version and agy's list of models was over a minute old: run `agy models` once, off the request, kill its group at 20 s (39ac5 12-14)",
);

pub static PROVIDER_FETCH_WAIT: Timer = Timer::operation(
    "provider.fetch_wait",
    ms(500),
    secs(30 * 60),
    "only while a provider program downloads: look whether curl ended and how many bytes it wrote, kill it on cancel or at 30 min (IFACE-provider-lifecycle §3.1, L1c 6770f 11-26)",
);

pub static PREVIEW_HANDOFF_WAIT: Timer = Timer::operation(
    "preview.handoff_wait",
    secs(5),
    secs(300),
    "only during aibd ctl preview swap while seats run in the preview: ask the preview every 5 s which seats wrote their handoff, swap anyway at 300 s and name the rest (PREREAD-previewswap, a9136 11-21)",
);

/// N-web-dmbridge (519d0 11-19): the 1.x mail ledger mirrored into the message library.
pub static DM_MIRROR: Timer = Timer::resident(
    "dm.mirror",
    secs(60),
    "only with dm_mirror true in <data>/bridge.json: read the 1.x mail ledger files changed since the last pass into the message library (new live letters, status moves), read only (N-web-dmbridge, 7ebca 11-19)",
);

/// ORDER-webonly-today 第 7 項 (a9136 11-20): the web page's 自動推進 round.
/// The stuck-alert plugin's facts (COUNCIL-r40-chat-next6 2, condition B).
pub static SEAT_WATCH: Timer = Timer::resident(
    "seat.watch",
    secs(crate::seat_watch::EVERY_S),
    "only while a built-in page holds the event stream open: read each working seat's facts (session state, last output, status line, limit hit, receipt under way; aibd's own readings, no ssh) and push seat.watch for each that changed; the page counts the minutes itself (COUNCIL-r40-chat-next6 2 condition B, 18992 12-16)",
);

/// Shared bot core plan §13 / §8 (batch 7, Andy 12-20): the stuck reminder and the scheduled
/// wake, judged by aibd once a minute whether or not a page is open.
pub static SEAT_REMIND: Timer = Timer::resident(
    "seat.remind",
    secs(60),
    "only while the stuck-alert plugin's auto reminder is on with words set, a reminder waits for a turn to end, or the BOT 串接 plugin is on with wake times set: judge each seat as the stuck badge does (no output in a turn, or waiting for a reply, for its minutes; a bot seat's line unanswered for them) and send the owner's reminder, between turns only, at most its set times a spell; at each wake time post every bot seat a wake line in its newest conversation, and of the times missed the newest one once (plan §13, §8, batch 7; Andy 12-22)",
);

/// 9ad07 12-16 C: the requests waiting for the owner's finger, pushed to the owner's page.
pub static CONSENT_WATCH: Timer = Timer::operation(
    "consent.watch",
    secs(crate::consent_pending::WATCH_EVERY_S),
    secs(600),
    "only while the owner's page holds the event stream open: list the approval queue's inbox and running folders (names only, no file read) and push consent.pending / consent.done for each request that began or stopped waiting for the finger, so the page does not ask every few seconds; begun again at 10 min while the page listens (9ad07 12-16, 18992)",
);

/// 待決收齊: what comes together is one reading of the list (`crate::needs::push`).
pub static NEEDS_SETTLE: Timer = Timer::operation(
    "needs.settle",
    Duration::from_millis(500),
    secs(1),
    "only while the owner's page holds an event stream open that names needs.changed, once after something that may change what waits for the person: what follows within half a second is one reading of the list; nothing happens, no wakeup",
);

pub static SEAT_TICK: Timer = Timer::resident(
    "seat.tick",
    secs(60),
    "only while the AIB schedule plugin (aib-schedule) is on, its list is not paused and <data>/seat_ticks.json lists a seat: see what became of the sentence typed last, and give each listed seat its next when its period (5 min to 1 day) has passed or its hour has come on this computer's clock, between turns only; a bot seat gets it as a letter (ORDER-webonly-today 7, a9136 11-20; Andy 12-22)",
);

/// account-relay (6770f IFACE r1; 3e53b PRE-READ-multi-account §4): a seat at its limit goes on
/// with the next account once its handoff is read back.
pub static ACCOUNT_RELAY: Timer = Timer::resident(
    "account.relay",
    secs(30),
    "only while the account-relay plugin is on and a seat waits at its limit: relay each waiting seat whose handoff reads back, not in a turn, at most once in ten minutes (6770f IFACE-account-relay r1)",
);

/// claudebot design §6.13 step 2: the Duet seat's GitHub mailbox, carried by aibd itself.
pub static DUET_MAILBOX: Timer = Timer::resident(
    "duet.mailbox",
    secs(60),
    "only while the duet-mailbox (BOT 串接) plugin is on: send an API bot seat's waiting lines and post its answers (batch 5); with <data>/duet-mailbox.json there, post the bot seat's new 1.x letters as comments on the mailbox pull request and put its [Duet] replies back into the ledger (claudebot design §6.13); with a private sync repository set, sync the bot seats' second-brain notes with it once a minute (bot::sync); woken early when a line to a bot seat is posted",
);

/// Andy 12-20 17:25 「回應太慢了」: while a bot seat's letter posted in the last 10 minutes
/// waits for its reply, the mailbox looks every few seconds (a pass at most every 8 s).
pub static DUET_MAILBOX_FAST: Timer = Timer::operation(
    "duet.mailbox_fast",
    secs(4),
    secs(600),
    "only while a bot seat's letter posted in the last 10 minutes waits for its reply: look at the mailbox for the reply and the bot's 👀 (a pass at most every 8 s), then back to the minute",
);

/// DESIGN-auto-relay r5 F1: a change of the accounts (or a limit that ended) is looked at for
/// every running seat, not only one that hit its limit in a turn.
pub static ACCOUNT_RELAY_RECOMPUTE: Timer = Timer::resident(
    "account.relay_recompute",
    secs(30),
    "only while the account-relay plugin is on: read the book and the running seats; when the accounts, their order, what is disabled or which limits still hold changed since the last look, put every idle seat whose account is full on the waiting list, so it goes on without waiting for a turn of its own (DESIGN-auto-relay r5 F1, 18992)",
);

/// account-relay N2 (3e53b REVIEW-acctrelay-6770f-28fb5682): `codex login --with-api-key`
/// that hangs is killed.
pub static ACCOUNT_KEY_LOGIN: Timer = Timer::operation(
    "account.key_login",
    ms(200),
    secs(61),
    "only while acct_add logs an API key in (codex login --with-api-key, key on stdin): re-check the child until it exits, kill it at 60 s and delete the new account folder (6770f account-relay N2)",
);

/// r9-3 per-account logout (afb95 OPINION-acct-use-and-logout B): the provider's own logout that
/// hangs is killed.
pub static ACCOUNT_LOGOUT: Timer = Timer::operation(
    "account.logout",
    ms(200),
    secs(31),
    "only while acct_logout runs the provider's own logout in one account's folder (codex logout, fixed args, a clean environment): re-check the child until it exits, kill its group at 31 s and answer logout_unconfirmed (afb95 OPINION-acct-use-and-logout B)",
);

/// r46 DESIGN-msg-need-wake §1 A2: letters to seats closed 12 hours ago, and notices read, are
/// put away.
pub static MSG_SWEEP: Timer = Timer::resident(
    "msg.sweep",
    secs(600),
    "only while a letter to a seat was closed less than 12 hours ago, or an alarm may still wake its seat: archive the letters closed 12 hours ago (done_12h) and the notices read (notice_read), status only, the texts kept; wake a seat whose receipt stopped or that was called in a thread 30 min ago, at most 3 times 30 min apart (r46 ④, one timer with the sweep); started at aibd's start, by a close, a read or a new alarm, ends on a pass with nothing left waiting (r46 DESIGN-msg-need-wake §1 A2, §2, 18992)",
);

/// N-webonly 第 4 件 (7ebca 11-20): a receipt ends without a page open.
pub static RECEIPT_POLL: Timer = Timer::resident(
    "receipt.poll",
    secs(30),
    "only while a receipt run waits for its owner or runs (<data>/receipt_runs.json): ask the runner for each one's .out and read it, stop when none is under way (N-webonly 4, 7ebca 11-20)",
);

/// N-webonly 第 4 件 (b4297 11-21): the runner waits for the owner's answer to one receipt's card.
pub static RECEIPT_OWNER_WAIT: Timer = Timer::operation(
    "receipt.owner_wait",
    secs(1),
    secs(130),
    "only while one receipt's fingerprint card is out: re-read the ticket until the owner answers, give up when the ticket has ended (N-webonly 4, b4297 11-21)",
);

/// N-webonly 第 4 件 (b4297 11-21): one line said to a test machine.
pub static RECEIPT_LINK_WAIT: Timer = Timer::operation(
    "receipt.link_wait",
    ms(200),
    secs(900),
    "only while aibd says one line to a pinned test machine (a receipt's bundle, a read, a cancel): re-check its ssh until it ends, stop it at the line's own limit (N-webonly 4, b4297 11-21)",
);

/// 「＋ 加入 Ez2 主機」(IFACE-ez2-host-card-aibd-c2f0b-1130): one read-only gate action over ssh.
pub static EZ2_HOST_WAIT: Timer = Timer::operation(
    "ez2_host.wait",
    ms(200),
    secs(40),
    "only while one Ez2 host card's read-only action runs: re-check its ssh until it ends, stop it at 40 s (IFACE-ez2-host-card, c2f0b 11-30)",
);

/// f163c L1 (ebab8 12-02 03:4x): a site apply refused for its 1 s gate turn (nothing sent; the
/// plan and the Hello signature are spent) waits one tick and asks again, at most 3 times.
pub static SITE_APPLY_TURN_WAIT: Timer = Timer::operation(
    "site_apply.turn_wait",
    ms(1100),
    secs(5),
    "only while a site apply's gate call was refused for its 1 s turn (ez2_too_fast, nothing sent): wait 1.1 s and ask again, at most 3 times, stop at 5 s (f163c L1, 08de5 12-02)",
);

/// The system-wide keys' own process ended by itself: wait, then start it again.
pub static HOTKEY_RESTART: Timer = Timer::operation(
    "hotkey.restart",
    secs(5),
    secs(6),
    "only after the system-wide keys' own process ended by itself: wait 5 s, then start it again, at most 3 starts",
);

/// The system-wide keys' own process closed its stdout: its exit code.
pub static HOTKEY_END_WAIT: Timer = Timer::operation(
    "hotkey.end_wait",
    ms(50),
    secs(2),
    "only after the system-wide keys' own process closed its output: re-check it until it exits, kill it at 2 s",
);

/// 管理網站 seat (DESIGN-jn-siteseat-08de5-1202): one line to the host's entry account (a push
/// carries its package on stdin).
pub static SITE_SEAT_WAIT: Timer = Timer::operation(
    "site_seat.wait",
    ms(200),
    secs(300),
    "only while one site_* line runs on the host's entry: re-check its ssh until it ends, stop it at the line's limit (40 s a read, 300 s a push)",
);

/// 管理網站 seat: a push or an undo with no window waits for the owner to open one.
pub static SITE_SEAT_OWNER: Timer = Timer::operation(
    "site_seat.owner",
    ms(500),
    secs(300),
    "only while a site push / undo waits for the owner's push window: re-check aibd's window list until one is open for that seat and site, the owner said no, the AI hung up, or 300 s",
);

/// SPEC-site-login-card r8 (afb95 C6): one login link's gate calls and its operation's status,
/// one card turn apart, until it ends.
pub static SITE_LOGIN_STEP: Timer = Timer::operation(
    "site_login.step",
    ms(1100),
    secs(60),
    "only while one login link is being made through the owner card's gate: wait one gate turn (1.1 s) between its calls and re-ask the operation's status until it ends, stop at 60 s (SPEC-site-login-card r7, afb95 C6)",
);

/// DESIGN-site-seat-read-by-card r3 §10.4: a seat's status / logs / cache flush on its customer's
/// card waits for the card's one-a-second turn (shared with the page and pushes).
pub static SITE_SEAT_READ_TURN: Timer = Timer::operation(
    "site_seat.read_turn",
    ms(1100),
    secs(15),
    "only while a 管理網站 seat's read on its customer's card was refused for the card's 1 s turn (ez2_too_fast, nothing sent): wait 1.1 s and ask again, at most 5 times for the card's offers and 5 for the read, stop at 15 s (DESIGN-site-seat-read-by-card r3 §10.4)",
);

/// 乙 (IFACE-site-push-host-aibd-001c4-1208): a stage push's gate calls (put, plan, apply, then
/// the operation's status) one gate turn apart, until the operation ends.
pub static SITE_PUSH_STEP: Timer = Timer::operation(
    "site_push.step",
    ms(1100),
    secs(300),
    "only while one stage push / undo runs through the owner card's gate: wait one gate turn (1.1 s) between its calls and re-ask the operation's status until it ends, stop at 300 s (DESIGN-site-push-aibd-18992-1208)",
);

pub static SITE_BIND_WATCH: Timer = Timer::operation(
    "site_bind.watch",
    secs(100),
    secs(12 * 3600),
    "only while an AI that manages a site runs: ask the host whether its right still stands and stop it when not, within 5 minutes; begun again at 12 h",
);

/// 「加一台測試機」(b4297 11-21): one fixed command through the owner's login, or one status
/// through aibd's key.
pub static TEST_HOST_WAIT: Timer = Timer::operation(
    "test_host.wait",
    ms(200),
    secs(60),
    "only while the page adds or takes away a test machine: re-check the one ssh (the fixed read / write / removal through the owner's login, or one status through aibd's key) until it ends, stop it at 60 s (DESIGN-add-test-host, b4297 11-21)",
);

/// D3 (7ebca 11-21, DESIGN-drive-d3-wake): an idle web seat's open message comes due.
pub static MAIL_NUDGE_RECHECK: Timer = Timer::operation(
    "mail.nudge_recheck",
    secs(180),
    secs(181),
    "only while a seat has an open message not yet due: wait until the earliest comes due, then look at the seat once more (an idle seat has no turn end to do it; DESIGN-drive-d3-wake, 7ebca 11-21)",
);

/// F2: the plugin's `saved --json` for the page's time-saved boxes; at the limit it is ended.
pub static TIME_SAVED_WAIT: Timer = Timer::operation(
    "time_saved.wait",
    ms(50),
    secs(10),
    "only during a page's time_saved act: re-check the one aib-skipstop read until it exits, end it at 10 s so a hung plugin cannot hold the answer (PLAN-skipstop-master F2, c5d88 11-23)",
);

/// DESIGN-cleanlog-6770f-1128 r1 §三: the six-hour patrol of what disk-clean would clean.
pub static CLEAN_PATROL: Timer = Timer::resident(
    "clean.patrol",
    secs(crate::disk_clean::PATROL_LOOK_SECS),
    "only while the disk-clean plugin is on: looks every 10 minutes, and once 6 hours have passed since the last patrol (state/disk-clean/patrol.json) writes to the clean log what its scan would clean and why the rest was left, the same scan the page asks; lists only, moves and deletes nothing (DESIGN-cleanlog r1, 6770f 11-28)",
);

/// 6770f PLAN-consent-agent-after-reboot-1204 / PLAN-agents-reload r5: the owner-approval agent and
/// Ez2's other agents are there after a restart.
pub static AGENTS_LOOK: Timer = Timer::resident(
    "launch_agents.look",
    secs(crate::consent_agent::LOOK_SECS),
    "macOS, only the aibd launchd started as app.ez2.aibd: look whether the 1.x owner-approval agent page.ez2.aib-consent and the Ez2 agents on the list in launch_agents.rs are loaded; not running is one page card and nothing is written; only with AIBD_CONSENT_AGENT_RELOAD=1 (Andy's decision) does the approval agent's program become aibd while nothing is being approved and is it loaded again at any time, and are the others loaded again, only within 10 minutes of the first aibd start of a boot (macOS login skipped the /bin/bash ones); disabled agents are left; what was loaded again is one card kept on disk (6770f 12-04)",
);

/// FLOW 2.4.5 B: what a commit changed, read for the seat that reviews it.
pub static DEV_FLOW_DIFF_WAIT: Timer = Timer::operation(
    "dev_flow.diff_wait",
    ms(20),
    crate::seat_diff::LONGEST,
    "only while a seat reads what a commit it reviews changed (do=diff): wait for its turn (two at a time), then re-check the git being read until it ends, end it at 15 s (FLOW 2.4.5 B r12b, afb95 12-12)",
);

/// 開工前試跑: a program's trial in the sandbox (crate::dev_flow_try).
pub static DEV_FLOW_TRY_WAIT: Timer = Timer::operation(
    "dev_flow.try_wait",
    ms(20),
    secs(10),
    "only while the page asks, before it opens a team, whether what its tests are run with starts in the sandbox: re-check the program being tried until it ends, end it at 10 s",
);

/// FLOW 3.3.4: a seat's program ended in the middle of a turn.
pub static DEV_FLOW_TURN_LEFT: Timer = Timer::operation(
    "dev_flow.turn_left",
    crate::dev_flow_usage::LEFT,
    crate::dev_flow_usage::LEFT,
    "only when a seat's program ended in the middle of a turn: one wait for its last line, then the turn is kept as stopped (FLOW 3.3.4, afb95 12-12)",
);

/// A turn of a brand aibd starts one program a turn for ([`crate::turn_wire`]).
pub static TURN_LIMIT_WAIT: Timer = Timer::operation(
    "turn_wire.limit",
    secs(60),
    secs(10 * 60),
    "only while one turn of a one-program-a-turn seat (agy, grok, copilot) runs: stop the turn's programs at 10 min; woken when the turn ends (afb95 REVIEW-agy-1529-schedule-swarm A, 001c4 12-12)",
);

pub static ALL: &[&Timer] = &[
    &TREE_CANCEL_WAIT,
    &SESSION_SLOT_RESCAN,
    &SESSION_SLOT_RESCAN_SLOW,
    &SELFCHECK_CHILD_WAIT,
    &SESSION_REJECT_FLUSH,
    &SELFCHECK_LEAF_LIFE,
    &STARTUP_LOCK_WAIT,
    &THERMAL_SAMPLE,
    &PERM_RAISE_LOOK,
    &ALIVE_DUE_WAIT,
    &DEV_FLOW_RESOURCE_WAIT,
    &DEV_FLOW_ALIVE,
    &DEV_FLOW_SUMMARY_WAIT,
    &DEV_FLOW_CLEAN_DUE,
    &DEV_FLOW_COUNCIL_WAIT,
    &DEV_FLOW_TURN_LEFT,
    &DEV_FLOW_DIFF_WAIT,
    &DEV_FLOW_TRY_WAIT,
    &DRIVE_WAKE,
    &DRIVE_WAKE_CHILD_WAIT,
    &DRIVE_REFRESH,
    &DRIVE_REFRESH_CHILD_WAIT,
    &DRIVE_ACT_CHILD_WAIT,
    &DRIVE_ACT_OUT_WAIT,
    &SEAT_INPUT_WRITE_WAIT,
    &SEAT_FIRST_LINE_WAIT,
    &SEAT_SKILLS_WAIT,
    &BRAIN_LIB_SCAN_WAIT,
    &HOSTS_PROBE_WAIT,
    &HOST_SAMPLE_WAIT,
    &HOST_SAMPLE_CONFIG_WAIT,
    &HOST_PLAN_WAIT,
    &HOST_SAMPLE_CADENCE,
    &ACCOUNT_KEY_LOGIN,
    &ACCOUNT_LOGOUT,
    &GH_VIEW_WAIT,
    &GIT_AUTOCRLF_WAIT,
    &HOST_EXEC_WAIT,
    &REPO_PUSH_WAIT,
    &PREVIEW_PORT_WAIT,
    &PREVIEW_STOP_WAIT,
    &PREVIEW_HANDOFF_WAIT,
    &PROVIDER_LOGIN_URL_WAIT,
    &PROVIDER_LOGIN_WAIT,
    &PROVIDER_LOGIN_STATUS_WAIT,
    &AGY_MODELS_WAIT,
    &CODESIGN_WAIT,
    &SCREEN_CAPTURE_WAIT,
    &SCREEN_SETTINGS_OPEN_WAIT,
    &SCREEN_PREFLIGHT_WAIT,
    &SNAPSHOT_COUNT_WAIT,
    &PROVIDER_FETCH_WAIT,
    &DM_MIRROR,
    &SEAT_TICK,
    &ACCOUNT_RELAY,
    &ACCOUNT_RELAY_RECOMPUTE,
    &MODEL_SET_WAIT,
    &MSG_SWEEP,
    &DUET_MAILBOX,
    &DUET_MAILBOX_FAST,
    &RECEIPT_POLL,
    &RECEIPT_OWNER_WAIT,
    &RECEIPT_LINK_WAIT,
    &EZ2_HOST_WAIT,
    &SITE_SEAT_WAIT,
    &SITE_SEAT_OWNER,
    &SITE_APPLY_TURN_WAIT,
    &HOTKEY_RESTART,
    &HOTKEY_END_WAIT,
    &SITE_LOGIN_STEP,
    &SITE_SEAT_READ_TURN,
    &SITE_PUSH_STEP,
    &SITE_BIND_WATCH,
    &TEST_HOST_WAIT,
    &MAIL_NUDGE_RECHECK,
    &TIME_SAVED_WAIT,
    &CLEAN_PATROL,
    &AGENTS_LOOK,
    &TURN_LIMIT_WAIT,
    &SEAT_WATCH,
    &SEAT_REMIND,
    &CONSENT_WATCH,
    &NEEDS_SETTLE,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sample {
    pub name: &'static str,
    pub kind: Kind,
    pub wakeups: u64,
    pub active: u64,
}

/// Counters for every timer, computed when asked.
pub fn snapshot() -> Vec<Sample> {
    ALL.iter()
        .map(|t| Sample {
            name: t.name,
            kind: t.kind,
            wakeups: t.wakeups(),
            active: t.active(),
        })
        .collect()
}

/// Operations currently holding an `Operation` timer. Must be 0 when idle.
pub fn active_operations() -> u64 {
    ALL.iter()
        .filter(|t| t.kind == Kind::Operation)
        .map(|t| t.active())
        .sum()
}

fn human(d: Duration) -> String {
    if d == Duration::MAX {
        "—".into()
    } else if d.as_millis() < 1000 {
        format!("{} ms", d.as_millis())
    } else if d.as_secs().is_multiple_of(3600) {
        format!("{} h", d.as_secs() / 3600)
    } else {
        format!("{} s", d.as_secs())
    }
}

/// The table in `docs/perf/timers.md`, generated from [`ALL`].
pub fn render_doc() -> String {
    let mut s = String::from(
        "# aibd timers\n\n\
         Generated from `crates/aibd/src/timers.rs` (ADR 0005). Do not edit by hand:\n\
         run `AIBD_WRITE_TIMERS_DOC=1 cargo test -p aibd timers`.\n\n\
         | Name | Kind | Period | Max lifetime | Purpose |\n\
         |---|---|---|---|---|\n",
    );
    for t in ALL {
        s.push_str(&format!(
            "| `{}` | {} | {} | {} | {} |\n",
            t.name,
            t.kind.name(),
            human(t.period),
            human(t.max_lifetime),
            t.purpose
        ));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn timers_follow_the_rules() {
        let mut names = BTreeSet::new();
        for t in ALL {
            assert!(names.insert(t.name), "duplicate timer name {}", t.name);
            match t.kind {
                Kind::Resident => assert!(
                    t.period >= Duration::from_secs(30),
                    "{}: resident timers need a period of at least 30 s",
                    t.name
                ),
                Kind::Operation => assert!(
                    t.max_lifetime < Duration::MAX && t.max_lifetime > Duration::ZERO,
                    "{}: operation timers need a finite maximum lifetime",
                    t.name
                ),
            }
        }
    }

    #[test]
    fn timers_every_declared_timer_is_registered() {
        // Windows checkouts may turn LF into CRLF (core.autocrlf): compare on LF
        let src = include_str!("timers.rs").replace("\r\n", "\n");
        let body = src.split("#[cfg(test)]").next().unwrap_or(&src);
        let declared = body.matches("Timer::operation(\n").count()
            + body.matches("Timer::resident(\n").count();
        assert_eq!(declared, ALL.len(), "a timer is declared but not in ALL");
    }

    #[test]
    fn timers_doc_matches_the_registry() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/perf/timers.md");
        let want = render_doc();
        if std::env::var_os("AIBD_WRITE_TIMERS_DOC").is_some() {
            std::fs::write(path, &want).unwrap();
        }
        let have = std::fs::read_to_string(path)
            .unwrap_or_default()
            .replace("\r\n", "\n"); // Windows checkouts may turn LF into CRLF
        assert_eq!(
            have, want,
            "docs/perf/timers.md is out of date: run AIBD_WRITE_TIMERS_DOC=1 cargo test -p aibd timers"
        );
    }

    #[test]
    fn timers_operation_stops_at_its_end_and_releases() {
        let before = TREE_CANCEL_WAIT.active();
        let op = TREE_CANCEL_WAIT.begin(Some(Instant::now()));
        assert_eq!(TREE_CANCEL_WAIT.active(), before + 1);
        let w = TREE_CANCEL_WAIT.wakeups();
        assert!(!op.tick(), "tick after the end must refuse");
        assert_eq!(
            TREE_CANCEL_WAIT.wakeups(),
            w,
            "a refused tick is not a wakeup"
        );
        drop(op);
        assert_eq!(TREE_CANCEL_WAIT.active(), before);
    }
}
