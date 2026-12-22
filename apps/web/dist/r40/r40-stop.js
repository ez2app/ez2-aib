// r40 停著的 AI(39ac5 12-16,9ad07 轉 Andy 急件 A / C):換版後全部席都停了,新畫面找不到、也沒地方再啟動。
//   左欄「共同對話」底下一列「停著的 AI · N 位」(沒有停著的就不畫);按了開一個窗,列出每一位停著的席(不限幾位,窗內捲動),
//   每位一顆「再啟動」:走 r40owner 的本人驗證送 seat_restart(完全權限席要指紋,跟舊畫面同一個 act)。
//   送出後不寫「已再啟動」:在 2 / 5 / 10 秒各讀一次 sessions,看它這次開的那一段:
//     在跑且撐過 3 秒 = 開起來了(放進左欄,跟一進來就在跑的席一樣);一開就結束 = 開不起來 + 白話原因;還在排隊 = 排隊中;
//     10 秒都沒看到 = 還沒看到它開起來。只在按了之後讀這三次,平常不輪詢(R2 / R13)。
//   資料:GET seats?all=1(封存、舊式席不算)+ sessions(新到舊)+ personas(名字)。停著 = 最後一段不是 running / pending,或從來沒有一段。
(function () {
  'use strict';
  // 18992 q 12-16:一段結束了沒有看 ended_at(秒退的那段 state = stop_unconfirmed,不是 exited);ended_at 是 null 才算還在(在跑或排隊)
  const alive = (x) => !!x && x.ended_at == null && ['running', 'pending', 'stop_unconfirmed'].includes(x.state);
  // 一段結束了但還有程序佔著位子(holds_slot;舊後端沒有這欄 ⇒ 看 state):還沒停乾淨,不能說已關閉
  const holds = (x) => !!x && (typeof x.holds_slot === 'boolean' ? x.holds_slot : x.state === 'stop_unconfirmed');
  // 一席現在開著沒有(左欄、「AI 在做什麼」、AI 頁都用這一份):on 開著 / wait 排隊 / dirty 還沒停乾淨 / off 已關閉。x = 它最新一段,可以沒有
  //   aibd 只留最近 100 段、重開後是空的 ⇒ 沒有紀錄 = 沒在跑;剛建好 20 秒內除外(那一段可能還沒寫進清單)
  function runOf(seat, x, now) {
    const s = seat || {}; if (s.provider === 'claudebot' || s.provider === 'grokapi' || s.origin === 'legacy' || s.legacy === true) return { k: 'on' };
    if (alive(x)) return { k: x.state === 'pending' ? 'wait' : 'on' };
    if (!x) return (Number(now) || 0) - Date.parse(s.created_at || '') < 20000 ? { k: 'on' } : { k: 'off', none: true };
    return { k: holds(x) ? 'dirty' : 'off', at: x.ended_at || '', by: x.ended_by || '' };
  }
  const five = (id) => String(id || '').replace(/^seat_/, '').slice(0, 5);
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const MODE = { dgrs: '完全權限', safe: '安全模式', host: '管主機' };
  // 一段開了就結束的原因(aibd sessions 的 state / ended_by / exit_code;18992 之後給的 start_failed 字碼放在 why 表)
  const WHY = { session_in_use: '它上一段的對話還被占著,接不回去', resume_in_use: '它上一段的對話還被占著,接不回去' };
  function failWhy(x) {
    const w = x && (x.start_failed || x.why);
    const code = w && typeof w === 'object' ? w.code : w;
    if (code && WHY[code]) return WHY[code];
    if (x && x.ended_by === 'spawn_failed') return 'AI 程式沒能啟動';
    if (x && x.state === 'failed') return '排到了但沒能啟動';
    const quick = x && Date.parse(x.ended_at || '') - Date.parse(x.started_at || '') < 10000;
    const c = x && x.exit_code != null && x.exit_code !== 0 ? '(結束碼 ' + x.exit_code + ')' : '';
    return (quick || !x || !x.ended_at ? '一啟動就結束了' : '跑了一下就停了') + c;
  }
  // 停著的席,最近有動靜的排前面
  function stoppedOf(seats, sessions, personas) {
    const S = Array.isArray(sessions) ? sessions : [], P = {};
    for (const p of Array.isArray(personas) ? personas : []) if (p && p.uid != null) P[String(p.uid)] = String(p.display_name || p.uid);
    const lastOf = (id) => S.find((x) => x && x.seat_id === id) || null;
    return (Array.isArray(seats) ? seats : []).filter((s) => {
      if (!s || !s.seat_id || String(s.state || '').toLowerCase() === 'archived' || s.origin === 'legacy' || s.legacy === true) return false;
      // §6.14 Claude Duet（bot）席:這台本來就沒有程式替它跑(信走 Duet 信箱),不算停著、也沒有再啟動
      if (s.provider === 'claudebot' || s.provider === 'grokapi') return false;
      const x = lastOf(s.seat_id); return !alive(x);
    }).map((s) => {
      const x = lastOf(s.seat_id), uid = s.persona && s.persona.uid != null ? String(s.persona.uid) : '';
      return { id: s.seat_id, code: five(s.seat_id), uid, name: P[uid] || (s.persona && s.persona.display_name) || five(s.seat_id), brand: s.provider || '', model: s.model || '', mode: s.mode || '', at: String((x && (x.ended_at || x.started_at)) || s.updated_at || s.created_at || ''), dirty: holds(x) };
    }).sort((a, b) => (a.at < b.at ? 1 : a.at > b.at ? -1 : 0));
  }
  // 按了再啟動之後讀到的那一段 → up / fail / queue / wait(t0 = 按下的時間,毫秒;容 5 秒時鐘差)
  function verdict(sessions, seatId, t0, now, sid) {
    const A = Array.isArray(sessions) ? sessions : [];
    const x = sid ? A.find((y) => y && y.id === sid) : A.find((y) => y && y.seat_id === seatId && Date.parse(y.started_at || '') >= t0 - 5000);
    if (!x) return { kind: 'wait', say: '還沒看到它開起來' };
    if (x.ended_at != null) return { kind: 'fail', say: '開不起來:' + failWhy(x), sid: x.id };
    if (x.state === 'pending') return { kind: 'queue', say: '排隊中:同時開著的 AI 滿了,前面有一席停下它就開始' };
    return now - Date.parse(x.started_at) >= 3000 ? { kind: 'up', say: '開起來了' } : { kind: 'wait', say: '啟動中' };
  }
  // aibd 先擋下、根本沒開的(restart_refused):原因字詞在 message;白話和 ws.js RESTART_WHY / OPEN_WHY 同一套,表外照寫「(字詞)」(D9)
  const REFUSED = {
    start_failed: 'AI 程式沒能啟動', version_unread: 'AI 程式沒有回答自己是哪一版;重開 AIB 一次,還不行請聯絡我們',
    brand_unrecognised: '登記的路徑指到的程式,AIB 認不出是哪一家', folder_refused: '原本的資料夾不在了,或裡面有自己的 Claude 專案設定',
    persona_missing: '這一席的人格卡已經不在名單上', persona_text_unreadable: '這一席的人格卡讀不到', no_conversation_id: '找不到上一段對話的編號',
    provider_cannot_resume: '這個品牌不能接回上一段對話', no_mode: '這一席沒有記下模式', stop_unconfirmed: '上一段還沒確認停乾淨',
    dgrs_input_off: '這台還沒開「能改程式」的開關', host_seat_waits_for_owner: '這一席要在主機那邊再啟動', seat_mode_unknown_waits: '讀不到這一席的模式',
    // 工作資料夾不合(18992 work_folder.rs);英日韓在 r40-i18n.js「開不起來:…」整句
    work_cwd_outside_root: '它的工作資料夾不是 AIB 建的,開發的席不能用;要開發請另開一席',
    codex_work_own_folder: '它不在自己的資料夾,Codex 的開發席只能用自己的資料夾;要開發請另開一席',
    work_cwd_gone: '它的資料夾現在不在,開不起來;請先把資料夾放回來',
    seat_not_read: '剛才讀不到它的紀錄,什麼都沒改;等一下再試一次',
    work_cwd_unread: '這次讀不到它的工作資料夾在哪裡,不知道能不能用來開發;等一下再試一次',
  };
  function refusedWhy(m) { const r = String(m || '').trim(); return Object.prototype.hasOwnProperty.call(REFUSED, r) ? REFUSED[r] : r ? 'AIB 擋下了(' + r + ')' : 'AIB 擋下了,沒說原因'; }
  // 那一段自己寫的第一行錯誤(stderr;例「Session ID … is already in use」):照原文、一行、最多 200 字
  const errLine = (out) => { const L0 = (out && Array.isArray(out.output) ? out.output : []).map((o) => o && o.payload).find((p) => p && p.stream === 'stderr' && String(p.line || '').trim()); return L0 ? String(L0.line).trim().slice(0, 200) : ''; };
  // 左欄收合(b58db 12-17 r44,Andy 18:1x「左上的停著的 AI 與共同對話要能收合、或不顯示…或者能對停著的 AI 關閉」;9ad07 派):
  //   F = aibd page_prefs leftcol {shared, stopped: 'open'|'fold', quiet: [按 ✕ 那時停著的五碼]}
  //   停著那張卡怎麼畫:沒有停著 ⇒ 不畫;收合 ⇒ 一行;按過 ✕ 而且現在停著的都在那時的名單裡 ⇒ 一行;有新的一席停下來 ⇒ 整張展開
  const EMPTY = { shared: 'open', stopped: 'open', quiet: [] };
  function leftNorm(v) { const o = v && typeof v === 'object' ? v : {}; return { shared: o.shared === 'fold' ? 'fold' : 'open', stopped: o.stopped === 'fold' ? 'fold' : 'open', quiet: Array.isArray(o.quiet) ? [...new Set(o.quiet.filter((x) => typeof x === 'string' && /^[0-9a-z]{5}$/.test(x)))].slice(0, 200) : [] }; } // aibd 18992 d91107c16:重複或多的會 400
  function stopLook(list, F) { const c = (Array.isArray(list) ? list : []).map((x) => x.code); if (!c.length) return 'none'; if (F.stopped === 'fold') return 'slim'; return F.quiet.length && c.every((x) => F.quiet.includes(x)) ? 'slim' : 'full'; }
  const refusedSay = (m) => '開不起來:' + refusedWhy(m); // 整句(英日韓在 r40-i18n.js 用整句查)
  const api = { stoppedOf, runOf, verdict, failWhy, refusedWhy, refusedSay, alive, errLine, leftNorm, stopLook };
  if (typeof module === 'object' && module.exports) { module.exports = api; return; }

  const tok = () => { try { return sessionStorage.getItem('aib.page_credential') || ''; } catch (e) { return ''; } };
  const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
  async function get(path) {
    const r = await fetch(path, { headers: tabH({ Authorization: 'Bearer ' + tok() }), cache: 'no-store', credentials: 'omit' });
    if (!r.ok) throw Object.assign(new Error('HTTP ' + r.status), { status: r.status });
    return r.json();
  }
  let L = [], open = false, busy = '';
  window.r40stopped = () => L.slice(); // 停著的席(「排程」選 AI 時另外列一組)
  const note = {}; // 席 → {kind, say}
  let drawn = null; // 上次畫在畫面上的停著名單:一樣就不重畫(R15)
  const redraw = (force) => {
    const k = L.map((s) => s.id + (s.dirty ? '!' : '')).join(',');
    if (k !== drawn || force === true) {
      drawn = k;
      try { window.r40fold.place(); } catch (e) { /* 分類夾還沒好:它讀到時自己會放 */ } // 重新整理以前關的,也放回它自己的分類
      try {
        if (document.querySelector('#app .who')) { if (typeof sdDraw === 'function') sdDraw(); } // eslint-disable-line no-undef
        else if (document.querySelector('#app .empty') && typeof draw === 'function') draw(); // eslint-disable-line no-undef
      } catch (e) { /* 畫面還沒好:下次讀到再畫 */ }
    }
    if (open) paint();
  };
  // 讀不到 ≠ 都關了:這次沒讀到就照上一次的;連兩次沒讀到才算「還不知道」。沒讀到才自己再試(5 秒,之後 30 秒,最多 40 次),讀到就停;平常不輪詢
  const RUN = new Map(); let bad = 0, again = 0;
  function missed() {
    if (++bad === 2) redraw(true);
    if (again || bad > 40) return;
    again = setTimeout(() => { again = 0; load().then(redraw, () => {}); }, bad < 2 ? 5000 : 30000); if (again && again.unref) again.unref();
  }
  async function load() {
    let se, ss, pe; try { [se, ss, pe] = await Promise.all([get('/api/v1/seats?all=1'), get('/api/v1/sessions'), get('/api/v1/personas').catch(() => null)]); if (!se || !Array.isArray(se.seats)) throw new Error('seats'); /* 回了別的東西 = 讀不到,不是都沒有 */ } catch (e) { missed(); throw e; }
    const back = bad > 1, S0 = ss && Array.isArray(ss.sessions) ? ss.sessions : [], now = Date.now(); bad = 0;
    RUN.clear(); for (const s of se.seats) if (s && s.seat_id) RUN.set(five(s.seat_id), runOf(s, S0.find((x) => x && x.seat_id === s.seat_id) || null, now));
    if (back) setTimeout(() => redraw(true), 0);
    L = stoppedOf(se.seats, ss && ss.sessions, pe && pe.personas).filter((s) => !ARCH.has(s.id));
    try { if (typeof window.R40_SESS === 'function') window.R40_SESS(ss && ss.sessions); } catch (e) { /* 卡片下次讀到 */ }
    return ss && ss.sessions;
  }
  const opened = () => { try { return Array.isArray(S.open) ? S.open : []; } catch (e) { return []; } }; // eslint-disable-line no-undef
  // 五碼 → {k: on / wait / ing 停止中 / dirty / off / unk 還不知道, at, by}。左欄那一位自己記著的(剛按關閉、剛再啟動)比上次讀到的新,先看它
  function run(c) {
    const code = String(c || ''), o = opened().find((x) => x && x.code === code), r = RUN.get(code);
    if (o && o.st !== 'ok') return { k: 'on' };
    if (o && o.stop === 'ing') return { k: 'ing' };
    if (o && o.stop) return { k: o.stop === 'dirty' ? 'dirty' : 'off', at: (r && r.at) || '', by: (r && r.by) || '' };
    if (bad >= 2) return !o && r && (r.k === 'off' || r.k === 'dirty') ? r : { k: 'unk' }; // 上次讀到就關著的照舊,左右兩邊才會一樣;說不準的是那時開著的
    if (o) return r && r.none ? r : { k: 'on' };
    return r || { k: 'on' };
  }
  // 關掉的、左欄 S.open 裡沒有的(重新整理以後就是這樣):只給左欄和「AI 在做什麼」畫,不放進 S.open(那會變成共同對話的成員)
  let G = [], GK = null;
  function gone() {
    const on = new Set(opened().map((o) => o.code));
    const lm = (b, m) => { try { return liveModel(b, m); } catch (e) { return m || ''; } }, pj = (id) => { try { return window.r40data.pjOf(id) || ''; } catch (e) { return ''; } }, nm = (c) => { try { return (SD.nm && SD.nm['a:' + c]) || ''; } catch (e) { return ''; } }; // eslint-disable-line no-undef
    const k = [...on].join() + '|' + L.map((s) => JSON.stringify([s.id, s.dirty, nm(s.code) || s.name, s.model, pj(s.id)])).join();
    if (k === GK) return G; GK = k;
    G = L.filter((s) => !on.has(s.code)).map((s) => ({ k: 'x-' + s.code, id: s.id, uid: s.uid, n: nm(s.code) || s.name, n0: s.name, code: s.code, brand: s.brand, mid: s.model, model: lm(s.brand, s.model), pj: pj(s.id), st: 'ok', stop: s.dirty ? 'dirty' : 'ed', gone: true }));
    return G;
  }
  const isOff = (o) => !!o && !!o.code && o.st === 'ok' && run(o.code).k === 'off';
  // 有人關著才寫兩個數;都開著回 '',照原本的「N 位 AI」
  function cnt(A) { const n = A.filter(isOff).length; return n ? `開著 ${A.length - n} · 已關閉 ${n}` : ''; }
  // 左欄收合的設定:讀 / 存 aibd page_prefs leftcol(不寫瀏覽器);舊 aibd 沒有這個名字(404)⇒ 這一頁照樣收得起來，重整就忘了，旁邊寫一句
  let F = { ...EMPTY }, FREV = null, FOLD_OLD = false;
  async function fLoad() { try { const j = await get('/api/v1/prefs/leftcol'); FREV = Number(j.revision) || 0; F = leftNorm(j.value); FOLD_OLD = false; } catch (e) { if (e && (e.status === 404 || e.status === 400)) FOLD_OLD = true; } }
  async function fSave(next) {
    F = leftNorm(next); redraw(true);
    if (FOLD_OLD || FREV == null) return;
    const put = (rev) => fetch('/api/v1/act', { method: 'POST', headers: tabH({ Authorization: 'Bearer ' + tok(), 'Content-Type': 'application/json' }), body: JSON.stringify({ type: 'prefs_set', name: 'leftcol', expected_revision: rev, value: F }), cache: 'no-store', credentials: 'omit' });
    try { let r = await put(FREV); if (r.status === 409) { await fLoad(); F = leftNorm(next); r = await put(FREV); } const j = await r.json().catch(() => ({})); if (r.ok) FREV = Number(j.revision) || FREV + 1; else if (r.status === 404) FOLD_OLD = true; }
    catch (e) { /* 存不進去:這一頁照樣收著 */ }
    redraw(true);
  }
  const shFold = () => F.shared === 'fold';
  const oldNote = () => (FOLD_OLD ? '<small class="dim r40foldold">這版 AIB 還不能記住收合，重整後會展開</small>' : '');
  function row() {
    const look = stopLook(L, F);
    const cn = L.filter((s) => !s.dirty).length || L.length; // 還沒停乾淨的在窗裡看得到,不算進「已關閉」的數
    if (look === 'none') return oldNote();
    if (look === 'slim') return `<div class="r40slim r40stops"><button type="button" class="wr r40stop" data-r40stop aria-haspopup="dialog" title="已關閉的 AI:按這裡看全部、一位一位再啟動"><b>已關閉</b><small>${cn}</small></button><button type="button" class="r40fold" data-r40stopfold aria-expanded="false" title="展開已關閉的 AI">▸</button></div>${oldNote()}`;
    return `<div class="r40stopw2"><button type="button" class="wr r40stop" data-r40stop aria-haspopup="dialog" title="已關閉的 AI:按這裡看全部、一位一位再啟動"><span class="r40stop-n" aria-hidden="true">${cn}</span><span class="an"><b>已關閉的 AI</b><small>${cn} 位 · 按這裡再啟動</small></span></button>`
      + '<button type="button" class="r40fold" data-r40stopfold aria-expanded="true" title="收合已關閉的 AI">▾</button><button type="button" class="r40quiet" data-r40stopall aria-haspopup="dialog" title="全部關閉:會先問你">✕</button></div>' + oldNote();
  }
  // S37:一位 AI 都沒開時(換版後就是這樣),「還沒有開 AI」那頁直接放這張卡
  function big() {
    if (!L.length) return '';
    return `<button type="button" class="r40stopbig" data-r40stop aria-haspopup="dialog"><b>${L.length} 位 AI 已關閉</b><span>這幾位沒有自己回來。按這裡看全部、一位一位開回來</span></button>`;
  }
  const say = (n) => (n ? `<br><small class="${n.kind === 'fail' ? 'bad' : n.kind === 'up' || n.kind === 'arch' ? 'ok' : 'dim'}" role="status">${esc(n.say)}</small>` + (n.err ? `<br><code class="r40stoperr">${esc(n.err)}</code>` : '') : '');
  // AI 頁(9ad07 12-16 Andy「AI 席位有些不見了」):一位人格的每一席都列出來,各自的狀態;停著的有自己的再啟動(跟上面的窗同一個 go)
  //   a = r40 people 的一位(a.s = 這位全部的席,{id 五碼, on, old, m, ai, at});full = 五碼 → 完整席 id
  // 排隊中(aeb5c REVIEW-r42n3 N):只有 chat 那一框的 ws.js __seatQueued 知道;跟 shell 的 qd 同一個來源(席的五碼)
  const queued = (id) => { const F = typeof document.querySelectorAll === 'function' ? document.querySelectorAll('iframe') : []; for (const f of F) { try { const q = f.contentWindow && f.contentWindow.__seatQueued; if (typeof q === 'function' && q(id)) return true; } catch (e) { /* 別的來源的框 */ } } return false; };
  function seats(a, full) {
    const S0 = (a && Array.isArray(a.s) ? a.s : []); if (!S0.length) return '';
    const li = S0.map((x) => { const id = (full && full[x.id]) || '', st = L.find((y) => y.id === id), n = note[id];
      const tag = x.on && queued(x.id) ? '<span class="dim">排隊中</span>' : x.on ? '<span class="ok">在跑</span>' : x.old ? '<span class="dim">已封存</span>' : '<span class="bad">已關閉</span>';
      const btn = st ? `<button class="s g" type="button" data-r40go="${esc(id)}" ${busy ? 'disabled' : ''}>${busy === id ? '再啟動中…' : '再啟動'}</button>` : '';
      return `<li><div><b class="num">${esc(x.id)}</b> ${tag}<br><small class="dim">${esc([x.ai, x.m, x.at].filter(Boolean).join(' · '))}</small>${say(n)}</div>${btn}</li>`; }).join('');
    return `<div class="r40seats" data-r40seats><h4>這位的席位 · ${S0.length} 席</h4><ul class="r40stopl">${li}</ul></div>`;
  }
  // AI 頁的側欄開著:清單或某一席的結果變了 ⇒ 重畫(按了才會變,R15)
  const side = () => { try { if (document.querySelector('#app [data-r40seats]') && typeof draw === 'function') draw(); } catch (e) { /* 下次畫 */ } }; // eslint-disable-line no-undef
  function item(s) {
    const n = note[s.id], m = MODE[s.mode] || '';
    return `<li><div><b>${esc(s.name)}</b> <span class="dim num">${esc(s.code)}</span><br><small class="dim">${esc([s.brand, s.model, m].filter(Boolean).join(' · '))}</small>`
      + say(n) + '</div>'
      + `<span class="r40stopb"><button class="s g" type="button" data-r40go="${esc(s.id)}" ${busy ? 'disabled' : ''}>${busy === s.id ? '再啟動中…' : '再啟動'}</button>`
      + `<button class="s" type="button" data-r40arch="${esc(s.id)}" ${busy ? 'disabled' : ''} title="收進封存:不刪資料，在 AI 頁找得回來;刪除只能在封存之後">${ask === s.id ? '確定封存?' : busy === 'arch:' + s.id ? '封存中…' : '封存'}</button></span></li>`;
  }
  function paint() {
    const box = document.getElementById('over'); if (!box) return;
    if (box.querySelector('[data-r40v]')) return; // 本人驗證窗在上面:等它收
    if (AL) { const h = allBox(), u = box.querySelector('.r40all .r40alll'), y = u ? u.scrollTop : 0; if (box.r40h === h && box.querySelector('.r40all')) return; /* 一樣就不重畫:名單不會自己捲回去 */
      const f = document.activeElement, k = f && box.contains(f) && f.dataset ? Object.keys(f.dataset)[0] : ''; box.innerHTML = h; box.r40h = h; { const v = y && box.querySelector('.r40alll'); if (v) v.scrollTop = y; } const b = k && box.querySelector(k === 'r40allgo' && AL.k !== 'ask' ? '[data-r40allno]' : `[data-${k.replace(/[A-Z]/g, (c) => '-' + c.toLowerCase())}]`); if (b) b.focus(); return; }
    const up = Object.keys(note).filter((k) => note[k].kind === 'up' && !L.some((s) => s.id === k)), ar = Object.keys(note).filter((k) => note[k].kind === 'arch' && !L.some((s) => s.id === k));
    // 9ad07 12-16:跟 r40 其他深色窗同一套(設計稿的 .box.sp:深底、金邊、header 右上關閉);換版不關席、席會自己回來(Andy 新規),這裡只放沒回來的
    box.innerHTML = `<div class="ov"><div class="box sp r40stopw" role="dialog" aria-modal="true" aria-labelledby="r40st"><header><div><h2 id="r40st">已關閉的 AI · ${L.length} 位</h2>`
      + '<span class="dim sm">這幾位沒有自己回來,按再啟動把它開回來;完全權限的要你按指紋</span></div><button class="s" type="button" data-r40stopx>關閉</button></header>'
      + (L.length ? `<ul class="r40stopl">${L.map(item).join('')}</ul>` : '<p>沒有已關閉的 AI 了。</p>')
      + (up.length ? `<p class="ok sm">剛開起來:${up.map((k) => esc(five(k))).join('、')}(在左欄)</p>` : '')
      + (ar.length ? `<p class="ok sm">已封存:${ar.map((k) => esc(five(k))).join('、')}(在 AI 頁找得回來)</p>` : '')
      + '</div></div>';
  }
  // c = 五碼:游標停在那一位的「再啟動」
  async function show(c) { open = true; paint(); try { await load(); } catch (e) { /* 讀不到就用上次的 */ } paint(); const s = c && L.find((x) => x.code === c), b = (s && document.querySelector(`#over [data-r40go="${s.id}"]:not([disabled])`)) || document.querySelector('#over [data-r40go]:not([disabled]),#over [data-r40stopx]'); if (b) { b.focus(); if (s && b.scrollIntoView) b.scrollIntoView({ block: 'nearest' }); } }
  function shut() { if (AL && AL.k === 'run') { AL.halt = true; paint(); return; } AL = null; open = false; const box = document.getElementById('over'); if (box && box.querySelector('.r40stopw')) box.innerHTML = ''; }
  const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
  // 回這一次的結果 {kind, say}(AI 頁「開 AI」選了停著的舊席也走這裡,9ad07 12-16 aeb5c Low 附帶):
  //   清單裡沒有它 ⇒ 先讀一次;還是沒有 = 它沒停著(在跑)⇒ up
  // withModel(id, set)(r40-data.js「一起開啟」):停著的席選了別的模型 ⇒ 下一次 go(id) 改送它(seat_model_set 寫好模型就用新的開起來),不送 seat_restart,兩個都送會開兩次;後面照樣看它有沒有真的開起來。用一次就拿掉
  const SETS = new Map(), withModel = (id, set) => { SETS.set(id, set); };
  async function go(id, sent) {
    const set = SETS.get(id); SETS.delete(id);
    if (busy) return { kind: 'fail', say: '另一位正在再啟動,等它好了再按' };
    let s = L.find((x) => x.id === id);
    if (!s) { let read = true; try { await load(); } catch (e) { read = false; /* 用上次的 */ } s = L.find((x) => x.id === id); if (!s && set && !read) return { kind: 'fail', say: '讀不到它現在有沒有在跑,沒有送出' };
      if (!s && set) { try { return { kind: 'up', say: (await set()).say, model: 'ok' }; } catch (e) { return { kind: 'up', say: (e && e.say) || '沒有回應', model: 'bad', busy: !!(e && e.busy), code: (e && e.code) || '' }; } } // 它其實在跑:換不成也還是在跑
      if (!s) return { kind: 'up', say: '在跑' }; }
    busy = id; delete note[id]; paint(); side();
    const t0 = Date.now();
    let sid = '';
    try {
      const r = set ? await set() : await window.r40owner.act('seat_restart', { seat_id: id, idem_key: 'r40stop-' + five(id) + '-' + t0.toString(36) }, '再啟動 ' + s.name + '(' + s.code + ')', [['之後', '同一席開新的一段;Claude 席接回原本的對話']]);
      sid = (r && r.session_id) || '';
      note[id] = { kind: 'wait', say: '啟動中' };
    } catch (e) {
      const said = window.r40owner && window.r40owner.said(e);
      const RS = { seat_running: '這一席已經在跑了', seat_archived: '這一席已封存,不能再啟動', seat_not_found: '找不到這一席' };
      note[id] = { kind: 'fail', code: (e && e.code) || '', say: (e && e.say) || said || (e && e.code === 'restart_refused' ? '開不起來:' + refusedWhy(e.body && e.body.message) : '沒有再啟動:' + (RS[e && e.code] || (e && e.code) || '讀不到原因')) };
      busy = ''; paint(); side(); return note[id];
    }
    busy = ''; paint(); side();
    if (typeof sent === 'function') sent(); // 送出去了:一起開啟時下一位可以送了(r40-data rsGo;aeb5c L3)
    for (const ms of [2000, 3000, 5000]) {
      await wait(ms);
      let ss = null; try { ss = await load(); } catch (e) { continue; }
      const v = verdict(ss, id, t0, Date.now(), sid);
      if (v.kind === 'fail' && v.sid) { try { v.err = errLine(await get('/api/v1/sessions/' + encodeURIComponent(v.sid) + '/output?after=0&limit=200')); } catch (e) { /* 讀不到就只寫白話 */ } }
      note[id] = v;
      if (v.kind === 'up') { try { if (typeof window.R40_LIVE === 'function') window.R40_LIVE(id, s.uid, s.brand, s.model); } catch (e) { /* 左欄下次讀到 */ } }
      redraw(); side();
      if (v.kind === 'up' || v.kind === 'fail') return v;
    }
    return note[id] || { kind: 'wait', say: '還沒看到它開起來' };
  }
  // 封存(Andy「能對停著的 AI 關閉」;9ad07:走現有封存，在 AI 頁找得回來、不刪資料):按一次變「確定封存?」,再按才送
  let ask = '';
  async function arch(id) {
    if (busy) return;
    if (ask !== id) { ask = id; paint(); return; }
    const s = L.find((x) => x.id === id); ask = ''; if (!s || !window.r40owner) return;
    busy = 'arch:' + id; paint();
    try { await window.r40owner.act('seat_archive', { seat_id: id, idem_key: 'r40arch-' + five(id) + '-' + Date.now().toString(36) }, '封存 ' + s.name + '(' + s.code + ')', [['之後', '不再列在已關閉的 AI 裡;在 AI 頁找得回來，資料不刪']]); ARCH.add(id);
      note[id] = { kind: 'arch', say: '已封存' }; } // 封存不是開起來(aeb5c r44 L1 f-22):自己一種，不算進「剛開起來」
    catch (e) { const said = window.r40owner.said && window.r40owner.said(e); note[id] = { kind: 'fail', say: '沒有封存:' + (said || (e && e.code) || '讀不到原因') }; }
    busy = ''; try { await load(); } catch (e) { /* 用上次的 */ } redraw(true);
  }
  // 紅框的 ✕(Andy 12-23「這個停著的 AI 的最右方的 X，點下去就是問關閉全部的語意，其他沒開起來的全關閉，讓紅框消失」):先問,按確定才一位一位送現有的 seat_archive(收起來、不能再啟動)。
  //   只關窗上列出來、按下確定那一刻重讀還是關著的;自己又開起來的、在排隊的、還沒停乾淨的都不動,寫出是誰;窗開著時才停下來的也不算。中途關掉頁面 = 剩下的照樣列著
  let AL = null; // {k: read 讀名單 / ask 問 / run 送 / end 結果, L 要關的, n 關好幾位, bad 沒關成的, up 自己開起來的, wet 還沒停乾淨的, off 讀不到, halt, more 名單全部攤開, t0 這一次的 idem_key}
  const ARCH = new Set(), STOPS = ['pair_carried', 'reconfirm_failed', 'owner_check_unavailable']; // ARCH = 這一頁關掉的:封存回不來,晚回來的舊清單不能把它們放回紅框
  const still = (s) => !!s && !s.dirty && run(s.code).k === 'off' && !queued(s.code), focNo = () => { const b = document.querySelector('#over [data-r40allno]'); if (b) b.focus(); };
  function closed(s) { // 關好的:紅框、左欄、AI 頁馬上一致,不用等重新整理
    ARCH.add(s.id); L = L.filter((x) => x.id !== s.id);
    try { for (const p of window.r40data.D.people || []) for (const x of p.s || []) if (x.id === s.code) { x.old = true; x.on = false; } } catch (e) { /* 下次讀到 */ }
    try { const o = S.open.find((x) => x.code === s.code && x.stop); if (o) { S.open.splice(S.open.indexOf(o), 1); if (S.room === o.k) S.room = ''; } } catch (e) { /* 左欄還沒好 */ } // eslint-disable-line no-undef
  }
  async function allAsk() {
    if (busy) return; if (AL) { open = true; paint(); focNo(); return; } const me = AL = { k: 'read', L: [], n: 0, bad: [], up: [], wet: [], halt: false }; open = true; paint();
    let ok = true; try { await load(); } catch (e) { ok = false; } if (AL !== me) return;
    me.k = 'ask'; me.unread = !ok; me.L = ok ? L.filter(still) : []; me.wet = ok ? L.filter((s) => !still(s)) : []; redraw(); paint(); focNo();
  }
  // 按下確定那一刻(和後來每次重讀)它是什麼:還關著 / 又開起來(或在開)/ 還沒停乾淨 / 已經關閉了(別的分頁、或上一次其實有關成)
  const what = (id, code) => { const s = L.find((x) => x.id === id); if (s) return still(s) ? 'still' : 'wet'; const k = RUN.has(code) ? run(code).k : 'gone'; return !ARCH.has(id) && (k === 'on' || k === 'wait') ? 'up' : 'gone'; };
  async function allGo() {
    const me = AL; if (!me || busy || !(me.k === 'ask' || me.k === 'end') || !window.r40owner) return; const was = me.bad, end = me.k === 'end', list = end ? was.map((x) => x.s) : me.L; if (!list.length) return;
    busy = 'all'; me.t0 = me.t0 || Date.now().toString(36); Object.assign(me, { k: 'run', bad: [], i: 0, m: list.length, halt: false, off: false }, end ? {} : { up: [], wet: [] }); paint();
    let ok = true; try { await load(); } catch (e) { ok = false; }
    if (!ok) { busy = ''; Object.assign(me, end ? { k: 'end', bad: was, off: true } : { k: 'ask', unread: true, L: [] }); paint(); focNo(); return; }
    for (const s of list) {
      if (me.halt) { me.bad.push({ s, say: '還沒送' }); continue; }
      const w = what(s.id, s.code); if (w !== 'still') { me.i++; if (w === 'gone') { me.n++; closed(s); } else me[w].push(s); continue; }
      try { await window.r40owner.act('seat_archive', { seat_id: s.id, idem_key: 'r40all-' + five(s.id) + '-' + me.t0 }, '關閉 ' + s.name + '(' + s.code + ')', [['之後', '不能再啟動;在「AI」頁找得到']]); me.n++; closed(s); redraw(); }
      catch (e) { const c = (e && e.code) || '', said = window.r40owner.said && window.r40owner.said(e); me.bad.push({ s, say: c === 'seat_busy' ? '它還沒停乾淨，沒有關' : c === 'seat_not_found' ? '找不到這一席' : said || (c ? '沒有關成(' + c + ')' : '連不上 AIB，沒有關') });
        if (/^finger_/.test(c) || STOPS.includes(c) || (e && e.status === 401) || (!c && !(e && e.status))) me.halt = true; } // 連不上、你按了取消、配對失效:後面的不再一位一位送
      me.i++; if (AL === me) paint();
    }
    busy = ''; try { await load(); me.bad = me.bad.filter(({ s }) => { const w = what(s.id, s.code); if (w === 'still') return true; if (w === 'gone') { me.n++; closed(s); } else me[w].push(s); return false; }); } catch (e) { /* 讀不到:照剛才送的結果 */ } me.k = 'end'; redraw(true); focNo();
  }
  const logo = (b) => { try { return window.r40sort.logo(b, true); } catch (e) { return ''; } };
  const chip = (s) => `<li>${logo(s.brand)}<b title="${esc(s.name)}">${esc(s.name)}</b> <span class="dim num">${esc(s.code)}</span></li>`;
  function allBox() {
    const a = AL, btn = (k, w, c, no) => `<button type="button" class="s${c || ''}" data-${k}${no ? ' disabled' : ''}>${w}</button>`, sm = (w) => `<p class="dim r40alls">${w}</p>`, who = (T, w) => (T.length ? sm(w) + `<ul class="r40alll">${T.map(chip).join('')}</ul>` : '');
    let t = '正在看現在有哪幾位…', b = '', f = btn('r40allno', '取消');
    if (a.k === 'ask' && a.unread) { t = '讀不到現在有哪幾位，還沒有關任何一位'; f = btn('r40allno', '取消') + btn('r40allre', '再讀一次', ' g'); }
    else if (a.k === 'ask' && !a.L.length) { t = '現在沒有可以關閉的'; b = who(a.wet, '還沒停乾淨或正在排隊，這次不動：'); f = btn('r40allno', '好', ' g'); }
    else if (a.k === 'ask') {
      const cut = a.more || a.L.length <= 7 ? a.L.length : 6;
      t = `要把這 ${a.L.length} 位全部關閉嗎？`;
      b = '<p>做好的東西都留著，在「AI」頁找得到它們。</p><p><b>關掉就開不回來，</b><span>要找同一位得另開一席。</span></p>'
        + `<ul class="r40alll${a.more ? ' all' : ''}">${a.L.slice(0, cut).map(chip).join('')}${a.L.length > cut ? `<li class="r40allm"><button type="button" data-r40allmore aria-expanded="false">還有 ${a.L.length - cut} 位</button></li>` : ''}</ul>`
        + (a.wet.length ? sm(`還有 ${a.wet.length} 位沒停乾淨或正在排隊，這次不動`) : '');
      f = '<p class="dim r40alls">「先不提醒」只收起紅框，之後還能再啟動。</p>' + btn('r40stopquiet', '先不提醒', ' r40allq') + btn('r40allno', '取消', ' g') + btn('r40allgo', '全部關閉', ' red');
    } else if (a.k === 'run') { t = a.halt ? '這一位關完就停…' : `關閉中… ${a.i} / ${a.m}`; b = `<progress max="${a.m}" value="${a.i}"></progress>`; f = btn('r40allno', '停下來', '', a.halt); }
    else if (a.k === 'end') {
      const nb = a.bad.length;
      t = nb ? `關閉了 ${a.n} 位，還有 ${nb} 位沒有關` : a.n ? `${a.n} 位都關閉了` : '沒有要關閉的了';
      b = (a.off ? '<p>讀不到現在的狀況，這次沒有送出。</p>' : '') + (nb ? `<ul class="r40alll bad">${a.bad.map((x) => chip(x.s).replace('</li>', () => `<small>${esc(x.say)}</small></li>`)).join('')}</ul>` : '')
        + who(a.up, '自己又開起來了，沒有動：') + who(a.wet, '還沒停乾淨或正在排隊，這次不動：');
      f = btn('r40allno', '好', nb ? '' : ' g') + (nb ? btn('r40allgo', '再試一次', ' g') : '');
    }
    return `<div class="ov"><div class="box r40stopw r40all" role="dialog" aria-modal="true" aria-labelledby="r40st"><h2 id="r40st" role="status">${t}</h2>${b ? `<div class="r40allb">${b}</div>` : ''}<div class="r40allf">${f}</div></div></div>`;
  }
  document.addEventListener('click', (e) => {
    const t = e.target && e.target.closest ? e.target : null; if (!t) return;
    if (t.closest('[data-r40stopall]')) { e.preventDefault(); e.stopImmediatePropagation(); allAsk(); return; }
    if (t.closest('[data-r40allgo]')) { e.preventDefault(); e.stopImmediatePropagation(); allGo(); return; }
    if (t.closest('[data-r40allre]')) { e.preventDefault(); e.stopImmediatePropagation(); AL = null; allAsk(); return; }
    if (t.closest('[data-r40allmore]')) { e.preventDefault(); e.stopImmediatePropagation(); if (AL) { AL.more = true; paint(); focNo(); } return; }
    if (t.closest('[data-r40allno]')) { e.preventDefault(); e.stopImmediatePropagation(); if (!(AL && AL.k === 'run' && e.detail > 1)) shut(); return; } // 連按兩下「全部關閉」,第二下落在同一個位置的「停下來」:不算
    if (t.closest('[data-r40stopfold]')) { e.preventDefault(); e.stopImmediatePropagation(); { const op = F.stopped === 'fold' || stopLook(L, F) === 'slim'; fSave({ ...F, stopped: op ? 'open' : 'fold', quiet: op ? [] : F.quiet }); } return; }
    if (t.closest('[data-r40stopquiet]')) { e.preventDefault(); e.stopImmediatePropagation(); if (AL) shut(); fSave({ ...F, quiet: L.map((x) => x.code) }); return; }
    if (t.closest('[data-r40shfold]')) { e.preventDefault(); e.stopImmediatePropagation(); fSave({ ...F, shared: F.shared === 'fold' ? 'open' : 'fold' }); return; }
    { const a = t.closest('[data-r40arch]'); if (a) { e.preventDefault(); e.stopImmediatePropagation(); arch(a.dataset.r40arch); return; } }
    { const x = t.closest('[data-room^="x-"]'); if (x) { e.preventDefault(); e.stopImmediatePropagation(); show(x.dataset.room.slice(2)); return; } } // 左欄關掉的那一位(重新整理以後):打開這個窗,它那一列有再啟動
    if (t.closest('[data-r40stop]')) { e.preventDefault(); e.stopImmediatePropagation(); show(); return; }
    const g = t.closest('[data-r40go]'); if (g) { e.preventDefault(); e.stopImmediatePropagation(); go(g.dataset.r40go); return; }
    if (t.closest('[data-r40stopx]')) { e.preventDefault(); e.stopImmediatePropagation(); shut(); }
  }, true);
  document.addEventListener('keydown', (e) => { if (e.key === 'Enter' && e.repeat && AL && AL.k === 'run') { e.preventDefault(); return; } /* 按著 Enter 不放:不會按到「停下來」 */ if (e.key === 'Escape' && open && !document.querySelector('#over [data-r40v]')) { e.preventDefault(); e.stopImmediatePropagation(); shut(); } }, true);
  window.r40stop = { row, big, seats, go, show, withModel, shFold, run, gone, isOff, cnt, get, load: () => load().then((ss) => { redraw(); return ss; }, () => null), _t: api, _f: () => ({ F, FOLD_OLD }) };
  Promise.all([load(), fLoad()]).then(() => redraw(true), () => {});
})();
