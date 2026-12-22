// 專案六站接到能用(r40-flow-live.js,乙線 12-23)。只在 vm 裡跑,不開埠、不開瀏覽器;畫面真的長怎樣、指紋,這裡測不到。
// 跑法:node apps/web/test/r40-flow-live.test.cjs(crates/aibd/tests/page_flow_live.rs 會跑它)。
// 每一條印一行「test flowlive::<名字> ... ok / FAILED」,刀(crates/aibd/knives/knives-r40-flow-live.sh)照名字認。
'use strict';
const fs = require('fs'), path = require('path'), vm = require('vm');
const R40 = path.join(__dirname, '../dist/r40'), rd = (f) => fs.readFileSync(path.join(R40, f), 'utf8');
const live = rd('r40-flow-live.js'), data = rd('r40-flow-data.js'), core = rd('r40-flow-core.js');
let bad = 0;
async function test(name, f) { try { await f(); console.log('test flowlive::' + name + ' ... ok'); } catch (e) { bad++; console.log('test flowlive::' + name + ' ... FAILED\n  ' + (e && e.message)); } }
const eq = (a, b, why) => { if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(why + ': got ' + JSON.stringify(a) + ', want ' + JSON.stringify(b)); };
const is = (c, why) => { if (!c) throw new Error(why); };
const tick = (n = 6) => new Promise((r) => setTimeout(r, n));

// 夠用就好的假元素:記住孩子、字、屬性;查找一律沒有
function E(tag, cls, text) {
  const cl = new Set(String(cls || '').split(' ').filter(Boolean));
  const e = { tag, kids: [], own: text === undefined ? '' : String(text), dataset: {}, attrs: {}, hidden: false, disabled: false, style: {}, on: {},
    classList: { add: (...c) => c.forEach((x) => cl.add(x)), remove: (...c) => c.forEach((x) => cl.delete(x)), contains: (c) => cl.has(c), toggle: (c, v) => (v ? cl.add(c) : cl.delete(c)) },
    append(...k) { this.kids.push(...k); }, appendChild(k) { this.kids.push(k); if (k.tag === 'script' || k.tag === 'link') setTimeout(() => k.onload && k.onload(), 0); return k; }, replaceChildren(...k) { this.kids = k; this.own = ''; },
    setAttribute(k, v) { this.attrs[k] = v; }, getAttribute(k) { return this.attrs[k]; }, addEventListener(k, f) { this.on[k] = f; }, querySelector: () => null, querySelectorAll: () => [], contains: () => false, focus() {}, remove() { this.gone = true; }, scrollIntoView() {}, after() {} };
  Object.defineProperty(e, 'textContent', { get() { return this.own + this.kids.map((k) => (typeof k === 'string' ? k : k.textContent)).join(''); }, set(v) { this.own = String(v); this.kids = []; } });
  return e;
}
const walk = (e, f, L = []) => { for (const k of e.kids || []) if (typeof k === 'object') { if (f(k)) L.push(k); walk(k, f, L); } return L; };

