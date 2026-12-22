// r40 頂列「設定」頁下半:本人確認方式、自動接續上限、AI 互傳上限、AIB 狀態與結束 AIB、預覽清單(b58db 12-16;9ad07 派工:舊頁 ⚙️ 設定有、新畫面還沒有的幾塊搬過來,39ac5 實開對過)
// 畫法:shell.js 的 set() 最後叫 r40set.html()(r40-split S32);資料變了只換 #r40set 這一塊,不叫整頁重畫。
// 讀寫照舊頁 ws.js 那幾塊(同一組 act、同一套判斷),不新增後端;改設定一律走 r40owner.act(aibd 要本人驗證就跳 r40 的確認窗)。
// 能不能做由 aibd 判:只收這台內建頁的本配對,其他頁回 page_only ⇒ 照寫「只能在這台 AIB 自己的頁面改」。aibd 沒有那個 act ⇒ 那一塊不畫。
(function () {
  'use strict';
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const ST = { act: null, ver: null, get: null, at: 0 };
  const has = (t) => { const v = ST.ver && ST.ver(), c = v && v.capabilities; return !!(c && Array.isArray(c.acts) && c.acts.includes(t)); };
  const codeOf = (e) => (e && (e.code || (e.body && (e.body.reason || e.body.code)))) || '';
  const own = (type, body, what) => (window.r40owner ? window.r40owner.act(type, body || {}, what) : ST.act(Object.assign({ type }, body || {})));
  const said = (e) => (window.r40owner && window.r40owner.said(e)) || '';
  const msgHtml = (m) => (m ? `<p class="r40setm${m.bad ? ' bad' : ''}" role="${m.bad ? 'alert' : 'status'}">${esc(m.text)}</p>` : '');
  const sec = (id, title, inner) => `<section id="${id}"><h2>${esc(title)}</h2>${inner}</section>`;

  /* ---------- 本人確認方式(ws.js omHtml / omSet;c2f0b PLAN-owner-method r2):讀 owner_method_status {method, can_change, why, cleared};改 owner_method_set {to} ---------- */
  const OM_ST = 'owner_method_status', OM_SET = 'owner_method_set';
  const OM = {
    title: '本人確認方式', biometry: '目前用指紋。', password: '目前用登入密碼。', windows_hello: '目前用 Windows Hello(PIN、指紋或臉,由 Windows 設定決定)。',
    winHow: '要改請到 Windows 設定 › 帳戶 › 登入選項。', toPw: '改用登入密碼', toBio: '改回指紋',
    warn: '用指紋:只有你的手指能核准 AIB 的動作。用登入密碼:知道這台電腦登入密碼的人,都能核准 AIB 的動作。之後可以在設定裡改回來。',
    sure: '確定改用登入密碼', no: '不要', wait: '等你在本人確認視窗按…', donePw: '已改成登入密碼。', doneBio: '已改回指紋。', fail: '沒有改:',
    cleared: 'AIB 啟動時清掉了一筆跟這次配對對不上的確認方式紀錄(可能是手動刪過檔,或有人動過)。現在只用指紋。', clearedPick: '要改用登入密碼,在這裡重新選一次。',
    nokey: '這次 AIB 啟動時沒有讀到本人確認的金鑰:現在不能做本人確認,也不能改方式。', notHere: '這台不能改本人確認方式。', cancel: '你按了取消,沒有改。',
    pageOnly: '只有這台 AIB 的內建頁能改。', read: '讀不到目前的方式。',
    omReset: '目前只用指紋:本人確認的金鑰或紀錄跟配對時不同。要重設:關掉 AIB,刪掉資料夾裡的 pair-key-pin.json 和 pair-key-method.json,再打開 AIB 重新配對一次。',
  };
  const OM_RESET = ['owner_key_not_as_paired', 'owner_method_no_pin', 'owner_method_record_not_as_paired', 'owner_method_pin_not_moved'];
  const OM_WHY = { owner_key_not_as_paired: 'omReset', owner_method_not_here: 'notHere', user_cancel: 'cancel', page_only: 'pageOnly' };
  const O = { d: null, bad: false, busy: false, ask: false, msg: null };
  async function omLoad() {
    if (!has(OM_ST)) return;
    try { const r = await ST.act({ type: OM_ST }); O.d = r && typeof r === 'object' && !Array.isArray(r) && typeof r.method === 'string' ? r : null; O.bad = !O.d; } catch (e) { O.d = null; O.bad = true; }
  }
  function omHtml() {
    if (!has(OM_ST)) return '';
    const d = O.d, msg = msgHtml(O.msg), btn = (k, t) => `<button type="button" class="s" ${k}>${esc(t)}</button>`;
    if (!d) return sec('r40om', OM.title, `<p class="dim">${O.bad ? esc(OM.read) : '…'}</p>${msg}`);
    if (OM_RESET.includes(d.why)) return sec('r40om', OM.title, `<p>${esc(OM.omReset)}</p>${msg}`); // 改不了,只寫重設的出路
    const m = d.method, set = has(OM_SET) && d.can_change === true;
    if (m === 'unknown') return sec('r40om', OM.title, `<p>${esc(OM.nokey)}</p>${msg}`); // 沒讀到金鑰 = 這次啟動本人確認都關:只寫定字
    let now = /^(biometry|password|windows_hello)$/.test(m) ? OM[m] : OM.read;
    if (d.cleared === 'owner_method_record_cleared' && m === 'biometry') now = OM.cleared + (set ? OM.clearedPick : '');
    let act = '';
    if (m === 'windows_hello') now += OM.winHow; // Windows 不能在 AIB 裡選:照實寫去哪改
    else if (O.busy) act = `<button type="button" class="s" disabled>${esc(OM.wait)}</button>`;
    else if (set && m === 'biometry' && O.ask) act = btn('data-r40omno', OM.no) + btn('data-r40omset="password"', OM.sure); // 換成較弱的要按兩次(只防誤按;真正的證明是本人確認窗)
    else if (set && m === 'biometry') act = btn('data-r40omask', OM.toPw);
    else if (set && m === 'password') act = btn('data-r40omset="biometry"', OM.toBio); // 改回較嚴的不用先問
    return sec('r40om', OM.title, `<p>${esc(now)}</p>${O.ask && !O.busy ? `<p class="dim r40setw">${esc(OM.warn)}</p>` : ''}${act ? `<div class="seg">${act}</div>` : ''}${msg}`);
  }
  async function omSet(to) {
    if (O.busy || !O.d || (to !== 'password' && to !== 'biometry') || !has(OM_SET) || O.d.can_change !== true) return;
    if (to === 'password' && !O.ask) return; // 沒先看過說明不送
    O.busy = true; O.ask = false; O.msg = null; repaint();
    try { await own(OM_SET, { to }, to === 'password' ? '本人確認改用登入密碼' : '本人確認改回指紋'); O.msg = { bad: false, text: to === 'password' ? OM.donePw : OM.doneBio }; }
    catch (e) { const k = OM_WHY[codeOf(e)]; O.msg = { bad: true, text: k ? OM[k] : said(e) || OM.fail + (codeOf(e) || '連不上') }; }
    O.busy = false; await omLoad(); repaint();
  }

  /* ---------- 自動接續上限(ws.js naHtml / naSet;5b560,aibd 18992 #947):next_auto_status → {limit};next_auto_set {limit: 0..99},0 = 關 = 不限 ---------- */
  const NA_ST = 'next_auto_status', NA_SET = 'next_auto_set', NA_DEF = 5;
  const NAW = {
    title: '自動接續上限', isOff: '目前不限:AI 做完寫的下一步,會一直自動接著送給它。', isOn: '目前:同一席連續自動送 {n} 次就停,等你打字給它再接續。', on: '開上限',
    n1: '連續', n2: '次就停', nLabel: '連續幾次就停(1–99)', save: '改成這個次數', note: '每次改這個設定,所有席都從 0 重新算。', read: '讀不到目前的設定。',
    pageOnly: '只能在這台 AIB 自己的頁面改。', fail: '沒改成:', doneOn: '已開上限:連續 {n} 次就停。', doneOff: '已關掉上限:不限次數。', bad: '次數要是 1 到 99。',
  };
  const naOk = (n) => Number.isInteger(n) && n >= 0 && n <= 99;
  const N = { d: null, bad: false, off: false, busy: false, n: NA_DEF, msg: null };
  async function naLoad() {
    if (!has(NA_ST)) return;
    try { const r = await ST.act({ type: NA_ST }); N.d = r && typeof r === 'object' && naOk(r.limit) ? { limit: r.limit } : null; N.bad = !N.d; N.off = false; if (N.d && N.d.limit > 0) N.n = N.d.limit; }
    catch (e) { N.d = null; N.bad = true; N.off = codeOf(e) === 'page_only'; }
  }
  function naHtml() {
    if (!has(NA_ST)) return '';
    const d = N.d, msg = msgHtml(N.msg);
    if (!d) return sec('r40na', NAW.title, `<p class="dim">${N.bad ? esc(N.off ? NAW.pageOnly : NAW.read) : '…'}</p>${msg}`);
    const can = has(NA_SET) && !N.busy, on = d.limit > 0, n = naOk(N.n) && N.n > 0 ? N.n : NA_DEF, dis = can ? '' : ' disabled';
    const sw = `<label class="row"><input type="checkbox" data-r40naon${on ? ' checked' : ''}${dis}><span>${esc(NAW.on)}</span></label>`;
    const num = on ? `<div class="seg r40nan"><span>${esc(NAW.n1)}</span><input type="number" data-r40nanum min="1" max="99" step="1" value="${n}"${dis} aria-label="${esc(NAW.nLabel)}"><span>${esc(NAW.n2)}</span><button type="button" class="s" data-r40naset${dis}>${esc(NAW.save)}</button></div>` : '';
    return sec('r40na', NAW.title, `<p>${esc(on ? NAW.isOn.replace('{n}', String(d.limit)) : NAW.isOff)}</p>${sw}${num}<p class="dim">${esc(NAW.note)}</p>${msg}`);
  }
  async function naSet(limit) {
    if (N.busy || !has(NA_SET)) return;
    if (!naOk(limit)) { N.msg = { bad: true, text: NAW.bad }; repaint(); return; }
    N.busy = true; N.msg = null; repaint();
    try { const r = await own(NA_SET, { limit }, limit > 0 ? '自動接續上限改成連續 ' + limit + ' 次' : '關掉自動接續上限'); const v = r && naOk(r.limit) ? r.limit : limit; N.d = { limit: v }; if (v > 0) N.n = v; N.msg = { bad: false, text: v > 0 ? NAW.doneOn.replace('{n}', String(v)) : NAW.doneOff }; }
    catch (e) { N.msg = { bad: true, text: codeOf(e) === 'page_only' ? NAW.pageOnly : said(e) || NAW.fail + (codeOf(e) || '連不上') }; }
    N.busy = false; repaint();
  }

  /* ---------- 草稿停手幾秒暫存(r46;預設 3,1–30;存在這台瀏覽器,不經 aibd:讀寫走 r40data.draftSecs / draftSecsSave,ws.js dsSecs 讀同一個鍵) ---------- */
  const DR_DEF = 3;
  const DRW = { title: '草稿暫存', now: '打字停下 {n} 秒,就把輸入框的草稿暫存在這個分頁;重新整理後放回。關掉分頁就不在了。', n1: '停下', n2: '秒就暫存', nLabel: '停下幾秒暫存(1–30)', save: '改成這個秒數', done: '已改成停下 {n} 秒暫存。', bad: '秒數要是 1 到 30。', fail: '沒改成:這台瀏覽器不讓這頁存設定。' };
  const drOk = (n) => Number.isInteger(n) && n >= 1 && n <= 30;
  const D = { msg: null };
  const drGet = () => { const d = window.r40data, v = d && typeof d.draftSecs === 'function' ? d.draftSecs() : DR_DEF; return drOk(v) ? v : DR_DEF; };
  function drHtml() {
    const n = drGet();
    const num = `<div class="seg r40drn"><span>${esc(DRW.n1)}</span><input type="number" data-r40drnum min="1" max="30" step="1" value="${n}" aria-label="${esc(DRW.nLabel)}"><span>${esc(DRW.n2)}</span><button type="button" class="s" data-r40drset>${esc(DRW.save)}</button></div>`;
    return sec('r40dr', DRW.title, `<p>${esc(DRW.now.replace('{n}', String(n)))}</p>${num}${msgHtml(D.msg)}`);
  }
  function drSet(n) {
    if (!drOk(n)) { D.msg = { bad: true, text: DRW.bad }; repaint(); return; }
    const d = window.r40data, done = !!(d && typeof d.draftSecsSave === 'function' && d.draftSecsSave(n));
    D.msg = done ? { bad: false, text: DRW.done.replace('{n}', String(n)) } : { bad: true, text: DRW.fail };
    repaint();
  }

  /* ---------- 附件上限(r46;Andy「截圖上限開放至8張，也要有一個設定頁」;9ad07 (e);18992 DESIGN-attach8 bee2dc02):
     數字只照 aibd 的 capabilities.attach {max, min, ceiling};改用 attach_limit_set {max}(只在本機頁面)。舊 aibd 沒報 ⇒ 寫固定 4、沒有鈕 ---------- */
  const AT_SET = 'attach_limit_set', AT_OLD = 4;
  const ATW = { title: '附件上限', now: '一次最多 {n} 個(圖、長文、檔案合計)。', range: '可設 {n}–{m} 個。', old: '這版 AIB 固定一次最多 {n} 個,要新版才能改。', n1: '一次最多', n2: '個', save: '改成這個數', bad: '要是 {n} 到 {m} 之間的整數', done: '已改成一次最多 {n} 個', pageOnly: '只能在這台 AIB 自己的頁面改。', fail: '沒改成:' };
  const atCap = () => { const V = (ST.ver && ST.ver()) || {}, a = V.capabilities && V.capabilities.attach; return a && typeof a === 'object' && Number.isInteger(a.max) && a.max >= 1 ? a : null; };
  const AT = { busy: false, msg: null };
  const fill = (t, n, m) => t.replace('{n}', String(n)).replace('{m}', String(m));
  function atHtml() {
    const a = atCap();
    if (!a) return sec('r40at', ATW.title, `<p>${esc(fill(ATW.old, AT_OLD))}</p>`);
    const lo = Number.isInteger(a.min) && a.min >= 1 ? a.min : 1, can = Number.isInteger(a.ceiling) && has(AT_SET) && !AT.busy, dis = can ? '' : ' disabled';
    const num = Number.isInteger(a.ceiling) && has(AT_SET) ? `<div class="seg r40atn"><span>${esc(ATW.n1)}</span><input type="number" data-r40atnum min="${lo}" max="${a.ceiling}" step="1" value="${a.max}"${dis} aria-label="${esc(ATW.n1)}"><span>${esc(ATW.n2)}</span><button type="button" class="s" data-r40atset${dis}>${esc(ATW.save)}</button></div><p class="dim">${esc(fill(ATW.range, lo, a.ceiling))}</p>` : '';
    return sec('r40at', ATW.title, `<p>${esc(fill(ATW.now, a.max))}</p>${num}${msgHtml(AT.msg)}`);
  }
  async function atSet(v) {
    const a = atCap(); if (AT.busy || !a || !Number.isInteger(a.ceiling) || !has(AT_SET)) return;
    const lo = Number.isInteger(a.min) && a.min >= 1 ? a.min : 1;
    if (!(Number.isInteger(v) && v >= lo && v <= a.ceiling)) { AT.msg = { bad: true, text: fill(ATW.bad, lo, a.ceiling) }; repaint(); return; }
    AT.busy = true; AT.msg = null; repaint();
    try { const r = await own(AT_SET, { max: v }, '附件上限改成一次 ' + v + ' 個'), got = r && Number.isInteger(r.max) ? r.max : v; a.max = got; AT.msg = { bad: false, text: fill(ATW.done, got) }; }
    catch (e) { AT.msg = { bad: true, text: codeOf(e) === 'page_only' ? ATW.pageOnly : said(e) || ATW.fail + (codeOf(e) || '連不上') }; }
    AT.busy = false; repaint();
  }

  /* ---------- AI 互傳上限(ws.js tlHtml / tlSet;5b560 DESIGN-talk-limit-switch r0):talk_limit_status → {level, seat_per_hour, cabin_per_hour, round_limit};talk_limit_set {level} ---------- */
  // 只動「一席一小時」;整艙一小時與兩席 40 輪不管哪一檔都在(數字照 aibd 給的寫)。按一檔就送
  const TL_ST = 'talk_limit_status', TL_SET = 'talk_limit_set', TL_LV = ['standard', 'wide', 'off', 'unlimited'];
  const TLW = {
    title: 'AI 互傳上限', standard: '標準', wide: '放寬', off: '關閉', isStd: '目前:每位夥伴一小時最多傳 {n} 封。', isWide: '目前:放寬,每位夥伴一小時最多傳 {n} 封。',
    isOff: '目前:不限每位夥伴一小時的封數。', keep: '整艙上限與 40 輪上限仍在:整艙一小時合計 {c} 封會先停,兩位夥伴來回 {r} 輪沒有人插話也會停。',
    read: '讀不到目前的設定。', pageOnly: '只能在這台 AIB 自己的頁面改。', fail: '沒改成:', done: '已改好。',
    // 全不設限(b58db 12-19 r47,DESIGN-r47-talk-perm-page r3 一之 1;接口 API-talk-open-perm-raise r2)
    unlimited: '全不設限', isUn: '目前:全不設限,開到 {x},重開 AIB 也還在。', unHow: '選「全不設限」:上面這些都不擋,用量會增加。本人確認一次,開 7 天。',
    unKeep: '整艙一小時的封數超過標準會提醒你,不會停。', perMin: '兩位夥伴之間每分鐘最多 {n} 封仍在,防止壞掉的迴圈。', toStd: '要停,按「標準」就回去,不用再確認;從現在重新算,不會馬上停。',
    pairs: '照現在,自己到期時有 {n} 對會停。', noWin: '要先打開本人確認,才能選全不設限。', dropped: '上次開的全不設限,這次沒有採用({x})。', back: '回到標準',
    notKept: '這次關了,但存不進去,重開 AIB 可能又會打開。', store: 'AIB 存不進去,沒有改。',
  };
  const tlN = (n) => (Number.isInteger(n) && n > 0 && n < 100000 ? n : null);
  function tlTake(r) {
    if (!r || typeof r !== 'object' || !TL_LV.includes(r.level)) return null;
    const more = { offered: r.offered === true, why: String(r.not_offered_why || ''), pm: tlN(r.per_minute), dropped: r.dropped ? String(r.dropped) : '' };
    // 全不設限:四格全是 null 才算,又要有到期的時刻;帶著數字 ⇒ 當讀不到,不猜
    if (r.level === 'unlimited') return ['seat_per_hour', 'cabin_per_hour', 'round_limit', 'thread_quiet_limit'].every((k) => r[k] === null) && Number.isFinite(r.until) && r.until > 0 ? Object.assign(more, { level: r.level, n: null, c: null, r: null, until: r.until, pairs: tlN(r.stops_if_standard && r.stops_if_standard.pairs) }) : null;
    const c = tlN(r.cabin_per_hour), rd = tlN(r.round_limit), n = r.seat_per_hour === null ? null : tlN(r.seat_per_hour);
    if (!c || !rd || (r.level === 'off') !== (n === null)) return null; // 檔位跟數字對不上就當讀不到,不猜
    return Object.assign(more, { level: r.level, n, c, r: rd });
  }
  const TL = { d: null, bad: false, off: false, busy: false, msg: null };
  async function tlLoad() {
    if (!has(TL_ST)) return;
    try { tlGot(await ST.act({ type: TL_ST }), true); } catch (e) { TL.d = null; TL.bad = true; TL.off = codeOf(e) === 'page_only'; }
  }
  // 狀態有兩個地方在讀(這裡、頂列標記 r40-raise.js):誰讀到就交給另一邊,不各問一次
  function tlGot(r, tell) { TL.d = tlTake(r); TL.bad = !TL.d; TL.off = false; if (tell && window.r40talk) window.r40talk.got(r); }
  function tlHtml() {
    if (!has(TL_ST)) return '';
    const d = TL.d, msg = msgHtml(TL.msg);
    if (!d) return sec('r40tl', TLW.title, `<p class="dim">${TL.bad ? esc(TL.off ? TLW.pageOnly : TLW.read) : '…'}</p>${TL.bad && !TL.off && has(TL_SET) ? `<div class="seg"><button type="button" class="s" data-r40tlset="standard"${TL.busy || (window.r40talk && window.r40talk.asking()) ? ' disabled' : ''}>${esc(TLW.back)}</button></div>` : ''}${msg}`);
    const R = window.r40talk, hold = !!(R && R.held()), un = d.level === 'unlimited';
    const can = has(TL_SET) && !TL.busy && !(R && R.asking()); // 正在等本人確認:其他檔也先停,免得後到的蓋掉
    const now = un ? TLW.isUn.replace('{x}', R ? R.when(d.until) : '') : d.level === 'off' ? TLW.isOff : (d.level === 'wide' ? TLW.isWide : TLW.isStd).replace('{n}', String(d.n));
    const p = (L) => L.filter(Boolean).map((t) => `<p class="dim">${esc(t)}</p>`).join(''), pm = d.pm && TLW.perMin.replace('{n}', String(d.pm)), plain = (t) => t.replace(/[^\w .:-]/g, '').slice(0, 60);
    const btn = (lv) => `<button type="button" class="s${d.level === lv ? ' on' : ''}" data-r40tlset="${lv}" aria-pressed="${d.level === lv}"${can && d.level !== lv && !(hold && lv === 'unlimited') ? '' : ' disabled'}>${esc(TLW[lv])}</button>`;
    return sec('r40tl', TLW.title, `<p>${esc(now)}</p><div class="seg">${TL_LV.filter((lv) => lv !== 'unlimited' || un || (d.offered && R)).map(btn).join('')}</div>${un ? p([TLW.toStd, TLW.unKeep, d.pairs && TLW.pairs.replace('{n}', String(d.pairs)), pm]) : `<p class="dim">${esc(TLW.keep.replace('{c}', String(d.c)).replace('{r}', String(d.r)))}</p>${p([d.offered && R ? TLW.unHow : d.why === 'owner_window_none' && TLW.noWin, d.offered && R && pm])}`}${d.dropped ? p([TLW.dropped.replace('{x}', plain(d.dropped))]) : ''}${R ? msgHtml(R.note()) : ''}${msg}`);
  }
  async function tlSet(level) {
    if (TL.busy || !has(TL_SET) || !TL_LV.includes(level)) return;
    if (window.r40talk && window.r40talk.asking()) return;
    if (level === 'unlimited') { TL.msg = null; if (TL.d && TL.d.offered && window.r40talk) await window.r40talk.open(); return; } // 要本人確認、可能斷線後重讀:頂列、卡片、這裡共用同一條
    TL.busy = true; TL.msg = null; repaint();
    try { const r = await own(TL_SET, { level }, 'AI 互傳上限改成「' + TLW[level] + '」'); if (!tlTake(r)) throw Object.assign(new Error('odd'), { code: '回答不對' }); if (window.r40talk) window.r40talk.drop(); tlGot(r, true); TL.msg = { bad: false, text: TLW.done }; }
    catch (e) { const c = codeOf(e); if (c === 'talk_limit_closed_not_kept' && window.r40talk) window.r40talk.drop(); TL.msg = c === 'talk_limit_closed_not_kept' ? { bad: false, text: TLW.notKept } : { bad: true, text: c === 'page_only' ? TLW.pageOnly : c === 'talk_limit_store' ? TLW.store : said(e) || TLW.fail + (c || '連不上') }; await tlLoad(); }
    TL.busy = false; repaint();
  }

  /* ---------- AIB 狀態與結束 AIB(ws.js aqHtml / aqGo / aqEnd / aqHeard;ebab8 12-03,aibd 08de5 act aib_quit 回 202 {quitting:true}) ---------- */
  // 會把所有席一起停 ⇒ 先按「結束 AIB」只開警告窗(Andy 12-03 23:50:頁面自己的窗,說完 AIB 停、夥伴中斷、這一頁也會關、要再開按捷徑),再按「確定結束」才送;
  // 能不能結束由 aibd 判(只收這台內建頁的已確認配對,要本人驗證就跳 r40 的確認窗)。狀態只寫頁面讀得到的:執行中、版本、紀錄檔名
  const AQ_ACT = 'aib_quit';
  const AQW = {
    odd: '回答不對,AIB 可能還在跑;重新整理頁面看看', title: 'AIB 狀態', run: '執行中', ver: '版本 {x}', log: '紀錄檔:AIB 資料夾裡的 aibd.log', logAt: '紀錄檔:{x}', quit: '結束 AIB',
    ask: 'AIB 會停止,所有正在進行的夥伴都會中斷。', askN: '現在有 {x} 位夥伴在跑,會一起停。', askAgain: '要再開,按桌面上的 AIB 捷徑。確定要結束嗎?', sure: '確定結束', no: '取消',
    busy: '正在結束…', fail: '沒結束成:', pageOnly: '只有這台電腦上的 AIB 內建頁面能結束 AIB', askTitle: '要結束 AIB 嗎?', askPage: '這個 AIB 頁面也會關閉。',
    endTitle: 'AIB 已結束', endBody: '可以關掉這個分頁;要再開請按桌面上的 AIB 捷徑。', maybeTitle: 'AIB 可能已經結束', maybeBody: '送出後沒收到回答。重新整理頁面看看;要再開請按桌面上的 AIB 捷徑。',
  };
  const aqW = (k, x) => (x === undefined ? AQW[k] : AQW[k].replace('{x}', String(x)));
  const Q = { ask: false, busy: false, asking: false, err: '', ended: false, heard: null };
  // 開著的夥伴:外框 S.open 裡開好、沒有關掉的(r40 左欄「AI 在做什麼」同一份)
  const running = () => { try { return S.open.filter((o) => o.st === 'ok' && !(window.r40stop && window.r40stop.isOff && window.r40stop.isOff(o))).length; } catch (e) { return 0; } }; // eslint-disable-line no-undef
  function aqHtml() {
    if (!has(AQ_ACT)) return '';
    const V = (ST.ver && ST.ver()) || {};
    const v = typeof V.version === 'string' && /^[0-9A-Za-z.+_-]{1,40}$/.test(V.version) ? V.version : '';
    const lf = typeof V.log_file === 'string' && V.log_file.length <= 300 && !/[\u0000-\u001f]/.test(V.log_file) ? V.log_file : '';
    const st = `<span class="r40aqrun">● ${esc(aqW('run'))}</span>${v ? ' · ' + esc(aqW('ver', v)) : ''} · ${esc(lf ? aqW('logAt', lf) : aqW('log'))}`;
    const b = Q.busy ? `<button type="button" class="s" disabled>${esc(aqW('busy'))}</button>` : `<button type="button" class="s" data-r40aqask>${esc(aqW('quit'))}</button>`;
    return sec('r40aq', aqW('title'), `<p class="dim">${st}</p><div class="seg">${b}</div>${Q.err ? msgHtml({ bad: true, text: aqW('fail') + Q.err }) : ''}`);
  }
  const $o = () => document.getElementById('over');
  function aqDlg() {
    const box = $o(); if (!box) return;
    if (!Q.ask || Q.busy) { if (box.querySelector('[data-r40aqdlg]')) box.innerHTML = ''; return; }
    const n = running();
    box.innerHTML = `<div class="ov"><div class="sys" data-r40aqdlg role="alertdialog" aria-modal="true" aria-labelledby="r40aqt"><h2 id="r40aqt">${esc(aqW('askTitle'))}</h2><p>${esc(aqW('ask'))}${n ? esc(aqW('askN', n)) : ''}</p><p><b>${esc(aqW('askPage'))}</b></p><p>${esc(aqW('askAgain'))}</p>`
      + `<div class="acts"><button type="button" class="s" data-r40aqno>${esc(aqW('no'))}</button><button type="button" class="s red" data-r40aqgo>${esc(aqW('sure'))}</button></div></div></div>`;
    const c = box.querySelector('[data-r40aqno]'); if (c) c.focus();
  }
  async function aqGo() {
    if (Q.busy || !Q.ask || !has(AQ_ACT)) return; // 沒先看過警告不送
    Q.busy = true; Q.ask = false; Q.err = ''; aqDlg(); repaint();
    let done = false, lost = false;
    try { const r = await own(AQ_ACT, {}, '結束 AIB'); if (r && r.quitting === true) done = true; else Q.err = aqW('odd'); }
    catch (e) { lost = !(e && (e.status || e.code)); Q.err = lost ? '' : codeOf(e) === 'page_only' ? aqW('pageOnly') : said(e) || codeOf(e) || '連不上'; } // 送出後沒收到回答(連線斷)= 可能已經結束
    Q.busy = false; repaint();
    if (done) aqEnd(false, false); else if (lost) aqEnd(false, true);
  }
  // 結束之後:整頁換成一張靜態卡(不留能按的舊畫面、停掉這一頁的計時、不再連 AIB),再試著關分頁;同一台開著的其他 AIB 分頁經 BroadcastChannel 收到後自己確認
  // maybe = 送出後沒收到回答:照實寫「可能已經結束」、不關頁
  function aqEnd(fromOther, maybe) {
    if (Q.ended) return; Q.ended = true; Q.ask = false;
    if (!fromOther && typeof BroadcastChannel === 'function') { try { new BroadcastChannel('aib-quit').postMessage(maybe ? 'maybe' : 'quit'); } catch (e) { /* 沒有就只關這一頁 */ } }
    let top = 0; try { top = setTimeout(() => {}, 0); } catch (e) { top = 0; }
    for (let i = top; i > 0; i--) { clearTimeout(i); clearInterval(i); } // 這一頁自己的計時器編號(CSP 只載我們自己的檔)
    // 不改寫 window.fetch,r40 的規矩是不蓋它;計時器已停、畫面已換,舊畫面的程式不會再被叫
    const tk = maybe ? 'maybeTitle' : 'endTitle', bk = maybe ? 'maybeBody' : 'endBody';
    try { document.title = aqW(tk); } catch (e) { /* 標題不擋 */ }
    document.body.innerHTML = `<main class="r40aqend" role="status"><h1>${esc(aqW(tk))}</h1><p>${esc(aqW(bk))}</p></main>`;
    if (!maybe) { try { window.close(); } catch (e) { /* 關不掉就留靜態卡 */ } }
  }
  // 別的分頁說結束了:先問 AIB 還在不在(health,每秒一次、最多 15 秒);連不上才換卡;說 quitting = 正在收尾,繼續等;答得到又沒說 quitting = 沒在結束,照舊
  async function aqHeard(kind) {
    if (Q.ended) return; if (Q.heard !== 'quit') Q.heard = kind;
    if (Q.asking) return; // 正在查就不再開新的(afb95 REVIEW-batch-1216 N3:連送很多則不會同時跑很多個迴圈);quit 蓋過 maybe 照記在 Q.heard
    Q.asking = true;
    try { await aqPoll(); } finally { Q.asking = false; }
  }
  async function aqPoll() {
    const f = window.fetch;
    for (let i = 0; i < 15; i++) {
      let up = false, winding = false;
      try { const r = await f('/api/v1/health', { cache: 'no-store', credentials: 'omit' }); up = !!(r && r.ok); if (up) { try { const j = await r.json(); winding = !!(j && j.quitting === true); } catch (e) { winding = false; } } } catch (e) { up = false; }
      if (!up) { aqEnd(true, Q.heard === 'maybe'); return; }
      if (!winding) { Q.heard = null; return; }
      await new Promise((res) => setTimeout(res, 1000));
    }
  }
  if (typeof BroadcastChannel === 'function') { try { new BroadcastChannel('aib-quit').onmessage = (m) => { if (m && (m.data === 'quit' || m.data === 'maybe')) aqHeard(m.data); }; } catch (e) { /* 舊瀏覽器:斷線時照舊 */ } }
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && PV.cur && document.querySelector('[data-r40pvdlg]')) { e.preventDefault(); e.stopImmediatePropagation(); PV.cur = null; PV.err = ''; pvAsk(); } }, true);
  document.addEventListener('keydown', (e) => {
    const d = document.querySelector('[data-r40aqdlg]'); if (!d || !Q.ask) return;
    if (e.key === 'Escape') { e.preventDefault(); e.stopImmediatePropagation(); Q.ask = false; aqDlg(); return; }
    if (e.key === 'Tab') { const b = [...d.querySelectorAll('button')]; if (!b.length) return; const i = b.indexOf(document.activeElement), j = e.shiftKey ? (i <= 0 ? b.length - 1 : i - 1) : (i < 0 || i >= b.length - 1 ? 0 : i + 1); e.preventDefault(); b[j].focus(); }
  }, true);

  /* ---------- 預覽清單(ws.js pvRow / pvListDlg / pvDialog / pvOp;SPEC §20b、§23,a9136 79a88238 / 0969c6e1,7b81e preview_open) ---------- */
  // 讀 GET /api/v1/previews {previews:[{id, name, what, card, by, head, version, sha256, url, stage, running, sample, retired, not_usable, seats_running}], in_preview};
  // 開 = 先看說明、按同意才送 preview_start {id, version, sha256, consent:true}(同意綁這一個預覽 + 這一版);關 = 先講會停幾席,確定才送 preview_stop,再讀到 running:false 才算關好;
  // 打開 = preview_open 拿一次性的票開新分頁(舊 aibd 沒有就用清單的 url);新增 preview_add {name, what?, card?};下架 preview_retire(要先關);記定版 preview_fix {id, words, head?}。
  // 這一頁本身是預覽區(in_preview / version.preview)⇒ 不畫清單(預覽裡不管別的預覽)。aibd 的示意列(sample)只能看。
  const PV_TEXT = [
    '這是還沒審過、還沒跑完測試的版本,可能打不開、可能有壞掉的地方。',
    '它開在「非正式區」:另一個位址、另一份資料;你在裡面做的事不會進正式的資料,正式區照常運作、不受影響。',
    '非正式區要另外配對一次;在裡面開 Claude 的席,第一次也要另外登入一次。',
    '在非正式區開「能改程式的席」,它改的是這台電腦上真的檔案——這一點跟正式區一樣,不會因為是預覽就變成假的。',
    '隨時可以取消勾選,非正式區就關掉;裡面的資料留著,下次再開還在,也可以選擇清掉。',
  ];
  const PV_STAGE = ['能看', '已定版', '能用中', '已進正式'];
  const PV_STAGE_KEY = { see: 0, look: 0, viewable: 0, fixed: 1, frozen: 1, usable: 2, building: 2, shipped: 3, live: 3 };
  const pvStage = (x) => { const v = x && (x.station != null ? x.station : x.stage); if (typeof v === 'number') return Math.max(0, Math.min(3, v)); const k = PV_STAGE.indexOf(v); return k >= 0 ? k : PV_STAGE_KEY[String(v || '').toLowerCase()] || 0; };
  const PV_ERR = {
    preview_needs_built_in_page: '只有內建頁、而且是這次親手配對的才能開非正式區', preview_unavailable: '這個預覽現在沒有可用的版本',
    preview_running_other: '這個預覽正在跑另一版:先把它關掉,再開這一版', preview_not_started: '沒開起來,稍後再試', consent_required: '要在這個視窗按同意才能開',
    sha256_bad: '這個預覽的指紋不對,重新整理這一頁再試', page_only: '只能在這台 AIB 自己的頁面做。',
  };
  const LOCAL = /^http:\/\/(127\.0\.0\.1|localhost|\[::1\]):\d+\//;
  const idem = () => (window.crypto && crypto.randomUUID ? crypto.randomUUID() : String(Date.now()) + Math.random().toString(16).slice(2));
  const PV = { L: null, off: 0, demo: false, zone: false, adding: false, fixing: null, stopAsk: null, stopping: null, cur: null, msg: null, err: '' };
  const pvErr = (e) => PV_ERR[codeOf(e)] || said(e) || codeOf(e) || '連不上';
  async function pvLoad() {
    if (!ST.get) return;
    let r = null; try { r = await ST.get('/api/v1/previews'); } catch (e) { r = null; }
    const V = (ST.ver && ST.ver()) || {};
    PV.zone = !!(r && r.in_preview === true) || V.preview === true || V.channel === 'preview';
    if (!r || !Array.isArray(r.previews)) { PV.L = null; PV.off = 0; PV.demo = false; return; }
    const L = r.previews.filter((x) => x && x.id);
    PV.L = L.filter((x) => !x.retired); PV.off = L.filter((x) => x.retired).length; PV.demo = L.length > 0 && L.every((x) => x.sample);
  }
  const pvBy = (x) => { const b = String(x.by || ''); return /^page:/.test(b) ? '這頁新增' : b ? '@' + b.replace(/^seat_/, '').slice(0, 5) : ''; };
  function pvRow(x) {
    const st = pvStage(x), nu = Array.isArray(x.not_usable) ? x.not_usable : [], ver = String(x.head || x.version || '');
    const busy = PV.stopping && PV.stopping.id === x.id, sw = x.sample ? '' : `<label class="row r40pvsw"><input type="checkbox" data-r40pvsw="${esc(x.id)}"${x.running ? ' checked' : ''}${busy ? ' disabled' : ''}><span>${x.running ? '開著' : '關著'}</span></label>`;
    const step = PV_STAGE.map((t, k) => `<span class="r40pvst${k < st ? ' dn' : k === st ? ' nw' : ''}">${esc(t)}</span>`).join('');
    const meta = [pvBy(x), ver ? ver.slice(0, 12) : '', typeof x.seats_running === 'number' ? x.seats_running + ' 席在跑' : ''].filter(Boolean).join(' · ');
    const ops = x.sample ? '' : [
      x.running && x.url ? `<button type="button" class="s" data-r40pvopen="${esc(x.id)}">打開</button>` : '',
      st === 0 ? `<button type="button" class="s" data-r40pvfix="${esc(x.id)}">記定版</button>` : '',
      `<button type="button" class="s" data-r40pvoff="${esc(x.id)}"${x.running ? ' disabled title="先關掉再下架"' : ''}>下架</button>`].join('');
    const n = [x.seats_running, x.running_seats, x.sessions_running].find((v) => typeof v === 'number' && v >= 0);
    const warn = PV.stopAsk === x.id ? `<div class="r40pvwarn" role="alert"><b>要關「${esc(x.name || '預覽')}」嗎?</b> ${esc(n === 0 ? '裡面現在沒有開著的席' : n > 0 ? `裡面開著的 ${n} 席會全部停下` : '裡面開著的席會全部停下')}。資料夾、對話、串都留著;下次打開預覽後,在右欄「停了」那一席按「再啟動」就接回原本的資料夾和對話。`
      + `${busy ? `<p class="dim">${esc(PV.stopping.msg)}</p>` : ''}<div class="seg"><button type="button" class="s" data-r40pvstopno${busy ? ' disabled' : ''}>先不要</button><button type="button" class="s" data-r40pvstopgo="${esc(x.id)}"${busy ? ' disabled' : ''}>確定關掉</button></div></div>` : '';
    const fix = PV.fixing === x.id ? `<div class="seg r40pvf"><input data-r40pvfixw maxlength="200" placeholder="你說「這一版可以」的原話(例:定)" aria-label="定版的原話"><button type="button" class="s" data-r40pvfixgo="${esc(x.id)}">寫入定版</button></div><p class="dim">現在只是記下來,還不會自動往下做。</p>` : '';
    return `<div class="r40pv${x.running ? ' run' : ''}" data-r40pvid="${esc(x.id)}"><div class="r40pv1"><b>${esc(x.name || '預覽')}</b>${x.card ? ` <small>${esc(x.card)}</small>` : ''}${x.sample ? ' <small class="dim" title="清單是空的時 AIB 給的示意列,不能起">示意</small>' : ''}${sw}</div>`
      + `${x.what ? `<p class="dim">${esc(x.what)}</p>` : ''}${meta ? `<p class="dim">${esc(meta)}</p>` : ''}<div class="r40pvsts">${step}</div>`
      + `${x.fixed && x.fixed.words ? `<p class="dim">定版:「${esc(String(x.fixed.words).slice(0, 80))}」</p>` : ''}${ops ? `<div class="seg">${ops}</div>` : ''}${warn}${fix}`
      + `${nu.length ? `<details><summary class="dim">可看、還不能用 ${nu.length} 項</summary><ul>${nu.map((t) => `<li>${esc(t)}</li>`).join('')}</ul></details>` : ''}</div>`;
  }
  function pvHtml() {
    if (PV.zone || !PV.L) return '';
    const add = PV.adding ? `<div class="seg r40pvf"><input data-r40pvaf="name" maxlength="60" placeholder="名稱(必填)" aria-label="名稱"><input data-r40pvaf="what" maxlength="120" placeholder="在開發什麼" aria-label="在開發什麼"><input data-r40pvaf="card" maxlength="40" placeholder="卡號(可空)" aria-label="卡號"><button type="button" class="s" data-r40pvaddgo>新增</button></div>` : '';
    return sec('r40pv', '預覽', `<p class="dim">還沒進正式版的版本,開在另一個位址、另一份資料。${PV.L.length} 個${PV.demo ? '(清單還是空的:下面是 AIB 給的示意列,不能起)' : ''}${PV.off ? ` · 已下架 ${PV.off} 個(資料留著)` : ''}</p>`
      + `<div class="r40pvs">${PV.L.map(pvRow).join('') || '<p class="dim">還沒有預覽</p>'}</div>${add}<div class="seg"><button type="button" class="s" data-r40pvadd>${PV.adding ? '收起' : '新增一個預覽'}</button></div>${msgHtml(PV.msg)}`);
  }
  const pvById = (id) => (PV.L || []).find((y) => y.id === id);
  // 開之前的說明窗(#over,r40 .sys):同意綁這一個預覽 + 這一版的 sha256
  function pvAsk() {
    const box = $o(), x = PV.cur; if (!box) return;
    if (!x) { if (box.querySelector('[data-r40pvdlg]')) box.innerHTML = ''; return; }
    const v = String(x.head || x.version || ''), sha = /^[0-9a-f]{12,}$/i.test(String(x.sha256 || '')) ? String(x.sha256).slice(0, 12) : '';
    box.innerHTML = `<div class="ov"><div class="sys" data-r40pvdlg role="dialog" aria-modal="true" aria-labelledby="r40pvt"><h2 id="r40pvt">開預覽「${esc(x.name || '預覽')}」</h2>`
      + `<p class="dim">${esc(v.slice(0, 12))}${sha ? ' · 指紋 ' + esc(sha) + '(你同意的就是它)' : ''}</p>${x.what ? `<div class="r40pvwh" role="region" tabindex="0" aria-label="在開發什麼">在開發:${esc(x.what)}${x.card ? ' · ' + esc(x.card) : ''}</div>` : ''}`
      + `<ul class="r40pvl">${PV_TEXT.map((t) => `<li>${esc(t)}</li>`).join('')}</ul>${PV.err ? `<p class="r40setm bad" role="alert">${esc(PV.err)}</p>` : ''}`
      + `<div class="acts"><button type="button" class="s" data-r40pvno>取消</button><button type="button" class="s g" data-r40pvyes>同意,開這一個預覽</button></div></div></div>`;
    const c = box.querySelector('[data-r40pvno]'); if (c) c.focus();
  }
  const openTab = (u) => { if (u && LOCAL.test(u)) window.open(u, '_blank', 'noopener'); };
  async function pvStart() {
    const x = PV.cur; if (!x || x.sample) return;
    const yes = document.querySelector('[data-r40pvyes]'); if (yes) yes.disabled = true;
    try {
      const r = await own('preview_start', { id: x.id, version: String(x.version || x.head || ''), sha256: String(x.sha256 || ''), consent: true, idempotency_key: idem() }, '開預覽「' + (x.name || '預覽') + '」');
      const u = r && typeof r.url === 'string' && LOCAL.test(r.url) ? r.url : '';
      PV.cur = null; PV.err = ''; pvAsk(); openTab(u); PV.msg = { bad: false, text: '「' + (x.name || '預覽') + '」開好了' + (u ? '(新分頁)' : '') };
    } catch (e) {
      if (codeOf(e) === 'preview_changed') { await pvLoad(); PV.cur = pvById(x.id) || x; PV.err = '這個預覽剛換了一版,說明照新版重看一次,再按同意'; pvAsk(); return; }
      PV.err = pvErr(e); pvAsk(); return;
    }
    await pvLoad(); repaint();
  }
  async function pvStop(x) {
    PV.stopping = { id: x.id, msg: '送出關閉指令…' }; repaint();
    try {
      await own('preview_stop', { id: x.id, idempotency_key: idem() }, '關預覽「' + (x.name || '預覽') + '」');
      let stopped = false;
      for (let k = 0; k < 20; k++) {
        PV.stopping = { id: x.id, msg: '等待預覽與各席停止,確認是否已完全關閉…' }; repaint();
        await pvLoad(); const c = pvById(x.id); if (!c || c.running === false) { stopped = true; break; }
        await new Promise((r) => setTimeout(r, 300));
      }
      PV.msg = stopped ? { bad: false, text: '「' + (x.name || '預覽') + '」已確認完全關掉,裡面的資料留著' } : { bad: true, text: '還沒確認完全停下來,請稍後再看一次' };
      if (stopped) PV.stopAsk = null;
    } catch (e) { PV.msg = { bad: true, text: '沒關掉:' + pvErr(e) }; }
    PV.stopping = null; repaint();
  }
  async function pvOp(kind, x, f) {
    if (x && x.sample) return false; // 示意列不能動
    try {
      if (kind === 'add') await own('preview_add', f, '新增預覽「' + f.name + '」');
      if (kind === 'retire') await own('preview_retire', { id: x.id }, '下架預覽「' + (x.name || '預覽') + '」');
      if (kind === 'fix') await own('preview_fix', Object.assign({ id: x.id, words: f.words }, x.head ? { head: x.head } : {}), '「' + (x.name || '預覽') + '」記定版');
      await pvLoad(); return true;
    } catch (e) { PV.msg = { bad: true, text: pvErr(e) }; return false; }
  }
  async function pvOpen(id) {
    const x = pvById(id); let u = (x && x.url) || '';
    try { const r = await ST.act({ type: 'preview_open', id, idempotency_key: idem() }); if (r && typeof r.url === 'string' && LOCAL.test(r.url)) u = r.url; } catch (e) { /* 舊 AIB 沒有 preview_open:進去再配對 */ }
    openTab(u);
  }
  async function pvClick(t) {
    const d = (k) => t.getAttribute(k);
    if (t.hasAttribute('data-r40pvopen')) return pvOpen(d('data-r40pvopen'));
    if (t.hasAttribute('data-r40pvadd')) { PV.adding = !PV.adding; return repaint(); }
    if (t.hasAttribute('data-r40pvaddgo')) {
      const v = (k) => ((document.querySelector(`#r40set [data-r40pvaf="${k}"]`) || {}).value || '').trim();
      if (!v('name')) { const i = document.querySelector('#r40set [data-r40pvaf="name"]'); if (i) i.focus(); return; }
      const f = { name: v('name') }; if (v('what')) f.what = v('what'); if (v('card')) f.card = v('card');
      if (await pvOp('add', null, f)) { PV.adding = false; PV.msg = { bad: false, text: '新增了「' + f.name + '」' }; } return repaint();
    }
    if (t.hasAttribute('data-r40pvoff')) { const x = pvById(d('data-r40pvoff')); if (!x) return; if (x.running) { PV.msg = { bad: true, text: '先關掉再下架' }; return repaint(); } if (await pvOp('retire', x)) PV.msg = { bad: false, text: '「' + (x.name || '預覽') + '」下架了,資料留著' }; return repaint(); }
    if (t.hasAttribute('data-r40pvfix')) { PV.fixing = PV.fixing === d('data-r40pvfix') ? null : d('data-r40pvfix'); return repaint(); }
    if (t.hasAttribute('data-r40pvfixgo')) { const x = pvById(d('data-r40pvfixgo')), w = ((document.querySelector('#r40set [data-r40pvfixw]') || {}).value || '').trim(); if (!x || !w) return; if (await pvOp('fix', x, { words: w })) { PV.fixing = null; PV.msg = { bad: false, text: '「' + (x.name || '預覽') + '」記了定版' }; } return repaint(); }
    if (t.hasAttribute('data-r40pvstopno')) { if (!PV.stopping) { PV.stopAsk = null; repaint(); } return; }
    if (t.hasAttribute('data-r40pvstopgo')) { const x = pvById(d('data-r40pvstopgo')); if (x && !PV.stopping) pvStop(x); return; }
    if (t.hasAttribute('data-r40pvno')) { PV.cur = null; PV.err = ''; return pvAsk(); }
    if (t.hasAttribute('data-r40pvyes')) return pvStart();
  }
  // 開關:勾 = 先開說明窗(同意了才開);取消勾 = 先講會停幾席(確定關掉才關)。勾選框照 aibd 的 running 畫,自己不先變
  document.addEventListener('change', (e) => {
    const sw = e.target.closest && e.target.closest('#r40set [data-r40pvsw]'); if (!sw) return;
    const x = pvById(sw.getAttribute('data-r40pvsw')); sw.checked = !!(x && x.running); if (!x || PV.stopping) return;
    if (!x.running) { PV.cur = x; PV.err = ''; pvAsk(); return; }
    PV.stopAsk = x.id; repaint();
  });

  /* ---------- 畫 / 讀 ---------- */
  const body = () => omHtml() + naHtml() + tlHtml() + drHtml() + atHtml() + aqHtml() + pvHtml();
  function html() {
    if (Date.now() - ST.at > 30000) load(); // 打開設定頁才讀;30 秒內不重讀
    return `<div id="r40set">${body()}</div>${window.r40report ? window.r40report.html() : ''}`; // 問題回報自己一塊(r40-report.js):這裡重畫不會動到正在看的全文
  }
  function repaint() { const el = document.getElementById('r40set'); if (!el) return; const h = body(); if (el.innerHTML !== h) el.innerHTML = h; }
  let loading = null;
  function load() {
    if (!ST.act || loading) return loading;
    ST.at = Date.now();
    loading = Promise.all([omLoad(), naLoad(), tlLoad(), pvLoad()]).finally(() => { loading = null; repaint(); });
    return loading;
  }
  document.addEventListener('click', (e) => {
    const pv = e.target.closest && e.target.closest('#r40set [data-r40pvopen],#r40set [data-r40pvadd],#r40set [data-r40pvaddgo],#r40set [data-r40pvoff],#r40set [data-r40pvfix],#r40set [data-r40pvfixgo],#r40set [data-r40pvstopno],#r40set [data-r40pvstopgo],[data-r40pvdlg] [data-r40pvno],[data-r40pvdlg] [data-r40pvyes]');
    if (pv) { pvClick(pv); return; }
    const t = e.target.closest && e.target.closest('#r40set [data-r40omask],#r40set [data-r40omno],#r40set [data-r40omset],#r40set [data-r40naon],#r40set [data-r40naset],#r40set [data-r40tlset],#r40set [data-r40drset],#r40set [data-r40atset],#r40set [data-r40aqask],[data-r40aqdlg] [data-r40aqno],[data-r40aqdlg] [data-r40aqgo]'); if (!t) return;
    if (t.hasAttribute('data-r40aqask')) { if (!Q.busy) { Q.ask = true; Q.err = ''; aqDlg(); } return; } // 結束 AIB 第一下:只開警告窗
    if (t.hasAttribute('data-r40aqno')) { Q.ask = false; aqDlg(); return; }
    if (t.hasAttribute('data-r40aqgo')) { aqGo(); return; }
    if (t.hasAttribute('data-r40atset')) { const i = document.querySelector('#r40set [data-r40atnum]'), v = i ? Number(i.value) : NaN; atSet(v); return; } // 附件上限:按鈕才送
    if (t.hasAttribute('data-r40drset')) { const i = document.querySelector('#r40set [data-r40drnum]'), v = i ? Number(i.value) : NaN; drSet(v); return; } // 草稿暫存秒數:按鈕才存(打字中不存)
    if (t.hasAttribute('data-r40tlset')) { tlSet(t.getAttribute('data-r40tlset')); return; } // AI 互傳上限:按一檔就送
    // 自動接續上限:開 = 用記得的次數(沒有就 5);關 = 0;次數改完按「改成這個次數」才送(打字中不送)
    if (t.hasAttribute('data-r40naon')) { naSet(t.checked ? (naOk(N.n) && N.n > 0 ? N.n : NA_DEF) : 0); return; }
    if (t.hasAttribute('data-r40naset')) { const i = document.querySelector('#r40set [data-r40nanum]'), v = i ? Number(i.value) : NaN; naSet(Number.isInteger(v) && v >= 1 ? v : -1); return; }
    if (t.hasAttribute('data-r40omask')) { O.ask = true; O.msg = null; repaint(); return; }
    if (t.hasAttribute('data-r40omno')) { O.ask = false; repaint(); return; }
    omSet(t.getAttribute('data-r40omset'));
  });
  window.r40set = { html, repaint, load, tlGot(r) { tlGot(r); repaint(); }, init(o) { ST.act = o.act; ST.ver = o.ver; ST.get = o.get || null; ST.at = 0; }, _t: { O, omHtml, omSet, omLoad, N, naHtml, naSet, naLoad, TL, tlHtml, tlSet, tlLoad, D, drHtml, drSet, drGet, AT, atHtml, atSet, Q, aqHtml, aqGo, aqEnd, aqHeard, PV, pvHtml, pvLoad, pvClick, pvStart, pvStop, pvAsk, ST } };
  if (typeof window.__r40setHook === 'function') window.__r40setHook();
})();
