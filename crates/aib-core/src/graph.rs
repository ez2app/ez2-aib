//! The graph AI Dev Flow's rulebooks and AI Schedule's schedules share (FLOW 2.3 做法 r3; aeb5c
//! r1-r3, 18992 r1): what a cell may be, its three exits, how a cell's result picks the next
//! cell, where each cell and line is drawn, and how a round is painted. One copy, here: aibd
//! answers with these and the page only draws what it is given (做法 §0, §9-2).
//!
//! - **The catalog** ([`CATALOG`], 2.3.2): every kind of cell, the graphs it may go into (a
//!   rulebook, a schedule: one table for both, aeb5c r1 §9-1), its settings and their limits, and
//!   the word key of its name. The eight cells a person picks from are [`PALETTE`]. A custom cell
//!   (2.4) is built on 「AI 做一步」 but is its own kind, `custom`, and may go into a rulebook;
//!   `ai_step` itself may not (aeb5c r1 L4).
//! - **Exits** ([`Exits`], 2.3.5): done (`ok`, the next cell when not written), named results
//!   (`results`, only in a schedule: a rulebook never branches, spec 10.5 第 18 版) and failed
//!   (`fail`: tell the person, retry once or twice, go back to a cell, stop the round). A review
//!   cell's failure is spec 12's 「沒過退回」 and kept only there: 審做法 goes back to 寫做法, the
//!   others to 寫程式 or 寫做法, 寫程式 when not written (aeb5c r1 M2).
//! - **[`check`]** refuses what a graph may not have, a code each; [`can_connect`] runs the same
//!   check on every cell a dragged exit could land on (aeb5c r1 L1: one function, never two).
//! - **[`route`]** (2.3.3): a cell's result in the fixed shape ([`Output`]) and its exits give
//!   the next cell; a result that does not read is a failure with its reason, never a guess
//!   (R25).
//! - **[`layout`]** (2.3.5, 2.3.1's data): where each cell sits and the points of each line; a
//!   line that jumps a cell goes over the cells (on their right when they are one under the
//!   other, aeb5c r1 L3), never through one. **[`paint`]** (2.3.4): each cell's state and time
//!   in a round and the lines it walked; a cell the round has not reached has no state (aeb5c r2
//!   L5).
//!
//! No clock, no I/O, no platform switch (`crate`'s rules).

use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

/// Which graph: a rulebook of AI Dev Flow, or a schedule of AI Schedule (that plugin has none
/// yet: the core tests' graph is one, 做法 §0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphKind {
    Rulebook,
    Schedule,
}

/// The type of a setting and its limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingType {
    /// One line of text, 1 to this many characters, no control character.
    Text(usize),
    /// A whole number in this range, both ends in.
    Int(i64, i64),
    /// Yes or no.
    Flag,
    /// One or more of these words, none twice.
    Words(&'static [&'static str]),
    /// One or more rule numbers ([`rule_number`]), none twice.
    Rules,
}

/// The most words a setting holds.
pub const SETTING_WORDS_MAX: usize = 20;

/// `R` and 1-3 digits: a rule of DEV-RULES, as a ticket names it.
pub fn rule_number(s: &str) -> bool {
    let digits = s.strip_prefix('R').unwrap_or("");
    (1..=3).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit())
}

/// One setting a kind of cell takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingSpec {
    pub key: &'static str,
    pub ty: SettingType,
}

/// A setting's value as kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Setting {
    Text(String),
    Int(i64),
    Flag(bool),
    /// Read back of a list only: an aibd from before 2.1.5 does not read the cell, and refuses.
    Words(Vec<String>),
}

/// One kind of cell (2.3.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KindSpec {
    pub kind: &'static str,
    /// The tile of [`PALETTE`] it is picked from; `fixed` for the five fixed cells, `custom`
    /// for the person's own (2.4).
    pub palette: &'static str,
    /// One of the five fixed cells of a rulebook (spec 10.1): its key is its kind.
    pub fixed: bool,
    /// A review cell: its failure is the return of spec 12 ([`default_fail`]).
    pub review: bool,
    /// May go into a rulebook.
    pub rulebook: bool,
    /// May go into a schedule.
    pub schedule: bool,
    /// Pushes, pays, sends out or changes a host: an 「問你」 must come before it (2.4 checks;
    /// no kind here does any of these).
    pub needs_ask: bool,
    /// May stop the round when it fails (aeb5c r1 M2).
    pub can_stop: bool,
    pub settings: &'static [SettingSpec],
    /// The word key of its name (four languages in the glossary, R22).
    pub name_key: &'static str,
}

/// The eight cells a person picks from (spec 10.5): AI 做一步, 審查, 問你, 看結果分岔, 刪進待刪,
/// 寫報告, 通知你, 遇事不決.
pub const PALETTE: [&str; 8] = [
    "ai_step", "review", "ask", "branch", "trash", "report", "notify", "unsure",
];
/// A palette tile's name is this and the tile.
pub const PALETTE_NAME_PREFIX: &str = "ui.graph.cell.";
/// The longest text setting.
pub const SETTING_TEXT_MAX: usize = 200;
/// The most times a failed cell is tried again.
pub const RETRY_MAX: u8 = 2;

const NO_SETTINGS: &[SettingSpec] = &[];
const WHAT: &[SettingSpec] = &[SettingSpec {
    key: "what",
    ty: SettingType::Text(SETTING_TEXT_MAX),
}];
/// 問你: its question, and (2.4) the key of the custom cell it guards, put there by aibd only
/// (`dev_flow_custom::guard_cells`; a page's `guard_for` is checked and put right on every edit).
const ASK: &[SettingSpec] = &[
    SettingSpec {
        key: "question",
        ty: SettingType::Text(SETTING_TEXT_MAX),
    },
    SettingSpec {
        key: GUARD_FOR,
        ty: SettingType::Text(CELL_REF_MAX),
    },
];
/// The person's own cell (2.4): the id of the custom cell it runs, its latest version when the
/// step reaches it (做法 r4 §1: the graph keeps the id, never the version).
const CUSTOM: &[SettingSpec] = &[SettingSpec {
    key: CUSTOM_CELL,
    ty: SettingType::Text(CELL_REF_MAX),
}];
/// What AIB checks by itself when a ticket is filed in the cell (2.1.5 §2, §3). 交完成單: the
/// rules it reads the work for.
pub const RULES_CHECKED: &str = "rules_checked";
/// 領任務: the rules a claim names at least.
pub const RULES_LEAST: &str = "rules_least";
/// 審做法, 審成果: whose rules a review names every one of.
pub const RULES_ALL: &str = "rules_all";
/// [`RULES_CHECKED`]: no Python file added or changed.
pub const CHECK_R1: &str = "R1";
/// [`RULES_ALL`]: every rule the claim names.
pub const ALL_OF_CLAIM: &str = "claim";
/// [`RULES_ALL`]: the rules of a page, when the work touches one, the claim naming them or not.
pub const ALL_OF_WEB: &str = "web";
const CHECKED: &[SettingSpec] = &[SettingSpec {
    key: RULES_CHECKED,
    ty: SettingType::Words(&[CHECK_R1]),
}];
const LEAST: &[SettingSpec] = &[SettingSpec {
    key: RULES_LEAST,
    ty: SettingType::Rules,
}];
/// There is no work yet when a plan is reviewed, so nothing is said of a page there.
const ALL_PLAN: &[SettingSpec] = &[SettingSpec {
    key: RULES_ALL,
    ty: SettingType::Words(&[ALL_OF_CLAIM]),
}];
const ALL_WORK: &[SettingSpec] = &[SettingSpec {
    key: RULES_ALL,
    ty: SettingType::Words(&[ALL_OF_CLAIM, ALL_OF_WEB]),
}];
const REPORT: &[SettingSpec] = &[
    SettingSpec {
        key: "title",
        ty: SettingType::Text(SETTING_TEXT_MAX),
    },
    SettingSpec {
        key: "with_time",
        ty: SettingType::Flag,
    },
];
const NOTIFY: &[SettingSpec] = &[SettingSpec {
    key: "words",
    ty: SettingType::Text(SETTING_TEXT_MAX),
}];
const TRASH: &[SettingSpec] = &[
    SettingSpec {
        key: "what",
        ty: SettingType::Text(SETTING_TEXT_MAX),
    },
    SettingSpec {
        key: "keep_days",
        ty: SettingType::Int(1, 30),
    },
];

/// The base every entry of [`CATALOG`] changes.
const BASE: KindSpec = KindSpec {
    kind: "",
    palette: "",
    fixed: false,
    review: false,
    rulebook: false,
    schedule: false,
    needs_ask: false,
    can_stop: true,
    settings: NO_SETTINGS,
    name_key: "",
};

const fn fixed(kind: &'static str, name_key: &'static str) -> KindSpec {
    KindSpec {
        kind,
        palette: "fixed",
        fixed: true,
        rulebook: true,
        name_key,
        ..BASE
    }
}

const fn review(kind: &'static str, name_key: &'static str) -> KindSpec {
    KindSpec {
        kind,
        palette: "review",
        review: true,
        rulebook: true,
        can_stop: false,
        name_key,
        ..BASE
    }
}

