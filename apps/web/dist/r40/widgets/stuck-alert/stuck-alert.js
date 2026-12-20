/* 卡住提醒(第一方外掛 stuck-alert;b58db 12-16,9ad07 COUNCIL-r40-chat-next6 2 條件 B,18992 外掛規格 r5 §2.3、後端 921218b116)
   讀 seat.watch@1(aibd 自己讀到的事實，不含席寫的字)+ hosts@1(誰拿著 / 排第一個等哪台測試機),自己判四種原因，門檻 minutes 預設 20 分:
     開不起來(start_failed)、撞到額度上限(limit_at)── 一有就亮，不等門檻;
     N 分鐘沒有輸出(這一輪還在做，最後輸入 / 輸出到現在 ≥ 門檻)── 在等收據、拿著或排第一個等測試機的不算卡住，角標寫在等什麼;
     等別席回覆 N 分鐘(狀態列 reply,寫的時間到現在 ≥ 門檻)。
   門檻內什麼都不畫;每個亮的角標都有原因字。分鐘數用外框的 ctx.minute,不自己開計時器;只改字，樣子沒變外框不碰 DOM。
   第 7 批(計畫 §13,12/20):auto_remind / remind_text / remind_times 是 aibd 的自動提醒設定，由 aibd 每分鐘照同樣規則判斷、送出(seat_remind.rs);這頁只畫角標，不送字。 */
(function () {
  'use strict';
  const T = (v) => { const n = Date.parse(v || ''); return Number.isFinite(n) ? n : 0; };
  const p2 = (n) => String(n).padStart(2, '0');
  const hm = (t) => { const d = new Date(t); return p2(d.getHours()) + ':' + p2(d.getMinutes()); };
  const bare = (v) => String(v || '').replace(/^seat_/, '');
  const match = (a, b) => { const x = bare(a), y = bare(b); return !!x && !!y && (x.startsWith(y) || y.startsWith(x)); };
  const DEF = 20;
  const mins = (v) => { const n = Math.round(Number(v)); return n >= 5 && n <= 240 ? n : DEF; };
  // 在等測試機:拿著(hosts 的 seat)或排第一個(queue_first)
  function hostWait(seat, hosts) {
    for (const h of hosts || []) {
      if (!h || !h.name) continue;
      if (h.seat && match(seat, h.seat)) return `在用測試機「${h.name}」,不算卡住`;
      if (h.queue_first && match(seat, h.queue_first)) return `在排測試機「${h.name}」,不算卡住`;
    }
    return '';
  }
  /** 一席的角標;null = 不畫。hosts 還沒讀到(undefined)時「沒有輸出」先不亮，回 {need:'hosts'} */
  function judge(f, now, m, hosts) {
    if (!f || !f.seat_id) return null;
    if (f.start_failed) return { level: 'alert', glyph: '!', title: '開不起來' };
    const lim = T(f.limit_at);
    if (lim) return { level: 'alert', glyph: '!', title: `撞到額度上限(${hm(lim)})` };
    const th = m * 60000;
    if (f.in_turn) {
      const base = Math.max(T(f.last_output_at), T(f.last_input_at));
      if (!base || now - base < th) return null;
      const n = Math.floor((now - base) / 60000);
      if (f.receipt_in_flight) return { level: 'info', glyph: '⏳', title: `在等收據,${n} 分鐘沒有輸出，不算卡住` };
      if (hosts === undefined) return { need: 'hosts' };
      const w = hostWait(f.seat_id, hosts);
      if (w) return { level: 'info', glyph: '⏳', title: w };
      return { level: 'alert', glyph: '!', title: `${n} 分鐘沒有輸出` };
    }
    if (f.now_state === 'reply') {
      const at = T(f.now_at);
      if (at && now - at >= th) return { level: 'warn', glyph: '!', title: `等別席回覆 ${Math.floor((now - at) / 60000)} 分鐘` };
    }
    return null;
  }
  function mount(ctx) {
    let facts = new Map(), m = DEF, hosts, hostsAt = 0, asking = false;
    const shown = new Set();
    let last = 0; // 最後一次 ctx.minute 給的時間;外掛不自己讀時鐘(規格 r6 §2.3,aeb5c 測試座)
    function run(now) {
      if (now) last = now; now = last;
      if (!now) return; // 分鐘計時還沒叫過(分頁藏著):先不畫
      if (hosts !== undefined && now - hostsAt >= 60000) hosts = undefined; // 測試機的狀態一分鐘內有效
      const seen = new Set(); let need = false;
      for (const [k, f] of facts) {
        const b = judge(f, now, m, hosts);
        if (b && b.need) { need = true; continue; }
        if (b) { ctx.badge.set(k, b); shown.add(k); seen.add(k); }
      }
      for (const k of [...shown]) if (!seen.has(k)) { ctx.badge.clear(k); shown.delete(k); }
      if (need && !asking) {
        asking = true;
        ctx.read('hosts@1').then((h) => { hosts = Array.isArray(h) ? h : []; }, () => { hosts = []; }).then(() => { hostsAt = last; asking = false; run(); });
      }
    }
    ctx.settings.get().then((s) => { m = mins(s && s.minutes); run(); }, () => { /* 還沒接上:照預設 20 分 */ });
    // 讀不到(使用者資料夾頁 403、aibd 出錯):每個頭像標「讀不到」,不准當成沒卡住(規格 r6 §7)
    const off1 = ctx.subscribe('seat.watch@1', (F, err) => {
      facts = F instanceof Map ? F : new Map();
      ctx.badge.all(err ? { level: 'info', glyph: '?', title: '卡住提醒讀不到資料,不知道有沒有卡住' } : null);
      run();
    });
    const off2 = ctx.minute(run);
    return () => { off1(); off2(); };
  }
  const plug = { id: 'stuck-alert', title: '卡住提醒', slot: 'seat-badge', per: 'seat', permissions: { data: ['seat.watch@1', 'hosts@1'], acts: [] }, settings: { minutes: { type: 'int', min: 5, max: 240, default: DEF }, auto_remind: { type: 'bool', default: false }, remind_text: { type: 'string', max_len: 256, default: '' }, remind_times: { type: 'int', min: 1, max: 5, default: 1 } }, mount, _t: { judge, hostWait, mins } };
  if (window.r40badge) window.r40badge.reg(plug);
  window.__r40Stuck = plug;
})();
