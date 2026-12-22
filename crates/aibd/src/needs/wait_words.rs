//! Whether the last words of a turn say that the AI waits for the person to decide.
//!
//! **Built to miss rather than to be wrong**: a missed one is what there was before this; a wrong
//! one costs the seat a few more words. So only set phrases count, in the turn's last
//! paragraphs, and not in a clause that says the opposite, tells of what was decided, or only
//! supposes it. What is quoted or in code is not the AI's own word and is not looked at. Four
//! languages, and simplified Chinese. The words of a real turn never leave the seat's machine:
//! [`super::ask_card`] asks this inside the seat's own hook.

/// The paragraphs looked at, from the end: 「等你決定:」 and its list are two or three.
const BLOCKS: usize = 3;
/// And at most this many characters of them.
const CHARS: usize = 900;

/// A phrase that says it waits, whatever is around it but [`NOT`] and [`IF`].
const WAITS: &[&str] = &[
    // zh-TW, zh-CN
    "等你決定",
    "等您決定",
    "等你做決定",
    "等你的決定",
    "等你選",
    "等您選",
    "等你挑",
    "等你點頭",
    "等你同意",
    "等您同意",
    "等你確認",
    "等您確認",
    "等你回覆",
    "等你回答",
    "等你拍板",
    "請你決定",
    "請您決定",
    "請選一個",
    "請你選一個",
    "請您選一個",
    "請選其中",
    "要你決定",
    "需要你決定",
    "需要您決定",
    "需要你的決定",
    "需要你選",
    "你要選哪",
    "你要哪一個",
    "你要哪個",
    "你想要哪",
    "您要哪一個",
    "你選哪",
    "由你決定",
    "等你决定",
    "等您决定",
    "等你选",
    "等你确认",
    "等你回复",
    "等你同意",
    "请你决定",
    "请您决定",
    "请选一个",
    "请你选一个",
    "需要你决定",
    "你要选哪",
    "你要哪个",
    "你想要哪",
    // en
    "waiting for your decision",
    "waiting on your decision",
    "waiting for you to decide",
    "waiting for you to choose",
    "waiting for you to pick",
    "waiting for your choice",
    "waiting for your answer",
    "waiting for your reply",
    "waiting for your approval",
    "waiting for your go-ahead",
    "waiting for your confirmation",
    "waiting on you to decide",
    "awaiting your decision",
    "awaiting your approval",
    "need your decision",
    "need you to decide",
    "need you to choose",
    "need you to pick",
    "it's your call",
    "this is your call",
    "it is your call",
    "which one do you want",
    "which do you want",
    "which one would you",
    "which would you prefer",
    "which would you like",
    "which do you prefer",
    "which option do you",
    "which option would you",
    "please pick one",
    "please choose one",
    "please choose between",
    "let me know which one",
    "let me know which option",
    "tell me which one",
    "tell me which option",
    // ja
    "決定をお待ち",
    "判断をお待ち",
    "選択をお待ち",
    "承認をお待ち",
    "確認をお待ち",
    "指示をお待ち",
    "返事をお待ち",
    "返答をお待ち",
    "回答をお待ち",
    "決めてください",
    "ご判断ください",
    "ご判断をお願い",
    "どちらにしますか",
    "どれにしますか",
    "どちらがよろしい",
    "どちらがいいですか",
    "どれがいいですか",
    "どれか選んでください",
    "どちらか選んでください",
    "一つ選んでください",
    "1つ選んでください",
    "いずれかを選んでください",
    "いずれかをお選びください",
    // ko
    "결정을 기다리",
    "선택을 기다리",
    "승인을 기다리",
    "확인을 기다리",
    "답변을 기다리",
    "답을 기다리",
    "결정해 주세요",
    "결정해주세요",
    "하나를 선택해",
    "하나를 골라",
    "하나 골라",
    "어느 쪽으로 할까요",
    "어느 것으로 할까요",
    "어떤 것으로 할까요",
    "어느 쪽을 원하",
    "어떤 것을 원하",
    "어느 것을 원하",
];

/// In the same clause: it does not wait, it tells of another time, or of somebody else.
const NOT: &[&str] = &[
    "不用",
    "不需",
    "不必",
    "無需",
    "无需",
    "沒有",
    "没有",
    "不是",
    "不再",
    "不會",
    "不会",
    "不等",
    "已經",
    "已经",
    "剛才",
    "刚才",
    "之前",
    "上次",
    "原本",
    "昨天",
    "寫著",
    "顯示",
    "改成",
    "no need",
    "not ",
    "n't ",
    "without ",
    "no longer",
    "already",
    "earlier",
    "previously",
    "was waiting",
    "were waiting",
    "stopped waiting",
    "says",
    "said",
    "shows",
    "label",
    "ません",
    "不要",
    "待たず",
    "待たない",
    "すでに",
    "既に",
    "先ほど",
    "以前",
    "と表示",
    "없이",
    "없습니다",
    "없어요",
    "않",
    "이미",
    "아까",
    "이전",
    "라고 표시",
];