/// Every kind of cell. The four reviews are the 審查 tile's (2.1, 2.2); the schedule's start
/// cell (its clock) is AI Schedule's and not here yet.
pub const CATALOG: &[KindSpec] = &[
    KindSpec {
        settings: LEAST,
        ..fixed("claim", "ui.devflow.cell.claim")
    },
    fixed("plan", "ui.devflow.cell.plan"),
    fixed("code", "ui.devflow.cell.code"),
    KindSpec {
        settings: CHECKED,
        ..fixed("hand_in", "ui.devflow.cell.hand_in")
    },
    fixed("lookback", "ui.devflow.cell.lookback"),
    KindSpec {
        settings: ALL_PLAN,
        ..review("review_plan", "ui.devflow.cell.review_plan")
    },
    review("review_self", "ui.devflow.cell.review_self"),
    KindSpec {
        settings: ALL_WORK,
        ..review("review_other", "ui.devflow.cell.review_other")
    },
    review("review_person", "ui.devflow.cell.review_person"),
    KindSpec {
        kind: "ai_step",
        palette: "ai_step",
        schedule: true,
        settings: WHAT,
        name_key: "ui.graph.cell.ai_step",
        ..BASE
    },
    KindSpec {
        kind: "ask",
        palette: "ask",
        rulebook: true,
        schedule: true,
        settings: ASK,
        name_key: "ui.graph.cell.ask",
        ..BASE
    },
    KindSpec {
        kind: "branch",
        palette: "branch",
        schedule: true,
        name_key: "ui.graph.cell.branch",
        ..BASE
    },
    KindSpec {
        kind: "trash",
        palette: "trash",
        schedule: true,
        settings: TRASH,
        name_key: "ui.graph.cell.trash",
        ..BASE
    },
    KindSpec {
        kind: "report",
        palette: "report",
        schedule: true,
        settings: REPORT,
        name_key: "ui.graph.cell.report",
        ..BASE
    },
    KindSpec {
        kind: "notify",
        palette: "notify",
        rulebook: true,
        schedule: true,
        settings: NOTIFY,
        name_key: "ui.graph.cell.notify",
        ..BASE
    },
    // 遇事不決's settings are 2.5's
    KindSpec {
        kind: "unsure",
        palette: "unsure",
        rulebook: true,
        schedule: true,
        name_key: "ui.graph.cell.unsure",
        ..BASE
    },
    // 2.4: the person's own cell, built on AI 做一步; what it declares is its own version's
    // (`ActionClass`), so `needs_ask` stays false here and aibd reads the cell (做法 r4 §1)
    KindSpec {
        kind: "custom",
        palette: "custom",
        rulebook: true,
        schedule: true,
        settings: CUSTOM,
        name_key: "ui.graph.cell.custom",
        ..BASE
    },
];

// ---- what a custom cell declares (FLOW 2.4 做法 r4 §1, spec 10.6) ----

/// A custom cell's setting: the id of the person's cell it runs.
pub const CUSTOM_CELL: &str = "cell";
/// An 問你's setting: the key of the custom cell right after it that it guards (2.4).
pub const GUARD_FOR: &str = "guard_for";
/// The longest [`CUSTOM_CELL`] and [`GUARD_FOR`], in characters (a cell key is 1-40).
pub const CELL_REF_MAX: usize = 40;

/// What a custom cell declares it does (spec 10.6): 推上去 (`push`), 花錢 (`spend`), 對外
/// (`outbound`: publishing, sending out, changing something outside; only reading outside, a site
/// up or a certificate's end, is not, spec 10.5 第 18 版) and 動主機 (`host`). Fixed here, one
/// list: a word that is not one of these is refused (R29). Each declared class puts an 問你 right
/// before the cell (aibd's `guard_cells`); declaring is not being let through (做法 r4 §1, R33).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionClass {
    Push,
    Spend,
    Outbound,
    Host,
}

impl ActionClass {
    /// The four, in the order the page lists them.
    pub const ALL: [ActionClass; 4] = [
        ActionClass::Push,
        ActionClass::Spend,
        ActionClass::Outbound,
        ActionClass::Host,
    ];

    /// The word kept and sent.
    pub fn as_str(self) -> &'static str {
        match self {
            ActionClass::Push => "push",
            ActionClass::Spend => "spend",
            ActionClass::Outbound => "outbound",
            ActionClass::Host => "host",
        }
    }

    /// One of the four words exactly; anything else none.
    pub fn parse(word: &str) -> Option<ActionClass> {
        ActionClass::ALL
            .iter()
            .copied()
            .find(|c| c.as_str() == word)
    }

    /// Its name's word key (four languages in the glossary, R22).
    pub fn word_key(self) -> &'static str {
        match self {
            ActionClass::Push => "ui.devflow.custom.class_push",
            ActionClass::Spend => "ui.devflow.custom.class_spend",
            ActionClass::Outbound => "ui.devflow.custom.class_outbound",
            ActionClass::Host => "ui.devflow.custom.class_host",
        }
    }
}

/// A kind's entry of [`CATALOG`].
pub fn spec(kind: &str) -> Option<&'static KindSpec> {
    CATALOG.iter().find(|k| k.kind == kind)
}

/// Whether a kind may go into `g`.
pub fn allowed(s: &KindSpec, g: GraphKind) -> bool {
    match g {
        GraphKind::Rulebook => s.rulebook,
        GraphKind::Schedule => s.schedule,
    }
}

/// The kinds a graph may take, the catalog's order (the page's left list, 2.3.2).
pub fn kinds_for(g: GraphKind) -> Vec<&'static KindSpec> {
    CATALOG.iter().filter(|k| allowed(k, g)).collect()
}

// ---- exits ----

/// A verdict a result carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Pass,
    Fail,
}

/// When a named result is taken: fixed conditions only, never an expression (2.3.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum When {
    ListEmpty,
    ListNonempty,
    CountAtLeast(u32),
    VerdictIs(Verdict),
}

/// A named result's label: made from its condition (four languages), a word key, or the
/// person's own line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Label {
    Made,
    Key(String),
    Text(String),
}

/// One named result: when, which cell, its label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch {
    pub when: When,
    pub to: String,
    pub label: Label,
}

/// What a failed cell does (spec 10.5): tell the person, try again once or twice, go to a
/// cell, or stop the round (AI Dev Flow: the task stops and waits in 等你).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fail {
    Notify,
    Retry(u8),
    Goto(String),
    Stop,
}

/// A cell's three exits as written; nothing written is the default (done: the next cell;
/// failed: [`default_fail`]).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Exits {
    pub ok: Option<String>,
    pub results: Vec<Branch>,
    pub fail: Option<Fail>,
}

impl Exits {
    /// Nothing written: kept as no `exits` at all, so a version written before 2.3 reads the
    /// same (做法 §1).
    pub fn is_default(&self) -> bool {
        self.ok.is_none() && self.results.is_empty() && self.fail.is_none()
    }
}

/// The word key of a condition's made label.
pub fn when_label_key(w: &When) -> &'static str {
    match w {
        When::ListEmpty => "ui.graph.when.list_empty",
        When::ListNonempty => "ui.graph.when.list_nonempty",
        When::CountAtLeast(_) => "ui.graph.when.count_at_least",
        When::VerdictIs(Verdict::Pass) => "ui.graph.when.verdict_pass",
        When::VerdictIs(Verdict::Fail) => "ui.graph.when.verdict_fail",
    }
}

/// A failure when nothing is written: a review goes back (spec 12, aeb5c r1 M2; 審做法 to 寫做法,
/// the others to 寫程式), any other cell tells the person.
pub fn default_fail(kind: &str) -> Fail {
    match spec(kind) {
        Some(s) if s.review && kind == "review_plan" => Fail::Goto("plan".to_owned()),
        Some(s) if s.review => Fail::Goto("code".to_owned()),
        _ => Fail::Notify,
    }
}

/// The failure in force: as written, else the default.
pub fn fail_of(kind: &str, e: &Exits) -> Fail {
    e.fail.clone().unwrap_or_else(|| default_fail(kind))
}

// ---- the checks ----

/// Why a graph was refused: a 400 with this code (the page says it in four languages).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wrong {
    pub code: &'static str,
    pub message: &'static str,
}

const fn wrong(code: &'static str, message: &'static str) -> Wrong {
    Wrong { code, message }
}

pub const KIND_UNKNOWN: Wrong = wrong("cell_kind_unknown", "a cell's kind is one of the catalog");
pub const NOT_IN_RULEBOOK: Wrong = wrong(
    "kind_not_in_rulebook",
    "this kind of cell does not go into a rulebook",
);
pub const NOT_IN_SCHEDULE: Wrong = wrong(
    "kind_not_in_schedule",
    "this kind of cell does not go into a schedule",
);
pub const SETTING_UNKNOWN: Wrong = wrong(
    "setting_unknown",
    "a cell takes only the settings of its kind",
);
pub const SETTING_BAD: Wrong = wrong(
    "setting_bad",
    "a setting is of its type and within its limits",
);
pub const NO_BRANCH: Wrong = wrong(
    "no_branch_in_rulebook",
    "a rulebook does not branch: no named result, done goes to the next cell",
);
pub const TO_SELF: Wrong = wrong("exit_to_self", "an exit does not go back to its own cell");
pub const TO_START: Wrong = wrong("exit_to_start", "an exit does not go into the start cell");
pub const OUT_OF_RANGE: Wrong = wrong(
    "exit_out_of_range",
    "a failure goes back to the plan or the code, before this cell (a review of the plan: to \
     the plan only)",
);
pub const REVIEW_RETURN: Wrong = wrong(
    "review_fail_is_return",
    "a review that fails goes back to a cell; it does not tell, retry or stop",
);
pub const RETRY_RANGE: Wrong = wrong("retry_out_of_range", "a cell is tried again once or twice");
pub const STOP_NOT_HERE: Wrong = wrong("stop_not_here", "this cell does not stop the round");
pub const NO_SUCH_CELL: Wrong = wrong("exit_to_no_cell", "an exit goes to a cell of the graph");

