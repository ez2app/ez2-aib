// r40 左下「功能 → SKILL」面板接技能清單與開關(b58db 12-15;9ad07 派工 q_a94dedd4112c7e7e,r40 = r40b 100%)
// r40b 的面板(side40.js LBP.skill):一句說明,每個技能一列 名稱 · 開關 · 一行說明(lbIt + lbTg 的 HTML 照搬),底下「+ 新增技能」。
// 資料走 ws.js Skill 頁同一份 skill_list({state, skills[] {name, description, kind, enabled_for, card}}):
//   kind linked / source_only 才有開關(skill_toggle,provider claude,要本人驗證,走 r40owner);local 等其他種類寫狀態不給開關(同 ws.js skState)
//   r40b 那句「每個技能給所有 AI 用」不照搬,寫實話(同 ws.js skTruth):aibd 說 capabilities.seat_plugins(18992 6b18f27661)= AIB 開的 AI 下次開或重開時也照做(名字 aib-user:<名>);
//   沒有 = 只有 AIB 外自己開的 Claude 會照做,AIB 開的 AI 還讀不到(6f5dc590a)
// 只重畫這一塊:開關 / 讀完清單只換 #lbp .pb 的內容,不叫 shell.js 的整頁重畫。
// skill_list 留一分鐘,左下面板和對話框的「/」(ws.js slLoad,在 chat.html 框裡)共用這一份:框裡叫 parent.r40skill.list()。
// shell.js(39ac5)不改:載入後由 r40-data.js 把 LBP.skill.body 換成這裡的 body;舊 aibd(沒有 skill_list)照 shell.js 原本那段(還沒接上)。
(function () {
  'use strict';
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const TTL = 60000;
  const ST = { act: null, ver: null, d: null, err: '', at: 0, p: null, busy: '', msg: '', bad: false };
  const one = (s) => String(s || '').split(/\r?\n/).map((x) => x.trim()).find(Boolean) || '';
  const str = (v) => (typeof v === 'string' && v.trim() ? v.trim() : '');
  const isOn = (x) => Array.isArray(x && x.enabled_for) && x.enabled_for.includes('claude');
  const canTog = (x) => x.kind === 'linked' || x.kind === 'source_only';
  // 卡片的標題 / 簡述可能是 {zh-TW: …, en: …} 或一個字串;頁面語系 → zh-TW → en → 第一個
  function pick(v) {
    if (typeof v === 'string') return v.trim();
    if (!v || typeof v !== 'object') return '';
    const lg = (document.documentElement && document.documentElement.lang) || 'zh-TW';
    for (const k of [lg, lg.split('-')[0], 'zh-TW', 'en']) { const t = v[k]; if (str(t)) return t.trim(); if (t && typeof t === 'object' && str(t.text)) return t.text.trim(); }
    for (const k in v) { const t = v[k]; if (str(t)) return t.trim(); if (t && typeof t === 'object' && str(t.text)) return t.text.trim(); }
    return '';
  }
  const seatsRead = () => { const v = ST.ver && ST.ver(); return !!(v && v.capabilities && v.capabilities.seat_plugins === true); };
  function truth(on, name) {
    const sp = seatsRead();
    if (on) return '你在 AIB 外自己開的 Claude 會照這份指令做;' + (sp ? 'AIB 開的 AI 下次開或重開時也會照做(名字顯示成 aib-user:' + name + ')' : 'AIB 開的 AI 目前還讀不到(正在接)');
    return '你在 AIB 外自己開的 Claude 不再讀這份指令' + (sp ? ';AIB 開的 AI 下次開或重開時也不再讀' : '') + '(它若是守門技能,守門也一起停)';
  }
  const card = (x) => (x && x.card && typeof x.card === 'object' && !Array.isArray(x.card) ? x.card : {});
  const WHY = { owner_check_unavailable: '這台現在叫不出本人驗證', page_only: '只有這台 AIB 的內建頁能改技能', skills_built_in_page_only: '只有這台 AIB 的內建頁能改技能', not_found: '找不到這個技能(可能被別處刪掉),重新讀', forbidden: '這個登入不能改技能' };
  const why = (e) => { const c = (e && ((e.body && e.body.reason) || e.code)) || ''; return (window.r40owner && window.r40owner.said(e)) || WHY[c] || c || '連不上'; };

  /** 讀 skill_list,一分鐘內給同一份(左下面板與「/」共用);force = 開關之後重讀 */
  function list(force) {
    if (!ST.act) return Promise.reject(Object.assign(new Error('no_act'), { code: 'no_act' }));
    if (ST.p) return ST.p;
    if (!force && ST.d && Date.now() - ST.at < TTL) return Promise.resolve(ST.d);
    ST.p = ST.act({ type: 'skill_list' }).then((r) => {
      ST.d = { state: String((r && r.state) || ''), list: Array.isArray(r && r.skills) ? r.skills.filter((x) => x && typeof x.name === 'string') : [] };
      ST.err = '';
      return ST.d;
    }, (e) => { const c = (e && e.code) || ''; ST.err = /unknown|not_found|HTTP 404/.test(c) ? 'old' : c || '連不上'; throw e; })
      .finally(() => { ST.p = null; ST.at = Date.now(); repaint(); });
    return ST.p;
  }

  function row(x, k) {
    const C = card(x), n = pick(C.title) || x.name, note = one(pick(C.summary)) || one(x.description);
    let ctl;
    if (canTog(x)) {
      const on = isOn(x), refused = !on && str(C.refused || x.refused);
      ctl = `<button type="button" class="tg" role="switch" aria-checked="${on}" aria-label="${esc(n)}" data-r40sktg="${k}"${ST.busy || refused ? ' disabled' : ''}${refused ? ' title="這份技能開頭有不准的設定,不能啟用"' : ''}></button>`;
    } else ctl = `<span class="st dim" title="${x.kind === 'local' ? '這個技能在共用倉外只有一份本機副本(不是 AIB 建的連結),這裡不開關它' : 'AIB 認不出這個位置是什麼,這裡不動它'}">${x.kind === 'local' ? '只有本機副本' : '這裡不動它'}</span>`;
    return `<div class="it"><b>${esc(n)}</b><span></span>${ctl}${note ? `<small>${esc(note)}</small>` : ''}</div>`;
  }
  /** 面板內容;舊 aibd(沒有 skill_list)回 null = 照 shell.js 原本那段 */
  function body() {
    if (!ST.act) return null;
    if (ST.err === 'old') return null;
    if (!ST.p && (!ST.d || Date.now() - ST.at >= TTL)) list().catch(() => {});
    const head = `<p class="demo">開了的技能:你在 AIB 外自己開的 Claude 會照著做;${seatsRead() ? 'AIB 開的 AI 下次開或重開時也會照做' : 'AIB 開的 AI 目前還讀不到(正在接)'}</p>`;
    const add = '<button type="button" class="add" data-todo="lb.skill.add">+ 新增技能</button>';
    const msg = ST.msg ? `<p class="demo${ST.bad ? ' bad' : ''}" role="status">${esc(ST.msg)}</p>` : '';
    if (!ST.d) return `${head}<p class="demo">${ST.err ? '技能清單讀不到(' + esc(ST.err) + ')' : '讀取中…'}</p>${add}`;
    const L = ST.d.list;
    ST.rows = L;
    const rows = L.length ? L.map(row).join('') : `<p class="demo">${ST.d.state === 'no_folder' ? '這台還沒有技能資料夾' : '還沒有技能'}</p>`;
    return `${head}${rows}${msg}${add}`;
  }
  // 面板開著才重畫面板內容(shell.js 的 #lbp .pb;跟「AI 登入」同一個重畫法)
  function repaint() {
    const p = document.querySelector('#lbp.up');
    if (!p || p.getAttribute('aria-label') !== 'SKILL') return;
    const b = p.querySelector('.pb'), h = body();
    if (b && h != null && b.innerHTML !== h) b.innerHTML = h;
  }
  async function tog(x) {
    if (!x || ST.busy || !canTog(x) || !window.r40owner) return;
    const on = !isOn(x), n = x.name;
    ST.busy = n; ST.msg = ''; repaint();
    try {
      const r = await window.r40owner.act('skill_toggle', { name: n, provider: 'claude', on }, (on ? '啟用技能 ' : '關閉技能 ') + n, [['', truth(on, n)]]);
      const cl = r && r.claude;
      ST.msg = (on ? '已啟用 ' : '已關閉 ') + n + (cl === 'not_ours' ? ';Claude 那邊不是 AIB 建的連結,沒動它' : cl === 'local_copy' ? ';Claude 那邊是舊的本機副本,沒動它' : cl === 'link_left' ? ';Claude 的啟用連結沒拿掉,要手動清' : '');
      ST.bad = false;
    } catch (e) { ST.msg = (on ? '沒啟用 ' : '沒關閉 ') + n + ':' + why(e); ST.bad = true; }
    ST.busy = '';
    list(true).catch(() => {});
    repaint();
  }
  document.addEventListener('click', (e) => {
    const t = e.target.closest && e.target.closest('[data-r40sktg]');
    if (!t) return;
    e.preventDefault(); e.stopImmediatePropagation();
    if (!t.disabled) tog((ST.rows || [])[+t.dataset.r40sktg]);
  }, true);

  window.r40skill = {
    init(o) { ST.act = o.act; ST.ver = typeof o.ver === 'function' ? o.ver : null; },
    body, list, _row: row, _tog: tog, _st: ST, // ws-static 在 vm 裡實跑
  };
  if (window.__r40skillHook) window.__r40skillHook(); // shell.js 比這支先載完時,r40-data.js 留了這支等著
})();
