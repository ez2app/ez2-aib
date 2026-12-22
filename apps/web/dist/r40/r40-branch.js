// r40 席位設定窗最下面:從這裡分出新席(aibd 的 seat_branch_look / seat_branch;只帶摘要)。舊席不會被停,也不會被改。
// 先看會帶過去什麼,再決定要不要開。權限不照抄舊席,一律先選「討論研究」。
// 沒開成或第一句沒送到 ⇒ 用同一把 idem_key 再送:不會多開一位,也不會講兩次。aibd 沒有這兩個動作就什麼都不畫。
// 整塊標 data-no-t:字已經是這個畫面的語言(R22 四語:中文那句就是鍵),r40-i18n.js 不再換它的字。
(function () {
  'use strict';
  const LOOK = 'seat_branch_look', GO = 'seat_branch';
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const TR = {
    en: { '從這裡分出新席': 'Branch a new seat from here', '讀取中…': 'Reading…', '開新席': 'Open the new seat', '正在開…': 'Opening…', '取消': 'Cancel', '再送一次': 'Send again', '重新看一次': 'Look again', '收起來': 'Close',
      '新席會知道 @{c} 在做什麼,但看不到整段舊對話。@{c} 不會被停掉,也不會被改到。': 'The new seat will know what @{c} is doing, but not the whole old conversation. @{c} is neither stopped nor changed.',
      '會帶過去': 'Goes along', '人格': 'Its persona', '這一家 AI 現在拿不到人格卡': 'This AI brand cannot get a persona card yet', '第二大腦': 'Its second brain', '專案': 'Its project', '它寫的狀態列': 'Its status line', '交接單({t})': 'Its handoff note ({t})', '最後 {n} 輪對話': 'Its last {n} turns',
      '沒有的': 'Not there', '它沒有寫交接單': 'It wrote no handoff note', '它的交接單讀不到': 'Its handoff note cannot be read', '最後幾輪對話讀不到': 'Its last turns cannot be read',
      '權限、核准、主機、信件和指派都不會帶過去。': 'Permissions, approvals, hosts, letters and assignments do not go along.',
      '這個人格已經可以連到 {l},新席也會有。': 'This persona may already connect to {l}, and so may the new seat.', '它關掉了「{l}」,新席也會關著。': 'It has "{l}" turned off, and it stays off in the new seat.',
      '看新席會收到的資料': 'See the data the new seat gets', '新席的權限(不會照抄舊席)': 'Permission for the new seat (not copied)', '討論研究:只能讀和討論': 'Discuss: reads and talks only', '沙盒開發:能在自己的新資料夾寫程式': 'Develop: writes code in a new folder of its own',
      '新席 @{c} 開好了,第一句已經送出。': 'The new seat @{c} is open and has its first message.', '新席 @{c} 開好了,等它準備好就會收到第一句。': 'The new seat @{c} is open; it gets its first message when it is ready.', '新席 @{c} 開好了,但第一句沒送到。': 'The new seat @{c} is open, but its first message did not go in.', '新席 @{c} 建好了,但還沒跑起來:{w}': 'The new seat @{c} was made, but is not running yet: {w}',
      '沒有帶過去:{l}': 'Did not go along: {l}', '沒有開:{w}': 'Nothing was opened: {w}', '讀不到:{w}': 'Could not read it: {w}', '沒有回應': 'no answer', '{a}、{b}': '{a}, {b}',
      '它剛換了一段新對話,請重新看一次': 'it has a new conversation now; look again', '這一席已封存': 'this seat is archived', '管主機、管網站的席和 bot 不能分': 'a seat that manages hosts or a site, or a bot, cannot be branched', '找不到這一席,請重新整理': 'this seat was not found; please reload', '它關掉的權限,這一家擋不住': 'this brand cannot hold back what the old seat has turned off', '這台沒有打開開發權限': 'development is not turned on for this computer', '這台還沒登入這一家 AI': 'this computer is not signed in to that AI brand', '這一家的帳號都滿了': 'every account of this brand is at its limit', '同時開著的 AI 太多了': 'too many AIs are open', 'AIB 剛換過版,這一頁要重新配對': 'AIB was just updated; pair this page again', '只能在 AIB 自己的頁面做': 'this can only be done on AIB’s own page', '這個人格已封存': 'this persona is archived', '不確定上一次有沒有開成:先看左欄有沒有多這一位,沒有的話再重新看一次': 'it is not certain the last one opened: check the left column for it first, and look again if it is not there',
      '它的交接單很長:新席一開始只看到前面一段;選「沙盒開發」時,整份會放在新席的資料夾。': 'Its handoff note is long: the new seat first sees only the start; with "Develop", the whole of it is put in the new seat’s folder.', '按「開新席」時會再讀一次最新的。': 'It is read again, as it is then, when you open the seat.', '不確定有沒有開成。再按一次「開新席」會接著查,不會多開一位。': 'It is not certain that it opened. Press "Open the new seat" again to check; it does not open a second one.', '第一句沒送到:{w}': 'Its first message did not go in: {w}',
      '聊天': 'chat', '改程式': 'change code', '自己的資料夾': 'its own folder', '跑指令': 'run commands', '更新第二大腦': 'update the second brain' },
    ja: { '從這裡分出新席': 'ここから新しい席を分ける', '讀取中…': '読み込み中…', '開新席': '新しい席を開く', '正在開…': '開いています…', '取消': 'キャンセル', '再送一次': 'もう一度送る', '重新看一次': 'もう一度見る', '收起來': '閉じる',
      '新席會知道 @{c} 在做什麼,但看不到整段舊對話。@{c} 不會被停掉,也不會被改到。': '新しい席は @{c} が何をしているかを知りますが、元の会話の全部は見えません。@{c} は止まらず、変わりもしません。',
      '會帶過去': '引き継ぐもの', '人格': 'ペルソナ', '這一家 AI 現在拿不到人格卡': 'この AI はまだペルソナカードを受け取れません', '第二大腦': '第二の脳', '專案': 'プロジェクト', '它寫的狀態列': '本人が書いた状態', '交接單({t})': '引き継ぎメモ({t})', '最後 {n} 輪對話': '最後の {n} 回のやり取り',
      '沒有的': 'ないもの', '它沒有寫交接單': '引き継ぎメモは書かれていません', '它的交接單讀不到': '引き継ぎメモを読めません', '最後幾輪對話讀不到': '最後のやり取りを読めません',
      '權限、核准、主機、信件和指派都不會帶過去。': '権限、承認、ホスト、手紙、割り当ては引き継がれません。',
      '這個人格已經可以連到 {l},新席也會有。': 'このペルソナはすでに {l} に接続でき、新しい席も同じです。', '它關掉了「{l}」,新席也會關著。': '元の席は「{l}」をオフにしており、新しい席でもオフのままです。',
      '看新席會收到的資料': '新しい席が受け取る内容を見る', '新席的權限(不會照抄舊席)': '新しい席の権限(元の席からは写しません)', '討論研究:只能讀和討論': '相談・調査:読むことと話し合いだけ', '沙盒開發:能在自己的新資料夾寫程式': 'サンドボックス開発:自分の新しいフォルダでコードを書ける',
      '新席 @{c} 開好了,第一句已經送出。': '新しい席 @{c} を開き、最初の一文を送りました。', '新席 @{c} 開好了,等它準備好就會收到第一句。': '新しい席 @{c} を開きました。準備ができたら最初の一文が届きます。', '新席 @{c} 開好了,但第一句沒送到。': '新しい席 @{c} を開きましたが、最初の一文が届いていません。', '新席 @{c} 建好了,但還沒跑起來:{w}': '新しい席 @{c} を作りましたが、まだ動いていません:{w}',
      '沒有帶過去:{l}': '引き継げなかったもの:{l}', '沒有開:{w}': '開いていません:{w}', '讀不到:{w}': '読めません:{w}', '沒有回應': '応答がありません', '{a}、{b}': '{a}、{b}',
      '它剛換了一段新對話,請重新看一次': '新しい会話に変わりました。もう一度見てください', '這一席已封存': 'この席はアーカイブ済みです', '管主機、管網站的席和 bot 不能分': 'ホストやサイトを管理する席と bot は分けられません', '找不到這一席,請重新整理': 'この席が見つかりません。再読み込みしてください', '它關掉的權限,這一家擋不住': '元の席がオフにした権限を、この AI では守れません', '這台沒有打開開發權限': 'このパソコンでは開発の権限がオンになっていません', '這台還沒登入這一家 AI': 'このパソコンはその AI にログインしていません', '這一家的帳號都滿了': 'この AI のアカウントはすべて上限です', '同時開著的 AI 太多了': '同時に開いている AI が多すぎます', 'AIB 剛換過版,這一頁要重新配對': 'AIB が更新されました。このページをペアリングし直してください', '只能在 AIB 自己的頁面做': 'AIB 自身のページでだけできます', '這個人格已封存': 'このペルソナはアーカイブ済みです', '不確定上一次有沒有開成:先看左欄有沒有多這一位,沒有的話再重新看一次': '前回開いたか分かりません。まず左の列に増えていないか確かめ、なければもう一度見てください',
      '它的交接單很長:新席一開始只看到前面一段;選「沙盒開發」時,整份會放在新席的資料夾。': '引き継ぎメモが長いため、新しい席が最初に見るのは前半だけです。「サンドボックス開発」なら全文を新しい席のフォルダに入れます。', '按「開新席」時會再讀一次最新的。': '「新しい席を開く」を押したとき、その時点の内容をもう一度読みます。', '不確定有沒有開成。再按一次「開新席」會接著查,不會多開一位。': '開いたか分かりません。もう一度「新しい席を開く」を押すと確かめます。二つ目は開きません。', '第一句沒送到:{w}': '最初の一文が届いていません:{w}',
      '聊天': 'チャット', '改程式': 'コードの変更', '自己的資料夾': '自分のフォルダ', '跑指令': 'コマンドの実行', '更新第二大腦': '第二の脳の更新' },
    ko: { '從這裡分出新席': '여기서 새 자리 나누기', '讀取中…': '읽는 중…', '開新席': '새 자리 열기', '正在開…': '여는 중…', '取消': '취소', '再送一次': '다시 보내기', '重新看一次': '다시 보기', '收起來': '닫기',
      '新席會知道 @{c} 在做什麼,但看不到整段舊對話。@{c} 不會被停掉,也不會被改到。': '새 자리는 @{c}이(가) 무엇을 하는지 알지만 이전 대화 전체는 보지 못합니다. @{c}은(는) 멈추지도 바뀌지도 않습니다.',
      '會帶過去': '가져가는 것', '人格': '페르소나', '這一家 AI 現在拿不到人格卡': '이 AI는 아직 페르소나 카드를 받지 못합니다', '第二大腦': '두 번째 뇌', '專案': '프로젝트', '它寫的狀態列': '직접 쓴 상태', '交接單({t})': '인수인계 메모({t})', '最後 {n} 輪對話': '마지막 대화 {n}차례',
      '沒有的': '없는 것', '它沒有寫交接單': '인수인계 메모를 쓰지 않았습니다', '它的交接單讀不到': '인수인계 메모를 읽을 수 없습니다', '最後幾輪對話讀不到': '마지막 대화를 읽을 수 없습니다',
      '權限、核准、主機、信件和指派都不會帶過去。': '권한, 승인, 호스트, 편지, 배정은 가져가지 않습니다.',
      '這個人格已經可以連到 {l},新席也會有。': '이 페르소나는 이미 {l}에 연결할 수 있고, 새 자리도 그렇습니다.', '它關掉了「{l}」,新席也會關著。': '이전 자리가 "{l}"을(를) 껐으므로 새 자리에서도 꺼져 있습니다.',
      '看新席會收到的資料': '새 자리가 받을 내용 보기', '新席的權限(不會照抄舊席)': '새 자리의 권한(이전 자리에서 복사하지 않음)', '討論研究:只能讀和討論': '상의·조사: 읽기와 대화만', '沙盒開發:能在自己的新資料夾寫程式': '샌드박스 개발: 자기 새 폴더에서 코드 작성 가능',
      '新席 @{c} 開好了,第一句已經送出。': '새 자리 @{c}을(를) 열고 첫 문장을 보냈습니다.', '新席 @{c} 開好了,等它準備好就會收到第一句。': '새 자리 @{c}을(를) 열었습니다. 준비되면 첫 문장을 받습니다.', '新席 @{c} 開好了,但第一句沒送到。': '새 자리 @{c}을(를) 열었지만 첫 문장이 들어가지 않았습니다.', '新席 @{c} 建好了,但還沒跑起來:{w}': '새 자리 @{c}을(를) 만들었지만 아직 실행되지 않았습니다: {w}',
      '沒有帶過去:{l}': '가져가지 못한 것: {l}', '沒有開:{w}': '열지 않았습니다: {w}', '讀不到:{w}': '읽지 못했습니다: {w}', '沒有回應': '응답이 없습니다', '{a}、{b}': '{a}, {b}',
      '它剛換了一段新對話,請重新看一次': '새 대화로 바뀌었습니다. 다시 보세요', '這一席已封存': '이 자리는 보관되었습니다', '管主機、管網站的席和 bot 不能分': '호스트나 사이트를 관리하는 자리와 bot은 나눌 수 없습니다', '找不到這一席,請重新整理': '이 자리를 찾지 못했습니다. 새로고침하세요', '它關掉的權限,這一家擋不住': '이전 자리가 끈 권한을 이 AI에서는 막을 수 없습니다', '這台沒有打開開發權限': '이 컴퓨터는 개발 권한이 켜져 있지 않습니다', '這台還沒登入這一家 AI': '이 컴퓨터는 그 AI에 로그인하지 않았습니다', '這一家的帳號都滿了': '이 AI의 계정이 모두 한도에 도달했습니다', '同時開著的 AI 太多了': '동시에 열린 AI가 너무 많습니다', 'AIB 剛換過版,這一頁要重新配對': 'AIB가 방금 업데이트되었습니다. 이 페이지를 다시 페어링하세요', '只能在 AIB 自己的頁面做': 'AIB 자체 페이지에서만 할 수 있습니다', '這個人格已封存': '이 페르소나는 보관되었습니다', '不確定上一次有沒有開成:先看左欄有沒有多這一位,沒有的話再重新看一次': '지난번에 열렸는지 확실하지 않습니다. 먼저 왼쪽 열에 늘었는지 보고, 없으면 다시 보세요',
      '它的交接單很長:新席一開始只看到前面一段;選「沙盒開發」時,整份會放在新席的資料夾。': '인수인계 메모가 길어 새 자리는 처음에 앞부분만 봅니다. "샌드박스 개발"을 고르면 전체를 새 자리의 폴더에 넣습니다.', '按「開新席」時會再讀一次最新的。': '"새 자리 열기"를 누르면 그때의 최신 내용을 다시 읽습니다.', '不確定有沒有開成。再按一次「開新席」會接著查,不會多開一位。': '열렸는지 확실하지 않습니다. "새 자리 열기"를 다시 누르면 확인하며, 하나 더 열리지 않습니다.', '第一句沒送到:{w}': '첫 문장이 들어가지 않았습니다: {w}',
      '聊天': '대화', '改程式': '코드 수정', '自己的資料夾': '자기 폴더', '跑指令': '명령 실행', '更新第二大腦': '두 번째 뇌 업데이트' },
  };
  const lang = () => { const l = String((document.documentElement && document.documentElement.lang) || '').slice(0, 2); return TR[l] ? l : 'zh-TW'; };
  const tr = (s, v) => { const T = TR[lang()], o = (T && T[s]) || s; return v ? o.replace(/\{(\w+)\}/g, (m, k) => (k in v ? String(v[k]) : m)) : o; };
  const list = (L) => L.reduce((a, b) => (a ? tr('{a}、{b}', { a, b }) : b), '');
  const ITEM = { chat: '聊天', code: '改程式', own: '自己的資料夾', cmd: '跑指令', brain: '更新第二大腦' };
  const LEFT = { brain: '第二大腦', project: '專案' };
  const NO_CARD = ['grok', 'copilot', 'agy']; // 這三家開席時還拿不到人格卡(aibd seats.rs 只替 claude 和 codex 交過去)
  const WHY = { branch_source_changed: '它剛換了一段新對話,請重新看一次', seat_archived: '這一席已封存', branch_source_mode: '管主機、管網站的席和 bot 不能分', seat_not_found: '找不到這一席,請重新整理', item_not_enforceable_on_brand: '它關掉的權限,這一家擋不住',
    dgrs_needs_switch: '這台沒有打開開發權限', not_logged_in: '這台還沒登入這一家 AI', accounts_all_limited: '這一家的帳號都滿了', too_many_sessions: '同時開著的 AI 太多了', carried_pair_read_and_safe_only: 'AIB 剛換過版,這一頁要重新配對', pair_carried: 'AIB 剛換過版,這一頁要重新配對',
    page_only: '只能在 AIB 自己的頁面做', open_built_in_page_only: '只能在 AIB 自己的頁面做', persona_archived: '這個人格已封存', idempotency_conflict: '不確定上一次有沒有開成:先看左欄有沒有多這一位,沒有的話再重新看一次' };
  const codeOf = (e) => String((e && ((e.body && (e.body.reason || e.body.code)) || e.code)) || '');
  const why = (c) => (WHY[c] ? tr(WHY[c]) : c || tr('沒有回應'));
  const five = (id) => String(id || '').replace(/^seat_/, '').slice(0, 5);
  const when = (t) => { const d = new Date(t), p = (n) => String(n).padStart(2, '0'); return isNaN(d) ? String(t) : `${p(d.getMonth() + 1)}/${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`; };

  const ST = { act: null, ver: null };
  // 一次一位:st = '' 還沒按 / look 讀取中 / card 看得到 / go 正在開 / done 開好了
  const B = { c: '', st: '', look: null, mode: 'safe', key: '', err: '', stale: false, done: null, n: 0 };
  // 不確定有沒有開成的那幾把鑰匙:關掉再看一次,同一段對話就接著用同一把(換一把可能多開一位)
  const KEEP = {};
  const reset = (c) => { Object.assign(B, { c, st: '', look: null, mode: 'safe', key: '', err: '', stale: false, done: null }); B.n++; };
  const has = () => { const v = ST.ver && ST.ver(), C = v && v.capabilities, A = C && C.acts; return !!(ST.act && Array.isArray(A) && A.includes(LOOK) && A.includes(GO)); };
  const full = (c) => (window.R40_FULL && window.R40_FULL[c]) || '';
  const btn = (a, t, dis) => `<button type="button" class="s" data-r40br="${a}"${dis ? ' disabled' : ''}>${esc(t)}</button>`;
  const say = (t, bad) => `<p class="${bad ? 'bad' : 'dim'} sm" role="${bad ? 'alert' : 'status'}">${esc(t)}</p>`;

  function card() {
    const L = B.look, s = L.summary || {}, src = L.source || {}, go = B.st === 'go';
    const with_ = [], not = [];
    if (NO_CARD.includes(src.provider)) not.push(tr('這一家 AI 現在拿不到人格卡')); else with_.push(tr('人格'));
    if (src.brain) with_.push(tr('第二大腦'));
    if (src.project_uid) with_.push(tr('專案'));
    if (s.status) with_.push(tr('它寫的狀態列'));
    if (s.note_at) with_.push(tr('交接單({t})', { t: when(s.note_at) })); else not.push(tr(s.note_unread ? '它的交接單讀不到' : '它沒有寫交接單'));
    if (s.turns > 0) with_.push(tr('最後 {n} 輪對話', { n: s.turns })); else not.push(tr('最後幾輪對話讀不到'));
    const net = (Array.isArray(L.net_always) ? L.net_always : []).map((x) => x && x.addr).filter(Boolean), off = (Array.isArray(L.items_off) ? L.items_off : []).map((k) => (ITEM[k] ? tr(ITEM[k]) : k));
    const pick = (m, t) => `<label class="r40rpc"><input type="radio" name="r40brm" value="${m}" data-r40brm${B.mode === m ? ' checked' : ''}${go ? ' disabled' : ''}><span>${esc(t)}</span></label>`;
    return `<p>${esc(tr('新席會知道 @{c} 在做什麼,但看不到整段舊對話。@{c} 不會被停掉,也不會被改到。', { c: B.c }))}</p>`
      + `<dl class="r40brl"><dt>${esc(tr('會帶過去'))}</dt><dd>${with_.map(esc).join('<br>')}</dd>${not.length ? `<dt>${esc(tr('沒有的'))}</dt><dd>${not.map(esc).join('<br>')}</dd>` : ''}</dl>`
      + `<p class="dim sm">${esc(tr('權限、核准、主機、信件和指派都不會帶過去。'))}</p>`
      + (net.length ? `<p class="sm" data-r40brnet>${esc(tr('這個人格已經可以連到 {l},新席也會有。', { l: list(net) }))}</p>` : '')
      + (off.length ? `<p class="sm">${esc(tr('它關掉了「{l}」,新席也會關著。', { l: list(off) }))}</p>` : '')
      + (s.note_long ? `<p class="sm">${esc(tr('它的交接單很長:新席一開始只看到前面一段;選「沙盒開發」時,整份會放在新席的資料夾。'))}</p>` : '')
      + `<details><summary>${esc(tr('看新席會收到的資料'))}</summary><pre class="r40rpt" tabindex="0">${esc(s.text || '')}</pre><p class="dim sm">${esc(tr('按「開新席」時會再讀一次最新的。'))}</p></details>`
      + `<fieldset class="r40brf"><legend>${esc(tr('新席的權限(不會照抄舊席)'))}</legend>${pick('safe', tr('討論研究:只能讀和討論'))}${pick('work', tr('沙盒開發:能在自己的新資料夾寫程式'))}</fieldset>`
      + `<div class="spa">${B.stale ? btn('look', tr('重新看一次')) : btn('go', tr(go ? '正在開…' : '開新席'), go)}${btn('close', tr('取消'), go)}</div>`;
  }
  // 只有認得的才算送到;別的(failed、停在等人看…)都給「再送一次」
  const missed = (b) => !['delivered', 'pending', 'queued', 'read', 'done'].includes(b.first_line);
  function sum() {
    const r = B.done, b = r.branch || {}, c = five(r.seat.seat_id), failed = missed(b);
    return r.session_error ? tr('新席 @{c} 建好了,但還沒跑起來:{w}', { c, w: why(String(r.session_error.why || r.session_error.code || '')) })
      : failed ? tr('新席 @{c} 開好了,但第一句沒送到。', { c }) : b.first_line === 'queued' ? tr('新席 @{c} 開好了,等它準備好就會收到第一句。', { c }) : tr('新席 @{c} 開好了,第一句已經送出。', { c });
  }
  function done() {
    const r = B.done, b = r.branch || {}, failed = missed(b), left = (Array.isArray(b.left_out) ? b.left_out : []).map((k) => (LEFT[k] ? tr(LEFT[k]) : k));
    return say(sum(), failed || !!r.session_error) + (left.length ? say(tr('沒有帶過去:{l}', { l: list(left) })) : '') + `<div class="spa">${failed ? btn('go', tr('再送一次')) : ''}${btn('close', tr('收起來'))}</div>`;
  }
  function body() {
    const inn = B.st === 'look' ? say(tr('讀取中…')) : B.st === 'done' ? done() : B.st === 'card' || B.st === 'go' ? card() : `<div class="spa">${btn('look', tr('從這裡分出新席'))}</div>`;
    const h = B.st ? `<h3>${esc(tr('從這裡分出新席'))}</h3>` : '';
    return `<section id="r40br" data-no-t>${h}${inn}${B.err ? say(B.err, true) : ''}</section>`;
  }
  /* global S, notify */
  const now = () => { try { return S.sp || ''; } catch (e) { return ''; } };
  function inject() {
    const box = document.getElementById('over'), sp = box && box.querySelector('.box.sp:not(.pm)'); if (!sp) return;
    const c = now(), p = sp.querySelector('#r40br');
    if (!c || !has() || !full(c)) { if (p) p.remove(); return; }
    if (B.c !== c && B.st !== 'go') reset(c); // 換看另一位:上一位沒按完的不留;正在開的那一位等它回來
    const h = B.c === c ? body() : '';
    if (p && p.__h === h) return; // 記住自己寫過的那一段,不拿 outerHTML 比(瀏覽器讀回來不會一樣,會寫個不停)
    const at = document.activeElement, k = p && at && p.contains(at) ? at.getAttribute('data-r40br') || (at.hasAttribute('data-r40brm') ? 'm:' + at.value : '') : '', was = p && p.querySelector('details'), open = !!(was && was.open);
    if (p) p.remove();
    if (!h) return;
    sp.insertAdjacentHTML('beforeend', h);
    const q = sp.querySelector('#r40br'); if (!q) return; q.__h = h;
    const d = q.querySelector('details'); if (d && open) d.open = true;
    if (k) { const f = q.querySelector(k.startsWith('m:') ? `[data-r40brm][value="${k.slice(2)}"]` : `[data-r40br="${k}"]`) || q.querySelector('button:not(:disabled)'); if (f) f.focus(); } // 鍵盤的位置留著
  }

  async function look() {
    const c = now(), sid = full(c); if (!sid || !has() || B.st === 'go' || B.st === 'look') return;
    reset(c); B.st = 'look'; const n = B.n; inject();
    try {
      const r = await ST.act({ type: LOOK, seat_id: sid, lang: lang() });
      if (B.n !== n) return;
      if (!r || typeof r.tag !== 'string' || !r.summary || typeof r.summary.text !== 'string') throw new Error('odd');
      B.look = r; B.st = 'card'; B.key = KEEP[c] && KEEP[c].tag === r.tag ? KEEP[c].key : 'r40br-' + Date.now().toString(36) + Math.random().toString(36).slice(2, 8);
    } catch (e) { if (B.n !== n) return; B.st = ''; B.err = tr('讀不到:{w}', { w: why(codeOf(e)) }); }
    inject();
  }
  async function go() {
    if (!B.look || !B.key || B.st === 'go' || B.stale) return;
    const L = B.look, c = B.c; B.st = 'go'; B.err = ''; inject();
    try {
      const r = await ST.act({ type: GO, seat_id: L.seat_id, how: 'summary', seen_tag: L.tag, mode: B.mode, lang: lang(), idem_key: B.key });
      if (!r || !r.seat || !r.seat.seat_id) throw new Error('odd');
      if (B.done && r.branch && !r.branch.left_out) r.branch.left_out = (B.done.branch || {}).left_out; // 再送的那次不重說,留著第一次的
      B.done = r; B.st = 'done'; delete KEEP[c];
      const live = window.R40_LIVE; if (!r.session_error && typeof live === 'function') live(r.seat.seat_id, (r.seat.persona || {}).uid || (L.source || {}).persona_uid, r.seat.provider || '', r.seat.model || '');
    } catch (e) {
      const w = codeOf(e), sure = e && e.status >= 400 && e.status < 500; B.st = B.done ? 'done' : 'card';
      if (sure) { delete KEEP[c]; B.stale = !B.done && (w === 'branch_source_changed' || w === 'idempotency_conflict'); } else if (!B.done) KEEP[c] = { key: B.key, tag: L.tag };
      B.err = B.done ? tr('第一句沒送到:{w}', { w: why(w) }) : sure ? tr('沒有開:{w}', { w: why(w) }) : tr('不確定有沒有開成。再按一次「開新席」會接著查,不會多開一位。');
    }
    // 開的時候人已經去看別的 ⇒ 結果寫在右下,不然沒人知道
    if (now() !== c && typeof notify === 'function') notify(tr('從這裡分出新席') + ' @' + c, B.err || sum(), 'br:' + c, !!B.err || !!B.done && missed(B.done.branch || {}));
    inject();
  }
  document.addEventListener('click', (e) => {
    const t = e.target && e.target.closest && e.target.closest('#r40br [data-r40br]'); if (!t) return;
    e.preventDefault(); const k = t.getAttribute('data-r40br');
    if (k === 'look') look(); else if (k === 'go') go(); else { reset(B.c); inject(); }
  });
  document.addEventListener('change', (e) => { const t = e.target; if (t && t.matches && t.matches('#r40br [data-r40brm]') && B.st === 'card' && ['safe', 'work'].includes(t.value)) { B.mode = t.value; inject(); } });
  let mo = null;
  const watch = () => { const box = document.getElementById('over'); if (mo) return; if (!box) return void setTimeout(watch, 300); mo = new MutationObserver(inject); mo.observe(box, { childList: true, subtree: true }); inject(); };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', watch); else watch();
  window.r40branch = { init(o) { ST.act = o.act; ST.ver = o.ver; inject(); }, inject, _t: { B, TR, tr, body, look, go } };
  if (typeof window.__r40branchHook === 'function') window.__r40branchHook();
})();
