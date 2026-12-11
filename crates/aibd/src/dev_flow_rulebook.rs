//! AI Dev Flow's rulebooks, the pure half (FLOW 2.1 做法 r2; 18992 r1 L1-L4 N1, aeb5c r2 L1-L2):
//! what a rulebook's cells may be, and the words the AI reads at a cell. No database, no clock,
//! no platform call: `crate::dev_flow_api` reads and writes, this decides (18992 r1).
//!
//! **What may be sent** ([`check`]): a cell's kind is one of [`KINDS`]; whether it is fixed is
//! its kind's ([`is_fixed`]), never a word of the page (a `fixed` key is not taken at all, R29).
//! The five fixed kinds are there once each, in the built-in order; a fixed cell's key is its
//! kind; keys are `[a-z0-9_]{1,40}` (they go into a URL and an event, 18992 L4) and each is
//! used once; a key keeps its kind from the version before; a review cell sits after 寫做法 and
//! before 回頭看. At most [`CELLS_MAX`] cells, [`LINES_MAX`] lines a list, and
//! [`CELLS_JSON_MAX`] bytes of the cells as kept (18992 L3: the kept bytes, a built-in line by
//! its key, never the words in one language or another). A line is a built-in sentence by its
//! word key (`{key}`) or the person's own words (`{text}`, 1-[`LINE_MAX`] characters, no control
//! or direction character), never both (aeb5c r1 M1).
//!
//! **What the AI reads** ([`compose`]): one function for the page's preview and the step's words
//! (R33): the cell's name, what to do, this cell's rules, then every cell's `every` rules and the
//! two every step keeps, all in the project's `ai_lang` (a `{key}` line in that language, a
//! `{text}` line as typed). The page never makes these words itself (aeb5c r1 L1). Only the
//! rulebook's words go in (R32).
//!
//! The words of the built-in sentences are [`WORDS`] here, four languages each (R22), the same
//! as `docs/i18n/GLOSSARY-aib2.json` has them (`tests::every_word_is_in_the_glossary_as_here`).

use aib_store::flow::{Cell, Line, Rule, Scope};
use serde::Deserialize;
use serde_json::Value;

pub use aib_store::flow::{BUILTIN_GENERAL, RULEBOOK_GENERAL};

/// Every kind a cell may be (2.1; 2.4 adds the person's own).
pub const KINDS: [&str; 8] = [
    "claim",
    "plan",
    "review_plan",
    "code",
    "hand_in",
    "review_self",
    "review_other",
    "lookback",
];
/// The fixed kinds, in the order every rulebook keeps them (spec 10.1, 10.2).
pub const FIXED_ORDER: [&str; 5] = ["claim", "plan", "code", "hand_in", "lookback"];
/// The most cells a rulebook has.
pub const CELLS_MAX: usize = 24;
/// The most lines in a cell's to-do, and in its rules.
pub const LINES_MAX: usize = 20;
/// The longest line, in characters.
pub const LINE_MAX: usize = 200;
/// The most bytes of the cells as kept (`cells_json`).
pub const CELLS_JSON_MAX: usize = 16 * 1024;
/// The longest cell key, in bytes.
pub const KEY_MAX: usize = 40;

/// The four languages, in [`WORDS`]' order (the workspace's `aib.ws.lang` codes).
pub const LANGS: [&str; 4] = ["zh-TW", "en", "ja", "ko"];
/// The AI's language when a project never set one.
pub const AI_LANG_DEFAULT: &str = "zh-TW";

/// The word keys the composed words are framed with.
pub const LABEL_TODO: &str = "ui.devflow.rule.label.todo";
pub const LABEL_THIS: &str = "ui.devflow.rule.label.this";
pub const LABEL_EVERY: &str = "ui.devflow.rule.label.every";
/// The two rules every step keeps (spec 10.1).
pub const ALWAYS: [&str; 2] = [
    "ui.devflow.rule.always.guess",
    "ui.devflow.rule.always.ask_delete",
];
/// A cell kind's name is this and the kind.
pub const CELL_NAME_PREFIX: &str = "ui.devflow.cell.";