/// One cell as the checks, the layout and the paint read it.
#[derive(Debug, Clone, Copy)]
pub struct Node<'a> {
    pub key: &'a str,
    pub kind: &'a str,
    pub settings: &'a [(String, Setting)],
    pub exits: &'a Exits,
}

fn text_ok(s: &str, max: usize) -> bool {
    let n = s.chars().count();
    (1..=max).contains(&n) && !s.trim().is_empty() && !s.chars().any(char::is_control)
}

fn words_ok(words: &[String], ok: impl Fn(&str) -> bool) -> bool {
    let once = |(i, w): (usize, &String)| !words[..i].contains(w) && ok(w);
    (1..=SETTING_WORDS_MAX).contains(&words.len()) && words.iter().enumerate().all(once)
}

/// The words a cell's setting `key` holds; none of them when it has no such setting.
pub fn words_of<'a>(settings: &'a [(String, Setting)], key: &str) -> &'a [String] {
    let of = |(k, v): &'a (String, Setting)| match v {
        Setting::Words(w) if k == key => Some(w.as_slice()),
        _ => None,
    };
    settings.iter().find_map(of).unwrap_or_default()
}

/// A kind's settings: each key its kind's, once, of its type and within its limits.
pub fn settings_ok(kind: &str, settings: &[(String, Setting)]) -> Result<(), Wrong> {
    let s = spec(kind).ok_or(KIND_UNKNOWN)?;
    for (i, (k, v)) in settings.iter().enumerate() {
        let Some(want) = s.settings.iter().find(|x| x.key == k) else {
            return Err(SETTING_UNKNOWN);
        };
        if settings[..i].iter().any(|(b, _)| b == k) {
            return Err(SETTING_BAD);
        }
        let fits = match (want.ty, v) {
            (SettingType::Text(max), Setting::Text(t)) => text_ok(t, max),
            (SettingType::Int(lo, hi), Setting::Int(n)) => (lo..=hi).contains(n),
            (SettingType::Flag, Setting::Flag(_)) => true,
            (SettingType::Words(may), Setting::Words(w)) => {
                words_ok(w, |x| may.iter().any(|m| *m == x))
            }
            (SettingType::Rules, Setting::Words(w)) => words_ok(w, rule_number),
            _ => false,
        };
        if !fits {
            return Err(SETTING_BAD);
        }
    }
    Ok(())
}

fn at(nodes: &[Node<'_>], key: &str) -> Option<usize> {
    nodes.iter().position(|n| n.key == key)
}

/// Where a rulebook cell's failure may go (做法 §5, 〔推測〕 §9-5): 寫做法 or 寫程式 before it;
/// 審做法 to 寫做法 only.
fn goto_in_rulebook(nodes: &[Node<'_>], i: usize, to: &str) -> Result<(), Wrong> {
    let me = nodes[i];
    if to == me.key {
        return Err(TO_SELF);
    }
    let Some(j) = at(nodes, to) else {
        return Err(OUT_OF_RANGE);
    };
    if nodes[j].kind == "claim" {
        return Err(TO_START);
    }
    let may: &[&str] = if me.kind == "review_plan" {
        &["plan"]
    } else {
        &["plan", "code"]
    };
    if !may.contains(&nodes[j].kind) || j >= i {
        return Err(OUT_OF_RANGE);
    }
    Ok(())
}

/// A schedule's exit to `to`: a cell of the graph, not itself, not its start (the first).
fn to_in_schedule(nodes: &[Node<'_>], i: usize, to: &str) -> Result<(), Wrong> {
    if to == nodes[i].key {
        return Err(TO_SELF);
    }
    match at(nodes, to) {
        None => Err(NO_SUCH_CELL),
        Some(0) => Err(TO_START),
        Some(_) => Ok(()),
    }
}

/// The exits `e` as cell `i`'s: the rules of `g` (see the module text). [`check`] and
/// [`can_connect`] both ask this.
pub fn exits_ok(nodes: &[Node<'_>], i: usize, e: &Exits, g: GraphKind) -> Result<(), Wrong> {
    let me = nodes.get(i).ok_or(NO_SUCH_CELL)?;
    let s = spec(me.kind).ok_or(KIND_UNKNOWN)?;
    match g {
        GraphKind::Rulebook => {
            if let Some(to) = &e.ok {
                if to == me.key {
                    return Err(TO_SELF);
                }
                if nodes.get(i + 1).map(|n| n.key) != Some(to.as_str()) {
                    return Err(NO_BRANCH);
                }
            }
            if !e.results.is_empty() {
                return Err(NO_BRANCH);
            }
        }
        GraphKind::Schedule => {
            if let Some(to) = &e.ok {
                to_in_schedule(nodes, i, to)?;
            }
            for b in &e.results {
                to_in_schedule(nodes, i, &b.to)?;
            }
        }
    }
    // the default is the kind's own (spec 12's return, or telling the person): never refused,
    // wherever the cell sits; only a failure written is checked
    if e.fail.is_none() {
        return Ok(());
    }
    match (fail_of(me.kind, e), s.review) {
        (Fail::Notify | Fail::Retry(_) | Fail::Stop, true) => Err(REVIEW_RETURN),
        (Fail::Notify, false) => Ok(()),
        (Fail::Retry(n), false) if (1..=RETRY_MAX).contains(&n) => Ok(()),
        (Fail::Retry(_), false) => Err(RETRY_RANGE),
        (Fail::Stop, false) if s.can_stop => Ok(()),
        (Fail::Stop, false) => Err(STOP_NOT_HERE),
        (Fail::Goto(to), _) => match g {
            GraphKind::Rulebook => goto_in_rulebook(nodes, i, &to),
            GraphKind::Schedule => to_in_schedule(nodes, i, &to),
        },
    }
}

/// A graph's cells and exits (2.3.2, 2.3.3, 2.3.5): each kind in the catalog and allowed in
/// `g`, its settings, its exits. The order is part of the rule: the first refusal is the
/// answer.
pub fn check(nodes: &[Node<'_>], g: GraphKind) -> Result<(), Wrong> {
    for n in nodes {
        let s = spec(n.kind).ok_or(KIND_UNKNOWN)?;
        if !allowed(s, g) {
            return Err(match g {
                GraphKind::Rulebook => NOT_IN_RULEBOOK,
                GraphKind::Schedule => NOT_IN_SCHEDULE,
            });
        }
        settings_ok(n.kind, n.settings)?;
    }
    for (i, n) in nodes.iter().enumerate() {
        exits_ok(nodes, i, n.exits, g)?;
    }
    Ok(())
}

/// Which exit is dragged (2.3.8): done, or failed. A named result is a schedule's and is set
/// on its card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitName {
    Ok,
    Fail,
}

/// The exits of `e` with the dragged one going to `to`.
pub fn with_exit(e: &Exits, exit: ExitName, to: &str) -> Exits {
    let mut out = e.clone();
    match exit {
        ExitName::Ok => out.ok = Some(to.to_owned()),
        ExitName::Fail => out.fail = Some(Fail::Goto(to.to_owned())),
    }
    out
}

/// For a drag of `from`'s `exit` (aeb5c r1 L1): every cell of the graph and whether the exit
/// may land on it, with the reason, by [`exits_ok`] itself on the exits it would make. None:
/// no such cell.
pub fn can_connect<'a>(
    nodes: &[Node<'a>],
    g: GraphKind,
    from: &str,
    exit: ExitName,
) -> Option<Vec<(&'a str, Result<(), Wrong>)>> {
    let i = at(nodes, from)?;
    let out = nodes
        .iter()
        .map(|n| {
            let e = with_exit(nodes[i].exits, exit, n.key);
            (n.key, exits_ok(nodes, i, &e, g))
        })
        .collect();
    Some(out)
}

// ---- 2.3.3: a cell's result, and where it goes ----

/// The most items a result lists.
pub const OUTPUT_ITEMS_MAX: usize = 500;
/// The longest field of an item, in characters.
pub const OUTPUT_FIELD_MAX: usize = 200;

/// One item of a result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub what: String,
    pub r#where: String,
    #[serde(default)]
    pub size: Option<u64>,
}

/// A cell's result in the fixed shape (10.5 第一版 2): what it found and, for a review, its
/// verdict. A key it does not know does not read (R25: not a guess).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Output {
    pub items: Vec<Item>,
    #[serde(default)]
    pub verdict: Option<Verdict>,
}

/// A result that read but does not fit: its reason.
pub fn output_ok(o: &Output) -> Result<(), &'static str> {
    if o.items.len() > OUTPUT_ITEMS_MAX {
        return Err("output_too_many");
    }
    let field_ok =
        |s: &str| s.chars().count() <= OUTPUT_FIELD_MAX && !s.chars().any(char::is_control);
    if !o
        .items
        .iter()
        .all(|i| field_ok(&i.what) && field_ok(&i.r#where))
    {
        return Err("output_field");
    }
    Ok(())
}

/// What a cell gave: its result, its own failure, or a result that did not read (the reason).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Got<'a> {
    Done(&'a Output),
    Failed,
    Unread(&'static str),
}

/// Where a cell goes next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// The next cell (done, nothing written).
    Next,
    /// A cell by its key (done to a written cell, or a named result).
    To(String),
    /// The failed exit, and why when the result did not read.
    Fail {
        fail: Fail,
        why: Option<&'static str>,
    },
}

/// Whether `o` meets `w`.
pub fn meets(w: &When, o: &Output) -> bool {
    match w {
        When::ListEmpty => o.items.is_empty(),
        When::ListNonempty => !o.items.is_empty(),
        When::CountAtLeast(n) => o.items.len() >= *n as usize,
        When::VerdictIs(v) => o.verdict == Some(*v),
    }
}

/// The next cell (2.3.3; AI Dev Flow's next step and AI Schedule both ask this): a result that
/// reads and fits takes the first named result it meets, in order, else done; a failure, or a
/// result that does not read or fit, takes `fail` (the failure in force, [`fail_of`]).
pub fn route(got: Got<'_>, exits: &Exits, fail: &Fail) -> Target {
    let out = match got {
        Got::Done(o) => o,
        Got::Failed => {
            return Target::Fail {
                fail: fail.clone(),
                why: None,
            }
        }
        Got::Unread(why) => {
            return Target::Fail {
                fail: fail.clone(),
                why: Some(why),
            }
        }
    };
    if let Err(why) = output_ok(out) {
        return Target::Fail {
            fail: fail.clone(),
            why: Some(why),
        };
    }
    if let Some(b) = exits.results.iter().find(|b| meets(&b.when, out)) {
        return Target::To(b.to.clone());
    }
    match &exits.ok {
        Some(to) => Target::To(to.clone()),
        None => Target::Next,
    }
}

// ---- 2.3.5 and 2.3.1's data: where cells and lines are drawn ----

/// A cell's box.
pub const CELL_W: i64 = 160;
pub const CELL_H: i64 = 56;
/// The grid every snapped place is on, and the three gaps (8 / 16 / 24, 做法 §8).
pub const GRID: i64 = 8;
pub const GAP_S: i64 = 8;
pub const GAP_M: i64 = 16;
pub const GAP_L: i64 = 24;
/// The most cells a saved layout names (2.1's 24 cells, 18992 r1 L1).
pub const LAYOUT_MAX: usize = 24;
/// The largest coordinate a saved layout takes.
pub const COORD_MAX: i64 = 100_000;

/// Snapped (the places worked out every time, never kept) or free (the person's, kept).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Snap,
    Free,
}

/// A cell's top left corner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pos {
    pub key: String,
    pub x: i64,
    pub y: i64,
}

/// A line's kind (2.3.5): done (grey, white once walked), a named result (gold, labelled),
/// failed (red, dashed).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeKind {
    Ok,
    Result,
    Fail,
}

