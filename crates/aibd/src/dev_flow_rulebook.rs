//! AI Dev Flow's rulebooks, the pure half (FLOW 2.1 做法 r2; 18992 r1 L1-L4 N1, aeb5c r2 L1-L2):
//! what a rulebook's cells may be, and the words the AI reads at a cell. No database, no clock,
//! no platform call: `crate::dev_flow_api` reads and writes, this decides (18992 r1).
//!
//! **What may be sent** ([`check`]): a cell's kind is one of `aib_core::graph::CATALOG` (FLOW
//! 2.3: the nine of [`KINDS`] and 問你, 通知你, 遇事不決, the person's own); whether it is fixed is
//! its kind's ([`is_fixed`]), never a word of the page (a `fixed` key is not taken at all, R29).
//! Last, the cells as a graph ([`crate::dev_flow_graph::rulebook_ok`], 2.3.2-2.3.5): a kind a
//! rulebook takes, its settings, its exits (no named result, a failure where 10.2 allows it).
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
//! (2.1 做法 §2): the cell name, what to do, this cell's rules, then every cell's `every`
//! rules and the two every step keeps, all in the project's `ai_lang` (a `{key}` line in that
//! language, a `{text}` line as typed). The page never makes these words itself (aeb5c r1
//! L1). Only the rulebook's words go in (R32).
//!
//! The words of the built-in sentences are [`WORDS`] here, four languages each (R22), the same
//! as `docs/i18n/GLOSSARY-aib2.json` has them (`tests::every_word_is_in_the_glossary_as_here`).

use aib_core::graph::{words_of, ALL_OF_CLAIM, RULES_ALL, RULES_CHECKED, RULES_LEAST};
use aib_store::flow::custom::{guarded_at, KIND_ASK, KIND_CUSTOM};
use aib_store::flow::layers::Layers;
use aib_store::flow::{
    BackfillRow, Cell, ItemRow, Line, Row8, Rule, RulebookRow, Scope, Snapshot, TicketRow,
};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;

pub use aib_store::flow::{BUILTIN_GENERAL, RULEBOOK_GENERAL};

