// 席位設定窗的「從這裡分出新席」r40-branch.js:只讀檔,不開埠、不開瀏覽器(DOM 是代的)。
// 跑法:node apps/web/test/r40-branch.test.cjs(crates/aibd/tests/page_branch.rs 會跑它)。
// 每一條印一行「test branch::<名字> ... ok / FAILED」,刀(crates/aibd/knives/knives-r40-branch.sh)照名字認是哪一條紅。
'use strict';
const fs = require('fs');
const path = require('path');
const vm = require('vm');
const src = fs.readFileSync(path.join(__dirname, '../dist/r40/r40-branch.js'), 'utf8');
let bad = 0;
async function test(name, f) {
  try { await f(); console.log('test branch::' + name + ' ... ok'); }
  catch (e) { bad++; console.log('test branch::' + name + ' ... FAILED'); console.log('  ' + (e && e.message)); }
}
const eq = (a, b, why) => { const x = JSON.stringify(a), y = JSON.stringify(b); if (x !== y) throw new Error('reason: ' + why + ': got ' + x + ', want ' + y); };
const yes = (v, why) => { if (!v) throw new Error('reason: ' + why); };
const OLD = 'seat_0ld110000000000a', NEW = 'seat_9e000000000000bb';
const LOOKED = () => ({ seat_id: OLD, code: '0ld11', tag: 't1', ways: ['summary'], modes: ['safe', 'work'],
  summary: { turns: 6, status: true, note_at: '2026-12-23T01:00:00.000Z', note_unread: false, text: '│ 舊席說 <b>&' },
  source: { provider: 'claude', mode: 'work', persona_uid: 'p1', brain: true, project_uid: null, running: true, in_turn: false }, net_always: [], items_off: [] });
const OPENED = (more) => ({ seat: { seat_id: NEW, provider: 'claude', model: null, persona: { uid: 'p1' } }, session: { id: 's' }, branch: Object.assign({ from: '0ld11', how: 'summary', first_line: 'delivered', left_out: [] }, more) });
const no = (code, status) => Object.assign(new Error(code), { code, status: status || 409, body: { code } });

/** 真的 r40-branch.js,代的設定窗。answer = {look, go}:回什麼就是 aibd 回什麼(丟出 = 拒絕) */
function page(o) {
  o = o || {};
  const sent = [], on = {}, live = [], told = [];
  let html = '', node = null, writes = 0;
  const sp = {
    querySelector: (q) => (q === '#r40br' ? node : null),
    insertAdjacentHTML: (_, h) => { writes++; html = h; node = { contains: () => false, querySelector: () => null, remove() { node = null; html = ''; } }; },
  };
  const over = { querySelector: () => (box.on ? sp : null) }, box = { on: true };
  const document = { documentElement: { lang: o.lang || 'zh-TW' }, activeElement: null, readyState: 'complete', getElementById: (id) => (id === 'over' ? over : null), addEventListener: (k, f) => { on[k] = f; } };
  const S = { sp: '0ld11' };
  const w = { R40_FULL: { '0ld11': OLD, '0th3r': 'seat_0th3r' }, R40_LIVE: (...a) => live.push(a) };
  const sb = { window: w, document, S, notify: (...a) => told.push(a), setTimeout, MutationObserver: function () { return { observe() {} }; } };
  vm.createContext(sb); vm.runInContext(src, sb);
  const acts = o.acts || ['seat_branch_look', 'seat_branch'], an = o.answer || {};
  w.r40branch.init({ ver: () => ({ capabilities: { acts } }), act: async (b) => { sent.push(JSON.parse(JSON.stringify(b))); return b.type === 'seat_branch_look' ? (an.look || LOOKED)(sent.length) : (an.go || (() => OPENED()))(sent.length); } });
  const settle = async () => { for (let i = 0; i < 8; i++) await null; };
  const press = async (k) => { yes(html.includes(`data-r40br="${k}"`), 'no_button ' + k + ' in ' + html); on.click({ preventDefault() {}, target: { closest: () => ({ getAttribute: () => k }) } }); await settle(); };
  const mode = (m) => on.change({ target: { matches: () => true, value: m } });
  return { sent, live, told, press, mode, settle, S, box, get html() { return html; }, get writes() { return writes; }, r: w.r40branch };
}

