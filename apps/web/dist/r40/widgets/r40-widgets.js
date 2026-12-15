/* r40 對話框上緣小工具列(b58db 12-15;9ad07 派工、Andy 定:pending/SPEC-chatbar-widgets-9ad07-1215.md;外掛宣告照 001c4 DESIGN-resource-budget §19.6 / §20)
   - 每個小工具是一個外掛:widgets/<id>/plugin.json(kind widget、compute_tier null);這裡登記 {id, title, icon, mount(el) → 收掉的函式, warn()}
     沒裝就不出現:aibd 有 GET /api/v1/plugins 就只畫清單裡的;還沒有這支(舊 aibd)⇒ 畫跟頁面一起出貨的三個第一方小工具
   - 線最左方固定段(標題右邊):不用 hover 就看得到,最多 3 格、窄螢幕自動少放;到警戒的小工具自己亮出來
   - hover / 鍵盤停在右上那組(.gs)⇒ 沿上緣往左展開整條:放「只在展開時出現」的格子;中間的 ▲ 不動,展開到它右邊為止
   - 格子從面板拖到固定段或展開條(pointer 事件,不用 HTML5 拖放,三家瀏覽器一樣);條上的格子可拖著排順序、拖回面板或按 × 拿掉
   - 設定存這台瀏覽器(localStorage aib.r40.chatbar,跟 aib.r40.gauge 同一套),重整後還在
   燈管時鐘(nixie-tick.js / nixie.css)、萬年行事曆(calendar.js / calendar.css)由 apps/web/tools/r40-widgets.mjs 從艦長室照搬 */
