//! Ghost seats, the reading part (r46; DESIGN-ghost-seats-9ad07-1218 r1 §4, afb95 REVIEW
//! decision 2 and M3): one pass over what aibd already keeps, judged by [`crate::ghost`], as
//! the person's page reads it with `ghost_list`. Read only; it changes nothing.
//!
//! Where each fact comes from (all in memory unless said):
//! - the seat's session, its start and pid: [`crate::sessions::Sessions`];
//! - a turn open, its start and last output: `in_turn` / `turn_of`; between turns the last
//!   output on the usage board (the last line a turn wrote: aibd keeps no turn end);
//! - the status line: [`crate::seat_now::board`];
//! - letters: the message rows to `seat:<id>` with status `delivered` and `delivered_at`;
//! - programs: one process snapshot (pid, parent, name, memory, start), the seat's own
//!   work found as [`crate::account_relay::work_under`] finds it;
//! - tickets waiting: the consent queue on macOS (`None` elsewhere).
//!
//! Not read (so `None`, never listed on them): test machine leases (they live on the test
//! machines), a countdown the seat set, where an answer went (`no_reach` is not listed until
//! seat_send records refused answers). A seat with no live session holds nothing and is not
//! listed.
use std::collections::BTreeMap;

use serde_json::{json, Value};

use crate::api::AppState;
use crate::ghost::{self, Check, Facts, Limits, Row, Said};

/// The act the person's page reads the list with.
pub const LIST: &str = "ghost_list";

/// One process in the snapshot. Only the bare program name goes anywhere near the page
/// (afb95 decision 2: no command line, no full path, no environment).
#[derive(Debug, Clone)]
pub struct Proc {
    pub pid: u32,
    pub parent: u32,
    pub name: String,
    pub rss: u64,
    pub start: u64,
    /// the account it runs as; `None` when not read
    pub user: Option<sysinfo::Uid>,
}

/// Every process now with its memory and start; `None` = not read. Blocking: call it from
/// `spawn_blocking`.
pub fn procs_now() -> Option<Vec<Proc>> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let mut sys = System::new().ok()?;
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_memory()
            .with_user(sysinfo::UpdateKind::OnlyIfNotSet),
    );
    let out: Vec<Proc> = sys
        .processes()
        .iter()
        .map(|(pid, p)| Proc {
            pid: pid.as_u32(),
            parent: p.parent().map_or(0, sysinfo::Pid::as_u32),
            name: p.name().to_string_lossy().into_owned(),
            rss: p.memory(),
            start: p.start_time(),
            user: p.user_id().cloned(),
        })
        .collect();
    (!out.is_empty()).then_some(out)
}

/// The memory of `root` and everything under it (the seat's CLI and what it started).
pub fn tree_rss(root: u32, procs: &[Proc]) -> u64 {
    let mut sum = 0;
    let mut todo = vec![root];
    let mut seen = std::collections::BTreeSet::new();
    while let Some(pid) = todo.pop() {
        if !seen.insert(pid) {
            continue;
        }
        for p in procs.iter().filter(|p| p.pid == pid) {
            sum += p.rss;
        }
        todo.extend(
            procs
                .iter()
                .filter(|p| p.parent == pid && p.pid != pid)
                .map(|p| p.pid),
        );
    }
    sum
}

/// The AI programs a person may start outside AIB, by their bare program name (afb95
/// decision 2: a hint only, the name can be anything).
pub fn outside_kind(name: &str) -> Option<&'static str> {
    let n = name.to_ascii_lowercase();
    let n = n.strip_suffix(".exe").unwrap_or(&n);
    ["claude", "codex", "grok", "copilot", "agy"]
        .into_iter()
        .find(|k| *k == n)
}

/// Whether `pid` is `root` or under it (parents followed at most 64 steps).
pub fn under(pid: u32, root: u32, procs: &[Proc]) -> bool {
    let mut at = pid;
    for _ in 0..64 {
        if at == root {
            return true;
        }
        match procs.iter().find(|p| p.pid == at) {
            Some(p) if p.parent != 0 && p.parent != at => at = p.parent,
            _ => return false,
        }
    }
    false
}

