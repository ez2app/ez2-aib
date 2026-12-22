//! What aibd itself says in a bot seat's conversation, in the page's language (R22). The carriers
//! write their lines in Traditional Chinese, each opening with [`BY_AIBD`]; the one place they
//! leave by (`duet_mailbox`'s live `reply`) puts them through [`in_lang`]. A bot's own answer
//! never opens that way and is never touched.

use super::limits::BY_AIBD;

/// [`BY_AIBD`] in English, Japanese and Korean.
const BY: [&str; 3] = ["(from aibd) ", "（aibd より）", "(aibd가 대신 보냄) "];

/// Each line as it is written, then in English, Japanese and Korean; `{0}` is what changes.
#[rustfmt::skip]
const LINES: &[[&str; 4]] = &[
    ["這封有 {0} 字，超過 {1} 一封 {2} 字的上限，沒有寄出。請分成幾封，或把長文改成附件再送。",
     "This message has {0} characters, over the limit of {2} for one letter to {1}, so it was not sent. Split it, or send the long text as an attachment.",
     "このメッセージは {0} 文字で、{1} への 1 通の上限 {2} 文字を超えるため送っていません。分けるか、長い文は添付にしてください。",
     "이 메시지는 {0}자로 {1}에게 보내는 한 통의 상한 {2}자를 넘어 보내지 않았습니다. 나누어 보내거나 긴 글은 첨부로 보내세요."],
    ["這封有 {0} 字，超過上限 {1} 字，沒有送出。請拆成幾封再送。",
     "This message has {0} characters, over the limit of {1}, so it was not sent. Split it and send again.",
     "このメッセージは {0} 文字で、上限の {1} 文字を超えるため送っていません。分けて送ってください。",
     "이 메시지는 {0}자로 상한 {1}자를 넘어 보내지 않았습니다. 나누어 다시 보내세요."],
    ["圖片沒有送出：只收 PNG、JPEG、GIF、WebP，一封最多 4 張、每張 5 MB 以內。",
     "The picture was not sent: PNG, JPEG, GIF and WebP only, at most 4 in one letter and 5 MB each.",
     "画像は送っていません。PNG、JPEG、GIF、WebP のみ、1 通に最大 4 枚、1 枚 5 MB までです。",
     "그림을 보내지 않았습니다. PNG, JPEG, GIF, WebP만 되고 한 통에 최대 4장, 한 장에 5 MB까지입니다."],
    ["這個 bot 還沒設定網址和模型，請到 BOT 串接外掛設好再送。",
     "This bot's address and model are not set yet. Set them in the BOT 串接 plugin, then send again.",
     "この bot のアドレスとモデルが未設定です。「BOT 串接」プラグインで設定してから送ってください。",
     "이 bot의 주소와 모델이 아직 없습니다. 「BOT 串接」 플러그인에서 설정한 뒤 다시 보내세요."],
    ["這台電腦還沒放這個 bot 的金鑰，或金鑰檔讀不到，請到 BOT 串接外掛放好再送。",
     "This computer has no key for this bot, or the key file cannot be read. Save it in the BOT 串接 plugin, then send again.",
     "このコンピューターにこの bot のキーがないか、キーファイルを読み取れません。「BOT 串接」プラグインで保存してから送ってください。",
     "이 컴퓨터에 이 bot의 키가 없거나 키 파일을 읽을 수 없습니다. 「BOT 串接」 플러그인에서 저장한 뒤 다시 보내세요."],
    ["金鑰沒放好，或對方不接受這把金鑰，請到 BOT 串接外掛檢查。",
     "The key is missing or is not accepted. Check it in the BOT 串接 plugin.",
     "キーがないか、受け付けられません。「BOT 串接」プラグインで確認してください。",
     "키가 없거나 받아들여지지 않습니다. 「BOT 串接」 플러그인에서 확인하세요."],
    ["對方不接受這把金鑰（可能打錯、過期或被停用），請換一把再試。",
     "The key is not accepted (mistyped, expired or disabled). Try another one.",
     "このキーは受け付けられません（入力ミス、期限切れ、無効化の可能性）。別のキーで試してください。",
     "이 키를 받지 않습니다(잘못 입력, 만료 또는 비활성화). 다른 키로 시도하세요."],
    ["對方拒收這封信（代碼 {0}），多半是模型名稱或內容不合規定。",
     "The message was refused (code {0}), most likely because of the model name or the content.",
     "メッセージが拒否されました（コード {0}）。モデル名か内容が原因の可能性が高いです。",
     "메시지가 거절되었습니다(코드 {0}). 모델 이름이나 내용 때문일 가능성이 큽니다."],
    ["對方忙線或暫時故障（代碼 {0}），請稍後再送。",
     "The other side is busy or down for now (code {0}). Send again later.",
     "相手が混雑中か一時的に故障中です（コード {0}）。後でもう一度送ってください。",
     "상대가 바쁘거나 일시적으로 고장입니다(코드 {0}). 나중에 다시 보내세요."],
    ["連不上對方，或等了 {0} 秒還沒有回應。",
     "The other side could not be reached, or did not answer within {0} seconds.",
     "相手に接続できないか、{0} 秒待っても応答がありませんでした。",
     "상대에 연결할 수 없거나 {0}초 동안 응답이 없었습니다."],
    ["對方回了一封空的回覆。",
     "The reply that came back was empty.",
     "空の返信が返ってきました。",
     "빈 답장이 돌아왔습니다."],
    ["{0} 24 小時內已送滿 {1} 封（每日上限，外掛頁可調），這封先排著沒有丟，大約 {2} 小時後會自動送出。",
     "{0} has had {1} letters in 24 hours, the daily limit (change it on the plugin page). This one waits, it is not lost, and goes by itself in about {2} hours.",
     "{0} への送信が 24 時間で {1} 通になり、1 日の上限に達しました（プラグインのページで変更可）。このメッセージは失われず待機し、約 {2} 時間後に自動で送られます。",
     "{0}에 24시간 동안 {1}통을 보내 하루 상한에 닿았습니다(플러그인 페이지에서 변경 가능). 이 메시지는 사라지지 않고 기다렸다가 약 {2}시간 뒤 자동으로 보내집니다."],
    ["{0} 的每日用量紀錄讀不到，為了不多花錢先不送，這封排著沒有丟；請到 BOT 串接外掛頁看一下。",
     "The daily record of {0} cannot be read, so nothing is sent for now, to avoid extra cost. This message waits and is not lost. Look at the BOT 串接 plugin page.",
     "{0} の 1 日の利用記録を読み取れません。余計な費用を避けるため今は送らず、このメッセージは失われず待機しています。「BOT 串接」プラグインのページを確認してください。",
     "{0}의 하루 사용 기록을 읽을 수 없어 추가 비용을 막기 위해 지금은 보내지 않습니다. 이 메시지는 사라지지 않고 기다립니다. 「BOT 串接」 플러그인 페이지를 확인하세요."],
    ["這封排進 Codex 桌面版已經超過 7 天，一直沒有輪到，不再等它的回覆。",
     "This message has been in the Codex desktop app's queue for more than 7 days without its turn, so its reply is no longer awaited.",
     "このメッセージは Codex デスクトップ版の待ち行列で 7 日を超えても順番が来ないため、返信を待つのをやめました。",
     "이 메시지는 Codex 데스크톱 앱 대기열에서 7일이 넘도록 차례가 오지 않아 답장을 더 기다리지 않습니다."],
    ["Dots 這一輪跑完了，但沒有留下文字回覆。",
     "Dots finished this turn but left no written reply.",
     "Dots はこの回を終えましたが、文字の返信はありませんでした。",
     "Dots가 이번 차례를 마쳤지만 글로 된 답은 없습니다."],
    ["Dots 這一輪沒有跑完（{0}），可以在 Codex 桌面版看原因。",
     "Dots did not finish this turn ({0}). The Codex desktop app shows why.",
     "Dots はこの回を最後まで実行できませんでした（{0}）。理由は Codex デスクトップ版で確認できます。",
     "Dots가 이번 차례를 끝내지 못했습니다({0}). 이유는 Codex 데스크톱 앱에서 볼 수 있습니다."],
    ["Codex 桌面版拒收這封信：{0}",
     "The Codex desktop app refused this message: {0}",
     "Codex デスクトップ版がこのメッセージを拒否しました：{0}",
     "Codex 데스크톱 앱이 이 메시지를 거절했습니다: {0}"],
    ["{0}的送法還沒接上，這封沒有寄出。",
     "{0} is not connected yet, so this message was not sent.",
     "{0} はまだ接続されていないため、このメッセージは送っていません。",
     "{0}은(는) 아직 연결되지 않아 이 메시지를 보내지 않았습니다."],
    ["這個 bot", "This bot", "この bot", "이 bot"],
    ["（沒有說明）", "(no reason given)", "（説明なし）", "(설명 없음)"],
    ["還沒設定 Codex 桌面版的位址和對話編號",
     "The Codex desktop app's address and conversation ID are not set yet",
     "Codex デスクトップ版のアドレスと会話 ID が未設定です",
     "Codex 데스크톱 앱의 주소와 대화 ID를 아직 설정하지 않았습니다"],
    ["連不上 Codex 桌面版（App Server 沒開，或位址設錯）；先打開 Codex 桌面版和它的 App Server",
     "The Codex desktop app cannot be reached (its App Server is not on, or the address is wrong). Open the app and its App Server first",
     "Codex デスクトップ版に接続できません（App Server が起動していないか、アドレスの誤り）。先にアプリと App Server を開いてください",
     "Codex 데스크톱 앱에 연결할 수 없습니다(App Server가 꺼져 있거나 주소가 잘못됨). 먼저 앱과 App Server를 여세요"],
    ["這個位址有東西在聽，但不是 Codex 的 App Server",
     "Something answers at this address, but it is not Codex's App Server",
     "このアドレスで応答はありますが、Codex の App Server ではありません",
     "이 주소에서 응답은 있지만 Codex의 App Server가 아닙니다"],
    ["連上 Codex 桌面版後斷線，或等太久沒回應，稍後再試",
     "The Codex desktop app was reached, then the line dropped or it took too long. Try again later",
     "Codex デスクトップ版に接続後、切断されたか応答が遅すぎました。後でもう一度試してください",
     "Codex 데스크톱 앱에 연결된 뒤 끊겼거나 응답이 너무 늦었습니다. 나중에 다시 시도하세요"],
    ["這版 Codex 的 App Server 沒有對話佇列，請把 Codex 更新到新版",
     "This Codex version's App Server has no conversation queue. Update Codex",
     "この版の Codex の App Server には会話の待ち行列がありません。Codex を更新してください",
     "이 버전의 Codex App Server에는 대화 대기열이 없습니다. Codex를 업데이트하세요"],
    ["Codex 桌面版找不到這個對話編號，請確認編號，或先在桌面版打開那條對話",
     "The Codex desktop app does not know this conversation ID. Check the ID, or open that conversation in the app first",
     "Codex デスクトップ版でこの会話 ID が見つかりません。ID を確認するか、先にアプリでその会話を開いてください",
     "Codex 데스크톱 앱에서 이 대화 ID를 찾을 수 없습니다. ID를 확인하거나 먼저 앱에서 그 대화를 여세요"],
    ["Codex 桌面版拒絕了這次要求",
     "The Codex desktop app refused this request",
     "Codex デスクトップ版がこの要求を断りました",
     "Codex 데스크톱 앱이 이 요청을 거절했습니다"],
];

