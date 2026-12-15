// r40 左下「外掛」面板接真的外掛區(39ac5 12-15;9ad07 派 R40_TODO 另一半第 1 件 plug.list)
// r40b 的面板(LBP.plug):一句說明，每個外掛一列「名稱 · 開或關 · 帶來什麼」+ 右邊開關，底下「+ 找更多外掛」。
// 資料走舊版 ws.js 同一份(沿用它的流程與白話):
//   plugin_list → {state, plugins[] {name, version, on, runs, builtin, card, summary, problem, folder}, switches_readable}
//   plugin_set {name, on} → 改完的清單(只有這次配對的內建頁能改;不用指紋，同 ws.js)
//   marketplace_list → {state, plugins[] {name, version, supported, paid, summary}};marketplace_install {name} → 裝完的清單
// 外掛帶來的上方頁:AI 開發流程開著才有上方「專案」(shell.js 的 PLG proj.x;關掉時那一頁一起收)。
// 其他 r40b 範例外掛(排程、網站、檔案、備份、用量)後端沒有，照舊「這個功能還沒接上」。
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
  const BRINGS = { 'ai-dev-flow': { id: 'proj', say: '帶來:上方「專案」' } };
  const obj = (o) => (o && typeof o === 'object' && !Array.isArray(o) ? o : null);
  // 名稱與一句說明：卡上照中文挑(同 ws.js icPick 的順序),挑不到用原名 / 原句
  function pick(p, key) {
    const C = obj(p.card) || {}, A = obj(C.author) || {}, M = obj(A[key]) || {}, I = obj(obj(C.i18n) && C.i18n['zh-TW']) || {};
    const s = (x) => (typeof x === 'string' ? x.trim() : '');
    const t = s(M['zh-TW']) || s(I[key]) || s(M.en) || (key === 'title' ? s(C.name) || s(p.name) : s(p.summary));
    return key === 'summary' && SUM_ZH[t] ? SUM_ZH[t] : t;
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
    ST.loading = false; sync(); repaint();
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
  async function set(name, on) {
    if (ST.busy || !ST.act) return;
    ST.busy = name; ST.msg = ''; repaint();
    try { const r = await ST.act({ type: 'plugin_set', name, on }); if (r && r.state === 'ok' && Array.isArray(r.plugins)) ST.d = r; }
    catch (e) { ST.msg = why(e); }
    ST.busy = ''; sync(); repaint();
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

  const tg = (on, n, nm, off) => `<button type="button" class="tg" role="switch" aria-checked="${on}" aria-label="${esc(n)}" data-r40plg="${esc(nm)}" data-r40plgon="${on ? '0' : '1'}"${off ? ' disabled' : ''}></button>`;
  const it = (n, st, c, note, extra) => (typeof lbIt === 'function' ? lbIt(n, st, c, note, extra) : `<div class="it"><b>${esc(n)}</b><span class="st ${c}">${esc(st)}</span>${extra || ''}${note ? `<small>${esc(note)}</small>` : ''}</div>`);
  function row(p) {
    if (p.problem) return it(String(p.folder || '—'), p.problem === 'name_of_builtin' ? '與內建外掛同名，已停用' : '說明檔讀不懂', 'bad', '', '');
    const nm = String(p.name || ''), n = pick(p, 'title') || nm, on = p.on === true, runs = String(p.runs || ''), ok = runs === 'ok' || runs === 'builtin';
    const st = on ? (ok ? '開著' : RUNS[runs] || '不能跑') : '已關閉', c = on ? (ok ? 'ok' : 'bad') : 'dim';
    const note = [BRINGS[nm] ? BRINGS[nm].say : '', pick(p, 'summary')].filter(Boolean).join(' · ');
    const canSet = p.on !== null && ST.d.switches_readable !== false;
    return it(n + (p.builtin === true ? '(內建)' : ''), ST.busy === nm ? '改動中…' : st, c, note, canSet ? tg(on, n, nm, !!ST.busy) : '');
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
    let h = '<p class="demo">裝了哪些、開或關;關掉時它帶來的上方頁一起收</p>';
    if (ST.err) return h + `<p class="st bad">${esc(ST.err)}</p>`;
    if (ST.d.switches_readable === false) h += '<p class="st bad">開關檔讀不懂：所有外掛都當成關，這裡改不了</p>';
    h += ST.d.plugins.length ? ST.d.plugins.map(row).join('') : '<p class="dim">還沒有裝任何外掛</p>';
    if (ST.msg) h += `<p class="st bad" role="alert">${esc(ST.msg)}</p>`;
    h += ST.mktOpen ? mktHtml() : '<button type="button" class="add" data-r40mktopen>+ 找更多外掛</button>';
    return h;
  }
  function repaint() {
    const p = document.querySelector('#lbp.up');
    if (!p || p.getAttribute('aria-label') !== '外掛') return;
    const b = p.querySelector('.pb'), h = body();
    if (b && h != null && b.innerHTML !== h) b.innerHTML = h;
  }
  document.addEventListener('click', (e) => {
    const t = e.target.closest && e.target.closest('[data-r40plg],[data-r40mktopen],[data-r40mkt]');
    if (!t || !ST.d) return;
    e.preventDefault(); e.stopImmediatePropagation();
    if (t.hasAttribute('data-r40plg')) set(t.getAttribute('data-r40plg'), t.getAttribute('data-r40plgon') === '1');
    else if (t.hasAttribute('data-r40mktopen')) { ST.mktOpen = true; mktLoad(); }
    else install(t.getAttribute('data-r40mkt'));
  }, true);

  window.r40plug = {
    init(o) { ST.act = o.act; load(); setInterval(() => { if (!document.hidden && document.querySelector('#lbp.up[aria-label="外掛"]')) load(); }, 30000); },
    body, _st: ST, _sync: sync, _pick: pick, // ws-static 在 vm 裡實跑
  };
  if (window.__r40plugHook) window.__r40plugHook(); // shell.js 比這支先載完時,r40-data.js 留了這支等著
})();