/// The AI programs of this account that aibd did not start (not under aibd's own process):
/// the kind, pid, start, memory and the bare program name; never a command line, a path, the
/// environment or open files (afb95 decision 2). Where it runs (terminal, folder) is not read:
/// null, the page says 量不到.
pub fn outside(procs: &[Proc], aibd: u32, muted: &[String]) -> (Vec<Value>, usize) {
    let me = procs
        .iter()
        .find(|p| p.pid == aibd)
        .and_then(|p| p.user.clone());
    let mut rows = Vec::new();
    let mut quiet = 0;
    for p in procs {
        let Some(kind) = outside_kind(&p.name) else {
            continue;
        };
        let same_user = me.is_some() && p.user == me;
        if !same_user || under(p.pid, aibd, procs) {
            continue;
        }
        if muted.iter().any(|m| m.eq_ignore_ascii_case(&p.name)) {
            quiet += 1;
            continue;
        }
        rows.push(json!({
            "kind": kind,
            "pid": p.pid,
            "started_at": (p.start > 0).then(|| crate::install::rfc3339(p.start)),
            "rss": p.rss,
            "term": Value::Null,
            "exe": p.name,
            "cwd_tail": Value::Null,
        }));
    }
    (rows, quiet)
}

/// What the seat's status line says.
pub fn said_of(state: &str) -> Option<Said> {
    match state {
        "busy" => Some(Said::Busy),
        "reply" | "decide" => Some(Said::Waits),
        "clear" => Some(Said::Clear),
        _ => None,
    }
}

/// The oldest letter delivered to the seat at or after `since` (all of them when `None`):
/// rows with status `delivered` and an integer `delivered_at`.
pub fn oldest_delivered(rows: &[aib_store::MessageRow], since: Option<i64>) -> Option<i64> {
    rows.iter()
        .filter(|r| r.item.get("status").and_then(Value::as_str) == Some("delivered"))
        .filter_map(|r| r.item.get("delivered_at").and_then(Value::as_i64))
        .filter(|at| since.is_none_or(|s| *at >= s))
        .min()
}

/// The status line's item for the page: masked, one line, at most 80 characters
/// (afb95 M3: it is the seat's own text; the page shows it with textContent).
pub fn status_text(item: &str) -> String {
    let one = item.replace(['\n', '\r'], " ");
    crate::owner_ok::cut_to(&crate::secret_mask::mask(&one), 80)
}

/// One seat's facts and check from what aibd keeps; `None` when the seat has no live session.
pub fn seat_facts(
    st: &AppState,
    seat_id: &str,
    procs: Option<&[Proc]>,
    letters: &[aib_store::MessageRow],
    tickets: Option<u32>,
) -> Option<(Facts, Check, Option<u64>)> {
    let sid = st.sessions.live_session(seat_id)?;
    let s = st.sessions.get(&sid)?;
    let unix = crate::revive::unix_of;
    let turn_open = st.sessions.in_turn(seat_id);
    let turn = st.sessions.turn_of(seat_id);
    let board_out = crate::usage::board()
        .all()
        .into_iter()
        .filter(|u| u.session_id == sid)
        .find_map(|u| u.last_output_at.as_deref().and_then(unix));
    let turn_start = turn
        .as_ref()
        .and_then(|t| unix(&t.started_at))
        .or_else(|| st.sessions.last_input_at(seat_id).as_deref().and_then(unix));
    let last_output_at = turn
        .as_ref()
        .and_then(|t| t.output_at.as_deref().and_then(unix))
        .or(board_out)
        .or(if turn_open { turn_start } else { None });
    let now_line = crate::seat_now::board().get(seat_id);
    let (pid, procs) = (s.pid, procs.filter(|_| s.pid != 0));
    let child_running = procs.map(|p| {
        // no command line is read here: what cannot be told is work (as before)
        let t: Vec<crate::account_relay::ProcRow> = p
            .iter()
            .map(|x| (x.pid, x.parent, x.name.clone(), Vec::new()))
            .collect();
        !crate::account_relay::work_under(pid, &t).is_empty()
    });
    let facts = Facts {
        started_at: unix(&s.started_at),
        turn_open: Some(turn_open),
        last_output_at,
        child_running,
        last_turn_start: turn_start,
        // aibd keeps no turn end: between turns, the turn's last output
        last_turn_end: if turn_open { None } else { board_out },
        letter_at: oldest_delivered(letters, turn_start),
        said: now_line.as_ref().and_then(|n| said_of(n.state)),
        said_at: now_line.as_ref().and_then(|n| unix(&n.updated_at)),
        waits_lease: false,
        countdown: false,
        answered_elsewhere: None,
    };
    let unread = letters
        .iter()
        .filter(|r| r.item.get("status").and_then(Value::as_str) == Some("delivered"))
        .count();
    let check = Check {
        turn_open: Some(turn_open),
        work_running: child_running,
        leases: None,
        tickets,
        unread: u32::try_from(unread).ok(),
        dirty: None,
    };
    Some((facts, check, procs.map(|p| tree_rss(pid, p))))
}

