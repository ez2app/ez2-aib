// 拿一支卡住提醒外掛跑全部情境(aeb5c 12-16 測試座)。
//   node apps/web/test/testbed/run-stuck.cjs <外掛檔.js>
// 每個情境在新的 vm 裡載一次外掛(情境之間不共用狀態)。全域沒有 setInterval / setTimeout / requestAnimationFrame(一叫就紅);
// Date.now() / new Date() 回假時鐘的時間，但每讀一次記一筆，重播照記數判紅(時間只能從 ctx.minute 的 now 來)。
// 外掛怎麼交出來都認:window.r40badge.reg(plug)、window.__r40Stuck、window.__aibPlugin、module.exports。
// 每個情境印一行「test stuck::<名字> ... ok / FAILED」。
'use strict';
const fs = require('fs');
const path = require('path');
const vm = require('vm');
const T = require('./testbed.cjs');

function load(file, env) {
  const src = fs.readFileSync(file, 'utf8');
  const m = { exports: {} }, got = [];
  const win = { r40badge: { reg: (p) => got.push(p) } };
  const g = { module: m, exports: m.exports, window: win, console, Promise, Math, JSON, Number, String, Array, Object, Map, Set, Error, isFinite,
    setInterval: T.noTimers.setInterval, setTimeout: T.noTimers.setTimeout, requestAnimationFrame: T.noTimers.requestAnimationFrame,
    Date: T.fakeDate(env) };
  vm.createContext(g);
  vm.runInContext(src, g, { filename: file });
  const p = got[0] || win.__r40Stuck || win.__aibPlugin || (m.exports && m.exports.mount ? m.exports : null);
  if (!p || typeof p.mount !== 'function') throw new Error('no mount in ' + file);
  return p;
}
async function runAll(file, only) {
  const doc = JSON.parse(fs.readFileSync(path.join(__dirname, '../fixtures/testbed/stuck-scenarios.json'), 'utf8'));
  const out = [];
  for (const sc of doc.scenarios) {
    if (only && !only.includes(sc.name)) continue;
    let fails;
    try {
      const env = { clockReads: 0, now: () => { throw new Error('testbed: clock read before the scenario started'); } };
      fails = (await T.replay(sc, load(file, env), { env })).fails;
    } catch (e) { fails = ['threw: ' + (e && e.message)]; }
    out.push({ name: sc.name, fails });
  }
  return out;
}
module.exports = { load, runAll };
if (require.main === module) {
  const file = process.argv[2];
  if (!file) { console.error('usage: run-stuck.cjs <plugin.js>'); process.exit(2); }
  runAll(path.resolve(file)).then((rs) => {
    let bad = 0;
    for (const r of rs) {
      console.log('test stuck::' + r.name + ' ... ' + (r.fails.length ? 'FAILED' : 'ok'));
      for (const f of r.fails) console.log('  ' + f);
      bad += r.fails.length ? 1 : 0;
    }
    console.log(bad ? 'stuck: ' + bad + ' FAILED' : 'stuck: all ok (' + rs.length + ')');
    process.exit(bad || !rs.length ? 1 : 0);
  }, (e) => { console.error(e); process.exit(1); });
}
