//! AI Dev Flow's three tickets and what AIB checks on them itself (FLOW 3.1 做法 r3 §2, §3;
//! 18992 r1 / r2, aeb5c r1 / r2).
//!
//! **The forms** (§2): a claim (領取單), a done (完成單) and a review (重審單) are JSON in the
//! ticket's `body`, each read with its own type that refuses a key it does not take (R29). So a
//! field's kind is never the AI's to say: a `kind`, `checked` or any other key the form does not
//! have is 400 `unknown_field` (§7 test 9). Every text the AI fills is AI 說的; a field left blank,
//! and a done or a review without a line for each line of the item's 怎麼試 (by its number, 5.1.4),
//! is refused and nothing is filed (§7 tests 1, 2: 交不出).
//!
//! **What AIB fills in itself** (§3), each field with its kind ([`FieldKind`]):
//! - heads, always full length: kept under the ticket's own ref in the author's repository
//!   ([`crate::seat_worktree::keep_head`]: the seat's `.git` read as files, git only in the
//!   author's repository after `repo_safe`, never in the seat's folder, R24 / R34). A review reads
//!   the head now the same way, as files only.
//! - the files a done brings ([`crate::seat_worktree::names_between`], the count 合回 makes, with
//!   `^HEAD`); those not in the claim's 會改的檔 are 範圍外 (flagged red, never refused: the
//!   reviewer must look, R26 both ways); test files touched; what was not committed is not
//!   counted (合回 does not bring it either). Counted from the task's first claim (7.1.2 6.1),
//!   and beside it `before_claim`: what the seat committed before that claim and 合回 would bring
//!   too (`<first claim> ^HEAD` in the author's repository), marked red like 範圍外, never refused.
//! - the test commands `work_audit` heard between the claim and the done (`seat.command_ran`):
//!   AI 說的, the commands' own text shown (18992 L2), never AIB 核過; none is 沒有測試紀錄, and
//!   a review that passes such a done is refused (不能算過).
//! - whatever AIB could not read (the author's repository not plain, the copy's head not
//!   readable, git not starting) is 沒辦法核, and the ticket is not filed (R25).
//!
//! The I/O is behind [`Inspect`] (git, the main database's records), so the rules are tested
//! with a stand-in (R27); the git itself is tested in `seat_worktree`.

use crate::dev_flow_brings::{Brings, Early, Reviewed};
use crate::dev_flow_folder::Not;
use crate::dev_flow_new_python::Refused;
use crate::seat_worktree::{CannotCheck, FlowHead};
use crate::work_audit::CUT;
use aib_core::flowrec::FieldKind;
use aib_core::graph::rule_number as rule_ok;
use aib_core::runs::{self, Kind};
use aib_store::flow::{FlowDb, TicketKind};
use aib_store::Store;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::path::PathBuf;
use std::sync::Arc;

/// The longest text of one field, in characters.
pub const TEXT_MAX: usize = 4000;
/// The most entries of a list (files, rules, lines).
pub const LIST_MAX: usize = 200;
/// A review's verdicts as the form says them.
pub const PASS: &str = "pass";
pub const FAIL: &str = "fail";
/// How many `seat.command_ran` records are read back at most for one done.
pub const COMMANDS_READ: u32 = 5000;

/// 領取單, as the AI fills it: the task, its own words, how it will try it, the files it will
/// change and the rules (R numbers) it touches.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClaimForm {
    pub task: String,
    pub words: String,
    pub how_to_test: String,
    pub files: Vec<String>,
    pub rules: Vec<String>,
}

/// One line of 怎麼試 (its number in the item) and what the AI saw trying it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LineSaw {
    pub n: i64,
    pub saw: String,
}

/// 完成單: only three boxes (what it did, line by line what it saw, what it did not try) and the
/// last three lines (R21).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DoneForm {
    pub did: String,
    pub lines: Vec<LineSaw>,
    pub not_tried: String,
    pub ran: String,
    pub read_only: String,
    pub platforms: String,
    /// FLOW 6.3 §1: what the AI says it left in its copy (AI 說的), checked when filed.
    #[serde(default)]
    pub extra_left: Vec<crate::dev_flow_afterclean::Extra>,
}

/// One line of 怎麼試 as a reviewer found it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LineVerdict {
    pub n: i64,
    pub ok: bool,
    pub saw: String,
}

/// 重審單: pass or fail, line by line, the rules checked (「Rnn 核過」) and the last three lines.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewForm {
    pub verdict: String,
    pub lines: Vec<LineVerdict>,
    pub rules: Vec<String>,
    /// 2.1.5 §3: the rules there is nothing to check yet (a plan has no code); none of `rules`.
    #[serde(default)]
    pub rules_not_yet: Vec<String>,
    pub ran: String,
    pub read_only: String,
    pub platforms: String,
}

/// A ticket's form, read and checked.
#[derive(Debug, Clone)]
pub enum Form {
    Claim(ClaimForm),
    Done(DoneForm),
    Review(ReviewForm),
}

/// Why a form is not taken: the code the act answers (400) and what it names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormRefused {
    /// A key the form does not take (a kind among them): `unknown_field`.
    UnknownKey,
    /// Not the form's shape: `ticket_form`.
    Shape,
    /// This field is blank or too long: `ticket_blank`.
    Blank(&'static str),
    /// These lines of 怎麼試 have no line in the ticket: `lines_short`.
    LinesShort(Vec<i64>),
    /// A line names a number not in force in the item, or one twice: `line_unknown`.
    LineUnknown(i64),
    /// The claim names another task: `ticket_task`.
    Task,
    /// A rule that is not `R` and a number: `ticket_rules`.
    Rule,
    /// A file that is not a relative path in the repository: `ticket_files`.
    File,
    /// A verdict that is not pass or fail, a pass with a line not ok, a fail with none: `verdict`.
    Verdict,
}

impl FormRefused {
    pub fn code(&self) -> &'static str {
        match self {
            FormRefused::UnknownKey => "unknown_field",
            FormRefused::Shape => "ticket_form",
            FormRefused::Blank(_) => "ticket_blank",
            FormRefused::LinesShort(_) => "lines_short",
            FormRefused::LineUnknown(_) => "line_unknown",
            FormRefused::Task => "ticket_task",
            FormRefused::Rule => "ticket_rules",
            FormRefused::File => "ticket_files",
            FormRefused::Verdict => "verdict",
        }
    }

    /// The answer's body: code, message and what it names (codes and numbers only, R22).
    pub fn json(&self) -> Value {
        let mut v = json!({ "code": self.code(), "message": self.message() });
        match self {
            FormRefused::Blank(f) => v["field"] = json!(f),
            FormRefused::LinesShort(ns) => v["missing"] = json!(ns),
            FormRefused::LineUnknown(n) => v["line"] = json!(n),
            FormRefused::UnknownKey
            | FormRefused::Shape
            | FormRefused::Task
            | FormRefused::Rule
            | FormRefused::File
            | FormRefused::Verdict => {}
        }
        v
    }

    fn message(&self) -> &'static str {
        match self {
            FormRefused::UnknownKey => {
                "a key the ticket's form does not take; a field's kind is AIB's, never sent"
            }
            FormRefused::Shape => {
                "the body is the ticket's form as JSON (crates/aibd/docs/dev-flow-api.md)"
            }
            FormRefused::Blank(_) => "a field of the ticket is blank or longer than 4000",
            FormRefused::LinesShort(_) => "every line of how_to_test needs its own line",
            FormRefused::LineUnknown(_) => "a line names a number not in force, or one twice",
            FormRefused::Task => "a claim names the task it is filed on",
            FormRefused::Rule => {
                "a rule is R and its number, in one list only; task_read's rules has them"
            }
            FormRefused::File => "a file is a path relative to the repository",
            FormRefused::Verdict => "verdict is pass (every line ok) or fail (a line not ok)",
        }
    }
}

/// A text the AI fills: not blank, at most [`TEXT_MAX`] characters, no NUL.
fn text_ok(s: &str) -> bool {
    !s.trim().is_empty() && s.chars().count() <= TEXT_MAX && !s.contains('\0')
}

/// A character the reader does not see but an AI reading the ticket does (afb95 REVIEW 81e770d4f
/// L1): the set of `site_card_read::steers`, the newline and the tab kept. C0 but `\t` `\n`, DEL,
/// C1; the bidirectional controls; zero widths and the BOM; the soft hyphen, U+061C, U+180E, line
/// and paragraph separators, variation selectors and the tag characters.
pub(crate) fn unseen(c: char) -> bool {
    matches!(
        c,
        '\u{0}'..='\u{8}'
            | '\u{b}'..='\u{1f}'
            | '\u{7f}'..='\u{9f}'
            | '\u{ad}'
            | '\u{61c}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{2029}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'
            | '\u{2066}'..='\u{2069}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
            | '\u{e0000}'..='\u{e007f}'
            | '\u{e0100}'..='\u{e01ef}'
    )
}

/// [`unseen`] but for the two an emoji is written with (U+FE0F, U+200D): for a text the person
/// wrote or pasted, and what is shown to them beside it (afb95 REVIEW cb8179402 L1).
pub(crate) fn hidden(c: char) -> bool {
    unseen(c) && !matches!(c, '\u{fe0f}' | '\u{200d}')
}

/// A text the AI wrote with a character nobody sees: not the form (`ticket_form`).
fn seen_only(s: &str) -> Result<(), FormRefused> {
    if s.chars().any(unseen) {
        return Err(FormRefused::Shape);
    }
    Ok(())
}

fn need(field: &'static str, s: &str) -> Result<(), FormRefused> {
    seen_only(s)?;
    if text_ok(s) {
        Ok(())
    } else {
        Err(FormRefused::Blank(field))
    }
}