(function () {
  'use strict';
  const KEY = 'aib.r40.chatbar', FIX_MAX = 3, OPEN_LINGER = 350;
  const tok = () => { try { return sessionStorage.getItem('aib.page_credential') || ''; } catch (e) { return ''; } };
  const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
  const get = (p) => fetch(p, { headers: tabH({ Authorization: 'Bearer ' + tok() }), cache: 'no-store', credentials: 'omit' }).then((r) => (r.ok ? r.json() : Promise.reject(Object.assign(new Error('HTTP ' + r.status), { status: r.status }))));
  const el = (tag, cls, txt) => { const e = document.createElement(tag); if (cls) e.className = cls; if (txt != null) e.textContent = txt; return e; };
  const todo = (t) => { if (window.__r40Todo) window.__r40Todo(t); };

  /* ---------- 登記 ---------- */
  const REG = new Map(), BUILTIN = ['nixie-clock', 'calendar', 'temperature'];
  let installed = null; // null = 還不知道;Set = aibd 清單裡 kind widget 的 id
  const reg = (d) => { REG.set(d.id, d); };
  const usable = (id) => REG.has(id) && (id.startsWith('g:') || (installed ? installed.has(id) : BUILTIN.includes(id)));
  window.__r40Widgets = { reg, get ids() { return [...REG.keys()].filter(usable); } };

  // 燈管時鐘:艦長室原樣
  reg({ id: 'nixie-clock', title: '燈管時鐘', icon: '🕰', mount(box) { const n = el('span', 'nixie'); n.setAttribute('role', 'timer'); n.setAttribute('aria-live', 'off'); box.append(n); return window.__nixieMount ? window.__nixieMount(n) : () => {}; } });
  // 行事曆:膠囊 = 今天日期 + 星期(艦長室 chipCal 的字);點開 = 萬年行事曆 + 今天 / 本週排程
  reg({ id: 'calendar', title: '行事曆', icon: '📅', mount(box) {
    const b = el('button', 'cbcal'); b.type = 'button';
    const draw = () => { const d = new Date(), txt = '📅 ' + (d.getMonth() + 1) + '/' + d.getDate() + ' ' + new Intl.DateTimeFormat('zh-TW', { weekday: 'short' }).format(d), full = new Intl.DateTimeFormat('zh-TW', { dateStyle: 'full' }).format(d) + ' · 點開看萬年行事曆與排程';
      if (b.textContent !== txt) b.textContent = txt; if (b.title !== full) { b.title = full; b.setAttribute('aria-label', full); } };
    b.addEventListener('click', (e) => { if (!drag.moved) calOpen(b); e.stopPropagation(); });
    draw(); const iv = setInterval(() => { if (!document.hidden) draw(); }, 60000); box.append(b); return () => clearInterval(iv);
  }, warn: () => false }); // 排程前 5 分鐘亮:排程外掛還在開發中(r40-data sched not_built)⇒ 先不亮
  // 溫度(001c4 §20.2.1):GET /api/v1/budget 的 temp {cpu_c, at, source, level, why?};level ok / warn / hot / critical / unmeasured,門檻在後端、這裡只看 level
  // 讀不到(unmeasured、沒有 temp、舊 aibd)寫「讀不到」,不畫成 0;why 照後端給的寫在提示裡(要裝哪個外掛)
  // Andy 12-15:warn =「高於平常閒置,有人在用」不是故障 ⇒ 提示色、不自己亮出來;hot / critical 才是警告(曲線格同一套顏色)
  const TEMP = { c: null, lv: '', why: '', at: 0 };
  let tempGone = false;
  const tempRead = () => (tempGone ? Promise.resolve() : get('/api/v1/budget')).then((t) => { if (tempGone) return; const x = t && t.temp, ok = x && x.level !== 'unmeasured' && x.cpu_c != null && Number.isFinite(Number(x.cpu_c));
    TEMP.c = ok ? Number(x.cpu_c) : null; TEMP.lv = ok ? String(x.level || '') : ''; TEMP.why = (x && x.why) ? String(x.why) : ''; },
  (e) => { TEMP.c = null; TEMP.lv = ''; TEMP.why = ''; if (e && e.status === 404) tempGone = true; }).then(() => { TEMP.at = Date.now(); });
  reg({ id: 'temperature', title: '溫度', icon: '🌡', mount(box) {
    const b = el('button', 'cbtemp'); b.type = 'button';
    const draw = () => { const t = TEMP.c == null ? '🌡 讀不到' : '🌡 ' + Math.round(TEMP.c) + '°'; if (b.textContent !== t) b.textContent = t;
      const tip = TEMP.c == null ? '這台電腦的溫度:讀不到' + (TEMP.why ? '(' + TEMP.why + ')' : '') : '這台電腦的溫度 ' + TEMP.c.toFixed(1) + '°C' + (TEMP.lv === 'warn' ? ',比平常閒置高:有人在用' : TEMP.lv === 'hot' || TEMP.lv === 'critical' ? ',偏高' : '');
      if (b.title !== tip) { b.title = tip; b.setAttribute('aria-label', tip); } b.dataset.l = TEMP.lv === 'critical' ? '2' : TEMP.lv === 'hot' ? '1' : TEMP.lv === 'warn' ? 'h' : '0'; };
    const go = () => { if (document.hidden) return; (Date.now() - TEMP.at > 25000 ? tempRead() : Promise.resolve()).then(draw); };
    b.addEventListener('click', (e) => { e.stopPropagation(); if (drag.moved || TEMP.c != null) return; if (TEMP.why && window.__wsSay) window.__wsSay(b.title); else todo(); });
    draw(); go(); const iv = setInterval(go, 30000); box.append(b); return () => clearInterval(iv);
  }, warn: () => TEMP.lv === 'hot' || TEMP.lv === 'critical' });
  // 對話框原本那組即時曲線(chat-gauge13)的四格,也能拖上來:格子裡照它的字(它畫一次,這裡跟著抄)
  for (const [k, n] of [['cpu', 'CPU'], ['mem', '記憶體'], ['disk', '空間'], ['temp', '熱度']]) reg({ id: 'g:' + k, title: n, icon: '', gauge: true, mount(box) {
    const b = el('button', 'cbg'); b.type = 'button';
    const draw = () => { const g = document.querySelector(`.gs [data-g="${k}"]`), v = g && g.querySelector('span') ? g.querySelector('span').textContent : '', t = n + ' ' + (v || '讀不到'); if (b.textContent !== t) b.textContent = t; b.dataset.l = (g && g.dataset.l) || '0'; b.title = t; };
    b.addEventListener('click', (e) => { e.stopPropagation(); if (drag.moved) return; const g = document.querySelector(`.gs [data-g="${k}"]`); if (g) g.click(); });
    draw(); const iv = setInterval(draw, 2000); box.append(b); return () => clearInterval(iv);
  }, warn: () => { const g = document.querySelector(`.gs [data-g="${k}"]`); if (!g) return false;
    if (k === 'disk') { const m = /剩\s*(\d+)G/.exec((g.querySelector('span') || {}).textContent || ''); return !!m && Number(m[1]) < 20; } // Andy:空間 <20G 亮
    return Number(g.dataset.l) > 0; } });

  /* ---------- 設定 ---------- */
  const P = (() => { try { const v = JSON.parse(localStorage.getItem(KEY) || 'null'); if (v && Array.isArray(v.fix) && Array.isArray(v.line)) return v; } catch (e) { /* 壞了照預設 */ } return { fix: ['nixie-clock', 'calendar'], line: ['temperature'] }; })();
  const save = () => { try { localStorage.setItem(KEY, JSON.stringify({ fix: P.fix, line: P.line })); } catch (e) { /* 存不了:這次有效 */ } };
  const where = (id) => (P.fix.includes(id) ? 'fix' : P.line.includes(id) ? 'line' : '');
  function place(id, to, at) {
    P.fix = P.fix.filter((x) => x !== id); P.line = P.line.filter((x) => x !== id);
    if (to === 'fix' || to === 'line') { const L = P[to]; L.splice(at == null || at > L.length ? L.length : at, 0, id); if (P.fix.length > FIX_MAX) P.line.unshift(...P.fix.splice(FIX_MAX)); }
    save(); paint();
  }
  window.__r40Widgets.place = place; window.__r40Widgets.prefs = P;

  /* ---------- 畫 ---------- */
  const fixEl = el('div', 'cbfix'), lineEl = el('div', 'cbx'), palEl = el('div', 'cbpal');
  fixEl.setAttribute('role', 'group'); fixEl.setAttribute('aria-label', '固定顯示的小工具');
  lineEl.setAttribute('role', 'group'); lineEl.setAttribute('aria-label', '展開才看得到的小工具');
  palEl.setAttribute('role', 'dialog'); palEl.setAttribute('aria-label', '小工具:拖到上緣那條線');
  const MOUNT = new Map(); // id → {cell, off}
  function cellOf(id) {
    let m = MOUNT.get(id); if (m) return m.cell;
    const d = REG.get(id), cell = el('span', 'cbc'); cell.dataset.cb = id;
    const off = d.mount(cell) || (() => {});
    const x = el('button', 'cbrm', '×'); x.type = 'button'; x.dataset.cbrm = id; x.setAttribute('aria-label', '從上緣拿掉「' + d.title + '」'); x.title = '拿掉'; cell.append(x);
    MOUNT.set(id, { cell, off }); return cell;
  }
  function drop(id) { const m = MOUNT.get(id); if (!m) return; m.off(); m.cell.remove(); MOUNT.delete(id); }
  let open = false, openT = 0;
  const narrow = () => { const hd = window.__dlg && window.__dlg.hd; return hd ? hd.clientWidth : 1100; };
  function paint() {
    const ids = new Set([...P.fix, ...P.line].filter(usable)), w = narrow(), room = w < 420 ? 0 : w < 640 ? 1 : FIX_MAX;
    for (const id of [...MOUNT.keys()]) if (!ids.has(id)) drop(id);
    const lit = P.line.filter((id) => usable(id) && REG.get(id).warn && REG.get(id).warn()); // 到警戒:自己亮到固定段
    const fx = P.fix.filter(usable).slice(0, room).concat(open ? [] : lit.slice(0, Math.max(0, FIX_MAX + 1 - Math.min(room, P.fix.length))));
    const ln = P.fix.filter(usable).slice(room).concat(P.line.filter((id) => usable(id) && !fx.includes(id)));
    fixEl.style.left = fixLeft() + 'px'; fixEl.hidden = !fx.length; sync(fixEl, fx);
    { const up = document.querySelector('.box.ctr .pull'), u = up && up.getBoundingClientRect(); // 固定段不壓到中間的 ▲:壓到就把最後一格挪去展開條
      while (u && u.width && fx.length && fixEl.getBoundingClientRect().right > u.left - 8) { ln.unshift(fx.pop()); sync(fixEl, fx); } }
    sync(lineEl, ln);
    for (const id of lit) { const c = MOUNT.get(id); if (c) c.cell.classList.add('lit'); }
    for (const [id, m] of MOUNT) if (!lit.includes(id)) m.cell.classList.remove('lit');
    fixEl.hidden = !fx.length; lineEl.classList.toggle('on', open); lineEl.hidden = !open;
    const add = lineEl.querySelector('.cbadd') || (() => { const b = el('button', 'cbadd', '＋'); b.type = 'button'; b.dataset.cbadd = '1'; b.setAttribute('aria-label', '加小工具'); b.title = '加小工具(拖到上緣那條線)'; return b; })();
    lineEl.append(add);
    where0(); if (palOpen) palPaint();
  }
  function sync(box, ids) { const want = ids.map(cellOf); want.forEach((c, i) => { if (box.children[i] !== c) box.insertBefore(c, box.children[i] || null); }); for (const c of [...box.children]) if (!want.includes(c) && !c.classList.contains('cbadd')) c.remove(); }
  // 位置:固定段接在標題後面;展開條從右上那組往左長,到 ▲ 右邊為止
  function where0() {
    const hd = window.__dlg && window.__dlg.hd; if (!hd) return;
    const H = hd.getBoundingClientRect(), pl = hd.querySelector('.plates'), gs = hd.querySelector('.gs'), up = document.querySelector('.box.ctr .pull');
    const pr = pl ? pl.getBoundingClientRect() : { right: H.left + 200 };
    if (!gs) return;
    const g = gs.getBoundingClientRect(), u = up ? up.getBoundingClientRect() : null, f = fixEl.hidden ? pr.right : fixEl.getBoundingClientRect().right;
    // ▲ 在中間不動:展開條先放 ▲ 右邊到右上那組之間;放不下才整條改到 ▲ 左邊(固定段右邊到 ▲)
    const mid = u && u.left > f && u.right < g.left, need = lineEl.scrollWidth + 2;
    let right = g.left - 6, left = mid ? u.right + 8 : f + 10;
    if (mid && right - left < need && u.left - 8 - (f + 10) > right - left) { right = u.left - 8; left = f + 10; }
    lineEl.style.right = Math.round(H.right - right) + 'px'; lineEl.style.maxWidth = Math.max(60, Math.round(right - left)) + 'px';
  }
  function fixLeft() { const hd = window.__dlg && window.__dlg.hd, pl = hd && hd.querySelector('.plates'); return hd && pl ? Math.round(pl.getBoundingClientRect().right - hd.getBoundingClientRect().left + 10) : 210; }
  function setOpen(on) { clearTimeout(openT); if (on === open) return; open = on; paint(); }
  const linger = () => { clearTimeout(openT); openT = setTimeout(() => { if (!drag.id && !palOpen && !lineEl.matches(':hover,:focus-within') && !(document.querySelector('.gs') || lineEl).matches(':hover,:focus-within')) setOpen(false); }, OPEN_LINGER); };

  /* ---------- 面板(可拖的格子)---------- */
  let palOpen = false;
  function palPaint() {
    palEl.textContent = '';
    palEl.append(el('h5', '', '小工具'), el('p', 'cbhint', '拖到上緣:拖到最左邊那段 = 一直看得到,拖到其他地方 = 展開才看得到。'));
    const row = el('div', 'cbrow');
    for (const id of window.__r40Widgets.ids) { const d = REG.get(id), b = el('button', 'cbp' + (where(id) ? ' on' : ''), (d.icon ? d.icon + ' ' : '') + d.title); b.type = 'button'; b.dataset.cbp = id; b.setAttribute('aria-label', d.title + (where(id) === 'fix' ? '(固定顯示)' : where(id) === 'line' ? '(展開才看得到)' : '') + ':Enter 放到展開條,Shift+Enter 固定顯示,Delete 拿掉'); row.append(b); }
    palEl.append(row);
  }
  function palToggle(on) { palOpen = on; if (on) { palPaint(); document.body.append(palEl); const a = lineEl.querySelector('.cbadd'); if (a) { const r = a.getBoundingClientRect(); palEl.style.top = Math.round(r.bottom + 8) + 'px'; palEl.style.right = Math.round(innerWidth - r.right) + 'px'; } } else { palEl.remove(); linger(); } }

  /* ---------- 拖曳(pointer 事件)---------- */
  const drag = { id: '', ghost: null, x: 0, y: 0, moved: false };
  function zoneAt(x, y) { for (const [z, box] of [['fix', fixEl], ['line', lineEl]]) { if (box.hidden) continue; const r = box.getBoundingClientRect(); if (x >= r.left - 12 && x <= r.right + 12 && y >= r.top - 14 && y <= r.bottom + 14) { const cs = [...box.querySelectorAll('.cbc')].filter((c) => c.dataset.cb !== drag.id); let i = cs.findIndex((c) => { const q = c.getBoundingClientRect(); return x < q.left + q.width / 2; }); if (i < 0) i = cs.length; return { z, i }; } } return null; }
  document.addEventListener('pointerdown', (e) => {
    const t = e.target.closest && e.target.closest('[data-cbp],.cbc,.gp [data-gt]'); if (!t || e.button !== 0 || e.target.closest('.cbrm')) return;
    drag.id = t.dataset.cbp || t.dataset.cb || 'g:' + t.dataset.gt; if (!REG.has(drag.id)) { drag.id = ''; return; } drag.x = e.clientX; drag.y = e.clientY; drag.moved = false;
  }, true);
  document.addEventListener('pointermove', (e) => {
    if (!drag.id) return;
    if (!drag.moved) { if (Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < 5) return; drag.moved = true; setOpen(true); const d = REG.get(drag.id); drag.ghost = el('div', 'cbghost', (d.icon ? d.icon + ' ' : '') + d.title); document.body.append(drag.ghost); }
    drag.ghost.style.left = e.clientX + 8 + 'px'; drag.ghost.style.top = e.clientY + 8 + 'px';
    const z = zoneAt(e.clientX, e.clientY); fixEl.classList.toggle('cbtarget', !!z && z.z === 'fix'); lineEl.classList.toggle('cbtarget', !!z && z.z === 'line');
  }, true);
  const dragEnd = (e, ok) => {
    if (!drag.id) return; const id = drag.id, moved = drag.moved; drag.id = '';
    if (drag.ghost) { drag.ghost.remove(); drag.ghost = null; } fixEl.classList.remove('cbtarget'); lineEl.classList.remove('cbtarget');
    if (moved && ok) { const z = zoneAt(e.clientX, e.clientY), over = document.elementFromPoint(e.clientX, e.clientY); if (z) place(id, z.z, z.i); else if (over && over.closest('.cbpal,.gp')) place(id, ''); } // 拖回面板 = 拿掉
    setTimeout(() => { drag.moved = false; }, 0); linger();
  };
  document.addEventListener('pointerup', (e) => dragEnd(e, true), true);
  document.addEventListener('pointercancel', (e) => dragEnd(e, false), true);
  document.addEventListener('click', (e) => {
    const t = e.target.closest && e.target.closest('[data-cbrm],[data-cbadd],[data-cbp]');
    if (!t) { if (palOpen && !e.target.closest('.cbpal')) palToggle(false); return; }
    e.stopPropagation(); if (drag.moved) return;
    if (t.dataset.cbrm) place(t.dataset.cbrm, '');
    else if (t.dataset.cbadd) palToggle(!palOpen);
    else if (t.dataset.cbp) { const id = t.dataset.cbp; place(id, where(id) ? '' : 'line'); }
  }, true);
  document.addEventListener('keydown', (e) => {
    const t = e.target.closest && e.target.closest('[data-cbp]');
    if (t && (e.key === 'Enter' || e.key === 'Delete' || e.key === 'Backspace')) { e.preventDefault(); e.stopPropagation(); const id = t.dataset.cbp; place(id, e.key === 'Enter' ? (e.shiftKey ? 'fix' : 'line') : ''); palPaint(); palEl.querySelector(`[data-cbp="${id}"]`)?.focus(); return; }
    if (e.key === 'Escape' && (palOpen || calBox)) { e.stopPropagation(); if (calBox) calClose(); else palToggle(false); }
  }, true);

  /* ---------- 行事曆彈窗:艦長室的萬年行事曆 + 今天 / 本週排程 ---------- */
  let calBox = null, calPanel = null, calFrom = null;
  function calClose() { if (calPanel && calPanel.destroy) calPanel.destroy(); calPanel = null; if (calBox) calBox.remove(); calBox = null; if (calFrom) calFrom.focus(); calFrom = null; }
  // 天氣:aibd 有沒有 /api/v1/wx 先問一次(404 = 沒有這支 ⇒ 之後都不畫;001c4 約定有這支就一律 200,查無地點不用 404)
  // 有這支時錯誤是 200 + {code: none | http | key},面板照 C2 / C3 各寫一句白話;AI 憑證 403 等其他錯誤 = 讀不到
  const WX_PATH = '/api/v1/wx';
  let WXOK = null;
  const wxGet = (rg, pl) => get(WX_PATH + '?region=' + encodeURIComponent(rg) + '&place=' + encodeURIComponent(pl)).then((d) => { if (!d || d.code || !d.days) throw d || {}; return d; });
  const wxProbe = () => (WXOK !== null || !window.WX ? Promise.resolve() : get(WX_PATH + '?region=TW&place=' + encodeURIComponent(wxPlace() || '臺北市')).then(() => { WXOK = true; }, (e) => { WXOK = !(e && e.status === 404); }));
  // 下面兩支照搬艦長室 index.html(wxPlace / wxDetect)
  const wxPlace = () => { try { return localStorage.getItem('ez2.wx.place') || localStorage.getItem('ez2.wx.auto') || undefined; } catch (e) { return undefined; } };   // 手選的優先,再來是上次自動偵測到的
  function wxDetect(panel, region) {   // 沒手選過 ⇒ 問瀏覽器定位、挑最近的城市;座標只在這台瀏覽器算,伺服器只收到城市代號
    const PL = (window.WX && window.WX.PLACES[region]) || []; let manual = null; try { manual = localStorage.getItem('ez2.wx.place'); } catch (e) { /* 沒有 */ }
    if ((manual && PL.some((p) => p.id === manual)) || !navigator.geolocation || !PL.some((p) => p.lat != null)) return;
    navigator.geolocation.getCurrentPosition((pos) => { const a = pos.coords.latitude, o = pos.coords.longitude; let best = null, bd = 25;   // 離最近的城市超過約 5 度(人在別國)⇒ 不換
      for (const p of PL) if (p.lat != null) { const d = (p.lat - a) ** 2 + ((p.lon - o) * Math.cos(a * Math.PI / 180)) ** 2; if (d < bd) { bd = d; best = p; } }
      if (!best) return; try { localStorage.setItem('ez2.wx.auto', best.id); } catch (e) { /* 存不了 */ } if (calPanel === panel && panel.place) panel.place(best.id); }, () => {}, { maximumAge: 6 * 3600 * 1000, timeout: 10000 }); }
  function calOpen(from) {
    if (!window.CALENDAR || !window.CALENDAR.mount) return todo();
    if (WXOK === null && window.WX) { wxProbe().then(() => calOpen(from)); return; }
    calClose(); calFrom = from; calBox = el('div', 'caldlg cbcaldlg'); calBox.setAttribute('role', 'dialog'); calBox.setAttribute('aria-modal', 'true'); calBox.setAttribute('aria-label', '行事曆');
    document.body.append(calBox);
    // 艦長室 showCalendar 同一個呼叫(含天氣 / 地點 / 自動偵測);天氣由 aibd 代理(001c4,形狀同艦長室 /api/wx),aibd 沒有這支 ⇒ 不給 weather,面板就不畫天氣
    calPanel = window.CALENDAR.mount(calBox, { now: Date.now(), lang: 'zh-TW', onClose: calClose,
      weather: window.WX && WXOK ? wxGet : undefined,
      place: wxPlace(), onPlace: (id) => { try { localStorage.setItem('ez2.wx.place', id); } catch (e) { /* 存不了:這次有效 */ } } });
    if (window.WX && WXOK && window.CALENDAR.regionOf) wxDetect(calPanel, window.CALENDAR.regionOf('zh-TW'));
    const sc = el('section', 'cbsched'); sc.append(el('h5', '', '今天 / 本週排程'));
    const b = el('button', 'g gdash', '—'); b.type = 'button'; b.dataset.todo = 'sched'; b.title = '排程外掛還在開發中'; b.setAttribute('aria-label', '今天 / 本週排程:排程外掛還在開發中'); b.addEventListener('click', (e) => { e.stopPropagation(); todo('排程外掛還在開發中'); });
    sc.append(b); (calPanel && calPanel.el || calBox).append(sc);
    calBox.addEventListener('pointerdown', (e) => { if (e.target === calBox) calClose(); });
  }

  /* ---------- 掛上去 ---------- */
  function start() {
    const hd = window.__dlg && window.__dlg.hd; if (!hd) return setTimeout(start, 300);
    hd.append(fixEl, lineEl);
    const gs = hd.querySelector('.gs');
    for (const n of [gs, lineEl]) if (n) { n.addEventListener('pointerenter', () => setOpen(true)); n.addEventListener('pointerleave', linger); n.addEventListener('focusin', () => setOpen(true)); n.addEventListener('focusout', linger); }
    paint(); addEventListener('resize', paint);
    if (window.ResizeObserver) { const ro = new ResizeObserver(() => paint()); ro.observe(hd); if (gs) ro.observe(gs); } // 分頁一開始藏著(寬 0)⇒ 露出來時重算固定段放幾格 setInterval(() => { if (!document.hidden) paint(); }, 5000);
    get('/api/v1/plugins').then((L) => { const A = Array.isArray(L) ? L : (L && L.plugins) || []; installed = new Set(A.filter((x) => x && x.kind === 'widget' && x.id).map((x) => String(x.id))); paint(); }, () => { /* 舊 aibd 沒有清單:畫第一方三個 */ });
  }
  start();
})();
