/* r40 頭像角標插槽 seat-badge(外框這一側;b58db 12-16,18992 外掛規格 r5 §2.3 / §3.1,9ad07 COUNCIL-r40-chat-next6 2 條件 B)
   - 只給第一方(寫死在 BUILTIN);外掛只呼叫 ctx.badge.set(seat_id, {level, glyph, title}) / clear(seat_id),角標由這裡畫:
     左欄頭像 .sav 與對話框頭像 .gz-av 的右上角,14 × 14;同一個頭像最多 2 個(照 BUILTIN 順序，多的丟後面);title 當純文字。
     畫的位置跟算力來源小標同一條路:shell.js sav() / chat-group40 av() 叫 r40src.tag(),r40src.tag() 帶上 html(席)。
   - 角標不擋點頭像：它在頭像裡面，點它就是點頭像。
   - ctx.minute(cb):全頁一個分鐘計時;分頁藏起來就停，回來馬上叫一次。外掛不准自己開計時器。
   - 資料流 seat.watch@1:先 GET /api/v1/seat-watch,之後收事件串流裡的 seat.watch(aibd 每分鐘比一次，只推變了的;{seat_id, gone} = 不在工作)。
     串流只要 seat.watch、從「現在」開始:?cursor=最大值&types=seat.watch(18992 f48c3b72bf:別種事件 aibd 不送、不重播舊事件)。
     不用 from=now:舊 aibd 不認得 types / from 不會回 400,而是忽略、從 0 重播全部;帶 cursor 最大值,舊 aibd 就照舊只收之後推的、自己濾。
     萬一回 400(types 不收)⇒ 改用只帶 cursor 的,這一頁之後都用舊的;分頁藏起來就關、回來先重讀一次再開。舊 aibd 沒有這支(404)⇒ 不畫角標;
     其他讀不到(403 使用者資料夾頁 / 5xx / 連不上)⇒ 訂閱者收到 (空, {code:'unreadable', status}),外掛用 ctx.badge.all() 在每個頭像標「讀不到」,不准畫成沒卡住(規格 r6 §7,afb95 3)。
   - hosts@1:GET /api/v1/hosts(誰拿著 / 排第一個等哪台測試機;aibd 自己快取 60 秒),外掛要用才讀，不定時。
   - 閒置 0 次重畫：角標的樣子沒變就不碰 DOM;沒有角標的頭像什麼都不畫。
   效能:每次 cb / 資料更新只算一輪(< 2 ms);一個外掛最多 200 個角標，多的不畫。 */
