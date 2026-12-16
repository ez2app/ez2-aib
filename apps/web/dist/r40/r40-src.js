// r40 頭像左下「算力來源」小標(b58db 12-15;Andy 定，9ad07 SPEC-host-plugin-seat-source A)
// 右下 = AI 品牌(照舊);左下 = 這一席現在花哪一組帳號:API Key 畫鑰匙、訂閱(OAuth)畫循環箭頭，跟右下同大小。
//   顏色照實際：正常 / 快用完 / 到上限(aibd accounts[].level ok | near | full;訂閱的 5 小時 / 每週 ≥ 80% 這裡另算)；指定的那組到上限、暫用下一組 = 警告色。
//   滑過:哪一組、本月已用 / 上限(或 5 小時 / 每週 %)、指定或照順序。點小標 → 選這一席的來源:預設(照 AI 登入順序)或指定某一組。
//   點兩下頭像照舊「打開本席」:小標的點擊在捕獲階段就吃掉，不傳給頭像。
// 資料:acct_list 的 seat_running {席: 帳號 id | <家>:first}(實際在跑)、providers[].accounts;沒有 seat_running 這一席 = 小標不畫。
// 指定(18992 7c5dae45fc):acct_list.seat_pinned[席] = {id, label, state: on_pin | pin_full | pin_next_start | pin_gone};不在裡面 = 預設(照 AI 登入順序)。
//   換 = act seat_acct_pin {seat_id, id | null},一律要本人驗證(r40owner.act 叫驗證窗、帶 ticket 重送);回 {done, next_start} 或 {nothing}(就是現在這組)。
//   該席下次重開生效，對話照樣帶過去。舊 aibd 沒有 seat_pinned ⇒ 小標照畫實際來源，選窗寫「這個功能還沒接上」(seat_acct_order 已收掉，不接)。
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

  // 指定的讀寫(18992 7c5dae45fc seat_pinned / seat_acct_pin)
  const PIN = {
    can: (d) => !!d && !!d.seat_pinned && typeof d.seat_pinned === 'object' && !Array.isArray(d.seat_pinned),
    get(d, key) { const v = PIN.can(d) ? d.seat_pinned[key] : null; return v && typeof v === 'object' && typeof v.id === 'string' && v.id ? v : null; },
    act: (key, id) => ['seat_acct_pin', { seat_id: key, id: id || null }],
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
  // aibd 給 level(ok / near / full)就只照它，不自己算(9ad07 12-15);舊 aibd 沒有 level 才照自己算(Key 本月花費 / 上限、訂閱 5 小時 / 每週 % ≥ 80)
  const atLimit = (a) => a.level ? a.level === 'full' || Number(a.disabled_at) > 0 : a.state === 'limit' || Number(a.limited_until) > nowS() || !!a.cap_reached || Number(a.disabled_at) > 0;
  const nearLimit = (a) => { if (a.level) return a.level === 'near'; const p = isKey(a) ? capPct(a) : pctMax(a); return p != null && p >= 80; };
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
    const pv = String(v).split(':')[0], P = PIN.get(D, key), pa = P ? acctOf(P.id) : null, pn = P ? P.label || (pa ? nameOf(pa, pv) : P.id) : '';
    // 指定的樣子照 aibd 的 state:pin_full = 那組到上限、照順序暫用(警告色);pin_gone = 那組刪掉了(警告色);pin_next_start = 下次重開換過去
    const away = !!P && (P.state === 'pin_full' || P.state === 'pin_gone');
    const st = atLimit(a) ? 'lim' : away || nearLimit(a) ? 'warn' : 'ok';
    const L = [`算力來源:${nameOf(a, pv)}(${howOf(a)})`, atLimit(a) ? limitLine(a) : useLine(a)];
    if (P && P.state === 'pin_full') L.push(`指定的那組到上限，暫用下一組(指定的是「${pn}」${pa ? ',' + limitLine(pa) : ''})`);
    else if (P && P.state === 'pin_gone') L.push(`指定的那組已移除，照順序(原本指定「${pn}」;點小標重新選)`);
    else if (P && P.state === 'pin_next_start') L.push(`已指定「${pn}」:下次重開這一席才換`);
    else L.push(P ? '這一席指定用這一組' : '照 AI 登入的順序');
    L.push('點這個小標換來源');
    return { key, pv, a, st, kind: isKey(a) ? 'key' : 'sub', tip: L.join('\n') };
  }
  const ICON = {
    key: '<svg viewBox="0 0 16 16" aria-hidden="true"><circle cx="5.2" cy="8" r="2.9"/><path d="M8.1 8H14M12 8v2.6M14 8v1.8"/></svg>',
    sub: '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3.2 7.2A4.9 4.9 0 0 1 12 5l1 1.2M13 3v3.2H9.8M12.8 8.8A4.9 4.9 0 0 1 4 11l-1-1.2M3 13V9.8h3.2"/></svg>',
  };
  const cls = (x) => 'r40src k-' + x.kind + ' st-' + x.st;
  // shell.js sav() / chat-group40 av() 呼叫;還沒讀到資料先放一個藏起來的位子，讀到再填
  // 右上角的外掛角標(widgets/r40-badge.js,插槽 seat-badge)跟著同一條路畫
  const bdg = (id) => (window.r40badge ? window.r40badge.html(id) : '');
  function tag(id) {
    if (!D) load();
    const x = D ? info(id) : null;
    if (!x) return `<span class="r40src" data-r40src="${esc(id)}" hidden></span>` + bdg(id);
    return `<span class="${cls(x)}" data-r40src="${esc(id)}" title="${esc(x.tip)}">${ICON[x.kind]}</span>` + bdg(id);
  }
  // 設定窗裡「算力來源」那一格(shell.js panel() 的設定區;外觀跟模型 / 第二大腦 / 角色那幾格一樣):
  //   點它開同一個選來源的窗 ⇒ 同一支 act、同一個指紋規則(r40owner.act);關掉回到設定窗。讀不到這一席的帳號 ⇒ 「—」、不能點
  let ROWBACK = null;
  function row(id, back) {
    if (!D) load();
    ROWBACK = typeof back === 'function' ? back : null;
    const x = D ? info(id) : null;
    if (!x) return `<button class="fd r40srcrow" type="button" disabled data-r40srcrow="${esc(id)}"><em>算力來源</em><b>—</b></button>`;
    const P = PIN.get(D, x.key), sm = x.st === 'lim' ? '到上限' : P && (P.state === 'pin_full' || P.state === 'pin_gone') ? '暫用下一組' : P ? '指定' : '照順序';
    return `<button class="fd r40srcrow st-${x.st}" type="button" data-r40srcrow="${esc(id)}" aria-haspopup="dialog" title="${esc(x.tip.replace('點這個小標換來源', '點這裡換來源'))}"><em>算力來源</em><b>${esc(nameOf(x.a, x.pv))} · ${esc(howOf(x.a))} <small>${esc(sm)}</small></b></button>`;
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
    const L = accts(x.pv), cp = PIN.get(D, x.key), cur = cp ? cp.id : '', can = PIN.can(D);
    const opt = (v, main, sub, st) => `<button type="button" class="r40srco${M.pick === v ? ' on' : ''}" role="radio" aria-checked="${M.pick === v}" data-r40srcv="${esc(v)}"${M.busy ? ' disabled' : ''}><b>${esc(main)}</b>${sub ? `<small class="${st || ''}">${esc(sub)}</small>` : ''}${cur === v ? '<em>現在</em>' : ''}</button>`;
    const rows = [opt('', '預設(照 AI 登入順序)', '排前面的到上限才換下一組')]
      .concat(L.map((a) => { const s = atLimit(a) ? 'lim' : nearLimit(a) ? 'warn' : ''; return opt(a.id, nameOf(a, x.pv) + ' · ' + howOf(a), atLimit(a) ? limitLine(a) : useLine(a), s); }));
    const changed = M.pick !== cur;
    box.innerHTML = `<div class="ov"><div class="sys r40srcm" role="dialog" aria-modal="true" aria-labelledby="r40srct"><h2 id="r40srct">${esc(seatName(M.id))} 用哪一組算力</h2>`
      + `<p class="sm">現在在用:${esc(nameOf(x.a, x.pv))}(${esc(howOf(x.a))})</p>`
      + `<div class="r40srcl" role="radiogroup" aria-label="算力來源">${rows.join('')}</div>`
      + `<p class="sm dim">指定的那組最優先;它到上限就照順序暫用下一組，小標變警告色，恢復後這一席下次重開回到它。換來源 = 改花哪一組的錢，要本人驗證;該席下次重開生效，對話照樣帶過去。</p>`
      + (can ? '' : `<p class="sm">${window.r40data && window.r40data.todo ? window.r40data.todo('seat.src') : ''} 指定來源:這個功能還沒接上</p>`)
      + (M.msg ? `<p class="sm ${M.msg.bad ? 'bad' : ''}" role="status">${esc(M.msg.text)}</p>` : '')
      + `<div class="acts"><button class="s" type="button" data-r40srcx="no">${M.msg && !M.msg.bad ? '關閉' : '取消'}</button><button class="s g" type="button" data-r40srcx="yes"${!can || !changed || M.busy ? ' disabled' : ''}>${M.busy ? '送出中…' : '換成這一組'}</button></div></div></div>`;
    const f = box.querySelector('.r40srco.on') || box.querySelector('[data-r40srcx="no"]'); if (f) f.focus();
  }
  // 從設定窗(連點兩下頭像)打開的:關掉選來源的窗就回到那個設定窗(9ad07 r41 空檔第 2 項)
  let BACK = null;
  function close() { const box = $o(); if (box && box.querySelector('.r40srcm')) box.innerHTML = ''; M = null; const b = BACK; BACK = null; if (typeof b === 'function') b(); }
  async function open(id, back) {
    if (!D) await load(true);
    const x = info(id); if (!x) return;
    BACK = typeof back === 'function' ? back : null;
    M = { id, key: x.key, pv: x.pv, pick: (PIN.get(D, x.key) || { id: '' }).id, busy: false, msg: null };
    drawMenu();
    load(true).then(() => { if (M && !M.busy) drawMenu(); }); // 打開時再讀一次，顯示最新的用量
  }
  async function save() {
    if (!M || M.busy || !window.r40owner || !PIN.can(D)) return;
    const m = M, L = accts(m.pv), a = L.find((y) => y.id === m.pick), what = a ? nameOf(a, m.pv) : '預設(照 AI 登入順序)';
    const [type, body] = PIN.act(m.key, m.pick);
    m.busy = true; m.msg = null; drawMenu();
    try {
      const r = await window.r40owner.act(type, body, '把 ' + seatName(m.id) + ' 的算力來源換成「' + what + '」');
      m.msg = { text: r && r.nothing ? '指定的就是現在這一組，沒有改。' : '換好了:這一席下次重開時用「' + what + '」,對話照樣帶過去。' };
    } catch (e) {
      m.msg = { bad: true, text: '沒有換:' + (window.r40owner.said(e) || (e && e.body && e.body.message) || (e && e.code) || '連不上') };
    }
    m.busy = false;
    await load(true);
    if (M === m) { if (!m.msg.bad) m.pick = (PIN.get(D, m.key) || { id: '' }).id; drawMenu(); }
  }
  // 小標的點擊在捕獲階段吃掉，頭像的單擊 / 雙擊照舊
  function onClick(e) {
    const rw = e.type === 'click' && e.target && e.target.closest && e.target.closest('[data-r40srcrow]');
    if (rw && !rw.disabled) { e.preventDefault(); e.stopImmediatePropagation(); open(rw.dataset.r40srcrow, ROWBACK); return; }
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
  window.r40src = { tag, row, paint, open, load, onClick, _info: info, _pin: PIN, _set: (d) => { D = d; at = Date.now(); } };
})();
