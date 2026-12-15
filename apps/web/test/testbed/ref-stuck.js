// 測試座自己用的「參考答案」(aeb5c 12-16):只用來證明情境檔與重播本身前後一致，不是產品的 stuck-alert。
// 產品的卡住提醒是 b58db 的 widgets/stuck-alert(判斷規則在外掛，18992 12-16);拿它跑同一批情境:run-stuck.cjs。
// 只用 ctx:不讀系統時鐘、不開計時器;時間只從 ctx.minute 的 now 來。
module.exports = {
  mount(el, ctx) {
    const facts = new Map(), shown = new Map();
    let hosts = [], now = null;
    const mins = Math.max(5, Math.min(240, Number(ctx.settings.get('minutes')) || 20));
    const since = (t) => (t ? Math.floor((now - Date.parse(t)) / 60000) : null);
    function why(f) {
      if (f.start_failed) return { level: 'alert', glyph: '!', title: '開不起來' };
      if (f.limit_at) return { level: 'alert', glyph: '⚡', title: '撞到額度上限' };
      if (f.receipt_in_flight || hosts.some((h) => h && h.seat === f.seat_id && h.state === 'busy')) return null;
      if (now === null) return null;
      if (!f.in_turn && f.now_state === 'reply') { const m = since(f.now_at); return m !== null && m >= mins ? { level: 'warn', glyph: '…', title: '等別席回覆 ' + m + ' 分鐘' } : null; }
      if (f.in_turn) { const m = since(f.last_output_at || f.last_input_at); return m !== null && m >= mins ? { level: 'warn', glyph: '…', title: m + ' 分鐘沒有輸出' } : null; }
      return null;
    }
    function paint(id) {
      const f = facts.get(id), b = f ? why(f) : null, k = b ? b.level + b.glyph + b.title : '';
      if ((shown.get(id) || '') === k) return;
      if (b) ctx.badge.set(id, b); else ctx.badge.clear(id);
      if (k) shown.set(id, k); else shown.delete(id);
    }
    const all = () => { for (const id of new Set([...facts.keys(), ...shown.keys()])) paint(id); };
    const un = [
      ctx.subscribe('seat.watch@1', (f) => { if (f.gone) facts.delete(f.seat_id); else facts.set(f.seat_id, f); paint(f.seat_id); }),
      ctx.minute((t) => { now = t; all(); }),
    ];
    return Promise.all([ctx.read('seat.watch@1'), ctx.read('hosts')]).then(([w, h]) => {
      for (const f of w.seats || []) facts.set(f.seat_id, f);
      hosts = (h && h.hosts) || [];
      all();
      return () => un.forEach((u) => u());
    });
  },
};
