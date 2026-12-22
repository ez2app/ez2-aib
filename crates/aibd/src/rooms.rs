//! DESIGN-ai-rooms-18992-1215 r0 + r1 (afb95 REVIEW-ai-rooms-r1: no M): which room of the AI
//! rooms panel each seat is in, and when it moved, for `GET /api/v1/now`.
//!
//! - **kind**: what a claude seat's own stream-json says it is doing, by the *kind* of the tool
//!   only ([`kind_of_tool`]): `code` (Edit / Write / MultiEdit / NotebookEdit), `run` (Bash /
//!   PowerShell), `look` (reads, web, an `mcp__` tool, any tool not known: afb95 N2, a display,
//!   not a fence), `think` (an assistant line with no tool). A tool's name, its input and an MCP
//!   server's name are never kept: only one of the four words is. Codex and the other brands:
//!   no kind (`null`) until measured (design 1.1).
//! - afb95 N1: a line is looked at only when its bytes say `"type":"assistant"` (and parsed
//!   only when they say `"tool_use"` too) or `"type":"result"`; a line over [`LINE_MAX`] is not
//!   parsed (an assistant one counts as `think`).
//! - **room** ([`decide`]): decide → `you`; reply → `wait`; no running session, or a cleared
//!   line and no kind → `idle`; a kind heard in the last [`KIND_FRESH_S`] → that kind; else
//!   `think`. `review` is never a room here: the page turns look / run into review for a seat
//!   with `reviewer` (r1).
//! - **err** (r1): `turn_error` (the last result line said `is_error: true`; gone at the next
//!   assistant line or a result that is not an error), `provider_limit` (aibd's own reading of
//!   the account limit, [`crate::account_relay::limit_failed_at`]), `exited` (the seat's last
//!   session ended on its own with a code other than 0, or a signal; gone when a session starts
//!   again). A code only, never the error's words; an err is not a room and is not recorded.
//! - **history**: each seat's moves `{at, room}`, recorded only when the room changes, at most
//!   [`HISTORY_MAX`] and [`HISTORY_S`]; in memory (gone on restart, like the seats' lines). At
//!   start the moves `seat.now` journaled are put back ([`replay`]): state only, so a restarted
//!   aibd shows think where a seat was coding. A stopped seat keeps its history; an archived
//!   one loses it.
//! - `reviewer` (afb95 N3): the seat is a `reviewer` member of a thread with a post in the last
//!   [`HISTORY_S`] (`thread_members`): a user folder page learns that much, nothing of the thread.

use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Mutex, MutexGuard};

/// The rooms aibd gives (the page's eighth, `review`, is the page's own).
pub const ROOMS: [&str; 7] = ["you", "code", "run", "look", "think", "wait", "idle"];
/// A kind stays the seat's room this long after it was heard.
pub const KIND_FRESH_S: i64 = 90;
/// Moves kept per seat.
pub const HISTORY_MAX: usize = 1000;
/// Moves older than this go (24 h).
pub const HISTORY_S: i64 = 86_400;
/// A stdout line longer than this is never parsed (afb95 N1: 1 MiB).
pub const LINE_MAX: usize = 1 << 20;
/// `seat.now` events read back at start, the newest.
pub const REPLAY_MAX: u32 = 5000;

const CODE: [&str; 4] = ["Edit", "Write", "MultiEdit", "NotebookEdit"];
const RUN: [&str; 2] = ["Bash", "PowerShell"];

/// The kind of a tool by its name: `code`, `run`, or `look` (reads, web, MCP, anything else).
pub fn kind_of_tool(name: &str) -> &'static str {
    if CODE.contains(&name) {
        "code"
    } else if RUN.contains(&name) {
        "run"
    } else {
        "look"
    }
}

/// What one stdout line says, if anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heard {
    /// An assistant line: the kind of its last tool, or `think`.
    Kind(&'static str),
    /// A turn ended: whether as an error.
    Result { error: bool },
}

fn has(raw: &[u8], what: &[u8]) -> bool {
    raw.windows(what.len()).any(|w| w == what)
}

