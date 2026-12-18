// r45 指令跟 CLI 一樣好用(b58db 12-17;Andy 20:57「使用跟 CLI 裡的體驗一樣」,草圖 VIEW-cli-parity-b58db-1217 第二版 Andy 說可以;9ad07 派)
// - 單打 /model(或 /model 加空白)⇒ 輸入框上方跳選單:↑↓ 選、Enter 確定、Esc 關，滑鼠也能點;現在用的那個標綠點;繼續打字就過濾
// - 名字寬鬆：去空白、大小寫、. - _ 都不算(「Fable 5.2」「fable5.2」「fable」「claude-fable-5-2」同一個)
//   只對到一個 ⇒ 換成 CLI 認得的 id 再送(/model claude-fable-5-2);兩個以上 ⇒ 選單只列對到的;對不到 ⇒ 不送，列出可選的
// - 指令送出後對話裡一定有一行淡字(/model Fable 5.2 已送出 / 已經是 X / /compact 已送出 / 這裡不能用 + 去哪裡做);送出前不說「已換成」(afb95 N1),CLI 的回覆照畫
// - 模型清單先用 aibd capabilities.providers 的 models(ws.js mswList);18992 的 seat_skills models / current / cost_rank / 當場換 定了再接
// - 選單是 body 底下一個 fixed 的層，照輸入框的位置擺(不蓋輸入框);不用 MutationObserver、不用計時器、不寫瀏覽器儲存
(function () {
  'use strict';
  const norm = (s) => String(s == null ? '' : s).toLowerCase().replace(/[\s._\-]+/g, '');
  // 寬鬆對名字 ⇒ 對到的那幾筆(完全一樣的優先;再來開頭一樣;再來包含)
  function match(q, list) {
    const L = Array.isArray(list) ? list.filter((m) => m && m.id) : [], k = norm(q);
    if (!k) return L.slice();
    const keys = (m) => [norm(m.id), norm(m.label), norm(String(m.id).replace(/^claude/i, ''))];
    const eq = L.filter((m) => keys(m).includes(k)); if (eq.length) return eq;
    const pre = L.filter((m) => keys(m).some((x) => x && x.startsWith(k))); if (pre.length) return pre;
    return L.filter((m) => keys(m).some((x) => x && x.includes(k)));
  }
  const parse = (t) => { const m = /^\s*\/([A-Za-z][\w:-]*)(?:\s+([\s\S]*?))?\s*$/.exec(String(t || '')); return m ? { name: m[1].toLowerCase(), arg: m[2] || '' } : null; };
  // 這裡用不了的(只在 CLI 自己的視窗裡有)⇒ 不送，寫去處;沒有去處寫「這版 AIB 還不能做」
  const NOT_HERE = { doctor: '', color: '要換顏色請到「設定 → 外觀」', focus: '', 'reload-plugins': '外掛到「功能 → 外掛」開關', 'terminal-setup': '', login: '要登入請按左下「AI 登入」', logout: '要登出請按左下「AI 登入」' };
  const api = { norm, match, parse, NOT_HERE };
  if (typeof module === 'object' && module.exports) { module.exports = api; return; }

  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const seat = () => { const m = typeof window.__seatMode === 'function' ? String(window.__seatMode() || '') : ''; return /^seat_/.test(m) ? m : ''; };
  const models0 = (s) => { try { return typeof window.__seatModels === 'function' ? window.__seatModels(s) || { list: [], cur: '' } : { list: [], cur: '' }; } catch (e) { return { list: [], cur: '' }; } };
  // Andy 12-18「沒有帶出數字版號,這非常重要」(預覽 6 退件 A):ws.js mswList 的 label 只有別名(fable)。名字改用外框 r40-data.js verName
  //   (跟席位設定、問答板「誰答的」同一條:aibd 有 version_label / model_id 就是「Fable 5.2(claude-fable-5-2)」,還不知道是哪一版就照實寫,不編號碼);
  //   哪一家照這一席(外框席位清單的 provider),找不到才看哪一家有這個 id。外框拿不到(舊頁、單獨開)= 照原 label。打別名照樣對得到(id 就是別名)
  function verOf(s, id) {
    try {
      const R = window.parent !== window && window.parent.r40data; if (!R || typeof R.verName !== 'function') return '';
      const row = ((R._se && R._se.seats) || []).find((x) => x && x.seat_id === s), P = (R._ver && R._ver.capabilities && R._ver.capabilities.providers) || [];
      const b = (row && typeof row.provider === 'string' && row.provider) || ((P.find((p) => p && Array.isArray(p.models) && p.models.some((m) => m && (m.id === id || m.model_id === id))) || {}).id) || '';
      if (!b) return '';
      const v = String(R.verName(b, id) || ''); return v && v !== id ? v : '';
    } catch (e) { return ''; }
  }
  const models = (s) => { const M = models0(s); return { cur: M.cur, list: (M.list || []).map((m) => { const v = m && m.id ? verOf(s, m.id) : ''; return v ? Object.assign({}, m, { label: v }) : m; }) }; };
  // 對話裡的那一行淡字(這一頁記著，ws.js seatWin 叫 rows 接進去)
  const ROWS = new Map(); let rn = 0;
  function say(s, text, kind) {
    const L = ROWS.get(s) || []; L.push({ t: new Date().toISOString(), text, kind: kind || '', i: ++rn }); if (L.length > 50) L.shift(); ROWS.set(s, L);
    if (typeof window.__wsRender === 'function') window.__wsRender();
  }
  const rows = (s) => (ROWS.get(s) || []).map((x) => ({ t: x.t, h: `<div class="ev cmdline${x.kind ? ' ' + x.kind : ''}" role="status" data-k="cmd:${x.i}">── ${esc(x.text)} ──</div>` }));
  // 選單
  let pop = null, P = null; // P = {seat, items, sel, note}
  const inp = () => document.getElementById('inp');
  function place() {
    const i = inp(); if (!pop || !i) return;
    const r = i.getBoundingClientRect();
    pop.style.left = Math.max(8, r.left) + 'px'; pop.style.width = Math.min(560, Math.max(320, r.width * 0.6)) + 'px'; pop.style.bottom = Math.max(8, window.innerHeight - r.top + 8) + 'px';
  }
  function draw() {
    if (!P) return;
    const cur = models(P.seat).cur;
    const row = (m, k) => `<div class="cmdr${k === P.sel ? ' on' : ''}" role="option" aria-selected="${k === P.sel}" data-cmdpick="${k}"><b data-no-t>${esc(m.label || m.id)}</b><i data-no-t>${esc(m.id)}</i>${m.id === cur ? '<span class="cmdcur">● 現在用的</span>' : ''}${m.unavailable ? '<span class="cmdoff">這個帳號不能用</span>' : ''}</div>`;
    const html = `<div class="cmdh"><b>換模型</b><small>↑↓ 選 · Enter 確定 · Esc 關</small></div>${P.note ? `<div class="cmdnote">${esc(P.note)}</div>` : ''}${P.items.map(row).join('')}`;
    if (!pop) { pop = document.createElement('div'); pop.className = 'cmdpop'; pop.setAttribute('role', 'listbox'); pop.setAttribute('aria-label', '換模型'); document.body.append(pop); }
    pop.innerHTML = html; place();
  }
  function open(s, items, note) { P = { seat: s, items, sel: Math.max(0, items.findIndex((m) => m.id !== models(s).cur)), note: note || '' }; if (P.sel < 0) P.sel = 0; draw(); }
  function shut() { if (pop) { pop.remove(); pop = null; } P = null; }
  function sendBtn() { const i = inp(), w = i && i.closest && i.closest('.send'); return w ? w.querySelector('[data-send]') : null; }
  function choose(k) {
    if (!P) return; const m = P.items[k], s = P.seat, i = inp(); if (!m || !i) return;
    shut();
    if (m.id === models(s).cur) { say(s, '已經是 ' + (m.label || m.id)); i.value = ''; i.dispatchEvent(new Event('input', { bubbles: true })); return; }
    i.value = '/model ' + m.id; i.dispatchEvent(new Event('input', { bubbles: true }));
    say(s, '/model ' + (m.label || m.id) + ' 已送出'); // afb95 N1:送出前不說「已換成」,CLI 的回覆接著畫(R40 實話)
    const b = sendBtn(); if (b && !b.disabled) b.click();
  }
  // Enter:先看是不是指令(capture,在 ws.js 送出之前)
  document.addEventListener('keydown', (e) => {
    const t = e.target; if (!t || t.id !== 'inp' || e.isComposing) return;
    if (P) {
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); e.stopImmediatePropagation(); P.sel = (P.sel + (e.key === 'ArrowDown' ? 1 : -1) + P.items.length) % Math.max(1, P.items.length); draw(); return; }
      if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); e.stopImmediatePropagation(); choose(P.sel); return; }
      if (e.key === 'Escape') { e.preventDefault(); e.stopImmediatePropagation(); shut(); return; }
    }
    if (e.key !== 'Enter' || e.shiftKey) return;
    const s = seat(), c = parse(t.value); if (!s || !c) return;
    if (Object.prototype.hasOwnProperty.call(NOT_HERE, c.name)) {
      e.preventDefault(); e.stopImmediatePropagation();
      say(s, '/' + c.name + ' 這裡不能用' + (NOT_HERE[c.name] ? ';' + NOT_HERE[c.name] : ';這版 AIB 還不能做'), 'warn');
      return;
    }
    if (c.name === 'model') {
      const M = models(s), L = M.list || [];
      if (!L.length) { say(s, '/model 已送出'); return; } // 這一家沒有清單:照原字送(CLI 自己回)
      if (!c.arg) { e.preventDefault(); e.stopImmediatePropagation(); t.value = '/model '; t.dispatchEvent(new Event('input', { bubbles: true })); open(s, L); return; }
      const H = match(c.arg, L);
      if (H.length === 1) {
        const m = H[0];
        if (m.id === M.cur) { e.preventDefault(); e.stopImmediatePropagation(); say(s, '已經是 ' + (m.label || m.id)); return; }
        t.value = '/model ' + m.id; say(s, '/model ' + (m.label || m.id) + ' 已送出'); return; // 讓 ws.js 接著送 CLI 認得的 id
      }
      e.preventDefault(); e.stopImmediatePropagation();
      if (H.length > 1) open(s, H); else open(s, L, '對不到「' + c.arg + '」。這一席可選:');
      return;
    }
    say(s, '/' + c.name + ' 已送出');
  }, true);
  document.addEventListener('input', (e) => {
    const t = e.target; if (!t || t.id !== 'inp') return;
    const s = seat(), c = parse(t.value);
    if (P) { if (!c || c.name !== 'model') { shut(); return; } const L = models(P.seat).list || []; P.items = c.arg ? match(c.arg, L) : L; P.note = P.items.length ? '' : '對不到「' + c.arg + '」。這一席可選:'; if (!P.items.length) P.items = L; P.sel = Math.min(P.sel, P.items.length - 1); draw(); return; }
    if (s && /^\s*\/model\s+$/i.test(t.value) && (models(s).list || []).length) open(s, models(s).list);
  }, true);
  document.addEventListener('click', (e) => {
    const t = e.target && e.target.closest ? e.target : null; if (!t || !P) return;
    const r = t.closest('[data-cmdpick]'); if (r) { e.preventDefault(); choose(Number(r.dataset.cmdpick)); return; }
    if (!t.closest('.cmdpop') && t.id !== 'inp') shut();
  }, true);
  window.addEventListener('resize', place);
  window.__r40Cmd = { rows, open, shut, _st: () => P, _say: say };
})();
