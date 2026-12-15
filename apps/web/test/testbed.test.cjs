// aeb5c 12-16:測試座自己的測試(COUNCIL-r40-chat-next6 開工前第 5 項)。只讀檔，不開埠、不開瀏覽器、不讀系統時鐘。
// 跑法:node apps/web/test/testbed.test.cjs(crates/aibd/tests/page_lamp.rs 會跑它)。
// 證三件事:假時鐘照規格走(整分叫一次、藏起來就停、顯示補叫);情境檔前後一致(參考答案全過);
// 重播抓得到壞外掛(不亮、門檻內就亮、撞上限沒亮、沒有原因字、在等畫成警告、讀不到畫成沒卡住、閒置也一直叫、自己開計時器、讀系統時鐘)——重播自己不會假綠。
// 每條印「test testbed::<名字> ... ok / FAILED」,刀(crates/aibd/knives/knives-r40-lamp.sh TB*)照名字認。
'use strict';
const fs = require('fs');
const path = require('path');
const os = require('os');
const T = require('./testbed/testbed.cjs');
const R = require('./testbed/run-stuck.cjs');

const REF = path.join(__dirname, 'testbed/ref-stuck.js');
const REF_SRC = fs.readFileSync(REF, 'utf8');
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'aib-testbed-'));
let bad = 0;
const jobs = [];
function test(name, f) {
  jobs.push(async () => {
    try { await f(); console.log('test testbed::' + name + ' ... ok'); }
    catch (e) { bad++; console.log('test testbed::' + name + ' ... FAILED'); console.log('  ' + (e && e.message)); }
  });
}
const eq = (a, b, why) => { if (a !== b) throw new Error(why + ': got ' + JSON.stringify(a) + ', want ' + JSON.stringify(b)); };
// 參考答案改一處 ⇒ 一支壞外掛;回傳每個情境的結果
let nMut = 0;
async function mutant(from, to) {
  if (REF_SRC.split(from).length !== 2) throw new Error('mutant anchor not found once: ' + from);
  const f = path.join(tmp, 'm' + (++nMut) + '.js');
  fs.writeFileSync(f, REF_SRC.replace(from, to));
  return R.runAll(f);
}
const failed = (rs) => rs.filter((r) => r.fails.length).map((r) => r.name);
const has = (rs, n) => { if (!failed(rs).includes(n)) throw new Error(n + ' did not catch it; failed: ' + JSON.stringify(failed(rs))); };