/// At the head of its clause, or of the one before it: it only supposes.
const IF: &[&str] = &[
    "如果",
    "若",
    "假如",
    "要是",
    "萬一",
    "以後",
    "之後",
    "下次",
    "if ",
    "when ",
    "whenever ",
    "unless ",
    "in case ",
    "should you ",
    "もし",
    "場合",
    "今後",
    "次回",
    "만약",
    "경우",
    "나중에",
    "다음에",
];

/// Right after a phrase: it names a thing (「等你決定的那張卡」, 기다리는 카드), it says of nothing
/// that it waits now.
const NAMES_A_THING: &[char] = &[
    '的', '那', '時', '时', '之', '後', '后', '過', '过', '는', '던', '기',
];

/// Whether `clause` holds one of [`WAITS`] that is no name of a thing.
fn says_so(clause: &str) -> bool {
    WAITS.iter().any(|w| {
        let after = clause.match_indices(w).map(|(i, w)| &clause[i + w.len()..]);
        let mut each = after.map(|a| !a.starts_with(NAMES_A_THING));
        each.any(|own| own)
    })
}

/// The text with its code and what it quotes taken out.
fn own_words(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut code = false;
    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            code = !code;
            continue;
        }
        if !code && !t.starts_with('>') {
            out.push_str(line);
        }
        out.push('\n');
    }
    for (a, b) in [
        ('`', '`'),
        ('「', '」'),
        ('『', '』'),
        ('“', '”'),
        ('"', '"'),
    ] {
        out = without_pairs(&out, a, b);
    }
    out
}

/// `s` without what stands between `open` and the next `close` of the same line.
fn without_pairs(s: &str, open: char, close: char) -> String {
    let mut out = String::with_capacity(s.len());
    for line in s.split_inclusive('\n') {
        let mut rest = line;
        while let Some(i) = rest.find(open) {
            let after = &rest[i + open.len_utf8()..];
            let Some(j) = after.find(close) else { break };
            out.push_str(&rest[..i]);
            rest = &after[j + close.len_utf8()..];
        }
        out.push_str(rest);
    }
    out
}

/// The last paragraphs, at most [`BLOCKS`] and [`CHARS`].
fn tail(s: &str) -> String {
    let mut blocks: Vec<String> = Vec::new();
    let mut now = String::new();
    for line in s.lines() {
        if line.trim().is_empty() {
            if !now.is_empty() {
                blocks.push(std::mem::take(&mut now));
            }
        } else {
            now.push_str(line);
            now.push('\n');
        }
    }
    if !now.is_empty() {
        blocks.push(now);
    }
    let from = blocks.len().saturating_sub(BLOCKS);
    let last = blocks[from..].concat();
    let skip = last.chars().count().saturating_sub(CHARS);
    last.chars().skip(skip).collect()
}

