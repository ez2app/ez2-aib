// r40 頂列「設定」頁最下面:問題回報(aibd 的 support_preview;crates/aib-support)。先看全文,再決定要不要存;AIB 不會送出。
// 存檔存的就是畫面上這一份字,不再問 aibd 第二次。改了要放哪些 ⇒ 舊的那份收起來,重看才能存(看到的 = 存下的)。
// 全文標 data-no-t:它已經是這個畫面的語言,r40-i18n.js 不再換它的字。
(function () {
  'use strict';
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const ACT = 'support_preview';
  const PARTS = [['versions', '版本'], ['plugins', '外掛'], ['checks', '體檢結果']];
  const W = {
    title: '問題回報', lead: 'AIB 出問題時,可以把版本、外掛和體檢結果整理成一份文字。先看內容,再決定要不要存。', not: 'AIB 不會把它送出去。',
    names: '也放其他外掛的名字', look: '看內容', again: '重新整理一份', busy: '正在整理…', region: '問題回報的內容', save: '存成檔', hide: '收起來',
    saved: '已交給瀏覽器存檔,通常在「下載」資料夾。要寄的話,請自己附上那個檔。', pageOnly: '只能在這台 AIB 自己的頁面做。', wait: '上一份還在整理,等一下再按。', odd: '讀不懂 AIB 的回答,沒有東西可以看。', fail: '沒有做成。',
  };
  const ST = { act: null, ver: null };
  const R = { off: new Set(), names: false, busy: false, text: '', file: '', msg: null };
  const has = () => { const v = ST.ver && ST.ver(), c = v && v.capabilities; return !!(ST.act && c && Array.isArray(c.acts) && c.acts.includes(ACT)); };
  const codeOf = (e) => (e && (e.code || (e.body && (e.body.reason || e.body.code)))) || '';
  const lang = () => { const l = String((document.documentElement && document.documentElement.lang) || ''); return ['en', 'ja', 'ko'].includes(l.slice(0, 2)) ? l.slice(0, 2) : 'zh-TW'; };
  const tick = (k, label, on, dis) => `<label class="r40rpc"><input type="checkbox" data-r40rp="${k}"${on ? ' checked' : ''}${dis ? ' disabled' : ''}><span>${esc(label)}</span></label>`;

  function body() {
    if (!has()) return '';
    const boxes = PARTS.map(([k, label]) => tick(k, label, !R.off.has(k), R.busy)).join('') + tick('names', W.names, R.names, R.busy || R.off.has('plugins'));
    const go = R.busy ? `<button type="button" class="s" disabled>${esc(W.busy)}</button>` : `<button type="button" class="s" data-r40rpgo>${esc(R.text ? W.again : W.look)}</button>`;
    const shown = R.text ? `<pre class="r40rpt" data-no-t tabindex="0" role="region" aria-label="${esc(W.region)}">${esc(R.text)}</pre><div class="seg"><button type="button" class="s" data-r40rpsave>${esc(W.save)}</button><button type="button" class="s" data-r40rphide>${esc(W.hide)}</button></div>` : '';
    const m = R.msg ? `<p class="r40setm${R.msg.bad ? ' bad' : ''}" role="${R.msg.bad ? 'alert' : 'status'}"><span>${esc(R.msg.text)}</span>${R.msg.code ? ` <code data-no-t>${esc(R.msg.code)}</code>` : ''}</p>` : '';
    return `<section id="r40rp"><h2>${esc(W.title)}</h2><p>${esc(W.lead)}</p><p class="dim">${esc(W.not)}</p><div class="r40rps">${boxes}</div><div class="seg">${go}</div>${shown}${m}</section>`;
  }
  const html = () => `<div id="r40report">${body()}</div>`;
  function repaint() {
    const el = document.getElementById('r40report'); if (!el) return;
    const h = body(); if (R.h === h && el.firstChild) return; R.h = h;
    const at = document.activeElement, k = at && el.contains(at) ? ['data-r40rp', 'data-r40rpgo', 'data-r40rpsave'].find((a) => at.hasAttribute(a)) : null, v = k && at.getAttribute(k);
    el.innerHTML = h;
    if (k) { const b = el.querySelector(`[${k}${v ? `="${v}"` : ''}]`); if (b) b.focus(); } // 鍵盤的位置留在剛按的那一個
  }
  const drop = () => { R.text = ''; R.file = ''; R.msg = null; };

  function pick(k, on) {
    if (R.busy) return;
    if (k === 'names') R.names = on;
    else if (PARTS.some(([p]) => p === k)) { if (on) R.off.delete(k); else R.off.add(k); }
    drop(); repaint();
  }
  async function look() {
    if (R.busy || !has()) return;
    R.busy = true; drop(); repaint();
    const ask = { type: ACT, lang: lang(), leave_out: PARTS.map(([p]) => p).filter((p) => R.off.has(p)), plugin_names: R.names && !R.off.has('plugins') };
    try {
      const r = await ST.act(ask);
      if (r && typeof r.text === 'string' && r.text && /^aib-support-\d{8}-\d{6}Z\.txt$/.test(r.file_name)) { R.text = r.text; R.file = r.file_name; }
      else R.msg = { bad: true, text: W.odd };
    } catch (e) {
      const c = codeOf(e);
      R.msg = { bad: true, text: c === 'page_only' ? W.pageOnly : c === 'support_busy' ? W.wait : W.fail, code: c === 'page_only' || c === 'support_busy' ? '' : c };
    }
    R.busy = false; repaint();
  }
  function save() {
    if (!R.text) return;
    const a = document.createElement('a');
    a.href = 'data:text/plain;charset=utf-8,' + encodeURIComponent(R.text); a.download = R.file;
    document.body.appendChild(a); a.click(); a.remove();
    R.msg = { bad: false, text: W.saved }; repaint();
  }
  document.addEventListener('change', (e) => {
    const t = e.target; if (t && t.matches && t.matches('#r40report [data-r40rp]')) pick(t.getAttribute('data-r40rp'), t.checked);
  });
  document.addEventListener('click', (e) => {
    const t = e.target.closest && e.target.closest('#r40report [data-r40rpgo],#r40report [data-r40rpsave],#r40report [data-r40rphide]'); if (!t) return;
    if (t.hasAttribute('data-r40rpgo')) look(); else if (t.hasAttribute('data-r40rpsave')) save(); else { drop(); repaint(); }
  });
  window.r40report = { html, repaint, init(o) { ST.act = o.act; ST.ver = o.ver; repaint(); }, _t: { R, W, body, pick, look, save } };
  if (typeof window.__r40reportHook === 'function') window.__r40reportHook();
})();
