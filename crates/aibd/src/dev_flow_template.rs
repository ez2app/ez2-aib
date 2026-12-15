//! FLOW 2.1.5 「AIB 開發」(做法 r2 §1): a rulebook laid out by AIB's own development rules, added to
//! the person's list by `act dev_flow_rulebook_create` with `template` `aib_dev`. What is added is
//! the person's own: a rulebook, and five cells of their own between 交完成單 and the review, each
//! worked by the one named to test (2.4.6 §1) and none declaring an action, so no 問你 is put
//! before them. It is changed and deleted like any other, and a later change here changes none
//! that was added.
//!
//! - The words are kept in the language the person pressed in: they are the person's from then on.
//! - A cell of the person's whose name and words are the template's already is the one used; other
//!   words under the name are refused and named, so adding it again after the rulebook was deleted
//!   works (18992 r1 L1).
//! - A tester's `ok` of the Mac, Windows and Linux cells is taken once AIB heard a test of it
//!   green in the cell, of 故意弄壞 once it heard a knife script too ([`PROOF`]). On which commit,
//!   and what was seen on 真的畫面, is the tester's word ([`crate::dev_flow_not_run`] says so on
//!   the page).

use crate::dev_flow_custom::{new_id, AiIn, Body, CELL_PREFIX};
use crate::dev_flow_rulebook::{self as rb, Lang, Word};
use crate::dev_flow_steps::{HAND_IN, REVIEW_SELF};
use aib_core::graph::{
    Exits, Setting, ALL_OF_CLAIM, ALL_OF_WEB, CHECK_R1, CUSTOM_CELL, RULES_ALL, RULES_CHECKED,
    RULES_LEAST,
};
use aib_store::flow::custom::{first_version, CustomVersionRow, HEARD, HEARD_KNIVES, KIND_CUSTOM};
use aib_store::flow::testers::TESTER;
use aib_store::flow::{builtin_cells, Cell, Line, Rule, Scope, BUILTIN_STRICT};

/// The template's key.
pub const AIB_DEV: &str = "aib_dev";
/// What the note of a rulebook added from a template says it is a copy of, before its key.
pub const NOTE_PREFIX: &str = "template:";
/// The template's words ([`WORDS`]) are this and their part.
const KEY: &str = "ui.devflow.template.aib_dev.";
/// Its own cells, in their order: each one's key in the rulebook is `own_` and this.
pub const OWN: [&str; 5] = ["mac", "knives", "win", "linux", "screen"];
/// What AIB is to hear at each of them before an `ok` is taken (2.1.5 §3); the others: nothing.
const PROOF: [(&str, &str); 4] = [
    ("mac", HEARD),
    ("knives", HEARD_KNIVES),
    ("win", HEARD),
    ("linux", HEARD),
];
/// The rule each of these cells has besides the built-in ones.
const ADDED: [(&str, &str); 4] = [
    ("claim", "claim"),
    ("code", "code"),
    ("review_plan", "review"),
    ("review_other", "review"),
];

/// What AIB checks by itself at a cell of the template, by the cell's kind (§2, §3).
const CHECKS: [(&str, &str, &[&str]); 4] = [
    ("claim", RULES_LEAST, &["R16", "R18", "R21"]),
    ("review_plan", RULES_ALL, &[ALL_OF_CLAIM]),
    ("hand_in", RULES_CHECKED, &[CHECK_R1]),
    ("review_other", RULES_ALL, &[ALL_OF_CLAIM, ALL_OF_WEB]),
];