/// Every kind a cell may be (2.1; 2.2 adds 你審, `review_person`; 2.4 the person's own).
pub const KINDS: [&str; 9] = [
    "claim",
    "plan",
    "review_plan",
    "code",
    "hand_in",
    "review_self",
    "review_other",
    "review_person",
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
/// The frame of a task's own added rules (2.2 §3).
pub const LABEL_EXTRA: &str = "ui.devflow.rule.label.extra";
/// The frame of what AIB checks by itself at a cell (2.1.5 §2, §3).
pub const LABEL_CHECK: &str = "ui.devflow.rule.label.check";
/// The words of one such check are this and its name.
const CHECK_PREFIX: &str = "ui.devflow.rule.check.";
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
    (
        "ui.devflow.rulebook.general",
        ["一般開發", "General development", "一般開発", "일반 개발"],
    ),
    (
        "ui.devflow.rulebook.fast",
        ["快速通道", "Fast lane", "高速レーン", "빠른 길"],
    ),
    (
        "ui.devflow.rulebook.strict",
        ["嚴格", "Strict", "厳格", "엄격"],
    ),
    (
        "ui.devflow.cell.claim",
        ["領任務", "Claim the task", "タスクを受け取る", "작업 받기"],
    ),
    (
        "ui.devflow.cell.plan",
        ["寫做法", "Write the plan", "やり方を書く", "방법 쓰기"],
    ),
    (
        "ui.devflow.cell.review_plan",
        ["審做法", "Review the plan", "やり方のレビュー", "방법 검토"],
    ),
    (
        "ui.devflow.cell.code",
        ["寫程式", "Write the code", "コードを書く", "코드 쓰기"],
    ),
    (
        "ui.devflow.cell.hand_in",
        [
            "交完成單",
            "Hand in the done report",
            "完了票を出す",
            "완료표 내기",
        ],
    ),
    (
        "ui.devflow.cell.review_self",
        ["自查", "Self-check", "セルフチェック", "자체 점검"],
    ),
    (
        "ui.devflow.cell.review_other",
        [
            "審成果(另一個 AI)",
            "Review the result (another AI)",
            "成果のレビュー(別の AI)",
            "결과 검토(다른 AI)",
        ],
    ),
    (
        "ui.devflow.cell.review_person",
        ["你審", "Your review", "あなたのレビュー", "당신의 검토"],
    ),
    (
        "ui.devflow.cell.lookback",
        ["回頭看", "Look back", "振り返る", "돌아보기"],
    ),
    (
        "ui.devflow.rule.label.todo",
        ["要做的事", "What to do", "やること", "할 일"],
    ),
    (
        "ui.devflow.rule.label.this",
        [
            "這一步的規章",
            "Rules of this step",
            "このステップの規則",
            "이 단계의 규칙",
        ],
    ),
    (
        "ui.devflow.rule.label.every",
        [
            "每一步都要守",
            "Keep at every step",
            "すべてのステップで守る",
            "모든 단계에서 지킨다",
        ],
    ),
    (
        "ui.devflow.rule.label.extra",
        [
            "這個任務另外要守",
            "This task also keeps",
            "このタスクで追加で守る",
            "이 작업에서 따로 지킨다",
        ],
    ),
    (
        "ui.devflow.rule.label.check",
        [
            "這一格 AIB 會自己查，不合就不收",
            "AIB checks this here by itself, and refuses what does not fit",
            "このマスでは AIB が自分で調べ、合わなければ受け取りません",
            "이 칸에서는 AIB가 직접 확인하고 맞지 않으면 받지 않는다",
        ],
    ),
    (
        "ui.devflow.rule.check.R1",
        [
            "新增或改過的 Python 檔（.py、.pyw、.pyi，或第一行叫 Python 跑的）不收：改用 Rust 寫，或拿掉，commit 之後再交",
            "No Python file added or changed (.py, .pyw, .pyi, or a first line that runs Python): \
             write it in Rust or take it out, commit, then hand in",
            "追加・変更した Python ファイル（.py、.pyw、.pyi、または 1 行目で Python を呼ぶもの）は受け取りません：Rust \
             で書くか取り除き、commit してから提出します",
            "추가하거나 바꾼 Python 파일(.py, .pyw, .pyi 또는 첫 줄이 Python을 부르는 것)은 받지 않는다: Rust로 쓰거나 빼고, \
             commit한 뒤 제출한다",
        ],
    ),
    (
        "ui.devflow.rule.check.least",
        [
            "領取單的 rules 至少有：{rules}",
            "The claim's rules have at least: {rules}",
            "受け取り票の rules に少なくとも次を入れます：{rules}",
            "수령표의 rules에는 적어도 다음이 있어야 한다: {rules}",
        ],
    ),
    (
        "ui.devflow.rule.check.claim",
        [
            "重審單的 rules 要有領取單寫的每一條",
            "The review's rules have every rule the claim names",
            "レビュー票の rules に、受け取り票に書かれたすべての番号を入れます",
            "검토표의 rules에는 수령표에 적힌 번호가 모두 있어야 한다",
        ],
    ),
    (
        "ui.devflow.rule.check.not_yet",
        [
            "程式還沒寫、現在核不了的，改寫在 rules_not_yet",
            "What cannot be checked before there is code goes in rules_not_yet instead",
            "コードがまだなく今は確認できないものは、代わりに rules_not_yet に書きます",
            "아직 코드가 없어 지금 확인할 수 없는 것은 대신 rules_not_yet에 적는다",
        ],
    ),
    (
        "ui.devflow.rule.check.web",
        [
            "這次改到 apps/web/ 的檔，rules 再加 R19、R22、R23",
            "If the work touches apps/web/, the rules also have R19, R22, R23",
            "今回 apps/web/ のファイルを変えた場合は、rules に R19、R22、R23 も加えます",
            "이번에 apps/web/ 파일을 바꿨다면 rules에 R19, R22, R23도 넣는다",
        ],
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
        [
            "讀原話",
            "Read the original words",
            "元の言葉を読む",
            "원래 말을 읽는다",
        ],
    ),
    (
        "ui.devflow.rule.claim.todo2",
        [
            "讀怎麼試",
            "Read how to test",
            "試し方を読む",
            "시험 방법을 읽는다",
        ],
    ),
    (
        "ui.devflow.rule.claim.todo3",
        [
            "讀要守的規章",
            "Read the rules to keep",
            "守る規則を読む",
            "지킬 규칙을 읽는다",
        ],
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
        [
            "不超過十行",
            "No more than ten lines",
            "十行以内",
            "열 줄을 넘지 않는다",
        ],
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
        "ui.devflow.rule.review_self.todo1",
        [
            "照怎麼試逐行自己再試一次",
            "Test it again yourself, line by line of how to test",
            "試し方を一行ずつ自分でもう一度試す",
            "시험 방법을 한 줄씩 직접 다시 시험한다",
        ],
    ),
    (
        "ui.devflow.rule.review_self.rule1",
        [
            "沒過的寫出哪一行",
            "Name the line that failed",
            "通らなかった行を書く",
            "통과하지 못한 줄을 적는다",
        ],
    ),
    (
        "ui.devflow.rule.review_person.todo1",
        [
            "等你看過整個小項目再往下",
            "Wait until you have looked at the whole small item",
            "あなたが小項目全体を見るまで待つ",
            "당신이 소항목 전체를 볼 때까지 기다린다",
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
        [
            "算完成度",
            "Work out how complete it is",
            "完成度を数える",
            "완성도를 계산한다",
        ],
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
        [
            "讀完訊息",
            "Read every message",
            "メッセージを読み終える",
            "메시지를 다 읽는다",
        ],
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
    // FLOW 2.3.2: the catalog's cells and the made labels of a named result (four each, R22)
    (
        "ui.graph.cell.ai_step",
        ["AI 做一步", "AI step", "AI の一歩", "AI 한 단계"],
    ),
    (
        "ui.graph.cell.review",
        ["審查", "Review", "レビュー", "검토"],
    ),
    (
        "ui.graph.cell.ask",
        ["問你", "Ask you", "あなたに聞く", "당신에게 묻기"],
    ),
    (
        "ui.graph.cell.branch",
        [
            "看結果分岔",
            "Branch on the result",
            "結果で分岐",
            "결과로 분기",
        ],
    ),
    (
        "ui.graph.cell.trash",
        [
            "刪進待刪",
            "Move to trash",
            "ゴミ箱へ移す",
            "휴지통으로 옮기기",
        ],
    ),
    (
        "ui.graph.cell.report",
        ["寫報告", "Write a report", "レポートを書く", "보고서 쓰기"],
    ),
    (
        "ui.graph.cell.notify",
        ["通知你", "Tell you", "あなたに知らせる", "당신에게 알리기"],
    ),
    (
        "ui.graph.cell.unsure",
        ["遇事不決", "When unsure", "迷ったとき", "망설일 때"],
    ),
    (
        "ui.graph.cell.custom",
        ["自訂格子", "Your own cell", "自分のマス", "직접 만든 칸"],
    ),
    (
        "ui.graph.when.list_empty",
        [
            "清單是空的",
            "The list is empty",
            "リストが空",
            "목록이 비어 있음",
        ],
    ),
    (
        "ui.graph.when.list_nonempty",
        [
            "清單有東西",
            "The list has items",
            "リストに項目がある",
            "목록에 항목이 있음",
        ],
    ),
    (
        "ui.graph.when.count_at_least",
        ["至少 N 項", "At least N items", "N 件以上", "N개 이상"],
    ),
    (
        "ui.graph.when.verdict_pass",
        ["審查通過", "Review passed", "レビュー合格", "검토 통과"],
    ),
    (
        "ui.graph.when.verdict_fail",
        ["審查沒過", "Review failed", "レビュー不合格", "검토 불합격"],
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

    /// The one of a word's four in this language.
    pub fn of(self, words: &[&'static str; 4]) -> &'static str {
        words.get(self.0).copied().unwrap_or_default()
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
    words(key).map(|w| lang.of(w))
}

/// Whether `kind` is a fixed cell's: decided by the kind alone, never by what the page sends
/// (aeb5c r1 M2).
pub fn is_fixed(kind: &str) -> bool {
    FIXED_ORDER.contains(&kind)
}

/// Whether `kind` is a review cell's (the catalog's 審查 kinds, FLOW 2.3.2).
pub fn is_review(kind: &str) -> bool {
    aib_core::graph::spec(kind).is_some_and(|s| s.review)
}

/// A kind's name key (the catalog's; FLOW 2.3.2).
pub fn kind_name_key(kind: &str) -> String {
    match aib_core::graph::spec(kind) {
        Some(s) => s.name_key.to_owned(),
        None => format!("{CELL_NAME_PREFIX}{kind}"),
    }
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

/// FLOW 2.3: a setting that is not text, a whole number or true/false.
const SETTING_BAD: Wrong = wrong(
    "setting_bad",
    "a setting is text, a whole number or true/false",
);
/// FLOW 2.3 (R29): exits with a key or a kind of exit the graph does not have.
const EXIT_UNKNOWN: Wrong = wrong(
    "exit_unknown",
    "exits are ok, results and fail, of the kinds the graph has",
);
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
pub fn text_ok(s: &str) -> bool {
    let odd = |c: char| c.is_control() || aib_plugin::info::is_direction_control(c);
    (1..=LINE_MAX).contains(&s.chars().count()) && !s.trim().is_empty() && !s.chars().any(odd)
}

fn line_ok(l: &Line) -> Result<(), Wrong> {
    match l {
        Line::Key(k) if words(k).is_some() => Ok(()),
        Line::Key(_) => Err(wrong(
            "word_unknown",
            "a line's key is a built-in sentence's",
        )),
        Line::Text(t) if text_ok(t) => Ok(()),
        Line::Text(_) => Err(wrong(
            "line_text",
            "a line is 1-200 characters, no control or direction character",
        )),
    }
}

/// Each cell on its own: its kind, its key, its lines.
fn cell_ok(c: &Cell) -> Result<(), Wrong> {
    if aib_core::graph::spec(&c.kind).is_none() {
        return Err(wrong(
            "cell_kind_unknown",
            "a cell's kind is one of the kinds the graph catalog has",
        ));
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
    reviews_in_range(cells)?;
    // FLOW 2.3: the same check can-connect asks (aeb5c r1 L1)
    crate::dev_flow_graph::rulebook_ok(cells).map_err(|w| wrong(w.code, w.message))
}

/// Whether the step machine goes by a written failure of a `kind` cell (2.3.5): a review's, which
/// fails by its 重審單 or the person's 不對. A fixed cell has no row that says it failed, so its
/// written failure would be kept and never followed. An edit, can-connect and the graph's answer
/// all ask this one; the page only draws it.
pub fn exit_joined(kind: &str) -> bool {
    aib_core::graph::spec(kind).is_some_and(|s| s.review)
}

/// [`exit_joined`] said as a refusal.
pub const EXIT_NOT_JOINED: Wrong = Wrong {
    code: "exit_not_joined",
    message: "the flow does not follow this cell's written failure yet; only the default is taken",
};

/// Whether the person's own cell at `i` sits where the flow stops at it (2.4.4 §1): after 寫做法
/// and before 寫程式, or after 交完成單 and before the first review of the small item there, 回頭看
/// when there is none. Between 寫程式 and 交完成單 a done is past it at once; after that review
/// the small item goes as one, and nothing says which task would work it.
fn own_cell_fits(cells: &[Cell], i: usize) -> bool {
    let at = |k: &str| cells.iter().position(|c| c.kind == k);
    let (Some(plan), Some(code), Some(hand)) = (at("plan"), at("code"), at("hand_in")) else {
        return false;
    };
    let ends = |c: &Cell| after_hand_in(&c.kind) || c.kind == "lookback";
    let tail = cells.get(hand + 1..).unwrap_or_default();
    let end = tail.iter().position(ends).map(|n| hand + 1 + n);
    (plan < i && i < code) || (hand < i && end.is_some_and(|e| i < e))
}

/// What the step machine does not do yet is refused when it is sent, never kept and walked past
/// (18992 2.3 M2, L1; R25): a kind it does not stop at, the person's own cell where it does not
/// stop at one (2.4.4 §1), an 問你 that guards none, and a fixed cell's failure other than the
/// default.
pub fn joined(cells: &[Cell]) -> Result<(), Wrong> {
    for (i, c) in cells.iter().enumerate() {
        let own = c.kind == KIND_CUSTOM || guarded_at(cells, i).is_some();
        if !own && !KINDS.contains(&c.kind.as_str()) {
            return Err(wrong(
                "kind_not_joined",
                "the flow does not stop at this kind of cell yet",
            ));
        }
        if c.kind == KIND_CUSTOM && !own_cell_fits(cells, i) {
            return Err(wrong(
                "custom_place_not_joined",
                "your own cell goes between the plan and the code, or between the hand-in and \
                 the first review after it",
            ));
        }
        let usual = aib_core::graph::default_fail(&c.kind);
        if !exit_joined(&c.kind) && c.exits.fail.as_ref().is_some_and(|f| *f != usual) {
            return Err(EXIT_NOT_JOINED);
        }
    }
    Ok(())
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
    /// FLOW 2.3.2: `{key: value}`, read by the store's one reader.
    #[serde(default)]
    settings: Option<Value>,
    /// FLOW 2.3.5: the three exits, read by the store's one reader.
    #[serde(default)]
    exits: Option<Value>,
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
            wrong(
                "unknown_field",
                "a cell takes key, kind, todo, rules, settings, exits only",
            )
        } else {
            wrong(
                "cells_do_not_read",
                "cells is a list of {key, kind, todo, rules}",
            )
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
                return Err(wrong(
                    "rule_scope_unknown",
                    "a rule's scope is this or every",
                ));
            };
            rules.push(Rule {
                line: line_in(r.key, r.text)?,
                scope,
            });
        }
        let settings = match &c.settings {
            None => Vec::new(),
            Some(v) => aib_store::flow::settings_of(v).ok_or(SETTING_BAD)?,
        };
        let exits = match &c.exits {
            None => aib_core::graph::Exits::default(),
            Some(v) => aib_store::flow::exits_of(v).ok_or(EXIT_UNKNOWN)?,
        };
        out.push(Cell {
            key: c.key,
            kind: c.kind,
            todo,
            rules,
            settings,
            exits,
        });
    }
    Ok(out)
}

// ---- the words the AI reads (2.1 做法 §2: the preview and the step both call this) ----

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

/// What AIB checks by itself when the ticket of `cell` is filed, as the AI reads it before
/// (2.1.5): never that a person may turn it off. At 回頭看 a review may be filed too, of a task
/// handed in before the last of its small item: what the reviews of the work are checked for.
fn checks_of(cells: &[Cell], cell: &Cell, lang: Lang) -> Option<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    if cell.kind == "lookback" {
        for review in cells.iter().filter(|c| c.kind == "review_other") {
            for line in checks_of(cells, review, lang)? {
                if !out.contains(&line) {
                    out.push(line);
                }
            }
        }
        return Some(out);
    }
    let say = |key: &str| word(&format!("{CHECK_PREFIX}{key}"), lang).map(str::to_owned);
    for rule in words_of(&cell.settings, RULES_CHECKED) {
        out.push(say(rule)?);
    }
    let least = words_of(&cell.settings, RULES_LEAST);
    if !least.is_empty() {
        out.push(say("least")?.replace("{rules}", &least.join(" ")));
    }
    for of in words_of(&cell.settings, RULES_ALL) {
        out.push(say(of)?);
        if of == ALL_OF_CLAIM && cell.kind == "review_plan" {
            out.push(say("not_yet")?);
        }
    }
    Some(out)
}

/// The words the AI reads at the cell `key` of `cells`, in `lang`, and a task's own added rules
/// (`extra`, 2.2 §3: after the rulebook's, framed as the task's; there is no way here to leave
/// one of the rulebook's out): none when there is no such cell, or a word key has no words (the
/// caller refuses, R25: never a guessed word).
pub fn compose(cells: &[Cell], key: &str, lang: Lang, extra: &[String]) -> Option<String> {
    let cell = cells.iter().find(|c| c.key == key)?;
    let name = word(&kind_name_key(&cell.kind), lang)?;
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
    let checks = checks_of(cells, cell, lang)?;
    list(&mut out, word(LABEL_CHECK, lang)?, &checks);
    list(&mut out, word(LABEL_EVERY, lang)?, &every);
    list(&mut out, word(LABEL_EXTRA, lang)?, extra);
    Some(out.trim_end().to_owned())
}

// ---- FLOW 2.2: which rulebook an item follows, the next cell, 補審 (pure; 2.2 做法 §0) ----

/// The level a review is walked at (2.2 r3 §2 表): a small item once, or each task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Minor,
    Task,
}

/// A review kind's level: 審做法, 審成果 and 你審 a small item's, 自查 a task's; none for a
/// kind that is not a review.
pub fn unit_of_kind(kind: &str) -> Option<Unit> {
    match kind {
        "review_plan" | "review_other" | "review_person" => Some(Unit::Minor),
        "review_self" => Some(Unit::Task),
        _ => None,
    }
}

/// A small item's review that waits until every task of it has handed in (r3 M1: 審成果, 你審).
pub fn after_hand_in(kind: &str) -> bool {
    matches!(kind, "review_other" | "review_person")
}

/// Whether a kind is the person's own cell's or the 問你's before it (2.4.4): where a task stands
/// in one, only its steps say whether it has handed in ([`handed`]).
pub fn is_own(kind: &str) -> bool {
    matches!(kind, KIND_CUSTOM | KIND_ASK)
}

/// The kinds a task sits in once it has handed in.
pub const HANDED_KINDS: [&str; 5] = [
    "hand_in",
    "review_self",
    "review_other",
    "review_person",
    "lookback",
];

/// One step of a task, its cells as kinds, and whether a done ticket made it (a hand-in).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Walk {
    /// The task that took it.
    pub item: String,
    pub from: String,
    /// The key of the cell it left (2.4.4: a custom cell is one by its key, never by its kind).
    pub from_key: String,
    pub to: String,
    pub hand_in: bool,
    /// It sent the task back ([`mark_back`]).
    pub back: bool,
}

/// Whether a step from a `from` cell to a `to` cell (kinds) sends a task back, `handed` whether
/// it had handed in: to 寫做法 from anything but 領任務, to 寫程式 from a cell after it (a review
/// failing, a 不對). From a kind the flow does not name (the person's own cell, its 問你, a cell
/// taken away since) to one of the two it is a send-back only once the task handed in: before,
/// it goes forward (2.4.4 r2 M1).
pub fn is_back(from: &str, to: &str, handed: bool) -> bool {
    let named = KINDS.contains(&from);
    match to {
        "plan" | "code" if !named => handed,
        "plan" => from != "claim",
        "code" => !matches!(from, "claim" | "plan" | "review_plan"),
        _ => false,
    }
}

/// Each step's `back` filled in, oldest first, each task on its own: the one place it is said
/// (2.4.4 r4, 18992 N1).
pub fn mark_back(mut walks: Vec<Walk>) -> Vec<Walk> {
    let mut in_hand: HashMap<String, bool> = HashMap::new();
    for w in &mut walks {
        let handed = in_hand.entry(w.item.clone()).or_insert(false);
        w.back = is_back(&w.from, &w.to, *handed);
        *handed = !w.back && (w.hand_in || *handed);
    }
    walks
}

/// `handed` (2.4.4 r2 M1, L1): whether the task of `mine` (one task's steps, oldest first, as
/// [`walks_of`] gives them) has handed in since it was last sent back. Read from its own steps,
/// never from where its cell sits: a later version may move that cell across 寫程式.
pub fn handed(mine: &[Walk]) -> bool {
    let next = |was: bool, w: &Walk| !w.back && (w.hand_in || was);
    mine.iter().fold(false, next)
}

/// Whether the task of `mine` walked the custom cell `key` this round (2.4.4 r2 L4): a step left
/// it, not back and not by a done filed in it, since the last send-back; `after` (it sits after
/// 交完成單): since the last hand-in too.
pub fn walked_cell(mine: &[Walk], key: &str, after: bool) -> bool {
    let mut seen = false;
    for w in mine {
        if w.back || (w.hand_in && after) {
            seen = false;
        } else if w.from_key == key && !w.hand_in {
            seen = true;
        }
    }
    seen
}

/// `walked(unit, kind)` (r2 M1, r3 M1, 2.2 做法 §0: next cell and 補審 ask it): in the unit's
/// steps, oldest first, a step left a `kind` cell passing (not sent back) after the last step
/// that sent the unit back; for 審成果 and 你審 also no hand-in after that pass (審過又改，那次
/// 審查不算, spec 543).
pub fn walked(steps: &[Walk], kind: &str) -> bool {
    let mut seen = false;
    for w in steps {
        if w.back {
            seen = false;
            continue;
        }
        if w.from == kind {
            seen = true;
        } else if w.hand_in && after_hand_in(kind) {
            seen = false;
        }
    }
    seen
}

/// Where a task stands in `cells` (rule 2 when its cell is not there): the cell's place, or
/// the place of the fixed cell at or before it in `old` (by kind), `exact` false (the task is
/// past that one).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub at: usize,
    pub exact: bool,
}

/// A task at `key` (a cell of `old`, the version it was moved under) as a place in `cells`.
pub fn place_in(old: &[Cell], cells: &[Cell], key: &str) -> Option<Place> {
    if let Some(at) = cells.iter().position(|c| c.key == key) {
        return Some(Place { at, exact: true });
    }
    let fixed = match old.iter().position(|c| c.key == key) {
        Some(i) => old[..=i]
            .iter()
            .rev()
            .find(|c| is_fixed(&c.kind))?
            .kind
            .clone(),
        None if is_fixed(key) => key.to_owned(),
        None => return None,
    };
    let at = cells.iter().position(|c| c.kind == fixed)?;
    Some(Place { at, exact: false })
}

/// Whether the cell at `i` is before a task at `p`.
pub fn is_before(i: usize, p: Place) -> bool {
    i < p.at || (!p.exact && i == p.at)
}

/// The next cell (r2 §2, the same rule for a new version or another rulebook): after the task's
/// cell in `new`; not there, after the cell its nearest fixed cell's kind has in `new` (rule
/// 2); a review `skip` says to pass over (walked, or a small item's that is not due yet: rule
/// 3) is passed over, a fixed cell never. None: no cell after it.
pub fn next_cell<'a>(
    old: &[Cell],
    new: &'a [Cell],
    at: &str,
    skip: &dyn Fn(&Cell) -> bool,
) -> Option<&'a Cell> {
    let p = place_in(old, new, at)?;
    new.get(p.at + 1..)?
        .iter()
        .find(|c| !(is_review(&c.kind) && skip(c)))
}

