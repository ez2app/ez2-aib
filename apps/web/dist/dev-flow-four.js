// AI 開發流程:四個功能(dev-flow.html 打開一個專案後的「等你」「用量」「小事」「一鍵退回」;乙段 6.2 做法 r2,
// afb95 r1/r2 N1 N2、aeb5c r1/r2、18992 r1/r2;規定 R2、R13、R14、R15、R16、R22、R23、R24、R25)。
// 規矩:
//   1. 只用 /api/v1:讀 GET /api/v1/dev-flow/projects/{id}/waits、/rollbacks、/items;寫 POST /api/v1/act:
//      dev_flow_waiting_answer、dev_flow_usage_limit_set、dev_flow_small_add、dev_flow_rollback、dev_flow_rollback_undo、
//      dev_flow_snapshot_restore(crates/aibd/docs/dev-flow-api.md)。
//   2. 不輪詢、不計時(R2、R13、R15、R16):只聽 dev-flow.js 轉來的每一塊('dfw:event');EV_READ 那幾種才重讀;
//      打開專案、回到前景、自己做完一件事時讀一次;藏起來不讀不畫。等你不會自己過期，等多久都不算同意。
//   3. 等你是清單，不是同意(afb95 N1):退回、取消退回照樣要本人指紋(R24):202 帶單，等 owner.answer 那一塊，
//      approved 才帶單用同一把鑰匙重送。回答等你要帶當時看到的內容雜湊，內容變了 AIB 回新的，再看一次。
//   4. 項目名稱、檔名是別人的字:一律 textContent,不用 HTML 字串。
//   5. 每按一次新鑰匙;連不上之後同一件事再按，送同一把(不會做兩次)。
//   6. 畫面不出現內部名字(R23);字四語(R22),語系同工作區(aib.ws.lang),四語同 docs/i18n/GLOSSARY-aib2.json 的
//      ui.devflow.four.*。
'use strict';
(() => {
  const KEY = 'aib.page_credential'; // 同 dev-flow.js:配對交換頁存在這個分頁的 sessionStorage
  const OWNER_ANSWER = 'owner.answer';
  const EV_READ = ['dev_flow.wait.made', 'dev_flow.wait.answered', 'dev_flow.rollback.started', 'dev_flow.rollback.ended', 'dev_flow.step.moved', 'dev_flow.round.ended'];
  const W_ALL = {
    'zh-TW': { wait_head: "等你", wait_note: "等你是一份清單，不是同意:退回這類事照樣會跳出確認窗。", k_small_grown: "小事變大了:{files} 個檔、{lines} 行、做了 {minutes} 分鐘(估 {est} 分鐘)", k_usage_limit: "用量到上限了:第 {n} 格做完，下一步等你", k_usage_80: "用量過了八成:{used} / {budget}", k_rollback_stopped: "退回沒做:{why}", k_council_too_few: "遇事不決:回答的家數不夠，沒有整理", k_council_summarizer_failed: "遇事不決:整理沒交或讀不懂，不會自己當成可以開工", k_council_summarizer_is_author: "遇事不決:負責整理的 AI 正在寫這一項，換一個再開", k_council_conclusion: "遇事不決有結論了，請到遇事不決看過再決定", k_council_usage_limit: "遇事不決:用量到上限了，沒有送到外部", a_keep: "照小事繼續", a_general: "轉一般流程", a_go_on: "這次繼續", a_seen: "知道了", general_first: "先把這個任務的流程規章改成一般開發(會先問補審),再按一次。", changed: "內容變了，已換成新的，請再看一次。", answered: "這一題已經回過了。", usage_head: "用量", usage_line: "已用 {used} token,上限 {budget}", usage_none: "已用 {used} token，沒有上限", usage_set: "設上限", usage_clear: "不設上限", usage_bad: "上限要是 1 以上的整數。", usage_unknown: "還不知道用了多少", usage_unknown_line: "還不知道用了多少，上限 {budget}", usage_more: "有些沒有數字，實際更多", usage_note: "只算做任務和審查時寫出、新讀的；聊需求、整理和拆解不在內。", small_head: "小事", small_limits: "超過 {files} 個檔、{lines} 行或估的 {times} 倍時間就停下來問你", small_name: "要做什麼", small_test: "怎麼試(至少一行)", small_est: "估幾分鐘(可不填)", small_add: "直接做", small_need_test: "小事也要寫怎麼試。", small_done: "已加進去，走快速通道。", rb_head: "一鍵退回", rb_pick: "要退回哪一個任務", rb_list: "列出會退回什麼", rb_commits: "會反做 {n} 個 commit", rb_files: "會改回 {n} 個檔", rb_recheck: "要重看:{list}", rb_cannot: "退不回的:沒有", rb_go: "確認退回", rb_finger: "請在跳出的視窗按指紋確認。", rb_done: "退好了，先整份留底了。", rb_stopped: "沒有退回，作者那邊一個字都沒動:{why}", rb_changed: "清單變了，已重新列出，請再看一次。", rb_not_merged: "這個任務還沒合回，沒有東西可以退。", rb_running: "這個專案正在退回，等它做完。", rb_old_git: "這台的 git 太舊(要 2.40 以上),不能退回。", rb_not_accepted: "這個任務還沒驗收過，沒有可以退回的版本。", rb_past: "以前的退回", rb_undo: "取消退回", rb_restore: "取回留底成檔案", rb_restored: "已取回到 {folder}(留底 {sha})", r_done: "退好了", r_stopped: "沒做", r_interrupted: "上次沒做完", why_author_dirty: "作者那邊有還沒存進版本的改動", why_author_busy: "作者資料夾裡還有程式在跑", why_snapshot_limit: "留底超過上限", why_snapshot_unreadable: "有檔案讀不到", why_git_failed: "git 出錯", why_rollback_conflict: "跟後來的改動衝突", why_head_moved: "作者那邊剛又多了一版", why_files_changed: "留底後有檔案被改了", why_would_overwrite: "會蓋掉沒被追蹤的檔", why_not_fast_forward: "git 拒絕套上", why_repo_unsafe: "作者的 git 設定不安全", e_act: "沒做成，再按一次。", e_net: "連不上，再按一次(同一件事不會做兩次)。", e_page: "這個頁面不能做這件事，請用 AIB 內建的頁面。", e_read: "讀不到，稍後回到這一頁再看。", denied: "沒有確認，什麼都沒動。", nowin: "叫不出確認窗，什麼都沒動。" },
    'en': { wait_head: "Waiting for you", wait_note: "This is a list, not a yes: rolling back still asks in its own window.", k_small_grown: "This small task grew: {files} files, {lines} lines, {minutes} minutes of work (estimated {est})", k_usage_limit: "Usage reached the limit: cell {n} is done, the next step waits for you", k_usage_80: "Usage passed 80%: {used} / {budget}", k_rollback_stopped: "Not rolled back: {why}", k_council_too_few: "Ask the council: too few answered; nothing was summed up", k_council_summarizer_failed: "Ask the council: the summary did not come or could not be read; it is never taken as a go", k_council_summarizer_is_author: "Ask the council: the summarizer writes this task now; choose another and open it again", k_council_conclusion: "Ask the council has a conclusion; read it there and decide", k_council_usage_limit: "Ask the council: usage is at the limit; nothing was sent outside", a_keep: "Keep it small", a_general: "Move to the usual flow", a_go_on: "Go on this time", a_seen: "Got it", general_first: "First set this task's rulebook to the usual one (it asks about the review it skipped), then press again.", changed: "It changed; the new one is shown, read it again.", answered: "This was answered already.", usage_head: "Usage", usage_line: "Used {used} tokens, limit {budget}", usage_none: "Used {used} tokens, no limit", usage_set: "Set the limit", usage_clear: "Take the limit off", usage_bad: "The limit is a whole number, 1 or more.", usage_unknown: "Not known yet how much was used", usage_unknown_line: "Not known yet how much was used, limit {budget}", usage_more: "some gave no number, so it is really more", usage_note: "Counts only what was written and newly read while doing and reviewing tasks, not the talk, the summary or the breakdown.", small_head: "Small task", small_limits: "It stops to ask you past {files} files, {lines} lines or {times} times its estimate", small_name: "What to do", small_test: "How to test it (one line at least)", small_est: "Minutes it takes (may be left empty)", small_add: "Do it now", small_need_test: "A small task says how it is tested too.", small_done: "Added, on the fast lane.", rb_head: "Roll back", rb_pick: "Which task to roll back", rb_list: "List what goes back", rb_commits: "{n} commits are undone", rb_files: "{n} files go back", rb_recheck: "To look at again: {list}", rb_cannot: "What cannot be undone: nothing", rb_go: "Roll it back", rb_finger: "Confirm with your fingerprint in the window that opens.", rb_done: "Rolled back; everything was kept first.", rb_stopped: "Not rolled back; nothing of the author's changed: {why}", rb_changed: "The list changed; it was listed again, read it once more.", rb_not_merged: "This task is not merged back yet; there is nothing to roll back.", rb_running: "A rollback of this project is running; wait for it to end.", rb_old_git: "git on this computer is too old (2.40 or later is needed) to roll back.", rb_not_accepted: "This task has not passed its check yet; there is nothing to roll back.", rb_past: "Earlier rollbacks", rb_undo: "Undo the rollback", rb_restore: "Get the kept copy back as files", rb_restored: "Written to {folder} (kept copy {sha})", r_done: "Rolled back", r_stopped: "Not done", r_interrupted: "Cut off last time", why_author_dirty: "the author has changes not saved in a version", why_author_busy: "a program still works in the author's folder", why_snapshot_limit: "the copy to keep is over its limit", why_snapshot_unreadable: "a file could not be read", why_git_failed: "git failed", why_rollback_conflict: "it meets later changes", why_head_moved: "the author has a newer version now", why_files_changed: "files changed after they were kept", why_would_overwrite: "it would write over files not tracked", why_not_fast_forward: "git refused to apply it", why_repo_unsafe: "the author's git settings are not safe", e_act: "That did not go through; press again.", e_net: "Cannot connect; press again (it will not be done twice).", e_page: "This page cannot do that; use the page built into AIB.", e_read: "It could not be read; come back to this page later.", denied: "Not confirmed; nothing changed.", nowin: "The confirm window could not open; nothing changed." },
    'ja': { wait_head: "あなた待ち", wait_note: "これは一覧で、同意ではありません。差し戻しは別に確認の窓が出ます。", k_small_grown: "小さな作業が大きくなりました:{files} ファイル、{lines} 行、作業 {minutes} 分(見積もり {est} 分)", k_usage_limit: "使用量が上限に達しました:{n} マス目は終わり、次はあなた待ちです", k_usage_80: "使用量が 8 割を超えました:{used} / {budget}", k_rollback_stopped: "差し戻していません:{why}", k_council_too_few: "迷ったら相談:回答が足りず、まとめていません", k_council_summarizer_failed: "迷ったら相談:まとめが届かないか読めません。着手してよいとはみなしません", k_council_summarizer_is_author: "迷ったら相談:まとめ役がこの作業を書いています。別のまとめ役で開き直してください", k_council_conclusion: "迷ったら相談に結論が出ました。そこで読んで決めてください", k_council_usage_limit: "迷ったら相談:使用量が上限なので外部には送っていません", a_keep: "小さな作業のまま続ける", a_general: "通常の流れに移す", a_go_on: "今回は続ける", a_seen: "了解", general_first: "先にこの作業の進め方を通常の開発に変えて(飛ばしたレビューを先に聞きます)、もう一度押してください。", changed: "内容が変わりました。新しいものを表示したので、もう一度見てください。", answered: "これはもう答えてあります。", usage_head: "使用量", usage_line: "使用 {used} トークン、上限 {budget}", usage_none: "使用 {used} トークン、上限なし", usage_set: "上限を設定", usage_clear: "上限なしにする", usage_bad: "上限は 1 以上の整数です。", usage_unknown: "どれだけ使ったかまだ分かりません", usage_unknown_line: "どれだけ使ったかまだ分かりません、上限 {budget}", usage_more: "数字のない分があり、実際はもっと多いです", usage_note: "タスクの作業とレビューで書いた分と新しく読んだ分だけです。相談、まとめ、分解は含みません。", small_head: "小さな作業", small_limits: "{files} ファイル、{lines} 行、見積もりの {times} 倍を超えたら止まって聞きます", small_name: "やること", small_test: "試し方(1 行以上)", small_est: "見積もり分数(空でも可)", small_add: "すぐやる", small_need_test: "小さな作業でも試し方を書きます。", small_done: "追加しました。速い道で進みます。", rb_head: "差し戻し", rb_pick: "どの作業を差し戻すか", rb_list: "差し戻す内容を出す", rb_commits: "{n} 個の commit を打ち消します", rb_files: "{n} ファイルが戻ります", rb_recheck: "見直すもの:{list}", rb_cannot: "戻せないもの:なし", rb_go: "差し戻す", rb_finger: "開いた窓で指紋を使って確認してください。", rb_done: "差し戻しました。先に全部を控えてあります。", rb_stopped: "差し戻していません。作者側は何も変わっていません:{why}", rb_changed: "一覧が変わったので出し直しました。もう一度見てください。", rb_not_merged: "この作業はまだ統合されていないので、差し戻すものがありません。", rb_running: "このプロジェクトは差し戻し中です。終わるまで待ってください。", rb_old_git: "このコンピューターの git が古すぎます(2.40 以上が必要)。差し戻せません。", rb_not_accepted: "この作業はまだ検収されていないので、差し戻す版がありません。", rb_past: "以前の差し戻し", rb_undo: "差し戻しを取り消す", rb_restore: "控えをファイルで取り出す", rb_restored: "{folder} に取り出しました(控え {sha})", r_done: "差し戻し済み", r_stopped: "未実施", r_interrupted: "前回中断", why_author_dirty: "作者側に版に入っていない変更があります", why_author_busy: "作者のフォルダーでまだプログラムが動いています", why_snapshot_limit: "控えが上限を超えています", why_snapshot_unreadable: "読めないファイルがあります", why_git_failed: "git でエラー", why_rollback_conflict: "後の変更とぶつかります", why_head_moved: "作者側に新しい版ができました", why_files_changed: "控えたあとでファイルが変わりました", why_would_overwrite: "追跡していないファイルを上書きしてしまいます", why_not_fast_forward: "git が適用を断りました", why_repo_unsafe: "作者の git 設定が安全ではありません", e_act: "できませんでした。もう一度押してください。", e_net: "接続できません。もう一度押してください(二重には行われません)。", e_page: "このページではできません。AIB に内蔵のページを使ってください。", e_read: "読めませんでした。あとでこのページに戻ってください。", denied: "確認されませんでした。何も変わっていません。", nowin: "確認の窓が開けませんでした。何も変わっていません。" },
    'ko': { wait_head: "당신을 기다림", wait_note: "이것은 목록이지 동의가 아닙니다. 되돌리기는 따로 확인 창이 뜹니다.", k_small_grown: "작은 일이 커졌습니다: 파일 {files}개, {lines}줄, 작업 {minutes}분(예상 {est}분)", k_usage_limit: "사용량이 한도에 닿았습니다: {n}번째 칸은 끝났고 다음 단계는 당신을 기다립니다", k_usage_80: "사용량이 80%를 넘었습니다: {used} / {budget}", k_rollback_stopped: "되돌리지 않았습니다: {why}", k_council_too_few: "망설일 때 자문: 답이 모자라 정리하지 않았습니다", k_council_summarizer_failed: "망설일 때 자문: 정리가 오지 않았거나 읽을 수 없습니다. 시작해도 된다고 보지 않습니다", k_council_summarizer_is_author: "망설일 때 자문: 정리 담당이 지금 이 작업을 쓰고 있습니다. 다른 담당으로 다시 여세요", k_council_conclusion: "망설일 때 자문에 결론이 나왔습니다. 거기서 읽고 정하세요", k_council_usage_limit: "망설일 때 자문: 사용량이 한도라 외부로 보내지 않았습니다", a_keep: "작은 일로 계속", a_general: "일반 흐름으로 옮기기", a_go_on: "이번에는 계속", a_seen: "알겠습니다", general_first: "먼저 이 작업의 규칙을 일반 개발로 바꾸고(건너뛴 검토를 먼저 묻습니다) 다시 누르세요.", changed: "내용이 바뀌어 새것으로 바꿨습니다. 다시 보세요.", answered: "이미 답한 것입니다.", usage_head: "사용량", usage_line: "사용 {used}토큰, 한도 {budget}", usage_none: "사용 {used}토큰, 한도 없음", usage_set: "한도 설정", usage_clear: "한도 없애기", usage_bad: "한도는 1 이상의 정수입니다.", usage_unknown: "얼마나 썼는지 아직 알 수 없습니다", usage_unknown_line: "얼마나 썼는지 아직 알 수 없습니다, 한도 {budget}", usage_more: "숫자가 없는 것이 있어 실제로는 더 많습니다", usage_note: "작업과 검토에서 쓰고 새로 읽은 것만 셉니다. 상담, 정리, 분해는 넣지 않습니다.", small_head: "작은 일", small_limits: "파일 {files}개, {lines}줄, 예상의 {times}배를 넘으면 멈추고 묻습니다", small_name: "할 일", small_test: "시험 방법(한 줄 이상)", small_est: "예상 분(비워도 됨)", small_add: "바로 하기", small_need_test: "작은 일도 시험 방법을 씁니다.", small_done: "추가했습니다. 빠른 길로 갑니다.", rb_head: "되돌리기", rb_pick: "어느 작업을 되돌릴지", rb_list: "되돌릴 내용 보기", rb_commits: "commit {n}개를 되돌립니다", rb_files: "파일 {n}개가 돌아갑니다", rb_recheck: "다시 볼 것: {list}", rb_cannot: "되돌릴 수 없는 것: 없음", rb_go: "되돌리기 확인", rb_finger: "뜬 창에서 지문으로 확인하세요.", rb_done: "되돌렸습니다. 먼저 전부 보관해 두었습니다.", rb_stopped: "되돌리지 않았습니다. 작성자 쪽은 아무것도 바뀌지 않았습니다: {why}", rb_changed: "목록이 바뀌어 다시 냈습니다. 다시 보세요.", rb_not_merged: "이 작업은 아직 합쳐지지 않아 되돌릴 것이 없습니다.", rb_running: "이 프로젝트는 되돌리는 중입니다. 끝날 때까지 기다리세요.", rb_old_git: "이 컴퓨터의 git이 너무 오래됐습니다(2.40 이상 필요). 되돌릴 수 없습니다.", rb_not_accepted: "이 작업은 아직 검수를 통과하지 않아 되돌릴 판이 없습니다.", rb_past: "이전 되돌리기", rb_undo: "되돌리기 취소", rb_restore: "보관본을 파일로 꺼내기", rb_restored: "{folder}에 꺼냈습니다(보관본 {sha})", r_done: "되돌림", r_stopped: "안 함", r_interrupted: "지난번 중단", why_author_dirty: "작성자 쪽에 판에 넣지 않은 변경이 있습니다", why_author_busy: "작성자 폴더에서 아직 프로그램이 돌고 있습니다", why_snapshot_limit: "보관본이 한도를 넘었습니다", why_snapshot_unreadable: "읽을 수 없는 파일이 있습니다", why_git_failed: "git 오류", why_rollback_conflict: "나중 변경과 부딪힙니다", why_head_moved: "작성자 쪽에 새 판이 생겼습니다", why_files_changed: "보관한 뒤 파일이 바뀌었습니다", why_would_overwrite: "추적하지 않는 파일을 덮어씁니다", why_not_fast_forward: "git이 적용을 거부했습니다", why_repo_unsafe: "작성자의 git 설정이 안전하지 않습니다", e_act: "되지 않았습니다. 다시 누르세요.", e_net: "연결할 수 없습니다. 다시 누르세요(두 번 처리되지 않습니다).", e_page: "이 페이지에서는 할 수 없습니다. AIB 내장 페이지를 쓰세요.", e_read: "읽지 못했습니다. 나중에 이 페이지로 돌아오세요.", denied: "확인되지 않았습니다. 아무것도 바뀌지 않았습니다.", nowin: "확인 창을 열 수 없었습니다. 아무것도 바뀌지 않았습니다." },
  };
  const lang = (() => { try { const v = localStorage.getItem('aib.ws.lang'); if (/^(zh-TW|en|ja|ko)$/.test(v)) return v; } catch (e) { /* 讀不到就看瀏覽器 */ } const l = String((navigator.languages && navigator.languages[0]) || navigator.language || '').toLowerCase(); return /^zh/.test(l) ? 'zh-TW' : /^ja/.test(l) ? 'ja' : /^ko/.test(l) ? 'ko' : /^en/.test(l) ? 'en' : 'zh-TW'; })();
  const W = W_ALL[lang];
  const $ = (id) => document.getElementById(id);
  const fill = (t, o) => String(t).replace(/\{(\w+)\}/g, (m, k) => (k in o ? String(o[k]) : m));
  const fmtAt = (s) => { const d = new Date(String(s || '')); if (!s || isNaN(d)) return ''; try { return d.toLocaleString(lang, { dateStyle: 'medium', timeStyle: 'short' }); } catch (e) { return d.toLocaleString(); } };
  const newKey = () => {
    if (crypto.randomUUID) return crypto.randomUUID();
    const b = new Uint8Array(16); crypto.getRandomValues(b);
    return Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');
  };
  const arr = (v) => (Array.isArray(v) ? v : []);
  const num = (v) => (typeof v === 'number' && isFinite(v) ? v.toLocaleString(lang) : '—');
  function el(tag, cls, text) { const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e; }
  function btn(text, fn, cls) { const b = el('button', 'k' + (cls ? ' ' + cls : ''), text); b.type = 'button'; b.addEventListener('click', fn); return b; }
  function token() { try { return sessionStorage.getItem(KEY) || ''; } catch (e) { return ''; } }
  async function call(method, path, body) {
    const t = token();
    if (!t) return { ok: false, status: 401, code: 'no_credential', body: {} };
    const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
    const h = tabH({ Accept: 'application/json', Authorization: 'Bearer ' + t });
    const init = { method, headers: h, cache: 'no-store', credentials: 'omit' };
    if (body !== undefined) { h['Content-Type'] = 'application/json'; init.body = JSON.stringify(body); }
    let r;
    try { r = await fetch(path, init); } catch (e) { return { ok: false, status: 0, code: 'offline', body: {} }; }
    let j = null;
    try { j = await r.json(); } catch (e) { j = null; }
    const o = j && typeof j === 'object' ? j : {};
    return { ok: r.ok, status: r.status, code: typeof o.code === 'string' ? o.code : '', body: o };
  }

  // 一個打開的專案的等你、用量、小事、退回
  const S = { id: '', waits: null, rbs: null, items: [], busy: false, again: false, pending: null, acting: false, pick: '', list: null, wait: null, note: '', noteGood: false };
  function say(text, good) { S.note = text || ''; S.noteGood = !!good; const m = $('dfFourMsg'); m.textContent = S.note; m.className = 'dfmsg' + (good ? ' ok' : ''); m.hidden = !S.note; }
  const base = () => '/api/v1/dev-flow/projects/' + encodeURIComponent(S.id);
  async function load() {
    if (document.hidden || !S.id) return; // 藏起來不讀不畫
    if (S.busy) { S.again = true; return; }
    S.busy = true;
    try {
      const w = await call('GET', base() + '/waits');
      const r = await call('GET', base() + '/rollbacks');
      const i = await call('GET', base() + '/items');
      if (!w.ok || !Array.isArray(w.body.waits)) say(W.e_read);
      S.waits = w.ok && Array.isArray(w.body.waits) ? w.body : null;
      S.rbs = r.ok && Array.isArray(r.body.rollbacks) ? r.body : null;
      S.items = i.ok ? arr(i.body.items) : [];
      draw();
    } finally {
      S.busy = false;
      if (S.again) { S.again = false; load(); }
    }
  }
  const nameOf = (id) => { const x = S.items.find((y) => y.id === id); return x ? String(x.name || '') : String(id || ''); };

  // 一次動作:每次新鑰匙;連不上之後同一件事再按,送同一把;202 帶單時留著鑰匙等指紋
  const WHY = { still_fast_lane: 'general_first', wait_changed: 'changed', wait_answered: 'answered', how_to_test_required: 'small_need_test', list_changed: 'rb_changed', rollback_running: 'rb_running', git_too_old: 'rb_old_git', not_merged_back: 'rb_not_merged', not_accepted: 'rb_not_accepted', no_head: 'rb_not_accepted', owner_check_unavailable: 'nowin', denied: 'denied', expired: 'denied', pair_touch_busy: 'denied', pair_touch_cooling: 'denied', pair_touch_limited: 'denied', page_only: 'e_page' };
  const whyOf = (code) => (Object.prototype.hasOwnProperty.call(W, 'why_' + code) ? W['why_' + code] : String(code || ''));
  async function send(body, done) {
    if (S.acting) return null;
    const sig = JSON.stringify(body);
    const key = S.pending && S.pending.sig === sig ? S.pending.key : newKey();
    S.pending = { sig, key };
    S.acting = true;
    let r;
    try { r = await call('POST', '/api/v1/act', Object.assign({}, body, { idem_key: key })); } finally { S.acting = false; }
    if (r.code === 'offline') { say(W.e_net); return null; } // 不確定做了沒:留著同一把鑰匙
    if (r.status === 202 && typeof r.body.ticket === 'string') return Object.assign(r, { key });
    S.pending = null;
    if (r.ok) { say(''); if (done) done(r.body); load(); return r; }
    if (r.body && r.body.list) S.list = { item: S.pick, undo: S.list && S.list.undo, got: r.body.list, sha: r.body.list_sha256 };
    if (r.body && r.body.detail && !Object.prototype.hasOwnProperty.call(WHY, r.code)) say(fill(W.rb_stopped, { why: whyOf(r.code) }));
    else say(W[Object.prototype.hasOwnProperty.call(WHY, r.code) ? WHY[r.code] : r.status === 403 ? 'e_page' : 'e_act']);
    if (r.status === 409) load();
    return null;
  }

  // ── 等你 ──
  const ANSWERS = { small_grown: ['keep', 'general'], usage_limit: ['go_on'], usage_80: ['seen'], rollback_stopped: ['seen'], council_waiting: ['seen'] };
  function waitWords(w) {
    const c = w.content && typeof w.content === 'object' ? w.content : {};
    const head = c.item ? nameOf(c.item) + ' · ' : '';
    if (w.kind === 'small_grown') return head + fill(W.k_small_grown, { files: num(c.files), lines: num(c.lines), minutes: num(c.minutes), est: num(c.est_min) });
    if (w.kind === 'usage_limit') return head + fill(W.k_usage_limit, { n: num(c.n) });
    if (w.kind === 'usage_80') return fill(W.k_usage_80, { used: num(c.used_milli), budget: num(c.budget_milli) });
    if (w.kind === 'rollback_stopped') return head + fill(W.k_rollback_stopped, { why: whyOf(c.stop && c.stop.code) });
    // 乙段 2.5 遇事不決停下來等你:why 是固定的幾個字(too_few、summarizer_failed、summarizer_is_author、conclusion、usage_limit)
    if (w.kind === 'council_waiting') { const k = 'k_council_' + c.why; return head + (Object.prototype.hasOwnProperty.call(W, k) ? W[k] : ''); }
    return '';
  }
  function drawWaits() {
    const box = $('dfWaitList'), g = S.waits;
    box.textContent = '';
    const open = g ? arr(g.waits).filter((w) => w.open && Object.prototype.hasOwnProperty.call(ANSWERS, w.kind)) : []; // 不認得的種類外框會列
    for (const w of open) {
      const li = el('li', 'dfrow');
      li.appendChild(el('span', 'dfnm', waitWords(w)));
      li.appendChild(el('span', 'dfat', fmtAt(w.made_at)));
      for (const a of ANSWERS[w.kind] || []) {
        const b = btn(W['a_' + a], () => send({ type: 'dev_flow_waiting_answer', wait: w.id, answer: a, content_sha256: w.content_sha256 }), a === 'keep' || a === 'go_on' ? 'g' : '');
        b.disabled = S.acting; li.appendChild(b);
      }
      box.appendChild(li);
    }
  }

  // ── 用量 ──
  function drawUsage() {
    const g = S.waits, u = g && g.usage ? g.usage : {};
    const none = u.budget_milli === null || u.budget_milli === undefined;
    const known = typeof u.used_milli === 'number'; // 沒有半個數字就說不知道,不寫 0
    const line = known ? (none ? W.usage_none : W.usage_line) : none ? W.usage_unknown : W.usage_unknown_line;
    $('dfUsageLine').textContent = fill(line, { used: num(u.used_milli), budget: none ? '' : num(u.budget_milli) }) + (u.more ? '(' + W.usage_more + ')' : '');
    $('dfUsageLine').className = 'dfempty' + (u.at_limit || u.past_80 ? ' bad' : '');
  }
  function setLimit(clear) {
    const g = S.waits;
    if (!g) return;
    const v = clear ? null : Number(String($('dfUsageIn').value || '').trim());
    if (!clear && !(Number.isInteger(v) && v >= 1)) { say(W.usage_bad); return; }
    send({ type: 'dev_flow_usage_limit_set', project: S.id, rev: g.rev, budget_milli: v }, () => { $('dfUsageIn').value = ''; });
  }

  // ── 小事 ──
  function drawSmall() {
    const s = S.waits && S.waits.small ? S.waits.small : {};
    $('dfSmallLimits').textContent = fill(W.small_limits, { files: num(s.files_max), lines: num(s.lines_max), times: num(s.time_times) });
  }
  function addSmall() {
    const name = String($('dfSmallName').value || '').trim(), test = String($('dfSmallTest').value || ''), est = String($('dfSmallEst').value || '').trim();
    if (!test.trim()) { say(W.small_need_test); return; }
    const body = { type: 'dev_flow_small_add', project: S.id, name, how_to_test: test };
    if (est) body.est_min = Number(est);
    send(body, () => { $('dfSmallName').value = ''; $('dfSmallTest').value = ''; $('dfSmallEst').value = ''; say(W.small_done, true); });
  }

  // ── 一鍵退回:列出 → 確認(202 帶單)→ 等 owner.answer(串流那一塊)→ approved 才帶單重送,同一把鑰匙 ──
  async function listFor(item, undo) {
    S.pick = item;
    const body = undo ? { type: 'dev_flow_rollback_undo', rollback: undo, dry_run: true } : { type: 'dev_flow_rollback', item, dry_run: true };
    S.list = null;
    await send(body, (b) => { S.list = { item, undo, got: b.list, sha: b.list_sha256 }; });
    draw();
  }
  async function confirm() {
    const L = S.list;
    if (!L || !L.got) return;
    const body = L.undo ? { type: 'dev_flow_rollback_undo', rollback: L.undo } : { type: 'dev_flow_rollback', item: L.item };
    Object.assign(body, { dry_run: false, list_sha256: L.sha, b: L.got.b, h: L.got.h, c: L.got.c });
    const r = await send(body, () => { S.list = null; say(W.rb_done, true); });
    if (!r || r.status !== 202) return;
    say(W.rb_finger, true);
    S.wait = { ticket: r.body.ticket, body, key: r.key };
  }
  function ownerSaid(blk) {
    if (!S.wait || !blk.includes('"type":"' + OWNER_ANSWER + '"')) return;
    let v = null;
    try { v = JSON.parse(blk.split('\n').filter((l) => l.startsWith('data:')).map((l) => l.slice(5)).join('\n')); } catch (e) { return; }
    const p = v && v.payload && typeof v.payload === 'object' ? v.payload : {};
    if (p.ticket !== S.wait.ticket) return;
    const w = S.wait; S.wait = null;
    if (p.outcome !== 'approved') { S.pending = null; say(W.denied); return; }
    const again = Object.assign({}, w.body, { ticket: w.ticket });
    S.pending = { sig: JSON.stringify(again), key: w.key }; // 同一把鑰匙:AIB 算雜湊時不算 ticket
    send(again, () => { S.list = null; say(W.rb_done, true); });
  }
  function drawRollback() {
    const sel = $('dfRbPick'), keep = sel.value || S.pick;
    sel.textContent = '';
    for (const it of S.items) { const o = el('option', '', String(it.name || '')); o.value = it.id; sel.appendChild(o); }
    if (keep) sel.value = keep;
    const box = $('dfRbList'); box.textContent = '';
    const L = S.list;
    if (L && L.got) {
      const g = L.got;
      box.appendChild(el('p', 'dfempty', (L.undo ? W.rb_undo : nameOf(L.item)) + ' · ' + fill(W.rb_commits, { n: arr(g.commits).length }) + ' · ' + fill(W.rb_files, { n: arr(g.files).length })));
      if (arr(g.recheck).length) box.appendChild(el('p', 'dfempty', fill(W.rb_recheck, { list: arr(g.recheck).map(nameOf).join('、') })));
      box.appendChild(el('p', 'dfempty', W.rb_cannot));
      const files = el('ul', 'dfrbfiles');
      for (const f of arr(g.files).slice(0, 50)) files.appendChild(el('li', 'dfnm', String(f)));
      box.appendChild(files);
      const go = btn(W.rb_go, confirm, 'g'); go.disabled = S.acting || !!S.wait; box.appendChild(go);
    }
    const past = $('dfRbPast'); past.textContent = '';
    const rows = S.rbs ? arr(S.rbs.rollbacks) : [];
    $('dfRbPastHead').hidden = !rows.length;
    for (const r of rows.slice().reverse()) {
      const e = r.end || null, li = el('li', 'dfrow');
      const res = e ? (e.result === 'done' ? W.r_done : e.result === 'interrupted' ? W.r_interrupted : W.r_stopped) : W.rb_running;
      li.appendChild(el('span', 'dfnm', (r.undo_of ? W.rb_undo + ' · ' : '') + nameOf(r.item) + ' #' + r.n));
      li.appendChild(el('span', 'dfst', res));
      li.appendChild(el('span', 'dfat', fmtAt(r.at)));
      if (e && e.result === 'done' && e.made) li.appendChild(btn(W.rb_undo, () => listFor(r.item, r.id)));
      if (e && e.snapshot) li.appendChild(btn(W.rb_restore, () => send({ type: 'dev_flow_snapshot_restore', rollback: r.id }, (b) => say(fill(W.rb_restored, { folder: String(b.folder || ''), sha: String(b.snapshot || '') }), true))));
      past.appendChild(li);
    }
  }

  // 等你、用量與小事、一鍵退回在不同的站(3.3.5):三塊一起出現、一起藏
  function show(on) { for (const id of ['dfFour', 'dfFourWork', 'dfBackSec']) $(id).hidden = !on; }
  function draw() {
    show(!!S.id && !!S.waits);
    if (!S.waits) return;
    drawWaits(); drawUsage(); drawSmall(); drawRollback();
  }

  // ── dev-flow.js 轉來的:打開、關上一個專案,串流的每一塊 ──
  document.addEventListener('dfw:open', (ev) => {
    S.id = String((ev.detail && ev.detail.id) || ''); S.waits = null; S.rbs = null; S.items = []; S.pending = null; S.list = null; S.wait = null; S.pick = '';
    say(''); show(false);
    load();
  });
  document.addEventListener('dfw:close', () => { S.id = ''; S.waits = null; S.rbs = null; S.list = null; S.wait = null; show(false); });
  document.addEventListener('dfw:event', (ev) => {
    const blk = String(ev.detail || '');
    if (!S.id || !/^data:/m.test(blk)) return;
    ownerSaid(blk);
    if (EV_READ.some((t) => blk.includes('"type":"' + t + '"'))) load();
  });
  document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });

  $('dfWaitHead').textContent = W.wait_head;
  $('dfWaitNote').textContent = W.wait_note;
  $('dfUsageHead').textContent = W.usage_head;
  $('dfUsageNote').textContent = W.usage_note;
  $('dfUsageSet').textContent = W.usage_set;
  $('dfUsageClear').textContent = W.usage_clear;
  $('dfSmallHead').textContent = W.small_head;
  $('dfSmallName').placeholder = W.small_name;
  $('dfSmallTest').placeholder = W.small_test;
  $('dfSmallEst').placeholder = W.small_est;
  $('dfSmallGo').textContent = W.small_add;
  $('dfBackHead').textContent = W.rb_head;
  $('dfRbPickHead').textContent = W.rb_pick;
  $('dfRbGo').textContent = W.rb_list;
  $('dfRbPastHead').textContent = W.rb_past;
  $('dfUsageSet').addEventListener('click', () => setLimit(false));
  $('dfUsageClear').addEventListener('click', () => setLimit(true));
  $('dfSmallGo').addEventListener('click', addSmall);
  $('dfRbGo').addEventListener('click', () => { const v = $('dfRbPick').value; if (v) listFor(v, null); });
})();
