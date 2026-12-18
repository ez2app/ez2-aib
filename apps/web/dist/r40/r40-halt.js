// r46 整艙停發(b58db 12-19;9ad07 派，Andy 12-18 夜「全 AI 停發時新畫面沒有地方按繼續」):一艙的 AI 一小時互傳太多，aibd 停掉它們之間的信，等真人按「繼續傳信」(不單寫「繼續」:那兩個字也是人常存的句子，翻譯表收了會把人自己的字也翻掉)。
//   舊畫面的事件框有這張卡，新畫面沒有 ⇒ 外框上方正中一條，不按不會自己走(aibd 恢復了才收)。
// 資料:aibd GET slots 的卡 {card_id: 'talk:stopped:<艙>', kind: 'talk.stopped', item, why, since, actions: ['resume']};字照 aibd 給的，只把「按繼續」寫成鈕上的字「按『繼續傳信』」(9ad07)
//   對話框(ws.js slotsTake)每次讀到 slots、這幾張有變就交過來 {r40halt: [...]};這支載好時自己讀一次(對話框可能比這支先讀完)。不輪詢
// 按「繼續」送 talk_resume {card_id}(跟舊畫面同一個 act;不用指紋)。沒成功就把原因寫在卡上，鈕還在
(function () {
  'use strict';
  const PRE = 'talk:stopped:';
  // 零寬字與雙向控制字拿掉(照 r40-relay.js plain);最多 300 字
  const plain = (t) => String(t == null ? '' : t).replace(/[\u0000-\u001F\u007F\u061C\u200B-\u200F\u202A-\u202E\u2066-\u2069\uFEFF]/g, '').slice(0, 300);
  const pick = (L) => (Array.isArray(L) ? L : []).filter((c) => c && typeof c.card_id === 'string' && c.card_id.startsWith(PRE) && Array.isArray(c.actions) && c.actions.includes('resume'))
    .map((c) => ({ id: c.card_id, cabin: plain(c.card_id.slice(PRE.length)).slice(0, 40), item: plain(c.item) || '席與席的信已全艙停發', why: plain(c.why).replace('就按繼續', '就按「繼續傳信」'), since: String(c.since || c.at || '') }));
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  // 照 ws.js data-resume 那一段的分類
  function failWord(e) {
    const c = String((e && e.code) || ''), s = e && e.status;
    if (s === 404) return '已經恢復了(別的分頁先按，或 AIB 重開過)';
    if (c === 'slot_built_in_page_only') return '只有 AIB 自己的畫面能按「繼續傳信」';
    if (c === 'carried_pair_read_and_safe_only') return '這個配對是更新前延用的，只能看;重新配對後再按';
    if (s === 400 && c === 'unknown_act_type') return '這版 AIB 還不能從這裡恢復，等新版';
    return s ? '沒恢復成，再按一次「繼續傳信」(' + plain(c || s).slice(0, 60) + ')' : '沒送到 AIB，再按一次「繼續傳信」';
  }
  // st = {busy: card_id, say: {card_id: 句}, done: 句, fold: 先收起}
  function html(L, st) {
    if (!L.length) return st.done ? `<div class="hltc ok" role="status"><b>${esc(st.done)}</b></div>` : '';
    // 「先收起」只縮成一顆小標記，不送任何動作;再點就展開。不存:重開頁面、或又停一次，照樣整條出現(afb95 line3 L1)
    if (st.fold) return `<button type="button" class="hltp" data-hltfold="0" aria-expanded="false">${esc('AI 互傳暫停中')}</button>`;
    return `<div class="hltc" role="alert"><div class="hltl">${L.map((c) => `<div class="hltr"><div class="hltt"><b>${esc(c.item)}</b>${L.length > 1 && c.cabin ? `<small class="num">${esc(c.cabin)}</small>` : ''}${c.why ? `<span>${esc(c.why)}</span>` : ''}${st.say[c.id] ? `<span class="bad">${esc(st.say[c.id])}</span>` : ''}</div><button type="button" data-hltgo="${esc(c.id)}"${st.busy ? ' disabled' : ''}>${st.busy === c.id ? '恢復中…' : '繼續傳信'}</button></div>`).join('')}</div><button type="button" class="hltf" data-hltfold="1" aria-expanded="true">${esc('先收起')}</button></div>`;
  }
  const api = { pick, failWord, html };
  if (typeof module === 'object' && module.exports) { module.exports = api; return; }

  const tok = () => { try { return sessionStorage.getItem('aib.page_credential') || ''; } catch (e) { return ''; } };
  const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
  async function call(path, body) {
    const h = tabH({ Authorization: 'Bearer ' + tok() }); if (body) h['Content-Type'] = 'application/json';
    const r = await fetch(path, { method: body ? 'POST' : 'GET', headers: h, body: body ? JSON.stringify(body) : undefined, cache: 'no-store', credentials: 'omit' });
    const j = await r.json().catch(() => ({}));
    if (!r.ok) throw Object.assign(new Error('HTTP ' + r.status), { code: j.reason || j.code || '', status: r.status });
    return j;
  }
  let L = [], got = false, box = null, doneTo = 0;
  const st = { busy: '', say: {}, done: '' }, gone = new Set(), fold = new Set(); // fold:按了「先收起」的那幾張(同 gone 的鍵)
  // gone:按過、已恢復的那一張(card_id + since),對話框再送舊清單不閃回來;又停一次 since 不同，照畫
  const key = (c) => c.id + '|' + c.since;
  function draw() {
    if (!box) { box = document.createElement('div'); box.id = 'hlt'; document.body.append(box); }
    const now = L.filter((c) => !gone.has(key(c))), talk = place(); if (talk) peek = false;
    st.fold = now.length > 0 && (now.every((c) => fold.has(key(c))) || (!talk && !peek)); // 別的分頁(AI、設定…)只在底下中間放小標記，不蓋那一頁的鈕;點了才整條
    const h = html(now, st);
    if (box.__h !== h) { box.__h = h; box.innerHTML = h; }
    box.hidden = !h; // 上鎖時由鎖屏蓋住(.lockov 的層比 #hlt 高)，解鎖就看得到
  }
  // 擺在對話的金框裡、標題和上方把手下面，不蓋鈕;左欄拉寬拉窄跟著走(#chat 大小一變就重擺)。對話沒開著 ⇒ 用 r40-extra.css 的位置
  let ro = null, peek = false; // peek:在別的分頁點開了小標記
  function place() {
    const ch = document.getElementById('chat'); if (!ch) return false;
    if (!ro && typeof ResizeObserver === 'function') { ro = new ResizeObserver(draw); ro.observe(ch); }
    const r = ch.getBoundingClientRect(), on = !ch.hidden && r.width > 0 && r.height > 0;
    box.style.left = on ? Math.round(r.left + r.width / 2) + 'px' : ''; box.style.top = on ? Math.round(r.top + 52) + 'px' : ''; box.style.bottom = on ? 'auto' : ''; box.style.width = on ? Math.round(Math.min(640, r.width - 60)) + 'px' : ''; return on;
  }
  function take(list) { L = pick(list); for (const k of Object.keys(st.say)) if (!L.some((c) => c.id === k)) delete st.say[k]; draw(); }
  async function go(id) {
    if (st.busy) return; const c = L.find((x) => x.id === id); if (!c) return;
    st.busy = id; delete st.say[id]; draw();
    let ok = '';
    try { await call('/api/v1/act', { type: 'talk_resume', card_id: id }); ok = '席與席的信恢復了;這一艙的一小時重新算'; }
    catch (e) { if (e && e.status === 404) ok = failWord(e); else st.say[id] = failWord(e); }
    st.busy = '';
    if (ok) { gone.add(key(c)); st.done = ok; clearTimeout(doneTo); doneTo = setTimeout(() => { st.done = ''; draw(); }, 6000); }
    draw();
  }
  document.addEventListener('click', (e) => {
    const t = e.target && e.target.closest ? e.target : null; if (!t) return;
    const f = t.closest('#hlt [data-hltfold]');
    if (f) { e.preventDefault(); const shut = f.getAttribute('data-hltfold') === '1'; for (const c of L) { if (shut) fold.add(key(c)); else fold.delete(key(c)); } peek = !shut; draw(); const n = box.querySelector('[data-hltfold]'); if (n) n.focus({ preventScroll: true }); return; } // 焦點留在同一顆上
    const b = t.closest('#hlt [data-hltgo]'); if (!b) return;
    e.preventDefault(); go(b.getAttribute('data-hltgo'));
  });
  window.addEventListener('message', (e) => {
    if (e.origin !== location.origin) return;
    const w = typeof CW === 'object' && CW && CW.f ? CW.f.contentWindow : null; if (!w || e.source !== w) return; // eslint-disable-line no-undef
    if (e.data && typeof e.data === 'object' && Array.isArray(e.data.r40halt)) { got = true; take(e.data.r40halt); }
  });
  window.__r40Halt = { take, go, draw };
  call('/api/v1/slots').then((r) => { if (!got) take(r && r.slots); }, () => {}); // 讀不到:等對話框交過來
})();
