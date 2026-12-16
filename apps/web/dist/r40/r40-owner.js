// r40 共用「本人驗證」(b58db 12-15;9ad07 派工:外觀接 r40b 的 sys() 確認窗與它的字,流程照 ws.js fingerAct)
// 流程:送 act → aibd 回 202 + ticket(+ expires_at、shown、words、code)= 要本人在這台的系統驗證窗(Touch ID / Windows Hello)按過
//   → 頁面畫 r40b 的確認窗(.ov > .sys):要做什麼、短碼、還剩幾秒、「取消」;每 1 秒問 GET /api/v1/owner/tickets/{ticket}
//   → approved:帶 ticket 重送一次拿結果;denied / expired / unavailable / 時間到 / 按取消:收窗,丟出 finger_* 的錯(頁面照 SAY 寫一句)
//   → aibd 沒有 tickets 這支(404):照 ws.js 舊路,每秒帶 ticket 重送,owner_check_not_approved 就再等
// 驗證窗是系統的(aibd 叫出來的);這裡只畫「等你在驗證窗確認」,沒有假的「按指紋」鈕。shell.js 不改:窗畫在外框的 #over(跟 sys() 同一個位置、同一套 class)。
(function () {
  'use strict';
  const tok = () => { try { return sessionStorage.getItem('aib.page_credential') || ''; } catch (e) { return ''; } };
  async function call(method, path, body) {
    const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
    const h = tabH({ Authorization: 'Bearer ' + tok() });
    if (body) h['Content-Type'] = 'application/json';
    const r = await fetch(path, { method, headers: h, body: body ? JSON.stringify(body) : undefined, cache: 'no-store', credentials: 'omit' });
    const j = await r.json().catch(() => ({}));
    if (!r.ok) { const c = j.reason || j.code || 'HTTP ' + r.status; throw Object.assign(new Error(c), { code: c, status: r.status, body: j }); }
    return Object.assign(j && typeof j === 'object' ? j : {}, { __status: r.status });
  }
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const isWin = () => /Windows/i.test(navigator.userAgent || '');
  // 沒做成的一句(ws.js FP_NO 同義;r40b A.deny 的「剛剛沒有確認,所以什麼都沒改」放後面)
  const SAY = { finger_cancel: '你按了取消', finger_denied: '驗證窗按了拒絕', finger_expired: '時間到了', finger_timeout: '時間到了', owner_check_unavailable: '這台現在叫不出驗證窗', pair_carried: 'aibd 剛換過版,這一頁的配對要重新配對才能做這件事;請重新配對', carried_pair_read_and_safe_only: 'aibd 剛換過版,這一頁的配對要重新配對才能做這件事;請重新配對', carried_pair_safe_seats_only: 'aibd 剛換過版,這一頁的配對要重新配對才能對這一席送字;請重新配對', reconfirm_failed: 'aibd 剛換過版,重新確認沒有成功' };
  const said = (e) => (SAY[e && e.code] ? SAY[e.code] + ',所以什麼都沒改。' : '');
  const CODE_RE = /^[A-Z0-9]{4,8}$/;

  let cur = null;
  function draw() {
    const o = cur, box = document.getElementById('over');
    if (!o || !box) return;
    const left = Math.max(0, Math.ceil((o.until - Date.now()) / 1000));
    const html = `<div class="ov"><div class="sys" role="dialog" aria-modal="true" aria-labelledby="r40vt"><h2 id="r40vt">${isWin() ? 'Windows Hello' : 'Touch ID'}:確認是你本人</h2>`
      + `<p>${esc(o.what)}</p>${o.lines.length ? `<ul>${o.lines.map((l) => `<li>${l[0] ? esc(l[0]) + ':' : ''}${esc(l[1])}</li>`).join('')}</ul>` : ''}`
      + (o.code ? `<p data-st="margin:8px 0">短碼:<span class="sc">${esc(o.code)}</span></p><small>和驗證窗上的短碼一樣才同意。</small>` : '')
      + `<p data-r40vleft>等你在這台的驗證窗確認 · 還剩 ${left} 秒</p>`
      + `<div class="acts"><button class="s" type="button" data-r40v="cancel">取消</button></div></div></div>`;
    if (!box.querySelector('[data-r40v]')) { box.innerHTML = html; box.querySelector('[data-r40v]').focus(); }
    else { const p = box.querySelector('[data-r40vleft]'); if (p) p.textContent = `等你在這台的驗證窗確認 · 還剩 ${left} 秒`; }
  }
  function shut() { const box = document.getElementById('over'); if (box && box.querySelector('[data-r40v]')) box.innerHTML = ''; cur = null; }
  document.addEventListener('click', (e) => { const t = e.target.closest && e.target.closest('[data-r40v="cancel"]'); if (t && cur) { e.preventDefault(); e.stopImmediatePropagation(); cur.abort = true; } }, true);
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && cur) { e.preventDefault(); e.stopImmediatePropagation(); cur.abort = true; } }, true);

  // 換版延續來的配對(18992 12-16):act 回 403 pair_carried ⇒ 先問 GET pair/status;reconfirm = true 才放「按指紋確認」:
  //   按了送 POST /api/v1/pair/reconfirm {act(aibd 403 帶的 reconfirm_act 優先), seat_id?}(aibd 自己叫驗證窗),成功(204)就把同一個 act 再送一次;配對不清掉。
  //   reconfirm 不是 true(這台叫不出驗證窗)⇒ 丟 pair_carried(SAY:請重新配對)。act 不在 aibd 的表上(reconfirm_act_unknown)⇒ 照 ws.js 退回 type_dgrs
  // 被延續配對擋下的樣子(aeb5c VERIFY-r5 M,9ad07 12-16):aibd seat_input.rs refuse_carried 回 403 {code: carried_pair_read_and_safe_only
  //   (開席 / 再啟動 / 改樹 / 指派 / 事件卡 / 寫資料夾) 或 carried_pair_safe_seats_only(對非安全席送字), reconfirm_act};別處回 pair_carried(沒有 reconfirm_act)。
  //   有 reconfirm_act 就算,不只認 pair_carried
  const CARRIED = ['pair_carried', 'carried_pair_read_and_safe_only', 'carried_pair_safe_seats_only'];
  const isCarried = (e) => !!e && (e.status === 403 || e.status == null) && ((e.body && typeof e.body.reconfirm_act === 'string' && !!e.body.reconfirm_act) || CARRIED.includes(e.code));
  let rc = null;
  function rcDraw(o) {
    const box = document.getElementById('over'); if (!box) return;
    box.innerHTML = `<div class="ov"><div class="sys" role="dialog" aria-modal="true" aria-labelledby="r40rct"><h2 id="r40rct">aibd 剛換過版</h2>`
      + `<p>這個配對要按指紋重新確認一次,才能${esc(o.what)}。</p>`
      + (o.busy ? '<p data-r40vleft>等你在這台的驗證窗確認…</p>' : '<small>確認後會接著做剛才那件事;配對不會被清掉。</small>')
      + `<div class="acts"><button class="s" type="button" data-r40v="rcno">取消</button>${o.busy ? '' : '<button class="s g" type="button" data-r40v="rcgo">按指紋確認</button>'}</div></div></div>`;
    const b = box.querySelector(o.busy ? '[data-r40v="rcno"]' : '[data-r40v="rcgo"]'); if (b) b.focus();
  }
  document.addEventListener('click', (e) => {
    const t = e.target.closest && e.target.closest('[data-r40v="rcgo"],[data-r40v="rcno"]'); if (!t || !rc) return;
    e.preventDefault(); e.stopImmediatePropagation(); const o = rc; rc = null; o.done(t.dataset.r40v === 'rcgo');
  }, true);
  // 同時好幾個 act 被擋(一次開好幾位 AI):只問一次指紋,大家等同一個結果
  let rcP = null;
  const carried = (type, body, what, key) => rcP || (rcP = carried1(type, body, what, key).finally(() => { rcP = null; }));
  async function carried1(type, body, what, key) {
    const st = await call('GET', '/api/v1/pair/status').catch(() => null);
    if (!(st && st.reconfirm === true)) throw Object.assign(new Error('pair_carried'), { code: 'pair_carried', status: 403 }); // 叫不出驗證窗 ⇒ 請重新配對
    const o = { what: what || type, busy: false };
    const yes = await new Promise((done) => { rc = Object.assign(o, { done }); rcDraw(o); });
    const box = document.getElementById('over');
    if (!yes) { if (box) box.innerHTML = ''; throw Object.assign(new Error('finger_cancel'), { code: 'finger_cancel' }); }
    o.busy = true; rcDraw(o);
    const ask = (a) => call('POST', '/api/v1/pair/reconfirm', Object.assign({ act: a }, body && body.seat_id ? { seat_id: String(body.seat_id) } : {}));
    try { try { await ask(typeof key === 'string' && key ? key : type); } catch (e) { if (!e || e.code !== 'reconfirm_act_unknown') throw e; await ask('type_dgrs'); } }
    catch (e) { throw Object.assign(new Error('reconfirm_failed'), { code: SAY[e && e.code] ? e.code : 'reconfirm_failed', status: e && e.status, body: e && e.body }); }
    finally { if (box && box.querySelector('#r40rct')) box.innerHTML = ''; }
  }
  /** 送一個要本人驗證的 act。what = 沒有 aibd 的 words 時寫的那句;more = 接在 aibd 的 shown 後面的幾行 [[標題, 字]](頁面自己知道的實話,例:技能開了誰讀得到),或 (aibd 第一次的回應) => 那幾行(要拿 aibd 的 sha8 對照時)。回 aibd 的結果;沒做成丟 {code: finger_* | aibd 的原因} */
  async function act(type, body, what, more, again) {
    let first;
    try { first = await call('POST', '/api/v1/act', Object.assign({ type }, body)); }
    catch (e) { if (isCarried(e) && !again) { await carried(type, body, what, e.body && e.body.reconfirm_act); return act(type, body, what, more, true); } throw e; }
    if (!(first.__status === 202 && first.ticket)) return first;
    const exp = Date.parse(String(first.expires_at || '')), ticket = String(first.ticket);
    const until = Number.isFinite(exp) && exp > Date.now() ? Math.min(exp, Date.now() + 900000) : Date.now() + 600000;
    const code = String(first.code || first.pair_code || '').toUpperCase();
    cur = { what: String(first.words || what || type), lines: (Array.isArray(first.shown) ? first.shown.map((x) => [String((x && x.k) || ''), String((x && x.v) || '')]) : []).concat(typeof more === 'function' ? more(first) : Array.isArray(more) ? more : []), code: CODE_RE.test(code) ? code : '', until, abort: false };
    draw();
    const o = cur;
    let probe = true;
    try {
      for (;;) {
        await new Promise((ok) => setTimeout(ok, 1000));
        if (o.abort) throw Object.assign(new Error('finger_cancel'), { code: 'finger_cancel' });
        if (Date.now() > until) throw Object.assign(new Error('finger_timeout'), { code: 'finger_timeout' });
        draw();
        if (probe) {
          const t = await call('GET', '/api/v1/owner/tickets/' + encodeURIComponent(ticket)).catch(() => null);
          const st = t && String(t.state || '');
          if (!st) probe = false;
          else if (st === 'unavailable') throw Object.assign(new Error('owner_check_unavailable'), { code: 'owner_check_unavailable', why: t.reason });
          else if (st === 'denied' || st === 'expired') throw Object.assign(new Error('finger_' + st), { code: 'finger_' + st });
          else if (st !== 'approved') continue;
        }
        try { const r = await call('POST', '/api/v1/act', Object.assign({ type }, body, { ticket })); if (r.__status !== 202) return r; }
        catch (e) { if (e && e.code !== 'owner_check_not_approved') throw e; }
      }
    } finally { if (cur === o) shut(); }
  }
  window.r40owner = { act, said, isCarried, _SAY: SAY, _carried: carried };
})();
