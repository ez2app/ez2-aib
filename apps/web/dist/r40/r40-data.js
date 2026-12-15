// r40 外框的資料接口(39ac5 12-15,DESIGN-r40b-port-39ac5-1215 r0 §4;b58db MAP-r40b-real §1 的 K1–K15)
// 1. 外框的程式(shell.js,r40-split 從 r40b 拆出來)只認 r40data.D / r40data.TK / r40data.flowTree();這裡把真 aibd 的回答轉成 r40b 原本的形狀。
// 2. 還沒接上的功能只登記在 R40_TODO 一張表:鍵 = 功能，值 = { why: 'no_backend' | 'not_wired', say: 一句白話 }。
//    畫面用 r40data.todo(key) 畫「—」;按到 [data-todo] 跳「這個功能還沒接上」。不放假數字、不藏。補好一項就刪一個鍵(r40-static 會核兩邊對得上)。
// 3. CSP(style-src 'self')不准行內 style:r40-split 把模板的 style="…" 換成 data-st="…",這裡用 CSSOM(el.style.cssText)套上。
// 4. 只讀 GET;沒有配對(沒有頁面憑證)就不畫外框，請人回 AIB 首頁配對。
(function () {
  'use strict';
  const R40_TODO = {
    'proj.date': { why: 'no_backend', say: '專案的最後日期' },
    'proj.count': { why: 'no_backend', say: '專案的項數' },
    'people.cat': { why: 'not_wired', say: 'AI 的分類(要接 folders_get tab=ai)' },
    'people.hist': { why: 'no_backend', say: '一位 AI 做過哪些專案' },
    'brain.folder': { why: 'no_backend', say: '第二大腦對到哪個資料夾' },
    tok: { why: 'no_backend', say: '每一席每小時的 token' },
    'flow.tree': { why: 'not_wired', say: '開發流程的樹(要接 /api/v1/dev-flow/tree)' },
    'flow.date': { why: 'not_wired', say: '開發流程外掛那一列的日期與項數' },
    models: { why: 'not_wired', say: '各家模型清單(要接 /api/v1/version 的 providers.models)' },
    'ver.next': { why: 'not_wired', say: '有新版、升級(要接 update_check)' },
  };
  const TODO_TEXT = { 'zh-TW': '這個功能還沒接上', en: 'This is not connected yet', ja: 'この機能はまだつながっていません', ko: '이 기능은 아직 연결되지 않았습니다' };
  const DASH = '—';
  const KEY = 'aib.page_credential';
  const tok = () => { try { return sessionStorage.getItem(KEY) || ''; } catch (e) { return ''; } };
  async function get(p) {
    const r = await fetch(p, { headers: { Authorization: 'Bearer ' + tok() }, cache: 'no-store' });
    if (!r.ok) throw new Error(p + ' ' + r.status);
    return r.json();
  }
  const pad = (n) => String(n).padStart(2, '0');
  const fmt = (v) => { const t = Date.parse(v || ''); if (!Number.isFinite(t)) return ''; const d = new Date(t); return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`; };
  const code = (id) => String(id || '').replace(/^seat_/, '').slice(0, 5);
  const old = (s) => String(s.state || '').toUpperCase() === 'ARCHIVED';

  // K1:dev-flow/projects → [{id,t,d,k}];日期、項數後端沒有
  const projects = (b) => ((b && b.projects) || []).map((p) => ({ id: String(p.id), t: String(p.name || ''), d: DASH, k: DASH }));
  // K2:personas + seats?all=1 + sessions → r40b 的 people(u n c at d s b r h)。on = 這一席現在有 running / pending 的 session(r40b 的「使用中」,同 ws.js present())
  function people(pb, sb, ssb) {
    const seats = (sb && sb.seats) || [];
    const live = new Set(((ssb && ssb.sessions) || []).filter((x) => x.state === 'running' || x.state === 'pending').map((x) => x.seat_id));
    return ((pb && pb.personas) || []).map((p) => {
      const mine = seats.filter((s) => s.persona && s.persona.uid === p.uid)
        .map((s) => ({ id: code(s.seat_id), m: s.model || '', at: fmt(s.updated_at), mode: s.mode || '', ai: s.provider || '', on: !old(s) && live.has(s.seat_id), old: old(s), t: Date.parse(s.updated_at || '') || 0 }))
        .sort((a, b) => b.t - a.t);
      const at = mine.length ? mine[0].t : 0;
      return { u: String(p.uid), n: String(p.display_name || p.uid), c: '', at, d: at ? fmt(new Date(at).toISOString()) : '', s: mine.map(({ t, ...x }) => x), b: p.usual_brain || '', r: '', h: [] };
    });
  }
  // K3:brains → {uid: name}
  const brains = (b) => Object.fromEntries(((b && b.brains) || []).map((x) => [String(x.uid), String(x.name || x.uid)]));

  const api = {
    D: { asof: '', projects: [], people: [], brains: {} },
    TK: { at: '', h: {} },
    VN: { cur: '', at: '', next: '' },
    TODO: R40_TODO,
    real: false,
    flowTree: () => [],
    // 還沒接上的格子:畫「—」,按下去跳一行
    todo: (key) => (R40_TODO[key] ? `<span class="r40-todo" data-todo="${key}" title="${TODO_TEXT['zh-TW']}">${DASH}</span>` : ''),
    isTodo: (key) => !!R40_TODO[key],
    _conv: { projects, people, brains }, // ws-static 在 vm 裡實跑這三支
  };
  window.r40data = api;

  // data-st → CSSOM(CSP 下唯一能用的方式)
  const put = (el) => { const v = el.getAttribute('data-st'); if (el.__st !== v) { el.style.cssText = v || ''; el.__st = v; } };
  const sweep = (n) => { if (n.nodeType !== 1) return; if (n.hasAttribute('data-st')) put(n); for (const x of n.querySelectorAll('[data-st]')) put(x); };
  new MutationObserver((ms) => { for (const m of ms) { if (m.type === 'attributes') put(m.target); else for (const n of m.addedNodes) sweep(n); } })
    .observe(document.documentElement, { subtree: true, childList: true, attributes: true, attributeFilter: ['data-st'] });

  // 按到還沒接上的元件
  document.addEventListener('click', (e) => {
    const t = e.target.closest && e.target.closest('[data-todo]');
    if (!t) return;
    e.preventDefault(); e.stopPropagation();
    const lg = (document.documentElement.lang || 'zh-TW');
    const box = document.getElementById('nst');
    if (!box) return;
    const p = document.createElement('div');
    p.className = 'r40-todo-say';
    p.setAttribute('role', 'status');
    p.textContent = TODO_TEXT[lg] || TODO_TEXT[lg.split('-')[0]] || TODO_TEXT['zh-TW'];
    box.append(p);
    setTimeout(() => p.remove(), 2600);
  }, true);

  function startShell() {
    const s = document.createElement('script');
    s.src = 'shell.js';
    document.body.append(s);
  }
  async function boot() {
    if (!tok()) {
      const m = document.getElementById('app');
      if (m) m.textContent = '這一頁要先在 AIB 首頁配對。請從 AIB 打開。';
      return;
    }
    const [pj, pe, se, br, ve, ss] = await Promise.all([
      get('/api/v1/dev-flow/projects').catch(() => null), // 外掛關著(409 plugin_off)= 沒有專案
      get('/api/v1/personas'),
      get('/api/v1/seats?all=1'),
      get('/api/v1/brains').catch(() => null),
      get('/api/v1/version').catch(() => null),
      get('/api/v1/sessions').catch(() => null),
    ]);
    api.VN = { cur: String((ve && ve.version) || ''), at: '', next: '' };
    const vs = document.getElementById('ver');
    if (vs) vs.value = 'same'; // 有沒有新版:還沒接上(ver.next)
    api.D = { asof: fmt(new Date().toISOString()), projects: projects(pj), people: people(pe, se, ss), brains: brains(br) };
    // r40b 的「身份」:有 AI 或專案就是老用戶，什麼都沒有就是全新用戶
    api.real = api.D.people.some((a) => a.s.length) || api.D.projects.length > 0;
    const d = document.getElementById('data');
    if (d) d.value = api.real ? 'real' : 'new';
    startShell();
  }
  const go = () => boot().catch((e) => { const m = document.getElementById('app'); if (m) m.textContent = '讀不到 AIB 的資料,請重新整理。'; console.error(e); });
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', go); else go();
})();
