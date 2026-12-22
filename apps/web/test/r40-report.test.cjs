// 設定頁的問題回報 r40-report.js:只讀檔,不開埠、不開瀏覽器(DOM 是代的)。
// 跑法:node apps/web/test/r40-report.test.cjs(crates/aibd/tests/page_report.rs 會跑它)。
// 每一條印一行「test report::<名字> ... ok / FAILED」,刀(crates/aibd/knives/knives-r40-report.sh)照名字認是哪一條紅。
'use strict';
const fs = require('fs');
const path = require('path');
const vm = require('vm');
const D = path.join(__dirname, '../dist/r40');
const R = (f) => fs.readFileSync(path.join(D, f), 'utf8');
const src = R('r40-report.js');
const NAME = 'aib-support-20261223-012345Z.txt';
let bad = 0;
async function test(name, f) {
  try { await f(); console.log('test report::' + name + ' ... ok'); }
  catch (e) { bad++; console.log('test report::' + name + ' ... FAILED'); console.log('  ' + (e && e.message)); }
}
const eq = (a, b, why) => { const x = JSON.stringify(a), y = JSON.stringify(b); if (x !== y) throw new Error('reason: ' + why + ': got ' + x + ', want ' + y); };
const yes = (v, why) => { if (!v) throw new Error('reason: ' + why); };

/** 真的 r40-report.js,代的頁面:answer(送出的) 回什麼就是 aibd 回什麼(丟出 = 拒絕) */
function page(o) {
  o = o || {};
  const sent = [], files = [], on = {};
  const box = { innerHTML: '', get firstChild() { return this.innerHTML || null; }, contains: () => false, querySelector: () => null };
  const document = {
    documentElement: { lang: o.lang === undefined ? 'zh-TW' : o.lang }, activeElement: null,
    body: { appendChild() {} }, getElementById: (id) => (id === 'r40report' ? box : null),
    addEventListener: (k, f) => { on[k] = f; },
    createElement: () => { const a = { click() { files.push([a.download, a.href]); }, remove() {} }; return a; },
  };
  const w = {}, sb = { window: w, document, encodeURIComponent };
  vm.createContext(sb); vm.runInContext(src, sb);
  const acts = o.acts || ['support_preview'];
  w.r40report.init({ ver: () => ({ capabilities: { acts } }), act: async (b) => { sent.push(JSON.parse(JSON.stringify(b))); return (o.answer || (() => ({ text: 'aib = 1 <b>&\n', file_name: NAME })))(b); } });
  // 照頁面真的收法按:從 document 的 click / change 進去
  const press = (attr) => on.click({ target: { closest: (q) => (q.includes('[' + attr + ']') ? { hasAttribute: (a) => a === attr } : null) } });
  const tick = (k, v) => on.change({ target: { checked: v, matches: () => true, getAttribute: () => k } });
  const settle = async () => { for (let i = 0; i < 6; i++) await null; };
  return { box, sent, files, press, tick, settle, r: w.r40report };
}
const seeIt = async (p) => { p.press('data-r40rpgo'); await p.settle(); };