/// Whether `text`, all an AI said at the end of its turn, says that it waits for the person to
/// decide.
pub fn waits(text: &str) -> bool {
    let t = tail(&own_words(text)).to_lowercase().replace('’', "'");
    let ends = ['。', '！', '？', '!', '?', '；', ';', '\n'];
    let commas = ['，', ',', '、', '：', ':', '('];
    // "a.b" is no end of a sentence; ". " is
    let t = t.replace(". ", "\n");
    t.split(ends).any(|sentence| {
        let mut before = "";
        sentence.split(commas).any(|clause| {
            let c = clause.trim_start_matches([' ', '-', '*', '#', '•']);
            let supposes = |c: &str| IF.iter().any(|w| c.starts_with(w) || c.contains("場合"));
            let hit = says_so(c)
                && !NOT.iter().any(|w| c.contains(w))
                && !supposes(c)
                && !supposes(before);
            before = c;
            hit
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The last words of turns that do wait, a few as an AI would write them.
    const DO: &[&str] = &[
        "兩個做法都可以。\n\n1. 改資料表,之後好查\n2. 只改頁面,今天就好\n\n等你決定。",
        "測試都過了。要不要合併,等你決定。",
        "我停在這裡,等你選一個再往下做。",
        "這會刪掉舊的紀錄,需要你決定。",
        "你要哪一個?A 快但貴,B 慢但免費。",
        "**等你確認**:要不要推上去?",
        "分支推好了,PR 沒開,等你點頭。",
        "你想要哪種?\n\n- 深色\n- 淺色\n- 跟著系統",
        "两个方案都行,等你决定。",
        "请你选一个:甲或乙。",
        "Both work.\n\n1. Rewrite the table\n2. Patch the page\n\nWhich one do you want?",
        "The tests pass. I'm waiting for your go-ahead before I push.",
        "This deletes the old rows, so I need you to decide.",
        "It’s your call: keep the cache or drop it.",
        "Let me know which option you'd like and I'll carry on.",
        "I stopped here. Waiting for your decision.",
        "どちらにしますか?\n\n- A 案: 速い\n- B 案: 安い",
        "テストは通りました。マージするかどうか、ご判断をお願いします。",
        "ここで止めています。決定をお待ちしています。",
        "次の 3 つから一つ選んでください。",
        "테스트는 통과했습니다. 병합할지 결정해 주세요.",
        "여기서 멈췄습니다. 결정을 기다리고 있습니다.",
        "둘 다 됩니다. 어느 쪽으로 할까요?",
        "다음 중 하나를 선택해 주세요.\n\n1. 지금\n2. 내일",
    ];

    /// Ones that do not: work done, work going on, other people's waits, what was decided, what
    /// is only supposed, words quoted or in code, an offer of more.
    const DO_NOT: &[&str] = &[
        "改好了,測試都過。",
        "還在跑,大約再十分鐘。",
        "不用等你決定,我照建議先做了。",
        "這件不需要你決定,是我可以自己改回來的。",
        "如果之後要換,再請你決定。",
        "若兩邊都失敗,會等你確認才重試。",
        "上次等你決定的那件已經做完了。",
        "畫面上寫著「等你決定」的那張卡修好了。",
        "把按鈕的字從 `等你決定` 改成 `待決`。",
        "照你選的 B 做完了。",
        "按「設定」,選「深色」就好了。",
        "請確認網路有連上,再按一次登入。",
        "我在等另一席審完,審完就合。",
        "你決定的三件都寫進去了。",
        "需要的話我可以再補測試。",
        "還有問題再跟我說。",
        "> 等你決定\n\n這句是舊的說明,已刪掉。",
        "```\necho 等你決定\n```\n\n指令跑完了。",
        "要開哪一席由排程決定。",
        "要你決定的事集中在「待決」。",
        "等你確認那一行補上英日韓。",
        "결정을 기다리는 카드를 모았습니다.",
        "这个不用等你决定,我先做了。",
        "Done. All tests pass.",
        "Still running; about ten more minutes.",
        "No need to decide anything, I'm not waiting for your decision.",
        "I went ahead without waiting for your approval, as you said earlier.",
        "If both fail, I will stop and I'm waiting for your answer then.",
        "The card that says \"waiting for your decision\" is fixed.",
        "The label is now `waiting for your answer`.",
        "I picked the one you chose yesterday and finished it.",
        "Let me know if you want anything else.",
        "Waiting for the reviewer to finish, then I'll merge.",
        "The user can choose which one to open.",
        "Your callback is registered and your call stack is fine.",
        "Choose Settings, then Dark.",
        "When it fails, tell me which one it was in the log.",
        "完了しました。テストはすべて通っています。",
        "まだ実行中です。あと 10 分ほどです。",
        "ご判断をお願いする必要はありません。先に進めました。",
        "もし失敗したら、決定をお待ちします。",
        "先ほど決定をお待ちしていた件は終わりました。",
        "「決定をお待ちしています」という表示を直しました。",
        "レビューが終わるのを待っています。",
        "ほかにあればお知らせください。",
        "設定を開き、ダークを選んでください。",
        "완료했습니다. 테스트가 모두 통과했습니다.",
        "아직 실행 중입니다. 10분쯤 더 걸립니다.",
        "결정을 기다리지 않고 먼저 진행했습니다.",
        "만약 실패하면 결정을 기다리겠습니다.",
        "아까 결정을 기다리던 건은 끝났습니다.",
        "\"결정을 기다리는 중\" 표시를 고쳤습니다.",
        "리뷰가 끝나기를 기다리고 있습니다.",
        "설정을 열고 다크를 선택해 주세요.",
        "더 필요한 것이 있으면 알려 주세요.",
        "",
    ];

    // NDW1 every one that waits is seen, in the four languages
    #[test]
    fn a_turn_that_waits_for_the_person_is_seen() {
        let missed: Vec<&&str> = DO.iter().filter(|t| !waits(t)).collect();
        assert!(missed.is_empty(), "reason: missed {missed:#?}");
    }

    // NDW2 and none of the others is taken for one
    #[test]
    fn a_turn_that_does_not_is_left_alone() {
        let wrong: Vec<&&str> = DO_NOT.iter().filter(|t| waits(t)).collect();
        assert!(wrong.is_empty(), "reason: wrong {wrong:#?}");
    }

    // NDW3 only the end counts: a question asked and worked past is no wait
    #[test]
    fn only_the_end_of_the_turn_counts() {
        let long = format!("等你決定。\n\n{}", "做完一段。\n\n".repeat(5));
        assert!(!waits(&long), "reason: old_words_counted");
        let open = format!("{}等你決定。", "做完一段。\n\n".repeat(5));
        assert!(waits(&open), "reason: end_not_looked_at");
    }
}
