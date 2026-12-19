// 閒置鎖定:框裡的動作先問外框(39ac5 r47 省電 E;afb95 M1、L1)
// 對話框(chat.html)、Ez2 主機(ez2.html)、專案流程(flow.html,在對話框裡面,隔兩層)都最先載這一支。
// 框裡的點擊不會傳到外框 ⇒ 電腦睡醒後第一下點在框裡,要自己先問外框有沒有過期;過期的話外框鎖上、這一下也由它吃掉。
// 沒有自己的判斷、沒有計時器;往上找不到外框(單獨開這一頁、舊外框)⇒ 什麼都不做。
(function () {
  'use strict';
  const ask = () => { try { for (let w = window, i = 0; i < 4 && w.parent && w.parent !== w; i++) { w = w.parent; if (typeof w.r40idle === 'function') return w.r40idle; } } catch (e) { /* 上一層不同來源:讀不到 */ } return null; };
  const hit = (e) => { const f = ask(); if (f) f(e); };
  for (const k of ['pointermove', 'wheel', 'touchmove']) window.addEventListener(k, hit, { passive: true, capture: true });
  for (const k of ['pointerdown', 'pointerup', 'pointercancel', 'keydown', 'click']) window.addEventListener(k, hit, true);
})();
