/* r40 對話框上緣小工具列(b58db 12-15;9ad07 派工、Andy 定:pending/SPEC-chatbar-widgets-9ad07-1215.md;外掛宣告照 001c4 DESIGN-resource-budget §19.6 / §20)
   - 每個小工具是一個外掛:widgets/<id>/plugin.json(kind widget、compute_tier null);這裡登記 {id, title, icon, mount(el) → 收掉的函式, warn(), has()}
     沒裝就不出現:aibd 有 GET /api/v1/plugins 就只畫清單裡的;還沒有這支(舊 aibd)⇒ 畫跟頁面一起出貨的三個第一方小工具
   - 只有一條(Andy 12-15 合併,9ad07 轉):右上那顆膠囊(chat-gauge13 的 .gs)就是這條。展開:「＞ 收合… | 固定… ＋」;收起:「＜ | 固定… ＋」
     「|」右邊 = 固定(一直看得到),左邊 = 收合(展開才看得到);箭頭切換、記在這台瀏覽器。預設固定 = 記憶體、空間,其他都在收合
   - CPU / 記憶體 / 空間 / 熱度就是曲線那幾格(小橫條 + 數字),各只出現一次;讀不到數字的(後端沒給)先不出現,有值才出現
   - 收起時,收合裡到警戒的小工具自己亮到固定段
   - 格子從面板拖到「|」左右兩段(pointer 事件,不用 HTML5 拖放,三家瀏覽器一樣);條上的格子可拖著排順序、換段、拖回面板或按 × 拿掉
   - 設定存 aibd 的頁面設定 chatbar(page_prefs;9ad07 12-16,18992):GET /api/v1/prefs/chatbar 讀得到才走這條,prefs_set 帶 expected_revision、409 重讀再送;
     讀到 revision 0 又是空的 ⇒ 把這台瀏覽器的 aib.r40.chatbar 搬過去一次、刪掉那個 key;之後不再寫瀏覽器。舊 aibd(讀不到)⇒ 照舊存這台瀏覽器(v 2;舊的格式照預設)
   - 天氣城市(ez2.wx.place 手選的 / ez2.wx.auto 定位挑最近的)同一個做法,名字 wx:{place, auto};只存城市代號,座標不出瀏覽器
   燈管時鐘(nixie-tick.js / nixie.css)、萬年行事曆(calendar.js / calendar.css)由 apps/web/tools/r40-widgets.mjs 從艦長室照搬 */