/** 把 r40-flow-live.js 放進一個假的流程頁;answer(url, body) 給後端的回答 */
function page(answer, { project = 'dfp_1', store = {} } = {}) {
  const sent = [], gets = [], timers = [], docOn = {}, ids = {};
  for (const i of ['body', 'nav', 'side', 'mid', 'rule', 'mark']) ids[i] = E('div');
  const fetch = async (u, o) => {
    const b = o && o.body ? JSON.parse(o.body) : null; if (o && o.method === 'POST') sent.push(b); else gets.push(u);
    const a = await answer(u, b); if (a === 'cut') throw new Error('offline');
    const [st, j] = a || [404, { code: 'not_found' }]; return { ok: st < 300, status: st, json: async () => j, text: async () => '' };
  };
  const mk = (t, c, x) => E(t, c, x), T = { name: '專案', kids: [], st: [], k: '總綱' };
  const box = { console, JSON, Promise, Object, Array, String, Math, Set, Map, Date, RegExp, Error, Number, Uint8Array, URLSearchParams, encodeURIComponent, fetch,
    setTimeout: (f, ms) => { timers.push(ms); return setTimeout(f, ms > 1000 ? 100000 : Math.min(ms || 0, 1)).unref(); }, clearTimeout, setInterval: () => { throw new Error('setInterval'); },
    crypto: { randomUUID: (() => { let n = 0; return () => 'k' + (++n); })() }, addEventListener() {}, DOMParser: function () { this.parseFromString = () => ({ querySelector: () => null }); }, CustomEvent: function (t, o) { this.type = t; this.detail = o && o.detail; }, MutationObserver: function () { this.observe = () => {}; }, requestAnimationFrame: (f) => setTimeout(f, 0),
    location: { replaced: [], replace(x) { this.replaced.push(x); }, reload() {} },
    sessionStorage: { getItem: (k) => (k === 'aib.page_credential' ? 'tok' : k in store ? store[k] : null), setItem: (k, v) => { store[k] = String(v); }, removeItem: (k) => { delete store[k]; } },
    document: { hidden: false, activeElement: null, documentElement: { lang: 'zh-TW', dataset: {} }, head: E('head'), body: E('body'), getElementById: (i) => ids[i] || null, querySelector: () => null, querySelectorAll: () => [], createElement: (t) => E(t), addEventListener: (k, f) => { (docOn[k] = docOn[k] || []).push(f); }, dispatchEvent(e) { for (const f of docOn[e.type] || []) f(e); } } };
  box.window = box; box.top = box; vm.createContext(box);
  Object.assign(box, { __mk: mk, __T: T, __ids: ids });
  vm.runInContext(`var demo=null,cur=null,pg=4,stn=-1,T=__T,ALL=[],UP=new Map(),TASKS=[],OPEN=new Set(),R={tree:__T,you:[],spec:[]},DISC=[],N=['討論','草稿','拆解','總結與組隊','開發','完成'],SUB=['','','','','',''],BOOKS=[],V=[0,1,2,3,4,5,6].map(()=>()=>[]);
    const el=__mk,btn=(t,f)=>{const b=el('button','',t);b.onclick=f;return b},acts=(...b)=>{const d=el('div');d.append(...b);return d},card=acts,one=(t)=>el('p','',t),sec=(a,t,s,...k)=>{const d=el('section');d.append(el('b','',t),el('i','',s),...k);return d},table=()=>el('div'),lives=()=>el('div'),flowV=()=>el('div'),dim=(t)=>el('i','',t);
    function walk(){} function leaves(){return[]} function find(){return null} function now(){return '12-23 01:00'} function newOne(){demo={at:'new',d:{name:'',talk:[]}}} function side(){} function flows(){} function state(){return 0} function open1(){} function nav(){}
    function draw(){const b=__ids.body;b.replaceChildren(...V[pg]())}
    window.r40flow={project:${JSON.stringify(project)},real:${!!project},errors:[],stage:0,walked:[],load:async()=>{},fill:async()=>{}};window.r40talk={start(){}};`, box);
  vm.runInContext(live, box);
  return { box, sent, gets, timers, ids, store, X: box.r40live, body: () => ids.body.textContent, say: (d) => box.r40live._heard('data: ' + JSON.stringify(d)) };
}
const OFF = [409, { code: 'plugin_off' }];
const NEXT = (o) => Object.assign({ project: 'dfp_1', at: 'talk', next: { kind: 'invite', station: 'talk' }, collect: [], collector: null, open: [{ brand: 'claude', can: true, why: null }, { brand: 'grok', can: false, why: 'not_built' }], review: { need: 2, seats: [], can_add: false, tasks: [], brands: [] }, queued: [], limit: 6 }, o);
const read = (n, more) => (u, b) => { const m = more && more(u, b); if (m) return m; if (/\/next$/.test(u)) return [200, NEXT(n)]; if (/\/seats$/.test(u)) return [200, { seats: [] }]; if (/\/talk$/.test(u)) return [200, { talk: null, points: [], drafts: [] }]; if (/\/waiting$/.test(u)) return [200, { at: 'talk', waiting: [], total: 0 }]; return [200, {}]; };