(async () => {
  await test('what_is_saved_is_what_is_on_the_screen', async () => {
    const p = page(); await seeIt(p);
    yes(p.box.innerHTML.includes('>aib = 1 &lt;b&gt;&amp;\n</pre>'), 'shown_as_text ' + p.box.innerHTML);
    p.press('data-r40rpsave');
    eq(p.files.length, 1, 'one_file');
    eq(p.files[0][0], NAME, 'name');
    eq(decodeURIComponent(p.files[0][1].split(',').slice(1).join(',')), 'aib = 1 <b>&\n', 'bytes');
    eq(p.sent.length, 1, 'asked_again');
    yes(p.box.innerHTML.includes(p.r._t.W.saved), 'not_said');
  });
  await test('nothing_is_made_or_saved_until_it_is_asked_for', async () => {
    const p = page();
    eq(p.sent, [], 'asked_unasked');
    yes(!p.box.innerHTML.includes('data-r40rpsave'), 'save_before_seen');
    p.press('data-r40rpsave');
    eq(p.files, [], 'saved_unseen');
    await seeIt(p);
    eq(p.files, [], 'saved_unasked');
  });
  await test('it_asks_for_what_is_ticked_in_the_pages_language', async () => {
    const p = page({ lang: 'ja-JP' });
    p.tick('checks', false); p.tick('names', true); await seeIt(p);
    eq(p.sent[0], { type: 'support_preview', lang: 'ja', leave_out: ['checks'], plugin_names: true }, 'body');
    // 外掛那一段不放,名字就不會問
    p.tick('plugins', false); await seeIt(p);
    eq(p.sent[1], { type: 'support_preview', lang: 'ja', leave_out: ['plugins', 'checks'], plugin_names: false }, 'names_without_plugins');
    for (const [l, want] of [['en-US', 'en'], ['ko', 'ko'], ['zh-TW', 'zh-TW'], ['', 'zh-TW'], ['de', 'zh-TW']]) {
      const q = page({ lang: l }); await seeIt(q); eq(q.sent[0].lang, want, 'lang_' + l);
    }
  });
  await test('a_changed_choice_takes_the_old_text_away', async () => {
    const p = page(); await seeIt(p); p.tick('plugins', false);
    yes(!p.box.innerHTML.includes('<pre'), 'old_text_left');
    p.press('data-r40rpsave');
    eq(p.files, [], 'old_text_saved');
  });
  await test('a_choice_cannot_change_while_it_is_being_made', async () => {
    let done; const p = page({ answer: () => new Promise((res) => { done = res; }) });
    p.press('data-r40rpgo'); await p.settle();
    eq((p.box.innerHTML.match(/ disabled/g) || []).length, 5, 'four_ticks_and_the_button');
    p.tick('plugins', false); p.press('data-r40rpgo'); await p.settle();
    eq(p.sent.length, 1, 'asked_twice');
    done({ text: 'x\n', file_name: NAME }); await p.settle();
    yes(p.box.innerHTML.includes('data-r40rp="plugins" checked'), 'changed_under_way');
  });
  await test('a_refusal_is_said_and_shows_no_text', async () => {
    const no = (code) => () => { throw Object.assign(new Error('x'), { code }); };
    for (const [answer, k] of [[no('page_only'), 'pageOnly'], [no('support_busy'), 'wait'], [no('internal'), 'fail'], [no(''), 'fail'],
      [() => null, 'odd'], [() => ({ text: '' , file_name: NAME }), 'odd'], [() => ({ text: 'x', file_name: '../x.txt' }), 'odd'], [() => ({ text: 'x' }), 'odd']]) {
      const p = page({ answer }); await seeIt(p);
      yes(p.box.innerHTML.includes(p.r._t.W[k]), 'words_' + k + ' ' + p.box.innerHTML);
      yes(!p.box.innerHTML.includes('<pre') && !p.box.innerHTML.includes(' disabled'), 'stuck_' + k);
    }
  });
  await test('an_aibd_without_the_act_shows_nothing', async () => {
    const p = page({ acts: ['log_tail'] });
    eq(p.r.html(), '<div id="r40report"></div>', 'drawn');
    p.press('data-r40rpgo'); await p.settle();
    eq(p.sent, [], 'asked');
  });
  await test('the_settings_page_has_it_and_never_redraws_it', () => {
    const set = R('r40-set.js'), data = R('r40-data.js');
    yes(set.includes("<div id=\"r40set\">${body()}</div>${window.r40report ? window.r40report.html() : ''}`"), 'not_beside');
    yes(data.includes("rp.src = 'r40-report.js';") && data.includes('window.r40report.init({ act, ver: () => api._ver })') && data.includes('window.__r40reportHook = reportHook'), 'not_loaded');
    yes(!/\bfetch\s*\(|localStorage|sessionStorage|innerHTML\s*\+=/.test(src), 'own_calls');
  });
  await test('every_word_is_there_in_the_other_languages', () => {
    const tr = (lang, x) => {
      const b = { document: { documentElement: { lang }, body: null, addEventListener() {} }, Node: { prototype: {} }, MutationObserver: class { observe() {} disconnect() {} } };
      b.window = b; vm.createContext(b); vm.runInContext(R('r40-i18n.js'), b); return b.r40i18n._T[x];
    };
    const words = [...Object.values(page().r._t.W), '版本', '外掛', '體檢結果'];
    for (const x of words) { const t = tr('en', x); yes(Array.isArray(t) && t.length === 3 && t.every((y) => typeof y === 'string' && y), 'missing ' + x); }
    // 全文已經是這個畫面的語言:不讓 i18n 再換它
    yes(/<pre class="r40rpt" data-no-t /.test(src), 'text_translated_again');
  });
  if (bad) { console.log('r40-report: ' + bad + ' failed'); process.exitCode = 1; } else console.log('r40-report: all ok');
})();
