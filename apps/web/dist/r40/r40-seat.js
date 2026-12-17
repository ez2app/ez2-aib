// r40 雙擊頭像的設定面板:「開啟本席」「關閉本席」(b58db 12-15;Andy 實測 r40r 加的,9ad07 轉)
// 面板是 shell.js 的 panel() 畫的,按鈕照抄對話框裡這一席標頭(ws.js)的鈕;shell.js 不改,這支在面板畫好後換掉其中兩顆:
//   ws.js 的「■ 停止 / 再按一次停止」(data-stop,session_stop)與「再啟動」(data-restart,seat_restart)
//   → 兩顆都在:開啟本席(席沒在跑才亮)、關閉本席(在跑才亮),另一顆是灰的
// 按下先出 r40b sys() 那種確認窗(.ov > .sys),按確定才送 act;要本人驗證(202 + ticket)就接 r40owner 的驗證窗
// 送完回到面板,寫一句結果;等 ws.js 下一輪讀到新狀態,兩顆會自己換亮哪一顆。停不乾淨的「再停一次」照原樣留著。
(function () {
  'use strict';
  const $o = () => document.getElementById('over');
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const btns = () => { try { return typeof spBtns === 'function' ? spBtns() : []; } catch (e) { return []; } }; // eslint-disable-line no-undef
  const isStop = (b) => b.matches('[data-stop]') && !b.closest('.srcol');
  const isGo = (b) => b.matches('[data-restart]');
  const isMsw = (b) => b.matches('[data-msw]'); // ws.js 標頭的「換模型」
  const isDev = (b) => b.matches('[data-sendback],[data-rcpask],[data-trust]'); // 交回本機原倉(新分支)、跑收據:開發用;升成受信任(r43 L2,aeb5c VERIFY-r42-86911aa61f:外面多了第 5 顆)也收進「更多」
  // 這一席現在的樣子:讀對話框標頭的鈕(面板也是讀這些)
  function seatState() {
    const B = btns(), st = B.find(isStop), go = B.find(isGo);
    return { run: !!st, session: st ? st.dataset.stop : '', seat: go ? go.dataset.restart : '', canGo: !!go && !go.disabled, canStop: !!st && !st.disabled };
  }
  const code = () => { try { return S.sp || ''; } catch (e) { return ''; } }; // eslint-disable-line no-undef
  const nameOf = () => { const h = document.querySelector('#over .box.sp #spt'); return h ? h.textContent.trim() : ''; };
  let note = null; // {code, text, bad, until}
  let busy = false;

  function inject() {
    const box = $o(), spa = box && box.querySelector('.box.sp .spa');
    if (!spa || spa.querySelector('[data-r40pw]')) return;
    const B = btns(), s = seatState();
    // Andy 12-17「按鈕太複雜了，把不必要的收掉」:換模型拿掉(上面「AI 模型」那格就能換);開發用的兩顆(交回本機原倉、跑收據)收進「更多」;
    //   開啟 / 關閉只出現在用得到的那一顆(不再一顆亮一顆灰)
    const more = [];
    for (const b of spa.querySelectorAll('[data-spa]')) { const x = B[+b.dataset.spa]; if (!x) continue; if (isStop(x) || isGo(x) || isMsw(x)) b.remove(); else if (isDev(x)) { more.push(b); b.remove(); } }
    spa.insertAdjacentHTML('beforeend', s.run
      ? `<button class="s red" type="button" data-r40pw="close" ${!s.canStop || busy ? 'disabled' : ''}>關閉本席</button>`
      : `<button class="s" type="button" data-r40pw="open" ${!s.canGo || busy ? 'disabled' : ''}>開啟本席</button>`);
    if (more.length) { spa.insertAdjacentHTML('beforeend', '<details class="spmore" data-r40more><summary class="s">更多</summary><div class="spa"></div></details>'); const m = spa.querySelector('[data-r40more] .spa'); for (const b of more) m.append(b); }
    if (note && note.code === code() && Date.now() < note.until) spa.insertAdjacentHTML('afterend', `<p class="${note.bad ? 'bad' : 'dim'} sm" data-r40pwnote role="status">${esc(note.text)}</p>`);
  }
  const back = () => { try { if (typeof panel === 'function') panel(); } catch (e) {} inject(); }; // eslint-disable-line no-undef

  function ask(kind) {
    const s = seatState(), n = nameOf(), box = $o();
    if (!box || (kind === 'open' ? !s.canGo : !s.canStop)) return;
    const open = kind === 'open';
    box.innerHTML = `<div class="ov"><div class="sys" role="dialog" aria-modal="true" aria-labelledby="r40pwt"><h2 id="r40pwt">${open ? '開啟' : '關閉'} ${esc(n)}</h2>`
      + `<p>${open ? '要開啟這位 AI 嗎?' : '關閉後這位 AI 手上的工作會停下,沒寫交接的進度可能遺失。確定關閉?'}</p>`
      + `<div class="acts"><button class="s" type="button" data-r40pw="no">取消</button><button class="s ${open ? 'g' : 'red'}" type="button" data-r40pw="yes" data-k="${kind}">${open ? '開啟' : '關閉'}</button></div></div></div>`;
    box.querySelector('[data-r40pw="no"]').focus();
    ask.s = s; ask.n = n; ask.c = code();
  }

  async function run(kind) {
    const s = ask.s, n = ask.n, c = ask.c;
    if (!s || !window.r40owner) return back();
    busy = true; back();
    // aeb5c N4:按了「關閉」左欄那一位馬上寫「停止中…」(AIB 停一席要等它收尾,最多好幾秒),不要讓人以為按了沒用
    const mark = (how) => { if (kind !== 'close') return; try { if (typeof window.R40_STOP === 'function') window.R40_STOP(c, how); } catch (e) { /* 左欄下次讀到 */ } };
    mark('ing');
    let rec = null;
    const id = () => (window.crypto && crypto.randomUUID ? crypto.randomUUID() : String(Date.now()) + Math.random().toString(16).slice(2));
    try {
      if (kind === 'open') await window.r40owner.act('seat_restart', { seat_id: s.seat, idem_key: id() }, '開啟 ' + n);
      else rec = await window.r40owner.act('session_stop', { session_id: s.session }, '關閉 ' + n);
      // AIB 回的是停好的那一段:結束了(ended_at)左欄照 holds_slot 寫「已停止」或「還沒停乾淨」(r40-data stopKind),停著的 AI 那張卡讀一次(只在按了之後讀,R2 / R13)
      if (kind === 'close' && rec && rec.ended_at) { mark(rec); try { if (window.r40stop) window.r40stop.load(); } catch (e) { /* 下次讀到 */ } }
      note = { code: c, text: kind === 'open' ? '已送出開啟,等它跑起來…' : '已送出關閉,等它停下…', bad: false, until: Date.now() + 20000 };
    } catch (e) {
      const why = window.r40owner.said(e) || (e && e.body && e.body.message) || (e && e.code) || '沒有回應';
      note = { code: c, text: (kind === 'open' ? '沒開成:' : '沒關成:') + why, bad: true, until: Date.now() + 60000 };
      mark('');
    }
    busy = false;
    if (code() === c) back();
    // ws.js 下一輪讀到新狀態才換亮哪一顆:面板開著就每秒重畫,最多 20 秒
    const was = s.run;
    for (let i = 0; i < 20 && !note.bad; i++) {
      await new Promise((ok) => setTimeout(ok, 1000));
      if (code() !== c || !document.querySelector('#over .box.sp')) break;
      if (seatState().run !== was) { note = { code: c, text: kind === 'open' ? '已開啟' : '已關閉', bad: false, until: Date.now() + 8000 }; back(); break; }
    }
  }

  document.addEventListener('click', (e) => {
    const t = e.target.closest && e.target.closest('[data-r40pw]');
    if (!t) return;
    e.preventDefault(); e.stopImmediatePropagation();
    const k = t.dataset.r40pw;
    if (k === 'open' || k === 'close') ask(k);
    else if (k === 'no') back();
    else if (k === 'yes') run(t.dataset.k);
  }, true);
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && document.querySelector('#over [data-r40pw="no"]')) { e.preventDefault(); e.stopImmediatePropagation(); back(); } }, true);

  let mo = null;
  const watch = () => { const box = $o(); if (mo) return; if (!box) return void setTimeout(watch, 300); mo = new MutationObserver(inject); mo.observe(box, { childList: true, subtree: true }); inject(); };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', watch); else watch();
  window.r40seat = { state: seatState, inject };
})();
