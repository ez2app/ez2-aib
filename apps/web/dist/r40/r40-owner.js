// r40 共用「本人驗證」(b58db 12-15;9ad07 派工:外觀接 r40b 的 sys() 確認窗與它的字,流程照 ws.js fingerAct)
// 流程:送 act → aibd 回 202 + ticket(+ expires_at、shown、words、code)= 要本人在這台的系統驗證窗(Touch ID / Windows Hello)按過
//   → 頁面畫 r40b 的確認窗(.ov > .sys):要做什麼、短碼、還剩幾秒、「取消」;每 1 秒問 GET /api/v1/owner/tickets/{ticket}
//   → approved:帶 ticket 重送一次拿結果;denied / expired / unavailable / 時間到 / 按取消:收窗,丟出 finger_* 的錯(頁面照 SAY 寫一句)
//   → aibd 沒有 tickets 這支(404):照 ws.js 舊路,每秒帶 ticket 重送,owner_check_not_approved 就再等
// 驗證窗是系統的(aibd 叫出來的);這裡只畫「等你在驗證窗確認」,沒有假的「按指紋」鈕。shell.js 不改:窗畫在外框的 #over(跟 sys() 同一個位置、同一套 class)。
(function () {
  'use strict';
  // R22 四語(39ac5 12-17,9ad07 r41,Andy「其他強力推」):中文那句就是鍵(SAY 的值也是);en / ja / ko 照表換,{x} 換成值;語言看 <html lang>,表裡沒有的照中文。
  //   what(要做什麼)、shown 是 aibd 或叫的頁面給的,照原樣;頁面自己給的那幾行標題(more)由叫的那一支換
  const TR = {
    en: { '做一件要你本人確認的事': 'Do something that needs you to confirm it is you', '你按了取消': 'You pressed Cancel', '驗證窗按了拒絕': 'Deny was pressed in the check window', '時間到了': 'Time ran out', '這台現在叫不出驗證窗': 'This computer cannot show the check window right now', 'aibd 剛換過版,這一頁的配對要重新配對才能做這件事;請重新配對': 'aibd was just updated; this page must be paired again to do this. Please pair again', 'aibd 剛換過版,這一頁的配對要重新配對才能對這一席送字;請重新配對': 'aibd was just updated; this page must be paired again to send text to this seat. Please pair again', 'aibd 剛換過版,重新確認沒有成功': 'aibd was just updated and the re-confirmation failed', '{w},所以什麼都沒改。': '{w}, so nothing was changed.', '{h}:確認是你本人': '{h}: confirm it is you', '確認是你本人': 'Confirm it is you', '{k}:': '{k}: ', '短碼:': 'Short code: ', '和驗證窗上的短碼一樣才同意。': 'Approve only if it matches the short code in the check window.', '等你在這台的驗證窗確認 · 還剩 {s} 秒': 'Waiting for you to confirm in this computer\'s check window · {s} s left', '取消': 'Cancel', 'aibd 剛換過版': 'aibd was just updated', '這個配對要按指紋重新確認一次,才能{w}。': 'To {w}, this pairing must be confirmed again with your fingerprint.', '等你在這台的驗證窗確認…': 'Waiting for you to confirm in this computer\'s check window…', '確認後會接著做剛才那件事;配對不會被清掉。': 'After you confirm, it carries on with what you just did; the pairing is not cleared.', '按指紋確認': 'Confirm with fingerprint' },
    ja: { '做一件要你本人確認的事': '本人確認が必要な操作をする', '你按了取消': 'キャンセルが押されました', '驗證窗按了拒絕': '確認ウィンドウで拒否されました', '時間到了': '時間切れです', '這台現在叫不出驗證窗': 'このパソコンでは今、確認ウィンドウを出せません', 'aibd 剛換過版,這一頁的配對要重新配對才能做這件事;請重新配對': 'aibd が更新されたばかりです。これを行うにはこのページを再ペアリングする必要があります。再ペアリングしてください', 'aibd 剛換過版,這一頁的配對要重新配對才能對這一席送字;請重新配對': 'aibd が更新されたばかりです。この席に送信するにはこのページを再ペアリングする必要があります。再ペアリングしてください', 'aibd 剛換過版,重新確認沒有成功': 'aibd が更新されたばかりで、再確認に失敗しました', '{w},所以什麼都沒改。': '{w}。そのため何も変更していません。', '{h}:確認是你本人': '{h}:ご本人の確認', '確認是你本人': 'ご本人の確認', '{k}:': '{k}:', '短碼:': '短いコード:', '和驗證窗上的短碼一樣才同意。': '確認ウィンドウの短いコードと同じ場合だけ承認してください。', '等你在這台的驗證窗確認 · 還剩 {s} 秒': 'このパソコンの確認ウィンドウでの確認を待っています · 残り {s} 秒', '取消': 'キャンセル', 'aibd 剛換過版': 'aibd が更新されました', '這個配對要按指紋重新確認一次,才能{w}。': '{w}:このペアリングは指紋でもう一度確認する必要があります。', '等你在這台的驗證窗確認…': 'このパソコンの確認ウィンドウでの確認を待っています…', '確認後會接著做剛才那件事;配對不會被清掉。': '確認すると、さきほどの操作を続けます。ペアリングは消えません。', '按指紋確認': '指紋で確認' },
    ko: { '做一件要你本人確認的事': '본인 확인이 필요한 작업 하기', '你按了取消': '취소를 눌렀습니다', '驗證窗按了拒絕': '확인 창에서 거부를 눌렀습니다', '時間到了': '시간이 지났습니다', '這台現在叫不出驗證窗': '이 컴퓨터에서는 지금 확인 창을 띄울 수 없습니다', 'aibd 剛換過版,這一頁的配對要重新配對才能做這件事;請重新配對': 'aibd가 방금 업데이트되었습니다. 이 작업을 하려면 이 페이지를 다시 페어링해야 합니다. 다시 페어링하세요', 'aibd 剛換過版,這一頁的配對要重新配對才能對這一席送字;請重新配對': 'aibd가 방금 업데이트되었습니다. 이 자리에 글을 보내려면 이 페이지를 다시 페어링해야 합니다. 다시 페어링하세요', 'aibd 剛換過版,重新確認沒有成功': 'aibd가 방금 업데이트되었고 다시 확인하지 못했습니다', '{w},所以什麼都沒改。': '{w}. 그래서 아무것도 바뀌지 않았습니다.', '{h}:確認是你本人': '{h}: 본인 확인', '確認是你本人': '본인 확인', '{k}:': '{k}: ', '短碼:': '짧은 코드: ', '和驗證窗上的短碼一樣才同意。': '확인 창의 짧은 코드와 같을 때만 승인하세요.', '等你在這台的驗證窗確認 · 還剩 {s} 秒': '이 컴퓨터의 확인 창에서 확인하기를 기다리는 중 · {s}초 남음', '取消': '취소', 'aibd 剛換過版': 'aibd가 방금 업데이트되었습니다', '這個配對要按指紋重新確認一次,才能{w}。': '{w}: 이 페어링은 지문으로 한 번 더 확인해야 합니다.', '等你在這台的驗證窗確認…': '이 컴퓨터의 확인 창에서 확인하기를 기다리는 중…', '確認後會接著做剛才那件事;配對不會被清掉。': '확인하면 방금 하던 일을 이어서 합니다. 페어링은 지워지지 않습니다.', '按指紋確認': '지문으로 확인' },
  };
  const lg = () => { const l = String((document.documentElement && document.documentElement.lang) || 'zh-TW'); return TR[l] ? l : TR[l.split('-')[0]] ? l.split('-')[0] : ''; };
  const tr = (s, v) => { const T = TR[lg()], o = (T && T[s]) || s; return v ? o.replace(/\{(\w+)\}/g, (m, k) => (k in v ? String(v[k]) : m)) : o; };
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
  // 驗證窗的標題(r45 預覽 3;9ad07、afb95):瀏覽器看得出 Windows / Mac 才寫 Windows Hello / Touch ID,其他(Linux、看不出)寫中性的「確認是你本人」。
  //   只是外觀的猜測:aibd 的 ticket 沒帶確認方式;照 aibd 實際的確認方式寫標題要另接(留 r46)
  const osKind = () => (typeof AIB_PAGE === 'object' && AIB_PAGE && typeof AIB_PAGE.os === 'function' ? AIB_PAGE.os() : '');
  const title = () => { const k = osKind(); return k === 'win' ? tr('{h}:確認是你本人', { h: 'Windows Hello' }) : k === 'mac' ? tr('{h}:確認是你本人', { h: 'Touch ID' }) : tr('確認是你本人'); };
  // 沒做成的一句(ws.js FP_NO 同義;r40b A.deny 的「剛剛沒有確認,所以什麼都沒改」放後面)
  const SAY = { finger_cancel: '你按了取消', finger_denied: '驗證窗按了拒絕', finger_expired: '時間到了', finger_timeout: '時間到了', owner_check_unavailable: '這台現在叫不出驗證窗', pair_carried: 'aibd 剛換過版,這一頁的配對要重新配對才能做這件事;請重新配對', carried_pair_read_and_safe_only: 'aibd 剛換過版,這一頁的配對要重新配對才能做這件事;請重新配對', carried_pair_safe_seats_only: 'aibd 剛換過版,這一頁的配對要重新配對才能對這一席送字;請重新配對', reconfirm_failed: 'aibd 剛換過版,重新確認沒有成功' }; // R22:值是 tr 的鍵
  const said = (e) => (SAY[e && e.code] ? tr('{w},所以什麼都沒改。', { w: tr(SAY[e.code]) }) : '');
  // aibd 的 shown 每列的標題照語言換(表在 r40-i18n.js;沒有的照 aibd 的字),值一律照 aibd 給的不換:這個窗標了 data-no-t,r40-i18n 的整頁換字不會進來,要自己換(aeb5c 12-19 M1)
  const kt = (k) => (window.r40i18n && typeof window.r40i18n.t === 'function' ? window.r40i18n.t(k) : k);
  const CODE_RE = /^[A-Z0-9]{4,8}$/;
  // 本人驗證單的期限(39ac5 12-17 r41,9ad07;同 ws.js fpShown/fpHard):expires_at 是 ISO 或 unix 秒都收;倒數照它(最多 15 分),
  //   沒給 = aibd 單的壽命 120 秒(owner_ok TICKET_SECS);hard = 問得到單的狀態時真的放棄的時間(有期限照期限,沒有最多 15 分,其間等 aibd 說到期)
  const TICKET_SECS = 120;
  const expMs = (v) => { const n = typeof v === 'number' ? (v < 1e12 ? v * 1000 : v) : Date.parse(String(v || '')); return Number.isFinite(n) ? n : NaN; };
  const shownUntil = (r, now = Date.now()) => { const e = expMs(r && r.expires_at); return e > now ? Math.min(e, now + 900000) : now + TICKET_SECS * 1000; };
  const hardUntil = (r, now = Date.now()) => { const e = expMs(r && r.expires_at); return e > now ? Math.min(e, now + 900000) : now + 900000; };

  let cur = null;
  function draw() {
    const o = cur, box = document.getElementById('over');
    if (!o || !box) return;
    const left = Math.max(0, Math.ceil((o.until - Date.now()) / 1000));
    const html = `<div class="ov"><div class="sys" data-no-t role="dialog" aria-modal="true" aria-labelledby="r40vt"><h2 id="r40vt">${esc(title())}</h2>`
      + `<p>${esc(o.what)}</p>${o.lines.length ? `<ul>${o.lines.map((l) => `<li>${l[0] ? esc(tr('{k}:', { k: l[0] })) : ''}${esc(l[1])}</li>`).join('')}</ul>` : ''}`
      + (o.code ? `<p data-st="margin:8px 0">${esc(tr('短碼:'))}<span class="sc">${esc(o.code)}</span></p><small>${esc(tr('和驗證窗上的短碼一樣才同意。'))}</small>` : '')
      + `<p data-r40vleft>${esc(tr('等你在這台的驗證窗確認 · 還剩 {s} 秒', { s: left }))}</p>`
      + `<div class="acts"><button class="s" type="button" data-r40v="cancel">${esc(tr('取消'))}</button></div></div></div>`;
    if (!box.querySelector('[data-r40v]')) { box.innerHTML = html; box.querySelector('[data-r40v]').focus(); }
    else { const p = box.querySelector('[data-r40vleft]'); if (p) p.textContent = tr('等你在這台的驗證窗確認 · 還剩 {s} 秒', { s: left }); }
  }
  function shut() { const box = document.getElementById('over'); if (box && box.querySelector('[data-r40v]')) box.innerHTML = ''; cur = null; }
  document.addEventListener('click', (e) => { const t = e.target.closest && e.target.closest('[data-r40v="cancel"]'); if (t && cur) { e.preventDefault(); e.stopImmediatePropagation(); cur.abort = true; } }, true);
  document.addEventListener('keydown', (e) => { if (e.key !== 'Escape' || !(cur || rc)) return; e.preventDefault(); e.stopImmediatePropagation(); if (cur) cur.abort = true; else { const o = rc; rc = null; o.done(false); } }, true); // 「要按指紋重新確認」那個窗也一樣:Esc = 取消,不能沒有回音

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
    box.innerHTML = `<div class="ov"><div class="sys" data-no-t role="dialog" aria-modal="true" aria-labelledby="r40rct"><h2 id="r40rct">${esc(tr('aibd 剛換過版'))}</h2>`
      + `<p>${esc(tr('這個配對要按指紋重新確認一次,才能{w}。', { w: o.what }))}</p>`
      + (o.busy ? `<p data-r40vleft>${esc(tr('等你在這台的驗證窗確認…'))}</p>` : `<small>${esc(tr('確認後會接著做剛才那件事;配對不會被清掉。'))}</small>`)
      + `<div class="acts"><button class="s" type="button" data-r40v="rcno">${esc(tr('取消'))}</button>${o.busy ? '' : `<button class="s g" type="button" data-r40v="rcgo">${esc(tr('按指紋確認'))}</button>`}</div></div></div>`;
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
    const o = { what: what || tr('做一件要你本人確認的事'), busy: false };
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
  // more 也可以是 {echo: ['at', 'until']}(b58db 12-19 r47,DESIGN-r47-talk-perm-page r3 〇之 2):第二次帶單時,把第一次回應裡這幾個欄位原樣帶回去;少一個 ⇒ 不開窗、不送第二次
  //   帶單那一次出錯的,錯誤上記 ticketed(aibd 可能已經做了)和 until(單號到期的毫秒),叫的那一支自己決定怎麼寫
  async function act(type, body, what, more, again) {
    let first;
    try { first = await call('POST', '/api/v1/act', Object.assign({ type }, body)); }
    catch (e) { if (isCarried(e) && !again) { await carried(type, body, what, e.body && e.body.reconfirm_act); return act(type, body, what, more, true); } throw e; }
    if (!(first.__status === 202 && first.ticket)) return first;
    const ticket = String(first.ticket); let until = shownUntil(first), hard = hardUntil(first); // 不再寫 600 秒(單只活 120 秒);讀單時 aibd 給了 expires_at 就照它(18992 r41)
    const kept = {}; for (const k of (more && Array.isArray(more.echo) ? more.echo : [])) { if (first[k] == null) throw Object.assign(new Error('odd_answer'), { code: 'odd_answer' }); kept[k] = first[k]; }
    if (more && Array.isArray(more.echo)) more.kept = kept; // 叫的那一支要知道這張單簽的是什麼(斷線後拿來對)
    const code = String(first.code || first.pair_code || '').toUpperCase();
    cur = { what: String(first.words || what || tr('做一件要你本人確認的事')), lines: (Array.isArray(first.shown) ? first.shown.map((x) => [kt(String((x && x.k) || '')), String((x && x.v) || '')]) : []).concat(typeof more === 'function' ? more(first) : Array.isArray(more) ? more : []), code: CODE_RE.test(code) ? code : '', until, abort: false };
    draw();
    const o = cur;
    let probe = true;
    try {
      for (;;) {
        await new Promise((ok) => setTimeout(ok, 1000));
        if (o.abort) throw Object.assign(new Error('finger_cancel'), { code: 'finger_cancel' });
        if (Date.now() > (probe ? hard : until)) throw Object.assign(new Error('finger_timeout'), { code: 'finger_timeout' }); // 問不到單的狀態:到倒數為止
        draw();
        if (probe) {
          const t = await call('GET', '/api/v1/owner/tickets/' + encodeURIComponent(ticket)).catch(() => null);
          const st = t && String(t.state || '');
          { const te = expMs(t && t.expires_at); if (te > Date.now()) { until = hard = Math.min(te, Date.now() + 900000); o.until = until; } }
          if (!st) probe = false;
          else if (st === 'unavailable') throw Object.assign(new Error('owner_check_unavailable'), { code: 'owner_check_unavailable', why: t.reason });
          else if (st === 'denied' || st === 'expired') throw Object.assign(new Error('finger_' + st), { code: 'finger_' + st });
          else if (st !== 'approved') continue;
        }
        try { const r = await call('POST', '/api/v1/act', Object.assign({ type }, body, kept, { ticket })); if (r.__status !== 202) return r; }
        catch (e) { if (e && e.code !== 'owner_check_not_approved') throw Object.assign(e, { ticketed: true, until }); }
      }
    } finally { if (cur === o) shut(); }
  }
  window.r40owner = { act, said, isCarried, _shownUntil: shownUntil, _hardUntil: hardUntil, _SAY: SAY, _carried: carried, _TR: TR, tr };
})();
