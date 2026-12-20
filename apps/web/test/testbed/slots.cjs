// 測試座:自訂格子(DESIGN-r40-ai-slots-9ad07-1216)的重播(aeb5c 12-16)。
//   node apps/web/test/testbed/slots.cjs <實作檔.js>
// 實作檔交出 {create} 的方式都認:module.exports、window.__r40Slots._t、window.__r40Slots。
// 每個情境開一個新的 vm,給它假的 setTimeout / clearTimeout(3 秒門檻用)與不准讀的 Date.now(要時間就用計時器);
// 每個情境印一行「test slots::<名字> ... ok / FAILED」。情境沒有檢查點 ⇒ 丟例外，不准空情境算綠。
'use strict';
const fs = require('fs');
const path = require('path');
const vm = require('vm');
const T = require('./testbed.cjs');

function load(file, env) {
  const src = fs.readFileSync(file, 'utf8');
  const m = { exports: {} }, win = {};
  const g = { module: m, exports: m.exports, window: win, console, Promise, Math, JSON, Number, String, Array, Object, Map, Set, Error, isFinite,
    setTimeout: (f, ms) => env.clock.setTimeout(f, ms), clearTimeout: (id) => env.clock.clearTimeout(id),
    setInterval: T.noTimers.setInterval, requestAnimationFrame: T.noTimers.requestAnimationFrame, Date: T.fakeDate(env) };
  vm.createContext(g);
  vm.runInContext(src, g, { filename: file });
  const cands = [m.exports, win.__r40Slots && win.__r40Slots._t, win.__r40Slots];
  const p = cands.find((x) => x && typeof x.create === 'function');
  if (!p) throw new Error('no create() in ' + file);
  return p;
}

const same = (a, b) => JSON.stringify([...a].sort()) === JSON.stringify([...b].sort());
function check(v, k, at, prefs) {
  const f = [], cell = (c) => (v.cells && v.cells[c]) || { seats: [], shadows: [] };
  const where = (s) => Object.keys(v.cells || {}).filter((c) => cell(c).seats.includes(s));
  for (const [s, c] of Object.entries(Object.assign({}, k.in, k.also_in))) if (!cell(c).seats.includes(s)) f.push(at + ' ' + s + ' not in ' + c + ' (in ' + JSON.stringify(where(s)) + ')');
  for (const [s, c] of Object.entries(k.not_in || {})) if (cell(c).seats.includes(s)) f.push(at + ' ' + s + ' should not be in ' + c);
  for (const [s, w] of Object.entries(k.shadow || {})) {
    const sh = cell(w.home).shadows.find((x) => x.seat === s);
    if (!sh) f.push(at + ' no shadow of ' + s + ' at home ' + w.home);
    else if (!!sh.alert !== w.alert) f.push(at + ' shadow of ' + s + ' alert ' + !!sh.alert + ', want ' + w.alert);
  }
  for (const s of k.no_shadow || []) for (const c of Object.keys(v.cells || {})) if (cell(c).shadows.some((x) => x.seat === s)) f.push(at + ' shadow of ' + s + ' left in ' + c);
  if (k.first && (v.order || [])[0] !== k.first) f.push(at + ' first is ' + (v.order || [])[0] + ', want ' + k.first);
  for (const c of k.order_has || []) if (!(v.order || []).includes(c)) f.push(at + ' ' + c + ' not drawn');
  for (const c of k.order_lacks || []) if ((v.order || []).includes(c)) f.push(at + ' ' + c + ' drawn but should not be');
  // 在動 = 畫的是會動的那份(icon 'anim');有圖示、畫在畫面上的格子一定要說用哪一份,不該動的一律靜止版(still)
  const anim = (v.order || []).filter((c) => cell(c).icon === 'anim');
  for (const sl of (prefs && prefs.slots) || []) if (sl.icon && (v.order || []).includes(sl.id) && !['anim', 'still'].includes(cell(sl.id).icon)) f.push(at + ' ' + sl.id + ' does not say which icon it draws (anim / still): ' + cell(sl.id).icon);
  if ('animating_count' in k && anim.length !== k.animating_count) f.push(at + ' ' + anim.length + ' slots animating, want ' + k.animating_count);
  if (anim.length > 3) f.push(at + ' more than 3 slots animating: ' + JSON.stringify(anim));
  if (k.animating && !same(anim, k.animating)) f.push(at + ' animating ' + JSON.stringify(anim) + ', want ' + JSON.stringify(k.animating));
  for (const [c, w] of Object.entries(k.icons || {})) if (cell(c).icon !== w) f.push(at + ' ' + c + ' draws icon ' + cell(c).icon + ', want ' + w);
  if (k.add && v.add !== k.add) f.push(at + ' add says ' + v.add + ', want ' + k.add);
  return f;
}