test('the_minute_ticks_once_a_whole_minute_and_stops_while_hidden', () => {
  const c = T.clock('2026-12-16T01:00:30Z'), got = [];
  c.minute((t) => got.push(T.iso(t)));
  c.advance(29999); eq(got.length, 0, 'no tick before the whole minute');
  c.advance(1); eq(got.join(), '2026-12-16T01:01:00Z', 'tick at the whole minute');
  c.advance(3 * T.MIN); eq(got.length, 4, 'one a minute');
  c.setHidden(true); c.advance(10 * T.MIN); eq(got.length, 4, 'none while hidden'); eq(c.ticksHidden, 10, 'counted as skipped');
  c.setHidden(false); eq(got.length, 5, 'one catch-up when shown'); eq(got[4], '2026-12-16T01:14:00Z', 'at the time it is shown');
  let threw = false; try { c.advanceTo(c.t0); } catch (e) { threw = true; } eq(threw, true, 'time never goes back');
});
test('every_scenario_has_checks_and_the_reference_passes_them_all', async () => {
  const doc = JSON.parse(fs.readFileSync(path.join(__dirname, 'fixtures/testbed/stuck-scenarios.json'), 'utf8'));
  if (doc.scenarios.length < 14) throw new Error('scenarios went missing: ' + doc.scenarios.length);
  for (const sc of doc.scenarios) if (!sc.checks.length) throw new Error(sc.name + ' has no checks');
  const rs = await R.runAll(REF);
  eq(rs.length, doc.scenarios.length, 'every scenario ran');
  eq(JSON.stringify(failed(rs)), '[]', 'reference');
  let threw = false; try { await T.replay({ name: 'empty', start: '2026-12-16T01:00:00Z', checks: [] }, { mount: () => () => {} }); } catch (e) { threw = /has no checks/.test(e.message); }
  eq(threw, true, 'a scenario with no checks is refused, not green');
});
test('a_plugin_that_never_lights_is_caught', async () => {
  const rs = await mutant('if (b) ctx.badge.set(id, b); else ctx.badge.clear(id);', 'ctx.badge.clear(id);');
  for (const n of ['s1_quiet_lights_after_the_threshold_with_how_long', 's3_waiting_for_another_seat', 's4_limit_lights_at_once', 's5_start_failed']) has(rs, n);
});
test('a_plugin_lit_inside_the_threshold_is_caught', async () => {
  has(await mutant('m >= mins ? { level: \'warn\', glyph: \'…\', title: m + \' 分鐘沒有輸出\' }', 'm >= mins - 2 ? { level: \'warn\', glyph: \'…\', title: m + \' 分鐘沒有輸出\' }'), 's1_quiet_lights_after_the_threshold_with_how_long');
  has(await mutant('Math.round(Number(s && s.minutes))', 'Math.round(Number(undefined))'), 's2_threshold_comes_from_settings');
});
test('a_plugin_that_misses_the_limit_is_caught', async () => {
  has(await mutant("if (f.limit_at) return { level: 'alert', glyph: '⚡', title: '撞到額度上限' };", ''), 's4_limit_lights_at_once');
});
test('a_badge_without_its_reason_or_how_long_is_caught', async () => {
  has(await mutant("title: m + ' 分鐘沒有輸出' }", "title: '卡住了' }"), 's1_quiet_lights_after_the_threshold_with_how_long');
  // 有分鐘數、原因字錯(只靠分鐘數那一道擋不到)
  has(await mutant("title: m + ' 分鐘沒有輸出' }", "title: m + ' 分鐘卡住' }"), 's1_quiet_lights_after_the_threshold_with_how_long');
  has(await mutant("title: '撞到額度上限' }", "title: '帳號有狀況' }"), 's4_limit_lights_at_once');
  has(await mutant("title: '等別席回覆 ' + m + ' 分鐘' }", "title: '等別席回覆' }"), 's3_waiting_for_another_seat');
});
test('waiting_for_a_machine_or_a_receipt_lit_is_caught', async () => {
  has(await mutant("if (f.in_turn && f.receipt_in_flight) return", "if (false) return"), 's7_waiting_for_a_receipt_is_not_stuck');
  const rs = await mutant('if (f.in_turn && h) return', 'if (false && h) return');
  has(rs, 's6_waiting_for_a_test_machine_is_not_stuck'); has(rs, 's12_queued_first_for_a_test_machine_is_not_stuck');
  // 在等，卻畫成警告級(不是 info)
  has(await mutant("return { level: 'info', glyph: '⏳', title: '在等收據，不算卡住' };", "return { level: 'warn', glyph: '⏳', title: '在等收據，不算卡住' };"), 's7_waiting_for_a_receipt_is_not_stuck');
});
test('a_plugin_that_touches_badges_while_idle_is_caught', async () => {
  has(await mutant("if ((shown.get(id) || '') === k) return;", ''), 's10_idle_and_lit_touches_nothing');
});
test('a_gone_seat_left_lit_is_caught', async () => {
  has(await mutant('new Set([...facts.keys(), ...shown.keys()])', 'new Set([...facts.keys()])'), 's9_gone_clears_the_badge');
});
test('a_plugin_that_shows_unreadable_as_not_stuck_is_caught', async () => {
  const rs = await mutant("ctx.badge.all(err ? { level: 'info', glyph: '?', title: '卡住提醒讀不到資料' } : null);", '');
  has(rs, 's13_unreadable_marks_every_avatar_then_clears'); has(rs, 's14_unreadable_from_the_start');
});
test('own_timers_and_the_system_clock_are_refused', async () => {
  for (const [from, to] of [['ctx.minute((t) => { now = t; all(); });', 'setInterval(() => all(), 60000);'], ['ctx.minute((t) => { now = t; all(); });', 'ctx.minute(() => { now = Date.now(); all(); });']]) {
    const rs = await mutant(from, to);
    if (rs.every((r) => !r.fails.length)) throw new Error('not caught: ' + to);
    if (!rs.some((r) => r.fails.some((f) => /setInterval|system clock/.test(f)))) throw new Error('caught for another reason: ' + JSON.stringify(rs[0].fails));
  }
});

(async () => {
  for (const j of jobs) await j();
  fs.rmSync(tmp, { recursive: true, force: true });
  console.log(bad ? 'testbed: ' + bad + ' FAILED' : 'testbed: all ok');
  process.exit(bad ? 1 : 0);
})();
