//! A `/clear` the person typed to a claude seat, said back on the page (r46, DESIGN-conversation-
//! reset-18992-1218 r3; afb95 REVIEW-r46-gems-slash-reset Appendices 2–3; 9ad07 12-18: show only).
//!
//! claude answers a typed `/clear` with a `conversation_reset` line and goes on in a new
//! conversation of its own; aibd keeps the seat's resume id as it was (no id is read, nothing is
//! swapped), so 重開 goes back to the conversation from before the clear. The page is told that,
//! truly, with one line of aibd's own ([`NOTE`]), only when aibd itself typed the `/clear` for
//! the built-in page's person shortly before ([`CLEAR_SEEN`]).
//!
//! - **Set** ([`typed`]): by [`crate::seat_input`]'s typing, before the line is written, when the
//!   person's own text (never a user folder page's) is a clear command ([`is_clear`]); one per
//!   seat, a second overwrites it; [`forget`] when the write failed.
//! - **Used** ([`reset_heard`]): the seat's next whole top-level `conversation_reset` line with
//!   `trigger: "clear"` takes it (once); a reset with none is journaled `seen: false` and shown
//!   as nothing of aibd's.
//! - **Forged lines** ([`forged`]): a line of the seat's whose top-level `type` starts with
//!   `aibd_` is dropped before it is stored or shown, so a seat cannot print aibd's note itself;
//!   aibd's own note is added after that filter.
//! - Threat model: this keeps the page from saying what did not happen; it is not a defense
//!   line and decides nothing (no id, no file).

use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// How long after aibd typed `/clear` a reset is still that one (a duration compared, never
/// slept on: ADR 0005).
pub const CLEAR_SEEN: Duration = Duration::from_secs(60);
/// The names a clear may be typed by; the seat's own answer can only take names away
/// (afb95 R3).
pub const CLEAR_NAMES: [&str; 3] = ["clear", "reset", "new"];
/// aibd's own line after a reset it caused; the page draws its words (R6: never 已清空).
pub const NOTE: &str = r#"{"type":"aibd_note","note":"clear_seen"}"#;
/// The journal's event: `{seat_id, seen}`, no ids, no text.
pub const EVENT: &str = "seat.conversation_reset";
/// The start of a `type` only aibd's own lines carry.
const OURS: &str = "aibd_";

fn typed_at() -> &'static Mutex<HashMap<String, Instant>> {
    static M: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    M.get_or_init(Default::default)
}

/// The names `/clear` may be typed by for a seat whose own answer listed `commands`:
/// [`CLEAR_NAMES`] kept only when the seat's `clear` row names them; with no answer, `clear`
/// alone.
pub fn clear_names(commands: Option<&[Value]>) -> Vec<&'static str> {
    let Some(commands) = commands else {
        return vec![CLEAR_NAMES[0]];
    };
    let Some(row) = commands.iter().find(|c| c["name"] == CLEAR_NAMES[0]) else {
        return Vec::new();
    };
    let aliases: Vec<&str> = row["aliases"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    CLEAR_NAMES
        .iter()
        .copied()
        .filter(|n| *n == CLEAR_NAMES[0] || aliases.contains(n))
        .collect()
}

/// Whether `text` is one of `names` typed as a command (`/name`, alone or with words after a
/// space; any letter case, as [`crate::seat_skills::refused_slash`]).
pub fn is_clear(text: &str, names: &[&str]) -> bool {
    let Some(cmd) = text.trim_start().strip_prefix('/') else {
        return false;
    };
    let name = cmd.split(char::is_whitespace).next().unwrap_or("");
    names.iter().any(|n| n.eq_ignore_ascii_case(name))
}

/// aibd typed a clear to `seat` at `at`.
pub fn typed(seat: &str, at: Instant) {
    typed_at()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(seat.to_owned(), at);
}

/// The clear typed to `seat` did not go in.
pub fn forget(seat: &str) {
    typed_at()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(seat);
}

/// Whether a stdout line is claude's own `conversation_reset` of a clear (a whole line, its
/// top-level `type`, never text inside another line).
pub fn is_reset(line: &[u8], cut: bool) -> bool {
    if cut || line.first() != Some(&b'{') {
        return false;
    }
    let Ok(v) = serde_json::from_slice::<Value>(line) else {
        return false;
    };
    v["type"] == "conversation_reset" && v["trigger"] == "clear"
}

/// A reset of `seat` was heard at `now`: whether aibd typed its clear within [`CLEAR_SEEN`]
/// (the record is used up either way).
pub fn reset_heard(seat: &str, now: Instant) -> bool {
    let at = typed_at()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(seat);
    at.is_some_and(|at| now.saturating_duration_since(at) <= CLEAR_SEEN)
}

/// Whether a line of the seat's names itself one of aibd's own (`type` starting `aibd_`): a
/// whole line by its parsed top-level `type`, one that is not JSON or was cut by its start.
pub fn forged(line: &[u8]) -> bool {
    let s = String::from_utf8_lossy(line);
    let t = s.trim_start();
    if !t.starts_with('{') {
        return false;
    }
    if let Ok(v) = serde_json::from_str::<Value>(t) {
        return v["type"].as_str().is_some_and(|k| k.starts_with(OURS));
    }
    let head: String = t.chars().filter(|c| !c.is_whitespace()).take(64).collect();
    head.starts_with(&format!("{{\"type\":\"{OURS}"))
}

