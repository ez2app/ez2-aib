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

// ---- 自訂格子(DESIGN-r40-ai-slots):情境前後一致 + 重播抓得到壞實作 ----
const SL = require('./testbed/slots.cjs');
const SREF = path.join(__dirname, 'testbed/ref-slots.js'), SREF_SRC = fs.readFileSync(SREF, 'utf8');
// from / to 可以是陣列(一次改幾處:兩道一樣的守門要一起拿掉，不然是等價變種，咬不到)
async function slMutant(from, to) {
  let src = SREF_SRC;
  [].concat(from).forEach((x, i) => { if (src.split(x).length !== 2) throw new Error('slots mutant anchor not found once: ' + x); src = src.replace(x, [].concat(to)[i]); });
  const f = path.join(tmp, 's' + (++nMut) + '.js'); fs.writeFileSync(f, src); return SL.runAll(f);
}
test('every_slot_scenario_has_checks_and_the_reference_passes_them_all', async () => {
  const doc = JSON.parse(fs.readFileSync(path.join(__dirname, 'fixtures/testbed/slots-scenarios.json'), 'utf8'));
  if (doc.scenarios.length < 11) throw new Error('slot scenarios went missing: ' + doc.scenarios.length);
  for (const sc of doc.scenarios) if (!sc.checks.length) throw new Error(sc.name + ' has no checks');
  const rs = await SL.runAll(SREF);
  eq(rs.length, doc.scenarios.length, 'every slot scenario ran');
  eq(JSON.stringify(failed(rs)), '[]', 'reference');
});
test('a_slot_implementation_that_breaks_a_rule_is_caught', async () => {
  const cases = [
    ['const WAIT_MS = 3000;', 'const WAIT_MS = 2000;', 'sl1_three_second_threshold'],
    ['const WAIT_MS = 3000;', 'const WAIT_MS = 3500;', 'sl1_three_second_threshold'],
    // 換狀態不重算:舊的計時器不取消、到期也不核狀態還一樣(兩道都拿掉)
    [["      if (tm.has(seat)) { o.clearTimeout(tm.get(seat)); tm.delete(seat); }", 'if (st.get(seat) === key) out.set(seat, key);'], ['', 'out.set(seat, st.get(seat));'], 'sl2_a_short_flicker_never_moves'],
    ["      if (key === 'idle') { out.delete(seat); return; }", "      if (key === 'idle') return;", 'sl3_done_goes_home'],
    ["      const order = ['you', ...want]", "      const order = [...(prefs && prefs.order ? [] : ['you']), ...want, ...(prefs && prefs.order ? ['you'] : [])]", 'sl4_waiting_for_you_is_always_first'],
    ["        cell(home).shadows.push({ seat, alert: moved === 'you' });", "        cell(home).shadows.push({ seat, alert: false });", 'sl4_waiting_for_you_is_always_first'],
    ['return id && slotOf(id) ? id : null;', 'return id || null;', 'sl5_a_deleted_slot_leaves_its_ai_homeless'],
    ["        if (stay) { cell(home).seats.push(seat); if (moved === 'you') cell('you').seats.push(seat); continue; }", '', 'sl6_stay_home_while_working'],
    ["        if (stay) { cell(home).seats.push(seat); if (moved === 'you') cell('you').seats.push(seat); continue; }", "        if (stay) { cell(home).seats.push(seat); continue; }", 'sl6_stay_home_while_working'],
    ['if (on && animating.length < 3) animating.push(k);', 'if (on) animating.push(k);', 'sl7_at_most_three_slots_move'],
    ['if (!reduced && !hidden) for (const k of (order', 'if (!hidden) for (const k of (order', 'sl8_reduced_motion_and_hidden_stop_all'],
    ['if (!reduced && !hidden) for (const k of (order', 'if (!reduced) for (const k of (order', 'sl8_reduced_motion_and_hidden_stop_all'],
    ["const m = s.anim || 'hover';", "const m = s.anim || 'always';", 'sl9_default_moves_only_on_hover'],
    ["(m === 'busy' && [...st.keys()].some((x) => homeOf(x) === k && st.get(x) !== 'idle'))", "(m === 'busy')", 'sl10_moves_while_its_ai_works'],
    // busy 看的是現在站在這格的 AI(做事搬走了就不動)
    ["(m === 'busy' && [...st.keys()].some((x) => homeOf(x) === k && st.get(x) !== 'idle'))", "(m === 'busy' && cells[k].seats.some((x) => st.get(x) !== 'idle'))", 'sl14_work_counts_the_ais_whose_home_it_is'],
    // 滑過的那格不先算(只由左到右)
    ["for (const k of (order.includes(hover) ? [hover, ...order.filter((x) => x !== hover)] : order)) {", "for (const k of order) {", 'sl15_the_hovered_slot_moves_first'],
    ["add: prefs ? 'ok' : 'unsupported'", "add: 'ok'", 'sl11_old_aibd_draws_no_custom_slot'],
    // 沒有家的 AI 也被 3 秒門檻擋住(預設排法被改;只有「該在哪一格」這道核得到)
    ['        if (!home) { cell(key).seats.push(seat); continue; }', "        if (!home) { cell(moved || 'idle').seats.push(seat); continue; }", 'sl11_old_aibd_draws_no_custom_slot'],
    // 舊 aibd(沒有 ai_slots)當成「有、但是空的」
    ['let prefs = o.prefs, reduced', 'let prefs = o.prefs || { slots: [], order: [], home: {} }, reduced', 'sl11_old_aibd_draws_no_custom_slot'],
    // 不該動時沒換靜止版(只畫會動那份、不說用哪份)
    ["cells[k].icon = animating.includes(k) ? 'anim' : 'still';", "if (animating.includes(k)) cells[k].icon = 'anim';", 'sl12_the_still_icon_whenever_it_should_not_move'],
    // 第 4 格以上、藏起來、減少動態時畫成會動那份
    ["cells[k].icon = animating.includes(k) ? 'anim' : 'still';", "cells[k].icon = 'anim';", 'sl12_the_still_icon_whenever_it_should_not_move'],
    // 只有 always 的格子才換靜止版,busy 的格子不動時什麼都不說(只有「每格要說畫哪份」這道核得到)
    ["cells[k].icon = animating.includes(k) ? 'anim' : 'still';", "cells[k].icon = animating.includes(k) ? 'anim' : s.anim === 'always' ? 'still' : undefined;", 'sl10_moves_while_its_ai_works'],
  ];
  for (const [a, b, n] of cases) has(await slMutant(a, b), n);
  // 自己讀系統時鐘(不等計時器)也抓
  const rs = await slMutant("      tm.set(seat, o.setTimeout(", "      Date.now(); tm.set(seat, o.setTimeout(");
  if (!rs.some((r) => r.fails.some((f) => /system clock/.test(f)))) throw new Error('clock read not caught');
});

