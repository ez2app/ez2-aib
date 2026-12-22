//! How large a Claude seat's context window is, as Claude itself says it ([`crate::usage`]'s
//! percent is of this). It used to be guessed from the size (200 000 until more was used, then
//! 1 000 000), so a seat with a 1M window read 85 % at 170 000 and fell back to 20 % past 200 000.
//!
//! - Claude ends each turn with a `result` line whose `modelUsage` has every model the session
//!   ran and that model's `contextWindow` (a real 2.1.319 line is this file's test). The seat's
//!   own model's is the one read; a subagent's model is another entry.
//! - No table of models here: which one has 1M by itself, by `[1m]`, or not at all
//!   (`CLAUDE_CODE_DISABLE_1M_CONTEXT`) is Claude's to say (code.claude.com model-config,
//!   Extended context).
//! - Nobody said it yet (the first turn of a session, a Claude that leaves it out), two entries
//!   disagree, or more is used than it: the window is not known, and there is no percent.
//! - Not what this says: where Claude compacts by itself, which may be well before the window is
//!   full (its auto-compact window). A percent of the window can stay low until then.

use serde_json::Value;

/// A window outside this is not one.
const SANE: std::ops::RangeInclusive<u64> = 1_000..=100_000_000;

/// A model's name without the window it was asked for (`claude-opus-4-6[1m]`: an `init` line and
/// `modelUsage` may carry the suffix, an answer does not).
fn base(model: &str) -> &str {
    model.split('[').next().unwrap_or(model)
}

/// Do two names say one model?
pub fn same_model(a: &str, b: &str) -> bool {
    base(a) == base(b)
}

/// A subagent's own line, forwarded in the seat's stream: neither the seat's context nor its
/// model.
pub fn is_subagents(line: &Value) -> bool {
    line.get("parent_tool_use_id").is_some_and(Value::is_string)
}

/// The window a `result` line says `model` has (`None`: it does not say, or not in one voice).
pub fn said(line: &Value, model: &str) -> Option<u64> {
    if line.get("type").and_then(Value::as_str) != Some("result") {
        return None;
    }
    let mut windows = line
        .get("modelUsage")?
        .as_object()?
        .iter()
        .filter(|(name, m)| {
            let canonical = m.get("canonicalModel").and_then(Value::as_str);
            same_model(name, model) || canonical.is_some_and(|c| same_model(c, model))
        })
        .map(|(_, m)| m.get("contextWindow").and_then(Value::as_u64))
        .map(|w| w.filter(|w| SANE.contains(w)));
    let first = windows.next()??;
    windows.all(|w| w == Some(first)).then_some(first)
}

#[cfg(test)]
mod tests {
    use crate::usage::{Board, Usage};
    use serde_json::json;

    const AT: &str = "2026-11-18T02:00:00.000Z";
    /// A real `claude -p` answer (2.1.319), its ids and words replaced.
    const REAL: &str = include_str!("../tests/fixtures/claude-p-haiku-reply-ok.jsonl");

    fn row(lines: &[String]) -> Usage {
        let b = Board::default();
        for l in lines {
            b.observe("s", l.as_bytes(), AT);
        }
        b.all().remove(0)
    }

    fn assistant(model: &str, used: u64) -> String {
        json!({"type": "assistant", "parent_tool_use_id": null, "message": {"model": model,
            "usage": {"input_tokens": used}}})
        .to_string()
    }

    fn result(windows: &[(&str, u64)]) -> String {
        let m: serde_json::Map<_, _> = windows
            .iter()
            .map(|(k, w)| ((*k).to_owned(), json!({"contextWindow": w})))
            .collect();
        json!({"type": "result", "subtype": "success", "usage": {}, "modelUsage": m}).to_string()
    }

    #[test]
    fn a_real_answer_names_its_window_and_the_percent_is_of_it() {
        let r = row(&REAL.lines().map(str::to_owned).collect::<Vec<_>>());
        assert_eq!(
            (r.used, r.window, r.pct),
            (Some(18_081), Some(1_000_000), Some(1)),
            "reason: window_guessed"
        );
    }