/// One level of an item's chain to its project: the target's id and the rulebook named on it
/// (none: it follows the level above).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub id: String,
    pub set: Option<String>,
}

/// `rulebook_of` (2.2 做法 §0): the first level of the chain (the item first, its project last)
/// that names a rulebook; its place in the chain says where it came from.
pub fn rulebook_of(chain: &[Link]) -> Option<(&str, usize)> {
    chain
        .iter()
        .enumerate()
        .find_map(|(i, l)| l.set.as_deref().map(|r| (r, i)))
}

/// What a target names now: its latest `rulebook_assigns` row (`Some(None)`: it follows), none
/// when it never named one.
fn named(snap: &Snapshot, target: &str) -> Option<Option<String>> {
    snap.assigns
        .iter()
        .rev()
        .find(|a| a.target == target)
        .map(|a| a.rulebook.clone())
}

/// The item's chain to its project as `snap` has it; the project's link always names one (its
/// latest row, else `projects.ruleset`, else 一般開發: an old project never wrote one).
pub fn chain_of(snap: &Snapshot, item: &str) -> Vec<Link> {
    let mut out = Vec::new();
    let mut project = None;
    let mut at = snap.items.iter().find(|i| i.id == item);
    while let Some(i) = at {
        out.push(Link {
            id: i.id.clone(),
            set: named(snap, &i.id).flatten(),
        });
        project = Some(i.project.clone());
        at = match &i.parent {
            Some(p) if out.iter().all(|l| &l.id != p) => snap.items.iter().find(|x| &x.id == p),
            _ => None,
        };
    }
    if let Some(p) = project {
        let set = project_rulebook(snap, &p);
        out.push(Link {
            id: p,
            set: Some(set),
        });
    }
    out
}