/// A path in the repository as git prints it: relative, `/`-separated, no `..`, no NUL; `./`
/// in front is taken off. A folder ends with `/`.
pub fn file_of(p: &str) -> Option<String> {
    let p = p.trim();
    let p = p.strip_prefix("./").unwrap_or(p);
    let bad = p.is_empty()
        || p.starts_with('/')
        || p.starts_with('-')
        || p.contains('\\')
        || p.chars().any(unseen)
        || p.split('/').any(|part| part == "..")
        || p.chars().count() > TEXT_MAX;
    (!bad).then(|| p.to_owned())
}

fn list_ok(field: &'static str, l: &[String]) -> Result<(), FormRefused> {
    if l.is_empty() || l.len() > LIST_MAX {
        return Err(FormRefused::Blank(field));
    }
    Ok(())
}

/// Every number of `tests` (the item's 怎麼試 in force) named once by `ns`, and nothing else.
fn lines_cover(ns: &[i64], tests: &[i64]) -> Result<(), FormRefused> {
    if ns.len() > LIST_MAX {
        return Err(FormRefused::Blank("lines"));
    }
    let mut seen: Vec<i64> = Vec::new();
    for n in ns {
        if !tests.contains(n) || seen.contains(n) {
            return Err(FormRefused::LineUnknown(*n));
        }
        seen.push(*n);
    }
    let missing: Vec<i64> = tests
        .iter()
        .copied()
        .filter(|t| !seen.contains(t))
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(FormRefused::LinesShort(missing))
    }
}

fn last_three(ran: &str, read_only: &str, platforms: &str) -> Result<(), FormRefused> {
    need("ran", ran)?;
    need("read_only", read_only)?;
    need("platforms", platforms)
}

fn from_json<T: serde::de::DeserializeOwned>(body: &str) -> Result<T, FormRefused> {
    serde_json::from_str(body).map_err(|e| {
        if e.to_string().starts_with("unknown field") {
            FormRefused::UnknownKey
        } else {
            FormRefused::Shape
        }
    })
}

/// The ticket `body` of `kind` on the task `item` read as its form and checked (§2; a verdict is
/// not a form). `tests` are the numbers of the item's 怎麼試 in force.
pub fn read_form(
    kind: TicketKind,
    body: &str,
    item: &str,
    tests: &[i64],
) -> Result<Form, FormRefused> {
    match kind {
        TicketKind::Claim => {
            let f: ClaimForm = from_json(body)?;
            need("task", &f.task)?;
            if f.task.trim() != item {
                return Err(FormRefused::Task);
            }
            need("words", &f.words)?;
            need("how_to_test", &f.how_to_test)?;
            list_ok("files", &f.files)?;
            if f.files.iter().any(|p| file_of(p).is_none()) {
                return Err(FormRefused::File);
            }
            list_ok("rules", &f.rules)?;
            if !f.rules.iter().all(|r| rule_ok(r.trim())) {
                return Err(FormRefused::Rule);
            }
            Ok(Form::Claim(f))
        }
        TicketKind::Done => {
            let f: DoneForm = from_json(body)?;
            need("did", &f.did)?;
            need("not_tried", &f.not_tried)?;
            let ns: Vec<i64> = f.lines.iter().map(|l| l.n).collect();
            lines_cover(&ns, tests)?;
            for l in &f.lines {
                seen_only(&l.saw)?;
            }
            if f.lines.iter().any(|l| !text_ok(&l.saw)) {
                return Err(FormRefused::Blank("lines"));
            }
            last_three(&f.ran, &f.read_only, &f.platforms)?;
            Ok(Form::Done(f))
        }
        TicketKind::Review => {
            let f: ReviewForm = from_json(body)?;
            let ns: Vec<i64> = f.lines.iter().map(|l| l.n).collect();
            lines_cover(&ns, tests)?;
            for l in &f.lines {
                seen_only(&l.saw)?;
            }
            if f.lines.iter().any(|l| !text_ok(&l.saw)) {
                return Err(FormRefused::Blank("lines"));
            }
            let not_ok = f.lines.iter().filter(|l| !l.ok).count();
            let verdict_ok = match f.verdict.as_str() {
                PASS => not_ok == 0,
                FAIL => not_ok > 0,
                _ => false,
            };
            if !verdict_ok {
                return Err(FormRefused::Verdict);
            }
            list_ok("rules", &f.rules)?;
            if !f.rules.iter().all(|r| rule_ok(r.trim())) {
                return Err(FormRefused::Rule);
            }
            let both = |r: &String| f.rules.iter().any(|x| x.trim() == r.trim());
            let later = &f.rules_not_yet;
            if later.len() > LIST_MAX || later.iter().any(|r| !rule_ok(r.trim()) || both(r)) {
                return Err(FormRefused::Rule);
            }
            last_three(&f.ran, &f.read_only, &f.platforms)?;
            Ok(Form::Review(f))
        }
        TicketKind::Verdict => Err(FormRefused::Shape),
    }
}

/// The rules the claim `body` names; none: it does not read back.
pub fn rules_of_claim(body: &str) -> Option<Vec<String>> {
    serde_json::from_str::<ClaimForm>(body)
        .ok()
        .map(|f| f.rules)
}

/// The rules of a page (2.1.5 §3): real web page and four languages, words, one entrance.
pub const PAGE_RULES: [&str; 3] = ["R19", "R22", "R23"];

/// A done's checks list a file of the web page among what 合回 would bring, committed before the
/// claim or after (afb95 r2 L3); none: a list is not there or does not read back.
pub fn touches_pages(checks: &str) -> Option<bool> {
    let v: Value = serde_json::from_str(checks).ok()?;
    let mut any = false;
    for k in ["files", "before_claim"] {
        for name in v[k]["value"].as_array()? {
            any |= name.as_str()?.starts_with("apps/web/");
        }
    }
    Some(any)
}

/// The rules of `need` that none of `said` is: by their numbers, never by how many there are.
pub fn rules_missing(need: &[&str], said: &[&[String]]) -> Vec<String> {
    let has = |r: &str| said.iter().any(|l| l.iter().any(|x| x.trim() == r));
    let mut out: Vec<String> = Vec::new();
    for r in need.iter().map(|r| r.trim()) {
        if !has(r) && !out.iter().any(|o| o == r) {
            out.push(r.to_owned());
        }
    }
    out
}

/// The lines a failing review names (its 退回), by number.
pub fn failed_lines(f: &ReviewForm) -> Vec<i64> {
    f.lines.iter().filter(|l| !l.ok).map(|l| l.n).collect()
}

/// A review's failed lines read back from a filed body (none when it does not read as a form).
pub fn failed_of(body: &str) -> Vec<i64> {
    serde_json::from_str::<ReviewForm>(body)
        .map(|f| failed_lines(&f))
        .unwrap_or_default()
}

/// A claim's 會改的檔 read back from a filed body (none when it does not read as a form).
pub fn files_of_claim(body: &str) -> Vec<String> {
    serde_json::from_str::<ClaimForm>(body)
        .map(|f| f.files.iter().filter_map(|p| file_of(p)).collect())
        .unwrap_or_default()
}

// ---- AIB's own fields ----

/// One field AIB filled in: its kind (AIB decides), its value, and why it could not check it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Field {
    pub kind: FieldKind,
    pub value: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

pub fn checked(value: Value) -> Field {
    Field {
        kind: FieldKind::Checked,
        value,
        why: None,
    }
}

pub fn said(value: Value) -> Field {
    Field {
        kind: FieldKind::Said,
        value,
        why: None,
    }
}

/// 沒辦法核: the reason as a code (R22: the page has the words; key names, never values).
pub fn cannot(why: &CannotCheck) -> Field {
    Field {
        kind: FieldKind::Cannot,
        value: Value::Null,
        why: Some(cannot_code(why).to_owned()),
    }
}

/// [`CannotCheck`] as the code a ticket and an answer carry.
pub fn cannot_code(why: &CannotCheck) -> &'static str {
    match why {
        CannotCheck::NoBase => "no_copy",
        CannotCheck::RepoUnsafe(_) => "repo_unsafe",
        CannotCheck::HeadUnreadable => "head_unreadable",
        CannotCheck::BadName => "bad_name",
        CannotCheck::Git(_) => "git_failed",
        CannotCheck::TooBig => "too_big",
        CannotCheck::LongLine => "line_too_long",
        CannotCheck::RecordUnreadable => "record_unreadable",
        CannotCheck::RunsKey => "runs_key_missing",
        CannotCheck::ManyCommands => "too_many_commands",
    }
}

/// What the AI is told where its commands could not be read, so that it does not run the tests
/// again and again (afb95 on 26759c2bf L3).
pub fn commands_unread_says(why: &str) -> &'static str {
    match why {
        "runs_key_missing" => {
            "the file runs-key in AIB's data folder cannot be read, so AIB can tell no test run. \
             Running the tests again does not help: stop and tell the person, who looks in AIB's \
             log for it and starts AIB again"
        }
        "too_many_commands" => {
            "you ran more than 5000 commands since this began, more than AIB reads back. Running \
             the tests again does not help: stop and tell the person"
        }
        _ => {
            "the commands you ran could not be read. Try once more; if it stays so, stop and tell \
             the person"
        }
    }
}

/// AIB's fields of one ticket, by name, in the order filled.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fields(pub Vec<(&'static str, Field)>);

impl Fields {
    pub fn put(&mut self, name: &'static str, f: Field) {
        self.0.push((name, f));
    }

    /// The fields AIB could not check, with why: any one and the ticket is not filed (R25).
    pub fn cannot(&self) -> Vec<(&'static str, String)> {
        self.0
            .iter()
            .filter(|(_, f)| f.kind == FieldKind::Cannot)
            .map(|(n, f)| (*n, f.why.clone().unwrap_or_default()))
            .collect()
    }

    /// As `ticket_checks.checks` keeps them.
    pub fn text(&self) -> String {
        let mut m = Map::new();
        for (n, f) in &self.0 {
            m.insert(
                (*n).to_owned(),
                serde_json::to_value(f).unwrap_or(Value::Null),
            );
        }
        Value::Object(m).to_string()
    }
}