async function replay(sc, file) {
  if (!sc || !Array.isArray(sc.checks) || !sc.checks.length) throw new Error('testbed: scenario ' + (sc && sc.name) + ' has no checks');
  const clock = T.clock('2026-12-16T02:00:00Z');
  const env = { clockReads: 0, now: clock.now, clock };
  const p = load(file, env);
  const inst = p.create({ prefs: sc.prefs ? JSON.parse(JSON.stringify(sc.prefs)) : null, reduced: !!sc.reduced, hidden: !!sc.hidden,
    setTimeout: clock.setTimeout.bind(clock), clearTimeout: clock.clearTimeout.bind(clock) });
  const ev = [];
  for (const s of sc.steps || []) ev.push({ t: clock.t0 + Math.round(s.at * 1000), k: 0, s });
  for (const c of sc.checks) ev.push({ t: clock.t0 + Math.round(c.at * 1000), k: 1, s: c });
  ev.sort((a, b) => a.t - b.t || a.k - b.k);
  const fails = [];
  let cur = sc.prefs;
  for (const e of ev) {
    clock.advanceTo(e.t);
    const s = e.s;
    if (e.k === 0) {
      if (s.seat) inst.state(s.seat, s.st);
      if ('prefs' in s) cur = s.prefs;
      if ('prefs' in s) inst.prefs(s.prefs ? JSON.parse(JSON.stringify(s.prefs)) : null);
      if ('hover' in s) inst.hover(s.hover);
      if ('reduced' in s) inst.setReduced(s.reduced);
      if ('hidden' in s) inst.setHidden(s.hidden);
      continue;
    }
    fails.push(...check(inst.view(), s, s.at + 's', cur));
  }
  if (env.clockReads) fails.push('read the system clock ' + env.clockReads + ' times; time comes from the timers');
  return fails;
}

async function runAll(file, only) {
  const doc = JSON.parse(fs.readFileSync(path.join(__dirname, '../fixtures/testbed/slots-scenarios.json'), 'utf8'));
  const out = [];
  for (const sc of doc.scenarios) {
    if (only && !only.includes(sc.name)) continue;
    let fails; try { fails = await replay(sc, file); } catch (e) { fails = ['threw: ' + (e && e.message)]; }
    out.push({ name: sc.name, fails });
  }
  return out;
}
module.exports = { load, check, replay, runAll };
if (require.main === module) {
  const file = process.argv[2];
  if (!file) { console.error('usage: slots.cjs <file.js>'); process.exit(2); }
  runAll(path.resolve(file)).then((rs) => {
    let bad = 0;
    for (const r of rs) { console.log('test slots::' + r.name + ' ... ' + (r.fails.length ? 'FAILED' : 'ok')); for (const f of r.fails) console.log('  ' + f); bad += r.fails.length ? 1 : 0; }
    console.log(bad ? 'slots: ' + bad + ' FAILED' : 'slots: all ok (' + rs.length + ')');
    process.exit(bad || !rs.length ? 1 : 0);
  }, (e) => { console.error(e); process.exit(1); });
}
