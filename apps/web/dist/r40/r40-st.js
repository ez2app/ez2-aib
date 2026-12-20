// r40 的行內樣式(39ac5 12-15):CSP 是 style-src 'self',頁面不能寫 style="…"。r40-split / r40-chat 把 r40b 模板裡的 style="…" 換成 data-st="…",
// 這裡在元素一出現就用 CSSOM(el.style.cssText,CSP 允許)套上。對話層、流程層用這一支;外框的 r40-data.js 有同樣一段。
(function () {
  'use strict';
  const put = (el) => { const v = el.getAttribute('data-st'); if (el.__st !== v) { el.style.cssText = v || ''; el.__st = v; } };
  const sweep = (n) => { if (n.nodeType !== 1) return; if (n.hasAttribute('data-st')) put(n); for (const x of n.querySelectorAll('[data-st]')) put(x); };
  new MutationObserver((ms) => { for (const m of ms) { if (m.type === 'attributes') put(m.target); else for (const n of m.addedNodes) sweep(n); } })
    .observe(document.documentElement, { subtree: true, childList: true, attributes: true, attributeFilter: ['data-st'] });
})();
