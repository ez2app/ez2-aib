// r40 對話層開頭(39ac5 12-15 R40-0):r40b 原本由外框把這些值寫進 srcdoc,現在外框寫進 sessionStorage 'aib.r40.chat'(同一分頁、同源),這裡讀回來。
// r40b 的假 aibd(chat-pre40.js)不搬：對話、席位、送出都走 ws.js 打真 aibd。群組、分隔室、曲線原本讀的假資料，在 R40-0 先給空的，
// 畫面照放，沒有後端的寫「—」;接真資料由 b58db 的 r40-data(G5 / G6)補。
(function () {
  'use strict';
  let b = {};
  try { b = JSON.parse(sessionStorage.getItem('aib.r40.chat') || '{}') || {}; } catch (e) { b = {}; }
  window.__TITLE = '共同對話';
  window.__OS = b.os === 'win' ? 'win' : 'mac';
  window.__RESMODE = 'real';
  window.__ACTMODE = 'real';
  window.__GROUPDEMO = false;
  window.__SEATS = Array.isArray(b.seats) ? b.seats : [];
  if (b.theme) { try { localStorage.setItem('aib.ws.theme', String(b.theme)); } catch (e) { /* 這一頁有效 */ } }
  // 假資料的位置:先空著(R40_TODO:grp.posts / rooms.acts / res.series / grp.img)
  window.__posts = [];
  window.__post = () => null;
  window.__act = {};
  window.__IMG = {};
  // AI 分隔室:r40b 重播 acts.json;這裡不重播，改讀真的 GET /api/v1/now(b58db MAP K9):decide → 等你決定、reply → 等別席、
  // busy → 想與回覆(細分寫程式 / 跑測試 / 審核 / 查資料要新後端:R40_TODO rooms.kind)、沒有那一行 → 閒置中
  window.__ACTS = { span: 1800, from: '', to: '', ev: {} };
  // 框線曲線:r40b 重播 res.json;這裡沒有每 10 秒的序列(R40_TODO res.series),照 r40b「讀不到的不佔位」
  window.__RES = null;
  const ROOM = { decide: 'you', reply: 'wait', busy: 'think' };
  const tok = () => { try { return sessionStorage.getItem('aib.page_credential') || ''; } catch (e) { return ''; } };
  async function now() {
    try {
      const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
      const r = await fetch('/api/v1/now', { headers: tabH({ Authorization: 'Bearer ' + tok() }), cache: 'no-store', credentials: 'omit' });
      if (!r.ok) return;
      const b = await r.json(), next = {};
      for (const x of (b && b.now) || []) {
        const n = x && x.now, code = String((x && x.seat_id) || '').replace(/^seat_/, '').slice(0, 5);
        if (!n || !code || !ROOM[n.state]) continue;
        next[code] = { r: ROOM[n.state], l: String(n.item || '').slice(0, 40) };
      }
      const A = window.__act; for (const k of Object.keys(A)) delete A[k]; Object.assign(A, next); // 同一個物件:chat-group40 一開始就抓住它(b58db 12-15)
    } catch (e) { /* 讀不到就維持上一次 */ }
  }
  now();
  setInterval(now, 15000);
  window.__say = () => {
    const box = document.getElementById('app');
    if (!box) return;
    const p = document.createElement('div');
    p.className = 'r40-todo-say';
    p.setAttribute('role', 'status');
    p.textContent = '這個功能還沒接上';
    document.body.append(p);
    setTimeout(() => p.remove(), 2600);
  };
})();
