//! aibd §8 合併類似, the pure parts of slice 8b (DESIGN-merge-6770f-1123.md r1 §3, §5, §6;
//! f163c REVIEW-merge-6770f-f163c-r1 passed): the plan's sha, what an undo / a crash rollback
//! does with one step, and the owner window's words. No store and no files here.
//!
//! - **plan_sha**: the page's plan is turned into one canonical byte form (object keys
//!   sorted at every depth, compact, no float re-printing) and hashed; `merge_run` only takes
//!   a plan whose sha aibd itself computed in a recent `merge_preview`.
//! - **step rollback** (r1 L1): before a step changes anything its `before` and its planned
//!   `after` are written with state `pending`; done ⇒ `done`. Rolling back:
//!   now == before ⇒ never happened, skip; now == planned after ⇒ put `before` back;
//!   anything else ⇒ changed by someone since, leave it and list it.
//! - **owner window** (r1 L2): never cut, never "and N more": counts + the plan_sha's first
//!   12 hex; longer than the window takes ⇒ no window at all.

use serde_json::Value;
use sha2::{Digest, Sha256};

/// The most characters the owner window shows (08de5 7a measured the window at 80).
pub const WINDOW_MAX: usize = 80;

/// `v` in canonical compact JSON: object keys sorted (by their UTF-8 bytes) at every depth.
pub fn canonical(v: &Value) -> String {
    let mut out = String::new();
    write_canon(v, &mut out);
    out
}

fn write_canon(v: &Value, out: &mut String) {
    match v {
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
            out.push('{');
            for (i, k) in keys.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String((*k).clone()).to_string());
                out.push(':');
                write_canon(&m[k.as_str()], out);
            }
            out.push('}');
        }
        Value::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_canon(x, out);
            }
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}

/// The plan's sha-256, lower-case hex, over its canonical form.
pub fn plan_sha(plan: &Value) -> String {
    let d = Sha256::digest(canonical(plan).as_bytes());
    d.iter().map(|b| format!("{b:02x}")).collect()
}

/// A step's state in the journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepState {
    /// `before` and the planned `after` written, the change maybe made or not.
    Pending,
    /// The change made.
    Done,
    /// Already put back.
    Undone,
}

/// What a rollback (failure, crash or the owner's undo) does with one step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Back {
    /// Nothing to do: never happened, or already put back.
    Skip,
    /// Put `before` back.
    Restore,
    /// The value now is neither: someone changed it since. Leave it, list it.
    Changed,
}

/// The decision for one step, comparing the value now with the step's `before` and
/// planned `after` (r1 L1). A `done` step whose value is back at `before` is skipped too
/// (put back by hand: nothing to do).
pub fn back(state: StepState, now: &Value, before: &Value, after: &Value) -> Back {
    if state == StepState::Undone {
        return Back::Skip;
    }
    if now == after && now != before {
        return Back::Restore;
    }
    if now == before {
        return Back::Skip;
    }
    Back::Changed
}

/// What an undo does with a `seat_next_persona` step (the seat's switch at its next
/// meeting).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeatBack {
    /// The row is this step's: take it away and put the earlier one back.
    Restore,
    /// Nothing to do: already put back, or written `pending` and never made.
    Skip,
    /// The step was made and the row is no longer its: the seat switched at a meeting, or
    /// another switch was set since. Leave it, list it.
    Switched,
}

/// 3e53b 11-29 (on ec1d48f842): `ours` = the seat's row now is this batch's with the planned
/// persona. A step left `pending` whose row is there was made (the run ended between the
/// write and its `done` mark) and goes back like a done one; before this only `done` steps
/// were looked at, so that row stayed for good and no list named it. A `pending` step whose
/// row is not there is taken as never made.
pub fn seat_back(state: StepState, ours: bool) -> SeatBack {
    match (state, ours) {
        (StepState::Undone, _) | (StepState::Pending, false) => SeatBack::Skip,
        (StepState::Done | StepState::Pending, true) => SeatBack::Restore,
        (StepState::Done, false) => SeatBack::Switched,
    }
}

/// The kinds whose merge asks the owner (r1 §6): personas and brains; roles carry no
/// permission and do not.
pub fn needs_owner(kind: &str) -> bool {
    matches!(kind, "persona" | "brain")
}

