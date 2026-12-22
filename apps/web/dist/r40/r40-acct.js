// r40 左下「AI 登入」面板接帳號接力(b58db 12-15;9ad07 派工,r40 = r40b 100%)
// r40b 的面板(side40.js LBP.ai):「先用哪個(到上限就換下一個)· 每週剩多少」一份清單,每列 順序 · 帳號 · 剩多少 · 每週條,底下「+ 登入另一個帳號」。
// 資料走帳號接力同一份 acct_list(ws.js 舊頁也讀這份;18992 7f9ee9eb7c 的欄位):
//   providers[] 照 aibd 的順序;每家 accounts[] 照接力順序(第 1 組到上限換第 2 組)
//   usage[] {name five_hour | seven_day, used_pct, resets_at, observed_at, stale};state ok | limit | relogin;limited_until(到上限的那組什麼時候放出來)
// shell.js(39ac5)不改:載入後由 r40-data.js 把 LBP.ai.body 換成這裡的 body。
//   舊 aibd(沒有 acct_list)= 照舊「這個功能還沒接上」;外掛沒開 = 照樣列各家這台原本的登入,上面一句說要去「外掛」打開「多帳號接力」。
// 「+ 登入另一個帳號」:API Key(acct_add)與 OAuth(acct_add method oauth,開瀏覽器登入);OAuth 的那幾列多一顆「重綁」(provider_relogin + account_id)。
// 順序就是唯一規則(Andy 12-15,9ad07 轉):不再有「先用 Key、訂閱當備用」的開關(18992 拿掉那支 act 與後台的自動提升 / 收回);要先用 Key 就把 Key 排到前面。
// 帳號接力的順序與 Key 上限(9ad07 12-17,r42;照 ws.js aiLoginHtml):同一家內拖拉或「往前 / 往後」排,改了才出「存順序(要本人驗證)」「還原」,存 = acct_order {provider, ids}(r40owner)
//   API Key 那幾組多一行「額度上限 $已用 / $上限 (%)」或「未設上限」,「設額度」⇒ 上限 / 不限 / 歸零已用 = acct_key_cap(只在本機內建頁;r43 起走 r40owner:收緊 aibd 直接存，放寬要本人確認);只照順序(不分 Key 或訂閱先後)
//   aibd 沒有 acct_order / acct_key_cap(capabilities.acts)就不出這些鈕;新加的字四語(照 <html lang>)
// 每列「編輯」(r46;Andy 12-18「為什麼 沒有編輯?」,9ad07):名稱 = acct_label、重綁時用哪個瀏覽器 = acct_browser(瀏覽器清單 relogin_browsers);兩個都不叫指紋、只收內建頁(account_relay.rs label_act / browser_act)
//   名稱:去頭尾空白 1–40 字(照碼點數),沒動就不送(aibd 的預設名「主帳號」照語言顯示,原樣存回去會變成本人取的名);瀏覽器只有能重綁的列(rl)才有;重綁 / 緊急停用 / 刪除 / 設額度留在外面
// 兩條都要本人驗證(r40-owner.js),登入那一步照 ws.js relogin():開登入頁 → Claude / Antigravity 貼回碼、其他家在登入頁輸入這裡的碼 → 每 3 秒問結果。
(function () {
  'use strict';
  const NAME = { claude: 'Claude', codex: 'Codex', copilot: 'Copilot', grok: 'Grok', agy: 'Antigravity', gemini: 'Gemini' };
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const hm = (sec) => { const d = new Date(sec * 1000); return String(d.getHours()).padStart(2, '0') + ':' + String(d.getMinutes()).padStart(2, '0'); };
  const md = (ms) => { const d = new Date(ms); return (d.getMonth() + 1) + '/' + d.getDate(); };
  const when = (sec, nowS) => (new Date(sec * 1000).toDateString() === new Date(nowS * 1000).toDateString() ? '' : md(sec * 1000) + ' ') + hm(sec);
  // 能從頁面重新登入的幾家(provider_login.rs PROVIDERS;ws.js RELOG_NAME)
  const RL = { claude: 1, codex: 1, grok: 1, copilot: 1, agy: 1 };
  // 新加的字四語(zh-TW / en / ja / ko,照 <html lang>);其他字照舊
  const W = {
    up: ['往前', 'Move up', '上へ', '위로'], down: ['往後', 'Move down', '下へ', '아래로'],
    save: ['存 {p} 的順序(要本人驗證)', 'Save the {p} order (confirm it is you)', '{p} の順番を保存(本人確認あり)', '{p} 순서 저장(본인 확인 필요)'],
    undo: ['還原', 'Undo', '元に戻す', '되돌리기'],
    rm: ['刪除', 'Delete', '削除', '삭제'],
    spentLocal: ['本機累計，不是帳單', 'Running total on this machine, not a bill', 'この端末での累計で、請求額ではありません', '이 기기에서의 누계이며 청구액이 아닙니다'],
    // r42 第 3 項(9ad07 12-17):刪除 / 停用確認窗、刪除 / 停用 / 重新啟用的結果與錯誤字四語;本人驗證窗裡的字(r40owner.act 第三個參數、aibd 的 said)不在這裡
    rmT: ['刪除 {n}', 'Delete {n}', '{n} を削除', '{n} 삭제'],
    rmQ: ['確定刪除「{l}」?這組的登入會真的刪掉,不能救回。', 'Delete “{l}”? This sign-in is deleted for good and cannot be recovered.', '「{l}」を削除しますか?このログインは完全に削除され、元に戻せません。', '「{l}」을(를) 삭제할까요? 이 로그인은 완전히 삭제되며 되돌릴 수 없습니다.'],
    rmQk: ['確定刪除「{l}」?這組的登入與金鑰會真的刪掉,不能救回。', 'Delete “{l}”? This sign-in and its key are deleted for good and cannot be recovered.', '「{l}」を削除しますか?このログインとキーは完全に削除され、元に戻せません。', '「{l}」을(를) 삭제할까요? 이 로그인과 키는 완전히 삭제되며 되돌릴 수 없습니다.'],
    rmOk: ['刪除(要本人驗證)', 'Delete (confirm it is you)', '削除(本人確認あり)', '삭제(본인 확인 필요)'],
    rmDone: ['已刪除 {p} 帳號「{l}」', 'Deleted the {p} account “{l}”', '{p} のアカウント「{l}」を削除しました', '{p} 계정 「{l}」을(를) 삭제했습니다'],
    rmNo: ['沒刪除「{l}」:{w}', 'Not deleted “{l}”: {w}', '「{l}」を削除していません:{w}', '「{l}」을(를) 삭제하지 않았습니다: {w}'],
    loading: ['讀取中…', 'Loading…', '読み込み中…', '불러오는 중…'],
    dzT: ['緊急停用 {n}', 'Emergency stop {n}', '{n} を緊急停止', '{n} 긴급 중지'],
    dzNoUse: ['新開的席、接力都不再用「{l}」。', 'New seats and the relay will no longer use “{l}”.', '新しく開く席もリレーも「{l}」を使わなくなります。', '새로 여는 자리와 릴레이 모두 「{l}」을(를) 더 이상 쓰지 않습니다.'],
    inTurn: [' · 這一輪還在做', ' · still working on this turn', ' · このターンはまだ作業中', ' · 이번 차례 아직 작업 중'],
    bz_lease_held_or_queued: ['手上有測試機或在排隊', 'Holds a test machine or is queued', 'テスト機を持っているか順番待ち中', '테스트 기기를 잡고 있거나 대기 중'],
    bz_receipt_in_flight: ['有收據還在跑', 'A receipt is still running', '実行中のレシートがあります', '실행 중인 영수증이 있음'],
    bz_background_work: ['背景還有工作在跑', 'Background work is still running', 'バックグラウンドの作業が実行中', '백그라운드 작업이 실행 중'],
    bz_procs_unread: ['有程式的輸出還沒讀', 'Program output not read yet', '未読のプログラム出力があります', '아직 읽지 않은 프로그램 출력이 있음'],
    sep: ['、', ', ', '、', ', '], semi: [';', '; ', '。', '; '],
    dzStop: ['一併停下正在用它的席', 'Also stop the seats using it', '使っている席も止める', '이 계정을 쓰는 자리도 함께 중지'],
    dzReOff: ['停完直接用主帳號接續', 'After stopping, continue on the main account', '止めたらメインアカウントで続ける', '중지 후 기본 계정으로 이어서 진행'],
    dzRe: ['停完直接換下一個帳號接續', 'After stopping, continue on the next account', '止めたら次のアカウントで続ける', '중지 후 다음 계정으로 이어서 진행'],
    dzLater: ['之後要再用,按「重新啟用」(要本人驗證)。', 'To use it again later, press “Re-enable” (confirm it is you).', 'また使うときは「再有効化」を押します(本人確認あり)。', '다시 쓰려면 「다시 사용」을 누르세요(본인 확인 필요).'],
    dzOk: ['停用', 'Stop', '停止', '중지'],
    dzDryErr: ['讀不到停用前的資料:{w}', 'Could not read what stopping would affect: {w}', '停止の前の情報を読めませんでした:{w}', '중지 전 정보를 읽지 못했습니다: {w}'],
    noFeat: ['這台 AIB 還沒有這個功能', 'This AIB does not have this feature yet', 'この AIB にはまだこの機能がありません', '이 AIB에는 아직 이 기능이 없습니다'],
    rejoined: ['已換下一個帳號接續', 'Continued on the next account', '次のアカウントで続けています', '다음 계정으로 이어서 진행'],
    rjLease: ['有勾接續,但它手上有測試機,要先由人放掉才接', 'Continue was ticked, but it holds a test machine; a person must release it first', '続行にチェックしましたが、テスト機を持っているので人が先に手放す必要があります', '이어서 진행을 체크했지만 테스트 기기를 잡고 있어 사람이 먼저 놓아야 합니다'],
    rjNoStart: ['帳號換好了;請看左欄「已關閉的 AI」,有它就按「再啟動」,沒有就不用按', 'Account switched. Check “Closed AIs” in the left column: if it is there, press “Restart”; if not, nothing to do', 'アカウントを切り替えました。左の「終了した AI」を見て、あれば「再起動」を押してください。なければ何もしなくて大丈夫です', '계정을 전환했습니다. 왼쪽 “닫힌 AI”를 보고, 있으면 “다시 시작”을 누르세요. 없으면 누르지 않아도 됩니다'],
    rjWait: ['帳號停用,等換帳號', 'Account stopped; waiting for another account', 'アカウント停止中、別のアカウント待ち', '계정 중지됨, 다른 계정 대기 중'],
    leaseL: ['{s} 手上有測試機{h},請人看', '{s} holds a test machine{h}; please have a person check', '{s} がテスト機を持っています{h}。人が確認してください', '{s}이(가) 테스트 기기를 잡고 있습니다{h}. 사람이 확인하세요'],
    dzSame: ['{p}「{l}」本來就停用了', '{p} “{l}” was already stopped', '{p}「{l}」はもともと停止中です', '{p} 「{l}」은(는) 이미 중지되어 있습니다'],
    dzDone: ['已停用 {p}「{l}」', 'Stopped {p} “{l}”', '{p}「{l}」を停止しました', '{p} 「{l}」을(를) 중지했습니다'],
    dzOn: ['還有 {n} 位 AI 在用它({s})', '{n} AIs still use it ({s})', 'まだ {n} 人の AI が使っています({s})', '아직 AI {n}명이 사용 중({s})'],
    dzNo: ['沒停用「{l}」:{w}', 'Not stopped “{l}”: {w}', '「{l}」を停止していません:{w}', '「{l}」을(를) 중지하지 않았습니다: {w}'],
    enSame: ['{p}「{l}」本來就沒停用', '{p} “{l}” was not stopped', '{p}「{l}」はもともと停止していません', '{p} 「{l}」은(는) 중지되어 있지 않았습니다'],
    enDone: ['已重新啟用 {p}「{l}」', 'Re-enabled {p} “{l}”', '{p}「{l}」を再有効化しました', '{p} 「{l}」을(를) 다시 사용하도록 했습니다'],
    enNo: ['沒重新啟用「{l}」:{w}', 'Not re-enabled “{l}”: {w}', '「{l}」を再有効化していません:{w}', '「{l}」을(를) 다시 사용하지 않았습니다: {w}'],
    offline: ['連不上', 'Cannot connect', '接続できません', '연결할 수 없음'],
    drag: ['按住左邊的 ⠿ 上下拖，或按往前 / 往後，改同一家的順序;第 1 組到上限，新開的席改用下一組', 'Hold ⠿ on the left and drag, or use Move up / Move down, to reorder within one provider; when account 1 hits its limit, new seats use the next one', '左の ⠿ を押したまま上下に動かすか「上へ / 下へ」で、同じ会社の中で並べ替えます。1 番が上限になると、新しい席は次のアカウントを使います', '왼쪽 ⠿를 누른 채 위아래로 끌거나 「위로 / 아래로」로 같은 회사 안에서 순서를 바꿉니다. 1번이 한도에 도달하면 새 자리는 다음 계정을 씁니다'],
    ordWhat: ['改 {p} 帳號接替順序:{x}', 'Change the {p} account order: {x}', '{p} のアカウントの順番を変更:{x}', '{p} 계정 순서 변경: {x}'],
    ordDone: ['已存 {p} 的順序', 'Saved the {p} order', '{p} の順番を保存しました', '{p} 순서를 저장했습니다'],
    ordSame: ['跟原本一樣，沒有改', 'Same as before, nothing changed', '前と同じなので変更していません', '전과 같아서 바꾸지 않았습니다'],
    ordNo: ['沒存順序:{w}', 'Order not saved: {w}', '順番を保存していません:{w}', '순서를 저장하지 않았습니다: {w}'],
    order_changed: ['帳號剛有變動，順序重新讀過了，再排一次', 'The accounts just changed; the order was reloaded, arrange it again', 'アカウントが変わったので順番を読み直しました。もう一度並べてください', '계정이 방금 바뀌어 순서를 다시 읽었습니다. 다시 정렬하세요'],
    bad_acct_order: ['送出的順序不對，重新讀過再排', 'The order sent was not valid; reload and arrange again', '送った順番が正しくありません。読み直してから並べてください', '보낸 순서가 올바르지 않습니다. 다시 읽은 뒤 정렬하세요'],
    page_only: ['只有這台 AIB 的內建頁能改', 'Only this AIB\'s built-in page can change this', 'この AIB の内蔵ページでしか変更できません', '이 AIB의 내장 페이지에서만 바꿀 수 있습니다'],
    // 為什麼現在不接力(aibd acct_list.relay_unavailable 給代碼，字在這裡寫;不認得的代碼用 rlOther);沒開時人還能做什麼一起說(Andy 12-22)
    rlOff: ['目前沒有開「多帳號接力」，只能用主帳號;到上限會停下來，不會自動換。正在用別組的席，下次重開會回到主帳號。排順序和替席選帳號要打開後才能用;以前存的都留著。', 'Multi-account relay is off right now, so only the main account is used: a seat stops at the limit instead of switching, and a seat on another account goes back to the main one at its next restart. Arranging the order and choosing a seat’s account need the relay on; what you saved before is kept.', '今は「アカウントリレー」がオフなので、使えるのはメインアカウントだけです。上限になると止まり、自動では切り替わりません。ほかのアカウントを使っている席は、次の再起動でメインに戻ります。順番の変更と席のアカウント選択はオンにすると使えます。以前の保存は残っています。', '지금은 「계정 릴레이」가 꺼져 있어 기본 계정만 쓸 수 있습니다. 한도에 도달하면 멈추고 자동으로 바뀌지 않으며, 다른 계정을 쓰는 자리는 다음에 다시 열 때 기본 계정으로 돌아갑니다. 순서 정하기와 자리의 계정 고르기는 켜야 쓸 수 있고, 전에 저장한 것은 남아 있습니다.'],
    rlOther: ['目前沒有多帳號接力，只能用主帳號;到上限會停下來，不會自動換。正在用別組的席，下次重開會回到主帳號。', 'Multi-account relay is not available right now, so only the main account is used: a seat stops at the limit instead of switching, and a seat on another account goes back to the main one at its next restart.', '今は「アカウントリレー」を使えないため、使えるのはメインアカウントだけです。上限になると止まり、自動では切り替わりません。ほかのアカウントを使っている席は、次の再起動でメインに戻ります。', '지금은 「계정 릴레이」를 쓸 수 없어 기본 계정만 쓸 수 있습니다. 한도에 도달하면 멈추고 자동으로 바뀌지 않으며, 다른 계정을 쓰는 자리는 다음에 다시 열 때 기본 계정으로 돌아갑니다.'],
    rlGo: ['到「外掛」打開', 'Turn it on under Plugins', '「プラグイン」でオンにする', '「플러그인」에서 켜기'],
    // 付款 / 登入被那一家拒絕(aibd accounts[].trouble):不是用完，沒有恢復時間
    trPay: ['付款有問題', 'Payment problem', '支払いに問題があります', '결제 문제'], trLogin: ['登入失效', 'Login no longer valid', 'ログインが無効です', '로그인 무효'],
    trPayDo: ['請到那一家的帳單頁處理;{t} 會自動再試，要馬上再試就在一席的帳號順序裡再選它一次', 'Fix it on the provider’s billing page; it is tried again at {t}, or choose it again in a seat’s account order to try at once', 'その会社の請求ページで解決してください。{t} に自動で再試行します。すぐ試すには席のアカウント順でもう一度選んでください', '해당 회사의 결제 페이지에서 해결하세요. {t}에 자동으로 다시 시도하며, 바로 시도하려면 자리의 계정 순서에서 다시 고르세요'],
    trPayOff: ['請到那一家的帳單頁處理，好了就可以再用', 'Fix it on the provider’s billing page, then it can be used again', 'その会社の請求ページで解決すると、また使えるようになります', '해당 회사의 결제 페이지에서 해결하면 다시 쓸 수 있습니다'],
    trLoginOwn: ['請在那一家自己的程式裡重新登入', 'Sign in again in the provider’s own program', 'その会社のプログラムで再ログインしてください', '해당 회사의 프로그램에서 다시 로그인하세요'],
    trKeyDo: ['那一家不收這把 Key;請加一把新的，再刪掉這把', 'The provider does not accept this key; add a new one, then delete this one', 'この会社がこのキーを受け付けません。新しいキーを追加してから、これを削除してください', '해당 회사가 이 키를 받지 않습니다. 새 키를 추가한 뒤 이것을 삭제하세요'],
    trLoginDo: ['按「重綁」重新登入就會再用', 'Press “Re-link” to sign in again and it is used again', '「再連携」で再ログインすると、また使えるようになります', '「다시 연결」로 다시 로그인하면 다시 사용합니다'],
    // API Key 不會自動用的原因(aibd accounts[].not_auto)
    naCap: ['不會自動用;設了上限，或在一席上指定才用', 'Never used automatically; set a cap, or choose it for a seat', '自動では使いません。上限を設定するか、席で指定したときだけ使います', '자동으로 쓰지 않습니다. 한도를 정하거나 자리에서 지정할 때만 씁니다'],
    naCount: ['不會自動用:這一家的 Key 算不出花費，上限擋不住;在一席上指定才用', 'Never used automatically: this provider’s key does not report its cost, so a cap cannot stop it; choose it for a seat', '自動では使いません。この会社のキーは費用が分からず、上限で止められません。席で指定したときだけ使います', '자동으로 쓰지 않습니다. 이 회사의 키는 비용을 알 수 없어 한도로 막을 수 없습니다. 자리에서 지정할 때만 씁니다'],
    plugin_off: ['要先到「外掛」打開「多帳號接力」', 'Turn on the account relay plugin under Plugins first', '先に「プラグイン」で「アカウントリレー」をオンにしてください', '먼저 「플러그인」에서 「계정 릴레이」를 켜세요'],
    capT: ['額度上限', 'Budget cap', '上限額', '한도'], noCap: ['沒設上限', 'No cap', '上限なし', '한도 없음'], used: ['本月已用', 'Used this month', '今月の使用額', '이번 달 사용'],
    // 有上限的 Key 排在別組後面、前面的都用完就會自動用到它:先說會花錢、最多多少(aibd 的上限照月算)
    spendFirst: ['會先用這把，會花錢，這個月最多 {m}', 'This key is used first; it costs money, at most {m} this month', '最初にこのキーを使います。料金がかかり、今月は最大 {m} です', '이 키를 먼저 사용합니다. 비용이 들며 이번 달 최대 {m}입니다'],
    spend: ['前面的都用完會自動用到它，會花錢，這個月最多 {m}', 'Used automatically once the ones above it run out; it costs money, at most {m} this month', '上のアカウントを使い切ると自動で使います。料金がかかり、今月は最大 {m} です', '위 계정을 모두 쓰면 자동으로 사용합니다. 비용이 들며 이번 달 최대 {m}입니다'],
    cap: ['設額度', 'Set cap', '上限を設定', '한도 설정'], capUsd: ['上限 USD $', 'Cap USD $', '上限 USD $', '한도 USD $'], capEg: ['例:10', 'e.g. 10', '例:10', '예: 10'],
    capSave: ['存額度', 'Save cap', '上限を保存', '한도 저장'], capClr: ['不限', 'No limit', '上限なし', '제한 없음'], capRst: ['歸零已用', 'Reset spent', '使用額をリセット', '사용액 초기화'], cancel: ['取消', 'Cancel', 'キャンセル', '취소'],
    capBad: ['請輸入有效美元金額(0.01–100000)', 'Enter a valid USD amount (0.01–100000)', '有効な米ドル金額を入力してください(0.01–100000)', '올바른 달러 금액을 입력하세요(0.01–100000)'],
    capSet: ['已設 {n} 的額度上限 ${m}', 'Set the budget cap of {n} to ${m}', '{n} の上限額を ${m} にしました', '{n}의 한도를 ${m}(으)로 설정했습니다'],
    capOff: ['已取消 {n} 的額度上限', 'Removed the budget cap of {n}', '{n} の上限額を外しました', '{n}의 한도를 없앴습니다'],
    capZero: ['已歸零 {n} 的已用金額', 'Reset the spent amount of {n}', '{n} の使用額をリセットしました', '{n}의 사용액을 초기화했습니다'],
    capNo: ['沒有改動，額度沒存:{w}', 'Nothing was changed; the cap was not saved: {w}', '何も変更していません。上限額は保存していません:{w}', '아무것도 바뀌지 않았습니다. 한도를 저장하지 않았습니다: {w}'],
    // r43 花錢上限放寬要本人確認(Andy 12-17「照建議」;18992 形狀、afb95 四條):確認窗的帳號、改前 → 改後照 aibd 的 shown 逐列畫(aibd 沒有送 before / after,頁面不另外畫;aeb5c 12-19 L2);被拒一律「沒有改動」+ 原因
    capWhat: ['放寬 {n} 的花錢上限', 'Loosen the spending cap of {n}', '{n} の上限額をゆるめる', '{n}의 지출 한도 완화'],
    owner_declined: ['驗證窗按了拒絕', 'Deny was pressed in the check window', '確認ウィンドウで拒否されました', '확인 창에서 거부를 눌렀습니다'],
    owner_check_unavailable: ['這台現在叫不出驗證窗', 'This computer cannot show the check window right now', 'このパソコンでは今、確認ウィンドウを出せません', '이 컴퓨터에서는 지금 확인 창을 띄울 수 없습니다'],
    owner_check_expired: ['確認單過期了', 'The confirmation expired', '確認の期限が切れました', '확인 기한이 지났습니다'],
    ticket_mismatch: ['確認單和這次的改動對不上', 'The confirmation does not match this change', '確認内容がこの変更と一致しません', '확인 내용이 이번 변경과 맞지 않습니다'],
    // 18992 定案(12-17):名稱很長、金額又大(40 字 + $100000)驗證窗寫不下 ⇒ 403 window_text_too_long,整句拒不截字;名稱帶「」、| 這類窗自己用的符號也回同一個碼(aeb5c 12-19 L3)⇒ 兩個原因都寫
    window_text_too_long: ['名稱太長或有特殊符號，驗證窗寫不下;先改名稱再放寬', 'The name is too long or has special symbols, so the check window cannot show it; change the name first, then raise the cap', '名前が長すぎるか特殊な記号があり、確認ウィンドウに表示できません。先に名前を変えてから上限を上げてください', '이름이 너무 길거나 특수 기호가 있어 확인 창에 표시할 수 없습니다. 이름을 먼저 바꾼 뒤 한도를 올리세요'],
    owner_check_not_approved: ['驗證窗沒有確認', 'The check window was not confirmed', '確認ウィンドウで確認されませんでした', '확인 창에서 확인되지 않았습니다'],
    owner_check_pending: ['還沒有本人確認', 'Not yet confirmed by you', 'まだ本人確認されていません', '아직 본인 확인이 되지 않았습니다'],
    bad_acct_cap: ['送出的內容不對', 'What was sent is not valid', '送信内容が正しくありません', '보낸 내용이 올바르지 않습니다'],
    bad_acct_cap: ['金額不對(0.01–100000)', 'The amount is not valid (0.01–100000)', '金額が正しくありません(0.01–100000)', '금액이 올바르지 않습니다(0.01–100000)'],
    not_api_key: ['這組不是 API Key,不能設額度', 'This one is not an API key; it has no budget cap', 'これは API キーではないので上限額はありません', '이것은 API 키가 아니라 한도를 둘 수 없습니다'],
    // r46 每列「編輯」:名稱 + 重綁時用哪個瀏覽器
    edit: ['編輯', 'Edit', '編集', '편집'], edName: ['名稱', 'Name', '名前', '이름'], edSave: ['存', 'Save', '保存', '저장'],
    edBr: ['重綁用的瀏覽器', 'Browser for re-linking', '再連携に使うブラウザ', '다시 연결할 때 쓸 브라우저'],
    edBrPage: ['這個頁面的瀏覽器', 'The browser this page is in', 'このページのブラウザ', '이 페이지의 브라우저'],
    edDone: ['已改名為「{l}」', 'Renamed to “{l}”', '名前を「{l}」に変更しました', '이름을 「{l}」(으)로 바꿨습니다'],
    edBrDone: ['「{l}」重綁改用 {b}', '“{l}” now re-links in {b}', '「{l}」の再連携は {b} を使います', '「{l}」 다시 연결은 {b}을(를) 씁니다'],
    edSame: ['沒有變，沒有存', 'Nothing changed, nothing saved', '変更がないので保存していません', '바뀐 것이 없어 저장하지 않았습니다'],
    edNo: ['沒改名:{w}', 'Not renamed: {w}', '名前を変更していません:{w}', '이름을 바꾸지 않았습니다: {w}'],
    edBrNo: ['瀏覽器沒存:{w}', 'Browser not saved: {w}', 'ブラウザを保存していません:{w}', '브라우저를 저장하지 않았습니다: {w}'],
    edDfl: ['主帳號改名後，名稱不再跟著語系換', 'Once renamed, the main account’s name no longer follows the language', 'メインアカウントは名前を変えると、言語に合わせて変わらなくなります', '기본 계정은 이름을 바꾸면 언어에 따라 바뀌지 않습니다'],
    edLen: ['名稱要 1–40 字', 'The name must be 1–40 characters', '名前は 1〜40 文字にしてください', '이름은 1–40자여야 합니다'],
    bad_acct_label: ['名稱要 1–40 字，不能有看不見的字或控制字元', 'The name must be 1–40 characters, with no invisible or control characters', '名前は 1〜40 文字で、見えない文字や制御文字は使えません', '이름은 1–40자여야 하며 보이지 않는 문자나 제어 문자는 쓸 수 없습니다'],
    label_taken: ['這一家已經有同名的帳號', 'Another account of this provider already has this name', 'この会社の別のアカウントが同じ名前です', '이 회사의 다른 계정이 같은 이름을 쓰고 있습니다'],
    acct: ['找不到這組帳號，清單重新讀過了', 'This account was not found; the list was reloaded', 'このアカウントが見つかりません。一覧を読み直しました', '이 계정을 찾을 수 없습니다. 목록을 다시 읽었습니다'],
    bad_acct_browser: ['這個瀏覽器這台用不了', 'This browser cannot be used on this computer', 'このブラウザはこのパソコンで使えません', '이 브라우저는 이 컴퓨터에서 쓸 수 없습니다'],
    book_not_written: ['AIB 寫不進帳號簿', 'AIB could not write the account book', 'AIB がアカウント帳に書き込めませんでした', 'AIB가 계정 장부에 쓰지 못했습니다'],
  };
  // aibd 回的固定中文(account_relay.rs KEY_SPENT_LOCAL)→ 這一頁的語言;認不出的原樣顯示(9ad07 12-17)
  const SAID = { '本機累計，不是帳單': 'spentLocal' };
  const lgI = () => { const l = String((document.documentElement && document.documentElement.lang) || '').toLowerCase(); return l.startsWith('en') ? 1 : l.startsWith('ja') ? 2 : l.startsWith('ko') ? 3 : 0; };
  const w = (k, v) => { const e = W[k]; let s = e ? e[lgI()] || e[0] : k; if (v) s = s.replace(/\{(\w)\}/g, (m, x) => (x in v ? String(v[x]) : m)); return s; };
  const words = (k, v) => w(k, v); // row() 裡的 w 是每週用量
  const offWhy = () => (ST.d && ST.d.relay_unavailable) || '';
  const has = (t) => { const v = ST.ver && ST.ver(), c = v && v.capabilities; return !!(c && Array.isArray(c.acts) && c.acts.includes(t)); };
  const week = (a) => (Array.isArray(a.usage) ? a.usage : []).find((x) => x && (x.name === 'seven_day' || x.window === '7d') && typeof x.used_pct === 'number') || null;

  // 幾位在用(18992 d6db661e8a,9ad07):acct_list 有 seat_running {席: 帳號 id}(席實際開程式用的帳號)就照它數;舊 aibd 才讀 seats_using
  function usingN(pv, a, SR) {
    if (SR) return Object.values(SR).filter((v) => v === a.id || (a.first && v === pv + ':first')).length;
    return Number(a.seats_using) > 0 ? Number(a.seats_using) : 0;
  }
  const ACCT_MAIN = { 'zh-TW': '主帳號', en: 'Main account', ja: 'メインアカウント', ko: '기본 계정' };
  const shownLabel = (a) => { if (a.label_kind !== 'default') return a.label; const l = String((document.documentElement && document.documentElement.lang) || 'zh-TW'); return ACCT_MAIN[l] || ACCT_MAIN[l.split('-')[0]] || a.label; };
  /** 一列:{n 名稱, s 狀態字, c ok | bad | dim, p 每週剩幾 %(條的長度), note 小字} */
  function row(pv, a, k, nowS, SR) {
    // r42(18992 label_kind):列上的名字,aibd 預設名照這一頁的語言;刪除 / 重綁 / 停用的確認字(del / rl / dz)照原名
    const n = (NAME[pv] || pv) + ' ' + (shownLabel(a) || (a.first ? '原本的登入' : '帳號 ' + (k + 1)));
    const del = !a.first ? { pv, id: a.id, label: a.label || '帳號 ' + (k + 1), key: a.method === 'api_key' } : null;
    const rl = a.method !== 'api_key' && RL[pv] ? { pv, id: a.id, label: a.label || (a.first ? '原本的登入' : '帳號 ' + (k + 1)), browser: typeof a.browser === 'string' ? a.browser : '' } : null;
    const w = week(a), left = w ? Math.max(0, Math.min(100, Math.round(100 - w.used_pct))) : null;
    const notes = [];
    if (w && w.stale === true && Date.parse(w.observed_at || '') > 0) notes.push(md(Date.parse(w.observed_at)) + ' ' + hm(Date.parse(w.observed_at) / 1000) + ' 量的');
    // 緊急停用(18992 42e4ee1177):停用的 aibd 也報 state limit,先看 disabled_at
    const dz = { pv, id: a.id, label: a.label || (a.first ? '原本的登入' : '帳號 ' + (k + 1)), key: a.method === 'api_key', using: usingN(pv, a, SR), off: Number(a.disabled_at) > 0 };
    if (dz.off) return { n, s: '已停用 · ' + when(Number(a.disabled_at), nowS), c: 'bad', p: 0, note: notes.join(' · '), rl, del, dz };
    if (a.trouble) { // 不寫「用完了」:沒有恢復時間，要人處理
      const pay = a.trouble === 'payment', ra = Number(a.retry_at);
      notes.push(pay ? words(ST.d && ST.d.relay_unavailable ? 'trPayOff' : 'trPayDo', { t: ra > nowS ? when(ra, nowS) : '—' }) : words(a.method === 'api_key' ? 'trKeyDo' : rl ? 'trLoginDo' : 'trLoginOwn'));
      return { n, s: words(pay ? 'trPay' : 'trLogin'), c: 'bad', p: 0, note: notes.join(' · '), rl, del, dz };
    }
    if (a.state === 'relogin') return { n, s: '要重綁', c: 'bad', p: left || 0, note: notes.join(' · '), rl, del, dz };
    // 9ad07 12-15(Andy):limited_until 還沒到 = 到上限(含 18992 讀到 regain 到 2027-01-01 的),aibd 的 state 還寫 ok 也一樣
    if (a.state === 'limit' || left === 0 || Number(a.limited_until) > nowS) {
      const lu = Number(a.limited_until), r = lu > nowS ? lu : w && Number(w.resets_at) > nowS ? Number(w.resets_at) : 0;
      return { n, s: '用完了' + (r ? ' · ' + when(r, nowS) + ' 恢復' : ''), c: 'bad', p: 0, note: notes.join(' · '), rl, del, dz };
    }
    if (left === null) return { n, s: '沒量過', c: 'dim', p: 0, note: notes.join(' · '), rl, del, dz };
    return { n, s: '剩 ' + left + '%', c: left < 15 ? 'bad' : 'ok', p: left, note: notes.join(' · '), rl, del, dz };
  }
  /** acct_list → 照接力順序的一份清單(每家照自己的順序,家與家照 aibd 給的順序) */
  function rows(d, nowS) {
    const L = [], SR = d && d.seat_running && typeof d.seat_running === 'object' && !Array.isArray(d.seat_running) && Object.keys(d.seat_running).length ? d.seat_running : null;
    for (const P of (d && Array.isArray(d.providers) ? d.providers : [])) {
      if (!P || typeof P.provider !== 'string' || !Array.isArray(P.accounts)) continue;
      const all = P.accounts.filter((a) => a && typeof a.id === 'string'), ord = ST.ord[P.provider];
      const list = ord ? ord.map((id) => all.find((a) => a.id === id)).filter(Boolean) : all;
      // 排序 / 額度(r42):pv、id、這一家第幾組 / 共幾組;Key 才有 cap(cap_usd 沒有 = 未設上限;spent_usd 本機累計)
      list.forEach((a, j) => { const r = row(P.provider, a, all.indexOf(a), nowS, SR); r.a = a; r.mv = { pv: P.provider, id: a.id, i: j, n: list.length };
        r.cap = a.method === 'api_key' ? { cap: typeof a.cap_usd === 'number' && a.cap_usd > 0 ? a.cap_usd : null, spent: typeof a.spent_usd === 'number' && a.spent_usd > 0 ? a.spent_usd : 0, said: typeof a.spent_said === 'string' ? a.spent_said : '', code: 'spent_code' in a ? a.spent_code : undefined, na: typeof a.not_auto === 'string' ? a.not_auto : '' } : null;
        r.ed = { name: shownLabel(a) || '', br: typeof a.browser === 'string' ? a.browser : '', dfl: a.label_kind === 'default' }; // r46 編輯框的起點:列上看到的名字、aibd 記的瀏覽器
        L.push(r); });
    }
    return L;
  }

  const ST = { d: null, err: '', at: 0, busy: false, act: null, get: null, ver: null, msg: '', rows: [], lease: [], leaseOk: new Set(), ord: {}, capAt: '', capV: '', saving: false, edAt: '', edV: '', edV0: '', edB: '', edB0: '', edErr: '', busyEd: false, brs: null }; // lease = 停用後手上還有測試機的席(顯眼列著,按「知道了」才收)
  // 「+ 登入另一個帳號」:API Key 與 OAuth 都接 acct_add(本人驗證走 r40-owner.js)
  const lbAddTodo = '<button type="button" class="add" data-r40acadd>+ 登入另一個帳號</button>';
  const RLB = 'background:none;border:0;padding:0;color:var(--gold);font:inherit;cursor:pointer;text-decoration:underline';
  function body() {
    if (!ST.act) return null;
    if (ST.err === 'old') return null; // 舊 aibd:照 shell.js 原本那段(還沒接上)
    if (Date.now() - ST.at > 15000) load();
    if (!ST.d) return `<p class="demo">${ST.err ? '帳號清單讀不到(' + esc(ST.err) + ')' : '讀取中…'}</p>`;
    // 外掛沒開:每家照樣列這台原本的登入(aibd 也回這份),上面一句說要去「外掛」打開才會到上限自動換
    const why = offWhy(), off = why ? `<p class="demo bad" role="status" data-r40rloff="${esc(why)}">${esc(w(why === 'plugin_off' ? 'rlOff' : 'rlOther'))}</p>${why === 'plugin_off' ? `<button type="button" class="add" data-lbk="plug">${esc(w('rlGo'))}</button>` : ''}` : '';
    const R = rows(ST.d, Math.floor(Date.now() / 1000)), so = window.r40sort;
    ST.rows = R;
    const allOff = (ST.d.providers || []).filter((P) => P && P.all_disabled).map((P) => `<p class="demo bad">${esc(NAME[P.provider] || P.provider)} 的帳號都停用了;要開新席,先重新啟用一組</p>`).join('');
    const busy = LG.cur && !LG.cur.done;
    // 每組的動作在小字那一行,展開就看得到(Andy 12-15:緊急停用 / 刪除);停用不要指紋、重新啟用要(18992 42e4ee1177);主帳號沒有刪除
    const mvOk = (r) => has('acct_order') && r.mv && r.mv.n > 1 && !ST.saving;
    const capOk = (r) => has('acct_key_cap') && r.cap && !!window.r40owner; // r43:一律走本人確認那條路(收緊 aibd 直接 200,放寬 202 叫確認窗);沒有 r40owner 就不給鈕
    // r46 編輯:改名(acct_label)與重綁用的瀏覽器(acct_browser;能重綁的列、瀏覽器清單讀到了才出那一格);舊 aibd 兩個都沒有 ⇒ 不出鈕
    const edOk = (r) => !!r.ed && (has('acct_label') || brOk(r));
    const edBox = (r, k) => { if (ST.edAt !== r.mv.pv + ':' + r.mv.id || !edOk(r)) return ''; const dis = ST.busyEd ? ' disabled' : '';
      const nm = has('acct_label') ? `<label>${esc(w('edName'))}<input class="field nm" type="text" maxlength="80" autocomplete="off" spellcheck="false" data-r40edv="${k}" value="${esc(ST.edV)}"${dis}></label>${ST.edErr ? `<small class="edwhy" role="alert" data-r40edwhy>${esc(ST.edErr)}</small>` : ''}${r.ed.dfl ? `<small class="edhint" data-r40edhint>${esc(w('edDfl'))}</small>` : ''}` : (ST.edErr ? `<small class="edwhy" role="alert" data-r40edwhy>${esc(ST.edErr)}</small>` : '');
      const L = brOk(r) ? ST.brs.slice() : null; if (L && ST.edB && !L.some((x) => x.id === ST.edB)) L.push({ id: ST.edB, name: ST.edB }); // aibd 記的那個這台找不到了:照代號列著,不偷偷換掉
      const br = L ? `<label>${esc(w('edBr'))}<select class="pick" data-r40edb="${k}"${dis}><option value=""${ST.edB ? '' : ' selected'}>${esc(w('edBrPage'))}</option>${L.map((x) => `<option value="${esc(x.id)}"${x.id === ST.edB ? ' selected' : ''}>${esc(x.name)}</option>`).join('')}</select></label>` : '';
      return `<div class="capin" data-r40edbox>${nm}${br} <button type="button" class="s g" data-r40edok="${k}"${dis}>${esc(w('edSave'))}</button> <button type="button" class="s" data-r40edx${dis}>${esc(w('cancel'))}</button></div>`; };
    const acts = (r, k) => [mvOk(r) ? `<button type="button" data-r40mv="${k}:-1" data-st="${RLB}"${why || r.mv.i === 0 ? ' disabled' : ''}>${esc(w('up'))}</button>` : '', mvOk(r) ? `<button type="button" data-r40mv="${k}:1" data-st="${RLB}"${why || r.mv.i === r.mv.n - 1 ? ' disabled' : ''}>${esc(w('down'))}</button>` : '', capOk(r) ? `<button type="button" data-r40cap="${k}" data-st="${RLB}">${esc(w('cap'))}</button>` : '', edOk(r) ? `<button type="button" data-r40ed="${k}" data-st="${RLB}">${esc(w('edit'))}</button>` : '', r.rl ? `<button type="button" data-r40rl="${k}" data-st="${RLB}"${busy ? ' disabled' : ''}>重綁</button>` : '', (r.dz.off ? `<button type="button" data-r40en="${k}" data-st="${RLB}">重新啟用</button>` : `<button type="button" data-r40dis="${k}" data-st="${RLB};color:var(--red)">緊急停用</button>`), r.del ? `<button type="button" data-r40rm="${k}" data-st="${RLB};color:var(--red)">${esc(w('rm'))}</button>` : ''].filter(Boolean).join(' · ');
    // Key 的額度(照 ws.js arHtml miniHtml):有上限 =「額度上限 $已用 / $上限 (%)」;沒有 =「未設上限」(用過寫金額);後面接 aibd 的 spent_said(本機累計，不是帳單)
    // r42(18992 195e17085b spent_code):"local_count" ⇒ 這一頁的語言自己寫;null ⇒ 不寫;沒這欄(舊 aibd)或不認得的代碼 ⇒ 退回 SAID 認句子，再認不出照 spent_said 原字
    const naLine = (r) => (r.cap && r.cap.na ? `<small class="capl" data-r40na>${esc(w(r.cap.na === 'key_spend_not_counted' ? 'naCount' : 'naCap'))}</small>` : '');
    const capLine = (r) => { if (!r.cap) return ''; const c = r.cap, sw = c.code === 'local_count' ? w('spentLocal') : c.code === null ? '' : SAID[c.said] ? w(SAID[c.said]) : c.said, sd = sw ? ' · ' + esc(sw) : '';
      if (c.cap !== null) { const pct = Math.min(100, Math.round((c.spent / c.cap) * 100)); return `<small class="capl${pct >= 85 ? ' bad' : ''}" data-r40capl>${esc(w('capT'))} <b>$${c.spent.toFixed(2)} / $${c.cap.toFixed(2)} (${pct}%)</b>${sd}</small>`; }
      return `<small class="capl" data-r40capl>${esc(w('used'))} <b>$${c.spent.toFixed(2)} · ${esc(w('noCap'))}</b>${sd}</small>`; }; // 沒設上限:寫用了多少，不寫成「額度上限 $…」
    const spendLine = (r) => (r.cap && r.cap.cap !== null && !r.cap.na && !why && !r.dz.off && r.cap.spent < r.cap.cap ? `<small class="capl" data-r40spend>${esc(w(r.mv.i > 0 ? 'spend' : 'spendFirst', { m: '$' + r.cap.cap.toFixed(2) }))}</small>` : '');
    const capEd = (r, k) => (ST.capAt !== r.mv.pv + ':' + r.mv.id || !capOk(r) ? '' : `<div class="capin" data-r40capbox><label>${esc(w('capUsd'))}<input class="field" type="number" step="0.5" min="0.01" max="100000" inputmode="decimal" data-r40capv="${k}" placeholder="${esc(w('capEg'))}" value="${esc(ST.capV)}"></label> <button type="button" class="s g" data-r40capok="${k}"${ST.busyCap ? ' disabled' : ''}>${esc(w('capSave'))}</button>${r.cap.cap !== null ? ` <button type="button" class="s" data-r40capclr="${k}"${ST.busyCap ? ' disabled' : ''}>${esc(w('capClr'))}</button>` : ''}${r.cap.spent > 0 ? ` <button type="button" class="s" data-r40caprst="${k}"${ST.busyCap ? ' disabled' : ''}>${esc(w('capRst'))}</button>` : ''} <button type="button" class="s" data-r40capx>${esc(w('cancel'))}</button></div>`);
    // 品牌 = LOGO(Andy 12-22),名字只留帳號自己的;用量 = 格子。r40-sort.js 還沒載好就照舊寫字、畫一條
    const nm = (r) => (so ? so.logo(r.mv.pv) + ' ' + esc(r.n.startsWith((NAME[r.mv.pv] || r.mv.pv) + ' ') ? r.n.slice((NAME[r.mv.pv] || r.mv.pv).length + 1) : r.n) : esc(r.n));
    const bars = (r) => (so ? so.cells(r.mv.pv, r.a, Math.floor(Date.now() / 1000)) : `<div class="meter"><i data-st="width:${r.p}%"></i></div>`);
    const list = R.length ? R.map((r, k) => `<div class="it ord"${mvOk(r) && !why ? ` data-r40drag="${k}"` : ''}><span class="r40on">${mvOk(r) && !why && so ? so.grip('') : ''}<span class="order">${k + 1}</span></span><b>${nm(r)}</b><span class="st ${r.c}">${esc(r.s)}</span>${bars(r)}${capLine(r)}${spendLine(r)}${naLine(r)}<small>${r.note ? esc(r.note) + ' · ' : ''}${acts(r, k)}</small>${capEd(r, k)}${edBox(r, k)}</div>`).join('') : '<p class="demo">還沒有登入任何帳號</p>';
    // 改過順序的那幾家:存(要本人驗證)/ 還原;沒改就不出(照 ws.js arHtml 的 save)
    const saveBar = Object.keys(ST.ord).filter((pv) => has('acct_order') && !why).map((pv) => `<div class="acts" data-r40ordbar="${esc(pv)}"><button type="button" class="s g" data-r40ordsave="${esc(pv)}"${ST.saving ? ' disabled' : ''}>${so ? esc(w('save', { p: '\u0001' })).replace('\u0001', () => so.logo(pv, true)) : esc(w('save', { p: NAME[pv] || pv }))}</button><button type="button" class="s" data-r40ordundo="${esc(pv)}"${ST.saving ? ' disabled' : ''}>${esc(w('undo'))}</button></div>`).join('');
    const dragHint = !why && has('acct_order') && R.some((r) => r.mv && r.mv.n > 1) ? `<p class="demo" data-r40draghint>${esc(w('drag'))}</p>` : '';
    return `${off}<h4>先用哪個(到上限就換下一個)· 每週剩多少</h4>${allOff}${dragHint}${list}${saveBar}${ST.lease && ST.lease.length ? `<div class="demo bad" role="alert"><b>還有測試機被拿著</b>${ST.lease.map((l) => `<div>${esc(l)}</div>`).join('')}<button type="button" data-r40leaseok>知道了</button></div>` : ''}${ST.msg ? `<p class="demo${ST.bad ? ' bad' : ''}" role="status">${esc(ST.msg)}</p>` : ''}${lbAddTodo}`;
  }
  async function load() {
    if (ST.busy || !ST.act) return;
    ST.busy = true;
    try { const r = await ST.act({ type: 'acct_list' }); ST.d = { plugin_on: !!(r && r.plugin_on), relay_unavailable: r && typeof r.relay_unavailable === 'string' ? r.relay_unavailable : r && r.plugin_on ? '' : 'plugin_off', providers: r && Array.isArray(r.providers) ? r.providers : [], seat_running: r && r.seat_running && typeof r.seat_running === 'object' && !Array.isArray(r.seat_running) ? r.seat_running : null }; ST.err = ''; ordKeep(); }
    catch (e) { const c = (e && e.code) || ''; ST.err = /unknown|not_found|HTTP 404/.test(c) ? 'old' : c || '連不上'; }
    ST.busy = false; ST.at = Date.now();
    const ae = document.activeElement; if (!(ae && ae.matches && ae.matches('[data-r40capv],[data-r40edv],[data-r40edb]'))) repaint(); // 正在打額度 / 名稱、選瀏覽器就先不重畫(游標不跳)
    leaseFromBook();
  }
  // 重新整理後:acct_list 每個帳號的 lease_left ["seat_…"](18992 d6151f7da9;只記停用那一刻還拿著測試機的席，重新啟用就消失)
  // 再用 /api/v1/hosts 即時對一次，只列現在還對得上的;沒有這欄 / null / 對不到 = 不顯示。按過「知道了」的這一頁不再列
  async function leaseFromBook() {
    if (!ST.d || ST.lease.length || !ST.get) return;
    const want = [];
    for (const P of ST.d.providers) for (const a of (P && Array.isArray(P.accounts) ? P.accounts : [])) if (a && Array.isArray(a.lease_left)) for (const x of a.lease_left) if (typeof x === 'string' && x && !want.includes(x)) want.push(x);
    if (!want.length) return;
    const hosts = await ST.get('/api/v1/hosts').then((r) => (Array.isArray(r && r.hosts) ? r.hosts : []), () => []);
    const L = want.map((x) => { const h = hostsOn(hosts, x); return h.length ? leaseLine(x, h) : ''; }).filter((l) => l && !ST.leaseOk.has(l));
    if (L.length && !ST.lease.length) { ST.lease = L; repaint(); }
  }
  // 還沒存的順序:那一家的帳號多了 / 少了(別處加刪)就丟掉，照 aibd 的新順序(ws.js 遇 order_changed 也是丟掉重讀)
  function ordKeep() {
    for (const pv of Object.keys(ST.ord)) {
      const P = ST.d.providers.find((x) => x && x.provider === pv), ids = P && Array.isArray(P.accounts) ? P.accounts.filter((a) => a && typeof a.id === 'string').map((a) => a.id) : [];
      const o = ST.ord[pv];
      if (o.length !== ids.length || ids.some((id) => !o.includes(id)) || o.join('\n') === ids.join('\n')) delete ST.ord[pv];
    }
  }
  /* ---------- 順序(acct_order,本人驗證)與 Key 額度(acct_key_cap)---------- r42,照 ws.js arMove / arWrite / arKeyCap */
  function mvTo(k, to) { // k = 面板第幾列;to = 這一家裡的新位置(0 起);拖曳與往前 / 往後共用
    const r = ST.rows[k]; if (!r || !r.mv || ST.saving || offWhy() || !has('acct_order')) return; // 沒開多帳號接力:只用主帳號，順序不能改(aibd 也擋)
    const pv = r.mv.pv, ids = ST.rows.filter((x) => x.mv && x.mv.pv === pv).map((x) => x.mv.id), i = ids.indexOf(r.mv.id);
    if (i < 0 || to < 0 || to >= ids.length || to === i) return;
    ids.splice(to, 0, ids.splice(i, 1)[0]);
    const P = ST.d && ST.d.providers.find((x) => x && x.provider === pv), base = P ? P.accounts.filter((a) => a && typeof a.id === 'string').map((a) => a.id) : [];
    if (ids.join('\n') === base.join('\n')) delete ST.ord[pv]; else ST.ord[pv] = ids;
    ST.msg = ''; repaint();
  }
  async function ordSave(pv) {
    const ids = ST.ord[pv]; if (!ids || ST.saving || offWhy() || !window.r40owner || !has('acct_order')) return;
    const N = NAME[pv] || pv, lab = ids.map((id) => { const r = ST.rows.find((x) => x.mv && x.mv.pv === pv && x.mv.id === id); return r ? r.n.replace(N + ' ', '') : id; });
    ST.saving = true; ST.msg = ''; repaint();
    try { const x = await window.r40owner.act('acct_order', { provider: pv, ids: ids.slice() }, w('ordWhat', { p: N, x: lab.join(' → ') })); delete ST.ord[pv]; ST.msg = x && x.nothing ? w('ordSame') : w('ordDone', { p: N }); ST.bad = false; }
    catch (e) { const c = String((e && ((e.body && e.body.reason) || e.code)) || ''); if (c === 'order_changed') delete ST.ord[pv]; ST.msg = w('ordNo', { w: W[c] ? w(c) : window.r40owner.said(e) || lwhy(c) }); ST.bad = true; }
    ST.saving = false; ST.at = 0; load(); repaint();
  }
  async function capGo(k, v, rst) { // v:數字 = 設上限;null = 不限;undefined = 不動上限(只歸零)
    const r = ST.rows[k]; if (!r || !r.cap || ST.busyCap || !has('acct_key_cap')) return;
    const body = { id: r.mv.id }; if (v !== undefined) body.cap_usd = v; if (rst) body.reset_spent = true;
    const nm = r.n; ST.busyCap = true; ST.msg = ''; repaint();
    // r43:放寬不放 ST.act(不會叫確認窗)。aibd 自己判收緊 / 放寬:收緊或沒變 200;放寬 202 + ticket ⇒ r40owner 畫確認窗(照 aibd 的 shown 逐列),本人按完帶 ticket 重送
    try { const x = await window.r40owner.act('acct_key_cap', body, w('capWhat', { n: nm })); if (x && x.done === false) throw Object.assign(new Error('owner_check_pending'), { code: 'owner_check_pending' }); ST.capAt = ''; ST.capV = ''; ST.bad = false;
      ST.msg = rst ? w('capZero', { n: nm }) : x && typeof x.cap_usd === 'number' ? w('capSet', { n: nm, m: x.cap_usd.toFixed(2) }) : w('capOff', { n: nm }); }
    catch (e) { const c = String((e && ((e.body && e.body.reason) || e.code)) || ''), O = window.r40owner, say = O && O._SAY && O._SAY[c] && typeof O.tr === 'function' ? O.tr(O._SAY[c]) : ''; ST.msg = w('capNo', { w: W[c] ? w(c) : say || lwhy(c) }); ST.bad = true; } // 不退回別的確認方式
    ST.busyCap = false; ST.at = 0; load(); repaint();
  }
  /* ---------- 編輯(r46):名稱 acct_label、重綁用的瀏覽器 acct_browser;都不叫指紋,只收內建頁 ---------- */
  const brOk = (r) => has('acct_browser') && !!(r && r.rl) && Array.isArray(ST.brs);
  async function brLoad() { // 這台找得到的瀏覽器(relogin_browsers,唯讀);讀一次,讀不到 = 不出瀏覽器那一格
    if (ST.brs || ST.brBusy || !has('acct_browser') || !has('relogin_browsers')) return;
    ST.brBusy = true;
    try { const b = await ST.act({ type: 'relogin_browsers' }); if (b && Array.isArray(b.browsers)) ST.brs = b.browsers.filter((x) => x && typeof x.id === 'string' && typeof x.name === 'string'); } catch (_) { /* 讀不到:只給改名 */ }
    ST.brBusy = false;
  }
  function edOpen(k) {
    const r = ST.rows[k]; if (!r || !r.ed || ST.busyEd || !(has('acct_label') || has('acct_browser'))) return;
    ST.edAt = r.mv.pv + ':' + r.mv.id; ST.edV = ST.edV0 = r.ed.name; ST.edB = ST.edB0 = r.ed.br; ST.capAt = ''; ST.capV = ''; ST.msg = ''; ST.edErr = '';
    const at = ST.edAt, foc = () => { const i = document.querySelector('[data-r40edv]'); if (i && i.focus) i.focus(); };
    repaint(); foc();
    if (r.rl && !ST.brs) brLoad().then(() => { if (ST.edAt !== at || !ST.brs) return; const ae = document.activeElement, on = !!(ae && ae.matches && ae.matches('[data-r40edv]')); repaint(); if (on) foc(); });
  }
  function edShut() { ST.edAt = ''; ST.edV = ST.edV0 = ''; ST.edB = ST.edB0 = ''; ST.edErr = ''; }
  async function edGo(k) {
    const r = ST.rows[k]; if (!r || !r.ed || ST.busyEd || ST.edAt !== r.mv.pv + ':' + r.mv.id) return;
    const id = r.mv.id, name = String(ST.edV || '').trim(), nameCh = has('acct_label') && name !== String(ST.edV0 || '').trim(), brCh = brOk(r) && ST.edB !== ST.edB0;
    if (nameCh && !(Array.from(name).length >= 1 && Array.from(name).length <= 40)) { ST.edErr = w('edNo', { w: w('edLen') }); ST.msg = ''; repaint(); return; } // 沒存成的原因寫在框裡、名稱欄正下方(9ad07 12-18:寫在清單最底下看不到)
    if (!nameCh && !brCh) { edShut(); ST.msg = w('edSame'); ST.bad = false; repaint(); return; }
    const why = (e) => { const c = String((e && ((e.body && e.body.reason) || e.code)) || ''); return W[c] ? w(c) : lwhy(c); };
    const said = []; let bad = false, shown = name || r.ed.name || r.n; // 沒有名字的列(舊 aibd)照列上那一串
    ST.busyEd = true; ST.msg = ''; ST.edErr = ''; repaint();
    if (nameCh) {
      try { const x = await ST.act({ type: 'acct_label', id, label: name }); ST.edV0 = name; said.push(x && x.nothing === true ? w('edSame') : w('edDone', { l: name })); }
      catch (e) { bad = true; said.push(w('edNo', { w: why(e) })); }
    }
    if (brCh && !bad) { // 名稱沒存成就不接著送瀏覽器:框留著,改好再一起存
      const bn = ST.edB ? ((ST.brs || []).find((x) => x.id === ST.edB) || {}).name || ST.edB : w('edBrPage');
      try { await ST.act({ type: 'acct_browser', id, browser: ST.edB || null }); ST.edB0 = ST.edB; said.push(w('edBrDone', { l: shown, b: bn })); }
      catch (e) { bad = true; said.push(w('edBrNo', { w: why(e) })); }
    }
    if (!bad) edShut(); // 有一樣沒存成:框留著(打的字還在),原因寫在下面
    ST.busyEd = false; if (bad) { ST.edErr = said.join(w('semi')); ST.msg = ''; } else { ST.msg = said.join(w('semi')); ST.bad = false; } ST.at = 0; load(); repaint();
  }
  // 哪一格開著(9ad07 12-17 r41 修):不能只比 aria-label,r40-i18n 換語系會把它換成 en / ja / ko,比不到就不重畫
  //   左下那格 #lbp 看 shell.js 的 LBC;整頁 .lbfull 沒有記哪一格，就收中文原字或四語表(r40i18n._T)裡它的譯字
  const lbIs = (p, k = 'ai', zh = 'AI 登入') => { if (!p) return false; if (p.id === 'lbp' && typeof LBC !== 'undefined') return LBC === k; const l = p.getAttribute('aria-label'), T = window.r40i18n && window.r40i18n._T && window.r40i18n._T[zh]; return l === zh || (Array.isArray(T) && T.includes(l)); }; // eslint-disable-line no-undef
  const lbOpenEl = () => [...document.querySelectorAll('#lbp.up, .lbfull')].find((p) => lbIs(p)) || null;
  // 面板開著才重畫面板內容(shell.js 的 #lbp .pb;跟佈景那頁一樣的重畫法)
  function repaint() {
    const p = document.querySelector('#lbp.up');
    if (!p || !lbIs(p) || (window.r40sort && window.r40sort.dragging())) return; // 正在拖:放開後再重畫
    const b = p.querySelector('.pb'), h = body();
    if (b && h != null && b.innerHTML !== h) b.innerHTML = h;
  }
  /* ---------- 加帳號(API Key)----------
     窗畫在外框的 #over(.ov > .box,同 r40b 其他對話窗);金鑰讀出來就清掉輸入框,送出物件拿到結果(或出錯)就刪 key,不進 console、不存 */
  const KEY_RE = /^\S{20,300}$/;
  // 錯誤字四語(r42 第 3 項):[zh-TW, en, ja, ko],pk() 照 <html lang> 拿
  const pk = (a) => (Array.isArray(a) ? a[lgI()] || a[0] : a);
  const NAME_LEN = ['名稱要 1–40 字', 'The name must be 1–40 characters', '名前は 1〜40 文字にしてください', '이름은 1–40자여야 합니다'];
  const WHY = { acct_label: NAME_LEN, bad_acct_label: NAME_LEN, key_expired: ['Key 過期了,請再貼一次', 'The key has expired; paste it again', 'キーの期限が切れています。もう一度貼り付けてください', '키가 만료되었습니다. 다시 붙여넣으세요'], key_invalid: ['Key 不對', 'The key is not valid', 'キーが正しくありません', '키가 올바르지 않습니다'], duplicate: ['這把 Key 已經加過了', 'This key was already added', 'このキーはもう追加されています', '이 키는 이미 추가되었습니다'], plugin_off: W.plugin_off, page_only: ['只有本人的頁面能加帳號', 'Only your own page can add accounts', 'アカウントを追加できるのは本人のページだけです', '본인 페이지에서만 계정을 추가할 수 있습니다'] };
  const addable = () => (ST.d ? ST.d.providers.filter((P) => P && typeof P.provider === 'string' && P.supported !== false) : []);
  function addOpen() {
    const box = document.getElementById('over'); if (!box) return;
    const L = addable(), keyP = L.filter((P) => P.api_key !== false), oaP = L.filter((P) => RL[P.provider]);
    ADD.L = L;
    box.innerHTML = `<div class="ov"><div class="box" role="dialog" aria-modal="true" aria-labelledby="r40aat" data-r40acdlg data-st="max-width:520px"><h2 id="r40aat">登入另一個帳號</h2>`
      + `<p class="dim">加進「多帳號接力」:第 1 組到上限,新開的席改用下一組(已開的席不換)。請確認那一家的服務條款是否允許多帳號;AIB 不替你判斷。</p>`
      + `<p><label>哪一家 <select class="pick" data-r40acf="pv">${(oaP.length ? L.filter((P) => RL[P.provider] || P.api_key !== false) : keyP).map((P) => `<option value="${esc(P.provider)}">${esc(NAME[P.provider] || P.provider)}</option>`).join('')}</select></label></p>`
      + `<p><label><input type="radio" name="r40acm" value="oauth"${oaP.length ? ' checked' : ' disabled'}> OAuth 登入(開瀏覽器登入)</label></p>`
      + `<p><label><input type="radio" name="r40acm" value="api_key"${oaP.length ? '' : ' checked'}${keyP.length ? '' : ' disabled'}> API Key</label></p>`
      + `<p><label>名稱(只給你自己看)<input class="field" data-r40acf="label" maxlength="40" autocomplete="off" spellcheck="false" placeholder="例:公司帳號"></label></p>`
      + `<p data-r40ackey><label>API Key<input class="field" type="password" data-r40acf="key" autocomplete="off" spellcheck="false"></label></p>`
      + `<p class="dim" data-r40acchk role="status"></p>`
      + `<div class="acts"><button type="button" class="s" data-r40acx>取消</button><button type="button" class="s g" data-r40acgo${keyP.length || oaP.length ? '' : ' disabled'}>加入(要本人驗證)</button></div></div></div>`;
    const f = box.querySelector('[data-r40acf="label"]'); if (f) f.focus();
    addSync();
    if (!keyP.length && !oaP.length) box.querySelector('[data-r40acchk]').textContent = '這台的 AIB 現在沒有可以加帳號的那一家';
  }
  // 選 OAuth 收起 Key 那格;這一家不收 Key / 不能從頁面登入 ⇒ 那個選項灰掉,改選另一個
  const ADD = { L: [] };
  function addSync() {
    const d = document.querySelector('[data-r40acdlg]'); if (!d) return;
    const pv = String(d.querySelector('[data-r40acf="pv"]').value || ''), P = ADD.L.find((x) => x.provider === pv) || {};
    const ro = d.querySelector('input[name=r40acm][value=oauth]'), rk = d.querySelector('input[name=r40acm][value=api_key]');
    ro.disabled = !RL[pv]; rk.disabled = P.api_key === false;
    if (ro.checked && ro.disabled && !rk.disabled) rk.checked = true;
    if (rk.checked && rk.disabled && !ro.disabled) ro.checked = true;
    const k = d.querySelector('[data-r40ackey]'); k.hidden = !rk.checked;
    if (!rk.checked) d.querySelector('[data-r40acf="key"]').value = '';
  }
  function addClose() { const box = document.getElementById('over'); if (box && box.querySelector('[data-r40acdlg]')) box.innerHTML = ''; }
  async function addGo() {
    const box = document.getElementById('over'), d = box && box.querySelector('[data-r40acdlg]'); if (!d || ST.adding) return;
    const chk = d.querySelector('[data-r40acchk]'), kin = d.querySelector('[data-r40acf="key"]');
    const pv = String(d.querySelector('[data-r40acf="pv"]').value || ''), label = String(d.querySelector('[data-r40acf="label"]').value || '').replace(/\s+/g, ' ').trim();
    if (!label) { chk.textContent = '名稱要寫(只給你自己看,用來分哪一組)'; return; }
    if ((d.querySelector('input[name=r40acm]:checked') || {}).value === 'oauth') { kin.value = ''; addClose(); return login('acct_add', { provider: pv, label, method: 'oauth' }, { pv, label, add: true }); }
    let key = String(kin.value || '').trim(); kin.value = '';
    if (!KEY_RE.test(key)) { key = ''; chk.textContent = 'API Key 看起來不對(不能有空白,長度 20–300)'; return; }
    const body = { provider: pv, label, method: 'api_key', key }, last4 = key.slice(-4); key = '';
    ST.adding = true; const go = d.querySelector('[data-r40acgo]'); go.disabled = true; go.textContent = '等你驗證…'; chk.textContent = '';
    try {
      const r = await window.r40owner.act('acct_add', body, '加入 ' + (NAME[pv] || pv) + ' 的 API Key「' + label + '」');
      delete body.key; addClose();
      ST.bad = false; ST.msg = '已加入 ' + label + '(API Key …' + String((r && r.key_last4) || last4).slice(-4) + ')';
    } catch (e) {
      delete body.key;
      const c = (e && e.code) || '', w = window.r40owner.said(e) || pk(WHY[c]) || '沒加入:' + (c || '連不上');
      if (document.getElementById('over') && !document.querySelector('[data-r40acdlg]')) { addOpen(); } // 驗證窗收掉時把加帳號的窗畫回來
      const d2 = document.querySelector('[data-r40acdlg]');
      if (d2) { d2.querySelector('[data-r40acf="pv"]').value = pv; d2.querySelector('[data-r40acf="label"]').value = label; d2.querySelector('[data-r40acchk]').textContent = w + '(Key 沒留在頁面,要再貼一次)'; d2.querySelector('[data-r40acf="key"]').focus(); const g2 = d2.querySelector('[data-r40acgo]'); g2.disabled = false; g2.textContent = '加入(要本人驗證)'; }
    } finally { delete body.key; ST.adding = false; ST.at = 0; load(); }
  }
  /* ---------- OAuth 登入(加一組 / 重綁)----------
     照 ws.js relogin():本人驗證 → aibd 起那一家自己的登入程式、回登入頁網址(只回這一次,不存)→ 開登入頁
     → paste(Claude / Antigravity):登入頁授權後給一組碼,貼回來送 provider_relogin_code;device(其他家):這裡顯示碼,到登入頁輸入
     → 每 3 秒 provider_relogin_state,ok / failed / 10 分鐘到。登入窗畫在 #over(.ov > .box);「收起」只收窗,這一輪照跑、結果寫在面板。
     沒有取消登入的 act:這一輪 10 分鐘內沒登完 aibd 自己結束。網址、碼都不進 console、不存。 */
  const LWHY = {
    provider: ['這一家還不能從頁面登入', 'This provider cannot sign in from the page yet', 'この会社はまだページからログインできません', '이 제공자는 아직 페이지에서 로그인할 수 없습니다'],
    login_in_parent: ['預覽版不開瀏覽器登入,請到正式版 AIB 的 AI 登入加或重綁', 'The preview does not open browser sign-in; add or re-link in AI sign-in on the main AIB', 'プレビュー版はブラウザでのログインを開きません。正式版 AIB の AI ログインで追加か再連携してください', '미리보기는 브라우저 로그인을 열지 않습니다. 정식 AIB의 AI 로그인에서 추가하거나 다시 연결하세요'],
    login_not_tried_here: ['這一版 AIB 在 Windows 先只支援 Claude,這一家要等下一版', 'On Windows this AIB supports only Claude for now; this provider comes in a later version', 'この版の AIB は Windows ではまず Claude だけに対応しています。この会社は次の版で対応します', '이 버전의 AIB는 Windows에서 우선 Claude만 지원합니다. 이 제공자는 다음 버전에서 지원합니다'],
    login_running: ['已經有一輪登入在跑', 'A sign-in is already running', 'ログインがすでに実行中です', '로그인이 이미 진행 중입니다'],
    login_cooling: ['剛登入過,30 秒後再按', 'Just signed in; press again in 30 seconds', 'ログインしたばかりです。30 秒後にもう一度押してください', '방금 로그인했습니다. 30초 후에 다시 누르세요'],
    provider_not_listed: ['這台的開席清單沒有這一家', 'The seat list on this machine does not include this provider', 'この端末の席の一覧にこの会社はありません', '이 기기의 자리 목록에 이 제공자가 없습니다'],
    no_account: ['這一組帳號找不到了', 'This account can no longer be found', 'このアカウントが見つかりません', '이 계정을 찾을 수 없습니다'],
    login_not_started: ['登入程式開不起來', 'The sign-in program did not start', 'ログインプログラムを起動できません', '로그인 프로그램을 시작할 수 없습니다'],
    url_host_refused: ['登入程式給的網址不是官方登入頁,沒有轉給你', 'The sign-in program gave a link that is not the official sign-in page, so it was not passed on', 'ログインプログラムが示した URL は公式のログインページではないため、お渡ししていません', '로그인 프로그램이 준 주소가 공식 로그인 페이지가 아니어서 전달하지 않았습니다'],
    no_url: ['登入程式沒給登入網址', 'The sign-in program gave no sign-in link', 'ログインプログラムがログイン URL を出しませんでした', '로그인 프로그램이 로그인 주소를 주지 않았습니다'],
    timeout: ['10 分鐘內沒登入完,這一輪結束了', 'Sign-in did not finish within 10 minutes; this round has ended', '10 分以内にログインが終わらなかったため、この回は終了しました', '10분 안에 로그인이 끝나지 않아 이번 회차가 종료되었습니다'],
    exit_not_0: ['登入沒成功(登入程式回報失敗)', 'Sign-in failed (the sign-in program reported an error)', 'ログインできませんでした(ログインプログラムが失敗を報告)', '로그인에 실패했습니다(로그인 프로그램이 실패를 보고함)'],
    not_logged_in: ['登入程式結束了,但還是沒有登入', 'The sign-in program ended, but you are still not signed in', 'ログインプログラムは終了しましたが、ログインしていません', '로그인 프로그램이 끝났지만 아직 로그인되지 않았습니다'],
    code: ['碼要 8–512 個字、不能有空白,只能送一次', 'The code must be 8–512 characters with no spaces, and can be sent once', 'コードは 8〜512 文字で空白なし、送れるのは 1 回だけです', '코드는 공백 없이 8–512자여야 하며 한 번만 보낼 수 있습니다'],
    login_id: ['這一輪登入找不到了', 'This sign-in round can no longer be found', 'このログインの回が見つかりません', '이번 로그인 회차를 찾을 수 없습니다'],
    too_many: ['這一家已經加滿了', 'This provider is already full', 'この会社はもう上限まで追加されています', '이 제공자는 이미 가득 찼습니다'],
    label_taken: ['這個名稱已經用過了', 'This name is already used', 'この名前はもう使われています', '이 이름은 이미 사용 중입니다'],
    not_supported: ['這一家不能這樣加', 'This provider cannot be added this way', 'この会社はこの方法では追加できません', '이 제공자는 이 방법으로 추가할 수 없습니다'],
  };
  const lwhy = (c) => pk(LWHY[c]) || pk(WHY[c]) || (c ? '(' + c + ')' : w('offline'));
  const okUrl = (u) => (typeof u === 'string' && /^https:\/\/[a-z0-9.-]+\//i.test(u) ? u : '');
  const CODE_OK = /^\S{8,512}$/;
  const LG = { cur: null };
  function lgDone(msg, bad) { const L = LG.cur; if (L) L.done = true; lgClose(); ST.msg = msg; ST.bad = !!bad; ST.at = 0; load(); repaint(); }
  function lgClose() { const box = document.getElementById('over'); if (box && box.querySelector('[data-r40lg]')) box.innerHTML = ''; }
  function lgDraw() {
    const L = LG.cur, box = document.getElementById('over'); if (!L || L.done || L.hidden || !box) return;
    const auto = L.mode === 'device' && L.dcode && L.url.includes(L.dcode);
    const steps = L.mode === 'device' ? (auto ? ['打開登入頁,按授權(碼已經帶在網址裡)', '授權完這裡會自己更新'] : ['打開登入頁', '在登入頁的輸入框輸入這組碼', '按授權,完成後這裡會自己更新']) : ['打開登入頁,登入後按授權', '登入頁會給一組碼,貼到下面送出', '完成後這裡會自己更新'];
    const code = L.mode === 'device' ? (auto || !L.dcode ? '' : `<p data-st="margin:8px 0">登入碼:<span class="sc">${esc(L.dcode)}</span> <button type="button" class="s" data-r40lgcp>${L.copied ? '再複製一次' : '複製碼'}</button></p>`)
      : L.sent ? '<p class="dim">碼已送出,等登入完成…</p>' : `<p><label>登入頁給的碼<input class="field" data-r40lgcode autocomplete="off" spellcheck="false"></label></p><p><button type="button" class="s g" data-r40lgsend${L.busy ? ' disabled' : ''}>送出碼</button></p>`;
    box.innerHTML = `<div class="ov"><div class="box" role="dialog" aria-modal="true" aria-labelledby="r40lgt" data-r40lg data-st="max-width:520px"><h2 id="r40lgt">登入 ${esc(L.N)} 帳號「${esc(L.label)}」</h2>`
      + `<ol>${steps.map((t) => `<li>${esc(t)}</li>`).join('')}</ol>`
      + `<p><a class="s g" data-st="text-decoration:none;display:inline-flex;align-items:center" href="${esc(L.url)}" target="_blank" rel="noopener noreferrer">打開 ${esc(L.N)} 登入頁</a></p>${code}`
      + `<p class="${L.bad ? 'bad' : 'dim'}" data-r40lgst role="status">${esc(L.msg || '')}</p>`
      + `<div class="acts"><button type="button" class="s" data-r40lgx>收起(這一輪照跑,結果寫在 AI 登入)</button></div></div></div>`;
    const i = box.querySelector('[data-r40lgcode]'); if (i) i.focus();
  }
  async function login(type, body, o) {
    if ((LG.cur && !LG.cur.done) || !window.r40owner) return;
    const N = NAME[o.pv] || o.pv, L = LG.cur = { pv: o.pv, N, label: o.label, msg: '', bad: false };
    repaint();
    let r;
    try { r = await window.r40owner.act(type, body, (o.add ? '加入 ' : '重綁 ') + N + ' 帳號「' + o.label + '」(OAuth)'); }
    catch (e) {
      const b = (e && e.body) || {};
      if (o.add && b.done) return lgDone('帳號「' + o.label + '」已加入;瀏覽器登入沒開始:' + lwhy(b.login_reason), true);
      const w = window.r40owner.said(e) || lwhy(e && e.code);
      if (o.add) { L.done = true; addOpen(); const d = document.querySelector('[data-r40acdlg]'); if (d) { d.querySelector('[data-r40acf="pv"]').value = o.pv; d.querySelector('[data-r40acf="label"]').value = o.label; addSync(); d.querySelector('[data-r40acchk]').textContent = '沒加入:' + w; } repaint(); return; }
      return lgDone('沒重綁 ' + N + '「' + o.label + '」:' + w, true);
    }
    const url = okUrl(r && r.url);
    if (!url || !r.login_id) return lgDone((o.add ? '帳號「' + o.label + '」已加入;' : '') + '瀏覽器登入沒開始:' + lwhy((r && r.login_reason) || 'no_url'), true);
    Object.assign(L, { id: String(r.login_id), url, mode: r.mode === 'device' ? 'device' : 'paste', dcode: r.device_code ? String(r.device_code) : '' });
    lgDraw();
    let opened = false;
    if (o.browser) opened = !!(await ST.act({ type: 'provider_relogin_open', login_id: L.id, url, browser: o.browser }).catch(() => null));
    if (!opened) { try { window.open(url, '_blank', 'noopener,noreferrer'); } catch (_) { /* 擋了就按登入窗裡的連結 */ } }
    const until = Date.now() + 610000;
    for (;;) {
      await new Promise((ok) => setTimeout(ok, 3000));
      if (LG.cur !== L || L.done) return;
      const q = await ST.act({ type: 'provider_relogin_state', login_id: L.id }).catch(() => null), st = q && String(q.state || '');
      if (st === 'ok') return lgDone('已登入 ' + N + ' 帳號「' + o.label + '」');
      if (st === 'failed' || Date.now() > until) return lgDone((o.add ? '帳號「' + o.label + '」已加入,但' : '') + '沒登入成功:' + lwhy(q ? String(q.reason || 'exit_not_0') : 'timeout'), true);
    }
  }
  async function lgSend() {
    const L = LG.cur, box = document.getElementById('over'), i = box && box.querySelector('[data-r40lgcode]');
    if (!L || L.busy || !i) return;
    let c = String(i.value || '').trim(); i.value = '';
    if (!CODE_OK.test(c)) { c = ''; L.msg = lwhy('code'); L.bad = true; return lgDraw(); }
    L.busy = true; L.msg = ''; lgDraw();
    try { await ST.act({ type: 'provider_relogin_code', login_id: L.id, code: c }); L.sent = true; L.bad = false; }
    catch (e) { L.msg = lwhy(e && e.code); L.bad = true; }
    c = ''; L.busy = false; lgDraw();
  }
  /* ---------- 刪除一組(acct_remove,本人驗證)----------
     先出 r40b 的確認窗(.ov > .sys),按「刪除」才送;字照 ws.js 帳號接力的刪除確認 */
  let rmAt = null;
  function rmAsk(r) {
    const box = document.getElementById('over'); if (!box || !r || !r.del || !window.r40owner) return;
    rmAt = r.del;
    box.innerHTML = `<div class="ov"><div class="sys" role="dialog" aria-modal="true" aria-labelledby="r40rmt" data-r40rmdlg><h2 id="r40rmt">${esc(w('rmT', { n: r.n }))}</h2>`
      + `<p>${esc(w(r.del.key ? 'rmQk' : 'rmQ', { l: r.del.label }))}</p>`
      + `<div class="acts"><button class="s" type="button" data-r40rmno>${esc(w('cancel'))}</button><button class="s red" type="button" data-r40rmok>${esc(w('rmOk'))}</button></div></div></div>`;
    box.querySelector('[data-r40rmno]').focus();
  }
  function rmShut() { const box = document.getElementById('over'); if (box && box.querySelector('[data-r40rmdlg]')) box.innerHTML = ''; }
  async function rmGo() {
    const d = rmAt; if (!d) return;
    rmAt = null; rmShut();
    const N = NAME[d.pv] || d.pv;
    try { await window.r40owner.act('acct_remove', { provider: d.pv, id: d.id }, '刪除 ' + N + ' 帳號「' + d.label + '」'); ST.msg = w('rmDone', { p: N, l: d.label }); ST.bad = false; }
    catch (e) { ST.msg = w('rmNo', { l: d.label, w: window.r40owner.said(e) || lwhy(e && e.code) }); ST.bad = true; }
    ST.at = 0; load(); repaint();
  }
  document.addEventListener('click', (e) => {
    const g = e.target.closest && e.target.closest('[data-r40rm],[data-r40rmno],[data-r40rmok]');
    if (!g) return;
    e.preventDefault(); e.stopImmediatePropagation();
    if (g.hasAttribute('data-r40rm')) rmAsk(ST.rows[+g.dataset.r40rm]);
    else if (g.hasAttribute('data-r40rmno')) { rmAt = null; rmShut(); }
    else rmGo();
  }, true);
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && document.querySelector('[data-r40rmdlg]')) { e.preventDefault(); e.stopImmediatePropagation(); rmAt = null; rmShut(); } }, true);
  /* ---------- 緊急停用 / 重新啟用(18992 42e4ee1177;確認窗 afb95 定案、18992 1493ca73d9 / ec66855e07)----------
     停用:先送 dry(不動任何東西)拿 said / 在用它的席 / 能不能接續 → 確認窗:said 逐行照印(不自己加字,afb95 N2)、逐席列忙什麼、
     「一併停下正在用它的席」預設勾、「停完直接換下一個帳號接續」預設不勾(只在 rejoin_can 且停席勾著時能勾);勾選一變就重送 dry(said 會不同)
     確定送 {provider, id, stop_seats, rejoin};回來的 seats[]:沒接續的寫 aibd 的 said(沒有就「帳號停用,等換帳號」),手上有測試機的顯眼列出哪一席、哪台
     舊 aibd 不認 dry ⇒ 只寫「新開的席、接力都不再用它」,照舊送 {provider, id}
     重新啟用:acct_enable 兩段式(202 + ticket → 本人驗證 → 帶 ticket),走 r40owner */
  const BUSY = (k) => (W['bz_' + k] ? w('bz_' + k) : ''); // 四語在 W 的 bz_*
  const sc = (s) => '@' + String(s || '').replace(/^seat_/, '').slice(0, 5);
  let dzAt = null;
  function dzDraw() {
    const box = document.getElementById('over'), z = dzAt; if (!box || !z) return;
    const D = z.dry, seats = D && Array.isArray(D.seats) ? D.seats : [], said = D && Array.isArray(D.said) ? D.said : [];
    const canRe = !!(D && D.rejoin_can) && z.stop;
    if (!canRe) z.rejoin = false;
    const mid = z.loading ? `<p>${esc(w('loading'))}</p>` : z.err ? `<p class="bad">${esc(z.err)}</p>` : !D ? `<p>${esc(w('dzNoUse', { l: z.label }))}</p>`
      : said.map((l) => `<p>${esc(l)}</p>`).join('')
        + (seats.length ? `<ul>${seats.map((x) => { const b = (Array.isArray(x.busy) ? x.busy : []).map((k) => BUSY(k)).filter(Boolean); return `<li>${esc(sc(x.seat))}${x.in_turn ? esc(w('inTurn')) : ''}${b.length ? ' · ' + esc(b.join(w('sep'))) : ''}</li>`; }).join('')}</ul>` : '')
        + `<label class="ck"><input type="checkbox" data-r40dzstop${z.stop ? ' checked' : ''}> ${esc(w('dzStop'))}</label>`
        + `<label class="ck"><input type="checkbox" data-r40dzre${z.rejoin ? ' checked' : ''}${canRe ? '' : ' disabled'}> ${esc(w(ST.d && ST.d.relay_unavailable ? 'dzReOff' : 'dzRe'))}</label>`;
    box.innerHTML = `<div class="ov"><div class="sys" role="dialog" aria-modal="true" aria-labelledby="r40dzt" data-r40dzdlg><h2 id="r40dzt">${esc(w('dzT', { n: z.n }))}</h2>${mid}`
      + `<p><small>${esc(w('dzLater'))}</small></p>`
      + `<div class="acts"><button class="s" type="button" data-r40dzno>${esc(w('cancel'))}</button><button class="s red" type="button" data-r40dzok${z.loading || z.err ? ' disabled' : ''}>${esc(w('dzOk'))}</button></div></div></div>`;
  }
  async function dzDry() {
    const z = dzAt; if (!z) return;
    z.loading = true; z.err = ''; dzDraw();
    try { const r = await window.r40owner.act('acct_disable', { provider: z.pv, id: z.id, dry: true, stop_seats: z.stop }, '停用前先看會影響誰'); if (dzAt !== z) return; z.dry = r && typeof r === 'object' && Array.isArray(r.said) ? r : null; }
    catch (e) { if (dzAt !== z) return; const c = String((e && (e.code || (e.body && e.body.reason))) || ''); if (/bad_acct_disable|unknown/.test(c)) z.dry = null; else z.err = w('dzDryErr', { w: dzWhy(e) }); } // 舊 aibd 不認 dry
    z.loading = false; dzDraw();
  }
  function dzAsk(r) {
    const box = document.getElementById('over'); if (!box || !r || !r.dz || r.dz.off || !window.r40owner) return;
    dzAt = Object.assign({}, r.dz, { n: r.n, stop: true, rejoin: false, dry: undefined, loading: true, err: '' });
    dzDraw(); dzDry(); const b = box.querySelector('[data-r40dzno]'); if (b) b.focus();
  }
  function dzShut() { const box = document.getElementById('over'); if (box && box.querySelector('[data-r40dzdlg]')) box.innerHTML = ''; }
  const dzWhy = (e) => window.r40owner.said(e) || (e && /unknown_act|HTTP 404/.test(String(e.code || '')) ? w('noFeat') : lwhy(e && e.code));
  // 停完的每一席:接續了 / 沒接續(aibd 的 said)/ 有勾接續但手上有測試機 / 手上有測試機(哪一台,讀 /api/v1/hosts 的 seat:去掉 seat_ 後兩邊互比開頭,18992 12-16)
  async function dzAfter(seats) {
    const left = seats.filter((x) => x && x.lease_left), hosts = left.length && ST.get ? await ST.get('/api/v1/hosts').then((r) => (Array.isArray(r && r.hosts) ? r.hosts : []), () => []) : [];
    const lines = seats.map((x) => { const t = x.rejoined ? w('rejoined') : x.rejoin_failed === 'lease_held' ? w('rjLease') : x.rejoin_failed === 'restart_refused' ? w('rjNoStart') : x.rejoin_failed === 'stopped_for_disabled_account' ? w('rjWait') : String(x.said || '') || (x.stopped ? w('rjWait') : '');
      return sc(x.seat) + (t ? ':' + t : ''); });
    ST.lease = left.map((x) => leaseLine(x.seat, hostsOn(hosts, x.seat)));
    return lines;
  }
  const bare = (v) => String(v || '').replace(/^seat_/, '');
  const hostsOn = (hosts, s) => { const k = bare(s); return hosts.filter((h) => { const o = h && bare(h.seat); return o && k && (o.startsWith(k) || k.startsWith(o)); }).map((h) => String(h.name || h.id || '')).filter(Boolean); };
  const leaseLine = (seat, h) => w('leaseL', { s: sc(seat), h: h.length ? '「' + h.join('」「') + '」' : '' });
  async function dzGo() {
    const z = dzAt; if (!z || z.loading || z.err) return;
    dzAt = null; dzShut();
    const N = NAME[z.pv] || z.pv;
    try {
      const body = z.dry ? { provider: z.pv, id: z.id, stop_seats: z.stop, rejoin: !!(z.rejoin && z.stop && z.dry.rejoin_can) } : { provider: z.pv, id: z.id };
      const r = await window.r40owner.act('acct_disable', body, '停用 ' + N + ' 帳號「' + z.label + '」');
      const seats = r && Array.isArray(r.seats) ? r.seats : [], on = r && Array.isArray(r.seats_on) ? r.seats_on : [];
      const L = seats.length ? await dzAfter(seats) : [];
      ST.msg = r && r.nothing ? w('dzSame', { p: N, l: z.label }) : w('dzDone', { p: N, l: z.label }) + (L.length ? w('semi') + L.join(w('semi')) : on.length ? w('semi') + w('dzOn', { n: on.length, s: on.map(sc).join(w('sep')) }) : '');
      ST.bad = false;
    } catch (e) { ST.msg = w('dzNo', { l: z.label, w: dzWhy(e) }); ST.bad = true; }
    ST.at = 0; load(); repaint();
  }
  async function enGo(r) {
    const z = r && r.dz; if (!z || !z.off || !window.r40owner) return;
    const N = NAME[z.pv] || z.pv;
    try {
      const x = await window.r40owner.act('acct_enable', { provider: z.pv, id: z.id }, '重新啟用 ' + N + ' 帳號「' + z.label + '」');
      ST.msg = x && x.nothing ? w('enSame', { p: N, l: z.label }) : w('enDone', { p: N, l: z.label }); ST.bad = false;
    } catch (e) { ST.msg = w('enNo', { l: z.label, w: dzWhy(e) }); ST.bad = true; }
    ST.at = 0; load(); repaint();
  }
  document.addEventListener('click', (e) => {
    const g = e.target.closest && e.target.closest('[data-r40dis],[data-r40dzno],[data-r40dzok],[data-r40en],[data-r40leaseok]');
    if (!g) return;
    e.preventDefault(); e.stopImmediatePropagation();
    if (g.hasAttribute('data-r40dis')) dzAsk(ST.rows[+g.dataset.r40dis]);
    else if (g.hasAttribute('data-r40leaseok')) { for (const l of ST.lease) ST.leaseOk.add(l); ST.lease = []; repaint(); }
    else if (g.hasAttribute('data-r40en')) enGo(ST.rows[+g.dataset.r40en]);
    else if (g.hasAttribute('data-r40dzno')) { dzAt = null; dzShut(); }
    else dzGo();
  }, true);
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && document.querySelector('[data-r40dzdlg]')) { e.preventDefault(); e.stopImmediatePropagation(); dzAt = null; dzShut(); } }, true);
  document.addEventListener('change', (e) => { if (e.target && e.target.closest && e.target.closest('[data-r40acdlg]')) addSync(); }, true);
  document.addEventListener('change', (e) => { const t = e.target, z = dzAt; if (!z || !t || !t.closest || !t.closest('[data-r40dzdlg]')) return; if (t.hasAttribute('data-r40dzstop')) { z.stop = t.checked; if (!z.stop) z.rejoin = false; dzDry(); } else if (t.hasAttribute('data-r40dzre')) { z.rejoin = t.checked; dzDraw(); } }, true);
  document.addEventListener('click', (e) => {
    const g = e.target.closest && e.target.closest('[data-r40rl],[data-r40lgx],[data-r40lgsend],[data-r40lgcp]');
    if (!g) return;
    e.preventDefault(); e.stopImmediatePropagation();
    if (g.hasAttribute('data-r40rl')) { const r = ST.rows[+g.dataset.r40rl]; if (r && r.rl && !(LG.cur && !LG.cur.done)) login('provider_relogin', { provider: r.rl.pv, account_id: r.rl.id }, r.rl); }
    else if (g.hasAttribute('data-r40lgx')) { if (LG.cur) LG.cur.hidden = true; lgClose(); ST.msg = '登入那一輪還在跑,登入完這裡會更新'; ST.bad = false; repaint(); }
    else if (g.hasAttribute('data-r40lgsend')) lgSend();
    else { const L = LG.cur; if (L && L.dcode && navigator.clipboard) navigator.clipboard.writeText(L.dcode).then(() => { L.copied = true; lgDraw(); }, () => {}); }
  }, true);
  document.addEventListener('keydown', (e) => { if (e.key === 'Enter' && e.target && e.target.matches && e.target.matches('[data-r40lgcode]')) { e.preventDefault(); lgSend(); } }, true);
  document.addEventListener('click', (e) => {
    const t = e.target.closest && e.target.closest('[data-r40acadd],[data-r40acx],[data-r40acgo]');
    if (!t) return;
    e.preventDefault(); e.stopImmediatePropagation();
    if (t.hasAttribute('data-r40acadd')) { if (window.r40owner) addOpen(); }
    else if (t.hasAttribute('data-r40acx')) { if (!ST.adding) addClose(); }
    else addGo();
  }, true);

  document.addEventListener('click', (e) => {
    const g = e.target.closest && e.target.closest('[data-r40mv],[data-r40ordsave],[data-r40ordundo],[data-r40cap],[data-r40capok],[data-r40capclr],[data-r40caprst],[data-r40capx],[data-r40ed],[data-r40edok],[data-r40edx]');
    if (!g) return;
    e.preventDefault(); e.stopImmediatePropagation();
    if (g.disabled) return;
    if (g.hasAttribute('data-r40mv')) { const m = /^(\d+):(-?1)$/.exec(g.dataset.r40mv), r = m && ST.rows[+m[1]]; if (r && r.mv) mvTo(+m[1], r.mv.i + Number(m[2])); }
    else if (g.hasAttribute('data-r40ordsave')) ordSave(g.dataset.r40ordsave);
    else if (g.hasAttribute('data-r40ordundo')) { if (!ST.saving) { delete ST.ord[g.dataset.r40ordundo]; repaint(); } }
    else if (g.hasAttribute('data-r40ed')) edOpen(+g.dataset.r40ed);
    else if (g.hasAttribute('data-r40edok')) edGo(+g.dataset.r40edok);
    else if (g.hasAttribute('data-r40edx')) { if (!ST.busyEd) { edShut(); repaint(); } }
    else if (g.hasAttribute('data-r40cap')) { const r = ST.rows[+g.dataset.r40cap]; if (r && r.cap && !ST.busyCap) { edShut(); ST.capAt = r.mv.pv + ':' + r.mv.id; ST.capV = r.cap.cap !== null ? String(r.cap.cap) : ''; repaint(); const i = document.querySelector('[data-r40capv]'); if (i) i.focus(); } }
    else if (g.hasAttribute('data-r40capx')) { if (!ST.busyCap) { ST.capAt = ''; ST.capV = ''; repaint(); } }
    else if (g.hasAttribute('data-r40capclr')) capGo(+g.dataset.r40capclr, null, false);
    else if (g.hasAttribute('data-r40caprst')) capGo(+g.dataset.r40caprst, undefined, true);
    else { const i = document.querySelector('[data-r40capv]'), v = i ? Number(i.value) : NaN; if (Number.isFinite(v) && v >= 0.01 && v <= 100000) capGo(+g.dataset.r40capok, v, false); else { ST.msg = w('capBad'); ST.bad = true; repaint(); } }
  }, true);
  // 額度框打的字先記著(面板重畫時照放回去)
  document.addEventListener('input', (e) => { if (e.target && e.target.matches && e.target.matches('[data-r40capv]')) ST.capV = String(e.target.value || ''); }, true);
  // 編輯框打的名字、選的瀏覽器先記著(面板重畫時照放回去);Enter = 存
  const edIn = (e) => { const t = e.target; if (!t || !t.matches) return; if (t.matches('[data-r40edv]')) ST.edV = String(t.value || ''); else if (t.matches('[data-r40edb]')) ST.edB = String(t.value || ''); };
  document.addEventListener('input', edIn, true); document.addEventListener('change', edIn, true);
  document.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing && e.target && e.target.matches && e.target.matches('[data-r40edv]')) { e.preventDefault(); const b = document.querySelector('[data-r40edok]'); if (b) b.click(); } }, true);
  document.addEventListener('keydown', (e) => { if (e.key === 'Enter' && e.target && e.target.matches && e.target.matches('[data-r40capv]')) { e.preventDefault(); const b = document.querySelector('[data-r40capok]'); if (b) b.click(); } }, true);
  // 拖曳(r40-sort.js):只在同一家裡排(放到別家的列上不動);放開 = 往前 / 往後同一條路,還是要按「存順序」、本人驗證才算
  const sortOn = () => { if (sortOn.done || !window.r40sort) return; sortOn.done = true;
    window.r40sort.drag({ sel: '[data-r40drag]', n: (el) => +el.dataset.r40drag, can: (k) => !!(ST.rows[k] && ST.rows[k].mv) && !ST.saving && !offWhy(), key: (k) => (ST.rows[k] && ST.rows[k].mv ? ST.rows[k].mv.pv + ':' + ST.rows[k].mv.id : ''),
      same: (x, y) => { const p = ST.rows[x], q = ST.rows[y]; return !!(p && q && p.mv && q.mv && p.mv.pv === q.mv.pv); }, done: (x, y) => mvTo(x, ST.rows[y].mv.i), busy: (on) => { if (!on) repaint(); } });
    repaint(); };
  sortOn();
  // 換語系(<html lang> 改了)就重畫面板，新加的字跟著換
  try { new MutationObserver(() => repaint()).observe(document.documentElement, { attributes: true, attributeFilter: ['lang'] }); } catch (_) { /* 沒有 MutationObserver 就等下一次重畫 */ }

  // r46 對話框「這裡不能用」那一行的去處鈕(r40-cmd.js goTo 經 parent 叫):開外框左下那一格(shell.js lbOpen);已開著就不動(lbOpen 再按一次會收起)
  const LB_GO = ['ai', 'theme', 'plug'];
  function openLb(k) {
    if (!LB_GO.includes(k) || typeof lbOpen !== 'function') return false;
    if (typeof LBC !== 'undefined' && LBC === k && document.querySelector('#lbp.up')) return true;
    lbOpen(k); return true;
  }
  // r46 附件上限小窗的「前往設定」(ws.js atlSetFn 經 parent 叫):外框換到「設定」頁、捲到那一節(r40-set.js 的 section id)
  function openSet(id) {
    if (typeof to !== 'function') return false;
    to('set');
    const el = /^r40[a-z]{1,8}$/.test(String(id || '')) ? document.getElementById(id) : null; if (el && el.scrollIntoView) el.scrollIntoView({ block: 'center' });
    return true;
  }
  window.r40acct = { _sort: sortOn, _lbIs: lbIs, _repaint: repaint, openLb, openSet,
    init(o) { ST.act = o.act; ST.get = o.get || null; ST.ver = o.ver || null; load(); setInterval(() => { if (!document.hidden && lbIs(document.querySelector('#lbp.up'))) load(); }, 30000); },
    body, _row: row, _rows: rows, _login: login, _lg: LG, _rmAsk: rmAsk, _rmGo: rmGo, _dzAsk: dzAsk, _dzGo: dzGo, _dz: () => dzAt, _dzDraw: dzDraw, _enGo: enGo, _st: ST, _mvTo: mvTo, _ordSave: ordSave, _capGo: capGo, _edOpen: edOpen, _edGo: edGo, _brLoad: brLoad, _w: w, // ws-static 在 vm 裡實跑
  };
  if (window.__r40acctHook) window.__r40acctHook(); // shell.js 比這支先載完時,r40-data.js 留了這支等著
})();