/// A test file (§3, 規格 11): under a `tests/` or `knives/` folder, named `*_test.rs` /
/// `*_tests.rs`, or a script test (`*.test.*`). A Rust file with `mod tests` inside is one too
/// ([`Inspect::has_mod_tests`], read from the author's repository).
pub fn test_path(p: &str) -> bool {
    let lower = p.to_ascii_lowercase();
    let parts: Vec<&str> = lower.split('/').collect();
    let in_dir = parts[..parts.len().saturating_sub(1)]
        .iter()
        .any(|d| *d == "tests" || *d == "knives");
    let name = parts.last().copied().unwrap_or("");
    in_dir || name.ends_with("_test.rs") || name.ends_with("_tests.rs") || name.contains(".test.")
}

/// One command `work_audit` heard the seat run (`seat.command_ran`): its text as recorded, what
/// it is (read before it was masked, [`aib_core::runs`]), and whether the tool's own exit code
/// was not 0 (`failed`, work_audit's; none: not recorded).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ran {
    pub command: String,
    /// Tests or knives; none: neither.
    pub kind: Option<Kind>,
    /// Its exit code is the run's own (7.1.2 6.2: not behind a pipe, a list, `!`, `$(…)`).
    pub clear: bool,
    /// Which command it is (work_audit's `same`); none: its text says.
    pub same: Option<String>,
    pub failed: Option<bool>,
    /// This is the record of its start (afb95 on 36c1f4131 L1).
    pub running: bool,
    /// It ran, and its result was not heard: why (work_audit's `unheard`).
    pub unheard: Option<String>,
    /// It ran no test at all (afb95 r3 L1).
    pub none_ran: bool,
    /// Which run it is (2.1.5, the person sets one aside): when it began and which command it is,
    /// the same in the record of its beginning, of its end and in what is going on now; none: one
    /// of the two is not known, so it cannot be set aside.
    pub run: Option<String>,
}

impl Ran {
    /// A POSIX shell's `command`, ended.
    pub fn new(command: &str, failed: bool) -> Ran {
        let run = runs::read(command, false);
        Ran {
            command: command.to_owned(),
            kind: run.as_ref().map(|r| r.kind),
            clear: run.is_some_and(|r| r.clear),
            same: None,
            failed: Some(failed),
            running: false,
            unheard: None,
            none_ran: false,
            run: None,
        }
    }

    /// As work_audit's record `p` says it; `ours`: was its `same` made with the key aibd has
    /// now? One made with another, or kept before records said what a command is, may be a run
    /// of tests and cannot be told (R25).
    fn of_record(p: &Value, ours: impl Fn(&str) -> bool) -> Option<Ran> {
        let command = p["command"].as_str()?;
        let word = |k: &str| p[k].as_str().map(str::to_owned);
        let same = word("same").filter(|s| ours(s));
        let kind = match p.get("kind") {
            Some(k) => k.as_str().and_then(Kind::of_word),
            None => runs::read(command, false).map(|r| r.kind),
        };
        let began = p["started_at"].as_str();
        let run = began.zip(same.as_ref()).map(|(b, s)| format!("{b}/{s}"));
        Some(Ran {
            command: command.to_owned(),
            kind,
            clear: p["clear"] == true && same.is_some(),
            same,
            failed: p["failed"].as_bool(),
            running: p["background"] == crate::work_audit::STARTED,
            unheard: word("unheard"),
            none_ran: p["none_ran"] == true,
            run,
        })
    }
}

/// What a test command's run says (7.1.2 6.2): green, red, or 看不出紅綠.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunSeen {
    Green,
    Red,
    /// The exit code may be another program's (a pipe, a list, a second line), or none.
    Unclear,
    /// In the background, its end not heard: there is no result yet.
    Running,
    /// It ran, and AIB did not hear its result (the line was cut, it was stopped, no exit code,
    /// the seat's session ended): it may have been red (afb95 r3 M1, 18992 r3 L1).
    Unheard,
    /// It ended with 0 and ran no test at all: no green, and nothing stands in its way.
    NoneRan,
}

impl RunSeen {
    pub fn as_str(self) -> &'static str {
        match self {
            RunSeen::Green => "green",
            RunSeen::Red => "red",
            RunSeen::Unclear => "unclear",
            RunSeen::Running => "running",
            RunSeen::Unheard => "unheard",
            RunSeen::NoneRan => "none_ran",
        }
    }

    fn of_word(w: &str) -> RunSeen {
        match w {
            "green" => RunSeen::Green,
            "red" => RunSeen::Red,
            "running" => RunSeen::Running,
            "unheard" => RunSeen::Unheard,
            "none_ran" => RunSeen::NoneRan,
            _ => RunSeen::Unclear,
        }
    }
}

/// A test command of a done and what its run says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestRun {
    pub command: String,
    pub seen: RunSeen,
    /// Which command it is; none: its text says.
    pub same: Option<String>,
    /// Why its result was not heard.
    pub why: Option<String>,
    /// [`Ran::run`].
    pub run: Option<String>,
}

impl TestRun {
    fn of(r: &Ran) -> TestRun {
        TestRun {
            command: r.command.clone(),
            seen: seen_of(r),
            same: r.same.clone(),
            why: r.unheard.clone(),
            run: r.run.clone(),
        }
    }

    fn json(&self) -> Value {
        let mut v = json!({ "command": self.command, "result": self.seen.as_str() });
        let words = [("same", &self.same), ("why", &self.why), ("run", &self.run)];
        for (k, said) in words {
            if let Some(said) = said {
                v[k] = json!(said);
            }
        }
        v
    }

    /// The same command, run again.
    fn again(&self, other: &TestRun) -> bool {
        match (&self.same, &other.same) {
            (Some(a), Some(b)) => a == b,
            _ => self.command == other.command,
        }
    }
}

/// What one heard run of a test command says: its exit code (the tool's, never the AI's word,
/// 18992 N2) when it is the run's own, else 看不出紅綠.
pub fn seen_of(r: &Ran) -> RunSeen {
    if r.running {
        return RunSeen::Running;
    }
    // before whether it was heard: heard, it would be no more told (18992 on 26759c2bf L1)
    if !r.clear {
        return RunSeen::Unclear;
    }
    if r.unheard.is_some() {
        return RunSeen::Unheard;
    }
    match r.failed {
        Some(true) => RunSeen::Red,
        Some(false) if r.none_ran => RunSeen::NoneRan,
        Some(false) => RunSeen::Green,
        None => RunSeen::Unclear,
    }
}

/// Why a done's test record does not let a review pass (7.1.2 6.2): the commands whose last run
/// is red, those that cannot be told, those that have not ended, and those whose result was not
/// heard; none green.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunsShort {
    pub red: Vec<String>,
    pub unclear: Vec<String>,
    pub running: Vec<String>,
    pub unheard: Vec<String>,
    /// Of those not heard, the ones that printed more than aibd reads: the same again is not
    /// heard either, so it is run into a file (18992 on dd2055918 M1).
    pub too_long: Vec<String>,
}

/// 7.1.2 6.2 (both reviews' choice): a pass needs every test command that can be told to be
/// green on its last run, and at least one such green. 「同一條」 is the whole text the same but
/// for where its output goes (18992 N2, and on dd2055918 M1). Red first and green after on the same
/// command passes. One still running has no result to pass on, whatever the others say; run again
/// in the foreground it has one (afb95 on 36c1f4131 L1); so with one whose result was not heard.
/// `None`: it may pass.
pub fn runs_short(runs: &[TestRun]) -> Option<RunsShort> {
    short_but(runs, &[])
}

/// The last run of each command, newest last.
pub fn last_runs(runs: &[TestRun]) -> Vec<&TestRun> {
    let mut last: Vec<&TestRun> = Vec::new();
    for r in runs {
        last.retain(|l| !l.again(r));
        last.push(r);
    }
    last
}

/// Whether the person may set `r` aside: one that ended red, or whose result was not heard.
pub fn may_put_aside(r: &TestRun) -> bool {
    matches!(r.seen, RunSeen::Red | RunSeen::Unheard)
}

/// `r` is one of those the person set aside (`asides`, as [`Ran::run`] names them).
pub fn is_aside(r: &TestRun, asides: &[String]) -> bool {
    may_put_aside(r) && r.run.as_ref().is_some_and(|run| asides.contains(run))
}

/// [`runs_short`], the runs the person set aside left out (2.1.5 這一條不算). The last run of each
/// command is found first: with the one set aside taken out before, a green one before it would be
/// the last.
pub fn short_but(runs: &[TestRun], asides: &[String]) -> Option<RunsShort> {
    let mut last = last_runs(runs);
    last.retain(|r| !is_aside(r, asides));
    let of = |k: RunSeen| -> Vec<String> {
        last.iter()
            .filter(|r| r.seen == k)
            .map(|r| r.command.clone())
            .collect()
    };
    let (green, red) = (of(RunSeen::Green), of(RunSeen::Red));
    let (unclear, running) = (of(RunSeen::Unclear), of(RunSeen::Running));
    let unheard = of(RunSeen::Unheard);
    let no_result = !running.is_empty() || !unheard.is_empty();
    if red.is_empty() && !no_result && !green.is_empty() {
        return None;
    }
    let long = |r: &&&TestRun| r.seen == RunSeen::Unheard && r.why.as_deref() == Some(CUT);
    let too_long = last.iter().filter(long).map(|r| r.command.clone());
    Some(RunsShort {
        red,
        unclear,
        running,
        unheard,
        too_long: too_long.collect(),
    })
}

