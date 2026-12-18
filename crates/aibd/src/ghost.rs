//! Ghost seats (r46; DESIGN-ghost-seats-9ad07-1218 r1, afb95 REVIEW-ghost-seats-design
//! 5f38de93fbe26369; the page's shape: 18992 q_e83996cf to 39ac5): which of the person's seats
//! look idle, stuck or unreachable. This file is the pure part: one seat's facts in, at most
//! one kind out, plus the batch list and its match code. Gathering the facts (sessions, the
//! status line, letters, the process list) and the acts live elsewhere.
//!
//! Every fact here is a hint (afb95 M2): the status line is the seat's own words, a program's
//! name can be anything. So a kind only lists a seat for the person; nothing is ever done
//! because of it. A fact aibd could not read is `None` and a seat whose kind needs it is not
//! listed (§1: 量不到就寫量不到，不猜、不列); it is never read as 0.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

/// §1: the three limits, in minutes; the person can change them in the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub stuck_min: i64,
    pub wake_min: i64,
    pub idle_min: i64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            stuck_min: 20,
            wake_min: 20,
            idle_min: 120,
        }
    }
}

/// §1: nothing is judged for this long after aibd or the seat started.
pub const GRACE_SECS: i64 = 10 * 60;

/// One seat's kind, in the order they are judged (a seat is in one kind only).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// busy, no output for `stuck_min`, no program of its own running
    Stuck,
    /// the same, while its status line says it waits for someone (afb95 M2: listed, marked)
    StuckSaysWait,
    /// r1 §7: it ran a turn after the letter, but its answer could not reach the sender
    NoReach,
    /// a letter was delivered `wake_min` ago and no turn started, no status line written
    NoWake,
    /// no turn for `idle_min` and not waiting for anyone
    Idle,
}

/// Every kind's word, as [`Kind::word`] gives it (the page's mutes are checked against it).
pub const KIND_WORDS: [&str; 5] = ["stuck", "stuck_says_wait", "no_reach", "no_wake", "idle"];

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Stuck => "stuck",
            Kind::StuckSaysWait => "stuck_says_wait",
            Kind::NoReach => "no_reach",
            Kind::NoWake => "no_wake",
            Kind::Idle => "idle",
        }
    }
    /// The kinds "rest all" may take (§3: 叫不醒、待機過久 only).
    pub fn in_rest_all(self) -> bool {
        matches!(self, Kind::NoWake | Kind::Idle)
    }
}

/// Where a seat's answer went when it could not reach its sender (`no_reach`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyTo {
    /// a file in pending/
    Pending,
    /// a post in a shared conversation the sender cannot read
    Page,
}

impl ReplyTo {
    pub fn word(self) -> &'static str {
        match self {
            ReplyTo::Pending => "pending",
            ReplyTo::Page => "page",
        }
    }
}

/// What the seat's status line says (seat_now state); `None`: it wrote none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Said {
    Busy,
    /// reply / decide: waiting for another seat or the person
    Waits,
    Clear,
}

/// One seat's facts, all Unix seconds. `None` = aibd could not read it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    /// when the seat (its session) started this time
    pub started_at: Option<i64>,
    /// a turn is open now
    pub turn_open: Option<bool>,
    /// the last output the session wrote (any stream event)
    pub last_output_at: Option<i64>,
    /// a program the seat started is still running under it
    pub child_running: Option<bool>,
    /// when the last turn started / ended
    pub last_turn_start: Option<i64>,
    pub last_turn_end: Option<i64>,
    /// the oldest letter delivered to it after its last turn started
    pub letter_at: Option<i64>,
    /// its status line and when it was written
    pub said: Option<Said>,
    pub said_at: Option<i64>,
    /// it waits on a test machine's lease queue, or a countdown it set is running
    pub waits_lease: bool,
    pub countdown: bool,
    /// after a letter, it answered where the sender cannot read
    pub answered_elsewhere: Option<ReplyTo>,
}

/// The one kind a seat is listed under, or none. `since` is the moment the kind counts from
/// (the page's "for N minutes" / "since t").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Judged {
    pub kind: Kind,
    pub since: i64,
}