(async () => {
  await test('nothing_is_asked_or_opened_until_it_is_pressed', async () => {
    const p = page();
    eq(p.sent, [], 'asked_unasked');
    yes(p.html.includes('從這裡分出新席') && !p.html.includes('data-r40br="go"'), 'open_before_seen ' + p.html);
    await p.press('look');
    eq(p.sent, [{ type: 'seat_branch_look', seat_id: OLD, lang: 'zh-TW' }], 'look_body');
    eq(p.live, [], 'opened_unasked');
  });
  await test('an_aib_without_it_shows_nothing', async () => {
    for (const acts of [[], ['seat_branch'], ['seat_branch_look']]) eq(page({ acts }).html, '', 'shown_without ' + acts);
  });
  await test('what_goes_along_is_said_before_it_is_opened', async () => {
    const p = page({ answer: { look: () => Object.assign(LOOKED(), { net_always: [{ addr: '192.0.2.7:22', until: 1 }], items_off: ['brain'] }) } });
    await p.press('look');
    for (const w of ['人格', '第二大腦', '它寫的狀態列', '交接單(', '最後 6 輪對話', '不會被停掉,也不會被改到', '192.0.2.7:22', '它關掉了「更新第二大腦」', '不會帶過去']) yes(p.html.includes(w), 'not_said ' + w);
    yes(!p.html.includes('專案</') && !p.html.includes('專案<br>'), 'project_said ' + p.html);
    yes(p.html.includes('│ 舊席說 &lt;b&gt;&amp;</pre>'), 'not_shown_as_text ' + p.html);
  });
  await test('what_is_not_there_is_said', async () => {
    const L = LOOKED(); Object.assign(L.summary, { turns: 0, note_at: null }); L.source.provider = 'grok';
    const p = page({ answer: { look: () => L } }); await p.press('look');
    for (const w of ['它沒有寫交接單', '最後幾輪對話讀不到', '這一家 AI 現在拿不到人格卡']) yes(p.html.includes(w), 'not_said ' + w);
    yes(!/>人格</.test(p.html), 'persona_promised ' + p.html);
    L.summary.note_unread = true; L.summary.note_long = true;
    const q = page({ answer: { look: () => L } }); await q.press('look');
    yes(q.html.includes('它的交接單讀不到'), 'unread_as_none');
    yes(q.html.includes('它的交接單很長') && !p.html.includes('它的交接單很長'), 'long_note_not_said');
  });
  await test('it_opens_lowest_unless_work_is_picked', async () => {
    const p = page(); await p.press('look');
    yes(/value="safe"[^>]* checked/.test(p.html) && !/value="work"[^>]* checked/.test(p.html), 'default ' + p.html);
    await p.press('go');
    const g = p.sent[1];
    yes(/^r40br-[a-z0-9]+$/.test(g.idem_key), 'key ' + g.idem_key); delete g.idem_key;
    eq(g, { type: 'seat_branch', seat_id: OLD, how: 'summary', seen_tag: 't1', mode: 'safe', lang: 'zh-TW' }, 'body');
    eq(p.live, [[NEW, 'p1', 'claude', '']], 'not_in_the_list');
    yes(p.html.includes('@9e000') && p.html.includes('第一句已經送出'), 'not_said ' + p.html);
    const q = page({ lang: 'en' }); await q.press('look'); q.mode('work'); await q.press('go');
    eq([q.sent[1].mode, q.sent[1].lang], ['work', 'en'], 'picked');
    const r = page(); await r.press('look'); r.mode('dgrs'); await r.press('go');
    eq(r.sent[1].mode, 'safe', 'another_mode_taken');
  });
  await test('sent_again_it_is_the_same_open', async () => {
    let n = 0;
    const p = page({ answer: { go: () => { n++; if (n === 1) throw no('not_logged_in'); return OPENED({ first_line: n === 2 ? 'failed' : 'queued' }); } } });
    await p.press('look'); await p.press('go');
    yes(p.html.includes('沒有開:這台還沒登入這一家 AI') && p.html.includes('data-r40br="go"'), 'refusal ' + p.html);
    await p.press('go');
    yes(p.html.includes('第一句沒送到') && p.html.includes('再送一次'), 'failed_first_line ' + p.html);
    await p.press('go');
    yes(p.html.includes('等它準備好') && !p.html.includes('data-r40br="go"'), 'queued ' + p.html);
    const keys = p.sent.slice(1).map((b) => b.idem_key);
    eq(keys.length, 3, 'sends'); eq(new Set(keys).size, 1, 'another_key');
  });
  await test('another_conversation_is_looked_at_again_first', async () => {
    for (const c of ['branch_source_changed', 'idempotency_conflict']) {
      const p = page({ answer: { go: () => { throw no(c); } } }); await p.press('look'); await p.press('go');
      yes(!p.html.includes('data-r40br="go"') && p.html.includes('重新看一次'), 'sent_as_seen ' + c);
      const k = p.sent[1].idem_key; await p.press('look'); await p.press('go');
      yes(p.sent[3].idem_key !== k, 'old_key_after_a_new_look ' + c);
    }
  });
  await test('one_press_is_one_open_and_a_hurry_opens_no_second', async () => {
    let let_go; const wait = new Promise((r) => { let_go = r; });
    const p = page({ answer: { go: async () => { await wait; return OPENED(); } } });
    await p.press('look'); await p.press('go');
    yes(/data-r40br="go" disabled/.test(p.html), 'pressable ' + p.html);
    await p.press('go'); p.mode('work');
    let_go(); await p.settle();
    eq(p.sent.filter((b) => b.type === 'seat_branch').length, 1, 'opened_twice');
  });
  await test('the_result_is_told_when_the_window_shows_another', async () => {
    let let_go; const wait = new Promise((r) => { let_go = r; });
    const p = page({ answer: { go: async () => { await wait; return OPENED(); } } });
    await p.press('look'); await p.press('go');
    p.S.sp = '0th3r'; p.r.inject();
    eq(p.html, '', 'another_seats_card');
    let_go(); await p.settle();
    yes(p.told.length === 1 && p.told[0][1].includes('@9e000'), 'not_told ' + JSON.stringify(p.told));
    p.r.inject();
    yes(p.html.includes('data-r40br="look"') && !p.html.includes('@9e000'), 'old_card_left ' + p.html);
  });
  await test('a_lost_answer_is_not_said_to_be_a_refusal_and_keeps_its_key', async () => {
    let n = 0;
    const p = page({ answer: { go: () => { n++; if (n === 1) throw new TypeError('network'); if (n === 2) throw no('HTTP 502', 502); return OPENED(); } } });
    await p.press('look'); await p.press('go');
    yes(p.html.includes('不確定有沒有開成') && !p.html.includes('沒有開:'), 'said_not_opened ' + p.html);
    await p.press('go'); await p.press('close'); await p.press('look'); await p.press('go');
    const keys = p.sent.filter((b) => b.type === 'seat_branch').map((b) => b.idem_key);
    eq([keys.length, new Set(keys).size], [3, 1], 'another_key');
    await p.press('close'); await p.press('look'); await p.press('go');
    yes(p.sent[p.sent.length - 1].idem_key !== keys[0], 'old_key_after_it_opened');
  });
  await test('an_opened_seat_is_never_said_not_to_be', async () => {
    let n = 0;
    const p = page({ answer: { go: () => { n++; if (n === 1) return OPENED({ first_line: 'hold_human', left_out: ['brain'] }); if (n === 2) throw no('branch_source_changed'); return OPENED({ left_out: null }); } } });
    await p.press('look'); await p.press('go');
    yes(p.html.includes('第一句沒送到') && p.html.includes('沒有帶過去:第二大腦'), 'unknown_state_as_sent ' + p.html);
    await p.press('go');
    yes(p.html.includes('@9e000') && !p.html.includes('沒有開:'), 'said_not_opened ' + p.html);
    await p.press('go');
    yes(p.html.includes('第一句已經送出') && p.html.includes('沒有帶過去:第二大腦'), 'left_out_lost ' + p.html);
  });
  await test('what_is_the_same_is_not_written_again', async () => {
    const p = page(); await p.press('look'); const n = p.writes;
    p.r.inject(); p.r.inject();
    eq(p.writes, n, 'written_again');
  });
  await test('every_line_is_there_in_every_language', async () => {
    const T = page().r._t.TR, en = Object.keys(T.en);
    for (const l of ['ja', 'ko']) eq(Object.keys(T[l]), en, 'keys_' + l);
    const holes = (s) => (s.match(/\{\w+\}/g) || []).sort();
    for (const l of ['en', 'ja', 'ko']) for (const k of en) eq(holes(T[l][k]).filter((x, i, a) => a.indexOf(x) === i), holes(k).filter((x, i, a) => a.indexOf(x) === i), 'holes ' + l + ' ' + k);
    // 程式裡 tr('…') 的每一句都有
    const used = [...src.matchAll(/\btr\('([^']+)'/g)].map((m) => m[1]).concat([...src.matchAll(/(?:[A-Za-z_]+): '([^'{}]*[\u4e00-\u9fff][^'{}]*)'/g)].map((m) => m[1]));
    for (const u of used) yes(en.includes(u), 'no_words_for ' + u);
  });
  console.log(bad ? `r40-branch: ${bad} failed` : 'r40-branch: all ok');
  process.exitCode = bad ? 1 : 0;
})();