/// Tickets waiting in the consent queue per 2.0 seat id; `None` where aibd cannot read it.
#[cfg(target_os = "macos")]
pub(crate) fn tickets_by_seat() -> Option<BTreeMap<String, u32>> {
    let (list, _) = crate::consent_pending::waiting_now();
    let mut by = BTreeMap::new();
    for v in &list {
        if let Some(s) = v.get("seat").and_then(Value::as_str) {
            *by.entry(s.to_owned()).or_insert(0) += 1;
        }
    }
    Some(by)
}

/// Only macOS has the consent queue: not read elsewhere.
#[cfg(not(target_os = "macos"))]
pub(crate) fn tickets_by_seat() -> Option<BTreeMap<String, u32>> {
    None
}

/// The person's mutes: `ghost_mute` in page_prefs, `{seats: {"<seat_id>": ["<kind>", …]}, …}`.
pub fn muted(prefs: &Value, seat_id: &str, kind: &str) -> bool {
    prefs
        .get("seats")
        .and_then(|s| s.get(seat_id))
        .and_then(Value::as_array)
        .is_some_and(|ks| ks.iter().any(|k| k.as_str() == Some(kind)))
}

/// `ghost_list`: the whole list for the person's built-in page; `counts_only` (a lower
/// pairing) gets `{at, counts}` and nothing else.
pub async fn list(st: &AppState, counts_only: bool, lim: Limits) -> Value {
    let now = crate::revive::unix_of(&crate::sessions::now_rfc3339()).unwrap_or(0);
    let store = st.store.clone();
    let (metas, seats) = tokio::task::spawn_blocking(move || (store.seat_metas(), store.seats()))
        .await
        .unwrap_or((Ok(Vec::new()), Ok(Vec::new())));
    let (metas, seats) = (metas.unwrap_or_default(), seats.unwrap_or_default());
    let procs = tokio::task::spawn_blocking(procs_now).await.ok().flatten();
    let tickets = tokio::task::spawn_blocking(tickets_by_seat)
        .await
        .ok()
        .flatten();
    let data = crate::registry::data_of(st);
    let prefs = tokio::task::spawn_blocking(move || {
        crate::page_prefs::get(&data, crate::page_prefs::GHOST_MUTE)
    })
    .await
    .ok()
    .and_then(Result::ok)
    .map_or(Value::Null, |(v, _)| v);
    let started = crate::api::process_started_at().unwrap_or(0);
    let mut grace_until: Option<i64> = None;
    let mut out = Vec::new();
    let mut muted_n = 0usize;
    for m in &metas {
        // host and site seats are the person's own doors; not listed
        if matches!(m.mode.as_deref(), Some("host" | "site")) {
            continue;
        }
        let Some(seat) = seats.iter().find(|s| s.seat_id == m.seat_id) else {
            continue;
        };
        let (db, key) = (st.messages.clone(), format!("seat:{}", m.seat_id));
        let letters = tokio::task::spawn_blocking(move || db.open_to(&key, aib_store::PAGE_MAX))
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or_default();
        let t = tickets
            .as_ref()
            .map(|b| b.get(&m.seat_id).copied().unwrap_or(0));
        let Some((facts, check, rss)) = seat_facts(st, &m.seat_id, procs.as_deref(), &letters, t)
        else {
            continue;
        };
        if ghost::in_grace(i64::try_from(started).unwrap_or(now), &facts, now) {
            let until = i64::try_from(started)
                .unwrap_or(now)
                .max(facts.started_at.unwrap_or(now))
                + ghost::GRACE_SECS;
            grace_until = Some(grace_until.map_or(until, |g| g.max(until)));
            continue;
        }
        let Some(judged) = ghost::judge(&facts, &lim, now) else {
            continue;
        };
        let is_muted = muted(&prefs, &m.seat_id, judged.kind.word());
        if is_muted {
            muted_n += 1;
        }
        let status = crate::seat_now::board()
            .get(&m.seat_id)
            .map(|n| status_text(&n.item));
        out.push((
            m.seat_id.clone(),
            crate::seats::seat_code(&m.seat_id),
            seat.name.clone(),
            judged,
            facts,
            check,
            rss,
            is_muted,
            status,
        ));
    }
    let rows: Vec<Row<'_>> = out
        .iter()
        .map(
            |(id, code, name, judged, facts, check, rss, muted, _)| Row {
                seat_id: id,
                code,
                name,
                judged: *judged,
                facts,
                rss: *rss,
                check,
                muted: *muted,
            },
        )
        .collect();
    let shown: Vec<&Row<'_>> = rows.iter().filter(|r| !r.muted).collect();
    let muted_exe: Vec<String> = prefs
        .get("outside")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    // programs a seat left (r46 ghost-end §1): read on their own, never guessed
    let left = match procs.clone() {
        Some(p) => {
            let m = metas.clone();
            let r = crate::ghost_left::reapers_of(|| st.sessions.live_roots());
            let work = crate::seats::seat_work_root(st.sessions.private_dir());
            tokio::task::spawn_blocking(move || {
                crate::ghost_left::left_with(&p, &m, &work, r.as_ref())
            })
            .await
            .ok()
        }
        None => None,
    };
    let left_pids: Vec<u32> = left.iter().flatten().map(|l| l.pid).collect();
    let (outside_v, outside_muted) = procs.as_deref().map_or((Vec::new(), 0), |p| {
        outside(p, std::process::id(), &muted_exe)
    });
    // a program listed as left is not listed again as outside
    let outside_v: Vec<Value> = outside_v
        .into_iter()
        .filter(|r| {
            r["pid"]
                .as_u64()
                .is_none_or(|pid| !left_pids.iter().any(|l| u64::from(*l) == pid))
        })
        .collect();
    let left_v: Option<Vec<Value>> = left.as_ref().map(|ls| {
        ls.iter()
            .map(|l| {
                crate::ghost_left::left_view(l, st.sessions.live_session(&l.seat_id).is_some())
            })
            .collect()
    });
    let counts = json!({
        "seats": shown.len(),
        "outside": procs.as_ref().map(|_| outside_v.len()),
        "left": left_v.as_ref().map(Vec::len),
        "muted": muted_n + outside_muted,
    });
    let at = crate::sessions::now_rfc3339();
    if counts_only {
        return json!({ "at": at, "counts": counts });
    }
    let seats_v: Vec<Value> = rows
        .iter()
        .zip(out.iter())
        .filter(|(r, _)| !r.muted)
        .map(|(r, o)| ghost::row_view(r, o.8.as_deref()))
        .collect();
    let grace = grace_until.is_some() && rows.is_empty();
    let mut v = json!({
        "at": at,
        "grace": grace,
        "limits": {"stuck_min": lim.stuck_min, "wake_min": lim.wake_min, "idle_min": lim.idle_min},
        "seats": seats_v,
        "outside": outside_v,
        "left": left_v.unwrap_or_default(),
        // Windows ends a left program only by force (ghost_end hard_only): the page shows that
        // one button from the start
        "end_hard_only": cfg!(windows),
        "rest_all": ghost::rest_all(&rows),
        "counts": counts,
    });
    if let (true, Some(g)) = (grace, grace_until.and_then(|g| u64::try_from(g).ok())) {
        v["grace_until"] = json!(crate::install::rfc3339(g));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: u32, parent: u32, rss: u64) -> Proc {
        Proc {
            pid,
            parent,
            name: "x".into(),
            rss,
            start: 0,
            user: None,
        }
    }

    fn named(pid: u32, parent: u32, name: &str, user: Option<sysinfo::Uid>) -> Proc {
        Proc {
            name: name.into(),
            user,
            ..p(pid, parent, 1)
        }
    }

    #[test]
    fn outside_lists_this_accounts_ai_programs_not_under_aibd_and_only_their_bare_names() {
        let me = procs_now()
            .and_then(|ps| ps.into_iter().find(|x| x.pid == std::process::id()))
            .and_then(|x| x.user);
        let Some(me) = me else {
            // a platform where the account is not read lists nothing; nothing to check here
            return;
        };
        let procs = [
            named(100, 1, "aibd", Some(me.clone())),
            named(101, 100, "claude", Some(me.clone())),
            named(200, 1, "claude", Some(me.clone())),
            named(201, 1, "Codex.exe", Some(me.clone())),
            named(202, 1, "vim", Some(me.clone())),
            named(203, 1, "grok", None),
        ];
        let (rows, quiet) = outside(&procs, 100, &[]);
        let pids: Vec<u64> = rows.iter().filter_map(|r| r["pid"].as_u64()).collect();
        assert_eq!(pids, vec![200, 201], "reason: outside_list {rows:?}");
        assert_eq!(rows[1]["kind"], "codex", "reason: exe_suffix_case");
        assert_eq!(quiet, 0);
        let keys: Vec<&String> = rows[0].as_object().unwrap().keys().collect();
        for k in keys {
            assert!(
                [
                    "kind",
                    "pid",
                    "started_at",
                    "rss",
                    "term",
                    "exe",
                    "cwd_tail"
                ]
                .contains(&k.as_str()),
                "reason: field_leaks {k}"
            );
        }
        let (rows, quiet) = outside(&procs, 100, &["claude".into()]);
        assert_eq!(rows.len(), 1, "reason: mute_ignored");
        assert_eq!(quiet, 1);
    }

    #[test]
    fn under_follows_parents_and_stops_on_a_loop() {
        let procs = [
            p(10, 1, 0),
            p(11, 10, 0),
            p(12, 11, 0),
            p(30, 31, 0),
            p(31, 30, 0),
        ];
        assert!(under(12, 10, &procs), "reason: grandchild_not_under");
        assert!(!under(10, 11, &procs), "reason: parent_under_child");
        assert!(!under(30, 99, &procs), "reason: loop_under");
    }

    #[test]
    fn a_seats_memory_is_its_cli_and_everything_under_it_and_nothing_else() {
        let procs = [p(10, 1, 100), p(11, 10, 20), p(12, 11, 3), p(20, 1, 999)];
        assert_eq!(tree_rss(10, &procs), 123, "reason: tree_rss_wrong");
        assert_eq!(tree_rss(11, &procs), 23);
        // a loop in the parents does not run forever
        let looped = [p(30, 31, 1), p(31, 30, 2)];
        assert_eq!(tree_rss(30, &looped), 3, "reason: loop_counted_twice");
    }

    #[test]
    fn the_status_line_words_are_read_as_the_judge_needs_them() {
        assert_eq!(said_of("busy"), Some(Said::Busy));
        assert_eq!(
            said_of("reply"),
            Some(Said::Waits),
            "reason: reply_not_waiting"
        );
        assert_eq!(
            said_of("decide"),
            Some(Said::Waits),
            "reason: decide_not_waiting"
        );
        assert_eq!(said_of("clear"), Some(Said::Clear));
        assert_eq!(said_of("other"), None, "reason: unknown_state_read");
    }

    #[test]
    fn a_seats_mute_is_per_kind() {
        let prefs = json!({"seats": {"seat_a": ["idle"]}, "outside": []});
        assert!(muted(&prefs, "seat_a", "idle"));
        assert!(!muted(&prefs, "seat_a", "stuck"), "reason: mute_all_kinds");
        assert!(!muted(&prefs, "seat_b", "idle"), "reason: mute_all_seats");
        assert!(!muted(&Value::Null, "seat_a", "idle"));
    }

    #[test]
    fn the_status_text_is_one_line_and_cut() {
        let t = status_text(&format!("a\nb{}", "x".repeat(200)));
        assert!(!t.contains('\n'), "reason: newline_kept");
        assert!(
            t.chars().count() <= 81,
            "reason: not_cut {}",
            t.chars().count()
        );
    }
}