/// What AIB heard short of an `ok` of a cell whose tests it is to hear (FLOW 2.1.5 §3), by its
/// code: `tests_red`, `tests_running`, `tests_unheard`, `tests_not_heard`, or `knives_not_heard`
/// where a knife script is asked for too. Judged as a done's record is ([`runs_short`]): of `ran`,
/// the runs begun in the cell, every command's last run but those the person set aside (`asides`).
/// `None`: it is heard.
pub fn not_heard(
    ran: &[Ran],
    knives: bool,
    asides: &[String],
) -> Option<(&'static str, RunsShort)> {
    let of = |only: Option<Kind>| {
        let its = |r: &&Ran| r.kind.is_some() && (only.is_none() || r.kind == only);
        let runs: Vec<TestRun> = ran.iter().filter(its).map(TestRun::of).collect();
        short_but(&runs, asides)
    };
    if let Some(short) = of(None) {
        let code = if !short.red.is_empty() {
            "tests_red"
        } else if !short.running.is_empty() {
            "tests_running"
        } else if !short.unheard.is_empty() {
            "tests_unheard"
        } else {
            "tests_not_heard"
        };
        return Some((code, short));
    }
    if let Some(short) = of(Some(Kind::Tests)) {
        return Some(("tests_not_heard", short));
    }
    let short = of(Some(Kind::Knives)).filter(|_| knives)?;
    Some(("knives_not_heard", short))
}

/// What the AI is told to do about the code of [`not_heard`].
pub fn not_heard_says(code: &str) -> &'static str {
    match code {
        "tests_red" => {
            "the last run of a command in red failed. If the work is wrong, report not_ok. Else \
             run the same command again, alone, until it is green. Only where the command itself \
             is mistyped, so that it stays red however often it is run: tell the person which \
             one, who can press 「這一條不算」 on it"
        }
        "tests_running" => "a test in running has not ended: wait until it ends, then report",
        "tests_unheard" => {
            "a test in unheard ran and AIB did not hear how it ended: run the same command again, \
             alone, in the foreground, until it ends. One in too_long printed more than AIB \
             reads: run it again into a file (the same command with > file 2>&1)"
        }
        "knives_not_heard" => {
            "AIB heard no knife script of yours end with exit code 0 in this cell. Run it alone \
             (bash path/knives-x.sh) until it ends, look in its output for MISSES and NOT-FALLEN, \
             then report. Only one begun after the task came into this cell counts"
        }
        _ => {
            "AIB heard no green test run of yours in this cell. Run the test command alone (no \
             pipe, no ; && || &, one line) until it ends, then report. Only one begun after the \
             task came into this cell counts, and one that ran no test is not green; those in \
             unclear AIB cannot tell. If it cannot be run here, report not_ok: the person can \
             name another tester, or press 「這次不跑」"
        }
    }
}

/// Those of `ran` that run tests or knives.
pub fn tests_in(ran: &[Ran]) -> Vec<TestRun> {
    let its = ran.iter().filter(|r| r.kind.is_some());
    its.map(TestRun::of).collect()
}

/// The most of a cell's runs shown.
const HEARD_SHOWN: usize = 20;

/// What AIB heard in a cell whose tests it is to hear, for its tester and the page: the last run
/// of each command, newest last, and what is short of an `ok` now. Past [`HEARD_SHOWN`], those that
/// stand in the way come first, for the person to set one aside (18992 on 71c7e47d8 L2), then the
/// newest; `more` are not shown.
pub fn heard_json(ran: &[Ran], knives: bool, asides: &[String]) -> Value {
    let runs = tests_in(ran);
    let last = last_runs(&runs);
    let stops = |r: &TestRun| may_put_aside(r) && !is_aside(r, asides);
    let mut pick: Vec<usize> = (0..last.len()).rev().collect();
    pick.sort_by_key(|i| !stops(last[*i]));
    pick.truncate(HEARD_SHOWN);
    pick.sort_unstable();
    let shown: Vec<Value> = pick.iter().map(|i| last[*i].json()).collect();
    let more = last.len() - shown.len();
    json!({
        "knives": knives,
        "runs": shown,
        "more": more,
        "short": not_heard(ran, knives, asides).map(|(code, _)| code),
    })
}

/// A file the claim named covers `p`: the same path, or `p` under a folder it named (`dir/`).
/// Compared without case on macOS and Windows (their folders are case-insensitive by default,
/// as `seat_worktree::loads_as_settings`), with case on Linux.
pub fn in_scope(p: &str, named: &[String]) -> bool {
    let fold = cfg!(any(target_os = "macos", windows));
    let same = |a: &str, b: &str| {
        if fold {
            a.eq_ignore_ascii_case(b)
        } else {
            a == b
        }
    };
    named.iter().any(|n| {
        if n.ends_with('/') {
            p.len() > n.len() && p.is_char_boundary(n.len()) && same(&p[..n.len()], n)
        } else {
            same(p, n)
        }
    })
}

/// What AIB reads itself to fill a ticket in (§3): the seat's work through the author's
/// repository, and the main database's records. A stand-in in tests (R27).
pub trait Inspect: Send + Sync {
    /// The seat's committed head kept under the ticket's ref ([`FlowHead`]): 40 hex.
    fn keep_head(&self, seat: &str, ticket: &str, which: FlowHead) -> Result<String, CannotCheck>;
    /// The files the seat's work brings between two kept heads.
    fn names_between(
        &self,
        seat: &str,
        claim: &str,
        done: &str,
    ) -> Result<Vec<String>, CannotCheck>;
    /// 7.1.2 6.1: the files committed before the claim whose head is `claim` that 合回 would
    /// bring too (`<claim> ^HEAD`, in the author's repository).
    fn before_claim(&self, seat: &str, claim: &str) -> Result<Vec<String>, CannotCheck>;
    /// 2.4.5 B r10a: what a done of the task and seat `of` at `head` lists as there before and of
    /// no task, its first claim's head `claim` ([`crate::dev_flow_brings::early`]).
    fn early(
        &self,
        db: &FlowDb,
        of: (&str, &str),
        claim: &str,
        head: &str,
    ) -> Result<Vec<Early>, CannotCheck>;
    /// What 合回 of `want` would bring now ([`crate::dev_flow_brings::brings`]).
    fn brings(&self, _db: &FlowDb, _want: &Reviewed) -> Result<Brings, CannotCheck> {
        Err(CannotCheck::NoBase)
    }
    /// 2.1.5 §2: the files the head `done` would bring that R1 refuses.
    fn new_python(&self, _seat: &str, _done: &str) -> Result<Vec<Refused>, CannotCheck> {
        Err(CannotCheck::NoBase)
    }
    /// The seat's head now, its `.git` read as plain files (no git run anywhere, no link
    /// followed, bounded: `seat_worktree::head_now`).
    fn head_now(&self, seat: &str) -> Result<String, CannotCheck>;
    /// The seat's copy came off the folder the project of `item` is worked in
    /// ([`crate::dev_flow_folder::held`]).
    fn off_kept(&self, db: &FlowDb, item: &str, seat: &str) -> Result<(), Not>;
    /// The folder `kept` for the project (none: the one the seat's copy came off), and the hooks
    /// folder git runs there with.
    fn author_folder(
        &self,
        _seat: &str,
        _kept: Option<PathBuf>,
    ) -> Result<(PathBuf, PathBuf), CannotCheck> {
        Err(CannotCheck::NoBase)
    }
    /// The Rust file `path` at `head` has `mod tests` in it (read in the author's repository).
    fn has_mod_tests(&self, seat: &str, head: &str, path: &str) -> Result<bool, CannotCheck>;
    /// The commands `work_audit` heard the seat run between two times (`seat.command_ran`), in
    /// the order heard, each with its exit code as heard.
    fn commands(&self, seat: &str, from: &str, to: &str) -> Result<Vec<Ran>, CannotCheck>;
    /// FLOW 6.2.1 (變大就停): the lines added and taken away between two heads, read in the
    /// author's repository; a reader that cannot count says so (the files and time still tell).
    fn lines_between(&self, _seat: &str, _from: &str, _to: &str) -> Result<u64, CannotCheck> {
        Err(CannotCheck::NoBase)
    }
    /// 2.4.5 B: the head of the folder the seat's work is merged into, when it holds `head`
    /// already; none: it does not.
    fn base_holds(&self, _seat: &str, _head: &str) -> Result<Option<String>, CannotCheck> {
        Err(CannotCheck::NoBase)
    }
}

/// aibd's [`Inspect`]: a seat's copy is its folder in the main database; git through
/// `seat_worktree` only (hooks off, the author's repository only).
pub struct AibdInspect {
    pub store: Arc<Store>,
    pub hooks: PathBuf,
}

impl AibdInspect {
    /// The seat's own copy (its folder); none for a seat the main database does not have.
    fn tree_of(&self, seat: &str) -> Result<PathBuf, CannotCheck> {
        match self.store.seat_meta(seat) {
            Ok(Some(m)) => Ok(PathBuf::from(m.cwd)),
            Ok(None) => Err(CannotCheck::NoBase),
            Err(e) => Err(CannotCheck::Git(e.to_string())),
        }
    }

    /// The author's repository the seat's copy came off.
    fn base_of(&self, seat: &str) -> Result<PathBuf, CannotCheck> {
        let tree = self.tree_of(seat)?;
        crate::seat_worktree::base_of(&tree)
            .map(|(b, _)| b)
            .ok_or(CannotCheck::NoBase)
    }
}

impl Inspect for AibdInspect {
    fn keep_head(&self, seat: &str, ticket: &str, which: FlowHead) -> Result<String, CannotCheck> {
        let tree = self.tree_of(seat)?;
        crate::seat_worktree::keep_head(&tree, &self.hooks, ticket, which)
    }

    fn names_between(
        &self,
        seat: &str,
        claim: &str,
        done: &str,
    ) -> Result<Vec<String>, CannotCheck> {
        let base = self.base_of(seat)?;
        crate::seat_worktree::names_between(&base, &self.hooks, claim, done)
    }

    fn before_claim(&self, seat: &str, claim: &str) -> Result<Vec<String>, CannotCheck> {
        let base = self.base_of(seat)?;
        // 18992 N1: names_between itself, in the author's repository (repo_safe first)
        crate::seat_worktree::before_claim(&base, &self.hooks, claim)
    }

    fn early(
        &self,
        db: &FlowDb,
        of: (&str, &str),
        claim: &str,
        head: &str,
    ) -> Result<Vec<Early>, CannotCheck> {
        let base = self.base_of(of.1)?;
        crate::seat_worktree::repo_safe(&base).map_err(CannotCheck::RepoUnsafe)?;
        crate::dev_flow_brings::early_now(db, of, claim, head, &base, &self.hooks)
            .map_err(CannotCheck::Git)
    }

