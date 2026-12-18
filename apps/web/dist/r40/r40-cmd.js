// r45 指令跟 CLI 一樣好用(b58db 12-17;Andy 20:57「使用跟 CLI 裡的體驗一樣」,草圖 VIEW-cli-parity-b58db-1217 第二版 Andy 說可以;9ad07 派)
// - 單打 /model(或 /model 加空白)⇒ 輸入框上方跳選單:↑↓ 選、Enter 確定、Esc 關，滑鼠也能點;現在用的那個標綠點;繼續打字就過濾
// - 名字寬鬆：去空白、大小寫、. - _ 都不算(「Fable 5.2」「fable5.2」「fable」「claude-fable-5-2」同一個)
//   完整對到一個 ⇒ 走 act seat_model_set 當場換(跟席位設定同一條;M4);其他(兩個以上 / 只對到一部分 / 對不到)⇒ 不送，選單不預選(預覽 8 M-a)
// - 指令送出後對話裡一定有一行淡字(/model Fable 5.2 已送出 / 已經是 X / /compact 已送出 / 這裡不能用 + 去哪裡做);送出前不說「已換成」(afb95 N1),CLI 的回覆照畫
// - 模型清單先用 aibd capabilities.providers 的 models(ws.js mswList);18992 的 seat_skills models / current / cost_rank / 當場換 定了再接
// - 選單是 body 底下一個 fixed 的層，照輸入框的位置擺(不蓋輸入框);不用 MutationObserver、不用計時器、不寫瀏覽器儲存
(function () {
  'use strict';
  const norm = (s) => String(s == null ? '' : s).toLowerCase().replace(/[\s._\-]+/g, '');
  // 寬鬆對名字 ⇒ 對到的那幾筆(完全一樣的優先;再來開頭一樣;再來包含)
  function match(q, list) {
    const L = Array.isArray(list) ? list.filter((m) => m && m.id) : [], k = norm(q);
    if (!k) return L.slice();
    const keys = (m) => [norm(m.id), norm(m.label), norm(String(m.id).replace(/^claude/i, ''))];
    const eq = L.filter((m) => keys(m).includes(k)); if (eq.length) return eq;
    const pre = L.filter((m) => keys(m).some((x) => x && x.startsWith(k))); if (pre.length) return pre;
    return L.filter((m) => keys(m).some((x) => x && x.includes(k)));
  }
  // 預覽 8 M-a(aeb5c 試編 8ca5051175 p5-outoflist,9ad07):直接換只認「完整相等」(小寫、去空白 . - _ 後一樣;同 S3,不認開頭一樣 / 包含);
  //   完整的名字有:id、顯示名、id 去掉 claude、家族名(顯示名空白後面的版號去掉:「Fable 5.2」⇒ fable;id 不拆,gpt 不算 gpt-5)。只對到一部分 / 對不到 ⇒ 選單不預選、Enter 不送
  function exact(q, list) {
    const L = Array.isArray(list) ? list.filter((m) => m && m.id) : [], k = norm(q);
    if (!k) return [];
    // N1(9ad07 r46):名字尾巴的括號段先去掉(「Opus 5.5 (1M)」「Fable 5.2(claude-fable-5-2)」,全形半形都算、幾段都去),再去版號 ⇒ 家族名;同家族兩個以上 = 對到多個,選單不預選
    const fam = (m) => { const l0 = String(m.label || ''); let l = l0; for (let i = 0; i < 4 && /\s*[((][^()()]*[))]\s*$/.test(l); i++) l = l.replace(/\s*[((][^()()]*[))]\s*$/, ''); const f = l.replace(/\s+\d[\d.]*$/, '').trim(); return [l !== l0 ? norm(l) : '', f && f !== l0 ? norm(f) : '']; }; // [去掉括號的顯示名(Opus 5.5), 家族名(opus)]
    return L.filter((m) => [norm(m.id), norm(m.label), norm(String(m.id).replace(/^claude/i, ''))].concat(fam(m)).some((x) => x && x === k));
  }
  const parse = (t) => { const m = /^\s*\/([A-Za-z][\w:-]*)(?:\s+([\s\S]*?))?\s*$/.exec(String(t || '')); return m ? { name: m[1].toLowerCase(), arg: m[2] || '' } : null; };
  // 這裡用不了的(只在 CLI 自己的視窗裡有)⇒ 不送，寫去處;沒有去處寫「這版 AIB 還不能做」
  // r46(18992 FACTS-claude-commands-act-18992-1218 實測):/doctor 會交給模型、/reload-plugins 在席裡照做 ⇒ 不攔;/focus、/fast 從 AIB 送會回「這裡不能用」⇒ 攔;/color 會照做但只改席裡看不到的顏色 ⇒ 照舊導去外觀
  //   r40 沒有「設定 → 外觀」:顏色在左下「佈景」(r40-look)⇒ 字改成實際的去處(r46)
  const NOT_HERE = { color: '要換顏色請按左下「佈景」', focus: '', fast: '', 'terminal-setup': '', login: '要登入請按左下「AI 登入」', logout: '要登出請按左下「AI 登入」' };
  // r46(Andy「/login 應該一樣要帶出 /login 但灰階 後面補 要用 左下的 AI登入取代，送出後一樣在畫面上要有你的說明，一樣要能 點擊帶到 AI登入 設定頁」;9ad07 (d)):
  //   每一個這裡不能用的指令同一套:斜線選單(ws.js slItems 經 notHere 拿，不自己抄表)列成灰的、不能選，後面寫改去哪裡;送出後那一行淡字照舊，後面多一顆去處鈕。
  //   去處 = 外框左下那一格(shell.js LBP 的鍵:ai / theme);沒有去處的三個(fast、focus、terminal-setup)不放鈕
  const GO = { color: 'theme', login: 'ai', logout: 'ai' };
  const GO_NAME = { ai: 'AI 登入', theme: '佈景' };
  const GO_HINT = { ai: '改用左下的 AI 登入', theme: '改到左下的「佈景」' };
  // 斜線選單:打到開頭對得上的(沒打字不列,不擋眼)⇒ [{name, hint, go}]
  const notHere = (q) => { const k = String(q || '').toLowerCase(); return k ? Object.keys(NOT_HERE).filter((n) => n.startsWith(k)).sort().map((n) => ({ name: n, hint: GO[n] ? GO_HINT[GO[n]] : '這版 AIB 還不能做', go: GO[n] || '' })) : []; };
  const api = { norm, match, exact, parse, NOT_HERE, GO, notHere };
  if (typeof module === 'object' && module.exports) { module.exports = api; return; }

  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const seat = () => { const m = typeof window.__seatMode === 'function' ? String(window.__seatMode() || '') : ''; return /^seat_/.test(m) ? m : ''; };
  const models0 = (s) => { try { return typeof window.__seatModels === 'function' ? window.__seatModels(s) || { list: [], cur: '' } : { list: [], cur: '' }; } catch (e) { return { list: [], cur: '' }; } };
  // Andy 12-18「沒有帶出數字版號,這非常重要」(預覽 6 退件 A):ws.js mswList 的 label 只有別名(fable)。名字改用外框 r40-data.js verName
  //   (跟席位設定、問答板「誰答的」同一條:aibd 有 version_label / model_id 就是「Fable 5.2(claude-fable-5-2)」,還不知道是哪一版就照實寫,不編號碼);
  //   哪一家照這一席(外框席位清單的 provider),找不到才看哪一家有這個 id。外框拿不到(舊頁、單獨開)= 照原 label。打別名照樣對得到(id 就是別名)
  // 這一席是哪一家:外框席位清單的 provider;找不到才看哪一家有這個 id。外框拿不到 = ''
  function brandOf(s, id) {
    try {
      const R = window.parent && window.parent !== window && window.parent.r40data; if (!R) return '';
      const row = ((R._se && R._se.seats) || []).find((x) => x && x.seat_id === s), P = (R._ver && R._ver.capabilities && R._ver.capabilities.providers) || [];
      return (row && typeof row.provider === 'string' && row.provider) || ((P.find((p) => p && Array.isArray(p.models) && p.models.some((m) => m && (m.id === id || m.model_id === id))) || {}).id) || '';
    } catch (x) { return ''; }
  }
  function verOf(s, id) {
    try {
      const R = window.parent !== window && window.parent.r40data; if (!R || typeof R.verName !== 'function') return '';
      const b = brandOf(s, id);
      if (!b) return '';
      const v = String(R.verName(b, id) || ''); return v && v !== id ? v : '';
    } catch (e) { return ''; }
  }
  const models1 = (s) => { const M = models0(s); return { cur: M.cur, list: (M.list || []).map((m) => { const v = m && m.id ? verOf(s, m.id) : ''; return v ? Object.assign({}, m, { label: v }) : m; }) }; };
  // 預覽 8 C6(aeb5c C5 實走,9ad07):「現在用的」與「已經是 X」同一個判斷。aibd 換過之後存完整 id(claude-haiku-5-5),清單列的是別名(haiku)⇒
  //   照外框 r40data.sameVer(同一版的另一個寫法算同一個)比;沒指定模型的席(cur 空)⇒ 外框知道這一家預設實際用哪一版(dfltId)才標那一列並寫「預設」,不知道就不標
  const fr = () => { try { return window.parent && window.parent !== window ? window.parent.r40data || null : null; } catch (e) { return null; } };
  function isCur(s, m, cur) {
    if (!m || !m.id) return false;
    const R = fr(), b = R ? brandOf(s, m.id) : '', same = (x, y) => x === y || !!(R && typeof R.sameVer === 'function' && b && R.sameVer(b, x, y));
    if (cur) return same(m.id, cur);
    const d = R && typeof R.dfltId === 'function' && b ? R.dfltId(b) : '';
    return !!d && same(m.id, d);
  }
  const curTag = (s, m, cur) => (isCur(s, m, cur) ? `<span class="cmdcur">${cur ? '● 現在用的' : '● 現在用的(預設)'}</span>` : '');
  // r46 每帳號模型清單(18992 DESIGN-model-rows-per-account r2;afb95 M4):外框 r40model.mRows 照這一席跑的帳號給列(不能用的帶原因);
  //   外框沒有 / 沒有 act / 沒記到帳號 ⇒ 照上面那份、一列都不灰(/version 舊的 unavailable 是新席帳號的,不套到這一席)
  const mX = () => { try { const W = window.parent && window.parent !== window ? window.parent : null; return W && W.r40model && typeof W.r40model.mRows === 'function' ? W.r40model : null; } catch (e) { return null; } };
  const models = (s) => {
    const M = models1(s), X = mX(), b = X ? brandOf(s, '') : ''; if (!X || !b) return { cur: M.cur, list: M.list.map((m) => (m && m.unavailable ? Object.assign({}, m, { unavailable: false }) : m)) };
    const R = X.mRows(b, s, M.list.map((m) => [m.id, m.label || m.id])); if (!Array.isArray(R)) return M;
    return { cur: M.cur, list: R.filter((r) => r && r[0]).map(([id, label, why, off]) => ({ id, label, unavailable: off === true, why: off === true ? String(why || '') : '' })) };
  };
  // 對話裡的那一行淡字(這一頁記著，ws.js seatWin 叫 rows 接進去)
  const ROWS = new Map(); let rn = 0;
  function say(s, text, kind, go) {
    const L = ROWS.get(s) || [], x = { t: new Date().toISOString(), text, kind: kind || '', go: GO_NAME[go] ? go : '', i: ++rn }; L.push(x); if (L.length > 50) L.shift(); ROWS.set(s, L);
    if (typeof window.__wsRender === 'function') window.__wsRender();
    return x;
  }
  // 去處鈕:外框拿得到(r40acct.openLb)才放;字照左下那一格的名字(「AI 登入」),點了開那一格
  const canGo = () => { try { return !!(window.parent !== window && window.parent.r40acct && typeof window.parent.r40acct.openLb === 'function'); } catch (e) { return false; } };
  const goBtn = (g) => (g && canGo() ? ` <button type="button" class="cmdgo" data-cmdgo="${g}">${esc(GO_NAME[g])}</button>` : '');
  const rows = (s) => (ROWS.get(s) || []).map((x) => ({ t: x.t, h: `<div class="ev cmdline${x.kind ? ' ' + x.kind : ''}" role="status" data-k="cmd:${x.i}"><span>── ${esc(x.text)} ──</span>${goBtn(x.go)}</div>` }));
  function goTo(g) { try { return GO_NAME[g] && canGo() ? window.parent.r40acct.openLb(g) === true : false; } catch (e) { return false; } }
  // 選單
  let pop = null, P = null; // P = {seat, items, sel, note}
  const inp = () => document.getElementById('inp');
  function place() {
    const i = inp(); if (!pop || !i) return;
    const r = i.getBoundingClientRect();
    pop.style.left = Math.max(8, r.left) + 'px'; pop.style.width = Math.min(560, Math.max(320, r.width * 0.6)) + 'px'; pop.style.bottom = Math.max(8, window.innerHeight - r.top + 8) + 'px';
  }
  function draw() {
    if (!P) return;
    const cur = models(P.seat).cur;
    const row = (m, k) => `<div class="cmdr${k === P.sel ? ' on' : ''}${m.unavailable ? ' off" aria-disabled="true' : ''}" role="option" aria-selected="${k === P.sel}" data-cmdpick="${k}"><b data-no-t>${esc(m.label || m.id)}</b><i data-no-t>${esc(m.id)}</i>${curTag(P.seat, m, cur)}${m.unavailable ? `<span class="cmdoff">${esc(m.why || '這個帳號不能用')}</span>` : ''}</div>`;
    const html = `<div class="cmdh"><b>換模型</b><small>↑↓ 選 · Enter 確定 · Esc 關</small></div>${P.note ? `<div class="cmdnote">${esc(P.note)}</div>` : ''}${P.items.map(row).join('')}`;
    if (!pop) { pop = document.createElement('div'); pop.className = 'cmdpop'; pop.setAttribute('role', 'listbox'); pop.setAttribute('aria-label', '換模型'); document.body.append(pop); }
    pop.innerHTML = html; place();
  }
  // 只亮一列(9ad07 預覽 8,FACTS-pv8-andy-shots 第 1 點):滑鼠「移動」到哪一列,光棒(P.sel)就到哪一列,Enter 送的就是亮的那一列;hover 不自己上色(r40-extra.css)。
  //   只在 mousemove 時移、不在重畫時移(鍵盤移過去、滑鼠沒動 ⇒ 不搶回);座標沒變的 mousemove(捲動 / 重畫時瀏覽器補發的)不算;不預選照舊(滑鼠沒動 sel 還是 -1)
  //   afb95 M1(C9 審):座標在 document 上一直記(選單關著也記;第一次只記不算移動)⇒ 選單正好出現在停著的滑鼠底下時,瀏覽器補發的那一下座標沒變,
  //   不會把 sel 從 -1 變成滑鼠下那一列(不預選不破)
  let mx = null, my = null;
  function hover(e) {
    if (!e) return;
    const first = mx === null, same = e.clientX === mx && e.clientY === my;
    mx = e.clientX; my = e.clientY;
    if (first || same || !P || !pop) return;
    const r = e.target && e.target.closest ? e.target.closest('.cmdpop .cmdr') : null, k = r ? Number(r.getAttribute('data-cmdpick')) : NaN;
    if (!Number.isInteger(k) || k === P.sel) return;
    P.sel = k;
    pop.querySelectorAll('.cmdr').forEach((x) => { const on = Number(x.getAttribute('data-cmdpick')) === k; x.classList.toggle('on', on); x.setAttribute('aria-selected', String(on)); });
  }
  if (typeof document !== 'undefined' && typeof document.addEventListener === 'function') document.addEventListener('mousemove', hover, true);
  // nosel:名字沒有完整對上時打開的選單 ⇒ 不預選(sel = -1),人自己按 ↑↓ 或點一列才算選了(M-a)
  function open(s, items, note, nosel) { P = { seat: s, items, sel: nosel ? -1 : Math.max(0, items.findIndex((m) => !isCur(s, m, models(s).cur))), note: note || '' }; if (!nosel && P.sel < 0) P.sel = 0; draw();
    // M2(aeb5c VERIFY-r45-pv7-model):打開選單時請外框重讀 /version;有變(某一列剛知道版號)就照新的名字重畫,不用 ⌘R
    const R = window.parent && window.parent !== window && window.parent.r40data;
    if (R && typeof R.verRefresh === 'function') R.verRefresh().then((ch) => { if (ch && P && P.seat === s) draw(); }, () => {});
    // r46:這一席帳號的清單讀完就把開著的選單照新的灰 / 原因重畫(列照原本的順序,只換同一個 id 的那一列)
    const X = mX(), b = X && typeof X.mReady === 'function' ? brandOf(s, '') : '';
    if (b) X.mReady(b, s).then(() => { if (!P || P.seat !== s) return; const F = models(s).list; P.items = P.items.map((m) => F.find((x) => x.id === m.id) || m); draw(); }, () => {});
  }
  // 灰的列:寫原因、不送(選單開著就留著,人可以改選別列)
  const offSay = (s, m) => say(s, '/model ' + (m.label || m.id) + ':' + (m.why || '這個帳號不能用') + ';沒有送出', 'warn');
  // 沒有完整對上時選單上的那句(對不到 / 只對到一部分):補怎麼做
  const miss = (q, n) => (n ? '「' + q + '」沒有完全對上;用 ↑↓ 選一個再按 Enter,或到席位設定換:' : '對不到「' + q + '」;用 ↑↓ 選一個再按 Enter,或到席位設定換。這一席可選:');
  function shut() { if (pop) { pop.remove(); pop = null; } P = null; }
  function choose(k) {
    if (!P || !(k >= 0)) return; const m = P.items[k], s = P.seat, i = inp(); if (!m || !i) return; // 沒選(-1)⇒ 不送
    if (m.unavailable) { offSay(s, m); return; } // 灰的列(afb95 M4:頁面不送,aibd 不擋)
    shut();
    if (isCur(s, m, models(s).cur)) { say(s, '已經是 ' + (m.label || m.id)); i.value = ''; i.dispatchEvent(new Event('input', { bubbles: true })); return; }
    setModel(s, m);
  }
  // M4(aeb5c VERIFY-r45-pv7-model,Andy 15:18「/model fable」之後還是 opus):/model 不當一句話送給 CLI(真 CLI 不吃打字的 /model),
  //   走外框 r40model.cmdSet = 跟席位設定同一條 act seat_model_set;先寫「送出中」,回來照 aibd 走的路寫(當場換好 / 這一輪做完才換 / 沒換成 + 去席位設定)
  function setModel(s, m) {
    const i = inp(); if (i) { i.value = ''; i.dispatchEvent(new Event('input', { bubbles: true })); }
    const W = window.parent && window.parent !== window ? window.parent : null, X = W && W.r40model;
    if (!X || typeof X.cmdSet !== 'function') { say(s, '/model 這裡還不能換;請在席位設定換', 'warn'); return; }
    const w = say(s, '換成 ' + (m.label || m.id) + ':送出中…'), fin = (t, k) => { w.text = t; w.kind = k; if (typeof window.__wsRender === 'function') window.__wsRender(); }; // 有結果就換掉「送出中…」那一行，不留兩行(Andy 12-18 17:41 截圖); afb95 N1:送出前不說「已換成」
    X.cmdSet(s, brandOf(s, m.id), m.id).then((r) => { if (r && r.text) fin(r.text, r.bad ? 'warn' : ''); }, () => fin('沒換成:沒有回應', 'warn'));
  }
  // /model 這一行(Enter 與按送出鈕共用):一律攔下,不當訊息送
  function modelCmd(s, c) {
    const M = models(s), L = M.list || [], t = inp();
    if (!c.arg) {
      if (!L.length) { say(s, '這一席沒有模型清單;要換請在席位設定換', 'warn'); return; }
      if (t) { t.value = '/model '; t.dispatchEvent(new Event('input', { bubbles: true })); }
      open(s, L, '', true); return; // 9ad07(M-a 續):只打 /model 也不預選,人自己按 ↑↓ / 點一列才送
    }
    if (!L.length) { setModel(s, { id: c.arg.trim() }); return; } // 這一家沒有清單:照打的名字送 seat_model_set,aibd 自己擋清單外的
    const E = exact(c.arg, L);
    if (E.length === 1 && E[0].unavailable) { offSay(s, E[0]); return; } // 打字完整對上灰的列:不送,寫原因
    if (E.length === 1) { const m = E[0]; if (isCur(s, m, M.cur)) say(s, '已經是 ' + (m.label || m.id)); else setModel(s, m); return; }
    const H = E.length ? E : match(c.arg, L);
    open(s, H.length ? H : L, miss(c.arg, H.length), true);
  }
  // 預覽 8 斜線指令放行(9ad07;afb95 PREREVIEW-pv8 S2–S5):頁面自己攔的先判(NOT_HERE、OFF、/model),再看這一席的清單(外框 r40model.cmdKnown);
  //   清單到了、沒有這個名字 ⇒ 不送;在清單裡或清單還沒到 ⇒ 照送,那一行寫實話「已交給」(S5:不寫已執行、不寫等它回覆 —— /clear 不回文字)
  const OFF = { heapdump: '這個指令在這裡不開放' }; // 9ad07:會在席的家目錄桌面寫大檔;只這一條
  function known(s, name) { try { const X = window.parent && window.parent !== window ? window.parent.r40model : null; return X && typeof X.cmdKnown === 'function' ? X.cmdKnown(s, name) : null; } catch (e) { return null; } }
  function blocked(s, c) {
    if (Object.prototype.hasOwnProperty.call(OFF, c.name)) { say(s, '/' + c.name + ' ' + OFF[c.name], 'warn'); return true; }
    if (known(s, c.name) === false && !clrHere(s, c)) { say(s, '這一席沒有 /' + c.name + ' 這個指令;沒有送出', 'warn'); return true; }
    return false;
  }
  // r46 打字 /clear(18992 r5):aibd 列了 capabilities.typed_clear、而且確定是 claude 席 ⇒ aibd 照交接單清空,結果由 ws.js 寫;
  //   沒列、或讀不到是哪一家 ⇒ 和 r45 一樣(看清單、寫「已交給」;afb95 M1 L1)
  const clrOn = () => typeof window.__typedClear === 'function' && window.__typedClear() === true;
  const clrHere = (s, c) => /^(clear|reset|new)$/.test(c.name) && clrOn() && brandOf(s, '') === 'claude';
  const handed = (s, c) => say(s, '已把 /' + c.name + ' 交給這一席;有沒有照做,看它的回覆');
  // 這裡不能用的:單席和共同對話都攔(共同對話不送給任何 AI;9ad07 (d)),Enter 與送出鈕同一條;那一行寫在送出的那一窗
  function nope(s, c) {
    const sh = !s && typeof window.__seatMode === 'function' && window.__seatMode() === 'shared';
    if (!(s || sh) || !c || !Object.prototype.hasOwnProperty.call(NOT_HERE, c.name)) return false;
    const m = '/' + c.name + ' 這裡不能用' + (NOT_HERE[c.name] ? ';' + NOT_HERE[c.name] : ';這版 AIB 還不能做');
    say(s || 'shared', m, 'warn', GO[c.name]);
    if (sh && typeof window.__wsSay === 'function') window.__wsSay(m, 'err'); // 共同對話的訊息流由 chat-group40 那一層蓋著,上面那一行看不到 ⇒ 輸入框下面也寫一次
    return true;
  }
  // ws.js 的「連按兩次 Enter 送出」:看輸入框旁那個勾(ws.js enter2Box,每個送出框都畫;不另讀瀏覽器儲存);找不到 = 開(ws.js 沒存過也是開)
  let E2at = 0;
  const enter2On = () => { const c = document.querySelector('[data-enter2]'); return c ? c.checked === true : true; };
  // Enter:先看是不是指令(capture,在 ws.js 送出之前)
  document.addEventListener('keydown', (e) => {
    const t = e.target; if (!t || t.id !== 'inp' || e.isComposing) return;
    if (P) {
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); e.stopImmediatePropagation(); const n = Math.max(1, P.items.length); P.sel = P.sel < 0 ? (e.key === 'ArrowDown' ? 0 : n - 1) : (P.sel + (e.key === 'ArrowDown' ? 1 : -1) + n) % n; draw(); return; }
      if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); e.stopImmediatePropagation(); choose(P.sel); return; }
      if (e.key === 'Escape') { e.preventDefault(); e.stopImmediatePropagation(); shut(); return; }
    }
    if (e.key !== 'Enter' || e.shiftKey) return;
    const s = seat(), c = parse(t.value); if (!c) return;
    if (nope(s, c)) { e.preventDefault(); e.stopImmediatePropagation(); return; }
    if (!s) return;
    // aeb5c VERIFY-r45-pv7 M3(Andy 也撞到):ws.js「連按兩次 Enter 送出」開著(預設開)時,第一下只換行、不送。這一下不會送就不改字、不寫「已送出」,
    //   讓 ws.js 照它的規則換行;0.5 秒內第二下(游標前是換行)ws.js 真的送,這時才寫已送出。⌘ / Ctrl+Enter 或沒開 = 這一下就送。/model 不走這條(M4:一律攔下走 seat_model_set)
    const nl = t.selectionStart === t.selectionEnd && String(t.value).slice(0, t.selectionStart).endsWith('\n');
    const sends = e.metaKey || e.ctrlKey || !enter2On() || (Date.now() - E2at <= 500 && nl);
    const later = () => { E2at = Date.now(); }; // 跟 ws.js 的 E2.at 同一刻記:這一下只換行
    if (sends) E2at = 0;
    if (c.name === 'model') { e.preventDefault(); e.stopImmediatePropagation(); modelCmd(s, c); return; }
    if (blocked(s, c)) { e.preventDefault(); e.stopImmediatePropagation(); return; }
    if (!sends) return later(); // /compact 等其他指令同一條:這一下不送就不說已送出
    if (clrHere(s, c)) return; // r46:claude 席的 /clear 由 aibd 照交接單清空,結果由 ws.js 照回應寫(不寫「已交給」)
    handed(s, c);
  }, true);
  document.addEventListener('input', (e) => {
    const t = e.target; if (!t || t.id !== 'inp') return;
    const s = seat(), c = parse(t.value);
    if (P) { if (!c || c.name !== 'model') { shut(); return; } const L = models(P.seat).list || []; const E = c.arg ? exact(c.arg, L) : [], H = c.arg ? (E.length ? E : match(c.arg, L)) : L; P.items = H.length ? H : L; P.note = !c.arg || E.length === 1 ? '' : miss(c.arg, H.length); P.sel = E.length === 1 ? P.items.indexOf(E[0]) : c.arg ? -1 : Math.min(P.sel, P.items.length - 1); draw(); return; } // M-a:打了字 ⇒ 只有完整對上一個才預選它
    if (s && /^\s*\/model\s+$/i.test(t.value) && (models(s).list || []).length) open(s, models(s).list, '', true);
    if (s && c) known(s, ''); // 打了 / 就先請外框讀這一席的清單(按 Enter 時多半已經到了)
    if (s && c && c.name === 'model') { const X = mX(), b = X && typeof X.moLoad === 'function' ? brandOf(s, '') : ''; if (b) X.moLoad(b, s); } // r46:打 /model 就先讀這一席帳號的模型清單
  }, true);
  document.addEventListener('click', (e) => {
    const t = e.target && e.target.closest ? e.target : null; if (!t) return;
    const g = t.closest('[data-cmdgo]');
    if (g) { e.preventDefault(); goTo(g.getAttribute('data-cmdgo')); return; } // 對話那一行、斜線選單灰列的去處鈕
    // 整行打完按送出鈕:/model 一樣攔下走 seat_model_set(M4)
    if (t.closest('[data-send]')) {
      const i = inp(), s = seat(), c = i && parse(i.value);
      if (s && c && c.name === 'model') { e.preventDefault(); e.stopImmediatePropagation(); shut(); modelCmd(s, c); return; }
      if (nope(s, c)) { e.preventDefault(); e.stopImmediatePropagation(); return; }
      // 其他指令按送出鈕:跟 Enter 同一條(這裡不能用 / 不開放 / 這一席沒有 ⇒ 不送;其他照送、寫已交給)
      if (s && c) {
        if (blocked(s, c)) { e.preventDefault(); e.stopImmediatePropagation(); return; }
        if (!clrHere(s, c)) handed(s, c);
      }
    }
    if (!P) return;
    const r = t.closest('[data-cmdpick]'); if (r) { e.preventDefault(); choose(Number(r.dataset.cmdpick)); return; }
    if (!t.closest('.cmdpop') && t.id !== 'inp') shut();
  }, true);
  window.addEventListener('resize', place);
  window.__r40Cmd = { rows, open, shut, notHere, isNh: (n) => Object.prototype.hasOwnProperty.call(NOT_HERE, String(n || '').toLowerCase()), goBtn, _st: () => P, _say: say, _go: goTo };
})();
