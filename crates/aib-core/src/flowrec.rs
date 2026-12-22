//! The records AI Dev Flow and AI Schedule both write and read (SPEC-ai-flow-plugin r27 17B,
//! FLOW 1.3 做法 r2): one run, one cell's outcome, a step move, a span of time, usage, and the
//! event names. One copy here so the two plugins never grow two shapes of the same thing.
//!
//! **Reading is lenient, writing is strict** (DEV-RULES R14: `/api/v1` only adds):
//! - a field this build does not know is ignored, a missing optional field reads as `None`
//!   (never as 0), and an enum value it does not know reads as `Unknown`;
//! - `Unknown` is never written back (`skip_serializing`): writing it is an error, so a value
//!   a newer build wrote is never overwritten by the word "Unknown". To keep someone else's
//!   record, keep its original text, not this type;
//! - a record with `v` above [`V`] still reads; [`newer`]-style checks let a page say
//!   "written by a newer AIB".
//!
//! These types are for records and events only. A request that comes in over the API is read
//! with its own type that refuses unknown keys (R29); never parse a request with these.
//!
//! Times are UTC RFC 3339 text written by [`utc_ms`] only: `YYYY-MM-DDTHH:MM:SS.mmmZ`, so two
//! written times compare as text. A reader does not rely on that format to order them.

use alloc::format;
use alloc::string::String;
use serde::{Deserialize, Serialize};

/// The record version this build writes.
pub const V: u32 = 1;

fn v1() -> u32 {
    1
}

/// A missing length is a span still running: empty, never 0.
fn none_ms() -> Option<u64> {
    None // the length of a span still running
}

/// Who opened a run: a task of AI Dev Flow, or a round of AI Schedule (its id is the
/// schedule's id plus the planned time, SPEC-ai-schedule r4 section 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunKind {
    Task,
    Schedule,
    #[serde(other, skip_serializing)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunRef {
    pub kind: RunKind,
    pub id: String,
}

/// The three exits of a cell (spec 10.5): done, a named result, failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutcomeKind {
    Ok,
    Named,
    Fail,
    #[serde(other, skip_serializing)]
    Unknown,
}

/// A cell's outcome: its kind, and the named result or the failure's reason when there is one.
/// A struct, not an enum with data, so an unknown kind that carries text still reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellOutcome {
    pub t: OutcomeKind,
    #[serde(default)]
    pub c: Option<String>,
}

/// One step from a cell to the next (only added, never changed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepMove {
    #[serde(default = "v1")]
    pub v: u32,
    pub run: RunRef,
    /// The cells' fixed codes, not their display names.
    pub from: String,
    pub to: String,
    pub ruleset: String,
    pub ruleset_version: u32,
    /// The ticket the move rests on, when there is one.
    #[serde(default)]
    pub ticket: Option<String>,
    pub at: String,
}

/// The four kinds of time (spec 13, 15A: waiting for resources exists from the first day).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpanKind {
    Work,
    Wait,
    Interrupted,
    WaitResource,
    #[serde(other, skip_serializing)] // a span kind a newer AIB wrote
    Unknown,
}

/// One span of time. `end`, `ms` and `result` are empty while it runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    #[serde(default = "v1")]
    pub v: u32,
    pub run: RunRef,
    pub cell: String,
    pub who: String,
    pub kind: SpanKind,
    pub start: String,
    #[serde(default)]
    pub end: Option<String>,
    #[serde(default = "none_ms")]
    pub ms: Option<u64>,
    /// Whether the length was reckoned across a restart (clock difference), not measured.
    pub estimated: bool,
    #[serde(default)]
    pub result: Option<CellOutcome>,
}

/// What one seat used in a run; a number not known stays empty, never 0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    #[serde(default = "v1")]
    pub v: u32,
    pub run: RunRef,
    pub who: String,
    #[serde(default)]
    pub input_tokens: Option<u64>,
    #[serde(default)]
    pub output_tokens: Option<u64>,
    /// Thousandths of a currency unit; which currency is decided with the usage limit (6.2.3).
    #[serde(default)]
    pub cost_milli: Option<u64>,
}

