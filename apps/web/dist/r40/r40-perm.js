// r40 席位面板的「權限」頁接真的權限(b58db 12-15;9ad07 派工 R40_TODO perm.switch,r40 = r40b 100%)
// r40b 的頁(shell.js perm()):上面「常用」一排、下面「一般 / 高風險」每一項一個開關、「把現在這組存成常用」。shell.js(39ac5)不改:r40-data.js 把 perm 換成這裡的。
// aibd 的權限是「模板」(08de5 perm_apply.rs;ws.js ptSeatBox / ptApply / ptSave 已在用):
//   現在 = seat_perm_log {seat_id} 的 now(底 + 每一項開或關);重開後生效的 = pending
//   常用 = perm_template_list 的模板;按一個 = perm_template_apply {seat_id, tpl_uid, rev}(調高要本人驗證,走 r40owner;
//          調高調低都是再啟動這一位之後才生效 —— 照 aibd 回的寫,不說「已生效」);底跟這一位不同的模板不能套(要開一位新的)
//   把現在這組存成常用 = perm_template_add {name, base, items}(本人驗證)
//   一項一項開關:aibd 沒有(只能整個模板換)⇒ 開關照實畫現在的狀態,點下去說「這個功能還沒接上」(perm.item,no_backend)
//   r40b 的「主機設定」這一項 aibd 沒有 ⇒ 寫「—」
// 只重畫這個窗(#over 裡的 .box.sp.pm),不叫整頁重畫。
(function () {
  'use strict';
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const ST = { act: null, ver: null, get: null, tpl: null, log: {}, mode: {}, busy: false, msg: '', bad: false, naming: false, sw: null }; // sw = 正在換的那一項 {k, want, phase: 'finger' | 'send' | 'restart'}
  const has = (t) => { const v = ST.ver && ST.ver(), c = v && v.capabilities; return !!(c && Array.isArray(c.acts) && c.acts.includes(t)); };
  // aibd perm_tpl::ITEMS(11 項)與 r40b PI 的對照:r40b 多一項 hostadm(主機設定),aibd 沒有
  const AIBD = ['chat', 'code', 'own', 'cmd', 'persona', 'brain', 'any', 'anycmd', 'net', 'push', 'host'];
  const MODE = { safe: '討論研究', work: '沙盒開發', dgrs: '完全權限', host: '管理主機', site: '管理網站' };
  const GIVES = { safe: ['chat'], work: ['chat', 'code', 'own', 'cmd', 'brain'], dgrs: ['chat', 'code', 'own', 'cmd', 'brain', 'any', 'anycmd', 'net', 'push'] }; // ws.js PT_GIVES
  const WHY = { template_name: '名稱要 1–20 個字,不能跟四種模式同名', template_unknown: '這個模板已經不在了(可能別的分頁刪了)', template_changed: '這個模板剛被改過,已重新讀一次;請再看一下', template_name_taken: '名稱跟另一個模板重複',
    item_not_enforceable: '有幾項這一版還沒有,AIB 沒有套', seat_not_found: '找不到這一位', seat_archived: '這一位已封存', page_only: '只有這台內建的頁面能改權限',
    template_base_differs: '換底模式請開一位新的(模板的底跟這一位現在的不同)', template_more_than_given: '模板關了這一版還關不掉的項目', invalid_request: '送出的內容不對,請重新整理再試',
    dgrs_needs_switch: '這台的頁面不能開完全權限(沒有問你,也沒有改)', template_base: '管主機的這一位權限是固定的', mode_unknown: '這一位的模式讀不到,沒有改', seat_busy: '它正在做事,等這一輪做完再改(沒有改)',
    perm_changed: '權限剛被改過,已重新讀一次;請再看一下', request_used: '這個請求已經用過了,請再按一次', window_too_long: '確認窗的字太長,AIB 不送(沒有改)', owner_check_not_approved: '沒有通過本人驗證(沒有改)', stop_unconfirmed: '沒確認它停了,沒有改', internal: 'AIB 出錯了,沒有確定有沒有改;請重開這個窗看一下' };
  const RESTART = { restart_after_turn: '它這一輪做完才會再啟動', stop_unconfirmed: '沒確認它停了,請到它那格看一下', restart_failed: '再啟動沒成功,請按「再啟動」' };
  const code = (e) => String((e && ((e.body && e.body.error && e.body.error.code) || (e.body && e.body.reason) || e.code)) || '');
  const why = (e) => (window.r40owner && window.r40owner.said(e)) || WHY[code(e)] || code(e) || '連不上';
  // 套模板的回應(ws.js ptRes):沒有 done 欄;沒說就是「再啟動這一位之後才生效」
  function res(r) {
    const w = r ? Object.keys(RESTART).find((k) => r[k]) : '';
    if (r && r.unchanged) return '沒有變(權限跟現在一樣)';
    if (r && r.restarting) return 'AIB 正在再啟動這一位,啟動完才生效';
    if (r && r.pending_restart) return '驗證過了;再啟動這一位之後才生效' + (w ? '(' + RESTART[w] + ')' : '');
    return '再啟動這一位之後才生效';
  }
  const full = (c) => (window.R40_FULL && window.R40_FULL[c]) || '';
  const items = (o) => { const r = {}; for (const k of AIBD) r[k] = !!(o && o[k] === true); return r; };
  const same = (a, b) => AIBD.every((k) => !!a[k] === !!b[k]);

  async function load(sid) {
    const jobs = [];
    if (has('seat_perm_log')) jobs.push(ST.act({ type: 'seat_perm_log', seat_id: sid }).then((r) => { ST.log[sid] = { now: (r && r.now) || null, pending: (r && r.pending) || null }; }, (e) => { ST.log[sid] = { err: why(e) }; }));
    else ST.log[sid] = { err: '' };
    if (has('perm_template_list') && !ST.tpl) jobs.push(ST.act({ type: 'perm_template_list' }).then((r) => { ST.tpl = Array.isArray(r && r.templates) ? r.templates.filter((t) => t && typeof t.tpl_uid === 'string' && typeof t.name === 'string') : []; }, () => { ST.tpl = []; }));
    if (ST.get && !ST.mode[sid]) jobs.push(ST.get('/api/v1/seats?all=1').then((r) => { for (const s of (r && r.seats) || []) if (s && s.seat_id) ST.mode[s.seat_id] = String(s.mode || ''); }, () => {}));
    await Promise.all(jobs);
    paint();
  }
  /** 這一位現在的 {base, items, tpl_uid}:有 seat_perm_log 的 now 用它;沒有(用模式開的)照模式實際給的 */
  function nowOf(sid) {
    const L = ST.log[sid], n = L && L.now;
    if (n && n.items) return { base: String(n.base || ST.mode[sid] || ''), items: items(n.items), tpl: n.tpl_uid || '' };
    const m = (n && n.base) || ST.mode[sid] || ''; if (!GIVES[m]) return null;
    const it = {}; for (const k of AIBD) it[k] = GIVES[m].includes(k); return { base: m, items: it, tpl: '' };
  }

  function html(o) {
    const sid = full(o.code), L = ST.log[sid], N = sid ? nowOf(sid) : null, P = L && L.pending && L.pending.items ? items(L.pending.items) : null;
    const PI = typeof window.__r40PI !== 'undefined' ? window.__r40PI : [], RISK = window.__r40RISK || [];
    const sw = ([k, n, t]) => {
      const known = AIBD.includes(k), on = !!(N && known && N.items[k]), pend = P && known && !!P[k] !== on;
      // 開關照 aibd 讀到的「現在」畫(不先翻成想要的):送出中 / 等指紋 / 重新啟動中只寫在旁邊那格
      const w = ST.sw && ST.sw.sid === sid && ST.sw.k === k ? ST.sw : null;
      const em = !known ? '—' : w ? SWSAY[w.phase] : pend ? (P[k] ? '重開後打開' : '重開後關掉') : '';
      const live = known && canSw();
      return `<button class="sw" role="switch" aria-checked="${on}" data-r40pk="${k}"${live ? '' : ' data-todo="perm.item"'} ${k === 'chat' || !N || (live && (NOSW.includes(k) || ST.busy || !!ST.sw)) ? 'disabled' : ''}><span><b>${esc(n)}</b><small>${esc(t)}</small></span><em>${esc(em)}</em><svg viewBox="0 0 46 26" aria-hidden="true"><rect width="46" height="26" rx="13"/><circle cx="13" cy="13" r="10"/></svg></button>`;
    };
    const T = ST.tpl || [], canApply = has('perm_template_apply');
    const pms = !has('perm_template_list') ? `<p class="dim sm">用模板換權限:這一版 AIB 還沒有(要新版 AIB)</p>`
      : !ST.tpl ? '<p class="dim sm">讀取中…</p>'
        : T.length ? `<div class="pms">${T.map((t) => { const it = items(t.items), diff = N && t.base !== N.base, cur = !!(N && (N.tpl === t.tpl_uid || (t.base === N.base && same(it, N.items)))); const no = diff && !canSw(); return `<button data-r40ps="${esc(t.tpl_uid)}" aria-pressed="${cur}"${no || !canApply || ST.busy || ST.sw ? ' disabled' : ''}${no ? ` title="${esc(WHY.template_base_differs)}"` : ''}><b>${esc(t.name)}</b><small>底 ${esc(MODE[t.base] || t.base)}${no ? ' · 要開一位新的' : ''}</small></button>`; }).join('')}</div>`
          : '<p class="dim sm">還沒有常用的權限;下面「把現在這組存成常用」存一組</p>';
    const matched = N && T.some((t) => t.base === N.base && same(items(t.items), N.items));
    const save = !N || matched || !has('perm_template_add') ? '' : !ST.naming ? '<button class="link pmsv" data-r40pmsave>把現在這組存成常用</button>' : '<form class="pmf" data-r40pmf><input class="field" id="r40pmn" maxlength="20" placeholder="取個名字" aria-label="常用權限的名字"><button class="s">存起來</button></form>';
    const head = N ? `<p class="dim sm">現在:${esc(MODE[N.base] || N.base || '—')}${L && L.pending ? ' · 有一組再啟動後才生效' : ''}</p>` : `<p class="dim sm">${L ? (L.err ? '權限讀不到:' + esc(L.err) : '這一位的權限:這一版 AIB 還沒給') : '讀取中…'}</p>`;
    const msg = ST.msg ? `<p class="sm" role="status"${ST.bad ? ' data-st="color:var(--red)"' : ''}>${esc(ST.msg)}</p>` : '';
    return `<div class="ov"><div class="box sp pm" role="dialog" aria-modal="true" aria-labelledby="pmt" data-r40perm><header><div><h2 id="pmt">權限</h2><span class="dim sm">${esc(o.n)} · 席位 ${esc(o.code)}</span></div><div class="hb"><button class="s" data-pmback>‹ 返回</button><button class="s" data-a="closeov">關閉</button></div></header>`
      + `${head}<h3>常用</h3>${pms}${save}${msg}`
      + `<div class="sp2"><section><h3>一般</h3>${PI.filter((x) => !RISK.includes(x[0])).map(sw).join('')}</section><section class="rk"><h3>高風險 <span class="dim">打開要按指紋</span></h3>${PI.filter((x) => RISK.includes(x[0])).map(sw).join('')}<p class="dim sm">${canSw() ? '打開一項要本人驗證;關掉不用。都是重新啟動這一位之後才生效。' : '換權限要整組換(上面的常用);調高要本人驗證,調高調低都是再啟動這一位之後才生效。'}</p></section></div></div></div>`;
  }
  // 一項一項開關(r41 2;18992 seat_perm_set {seat_id, items(11 項全送), idem_key, ticket?},deny_unknown_fields,不送 base)
  //   aibd 自己挑模式:安全 < 沙盒 < 完全權限 裡最低、能給到每一項打開的那個;那個模式給的都會一起開(只有第二大腦能在模式裡關)。回的 items 才是這一位真的有的
  //   人格提案(persona)、連主機(host)沒有模式給 ⇒ 409 item_not_enforceable,開關畫灰;主機設定(hostadm)aibd 沒有 ⇒「—」
  //   afb95:調高只能從本人的頁面發起、確認句寫名字 + 五碼 +「從 X 到 Y」、取消 / 逾時 / 失敗開關照原樣、調低不用指紋也不能擋
  //   調高 = 202 + ticket(r40owner 照常跑;重送帶同一個 idem_key,r40owner 是同一個 body 再加 ticket)
  const SW_ACT = 'seat_perm_set';
  const canSw = () => has(SW_ACT);
  const NOSW = ['chat', 'persona', 'host'];
  const SWSAY = { send: '送出中…', finger: '等你按指紋', restart: '重新啟動中' };
  const idem = () => (window.crypto && crypto.randomUUID ? crypto.randomUUID() : 'r40pm-' + Date.now().toString(36) + Math.random().toString(16).slice(2));
  /** 這組 items 會落在哪個模式(照 aibd:最低、能給到每一項打開的;第二大腦不算) */
  const modeFor = (it) => ['safe', 'work', 'dgrs'].find((m) => AIBD.every((k) => k === 'brain' || !it[k] || GIVES[m].includes(k))) || '';
  /** seat_perm_set 的回應寫成一句(不說已生效,除非 aibd 說正在重開) */
  function swRes(r, raise) {
    if (r && r.unchanged) return '沒有變(權限跟現在一樣)';
    if (r && r.restarting) return '正在重新啟動這一位,對話會接回來';
    if (r && r.restart_failed) return '已改成新的權限,但重新啟動沒成功' + (r.why ? '(' + String(r.why) + ')' : '') + ';它停著,請按「開啟本席」';
    if (r && r.stopped && r.restart_asks_owner) return '已改成新的權限;它停下了,要你按「開啟本席」才會用新的權限回來';
    return (raise ? '驗證過了;' : '') + '再啟動這一位之後才生效';
  }
  async function send(sid, o, it, what, more) {
    const r = await window.r40owner.act(SW_ACT, { seat_id: sid, items: it, idem_key: idem() }, what, more);
    // 回的 items 是這一位真的有的:先照它畫，再讀一次 seat_perm_log
    if (r && r.items && typeof r.items === 'object') ST.log[sid] = Object.assign({}, ST.log[sid], { now: { base: String(r.mode || (ST.log[sid] && ST.log[sid].now && ST.log[sid].now.base) || ''), items: items(r.items) } });
    if (r && r.mode) ST.mode[sid] = String(r.mode);
    return r;
  }
  async function toggle(k) {
    const o = cur, sid = o && full(o.code), N = sid ? nowOf(sid) : null;
    if (!sid || !N || !AIBD.includes(k) || NOSW.includes(k) || ST.busy || ST.sw || !canSw()) return;
    const want = !N.items[k], name = ((window.__r40PI || []).find((x) => x[0] === k) || [k, k])[1];
    const it = Object.assign(items(N.items), { [k]: want }), to = modeFor(it), from = N.base;
    // 換模式時一起打開的那幾項照實寫
    const also = to && to !== from && GIVES[to] ? GIVES[to].filter((x) => x !== k && x !== 'brain' && !N.items[x]).map((x) => ((window.__r40PI || []).find((y) => y[0] === x) || [x, x])[1]) : [];
    ST.sw = { sid, k, want, phase: want ? 'finger' : 'send' }; ST.msg = ''; ST.bad = false; paint();
    const what = '把 ' + o.n + '(' + o.code + ')的「' + name + '」從' + (want ? '關到開' : '開到關') + (to && to !== from ? ':從 ' + (MODE[from] || from) + ' 到 ' + (MODE[to] || to) : '');
    const more = [['之後', '重新啟動這一位才生效']].concat(also.length ? [['一起打開', also.join('、')]] : []);
    try {
      const r = await send(sid, o, it, what, more);
      if (r && r.restarting) { ST.sw.phase = 'restart'; paint(); }
      ST.msg = (want ? '已打開「' : '已關掉「') + name + '」:' + swRes(r, want); ST.bad = !!(r && r.restart_failed);
    } catch (e) { ST.msg = (want ? '沒有打開「' : '沒有關掉「') + name + '」:' + why(e); ST.bad = true; }
    ST.sw = null; paint(); load(sid);
  }
  let cur = null;
  function paint() {
    const box = document.getElementById('over'), o = cur; if (!box || !o) return;
    if (box.innerHTML && !box.querySelector('[data-r40perm]')) return; // 別的窗(本人驗證)在上面時先不畫
    const b = box.querySelector('.box.sp'), top = b ? b.scrollTop : 0, h = html(o);
    if (b && box.innerHTML === h) return;
    box.innerHTML = h;
    const nb = box.querySelector('.box.sp'); if (nb) nb.scrollTop = top;
    if (ST.naming) { const i = document.getElementById('r40pmn'); if (i) i.focus(); } else { const k = box.querySelector('[data-pmback]'); if (k && !box.contains(document.activeElement)) k.focus({ preventScroll: true }); }
  }
  /** shell 的 perm() 換成這個:開這一位的權限頁 */
  function open() {
    const o = typeof S === 'object' && S && Array.isArray(S.open) ? S.open.find((x) => x.code === S.sp) : null; if (!o) return;
    if (cur !== o) { ST.msg = ''; ST.naming = false; }
    cur = o; const box = document.getElementById('over'); if (box) box.innerHTML = '';
    paint();
    const sid = full(o.code); if (sid) load(sid);
  }
  async function apply(uid) {
    const o = cur, sid = o && full(o.code), t = (ST.tpl || []).find((x) => x.tpl_uid === uid); if (!sid || !t || ST.busy) return;
    ST.busy = true; ST.msg = '送出中…'; ST.bad = false; paint();
    // 底不同的常用組:照 18992 改送 seat_perm_set {items}(調高一樣要指紋;存常用組時按過的不算)
    const N = nowOf(sid);
    if (N && t.base !== N.base && canSw()) {
      const it = items(t.items), to = modeFor(it);
      try { const r = await send(sid, o, it, '把常用「' + t.name + '」套到 ' + o.n + '(' + o.code + '):從 ' + (MODE[N.base] || N.base) + ' 到 ' + (MODE[to] || to || t.base), [['之後', '重新啟動這一位才生效']]); const up = ['safe', 'work', 'dgrs'].indexOf(to) > ['safe', 'work', 'dgrs'].indexOf(N.base); ST.msg = '已套用「' + t.name + '」:' + swRes(r, up); ST.bad = !!(r && r.restart_failed); }
      catch (e) { ST.msg = '沒有套用:' + why(e); ST.bad = true; }
      ST.busy = false; paint(); load(sid); return;
    }
    try { const r = await window.r40owner.act('perm_template_apply', { seat_id: sid, tpl_uid: t.tpl_uid, rev: t.rev }, '把「' + t.name + '」套到 ' + o.n); ST.msg = '已套用「' + t.name + '」:' + res(r); ST.bad = false; }
    catch (e) { ST.msg = '沒有套用:' + why(e); ST.bad = true; if (code(e) === 'template_changed' || code(e) === 'template_unknown') ST.tpl = null; }
    ST.busy = false; paint(); load(sid);
  }
  async function save(name) {
    const o = cur, sid = o && full(o.code), N = sid ? nowOf(sid) : null; if (!N || ST.busy) return;
    const nm = String(name || '').replace(/[\u0000-\u001f\u007f]/g, '').trim();
    if (!nm || Array.from(nm).length > 20 || Object.values(MODE).includes(nm) || Object.keys(MODE).includes(nm)) { ST.msg = WHY.template_name; ST.bad = true; return paint(); }
    ST.busy = true; ST.naming = false; ST.msg = ''; paint();
    try { await window.r40owner.act('perm_template_add', { name: nm, base: N.base, items: N.items }, '新增常用權限「' + nm + '」'); ST.msg = '已存成常用「' + nm + '」'; ST.bad = false; ST.tpl = null; }
    catch (e) { ST.msg = '沒有存:' + why(e); ST.bad = true; }
    ST.busy = false; paint(); load(sid);
  }
  document.addEventListener('click', (e) => {
    const t = e.target.closest && e.target.closest('[data-r40perm] [data-r40ps],[data-r40perm] [data-r40pmsave],[data-r40perm] [data-r40pk]:not([data-todo])');
    if (!t) return;
    e.preventDefault(); e.stopImmediatePropagation();
    if (t.disabled) return;
    if (t.hasAttribute('data-r40pk')) toggle(t.dataset.r40pk);
    else if (t.hasAttribute('data-r40pmsave')) { ST.naming = true; paint(); } else apply(t.dataset.r40ps);
  }, true);
  document.addEventListener('submit', (e) => { if (!(e.target.matches && e.target.matches('[data-r40pmf]'))) return; e.preventDefault(); e.stopImmediatePropagation(); const i = document.getElementById('r40pmn'); save(i ? i.value : ''); }, true);

  // 設定窗下排沒有「權限」(shell spBtns() 抄的是舊 ws.js 標頭的鈕,r40 的對話層沒有那排;39ac5 12-16 r41 2):自己補一顆，按了開這一位的權限頁
  function addBtn() {
    const box = document.getElementById('over'), spa = box && box.querySelector('.box.sp:not(.pm) .spa');
    if (!spa || spa.querySelector('[data-r40pmopen]') || [...spa.querySelectorAll('[data-spa]')].some((x) => /權限/.test(x.textContent))) return;
    spa.insertAdjacentHTML('afterbegin', '<button class="s" type="button" data-r40pmopen>權限</button>');
  }
  document.addEventListener('click', (e) => { const t = e.target.closest && e.target.closest('[data-r40pmopen]'); if (!t) return; e.preventDefault(); e.stopImmediatePropagation(); open(); }, true);
  let mo = null;
  let tries = 0;
  const watch = () => { const box = document.getElementById('over'); if (mo) return; if (!box) { if (++tries < 40 && typeof setTimeout === 'function') setTimeout(watch, 300); return; } mo = new MutationObserver(addBtn); mo.observe(box, { childList: true, subtree: true }); addBtn(); };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', watch); else watch();

  window.r40perm = {
    init(o) { ST.act = o.act; ST.get = o.get || null; ST.ver = typeof o.ver === 'function' ? o.ver : null; },
    open, _st: ST, _html: html, _toggle: toggle, _nowOf: nowOf, _res: res, _apply: apply, _save: save, // ws-static 在 vm 裡實跑
  };
  if (window.__r40permHook) window.__r40permHook();
})();
