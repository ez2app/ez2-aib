// r40 左下「AI 登入」面板接帳號接力(b58db 12-15;9ad07 派工,r40 = r40b 100%)
// r40b 的面板(side40.js LBP.ai):「先用哪個(到上限就換下一個)· 每週剩多少」一份清單,每列 順序 · 帳號 · 剩多少 · 每週條,底下「+ 登入另一個帳號」。
// 資料走帳號接力同一份 acct_list(ws.js 舊頁也讀這份;18992 7f9ee9eb7c 的欄位):
//   providers[] 照 aibd 的順序;每家 accounts[] 照接力順序(第 1 組到上限換第 2 組)
//   usage[] {name five_hour | seven_day, used_pct, resets_at, observed_at, stale};state ok | limit | relogin;limited_until(到上限的那組什麼時候放出來)
// shell.js(39ac5)不改:載入後由 r40-data.js 把 LBP.ai.body 換成這裡的 body。
//   舊 aibd(沒有 acct_list)= 照舊「這個功能還沒接上」;外掛沒開 = 照樣列各家這台原本的登入,上面一句說要去「外掛」打開「多帳號接力」。
// 「+ 登入另一個帳號」還沒接(要開瀏覽器登入 / 輸入金鑰 + 本人驗證):先照 r40 規矩按了說還沒接上(lb.ai.add)。
(function () {
  'use strict';
  const NAME = { claude: 'Claude', codex: 'Codex', copilot: 'Copilot', grok: 'Grok', agy: 'Antigravity', gemini: 'Gemini' };
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const hm = (sec) => { const d = new Date(sec * 1000); return String(d.getHours()).padStart(2, '0') + ':' + String(d.getMinutes()).padStart(2, '0'); };
  const md = (ms) => { const d = new Date(ms); return (d.getMonth() + 1) + '/' + d.getDate(); };
  const when = (sec, nowS) => (new Date(sec * 1000).toDateString() === new Date(nowS * 1000).toDateString() ? '' : md(sec * 1000) + ' ') + hm(sec);
  const week = (a) => (Array.isArray(a.usage) ? a.usage : []).find((x) => x && (x.name === 'seven_day' || x.window === '7d') && typeof x.used_pct === 'number') || null;

  /** 一列:{n 名稱, s 狀態字, c ok | bad | dim, p 每週剩幾 %(條的長度), note 小字} */
  function row(pv, a, k, nowS) {
    const n = (NAME[pv] || pv) + ' ' + (a.label || (a.first ? '原本的登入' : '帳號 ' + (k + 1)));
    const w = week(a), left = w ? Math.max(0, Math.min(100, Math.round(100 - w.used_pct))) : null;
    const notes = [];
    if (w && w.stale === true && Date.parse(w.observed_at || '') > 0) notes.push(md(Date.parse(w.observed_at)) + ' ' + hm(Date.parse(w.observed_at) / 1000) + ' 量的');
    if (a.state === 'relogin') return { n, s: '要重綁', c: 'bad', p: left || 0, note: notes.join(' · ') };
    if (a.state === 'limit' || left === 0) {
      const lu = Number(a.limited_until), r = lu > nowS ? lu : w && Number(w.resets_at) > nowS ? Number(w.resets_at) : 0;
      return { n, s: '用完了' + (r ? ' · ' + when(r, nowS) + ' 恢復' : ''), c: 'bad', p: 0, note: notes.join(' · ') };
    }
    if (left === null) return { n, s: '沒量過', c: 'dim', p: 0, note: notes.join(' · ') };
    return { n, s: '剩 ' + left + '%', c: left < 15 ? 'bad' : 'ok', p: left, note: notes.join(' · ') };
  }
  /** acct_list → 照接力順序的一份清單(每家照自己的順序,家與家照 aibd 給的順序) */
  function rows(d, nowS) {
    const L = [];
    for (const P of (d && Array.isArray(d.providers) ? d.providers : [])) {
      if (!P || typeof P.provider !== 'string' || !Array.isArray(P.accounts)) continue;
      P.accounts.filter((a) => a && typeof a.id === 'string').forEach((a, k) => L.push(row(P.provider, a, k, nowS)));
    }
    return L;
  }

  const ST = { d: null, err: '', at: 0, busy: false, act: null };
  const lbAddTodo = '<button type="button" class="add" data-todo="lb.ai.add">+ 登入另一個帳號</button>';
  function body() {
    if (!ST.act) return null;
    if (ST.err === 'old') return null; // 舊 aibd:照 shell.js 原本那段(還沒接上)
    if (Date.now() - ST.at > 15000) load();
    if (!ST.d) return `<p class="demo">${ST.err ? '帳號清單讀不到(' + esc(ST.err) + ')' : '讀取中…'}</p>`;
    // 外掛沒開:每家照樣列這台原本的登入(aibd 也回這份),上面一句說要去「外掛」打開才會到上限自動換
    const off = ST.d.plugin_on ? '' : '<p class="demo">沒開「多帳號接力」:到「外掛」打開,才能登入多組帳號、到上限自動換下一組</p>';
    const R = rows(ST.d, Math.floor(Date.now() / 1000));
    const list = R.length ? R.map((r, k) => `<div class="it ord"><span class="order">${k + 1}</span><b>${esc(r.n)}</b><span class="st ${r.c}">${esc(r.s)}</span><div class="meter"><i data-st="width:${r.p}%"></i></div>${r.note ? `<small>${esc(r.note)}</small>` : ''}</div>`).join('') : '<p class="demo">還沒有登入任何帳號</p>';
    return `${off}<h4>先用哪個(到上限就換下一個)· 每週剩多少</h4>${list}${lbAddTodo}`;
  }
  async function load() {
    if (ST.busy || !ST.act) return;
    ST.busy = true;
    try { const r = await ST.act({ type: 'acct_list' }); ST.d = { plugin_on: !!(r && r.plugin_on), providers: r && Array.isArray(r.providers) ? r.providers : [] }; ST.err = ''; }
    catch (e) { const c = (e && e.code) || ''; ST.err = /unknown|not_found|HTTP 404/.test(c) ? 'old' : c || '連不上'; }
    ST.busy = false; ST.at = Date.now();
    repaint();
  }
  // 面板開著才重畫面板內容(shell.js 的 #lbp .pb;跟佈景那頁一樣的重畫法)
  function repaint() {
    const p = document.querySelector('#lbp.up');
    if (!p || p.getAttribute('aria-label') !== 'AI 登入') return;
    const b = p.querySelector('.pb'), h = body();
    if (b && h != null && b.innerHTML !== h) b.innerHTML = h;
  }
  window.r40acct = {
    init(o) { ST.act = o.act; load(); setInterval(() => { if (!document.hidden && document.querySelector('#lbp.up[aria-label="AI 登入"]')) load(); }, 30000); },
    body, _row: row, _rows: rows, // ws-static 在 vm 裡實跑
  };
  if (window.__r40acctHook) window.__r40acctHook(); // shell.js 比這支先載完時,r40-data.js 留了這支等著
})();
