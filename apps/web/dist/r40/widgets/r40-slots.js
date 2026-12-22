/* r40 外掛插槽(外框這一側)與頁面端 ctx(b58db 12-15;18992 外掛規格 v1 r2 §2、§3.1,9ad07 同意;Andy 主機外掛 SPEC-host-plugin-seat-source B)
   - 插槽 hostbar:輸入框右上框線上的主機列(樣稿 ~/wt.noindex/host-mock-9ad07/host-bar-fullpage.html):「＞ 收合… | 固定… ＋」,收起「＜ | 固定… ＋」。
     per: "host" ⇒ 外框照資料流的主機清單畫幾格，每格叫外掛的 mount(el, ctx)(ctx.key = 主機名),回傳 unmount();50 ms 內要回來，丟例外那一格不出現。
     ＋ 點了才出小膠囊：直立 / 橫式 / 加主機(只有圖示，滑過有字);拖過「|」換段;版面存 aibd 的頁面設定 hostbar(page_prefs,9ad07 12-16;做法同 r40-widgets.js chatbar):
     讀得到才走這條;revision 0 又是空的 ⇒ 搬這台瀏覽器的 aib.r40.hostbar 一次、刪 key;之後不寫瀏覽器;舊 aibd(讀不到)⇒ 照舊存瀏覽器。
   - 插槽 panel(for hostbar):點一格開面板，外框給盒子，外掛 panel.mount(el, ctx);開著時 ctx.watch({focus}) 讓那台 10 秒取樣。
   - ctx:read / subscribe(同一頁同一流只有一條請求)、act(回 202 由外框的本人驗證窗處理，外掛拿不到 ticket)、settings / store(aibd act,沒有就丟 not_wired)、
     watch(plugin_watch 心跳)、raf(全頁共用一個、≤ 30 fps、分頁藏起來或那一格收著就不叫)、visible / reducedMotion / lang / theme、open(只收 panel / page / add_host)。
   - 資料流讀口 GET /api/v1/plugins/<id>/data/<stream>;讀不到(舊 aibd 404)⇒ 主機列整條不出現。外掛被關(GET /api/v1/plugins 說 off)也不出現。讀得到但 0 台 ⇒ 照出，只留 ＋ 和一行灰字「還沒有其他主機，按 ＋ 加一台」(r41 #8)。
   效能守則 4–6:動畫只有這一個 rAF;資料來了只改變了的屬性;閒置時不整塊重畫(主機清單變了才加減那一格)。 */
