// r47 AI 互傳「全不設限」在外框的三樣(b58db 12-19;做法 DESIGN-r47-talk-perm-page-b58db-1219-r3 一,兩審過;接口 API-talk-open-perm-raise-18992-1219-r2):
//   1 頂列標記(AIB 標誌右邊):開著時一直看得到,按「回到標準」就回去(不用指紋)
//   2 開(要本人確認)、斷線後重讀:設定頁(r40-set.js)、頂列、卡片共用這裡的同一條
//   3 五種提醒卡(talk.open_ended / open_ends / busy / brimming / same_words):字照 aibd 給的,只有鈕是頁面的
// 資料:開頁讀一次 talk_limit_status;對話框(ws.js)說 {r40tl: 1}(事件 talk.limit.set 來了、事件流斷線接回來)、提醒卡有變、過了到期時刻,各再讀一次。不輪詢
// 沒有全不設限的 aibd:讀回來沒有 unlimited ⇒ 標記是空的、卡也不會來,畫面跟以前一樣
(function () {
  'use strict';
  const ST = 'talk_limit_status', SET = 'talk_limit_set';
  const KINDS = ['talk.open_ended', 'talk.open_ends', 'talk.busy', 'talk.brimming', 'talk.same_words']; // 先後 = 這個順序,最急的在前
  const plain = (t, n) => String(t == null ? '' : t).replace(/[\u0000-\u001F\u007F\u061C\u200B-\u200F\u202A-\u202E\u2066-\u2069\uFEFF]/g, '').slice(0, n || 300);
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const p2 = (n) => String(n).padStart(2, '0');
  /** unix 秒 → 這台電腦的時區;今天的只寫幾點(寫到幾點,不寫剩幾分 ⇒ 不用一直重畫) */
  function when(sec, now = Date.now()) {
    const d = new Date(sec * 1000), t = new Date(now), hm = p2(d.getHours()) + ':' + p2(d.getMinutes());
    return d.toDateString() === t.toDateString() ? hm : d.getMonth() + 1 + ' 月 ' + d.getDate() + ' 日 ' + hm;
  }
  const ago = (sec, now) => { const m = Math.floor((now / 1000 - sec) / 60); return !Number.isFinite(sec) || sec <= 0 || m < 0 ? '' : m < 60 ? '已開 ' + m + ' 分鐘' : m < 2880 ? '已開 ' + Math.floor(m / 60) + ' 小時' : '已開 ' + Math.floor(m / 1440) + ' 天'; };
  const isOn = (r, now) => !!r && r.level === 'unlimited' && Number.isFinite(r.until) && r.until * 1000 > now;
  // 標記:寬的整條;窄一點只留「全不設限」和鈕;很窄收成一顆,點了到設定頁(三種寬度由 r40-extra.css 換,字都在)
  const markHtml = (r, busy, now) => (!isOn(r, now) ? '<span id="r40tlk" hidden></span>'
    : `<span id="r40tlk" class="tlk" role="status"><b><i>AI 互傳:</i><span>全不設限</span></b><small>${esc(ago(r.since, now))}</small><button type="button" class="tlkb" data-r40tlk="std"${busy ? ' disabled' : ''}>回到標準</button><button type="button" class="tlkn" data-r40tlk="set">全不設限</button></span>`);
  const pick = (L) => (Array.isArray(L) ? L : []).filter((c) => c && KINDS.includes(c.kind) && typeof c.card_id === 'string' && c.card_id && Array.isArray(c.actions))
    .map((c) => ({ id: c.card_id, kind: c.kind, item: plain(c.item), why: plain(c.why), acts: c.actions.map(String), seat: typeof c.seat_id === 'string' ? c.seat_id : '', src: typeof c.src === 'string' ? c.src : '' }))
    .sort((a, b) => KINDS.indexOf(a.kind) - KINDS.indexOf(b.kind));
  // 一張卡有哪些鈕;actions 沒列的不畫。「看這兩席」要兩席都知道;共同對話只有對話編號
  function buttons(c, other) {
    const L = [];
    if (c.acts.includes('talk_unlimited')) L.push(['open', '再開 7 天']);
    if (c.acts.includes('talk_standard')) L.push(['std', '回到標準']);
    if (c.acts.includes('go_on')) L.push(['go', '讓它繼續']);
    if (c.kind === 'talk.same_words' && c.src) L.push(['see', c.seat ? (other ? '再看另一席' : '看這兩席') : '看這個對話']);
    if (c.acts.includes('later')) L.push(['later', '晚點再說']);
    return L;
  }
  // st = {busy: card_id, say: {card_id: 句}, at: 現在展開第幾張, see: {card_id: 看過第一席}, held}
  function html(L, st, fold) {
    if (!L.length) return '';
    if (fold) return `<button type="button" class="hltp tlkp" data-r40tlk="unfold" aria-expanded="false">AI 互傳有 ${L.length} 件要看</button>`;
    const c = L[st.at % L.length], say = st.say[c.id];
    return `<div class="hltc tlkc" role="status"><div class="hltl"><div class="hltr"><div class="hltt"><b>${esc(c.item)}</b>${c.why ? `<span>${esc(c.why)}</span>` : ''}${say ? `<span class="bad" role="alert">${esc(say)}</span>` : ''}</div></div>`
      + `<div class="tlka">${buttons(c, st.see[c.id]).map(([k, t], i) => `<button type="button" class="${i || k === 'later' ? 'tlks' : 'tlkg'}" data-r40tlk="${k}" data-id="${esc(c.id)}"${st.busy || (k === 'open' && st.held) ? ' disabled' : ''}>${t}</button>`).join('')}${L.length > 1 ? `<button type="button" class="hltf" data-r40tlk="next">還有 ${L.length - 1} 件</button>` : ''}</div></div>`
      + '<button type="button" class="hltf" data-r40tlk="fold" aria-expanded="true">先收起</button></div>';
  }
  const WHY = { page_only: '只能在這台 AIB 自己的頁面改。', talk_limit_period: '確認太久了,請再選一次。', talk_limit_store: 'AIB 存不進去,沒有開。', owner_window_none: '要先打開本人確認,才能選全不設限。', odd_answer: 'AIB 的回答不對,沒有開。' };
  // 帶單那一次沒收到明確回答(沒有狀態碼、5xx 沒有代碼、500 internal):aibd 可能已經做了
  const lost = (e) => !!(e && e.ticketed) && (!e.status || (e.status >= 500 && (!e.code || e.code === 'internal' || /^HTTP 5/.test(e.code))));
  const api = { when, ago, isOn, markHtml, pick, buttons, html, lost };
  if (typeof module === 'object' && module.exports) { module.exports = api; return; }

  const A = { act: null, ver: null };
  const has = (t) => { const v = A.ver && A.ver(), c = v && v.capabilities; return !!(c && Array.isArray(c.acts) && c.acts.includes(t)); };
  let raw = null, L = [], gotCards = false, busy = false, note = null, hold = null, reading = null, again = false, box = null, peek = false, stale = 0;
  const st = { busy: '', say: {}, at: 0, see: {}, held: false }, folded = new Set(), gone = new Set(); // 收起、收掉都照卡號:字和數字變了不換號,下一次再發生才是新號
  const tell = (m) => { note = m; if (m && !document.getElementById('r40tl') && typeof notify === 'function') notify('AI 互傳', m.text, 'r40talk', !!m.bad); setRepaint(); }; // eslint-disable-line no-undef
  const word = (t) => (window.r40i18n && window.r40i18n.t ? window.r40i18n.t(t) : t); // 確認窗不會自動換語言,要自己換
  const setRepaint = () => { if (window.r40set && window.r40set.repaint) window.r40set.repaint(); };
  function mark() {
    const now = Date.now();
    // 過了到期時刻沒有人換檔,事件不會來 ⇒ 畫的時候比一次,過了就不畫、重讀一次(同一個到期時刻只讀一次)
    if (raw && raw.level === 'unlimited' && raw.until * 1000 <= now && stale !== raw.until) { stale = raw.until; setTimeout(load, 0); }
    return markHtml(raw, busy, now);
  }
  function draw() {
    const m = document.getElementById('r40tlk'), h = mark(), head = document.querySelector('.head .hl');
    if (m ? m.__h !== h : head) { // 有變才重畫;重畫完頂列要重新量一次放不放得下
      if (m) m.outerHTML = h; else head.insertAdjacentHTML('beforeend', h);
      const n = document.getElementById('r40tlk'); if (n) n.__h = h;
      if (typeof topFit === 'function') topFit(); // eslint-disable-line no-undef
    }
    drawCards();
  }
  // 頂列標記退到第幾級(0 整條 … 4 掛到頂列下面),shell 的 topFit 叫。字是後來才換語言的 ⇒ 標記和分頁的寬度變了就再量一次
  let wo = null, seen = null;
  function fit(el, k) {
    if (k) el.dataset.s = String(k); else delete el.dataset.s;
    if (k || seen === el || typeof ResizeObserver !== 'function') return;
    seen = el; if (wo) wo.disconnect(); wo = new ResizeObserver(() => { if (typeof topFit === 'function') topFit(); }); // eslint-disable-line no-undef
    wo.observe(el); const t = document.querySelector('.head .tabs'); if (t) wo.observe(t);
  }
  function got(r) { raw = r && typeof r === 'object' ? r : null; if (hold && isOn(raw, Date.now()) && raw.until >= hold.want) settled(); draw(); }
  // 讀一次最多等 10 秒,不回的當讀不到(afb95 P1 L3:不然鈕一直鎖著)
  const ask = () => new Promise((ok, no) => { const t = setTimeout(() => no(new Error('slow')), 10000); A.act({ type: ST }).then(ok, no).finally(() => clearTimeout(t)); });
  // 回有沒有讀到。正在讀的時候又有人要讀 ⇒ 那一次可能是換檔前讀的,讀完再讀一次(L2)
  function load() {
    if (!A.act || !has(ST)) return Promise.resolve(false);
    if (reading) { again = true; return reading; }
    reading = (async () => {
      let good;
      do { again = false; try { const r = await ask(); got(r); if (window.r40set && window.r40set.tlGot) window.r40set.tlGot(r); good = true; } catch (e) { good = false; /* 標記照上一次的;設定頁自己會說 */ } } while (again);
      return good;
    })().finally(() => { reading = null; });
    return reading;
  }
  const opened = () => ({ bad: false, text: '全不設限開好了,到 ' + when(raw.until) + '。' });
  function drop() { if (!hold) return; clearTimeout(hold.t); hold = null; st.held = false; }
  function settled() { drop(); tell(opened()); }
  // 斷線:aibd 可能還在做 ⇒ 讀到舊狀態只說「目前還沒有成」,鈕先不還原;等事件來(load → got)或這張確認單到期再讀一次,那時才算數(afb95 r3 L1)
  // want = 這張單簽的到期時刻:已經開著再延長的,讀到的時刻不早於它才算成功(afb95 P1 M1;不比「按之前開到幾點」,開頁那次可能沒讀到)
  async function wait(until, want) {
    const end = Number.isFinite(until) && until > Date.now() ? Math.min(until, Date.now() + 900000) : Date.now() + 120000;
    hold = { want, t: setTimeout(async () => {
      const good = await load(); if (!hold) return; drop();
      tell({ bad: true, text: !good ? '讀不到 AIB,不確定有沒有開成。' : isOn(raw, Date.now()) ? '沒有延長,還是到 ' + when(raw.until) + '。' : '沒有開成。要的話再按一次。' }); draw();
    }, end - Date.now() + 1000) };
    st.held = true; tell({ bad: true, text: '不確定有沒有開成,正在重讀…' });
    const good = await load();
    if (hold) tell({ bad: true, text: !good ? '讀不到 AIB,還不確定有沒有開成。先不要再按,等一下會再讀一次。' : isOn(raw, Date.now()) ? '目前還沒有延長。先不要再按,等一下會再讀一次。' : '目前還沒有開成。先不要再按,等一下會再讀一次。' });
  }
  async function open() {
    if (busy || hold || !has(SET) || !window.r40owner) return;
    const ask2 = { echo: ['at', 'until'] }, want = () => (ask2.kept && ask2.kept.until) || 0;
    busy = true; note = null; draw(); setRepaint();
    try {
      const r = await window.r40owner.act(SET, { level: 'unlimited' }, word('AI 互傳改成「全不設限」'), ask2);
      if (!isOn(r, Date.now()) || r.until < want()) throw Object.assign(new Error('odd'), { ticketed: true }); // 說成了、內容卻不是:當不確定,重讀
      got(r); if (window.r40set && window.r40set.tlGot) window.r40set.tlGot(r); tell(opened());
    } catch (e) {
      if (lost(e)) await wait(e.until, want());
      else { tell({ bad: true, text: window.r40owner.said(e) || WHY[e && e.code] || '沒有開:' + (plain(e && e.code, 60) || '連不上') }); await load(); }
    }
    busy = false; draw(); setRepaint();
  }
  async function std() {
    if (busy || !has(SET)) return;
    busy = true; note = null; draw();
    try { const r = await A.act({ type: SET, level: 'standard' }); drop(); got(r); if (window.r40set && window.r40set.tlGot) window.r40set.tlGot(r); tell({ bad: false, text: '已回到標準。' }); }
    catch (e) {
      const c = e && e.code; if (c === 'talk_limit_closed_not_kept') drop(); // 這次已經關了,不用再等
      tell(c === 'talk_limit_closed_not_kept' ? { bad: false, text: '這次關了,但存不進去,重開 AIB 可能又會打開。' } : { bad: true, text: c === 'talk_limit_store' ? 'AIB 存不進去,沒有改。' : WHY[c] || '沒改成:' + (plain(c, 60) || '連不上') });
      await load();
    }
    busy = false; draw(); setRepaint();
  }

  /* ---------- 卡 ---------- */
  // 擺法照 r40-halt.js:對話開著 ⇒ 在金框裡、標題下面;沒開著 ⇒ 底下中間一顆小標記。整艙停發那一條永遠在上面,它展開時這裡只留小標記(一次最多展開一張)
  let ro = null;
  function place(up) {
    const ch = document.getElementById('chat'); if (!ch) return false;
    if (!ro && typeof ResizeObserver === 'function') { ro = new ResizeObserver(drawCards); ro.observe(ch); if (up) ro.observe(up); }
    const r = ch.getBoundingClientRect(), on = !ch.hidden && r.width > 0 && r.height > 0, u = up && !up.hidden ? up.getBoundingClientRect().height + 8 : 0;
    box.style.left = on ? Math.round(r.left + r.width / 2) + 'px' : ''; box.style.top = on ? Math.round(r.top + 52 + u) + 'px' : ''; box.style.bottom = on ? 'auto' : u ? Math.round(16 + u) + 'px' : ''; box.style.width = on ? Math.round(Math.min(640, r.width - 60)) + 'px' : ''; return on;
  }
  function drawCards() {
    const now = L.filter((c) => !gone.has(c.id));
    if (!box) { if (!now.length) return; box = document.createElement('div'); box.id = 'tlkb'; document.body.append(box); }
    const up = document.getElementById('hlt'), talk = place(up); if (talk) peek = false;
    const fold = now.every((c) => folded.has(c.id)) || !!(up && !up.hidden && up.querySelector('.hltc:not(.ok)')) || (!talk && !peek);
    if (!now.length) st.at = 0;
    const h = html(now, st, fold);
    if (box.__h !== h) { box.__h = h; box.innerHTML = h; }
    box.hidden = !h;
  }
  function take(list) {
    const was = new Set(L.map((c) => c.id)), next = pick(list); for (const k of Object.keys(st.say)) if (!next.some((c) => c.id === k)) delete st.say[k];
    const fresh = next.some((c) => !was.has(c.id)) || was.size !== next.length; L = next; if (next.some((c) => !was.has(c.id))) st.at = 0; if (fresh && gotCards) load(); gotCards = true; drawCards();
  }
  const frame = () => (typeof CW === 'object' && CW && CW.f ? CW.f.contentWindow : null); // eslint-disable-line no-undef
  async function press(k, id) {
    if (k === 'set') { if (window.r40acct && window.r40acct.openSet) window.r40acct.openSet('r40tl'); return; }
    if (k === 'fold') { for (const c of L) folded.add(c.id); peek = false; return drawCards(); }
    if (k === 'unfold') { for (const c of L) folded.delete(c.id); peek = true; return drawCards(); }
    if (k === 'next') { st.at++; return drawCards(); }
    if (k === 'open') return open();
    if (k === 'std') return std();
    const c = L.find((x) => x.id === id); if (!c || st.busy) return;
    if (k === 'see') {
      const w = frame(); if (!w) return;
      w.postMessage({ r40see: c.seat ? { seat: st.see[id] ? c.src : c.seat } : { thread: c.src } }, location.origin);
      if (c.seat) { st.see[id] = !st.see[id]; drawCards(); } return;
    }
    if (k !== 'go' && k !== 'later') return;
    st.busy = id; delete st.say[id]; drawCards();
    try { await A.act(k === 'go' ? { type: 'talk_go_on', card_id: id } : { type: 'slot_dismiss', card_id: id }); gone.add(id); }
    catch (e) { if (e && e.status === 404) { gone.add(id); if (k === 'go') tell({ bad: false, text: '已經不用了。' }); } else st.say[id] = WHY[e && e.code] || '沒做成,再按一次(' + (plain(e && e.code, 60) || '連不上') + ')'; }
    st.busy = ''; drawCards();
  }
  document.addEventListener('click', (e) => {
    const b = e.target && e.target.closest ? e.target.closest('[data-r40tlk]') : null; if (!b) return;
    e.preventDefault(); press(b.getAttribute('data-r40tlk'), b.getAttribute('data-id'));
  });
  window.addEventListener('message', (e) => {
    if (e.origin !== location.origin) return;
    const w = frame(); if (!w || e.source !== w || !e.data || typeof e.data !== 'object') return;
    if (Array.isArray(e.data.r40talk)) take(e.data.r40talk);
    if (e.data.r40tl === 1) load();
  });
  window.r40talk = { mark, got, load, open, std, when, fit, asking: () => busy, held: () => !!hold || busy, note: () => note, take, drop,
    init(o) {
      A.act = o.act; A.ver = o.ver; load();
      if (has(SET)) Promise.resolve(o.get('/api/v1/slots')).then((r) => { if (!gotCards) take(r && r.slots); }, () => {}); // 對話框可能比這支先讀完:自己讀第一次
    } };
  if (typeof window.__r40talkHook === 'function') window.__r40talkHook();
})();
