// AI 開發流程:總結與組隊(dev-flow.html 打開一個專案後的「總結」「組隊」;乙段 5.2.1、5.2.2、5.2.4 做法 r3b,
// 18992 r1 M1 M2 L1 L2、r2 N1,aeb5c r3 L1、r3b N1;規定 R14、R15、R16、R22、R23、R24、R33)。
// 規矩:
//   1. 只用 /api/v1:讀 GET /api/v1/dev-flow/projects/{id}/summary、/team、/breakdown(項目名稱、tree_rev);
//      寫 POST /api/v1/act:dev_flow_summary_start、dev_flow_summary_seat、dev_flow_summary_go、dev_flow_team_edit、
//      dev_flow_team_restore,修正走既有的 dev_flow_item_undefer、dev_flow_item_move,開 AI 走 seat_open(同組隊 5.2.3),
//      記進任務走 dev_flow_item_assign,新角色走 role_add(crates/aibd/docs/dev-flow-api.md)。
//   2. 不輪詢(R15、R16):不自己接事件串流,只聽 dev-flow.js 轉來的每一塊('dfw:event');EV_READ 那幾種才重讀;
//      打開專案、回到前景、自己做完一件事時讀一次;藏起來不讀不畫。一輪最多等多久是 AIB 的計時器,這裡不計時。
//   3. AI 說的話、項目名稱是別人的字:一律 textContent,不用 HTML 字串。
//   4. 按「產生總結」前出一列「讀 N 字 × M 家」,N 是 AIB 算的;一家開一個只讀的 AI(seat_open mode safe,不給工作夾),
//      開好了把它交給 AIB(dev_flow_summary_seat),開不成也告訴 AIB 是「沒開」,其他家照讀。讀的內容 AIB 自己給、自己收。
//   5. 不能選的品牌照樣列出,原因照實寫(18992 r1 M1);沒報過模型的品牌寫「開了才知道」,不自己編(r3 L2)。
//   6. 每按一次新鑰匙;連不上之後同一件事再按,送同一把(不會做兩次)。
//   7. 畫面不出現內部名字(R23);字四語(R22),語系同工作區(aib.ws.lang),四語同 docs/i18n/GLOSSARY-aib2.json 的
//      ui.devflow.summary.*、ui.devflow.team.*。
'use strict';
(() => {
  const KEY = 'aib.page_credential'; // 同 dev-flow.js:配對交換頁存在這個分頁的 sessionStorage
  const EV_READ = ['dev_flow.summary.started', 'dev_flow.summary.heard', 'dev_flow.summary.made', 'dev_flow.team.planned', 'dev_flow.breakdown.made'];
  const EV_SEAT = ['session.queued', 'session.started', 'session.exited', 'seat.archived']; // 這一隊有人開好了才看:排隊的輪到了、停了、關了
  const READ_PERSONA = 'aib000'; // 讀拆解的 AI 用內建人格;它沒有工具,只回一段字
  const KINDS = ['missing_prereq', 'wrong_order', 'waits', 'longest', 'earliest', 'reviews', 'deferred'];
  const ENDS = ['replied', 'unreadable', 'timeout', 'not_opened', 'failed'];
  const W_ALL = {
    'zh-TW': { s_head: "總結", s_none: "拆解好之後，可以請幾家 AI 各讀一次，看順序對不對。", s_pick: "請哪幾家讀", s_cant: "這個品牌在這台不能開只讀的 AI", s_no_wire: "這一版還讀不到這個品牌的回覆", s_confirm: "讀 {n} 字 × {m} 家", s_go: "產生總結", s_opening: "正在開 {brand} …", s_running: "讀到一半:{ended}/{n} 家讀完", s_change: "先改 {n} 個地方再開始", s_ok: "順序可以", s_stale: "順序改過了，要重新算", s_again: "重新算", s_prev: "上一版 {p} 條，這一版剩 {n} 條", s_k_missing_prereq: "少了前面", s_k_wrong_order: "順序反了", s_k_waits: "要等", s_k_longest: "最久", s_k_earliest: "最早能試", s_k_reviews: "審查要多久", s_k_deferred: "先不做的影響", s_fix_undefer: "加回來", s_fix_swap: "換過來", s_fix_front: "排到前面", s_aib: "AIB 也看到", s_by: "{brands} 說", s_model_unknown: "開了才知道", s_e_replied: "回了", s_e_unreadable: "讀不懂", s_e_timeout: "逾時", s_e_not_opened: "沒開", s_e_failed: "停了", s_refused: "{n} 條說到不在這個專案的東西，沒採用", s_go_anyway: "還是照這樣開始", s_went: "已照這樣開始。", s_old: "以前的總結", s_fixed: "改好了，總結要重新算。", s_e_read: "讀不到總結，稍後回到這一頁再看。", s_e_running: "已經有一輪在讀了。", s_e_changed: "拆解變了，已重讀，請再看一次字數。", s_e_long: "拆解太長，一次讀不完。", s_e_pick: "至少選一家。", s_e_act: "沒做成，再按一次。", s_e_net: "連不上，再按一次(同一件事不會做兩次)。", s_e_page: "這個頁面不能做這件事，請用 AIB 內建的頁面。", s_e_stale: "別處先改了，已重讀。", t_head: "組隊", t_none: "拆解好之後，負責拆解的 AI 會建議誰寫哪一塊。", t_version: "第 {v} 版", t_from_ai: "AI 建議的", t_from_you: "你改的", t_writer: "寫的 AI", t_reviewer: "只審的 AI", t_name: "名字", t_brand: "品牌", t_model: "模型", t_role: "角色", t_persona: "人格", t_brain: "第二大腦", t_brain_none: "不用", t_minors: "負責的小項", t_read_only: "這個品牌在這台只能開只讀的 AI", t_no_review: "這個品牌在這台的 AI 還不能審", t_no_copy: "這個品牌還不能從別位的資料夾分一份來寫", t_not_here: "這台沒有裝", t_ver_no: "這台裝的版本還不能用", t_model_unknown: "開了才知道", t_model_default: "預設 {m}", t_add: "新增…", t_add_kind: "要新增的", t_add_name: "新的名字", t_add_what: "一句說明", t_added: "同意後才建", t_add_seat: "加一個寫的 AI", t_del: "拿掉", t_save: "存成新版本", t_restore: "還原 AI 的建議", t_go: "同意，開始做", t_opening: "正在開 {name} …", t_done: "開好 {ok} 位，沒開 {no} 位。", t_cant_open: "「{name}」({brand})現在不能開:{why}。換一個品牌,存好再按一次。", t_cant_setup: "「{name}」({brand})現在不能開:{why}。先在這台裝好或更新它再按一次,或換一個品牌存好再按。", t_not_made: "{name} 沒建成，請在設定那裡建好再按一次。", t_finger: "這一位要你的指紋，請從任務那裡開。", t_e_read: "讀不到組隊，稍後回到這一頁再看。", t_e_changed: "拆解變了，已重讀。", t_e_write: "這個品牌在這台不能寫程式。", t_e_role_w: "寫的 AI 不能是審查或旁聽。", t_e_role_r: "只審的 AI 是審查、驗收或你新增的角色。", t_e_twice: "同一個小項只給一個寫的 AI。", t_e_unassigned: "還有小項沒人寫。", t_e_no_ai: "AI 還沒建議過組隊。", t_try_now: "先試這台能不能在沙盒裡跑測試…", t_try_no_start: "這台的沙盒裡跑不起來 {tool}。AI 寫得出程式,但測不了,做到最後審不過。", t_try_may_not: "{tool} 在這台的沙盒裡很可能跑不起來。AI 寫得出程式,但可能測不了,做到最後審不過。", t_try_not_found: "AIB 找不到 {tool},AI 沒辦法跑測試。先裝好;剛裝好的話,把 AIB 重開一次再按。", t_try_not_allowed: "沙盒裡的 AI 只能用 node --test 跑測試,不能跑 {tool},做到最後可能審不過。", t_try_in_home: "{tool} 裝在你的個人資料夾,沙盒裡的 AI 讀不到那裡,可能跑不了測試。", t_try_not_tried: "這台的沙盒現在試不起來,不知道能不能跑測試。", t_try_too_slow: "{tool} 在沙盒裡太久沒有回應,不確定跑不跑得起來。電腦可能正忙,等一下再按一次。", t_try_unknown: "看不出「怎麼試」要用什麼跑,不知道這台跑不跑得起來。沙盒裡的 AI 只能用 node --test 跑測試;不用跑測試的可以照開。", t_try_windows: "Windows 上還不能開在沙盒裡寫程式的 AI。可以在 Windows 裡裝 Linux(叫 WSL2),在那裡面用 AIB。", t_try_linux: "這台少了 bubblewrap 或 socat,在沙盒裡寫程式的 AI 開不起來。裝好再按一次。", t_try_none: "AIB 在這台找不到能用的沙盒,在沙盒裡寫程式的 AI 可能開不起來。", t_try_unread: "沒問到這台能不能跑測試。", t_try_go: "還是照開", t_e_bad: "有一項不在名單裡，已重讀。", s_doing: "送出了，稍等一下…" },
    'en': { s_head: "Summary", s_none: "Once it is broken down, a few AIs can each read it once to check the order.", s_pick: "Which AIs read it", s_cant: "This brand cannot open a read-only AI on this computer", s_no_wire: "This version cannot read this brand's answer yet", s_confirm: "Reads {n} characters × {m} AIs", s_go: "Make the summary", s_opening: "Opening {brand}…", s_running: "Reading: {ended} of {n} done", s_change: "Change {n} things first, then start", s_ok: "The order is fine", s_stale: "The order changed; make it again", s_again: "Make it again", s_prev: "Last time {p} points, now {n}", s_k_missing_prereq: "Something it needs is missing", s_k_wrong_order: "Order is backwards", s_k_waits: "Waits", s_k_longest: "Takes longest", s_k_earliest: "Can be tried first", s_k_reviews: "Review time", s_k_deferred: "What Not now changes", s_fix_undefer: "Bring back", s_fix_swap: "Swap them", s_fix_front: "Put it first", s_aib: "AIB saw it too", s_by: "Said by {brands}", s_model_unknown: "Known once opened", s_e_replied: "Answered", s_e_unreadable: "Could not read the answer", s_e_timeout: "Timed out", s_e_not_opened: "Not opened", s_e_failed: "Stopped", s_refused: "{n} points named things not in this project and were left out", s_go_anyway: "Start as it is anyway", s_went: "Started as it is.", s_old: "Earlier summaries", s_fixed: "Changed; make the summary again.", s_e_read: "The summary could not be read; come back to this page later.", s_e_running: "A round is reading already.", s_e_changed: "The breakdown changed; it was read again, check the count once more.", s_e_long: "The breakdown is too long to read at once.", s_e_pick: "Choose at least one.", s_e_act: "That did not go through; press again.", s_e_net: "Cannot connect; press again (it will not be done twice).", s_e_page: "This page cannot do that; use the page built into AIB.", s_e_stale: "It was changed elsewhere first; read again.", t_head: "Team", t_none: "Once it is broken down, the AI breaking it down suggests who writes which part.", t_version: "Version {v}", t_from_ai: "Suggested by the AI", t_from_you: "Changed by you", t_writer: "Writing AI", t_reviewer: "Reviewing AI", t_name: "Name", t_brand: "Brand", t_model: "Model", t_role: "Role", t_persona: "Persona", t_brain: "Second brain", t_brain_none: "None", t_minors: "Small items it writes", t_read_only: "This brand opens only read-only AIs on this computer", t_no_review: "An AI of this brand cannot review on this computer yet", t_no_copy: "This brand cannot yet write in a copy taken from another AI's folder", t_not_here: "Not installed on this computer", t_ver_no: "The version installed here cannot be used yet", t_model_unknown: "Known once opened", t_model_default: "Default {m}", t_add: "Add…", t_add_kind: "What to add", t_add_name: "New name", t_add_what: "One line about it", t_added: "Made when you agree", t_add_seat: "Add a writing AI", t_del: "Remove", t_save: "Save as a new version", t_restore: "Back to the AI's suggestion", t_go: "Agree and start", t_opening: "Opening {name}…", t_done: "{ok} opened, {no} not opened.", t_cant_open: "“{name}” ({brand}) cannot be opened now: {why}. Choose another brand, save, and press again.", t_cant_setup: "“{name}” ({brand}) cannot be opened now: {why}. Install or update it on this computer and press again, or choose another brand and save.", t_not_made: "{name} was not made; make it in settings and press again.", t_finger: "This one needs your fingerprint; open it from the task.", t_e_read: "The team could not be read; come back to this page later.", t_e_changed: "The breakdown changed; it was read again.", t_e_write: "This brand cannot write code on this computer.", t_e_role_w: "A writing AI cannot be a reviewer or only listen.", t_e_role_r: "The reviewing AI reviews, verifies or has a role you added.", t_e_twice: "A small item has one writing AI.", t_e_unassigned: "A small item has nobody writing it.", t_e_no_ai: "The AI has not suggested a team yet.", t_try_now: "Checking whether tests can run in the sandbox on this computer…", t_try_no_start: "{tool} does not start in the sandbox on this computer. The AIs can write code but not test it, so the work will not pass review.", t_try_may_not: "{tool} will probably not start in the sandbox on this computer. The AIs can write code but may not be able to test it, so the work may not pass review.", t_try_not_found: "AIB cannot find {tool}, so the AIs cannot run the tests. Install it; if you just did, restart AIB and press again.", t_try_not_allowed: "AIs in the sandbox can only run tests with node --test, not {tool}, so the work may not pass review.", t_try_in_home: "{tool} is installed in your home folder, which AIs in the sandbox cannot read, so they may not be able to run the tests.", t_try_not_tried: "The sandbox could not be tried on this computer just now, so it is not known whether tests can run.", t_try_too_slow: "{tool} took too long to answer in the sandbox, so it is not known whether it starts. The computer may be busy; press again in a moment.", t_try_unknown: "It is not clear from “how to test” what runs the tests, so it is not known whether they run here. AIs in the sandbox can only use node --test. If there is nothing to run, open them anyway.", t_try_windows: "AIs that write code in a sandbox cannot be opened on Windows yet. You can install Linux inside Windows (called WSL2) and use AIB there.", t_try_linux: "bubblewrap or socat is missing on this computer, so AIs that write code in a sandbox cannot be opened. Install both, then press again.", t_try_none: "AIB found no usable sandbox on this computer, so AIs that write code in a sandbox may not open.", t_try_unread: "Whether tests can run on this computer could not be read.", t_try_go: "Open them anyway", t_e_bad: "Something is not on the list; it was read again.", s_doing: "Sent; one moment…" },
    'ja': { s_head: "まとめ", s_none: "分解ができたら、いくつかの AI にそれぞれ一度読んでもらい、順番を確かめられます。", s_pick: "どの AI に読ませるか", s_cant: "このブランドはこのコンピューターで読むだけの AI を開けません", s_no_wire: "このバージョンではこのブランドの返事をまだ読めません", s_confirm: "{n} 文字 × {m} 社で読む", s_go: "まとめを作る", s_opening: "{brand} を開いています…", s_running: "読んでいます:{n} 社中 {ended} 社が完了", s_change: "先に {n} か所直してから始める", s_ok: "順番は大丈夫です", s_stale: "順番が変わりました。作り直してください", s_again: "作り直す", s_prev: "前回 {p} 件、今回 {n} 件", s_k_missing_prereq: "前に要るものがない", s_k_wrong_order: "順番が逆", s_k_waits: "待ちがある", s_k_longest: "いちばん長い", s_k_earliest: "いちばん早く試せる", s_k_reviews: "レビューの時間", s_k_deferred: "後回しの影響", s_fix_undefer: "戻す", s_fix_swap: "入れ替える", s_fix_front: "前にする", s_aib: "AIB も見つけた", s_by: "{brands} が指摘", s_model_unknown: "開くまで不明", s_e_replied: "回答あり", s_e_unreadable: "答えを読めない", s_e_timeout: "時間切れ", s_e_not_opened: "開けなかった", s_e_failed: "止まった", s_refused: "{n} 件はこのプロジェクトにないものを指していたので採用しません", s_go_anyway: "このまま始める", s_went: "このまま始めました。", s_old: "以前のまとめ", s_fixed: "直しました。まとめを作り直してください。", s_e_read: "まとめを読めませんでした。あとでこのページに戻ってください。", s_e_running: "すでに読んでいる回があります。", s_e_changed: "分解が変わりました。読み直したので文字数をもう一度見てください。", s_e_long: "分解が長すぎて一度に読めません。", s_e_pick: "少なくとも 1 社選んでください。", s_e_act: "できませんでした。もう一度押してください。", s_e_net: "接続できません。もう一度押してください(二重には行われません)。", s_e_page: "このページではできません。AIB に内蔵のページを使ってください。", s_e_stale: "別の場所で先に変更されました。読み直しました。", t_head: "チーム", t_none: "分解ができたら、分解担当の AI が誰がどこを書くか提案します。", t_version: "第 {v} 版", t_from_ai: "AI の提案", t_from_you: "あなたが変更", t_writer: "書く AI", t_reviewer: "レビューだけの AI", t_name: "名前", t_brand: "ブランド", t_model: "モデル", t_role: "役割", t_persona: "ペルソナ", t_brain: "セカンドブレイン", t_brain_none: "なし", t_minors: "担当する小項目", t_read_only: "このブランドはこのコンピューターでは読むだけの AI しか開けません", t_no_review: "このブランドの AI は、このコンピューターではまだレビューできません", t_no_copy: "このブランドは、ほかの AI のフォルダーから分けたコピーではまだ書けません", t_not_here: "このコンピューターには入っていません", t_ver_no: "入っているバージョンはまだ使えません", t_model_unknown: "開くまで不明", t_model_default: "既定 {m}", t_add: "追加…", t_add_kind: "追加するもの", t_add_name: "新しい名前", t_add_what: "ひとこと説明", t_added: "同意したら作る", t_add_seat: "書く AI を追加", t_del: "外す", t_save: "新しい版で保存", t_restore: "AI の提案に戻す", t_go: "同意して始める", t_opening: "{name} を開いています…", t_done: "{ok} 件開いた、{no} 件開けなかった。", t_cant_open: "「{name}」({brand})は今は開けません:{why}。別のブランドを選び、保存してからもう一度押してください。", t_cant_setup: "「{name}」({brand})は今は開けません:{why}。このコンピューターに入れるか更新してもう一度押すか、別のブランドを選んで保存してください。", t_not_made: "{name} は作れませんでした。設定で作ってからもう一度押してください。", t_finger: "これは指紋が必要です。タスクから開いてください。", t_e_read: "チームを読めませんでした。あとでこのページに戻ってください。", t_e_changed: "分解が変わったので読み直しました。", t_e_write: "このブランドはこのコンピューターでコードを書けません。", t_e_role_w: "書く AI はレビューや傍聴にできません。", t_e_role_r: "レビューの AI はレビュー・検収か、あなたが追加した役割です。", t_e_twice: "1 つの小項目は書く AI 1 つだけです。", t_e_unassigned: "誰も書かない小項目があります。", t_e_no_ai: "AI はまだチームを提案していません。", t_try_now: "このコンピューターのサンドボックスでテストを実行できるか確認しています…", t_try_no_start: "このコンピューターのサンドボックスでは {tool} が起動しません。AI はコードを書けてもテストできず、最後のレビューを通りません。", t_try_may_not: "このコンピューターのサンドボックスでは {tool} が起動しない可能性が高いです。AI はコードを書けてもテストできず、最後のレビューを通らないかもしれません。", t_try_not_found: "AIB が {tool} を見つけられないため、AI はテストを実行できません。先に入れてください。入れたばかりなら、AIB を再起動してからもう一度押してください。", t_try_not_allowed: "サンドボックスの AI がテストに使えるのは node --test だけで、{tool} は実行できません。最後のレビューを通らないかもしれません。", t_try_in_home: "{tool} はあなたのホームフォルダーに入っています。サンドボックスの AI はそこを読めないため、テストを実行できないかもしれません。", t_try_not_tried: "このコンピューターのサンドボックスを今は試せず、テストを実行できるか分かりません。", t_try_too_slow: "サンドボックスの中で {tool} の応答が遅すぎて、起動するか分かりません。コンピューターが忙しいのかもしれません。少し待ってからもう一度押してください。", t_try_unknown: "「試し方」からは何でテストするのか分からず、ここで実行できるか分かりません。サンドボックスの AI が使えるのは node --test だけです。実行するテストがなければ、そのまま開けます。", t_try_windows: "サンドボックスでコードを書く AI は、Windows ではまだ開けません。Windows の中に Linux(WSL2 といいます)を入れて、そこで AIB を使えます。", t_try_linux: "このコンピューターには bubblewrap か socat がないため、サンドボックスでコードを書く AI を開けません。両方を入れてから、もう一度押してください。", t_try_none: "このコンピューターで使えるサンドボックスが見つからないため、サンドボックスでコードを書く AI は開けないかもしれません。", t_try_unread: "このコンピューターでテストを実行できるか確認できませんでした。", t_try_go: "それでも開く", t_e_bad: "リストにないものがあります。読み直しました。", s_doing: "送りました。少しお待ちください…" },
    'ko': { s_head: "요약", s_none: "분해가 끝나면 여러 AI가 한 번씩 읽고 순서가 맞는지 봅니다.", s_pick: "어느 AI가 읽을지", s_cant: "이 브랜드는 이 컴퓨터에서 읽기 전용 AI를 열 수 없습니다", s_no_wire: "이 버전에서는 아직 이 브랜드의 답을 읽을 수 없습니다", s_confirm: "{n}자 × {m}곳이 읽음", s_go: "요약 만들기", s_opening: "{brand} 여는 중…", s_running: "읽는 중: {n}곳 중 {ended}곳 완료", s_change: "{n}곳을 먼저 고치고 시작", s_ok: "순서는 괜찮습니다", s_stale: "순서가 바뀌었습니다. 다시 만들어야 합니다", s_again: "다시 만들기", s_prev: "지난번 {p}건, 이번 {n}건", s_k_missing_prereq: "앞에 필요한 것이 빠짐", s_k_wrong_order: "순서가 거꾸로", s_k_waits: "기다림", s_k_longest: "가장 오래 걸림", s_k_earliest: "가장 먼저 시험 가능", s_k_reviews: "검토 시간", s_k_deferred: "나중에 하기의 영향", s_fix_undefer: "되돌리기", s_fix_swap: "서로 바꾸기", s_fix_front: "앞으로", s_aib: "AIB도 봄", s_by: "{brands}이(가) 지적", s_model_unknown: "열어야 알 수 있음", s_e_replied: "답함", s_e_unreadable: "답을 읽지 못함", s_e_timeout: "시간 초과", s_e_not_opened: "열지 못함", s_e_failed: "멈춤", s_refused: "{n}건은 이 프로젝트에 없는 것을 가리켜 쓰지 않았습니다", s_go_anyway: "그대로 시작", s_went: "그대로 시작했습니다.", s_old: "이전 요약", s_fixed: "고쳤습니다. 요약을 다시 만드세요.", s_e_read: "요약을 읽지 못했습니다. 나중에 이 페이지로 돌아오세요.", s_e_running: "이미 읽는 중인 회차가 있습니다.", s_e_changed: "분해가 바뀌어 다시 읽었습니다. 글자 수를 다시 보세요.", s_e_long: "분해가 너무 길어 한 번에 읽을 수 없습니다.", s_e_pick: "적어도 하나를 고르세요.", s_e_act: "되지 않았습니다. 다시 누르세요.", s_e_net: "연결할 수 없습니다. 다시 누르세요(두 번 처리되지 않습니다).", s_e_page: "이 페이지에서는 할 수 없습니다. AIB 내장 페이지를 쓰세요.", s_e_stale: "다른 곳에서 먼저 바뀌어 다시 읽었습니다.", t_head: "팀", t_none: "분해가 끝나면 분해를 맡은 AI가 누가 어느 부분을 쓸지 제안합니다.", t_version: "{v}번째 판", t_from_ai: "AI 제안", t_from_you: "내가 바꿈", t_writer: "쓰는 AI", t_reviewer: "검토만 하는 AI", t_name: "이름", t_brand: "브랜드", t_model: "모델", t_role: "역할", t_persona: "페르소나", t_brain: "세컨드 브레인", t_brain_none: "없음", t_minors: "맡는 작은 항목", t_read_only: "이 브랜드는 이 컴퓨터에서 읽기 전용 AI만 열 수 있습니다", t_no_review: "이 브랜드의 AI는 이 컴퓨터에서 아직 검토할 수 없습니다", t_no_copy: "이 브랜드는 아직 다른 AI의 폴더에서 나눈 사본에 쓸 수 없습니다", t_not_here: "이 컴퓨터에 설치되어 있지 않음", t_ver_no: "설치된 버전은 아직 쓸 수 없음", t_model_unknown: "열어야 알 수 있음", t_model_default: "기본값 {m}", t_add: "추가…", t_add_kind: "추가할 것", t_add_name: "새 이름", t_add_what: "한 줄 설명", t_added: "동의하면 만듦", t_add_seat: "쓰는 AI 추가", t_del: "빼기", t_save: "새 판으로 저장", t_restore: "AI 제안으로 되돌리기", t_go: "동의하고 시작", t_opening: "{name} 여는 중…", t_done: "{ok}개 열림, {no}개 못 엶.", t_cant_open: "“{name}”({brand})은(는) 지금 열 수 없습니다: {why}. 다른 브랜드를 골라 저장한 뒤 다시 누르세요.", t_cant_setup: "“{name}”({brand})은(는) 지금 열 수 없습니다: {why}. 이 컴퓨터에 설치하거나 업데이트한 뒤 다시 누르거나, 다른 브랜드를 골라 저장하세요.", t_not_made: "{name}을(를) 만들지 못했습니다. 설정에서 만든 뒤 다시 누르세요.", t_finger: "이것은 지문이 필요합니다. 작업에서 여세요.", t_e_read: "팀을 읽지 못했습니다. 나중에 이 페이지로 돌아오세요.", t_e_changed: "분해가 바뀌어 다시 읽었습니다.", t_e_write: "이 브랜드는 이 컴퓨터에서 코드를 쓸 수 없습니다.", t_e_role_w: "쓰는 AI는 검토나 참관이 될 수 없습니다.", t_e_role_r: "검토하는 AI는 검토·검수 또는 내가 추가한 역할입니다.", t_e_twice: "작은 항목 하나는 쓰는 AI 하나만 맡습니다.", t_e_unassigned: "아무도 쓰지 않는 작은 항목이 있습니다.", t_e_no_ai: "AI가 아직 팀을 제안하지 않았습니다.", t_try_now: "이 컴퓨터의 샌드박스에서 테스트를 실행할 수 있는지 확인하는 중…", t_try_no_start: "이 컴퓨터의 샌드박스에서는 {tool}이(가) 시작되지 않습니다. AI가 코드를 써도 테스트할 수 없어 마지막 검토를 통과하지 못합니다.", t_try_may_not: "이 컴퓨터의 샌드박스에서는 {tool}이(가) 시작되지 않을 가능성이 큽니다. AI가 코드를 써도 테스트하지 못해 마지막 검토를 통과하지 못할 수 있습니다.", t_try_not_found: "AIB가 {tool}을(를) 찾지 못해 AI가 테스트를 실행할 수 없습니다. 먼저 설치하세요. 방금 설치했다면 AIB를 다시 시작한 뒤 누르세요.", t_try_not_allowed: "샌드박스의 AI는 node --test로만 테스트할 수 있고 {tool}은(는) 실행할 수 없어 마지막 검토를 통과하지 못할 수 있습니다.", t_try_in_home: "{tool}이(가) 내 홈 폴더에 설치되어 있습니다. 샌드박스의 AI는 그곳을 읽을 수 없어 테스트를 실행하지 못할 수 있습니다.", t_try_not_tried: "지금 이 컴퓨터의 샌드박스를 시험할 수 없어 테스트를 실행할 수 있는지 알 수 없습니다.", t_try_too_slow: "샌드박스에서 {tool}의 응답이 너무 늦어 시작되는지 알 수 없습니다. 컴퓨터가 바쁠 수 있으니 잠시 뒤 다시 누르세요.", t_try_unknown: "‘시험 방법’만으로는 무엇으로 테스트하는지 알 수 없어 여기서 실행되는지 알 수 없습니다. 샌드박스의 AI는 node --test만 쓸 수 있습니다. 실행할 테스트가 없다면 그대로 열어도 됩니다.", t_try_windows: "샌드박스에서 코드를 쓰는 AI는 아직 Windows에서 열 수 없습니다. Windows 안에 Linux(WSL2라고 합니다)를 설치하고 거기서 AIB를 쓸 수 있습니다.", t_try_linux: "이 컴퓨터에 bubblewrap 또는 socat이 없어 샌드박스에서 코드를 쓰는 AI를 열 수 없습니다. 둘 다 설치한 뒤 다시 누르세요.", t_try_none: "이 컴퓨터에서 쓸 수 있는 샌드박스를 찾지 못해 샌드박스에서 코드를 쓰는 AI가 열리지 않을 수 있습니다.", t_try_unread: "이 컴퓨터에서 테스트를 실행할 수 있는지 확인하지 못했습니다.", t_try_go: "그래도 열기", t_e_bad: "목록에 없는 것이 있어 다시 읽었습니다.", s_doing: "보냈습니다. 잠시만 기다리세요…" },
  };
  const lang = (() => { try { const v = localStorage.getItem('aib.ws.lang'); if (/^(zh-TW|en|ja|ko)$/.test(v)) return v; } catch (e) { /* 讀不到就看瀏覽器 */ } const l = String((navigator.languages && navigator.languages[0]) || navigator.language || '').toLowerCase(); return /^zh/.test(l) ? 'zh-TW' : /^ja/.test(l) ? 'ja' : /^ko/.test(l) ? 'ko' : /^en/.test(l) ? 'en' : 'zh-TW'; })();
  const W = W_ALL[lang];
  const $ = (id) => document.getElementById(id);
  const fill = (t, o) => String(t).replace(/\{(\w+)\}/g, (m, k) => (k in o ? String(o[k]) : m));
  const fmtAt = (s) => { const d = new Date(String(s || '')); if (!s || isNaN(d)) return ''; try { return d.toLocaleString(lang, { dateStyle: 'medium', timeStyle: 'short' }); } catch (e) { return d.toLocaleString(); } };
  // 誰開好了(「同意,開始做」):字同 docs/i18n/GLOSSARY-aib2.json 的 ui.devflow.crew.*
  const W_CREW = {
    'zh-TW': { c_head: "誰開好了", c_not_opened: "還沒開", c_running: "開好了", c_no_place: "開好了，正在等位子", c_not_running: "停著，把它啟動才會做", c_no_task: "沒有任務要做，先不開", c_taken: "它的任務已經有別的 AI 在寫", c_left: "還有 {n} 個任務沒交給它", c_need: "還要開 {n} 位，現在有 {free} 個空位。", c_full: "位子不夠，後面的會先排隊。關掉哪一位，排第一的就會開始。", c_close: "這幾位的任務都做完了，可以先關：{names}", c_rest: "補開還沒開的", c_all: "都開好了，也都交代了任務。", c_retry: "再按一次，只會補還沒好的，開好的不會重開。", c_no_open: "{name} 沒開成", c_no_name: "{name} 開好了，但有任務沒交給它", c_no_tool: "這個品牌還不能在流程裡交件，請換一個品牌。", c_outdated: "草稿改過了，要等 AI 照新的草稿重新拆好。", c_old_plan: "拆解改過了，這份組隊是舊的。請先看過，再按「存成新版本」。", c_pick: "請選人格", c_pick_first: "還沒選人格：{names}。選好再存。", c_other_brand: "是 {brand}，和你選的不同", c_queued: "其中 {n} 位在等位子，還沒開始做。", c_gave: "補交代了 {n} 位的任務。", c_start: "去啟動它", c_elsewhere: "別的頁面正在開這一位，稍等再看。", c_opening: "正在開 {n} 位。關掉這一頁也會繼續開完、把任務交代好。", c_no_folder: "先選這個專案要在誰的資料夾裡做。", c_unsure: "還有 {n} 個小項的「怎麼試」沒確認，確認之前 AI 還可以改它。", c_unsure_go: "去確認" },
    'en': { c_head: "Who is open", c_not_opened: "Not open yet", c_running: "Open", c_no_place: "Open, waiting for a free place", c_not_running: "Stopped; start it and it works", c_no_task: "No task to do, so it is not opened", c_taken: "Another AI writes its tasks already", c_left: "{n} tasks are not given to it yet", c_need: "{n} more to open; {free} places are free now.", c_full: "There are not enough places, so the later ones wait. Close any AI and the first in line starts.", c_close: "These have finished all their tasks; you can close them first: {names}", c_rest: "Open the ones still missing", c_all: "All are open and have their tasks.", c_retry: "Press again and only the missing ones are done; the open ones are not opened twice.", c_no_open: "{name} was not opened", c_no_name: "{name} is open, but some tasks were not given to it", c_no_tool: "This brand cannot hand in work here yet; choose another brand.", c_outdated: "The draft changed; wait until the AI has broken it down again from the new one.", c_old_plan: "The breakdown changed and this team is from the old one. Look it over and press “Save as a new version” first.", c_pick: "Choose a persona", c_pick_first: "No persona chosen for: {names}. Choose one, then save.", c_other_brand: "It is {brand}, not the brand you chose", c_queued: "{n} of them wait for a free place and have not started.", c_gave: "{n} already open got the tasks they were missing.", c_start: "Go and start it", c_elsewhere: "Another page is opening this one; look again in a moment.", c_opening: "Opening {n}. It goes on and hands out the tasks even if you close this page.", c_no_folder: "First choose whose folder this project is worked in.", c_unsure: "{n} small items still have a “how to test” you have not confirmed; until then the AIs may change it.", c_unsure_go: "Go and confirm" },
    'ja': { c_head: "開いた AI", c_not_opened: "まだ開いていません", c_running: "開きました", c_no_place: "開きました。空きを待っています", c_not_running: "止まっています。起動すると動きます", c_no_task: "することがないので、まだ開きません", c_taken: "その作業は別の AI がもう書いています", c_left: "{n} 件の作業をまだ渡していません", c_need: "あと {n} 件開きます。今の空きは {free} です。", c_full: "空きが足りないので、後の AI は順番を待ちます。どれかを閉じると、先頭が始まります。", c_close: "次の AI は作業が全部終わっています。先に閉じられます:{names}", c_rest: "まだの AI だけ開く", c_all: "全員開いていて、作業も渡しました。", c_retry: "もう一度押すと、まだの分だけ行います。開いた AI を二重には開きません。", c_no_open: "{name} は開けませんでした", c_no_name: "{name} は開きましたが、渡せていない作業があります", c_no_tool: "このブランドはまだここで提出できません。別のブランドを選んでください。", c_outdated: "下書きが変わりました。AI が新しい下書きから分解し直すまで待ってください。", c_old_plan: "分解が変わり、このチームは古いものです。確かめて、先に「新しい版で保存」を押してください。", c_pick: "ペルソナを選択", c_pick_first: "ペルソナが未選択です:{names}。選んでから保存してください。", c_other_brand: "{brand} で、選んだブランドと違います", c_queued: "そのうち {n} 件は空き待ちで、まだ始まっていません。", c_gave: "開いていた {n} 件に、足りない作業を渡しました。", c_start: "起動しに行く", c_elsewhere: "別のページがこの AI を開いています。少し待って見直してください。", c_opening: "{n} 件を開いています。このページを閉じても最後まで開き、作業を渡します。", c_no_folder: "先に、このプロジェクトを誰のフォルダーで進めるか選んでください。", c_unsure: "「試し方」をまだ確認していない小項目が {n} 件あります。確認するまで AI が変更できます。", c_unsure_go: "確認しに行く" },
    'ko': { c_head: "열린 AI", c_not_opened: "아직 안 열림", c_running: "열림", c_no_place: "열림, 자리를 기다리는 중", c_not_running: "멈춤. 시작해야 일합니다", c_no_task: "할 작업이 없어 열지 않습니다", c_taken: "그 작업은 다른 AI가 이미 쓰고 있습니다", c_left: "작업 {n}개를 아직 맡기지 않음", c_need: "{n}개를 더 열어야 하고, 지금 빈자리는 {free}개입니다.", c_full: "자리가 부족해 뒤의 AI는 줄을 섭니다. 하나를 닫으면 맨 앞의 AI가 시작합니다.", c_close: "다음 AI는 맡은 작업을 모두 마쳤습니다. 먼저 닫을 수 있습니다: {names}", c_rest: "아직 안 열린 것만 열기", c_all: "모두 열렸고 작업도 맡겼습니다.", c_retry: "다시 누르면 빠진 것만 처리하고, 이미 열린 AI는 또 열지 않습니다.", c_no_open: "{name}을(를) 열지 못했습니다", c_no_name: "{name}은(는) 열렸지만 맡기지 못한 작업이 있습니다", c_no_tool: "이 브랜드는 아직 여기서 제출할 수 없습니다. 다른 브랜드를 고르세요.", c_outdated: "초안이 바뀌었습니다. AI가 새 초안으로 다시 나눌 때까지 기다리세요.", c_old_plan: "분해가 바뀌어 이 팀은 예전 것입니다. 먼저 살펴보고 “새 판으로 저장”을 누르세요.", c_pick: "페르소나 선택", c_pick_first: "페르소나를 고르지 않았습니다: {names}. 고른 뒤 저장하세요.", c_other_brand: "{brand}이며, 고른 브랜드와 다릅니다", c_queued: "그중 {n}개는 자리를 기다리며 아직 시작하지 않았습니다.", c_gave: "이미 열린 {n}개에 빠진 작업을 맡겼습니다.", c_start: "시작하러 가기", c_elsewhere: "다른 페이지가 이 AI를 여는 중입니다. 잠시 뒤 다시 보세요.", c_opening: "{n}개를 여는 중입니다. 이 페이지를 닫아도 끝까지 열고 작업을 맡깁니다.", c_no_folder: "먼저 이 프로젝트를 누구의 폴더에서 진행할지 고르세요.", c_unsure: "아직 확인하지 않은 “테스트 방법”이 {n}개 있습니다. 확인할 때까지 AI가 바꿀 수 있습니다.", c_unsure_go: "확인하러 가기" },
  };
  Object.assign(W, W_CREW[lang]);
  const newKey = () => {
    if (crypto.randomUUID) return crypto.randomUUID();
    const b = new Uint8Array(16); crypto.getRandomValues(b);
    return Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');
  };
  const arr = (v) => (Array.isArray(v) ? v : []);
  function el(tag, cls, text) { const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e; }
  function btn(text, fn, cls) { const b = el('button', 'k' + (cls ? ' ' + cls : ''), text); b.type = 'button'; b.addEventListener('click', fn); return b; }
  function token() { try { return sessionStorage.getItem(KEY) || ''; } catch (e) { return ''; } }
  async function call(method, path, body) {
    const t = token();
    if (!t) return { ok: false, status: 401, code: 'no_credential', message: '', body: {} };
    const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
    const h = tabH({ Accept: 'application/json', Authorization: 'Bearer ' + t });
    const init = { method, headers: h, cache: 'no-store', credentials: 'omit' };
    if (body !== undefined) { h['Content-Type'] = 'application/json'; init.body = JSON.stringify(body); }
    let r;
    try { r = await fetch(path, init); } catch (e) { return { ok: false, status: 0, code: 'offline', message: '', body: {} }; }
    let j = null;
    try { j = await r.json(); } catch (e) { j = null; }
    const o = j && typeof j === 'object' ? j : {};
    return { ok: r.ok, status: r.status, code: typeof o.code === 'string' ? o.code : '', body: o };
  }

  // 一個打開的專案的總結和組隊
  const S = { id: '', sum: null, team: null, bd: null, busy: false, again: false, pending: null, acting: false, pick: {}, starting: false, opening: '', edit: null, adding: null, going: false, note: '', names: {} };
  function say(text, good) { const m = $('dfSumMsg'); m.textContent = text; m.className = 'dfmsg' + (good ? ' ok' : ''); m.hidden = !text; }
  const base = () => '/api/v1/dev-flow/projects/' + encodeURIComponent(S.id);
  async function load() {
    if (document.hidden || !S.id) return; // 藏起來不讀不畫
    if (S.busy) { S.again = true; return; }
    S.busy = true;
    try {
      const s = await call('GET', base() + '/summary');
      const t = await call('GET', base() + '/team');
      const b = await call('GET', base() + '/breakdown');
      if (!s.ok || !Array.isArray(s.body.summaries)) say(W.s_e_read);
      else if (!t.ok || !Array.isArray(t.body.versions)) say(W.t_e_read);
      S.sum = s.ok && Array.isArray(s.body.summaries) ? s.body : null;
      S.team = t.ok && Array.isArray(t.body.versions) ? t.body : null;
      S.bd = b.ok && Array.isArray(b.body.items) ? b.body : null;
      await readNames();
      draw();
    } finally {
      S.busy = false;
      if (S.again) { S.again = false; load(); }
    }
  }

  // 可以先關的那幾位叫什麼:有人要列才讀
  async function readNames() {
    if (!S.team || !arr(S.team.finished).length) return;
    const r = await call('GET', '/api/v1/seats');
    for (const x of r.ok ? arr(r.body.seats) : []) if (x && typeof x.seat_id === 'string') S.names[x.seat_id] = window.dfSeat(x);
  }

  // 一次動作:每次新鑰匙;連不上之後同一件事再按,送同一把
  const WHY = { revision_mismatch: 's_e_stale', summary_changed: 's_e_changed', summary_running: 's_e_running', too_long_to_read: 's_e_long', page_only: 's_e_page', breakdown_changed: 't_e_changed', breakdown_outdated: 'c_outdated', brand_cannot_write: 't_e_write', brand_cannot_review: 't_no_review', role_not_for_writer: 't_e_role_w', role_not_for_reviewer: 't_e_role_r', minor_twice: 't_e_twice', minor_unassigned: 't_e_unassigned', no_ai_team: 't_e_no_ai', brand_unknown: 't_e_bad', model_unknown: 't_e_bad', persona_unknown: 't_e_bad', brain_unknown: 't_e_bad', minor_unknown: 't_e_bad' };
  async function send(body, done) {
    if (S.acting) return null;
    const sig = JSON.stringify(body);
    const key = S.pending && S.pending.sig === sig ? S.pending.key : newKey();
    S.pending = { sig, key };
    S.acting = true; say(W.s_doing, true); // 按下去就說收到了:等的那幾秒不讓人以為沒按到
    let r;
    try { r = await call('POST', '/api/v1/act', Object.assign({}, body, { idem_key: key })); } finally { S.acting = false; say(''); }
    if (r.code === 'offline') { say(W.s_e_net); return null; } // 不確定做了沒:留著同一把鑰匙
    S.pending = null;
    if (r.ok) { say(''); if (done) done(r.body); load(); return r; }
    const w = Object.prototype.hasOwnProperty.call(WHY, r.code) ? WHY[r.code] : r.status === 403 ? 's_e_page' : 's_e_act';
    say(W[w]);
    if (r.status === 409 || w === 't_e_bad') load();
    return null;
  }

  // ── 項目:名稱、同一個上層、位置(位置是 AIB 那邊同一個上層底下的第幾個,先不做的也算在內)──
  const items = () => (S.bd ? arr(S.bd.items) : []);
  const item = (id) => items().find((x) => x.id === id) || null;
  const nameOf = (id) => { const x = item(id); return x ? String(x.name || '') : String(id || ''); };
  const sibsOf = (parent) => items().filter((x) => (x.parent || null) === (parent || null));
  const isOut = (it) => { let at = it, n = 0; while (at && n < 6) { if (at.deferred) return true; const p = at.parent; at = p ? item(p) : null; n++; } return false; };

  // ── 總結:選品牌 → 確認列 → 開始一輪 → 一家開一個只讀的 AI 交給 AIB ──
  async function start() {
    const g = S.sum, brands = arr(g && g.brands).filter((b) => b.read && S.pick[b.brand]).map((b) => b.brand);
    if (!brands.length) { say(W.s_e_pick); return; }
    const r = await send({ type: 'dev_flow_summary_start', project: S.id, brands, tree_rev: g.tree_rev, chars: g.chars });
    const round = r && r.body && r.body.round ? String(r.body.round.id || '') : '';
    if (!round) return;
    S.starting = true;
    try {
      for (const b of brands) { S.opening = b; drawSummary(); await openReader(round, b); }
    } finally { S.starting = false; S.opening = ''; }
    load();
  }
  async function openReader(round, brand) {
    const o = await call('POST', '/api/v1/act', { type: 'seat_open', provider: brand, mode: 'safe', persona_uid: READ_PERSONA, idem_key: newKey() });
    const s = o.ok && o.body && o.body.seat && typeof o.body.seat.seat_id === 'string' ? o.body.seat.seat_id : '';
    const body = { type: 'dev_flow_summary_seat', round, brand, idem_key: newKey() };
    if (s && !o.body.session_error) body.seat = s;
    else body.why = String(s ? 'start_failed' : o.status === 202 ? 'fingerprint' : o.code || 'open_failed').toLowerCase().replace(/[^a-z_]/g, '_').slice(0, 40);
    const k = await call('POST', '/api/v1/act', body);
    if (k.code === 'offline') await call('POST', '/api/v1/act', body); // 同一把鑰匙再送一次
  }
  // 一鍵修正:走既有的動作,帶讀到的 tree_rev
  function fixBody(f) {
    const tr = S.bd ? S.bd.tree_rev : S.sum.tree_rev, its = arr(f && f.items), a = its[0], b = its[1];
    if (!f || !a) return null;
    if (f.action === 'undefer') return { type: 'dev_flow_item_undefer', item: a, tree_rev: tr };
    const it = item(a);
    if (!it) return null;
    const sibs = sibsOf(it.parent), pos = (id) => sibs.findIndex((x) => x.id === id) + 1;
    if (f.action === 'swap' && b) {
      const later = pos(a) > pos(b) ? a : b, earlier = later === a ? b : a;
      return { type: 'dev_flow_item_move', item: later, parent: it.parent || null, position: pos(earlier), tree_rev: tr };
    }
    if (f.action === 'front') return { type: 'dev_flow_item_move', item: a, parent: it.parent || null, position: b ? pos(b) : 1, tree_rev: tr };
    return null;
  }
  const FIX = { undefer: 's_fix_undefer', swap: 's_fix_swap', front: 's_fix_front' };
  function findingRow(r, live) {
    const li = el('li', 'dfit dfsm');
    const head = el('div', 'dfithead');
    head.appendChild(el('span', 'dflv', KINDS.includes(r.kind) ? W['s_k_' + r.kind] : String(r.kind || '')));
    head.appendChild(el('span', 'dfnm', arr(r.items).map(nameOf).join('、')));
    if (r.aib) head.appendChild(el('span', 'dfst', W.s_aib));
    const by = arr(r.by).map((x) => String(x.brand || '') + ' · ' + (x.model ? String(x.model) : W.s_model_unknown));
    if (by.length) head.appendChild(el('span', 'dfat', fill(W.s_by, { brands: by.join('、') })));
    li.appendChild(head);
    for (const t of arr(r.texts)) li.appendChild(el('p', 'dfbody', String(t.brand || '') + ':' + String(t.text || '')));
    const fix = r.fix && FIX[r.fix.action] ? fixBody(r.fix) : null;
    if (live && fix) { const b = el('div', 'dfbtns'); b.appendChild(btn(W[FIX[r.fix.action]], () => send(fix, () => say(W.s_fixed, true)), 'g')); li.appendChild(b); }
    return li;
  }
  function summaryBox(z, latest) {
    const box = el('div', 'dfsumbox');
    const head = el('div', 'dfithead');
    head.appendChild(el('span', 'dfnm' + (z.headline === 'change' ? ' bad' : ''), z.headline === 'change' ? fill(W.s_change, { n: z.changes }) : W.s_ok));
    head.appendChild(el('span', 'dfat', fmtAt(z.at)));
    box.appendChild(head);
    if (z.stale) { const p = el('div', 'dfbtns'); p.appendChild(el('span', 'dfst bad', W.s_stale)); if (latest) p.appendChild(btn(W.s_again, start)); box.appendChild(p); }
    if (z.prev_rows_n !== null && z.prev_rows_n !== undefined) box.appendChild(el('p', 'dfempty', fill(W.s_prev, { p: z.prev_rows_n, n: z.rows_n })));
    const ol = el('ol', 'dftree');
    for (const r of arr(z.rows)) ol.appendChild(findingRow(r, latest && !z.stale));
    box.appendChild(ol);
    const ends = el('div', 'dfline dfcoll');
    let refused = 0;
    for (const b of arr(z.brands)) {
      ends.appendChild(el('span', 'dfst' + (b.ended === 'replied' ? '' : ' bad'), String(b.brand || '') + ' · ' + (b.model ? String(b.model) : W.s_model_unknown) + ' · ' + (ENDS.includes(b.ended) ? W['s_e_' + b.ended] : String(b.ended || ''))));
      refused += arr(b.refused).length;
    }
    box.appendChild(ends);
    if (refused) box.appendChild(el('p', 'dfempty', fill(W.s_refused, { n: refused })));
    if (latest && z.headline === 'change' && !arr(z.goes).length) { const b = el('div', 'dfbtns'); b.appendChild(btn(W.s_go_anyway, () => send({ type: 'dev_flow_summary_go', summary: z.id }, () => say(W.s_went, true)))); box.appendChild(b); }
    if (arr(z.goes).length) box.appendChild(el('p', 'dfempty', W.s_went));
    return box;
  }
  function drawSummary() {
    const g = S.sum;
    if (!g) return;
    $('dfSumNone').hidden = g.chars !== null;
    const run = g.running, pick = $('dfSumPick'); pick.textContent = '';
    for (const b of arr(g.brands)) {
      const lab = el('label', 'dfpick'), cb = el('input');
      cb.type = 'checkbox'; cb.checked = !!(b.read && S.pick[b.brand]); cb.disabled = !b.read || !!run || S.starting;
      cb.addEventListener('change', () => { S.pick[b.brand] = cb.checked; drawSummary(); });
      lab.append(cb, el('span', '', String(b.brand || '')));
      if (!b.read) lab.appendChild(el('span', 'dfat', b.why === 'no_reader_wire' ? W.s_no_wire : W.s_cant));
      pick.appendChild(lab);
    }
    const m = arr(g.brands).filter((b) => b.read && S.pick[b.brand]).length;
    $('dfSumConfirm').textContent = g.chars === null ? '' : fill(W.s_confirm, { n: g.chars, m });
    $('dfSumGo').disabled = !!run || S.starting || g.chars === null || !m;
    $('dfSumRun').textContent = S.opening ? fill(W.s_opening, { brand: S.opening }) : run ? fill(W.s_running, { ended: run.ended, n: arr(run.brands).length }) : '';
    const list = $('dfSumList'); list.textContent = '';
    arr(g.summaries).forEach((z, i) => { if (i === 1) list.appendChild(el('h3', '', W.s_old)); list.appendChild(summaryBox(z, i === 0)); });
  }

  // ── 組隊:每一位的品牌、模型、角色、人格、第二大腦、負責的小項目;改了存成新版本 ──
  function seatOf(s) {
    return { name: String(s.name || ''), brand: String(s.brand || ''), model: s.model_default ? '' : String(s.model || ''), role: String(s.role || ''), persona: String(s.persona || ''), brain: String(s.brain || ''), minors: arr(s.minors).slice() };
  }
  function editFrom(t) {
    const p = t.team && t.team.plan ? t.team.plan : null;
    const firstRead = arr(t.brands).find((b) => b.review);
    const reviewer = p && p.reviewer ? seatOf(p.reviewer) : { name: W.t_reviewer, brand: firstRead ? firstRead.brand : '', model: '', role: 'reviewer', persona: '', brain: '', minors: [] };
    // 兩位審查各看各的:以前只存一位的,AIB 讀出來就有第二位
    const reviewer2 = p && p.reviewer2 ? seatOf(p.reviewer2) : Object.assign({}, reviewer, { name: reviewer.name + ' 2', minors: [] });
    const adds = p && p.adds ? p.adds : {};
    return { seats: p ? arr(p.seats).map(seatOf) : [], reviewer, reviewer2, adds: { roles: arr(adds.roles).slice(), personas: arr(adds.personas).slice(), brains: arr(adds.brains).slice() } };
  }
  const NEW = 'new:';
  function teamSelect(label, value, opts, set) {
    const sel = el('select', 'dfsel');
    sel.setAttribute('aria-label', label);
    for (const [v, t, off] of opts) { const o = el('option', '', t); o.value = v; o.disabled = !!off; if (v === value) o.selected = true; sel.appendChild(o); }
    sel.disabled = S.going;
    sel.addEventListener('change', () => { set(sel.value); drawTeam(); });
    return sel;
  }
  // 這個品牌現在為什麼不能寫(或審),能就空的(2.4.5 B r12b E);不認得的代號寫「還不能審 / 只能開只讀」,不露代號
  function whyNot(b, writes) {
    if (b && (writes ? b.write : b.review)) return '';
    const no = { no_copy_off_another: W.t_no_copy, not_here: W.t_not_here, version_not_usable: W.t_ver_no };
    return no[b && (writes ? b.why : b.review_why)] || (writes ? W.t_read_only : W.t_no_review);
  }
  function brandOpts(writes) {
    // 不能選的照樣列、寫原因
    return arr(S.team.brands).map((b) => { const why = whyNot(b, writes); return [b.brand, why ? b.brand + ' · ' + why : b.brand, !!why]; });
  }
  // 以前存的那一版裡現在開不起來的那幾位:哪一位、為什麼(afb95 0b9a8e68e L2)
  function cantOpen(crew, brands) {
    const said = crew.map((x) => [x.s, x.role === 'write']).map(([s, writes]) => { const b = arr(brands).find((x) => x.brand === s.brand); return [s, whyNot(b, writes), b && (writes ? b.why : b.review_why)]; });
    // 沒裝、版本不能用:除了換品牌,裝好或更新也行(aeb5c 03fdf6d57 L1)
    const way = (code) => (code === 'not_here' || code === 'version_not_usable' ? W.t_cant_setup : W.t_cant_open);
    return said.filter((x) => x[1]).map(([s, why, code]) => fill(way(code), { name: String(s.name || ''), brand: String(s.brand || ''), why }));
  }
  function modelOpts(brand) {
    const b = arr(S.team.brands).find((x) => x.brand === brand);
    const def = b && b.default ? fill(W.t_model_default, { m: b.default }) : W.t_model_unknown;
    return [['', def]].concat(arr(b && b.models).map((m) => [m, m]));
  }
  function listOpts(list, added) { return arr(list).map((x) => [x.uid, String(x.name || x.uid)]).concat(arr(added).map((a) => [NEW + a.name, a.name + ' · ' + W.t_added])); }
  function seatRow(s, i, writes) {
    const row = el('div', 'dfit dftm'), line = el('div', 'dfline dfcoll'), E = S.edit;
    line.appendChild(el('span', 'dflv', writes ? W.t_writer : W.t_reviewer));
    const nm = el('input', 'dfin'); nm.type = 'text'; nm.value = s.name; nm.setAttribute('aria-label', W.t_name); nm.disabled = S.going;
    nm.addEventListener('change', () => { s.name = nm.value.trim(); });
    line.appendChild(nm);
    line.appendChild(teamSelect(W.t_brand, s.brand, brandOpts(writes), (v) => { s.brand = v; s.model = ''; }));
    line.appendChild(teamSelect(W.t_model, s.model, modelOpts(s.brand), (v) => { s.model = v; }));
    const roles = arr(S.team.roles).filter((r) => (writes ? r.writer : r.reviewer)).map((r) => [r.uid, String(r.name || r.uid)]).concat(arr(E.adds.roles).map((a) => [NEW + a.name, a.name + ' · ' + W.t_added]));
    line.appendChild(teamSelect(W.t_role, s.role, roles, (v) => { s.role = v; }));
    // 人格不替人先選:沒選就寫「請選人格」,存的時候說是哪一位還沒選
    line.appendChild(teamSelect(W.t_persona, s.persona, (s.persona ? [] : [['', W.c_pick, true]]).concat(listOpts(S.team.personas, E.adds.personas)), (v) => { s.persona = v; }));
    line.appendChild(teamSelect(W.t_brain, s.brain, [['', W.t_brain_none]].concat(listOpts(S.team.brains, E.adds.brains)), (v) => { s.brain = v; }));
    if (writes) { const del = btn(W.t_del, () => { E.seats.splice(i, 1); drawTeam(); }); del.disabled = S.going; line.appendChild(del); }
    row.appendChild(line);
    if (writes) {
      const ms = el('div', 'dfline dfcoll');
      ms.appendChild(el('span', 'dfat', W.t_minors));
      for (const m of arr(S.team.minors).filter((x) => !x.deferred)) {
        const lab = el('label', 'dfpick'), cb = el('input');
        cb.type = 'checkbox'; cb.checked = s.minors.includes(m.id); cb.disabled = S.going;
        cb.addEventListener('change', () => { s.minors = s.minors.filter((x) => x !== m.id); if (cb.checked) s.minors.push(m.id); });
        lab.append(cb, el('span', '', String(m.name || '')));
        ms.appendChild(lab);
      }
      row.appendChild(ms);
    }
    return row;
  }
  function addRow() {
    const box = el('div', 'dfline dfcoll'), A = S.adding;
    if (!A) { const b = btn(W.t_add, () => { S.adding = { kind: 'personas', name: '', what: '' }; drawTeam(); }); b.disabled = S.going; box.appendChild(b); return box; }
    box.appendChild(teamSelect(W.t_add_kind, A.kind, [['roles', W.t_role], ['personas', W.t_persona], ['brains', W.t_brain]], (v) => { A.kind = v; }));
    const n = el('input', 'dfin'), w = el('input', 'dfin');
    n.type = 'text'; n.value = A.name; n.placeholder = W.t_add_name; n.setAttribute('aria-label', W.t_add_name); n.maxLength = 20;
    w.type = 'text'; w.value = A.what; w.placeholder = W.t_add_what; w.setAttribute('aria-label', W.t_add_what); w.maxLength = 80;
    n.addEventListener('input', () => { A.name = n.value; }); w.addEventListener('input', () => { A.what = w.value; });
    box.append(n, w);
    box.appendChild(btn(W.t_add, () => { const name = A.name.trim(); if (!name) return; const l = S.edit.adds[A.kind]; if (!l.some((x) => x.name === name)) l.push({ name, what: A.what.trim() }); S.adding = null; drawTeam(); }, 'g'));
    return box;
  }
  const clean = (s, writes) => { const o = { name: s.name, brand: s.brand, role: s.role, persona: s.persona }; if (s.model) o.model = s.model; if (s.brain) o.brain = s.brain; if (writes) o.minors = s.minors; return o; };
  function save() {
    const E = S.edit, none = E.seats.concat(E.reviewer, E.reviewer2).filter((s) => !s.persona).map((s) => s.name);
    if (none.length) { say(fill(W.c_pick_first, { names: none.join('、') })); return null; }
    return send({ type: 'dev_flow_team_edit', project: S.id, breakdown_version: S.team.breakdown_version, seats: E.seats.map((s) => clean(s, true)), reviewer: clean(E.reviewer, false), reviewer2: clean(E.reviewer2, false), adds: E.adds }, () => { S.edit = null; });
  }
  // 同意,開始做:新角色先建(role_add);新人格、第二大腦要本人在設定那裡建(這一頁不建);再一位一位開、記進這一位負責的任務
  async function agree() {
    if (!S.team || !S.team.team || S.going) return;
    const project = S.id, seen = S.team.team.version;
    // 先重讀一次:別的頁面可能剛開過、改過(不重讀,整隊會再開一遍)
    S.going = true; S.note = ''; drawTeam();
    let r;
    try { r = await call('GET', base() + '/team'); } finally { S.going = false; }
    if (S.id !== project) return;
    if (!r.ok || !Array.isArray(r.body.versions)) { S.note = W.t_e_read; drawTeam(); return; }
    const t = S.team = r.body, p = t.team ? t.team.plan : null;
    if (!p || t.team.version !== seen) { S.edit = null; S.askGo = false; S.tried = false; S.note = W.s_e_stale; drawTeam(); return; }
    if (!Array.isArray(t.opened)) { S.note = W.c_old_plan; drawTeam(); return; }
    const todo = crewTodo(t, p);
    if (!todo.length) { S.note = W.c_all; drawTeam(); return; }
    const cant = cantOpen(todo.filter((x) => !x.seat), t.brands);
    if (cant.length) { S.note = cant.join(' '); drawTeam(); return; } // 一位都不開
    S.going = true; S.note = '';
    const notes = [];
    try {
      // 寫的人從專案的資料夾分一份自己的副本(2.4.5 B);還沒選好做在誰那裡就一位都不開
      const place = p.seats && p.seats.length ? await window.dfFolder.ready() : { owner: '' };
      if (p.seats && p.seats.length && !place.owner) { S.note = place.word; S.going = false; drawTeam(); return; }
      // 開工前試跑:能不能在沙盒裡跑測試全是 AIB 說的;跑不起來先說,真人按「還是照開」才往下。這只是提醒,不擋
      if (!S.tried) {
        S.note = W.t_try_now; drawTeam();
        const id = S.id, said = tryWords(await call('POST', '/api/v1/act', { type: 'dev_flow_try_tools', project: id }));
        if (S.id !== id) { S.going = false; S.note = ''; draw(); return; } // 等的時候換了專案:不替那一個開人
        if (said) { S.note = said; S.askGo = true; S.going = false; drawTeam(); return; }
      }
      S.tried = false; S.askGo = false;
      // 開人、派工都是 AIB 自己做完(2.0 1223):按下去之後關掉這一頁,也不會留下開了卻沒任務的 AI
      S.note = fill(W.c_opening, { n: todo.filter((x) => !x.seat).length || todo.length }); drawTeam();
      const r = await call('POST', '/api/v1/act', { type: 'dev_flow_team_open', project, version: seen });
      if (S.id !== project) { S.going = false; S.note = ''; draw(); return; }
      if (!r.ok || !Array.isArray(r.body.done)) { S.note = r.code === 'team_changed' ? W.s_e_stale : r.code === 'folder_not_chosen' ? W.c_no_folder : whyAct(r); S.going = false; load(); return; }
      const of = (d) => (crewOf(p).find((x) => x.who === d.who) || { s: {} }).s;
      const rows = r.body.done, no1 = (d) => fill(W.t_not_made, { name: String(of(d).persona || '').slice(NEW.length) });
      const n = (f) => rows.filter(f).length;
      for (const d of rows) if (d.code) notes.push(d.code === 'persona_not_made' ? no1(d) : fill(d.seat ? W.c_no_name : W.c_no_open, { name: String(of(d).name || '') }) + ':' + (d.status === 202 ? W.t_finger : whyAct(d)));
      if (n((d) => d.code)) notes.push(W.c_retry);
      const ok = n((d) => d.opened), no = n((d) => !d.seat), gave = n((d) => d.seat && !d.opened && !d.left);
      // 排隊的不算在做事:照 AIB 開完之後說的數
      const queued = arr(r.body.opened).filter((o) => o.state === 'no_place').length;
      const said = ok || no ? [fill(W.t_done, { ok, no })] : [];
      S.note = said.concat(queued ? fill(W.c_queued, { n: queued }) : [], gave ? fill(W.c_gave, { n: gave }) : [], notes).join(' ');
    } finally { S.going = false; }
    // 每一位都開過、任務都交代過才說(只說一次):等你的清單、新畫面的審查卡都靠這一聲重讀
    document.dispatchEvent(new CustomEvent('dfw:did'));
    load();
  }
  // 試跑的結果照 AIB 的代號寫;都跑得起來是空字串
  const TRY_SANDBOX = { sandbox_not_on_windows: 't_try_windows', sandbox_tools_missing: 't_try_linux', sandbox_not_here: 't_try_none' };
  const TRY_SAID = { no_start: 't_try_no_start', may_not_start: 't_try_may_not', not_found: 't_try_not_found', not_allowed: 't_try_not_allowed', in_home: 't_try_in_home', too_slow: 't_try_too_slow', not_tried: 't_try_not_tried' };
  const TRY_SHUT = ['sandbox_not_on_windows', 'sandbox_tools_missing']; // 一定開不起來:不放「還是照開」,按了只會留下停著的 AI
  const word = (map, k) => (Object.prototype.hasOwnProperty.call(map, k) ? W[map[k]] : W.t_try_unread);
  function tryWords(r) {
    S.tryShut = false;
    if (!r.ok || typeof r.body.go !== 'boolean') return W.t_try_unread;
    if (r.body.go) return '';
    if (r.body.sandbox) { S.tryShut = TRY_SHUT.includes(r.body.sandbox); return word(TRY_SANDBOX, r.body.sandbox); }
    const out = r.body.known === false ? [W.t_try_unknown] : [], by = new Map(); // 同一種結果的程式寫成一句
    for (const x of arr(r.body.tools)) if (x && x.said !== 'starts') by.set(x.said, (by.get(x.said) || []).concat(String(x.tool || '')));
    for (const [said, tools] of by) out.push(fill(word(TRY_SAID, said), { tool: tools.join(' / ') }));
    return out.join(' ') || W.t_try_unread;
  }
  // 這一隊的每一位:寫的照順序,再來兩位審查。who 是 AIB 認這一位的名字(opened 的 who)
  function crewOf(p) {
    return arr(p.seats).map((s, i) => ({ who: String(i), s, role: 'write' })).concat(['reviewer', 'reviewer2'].filter((k) => p[k]).map((k) => ({ who: k, s: p[k], role: 'review' })));
  }
  // 還要做的:沒開的要開;開好了但有任務沒交代的只補交代。哪一格是誰是 AIB 說的,這一頁不自己記
  function crewTodo(t, p) {
    return crewOf(p).map((x) => {
      const o = arr(t.opened).find((r) => r.who === x.who) || {};
      return Object.assign(x, { left: arr(o.left), seat: String(o.seat || ''), key: String(o.key || ''), open: o.state === 'not_opened' });
    }).filter((x) => (x.open && x.key) || (x.seat && x.left.length));
  }
  const WHY_CREW = { no_flow_tool: 'c_no_tool', breakdown_outdated: 'c_outdated', idempotency_conflict: 'c_elsewhere' };
  function whyAct(r) {
    if (r.code === 'offline') return W.s_e_net;
    return W[Object.prototype.hasOwnProperty.call(WHY_CREW, r.code) ? WHY_CREW[r.code] : r.status === 403 ? 's_e_page' : 's_e_act'];
  }
  // 一位一列:開好了沒、還差什麼;按之前先說位子夠不夠、可以先關誰
  function crewBox(t) {
    const box = el('div', 'dfit'), opened = arr(t.opened);
    box.appendChild(el('div', 'dflv', W.c_head));
    for (const x of crewOf(t.team.plan)) {
      const o = opened.find((r) => r.who === x.who);
      if (!o) continue;
      const said = [W['c_' + o.state] || W.c_not_opened];
      if (o.seat && o.left.length) said.push(fill(W.c_left, { n: o.left.length }));
      if (o.seat && o.brand && o.brand !== x.s.brand) said.push(fill(W.c_other_brand, { brand: o.brand }));
      const row = el('div', 'dfline dfcoll');
      row.append(el('span', 'dflv', x.role === 'write' ? W.t_writer : W.t_reviewer), el('span', '', String(x.s.name || '')), el('span', 'dfat', said.join(' · ')));
      if (o.state === 'not_running') { const a = el('a', 'k', W.c_start); a.setAttribute('href', './#seat=' + encodeURIComponent(String(o.seat))); row.appendChild(a); } // 停著的:帶去啟動它
      box.appendChild(row);
    }
    if (!crewTodo(t, t.team.plan).length) box.appendChild(el('p', 'dfempty', W.c_all));
    const n = opened.filter((o) => o.state === 'not_opened').length, waits = opened.some((o) => o.state === 'no_place'), q = t.places || {};
    const free = Math.max(0, (Number(q.max) || 0) - (Number(q.used) || 0) - (Number(q.queued) || 0));
    if (n) box.appendChild(el('p', 'dfempty', fill(W.c_need, { n, free })));
    if (waits || n > free) {
      box.appendChild(el('p', 'dfempty', W.c_full));
      const names = arr(t.finished).map((s) => S.names[s.seat]).filter(Boolean);
      if (names.length) box.appendChild(el('p', 'dfempty', fill(W.c_close, { names: names.join('、') })));
    }
    return box;
  }
  function drawTeam() {
    const t = S.team, box = $('dfTeamBody');
    box.textContent = '';
    if (!t) return;
    if (!S.edit) S.edit = editFrom(t);
    const E = S.edit, v = t.team;
    $('dfTeamNone').hidden = !!v || t.breakdown_version !== null;
    if (v) box.appendChild(el('p', 'dfempty', fill(W.t_version, { v: v.version }) + ' · ' + (v.from_ai ? W.t_from_ai : W.t_from_you) + ' · ' + fmtAt(v.at)));
    if (t.breakdown_version === null) return;
    // 怎麼試還沒確認就先說:確認之前 AI 還改得動它;不擋組隊,按一下就到那一項
    const unsure = arr(S.bd && S.bd.tests_unconfirmed);
    if (unsure.length) {
      const line = el('div', 'dfline dfcoll');
      line.append(el('span', 'dfempty', fill(W.c_unsure, { n: unsure.length })), btn(W.c_unsure_go, () => document.dispatchEvent(new CustomEvent('dfw:lead', { detail: { kind: 'how_to_test', item: unsure[0] } }))));
      box.appendChild(line);
    }
    E.seats.forEach((s, i) => box.appendChild(seatRow(s, i, true)));
    for (const s of [E.reviewer, E.reviewer2]) box.appendChild(seatRow(s, -1, false));
    if (v && Array.isArray(t.opened)) box.appendChild(crewBox(t));
    const bar = el('div', 'dfbtns');
    const add = btn(W.t_add_seat, () => { const w = arr(t.brands).find((b) => b.write); E.seats.push({ name: W.t_writer + ' ' + (E.seats.length + 1), brand: w ? w.brand : '', model: '', role: 'author', persona: '', brain: '', minors: [] }); drawTeam(); });
    add.disabled = S.going; bar.appendChild(add);
    const sv = btn(W.t_save, save, 'g'); sv.disabled = S.going || !E.seats.length; bar.appendChild(sv);
    const rs = btn(W.t_restore, () => send({ type: 'dev_flow_team_restore', project: S.id }, () => { S.edit = null; })); rs.disabled = S.going || t.ai_version === null; bar.appendChild(rs);
    const go = btn(W.t_go, agree, 'g'); go.disabled = S.going || !v; bar.appendChild(go);
    if (S.askGo && !S.tryShut) { const any = btn(W.t_try_go, async () => { S.tried = true; try { await agree(); } finally { S.tried = false; } }); any.disabled = S.going || !v; bar.appendChild(any); }
    // 開了一部分:這顆鈕說清楚只補沒開的;都好了就不能再按
    if (v && arr(t.opened).some((o) => o.seat)) { if (crewTodo(t, v.plan).length) go.textContent = W.c_rest; else go.disabled = true; }
    box.appendChild(bar);
    const adds = [].concat(E.adds.roles, E.adds.personas, E.adds.brains);
    if (adds.length) box.appendChild(el('p', 'dfempty', adds.map((a) => a.name + ' · ' + W.t_added).join('、')));
    box.appendChild(addRow());
    if (S.note) box.appendChild(el('p', 'dfempty', S.note));
  }

  function draw() {
    $('dfSum').hidden = !S.id || !S.sum;
    $('dfTeam').hidden = !S.id || !S.team;
    drawSummary();
    if (!S.going) drawTeam();
  }

  // ── dev-flow.js 轉來的:打開、關上一個專案,串流的每一塊 ──
  document.addEventListener('dfw:open', (ev) => {
    S.id = String((ev.detail && ev.detail.id) || ''); S.sum = null; S.team = null; S.bd = null; S.pending = null; S.pick = {}; S.edit = null; S.adding = null; S.note = ''; S.tried = false; S.askGo = false;
    say(''); $('dfSum').hidden = true; $('dfTeam').hidden = true;
    load();
  });
  document.addEventListener('dfw:close', () => { S.id = ''; S.sum = null; S.team = null; S.edit = null; $('dfSum').hidden = true; $('dfTeam').hidden = true; });
  document.addEventListener('dfw:event', (ev) => {
    const blk = String(ev.detail || '');
    if (!S.id || !/^data:/m.test(blk)) return;
    const is = (t) => blk.includes('"type":"' + t + '"');
    if (EV_READ.some(is) || (S.team && arr(S.team.opened).some((o) => o.seat) && EV_SEAT.some(is))) load();
  });
  document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });

  $('dfSumHead').textContent = W.s_head;
  $('dfSumNone').textContent = W.s_none;
  $('dfSumPickHead').textContent = W.s_pick;
  $('dfSumGo').textContent = W.s_go;
  $('dfTeamHead').textContent = W.t_head;
  $('dfTeamNone').textContent = W.t_none;
  $('dfSumGo').addEventListener('click', start);
})();