/// Journal one reset: `{seat_id, seen}` (no ids, no text).
pub fn journal(store: &aib_store::Store, seat: &str, seen: bool) {
    let Ok(id) = crate::sessions::new_id("ev_") else {
        return;
    };
    let ev = aib_store::NewEvent {
        event_id: id.clone(),
        aggregate_type: "seat_reset".into(),
        aggregate_id: id,
        sequence: 1,
        event_type: EVENT.into(),
        correlation_id: None,
        occurred_at: crate::sessions::now_rfc3339(),
        payload: serde_json::json!({"seat_id": seat, "seen": seen}),
    };
    if store.append(vec![ev]).is_err() {
        tracing::warn!("clear_seen: a conversation reset is not journalled");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// FACTS-claude-commands-act (claude 2.1.351, clear.jsonl): the line claude gave.
    const RESET: &str = r#"{"type":"conversation_reset","new_conversation_id":"061c7a50-688a-4679-8ee5-14b5d64318a2","trigger":"clear","session_id":"4134a9aa-1a6a-4d20-b3e8-84c24d05edb7"}"#;

    /// R3: the seat's answer can take names away, never add one; no answer, clear alone.
    #[test]
    fn the_clear_names_are_the_fixed_ones_the_seat_also_names() {
        let answer = [
            json!({"name": "clear", "aliases": ["reset", "new", "wipe"]}),
            json!({"name": "compact", "aliases": []}),
        ];
        assert_eq!(
            clear_names(Some(&answer[..])),
            ["clear", "reset", "new"],
            "reason: names_wrong"
        );
        let fewer = [json!({"name": "clear", "aliases": ["new"]})];
        assert_eq!(
            clear_names(Some(&fewer[..])),
            ["clear", "new"],
            "reason: names_wrong"
        );
        assert_eq!(clear_names(None), ["clear"], "reason: names_wrong");
        assert!(
            clear_names(Some(&[json!({"name": "compact"})][..])).is_empty(),
            "reason: names_wrong"
        );
        let names = clear_names(Some(&answer[..]));
        for t in ["/clear", "  /clear", "/CLEAR", "/reset now", "/new"] {
            assert!(is_clear(t, &names), "reason: clear_not_seen {t:?}");
        }
        for t in ["/wipe", "/clearx", "clear", "please /clear", "/", ""] {
            assert!(!is_clear(t, &names), "reason: other_text_seen {t:?}");
        }
    }

    /// A reset aibd caused is said once; one it did not, or one too late, is not; only claude's
    /// whole line counts.
    #[test]
    fn a_reset_is_said_only_after_aibds_own_clear() {
        let now = Instant::now();
        assert!(is_reset(RESET.as_bytes(), false), "reason: reset_not_read");
        assert!(!is_reset(RESET.as_bytes(), true), "reason: cut_reset_read");
        assert!(
            !is_reset(
                br#"{"type":"conversation_reset","trigger":"compact"}"#,
                false
            ),
            "reason: other_trigger_read"
        );
        assert!(
            !is_reset(
                br#"{"type":"assistant","text":"{\"type\":\"conversation_reset\",\"trigger\":\"clear\"}"}"#,
                false
            ),
            "reason: inner_text_read"
        );
        typed("s_clear_a", now);
        assert!(reset_heard("s_clear_a", now), "reason: own_clear_not_said");
        assert!(!reset_heard("s_clear_a", now), "reason: said_twice");
        assert!(!reset_heard("s_clear_b", now), "reason: not_typed_said");
        typed("s_clear_c", now);
        assert!(
            !reset_heard("s_clear_c", now + CLEAR_SEEN + Duration::from_secs(1)),
            "reason: stale_clear_said"
        );
        typed("s_clear_d", now);
        forget("s_clear_d");
        assert!(!reset_heard("s_clear_d", now), "reason: failed_clear_said");
    }

    /// Only the built-in page's person's own /clear is noted, and before the line is written
    /// (claude may answer first); a write that failed takes it back.
    #[test]
    fn the_persons_own_clear_is_noted_before_it_is_written() {
        let src = include_str!("seat_input.rs").replace("\r\n", "\n");
        let at = |needle: &str| src.find(needle);
        let noted = at(concat!(
            "    let clear = !user_page",
            " && {\n        let kept = crate::seat_skills::commands_kept(seat_id);\n"
        ));
        let typed = at(concat!(
            "        crate::clear_seen::typed",
            "(seat_id, std::time::Instant::now());\n"
        ));
        let written = at(concat!(
            "sessions.write_input_as",
            "(&sid, &line, ask.as_ref())"
        ));
        let taken_back = at(concat!(
            "    if clear && !matches!(written, Ok(Ok(_))) {\n",
            "        crate::clear_seen::forget(seat_id);"
        ));
        assert!(noted.is_some(), "reason: user_page_clear_noted");
        assert!(
            typed.is_some() && typed < written,
            "reason: clear_not_noted_first"
        );
        assert!(
            taken_back.is_some() && taken_back > written,
            "reason: failed_clear_kept"
        );
    }

    /// R4 / R5: a seat's line naming itself aibd's is told, whole or cut; others are not.
    #[test]
    fn a_seats_line_naming_itself_aibds_is_told() {
        for l in [
            NOTE,
            r#"{"type":"aibd_conversation_reset","swapped":true}"#,
            r#"  { "type" : "aibd_note", "note": "clear_seen"}"#,
            r#"{"type":"aibd_note","note":"clear_seen","x":"cut her"#,
        ] {
            assert!(forged(l.as_bytes()), "reason: forged_kept {l:?}");
        }
        for l in [
            RESET,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"aibd_note"}]}}"#,
            r#"{"type":"result","result":"{\"type\":\"aibd_note\"}"}"#,
            "aibd_note",
            "",
        ] {
            assert!(!forged(l.as_bytes()), "reason: own_line_dropped {l:?}");
        }
    }
}