/// The template's words, as `docs/i18n/GLOSSARY-aib2.json` has them.
pub const WORDS: &[Word] = &[
    ("ui.devflow.template.aib_dev.name", ["AIB 開發", "AIB development", "AIB 開発", "AIB 개발"]),
    (
        "ui.devflow.template.aib_dev.mac.name",
        ["Mac 測試", "Tests on Mac", "Mac でテスト", "Mac 테스트"],
    ),
    (
        "ui.devflow.template.aib_dev.mac.todo",
        [
            "在 Mac 上對交出來的那一版做整套檢查：編譯、格式、測試。只測，不改程式；壞了就回報「沒過」，寫清楚是哪一條。",
            "On a Mac, check the version handed in as a whole: compile, format, tests. Only test, \
             do not change the code. If something fails, report that it did not pass and which \
             one.",
            "Mac で、提出された版をまるごと確認します：コンパイル、書式、テスト。テストだけを行い、コードは変えません。失敗したら「不合格」と報告し、どれが失敗したかを書きます。",
            "Mac에서 제출된 버전을 통째로 확인합니다: 컴파일, 서식, 테스트. 테스트만 하고 코드는 바꾸지 않습니다. 실패하면 '통과 못 함'으로 보고하고 어떤 \
             것인지 적습니다.",
        ],
    ),
    (
        "ui.devflow.template.aib_dev.mac.done",
        [
            "編譯、格式、測試都跑完而且是綠的；寫下過幾條、跳過幾條、測的是哪一個提交。",
            "Compile, format and tests were all run and are green; how many passed, how many were \
             skipped and which commit was tested are written down.",
            "コンパイル、書式、テストをすべて実行して緑であること。合格数、スキップ数、テストしたコミットを書きます。",
            "컴파일, 서식, 테스트를 모두 실행해 초록이어야 합니다. 통과 수, 건너뛴 수, 테스트한 커밋을 적습니다.",
        ],
    ),
    (
        "ui.devflow.template.aib_dev.knives.name",
        ["故意弄壞", "Break it on purpose", "わざと壊す", "일부러 망가뜨리기"],
    ),
    (
        "ui.devflow.template.aib_dev.knives.todo",
        [
            "每一道保護都故意弄壞一次，看測試會不會變紅。要紅在它標的那一條，不是紅在別處；再放一次只改註解的，那一次不能紅。把這些弄壞寫成一支檢查程式（檔名 knives-名字.sh）；只要有一次沒抓到，它就要用失敗的代碼結束，AIB 只看得到這個。做完把檔案還原。",
            "Break each protection on purpose, once, and see the tests turn red: at the line it is \
             marked with, not somewhere else. Change only a comment once too; that one must not \
             turn red. Write the breaks as one check script (knives-<name>.sh) that ends with a \
             failing exit code when one was not caught: that code is all AIB hears. Put the files \
             back afterwards.",
            "保護を一つずつわざと壊し、テストが赤になるか確かめます。印を付けたその箇所で赤になること。コメントだけを変えたものも一度試し、それは赤になってはいけません。壊す作業はチェック用スクリプト（knives-名前.sh）にまとめ、検出できなかったものが一つでもあれば失敗のコードで終わらせます。AIB に分かるのはそのコードだけです。終わったらファイ\
             ルを元に戻します。",
            "보호 장치를 하나씩 일부러 망가뜨려 테스트가 빨갛게 되는지 봅니다. 표시한 그 줄에서 빨개져야 합니다. 주석만 바꾼 것도 한 번 해 보고, 그것은 \
             빨개지면 안 됩니다. 망가뜨리는 작업은 검사 스크립트(knives-이름.sh)로 만들고, 하나라도 못 잡으면 실패 코드로 끝나야 합니다. AIB가 아는 것은 그 코드뿐입니다. 끝나면 파일을 되돌립니다.",
        ],
    ),
    (
        "ui.devflow.template.aib_dev.knives.done",
        [
            "每一次弄壞都被抓到，只改註解的那一次沒有紅；寫下一共幾次、有沒有沒抓到或沒跑的。",
            "Every break was caught and the comment-only one was not red; how many there were, and \
             any not caught or not run, are written down.",
            "壊したものはすべて検出され、コメントだけのものは赤にならなかったこと。回数と、検出できなかったもの・実行しなかったものを書きます。",
            "망가뜨린 것은 모두 잡혔고 주석만 바꾼 것은 빨개지지 않아야 합니다. 몇 번 했는지, 못 잡았거나 실행하지 않은 것이 있는지 적습니다.",
        ],
    ),
    (
        "ui.devflow.template.aib_dev.win.name",
        ["Windows 測試", "Tests on Windows", "Windows でテスト", "Windows 테스트"],
    ),
    (
        "ui.devflow.template.aib_dev.win.todo",
        [
            "在 Windows 上對同一個提交做整套檢查：編譯、測試、真的開起來。沒有 Windows 可以用，就回報「沒過」並寫「沒有機器」，不要寫成做好了。",
            "On Windows, check the same commit as a whole: compile, tests, and open it for real. \
             If there is no Windows to use, report that it did not pass and write “no machine”; do \
             not say it is done.",
            "Windows で、同じコミットをまるごと確認します：コンパイル、テスト、実際に開く。使える Windows \
             がなければ「不合格」と報告して「機械なし」と書き、完了とは書きません。",
            "Windows에서 같은 커밋을 통째로 확인합니다: 컴파일, 테스트, 실제로 열어 보기. 쓸 Windows가 없으면 '통과 못 함'으로 보고하고 '기기 \
             없음'이라고 적습니다. 다 했다고 쓰지 않습니다.",
        ],
    ),
    (
        "ui.devflow.template.aib_dev.win.done",
        [
            "在 Windows 上跑完而且是綠的；寫下是哪一台、過幾條、跳過幾條。",
            "Run on Windows and green; which computer, how many passed and how many were skipped \
             are written down.",
            "Windows で実行して緑であること。どの機械か、合格数、スキップ数を書きます。",
            "Windows에서 실행해 초록이어야 합니다. 어느 컴퓨터인지, 통과 수, 건너뛴 수를 적습니다.",
        ],
    ),
    (
        "ui.devflow.template.aib_dev.linux.name",
        ["Linux 測試", "Tests on Linux", "Linux でテスト", "Linux 테스트"],
    ),
    (
        "ui.devflow.template.aib_dev.linux.todo",
        [
            "在 Linux 上編譯同一個提交，並把測試跑過。沒有 Linux 可以用，就回報「沒過」並寫「沒有機器」。",
            "On Linux, compile the same commit and run the tests. If there is no Linux to use, \
             report that it did not pass and write “no machine”.",
            "Linux で同じコミットをコンパイルし、テストを実行します。使える Linux がなければ「不合格」と報告して「機械なし」と書きます。",
            "Linux에서 같은 커밋을 컴파일하고 테스트를 실행합니다. 쓸 Linux가 없으면 '통과 못 함'으로 보고하고 '기기 없음'이라고 적습니다.",
        ],
    ),
    (
        "ui.devflow.template.aib_dev.linux.done",
        [
            "在 Linux 上編得過、測試是綠的；寫下過幾條、跳過幾條。",
            "It compiles on Linux and the tests are green; how many passed and how many were \
             skipped are written down.",
            "Linux でコンパイルでき、テストが緑であること。合格数とスキップ数を書きます。",
            "Linux에서 컴파일되고 테스트가 초록이어야 합니다. 통과 수와 건너뛴 수를 적습니다.",
        ],
    ),
    (
        "ui.devflow.template.aib_dev.screen.name",
        ["真的畫面", "The real screen", "実際の画面", "실제 화면"],
    ),
    (
        "ui.devflow.template.aib_dev.screen.todo",
        [
            "把這一版真的開起來，從人按得到的入口走一遍。看四種語言、窄的畫面，每一張都截圖。這次沒有改到畫面，就寫「沒有改畫面」。",
            "Open this version for real and walk through it from an entrance a person can press. \
             Look at all four languages and at a narrow screen, and take a picture of each. If no \
             screen changed this time, write “no screen changed”.",
            "この版を実際に開き、人が押せる入口から一通り使います。4 つの言語と狭い画面を見て、それぞれ撮影します。今回画面を変えていなければ「画面の変更なし」と書きます。",
            "이 버전을 실제로 열어 사람이 누를 수 있는 입구부터 한 번 써 봅니다. 네 언어와 좁은 화면을 보고 각각 캡처합니다. 이번에 바뀐 화면이 없으면 '화면 \
             변경 없음'이라고 적습니다.",
        ],
    ),
    (
        "ui.devflow.template.aib_dev.screen.done",
        [
            "寫下開的是哪一版、按了什麼、看到什麼、截圖放在哪裡。",
            "Which version was opened, what was pressed, what was seen and where the pictures are \
             is written down.",
            "どの版を開き、何を押し、何が見え、画像をどこに置いたかを書きます。",
            "어떤 버전을 열었고 무엇을 눌렀고 무엇을 보았으며 캡처가 어디 있는지 적습니다.",
        ],
    ),
    (
        "ui.devflow.template.aib_dev.rule.claim",
        [
            "領取單的規定至少寫 R16、R18、R21；會改到網頁就再加 R19、R22、R23。",
            "The claim names at least rules R16, R18 and R21; if it touches a web page, also R19, \
             R22 and R23.",
            "着手票のルールには少なくとも R16、R18、R21 を書きます。ウェブページを変えるなら R19、R22、R23 も書きます。",
            "맡기 양식의 규칙에는 적어도 R16, R18, R21을 적습니다. 웹 페이지를 바꾸면 R19, R22, R23도 적습니다.",
        ],
    ),
    (
        "ui.devflow.template.aib_dev.rule.code",
        [
            "只寫 Rust，不新增也不修改 Python 檔；Mac 和 Windows 都要能用，Linux 也能編譯。",
            "Write Rust only and add or change no Python file; it has to work on Mac and Windows, \
             and compile on Linux.",
            "Rust だけで書き、Python ファイルを追加も変更もしません。Mac と Windows の両方で動き、Linux でもコンパイルできること。",
            "Rust만 쓰고 Python 파일을 추가하거나 바꾸지 않습니다. Mac과 Windows에서 모두 동작하고 Linux에서도 컴파일되어야 합니다.",
        ],
    ),
    (
        "ui.devflow.template.aib_dev.rule.review",
        [
            "領取單寫的規定一條一條核；沒核到的照實寫「沒核」，不寫成核過。",
            "Check the rules the claim names one by one; say plainly which were not checked, never \
             as checked.",
            "着手票に書かれたルールを一つずつ確認します。確認していないものは「未確認」と正直に書きます。",
            "맡기 양식에 적힌 규칙을 하나씩 확인합니다. 확인하지 않은 것은 '확인 안 함'이라고 그대로 적습니다.",
        ],
    ),
];