/// A word key and its words in [`LANGS`]' order.
pub type Word = (&'static str, [&'static str; 4]);

/// The words of the built-in rulebook, its cells' names and the frame of the composed words.
pub const WORDS: &[Word] = &[
    ("ui.devflow.rulebook.general", ["一般開發", "General development", "一般開発", "일반 개발"]),
    ("ui.devflow.cell.claim", ["領任務", "Claim the task", "タスクを受け取る", "작업 받기"]),
    ("ui.devflow.cell.plan", ["寫做法", "Write the plan", "やり方を書く", "방법 쓰기"]),
    ("ui.devflow.cell.review_plan", ["審做法", "Review the plan", "やり方のレビュー", "방법 검토"]),
    ("ui.devflow.cell.code", ["寫程式", "Write the code", "コードを書く", "코드 쓰기"]),
    (
        "ui.devflow.cell.hand_in",
        ["交完成單", "Hand in the done report", "完了票を出す", "완료표 내기"],
    ),
    ("ui.devflow.cell.review_self", ["自查", "Self-check", "セルフチェック", "자체 점검"]),
    (
        "ui.devflow.cell.review_other",
        [
            "審成果(另一個 AI)",
            "Review the result (another AI)",
            "成果のレビュー(別の AI)",
            "결과 검토(다른 AI)",
        ],
    ),
    ("ui.devflow.cell.lookback", ["回頭看", "Look back", "振り返る", "돌아보기"]),
    ("ui.devflow.rule.label.todo", ["要做的事", "What to do", "やること", "할 일"]),
    (
        "ui.devflow.rule.label.this",
        ["這一步的規章", "Rules of this step", "このステップの規則", "이 단계의 규칙"],
    ),
    (
        "ui.devflow.rule.label.every",
        ["每一步都要守", "Keep at every step", "すべてのステップで守る", "모든 단계에서 지킨다"],
    ),
    (
        "ui.devflow.rule.always.guess",
        [
            "不確定的寫「推測」",
            "Mark what you are not sure of as \"guess\"",
            "確かでないことには「推測」と書く",
            "확실하지 않은 것은 「추측」이라고 쓴다",
        ],
    ),
    (
        "ui.devflow.rule.always.ask_delete",
        [
            "刪除東西之前先問你",
            "Ask the person before deleting anything",
            "何かを削除する前に本人に聞く",
            "무엇이든 지우기 전에 본인에게 묻는다",
        ],
    ),
    (
        "ui.devflow.rule.claim.todo1",
        ["讀原話", "Read the original words", "元の言葉を読む", "원래 말을 읽는다"],
    ),
    (
        "ui.devflow.rule.claim.todo2",
        ["讀怎麼試", "Read how to test", "試し方を読む", "시험 방법을 읽는다"],
    ),
    (
        "ui.devflow.rule.claim.todo3",
        ["讀要守的規章", "Read the rules to keep", "守る規則を読む", "지킬 규칙을 읽는다"],
    ),
    (
        "ui.devflow.rule.claim.rule1",
        [
            "原話看不懂就先問,不要猜",
            "If the original words are unclear, ask first; do not guess",
            "元の言葉が分からなければ先に聞く。推測で進めない",
            "원래 말을 이해할 수 없으면 먼저 묻고, 추측하지 않는다",
        ],
    ),
    (
        "ui.devflow.rule.plan.todo1",
        [
            "說明打算怎麼做、列出會改的檔",
            "Say how you plan to do it and list the files you will change",
            "どう進めるかを説明し、変更するファイルを挙げる",
            "어떻게 할지 설명하고 바꿀 파일을 적는다",
        ],
    ),
    (
        "ui.devflow.rule.plan.todo2",
        [
            "小項目的第一個任務寫整個小項目的做法;後面的任務只寫和它不同的地方",
            "The first task of a small item writes the plan of the whole small item; later tasks \
             write only what differs",
            "小項目の最初のタスクは小項目全体のやり方を書き、後のタスクは違う点だけを書く",
            "소항목의 첫 작업은 소항목 전체의 방법을 쓰고, 뒤의 작업은 다른 점만 쓴다",
        ],
    ),
    (
        "ui.devflow.rule.plan.rule1",
        ["不超過十行", "No more than ten lines", "十行以内", "열 줄을 넘지 않는다"],
    ),
    (
        "ui.devflow.rule.review_plan.todo1",
        [
            "先看「怎麼試」對不對:原話有沒有漏、做壞了看不看得出來",
            "First check \"how to test\": is anything of the original words missing, and would \
             broken work show?",
            "まず「試し方」が正しいかを見る:元の言葉に漏れはないか、壊れたら分かるか",
            "먼저 「시험 방법」이 맞는지 본다: 원래 말에서 빠진 것은 없는지, 잘못되면 드러나는지",
        ],
    ),
    (
        "ui.devflow.rule.review_plan.todo2",
        [
            "再看做法有沒有照原話、有沒有更簡單的做法",
            "Then check that the plan follows the original words, and whether there is a simpler \
             way",
            "次に、やり方が元の言葉どおりか、もっと簡単なやり方はないかを見る",
            "다음으로 방법이 원래 말을 따르는지, 더 간단한 방법은 없는지 본다",
        ],
    ),
    (
        "ui.devflow.rule.review_plan.rule1",
        [
            "要寫出哪裡不對,不能只寫不好",
            "Write what is wrong, not only that it is not good",
            "どこが違うかを書く。「良くない」だけでは不可",
            "어디가 틀렸는지 쓴다. 「좋지 않다」만 쓰면 안 된다",
        ],
    ),
    (
        "ui.devflow.rule.code.todo1",
        [
            "照做法寫、只做這個任務",
            "Write it as planned and do only this task",
            "やり方どおりに書き、このタスクだけを行う",
            "방법대로 쓰고 이 작업만 한다",
        ],
    ),
    (
        "ui.devflow.rule.code.rule1",
        [
            "不改別的 AI 正在改的檔",
            "Do not change a file another AI is changing",
            "他の AI が変更中のファイルは変えない",
            "다른 AI가 바꾸고 있는 파일은 바꾸지 않는다",
        ],
    ),
    (
        "ui.devflow.rule.code.rule2",
        [
            "順手看到的問題只記下,不順便改",
            "A problem you happen to see: note it, do not fix it on the way",
            "ついでに見つけた問題は書き留めるだけで、ついでに直さない",
            "하다가 본 문제는 적어 두기만 하고 덤으로 고치지 않는다",
        ],
    ),
    (
        "ui.devflow.rule.hand_in.todo1",
        [
            "寫改了什麼、附試的結果",
            "Write what changed and attach what the tests showed",
            "何を変えたかを書き、試した結果を付ける",
            "무엇을 바꿨는지 쓰고 시험 결과를 붙인다",
        ],
    ),
    (
        "ui.devflow.rule.hand_in.rule1",
        [
            "沒試過的要寫沒試",
            "What you did not test, say it was not tested",
            "試していないものは「試していない」と書く",
            "시험하지 않은 것은 시험하지 않았다고 쓴다",
        ],
    ),
    (
        "ui.devflow.rule.review_other.todo1",
        [
            "整個小項目試一次、和原話對一次",
            "Test the whole small item once and check it against the original words once",
            "小項目全体を一度試し、元の言葉と一度照らし合わせる",
            "소항목 전체를 한 번 시험하고 원래 말과 한 번 대조한다",
        ],
    ),
    (
        "ui.devflow.rule.review_other.rule1",
        [
            "作者不審自己",
            "The author does not review their own work",
            "作者は自分の作業をレビューしない",
            "작성자는 자기 작업을 검토하지 않는다",
        ],
    ),
    (
        "ui.devflow.rule.lookback.todo1",
        ["算完成度", "Work out how complete it is", "完成度を数える", "완성도를 계산한다"],
    ),
    (
        "ui.devflow.rule.lookback.todo2",
        [
            "看別的 AI 進度",
            "Look at the other AIs' progress",
            "他の AI の進み具合を見る",
            "다른 AI의 진행을 본다",
        ],
    ),
    (
        "ui.devflow.rule.lookback.todo3",
        ["讀完訊息", "Read every message", "メッセージを読み終える", "메시지를 다 읽는다"],
    ),
    (
        "ui.devflow.rule.lookback.rule1",
        [
            "有新訊息先處理再領下一個",
            "New messages first, then claim the next task",
            "新しいメッセージがあれば先に処理してから次を受け取る",
            "새 메시지가 있으면 먼저 처리하고 다음 것을 받는다",
        ],
    ),
];

