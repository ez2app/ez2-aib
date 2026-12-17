/* r40 上緣「空間」那格的面板(b58db 12-16;SPEC-host-plugin-seat-source B「本機也有同一套門檻與清理」,9ad07 q_838d 2)
   - 點上緣條的「空間」格 = 這個面板(其他曲線格照舊開最近 10 分鐘;面板裡「看最近 10 分鐘」照樣開空間那條曲線)
   - 門檻:全機一份,跟主機面板同一組(host_limits_get {} / host_limits_set 只送改了的鍵;改成自動清理要本人驗證 → r40owner.act 開驗證窗)
   - 「立刻清理安全可清的…」:host_clean_plan {host:"local"}(aibd 轉給內建的磁碟清理 clean_scan,只列不刪)
     → 勾選(🟢🟡 預設勾、要看一眼的不預設勾、不能清的不能勾、正在用的跳過)→「確認清理」= 磁碟清理既有的 clean_apply {ids}(本人驗證,搬進垃圾桶,7 天後才真的刪)
   - 不輪詢:開著才讀;關掉什麼都不留
   - 剩多少 + 幾秒前量的(b58db 12-17 r45,Andy 21:50「何時會重新偵測？感覺空間都沒在更新」;9ad07 A):讀 r40-chat-data 的 __RES.disk 最後一點(主機讀數每 10 秒一次,aibd 每次現量);
     開著時跟著 r40res 事件只換標題那一行(不重畫、輸入不會掉);打開面板量一次，「現在重量」再量一次(__r40ResNow,看不到頁面也量)
   - 「自動清理」這一版不會刪任何東西(host_limits.rs v1 deletes nothing):選項寫「還沒開放」、不能選;已經設成它的照實說效果 */
