// 測試座(aeb5c 12-16,COUNCIL-r40-chat-next6 開工前第 5 項):假時鐘、可重播的席狀態 / 對話、外掛的假 ctx。
// 不開埠、不開瀏覽器、不讀系統時鐘。給第一方外掛(stuck-alert、delivery-card…)在 node 裡跑「過了 21 分鐘」「撞上限」這類
// 平常要等真的發生才看得到的情況。形狀照外掛規格 r6 §2.3 / §3.1 與 18992 12-16 對齊的 seat.watch@1(seat_watch.rs 的 Fact)。
//
//   const T = require('./testbed.cjs');
//   const r = T.replay(require('../fixtures/testbed/stuck/s1-quiet.json'), plugin.mount);
//   r.fails  // [] 才算過;情境沒有任何檢查點 ⇒ 直接丟例外(不准空情境算綠)
'use strict';

const MIN = 60000;
const iso = (ms) => new Date(ms).toISOString().replace('.000Z', 'Z');

// 假時鐘:只有 advance() 會讓時間走。minute(cb) 是全頁唯一的分鐘計時(規格 §2.3 ctx.minute):
// 每跨過一個整分叫一次 cb(now);分頁藏起來就停，顯示回來先補叫一次。
function clock(startIso) {
  const t0 = Date.parse(startIso);
  if (!Number.isFinite(t0)) throw new Error('testbed: bad start ' + startIso);
  const subs = new Set();
  const st = { now: t0, hidden: false, ticks: 0, ticksHidden: 0 };
  const fire = () => { for (const cb of [...subs]) { st.ticks++; cb(st.now); } };
  return {
    t0,
    now: () => st.now,
    iso: () => iso(st.now),
    get hidden() { return st.hidden; },
    get ticks() { return st.ticks; },
    get ticksHidden() { return st.ticksHidden; },
    // 走到 ms(絕對時間);途中每個整分叫一次
    advanceTo(ms) {
      if (ms < st.now) throw new Error('testbed: time goes forward only');
      let next = Math.floor(st.now / MIN) * MIN + MIN;
      while (next <= ms) { st.now = next; if (!st.hidden) fire(); else st.ticksHidden++; next += MIN; }
      st.now = ms;
    },
    advance(ms) { this.advanceTo(st.now + ms); },
    setHidden(h) { const was = st.hidden; st.hidden = !!h; if (was && !st.hidden) fire(); },
    minute(cb) { subs.add(cb); return () => subs.delete(cb); },
    subs: () => subs.size,
  };
}

// 外掛拿到的假 ctx(第一方形狀)。資料流用 emit() 推，外掛用 subscribe() 收;
// badge.set / clear 記下來，calls 是外掛叫了幾次，changes 是角標真的變了幾次(外框只在變了才碰 DOM)。
function ctx(opt) {
  const c = opt.clock, streams = new Map(), subs = new Map(), badges = new Map(), log = [];
  const count = { calls: 0, changes: 0, reads: 0 };
  for (const [k, v] of Object.entries(opt.streams || {})) streams.set(k, v);
  let dead = false;
  const key = (b) => (b ? b.level + '|' + b.glyph + '|' + b.title : '');
  const api = {
    lang: opt.lang || 'zh-TW',
    get visible() { return !c.hidden; },
    minute: (cb) => (dead ? () => {} : c.minute(cb)),
    read: async (name) => { count.reads++; if (!streams.has(name)) throw Object.assign(new Error('not declared: ' + name), { code: 'not_declared' }); return JSON.parse(JSON.stringify(streams.get(name))); },
    subscribe(name, cb) { if (!subs.has(name)) subs.set(name, new Set()); subs.get(name).add(cb); return () => subs.get(name).delete(cb); },
    settings: { get: (k) => (opt.settings || {})[k] },
    badge: {
      set(seat, b) {
        if (dead) return; count.calls++;
        if (!b || !['info', 'warn', 'alert'].includes(b.level) || typeof b.title !== 'string') throw new Error('testbed: bad badge ' + JSON.stringify(b));
        const nb = { level: b.level, glyph: String(b.glyph || ''), title: b.title.slice(0, 80) };
        if (key(badges.get(seat)) !== key(nb)) { count.changes++; log.push([c.iso(), seat, nb.title]); }
        badges.set(seat, nb);
      },
      clear(seat) { if (dead) return; count.calls++; if (badges.has(seat)) { count.changes++; log.push([c.iso(), seat, null]); } badges.delete(seat); },
    },
  };
  return {
    api, badges, log, count,
    emit(name, ev) { for (const cb of [...(subs.get(name) || [])]) cb(JSON.parse(JSON.stringify(ev))); },
    setStream(name, v) { streams.set(name, v); },
    kill() { dead = true; },
  };
}