/// Who stands behind a field of a ticket (FLOW 3.1 做法 r3 §2): AIB checked it itself (AIB
/// 核過), an AI says it (AI 說的: its own words, or a record it wrote, such as the commands
/// `work_audit` heard), or AIB could not check it (沒辦法核). AIB decides each field's kind; a
/// kind an AI sends with a ticket is never read (the request's own type refuses the key).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    Checked,
    Said,
    Cannot,
    #[serde(other, skip_serializing)]
    Unknown,
}

/// Written by a newer AIB than this one (`v` above [`V`]).
pub fn newer(v: u32) -> bool {
    v > V
}

/// Event type names. AI Schedule's are reserved here and not written by AI Dev Flow.
pub mod event {
    pub const PROJECT_CREATED: &str = "dev_flow.project.created";
    pub const STEP_MOVED: &str = "dev_flow.step.moved";
    pub const TICKET_FILED: &str = "dev_flow.ticket.filed";
    pub const REVIEW_DONE: &str = "dev_flow.review.done";
    pub const ASK: &str = "dev_flow.ask";
    /// The person's 「不對」: the task goes back to its writer (FLOW 甲段其餘 §E, 6.1).
    pub const SENT_BACK: &str = "dev_flow.item.sent_back";
    /// A new version of a rulebook (FLOW 2.1): its id, version and SHA-256 only.
    pub const RULEBOOK_CHANGED: &str = "dev_flow.rulebook.changed";
    /// A project's ai_lang set (FLOW 2.1, aeb5c r2 L2): the page reads the preview again.
    pub const AI_LANG_CHANGED: &str = "dev_flow.ai_lang.changed";
    /// A rulebook named for a project or an item (FLOW 2.2): ids only.
    pub const RULEBOOK_ASSIGNED: &str = "dev_flow.rulebook.assigned";
    /// The rulebook list changed: a new one, a name, a delete or undelete (FLOW 2.2): its id.
    pub const RULEBOOK_LIST_CHANGED: &str = "dev_flow.rulebook.list_changed";
    /// A seat's 回頭看單 taken at the fifth cell, `ok` or `partial` (FLOW 3.2.3).
    pub const LOOKBACK: &str = "dev_flow.lookback";
    /// A project's draft made from its points (FLOW 4.1): ids, version and hash only.
    pub const DRAFT_MADE: &str = "dev_flow.draft.made";
    /// A project's draft confirmed and locked (FLOW 4.1): ids, version and hash only.
    pub const DRAFT_LOCKED: &str = "dev_flow.draft.locked";
    /// A point of a project's talk written, or its next rev (FLOW 4.1, 18992 r1 L1): ids and
    /// rev only.
    pub const POINT_PUT: &str = "dev_flow.point.put";
    /// A task proposed, or its words changed (FLOW 3.3.5; 18992 r1 L1): ids only.
    pub const PROPOSAL_PUT: &str = "dev_flow.proposal.put";
    /// The seat writing the small item estimated a proposal (3.3.5; 18992 r1 L1): ids only.
    pub const PROPOSAL_ESTIMATED: &str = "dev_flow.proposal.estimated";
    /// A turn held long let go by the page or a coordinator seat (FLOW 3.4.5, afb95 r1 L1):
    /// the queue, the seat let go, who, the task and the minutes held; ids and numbers only.
    pub const QUEUE_LET_GO: &str = "dev_flow.queue.let_go";
    /// A project's breakdown written as its next version (FLOW 5.1.1, 18992 r1 L2: one event a
    /// breakdown, not one an item): ids, version and counts only.
    pub const BREAKDOWN_MADE: &str = "dev_flow.breakdown.made";
    /// A round of the summary started (FLOW 5.2.1): ids, versions and the brands asked only.
    pub const SUMMARY_STARTED: &str = "dev_flow.summary.started";
    /// A brand of a round named its seat or ended (FLOW 5.2.1): ids and how it ended only,
    /// never a word of what it said (the page reads the summary when the round is done).
    pub const SUMMARY_HEARD: &str = "dev_flow.summary.heard";
    /// A round's merged summary written (FLOW 5.2.2): ids and the headline's code only.
    pub const SUMMARY_MADE: &str = "dev_flow.summary.made";
    /// A version of the team written (FLOW 5.2.4): ids and version only.
    pub const TEAM_PLANNED: &str = "dev_flow.team.planned";
    /// A question put in 等你 (FLOW 6.2.4): ids and its kind only, never its words.
    pub const WAIT_MADE: &str = "dev_flow.wait.made";
    /// A wait answered (FLOW 6.2.4): ids and the answer's code only.
    pub const WAIT_ANSWERED: &str = "dev_flow.wait.answered";
    /// A 一鍵退回 begun, its project locked (FLOW 6.2.2): ids and its number only.
    pub const ROLLBACK_STARTED: &str = "dev_flow.rollback.started";
    /// A 一鍵退回 ended (FLOW 6.2.2): ids, how it ended and the heads it made.
    pub const ROLLBACK_ENDED: &str = "dev_flow.rollback.ended";
    /// A small item merged in and accepted 24 hours ago has a cleanup list (FLOW 乙段 6.3.2):
    /// ids and counts only.
    pub const AFTERCLEAN_DUE: &str = "dev_flow.afterclean.due";
    /// An after-merge cleanup moved on: confirmed, restored, purged after seven days, a branch
    /// deleted or kept (FLOW 乙段 6.3.3): ids and result codes only, never a path.
    pub const AFTERCLEAN_CHANGED: &str = "dev_flow.afterclean.changed";
    /// A rulebook's graph has a new version (FLOW 2.3.5, 做法 §6): its graph_ref and version
    /// only; an open graph page reads it and shows 「規章已更新」.
    pub const GRAPH_VERSION_BUMPED: &str = "dev_flow.graph.version_bumped";
    /// A council (遇事不決) opened (FLOW 乙段 2.5): ids and how many were asked only, never the
    /// question.
    pub const COUNCIL_OPENED: &str = "dev_flow.council.opened";
    /// A member of a council answered, or its outside text was sent (FLOW 乙段 2.5): ids only.
    pub const COUNCIL_ANSWERED: &str = "dev_flow.council.answered";
    /// A council's summarizer concluded, or the person said 照結論走 / 退回重問 (FLOW 乙段 2.5):
    /// ids and the verdict's code only.
    pub const COUNCIL_CONCLUDED: &str = "dev_flow.council.concluded";
    /// A council stopped short: too few answers, the summary not made, or its summarizer was the
    /// author when it opened (FLOW 乙段 2.5): ids and the reason's code only.
    pub const COUNCIL_STOPPED: &str = "dev_flow.council.stopped";
    /// A custom cell (自訂格子) has a new version, its first included (FLOW 2.4.2): its id, the
    /// version and the graphs that use it (graph_refs) only; AI Schedule voids what was signed
    /// on it from this.
    pub const CUSTOM_CELL_CHANGED: &str = "dev_flow.custom_cell.changed";
    /// An AI seat proposed a custom cell, or the person took or turned one down (FLOW 2.4.1):
    /// the proposal's id and what happened only, never its words (R32).
    pub const CUSTOM_PROPOSAL: &str = "dev_flow.custom_cell.proposal";
    /// A seat's tool call refused by the flow's gate (FLOW 2.4.3): the seat, task and cell ids, the
    /// tool and the reason's code; once a minute for a seat, tool and reason (18992 r1 N1).
    pub const TOOL_REFUSED: &str = "dev_flow.tool.refused";
    /// The flow's file stopped reading, or reads again (FLOW 2.4): `unreadable` true or false only;
    /// a page reads `GET /api/v1/version` again.
    pub const FILE_STATE: &str = "dev_flow.file_state";
    /// A task's writer reported the person's own cell done, or not (FLOW 2.4.4): the item, the
    /// step and which of the two, never its words (R32).
    pub const CELL_REPORTED: &str = "dev_flow.cell.reported";
    /// The person said a tester's cell is not run on a task, or is after all (FLOW 2.4.6): the
    /// item and its project only, never why (R32).
    pub const CELL_NOT_RUN: &str = "dev_flow.cell.not_run";
    /// The person set one run of a test command aside (FLOW 2.1.5): the item and its project only,
    /// never the command nor why (R32).
    pub const RUN_ASIDE: &str = "dev_flow.run.aside";
    /// What became of the test receipt a task waits for changed (FLOW 2.4.6): the item and its
    /// project only.
    pub const RECEIPT_CHANGED: &str = "dev_flow.receipt.changed";
    /// A hand-in not taken for what AIB checks by itself (FLOW 2.1.5 §6): ids, the reason's code
    /// and how many files only, never a file's name (R32).
    pub const HAND_IN_REFUSED: &str = "dev_flow.hand_in.refused";
    /// A letter that calls a seat to a task did not go, or went after all (FLOW 2.4.5 B): the item
    /// and its project only, never the seat nor why.
    pub const CALL_CHANGED: &str = "dev_flow.call.changed";
    /// The person wrote a note on an item (記一筆, FLOW 3.3.3): ids only, never its words (R32).
    pub const NOTE_PUT: &str = "dev_flow.note.put";
    /// A note went with an answer to a seat (3.3.3): ids only.
    pub const NOTE_SENT: &str = "dev_flow.note.sent";
    /// A seat's turn that worked the project ended and is counted (FLOW 3.3.4): the project's id
    /// only; a page reads the card again.
    pub const ROUND_ENDED: &str = "dev_flow.round.ended";
    pub const RUN_STARTED: &str = "schedule.run.started";
    pub const RUN_FINISHED: &str = "schedule.run.finished";
    pub const RUN_SKIPPED: &str = "schedule.run.skipped";
    pub const RUN_WAITING: &str = "schedule.run.waiting";
    /// Every name above.
    pub const ALL: [&str; 50] = [
        PROJECT_CREATED,
        STEP_MOVED,
        TICKET_FILED,
        REVIEW_DONE,
        ASK,
        SENT_BACK,
        RULEBOOK_CHANGED,
        AI_LANG_CHANGED,
        RULEBOOK_ASSIGNED,
        RULEBOOK_LIST_CHANGED,
        LOOKBACK,
        DRAFT_MADE,
        DRAFT_LOCKED,
        POINT_PUT,
        PROPOSAL_PUT,
        PROPOSAL_ESTIMATED,
        QUEUE_LET_GO,
        BREAKDOWN_MADE,
        SUMMARY_STARTED,
        SUMMARY_HEARD,
        SUMMARY_MADE,
        TEAM_PLANNED,
        WAIT_MADE,
        WAIT_ANSWERED,
        ROLLBACK_STARTED,
        ROLLBACK_ENDED,
        AFTERCLEAN_DUE,
        AFTERCLEAN_CHANGED,
        GRAPH_VERSION_BUMPED,
        COUNCIL_OPENED,
        COUNCIL_ANSWERED,
        COUNCIL_CONCLUDED,
        COUNCIL_STOPPED,
        CUSTOM_CELL_CHANGED,
        CUSTOM_PROPOSAL,
        TOOL_REFUSED,
        FILE_STATE,
        CELL_REPORTED,
        CELL_NOT_RUN,
        RUN_ASIDE,
        RECEIPT_CHANGED,
        HAND_IN_REFUSED,
        CALL_CHANGED,
        NOTE_PUT,
        NOTE_SENT,
        ROUND_ENDED,
        RUN_STARTED,
        RUN_FINISHED,
        RUN_SKIPPED,
        RUN_WAITING,
    ];
}