    fn brings(&self, db: &FlowDb, want: &Reviewed) -> Result<Brings, CannotCheck> {
        let base = self.base_of(&want.writer)?;
        crate::seat_worktree::repo_safe(&base).map_err(CannotCheck::RepoUnsafe)?;
        crate::dev_flow_brings::brings(db, want, &base, &self.hooks).map_err(CannotCheck::Git)
    }

    fn new_python(&self, seat: &str, done: &str) -> Result<Vec<Refused>, CannotCheck> {
        let base = self.base_of(seat)?;
        crate::dev_flow_new_python::brought(&base, &self.hooks, done).map(|b| b.refused)
    }

    fn head_now(&self, seat: &str) -> Result<String, CannotCheck> {
        let tree = self.tree_of(seat)?;
        // 7.1.2 6.3 (18992 N3): plain files only, no link followed, bounded
        crate::seat_worktree::head_now(&tree).ok_or(CannotCheck::HeadUnreadable)
    }

    fn off_kept(&self, db: &FlowDb, item: &str, seat: &str) -> Result<(), Not> {
        crate::dev_flow_folder::held(db, &self.store, item, seat, None).map(drop)
    }

    fn base_holds(&self, seat: &str, head: &str) -> Result<Option<String>, CannotCheck> {
        let base = self.base_of(seat)?;
        crate::seat_worktree::base_holds(&base, &self.hooks, head)
    }

    fn author_folder(
        &self,
        seat: &str,
        kept: Option<PathBuf>,
    ) -> Result<(PathBuf, PathBuf), CannotCheck> {
        let dir = kept.map_or_else(|| self.base_of(seat), Ok)?;
        Ok((dir, self.hooks.clone()))
    }

    fn has_mod_tests(&self, seat: &str, head: &str, path: &str) -> Result<bool, CannotCheck> {
        let base = self.base_of(seat)?;
        crate::seat_worktree::file_has(&base, &self.hooks, head, path, "mod tests")
    }

    fn commands(&self, seat: &str, from: &str, to: &str) -> Result<Vec<Ran>, CannotCheck> {
        if crate::work_audit::key::missing() {
            return Err(CannotCheck::RunsKey);
        }
        let read = COMMANDS_READ + 1;
        let all = self
            .store
            .events_of_seat_since("seat.command_ran", seat, from, read);
        let all = all_read(all.map_err(|_| CannotCheck::RecordUnreadable)?)?;
        let mut said: Vec<(String, Value)> = all
            .into_iter()
            .filter(|e| e.occurred_at.as_str() <= to)
            .map(|e| (e.occurred_at, e.payload))
            .collect();
        // those going on now, whose beginning may not be written yet
        let on = crate::work_audit::open_runs(seat).into_iter();
        said.extend(on.map(|p| (to.to_owned(), p)));
        let key = crate::work_audit::key::key();
        Ok(in_order(said, from, |s| key.is_some_and(|k| k.made(s))))
    }

    fn lines_between(&self, seat: &str, from: &str, to: &str) -> Result<u64, CannotCheck> {
        let base = self.base_of(seat)?;
        crate::seat_worktree::lines_between(&base, &self.hooks, from, to)
    }
}

/// `all` the records asked for, one more than [`COMMANDS_READ`] at most: were there more, the
/// last run may be one not read.
fn all_read<T>(all: Vec<T>) -> Result<Vec<T>, CannotCheck> {
    if all.len() > COMMANDS_READ as usize {
        return Err(CannotCheck::ManyCommands);
    }
    Ok(all)
}

/// The runs the records `said` (when each was written, and what it says) tell of, those begun
/// before `from` left out, in the order they began: the last run of a command is the one begun
/// last, not the one that ended last (afb95 on dd2055918 M1).
fn in_order(said: Vec<(String, Value)>, from: &str, ours: impl Fn(&str) -> bool) -> Vec<Ran> {
    let mut all: Vec<(String, Value)> = Vec::new();
    for (written, p) in said {
        let began = p["started_at"].as_str().map(str::to_owned);
        let began = began.unwrap_or(written);
        // not let run: it did not begin
        if p["refused"] == true {
            let of = |v: &Value| (v["same"].clone(), v["command"].clone());
            all.retain(|(at, v)| *at != began || of(v) != of(&p));
        } else if began.as_str() >= from {
            all.push((began, p));
        }
    }
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all.iter()
        .filter_map(|(_, p)| Ran::of_record(p, &ours))
        .collect()
}

/// The head AIB keeps of a claim (§3): its fields; `ruleset` the rulebook the task follows and
/// its latest version at the claim (2.2 §2: as kept, never 一般開發 version 1 by default).
pub fn claim_fields(
    head: &Result<String, CannotCheck>,
    open_elsewhere: &[String],
    rulebook: &str,
    version: i64,
) -> Fields {
    let mut f = Fields::default();
    f.put(
        "head",
        match head {
            Ok(h) => checked(json!(h)),
            Err(e) => cannot(e),
        },
    );
    f.put("previous_open", checked(json!(open_elsewhere)));
    // no item names another it needs in this build: nothing to wait for, read from the tree
    f.put("needs_open", checked(json!([])));
    f.put(
        "ruleset",
        checked(json!({ "ruleset": rulebook, "version": version })),
    );
    f.put(RUNS_RULE, checked(json!(RUNS_FROM_FIRST)));
    f
}

/// A claim's field: from when the runs of its writer are the task's (afb95 on 7ce3fe60a L1).
const RUNS_RULE: &str = "runs_rule";
/// From its first claim, or from the last done that was sent back ([`aib_store::flow::run_asides`]);
/// a claim from before says nothing, and its task's runs are counted from its last claim.
const RUNS_FROM_FIRST: i64 = 2;

/// Whether the claim whose checks these are is of [`RUNS_FROM_FIRST`].
pub fn counts_from_first(checks: &str) -> bool {
    let v: Value = serde_json::from_str(checks).unwrap_or(Value::Null);
    v[RUNS_RULE]["value"].as_i64() >= Some(RUNS_FROM_FIRST)
}

/// What a done brings, as AIB checked it (§3).
#[derive(Debug, Clone, PartialEq)]
pub struct DoneSeen {
    pub fields: Fields,
    pub head: Option<String>,
    /// The test commands heard (AI 說的) and what each run says; empty: 沒有測試紀錄.
    pub runs: Vec<TestRun>,
}

/// AIB fills a done in (§3): the head kept now, what it brings from the claim's head (the count
/// of 合回; the task's first claim, 7.1.2 6.1), what was committed before that claim and 合回
/// brings too (`before_claim`), 範圍外 against the claim's files, the test files touched and the
/// test commands heard since `from` ([`ran_from`]). `claim_head` none: the claim's head was 沒辦法核.
pub fn done_fields(
    inspect: &dyn Inspect,
    seat: &str,
    ticket: &str,
    claim_head: Option<&str>,
    claim_files: &[String],
    from: &RunsFrom,
    now: &str,
) -> DoneSeen {
    let mut f = Fields::default();
    let head = inspect.keep_head(seat, ticket, FlowHead::Done);
    f.put(
        "head",
        match &head {
            Ok(h) => checked(json!(h)),
            Err(e) => cannot(e),
        },
    );
    f.put(
        "claim_head",
        match claim_head {
            Some(h) => checked(json!(h)),
            None => cannot(&CannotCheck::HeadUnreadable),
        },
    );
    // 7.1.2 6.1 (18992 N1): committed before the claim, not in the author's HEAD: 合回 brings
    // it, so it is listed, marked red on the page, and not refused (as 範圍外)
    f.put(
        "before_claim",
        match claim_head.map(|c| inspect.before_claim(seat, c)) {
            Some(Ok(names)) => checked(json!(names)),
            Some(Err(e)) => cannot(&e),
            None => cannot(&CannotCheck::HeadUnreadable),
        },
    );
    let names = match (claim_head, &head) {
        (Some(c), Ok(h)) => inspect.names_between(seat, c, h),
        (None, _) => Err(CannotCheck::HeadUnreadable),
        (_, Err(e)) => Err(e.clone()),
    };
    match &names {
        Ok(names) => {
            let out: Vec<&String> = names.iter().filter(|p| !in_scope(p, claim_files)).collect();
            f.put("files", checked(json!(names)));
            f.put("out_of_scope", checked(json!(out)));
            let tests = test_files(inspect, seat, head.as_ref().ok(), names);
            f.put(
                "test_files",
                match tests {
                    Ok(t) => checked(json!(t)),
                    Err(e) => cannot(&e),
                },
            );
        }
        Err(e) => {
            f.put("files", cannot(e));
            f.put("out_of_scope", cannot(e));
            f.put("test_files", cannot(e));
        }
    }
    // 合回 brings committed work only; the page says so beside the list
    f.put("uncommitted", checked(json!("not_counted")));
    let heard = ran_from(inspect, seat, from, now);
    let unread = heard.as_ref().err().map(cannot);
    let runs = tests_in(&heard.unwrap_or_default());
    // 7.1.2 6.2: each with green, red or 看不出紅綠 (still AI 說的, R24)
    let shown: Vec<Value> = runs.iter().map(TestRun::json).collect();
    f.put("test_runs", unread.unwrap_or_else(|| said(json!(shown))));
    DoneSeen {
        fields: f,
        head: head.ok(),
        runs,
    }
}

/// [`Early`] as a done keeps it (`before_commits`).
pub fn early_field(got: Result<Vec<Early>, CannotCheck>) -> Field {
    match got {
        Ok(all) => {
            let of = |e: &Early| json!({ "commit": e.commit, "seat": e.seat });
            checked(Value::Array(all.iter().map(of).collect()))
        }
        Err(e) => cannot(&e),
    }
}

