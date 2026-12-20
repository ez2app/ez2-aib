// r44 問答:按鈕列的「問答」鈕 + 數字、每一對裡的社群小卡(截圖 / 檔案 / 連結)(b58db 12-17;9ad07 DESIGN-qa-pair r6 分工:浮板 39ac5、後端 18992)
// 資料形狀照 18992 QA-FIXTURE-18992-1217.json(e9ed1d97):qa_list / qa_thumb / qa_link_preview 都走 POST /api/v1/act,只有本機配對的內建頁面能用
// - 鈕：插在「指令」前面(ws.js 每次重畫按鈕列都會蓋掉，用 MutationObserver 補回;只補一次，不重畫別人的鈕)
//   數字 = 這一席還沒答(state=asked)的問數;共同對話(shared)數全部。qa.changed 事件來才重數，不用計時器(R2、R13)
//   aibd 沒有 qa_list(capabilities.acts 沒列)⇒ 鈕畫成灰、寫「這版 AIB 還不能記問答」(R40_TODO qa.list)
// - 介面照 39ac5 q 12-17(浮板 r40-qa.js 用 window.r40qa):按下叫 r40qa.toggle();數字聽浮板發的 window 'r40qa' 事件 {seat, unanswered},
//   浮板還沒載好時才自己讀 qa_list(同一時間只有一邊讀);開著沒有看 r40qa.isOpen()
// - 小卡:window.r40qaCards(cards, pair) 回 HTML(浮板呼叫);問和答的原文、檔名、網址、別站的標題說明一律 data-no-t(不翻譯，b58db 遇事不決 q_2ec6fefd)
//   縮圖用 qa_thumb 拿 base64,拼成 data: 網址(CSP img-src 'self' data: 不用放寬;39ac5);連結預覽只有真人按「預覽」才抓(afb95 M1)
(function () {
  'use strict';
  if (window.r40qaBtn) return;
  const P = () => (window.r40qa && typeof window.r40qa.toggle === 'function' ? window.r40qa : null); // 39ac5 的浮板
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const tok = () => { try { return sessionStorage.getItem('aib.page_credential') || ''; } catch (e) { return ''; } };
  const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
  async function act(body) {
    const H = tabH({ Authorization: 'Bearer ' + tok(), 'Content-Type': 'application/json' });
    const r = await fetch('/api/v1/act', { method: 'POST', headers: H, body: JSON.stringify(body), cache: 'no-store', credentials: 'omit' });
    const j = await r.json().catch(() => ({}));
    if (!r.ok) { const e = new Error(j.code || j.reason || 'HTTP ' + r.status); e.code = j.code || j.reason || ''; e.status = r.status; throw e; }
    return j;
  }
  const can = (t) => (typeof window.__hasAct === 'function' ? window.__hasAct(t) === true : false);
  const mode = () => (typeof window.__seatMode === 'function' ? String(window.__seatMode() || '') : '');
  const seatOf = () => { const m = mode(); return /^seat_/.test(m) ? m : ''; };

  // ---------- 按鈕 ----------
  let n = 0, nFor = null, open = false, busy = false;
  // 浮板開著才由它數(它讀完發 'r40qa');關著它不讀,鈕自己數(aeb5c r44 M2:浮板一載好鈕就不數,數字停在 0)
  const shown = () => { const p = P(); return !!p && typeof p.isOpen === 'function' && !!p.isOpen(); };
  function btnHTML(cnt, ok, on) {
    if (!ok) return '<span class="tabw tqaw" data-r40qaw><button type="button" class="bt tab tqa zero" data-r40qa disabled title="這版 AIB 還不能記問答">問答<i class="tbn">—</i></button></span>';
    const t = cnt ? `${cnt} 個問題還沒答` : '真人問題和對應的回答，一問一答配成一對';
    return `<span class="tabw tqaw" data-r40qaw><button type="button" class="bt tab tqa ${cnt ? 'has' : 'zero'}${on ? ' on' : ''}" data-r40qa aria-expanded="${on ? 'true' : 'false'}" aria-haspopup="dialog" title="${esc(t)}">問答<i class="tbn">${cnt}</i></button></span>`;
  }
  // 現在這一列該畫的樣子;一樣就不動(不讓 i18n 和這支互相改)
  function inject() {
    const ok = can('qa_list'), key = ok ? (seatOf() || 'all') : 'old';
    if (ok && nFor !== key && !shown()) recount();
    const on = P() && typeof P().isOpen === 'function' ? !!P().isOpen() : open;
    for (const c of document.querySelectorAll('.cmdw')) {
      const row = c.parentNode; if (!row) continue;
      const has = row.querySelector('[data-r40qaw]'), want = btnHTML(ok ? n : 0, ok, on);
      if (has && has.dataset.k === want) continue;
      if (has) has.remove();
      c.insertAdjacentHTML('beforebegin', want);
      const w = row.querySelector('[data-r40qaw]'); if (w) w.dataset.k = want;
    }
  }
  // 重數:這一席(或全部)最新 50 對裡 asked 的;同時只問一次，問的中間又變了就再問一次
  let again = false, run = null;
  function recount() {
    if (busy) { again = true; return run; }
    busy = true;
    run = (async () => {
      do {
        again = false;
        const s = seatOf(), key = s || 'all'; nFor = key;
        try { const r = await act(s ? { type: 'qa_list', scope: 'seat', seat: s, limit: 50 } : { type: 'qa_list', scope: 'all', limit: 50 });
          if (nFor === key) n = (Array.isArray(r.items) ? r.items : []).filter((x) => x && x.state === 'asked' && x.session_live !== false).length; }
        catch (e) { if (nFor === key) n = 0; }
      } while (again);
      busy = false; run = null;
      inject();
    })();
    return run;
  }
  function setOpen(v) { open = !!v; inject(); }
  document.addEventListener('click', (e) => {
    const b = e.target && e.target.closest && e.target.closest('[data-r40qa]'); if (!b || b.disabled) return;
    e.preventDefault();
    const s = seatOf();
    if (P()) { P().toggle(); inject(); return; }
    window.dispatchEvent(new CustomEvent('r40qa:toggle', { detail: { seat: s || null, scope: s ? 'seat' : 'all' } }));
  });
  window.addEventListener('r40qa:changed', () => { if (shown()) return; nFor = null; inject(); }); // ws.js 收到 qa.changed;浮板開著就由浮板讀
  // 浮板讀完 qa_list 發 'r40qa' {seat, unanswered}(seat 是完整席號或五碼都認);開關也發，順便重畫 aria-expanded
  window.addEventListener('r40qa', (e) => {
    const d = (e && e.detail) || {}, s = seatOf(), m = d.seat == null ? !s : !!s && (d.seat === s || s.replace(/^seat_/, '').startsWith(String(d.seat)));
    if (m && Number.isFinite(d.unanswered)) { n = d.unanswered; nFor = s || 'all'; }
    inject();
  });

  // ---------- 小卡 ----------
  const size = (b) => (b == null ? '' : b >= 1048576 ? (b / 1048576).toFixed(1) + ' MB' : b >= 1024 ? Math.round(b / 1024) + ' KB' : b + ' B');
  const ICON = { md: '📝', txt: '📄', json: '🧾', png: '🖼', jpg: '🖼', jpeg: '🖼', svg: '🖼', pdf: '📕', html: '🌐', log: '📄' };
  const FAIL = { qa_link_not_public: '不是公開網站', qa_link_timeout: '對方太久沒回', qa_link_too_big: '網頁太大', qa_link_not_html: '不是網頁', qa_link_limit: '這一對已經抓滿 3 個' };
  const thumb = (sha) => (sha && /^[0-9a-f]{64}$/.test(sha) ? `<img class="qat" data-qathumb="${sha}" alt="">` : '');
  function card(c, i, id) {
    if (!c || typeof c !== 'object') return '';
    const k = c.kind, from = c.from === 'q' ? 'q' : 'a';
    const head = `<div class="qac qa-${esc(k)}" data-qacard="${esc(k)}" data-qaid="${esc(id)}" data-qaidx="${i}" data-from="${from}">`;
    if (k === 'image') {
      const pic = thumb(c.sha) || '<span class="qai" aria-hidden="true">🖼</span>';
      const big = c.sha ? `<button type="button" class="s" data-qabig="${esc(c.sha)}">點開看大圖</button>` : '';
      return `${head}${pic}<div class="qacb"><b data-no-t>${esc(c.name)}</b><small>${c.w && c.h ? `${c.w}×${c.h} · ` : ''}${esc(size(c.bytes))}</small>${big}</div></div>`;
    }
    if (k === 'file') {
      if (!c.in_scope) return `${head}<span class="qai" aria-hidden="true">📁</span><div class="qacb"><code data-no-t>${esc(c.path)}</code><small>不在可看的資料夾，只列路徑</small></div></div>`;
      const pic = thumb(c.thumb_sha) || `<span class="qai" aria-hidden="true">${ICON[String(c.ext || '').toLowerCase()] || '📄'}</span>`;
      return `${head}${pic}<div class="qacb"><b data-no-t>${esc(c.name)}</b><small>${esc(size(c.bytes))}</small></div></div>`;
    }
    if (k === 'link') {
      const href = /^https:\/\//.test(String(c.url || '')) ? esc(c.url) : '';
      const a = href ? `<a href="${href}" target="_blank" rel="noopener noreferrer" data-no-t>${esc(c.url)}</a>` : `<span data-no-t>${esc(c.url)}</span>`;
      const p = c.preview;
      let body = '';
      if (p && p.failed) body = `<small class="bad">抓不到預覽:${esc(FAIL[p.failed] || p.failed)}</small>`;
      else if (p) body = `${thumb(p.image_sha)}<b data-no-t>${esc(p.title)}</b><small data-no-t>${esc(String(p.desc || '').slice(0, 80))}</small>`;
      else if (c.can_preview) body = `<button type="button" class="s" data-qaprev="${i}">預覽</button>`;
      else if (c.shown_whole === false) body = '<small>網址太長，不抓預覽</small>';
      else body = '<small>連結預覽沒開(設定裡可以開)</small>';
      return `${head}<span class="qai" aria-hidden="true">🔗</span><div class="qacb"><b class="qach" data-no-t>${esc(c.host)}</b>${a}${body}</div></div>`;
    }
    return '';
  }
  function cards(pair) { const L = pair && Array.isArray(pair.cards) ? pair.cards : []; return L.length ? `<div class="qacv">${L.map((c, i) => card(c, i, pair.id)).join('')}</div>` : ''; }
  // 39ac5 的浮板叫這支:r40qaCards(cards, pair);它照 card.from 分到「你問」「它答」下面時，會先把 cards 篩過再傳進來;idx 用原本在 pair.cards 的位置(預覽要對)
  window.r40qaCards = (L, pair) => { const all = pair && Array.isArray(pair.cards) ? pair.cards : []; const xs = Array.isArray(L) ? L : all; return xs.length ? `<div class="qacv">${xs.map((c) => card(c, all.indexOf(c) >= 0 ? all.indexOf(c) : xs.indexOf(c), pair && pair.id)).join('')}</div>` : ''; };
  // 問的那一段沒有字(只貼圖)⇒「(圖片)」;機密沒存 ⇒ 照實說
  function qText(pair) { if (!pair) return ''; if (pair.secret_withheld && pair.secret_withheld.q) return '這一問看起來含密碼或權杖，沒有存'; if (pair.attach_only || !pair.q) return '(圖片)'; return null; }

  // 縮圖:看得到的 [data-qathumb] 才拿;同一張只拿一次(記在這一頁的記憶體，不寫瀏覽器儲存)
  const TH = new Map();
  async function thumbs(root) {
    if (!can('qa_thumb')) return;
    for (const im of (root || document).querySelectorAll('img[data-qathumb]:not([src])')) {
      const sha = im.dataset.qathumb;
      try { if (!TH.has(sha)) { const r = await act({ type: 'qa_thumb', sha }); if (r && r.mime === 'image/png' && typeof r.b64 === 'string') TH.set(sha, 'data:image/png;base64,' + r.b64); else TH.set(sha, ''); }
        const u = TH.get(sha); if (u) im.src = u; else im.remove(); }
      catch (e) { TH.set(sha, ''); im.remove(); }
    }
  }
  // 「預覽」:真人按了才抓(afb95 M1);回來的那張卡直接換掉
  document.addEventListener('click', async (e) => {
    const b = e.target && e.target.closest && e.target.closest('[data-qaprev]'); if (!b || b.disabled) return;
    e.preventDefault();
    const c = b.closest('[data-qacard]'); if (!c) return;
    const id = c.dataset.qaid, idx = Number(b.dataset.qaprev);
    b.disabled = true; b.textContent = '抓預覽中…';
    let nc;
    try { const r = await act({ type: 'qa_link_preview', id, idx }); nc = r && r.card ? r.card : r; }
    catch (e2) { nc = { kind: 'link', url: c.querySelector('a') ? c.querySelector('a').getAttribute('href') : '', host: (c.querySelector('.qach') || {}).textContent || '', preview: { failed: e2.code || 'qa_link_failed' }, from: c.dataset.from }; }
    c.outerHTML = card(nc, idx, id);
    thumbs(document);
  });

  const mo = new MutationObserver(() => inject());
  const go = () => { mo.observe(document.body || document.documentElement, { childList: true, subtree: true }); inject(); };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', go); else go();
  window.r40qaBtn = { btnHTML, inject, recount, setOpen, card, cards, qText, thumbs, size, _st: () => ({ n, nFor, open }) };
})();