/// One claude stream-json stdout line, by its bytes first (afb95 N1).
pub fn heard_of(raw: &[u8]) -> Option<Heard> {
    if has(raw, br#""type":"assistant""#) {
        if raw.len() > LINE_MAX || !has(raw, br#""tool_use""#) {
            return Some(Heard::Kind("think"));
        }
        let v: Value = serde_json::from_slice(raw).ok()?;
        if v.get("type").and_then(Value::as_str) != Some("assistant") {
            return None;
        }
        let kind = v["message"]["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| c.get("type").and_then(Value::as_str) == Some("tool_use"))
            .filter_map(|c| c.get("name").and_then(Value::as_str))
            .map(kind_of_tool)
            .next_back()
            .unwrap_or("think");
        return Some(Heard::Kind(kind));
    }
    if has(raw, br#""type":"result""#) && raw.len() <= LINE_MAX {
        let v: Value = serde_json::from_slice(raw).ok()?;
        if v.get("type").and_then(Value::as_str) != Some("result") {
            return None;
        }
        let error = v.get("is_error").and_then(Value::as_bool) == Some(true);
        return Some(Heard::Result { error });
    }
    None
}

/// The room (design 1.2), from the seat's line state (`None`: no line, cleared), whether a
/// session of it runs, and the kind heard in the last [`KIND_FRESH_S`].
pub fn decide(state: Option<&str>, live: bool, kind: Option<&'static str>) -> &'static str {
    match state {
        Some("decide") => return "you",
        Some("reply") => return "wait",
        _ => {}
    }
    if !live || (state.is_none() && kind.is_none()) {
        return "idle";
    }
    kind.unwrap_or("think")
}

/// The room a journaled `seat.now` state stands for at start (no kind, no session known).
pub fn room_of_state(state: &str) -> &'static str {
    match state {
        "decide" => "you",
        "reply" => "wait",
        "busy" => "think",
        _ => "idle",
    }
}

#[derive(Debug, Default)]
struct Seat {
    /// The last kind heard and when (Unix seconds).
    kind: Option<(&'static str, i64)>,
    turn_error: bool,
    /// When [`Self::turn_error`] was heard (Unix seconds).
    failed_at: i64,
    exited: bool,
    live: bool,
    /// `(Unix seconds, RFC 3339, room)`, oldest first.
    moves: VecDeque<(i64, String, &'static str)>,
}

impl Seat {
    fn fresh_kind(&self, now: i64) -> Option<&'static str> {
        self.kind
            .filter(|(_, at)| now - at < KIND_FRESH_S)
            .map(|(k, _)| k)
    }

    /// Record the room now, when it moved. A kind that went stale moved at its own end.
    fn note(&mut self, state: Option<&str>, now: i64) {
        let room = decide(state, self.live, self.fresh_kind(now));
        // the same room again is no move: push() keeps out a room the seat is already in
        let last = self.moves.back().map(|m| (m.0, m.2));
        let at = match (self.kind, last) {
            // the seat sat in its kind's room until the kind went stale
            (Some((k, heard)), Some((was_at, was))) if was == k && now - heard >= KIND_FRESH_S => {
                (heard + KIND_FRESH_S).max(was_at)
            }
            _ => now,
        };
        self.push(at, room, now);
    }

    /// A move in the same second as the last one takes its place (a room held for no time is
    /// no stay: idle → think → idle in one second, seen at a seat's start, is one idle); when
    /// the one before is then already this room, there is no move at all.
    fn push(&mut self, at: i64, room: &'static str, now: i64) {
        if self.moves.back().is_some_and(|m| m.0 == at) {
            self.moves.pop_back();
        }
        if self.moves.back().map(|m| m.2) != Some(room) {
            self.moves
                .push_back((at, crate::sessions::rfc3339_of_unix(at), room));
        }
        while self.moves.len() > HISTORY_MAX
            || self.moves.front().is_some_and(|m| now - m.0 > HISTORY_S)
        {
            self.moves.pop_front();
        }
    }
}

#[derive(Default)]
pub struct Board {
    inner: Mutex<BTreeMap<String, Seat>>,
}

static BOARD: std::sync::LazyLock<Board> = std::sync::LazyLock::new(Board::default);

pub fn board() -> &'static Board {
    &BOARD
}

/// Unix seconds now.
pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or_default()
}

fn state_of(seat: &str) -> Option<&'static str> {
    crate::seat_now::board().get(seat).map(|n| n.state)
}

impl Board {
    fn lock(&self) -> MutexGuard<'_, BTreeMap<String, Seat>> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// One stdout line of a seat's session (called outside every other lock).
    pub fn heard(&self, seat: &str, raw: &[u8], now: i64) {
        let Some(h) = heard_of(raw) else { return };
        let state = state_of(seat);
        let mut g = self.lock();
        let s = g.entry(seat.to_owned()).or_default();
        s.live = true;
        match h {
            Heard::Kind(k) => {
                s.kind = Some((k, now));
                s.turn_error = false;
            }
            Heard::Result { error } => {
                s.kind = None;
                s.turn_error = error;
                if error {
                    s.failed_at = now;
                }
                // a turn that ended is told by no stored event
                crate::needs::touch();
            }
        }
        s.note(state, now);
    }

