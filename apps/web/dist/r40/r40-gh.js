// r40 左下「GitHub」面板(b58db 12-15;9ad07 派工 R40_TODO lb.gh,r40 = r40b 100%)
// r40b 的面板(side40.js LBP.gh):每個倉一列 名稱 · ● 已連 · 分支 / PR 數,一列「帳號」(這台 gh 登入的),底下「+ 連一個倉庫」,可整頁打開。
// 照 ws.js 已有的(不另做後端):
//   倉 = version.repos(登記過的倉,aibd 只給名字);「+ 連一個倉庫」= ws.js repoReg(repo_register {name, path},名字先正規化,本人驗證)
//   每個倉「存 GitHub 權杖」= ws.js ghTokBox / ghTokGo(repo_gh_token {repo, token},aibd 先問 GitHub 這把能不能推,能才本人驗證存進鑰匙圈)
//   權杖只在輸入框與送出的那一份 body 裡:讀出來就清輸入框,不進狀態、不存、不顯示回來
// 後端沒有的(why no_backend,列給 18992):倉的 GitHub 位址 / 有沒有存權杖、這台 gh 登入的帳號、頁面讀 PR 數(gh_view 只給信任席)⇒ 寫「—」
// 只重畫這一塊(#lbp / 整頁那一個的 .pb);shell.js(39ac5)不改:r40-data.js 把 LBP.gh.body 換成這裡的 body。
(function () {
  'use strict';
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const ST = { act: null, get: null, ver: null, msg: '', bad: false, saved: [] }; // saved = 這次打開以後存成功的倉(後端不說以前存過沒)
  const has = (t) => { const v = ST.ver && ST.ver(), c = v && v.capabilities; return !!(c && Array.isArray(c.acts) && c.acts.includes(t)); };
  const repos = () => { const v = ST.ver && ST.ver(); return v && Array.isArray(v.repos) ? v.repos.map((x) => String((x && x.name) || x || '')).filter(Boolean) : null; };
  const todo = (k) => (window.r40data && typeof window.r40data.todo === 'function' ? window.r40data.todo(k) : '—');
  const LINK = 'background:none;border:0;padding:0;color:var(--gold);font:inherit;cursor:pointer;text-decoration:underline'; // 同 r40-acct.js RLB
  const FST = 'background:var(--panel2);color:var(--text);border-color:var(--line2);width:100%;max-width:none;margin-top:4px'; // sys 窗跟佈景(r45 P2):輸入框用底色變數

  function body() {
    if (!ST.act) return null;
    const R = repos();
    if (!R) return null; // 舊 aibd(version 沒有 repos)照 shell.js 原本那段
    if (window.r40four) return window.r40four.gh(); // 新的畫面(r40-four.js);沒載到就照下面這樣畫
    const tok = has('repo_gh_token');
    // 動作放在小字那一行(同「AI 登入」的重綁 / 停用)
    const rows = R.map((n, i) => `<div class="it"><b>${esc(n)}</b><span class="st dim">${todo('lb.gh.repo')}</span><small>登記的倉${tok ? ` · <button type="button" data-r40ghtok="${i}" data-st="${LINK}">存 GitHub 權杖</button>` : ''}</small></div>`).join('');
    const acct = `<div class="it"><b>帳號</b><span class="st dim">${todo('lb.gh.account')}</span><small>這台 gh 登入的帳號</small></div>`;
    const add = has('repo_register') ? `<button type="button" class="add" data-r40ghadd${window.r40owner ? '' : ' disabled'}>+ 連一個倉庫</button>` : `<button type="button" class="add" data-todo="lb.gh">+ 連一個倉庫</button>`;
    const msg = ST.msg ? `<p class="demo${ST.bad ? ' bad' : ''}" role="status">${esc(ST.msg)}</p>` : '';
    return `<p class="demo">這台登記的倉;推分支、開 PR 用各倉自己的 GitHub 權杖(只存在這台的鑰匙圈)</p>${rows || '<p class="demo">還沒有登記倉</p>'}${acct}${msg}${add}`;
  }
  // 哪一格開著(9ad07 12-17 r41 修):不能只比 aria-label,r40-i18n 換語系會把它換成 en / ja / ko,比不到就不重畫
  //   左下那格 #lbp 看 shell.js 的 LBC;整頁 .lbfull 沒有記哪一格，就收中文原字或四語表(r40i18n._T)裡它的譯字
  const lbIs = (p, k = 'gh', zh = 'GitHub') => { if (!p) return false; if (p.id === 'lbp' && typeof LBC !== 'undefined') return LBC === k; const l = p.getAttribute('aria-label'), T = window.r40i18n && window.r40i18n._T && window.r40i18n._T[zh]; return l === zh || (Array.isArray(T) && T.includes(l)); }; // eslint-disable-line no-undef
  const lbOpenEl = () => [...document.querySelectorAll('#lbp.up, .lbfull')].find((p) => lbIs(p)) || null;
  function repaint() {
    for (const p of document.querySelectorAll('#lbp.up, .lbfull')) {
      if (!lbIs(p)) continue;
      const b = p.querySelector('.pb'), h = body();
      if (window.r40four && b && h != null) { window.r40four.swap(b, h); continue; }
      if (b && h != null && b.innerHTML !== h) b.innerHTML = h;
    }
  }
  const over = () => document.getElementById('over');
  const shut = (sel) => { const b = over(); if (b && b.querySelector(sel)) b.innerHTML = ''; };

  /* ---------- + 連一個倉庫(ws.js repoNameNorm / repoNameBad / repoReg)---------- */
  const REPO_DASH = /[\uFF0D\u2010\u2011\u2012\u2013\u2014\u2212]/g;
  const norm = (v) => String(v || '').replace(REPO_DASH, '-').replace(/[\uFF01-\uFF5E]/g, (c) => String.fromCharCode(c.charCodeAt(0) - 0xFEE0)).replace(/\u3000/g, ' ').toLowerCase();
  function nameBad(n) {
    const C = [...String(n)];
    if (!C.length) return '名字是空的';
    if (C.length > 40) return '名字最多 40 個字(現在 ' + C.length + ' 個)';
    const i = C.findIndex((c) => !/^[a-z0-9-]$/.test(c));
    return i < 0 ? '' : '第 ' + (i + 1) + ' 個字「' + C[i] + '」' + (/\s/.test(C[i]) ? '是空白,' : '') + '不能用';
  }
  const REPO_WHY = { name: '名字只能 1–40 個小寫英文、數字、減號(例 ez2-aib)', path: '路徑要是這台電腦上一個資料夾的完整路徑(以 / 開頭,Windows 是 C:\\ 這種)', path_inside_aibd: '這個資料夾在 AIB 自己的資料夾裡,不能登記', not_a_repo: '這個資料夾不是 git 倉', not_repo_top: '要填倉的最上層資料夾(有 .git 的那一層),不是裡面的子資料夾',
    settings_symlink: '倉裡的專案設定檔有捷徑(連結),AIB 不收;拿掉再登記', settings_not_file: '倉裡的專案設定不是一般檔案,AIB 不收', settings_too_many: '倉裡的專案設定檔太多,AIB 不收', settings_too_deep: '倉裡的專案設定資料夾太深,AIB 不收', settings_unreadable: '讀不到倉裡的專案設定,AIB 不收',
    repos_unwritable: 'AIB 寫不進倉的名單', repos_unreadable: 'AIB 讀不到倉的名單', page_only: '只有這台 AIB 的內建頁能登記倉', preview_no_dgrs: '預覽區不開「能改程式」的席,倉只能在正式那顆 AIB 用' };
  const RF = { name: '', path: '', err: '', busy: false };
  function regOpen() {
    const b = over(); if (!b || !window.r40owner) return;
    b.innerHTML = `<div class="ov"><div class="sys" role="dialog" aria-modal="true" aria-labelledby="r40grt" data-r40ghreg data-st="max-width:520px;width:92vw"><h2 id="r40grt">連一個倉庫</h2>`
      + `<small>登記這台上的一個 git 倉;之後開「能改程式」的席,可以選在這個倉裡做(每席自己一份、自己的分支)。</small>`
      + `<p><label>倉的名字<input class="field" data-st="${FST}" data-r40grf="name" maxlength="40" placeholder="例 ez2-aib" autocomplete="off" spellcheck="false"></label></p>`
      + `<p><label>倉的資料夾<input class="field" data-st="${FST}" data-r40grf="path" placeholder="這台電腦上倉的最上層資料夾,例 /Users/你/ez2-aib" autocomplete="off" spellcheck="false"></label></p>`
      + `<p data-st="color:#b3261e" data-r40grchk role="status"></p>`
      + `<div class="acts"><button type="button" class="s" data-r40grx>取消</button><button type="button" class="s g" data-r40grgo>登記(要本人驗證)</button></div></div></div>`;
    const d = b.querySelector('[data-r40ghreg]');
    d.querySelector('[data-r40grf="name"]').value = RF.name; d.querySelector('[data-r40grf="path"]').value = RF.path;
    d.querySelector('[data-r40grchk]').textContent = RF.err; RF.err = '';
    d.querySelector('[data-r40grf="name"]').focus();
  }
  function regRead() { const d = document.querySelector('[data-r40ghreg]'); if (!d) return false; RF.name = String(d.querySelector('[data-r40grf="name"]').value || ''); RF.path = String(d.querySelector('[data-r40grf="path"]').value || ''); return true; }
  async function regGo() {
    if (RF.busy || !regRead()) return;
    const name = norm(RF.name).trim(), path = RF.path.trim(), chk = document.querySelector('[data-r40grchk]');
    RF.name = name; document.querySelector('[data-r40grf="name"]').value = name; // 欄位顯示正規化後的值
    const bad = nameBad(name); if (bad) { chk.textContent = bad + ';' + REPO_WHY.name; return; }
    if (!path.startsWith('/') && !/^[A-Za-z]:[\\/]/.test(path)) { chk.textContent = REPO_WHY.path; return; }
    RF.busy = true;
    try {
      const r = await window.r40owner.act('repo_register', { name, path }, '登記倉 ' + name);
      const nm = String((r && r.name) || name);
      if (ST.get) { try { const v = await ST.get('/api/v1/version'), V = ST.ver && ST.ver(); if (v && V && Array.isArray(v.repos)) V.repos = v.repos; } catch (e) { /* 下次開頁會讀到 */ } }
      shut('[data-r40ghreg]'); RF.name = ''; RF.path = ''; ST.msg = '登記好了 倉 ' + nm; ST.bad = false;
    } catch (e) {
      const rs = (e && ((e.body && e.body.reason) || e.code)) || '';
      RF.err = '沒登記成:' + ((window.r40owner.said(e)) || REPO_WHY[rs] || rs || '連不上'); regOpen();
    }
    RF.busy = false; repaint();
  }

  /* ---------- 存 GitHub 權杖(ws.js ghTokUrl / ghTokBox / ghTokGo)---------- */
  const GHTOK_WHY = { gh_token_fields: '頁面送的欄位不對(請回報頁面工程席)', gh_token_shape: '這不像 GitHub 權杖(只能有英文、數字與底線);重貼一次', gh_token_refused: 'GitHub 不認這把權杖(打錯、過期或被撤銷)', gh_token_repo_not_selected: '這把權杖看不到這個倉;建的時候「Repository access」要選到它',
    gh_token_no_write: '這把權杖對這個倉沒有寫入權限;「Contents」要 Read and write', gh_token_check_failed: '現在問不到 GitHub(網路或 GitHub 出狀況),沒有存;稍後再試', gh_token_unavailable: '這台的 AIB 還不能存權杖(Windows 要等 Windows Hello 接上)', gh_token_store: '寫不進這台的鑰匙圈,沒有存',
    push_repo_unknown: '找不到這個登記倉', pr_no_github_repo: '這個倉的遠端不是 GitHub', page_only: '只有這台內建的頁面能存權杖' };
  // aibd 沒給倉的 GitHub 位址 ⇒ 建權杖頁不帶擁有者,倉要人自己選(ws.js 有 slug 時才帶 target_name)
  const tokUrl = (n) => 'https://github.com/settings/personal-access-tokens/new?' + new URLSearchParams({ name: ('ez2-aibd-' + n).slice(0, 40), description: 'Ez2 AIB:推 web/ 分支、開草稿 PR(' + n + ')', expires_in: '90', contents: 'write', pull_requests: 'write' }).toString();
  const TK = { repo: '', err: '', busy: false };
  function tokOpen(repo) {
    const b = over(); if (!b || !window.r40owner) return;
    TK.repo = repo;
    b.innerHTML = `<div class="ov"><div class="sys" role="dialog" aria-modal="true" aria-labelledby="r40gtt" data-r40ghtokdlg data-st="max-width:520px;width:92vw"><h2 id="r40gtt">GitHub 權杖:${esc(repo)}</h2>`
      + `<small>推分支 / 開 PR 要這個倉的 GitHub 權杖。① 到 GitHub 建一把細粒度權杖(名字、權限、90 天都帶好了);「Repository access」請選 Only select repositories → ${esc(repo)}(這一格 GitHub 不能預先幫你選)</small>`
      + `<p><a class="s" href="${esc(tokUrl(repo))}" target="_blank" rel="noopener noreferrer">到 GitHub 建權杖</a></p>`
      + `<p><label>② 把權杖貼在這裡<input class="field" type="password" data-st="${FST}" data-r40gtin autocomplete="off" spellcheck="false"></label></p>`
      + `<small>AIB 先問 GitHub 這把能不能推這個倉,能才請你本人確認,存進這台的鑰匙圈;不顯示回來</small>`
      + `<p data-st="color:#b3261e" data-r40gtchk role="status"></p>`
      + `<div class="acts"><button type="button" class="s" data-r40gtx>取消</button><button type="button" class="s g" data-r40gtgo>存(要本人驗證)</button></div></div></div>`;
    b.querySelector('[data-r40gtchk]').textContent = TK.err; TK.err = '';
    b.querySelector('[data-r40gtin]').focus();
  }
  async function tokGo() {
    const inp = document.querySelector('[data-r40gtin]'); if (!inp || TK.busy) return;
    let token = String(inp.value || '').trim(); inp.value = '';
    if (!/^[A-Za-z0-9_]{1,255}$/.test(token)) { token = ''; document.querySelector('[data-r40gtchk]').textContent = GHTOK_WHY.gh_token_shape; return; }
    const body = { repo: TK.repo, token }; token = '';
    TK.busy = true;
    try {
      await window.r40owner.act('repo_gh_token', body, '存 ' + TK.repo + ' 的 GitHub 權杖');
      delete body.token; shut('[data-r40ghtokdlg]'); if (!ST.saved.includes(TK.repo)) ST.saved.push(TK.repo);
      ST.msg = TK.repo + ' 的權杖存好了(只存在這台的鑰匙圈);可以推分支、開 PR'; ST.bad = false;
    } catch (e) {
      delete body.token;
      const rs = (e && ((e.body && e.body.reason) || e.code)) || '';
      TK.err = '沒有存:' + ((window.r40owner.said(e)) || GHTOK_WHY[rs] || rs || '連不上'); tokOpen(TK.repo);
    }
    TK.busy = false; repaint();
  }

  document.addEventListener('click', (e) => {
    const t = e.target.closest && e.target.closest('[data-r40ghadd],[data-r40grx],[data-r40grgo],[data-r40ghtok],[data-r40gtx],[data-r40gtgo]');
    if (!t) return;
    e.preventDefault(); e.stopImmediatePropagation();
    if (t.disabled) return;
    if (t.hasAttribute('data-r40ghadd')) regOpen();
    else if (t.hasAttribute('data-r40grx')) { if (!RF.busy) { regRead(); shut('[data-r40ghreg]'); } }
    else if (t.hasAttribute('data-r40grgo')) regGo();
    else if (t.hasAttribute('data-r40ghtok')) { const R = repos() || [], n = R[+t.dataset.r40ghtok]; if (n) { TK.err = ''; tokOpen(n); } }
    else if (t.hasAttribute('data-r40gtx')) { if (!TK.busy) { const i = document.querySelector('[data-r40gtin]'); if (i) i.value = ''; shut('[data-r40ghtokdlg]'); } }
    else tokGo();
  }, true);
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && e.target && e.target.matches && e.target.matches('[data-r40gtin]')) { e.preventDefault(); tokGo(); return; }
    if (e.key !== 'Escape') return;
    if (!RF.busy && document.querySelector('[data-r40ghreg]')) { e.preventDefault(); e.stopImmediatePropagation(); regRead(); shut('[data-r40ghreg]'); }
    else if (!TK.busy && document.querySelector('[data-r40ghtokdlg]')) { e.preventDefault(); e.stopImmediatePropagation(); const i = document.querySelector('[data-r40gtin]'); if (i) i.value = ''; shut('[data-r40ghtokdlg]'); }
  }, true);

  window.r40gh = { _lbIs: lbIs, _repaint: repaint,
    init(o) { ST.act = o.act; ST.get = o.get || null; ST.ver = typeof o.ver === 'function' ? o.ver : null; },
    body, _has: has, _repos: () => repos() || [], _norm: norm, _nameBad: nameBad, _tokUrl: tokUrl, _st: ST, // ws-static 在 vm 裡實跑
  };
  if (window.__r40ghHook) window.__r40ghHook();
})();
