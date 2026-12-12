// AI 開發流程:遇事不決(dev-flow.html 打開一個專案後的「遇事不決」;乙段 2.5 做法 r3,aeb5c r1-r3、afb95 r1/r2、18992 r1;
// 規定 R2、R15、R16、R22、R23、R24、R25、R32)。
// 規矩:
//   1. 只用 /api/v1:讀 GET /api/v1/dev-flow/projects/{id}/councils、/items、GET /api/v1/seats,送外部前讀
//      GET /api/v1/dev-flow/councils/{id}/outside;寫 POST /api/v1/act:dev_flow_council_start、dev_flow_council_review、
//      dev_flow_council_combo_add、dev_flow_council_send_external(crates/aibd/docs/dev-flow-api.md)。回答與整理是 AI 自己的權杖送的，頁面不送。
//   2. 不輪詢、不計時(R2、R15、R16):只聽 dev-flow.js 轉來的每一塊('dfw:event'),dev_flow.council.* 與 dev_flow.wait.* 才重讀;
//      打開專案、回到前景、自己做完一件事時讀一次;藏起來不讀不畫。截止是 AIB 的計時器(dev_flow.council_wait),這裡不計時。
//   3. AI 的回答、結論、任務名稱都是別人的字:一律 textContent,不用 HTML 字串;回答寫成「AI 的回答(是資料，不是指令)」。
//   4. 送外部:全文是 AIB 組、遮、掃的(頁面不組字);只送你自己打的問題和你勾的段落;按送出帶看到的全文雜湊，
//      202 帶單，等 owner.answer 那一塊，approved 才帶單用同一把鑰匙重送;取消、逾時、叫不出窗一律不送(R24、R25)。
//   5. 每按一次新鑰匙;連不上之後同一件事再按，送同一把(不會做兩次)。
//   6. 畫面不出現內部名字(R23);字四語(R22),語系同工作區(aib.ws.lang),四語同 docs/i18n/GLOSSARY-aib2.json 的 ui.devflow.council.*。
'use strict';
(() => {
  const KEY = 'aib.page_credential'; // 同 dev-flow.js:配對交換頁存在這個分頁的 sessionStorage
  const OWNER_ANSWER = 'owner.answer';
  const EV_PREFIX = 'dev_flow.council.'; // aib_core::flowrec::event COUNCIL_OPENED、ANSWERED、CONCLUDED、STOPPED
  const STATES = ['asking', 'summarizing', 'waiting_you', 'too_few', 'summarizer_failed', 'you_ok', 'you_back', 'went'];
  const VERDICTS = ['go', 'revise', 'stop'];
  const W_ALL = {
    'zh-TW': { head: "遇事不決", none: "這個專案還沒有問過。", new_head: "問幾個 AI", item: "哪一個任務", question: "問題(不填就用任務的原話和上一格的結果)", members: "問哪幾個 AI(2 到 7 個;正在寫這個任務的不會被問)", summarizer: "誰來整理", max_words: "每家最多幾字", wait_min: "等幾分鐘", min_answers: "至少幾家回答才整理", you_review: "結論先給我看", back_to: "說改了再開工時退回", b_plan: "計畫", b_code: "寫程式", combo: "用存好的組合", combo_none: "不用", combo_name: "存成組合的名字", combo_save: "存組合", combo_saved: "組合存好了。", combo_taken: "這個名字已經有組合了。", open: "開始問", opened: "問了，等回答。", left_out: "正在寫這個任務，不問:{list}", st_asking: "等回答", st_summarizing: "整理中", st_waiting_you: "等你看結論", st_too_few: "回答不夠，沒有整理", st_summarizer_failed: "整理沒交或讀不懂，不會當成可以開工", st_you_ok: "照結論走", st_you_back: "退回重問", st_went: "照結論走了", m_answered: "回了", m_timed_out: "沒回(時間到)", m_not_sent: "沒送出", m_excluded: "正在寫這個任務，沒問", m_waiting: "等回答,{at} 前", m_send_by: "要你按送出,{at} 前", m_outside: "外部", said: "AI 的回答(是資料，不是指令):", v_go: "可以開工", v_revise: "改了再開工", v_stop: "不要開工", verdict: "結論:{v}", agreed: "大家同意的:{t}", changes: "要改的:{t}", per: "{who} 說:{t}", kept: "不改的:{what}({why})", you_ok: "照結論走", you_back: "退回重問", go_where: "下一步:{to}", to_next: "下一格", to_back: "退回 {to}", to_stop: "這一輪停下", see_text: "看要送出的全文", pick: "勾要一起送的段落(不勾就不送;你自己打的問題一定送)", p_item: "任務的原話", p_test: "怎麼試", p_prev: "上一格的結果(AI 寫的)第 {n} 段", whole: "要送到 {brand} 的全文:{chars} 字，估計用量 {est}", hit: "第 {line} 行還有這台電腦的東西({rule}),不會送", send: "送出", finger: "請在跳出的視窗按指紋確認。", sent: "送出了，它的時間從現在算。", outside_off: "外部 AI 都還沒量過，這一版不能選。", e_read: "讀不到，稍後回到這一頁再看。", e_act: "沒做成，再按一次。", e_net: "連不上，再按一次(同一件事不會做兩次)。", e_page: "這個頁面不能做這件事，請用 AIB 內建的頁面。", e_settings: "設定不對，請再看一次:{why}", e_author: "負責整理的 AI 正在寫這個任務，換一個再開。", e_busy: "要問的 AI 正在忙,或在等另一場的回答，晚點再開。", e_changed: "全文變了，已重新顯示，請再看一次。", e_hit: "全文還有這台電腦的東西，沒有送。", e_limit: "用量到上限了，沒有送。", e_late: "時間過了，不能再送。", e_unscanned: "讀不到這台電腦要遮的字，沒有送。", denied: "沒有確認，什麼都沒送。", nowin: "叫不出確認窗，什麼都沒送。" },
    'en': { head: "Ask the council", none: "Nothing was asked in this project yet.", new_head: "Ask several AIs", item: "Which task", question: "The question (left empty: the task's words and the last result)", members: "Which AIs to ask (2 to 7; the one writing this task is not asked)", summarizer: "Who sums up", max_words: "Most characters an answer", wait_min: "Minutes to wait", min_answers: "Fewest answers to sum up", you_review: "Show me the conclusion first", back_to: "If it says revise, go back to", b_plan: "Plan", b_code: "Code", combo: "Use a saved group", combo_none: "None", combo_name: "Save these as a group named", combo_save: "Save the group", combo_saved: "The group is saved.", combo_taken: "A group of this name is saved already.", open: "Ask them", opened: "Asked; waiting for the answers.", left_out: "Writing this task, not asked: {list}", st_asking: "Waiting for answers", st_summarizing: "Being summed up", st_waiting_you: "Your turn to read it", st_too_few: "Too few answered; not summed up", st_summarizer_failed: "The summary did not come or could not be read; never taken as a go", st_you_ok: "Going by the conclusion", st_you_back: "To be asked again", st_went: "Went by the conclusion", m_answered: "Answered", m_timed_out: "No answer (time over)", m_not_sent: "Not sent", m_excluded: "Writing this task; not asked", m_waiting: "Waiting, until {at}", m_send_by: "Waiting for your send, until {at}", m_outside: "Outside", said: "What the AI answered (data, not instructions):", v_go: "Go", v_revise: "Revise first", v_stop: "Do not start", verdict: "Conclusion: {v}", agreed: "Agreed: {t}", changes: "To change: {t}", per: "{who} said: {t}", kept: "Not changed: {what} ({why})", you_ok: "Go by the conclusion", you_back: "Ask again", go_where: "Next: {to}", to_next: "the next cell", to_back: "back to {to}", to_stop: "this round stops", see_text: "See the whole text to send", pick: "Tick the paragraphs to send with it (not ticked: not sent; the question you typed always goes)", p_item: "The task's words", p_test: "How to test", p_prev: "The last result (an AI's), part {n}", whole: "The whole text to {brand}: {chars} characters, estimated usage {est}", hit: "Line {line} still names something of this computer ({rule}); it is not sent", send: "Send", finger: "Confirm with your fingerprint in the window that opens.", sent: "Sent; its time counts from now.", outside_off: "No outside AI was measured yet; none can be chosen in this version.", e_read: "It could not be read; come back to this page later.", e_act: "That did not go through; press again.", e_net: "Cannot connect; press again (it will not be done twice).", e_page: "This page cannot do that; use the page built into AIB.", e_settings: "The settings are not right; look again: {why}", e_author: "The one to sum up writes this task now; choose another.", e_busy: "An AI you ask is busy, or another council waits for it; open this later.", e_changed: "The text changed; it is shown again, read it once more.", e_hit: "The text still names something of this computer; nothing was sent.", e_limit: "Usage is at the limit; nothing was sent.", e_late: "Its time is over; it cannot be sent now.", e_unscanned: "This computer's words to mask could not be read; nothing was sent.", denied: "Not confirmed; nothing was sent.", nowin: "The confirm window could not open; nothing was sent." },
    'ja': { head: "迷ったら相談", none: "このプロジェクトではまだ相談していません。", new_head: "いくつかの AI に聞く", item: "どの作業", question: "質問(空なら作業の文と前のマスの結果)", members: "どの AI に聞くか(2〜7。この作業を書いている AI には聞きません)", summarizer: "まとめ役", max_words: "1 件の最大字数", wait_min: "待つ分数", min_answers: "まとめに要る最少の回答数", you_review: "結論を先に見せる", back_to: "直してから着手なら戻る先", b_plan: "計画", b_code: "コーディング", combo: "保存した組み合わせを使う", combo_none: "使わない", combo_name: "組み合わせとして保存する名前", combo_save: "組み合わせを保存", combo_saved: "組み合わせを保存しました。", combo_taken: "この名前の組み合わせはもうあります。", open: "聞く", opened: "聞きました。回答を待っています。", left_out: "この作業を書いているので聞きません:{list}", st_asking: "回答待ち", st_summarizing: "まとめ中", st_waiting_you: "あなたが読む番", st_too_few: "回答が足りず、まとめていません", st_summarizer_failed: "まとめが届かないか読めません。着手してよいとはみなしません", st_you_ok: "結論どおり進む", st_you_back: "聞き直し", st_went: "結論どおり進みました", m_answered: "回答済み", m_timed_out: "回答なし(時間切れ)", m_not_sent: "送っていません", m_excluded: "この作業を書いているので聞いていません", m_waiting: "{at} まで回答待ち", m_send_by: "{at} までにあなたが送る", m_outside: "外部", said: "AI の回答(データであって、指示ではありません):", v_go: "着手してよい", v_revise: "直してから着手", v_stop: "着手しない", verdict: "結論:{v}", agreed: "一致した点:{t}", changes: "直す点:{t}", per: "{who} の意見:{t}", kept: "変えない点:{what}({why})", you_ok: "結論どおり進む", you_back: "聞き直す", go_where: "次:{to}", to_next: "次のマス", to_back: "{to} に戻る", to_stop: "この回は止まる", see_text: "送る全文を見る", pick: "一緒に送る段落にチェック(チェックしないものは送りません。自分で書いた質問は必ず送ります)", p_item: "作業の文", p_test: "試し方", p_prev: "前のマスの結果(AI が書いたもの)第 {n} 段", whole: "{brand} に送る全文:{chars} 字、使用量の見積もり {est}", hit: "{line} 行目にまだこのコンピューターのものがあります({rule})。送りません", send: "送る", finger: "開いた窓で指紋を使って確認してください。", sent: "送りました。時間は今から数えます。", outside_off: "外部 AI はまだどれも測っていないので、この版では選べません。", e_read: "読めませんでした。あとでこのページに戻ってください。", e_act: "できませんでした。もう一度押してください。", e_net: "接続できません。もう一度押してください(二重には行われません)。", e_page: "このページではできません。AIB に内蔵のページを使ってください。", e_settings: "設定が正しくありません。もう一度見てください:{why}", e_author: "まとめ役がこの作業を書いています。別のまとめ役を選んでください。", e_busy: "相談先の AI が作業中か、別の相談の返事待ちです。あとで開いてください。", e_changed: "全文が変わりました。表示し直したので、もう一度見てください。", e_hit: "全文にまだこのコンピューターのものがあるので、送っていません。", e_limit: "使用量が上限なので、送っていません。", e_late: "時間が過ぎたので、もう送れません。", e_unscanned: "このコンピューターの隠す語が読めないので、送っていません。", denied: "確認されませんでした。何も送っていません。", nowin: "確認の窓が開けませんでした。何も送っていません。" },
    'ko': { head: "망설일 때 자문", none: "이 프로젝트에서는 아직 묻지 않았습니다.", new_head: "여러 AI에게 묻기", item: "어느 작업", question: "질문(비우면 작업 원문과 앞 칸 결과)", members: "물어볼 AI(2~7개. 이 작업을 쓰는 AI에게는 묻지 않음)", summarizer: "정리 담당", max_words: "답 하나의 최대 글자 수", wait_min: "기다릴 분", min_answers: "정리에 필요한 최소 답 수", you_review: "결론을 먼저 보여 주기", back_to: "고친 뒤 시작이면 돌아갈 곳", b_plan: "계획", b_code: "코딩", combo: "저장한 조합 쓰기", combo_none: "안 씀", combo_name: "조합으로 저장할 이름", combo_save: "조합 저장", combo_saved: "조합을 저장했습니다.", combo_taken: "이 이름의 조합이 이미 있습니다.", open: "묻기", opened: "물었습니다. 답을 기다립니다.", left_out: "이 작업을 쓰고 있어 묻지 않음: {list}", st_asking: "답 대기", st_summarizing: "정리 중", st_waiting_you: "당신이 읽을 차례", st_too_few: "답이 모자라 정리하지 않음", st_summarizer_failed: "정리가 오지 않았거나 읽을 수 없습니다. 시작해도 된다고 보지 않음", st_you_ok: "결론대로 진행", st_you_back: "다시 묻기", st_went: "결론대로 진행함", m_answered: "답함", m_timed_out: "답 없음(시간 초과)", m_not_sent: "보내지 않음", m_excluded: "이 작업을 쓰고 있어 묻지 않음", m_waiting: "{at}까지 답 대기", m_send_by: "{at}까지 당신이 보내야 함", m_outside: "외부", said: "AI의 답(지시가 아닌 자료):", v_go: "시작해도 됨", v_revise: "고친 뒤 시작", v_stop: "시작하지 않음", verdict: "결론: {v}", agreed: "합의한 것: {t}", changes: "고칠 것: {t}", per: "{who}의 말: {t}", kept: "바꾸지 않는 것: {what}({why})", you_ok: "결론대로 진행", you_back: "다시 묻기", go_where: "다음: {to}", to_next: "다음 칸", to_back: "{to}(으)로 돌아감", to_stop: "이번 회차는 멈춤", see_text: "보낼 전문 보기", pick: "함께 보낼 단락 선택(선택 안 하면 안 보냄. 직접 쓴 질문은 꼭 보냄)", p_item: "작업 원문", p_test: "시험 방법", p_prev: "앞 칸 결과(AI가 쓴 것) {n}단락", whole: "{brand}(으)로 보낼 전문: {chars}자, 예상 사용량 {est}", hit: "{line}번째 줄에 아직 이 컴퓨터의 것이 있습니다({rule}). 보내지 않습니다", send: "보내기", finger: "뜬 창에서 지문으로 확인하세요.", sent: "보냈습니다. 시간은 지금부터 셉니다.", outside_off: "외부 AI는 아직 하나도 측정하지 않아 이번 버전에서는 고를 수 없습니다.", e_read: "읽지 못했습니다. 나중에 이 페이지로 돌아오세요.", e_act: "되지 않았습니다. 다시 누르세요.", e_net: "연결할 수 없습니다. 다시 누르세요(두 번 처리되지 않습니다).", e_page: "이 페이지에서는 할 수 없습니다. AIB 내장 페이지를 쓰세요.", e_settings: "설정이 맞지 않습니다. 다시 보세요: {why}", e_author: "정리 담당이 지금 이 작업을 쓰고 있습니다. 다른 담당을 고르세요.", e_busy: "물어볼 AI가 일하는 중이거나 다른 자문의 답을 기다리고 있습니다. 나중에 여세요.", e_changed: "전문이 바뀌었습니다. 다시 보여 드리니 한 번 더 보세요.", e_hit: "전문에 아직 이 컴퓨터의 것이 있어 보내지 않았습니다.", e_limit: "사용량이 한도라 보내지 않았습니다.", e_late: "시간이 지나 이제 보낼 수 없습니다.", e_unscanned: "이 컴퓨터의 가릴 말을 읽지 못해 보내지 않았습니다.", denied: "확인되지 않았습니다. 아무것도 보내지 않았습니다.", nowin: "확인 창을 열 수 없어 아무것도 보내지 않았습니다." },
  };
  const lang = (() => { try { const v = localStorage.getItem('aib.ws.lang'); if (/^(zh-TW|en|ja|ko)$/.test(v)) return v; } catch (e) { /* 讀不到就看瀏覽器 */ } const l = String((navigator.languages && navigator.languages[0]) || navigator.language || '').toLowerCase(); return /^zh/.test(l) ? 'zh-TW' : /^ja/.test(l) ? 'ja' : /^ko/.test(l) ? 'ko' : /^en/.test(l) ? 'en' : 'zh-TW'; })();
  const W = W_ALL[lang];
  const $ = (id) => document.getElementById(id);
  const fill = (t, o) => String(t).replace(/\{(\w+)\}/g, (m, k) => (k in o ? String(o[k]) : m));
  const fmtAt = (s) => { const d = new Date(typeof s === 'number' ? s : String(s || '')); if (s === undefined || s === null || s === '' || isNaN(d)) return ''; try { return d.toLocaleString(lang, { dateStyle: 'medium', timeStyle: 'short' }); } catch (e) { return d.toLocaleString(); } };
  const newKey = () => {
    if (crypto.randomUUID) return crypto.randomUUID();
    const b = new Uint8Array(16); crypto.getRandomValues(b);
    return Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');
  };
  const arr = (v) => (Array.isArray(v) ? v.filter((x) => x && typeof x === 'object') : []);
  const has = (o, k) => Object.prototype.hasOwnProperty.call(o, k);
  function el(tag, cls, text) { const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e; }
  function btn(text, fn, cls) { const b = el('button', 'k' + (cls ? ' ' + cls : ''), text); b.type = 'button'; b.addEventListener('click', fn); return b; }
  function token() { try { return sessionStorage.getItem(KEY) || ''; } catch (e) { return ''; } }
  async function call(method, path, body) {
    const t = token();
    if (!t) return { ok: false, status: 401, code: 'no_credential', body: {} };
    const h = { Accept: 'application/json', Authorization: 'Bearer ' + t };
    const init = { method, headers: h, cache: 'no-store', credentials: 'omit' };
    if (body !== undefined) { h['Content-Type'] = 'application/json'; init.body = JSON.stringify(body); }
    let r;
    try { r = await fetch(path, init); } catch (e) { return { ok: false, status: 0, code: 'offline', body: {} }; }
    let j = null;
    try { j = await r.json(); } catch (e) { j = null; }
    const o = j && typeof j === 'object' ? j : {};
    return { ok: r.ok, status: r.status, code: typeof o.code === 'string' ? o.code : '', body: o };
  }

  // 打開的專案時才畫
  const S = { id: '', got: null, items: [], seats: [], busy: false, again: false, acting: false, pending: null, wait: null, preview: null, msg: '' };
  function say(text) { S.msg = text || ''; const m = $('dfCnMsg'); m.textContent = S.msg; m.hidden = !S.msg; }
  const base = () => '/api/v1/dev-flow/projects/' + encodeURIComponent(S.id);
  async function load() {
    if (document.hidden || !S.id) return; // 藏起來不讀不畫
    if (S.busy) { S.again = true; return; }
    S.busy = true;
    try {
      const r = await call('GET', base() + '/councils');
      const i = await call('GET', base() + '/items');
      const s = await call('GET', '/api/v1/seats');
      S.got = r.ok && Array.isArray(r.body.councils) ? r.body : null;
      if (!S.got) say(W.e_read);
      S.items = i.ok ? arr(i.body.items) : [];
      S.seats = s.ok ? arr(s.body.seats).filter((x) => typeof x.seat_id === 'string' && x.state !== 'archived') : [];
      draw();
    } finally {
      S.busy = false;
      if (S.again) { S.again = false; load(); }
    }
  }
  const nameOf = (id) => { const x = S.items.find((y) => y.id === id); return x ? String(x.name || '') : String(id || ''); };
  const seatName = (id) => { const x = S.seats.find((y) => y.seat_id === id); return x ? String(x.display || x.name || id) : String(id || ''); };
  const memberName = (m) => (m.kind === 'external' ? String(m.brand || '') + ' · ' + W.m_outside : seatName(m.member));

  // 一次動作:每次新鑰匙;連不上之後同一件事再按，送同一把;202 帶單時留著鑰匙等指紋
  const WHY = { summarizer_is_author: 'e_author', seat_busy: 'e_busy', combo_name_taken: 'combo_taken', text_changed: 'e_changed', scan_hit: 'e_hit', usage_limit: 'e_limit', send_too_late: 'e_late', scan_unavailable: 'e_unscanned', owner_check_unavailable: 'nowin', denied: 'denied', expired: 'denied', pair_touch_busy: 'denied', pair_touch_cooling: 'denied', pair_touch_limited: 'denied', page_only: 'e_page', act_needs_a_paired_page: 'e_page' };
  async function send(body) {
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
    if (r.ok) { say(''); load(); return r; }
    if (has(WHY, r.code)) say(W[WHY[r.code]]);
    else if (r.status === 400) say(fill(W.e_settings, { why: r.code }));
    else say(r.status === 403 ? W.e_page : W.e_act);
    load();
    return null;
  }

  // ── 開一輪 ──
  function settingsOf() {
    const v = (id) => $(id).value;
    const n = (id, d) => { const x = Number(v(id)); return Number.isInteger(x) && x > 0 ? x : d; };
    const q = v('dfCnQ').trim();
    const combo = v('dfCnCombo');
    const members = Array.from(document.querySelectorAll('#dfCnMembers input:checked')).map((c) => ({ seat: c.value }));
    const s = { members, summarizer: v('dfCnSum'), max_words: n('dfCnMax', 800), wait_min: n('dfCnWait', 30), min_answers: n('dfCnMin', 2), you_review: $('dfCnReview').checked, back_to: v('dfCnBack') };
    if (q) s.question = q;
    if (combo) { delete s.members; s.combo = combo; }
    return s;
  }
  async function start() {
    const r = await send({ type: 'dev_flow_council_start', item: $('dfCnItem').value, settings: settingsOf() });
    if (!r) return;
    const left = Array.isArray(r.body.excluded_authors) ? r.body.excluded_authors.map(seatName) : [];
    say(left.length ? W.opened + ' ' + fill(W.left_out, { list: left.join('、') }) : W.opened);
  }
  async function saveCombo() {
    const name = $('dfCnComboName').value.trim();
    const members = Array.from(document.querySelectorAll('#dfCnMembers input:checked')).map((c) => ({ seat: c.value }));
    if (!name) return;
    if (await send({ type: 'dev_flow_council_combo_add', name, members })) { say(W.combo_saved); $('dfCnComboName').value = ''; }
  }
  function drawForm() {
    const keep = (id) => $(id).value;
    const item = keep('dfCnItem'), sum = keep('dfCnSum'), combo = keep('dfCnCombo');
    const sel = $('dfCnItem'); sel.textContent = '';
    for (const it of S.items) { const o = el('option', '', String(it.name || '')); o.value = it.id; sel.appendChild(o); }
    if (item) sel.value = item;
    const box = $('dfCnMembers'), on = new Set(Array.from(box.querySelectorAll('input:checked')).map((c) => c.value));
    box.textContent = '';
    const ss = $('dfCnSum'); ss.textContent = '';
    for (const s of S.seats) {
      const l = el('label', 'dfcnm'), c = el('input'); c.type = 'checkbox'; c.value = s.seat_id; c.checked = on.has(s.seat_id);
      l.appendChild(c); l.appendChild(el('span', 'dfnm', seatName(s.seat_id))); box.appendChild(l);
      const o = el('option', '', seatName(s.seat_id)); o.value = s.seat_id; ss.appendChild(o);
    }
    if (sum) ss.value = sum;
    const cs = $('dfCnCombo'); cs.textContent = '';
    const none = el('option', '', W.combo_none); none.value = ''; cs.appendChild(none);
    for (const c of arr(S.got && S.got.combos)) { const o = el('option', '', String(c.name || '')); o.value = String(c.id || ''); cs.appendChild(o); }
    if (combo) cs.value = combo;
    $('dfCnOutsideOff').hidden = !!(S.got && Array.isArray(S.got.external_ok) && S.got.external_ok.length);
    $('dfCnStart').disabled = S.acting;
  }

  // ── 送外部:AIB 組的全文給你看，按了才送 ──
  async function preview(c, m) {
    const pick = Array.from(document.querySelectorAll('#dfCnPick input:checked')).map((x) => x.value);
    const q = '?member=' + encodeURIComponent(m.member) + '&pick=' + encodeURIComponent(pick.join(','));
    const r = await call('GET', '/api/v1/dev-flow/councils/' + encodeURIComponent(c.id) + '/outside' + q);
    if (!r.ok) { say(has(WHY, r.code) ? W[WHY[r.code]] : W.e_read); return; }
    S.preview = { council: c.id, member: m.member, pick, got: r.body };
    draw();
  }
  async function sendOut() {
    const P = S.preview;
    if (!P || !P.got || arr(P.got.hits).length) return;
    const body = { type: 'dev_flow_council_send_external', council: P.council, member: P.member, pick: P.pick, text_sha256: P.got.text_sha256 };
    const r = await send(body);
    if (!r) { if (S.preview === P) S.preview = null; return; }
    if (r.status === 202) { say(W.finger); S.wait = { ticket: r.body.ticket, body, key: r.key }; return; }
    S.preview = null; say(W.sent);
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
    send(again).then((r) => { if (r) { S.preview = null; say(W.sent); } });
  }
  function previewBox(c, m) {
    const box = el('div', 'dfcnout');
    const P = S.preview && S.preview.council === c.id && S.preview.member === m.member ? S.preview : null;
    const pickBox = el('div', 'dfcnpick'); pickBox.id = P ? 'dfCnPick' : '';
    if (!P) { box.appendChild(btn(W.see_text, () => preview(c, m))); return box; }
    box.appendChild(el('p', 'dfat', W.pick));
    for (const g of arr(P.got.segments)) {
      const l = el('label', 'dfcnm'), x = el('input'); x.type = 'checkbox'; x.value = String(g.id || ''); x.checked = P.pick.includes(x.value);
      const n = String(g.id || '').startsWith('prev:') ? String(g.id).slice(5) : '';
      const label = g.kind === 'item' ? W.p_item : g.kind === 'test' ? W.p_test : fill(W.p_prev, { n });
      l.appendChild(x); l.appendChild(el('span', 'dfnm', label + ':' + String(g.text || '')));
      pickBox.appendChild(l);
    }
    box.appendChild(pickBox);
    box.appendChild(btn(W.see_text, () => preview(c, m)));
    box.appendChild(el('p', 'dfat', fill(W.whole, { brand: String(P.got.brand || ''), chars: Number(P.got.chars) || 0, est: Number(P.got.est_usage) || 0 })));
    box.appendChild(el('pre', 'dfcntext', String(P.got.text || '')));
    const hits = arr(P.got.hits);
    for (const h of hits) box.appendChild(el('p', 'dfwarn', fill(W.hit, { line: Number(h.line) || 0, rule: String(h.rule || '') })));
    const b = btn(W.send, sendOut, 'g'); b.disabled = S.acting || hits.length > 0 || !!S.wait || !P.got.text_sha256; box.appendChild(b);
    return box;
  }

  // ── 一輪:誰回了、AI 的回答(是資料)、結論、你看過才往下 ──
  function memberRow(c, m) {
    const li = el('li', 'dfrow dfcnrow');
    li.appendChild(el('span', 'dfnm', memberName(m)));
    let st = '';
    if (m.excluded) st = W.m_excluded;
    else if (m.answered) st = W.m_answered;
    else if (m.timed_out) st = W.m_timed_out;
    else if (m.not_sent) st = W.m_not_sent;
    else if (m.kind === 'external' && !m.sent) st = fill(W.m_send_by, { at: fmtAt(m.send_due) });
    else st = fill(W.m_waiting, { at: fmtAt(m.due) });
    li.appendChild(el('span', 'dfst' + (m.answered ? '' : ' warn'), st));
    const open = c.state === 'asking' && m.kind === 'external' && !m.sent && !m.not_sent && !m.excluded;
    if (open) li.appendChild(previewBox(c, m));
    return li;
  }
  function verdictWord(v) { return VERDICTS.includes(v) ? W['v_' + v] : String(v || ''); }
  function exitWord(x) {
    const s = String(x || '');
    if (s === 'next') return W.to_next;
    if (s === 'stop') return W.to_stop;
    if (s.startsWith('back:')) return fill(W.to_back, { to: s.slice(5) === 'plan' ? W.b_plan : W.b_code });
    return '';
  }
  function councilBox(c) {
    const box = el('div', 'dfcnbox');
    box.appendChild(el('p', 'dfnm', nameOf(c.item)));
    box.appendChild(el('p', 'dfat', fmtAt(c.opened_at) + ' · ' + (STATES.includes(c.state) ? W['st_' + c.state] : '')));
    const ul = el('ul', 'dfrows');
    for (const m of arr(c.members)) ul.appendChild(memberRow(c, m));
    box.appendChild(ul);
    for (const a of arr(c.answers)) {
      const who = arr(c.members).find((m) => m.member === a.member);
      box.appendChild(el('p', 'dfat', W.said + ' ' + (who ? memberName(who) : String(a.member || ''))));
      box.appendChild(el('p', 'dfbody dfsaid', String(a.text || '')));
    }
    const k = c.conclusion && typeof c.conclusion === 'object' ? c.conclusion : null;
    if (k) {
      const b = k.body && typeof k.body === 'object' ? k.body : {};
      box.appendChild(el('p', 'dfnm', fill(W.verdict, { v: verdictWord(k.verdict) })));
      for (const p of arr(b.per_member)) {
        const who = arr(c.members).find((m) => m.member === p.member);
        box.appendChild(el('p', 'dfbody', fill(W.per, { who: who ? memberName(who) : String(p.member || ''), t: String(p.said || '') })));
      }
      if (b.agreed) box.appendChild(el('p', 'dfbody', fill(W.agreed, { t: String(b.agreed) })));
      if (b.changes) box.appendChild(el('p', 'dfbody', fill(W.changes, { t: String(b.changes) })));
      for (const n of arr(b.not_changed)) box.appendChild(el('p', 'dfbody', fill(W.kept, { what: String(n.what || ''), why: String(n.why || '') })));
    }
    if (c.exit && (c.state === 'you_ok' || c.state === 'went')) box.appendChild(el('p', 'dfat', fill(W.go_where, { to: exitWord(c.exit) })));
    if (c.state === 'waiting_you') {
      const bs = el('div', 'dfbtns');
      const ok = btn(W.you_ok, () => send({ type: 'dev_flow_council_review', council: c.id, choice: 'you_ok' }), 'g');
      const back = btn(W.you_back, () => send({ type: 'dev_flow_council_review', council: c.id, choice: 'you_back' }));
      ok.disabled = back.disabled = S.acting;
      bs.appendChild(ok); bs.appendChild(back); box.appendChild(bs);
    }
    return box;
  }
  function draw() {
    const sec = $('dfCn'), body = $('dfCnBody');
    sec.hidden = !S.id || !S.got;
    body.textContent = '';
    if (!S.got) return;
    drawForm();
    const cs = arr(S.got.councils).slice().reverse();
    $('dfCnNone').hidden = cs.length > 0;
    for (const c of cs) body.appendChild(councilBox(c));
  }

  // ── dev-flow.js 轉來的:打開、關上一個專案，串流的每一塊 ──
  document.addEventListener('dfw:open', (ev) => {
    S.id = String((ev.detail && ev.detail.id) || ''); S.got = null; S.pending = null; S.wait = null; S.preview = null;
    say(''); $('dfCn').hidden = true;
    load();
  });
  document.addEventListener('dfw:close', () => { S.id = ''; S.got = null; S.wait = null; S.preview = null; $('dfCn').hidden = true; });
  document.addEventListener('dfw:event', (ev) => {
    const blk = String(ev.detail || '');
    if (!S.id || !/^data:/m.test(blk)) return;
    ownerSaid(blk);
    if (blk.includes('"type":"' + EV_PREFIX) || blk.includes('"type":"dev_flow.wait.')) load();
  });
  document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });

  $('dfCnStart').addEventListener('click', start);
  $('dfCnComboSave').addEventListener('click', saveCombo);
  for (const [id, k] of [['dfCnHead', 'head'], ['dfCnNone', 'none'], ['dfCnNewHead', 'new_head'], ['dfCnOutsideOff', 'outside_off'], ['dfCnStart', 'open'], ['dfCnComboSave', 'combo_save']]) $(id).textContent = W[k];
  for (const [id, k] of [['dfCnItemL', 'item'], ['dfCnQL', 'question'], ['dfCnMembersL', 'members'], ['dfCnSumL', 'summarizer'], ['dfCnMaxL', 'max_words'], ['dfCnWaitL', 'wait_min'], ['dfCnMinL', 'min_answers'], ['dfCnReviewL', 'you_review'], ['dfCnBackL', 'back_to'], ['dfCnComboL', 'combo'], ['dfCnComboNameL', 'combo_name']]) $(id).textContent = W[k];
  for (const [v, k] of [['plan', 'b_plan'], ['code', 'b_code']]) { const o = el('option', '', W[k]); o.value = v; $('dfCnBack').appendChild(o); }
  $('dfCnBack').value = 'code';
})();