(function () {
  'use strict';
  const KEY = 'aib.r40.chatbar';
  const tok = () => { try { return sessionStorage.getItem('aib.page_credential') || ''; } catch (e) { return ''; } };
  const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
  const post = (p, b) => fetch(p, { method: 'POST', headers: tabH({ Authorization: 'Bearer ' + tok(), 'Content-Type': 'application/json' }), body: JSON.stringify(b), cache: 'no-store', credentials: 'omit' }).then((r) => (r.ok ? r.json() : Promise.reject(Object.assign(new Error('HTTP ' + r.status), { status: r.status }))));
  const get = (p) => fetch(p, { headers: tabH({ Authorization: 'Bearer ' + tok() }), cache: 'no-store', credentials: 'omit' }).then((r) => (r.ok ? r.json() : Promise.reject(Object.assign(new Error('HTTP ' + r.status), { status: r.status }))));
  const el = (tag, cls, txt) => { const e = document.createElement(tag); if (cls) e.className = cls; if (txt != null) e.textContent = txt; return e; };
  const todo = (t) => { if (window.__r40Todo) window.__r40Todo(t); };

  /* ---------- 登記 ---------- */
  const REG = new Map(), BUILTIN = ['nixie-clock', 'calendar'];
  let installed = null; // null = 還不知道;Set = aibd 清單裡 kind widget 的 id
  const reg = (d) => { REG.set(d.id, d); };
  const usable = (id) => REG.has(id) && (id.startsWith('g:') || (installed ? installed.has(id) : BUILTIN.includes(id)));
  window.__r40Widgets = { reg, get ids() { return [...REG.keys()].filter(usable); } };

  // 頁面語言 → 行事曆用的四語之一(<html lang> 由 r40 外框設;認不得的照繁中)
  const pgLang = () => { const l = String(document.documentElement.lang || '').toLowerCase(); return l.startsWith('en') ? 'en' : l.startsWith('ja') ? 'ja' : l.startsWith('ko') ? 'ko' : 'zh-TW'; };
  // 燈管時鐘:艦長室原樣
  reg({ id: 'nixie-clock', title: '燈管時鐘', icon: '🕰', mount(box) { const n = el('span', 'nixie'); n.setAttribute('role', 'timer'); n.setAttribute('aria-live', 'off'); box.append(n); return window.__nixieMount ? window.__nixieMount(n) : () => {}; } });
  // 行事曆:膠囊 = 今天日期 + 星期(艦長室 chipCal 的字);點開 = 萬年行事曆 + 今天 / 本週排程
  reg({ id: 'calendar', title: '行事曆', icon: '📅', mount(box) {
    const b = el('button', 'cbcal'); b.type = 'button';
    // 星期跟頁面語言(Andy 12-17 en / ja 截圖還是「週四」):照 <html lang>,換語言當下重畫(不另開計時)
    const draw = () => { const d = new Date(), L = pgLang(), txt = '📅 ' + (d.getMonth() + 1) + '/' + d.getDate() + ' ' + new Intl.DateTimeFormat(L, { weekday: 'short' }).format(d), full = new Intl.DateTimeFormat(L, { dateStyle: 'full' }).format(d) + ' · 點開看萬年行事曆與排程';
      if (b.textContent !== txt) b.textContent = txt; if (b.title !== full) { b.title = full; b.setAttribute('aria-label', full); } };
    b.addEventListener('click', (e) => { if (!drag.moved) calOpen(b); e.stopPropagation(); });
    draw(); const iv = setInterval(() => { if (!document.hidden) draw(); }, 60000); box.append(b);
    const lo = typeof MutationObserver === 'function' ? new MutationObserver(draw) : null; if (lo) lo.observe(document.documentElement, { attributes: true, attributeFilter: ['lang'] });
    return () => { clearInterval(iv); if (lo) lo.disconnect(); };
  }, warn: () => false }); // 排程前 5 分鐘亮:排程外掛還在開發中(r40-data sched not_built)⇒ 先不亮
  // 曲線那幾格(chat-gauge13 畫的小橫條 + 數字)本身就是條上的格子:把它的 .gw 搬進「|」左 / 右那段,點它照樣開最近 10 分鐘
  // 它沒數字(H[k] 沒有 ⇒ span 是空的)= 後端沒給 ⇒ 不出現(CPU 使用率、熱度目前 aibd 沒給:列給 9ad07)
  const gsEl = () => document.querySelector('.gs'), gwOf = (k) => { const g = gsEl(); return g && g.querySelector(`.gw[data-w="${k}"]`); };
  const gText = (k) => { const w = gwOf(k), s = w && w.querySelector('[data-g] span'); return s ? s.textContent.trim() : ''; };
  // 溫度只有一格(Andy 12-15:熱度與溫度是同一個,9ad07 轉):就是曲線那格 temp;數字由 r40-chat-data 餵(/api/v1/budget 有就先用,沒有讀 /api/v1/thermal,同舊頁)
  // 顏色照 aibd 給的等級(RES.tempLv:warn = 提示色、hot = 橘、crit = 紅),不照曲線格自己的門檻;到警戒(hot / crit)才自己亮出來
  const TLV = { ok: '0', warn: 'h', hot: '1', crit: '2', critical: '2' };
  const tLv = () => (window.__RES && window.__RES.tempLv) || '';
  for (const [k, n] of [['cpu', 'CPU'], ['mem', '記憶體'], ['disk', '空間'], ['temp', '溫度']]) reg({ id: 'g:' + k, title: n, icon: '', gauge: true, mount(box) {
    const w = gwOf(k); if (w) box.append(w);
    return () => { const g = gsEl(), x = gwOf(k); if (g && x) g.append(x); }; // 拿掉 = 放回 .gs 底下(藏著),它照樣自己量
  }, has: () => (k === 'cpu' ? !!(window.__RES && window.__RES.cpuOn) || (!!gText(k) && gText(k) !== '—') : !!gText(k)), warn: () => { const g = document.querySelector(`.gs [data-g="${k}"]`); if (!g) return false;
    if (k === 'disk') { const m = /剩\s*(\d+)G/.exec(gText(k)); return !!m && Number(m[1]) < 20; } // Andy:空間 <20G 亮
    if (k === 'temp' && tLv()) return tLv() === 'hot' || tLv() === 'crit' || tLv() === 'critical'; // Andy 12-15:warn =「高於平常閒置,有人在用」不是故障
    return Number(g.dataset.l) > 0; } });

  /* ---------- 設定 ---------- */
  // v 2(Andy 12-15 合併成一條):fix = 「|」右邊固定、line = 左邊收合、open = 箭頭展開著;舊格式(fix = 標題右邊那段)不搬,照預設
  const DEF = () => ({ v: 2, fix: ['g:mem', 'g:disk'], line: ['nixie-clock', 'calendar', 'g:cpu', 'g:temp'], open: false });
  const one = (L) => [...new Set(L.map((x) => (x === 'temperature' ? 'g:temp' : x)))]; // 以前的 🌡 溫度小工具併進曲線那格溫度
  // 照規矩整理一份(瀏覽器存的 {v:2,…} 跟 aibd 存的 {fix, line, open} 同一支);不像樣 ⇒ null
  const norm = (v) => { if (!v || !Array.isArray(v.fix) || !Array.isArray(v.line)) return null; const fix = one(v.fix.filter((x) => typeof x === 'string')); return { v: 2, fix, line: one(v.line.filter((x) => typeof x === 'string')).filter((x) => !fix.includes(x)), open: v.open === true }; };
  const lsOld = () => { try { const v = JSON.parse(localStorage.getItem(KEY) || 'null'); return v && v.v === 2 ? norm(v) : null; } catch (e) { return null; } }; // 壞了 / 舊格式 ⇒ 照預設
  const P = lsOld() || DEF();

  /* ---------- 頁面設定存 aibd(page_prefs;照 r40-data pinLoad / pinSave) ---------- */
  const PF = { chatbar: { rev: 0, srv: false, q: Promise.resolve() }, wx: { rev: 0, srv: false, q: Promise.resolve() } };
  const pfGet = (n) => get('/api/v1/prefs/' + n).then((j) => { if (!j || j.name !== n || !j.value || typeof j.value !== 'object' || Array.isArray(j.value) || !Number.isFinite(j.revision)) throw new Error('prefs ' + n); return j; });
  const pfPut = (n, value) => post('/api/v1/act', { type: 'prefs_set', name: n, expected_revision: PF[n].rev, value }).then((r) => { PF[n].rev = Number(r && r.revision) || PF[n].rev + 1; });
  const lsDrop = (keys) => { for (const k of keys) try { localStorage.removeItem(k); } catch (e) { /* 刪不了:下次再刪 */ } };
  // 存:照順序一筆一筆送;409(別的分頁改過)⇒ 重讀 revision 再送這一頁的(本人剛按的為準)
  function pfSave(n, value) {
    const F = PF[n];
    F.q = F.q.then(() => pfPut(n, value)).catch(async (e) => { if (e.status !== 409) throw e; F.rev = (await pfGet(n)).revision; return pfPut(n, value); }).catch((e) => console.warn('r40: 設定沒存進 AIB', n, e));
  }
  // 讀:讀不到(舊 aibd / 不認得這個名字)⇒ false,照舊用瀏覽器;revision 0 又是空的 ⇒ 搬瀏覽器那份過去(409 = 別的分頁搬過了,照 aibd 的),搬完刪 key
  async function pfLoad(n, keys, old, take) {
    const F = PF[n]; let j; try { j = await pfGet(n); } catch (e) { return false; }
    F.srv = true; F.rev = j.revision;
    if (j.revision || Object.keys(j.value).length) { take(j.value); lsDrop(keys); return true; }
    const was = old(); if (!was) { lsDrop(keys); return true; }
    try { await pfPut(n, was); take(was); lsDrop(keys); } catch (e) {
      if (e.status === 409) { try { const k = await pfGet(n); F.rev = k.revision; take(k.value); lsDrop(keys); } catch (x) { take(was); } } else take(was); // 存不進去(403 等):這一頁先照舊的,key 留著下次再搬
    }
    return true;
  }
  const save = () => { if (PF.chatbar.srv) return pfSave('chatbar', { fix: P.fix.slice(), line: P.line.slice(), open: P.open }); try { localStorage.setItem(KEY, JSON.stringify({ v: 2, fix: P.fix, line: P.line, open: P.open })); } catch (e) { /* 存不了:這次有效 */ } };
  const cbLoad = () => pfLoad('chatbar', [KEY], () => { const o = lsOld(); return o && { fix: o.fix, line: o.line, open: o.open }; }, (v) => { const n = norm(v); if (n) { Object.assign(P, n); paint(); } });
  const where = (id) => (P.fix.includes(id) ? 'fix' : P.line.includes(id) ? 'line' : '');
  function place(id, to, at) {
    P.fix = P.fix.filter((x) => x !== id); P.line = P.line.filter((x) => x !== id);
    if (to === 'fix' || to === 'line') { const L = P[to]; L.splice(at == null || at > L.length ? L.length : at, 0, id); }
    save(); paint();
  }
  function setOpen(on) { if (P.open === on) return; P.open = on; save(); paint(); }
  window.__r40Widgets.place = place; window.__r40Widgets.prefs = P; window.__r40Widgets.setOpen = setOpen;

  /* ---------- 畫:全部在 .gs 裡 ---------- */
  const arrow = el('button', 'cbarw'), lineEl = el('div', 'cbz cbx'), bar = el('span', 'cbbar'), fixEl = el('div', 'cbz cbfix'), add = el('button', 'cbadd', '＋'), palEl = el('div', 'cbpal');
  arrow.type = 'button'; arrow.dataset.cbarw = '1'; arrow.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 5l7 7-7 7"/></svg>';
  add.type = 'button'; add.dataset.cbadd = '1'; add.setAttribute('aria-label', '加小工具'); add.title = '加小工具:拖到「|」右邊固定、左邊收合';
  bar.setAttribute('aria-hidden', 'true'); bar.title = '右邊固定(一直看得到),左邊收合(展開才看得到)';
  fixEl.setAttribute('role', 'group'); fixEl.setAttribute('aria-label', '固定顯示的小工具');
  lineEl.setAttribute('role', 'group'); lineEl.setAttribute('aria-label', '收合的小工具(展開才看得到)');
  palEl.setAttribute('role', 'dialog'); palEl.setAttribute('aria-label', '小工具:拖到「|」右邊固定、左邊收合');
  const MOUNT = new Map(); // id → {cell, off}
  function cellOf(id) {
    let m = MOUNT.get(id); if (m) return m.cell;
    const d = REG.get(id), cell = el('span', 'cbc' + (d.gauge ? ' cbgc' : '')); cell.dataset.cb = id;
    const off = d.mount(cell) || (() => {});
    const x = el('button', 'cbrm', '×'); x.type = 'button'; x.dataset.cbrm = id; x.setAttribute('aria-label', '從上緣拿掉「' + d.title + '」'); x.title = '拿掉'; cell.append(x);
    MOUNT.set(id, { cell, off }); return cell;
  }
  function drop(id) { const m = MOUNT.get(id); if (!m) return; m.off(); m.cell.remove(); MOUNT.delete(id); }
  const shows = (id) => { if (!usable(id)) return false; const d = REG.get(id); return !d.has || !!d.has(); };
  let dragOpen = false;
  function paint() {
    const gs = gsEl(); if (!gs) return;
    const open = P.open || dragOpen;
    const lit = P.open ? [] : P.line.filter((id) => shows(id) && REG.get(id).warn && REG.get(id).warn()); // 收起時到警戒:自己亮到固定段
    const fx = lit.concat(P.fix.filter(shows)), ln = open ? P.line.filter((id) => shows(id) && !lit.includes(id)) : [];
    const keep = new Set([...fx, ...ln]);
    for (const id of [...MOUNT.keys()]) if (!keep.has(id)) drop(id);
    sync(lineEl, ln); sync(fixEl, fx);
    for (const [id, m] of MOUNT) m.cell.classList.toggle('lit', lit.includes(id));
    for (const g of gs.querySelectorAll('.cbz .gw [data-g]')) if (g.tabIndex !== 0) g.tabIndex = 0;
    { const t = MOUNT.get('g:temp'), l = TLV[tLv()] || ''; if (t && t.cell.dataset.tl !== l) { if (l) t.cell.dataset.tl = l; else delete t.cell.dataset.tl; } }
    { const c = gs.querySelector('.cbz [data-g="cpu"] span'); if (c && !c.textContent) { c.textContent = '—'; c.parentNode.title = 'CPU:aibd 剛開,下一次量才有數字'; } } // 新 aibd 第一次問是 null:先寫「—」,chat-gauge13 有點了會蓋掉 // chat-gauge13 的 fit 會把它沒排到的設 -1;在條上的都要按得到
    gs.dataset.cbopen = open ? '1' : '0'; lineEl.hidden = !open;
    const al = P.open ? '收起來:只留「|」右邊固定的' : '展開:看「|」左邊收合的小工具';
    if (arrow.getAttribute('aria-label') !== al) { arrow.setAttribute('aria-label', al); arrow.title = al; arrow.setAttribute('aria-expanded', String(P.open)); }
    fit(gs); if (palOpen) palPaint();
  }
  function sync(box, ids) { const want = ids.map(cellOf); want.forEach((c, i) => { if (box.children[i] !== c) box.insertBefore(c, box.children[i] || null); }); for (const c of [...box.children]) if (!want.includes(c)) c.remove(); }
  // 寬度:整條從右上往左長,收合段放不下就自己捲(不壓到中間的 ▲、也不壓到左邊的名牌)
  function fit(gs) {
    const hd = window.__dlg && window.__dlg.hd; if (!hd || lineEl.hidden) return;
    const up = document.querySelector('.box.ctr .pull'), pl = hd.querySelector('.plates'), g = gs.getBoundingClientRect();
    const u = up && up.getBoundingClientRect(), left = u && u.width && u.right < g.right ? u.right + 8 : pl ? pl.getBoundingClientRect().right + 10 : 0;
    const rest = g.width - lineEl.getBoundingClientRect().width;
    const mw = Math.max(0, Math.floor(g.right - left - rest)) + 'px';
    if (lineEl.style.maxWidth !== mw) lineEl.style.maxWidth = mw;
    lineEl.classList.toggle('cbmore', lineEl.scrollWidth > lineEl.clientWidth + 1); // 放不下:兩頭淡出、滾輪往旁邊捲(▲ 在中間不動,窄的時候收合段會比內容短)
  }
  lineEl.addEventListener('wheel', (e) => { if (lineEl.scrollWidth <= lineEl.clientWidth + 1 || Math.abs(e.deltaY) <= Math.abs(e.deltaX)) return; e.preventDefault(); lineEl.scrollLeft += e.deltaY; }, { passive: false });

  /* ---------- 面板(可拖的格子)---------- */
  let palOpen = false;
  function palPaint() {
    palEl.textContent = '';
    palEl.append(el('h5', '', '小工具'), el('p', 'cbhint', '拖到「|」右邊 = 固定,一直看得到;拖到「|」左邊 = 收合,按 ＞ 展開才看得到。點一下放到固定;拖回這裡或按 × 拿掉。沒有數字的先不出現,有值才出現。'));
    const row = el('div', 'cbrow');
    for (const id of window.__r40Widgets.ids) { const d = REG.get(id), w = where(id), b = el('button', 'cbp' + (w ? ' on' : ''), (d.icon ? d.icon + ' ' : '') + d.title); b.type = 'button'; b.dataset.cbp = id; b.dataset.at = w;
      if (w && !shows(id)) b.title = '現在沒有數字,有值才出現在條上';
      b.setAttribute('aria-label', d.title + (w === 'fix' ? '(固定)' : w === 'line' ? '(收合)' : '') + ':Enter 放到固定,Shift+Enter 放到收合,Delete 拿掉'); row.append(b); }
    palEl.append(row);
  }
  function palToggle(on) { palOpen = on; if (on) { palPaint(); document.body.append(palEl); const r = add.getBoundingClientRect(); palEl.style.top = Math.round(r.bottom + 8) + 'px'; palEl.style.right = Math.max(8, Math.round(innerWidth - r.right)) + 'px'; } else palEl.remove(); }

  /* ---------- 拖曳(pointer 事件)---------- */
  const drag = { id: '', ghost: null, x: 0, y: 0, moved: false };
  function zoneAt(x, y) { for (const [z, box] of [['fix', fixEl], ['line', lineEl]]) { if (box.hidden) continue; const r = box.getBoundingClientRect(); if (x >= r.left - 6 && x <= r.right + 6 && y >= r.top - 14 && y <= r.bottom + 14) { const cs = [...box.querySelectorAll(':scope>.cbc')].filter((c) => c.dataset.cb !== drag.id); let i = cs.findIndex((c) => { const q = c.getBoundingClientRect(); return x < q.left + q.width / 2; }); if (i < 0) i = cs.length; return { z, i }; } } return null; }
  document.addEventListener('pointerdown', (e) => {
    const t = e.target.closest && e.target.closest('[data-cbp],.cbc,.gp [data-gt]'); if (!t || e.button !== 0 || e.target.closest('.cbrm')) return;
    drag.id = t.dataset.cbp || t.dataset.cb || 'g:' + t.dataset.gt; if (!REG.has(drag.id)) { drag.id = ''; return; } drag.x = e.clientX; drag.y = e.clientY; drag.moved = false;
  }, true);
  document.addEventListener('pointermove', (e) => {
    if (!drag.id) return;
    if (!drag.moved) { if (Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < 5) return; drag.moved = true; const gs = gsEl(); if (gs) gs.classList.add('cbdrag'); dragOpen = true; paint(); const d = REG.get(drag.id); drag.ghost = el('div', 'cbghost', (d.icon ? d.icon + ' ' : '') + d.title); document.body.append(drag.ghost); }
    drag.ghost.style.left = e.clientX + 8 + 'px'; drag.ghost.style.top = e.clientY + 8 + 'px';
    const z = zoneAt(e.clientX, e.clientY); fixEl.classList.toggle('cbtarget', !!z && z.z === 'fix'); lineEl.classList.toggle('cbtarget', !!z && z.z === 'line');
  }, true);
  const dragEnd = (e, ok) => {
    if (!drag.id) return; const id = drag.id, moved = drag.moved; drag.id = '';
    if (drag.ghost) { drag.ghost.remove(); drag.ghost = null; } fixEl.classList.remove('cbtarget'); lineEl.classList.remove('cbtarget');
    let to = null; if (moved && ok) { const z = zoneAt(e.clientX, e.clientY), over = document.elementFromPoint(e.clientX, e.clientY); if (z) to = z; else if (over && over.closest('.cbpal,.gp')) to = { z: '' }; } // 拖回面板 = 拿掉
    const gs = gsEl(); if (gs) gs.classList.remove('cbdrag'); dragOpen = false;
    if (to) place(id, to.z, to.i); else if (moved) paint();
    setTimeout(() => { drag.moved = false; }, 0);
  };
  document.addEventListener('pointerup', (e) => dragEnd(e, true), true);
  document.addEventListener('pointercancel', (e) => dragEnd(e, false), true);
  // 拖完放開的那一下不算點(曲線格的點開在 chat-gauge13 的 document 捕捉階段,這裡在 window 先擋)
  addEventListener('click', (e) => { if (drag.moved && e.target.closest && e.target.closest('.gs,.cbpal')) { e.stopPropagation(); e.preventDefault(); } }, true);
  document.addEventListener('click', (e) => {
    const t = e.target.closest && e.target.closest('[data-cbrm],[data-cbadd],[data-cbp],[data-cbarw]');
    if (!t) { if (palOpen && !e.target.closest('.cbpal')) palToggle(false); return; }
    e.stopPropagation(); if (drag.moved) return;
    if (t.dataset.cbarw) setOpen(!P.open);
    else if (t.dataset.cbrm) place(t.dataset.cbrm, '');
    else if (t.dataset.cbadd) palToggle(!palOpen);
    else if (t.dataset.cbp) { const id = t.dataset.cbp; place(id, where(id) ? '' : 'fix'); }
  }, true);
  document.addEventListener('keydown', (e) => {
    const t = e.target.closest && e.target.closest('[data-cbp]');
    if (t && (e.key === 'Enter' || e.key === 'Delete' || e.key === 'Backspace')) { e.preventDefault(); e.stopPropagation(); const id = t.dataset.cbp; place(id, e.key === 'Enter' ? (e.shiftKey ? 'line' : 'fix') : ''); palPaint(); palEl.querySelector(`[data-cbp="${id}"]`)?.focus(); return; }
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
  const WXK = ['ez2.wx.place', 'ez2.wx.auto'];
  const wxLs = () => { const o = {}; try { o.place = localStorage.getItem(WXK[0]) || null; o.auto = localStorage.getItem(WXK[1]) || null; } catch (e) { o.place = o.auto = null; } return o; };
  const WXP = wxLs(); // 這一頁用的那份;aibd 有就換成 aibd 的
  const wxStr = (v) => (typeof v === 'string' && v ? v : null);
  const wxSet = (k, id) => { WXP[k] = id; if (PF.wx.srv) return pfSave('wx', { place: WXP.place, auto: WXP.auto }); try { localStorage.setItem(WXK[k === 'place' ? 0 : 1], id); } catch (e) { /* 存不了:這次有效 */ } };
  const wxLoad = () => pfLoad('wx', WXK, () => { const o = wxLs(); return o.place || o.auto ? o : null; }, (v) => { WXP.place = wxStr(v.place); WXP.auto = wxStr(v.auto); });
  const wxPlace = () => WXP.place || WXP.auto || undefined;   // 手選的優先,再來是上次自動偵測到的
  function wxDetect(panel, region) {   // 沒手選過 ⇒ 問瀏覽器定位、挑最近的城市;座標只在這台瀏覽器算,伺服器只收到城市代號
    const PL = (window.WX && window.WX.PLACES[region]) || []; const manual = WXP.place;
    if ((manual && PL.some((p) => p.id === manual)) || !navigator.geolocation || !PL.some((p) => p.lat != null)) return;
    navigator.geolocation.getCurrentPosition((pos) => { const a = pos.coords.latitude, o = pos.coords.longitude; let best = null, bd = 25;   // 離最近的城市超過約 5 度(人在別國)⇒ 不換
      for (const p of PL) if (p.lat != null) { const d = (p.lat - a) ** 2 + ((p.lon - o) * Math.cos(a * Math.PI / 180)) ** 2; if (d < bd) { bd = d; best = p; } }
      if (!best) return; wxSet('auto', best.id); if (calPanel === panel && panel.place) panel.place(best.id); }, () => {}, { maximumAge: 6 * 3600 * 1000, timeout: 10000 }); }
  // 帳號恢復日(Andy 12-15 行事曆定稿):acct_list 每組的 limited_until(到上限的那組什麼時候放出來,含 18992 讀到的 regain access on 日期)
  // ⇒ 那天標 🔑「<帳號> 恢復 · 時:分」;有 Key 帳號時每月 1 號標「Key 每月用量歸零」。其他(幾位 AI 在做、本週走完幾項)後台還沒有按日讀的口:不放、不寫假數字
  const PVN = { claude: 'Claude', codex: 'Codex', grok: 'Grok', copilot: 'Copilot', agy: 'Antigravity', gemini: 'Gemini' };
  const CAL = { at: 0, back: [], key: false };
  const hm = (d) => String(d.getHours()).padStart(2, '0') + ':' + String(d.getMinutes()).padStart(2, '0');
  const calAcct = () => (Date.now() - CAL.at < 60000 ? Promise.resolve() : post('/api/v1/act', { type: 'acct_list' }).then((r) => {
    const back = [], nowS = Date.now() / 1000; let key = false;
    for (const P of (r && Array.isArray(r.providers) ? r.providers : [])) for (const a of (P && Array.isArray(P.accounts) ? P.accounts : [])) {
      if (!a) continue; if (a.method === 'api_key') key = true;
      const u = Number(a.limited_until); if (u > nowS) back.push({ at: new Date(u * 1000), name: String(a.label || (a.first ? (PVN[P.provider] || P.provider) + ' 原本的登入' : a.id)) });
    }
    back.sort((x, y) => x.at - y.at); CAL.back = back; CAL.key = key; CAL.at = Date.now();
  }, () => { CAL.back = []; CAL.key = false; CAL.at = Date.now(); })); // 舊 aibd / 外掛沒開:沒有恢復日可標
  const sameDay = (d, y, m, dd) => d.getFullYear() === y && d.getMonth() + 1 === m && d.getDate() === dd;
  const calMarks = (y, m, d) => {
    const L = CAL.back.filter((b) => sameDay(b.at, y, m, d)).map((b) => ({ icon: '🔑', k: 'key', title: b.name + ' 恢復 · ' + hm(b.at) }));
    if (CAL.key && d === 1) L.push({ icon: '🔑', k: 'key', title: 'Key 每月用量歸零' });
    return L;
  };
  function calDetail(y, m, d) {
    const box = el('div', 'cbday'), L = calMarks(y, m, d);
    if (!L.length) box.append(el('div', 'cbnone', '這一天沒有紀錄'));
    for (const x of L) box.append(el('div', 'cbrec', x.icon + ' ' + x.title));
    return box;
  }
  function calSide(root) {
    const sc = el('section', 'cbsched'); sc.append(el('h5', '', '今天 / 本週'));
    const n = CAL.back[0], md = (d) => (d.getMonth() + 1) + '/' + d.getDate();
    sc.append(el('div', 'cbrec', n ? '🔑 最近恢復:' + n.name + ' · ' + md(n.at) + ' ' + hm(n.at) : '🔑 沒有帳號在等恢復'));
    const b = el('button', 'cbrec cbsoon', '⏱ 排程外掛還在開發中'); b.type = 'button'; b.dataset.todo = 'sched'; b.title = '排程外掛還在開發中'; b.addEventListener('click', (e) => { e.stopPropagation(); todo('排程外掛還在開發中'); });
    sc.append(b); root.append(sc);
  }
  function calOpen(from) {
    if (!window.CALENDAR || !window.CALENDAR.mount) return todo();
    if (WXOK === null && window.WX) { wxProbe().then(() => calOpen(from)); return; }
    if (Date.now() - CAL.at >= 60000) { calAcct().then(() => calOpen(from)); return; }
    calClose(); calFrom = from; calBox = el('div', 'caldlg cbcaldlg'); calBox.setAttribute('role', 'dialog'); calBox.setAttribute('aria-modal', 'true'); calBox.setAttribute('aria-label', '行事曆');
    document.body.append(calBox);
    // 艦長室 showCalendar 同一個呼叫(含天氣 / 地點 / 自動偵測);天氣由 aibd 代理(001c4,形狀同艦長室 /api/wx),aibd 沒有這支 ⇒ 不給 weather,面板就不畫天氣
    // mark / detail / footFold / after:r40-widgets.mjs 的 C4–C6(🔑 恢復日、點日子的當天紀錄、底部一行可展開、右下今天 / 本週)
    calPanel = window.CALENDAR.mount(calBox, { now: Date.now(), lang: pgLang(), onClose: calClose,
      weather: window.WX && WXOK ? wxGet : undefined,
      place: wxPlace(), onPlace: (id) => wxSet('place', id),
      mark: calMarks, detail: calDetail, footFold: ['紅字 = 台灣放假日;節氣、農曆依香港天文台。', '看完整說明'], after: calSide });
    if (window.WX && WXOK && window.CALENDAR.regionOf) wxDetect(calPanel, window.CALENDAR.regionOf('zh-TW'));
    calBox.addEventListener('pointerdown', (e) => { if (e.target === calBox) calClose(); });
  }

  /* ---------- 掛上去 ---------- */
  function start() {
    const gs = gsEl(); if (!gs) return setTimeout(start, 300);
    const gf = gs.querySelector('.gf'); gs.insertBefore(arrow, gf ? gf.nextSibling : gs.firstChild); // 原本的 ＞(只收曲線)由這條的箭頭取代,css 把它收起來
    arrow.after(lineEl, bar, fixEl, add);
    paint(); addEventListener('resize', paint);
    cbLoad(); wxLoad(); // aibd 存著的版面與天氣城市(舊 aibd ⇒ 照舊用這台瀏覽器的)
    if (window.ResizeObserver) { const hd = window.__dlg && window.__dlg.hd, ro = new ResizeObserver(() => fit(gs)); if (hd) ro.observe(hd); } // 分頁一開始藏著(寬 0)⇒ 露出來時重算收合段多寬
    setInterval(() => { if (!document.hidden) paint(); }, 2000); // 曲線格有沒有數字、溫度、警戒都會變;paint 只搬有變的格子
    // 主機列等其他插槽(外掛規格 v1 §2):r40-slots.js 帶 ctx,主機外掛 widgets/aib-host/ 由它載
    const sl = document.createElement('script'); sl.src = 'widgets/r40-slots.js'; document.head.append(sl);
    const sp = document.createElement('script'); sp.src = 'widgets/r40-space.js'; document.head.append(sp); // 上緣「空間」格的門檻與清理面板(本機)
    get('/api/v1/plugins').then((L) => { const A = Array.isArray(L) ? L : (L && L.plugins) || []; installed = new Set(A.filter((x) => x && x.kind === 'widget' && x.id).map((x) => String(x.id))); paint(); }, () => { /* 舊 aibd 沒有清單:畫第一方三個 */ });
  }
  start();
})();
