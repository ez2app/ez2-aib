// r40 左下「外掛」面板接真的外掛區(39ac5 12-15;9ad07 派 R40_TODO 另一半第 1 件 plug.list)
// r40b 的面板(LBP.plug):一句說明，每個外掛一列「名稱 · 開或關 · 帶來什麼」+ 右邊開關，底下「+ 找更多外掛」。
// 資料走舊版 ws.js 同一份(沿用它的流程與白話):
//   plugin_list → {state, plugins[] {name, version, on, runs, builtin, card, summary, problem, folder}, switches_readable}
//   plugin_set {name, on} → 改完的清單(只有這次配對的內建頁能改;不用指紋，同 ws.js)
//   marketplace_list → {state, plugins[] {name, version, supported, paid, summary}};marketplace_install {name} → 裝完的清單
// 外掛帶來的分頁:AI 開發流程開著才有左欄「專案」的開發流程(shell.js 的 PLG proj.x)。上方「專案」不跟著收(39ac5 12-16 S40:進度樹的專案外掛關著也有)。
// AIB 排程(aib-schedule)開著才有左欄和上方的「排程」(r40-sched.js)。
// 其他 r40b 範例外掛(網站、檔案、備份、用量)後端沒有，照舊「這個功能還沒接上」。
// shell.js 不改:載入後由 r40-data.js 把 LBP.plug.body 換成這裡的 body。舊 aibd(沒有 plugin_list)照原本那段。
(function () {
  'use strict';
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const ST = { act: null, has: null, d: null, err: '', busy: '', msg: '', mkt: null, mktOpen: false, mktBusy: '', loading: false };
  // 同 ws.js PLG_RUNS / PLG_ERR / MKT_ERR 的白話
  const RUNS = {
    ok: '開著', builtin: '開著', off: '已關閉', paid_not_checked: '付費外掛:這一版還不會讀授權', no_such_command: '說明檔沒有這個指令', no_command: '說明檔沒有指令',
    no_sum: '說明檔沒有登記執行檔的雜湊', missing: '執行檔不在', outside: '執行檔不在外掛自己的資料夾裡', not_a_file: '執行檔不是一般檔案',
    sum_differs: '執行檔和安裝時登記的不一樣，不會執行', switches_unread: '開關檔讀不懂，所以全部當成關',
  };
  const ERR = {
    page_only: '只有這台 AIB 的內建頁能開關或安裝外掛', no_such_plugin: '沒有這個外掛', bad_plugin_set: '送出的內容不對', switch_not_written: '開關檔寫不進去(或讀不懂),沒有改動',
    plugins_unreadable: '外掛區讀不到', marketplace_unreachable: '連不上官方外掛目錄', marketplace_bad_catalog: '外掛目錄格式不對', bad_marketplace_install: '送出的安裝內容不對',
    unsupported_target: '這個系統目前沒有提供對應執行檔', download_failed: '下載外掛檔案失敗', install_failed: 'SHA256 校驗失敗或寫入失敗，沒有安裝',
  };
  // 外掛帶來的上方頁(shell.js PLG 的 id)
  const BRINGS = { 'ai-dev-flow': { id: 'proj', say: '帶來:左欄「專案」的開發流程' }, 'aib-schedule': { id: 'sched', say: '帶來:左欄和上方的「排程」' } };
  const obj = (o) => (o && typeof o === 'object' && !Array.isArray(o) ? o : null);
  // 名稱與一句說明：卡上照這一框的語言挑(aibd 的內建外掛四語都給:card.author.title / summary 的 zh-TW / en / ja / ko),
  //   沒有這一語再照中文挑(同 ws.js icPick 的順序),挑不到用原名 / 原句。39ac5 12-17 r42:原本一律挑中文,en / ja 下外掛名與說明是中文
  const lgOf = () => { const l = String(document.documentElement.lang || '').toLowerCase(); return /^ja/.test(l) ? 'ja' : /^ko/.test(l) ? 'ko' : /^en/.test(l) ? 'en' : 'zh-TW'; };
  function pick(p, key) {
    const lg = lgOf(), C = obj(p.card) || {}, A = obj(C.author) || {}, M = obj(A[key]) || {}, Ii = obj(C.i18n) || {}, I = obj(Ii[lg]) || {}, Z = obj(Ii['zh-TW']) || {};
    const s = (x) => (typeof x === 'string' ? x.trim() : '');
    const t = s(M[lg]) || s(I[key]) || s(M['zh-TW']) || s(Z[key]) || s(M.en) || (key === 'title' ? s(C.name) || s(p.name) : s(p.summary));
    return key === 'summary' && lg === 'zh-TW' && SUM_ZH[t] ? SUM_ZH[t] : t;
  }
  // 卡上沒有中文說明的那幾句(同 ws.js PLG_SUM_ZH)
  const SUM_ZH = { 'Skip what need not run again, stop what is sure to fail, and keep the book of what that saved.': '略過不必重跑的檢查、提早擋下必敗步驟，並記錄省下的時間。' };
  const why = (e) => { const c = (e && e.code) || ''; return ERR[c] || (c ? '沒成功:' + c : '連不上 AIB'); };
  const old = (e) => /unknown|not_found|HTTP 404/.test((e && e.code) || '');

  async function load() {
    if (ST.loading || !ST.act) return;
    ST.loading = true;
    try { const r = await ST.act({ type: 'plugin_list' }); ST.has = true; ST.d = r && r.state === 'ok' && Array.isArray(r.plugins) ? r : null; ST.err = ST.d ? '' : '外掛區讀不到'; }
    catch (e) { if (old(e)) ST.has = false; else { ST.has = true; ST.err = why(e); } }
    if (ST.has) await Promise.all(PS_IDS.map(psLoad));
    ST.loading = false; sync(); repaint(); cardFix();
  }
  // 外掛開關 → 上方頁:AI 開發流程關著就收起上方「專案」(只在真的變了才重畫外框)
  function sync() {
    if (!ST.d || typeof PLG === 'undefined' || !Array.isArray(PLG)) return;
    let changed = false;
    for (const [nm, b] of Object.entries(BRINGS)) {
      const p = ST.d.plugins.find((x) => x && x.name === nm), on = !!(p && p.on === true && (p.runs === 'ok' || p.runs === 'builtin'));
      const g = PLG.find((x) => x.id === b.id); if (!g) continue;
      const x = on ? 0 : 1; if ((g.x || 0) !== x) { g.x = x; changed = true; }
    }
    if (changed && typeof draw === 'function') draw();
  }
  /* ---------- 第一方外掛的設定(18992 plugin_settings 215bcb4438;9ad07:設定格放在外掛頁那一列底下) ----------
     讀 plugin_settings_get {id} → {revision, values, fields:[{key, type, min, max, default, enum, max_len}]};改 plugin_settings_set {id, expected_revision, patch},只送改了的格;
     409 revision_conflict ⇒ 重讀、請人再按一次;舊 aibd 不認得 ⇒ 不畫這一塊。改好了叫頭像角標的外框重掛那個外掛(r40badge.reload)。 */
  const PS_IDS = ['stuck-alert'];
  const PS_NAME = { 'stuck-alert': '卡住提醒(內建)' };
  const PS_LABEL = { 'stuck-alert': { minutes: '幾分鐘沒有輸出、或等別席回覆多久,算卡住(分鐘)', auto_remind: '卡住時自動送提醒(aibd 每分鐘判斷,頁面沒開也會送)', remind_text: '提醒內容(你自己寫)', remind_times: '每次卡住最多送幾次' } };
  const PS_SAY = { 'stuck-alert': '頭像右上角的小標:開不起來、撞到額度上限馬上亮;在做卻太久沒有輸出、等別席回覆太久,過了這個分鐘數才亮。打開自動提醒後,aibd 會送你寫的提醒:席正在忙就排隊、等這一輪結束才收到,不打斷;bot 席是信寄出這麼久還沒回就送。' };
  const PS_ERR = {
    bad_plugin_setting: '這個值不收', revision_conflict: '設定剛被別處改過,已重讀,請再按一次', store_unreadable: '設定檔讀不到,沒有改動', page_only: '只有這台 AIB 的內建頁能改外掛設定',
    plugin_settings_too_big: '設定太大,沒有改動', owner_check_not_built: '這個值要本人確認,這一版還不能改',
  };
  ST.ps = {};
  const psOld = (e) => /unknown_act|HTTP 404|not_wired/.test((e && e.code) || '');
  async function psLoad(id) {
    const P = ST.ps[id] || (ST.ps[id] = {});
    try {
      const r = await ST.act({ type: 'plugin_settings_get', id });
      if (!r || typeof r.values !== 'object' || !Array.isArray(r.fields) || !Number.isInteger(r.revision)) throw Object.assign(new Error('odd'), { code: 'odd' });
      P.d = r; P.err = ''; P.none = false;
    } catch (e) { P.d = null; P.none = psOld(e); P.err = P.none ? '' : PS_ERR[e && e.code] || '讀不到設定'; }
  }
  const psOk = (f, v) => {
    if (f.type === 'int') return Number.isInteger(v) && (f.min == null || v >= f.min) && (f.max == null || v <= f.max);
    if (f.type === 'number') return typeof v === 'number' && Number.isFinite(v) && (f.min == null || v >= f.min) && (f.max == null || v <= f.max);
    if (f.type === 'bool') return typeof v === 'boolean';
    if (f.type === 'enum') return Array.isArray(f.enum) && f.enum.includes(v);
    if (f.type === 'string') return typeof v === 'string' && (!f.max_len || [...v].length <= f.max_len);
    return false;
  };
  const range = (f) => (f.type === 'int' || f.type === 'number') && f.min != null && f.max != null ? `(${f.min}–${f.max})` : '';
  function psField(id, f, v) {
    const lab = (PS_LABEL[id] && PS_LABEL[id][f.key]) || f.key, a = `data-r40psk="${esc(f.key)}" data-r40psid="${esc(id)}"`;
    let inp = '';
    if (f.type === 'int' || f.type === 'number') inp = `<input type="number" ${a} value="${esc(v)}"${f.min != null ? ` min="${esc(f.min)}"` : ''}${f.max != null ? ` max="${esc(f.max)}"` : ''} step="${f.type === 'int' ? 1 : 'any'}" aria-label="${esc(lab)}">`;
    else if (f.type === 'bool') inp = `<input type="checkbox" ${a}${v === true ? ' checked' : ''} aria-label="${esc(lab)}">`;
    else if (f.type === 'enum') inp = `<select ${a} aria-label="${esc(lab)}">${(f.enum || []).map((o) => `<option${o === v ? ' selected' : ''}>${esc(o)}</option>`).join('')}</select>`;
    else inp = `<input type="text" ${a} value="${esc(v)}"${f.max_len ? ` maxlength="${esc(f.max_len)}"` : ''} aria-label="${esc(lab)}">`;
    return `<label class="r40psf"><span>${esc(lab)}${esc(range(f))}</span>${inp}<small class="dim">預設 ${esc(f.default)}</small></label>`;
  }
  function psHtml(id) {
    const P = ST.ps[id]; if (!P || P.none || (!P.d && !P.err)) return '';
    const head = `<b>${esc(PS_NAME[id] || id)} 的設定</b>${PS_SAY[id] ? `<small class="dim">${esc(PS_SAY[id])}</small>` : ''}`;
    if (!P.d) return `<div class="r40ps">${head}<p class="st bad">${esc(P.err)}</p></div>`;
    const F = P.d.fields.filter((f) => f && f.key);
    return `<div class="r40ps" data-r40ps="${esc(id)}">${head}${F.map((f) => psField(id, f, P.d.values[f.key])).join('')}`
      + `<div class="r40psb"><button type="button" class="add" data-r40psgo="${esc(id)}"${P.busy ? ' disabled' : ''}>${P.busy ? '改動中…' : '改好了'}</button><button type="button" class="add" data-r40psdef="${esc(id)}"${P.busy ? ' disabled' : ''}>回到預設</button></div>`
      + `${P.msg ? `<p class="st ${P.msg.bad ? 'bad' : 'ok'}" role="${P.msg.bad ? 'alert' : 'status'}">${esc(P.msg.text)}</p>` : ''}</div>`;
  }
  // 只送改了的格;值不對就不送(照 fields 的型別與範圍);def = 全部回到預設(patch 給 null)
  async function psSave(id, def) {
    const P = ST.ps[id]; if (!P || !P.d || P.busy || !ST.act) return;
    const patch = {};
    for (const f of P.d.fields) {
      if (def) { patch[f.key] = null; continue; }
      const el = document.querySelector(`[data-r40psid="${CSS.escape(id)}"][data-r40psk="${CSS.escape(f.key)}"]`); if (!el) continue;
      const v = f.type === 'bool' ? !!el.checked : f.type === 'int' ? (el.value.trim() === '' ? NaN : Number(el.value)) : f.type === 'number' ? Number(el.value) : String(el.value);
      if (!psOk(f, v)) { P.msg = { bad: true, text: `「${(PS_LABEL[id] && PS_LABEL[id][f.key]) || f.key}」要是${range(f) || '合用的值'}` }; return repaint(); }
      if (v !== P.d.values[f.key]) patch[f.key] = v;
    }
    if (!Object.keys(patch).length) { P.msg = { bad: false, text: '跟原本一樣,沒有改' }; return repaint(); }
    P.busy = true; P.msg = null; repaint();
    try {
      const r = await ST.act({ type: 'plugin_settings_set', id, expected_revision: P.d.revision, patch });
      P.d = Object.assign({}, P.d, { revision: r.revision, values: r.values || P.d.values }); P.msg = { bad: false, text: def ? '回到預設了' : '改好了' };
      if (window.r40badge && window.r40badge.reload) window.r40badge.reload(id);
    } catch (e) {
      const c = (e && e.code) || ''; P.msg = { bad: true, text: PS_ERR[c] || '沒改成:' + (c || '連不上') };
      if (c === 'revision_conflict') await psLoad(id);
    }
    P.busy = false; repaint();
  }

  // 主機列(r40-slots.js)在對話框那一框(chat.html iframe),不在外框:自己這框 + 同源的 iframe 都找(測試機 r42pre 實走：外框沒有 __r40Slots)
  const slotsAll = () => { const L = []; const add = (w) => { try { const S = w && w.__r40Slots; if (S && typeof S.pluginChanged === 'function' && !L.includes(S)) L.push(S); } catch (e) { /* 跨源的框讀不到就算了 */ } }; add(window); for (const f of document.querySelectorAll('iframe')) add(f.contentWindow); return L; };
  async function set(name, on) {
    if (ST.busy || !ST.act) return;
    ST.busy = name; ST.msg = ''; repaint();
    try {
      const r = await ST.act({ type: 'plugin_set', name, on }); if (r && r.state === 'ok' && Array.isArray(r.plugins)) ST.d = r;
      // 主機列等插槽馬上跟著開 / 關(r40-slots.js),不等它下一輪自己讀到
      if (r && r.state === 'ok') slotsAll().forEach((SL) => { try { SL.pluginChanged(name, on); } catch (e) { /* 一框壞了不連累別的 */ } });
    }
    catch (e) { ST.msg = why(e); }
    ST.busy = ''; sync(); repaint();
    if (name === 'aib-schedule' && window.r40sched) window.r40sched.load(); // 分頁、上方的數字、這一列的「還留著 n 個」
  }
  async function mktLoad() {
    if (!ST.act || (ST.mkt && ST.mkt.loading)) return;
    ST.mkt = { loading: true }; repaint();
    try { const r = await ST.act({ type: 'marketplace_list' }); ST.mkt = r && r.state === 'ok' && Array.isArray(r.plugins) ? { r } : { err: '外掛目錄讀不到' }; }
    catch (e) { ST.mkt = old(e) ? { none: true } : { err: why(e) }; }
    repaint();
  }
  async function install(name) {
    if (ST.mktBusy || !ST.act) return;
    ST.mktBusy = name; ST.msg = ''; repaint();
    try { const r = await ST.act({ type: 'marketplace_install', name }); if (r && r.state === 'ok' && Array.isArray(r.plugins)) ST.d = r; else await load(); }
    catch (e) { ST.msg = why(e); }
    ST.mktBusy = ''; sync(); repaint();
  }

  /* ---------- 外掛自己的一格(slot "card";第一方，先給第二大腦庫 aib-brain-lib 用;b58db 12-16,9ad07 #13) ----------
     外掛 reg({id, slot: 'card', permissions: {acts}, mount(el, ctx)});外掛清單裡那一列開著(而且跑得起來)時，底下放一格給它，mount 回傳 unmount。
     ctx 只有 lang / visible / act(只准宣告過的;要本人確認的走 r40owner 的確認窗)/ said(錯誤 → 一句)。
     格子只建一次：外框或這支重畫面板時，用 MutationObserver 把佔位換回同一個格子(不重掛，掃到一半的進度不會斷);外掛關了才 unmount。 */
  const CARD = new Map(); // id → {d, el, off, ctx}
  const cardCtx = (d) => {
    const perm = d.permissions && Array.isArray(d.permissions.acts) ? d.permissions.acts.slice() : []; let dead = false;
    const no = (c) => Promise.reject(Object.assign(new Error(c), { code: c }));
    return {
      get lang() { return document.documentElement.lang || 'zh-TW'; },
      get visible() { return !dead && !document.hidden; },
      act(type, body) { if (dead) return no('unmounted'); if (!perm.includes(type)) return no('not_permitted'); if (!window.r40owner) return no('not_wired'); return window.r40owner.act(type, body || {}, '', [['外掛', d.title || d.id]]); },
      said(e) { return (window.r40owner && window.r40owner.said(e)) || ''; },
      _kill() { dead = true; },
    };
  };
  const cardOn = (nm) => !!(ST.d && ST.d.plugins.some((p) => p && p.name === nm && p.on === true && (p.runs === 'ok' || p.runs === 'builtin')));
  function cardEl(id) {
    const c = CARD.get(id); if (!c) return null; if (c.el) return c.el;
    const el = document.createElement('div'); el.className = 'pcard'; el.dataset.r40card = id;
    const ctx = cardCtx(c.d); let off = null;
    try { off = c.d.mount(el, ctx); } catch (e) { off = null; }
    if (typeof off !== 'function') { ctx._kill(); return null; } // 掛不起來 ⇒ 這一格不出現
    Object.assign(c, { el, off, ctx }); return el;
  }
  function cardDrop(id) { const c = CARD.get(id); if (!c || !c.el) return; try { c.off(); } catch (e) { /* 照收 */ } c.ctx._kill(); c.el.remove(); c.el = c.off = c.ctx = null; }
  function cardFix() {
    for (const s of document.querySelectorAll('[data-r40cardslot]')) { const e = cardEl(s.getAttribute('data-r40cardslot')); if (e) s.replaceWith(e); else s.remove(); }
    for (const id of CARD.keys()) if (!cardOn(id)) cardDrop(id);
  }
  new MutationObserver(() => { if (document.querySelector('[data-r40cardslot]')) cardFix(); }).observe(document.documentElement, { childList: true, subtree: true });
  function cardReg(d) { if (!d || !d.id || d.slot !== 'card' || typeof d.mount !== 'function' || CARD.has(d.id)) return; CARD.set(d.id, { d, el: null, off: null, ctx: null }); repaint(); }
  window.__r40Card = { reg: cardReg };
  { const bs = document.createElement('script'); bs.src = 'widgets/aib-brain-lib/aib-brain-lib.js'; document.head.append(bs);
    const bc = document.createElement('link'); bc.rel = 'stylesheet'; bc.href = 'widgets/aib-brain-lib/aib-brain-lib.css'; document.head.append(bc); }
  // BOT 串接(duet-mailbox;共用核心計畫第 12 節，第 4 批):上方共用設定、下方品牌分頁
  { const bs = document.createElement('script'); bs.src = 'widgets/bot-connect/bot-connect.js'; document.head.append(bs);
    const bc = document.createElement('link'); bc.rel = 'stylesheet'; bc.href = 'widgets/bot-connect/bot-connect.css'; document.head.append(bc); }

  const tg = (on, n, nm, off) => `<button type="button" class="tg" role="switch" aria-checked="${on}" aria-label="${esc(n)}" data-r40plg="${esc(nm)}" data-r40plgon="${on ? '0' : '1'}"${off ? ' disabled' : ''}></button>`;
  const it = (n, st, c, note, extra) => (typeof lbIt === 'function' ? lbIt(n, st, c, note, extra) : `<div class="it"><b>${esc(n)}</b><span class="st ${c}">${esc(st)}</span>${extra || ''}${note ? `<small>${esc(note)}</small>` : ''}</div>`);
  function row(p) {
    if (p.problem) return it(String(p.folder || '—'), p.problem === 'name_of_builtin' ? '與內建外掛同名，已停用' : '說明檔讀不懂', 'bad', '', '');
    const nm = String(p.name || ''), n = pick(p, 'title') || nm, on = p.on === true, runs = String(p.runs || ''), ok = runs === 'ok' || runs === 'builtin';
    const st = on ? (ok ? '開著' : RUNS[runs] || '不能跑') : '已關閉', c = on ? (ok ? 'ok' : 'bad') : 'dim';
    // 「帶來…」先自己換(說明已照語言挑,整句不會在 r40-i18n 表裡;「 · 」串起來的第一段 r40-i18n 當名字照留)
    const say = BRINGS[nm] ? (window.r40i18n && typeof window.r40i18n.t === 'function' ? window.r40i18n.t(BRINGS[nm].say) : BRINGS[nm].say) : '';
    const note = [say, pick(p, 'summary')].filter(Boolean).join(' · ');
    const canSet = p.on !== null && ST.d.switches_readable !== false;
    return it(n + (p.builtin === true ? '(內建)' : ''), ST.busy === nm ? '改動中…' : st, c, note, canSet ? tg(on, n, nm, !!ST.busy) : '')
      + (nm === 'aib-schedule' && !on && window.r40sched && window.r40sched.kept ? window.r40sched.kept() : '')
      + (CARD.has(nm) && cardOn(nm) ? `<div data-r40cardslot="${esc(nm)}"></div>` : ''); // 外掛自己的一格(上面 slot card)
  }
  function mktHtml() {
    const M = ST.mkt; if (!ST.mktOpen || !M) return '';
    if (M.loading) return '<p class="dim">讀官方外掛目錄中…</p>';
    if (M.none) return `<p class="dim">${r40data.todo('plug.more')} 找更多外掛:這個功能還沒接上</p>`;
    if (M.err) return `<p class="st bad">${esc(M.err)}</p>`;
    const have = new Map(ST.d.plugins.filter((p) => p && p.name).map((p) => [String(p.name), String(p.version || '')]));
    const L = M.r.plugins.filter((p) => p && p.name);
    if (!L.length) return '<p class="dim">目前沒有可安裝的外掛</p>';
    return L.map((p) => {
      const nm = String(p.name), ver = String(p.version || ''), cur = have.get(nm);
      const st = cur === ver ? '已裝 ' + ver : cur ? `有新版 ${ver}(現在 ${cur})` : p.supported ? '可安裝 ' + ver : '這個系統還不能用';
      const btn = p.supported && cur !== ver ? `<button type="button" class="add" data-r40mkt="${esc(nm)}"${ST.mktBusy ? ' disabled' : ''}>${ST.mktBusy === nm ? '安裝中…' : cur ? '更新' : '安裝'}</button>` : '';
      return it(pick(p, 'title') || nm, st, cur === ver ? 'ok' : 'dim', pick(p, 'summary') + (p.paid ? ' · 付費' : ''), btn);
    }).join('');
  }
  // null = 用 shell.js 原本那段(舊 aibd 沒有 plugin_list)
  function body() {
    if (ST.has === false) return null;
    if (!ST.d && !ST.err) return '<p class="dim">讀取中…</p>';
    if (window.r40four) return window.r40four.plug(); // 新的畫面(r40-four.js);沒載到就照下面這樣畫
    let h = '<p class="demo">裝了哪些、開或關;關掉時它帶來的上方頁一起收</p>';
    if (ST.err) return h + `<p class="st bad">${esc(ST.err)}</p>`;
    if (ST.d.switches_readable === false) h += '<p class="st bad">開關檔讀不懂：所有外掛都當成關，這裡改不了</p>';
    h += ST.d.plugins.length ? ST.d.plugins.map(row).join('') : '<p class="dim">還沒有裝任何外掛</p>';
    h += PS_IDS.map(psHtml).join(''); // 第一方外掛(插槽寫死在頁面裡,外掛清單沒有這一列)的設定格
    if (ST.msg) h += `<p class="st bad" role="alert">${esc(ST.msg)}</p>`;
    h += ST.mktOpen ? mktHtml() : '<button type="button" class="add" data-r40mktopen>+ 找更多外掛</button>';
    return h;
  }
  // 哪一格開著(9ad07 12-17 r41 修):不能只比 aria-label,r40-i18n 換語系會把它換成 en / ja / ko,比不到就不重畫
  //   左下那格 #lbp 看 shell.js 的 LBC;整頁 .lbfull 沒有記哪一格，就收中文原字或四語表(r40i18n._T)裡它的譯字
  const lbIs = (p, k = 'plug', zh = '外掛') => { if (!p) return false; if (p.id === 'lbp' && typeof LBC !== 'undefined') return LBC === k; const l = p.getAttribute('aria-label'), T = window.r40i18n && window.r40i18n._T && window.r40i18n._T[zh]; return l === zh || (Array.isArray(T) && T.includes(l)); }; // eslint-disable-line no-undef
  const lbOpenEl = () => [...document.querySelectorAll('#lbp.up, .lbfull')].find((p) => lbIs(p)) || null;
  function repaint() {
    const p = document.querySelector('#lbp.up');
    if (!p || !lbIs(p)) return;
    const b = p.querySelector('.pb'), h = body();
    if (b && h != null && b.__h !== h) { if (window.r40four) window.r40four.swap(b, h); else b.innerHTML = h; b.__h = h; } // 比上次畫的字，不比 innerHTML(裡面掛著外掛的格子，永遠不一樣)
    cardFix();
  }
  // 換語言時重畫(名字與說明照新的語言挑;r40-i18n 只換表裡有的中文，不會把 aibd 給的英文換成日文)
  if (typeof MutationObserver === 'function') new MutationObserver(() => repaint()).observe(document.documentElement, { attributes: true, attributeFilter: ['lang'] });
  document.addEventListener('click', (e) => {
    const ps = e.target.closest && e.target.closest('[data-r40psgo],[data-r40psdef]');
    if (ps) { e.preventDefault(); e.stopImmediatePropagation(); if (ps.hasAttribute('data-r40psgo')) psSave(ps.getAttribute('data-r40psgo'), false); else psSave(ps.getAttribute('data-r40psdef'), true); return; }
    const t = e.target.closest && e.target.closest('[data-r40plg],[data-r40mktopen],[data-r40mkt]');
    if (!t || !ST.d) return;
    e.preventDefault(); e.stopImmediatePropagation();
    if (t.hasAttribute('data-r40plg')) set(t.getAttribute('data-r40plg'), t.getAttribute('data-r40plgon') === '1');
    else if (t.hasAttribute('data-r40mktopen')) { ST.mktOpen = true; mktLoad(); }
    else install(t.getAttribute('data-r40mkt'));
  }, true);

  window.r40plug = { _lbIs: lbIs, _repaint: repaint,
    init(o) { ST.act = o.act; load(); setInterval(() => { if (!document.hidden && lbIs(document.querySelector('#lbp.up'))) load(); }, 30000); },
    body, _load: load, _runs: RUNS, _cardIn: (nm) => CARD.has(nm) && cardOn(nm), _psAll: () => PS_IDS.map(psHtml).join(''), _mktLoad: mktLoad, _install: install, // r40-four.js 用
    _st: ST, _sync: sync, _pick: pick, _psLoad: psLoad, _psSave: psSave, _psHtml: psHtml, _card: CARD, _cardFix: cardFix, // ws-static 在 vm 裡實跑
  };
  if (window.__r40plugHook) window.__r40plugHook(); // shell.js 比這支先載完時,r40-data.js 留了這支等著
})();
