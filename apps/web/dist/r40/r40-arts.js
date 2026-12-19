// r44 AI 的成品小卡(b58db 12-17;Andy 20:0x「所有 AI 自己產生或有關的截圖、網頁，旁邊都要有個預覽可以點擊，而不是默默的離開、用戶也不知道你完成了」;9ad07 派)
// - 席的回覆(單席窗的泡泡、共同對話)裡出現本機檔路徑(~/… 或絕對路徑),副檔名 png / jpg / jpeg / webp / gif / svg / html / md / pdf ⇒ 泡泡下方畫成小卡
//   (沿用問答的 r40qaCards,b58db r40-qa-btn.js);泡泡角落標「📎 n 個成品」,點了捲到卡片
// - 檔案讀不讀得到、在不在範圍(只限 pending 與該席工作夾，問答 §0.5 C)都由 aibd 判斷:act file_cards {seat, paths} ⇒ {cards};
//   看大圖 / md / html 用 act file_view {seat, path};aibd 沒有這兩個動作 ⇒ 只畫路徑字 + 複製，寫「這版 AIB 還不能預覽檔案」(R40 實話)
// - html 先顯示原始碼(r40 頁不准 .srcdoc,r40_inline_style_any);要不要渲染畫面等 afb95 定;md 照純文字畫前 200 行
// - 一段回覆的卡只問 aibd 一次(記在這一頁的記憶體，不寫瀏覽器儲存);不用計時器
(function () {
  'use strict';
  const EXT = ['png', 'jpg', 'jpeg', 'webp', 'gif', 'svg', 'html', 'htm', 'md', 'pdf'];
  const MAX = 8;
  // 從回覆原文找路徑:~/… 、/Users/… 、/home/… 、/tmp/… 、C:\…;去掉結尾標點與 markdown 的 ` ) ] 」
  const RE = /(?:~\/|\/(?:Users|home|tmp|private|var|Volumes)\/|[A-Za-z]:\\)[^\s`'"<>()\[\]「」『』，。、；：]+?\.(?:png|jpe?g|webp|gif|svg|html?|md|pdf)(?=$|[\s`'"<>()\[\]「」『』，。、；：.,;:!?])/gi;
  function find(text) {
    const out = [];
    for (const m of String(text || '').matchAll(RE)) { const p = m[0]; const e = p.split('.').pop().toLowerCase(); if (EXT.includes(e) && !out.includes(p)) out.push(p); if (out.length >= MAX) break; }
    return out;
  }
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const api = { find, EXT, MAX };
  if (typeof module === 'object' && module.exports) { module.exports = api; return; }

  const tok = () => { try { return sessionStorage.getItem('aib.page_credential') || ''; } catch (e) { return ''; } };
  const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
  async function act(body) {
    const r = await fetch('/api/v1/act', { method: 'POST', headers: tabH({ Authorization: 'Bearer ' + tok(), 'Content-Type': 'application/json' }), body: JSON.stringify(body), cache: 'no-store', credentials: 'omit' });
    const j = await r.json().catch(() => ({}));
    if (!r.ok) { const e = new Error(j.code || j.reason || 'HTTP ' + r.status); e.code = j.code || j.reason || ''; e.status = r.status; throw e; }
    return j;
  }
  const can = (t) => (typeof window.__hasAct === 'function' ? window.__hasAct(t) === true : false);
  const C = new Map(); // key → {paths, seat, cards|null, busy, err}
  const name = (p) => String(p).split(/[\\/]/).pop();
  function chips(paths, note) {
    return paths.map((p) => `<div class="qac qa-file" data-artpath="${esc(p)}"><span class="qai" aria-hidden="true">📄</span><div class="qacb"><b data-no-t>${esc(name(p))}</b><code data-no-t>${esc(p)}</code><button type="button" class="s" data-artcopy="${esc(p)}">複製路徑</button></div></div>`).join('')
      + (note ? `<small class="dim artnote">${esc(note)}</small>` : '');
  }
  const vname = (n, many) => (/\.html?$/i.test(n) ? '以程式碼開啟' + (many > 1 ? ' ' + esc(n) : '') : '預覽 ' + esc(n));
  function inner(k) {
    const c = C.get(k); if (!c) return '';
    if (!can('file_cards')) return chips(c.paths, '這版 AIB 還不能預覽檔案');
    if (c.cards) {
      const pair = { id: k, cards: c.cards };
      const html = typeof window.r40qaCards === 'function' ? window.r40qaCards(c.cards, pair) : '';
      // Andy 12-19:網頁這顆打開看到的是程式碼,就叫「以程式碼開啟」;同一則有兩個以上的成品才接檔名。圖片、md 照舊寫「預覽」
      const view = can('file_view') ? c.cards.map((x, i) => (x && x.in_scope !== false && !x.missing ? `<button type="button" class="s artv" data-artview="${esc(k)}" data-artidx="${i}">${vname(x.name || name(x.path || ''), c.cards.length)}</button>` : '')).join('') : '';
      const miss = c.cards.filter((x) => x && x.missing).map((x) => `<small class="bad">找不到這個檔:<code data-no-t>${esc(x.path)}</code></small>`).join('');
      return html + (view ? `<div class="artvs">${view}</div>` : '') + miss;
    }
    if (c.err) return chips(c.paths, '讀不到成品:' + c.err);
    return chips(c.paths, '讀取中…');
  }
  // 泡泡裡要畫的那一塊(沒有路徑 ⇒ 空字);第一次畫到才問 aibd
  function block(text, key, seat) {
    const paths = find(text); if (!paths.length) return '';
    const k = String(key || ''); if (!C.has(k)) C.set(k, { paths, seat: seat || '', cards: null, busy: false, err: '' });
    const c = C.get(k);
    if (can('file_cards') && !c.cards && !c.busy && !c.err) load(k);
    return `<div class="arts" data-arts="${esc(k)}"><div class="artsh">📎 ${paths.length} 個成品</div><div class="qacv">${inner(k)}</div></div>`;
  }
  // 收起的卡那一行：角落標「📎 n 個成品」
  const badge = (text, key) => { const n = find(text).length; return n ? `<span class="artn" data-artsgo="${esc(key)}" title="點了打開這一段、捲到成品">📎 ${n} 個成品</span>` : ''; };
  async function load(k) {
    const c = C.get(k); if (!c || c.busy) return; c.busy = true;
    try { const r = await act({ type: 'file_cards', seat: c.seat, paths: c.paths }); c.cards = Array.isArray(r.cards) ? r.cards : []; }
    catch (e) { c.err = e.code || '沒有回應'; }
    c.busy = false; paint(k);
  }
  function paint(k) {
    for (const b of document.querySelectorAll('[data-arts]')) if (b.dataset.arts === k) { const q = b.querySelector('.qacv'); if (q) q.innerHTML = inner(k); if (window.r40qaBtn && typeof window.r40qaBtn.thumbs === 'function') window.r40qaBtn.thumbs(b); }
  }
  // 預覽層：圖片看大圖、md 前 200 行純文字、html 放沙盒;Esc / 點外面 / ✕ 關
  let lay = null;
  function shut() { if (lay) { lay.remove(); lay = null; } }
  // 圖片卡 aibd 不回 path(只有 name);file_cards 照順序一個路徑回一張 ⇒ 用回覆裡原本那個路徑去問(範圍由 aibd 當場重查)。拿檔名去問會回 out_of_scope,大圖看不到
  const pathAt = (c, i) => { const x = c.cards[i] || {}; return x.path || (c.cards.length === c.paths.length ? c.paths[i] : '') || x.name || ''; };
  // aibd 不給看的原因(artifact.rs view_of / file_view):寫白話,不把代碼丟給人看;不認得的照舊
  const WHY = { out_of_scope: '這個檔不在共用資料夾，不能在這裡看', kind_not_allowed: '這種檔不能在這裡看', not_plain: '這個檔是捷徑或不是一般的檔，不能在這裡看', not_a_picture: '這個檔的內容不是圖片', not_clean: '這張圖的內容有問題，沒有顯示' };
  const why = (r) => (r.missing === true ? '這個檔已經不在了' : r.too_big === true ? '檔案太大，不能在這裡預覽' : Object.prototype.hasOwnProperty.call(WHY, r.refused) ? WHY[r.refused] : '');
  // 「讀檔」那一列的「看這張圖」(ws.js wkPic):同一個預覽層,路徑照那一列的原始路徑
  function look(seat, p) { C.set('look', { paths: [p], seat, cards: [{ name: name(p), path: p }], busy: false, err: '' }); return view('look', 0); }
  async function view(k, i) {
    const c = C.get(k), x = c && c.cards && c.cards[i]; if (!x) return;
    const p = pathAt(c, i);
    shut(); lay = document.createElement('div'); lay.className = 'artlay'; lay.setAttribute('role', 'dialog'); lay.setAttribute('aria-modal', 'true');
    lay.innerHTML = `<div class="artbox"><header><b data-no-t>${esc(x.name || name(p))}</b><button type="button" class="s" data-artx>關閉</button></header><div class="artbody">讀取中…</div></div>`;
    document.body.append(lay); lay.querySelector('[data-artx]').focus();
    const body = lay.querySelector('.artbody'); const mine = lay;
    try {
      const r = await act({ type: 'file_view', seat: c.seat, path: p });
      if (lay !== mine) return;
      if (r.secret_withheld === true) body.textContent = '這個檔看起來含密碼或權杖，沒有顯示';
      else if (r.b64 && /^image\/(png|jpeg|gif|webp)$/.test(String(r.mime || ''))) { body.innerHTML = ''; const im = document.createElement('img'); im.alt = x.name || ''; im.src = 'data:' + r.mime + ';base64,' + r.b64; body.append(im); }
      else if (typeof r.text === 'string' && /\.html?$/i.test(p)) { body.innerHTML = `<p class="dim sm">這裡先顯示網頁的原始碼</p><pre class="artmd" data-no-t>${esc(r.text.slice(0, 200000))}</pre>`; }
      else if (typeof r.text === 'string') { body.innerHTML = `${r.truncated === true ? '<p class="dim sm">只顯示前 256 KB</p>' : ''}<pre class="artmd" data-no-t>${esc(r.text.split('\n').slice(0, 200).join('\n'))}</pre>`; }
      else body.textContent = why(r) || '這個檔不能在這裡預覽';
    } catch (e) { if (lay === mine) body.textContent = e.code === 'too_big' ? (/\.html?$/i.test(p) ? '網頁還不能在這裡預覽' : /\.pdf$/i.test(p) ? '這個檔不能在這裡預覽' : '檔案太大，不能在這裡預覽') : why({ refused: e.code }) || '讀不到:' + (e.code || '沒有回應'); } // 18992:html 等 afb95、pdf 先回 too_big
  }
  document.addEventListener('click', (e) => {
    const t = e.target && e.target.closest ? e.target : null; if (!t) return;
    const v = t.closest('[data-artview]'); if (v) { e.preventDefault(); view(v.dataset.artview, Number(v.dataset.artidx)); return; }
    if (t.closest('[data-artx]') || (lay && t === lay)) { e.preventDefault(); shut(); return; }
    const cp = t.closest('[data-artcopy]'); if (cp) { e.preventDefault(); try { navigator.clipboard.writeText(cp.dataset.artcopy); cp.textContent = '已複製'; } catch (e2) { /* 複製不了:路徑字照樣在 */ } return; }
    const go = t.closest('[data-artsgo]'); if (go) { const k = go.dataset.artsgo; requestAnimationFrame(() => { const b = [...document.querySelectorAll('[data-arts]')].find((x) => x.dataset.arts === k); if (b && b.scrollIntoView) b.scrollIntoView({ block: 'nearest', behavior: 'smooth' }); }); }
  });
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && lay) { e.preventDefault(); shut(); } });
  window.__r40Arts = { block, badge, find, look, _c: C, _view: view };
})();
