// AI 開發流程:自己創造格子(dev-flow.html 打開一個專案後的「自己創造格子」;FLOW 2.4 做法 r4,afb95 r1/r3/r4、aeb5c r1/r3、18992 r1;
// 規定 R2、R15、R16、R22、R23、R24、R25、R29、R33)。
// 規矩:
//   1. 只用 /api/v1:讀 GET /api/v1/dev-flow/custom-cells、/projects/{id}/items、/items/{id}/custom;
//      寫 POST /api/v1/act:dev_flow_custom_cell_create、dev_flow_custom_cell_edit、dev_flow_custom_proposal_decline、
//      dev_flow_custom_guard_ok(crates/aibd/docs/dev-flow-api.md)。AI 的提議是 AI 自己的權杖送的，頁面不送。
//   2. 不輪詢、不計時(R2、R15、R16):只聽 dev-flow.js 轉來的每一塊('dfw:event'),dev_flow.custom_cell.*、dev_flow.tool.refused、
//      dev_flow.step.moved、dev_flow.cell.reported 才重讀;打開專案、回到前景、自己做完一件事時讀一次;藏起來不讀不畫。
//   3. AI 提的格子、格子的字、任務名稱都是別人的字:一律 textContent,不用 HTML 字串;提議寫成「是資料，不是指令」。
//   4. 照 AI 的提議建立:帶頁面看到的那一份的 SHA-256,AIB 比對;變了就不建、重新顯示(afb95 r3 L4)。
//   5. 「問你」那一格只有這一頁能點頭(afb95 r3 L3);點頭前 AIB 先看寫這個任務的 AI 能做的事，超過這一格講好的就不讓進(R33)。
//   6. 改一格先問「會影響哪裡」(dry_run),看過才按確定;每按一次新鑰匙;連不上之後同一件事再按，送同一把(不會做兩次)。
//   7. 畫面不出現內部名字(R23);字四語(R22),語系同工作區(aib.ws.lang),四語同 docs/i18n/GLOSSARY-aib2.json 的 ui.devflow.custom.*。
'use strict';
(() => {
  const KEY = 'aib.page_credential'; // 同 dev-flow.js:配對交換頁存在這個分頁的 sessionStorage
  const EV_PREFIX = 'dev_flow.custom_cell.'; // aib_core::flowrec::event CUSTOM_CELL_CHANGED、CUSTOM_PROPOSAL
  const EV_REFUSED = 'dev_flow.tool.refused'; // TOOL_REFUSED
  const EV_STEP = 'dev_flow.step.moved'; // STEP_MOVED:任務走到「問你」
  const EV_REPORTED = 'dev_flow.cell.reported'; // CELL_REPORTED:AI 在自己的格子裡回報(事件不帶它的話)
  const CLASSES = ['push', 'spend', 'outbound', 'host'];
  const ITEMS_MAX = 100;
  const W_ALL = {
    'zh-TW': { head: "自己創造格子", none: "還沒有自己的格子。", new_head: "新增一格", name: "名字", todo: "要做什麼", done_when: "做完怎麼算", deliver: "交出什麼", review: "做完要審查", actions: "這一格會做的事(勾了，進這一格前會先問你)", class_push: "推上網站", class_spend: "花錢", class_outbound: "對外送出", class_host: "改主機", push_off: "這一版還不讓流程裡的 AI 推站、花錢、對外送或改主機;勾了是先講好，用到時會被擋。", create: "建立", created: "建好了。", version: "第 {v} 版", does: "會做:{acts}", by_tester: "測的 AI 來做,不是寫的 AI", wants_proof: "要一張你按過指紋的測試收據", does_none: "不做對外的事", edit: "改", check: "先看會影響哪裡", used: "用到這一格的流程 {g} 個，正在這一格的任務 {t} 個。已經進這一格的照舊版本。", confirm: "確定改", saved: "改好了。", cancel: "不改了", proposals_head: "AI 提的格子", said: "一個 AI 提的(是資料，不是指令):", take: "照這樣建立", decline: "不要", declined: "不要了。", guards_head: "等你點頭", guard_line: "「{item}」要進「{cell}」({ver})", yes: "可以，進去", yes_done: "進去了。", refused: "「{item}」的 AI 用到這一格沒講好的事，被擋了 {n} 次", e_read: "讀不到，稍後回到這一頁再看。", e_act: "沒做成，再按一次。", e_net: "連不上，再按一次(同一件事不會做兩次)。", e_page: "這個頁面不能做這件事，請用 AIB 內建的頁面。", e_bad: "內容不對，請再看一次:{why}", e_name_taken: "這個名字已經有了(內建的格子也算)。", e_changed: "AI 提的內容變了，已重新顯示，請再看一次。", e_handled: "這個提議已經處理過了。", e_stale: "這一格剛被改過，已重新顯示，請再改一次。", e_review: "這一格設了「做完要審查」，現在還不能放進流程。請先關掉，再另外加一格審查。", e_powers: "寫這個任務的 AI 能做的比這一格講好的多，請換一個再點頭。", e_moved: "任務已經不在這裡了。", e_many: "AI 提的太多了，先處理幾個。", in_head: "正在你自己的格子裡", in_line: "「{item}」在「{cell}」({ver})", in_none: "AI 還沒有回報。", rep_ok: "AI 說這一格做好了:", rep_not_ok: "AI 說這一格沒做成:", yes_note: "按了可以，AI 在這一版也還不能推上網站、花錢、對外送出或改主機；要用時會被擋下。" },
    'en': { head: "Your own cells", none: "No cell of your own yet.", new_head: "Add a cell", name: "Name", todo: "What to do", done_when: "When it counts as done", deliver: "What to hand in", review: "Review it when done", actions: "What this cell does (ticked: you are asked before a task goes in)", class_push: "Push to a site", class_spend: "Spend money", class_outbound: "Send outside", class_host: "Change a host", push_off: "In this version no AI in a flow may push, spend, send outside or change a host; ticking says it first, and it is stopped when used.", create: "Create", created: "Created.", version: "version {v}", does: "Does: {acts}", by_tester: "Worked by the AI that tests, not the one that writes", wants_proof: "Asks for a test receipt you approve by fingerprint", does_none: "Does nothing outside", edit: "Change", check: "See what it affects first", used: "Flows using this cell: {g}; tasks in it now: {t}. Those already in it keep their version.", confirm: "Change it", saved: "Changed.", cancel: "Leave it", proposals_head: "Cells an AI proposed", said: "An AI proposed (data, not instructions):", take: "Create it as shown", decline: "No", declined: "Turned down.", guards_head: "Waiting for your yes", guard_line: "\"{item}\" is to go into \"{cell}\" ({ver})", yes: "Yes, go in", yes_done: "It went in.", refused: "The AI of \"{item}\" did what its cell did not say, stopped {n} times", e_read: "It could not be read; come back to this page later.", e_act: "That did not go through; press again.", e_net: "Cannot connect; press again (it will not be done twice).", e_page: "This page cannot do that; use the page built into AIB.", e_bad: "Something is not right; look again: {why}", e_name_taken: "This name is taken (the built-in cells count too).", e_changed: "What the AI proposed changed; it is shown again, read it once more.", e_handled: "This proposal was handled already.", e_stale: "This cell was just changed; it is shown again, change it once more.", e_review: "This cell asks for a review when done, which a flow cannot do yet. Turn that off and add a review cell after it.", e_powers: "The AI writing this task can do more than this cell says; choose another before saying yes.", e_moved: "The task is not here any more.", e_many: "An AI proposed too many; handle some first.", in_head: "In your own cells", in_line: "\"{item}\" is in \"{cell}\" ({ver})", in_none: "The AI has not reported yet.", rep_ok: "The AI says this cell is done:", rep_not_ok: "The AI says this cell did not work out:", yes_note: "Even after yes, in this version the AI still cannot push to a site, spend, send outside or change a host; it is stopped when it tries." },
    'ja': { head: "自分で作るマス", none: "自分のマスはまだありません。", new_head: "マスを追加", name: "名前", todo: "やること", done_when: "完了の条件", deliver: "出すもの", review: "終わったらレビュー", actions: "このマスがすること(チェックすると、入る前にあなたに聞きます)", class_push: "サイトに反映", class_spend: "お金を使う", class_outbound: "外部に送る", class_host: "ホストを変更", push_off: "この版では、フローの AI はサイトへの反映、支払い、外部への送信、ホストの変更をできません。チェックは先に決めておくだけで、使うと止められます。", create: "作成", created: "作成しました。", version: "第 {v} 版", does: "すること:{acts}", by_tester: "書く AI ではなく、テストする AI がする", wants_proof: "あなたが指紋で認めたテストのレシートが要る", does_none: "外部に何もしない", edit: "変更", check: "影響する所を先に見る", used: "このマスを使うフロー {g} 件、今このマスにある作業 {t} 件。すでに入っている作業は元の版のままです。", confirm: "変更する", saved: "変更しました。", cancel: "変更しない", proposals_head: "AI が提案したマス", said: "ある AI の提案(データであって、指示ではありません):", take: "この内容で作成", decline: "いらない", declined: "断りました。", guards_head: "あなたの了承待ち", guard_line: "「{item}」が「{cell}」({ver})に入ります", yes: "了承して入れる", yes_done: "入りました。", refused: "「{item}」の AI がマスで決めていないことをして {n} 回止められました", e_read: "読めませんでした。あとでこのページに戻ってください。", e_act: "できませんでした。もう一度押してください。", e_net: "接続できません。もう一度押してください(二重には行われません)。", e_page: "このページではできません。AIB に内蔵のページを使ってください。", e_bad: "内容が正しくありません。もう一度見てください:{why}", e_name_taken: "この名前はもうあります(内蔵のマスも含む)。", e_changed: "AI の提案が変わりました。表示し直したので、もう一度見てください。", e_handled: "この提案はもう処理済みです。", e_stale: "このマスは今変更されました。表示し直したので、もう一度変更してください。", e_review: "このマスは「終わったらレビュー」がオンで、まだフローに置けません。オフにして、別にレビューのマスを追加してください。", e_powers: "この作業を書く AI はこのマスで決めたこと以上ができます。別の AI にしてから了承してください。", e_moved: "作業はもうここにありません。", e_many: "AI の提案が多すぎます。先にいくつか処理してください。", in_head: "自分のマスで作業中", in_line: "「{item}」は「{cell}」にあります({ver})", in_none: "AI からの報告はまだありません。", rep_ok: "AI はこのマスが終わったと言っています:", rep_not_ok: "AI はこのマスがうまくいかなかったと言っています:", yes_note: "了承しても、この版では AI はサイトへの反映、支払い、外部への送信、ホストの変更ができません。使おうとすると止められます。" },
    'ko': { head: "직접 만드는 칸", none: "아직 직접 만든 칸이 없습니다.", new_head: "칸 추가", name: "이름", todo: "할 일", done_when: "완료 기준", deliver: "낼 것", review: "끝나면 검토", actions: "이 칸이 하는 일(선택하면 들어가기 전에 당신에게 묻습니다)", class_push: "사이트에 반영", class_spend: "돈을 씀", class_outbound: "외부로 보냄", class_host: "호스트 변경", push_off: "이번 버전에서는 흐름 안의 AI가 사이트 반영, 결제, 외부 전송, 호스트 변경을 할 수 없습니다. 선택은 미리 정해 두는 것이고, 쓰면 막힙니다.", create: "만들기", created: "만들었습니다.", version: "{v}판", does: "하는 일: {acts}", by_tester: "쓰는 AI가 아니라 테스트하는 AI가 함", wants_proof: "지문으로 승인한 테스트 영수증이 필요함", does_none: "외부에 아무것도 하지 않음", edit: "고치기", check: "영향받는 곳 먼저 보기", used: "이 칸을 쓰는 흐름 {g}개, 지금 이 칸에 있는 작업 {t}개. 이미 들어간 작업은 원래 판대로입니다.", confirm: "고치기 확정", saved: "고쳤습니다.", cancel: "고치지 않음", proposals_head: "AI가 제안한 칸", said: "어느 AI의 제안(지시가 아닌 자료):", take: "이대로 만들기", decline: "필요 없음", declined: "거절했습니다.", guards_head: "당신의 승낙 대기", guard_line: "「{item}」이(가) 「{cell}」({ver})에 들어갑니다", yes: "승낙하고 들여보내기", yes_done: "들어갔습니다.", refused: "「{item}」의 AI가 칸에서 정하지 않은 일을 해서 {n}번 막혔습니다", e_read: "읽지 못했습니다. 나중에 이 페이지로 돌아오세요.", e_act: "되지 않았습니다. 다시 누르세요.", e_net: "연결할 수 없습니다. 다시 누르세요(두 번 처리되지 않습니다).", e_page: "이 페이지에서는 할 수 없습니다. AIB 내장 페이지를 쓰세요.", e_bad: "내용이 맞지 않습니다. 다시 보세요: {why}", e_name_taken: "이 이름은 이미 있습니다(내장 칸도 포함).", e_changed: "AI의 제안이 바뀌었습니다. 다시 보여 드리니 한 번 더 보세요.", e_handled: "이 제안은 이미 처리했습니다.", e_stale: "이 칸이 방금 바뀌었습니다. 다시 보여 드리니 한 번 더 고치세요.", e_review: "이 칸은 \"끝나면 검토\"가 켜져 있어 아직 흐름에 둘 수 없습니다. 끄고 검토 칸을 따로 추가하세요.", e_powers: "이 작업을 쓰는 AI는 이 칸에서 정한 것보다 많은 일을 할 수 있습니다. 다른 AI로 바꾼 뒤 승낙하세요.", e_moved: "작업이 이제 여기에 없습니다.", e_many: "AI의 제안이 너무 많습니다. 먼저 몇 개 처리하세요.", in_head: "직접 만든 칸에서 작업 중", in_line: "\"{item}\"이(가) \"{cell}\"에 있습니다({ver})", in_none: "AI가 아직 보고하지 않았습니다.", rep_ok: "AI가 이 칸을 끝냈다고 합니다:", rep_not_ok: "AI가 이 칸을 해내지 못했다고 합니다:", yes_note: "승낙해도 이번 버전에서는 AI가 사이트 반영, 결제, 외부 전송, 호스트 변경을 할 수 없습니다. 쓰려고 하면 막힙니다." },
  };
  const lang = (() => { try { const v = localStorage.getItem('aib.ws.lang'); if (/^(zh-TW|en|ja|ko)$/.test(v)) return v; } catch (e) { /* 讀不到就看瀏覽器 */ } const l = String((navigator.languages && navigator.languages[0]) || navigator.language || '').toLowerCase(); return /^zh/.test(l) ? 'zh-TW' : /^ja/.test(l) ? 'ja' : /^ko/.test(l) ? 'ko' : /^en/.test(l) ? 'en' : 'zh-TW'; })();
  const W = W_ALL[lang];
  const $ = (id) => document.getElementById(id);
  const fill = (t, o) => String(t).replace(/\{(\w+)\}/g, (m, k) => (k in o ? String(o[k]) : m));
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
  // 類別的字:AIB 給的是字鍵(ui.devflow.custom.class_*),這裡用同一組字
  const classWord = (c) => W['class_' + c] || '';
  const keyWord = (k) => { const m = /^ui\.devflow\.custom\.(class_[a-z]+)$/.exec(String(k || '')); return m && has(W, m[1]) ? W[m[1]] : ''; };
  const actsOf = (list) => (list.length ? fill(W.does, { acts: list.join('、') }) : W.does_none);

  // 打開的專案時才畫
  const S = { id: '', got: null, items: [], stand: [], busy: false, again: false, acting: false, pending: null, dry: null, editing: '', msg: '' };
  function say(text) { S.msg = text || ''; const m = $('dfCuMsg'); m.textContent = S.msg; m.hidden = !S.msg; }
  async function load() {
    if (document.hidden || !S.id) return; // 藏起來不讀不畫
    if (S.busy) { S.again = true; return; }
    S.busy = true;
    try {
      const r = await call('GET', '/api/v1/dev-flow/custom-cells');
      const i = await call('GET', '/api/v1/dev-flow/projects/' + encodeURIComponent(S.id) + '/items');
      S.got = r.ok && Array.isArray(r.body.cells) ? r.body : null;
      if (!S.got) say(W.e_read);
      S.items = i.ok ? arr(i.body.items).slice(0, ITEMS_MAX) : [];
      const stand = [];
      for (const it of S.items) {
        const c = await call('GET', '/api/v1/dev-flow/items/' + encodeURIComponent(it.id) + '/custom');
        if (c.ok) stand.push({ item: it, got: c.body });
      }
      S.stand = stand;
      draw();
    } finally {
      S.busy = false;
      if (S.again) { S.again = false; load(); }
    }
  }

  // 一次動作:每次新鑰匙;連不上之後同一件事再按，送同一把
  const WHY = { name_taken: 'e_name_taken', proposal_changed: 'e_changed', proposal_handled: 'e_handled', revision_mismatch: 'e_stale', seat_has_undeclared_powers: 'e_powers', custom_review_not_joined: 'e_review', step_moved: 'e_moved', not_a_guard: 'e_moved', too_many_proposals: 'e_many', page_only: 'e_page', act_needs_a_paired_page: 'e_page' };
  async function send(body) {
    if (S.acting) return null;
    const sig = JSON.stringify(body);
    const key = S.pending && S.pending.sig === sig ? S.pending.key : newKey();
    S.pending = { sig, key };
    S.acting = true;
    let r;
    try { r = await call('POST', '/api/v1/act', Object.assign({}, body, { idem_key: key })); } finally { S.acting = false; }
    if (r.code === 'offline') { say(W.e_net); return null; } // 不確定做了沒:留著同一把鑰匙
    S.pending = null;
    if (r.ok) { say(''); load(); return r; }
    if (has(WHY, r.code)) say(W[WHY[r.code]]);
    else if (r.status === 400) say(fill(W.e_bad, { why: r.code }));
    else say(r.status === 403 ? W.e_page : W.e_act);
    load();
    return null;
  }

  // ── 格子的內容:表單讀出來，送 AIB 檢查(R29) ──
  function form(prefix, b) {
    const box = el('div', 'dfcuform');
    const line = (k, tag, max) => {
      const l = el('label', 'dfcnf'); l.appendChild(el('span', 'dfat', W[k]));
      const x = el(tag, 'dfin'); x.id = prefix + k; x.maxLength = max; x.value = String((b && b[k]) || '');
      if (tag === 'textarea') x.rows = 2; else x.type = 'text';
      l.appendChild(x); box.appendChild(l);
    };
    line('name', 'input', 40); line('todo', 'textarea', 2000); line('done_when', 'textarea', 500); line('deliver', 'textarea', 500);
    const rv = el('label', 'dfcnm'), rc = el('input'); rc.type = 'checkbox'; rc.id = prefix + 'review'; rc.checked = !!(b && b.review);
    rv.appendChild(rc); rv.appendChild(el('span', 'dfat', W.review)); box.appendChild(rv);
    box.appendChild(el('span', 'dfat', W.actions));
    const acts = el('div', 'dfcnms'), on = new Set(Array.isArray(b && b.actions) ? b.actions : []);
    for (const c of CLASSES) {
      const l = el('label', 'dfcnm'), x = el('input'); x.type = 'checkbox'; x.value = c; x.checked = on.has(c); x.className = prefix + 'act';
      l.appendChild(x); l.appendChild(el('span', 'dfnm', classWord(c))); acts.appendChild(l);
    }
    box.appendChild(acts);
    box.appendChild(el('p', 'dfempty', W.push_off));
    return box;
  }
  function bodyOf(prefix) {
    const v = (k) => String($(prefix + k).value || '');
    const actions = Array.from(document.querySelectorAll('.' + prefix + 'act')).filter((x) => x.checked).map((x) => x.value);
    return { name: v('name').trim(), todo: v('todo'), done_when: v('done_when'), deliver: v('deliver'), review: $(prefix + 'review').checked, actions };
  }
  // 誰做、要不要收據:這張表改不了的,改別的字時原樣帶回去(afb95 f50593369 M2),框裡也照寫
  const who = (b) => { const o = {}; for (const k of ['worker', 'proof']) if (b && typeof b[k] === 'string') o[k] = b[k]; return o; };
  function whoLines(box, b) {
    if (b.worker === 'tester') box.appendChild(el('p', 'dfat', W.by_tester));
    if (typeof b.proof === 'string' && b.proof !== 'none') box.appendChild(el('p', 'dfat', W.wants_proof));
  }
  async function create() {
    if (await send({ type: 'dev_flow_custom_cell_create', body: bodyOf('dfCuNew_') })) { say(W.created); drawNew(true); }
  }
  async function check(c) {
    const body = { type: 'dev_flow_custom_cell_edit', cell: c.id, base_version: c.version, body: Object.assign(bodyOf('dfCuEd_'), who(c.body)), dry_run: true };
    const r = await send(body);
    if (!r) return;
    const u = r.body.used_by && typeof r.body.used_by === 'object' ? r.body.used_by : {};
    S.dry = { cell: c.id, body: Object.assign({}, body, { dry_run: false }), graphs: Array.isArray(u.graphs) ? u.graphs.length : 0, tasks: Array.isArray(u.tasks) ? u.tasks.length : 0 };
    draw();
  }
  async function confirmEdit() {
    const d = S.dry;
    if (!d) return;
    if (await send(d.body)) { S.dry = null; S.editing = ''; say(W.saved); }
  }

  // ── 畫 ──
  function cellBox(c) {
    const b = c.body && typeof c.body === 'object' ? c.body : {};
    const box = el('div', 'dfcnbox');
    box.appendChild(el('p', 'dfnm', String(b.name || '') + ' · ' + fill(W.version, { v: Number(c.version) || 0 })));
    box.appendChild(el('p', 'dfbody', String(b.todo || '')));
    box.appendChild(el('p', 'dfat', actsOf((Array.isArray(b.actions) ? b.actions : []).map(classWord).filter(Boolean))));
    whoLines(box, b);
    if (S.editing !== c.id) { const e = btn(W.edit, () => { S.editing = c.id; S.dry = null; draw(); }); e.disabled = S.acting; box.appendChild(e); return box; }
    box.appendChild(form('dfCuEd_', b));
    const bs = el('div', 'dfbtns');
    if (S.dry && S.dry.cell === c.id) {
      box.appendChild(el('p', 'dfat', fill(W.used, { g: S.dry.graphs, t: S.dry.tasks })));
      const ok = btn(W.confirm, confirmEdit, 'g'); ok.disabled = S.acting; bs.appendChild(ok);
    } else {
      const ck = btn(W.check, () => check(c), 'g'); ck.disabled = S.acting; bs.appendChild(ck);
    }
    bs.appendChild(btn(W.cancel, () => { S.editing = ''; S.dry = null; draw(); }));
    box.appendChild(bs);
    return box;
  }
  function proposalBox(p) {
    const b = p.body && typeof p.body === 'object' ? p.body : {};
    const box = el('div', 'dfcnbox');
    box.appendChild(el('p', 'dfat', W.said));
    box.appendChild(el('p', 'dfnm', String(b.name || '')));
    box.appendChild(el('p', 'dfbody dfsaid', String(b.todo || '')));
    if (b.done_when) box.appendChild(el('p', 'dfbody dfsaid', W.done_when + ':' + String(b.done_when)));
    if (b.deliver) box.appendChild(el('p', 'dfbody dfsaid', W.deliver + ':' + String(b.deliver)));
    const words = (Array.isArray(p.class_keys) ? p.class_keys : []).map(keyWord).filter(Boolean);
    box.appendChild(el('p', 'dfat', actsOf(words)));
    whoLines(box, b);
    const bs = el('div', 'dfbtns');
    const take = btn(W.take, async () => { if (await send({ type: 'dev_flow_custom_cell_create', from_proposal: p.id, proposal_sha256: String(p.sha256 || '') })) say(W.created); }, 'g');
    const no = btn(W.decline, async () => { if (await send({ type: 'dev_flow_custom_proposal_decline', proposal: p.id })) say(W.declined); });
    take.disabled = no.disabled = S.acting;
    bs.appendChild(take); bs.appendChild(no); box.appendChild(bs);
    return box;
  }
  function guardBox(s) {
    const g = s.got.at_guard, c = g.cell && typeof g.cell === 'object' ? g.cell : {}, b = c.body && typeof c.body === 'object' ? c.body : {};
    const box = el('div', 'dfcnbox');
    box.appendChild(el('p', 'dfnm', fill(W.guard_line, { item: String(s.item.name || ''), cell: String(b.name || ''), ver: fill(W.version, { v: Number(c.version) || 0 }) })));
    box.appendChild(el('p', 'dfbody', String(b.todo || '')));
    box.appendChild(el('p', 'dfat', actsOf((Array.isArray(g.class_keys) ? g.class_keys : []).map(keyWord).filter(Boolean))));
    const ok = btn(W.yes, async () => { if (await send({ type: 'dev_flow_custom_guard_ok', item: s.item.id, step: String(g.step || '') })) say(W.yes_done); }, 'g');
    ok.disabled = S.acting || !g.step;
    box.appendChild(ok);
    box.appendChild(el('p', 'dfat', W.yes_note)); // afb95 N4:按之前就看得到,按了也還不能動手
    return box;
  }
  // 2.4.4 任務在自己的格子裡:走進去時的名字、版本;AI 回報的話只走 textContent,標明是 AI 說的
  function inBox(s) {
    const g = s.got.in_cell, c = g.cell && typeof g.cell === 'object' ? g.cell : {}, b = c.body && typeof c.body === 'object' ? c.body : {};
    const box = el('div', 'dfcnbox'), reps = arr(g.reports);
    box.appendChild(el('p', 'dfnm', fill(W.in_line, { item: String(s.item.name || ''), cell: String(b.name || ''), ver: fill(W.version, { v: Number(c.version) || 0 }) })));
    if (!reps.length) box.appendChild(el('p', 'dfat', W.in_none));
    for (const r of reps) {
      box.appendChild(el('p', 'dfat', r.result === 'ok' ? W.rep_ok : W.rep_not_ok));
      box.appendChild(el('p', 'dfbody dfsaid', String(r.said || '')));
    }
    return box;
  }
  function drawNew(clear) {
    const at = $('dfCuNew');
    if (clear || !at.firstChild) { at.textContent = ''; at.appendChild(form('dfCuNew_', null)); }
    $('dfCuCreate').disabled = S.acting;
  }
  // 等你點頭、正在裡面的在「開發」那一站(3.3.5),不在自己創造格子的框裡:換專案時自己清
  function clear() {
    $('dfCu').hidden = true;
    for (const id of ['dfCuGuards', 'dfCuIn']) { $(id).textContent = ''; $(id + 'Head').hidden = true; }
  }
  function draw() {
    const sec = $('dfCu'), body = $('dfCuBody'), props = $('dfCuProps'), guards = $('dfCuGuards'), ins = $('dfCuIn');
    sec.hidden = !S.id || !S.got;
    body.textContent = ''; props.textContent = ''; guards.textContent = ''; ins.textContent = '';
    if (!S.got) return clear();
    drawNew(false);
    const cells = arr(S.got.cells);
    $('dfCuNone').hidden = cells.length > 0;
    for (const c of cells) body.appendChild(cellBox(c));
    const ps = arr(S.got.proposals);
    $('dfCuPropsHead').hidden = ps.length === 0;
    for (const p of ps) props.appendChild(proposalBox(p));
    const at = S.stand.filter((s) => s.got.at_guard && typeof s.got.at_guard === 'object');
    $('dfCuGuardsHead').hidden = at.length === 0;
    for (const s of at) guards.appendChild(guardBox(s));
    const here = S.stand.filter((s) => s.got.in_cell && typeof s.got.in_cell === 'object');
    $('dfCuInHead').hidden = here.length === 0;
    for (const s of here) ins.appendChild(inBox(s));
    for (const s of S.stand) {
      const n = Number(s.got.refused && s.got.refused.times) || 0;
      if (n > 0) guards.appendChild(el('p', 'dfat', fill(W.refused, { item: String(s.item.name || ''), n })));
    }
  }

  // ── dev-flow.js 轉來的:打開、關上一個專案，串流的每一塊 ──
  document.addEventListener('dfw:open', (ev) => {
    S.id = String((ev.detail && ev.detail.id) || ''); S.got = null; S.pending = null; S.dry = null; S.editing = ''; S.stand = [];
    say(''); clear();
    load();
  });
  document.addEventListener('dfw:close', () => { S.id = ''; S.got = null; S.dry = null; S.editing = ''; S.stand = []; clear(); });
  document.addEventListener('dfw:event', (ev) => {
    const blk = String(ev.detail || '');
    if (!S.id || !/^data:/m.test(blk)) return;
    if (blk.includes('"type":"' + EV_PREFIX) || blk.includes('"type":"' + EV_REFUSED + '"') || blk.includes('"type":"' + EV_STEP + '"') || blk.includes('"type":"' + EV_REPORTED + '"')) load();
  });
  document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });

  $('dfCuCreate').addEventListener('click', create);
  for (const [id, k] of [['dfCuHead', 'head'], ['dfCuNone', 'none'], ['dfCuNewHead', 'new_head'], ['dfCuCreate', 'create'], ['dfCuPropsHead', 'proposals_head'], ['dfCuGuardsHead', 'guards_head'], ['dfCuInHead', 'in_head']]) $(id).textContent = W[k];
})();