/// The rulebook a project names (the last link of every chain): its latest row, else
/// `projects.ruleset`, else 一般開發 (an old project never wrote one).
pub fn project_rulebook(snap: &Snapshot, project: &str) -> String {
    let kept = snap.projects.iter().find(|x| x.id == project);
    let kept = kept.map(|x| x.ruleset.clone());
    let set = named(snap, project).flatten().or(kept);
    set.unwrap_or_else(|| RULEBOOK_GENERAL.to_owned())
}

/// What a target names itself now (none: it follows the level above, or never named one).
pub fn assigned(snap: &Snapshot, target: &str) -> Option<String> {
    named(snap, target).flatten()
}

/// The rulebook an item follows in `snap` and the target it came from.
pub fn rulebook_of_item(snap: &Snapshot, item: &str) -> Option<(String, String)> {
    let chain = chain_of(snap, item);
    let (rb, i) = rulebook_of(&chain)?;
    Some((rb.to_owned(), chain[i].id.clone()))
}

/// A rulebook's latest version in `snap` and its cells (none: no version, or it does not read).
pub fn latest_cells(snap: &Snapshot, rulebook: &str) -> Option<(i64, Vec<Cell>)> {
    let v = snap.latest.iter().find(|v| v.rulebook == rulebook)?;
    Some((v.version, aib_store::flow::cells_of_json(&v.cells_json)?))
}

/// A task with its small item (its parent; a task with no small item above it is its own,
/// 2.2 r3 §2).
fn with_minor(i: &ItemRow) -> (String, String) {
    let minor = i.parent.as_ref().unwrap_or(&i.id);
    (i.id.clone(), minor.clone())
}

/// The tasks ([`Layers::is_task`], not skipped), each with its small item.
pub fn tasks_of(snap: &Snapshot) -> Vec<(String, String)> {
    let layers = Layers::of(&snap.items, &snap.broken);
    let tasks = layers.tasks().filter(|i| i.skip_at.is_none());
    tasks.map(with_minor).collect()
}