/// The last millisecond [`utc_ms`] writes: 9999-12-31T23:59:59.999Z.
pub const UTC_MS_MAX: i64 = 253_402_300_799_999;

/// `unix_ms` as `YYYY-MM-DDTHH:MM:SS.mmmZ`. Before 1970 or after [`UTC_MS_MAX`] there is no
/// such text: `None` (refused, not clamped). Pure arithmetic: the caller brings the clock.
pub fn utc_ms(unix_ms: i64) -> Option<String> {
    if !(0..=UTC_MS_MAX).contains(&unix_ms) {
        return None;
    }
    let ms = unix_ms % 1000;
    let secs = unix_ms / 1000;
    let days = secs / 86_400;
    let rest = secs % 86_400;
    let (y, m, d) = civil_from_days(days);
    Some(format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{ms:03}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    ))
}

/// Days since 1970-01-01 as (year, month, day), proleptic Gregorian (H. Hinnant's
/// `civil_from_days`). Only called with `days >= 0`.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::ToString;
    use alloc::vec::Vec;

    fn task(id: &str) -> RunRef {
        RunRef {
            kind: RunKind::Task,
            id: id.to_string(),
        }
    }

    fn span() -> Span {
        Span {
            v: V,
            run: task("t-1"),
            cell: "write".to_string(),
            who: "seat-a".to_string(),
            kind: SpanKind::Work,
            start: utc_ms(1_709_210_096_789).unwrap(),
            end: None,
            ms: None,
            estimated: false,
            result: None,
        }
    }

    // 1: every record written and read back is the same
    #[test]
    fn every_record_reads_back_as_written() {
        let s = Span {
            end: Some(utc_ms(1_709_210_100_000).unwrap()),
            ms: Some(3211),
            result: Some(CellOutcome {
                t: OutcomeKind::Named,
                c: Some("needs-update".to_string()),
            }),
            ..span()
        };
        let back: Span = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
        let m = StepMove {
            v: V,
            run: task("t-1"),
            from: "claim".to_string(),
            to: "write".to_string(),
            ruleset: "builtin:general".to_string(),
            ruleset_version: 1,
            ticket: Some("k-1".to_string()),
            at: utc_ms(0).unwrap(),
        };
        let back: StepMove = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert_eq!(back, m);
        let u = Usage {
            v: V,
            run: task("t-1"),
            who: "seat-a".to_string(),
            input_tokens: Some(10),
            output_tokens: None,
            cost_milli: None,
        };
        let back: Usage = serde_json::from_str(&serde_json::to_string(&u).unwrap()).unwrap();
        assert_eq!(back, u);
    }

    // 2: the plan's own check: AI Dev Flow writes a span, AI Schedule's reader reads it
    #[test]
    fn a_span_dev_flow_writes_reads_the_same_for_schedule() {
        let text = serde_json::to_string(&span()).unwrap();
        let read: Span = serde_json::from_str(&text).unwrap();
        assert_eq!(read.run.kind, RunKind::Task);
        assert_eq!(read, span());
    }

    // 3: a field this build does not know is ignored
    #[test]
    fn an_unknown_field_is_ignored() {
        let mut v: serde_json::Value = serde_json::to_value(span()).unwrap();
        v["later_field"] = serde_json::json!({"x": 1});
        let read: Span = serde_json::from_value(v).unwrap();
        assert_eq!(read, span());
    }

    // 4: an enum value this build does not know reads as Unknown
    #[test]
    fn an_unknown_kind_reads_as_unknown() {
        let mut v: serde_json::Value = serde_json::to_value(span()).unwrap();
        v["kind"] = serde_json::json!("waiting_for_person");
        v["run"]["kind"] = serde_json::json!("webhook");
        let read: Span = serde_json::from_value(v).unwrap();
        assert_eq!(read.kind, SpanKind::Unknown);
        assert_eq!(read.run.kind, RunKind::Unknown);
    }

    // 5: a missing optional field reads as empty, not 0
    #[test]
    fn a_missing_optional_field_is_empty_not_zero() {
        let mut v: serde_json::Value = serde_json::to_value(span()).unwrap();
        let o = v.as_object_mut().unwrap();
        o.remove("end");
        o.remove("ms");
        o.remove("result");
        let read: Span = serde_json::from_value(v).unwrap();
        assert_eq!(read.end, None);
        assert_eq!(read.ms, None);
        assert_eq!(read.result, None);
    }

    // 6: event names are distinct and each belongs to one plugin
    #[test]
    fn event_names_are_distinct_and_prefixed() {
        let mut seen: Vec<&str> = Vec::new();
        for n in event::ALL {
            assert!(
                n.starts_with("dev_flow.") || n.starts_with("schedule."),
                "reason: prefix {n}"
            );
            assert!(!seen.contains(&n), "reason: twice {n}");
            seen.push(n);
        }
    }

    // 7: what was read as Unknown is never written back
    #[test]
    fn unknown_is_never_written() {
        let s = Span {
            kind: SpanKind::Unknown,
            ..span()
        };
        assert!(
            serde_json::to_string(&s).is_err(),
            "reason: unknown written"
        );
        let o = CellOutcome {
            t: OutcomeKind::Unknown,
            c: None,
        };
        assert!(
            serde_json::to_string(&o).is_err(),
            "reason: unknown written"
        );
    }

    // 8: an unknown outcome kind that carries text still reads, its text kept
    #[test]
    fn an_unknown_outcome_with_text_reads() {
        let o: CellOutcome = serde_json::from_str(r#"{"t":"retry","c":"after 5 min"}"#).unwrap();
        assert_eq!(o.t, OutcomeKind::Unknown);
        assert_eq!(o.c.as_deref(), Some("after 5 min"));
    }

    // 9: a record from a newer AIB reads, and says so
    #[test]
    fn a_newer_record_reads_and_says_so() {
        let mut v: serde_json::Value = serde_json::to_value(span()).unwrap();
        v["v"] = serde_json::json!(2);
        let read: Span = serde_json::from_value(v).unwrap();
        assert!(newer(read.v), "reason: not newer");
        assert!(!newer(span().v), "reason: own version newer");
        let mut old: serde_json::Value = serde_json::to_value(span()).unwrap();
        old.as_object_mut().unwrap().remove("v");
        let read: Span = serde_json::from_value(old).unwrap();
        assert_eq!(read.v, 1);
    }

    // 10: written times are Z with three digits of milliseconds, on known values
    #[test]
    fn utc_ms_writes_known_values() {
        for (ms, want) in [
            (0, "1970-01-01T00:00:00.000Z"),
            (1_709_210_096_789, "2024-02-29T12:34:56.789Z"),
            (951_782_400_000, "2000-02-29T00:00:00.000Z"),
            (4_107_542_400_000, "2100-03-01T00:00:00.000Z"),
            (1_704_067_199_999, "2023-12-31T23:59:59.999Z"),
            (UTC_MS_MAX, "9999-12-31T23:59:59.999Z"),
        ] {
            assert_eq!(utc_ms(ms).as_deref(), Some(want), "reason: value {ms}");
        }
    }

    // 12: a field's kind reads back as written; a kind a newer AIB wrote reads as Unknown and is
    // never written back (3.1 §2)
    #[test]
    fn a_field_kind_reads_back_and_an_unknown_one_is_not_written() {
        for (k, w) in [
            (FieldKind::Checked, "\"checked\""),
            (FieldKind::Said, "\"said\""),
            (FieldKind::Cannot, "\"cannot\""),
        ] {
            assert_eq!(serde_json::to_string(&k).unwrap(), w);
            assert_eq!(serde_json::from_str::<FieldKind>(w).unwrap(), k);
        }
        let later: FieldKind = serde_json::from_str("\"vouched\"").unwrap();
        assert_eq!(later, FieldKind::Unknown);
        assert!(
            serde_json::to_string(&later).is_err(),
            "reason: unknown written"
        );
    }

    // 11: outside 1970..=9999 there is no text: refused, not clamped
    #[test]
    fn utc_ms_refuses_out_of_range() {
        assert_eq!(utc_ms(-1), None, "reason: range below");
        assert_eq!(utc_ms(UTC_MS_MAX + 1), None, "reason: range above");
        assert_eq!(utc_ms(i64::MIN), None, "reason: range below");
    }
}
