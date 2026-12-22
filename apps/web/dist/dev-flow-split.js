// AI 開發流程:草稿拆成四層、調順序、先不做(dev-flow.html 打開一個專案後的「拆解」;乙段 5.1.1–5.1.3 做法 r3,
// aeb5c r1 M1–M3 L1、18992 r1 L1–L3 N1;規定 R14、R15、R16、R22、R23、R24、R33)。
// 規矩:
//   1. 只用 /api/v1:讀 GET /api/v1/dev-flow/projects/{id}/breakdown(現在的樹、先不做、要先等、合計)和 GET /api/v1/seats(名字);
//      寫 POST /api/v1/act:dev_flow_item_move、dev_flow_item_defer、dev_flow_item_undefer、dev_flow_item_needs_set、
//      dev_flow_how_to_test_confirm、dev_flow_breaker_set、dev_flow_breakdown_ask(crates/aibd/docs/dev-flow-api.md)。
//   2. 不輪詢(R15、R16):不自己接事件串流,只聽 dev-flow.js 轉來的每一塊('dfw:event');有 dev_flow.breakdown.made、
//      dev_flow.draft.locked 才重讀;打開專案('dfw:open')、回到前景、自己做完一件事時讀一次;藏起來不讀不畫。
//   3. 項目名稱、原因、怎麼試是 AI 或人的字:一律 textContent,不用 HTML 字串。
//   4. 編號 1、1.1、1.1.1 照現在的順序當場算,不存。只在同一層(同一個上層)裡換順序:上 / 下按鈕、拖曳(只亮同一層能放的位置)、
//      選一列後 Alt+↑ / Alt+↓。移動帶讀到的 tree_rev,別處先改了就重讀。
//   5. 先不做:原因可空;任務正在做時,AIB 回正在做哪幾個,這裡出一列確認(任務名和格名,和樹、卡片同一支 window.dfRun),按確認才照第一次那一份
//      帶 running_ok 和問過的那幾個(running_seen)重送;多了沒問過的,AIB 再問一次(3.3.9)。
//   6. 確認怎麼試要本人指紋(R24):202 帶單,等 owner.answer 那一塊(不計時、不輪詢),approved 才帶單用同一把鑰匙重送。
//   7. 每按一次新鑰匙;連不上之後同一件事再按,送同一把(不會做兩次)。
//   8. 畫面不出現內部名字(R23);字四語(R22),語系同工作區(aib.ws.lang),四語同 docs/i18n/GLOSSARY-aib2.json 的 ui.devflow.split.*。
'use strict';
(() => {
  const KEY = 'aib.page_credential'; // 同 dev-flow.js:配對交換頁存在這個分頁的 sessionStorage
  const OWNER_ANSWER = 'owner.answer';
  const EV_READ = ['dev_flow.breakdown.made', 'dev_flow.draft.locked'];
  const W_ALL = {
    'zh-TW': { head: "拆解", none: "草稿確認後,負責拆解的 AI 會把它拆成總綱、大項、小項、任務。", breaker: "負責拆解:{who}", breaker_set: "改由這位拆解", not_member: "這位不在討論裡,拆的時候看不到你的原話。", again: "重拆", again_sure: "重拆後,你先不做的 {d} 項、加的要先等 {n} 條和調過的順序都會清掉。確定重拆?", asked: "已請它重拆。", started: "已經有任務開工,不能再重拆。", skipped: "{n} 件沒拆,理由:", hint: "共用的底層已排到同一層最前面。", lv_outline: "總綱", lv_major: "大項", lv_minor: "小項", lv_task: "任務", lv_subtask: "子任務", up: "上移", down: "下移", defer: "先不做", reason_lab: "原因(可不填)", ok: "確定", cancel: "取消", running: "它正在做「{cell}」這一格,先不做會請它停在下一個能停的地方,工作夾留著。", tests_go: "確認怎麼試", tests_locked: "怎麼試已確認", too_big: "太大", shared: "共用", needs: "要先等:{list}", needs_add: "加一個要先等的", needs_off: "拿掉", aside_head: "先不做的", aside_none: "沒有先不做的。", back: "加回來", why_all: "任務都先不做", back_below: "下面都先不做了;加回下面任一項,它就跟著回來", why_with: "加回任務帶回上層", by_flow: "自動", total: "要做 {n} 個任務,預計 {t};先不做 {m} 個,共 {u}", min: "{n} 分鐘", hr: "{h} 小時 {m} 分", finger: "請在跳出的確認窗按指紋。", denied: "沒有確認,怎麼試沒鎖。", nowin: "這台電腦叫不出確認窗,不能確認怎麼試。", changed: "怎麼試變了,已重讀,請再看一次。", locked: "這一項的怎麼試已確認,AI 不能改。", e_read: "讀不到拆解,稍後回到這一頁再看。", e_act: "沒做成,再按一次。", e_net: "連不上,再按一次(同一件事不會做兩次)。", e_page: "這個頁面不能做這件事,請用 AIB 內建的頁面。", e_stale: "別處先改了,已重讀。", e_member: "這位不在討論裡。", e_across: "只能在同一層裡換順序。", e_last: "至少要留一個大項。", e_parent: "上一層也先不做了,請先把上一層加回來。", e_cycle: "這樣會互相等,不能加。", e_bad: "不能等自己、上一層或下一層。", e_reason: "原因最多 200 字。", e_outdated: "草稿改過了，要等 AI 照新的草稿重新拆好。", doing: "送出了，稍等一下…", b_ask: "請它拆", b_asked: "已請它拆。", b_cannot: "這位 AI 沒有交拆解的工具，等下去也不會拆好。請在上面換一位。", b_no_tool: "（不能拆）" },
    'en': { head: "Breakdown", none: "Once the draft is confirmed, the AI breaking it down splits it into an outline, major items, small items and tasks.", breaker: "Breaking it down: {who}", breaker_set: "Let this one break it down", not_member: "This one is not in the talk, so it cannot read your own words while breaking it down.", again: "Break it down again", again_sure: "Breaking it down again clears the {d} items you set aside, the {n} waits you added and the order you changed. Break it down again?", asked: "Asked to break it down again.", started: "A task has started, so it is not broken down again.", skipped: "{n} not broken down, because:", hint: "Shared groundwork was put first in its layer.", lv_outline: "Outline", lv_major: "Major item", lv_minor: "Small item", lv_task: "Task", lv_subtask: "Subtask", up: "Move up", down: "Move down", defer: "Not now", reason_lab: "Reason (optional)", ok: "OK", cancel: "Cancel", running: "It is working on “{cell}”; Not now asks it to stop at the next place it can, and keeps its work folder.", tests_go: "Confirm how to test", tests_locked: "How to test confirmed", too_big: "Too big", shared: "Shared", needs: "Waits for: {list}", needs_add: "Add one to wait for", needs_off: "Remove", aside_head: "Not now", aside_none: "Nothing is set aside.", back: "Bring back", why_all: "All its tasks are set aside", back_below: "Everything under it is set aside; bring any one back and this comes back with it", why_with: "Brought back with a task", by_flow: "Automatic", total: "{n} tasks to do, about {t}; {m} set aside, {u} in all", min: "{n} min", hr: "{h} h {m} min", finger: "Confirm with your fingerprint in the window that opened.", denied: "Not confirmed; how to test is not locked.", nowin: "This computer cannot show the confirm window, so how to test cannot be confirmed.", changed: "How to test changed; it was read again, look once more.", locked: "How to test of this item is confirmed; the AI cannot change it.", e_read: "The breakdown could not be read; come back to this page later.", e_act: "That did not go through; press again.", e_net: "Cannot connect; press again (it will not be done twice).", e_page: "This page cannot do that; use the page built into AIB.", e_stale: "It was changed elsewhere first; read again.", e_member: "That AI is not in the talk.", e_across: "Order changes within the same layer only.", e_last: "At least one major item stays.", e_parent: "The item above is set aside too; bring that one back first.", e_cycle: "They would wait for each other; not added.", e_bad: "An item does not wait for itself or an item above or under it.", e_reason: "The reason is at most 200 characters.", e_outdated: "The draft changed; wait until the AI has broken it down again from the new one.", doing: "Sent; one moment…", b_ask: "Ask it to break it down", b_asked: "It has been asked to break it down.", b_cannot: "This AI has no tool to hand a breakdown in with, so none will come. Choose another one above.", b_no_tool: " (cannot break it down)" },
    'ja': { head: "分解", none: "下書きが確認されると、分解を担当する AI が総綱・大項目・小項目・タスクに分けます。", breaker: "分解の担当:{who}", breaker_set: "この AI に分解を任せる", not_member: "この AI は話し合いにいないため、分解するときにあなたの言葉を読めません。", again: "分解し直す", again_sure: "分解し直すと、後回しにした {d} 件、追加した先に待つ {n} 件、変えた順番は消えます。分解し直しますか?", asked: "分解し直しを頼みました。", started: "タスクが始まっているため、分解し直せません。", skipped: "{n} 件は分解されていません。理由:", hint: "共通の土台は同じ層のいちばん前に並べました。", lv_outline: "総綱", lv_major: "大項目", lv_minor: "小項目", lv_task: "タスク", lv_subtask: "サブタスク", up: "上へ", down: "下へ", defer: "後回し", reason_lab: "理由(空でも可)", ok: "決定", cancel: "取消", running: "「{cell}」を作業中です。後回しにすると、次に止められるところで止めるよう頼みます。作業フォルダは残ります。", tests_go: "試し方を確認", tests_locked: "試し方は確認済み", too_big: "大きすぎ", shared: "共通", needs: "先に待つ:{list}", needs_add: "先に待つものを追加", needs_off: "外す", aside_head: "後回しのもの", aside_none: "後回しのものはありません。", back: "戻す", why_all: "タスクがすべて後回し", back_below: "この下はすべて後回しです。どれか 1 つを戻すと、これも一緒に戻ります", why_with: "タスクを戻したので上も戻した", by_flow: "自動", total: "タスク {n} 件、約 {t};後回し {m} 件、計 {u}", min: "{n} 分", hr: "{h} 時間 {m} 分", finger: "開いた確認ウィンドウで指紋を押してください。", denied: "確認されなかったため、試し方はロックされていません。", nowin: "このコンピューターでは確認ウィンドウを出せないため、試し方を確認できません。", changed: "試し方が変わりました。読み直したのでもう一度見てください。", locked: "この項目の試し方は確認済みで、AI は変えられません。", e_read: "分解を読めませんでした。あとでこのページに戻ってください。", e_act: "できませんでした。もう一度押してください。", e_net: "接続できません。もう一度押してください(二重には行われません)。", e_page: "このページではできません。AIB に内蔵のページを使ってください。", e_stale: "別の場所で先に変更されました。読み直しました。", e_member: "その AI は話し合いにいません。", e_across: "順番は同じ層の中だけで変えられます。", e_last: "大項目は少なくとも 1 つ残します。", e_parent: "上の項目も後回しになっています。先に上を戻してください。", e_cycle: "お互いを待つことになるため追加できません。", e_bad: "自分自身や上・下の項目は待てません。", e_reason: "理由は 200 文字までです。", e_outdated: "下書きが変わりました。AI が新しい下書きから分解し直すまで待ってください。", doing: "送りました。少しお待ちください…", b_ask: "分解を頼む", b_asked: "分解を頼みました。", b_cannot: "この AI には分解を提出する道具がないため、待っても分解は届きません。上で別の AI を選んでください。", b_no_tool: "（分解できません）" },
    'ko': { head: "분해", none: "초안이 확인되면 분해를 맡은 AI가 총강·큰 항목·작은 항목·작업으로 나눕니다.", breaker: "분해 담당: {who}", breaker_set: "이 AI에게 분해 맡기기", not_member: "이 AI는 논의에 없어서 분해할 때 내가 한 말을 읽지 못합니다.", again: "다시 분해", again_sure: "다시 분해하면 나중에 하기로 한 {d}개, 추가한 먼저 기다림 {n}개, 바꾼 순서가 지워집니다. 다시 분해할까요?", asked: "다시 분해해 달라고 했습니다.", started: "이미 시작된 작업이 있어 다시 분해할 수 없습니다.", skipped: "{n}건은 분해되지 않았습니다. 이유:", hint: "공통 바탕은 같은 층 맨 앞에 두었습니다.", lv_outline: "총강", lv_major: "큰 항목", lv_minor: "작은 항목", lv_task: "작업", lv_subtask: "하위 작업", up: "위로", down: "아래로", defer: "나중에", reason_lab: "이유(비워도 됨)", ok: "확인", cancel: "취소", running: "「{cell}」 단계를 하는 중입니다. 나중에 하기로 하면 다음에 멈출 수 있는 곳에서 멈추라고 하고, 작업 폴더는 남깁니다.", tests_go: "시험 방법 확인", tests_locked: "시험 방법 확인됨", too_big: "너무 큼", shared: "공통", needs: "먼저 기다림: {list}", needs_add: "먼저 기다릴 것 추가", needs_off: "빼기", aside_head: "나중에 할 것", aside_none: "나중에 할 것이 없습니다.", back: "되돌리기", why_all: "작업이 모두 나중에", back_below: "아래 항목을 모두 나중에 하기로 했습니다. 하나를 되돌리면 이것도 함께 돌아옵니다", why_with: "작업을 되돌리며 위도 되돌림", by_flow: "자동", total: "할 작업 {n}개, 약 {t}; 나중에 {m}개, 모두 {u}", min: "{n}분", hr: "{h}시간 {m}분", finger: "열린 확인 창에서 지문을 누르세요.", denied: "확인되지 않아 시험 방법이 잠기지 않았습니다.", nowin: "이 컴퓨터에서는 확인 창을 띄울 수 없어 시험 방법을 확인할 수 없습니다.", changed: "시험 방법이 바뀌어 다시 읽었습니다. 한 번 더 보세요.", locked: "이 항목의 시험 방법은 확인되어 AI가 바꿀 수 없습니다.", e_read: "분해를 읽지 못했습니다. 나중에 이 페이지로 돌아오세요.", e_act: "되지 않았습니다. 다시 누르세요.", e_net: "연결할 수 없습니다. 다시 누르세요(두 번 처리되지 않습니다).", e_page: "이 페이지에서는 할 수 없습니다. AIB 내장 페이지를 쓰세요.", e_stale: "다른 곳에서 먼저 바뀌어 다시 읽었습니다.", e_member: "그 AI는 논의에 없습니다.", e_across: "순서는 같은 층 안에서만 바꿀 수 있습니다.", e_last: "큰 항목은 적어도 하나 남겨야 합니다.", e_parent: "위 항목도 나중에 하기로 했습니다. 먼저 위를 되돌리세요.", e_cycle: "서로 기다리게 되어 추가할 수 없습니다.", e_bad: "자기 자신이나 위·아래 항목은 기다릴 수 없습니다.", e_reason: "이유는 200자까지입니다.", e_outdated: "초안이 바뀌었습니다. AI가 새 초안으로 다시 나눌 때까지 기다리세요.", doing: "보냈습니다. 잠시만 기다리세요…", b_ask: "분해 요청하기", b_asked: "분해를 요청했습니다.", b_cannot: "이 AI에는 분해를 제출할 도구가 없어 기다려도 분해가 오지 않습니다. 위에서 다른 AI를 고르세요.", b_no_tool: " (분해할 수 없음)" },
  };
  const lang = (() => { try { const v = localStorage.getItem('aib.ws.lang'); if (/^(zh-TW|en|ja|ko)$/.test(v)) return v; } catch (e) { /* 讀不到就看瀏覽器 */ } const l = String((navigator.languages && navigator.languages[0]) || navigator.language || '').toLowerCase(); return /^zh/.test(l) ? 'zh-TW' : /^ja/.test(l) ? 'ja' : /^ko/.test(l) ? 'ko' : /^en/.test(l) ? 'en' : 'zh-TW'; })();
  const W = W_ALL[lang];
  const $ = (id) => document.getElementById(id);
  const fill = (t, o) => String(t).replace(/\{(\w+)\}/g, (m, k) => (k in o ? String(o[k]) : m));
  const fmtAt = (s) => { const d = new Date(String(s || '')); if (!s || isNaN(d)) return ''; try { return d.toLocaleString(lang, { dateStyle: 'medium', timeStyle: 'short' }); } catch (e) { return d.toLocaleString(); } };
  const fmtMin = (n) => { const v = Math.max(0, Number(n) || 0); return v < 60 ? fill(W.min, { n: v }) : fill(W.hr, { h: Math.floor(v / 60), m: v % 60 }); };
  const newKey = () => {
    if (crypto.randomUUID) return crypto.randomUUID();
    const b = new Uint8Array(16); crypto.getRandomValues(b);
    return Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');
  };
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

  // 一個打開的專案的拆解
  const S = { id: '', got: null, seats: [], busy: false, again: false, pending: null, acting: false, wait: null, ask: null, drag: null, focus: '', againAsk: false, rev: 0, chased: 0, ime: null, due: false };
  function say(text, good) { const m = $('dfSplitMsg'); m.textContent = text; m.className = 'dfmsg' + (good ? ' ok' : ''); m.hidden = !text; }
  const LV = { outline: 'lv_outline', major: 'lv_major', minor: 'lv_minor', task: 'lv_task', subtask: 'lv_subtask' }; // AIB 說的那一層,不看 level(自己加的樹只有三層)
  const seatName = (k) => { const id = String(k || '').replace(/^seat:/, ''); const s = S.seats.find((x) => x.seat_id === id); return s ? window.dfSeat(s, true) || id : id; };

  async function load() {
    if (document.hidden || !S.id) return; // 藏起來不讀不畫
    if (S.busy) { S.again = true; return; }
    S.busy = true;
    const of = S.id;
    try {
      const r = await call('GET', '/api/v1/dev-flow/projects/' + encodeURIComponent(of) + '/breakdown');
      if (of !== S.id) return; // 讀的時候換了專案:那一個自己會再讀
      if (!r.ok || !r.body || !Array.isArray(r.body.items)) { say(W.e_read); return; }
      const s = await call('GET', '/api/v1/seats');
      S.seats = s.ok && Array.isArray(s.body.seats) ? s.body.seats.filter((x) => x && typeof x.seat_id === 'string' && x.state !== 'archived') : [];
      if (of !== S.id) return;
      S.got = r.body;
      draw();
      if (S.got.tree_rev < S.rev && S.chased !== S.rev) { S.chased = S.rev; S.again = true; } // 讀的時候樹又變了:同一個版次最多補讀一次;那一次讀不到就不再補,畫面有說,等下一次樹變了或回到前景
    } finally {
      S.busy = false;
      if (S.again) { S.again = false; load(); }
    }
  }

  // 一次動作:每次新鑰匙;連不上之後同一件事再按,送同一把
  const WHY = { revision_mismatch: 'e_stale', breaker_not_member: 'e_member', breaker_cannot_break: 'b_cannot', move_across_parents: 'e_across', breakdown_outdated: 'e_outdated', last_major: 'e_last', parent_deferred: 'e_parent', needs_cycle: 'e_cycle', needs_bad: 'e_bad', already_started: 'started', how_to_test_changed: 'changed', how_to_test_locked: 'locked', owner_check_unavailable: 'nowin', denied: 'denied', expired: 'denied', pair_touch_busy: 'denied', pair_touch_cooling: 'denied', pair_touch_limited: 'denied', page_only: 'e_page' };
  async function send(body, done) {
    if (S.acting) return null;
    const sig = JSON.stringify(body);
    const key = S.pending && S.pending.sig === sig ? S.pending.key : newKey();
    S.pending = { sig, key };
    S.acting = true; say(W.doing, true); // 按下去就說收到了:等的那幾秒不讓人以為沒按到
    let r;
    try { r = await call('POST', '/api/v1/act', Object.assign({}, body, { idem_key: key })); } finally { S.acting = false; say(''); }
    if (r.code === 'offline') { say(W.e_net); return null; } // 不確定做了沒:留著同一把鑰匙
    if (r.status === 202 && typeof r.body.ticket === 'string') return Object.assign(r, { key });
    S.pending = null;
    if (r.status === 409 && r.code === 'item_running') return r; // 正在做:出確認列,什麼都沒寫
    if (r.ok) { say(''); if (done) done(r.body); load(); document.dispatchEvent(new CustomEvent('dfw:did')); return r; }
    const w = Object.prototype.hasOwnProperty.call(WHY, r.code) ? WHY[r.code] : r.status === 403 ? 'e_page' : 'e_act';
    say(W[w]);
    if (['revision_mismatch', 'how_to_test_changed', 'breakdown_outdated'].includes(r.code)) load();
    return null;
  }

  // ── 調順序:只在同一個上層裡;位置是 AIB 那邊同一個上層底下的第幾個(先不做的也算在內)──
  const items = () => (S.got && Array.isArray(S.got.items) ? S.got.items : []);
  const sibsOf = (parent) => items().filter((x) => (x.parent || null) === (parent || null));
  const isOut = (it) => { let at = it, n = 0; while (at && n < 6) { if (at.deferred) return true; const p = at.parent; at = p ? items().find((x) => x.id === p) : null; n++; } return false; };
  function moveTo(it, target) {
    const all = sibsOf(it.parent), position = all.findIndex((x) => x.id === target.id) + 1;
    if (position < 1 || target.id === it.id) return;
    S.focus = it.id;
    send({ type: 'dev_flow_item_move', item: it.id, parent: it.parent || null, position, tree_rev: S.got.tree_rev });
  }
  function step(it, d) {
    const shown = sibsOf(it.parent).filter((x) => !isOut(x)), i = shown.findIndex((x) => x.id === it.id);
    const t = shown[i + d];
    if (t) moveTo(it, t);
  }

  // ── 先不做 / 加回來 ──
  async function deferNow(it, first, asked) { // first:第一次送的那一份;asked:問的那一次,確定時照 first 送,不重讀現在的樹(afb95 3.3.9 r1 L2)
    const mine = S.ask, body = asked ? Object.assign({}, first, { running_ok: true, running_seen: window.dfRun.seen(asked) }) : first;
    const r = await send(body, () => { if (S.ask === mine) S.ask = null; });
    if (S.ask !== mine) return; // 等回答時按了取消、換了一項:不再問
    if (!r && asked && !S.pending) { S.ask = { id: it.id, running: null, why: first.reason || '' }; return draw(); } // 沒做成:回到打原因那一步,打好的原因還在,再按照現在的樹重新問;斷線的留著,再按送同一把鑰匙
    if (r && r.status === 409 && r.code === 'item_running') { S.ask = { id: it.id, first, running: Array.isArray(r.body.running) ? r.body.running : [] }; draw(); }
  }
  function undefer(it) { send({ type: 'dev_flow_item_undefer', item: it.id, tree_rev: S.got.tree_rev }); }
  function askRow(it) {
    const ask = S.ask;
    if (ask.running) return window.dfRun.ask(ask, { item: it.id, name: (id) => String((items().find((x) => x.id === id) || {}).name || ''), line: W.running, ok: W.ok, cancel: W.cancel, yes: () => deferNow(it, ask.first, ask), no: () => { S.ask = null; draw(); } });
    const box = el('div', 'dfask dfwhy');
    const lab = el('label', 'dflab', W.reason_lab), inp = el('input', 'dfin');
    inp.type = 'text'; inp.value = ask.why || ''; inp.id = 'dfAskWhy'; lab.htmlFor = inp.id; inp.autocomplete = 'off';
    inp.addEventListener('input', () => { ask.why = inp.value; }); // 打到一半別人讓樹重畫:字還在(18992 55e755936 N1)
    const b = el('div', 'dfbtns');
    b.appendChild(btn(W.ok, () => { const why = inp.value.trim(); if ([...why].length > 200) return say(W.e_reason); deferNow(it, Object.assign({ type: 'dev_flow_item_defer', item: it.id, tree_rev: S.got.tree_rev }, why ? { reason: why } : {})); }, 'g'));
    b.appendChild(btn(W.cancel, () => { S.ask = null; draw(); }));
    box.append(lab, inp, b);
    return box;
  }

  // ── 確認怎麼試:202 帶單 → 等 owner.answer(串流那一塊)→ approved 才帶單重送,同一把鑰匙 ──
  async function confirmTests(it) {
    const body = { type: 'dev_flow_how_to_test_confirm', item: it.id, sha256: it.tests_sha256 };
    const r = await send(body);
    if (!r || r.status !== 202) return;
    say(W.finger, true);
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
    send(again, () => say(W.locked, true));
  }

  // ── 要先等 ──
  function needsLine(it) {
    const box = el('div', 'dfneeds');
    const mine = (S.got.needs || []).filter((n) => n.item === it.id && n.active);
    if (mine.length) {
      const names = mine.map((n) => { const x = items().find((y) => y.id === n.needs); return x ? String(x.name || '') : ''; });
      box.appendChild(el('span', 'dfempty', fill(W.needs, { list: names.join('、') })));
      for (const n of mine) {
        const off = btn(W.needs_off, () => send({ type: 'dev_flow_item_needs_set', item: it.id, needs: n.needs, active: false }));
        off.dataset.of = it.id; off.dataset.needs = n.needs; // 外框帶人到這一顆(3.3.5)
        box.appendChild(off);
      }
    }
    const sel = el('select', 'dfsel');
    sel.appendChild(el('option', '', W.needs_add)).value = '';
    for (const x of items()) if (x.id !== it.id && x.level === it.level && !isOut(x)) sel.appendChild(el('option', '', String(x.name || ''))).value = x.id;
    sel.addEventListener('change', () => { if (sel.value) send({ type: 'dev_flow_item_needs_set', item: it.id, needs: sel.value, active: true }); });
    box.appendChild(sel);
    return box;
  }

  // ── 畫 ──
  function row(it, no) {
    const li = el('li', 'dfit dfsp');
    li.tabIndex = 0; li.draggable = true; li.dataset.id = it.id;
    const head = el('div', 'dfithead');
    head.appendChild(el('span', 'dfno', no));
    head.appendChild(el('span', 'dflv', W[LV[it.layer]] || ''));
    head.appendChild(el('span', 'dfnm', String(it.name || '')));
    if (it.shared_base) head.appendChild(el('span', 'dfst', W.shared));
    if (it.too_big) head.appendChild(el('span', 'dfst bad', W.too_big));
    if (it.tests_locked) head.appendChild(el('span', 'dfst', W.tests_locked));
    if (it.est_min) head.appendChild(el('span', 'dfat', fmtMin(it.est_min)));
    const came = el('span', 'dfcamec'); came.setAttribute('data-came', it.id); came.hidden = true; head.appendChild(came); // 2.4.6:字由 dev-flow-came.js 填
    li.appendChild(head);
    if (it.how_to_test) li.appendChild(el('p', 'dfbody', String(it.how_to_test)));
    const b = el('div', 'dfbtns');
    b.appendChild(btn(W.up, () => step(it, -1)));
    b.appendChild(btn(W.down, () => step(it, 1)));
    if (it.level > 1) b.appendChild(btn(W.defer, () => { S.ask = { id: it.id, running: null }; draw(); }));
    if (it.layer === 'minor' && S.got.breakdown && !it.tests_locked) b.appendChild(btn(W.tests_go, () => confirmTests(it)));
    li.appendChild(b);
    if (S.ask && S.ask.id === it.id) li.appendChild(askRow(it));
    if (it.level > 1) li.appendChild(needsLine(it));
    // 拖曳:只亮同一個上層的列;放下就是那一列的位置
    li.addEventListener('dragstart', (e) => { S.drag = it; if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move'; for (const x of document.querySelectorAll('#dfSplitTree .dfsp')) { const o = items().find((y) => y.id === x.dataset.id); if (o && o.id !== it.id && (o.parent || null) === (it.parent || null)) x.classList.add('can'); } e.stopPropagation(); });
    li.addEventListener('dragend', () => { S.drag = null; for (const x of document.querySelectorAll('#dfSplitTree .dfsp')) x.classList.remove('can', 'drop'); });
    li.addEventListener('dragover', (e) => { if (!S.drag || S.drag.id === it.id || (S.drag.parent || null) !== (it.parent || null)) return; e.preventDefault(); e.stopPropagation(); li.classList.add('drop'); });
    li.addEventListener('dragleave', () => li.classList.remove('drop'));
    li.addEventListener('drop', (e) => { if (!S.drag || (S.drag.parent || null) !== (it.parent || null)) return; e.preventDefault(); e.stopPropagation(); const d = S.drag; S.drag = null; moveTo(d, it); });
    // 鍵盤:選一列後 Alt+↑ / Alt+↓
    li.addEventListener('keydown', (e) => { if (e.target !== li || !e.altKey) return; if (e.key === 'ArrowUp') { e.preventDefault(); step(it, -1); } else if (e.key === 'ArrowDown') { e.preventDefault(); step(it, 1); } });
    return li;
  }
  function branch(parent, prefix, into) {
    const shown = sibsOf(parent).filter((x) => !isOut(x));
    shown.forEach((it, i) => {
      const no = prefix ? prefix + '.' + (i + 1) : String(i + 1);
      const li = row(it, no);
      if (sibsOf(it.id).some((x) => !isOut(x))) { const sub = el('ol', 'dftree dfsub'); branch(it.id, no, sub); li.appendChild(sub); }
      into.appendChild(li);
    });
  }
  function asideRows() {
    const ol = $('dfAside'); ol.textContent = '';
    const out = items().filter((x) => x.deferred);
    $('dfAsideNone').hidden = out.length > 0;
    // AIB 自己跟著先不做、下面還有人先不做的:沒有「加回來」,加回下面任一項它就回來(3.3.8)
    const held = (id) => out.some((x) => { if (x.deferred.who === S.got.by_flow) return false; let p = x.parent, n = 0; while (p && n < 6) { if (p === id) return true; const up = items().find((y) => y.id === p); p = up ? up.parent : null; n++; } return false; });
    for (const it of out) {
      const d = it.deferred, li = el('li', 'dfrow');
      li.appendChild(el('span', 'dflv', W[LV[it.layer]] || ''));
      li.appendChild(el('span', 'dfnm', String(it.name || '')));
      const why = d.reason === 'all_tasks_deferred' ? W.why_all : d.reason === 'back_with_task' ? W.why_with : String(d.reason || '');
      if (why) li.appendChild(el('span', 'dfat', why));
      if (d.who === S.got.by_flow) li.appendChild(el('span', 'dfst', W.by_flow));
      li.appendChild(el('span', 'dfat', fmtAt(d.at)));
      if (d.who === S.got.by_flow && held(it.id)) { li.dataset.back = it.id; li.tabIndex = -1; li.appendChild(el('span', 'dfat', W.back_below)); } // 沒有那一顆:外框帶人到這一列
      else { const back = btn(W.back, () => undefer(it)); back.dataset.back = it.id; li.appendChild(back); } // 外框帶人到這一顆
      ol.appendChild(li);
    }
  }
  // 重拆先問:新的一版是新的項目,先不做、加的要先等、調過的順序都不帶過去(18992 REVIEW 5.1 碼 L2 選 b)
  function againRow() {
    const box = $('dfAgainAsk'); box.textContent = '';
    box.hidden = !S.againAsk;
    if (!S.againAsk) return;
    const g = S.got, items = Array.isArray(g.items) ? g.items : [], needs = Array.isArray(g.needs) ? g.needs : [];
    const d = items.filter((it) => it.deferred && it.deferred.who !== g.by_flow).length;
    const last = {};
    for (const x of needs) last[x.item + ' ' + x.needs] = x;
    const n = Object.values(last).filter((x) => x.active && !String(x.who || '').startsWith('seat:')).length;
    box.appendChild(el('p', 'dfempty', fill(W.again_sure, { d, n })));
    const b = el('div', 'dfbtns');
    b.appendChild(btn(W.ok, () => { S.againAsk = false; draw(); send({ type: 'dev_flow_breakdown_ask', project: S.id }, () => say(W.asked, true)); }, 'g'));
    b.appendChild(btn(W.cancel, () => { S.againAsk = false; draw(); }));
    box.appendChild(b);
  }
  // 重畫前記住焦點,畫完放回同一列同一顆(不在了就放那一列);打原因的那一格連游標一起。焦點在別處(卡片、樹)就不動它
  function keep(tree) {
    const now = document.activeElement, loose = !now || now === document.body, mine = !loose && tree.contains(now), goes = S.focus;
    const li = mine ? now.closest('[data-id]') : null, id = li ? li.dataset.id : '', caret = mine && now.id === 'dfAskWhy' ? [now.selectionStart, now.selectionEnd] : null;
    const name = (x) => [x.tagName, x.id, x.dataset.needs || '', x.tagName === 'SELECT' ? '' : x.textContent].join(' '), was = mine ? name(now) : '';
    S.focus = ''; // 搬過的那一列只放一次(afb95 0f6ba4991 L2)
    return () => {
      const at = goes && (loose || mine) ? goes : id;
      const row = at ? tree.querySelector('[data-id="' + CSS.escape(at) + '"]') : null;
      if (!row) return;
      const to = at === id && now !== li && !goes ? Array.from(row.querySelectorAll('button, select, input')).find((x) => x.closest('[data-id]') === row && name(x) === was) : null;
      (to || row).focus();
      if (to && caret) to.setSelectionRange(caret[0], caret[1]);
    };
  }
  // 中文、日文、韓文組字到一半不重畫,組完再畫(同 dev-flow.js)
  const composing = () => !!S.ime && S.ime.isConnected && document.activeElement === S.ime;
  document.addEventListener('compositionstart', (ev) => { S.ime = ev.target && ev.target.id === 'dfAskWhy' ? ev.target : null; });
  document.addEventListener('compositionend', () => { S.ime = null; if (S.due) { S.due = false; setTimeout(draw, 0); } });
  function draw() {
    if (composing()) { S.due = true; return; }
    const g = S.got;
    $('dfSplit').hidden = !S.id || !g;
    if (!g) return;
    const bd = g.breakdown;
    $('dfSplitNone').hidden = !!bd;
    $('dfSplitNone').textContent = W.none;
    // 負責拆解的 AI:預設收整理的那位;換人只能選討論裡的(不在裡面的 AIB 會擋)
    const br = g.breaker;
    $('dfBreaker').textContent = br ? fill(W.breaker, { who: seatName(br.seat) }) : '';
    // 拆不了的(沒有交拆解的工具)說在前面:不換人,這一站不會有東西來
    const cannot = !!br && br.can === false;
    $('dfBreakerOut').textContent = cannot ? W.b_cannot : W.not_member;
    $('dfBreakerOut').hidden = !br || (br.member !== false && !cannot);
    // 選單停在現在負責的那一位;真的動手選過的才留著選的(不記得的話,清單第一位看起來像已經換了)
    const sel = $('dfBreakerSel'), now = br ? String(br.seat).replace(/^seat:/, '') : '';
    const chosen = sel.dataset.of === S.id && sel.dataset.now !== sel.value ? sel.value : ''; sel.textContent = ''; sel.dataset.of = S.id;
    const may = Array.isArray(g.can_break) ? g.can_break : null; // 讀不到是 null:不說誰不行
    for (const s of S.seats) { const o = el('option', '', (window.dfSeat(s, true) || s.seat_id) + (may && !may.includes(s.seat_id) ? W.b_no_tool : '')); o.value = s.seat_id; o.disabled = !!may && !may.includes(s.seat_id); sel.appendChild(o); }
    sel.value = [chosen, now].find((x) => x && S.seats.some((s) => s.seat_id === x)) || '';
    sel.dataset.now = S.seats.some((s) => s.seat_id === now) ? now : sel.value;
    $('dfBreakerLine').hidden = !br;
    // 草稿確認了、還沒有拆解(或拆的是舊草稿):信沒到、它沒交都可以再請一次;沒有東西會被清掉,不用再問
    $('dfSplitAgain').textContent = g.to_break ? W.b_ask : W.again;
    $('dfSplitAgain').hidden = !!g.started || (!bd && !g.to_break);
    if (!bd || g.started) S.againAsk = false;
    againRow();
    $('dfSplitStarted').hidden = !g.started;
    const skipped = bd && Array.isArray(bd.rows_skipped) ? bd.rows_skipped : [];
    $('dfSkipped').hidden = !skipped.length;
    $('dfSkippedHead').textContent = fill(W.skipped, { n: skipped.length });
    const sk = $('dfSkippedRows'); sk.textContent = '';
    for (const s of skipped) sk.appendChild(el('li', 'dfempty', String(s.why || '')));
    $('dfHint').hidden = !(bd && Array.isArray(bd.order_hint) && bd.order_hint.length);
    const tree = $('dfSplitTree'), back = window.dfRun.hold(S.ask && S.ask.running ? S.ask : null, () => tree.querySelector('.dfrun')), held = keep(tree); tree.textContent = '';
    branch(null, '', tree);
    asideRows();
    const t = g.totals || {};
    $('dfTotals').textContent = fill(W.total, { n: t.tasks || 0, t: fmtMin(t.minutes), m: t.deferred || 0, u: fmtMin(t.deferred_minutes) });
    held();
    back(); // 確認列的焦點最後放
  }

  // ── dev-flow.js 轉來的:打開、關上一個專案,串流的每一塊 ──
  document.addEventListener('dfw:open', (ev) => {
    S.id = String((ev.detail && ev.detail.id) || ''); S.got = null; S.pending = null; S.wait = null; S.ask = null; S.focus = ''; S.againAsk = false; S.rev = 0; S.chased = 0; S.ime = null; S.due = false;
    say(''); $('dfSplit').hidden = true;
    load();
  });
  // 樹在別的地方變了(樹上、卡片裡按先不做、加回來):版次比手上的新才重讀
  document.addEventListener('dfw:items', (ev) => {
    const d = ev.detail || {};
    if (!S.id || d.project !== S.id) return; // 別的專案的版次不算
    S.rev = Number(d.rev) || 0;
    if (!S.busy && (!S.got || S.got.tree_rev < S.rev)) load();
  });
  document.addEventListener('dfw:close', () => { S.id = ''; S.got = null; S.wait = null; S.ask = null; S.againAsk = false; $('dfSplit').hidden = true; });
  document.addEventListener('dfw:event', (ev) => {
    const blk = String(ev.detail || '');
    if (!S.id || !/^data:/m.test(blk)) return;
    ownerSaid(blk);
    if (EV_READ.some((t) => blk.includes('"type":"' + t + '"'))) load();
  });
  document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });

  $('dfSplitHead').textContent = W.head;
  $('dfBreakerGo').textContent = W.breaker_set;
  $('dfBreakerOut').textContent = W.not_member;
  $('dfSplitAgain').textContent = W.again;
  $('dfSplitStarted').textContent = W.started;
  $('dfHint').textContent = W.hint;
  $('dfAsideHead').textContent = W.aside_head;
  $('dfAsideNone').textContent = W.aside_none;
  $('dfBreakerGo').addEventListener('click', () => { const seat = $('dfBreakerSel').value; if (seat) send({ type: 'dev_flow_breaker_set', project: S.id, seat }); });
  $('dfSplitAgain').addEventListener('click', () => {
    if (S.got && !S.got.breakdown) { send({ type: 'dev_flow_breakdown_ask', project: S.id }, () => say(W.b_asked, true)); return; } // 還沒拆過:沒有東西會被清掉,不用再問
    S.againAsk = true; draw();
  });
})();