/// [`tasks_of`] without the ones put aside on the page now, themselves or an item above them:
/// the tasks a small item's hand-in, its reviews, its 補審 and its 驗收 count (2.4.5 B).
pub fn counted_tasks(snap: &Snapshot) -> Vec<(String, String)> {
    let layers = Layers::of(&snap.items, &snap.broken);
    let counted = layers.counted(&snap.aside);
    counted.into_iter().map(with_minor).collect()
}

/// A key as a kind: the kind of the cell of that key in `cells`, else the key (a built-in
/// cell's key is its kind).
pub fn kind_in(key: &str, cells: &[&[Cell]]) -> String {
    cells
        .iter()
        .find_map(|cs| cs.iter().find(|c| c.key == key))
        .map_or_else(|| key.to_owned(), |c| c.kind.clone())
}

/// The steps of `items`, oldest first, as kinds, each one's `back` filled in.
pub fn walks_of(snap: &Snapshot, items: &[&str], cells: &[&[Cell]]) -> Vec<Walk> {
    let walks = snap
        .moves
        .iter()
        .filter(|m| items.contains(&m.item.as_str()))
        .map(|m| Walk {
            item: m.item.clone(),
            from: kind_in(&m.from, cells),
            from_key: m.from.clone(),
            to: kind_in(&m.to, cells),
            hand_in: m.ticket_kind.as_deref() == Some("done"),
            back: false,
        })
        .collect();
    mark_back(walks)
}

/// The verdict of a verdict ticket's body (`ok` / `not_ok`).
fn verdict_of(body: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    v["verdict"].as_str().map(str::to_owned)
}

/// A verdict that names a cell: a 你審 cell's 對 or 不對 (18992 L3); not the 驗收 (the board's
/// 等驗收 reads it too, afb95 2.2 L1).
pub(crate) fn names_cell(body: &str) -> bool {
    serde_json::from_str::<Value>(body).is_ok_and(|v| v.get("cell").is_some())
}

/// A task the person accepted: its latest verdict is `ok` (a 你審 cell's 對 names its `cell`,
/// 18992 L3: that is not the 驗收).
fn accepted(snap: &Snapshot, task: &str) -> bool {
    let of_task = |t: &&TicketRow| t.item == task && !names_cell(&t.body);
    let last = snap.verdicts.iter().rev().find(of_task);
    last.and_then(|t| verdict_of(&t.body)).as_deref() == Some("ok")
}

/// A 補審 to ask: the unit (a small item, or one task) and the review's kind and cell, with the
/// rulebook and version that put it there; `minor` the small item it counts for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Need {
    pub unit: Unit,
    pub id: String,
    pub minor: String,
    pub kind: String,
    pub key: String,
    pub project: String,
    pub rulebook: String,
    pub version: i64,
}

/// A task as 補審 reads it: its cell now, and its rulebook's cells before and after.
struct TaskNow {
    id: String,
    at: Option<String>,
    old: Vec<Cell>,
    new: Vec<Cell>,
    rulebook: String,
    version: i64,
    changed: bool,
}

fn task_now(before: &Snapshot, after: &Snapshot, id: &str) -> Option<TaskNow> {
    let (rb_old, _) = rulebook_of_item(before, id)?;
    let (rb_new, _) = rulebook_of_item(after, id)?;
    let (v_old, old) = latest_cells(before, &rb_old)?;
    let (v_new, new) = latest_cells(after, &rb_new)?;
    let last = after.moves.iter().rev().find(|m| m.item == id);
    let at = last.map(|m| m.to.clone());
    Some(TaskNow {
        id: id.to_owned(),
        at,
        changed: rb_old != rb_new || v_old != v_new,
        old,
        new,
        rulebook: rb_new,
        version: v_new,
    })
}

/// Whether `c` (at `i` of the task's new cells) is a review the change put before the task:
/// before it now, and not before it in the cells it had.
fn newly_before(t: &TaskNow, i: usize, c: &Cell) -> bool {
    let Some(at) = &t.at else {
        return false;
    };
    let Some(p) = place_in(&t.old, &t.new, at) else {
        return false;
    };
    if !is_before(i, p) {
        return false;
    }
    let was = t.old.iter().position(|o| o.key == c.key);
    let p_old = place_in(&t.old, &t.old, at);
    !matches!((was, p_old), (Some(j), Some(q)) if is_before(j, q))
}

/// 補審 (§2 補審先問, r2 M2, r3 M1): what a change (`before` → `after`, the same file with the
/// change made) puts before units that walked past it. Only small items started (a task with a
/// step) and not accepted (every task's latest verdict `ok`), waiting ones included. A small
/// item's review counts once for it, checked at its most forward changed task, when not walked
/// and no task is at that cell now; 審成果 / 你審 only once every task has handed in. 自查
/// counts for each task past it that did not walk it. A task put aside holds no review of its
/// small item ([`counted_tasks`]; all of them put aside: all count, for when they are back); its
/// own 自查 is asked all the same, and is pending once it is back ([`pending_backfills`]).
pub fn backfills(before: &Snapshot, after: &Snapshot) -> Vec<Need> {
    let tasks = tasks_of(after);
    let mut minors: Vec<&str> = tasks.iter().map(|(_, m)| m.as_str()).collect();
    minors.sort_unstable();
    minors.dedup();
    let mut out = Vec::new();
    for minor in minors {
        let every: Vec<&str> = tasks
            .iter()
            .filter(|(_, m)| m == minor)
            .map(|(t, _)| t.as_str())
            .collect();
        let here = |t: &&str| !after.aside.contains(*t);
        let mut ids: Vec<&str> = every.iter().copied().filter(here).collect();
        if ids.is_empty() {
            ids.clone_from(&every);
        }
        let of = |ts: &[&str]| -> Vec<TaskNow> {
            let now = ts.iter().filter_map(|t| task_now(before, after, t));
            now.collect()
        };
        let all_now = of(&every);
        let counted = all_now.iter().filter(|t| ids.contains(&t.id.as_str()));
        let now: Vec<&TaskNow> = counted.collect();
        let started = now.iter().any(|t| t.at.is_some());
        let done = ids.iter().all(|t| accepted(after, t));
        // aeb5c on 2f6c9fa01 L2: then only what is put aside still owes, its own steps
        let rest = !started || done;
        let project = after
            .items
            .iter()
            .find(|i| i.id == minor)
            .map(|i| i.project.clone())
            .unwrap_or_default();
        let cells = all_now.iter().flat_map(|t| [&t.new[..], &t.old[..]]);
        let all_cells: Vec<&[Cell]> = cells.collect();
        let kind_at = |t: &TaskNow| t.at.as_deref().map(|k| kind_in(k, &all_cells));
        // 2.4.4 r2 L1: in the person's own cell or its 問你, the task's steps say it
        let is_handed = |t: &TaskNow| match kind_at(t) {
            Some(k) if is_own(&k) => handed(&walks_of(after, &[t.id.as_str()], &all_cells)),
            Some(k) => HANDED_KINDS.contains(&k.as_str()),
            None => false,
        };
        let all_in = now.iter().copied().all(is_handed);
        let unit_walks = walks_of(after, &ids, &all_cells);
        let changed = now.iter().copied().filter(|t| t.changed && !rest);
        let front = changed.max_by_key(|t| {
            let p = t.at.as_deref().and_then(|a| place_in(&t.old, &t.new, a));
            p.map_or(0, |p| p.at * 2 + usize::from(!p.exact))
        });
        if let Some(f) = front {
            for (i, c) in f.new.iter().enumerate() {
                if unit_of_kind(&c.kind) != Some(Unit::Minor) || !newly_before(f, i, c) {
                    continue;
                }
                let someone_at = now.iter().any(|t| t.at.as_deref() == Some(c.key.as_str()));
                if (after_hand_in(&c.kind) && !all_in) || someone_at {
                    continue;
                }
                if !walked(&unit_walks, &c.kind) {
                    out.push(Need {
                        unit: Unit::Minor,
                        id: minor.to_owned(),
                        minor: minor.to_owned(),
                        kind: c.kind.clone(),
                        key: c.key.clone(),
                        project: project.clone(),
                        rulebook: f.rulebook.clone(),
                        version: f.version,
                    });
                }
            }
        }
        for t in &all_now {
            let owes = after.aside.contains(&t.id) && !accepted(after, &t.id);
            if !t.changed || (rest && !owes) {
                continue;
            }
            let own = walks_of(after, &[t.id.as_str()], &all_cells);
            for (i, c) in t.new.iter().enumerate() {
                if unit_of_kind(&c.kind) != Some(Unit::Task) || !newly_before(t, i, c) {
                    continue;
                }
                if t.at.as_deref() == Some(c.key.as_str()) || walked(&own, &c.kind) {
                    continue;
                }
                out.push(Need {
                    unit: Unit::Task,
                    id: t.id.clone(),
                    minor: minor.to_owned(),
                    kind: c.kind.clone(),
                    key: c.key.clone(),
                    project: project.clone(),
                    rulebook: t.rulebook.clone(),
                    version: t.version,
                });
            }
        }
    }
    out
}

