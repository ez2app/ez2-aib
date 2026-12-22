// r40 派工單(uiux 3):開席視窗變成「交給誰、要它做什麼、可以做到哪裡」,其他設定收在「進階」。shell.js 的 review() 改叫 draw()。
//   送出:每一位各自送,一位失敗不擋別位。開席、再啟動、換模型都走 r40-data.js 的 openAll(take() 把每一位的權限和要做的事交過去);
//     第一句等它真的開始了才送,只用 seat_input 給那一席(沒有「送給大家」的路)。202 = 已收下,不重送;排隊就等;結果不明先看紀錄,看得到就不再送。
//     aibd 的 seat_input 不拿 idem_key 擋重複:擋重複只靠看紀錄;讀不到紀錄時再送可能收到兩次,卡上要寫。
//   上鎖時什麼都不畫,解鎖後的第一次 draw() 再補。沒開成的那幾位先停在 PARK,不放進正在寫的那一張,下次打開才併進來。
//   字:還沒送的留在這個分頁(重新整理、重新配對都放回來),送出就清。像密碼的那一行不留。
//   權限先選好的:這個人格上次那一種;沒開過的「沙盒開發」;這台不能開的、讀不到的先選「討論研究」並寫原因。完全權限每次都要本人驗證。
//   看能力表:capabilities.open_modes [{mode, open, why}] 有就照它;沒有就看 preview、input_modes;都沒有 = 不知道,先選討論研究。
//   頁面不輪詢:席開始跑由 R40_SESS 交過來;只有「開了但還不能收字」才隔幾秒單次再試,最多 8 次。
(function () {
  'use strict';
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const five = (id) => String(id || '').replace(/^seat_/, '').slice(0, 5);
  const BN = { claude: 'Claude', codex: 'Codex', copilot: 'Copilot', grok: 'Grok', agy: 'Antigravity' };
  const NM = { safe: '討論研究', work: '沙盒開發', dgrs: '完全權限' };
  const WHAT = { safe: '只能聊天，不會改檔', work: '可以改檔，但只改它自己的資料夾；不用指紋', dgrs: '整台電腦都能動；每位按一次指紋' };
  const NO = { win: 'Windows 還沒有沙盒，先不能選', needs_switch: '這台電腦還不能從頁面開這一種', preview: '預覽裡不能開完全權限', no_sandbox: '這台電腦還沒有沙盒，先不能選' };

  // ---------- 純函式(ws-static 在 vm 裡實跑) ----------
  /** 這台電腦哪幾種開得成:'' = 可以,字 = 原因。unk = aibd 沒說。no = 這一頁剛剛被擋過的 */
  function modesOf(ver, os, no) {
    const C = (ver && ver.capabilities) || null, L = C && Array.isArray(C.open_modes) ? C.open_modes : null, out = { safe: '', work: '', dgrs: '', unk: false };
    if (L) for (const k of ['work', 'dgrs']) { const x = L.find((y) => y && y.mode === k); out[k] = x && x.open === true ? '' : NO[x && x.why] || '不能用，原因 AIB 沒說清楚'; }
    else {
      if (C && Array.isArray(C.input_modes)) { if (ver.preview !== true && !C.input_modes.includes('dgrs')) out.work = out.dgrs = NO.needs_switch; } else out.unk = true;
      if (ver && ver.preview === true) out.dgrs = NO.preview;
      if (os === 'win') out.work = NO.win;
    }
    if (no && no.work) out.work = out.work || NO.needs_switch;
    if (no && no.dgrs) out.dgrs = out.dgrs || NO.needs_switch;
    return out;
  }
  /** 這一位能不能用這一種:'' / 'machine' / 'claude' 只有 Claude / 'box' 這一家在這台沒有沙盒。prov = capabilities.providers 的那一列 */
  function noFor(k, M, brand, prov) {
    if (k === 'safe') return '';
    if (M[k]) return 'machine';
    if (k === 'dgrs' && brand !== 'claude') return 'claude';
    if (prov && Array.isArray(prov.modes) && !prov.modes.includes(k)) return k === 'work' ? 'box' : 'claude';
    return '';
  }
  /** 先選好哪一種,和為什麼不是它本來要的。a.s = 這個人格的席 [{at, mode}];管主機、管網站的不算(當第一次);封存的只在沒有別的時候才看 */
  function dflt(a, M, prov) {
    const H = a.s || [], up = H.filter((y) => !y.old), x = (up.length ? up : H.slice()).sort((p, q) => (String(p.at) < String(q.at) ? 1 : -1))[0], first = !x || x.mode === 'host' || x.mode === 'site';
    if (!first && !NM[x.mode]) return { m: 'safe', why: 'unread' };
    let want = first ? 'work' : x.mode; if (want === 'dgrs' && a.brand !== 'claude') want = 'work';
    if (first && M.unk && !M.work) return { m: 'safe', why: 'unk' };
    const no = noFor(want, M, a.brand, prov); if (!no) return { m: want, why: '' };
    if (want === 'dgrs' && !noFor('work', M, a.brand, prov)) return { m: 'work', why: 'lower' };
    return { m: 'safe', why: no === 'box' ? 'box' : M.work === NO.win ? 'win' : 'machine' };
  }
  /** 最下面那一行和主按鈕。V = 每一位 {n, kind: open / back / new, stop 紅框, bad 權限不能用, fp 要指紋, text, swap 改了模型},lim = 指紋額度用完到幾點(字) */
  function plan(V, lim) {
    const N = V.length, ne = V.filter((v) => v.kind !== 'open'), h = V.some((v) => v.text), fg = V.filter((v) => v.fp).length, miss = h && N > 1 ? V.filter((v) => !v.text) : [], sw = V.some((v) => v.kind === 'open' && v.swap);
    const btn = !N ? '只開啟' : ne.length ? (h ? '開啟並交辦' : `只開啟 ${ne.length} 位`) : h ? '交辦' : sw ? '只換模型' : '先寫要做什麼';
    const no = (say) => ({ go: false, btn, say, fg });
    if (!N) return no('先點一位 AI');
    if (V.some((v) => v.stop)) return no('先處理上面紅框那一項');
    if (V.some((v) => v.bad === 'tpl')) return no('剛才選的範本現在不能用，重新選一種');
    if (V.some((v) => v.bad === 'tplc')) return no('選的範本改過了，再點一次才用新的');
    if (V.some((v) => v.bad)) return no('有一位不能用這種權限，換一種');
    if (fg && lim) return no(`確認的次數用完了，${lim} 後再按`);
    const say = miss.length ? { miss: miss.map((v) => v.n).join('、') } : fg ? `要按 ${fg} 次指紋` : ne.length ? (V.some((v) => v.kind === 'open') ? '不用按指紋。已經開著的直接交給它，不會另開一位' : '不用按指紋') : N > 1 ? '它們已經開著，直接交給它們，不會另開' : '它已經開著，直接交給它，不會另開一位';
    return { go: ne.length > 0 || h || sw, btn, say, fg };
  }
  /** 跟 ws.js 同一條:像密碼或鑰匙的字 */
  const SECRETISH = (() => {
    const PRE = /(sk-[A-Za-z0-9_-]{16,}|gh[pousr]_[A-Za-z0-9]{20,}|xox[abpr]-[A-Za-z0-9-]{10,}|AKIA[0-9A-Z]{16}|eyJ[A-Za-z0-9_-]{20,}\.[A-Za-z0-9_-]{10,})/, LONG = /[A-Za-z0-9+/_-]{40,}/;
    const PATH = /^["'`(<\[]*(\/|~\/|\.\/|[A-Za-z]:\\)/, WS = /[\t\n\v\f\r \u0085\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]+/;
    const OPEN = /^["'`(<\[]+/, CLOSE = /["'`)>\]]+$/, B64 = /^[A-Za-z0-9+/=]*$/;
    const MIXED = (g) => [...g].length >= 16 && !g.includes('.') && /[A-Z]/.test(g) && /[a-z]/.test(g) && /[0-9]/.test(g);
    const isPath = (w) => PATH.test(w) && !B64.test(w.replace(OPEN, '').replace(CLOSE, ''));
    return { test: (s) => { const t = String(s == null ? '' : s); return PRE.test(t) || t.split(WS).some((w) => (isPath(w) ? w.split(/[/\\]/).some((g) => LONG.test(g) || MIXED(g)) : LONG.test(w))); } };
  })();
  const clean = (t) => { let n = 0; const v = String(t || '').split('\n').filter((l) => { if (SECRETISH.test(l)) { n++; return false; } return true; }).join('\n'); return { v: v.trim() ? v : '', n }; };
  /** 還沒送的字收成一份:{v: {txt, split, each, held: [人格]} 或 null, secret 有幾行像密碼沒收}。jobs = 按下去了、還沒送進去的 */
  function pack(X, jobs) {
    let secret = 0; const put = (t) => { const c = clean(t); secret += c.n; return c.v; };
    const o = { txt: put(X.txt), split: !!X.split, each: {}, held: [] };
    for (const [u, t] of Object.entries(X.each || {})) { const v = put(t); if (v) o.each[u] = v; }
    for (const j of jobs || []) { const v = put(j.text); if (v) { const d = o.each[j.u]; o.each[j.u] = d && d !== v ? `${v}\n${d}` : v; if (!o.held.includes(j.u)) o.held.push(j.u); } }
    if (secret) o.secret = secret;
    return { v: o.txt || Object.keys(o.each).length || secret ? o : null, secret };
  }

  // 第一句:一件一把 idem_key,重試都用同一把(只給紀錄對,aibd 不靠它擋重複)。st:wait 還沒送 / going 送出中 / sent 送到了 / unsure 不知道有沒有送到 / no 被拒 / stuck 一直還不能收
  //   dep = {act, seen(j) 看紀錄裡有沒有(true / false / null 讀不到), later(ms, f), tell(j)}
  const WAITS = ['seat_not_running', 'seat_queued', 'seat_starting', 'seat_input_busy', 'seat_in_turn', 'seat_swapping'], GAP = [2, 4, 8, 15, 30, 30, 30, 30], LOOK = 8000;
  function mail(dep) {
    const Q = [], done = (j) => { const i = Q.indexOf(j); if (i >= 0) Q.splice(i, 1); };
    const mine = (j) => /^seat_[A-Za-z0-9_-]+$/.test(j.sid || '') && !!j.code && five(j.sid) === j.code;
    // 一件只有一個計時;被 sessions 叫起來的那幾次不算次數
    const arm = (j) => { if (j.tm) return; const t = j.tm = {}; dep.later(GAP[j.tries] * 1000, () => { if (j.tm !== t) return; j.tm = null; send(j, true); }); };
    async function send(j, timed) {
      if (j.st !== 'wait') return;
      if (!mine(j)) { j.st = 'no'; j.why = 'who'; dep.tell(j); return; } // 對不上是哪一席:不送
      j.st = 'going';
      try { await dep.act({ type: 'seat_input', seat_id: j.sid, text: j.text, idem_key: j.key }); j.st = 'sent'; done(j); } catch (e) {
        const c = (e && e.code) || '';
        if (e && e.status === 409 && WAITS.includes(c)) { // aibd 說這幾種都沒有寫進去
          j.st = 'wait'; j.q = c === 'seat_queued'; j.turn = c === 'seat_in_turn';
          if (j.q || j.turn) j.tm = null; /* 等下一次 sessions 再送 */ else { if (timed) j.tries++; if (j.tries >= GAP.length) { j.st = 'stuck'; j.why = c; } else arm(j); }
        } else if (!e || !e.status || e.status >= 500) { j.st = 'unsure'; dep.later(LOOK, () => look(j)); return; } // 不知道有沒有寫進去:先等它寫完,再看紀錄,不直接重送
        else { j.st = 'no'; j.why = c; }
      }
      dep.tell(j);
    }
    async function look(j) { if (j.st !== 'unsure') return null; const r = await dep.seen(j); if (j.st !== 'unsure') return null; j.blind = r !== true && r !== false; if (r === true) { j.st = 'sent'; done(j); } dep.tell(j); return r; }
    return { Q, send, look,
      /** run:它已經在跑 / 'q' 在排隊 / 其他 = 剛開,還不知道 */
      hold(j, run) { j.tries = 0; j.tm = null; j.st = 'wait'; j.q = run === 'q'; if (!Q.includes(j)) Q.push(j); if (run === true) return send(j); if (!j.q) arm(j); return Promise.resolve(); },
      /** 你按了「再送一次」:結果不明的先看紀錄,看到了就不送;被拒的、一直不能收的用同一把再送 */
      async again(j) { if (j.st === 'unsure') { const r = await look(j); if (r === true || j.st !== 'unsure') return; } if (!['unsure', 'no', 'stuck'].includes(j.st)) return; j.st = 'wait'; j.tries = 0; j.tm = null; j.why = ''; await send(j); },
      /** sessions 新到舊:它開始跑了就送;它沒等到就停了 = 沒有送 */
      sess(L) { for (const j of Q.slice()) { if (j.st !== 'wait') continue; const x = (Array.isArray(L) ? L : []).find((y) => y && y.seat_id === j.sid); if (!x) continue; if (x.ended_at == null) { if (x.state === 'running') send(j); else j.q = x.state === 'pending'; } else if (Date.parse(x.ended_at) > j.at) { j.st = 'no'; j.why = 'ended'; dep.tell(j); } } },
      drop: done };
  }
  const api = { modesOf, noFor, dflt, plan, clean, pack, mail, NM, NO, SECRETISH };
  if (typeof module === 'object' && module.exports) { module.exports = api; return; }

  // ---------- 外框 ----------
  /* global S, SD, CW, AIS, ROLES, FL, T, brain, modelName, pickSeat, pickBrand, pjAuto, pjAI, first, fd, hint, lkn, sst, qd, draw, notify, close, to, openAll, osKind, sdDraw */
  const D = { act: null, get: null, ver: () => null, refresh: null }, KEY = 'aib.r40.dispatch', $o = () => document.getElementById('over');
  const later = (ms, f) => { const t = setTimeout(f, ms); if (t && t.unref) t.unref(); return t; };
  const say40 = (s) => (window.r40i18n && typeof window.r40i18n.t === 'function' ? window.r40i18n.t(s) : s);
  const fresh = () => ({ txt: '', each: {}, split: false, md: {}, tp: {}, tr: {}, repo: {}, dig: {}, cv: '', more: false, all: false, say: null, lim: 0, no: {}, nl: {}, ql: {}, seat: {}, card: null, back: '', box: '', keep: false });
  let X = fresh(), MP = null, TAKE = null, WANT = null, limT = 0, PARK = [], PEND = {}, COMP = null, LATE = false; // MP:我自己畫的小選單(權限、在哪裡做、用哪個帳號)
  const FULL = () => window.R40_FULL || {};
  const rnd = () => (window.crypto && crypto.randomUUID ? crypto.randomUUID() : Date.now().toString(36) + Math.random().toString(16).slice(2));
  const bot = (b) => !!(window.r40bot && window.r40bot.isBot(b)), prov = (b) => { const C = (D.ver() || {}).capabilities; return ((C && Array.isArray(C.providers) && C.providers) || []).find((p) => p && p.id === b) || null; };
  const M = () => modesOf(D.ver(), typeof osKind === 'function' ? osKind() : '', X.no);
  const runK = (c) => (window.r40stop && window.r40stop.run ? window.r40stop.run(c).k : 'on');
  const picks = () => S.A.filter((a) => S.as.has(a.u));
  /** 只選一位、他自己有一份字:框裡就是那一份(清空了也還是那一份,X.box) */
  const own = (u, n) => (X.split && n > 1) || (n === 1 && (!!(X.each[u] || '').trim() || X.box === u));
  const textOf = (u, n) => { const t = own(u, n) ? X.each[u] || '' : X.txt; return t.trim() ? t : ''; };
  /** 放一份字給這一位;他本來有別的字就接在後面,不蓋掉 */
  const put = (u, t) => { const o = X.each[u] || ''; X.each[u] = o.trim() && o !== t ? `${t}\n${o}` : t; };
  const whenS = (t) => (window.r40src && window.r40src.when ? window.r40src.when(t) : '');

  /** 這一位現在怎樣:開著 / 要接回哪一席 / 開新的;能不能開、權限、要不要指紋 */
  function view(a, m = M(), n = 1) {
    const row = S.open.find((o) => o.code === a.seat && o.st !== 'bad'), sx = (a.s || []).find((x) => x.id === a.seat);
    const live = a.seat !== 'new' && ['on', 'wait', 'unk'].includes(runK(a.seat)) && (!!row || !!(sx && sx.on)), kind = a.seat === 'new' ? 'new' : live ? 'open' : 'back', P = prov(a.brand), b = bot(a.brand);
    const v = { a, u: a.u, n: a.n, kind, brand: a.brand, bot: b, row, text: textOf(a.u, n), swap: !!(window.r40model && window.r40model.swap && window.r40model.swap(a)), stop: null, bad: '', fp: false, why: '', repo: '' };
    if (kind === 'new') {
      const d = b ? { m: 'safe', why: '' } : dflt(a, m, P), w = X.md[a.u]; v.mode = !b && w && !noFor(w, m, a.brand, P) ? w : d.m; v.why = w === v.mode ? '' : d.why;
      v.bad = b ? '' : noFor(v.mode, m, a.brand, P); v.repo = repoOf(a, v.mode); v.fp = v.mode === 'dgrs' || !!v.repo;
      const tu = !b && X.tp[a.u], t = tu && TPL() ? TPL().of(tu) : null;
      if (tu) { v.tpl = t || { uid: tu, name: '', on: [] }; v.why = ''; v.repo = ''; if (TPL() && TPL().usable(t)) { v.mode = t.base; v.bad = noFor(t.base, m, a.brand, P) || (TPL().noBrand(t, a.brand) ? 'tplb' : ''); v.fp = TPL().asks(t); if (!v.bad && t.rev !== X.tr[a.u]) v.bad = 'tplc'; } else v.bad = 'tpl'; }
    } else { v.mode = (sx && sx.mode) || ''; v.fp = (kind === 'back' && ['dgrs', 'host', 'site'].includes(v.mode)) || (kind === 'open' && !!(window.r40model && window.r40model.asks && window.r40model.asks(a))); }
    if (kind === 'open') { const f = window.r40src && window.r40src.full && !b ? window.r40src.full(a.seat) : null; if (f && f.at && !f.why) v.stop = { k: 'quota', at: f.at }; } else {
      const q = window.r40src && window.r40src.brand ? window.r40src.brand(a.brand) : null, t = Date.now() / 1000, ql = X.ql[a.brand];
      if (b ? window.r40bot.hint(a.brand) : P && P.open === false && P.reason !== 'not_logged_in') v.stop = { k: 'off', why: b ? window.r40bot.hint(a.brand) : String((P && P.reason) || '') };
      else if (X.nl[a.brand] || (P && P.reason === 'not_logged_in' && P.open === false)) v.stop = { k: 'login' };
      else if (ql && !(ql.at && ql.at <= t)) v.stop = { k: 'quota', at: ql.at };
      else if (q && q.full) v.stop = { k: 'quota', at: q.at };
    }
    return v;
  }
  /** 自己的權限範本(r40-tpl.js):這一位選了哪一個。不在了、這一版給不了 = bad,要重選,不換成比較大的 */
  const TPL = () => window.r40tpl || null;
  const views = () => { const L = picks(), m = M(); return L.map((a) => view(a, m, L.length)); };
  const repos = () => { const v = D.ver(); return v && Array.isArray(v.repos) ? v.repos.map((x) => String((x && x.name) || x || '')).filter(Boolean) : []; };
  const canRepo = (a, mode) => { const v = D.ver(); return a.brand !== 'codex' && !!repos().length && Array.isArray(v && v.repo_modes) && v.repo_modes.includes(mode); };
  const repoOf = (a, mode) => { const r = X.repo[a.u]; return r && canRepo(a, mode) && repos().includes(r) ? r : ''; };
  const limS = () => (X.lim > Date.now() ? whenS(X.lim / 1000) : '');
  /** aibd 說會把大腦的總結帶給它(還沒有這一欄的 aibd = 不知道 ⇒ 不說會帶,也沒有「不要帶」) */
  const digest = () => { const C = (D.ver() || {}).capabilities, d = C && C.brain_digest; return d && typeof d === 'object' && d.sent === true ? { skip: d.skip === true } : null; };
  const takesRole = () => { const C = (D.ver() || {}).capabilities; return !!(C && C.seat_role === true); };

  // ---------- 畫 ----------
  const btn = (dp, t, c, more) => `<button type="button" class="s${c || ''}" data-dp="${dp}"${more || ''}>${t}</button>`;
  const lgo = (b, x) => (BN[b] ? `<span class="sbm k-${esc(b)}" aria-hidden="true"${x}><i></i></span>` : `<span class="r40plt" aria-hidden="true"${x}>${esc([...String((typeof AIS === 'object' && AIS[b]) || b || '?')][0])}</span>`);
  function tile(a, m) {
    const on = S.as.has(a.u), v = view(a, m), live = (a.s || []).find((x) => x.on && S.open.some((o) => o.code === x.id && o.st === 'ok') && runK(x.id) === 'on'), pj = S.ps.size ? pjAI().find((x) => x.a.u === a.u) : null;
    const row = v.kind === 'open' ? v.row : live && !on ? S.open.find((o) => o.code === live.id) : null; let t = '還沒開過', c = '';
    if (v.stop && v.kind !== 'open') { c = 'bad'; t = v.stop.k === 'login' ? `${BN[a.brand] || a.brand} 還沒登入` : v.stop.k === 'quota' ? (v.stop.at ? `額度用完 · ${whenS(v.stop.at)} 恢復` : '額度用完') : '這一家 AI 現在開不了'; }
    else if (row) { t = `開著 · ${sst(row)[1]}`; c = 'ok'; } else if (v.kind === 'open') { t = '開著'; c = 'ok'; } else if (pj && pj.why) t = `席位 ${pj.id} · ${pj.why}`;
    else if (on && v.kind === 'back') t = `接回 ${a.seat}`; else if (a.od) t = `最近 ${String(a.od).slice(5, 16).replace('-', '/')}`;
    const code = row ? row.code : on && v.kind === 'back' ? a.seat : '';
    return `<button type="button" class="r40ai" data-dpa="${esc(a.u)}" data-k="a-${esc(a.u)}" aria-pressed="${on}"><span><b data-no-t>${esc(a.n)}</b><small class="${c}">${esc(t)}</small></span>${lgo(a.brand, code ? ` data-ac="${esc(code)}"` : ` data-nw="${esc(a.u)}"`)}</button>`;
  }
  function who(m) {
    const pj = S.ps.size ? pjAI().map((x) => x.a) : [], P = new Set(pj), R = S.A.filter((a) => !P.has(a)), pickd = R.filter((a) => S.as.has(a.u) && R.indexOf(a) >= 8), show = X.all ? R : [...R.slice(0, 8), ...pickd], more = R.length - show.length, names = [...S.ps].map((id) => T(id)).join('、');
    return (pj.length ? `<p class="r40grp"><b>做過這個專案的</b><span data-no-t>${esc(names)}</span><small>已經先選好，不要的點一下取消</small></p><div class="r40ais">${pj.map((a) => tile(a, m)).join('')}</div><p class="r40grp"><b>其他 AI</b></p>` : '')
      + `<div class="r40ais">${show.map((a) => tile(a, m)).join('')}</div>${more > 0 ? `<button type="button" class="link" data-dp="all" data-k="all">再看 ${more} 位</button>` : ''}`;
  }
  const other = (b) => ['claude', 'codex', 'agy', 'copilot', 'grok'].find((x) => { const p = prov(x), q = window.r40src && window.r40src.brand ? window.r40src.brand(x) : null; return x !== b && p && p.open === true && !X.nl[x] && !X.ql[x] && !(q && q.full); });
  function notice(v, n) {
    if (!v.stop) return '';
    const b = BN[v.brand] || (typeof AIS === 'object' && AIS[v.brand]) || v.brand, o = v.kind === 'open' ? '' : other(v.brand), rm = n > 1 ? btn('drop', '先拿掉這一位', '', ` data-u="${esc(v.u)}"`) : '', sw = (g) => (o ? btn('swap', `改用 ${BN[o]}`, g, ` data-u="${esc(v.u)}" data-b="${o}"`) : ''), nm = `<b data-no-t>${esc(v.n)}</b>`;
    if (v.stop.k === 'login') return `<div class="r40nb" role="alert"><p>${nm}<strong>${esc(b)} 在這台還沒登入</strong></p><p>登入好以後，再按「+ 派工」就回到這裡，你寫的字和設定都還在。</p><div>${btn('login', `登入 ${esc(b)}`, ' g')}${sw('')}${rm}</div></div>`;
    if (v.stop.k === 'quota') return `<div class="r40nb" role="alert"><p>${nm}<strong>${v.stop.at ? `${esc(b)} 的額度用完，${esc(whenS(v.stop.at))} 恢復` : `${esc(b)} 的額度用完`}</strong></p><p>${v.kind === 'open' ? '它已經開著。等它恢復，或換一個帳號；換別家要另開一位，舊對話不會帶過去。' : '換一家可以馬上開始；登入另一個帳號也可以。'}</p><div>${sw(' g')}${btn('login', '登入另一個帳號')}${rm}</div></div>`;
    return `<div class="r40nb" role="alert"><p>${nm}<strong>這一家 AI 現在開不了</strong>${v.stop.why ? `<small>${esc(v.stop.why)}</small>` : ''}</p><div>${sw(' g')}${rm}</div></div>`;
  }
  function modeNo(k, NV, m) { const x = NV.map((v) => [v, noFor(k, m, v.brand, prov(v.brand))]).filter((y) => y[1]); if (!x.length) return m[k] || ''; const names = x.map((y) => y[0].n).join('、'); return x[0][1] === 'machine' ? m[k] : x[0][1] === 'box' ? `${names} 在這台電腦還沒有沙盒` : `${names} 沒有這一種，只有 Claude 能用`; }
  /** 這個範本這幾位能不能用:先看那一種,再看這一家關不關得掉它關的項目 */
  const tplNo = (t, NV, m) => modeNo(t.base, NV, m) || ((L) => (L.length ? L.map((v) => v.n).join('、') + (L.every((v) => TPL().noBrand(t, v.brand) === 'no') ? ' 在這台電腦關不掉它關的項目' : ' 能不能用它，AIB 沒說，先不能選') : ''))(NV.filter((v) => TPL().noBrand(t, v.brand)));
  const DW = { unread: '讀不到上次的權限，先選了「討論研究」', unk: '這一版 AIB 沒說這台能不能開沙盒，先選了「討論研究」', machine: '這台電腦還不能從頁面開沙盒，先選了「討論研究」。這樣它不會改檔', box: '這一家在這台電腦還沒有沙盒，先選了「討論研究」。這樣它不會改檔', lower: '這台電腦還不能從頁面開「完全權限」，先選了「沙盒開發」' };
  function perms(V, m) {
    const NV = V.filter((v) => v.kind === 'new' && !v.bot), old = V.filter((v) => v.kind === 'back'), ps = new Set(NV.map((v) => (v.tpl ? (v.bad === 'tplc' ? '!' : 't:' + v.tpl.uid) : v.mode))), one = ps.size === 1 ? [...ps][0] : '';
    const back = old.length ? `<p class="hint">${old.length === 1 ? (NM[old[0].mode] ? `接回原本的席位，照它原本的「${NM[old[0].mode]}」。要改，開好後到它的「權限」` : '接回原本的席位，權限照它原本的。要改，開好後到它的「權限」') : `接回原本席位的 ${old.length} 位，權限照它們原本的`}</p>` : '';
    if (V.length && !NV.length) return back ? `<h3>可以做到哪裡</h3>${back}` : '';
    const note = NV.some((v) => v.bad === 'tpl') ? '剛才選的範本現在不能用，重新選一種。沒有自動換成別的。' : NV.some((v) => v.bad === 'tplc') ? '這個範本改過了，再點一次才用新的。' : ps.size > 1 ? (NV.some((v) => v.tpl) ? '每位不同。點一格就全部改成一樣。' : '每位不同，照它們上次的。點一格就全部改成一樣。') : NV.some((v) => v.tpl && X.repo[v.u]) ? '用自己的範本開時，這一版只能用自己的新資料夾。' : one.startsWith('t:') ? '' : NV.some((v) => v.why === 'win') ? (m.dgrs || NV.some((v) => v.brand !== 'claude') ? 'Windows 還沒有沙盒，先選了「討論研究」。這樣它不會改檔' : '現在只能討論。要它改檔，選「完全權限」') : DW[(NV.find((v) => DW[v.why]) || {}).why] || (NV.length ? '現在選好最省事。開好以後要放寬，得按指紋再重新啟動。' : '');
    return `<h3>可以做到哪裡</h3><div class="r40pm" role="group" aria-label="可以做到哪裡">${['safe', 'work', 'dgrs'].map((k) => { const no = modeNo(k, NV, m); return `<button type="button" data-dpp="${k}" data-k="p-${k}" aria-pressed="${ps.size === 1 && ps.has(k)}"${no || !NV.length ? ' aria-disabled="true"' : ''}><b>${NM[k]}</b><small>${esc(no || WHAT[k])}</small></button>`; }).join('')}</div>`
      + (TPL() ? TPL().row(one.startsWith('t:') ? one.slice(2) : '', (t) => tplNo(t, NV, m), !!NV.length) : '') // 自己存的那幾組
      + `${note ? `<p class="hint">${note}</p>` : ''}${back}`;
  }
  /** 「會帶」:只寫這一頁真的知道的。人格一定帶;角色、大腦的總結要 aibd 說它會帶才寫會帶 */
  function carry(v) {
    const a = v.a, dg = digest(), role = a.role ? ROLES[a.role] || a.role : '', bn = a.brain ? brain(a.brain) : '', off = !!(dg && dg.skip && X.dig[a.u]), op = X.cv === a.u, cloud = `${BN[a.brand] || (typeof AIS === 'object' && AIS[a.brand]) || a.brand} 雲端`, L = [`<em data-no-t>${esc(a.n)}</em>`];
    if (role && takesRole()) L.push(`<em>${esc(role)}</em>`);
    if (bn && dg && !off) L.push(`<em data-no-t>${esc(bn)}</em><em>的總結</em><small>${esc(`會送到 ${cloud}`)}</small>`);
    const what = a.brain && window.r40data && window.r40data._br && Array.isArray(window.r40data._br.brains) ? (window.r40data._br.brains.find((x) => x && String(x.uid) === String(a.brain)) || {}).what : '';
    return `<div class="r40cv"><button type="button" class="r40cvb" data-dp="cv" data-u="${esc(a.u)}" data-k="cv-${esc(a.u)}" aria-expanded="${op}"><b>會帶</b><span>${L.join('<i>・</i>')}</span></button>${bn && dg && dg.skip ? btn('dig', off ? '加回來' : '不要帶', ' r40lt', ` data-u="${esc(a.u)}" data-k="dig-${esc(a.u)}"`) : ''}`
      + (off ? `<p>這一席不帶總結${v.mode === 'work' && !(v.tpl && !v.tpl.on.includes('brain')) ? '，新的記憶照樣寫進它綁的大腦' : ''}</p>` : '')
      + (op ? `<div class="r40c3"><div><small>人格：它是誰</small><b data-no-t>${esc(a.n)}</b></div><div><small>角色：這次負責什麼</small><b>${role ? esc(role) : '沒有選'}</b>${role && !takesRole() ? '<small>這一版 AIB 沒說會不會交給它，要它負責的事請寫在上面</small>' : ''}</div><div><small>第二大腦：它知道什麼</small><b${bn ? ' data-no-t' : ''}>${bn ? esc(bn) : '沒有選'}</b>${what ? `<small data-no-t>${esc(what)}</small>` : ''}<small>${!bn ? '要的話，到「進階」選' : off ? '這一席不帶總結' : dg ? esc(`總結會送到 ${cloud}`) : '這一版 AIB 沒說會不會帶總結過去'}</small></div></div>` : '') + ((t) => (t ? `<p class="r40go">${esc(t)}</p>` : ''))(window.r40data && window.r40data.goes ? window.r40data.goes(a) : '') + '</div>'; // 人格送到哪家公司:換品牌跟著換
  }
  const mine = (v, f) => { const a = v.a, t = { P: v.tpl ? v.tpl.name || '重新選一種' : NM[v.mode] || '', repo: v.mode === 'safe' ? '不用' : v.repo || '自己的新資料夾', acct: '照「AI 登入」排的順序' }[f], F = { P: '權限', repo: '在哪裡做', acct: '用哪個帳號' }[f]; return `<button type="button" class="fd" data-dpf="${f}" data-u="${esc(a.u)}" data-k="f-${f}-${esc(a.u)}" aria-haspopup="dialog"><em>${F}</em><b${(f === 'repo' && v.repo) || (f === 'P' && v.tpl && v.tpl.name) ? ' data-no-t' : ''}>${esc(t)}</b></button>`; };
  function adv(V) {
    const N = V.length, one = N === 1 ? V[0] : null, pn = one ? T(one.a.pj) : '', per = 10, n = Math.ceil(N / per), pg = S.rp = Math.max(0, Math.min(S.rp || 0, n - 1)), F = ['pj', 'seat', 'brand', 'model', 'brain', 'role'];
    const head = `<button type="button" class="r40cf" data-dp="more" data-k="more" aria-expanded="${X.more}"><span>${one ? (pn ? `<em>進階：專案</em> <em data-no-t>${esc(pn)}</em><em>，其他照上次，不用改也能開</em>` : '進階：都照上次，不用改也能開') : `進階：${N} 位都照上次，不用改也能開`}</span><i>${X.more ? '收起' : '要改再點'}</i></button>`;
    if (!X.more) return head;
    const all = N > 1 ? `<div class="tools"><span class="sm dim">全部改成同一個</span>${['model', 'brain', 'role'].map((f) => `<button type="button" class="pill" data-pick="${f}" data-u="*" data-v="" aria-haspopup="dialog">${FL[f]}</button>`).join('')}${S.mn ? `<span class="sm dim" role="status">${esc(S.mn)}</span>` : ''}</div>` : '';
    return head + all + lkn(V.map((v) => v.a)) + V.slice(pg * per, pg * per + per).map((v) => `<div class="tr r40tr"><b data-no-t>${esc(v.n)}</b><div class="fds">${v.kind === 'new' && !v.bot ? (N > 1 ? mine(v, 'P') : '') : ''}${F.map((f) => fd(v.a, f) + (f === 'pj' && v.kind === 'new' && !v.bot ? mine(v, 'repo') : '')).join('')}${v.kind === 'new' && !v.bot ? mine(v, 'acct') : ''}</div>${hint(v.a)}</div>`).join('')
      + (n > 1 ? `<nav class="pg num" aria-label="分頁"><button type="button" data-rp="${pg - 1}" ${pg ? '' : 'disabled'}>上一頁</button>${Array.from({ length: n }, (_, i) => `<button type="button" data-rp="${i}" aria-label="第 ${i + 1} 頁" ${i === pg ? 'aria-current="page"' : ''}>${i + 1}</button>`).join('')}<button type="button" data-rp="${pg + 1}" ${pg < n - 1 ? '' : 'disabled'}>下一頁</button></nav>` : '');
  }
  function foot(V) {
    const p = plan(V, limS()), s = p.say && p.say.miss ? `<em data-no-t>${esc(p.say.miss)}</em> <em>沒寫，會只開啟、不交辦</em>` : esc(p.say);
    return `<span class="r40say">${s}</span>${btn('close', '先不開')}${btn('go', esc(p.btn), ' g', ` data-k="go"${p.go ? '' : ' disabled'}`)}`;
  }
  function html(V) {
    const m = M(), N = V.length, ex = '例：把登入頁的錯字改掉，改完先給我看。', split = X.split && N > 1;
    return `<div class="ov"><div class="box r40dp" role="dialog" aria-modal="true" aria-labelledby="rt"><h2 id="rt">一次設定好,一起開啟</h2><p class="dim">已經帶入每位 AI 上次用的設定。</p>`
      + (X.say ? `<div class="r40nb${X.say.ok ? ' ok' : ''}" role="status">${X.say.n ? `<b data-no-t>${esc(X.say.n)}</b>` : ''}${X.say.t.map((t) => `<p>${esc(t)}</p>`).join('')}${X.say.pair ? `<div>${btn('pair', '重新配對', ' g')}</div>` : ''}</div>` : '')
      + `<h3>交給誰</h3>${who(m)}${V.map((v) => notice(v, N)).join('')}`
      + `<h3><span>要它做什麼</span>${N > 1 ? `<span class="r40sg">${btn('same', '同一件事', '', ` data-k="same" aria-pressed="${!split}"`)}${btn('split', '分開寫', '', ` data-k="split" aria-pressed="${split}"`)}</span>` : ''}</h3>`
      + (split ? `<div class="r40ea">${V.map((v) => `<label><b data-no-t>${esc(v.n)}</b><textarea class="field" rows="2" data-dpe="${esc(v.u)}" data-k="e-${esc(v.u)}" placeholder="只有這一位會收到">${esc(X.each[v.u] || '')}</textarea></label>`).join('')}</div>` : `<textarea class="field" rows="3" id="r40job" data-k="job" aria-label="要它做什麼" placeholder="${ex}">${esc(N === 1 && own(V[0].u, 1) ? X.each[V[0].u] || '' : X.txt)}</textarea>`)
      + perms(V, m) + V.filter((v) => v.kind === 'new' && !v.bot).slice(0, 10).map(carry).join('') + (X.more ? '' : V.filter((v) => v.swap).map((v) => hint(v.a)).join('')) + (N ? adv(V) : '')
      + ((t) => (t ? `<p class="hint" role="status">${esc(t)}</p>` : ''))(N && window.r40data && window.r40data.queueNote ? window.r40data.queueNote(V.map((v) => v.a), S.open) : '')
      + `<div class="acts" id="r40ft">${foot(V)}</div></div></div>`;
  }
  const isUp = () => { const o = $o(); return !!(o && o.querySelector('.r40dp')); };
  /** shell.js 的 review():外框選好品牌、模型、專案那些小選單以後也走這裡重畫 */
  function paint(foc) {
    const box = $o(); if (!box) return; if (S.locked) { PEND.form = true; return; }
    if (COMP && isUp() && box.contains(COMP)) { LATE = true; return; } // 正在選字:框先不換,選完再重畫
    const L = picks(); L.forEach((a) => { if (a.pjSet && (!a.pj || !S.ps.size || S.ps.has(a.pj))) return; if (!S.ps.has(a.pj)) a.pj = (a.h.find((h) => S.ps.has(h[0])) || [])[0] || [...S.ps][0] || (a.h.find((h) => S.P.some((p) => p.id === h[0])) || [])[0] || ''; });
    const was = box.querySelector('.r40dp'), pos = was ? was.scrollTop : 0, ae = document.activeElement, k = foc || (ae && box.contains(ae) && ae.dataset ? ae.dataset.k : ''), sel = !foc && ae && ae.tagName === 'TEXTAREA' ? [ae.selectionStart, ae.selectionEnd] : null;
    box.innerHTML = html(views()); const now = box.querySelector('.r40dp'); now.scrollTop = pos;
    const e = (k && [...now.querySelectorAll('[data-k]')].find((x) => x.dataset.k === k)) || (was ? null : now.querySelector(L.length ? 'textarea' : '.r40ai')); if (e) { e.focus({ preventScroll: !!was }); if (sel && e.setSelectionRange) e.setSelectionRange(sel[0], sel[1]); }
    clearTimeout(limT); if (X.lim > Date.now()) limT = later(X.lim - Date.now() + 500, () => { if (isUp()) refoot(); });
  }
  const refoot = () => { const f = document.getElementById('r40ft'); if (f) f.innerHTML = foot(views()); };
  /** 沒開過席的 LOGO 的小卡(r40-card.js) */
  function nwCard(u) { const a = S.A.find((x) => x.u === u); if (!a) return null; const v = view(a), P = prov(a.brand), q = window.r40src && window.r40src.brand ? window.r40src.brand(a.brand) : null; return { name: BN[a.brand] || (typeof AIS === 'object' && AIS[a.brand]) || a.brand, login: X.nl[a.brand] || (P && P.reason === 'not_logged_in') ? 'out' : P && P.open === true ? 'in' : '', who: a.n, mode: v.kind === 'new' ? v.mode : '', quota: (q && q.say) || '' }; }

  // ---------- 打開、關、選人 ----------
  const has = () => !!X.txt.trim() || Object.values(X.each).some((t) => String(t || '').trim());
  /** 剛讀到的說可以了,就把這一頁記著的「不行」拿掉(剛被擋、自己彈回來的那一次不算) */
  function loosen(what) {
    const q = what === 'ql' && window.r40src && window.r40src.brand; if (q) for (const b of Object.keys(X.ql)) { const r = q(b); if (r && r.full === false) delete X.ql[b]; }
    const m = modesOf(D.ver(), typeof osKind === 'function' ? osKind() : '', null); if (what === 'no' && !m.unk) for (const k of Object.keys(X.no)) if (!m[k]) delete X.no[k];
  }
  /** 停在 PARK 的(沒開成的那幾位)併進來:先把大家那一份抄給已經選好的,再放他自己的字;誰的字就是誰的 */
  function unpark() {
    if (!PARK.length) return; const B = PARK.splice(0), cur = picks(), T0 = B.filter((j) => j.text);
    if (!cur.length && !has()) { const same = B.every((j) => j.text === B[0].text); X.split = !same || !!(X.was && X.was.split && B.length > 1); X.txt = same ? B[0].text : ''; if (X.split) for (const j of B) X.each[j.u] = j.text; } else if (T0.length) {
      if (!X.split && cur.length) { const L = cur.map((a) => [a.u, own(a.u, cur.length), textOf(a.u, cur.length)]); for (const [u, o, t] of L) if (!o && t) X.each[u] = t; if (L.some((x) => !x[1])) X.txt = ''; }
      X.split = true; for (const j of T0) put(j.u, j.text);
    }
    for (const j of B) { S.as.add(j.u); if (j.tp) { X.tp[j.u] = j.tp; X.tr[j.u] = j.add.rev; } else if (j.md) X.md[j.u] = j.md; if (j.add.repo) X.repo[j.u] = j.add.repo; }
    X.say = sorry(B);
  }
  const sorry = (B) => { const w = B.find((j) => !j.halt) || B[0]; return { n: B.map((j) => j.n).join('、'), t: [w.say || '沒有開成', ...(B.some((j) => j.text) ? ['寫的字還在，還沒送出。'] : [])], pair: B.some((j) => j.pair) }; };
  /** from:'+' 左欄的「+ 派工」(一位都不先選;有還沒送的字就照上次的樣子) / 'pj' 專案頁(做過的先選好) / '' 從 AI 頁勾好的 */
  function open(from) {
    if (from === '+' && S.tab === 'talk' && !has() && !X.say) { S.as.clear(); S.ps.clear(); S.only = null; S.pjKey = null; S.auto = new Set(); X.split = false; } // 在專案、AI 那兩頁按的:你剛勾的都算
    if (S.ps.size && typeof pjAuto === 'function') pjAuto();
    if (from !== 'keep') { S.rp = 0; S.mn = ''; X.more = false; X.all = false; X.cv = ''; if (!X.keep) { X.md = {}; X.tp = {}; X.tr = {}; X.repo = {}; X.dig = {}; } } X.keep = false; // 上次選了又沒開的權限不帶回來
    X.box = ''; if (!S.as.size) for (const a of S.A) if ((X.each[a.u] || '').trim()) { S.as.add(a.u); X.split = true; } // 還沒送的字是誰的,就先選好誰
    unpark(); paint();
    const again = () => { if (isUp()) paint(); }, man = from !== 'keep';
    if (TPL()) TPL().load().then(again, () => {});
    if (window.r40src && window.r40src.acct) window.r40src.acct().then(() => { if (man) loosen('ql'); again(); }, () => {}); // 帳號用量:頁面那一份,一分鐘內不重讀
    if (typeof D.refresh === 'function') Promise.resolve(D.refresh()).then(() => { for (const b of Object.keys(X.nl)) { const p = prov(b); if (p && p.open === true) delete X.nl[b]; } if (man) loosen('no'); again(); }, () => {});
  }
  /** 這一位用哪一種:原本三種之一,或 't:' + 範本 */
  const perm = (u, k, rev) => { if (k.startsWith('t:')) { const id = k.slice(2); X.tp[u] = id; X.tr[u] = rev ? Number(rev) : (TPL().of(id) || {}).rev; delete X.md[u]; } else { X.md[u] = k; delete X.tp[u]; delete X.tr[u]; } }; // 你看到的是第幾版也記著
  /** 這一頁剛改好存的那一組:本來就選著它的(看的也是改之前那一版)跟著換到新的一版 */
  const tplSaved = (uid, was, now) => { for (const u of Object.keys(X.tp)) if (X.tp[u] === uid && X.tr[u] === was) X.tr[u] = now; };
  /** 剛存好的那一組:這次要新開的都用它(不能用的那幾位不動) */
  const useTpl = (uid) => { const t = TPL().of(uid), m = M(); if (TPL().usable(t)) for (const v of views()) if (v.kind === 'new' && !v.bot && !noFor(t.base, m, v.brand, prov(v.brand)) && !TPL().noBrand(t, v.brand)) perm(v.u, 't:' + uid); };
  const baseNow = () => (views().find((v) => v.kind === 'new' && !v.bot) || {}).mode || '';
  /** 在派工單裡點人:開著的就交給開著的那一席;沒開著的開新席位(從專案來的接回那個專案的席位)。在 AI 頁自己挑過席位的不動 */
  function pick(a) {
    X.box = ''; if (S.as.has(a.u)) { S.as.delete(a.u); if (S.auto) S.auto.delete(a.u); return; }
    { const L = picks(), u = L.length === 1 ? L[0].u : ''; if (u && !X.split && (X.each[u] || '').trim()) { if (X.txt.trim()) X.split = true; else { X.txt = X.each[u]; delete X.each[u]; } } } // 本來只有一位、框裡是他那一份:再加一位,字還在框裡
    S.as.add(a.u); const f = first(a), touched = a.seat !== 'new' && a.seat !== f.seat && a.seat !== X.seat[a.u], pj = S.ps.size ? pjAI().find((x) => x.a.u === a.u && !x.why) : null;
    if (touched) return;
    const on = (a.s || []).find((x) => x.on && !x.old);
    if (pj && a.s.some((x) => x.id === pj.id && !x.old)) { pickSeat(a, pj.id); a.pj = pj.pid; } else if (on) pickSeat(a, on.id); else pickSeat(a, 'new');
    X.seat[a.u] = a.seat;
  }
  /** 上鎖、別的地方把外框清空了:我記的「卡開著、小選單開著」也要清,不然下一次 Esc 被吃掉 */
  function tidy() { const o = $o(); if (X.card && !(o && o.querySelector('.r40dpc'))) X.card = null; if (MP && !isUp()) MP = null; }
  /** 外框每畫完一次:解鎖了就補上鎖時沒畫的 */
  function woke() { tidy(); if (S.locked || (!PEND.form && !PEND.cards)) return; const p = PEND; PEND = {}; later(0, () => { if (S.locked) { PEND = p; return; } if (p.form) open('keep'); if (p.cards) cards(); }); }
  const shut = () => { clearTimeout(limT); popX(); close(); X.card = null; };

  // ---------- 我自己的小選單:權限、在哪裡做、用哪個帳號 ----------
  function popX(back) { if (!MP) return; const k = MP.k; MP = null; const p = document.getElementById('pop'); if (p) p.innerHTML = ''; if (back) { const e = [...document.querySelectorAll('#over [data-k]')].find((x) => x.dataset.k === k); if (e) e.focus({ preventScroll: true }); } }
  function popO(b) {
    const a = S.A.find((x) => x.u === b.dataset.u), f = b.dataset.dpf, box = document.getElementById('pop'); if (!a || !box) return; popX();
    const v = view(a), m = M(), r = b.getBoundingClientRect(); MP = { u: a.u, f, k: b.dataset.k }; let L = [], note = '';
    if (f === 'P') L = ['safe', 'work', 'dgrs'].map((k) => [k, NM[k], modeNo(k, [v], m) || WHAT[k], !!modeNo(k, [v], m), !v.tpl && v.mode === k]).concat(TPL() ? TPL().list().filter((t) => TPL().usable(t)).map((t) => ['t:' + t.uid, t.name, tplNo(t, [v], m) || TPL().line(t), !!tplNo(t, [v], m), !!v.tpl && v.tpl.uid === t.uid && v.bad !== 'tplc']) : []);
    else if (f === 'acct') note = '先用「AI 登入」裡排第一個能用的帳號。要換，開好後在它的頭像左下角換，會要一次指紋。';
    else { L = [['', '自己的新資料夾', '', false, !v.repo]]; if (v.mode === 'safe') { L = []; note = '「討論研究」不改檔，所以不用選。'; } else if (v.tpl) note = '用自己的範本開時，這一版只能用自己的新資料夾。'; else if (a.brand === 'codex') note = 'Codex 的沙盒現在只能用自己的新資料夾。'; else if (canRepo(a, v.mode)) L.push(...repos().map((x) => [x, x, '自己的一份，不動到原本那份。要按 1 次指紋', false, v.repo === x])); else note = '還沒有連上倉庫。要用倉庫，先到左下「GitHub」連一個。'; }
    const w = Math.min(320, innerWidth - 24), up = r.top > innerHeight - r.bottom;
    box.innerHTML = `<div class="shade" data-dp="popx"></div><div class="pop" role="dialog" aria-label="${{ P: '權限', repo: '在哪裡做', acct: '用哪個帳號' }[f]}" data-st="width:${w}px;left:${Math.max(12, Math.min(r.left, innerWidth - w - 12))}px;${up ? `bottom:${innerHeight - r.top + 8}px` : `top:${r.bottom + 8}px`};max-height:${Math.max(200, Math.round(up ? r.top - 20 : innerHeight - r.bottom - 24))}px">${note ? `<p class="hint">${note}</p>` : ''}<div class="tiles">${L.map(([k, t, s, off, on]) => `<button type="button" class="tile${on ? ' on' : ''}${off ? ' off' : ''}" data-dpv="${esc(k)}"${k.startsWith('t:') ? ` data-rev="${(TPL().of(k.slice(2)) || {}).rev || ''}"` : ''} aria-pressed="${on}"${off ? ' aria-disabled="true"' : ''}><b${(f === 'repo' && k) || k.startsWith('t:') ? ' data-no-t' : ''}>${esc(t)}</b>${s ? `<small>${esc(s)}</small>` : ''}</button>`).join('')}<button type="button" class="tile" data-dp="popx"><b>關閉</b></button></div></div>`;
    const e = box.querySelector('.tile.on') || box.querySelector('.tile'); if (e) e.focus();
  }

  // ---------- 送出 ----------
  const MQ = mail({
    act: (b) => D.act(b), later, tell: (j) => heard(j),
    // 紀錄裡有沒有這一句:aibd 每次寫進席都記一筆 seat.input(哪一席、字的 sha256)。讀不到、舊 aibd、算不出 sha256 = null
    async seen(j) {
      const R = ((D.ver() || {}).capabilities || {}).reads, sub = window.crypto && crypto.subtle; if (!sub || !Array.isArray(R) || !R.includes('events_types') || !R.includes('events_tail')) return null;
      try {
        const h = [...new Uint8Array(await sub.digest('SHA-256', new TextEncoder().encode(j.text)))].map((x) => x.toString(16).padStart(2, '0')).join('');
        const r = await D.get('/api/v1/events?tail=1&limit=100&types=seat.input'); if (!r || !Array.isArray(r.events)) return null;
        return r.events.some((e) => e && e.payload && e.payload.seat_id === j.sid && e.payload.sha256 === h && Date.parse(e.occurred_at) >= j.at - 5000);
      } catch (e) { return null; }
    },
  });
  /** openAll(r40-data.js)來拿這一批每一位的權限和要做的事;拿一次就清掉,別的入口開席拿到的是 null */
  const take = () => { const t = TAKE; TAKE = null; return t; };
  function go() {
    if (S.locked) return; const V = views(), p = plan(V, limS()); if (!p.go || !D.act) return; if (TPL()) TPL().forget();
    const B = { left: V.length, V: [], quiet: false }, J = new Map();
    for (const v of V) {
      const add = {}; if (v.repo) add.repo = v.repo; const dg = digest(); if (v.kind === 'new' && dg && dg.skip && X.dig[v.u]) add.brain_digest = false;
      if (v.kind === 'new' && v.tpl) { add.tpl_uid = v.tpl.uid; add.rev = v.tpl.rev; } // 只送是哪一個、第幾版;項目由 aibd 自己讀
      const j = { u: v.u, n: v.n, text: v.text, key: 'r40-say-' + rnd(), at: Date.now(), st: '', sid: '', code: '', md: v.kind === 'new' ? v.mode : '', tp: add.tpl_uid || '', tn: add.tpl_uid ? v.tpl.name : '', add, b: B, how: '' }; J.set(v.u, j); B.V.push(j);
      if (v.kind === 'back') S.open = S.open.filter((o) => o.code !== v.a.seat); // 左欄那一列(已關閉)換成「開啟中」的新一列
      if (v.kind === 'open') { j.sid = FULL()[v.a.seat] || ''; j.code = v.a.seat; j.swap = v.swap; j.open = true; }
    }
    const keep = { split: X.split }, mine = new Map(V.map((v) => [v.u, v.text])), rest = Object.entries(X.each).filter(([u, t]) => String(t || '').trim() && mine.get(u) !== t), txt = V.some((v) => v.text === X.txt) ? '' : X.txt; // 沒交出去的字都留著
    X = Object.assign(fresh(), { no: X.no, nl: X.nl, ql: X.ql, lim: X.lim, each: Object.fromEntries(rest), split: rest.length > 0, txt: txt.trim() ? txt : '' }); X.was = keep;
    popX(); TAKE = { md: (a) => (J.get(a.u) || {}).md || '', job: (a) => J.get(a.u) || null, swapped: (a) => { const j = J.get(a.u); if (j && j.open) give(j, true); },
      /** 模型沒換成:第一句不送,字留著回派工單。回 true = 這邊會說 */
      unswapped: (a, e, say) => { const j = J.get(a.u); if (!j || !j.open || j.how) return false; if (!j.text) { settle(j, 'opened'); return false; } j.say = say; j.pair = PAIR.test((e && e.code) || ''); settle(j, 'back'); return true; } };
    openAll(V.map((v) => v.a)); TAKE = null; stow();
    for (const j of B.V) if (j.open && !j.swap) give(j, true);
  }
  const PAIR = /^(pair_carried|carried_pair_|reconfirm_failed)/;
  /** 席有了:有寫事情就排進去送 */
  function give(j, run) { if (!j.text) return settle(j, 'opened'); if (j.st) return undefined; const q = run === 'q'; const r = MQ.hold(j, run); if (q) settle(j, 'queue'); return r; }
  /** openAll:開好了(或在排隊)。回 true = 那邊不用說「開好了」 */
  function opened(o, id, r) {
    const j = o.job; if (!j || j.st === 'sent' || j.st === 'going') return false;
    j.sid = String(id || ''); j.code = five(id); const s = r && r.session, q = !!s && s.state === 'pending', run = q ? 'q' : bot(o.brand) || (!!s && s.state === 'running') || (r && r.wait === '');
    { const a = S.A.find((x) => x.u === j.u); if (a && Array.isArray(a.s) && !a.s.some((x) => x.id === j.code)) { const d = new Date(), p = (n) => String(n).padStart(2, '0'); a.s.unshift({ id: j.code, m: o.mid || '', at: `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`, mode: o.md || '', ai: o.brand || '', on: true, old: false }); } } // 下次再派給它:認得這一席開著、上次用哪種權限
    if (!j.text) { settle(j, 'opened'); return false; }
    if (r && r.modelBad) { j.say = r.model; settle(j, 'back'); return false; } // 接回來了但模型沒換成:第一句先不送
    j.st = ''; give(j, run); return !q;
  }
  /** openAll:確定沒有開成(沒有席位)⇒ 回派工單,字留著。結果不明、上一次還在開 ⇒ 那一列留著(false) */
  function refused(o, e, say) {
    const j = o.job, c = TPL() ? TPL().code(e) : String((e && e.code) || ''), a = o.re; if (!j || o.lost || (e && e.lost) || c === 'idempotency_conflict' || c === 'left' || c === 'no_seat') return false;
    if (a.seat !== 'new' && !/^(finger_|pair_|carried_|reconfirm|halted$|owner_check|not_logged_in$|accounts_all|account_disabled$|dgrs_needs_switch$)/.test(c)) return false; // 接回原本席位時程式沒開起來:那一列留著,可以再試
    const b = (e && e.body) || {}, pv = b.provider || a.brand;
    if (c === 'not_logged_in') X.nl[pv] = true; else if (c === 'accounts_all_limited') X.ql[pv] = { at: Number(b.until) || 0 }; else if (c === 'dgrs_needs_switch') X.no[j.md || 'dgrs'] = true;
    else if (c === 'pair_touch_limited') X.lim = Number(b.retry_at) > 0 ? Number(b.retry_at) * 1000 : 0;
    if (/^template/.test(c) && TPL()) say = TPL().why(c) || say; // 範本剛被改過、不在了:說是範本的事;重新打開時會再讀一次清單
    j.say = say; j.halt = c === 'halted'; j.pair = PAIR.test(c); settle(j, 'back'); return true;
  }
  /** openAll:那一列留著、沒開好(建好了但程式沒開起來,或不知道有沒有開成)。不知道的:不用指紋的自己用同一把 idem_key 再問一次 */
  function stuck(o) {
    const j = o.job; if (!j) return;
    if (o.lost && !j.asked && j.md !== 'dgrs' && !j.add.repo && !j.add.tpl_uid) { j.asked = true; later(3000, () => { if (S.open.includes(o) && o.st === 'bad') retry(o, true); }); return; }
    settle(j, 'card');
  }
  function retry(o, quiet) { const i = S.open.indexOf(o); if (i < 0) return; const j = o.job; S.open.splice(i, 1); if (j && j.how) { j.b = { left: 1, V: [j] }; j.how = ''; } TAKE = { md: () => '', job: () => null, quiet: !!quiet }; openAll([o.re], o); TAKE = null; }
  /** 一位有結果了;整批都有了才說 */
  function settle(j, how) { if (j.how) return; j.how = how; const B = j.b; if (--B.left > 0) return; end(B); }
  function end(B) {
    const by = (k) => B.V.filter((j) => j.how === k), sent = by('sent'), back = by('back'), card = by('card'), ok = B.V.filter((j) => ['sent', 'opened', 'queue'].includes(j.how));
    if (ok.length) room(ok[0].code);
    if (sent.length) { const all = S.open.filter((o) => o.st === 'ok' && runK(o.code) === 'on').length, rest = Math.max(0, all - sent.length); notify(`已交給 ${sent.map((j) => j.n).join('、')}`, sent.length > 1 ? (rest ? `各自的對話裡都有。其他 ${rest} 位沒有收到。` : '各自的對話裡都有。') : rest ? `只送給它。其他 ${rest} 位沒有收到。` : '只送給它。', (S.open.find((o) => o.code === sent[0].code) || {}).k || 'r40dp'); }
    if (back.length) {
      const up = isUp(), hold = up || S.as.size > 0 || has() || !!($o() && $o().children.length); PARK.push(...back); stow(); // 你正在寫別張、已經選了別人:先停著,下次打開才放進來
      if (S.locked) PEND.form = true; else if (!hold) open('keep'); else { if (up) { X.say = sorry(back); paint(); } notify('有一位沒有開成，寫的字還在', '按左邊的「+ 派工」接著開', 'r40dp', true); }
    } else if (card.length) cards();
    draw();
  }
  /** 第一句的結果 */
  function heard(j) {
    tidy(); if (j.st === 'wait') { if (j.q || j.turn) settle(j, 'queue'); return; } // 在排隊、正在做事:等它,別的先說
    if (j.st === 'sent') { stow(); if (j.how && j.how !== 'sent') notify(`已交給 ${j.n}`, '只送給它。', (S.open.find((o) => o.code === j.code) || {}).k || 'r40dp'); settle(j, 'sent'); if (WANT) poke(); side(); if (X.card && !left().length) shut(); else if (X.card) cards(); return; }
    if (['unsure', 'no', 'stuck'].includes(j.st)) { if (j.how) { cards(); side(); } else settle(j, 'card'); }
  }
  const side = () => { try { if (document.querySelector('#app .who')) sdDraw(); } catch (e) { /* 外框還沒好 */ } };
  // 換到那一位的對話:對話框剛建的時候還沒有它,等框說話(它一動就會說)再叫一次;你自己點了別的就不換
  function poke() { if (!WANT) return; if (Date.now() > WANT.until || ++WANT.n > 60) { WANT = null; return; } try { if (CW && CW.f && CW.f.contentWindow) CW.f.contentWindow.postMessage({ at: WANT.code }, location.origin); } catch (e) { /* 框還沒好 */ } }
  function room(code) { if (!code) return; WANT = { code, until: Date.now() + 30000, n: 0 }; poke(); for (const ms of [800, 2000, 4000, 8000, 15000]) later(ms, poke); }
  addEventListener('message', (e) => {
    if (e.origin !== location.origin) return;
    if (!WANT || !CW || !CW.f || e.source !== CW.f.contentWindow || !e.data) return;
    if (e.data.room === WANT.code) WANT = null; else poke();
  });

  // ---------- 沒送成的(卡):建好了沒開起來、不知道有沒有開成、第一句沒送進去 ----------
  const left = () => [...S.open.filter((o) => o.st === 'bad' && o.job).map((o) => ({ o, j: o.job })), ...MQ.Q.filter((j) => ['unsure', 'no', 'stuck'].includes(j.st)).map((j) => ({ j }))];
  const SAYNO = { halted: 'AIB 現在整台暫停，恢復以後再送一次', ended: '它還沒開始就停了', who: '對不上是哪一席，沒有送', seat_mode_takes_no_input: '這台電腦還不能從頁面對這種權限的席位說話', slash_refused: '這個指令不能從這裡送', text_too_long: '字太多了，請分成兩次', seat_input_closed: '這一席的輸入關了，可能正在停', seat_not_found: '找不到這一席' };
  function cards(k) {
    const L = left(), box = $o(); if (!box) return; if (S.locked) { PEND.cards = true; return; } tidy(); if (!L.length) { if (X.card) shut(); return; }
    if (box.children.length && !box.querySelector('.r40dpc') && !k) { notify('有一件沒送成，寫的字還在', '按左邊的「沒送成」看', 'r40dp', true); return; }
    X.card = true; const q = (t) => (t ? `<p>你寫的字還在，還沒送出。</p><blockquote data-no-t>${esc(t)}</blockquote>` : '');
    box.innerHTML = `<div class="ov"><div class="box r40dpc" role="dialog" aria-modal="true" aria-label="沒送成的">${L.map(({ o, j }, i) => { const at = ` data-i="${esc(j.key)}"`, nm = `<b data-no-t>${esc(j.n)}</b>`;
      if (o && o.lost) return `<section class="r40nb"><p>${nm}<strong>不確定有沒有開成</strong></p><p>「再查一次」會用同一張單去問，不會多開一位。</p>${q(j.text)}<div>${btn('retry', '再查一次', ' g', at)}</div></section>`;
      if (o) return `<section class="r40nb"><p>${nm}<strong>沒有開起來</strong></p><p>${esc(say40(String(o.err || '')))}</p>${q(j.text)}<div>${btn('retry', '再試一次', ' g', at)}${btn('edit', '改設定再開', '', at)}</div></section>`;
      if (j.st === 'unsure') return `<section class="r40nb"><p>${nm}<strong>不確定它有沒有收到</strong></p><p>${j.blind ? '先看它的對話有沒有這一句。查不到紀錄，再送可能會收到兩次。' : '先看它的對話有沒有這一句。「再送一次」會先查紀錄，查到了就不送。'}</p><blockquote data-no-t>${esc(j.text)}</blockquote><div>${btn('see', '看它的對話', ' g', at)}${btn('resend', '它沒收到，再送一次', '', at)}</div></section>`;
      return `<section class="r40nb"><p>${nm}<strong>開好了，但這句沒送進去</strong></p><p>${PAIR.test(j.why) ? '這一頁要重新配對，才能把字送進去' : SAYNO[j.why] || (j.st === 'stuck' ? '它一直還不能收字' : '不能用，原因 AIB 沒說清楚')}</p>${q(j.text)}<div>${PAIR.test(j.why) ? btn('pair', '重新配對', ' g') + btn('resend', '再送一次', '', at) : btn('resend', '再送一次', ' g', at)}${btn('see', '看它的對話', '', at)}${btn('toss', '不送了', '', at)}</div></section>`; }).join('')}<div class="acts">${btn('close', '先不管')}</div></div></div>`;
    const e = box.querySelector('.r40dpc .s.g'); if (e) e.focus();
  }
  const jobOf = (b) => left().find((x) => x.j.key === b.dataset.i);

  // ---------- 左欄 ----------
  function btnHtml(rail) {
    const n = left().length, w = MQ.Q.filter((j) => j.st === 'wait').length;
    if (rail) return '<button type="button" class="rb r40dpr" data-dp="open" data-tip="派工|" aria-label="派工">+</button>';
    return `<div class="r40dpw"><button type="button" class="r40dpb" data-dp="open">+ 派工</button>${n ? `<button type="button" class="r40dpl" data-dp="cards">有 ${n} 件沒送成，按這裡看</button>` : ''}${w ? `<small>${w} 句等它開好就送，這一頁先別關</small>` : ''}${has() || PARK.length ? '<small>有寫好、還沒送的字</small>' : ''}</div>`;
  }

  // ---------- 還沒送的字留在這個分頁 ----------
  const held = () => [...MQ.Q.filter((j) => j.st !== 'sent'), ...PARK, ...S.open.filter((o) => o.job && o.st !== 'ok' && o.job.text).map((o) => o.job)];
  const packed = () => { try { return pack(X, held()); } catch (e) { return { v: null, secret: 0 }; } };
  function stow() { try { const p = packed(); if (p.v) sessionStorage.setItem(KEY, JSON.stringify(p.v)); else sessionStorage.removeItem(KEY); } catch (e) { /* 這個分頁存不了:字只在畫面上 */ } }
  function restore() {
    let o = typeof AIB_PAGE === 'object' && AIB_PAGE && AIB_PAGE.kept ? AIB_PAGE.kept('r40.dispatch') : null;
    if (!o) try { o = JSON.parse(sessionStorage.getItem(KEY) || 'null'); } catch (e) { o = null; }
    if (!o || typeof o !== 'object') return; const str = (t) => (typeof t === 'string' ? t.slice(0, 32768) : '');
    X.txt = str(o.txt); for (const [u, t] of Object.entries(o.each && typeof o.each === 'object' ? o.each : {})) if (S.A.some((a) => a.u === u) && str(t)) X.each[u] = str(t);
    X.split = true; const H = (Array.isArray(o.held) ? o.held : []).filter((u) => X.each[u]); for (const u of H.length ? H : o.split ? Object.keys(X.each) : []) { const a = S.A.find((x) => x.u === u); if (a && !S.as.has(u)) pick(a); }
    if (H.length === 1 && !X.txt.trim()) { X.txt = X.each[H[0]]; delete X.each[H[0]]; X.split = Object.keys(X.each).length > 0; } else X.split = H.length > 1 || !!o.split;
    const lost = Number(o.secret) || 0; if (H.length || lost) X.say = { t: [...(H.length ? [`上次有 ${H.length} 句還沒送出，放回來了`, '先看它的對話有沒有收到，沒有再送。'] : []), ...(lost ? [`有 ${lost} 行看起來像密碼，沒有留`] : [])] };
  }

  // ---------- 按 ----------
  const ACT = {
    open() { open('+'); }, pj() { open('pj'); }, close() { const c = X.card; shut(); if (!c) { X.say = null; X.md = {}; X.tp = {}; X.tr = {}; X.repo = {}; X.dig = {}; if (TPL()) TPL().forget(); stow(); side(); } },
    all() { X.all = true; paint(); }, more() { X.more = !X.more; paint('more'); }, same() { X.split = false; if (!X.txt.trim()) { const a = picks().find((y) => (X.each[y.u] || '').trim()); if (a) { X.txt = X.each[a.u]; delete X.each[a.u]; } } paint('same'); },
    split() { const L = picks(); X.split = true; if (L[0] && !L.some((a) => (X.each[a.u] || '').trim())) { X.each[L[0].u] = X.txt; X.txt = ''; } paint('split'); },
    cv(b) { const u = b.dataset.u; X.cv = X.cv === u ? '' : u; paint(); }, dig(b) { const u = b.dataset.u; X.dig[u] = !X.dig[u]; paint(); }, popx() { popX(true); },
    drop(b) { X.box = ''; S.as.delete(b.dataset.u); if (S.auto) S.auto.delete(b.dataset.u); paint(); },
    swap(b) { const a = S.A.find((x) => x.u === b.dataset.u); if (!a) return; pickBrand(a, b.dataset.b); if (a.seat !== 'new') pickSeat(a, 'new'); X.seat[a.u] = a.seat; X.say = { ok: true, n: a.n, t: [`這次改用 ${BN[b.dataset.b]}，會開一段新對話`] }; paint('go'); },
    login() { stow(); shut(); X.nl = {}; X.ql = {}; X.keep = true; if (window.r40acct && window.r40acct.openLb) window.r40acct.openLb('ai'); }, pair() { stow(); const A0 = typeof AIB_PAGE === 'object' && AIB_PAGE && AIB_PAGE._auth; if (A0) A0.relogin(); },
    go() { X.say = null; go(); }, cards() { cards(true); },
    retry(b) { const x = jobOf(b); shut(); if (x && x.o) retry(x.o); },
    edit(b) { const x = jobOf(b); if (!x || !x.o) return; const a = S.A.find((y) => y.u === x.j.u), i = S.open.indexOf(x.o); shut(); if (i >= 0) S.open.splice(i, 1); if (!a) return; S.as.clear(); S.as.add(a.u); pickSeat(a, 'new'); X.seat[a.u] = 'new'; if (!has()) { X.txt = x.j.text; X.split = false; } else if (x.j.text) put(a.u, x.j.text); if (x.j.tp) { X.tp[a.u] = x.j.tp; X.tr[a.u] = x.j.add.rev; } else if (x.j.md) X.md[a.u] = x.j.md; X.say = { ok: true, n: a.n, t: ['會開一個新席位。寫的字也帶回來了'] }; draw(); open('keep'); X.more = true; paint(); },
    see(b) { const x = jobOf(b); shut(); if (x) { to('talk'); room(x.j.code); } },
    resend(b) { const x = jobOf(b); if (!x) return; b.disabled = true; MQ.again(x.j).then(() => { if (X.card) cards(); }); },
    toss(b) { const x = jobOf(b); if (x) MQ.drop(x.j); stow(); if (left().length) cards(); else shut(); side(); },
  };
  document.addEventListener('click', (e) => {
    const t = e.target && e.target.closest ? e.target : null; if (!t) return;
    if (t.closest('[data-room]')) { WANT = null; return; } // 你自己點了別人:不再換過去
    const w = t.closest('button'), b = t.closest('[data-dp],[data-dpa],[data-dpp],[data-dpf],[data-dpv]') || (w && w.querySelector('[data-dp]')); if (!b) return; /* 「還沒有開 AI」那一頁的大鈕:字包在裡面 */ const d = b.dataset; e.preventDefault(); if (b.disabled) return;
    if (!S.first) S.clicks++; e.stopImmediatePropagation(); // 外框的「按了幾下」照算
    if (d.dpa) { const a = S.A.find((x) => x.u === d.dpa); if (!a) return; X.say = null; pick(a); return paint(S.as.size === 1 && S.as.has(a.u) && !has() ? 'job' : ''); }
    if (b.getAttribute('aria-disabled') === 'true') return;
    if (d.dpp) { const NV = views().filter((v) => v.kind === 'new' && !v.bot), old = NV.filter((v) => v.bad === 'tplc' && d.dpp === 't:' + v.tpl.uid); for (const v of old.length ? old : NV) perm(v.u, d.dpp, d.rev); return paint(); } // 「再點一次才用新的」只換選著舊版的那幾位,別位的不動
    if (d.dpf) return popO(b);
    if ('dpv' in d) { const m = MP; if (!m) return; if (m.f === 'P') perm(m.u, d.dpv, d.rev); else if (d.dpv) X.repo[m.u] = d.dpv; else delete X.repo[m.u]; popX(); return paint(m.k); }
    if (ACT[d.dp]) ACT[d.dp](b);
  }, true);
  document.addEventListener('input', (e) => { const t = e.target; if (!t || !t.dataset) return; if (t.id === 'r40job') { const L = picks(), u = L.length === 1 && own(L[0].u, 1) ? L[0].u : ''; if (u) { X.box = u; X.each[u] = t.value; } else X.txt = t.value; } else if (t.dataset.dpe) X.each[t.dataset.dpe] = t.value; else return; refoot(); });
  document.addEventListener('compositionstart', (e) => { const t = e.target; COMP = t && t.dataset && (t.id === 'r40job' || t.dataset.dpe) ? t : null; });
  document.addEventListener('compositionend', () => { if (!COMP) return; COMP = null; if (LATE) { LATE = false; later(0, () => { if (isUp()) paint(); }); } });
  document.addEventListener('keydown', (e) => { if (e.key !== 'Escape' || e.isComposing) return; tidy(); const lc = document.getElementById('r40card'); if (lc && !lc.hidden) return; if (MP) { e.preventDefault(); e.stopImmediatePropagation(); popX(true); } else if (X.card || (isUp() && !(document.getElementById('pop') || {}).innerHTML)) { e.preventDefault(); e.stopImmediatePropagation(); ACT.close(); } }, true);
  addEventListener('pagehide', stow);
  if (typeof draw === 'function') { const d0 = draw; draw = function () { const r = d0.apply(this, arguments); woke(); return r; }; } // eslint-disable-line no-global-assign
  if (typeof AIB_PAGE === 'object' && AIB_PAGE && AIB_PAGE.keep) AIB_PAGE.keep('r40.dispatch', packed); // 換新版、重新配對前:字交給 aib-page.js 留著,像密碼的它會先說
  if (typeof AIB_PAGE === 'object' && AIB_PAGE && AIB_PAGE.busy) AIB_PAGE.busy('r40.dispatch', () => MQ.Q.some((j) => j.st === 'going')); // 正在送第一句:等它送完再換新版
  window.r40dispatch = { draw: paint, useTpl, tplSaved, baseNow, open, btn: btnHtml, take, opened, refused, stuck, cards: () => cards(true), sess: (L) => { MQ.sess(L); if (WANT) poke(); }, nw: nwCard, init(o) { Object.assign(D, o); restore(); if (has() || X.say) side(); }, _t: api, _x: () => X, _mq: MQ, _go: go };
  if (window.__r40dispatchHook) window.__r40dispatchHook();
})();