(function () {
  'use strict';
  const KEY = 'aib.r40.hostbar';
  const tok = () => { try { return sessionStorage.getItem('aib.page_credential') || ''; } catch (e) { return ''; } };
  const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
  const get = (p) => fetch(p, { headers: tabH({ Authorization: 'Bearer ' + tok() }), cache: 'no-store', credentials: 'omit' }).then((r) => (r.ok ? r.json() : Promise.reject(Object.assign(new Error('HTTP ' + r.status), { status: r.status }))));
  const el = (tag, cls, txt) => { const e = document.createElement(tag); if (cls) e.className = cls; if (txt != null) e.textContent = txt; return e; };
  const P0 = () => { try { return window.parent && window.parent !== window ? window.parent : null; } catch (e) { return null; } };
  const reduced = () => !!(window.matchMedia && matchMedia('(prefers-reduced-motion: reduce)').matches);

  /* ---------- 共用 rAF(≤ 30 fps;分頁藏起來不叫;每個登記自己帶 visible;fast = 收合、展開那一兩秒每一格都叫，走完就拿掉) ---------- */
  const RAF = new Set(); let rafId = 0, rafLast = 0;
  function rafTick(t) {
    rafId = 0;
    if (document.hidden || !RAF.size) return;
    for (const r of [...RAF]) if (r.fast) try { r.cb(); } catch (e) { RAF.delete(r); }
    if (t - rafLast >= 33) { const dt = Math.min(0.1, (t - (rafLast || t)) / 1000); rafLast = t; for (const r of [...RAF]) if (r.on()) { try { r.cb(dt, t); } catch (e) { RAF.delete(r); } } }
    rafId = requestAnimationFrame(rafTick);
  }
  const rafKick = () => { if (!rafId && !document.hidden && RAF.size) { rafLast = 0; rafId = requestAnimationFrame(rafTick); } };
  document.addEventListener('visibilitychange', () => { if (!document.hidden) rafKick(); });

  /* ---------- 資料流:同一頁同一流一條請求 ---------- */
  const STREAMS = new Map(); // key `${id}/${stream}` → {data, ok, subs:Set, t, focus:Set}
  function streamOf(id, name) {
    const k = id + '/' + name; let s = STREAMS.get(k);
    if (!s) { s = { id, name, data: undefined, ok: null, subs: new Set(), t: 0, focus: new Set(), cad: 30 }; STREAMS.set(k, s); }
    return s;
  }
  // r44(9ad07 12-17;Andy「支援大部分瀏覽器」那封的第 2 件):取樣器沒回 os(Windows 主機不經取樣器、state=unsupported)⇒ 退讀主機清單的 os。
  //   外框讀一次 managed_host_candidates {kind:'test'}(ws.js hsCandLoad 同一支;只回名字、os,不回位址 / 帳號 / 鑰匙),主機名單變了才再讀;串流那台已有 os 不蓋
  const OSN = (v) => { const o = String(v || '').toLowerCase(); return /^(mac|macos|darwin|osx)$/.test(o) ? 'macos' : /^(win|windows)$/.test(o) ? 'windows' : /^linux$/.test(o) ? 'linux' : ''; };
  const HOS = { map: null, p: null, keys: '' };
  function hostOs(names) {
    const k = names.slice().sort().join('\n'); if (HOS.p || (HOS.map && HOS.keys === k)) return HOS.p || Promise.resolve(HOS.map);
    const o = owner(); if (!o) return Promise.resolve(HOS.map);
    HOS.keys = k; HOS.p = o.act('managed_host_candidates', { kind: 'test' }, '').then((r) => { const m = {}; for (const h of (r && Array.isArray(r.hosts) ? r.hosts : [])) if (h && typeof h.name === 'string' && OSN(h.os)) m[h.name] = OSN(h.os); HOS.map = m; return m; }, () => { HOS.map = HOS.map || {}; return HOS.map; }).finally(() => { HOS.p = null; });
    return HOS.p;
  }
  function withOs(r, m) { if (!m || !r || !Array.isArray(r.hosts)) return r; for (const h of r.hosts) if (h && typeof h.name === 'string' && !h.os && m[h.name]) h.os = m[h.name]; return r; }
  async function pull(s) {
    clearTimeout(s.t); s.t = 0;
    if (document.hidden) return; // 沒有頁面在前景就停;回來再讀
    try {
      const r = await get('/api/v1/plugins/' + encodeURIComponent(s.id) + '/data/' + encodeURIComponent(s.name));
      // 回什麼就給什麼(不包 data;18992 6e6786c313):{plugin_on, stream, asof, hosts};plugin_on:false = 外掛關著。取樣間隔逐台給 ⇒ 取最短的(最少 5 秒)
      if (s.name === 'host.samples@1' && r && Array.isArray(r.hosts) && r.hosts.some((h) => h && !h.os)) withOs(r, await hostOs(r.hosts.map((h) => h && h.name).filter(Boolean)));
      s.ok = true; s.data = r; s.on = !(r && r.plugin_on === false);
      const C = (r && Array.isArray(r.hosts) ? r.hosts : []).map((h) => Number(h && h.cadence_s)).filter((n) => n > 0);
      s.cad = Math.max(5, C.length ? Math.min(...C) : Number(r && r.cadence_s) || 30);
    } catch (e) { s.ok = false; s.data = null; s.cad = 120; } // 403(使用者的頁 / 席的憑證)、404(舊 aibd)⇒ 主機列不出現
    for (const cb of [...s.subs]) { try { cb(s.data); } catch (e) { /* 一個訂閱壞了不連累別的 */ } }
    if (s.subs.size) s.t = setTimeout(() => pull(s), (s.focus.size ? 10 : s.cad) * 1000);
  }
  document.addEventListener('visibilitychange', () => { if (!document.hidden) for (const s of STREAMS.values()) if (s.subs.size && !s.t) pull(s); });

  /* ---------- 心跳 plugin_watch(18992 r4 §8):有人在看才取樣;45 秒內要再送一次，藏起來送 visible:false ---------- */
  const WATCH = new Map(); // id → {t, focus, on}
  function beat(id) {
    const w = WATCH.get(id); if (!w) return;
    clearTimeout(w.t); w.t = 0;
    const vis = !document.hidden, o = owner(), body = { id, visible: vis }; if (vis && w.focus) body.focus = w.focus;
    if (o) o.act('plugin_watch', body, '').then((r) => { if (r && typeof r.plugin_on === 'boolean' && r.plugin_on !== w.on) { w.on = r.plugin_on; HB.paint(); } }, () => { /* 舊 aibd 沒有心跳 */ });
    if (vis) w.t = setTimeout(() => beat(id), 40000);
  }
  const watchOn = (id) => { if (!WATCH.has(id)) { WATCH.set(id, { t: 0, focus: null, on: null }); beat(id); } };
  document.addEventListener('visibilitychange', () => { for (const id of WATCH.keys()) beat(id); });

  /* ---------- ctx ---------- */
  const owner = () => { const p = P0(); return (p && p.r40owner) || window.r40owner || null; };
  function makeCtx(plug, extra) {
    let dead = false;
    const perm = (plug.permissions && Array.isArray(plug.permissions.acts)) ? plug.permissions.acts : [];
    const data = (plug.permissions && Array.isArray(plug.permissions.data)) ? plug.permissions.data : [];
    const offs = new Set();
    const act = async (type, body) => {
      if (dead) throw Object.assign(new Error('unmounted'), { code: 'unmounted' });
      const o = owner(); if (!o) throw Object.assign(new Error('not_wired'), { code: 'not_wired' });
      return o.act(type, body || {}, '', [['外掛', plug.title || plug.id]]);
    };
    const ctx = {
      key: extra && extra.key, slot: extra && extra.slot,
      get visible() { return !dead && !document.hidden && (!extra || !extra.visible || extra.visible()); },
      get reducedMotion() { return reduced(); },
      get lang() { return document.documentElement.lang || 'zh-TW'; },
      get theme() { const h = document.documentElement; return { theme: h.dataset.theme || 'dark', accent: h.dataset.accent || 'gold' }; },
      get style() { return HB.P.style; },
      get look() { return HB.lookRO || (HB.lookRO = Object.freeze(Object.assign({}, HB.look))); }, // 主機列的樣子(唯讀;外掛照它算放大三層、螢幕顯示哪幾項、標誌光效)
      read(name) { if (!data.includes(name)) return Promise.reject(Object.assign(new Error('not_declared'), { code: 'not_declared' })); const s = streamOf(plug.id, name); return s.ok === null ? pull(s).then(() => s.data) : Promise.resolve(s.data); },
      subscribe(name, cb) {
        if (dead || !data.includes(name)) return () => {};
        const s = streamOf(plug.id, name); s.subs.add(cb);
        if (s.ok !== null) { try { cb(s.data); } catch (e) { /* 照樣訂 */ } } else if (!s.t) pull(s);
        const off = () => { s.subs.delete(cb); offs.delete(off); }; offs.add(off); return off;
      },
      act(type, body) { if (!perm.includes(type)) return Promise.reject(Object.assign(new Error('not_permitted'), { code: 'not_permitted' })); return act(type, body); },
      // 外掛自己的設定(plugin_settings,18992 3a7f9d108b):get ⇒ values(每一項都有);set(patch) ⇒ 只改給的鍵(null = 回預設),先讀 revision 再送;錯誤帶 HTTP 狀態
      //   aib-host 的設定由外框面板讀寫(外掛從 ctx.look 拿),它自己不叫這兩支。plugin_store_* 還沒有 ⇒ store 照舊 not_wired
      settings: { get: () => post('/api/v1/act', { type: 'plugin_settings_get', id: plug.id }).then((j) => j && j.values),
        set: (patch) => post('/api/v1/act', { type: 'plugin_settings_get', id: plug.id }).then((j) => post('/api/v1/act', { type: 'plugin_settings_set', id: plug.id, expected_revision: j.revision, patch })).then((j) => j && j.values) },
      store: { get: () => Promise.reject(Object.assign(new Error('not_wired'), { code: 'not_wired' })), set: () => Promise.reject(Object.assign(new Error('not_wired'), { code: 'not_wired' })) },
      watch(o) {
        const f = o && o.focus ? String(o.focus) : null;
        for (const s of STREAMS.values()) if (s.id === plug.id) { const had = s.focus.size; if (f) s.focus.add(f); else s.focus.clear(); if (!had && s.focus.size && s.subs.size) pull(s); }
        if (!WATCH.has(plug.id)) WATCH.set(plug.id, { t: 0, focus: null, on: null });
        WATCH.get(plug.id).focus = f; beat(plug.id); // focus = 主機暱稱;沒有就不帶這個鍵
      },
      // r45:主機列那一格的系統標誌三層光(外框畫的):外掛在 ctx.raf 裡送光暈 opacity / 光環角度 / 圖案 opacity,外框直接改那三層(null = 這次不改)
      badge(o, a, l) { if (!dead && extra && extra.badge) extra.badge(o, a, l); },
      raf(cb) { if (dead) return () => {}; const r = { cb, on: () => ctx.visible }; RAF.add(r); rafKick(); const off = () => { RAF.delete(r); offs.delete(off); }; offs.add(off); return off; },
      open(target) { if (!dead) openTarget(plug, target, extra); },
      _kill() { dead = true; for (const f of [...offs]) f(); },
    };
    return ctx;
  }
  function openTarget(plug, target, extra) {
    const p = P0();
    if (target === 'panel' && extra && extra.key) return HB.panel(extra.key);
    if (target === 'page') { try { if (p && !p.document.querySelector('#lbp.up[aria-label="主機"]') && typeof p.lbOpen === 'function') p.lbOpen('host'); } catch (e) { /* 外框沒有 */ } return; }
    if (target === 'add_host') { try { if (p && p.r40host && p.r40host.addHost) p.r40host.addHost(); else if (p && typeof p.lbOpen === 'function') p.lbOpen('host'); } catch (e) { /* 外框沒有 */ } }
  }

  /* ---------- 登記(規格 §2.2:第一方照 reg,mount 多收 ctx) ---------- */
  const REG = new Map();
  let installed = null; // aibd 外掛清單:Map id → on;舊 aibd 沒清單 = null
  function reg(d) { if (!d || !d.id || d.slot !== 'hostbar') return; REG.set(d.id, d); HB.want(d); }
  get('/api/v1/plugins').then((L) => { const A = Array.isArray(L) ? L : (L && L.plugins) || []; installed = new Map(A.filter((x) => x && x.name).map((x) => [String(x.name), x.on !== false])); HB.paint(); }, () => { installed = null; HB.paint(); });
  // 開關:資料流 / 心跳說 plugin_on:false 為準;GET /api/v1/plugins 那一列 on:false 也算關(null = 開關檔讀不到，看資料流)
  // 外掛管理那邊按開 / 關(r40-plug.js plugin_set 成功後叫;9ad07 r42 派 3):不等下一輪取樣(最多 30–120 秒)或心跳(40 秒),
  //   當下把開關記下、送一次心跳(開了 aibd 才開始取樣)、重讀這個外掛的資料流、重畫;一次性，不是計時器
  function pluginChanged(id, on) {
    id = String(id || ''); if (!id) return; on = on !== false;
    if (installed) installed.set(id, on);
    const w = WATCH.get(id); if (w) { w.on = on; beat(id); }
    for (const s of STREAMS.values()) if (s.id === id) { s.on = on; if (s.subs.size) pull(s); }
    HB.paint();
  }
  const pluginOn = (id) => { const w = WATCH.get(id); if (w && w.on === false) return false; for (const s of STREAMS.values()) if (s.id === id && s.on === false) return false; return installed ? installed.get(id) !== false : true; };

  /* ---------- 主機列 ---------- */
  const ICON = {
    v: '<svg viewBox="0 0 20 20" aria-hidden="true"><rect x="6" y="2" width="8" height="16" rx="2"/><circle cx="10" cy="14" r="1.6"/><path d="M8 5h4M8 7.5h4"/></svg>',
    h: '<svg viewBox="0 0 20 20" aria-hidden="true"><rect x="2" y="6" width="16" height="8" rx="2"/><circle cx="14.5" cy="10" r="1.6"/><path d="M5 8.5v3M7.5 8.5v3"/></svg>',
    add: '<svg viewBox="0 0 20 20" aria-hidden="true"><rect x="3" y="5" width="14" height="10" rx="2"/><path d="M10 7.5v5M7.5 10h5"/></svg>',
  };
  // 版面:瀏覽器存的 {v:1,…} 跟 aibd 存的 {open, fix, order, style} 同一支整理;不像樣 ⇒ null
  const hbNorm = (p) => (p && typeof p === 'object' ? { v: 1, open: p.open === true, fix: Array.isArray(p.fix) ? p.fix.map(String) : null, order: Array.isArray(p.order) ? p.order.map(String) : [], style: p.style === 'h' ? 'h' : 'v' } : null);
  const hbOld = () => { try { const p = JSON.parse(localStorage.getItem(KEY) || 'null'); return p && p.v === 1 ? hbNorm(p) : null; } catch (e) { return null; } }; // 壞的照預設
  /* ---------- 版面存 aibd(page_prefs hostbar;照 r40-widgets.js chatbar) ---------- */
  const post = (p, b) => fetch(p, { method: 'POST', headers: tabH({ Authorization: 'Bearer ' + tok(), 'Content-Type': 'application/json' }), body: JSON.stringify(b), cache: 'no-store', credentials: 'omit' }).then((r) => (r.ok ? r.json() : Promise.reject(Object.assign(new Error('HTTP ' + r.status), { status: r.status }))));
  const PF = { rev: 0, srv: false, q: Promise.resolve() };
  const pfGet = () => get('/api/v1/prefs/hostbar').then((j) => { if (!j || j.name !== 'hostbar' || !j.value || typeof j.value !== 'object' || Array.isArray(j.value) || !Number.isFinite(j.revision)) throw new Error('prefs hostbar'); return j; });
  const pfPut = (value) => post('/api/v1/act', { type: 'prefs_set', name: 'hostbar', expected_revision: PF.rev, value }).then((r) => { PF.rev = Number(r && r.revision) || PF.rev + 1; });
  const lsDrop = () => { try { localStorage.removeItem(KEY); } catch (e) { /* 刪不了:下次再刪 */ } };
  // 存:照順序一筆一筆送;409 ⇒ 重讀 revision 再送這一頁的(本人剛排的為準)
  function pfSave(value) { PF.q = PF.q.then(() => pfPut(value)).catch(async (e) => { if (e.status !== 409) throw e; PF.rev = (await pfGet()).revision; return pfPut(value); }).catch((e) => console.warn('r40: 主機列版面沒存進 AIB', e)); }
  async function hbLoad() {
    let j; try { j = await pfGet(); } catch (e) { return false; } // 舊 aibd:照舊用瀏覽器
    PF.srv = true; PF.rev = j.revision;
    const take = (v) => { const n = hbNorm(v); if (n) { Object.assign(HB.P, n); if (!HB.fx) HB.fk = HB.fo = null; HB.restyle(); } }; // r45:外觀也從這一份讀(欄位名定了才讀;不像樣的值 hbLookFix 換回預設)
    if (j.revision || Object.keys(j.value).length) { take(j.value); lsDrop(); return true; }
    const o = hbOld(); if (!o) { lsDrop(); return true; }
    const was = { open: o.open, fix: o.fix, order: o.order, style: o.style };
    try { await pfPut(was); lsDrop(); } catch (e) {
      if (e.status === 409) { try { const k = await pfGet(); PF.rev = k.revision; take(k.value); lsDrop(); } catch (x) { /* 讀不到就先用這台的 */ } } // 其他(403 等):key 留著下次再搬
    }
    return true;
  }
  // 外掛開著、讀得到、但 0 台(預覽沒有主機清單):主機列照出，只留 ＋ 和這一行灰字(9ad07 r41 #8;R22 四語)
  const HB_NONE = { 'zh-TW': '還沒有其他主機，按 ＋ 加一台', en: 'No other hosts yet. Press ＋ to add one', ja: 'ほかのホストはまだありません。＋ で追加できます', ko: '아직 다른 호스트가 없습니다. ＋ 를 눌러 추가하세요' };
  // 預覽(GET /api/v1/version 的 preview: true;18992 api.rs)不連主機:灰字和 ＋ 的「加一台」都改說這句(9ad07 q_6303b68c)
  const HB_PV = { 'zh-TW': '預覽不連主機', en: 'The preview does not connect to hosts', ja: 'プレビューはホストに接続しません', ko: '미리보기는 호스트에 연결하지 않습니다' };
  const hbSay = (T) => { const L = document.documentElement.lang || ''; return T[L] || T[L.slice(0, 2)] || T['zh-TW']; };
  const hbNone = () => hbSay(HB.pv ? HB_PV : HB_NONE);
  // 只問一次;讀不到 / 舊 aibd 沒有這個欄位 = 不是預覽
  const pvLoad = () => { if (HB.pvQ) return; HB.pvQ = get('/api/v1/version').then((v) => { const pv = !!(v && v.preview === true); if (pv !== HB.pv) { HB.pv = pv; HB.paint(); } }, () => {}); };
  // r45 沙發(39ac5 12-17,9ad07 SPEC-hostbar-look 1758a101、VIEW-hostsofa5;Andy「沙發很好」):樣子的設定 = 一個物件,畫面全靠 CSS 變數。
  //   之後「＋」面板存進 page_prefs hostbar.look(驗證在 aibd);這一顆只用預設,不讀不存
  //   r45 定稿(FINAL-hostsofa ce1c07d5、SPEC b3b9f978):滑過放大 100–320%、滑出速度 ms 60–800(滑過放大、回去、「＜」展開共用);
  //   系統標誌 os 0 不顯示 / 1 小 14 / 2 標準 17、標誌光效 fx 0 關 / 1 呼吸 / 2 呼吸＋繞光;螢幕顯示 m 記憶體 / dk 空間 / tp 溫度 / who 誰在用 / ago 幾秒前讀的;busy 使用中的燈會閃。
  //   標誌、螢幕、燈三組照規格屬於 aib-host 外掛的設定(ctx.settings 還沒接上),存檔欄位由 18992 定;先放這一個物件，讀寫都走 hbLookFix 一處
  const HB_LOOK = { size: 100, zoom: 160, ms: 180, gap: 12, pos: 'r', lean: 'l', deg: 4, sofa: false, thick: 2, color: '', os: 2, fx: 2, txt: 'none', m: true, dk: true, tp: true, who: true, ago: true, busy: true, bad: true };
  // 每一項能放的值(數字 [最小, 最大];字串 = 能選的;布林照預設的型別)。不認得的鍵、型別不對、超出範圍 ⇒ 用預設，不帶進來
  const HB_RANGE = { size: [80, 150], zoom: [100, 320], ms: [60, 800], gap: [6, 28], deg: [1, 10], thick: [1, 3], os: [0, 2], fx: [0, 2], pos: ['l', 'c', 'r'], lean: ['l', 'n', 'r'], txt: ['none', 'name', 'cpu'] };
  const hbLookFix = (o) => { const L = Object.assign({}, HB_LOOK); if (!o || typeof o !== 'object') return L; for (const k of Object.keys(HB_LOOK)) { const v = o[k], R = HB_RANGE[k];
    if (typeof R === 'object' && typeof R[0] === 'number') { if (Number.isInteger(v) && v >= R[0] && v <= R[1]) L[k] = v; } else if (R) { if (R.includes(v)) L[k] = v; } else if (k === 'color') { if (v === '' || hbOkc(v)) L[k] = v ? v.toLowerCase() : ''; } else if (typeof v === typeof HB_LOOK[k]) L[k] = v; } return L; };
  const hbOkc = (v) => typeof v === 'string' && /^#[0-9a-f]{6}$/i.test(v);
  // 變數:--hb-k 大小倍率、--hb-zoom 滑過倍率、--hb-gap 卡與卡的間距(px)、--hb-tilt 後仰角(橫式 0.7 倍)、--hb-thick 坐墊厚度、--sofa-tint 沙發顏色(過 #rrggbb 才放)
  const hbLookVars = (L, style) => { const tilt = (L.lean === 'l' ? -1 : L.lean === 'r' ? 1 : 0) * L.deg * (style === 'h' ? 0.7 : 1); return { '--hb-k': String(L.size / 100), '--hb-zoom': String(L.zoom / 100), '--hb-gap': L.gap + 'px', '--hb-tilt': Math.round(tilt * 100) / 100 + 'deg', '--hb-thick': String(L.thick), '--sofa-tint': hbOkc(L.color) ? L.color.toLowerCase() : '', '--hb-ms': L.ms + 'ms', '--hb-os': L.os ? (L.os === 1 ? 14 : 17) + 'px' : '' }; };
  // r45「＋」主機列設定面板的字(四語,R22;定稿 FINAL-hostsofa ce1c07d5 三個分頁)。系統名是產品名，四語都一樣
  const HB_SW = {
    title: ['主機列設定', 'Host bar settings', 'ホストバーの設定', '호스트 바 설정'], close: ['關閉', 'Close', '閉じる', '닫기'],
    add: ['＋ 加一台主機', '＋ Add a host', '＋ ホストを追加', '＋ 호스트 추가'],
    tHosts: ['主機', 'Hosts', 'ホスト', '호스트'], tLook: ['外觀', 'Look', '外観', '모양'], tShow: ['顯示', 'Display', '表示', '표시'],
    fixed: ['固定', 'Pinned', '固定', '고정'], folded: ['收合', 'Folded', '折りたたむ', '접기'], up: ['往前', 'Move earlier', '前へ', '앞으로'], down: ['往後', 'Move later', '後ろへ', '뒤로'],
    sBusy: ['使用中', 'In use', '使用中', '사용 중'], sIdle: ['閒著', 'Idle', '待機中', '유휴'], sOff: ['連不上', 'Offline', '接続できません', '연결 안 됨'],
    hostsNote: ['收合的按膠囊左邊的「＜」才出來;直接拖主機也能換位置。', 'Folded hosts show up when you press "＜" on the left of the capsule. You can also drag a host to move it.', '折りたたんだホストはカプセル左の「＜」で表示されます。ホストをドラッグしても並べ替えられます。', '접힌 호스트는 캡슐 왼쪽의 「＜」를 누르면 나옵니다. 호스트를 끌어서 순서를 바꿀 수도 있습니다.'],
    size: ['主機大小', 'Host size', 'ホストの大きさ', '호스트 크기'], zoom: ['滑過放大', 'Zoom on hover', 'ホバーで拡大', '마우스를 올리면 확대'], ms: ['放大的快慢', 'Zoom speed', '拡大の速さ', '확대 속도'], msU: [' 毫秒', ' ms', ' ミリ秒', '밀리초'],
    gap: ['間距', 'Spacing', '間隔', '간격'], dir: ['主機方向', 'Orientation', '向き', '방향'], v: ['直立', 'Upright', '縦', '세로'], h: ['橫式(平板)', 'Landscape (tablet)', '横(タブレット)', '가로(태블릿)'],
    pos: ['位置', 'Position', '位置', '위치'], pl: ['靠左', 'Left', '左寄せ', '왼쪽'], pc: ['置中', 'Center', '中央', '가운데'], pr: ['靠右', 'Right', '右寄せ', '오른쪽'],
    lean: ['往哪邊躺', 'Lean', '傾ける向き', '기울이는 방향'], ll: ['左', 'Left', '左', '왼쪽'], ln: ['坐直', 'Upright', 'まっすぐ', '똑바로'], lr: ['右', 'Right', '右', '오른쪽'], deg: ['躺多少', 'Lean angle', '傾きの角度', '기울기 각도'],
    style: ['樣式', 'Style', 'スタイル', '스타일'], sofa: ['沙發', 'Sofa', 'ソファ', '소파'], classic: ['經典(預設)', 'Classic (default)', 'クラシック(既定)', '클래식(기본)'],
    thick: ['坐墊厚度', 'Cushion', 'クッションの厚さ', '쿠션 두께'], th1: ['薄', 'Thin', '薄い', '얇게'], th2: ['中', 'Medium', '普通', '보통'], th3: ['厚', 'Thick', '厚い', '두껍게'],
    color: ['沙發顏色', 'Sofa color', 'ソファの色', '소파 색'], cTheme: ['跟著佈景', 'Follow theme', 'テーマに合わせる', '테마 따라'], cRose: ['粉玫瑰金', 'Rose gold', 'ローズゴールド', '로즈 골드'], cPick: ['自訂沙發顏色', 'Custom sofa color', 'ソファの色を選ぶ', '소파 색 직접 고르기'],
    os: ['系統標誌', 'OS badge', 'OS マーク', 'OS 표시'], os0: ['不顯示', 'Hide', '表示しない', '숨김'], os1: ['小', 'Small', '小', '작게'], os2: ['標準', 'Standard', '標準', '보통'],
    fx: ['標誌光效', 'Badge glow', 'マークの光', '표시 빛'], fx0: ['關', 'Off', 'オフ', '끔'], fx1: ['呼吸', 'Breathe', '呼吸', '숨쉬기'], fx2: ['呼吸＋繞光', 'Breathe + orbit', '呼吸＋回る光', '숨쉬기 + 회전'],
    txt: ['底下的字', 'Label below', '下の文字', '아래 글자'], txN: ['不顯示', 'None', 'なし', '없음'], txName: ['名稱', 'Name', '名前', '이름'], txCpu: ['CPU', 'CPU', 'CPU', 'CPU'],
    scr: ['螢幕顯示', 'On screen', '画面に表示', '화면 표시'], m: ['記憶體', 'Memory', 'メモリ', '메모리'], dk: ['空間', 'Disk', 'ディスク', '디스크'], tp: ['溫度', 'Temperature', '温度', '온도'],
    who: ['誰在用', 'Who is using it', '使っている人', '사용 중인 사람'], ago: ['幾秒前讀的', 'Seconds since read', '何秒前の値か', '몇 초 전 값인지'],
    busy: ['使用中的狀態燈會閃', 'Blink the status light while in use', '使用中は状態ランプを点滅', '사용 중이면 상태 표시등 깜빡임'],
    bad: ['連不上的變灰、坐直、掛紅色驚嘆號', 'Gray out offline hosts, sit them upright and show a red "!"', '接続できないホストはグレーにして、まっすぐ座らせ、赤い「!」を付ける', '연결 안 되는 호스트는 회색으로, 똑바로 앉히고, 빨간 「!」 표시'],
    live: ['改了馬上生效', 'Changes apply right away', '変更はすぐ反映されます', '바꾸면 바로 적용됩니다'],
    unsaved: ['外觀還存不進 AIB,重新整理會回到預設', 'The look can\'t be saved to AIB yet; reloading resets it', '外観はまだ AIB に保存できません。再読み込みで元に戻ります', '모양은 아직 AIB에 저장되지 않습니다. 새로고침하면 기본값으로 돌아갑니다'],
    failed: ['外觀剛才沒存進 AIB,再改一次會重送', 'The look wasn\'t saved to AIB; change it again to retry', '外観を AIB に保存できませんでした。もう一度変えると送り直します', '모양을 AIB에 저장하지 못했습니다. 다시 바꾸면 다시 보냅니다'],
    failedShow: ['這一頁的設定剛才沒存進 AIB,再改一次會重送', 'These settings weren\'t saved to AIB; change one again to retry', 'このページの設定を AIB に保存できませんでした。もう一度変えると送り直します', '이 페이지의 설정을 AIB에 저장하지 못했습니다. 다시 바꾸면 다시 보냅니다'],
    unsavedShow: ['這一頁的設定還存不進 AIB,重新整理會回到預設', 'These settings can\'t be saved to AIB yet; reloading resets them', 'このページの設定はまだ AIB に保存できません。再読み込みで元に戻ります', '이 페이지의 설정은 아직 AIB에 저장되지 않습니다. 새로고침하면 기본값으로 돌아갑니다'],
    reset: ['恢復預設', 'Reset', '初期設定に戻す', '기본값으로'],
  };
  const hbW = (k) => { const L = (document.documentElement.lang || '').toLowerCase(), i = /^en/.test(L) ? 1 : /^ja/.test(L) ? 2 : /^ko/.test(L) ? 3 : 0; return HB_SW[k][i]; };
  // 外觀存檔:page_prefs 獨立的 hostbar_look(18992 8af2094122、9ad07 q_2af7abac;不塞進 hostbar,退回舊版時 hostbar 才存得了)。
  //   整個物件一起送、每個鍵都要有、都是整數;沒設過讀到 {} ⇒ 用預設。滑出速度頁面叫 ms,存檔叫 speed。
  //   系統標誌 / 光效 / 底下的字 / 螢幕顯示 / 燈 / 連不上的樣子屬於 aib-host 外掛的設定(plugin_settings),不在這一份
  const HB_PAGE_KEYS = ['size', 'zoom', 'gap', 'pos', 'lean', 'deg', 'sofa', 'thick', 'color', 'ms'];
  const lookOut = (L) => { const o = {}; for (const k of HB_PAGE_KEYS) o[k === 'ms' ? 'speed' : k] = L[k]; return o; };
  const lookIn = (v) => { const o = {}; for (const k of HB_PAGE_KEYS) { const s = k === 'ms' ? 'speed' : k; if (Object.prototype.hasOwnProperty.call(v, s)) o[k] = v[s]; } return o; };
  const LF = { rev: 0, srv: false, err: false, q: Promise.resolve() };
  const lfGet = () => get('/api/v1/prefs/hostbar_look').then((j) => { if (!j || j.name !== 'hostbar_look' || !j.value || typeof j.value !== 'object' || Array.isArray(j.value) || !Number.isFinite(j.revision)) throw new Error('prefs hostbar_look'); return j; });
  const lfPut = (value) => post('/api/v1/act', { type: 'prefs_set', name: 'hostbar_look', expected_revision: LF.rev, value }).then((r) => { LF.rev = Number(r && r.revision) || LF.rev + 1; });
  // 讀一次(打開頁面時);讀不到 = aibd 太舊,面板照實寫「還存不進」。使用者在讀回來之前就改了 ⇒ 不蓋掉他改的
  async function lookLoad() {
    let j; try { j = await lfGet(); } catch (e) { return false; }
    LF.srv = true; LF.rev = j.revision;
    if (!HB.lookDirty && Object.keys(j.value).length) { HB.look = hbLookFix(Object.assign({}, HB.look, lookIn(j.value))); HB.lookRO = null; HB.restyle(); }
    HB.ftSay(); return true;
  }
  // 「顯示」分頁 = aib-host 外掛的設定(plugin_settings,18992 3a7f9d108b plugin_settings.rs;9ad07 q_2af7abac)。面板在外框，由外框讀寫;外掛照舊從 ctx.look 拿外框併好的那一份
  //   讀:act plugin_settings_get {id},values 每一項都有(沒設過 = 預設);存:plugin_settings_set {id, expected_revision, patch} 只送改了的鍵;409 重讀再送;失敗照實寫
  //   頁面的鍵 → 存檔的鍵(列舉照順序 0 / 1 / 2;不認得的值 hbLookFix 換回預設)
  const PS_MAP = { os: ['badge', ['off', 'small', 'normal']], fx: ['badge_light', ['off', 'breathe', 'orbit']], txt: ['label'], busy: ['busy_lamp'], bad: ['offline_look'], m: ['show_mem'], dk: ['show_disk'], tp: ['show_temp'], who: ['show_user'], ago: ['show_age'] };
  const psOut = (k, v) => { const E = PS_MAP[k][1]; return E ? E[v] : v; };
  const psIn = (vals) => { const o = {}; for (const k in PS_MAP) { const [s, E] = PS_MAP[k]; if (vals && Object.prototype.hasOwnProperty.call(vals, s)) o[k] = E ? E.indexOf(vals[s]) : vals[s]; } return o; };
  const PS = { rev: 0, srv: false, err: false, q: Promise.resolve() };
  const psGet = () => post('/api/v1/act', { type: 'plugin_settings_get', id: 'aib-host' }).then((j) => { if (!j || j.id !== 'aib-host' || !j.values || typeof j.values !== 'object' || Array.isArray(j.values) || !Number.isFinite(j.revision)) throw new Error('plugin_settings aib-host'); return j; });
  const psPut = (patch) => post('/api/v1/act', { type: 'plugin_settings_set', id: 'aib-host', expected_revision: PS.rev, patch }).then((r) => { PS.rev = Number(r && r.revision) || PS.rev + 1; });
  async function psLoad() {
    let j; try { j = await psGet(); } catch (e) { return false; } // aibd 太舊 / 不收 ⇒ 顯示分頁照實寫「還存不進」
    PS.srv = true; PS.rev = j.revision;
    if (!HB.lookDirty) { const n = hbLookFix(Object.assign({}, HB.look, psIn(j.values))); if (JSON.stringify(n) !== JSON.stringify(HB.look)) { HB.look = n; HB.lookRO = null; HB.restyle(); } }
    HB.ftSay(); return true;
  }
  const HB_PLUG_KEYS = ['size', 'zoom', 'fx', 'm', 'dk', 'tp', 'who', 'ago', 'busy', 'txt', 'bad']; // 改了要重掛外掛的(放大三層、螢幕顯示、標誌光效、燈、底下的字、連不上的樣子)
  const OSN_TXT = { macos: 'Mac', windows: 'Windows', linux: 'Linux' };
  // 不擋字(uiux 2D;Andy 12-23「就是字打到那裡時，他要要自動向上緩升移動一直到送出，才再緩降回來」「也要考量他會展開」
  //   「緩升太快，升上報要逐步整個快隱藏，只剩一點點點點的小輪廓即可，客戶把字縮回，小電腦要再緩緩降下來也要逐步從快隱藏顯示回來」):
  //   量字不數字數:一份看不見、樣子一樣的字排一次,看和主機列同高的那一行右邊到哪裡;快碰到就開始升,位置和深淺一起走。升得慢,所以越慢越早開始(lead)。
  //   字縮回去(比開始升的地方再退四個字才算,邊界上不會一直閃)、送出、清空 ⇒ 同一段倒著走。滑鼠移上去、鍵盤停上去、面板開著 ⇒ 先變清楚
  /** L = 每一段字的框 [{l,r,t,b}](跟輸入框外層同一個座標);B = {a, b 主機列左右, top 輸入框內緣, cov 主機列蓋到哪裡, lead 提早多少} */
  const hbHit = (L, B) => L.some((c) => c.t < B.cov + 2 && c.b > B.top && c.r + B.lead >= B.a && c.l <= B.b);
  let MIR = null; const MIR_CSS = ['font', 'letterSpacing', 'wordSpacing', 'lineHeight', 'textIndent', 'textAlign', 'direction', 'tabSize', 'padding', 'wordBreak', 'lineBreak'];
  function hbLines(t) {
    if (!MIR) { MIR = el('div', 'hbmir'); MIR.setAttribute('aria-hidden', 'true'); MIR.setAttribute('data-no-t', ''); }
    if (!MIR.isConnected) document.body.append(MIR);
    const c = getComputedStyle(t); for (const k of MIR_CSS) if (MIR.style[k] !== c[k]) MIR.style[k] = c[k];
    MIR.style.width = t.clientWidth + 'px'; MIR.textContent = t.value; const n = MIR.firstChild; if (!n) return [];
    const M = MIR.getBoundingClientRect(), r = document.createRange(), x = t.offsetLeft + t.clientLeft - M.left, y = t.offsetTop + t.clientTop - t.scrollTop - M.top; r.selectNodeContents(n);
    const o = [...r.getClientRects()].map((q) => ({ l: q.left + x, r: q.right + x, t: q.top + y, b: q.bottom + y })); MIR.textContent = ''; return o;
  }
  const HB = {
    P: hbOld() || { v: 1, open: false, fix: null, order: [], style: 'v' },
    look: hbLookFix(null), lookOn: '', lookRO: null,
    save() { const P = HB.P; if (PF.srv) return pfSave(Object.assign({ open: P.open, fix: P.fix ? P.fix.slice() : null, order: P.order.slice(), style: P.style })); try { localStorage.setItem(KEY, JSON.stringify(P)); } catch (e) { /* 存不了就只這一頁 */ } },
    plug: null, keys: [], cells: new Map(), root: null, pop: null, tip: null, sel: null, panelOff: null, hov: null,
    pv: false, pvQ: null,
    want(d) { pvLoad(); HB.plug = d; watchOn(d.id); const s = streamOf(d.id, d.stream); s.subs.add(HB.onData); if (s.ok !== null) HB.onData(s.data); else pull(s); },
    onData(D) {
      const d = HB.plug; if (!d) return;
      const L = D == null ? [] : (d.hosts ? d.hosts(D) : []);
      HB.keys = L.map(String); HB.paint();
    },
    build() {
      if (HB.root) return HB.root;
      const r = el('div', 'hb'); r.setAttribute('role', 'toolbar'); r.setAttribute('aria-label', '主機');
      const arw = el('button', 'hbarw'); arw.type = 'button'; arw.dataset.hb = 'arw'; arw.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 5l7 7-7 7"/></svg>'; // 跟上緣 .cbarw 同一個箭頭(r45 膠囊)
      const fold = el('div', 'hbz hbfold'), bar = el('span', 'hbbar'), fix = el('div', 'hbz hbfix');
      fold.dataset.hbz = 'fold'; fix.dataset.hbz = 'fix'; bar.setAttribute('aria-hidden', 'true');
      const add = el('button', 'hbadd', '＋'); add.type = 'button'; add.dataset.hb = 'add'; add.title = hbW('title'); add.setAttribute('aria-label', hbW('title')); add.setAttribute('aria-haspopup', 'dialog'); add.setAttribute('aria-expanded', 'false');
      // r45:「＋」開主機列設定面板(原本的小膠囊選單拿掉;直立 / 橫式、加主機都併進面板)
      const sp = el('div', 'hbset'); sp.hidden = true; sp.setAttribute('role', 'dialog'); sp.setAttribute('aria-label', hbW('title'));
      sp.addEventListener('click', (e) => HB.setClick(e)); sp.addEventListener('input', (e) => HB.setInput(e)); sp.addEventListener('change', (e) => HB.setChange(e)); sp.addEventListener('keydown', (e) => HB.setKey(e));
      const none = el('span', 'hbnone'); none.hidden = true; HB.al = el('span', 'hbal', '!'); HB.al.setAttribute('aria-hidden', 'true');
      r.append(arw, fold, bar, fix, none, add);
      const pop = el('div', 'hbpop'); pop.hidden = true; pop.setAttribute('role', 'dialog');
      const tip = el('div', 'hbtip'); tip.hidden = true; tip.setAttribute('role', 'tooltip');
      HB.root = r; HB.pop = pop; HB.tip = tip; HB.fold = fold; HB.fix = fix; HB.arw = arw; HB.add = add; HB.sp = sp; HB.none = none;
      r.addEventListener('click', HB.click); r.addEventListener('pointerover', HB.over); r.addEventListener('pointerleave', () => { HB.hov = null; HB.push(null); HB.showTip(); });
      r.addEventListener('focusin', (e) => { const c = e.target.closest && e.target.closest('[data-hbk]'); HB.push(c || null); }); r.addEventListener('focusout', (e) => { if (!r.contains(e.relatedTarget)) HB.push(HB.hov ? HB.cells.get(HB.hov) && HB.cells.get(HB.hov).el : null); });
      r.addEventListener('pointerdown', HB.down); for (const k of ['pointerenter', 'pointerleave', 'focusin', 'focusout']) r.addEventListener(k, () => setTimeout(HB.glow, 0));
      r.addEventListener('pointerdown', (e) => { HB.byMouse = e.pointerType !== 'touch'; if (e.button === 0) HB.holdDown = true; }); for (const k of ['pointerup', 'pointercancel']) document.addEventListener(k, () => { HB.holdDown = false; }, true);
      r.addEventListener('pointermove', (e) => { r.classList.remove('rest'); if (e.pointerType !== 'touch') HB.inAt = Date.now(); }); r.addEventListener('pointerleave', () => r.classList.remove('rest')); fold.addEventListener('scroll', () => HB.edge());
      for (const k of ['input', 'compositionupdate']) document.addEventListener(k, (e) => { if (e.target && e.target.id === 'inp') { if (k === 'input') HB.sync('input'); else setTimeout(() => HB.sync('input'), 0); } }, true);
      document.addEventListener('scroll', (e) => { if (e.target && e.target.id === 'inp') HB.sync(); }, true);
      fold.addEventListener('wheel', (e) => { if (fold.scrollWidth <= fold.clientWidth || Math.abs(e.deltaX) > Math.abs(e.deltaY)) return; e.preventDefault(); HB.wh = (HB.wh || 0) + e.deltaY; if (Math.abs(HB.wh) < (HB.pitch || 40)) return; fold.scrollLeft += Math.sign(HB.wh) * (HB.pitch || 40); HB.wh = 0; }, { passive: false }); // 收合段太長:滾輪左右捲，一次一台
      document.addEventListener('pointerdown', (e) => { if (!HB.root || HB.root.contains(e.target) || (HB.pop && HB.pop.contains(e.target)) || HB.sp.contains(e.target)) return; if (!HB.sp.hidden) HB.setOpen(false); setTimeout(HB.glow, 0); });
      document.addEventListener('keydown', (e) => { if (e.key === 'Escape') { if (!HB.sp.hidden) { HB.setOpen(false); HB.add.focus(); } else if (HB.sel) HB.panel(null); setTimeout(HB.glow, 0); } });
      return r;
    },
    host() { const t = document.getElementById('inp'); return t && t.parentElement; },
    place() {
      const h = HB.host(), t = document.getElementById('inp'); if (!h || !t || !HB.root) return;
      if (HB.root.parentElement !== h) { h.append(HB.root, HB.al, HB.pop, HB.tip, HB.sp); HB.holdDown = false; HB.play(); }
      const right = Math.max(0, h.clientWidth - (t.offsetLeft + t.offsetWidth)) + 18;
      // 寬度不蓋到輸入框上面那一排鈕(截圖 / 待決 / 指令):找它們最右邊，主機列左緣停在它右邊 12px;太窄就收合段自己捲
      const hr = h.getBoundingClientRect(); let lim = hr.left + 40, lim2 = lim; // lim2 = 升起來那個高度也不能碰到的(共同對話的按鈕離輸入框比較遠)
      for (const sib of h.parentElement ? h.parentElement.children : []) { if (sib === h) continue; const r = sib.getBoundingClientRect(); if (r.width && r.bottom > hr.top - 60 && r.top < hr.top + 4) for (const c of sib.querySelectorAll('button,a,[role=button]')) { const q = c.getBoundingClientRect(); if (!q.width || q.bottom <= hr.top - 60) continue; lim2 = Math.max(lim2, q.right + 12); if (r.bottom > hr.top - 30 && q.bottom > hr.top - 30) lim = Math.max(lim, q.right + 12); } }
      HB.mw = Math.max(160, Math.round(hr.right - right - lim)); HB.whole();
      // r45 位置(設定面板「靠左 / 置中 / 靠右」):右 = 貼輸入框右緣(原本);左 = 停在那一排鈕右邊;中 = 輸入框正中(.pc 往左挪自己一半)。主機面板、設定面板跟著同一邊
      const pos = HB.look.pos, rs = pos === 'r' ? right + 'px' : '', ls = pos === 'l' ? Math.round(lim - hr.left) + 'px' : pos === 'c' ? Math.round(t.offsetLeft + t.offsetWidth / 2) + 'px' : '';
      for (const x of [HB.root, HB.pop, HB.sp]) { if (x.style.right !== rs) x.style.right = rs; if (x.style.left !== ls) x.style.left = ls; if (x.classList.contains('pc') !== (pos === 'c')) x.classList.toggle('pc', pos === 'c'); }
      HB.side = Math.round(pos === 'c' ? 2 * (hr.left + t.offsetLeft + t.offsetWidth / 2 - lim2) : pos === 'l' && lim2 > lim ? 0 : hr.right - right - lim2); HB.sync();
    },
    // 主機列沒升起來時在哪裡:offset 不受 transform 影響(升著的時候量也一樣);置中是 translate 往左挪一半。
    //   low = 卡和標誌真的畫到哪裡(標誌往下多 4px);cov = 再加底下的字(升起來時那行字先收起,所以只算會不會擋,不算升多高)
    box(h, t) {
      const r = HB.root, w = HB.wide(), a = r.offsetLeft - (HB.look.pos === 'c' ? w / 2 : HB.look.pos === 'l' ? 0 : w - r.offsetWidth); let low = r.offsetTop + r.offsetHeight;
      for (const c of HB.cells.values()) { if (!c.el.offsetHeight) continue; let y = c.el.offsetHeight + (HB.look.os ? 4 : 0); for (let e = c.el; e && e !== h; e = e.offsetParent) y += e.offsetTop + (e.offsetParent && e.offsetParent !== h ? e.offsetParent.clientTop || 0 : 0); low = Math.max(low, y); }
      return { a, b: a + w, top: t.offsetTop + t.clientTop, low, cov: low + (HB.look.txt && HB.look.txt !== 'none' ? 14 : 0) };
    },
    // 收合、展開(Andy 12-23「也要緩開緩進」):fk = 現在展開到哪裡(0 收好、1 全開)。寬度、大小、深淺都只照 fk 算，一格一格一起走;走到一半再按就從現在的 fk 走回去。
    //   不用 CSS transition:那樣寬度、內距、深淺各走各的，中途會切到卡、會跳;節點被重畫拿下來再放回去也不會斷
    fk: null, fo: null, fx: null, fR: { fast: true, on: () => false, cb: () => HB.slide() }, fW: 0, mw: 160, pitch: 0, wh: 0, byMouse: true,
    wide() { const w = HB.root.offsetWidth; return HB.fx ? Math.max(w, w + (HB.fx.to - (reduced() ? 1 : HB.fk)) * HB.fW) : w; }, // 會佔多寬:展開中照展開完的算(邊展開邊升)，收合中照現在的
    pose() {
      const s = HB.fold.style, k = HB.fk; if (!HB.fx) { s.marginLeft = s.transform = s.opacity = ''; return; }
      const low = reduced(), z = low ? 1 : k; // 減少動態效果:位置一次讓好，只有深淺慢慢變
      s.marginLeft = Math.round((-16 - (1 - z) * HB.fW) * 100) / 100 + 'px'; s.transform = z === 1 ? 'none' : 'scale(' + z.toFixed(4) + ')'; s.opacity = String(low ? k : Math.max(0, Math.min(1, (k - .12) / .76)));
    },
    turn(open, still) {
      const r = HB.root, to = open ? 1 : 0; if (HB.fo === to && !(still && HB.fx)) return; const first = HB.fk === null; HB.fo = to;
      if (still || first) { HB.fx = null; HB.fk = to; r.classList.toggle('sl', false); HB.pose(); return; }
      HB.fx = { from: HB.fk, to, at: Date.now(), ms: Math.max(200, HB.num('--hb-fold', 1500) * Math.abs(to - HB.fk)) }; r.classList.toggle('sl', true); HB.pose(); RAF.add(HB.fR); rafKick();
    },
    slide() {
      const x = HB.fx, r = HB.root; if (!x) return void RAF.delete(HB.fR); const p = Math.min(1, (Date.now() - x.at) / x.ms); HB.fk = x.from + (x.to - x.from) * (.5 - Math.cos(Math.PI * p) / 2); // 慢進慢出
      if (p < 1) return HB.pose();
      HB.fk = x.to; HB.fx = null; r.classList.toggle('sl', false); if (HB.byMouse && r.matches(':hover')) r.classList.add('rest'); HB.pose(); HB.whole(); HB.sync('wait'); // 變窄、變寬完再看一次會不會碰到字
    },
    // 收合段能露幾台:放得下就全露，放不下就只露整台(剩下的左右捲)。一台都放不下時讓主機列寬到剛好一台
    whole(open) {
      const r = HB.root, f = HB.fold, set = (w) => { const v = w + 'px'; if (r.style.maxWidth !== v) r.style.maxWidth = v; }; if (!f || !f.children || !r.children || typeof getComputedStyle !== 'function') return;
      const px = (v) => parseFloat(v) || 0, C = getComputedStyle, c = C(r), gap = px(C(f).columnGap), n = f.children.length; let rest = px(c.paddingLeft) + px(c.paddingRight) + px(c.borderLeftWidth) + px(c.borderRightWidth);
      for (const e of r.children) if (e !== f && e.offsetWidth) { const m = C(e); rest += e.offsetWidth + px(m.marginLeft) + px(m.marginRight) + px(c.columnGap); }
      const shut = Math.max(HB.mw, Math.ceil(rest)); if (!n || f.hidden || !f.children[0].offsetWidth) return set(shut); // 太窄時收著的也要裝得下自己，不然按一下展開左邊會先跳一段
      HB.pitch = (px(C(f.children[0]).width) || f.children[0].offsetWidth) + gap; const need = (k) => k * HB.pitch - gap + 8, k = need(n) <= HB.mw - rest ? n : Math.max(1, Math.min(n, Math.floor((HB.mw - rest - 8 + gap) / HB.pitch))); // 8 = 兩邊內距 40 - 往外伸的 32
      HB.fW = need(k); const w = k < n ? need(k) + 32 + 'px' : ''; if (f.style.width !== w) f.style.width = w; if (f.dataset.fit !== String(k === n)) f.dataset.fit = String(k === n); /* r44:不用捲時不切邊,放大的卡才浮得出來 */ set(open || HB.fo === 1 || HB.fx ? Math.max(HB.mw, Math.ceil(rest + HB.fW)) : shut); HB.edge();
    },
    edge() { const f = HB.fold, m = f.scrollWidth - f.clientWidth, set = (k, on) => { const v = on ? '14px' : '0px'; if (f.style.getPropertyValue(k) !== v) f.style.setProperty(k, v); }; set('--fl', f.scrollLeft > 2); set('--fr', f.scrollLeft < m - 2); }, // 兩邊還有沒有
    up: false, flat: false, seen: false, upId: null, upT: 0, upSig: '', upHit: false, side: 0, holdDown: false, inAt: 0, mv: null, fd: null, al: null,
    num(k, d) { const n = parseFloat(getComputedStyle(HB.root).getPropertyValue(k)); return n > 0 ? n : d; }, // 升降要幾毫秒(--hb-rise)、升上去剩多深(--hb-faint):r40-widgets.css
    touch(t, h, on) { // on = 已經升著:要退得比開始升的地方更遠才算離開
      const v = t.value; if (!v.trim()) return false; if (v.length > 2000) return true; // 很長一定碰到,不用排
      const B = HB.box(h, t); const cap = Math.max(28, (B.a - t.offsetLeft) * .5); B.lead = Math.min(60 + HB.num('--hb-rise', 4000) * .035, cap) + (on ? Math.min(56, cap * .7) : 0); const sig = [v, t.scrollTop, t.clientWidth, B.a, B.b, B.cov, B.lead].join('|'); if (sig !== HB.upSig) { HB.upSig = sig; HB.upHit = hbHit(hbLines(t), B); } return HB.upHit;
    },
    using(w) { return HB.holdDown || !!HB.drag || (HB.root.matches(':hover') && (!w || Date.now() - HB.inAt < 1000)); }, // 正在用它:按著、拖著;要降的時候滑鼠還在上面先不降,要升的時候剛在上面動過先等
    fits() { return HB.side >= 160 && HB.wide() <= HB.side + 1; }, // 升起來會不會蓋到按鈕那一排(side 在 place() 算);放不下(窄視窗)⇒ 留在原地,只變淡
    // 共同對話那行「● 共同對話…」跟升起來的主機列同一高:告訴 .send 讓出多少。ws.js 重畫會把它洗掉,所以每次都看一眼,有變才寫
    mark(h) { const w = HB.up && !HB.flat ? Math.round(HB.wide() + 28) + 'px' : ''; if (h.classList.contains('hbup') !== !!w) h.classList.toggle('hbup', !!w); if (h.style.getPropertyValue('--hb-w') !== w) { if (w) h.style.setProperty('--hb-w', w); else h.style.removeProperty('--hb-w'); } },
    // 位置(mv)和深淺(fd)各一段動畫,平常一起開始、一樣久。ws.js 送出後會連著重畫幾次,節點拿下來動畫就沒了:記著從哪裡、走到第幾毫秒,放回去時接著走(play)
    play() {
      const r = HB.root; if (!r.animate) return;
      for (const k of ['mv', 'fd']) {
        const m = HB[k]; if (!m) continue; if (m.a) m.a.cancel(); const at = Date.now() - m.at; if (at >= m.ms) { HB[k] = null; continue; }
        const a = r.animate([{ [m.p]: m.from }, { [m.p]: m.to }], { duration: m.ms, easing: m.ease }); a.currentTime = at; m.a = a;
      }
    },
    // 外掛關掉、主機列收起來:升降全部歸零,「!」也一起收(它是旁邊另一個元素)
    rest() { if (HB.fx) { HB.fk = HB.fx.to; HB.fx = null; HB.root.classList.toggle('sl', false); HB.pose(); } clearTimeout(HB.upT); HB.upT = 0; HB.go('mv', null); HB.go('fd', null); HB.up = false; HB.upId = null; HB.root.classList.remove('up'); const h = HB.host(); if (h && h.classList) HB.mark(h); if (HB.al) HB.al.classList.remove('on'); },
    past() { for (const k of ['mv', 'fd']) if (HB[k] && Date.now() - HB[k].at >= HB[k].ms) HB[k] = null; }, // 走完的那一段收掉:現在在哪裡看終點就好
    go(k, m) { if (HB[k] && HB[k].a) HB[k].a.cancel(); HB[k] = m && Object.assign({ at: Date.now() }, m); },
    lift(w, still) {
      HB.past(); const r = HB.root, h = HB.host(), t = document.getElementById('inp'), faint = HB.num('--hb-faint', .3), full = HB.num('--hb-rise', 4000), c = getComputedStyle(r), tf = HB.mv ? c.transform : HB.up ? 'translateY(-' + (r.style.getPropertyValue('--hb-up') || '23px') + ')' : 'none', op = HB.fd ? Number(c.opacity) : HB.up && !HB.seen ? faint : 1;
      const was = HB.up || HB.mv ? parseFloat(r.style.getPropertyValue('--hb-up')) || 0 : 0, y = HB.mv ? Math.abs(parseFloat(String(tf).split(',')[5]) || 0) : HB.up ? was : 0; // 現在離原位多遠:走到一半反過來,剩多少路就走多久,快慢不變
      HB.flat = w && !HB.fits(); const dy = !w ? was : HB.flat || !h || !t ? 0 : Math.max(0, Math.round(HB.box(h, t).low - t.offsetTop + 4)), low = matchMedia('(prefers-reduced-motion:reduce)').matches;
      if (w) r.style.setProperty('--hb-up', dy + 'px');
      HB.go('mv', null); HB.go('fd', null); HB.up = w; r.classList.toggle('up', w); if (h) HB.mark(h); HB.alarm(still ? 0 : full);
      if (still) return;
      const to = w ? dy : 0, far = Math.max(dy, was) && !low ? Math.abs(y - to) / Math.max(dy, was) : Math.abs(op - (w ? faint : 1)) / (1 - faint), ms = Math.round(Math.max(400, full * Math.min(1, far)));
      // 減少動態效果:不滑過去。先在原地淡掉、淡完才換到上面;回來先換回原位再慢慢清楚
      HB.go('mv', { p: 'transform', from: tf, to: w ? 'translateY(-' + dy + 'px)' : 'none', ms, ease: low ? (w ? 'steps(1,end)' : 'steps(1,start)') : 'cubic-bezier(.4,0,.6,1)' });
      HB.go('fd', { p: 'opacity', from: op, to: w && !HB.seen ? faint : 1, ms, ease: 'cubic-bezier(.4,0,.6,1)' }); HB.play();
    },
    // 升著的時候要用它:滑鼠在上面、鍵盤停在上面、面板開著、按著拖著 ⇒ 0.25 秒變清楚;離開 1.4 秒再淡掉。只動深淺,不動位置
    glow() {
      const r = HB.root; if (!r || !r.classList.contains) return; const s = r.matches(':hover') || r.contains(document.activeElement) || !!HB.sel || !HB.sp.hidden || HB.holdDown || !!HB.drag; if (s === HB.seen) return;
      HB.past(); const op = HB.fd ? Number(getComputedStyle(r).opacity) : HB.up && !HB.seen ? HB.num('--hb-faint', .3) : 1; HB.seen = s; r.classList.toggle('see', s); HB.alarm(1400);
      if (!HB.up && (!s || !HB.fd)) return; // 沒升著:本來就清楚;正在降回來時離開:照原本那一段走
      if (HB.fd && HB.fd.a) HB.fd.a.cancel(); HB.go('fd', { p: 'opacity', from: op, to: s ? 1 : HB.num('--hb-faint', .3), ms: s ? 250 : 1400, ease: 'ease-out' }); if (HB.mv && HB.mv.a) HB.mv.a.cancel(); HB.play();
    },
    // 有電腦連不上、空間偏少(外掛標在那一格的 data-s)⇒ 淡掉的時候旁邊留一個紅色「!」,跟著慢慢出現;看得到的那幾台才算
    alarm(ms) {
      const r = HB.root, h = HB.host(), t = document.getElementById('inp'); if (!HB.al || !h || !t) return;
      const n = [...HB.cells].filter(([k, c]) => HB.visible(k) && ((c.el.dataset.s === 'off' && HB.look.bad !== false) || c.el.dataset.s === 'lowd')).length, on = HB.up && !HB.seen && n > 0;
      if (on) { const B = HB.box(h, t), x = Math.round(B.b - 12) + 'px', y = Math.round(r.offsetTop - (parseFloat(r.style.getPropertyValue('--hb-up')) || 0) - 8) + 'px'; if (HB.al.style.left !== x) HB.al.style.left = x; if (HB.al.style.top !== y) HB.al.style.top = y; }
      if (HB.al.classList.contains('on') === on) return; HB.al.style.transitionDuration = (on ? (ms == null ? 400 : ms) : 300) + 'ms'; HB.al.classList.toggle('on', on);
    },
    // why:input 打字 / press 自己按了展開或加減主機 / wait 等過了 / 其他(重畫、改大小、每 2 秒補看一次:有幾處用程式改字,不發 input)
    sync(why) {
      const h = HB.host(), t = document.getElementById('inp'), r = HB.root; if (!h || !t || !r || r.hidden || !r.classList.contains || !t.getBoundingClientRect) return;
      const stop = () => { clearTimeout(HB.upT); HB.upT = 0; }, go = h.querySelector ? h.querySelector('.go') : null; HB.mark(h);
      const id = (window.__seatMode ? window.__seatMode() : '') + '|' + (go ? go.dataset.send + (go.dataset.code || '') : ''), moved = id !== HB.upId; HB.upId = id; // 不看灰色提示:它重畫時先是中文、下一格才翻
      HB.glow(); const w = !!t.value.trim() && HB.touch(t, h, HB.up && !moved);
      if (moved && (HB.mv || HB.fd)) { stop(); return HB.lift(w, true); } // 換席的時候上一席正演到一半:也直接擺好
      if (w === HB.up && (!w || HB.flat !== HB.fits())) { HB.alarm(); return stop(); }
      if (moved) { stop(); return HB.lift(w, true); } // 換一席:直接擺好,不演
      const ms = why !== 'press' && HB.using(w) ? 200 : !w && why !== 'wait' ? (why === 'input' ? 600 : 250) : 0; // 自己刪字多等一下(可能馬上再打)
      if (ms) { if (!HB.upT) HB.upT = setTimeout(() => { HB.upT = 0; HB.sync('wait'); }, ms); return; } // 已經在等就不重新數:一直有新訊息重畫也降得下來
      stop(); HB.lift(w);
    },
    fixed(k) { const f = HB.P.fix; return f ? f.includes(k) : HB.keys.indexOf(k) < 2; }, // 沒存過:前兩台固定，其他收合(樣稿)
    ordered() { const o = HB.P.order; return HB.keys.slice().sort((a, b) => { const i = o.indexOf(a), j = o.indexOf(b); return (i < 0 ? 1e6 + HB.keys.indexOf(a) : i) - (j < 0 ? 1e6 + HB.keys.indexOf(b) : j); }); },
    visible(k) { return HB.P.open || HB.fixed(k) || HB.drag; },
    cellOf(k) {
      let c = HB.cells.get(k); if (c) return c.el;
      const d = HB.plug, e = el('div', 'hbh'); e.dataset.hbk = k; e.tabIndex = 0; e.setAttribute('role', 'button');
      const B = { f: null }, ctx = makeCtx(d, { key: k, slot: 'hostbar', visible: () => HB.root && HB.root.isConnected && HB.visible(k), badge: (o, a, l) => { if (B.f) B.f(o, a, l); } });
      let off = null; const t0 = performance.now();
      try { off = d.mount(e, ctx); } catch (x) { off = null; }
      if (typeof off !== 'function' || performance.now() - t0 > 50) { ctx._kill(); if (typeof off === 'function') try { off(); } catch (x) { /* 已經壞了 */ } return null; } // 規格 §2.2:丟例外 / 超過 50 ms ⇒ 這一格不出現
      // 沙發:坐墊、系統標誌是外框畫的,疊在外掛那張卡前面(標誌照外掛標在這一格的 data-os;讀不到系統就不畫)。點不到、讀屏不念
      const cu = el('span', 'hbcu'), os = el('span', 'hbos'); cu.setAttribute('aria-hidden', 'true'); os.setAttribute('aria-hidden', 'true');
      const gl = el('i', 'gl'), rg = el('i', 'rg'), lg = el('i', 'lg'); os.append(gl, rg, lg); e.append(cu, os); // 標誌三層:光暈 .gl(呼吸)、光環 .rg(繞)、圖案 .lg(淡呼吸)
      B.f = (o, a, l) => { if (o != null) gl.style.opacity = String(o); if (a != null) rg.style.transform = 'rotate(' + a + 'deg)'; if (l != null) lg.style.opacity = String(l); }; // 只改 transform / opacity(各自一層)
      HB.cells.set(k, { el: e, off, ctx }); return e;
    },
    drop(k) { const c = HB.cells.get(k); if (!c) return; try { c.off(); } catch (x) { /* 照收 */ } c.ctx._kill(); c.el.remove(); HB.cells.delete(k); if (HB.sel === k) HB.panel(null); },
    restyle() { for (const k of [...HB.cells.keys()]) HB.drop(k); HB.paint(); },
    on() { const d = HB.plug, s = d && streamOf(d.id, d.stream); return !!(d && s && s.ok && pluginOn(d.id)); },
    paint() {
      if (!HB.plug) return;
      if (!HB.on()) { if (HB.root) { HB.root.hidden = true; HB.rest(); HB.panel(null); } for (const k of [...HB.cells.keys()]) HB.drop(k); return; }
      HB.build(); HB.place(); if (HB.root.hidden) HB.root.hidden = false;
      const z0 = !HB.keys.length; HB.root.classList.toggle('empty', z0); HB.none.hidden = !z0; if (z0) { const t = hbNone(); if (HB.none.textContent !== t) HB.none.textContent = t; }
      for (const k of [...HB.cells.keys()]) if (!HB.keys.includes(k)) HB.drop(k);
      const want = { fold: [], fix: [] };
      for (const k of HB.ordered()) { const c = HB.cellOf(k); if (c) want[HB.fixed(k) ? 'fix' : 'fold'].push(c); }
      for (const [z, L] of [[HB.fold, want.fold], [HB.fix, want.fix]]) L.forEach((c, i) => { if (z.children[i] !== c) z.insertBefore(c, z.children[i] || null); });
      const open = HB.P.open || !!HB.drag;
      HB.root.classList.toggle('closed', !open); HB.root.classList.toggle('v', HB.P.style === 'v');
      { const V = hbLookVars(HB.look, HB.P.style), sig = JSON.stringify(V) + HB.look.sofa + HB.look.fx + HB.look.txt; if (HB.lookOn !== sig && HB.root.style && HB.root.style.setProperty) { HB.lookOn = sig; for (const [k, v] of Object.entries(V)) { if (v) HB.root.style.setProperty(k, v); else HB.root.style.removeProperty(k); } HB.root.classList.toggle('sofa', !!HB.look.sofa); HB.root.classList.toggle('tint', !!V['--sofa-tint']); HB.root.classList.toggle('noos', !HB.look.os); HB.root.classList.toggle('fx0', HB.look.fx === 0); HB.root.classList.toggle('fx1', HB.look.fx === 1); HB.root.classList.toggle('tx', HB.look.txt !== 'none'); } } // 值變了才改
      if (HB.arwO !== open) { HB.arwO = open; HB.arw.title = open ? '收起收合的主機' : '展開收合的主機'; HB.arw.setAttribute('aria-expanded', String(open)); }
      HB.fold.hidden = !want.fold.length && !HB.drag; HB.whole(open); HB.turn(open, !!HB.drag || HB.fold.hidden);
      rafKick();
    },
    // r45「＋」主機列設定面板(39ac5 12-17;定稿 FINAL-hostsofa ce1c07d5,9ad07 q_7394fd6b):三個分頁 主機 / 外觀 / 顯示;第一顆是加主機。
    //   直立 / 橫式、固定 / 收合、順序沿用 HB.P(style / fix / order),不另存一份;其他都在 HB.look(讀寫只走 hbLookFix、lookSave)。
    //   拉桿拖的時候只改畫面(CSS 變數),放手才存一次、才重掛外掛(放大三層、螢幕顯示要重算);外來字(主機名)只用 textContent
    tab: 'look',
    // 往上找第一層會裁掉內容的(overflow 不是 visible);沒有 = 視窗頂(0)。只在打開面板時算一次
    clipTop(el) { for (let a = el.parentElement; a && a !== document.body; a = a.parentElement) { const s = getComputedStyle(a); if (s.overflowY !== 'visible' || s.overflowX !== 'visible') return Math.max(0, a.getBoundingClientRect().top); } return 0; },
    // 面板能多高：輸入框上緣往上，停在「會裁掉它的那一層 + 對話框上緣那排鈕」和右上「記憶體 / 空間」膠囊下緣，兩個取低的(9ad07:1600 × 1000 外觀分頁的 ✕ 被膠囊蓋住)
    room(hs) { const g = document.querySelector('.gs'), gr = g && g.getBoundingClientRect ? g.getBoundingClientRect() : null, lim = Math.max(HB.clipTop(hs) + 52, gr && gr.height ? gr.bottom + 8 : 0); return hs.getBoundingClientRect().top - 38 - lim; },
    setOpen(v) {
      const p = HB.sp; if (!p) return; v = !!v; HB.add.setAttribute('aria-expanded', String(v));
      if (!v) { if (!p.hidden) { p.hidden = true; p.textContent = ''; } return; }
      // 高度照輸入框上面還剩多少，算到會裁掉它的那一層為止，再讓出對話框上緣那一排鈕(窄視窗 1000 × 760 實走：照整個視窗算，標題被對話框上緣蓋住)
      HB.panel(null); p.hidden = false; const hs = HB.host(), room = hs && hs.getBoundingClientRect ? HB.room(hs) : 0; p.style.maxHeight = room > 0 ? Math.max(180, Math.round(room)) + 'px' : ''; HB.setDraw(); const f = p.querySelector('[role=tab][aria-selected=true]'); if (f && f.focus) f.focus();
    },
    setDraw() {
      const p = HB.sp; if (!p || p.hidden) return;
      const mk = (tag, cls, txt, at) => { const e = el(tag, cls, txt); if (at) for (const k in at) e.setAttribute(k, at[k]); return e; };
      const L = HB.look, seg = (k, lab, opts, on) => { const r = mk('div', 'hsrow'), g = mk('div', 'hsseg', null, { role: 'group', 'aria-label': hbW(lab) }); r.append(mk('span', 'hslab', hbW(lab)), g);
        for (const [v, w] of opts) { const b = mk('button', '', hbW(w), { type: 'button', 'data-k': k, 'data-v': String(v), 'aria-pressed': String(on ? on(v) : L[k] === v) }); g.append(b); } return r; };
      const rng = (k, lab, step, unit) => { const R = HB_RANGE[k], r = mk('label', 'hsrow'), i = mk('input', '', null, { type: 'range', min: R[0], max: R[1], step, 'data-r': k, 'aria-label': hbW(lab) }); i.value = String(L[k]);
        r.append(mk('span', 'hslab', hbW(lab)), i, mk('output', 'hsn', L[k] + unit)); return r; };
      const chk = (k, lab) => { const r = mk('label', 'hsrow hsck'), i = mk('input', '', null, { type: 'checkbox', 'data-b': k }); i.checked = L[k] !== false; r.append(i, mk('span', '', hbW(lab))); return r; };
      const head = mk('h2', '', null); head.append(mk('span', '', hbW('title')), mk('button', 'hsx', '✕', { type: 'button', 'data-hs': 'x', 'aria-label': hbW('close') }));
      const add = mk('button', 'hsadd', hbW('add'), { type: 'button', 'data-hs': 'add' }); if (HB.pv) add.title = hbSay(HB_PV);
      const tabs = mk('div', 'hstabs', null, { role: 'tablist', 'aria-label': hbW('title') });
      for (const [t, w] of [['hosts', 'tHosts'], ['look', 'tLook'], ['show', 'tShow']]) tabs.append(mk('button', '', hbW(w), { type: 'button', role: 'tab', id: 'hst-' + t, 'data-t': t, 'aria-selected': String(HB.tab === t), 'aria-controls': 'hsp', tabindex: HB.tab === t ? '0' : '-1' }));
      const body = mk('div', 'hsbody', null, { role: 'tabpanel', id: 'hsp', 'aria-labelledby': 'hst-' + HB.tab });
      if (HB.tab === 'hosts') {
        const K = HB.ordered(); K.forEach((k, i) => { const c = HB.cells.get(k), s = c && c.el.dataset.s, os = c && c.el.dataset.os, r = mk('div', 'hshost');
          const sub = [OSN_TXT[os] || '', s === 'off' ? hbW('sOff') : s === 'busy' ? hbW('sBusy') : s ? hbW('sIdle') : ''].filter(Boolean).join(' · ');
          r.append(mk('i', 'hsdot' + (s === 'off' ? ' off' : ''), null, { 'aria-hidden': 'true' }), mk('b', '', k), mk('small', '', sub));
          const g = mk('div', 'hsseg', null, { role: 'group', 'aria-label': k }); const fx = HB.fixed(k);
          g.append(mk('button', '', hbW('fixed'), { type: 'button', 'data-fx': '1', 'data-hk': k, 'aria-pressed': String(fx) }), mk('button', '', hbW('folded'), { type: 'button', 'data-fx': '0', 'data-hk': k, 'aria-pressed': String(!fx) }));
          const u = mk('button', 'hsmv', '↑', { type: 'button', 'data-mv': '-1', 'data-hk': k, 'aria-label': k + ' ' + hbW('up') }), d = mk('button', 'hsmv', '↓', { type: 'button', 'data-mv': '1', 'data-hk': k, 'aria-label': k + ' ' + hbW('down') });
          if (!i) u.disabled = true; if (i === K.length - 1) d.disabled = true; r.append(g, u, d); body.append(r); });
        body.append(mk('p', 'hsnote', hbW('hostsNote')));
      } else if (HB.tab === 'look') {
        body.append(rng('size', 'size', 5, '%'), rng('zoom', 'zoom', 10, '%'), rng('ms', 'ms', 20, hbW('msU')), rng('gap', 'gap', 2, ''),
          seg('st', 'dir', [['v', 'v'], ['h', 'h']], (v) => HB.P.style === v), seg('pos', 'pos', [['l', 'pl'], ['c', 'pc'], ['r', 'pr']]));
        // 經典沒有沙發可以躺:「往哪邊躺 / 躺多少」只在沙發時出現(存著的值不動,換回沙發照舊)
        if (L.sofa) { body.append(seg('lean', 'lean', [['l', 'll'], ['n', 'ln'], ['r', 'lr']])); if (L.lean !== 'n') body.append(rng('deg', 'deg', 1, '°')); }
        // r46 經典款(39ac5 12-18;9ad07 q_e06004a7d446e253,Andy「甲」= 經典只是不放沙發):經典(預設)第一、沙發第二,「簡單」拿掉;存著 sofa:true 的照舊是沙發
        body.append(seg('sofa', 'style', [[false, 'classic'], [true, 'sofa']]));
        if (L.sofa) { body.append(seg('thick', 'thick', [[1, 'th1'], [2, 'th2'], [3, 'th3']]));
          const r = seg('color', 'color', [['', 'cTheme'], ['#d9a3ac', 'cRose']]), c = mk('input', 'hscol', null, { type: 'color', 'data-col': '1', 'aria-label': hbW('cPick') }); c.value = L.color || '#d7a436'; r.append(c); body.append(r); }
      } else {
        body.append(seg('os', 'os', [[0, 'os0'], [1, 'os1'], [2, 'os2']]));
        if (L.os) body.append(seg('fx', 'fx', [[0, 'fx0'], [1, 'fx1'], [2, 'fx2']]));
        body.append(seg('txt', 'txt', [['none', 'txN'], ['name', 'txName'], ['cpu', 'txCpu']]));
        const r = mk('div', 'hsrow hswrap', null, { role: 'group', 'aria-label': hbW('scr') }); r.append(mk('span', 'hslab', hbW('scr')));
        for (const k of ['m', 'dk', 'tp', 'who', 'ago']) { const l = mk('label', 'hsck'), i = mk('input', '', null, { type: 'checkbox', 'data-b': k }); i.checked = L[k] !== false; l.append(i, mk('span', '', hbW(k))); r.append(l); }
        body.append(r, chk('busy', 'busy'), chk('bad', 'bad'));
      }
      const ft = mk('div', 'hsft'); ft.append(HB.st = mk('span', 'hsst', null, { role: 'status' }), mk('button', '', hbW('reset'), { type: 'button', 'data-hs': 'reset' }));
      p.replaceChildren(head, add, tabs, body, ft); HB.ftSay();
    },
    // 面板底下那一行：存得進就寫「馬上生效」;aibd 太舊 / 剛才沒存成功 / 顯示分頁(外掛設定還沒接上)照實寫(只改這一行，不重畫面板，焦點不會掉)
    ftSay() {
      const s = HB.st; if (!s || !HB.sp || HB.sp.hidden) return;
      const k = HB.tab === 'show' ? (!PS.srv ? 'unsavedShow' : PS.err ? 'failedShow' : 'live') : HB.tab === 'hosts' ? 'live' : !LF.srv ? 'unsaved' : LF.err ? 'failed' : 'live';
      s.textContent = hbW(k); s.classList.toggle('hswarn', k !== 'live');
    },
    // 改設定:先過 hbLookFix(範圍 / 型別),只在值真的變了才動;影響外掛(放大三層、螢幕、標誌、燈)的要重掛,其他只改 CSS 變數
    lookSet(o, save) {
      const n = hbLookFix(Object.assign({}, HB.look, o)), ch = Object.keys(n).filter((k) => n[k] !== HB.look[k]); if (!ch.length) return false;
      HB.look = n; HB.lookRO = null; HB.lookDirty = true;
      if (save !== 'live' && ch.some((k) => HB_PLUG_KEYS.includes(k))) HB.restyle(); else HB.paint();
      if (save === true) HB.lookSave(ch); return true;
    },
    // 存外觀:只走 prefs_set hostbar_look(不寫瀏覽器儲存);一筆接一筆送,409 ⇒ 重讀 revision 再送這一頁的(本人剛改的為準);失敗不吞：面板底下照實寫
    // ch = 改了哪幾個鍵(沒給 = 全部，例如恢復預設);外觀的整份送 hostbar_look,顯示的只送改了的到 plugin_settings
    lookSave(ch) {
      const K = ch || Object.keys(HB.look); HB.psSave(K.filter((k) => k in PS_MAP));
      if (!LF.srv || !K.some((k) => HB_PAGE_KEYS.includes(k))) return; const v = lookOut(HB.look);
      LF.q = LF.q.then(() => lfPut(v)).catch(async (e) => { if (e.status !== 409) throw e; LF.rev = (await lfGet()).revision; return lfPut(v); })
        .then(() => { if (LF.err) { LF.err = false; HB.ftSay(); } }, (e) => { LF.err = true; console.warn('r40: 主機列外觀沒存進 AIB', e); HB.ftSay(); });
    },
    psSave(P) {
      if (!PS.srv || !P.length) return; const patch = {}; for (const k of P) patch[PS_MAP[k][0]] = psOut(k, HB.look[k]);
      PS.q = PS.q.then(() => psPut(patch)).catch(async (e) => { if (e.status !== 409) throw e; PS.rev = (await psGet()).revision; return psPut(patch); })
        .then(() => { if (PS.err) { PS.err = false; HB.ftSay(); } }, (e) => { PS.err = true; console.warn('r40: 主機列顯示設定沒存進 AIB', e); HB.ftSay(); });
    },
    setClick(e) {
      const b = e.target.closest && e.target.closest('button'); if (!b || b.disabled) return; const d = b.dataset;
      if (d.hs === 'x') { HB.setOpen(false); HB.add.focus(); return; }
      if (d.hs === 'add') { HB.setOpen(false); if (HB.pv) { if (window.__r40Todo) window.__r40Todo(hbSay(HB_PV)); return; } openTarget(HB.plug, 'add_host'); return; }
      if (d.hs === 'reset') { HB.look = hbLookFix(null); HB.lookRO = null; HB.restyle(); HB.lookSave(); HB.setDraw(); return; }
      if (d.t) { HB.tab = d.t; HB.setDraw(); const f = HB.sp.querySelector('#hst-' + d.t); if (f) f.focus(); return; }
      // 按了重畫面板之後，焦點放回同一顆(實走：不放回會掉到 body,鍵盤要從頭來)
      const back = () => { const f = [...HB.sp.querySelectorAll('[data-k]')].find((x) => x.dataset.k === d.k && x.dataset.v === d.v); if (f && f.focus) f.focus({ preventScroll: true }); }; // 不捲動(置中實走：放回焦點時面板被橫向捲走，左邊的字被切)
      if (d.k === 'st') { if (HB.P.style !== d.v) { HB.P.style = d.v; HB.save(); HB.restyle(); } HB.setDraw(); back(); return; }
      if (d.k) { const v = d.v === 'true' ? true : d.v === 'false' ? false : /^\d+$/.test(d.v) ? Number(d.v) : d.v; HB.lookSet({ [d.k]: v }, true); HB.setDraw(); back(); return; }
      if (d.fx && d.hk) { const k = d.hk, on = d.fx === '1'; let f = HB.P.fix ? HB.P.fix.slice() : HB.keys.filter((x) => HB.fixed(x)); f = f.filter((x) => x !== k); if (on) f.push(k); HB.P.fix = f; if (!on) HB.P.open = true; HB.save(); HB.paint(); HB.setDraw(); return; }
      if (d.mv && d.hk) { const o = HB.ordered(), i = o.indexOf(d.hk), j = i + Number(d.mv); if (i < 0 || j < 0 || j >= o.length) return; [o[i], o[j]] = [o[j], o[i]]; HB.P.order = o; HB.save(); HB.paint(); HB.setDraw(); const f = [...HB.sp.querySelectorAll('[data-mv]')].find((x) => x.dataset.mv === d.mv && x.dataset.hk === d.hk); if (f && !f.disabled) f.focus(); }
    },
    // 拖的時候(input):只改畫面;放手(change):存一次、要重掛的才重掛
    setInput(e) { const t = e.target, d = t.dataset; if (d.r) { HB.lookSet({ [d.r]: Number(t.value) }, 'live'); const o = t.nextElementSibling; if (o) o.textContent = HB.look[d.r] + ({ size: '%', zoom: '%', deg: '°', ms: hbW('msU') }[d.r] || ''); } else if (d.col) HB.lookSet({ color: t.value }, 'live'); },
    setChange(e) {
      const t = e.target, d = t.dataset;
      if (d.r || d.col) { if (d.r && HB_PLUG_KEYS.includes(d.r)) HB.restyle(); HB.lookSave([d.r || 'color']); return; }
      if (d.b) { HB.lookSet({ [d.b]: !!t.checked }, true); }
    },
    setKey(e) { // 分頁:左右鍵換、Home / End 到頭尾(WAI-ARIA tabs)
      const t = e.target; if (t.getAttribute && t.getAttribute('role') === 'tab' && /^(ArrowLeft|ArrowRight|Home|End)$/.test(e.key)) {
        const T = ['hosts', 'look', 'show'], i = T.indexOf(HB.tab), j = e.key === 'Home' ? 0 : e.key === 'End' ? 2 : (i + (e.key === 'ArrowRight' ? 1 : 2)) % 3; e.preventDefault(); HB.tab = T[j]; HB.setDraw(); const f = HB.sp.querySelector('#hst-' + T[j]); if (f) f.focus(); }
    },
    click(e) {
      if (HB.dragged) { HB.dragged = false; e.preventDefault(); return; }
      const b = e.target.closest('[data-hb],[data-hbk]'); if (!b) return;
      if (b.dataset.hb === 'arw') { HB.P.open = !HB.P.open; HB.save(); HB.paint(); HB.sync('press'); return; } // 展開會變寬:馬上照展開完的寬度看;走完再看一次(slide)
      if (b.dataset.hb === 'add') { HB.setOpen(HB.sp.hidden); return; }
      if (b.dataset.hbk) HB.panel(HB.sel === b.dataset.hbk ? null : b.dataset.hbk);
    },
    over(e) { const c = e.target.closest && e.target.closest('[data-hbk]'); const k = c ? c.dataset.hbk : null; if (k !== HB.hov) { HB.hov = k; HB.push(c); HB.showTip(); } },
    // r44(9ad07:支援大部分瀏覽器):放大那顆的左右鄰卡讓位,不只靠 CSS :has();換卡(pointerover / leave、focusin / out)才改,同一張上不重複動
    push(c) {
      if (HB.pushed === c) return; HB.pushed = c || null;
      for (const z of [HB.fold, HB.fix]) if (z) for (const x of z.children) { const l = !!c && c.parentElement === z && !!(x.compareDocumentPosition(c) & 4), rr = !!c && c.parentElement === z && !!(c.compareDocumentPosition(x) & 4); if (x.classList.contains('hbl') !== l) x.classList.toggle('hbl', l); if (x.classList.contains('hbr') !== rr) x.classList.toggle('hbr', rr); }
    },
    showTip() {
      const t = HB.tip; if (!t) return;
      const k = HB.hov, c = k && HB.cells.get(k), d = HB.plug;
      if (!c || k === HB.sel || HB.drag || !d.tip) { if (!t.hidden) t.hidden = true; return; }
      const h = d.tip(k); if (!h) { t.hidden = true; return; }
      if (t.innerHTML !== h) t.innerHTML = h;
      const hr = HB.host().getBoundingClientRect(), r = c.el.getBoundingClientRect();
      // r44(9ad07 補充、草圖):滑過的那顆會放大 1.6 倍(r45:倍率照 HB.look.zoom)、往上浮 10px(r40-widgets.css;以卡底為軸)⇒ 提示框貼在放大後那顆的正上方;減少動態時不放大,照原位
      const top = reduced() ? r.top : r.bottom - 10 - HB.look.zoom / 100 * (c.el.offsetHeight || r.height);
      t.style.left = (r.left + r.width / 2 - hr.left) + 'px'; t.style.top = (top - hr.top - 8) + 'px'; t.hidden = false;
    },
    panel(k) {
      if (k && HB.sp && !HB.sp.hidden) HB.setOpen(false); // 主機面板跟設定面板同一個位置，一次只開一個
      if (HB.panelOff) { try { HB.panelOff.off(); } catch (x) { /* 照收 */ } HB.panelOff.ctx.watch({ focus: null }); HB.panelOff.ctx._kill(); HB.panelOff = null; }
      for (const c of HB.cells.values()) c.el.classList.remove('sel');
      HB.sel = k || null;
      if (!k || !HB.cells.has(k) || !HB.plug.panel) { if (HB.pop) { HB.pop.hidden = true; HB.pop.textContent = ''; } return; }
      HB.cells.get(k).el.classList.add('sel');
      const box = HB.pop; box.textContent = ''; box.setAttribute('aria-label', k);
      const ctx = makeCtx(HB.plug, { key: k, slot: 'panel', visible: () => HB.sel === k });
      let off = null; try { off = HB.plug.panel.mount(box, ctx, () => HB.panel(null)); } catch (x) { off = null; }
      if (typeof off !== 'function') { ctx._kill(); box.hidden = true; HB.sel = null; return; }
      HB.panelOff = { off, ctx }; ctx.watch({ focus: k }); box.hidden = false; HB.fitPop(); HB.showTip();
    },
    fitPop() { const h = HB.host(); if (!h || !HB.pop || HB.pop.hidden) return; const m = Math.max(160, Math.round(h.getBoundingClientRect().top - 30 - 12)) + 'px'; if (HB.pop.style.maxHeight !== m) HB.pop.style.maxHeight = m; }, // 面板在主機列上面，高度不超過輸入框上緣到框頂
    // 拖過「|」換段 / 排順序(pointer 事件，三家瀏覽器一樣)
    down(e) {
      const c = e.target.closest && e.target.closest('[data-hbk]'); if (!c || e.button !== 0) return;
      const x0 = e.clientX, y0 = e.clientY, k = c.dataset.hbk; let on = false;
      const mv = (ev) => {
        if (!on && Math.hypot(ev.clientX - x0, ev.clientY - y0) < 6) return;
        if (!on) { on = true; HB.drag = k; c.classList.add('drag'); HB.paint(); HB.showTip(); }
        const zs = [HB.fold, HB.fix].map((z) => [z, z.getBoundingClientRect()]);
        let best = null; for (const [z, r] of zs) { const dx = ev.clientX < r.left ? r.left - ev.clientX : ev.clientX > r.right ? ev.clientX - r.right : 0; if (!best || dx < best[1]) best = [z, dx]; }
        const z = best[0], sib = [...z.children].find((x) => x !== c && ev.clientX < x.getBoundingClientRect().left + x.getBoundingClientRect().width / 2) || null;
        if (c.parentElement !== z || c.nextElementSibling !== sib) { z.insertBefore(c, sib); HB.whole(true); }
      };
      const up = () => {
        removeEventListener('pointermove', mv, true); removeEventListener('pointerup', up, true); removeEventListener('pointercancel', up, true);
        if (!on) return;
        c.classList.remove('drag'); HB.drag = null; HB.dragged = true; setTimeout(() => { HB.dragged = false; }, 0);
        const fix = [...HB.fix.children].map((x) => x.dataset.hbk), fold = [...HB.fold.children].map((x) => x.dataset.hbk);
        HB.P.fix = fix; HB.P.order = fold.concat(fix); HB.save(); HB.paint();
      };
      addEventListener('pointermove', mv, true); addEventListener('pointerup', up, true); addEventListener('pointercancel', up, true);
    },
  };
  addEventListener('resize', () => { HB.place(); HB.fitPop(); });
  addEventListener('blur', () => { HB.holdDown = false; }); // 右鍵選單開了,有的瀏覽器不送放開
  setInterval(() => { if (!document.hidden && HB.root && !HB.root.hidden) HB.place(); }, 2000); // 輸入框長高 / 分頁換寬:只改 right
  // Andy 12-17「右下框線上的主機一會兒出現、一會兒消失」:對話框重畫(ws.js render 換掉輸入框那一段)把主機列一起拿掉，原本要等上面 2 秒那一下
  //   或下一筆資料才放回(測試機實走：送一句話 ⇒ .hb 被拿掉 250 ms)⇒ 看 DOM,被拿掉的同一輪(畫面更新前)就放回新的輸入框旁;不是計時器
  if (typeof MutationObserver === 'function') new MutationObserver(() => { if (HB.root && !HB.root.hidden && !HB.root.isConnected) HB.place(); }).observe(document.documentElement, { childList: true, subtree: true });
  lookLoad(); psLoad(); hbLoad(); // aibd 存著的主機列版面(舊 aibd ⇒ 照舊用這台瀏覽器的)
  window.__r40Slots = { reg, pluginChanged, _hb: HB, _hbLookVars: hbLookVars, _HB_LOOK: HB_LOOK, _hbLookFix: hbLookFix, _ctx: makeCtx, _streams: STREAMS, _raf: RAF, _watch: WATCH, _pf: PF, _lf: LF, _lookLoad: lookLoad, _ps: PS, _psLoad: psLoad, _hbLoad: hbLoad };
  // 第一方的主機外掛跟頁面一起出貨
  const s = document.createElement('script'); s.src = 'widgets/aib-host/aib-host.js'; document.head.append(s);
  const l = document.createElement('link'); l.rel = 'stylesheet'; l.href = 'widgets/aib-host/aib-host.css'; document.head.append(l);
})();
