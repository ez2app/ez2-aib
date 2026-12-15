// r40 頭像左下「算力來源」小標(b58db 12-15;Andy 定，9ad07 SPEC-host-plugin-seat-source A)
// 右下 = AI 品牌(照舊);左下 = 這一席現在花哪一組帳號:API Key 畫鑰匙、訂閱(OAuth)畫循環箭頭，跟右下同大小。
//   顏色照實際：正常 / 快用完(Key 本月已用 ≥ 上限 80%;訂閱 5 小時或每週 ≥ 80%)/ 到上限;指定的那組到上限、暫用下一組 = 警告色。
//   滑過:哪一組、本月已用 / 上限(或 5 小時 / 每週 %)、指定或照順序。點小標 → 選這一席的來源:預設(照 AI 登入順序)或指定某一組。
//   點兩下頭像照舊「打開本席」:小標的點擊在捕獲階段就吃掉，不傳給頭像。
// 資料:acct_list 的 seat_running {席: 帳號 id | <家>:first}(實際在跑)、providers[].accounts;沒有 seat_running 這一席 = 小標不畫。
// 指定:18992 的欄位還在設計，先接現有的 seat_orders[席].custom[0] / act seat_acct_order {seat_id, ids}(指定那組排第一，其餘照預設接後面;
//   ids:null = 回預設)。欄位定了只改 PIN 這一處。換來源 = 花誰的錢 → 走 r40owner.act(要本人驗證就叫驗證窗)。
// 畫法:shell.js 的 sav() 與對話框 chat-group40 的 av() 叫 tag(席)(r40-split S31 / r40-chat C29);資料一變只換已畫好的小標屬性，不叫整塊重畫。
(function () {
  'use strict';
  const tok = () => { try { return sessionStorage.getItem('aib.page_credential') || ''; } catch (e) { return ''; } };
  const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
  const post = (b) => fetch('/api/v1/act', { method: 'POST', headers: tabH({ Authorization: 'Bearer ' + tok(), 'Content-Type': 'application/json' }), body: JSON.stringify(b), cache: 'no-store', credentials: 'omit' })
    .then((r) => (r.ok ? r.json() : Promise.reject(new Error('HTTP ' + r.status))));
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const NAME = { claude: 'Claude', codex: 'Codex', agy: 'Antigravity', grok: 'Grok', copilot: 'Copilot', gemini: 'Gemini' };
  const nowS = () => Math.floor(Date.now() / 1000);
  const p2 = (n) => String(n).padStart(2, '0');
  const when = (u) => { const d = new Date(u * 1000), t = new Date(); return (d.toDateString() === t.toDateString() ? '' : (d.getMonth() + 1) + '/' + d.getDate() + ' ') + p2(d.getHours()) + ':' + p2(d.getMinutes()); };
  const usd = (v) => '$' + (Math.round(Number(v) * 100) / 100).toFixed(2);

  // 指定的讀寫(18992 設計定了只改這裡)
  const PIN = {
    can: (d) => !!d && (Object.prototype.hasOwnProperty.call(d, 'seat_pinned') || Object.prototype.hasOwnProperty.call(d, 'seat_orders')),
    get(d, key) {
      if (d.seat_pinned && typeof d.seat_pinned === 'object') { const v = d.seat_pinned[key]; return typeof v === 'string' && v ? v : ''; }
      const o = d.seat_orders && d.seat_orders[key];
      return o && Array.isArray(o.custom) && typeof o.custom[0] === 'string' ? o.custom[0] : '';
    },
    act: (key, id) => ['seat_acct_order', { seat_id: key, ids: id ? [id] : null }],
  };

  let D = null, at = 0, loading = null;
  const load = (force) => {
    if (!force && D && Date.now() - at < 60000) return Promise.resolve(D);
    if (loading) return loading;
    loading = post({ type: 'acct_list' }).then((r) => { D = r && typeof r === 'object' ? r : null; at = Date.now(); return D; }, () => D).finally(() => { loading = null; paint(); });
    return loading;
  };
  const SR = () => (D && D.seat_running && typeof D.seat_running === 'object' && !Array.isArray(D.seat_running) ? D.seat_running : null);
  // 頁面上的席碼(fa75f / fa75f… / seat_fa75f…)對到 seat_running 的鍵
  function seatKey(id) {
    const m = SR(); if (!m || !id) return '';
    const s = String(id).replace(/^seat_/, '');
    if (s.length < 5) return '';
    return Object.keys(m).find((k) => k === id || k.replace(/^seat_/, '') === s) || Object.keys(m).find((k) => k.replace(/^seat_/, '').startsWith(s)) || '';
  }
  const accts = (pv) => { const P = D && Array.isArray(D.providers) ? D.providers.find((p) => p && p.provider === pv) : null; return P && Array.isArray(P.accounts) ? P.accounts.filter((a) => a && typeof a.id === 'string') : []; };
  const acctOf = (v) => { if (typeof v !== 'string' || !v) return null; const pv = v.split(':')[0]; return accts(pv).find((a) => a.id === v || (a.first && v === pv + ':first')) || null; };
  const isKey = (a) => a.method === 'api_key';
  const nameOf = (a, pv) => a.label || (a.first ? (NAME[pv] || pv) + ' 原本的登入' : a.id);
  const howOf = (a) => (isKey(a) ? 'API Key' + (a.key_last4 ? ' …' + String(a.key_last4).slice(-4) : '') : '訂閱');
  const pctMax = (a) => { const L = (Array.isArray(a.usage) ? a.usage : []).filter((x) => x && typeof x.used_pct === 'number' && !x.stale); return L.length ? Math.max(...L.map((x) => x.used_pct)) : null; };
  const capPct = (a) => (Number(a.cap_usd) > 0 && Number.isFinite(Number(a.spent_usd)) ? Number(a.spent_usd) / Number(a.cap_usd) * 100 : null);
  const atLimit = (a) => a.state === 'limit' || Number(a.limited_until) > nowS() || !!a.cap_reached || Number(a.disabled_at) > 0;
  const nearLimit = (a) => { const p = isKey(a) ? capPct(a) : pctMax(a); return p != null && p >= 80; };
  function useLine(a) {
    if (Number(a.disabled_at) > 0) return '已停用';
    if (isKey(a)) return Number(a.cap_usd) > 0 ? `本月已用 ${usd(a.spent_usd || 0)} / 上限 ${usd(a.cap_usd)}` : Number.isFinite(Number(a.spent_usd)) ? `本月已用 ${usd(a.spent_usd)} · 沒設上限` : '本月用量 —';
    const L = Array.isArray(a.usage) ? a.usage : [], f = (n) => L.find((x) => x && (x.name === n) && typeof x.used_pct === 'number');
    const h = f('five_hour'), w = f('seven_day');
    return h || w ? [h ? `5 小時已用 ${Math.round(h.used_pct)}%` : '', w ? `每週已用 ${Math.round(w.used_pct)}%` : ''].filter(Boolean).join(' · ') : '用量 —';
  }
  const limitLine = (a) => (Number(a.limited_until) > nowS() ? `到上限 · ${when(Number(a.limited_until))} 恢復` : Number(a.disabled_at) > 0 ? '已停用' : '到上限');

  // 一席的樣子:null = 不畫
  function info(id) {
    const key = seatKey(id); if (!key) return null;
    const v = SR()[key], a = acctOf(v); if (!a) return null;
    const pv = String(v).split(':')[0], pinId = PIN.get(D, key), pin = pinId ? acctOf(pinId) : null;
    // 指定的那組跟在跑的不同:它到上限 = 暫用(警告色);它能用 = 剛換、等這一席下次重開
    const away = !!(pin && pin.id !== a.id && atLimit(pin)), wait = !!(pin && pin.id !== a.id && !away);
    const st = atLimit(a) ? 'lim' : away || nearLimit(a) ? 'warn' : 'ok';
    const L = [`算力來源:${nameOf(a, pv)}(${howOf(a)})`, atLimit(a) ? limitLine(a) : useLine(a)];
    if (away) L.push(`指定的「${nameOf(pin, pv)}」${limitLine(pin)},照順序暫用這一組;它恢復後，這一席下次重開回到它`);
    else if (wait) L.push(`已指定「${nameOf(pin, pv)}」,這一席下次重開時換過去`);
    else L.push(pin ? '這一席指定用這一組' : '照 AI 登入的順序');
    L.push('點這個小標換來源');
    return { key, pv, a, st, kind: isKey(a) ? 'key' : 'sub', tip: L.join('\n') };
  }
  const ICON = {
    key: '<svg viewBox="0 0 16 16" aria-hidden="true"><circle cx="5.2" cy="8" r="2.9"/><path d="M8.1 8H14M12 8v2.6M14 8v1.8"/></svg>',
    sub: '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3.2 7.2A4.9 4.9 0 0 1 12 5l1 1.2M13 3v3.2H9.8M12.8 8.8A4.9 4.9 0 0 1 4 11l-1-1.2M3 13V9.8h3.2"/></svg>',
  };
  const cls = (x) => 'r40src k-' + x.kind + ' st-' + x.st;
  // shell.js sav() / chat-group40 av() 呼叫;還沒讀到資料先放一個藏起來的位子，讀到再填
  function tag(id) {
    if (!D) load();
    const x = D ? info(id) : null;
    if (!x) return `<span class="r40src" data-r40src="${esc(id)}" hidden></span>`;
    return `<span class="${cls(x)}" data-r40src="${esc(id)}" title="${esc(x.tip)}">${ICON[x.kind]}</span>`;
  }
  // 只換變了的屬性(效能守則 5):外框與對話框兩份文件
  function paintIn(doc) {
    if (!doc) return;
    for (const e of doc.querySelectorAll('[data-r40src]')) {
      const x = D ? info(e.dataset.r40src) : null;
      if (!x) { if (!e.hidden) e.hidden = true; continue; }
      const c = cls(x);
      if (e.className !== c) { e.className = c; e.innerHTML = ICON[x.kind]; }
      if (e.hidden) e.hidden = false;
      if (e.title !== x.tip) e.title = x.tip;
    }
  }
  const chatDoc = () => { try { const f = document.querySelector('#chat iframe'); return f && f.contentDocument; } catch (e) { return null; } };
  function paint() { paintIn(document); paintIn(chatDoc()); }

  // ── 選來源的窗(外框 #over,r40b sys() 那種確認窗)
  let M = null; // {id, key, pv, pick, busy, msg}
  const $o = () => document.getElementById('over');
  const seatName = (id) => { try { const s = String(id).replace(/^seat_/, ''), o = S.open.find((x) => String(x.code).replace(/^seat_/, '').startsWith(s) || s.startsWith(String(x.code).replace(/^seat_/, ''))); return o ? o.n : s.slice(0, 5); } catch (e) { return String(id).replace(/^seat_/, '').slice(0, 5); } }; // eslint-disable-line no-undef
  function drawMenu() {
    const box = $o(); if (!box || !M) return;
    const x = info(M.id); if (!x) { close(); return; }
    const L = accts(x.pv), cur = PIN.get(D, x.key), can = PIN.can(D);
    const opt = (v, main, sub, st) => `<button type="button" class="r40srco${M.pick === v ? ' on' : ''}" role="radio" aria-checked="${M.pick === v}" data-r40srcv="${esc(v)}"${M.busy ? ' disabled' : ''}><b>${esc(main)}</b>${sub ? `<small class="${st || ''}">${esc(sub)}</small>` : ''}${cur === v ? '<em>現在</em>' : ''}</button>`;
    const rows = [opt('', '預設(照 AI 登入順序)', '排前面的到上限才換下一組')]
      .concat(L.map((a) => { const s = atLimit(a) ? 'lim' : nearLimit(a) ? 'warn' : ''; return opt(a.id, nameOf(a, x.pv) + ' · ' + howOf(a), atLimit(a) ? limitLine(a) : useLine(a), s); }));
    const changed = M.pick !== cur;
    box.innerHTML = `<div class="ov"><div class="sys r40srcm" role="dialog" aria-modal="true" aria-labelledby="r40srct"><h2 id="r40srct">${esc(seatName(M.id))} 用哪一組算力</h2>`
      + `<p class="sm">現在在用:${esc(nameOf(x.a, x.pv))}(${esc(howOf(x.a))})</p>`
      + `<div class="r40srcl" role="radiogroup" aria-label="算力來源">${rows.join('')}</div>`
      + `<p class="sm dim">指定的那組最優先;它到上限就照順序暫用下一組，小標變警告色，恢復後這一席下次重開回到它。換來源 = 改花哪一組的錢，要本人驗證;這一席下次重開時生效，對話照樣帶過去。</p>`
      + (can ? '' : `<p class="sm">${window.r40data && window.r40data.todo ? window.r40data.todo('seat.src') : ''} 指定來源:這個功能還沒接上</p>`)
      + (M.msg ? `<p class="sm ${M.msg.bad ? 'bad' : ''}" role="status">${esc(M.msg.text)}</p>` : '')
      + `<div class="acts"><button class="s" type="button" data-r40srcx="no">${M.msg && !M.msg.bad ? '關閉' : '取消'}</button><button class="s g" type="button" data-r40srcx="yes"${!can || !changed || M.busy ? ' disabled' : ''}>${M.busy ? '送出中…' : '換成這一組'}</button></div></div></div>`;
    const f = box.querySelector('.r40srco.on') || box.querySelector('[data-r40srcx="no"]'); if (f) f.focus();
  }
  function close() { const box = $o(); if (box && box.querySelector('.r40srcm')) box.innerHTML = ''; M = null; }
  async function open(id) {
    if (!D) await load(true);
    const x = info(id); if (!x) return;
    M = { id, key: x.key, pv: x.pv, pick: PIN.get(D, x.key), busy: false, msg: null };
    drawMenu();
    load(true).then(() => { if (M && !M.busy) drawMenu(); }); // 打開時再讀一次，顯示最新的用量
  }
  async function save() {
    if (!M || M.busy || !window.r40owner || !PIN.can(D)) return;
    const m = M, L = accts(m.pv), a = L.find((y) => y.id === m.pick), what = a ? nameOf(a, m.pv) : '預設(照 AI 登入順序)';
    const [type, body] = PIN.act(m.key, m.pick);
    m.busy = true; m.msg = null; drawMenu();
    try {
      await window.r40owner.act(type, body, '把 ' + seatName(m.id) + ' 的算力來源換成「' + what + '」');
      m.msg = { text: '換好了:這一席下次重開時用「' + what + '」。' };
    } catch (e) {
      m.msg = { bad: true, text: '沒有換:' + (window.r40owner.said(e) || (e && e.body && e.body.message) || (e && e.code) || '連不上') };
    }
    m.busy = false;
    await load(true);
    if (M === m) { if (!m.msg.bad) m.pick = PIN.get(D, m.key); drawMenu(); }
  }
  // 小標的點擊在捕獲階段吃掉，頭像的單擊 / 雙擊照舊
  function onClick(e) {
    const t = e.target && e.target.closest && e.target.closest('[data-r40src]');
    if (!t || t.hidden) return;
    e.preventDefault(); e.stopImmediatePropagation();
    if (e.type === 'click') open(t.dataset.r40src);
  }
  for (const k of ['click', 'dblclick', 'pointerdown', 'mousedown']) window.addEventListener(k, onClick, true);
  document.addEventListener('click', (e) => {
    if (!M) return;
    const o = e.target.closest && e.target.closest('[data-r40srcv]');
    if (o) { e.preventDefault(); e.stopImmediatePropagation(); if (!M.busy) { M.pick = o.dataset.r40srcv; M.msg = null; drawMenu(); } return; }
    const b = e.target.closest && e.target.closest('[data-r40srcx]');
    if (b) { e.preventDefault(); e.stopImmediatePropagation(); if (b.dataset.r40srcx === 'yes') save(); else if (!M.busy) close(); }
  }, true);
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && M && !M.busy) { e.preventDefault(); e.stopImmediatePropagation(); close(); } }, true);
  // 60 秒讀一次;看不到這一頁就不讀
  setInterval(() => { const c = chatDoc(); if (!document.hidden && (document.querySelector('[data-r40src]') || (c && c.querySelector('[data-r40src]')))) load(); }, 60000);
  document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });
  window.r40src = { tag, paint, open, load, onClick, _info: info, _pin: PIN, _set: (d) => { D = d; at = Date.now(); } };
})();
