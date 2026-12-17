// r40 左下「AI 登入」面板接帳號接力(b58db 12-15;9ad07 派工,r40 = r40b 100%)
// r40b 的面板(side40.js LBP.ai):「先用哪個(到上限就換下一個)· 每週剩多少」一份清單,每列 順序 · 帳號 · 剩多少 · 每週條,底下「+ 登入另一個帳號」。
// 資料走帳號接力同一份 acct_list(ws.js 舊頁也讀這份;18992 7f9ee9eb7c 的欄位):
//   providers[] 照 aibd 的順序;每家 accounts[] 照接力順序(第 1 組到上限換第 2 組)
//   usage[] {name five_hour | seven_day, used_pct, resets_at, observed_at, stale};state ok | limit | relogin;limited_until(到上限的那組什麼時候放出來)
// shell.js(39ac5)不改:載入後由 r40-data.js 把 LBP.ai.body 換成這裡的 body。
//   舊 aibd(沒有 acct_list)= 照舊「這個功能還沒接上」;外掛沒開 = 照樣列各家這台原本的登入,上面一句說要去「外掛」打開「多帳號接力」。
// 「+ 登入另一個帳號」:API Key(acct_add)與 OAuth(acct_add method oauth,開瀏覽器登入);OAuth 的那幾列多一顆「重綁」(provider_relogin + account_id)。
// 順序就是唯一規則(Andy 12-15,9ad07 轉):不再有「先用 Key、訂閱當備用」的開關(18992 拿掉那支 act 與後台的自動提升 / 收回);要先用 Key 就把 Key 排到前面。
// 兩條都要本人驗證(r40-owner.js),登入那一步照 ws.js relogin():開登入頁 → Claude / Antigravity 貼回碼、其他家在登入頁輸入這裡的碼 → 每 3 秒問結果。
(function () {
  'use strict';
  const NAME = { claude: 'Claude', codex: 'Codex', copilot: 'Copilot', grok: 'Grok', agy: 'Antigravity', gemini: 'Gemini' };
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const hm = (sec) => { const d = new Date(sec * 1000); return String(d.getHours()).padStart(2, '0') + ':' + String(d.getMinutes()).padStart(2, '0'); };
  const md = (ms) => { const d = new Date(ms); return (d.getMonth() + 1) + '/' + d.getDate(); };
  const when = (sec, nowS) => (new Date(sec * 1000).toDateString() === new Date(nowS * 1000).toDateString() ? '' : md(sec * 1000) + ' ') + hm(sec);
  // 能從頁面重新登入的幾家(provider_login.rs PROVIDERS;ws.js RELOG_NAME)
  const RL = { claude: 1, codex: 1, grok: 1, copilot: 1, agy: 1 };
  const week = (a) => (Array.isArray(a.usage) ? a.usage : []).find((x) => x && (x.name === 'seven_day' || x.window === '7d') && typeof x.used_pct === 'number') || null;

  // 幾位在用(18992 d6db661e8a,9ad07):acct_list 有 seat_running {席: 帳號 id}(席實際開程式用的帳號)就照它數;舊 aibd 才讀 seats_using
  function usingN(pv, a, SR) {
    if (SR) return Object.values(SR).filter((v) => v === a.id || (a.first && v === pv + ':first')).length;
    return Number(a.seats_using) > 0 ? Number(a.seats_using) : 0;
  }
  const ACCT_MAIN = { 'zh-TW': '主帳號', en: 'Main account', ja: 'メインアカウント', ko: '기본 계정' };
  const shownLabel = (a) => { if (a.label_kind !== 'default') return a.label; const l = String((document.documentElement && document.documentElement.lang) || 'zh-TW'); return ACCT_MAIN[l] || ACCT_MAIN[l.split('-')[0]] || a.label; };
  /** 一列:{n 名稱, s 狀態字, c ok | bad | dim, p 每週剩幾 %(條的長度), note 小字} */
  function row(pv, a, k, nowS, SR) {
    // r42(18992 label_kind):列上的名字,aibd 預設名照這一頁的語言;刪除 / 重綁 / 停用的確認字(del / rl / dz)照原名
    const n = (NAME[pv] || pv) + ' ' + (shownLabel(a) || (a.first ? '原本的登入' : '帳號 ' + (k + 1)));
    const del = !a.first ? { pv, id: a.id, label: a.label || '帳號 ' + (k + 1), key: a.method === 'api_key' } : null;
    const rl = a.method !== 'api_key' && RL[pv] ? { pv, id: a.id, label: a.label || (a.first ? '原本的登入' : '帳號 ' + (k + 1)), browser: typeof a.browser === 'string' ? a.browser : '' } : null;
    const w = week(a), left = w ? Math.max(0, Math.min(100, Math.round(100 - w.used_pct))) : null;
    const notes = [];
    if (w && w.stale === true && Date.parse(w.observed_at || '') > 0) notes.push(md(Date.parse(w.observed_at)) + ' ' + hm(Date.parse(w.observed_at) / 1000) + ' 量的');
    // 緊急停用(18992 42e4ee1177):停用的 aibd 也報 state limit,先看 disabled_at
    const dz = { pv, id: a.id, label: a.label || (a.first ? '原本的登入' : '帳號 ' + (k + 1)), key: a.method === 'api_key', using: usingN(pv, a, SR), off: Number(a.disabled_at) > 0 };
    if (dz.off) return { n, s: '已停用 · ' + when(Number(a.disabled_at), nowS), c: 'bad', p: 0, note: notes.join(' · '), rl, del, dz };
    if (a.state === 'relogin') return { n, s: '要重綁', c: 'bad', p: left || 0, note: notes.join(' · '), rl, del, dz };
    // 9ad07 12-15(Andy):limited_until 還沒到 = 到上限(含 18992 讀到 regain 到 2027-01-01 的),aibd 的 state 還寫 ok 也一樣
    if (a.state === 'limit' || left === 0 || Number(a.limited_until) > nowS) {
      const lu = Number(a.limited_until), r = lu > nowS ? lu : w && Number(w.resets_at) > nowS ? Number(w.resets_at) : 0;
      return { n, s: '用完了' + (r ? ' · ' + when(r, nowS) + ' 恢復' : ''), c: 'bad', p: 0, note: notes.join(' · '), rl, del, dz };
    }
    if (left === null) return { n, s: '沒量過', c: 'dim', p: 0, note: notes.join(' · '), rl, del, dz };
    return { n, s: '剩 ' + left + '%', c: left < 15 ? 'bad' : 'ok', p: left, note: notes.join(' · '), rl, del, dz };
  }
  /** acct_list → 照接力順序的一份清單(每家照自己的順序,家與家照 aibd 給的順序) */
  function rows(d, nowS) {
    const L = [], SR = d && d.seat_running && typeof d.seat_running === 'object' && !Array.isArray(d.seat_running) && Object.keys(d.seat_running).length ? d.seat_running : null;
    for (const P of (d && Array.isArray(d.providers) ? d.providers : [])) {
      if (!P || typeof P.provider !== 'string' || !Array.isArray(P.accounts)) continue;
      P.accounts.filter((a) => a && typeof a.id === 'string').forEach((a, k) => L.push(row(P.provider, a, k, nowS, SR)));
    }
    return L;
  }

  const ST = { d: null, err: '', at: 0, busy: false, act: null, get: null, msg: '', rows: [], lease: [], leaseOk: new Set() }; // lease = 停用後手上還有測試機的席(顯眼列著,按「知道了」才收)
  // 「+ 登入另一個帳號」:API Key 與 OAuth 都接 acct_add(本人驗證走 r40-owner.js)
  const lbAddTodo = '<button type="button" class="add" data-r40acadd>+ 登入另一個帳號</button>';
  const RLB = 'background:none;border:0;padding:0;color:var(--gold);font:inherit;cursor:pointer;text-decoration:underline';
  function body() {
    if (!ST.act) return null;
    if (ST.err === 'old') return null; // 舊 aibd:照 shell.js 原本那段(還沒接上)
    if (Date.now() - ST.at > 15000) load();
    if (!ST.d) return `<p class="demo">${ST.err ? '帳號清單讀不到(' + esc(ST.err) + ')' : '讀取中…'}</p>`;
    // 外掛沒開:每家照樣列這台原本的登入(aibd 也回這份),上面一句說要去「外掛」打開才會到上限自動換
    const off = ST.d.plugin_on ? '' : '<p class="demo">沒開「多帳號接力」:到「外掛」打開,才能登入多組帳號、到上限自動換下一組</p>';
    const R = rows(ST.d, Math.floor(Date.now() / 1000));
    ST.rows = R;
    const allOff = (ST.d.providers || []).filter((P) => P && P.all_disabled).map((P) => `<p class="demo bad">${esc(NAME[P.provider] || P.provider)} 的帳號都停用了;要開新席,先重新啟用一組</p>`).join('');
    const busy = LG.cur && !LG.cur.done;
    // 每組的動作在小字那一行,展開就看得到(Andy 12-15:緊急停用 / 刪除);停用不要指紋、重新啟用要(18992 42e4ee1177);主帳號沒有刪除
    const acts = (r, k) => [r.rl ? `<button type="button" data-r40rl="${k}" data-st="${RLB}"${busy ? ' disabled' : ''}>重綁</button>` : '', (r.dz.off ? `<button type="button" data-r40en="${k}" data-st="${RLB}">重新啟用</button>` : `<button type="button" data-r40dis="${k}" data-st="${RLB};color:var(--red)">緊急停用</button>`), r.del ? `<button type="button" data-r40rm="${k}" data-st="${RLB};color:var(--red)">刪除</button>` : ''].filter(Boolean).join(' · ');
    const list = R.length ? R.map((r, k) => `<div class="it ord"><span class="order">${k + 1}</span><b>${esc(r.n)}</b><span class="st ${r.c}">${esc(r.s)}</span><div class="meter"><i data-st="width:${r.p}%"></i></div><small>${r.note ? esc(r.note) + ' · ' : ''}${acts(r, k)}</small></div>`).join('') : '<p class="demo">還沒有登入任何帳號</p>';
    return `${off}<h4>先用哪個(到上限就換下一個)· 每週剩多少</h4>${allOff}${list}${ST.lease && ST.lease.length ? `<div class="demo bad" role="alert"><b>還有測試機被拿著</b>${ST.lease.map((l) => `<div>${esc(l)}</div>`).join('')}<button type="button" data-r40leaseok>知道了</button></div>` : ''}${ST.msg ? `<p class="demo${ST.bad ? ' bad' : ''}" role="status">${esc(ST.msg)}</p>` : ''}${lbAddTodo}`;
  }
  async function load() {
    if (ST.busy || !ST.act) return;
    ST.busy = true;
    try { const r = await ST.act({ type: 'acct_list' }); ST.d = { plugin_on: !!(r && r.plugin_on), providers: r && Array.isArray(r.providers) ? r.providers : [], seat_running: r && r.seat_running && typeof r.seat_running === 'object' && !Array.isArray(r.seat_running) ? r.seat_running : null }; ST.err = ''; }
    catch (e) { const c = (e && e.code) || ''; ST.err = /unknown|not_found|HTTP 404/.test(c) ? 'old' : c || '連不上'; }
    ST.busy = false; ST.at = Date.now();
    repaint();
    leaseFromBook();
  }
  // 重新整理後:acct_list 每個帳號的 lease_left ["seat_…"](18992 d6151f7da9;只記停用那一刻還拿著測試機的席，重新啟用就消失)
  // 再用 /api/v1/hosts 即時對一次，只列現在還對得上的;沒有這欄 / null / 對不到 = 不顯示。按過「知道了」的這一頁不再列
  async function leaseFromBook() {
    if (!ST.d || ST.lease.length || !ST.get) return;
    const want = [];
    for (const P of ST.d.providers) for (const a of (P && Array.isArray(P.accounts) ? P.accounts : [])) if (a && Array.isArray(a.lease_left)) for (const x of a.lease_left) if (typeof x === 'string' && x && !want.includes(x)) want.push(x);
    if (!want.length) return;
    const hosts = await ST.get('/api/v1/hosts').then((r) => (Array.isArray(r && r.hosts) ? r.hosts : []), () => []);
    const L = want.map((x) => { const h = hostsOn(hosts, x); return h.length ? leaseLine(x, h) : ''; }).filter((l) => l && !ST.leaseOk.has(l));
    if (L.length && !ST.lease.length) { ST.lease = L; repaint(); }
  }
  // 哪一格開著(9ad07 12-17 r41 修):不能只比 aria-label,r40-i18n 換語系會把它換成 en / ja / ko,比不到就不重畫
  //   左下那格 #lbp 看 shell.js 的 LBC;整頁 .lbfull 沒有記哪一格，就收中文原字或四語表(r40i18n._T)裡它的譯字
  const lbIs = (p, k = 'ai', zh = 'AI 登入') => { if (!p) return false; if (p.id === 'lbp' && typeof LBC !== 'undefined') return LBC === k; const l = p.getAttribute('aria-label'), T = window.r40i18n && window.r40i18n._T && window.r40i18n._T[zh]; return l === zh || (Array.isArray(T) && T.includes(l)); }; // eslint-disable-line no-undef
  const lbOpenEl = () => [...document.querySelectorAll('#lbp.up, .lbfull')].find((p) => lbIs(p)) || null;
  // 面板開著才重畫面板內容(shell.js 的 #lbp .pb;跟佈景那頁一樣的重畫法)
  function repaint() {
    const p = document.querySelector('#lbp.up');
    if (!p || !lbIs(p)) return;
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
    const L = addable(), keyP = L.filter((P) => P.api_key !== false), oaP = L.filter((P) => RL[P.provider]);
    ADD.L = L;
    box.innerHTML = `<div class="ov"><div class="box" role="dialog" aria-modal="true" aria-labelledby="r40aat" data-r40acdlg data-st="max-width:520px"><h2 id="r40aat">登入另一個帳號</h2>`
      + `<p class="dim">加進「多帳號接力」:第 1 組到上限,新開的席改用下一組(已開的席不換)。請確認那一家的服務條款是否允許多帳號;AIB 不替你判斷。</p>`
      + `<p><label>哪一家 <select class="pick" data-r40acf="pv">${(oaP.length ? L.filter((P) => RL[P.provider] || P.api_key !== false) : keyP).map((P) => `<option value="${esc(P.provider)}">${esc(NAME[P.provider] || P.provider)}</option>`).join('')}</select></label></p>`
      + `<p><label><input type="radio" name="r40acm" value="oauth"${oaP.length ? ' checked' : ' disabled'}> OAuth 登入(開瀏覽器登入)</label></p>`
      + `<p><label><input type="radio" name="r40acm" value="api_key"${oaP.length ? '' : ' checked'}${keyP.length ? '' : ' disabled'}> API Key</label></p>`
      + `<p><label>名稱(只給你自己看)<input class="field" data-r40acf="label" maxlength="40" autocomplete="off" spellcheck="false" placeholder="例:公司帳號"></label></p>`
      + `<p data-r40ackey><label>API Key<input class="field" type="password" data-r40acf="key" autocomplete="off" spellcheck="false"></label></p>`
      + `<p class="dim" data-r40acchk role="status"></p>`
      + `<div class="acts"><button type="button" class="s" data-r40acx>取消</button><button type="button" class="s g" data-r40acgo${keyP.length || oaP.length ? '' : ' disabled'}>加入(要本人驗證)</button></div></div></div>`;
    const f = box.querySelector('[data-r40acf="label"]'); if (f) f.focus();
    addSync();
    if (!keyP.length && !oaP.length) box.querySelector('[data-r40acchk]').textContent = '這台的 AIB 現在沒有可以加帳號的那一家';
  }
  // 選 OAuth 收起 Key 那格;這一家不收 Key / 不能從頁面登入 ⇒ 那個選項灰掉,改選另一個
  const ADD = { L: [] };
  function addSync() {
    const d = document.querySelector('[data-r40acdlg]'); if (!d) return;
    const pv = String(d.querySelector('[data-r40acf="pv"]').value || ''), P = ADD.L.find((x) => x.provider === pv) || {};
    const ro = d.querySelector('input[name=r40acm][value=oauth]'), rk = d.querySelector('input[name=r40acm][value=api_key]');
    ro.disabled = !RL[pv]; rk.disabled = P.api_key === false;
    if (ro.checked && ro.disabled && !rk.disabled) rk.checked = true;
    if (rk.checked && rk.disabled && !ro.disabled) ro.checked = true;
    const k = d.querySelector('[data-r40ackey]'); k.hidden = !rk.checked;
    if (!rk.checked) d.querySelector('[data-r40acf="key"]').value = '';
  }
  function addClose() { const box = document.getElementById('over'); if (box && box.querySelector('[data-r40acdlg]')) box.innerHTML = ''; }
  async function addGo() {
    const box = document.getElementById('over'), d = box && box.querySelector('[data-r40acdlg]'); if (!d || ST.adding) return;
    const chk = d.querySelector('[data-r40acchk]'), kin = d.querySelector('[data-r40acf="key"]');
    const pv = String(d.querySelector('[data-r40acf="pv"]').value || ''), label = String(d.querySelector('[data-r40acf="label"]').value || '').replace(/\s+/g, ' ').trim();
    if (!label) { chk.textContent = '名稱要寫(只給你自己看,用來分哪一組)'; return; }
    if ((d.querySelector('input[name=r40acm]:checked') || {}).value === 'oauth') { kin.value = ''; addClose(); return login('acct_add', { provider: pv, label, method: 'oauth' }, { pv, label, add: true }); }
    let key = String(kin.value || '').trim(); kin.value = '';
    if (!KEY_RE.test(key)) { key = ''; chk.textContent = 'API Key 看起來不對(不能有空白,長度 20–300)'; return; }
    const body = { provider: pv, label, method: 'api_key', key }, last4 = key.slice(-4); key = '';
    ST.adding = true; const go = d.querySelector('[data-r40acgo]'); go.disabled = true; go.textContent = '等你驗證…'; chk.textContent = '';
    try {
      const r = await window.r40owner.act('acct_add', body, '加入 ' + (NAME[pv] || pv) + ' 的 API Key「' + label + '」');
      delete body.key; addClose();
      ST.bad = false; ST.msg = '已加入 ' + label + '(API Key …' + String((r && r.key_last4) || last4).slice(-4) + ')';
    } catch (e) {
      delete body.key;
      const c = (e && e.code) || '', w = window.r40owner.said(e) || WHY[c] || '沒加入:' + (c || '連不上');
      if (document.getElementById('over') && !document.querySelector('[data-r40acdlg]')) { addOpen(); } // 驗證窗收掉時把加帳號的窗畫回來
      const d2 = document.querySelector('[data-r40acdlg]');
      if (d2) { d2.querySelector('[data-r40acf="pv"]').value = pv; d2.querySelector('[data-r40acf="label"]').value = label; d2.querySelector('[data-r40acchk]').textContent = w + '(Key 沒留在頁面,要再貼一次)'; d2.querySelector('[data-r40acf="key"]').focus(); const g2 = d2.querySelector('[data-r40acgo]'); g2.disabled = false; g2.textContent = '加入(要本人驗證)'; }
    } finally { delete body.key; ST.adding = false; ST.at = 0; load(); }
  }
  /* ---------- OAuth 登入(加一組 / 重綁)----------
     照 ws.js relogin():本人驗證 → aibd 起那一家自己的登入程式、回登入頁網址(只回這一次,不存)→ 開登入頁
     → paste(Claude / Antigravity):登入頁授權後給一組碼,貼回來送 provider_relogin_code;device(其他家):這裡顯示碼,到登入頁輸入
     → 每 3 秒 provider_relogin_state,ok / failed / 10 分鐘到。登入窗畫在 #over(.ov > .box);「收起」只收窗,這一輪照跑、結果寫在面板。
     沒有取消登入的 act:這一輪 10 分鐘內沒登完 aibd 自己結束。網址、碼都不進 console、不存。 */
  const LWHY = {
    provider: '這一家還不能從頁面登入', login_in_parent: '預覽版不開瀏覽器登入,請到正式版 AIB 的 AI 登入加或重綁', login_not_tried_here: '這一版 AIB 在 Windows 先只支援 Claude,這一家要等下一版',
    login_running: '已經有一輪登入在跑', login_cooling: '剛登入過,30 秒後再按', provider_not_listed: '這台的開席清單沒有這一家', no_account: '這一組帳號找不到了',
    login_not_started: '登入程式開不起來', url_host_refused: '登入程式給的網址不是官方登入頁,沒有轉給你', no_url: '登入程式沒給登入網址',
    timeout: '10 分鐘內沒登入完,這一輪結束了', exit_not_0: '登入沒成功(登入程式回報失敗)', not_logged_in: '登入程式結束了,但還是沒有登入', code: '碼要 8–512 個字、不能有空白,只能送一次', login_id: '這一輪登入找不到了',
    too_many: '這一家已經加滿了', label_taken: '這個名稱已經用過了', not_supported: '這一家不能這樣加',
  };
  const lwhy = (c) => LWHY[c] || WHY[c] || (c ? '(' + c + ')' : '連不上');
  const okUrl = (u) => (typeof u === 'string' && /^https:\/\/[a-z0-9.-]+\//i.test(u) ? u : '');
  const CODE_OK = /^\S{8,512}$/;
  const LG = { cur: null };
  function lgDone(msg, bad) { const L = LG.cur; if (L) L.done = true; lgClose(); ST.msg = msg; ST.bad = !!bad; ST.at = 0; load(); repaint(); }
  function lgClose() { const box = document.getElementById('over'); if (box && box.querySelector('[data-r40lg]')) box.innerHTML = ''; }
  function lgDraw() {
    const L = LG.cur, box = document.getElementById('over'); if (!L || L.done || L.hidden || !box) return;
    const auto = L.mode === 'device' && L.dcode && L.url.includes(L.dcode);
    const steps = L.mode === 'device' ? (auto ? ['打開登入頁,按授權(碼已經帶在網址裡)', '授權完這裡會自己更新'] : ['打開登入頁', '在登入頁的輸入框輸入這組碼', '按授權,完成後這裡會自己更新']) : ['打開登入頁,登入後按授權', '登入頁會給一組碼,貼到下面送出', '完成後這裡會自己更新'];
    const code = L.mode === 'device' ? (auto || !L.dcode ? '' : `<p data-st="margin:8px 0">登入碼:<span class="sc">${esc(L.dcode)}</span> <button type="button" class="s" data-r40lgcp>${L.copied ? '再複製一次' : '複製碼'}</button></p>`)
      : L.sent ? '<p class="dim">碼已送出,等登入完成…</p>' : `<p><label>登入頁給的碼<input class="field" data-r40lgcode autocomplete="off" spellcheck="false"></label></p><p><button type="button" class="s g" data-r40lgsend${L.busy ? ' disabled' : ''}>送出碼</button></p>`;
    box.innerHTML = `<div class="ov"><div class="box" role="dialog" aria-modal="true" aria-labelledby="r40lgt" data-r40lg data-st="max-width:520px"><h2 id="r40lgt">登入 ${esc(L.N)} 帳號「${esc(L.label)}」</h2>`
      + `<ol>${steps.map((t) => `<li>${esc(t)}</li>`).join('')}</ol>`
      + `<p><a class="s g" data-st="text-decoration:none;display:inline-flex;align-items:center" href="${esc(L.url)}" target="_blank" rel="noopener noreferrer">打開 ${esc(L.N)} 登入頁</a></p>${code}`
      + `<p class="${L.bad ? 'bad' : 'dim'}" data-r40lgst role="status">${esc(L.msg || '')}</p>`
      + `<div class="acts"><button type="button" class="s" data-r40lgx>收起(這一輪照跑,結果寫在 AI 登入)</button></div></div></div>`;
    const i = box.querySelector('[data-r40lgcode]'); if (i) i.focus();
  }
  async function login(type, body, o) {
    if ((LG.cur && !LG.cur.done) || !window.r40owner) return;
    const N = NAME[o.pv] || o.pv, L = LG.cur = { pv: o.pv, N, label: o.label, msg: '', bad: false };
    repaint();
    let r;
    try { r = await window.r40owner.act(type, body, (o.add ? '加入 ' : '重綁 ') + N + ' 帳號「' + o.label + '」(OAuth)'); }
    catch (e) {
      const b = (e && e.body) || {};
      if (o.add && b.done) return lgDone('帳號「' + o.label + '」已加入;瀏覽器登入沒開始:' + lwhy(b.login_reason), true);
      const w = window.r40owner.said(e) || lwhy(e && e.code);
      if (o.add) { L.done = true; addOpen(); const d = document.querySelector('[data-r40acdlg]'); if (d) { d.querySelector('[data-r40acf="pv"]').value = o.pv; d.querySelector('[data-r40acf="label"]').value = o.label; addSync(); d.querySelector('[data-r40acchk]').textContent = '沒加入:' + w; } repaint(); return; }
      return lgDone('沒重綁 ' + N + '「' + o.label + '」:' + w, true);
    }
    const url = okUrl(r && r.url);
    if (!url || !r.login_id) return lgDone((o.add ? '帳號「' + o.label + '」已加入;' : '') + '瀏覽器登入沒開始:' + lwhy((r && r.login_reason) || 'no_url'), true);
    Object.assign(L, { id: String(r.login_id), url, mode: r.mode === 'device' ? 'device' : 'paste', dcode: r.device_code ? String(r.device_code) : '' });
    lgDraw();
    let opened = false;
    if (o.browser) opened = !!(await ST.act({ type: 'provider_relogin_open', login_id: L.id, url, browser: o.browser }).catch(() => null));
    if (!opened) { try { window.open(url, '_blank', 'noopener,noreferrer'); } catch (_) { /* 擋了就按登入窗裡的連結 */ } }
    const until = Date.now() + 610000;
    for (;;) {
      await new Promise((ok) => setTimeout(ok, 3000));
      if (LG.cur !== L || L.done) return;
      const q = await ST.act({ type: 'provider_relogin_state', login_id: L.id }).catch(() => null), st = q && String(q.state || '');
      if (st === 'ok') return lgDone('已登入 ' + N + ' 帳號「' + o.label + '」');
      if (st === 'failed' || Date.now() > until) return lgDone((o.add ? '帳號「' + o.label + '」已加入,但' : '') + '沒登入成功:' + lwhy(q ? String(q.reason || 'exit_not_0') : 'timeout'), true);
    }
  }
  async function lgSend() {
    const L = LG.cur, box = document.getElementById('over'), i = box && box.querySelector('[data-r40lgcode]');
    if (!L || L.busy || !i) return;
    let c = String(i.value || '').trim(); i.value = '';
    if (!CODE_OK.test(c)) { c = ''; L.msg = lwhy('code'); L.bad = true; return lgDraw(); }
    L.busy = true; L.msg = ''; lgDraw();
    try { await ST.act({ type: 'provider_relogin_code', login_id: L.id, code: c }); L.sent = true; L.bad = false; }
    catch (e) { L.msg = lwhy(e && e.code); L.bad = true; }
    c = ''; L.busy = false; lgDraw();
  }
  /* ---------- 刪除一組(acct_remove,本人驗證)----------
     先出 r40b 的確認窗(.ov > .sys),按「刪除」才送;字照 ws.js 帳號接力的刪除確認 */
  let rmAt = null;
  function rmAsk(r) {
    const box = document.getElementById('over'); if (!box || !r || !r.del || !window.r40owner) return;
    rmAt = r.del;
    box.innerHTML = `<div class="ov"><div class="sys" role="dialog" aria-modal="true" aria-labelledby="r40rmt" data-r40rmdlg><h2 id="r40rmt">刪除 ${esc(r.n)}</h2>`
      + `<p>確定刪除「${esc(r.del.label)}」?這組的登入${r.del.key ? '與金鑰' : ''}會真的刪掉,不能救回。</p>`
      + `<div class="acts"><button class="s" type="button" data-r40rmno>取消</button><button class="s red" type="button" data-r40rmok>刪除(要本人驗證)</button></div></div></div>`;
    box.querySelector('[data-r40rmno]').focus();
  }
  function rmShut() { const box = document.getElementById('over'); if (box && box.querySelector('[data-r40rmdlg]')) box.innerHTML = ''; }
  async function rmGo() {
    const d = rmAt; if (!d) return;
    rmAt = null; rmShut();
    const N = NAME[d.pv] || d.pv;
    try { await window.r40owner.act('acct_remove', { provider: d.pv, id: d.id }, '刪除 ' + N + ' 帳號「' + d.label + '」'); ST.msg = '已刪除 ' + N + ' 帳號「' + d.label + '」'; ST.bad = false; }
    catch (e) { ST.msg = '沒刪除「' + d.label + '」:' + (window.r40owner.said(e) || lwhy(e && e.code)); ST.bad = true; }
    ST.at = 0; load(); repaint();
  }
  document.addEventListener('click', (e) => {
    const g = e.target.closest && e.target.closest('[data-r40rm],[data-r40rmno],[data-r40rmok]');
    if (!g) return;
    e.preventDefault(); e.stopImmediatePropagation();
    if (g.hasAttribute('data-r40rm')) rmAsk(ST.rows[+g.dataset.r40rm]);
    else if (g.hasAttribute('data-r40rmno')) { rmAt = null; rmShut(); }
    else rmGo();
  }, true);
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && document.querySelector('[data-r40rmdlg]')) { e.preventDefault(); e.stopImmediatePropagation(); rmAt = null; rmShut(); } }, true);
  /* ---------- 緊急停用 / 重新啟用(18992 42e4ee1177;確認窗 afb95 定案、18992 1493ca73d9 / ec66855e07)----------
     停用:先送 dry(不動任何東西)拿 said / 在用它的席 / 能不能接續 → 確認窗:said 逐行照印(不自己加字,afb95 N2)、逐席列忙什麼、
     「一併停下正在用它的席」預設勾、「停完直接換下一個帳號接續」預設不勾(只在 rejoin_can 且停席勾著時能勾);勾選一變就重送 dry(said 會不同)
     確定送 {provider, id, stop_seats, rejoin};回來的 seats[]:沒接續的寫 aibd 的 said(沒有就「帳號停用,等換帳號」),手上有測試機的顯眼列出哪一席、哪台
     舊 aibd 不認 dry ⇒ 只寫「新開的席、接力都不再用它」,照舊送 {provider, id}
     重新啟用:acct_enable 兩段式(202 + ticket → 本人驗證 → 帶 ticket),走 r40owner */
  const BUSY = { lease_held_or_queued: '手上有測試機或在排隊', receipt_in_flight: '有收據還在跑', background_work: '背景還有工作在跑', procs_unread: '有程式的輸出還沒讀' };
  const sc = (s) => '@' + String(s || '').replace(/^seat_/, '').slice(0, 5);
  let dzAt = null;
  function dzDraw() {
    const box = document.getElementById('over'), z = dzAt; if (!box || !z) return;
    const D = z.dry, seats = D && Array.isArray(D.seats) ? D.seats : [], said = D && Array.isArray(D.said) ? D.said : [];
    const canRe = !!(D && D.rejoin_can) && z.stop;
    if (!canRe) z.rejoin = false;
    const mid = z.loading ? '<p>讀取中…</p>' : z.err ? `<p class="bad">${esc(z.err)}</p>` : !D ? `<p>新開的席、接力都不再用「${esc(z.label)}」。</p>`
      : said.map((l) => `<p>${esc(l)}</p>`).join('')
        + (seats.length ? `<ul>${seats.map((x) => { const b = (Array.isArray(x.busy) ? x.busy : []).map((k) => BUSY[k] || '').filter(Boolean); return `<li>${esc(sc(x.seat))}${x.in_turn ? ' · 這一輪還在做' : ''}${b.length ? ' · ' + esc(b.join('、')) : ''}</li>`; }).join('')}</ul>` : '')
        + `<label class="ck"><input type="checkbox" data-r40dzstop${z.stop ? ' checked' : ''}> 一併停下正在用它的席</label>`
        + `<label class="ck"><input type="checkbox" data-r40dzre${z.rejoin ? ' checked' : ''}${canRe ? '' : ' disabled'}> 停完直接換下一個帳號接續</label>`;
    box.innerHTML = `<div class="ov"><div class="sys" role="dialog" aria-modal="true" aria-labelledby="r40dzt" data-r40dzdlg><h2 id="r40dzt">緊急停用 ${esc(z.n)}</h2>${mid}`
      + '<p><small>之後要再用,按「重新啟用」(要本人驗證)。</small></p>'
      + `<div class="acts"><button class="s" type="button" data-r40dzno>取消</button><button class="s red" type="button" data-r40dzok${z.loading || z.err ? ' disabled' : ''}>停用</button></div></div></div>`;
  }
  async function dzDry() {
    const z = dzAt; if (!z) return;
    z.loading = true; z.err = ''; dzDraw();
    try { const r = await window.r40owner.act('acct_disable', { provider: z.pv, id: z.id, dry: true, stop_seats: z.stop }, '停用前先看會影響誰'); if (dzAt !== z) return; z.dry = r && typeof r === 'object' && Array.isArray(r.said) ? r : null; }
    catch (e) { if (dzAt !== z) return; const c = String((e && (e.code || (e.body && e.body.reason))) || ''); if (/bad_acct_disable|unknown/.test(c)) z.dry = null; else z.err = '讀不到停用前的資料:' + dzWhy(e); } // 舊 aibd 不認 dry
    z.loading = false; dzDraw();
  }
  function dzAsk(r) {
    const box = document.getElementById('over'); if (!box || !r || !r.dz || r.dz.off || !window.r40owner) return;
    dzAt = Object.assign({}, r.dz, { n: r.n, stop: true, rejoin: false, dry: undefined, loading: true, err: '' });
    dzDraw(); dzDry(); const b = box.querySelector('[data-r40dzno]'); if (b) b.focus();
  }
  function dzShut() { const box = document.getElementById('over'); if (box && box.querySelector('[data-r40dzdlg]')) box.innerHTML = ''; }
  const dzWhy = (e) => window.r40owner.said(e) || (e && /unknown_act|HTTP 404/.test(String(e.code || '')) ? '這台 AIB 還沒有這個功能' : lwhy(e && e.code));
  // 停完的每一席:接續了 / 沒接續(aibd 的 said)/ 有勾接續但手上有測試機 / 手上有測試機(哪一台,讀 /api/v1/hosts 的 seat:去掉 seat_ 後兩邊互比開頭,18992 12-16)
  async function dzAfter(seats) {
    const left = seats.filter((x) => x && x.lease_left), hosts = left.length && ST.get ? await ST.get('/api/v1/hosts').then((r) => (Array.isArray(r && r.hosts) ? r.hosts : []), () => []) : [];
    const lines = seats.map((x) => { const w = x.rejoined ? '已換下一個帳號接續' : x.rejoin_failed === 'lease_held' ? '有勾接續,但它手上有測試機,要先由人放掉才接' : x.rejoin_failed === 'stopped_for_disabled_account' ? '帳號停用,等換帳號' : String(x.said || '') || (x.stopped ? '帳號停用,等換帳號' : '');
      return sc(x.seat) + (w ? ':' + w : ''); });
    ST.lease = left.map((x) => leaseLine(x.seat, hostsOn(hosts, x.seat)));
    return lines;
  }
  const bare = (v) => String(v || '').replace(/^seat_/, '');
  const hostsOn = (hosts, s) => { const k = bare(s); return hosts.filter((h) => { const o = h && bare(h.seat); return o && k && (o.startsWith(k) || k.startsWith(o)); }).map((h) => String(h.name || h.id || '')).filter(Boolean); };
  const leaseLine = (seat, h) => sc(seat) + ' 手上有測試機' + (h.length ? '「' + h.join('」「') + '」' : '') + ',請人看';
  async function dzGo() {
    const z = dzAt; if (!z || z.loading || z.err) return;
    dzAt = null; dzShut();
    const N = NAME[z.pv] || z.pv;
    try {
      const body = z.dry ? { provider: z.pv, id: z.id, stop_seats: z.stop, rejoin: !!(z.rejoin && z.stop && z.dry.rejoin_can) } : { provider: z.pv, id: z.id };
      const r = await window.r40owner.act('acct_disable', body, '停用 ' + N + ' 帳號「' + z.label + '」');
      const seats = r && Array.isArray(r.seats) ? r.seats : [], on = r && Array.isArray(r.seats_on) ? r.seats_on : [];
      const L = seats.length ? await dzAfter(seats) : [];
      ST.msg = r && r.nothing ? N + '「' + z.label + '」本來就停用了' : '已停用 ' + N + '「' + z.label + '」' + (L.length ? ';' + L.join(';') : on.length ? ';還有 ' + on.length + ' 位 AI 在用它(' + on.map(sc).join('、') + ')' : '');
      ST.bad = false;
    } catch (e) { ST.msg = '沒停用「' + z.label + '」:' + dzWhy(e); ST.bad = true; }
    ST.at = 0; load(); repaint();
  }
  async function enGo(r) {
    const z = r && r.dz; if (!z || !z.off || !window.r40owner) return;
    const N = NAME[z.pv] || z.pv;
    try {
      const x = await window.r40owner.act('acct_enable', { provider: z.pv, id: z.id }, '重新啟用 ' + N + ' 帳號「' + z.label + '」');
      ST.msg = x && x.nothing ? N + '「' + z.label + '」本來就沒停用' : '已重新啟用 ' + N + '「' + z.label + '」'; ST.bad = false;
    } catch (e) { ST.msg = '沒重新啟用「' + z.label + '」:' + dzWhy(e); ST.bad = true; }
    ST.at = 0; load(); repaint();
  }
  document.addEventListener('click', (e) => {
    const g = e.target.closest && e.target.closest('[data-r40dis],[data-r40dzno],[data-r40dzok],[data-r40en],[data-r40leaseok]');
    if (!g) return;
    e.preventDefault(); e.stopImmediatePropagation();
    if (g.hasAttribute('data-r40dis')) dzAsk(ST.rows[+g.dataset.r40dis]);
    else if (g.hasAttribute('data-r40leaseok')) { for (const l of ST.lease) ST.leaseOk.add(l); ST.lease = []; repaint(); }
    else if (g.hasAttribute('data-r40en')) enGo(ST.rows[+g.dataset.r40en]);
    else if (g.hasAttribute('data-r40dzno')) { dzAt = null; dzShut(); }
    else dzGo();
  }, true);
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && document.querySelector('[data-r40dzdlg]')) { e.preventDefault(); e.stopImmediatePropagation(); dzAt = null; dzShut(); } }, true);
  document.addEventListener('change', (e) => { if (e.target && e.target.closest && e.target.closest('[data-r40acdlg]')) addSync(); }, true);
  document.addEventListener('change', (e) => { const t = e.target, z = dzAt; if (!z || !t || !t.closest || !t.closest('[data-r40dzdlg]')) return; if (t.hasAttribute('data-r40dzstop')) { z.stop = t.checked; if (!z.stop) z.rejoin = false; dzDry(); } else if (t.hasAttribute('data-r40dzre')) { z.rejoin = t.checked; dzDraw(); } }, true);
  document.addEventListener('click', (e) => {
    const g = e.target.closest && e.target.closest('[data-r40rl],[data-r40lgx],[data-r40lgsend],[data-r40lgcp]');
    if (!g) return;
    e.preventDefault(); e.stopImmediatePropagation();
    if (g.hasAttribute('data-r40rl')) { const r = ST.rows[+g.dataset.r40rl]; if (r && r.rl && !(LG.cur && !LG.cur.done)) login('provider_relogin', { provider: r.rl.pv, account_id: r.rl.id }, r.rl); }
    else if (g.hasAttribute('data-r40lgx')) { if (LG.cur) LG.cur.hidden = true; lgClose(); ST.msg = '登入那一輪還在跑,登入完這裡會更新'; ST.bad = false; repaint(); }
    else if (g.hasAttribute('data-r40lgsend')) lgSend();
    else { const L = LG.cur; if (L && L.dcode && navigator.clipboard) navigator.clipboard.writeText(L.dcode).then(() => { L.copied = true; lgDraw(); }, () => {}); }
  }, true);
  document.addEventListener('keydown', (e) => { if (e.key === 'Enter' && e.target && e.target.matches && e.target.matches('[data-r40lgcode]')) { e.preventDefault(); lgSend(); } }, true);
  document.addEventListener('click', (e) => {
    const t = e.target.closest && e.target.closest('[data-r40acadd],[data-r40acx],[data-r40acgo]');
    if (!t) return;
    e.preventDefault(); e.stopImmediatePropagation();
    if (t.hasAttribute('data-r40acadd')) { if (window.r40owner) addOpen(); }
    else if (t.hasAttribute('data-r40acx')) { if (!ST.adding) addClose(); }
    else addGo();
  }, true);

  window.r40acct = { _lbIs: lbIs, _repaint: repaint,
    init(o) { ST.act = o.act; ST.get = o.get || null; load(); setInterval(() => { if (!document.hidden && lbIs(document.querySelector('#lbp.up'))) load(); }, 30000); },
    body, _row: row, _rows: rows, _login: login, _lg: LG, _rmAsk: rmAsk, _rmGo: rmGo, _dzAsk: dzAsk, _dzGo: dzGo, _dz: () => dzAt, _dzDraw: dzDraw, _enGo: enGo, _st: ST, // ws-static 在 vm 裡實跑
  };
  if (window.__r40acctHook) window.__r40acctHook(); // shell.js 比這支先載完時,r40-data.js 留了這支等著
})();
