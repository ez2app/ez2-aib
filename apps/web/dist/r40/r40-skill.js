// r40 左下「功能 → SKILL」面板接技能清單與開關(b58db 12-15;9ad07 派工 q_a94dedd4112c7e7e,r40 = r40b 100%)
// r40b 的面板(side40.js LBP.skill):一句說明,每個技能一列 名稱 · 開關 · 一行說明(lbIt + lbTg 的 HTML 照搬),底下「+ 新增技能」。
// 「+ 新增技能」= ws.js 新增那條(skill_save + 本人驗證),外框 r40b sys 窗(下面 ED 那段)。
// 資料走 ws.js Skill 頁同一份 skill_list({state, skills[] {name, description, kind, enabled_for, card}}):
//   kind linked / source_only 才有開關(skill_toggle,provider claude,要本人驗證,走 r40owner);local 等其他種類寫狀態不給開關(同 ws.js skState)
//   r40b 那句「每個技能給所有 AI 用」不照搬,寫實話(同 ws.js skTruth):aibd 說 capabilities.seat_plugins(18992 6b18f27661)= AIB 開的 AI 下次開或重開時也照做(名字 aib-user:<名>);
//   沒有 = 只有 AIB 外自己開的 Claude 會照做,AIB 開的 AI 還讀不到(6f5dc590a)
// 核准(技能「甲」,18992 feat/skills-approve-18992;9ad07 q_c368a5b59701633d 定):skill_list 每列的 carry {state same / newer / new, now_sha, approved_sha, approved_at}
//   newer =「有新版」(席裡帶的是上一份核過的)、new =「新技能,待核」(還沒帶進席);一顆「看過,帶進席」開核准窗:
//   skill_read {approved:true, files:true} 與 {files:true} 逐檔列新增 / 刪掉 / 改了,SKILL.md 有全文就說改了幾行;按「帶進席」送 skill_accept {name, sha = 畫面上那份 now_sha}
//   不用指紋(Andy 原話),只准本人頁;409 reason skill_changed = 送出時又變了 ⇒ 重讀、請人再看一次;skill_save 成功 aibd 就記成核過
// 只重畫這一塊:開關 / 讀完清單只換 #lbp .pb 的內容,不叫 shell.js 的整頁重畫。
// skill_list 留一分鐘,左下面板和對話框的「/」(ws.js slLoad,在 chat.html 框裡)共用這一份:框裡叫 parent.r40skill.list()。
// shell.js(39ac5)不改:載入後由 r40-data.js 把 LBP.skill.body 換成這裡的 body;舊 aibd(沒有 skill_list)照 shell.js 原本那段(還沒接上)。
(function () {
  'use strict';
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const TTL = 60000;
  const ST = { act: null, ver: null, d: null, err: '', at: 0, p: null, busy: '', msg: '', bad: false };
  const one = (s) => String(s || '').split(/\r?\n/).map((x) => x.trim()).find(Boolean) || '';
  const str = (v) => (typeof v === 'string' && v.trim() ? v.trim() : '');
  const isOn = (x) => Array.isArray(x && x.enabled_for) && x.enabled_for.includes('claude');
  const canTog = (x) => x.kind === 'linked' || x.kind === 'source_only';
  // 卡片的標題 / 簡述可能是 {zh-TW: …, en: …} 或一個字串;頁面語系 → zh-TW → en → 第一個
  function pick(v) {
    if (typeof v === 'string') return v.trim();
    if (!v || typeof v !== 'object') return '';
    const lg = (document.documentElement && document.documentElement.lang) || 'zh-TW';
    for (const k of [lg, lg.split('-')[0], 'zh-TW', 'en']) { const t = v[k]; if (str(t)) return t.trim(); if (t && typeof t === 'object' && str(t.text)) return t.text.trim(); }
    for (const k in v) { const t = v[k]; if (str(t)) return t.trim(); if (t && typeof t === 'object' && str(t.text)) return t.text.trim(); }
    return '';
  }
  const seatsRead = () => { const v = ST.ver && ST.ver(); return !!(v && v.capabilities && v.capabilities.seat_plugins === true); };
  function truth(on, name) {
    const sp = seatsRead();
    if (on) return '你在 AIB 外自己開的 Claude 會照這份指令做;' + (sp ? 'AIB 開的 AI 下次開或重開時也會照做(名字顯示成 aib-user:' + name + ')' : 'AIB 開的 AI 目前還讀不到(正在接)');
    return '你在 AIB 外自己開的 Claude 不再讀這份指令' + (sp ? ';AIB 開的 AI 下次開或重開時也不再讀' : '') + '(它若是守門技能,守門也一起停)';
  }
  const card = (x) => (x && x.card && typeof x.card === 'object' && !Array.isArray(x.card) ? x.card : {});
  const WHY = { preview_read_only: '預覽裡不能核准或改技能', skill_changed: '送出時內容又變了,重新讀過了,請再看一次', not_on: '這個技能沒開或已經不在了', bad_sha: '對照碼不對,重新讀再試', owner_check_unavailable: '這台現在叫不出本人驗證', page_only: '只有這台 AIB 的內建頁能改技能', skills_built_in_page_only: '只有這台 AIB 的內建頁能改技能', not_found: '找不到這個技能(可能被別處刪掉),重新讀', forbidden: '這個登入不能改技能' };
  const why = (e) => { const c = (e && ((e.body && e.body.reason) || e.code)) || ''; return (window.r40owner && window.r40owner.said(e)) || WHY[c] || c || '連不上'; };

  /** 讀 skill_list,一分鐘內給同一份(左下面板與「/」共用);force = 開關之後重讀 */
  function list(force) {
    if (!ST.act) return Promise.reject(Object.assign(new Error('no_act'), { code: 'no_act' }));
    if (ST.p) return ST.p;
    if (!force && ST.d && Date.now() - ST.at < TTL) return Promise.resolve(ST.d);
    ST.p = ST.act({ type: 'skill_list' }).then((r) => {
      ST.d = { state: String((r && r.state) || ''), list: Array.isArray(r && r.skills) ? r.skills.filter((x) => x && typeof x.name === 'string') : [] };
      ST.err = '';
      return ST.d;
    }, (e) => { const c = (e && e.code) || ''; ST.err = /unknown|not_found|HTTP 404/.test(c) ? 'old' : c || '連不上'; throw e; })
      .finally(() => { ST.p = null; ST.at = Date.now(); repaint(); });
    return ST.p;
  }

  const HEX = /^[0-9a-f]{64}$/;
  const carryOf = (x) => { const c = x && x.carry; return c && typeof c === 'object' && HEX.test(String(c.now_sha)) && ['same', 'newer', 'new'].includes(c.state) ? c.state : ''; };
  function row(x, k) {
    const C = card(x), n = pick(C.title) || x.name, note = one(pick(C.summary)) || one(x.description);
    let ctl;
    if (canTog(x)) {
      const on = isOn(x), refused = !on && str(C.refused || x.refused);
      ctl = `<button type="button" class="tg" role="switch" aria-checked="${on}" aria-label="${esc(n)}" data-r40sktg="${k}"${ST.busy || refused ? ' disabled' : ''}${refused ? ' title="這份技能開頭有不准的設定,不能啟用"' : ''}></button>`;
    } else ctl = `<span class="st dim" title="${x.kind === 'local' ? '這個技能在共用倉外只有一份本機副本(不是 AIB 建的連結),這裡不開關它' : 'AIB 認不出這個位置是什麼,這裡不動它'}">${x.kind === 'local' ? '只有本機副本' : '這裡不動它'}</span>`;
    const cs = carryOf(x), ok = cs === 'newer' || cs === 'new'
      ? `<small class="r40skc ${cs}">${cs === 'newer' ? '有新版:AI 現在帶的是上一份核過的' : '新技能,待核:還沒帶進 AI'} <button type="button" class="s" data-r40skok="${k}"${ST.busy ? ' disabled' : ''}>看過,帶進席</button></small>` : '';
    return `<div class="it"><b>${esc(n)}</b><span></span>${ctl}${note ? `<small>${esc(note)}</small>` : ''}${ok}</div>`;
  }
  /** 面板內容;舊 aibd(沒有 skill_list)回 null = 照 shell.js 原本那段 */
  function body() {
    if (!ST.act) return null;
    if (ST.err === 'old') return null;
    if (!ST.p && (!ST.d || Date.now() - ST.at >= TTL)) list().catch(() => {});
    if (window.r40four) return window.r40four.skill(); // 新的畫面(r40-four.js);沒載到就照下面這樣畫
    const head = `<p class="demo">開了的技能:你在 AIB 外自己開的 Claude 會照著做;${seatsRead() ? 'AIB 開的 AI 下次開或重開時也會照做' : 'AIB 開的 AI 目前還讀不到(正在接)'}</p>`;
    const add = `<button type="button" class="add" data-r40skadd${window.r40owner ? '' : ' disabled'}>+ 新增技能</button>`;
    const msg = ST.msg ? `<p class="demo${ST.bad ? ' bad' : ''}" role="status">${esc(ST.msg)}</p>` : '';
    if (!ST.d) return `${head}<p class="demo">${ST.err ? '技能清單讀不到(' + esc(ST.err) + ')' : '讀取中…'}</p>${add}`;
    const L = ST.d.list;
    ST.rows = L;
    const rows = L.length ? L.map(row).join('') : `<p class="demo">${ST.d.state === 'no_folder' ? '這台還沒有技能資料夾' : '還沒有技能'}</p>`;
    return `${head}${rows}${msg}${add}`;
  }
  // 面板開著才重畫面板內容(shell.js 的 #lbp .pb;跟「AI 登入」同一個重畫法)
  // 哪一格開著(9ad07 12-17 r41 修):不能只比 aria-label,r40-i18n 換語系會把它換成 en / ja / ko,比不到就不重畫
  //   左下那格 #lbp 看 shell.js 的 LBC;整頁 .lbfull 沒有記哪一格，就收中文原字或四語表(r40i18n._T)裡它的譯字
  const lbIs = (p, k = 'skill', zh = 'SKILL') => { if (!p) return false; if (p.id === 'lbp' && typeof LBC !== 'undefined') return LBC === k; const l = p.getAttribute('aria-label'), T = window.r40i18n && window.r40i18n._T && window.r40i18n._T[zh]; return l === zh || (Array.isArray(T) && T.includes(l)); }; // eslint-disable-line no-undef
  const lbOpenEl = () => [...document.querySelectorAll('#lbp.up, .lbfull')].find((p) => lbIs(p)) || null;
  function repaint() {
    const p = document.querySelector('#lbp.up');
    if (!p || !lbIs(p)) return;
    const b = p.querySelector('.pb'), h = body();
    if (window.r40four && b && h != null) return window.r40four.swap(b, h);
    if (b && h != null && b.innerHTML !== h) b.innerHTML = h;
  }
  async function tog(x) {
    if (!x || ST.busy || !canTog(x) || !window.r40owner) return;
    const on = !isOn(x), n = x.name;
    ST.busy = n; ST.msg = ''; repaint();
    try {
      const b = { name: n, provider: 'claude', on }; if (on && carryOf(x)) b.sha = x.carry.now_sha; // 帶對了 aibd 就順便記成核過(9ad07 定 2)
      const r = await window.r40owner.act('skill_toggle', b, (on ? '啟用技能 ' : '關閉技能 ') + n, [['', truth(on, n)]]);
      const cl = r && r.claude;
      ST.msg = (on ? '已啟用 ' : '已關閉 ') + n + (cl === 'not_ours' ? ';Claude 那邊不是 AIB 建的連結,沒動它' : cl === 'local_copy' ? ';Claude 那邊是舊的本機副本,沒動它' : cl === 'link_left' ? ';Claude 的啟用連結沒拿掉,要手動清' : '');
      ST.bad = false;
    } catch (e) { ST.msg = (on ? '沒啟用 ' : '沒關閉 ') + n + ':' + why(e); ST.bad = true; }
    ST.busy = '';
    list(true).catch(() => {});
    repaint();
  }
  document.addEventListener('click', (e) => {
    const t = e.target.closest && e.target.closest('[data-r40sktg]');
    if (!t) return;
    e.preventDefault(); e.stopImmediatePropagation();
    if (!t.disabled) tog((ST.rows || [])[+t.dataset.r40sktg]);
  }, true);

  /* ---------- 看過,帶進席(skill_accept) ---------- */
  const OK = { x: null, sha: '', rows: null, busy: false, err: '', seq: 0 };
  const lines = (t) => (typeof t === 'string' ? t.split(/\r?\n/) : null);
  // 兩份 SKILL.md 差幾行(多重集合比:一樣的行抵掉,剩下的各算新增 / 刪掉)
  function lineDiff(a, b) {
    const A = lines(a), B = lines(b); if (!A || !B) return null;
    const m = new Map(); for (const l of A) m.set(l, (m.get(l) || 0) + 1);
    let add = 0; for (const l of B) { const n = m.get(l) || 0; if (n) m.set(l, n - 1); else add++; }
    let del = 0; for (const n of m.values()) del += n;
    return { add, del };
  }
  // 檔案清單比:path 只在新的 = 新增、只在舊的 = 刪掉、sha 不同 = 改了;一樣的不列
  function fileDiff(oldF, newF) {
    const O = new Map((oldF || []).map((f) => [String(f.path), String(f.sha256)])), out = [];
    for (const f of newF || []) { const p = String(f.path); if (!O.has(p)) out.push(['新增', p]); else if (O.get(p) !== String(f.sha256)) out.push(['改了', p]); O.delete(p); }
    for (const p of O.keys()) out.push(['刪掉', p]);
    return out;
  }
  async function okOpen(x) {
    if (!x || !carryOf(x) || !ST.act) return;
    const seq = ++OK.seq; Object.assign(OK, { x, sha: x.carry.now_sha, rows: null, err: '', busy: false }); okDraw();
    let now = null, old = null;
    try { now = await ST.act({ type: 'skill_read', name: x.name, files: true }); } catch (e) { if (seq === OK.seq) { OK.err = '讀不到現在這份:' + why(e); okDraw(); } return; }
    try { old = await ST.act({ type: 'skill_read', name: x.name, approved: true, files: true }); } catch (e) { const c = (e && e.code) || ''; if (c !== 'not_approved' && !/HTTP 404/.test(c)) { if (seq === OK.seq) { OK.err = '讀不到核過的那份:' + why(e); okDraw(); } return; } }
    if (seq !== OK.seq) return;
    const fs = Array.isArray(now && now.files) ? now.files : null;
    if (!fs) { OK.err = '這台 AIB 還不會列檔案,看不出改了什麼'; return okDraw(); }
    const d = fileDiff(old && old.files, fs), ld = old && !old.too_big && !(now && now.too_big) ? lineDiff(old.text, now.text) : null;
    OK.rows = d.map(([w, p]) => [w, p + (p === 'SKILL.md' && w === '改了' && ld ? `(多 ${ld.add} 行、少 ${ld.del} 行)` : '')]);
    if (!old) OK.rows.unshift(['', '還沒核過任何一份:下面是這份全部的檔案']);
    okDraw();
  }
  function okDraw() {
    const box = document.getElementById('over'); if (!box || !OK.x) return;
    const x = OK.x, cs = carryOf(x), at = str(x.carry.approved_at);
    const list = OK.rows ? (OK.rows.length ? OK.rows.map(([w, p]) => `<li>${w ? `<b>${esc(w)}</b> ` : ''}${esc(p)}</li>`).join('') : '<li>檔案跟核過那份一樣</li>') : '';
    box.innerHTML = `<div class="ov"><div class="sys" role="dialog" aria-modal="true" aria-labelledby="r40okt" data-r40okdlg data-st="max-width:560px;width:92vw"><h2 id="r40okt">${esc(cs === 'new' ? '新技能,帶進 AI' : '技能有新版,帶進 AI')}:${esc(x.name)}</h2>`
      + `<p>這一份 sha256 前 12:<code>${esc(OK.sha.slice(0, 12))}</code>${at ? ` · 上次核過 ${esc(at.slice(0, 16).replace('T', ' '))}` : ''}</p>`
      + (OK.err ? `<p data-st="color:#b3261e" role="status">${esc(OK.err)}</p>` : OK.rows ? `<ul class="r40okl">${list}</ul>` : '<p>讀取中…</p>')
      + `<small>按下去,AIB 記下這一份;之後新開或重開的 AI 帶這一份,正在跑的不變。</small>`
      + `<div class="acts"><button type="button" class="s" data-r40okx>取消</button><button type="button" class="s g" data-r40okgo${OK.rows && !OK.busy ? '' : ' disabled'}>帶進席</button></div></div></div>`;
  }
  function okClose() { const box = document.getElementById('over'); if (box && box.querySelector('[data-r40okdlg]')) box.innerHTML = ''; OK.x = null; OK.seq++; }
  async function okGo() {
    const x = OK.x; if (!x || OK.busy || !OK.rows) return;
    OK.busy = true; okDraw();
    try {
      await ST.act({ type: 'skill_accept', name: x.name, sha: OK.sha });
      OK.busy = false; okClose(); ST.msg = '已帶進席:' + x.name + '(' + OK.sha.slice(0, 12) + ');新開或重開的 AI 會用這一份'; ST.bad = false;
    } catch (e) {
      OK.busy = false; const c = (e && e.code) || '';
      if (c === 'skill_changed') { okClose(); ST.msg = x.name + ':' + WHY.skill_changed; ST.bad = true; }
      else { OK.err = '沒帶進席:' + why(e); okDraw(); return; }
    }
    list(true).catch(() => {}); repaint();
  }
  document.addEventListener('click', (e) => {
    const t = e.target.closest && e.target.closest('[data-r40skok],[data-r40okx],[data-r40okgo]');
    if (!t) return;
    e.preventDefault(); e.stopImmediatePropagation();
    if (t.hasAttribute('data-r40skok')) { if (!t.disabled) okOpen((ST.rows || [])[+t.dataset.r40skok]); }
    else if (t.hasAttribute('data-r40okx')) { if (!OK.busy) okClose(); }
    else if (!t.disabled) okGo();
  }, true);
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && !OK.busy && document.querySelector('[data-r40okdlg]')) { e.preventDefault(); e.stopImmediatePropagation(); okClose(); } }, true);

  /* ---------- + 新增技能(9ad07 12-15:沿用 ws.js skDlg / skBad / skSave 的新增那條,外框用 r40b 的 sys 窗)----------
     名字 / 說明 / 內文是使用者打的字 ⇒ 只放 .value / textContent。頁面先算內文 sha256 前 8,驗證窗上寫出來跟 aibd 的對照(不一樣就叫人取消)。
     等本人驗證時 r40owner 的窗會蓋掉這個窗:字留在 ED,沒存成就把窗開回來、字還在、寫原因。 */
  const NAME_RE = /^[a-z0-9](?:[a-z0-9-]{0,62}[a-z0-9])?$/, RESERVED = /^(con|prn|aux|nul|com[1-9]|lpt[1-9])$/, MAX = 256 * 1024;
  const INVIS = /[\u200B-\u200F\u202A-\u202E\u2060-\u2064\u2066-\u2069]|(?!^)\uFEFF|\uDB40[\uDC00-\uDC7F]/; // 同 ws.js SK_INVIS
  const SAVE_ERR = { exists: '已經有同名的技能或東西,沒有蓋掉', name: '名字只能用小寫英文、數字與 -,不能用系統保留名', text: '內文有不能存的字元(要是 UTF-8、不能有空字元)', front_matter: '開頭要是 ---、name: 名字;description 要加引號', too_big: '內文超過 256 KB', front_matter_key: '開頭有不准的設定(例 allowed-tools、hooks),會讓技能拿到額外權限,沒有存', card: '開頭 metadata 底下的卡片欄位有不收的字', invisible: '有看不見的控制字元,整份不收', description_too_long: '說明最多 1024 字', root_is_link: '技能資料夾本身是連結,為了安全不寫', page_only: '只有這台 AIB 的內建頁能改技能', skills_built_in_page_only: '只有這台 AIB 的內建頁能改技能', ticket: '這次驗證單過期或用過了,再按一次' };
  const ED = { open: false, name: '', desc: '', body: '', busy: false, err: '', seq: 0 };
  const edText = (name, desc, body) => '---\nname: ' + name + '\ndescription: ' + JSON.stringify(desc) + '\n---\n\n' + body; // 同 ws.js skDlgVal:說明一律 JSON 字串
  function edBad(name, desc, text) {
    if (!NAME_RE.test(name)) return '名字只能用小寫英文、數字與 -(頭尾不能是 -,最多 64 字)';
    if (RESERVED.test(name)) return '這個名字是系統保留名,換一個';
    if (!desc) return '說明要寫一句(AI 靠它判斷什麼時候用這個技能)';
    if (text.includes('\0')) return '內文有不能存的字元';
    if (INVIS.test(text) || INVIS.test(desc)) return '有看不見的控制字元(零寬 / 方向控制 / 標籤字元),整份不收;請刪掉再存';
    if (Array.from(desc).length > 1024) return '說明最多 1024 字(每一席每次對話開頭都會讀到)';
    if (new TextEncoder().encode(text).length > MAX) return '內文超過 256 KB';
    if (ST.d && ST.d.list.some((x) => x.name === name)) return '已經有叫 ' + name + ' 的技能了,換一個名字';
    return '';
  }
  async function sha8(text) {
    const C = globalThis.crypto && globalThis.crypto.subtle; if (!C) return '';
    try { const b = await C.digest('SHA-256', new TextEncoder().encode(text)); return [...new Uint8Array(b)].slice(0, 4).map((x) => x.toString(16).padStart(2, '0')).join(''); } catch (e) { return ''; }
  }
  const edVal = () => { const d = document.querySelector('[data-r40skdlg]'); if (!d) return null; const v = (k) => String(d.querySelector(`[data-r40skf="${k}"]`).value); return { name: v('name').trim(), desc: v('desc').replace(/\s+/g, ' ').trim(), body: v('body') }; };
  // sys 窗跟佈景(r45 P2;原本是 r40b 的淺色系統窗);.field 照底色變數,用 sys 按鈕的框色
  const FST = 'background:var(--panel2);color:var(--text);border-color:var(--line2);width:100%;max-width:none;margin-top:4px';
  function edOpen() {
    const box = document.getElementById('over'); if (!box || !window.r40owner) return;
    ED.open = true;
    box.innerHTML = `<div class="ov"><div class="sys" role="dialog" aria-modal="true" aria-labelledby="r40skt" data-r40skdlg data-st="max-width:640px;width:92vw"><h2 id="r40skt">新增技能</h2>`
      + `<p><label>名字<input class="field" data-st="${FST}" data-r40skf="name" autocomplete="off" spellcheck="false" maxlength="64" placeholder="小寫英文、數字、-"></label></p>`
      + `<p><label>說明<input class="field" data-st="${FST}" data-r40skf="desc" maxlength="300" placeholder="一句話說這個技能做什麼"></label></p>`
      + `<p><label>內文<textarea class="field" data-st="${FST}" data-r40skf="body" rows="12" spellcheck="false"></textarea></label></p>`
      + `<p data-st="color:var(--red)" data-r40skchk role="status"></p><p data-st="color:var(--dim)" data-r40sksha></p>`
      + `<small>${esc('啟用時' + truth(true, '<名字>'))} · 改動不會自動推上共用倉</small>`
      + `<div class="acts"><button type="button" class="s" data-r40skx>取消</button><button type="button" class="s g" data-r40skgo disabled>存(要本人驗證)</button></div></div></div>`;
    const d = box.querySelector('[data-r40skdlg]');
    d.querySelector('[data-r40skf="name"]').value = ED.name; d.querySelector('[data-r40skf="desc"]').value = ED.desc; d.querySelector('[data-r40skf="body"]').value = ED.body;
    d.querySelector('[data-r40skf="name"]').focus();
    return edCheck();
  }
  function edClose() { const box = document.getElementById('over'); if (box && box.querySelector('[data-r40skdlg]')) box.innerHTML = ''; ED.open = false; }
  async function edCheck() {
    const d = document.querySelector('[data-r40skdlg]'), o = edVal(); if (!d || !o || ED.busy) return;
    Object.assign(ED, o);
    const seq = ++ED.seq, text = edText(o.name, o.desc, o.body), bad = o.name ? edBad(o.name, o.desc, text) : '', h = o.name && !bad ? await sha8(text) : '';
    if (ED.seq !== seq || ED.busy || !d.isConnected) return;
    d.querySelector('[data-r40skchk]').textContent = ED.err || bad || (o.name && !h ? '這個瀏覽器算不出對照碼,不能存' : '');
    d.querySelector('[data-r40sksha]').textContent = h ? '內文 sha256 前 8:' + h + '(驗證窗上要是同一個)' : '';
    d.querySelector('[data-r40skgo]').disabled = !h;
    ED.err = '';
  }
  async function edGo() {
    const o = edVal(); if (!o || ED.busy) return;
    const text = edText(o.name, o.desc, o.body), bad = edBad(o.name, o.desc, text); if (bad) return edCheck();
    const h = await sha8(text); if (!h || ED.busy) return;
    Object.assign(ED, o, { busy: true });
    const lines = (first) => { const a8 = String((first && first.sha8) || ''); return [['技能', o.name], ['內文 sha256 前 8', a8 || h], ['', a8 && a8 !== h ? '⚠️ 跟頁面上的 ' + h + ' 不一樣,按取消' : '啟用時' + truth(true, o.name)]]; };
    try {
      const r = await window.r40owner.act('skill_save', { name: o.name, text }, '新增技能 ' + o.name, lines);
      ED.busy = false; edClose(); Object.assign(ED, { name: '', desc: '', body: '' });
      ST.msg = '已存技能 ' + o.name + '(' + h + ')' + (r && Number(r.v) > 0 ? '= v' + Number(r.v) : '') + ' · 這一份算核過了 · 改動不會自動推上共用倉;要用就打開它的開關'; ST.bad = false;
    } catch (e) {
      ED.busy = false;
      const c = (e && ((e.body && e.body.reason) || e.code)) || '';
      ED.err = '沒存:' + ((window.r40owner.said(e)) || SAVE_ERR[c] || (e && e.status === 409 ? '名字已經有人用,換一個再試' : c || '連不上'));
      edOpen();
    }
    list(true).catch(() => {});
    repaint();
  }
  document.addEventListener('click', (e) => {
    const t = e.target.closest && e.target.closest('[data-r40skadd],[data-r40skx],[data-r40skgo]');
    if (!t) return;
    e.preventDefault(); e.stopImmediatePropagation();
    if (t.hasAttribute('data-r40skadd')) edOpen();
    else if (t.hasAttribute('data-r40skx')) { if (!ED.busy) edClose(); }
    else if (!t.disabled) edGo();
  }, true);
  document.addEventListener('input', (e) => { if (e.target && e.target.closest && e.target.closest('[data-r40skdlg]')) edCheck(); }, true);
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && !ED.busy && document.querySelector('[data-r40skdlg]')) { e.preventDefault(); e.stopImmediatePropagation(); edClose(); } }, true);

  window.r40skill = { _lbIs: lbIs, _repaint: repaint,
    init(o) { ST.act = o.act; ST.ver = typeof o.ver === 'function' ? o.ver : null; },
    body, list, _is: { isOn, canTog, carryOf, card, pick, one, seats: seatsRead }, _row: row, _tog: tog, _ok: OK, _okOpen: okOpen, _okGo: okGo, _fileDiff: fileDiff, _lineDiff: lineDiff, _st: ST, _edOpen: edOpen, _edGo: edGo, _edBad: edBad, _ed: ED, // ws-static 在 vm 裡實跑
  };
  if (window.__r40skillHook) window.__r40skillHook(); // shell.js 比這支先載完時,r40-data.js 留了這支等著
})();
