// r40 帳號列的共用件(Andy 12-22「都能用拖曳調整」「都要帶上格子顯示的 AI 用量上限」「品牌都用 LOGO 取代字樣」):
//   左下「AI 登入」(r40-acct.js)與「用哪一組算力」的窗(r40-src.js)用同一份,兩處長一樣。
//   cells(帳號) = 用量格子:訂閱 5 小時、每週各一條 10 格(aibd accounts[].usage);Key = 本月花費 / 上限。到上限 = 滿格紅色,寫幾點恢復;
//     沒量過 = 空格寫「沒量過」,不猜;過了 30 分(aibd 的 stale)或那一段已經重置 = 灰色,寫什麼時候量的。顏色門檻同 ws.js 的 acuBand(60 金、85 紅)。
//   logo(家) = 各家官方檔(brands.css,docs/design/BRAND-LOGOS-login-card.md 記的那幾個,一個位元都不改);名字留在滑過與讀屏;沒有檔的家寫字。
//   drag() = 按住一列上下拖(滑鼠整列、觸控用把手 ⠿);鍵盤在把手上按上 / 下鍵。用指標事件,不用瀏覽器的拖放:重畫清單、滑過 iframe 都不會斷。
(function () {
  'use strict';
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  // 每句:繁中、英、日、韓(R22;語言看 <html lang>)
  const W = {
    h5: ['5 小時已用', '5 hours used', '5 時間の使用', '5시간 사용'], d7: ['每週已用', 'Week used', '週の使用', '주간 사용'], cap: ['本月花費', 'Spent this month', '今月の費用', '이번 달 지출'],
    no5: ['這個方案沒有 5 小時的上限', 'This plan has no 5-hour limit', 'このプランに 5 時間の上限はありません', '이 요금제에는 5시간 한도가 없습니다'],
    none: ['沒量過', 'Not measured yet', '未計測', '측정 전'], noRead: ['這一家不給用量', 'This provider gives no usage reading', 'この会社は使用量を公開していません', '이 회사는 사용량을 알려 주지 않습니다'],
    noCount: ['算不出花費', 'Its cost cannot be counted', '費用を計算できません', '지출을 계산할 수 없음'],
    full: ['到上限', 'At its limit', '上限に到達', '한도 도달'], back: ['{t} 恢復', 'back at {t}', '{t} に回復', '{t}에 복구'], reset: ['{t} 重置', 'resets {t}', '{t} にリセット', '{t}에 초기화'], old: ['{t} 量的', 'measured {t}', '{t} に計測', '{t} 측정'],
    grip: ['拖曳調整順序;鍵盤用上 / 下鍵', 'Drag to reorder; or press the Up / Down keys', 'ドラッグで並べ替え。キーボードは上 / 下キー', '끌어서 순서 변경, 키보드는 위 / 아래 키'],
  };
  const li = () => { const l = String((document.documentElement && document.documentElement.lang) || '').toLowerCase(); return l.startsWith('en') ? 1 : l.startsWith('ja') ? 2 : l.startsWith('ko') ? 3 : 0; };
  const w = (k, v) => { const s = W[k][li()]; return v ? s.replace(/\{(\w)\}/g, (m, x) => (x in v ? String(v[x]) : m)) : s; };

  const NAME = { claude: 'Claude', codex: 'Codex', agy: 'Antigravity', grok: 'Grok', copilot: 'Copilot', gemini: 'Gemini' };
  const FILES = ['claude', 'codex', 'agy', 'grok', 'copilot']; // brands.css 有檔的
  const NO_READ = ['copilot', 'grok']; // 席的串流不講額度(ws.js ACU_NO_QUOTA)
  // 只放 LOGO,名字在滑過 / 鍵盤停上去時立刻跳出來(Andy 12-22「logo hover 再跳品牌字」;瀏覽器自己的 title 太慢,不用)。inBtn = 在按鈕裡(按鈕自己會被停到,不再多一站)
  const logo = (pv, inBtn) => { const n = esc(NAME[pv] || pv); return FILES.includes(pv) ? `<span class="sbm r40lg k-${pv}" role="img" aria-label="${n}"${inBtn ? '' : ' tabindex="0"'}><i></i></span>` : `<span class="r40lgt">${n}</span>`; };

  const p2 = (n) => String(n).padStart(2, '0');
  const at = (sec, now) => { const d = new Date(sec * 1000), t = new Date(now * 1000); return (d.toDateString() === t.toDateString() ? '' : (d.getMonth() + 1) + '/' + d.getDate() + ' ') + p2(d.getHours()) + ':' + p2(d.getMinutes()); };
  const band = (p) => (p >= 85 ? 'full' : p >= 60 ? 'hi' : 'lo');
  // 一條:lab 標題、p 已用幾 %(null = 沒有數字)、num 右邊的字、sub 下面的小字、cls 顏色
  function bar(lab, p, num, sub, cls) {
    const n = p === null ? 0 : p >= 100 ? 10 : Math.min(9, Math.max(p > 0 ? 1 : 0, Math.round(p / 10)));
    const say = [lab, num, sub].filter(Boolean).join(' · ');
    return `<span class="r40q ${cls}" role="img" aria-label="${esc(say)}"><i>${esc(lab)}</i><span class="r40c">${Array.from({ length: 10 }, (_, k) => (k < n ? '<u class="on"></u>' : '<u></u>')).join('')}</span><b>${esc(num)}</b>${sub ? `<small>${esc(sub)}</small>` : ''}</span>`;
  }
  const MINS = { five_hour: 300, seven_day: 10080 }, SHORT = { five_hour: '5h', seven_day: '7d' };
  const winOf = (L, name) => L.find((x) => x && (x.name === name || x.window === SHORT[name] || Number(x.window_mins) === MINS[name]) && typeof x.used_pct === 'number') || null;
  /** 一個帳號的用量格子(HTML)。a = acct_list 的帳號,pv = 家 */
  function cells(pv, a, nowS) {
    const now = nowS || Math.floor(Date.now() / 1000), until = Number(a.limited_until) > now ? Number(a.limited_until) : 0, out = [];
    if (a.method === 'api_key') {
      const cap = Number(a.cap_usd) > 0 ? Number(a.cap_usd) : 0, spent = Number(a.spent_usd) > 0 ? Number(a.spent_usd) : 0;
      if (until) out.push(bar(w('full'), 100, '', w('back', { t: at(until, now) }), 'full'));
      if (cap && a.not_auto === 'key_spend_not_counted') out.push(bar(w('cap'), null, w('noCount'), '', 'none'));
      else if (cap) { const p = spent / cap * 100; out.push(bar(w('cap'), p, Math.round(p) + '%', '', band(p))); } // 金額列在旁邊的字裡;沒設上限 = 沒有條可以畫
      return wrap(out);
    }
    const L = Array.isArray(a.usage) ? a.usage : [], five = winOf(L, 'five_hour'), week = winOf(L, 'seven_day');
    let hit = false;
    const one = (lab, x) => {
      if (!x) return bar(lab, null, '—', '', 'none');
      const p = Math.max(0, Math.min(100, x.used_pct)), rs = Number(x.resets_at) || 0, seen = Date.parse(x.observed_at || '') / 1000 || Number(x.seen_at) || 0;
      if (x.stale === true || (rs && rs <= now)) return bar(lab, p, Math.round(p) + '%', seen ? w('old', { t: at(seen, now) }) : '', 'st');
      if (p >= 100) hit = true;
      return bar(lab, p, Math.round(p) + '%', rs ? w(p >= 100 ? 'back' : 'reset', { t: at(rs, now) }) : '', band(p));
    };
    if (five || week) {
      out.push(five || !(week && week.name === 'seven_day') ? one(w('h5'), five) : `<span class="r40q none"><i class="r40no">${esc(w('no5'))}</i></span>`);
      out.push(one(w('d7'), week));
    }
    if (until && !hit) out.unshift(bar(w('full'), 100, '', w('back', { t: at(until, now) }), 'full')); // 到上限,但格子裡看不出是哪一段:另外一條滿格
    if (!out.length) out.push(NO_READ.includes(pv) ? bar(w('d7'), null, '', w('noRead'), 'none') : bar(w('h5'), null, '', w('none'), 'none') + bar(w('d7'), null, '', w('none'), 'none'));
    return wrap(out);
  }
  /** 同一份用量,寫成一句(LOGO 小卡,r40-card.js);算法同 cells。沒量過 = '' */
  function say(pv, a, nowS) {
    const now = nowS || Math.floor(Date.now() / 1000), sep = [', ', ', ', '、', ', '], cm = (x) => (x ? (li() ? sep[li()] : '，') + x : ''), until = Number(a.limited_until) > now ? Number(a.limited_until) : 0;
    if (until) return w('full') + cm(w('back', { t: at(until, now) }));
    if (a.method === 'api_key') { const cap = Number(a.cap_usd) || 0, spent = Number(a.spent_usd) || 0; return cap <= 0 ? '' : a.not_auto === 'key_spend_not_counted' ? w('noCount') : w('cap') + ' ' + Math.round(spent / cap * 100) + '%'; }
    const L = Array.isArray(a.usage) ? a.usage : [], five = winOf(L, 'five_hour'), week = winOf(L, 'seven_day'), old = (y) => y.stale === true || (Number(y.resets_at) > 0 && Number(y.resets_at) <= now), x = five && !(week && !old(week) && week.used_pct >= 85 && week.used_pct >= five.used_pct) ? five : week; // 快用完的那一段先講
    if (!x) return NO_READ.includes(pv) ? w('noRead') : '';
    const rs = Number(x.resets_at) || 0, seen = Date.parse(x.observed_at || '') / 1000 || Number(x.seen_at) || 0, stale = old(x);
    return w(x === five ? 'h5' : 'd7') + ' ' + Math.round(Math.max(0, Math.min(100, x.used_pct))) + '%' + cm(stale ? (seen ? w('old', { t: at(seen, now) }) : '') : rs ? w(x.used_pct >= 100 ? 'back' : 'reset', { t: at(rs, now) }) : '');
  }
  const wrap = (L) => (L.length ? `<div class="r40qs">${L.join('')}</div>` : '');

  const grip = (attr) => `<button type="button" class="r40hd" ${attr} aria-label="${esc(w('grip'))}" title="${esc(w('grip'))}"><svg viewBox="0 0 10 16" aria-hidden="true"><circle cx="2.5" cy="3" r="1.4"/><circle cx="7.5" cy="3" r="1.4"/><circle cx="2.5" cy="8" r="1.4"/><circle cx="7.5" cy="8" r="1.4"/><circle cx="2.5" cy="13" r="1.4"/><circle cx="7.5" cy="13" r="1.4"/></svg></button>`;

  // 品牌名的小標:一個元素掛在 body、照 LOGO 的位置放,超出視窗邊就往內收 ⇒ 不會被清單或窗的邊切掉
  let TIP = null, KB = false; // KB = 上一個動作是鍵盤(滑鼠點到的焦點不跳)
  function tipOff() { if (TIP) TIP.hidden = true; }
  function tipOn(el) {
    const s = el.getAttribute('aria-label'); if (!s || !document.body) return;
    if (!TIP || !TIP.isConnected) { TIP = document.createElement('div'); TIP.className = 'r40tip'; TIP.setAttribute('aria-hidden', 'true'); document.body.append(TIP); }
    TIP.textContent = s; TIP.hidden = false;
    const r = el.getBoundingClientRect(), b = TIP.getBoundingClientRect(), W2 = window.innerWidth || 0;
    TIP.style.left = Math.round(Math.max(6, Math.min(r.left + r.width / 2 - b.width / 2, W2 - b.width - 6))) + 'px';
    TIP.style.top = Math.round(r.top - b.height - 6 >= 6 ? r.top - b.height - 6 : r.bottom + 6) + 'px';
  }
  const lgAt = (t) => (t && t.closest ? t.closest('.r40lg') : null);
  document.addEventListener('pointerover', (e) => { const el = lgAt(e.target); if (el && !dragging()) tipOn(el); else tipOff(); }, true);
  document.addEventListener('focusin', (e) => { const el = KB && (lgAt(e.target) || (e.target && e.target.matches && e.target.matches('button') && e.target.querySelector('.r40lg'))); if (el) tipOn(el); else tipOff(); }, true);
  document.addEventListener('focusout', tipOff, true);
  document.addEventListener('scroll', tipOff, true);
  document.addEventListener('keydown', () => { KB = true; }, true);
  document.addEventListener('pointerdown', () => { KB = false; tipOff(); }, true);

  /* 拖曳:o = {sel 一列的選擇器, n(列元素) 第幾列, key(k) 那一列是誰, can(k), same(a, b) 同一組才放得下, done(from, to), key2(k, ±1) 鍵盤, busy(拖著嗎)} */
  let G = null, SW = false; // G = 正在按 / 拖的那一次;SW = 放開後那一下點擊吃掉
  const LIST = [];
  const dragging = () => !!(G && G.on);
  const clr = () => { for (const e of document.querySelectorAll('.r40dg,.r40up,.r40dn')) e.classList.remove('r40dg', 'r40up', 'r40dn'); };
  const rowsOf = (o) => [...document.querySelectorAll(o.sel)];
  function mark() {
    clr(); if (!G || !G.on) return;
    for (const e of rowsOf(G.o)) { const k = G.o.n(e); if (k === G.k) e.classList.add('r40dg'); else if (k === G.to) e.classList.add(G.to > G.k ? 'r40dn' : 'r40up'); }
  }
  function end(put) {
    const g = G; if (!g) return; G = null; clr();
    if (!g.on) return;
    SW = true; setTimeout(() => { SW = false; }, 60);
    if (document.documentElement.classList) document.documentElement.classList.remove('r40dgon');
    // 拖的時候清單重讀過、那一列已經不是它 ⇒ 不動
    if (put && g.to !== null && g.to !== g.k && g.o.key(g.k) === g.key) g.o.done(g.k, g.to);
    if (g.o.busy) g.o.busy(false);
  }
  document.addEventListener('pointerdown', (e) => {
    if (G) end(false);
    if (e.button !== 0 || e.isPrimary === false || !e.target || !e.target.closest) return;
    const hd = e.target.closest('.r40hd');
    for (const o of LIST) {
      const el = e.target.closest(o.sel); if (!el) continue;
      if (!hd && (e.pointerType === 'touch' || e.target.closest('button:not([data-r40dgok]),input,select,textarea,a,label'))) return;
      const k = o.n(el); if (!o.can(k)) return;
      G = { o, k, key: o.key(k), id: e.pointerId, x: e.clientX, y: e.clientY, on: false, to: null }; return;
    }
  }, true);
  document.addEventListener('pointermove', (e) => {
    if (!G || e.pointerId !== G.id) return;
    if (!G.on) {
      if (Math.hypot(e.clientX - G.x, e.clientY - G.y) < 5) return;
      G.on = true; if (document.documentElement.classList) document.documentElement.classList.add('r40dgon');
      try { document.documentElement.setPointerCapture(e.pointerId); } catch (_) { /* 指標已經放開 */ }
      if (G.o.busy) G.o.busy(true);
    }
    e.preventDefault();
    const hit = document.elementFromPoint(e.clientX, e.clientY), el = hit && hit.closest && hit.closest(G.o.sel), k = el ? G.o.n(el) : null;
    G.to = k !== null && G.o.same(G.k, k) ? k : null;
    mark();
    // 拖到清單上下緣就捲
    const sc = el && el.closest('.pb,.r40srcl'); if (sc && sc.getBoundingClientRect) { const b = sc.getBoundingClientRect(); if (e.clientY < b.top + 28) sc.scrollTop -= 14; else if (e.clientY > b.bottom - 28) sc.scrollTop += 14; }
  }, true);
  document.addEventListener('pointerup', (e) => { if (G && e.pointerId === G.id) end(true); }, true);
  document.addEventListener('pointercancel', (e) => { if (G && e.pointerId === G.id) end(false); }, true);
  document.addEventListener('selectstart', (e) => { if (dragging()) e.preventDefault(); }, true);
  window.addEventListener('blur', () => end(false));
  window.addEventListener('click', (e) => { if (SW) { SW = false; e.preventDefault(); e.stopImmediatePropagation(); } }, true);
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && dragging()) { e.preventDefault(); e.stopImmediatePropagation(); end(false); return; }
    if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return;
    const hd = e.target && e.target.closest && e.target.closest('.r40hd'); if (!hd) return;
    for (const o of LIST) {
      const el = hd.closest(o.sel); if (!el) continue;
      e.preventDefault(); const k = o.n(el), to = k + (e.key === 'ArrowUp' ? -1 : 1);
      if (!o.can(k) || !o.same(k, to)) return;
      o.done(k, to);
      const next = rowsOf(o).find((x) => o.n(x) === to), h = next && next.querySelector('.r40hd'); if (h) h.focus(); // 焦點跟著那一列走
      return;
    }
  }, true);
  window.r40sort = { cells, say, logo, grip, drag: (o) => { LIST.push(o); }, dragging, _W: W, _g: () => G };
  // 比 r40-acct.js / r40-src.js 晚載完:叫它們補上
  for (const f of [window.r40acct && window.r40acct._sort, window.r40src && window.r40src._sort]) if (typeof f === 'function') f();
})();
