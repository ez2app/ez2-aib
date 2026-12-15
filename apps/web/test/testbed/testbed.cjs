// 測試座(aeb5c 12-16,COUNCIL-r40-chat-next6 開工前第 5 項):假時鐘、可重播的席狀態 / 對話、外掛的假 ctx。
// 不開埠、不開瀏覽器、不讀系統時鐘。給第一方外掛(stuck-alert、delivery-card…)在 node 裡跑「過了 21 分鐘」「撞上限」這類
// 平常要等真的發生才看得到的情況。seat.watch@1 欄位照 18992 12-16 對齊的 Fact(seat_watch.rs,921218b116);
// ctx 形狀照真的外框 r40-badge.js(b58db 85609cc11)。
//
//   const T = require('./testbed.cjs');
//   const r = await T.replay(scenario, plugin, { env });   // plugin = {mount}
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
  const T = new Map(); T.seq = 0;
  const fire = () => { for (const cb of [...subs]) { st.ticks++; cb(st.now); } };
  return {
    t0,
    now: () => st.now,
    iso: () => iso(st.now),
    get hidden() { return st.hidden; },
    get ticks() { return st.ticks; },
    get ticksHidden() { return st.ticksHidden; },
    // 走到 ms(絕對時間);途中每個整分叫一次分鐘計時，到期的假計時器照時間先後叫(同一刻先計時器、再分鐘)
    advanceTo(ms) {
      if (ms < st.now) throw new Error('testbed: time goes forward only');
      let next = Math.floor(st.now / MIN) * MIN + MIN;
      for (;;) {
        const t = [...T.values()].sort((a, b) => a.at - b.at || a.id - b.id)[0];
        const tAt = t && t.at <= ms ? t.at : Infinity, mAt = next <= ms ? next : Infinity;
        if (tAt === Infinity && mAt === Infinity) break;
        if (tAt <= mAt) { st.now = Math.max(st.now, tAt); T.delete(t.id); t.f(); continue; }
        st.now = next; if (!st.hidden) fire(); else st.ticksHidden++; next += MIN;
      }
      st.now = ms;
    },
    // 假的 setTimeout / clearTimeout(給允許用計時器的頁面程式，例如自訂格子的 3 秒門檻;外掛不給)
    setTimeout(f, ms) { const id = ++T.seq; T.set(id, { id, at: st.now + Math.max(0, Number(ms) || 0), f }); return id; },
    clearTimeout(id) { T.delete(id); },
    pending: () => T.size,
    advance(ms) { this.advanceTo(st.now + ms); },
    setHidden(h) { const was = st.hidden; st.hidden = !!h; if (was && !st.hidden) fire(); },
    minute(cb) { subs.add(cb); return () => subs.delete(cb); },
    subs: () => subs.size,
  };
}

