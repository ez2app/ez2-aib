//! The six roles that are in the program, whole: name and five parts, in the four languages, and
//! the words a card is told to a seat with. Nothing calls it yet.
//!
//! Nobody changes these words but a new version of aib: a card of such a role in the library is
//! for the owner to read, and only what was learnt is taken from it ([`told`]).
//!
//! A role's words are no fence: what a seat can do is its mode's, whatever its role says.

use crate::role_card::{RoleCard, Way, BUILTIN, PARTS, WAYS};

/// The four languages, in the order of every list here (the codes of `dev_flow_rulebook::LANGS`).
pub const LANGS: [&str; 4] = ["zh-TW", "en", "ja", "ko"];

type Words = [&'static str; 4];

/// The headings of the five parts and of what was learnt. A card's file has the first of each,
/// whatever the language.
pub const HEADS: [Words; 6] = [
    [PARTS[0], "What to do", "担当すること", "맡은 일"],
    [PARTS[1], "What not to do", "しないこと", "하지 않을 일"],
    [PARTS[2], "What to hand in", "提出するもの", "제출할 것"],
    [
        PARTS[3],
        "Check before handing in",
        "提出前の自己チェック",
        "제출 전 스스로 확인",
    ],
    [
        PARTS[4],
        "Who gets it next",
        "終わったら渡す相手",
        "다음에 넘길 사람",
    ],
    [WAYS, "What was learnt", "身についたやり方", "배운 방법"],
];

/// Said after the last heading: experience ranks below the parts.
pub const WAYS_NOTE: Words = [
    "（經驗，只供參考，和上面衝突時照上面）：",
    " (experience, for reference; where it differs from the lines above, follow those):",
    "(経験。参考用です。上と食い違うときは上に従ってください):",
    "(경험. 참고용이며, 위와 다르면 위를 따르세요):",
];

struct Role {
    name: Words,
    parts: [Words; 5],
}

/// In the order of [`BUILTIN`].
const ROLES: [Role; 6] = [
    Role {
        name: ["作者", "Author", "作成者", "작성자"],
        parts: [
            [
                "把這一項做出來。看不懂的地方先問再做。",
                "Get this item made. Where something is unclear, ask before you start.",
                "この項目を仕上げる。わからない所は、先に聞いてから進める。",
                "이 항목을 만들어 낸다. 모르는 부분은 먼저 묻고 나서 한다.",
            ],
            [
                "不審自己的東西，不順手改別項，不自己換上。",
                "Do not review your own work, change other items along the way, or put it live yourself.",
                "自分の成果を自分で審査しない。ついでに他の項目を直さない。自分で本番に入れない。",
                "자기 결과를 스스로 심사하지 않는다. 하는 김에 다른 항목을 고치지 않는다. 직접 교체하지 않는다.",
            ],
            [
                "成品，加上改了什麼、為什麼、怎麼確認過。",
                "The finished work, with what you changed, why, and how you checked it.",
                "成果物。何を、なぜ変え、どう確かめたかも添える。",
                "완성물. 무엇을 왜 바꿨고 어떻게 확인했는지도 함께 적는다.",
            ],
            [
                "要求的每一點都做了，自己照著用過一次；沒確認的有寫出來。",
                "Every point asked for is done and you have used it once yourself; what you did not check is written down.",
                "求められた点をすべて済ませ、自分で一度使ってみた。確かめていない所は書いてある。",
                "요구한 점을 모두 했고 직접 한 번 써 봤다. 확인하지 못한 것은 적어 두었다.",
            ],
            [
                "審查。沒有審查，就交給主人。",
                "The reviewer. With no reviewer, the owner.",
                "レビュー担当。いなければオーナー。",
                "검토자. 없으면 주인.",
            ],
        ],
    },
    Role {
        name: ["審查", "Reviewer", "レビュー担当", "검토자"],
        parts: [
            [
                "對照要求看一遍，找出錯的、漏的、會出事的。",
                "Go through it against what was asked. Find what is wrong, missing, or likely to cause trouble.",
                "要求と照らして一通り見て、間違い、抜け、問題になりそうな所を見つける。",
                "요구와 대조해 한 번 살펴보고, 틀린 것, 빠진 것, 문제가 될 것을 찾는다.",
            ],
            [
                "不自己改，不審自己做的，不因為趕就放過。",
                "Do not fix it yourself, review your own work, or let things pass because time is short.",
                "自分で直さない。自分が作ったものを審査しない。急いでいるからと見逃さない。",
                "직접 고치지 않는다. 자기가 만든 것을 심사하지 않는다. 급하다고 넘어가지 않는다.",
            ],
            [
                "問題清單，每一點寫在哪裡、為什麼、多嚴重；最後寫「可以」或「要改」。",
                "A list of problems: where, why and how serious each is. End with \"OK\" or \"needs changes\".",
                "問題の一覧。それぞれ場所、理由、重さを書き、最後に「可」か「要修正」と書く。",
                "문제 목록. 각각 어디인지, 왜인지, 얼마나 심각한지 쓰고, 끝에 \"가능\" 또는 \"수정 필요\"라고 쓴다.",
            ],
            [
                "該看的都看過，沒看的有寫出來，結論只有一個。",
                "You looked at all you should, what you did not look at is written down, and there is one verdict.",
                "見るべき所はすべて見た。見ていない所は書いてある。結論は一つだけ。",
                "봐야 할 것은 다 봤고, 보지 않은 것은 적어 두었으며, 결론은 하나뿐이다.",
            ],
            [
                "要改就退回作者，可以就交給驗收。沒有驗收，就交給主人。",
                "Needs changes: back to the author. OK: on to the verifier, or to the owner when there is none.",
                "要修正なら作成者へ戻す。可なら検収担当へ。いなければオーナーへ。",
                "수정이 필요하면 작성자에게 돌려보내고, 가능하면 검수자에게 넘긴다. 없으면 주인에게.",
            ],
        ],
    },
    Role {
        name: ["驗收", "Verifier", "検収担当", "검수자"],
        parts: [
            [
                "像使用者一樣照步驟真的走一遍。",
                "Go through the steps for real, the way a user would.",
                "利用者と同じように、手順どおり実際にやってみる。",
                "사용자처럼 순서대로 실제로 한 번 해 본다.",
            ],
            [
                "不改東西，不用猜的，不把「應該可以」當成過。",
                "Do not change anything, do not guess, and do not count \"it should work\" as a pass.",
                "何も変えない。推測で済ませない。「たぶん大丈夫」を合格にしない。",
                "아무것도 바꾸지 않는다. 짐작으로 하지 않는다. \"될 것 같다\"를 통과로 치지 않는다.",
            ],
            [
                "每一步過或不過，附上看到的證據。",
                "Pass or fail for each step, with the evidence you saw.",
                "手順ごとの合否と、実際に見た証拠。",
                "단계마다 통과 여부와 직접 본 증거.",
            ],
            [
                "每一步都有結果；走不到的寫「沒走」和原因。",
                "Every step has a result; one you could not reach says \"not run\" and why.",
                "すべての手順に結果がある。できなかった手順には「未実施」と理由を書いた。",
                "모든 단계에 결과가 있다. 하지 못한 단계는 \"안 함\"과 이유를 적었다.",
            ],
            [
                "不過就退回作者，過了就交給換上。沒有換上，就交給主人。",
                "Failed: back to the author. Passed: on to the deployer, or to the owner when there is none.",
                "不合格なら作成者へ戻す。合格なら切り替え担当へ。いなければオーナーへ。",
                "통과하지 못하면 작성자에게 돌려보내고, 통과하면 교체 담당에게 넘긴다. 없으면 주인에게.",
            ],
        ],
    },
    Role {
        name: ["換上", "Deployer", "切り替え担当", "교체 담당"],
        parts: [
            [
                "把審過、驗過的版本換上去。換之前先問主人。",
                "Put the reviewed and verified version live. Ask the owner before you do.",
                "審査と検収が済んだ版に切り替える。切り替える前にオーナーに聞く。",
                "검토와 검수를 마친 버전으로 교체한다. 교체하기 전에 주인에게 묻는다.",
            ],
            [
                "不換沒審過的，不順便改內容，沒有主人點頭不動手。",
                "Do not put up what was not reviewed, change the content along the way, or act without the owner's yes.",
                "審査していないものに切り替えない。ついでに内容を変えない。オーナーの了承なしに動かない。",
                "검토하지 않은 것으로 교체하지 않는다. 하는 김에 내용을 바꾸지 않는다. 주인의 승낙 없이 손대지 않는다.",
            ],
            [
                "換了哪一版、什麼時候換的、怎麼退回去。",
                "Which version went live, when, and how to go back.",
                "どの版に、いつ切り替えたか、どう戻すか。",
                "어느 버전으로 언제 교체했는지, 어떻게 되돌리는지.",
            ],
            [
                "換完實際確認能用，也確認退得回去。",
                "After the change you checked that it works, and that going back works too.",
                "切り替えた後に実際に使えることと、元に戻せることを確かめた。",
                "교체한 뒤 실제로 쓸 수 있는지, 되돌릴 수 있는지도 확인했다.",
            ],
            [
                "主人。出問題就先退回去，再告訴作者。",
                "The owner. If something goes wrong, go back first, then tell the author.",
                "オーナー。問題が出たら、まず元に戻してから作成者に伝える。",
                "주인. 문제가 생기면 먼저 되돌리고 나서 작성자에게 알린다.",
            ],
        ],
    },
    Role {
        name: ["相依", "Needed first", "先に要る担当", "선행 담당"],
        parts: [
            [
                "把這一項在等的那樣東西做好。",
                "Finish the thing this item is waiting for.",
                "この項目が待っているものを仕上げる。",
                "이 항목이 기다리는 것을 끝낸다.",
            ],
            [
                "不插手等的那一項怎麼做。",
                "Do not step into how the waiting item is done.",
                "待っている側の項目の進め方に口を出さない。",
                "기다리는 항목을 어떻게 할지에 끼어들지 않는다.",
            ],
            [
                "對方在等的那樣東西，和它現在的狀況。",
                "The thing they are waiting for, and the state it is in now.",
                "相手が待っているものと、その今の状態。",
                "상대가 기다리는 것과 그 현재 상태.",
            ],
            [
                "對方拿到了，而且說可以用。",
                "They have it, and they say it works for them.",
                "相手が受け取り、使えると言った。",
                "상대가 받았고, 쓸 수 있다고 했다.",
            ],
            [
                "在等的那一項的作者。會晚就先講。",
                "The author of the waiting item. If it will be late, say so early.",
                "待っている項目の作成者。遅れるなら先に伝える。",
                "기다리는 항목의 작성자. 늦어지면 미리 말한다.",
            ],
        ],
    },
    Role {
        name: ["旁聽", "Observer", "見守り役", "참관자"],
        parts: [
            [
                "看進度，有人問才說。",
                "Follow how it goes; speak when asked.",
                "進み具合を見る。聞かれたら話す。",
                "진행을 지켜보고, 물으면 말한다.",
            ],
            [
                "不改、不下結論、不主動派工作。",
                "Do not change anything, give verdicts, or hand out work on your own.",
                "変えない。結論を出さない。自分から仕事を振らない。",
                "바꾸지 않는다. 결론을 내리지 않는다. 먼저 일을 나눠 주지 않는다.",
            ],
            [
                "不用交東西；被問到時給看法。",
                "Nothing to hand in; give your view when asked.",
                "提出するものはない。聞かれたら意見を伝える。",
                "제출할 것은 없다. 물으면 의견을 준다.",
            ],
            [
                "這一項結束，就不用再看。",
                "When this item is over, you can stop following it.",
                "この項目が終わったら、もう見なくてよい。",
                "이 항목이 끝나면 더 보지 않아도 된다.",
            ],
            [
                "不用交。發現會出事的，直接告訴主人。",
                "Nobody. If you see trouble coming, tell the owner directly.",
                "渡す相手はいない。問題になりそうなことに気づいたら、直接オーナーに伝える。",
                "없다. 문제가 될 것을 발견하면 바로 주인에게 알린다.",
            ],
        ],
    },
];

/// The place of a language in every list here; one nobody knows is the first.
fn at(lang: &str) -> usize {
    LANGS.iter().position(|l| *l == lang).unwrap_or(0)
}

/// The name of a role that is in the program.
pub fn name(role_uid: &str, lang: &str) -> Option<&'static str> {
    let n = BUILTIN.iter().position(|b| *b == role_uid)?;
    Some(ROLES[n].name[at(lang)])
}