    #[test]
    fn a_million_window_seat_is_not_near_full_at_170k() {
        let m = "claude-opus-5-5";
        let r = row(&[
            assistant(m, 1_000),
            result(&[(m, 1_000_000)]),
            assistant(m, 170_000),
        ]);
        assert_eq!(r.pct, Some(17), "reason: reads_full_too_early");
    }

    #[test]
    fn a_window_nobody_said_is_not_known() {
        let r = row(&[assistant("claude-opus-5-5", 170_000)]);
        assert_eq!(r.used, Some(170_000), "reason: reading_lost");
        assert_eq!((r.window, r.pct), (None, None), "reason: window_guessed");
    }

    #[test]
    fn another_models_window_is_not_the_seats() {
        let m = "claude-opus-5-5";
        let r = row(&[
            assistant(m, 100_000),
            result(&[("claude-haiku-4-5", 200_000), (m, 1_000_000)]),
        ]);
        assert_eq!((r.window, r.pct), (Some(1_000_000), Some(10)));
        let r = row(&[
            assistant(m, 100_000),
            result(&[("claude-haiku-4-5", 200_000)]),
        ]);
        assert_eq!((r.window, r.pct), (None, None), "reason: other_model_read");
        // one model in two windows (a seat on 1M, its subagent not): which is not said
        let r = row(&[
            assistant("claude-opus-4-6", 100_000),
            result(&[
                ("claude-opus-4-6", 200_000),
                ("claude-opus-4-6[1m]", 1_000_000),
            ]),
        ]);
        assert_eq!(r.window, None, "reason: one_of_two_picked");
    }

    #[test]
    fn a_name_with_its_window_is_the_same_model_each_turn() {
        let init = json!({"type": "system", "subtype": "init", "model": "claude-opus-4-6[1m]"});
        let r = row(&[
            init.to_string(),
            assistant("claude-opus-4-6", 1_000),
            result(&[("claude-opus-4-6[1m]", 1_000_000)]),
            init.to_string(),
            assistant("claude-opus-4-6", 300_000),
        ]);
        assert_eq!(r.pct, Some(30), "reason: window_lost_each_turn");
    }

    #[test]
    fn a_seat_on_another_model_waits_for_that_ones_window() {
        let (big, small) = ("claude-opus-5-5", "claude-haiku-4-5");
        let mut lines = vec![
            assistant(big, 150_000),
            result(&[(big, 1_000_000)]),
            assistant(small, 150_000),
        ];
        let r = row(&lines);
        assert_eq!((r.window, r.pct), (None, None), "reason: old_models_window");
        lines.push(result(&[(big, 1_000_000), (small, 200_000)]));
        assert_eq!(row(&lines).pct, Some(75));
    }

    #[test]
    fn a_subagents_line_and_an_error_shown_as_an_answer_move_nothing() {
        let m = "claude-opus-5-5";
        let sub = json!({"type": "assistant", "parent_tool_use_id": "toolu_1",
            "message": {"model": "claude-haiku-4-5", "usage": {"input_tokens": 9_000}}});
        // claude's own words for an error, not a model's
        let error = json!({"type": "assistant", "parent_tool_use_id": null,
            "message": {"model": "<synthetic>", "usage": {"input_tokens": 0}}});
        let r = row(&[
            assistant(m, 500_000),
            result(&[(m, 1_000_000)]),
            sub.to_string(),
            error.to_string(),
        ]);
        assert_eq!(
            (r.model.as_deref(), r.used, r.pct),
            (Some(m), Some(500_000), Some(50)),
            "reason: not_the_seats_line_read"
        );
    }

    #[test]
    fn a_window_smaller_than_what_is_used_was_wrong() {
        let m = "claude-opus-4-6";
        let r = row(&[
            assistant(m, 1_000),
            result(&[(m, 200_000)]),
            assistant(m, 200_001),
        ]);
        assert_eq!((r.window, r.pct), (None, None), "reason: says_full");
        let r = row(&[assistant(m, 1_000), result(&[(m, 0)])]);
        assert_eq!(r.pct, None, "reason: no_window_is_full");
    }
}