// 外掛拿到的假 ctx。形狀照真的外框 apps/web/dist/r40/widgets/r40-badge.js 的 makeCtx(b58db 85609cc11),不是只照規格:
//   mount(ctx) 同步回 off;subscribe('seat.watch@1', cb) 的 cb 收 (Map seat_id→fact, err),讀到之後先叫一次;
//   read('seat.watch@1') → Map、read('hosts@1') → 陣列;minute(cb) 登記時(分頁顯示中)先叫一次 cb(now);
//   settings.get() → Promise(values);badge.set / clear / all(all = 每個頭像一個,null 收掉)。
// calls 是外掛叫角標幾次，changes 是角標真的變了幾次(外框只在變了才碰 DOM)。
function ctx(opt) {
  const c = opt.clock, subs = new Set(), badges = new Map(), log = [];
  const count = { calls: 0, changes: 0, reads: 0 };
  const W = { facts: new Map(), err: null, known: false };
  let hosts = opt.hosts || [], dead = false;
  const data = opt.data || ['seat.watch@1', 'hosts@1'];
  const key = (b) => (b ? b.level + '|' + b.glyph + '|' + b.title : '');
  const put = (seat, nb) => {
    if (key(badges.get(seat)) !== key(nb)) { count.changes++; log.push([c.iso(), seat, nb ? nb.title : null]); }
    if (nb) badges.set(seat, nb); else badges.delete(seat);
  };
  const clean = (b) => {
    if (!b || !['info', 'warn', 'alert'].includes(b.level) || typeof b.title !== 'string') throw new Error('testbed: bad badge ' + JSON.stringify(b));
    return { level: b.level, glyph: String(b.glyph == null ? '' : b.glyph), title: [...b.title].slice(0, 80).join('') };
  };
  const copy = () => new Map([...W.facts].map(([k, f]) => [k, JSON.parse(JSON.stringify(f))]));
  const api = {
    lang: opt.lang || 'zh-TW',
    get visible() { return !dead && !c.hidden; },
    minute(cb) { if (dead) return () => {}; const off = c.minute(cb); if (!c.hidden) cb(c.now()); return off; },
    read(name) {
      count.reads++;
      if (dead || !data.includes(name)) return Promise.reject(Object.assign(new Error('not_declared'), { code: 'not_declared' }));
      if (name === 'hosts@1') return Promise.resolve(JSON.parse(JSON.stringify(hosts)));
      if (name === 'seat.watch@1') return Promise.resolve(copy());
      return Promise.reject(Object.assign(new Error('not_declared'), { code: 'not_declared' }));
    },
    subscribe(name, cb) {
      if (dead || !data.includes(name) || name !== 'seat.watch@1') return () => {};
      subs.add(cb);
      if (W.known) cb(copy(), W.err);
      return () => subs.delete(cb);
    },
    settings: { get: () => (dead ? Promise.reject(new Error('unmounted')) : Promise.resolve(JSON.parse(JSON.stringify(opt.settings || {})))) },
    badge: {
      set(seat, b) { if (dead || !seat) return; count.calls++; put(String(seat), clean(b)); },
      clear(seat) { if (dead || !seat) return; count.calls++; put(String(seat), null); },
      all(b) { if (dead) return; count.calls++; put('*', b ? clean(b) : null); },
    },
  };
  return {
    api, badges, log, count,
    // 外框讀到一份(或讀不到:err = {code:'unreadable', status})⇒ 告訴每個訂閱者
    load(seats, err) { W.facts = new Map(); if (!err) for (const f of seats) W.facts.set(String(f.seat_id), f); W.err = err || null; W.known = true; this.emit(); },
    // 串流來一則:fact 或 {seat_id, gone:true}
    feed(f) { if (f.gone) W.facts.delete(String(f.seat_id)); else W.facts.set(String(f.seat_id), f); this.emit(); },
    emit() { for (const cb of [...subs]) cb(copy(), W.err); },
    setHosts(h) { hosts = h; },
    kill() { dead = true; },
  };
}

// 外掛不准自己開計時器、不准讀系統時鐘(規格 §2.3):給外掛當全域。計時器一叫就丟例外;
// Date.now() / new Date() 不丟(外掛會壞在別的地方，看不出原因),改回假時鐘的時間，並記一筆 clockReads,重播照記數判紅。
const noTimers = {
  setInterval() { throw new Error('testbed: plugin opened its own setInterval'); },
  setTimeout() { throw new Error('testbed: plugin opened its own setTimeout'); },
  requestAnimationFrame() { throw new Error('testbed: plugin opened its own requestAnimationFrame'); },
};
function fakeDate(env) {
  const R = Date;
  function D(...a) { if (!new.target) { env.clockReads++; return new R(env.now()).toString(); } if (!a.length) { env.clockReads++; return new R(env.now()); } return new R(...a); }
  D.now = () => { env.clockReads++; return env.now(); };
  D.parse = R.parse; D.UTC = R.UTC; D.prototype = R.prototype;
  return D;
}

// 卡住提醒四種原因的白話(DESIGN-r40-chat-next6 §2);title 要含這幾個字才算說了原因
const REASON = { limit: '額度上限', reply: '等別席回覆', quiet: '沒有輸出', start: '開不起來', unreadable: '讀不到', waiting: '不算卡住' };
// 在等測試機 / 收據:COUNCIL 條件 B「不算卡住，要寫明在等什麼」⇒ 只准 info 級、寫「不算卡住」,不准 warn / alert
const LEVEL = { waiting: 'info', unreadable: 'info' };