/// A line aibd wrote (it opens with [`BY_AIBD`]) in the page's language `lang` (`en`, `ja`, `ko`;
/// anything else: as it is). One that is in no table keeps its words.
pub fn in_lang(lang: &str, text: &str) -> String {
    let n = match lang {
        "en" => 1,
        "ja" => 2,
        "ko" => 3,
        _ => return text.to_owned(),
    };
    match text.strip_prefix(BY_AIBD) {
        Some(rest) => format!("{}{}", BY[n - 1], of(n, rest)),
        None => text.to_owned(),
    }
}

fn of(n: usize, words: &str) -> String {
    for line in LINES {
        if let Some(values) = values(line[0], words) {
            return values
                .iter()
                .enumerate()
                .fold(line[n].to_owned(), |s, (i, v)| {
                    s.replace(&format!("{{{i}}}"), &of(n, v))
                });
        }
    }
    words.to_owned()
}

/// What stands at `{0}`, `{1}`… when `words` has the shape `shape`.
fn values<'a>(shape: &str, words: &'a str) -> Option<Vec<&'a str>> {
    let mut out = Vec::new();
    let (first, mut shape) = shape.split_once('{').unwrap_or((shape, ""));
    let mut rest = words.strip_prefix(first)?;
    while let Some((_, after)) = shape.split_once('}') {
        let (fixed, next) = after.split_once('{').unwrap_or((after, ""));
        let at = if next.is_empty() {
            rest.len()
                .checked_sub(fixed.len())
                .filter(|_| rest.ends_with(fixed))?
        } else {
            rest.find(fixed)?
        };
        out.push(&rest[..at]);
        rest = &rest[at + fixed.len()..];
        shape = next;
    }
    rest.is_empty().then_some(out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn chinese(s: &str) -> bool {
        // the plugin's own name stays as the page shows it
        s.replace("BOT 串接", "")
            .chars()
            .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
    }

    /// Every line the carriers' files write (`"…"` with Chinese in it, outside their tests), with
    /// a value in each `{}`.
    fn written(src: &str, from: &str, to: &str) -> Vec<String> {
        let code = src.split("#[cfg(test)]").next().unwrap();
        let a = code.find(from).unwrap();
        let b = a + code[a..].find(to).unwrap();
        code[a..b]
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .filter_map(|l| {
                let (_, r) = l.split_once('"')?;
                let (w, _) = r.rsplit_once('"')?;
                chinese(w).then(|| w.to_owned())
            })
            .map(|w| {
                let w = w.strip_prefix("{BY_AIBD}").unwrap_or(&w);
                let w = w
                    .strip_prefix("{}{name}")
                    .map_or(w.to_owned(), |r| format!("{{name}}{r}"));
                let mut out = String::new();
                let mut rest = w.as_str();
                while let Some((l, r)) = rest.split_once('{') {
                    out.push_str(l);
                    out.push('7');
                    rest = r.split_once('}').unwrap().1;
                }
                out + rest
            })
            .collect()
    }

    #[test]
    fn every_line_aibd_writes_has_four_languages() {
        let mut all = Vec::new();
        for (src, from, to) in [
            (include_str!("limits.rs"), "pub fn too_long_line", "\n}"),
            (include_str!("day_cap.rs"), "pub fn cap_line", "\n}"),
            (include_str!("api_pass.rs"), "pub fn failed_line", "\n}"),
            (include_str!("transport_api.rs"), "pub fn words", "\n    }"),
            (
                include_str!("codex_pass.rs"),
                "for p in &old",
                "rows.reply(",
            ),
            (
                include_str!("transport_codex.rs"),
                "Failure::Refused(m)",
                "\n",
            ),
            (
                include_str!("../duet_mailbox.rs"),
                "for w in rows.waiting(seat) {\n        let said",
                "not_carried",
            ),
            (include_str!("transport_codex.rs"), "fn short(", "\n}"),
            (
                include_str!("transport_codex.rs"),
                "pub fn match_turns",
                "\n}",
            ),
        ] {
            let got = written(src, from, to);
            assert!(!got.is_empty(), "nothing read after {from}");
            all.extend(got);
        }
        for reason in [
            "codex_not_set",
            "codex_no_server",
            "codex_not_app_server",
            "codex_lost",
            "codex_no_queue",
            "codex_no_thread",
            "codex_refused",
        ] {
            all.push(super::super::transport_codex::say(reason).to_owned());
        }
        assert!(all.len() >= 25, "{all:?}");
        for w in &all {
            for lang in ["en", "ja", "ko"] {
                let said = in_lang(lang, &format!("{BY_AIBD}{w}"));
                assert!(
                    said != format!("{BY_AIBD}{w}") && !said.contains(w.as_str()),
                    "reason: line_only_in_chinese {lang} {w}"
                );
                if lang != "ja" {
                    assert!(!chinese(&said), "reason: chinese_left {lang} {said}");
                }
                assert_eq!(
                    said.matches('7').count(),
                    w.matches('7').count(),
                    "reason: value_lost {lang} {said}"
                );
            }
            assert_eq!(in_lang("zh-TW", w), *w);
        }
    }

    #[test]
    fn values_are_kept_and_a_bots_own_words_are_not_touched() {
        let l = format!("{BY_AIBD}這封有 9120 字，超過 Grok API（bot） 一封 8000 字的上限，沒有寄出。請分成幾封，或把長文改成附件再送。");
        assert_eq!(
            in_lang("en", &l),
            "(from aibd) This message has 9120 characters, over the limit of 8000 for one letter to Grok API（bot）, so it was not sent. Split it, or send the long text as an attachment."
        );
        // a value that is itself a line
        assert_eq!(
            in_lang(
                "ko",
                &format!("{BY_AIBD}Codex 桌面版拒收這封信：（沒有說明）")
            ),
            "(aibd가 대신 보냄) Codex 데스크톱 앱이 이 메시지를 거절했습니다: (설명 없음)"
        );
        for own in ["對方回了一封空的回覆。", "已放好 a.html", ""] {
            assert_eq!(in_lang("en", own), own, "reason: bots_words_changed");
        }
    }
}
