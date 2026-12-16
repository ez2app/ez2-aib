// r41 席位設定窗的「AI 模型」:選了別的版本先問，確定才換(39ac5 12-16;9ad07 r41 1,Andy 甲)
// shell.js 的 choose() 在開著的席(PK.u = '+…')選模型時先問這支 differs();不一樣就交給 ask(),shell 不再自己改。
//   問的窗 = r40b sys() 那種(.ov > .sys,畫在 #over,蓋掉設定窗):「把 <名稱> 從 <舊> 換成 <新>?換了會重新啟動這一位，對話會接回來」
//   確定 → act seat_model_set {seat_id, model, idem_key}(跟 ws.js 標頭「換模型」同一個 act;dgrs 席 202 要本人驗證，走 r40owner)
//   取消 / Esc → 回設定窗，選的還是原本那個(沒改 o.c)
//   成功才改這一位的模型欄;失敗寫為什麼，模型欄不動。aibd 說「換了但重開沒成功」那幾種照實寫，也算換了。
(function () {
  'use strict';
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const $o = () => document.getElementById('over');
  /* global S, panel, modelName */
  const openOf = (u) => { try { return S.open.find((o) => o.c && o.c.u === u) || null; } catch (e) { return null; } };
  const nameOf = (b, m) => { try { return String(modelName(b, m)).replace(/ · 最新$/, ''); } catch (e) { return m || '—'; } }; // 「最新」只在選單上寫
  const full = (c) => (window.R40_FULL && window.R40_FULL[c]) || '';
  // 換不成(沒有換):照 ws.js MSW_NOT;換了但沒接回來:照 ws.js mswFail 的 keep:false 那幾種
  const NOT = { seat_busy: '它正在做事,等這一輪做完再換', seat_model_shape: '模型名稱不對', seat_model_fields: '送出的內容不對,請重新整理再試', seat_model_built_in_page_only: '只有這台內建的頁面能換模型', no_mode: '這一位沒有模式,換不了', seat_not_found: '找不到這一位', seat_archived: '這一位已封存', model_unknown: '這個版本不在清單裡,重開這個窗讀新清單再選' };
  const HALF = { restart_refused: '模型換了,但重新啟動沒成功;請按「開啟本席」', stop_unconfirmed: '模型換了,但沒確認它停了;請到它那格看一下', seat_running: '模型換了,正在重新啟動' };
  const codeOf = (e) => { const c0 = String((e && (e.code || (e.body && e.body.code))) || ''), r = String((e && (e.reason || (e.body && e.body.reason))) || ''); return !c0 || ((c0 === 'forbidden' || c0 === 'not_implemented') && r) ? r : c0; };
  let ask0 = null, busy = '', note = null; // note = {code, text, bad, until}

  /** 開著的席選了一個模型:跟現在的不同才要問(同一個 = 照 shell 原本的路，什麼都不送) */
  function differs(u, v) {
    const o = openOf(u), i = String(v).indexOf(':'); if (!o || !o.c || i < 0) return false;
    const b = String(v).slice(0, i), m = String(v).slice(i + 1);
    // 同一版的另一個寫法(別名 opus = 說過的 claude-opus-5-5)不算換
    const R = window.r40data, cur = String(o.c.model || ''), mm = m || (R && R.dfltId ? R.dfltId(b) : ''); // 選「預設」= 它實際用的那一版
    return b === o.c.brand && m !== cur && !(R && R.sameVer && R.sameVer(b, mm, cur));
  }
  function ask(u, v) {
    const o = openOf(u), box = $o(), i = String(v).indexOf(':'); if (!o || !box || i < 0 || busy) return;
    const b = String(v).slice(0, i), m = String(v).slice(i + 1), was = String(o.c.model || '');
    ask0 = { u, b, m, was, code: o.code, n: o.n };
    box.innerHTML = `<div class="ov"><div class="sys" role="dialog" aria-modal="true" aria-labelledby="r40mt"><h2 id="r40mt">換 AI 模型</h2>`
      + `<p data-r40mq>把 ${esc(o.n)} 從 ${esc(nameOf(b, was))} 換成 ${esc(nameOf(b, m))}?${b === 'grok' ? '換了會重新啟動這一位。Grok 換模型會開一段新對話(Grok 不接受沿用原本的對話),原本的對話留在紀錄裡' : '換了會重新啟動這一位,對話會接回來'}</p>`
      + `<small>席位 ${esc(o.code)}</small>`
      + `<div class="acts"><button class="s" type="button" data-r40m="no">取消</button><button class="s g" type="button" data-r40m="yes">確定</button></div></div></div>`;
    box.querySelector('[data-r40m="no"]').focus();
  }
  const back = () => { ask0 = null; try { if (typeof panel === 'function') panel(); } catch (e) { /* 設定窗關了 */ } inject(); };
  async function go() {
    const a = ask0, o = a && openOf(a.u), sid = o && full(o.code);
    if (!a || !o || !window.r40owner) return back();
    if (!sid) { note = { code: a.code, text: '沒換成:找不到這一位的完整席號,請重新整理', bad: true, until: Date.now() + 60000 }; return back(); }
    busy = a.code; ask0 = null;
    const id = window.crypto && crypto.randomUUID ? crypto.randomUUID() : String(Date.now()) + Math.random().toString(16).slice(2);
    // 預設(不指定)不能拿來換:seat_model_set 一定要給一個版本;預設那一項帶它實際用的版本(r40data.dfltId),讀不到就不送
    const m = a.m || (window.r40data && r40data.dfltId ? r40data.dfltId(a.b) : '');
    const put = () => { o.c.model = m; o.mid = m; o.model = nameOf(a.b, m); };
    if (!m) { busy = ''; note = { code: a.code, text: '沒換成:讀不到預設是哪個版本,請直接選一個版本', bad: true, until: Date.now() + 60000 }; return back(); }
    note = { code: a.code, text: '換成 ' + nameOf(a.b, a.m) + ':送出中…', bad: false, until: Date.now() + 60000 }; back();
    try {
      await window.r40owner.act('seat_model_set', { seat_id: sid, model: m, idem_key: id }, '把 ' + a.n + '(' + a.code + ')從 ' + nameOf(a.b, a.was) + ' 換成 ' + nameOf(a.b, a.m), [['之後', a.b === 'grok' ? '重新啟動這一位,Grok 開一段新對話,原本的對話留在紀錄裡' : '重新啟動這一位,對話會接回來']]);
      put(); note = { code: a.code, text: '已換成 ' + nameOf(a.b, a.m) + ',重新啟動中', bad: false, until: Date.now() + 20000 };
    } catch (e) {
      const c = codeOf(e);
      if (HALF[c]) { put(); note = { code: a.code, text: HALF[c], bad: c !== 'seat_running', until: Date.now() + 60000 }; }
      else note = { code: a.code, text: '沒換成:' + ((window.r40owner && window.r40owner.said(e)) || NOT[c] || (/^(finger|owner_check)_/.test(c) ? '沒有通過本人驗證' : '') || c || '沒有回應'), bad: true, until: Date.now() + 60000 };
    }
    busy = '';
    try { if (S.sp === a.code && document.querySelector('#over .box.sp')) back(); } catch (e) { /* 設定窗關了 */ }
  }
  // 設定窗畫好後，在模型那欄下面寫一句(送出中 / 重新啟動中 / 沒換成)
  function inject() {
    const box = $o(), sp = box && box.querySelector('.box.sp:not(.pm) .fds'); if (!sp) return;
    let c = ''; try { c = S.sp; } catch (e) { return; }
    const p = sp.parentNode.querySelector('[data-r40mnote]');
    const want = note && note.code === c && Date.now() < note.until ? note : null;
    if (!want) { if (p) p.remove(); return; }
    const h = `<p class="${want.bad ? 'bad' : 'dim'} sm" data-r40mnote role="status">${esc(want.text)}</p>`;
    if (p && p.outerHTML === h) return;
    if (p) p.remove();
    sp.insertAdjacentHTML('afterend', h);
  }
  document.addEventListener('click', (e) => {
    const t = e.target.closest && e.target.closest('[data-r40m]'); if (!t) return;
    e.preventDefault(); e.stopImmediatePropagation();
    if (t.dataset.r40m === 'yes') go(); else back();
  }, true);
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && document.querySelector('#over [data-r40m="no"]')) { e.preventDefault(); e.stopImmediatePropagation(); back(); } }, true);
  let mo = null;
  const watch = () => { const box = $o(); if (mo) return; if (!box) return void setTimeout(watch, 300); mo = new MutationObserver(inject); mo.observe(box, { childList: true, subtree: true }); inject(); };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', watch); else watch();
  window.r40model = { differs, ask, go, inject, _st: () => ({ ask: ask0, busy, note }) };
})();
