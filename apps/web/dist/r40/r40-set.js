// r40 頂列「設定」頁下半(b58db 12-16;9ad07 派工:舊頁 ⚙️ 設定有、新畫面還沒有的幾塊搬過來,39ac5 實開對過)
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

  /* ---------- 畫 / 讀 ---------- */
  const body = () => omHtml();
  function html() {
    if (Date.now() - ST.at > 30000) load(); // 打開設定頁才讀;30 秒內不重讀
    return `<div id="r40set">${body()}</div>`;
  }
  function repaint() { const el = document.getElementById('r40set'); if (!el) return; const h = body(); if (el.innerHTML !== h) el.innerHTML = h; }
  let loading = null;
  function load() {
    if (!ST.act || loading) return loading;
    ST.at = Date.now();
    loading = Promise.all([omLoad()]).finally(() => { loading = null; repaint(); });
    return loading;
  }
  document.addEventListener('click', (e) => {
    const t = e.target.closest && e.target.closest('#r40set [data-r40omask],#r40set [data-r40omno],#r40set [data-r40omset]'); if (!t) return;
    if (t.hasAttribute('data-r40omask')) { O.ask = true; O.msg = null; repaint(); return; }
    if (t.hasAttribute('data-r40omno')) { O.ask = false; repaint(); return; }
    omSet(t.getAttribute('data-r40omset'));
  });
  window.r40set = { html, repaint, load, init(o) { ST.act = o.act; ST.ver = o.ver; ST.at = 0; }, _t: { O, omHtml, omSet, omLoad, ST } };
  if (typeof window.__r40setHook === 'function') window.__r40setHook();
})();
