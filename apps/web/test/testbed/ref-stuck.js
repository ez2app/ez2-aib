// 測試座自己用的「參考答案」(aeb5c 12-16):只用來證明情境檔與重播本身前後一致，不是產品的 stuck-alert。
// 產品的卡住提醒是 b58db 的 apps/web/dist/r40/widgets/stuck-alert/stuck-alert.js;拿它跑同一批情境:run-stuck.cjs。
// 跟真的外框同一個介面(r40-badge.js):mount(ctx) 同步回 off;cb(Map, err);read('hosts@1') → 陣列。
// 不讀系統時鐘、不開計時器;時間只從 ctx.minute 的 now 來。
module.exports = {
  mount(ctx) {
    let facts = new Map(), hosts = [], now = null, mins = 20;
    const shown = new Map();
    const bare = (v) => String(v || '').replace(/^seat_/, '');
    const same = (a, b) => { const x = bare(a), y = bare(b); return !!x && !!y && (x.startsWith(y) || y.startsWith(x)); };
    const since = (t) => (t ? Math.floor((now - Date.parse(t)) / 60000) : null);
    function why(f) {
      if (f.start_failed) return { level: 'alert', glyph: '!', title: '開不起來' };
      if (f.limit_at) return { level: 'alert', glyph: '⚡', title: '撞到額度上限' };
      if (now === null) return null;
      if (f.in_turn && f.receipt_in_flight) return { level: 'info', glyph: '⏳', title: '在等收據，不算卡住' };
      const h = hosts.find((x) => x && (same(f.seat_id, x.seat) || same(f.seat_id, x.queue_first)));
      if (f.in_turn && h) return { level: 'info', glyph: '⏳', title: '在等測試機「' + h.name + '」,不算卡住' };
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
    let unread = false;
    const off1 = ctx.subscribe('seat.watch@1', (F, err) => {
      facts = F instanceof Map ? F : new Map();
      if (!!err !== unread) { unread = !!err; ctx.badge.all(err ? { level: 'info', glyph: '?', title: '卡住提醒讀不到資料' } : null); }
      all();
    });
    const off2 = ctx.minute((t) => { now = t; all(); });
    ctx.settings.get().then((s) => { const n = Math.round(Number(s && s.minutes)); if (n >= 5 && n <= 240) mins = n; all(); }, () => {});
    ctx.read('hosts@1').then((h) => { hosts = Array.isArray(h) ? h : []; all(); }, () => {});
    return () => { off1(); off2(); };
  },
};