(function () {
  'use strict';
  const tok = () => { try { return sessionStorage.getItem('aib.page_credential') || ''; } catch (e) { return ''; } };
  const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
  const get = (p) => fetch(p, { headers: tabH({ Authorization: 'Bearer ' + tok() }), cache: 'no-store', credentials: 'omit' }).then((r) => (r.ok ? r.json() : Promise.reject(Object.assign(new Error('HTTP ' + r.status), { status: r.status }))));
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const BUILTIN = ['stuck-alert']; // 只給第一方;順序 = 同一個頭像上的先後
  const LEVEL = ['info', 'warn', 'alert'];
  const MAX = 200, PER = 2;
  const bare = (v) => String(v || '').replace(/^seat[:_]/, '').replace(/^seat_/, '');

  /* ---------- 角標:id → Map(seat_id → {level, glyph, title}) ---------- */
  const B = new Map();
  const clean = (b) => {
    if (!b || typeof b !== 'object') return null;
    const level = LEVEL.includes(b.level) ? b.level : 'info';
    const glyph = [...String(b.glyph == null ? '' : b.glyph)].slice(0, 2).join('') || '•';
    const title = [...String(b.title == null ? '' : b.title)].slice(0, 80).join('');
    return { level, glyph, title };
  };
  const same = (a, b) => !!a && !!b && a.level === b.level && a.glyph === b.glyph && a.title === b.title;
  // 頁面上的席碼(fa75f / seat_fa75f… / 完整 seat_id)對到某個外掛畫過的席:去掉 seat_ 後兩邊互比開頭(至少 5 碼)
  function badgesOf(id) {
    const k = bare(id); if (k.length < 5) return [];
    const out = [];
    for (const pid of BUILTIN) {
      const M = B.get(pid); if (!M || !M.size) continue;
      if (M.has('*')) { out.push(M.get('*')); if (out.length >= PER) break; continue; } // ctx.badge.all():每個頭像都標
      for (const [sid, b] of M) { const s = bare(sid); if (s.startsWith(k) || k.startsWith(s)) { out.push(b); break; } }
      if (out.length >= PER) break;
    }
    return out;
  }
  const one = (b) => `<i class="lv-${b.level}" title="${esc(b.title)}">${esc(b.glyph)}</i>`;
  // r40src.tag() 呼叫:沒有角標就放一個藏起來的位子(之後有了只填這一格)
  function html(id) {
    if (!id || id === 'andy') return '';
    const L = badgesOf(id);
    return `<span class="r40bdg" data-r40bdg="${esc(id)}"${L.length ? '' : ' hidden'}>${L.map(one).join('')}</span>`;
  }
  // 只改變了的那幾個角標(效能守則 5)
  function paintIn(doc, only) {
    if (!doc) return 0;
    let n = 0;
    for (const e of doc.querySelectorAll('[data-r40bdg]')) {
      const id = e.dataset.r40bdg;
      if (only && !only.some((s) => { const a = bare(s), b = bare(id); return a.startsWith(b) || b.startsWith(a); })) continue;
      const L = badgesOf(id), h = L.map(one).join('');
      if (e.innerHTML !== h) { e.innerHTML = h; n++; }
      if (e.hidden !== !L.length) { e.hidden = !L.length; n++; }
    }
    return n;
  }
  const chatDoc = () => { try { const f = document.querySelector('#chat iframe'); return f && f.contentDocument; } catch (e) { return null; } };
  const paint = (only) => paintIn(document, only) + paintIn(chatDoc(), only);

  /* ---------- 全頁一個分鐘計時 ---------- */
  const MIN = new Set(); let minT = 0;
  function minTick() {
    clearTimeout(minT); minT = 0;
    if (document.hidden || !MIN.size) return;
    const now = Date.now();
    for (const f of [...MIN]) { try { f(now); } catch (e) { MIN.delete(f); } }
    minT = setTimeout(minTick, 60000 - (Date.now() % 60000) + 50); // 對齊整分
  }
  document.addEventListener('visibilitychange', () => { if (document.hidden) { clearTimeout(minT); minT = 0; } else if (MIN.size) minTick(); });

  /* ---------- seat.watch@1:讀一次 + 事件串流 ---------- */
  const W = { facts: new Map(), ok: null, err: null, subs: new Set(), ctl: null, gen: 0, back: 0, old: false };
  const STREAM_NEW = '/api/v1/events/stream?cursor=9007199254740991&types=seat.watch', STREAM_OLD = '/api/v1/events/stream?cursor=9007199254740991';
  const emit = () => { for (const cb of [...W.subs]) { try { cb(W.facts, W.err); } catch (e) { /* 一個壞了不連累別的 */ } } };
  function take(f) {
    if (!f || typeof f !== 'object' || !f.seat_id) return false;
    const k = String(f.seat_id);
    if (f.gone) return W.facts.delete(k);
    W.facts.set(k, f); return true;
  }
  async function watchOpen() {
    if (!W.subs.size || document.hidden || W.ctl) return;
    const g = ++W.gen;
    try {
      const r = await get('/api/v1/seat-watch');
      if (g !== W.gen) return;
      W.facts.clear(); for (const f of (r && Array.isArray(r.seats) ? r.seats : [])) take(f);
      W.ok = true; W.err = null; W.back = 0;
    } catch (e) { // 404 舊 aibd ⇒ 不畫;其他(403 使用者資料夾頁…)⇒ 告訴外掛「讀不到」。都不開串流
      if (g !== W.gen) return; W.ok = false; W.facts.clear();
      W.err = e && e.status === 404 ? null : { code: 'unreadable', status: (e && e.status) || 0 }; emit();
      // 39ac5 12-17(Andy 19:5x 換版後每個頭像都掛著灰「?」):換版時 aibd 正在重開,讀不到(連不上 / 5xx)只是一下子,以前讀一次失敗就再也不讀(只有分頁藏起來再回來才重讀)。
      //   現在連不上 / 5xx 照串流同一套退避(2、4…最多 120 秒)再讀;讀到了「?」就收掉。404(舊 aibd)、403(使用者資料夾頁)是一直讀不到,不重試
      const st = (e && e.status) || 0;
      if (st !== 404 && st !== 403 && !document.hidden) { W.back = Math.min(120, (W.back || 1) * 2); setTimeout(() => { if (g === W.gen && !W.ctl && !document.hidden && W.subs.size) watchOpen(); }, W.back * 1000); }
      return;
    }
    emit();
    stream(g);
  }
  async function stream(g) {
    const ctl = new AbortController(); W.ctl = ctl;
    let fed = false;
    try {
      const open = (u) => fetch(u, { headers: tabH({ Accept: 'text/event-stream', Authorization: 'Bearer ' + tok() }), cache: 'no-store', credentials: 'omit', signal: ctl.signal });
      let r = await open(W.old ? STREAM_OLD : STREAM_NEW);
      if (!W.old && r.status === 400) { W.old = true; r = await open(STREAM_OLD); } // types 不收
      if (!r.ok || !r.body) throw new Error('HTTP ' + r.status);
      const rd = r.body.getReader(), dec = new TextDecoder(); let buf = '';
      for (;;) {
        const { value, done } = await rd.read(); if (done) break;
        buf += dec.decode(value, { stream: true }).replace(/\r\n/g, '\n');
        let i;
        while ((i = buf.indexOf('\n\n')) >= 0) {
          const blk = buf.slice(0, i); buf = buf.slice(i + 2);
          const data = blk.split('\n').filter((l) => l.startsWith('data:')).map((l) => l.slice(5).trim()).join('\n');
          if (!data || data.indexOf('"seat.watch"') < 0) continue; // 別的事件不管
          let m = null; try { m = JSON.parse(data); } catch (e) { continue; }
          if (m && m.type === 'seat.watch' && take(m.payload)) { fed = true; W.back = 0; emit(); }
        }
      }
    } catch (e) { /* 斷了:藏起來 / 關頁是我們自己斷的;其他退避重連 */ }
    if (W.ctl === ctl) W.ctl = null;
    if (g !== W.gen || ctl.signal.aborted || document.hidden || !W.subs.size) return;
    W.back = fed ? 2 : Math.min(120, (W.back || 2) * 2);
    setTimeout(() => { if (g === W.gen && !W.ctl) watchOpen(); }, W.back * 1000);
  }
  function watchClose() { W.gen++; if (W.ctl) { try { W.ctl.abort(); } catch (e) { /* 已斷 */ } W.ctl = null; } }
  document.addEventListener('visibilitychange', () => { if (document.hidden) watchClose(); else if (W.subs.size) watchOpen(); });

  /* ---------- hosts@1:要用才讀(aibd 快取 60 秒;這裡也記 60 秒) ---------- */
  const H = { at: 0, data: null, p: null };
  function hosts() {
    if (H.data && Date.now() - H.at < 60000) return Promise.resolve(H.data);
    if (H.p) return H.p;
    H.p = get('/api/v1/hosts').then((r) => { H.data = r && Array.isArray(r.hosts) ? r.hosts : []; H.at = Date.now(); return H.data; }, () => { H.data = []; H.at = Date.now(); return H.data; }).finally(() => { H.p = null; });
    return H.p;
  }

  /* ---------- plugin_settings(act;r40owner 的 act,同一頁憑證) ---------- */
  const actOf = (type, body) => { const o = window.r40owner; if (!o) return Promise.reject(Object.assign(new Error('not_wired'), { code: 'not_wired' })); return o.act(type, body, ''); };
  const wired = (e) => { const c = (e && e.code) || ''; return /unknown_act|HTTP 404/.test(c) ? Object.assign(new Error('not_wired'), { code: 'not_wired' }) : e; };
  const psGet = (id) => actOf('plugin_settings_get', { id }).then((r) => { if (!r || typeof r.values !== 'object' || !Number.isInteger(r.revision)) throw Object.assign(new Error('odd'), { code: 'odd' }); return r; }, (e) => { throw wired(e); });
  const psSet = (id, revision, patch) => actOf('plugin_settings_set', { id, expected_revision: revision, patch }).catch((e) => { throw wired(e); });

  /* ---------- 外掛開關:GET /api/v1/plugins 那一列 on:false 就是關;沒列 / 讀不到 = 第一方照開 ---------- */
  let installed; // undefined = 還在讀清單;null = 讀不到(第一方照開)
  const pOn = (id) => (installed ? installed.get(id) !== false : true);

  /* ---------- ctx ---------- */
  const REG = new Map(), LIVE = new Map(); // id → {off, ctx}
  function makeCtx(plug) {
    let dead = false;
    const data = plug.permissions && Array.isArray(plug.permissions.data) ? plug.permissions.data : [];
    const offs = new Set();
    const mine = () => { let M = B.get(plug.id); if (!M) { M = new Map(); B.set(plug.id, M); } return M; };
    const nope = (c) => Promise.reject(Object.assign(new Error(c), { code: c }));
    const ctx = {
      get visible() { return !dead && !document.hidden; },
      get lang() { return document.documentElement.lang || 'zh-TW'; },
      read(name) {
        if (dead || !data.includes(name)) return nope('not_declared');
        if (name === 'hosts@1') return hosts();
        if (name === 'seat.watch@1') return Promise.resolve(W.facts);
        return nope('not_declared');
      },
      subscribe(name, cb) {
        if (dead || !data.includes(name) || name !== 'seat.watch@1') return () => {};
        W.subs.add(cb); if (W.ok !== null) { try { cb(W.facts, W.err); } catch (e) { /* 照樣訂 */ } } if (!W.ctl && W.subs.size === 1) watchOpen();
        const off = () => { W.subs.delete(cb); offs.delete(off); if (!W.subs.size) watchClose(); }; offs.add(off); return off;
      },
      minute(cb) {
        if (dead) return () => {};
        MIN.add(cb); if (!minT && !document.hidden) minT = setTimeout(minTick, 60000 - (Date.now() % 60000) + 50);
        try { if (!document.hidden) cb(Date.now()); } catch (e) { /* 照樣登記 */ }
        const off = () => { MIN.delete(cb); offs.delete(off); }; offs.add(off); return off;
      },
      badge: {
        set(seat, b) {
          if (dead || !seat) return; const M = mine(), k = String(seat), v = clean(b); if (!v) return ctx.badge.clear(k);
          if (same(M.get(k), v)) return; // 一樣就不碰 DOM
          if (!M.has(k) && M.size >= MAX) return; // 超過 200 個不畫
          M.set(k, v); paint([k]);
        },
        clear(seat) { if (dead || !seat) return; const M = mine(), k = String(seat); if (M.delete(k)) paint(k === '*' ? null : [k]); },
        // 整個外掛一個角標、每個頭像都畫(資料讀不到時用);b = null 收掉。開著時各席的角標不畫
        all(b) {
          if (dead) return; const M = mine(), v = b ? clean(b) : null;
          if (!v) { if (M.delete('*')) paint(); return; }
          if (same(M.get('*'), v)) return;
          M.set('*', v); paint();
        },
      },
      // 外掛自己的設定(18992 plugin_settings,DESIGN-plugin-settings r1;規格 r5 §3.1):get = values(aibd 已補上預設值);set 帶 expected_revision,409 就重讀再送一次
      // 舊 aibd 不認得這個 act ⇒ not_wired(外掛照預設)。改設定的地方在左下「外掛」面板(r40-plug.js);改好了外框重掛外掛,外掛重讀
      settings: {
        get: () => (dead ? nope('unmounted') : psGet(plug.id).then((r) => r.values)),
        async set(patch) {
          if (dead) return nope('unmounted');
          for (let i = 0; i < 2; i++) { const r = await psGet(plug.id); try { return (await psSet(plug.id, r.revision, patch)).values; } catch (e) { if (i || e.code !== 'revision_conflict') throw e; } }
          return nope('revision_conflict');
        },
      },
      _kill() { dead = true; for (const f of [...offs]) f(); const M = B.get(plug.id); if (M && M.size) { const ks = [...M.keys()]; M.clear(); paint(ks); } },
    };
    return ctx;
  }
  function mount(id) {
    const d = REG.get(id); if (!d || LIVE.has(id) || !pOn(id)) return;
    const ctx = makeCtx(d); let off = null; const t0 = performance.now();
    try { off = d.mount(ctx); } catch (x) { off = null; }
    if (typeof off !== 'function' || performance.now() - t0 > 50) { ctx._kill(); if (typeof off === 'function') try { off(); } catch (x) { /* 已壞 */ } return; } // 丟例外 / 超過 50 ms ⇒ 不出現
    LIVE.set(id, { off, ctx });
  }
  function unmount(id) { const L = LIVE.get(id); if (!L) return; LIVE.delete(id); try { L.off(); } catch (x) { /* 照收 */ } L.ctx._kill(); }
  // 規格 §2.2:第一方照 reg;只收 BUILTIN 裡、插槽寫 seat-badge 的
  function reg(d) { if (!d || !BUILTIN.includes(d.id) || d.slot !== 'seat-badge' || typeof d.mount !== 'function') return; REG.set(d.id, d); if (installed !== undefined) mount(d.id); }
  get('/api/v1/plugins').then((L) => { const A = Array.isArray(L) ? L : (L && L.plugins) || []; installed = new Map(A.filter((x) => x && x.name).map((x) => [String(x.name), x.on !== false])); },
    () => { installed = null; }).then(() => { for (const id of REG.keys()) { if (pOn(id)) mount(id); else unmount(id); } });

  // 設定改好了(左下「外掛」面板):重掛那個外掛,它從 ctx.settings.get() 重讀
  function reload(id) { if (!LIVE.has(id)) return; unmount(id); mount(id); }
  window.r40badge = { reg, html, paint, reload, psGet, psSet, BUILTIN, _t: { badgesOf, clean, makeCtx, W, B, MIN, take, LIVE, REG, mount, unmount, setInstalled: (m) => { installed = m; } } };
  // 第一方的卡住提醒跟頁面一起出貨
  const s = document.createElement('script'); s.src = 'widgets/stuck-alert/stuck-alert.js'; document.head.append(s);
})();
