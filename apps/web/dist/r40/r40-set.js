// r40 頂列「設定」頁下半:本人確認方式、自動接續上限、AI 互傳上限(b58db 12-16;9ad07 派工:舊頁 ⚙️ 設定有、新畫面還沒有的幾塊搬過來,39ac5 實開對過)
// 畫法:shell.js 的 set() 最後叫 r40set.html()(r40-split S32);資料變了只換 #r40set 這一塊,不叫整頁重畫。
// 讀寫照舊頁 ws.js 那幾塊(同一組 act、同一套判斷),不新增後端;改設定一律走 r40owner.act(aibd 要本人驗證就跳 r40 的確認窗)。
// 能不能做由 aibd 判:只收這台內建頁的本配對,其他頁回 page_only ⇒ 照寫「只能在這台 AIB 自己的頁面改」。aibd 沒有那個 act ⇒ 那一塊不畫。
(function () {
  'use strict';
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const ST = { act: null, ver: null, at: 0 };
  const has = (t) => { const v = ST.ver && ST.ver(), c = v && v.capabilities; return !!(c && Array.isArray(c.acts) && c.acts.includes(t)); };
  const codeOf = (e) => (e && (e.code || (e.body && (e.body.reason || e.body.code)))) || '';
  const own = (type, body, what) => (window.r40owner ? window.r40owner.act(type, body || {}, what) : ST.act(Object.assign({ type }, body || {})));
  const said = (e) => (window.r40owner && window.r40owner.said(e)) || '';
  const msgHtml = (m) => (m ? `<p class="r40setm${m.bad ? ' bad' : ''}" role="${m.bad ? 'alert' : 'status'}">${esc(m.text)}</p>` : '');
  const sec = (id, title, inner) => `<section id="${id}"><h2>${esc(title)}</h2>${inner}</section>`;

  /* ---------- 本人確認方式(ws.js omHtml / omSet;c2f0b PLAN-owner-method r2):讀 owner_method_status {method, can_change, why, cleared};改 owner_method_set {to} ---------- */
  const OM_ST = 'owner_method_status', OM_SET = 'owner_method_set';
  const OM = {
    title: '本人確認方式', biometry: '目前用指紋。', password: '目前用登入密碼。', windows_hello: '目前用 Windows Hello(PIN、指紋或臉,由 Windows 設定決定)。',
    winHow: '要改請到 Windows 設定 › 帳戶 › 登入選項。', toPw: '改用登入密碼', toBio: '改回指紋',
    warn: '用指紋:只有你的手指能核准 AIB 的動作。用登入密碼:知道這台電腦登入密碼的人,都能核准 AIB 的動作。之後可以在設定裡改回來。',
    sure: '確定改用登入密碼', no: '不要', wait: '等你在本人確認視窗按…', donePw: '已改成登入密碼。', doneBio: '已改回指紋。', fail: '沒有改:',
    cleared: 'AIB 啟動時清掉了一筆跟這次配對對不上的確認方式紀錄(可能是手動刪過檔,或有人動過)。現在只用指紋。', clearedPick: '要改用登入密碼,在這裡重新選一次。',
    nokey: '這次 AIB 啟動時沒有讀到本人確認的金鑰:現在不能做本人確認,也不能改方式。', notHere: '這台不能改本人確認方式。', cancel: '你按了取消,沒有改。',
    pageOnly: '只有這台 AIB 的內建頁能改。', read: '讀不到目前的方式。',
    omReset: '目前只用指紋:本人確認的金鑰或紀錄跟配對時不同。要重設:關掉 AIB,刪掉資料夾裡的 pair-key-pin.json 和 pair-key-method.json,再打開 AIB 重新配對一次。',
  };
  const OM_RESET = ['owner_key_not_as_paired', 'owner_method_no_pin', 'owner_method_record_not_as_paired', 'owner_method_pin_not_moved'];
  const OM_WHY = { owner_key_not_as_paired: 'omReset', owner_method_not_here: 'notHere', user_cancel: 'cancel', page_only: 'pageOnly' };
  const O = { d: null, bad: false, busy: false, ask: false, msg: null };
  async function omLoad() {
    if (!has(OM_ST)) return;
    try { const r = await ST.act({ type: OM_ST }); O.d = r && typeof r === 'object' && !Array.isArray(r) && typeof r.method === 'string' ? r : null; O.bad = !O.d; } catch (e) { O.d = null; O.bad = true; }
  }
  function omHtml() {
    if (!has(OM_ST)) return '';
    const d = O.d, msg = msgHtml(O.msg), btn = (k, t) => `<button type="button" class="s" ${k}>${esc(t)}</button>`;
    if (!d) return sec('r40om', OM.title, `<p class="dim">${O.bad ? esc(OM.read) : '…'}</p>${msg}`);
    if (OM_RESET.includes(d.why)) return sec('r40om', OM.title, `<p>${esc(OM.omReset)}</p>${msg}`); // 改不了,只寫重設的出路
    const m = d.method, set = has(OM_SET) && d.can_change === true;
    if (m === 'unknown') return sec('r40om', OM.title, `<p>${esc(OM.nokey)}</p>${msg}`); // 沒讀到金鑰 = 這次啟動本人確認都關:只寫定字
    let now = /^(biometry|password|windows_hello)$/.test(m) ? OM[m] : OM.read;
    if (d.cleared === 'owner_method_record_cleared' && m === 'biometry') now = OM.cleared + (set ? OM.clearedPick : '');
    let act = '';
    if (m === 'windows_hello') now += OM.winHow; // Windows 不能在 AIB 裡選:照實寫去哪改
    else if (O.busy) act = `<button type="button" class="s" disabled>${esc(OM.wait)}</button>`;
    else if (set && m === 'biometry' && O.ask) act = btn('data-r40omno', OM.no) + btn('data-r40omset="password"', OM.sure); // 換成較弱的要按兩次(只防誤按;真正的證明是本人確認窗)
    else if (set && m === 'biometry') act = btn('data-r40omask', OM.toPw);
    else if (set && m === 'password') act = btn('data-r40omset="biometry"', OM.toBio); // 改回較嚴的不用先問
    return sec('r40om', OM.title, `<p>${esc(now)}</p>${O.ask && !O.busy ? `<p class="dim r40setw">${esc(OM.warn)}</p>` : ''}${act ? `<div class="seg">${act}</div>` : ''}${msg}`);
  }
  async function omSet(to) {
    if (O.busy || !O.d || (to !== 'password' && to !== 'biometry') || !has(OM_SET) || O.d.can_change !== true) return;
    if (to === 'password' && !O.ask) return; // 沒先看過說明不送
    O.busy = true; O.ask = false; O.msg = null; repaint();
    try { await own(OM_SET, { to }, to === 'password' ? '本人確認改用登入密碼' : '本人確認改回指紋'); O.msg = { bad: false, text: to === 'password' ? OM.donePw : OM.doneBio }; }
    catch (e) { const k = OM_WHY[codeOf(e)]; O.msg = { bad: true, text: k ? OM[k] : said(e) || OM.fail + (codeOf(e) || '連不上') }; }
    O.busy = false; await omLoad(); repaint();
  }

  /* ---------- 自動接續上限(ws.js naHtml / naSet;5b560,aibd 18992 #947):next_auto_status → {limit};next_auto_set {limit: 0..99},0 = 關 = 不限 ---------- */
  const NA_ST = 'next_auto_status', NA_SET = 'next_auto_set', NA_DEF = 5;
  const NAW = {
    title: '自動接續上限', isOff: '目前不限:AI 做完寫的下一步,會一直自動接著送給它。', isOn: '目前:同一席連續自動送 {n} 次就停,等你打字給它再接續。', on: '開上限',
    n1: '連續', n2: '次就停', nLabel: '連續幾次就停(1–99)', save: '改成這個次數', note: '每次改這個設定,所有席都從 0 重新算。', read: '讀不到目前的設定。',
    pageOnly: '只能在這台 AIB 自己的頁面改。', fail: '沒改成:', doneOn: '已開上限:連續 {n} 次就停。', doneOff: '已關掉上限:不限次數。', bad: '次數要是 1 到 99。',
  };
  const naOk = (n) => Number.isInteger(n) && n >= 0 && n <= 99;
  const N = { d: null, bad: false, off: false, busy: false, n: NA_DEF, msg: null };
  async function naLoad() {
    if (!has(NA_ST)) return;
    try { const r = await ST.act({ type: NA_ST }); N.d = r && typeof r === 'object' && naOk(r.limit) ? { limit: r.limit } : null; N.bad = !N.d; N.off = false; if (N.d && N.d.limit > 0) N.n = N.d.limit; }
    catch (e) { N.d = null; N.bad = true; N.off = codeOf(e) === 'page_only'; }
  }
  function naHtml() {
    if (!has(NA_ST)) return '';
    const d = N.d, msg = msgHtml(N.msg);
    if (!d) return sec('r40na', NAW.title, `<p class="dim">${N.bad ? esc(N.off ? NAW.pageOnly : NAW.read) : '…'}</p>${msg}`);
    const can = has(NA_SET) && !N.busy, on = d.limit > 0, n = naOk(N.n) && N.n > 0 ? N.n : NA_DEF, dis = can ? '' : ' disabled';
    const sw = `<label class="row"><input type="checkbox" data-r40naon${on ? ' checked' : ''}${dis}><span>${esc(NAW.on)}</span></label>`;
    const num = on ? `<div class="seg r40nan"><span>${esc(NAW.n1)}</span><input type="number" data-r40nanum min="1" max="99" step="1" value="${n}"${dis} aria-label="${esc(NAW.nLabel)}"><span>${esc(NAW.n2)}</span><button type="button" class="s" data-r40naset${dis}>${esc(NAW.save)}</button></div>` : '';
    return sec('r40na', NAW.title, `<p>${esc(on ? NAW.isOn.replace('{n}', String(d.limit)) : NAW.isOff)}</p>${sw}${num}<p class="dim">${esc(NAW.note)}</p>${msg}`);
  }
  async function naSet(limit) {
    if (N.busy || !has(NA_SET)) return;
    if (!naOk(limit)) { N.msg = { bad: true, text: NAW.bad }; repaint(); return; }
    N.busy = true; N.msg = null; repaint();
    try { const r = await own(NA_SET, { limit }, limit > 0 ? '自動接續上限改成連續 ' + limit + ' 次' : '關掉自動接續上限'); const v = r && naOk(r.limit) ? r.limit : limit; N.d = { limit: v }; if (v > 0) N.n = v; N.msg = { bad: false, text: v > 0 ? NAW.doneOn.replace('{n}', String(v)) : NAW.doneOff }; }
    catch (e) { N.msg = { bad: true, text: codeOf(e) === 'page_only' ? NAW.pageOnly : said(e) || NAW.fail + (codeOf(e) || '連不上') }; }
    N.busy = false; repaint();
  }

  /* ---------- AI 互傳上限(ws.js tlHtml / tlSet;5b560 DESIGN-talk-limit-switch r0):talk_limit_status → {level, seat_per_hour, cabin_per_hour, round_limit};talk_limit_set {level} ---------- */
  // 只動「一席一小時」;整艙一小時與兩席 40 輪不管哪一檔都在(數字照 aibd 給的寫)。按一檔就送
  const TL_ST = 'talk_limit_status', TL_SET = 'talk_limit_set', TL_LV = ['standard', 'wide', 'off'];
  const TLW = {
    title: 'AI 互傳上限', standard: '標準', wide: '放寬', off: '關閉', isStd: '目前:每位夥伴一小時最多傳 {n} 封。', isWide: '目前:放寬,每位夥伴一小時最多傳 {n} 封。',
    isOff: '目前:不限每位夥伴一小時的封數。', keep: '整艙上限與 40 輪上限仍在:整艙一小時合計 {c} 封會先停,兩位夥伴來回 {r} 輪沒有人插話也會停。',
    read: '讀不到目前的設定。', pageOnly: '只能在這台 AIB 自己的頁面改。', fail: '沒改成:', done: '已改好。',
  };
  const tlN = (n) => (Number.isInteger(n) && n > 0 && n < 100000 ? n : null);
  function tlTake(r) {
    if (!r || typeof r !== 'object' || !TL_LV.includes(r.level)) return null;
    const c = tlN(r.cabin_per_hour), rd = tlN(r.round_limit), n = r.seat_per_hour === null ? null : tlN(r.seat_per_hour);
    if (!c || !rd || (r.level === 'off') !== (n === null)) return null; // 檔位跟數字對不上就當讀不到,不猜
    return { level: r.level, n, c, r: rd };
  }
  const TL = { d: null, bad: false, off: false, busy: false, msg: null };
  async function tlLoad() {
    if (!has(TL_ST)) return;
    try { TL.d = tlTake(await ST.act({ type: TL_ST })); TL.bad = !TL.d; TL.off = false; } catch (e) { TL.d = null; TL.bad = true; TL.off = codeOf(e) === 'page_only'; }
  }
  function tlHtml() {
    if (!has(TL_ST)) return '';
    const d = TL.d, msg = msgHtml(TL.msg);
    if (!d) return sec('r40tl', TLW.title, `<p class="dim">${TL.bad ? esc(TL.off ? TLW.pageOnly : TLW.read) : '…'}</p>${msg}`);
    const can = has(TL_SET) && !TL.busy;
    const now = d.level === 'off' ? TLW.isOff : (d.level === 'wide' ? TLW.isWide : TLW.isStd).replace('{n}', String(d.n));
    const btn = (lv) => `<button type="button" class="s${d.level === lv ? ' on' : ''}" data-r40tlset="${lv}" aria-pressed="${d.level === lv}"${can && d.level !== lv ? '' : ' disabled'}>${esc(TLW[lv])}</button>`;
    return sec('r40tl', TLW.title, `<p>${esc(now)}</p><div class="seg">${TL_LV.map(btn).join('')}</div><p class="dim">${esc(TLW.keep.replace('{c}', String(d.c)).replace('{r}', String(d.r)))}</p>${msg}`);
  }
  async function tlSet(level) {
    if (TL.busy || !has(TL_SET) || !TL_LV.includes(level)) return;
    TL.busy = true; TL.msg = null; repaint();
    try { const d = tlTake(await own(TL_SET, { level }, 'AI 互傳上限改成「' + TLW[level] + '」')); if (!d) throw Object.assign(new Error('odd'), { code: '回答不對' }); TL.d = d; TL.msg = { bad: false, text: TLW.done }; }
    catch (e) { TL.msg = { bad: true, text: codeOf(e) === 'page_only' ? TLW.pageOnly : said(e) || TLW.fail + (codeOf(e) || '連不上') }; await tlLoad(); }
    TL.busy = false; repaint();
  }

  /* ---------- 畫 / 讀 ---------- */
  const body = () => omHtml() + naHtml() + tlHtml();
  function html() {
    if (Date.now() - ST.at > 30000) load(); // 打開設定頁才讀;30 秒內不重讀
    return `<div id="r40set">${body()}</div>`;
  }
  function repaint() { const el = document.getElementById('r40set'); if (!el) return; const h = body(); if (el.innerHTML !== h) el.innerHTML = h; }
  let loading = null;
  function load() {
    if (!ST.act || loading) return loading;
    ST.at = Date.now();
    loading = Promise.all([omLoad(), naLoad(), tlLoad()]).finally(() => { loading = null; repaint(); });
    return loading;
  }
  document.addEventListener('click', (e) => {
    const t = e.target.closest && e.target.closest('#r40set [data-r40omask],#r40set [data-r40omno],#r40set [data-r40omset],#r40set [data-r40naon],#r40set [data-r40naset],#r40set [data-r40tlset]'); if (!t) return;
    if (t.hasAttribute('data-r40tlset')) { tlSet(t.getAttribute('data-r40tlset')); return; } // AI 互傳上限:按一檔就送
    // 自動接續上限:開 = 用記得的次數(沒有就 5);關 = 0;次數改完按「改成這個次數」才送(打字中不送)
    if (t.hasAttribute('data-r40naon')) { naSet(t.checked ? (naOk(N.n) && N.n > 0 ? N.n : NA_DEF) : 0); return; }
    if (t.hasAttribute('data-r40naset')) { const i = document.querySelector('#r40set [data-r40nanum]'), v = i ? Number(i.value) : NaN; naSet(Number.isInteger(v) && v >= 1 ? v : -1); return; }
    if (t.hasAttribute('data-r40omask')) { O.ask = true; O.msg = null; repaint(); return; }
    if (t.hasAttribute('data-r40omno')) { O.ask = false; repaint(); return; }
    omSet(t.getAttribute('data-r40omset'));
  });
  window.r40set = { html, repaint, load, init(o) { ST.act = o.act; ST.ver = o.ver; ST.at = 0; }, _t: { O, omHtml, omSet, omLoad, N, naHtml, naSet, naLoad, TL, tlHtml, tlSet, tlLoad, ST } };
  if (typeof window.__r40setHook === 'function') window.__r40setHook();
})();