/// A language of [`LANGS`]: its place there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lang(usize);

impl Lang {
    /// One of the four codes, exactly; anything else none (aeb5c r2 L2).
    pub fn parse(code: &str) -> Option<Lang> {
        LANGS.iter().position(|l| *l == code).map(Lang)
    }

    pub fn as_str(self) -> &'static str {
        LANGS.get(self.0).copied().unwrap_or(AI_LANG_DEFAULT)
    }
}

/// A word key's four words.
pub fn words(key: &str) -> Option<&'static [&'static str; 4]> {
    WORDS.iter().find(|(k, _)| *k == key).map(|(_, w)| w)
}

/// A word key's word in `lang`.
pub fn word(key: &str, lang: Lang) -> Option<&'static str> {
    words(key).and_then(|w| w.get(lang.0).copied())
}

/// Whether `kind` is a fixed cell's: decided by the kind alone, never by what the page sends
/// (aeb5c r1 M2).
pub fn is_fixed(kind: &str) -> bool {
    FIXED_ORDER.contains(&kind)
}

/// Whether `kind` is a review cell's (any known kind that is not fixed).
pub fn is_review(kind: &str) -> bool {
    KINDS.contains(&kind) && !is_fixed(kind)
}

/// No review cell at all: 「AI 做偏了不會被退回」 (spec 10.2).
pub fn no_review(cells: &[Cell]) -> bool {
    !cells.iter().any(|c| is_review(&c.kind))
}

