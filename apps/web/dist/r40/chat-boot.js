// r40 對話層開頭(39ac5 12-15 R40-0):r40b 原本由外框把這些值寫進 srcdoc,現在外框寫進 sessionStorage 'aib.r40.chat'(同一分頁、同源),這裡讀回來。
// r40b 的假 aibd(chat-pre40.js)不搬：對話、席位、送出都走 ws.js 打真 aibd。群組、分隔室、曲線原本讀的假資料，在 R40-0 先給空的，
// 畫面照放，沒有後端的寫「—」;接真資料由 b58db 的 r40-data(G5 / G6)補。
(function () {
  'use strict';
  let b = {};
  try { b = JSON.parse(sessionStorage.getItem('aib.r40.chat') || '{}') || {}; } catch (e) { b = {}; }
  // 閒置鎖定(39ac5 r47 E 顆):這一框的動作也先問外框有沒有過期。過了 ⇒ 外框鎖、這一下吃掉(不會先送出去才鎖)。排在這一框別的監聽前面
  let idEat = 0;
  const idHit = (e) => {
    let f = null; try { f = window.parent !== window ? window.parent.r40idle : null; } catch (x) { f = null; }
    if (typeof f === 'function' && f(e) && e.type === 'pointerdown') idEat = Date.now() + 700;
  };
  if (typeof window.addEventListener === 'function') {
    for (const k of ['pointermove', 'wheel', 'touchmove']) window.addEventListener(k, idHit, { passive: true, capture: true });
    for (const k of ['pointerdown', 'keydown']) window.addEventListener(k, idHit, true);
    window.addEventListener('click', (e) => { if (Date.now() < idEat) { e.preventDefault(); e.stopImmediatePropagation(); } }, true);
  }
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
  // 39ac5 12-16(9ad07 派;18992 2482276bf rooms):aibd 有 rooms[](capabilities.now_rooms)就照它分 8 間;沒有 = 舊 aibd,照上面三種 state。
  //   每列 {seat_id, room, kind, room_since, reviewer, err:{why}};room ∈ you / wait / idle / think / code / run / look(aibd 不給 review:
  //   reviewer 且在 look / run = 審核中,跟 chat-room40 的 room() 同一條)。err 只給字碼,這裡換成白話放在提示的細項。
  //   「這半小時都在做什麼」:第一次看到 rooms 帶 ?history=<30 分鐘前>,之後每次只帶 ?history=<上一次讀的時間>(只拿新的換間);
  //   記在 HIS[五碼] = [[毫秒, 間], …],只留 30 分鐘內加窗口開頭那一筆,每讀一次重算 __ACTS.ev(秒,從窗口開頭算)。
  const KIND = ['you', 'wait', 'idle', 'think', 'code', 'run', 'look'];
  const ERR = { turn_error: '這一輪出錯了', provider_limit: '額度用完了', exited: '已經停了' };
  const SPAN = 1800, HIS = {};
  let since = 0;
  const z = (ms) => new Date(ms).toISOString().replace(/\.\d{3}Z$/, 'Z');
  const hm = (ms) => { const d = new Date(ms); return String(d.getHours()).padStart(2, '0') + ':' + String(d.getMinutes()).padStart(2, '0'); };
  const five = (id) => String(id || '').replace(/^seat_/, '').slice(0, 5);
  // aibd 的 history 照時間排、同一秒可能有好幾筆(真 aibd 看過 idle → think → idle 同一秒):照它給的順序,不自己排、不去重。
  //   這次讀的起點(from)之後本地記的全換成這次給的;最後一筆不是現在這一間,就補一筆(room_since,沒有就用現在)
  function merge(code, hist, from, base, roomSince, nowMs) {
    let L = HIS[code] || [];
    if (Array.isArray(hist)) {
      L = L.filter((e) => e[0] < from);
      for (const h of hist) { const t = Date.parse((h && h.at) || ''); if (t > 0 && KIND.includes(h.room)) L.push([t, h.room]); }
    }
    const last = L[L.length - 1];
    if (!last || last[1] !== base) L.push([Date.parse(roomSince || '') || nowMs, base]);
    HIS[code] = L;
  }
  function rebuild(nowMs) {
    const start = nowMs - SPAN * 1000, ev = {};
    for (const code of Object.keys(HIS)) {
      const L = HIS[code];
      let i = 0; while (i + 1 < L.length && L[i + 1][0] <= start) i++;
      L.splice(0, i); // 窗口開頭之前只留最後一筆(那時在哪一間)
      const R = L.map((e) => [Math.min(SPAN, Math.max(0, Math.round((e[0] - start) / 1000))), e[1], '']); // aibd 的時鐘快一點也照放(放在最後)
      if (R.length) ev[code] = R;
    }
    const A = window.__ACTS; A.span = SPAN; A.from = hm(start); A.to = hm(nowMs); A.ev = ev;
  }
  function fromRooms(list, nowRows, nowMs, from) {
    const next = {}, item = {};
    for (const x of nowRows) { const c = five(x && x.seat_id); if (c && x.now) item[c] = String(x.now.item || '').slice(0, 40); }
    for (const x of list) {
      const code = five(x && x.seat_id), base = x && x.room;
      if (!code || !KIND.includes(base)) continue;
      const rv = !!x.reviewer, r = rv && (base === 'look' || base === 'run') ? 'review' : base;
      for (const s of window.__SEATS) if (s && s.id === code) s.rv = rv;
      const why = x.err && ERR[x.err.why];
      next[code] = { r, l: why || item[code] || '' };
      merge(code, x.history, from, base, x.room_since, nowMs);
    }
    rebuild(nowMs);
    return next;
  }
  // 這一輪還在跑(GET usage 的 turn_started_at → window.__turn,r40-chat-data 每 3 秒讀)而 /now 說閒置 ⇒ 想與回覆;那一輪結束就放回閒置。
  //   aibd 的 rooms:席清掉自己的狀態列、又 90 秒沒有輸出(想很久、跑很久的指令)就算 idle(rooms.rs decide),重整後也是(aeb5c r44 M3)。
  //   只補 idle:你決定 / 等別席 / 正在做的種類照 aibd 的;tn = 這裡補的
  window.__actTurn = (A) => {
    const T = window.__turn || {};
    for (const c of Object.keys(A)) if (A[c].tn && !T[c]) A[c] = { r: 'idle', l: A[c].l };
    for (const c of Object.keys(T)) if (!A[c] || A[c].r === 'idle') A[c] = { r: 'think', l: (A[c] && A[c].l) || '', tn: 1 };
    return A;
  };
  async function now() {
    try {
      const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
      const t = Date.now(), q = since ? '?history=' + encodeURIComponent(z(since)) : '';
      const r = await fetch('/api/v1/now' + q, { headers: tabH({ Authorization: 'Bearer ' + tok() }), cache: 'no-store', credentials: 'omit' });
      if (!r.ok) return;
      const b = await r.json(), rows = (b && b.now) || [];
      let next = {};
      if (b && Array.isArray(b.rooms)) {
        if (!since) { since = t - SPAN * 1000; return now(); } // 第一次看到 rooms:馬上帶 30 分鐘前再讀一次
        next = fromRooms(b.rooms, rows, t, since); since = t - 60000; // 下一次多往前 1 分鐘(兩邊時鐘差一點也不漏;那一段整段換成新給的,不會重複)
      } else {
        for (const x of rows) {
          const n = x && x.now, code = five(x && x.seat_id);
          if (!n || !code || !ROOM[n.state]) continue;
          next[code] = { r: ROOM[n.state], l: String(n.item || '').slice(0, 40) };
        }
      }
      const A = window.__act; for (const k of Object.keys(A)) delete A[k]; Object.assign(A, window.__actTurn(next)); // 同一個物件:chat-group40 一開始就抓住它(b58db 12-15)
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
