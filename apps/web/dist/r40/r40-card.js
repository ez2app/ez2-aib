// r40 LOGO 小卡 + 專案下面的 LOGO(uiux 2A、2B;Andy 12-22「專案下面有 LOGO」「只要有 LOGO 要 hover 看出席位，與可能要知道的大項目」)
//   小卡:名字、席位碼,下面最多五行:狀態、正在做、哪一家和模型、額度、權限。讀不到就寫「還不知道」,不猜、不寫成閒置。
//     外框(左欄、專案卡)和對話框(ws.js avcShow)用同一份 html(席位碼)。滑過 300 毫秒、鍵盤停上去、手機按住半秒;移開、捲動、Esc、按下去都收。
//     只用頁面已經讀到的;滑過才讀的只有帳號用量(r40-src.js 那一份快取)。不輪詢。「正在做」是 AI 自己寫的字:一律跳脫,不當成連結。
//   專案 LOGO:shell.js pjOf(專案) 的那幾位(和下一步自動勾好的是同一個函式),最近的在前,先放五個。點 LOGO = 下一步只先選那一位,再點一次 = 全部。
(function () {
  'use strict';
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  // 每句:繁中、英、日、韓(R22;語言看 <html lang>)
  const W = {
    st: ['狀態', 'Status', '状態', '상태'], doing: ['正在做', 'Doing', '作業中の内容', '하는 일'], ai: ['AI', 'AI', 'AI', 'AI'], quota: ['額度', 'Usage', '使用量', '사용량'], perm: ['權限', 'Permissions', '権限', '권한'],
    unk: ['還不知道', 'Not known yet', 'まだ分かりません', '아직 모름'], idle: ['沒有在做的事', 'Nothing right now', '作業なし', '하는 일 없음'], off: ['已關閉', 'Closed', '終了', '닫힘'], arch: ['已封存', 'Archived', 'アーカイブ済み', '보관됨'], on: ['開著', 'Open', '起動中', '열림'],
    safe: ['討論研究', 'Discuss', '相談', '상의'], work: ['沙盒開發', 'Develop (sandbox)', '開発(サンドボックス)', '개발(샌드박스)'], dgrs: ['完全權限', 'Full access', 'すべて許可', '전체 허용'], host: ['管理主機', 'Manage a host', 'ホスト管理', '호스트 관리'], site: ['管理網站', 'Manage a site', 'サイト管理', '사이트 관리'],
    only: ['只先選 {n}，{b}，席位 {c}', 'Preselect only {n}, {b}, seat {c}', '{n} だけを選ぶ、{b}、席 {c}', '{n}만 먼저 선택, {b}, 자리 {c}'], archd: ['{n}，{b}，席位 {c}，已封存，不能選', '{n}, {b}, seat {c}, archived, cannot be chosen', '{n}、{b}、席 {c}、アーカイブ済みで選べません', '{n}, {b}, 자리 {c}, 보관되어 선택할 수 없음'],
    picked: ['下一步只先選 {n}，再點一次 LOGO 就全部選', 'Next step preselects only {n}; press the logo again for everyone', '次の画面では {n} だけを選びます。もう一度ロゴを押すと全員', '다음 단계에서 {n}만 먼저 선택합니다. 로고를 다시 누르면 모두 선택'],
    none: ['還沒有 AI 做過', 'No AI has worked here yet', 'まだ AI の作業はありません', '아직 작업한 AI가 없습니다'], lost: ['現在讀不到是哪一家', 'Cannot read which brand right now', '今はどのブランドか読み取れません', '지금은 어느 브랜드인지 읽을 수 없습니다'],
    older: ['另有 {n} 個舊席位，沒有記是哪一家', '{n} older seats, brand not recorded', 'ほかに古い席が {n} 席あります(ブランドの記録なし)', '브랜드 기록이 없는 이전 자리 {n}개'], old: ['{n} 個舊席位，沒有記是哪一家', '{n} older seats, brand not recorded', '古い席が {n} 席あります(ブランドの記録なし)', '브랜드 기록이 없는 이전 자리 {n}개'],
    login: ['登入', 'Sign-in', 'ログイン', '로그인'], in: ['已登入', 'Signed in', 'ログイン済み', '로그인됨'], out: ['還沒登入', 'Not signed in', '未ログイン', '로그인 안 함'], seat: ['席位', 'Seat', '席', '자리'], noseat: ['還沒開', 'Not opened yet', 'まだ開いていません', '아직 안 열림'], will: ['會開什麼', 'What will open', '開くもの', '열리는 것'], willv: ['{n} 的新席位，{p}', 'A new seat for {n}, {p}', '{n} の新しい席、{p}', '{n}의 새 자리, {p}'],
    more: ['再看 {n} 位', 'Show {n} more', 'ほか {n} 人を表示', '{n}명 더 보기'], less: ['收起', 'Show fewer', 'たたむ', '접기'], made: ['{t} 建立', 'created {t}', '{t} に作成', '{t} 생성'],
  };
  const li = () => { const l = String((document.documentElement && document.documentElement.lang) || '').toLowerCase(); return l.startsWith('en') ? 1 : l.startsWith('ja') ? 2 : l.startsWith('ko') ? 3 : 0; };
  const w = (k, v) => { const s = W[k][li()]; return v ? s.replace(/\{(\w)\}/g, (m, x) => (x in v ? String(v[x]) : m)) : s; };
  const BRAND = { claude: 'Claude', codex: 'Codex', copilot: 'Copilot', grok: 'Grok', agy: 'Antigravity' };

  // ---------- 純函式(ws-static 在 vm 裡實跑) ----------
  /** 一席現在知道的 → 小卡的行 [{k, v, un 還不知道, raw 是 AI 或人寫的字}]。
   *  d = {arch, run: on/wait/ing/dirty/off/unk, stt 左欄寫的字(沒有 = 讀不到), now: {state, item} 或 null, brand, model 顯示名, mode, quota: 字或 ''} */
  function lines(d) {
    const un = (k) => ({ k, v: w('unk'), un: true }), out = [];
    out.push(d.arch ? { k: 'st', v: w('arch') } : d.run === 'off' ? { k: 'st', v: w('off') } : d.run === 'unk' ? un('st') : { k: 'st', v: d.stt || w('on') }); // 開著,但在做什麼還沒讀到:寫開著,不寫閒置
    const n = d.now && d.now.item ? d.now : null;
    out.push(d.arch || d.run === 'off' ? { k: 'doing', v: w('idle') } : n ? { k: 'doing', v: String(n.item).slice(0, 120), raw: true } : un('doing'));
    const b = BRAND[d.brand] || d.brand || '', m = String(d.model || '').replace(/\s*[((][^()()]*[))]\s*$/, ''); // 內部代號不寫;沒挑過模型又沒回報:只寫哪一家
    out.push(b || m ? { k: 'ai', v: m ? (m.toLowerCase().includes(b.toLowerCase()) ? m : b + ' ' + m) : b } : un('ai'));
    out.push(d.quota ? { k: 'quota', v: d.quota } : un('quota'));
    out.push(W[d.mode] && ['safe', 'work', 'dgrs', 'host', 'site'].includes(d.mode) ? { k: 'perm', v: w(d.mode) } : un('perm'));
    return out;
  }
  const cardHtml = (d) => `<div class="avc1"><b data-no-t>${esc(d.name)}</b>${d.code && d.code !== d.name ? `<code>${esc(d.code)}</code>` : ''}</div><dl class="avc3">${lines(d).map((x) => `<dt>${esc(w(x.k))}</dt><dd${x.un ? ' class="un"' : ''}${x.raw ? ' data-no-t' : ''}>${esc(x.v)}</dd>`).join('')}</dl>`;
  /** 還沒開席的 LOGO(派工單):哪一家、登入了沒、會開什麼、額度。d = {name 哪一家, login: in / out / '', who, mode, quota} */
  function newHtml(d) {
    const L = [['login', d.login ? w(d.login) : ''], ['seat', w('noseat')], ['will', d.mode && W[d.mode] ? w('willv', { n: d.who, p: w(d.mode) }) : ''], ['quota', d.quota]];
    return `<div class="avc1"><b data-no-t>${esc(d.name)}</b></div><dl class="avc3">${L.map(([k, v]) => `<dt>${esc(w(k))}</dt><dd${v ? '' : ' class="un"'} data-no-t>${esc(v || w('unk'))}</dd>`).join('')}</dl>`;
  }
  /** 專案卡下面那一排。L = pjOf(專案):[{a 那一位, id 席位碼, why 不能選的原因}];p.on = 1.x 舊席有幾個;only = 只先選哪一位;all = 展開 */
  function row(p, L, only, all) {
    const X = L.map((x) => ({ u: x.a.u, n: x.a.n, c: x.id, b: x.b || (x.a.s.find((s) => s.id === x.id) || {}).ai || '', why: x.why })).filter((x) => x.b), show = all ? X : X.slice(0, 5), old = Number(p.on) || 0;
    const one = (x) => { const v = { n: x.n, b: BRAND[x.b] || x.b, c: x.c }, on = only === x.u; return `<button type="button" class="r40pl${on ? ' on' : ''}${x.why ? ' na' : ''}${only && !on ? ' no' : ''}" data-pl="${esc(x.u)}" data-plp="${esc(p.id)}" data-ac="${esc(x.c)}" ${x.why ? 'aria-disabled="true"' : `aria-pressed="${on}"`} aria-label="${esc(w(x.why ? 'archd' : 'only', v))}">${BRAND[x.b] ? `<span class="sbm k-${esc(x.b)}" aria-hidden="true"><i></i></span>` : `<span class="r40plt" aria-hidden="true">${esc([...x.n][0] || '')}</span>`}<small aria-hidden="true">${esc(x.c)}</small></button>`; };
    const more = X.length > 5 ? `<button type="button" class="r40pl r40plm" data-plm="${esc(p.id)}" aria-expanded="${!!all}" aria-label="${esc(all ? w('less') : w('more', { n: X.length - 5 }))}">${all ? '−' : '+' + (X.length - 5)}</button>` : '';
    const say = old ? w(X.length ? 'older' : 'old', { n: old }) : X.length ? '' : Number(p.k) ? w('lost') : w('none'), who = only && X.find((x) => x.u === only);
    return `<span class="r40pls">${show.map(one).join('')}${more}</span>${who ? `<small class="r40plo">${esc(w('picked', { n: who.n }))}</small>` : ''}${say ? `<small class="r40plo">${esc(say)}</small>` : ''}`;
  }
  const api = { lines, cardHtml, newHtml, row, W };
  if (typeof module === 'object' && module.exports) { module.exports = api; return; }

  // ---------- 這一席知道什麼(外框) ----------
  /* global S, SD, tipOff, dragged, sst, modelName, liveModel, nm, draw, pjOf */
  const frame = () => { for (const f of document.querySelectorAll('iframe')) { try { if (f.contentWindow && f.contentWindow.__cardSeat) return f.contentWindow; } catch (e) { /* 別的來源 */ } } return null; };
  // 對話框還沒開過(一進來就在專案頁)⇒ 滑過時自己讀一次「正在做」,15 秒內用同一份;讀不到就是還不知道
  let NOW = null, NAT = 0, NP = null;
  const nowLoad = () => { if (frame() || !window.r40stop || !window.r40stop.get) return Promise.resolve(); if (NP) return NP; if (Date.now() - NAT < 15000) return Promise.resolve(); return (NP = window.r40stop.get('/api/v1/now').then((r) => { NOW = r && Array.isArray(r.now) ? r.now : null; }, () => { NOW = null; }).finally(() => { NAT = Date.now(); NP = null; })); };
  const nowIn = (code) => { const r = (NOW || []).find((x) => x && String(x.seat_id || '').replace(/^seat_/, '').slice(0, 5) === code); return r ? r.now : null; };
  function data(code) {
    let a = null, s = null; for (const x of S.A) { const y = (x.s || []).find((z) => z.id === code); if (y) { a = x; s = y; break; } }
    const o = S.open.find((x) => x.code === code) || (window.r40stop && window.r40stop.gone ? window.r40stop.gone().find((x) => x.code === code) : null), F = frame(), f = F ? F.__cardSeat(code) : null;
    if (!a && !o && !f) return null;
    const run = s && s.old ? 'off' : window.r40stop && window.r40stop.run ? window.r40stop.run(code).k : 'unk', brand = (o && o.brand) || (s && s.ai) || '', mid = (o && o.mid) || (s && s.ai === brand && s.m) || ''; // 換過品牌:舊品牌的模型不算;權限先看對話框剛讀的
    // 左欄沒有動作紀錄時寫「閒置中」;小卡要分得出「真的沒事」和「還沒讀到」:那一排(對話框)有回報過這一席才算讀到
    const known = o && (run === 'wait' || run === 'ing' || run === 'dirty' || o.st !== 'ok' || !!(F && F.__seatState && F.__seatState[code]));
    return { code, name: (o && o.n) || (SD.nm && SD.nm['a:' + code]) || (a && a.n) || (f && f.n) || code, arch: !!(s && s.old), run, stt: known ? sst(o)[1] : '', now: f ? f.now : nowIn(code), brand, model: (f && f.m) || liveModel(brand, mid), mode: (f && f.mode) || (s && s.mode) || '', quota: window.r40src && window.r40src.quota ? window.r40src.quota(code, brand) : '' };
  }
  const html = (code) => { const d = data(code); return d ? cardHtml(d) : ''; };

  // ---------- 出現、收起:外框自己綁一次,對話框由 ws.js 交它的 window 進來綁 ----------
  function bind(win) {
    const doc = win.document; if (!doc || doc.__r40card) return; doc.__r40card = true;
    let C = null, EL = null, T = 0, KB = false, HOLD = 0, ATE = false, TT = [];
    const at = (t) => { const e = t && t.closest ? t.closest('[data-ac],[data-nw],.lg[data-avc]') : null; return e; };
    const inner = (e) => { if (e.dataset.nw) { const d = window.r40dispatch && window.r40dispatch.nw ? window.r40dispatch.nw(e.dataset.nw) : null; return d ? newHtml(d) : ''; } const c = codeOf(e); return c ? html(c) : ''; };
    const codeOf = (e) => { if (e.dataset.ac) return e.dataset.ac; try { return String(JSON.parse(e.dataset.avc).c || ''); } catch (x) { return ''; } };
    const off = () => { win.clearTimeout(T); win.clearTimeout(HOLD); if (!EL) return; if (C) C.hidden = true; for (const [e, t] of TT) if (!e.hasAttribute('title')) e.setAttribute('title', t); TT = []; const h = EL.closest('button') || EL; h.removeAttribute('aria-describedby'); EL = null; };
    const place = () => {
      const r = EL.getBoundingClientRect(), b = C.getBoundingClientRect(), vw = doc.documentElement.clientWidth || win.innerWidth || 0, vh = win.innerHeight || 0;
      let x = r.left, y = r.top - b.height - 6; if (y < 4) y = r.bottom + 6; if (y + b.height > vh - 4) { x = r.right + 8; y = Math.max(4, vh - b.height - 4); } // 上面放不下改下面,都放不下放旁邊:不蓋住 LOGO
      C.style.left = Math.round(Math.max(4, Math.min(x, vw - b.width - 4))) + 'px'; C.style.top = Math.round(y) + 'px';
    };
    function show(e) {
      const bc = doc.body && doc.body.classList; if (!e || !e.isConnected || (bc && (bc.contains('sorting') || bc.contains('dragging'))) || doc.querySelector('.r40dg')) return; // 拖曳中不出現
      const h = inner(e); if (!h) return;
      off(); EL = e; if (win === window && typeof tipOff === 'function') tipOff(); // 窄左欄原本的小字讓給小卡
      if (!C || !C.isConnected) { C = doc.createElement('div'); C.className = 'avcard r40card'; C.id = 'r40card'; C.setAttribute('role', 'tooltip'); doc.body.append(C); }
      for (let p = e; p && p !== doc.body; p = p.parentElement) if (p.hasAttribute('title')) { TT.push([p, p.getAttribute('title')]); p.removeAttribute('title'); } // 瀏覽器自己的小字不要疊上來
      C.innerHTML = h; C.hidden = false; place(); (e.closest('button') || e).setAttribute('aria-describedby', 'r40card');
      const again = () => { if (EL !== e || !C) return; if (!e.isConnected) return off(); const n = inner(e); if (n && n !== C.innerHTML) { C.innerHTML = n; place(); } };
      if (window.r40src && window.r40src.acct) window.r40src.acct().then(again, () => {});
      nowLoad().then(again);
    }
    const later = (e, ms) => { win.clearTimeout(T); T = win.setTimeout(() => show(e), ms); };
    doc.addEventListener('pointerover', (e) => { if (EL && !EL.isConnected) off(); if (e.pointerType === 'touch') return; const x = at(e.target); if (x) { if (x !== EL) later(x, 300); } });
    doc.addEventListener('pointerout', (e) => { const x = at(e.target); if (x && !x.contains(e.relatedTarget)) off(); });
    doc.addEventListener('focusin', (e) => { const x = KB && e.target && e.target.closest ? at(e.target) || (e.target.matches('button') && e.target.querySelector('[data-ac],[data-nw],.lg[data-avc]')) : null; if (x) later(x, 300); else if (EL && !EL.contains(e.target)) off(); });
    doc.addEventListener('focusout', off);
    doc.addEventListener('scroll', off, true);
    doc.addEventListener('keydown', (e) => { KB = true; if (e.key === 'Escape' && EL) { e.preventDefault(); e.stopImmediatePropagation(); off(); } }, true); // 有小卡時 Esc 只收小卡
    doc.addEventListener('pointerdown', (e) => { KB = false; ATE = false; const x = at(e.target); off(); if (x && e.pointerType === 'touch') HOLD = win.setTimeout(() => { show(x); ATE = !!EL; }, 500); }, true);
    for (const k of ['pointerup', 'pointercancel', 'pointermove']) doc.addEventListener(k, (e) => { if (k === 'pointermove' && (e.pointerType !== 'touch' || Math.hypot(e.movementX || 0, e.movementY || 0) < 4)) return; win.clearTimeout(HOLD); }, true);
    doc.addEventListener('click', (e) => { if (!ATE) return; ATE = false; e.preventDefault(); e.stopImmediatePropagation(); }, true); // 按住看小卡,放開不算按
    doc.addEventListener('contextmenu', (e) => { if (ATE) e.preventDefault(); }, true);
  }

  // ---------- 專案卡:只先選一位、再看幾位 ----------
  const ALL = new Set();
  document.addEventListener('click', (e) => {
    const b = e.target.closest && e.target.closest('[data-pl],[data-plm]'); if (!b) return;
    e.preventDefault(); e.stopPropagation(); if (typeof dragged === 'number' && Date.now() - dragged < 120) return; // 剛拖完放開的那一下不算按。卡片是 <label>:點 LOGO 不要連勾選框一起按
    const back = () => { const q = 'pl' in b.dataset ? (x) => x.dataset.pl === b.dataset.pl && x.dataset.plp === b.dataset.plp : (x) => x.dataset.plm === b.dataset.plm; const n = [...document.querySelectorAll('[data-pl],[data-plm]')].find(q); if (n) n.focus({ preventScroll: true }); };
    if ('plm' in b.dataset) { const p = b.dataset.plm; if (ALL.has(p)) ALL.delete(p); else ALL.add(p); draw(); return back(); }
    if (b.getAttribute('aria-disabled') === 'true') return;
    const p = b.dataset.plp, u = b.dataset.pl, O = S.only || (S.only = {});
    if (O[p] === u && S.ps.has(p)) delete O[p]; else { O[p] = u; S.ps.add(p); }
    draw(); back();
  }, true);
  document.addEventListener('change', (e) => { const p = e.target && e.target.dataset && e.target.dataset.pj; if (p && S.only) delete S.only[p]; }, true); // 點專案其他地方 = 全部
  window.r40card = { html, bind, pj: (p) => row(p, pjOf(p.id).map((x) => Object.assign({ b: (S.open.find((o) => o.code === x.id) || {}).brand }, x)), S.ps.has(p.id) && S.only ? S.only[p.id] : '', ALL.has(p.id)), made: (p) => (p.cr && S.P.filter((q) => q.t === p.t).length > 1 ? ' · ' + esc(w('made', { t: p.cr })) : ''), _t: api, _data: data };
  bind(window);
})();