// 外掛不准自己開計時器(規格 §2.3):把這些給外掛當全域，一叫就丟例外
const noTimers = {
  setInterval() { throw new Error('testbed: plugin opened its own setInterval'); },
  setTimeout() { throw new Error('testbed: plugin opened its own setTimeout'); },
  requestAnimationFrame() { throw new Error('testbed: plugin opened its own requestAnimationFrame'); },
  Date: { now() { throw new Error('testbed: plugin read the system clock; use the minute callback now'); } },
};

// 卡住提醒四種原因的白話(DESIGN-r40-chat-next6 §2);title 要含這幾個字才算說了原因
const REASON = { limit: '額度上限', reply: '等別席回覆', quiet: '沒有輸出', start: '開不起來' };

// 重播一個情境。情境檔:{name, start, settings, hosts, seats:[fact], steps:[{at:"mm:ss", fact|gone|hidden}], checks:[{at, seat, reason|null}]}
// 同一刻先套 steps 再核 checks。回 {fails, log, count, clock}
async function replay(sc, mount, opt) {
  if (!sc || !Array.isArray(sc.checks) || !sc.checks.length) throw new Error('testbed: scenario ' + (sc && sc.name) + ' has no checks');
  const o = opt || {};
  const c = clock(sc.start);
  const at = (s) => { const m = /^(\d+):([0-5]\d)$/.exec(s); if (!m) throw new Error('testbed: bad at ' + s); return c.t0 + (+m[1] * 60 + +m[2]) * 1000; };
  const watch = { seats: JSON.parse(JSON.stringify(sc.seats || [])), every_s: 60 };
  const x = ctx({ clock: c, lang: o.lang, settings: sc.settings, streams: { 'seat.watch@1': watch, hosts: sc.hosts || { hosts: [] } } });
  const el = o.el || {};
  const un = await mount(el, x.api);
  const fails = [];
  const events = [];
  for (const s of sc.steps || []) events.push({ t: at(s.at), k: 0, s });
  for (const k of sc.checks) events.push({ t: at(k.at), k: 1, s: k });
  events.sort((a, b) => a.t - b.t || a.k - b.k);
  for (const e of events) {
    c.advanceTo(e.t);
    await null;
    if (e.k === 0) {
      const s = e.s;
      if ('hidden' in s) c.setHidden(s.hidden);
      if (s.fact) {
        const i = watch.seats.findIndex((f) => f.seat_id === s.fact.seat_id);
        if (i >= 0) watch.seats[i] = s.fact; else watch.seats.push(s.fact);
        x.setStream('seat.watch@1', watch);
        x.emit('seat.watch@1', s.fact);
      }
      if (s.gone) { watch.seats = watch.seats.filter((f) => f.seat_id !== s.gone); x.setStream('seat.watch@1', watch); x.emit('seat.watch@1', { seat_id: s.gone, gone: true }); }
      if (s.mark === 'calls') x.count.mark = x.count.calls;
      await null;
      continue;
    }
    const k = e.s, b = x.badges.get(k.seat);
    if ('calls_since_mark' in k) {
      const n = x.count.calls - (x.count.mark || 0);
      if (n > k.calls_since_mark) fails.push(k.at + ' ' + k.seat + ': plugin touched badges ' + n + ' times while nothing changed');
    }
    if (k.reason === null) { if (b) fails.push(k.at + ' ' + k.seat + ': lit but should not be (' + b.title + ')'); continue; }
    if (k.reason === undefined) continue;
    if (!b) { fails.push(k.at + ' ' + k.seat + ': not lit, want ' + k.reason); continue; }
    if (!b.title.includes(REASON[k.reason])) fails.push(k.at + ' ' + k.seat + ': title "' + b.title + '" does not say ' + REASON[k.reason]);
    if (k.minutes && !b.title.includes(String(k.minutes))) fails.push(k.at + ' ' + k.seat + ': title "' + b.title + '" does not say how long (' + k.minutes + ')');
  }
  if (typeof un === 'function') un();
  x.kill();
  return { fails, log: x.log, count: x.count, clock: c };
}

module.exports = { MIN, iso, clock, ctx, noTimers, REASON, replay };