/// The owner window's words for a merge or its undo, or `None` when they do not fit
/// [`WINDOW_MAX`] (the caller then opens no window and answers why; never cut).
/// `days` `None` = kept for good.
pub fn window_text(
    kind: &str,
    undo: bool,
    groups: usize,
    seats_next_open: usize,
    days: Option<u32>,
    sha: &str,
    net_revoked: usize,
) -> Option<String> {
    let what = match kind {
        "persona" => "人格",
        "brain" => "第二大腦",
        _ => return None,
    };
    let sha12: String = sha.chars().take(12).collect();
    if sha12.len() != 12 || !sha12.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let keep = match days {
        Some(d) => format!("封存 {d} 天"),
        None => "永久封存".to_string(),
    };
    // AP23 (ebab8 11-25 15:26, c2f0b): a merged persona's always-allow network grants are taken
    // back for good and do not pass to the kept one; the window says how many, undo included
    let net = match (net_revoked, undo) {
        (0, _) => String::new(),
        (n, false) => format!(",{n} 條一直允許失效"),
        (n, true) => format!(",撤掉的 {n} 條一直允許不恢復"),
    };
    let t = if undo {
        format!("還原{what}合併 {groups} 組,{seats_next_open} 位下次開會換回{net}。對照碼 {sha12}")
    } else {
        format!("{what}合併 {groups} 組,{seats_next_open} 位下次開會換,{keep}{net}。對照碼 {sha12}")
    };
    (t.chars().count() <= WINDOW_MAX).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 3e53b 11-29: a seat's switch written `pending` and made is put back like a done one;
    /// one never made is left alone and not listed as switched.
    #[test]
    fn a_seat_switch_left_pending_goes_back_when_its_row_is_there() {
        use SeatBack::{Restore, Skip, Switched};
        let table = [
            (StepState::Done, true, Restore),
            (StepState::Done, false, Switched),
            (StepState::Pending, true, Restore),
            (StepState::Pending, false, Skip),
            (StepState::Undone, true, Skip),
            (StepState::Undone, false, Skip),
        ];
        for (state, ours, want) in table {
            assert_eq!(
                seat_back(state, ours),
                want,
                "reason: {state:?} ours={ours}"
            );
        }
        // and the undo asks it for every seat step, whatever the step's state
        let src = include_str!("merge_acts.rs").replace("\r\n", "\n");
        assert!(
            src.contains("            \"seat_next_persona\" => {\n")
                && src.contains("match (merge_plan::seat_back(state, ours), now) {"),
            "reason: undo_does_not_ask_seat_back"
        );
        // a seat's row that cannot be read is listed as kept, never taken as "no row" (L1)
        let arm = &src[src
            .find("            \"seat_next_persona\" => {\n")
            .expect("arm")..];
        let arm = &arm[..arm
            .find("            \"role_rename\" => {")
            .expect("next arm")];
        assert!(
            !arm.contains(".ok().flatten()")
                && arm.contains("settle(false, || false, &s.target, &mut kept_changed);"),
            "reason: unread_row_taken_as_no_row"
        );
    }
    use serde_json::json;

    #[test]
    fn the_sha_does_not_depend_on_key_order_but_on_every_value() {
        let a = json!({"kind":"persona","groups":[{"keep":"aaaaa1","merge":["aaaaa2"],"days":30}]});
        let b = json!({"groups":[{"days":30,"merge":["aaaaa2"],"keep":"aaaaa1"}],"kind":"persona"});
        assert_eq!(plan_sha(&a), plan_sha(&b));
        assert_eq!(canonical(&b), canonical(&a));
        let c = json!({"kind":"persona","groups":[{"keep":"aaaaa1","merge":["aaaaa2"],"days":7}]});
        assert_ne!(plan_sha(&a), plan_sha(&c));
        // array order is meaning (step order), so it counts
        let d = json!({"kind":"persona","groups":[{"keep":"aaaaa1","merge":["aaaaa3","aaaaa2"]}]});
        let e = json!({"kind":"persona","groups":[{"keep":"aaaaa1","merge":["aaaaa2","aaaaa3"]}]});
        assert_ne!(plan_sha(&d), plan_sha(&e));
        assert_eq!(plan_sha(&a).len(), 64);
    }

    #[test]
    fn canonical_escapes_keys_and_strings() {
        let v = json!({"b\"":"x\ny","a":[1,null,true]});
        assert_eq!(canonical(&v), r#"{"a":[1,null,true],"b\"":"x\ny"}"#);
    }

    #[test]
    fn mg9_a_pending_step_rolls_back_by_what_the_value_is_now() {
        let (b, a) = (json!("p_old"), json!("p_new"));
        // stopped before the change: nothing to do
        assert_eq!(back(StepState::Pending, &b, &b, &a), Back::Skip);
        // stopped after the change, before `done` was written: put back
        assert_eq!(back(StepState::Pending, &a, &b, &a), Back::Restore);
        // someone else changed it: leave and list
        assert_eq!(
            back(StepState::Pending, &json!("p_x"), &b, &a),
            Back::Changed
        );
    }

    #[test]
    fn mg12_a_done_step_changed_since_is_left_alone() {
        let (b, a) = (json!({"sha":"1"}), json!({"sha":"2"}));
        assert_eq!(back(StepState::Done, &a, &b, &a), Back::Restore);
        assert_eq!(
            back(StepState::Done, &json!({"sha":"3"}), &b, &a),
            Back::Changed
        );
        assert_eq!(back(StepState::Done, &b, &b, &a), Back::Skip);
        assert_eq!(back(StepState::Undone, &a, &b, &a), Back::Skip);
    }

    #[test]
    fn a_step_that_changes_nothing_is_skipped() {
        let v = json!(null);
        assert_eq!(back(StepState::Done, &v, &v, &v), Back::Skip);
    }

    #[test]
    fn only_personas_and_brains_ask_the_owner() {
        assert!(needs_owner("persona"));
        assert!(needs_owner("brain"));
        assert!(!needs_owner("role"));
        assert!(!needs_owner(""));
    }

    #[test]
    fn the_window_says_how_many_always_allow_grants_end_and_that_undo_does_not_bring_them_back() {
        let sha = "0123456789abcdef".repeat(4);
        let run = window_text("persona", false, 1, 1, Some(30), &sha, 2).unwrap();
        assert!(run.contains("2 條一直允許失效"), "{run}");
        let undo = window_text("persona", true, 1, 1, Some(30), &sha, 2).unwrap();
        assert!(undo.contains("撤掉的 2 條一直允許不恢復"), "{undo}");
        // the longest real shape still fits: no cut window
        let long = window_text("persona", false, 999, 999, Some(9_999), &sha, 999_999).unwrap();
        assert!(long.chars().count() <= WINDOW_MAX, "{long}");
        // none ⇒ the words stay as they were
        let none = window_text("persona", false, 1, 1, Some(30), &sha, 0).unwrap();
        assert!(!none.contains("一直允許"), "{none}");
    }

    #[test]
    fn the_window_has_counts_and_the_sha12_and_is_never_cut() {
        let sha = "0123456789abcdef".repeat(4);
        let t = window_text("persona", false, 3, 2, Some(30), &sha, 0).unwrap();
        assert!(
            t.contains("3 組") && t.contains("2 位") && t.contains("30 天"),
            "{t}"
        );
        assert!(t.ends_with("0123456789ab"), "{t}");
        assert!(t.chars().count() <= WINDOW_MAX);
        let t = window_text("brain", true, 1, 0, None, &sha, 0).unwrap();
        assert!(t.starts_with("還原第二大腦合併"), "{t}");
        assert!(window_text("persona", false, 1, 0, None, &sha, 0)
            .unwrap()
            .contains("永久"));
        // roles never open a window; a bad sha never makes one
        assert_eq!(window_text("role", false, 1, 0, Some(30), &sha, 0), None);
        assert_eq!(
            window_text("persona", false, 1, 0, Some(30), "xyz", 0),
            None
        );
        // too long ⇒ no window, not a cut one
        let huge = window_text(
            "persona",
            false,
            usize::MAX,
            usize::MAX,
            Some(u32::MAX),
            &sha,
            usize::MAX,
        );
        assert_eq!(huge, None);
    }
}