    /// The seats whose last turn ended as an error, and when: `err: turn_error` of [`Self::rows`]
    /// with its time (`crate::needs`).
    pub fn turn_errors(&self) -> BTreeMap<String, i64> {
        let g = self.lock();
        let failed = g.iter().filter(|(_, s)| s.turn_error && !s.exited);
        failed.map(|(k, s)| (k.clone(), s.failed_at)).collect()
    }

    /// The seat wrote its line (or cleared it).
    pub fn wrote(&self, seat: &str, now: i64) {
        let state = state_of(seat);
        let mut g = self.lock();
        g.entry(seat.to_owned()).or_default().note(state, now);
    }

    /// A session of the seat started: an `exited` goes.
    pub fn started(&self, seat: &str, now: i64) {
        let state = state_of(seat);
        let mut g = self.lock();
        let s = g.entry(seat.to_owned()).or_default();
        s.live = true;
        s.exited = false;
        s.turn_error = false;
        s.note(state, now);
    }

    /// A session of the seat ended; `still`: another of its sessions runs; `bad`: it ended on
    /// its own with a code other than 0 or a signal.
    pub fn ended(&self, seat: &str, still: bool, bad: bool, now: i64) {
        let state = state_of(seat);
        let mut g = self.lock();
        let s = g.entry(seat.to_owned()).or_default();
        if !still {
            s.live = false;
            s.kind = None;
            s.exited = bad;
        }
        s.note(state, now);
    }

    /// The seat was archived: its history goes with it.
    pub fn forget(&self, seat: &str) {
        self.lock().remove(seat);
    }

    /// At start: the journaled `seat.now` moves back (state only), oldest first.
    pub fn replay(&self, events: &[aib_store::StoredEvent], now: i64) -> usize {
        let mut g = self.lock();
        g.clear();
        for e in events {
            let (Some(seat), Some(state)) = (
                e.payload.get("seat_id").and_then(Value::as_str),
                e.payload.get("state").and_then(Value::as_str),
            ) else {
                continue;
            };
            let Some(at) = crate::revive::unix_of(&e.occurred_at) else {
                continue;
            };
            if now - at > HISTORY_S {
                continue;
            }
            let room = room_of_state(state);
            let s = g.entry(seat.to_owned()).or_default();
            s.push(at, room, now);
        }
        // the moves kept (two in one second are one)
        g.values().map(|s| s.moves.len()).sum()
    }

    /// Every seat's row for `/now`: `room`, `kind`, `room_since`, `reviewer`, `err`, and with
    /// `since` its moves after it. `seats`: the seats with a line, beside those heard.
    pub fn rows(
        &self,
        seats: &BTreeSet<String>,
        reviewers: &BTreeSet<String>,
        since: Option<i64>,
        now: i64,
    ) -> Vec<Value> {
        let limits: BTreeMap<String, bool> = {
            let g = self.lock();
            g.keys()
                .chain(seats.iter())
                .map(|k| {
                    (
                        k.clone(),
                        crate::account_relay::limit_failed_at(k).is_some(),
                    )
                })
                .collect()
        };
        let states: BTreeMap<String, Option<&'static str>> =
            limits.keys().map(|k| (k.clone(), state_of(k))).collect();
        let mut g = self.lock();
        let mut out = Vec::new();
        for (seat, limited) in &limits {
            let s = g.entry(seat.clone()).or_default();
            let state = states.get(seat).copied().flatten();
            s.note(state, now);
            let room = s.moves.back().map_or("idle", |m| m.2);
            let since_at = s.moves.back().map(|m| m.1.clone());
            let err = if s.exited {
                Some("exited")
            } else if *limited {
                Some("provider_limit")
            } else if s.turn_error {
                Some("turn_error")
            } else {
                None
            };
            let mut row = json!({
                "seat_id": seat,
                "room": room,
                "kind": s.fresh_kind(now),
                "room_since": since_at,
                "reviewer": reviewers.contains(seat),
                "err": err.map(|why| json!({"why": why})),
            });
            if let Some(from) = since {
                row["history"] = s
                    .moves
                    .iter()
                    .filter(|m| m.0 > from)
                    .map(|m| json!({"at": m.1, "room": m.2}))
                    .collect();
            }
            out.push(row);
        }
        out
    }
}