/// The small items a list of 補審 counts (N is how many; sorted, each once) and the SHA-256 of
/// them one a line (r2 L1: the page's confirmation names both).
pub fn counted(needs: &[Need]) -> (Vec<String>, String) {
    let mut items: Vec<String> = needs.iter().map(|n| n.minor.clone()).collect();
    items.sort_unstable();
    items.dedup();
    let sha = aib_store::flow::sha256_hex(&items.join("\n"));
    (items, sha)
}

/// The kinds this build's step machine walks: all four reviews (2.2: 審做法, 自查, 審成果, 你審).
pub const RUN_KINDS: [&str; 4] = [
    "review_plan",
    "review_self",
    "review_other",
    "review_person",
];

/// A 補審's kind is in the latest cells of the rulebook its unit follows now (18992 2.2 r1 M1,
/// 做法 r3 §2 rule 2: a review cell no longer there is not walked; back again, it counts again):
/// its task's rulebook, or for a small item's, any of its tasks'.
fn in_force(snap: &Snapshot, b: &BackfillRow, tasks: &[String]) -> bool {
    let minor_level = !tasks.contains(&b.unit);
    for t in tasks {
        if !minor_level && *t != b.unit {
            continue;
        }
        let book = rulebook_of_item(snap, t).map(|r| r.0);
        let book = book.unwrap_or_else(|| RULEBOOK_GENERAL.to_owned());
        let latest = latest_cells(snap, &book);
        if latest.is_some_and(|(_, cells)| cells.iter().any(|c| c.kind == b.cell)) {
            return true;
        }
    }
    false
}

/// `pending_backfills(unit)` (18992 L2, 2.2 做法 §0: step, 驗收, page ask it): the
/// 補審 of the small item `minor` and its tasks that no step walked through yet: a step that
/// walked one (`backfill_steps`) counts once its task left that cell passing. One whose kind
/// the rulebook in force has no cell of is not pending ([`in_force`]), nor is one of a task put
/// aside while it is ([`counted_tasks`]).
pub fn pending_backfills<'a>(snap: &'a Snapshot, minor: &str) -> Vec<&'a BackfillRow> {
    let tasks: Vec<String> = counted_tasks(snap)
        .into_iter()
        .filter(|(_, m)| m == minor)
        .map(|(t, _)| t)
        .collect();
    let passed = |b: &BackfillRow| {
        snap.backfill_steps
            .iter()
            .filter(|(_, bf)| *bf == b.id)
            .any(|(step, _)| {
                let Some(i) = snap.moves.iter().position(|m| &m.step == step) else {
                    return false;
                };
                let s = &snap.moves[i];
                snap.moves[i + 1..].iter().any(|m| {
                    // the cell left is the review's: its kind, whatever its key
                    m.item == s.item && m.from == s.to && !is_back(&b.cell, &m.to, true)
                })
            })
    };
    snap.backfills
        .iter()
        .filter(|b| b.unit == minor || tasks.contains(&b.unit))
        .filter(|b| RUN_KINDS.contains(&b.cell.as_str()))
        .filter(|b| in_force(snap, b, &tasks))
        .filter(|b| !passed(b))
        .collect()
}

/// `snap` with `rows` written (a dry run, and the count a write asks again): assigns and marks
/// added, a version the rulebook's latest.
pub fn with_rows(snap: &Snapshot, rows: &[Row8]) -> Snapshot {
    let mut out = snap.clone();
    for r in rows {
        match r {
            Row8::Assign(a) => out.assigns.push(a.clone()),
            Row8::Mark(m) => out.marks.push(m.clone()),
            Row8::Name(n) => out.names.push(n.clone()),
            Row8::Rulebook(b) => out.rulebooks.push(b.clone()),
            Row8::TaskRules(t) => out.task_rules.push(t.clone()),
            Row8::Backfill(b) => out.backfills.push(b.clone()),
            // the cells are asked for by their id, never counted
            Row8::Custom(_) => {}
            Row8::Version(v) => {
                out.latest.retain(|x| x.rulebook != v.rulebook);
                out.latest.push(v.clone());
            }
        }
    }
    out
}

/// A name as names are compared (18992 N2): no space around it, lower-cased with
/// `str::to_lowercase` (NFC is not applied in this build: no normalisation crate is in the
/// workspace; noted for the review).
pub fn name_key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// A rulebook's name now: its latest `rulebook_names` row, else the name it was made with.
pub fn name_now(snap: &Snapshot, rulebook: &str) -> Option<String> {
    let renamed = snap.names.iter().rev().find(|n| n.rulebook == rulebook);
    if let Some(n) = renamed {
        return Some(n.name.clone());
    }
    let made = snap.rulebooks.iter().find(|b| b.id == rulebook);
    made.map(|b| b.name.clone())
}

/// Whether a rulebook is deleted now: its latest mark is `deleted`.
pub fn deleted(snap: &Snapshot, rulebook: &str) -> bool {
    let last = snap.marks.iter().rev().find(|m| m.rulebook == rulebook);
    last.is_some_and(|m| m.kind == aib_store::flow::MARK_DELETED)
}

/// The names a rulebook answers to as compared: a word key's four words, else the name.
fn names_of(name: &str) -> Vec<String> {
    match words(name) {
        Some(w) => w.iter().map(|x| name_key(x)).collect(),
        None => vec![name_key(name)],
    }
}

/// Why a name is refused (§4): blank, or another rulebook not deleted answers to it (case not
/// counted; a built-in one by its four words).
pub fn name_wrong(snap: &Snapshot, name: &str, other_than: Option<&str>) -> Option<Wrong> {
    let key = name_key(name);
    if key.is_empty() {
        return Some(wrong("name_blank", "a rulebook's name is not blank"));
    }
    if key.chars().count() > NAME_MAX || name.chars().any(char::is_control) {
        return Some(wrong("name_too_long", "a name is 1-40 characters"));
    }
    let other = |b: &&RulebookRow| Some(b.id.as_str()) != other_than && !deleted(snap, &b.id);
    let taken = snap
        .rulebooks
        .iter()
        .filter(other)
        .filter_map(|b| name_now(snap, &b.id))
        .any(|n| names_of(&n).contains(&key));
    taken.then(|| wrong("name_taken", "another rulebook has this name"))
}

