// r40 開發流程的共用轉換(39ac5 12-15,9ad07 定:10 站狀態抽成一份，流程頁與外框都用這一份)
// 流程頁:r40-flow-data.js(flow.html 先載這支);外框左欄的「AI 開發流程外掛」樹:r40-data.js(開外框時載這支)。
// 純函式，不碰網路、不碰畫面;站照真規章的格子(cells 的 key),不寫死十站。
(function () {
  'use strict';
  const DASH = '—';
  const word = (words, k, fb) => (words && words[k] && (words[k]['zh-TW'] || words[k].en)) || fb || k;
  const cellName = (B, c) => (c.name ? String(c.name) : word(B.words, 'ui.devflow.cell.' + c.kind, c.key));
  const cols = (B) => ((B && B.cells) || []).map((c) => cellName(B, c));
  const cellKeys = (B) => ((B && B.cells) || []).map((c) => c.key);
  const line = (B, l) => (l.text != null ? String(l.text) : word(B.words, l.key, l.key));
  // 樹:rows 已是「父在子前、同層照 ord」;no 照同層的順序從 1 編(和 card.number 同一種算法)
  function tree(project, treeB, itemsB, keys) {
    const rows = (treeB && treeB.rows) || [], byItem = new Map(((itemsB && itemsB.items) || []).map((x) => [x.id, x]));
    const node = new Map(), top = { no: '', k: '總綱', name: String((project && project.name) || DASH), test: '', kids: [], st: [] }, live = {};
    for (const r of rows) {
      const up = r.parent ? node.get(r.parent) : top; if (!up) continue;
      const it = byItem.get(r.id) || {};
      const n = { id: r.id, no: (up.no ? up.no + '.' : '') + (up.kids.length + 1), k: r.task ? '任務' : r.level === 1 ? '大項' : '小項', name: String(r.name || ''), test: String(it.how_to_test || ''), note: '', kids: [] };
      if (r.task) { n.est = it.est_min == null ? null : it.est_min; n.st = keys.map(() => 0); n.rev = []; }
      if (r.task && r.at && r.at.cell && keys.includes(r.at.cell) && r.dot === 'working') live[n.no] = keys.indexOf(r.at.cell);
      up.kids.push(n); node.set(r.id, n);
    }
    // 拆解出來的樹多一層(總綱、大項、小項、任務):底下還不是任務的,是大項,不是小項
    for (const n of node.values()) if (n.k === '小項' && n.kids.length && n.kids.every((x) => x.k !== '任務')) n.k = '大項';
    return { top, node, live };
  }
  // 一張任務卡 → 每站:0 還沒到、1 在這站、2 過了(照 key 對，不照位置)
  function stOfCard(keys, card) { const S = new Map(((card && card.stations) || []).map((x) => [x.cell, x])); return keys.map((k) => { const x = S.get(k); return !x ? 0 : x.passed_by ? 2 : x.now ? 1 : 0; }); }
  // 小項 / 大項:底下任務都過 = 2,有任務在這站或過了 = 1,否則 0
  function stOfKids(keys, kidSts) { return keys.map((_, i) => { const v = kidSts.map((s) => (s ? s[i] : 0)); return v.length && v.every((x) => x === 2) ? 2 : v.some((x) => x > 0) ? 1 : 0; }); }
  // 一個節點的站狀態:任務照卡(已填在 st),其他照底下(由下往上算;沒有任務的小項 = 全 0)
  function stUp(keys, n) { if (n.k === '任務') return n.st || keys.map(() => 0); n.st = stOfKids(keys, n.kids.map((k) => stUp(keys, k))); return n.st; }
  window.r40flowcore = { DASH, word, cellName, cols, cellKeys, line, tree, stOfCard, stOfKids, stUp };
})();
