// r40 流程層的資料(aeb5c 12-15;DESIGN-r40-flowdata-aeb5c-1215 r1、9ad07 定的三件;b58db MAP K11 / G9)
// r40b 的流程頁開頭是 12-14 那一刻的記錄快照(const R={…},假資料);r40-flow 拆的時候換成讀這裡的 r40flow.R(39ac5 R40-0)。
// 1. 這裡把真 aibd 的 GET /api/v1/dev-flow/* 轉成 r40b 的 R 形狀(27 個鍵),只讀，用頁面憑證(sessionStorage aib.page_credential,同 r40-data.js)。
// 2. 後端沒有的只登記在 TODO 一張表，畫「—」或空的，不放假數字、不藏;補好一項刪一個鍵。
// 3. 讀兩段:load(樹、規章、專案層)之後才放 flow.js;fill(每個任務的 card、tickets)並行讀，讀完重畫。
//    flow.js 一載入就從 R 算好樹與規章(它的第 4、12、112、168 行),所以 R 要先填好再載入它;
//    flow.html 沒有自己放 flow.js 時，由這支在 load 之後依序加上 meet40.js、flow.js(r40flow.ready)。
// 4. 哪個專案:網址 ?project=dfp_…;沒給就用 GET /api/v1/dev-flow/board 排第一個的;一個都沒有就照空的形狀畫。
(function () {
  'use strict';
  // 畫面四語(r40-i18n.js,39ac5 12-17 r41):照 <html lang> 換表裡看得到的字;產生出來的檔不動
  try { const i18 = document.createElement('script'); i18.src = 'r40-i18n.js'; (document.head || document.documentElement).append(i18); } catch (e) { /* 測試的假 document 沒有 createElement */ }
  const DASH = '—';
  const TODO = {
    'flow.seg': { why: 'no_backend', say: '甲乙丙段' },
    'flow.fit': { why: 'no_backend', say: '一種規章適合哪種專案的那句話' },
    'flow.spend': { why: 'no_backend', say: '整個專案每一位 AI 花的 token 與時間(後端只有單項的)' },
    'flow.res': { why: 'no_backend', say: '這台空間、過熱、編譯機隊伍' },
    'flow.tests': { why: 'no_backend', say: '編譯與測試紀錄' },
    'flow.git': { why: 'no_backend', say: '程式提交:第一次、頭、綠的那顆、清單、次數' },
    'flow.gone': { why: 'no_backend', say: '離開多久' },
    'flow.seatline': { why: 'no_backend', say: '每一位 AI 最後說的那一句' },
    'flow.spec.file': { why: 'no_backend', say: '規格檔名(產品只有草稿版本)' },
    'flow.unit': { why: 'no_backend', say: '審查格「每幾個審一次」與幾位' },
  };
  const KEY = 'aib.page_credential';
  const tok = () => { try { return sessionStorage.getItem(KEY) || ''; } catch (e) { return ''; } };
  const pad = (n) => String(n).padStart(2, '0');
  const dt = (v) => { const t = Date.parse(v || ''); return Number.isFinite(t) ? new Date(t) : null; };
  const md = (v) => { const d = dt(v); return d ? `${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}` : ''; };
  const hm = (v) => { const d = dt(v); return d ? `${pad(d.getHours())}:${pad(d.getMinutes())}` : ''; };
  const ymdhm = (v) => { const d = dt(v); return d ? `${d.getFullYear()}-${md(v)}` : ''; };
  const code = (id) => String(id || '').replace(/^seat_/, '').slice(0, 5);
  // 站、樹、每站的狀態:共用 r40-flow-core.js(外框左欄的樹也用這一份;39ac5 12-15)
  const { word, cellName, cols, cellKeys, line, tree, stOfCard, stOfKids } = window.r40flowcore;

  // ---- 轉換(純函式，不碰網路;測試在 vm 裡用固定回答實跑) ----
  // 規章的一格 → r40b 的 k:做事 do、審 rev、你審 you、其他(自己加的格子)own
  const KIND_K = { claim: 'do', plan: 'do', code: 'do', hand_in: 'do', lookback: 'do', review_plan: 'rev', review_self: 'rev', review_other: 'rev', review_person: 'you' };
  const KIND_WHO = { review_plan: '另一個 AI', review_other: '另一個 AI', review_self: '子 AI', review_person: '你' };
  const KIND_BACK = { review_plan: 'plan', review_self: 'code', review_other: 'code', review_person: 'code' };
  const rules = (B) => { const L = []; for (const c of (B && B.cells) || []) for (const r of c.rules || []) if (r.scope === 'this') L.push([cellName(B, c), line(B, r)]); return L; };
  function flow(id, meta, B) {
    const byKind = new Map((B.cells || []).map((c) => [c.kind, c]));
    return { n: word(B.words, (meta && meta.name) || (B.rulebook && B.rulebook.name), id), fit: DASH, use: (meta && meta.minors) || 0,
      cells: (B.cells || []).map((c) => { const k = KIND_K[c.kind] || 'own', o = { n: cellName(B, c), k, d: (c.todo || []).map((l) => line(B, l)), r: (c.rules || []).filter((r) => r.scope === 'this').map((r) => line(B, r)), map: cellName(B, c) };
        if (KIND_WHO[c.kind]) { o.who = KIND_WHO[c.kind]; o.num = 1; o.unit = DASH; }
        if (KIND_BACK[c.kind] && byKind.get(KIND_BACK[c.kind])) o.back = cellName(B, byKind.get(KIND_BACK[c.kind]));
        return o; }) };
  }
  // 規章：全部的(這個專案用的那本排第一個);every = 每一格都要守的;st / back 照 cells 讀法(走過幾次、平均動手秒數 / 被退回幾次、走過幾次)
  function rb(listB, books, mine, cellsB) {
    const L = ((listB && listB.rulebooks) || []).filter((x) => !x.deleted && books[x.id]).sort((a, b) => (b.id === mine) - (a.id === mine));
    const every = [];
    for (const x of L) for (const c of books[x.id].cells || []) for (const r of c.rules || []) if (r.scope === 'every') { const t = line(books[x.id], r); if (!every.includes(t)) every.push(t); }
    const st = {}, back = {};
    for (const g of ((cellsB && cellsB.rulebooks) || [])) { const B = books[g.ruleset]; if (!B) continue; const by = new Map((B.cells || []).map((c) => [c.key, cellName(B, c)]));
      for (const c of g.cells || []) { const n = by.get(c.key) || c.key; if (c.times) st[n] = [c.times, c.timed ? Math.round((c.worked_ms || 0) / c.timed / 1000) : 0]; if (c.failed) back[n] = [c.failed, c.times || 0]; } }
    return { every, flows: L.map((x) => flow(x.id, x, books[x.id])), st, back };
  }
  const ROLE = { write: '寫程式', review: '審查' };
  const STATE = { working: '在做', waiting: '在等', waiting_back: '等 AI 動作', waiting_callback: '中斷,等你叫回', interrupted: '中斷', wait_resource: '等空間', unknown: DASH };
  const nameOf = (names, s) => names[s] || code(s);
  const seats = (seatsB, names, noOf) => ((seatsB && seatsB.seats) || []).map((x) => [nameOf(names, x.seat), (x.roles || []).map((r) => ROLE[r] || r).join('、'), noOf(x.item) || '', `${STATE[x.state] || x.state || ''}${x.since ? ' ' + hm(x.since) : ''}`.trim() || DASH]);
  function team(seatsB, names) { const by = {}; for (const x of ((seatsB && seatsB.seats) || [])) for (const r of x.roles || []) (by[r] = by[r] || []).push(x);
    return Object.entries(by).map(([r, L]) => [ROLE[r] || r, L.map((x) => nameOf(names, x.seat)).join('、'), L.map((x) => STATE[x.state] || x.state || '').filter(Boolean).join('、') || DASH]); }
  // now:照 waiting 的 kind 說真的(9ad07 定:不模仿 r40b 手寫的句子)
  const KIND_SAY = { accept: '等你驗收', agree: '等你同意估時', guard: '等你點頭', answer: '等你說對不對', merge: '等你按合回', merge_not_here: '合回合不到要用的那一席', cannot_merge: '要換一位寫的 AI', copy_off_old_folder: '要換一位寫的 AI', assign_writer: '要指定誰寫', assign_reviewers: '要指定誰審', assign_tester: '要指定誰測', receipt_owner: '等你按指紋拿收據', receipt: '收據沒來', put_aside: '先不做的任務擋住了', take_off_writer: '先不做的任務擋住了', needs_round: '要先有的繞成一圈', needs_empty: '要先有的底下沒事做', space: '等空間', usage_limit: '用量到上限', usage_80: '用量到八成', small_grown: '小項變大了', rollback_stopped: '退回停住了', council_waiting: '開會在等你', custom_proposal: 'AI 提了一格新的', draft: '等你確認草稿', summary: '等你開始', of_a_later_aib: '新版 AIB 才看得懂的事' };
  const now = (waitB, noOf) => ((waitB && waitB.waiting) || []).slice(0, 4).map((w) => `${KIND_SAY[w.kind] || w.kind}${w.item && noOf(w.item) ? ' ' + noOf(w.item) : ''}`);
  const eta = (nodes, cards) => nodes.filter((n) => n.k === '小項').map((n) => { const b = ((cards[n.id] || {}).basics) || {}; return [n.no, n.name, b.est_min == null ? DASH : b.est_min, b.worked_ms == null ? DASH : Math.round(b.worked_ms / 60000)]; });
  const tlines = (tls) => { const L = []; for (const t of tls) for (const x of (t && t.lines) || []) L.push(x); return L.sort((a, b) => String(b.at).localeCompare(String(a.at))); };
  const log = (tls, names) => tlines(tls).map((x) => [hm(x.at), [x.by ? nameOf(names, x.by) : '', x.what, x.text].filter(Boolean).join(' ')]);
  const rev = (tls, names) => tlines(tls).filter((x) => x.kind === 'review').map((x) => [x.id, x.by ? nameOf(names, x.by) : '', md(x.at)]);
  const you = (talkB) => ((talkB && talkB.points) || []).filter((p) => p.source === 'human_post' || p.source === 'human_page').map((p) => [md(p.at), String(p.text != null ? p.text : p.quote || '')]);
  const spec = (talkB) => ((talkB && talkB.drafts) || []).map((d) => ['草稿 第 ' + d.version + ' 版', md(d.made_at)]);
  const blank = () => ({ rb: { every: [], flows: [], st: {}, back: {} }, green: DASH, spend: [], spall: {}, res: [], seats: [], rules: [], eta: [], gone: 0, tree: { no: '', k: '總綱', name: DASH, test: '', kids: [], st: [] }, cols: [], now: [], live: {}, items: [], log: [], nlog: 0, com: [], ncom: 0, rev: [], nrev: 0, you: [], spec: [], team: [], tests: [], at: DASH, first: DASH, head: DASH });

  async function get(p) {
    const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
    const r = await fetch(p, { headers: tabH({ Authorization: 'Bearer ' + tok() }), cache: 'no-store' });
    if (!r.ok) { const e = new Error(p + ' ' + r.status); e.status = r.status; throw e; }
    return r.json();
  }
  const R = blank();
  // 站的角色(flow.js 的 F6 用):code 寫程式、s2 審成果(另一個 AI;沒有就最後一個審查格，再沒有就寫程式)、you 你審。沒有那一站 = -1
  function roles(B) { const k = ((B && B.cells) || []).map((c) => c.kind), last = (f) => { for (let i = k.length - 1; i >= 0; i--) if (f(k[i])) return i; return -1; };
    const code = k.indexOf('code'), ro = k.indexOf('review_other'), rv = last((x) => /^review_(plan|self|other)$/.test(x));
    return { code, s2: ro >= 0 ? ro : rv > code ? rv : code, you: k.indexOf('review_person') }; }
  // 六站(討論 草稿 拆解 總結與組隊 開發 完成)對 waiting 的 at(開專案時頁面該停的那一站:動過一步之後 = station_now,之前是 talk / draft / split / team);
  // 沒有 at 才看 station_now;都認不得 = -1(六站都不標)
  const STAGE = { talk: 0, draft: 1, split: 2, team: 3, dev: 4, done: 5 };
  const has = (k) => Object.prototype.hasOwnProperty.call(STAGE, k);
  const stage = (waitB) => (!waitB ? -1 : has(waitB.at) ? STAGE[waitB.at] : has(waitB.station_now) ? STAGE[waitB.station_now] : -1);
  const api = { R, TODO, real: false, project: null, errors: [], si: { code: -1, s2: -1, you: -1 }, stage: -1, walked: [], anyDone: false,
    todo: (key) => (TODO[key] ? `<span class="r40-todo" data-todo="${key}" title="這個功能還沒接上">${DASH}</span>` : ''), isTodo: (key) => !!TODO[key],
    // flow.js 用的「—」元素(F7):後端沒有的格子;按了跳「這個功能還沒接上」。鍵不在 TODO 表就丟錯(不准悄悄畫一個認不得的格子)
    dash: (key) => { if (!TODO[key]) throw new Error('r40flow.dash:TODO 表沒有 ' + key); const e = document.createElement('span'); e.className = 'r40-todo'; e.dataset.todo = key; e.title = '這個功能還沒接上'; e.tabIndex = 0; e.setAttribute('role', 'button'); e.textContent = DASH; return e; },
    _conv: { tree, cols, rules, rb, flow, roles, stage, stOfCard, stOfKids, seats, team, now, eta, log, rev, you, spec, blank } };
  const put = (o) => { for (const k of Object.keys(R)) if (k in o) R[k] = o[k]; }; // 換內容，不換 R 本身(flow.js 拿的是同一個物件)
  const D = '/api/v1/dev-flow';
  // 每一本規章的格子和字
  const booksOf = async (listB, g) => {
    const L = ((listB && listB.rulebooks) || []).filter((x) => !x.deleted);
    const got = await Promise.all(L.map((x) => g(`${D}/rulebooks/${encodeURIComponent(x.id)}`).catch((e) => { api.errors.push(e.message); return null; })));
    const books = {}; L.forEach((x, i) => { if (got[i]) books[x.id] = got[i]; }); return books;
  };
  // 第一段
  api.load = async function (pid, g = get) {
    if (!pid) { const b = await g(`${D}/board`); pid = (((b && b.projects) || [])[0] || {}).id; }
    // 一個專案都還沒有:規章照樣要讀。「開始討論一個專案」那一頁要列做法,少了它整頁畫不出來,第一個專案就開不了
    if (!pid) { const l = await g(`${D}/rulebooks`); put({ rb: rb(l, await booksOf(l, g), 'builtin:general', null) }); return R; }
    const [project, treeB, itemsB, seatsB, waitB, talkB, cellsB, listB, seatAll] = await Promise.all([
      g(`${D}/projects/${pid}`), g(`${D}/projects/${pid}/tree`), g(`${D}/projects/${pid}/items`), g(`${D}/projects/${pid}/seats`).catch((e) => { api.errors.push(e.message); return null; }),
      g(`${D}/projects/${pid}/waiting`), g(`${D}/projects/${pid}/talk`), g(`${D}/projects/${pid}/cells`), g(`${D}/rulebooks`), g('/api/v1/seats?all=1').catch(() => null)]);
    const books = await booksOf(listB, g);
    const mine = (itemsB && itemsB.rulebook) || project.ruleset || 'builtin:general', B = books[mine] || null;
    const keys = B ? cellKeys(B) : [];
    const names = Object.fromEntries(((seatAll && seatAll.seats) || []).map((s) => [s.seat_id, s.name || code(s.seat_id)]));
    const T = tree(project, treeB, itemsB, keys), nodes = [...T.node.values()], noOf = (id) => (T.node.get(id) || {}).no || '';
    const tls = await Promise.all(T.top.kids.map((n) => g(`${D}/items/${n.id}/timeline`).catch((e) => { api.errors.push(e.message); return null; })));
    put({ tree: T.top, live: T.live, cols: B ? cols(B) : [], rules: B ? rules(B) : [], rb: rb(listB, books, mine, cellsB),
      seats: seats(seatsB, names, noOf), team: team(seatsB, names), now: now(waitB, noOf),
      log: log(tls, names), nlog: tls.reduce((a, t) => a + ((t && t.lines && t.lines.length) || 0), 0),
      rev: rev(tls, names).slice(0, 40), nrev: tls.reduce((a, t) => a + ((t && t.counts && t.counts.review) || 0), 0),
      you: you(talkB), spec: spec(talkB), at: ymdhm(new Date().toISOString()),
      items: nodes.filter((n) => n.k === '小項').map((n) => ({ seg: DASH, no: n.no, name: n.name, test: n.test, st: keys.map(() => 0), note: '', rev: [] })) });
    Object.assign(api, { real: true, project: pid, si: roles(B), stage: stage(waitB), walked: ((waitB && waitB.walked) || []).filter(has).map((k) => STAGE[k]), anyDone: !!(treeB && treeB.progress && treeB.progress.done > 0), _T: T, _keys: keys, _g: g });
    return R;
  };
  // 第二段：每個任務的 card + tickets,並行讀(9ad07:不要一個一個排隊);讀完補 st、est、rev、note、eta
  api.fill = async function () {
    const T = api._T, keys = api._keys, g = api._g; if (!T) return R;
    const all = [...T.node.values()], cards = {};
    await Promise.all(all.map(async (n) => {
      try {
        const [c, tk] = await Promise.all([g(`${D}/items/${n.id}/card`), n.k === '任務' ? g(`${D}/items/${n.id}/tickets`) : null]); cards[n.id] = c;
        if (n.k === '任務') { n.st = stOfCard(keys, c); if (c.basics && c.basics.est_min != null) n.est = c.basics.est_min; n.note = String(((c.notes || []).slice(-1)[0] || {}).text || '');
          n.rev = ((tk && tk.tickets) || []).filter((x) => x.kind === 'review').reverse().map((x) => [x.id, x.who, md(x.at)]); }
      } catch (e) { api.errors.push(String(e.message || e)); }
    }));
    for (const n of all.filter((x) => x.k !== '任務').reverse()) n.st = stOfKids(keys, n.kids.map((k) => k.st));
    T.top.st = stOfKids(keys, T.top.kids.map((k) => k.st));
    for (const it of R.items) { const n = all.find((x) => x.no === it.no); if (n) { it.st = n.st; it.rev = n.kids.flatMap((k) => k.rev || []).slice(0, 40); } }
    R.eta = eta(all, cards);
    return R;
  };
  window.r40flow = api;
  // 按到「—」(data-todo):跳一行「這個功能還沒接上」,不送任何 act(同 r40-data.js)
  const say = (t) => { let b = document.getElementById('r40todo'); if (!b) { b = document.createElement('div'); b.id = 'r40todo'; b.setAttribute('role', 'status'); b.className = 'r40-todo-say'; Object.assign(b.style, { position: 'fixed', left: '50%', bottom: '24px', transform: 'translateX(-50%)', padding: '8px 14px', borderRadius: '10px', background: '#2a2a2e', color: '#f3f3f3', zIndex: 99, font: '14px system-ui' }); document.body.appendChild(b); }
    b.textContent = '這個功能還沒接上:' + t; b.hidden = false; clearTimeout(say.t); say.t = setTimeout(() => { b.hidden = true; }, 2600); };
  if (typeof document.addEventListener === 'function') document.addEventListener('click', (e) => { const t = e.target && e.target.closest && e.target.closest('[data-todo]'); if (!t) return; e.preventDefault(); e.stopPropagation(); say((TODO[t.dataset.todo] || {}).say || t.dataset.todo); }, true);
  // 開頁：有憑證就讀;讀完才放 flow.js(若 flow.html 沒自己放),之後補 st 再重畫
  // 外框左欄的樹按到別的專案(39ac5 12-15,flow.tree):{fl:{op:'node', no, pj}} 的 pj 不是這一頁讀的專案 ⇒ 換成那個專案重開這一頁，讀完跳到 no。
  // 這支在 flow.js 之前就登記，所以先收到;是這一頁的專案就照舊交給 flow.js。
  // 語系(9ad07 12-17 r41;R22):對話框(meet40)轉來的 {lg:[代碼,…]} ⇒ 這一框的 <html lang> 跟著換,換了就重畫(真的討論、草稿的字照語言)
  const langTo = (g) => { const c = String((g && g[0]) || ''), v = /^[a-z]{2,3}(-[A-Za-z]{2,4})?$/.test(c) ? c : 'zh-TW'; if (document.documentElement.lang === v) return false; document.documentElement.lang = v; if (typeof window.draw === 'function') window.draw(1); return true; };
  api.langTo = langTo;
  if (typeof addEventListener === 'function') addEventListener('message', (e) => {
    if (e.source !== parent || e.origin !== location.origin) return;
    if (e.data && Array.isArray(e.data.lg)) langTo(e.data.lg);
    const m = e.data && e.data.fl;
    if (!m || m.op !== 'node' || !m.pj || !/^[A-Za-z0-9_-]{1,80}$/.test(String(m.pj)) || m.pj === api.project) return;
    e.stopImmediatePropagation();
    location.replace('flow.html?project=' + encodeURIComponent(m.pj) + (/^[0-9.]{1,40}$/.test(String(m.no || '')) ? '#no=' + m.no : ''));
  });
  const jump = () => { try { const no = (/^#no=([0-9.]{1,40})$/.exec(location.hash) || [])[1]; if (no && typeof find === 'function' && typeof goTo === 'function' && find(no)) goTo(find(no)); } catch (e) { api.errors.push(String(e.message || e)); } }; /* global find, goTo */
  const qs = (() => { try { return new URLSearchParams(location.search).get('project') || ''; } catch (e) { return ''; } })();
  const boot = (src) => new Promise((ok) => { const s = document.createElement('script'); s.src = src; s.onload = s.onerror = ok; document.body.appendChild(s); });
  const mine = () => [...document.scripts].some((s) => /(^|\/)flow\.js$/.test(s.getAttribute('src') || ''));
  api.ready = (async () => {
    if (tok()) { try { await api.load(qs); } catch (e) { api.errors.push(String(e.message || e)); } }
    if (document.readyState === 'loading') await new Promise((ok) => document.addEventListener('DOMContentLoaded', ok, { once: true }));
    if (!mine()) { await boot('meet40.js'); await boot('flow.js'); }
    // 流程頁沒有 ws.js:效能報告由共用的 aib-page.js 量、送(page=flow;重畫次數數 flow.js 的 draw)
    if (typeof AIB_PAGE === 'object' && AIB_PAGE) AIB_PAGE.perfStart({ tok, draw: 'draw' });
    // 簡易流程的「討論 → 同意,存成草稿」接真的(r40-flow-talk.js,39ac5 12-17 r41 #10B);要在 flow.js 之後(用它的 DISC、demo、draw)
    if (tok()) await boot('r40-flow-talk.js');
    // 六站接到完整頁的動作,補上沒有 AI 時當場請一位、第二位審查、每一站的下一步(r40-flow-live.js);要在 r40-flow-talk.js 之後(換掉它的「開始」)
    if (tok()) await boot('r40-flow-live.js');
    if (api.real) { await api.fill(); if (typeof window.draw === 'function') window.draw(1); jump(); }
  })();
})();