/// One line and its points, the page draws them as they are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edge {
    pub from: String,
    pub to: String,
    pub kind: EdgeKind,
    /// A named result's label.
    pub label: Option<Label>,
    /// A failure tried again this many times (a line back to its own cell).
    pub retry: Option<u8>,
    pub points: Vec<(i64, i64)>,
    pub dashed: bool,
    pub lit: bool,
}

/// What [`layout`] gives the page: the places, the lines, the cells whose failure is the
/// default 「通知你」 (a red dot, no line) or 「停掉這一輪」 (a red mark), and the box of it all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub positions: Vec<Pos>,
    pub edges: Vec<Edge>,
    pub fail_dots: Vec<String>,
    pub stops: Vec<String>,
    pub min: (i64, i64),
    pub max: (i64, i64),
}

/// The snapped places of `n` cells: in a row, or one under the other when `narrow`; every
/// coordinate on [`GRID`], `top` the room left above for lines.
pub fn snap(n: usize, narrow: bool, top: i64) -> Vec<(i64, i64)> {
    (0..n as i64)
        .map(|i| {
            if narrow {
                (GAP_L, top + i * (CELL_H + GAP_L))
            } else {
                (GAP_L + i * (CELL_W + GAP_L), top)
            }
        })
        .collect()
}

/// Saved free places carried to `keys` (aeb5c r1 L2): a key saved keeps its place, a new one
/// takes its snapped place, a key no longer there is dropped.
pub fn carry(saved: &[(String, i64, i64)], keys: &[&str], snapped: &[(i64, i64)]) -> Vec<Pos> {
    keys.iter()
        .enumerate()
        .map(|(i, k)| {
            let (x, y) = saved
                .iter()
                .find(|(s, _, _)| s == k)
                .map(|(_, x, y)| (*x, *y))
                .or_else(|| snapped.get(i).copied())
                .unwrap_or((0, 0));
            Pos {
                key: (*k).to_owned(),
                x,
                y,
            }
        })
        .collect()
}

/// A saved layout a page sends (18992 r1 L1): at most [`LAYOUT_MAX`], each key a cell of this
/// version once, every cell named, each coordinate in `0..=`[`COORD_MAX`].
pub fn layout_ok(keys: &[&str], saved: &[(String, i64, i64)]) -> Result<(), Wrong> {
    if saved.len() > LAYOUT_MAX {
        return Err(wrong("layout_too_big", "a layout names at most 24 cells"));
    }
    for (i, (k, x, y)) in saved.iter().enumerate() {
        if !keys.contains(&k.as_str()) {
            return Err(wrong(
                "layout_key_unknown",
                "a layout names the cells of its version only",
            ));
        }
        if saved[..i].iter().any(|(b, _, _)| b == k) {
            return Err(wrong("layout_key_twice", "a layout names each cell once"));
        }
        if !(0..=COORD_MAX).contains(x) || !(0..=COORD_MAX).contains(y) {
            return Err(wrong(
                "layout_out_of_range",
                "a coordinate is a whole number from 0 to 100000",
            ));
        }
    }
    if keys.iter().any(|k| !saved.iter().any(|(s, _, _)| s == k)) {
        return Err(wrong("layout_key_missing", "a layout names every cell"));
    }
    Ok(())
}

/// The lines of cell `i` before their points: (to, kind, label, retry).
type Want = (String, EdgeKind, Option<Label>, Option<u8>);