/// The longest rulebook name, in characters.
pub const NAME_MAX: usize = 40;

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
            [
                "claim",
                "plan",
                "review_plan",
                "code",
                "hand_in",
                "review_other",
                "lookback"
            ],
            "reason: not_spec_10_1"
        );
        assert_eq!(
            check(&general(), &general()),
            Ok(()),
            "reason: builtin_refused"
        );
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
            assert!(
                w.iter().all(|x| !x.trim().is_empty()),
                "reason: empty_word {k}"
            );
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
        let code = compose(&cells, "code", zh(), &[]).expect("reason: no_words");
        assert!(code.starts_with("【寫程式】"), "{code}");
        assert!(code.contains("照做法寫、只做這個任務"), "{code}");
        assert!(code.contains("不改別的 AI 正在改的檔"), "{code}");
        assert!(
            code.contains("always say hello"),
            "reason: every_rule_missing"
        );
        assert!(
            code.contains("刪除東西之前先問你"),
            "reason: always_missing"
        );
        assert!(!code.contains("讀原話"), "reason: another_cells_todo");
        let en = Lang::parse("en").expect("en");
        let code_en = compose(&cells, "code", en, &[]).expect("reason: no_words");
        assert!(code_en.contains("Write it as planned"), "{code_en}");
        assert!(code_en.contains("always say hello"));
        assert!(compose(&cells, "nowhere", zh(), &[]).is_none());
        assert_eq!(Lang::parse("fr"), None, "reason: fifth_language");
        assert_eq!(Lang::parse("zh-tw"), None, "reason: code_not_exact");
    }

    // ---- FLOW 2.2 (做法 r3; 18992 r1, aeb5c r3) ----

    use aib_store::flow::{
        BUILTIN_FAST, BUILTIN_STRICT, FAST_NAME_KEY, RULEBOOK_FAST, RULEBOOK_STRICT,
        STRICT_NAME_KEY,
    };

    fn link(id: &str, set: Option<&str>) -> Link {
        Link {
            id: id.to_owned(),
            set: set.map(str::to_owned),
        }
    }

    /// A step of the task `t`; its `back` as if it stood alone and the task had not handed in
    /// (the built-in kinds do not ask).
    fn walk(from: &str, to: &str, hand_in: bool) -> Walk {
        Walk {
            item: "t".to_owned(),
            from: from.to_owned(),
            from_key: from.to_owned(),
            to: to.to_owned(),
            hand_in,
            back: is_back(from, to, false),
        }
    }

    fn review(key: &str, kind: &str) -> Cell {
        Cell {
            key: key.to_owned(),
            kind: kind.to_owned(),
            todo: vec![Line::Text("look".into())],
            rules: Vec::new(),
            settings: Vec::new(),
            exits: aib_core::graph::Exits::default(),
        }
    }

    fn never(_: &Cell) -> bool {
        false
    }

    /// 2.2 做法 §1, §0: a task follows the first level up that names a rulebook: its own, else its
    /// small item's, … else the project's; a small item naming none follows the project.
    #[test]
    fn rulebook_of_is_the_first_level_up_that_names_one() {
        let strict = [
            link("task", None),
            link("minor", None),
            link("project", Some(RULEBOOK_STRICT)),
        ];
        assert_eq!(
            rulebook_of(&strict),
            Some((RULEBOOK_STRICT, 2)),
            "reason: not_the_project"
        );
        let fast = [
            link("task", None),
            link("minor", Some(RULEBOOK_FAST)),
            link("project", Some(RULEBOOK_STRICT)),
        ];
        assert_eq!(
            rulebook_of(&fast),
            Some((RULEBOOK_FAST, 1)),
            "reason: not_the_minor"
        );
        let own = [
            link("task", Some(RULEBOOK_GENERAL)),
            link("project", Some(RULEBOOK_FAST)),
        ];
        assert_eq!(rulebook_of(&own), Some((RULEBOOK_GENERAL, 0)));
    }

    /// Where `key` is in `cells`.
    fn place(cells: &[Cell], key: &str) -> usize {
        cells
            .iter()
            .position(|c| c.key == key)
            .expect("reason: no_cell")
    }

    /// The key of the next cell.
    fn next_key(old: &[Cell], new: &[Cell], at: &str, skip: &dyn Fn(&Cell) -> bool) -> String {
        let next = next_cell(old, new, at, skip);
        next.map_or_else(String::new, |c| c.key.clone())
    }

    /// 快速通道 with its reviews under other keys (another rulebook: by kind).
    fn fast_keyed() -> Vec<Cell> {
        let mut cells = builtin_cells(BUILTIN_FAST);
        for c in cells.iter_mut().filter(|c| is_review(&c.kind)) {
            c.key = format!("fast_{}", c.key);
        }
        cells
    }

    /// §2 rule 1: a review put between 寫程式 and 交完成單 while the task is in 寫程式 is its next
    /// cell; rule 2: the cell it is in taken away, the next is after the fixed cell before it;
    /// another rulebook, by the kind of that fixed cell.
    #[test]
    fn the_next_cell_is_read_in_the_latest_cells() {
        let old = general();
        let mut new = general();
        new.insert(place(&new, "code") + 1, review("review_7", "review_self"));
        let next = next_key(&old, &new, "code", &never);
        assert_eq!(next, "review_7", "reason: read_the_old_version");
        let mut gone = general();
        gone.remove(place(&gone, "review_other"));
        let next = next_key(&old, &gone, "review_other", &never);
        assert_eq!(next, "lookback", "reason: not_after_the_fixed_one");
        let other = fast_keyed();
        let next = next_key(&old, &other, "review_plan", &never);
        assert_eq!(next, "code", "reason: other_rulebook_not_by_kind");
        assert_eq!(next_key(&old, &other, "code", &never), "hand_in");
    }

    /// §2 rule 3 (r2 M1): a review walked this round is passed over: 審做法 dragged after
    /// 寫程式 when it was walked; 審成果 just walked and the rulebook changed.
    #[test]
    fn a_review_walked_this_round_is_passed_over() {
        let steps = [
            walk("claim", "plan", false),
            walk("plan", "review_plan", false),
            walk("review_plan", "code", false),
        ];
        let skip = |c: &Cell| walked(&steps, &c.kind);
        let mut dragged = general();
        let rp = dragged.remove(place(&dragged, "review_plan"));
        dragged.insert(place(&dragged, "code") + 1, rp);
        let next = next_key(&general(), &dragged, "code", &skip);
        assert_eq!(next, "hand_in", "reason: walked_review_again");
        let none = next_key(&general(), &dragged, "code", &never);
        assert_eq!(none, "review_plan");
        let passed = [
            walk("code", "review_other", true),
            walk("review_other", "lookback", false),
        ];
        let skip = |c: &Cell| walked(&passed, &c.kind);
        let next = next_key(&general(), &fast_keyed(), "review_other", &skip);
        assert_eq!(next, "lookback", "reason: new_rulebooks_review_again");
    }

    /// walked (r2 M1, r3 M1): sent back after the pass, it is not walked; 審成果 passed and a
    /// task of the small item hands in again, not walked; 審做法 stays walked over a hand-in.
    #[test]
    fn walked_is_undone_by_a_send_back_and_a_review_after_hand_in_by_a_hand_in() {
        let mut steps = vec![
            walk("code", "review_other", true),
            walk("review_other", "lookback", false),
        ];
        assert!(walked(&steps, "review_other"));
        assert!(!walked(&steps, "review_plan"));
        steps.push(walk("lookback", "lookback", true));
        assert!(
            !walked(&steps, "review_other"),
            "reason: hand_in_after_pass_still_walked"
        );
        let plan = [
            walk("review_plan", "code", false),
            walk("code", "lookback", true),
        ];
        assert!(
            walked(&plan, "review_plan"),
            "reason: hand_in_undid_review_plan"
        );
        let back = [
            walk("code", "review_other", true),
            walk("review_other", "lookback", false),
            walk("lookback", "code", false),
        ];
        assert!(
            !walked(&back, "review_other"),
            "reason: sent_back_still_walked"
        );
        let failed = [
            walk("code", "review_other", true),
            walk("review_other", "code", false),
        ];
        assert!(!walked(&failed, "review_other"), "reason: a_fail_is_walked");
    }

    /// §2 表: the level each review is walked at.
    #[test]
    fn each_review_has_its_unit() {
        for k in ["review_plan", "review_other", "review_person"] {
            assert_eq!(unit_of_kind(k), Some(Unit::Minor), "{k}");
        }
        assert_eq!(unit_of_kind("review_self"), Some(Unit::Task));
        assert_eq!(unit_of_kind("code"), None);
        assert!(after_hand_in("review_other"));
        assert!(after_hand_in("review_person"));
        assert!(!after_hand_in("review_plan"));
    }

    /// §4, 18992 N1: 快速通道 and 嚴格 check as rulebooks and every word they use has its four.
    #[test]
    fn fast_and_strict_check_and_have_their_words() {
        for table in [BUILTIN_FAST, BUILTIN_STRICT] {
            let cells = builtin_cells(table);
            assert_eq!(check(&cells, &cells), Ok(()), "reason: builtin_refused");
            for c in &cells {
                assert!(words(&format!("{CELL_NAME_PREFIX}{}", c.kind)).is_some());
                for l in c.todo.iter().chain(c.rules.iter().map(|r| &r.line)) {
                    if let Line::Key(k) = l {
                        assert!(words(k).is_some(), "reason: no_words {k}");
                    }
                }
            }
        }
        for k in [FAST_NAME_KEY, STRICT_NAME_KEY, LABEL_EXTRA] {
            assert!(words(k).is_some(), "reason: no_words {k}");
        }
    }

    /// §3: a task's own rules come after the rulebook's, framed as its own; none of the
    /// rulebook's is left out.
    #[test]
    fn a_tasks_own_rules_come_after_every_rule_of_the_rulebook() {
        let plain = compose(&general(), "code", zh(), &[]).expect("words");
        let extra = ["one".to_owned(), "two".to_owned()];
        let more = compose(&general(), "code", zh(), &extra).expect("words");
        assert!(more.starts_with(&plain), "reason: rulebook_words_changed");
        let tail = &more[plain.len()..];
        assert!(tail.contains("這個任務另外要守"), "{tail}");
        let one = tail.find("one").expect("one");
        assert!(tail.find("two").expect("two") > one, "reason: order");
    }

    fn snap_with_names(names: &[(&str, &str, bool)]) -> Snapshot {
        let mut s = Snapshot::default();
        for (id, name, gone) in names {
            s.rulebooks.push(aib_store::flow::RulebookRow {
                id: (*id).to_owned(),
                name: (*name).to_owned(),
                builtin: id.starts_with("builtin:"),
                at: "t".into(),
            });
            if *gone {
                s.marks.push(aib_store::flow::MarkRow {
                    id: format!("m-{id}"),
                    rulebook: (*id).to_owned(),
                    kind: aib_store::flow::MARK_DELETED.into(),
                    moved_json: "[]".into(),
                    by: "page:1".into(),
                    at: "t".into(),
                });
            }
        }
        s
    }

    /// §4, 18992 N2: a name taken by another rulebook not deleted, case not counted (Ä and ä
    /// alike), a built-in one by each of its four words; blank refused; a deleted one's free.
    #[test]
    fn a_name_is_compared_without_case_and_a_builtin_by_its_four_words() {
        let s = snap_with_names(&[
            (RULEBOOK_STRICT, STRICT_NAME_KEY, false),
            ("rbk_1", "Äpfel", false),
            ("rbk_2", "Old one", true),
        ]);
        let code = |name: &str| name_wrong(&s, name, None).map(|w| w.code);
        assert_eq!(code("嚴格"), Some("name_taken"));
        assert_eq!(code("STRICT"), Some("name_taken"), "reason: case_counted");
        assert_eq!(code(" strict "), Some("name_taken"));
        assert_eq!(
            code("äpfel"),
            Some("name_taken"),
            "reason: non_ascii_case_counted"
        );
        assert_eq!(code("   "), Some("name_blank"));
        assert_eq!(code("old ONE"), None, "reason: deleted_name_kept");
        assert_eq!(code("Pears"), None);
        assert_eq!(
            name_wrong(&s, "äpfel", Some("rbk_1")),
            None,
            "reason: own_name_taken"
        );
    }

    // DDY-3 (FLOW 2.6.1 做法 r2 §1) every template checks as the graph it is for; a rulebook's is
    // never a schedule's; 還原預設 reads the template; a template with a review before plan is
    // refused by the same check
    #[test]
    fn every_template_checks_as_its_graph_and_restore_reads_it() {
        use aib_core::graph::GraphKind;
        use aib_store::flow::{builtin_table, template, TEMPLATES};
        assert!(!TEMPLATES.is_empty());
        for t in TEMPLATES {
            assert_eq!(
                t.graph,
                GraphKind::Rulebook,
                "reason: not_a_rulebook {}",
                t.key
            );
            let cells = builtin_cells(t.cells);
            assert!(
                check(&cells, &[]).is_ok() && joined(&cells).is_ok(),
                "reason: template_wrong {}",
                t.key
            );
            assert!(
                words(t.name_key).is_some(),
                "reason: template_unnamed {}",
                t.key
            );
            let restored = builtin_table(t.key).map(builtin_cells);
            assert_eq!(restored, Some(cells), "reason: restore_not_the_template");
        }
        assert!(template("no_such").is_none());
        let mut wrong = builtin_cells(BUILTIN_GENERAL);
        let review = wrong
            .iter()
            .position(|c| is_review(&c.kind))
            .expect("review");
        let r = wrong.remove(review);
        wrong.insert(1, r);
        assert!(
            check(&wrong, &[]).is_err(),
            "reason: review_before_plan_taken"
        );
    }

    // DFO14 (2.4.4 r2 M1 L1 L4) what a task's own steps say: out of an own cell to 寫程式 is back
    // only once it handed in; walked cells are of this round, a back cell's since the last hand-in;
    // one task's steps say nothing of another's
    #[test]
    fn an_own_cells_steps_are_read_by_the_task_and_the_round() {
        let of = |item: &str, steps: &[(&str, &str, bool)]| -> Vec<Walk> {
            steps
                .iter()
                .map(|(from, to, hand_in)| Walk {
                    item: item.to_owned(),
                    from_key: format!("{from}_key"),
                    ..walk(from, to, *hand_in)
                })
                .collect()
        };
        let front = [("review_plan", "custom", false), ("custom", "code", false)];
        let mine = mark_back(of("t", &front));
        assert!(!mine[1].back, "reason: forward_read_as_back");
        assert!(!handed(&mine) && walked_cell(&mine, "custom_key", false));
        let mut steps = front.to_vec();
        steps.push(("code", "custom", true));
        let mine = mark_back(of("t", &steps));
        assert!(handed(&mine), "reason: hand_in_not_read");
        assert!(
            !walked_cell(&mine, "custom_key", true) && walked_cell(&mine, "custom_key", false),
            "reason: an_earlier_round_counted"
        );
        steps.push(("custom", "code", false));
        let mine = mark_back(of("t", &steps));
        assert!(mine[3].back && !handed(&mine), "reason: send_back_not_read");
        assert!(!walked_cell(&mine, "custom_key", false));
        // a done filed again inside the cell did not walk it
        let again = mark_back(of(
            "t",
            &[("code", "custom", true), ("custom", "ask", true)],
        ));
        assert!(!walked_cell(&again, "custom_key", true));
        // another task's hand-in is not this one's
        let mut both = of("u", &[("code", "custom", true)]);
        both.extend(of("t", &front));
        assert!(!mark_back(both)[2].back, "reason: anothers_hand_in_counted");
    }
}