/// The commits a done's checks list as there before its claim; none: it has no such list (filed
/// before there was one).
pub fn early_of(checks: &str) -> Option<Vec<String>> {
    let v: Value = serde_json::from_str(checks).ok()?;
    let all = v["before_commits"]["value"].as_array()?;
    let of = |c: &Value| c["commit"].as_str().map(str::to_owned);
    all.iter().map(of).collect()
}

/// A done's checks list every one of `want` as there before its claim; one with no list: not.
pub fn lists_all(checks: &str, want: &[String]) -> bool {
    early_of(checks).is_some_and(|l| want.iter().all(|c| l.contains(c)))
}

/// The test files among `names` (§3): by their path, or a Rust file with `mod tests` at `head`.
fn test_files(
    inspect: &dyn Inspect,
    seat: &str,
    head: Option<&String>,
    names: &[String],
) -> Result<Vec<String>, CannotCheck> {
    let mut out = Vec::new();
    for p in names {
        let by_path = test_path(p);
        let by_mod = !by_path
            && p.ends_with(".rs")
            && match head {
                Some(h) => inspect.has_mod_tests(seat, h, p)?,
                None => return Err(CannotCheck::HeadUnreadable),
            };
        if by_path || by_mod {
            out.push(p.clone());
        }
    }
    Ok(out)
}

/// A done's test commands as its checks kept them (AI 說的); none when they do not read. One
/// kept as text only (before 7.1.2 6.2) is 看不出紅綠.
pub fn runs_of(checks: &str) -> Vec<TestRun> {
    let v: Value = serde_json::from_str(checks).unwrap_or(Value::Null);
    let one = |c: &Value| -> Option<TestRun> {
        if let Some(text) = c.as_str() {
            return Some(TestRun {
                command: text.to_owned(),
                seen: RunSeen::Unclear,
                same: None,
                why: None,
                run: None,
            });
        }
        Some(TestRun {
            command: c["command"].as_str()?.to_owned(),
            seen: RunSeen::of_word(c["result"].as_str().unwrap_or_default()),
            same: c["same"].as_str().map(str::to_owned),
            why: c["why"].as_str().map(str::to_owned),
            run: c["run"].as_str().map(str::to_owned),
        })
    };
    v["test_runs"]["value"]
        .as_array()
        .map(|a| a.iter().filter_map(one).collect())
        .unwrap_or_default()
}

/// From when a seat's runs are a task's, and which begun before then are still to be heard of.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunsFrom {
    pub at: String,
    /// The runs (as [`Ran::run`] names them) that went on as the done sent back was handed in: how
    /// they ended is on no ticket (afb95 on f23660334 L1).
    pub left: Vec<String>,
}

impl RunsFrom {
    pub fn at(at: &str) -> RunsFrom {
        RunsFrom {
            at: at.to_owned(),
            left: Vec::new(),
        }
    }
}

/// When the run `name` began.
fn began_of(name: &str) -> &str {
    name.split_once('/').map_or(name, |(at, _)| at)
}

/// The runs that went on as the done of `checks` was handed in, by its own word: each the last run
/// of its command there, begun since `since`.
pub fn went_on(checks: &str, since: &str) -> Vec<String> {
    let runs = runs_of(checks);
    let last = last_runs(&runs).into_iter();
    let on = last.filter(|r| r.seen == RunSeen::Running);
    let names = on.filter_map(|r| r.run.clone());
    names.filter(|n| began_of(n) >= since).collect()
}

/// What `seat` ran for its task `from` then on, and before them those of `from.left` that stand in
/// the way: red, not heard, or going still. One of them that ended green ran on the work that was
/// sent back, so it is not among them and passes nothing (afb95 on b3f151afa6 M1).
pub fn ran_from(
    inspect: &dyn Inspect,
    seat: &str,
    from: &RunsFrom,
    now: &str,
) -> Result<Vec<Ran>, CannotCheck> {
    let since = inspect.commands(seat, &from.at, now)?;
    let Some(first) = from.left.iter().map(|n| began_of(n)).min() else {
        return Ok(since);
    };
    let all = inspect.commands(seat, first, now)?;
    let bad = |r: &Ran| may_put_aside(&TestRun::of(r)) || r.running;
    // its beginning is on record and its end after it: the last one says how it stands
    let last = |n: &String| all.iter().rev().find(|r| r.run.as_ref() == Some(n));
    let left = from.left.iter().filter_map(last).filter(|r| bad(r));
    let mut ran: Vec<Ran> = left.cloned().collect();
    ran.extend(since);
    Ok(ran)
}