fn wants(nodes: &[Node<'_>], i: usize) -> Vec<Want> {
    let n = nodes[i];
    let mut out = Vec::new();
    let next = n
        .exits
        .ok
        .clone()
        .or_else(|| nodes.get(i + 1).map(|x| x.key.to_owned()));
    if let Some(to) = next {
        out.push((to, EdgeKind::Ok, None, None));
    }
    for b in &n.exits.results {
        // a made label is its condition's word key, so the page has nothing to work out
        let label = match &b.label {
            Label::Made => Label::Key(when_label_key(&b.when).to_owned()),
            other => other.clone(),
        };
        out.push((b.to.clone(), EdgeKind::Result, Some(label), None));
    }
    match fail_of(n.kind, n.exits) {
        Fail::Goto(to) => out.push((to, EdgeKind::Fail, None, None)),
        Fail::Retry(r) => out.push((n.key.to_owned(), EdgeKind::Fail, None, Some(r))),
        Fail::Notify | Fail::Stop => {}
    }
    out
}

fn boxes_hit(p: &[(String, i64, i64)], a: (i64, i64), b: (i64, i64)) -> bool {
    p.iter().any(|(_, x, y)| crosses(a, b, (*x, *y)))
}

/// Whether the straight piece `a`-`b` (level or upright) goes inside the box at `at`; touching
/// its edge is not inside (a line starts and ends on a box's edge).
pub fn crosses(a: (i64, i64), b: (i64, i64), at: (i64, i64)) -> bool {
    let (x0, y0, x1, y1) = (at.0, at.1, at.0 + CELL_W, at.1 + CELL_H);
    let (lx, hx) = (a.0.min(b.0), a.0.max(b.0));
    let (ly, hy) = (a.1.min(b.1), a.1.max(b.1));
    if a.1 == b.1 {
        return a.1 > y0 && a.1 < y1 && lx < x1 && hx > x0;
    }
    if a.0 == b.0 {
        return a.0 > x0 && a.0 < x1 && ly < y1 && hy > y0;
    }
    // not level nor upright (never made here): its bounding box against the box
    lx < x1 && hx > x0 && ly < y1 && hy > y0
}

/// The places and lines of a graph (2.3.5): `saved` the free places (none: snapped), `narrow`
/// one under the other, `lit` the walked (from, to) pairs. A line to the cell right after its
/// own is straight; any other goes over the cells (on their right when narrow), each in a lane
/// of its own [`GAP_M`] further out; a retry is a loop back to its own cell.
pub fn layout(
    nodes: &[Node<'_>],
    saved: Option<&[(String, i64, i64)]>,
    narrow: bool,
    lit: &[(String, String)],
) -> Layout {
    let all: Vec<(usize, Want)> = (0..nodes.len())
        .flat_map(|i| wants(nodes, i).into_iter().map(move |w| (i, w)))
        .collect();
    let lanes = all.len() as i64;
    let top = GAP_M * (lanes + 1) + GAP_L;
    let snapped = snap(nodes.len(), narrow, top);
    let keys: Vec<&str> = nodes.iter().map(|n| n.key).collect();
    let positions = carry(saved.unwrap_or(&[]), &keys, &snapped);
    let places: Vec<(String, i64, i64)> = positions
        .iter()
        .map(|p| (p.key.clone(), p.x, p.y))
        .collect();
    let top_y = places.iter().map(|p| p.2).min().unwrap_or(0);
    let right_x = places.iter().map(|p| p.1 + CELL_W).max().unwrap_or(0);
    let mut edges = Vec::new();
    let mut lane = 0;
    for (i, (to, kind, label, retry)) in all {
        let Some(j) = at(nodes, &to) else {
            continue;
        };
        let (fx, fy) = (places[i].1, places[i].2);
        let (tx, ty) = (places[j].1, places[j].2);
        let points = if i == j {
            loop_points(fx, fy, narrow)
        } else {
            let straight = if narrow {
                ((fx + CELL_W / 2, fy + CELL_H), (tx + CELL_W / 2, ty))
            } else {
                ((fx + CELL_W, fy + CELL_H / 2), (tx, ty + CELL_H / 2))
            };
            let level = if narrow {
                straight.0 .0 == straight.1 .0 && straight.1 .1 > straight.0 .1
            } else {
                straight.0 .1 == straight.1 .1 && straight.1 .0 > straight.0 .0
            };
            if j == i + 1 && level && !boxes_hit(&places, straight.0, straight.1) {
                Vec::from([straight.0, straight.1])
            } else {
                lane += 1;
                if narrow {
                    let lx = right_x + GAP_M * lane;
                    let (a, b) = (
                        (fx + CELL_W, fy + CELL_H / 2),
                        (tx + CELL_W, ty + CELL_H / 2),
                    );
                    Vec::from([a, (lx, a.1), (lx, b.1), b])
                } else {
                    let ly = top_y - GAP_M * lane;
                    let (a, b) = ((fx + CELL_W / 2, fy), (tx + CELL_W / 2, ty));
                    Vec::from([a, (a.0, ly), (b.0, ly), b])
                }
            }
        };
        let from = nodes[i].key.to_owned();
        let walked = lit.iter().any(|(a, b)| *a == from && *b == to);
        edges.push(Edge {
            from,
            to,
            kind,
            label,
            retry,
            points,
            dashed: kind == EdgeKind::Fail,
            lit: walked,
        });
    }
    let mut fail_dots = Vec::new();
    let mut stops = Vec::new();
    for n in nodes {
        match fail_of(n.kind, n.exits) {
            Fail::Notify => fail_dots.push(n.key.to_owned()),
            Fail::Stop => stops.push(n.key.to_owned()),
            Fail::Retry(_) | Fail::Goto(_) => {}
        }
    }
    let (min, max) = bounds(&places, &edges);
    Layout {
        positions,
        edges,
        fail_dots,
        stops,
        min,
        max,
    }
}

/// A retry's loop: out of the cell's right side, over its top (narrow: out and back on its
/// right), into its own edge.
fn loop_points(x: i64, y: i64, narrow: bool) -> Vec<(i64, i64)> {
    if narrow {
        let out = x + CELL_W + GAP_M;
        let (a, b) = (y + CELL_H / 4, y + CELL_H * 3 / 4);
        Vec::from([(x + CELL_W, a), (out, a), (out, b), (x + CELL_W, b)])
    } else {
        let (out, up) = (x + CELL_W + GAP_S, y - GAP_M);
        Vec::from([
            (x + CELL_W, y + CELL_H / 2),
            (out, y + CELL_H / 2),
            (out, up),
            (x + CELL_W / 2, up),
            (x + CELL_W / 2, y),
        ])
    }
}

/// The box around every cell and point, a [`GAP_L`] margin outside it.
fn bounds(places: &[(String, i64, i64)], edges: &[Edge]) -> ((i64, i64), (i64, i64)) {
    let mut lo = (i64::MAX, i64::MAX);
    let mut hi = (i64::MIN, i64::MIN);
    let corners = places
        .iter()
        .flat_map(|(_, x, y)| [(*x, *y), (x + CELL_W, y + CELL_H)]);
    let points = edges.iter().flat_map(|e| e.points.iter().copied());
    for (x, y) in corners.chain(points) {
        lo = (lo.0.min(x), lo.1.min(y));
        hi = (hi.0.max(x), hi.1.max(y));
    }
    if lo.0 > hi.0 {
        return ((0, 0), (0, 0));
    }
    ((lo.0 - GAP_L, lo.1 - GAP_L), (hi.0 + GAP_L, hi.1 + GAP_L))
}

// ---- 2.3.4: a round painted ----

/// A cell's state in a round (2.3.4): done (green), running (blue), waiting (gold), failed
/// (red), passed over (grey). A cell the round has not reached has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Done,
    Running,
    Waiting,
    Failed,
    Skipped,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Done => "done",
            State::Running => "running",
            State::Waiting => "waiting",
            State::Failed => "failed",
            State::Skipped => "skipped",
        }
    }
}

/// One step of the round, the cells' keys (oldest first).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Walked<'a> {
    pub from: &'a str,
    pub to: &'a str,
}

/// One span of time at a cell (FLOW 1.3): its length when it ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spent<'a> {
    pub cell: &'a str,
    pub ms: Option<u64>,
}

/// Where the round is: at a cell working, at a cell waiting (for a review, the person), or
/// ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Now<'a> {
    Working(&'a str),
    Waiting(&'a str),
    Ended,
}

/// A cell painted: its state (none: not reached) and its time (none: no span).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Painted {
    pub key: String,
    pub state: Option<State>,
    pub ms: Option<u64>,
}

/// A round painted on a version's cells: each cell, the walked lines, and the keys the round
/// walked that this version does not have (listed under the graph).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paint {
    pub cells: Vec<Painted>,
    pub lit: Vec<(String, String)>,
    pub missing: Vec<String>,
}

/// A round painted (2.3.4, aeb5c r2 L5): the cell it is at is running or waiting; a cell it
/// left is done, or failed when the last time it left it went back; a cell before where it is
/// (or every cell, once it ended) it never walked is passed over; any other cell has no state.
/// Times add up the cell's spans. A step's cells match this version's by key (a fixed cell's
/// key is its kind).
pub fn paint(
    nodes: &[Node<'_>],
    walked: &[Walked<'_>],
    spent: &[Spent<'_>],
    now: Now<'_>,
) -> Paint {
    let here = match now {
        Now::Working(k) | Now::Waiting(k) => at(nodes, k),
        Now::Ended => None,
    };
    let reached = match (now, here) {
        (Now::Ended, _) => nodes.len(),
        (_, Some(h)) => h,
        (_, None) => 0,
    };
    let mut cells = Vec::with_capacity(nodes.len());
    for (i, n) in nodes.iter().enumerate() {
        let left = walked.iter().rev().find(|w| w.from == n.key);
        let state = if Some(i) == here {
            Some(match now {
                Now::Waiting(_) => State::Waiting,
                Now::Working(_) | Now::Ended => State::Running,
            })
        } else if let Some(w) = left {
            let back = at(nodes, w.to).is_some_and(|j| j < i);
            Some(if back { State::Failed } else { State::Done })
        } else if i < reached {
            Some(State::Skipped)
        } else {
            None
        };
        let times: Vec<u64> = spent
            .iter()
            .filter(|s| s.cell == n.key)
            .filter_map(|s| s.ms)
            .collect();
        let ms = if times.is_empty() {
            None
        } else {
            Some(times.iter().sum())
        };
        cells.push(Painted {
            key: n.key.to_owned(),
            state,
            ms,
        });
    }
    let mut lit: Vec<(String, String)> = Vec::new();
    let mut missing: Vec<String> = Vec::new();
    for w in walked {
        for k in [w.from, w.to] {
            if !k.is_empty() && at(nodes, k).is_none() && !missing.iter().any(|m| m == k) {
                missing.push(k.to_owned());
            }
        }
        let pair = (w.from.to_owned(), w.to.to_owned());
        if at(nodes, w.from).is_some() && at(nodes, w.to).is_some() && !lit.contains(&pair) {
            lit.push(pair);
        }
    }
    Paint {
        cells,
        lit,
        missing,
    }
}

// ---- FLOW 2.6 (做法 r2 §2, §3): the shared dry run engine and what changed between versions ----

/// A run's mode (2.6.2): set when the run starts and never changed in it (r2 M1). Kept as
/// `real` / `dry`; another word is none (R25, r2 L1: neither).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunMode {
    Real,
    Dry,
}

impl RunMode {
    pub fn as_str(self) -> &'static str {
        match self {
            RunMode::Real => "real",
            RunMode::Dry => "dry",
        }
    }

    pub fn parse(s: &str) -> Option<RunMode> {
        match s {
            "real" => Some(RunMode::Real),
            "dry" => Some(RunMode::Dry),
            _ => None,
        }
    }
}

/// What one of AIB's own actions would do: what, where, how much (none: not counted).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WouldDo {
    pub what: String,
    pub place: String,
    pub size: Option<i64>,
}

/// What [`act_or_list`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Did<T> {
    /// A real run: the action ran, this is its answer.
    Done(T),
    /// A dry run: nothing ran; this is what would have (the caller keeps it, `dry_records`).
    WouldDo(WouldDo),
}

/// The one way AIB's own actions run (2.6.2 §2): in a dry run `act` is never called and the
/// answer says what it would have done; in a real run it is called. Ready and not joined yet: no
/// action of AIB's own goes through here in this version, since nothing starts a dry run (afb95
/// 2.6 L1). Before AI 排程 starts one: every action of its own goes through here, held by a scan
/// test in aibd and a knife.
pub fn act_or_list<T>(mode: RunMode, would: WouldDo, act: impl FnOnce() -> T) -> Did<T> {
    match mode {
        RunMode::Real => Did::Done(act()),
        RunMode::Dry => Did::WouldDo(would),
    }
}

/// A cell as [`diff`] compares it: its key and, for each part (todo, rules, settings, exits),
/// that part's text as kept (JSON or words). Where it is drawn is not here (r2 N2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellView<'a> {
    pub key: &'a str,
    pub parts: Vec<(&'static str, String)>,
}

/// One change between two versions of a graph (2.6.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Added(String),
    Removed(String),
    /// Its place among the others changed (18992 r1 N1: not in the keys' longest common
    /// subsequence, in both versions).
    Moved(String),
    /// These parts of the cell changed (their names only, never their words).
    Changed(String, Vec<&'static str>),
}