/// A block code in the fingerprint window's words (decision 1: what is unfinished); `None`
/// for a code this build does not know, or a lease's host that is not a plain name.
pub fn block_words(code: &str) -> Option<String> {
    match code {
        "turn_open" => Some("有一輪還沒做完".to_owned()),
        "work_running" => Some("它開的程式還在跑".to_owned()),
        "ticket" => Some("有一張單在等確認".to_owned()),
        _ => {
            let host = code.strip_prefix("lease:")?;
            let plain = (1..=64).contains(&host.len())
                && host
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
            plain.then(|| format!("借著測試機 {host}"))
        }
    }
}

/// Whether nothing is judged yet: aibd or the seat started less than [`GRACE_SECS`] ago (a
/// seat whose start aibd could not read is in grace too: not listed rather than guessed).
pub fn in_grace(aibd_started_at: i64, f: &Facts, now: i64) -> bool {
    let seat = f.started_at.unwrap_or(now);
    now - aibd_started_at.max(seat) < GRACE_SECS
}

/// §1 r1 and afb95 M2: the kind of one seat, judged in this order: stuck (or stuck while it
/// says it waits), no reach, no wake, idle.
pub fn judge(f: &Facts, lim: &Limits, now: i64) -> Option<Judged> {
    let waits = f.said == Some(Said::Waits) || f.waits_lease || f.countdown;
    // stuck: a turn is open, no output for stuck_min, nothing of its own running
    if let (Some(true), Some(out), Some(false)) = (f.turn_open, f.last_output_at, f.child_running) {
        if now - out >= lim.stuck_min * 60 {
            let kind = if waits {
                Kind::StuckSaysWait
            } else {
                Kind::Stuck
            };
            return Some(Judged { kind, since: out });
        }
    }
    if f.turn_open != Some(false) {
        return None;
    }
    // no reach: a turn ran after the letter, its answer went where the sender cannot read
    if let (Some(at), Some(start), Some(_)) = (f.letter_at, f.last_turn_start, f.answered_elsewhere)
    {
        if start >= at {
            return Some(Judged {
                kind: Kind::NoReach,
                since: at,
            });
        }
    }
    // no wake: a letter came, no turn started since and no status line written since
    if let Some(at) = f.letter_at {
        let turned = f.last_turn_start.is_some_and(|s| s >= at);
        let said = f.said_at.is_some_and(|s| s >= at);
        if !turned && !said && now - at >= lim.wake_min * 60 {
            return Some(Judged {
                kind: Kind::NoWake,
                since: at,
            });
        }
    }
    // idle: no turn for idle_min, not waiting for anyone
    if waits {
        return None;
    }
    let last = f.last_turn_end.or(f.started_at)?;
    (now - last >= lim.idle_min * 60).then_some(Judged {
        kind: Kind::Idle,
        since: last,
    })
}

/// What stops "rest" from being clean (afb95 decision 1): an open turn, a program of the seat's
/// own still running (a receipt run, a watcher: what may hold a test machine's lease from this
/// machine), a lease aibd can see, a ticket waiting. Unread letters and unsaved changes are
/// listed, never blocks. Leases live on the test machines: aibd usually cannot read them
/// (`None`, shown as 量不到); the program that would hold one is what blocks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Check {
    pub turn_open: Option<bool>,
    /// a program the seat started is still running under it
    pub work_running: Option<bool>,
    /// hosts whose lease the seat holds, as aibd sees them; `None`: aibd could not read it
    pub leases: Option<Vec<String>>,
    pub tickets: Option<u32>,
    pub unread: Option<u32>,
    pub dirty: Option<u32>,
}

impl Check {
    /// The block codes the page puts into words: `turn_open`, `work_running`, `lease:<host>`,
    /// `ticket`. A turn, a program or a ticket aibd could not read blocks too: "clean" is what
    /// aibd saw, never a guess.
    pub fn blocks(&self) -> Vec<String> {
        let mut b = Vec::new();
        if self.turn_open != Some(false) {
            b.push("turn_open".to_owned());
        }
        if self.work_running != Some(false) {
            b.push("work_running".to_owned());
        }
        if let Some(hosts) = &self.leases {
            b.extend(hosts.iter().map(|h| format!("lease:{h}")));
        }
        if self.tickets != Some(0) {
            b.push("ticket".to_owned());
        }
        b
    }
    pub fn clean(&self) -> bool {
        self.blocks().is_empty()
    }
    pub fn view(&self) -> Value {
        json!({
            "turn_open": self.turn_open,
            "work_running": self.work_running,
            "leases": self.leases,
            "tickets": self.tickets,
            "unread": self.unread,
            "dirty": self.dirty,
        })
    }
}

