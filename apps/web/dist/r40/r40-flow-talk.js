// r40 流程頁「討論 → 同意，存成草稿」接真的(39ac5 12-17;9ad07 r41 #10B,aeb5c M1「專案無法運作」)
// 畫面、流程照設計稿(flow.js 的簡易流程，不改樣子);這支只把資料換成 aibd 的,照舊頁 dev-flow-talk.js 用的同一組 act:
//   開始討論 = dev_flow_project_create {name} → dev_flow_talk_open {project, members}(專案自己的一個串，第一位 AI 收整理)
//             → thread_send 你說的第一句。AI 的回話是那一串真的貼文(不再有寫死的「我先問三件事」)
//   回答 / 補充 = thread_send;談出的結論 = 收整理的 AI 寫的 points(dev_flow_point_put,AI 的建議你按「同意」才算定)
//   同意，存成草稿 = dev_flow_draft_make → dev_flow_draft_confirm(本人驗證窗;202 + ticket,帶同一把 idem_key 重送)
//   重新整理:讀 GET /api/v1/dev-flow/projects 每一個專案的 talk,有討論的照樣列回「討論過的專案」,草稿也在
// 拆解、總結與組隊、開發、完成四站還沒接上:按了照實說「還沒接上」,不跑示範的假進度。
// flow.js(產生的)在幾個地方先問這支(r40-flow.mjs F10);這支用 flow.js 的全域(demo、DISC、begin、draw、now)。
(function () {
  'use strict';
  const KEY = 'aib.page_credential';
  const tok = () => { try { return sessionStorage.getItem(KEY) || ''; } catch (e) { return ''; } };
  async function call(method, path, body) {
    const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
    const h = tabH({ Authorization: 'Bearer ' + tok() });
    if (body) h['Content-Type'] = 'application/json';
    const r = await fetch(path, { method, headers: h, body: body ? JSON.stringify(body) : undefined, cache: 'no-store', credentials: 'omit' });
    const j = await r.json().catch(() => ({}));
    if (!r.ok) { const c = (j && j.error && j.error.code) || j.reason || j.code || 'HTTP ' + r.status; throw Object.assign(new Error(c), { code: c, status: r.status, body: j }); }
    return Object.assign(j && typeof j === 'object' ? j : {}, { __status: r.status });
  }
  const idem = () => (window.crypto && crypto.randomUUID ? crypto.randomUUID() : 'r40t-' + Date.now().toString(36) + Math.random().toString(16).slice(2));
  const act = (type, body, key) => call('POST', '/api/v1/act', Object.assign({ type }, body, { idem_key: key || idem() }));
  const two = (n) => String(n).padStart(2, '0');
  const md = (v) => { const t = Date.parse(v || ''); if (!Number.isFinite(t)) return ''; const d = new Date(t); return two(d.getMonth() + 1) + '-' + two(d.getDate()) + ' ' + two(d.getHours()) + ':' + two(d.getMinutes()); };
  const text = (v) => (typeof v === 'string' ? v : v && typeof v === 'object' && typeof v.text === 'string' ? v.text : '');
  const WHY = { plugin_off: 'AI 開發流程外掛關著,到「外掛」打開', dev_flow_unavailable: '流程的資料檔打不開', page_only: '只有這台內建的頁面能做', idem_conflict: '剛剛送過一樣的,請重新整理再看一次',
    collector_not_member: '收整理的 AI 不在這個討論裡', draft_changed: '草稿剛換了一版,已重新讀;請再按一次', draft_locked: '這一版已經存過了', name: '專案名稱不能用(1–200 個字)',
    finger_cancel: '你按了取消,所以沒有存', finger_denied: '驗證窗按了拒絕,所以沒有存', finger_expired: '時間到了,所以沒有存', finger_timeout: '時間到了,所以沒有存', owner_check_unavailable: '這台現在叫不出驗證窗', no_ai: '沒有開著的 AI:先到 AI 頁開一位,再開始討論' };
  const why = (e) => WHY[e && e.code] || (e && e.code) || '連不上';

  // ---- 轉換(純函式;ws-static 在 vm 裡用固定回答實跑) ----
  /** 串的貼文 → flow.js 的 D.talk 一句 [誰, 字, 時間] */
  function posts(L, names) {
    // aibd 開討論時給收整理 AI 的固定說明(flow: collector_intro)是寫給 AI 的，不放進你看的對話
    return (Array.isArray(L) ? L : []).filter((p) => p && p.flow !== 'collector_intro' && p.auto !== 'collector_intro').slice().sort((a, b) => String(a.created).localeCompare(String(b.created))).map((p) => {
      const who = p.sender_kind === 'human' ? '你' : p.sender_kind === 'system' ? 'AIB' : (names && names[String(p.from_seat || '').replace(/^seat:/, '')]) || String(p.from_seat || 'AI').replace(/^seat:(seat_)?/, '').slice(0, 5);
      return [who, text(p.body), md(p.created)];
    });
  }
  /** points → 談出的結論(一條一句;還沒定的寫在前面「AI 的建議」/「還沒定」;這一版不做的不列) */
  const sum = (P) => (Array.isArray(P) ? P : []).filter((p) => p && p.state !== 'not_this_version').map((p) => (p.state === 'decided' ? '' : p.source === 'ai_suggest' ? 'AI 的建議:' : '還沒定:') + text(p.text));
  /** 最新的草稿 → flow.js 的 D.draft [[那一項, 寫了什麼]];沒有 = null */
  function draft(D) {
    const d = (Array.isArray(D) ? D : []).slice().sort((a, b) => b.version - a.version)[0];
    if (!d) return null;
    return { ver: Number(d.version) || 0, locked: !!d.locked_at, sha: String(d.sha256 || ''), open: Number(d.open_left) || 0, rows: (Array.isArray(d.rows) ? d.rows : []).map((r) => [text(r.item) || '—', text(r.text) + (r.said_by === 'you' && text(r.quote) ? '(你說:「' + text(r.quote) + '」)' : '')]) };
  }
  /** 讀回來的一份 → 填進一場討論(flow.js 的 demo 物件);回 true = 有變 */
  function fill(d, got) {
    const D = d.d, was = JSON.stringify([D.talk, D.sum, D.draft, D.ver, d.s]);
    D.talk = got.talk; D.sum = got.sum;
    const dr = got.draft;
    D.draft = dr ? dr.rows : null; D.ver = dr ? dr.ver : 0; d.dr = dr;
    if (dr && dr.locked && d.s < 1) d.s = 1; // 存過草稿 = 走到草稿那一站
    return was !== JSON.stringify([D.talk, D.sum, D.draft, D.ver, d.s]);
  }

  // ---- 讀 ----
  let NAMES = {};
  async function names() { try { const r = await call('GET', '/api/v1/seats'); NAMES = {}; for (const s of r.seats || []) if (s && s.seat_id) NAMES[s.seat_id] = String((s.persona && s.persona.name) || s.display || s.seat_id.slice(5, 10)); return r.seats || []; } catch (e) { return []; } }
  async function read(pid) {
    const r = await call('GET', '/api/v1/dev-flow/projects/' + encodeURIComponent(pid) + '/talk');
    let P = [];
    if (r.talk && r.talk.thread_id) { const t = await call('GET', '/api/v1/threads/' + encodeURIComponent(r.talk.thread_id)).catch(() => null); P = (t && t.posts) || []; }
    return { tid: r.talk ? String(r.talk.thread_id || '') : '', talk: posts(P, NAMES), sum: sum(r.points), draft: draft(r.drafts) };
  }
  const real = (pid, name, tid) => { const d = begin(name); d.real = 1; d.pid = pid; d.tid = tid; d.d.t = name; return d; };
  /** 開頁:有討論過的專案照樣列回來(重新整理不會不見) */
  async function boot() {
    if (!tok()) return;
    await names();
    let L = [];
    try { L = ((await call('GET', '/api/v1/dev-flow/projects')).projects || []).filter((p) => p && p.id); } catch (e) { return; }
    const got = [];
    let i = 0;
    await Promise.all(Array.from({ length: Math.min(4, L.length) }, async () => { while (i < L.length) { const p = L[i++]; try { const g = await read(p.id); if (g.tid) got.push([p, g]); } catch (e) { /* 這個專案讀不到就不列 */ } } }));
    if (!got.length) return;
    for (const [p, g] of got.sort((a, b) => String(b[0].created_at).localeCompare(String(a[0].created_at)))) {
      if (DISC.some((d) => d.pid === p.id)) continue;
      const d = real(String(p.id), String(p.name || p.id), g.tid); fill(d, g); DISC.push(d);
    }
    draw();
  }

  // ---- 動作 ----
  const busy = (d, t) => { d.wait = t || ''; draw(1); };
  const fail = (d, e, what) => { d.wait = ''; d.err = what + ':' + why(e); draw(1); };
  /** 誰來談:外框開著的 AI(第一位收整理);沒有就這台沒封存的第一位 */
  async function members() {
    try { const t = window.top, L = t && typeof t.R40_OPEN === 'function' ? t.R40_OPEN() : [], F = (t && t.R40_FULL) || {}; const m = L.map((o) => F[o.id]).filter(Boolean); if (m.length) return m.slice(0, 3); } catch (e) { /* 不同來源讀不到 */ }
    const S = await names(); const s = S.find((x) => x && x.seat_id && String(x.state || '').toLowerCase() !== 'archived');
    return s ? [s.seat_id] : [];
  }
  /** 開始討論:建專案、開討論、送第一句 */
  async function start(d, t) {
    d.real = 1; d.d.talk.push(['你', t, now()]); busy(d, '正在建專案、找 AI 來談…');
    try {
      const m = await members(); if (!m.length) throw Object.assign(new Error('no_ai'), { code: 'no_ai' });
      const p = await act('dev_flow_project_create', { name: d.d.name || t.slice(0, 24) });
      d.pid = String(p.project && p.project.id);
      const o = await act('dev_flow_talk_open', { project: d.pid, members: m, lang: 'zh-TW' });
      d.tid = String(o.talk && o.talk.thread_id);
      await act('thread_send', { thread_id: d.tid, body: t, to: 'all' });
      d.wait = ''; d.err = ''; await sync(d); poll();
    } catch (e) { fail(d, e, '沒有開始'); }
  }
  async function tell(d, t) {
    if (!d.tid) return;
    d.d.talk.push(['你', t, now()]); busy(d, '送出中…');
    try { await act('thread_send', { thread_id: d.tid, body: t, to: 'all' }); d.wait = ''; d.err = ''; await sync(d); }
    catch (e) { d.d.talk.pop(); fail(d, e, '沒有送出'); }
  }
  /** 同意，存成草稿:先叫 aibd 照結論做一版，再請你在驗證窗確認(確認了才鎖住這一版) */
  async function toDraft(d, onDone) {
    if (!d.pid) return;
    busy(d, '正在照結論整理成草稿…');
    try {
      await act('dev_flow_draft_make', { project: d.pid });
      const g = await read(d.pid); fill(d, g);
      const dr = g.draft; if (!dr) throw Object.assign(new Error('no_draft'), { code: 'no_draft' });
      if (!dr.locked) {
        const key = idem(), body = { project: d.pid, version: dr.ver, sha256: dr.sha };
        const r = await act('dev_flow_draft_confirm', body, key);
        if (r.__status === 202 && r.ticket) await ticket(d, 'dev_flow_draft_confirm', body, key, r);
      }
      d.wait = ''; d.err = ''; await sync(d); if (onDone) onDone();
    } catch (e) { fail(d, e, '沒有存成草稿'); sync(d); }
  }
  // 本人驗證:等這台的驗證窗(GET owner/tickets/{t});approved 就帶 ticket、同一把 idem_key 再送一次
  async function ticket(d, type, body, key, first) {
    const exp = Date.parse(String(first.expires_at || '')), until = Number.isFinite(exp) && exp > Date.now() ? Math.min(exp, Date.now() + 900000) : Date.now() + 600000;
    const c = String(first.code || '').toUpperCase();
    for (;;) {
      busy(d, '等你在這台的驗證窗確認' + (/^[A-Z0-9]{4,8}$/.test(c) ? '(短碼 ' + c + ')' : '') + ' · 還剩 ' + Math.max(0, Math.ceil((until - Date.now()) / 1000)) + ' 秒');
      await new Promise((ok) => setTimeout(ok, 1000));
      if (Date.now() > until) throw Object.assign(new Error('finger_timeout'), { code: 'finger_timeout' });
      const t = await call('GET', '/api/v1/owner/tickets/' + encodeURIComponent(first.ticket)).catch(() => null), st = t && String(t.state || '');
      if (st === 'denied' || st === 'expired') throw Object.assign(new Error('finger_' + st), { code: 'finger_' + st });
      if (st === 'unavailable') throw Object.assign(new Error('owner_check_unavailable'), { code: 'owner_check_unavailable' });
      if (st && st !== 'approved') continue;
      try { const r = await act(type, Object.assign({}, body, { ticket: first.ticket }), key); if (r.__status !== 202) return r; }
      catch (e) { if (e.code !== 'owner_check_not_approved') throw e; }
    }
  }
  async function sync(d) { if (!d.pid) return; try { const g = await read(d.pid); if (g.tid) d.tid = g.tid; if (fill(d, g) && demo === d) draw(1); } catch (e) { /* 下一輪再讀 */ } }
  // 正在看的那一場討論:每 4 秒讀一次(頁面藏起來不讀;正在打字不重畫)
  let tm = 0;
  function poll() {
    clearInterval(tm);
    tm = setInterval(() => {
      const d = typeof demo !== 'undefined' ? demo : null;
      if (!d || !d.real || document.hidden || d.wait) return;
      const a = document.activeElement; if (a && a.tagName === 'INPUT' && a.value) return;
      sync(d);
    }, 4000);
  }
  // 還沒接上的四站
  const TODO_SAY = '這一站還沒接上:草稿已經存好了,拆解、總結與組隊、開發、完成要等下一版';

  window.r40talk = { start, tell, toDraft, boot, poll, TODO_SAY, _conv: { posts, sum, draft, fill }, _act: act };
  if (typeof DISC !== 'undefined') boot().then(poll).catch(() => {});
})();
