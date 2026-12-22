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
    const store = { 'aib.r40.flow.first': JSON.stringify({ pid: 'dfp_1', t: '做一個加總小工具' }) }, p = page(read({}), { store }); await p.X._ready; p.X.LV.talk = { talk: null }; p.X.LV.next = NEXT({}); p.X.LV.personas = [{ uid: 'aib000', display_name: 'AIB 夥伴', builtin: true }]; vm.runInContext('pg=0;draw(1)', p.box);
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
  // 照 Andy 的 Mac 的樣子:電腦上有人格卡、有 AI 在做別的事、也有停著的(複核 12-23)
  const CARDS = [{ uid: 'a1b2c3', display_name: '研究員' }, { uid: 'd4e5f6', display_name: '工程師' }], SEATS = [{ seat_id: 'seat_busy1', provider: 'claude', persona: { name: '忙的' }, state: 'CREATED' }, { seat_id: 'seat_off11', provider: 'claude', persona: { name: '停的' }, state: 'CREATED' }];
  const COL = [{ seat: 'seat_busy1', can: true, why: null }, { seat: 'seat_off11', can: false, why: 'stopped' }];
  const mac = (o, more) => page(read(Object.assign({ collect: COL }, o), (u, b) => (more && more(u, b)) || (/\/seats$/.test(u) ? [200, { seats: SEATS }] : /\/personas$/.test(u) ? [200, { personas: CARDS }] : null)), { store: { 'aib.r40.flow.first': JSON.stringify({ pid: 'dfp_1', t: '做一個加總小工具', auto: 1 }) } });
  // 完整頁那些區塊在 vm 裡放不進去 ⇒ 開頁那一段停在 mount;這裡照開頁的順序自己讀一次再畫
  const at = async (p, k) => { await p.X._ready; p.X.LV.on = true; p.X.LV.personas = CARDS; vm.runInContext('pg=' + k, p.box); await p.X._refresh(); await tick(); };
  const redraw = (p) => vm.runInContext('draw(1)', p.box), acts = (p) => p.sent.filter((b) => b.type !== 'acct_list');
  const btns = (p, re) => walk(p.ids.body, (e) => e.tag === 'button' && re.test(e.textContent)), ticks = (p) => walk(p.ids.body, (e) => e.tag === 'input' && e.type === 'checkbox');
  await test('a_computer_with_cards_has_the_person_choose_one', async () => {
    const p = mac({}); await at(p, 0);
    eq(btns(p, /^請 Claude/).map((b) => b.disabled), [true], 'an AI can be invited with no card chosen'); is(p.body().includes('先選一張人格卡'), 'not said why');
    const s = walk(p.ids.body, (e) => e.tag === 'select' && walk(e, (o) => o.textContent === '研究員').length)[0]; is(s && !walk(s, (o) => o.selected && o.value).length, 'stops at the first card by itself'); s.value = 'd4e5f6'; s.onchange();
    eq(btns(p, /^請 Claude/).map((b) => b.disabled), [false], 'still cannot'); btns(p, /^請 Claude/)[0].onclick(); await tick(20); const o = p.sent.find((b) => b.type === 'seat_open'); eq(o && o.persona_uid, 'd4e5f6', 'opened as another one');
    const q = mac({}, (u) => (/\/personas$/.test(u) ? [503, { code: 'persona_source_unavailable' }] : null)); await at(q, 0); await q.X._cards(); redraw(q); eq(btns(q, /^請 Claude/).map((b) => b.disabled), [false], 'cards that cannot be read leave nobody to invite'); is(q.body().includes('讀不到人格卡'), 'not said');
  });
  await test('a_new_project_takes_no_ai_that_is_at_other_work', async () => {
    const p = mac({}); await at(p, 0); await tick(20);
    eq(acts(p).map((b) => b.type), [], 'an AI of the person was drawn in unasked'); eq(ticks(p).map((x) => x.checked), [false, false], 'one is ticked already'); eq(btns(p, /^開始討論$/).map((b) => b.disabled), [true], 'can start with nobody chosen');
    is(!/slice\(0, 1\)/.test(live) && !/R40_OPEN/.test(live), 'somebody is still taken off a list');
  });
  await test('the_one_invited_here_starts_the_talk_by_itself', async () => {
    let made = false, talk = false; const now = () => (made ? SEATS.concat({ seat_id: 'seat_new11', provider: 'claude', persona: { name: '新的' }, state: 'CREATED' }) : SEATS);
    const p = mac({}, (u, b) => (b && b.type === 'seat_open' ? ((made = true), [200, { seat: { seat_id: 'seat_new11' } }]) : b && b.type === 'dev_flow_talk_open' ? ((talk = true), [200, { talk: { thread_id: 't1' } }]) : /\/seats$/.test(u) ? [200, { seats: now() }] : /\/next$/.test(u) ? [200, NEXT({ collect: COL.concat(made ? { seat: 'seat_new11', can: true, why: null } : []) })] : /\/talk$/.test(u) && talk ? [200, { talk: { thread_id: 't1' }, points: [], drafts: [] }] : null));
    await at(p, 0); p.X.LV.auto = true; p.X.LV.first = '做一個加總小工具'; p.X.LV.persona = 'a1b2c3'; redraw(p); btns(p, /^請 Claude/)[0].onclick(); await tick(80);
    eq(acts(p).map((b) => [b.type, b.members || b.body || b.provider]), [['seat_open', 'claude'], ['dev_flow_talk_open', ['seat_new11']], ['thread_send', '做一個加總小工具']], 'what was sent');
  });
  await test('a_stopped_ai_cannot_be_chosen_and_can_be_started_again', async () => {
    const p = mac({ collector: { seat: 'seat_off11', can: false, why: 'stopped' } }); await at(p, 0);
    eq(ticks(p).map((x) => x.disabled), [false, true], 'a stopped one can be ticked'); is(p.body().includes('停著,不會回話'), 'not said that it is stopped'); const b = btns(p, /^再啟動$/)[0]; is(b, 'no way to start it'); b.onclick(); await tick(20); eq(acts(p).map((x) => [x.type, x.seat_id]), [['seat_restart', 'seat_off11']], 'what was sent');
    p.X.LV.talk = { talk: { thread_id: 't1' } }; redraw(p); is(p.body().includes('收整理的') && p.body().includes('停著'), 'nothing is said when the one that keeps the notes stops');
  });
  await test('a_breaker_that_did_not_start_can_be_asked_again', async () => {
    const p = mac({ next: { kind: 'ask_breaker', station: 'split' }, breaker: { seat: 'seat_busy1', can: true, why: null } }); await at(p, 2); is(p.body().includes('還沒開始拆') && !p.body().includes('正在做事'), 'said to be at it: ' + p.body());
    btns(p, /^再請它拆$/)[0].onclick(); await tick(20); eq(acts(p).map((x) => [x.type, x.project]), [['dev_flow_breakdown_ask', 'dfp_1']], 'not asked');
    const q = mac({ next: { kind: 'breaker_off', station: 'split' }, breaker: { seat: 'seat_off11', can: false, why: 'stopped' } }); await at(q, 2); is(q.body().includes('沒在跑'), 'off is not said'); btns(q, /^再啟動$/)[0].onclick(); await tick(20); eq(acts(q).map((x) => x.type), ['seat_restart'], 'not started');
  });
  await test('confirm_them_leads_only_to_its_own_button', async () => {
    const p = page(read({})); await p.X._ready; p.X.LV.next = NEXT({ next: { kind: 'confirm_tests', station: 'split', n: 1, item: 'i1' } }); const items = [{ id: 'i1', layer: 'minor', tests_locked: false }];
    p.X.LV.split = { breakdown: null, items }; eq(p.X._next(2).length, 1, 'leads to another button where nothing can be confirmed');
    p.X.LV.split = { breakdown: { version: 1 }, items }; eq(p.X._next(2)[1], '去確認', 'no way to confirm');
  });
  await test('tasks_not_given_are_given_to_the_same_reviewer', async () => {
    let no = true, gone = false; const TEAM = { team: { plan: { reviewer: { brand: 'claude', persona: 'a1b2c3' } } }, brands: [{ brand: 'claude' }], personas: CARDS };
    const p = mac({ review: { need: 2, seats: ['seat_busy1'], can_add: true, tasks: ['t1', 't2'], brands: [{ brand: 'claude', can: true, why: null }] } }, (u, b) => (b && b.type === 'seat_open' ? [200, { seat: { seat_id: 'seat_new11' } }] : b && b.type === 'dev_flow_item_assign' && b.item === 't2' && no ? [409, { code: 'item_busy' }] : /\/team$/.test(u) ? [200, TEAM] : /\/seats$/.test(u) ? [200, { seats: SEATS.concat(gone ? [] : { seat_id: 'seat_new11', provider: 'claude', state: 'CREATED' }) }] : null));
    await at(p, 3); btns(p, /^現在開這一位$/)[0].onclick(); await tick(60); no = false; is(p.body().includes('1 個任務沒交給它'), 'not said: ' + p.body()); btns(p, /^把沒交成的再交一次$/)[0].onclick(); await tick(60);
    eq(p.sent.filter((b) => b.type === 'seat_open').length, 1, 'a second seat was opened'); eq(p.sent.filter((b) => b.type === 'dev_flow_item_assign').map((b) => [b.item, b.seat]), [['t1', 'seat_new11'], ['t2', 'seat_new11'], ['t2', 'seat_new11']], 'who got what');
    p.X.LV.rev.left = { seat: 'seat_new11', tasks: ['t2'] }; gone = true; await p.X._refresh(); redraw(p); eq([btns(p, /^把沒交成的再交一次$/).length, btns(p, /^現在開這一位$/).length], [0, 1], 'given again and again to one that was put away');
  });
  await test('the_second_reviewer_is_opened_on_whatever_station', async () => {
    let first = false; const TEAM = { team: { plan: { reviewer: { brand: 'claude', persona: 'a1b2c3' } } }, brands: [{ brand: 'claude' }], personas: CARDS };
    const p = mac({}, (u, b) => (b && b.type === 'seat_open' ? [200, { seat: { seat_id: 'seat_new11' } }] : /\/team$/.test(u) ? [200, TEAM] : /\/next$/.test(u) ? [200, NEXT({ next: { kind: first ? 'reviewers' : 'agree_team', station: 'team', n: 1 }, review: { need: 2, seats: first ? ['seat_busy1'] : [], can_add: first, tasks: ['t1'], brands: [{ brand: 'claude', can: true, why: null }] } })] : null));
    await at(p, 3); eq(acts(p).length, 0, 'opened before the first'); first = true; await p.X._refresh(); eq(acts(p).length, 0, 'opened while the page was only read'); vm.runInContext('pg=4', p.box); await p.X._after(); await tick(40);
    eq(acts(p).map((b) => b.type), ['seat_open', 'dev_flow_item_assign'], 'ticked, and not opened');
  });
  await test('a_plan_with_two_reviewers_still_shows_the_one_that_is_not_open', async () => {
    const TEAM = { team: { plan: { seats: [], reviewer: { brand: 'claude', persona: 'a1b2c3' }, reviewer2: { brand: 'claude', persona: 'd4e5f6' } } }, brands: [{ brand: 'claude' }], personas: CARDS }, rv = (n, add) => ({ review: { need: 2, seats: ['seat_busy1', 'seat_new11'].slice(0, n), can_add: add, tasks: n < 2 ? ['t1'] : [], brands: [{ brand: 'claude', can: true, why: null }] } });
    let R = rv(1, true); const p = mac({}, (u) => (/\/team$/.test(u) ? [200, TEAM] : /\/next$/.test(u) ? [200, NEXT(R)] : null)); await at(p, 3); await p.X._refresh(); redraw(p);
    const g = btns(p, /^現在開這一位$/); eq(g.map((b) => b.disabled), [false], 'planned, not open, and no way to open it'); eq(p.X.LV.rev.persona, 'd4e5f6', 'not the one that was planned');
    R = rv(2, false); await p.X._refresh(); redraw(p); eq(btns(p, /^現在開這一位$/).length, 0, 'still asked once both are there'); is(p.body().includes('審查的兩位都到齊了'), 'not said');
  });
  await test('where_aibd_says_who_is_open_the_team_button_opens_the_rest', async () => {
    const TEAM = { team: { plan: { seats: [], reviewer: { brand: 'claude', persona: 'a1b2c3' }, reviewer2: { brand: 'claude', persona: 'd4e5f6' } } }, opened: [{ who: 'reviewer', state: 'running', seat: 'seat_busy1', left: [] }, { who: 'reviewer2', state: 'not_opened', seat: null, left: ['t1'] }], brands: [{ brand: 'claude' }], personas: CARDS };
    const R = { next: { kind: 'reviewers', station: 'team', n: 1 }, review: { need: 2, seats: ['seat_busy1'], can_add: true, tasks: ['t1'], brands: [{ brand: 'claude', can: true, why: null }] } };
    const p = mac(R, (u) => (/\/team$/.test(u) ? [200, TEAM] : null)); await at(p, 3); await p.X._refresh(); redraw(p);
    eq(btns(p, /^現在開這一位$/).length, 0, 'two ways to open the same one'); const L = p.X._next(3); is(L[0].includes('按「') && !L[0].includes('在下面'), 'sent to a card that is not there: ' + L[0]);
    Object.assign(p.X.LV.rev, { armed: true, want: true, brand: 'claude', persona: 'd4e5f6' }); await p.X._after(); await tick(40); eq(acts(p).filter((b) => b.type === 'seat_open').length, 0, 'opened by itself beside the team button');
  });
  await test('whose_turn_it_is_and_stopped_is_said_and_started_here', async () => {
    const p = mac({ at: 'dev', next: { kind: 'seat_off', station: 'dev', n: 2, item: 't1', seat: 'seat_off11', elsewhere: ['別的專案'] } }); await at(p, 4); const L = p.X._next(4);
    is(L[0].includes('停著') && L[0].includes('2') && L[0].includes('別的專案'), 'not said: ' + L[0]); eq(L[1], '再啟動', 'no way to start it'); L[2](); await tick(20); eq(acts(p).map((x) => [x.type, x.seat_id]), [['seat_restart', 'seat_off11']], 'what was sent');
    p.X.LV.next = NEXT({ next: { kind: 'writer_gone', station: 'dev', n: 1, item: 't1' } }); eq(p.X._next(4)[1], '換一位寫', 'no way to name another');
  });
  await test('work_accepted_and_not_merged_is_said_at_the_end', async () => {
    const p = mac({ at: 'done', next: { kind: 'merge_left', station: 'done', n: 2, item: 't1' } }); await at(p, 5); const L = p.X._next(5);
    is(L[0].includes('2') && L[0].includes('合回'), 'not said: ' + L[0]); eq(L[1], '去合回', 'no way to get there');
  });
  await test('one_that_is_gone_is_replaced_by_one_from_outside_the_talk', async () => {
    const p = mac({ at: 'split', next: { kind: 'breaker_off', station: 'split' }, collector: { seat: 'seat_gone1', can: false, why: 'gone' }, breaker: { seat: 'seat_gone1', can: false, why: 'gone' } }); await at(p, 0); p.X.LV.talk = { talk: { thread_id: 't1' } }; redraw(p);
    const pick = () => { const s = walk(p.ids.body, (e) => e.tag === 'select').find((e) => e.dataset.f === 'lv這位 AI'); is(s, 'nobody to choose: ' + p.body()); s.value = 'seat_busy1'; s.onchange(); btns(p, /^換這一位$/)[0].onclick(); };
    pick(); await tick(40); eq(acts(p).map((b) => [b.type, b.seat, b.join]), [['dev_flow_collector_set', 'seat_busy1', true]], 'the notes'); p.sent.length = 0;
    vm.runInContext('pg=2', p.box); redraw(p); pick(); await tick(40); eq(acts(p).map((b) => [b.type, b.seat, b.join]), [['dev_flow_breaker_set', 'seat_busy1', true], ['dev_flow_breakdown_ask', null, null]].map((x) => x.map((y) => (y === null ? undefined : y))), 'the breakdown');
  });
  await test('an_older_drafts_breakdown_is_said_and_its_buttons_do_nothing', async () => {
    const p = mac({ at: 'split', outdated: true, next: { kind: 'ask_breaker', station: 'split' } }), b = E('button', 'k g', '確認'); await at(p, 2); is(p.body().includes('不能拿來開工'), 'not said');
    p.box.document.querySelectorAll = (q) => (/dfSplitTree/.test(q) ? [b] : []); await p.X._refresh(); is(b.disabled, 'the finger is asked for the old one'); const N = p.X.LV.next; is(N.outdated, 'precondition');
  });
  await test('why_a_stopped_one_did_not_come_up_is_said', async () => {
    let a = [409, { code: 'restart_refused', message: 'no_conversation_id' }]; const p = mac({ collector: { seat: 'seat_off11', can: false, why: 'stopped' } }, (u, b) => (b && b.type === 'seat_restart' ? a : null)); await at(p, 0);
    const go = async () => { btns(p, /^再啟動$/)[0].onclick(); await tick(20); return p.X.LV.openSay; };
    is((await go()).includes('接不回去'), 'no reason: ' + p.X.LV.openSay); a = [409, { code: 'restart_refused', message: 'grok_version' }]; is((await go()).includes('程式版本'), 'no reason: ' + p.X.LV.openSay);
    a = [409, { code: 'seat_running' }]; is((await go()).startsWith('再啟動好了'), 'it runs, and is said not to: ' + p.X.LV.openSay);
  });
  await test('a_reason_it_does_not_know_is_said_plainly', async () => {
    const p = mac({}, (u, b) => (b ? [500, { code: 'weird_code', message: 'no persona card has this uid' }] : null)); await at(p, 0); let r = await p.X._openSeat('claude', 'a1b2c3', () => {}); is(r.why.includes('沒說清楚') && !/weird|persona/.test(r.why), 'the raw words are shown: ' + r.why); is(p.X.LV.code.includes('weird_code'), 'the code is lost');
    const q = mac({}, (u, b) => (b ? [404, { code: 'invalid_request', reason: 'persona_missing' }] : null)); await at(q, 0); r = await q.X._openSeat('claude', 'a1b2c3', () => {}); is(r.why.includes('找不到這張人格卡'), r.why);
  });
  await test('what_is_being_typed_is_not_drawn_over', async () => {
    const p = mac({}); await at(p, 0); const D = p.box.document, first = p.ids.body.kids[0]; p.ids.body.contains = () => true;
    for (const [tag, type] of [['TEXTAREA', 'textarea'], ['INPUT', 'text'], ['INPUT', ''], ['SELECT', 'select-one']]) { D.activeElement = { tagName: tag, type, dataset: {} }; redraw(p); is(p.ids.body.kids[0] === first, 'drawn over while typing in ' + tag + ' ' + type); }
    vm.runInContext("demo={at:'new',d:{name:'',talk:[]}}", p.box); D.activeElement = { tagName: 'INPUT', type: 'text', dataset: {} }; redraw(p); is(p.ids.body.kids[0] === first, 'the first sentence of a new project is lost'); vm.runInContext('demo=null', p.box);
    D.activeElement = { tagName: 'INPUT', type: 'checkbox', dataset: {} }; redraw(p); is(p.ids.body.kids[0] !== first, 'a ticked box holds the page');
    // 自己選的要馬上看得到(焦點還在選單上)
    const s = walk(p.ids.body, (e) => e.tag === 'select' && walk(e, (o) => o.textContent === '研究員').length)[0]; D.activeElement = { tagName: 'SELECT', dataset: {} }; s.value = 'a1b2c3'; s.onchange(); eq(btns(p, /^請 Claude/).map((b) => b.disabled), [false], 'chosen, and nothing changes');
  });
  await test('it_is_said_which_account_the_new_one_runs_on', async () => {
    const acct = (method) => (u, b) => (!b ? null : b.type === 'acct_list' ? [200, { seat_running: { seat_new11: 'claude:2' }, providers: [{ provider: 'claude', accounts: [{ id: 'claude:2', label: '公司', method }] }] }] : [200, { seat: { seat_id: 'seat_new11' } }]);
    for (const [m, w] of [['oauth', '「公司」的訂閱額度'], ['api_key', 'API Key「公司」,照用量算錢']]) { const p = mac({}, acct(m)); await at(p, 0); const r = await p.X._openSeat('claude', 'a1b2c3', () => {}); is(r.paid.includes(w), m + ': ' + r.paid); }
    const p = mac({}, (u, b) => (!b ? null : b.type === 'acct_list' ? [403, {}] : [200, { seat: { seat_id: 'seat_new11' } }])); await at(p, 0); is((await p.X._openSeat('claude', 'a1b2c3', () => {})).paid.includes('讀不到'), 'not read, and not said');
  });
  await test('what_could_not_be_read_now_is_said_to_be_old', async () => {
    let cut = false; const p = mac({ next: { kind: 'working', station: 'dev' } }, (u) => (cut && /\/next$/.test(u) ? [503, {}] : null)); await at(p, 0); is(!p.body().includes('剛剛沒讀到'), 'said too early'); cut = true; await p.X._refresh(); await tick(); is(p.body().includes('剛剛沒讀到'), 'an old next step is shown as now');
  });
  if (bad) { console.log('r40-flow-live: ' + bad + ' failed'); process.exit(1); }
  console.log('r40-flow-live: all ok'); process.exit(0);
})();