/// afb95 decision 1: the batch's match code, shown on the page and in the fingerprint window:
/// the seat ids sorted, joined by `\n`, sha256, the first 16 hex digits. The act recomputes
/// it from its own list at the moment it runs; another code is `list_changed`, nothing done.
pub fn list_sha(seat_ids: &[String]) -> String {
    let mut ids: Vec<&str> = seat_ids.iter().map(String::as_str).collect();
    ids.sort_unstable();
    let d = Sha256::digest(ids.join("\n").as_bytes());
    d.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// One listed seat, as the person's page gets it.
pub struct Row<'a> {
    pub seat_id: &'a str,
    pub code: &'a str,
    pub name: &'a str,
    pub judged: Judged,
    pub facts: &'a Facts,
    pub rss: Option<u64>,
    pub check: &'a Check,
    pub muted: bool,
}

/// The rest-all list: listed seats whose kind may be rested in a batch, clean, not muted.
pub fn rest_all(rows: &[Row<'_>]) -> Value {
    let ids: Vec<String> = rows
        .iter()
        .filter(|r| r.judged.kind.in_rest_all() && r.check.clean() && !r.muted)
        .map(|r| r.seat_id.to_owned())
        .collect();
    let sha = list_sha(&ids);
    json!({ "seat_ids": ids, "list_sha": sha })
}

fn at(secs: Option<i64>) -> Value {
    secs.and_then(|s| u64::try_from(s).ok())
        .map_or(Value::Null, |s| json!(crate::install::rfc3339(s)))
}

/// A row as JSON (no conversation text: the name, the code, the kind and its times, memory,
/// the check). `status` is the seat's status line item, already through secretish and cut.
pub fn row_view(r: &Row<'_>, status: Option<&str>) -> Value {
    let mut v = json!({
        "seat_id": r.seat_id,
        "code": r.code,
        "name": r.name,
        "kind": r.judged.kind.word(),
        "since": at(Some(r.judged.since)),
        "last_turn_at": at(r.facts.last_turn_end.or(r.facts.last_turn_start)),
        "letter_at": at(r.facts.letter_at),
        "rss": r.rss,
        "check": r.check.view(),
        "blocks": r.check.blocks(),
        "clean": r.check.clean(),
        "muted": r.muted,
        "status": status,
    });
    if r.judged.kind == Kind::NoReach {
        v["reply_to"] = json!(r.facts.answered_elsewhere.map(ReplyTo::word));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;
    const MIN: i64 = 60;

    fn quiet() -> Facts {
        Facts {
            started_at: Some(NOW - 600 * MIN),
            turn_open: Some(false),
            last_output_at: Some(NOW - 300 * MIN),
            child_running: Some(false),
            last_turn_start: Some(NOW - 310 * MIN),
            last_turn_end: Some(NOW - 300 * MIN),
            said: Some(Said::Clear),
            said_at: Some(NOW - 300 * MIN),
            ..Facts::default()
        }
    }

    fn kind(f: &Facts) -> Option<Kind> {
        judge(f, &Limits::default(), NOW).map(|j| j.kind)
    }

    #[test]
    fn a_busy_seat_with_no_output_for_twenty_minutes_is_stuck_and_nineteen_is_not() {
        let mut f = quiet();
        f.turn_open = Some(true);
        f.last_output_at = Some(NOW - 20 * MIN);
        assert_eq!(kind(&f), Some(Kind::Stuck), "reason: stuck_not_listed");
        f.last_output_at = Some(NOW - 19 * MIN);
        assert_eq!(kind(&f), None, "reason: busy_listed_early");
        // a program of its own still running: working, not stuck
        f.last_output_at = Some(NOW - 60 * MIN);
        f.child_running = Some(true);
        assert_eq!(kind(&f), None, "reason: child_running_listed");
        // aibd could not read the children: not listed
        f.child_running = None;
        assert_eq!(kind(&f), None, "reason: unknown_children_guessed");
    }

    #[test]
    fn a_stuck_seat_that_says_it_waits_is_listed_and_marked() {
        let mut f = quiet();
        f.turn_open = Some(true);
        f.last_output_at = Some(NOW - 40 * MIN);
        f.said = Some(Said::Waits);
        assert_eq!(
            kind(&f),
            Some(Kind::StuckSaysWait),
            "reason: says_wait_hides"
        );
    }

    #[test]
    fn a_letter_unanswered_for_twenty_minutes_is_no_wake_unless_a_turn_or_a_status_came() {
        let mut f = quiet();
        // its last turn ended an hour ago, before the letter: not idle, only the letter lists it
        f.last_turn_start = Some(NOW - 61 * MIN);
        f.last_turn_end = Some(NOW - 60 * MIN);
        f.letter_at = Some(NOW - 20 * MIN);
        assert_eq!(kind(&f), Some(Kind::NoWake), "reason: no_wake_not_listed");
        f.letter_at = Some(NOW - 19 * MIN);
        assert_eq!(kind(&f), None, "reason: no_wake_listed_early");
        f.letter_at = Some(NOW - 30 * MIN);
        f.said_at = Some(NOW - 29 * MIN);
        assert_eq!(kind(&f), None, "reason: status_after_letter_ignored");
        f.said_at = Some(NOW - 300 * MIN);
        f.last_turn_start = Some(NOW - 29 * MIN);
        f.last_turn_end = Some(NOW - 28 * MIN);
        assert_eq!(kind(&f), None, "reason: turn_after_letter_ignored");
    }

    #[test]
    fn a_seat_that_answered_where_the_sender_cannot_read_is_no_reach_not_no_wake() {
        let mut f = quiet();
        f.letter_at = Some(NOW - 30 * MIN);
        f.last_turn_start = Some(NOW - 29 * MIN);
        f.last_turn_end = Some(NOW - 28 * MIN);
        f.answered_elsewhere = Some(ReplyTo::Pending);
        assert_eq!(kind(&f), Some(Kind::NoReach), "reason: no_reach_not_listed");
        // the turn was before the letter: the answer is not to this letter
        f.last_turn_start = Some(NOW - 31 * MIN);
        assert_eq!(kind(&f), Some(Kind::NoWake), "reason: old_turn_counted");
    }

    #[test]
    fn two_hours_without_a_turn_is_idle_unless_it_waits() {
        let mut f = quiet();
        f.last_turn_end = Some(NOW - 120 * MIN);
        assert_eq!(kind(&f), Some(Kind::Idle), "reason: idle_not_listed");
        f.last_turn_end = Some(NOW - 119 * MIN);
        assert_eq!(kind(&f), None, "reason: idle_listed_early");
        f.last_turn_end = Some(NOW - 300 * MIN);
        for (said, lease, countdown) in [
            (Some(Said::Waits), false, false),
            (Some(Said::Clear), true, false),
            (Some(Said::Clear), false, true),
        ] {
            f.said = said;
            f.waits_lease = lease;
            f.countdown = countdown;
            assert_eq!(
                kind(&f),
                None,
                "reason: waiting_seat_listed {said:?} {lease} {countdown}"
            );
        }
    }

    #[test]
    fn an_open_turn_whose_state_aibd_cannot_read_is_never_listed_as_idle() {
        let mut f = quiet();
        f.turn_open = None;
        assert_eq!(kind(&f), None, "reason: unknown_turn_guessed");
    }

    #[test]
    fn nothing_is_judged_ten_minutes_after_a_start() {
        let f = quiet();
        assert!(
            in_grace(NOW - 9 * MIN, &f, NOW),
            "reason: aibd_start_judged"
        );
        assert!(!in_grace(NOW - 10 * MIN, &f, NOW), "reason: grace_too_long");
        let mut g = quiet();
        g.started_at = Some(NOW - 9 * MIN);
        assert!(
            in_grace(NOW - 600 * MIN, &g, NOW),
            "reason: seat_start_judged"
        );
    }

    #[test]
    fn unread_and_dirty_never_block_and_what_aibd_cannot_read_does() {
        let mut c = Check {
            turn_open: Some(false),
            work_running: Some(false),
            leases: Some(vec![]),
            tickets: Some(0),
            unread: Some(3),
            dirty: Some(2),
        };
        assert!(c.clean(), "reason: unread_blocks {:?}", c.blocks());
        c.leases = Some(vec!["h1".into()]);
        assert_eq!(
            c.blocks(),
            vec!["lease:h1".to_owned()],
            "reason: lease_not_block"
        );
        // leases live on the test machines: not read is listed, the program that holds one blocks
        c.leases = None;
        assert!(c.clean(), "reason: unknown_lease_blocks {:?}", c.blocks());
        assert_eq!(c.view()["leases"], Value::Null);
        c.work_running = None;
        assert_eq!(
            c.blocks(),
            vec!["work_running".to_owned()],
            "reason: unknown_work_clean"
        );
        c.work_running = Some(true);
        assert_eq!(
            c.blocks(),
            vec!["work_running".to_owned()],
            "reason: work_not_block"
        );
        c.work_running = Some(false);
        c.leases = Some(vec![]);
        c.tickets = Some(1);
        assert_eq!(
            c.blocks(),
            vec!["ticket".to_owned()],
            "reason: ticket_not_block"
        );
        c.tickets = Some(0);
        c.turn_open = Some(true);
        assert_eq!(
            c.blocks(),
            vec!["turn_open".to_owned()],
            "reason: turn_not_block"
        );
        assert_eq!(c.view()["unread"], 3);
        // a turn or a ticket aibd could not read blocks (clean is what aibd saw)
        c.turn_open = None;
        assert_eq!(
            c.blocks(),
            vec!["turn_open".to_owned()],
            "reason: unknown_turn_clean"
        );
        c.turn_open = Some(false);
        c.tickets = None;
        assert_eq!(
            c.blocks(),
            vec!["ticket".to_owned()],
            "reason: unknown_ticket_clean"
        );
        let blind = Check::default();
        assert_eq!(
            blind.view()["dirty"],
            Value::Null,
            "reason: unknown_read_as_zero"
        );
    }

    #[test]
    fn a_block_word_is_said_in_the_window() {
        assert_eq!(block_words("turn_open").as_deref(), Some("有一輪還沒做完"));
        assert_eq!(
            block_words("work_running").as_deref(),
            Some("它開的程式還在跑")
        );
        assert_eq!(block_words("ticket").as_deref(), Some("有一張單在等確認"));
        assert_eq!(block_words("lease:h1").as_deref(), Some("借著測試機 h1"));
        assert_eq!(block_words("lease:a b"), None, "reason: odd_host_said");
        assert_eq!(block_words("unread"), None, "reason: unknown_code_said");
    }

    #[test]
    fn the_match_code_is_the_sorted_list_and_changes_with_one_seat() {
        let a = list_sha(&["seat_b".into(), "seat_a".into()]);
        assert_eq!(
            a,
            list_sha(&["seat_a".into(), "seat_b".into()]),
            "reason: order_matters"
        );
        assert_eq!(a.len(), 16);
        // the same bytes the page is told about: "seat_a\nseat_b"
        let d = Sha256::digest(b"seat_a\nseat_b");
        let want: String = d.iter().take(8).map(|b| format!("{b:02x}")).collect();
        assert_eq!(a, want, "reason: not_sorted_newline_sha");
        assert_ne!(
            a,
            list_sha(&["seat_a".into()]),
            "reason: one_seat_less_same_code"
        );
    }

    #[test]
    fn rest_all_takes_only_clean_unmuted_no_wake_and_idle() {
        let f = quiet();
        let clean = Check {
            turn_open: Some(false),
            work_running: Some(false),
            leases: Some(vec![]),
            tickets: Some(0),
            ..Check::default()
        };
        let held = Check {
            leases: Some(vec!["h1".into()]),
            ..clean.clone()
        };
        let j = |kind| Judged { kind, since: NOW };
        let row = |id, kind, check, muted| Row {
            seat_id: id,
            code: "c",
            name: "n",
            judged: j(kind),
            facts: &f,
            rss: None,
            check,
            muted,
        };
        let rows = [
            row("s_idle", Kind::Idle, &clean, false),
            row("s_wake", Kind::NoWake, &clean, false),
            row("s_stuck", Kind::Stuck, &clean, false),
            row("s_reach", Kind::NoReach, &clean, false),
            row("s_held", Kind::Idle, &held, false),
            row("s_muted", Kind::Idle, &clean, true),
        ];
        let v = rest_all(&rows);
        assert_eq!(
            v["seat_ids"],
            json!(["s_idle", "s_wake"]),
            "reason: rest_all_list {v}"
        );
        assert_eq!(v["list_sha"], list_sha(&["s_idle".into(), "s_wake".into()]));
        let one = row_view(&rows[3], Some("x"));
        assert_eq!(one["reply_to"], Value::Null, "{one}");
        assert_eq!(one["rss"], Value::Null, "reason: unknown_rss_zero");
        assert!(row_view(&rows[0], None).get("reply_to").is_none());
    }
}