// ---- SVG 圖示：挑毛病的不漏、不誤殺;判法不放過假清洗 ----
const SV = require('./testbed/svg-check.cjs');
test('every_bad_icon_has_a_problem_and_no_good_icon_has_one', () => {
  const c = SV.corpus();
  if (c.bad.length < 30 || c.good.length < 4) throw new Error('svg corpus went missing');
  for (const b of c.bad) if (!SV.problems(b.svg).length) throw new Error('no problem found in bad icon ' + b.name);
  for (const g of c.good) { const p = SV.problems(g.svg); if (p.length) throw new Error('good icon ' + g.name + ' flagged: ' + p.join(', ')); }
});
// 測試用的靜止版:拿掉 SMIL 元素與 @keyframes / animation(只給這裡造「對的清洗器」,不是產品)
const stillOf = (x) => x.replace(/<(animate|animateTransform|animateMotion|set)\b[^>]*\/>/g, '').replace(/@keyframes\s+\w+\{(?:[^{}]*\{[^{}]*\})*[^{}]*\}/g, '').replace(/animation:[^;}]*;?/g, '');
test('a_cleaner_that_lets_things_through_or_refuses_all_is_caught', () => {
  const c = SV.corpus(), all = [...c.bad, ...c.good], R = (f) => Object.fromEntries(all.map((x) => [x.name, f(x)]));
  const bad = (rs) => rs.filter((r) => !r[1]).map((r) => r[0]);
  // 什麼都照收 ⇒ 每一份 bad 都紅
  eq(bad(SV.judge(R((x) => ({ ok: true, out: x.svg, still: stillOf(x.svg) })))).length, c.bad.length, 'passthrough');
  // 什麼都拒 ⇒ 每一份 good 都紅
  eq(bad(SV.judge(R(() => ({ ok: false, why: 'no' })))).length, c.good.length, 'refuse all');
  // 該拒的拒、該收的收 ⇒ 全過
  const ok = R((x) => (c.good.includes(x) ? { ok: true, out: x.svg, still: stillOf(x.svg) } : { ok: false, why: 'refused' }));
  eq(bad(SV.judge(ok)).length, 0, 'right cleaner');
  // 拒收卻沒說原因、少一份結果、把動畫一起清掉 ⇒ 紅
  const noWhy = Object.assign({}, ok, { script: { ok: false } }); eq(bad(SV.judge(noWhy)).join(), 'script', 'a refusal without a reason');
  const miss = Object.assign({}, ok); delete miss.onload_root; eq(bad(SV.judge(miss)).join(), 'onload_root', 'a missing result');
  const flat = Object.assign({}, ok, { smil_rotate: { ok: true, out: stillOf(c.good[0].svg), still: stillOf(c.good[0].svg) } });
  eq(bad(SV.judge(flat)).join(), 'smil_rotate', 'animation stripped');
});
test('the_still_copy_is_there_and_does_not_move', () => {
  const c = SV.corpus(), all = [...c.bad, ...c.good], R = (f) => Object.fromEntries(all.map((x) => [x.name, f(x)]));
  // 動畫判法本身:SMIL、@keyframes、只寫 animation:(名字指到別處的 keyframes)都算會動;一般 svg 不算
  const A = (x) => SV.animated(x).join();
  eq(A('<svg><circle r="1"><animateTransform attributeName="transform"/></circle></svg>'), 'smil', 'smil');
  eq(A('<svg><style>@keyframes s{to{opacity:0}}</style></svg>'), 'keyframes', 'keyframes');
  eq(A('<svg><g style="animation: s 1s infinite"/></svg>'), 'css_animation', 'animation only');
  eq(A('<svg><style>.a{animation/**/: s 1s}</style></svg>'), 'css_animation', 'comment before the colon');
  eq(A('<svg><rect width="1" height="1" fill="red"/></svg>'), '', 'plain');
  const bad = (rs) => rs.filter((r) => !r[1]).map((r) => r[0]).sort().join();
  const ok = R((x) => (c.good.includes(x) ? { ok: true, out: x.svg, still: stillOf(x.svg) } : { ok: false, why: 'refused' }));
  for (const g of c.good) if (SV.animated(ok[g.name].still).length) throw new Error('test stillOf left motion in ' + g.name);
  // 靜止版跟會動的一樣(沒拿掉動畫)⇒ 會動的那幾份紅
  const moving = c.good.filter((g) => SV.animated(g.svg).length).map((g) => g.name).sort().join();
  if (moving.split(',').length < 3) throw new Error('too few animated good icons: ' + moving);
  eq(bad(SV.judge(R((x) => (c.good.includes(x) ? { ok: true, out: x.svg, still: x.svg } : { ok: false, why: 'refused' })))), moving, 'still = moving');
  // 沒給靜止版 ⇒ 每份收下的都紅
  eq(bad(SV.judge(R((x) => (c.good.includes(x) ? { ok: true, out: x.svg } : { ok: false, why: 'refused' })))), c.good.map((g) => g.name).sort().join(), 'no still');
  // 壞的收下、會動的清乾淨了，但靜止版還帶著 script ⇒ 紅
  const sneaky = Object.assign({}, ok, { script: { ok: true, out: c.bad[0].svg.replace(/<script>.*?<\/script>/, ''), still: c.bad[0].svg } });
  eq(bad(SV.judge(sneaky)), 'script', 'script left in the still copy');
});

