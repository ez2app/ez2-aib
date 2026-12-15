// r40 左下「主機」整頁裡的 Ez2 主機那一盒(b58db 12-15;9ad07 (6) 走 A)
// 這一頁(r40/ez2.html,<html data-frame="r40" data-part="ez2">)跑舊版 ws.js,ws.js 看到 data-part="ez2" 只畫 ezHtml:
// 配對(貼測試碼)、網站 / 用量 / 方案、開站 / 封存 / 刪除、提醒、拿掉主機 —— 流程、本人驗證、確認字都是 ws.js 原本的,一字不改。
// 這支只做外框的事:跟外框同一個深 / 淺色(ws.js 讀 aib.ws.theme;外框換色時送 {theme} 來,同 chat-room40.js)。
// 重點色跟外框同一份:r40-look.js 也在這一頁讀 localStorage aib.r40.look。
// 框的高度由外框給(整頁剩下的高度),框裡自己捲:本人驗證那張卡(ws.js fpcbox)貼在框的底邊,一直看得到。
(function () {
  'use strict';
  let P = null;
  try { P = window.parent !== window && window.parent.document ? window.parent : null; } catch (e) { P = null; }
  const light = !!(P && P.document.documentElement.dataset.theme === 'light');
  try { localStorage.setItem('aib.ws.theme', light ? 'light' : 'gold'); } catch (e) { /* 存不了:ws.js 用預設深色 */ }
  { const lk = document.createElement('script'); lk.src = 'r40-look.js'; (document.head || document.documentElement).append(lk); }
  addEventListener('message', (e) => {
    if (e.source !== parent || e.origin !== location.origin || !e.data || !e.data.theme) return;
    const h = document.documentElement; if (e.data.theme === 'light') h.dataset.theme = 'light'; else delete h.dataset.theme;
  });
  // 這一盒加了 / 拿掉一台 Ez2 主機(卡上 data-ezid 的那幾台變了)⇒ 告訴外框重讀上面那幾列(不然要等 30 秒)
  let ids = null, tm = 0;
  const seen = () => [...new Set([...document.querySelectorAll('[data-ezid]')].map((x) => x.dataset.ezid))].sort().join(',');
  addEventListener('DOMContentLoaded', () => {
    const app = document.getElementById('app'); if (!app || !P || typeof MutationObserver !== 'function') return;
    new MutationObserver(() => { clearTimeout(tm); tm = setTimeout(() => { const v = seen(); if (ids !== null && v !== ids) P.postMessage({ r40ezlist: 1 }, location.origin); ids = v; }, 300); }).observe(app, { childList: true, subtree: true });
  });
})();
