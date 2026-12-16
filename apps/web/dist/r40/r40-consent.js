// r40 簽核單全文(b58db 12-16;9ad07 定「甲」):Andy 按指紋之前,頁面先把等著簽的單列出來 —— 名稱、目的、HOST、檢查 / 彩排收據、整張單的全文,
//   加上 sha256 前 16 碼(跟系統指紋視窗那一行對)。指紋視窗是系統的,放不下全文也不能捲,所以全文在這裡看。
// 讀 GET /api/v1/consent/pending(18992;只給確認過的本機頁,其他 403)。只讀:這頁不核准、不改任何狀態,也不寫瀏覽器儲存。
//   aibd 沒有這條(404)= 舊版,不畫,登記 R40_TODO consent.pending;403 = 不是本機頁,不畫。
// 畫法:document.body 底下自己一塊 #r40cs,資料沒變不重畫,只換這一塊;畫面鎖住(#app inert)時整塊收掉。
(function () {
  'use strict';
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  // 看不見的字(方向控制、零寬、其他控制字元)照原樣藏著會騙人:換成看得見的 ⟦U+XXXX⟧(\n \t 保留)
  const HIDDEN = /[\u0000-\u0008\u000b-\u001f\u007f-\u009f­؜ᅟᅠ᠎​-‏‪-‮⁠-⁯ㅤ︀-️﻿￹-￻]/g;
  const show = (s) => esc(s).replace(HIDDEN, (c) => `<mark class="r40cs-hid" title="看不見的字">⟦U+${c.codePointAt(0).toString(16).toUpperCase().padStart(4, '0')}⟧</mark>`);
  const URL_ = '/api/v1/consent/pending';
  const EVERY = 3000, LONG_LINES = 12, LONG_CHARS = 1200;
  const W = {
    title: '等你按指紋的簽核單', hint: '按指紋之前:先對 sha256 前 16 碼,跟系統指紋視窗寫的一樣才按;不一樣,或不是你在等的單,就在指紋視窗按取消。這一頁不能核准,只給你看全文。',
    sha: 'sha256 前 16', shaFull: '完整 sha256', shaBad: 'sha256 格式不對:別按指紋,在指紋視窗按取消。',
    purpose: '目的(單子自己寫的)', noPurpose: '單子沒寫目的', hosts: 'HOST(單子寫的)', noHosts: '單子沒寫 HOST=',
    lint: '檢查', lintOk: '檢查通過', reh: '彩排', noReh: '沒有彩排紀錄',
    full: '全文', open: (n) => `展開全文(共 ${n} 行)`,
    changed: '單子已被改過:排進來之後內容變了,這裡的全文跟要簽的不是同一份。別按指紋,在指紋視窗按取消。',
    why: { not_utf8: '全文不是 UTF-8 文字,這裡顯示不出來', unreadable: '讀不到這張單的檔案', not_regular: '這張單不是一般檔案(可能是連結)' },
    whyTail: '看不到全文就別按指紋,在指紋視窗按取消。', noText: '讀不到全文',
    hide: '收起', showN: (n) => `${n} 張簽核單等你按指紋`,
  };
  const ST = { get: null, last: '', list: [], off: false, small: false, open: new Set(), t: 0, busy: false, err: 0 };

  const box = () => {
    let b = document.getElementById('r40cs');
    if (!b) { b = document.createElement('div'); b.id = 'r40cs'; b.setAttribute('role', 'region'); b.setAttribute('aria-label', W.title); document.body.append(b); }
    return b;
  };
  const locked = () => { const a = document.getElementById('app'); return !!(a && a.inert); };
  const isSha = (s) => typeof s === 'string' && /^[0-9a-f]{64}$/i.test(s);
  const lines = (t) => String(t).split('\n').length;

  // lint / rehearsal 的確切欄位 18992 讀完 aib-consent 才定:先照通用的畫(字串 / 陣列 / 物件的每一欄),null 才算「通過 / 沒有」
  function val(v) {
    if (v == null) return '';
    if (typeof v === 'string') return `<span>${show(v)}</span>`;
    if (typeof v === 'number' || typeof v === 'boolean') return `<span>${esc(String(v))}</span>`;
    // 陣列裡的一筆是物件(一條檢查發現)⇒ 一行「欄:值 · 欄:值」,不再套一層清單
    const row = (x) => (x && typeof x === 'object' && !Array.isArray(x) ? Object.keys(x).map((k) => `<b>${show(k)}</b>:${val(x[k])}`).join(' · ') : val(x));
    if (Array.isArray(v)) return v.length ? `<ul>${v.map((x) => `<li>${row(x)}</li>`).join('')}</ul>` : '<span class="dim">(空)</span>';
    if (typeof v === 'object') return `<ul>${Object.keys(v).map((k) => `<li><b>${show(k)}</b>:${val(v[k])}</li>`).join('')}</ul>`;
    return '';
  }

  function one(p) {
    const id = String(p.id == null ? '' : p.id);
    const sha = isSha(p.sha256) ? p.sha256.toLowerCase() : '';
    const head = sha
      ? `<p class="r40cs-sha"><span>${esc(W.sha)}</span><b class="num">${esc(sha.slice(0, 16))}</b></p><p class="r40cs-shaf dim"><span>${esc(W.shaFull)}</span> <code>${esc(sha)}</code></p>`
      : `<p class="r40cs-bad" role="alert">${esc(W.shaBad)}</p>`;
    const changed = p.text_sha256_ok === false ? `<p class="r40cs-bad" role="alert">${esc(W.changed)}</p>` : '';
    const purpose = typeof p.purpose === 'string' && p.purpose.trim() ? `<dd>${show(p.purpose)}</dd>` : `<dd class="dim">${esc(W.noPurpose)}</dd>`;
    const hs = Array.isArray(p.hosts) ? p.hosts.filter((h) => typeof h === 'string') : [];
    const hosts = hs.length ? `<dd><ul class="r40cs-hosts">${hs.map((h) => `<li><code>${show(h)}</code></li>`).join('')}</ul></dd>` : `<dd class="dim">${esc(W.noHosts)}</dd>`;
    const lint = p.lint == null ? `<dd class="r40cs-ok">${esc(W.lintOk)}</dd>` : `<dd class="r40cs-lint">${val(p.lint)}</dd>`;
    const reh = p.rehearsal == null ? `<dd class="dim">${esc(W.noReh)}</dd>` : `<dd>${val(p.rehearsal)}</dd>`;
    let full;
    if (typeof p.text === 'string') {
      const n = lines(p.text), pre = `<pre class="r40cs-pre" tabindex="0">${show(p.text)}</pre>`;
      full = n <= LONG_LINES && p.text.length <= LONG_CHARS ? pre
        : `<details data-r40csid="${esc(id)}"${ST.open.has(id) ? ' open' : ''}><summary>${esc(W.open(n))}</summary>${pre}</details>`;
    } else {
      const w = W.why[p.why] || W.noText;
      full = `<p class="r40cs-bad" role="alert">${esc(w)}。${esc(W.whyTail)}</p>`;
    }
    return `<article class="r40cs-one" data-r40csone="${esc(id)}"><h4><code>${show(p.name || '')}</code></h4>${head}${changed}`
      + `<dl><dt>${esc(W.purpose)}</dt>${purpose}<dt>${esc(W.hosts)}</dt>${hosts}<dt>${esc(W.lint)}</dt>${lint}<dt>${esc(W.reh)}</dt>${reh}<dt>${esc(W.full)}</dt><dd>${full}</dd></dl></article>`;
  }

  function paint() {
    const b = box(), L = ST.list;
    if (!L.length || locked()) { if (b.innerHTML) b.innerHTML = ''; b.hidden = true; return; }
    b.hidden = false;
    if (ST.small) { b.className = 'r40cs small'; b.innerHTML = `<button type="button" class="r40cs-pill" data-r40cs="big">${esc(W.showN(L.length))}</button>`; return; }
    // 正在捲的全文:重畫後捲回原位
    const sc = {}; for (const x of b.querySelectorAll('[data-r40csone]')) { const pr = x.querySelector('.r40cs-pre'); if (pr) sc[x.getAttribute('data-r40csone')] = pr.scrollTop; }
    const top = b.scrollTop;
    b.className = 'r40cs';
    b.innerHTML = `<div class="r40cs-hd"><h3>${esc(W.title)} · ${L.length} 張</h3><button type="button" class="s" data-r40cs="small">${esc(W.hide)}</button></div>`
      + `<p class="r40cs-hint">${esc(W.hint)}</p>${L.map(one).join('')}`;
    b.scrollTop = top;
    for (const x of b.querySelectorAll('[data-r40csone]')) { const k = x.getAttribute('data-r40csone'), pr = x.querySelector('.r40cs-pre'); if (pr && sc[k]) pr.scrollTop = sc[k]; }
  }

  async function tick() {
    clearTimeout(ST.t);
    if (ST.off || !ST.get) return;
    if (document.hidden) return; // 看不到頁面不讀,回來再讀(visibilitychange)
    if (!ST.busy) {
      ST.busy = true;
      try {
        const j = await ST.get(URL_);
        const L = j && Array.isArray(j.pending) ? j.pending.filter((p) => p && typeof p === 'object') : [];
        ST.err = 0;
        const k = JSON.stringify(L);
        if (k !== ST.last) {
          ST.last = k; ST.list = L;
          const ids = new Set(L.map((p) => String(p.id))); for (const x of [...ST.open]) if (!ids.has(x)) ST.open.delete(x);
          if (!L.length) ST.small = false;
          paint();
        }
      } catch (e) {
        const s = e && e.status;
        if (s === 404 || s === 403 || s === 401) { ST.off = s; ST.list = []; ST.last = ''; paint(); ST.busy = false; return; } // 404 = R40_TODO consent.pending
        ST.err = Math.min(ST.err + 1, 5); // 一時讀不到:畫面照舊(不清掉正在看的單),慢一點再讀
      }
      ST.busy = false;
    }
    ST.t = setTimeout(tick, EVERY * (1 + ST.err));
  }

  document.addEventListener('click', (e) => {
    const t = e.target && e.target.closest && e.target.closest('#r40cs [data-r40cs]'); if (!t) return;
    ST.small = t.getAttribute('data-r40cs') === 'small'; paint();
    const f = document.querySelector(ST.small ? '#r40cs [data-r40cs="big"]' : '#r40cs [data-r40cs="small"]'); if (f) f.focus();
  });
  // 展開全文的開合記在記憶體(不寫瀏覽器儲存),重畫時照舊
  document.addEventListener('toggle', (e) => {
    const d = e.target; if (!d || !d.matches || !d.matches('#r40cs details[data-r40csid]')) return;
    const k = d.getAttribute('data-r40csid'); if (d.open) ST.open.add(k); else ST.open.delete(k);
  }, true);
  document.addEventListener('visibilitychange', () => { if (!document.hidden) tick(); });

  window.r40consent = {
    init(o) {
      if (ST.get) return; ST.get = o.get; tick();
      // 畫面一鎖(shell.js lock() 把 #app 設成 inert)就收掉,解鎖再畫回來
      const a = document.getElementById('app'); if (a) new MutationObserver(() => paint()).observe(a, { attributes: true, attributeFilter: ['inert'] });
    },
    paint, _st: ST, _one: one,
  };
  if (typeof window.__r40consentHook === 'function') window.__r40consentHook();
})();