// 可重播的一場遇事不決(給 b58db 走查):每一樣都在、形狀照 aibd;拿掉任何一樣 check 要說出來
const CR = require('./testbed/council-replay.cjs');
test('the_council_replay_has_every_part_and_the_aibd_shapes', () => {
  eq(CR.check(CR.DOC).join(' | '), '', 'replay as shipped');
  const cut = (f) => { const d = JSON.parse(JSON.stringify(CR.DOC)); f(d); return CR.check(d).join(' | '); };
  const has = (s, re, what) => { if (!re.test(s)) throw new Error(what + ' not caught: ' + s); };
  has(cut((d) => { d.steps = d.steps.filter((s) => s.post.council_kind !== 'sum'); }), /council posts/, 'no conclusion');
  has(cut((d) => { for (const s of d.steps) delete s.post.mood; }), /no mood/, 'no mood');
  has(cut((d) => { d.rx = {}; }), /no expression/, 'no expression');
  has(cut((d) => { for (const s of d.steps) { delete s.post.media; delete s.post.media_meta; } }), /no picture/, 'no picture');
  has(cut((d) => { for (const s of d.steps) if (!s.post.auto) delete s.post.reply_to; }), /answering another seat/, 'no mutual reply');
  has(cut((d) => { d.council.answers[0].text = 'x'; }), /council answer/, 'card differs from the thread');
  has(cut((d) => { d.council.conclusion.verdict = d.council.conclusion.body.verdict = 'agree'; }), /go \/ revise \/ stop/, 'a verdict aibd does not have');
  has(cut((d) => { d.council.conclusion.body.per_member.pop(); }), /per_member/, 'per_member short');
  has(cut((d) => { d.council.conclusion.body = { summary: 'x' }; }), /verdict|per_member|not_changed/, 'old {summary} shape');
  has(cut((d) => { d.steps.find((s) => s.post.council_kind === 'review').post.body = '你決定:照結論走'; }), /review_text/, 'review words not by the verdict');
  has(cut((d) => { d.steps = d.steps.filter((s) => s.post.council_kind !== 'review'); }), /0 review posts/, 'no review post');
  if (CR.at(170).council.marks.length !== 0 || CR.at(200).council.marks.length !== 1) throw new Error('marks by time');
  if (CR.at(170).council.state !== 'waiting_you' || CR.at(200).council.state !== 'you_ok') throw new Error('state by time');
  has(cut((d) => { d.council_states = [[152, 'done']]; }), /not one aibd has/, 'state done');
  has(cut((d) => { d.steps[1].post.mood = [['🙂', '好', '']]; }), /has no mood/, 'mood on an aibd post');
  has(cut((d) => { const m = Object.values(d.media)[0]; m.b64 = Buffer.from('not a png').toString('base64'); }), /not a PNG/, 'broken picture');
  // 照時間長出來:開會卡在最後才讀得到,表情跟著時間
  if (CR.at(10).thread.posts.length !== 1 || CR.at(10).council) throw new Error('at 10 s only the ask');
  if (!CR.at(200).council || CR.at(200).thread.posts.length !== CR.DOC.steps.length) throw new Error('at 200 s all');
  if ((CR.at(80).thread.posts.find((p) => p.council_kind === 'answer') || {}).rx[0].emoji !== '👍') throw new Error('rx by time');
});

(async () => {
  for (const j of jobs) await j();
  fs.rmSync(tmp, { recursive: true, force: true });
  console.log(bad ? 'testbed: ' + bad + ' FAILED' : 'testbed: all ok');
  process.exit(bad ? 1 : 0);
})();