/// The template's word `part` in `lang`.
fn word(part: &str, lang: Lang) -> &'static str {
    let is = |w: &&Word| w.0.strip_prefix(KEY) == Some(part);
    WORDS.iter().find(is).map_or("", |(_, w)| lang.of(w))
}

/// The words of the template's own cell `part`.
pub fn body(part: &str, lang: Lang) -> Body {
    let of = |what: &str| word(&format!("{part}.{what}"), lang).to_owned();
    let proof = PROOF.iter().find(|(p, _)| *p == part);
    Body {
        name: of("name"),
        todo: of("todo"),
        done_when: of("done"),
        deliver: String::new(),
        ai: AiIn::default(),
        review: false,
        actions: Vec::new(),
        worker: Some(TESTER.to_owned()),
        proof: proof.map(|(_, w)| (*w).to_owned()),
    }
}

/// One of the template's own cells as it is added: the cell's id, and the new cell when the person
/// has none with its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    pub part: &'static str,
    pub cell: String,
    pub new: Option<CustomVersionRow>,
}

/// The template's own cells beside `own`, the person's cells at their latest versions; else the
/// name that one of other words has.
pub fn own_cells(
    lang: Lang,
    own: &[CustomVersionRow],
    by: &str,
    now: &str,
) -> Result<Vec<Made>, String> {
    let one = |part: &'static str| {
        let b = body(part, lang);
        let (key, text) = (rb::name_key(&b.name), b.json());
        let there = own.iter().find(|v| v.name_key == key);
        match there {
            Some(v) if v.body_json == text => Ok(Made {
                part,
                cell: v.cell.clone(),
                new: None,
            }),
            Some(_) => Err(b.name),
            None => {
                let cell = new_id(CELL_PREFIX);
                let new = Some(first_version(&cell, &key, &text, by, now));
                Ok(Made { part, cell, new })
            }
        }
    };
    OWN.into_iter().map(one).collect()
}

