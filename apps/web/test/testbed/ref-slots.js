// 測試座自己用的「參考答案」(aeb5c 12-16):自訂格子(DESIGN-r40-ai-slots-9ad07-1216)的搬家 / 順序 / 動畫規則，
// 只用來證明情境檔 slots-scenarios.json 與 slots.cjs 前後一致，不是產品碼(產品是 39ac5 的 chat-room40)。
// 介面照 aeb5c 12-16 給 39ac5 的提案(q_09bfa05718cc6b7a):create({prefs, reduced, hidden, setTimeout, clearTimeout}) → inst;
// view().cells[格].icon = 'anim' | 'still'(有圖示的格子才有)。
module.exports = {
  create(o) {
    const FIXED = ['you', 'code', 'run', 'review', 'look', 'think', 'wait', 'idle'];
    const WAIT_MS = 3000;
    let prefs = o.prefs, reduced = !!o.reduced, hidden = !!o.hidden, hover = null;
    const st = new Map();     // seat → 狀態鍵
    const out = new Map();    // seat → 已經「出門」到的狀態鍵(維持 ≥ 3 秒才算)
    const tm = new Map();     // seat → 計時器
    const slotOf = (id) => (prefs && Array.isArray(prefs.slots) ? prefs.slots.find((s) => s.id === id) : null);
    const homeOf = (seat) => { const id = prefs && prefs.home ? prefs.home[seat] : null; return id && slotOf(id) ? id : null; };
    function state(seat, key) {
      st.set(seat, key);
      if (tm.has(seat)) { o.clearTimeout(tm.get(seat)); tm.delete(seat); }
      if (key === 'idle') { out.delete(seat); return; }            // 做完立刻回家
      if (out.has(seat)) { out.set(seat, key); return; }             // 已經出門:換狀態格不再等
      tm.set(seat, o.setTimeout(() => { tm.delete(seat); if (st.get(seat) === key) out.set(seat, key); }, WAIT_MS));
    }
    function view() {
      const cells = {}, cell = (k) => (cells[k] || (cells[k] = { seats: [], shadows: [] }));
      const custom = prefs && Array.isArray(prefs.slots) ? prefs.slots : [];
      for (const s of custom) cell(s.id);
      for (const [seat, key] of st) {
        const home = homeOf(seat), moved = out.get(seat), stay = home && slotOf(home).stay;
        if (!home) { cell(key).seats.push(seat); continue; }   // 沒有家 = 預設排法(現在的樣子:直接在狀態格)
        if (stay) { cell(home).seats.push(seat); if (moved === 'you') cell('you').seats.push(seat); continue; }
        if (!moved) { cell(home).seats.push(seat); continue; }
        cell(moved).seats.push(seat);
        cell(home).shadows.push({ seat, alert: moved === 'you' });
      }
      const want = prefs && Array.isArray(prefs.order) ? prefs.order.filter((k) => k !== 'you' && (FIXED.includes(k) || slotOf(k))) : [];
      for (const k of FIXED) if (k !== 'you' && !want.includes(k)) want.push(k);
      for (const s of custom) if (!want.includes(s.id)) want.push(s.id);
      const order = ['you', ...want].filter((k) => slotOf(k) || (cells[k] && cells[k].seats.length));
      for (const k of Object.keys(cells)) if (!order.includes(k)) delete cells[k];
      const animating = [];
      // 滑過的那格先算，其餘由左到右(39ac5 12-16 第 6 點);busy = 家在這格的 AI 有一個不是 idle
      if (!reduced && !hidden) for (const k of (order.includes(hover) ? [hover, ...order.filter((x) => x !== hover)] : order)) {
        const s = slotOf(k); if (!s || !s.icon) continue;
        const m = s.anim || 'hover';
        const on = m === 'always' || (m === 'hover' && hover === k) || (m === 'busy' && [...st.keys()].some((x) => homeOf(x) === k && st.get(x) !== 'idle'));
        if (on && animating.length < 3) animating.push(k);
      }
      // 有圖示的格子一律說用哪一份:會動的(anim)或靜止版(still);不該動的時候一律靜止版(9ad07 12-16 第 3 條)
      for (const k of order) { const s = slotOf(k); if (s && s.icon) cells[k].icon = animating.includes(k) ? 'anim' : 'still'; }
      return { order, cells, add: prefs ? 'ok' : 'unsupported' };
    }
    return {
      state, view,
      prefs(p) { prefs = p; },
      hover(k) { hover = k; },
      setReduced(b) { reduced = !!b; },
      setHidden(b) { hidden = !!b; },
    };
  },
};