/// A review's fields (§2): the done it is about and its head, the head now, the writer.
pub fn review_fields(
    done: &str,
    done_head: Option<&str>,
    now: &Result<String, CannotCheck>,
    writer: &str,
) -> Fields {
    let mut f = Fields::default();
    f.put("done", checked(json!(done)));
    f.put(
        "head",
        match done_head {
            Some(h) => checked(json!(h)),
            None => cannot(&CannotCheck::HeadUnreadable),
        },
    );
    f.put(
        "head_now",
        match now {
            Ok(h) => checked(json!(h)),
            Err(e) => cannot(e),
        },
    );
    f.put("writer", checked(json!(writer)));
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    /// afb95 REVIEW 81e770d4f L1: a tag character, a bidi control or a zero width in any text the
    /// AI writes is not the form; the newline and the tab are kept.
    #[test]
    fn a_ticket_with_a_character_nobody_sees_is_not_the_form() {
        let tests = [1, 2];
        for hidden in [
            "\u{e0041}",
            "\u{202e}",
            "\u{200b}",
            "\u{2066}",
            "\u{feff}",
            "\u{ad}",
        ] {
            let mut d = done(&tests);
            d["did"] = json!(format!("sorted it{hidden}"));
            let r = read_form(TicketKind::Done, &d.to_string(), ITEM, &tests);
            assert_eq!(r.err(), Some(FormRefused::Shape), "did with {:?}", hidden);
            let mut d = done(&tests);
            d["lines"][1]["saw"] = json!(format!("newest{hidden} first"));
            let r = read_form(TicketKind::Done, &d.to_string(), ITEM, &tests);
            assert_eq!(r.err(), Some(FormRefused::Shape), "saw with {:?}", hidden);
            let mut c = claim(ITEM);
            c["files"] = json!([format!("src/li{hidden}st.rs")]);
            let r = read_form(TicketKind::Claim, &c.to_string(), ITEM, &tests);
            assert_eq!(r.err(), Some(FormRefused::File), "file with {:?}", hidden);
        }
        let mut d = done(&tests);
        d["did"] = json!("sorted it\n\tand the list");
        assert!(read_form(TicketKind::Done, &d.to_string(), ITEM, &tests).is_ok());
    }

    const ITEM: &str = "dfi_0011223344556677";

    fn claim(task: &str) -> Value {
        json!({
            "task": task,
            "words": "make the list sort by date",
            "how_to_test": "open the list, see the newest first",
            "files": ["src/list.rs", "./docs/"],
            "rules": ["R25", "R29"],
        })
    }

    fn done(lines: &[i64]) -> Value {
        let ls: Vec<Value> = lines
            .iter()
            .map(|n| json!({ "n": n, "saw": "newest first" }))
            .collect();
        json!({
            "did": "sorted it",
            "lines": ls,
            "not_tried": "Windows",
            "ran": "cargo test -p x",
            "read_only": "src/a.rs",
            "platforms": "macOS only",
        })
    }

    fn review(verdict: &str, oks: &[(i64, bool)]) -> Value {
        let ls: Vec<Value> = oks
            .iter()
            .map(|(n, ok)| json!({ "n": n, "ok": ok, "saw": "looked" }))
            .collect();
        json!({
            "verdict": verdict,
            "lines": ls,
            "rules": ["R25"],
            "ran": "read",
            "read_only": "the diff",
            "platforms": "none run",
        })
    }

    fn read(kind: TicketKind, v: &Value, tests: &[i64]) -> Result<Form, FormRefused> {
        read_form(kind, &v.to_string(), ITEM, tests)
    }

    /// §7 test 1 (the spec's 怎麼試): a done with a line of 怎麼試 left out, or a blank line, is
    /// not filed; with every line it is
    #[test]
    fn a_done_without_a_line_for_each_test_line_is_refused() {
        assert!(read(TicketKind::Done, &done(&[1, 2, 3]), &[1, 2, 3]).is_ok());
        assert_eq!(
            read(TicketKind::Done, &done(&[1, 3]), &[1, 2, 3]).err(),
            Some(FormRefused::LinesShort(vec![2])),
            "reason: a_line_short_filed"
        );
        assert_eq!(
            read(TicketKind::Done, &done(&[]), &[1]).err(),
            Some(FormRefused::LinesShort(vec![1])),
            "reason: no_lines_filed"
        );
        let mut blank = done(&[1]);
        blank["lines"][0]["saw"] = json!("  ");
        assert_eq!(
            read(TicketKind::Done, &blank, &[1]).err(),
            Some(FormRefused::Blank("lines"))
        );
        // a number the item does not have in force (taken off, 5.1.4) or twice
        assert_eq!(
            read(TicketKind::Done, &done(&[1, 4]), &[1]).err(),
            Some(FormRefused::LineUnknown(4))
        );
        assert_eq!(
            read(TicketKind::Done, &done(&[1, 1]), &[1]).err(),
            Some(FormRefused::LineUnknown(1))
        );
        for f in ["did", "not_tried", "ran", "read_only", "platforms"] {
            let mut d = done(&[1]);
            d[f] = json!("");
            assert_eq!(
                read(TicketKind::Done, &d, &[1]).err(),
                Some(FormRefused::Blank(f)),
                "reason: blank_{f}_filed"
            );
        }
    }

    /// §7 test 2: a claim with any field blank is not filed; one naming another task neither
    #[test]
    fn a_claim_with_a_blank_field_is_refused() {
        assert!(read(TicketKind::Claim, &claim(ITEM), &[1]).is_ok());
        for (f, empty) in [
            ("words", json!("")),
            ("how_to_test", json!(" ")),
            ("files", json!([])),
            ("rules", json!([])),
        ] {
            let mut c = claim(ITEM);
            c[f] = empty;
            assert!(
                matches!(
                    read(TicketKind::Claim, &c, &[1]),
                    Err(FormRefused::Blank(_))
                ),
                "reason: blank_{f}_filed"
            );
        }
        assert_eq!(
            read(TicketKind::Claim, &claim("dfi_other"), &[1]).err(),
            Some(FormRefused::Task)
        );
        let mut c = claim(ITEM);
        c["rules"] = json!(["25"]);
        assert_eq!(
            read(TicketKind::Claim, &c, &[1]).err(),
            Some(FormRefused::Rule)
        );
        for bad in ["/etc/passwd", "../up", "-x", "a\\b"] {
            let mut c = claim(ITEM);
            c["files"] = json!([bad]);
            assert_eq!(
                read(TicketKind::Claim, &c, &[1]).err(),
                Some(FormRefused::File),
                "reason: file_taken {bad}"
            );
        }
        assert_eq!(
            read(TicketKind::Claim, &json!("just words"), &[1]).err(),
            Some(FormRefused::Shape)
        );
    }

    /// §7 test 9: an AI that says a field is 核過 is not heard: the key is refused
    #[test]
    fn a_kind_sent_by_the_ai_is_refused() {
        let mut d = done(&[1]);
        d["kind"] = json!("checked");
        assert_eq!(
            read(TicketKind::Done, &d, &[1]).err(),
            Some(FormRefused::UnknownKey),
            "reason: ai_kind_taken"
        );
        let mut c = claim(ITEM);
        c["head"] = json!({ "kind": "checked", "value": "a".repeat(40) });
        assert_eq!(
            read(TicketKind::Claim, &c, &[1]).err(),
            Some(FormRefused::UnknownKey)
        );
        let mut l = done(&[1]);
        l["lines"][0]["kind"] = json!("checked");
        assert_eq!(
            read(TicketKind::Done, &l, &[1]).err(),
            Some(FormRefused::UnknownKey)
        );
    }

    /// A review: pass with every line ok, fail with at least one not ok; anything else refused
    #[test]
    fn a_review_says_pass_or_fail_as_its_lines_do() {
        let pass = review(PASS, &[(1, true), (2, true)]);
        assert!(read(TicketKind::Review, &pass, &[1, 2]).is_ok());
        let fail = review(FAIL, &[(1, true), (2, false)]);
        let f = read(TicketKind::Review, &fail, &[1, 2]);
        match f {
            Ok(Form::Review(r)) => assert_eq!(failed_lines(&r), vec![2]),
            other => panic!("reason: fail_not_read {other:?}"),
        }
        for (v, oks) in [
            (PASS, vec![(1, false)]),
            (FAIL, vec![(1, true)]),
            ("maybe", vec![(1, true)]),
        ] {
            assert_eq!(
                read(TicketKind::Review, &review(v, &oks), &[1]).err(),
                Some(FormRefused::Verdict),
                "reason: verdict_taken {v}"
            );
        }
        assert_eq!(
            read(TicketKind::Review, &review(PASS, &[(1, true)]), &[1, 2]).err(),
            Some(FormRefused::LinesShort(vec![2]))
        );
    }

    #[test]
    fn test_files_are_named_by_their_shape() {
        for p in [
            "crates/x/tests/a.rs",
            "crates/aibd/knives/knives-a.sh",
            "src/a_test.rs",
            "apps/web/test/ws-static.test.cjs",
        ] {
            assert!(test_path(p), "reason: not_a_test {p}");
        }
        for p in ["src/tests.rs", "src/list.rs", "docs/tests"] {
            assert!(!test_path(p), "reason: a_test {p}");
        }
    }

    /// 7.1.2 6.2 (aeb5c r1 M1, r3 L1; 18992 r3): a pipe, a list, a lone `&` or a second line
    /// is 看不出紅綠; a redirect is not
    #[test]
    fn a_test_run_behind_a_pipe_or_a_second_line_cannot_be_told() {
        let told = |c: &str| seen_of(&Ran::new(c, false)) == RunSeen::Green;
        for c in [
            "cargo test -p aibd",
            "cargo test -p aibd 2>&1",
            "cargo test -p aibd &> out.txt",
            "cargo test -p aibd >&2",
            "cargo test -p aibd > out.txt",
            "cargo test -p aibd 0<&3",
            "cargo test -p aibd -- 'a!b'",
        ] {
            assert!(told(c), "reason: redirect_taken_as_a_pipe {c}");
        }
        for c in [
            "cargo test -p aibd | tail -30",
            "cargo test -p aibd 2>&1 | tail",
            "cargo test -p aibd |& tail",
            "cargo test -p aibd || true",
            "cargo test -p aibd; echo done",
            "cargo test -p aibd && echo ok",
            "cargo test -p aibd &",
            "cargo test -p aibd & wait",
            "cargo test -p aibd\necho done",
            "cargo test -p aibd\r\necho done",
            "! cargo test -p aibd",
            "bash -c '! cargo test -p aibd'",
            "echo \"$(cargo test -p aibd)\"",
            "echo `cargo test -p aibd`",
            "diff <(cargo test -p aibd) want.txt",
            "cargo test -p aibd > >(tee run.log)",
        ] {
            assert!(!told(c), "reason: told_through_another_program {c:?}");
        }
        let long = format!("cargo test {}", "x ".repeat(200));
        assert!(told(&long), "reason: a_long_command_untold");
        assert_eq!(seen_of(&Ran::new("cargo test", true)), RunSeen::Red);
        assert_eq!(seen_of(&Ran::new("cargo test", false)), RunSeen::Green);
        assert_eq!(
            seen_of(&Ran::new("cargo test | tail", false)),
            RunSeen::Unclear
        );
        let none = Ran {
            failed: None,
            ..Ran::new("cargo test", false)
        };
        assert_eq!(seen_of(&none), RunSeen::Unclear);
        let piped = Ran {
            running: true,
            ..Ran::new("cargo test | tail", false)
        };
        assert_eq!(seen_of(&piped), RunSeen::Running);
        let empty = Ran {
            none_ran: true,
            ..Ran::new("cargo test not_there", false)
        };
        assert_eq!(seen_of(&empty), RunSeen::NoneRan, "reason: none_is_green");
        let lost = Ran {
            unheard: Some(CUT.to_owned()),
            ..piped
        };
        let lost = Ran {
            running: false,
            ..lost
        };
        assert_eq!(seen_of(&lost), RunSeen::Unclear, "reason: never_to_be_told");
        let lost = Ran {
            clear: true,
            ..lost
        };
        assert_eq!(seen_of(&lost), RunSeen::Unheard, "reason: lost_is_unclear");
    }

    /// afb95 on 26759c2bf L4: one more record than is read is not the whole of them
    #[test]
    fn more_commands_than_are_read_are_not_read_at_all() {
        let n = COMMANDS_READ as usize;
        assert_eq!(all_read(vec![(); n]).map(|a| a.len()), Ok(n));
        let many = all_read(vec![(); n + 1]).map(|a| a.len());
        let want = Err(CannotCheck::ManyCommands);
        assert_eq!(many, want, "reason: last_run_not_read");
        for why in [CannotCheck::ManyCommands, CannotCheck::RunsKey] {
            let says = commands_unread_says(cannot_code(&why));
            assert!(
                says.contains("does not help"),
                "reason: run_again_and_again"
            );
        }
    }

    // 2.1.5 (R25; afb95 on 7742a6679 L1) what a claim asks for and whether a page is touched: read
    // whole, or not read
    #[test]
    fn a_record_that_does_not_read_back_is_not_read_as_empty() {
        let claim = r#"{"task":"t","words":"w","how_to_test":"h","files":["a"],"rules":["R1"]}"#;
        assert_eq!(rules_of_claim(claim), Some(vec!["R1".to_owned()]));
        assert_eq!(rules_of_claim("{}"), None, "reason: a_claim_read_as_empty");
        let of = |files: Value, before: Value| {
            let all = json!({ "files": { "value": files }, "before_claim": { "value": before } });
            touches_pages(&all.to_string())
        };
        let page = json!(["apps/web/dist/a.js"]);
        assert_eq!(of(json!(["a.rs"]), json!([])), Some(false));
        assert_eq!(of(page.clone(), json!([])), Some(true));
        assert_eq!(of(json!([]), page.clone()), Some(true));
        assert_eq!(of(page, Value::Null), None, "reason: a_list_not_there");
        assert_eq!(of(json!([1]), json!([])), None, "reason: a_name_not_read");
        assert_eq!(touches_pages("not json"), None);
    }

    /// afb95 on dd2055918 M1: the last run of a command is the one begun last
    #[test]
    fn the_last_run_of_a_command_is_the_one_begun_last() {
        let at = |s: u32| format!("2026-12-13T03:00:{s:02}.000Z");
        let rec = |began: u32, wrote: u32, more: Value| {
            let mut p = json!({ "command": "cargo test", "kind": "tests", "clear": true,
                "same": "k:1", "started_at": at(began), "failed": null });
            if let (Some(p), Some(more)) = (p.as_object_mut(), more.as_object()) {
                p.extend(more.clone());
            }
            (at(wrote), p)
        };
        let of = |said: Vec<(String, Value)>| -> Vec<RunSeen> {
            let all = in_order(said, &at(10), |s| s.starts_with("k:"));
            all.iter().map(seen_of).collect()
        };
        let last = |said: Vec<(String, Value)>| of(said).last().copied();
        let begun = || json!({ "background": "started" });
        let ended = |failed: bool| json!({ "background": "ended", "failed": failed });
        let gone = || json!({ "background": "ended", "unheard": "gone" });
        // the older one green while the newer one goes on, and then stopped
        let mut two = vec![rec(20, 20, begun()), rec(30, 30, begun())];
        two.push(rec(20, 40, ended(false)));
        let now = last(two.clone());
        assert_eq!(now, Some(RunSeen::Running), "reason: old_green_stands");
        two.push(rec(30, 50, gone()));
        let now = last(two);
        assert_eq!(now, Some(RunSeen::Unheard), "reason: old_green_stands");
        // the older one's red after the newer one's green is the older one's
        let late = vec![rec(30, 40, ended(false)), rec(20, 50, ended(true))];
        assert_eq!(last(late), Some(RunSeen::Green));
        // one begun before the time asked for is another task's, whenever it ended
        assert_eq!(of(vec![rec(5, 50, gone())]), [], "reason: begun_before");
        // not let run: it did not begin, and one before it stands
        let no = json!({ "background": "ended", "refused": true });
        let said = vec![
            rec(20, 20, ended(true)),
            rec(30, 30, begun()),
            rec(30, 31, no),
        ];
        assert_eq!(of(said), [RunSeen::Red], "reason: refused_counted");
        // 2.1.5 這一條不算: one name for a run from its beginning on; none where it cannot be told
        let named = |r: (String, Value)| {
            let all = in_order(vec![r], &at(10), |s| s.starts_with("k:"));
            all[0].run.clone()
        };
        let name = named(rec(20, 20, begun()));
        assert_eq!(name, Some(format!("{}/k:1", at(20))), "reason: not_named");
        let late = named(rec(20, 50, ended(true)));
        assert_eq!(late, name, "reason: another_name_once_ended");
        let next = named(rec(21, 21, begun()));
        assert_ne!(next, name, "reason: one_name_for_two");
        // another key's, and one kept before records said what they are, cannot be told
        let other = json!({ "same": "j:1", "failed": false });
        assert_eq!(named(rec(20, 20, other.clone())), None);
        assert_eq!(of(vec![rec(20, 20, other)]), [RunSeen::Unclear]);
        let old = json!({ "command": "cargo test", "background": null, "failed": false });
        assert_eq!(of(vec![(at(20), old)]), [RunSeen::Unclear]);
    }

    /// 18992 on 71c7e47d8 L2: a red one that stops the cell is shown however many ran after it
    #[test]
    fn a_red_run_is_shown_past_many_green_ones() {
        let run = |n: usize, failed: bool| {
            let command = format!("cargo test -p a{n}");
            Ran {
                run: Some(format!("r{n}")),
                ..Ran::new(&command, failed)
            }
        };
        let all: Vec<Ran> = (0..25).map(|n| run(n, n == 1)).collect();
        let v = heard_json(&all, false, &[]);
        let names = |v: &Value| -> Vec<String> {
            let runs = v["runs"].as_array().cloned().unwrap_or_default();
            let name = |r: &Value| r["run"].as_str().unwrap_or_default().to_owned();
            runs.iter().map(name).collect()
        };
        let shown = names(&v);
        assert_eq!(shown.len(), HEARD_SHOWN);
        assert_eq!(v["more"], 5);
        assert_eq!(shown[..2], ["r1", "r6"], "reason: no_way_to_set_it_aside");
        let aside = heard_json(&all, false, &["r1".to_owned()]);
        assert_eq!(names(&aside)[0], "r5", "reason: aside_takes_a_place");
    }

    /// (afb95 on f23660334 L1, on b3f151afa6 M1) those that went on as it was handed in, and not
    /// one whose command ran again since, nor one from before the seat's claim
    #[test]
    fn a_done_says_which_runs_went_on() {
        let one = |run: &str, same: &str, result: &str| json!({ "command": same, "same": same, "result": result, "run": run });
        let of = |runs: &[Value]| json!({ "test_runs": { "value": runs } }).to_string();
        let ended = of(&[one("t1/a", "a", "red"), one("t2/b", "b", "unheard")]);
        assert!(went_on(&ended, "t0").is_empty(), "reason: ended");
        let all = of(&[
            one("t1/a", "a", "running"),
            one("t2/b", "b", "running"),
            one("t3/c", "c", "running"),
            one("t4/b", "b", "green"),
        ]);
        assert_eq!(went_on(&all, "t0"), ["t1/a", "t3/c"], "reason: ran_again");
        assert_eq!(went_on(&all, "t2"), ["t3/c"], "reason: before_its_claim");
        let bare = of(&[json!({ "command": "x", "result": "running" })]);
        assert!(went_on(&bare, "t0").is_empty());
        assert!(went_on("not json", "t0").is_empty());
    }

    /// 2.1.5 (afb95 on 7ce3fe60a L1): a claim from before the rule is counted as it was then
    #[test]
    fn a_claim_says_from_when_its_runs_are_counted() {
        let now = claim_fields(&Ok("h".to_owned()), &[], "builtin:general", 1).text();
        assert!(counts_from_first(&now), "reason: not_said {now}");
        assert!(!counts_from_first("{}"), "reason: old_red_comes_up");
        assert!(!counts_from_first("not json"));
    }

    /// 7.1.2 6.2: every command that can be told is green on its last run, at least one green
    #[test]
    fn a_pass_needs_each_test_commands_last_run_green() {
        let r = |c: &str, seen: RunSeen| TestRun {
            command: c.to_owned(),
            seen,
            same: None,
            why: None,
            run: None,
        };
        let (g, red, u) = (RunSeen::Green, RunSeen::Red, RunSeen::Unclear);
        assert_eq!(
            runs_short(&[r("a", red), r("a", g)]),
            None,
            "reason: red_then_green"
        );
        assert_eq!(runs_short(&[r("a", g), r("b | t", u)]), None);
        let short = |red: &[&str], unclear: &[&str]| {
            Some(RunsShort {
                red: red.iter().map(|s| (*s).to_owned()).collect(),
                unclear: unclear.iter().map(|s| (*s).to_owned()).collect(),
                running: Vec::new(),
                unheard: Vec::new(),
                too_long: Vec::new(),
            })
        };
        // one that has not ended: not passed on another's green; run again it is
        let on = RunSeen::Running;
        let waits = runs_short(&[r("a", g), r("b", on)]).map(|s| s.running);
        assert_eq!(waits, Some(vec!["b".to_owned()]), "reason: passed_unended");
        assert_eq!(runs_short(&[r("a", g), r("b", on), r("b", g)]), None);
        // nor is one whose result was not heard, which is not 看不出
        let lost = RunSeen::Unheard;
        let waits = runs_short(&[r("a", g), r("b", lost)]).map(|s| s.unheard);
        assert_eq!(waits, Some(vec!["b".to_owned()]), "reason: passed_unheard");
        assert_eq!(runs_short(&[r("a", g), r("b", lost), r("b", g)]), None);
        assert_eq!(RunSeen::of_word(lost.as_str()), lost, "reason: word_lost");
        // one that printed too much to hear, run again into a file, is the same command; what
        // two differ in where the mask is is not (18992 on dd2055918 M1, 做法 r3 §1)
        let of = |c: &str, same: &str, seen: RunSeen| TestRun {
            same: Some(same.to_owned()),
            why: (seen == lost).then(|| CUT.to_owned()),
            ..r(c, seen)
        };
        let long = of("a", "k:1", lost);
        let short_of = runs_short(&[r("c", g), long.clone()]).map(|s| s.too_long);
        assert_eq!(short_of, Some(vec!["a".to_owned()]), "reason: not_too_long");
        assert_eq!(runs_short(&[long.clone(), of("a > f", "k:1", g)]), None);
        let still = runs_short(&[long, of("a", "k:2", g)]);
        assert!(still.is_some(), "reason: another_command_settles_it");
        let kept = json!({ "test_runs": { "value": [of("a", "k:1", lost).json()] } });
        assert_eq!(runs_of(&kept.to_string()), [of("a", "k:1", lost)]);
        let empty = RunSeen::NoneRan;
        assert_eq!(runs_short(&[r("a", g), r("b", empty)]), None);
        let alone = runs_short(&[r("b", empty)]);
        assert!(alone.is_some(), "reason: none_is_green");
        assert_eq!(runs_short(&[]), short(&[], &[]));
        assert_eq!(runs_short(&[r("a", g), r("a", red)]), short(&["a"], &[]));
        assert_eq!(
            runs_short(&[r("a", red), r("b", g)]),
            short(&["a"], &[]),
            "reason: a_red_a"
        );
        assert_eq!(runs_short(&[r("a | t", u)]), short(&[], &["a | t"]));
        // the same command is the whole text the same: another filter is another command
        assert_eq!(
            runs_short(&[r("a x", red), r("a  x", g)]),
            short(&["a x"], &[])
        );
        let kept = json!({ "test_runs": { "kind": "said", "value": ["cargo test"] } });
        assert_eq!(
            runs_of(&kept.to_string()),
            [r("cargo test", u)],
            "reason: old_text_taken"
        );
    }

    /// §7 test 3 (the rule; the count itself is seat_worktree's): a file the claim did not name is
    /// 範圍外; a folder named covers what is under it
    #[test]
    fn a_file_the_claim_did_not_name_is_out_of_scope() {
        let named = vec!["src/list.rs".to_owned(), "docs/".to_owned()];
        assert!(in_scope("src/list.rs", &named));
        assert!(in_scope("docs/api/x.md", &named));
        assert!(!in_scope("docs", &named));
        assert!(
            !in_scope("src/other.rs", &named),
            "reason: out_of_scope_not_flagged"
        );
        assert!(!in_scope("src/list.rs.bak", &named));
        assert_eq!(
            in_scope("SRC/List.rs", &named),
            cfg!(any(target_os = "macos", windows))
        );
    }

    #[test]
    fn a_field_could_not_be_checked_names_why_and_the_ticket_is_not_filed() {
        let mut f = Fields::default();
        f.put("head", checked(json!("a".repeat(40))));
        f.put(
            "files",
            cannot(&CannotCheck::RepoUnsafe("repo_unsafe: x".into())),
        );
        assert_eq!(f.cannot(), vec![("files", "repo_unsafe".to_owned())]);
        let v: Value = serde_json::from_str(&f.text()).expect("json");
        assert_eq!(v["head"]["kind"], "checked");
        assert_eq!(v["files"]["kind"], "cannot");
        assert_eq!(v["files"]["why"], "repo_unsafe");
        assert!(v["files"]["value"].is_null());
    }
}