(function () {
  'use strict';
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const num = (v) => (typeof v === 'number' && Number.isFinite(v) ? v : null);
  const owner = () => { try { return (window.parent && window.parent.r40owner) || window.r40owner || null; } catch (e) { return window.r40owner || null; } };
  const act = (type, body, what) => { const o = owner(); return o ? o.act(type, body, what) : Promise.reject(Object.assign(new Error('not_wired'), { code: 'not_wired' })); };
  const size = (b) => { const n = num(b); if (n == null) return '—'; const g = n / 1073741824; return g >= 1 ? (g >= 100 ? Math.round(g) : Math.round(g * 10) / 10) + 'G' : Math.max(1, Math.round(n / 1048576)) + 'M'; };
  const ON_LOW = { warn: '提醒我', no_compile: '不開新的編譯 / 測試', auto_clean: '自動清理安全可清的(還沒開放)' };
  const LV = { 1: '🟢', 2: '🟡', 3: '🟠', 4: '🔴' };
  const lv = (v) => { const n = Number(v); return n >= 1 && n <= 4 ? n : 3; }; // 不認得的等級 = 要看一眼:不預設勾
  const ERR = { not_wired: '這個功能還沒接上', unknown_act_type: '這個功能還沒接上', not_permitted: '這個功能還沒接上', scan_running: '已經有一個在掃了,等它掃完再按', clean_plan_busy: '已經有一個在列了,等它列完再按',
    finger_cancel: '你按了取消,所以什麼都沒改', finger_denied: '驗證窗按了拒絕,所以什麼都沒改', finger_expired: '時間到了,所以什麼都沒改', finger_timeout: '時間到了,所以什麼都沒改', limits_unchanged: '跟原本一樣,沒有改' };
  const why = (e) => { const c = e && ((e.body && e.body.reason) || e.reason || e.code); return ERR[c] || (e && (e.status === 404 || e.status === 400) && /unknown/.test(String(c || e.message || '')) ? ERR.not_wired : '沒有成功:' + (c || (e && e.message) || '連不上')); };

  let box = null, S = null, curveOnce = false;
  const gw = () => document.querySelector('.gw[data-w="disk"]');
  // 上緣空間那格的讀數:先用 __RES.disk 最後一點 [秒, 剩 G, 總 G];沒有(舊頁)才讀格子上的字
  const diskNow = () => { const L = window.__RES && Array.isArray(window.__RES.disk) ? window.__RES.disk : [], p = L[L.length - 1]; return p && Number.isFinite(p[0]) && Number.isFinite(p[1]) ? { at: p[0], g: p[1] } : null; };
  const ago = (s) => (s < 3 ? '剛剛量的' : s < 60 ? Math.round(s) + ' 秒前量的' : Math.round(s / 60) + ' 分鐘前量的');
  const head = () => { const d = diskNow(); if (d) return '剩 ' + Math.round(d.g) + 'G · ' + ago(Math.max(0, Date.now() / 1000 - d.at)); const f = free(); return f ? '剩 ' + f : ''; };
  const canNow = () => typeof window.__r40ResNow === 'function';
  const free = () => { const s = document.querySelector('.gw[data-w="disk"] [data-g] span') || document.querySelector('.gs [data-g="disk"] span'); const m = s && /剩\s*([\d.]+\s*G)/.exec(s.textContent); return m ? m[1].replace(/\s/g, '') : ''; };
  function close() { if (box) box.remove(); box = null; S = null; }
  function place(from) {
    if (!box || !from) return; const r = from.getBoundingClientRect(), w = Math.min(460, innerWidth - 24);
    box.style.width = w + 'px'; box.style.left = Math.max(12, Math.min(innerWidth - w - 12, r.right - w)) + 'px'; box.style.top = (r.bottom + 8) + 'px';
    box.style.maxHeight = Math.max(200, innerHeight - r.bottom - 24) + 'px';
  }
  function draw() {
    if (!box || !S) return;
    const L = S.lim, dis = !L || S.busy ? ' disabled' : '', C = L && Array.isArray(L.choices) && L.choices.length ? L.choices.filter((v) => ON_LOW[v]) : ['warn', 'no_compile', 'auto_clean'];
    const P = S.plan, rows = P && Array.isArray(P.rows) ? P.rows.filter((x) => x && x.id) : [], sk = P && Array.isArray(P.skipped) ? P.skipped : [];
    const picked = rows.filter((x) => S.pick[String(x.id)]), sum = picked.reduce((a, x) => a + (num(x.bytes) || 0), 0);
    box.innerHTML = `<h2>這台電腦的空間<small data-sp-at>${esc(head())}</small><button type="button" class="hpx" data-sp="x" aria-label="關閉" title="關閉">✕</button></h2>`
      + `<div class="hpb">${canNow() ? `<button type="button" class="btn" data-sp="now"${S.measuring ? ' disabled' : ''}>${S.measuring ? '量測中…' : '現在重量'}</button>` : ''}<button type="button" class="btn" data-sp="curve">看最近 10 分鐘</button></div>`
      + `<div class="sec"><h3>空間低於門檻時 <small class="d">(這台和所有主機共用一份)</small></h3>`
      + `<div class="th">剩不到 <input type="number" min="${esc(L ? L.min : 5)}" max="${esc(L ? L.max : 500)}" step="1" data-sp="gb" value="${L ? esc(L.low_free_gb) : 25}"${dis} aria-label="門檻(G)"> G 時:</div>`
      + `<div role="radiogroup" aria-label="低於門檻時">${C.map((v) => `<label class="ck"><input type="radio" name="cbsp-on" value="${v}"${L && L.on_low === v ? ' checked' : ''}${v === 'auto_clean' ? ' disabled' : dis}> ${ON_LOW[v]}</label>`).join('')}</div>`
      + '<p class="note">不管選哪一個,低於門檻時都會提醒你;「不開新的編譯 / 測試」是再多做的事。「自動清理」還沒開放：空間低於門檻時不會自動刪任何東西。</p>'
      + (L && L.on_low === 'auto_clean' ? '<p class="note bad">現在設成「自動清理」,但它還沒開放：空間低於門檻時不會自動刪任何東西，效果跟「不開新的編譯 / 測試」一樣。</p>' : '')
      + (L && typeof L.problem === 'string' && L.problem ? `<p class="note bad">${esc(L.problem)}</p>` : '')
      + (S.limErr ? `<p class="note bad">${esc(S.limErr)}</p>` : !L ? '<p class="note">讀取中…</p>' : '')
      + `<div class="hpb"><button type="button" class="btn pri" data-sp="plan"${S.busy ? ' disabled' : ''}>立刻清理安全可清的…</button><button type="button" class="btn" data-sp="save"${dis}>存設定</button></div>`
      + (S.msg ? `<p class="note" role="status">${esc(S.msg)}</p>` : '') + (S.planErr ? `<p class="note bad">${esc(S.planErr)}</p>` : '') + (S.scanning ? '<p class="note">掃描中…(要一點時間)</p>' : '')
      + (P ? `<div class="cl"><div class="note">勾的會搬進垃圾桶(7 天後才真的刪;你的檔案、對話紀錄、帳號資料都不在清單裡;正在用的跳過):</div>`
        + (rows.length ? rows.map((x) => { const id = String(x.id), l = lv(x.level), off = x.in_use || x.done || l === 4; return `<label class="row ck"><span><input type="checkbox" data-spk="${esc(id)}"${S.pick[id] ? ' checked' : ''}${off || S.busy ? ' disabled' : ''}> ${LV[l]} ${esc(x.name || String(x.path || '').split('/').pop() || id)}${x.in_use ? '(正在用,跳過)' : l === 4 ? '(不能清)' : ''}</span><span class="d">${size(x.bytes)}</span></label>`; }).join('') : '<div class="row"><span class="d">沒有可清的</span></div>')
        + (sk.length ? `<div class="note">另有 ${sk.length} 項這次沒量到或不能清,跳過</div>` : '')
        + `<div class="hpb"><button type="button" class="btn pri" data-sp="clean"${!picked.length || S.busy ? ' disabled' : ''}>確認清理 ${picked.length} 項(${size(sum)})</button><span class="tag">要本人驗證</span></div></div>` : '')
      + '</div>';
  }
  async function loadLim() {
    try { const x = await act('host_limits_get', {}); const o = x && typeof x === 'object' ? x : {}; if (!S) return; S.lim = { low_free_gb: num(o.low_free_gb) != null ? o.low_free_gb : num(o.default) || 25, on_low: o.on_low || 'warn', min: num(o.min) || 5, max: num(o.max) || 500, choices: o.choices, problem: o.problem }; }
    catch (e) { if (S) S.limErr = why(e); }
    draw();
  }
  function open(from) {
    if (box) { close(); return; }
    box = document.createElement('div'); box.className = 'hbpop cbsp'; box.setAttribute('role', 'dialog'); box.setAttribute('aria-label', '這台電腦的空間');
    S = { lim: null, limErr: '', plan: null, planErr: '', pick: {}, busy: false, scanning: false, measuring: false, msg: '', from };
    document.body.append(box); draw(); place(from); loadLim(); measure(false); // 打開就量一次
    box.addEventListener('click', onClick); box.addEventListener('change', (e) => { const k = e.target.dataset && e.target.dataset.spk; if (k != null && S) { S.pick[k] = e.target.checked; draw(); } });
  }
  // 現在重量:叫 r40-chat-data 量一次(它量完發 r40res,下面那個只換標題);正在量的那一輪還沒回就等它
  async function measure(say) {
    if (!S || !canNow() || S.measuring) return; const me = S; S.measuring = true; if (say) draw();
    let ok = false; try { ok = await window.__r40ResNow(); } catch (e) { ok = false; }
    if (S !== me) return; S.measuring = false; if (say) { S.msg = ok ? '量好了' : '上一次還在量，等它回來就會更新'; draw(); } else { const b = box && box.querySelector('[data-sp="now"]'); if (b) { b.disabled = false; b.textContent = '現在重量'; } }
  }
  addEventListener('r40res', () => { const t = box && box.querySelector('[data-sp-at]'); if (t) t.textContent = head(); });
  async function onClick(e) {
    const b = e.target.closest('[data-sp]'); if (!b || !S) return; const k = b.dataset.sp;
    if (k === 'x') return close();
    if (k === 'now') return measure(true);
    if (k === 'curve') { const g = gw(), t = g && g.querySelector('[data-g]'); close(); if (t) { curveOnce = true; t.click(); } return; }
    if (S.busy) return;
    if (k === 'save') {
      const g = Number(box.querySelector('[data-sp="gb"]').value), r = box.querySelector('input[name="cbsp-on"]:checked'), lo = S.lim ? S.lim.min : 5, hi = S.lim ? S.lim.max : 500;
      if (!Number.isInteger(g) || g < lo || g > hi) { S.msg = `門檻要是 ${lo} 到 ${hi} 的整數`; return draw(); }
      const body = {}; if (!S.lim || g !== S.lim.low_free_gb) body.low_free_gb = g; if (r && (!S.lim || r.value !== S.lim.on_low)) body.on_low = r.value;
      if (!Object.keys(body).length) { S.msg = ERR.limits_unchanged; return draw(); }
      S.busy = true; S.msg = ''; draw(); const me = S;
      try { const x = await act('host_limits_set', body, '改空間門檻'); if (S !== me) return; if (x && x.nothing) S.msg = ERR[x.nothing] || ERR.limits_unchanged; else { S.lim = Object.assign({}, S.lim, body); S.msg = '存好了,這台和所有主機都照這個'; } } catch (x) { if (S === me) S.msg = why(x); }
      if (S === me) { S.busy = false; draw(); } return;
    }
    if (k === 'plan') {
      S.busy = true; S.scanning = true; S.planErr = ''; S.plan = null; S.pick = {}; S.msg = ''; draw(); const me = S;
      try { const p = await act('host_clean_plan', { host: 'local' }); if (S !== me) return; S.plan = p && typeof p === 'object' ? p : { rows: [] }; for (const x of (Array.isArray(S.plan.rows) ? S.plan.rows : [])) if (x && x.id && !x.in_use && !x.done && lv(x.level) <= 2) S.pick[String(x.id)] = true; }
      catch (x) { if (S === me) S.planErr = why(x); }
      if (S === me) { S.busy = false; S.scanning = false; draw(); } return;
    }
    if (k === 'clean') {
      const ids = Object.keys(S.pick).filter((id) => S.pick[id]); if (!ids.length) return;
      S.busy = true; S.msg = ''; S.planErr = ''; draw(); const me = S;
      try {
        const res = await act('clean_apply', { ids }, '把勾的項目搬進垃圾桶(7 天後才真的刪)'); if (S !== me) return;
        if (res && res.dry_run === true) S.msg = '這次是試跑:什麼都沒搬';
        else { const mv = Array.isArray(res && res.moved) ? res.moved : [], gone = new Set(mv.map((m) => String((m && m.id) || ''))), skn = Array.isArray(res && res.skipped) ? res.skipped.length : 0;
          S.plan.rows = (S.plan.rows || []).filter((x) => !gone.has(String(x.id))); for (const id of gone) delete S.pick[id];
          S.msg = `已搬進垃圾桶 ${mv.length} 項(${size(res && res.moved_bytes)}),空間要 7 天後才真的空出來` + (skn ? `;略過 ${skn} 項` : ''); }
      } catch (x) { if (S === me) S.msg = why(x); }
      if (S === me) { S.busy = false; draw(); }
    }
  }
  // 點「空間」格:攔在 chat-gauge13 的 document 捕獲之前(window 捕獲先到);「看最近 10 分鐘」那一次放過去
  addEventListener('click', (e) => {
    const t = e.target.closest && e.target.closest('.gw[data-w="disk"] [data-g]'); if (!t) { if (box && !box.contains(e.target) && !(e.target.closest && e.target.closest('#over,.ov'))) close(); return; }
    if (curveOnce) { curveOnce = false; return; }
    e.stopPropagation(); e.preventDefault(); open(t.closest('.gw') || t);
  }, true);
  addEventListener('keydown', (e) => { if (e.key === 'Escape' && box) { e.stopPropagation(); close(); } }, true);
  addEventListener('resize', () => { if (box && S) place(S.from); });
  window.__r40Space = { open, close, _st: () => S, _lv: lv, _size: size, _head: head };
})();