// 重播一個情境。情境檔:{name, start, settings, hosts:[...], seats:[fact],
//   steps:[{at:"mm:ss", fact | gone | hidden | unreadable:<status> | readable:true | mark:"calls"}],
//   checks:[{at, seat | all:true, reason|null, minutes?, calls_since_mark?}]}
// 同一刻先套 steps 再核 checks。plugin = {mount};env 給 fakeDate 用。回 {fails, log, count, clock}
async function replay(sc, plugin, opt) {
  if (!sc || !Array.isArray(sc.checks) || !sc.checks.length) throw new Error('testbed: scenario ' + (sc && sc.name) + ' has no checks');
  const o = opt || {};
  const c = clock(sc.start);
  if (o.env) o.env.now = c.now;
  const at = (s) => { const m = /^(\d+):([0-5]\d)$/.exec(s); if (!m) throw new Error('testbed: bad at ' + s); return c.t0 + (+m[1] * 60 + +m[2]) * 1000; };
  const seats = JSON.parse(JSON.stringify(sc.seats || []));
  const x = ctx({ clock: c, lang: o.lang, settings: sc.settings, hosts: sc.hosts || [] });
  const un = plugin.mount.length >= 2 ? plugin.mount(o.el || {}, x.api) : plugin.mount(x.api);
  const settle = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setImmediate(r)); };
  if (sc.start_unreadable) x.load([], { code: 'unreadable', status: sc.start_unreadable }); else x.load(seats);
  await settle();
  const fails = [];
  const events = [];
  for (const s of sc.steps || []) events.push({ t: at(s.at), k: 0, s });
  for (const k of sc.checks) events.push({ t: at(k.at), k: 1, s: k });
  events.sort((a, b) => a.t - b.t || a.k - b.k);
  for (const e of events) {
    c.advanceTo(e.t);
    await settle();
    if (e.k === 0) {
      const s = e.s;
      if ('hidden' in s) c.setHidden(s.hidden);
      if (s.fact) { const i = seats.findIndex((f) => f.seat_id === s.fact.seat_id); if (i >= 0) seats[i] = s.fact; else seats.push(s.fact); x.feed(s.fact); }
      if (s.gone) { const i = seats.findIndex((f) => f.seat_id === s.gone); if (i >= 0) seats.splice(i, 1); x.feed({ seat_id: s.gone, gone: true }); }
      if (s.unreadable) x.load([], { code: 'unreadable', status: s.unreadable });
      if (s.readable) x.load(seats);
      if (s.mark === 'calls') x.count.mark = x.count.calls;
      await settle();
      continue;
    }
    const k = e.s, who = k.all ? 'every avatar' : k.seat;
    // 一個頭像實際看到的:all 開著時是那一個，否則是它自己的
    const b = x.badges.get('*') || (k.all ? undefined : x.badges.get(k.seat));
    if ('calls_since_mark' in k) {
      const n = x.count.calls - (x.count.mark || 0);
      if (n > k.calls_since_mark) fails.push(k.at + ' ' + who + ': plugin touched badges ' + n + ' times while nothing changed');
    }
    if (k.reason === null) { if (b) fails.push(k.at + ' ' + who + ': lit but should not be (' + b.title + ')'); continue; }
    if (k.reason === undefined) continue;
    if (!b) { fails.push(k.at + ' ' + who + ': not lit, want ' + k.reason); continue; }
    if (LEVEL[k.reason] && b.level !== LEVEL[k.reason]) fails.push(k.at + ' ' + who + ': level ' + b.level + ', want ' + LEVEL[k.reason]);
    if (!b.title.includes(REASON[k.reason])) fails.push(k.at + ' ' + who + ': title "' + b.title + '" does not say ' + REASON[k.reason]);
    if (k.minutes && !b.title.includes(String(k.minutes))) fails.push(k.at + ' ' + who + ': title "' + b.title + '" does not say how long (' + k.minutes + ')');
  }
  if (o.env && o.env.clockReads) fails.push('plugin read the system clock ' + o.env.clockReads + ' times; time must come from the minute callback now');
  if (typeof un === 'function') un();
  x.kill();
  return { fails, log: x.log, count: x.count, clock: c };
}

module.exports = { MIN, iso, clock, ctx, noTimers, fakeDate, REASON, replay };