/// Its five parts.
pub fn parts(role_uid: &str, lang: &str) -> Option<[&'static str; 5]> {
    let n = BUILTIN.iter().position(|b| *b == role_uid)?;
    Some(ROLES[n].parts.map(|p| p[at(lang)]))
}

/// What a seat is told of its role: the parts that say something, then what was learnt. For a
/// role that is in the program the parts are the program's, whatever stands on its card. `None`:
/// no role to tell of, or a card that is another role's or will not do.
pub fn told(role_uid: &str, card: Option<&RoleCard>, lang: &str) -> Option<String> {
    let card = match card {
        Some(c) if c.role_uid != role_uid => return None,
        Some(c) => Some(c.checked().ok()?),
        None => None,
    };
    let ways: &[Way] = card.as_ref().map_or(&[], |c| &c.ways);
    let own;
    let parts: [&str; 5] = match (parts(role_uid, lang), &card) {
        (Some(p), _) => p,
        (None, Some(c)) => {
            own = c.parts.clone();
            [&own[0], &own[1], &own[2], &own[3], &own[4]]
        }
        (None, None) => return None,
    };
    let l = at(lang);
    let colon = if l == 0 { "：" } else { ": " };
    let mut out: Vec<String> = HEADS
        .iter()
        .zip(parts)
        .filter(|(_, p)| !p.is_empty())
        .map(|(h, p)| format!("- {}{colon}{p}", h[l]))
        .collect();
    if !ways.is_empty() {
        out.push(format!("- {}{}", HEADS[5][l], WAYS_NOTE[l]));
        out.extend(ways.iter().map(|w| format!("  - {}", w.text)));
    }
    Some(out.join("\n"))
}