/// Why cells were refused: a 400 with this code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wrong {
    pub code: &'static str,
    pub message: &'static str,
}

const fn wrong(code: &'static str, message: &'static str) -> Wrong {
    Wrong { code, message }
}

const MOVED: Wrong = wrong(
    "fixed_cell_moved",
    "the five fixed cells are there once each, in their order, and keep their kind",
);
const TOO_BIG: Wrong = wrong(
    "rulebook_too_big",
    "a rulebook has at most 24 cells, 20 lines a list and 16 KiB of cells",
);

/// A cell key: `[a-z0-9_]{1,40}` (18992 L4).
pub fn key_reads(key: &str) -> bool {
    (1..=KEY_MAX).contains(&key.len())
        && key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// A line of the person's: 1-[`LINE_MAX`] characters, not blank, no control or direction
/// character.
fn text_ok(s: &str) -> bool {
    let odd = |c: char| c.is_control() || aib_plugin::info::is_direction_control(c);
    (1..=LINE_MAX).contains(&s.chars().count()) && !s.trim().is_empty() && !s.chars().any(odd)
}

fn line_ok(l: &Line) -> Result<(), Wrong> {
    match l {
        Line::Key(k) if words(k).is_some() => Ok(()),
        Line::Key(_) => Err(wrong("word_unknown", "a line's key is a built-in sentence's")),
        Line::Text(t) if text_ok(t) => Ok(()),
        Line::Text(_) => Err(wrong(
            "line_text",
            "a line is 1-200 characters, no control or direction character",
        )),
    }
}

/// Each cell on its own: its kind, its key, its lines.
fn cell_ok(c: &Cell) -> Result<(), Wrong> {
    if !KINDS.contains(&c.kind.as_str()) {
        return Err(wrong("cell_kind_unknown", "a cell's kind is one of the eight"));
    }
    if !key_reads(&c.key) || (is_fixed(&c.kind) && c.key != c.kind) {
        return Err(wrong(
            "cell_key_does_not_read",
            "a cell's key is [a-z0-9_]{1,40}; a fixed cell's key is its kind",
        ));
    }
    if c.todo.len() > LINES_MAX || c.rules.len() > LINES_MAX {
        return Err(TOO_BIG);
    }
    for l in c.todo.iter().chain(c.rules.iter().map(|r| &r.line)) {
        line_ok(l)?;
    }
    Ok(())
}

/// Each fixed kind once.
fn fixed_once(cells: &[Cell]) -> Result<(), Wrong> {
    for k in FIXED_ORDER.iter().filter(|k| is_fixed(k)) {
        if cells.iter().filter(|c| c.kind == *k).count() != 1 {
            return Err(MOVED);
        }
    }
    Ok(())
}

/// The fixed kinds in the built-in order.
fn fixed_in_order(cells: &[Cell]) -> Result<(), Wrong> {
    let places: Vec<usize> = FIXED_ORDER
        .iter()
        .filter(|k| is_fixed(k))
        .filter_map(|k| cells.iter().position(|c| c.kind == *k))
        .collect();
    if places.windows(2).any(|w| w[0] >= w[1]) {
        return Err(MOVED);
    }
    Ok(())
}

fn keys_once(cells: &[Cell]) -> Result<(), Wrong> {
    for (i, c) in cells.iter().enumerate() {
        if cells[..i].iter().any(|b| b.key == c.key) {
            return Err(wrong("cell_key_twice", "each cell's key is used once"));
        }
    }
    Ok(())
}

/// A key keeps its kind from the version before.
fn kinds_kept(cells: &[Cell], before: &[Cell]) -> Result<(), Wrong> {
    for c in cells {
        if before.iter().any(|b| b.key == c.key && b.kind != c.kind) {
            return Err(MOVED);
        }
    }
    Ok(())
}

/// Review cells between 寫做法 and 回頭看 (spec 10.2).
fn reviews_in_range(cells: &[Cell]) -> Result<(), Wrong> {
    let at = |k: &str| cells.iter().position(|c| c.kind == k);
    let (Some(plan), Some(last)) = (at("plan"), at("lookback")) else {
        return Err(MOVED);
    };
    for (i, c) in cells.iter().enumerate() {
        if is_review(&c.kind) && (i < plan || i > last) {
            return Err(wrong(
                "review_out_of_range",
                "a review cell sits after the plan and before the look back",
            ));
        }
    }
    Ok(())
}

/// The cells a page sent, checked against the version they change (see the module text). The
/// order of the checks is part of the rule: each refusal is its own code.
pub fn check(cells: &[Cell], before: &[Cell]) -> Result<(), Wrong> {
    if cells.len() > CELLS_MAX || aib_store::flow::cells_json(cells).len() > CELLS_JSON_MAX {
        return Err(TOO_BIG);
    }
    for c in cells {
        cell_ok(c)?;
    }
    fixed_once(cells)?;
    fixed_in_order(cells)?;
    keys_once(cells)?;
    kinds_kept(cells, before)?;
    reviews_in_range(cells)
}

// ---- the body's cells (R29: a key not named here is 400 unknown_field) ----

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CellIn {
    key: String,
    kind: String,
    #[serde(default)]
    todo: Vec<LineIn>,
    #[serde(default)]
    rules: Vec<RuleIn>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LineIn {
    #[serde(default)]
    key: Option<String>,
    #[serde(default)]
    text: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleIn {
    #[serde(default)]
    key: Option<String>,
    #[serde(default)]
    text: Option<String>,
    scope: String,
}

fn line_in(key: Option<String>, text: Option<String>) -> Result<Line, Wrong> {
    match (key, text) {
        (Some(k), None) => Ok(Line::Key(k)),
        (None, Some(t)) => Ok(Line::Text(t)),
        _ => Err(wrong(
            "line_key_or_text",
            "a line is {key} or {text}, exactly one of the two",
        )),
    }
}

/// `cells` of an edit as cells: a key no cell, line or rule takes is `unknown_field` (a cell's
/// `fixed` among them, aeb5c r2 L1); any other shape `cells_do_not_read`; a scope not `this` or
/// `every` `rule_scope_unknown`.
pub fn cells_of_body(v: &Value) -> Result<Vec<Cell>, Wrong> {
    let read: Vec<CellIn> = serde_json::from_value(v.clone()).map_err(|e| {
        if e.to_string().starts_with("unknown field") {
            wrong("unknown_field", "a cell takes key, kind, todo, rules only")
        } else {
            wrong("cells_do_not_read", "cells is a list of {key, kind, todo, rules}")
        }
    })?;
    let mut out = Vec::with_capacity(read.len());
    for c in read {
        let todo = c
            .todo
            .into_iter()
            .map(|l| line_in(l.key, l.text))
            .collect::<Result<Vec<_>, _>>()?;
        let mut rules = Vec::with_capacity(c.rules.len());
        for r in c.rules {
            let Some(scope) = Scope::parse(&r.scope) else {
                return Err(wrong("rule_scope_unknown", "a rule's scope is this or every"));
            };
            rules.push(Rule {
                line: line_in(r.key, r.text)?,
                scope,
            });
        }
        out.push(Cell {
            key: c.key,
            kind: c.kind,
            todo,
            rules,
        });
    }
    Ok(out)
}

// ---- the words the AI reads (R33: the preview and the step both call this) ----

fn line_words(l: &Line, lang: Lang) -> Option<String> {
    match l {
        Line::Key(k) => word(k, lang).map(str::to_owned),
        Line::Text(t) => Some(t.clone()),
    }
}

fn list(out: &mut String, head: &str, lines: &[String]) {
    if lines.is_empty() {
        return;
    }
    out.push_str(head);
    out.push(':');
    for l in lines {
        out.push_str("\n- ");
        out.push_str(l);
    }
    out.push('\n');
}

/// The words the AI reads at the cell `key` of `cells`, in `lang`: none when there is no such
/// cell, or a word key has no words (the caller refuses, R25: never a guessed word).
pub fn compose(cells: &[Cell], key: &str, lang: Lang) -> Option<String> {
    let cell = cells.iter().find(|c| c.key == key)?;
    let name = word(&format!("{CELL_NAME_PREFIX}{}", cell.kind), lang)?;
    let todo = cell
        .todo
        .iter()
        .map(|l| line_words(l, lang))
        .collect::<Option<Vec<_>>>()?;
    let this = cell
        .rules
        .iter()
        .filter(|r| r.scope == Scope::This)
        .map(|r| line_words(&r.line, lang))
        .collect::<Option<Vec<_>>>()?;
    let mut every = cells
        .iter()
        .flat_map(|c| c.rules.iter())
        .filter(|r| r.scope == Scope::Every)
        .map(|r| line_words(&r.line, lang))
        .collect::<Option<Vec<_>>>()?;
    for k in ALWAYS {
        every.push(word(k, lang)?.to_owned());
    }
    let mut out = format!("【{name}】\n");
    list(&mut out, word(LABEL_TODO, lang)?, &todo);
    list(&mut out, word(LABEL_THIS, lang)?, &this);
    list(&mut out, word(LABEL_EVERY, lang)?, &every);
    Some(out.trim_end().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use aib_store::flow::builtin_cells;

    fn general() -> Vec<Cell> {
        builtin_cells(BUILTIN_GENERAL)
    }

    fn zh() -> Lang {
        Lang::parse("zh-TW").expect("zh-TW")
    }

    /// 2.1 §1: 一般開發 is the five fixed cells and 審做法, 審成果(另一個 AI) in spec 10.1's order,
    /// and it checks as a rulebook.
    #[test]
    fn general_is_the_five_fixed_cells_and_two_reviews_in_order() {
        let kinds: Vec<String> = general().into_iter().map(|c| c.kind).collect();
        assert_eq!(
            kinds,
            ["claim", "plan", "review_plan", "code", "hand_in", "review_other", "lookback"],
            "reason: not_spec_10_1"
        );
        assert_eq!(check(&general(), &general()), Ok(()), "reason: builtin_refused");
        assert!(!no_review(&general()), "reason: general_has_no_review");
    }

    /// R22: every word key the built-in rulebook and the composed words use has its four words.
    #[test]
    fn every_builtin_key_has_four_words() {
        let mut keys: Vec<String> = Vec::new();
        for c in general() {
            keys.push(format!("{CELL_NAME_PREFIX}{}", c.kind));
            for l in c.todo.iter().chain(c.rules.iter().map(|r| &r.line)) {
                if let Line::Key(k) = l {
                    keys.push(k.clone());
                }
            }
        }
        keys.extend([LABEL_TODO, LABEL_THIS, LABEL_EVERY].map(str::to_owned));
        keys.extend(ALWAYS.map(str::to_owned));
        keys.push(aib_store::flow::GENERAL_NAME_KEY.to_owned());
        for k in KINDS {
            keys.push(format!("{CELL_NAME_PREFIX}{k}"));
        }
        for k in keys {
            let w = words(&k).unwrap_or_else(|| panic!("reason: no_words {k}"));
            assert!(w.iter().all(|x| !x.trim().is_empty()), "reason: empty_word {k}");
        }
    }

    /// R22: [`WORDS`] and `docs/i18n/GLOSSARY-aib2.json` say the same, key by key.
    #[test]
    fn every_word_is_in_the_glossary_as_here() {
        let doc = include_str!("../../../docs/i18n/GLOSSARY-aib2.json");
        let v: Value = serde_json::from_str(doc).expect("reason: glossary_not_json");
        let terms = v["terms"].as_array().expect("reason: no_terms");
        for (key, w) in WORDS {
            let t = terms
                .iter()
                .find(|t| t["key"] == *key)
                .unwrap_or_else(|| panic!("reason: not_in_glossary {key}"));
            for (i, l) in LANGS.iter().enumerate() {
                assert_eq!(t[*l], w[i], "reason: glossary_differs {key} {l}");
            }
        }
    }

    /// A line is {key} or {text}; a key no shape takes is unknown_field; a scope is this or
    /// every.
    #[test]
    fn a_line_is_key_or_text_and_a_cell_takes_no_other_key() {
        let both = serde_json::json!([{ "key": "claim", "kind": "claim",
            "todo": [{ "key": "ui.devflow.rule.claim.todo1", "text": "x" }] }]);
        let r = cells_of_body(&both).map(drop);
        assert_eq!(r.map_err(|w| w.code), Err("line_key_or_text"));
        let neither = serde_json::json!([{ "key": "claim", "kind": "claim", "todo": [{}] }]);
        let r = cells_of_body(&neither).map(drop);
        assert_eq!(r.map_err(|w| w.code), Err("line_key_or_text"));
        let scope = serde_json::json!([{ "key": "claim", "kind": "claim",
            "rules": [{ "text": "x", "scope": "all" }] }]);
        let r = cells_of_body(&scope).map(drop);
        assert_eq!(r.map_err(|w| w.code), Err("rule_scope_unknown"));
        let odd = serde_json::json!([{ "key": "claim", "kind": "claim", "colour": "red" }]);
        let r = cells_of_body(&odd).map(drop);
        assert_eq!(r.map_err(|w| w.code), Err("unknown_field"));
    }

    /// The words: the cell's own to-do and rules, every cell's `every` rules, the two always;
    /// a {text} line as typed in any language, a {key} line in the language asked.
    #[test]
    fn the_words_are_the_cells_and_every_steps_rules_in_one_language() {
        let mut cells = general();
        cells[0].rules.push(Rule {
            line: Line::Text("always say hello".into()),
            scope: Scope::Every,
        });
        let code = compose(&cells, "code", zh()).expect("reason: no_words");
        assert!(code.starts_with("【寫程式】"), "{code}");
        assert!(code.contains("照做法寫、只做這個任務"), "{code}");
        assert!(code.contains("不改別的 AI 正在改的檔"), "{code}");
        assert!(code.contains("always say hello"), "reason: every_rule_missing");
        assert!(code.contains("刪除東西之前先問你"), "reason: always_missing");
        assert!(!code.contains("讀原話"), "reason: another_cells_todo");
        let en = Lang::parse("en").expect("en");
        let code_en = compose(&cells, "code", en).expect("reason: no_words");
        assert!(code_en.contains("Write it as planned"), "{code_en}");
        assert!(code_en.contains("always say hello"));
        assert!(compose(&cells, "nowhere", zh()).is_none());
        assert_eq!(Lang::parse("fr"), None, "reason: fifth_language");
        assert_eq!(Lang::parse("zh-tw"), None, "reason: code_not_exact");
    }
}
