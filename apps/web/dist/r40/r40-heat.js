// r44 左欄：正在運作的 AI 緩緩往上(b58db 12-17;Andy 19:5x「左方的 AI 也應該把有在運作中的往上運動，但不要過度，只要緩緩的有在動就好、不要過度頻繁」;9ad07 派)
// - 狀態只讀 39ac5 的單一來源：對話框那一框的 window.__seatState {五碼: {r, t}}(r40-aislots),它有變時對外框發 'aib-rooms';不另算
//   運作中 = r 不是 idle、wait,也不是已關閉 off、還不知道 unk(寫程式 / 跑測試 / 想與回覆 / 審核中 / 等你決定…)
// - 換位最多 30 秒一次：這段時間裡的變化合在一起，到點才換(一個一次性的 setTimeout,不是輪詢;R2 / R13)
//   滑鼠在左欄上、正在拖曳或改名時不換;滑鼠離開左欄再換
// - 排序在 shell 的 srt(r40-split S53h):只在「AI 分類」那幾串(…#ai),釘住的(SD.pin)照舊在最上面不參與;同一熱度裡照使用者拖的順序
// - 動畫：同 ws.js heatSlide 的 FLIP,translateY 1.1 s cubic-bezier(.22,.9,.24,1);只有位置變了的列會動;prefers-reduced-motion 直接到位
(function () {
  'use strict';
  const GAP = 30000;
  const busy = (w) => !!w && typeof w.r === 'string' && !['idle', 'wait', 'off', 'unk'].includes(w.r);
  // 這次的熱集合:S.open 裡運作中的席(key 跟左欄一樣是 'a:' + 五碼)
  function heatOf(open, st) { const H = new Set(); for (const o of Array.isArray(open) ? open : []) { if (o && o.code && st && busy(st[o.code])) H.add('a:' + o.code); } return H; }
  const same = (a, b) => a.size === b.size && [...a].every((x) => b.has(x));
  // 下一次可以換的時間(上次換 + 30 秒;從來沒換過 = 現在)
  const nextAt = (last, now) => (last ? Math.max(now, last + GAP) : now);
  const api = { heatOf, same, nextAt, GAP };
  if (typeof module === 'object' && module.exports) { module.exports = api; return; }

  let H = new Set(), last = 0, t = 0, want = null;
  window.__r40Heat = H;
  const calm = () => { try { return matchMedia('(prefers-reduced-motion: reduce)').matches; } catch (e) { return false; } };
  /* global CW, S, sdDraw, DG2, PD, ED */
  const held = () => { try { return !!document.querySelector('.who:hover') || (typeof DG2 !== 'undefined' && !!DG2) || (typeof PD !== 'undefined' && !!PD) || (typeof ED !== 'undefined' && !!ED); } catch (e) { return false; } };
  function look() {
    let st = null, open = [];
    try { st = CW && CW.f && CW.f.contentWindow && CW.f.contentWindow.__seatState; } catch (e) { st = null; }
    try { open = S.open; } catch (e) { open = []; }
    const n = heatOf(open, st);
    if (same(n, H)) { want = null; return; }
    want = n; plan();
  }
  function plan() { if (t || !want) return; t = setTimeout(go, Math.max(0, nextAt(last, Date.now()) - Date.now())); }
  function go() { t = 0; if (!want || held()) return; const n = want; want = null; apply(n); }
  function apply(n) {
    const rows = () => document.querySelectorAll('.who .rw[data-k^="a:"]');
    const before = new Map(); for (const r of rows()) before.set(r.dataset.k, r.getBoundingClientRect().top);
    H = n; window.__r40Heat = H; last = Date.now();
    try { if (typeof sdDraw === 'function') sdDraw(); } catch (e) { /* 左欄還沒畫:下次畫就照新順序 */ }
    if (calm()) return;
    for (const r of rows()) {
      const y0 = before.get(r.dataset.k); if (y0 == null) continue;
      const dy = y0 - r.getBoundingClientRect().top; if (Math.abs(dy) < 1) continue;
      r.style.transition = 'none'; r.style.transform = `translateY(${dy}px)`; r.getBoundingClientRect();
      r.style.transition = 'transform 1.1s cubic-bezier(.22,.9,.24,1)'; r.style.transform = '';
      r.addEventListener('transitionend', () => { r.style.transition = ''; }, { once: true });
    }
  }
  addEventListener('message', (e) => {
    if (e.origin !== location.origin) return;
    if (e.data === 'aib-rooms') look();
  });
  // 滑鼠離開左欄 / 放開拖曳:有等著的就照 30 秒規則排
  document.addEventListener('mouseout', (e) => { const w = e.target && e.target.closest && e.target.closest('.who'); if (w && !(e.relatedTarget && w.contains(e.relatedTarget))) plan(); });
  document.addEventListener('pointerup', () => plan());
  window.r40heat = { look, _st: () => ({ H: [...H], last, want: want && [...want], t: !!t }) };
})();