(async () => {
  await test('plugin_off_shows_no_stations_and_sends_nothing', async () => {
    const p = page(() => OFF); await p.X._ready;
    is(p.X.LV.off && !p.X.LV.on, 'off is not kept'); is(p.ids.nav.hidden && p.ids.rule.hidden, 'the stations are still there');
    is(p.body().includes('AI 開發流程外掛關著'), 'the page does not say why: ' + p.body());
    const r = await p.X._act({ type: 'dev_flow_project_create', name: 'x' }), s = await p.X._openSeat('claude', 'aib000', () => {});
    eq([r.code, p.sent.length, !!s.seat], ['plugin_off', 0, false], 'sent with the plugin off');
  });
  await test('switched_off_midway_stops_before_a_seat_is_opened', async () => {
    let on = true; const p = page((u, b) => (on ? read({})(u, b) : /dev-flow/.test(u) ? OFF : [200, { seat: { seat_id: 'seat_a' } }]));
    await p.X._ready; is(!p.X.LV.off, 'off too early'); on = false;
    await p.X._openSeat('claude', 'aib000', () => {}); eq(p.sent.length, 0, 'a seat was opened after the plugin was switched off'); is(p.body().includes('外掛關著'), 'not said');
  });
  await test('no_project_asks_what_to_make', async () => {
    const p = page(read({}), { project: '' }); await p.X._ready; is(vm.runInContext('demo&&demo.at', p.box) === 'new', 'nothing to start with');
  });
  await test('the_rulebooks_are_read_with_no_project_yet', async () => {
    const box = { sessionStorage: { getItem: () => '' }, location: { search: '' }, URLSearchParams, setTimeout, Promise, document: { readyState: 'complete', scripts: [], body: { appendChild: (s) => setTimeout(() => s.onload && s.onload(), 0) }, createElement: () => ({ dataset: {}, setAttribute() {} }), addEventListener() {} } };
    box.window = box; vm.runInNewContext(core, box); vm.runInNewContext(data, box);
    const g = async (u) => (/\/board$/.test(u) ? { projects: [] } : /\/rulebooks$/.test(u) ? { rulebooks: [{ id: 'builtin:general', name: 'n' }] } : { rulebook: { id: 'builtin:general' }, words: {}, cells: [{ key: 'code', kind: 'code', name: '寫' }] });
    await box.r40flow.load('', g); eq(box.r40flow.R.rb.flows.map((f) => f.cells.length), [1], 'no way of working: 「開始討論」 cannot be drawn');
  });
  await test('a_big_item_of_a_breakdown_is_not_a_small_one', async () => {
    const box = {}; box.window = box; vm.runInNewContext(core, box); const F = (rows) => { const t = box.r40flowcore.tree({ name: 'x' }, { rows }, { items: [] }, ['code']); return rows.map((r) => t.node.get(r.id).k); };
    const row = (id, parent, level, task) => ({ id, parent, level, task: !!task, name: id });
    eq(F([row('a', null, 1), row('b', 'a', 2), row('c', 'b', 3), row('d', 'c', 4, 1)]), ['大項', '大項', '小項', '任務'], 'a breakdown: four levels');
    eq(F([row('a', null, 1), row('b', 'a', 2), row('c', 'b', 3, 1)]), ['大項', '小項', '任務'], 'made by hand: three');
  });
  await test('the_first_sentence_is_kept_until_it_is_sent', async () => {
    const store = {}, p = page(read({}, (u, b) => (b && b.type === 'dev_flow_project_create' ? [200, { project: { id: 'dfp_9' } }] : null)), { store }); await p.X._ready;
    const d = { d: { name: '加總', talk: [] } }; vm.runInContext('demo=null', p.box); await p.X._start(d, '做一個加總小工具');
    eq(JSON.parse(store['aib.r40.flow.first']), { pid: 'dfp_9', t: '做一個加總小工具', auto: 1 }, 'the sentence is lost'); eq(p.box.location.replaced, ['flow.html?project=dfp_9'], 'does not go to the project');
  });
  await test('with_no_ai_one_is_invited_here_and_the_words_stay', async () => {
    const store = { 'aib.r40.flow.first': JSON.stringify({ pid: 'dfp_1', t: '做一個加總小工具' }) }, p = page(read({}), { store }); await p.X._ready; p.X.LV.talk = { talk: null }; p.X.LV.next = NEXT({}); vm.runInContext('pg=0;draw(1)', p.box);
    const B = walk(p.ids.body, (e) => e.tag === 'button' && /^請 /.test(e.textContent)), t = walk(p.ids.body, (e) => e.tag === 'textarea')[0];
    eq(B.map((b) => [b.textContent, b.disabled]), [['請 Claude', false], ['請 Grok', true]], 'who can be invited'); eq(t && t.value, '做一個加總小工具', 'the words are gone');
    is(p.body().includes('這個版本還不支援'), 'no reason beside the one that cannot'); is(p.body().includes('一位 AI 都還沒開'), 'not said that none is open');
  });
  await test('a_finger_answer_sends_the_same_key_with_the_ticket', async () => {
    let first = true; const p = page(read({}, (u, b) => (b ? (first ? (first = false, [202, { ticket: 'tk1' }]) : [200, { ok: true }]) : null))); await p.X._ready;
    let seen = 0; const w = p.X._act({ type: 'dev_flow_draft_confirm', version: 1 }, () => { seen++; }); await tick(); eq([p.sent.length, seen], [1, 1], 'sent before the answer');
    p.say({ type: 'owner.answer', payload: { ticket: 'other', outcome: 'approved' } }); await tick(); eq(p.sent.length, 1, 'another ticket let it through');
    p.say({ type: 'owner.answer', payload: { ticket: 'tk1', outcome: 'approved' } }); const r = await w;
    eq([r.ok, p.sent.length, p.sent[1].ticket, p.sent[0].idem_key === p.sent[1].idem_key, 'ticket' in p.sent[0]], [true, 2, 'tk1', true, false], 'the second one');
  });
  await test('a_refused_finger_sends_nothing_more', async () => {
    const p = page(read({}, (u, b) => (b ? [202, { ticket: 'tk1' }] : null))); await p.X._ready; const w = p.X._act({ type: 'dev_flow_draft_confirm' }); await tick();
    p.say({ type: 'owner.answer', payload: { ticket: 'tk1', outcome: 'denied' } }); const r = await w; eq([r.ok, r.code, p.sent.length], [false, 'denied', 1], 'went on after a no');
  });
  await test('a_cut_line_sends_the_same_key_again', async () => {
    let cut = true; const p = page(read({}, (u, b) => (b ? (cut ? 'cut' : [200, {}]) : null))); await p.X._ready; const b = { type: 'dev_flow_draft_make', project: 'dfp_1' };
    const r = await p.X._act(b); cut = false; await p.X._act(b); await p.X._act(b);
    eq([r.code, p.sent[0].idem_key === p.sent[1].idem_key, p.sent[1].idem_key === p.sent[2].idem_key], ['offline', true, false], 'keys');
  });
  await test('the_next_step_is_the_one_aibd_says', async () => {
    const p = page(read({})); await p.X._ready; const say = (kind, station, o) => { p.X.LV.next = NEXT({ next: Object.assign({ kind, station }, o) }); return p.X._next(['talk', 'draft', 'split', 'team', 'dev', 'done'].indexOf(station)); };
    is(say('reviewers', 'team', { n: 2 })[0].includes('2 個任務不到兩位審查'), 'reviewers'); is(say('confirm_draft', 'draft', { version: 3 })[0].includes('第 3 版'), 'version'); eq(say('something_new', 'dev'), null, 'a kind it does not know is made up');
    p.X.LV.next = NEXT({ next: { kind: 'make_team', station: 'team' } }); is(p.X._next(0)[1].includes('總結與組隊'), 'no way to the station');
  });
  await test('no_clock_reads_and_no_judging_in_the_page', async () => {
    is(!/setInterval|\binnerHTML\b/.test(live), 'polls or writes html');
    is(!/'(grok|copilot|agy)'\s*[,\]].*(review|審)/.test(live) && !/no_flow_tool'\s*:\s*\[/.test(live) && !/mode === '(work|dgrs|safe)'/.test(live), 'the page judges who may');
  });
  await test('the_words_are_there_in_four_languages', async () => {
    const p = page(read({})); await p.X._ready; const TR = p.X._TR, K = (l) => Object.keys(TR[l]).sort();
    eq(K('ja'), K('en'), 'ja'); eq(K('ko'), K('en'), 'ko'); const ph = (s) => (s.match(/\{\w+\}/g) || []).sort().join();
    for (const l of ['en', 'ja', 'ko']) for (const k of K(l)) is(ph(TR[l][k]) === ph(k), l + ' placeholders of ' + k);
    const used = [...live.matchAll(/(?:\btr\(| \? | : )'((?:\\.|[^'\\])*)'/g)].map((m) => m[1]).filter((k) => /[\u4e00-\u9fff]/.test(k)).concat([...live.matchAll(/^\s+\w+: '([^']*[\u4e00-\u9fff][^']*)', \/\/ R22/gm)].map((m) => m[1])), WHYS = [...(/const WHY = \{([^}]*)\}/.exec(live) || ['', ''])[1].matchAll(/: '([^']+)'/g)].map((m) => m[1]);
    is(WHYS.length > 8, 'the reasons are not read'); eq([...new Set(used.concat(WHYS))].filter((k) => !(k in TR.en)), [], 'not translated');
  });
  if (bad) { console.log('r40-flow-live: ' + bad + ' failed'); process.exit(1); }
  console.log('r40-flow-live: all ok'); process.exit(0);
})();