/// At start: [`Board::replay`] from the journal.
pub fn reload(store: &aib_store::Store) -> aib_store::Result<usize> {
    let events = store.events_of_types(&["seat.now"], REPLAY_MAX)?;
    Ok(board().replay(&events, now_unix()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assistant(tools: &[&str]) -> Vec<u8> {
        let content: Vec<Value> = if tools.is_empty() {
            vec![json!({"type": "text", "text": "hm"})]
        } else {
            tools
                .iter()
                .map(|t| json!({"type": "tool_use", "id": "toolu_1", "name": t, "input": {"command": "ls"}}))
                .collect()
        };
        serde_json::to_vec(&json!({"type": "assistant", "message": {"content": content}})).unwrap()
    }

    #[test]
    fn each_tool_is_one_kind_and_a_tool_not_known_is_look() {
        for (t, k) in [
            ("Edit", "code"),
            ("Write", "code"),
            ("MultiEdit", "code"),
            ("NotebookEdit", "code"),
            ("Bash", "run"),
            ("PowerShell", "run"),
            ("Read", "look"),
            ("Grep", "look"),
            ("WebFetch", "look"),
            ("mcp__aibd__seat_send", "look"),
            ("SomethingNew", "look"),
            ("edit", "look"),
            ("bash", "look"),
        ] {
            assert_eq!(kind_of_tool(t), k, "{t}");
            assert_eq!(heard_of(&assistant(&[t])), Some(Heard::Kind(k)), "{t}");
        }
        assert_eq!(heard_of(&assistant(&[])), Some(Heard::Kind("think")));
        // the last tool of a line is the kind
        assert_eq!(
            heard_of(&assistant(&["Read", "Bash"])),
            Some(Heard::Kind("run"))
        );
        assert_eq!(
            heard_of(&assistant(&["Bash", "Read"])),
            Some(Heard::Kind("look"))
        );
    }

    #[test]
    fn a_result_says_whether_the_turn_failed_and_other_lines_say_nothing() {
        assert_eq!(
            heard_of(br#"{"type":"result","subtype":"success","is_error":false}"#),
            Some(Heard::Result { error: false })
        );
        assert_eq!(
            heard_of(br#"{"type":"result","subtype":"error_during_execution","is_error":true}"#),
            Some(Heard::Result { error: true })
        );
        assert_eq!(
            heard_of(br#"{"type":"result"}"#),
            Some(Heard::Result { error: false })
        );
        for l in [
            &br#"{"type":"user","message":{"content":[{"type":"tool_result","content":"x"}]}}"#[..],
            br#"{"type":"system","subtype":"init"}"#,
            br#"not json "type":"result""#,
            br#"{"type":"user","note":{"type":"result"}}"#,
        ] {
            assert_eq!(heard_of(l), None, "{}", String::from_utf8_lossy(l));
        }
    }

    #[test]
    fn a_long_line_is_not_parsed() {
        let mut long = br#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash","input":{"x":""#.to_vec();
        long.resize(LINE_MAX + 1, b'a');
        long.extend_from_slice(br#""}}]}}"#);
        assert_eq!(heard_of(&long), Some(Heard::Kind("think")));
        let mut short = long.clone();
        short.drain(200..(LINE_MAX - 100));
        assert_eq!(heard_of(&short), Some(Heard::Kind("run")));
        let mut res = br#"{"type":"result","is_error":true,"result":""#.to_vec();
        res.resize(LINE_MAX + 1, b'a');
        res.extend_from_slice(br#""}"#);
        assert_eq!(heard_of(&res), None);
    }

    #[test]
    fn the_room_follows_the_five_rules_in_order() {
        assert_eq!(decide(Some("decide"), true, Some("code")), "you");
        assert_eq!(decide(Some("decide"), false, None), "you");
        assert_eq!(decide(Some("reply"), true, Some("run")), "wait");
        assert_eq!(decide(Some("busy"), false, Some("run")), "idle");
        assert_eq!(decide(None, true, None), "idle");
        assert_eq!(decide(None, true, Some("look")), "look");
        assert_eq!(decide(Some("busy"), true, Some("code")), "code");
        assert_eq!(decide(Some("busy"), true, None), "think");
        assert_eq!(decide(Some("clear"), true, None), "think");
    }

    fn rooms(b: &Board, seat: &str) -> Vec<(i64, &'static str)> {
        b.lock()[seat].moves.iter().map(|m| (m.0, m.2)).collect()
    }

    #[test]
    fn a_move_is_recorded_only_when_the_room_changes_and_a_stale_kind_ends_at_its_own_time() {
        let b = Board::default();
        let seat = "seat_rooms_t1";
        b.started(seat, 1_000);
        b.heard(seat, &assistant(&["Bash"]), 1_010);
        b.heard(seat, &assistant(&["Bash"]), 1_020);
        b.heard(seat, &assistant(&["Edit"]), 1_030);
        assert_eq!(
            rooms(&b, seat),
            [(1_000, "idle"), (1_010, "run"), (1_030, "code")]
        );
        // read much later: the kind went stale 90 s after it was heard
        let _ = b.rows(&BTreeSet::new(), &BTreeSet::new(), None, 2_000);
        assert_eq!(
            rooms(&b, seat).last(),
            Some(&(1_030 + KIND_FRESH_S, "idle"))
        );
        b.ended(seat, false, false, 2_100);
        assert_eq!(rooms(&b, seat).len(), 4);
    }

    #[test]
    fn moves_in_one_second_are_one_move() {
        // 39ac5 12-16: a seat opened at 2026-12-15T22:34:35Z showed idle → think → idle, all
        // at 22:34:35.000Z
        let t = 1_797_374_075;
        assert_eq!(
            crate::sessions::rfc3339_of_unix(t),
            "2026-12-15T22:34:35.000Z"
        );
        let b = Board::default();
        let seat = "seat_rooms_t7";
        b.started(seat, t - 1);
        b.heard(seat, &assistant(&["Bash"]), t);
        b.heard(
            seat,
            &serde_json::to_vec(&json!({"type": "result"})).unwrap(),
            t,
        );
        assert_eq!(
            rooms(&b, seat),
            [(t - 1, "idle")],
            "reason: same_second_kept"
        );
        // the one before is another room: the last in the second stays, at that second
        b.heard(seat, &assistant(&["Bash"]), t + 1);
        b.heard(seat, &assistant(&["Edit"]), t + 1);
        assert_eq!(
            rooms(&b, seat),
            [(t - 1, "idle"), (t + 1, "code")],
            "reason: last_in_second_lost"
        );
        // a second later is a move
        b.heard(seat, &assistant(&["Bash"]), t + 2);
        assert_eq!(
            rooms(&b, seat),
            [(t - 1, "idle"), (t + 1, "code"), (t + 2, "run")],
            "reason: next_second_merged"
        );
        // at a seat's very start too: the history is the last room of the first second
        let first = "seat_rooms_t8";
        b.started(first, t);
        b.heard(first, &assistant(&["Bash"]), t);
        assert_eq!(rooms(&b, first), [(t, "run")], "reason: start_second_kept");
    }

    #[test]
    fn the_history_keeps_a_day_and_a_thousand_moves() {
        let b = Board::default();
        let seat = "seat_rooms_t2";
        b.started(seat, 0);
        for i in 0..(HISTORY_MAX as i64 + 10) {
            let t = if i % 2 == 0 { "Bash" } else { "Edit" };
            b.heard(seat, &assistant(&[t]), 1 + i);
        }
        assert_eq!(rooms(&b, seat).len(), HISTORY_MAX);
        b.heard(seat, &assistant(&["Read"]), HISTORY_S + 600);
        assert!(rooms(&b, seat)
            .iter()
            .all(|m| HISTORY_S + 600 - m.0 <= HISTORY_S));
        assert!(rooms(&b, seat).len() < HISTORY_MAX);
    }

    #[test]
    fn err_is_a_code_set_and_cleared_as_the_design_says() {
        let b = Board::default();
        let seat = "seat_rooms_t3";
        let none = BTreeSet::new();
        let err = |b: &Board, now| b.rows(&none, &none, None, now)[0]["err"].clone();
        b.started(seat, 10);
        b.heard(seat, br#"{"type":"result","is_error":true}"#, 11);
        assert_eq!(err(&b, 12), json!({"why": "turn_error"}));
        // 待決收齊: with its time, while it is the last thing the seat did
        let failed = BTreeMap::from([(seat.to_owned(), 11)]);
        assert_eq!(b.turn_errors(), failed, "reason: failed_turn_not_told");
        b.heard(seat, &assistant(&[]), 13);
        assert_eq!(err(&b, 14), Value::Null);
        assert!(b.turn_errors().is_empty(), "reason: went_on_still_failed");
        b.heard(seat, br#"{"type":"result","is_error":true}"#, 15);
        b.heard(seat, br#"{"type":"result","is_error":false}"#, 16);
        assert_eq!(err(&b, 17), Value::Null);
        b.ended(seat, false, true, 18);
        assert_eq!(err(&b, 19), json!({"why": "exited"}));
        b.ended(seat, false, false, 20);
        assert_eq!(err(&b, 21), Value::Null);
        b.ended(seat, false, true, 22);
        b.started(seat, 23);
        assert_eq!(err(&b, 24), Value::Null);
        // another session still runs: not exited
        b.ended(seat, true, true, 25);
        assert_eq!(err(&b, 26), Value::Null);
    }

    #[test]
    fn a_row_has_codes_and_times_never_a_tool_or_its_input() {
        let b = Board::default();
        let seat = "seat_rooms_t4";
        b.started(seat, 100);
        let line = serde_json::to_vec(&json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "name": "mcp__secret_server__x", "input": {"q": "find-the-key"}},
        ]}}))
        .unwrap();
        b.heard(seat, &line, 101);
        let bash = serde_json::to_vec(&json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "name": "Bash", "input": {"command": "cat /very/secret-file"}},
        ]}}))
        .unwrap();
        b.heard(seat, &bash, 102);
        let mut rev = BTreeSet::new();
        rev.insert(seat.to_owned());
        let rows = b.rows(&BTreeSet::new(), &rev, Some(0), 103);
        let text = serde_json::to_string(&rows).unwrap();
        for w in [
            "secret_server",
            "find-the-key",
            "secret-file",
            "Bash",
            "mcp__",
        ] {
            assert!(!text.contains(w), "{w} in {text}");
        }
        assert_eq!(rows[0]["room"], "run");
        assert_eq!(rows[0]["kind"], "run");
        assert_eq!(rows[0]["reviewer"], true);
        assert_eq!(rows[0]["history"].as_array().map(Vec::len), Some(3));
        // without since: no history
        assert!(b.rows(&BTreeSet::new(), &rev, None, 104)[0]
            .get("history")
            .is_none());
    }

    #[test]
    fn a_restart_puts_back_the_states_only_and_archive_forgets() {
        let ev = |seat: &str, state: &str, at: &str| aib_store::StoredEvent {
            global_seq: 0,
            event_id: "ev_1".into(),
            aggregate_type: "seat_now".into(),
            aggregate_id: "ev_1".into(),
            sequence: 1,
            event_type: "seat.now".into(),
            schema_version: 1,
            correlation_id: None,
            occurred_at: at.into(),
            payload: json!({"seat_id": seat, "state": state}),
        };
        let now = crate::revive::unix_of("2026-12-16T12:00:00.000Z").unwrap();
        let b = Board::default();
        let seat = "seat_rooms_t5";
        let n = b.replay(
            &[
                ev(seat, "busy", "2026-12-14T12:00:00.000Z"),
                ev("seat_rooms_t9", "busy", "2026-12-14T12:00:00.000Z"),
                ev(seat, "busy", "2026-12-16T10:00:00.000Z"),
                ev(seat, "busy", "2026-12-16T10:01:00.000Z"),
                ev(seat, "decide", "2026-12-16T10:02:00.000Z"),
                ev(seat, "reply", "2026-12-16T10:03:00.000Z"),
                ev(seat, "clear", "2026-12-16T10:04:00.000Z"),
            ],
            now,
        );
        assert_eq!(n, 4);
        let got: Vec<&str> = rooms(&b, seat).iter().map(|m| m.1).collect();
        assert_eq!(got, ["think", "you", "wait", "idle"]);
        // a seat heard of only more than a day ago is not on the board
        assert!(
            b.lock().get("seat_rooms_t9").is_none(),
            "reason: old_seat_put_back"
        );
        // two states in one second put back as one move, and counted as one
        let n = b.replay(
            &[
                ev(seat, "busy", "2026-12-16T10:00:00.000Z"),
                ev(seat, "clear", "2026-12-16T10:05:00.000Z"),
                ev(seat, "busy", "2026-12-16T10:05:00.000Z"),
            ],
            now,
        );
        assert_eq!(n, 1, "reason: replay_same_second_counted");
        assert_eq!(rooms(&b, seat).len(), 1, "reason: replay_same_second_kept");
        b.forget(seat);
        assert!(b.lock().get(seat).is_none());
    }
}