/// The keys in both `a` and `b` that keep their order: their longest common subsequence.
fn kept_order<'a>(a: &[&'a str], b: &[&'a str]) -> Vec<&'a str> {
    let (n, m) = (a.len(), b.len());
    let mut t = alloc::vec![0usize; (n + 1) * (m + 1)];
    let at = |i: usize, j: usize| i * (m + 1) + j;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            t[at(i, j)] = if a[i] == b[j] {
                t[at(i + 1, j + 1)] + 1
            } else {
                t[at(i + 1, j)].max(t[at(i, j + 1)])
            };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < n && j < m {
        if a[i] == b[j] {
            out.push(a[i]);
            i += 1;
            j += 1;
        } else if t[at(i + 1, j)] >= t[at(i, j + 1)] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// What changed from version `a` to version `b` (2.6.3): added, removed, moved (by the longest
/// common subsequence of the keys, 18992 r1 N1) and the parts changed of each cell in both, in
/// `b`'s order then the removed in `a`'s. Same contents saved again: nothing (r2 N2: where a cell
/// is drawn is not a change).
pub fn diff(a: &[CellView<'_>], b: &[CellView<'_>]) -> Vec<Change> {
    let ka: Vec<&str> = a.iter().map(|c| c.key).collect();
    let kb: Vec<&str> = b.iter().map(|c| c.key).collect();
    let kept = kept_order(&ka, &kb);
    let mut out = Vec::new();
    for c in b {
        let Some(old) = a.iter().find(|o| o.key == c.key) else {
            out.push(Change::Added(c.key.to_owned()));
            continue;
        };
        if !kept.contains(&c.key) {
            out.push(Change::Moved(c.key.to_owned()));
        }
        let mut parts: Vec<&'static str> = Vec::new();
        for (name, text) in &c.parts {
            let was = old.parts.iter().find(|(n, _)| n == name).map(|(_, t)| t);
            if was != Some(text) {
                parts.push(*name);
            }
        }
        for (name, _) in &old.parts {
            if !c.parts.iter().any(|(n, _)| n == name) && !parts.contains(name) {
                parts.push(*name);
            }
        }
        if !parts.is_empty() {
            out.push(Change::Changed(c.key.to_owned(), parts));
        }
    }
    for o in a {
        if !kb.contains(&o.key) {
            out.push(Change::Removed(o.key.to_owned()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::format;
    use alloc::string::ToString;
    use alloc::vec;

    /// A cell to build graphs with: key, kind, exits.
    struct C {
        key: String,
        kind: String,
        settings: Vec<(String, Setting)>,
        exits: Exits,
    }

    fn c(key: &str, kind: &str) -> C {
        C {
            key: key.to_string(),
            kind: kind.to_string(),
            settings: Vec::new(),
            exits: Exits::default(),
        }
    }

    fn nodes(cs: &[C]) -> Vec<Node<'_>> {
        cs.iter()
            .map(|x| Node {
                key: &x.key,
                kind: &x.kind,
                settings: &x.settings,
                exits: &x.exits,
            })
            .collect()
    }

    /// 一般開發 (spec 10.1): the five fixed cells, 審做法 after 寫做法, 審成果 after 交完成單.
    fn general() -> Vec<C> {
        vec![
            c("claim", "claim"),
            c("plan", "plan"),
            c("review_plan", "review_plan"),
            c("code", "code"),
            c("hand_in", "hand_in"),
            c("review_other", "review_other"),
            c("lookback", "lookback"),
        ]
    }

    fn rb(cs: &[C]) -> Result<(), Wrong> {
        check(&nodes(cs), GraphKind::Rulebook)
    }

    fn code_of(r: Result<(), Wrong>) -> &'static str {
        match r {
            Ok(()) => "ok",
            Err(w) => w.code,
        }
    }

    fn with_fail(mut cs: Vec<C>, key: &str, f: Fail) -> Vec<C> {
        if let Some(x) = cs.iter_mut().find(|x| x.key == key) {
            x.exits.fail = Some(f);
        }
        cs
    }

    // DGR-C1 (§2) the palette is eight tiles, each with its name key; a rulebook takes 審查, 問你,
    // 通知你, 遇事不決 and the person's own, never 看結果分岔, 刪進待刪, 寫報告 or AI 做一步
    #[test]
    fn the_catalog_puts_each_kind_in_the_graphs_it_goes_into() {
        for p in PALETTE {
            let tile = CATALOG.iter().find(|k| k.palette == p);
            assert!(tile.is_some(), "reason: palette_tile_without_kind {p}");
        }
        let into_rulebook = |k: &str| spec(k).is_some_and(|s| s.rulebook);
        for k in [
            "review_plan",
            "review_other",
            "ask",
            "notify",
            "unsure",
            "custom",
        ] {
            assert!(into_rulebook(k), "reason: not_in_rulebook {k}");
        }
        for k in ["branch", "trash", "report", "ai_step"] {
            assert!(!into_rulebook(k), "reason: in_rulebook {k}");
        }
        for k in ["ai_step", "branch", "trash", "report", "ask", "notify"] {
            let s = spec(k).map(|s| s.schedule);
            assert_eq!(s, Some(true), "reason: not_in_schedule {k}");
        }
        assert!(
            CATALOG.iter().all(|k| !k.needs_ask),
            "reason: needs_ask_before_2_4"
        );
        let mut cs = general();
        cs.insert(2, c("branch_1", "branch"));
        assert_eq!(code_of(rb(&cs)), "kind_not_in_rulebook");
        let mut cs = general();
        cs.insert(2, c("ask_1", "ask"));
        assert_eq!(code_of(rb(&cs)), "ok", "reason: ask_after_plan_refused");
    }

    // DGR-C2 (§2) a setting a kind does not take, or out of its limits, is refused
    #[test]
    fn a_setting_is_its_kinds_and_within_its_limits() {
        for k in CATALOG {
            let extra = vec![("colour".to_string(), Setting::Text("red".to_string()))];
            assert_eq!(
                settings_ok(k.kind, &extra),
                Err(SETTING_UNKNOWN),
                "reason: extra_key_taken {}",
                k.kind
            );
        }
        let ok = vec![("question".to_string(), Setting::Text("go on?".to_string()))];
        assert_eq!(settings_ok("ask", &ok), Ok(()));
        let words = |key: &str, words: &[&str]| {
            let all = words.iter().map(|w| w.to_string()).collect();
            vec![(key.to_string(), Setting::Words(all))]
        };
        for (kind, set) in [
            ("hand_in", words(RULES_CHECKED, &["R1"])),
            ("claim", words(RULES_LEAST, &["R16", "R21"])),
            ("review_plan", words(RULES_ALL, &["claim"])),
            ("review_other", words(RULES_ALL, &["claim", "web"])),
        ] {
            let got = settings_ok(kind, &set);
            assert_eq!(got, Ok(()), "reason: list_refused {kind}");
            let kept = Setting::Words(words_of(&set, &set[0].0).to_vec());
            assert_eq!(kept, set[0].1, "reason: words_not_read {kind}");
            assert!(words_of(&set, "other").is_empty());
        }
        for (kind, set) in [
            ("hand_in", words(RULES_CHECKED, &["R2"])),
            ("hand_in", words(RULES_CHECKED, &[])),
            ("hand_in", words(RULES_CHECKED, &["R1", "R1"])),
            ("claim", words(RULES_LEAST, &["16"])),
            ("review_plan", words(RULES_ALL, &["web"])),
        ] {
            let got = settings_ok(kind, &set);
            assert_eq!(got, Err(SETTING_BAD), "reason: bad_list_taken {kind}");
        }
        let long = vec![("question".to_string(), Setting::Text("x".repeat(201)))];
        assert_eq!(settings_ok("ask", &long), Err(SETTING_BAD));
        let typed = vec![("question".to_string(), Setting::Int(3))];
        assert_eq!(settings_ok("ask", &typed), Err(SETTING_BAD));
        let days = vec![("keep_days".to_string(), Setting::Int(31))];
        assert_eq!(settings_ok("trash", &days), Err(SETTING_BAD));
    }

    // DCU-C1 (2.4 做法 r4 §1, R29) the four classes read back as themselves and nothing else
    // reads; a custom cell takes its cell's id, an 問你 the key it guards
    #[test]
    fn the_four_action_classes_are_the_only_words() {
        for c in ActionClass::ALL {
            assert_eq!(
                ActionClass::parse(c.as_str()),
                Some(c),
                "reason: class_round_trip"
            );
            assert!(c.word_key().starts_with("ui.devflow.custom.class_"));
        }
        for w in ["", "Push", "push ", "mail", "pay", "deploy"] {
            assert_eq!(ActionClass::parse(w), None, "reason: class_word_taken {w}");
        }
        let cell = vec![(CUSTOM_CELL.to_string(), Setting::Text("cc_1".to_string()))];
        assert_eq!(settings_ok("custom", &cell), Ok(()));
        let what = vec![("what".to_string(), Setting::Text("x".to_string()))];
        assert_eq!(settings_ok("custom", &what), Err(SETTING_UNKNOWN));
        let guard = vec![(GUARD_FOR.to_string(), Setting::Text("ssl".to_string()))];
        assert_eq!(settings_ok("ask", &guard), Ok(()));
        let long = vec![(GUARD_FOR.to_string(), Setting::Text("x".repeat(41)))];
        assert_eq!(settings_ok("ask", &long), Err(SETTING_BAD));
    }

    // DGR-C3 (§5, aeb5c r1 M2) the built-in rulebook's two reviews fail back to 寫做法 and 寫程式,
    // and both pass the checks
    #[test]
    fn the_two_reviews_of_general_go_back_to_plan_and_to_code() {
        assert_eq!(default_fail("review_plan"), Fail::Goto("plan".to_string()));
        assert_eq!(default_fail("review_other"), Fail::Goto("code".to_string()));
        assert_eq!(default_fail("code"), Fail::Notify);
        assert_eq!(code_of(rb(&general())), "ok");
    }

    // DGR-C4 (§5) where a failure may go in a rulebook, a refusal each
    #[test]
    fn a_failure_goes_back_only_to_the_plan_or_the_code_before_it() {
        let goto = |k: &str, to: &str| {
            let cs = with_fail(general(), k, Fail::Goto(to.to_string()));
            code_of(rb(&cs))
        };
        assert_eq!(goto("review_plan", "code"), "exit_out_of_range");
        assert_eq!(goto("review_other", "plan"), "ok");
        assert_eq!(goto("review_other", "lookback"), "exit_out_of_range");
        assert_eq!(goto("hand_in", "hand_in"), "exit_to_self");
        assert_eq!(goto("hand_in", "claim"), "exit_to_start");
        assert_eq!(goto("hand_in", "code"), "ok");
        assert_eq!(goto("plan", "code"), "exit_out_of_range");
        assert_eq!(goto("code", "nowhere"), "exit_out_of_range");
        let fail = |k: &str, f: Fail| code_of(rb(&with_fail(general(), k, f)));
        assert_eq!(
            fail("review_other", Fail::Retry(1)),
            "review_fail_is_return"
        );
        assert_eq!(fail("review_other", Fail::Notify), "review_fail_is_return");
        assert_eq!(fail("review_other", Fail::Stop), "review_fail_is_return");
        assert_eq!(fail("code", Fail::Retry(3)), "retry_out_of_range");
        assert_eq!(fail("code", Fail::Retry(2)), "ok");
        assert_eq!(fail("code", Fail::Stop), "ok");
    }

    // DGR-C5 (§3) a rulebook never branches: a named result, or done to another cell, is refused
    #[test]
    fn a_rulebook_has_no_named_result() {
        let mut cs = general();
        cs[3].exits.results.push(Branch {
            when: When::ListEmpty,
            to: "lookback".to_string(),
            label: Label::Made,
        });
        assert_eq!(code_of(rb(&cs)), "no_branch_in_rulebook");
        let mut cs = general();
        cs[3].exits.ok = Some("lookback".to_string());
        assert_eq!(code_of(rb(&cs)), "no_branch_in_rulebook");
        let mut cs = general();
        cs[3].exits.ok = Some("hand_in".to_string());
        assert_eq!(code_of(rb(&cs)), "ok", "reason: next_written_refused");
    }

    /// A schedule (the core tests' graph, 做法 §0): AI 做一步, 看結果分岔 to a report or a trash.
    fn schedule() -> Vec<C> {
        let mut b = c("split", "branch");
        b.exits.results = vec![
            Branch {
                when: When::ListEmpty,
                to: "report".to_string(),
                label: Label::Made,
            },
            Branch {
                when: When::CountAtLeast(5),
                to: "trash".to_string(),
                label: Label::Text("many".to_string()),
            },
            Branch {
                when: When::ListNonempty,
                to: "notify".to_string(),
                label: Label::Made,
            },
        ];
        vec![
            c("step", "ai_step"),
            b,
            c("trash", "trash"),
            c("notify", "notify"),
            c("report", "report"),
        ]
    }

    fn out(n: usize) -> Output {
        Output {
            items: (0..n)
                .map(|i| Item {
                    what: format!("f{i}"),
                    r#where: "a/b".to_string(),
                    size: None,
                })
                .collect(),
            verdict: None,
        }
    }

    // DGR-C6 (§3) the first named result met, in order; none met: done; a failure or a result
    // that does not read: the failed exit and why, never done
    #[test]
    fn route_takes_the_first_result_met_and_fails_what_does_not_read() {
        let cs = schedule();
        assert_eq!(code_of(check(&nodes(&cs), GraphKind::Schedule)), "ok");
        let e = &cs[1].exits;
        let f = Fail::Notify;
        assert_eq!(
            route(Got::Done(&out(0)), e, &f),
            Target::To("report".to_string())
        );
        assert_eq!(
            route(Got::Done(&out(3)), e, &f),
            Target::To("notify".to_string())
        );
        // 7 meets count_at_least(5) and list_nonempty: the first in order
        assert_eq!(
            route(Got::Done(&out(7)), e, &f),
            Target::To("trash".to_string())
        );
        let none = Exits {
            results: vec![Branch {
                when: When::CountAtLeast(5),
                to: "trash".to_string(),
                label: Label::Made,
            }],
            ..Exits::default()
        };
        assert_eq!(route(Got::Done(&out(3)), &none, &f), Target::Next);
        let bad = Target::Fail {
            fail: Fail::Notify,
            why: Some("not_json"),
        };
        assert_eq!(route(Got::Unread("not_json"), e, &f), bad);
        let mut ctl = out(1);
        ctl.items[0].what = "a\u{7}b".to_string();
        let field = Target::Fail {
            fail: Fail::Notify,
            why: Some("output_field"),
        };
        assert_eq!(route(Got::Done(&ctl), e, &f), field);
        let failed = Target::Fail {
            fail: Fail::Notify,
            why: None,
        };
        assert_eq!(route(Got::Failed, e, &f), failed);
        assert_eq!(output_ok(&out(501)), Err("output_too_many"));
    }

    // DGR-C7 (§3) a result with a key the shape does not have does not read
    #[test]
    fn a_result_with_an_unknown_key_does_not_read() {
        let good = r#"{"items":[{"what":"x","where":"y"}],"verdict":"pass"}"#;
        let o: Result<Output, _> = serde_json::from_str(good);
        assert!(o.is_ok(), "reason: fixed_shape_not_read");
        let extra = r#"{"items":[],"guess":true}"#;
        assert!(serde_json::from_str::<Output>(extra).is_err());
    }

    // DGR-C8 (§7, aeb5c r1 L1) can_connect answers each cell as the checks answer the exits it
    // would make
    #[test]
    fn can_connect_is_the_checks_answer_for_every_cell() {
        let cs = general();
        let ns = nodes(&cs);
        let table = can_connect(&ns, GraphKind::Rulebook, "review_other", ExitName::Fail);
        let table = table.unwrap_or_default();
        assert_eq!(table.len(), cs.len());
        for (k, got) in &table {
            let e = with_exit(&cs[5].exits, ExitName::Fail, k);
            assert_eq!(
                *got,
                exits_ok(&ns, 5, &e, GraphKind::Rulebook),
                "reason: differs {k}"
            );
        }
        let ok: Vec<&str> = table.iter().filter(|x| x.1.is_ok()).map(|x| x.0).collect();
        assert_eq!(ok, vec!["plan", "code"]);
        let to = |k: &str| table.iter().find(|x| x.0 == k).map(|x| code_of(x.1));
        assert_eq!(to("lookback"), Some("exit_out_of_range"));
        assert_eq!(to("review_other"), Some("exit_to_self"));
        assert_eq!(to("claim"), Some("exit_to_start"));
        assert!(can_connect(&ns, GraphKind::Rulebook, "nope", ExitName::Ok).is_none());
    }

    /// A small fixed-seed xorshift (18992 r1 N1): the same graphs every run.
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }

        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }
    }

    /// A random schedule of 2 to 12 cells: done, named results and failures to any cell.
    fn random_graph(r: &mut Rng) -> Vec<C> {
        let n = 2 + r.below(11);
        let mut cs: Vec<C> = (0..n).map(|i| c(&format!("c{i}"), "branch")).collect();
        for x in cs.iter_mut() {
            if r.below(3) == 0 {
                x.exits.ok = Some(format!("c{}", 1 + r.below(n - 1)));
            }
            for _ in 0..r.below(3) {
                x.exits.results.push(Branch {
                    when: When::ListEmpty,
                    to: format!("c{}", 1 + r.below(n - 1)),
                    label: Label::Made,
                });
            }
            x.exits.fail = match r.below(4) {
                0 => Some(Fail::Goto(format!("c{}", r.below(n)))),
                1 => Some(Fail::Retry(1)),
                _ => None,
            };
        }
        cs
    }

    // DGR-C9 (§5, aeb5c r1 L3, 18992 r1 N1) no piece of any line goes inside a cell's box, in a
    // row and one under the other, on 50 graphs of a fixed seed
    #[test]
    fn no_line_goes_through_a_cell_in_either_direction() {
        const SEED: u64 = 0x2303_9ad0_7000_0050;
        let mut r = Rng(SEED);
        for g in 0..50 {
            let cs = random_graph(&mut r);
            let ns = nodes(&cs);
            for narrow in [false, true] {
                let l = layout(&ns, None, narrow, &[]);
                for e in &l.edges {
                    for w in e.points.windows(2) {
                        for p in &l.positions {
                            let hit = crosses(w[0], w[1], (p.x, p.y));
                            assert!(
                                !hit,
                                "reason: line_through_cell seed {SEED:#x} graph {g} narrow \
                                 {narrow} {}->{} through {}",
                                e.from, e.to, p.key
                            );
                        }
                    }
                }
            }
        }
    }

    // DGR-C10 (§8) a snapped layout is the same every time and on the grid; a saved layout keeps
    // each cell's place, a new cell takes its snapped place
    #[test]
    fn snapped_places_are_on_the_grid_and_saved_ones_are_carried() {
        let cs = general();
        let ns = nodes(&cs);
        for narrow in [false, true] {
            let a = layout(&ns, None, narrow, &[]);
            let b = layout(&ns, None, narrow, &[]);
            assert_eq!(a, b, "reason: snap_not_the_same");
            for p in &a.positions {
                assert!(
                    p.x % GRID == 0 && p.y % GRID == 0,
                    "reason: off_grid {}",
                    p.key
                );
            }
        }
        let snapped = layout(&ns, None, false, &[]);
        let saved: Vec<(String, i64, i64)> = snapped
            .positions
            .iter()
            .map(|p| (p.key.clone(), p.x + 3, p.y + 5))
            .collect();
        let mut more = general();
        more.insert(4, c("ask_1", "ask"));
        let ns2 = nodes(&more);
        let carried = layout(&ns2, Some(&saved), false, &[]);
        for (k, x, y) in &saved {
            let p = carried.positions.iter().find(|p| &p.key == k);
            assert_eq!(p.map(|p| (p.x, p.y)), Some((*x, *y)), "reason: moved {k}");
        }
        let fresh = layout(&ns2, None, false, &[]);
        let at_snap = |l: &Layout| l.positions.iter().find(|p| p.key == "ask_1").map(|p| p.x);
        assert_eq!(
            at_snap(&carried),
            at_snap(&fresh),
            "reason: new_cell_not_snapped"
        );
    }

    // DGR-C11 (§5) only the default failure: no line and a red dot; a review's return is a red
    // dashed line; a retry a loop back to its own cell
    #[test]
    fn the_default_failure_is_a_dot_and_any_other_a_line() {
        let cs = with_fail(general(), "hand_in", Fail::Retry(2));
        let l = layout(&nodes(&cs), None, false, &[]);
        assert!(l.fail_dots.contains(&"code".to_string()), "reason: no_dot");
        let fails: Vec<&Edge> = l
            .edges
            .iter()
            .filter(|e| e.kind == EdgeKind::Fail)
            .collect();
        assert!(fails.iter().all(|e| e.dashed), "reason: fail_not_dashed");
        let back = |f: &str, t: &str| fails.iter().any(|e| e.from == f && e.to == t);
        assert!(back("review_plan", "plan") && back("review_other", "code"));
        assert!(fails
            .iter()
            .any(|e| e.from == "hand_in" && e.retry == Some(2)));
        assert!(
            !fails.iter().any(|e| e.from == "code"),
            "reason: default_drawn"
        );
    }

    // DGR-C12 (§4, aeb5c r2 L5) a round at 寫程式 under a version with 問你 after it: 寫程式 runs,
    // the cells before it are done, 問你 has no state; walked lines lit, the rest not
    #[test]
    fn paint_gives_a_state_only_to_cells_the_round_reached() {
        let mut cs = general();
        cs.insert(4, c("ask_1", "ask"));
        let ns = nodes(&cs);
        let walked = [
            Walked {
                from: "claim",
                to: "plan",
            },
            Walked {
                from: "plan",
                to: "review_plan",
            },
            Walked {
                from: "review_plan",
                to: "code",
            },
        ];
        let spent = [
            Spent {
                cell: "plan",
                ms: Some(60_000),
            },
            Spent {
                cell: "plan",
                ms: Some(30_000),
            },
            Spent {
                cell: "code",
                ms: None,
            },
        ];
        let p = paint(&ns, &walked, &spent, Now::Working("code"));
        let st = |k: &str| p.cells.iter().find(|c| c.key == k).and_then(|c| c.state);
        assert_eq!(st("code"), Some(State::Running));
        assert_eq!(st("plan"), Some(State::Done));
        assert_eq!(st("ask_1"), None, "reason: not_reached_has_a_state");
        for k in ["hand_in", "review_other", "lookback"] {
            assert_eq!(st(k), None, "reason: not_reached_has_a_state {k}");
        }
        let ms = |k: &str| p.cells.iter().find(|c| c.key == k).and_then(|c| c.ms);
        assert_eq!(ms("plan"), Some(90_000));
        assert_eq!(ms("code"), None);
        let l = layout(&ns, None, false, &p.lit);
        let lit = |f: &str, t: &str| l.edges.iter().any(|e| e.from == f && e.to == t && e.lit);
        assert!(lit("claim", "plan") && lit("review_plan", "code"));
        assert!(!lit("code", "ask_1"), "reason: unwalked_lit");
    }

    // DGR-C13 (§4) a review that sent the round back is red; a cell passed over grey; a cell the
    // round walked that this version has not is listed
    #[test]
    fn paint_marks_a_send_back_and_lists_cells_the_version_has_not() {
        let cs = general();
        let ns = nodes(&cs);
        let walked = [
            Walked {
                from: "claim",
                to: "plan",
            },
            Walked {
                from: "plan",
                to: "code",
            },
            Walked {
                from: "code",
                to: "hand_in",
            },
            Walked {
                from: "hand_in",
                to: "review_self",
            },
            Walked {
                from: "review_self",
                to: "review_other",
            },
            Walked {
                from: "review_other",
                to: "code",
            },
        ];
        let p = paint(&ns, &walked, &[], Now::Working("code"));
        let st = |k: &str| p.cells.iter().find(|c| c.key == k).and_then(|c| c.state);
        assert_eq!(st("review_other"), Some(State::Failed));
        assert_eq!(st("review_plan"), Some(State::Skipped));
        assert_eq!(p.missing, vec!["review_self".to_string()]);
        let ended = paint(&ns, &walked, &[], Now::Ended);
        let st = |k: &str| {
            ended
                .cells
                .iter()
                .find(|c| c.key == k)
                .and_then(|c| c.state)
        };
        assert_eq!(st("lookback"), Some(State::Skipped));
    }

    // DGR-C14 (18992 r1 L1) a saved layout names this version's cells once each, in range
    #[test]
    fn a_saved_layout_is_checked() {
        let keys = ["claim", "plan"];
        let p = |k: &str, x: i64| (k.to_string(), x, 8);
        assert_eq!(layout_ok(&keys, &[p("claim", 0), p("plan", 8)]), Ok(()));
        let code = |v: &[(String, i64, i64)]| code_of(layout_ok(&keys, v));
        assert_eq!(code(&[p("claim", 0), p("ghost", 8)]), "layout_key_unknown");
        assert_eq!(code(&[p("claim", 0), p("claim", 8)]), "layout_key_twice");
        assert_eq!(code(&[p("claim", 0)]), "layout_key_missing");
        assert_eq!(code(&[p("claim", -1), p("plan", 8)]), "layout_out_of_range");
        assert_eq!(
            code(&[p("claim", 100_001), p("plan", 8)]),
            "layout_out_of_range"
        );
    }

    // ---- FLOW 2.6 ----

    fn view<'a>(key: &'a str, todo: &str, exits: &str) -> CellView<'a> {
        CellView {
            key,
            parts: alloc::vec![("todo", todo.to_owned()), ("exits", exits.to_owned())],
        }
    }

    // DDY-C1 (2.6 §2) a dry run never calls the action and says what it would do; a real one
    // calls it
    #[test]
    fn a_dry_run_lists_and_a_real_one_acts() {
        let would = || WouldDo {
            what: "a.log".to_owned(),
            place: "/w".to_owned(),
            size: Some(3),
        };
        let mut called = 0;
        let dry = act_or_list(RunMode::Dry, would(), || {
            called += 1;
        });
        assert_eq!(dry, Did::WouldDo(would()));
        assert_eq!(called, 0, "reason: dry_run_acted");
        let real = act_or_list(RunMode::Real, would(), || 7);
        assert_eq!(real, Did::Done(7));
        assert_eq!(RunMode::parse("dry"), Some(RunMode::Dry));
        assert_eq!(RunMode::parse(RunMode::Real.as_str()), Some(RunMode::Real));
        assert_eq!(RunMode::parse("Real"), None, "reason: a_mode_guessed");
    }

    // DDY-C2 (2.6 §3; 18992 r1 N1, r2 N2) a cell put after plan is one added and nothing moved;
    // a todo changed is one changed (todo); review dragged before code is moved; exits are
    // compared; the same saved again is nothing
    #[test]
    fn a_diff_names_added_moved_and_changed_by_their_parts() {
        let a = [
            view("claim", "c", "{}"),
            view("plan", "p", "{}"),
            view("code", "w", "{}"),
            view("review", "r", "{}"),
        ];
        let b = [
            view("claim", "c", "{}"),
            view("plan", "p", "{}"),
            view("ask", "?", "{}"),
            view("code", "w", "{}"),
            view("review", "r", "{}"),
        ];
        assert_eq!(diff(&a, &b), [Change::Added("ask".to_owned())]);
        assert!(diff(&a, &a).is_empty(), "reason: same_is_a_change");
        let mut c = a.clone();
        c[2] = view("code", "w2", "{}");
        assert_eq!(
            diff(&a, &c),
            [Change::Changed("code".to_owned(), alloc::vec!["todo"])]
        );
        let d = [a[0].clone(), a[1].clone(), a[3].clone(), a[2].clone()];
        let moved = diff(&a, &d);
        assert_eq!(moved.len(), 1, "reason: one_move_is_many {moved:?}");
        assert!(matches!(&moved[0], Change::Moved(_)));
        let mut e = a.clone();
        e[3] = view("review", "r", "{\"fail\":\"stop\"}");
        assert_eq!(
            diff(&a, &e),
            [Change::Changed("review".to_owned(), alloc::vec!["exits"])]
        );
        let f = [a[0].clone(), a[1].clone(), a[3].clone()];
        assert_eq!(diff(&a, &f), [Change::Removed("code".to_owned())]);
    }
}
