// aeb5c 12-16:共用檢查燈 r40-lamp.js(COUNCIL-r40-chat-next6 開工前第 6 項、條件 A)。只讀檔，不開埠、不開瀏覽器。
// 跑法:node apps/web/test/r40-lamp.test.cjs(crates/aibd/tests/page_lamp.rs 會跑它)。
// 每一條印一行「test lamp::<名字> ... ok / FAILED」,刀(crates/aibd/knives/knives-r40-lamp.sh)照名字認是哪一條紅。
'use strict';
const fs = require('fs');
const path = require('path');
const L = require('../dist/r40/r40-lamp.js');

const A = 'a'.repeat(40), B = 'b'.repeat(40), A64 = 'c'.repeat(64);
const ledger = (state, sha) => ({ state, source: 'ledger', sha });
let bad = 0;
function test(name, f) {
  try { f(); console.log('test lamp::' + name + ' ... ok'); }
  catch (e) { bad++; console.log('test lamp::' + name + ' ... FAILED'); console.log('  ' + (e && e.message)); }
}
const eq = (a, b, why) => { if (a !== b) throw new Error(why + ': got ' + JSON.stringify(a) + ', want ' + JSON.stringify(b)); };

test('only_a_ledger_pass_of_this_sha_is_green', () => {
  eq(L.green(ledger('pass', A), { sha: A }), true, 'ledger pass, same sha');
  eq(L.green(ledger('pass', A64), { sha: A64 }), true, 'ledger pass, sha256');
  eq(L.green(ledger('pass')), true, 'ledger pass, no sha asked');
});
test('skipped_is_never_green', () => {
  for (const w of [undefined, { sha: A }]) {
    eq(L.judge(ledger('skipped', A), w).st, 'skipped', 'skipped stays skipped');
    eq(L.green(ledger('skipped', A), w), false, 'skipped is not green');
  }
  eq(L.say(ledger('skipped', A), { sha: A }, 'zh-TW').text, '跳過(沒驗)', 'skipped says 沒驗');
});
test('not_run_and_unknown_words_are_not_green', () => {
  eq(L.judge(ledger('not_run', A), { sha: A }).st, 'not_run', 'not_run');
  for (const s of ['ok', 'green', 'passed', 'PASS', 'skip', '', null, true, 1]) {
    eq(L.judge(ledger(s, A), { sha: A }).st, 'unread', 'state ' + JSON.stringify(s) + ' is unread');
  }
  for (const r of [null, undefined, 'pass', [], [ledger('pass', A)], {}, { source: 'ledger', sha: A }]) {
    eq(L.judge(r, { sha: A }).st, 'unread', 'raw ' + JSON.stringify(r) + ' is unread');
  }
  // 原型鏈上的 state 不算
  eq(L.judge(Object.create({ state: 'pass' }), undefined).st, 'unread', 'inherited state');
});
test('a_sha_that_does_not_match_is_not_this_version', () => {
  eq(L.judge(ledger('pass', B), { sha: A }).st, 'stale', 'other sha');
  eq(L.judge(ledger('pass', A.slice(0, 10)), { sha: A }).st, 'stale', 'short sha is not a match');
  eq(L.judge(ledger('pass', A), { sha: A.slice(0, 10) }).st, 'stale', 'short wanted sha');
  eq(L.judge(ledger('pass', A.toUpperCase()), { sha: A.toUpperCase() }).st, 'stale', 'upper case is not a full lower-hex sha');
  eq(L.judge(ledger('pass'), { sha: A }).st, 'stale', 'no sha on the result');
  eq(L.judge(ledger('pass', A), { sha: undefined }).st, 'stale', 'sha asked but empty');
  eq(L.judge(ledger('fail', B), { sha: A }).st, 'stale', 'a red of another version is not this one either');
});
test('the_author_s_own_word_is_marked_and_never_green', () => {
  for (const src of ['author', undefined, 'Ledger', '']) {
    const r = { state: 'pass', source: src, sha: A };
    eq(L.judge(r, { sha: A }).st, 'claimed', 'pass from ' + src);
    eq(L.green(r, { sha: A }), false, 'not green from ' + src);
  }
  const f = L.say({ state: 'fail', source: 'author', sha: A }, { sha: A }, 'zh-TW');
  eq(f.st, 'fail', 'a red from the author stays red');
  eq(f.text, '沒過・作者自報', 'and says whose word it is');
});
test('every_lamp_has_words_in_four_languages', () => {
  const raws = [ledger('pass', A), ledger('fail', A), ledger('not_run', A), ledger('skipped', A), null, ledger('pass', B), { state: 'pass', sha: A }];
  for (const lang of ['zh-TW', 'en', 'ja', 'ko']) {
    const seen = new Set();
    for (const r of raws) {
      const t = L.say(r, { sha: A }, lang);
      if (!t.text || !t.glyph) throw new Error(lang + ' ' + t.st + ' has no words');
      seen.add(t.text);
    }
    eq(seen.size, raws.length, lang + ': each state its own words');
  }
  eq(L.say(null, undefined, 'xx').text, '讀不到', 'an unknown language falls back to zh-TW');
});
test('the_html_lamp_is_escaped_and_carries_its_state', () => {
  const h = L.html(ledger('skipped', A), { sha: A }, 'en');
  if (!h.includes('data-lamp="skipped"') || !h.includes('r40-lamp-skipped') || h.includes('r40-lamp-pass')) throw new Error('html: ' + h);
  if (!/aria-label="Skipped \(not checked\)"/.test(h)) throw new Error('aria: ' + h);
});
test('set_touches_the_dom_only_when_the_result_changes', () => {
  let writes = 0;
  const el = { setAttribute() { writes++; } };
  for (const k of ['className', 'textContent']) {
    let v = ''; Object.defineProperty(el, k, { get: () => v, set: (x) => { writes++; v = x; } });
  }
  eq(L.set(el, ledger('not_run', A), { sha: A }, 'zh-TW'), true, 'first set');
  const w1 = writes;
  for (let i = 0; i < 50; i++) eq(L.set(el, ledger('not_run', A), { sha: A }, 'zh-TW'), false, 'same again');
  eq(writes, w1, 'no DOM writes while nothing changed');
  eq(L.set(el, ledger('pass', A), { sha: A }, 'zh-TW'), true, 'changed');
  eq(el.className.includes('r40-lamp-pass'), true, 'now green');
  eq(L.set(el, ledger('skipped', A), { sha: A }, 'zh-TW'), true, 'changed back');
  eq(el.className.includes('r40-lamp-pass'), false, 'skipped is not left green');
});
test('only_the_pass_class_is_painted_green', () => {
  const css = fs.readFileSync(path.join(__dirname, '../dist/r40/r40-extra.css'), 'utf8');
  const rules = css.split('}').filter((r) => /\.r40-lamp/.test(r));
  if (!rules.length) throw new Error('no lamp rules');
  for (const r of rules) {
    const sel = r.split('{')[0], body = r.split('{')[1] || '';
    if (/--green|--done|#58c78b|#54bf84|#18794a/.test(body) && sel.trim() !== '.r40-lamp-pass') throw new Error('green on ' + sel.trim());
  }
  if (!rules.some((r) => r.split('{')[0].trim() === '.r40-lamp-pass' && /--green/.test(r))) throw new Error('pass is not green');
});

console.log(bad ? 'r40-lamp: ' + bad + ' FAILED' : 'r40-lamp: all ok');
process.exit(bad ? 1 : 0);
