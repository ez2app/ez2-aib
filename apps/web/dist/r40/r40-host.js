// r40 左下「主機」面板接真的主機(b58db 12-15;9ad07 派工 R40_TODO lb.host,r40 = r40b 100%)
// r40b 的面板(side40.js LBP.host):每台一列 名稱 · ● 狀態 · 小字,網站排在它所在的主機底下(.sub),底下「+ 新增一台主機」,可整頁打開。
// 資料照 ws.js 功能 › 主機 那幾塊(不另做後端):
//   這台 = 本機一列;伺服器 = managed_host_list 的 kind server(狀態照 ws.js hsStep:清單的 reach.code,檢查過再用 host_reach 的結果);
//   站容器(kind test_container,source site / site_live)排在 via 那台伺服器底下,找不到那台的另起一列;
//   其他 AIB 主機 = GET /api/v1/hosts(空 / 有人在用 / 離線);Ez2 主機 = ez2_host_list(可用 / 過期 / 連不上 + 到期日)。
// 動作:「檢查連線」= host_reach(同 ws.js hrCheck);「+ 新增一台主機」= ws.js 登記伺服器那張表(managed_host_add from manual,
//   同 hsCheck 的擋法,本人驗證走 r40owner),外框用 r40b 的 sys 窗;登記好照 ws.js 給「授權行」可以複製(交給 AI 夥伴放上去)。
//   Ez2 主機:面板一行「Ez2 主機 #代號 · 可用 / 過期」+「網站、用量、方案」打開整頁;整頁下面是 r40/ez2.html(ws.js 只畫 ezHtml,流程、驗證、確認字原樣)。
//   每個網站「收回網站鑰匙」= ws.js hsSiteHtml / hsRemove(先問一次,managed_host_remove {id} 本人驗證;結果字、拒絕原因照 ws.js)。
// 只重畫這一塊(#lbp / 整頁那一個的 .pb);shell.js(39ac5)不改:r40-data.js 把 LBP.host.body 換成這裡的 body。
// 位址、使用者、金鑰都是使用者或那台主機給的字 ⇒ 一律 esc / .value。
(function () {
  'use strict';
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const TTL = 30000;
  const ST = { act: null, get: null, ver: null, d: null, at: 0, p: null, chk: { busy: false, r: null, t: 0, err: '' }, msg: '', bad: false, reach: null, rdel: '', rbusy: false };
  const has = (t) => { const v = ST.ver && ST.ver(), c = v && v.capabilities; return !!(c && Array.isArray(c.acts) && c.acts.includes(t)); };
  const HR = ['ok', 'no_key', 'no_answer', 'refused', 'unexpected']; // ws.js HR_CODES
  const pad = (n) => String(n).padStart(2, '0');
  const when = (at) => { const d = new Date(at * 1000); return (d.toDateString() === new Date().toDateString() ? '' : (d.getMonth() + 1) + '/' + d.getDate() + ' ') + pad(d.getHours()) + ':' + pad(d.getMinutes()); };
  const isWin = () => /Windows/i.test(navigator.userAgent || '');
  const isMac = () => (typeof AIB_PAGE === 'object' && AIB_PAGE && typeof AIB_PAGE.os === 'function' ? AIB_PAGE.os() : (/Windows/i.test(navigator.userAgent || '') ? 'win' : /Mac/i.test(navigator.userAgent || '') ? 'mac' : '')) === 'mac';

  async function load(force) {
    if (!ST.act) return;
    if (ST.p) return ST.p;
    if (!force && ST.d && Date.now() - ST.at < TTL) return;
    const D = { srv: null, nodes: null, ez: null, err: '' };
    const jobs = [];
    if (has('managed_host_list')) jobs.push(ST.act({ type: 'managed_host_list' }).then((r) => { D.srv = Array.isArray(r && r.hosts) ? r.hosts.filter((h) => h && typeof h.id === 'string' && h.id && typeof h.name === 'string') : []; }, (e) => { D.srv = []; D.err = '讀不到伺服器清單(' + ((e && e.code) || '連不上') + ')'; }));
    if (ST.get) jobs.push(ST.get('/api/v1/hosts').then((r) => { D.nodes = Array.isArray(r && r.hosts) ? r.hosts : []; }, () => { D.nodes = null; }));
    if (has('ez2_host_list')) jobs.push(ST.act({ type: 'ez2_host_list' }).then((r) => { D.ez = Array.isArray(r && r.hosts) ? r.hosts.filter((h) => h && typeof h.id === 'string' && /^[A-Za-z0-9-]{1,16}$/.test(String(h.code || ''))).slice(0, 20) : []; }, () => { D.ez = []; }));
    ST.p = Promise.all(jobs).then(() => { ST.d = D; ST.at = Date.now(); ST.p = null; repaint(); });
    return ST.p;
  }

  /** 伺服器的狀態(ws.js hsStep):清單比檢查晚讀到 ⇒ 以清單為準 */
  function step(h) {
    const G = ST.chk, live = 'reach' in h && G.t < ST.at ? null : ((G.r && G.r.hosts) || []).find((x) => x && x.name === h.name && HR.includes(x.code));
    const last = h.reach && HR.includes(h.reach.code) && Number(h.reach.at) > 0 ? h.reach : null, r = live || last, c = r ? r.code : '', at = r && !live ? Number(r.at) : 0;
    if (c === 'ok') return ['● ' + (at ? '上次連得上 · ' + when(at) : '連得上'), 'ok'];
    if (c === 'no_key') return ['● 下一步:放鑰匙', 'dim'];
    if (!c) return ['還沒檢查', 'dim'];
    return ['✕ ' + (at ? '上次連不上 · ' + when(at) : '連不上'), 'bad'];
  }
  function siteSt(c) {
    const r = ((ST.chk.r && (ST.chk.r.containers || ST.chk.r.hosts)) || []).find((x) => x && (x.id === c.id || x.name === c.name)), st = c.probe_state || (r && (r.state || r.code));
    if (st === 'ok' || st === 'available' || c.reachable === true) return ['可用', 'ok'];
    if (st && st !== 'untested') return ['連不上', 'bad'];
    return ['還沒檢查', 'dim'];
  }
  // 站容器「收回網站鑰匙」(ws.js hsSiteHtml / hsRemove):先問一次(takeAsk),收回 = managed_host_remove {id},本人驗證
  const LINK = 'background:none;border:0;padding:0;color:var(--red);font:inherit;cursor:pointer;text-decoration:underline'; // 同 r40-gh.js 的小字鈕,破壞性的用紅
  const canTake = () => has('managed_host_remove') && !!window.r40owner;
  function siteHtml(c) {
    if (ST.rdel === c.id) return `<span class="r40take" role="group" aria-label="收回網站鑰匙"><span>收回「${esc(c.name)}」的鑰匙?立刻生效:用它的夥伴之後連不到,正在跑的會被停掉。按「收回」後要本人驗證。</span><span><button type="button" class="s" data-r40hrno${ST.rbusy ? ' disabled' : ''}>不收回</button> <button type="button" class="s" data-r40hrok="${esc(c.id)}" data-st="background:#b3362d;color:#fff;border-color:#b3362d"${ST.rbusy ? ' disabled' : ''}>${ST.rbusy ? '收回中…' : '收回'}</button></span></span>`;
    const [s, k] = siteSt(c);
    return `<span><span>${esc((c.source === 'site_live' ? '正式站 ' : '') + c.name)}${canTake() ? ` · <button type="button" data-r40hrdel="${esc(c.id)}" data-st="${LINK}">收回網站鑰匙</button>` : ''}</span><span class="st ${k}">${esc(s)}</span></span>`;
  }
  // Ez2 主機:網站 / 用量 / 方案 / 配對 / 開站…都在整頁裡那一盒(ws.js 原樣,r40/ez2.html);面板這一行只放「打開」
  const ezLink = (t) => (has('ez2_host_list') || has('ez2_host_add') ? `<span class="r40hezw"> · <button type="button" data-r40hez data-st="${LINK.replace('var(--red)', 'var(--gold)')}">${esc(t)}</button></span>` : '');
  const subHtml = (L) => (L.length ? `<div class="sub">${L.map(siteHtml).join('')}</div>` : '');
  const RM_WHY = { host_unknown: '找不到這台(可能別的分頁拿掉了)', remove_failed: '那台的夥伴登入行拿不掉;這台先別再交給別人,重按一次「收回」', site_no_jump: '這個網站找不到它的跳板主機,沒有動它', site_changed: '等本人確認的這段時間這台的紀錄變了,沒有動它;重按一次「收回」', host_key_unpinned: '這台或它的跳板沒有釘住主機金鑰,沒有動它', host_busy: '這台正在跑指令,先等跑完或收席再收回', no_partner_key: 'AIB 這裡沒有夥伴鑰匙,沒有東西可收回',
    ssh_words_unknown: '這版 ssh 的回應認不得,沒有動那台(用它的席已拿掉);要收乾淨請用開站工具刪站', remove_unverified: '連不進去,但沒能確認是不是收回生效,紀錄先留著;要收乾淨請用開站工具刪站(用它的席已拿掉)', site_key_still_opens: '拿掉之後這把鑰匙還開得了門,紀錄先留著;請用開站工具刪站(用它的席已拿掉)', remove_body: '送出的內容不對,重新讀過再收回', store: 'AIB 讀不到已交出的主機清單' }; // ws.js HS_WHY 收回那幾條
  async function take(id) {
    const h = ((ST.d && ST.d.srv) || []).find((x) => x.id === id); if (!h || ST.rbusy) return;
    ST.rbusy = true; repaint();
    try {
      const r = await window.r40owner.act('managed_host_remove', { id }, '收回網站「' + h.name + '」的鑰匙', [['機器', h.name], ['之後', '用它的夥伴之後連不到,正在跑的會被停掉']]);
      if (!(r && (r.done === true || (Number(r.__status) >= 200 && Number(r.__status) < 300 && Number(r.__status) !== 202)))) throw Object.assign(new Error('not_done'), { code: 'not_done' });
      const n = Number.isInteger(r.stopped) && r.stopped >= 0 ? r.stopped : null;
      ST.msg = '已拿掉「' + h.name + '」;用它的夥伴已收回' + (n === null ? '、正在跑的已停' : n ? '、正在跑的已停(' + n + ' 個)' : ',當下沒有在跑的') + (r.path === 'hop' && r.verified === true ? '。已確認這把鑰匙連不進去;這台被 AI 用過,要乾淨請刪站重開,跳板上的通道會在刪站時一起拿掉' : ''); ST.bad = false;
    } catch (e) {
      const c = String((e && ((e.body && e.body.error && e.body.error.code) || e.reason || (e.body && e.body.reason) || e.code)) || '');
      ST.msg = '沒有拿掉:' + ((window.r40owner.said(e)) || RM_WHY[c] || c || '連不上'); ST.bad = true;
    }
    ST.rbusy = false; ST.rdel = '';
    load(true); repaint();
  }
  const it = (n, st, c, note, extra) => `<div class="it"><b>${esc(n)}</b>${st ? `<span class="st ${c}">${esc(st)}</span>` : '<span></span>'}${extra || ''}${note ? `<small>${esc(note)}</small>` : ''}</div>`;

  function rows() {
    const D = ST.d, out = [], down = [];
    out.push(it(isMac() ? '這台 Mac' : '這台電腦', '● 在線', 'ok', '本機')); // 預覽 3:認不出來也寫「這台電腦」,不猜 Mac
    const srv = (D.srv || []).filter((h) => h.kind === 'server'), sites = (D.srv || []).filter((h) => (h.source === 'site' || h.source === 'site_live') && h.kind === 'test_container');
    for (const h of srv) {
      const [s, c] = step(h), mine = sites.filter((x) => x.via === h.id);
      if (c === 'bad') down.push(h.name);
      out.push(it(h.name, s, c, (mine.length ? mine.length + ' 個網站 · ' : '') + '伺服器(只檢查連線)' + (h.addr ? ' · ' + h.user + '@' + h.addr + (h.port && Number(h.port) !== 22 ? ':' + Number(h.port) : '') : ''), subHtml(mine)));
    }
    const loose = sites.filter((x) => !srv.some((h) => h.id === x.via));
    if (loose.length) out.push(it('其他網站', '', '', loose.length + ' 個網站(找不到它所在的伺服器)', subHtml(loose)));
    for (const x of D.nodes || []) {
      const st = String(x.state || ''), s = st === 'free' ? ['● 空', 'ok'] : st === 'busy' || st === 'queued' ? ['● 有人在用', 'ok'] : st === 'offline' ? ['✕ 離線', 'bad'] : ['✕ 讀不到', 'bad'];
      if (s[1] === 'bad') down.push(String(x.name || '?'));
      out.push(it(String(x.name || '?'), s[0], s[1], 'AIB 主機' + (x.queue_len ? ' · ' + x.queue_len + ' 排隊' : '')));
    }
    for (const h of D.ez || []) {
      const gone = h.state === 'expired', noway = h.state === 'no_endpoint', d = typeof h.expires_at === 'number' ? new Date(h.expires_at * 1000) : null;
      if (gone || noway) down.push('Ez2 主機 #' + h.code);
      out.push(it('Ez2 主機 #' + h.code, gone ? '✕ 過期了' : noway ? '✕ 連不上' : '● 可用', gone || noway ? 'bad' : 'ok', '', `<small>${d ? (d.getMonth() + 1) + '/' + d.getDate() + ' 到期' : 'Ez2 主機'}${ezLink('網站、用量、方案')}</small>`));
    }
    if (!(D.ez || []).length && has('ez2_host_add')) out.push(it('Ez2 主機', '', '', '', `<small>還沒有${ezLink('貼測試碼加一台')}</small>`));
    // 左下「主機」那顆的驚嘆號(shell.js lbDown 讀 LBH):換成真的連不上的那幾台;下次左欄重畫就出來
    try { if (typeof LBH !== 'undefined' && Array.isArray(LBH)) { LBH.length = 0; for (const n of down) LBH.push([n, '連不上', 'bad', '', []]); } } catch (e) { /* 沒有 LBH 就不標 */ }
    return out.join('');
  }
  /** 面板內容 */
  function body() {
    if (!ST.act) return null;
    if (!ST.p && (!ST.d || Date.now() - ST.at >= TTL)) load();
    const head = '<p class="demo">這台、登記的伺服器(只檢查連線)和其他 AIB 主機;網站放在它所在的主機底下</p>';
    const add = has('managed_host_add') ? `<button type="button" class="add" data-r40hadd${window.r40owner ? '' : ' disabled'}>+ 新增一台主機</button>` : `<button type="button" class="add" data-todo="lb.host.add">+ 新增一台主機</button>`;
    const chk = has('host_reach') ? `<button type="button" class="add" data-r40hchk${ST.chk.busy ? ' disabled' : ''}>${ST.chk.busy ? '檢查中…' : '檢查連線'}</button>` : '';
    const msg = ST.msg ? `<p class="demo${ST.bad ? ' bad' : ''}" role="status">${esc(ST.msg)}</p>` : '';
    const R = ST.reach, reach = R ? `<p class="demo">請 AI 夥伴用開站簽核單把這台的授權行放上去(要你驗證),AI 不會自己連過去放。放好後按「檢查連線」${R.open ? ';沒填限定來源:這一行不限從哪裡連進來,但仍只准跑「檢查連線」那一個指令' : ''}</p><button type="button" class="add" data-r40hcopy>${R.copied ? '已複製' : '複製授權行(給 AI 夥伴)'}</button>` : '';
    if (!ST.d) return `${head}<p class="demo">讀取中…</p>${add}`;
    return `${head}${ST.d.err ? `<p class="demo bad">${esc(ST.d.err)}</p>` : ''}${rows()}${ST.chk.err ? `<p class="demo bad">檢查連線沒做成:${esc(ST.chk.err)}</p>` : ''}${msg}${reach}${chk}${add}`;
  }
  // 哪一格開著(9ad07 12-17 r41 修):不能只比 aria-label,r40-i18n 換語系會把它換成 en / ja / ko,比不到就不重畫
  //   左下那格 #lbp 看 shell.js 的 LBC;整頁 .lbfull 沒有記哪一格，就收中文原字或四語表(r40i18n._T)裡它的譯字
  const lbIs = (p, k = 'host', zh = '主機') => { if (!p) return false; if (p.id === 'lbp' && typeof LBC !== 'undefined') return LBC === k; const l = p.getAttribute('aria-label'), T = window.r40i18n && window.r40i18n._T && window.r40i18n._T[zh]; return l === zh || (Array.isArray(T) && T.includes(l)); }; // eslint-disable-line no-undef
  const lbOpenEl = () => [...document.querySelectorAll('#lbp.up, .lbfull')].find((p) => lbIs(p)) || null;
  function repaint() {
    for (const p of document.querySelectorAll('#lbp.up, .lbfull')) {
      if (!lbIs(p)) continue;
      const b = p.querySelector('[data-r40hb]') || p.querySelector('.pb'), h = body(); // 整頁有 Ez2 那一框時只換上面那一塊,框不重載
      if (b && h != null && b.innerHTML !== h) b.innerHTML = h;
    }
  }
  /* ---------- 整頁:上面是主機列,下面是 Ez2 主機那一盒(r40/ez2.html 跑 ws.js,只畫 ezHtml)---------- */
  function full() {
    if (!has('ez2_host_list') && !has('ez2_host_add')) return;
    const p = [...document.querySelectorAll('.lbfull')].find((x) => lbIs(x)), b = p && p.querySelector('.pb'); if (!b || b.querySelector('[data-r40ezf]')) return;
    const h = body(); if (h == null) return;
    p.classList.add('r40ezon');
    b.innerHTML = `<div class="r40hb" data-r40hb>${h}</div><iframe class="r40ezf" data-r40ezf title="Ez2 主機" src="ez2.html"></iframe>`;
  }
  // Ez2 那一框加了 / 拿掉一台 ⇒ 上面那幾列重讀(r40-ez.js 送 {r40ezlist})
  if (typeof addEventListener === 'function') addEventListener('message', (e) => {
    if (e.origin !== location.origin) return;
    const f = document.querySelector('iframe[data-r40ezf]'); if (!f || e.source !== f.contentWindow || !e.data || e.data.r40ezlist !== 1) return;
    load(true);
  });
  // 外框換深 / 淺色:Ez2 那一框跟著換(shell.js 只送給對話框)
  if (typeof MutationObserver === 'function' && document.documentElement) new MutationObserver(() => { const f = document.querySelector('iframe[data-r40ezf]'); if (f && f.contentWindow) f.contentWindow.postMessage({ theme: document.documentElement.dataset.theme === 'light' ? 'light' : 'gold' }, location.origin); }).observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });
  async function check() {
    const G = ST.chk; if (G.busy || !has('host_reach')) return;
    G.busy = true; G.err = ''; repaint();
    try { const r = await ST.act({ type: 'host_reach' }); G.r = r && typeof r === 'object' ? r : null; G.t = Date.now(); } catch (e) { G.err = (e && e.code) || '連不上'; }
    G.busy = false; repaint();
  }

  /* ---------- + 新增一台主機(ws.js srvFormHtml / hsCheck / hsAdd)---------- */
  const WHY = { host_addr_not_ip: '位址要填 IP(例如 192.0.2.20),不收網域名', bad_name: '代號只能小寫英數和 -(1–32 字,不能 - 開頭)', bad_port: '埠要是 1–65535', bad_user: '使用者要小寫英數、_ . -,開頭是小寫字母或 _', bad_reach_from: '「限定來源」要是一個 IP;沒有就留空', bad_hostkey: '主機金鑰要是一行 ssh-ed25519 開頭的公鑰',
    host_key_needed: '這台電腦沒認過這台主機。請到主機商後台的「SSH 主機金鑰」複製 ssh-ed25519 開頭那一行,貼到「主機金鑰」再按登記', host_key_mismatch: '你貼的主機金鑰跟這台電腦認得的不一樣,為了安全沒有加;請跟主機商後台再對一次', host_key_conflict: '這台電腦對這個位址記了不只一把金鑰,判不出哪把才對,沒有加',
    host_name_taken: '代號跟另一台重複', host_addr_refused: '這個位址不能加(本機、這台自己、link-local、保留段都不行)', page_only: '只有這台 AIB 的內建頁能登記主機', keygen_failed: '夥伴鑰匙沒做出來(系統的 ssh-keygen 沒成功)', key_unsafe: '夥伴鑰匙檔的權限不安全(別的帳號讀得到),為了安全不用它' };
  const ipOk = (s) => /^(25[0-5]|2[0-4]\d|1?\d?\d)(\.(25[0-5]|2[0-4]\d|1?\d?\d)){3}$/.test(s) || (/^[0-9A-Fa-f:]{2,45}$/.test(s) && s.includes(':'));
  function fBad(F) {
    if (!F.name || !F.addr || !F.user) return '代號、位址、使用者都要填';
    if (!/^[a-z0-9][a-z0-9-]{0,31}$/.test(F.name)) return WHY.bad_name;
    if (!ipOk(F.addr)) return WHY.host_addr_not_ip;
    if (F.port && !(/^\d{1,5}$/.test(F.port) && Number(F.port) >= 1 && Number(F.port) <= 65535)) return WHY.bad_port;
    if (!/^[a-z_][a-z0-9_.-]{0,31}$/.test(F.user)) return WHY.bad_user;
    if (F.hostkey && !/^ssh-ed25519 [A-Za-z0-9+/]{20,}={0,2}$/.test(F.hostkey)) return WHY.bad_hostkey;
    if (F.from && !ipOk(F.from)) return WHY.bad_reach_from;
    return '';
  }
  const FST = 'background:var(--panel2);color:var(--text);border-color:var(--line2);width:100%;max-width:none;margin-top:4px'; // sys 窗跟佈景(r45 P2):輸入框用底色變數(同 r40-skill.js)
  const F0 = () => ({ name: '', user: '', addr: '', port: '', hostkey: '', from: '', err: '', busy: false });
  let F = F0();
  const fld = (k, lab, ph, max, help) => `<p><label>${esc(lab)}<input class="field" data-st="${FST}" data-r40hf="${k}" maxlength="${max}" placeholder="${esc(ph)}" autocomplete="off" spellcheck="false"></label>${help ? `<small>${esc(help)}</small>` : ''}</p>`;
  function fOpen() {
    const box = document.getElementById('over'); if (!box || !window.r40owner) return;
    box.innerHTML = `<div class="ov"><div class="sys" role="dialog" aria-modal="true" aria-labelledby="r40ht" data-r40hdlg data-st="max-width:560px;width:92vw"><h2 id="r40ht">登記一台伺服器</h2>`
      + `<small>這裡登記的伺服器只用來「檢查連線」:AI 不能在上面跑指令,也不能交給夥伴。登記不會連過去;驗證窗會列出主機金鑰完整的 SHA256,請跟主機商後台對過再按。</small>`
      + fld('name', '代號', 'web-1', 32, '小寫英數和 -') + fld('user', '使用者', 'aibreach', 32, '小寫') + fld('addr', '位址', '192.0.2.20', 45, '只收 IP') + fld('port', '埠', '22', 5, '')
      + fld('hostkey', '主機金鑰(選填)', 'ssh-ed25519 …', 200, '這台電腦沒連過它才要填;到主機商後台複製 ssh-ed25519 開頭那一行') + fld('from', '限定來源(選填,這台的 tailnet 位址)', '100.64.0.10', 45, '填了,授權行只准從它連進來')
      + `<p data-st="color:#b3261e" data-r40hchk role="status"></p>`
      + `<div class="acts"><button type="button" class="s" data-r40hx>取消</button><button type="button" class="s g" data-r40hgo>登記(要本人驗證)</button></div></div></div>`;
    const d = box.querySelector('[data-r40hdlg]');
    for (const k of ['name', 'user', 'addr', 'port', 'hostkey', 'from']) d.querySelector(`[data-r40hf="${k}"]`).value = F[k];
    d.querySelector('[data-r40hchk]').textContent = F.err; F.err = '';
    d.querySelector(F.focus ? `[data-r40hf="${F.focus}"]` : '[data-r40hf="name"]').focus(); F.focus = '';
  }
  function fClose() { const box = document.getElementById('over'); if (box && box.querySelector('[data-r40hdlg]')) box.innerHTML = ''; }
  function fRead() { const d = document.querySelector('[data-r40hdlg]'); if (!d) return false; for (const k of ['name', 'user', 'addr', 'port', 'hostkey', 'from']) F[k] = String(d.querySelector(`[data-r40hf="${k}"]`).value || '').trim(); return true; }
  async function fGo() {
    if (F.busy || !fRead()) return;
    const bad = fBad(F); if (bad) { document.querySelector('[data-r40hchk]').textContent = bad; return; }
    const body = { from: 'manual', name: F.name, hostname: F.addr, port: Number(F.port || 22), user: F.user };
    if (F.hostkey) body.hostkey = F.hostkey; if (F.from) body.reach_from = F.from;
    F.busy = true;
    try {
      const r = await window.r40owner.act('managed_host_add', body, '登記伺服器「' + body.name + '」(只檢查連線)');
      if (!(r && (r.done === true || (Number(r.__status) >= 200 && Number(r.__status) < 300 && Number(r.__status) !== 202)))) throw Object.assign(new Error('not_done'), { code: 'not_done' });
      fClose(); F = F0();
      ST.msg = '已登記伺服器「' + body.name + '」(只檢查連線)'; ST.bad = false;
      ST.reach = typeof r.reach_line === 'string' && /^restrict,command="[^"\n]{1,80}"(?:,from="[0-9A-Fa-f:.]{2,45}")? ssh-ed25519 [A-Za-z0-9+/]+={0,2} [A-Za-z0-9._-]{1,40}$/.test(r.reach_line) ? { line: r.reach_line, open: !/,from="/.test(r.reach_line), copied: false } : null;
    } catch (e) {
      F.busy = false;
      const c = String((e && ((e.body && e.body.error && e.body.error.code) || (e.body && e.body.reason) || e.code)) || '');
      F.err = '沒有加:' + ((window.r40owner.said(e)) || WHY[c] || c || '連不上');
      if (c === 'host_key_needed') F.focus = 'hostkey';
      fOpen();
    }
    F.busy = false;
    load(true);
    repaint();
  }

  document.addEventListener('click', (e) => {
    const t = e.target.closest && e.target.closest('[data-r40hadd],[data-r40hx],[data-r40hgo],[data-r40hchk],[data-r40hcopy],[data-r40hrdel],[data-r40hrno],[data-r40hrok],[data-r40hez]');
    if (!t) return;
    e.preventDefault(); e.stopImmediatePropagation();
    if (t.disabled) return;
    if (t.hasAttribute('data-r40hez')) { if (typeof lbFull === 'function') lbFull('host'); }
    else if (t.hasAttribute('data-r40hrdel')) { ST.rdel = t.dataset.r40hrdel; ST.msg = ''; repaint(); const n = document.querySelector('[data-r40hrno]'); if (n) n.focus(); }
    else if (t.hasAttribute('data-r40hrno')) { ST.rdel = ''; repaint(); }
    else if (t.hasAttribute('data-r40hrok')) take(t.dataset.r40hrok);
    else if (t.hasAttribute('data-r40hadd')) { F.err = ''; fOpen(); }
    else if (t.hasAttribute('data-r40hx')) { if (!F.busy) { fRead(); fClose(); } }
    else if (t.hasAttribute('data-r40hgo')) fGo();
    else if (t.hasAttribute('data-r40hchk')) check();
    else if (ST.reach && navigator.clipboard) navigator.clipboard.writeText(ST.reach.line).then(() => { ST.reach.copied = true; repaint(); }, () => {});
  }, true);
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && !F.busy && document.querySelector('[data-r40hdlg]')) { e.preventDefault(); e.stopImmediatePropagation(); fRead(); fClose(); } }, true);

  window.r40host = { _lbIs: lbIs, _repaint: repaint,
    init(o) { ST.act = o.act; ST.get = o.get || null; ST.ver = typeof o.ver === 'function' ? o.ver : null; load(); setInterval(() => { if (!document.hidden && lbOpenEl()) load(true); }, 30000); },
    addHost() { if (!window.r40owner) return; F.err = ''; fOpen(); }, // 主機列 ＋ 小膠囊的「加主機」(aib-host 外掛 ctx.open('add_host')):現有的登記流程
    body, load, _st: ST, _step: step, _bad: fBad, _rows: rows, _check: check, _go: fGo, _F: () => F, _take: take, full, // ws-static 在 vm 裡實跑
  };
  if (window.__r40hostHook) window.__r40hostHook();
})();
