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

  const ST = { d: null, err: '', at: 0, busy: false, act: null, msg: '' };
  // 「+ 登入另一個帳號」:API Key 這條接 acct_add(本人驗證走 r40-owner.js);OAuth 開瀏覽器登入還沒接(R40_TODO lb.ai.oauth)
  const lbAddTodo = '<button type="button" class="add" data-r40acadd>+ 登入另一個帳號</button>';
  function body() {
    if (!ST.act) return null;
    if (ST.err === 'old') return null; // 舊 aibd:照 shell.js 原本那段(還沒接上)
    if (Date.now() - ST.at > 15000) load();
    if (!ST.d) return `<p class="demo">${ST.err ? '帳號清單讀不到(' + esc(ST.err) + ')' : '讀取中…'}</p>`;
    // 外掛沒開:每家照樣列這台原本的登入(aibd 也回這份),上面一句說要去「外掛」打開才會到上限自動換
    const off = ST.d.plugin_on ? '' : '<p class="demo">沒開「多帳號接力」:到「外掛」打開,才能登入多組帳號、到上限自動換下一組</p>';
    const R = rows(ST.d, Math.floor(Date.now() / 1000));
    const list = R.length ? R.map((r, k) => `<div class="it ord"><span class="order">${k + 1}</span><b>${esc(r.n)}</b><span class="st ${r.c}">${esc(r.s)}</span><div class="meter"><i data-st="width:${r.p}%"></i></div>${r.note ? `<small>${esc(r.note)}</small>` : ''}</div>`).join('') : '<p class="demo">還沒有登入任何帳號</p>';
    return `${off}<h4>先用哪個(到上限就換下一個)· 每週剩多少</h4>${list}${ST.msg ? `<p class="demo">${esc(ST.msg)}</p>` : ''}${lbAddTodo}`;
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
  /* ---------- 加帳號(API Key)----------
     窗畫在外框的 #over(.ov > .box,同 r40b 其他對話窗);金鑰讀出來就清掉輸入框,送出物件拿到結果(或出錯)就刪 key,不進 console、不存 */
  const KEY_RE = /^\S{20,300}$/;
  const WHY = { acct_label: '名稱要 1–40 字', bad_acct_label: '名稱要 1–40 字', key_expired: 'Key 過期了,請再貼一次', key_invalid: 'Key 不對', duplicate: '這把 Key 已經加過了', plugin_off: '要先到「外掛」打開「多帳號接力」', page_only: '只有本人的頁面能加帳號' };
  const addable = () => (ST.d ? ST.d.providers.filter((P) => P && typeof P.provider === 'string' && P.supported !== false) : []);
  function addOpen() {
    const box = document.getElementById('over'); if (!box) return;
    const L = addable(), keyP = L.filter((P) => P.api_key !== false);
    box.innerHTML = `<div class="ov"><div class="box" role="dialog" aria-modal="true" aria-labelledby="r40aat" data-r40acdlg data-st="max-width:520px"><h2 id="r40aat">登入另一個帳號</h2>`
      + `<p class="dim">加進「多帳號接力」:第 1 組到上限,新開的席改用下一組(已開的席不換)。請確認那一家的服務條款是否允許多帳號;AIB 不替你判斷。</p>`
      + `<p><label>哪一家 <select class="pick" data-r40acf="pv">${keyP.map((P) => `<option value="${esc(P.provider)}">${esc(NAME[P.provider] || P.provider)}</option>`).join('')}</select></label></p>`
      + `<p><label><input type="radio" name="r40acm" value="oauth" disabled> OAuth 登入(開瀏覽器登入)</label> <button type="button" class="s" data-todo="lb.ai.oauth">這個功能還沒接上</button></p>`
      + `<p><label><input type="radio" name="r40acm" value="api_key" checked> API Key</label></p>`
      + `<p><label>名稱(只給你自己看)<input class="field" data-r40acf="label" maxlength="40" autocomplete="off" spellcheck="false" placeholder="例:公司帳號"></label></p>`
      + `<p><label>API Key<input class="field" type="password" data-r40acf="key" autocomplete="off" spellcheck="false"></label></p>`
      + `<p class="dim" data-r40acchk role="status"></p>`
      + `<div class="acts"><button type="button" class="s" data-r40acx>取消</button><button type="button" class="s g" data-r40acgo${keyP.length ? '' : ' disabled'}>加入(要本人驗證)</button></div></div></div>`;
    const f = box.querySelector('[data-r40acf="label"]'); if (f) f.focus();
    if (!keyP.length) box.querySelector('[data-r40acchk]').textContent = '這台的 AIB 現在沒有收 API Key 的那一家';
  }
  function addClose() { const box = document.getElementById('over'); if (box && box.querySelector('[data-r40acdlg]')) box.innerHTML = ''; }
  async function addGo() {
    const box = document.getElementById('over'), d = box && box.querySelector('[data-r40acdlg]'); if (!d || ST.adding) return;
    const chk = d.querySelector('[data-r40acchk]'), kin = d.querySelector('[data-r40acf="key"]');
    const pv = String(d.querySelector('[data-r40acf="pv"]').value || ''), label = String(d.querySelector('[data-r40acf="label"]').value || '').replace(/\s+/g, ' ').trim();
    if (!label) { chk.textContent = '名稱要寫(只給你自己看,用來分哪一組)'; return; }
    let key = String(kin.value || '').trim(); kin.value = '';
    if (!KEY_RE.test(key)) { key = ''; chk.textContent = 'API Key 看起來不對(不能有空白,長度 20–300)'; return; }
    const body = { provider: pv, label, method: 'api_key', key }, last4 = key.slice(-4); key = '';
    ST.adding = true; const go = d.querySelector('[data-r40acgo]'); go.disabled = true; go.textContent = '等你驗證…'; chk.textContent = '';
    try {
      const r = await window.r40owner.act('acct_add', body, '加入 ' + (NAME[pv] || pv) + ' 的 API Key「' + label + '」');
      delete body.key; addClose();
      ST.msg = '已加入 ' + label + '(API Key …' + String((r && r.key_last4) || last4).slice(-4) + ')';
    } catch (e) {
      delete body.key;
      const c = (e && e.code) || '', w = window.r40owner.said(e) || WHY[c] || '沒加入:' + (c || '連不上');
      if (document.getElementById('over') && !document.querySelector('[data-r40acdlg]')) { addOpen(); } // 驗證窗收掉時把加帳號的窗畫回來
      const d2 = document.querySelector('[data-r40acdlg]');
      if (d2) { d2.querySelector('[data-r40acf="pv"]').value = pv; d2.querySelector('[data-r40acf="label"]').value = label; d2.querySelector('[data-r40acchk]').textContent = w + '(Key 沒留在頁面,要再貼一次)'; d2.querySelector('[data-r40acf="key"]').focus(); const g2 = d2.querySelector('[data-r40acgo]'); g2.disabled = false; g2.textContent = '加入(要本人驗證)'; }
    } finally { delete body.key; ST.adding = false; ST.at = 0; load(); }
  }
  document.addEventListener('click', (e) => {
    const t = e.target.closest && e.target.closest('[data-r40acadd],[data-r40acx],[data-r40acgo]');
    if (!t) return;
    e.preventDefault(); e.stopImmediatePropagation();
    if (t.hasAttribute('data-r40acadd')) { if (window.r40owner) addOpen(); }
    else if (t.hasAttribute('data-r40acx')) { if (!ST.adding) addClose(); }
    else addGo();
  }, true);

  window.r40acct = {
    init(o) { ST.act = o.act; load(); setInterval(() => { if (!document.hidden && document.querySelector('#lbp.up[aria-label="AI 登入"]')) load(); }, 30000); },
    body, _row: row, _rows: rows, // ws-static 在 vm 裡實跑
  };
  if (window.__r40acctHook) window.__r40acctHook(); // shell.js 比這支先載完時,r40-data.js 留了這支等著
})();