/// The rulebook's cells: 嚴格's without the writer's look at its own work, the person's cells
/// `made` right after 交完成單.
pub fn cells(lang: Lang, made: &[Made]) -> Vec<Cell> {
    let mut all = builtin_cells(BUILTIN_STRICT);
    all.retain(|c| c.kind != REVIEW_SELF);
    for c in &mut all {
        let added = ADDED.iter().find(|(kind, _)| *kind == c.kind);
        if let Some((_, rule)) = added {
            c.rules.push(Rule {
                line: Line::Text(word(&format!("rule.{rule}"), lang).to_owned()),
                scope: Scope::This,
            });
        }
        for (_, key, words) in CHECKS.iter().filter(|(kind, ..)| *kind == c.kind) {
            let words = words.iter().map(|w| (*w).to_owned()).collect();
            c.settings.push(((*key).to_owned(), Setting::Words(words)));
        }
    }
    let hand = all.iter().position(|c| c.kind == HAND_IN);
    let at = hand.map_or(all.len(), |i| i + 1);
    let own = |m: &Made| Cell {
        key: format!("own_{}", m.part),
        kind: KIND_CUSTOM.to_owned(),
        todo: Vec::new(),
        rules: Vec::new(),
        settings: vec![(CUSTOM_CELL.to_owned(), Setting::Text(m.cell.clone()))],
        exits: Exits::default(),
    };
    for (n, m) in made.iter().enumerate() {
        all.insert(at + n, own(m));
    }
    all
}
