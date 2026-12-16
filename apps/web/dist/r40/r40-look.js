// r40 左下「佈景」的重點色(b58db 12-15;9ad07 派工 R40_TODO theme.more,r40 = r40b 100%)
// r40b 的面板(side40.js LBP.theme):畫面顏色 深色 / 淺色、重點色 金(預設) / 藍 / 綠、字的大小 小 / 中 / 大;
// r40b 那一行「重點色、字的大小是示範,還不會換。」改成只講字的大小還沒接上。
// 重點色是這個瀏覽器的顯示設定,不用 aibd:同舊版 ws.js 的佈景(存在這個瀏覽器 aib.ws.theme,ocean / forest 就是藍 / 綠);
// aibd 的 prefs_set 只收 contacts_fx。
// 記在 localStorage 'aib.r40.look' {accent}。外框與對話框(同源 iframe,r40-chat-data.js 也載這支)都讀它,
// 一邊換了另一邊靠 storage 事件跟上。
// 重點色 = <html data-accent>(r40-extra.css 換 --gold / --goldbg / --ink 與淺色底寫死的深金字);寫死成金色的邊框 / 頁籤不在變數裡,照舊是金色。
// 字的大小沒接(R40_TODO theme.size):r40 的字都寫死 px,整頁 zoom 會讓 shell.js 量位置擺的窗跑掉(試過:佈景整頁偏 63px),
//   要先把 shell.css / chat.css 的字改成跟著一個大小變數(39ac5)。
// 畫面顏色(深 / 淺)照 shell.js 原本那段;只重畫佈景這一塊(#lbp / 整頁那一個的 .pb)。
(function () {
  'use strict';
  const KEY = 'aib.r40.look';
  const ACC = [['gold', '金(預設)'], ['blue', '藍'], ['green', '綠']];
  const FSZ = [['s', '小'], ['m', '中'], ['l', '大']]; // 字的大小:畫照 r40b,點了說還沒接上
  const ok = (L, v, d) => (L.some(([k]) => k === v) ? v : d);
  function read() {
    let o = {};
    try { o = JSON.parse(localStorage.getItem(KEY) || '{}') || {}; } catch (e) { o = {}; }
    return { accent: ok(ACC, o.accent, 'gold') };
  }
  function apply(L) {
    const h = document.documentElement;
    if (L.accent === 'gold') delete h.dataset.accent; else h.dataset.accent = L.accent;
  }
  const seg = (L, cur, at) => `<div class="seg">${L.map(([k, n]) => `<button type="button" class="${k === cur ? 'on' : ''}" aria-pressed="${k === cur}" ${at.includes('=') ? at : `${at}="${k}"`}>${n}</button>`).join('')}</div>`;
  const todo = (k) => (window.r40data && typeof window.r40data.todo === 'function' ? window.r40data.todo(k) : '—');
  function body() {
    const D = !!document.documentElement.dataset.theme, L = read();
    return `<p class="demo">「畫面顏色」從設定頁搬過來,設定頁不再重複</p><h4>畫面顏色</h4><div class="seg"><button type="button" class="${D ? '' : 'on'}" data-theme-to="" aria-pressed="${!D}">深色</button><button type="button" class="${D ? 'on' : ''}" data-theme-to="light" aria-pressed="${D}">淺色</button></div><h4>重點色</h4>${seg(ACC, L.accent, 'data-r40acc')}<p class="demo">${todo('theme.size')} 字的大小:這個功能還沒接上</p><h4>字的大小</h4>${seg(FSZ, 'm', 'data-todo="theme.size"')}`;
  }
  // 只重畫佈景這一塊
  // 哪一格開著(9ad07 12-17 r41 修):不能只比 aria-label,r40-i18n 換語系會把它換成 en / ja / ko,比不到就不重畫
  //   左下那格 #lbp 看 shell.js 的 LBC;整頁 .lbfull 沒有記哪一格，就收中文原字或四語表(r40i18n._T)裡它的譯字
  const lbIs = (p, k = 'theme', zh = '佈景') => { if (!p) return false; if (p.id === 'lbp' && typeof LBC !== 'undefined') return LBC === k; const l = p.getAttribute('aria-label'), T = window.r40i18n && window.r40i18n._T && window.r40i18n._T[zh]; return l === zh || (Array.isArray(T) && T.includes(l)); }; // eslint-disable-line no-undef
  const lbOpenEl = () => [...document.querySelectorAll('#lbp.up, .lbfull')].find((p) => lbIs(p)) || null;
  function paint() {
    for (const p of document.querySelectorAll('#lbp.up, .lbfull')) {
      if (!lbIs(p)) continue;
      const b = p.querySelector('.pb'), h = body();
      if (b && b.innerHTML !== h) b.innerHTML = h;
    }
  }
  function set(k, v) {
    const L = read(); L[k] = v;
    try { localStorage.setItem(KEY, JSON.stringify(L)); } catch (e) { /* 存不了:這一頁照樣換 */ }
    apply(L); paint();
  }
  function onClick(e) {
    const t = e.target.closest && e.target.closest('[data-r40acc]');
    if (!t) return;
    e.stopPropagation(); // shell.js 的 .lb9 .seg 只會切 .on,不會真的換
    set('accent', ok(ACC, t.dataset.r40acc, 'gold'));
    const p = document.querySelector('#lbp.up, .lbfull'), f = p && p.querySelector('[data-r40acc].on'); // 重畫後焦點留在剛按的那一顆
    if (f) f.focus();
  }
  apply(read());
  addEventListener('storage', (e) => { if (e.key === KEY) { apply(read()); paint(); } });
  addEventListener('click', onClick, true); // window 的 capture 比 shell.js 掛在 document 的 capture 先到
  window.r40look = { _lbIs: lbIs, _repaint: paint, body, _read: read, _apply: apply, KEY };
  if (window.__r40lookHook) window.__r40lookHook();
})();
