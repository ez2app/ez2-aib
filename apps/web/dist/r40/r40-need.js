// 待決收齊(uiux 5A;Andy 12-22 20:18「可是我在每一席的對話本來就有 待決」):不另做一塊面板。這裡只有
//   一份清單的規則(去重、排序、件數都在這裡算,左欄、收起的分類、「工作台」旁邊的數字是同一個函式),和外框那幾個數字。
// 清單從哪來:對話框的 ws.js 收齊(卡槽、開會結論、簽核單;aibd 有 GET /api/v1/needs 就照它的),交給 take();對話框還沒開,這裡開頁自己讀一次。
// 讀不到不當成 0:寫「?」(已經知道有 n 件的寫 n+)。沒有就不畫數字。這裡不送任何回答,指紋單也不能從這裡同意。不定時讀。
(function () {
  'use strict';
  const KIND = {
    decide: '問你一題', ask: '兩邊意見不同', council: '開會結論', merge: '要不要合併', next: '下一步等你', raise: '想暫時放大權限', site: '想推程式到網站', persona: '想改人格卡',
    consent: '等你按指紋的單', owner: '等你按指紋', net: '想連一個網址', quota: '額度恢復了', broken: '出錯停下來', login: '登入過期',
  };
  const GROUP = { raise: 'f', site: 'f', persona: 'f', consent: 'f', owner: 'f', quota: 's', broken: 's', login: 's' }, GROUPS = { '': '全部', a: '要回答', f: '要指紋', s: '停住了' };
  const label = (k) => (Object.prototype.hasOwnProperty.call(KIND, k) ? KIND[k] : '要你決定'); // 之後的 aibd 多了種類:照樣列
  const group = (k) => GROUP[k] || 'a';
  const code = (s) => String(s == null ? '' : s).replace(/^seat[_:]/, '').slice(0, 5);
  const ms = (v) => { const t = typeof v === 'number' ? v * (v < 1e12 ? 1000 : 1) : v ? Date.parse(String(v)) : 0; return Number.isFinite(t) && t > 0 ? t : 0; };
  const WAIT = 600000; // 沒有期限的,等滿 10 分鐘才跳系統通知
  const norm = (x) => Object.assign({}, x, { id: String(x.id), kind: String(x.kind || ''), seats: [...new Set((Array.isArray(x.seats) ? x.seats : [x.seat]).map(code).filter(Boolean))], ids: x.ids || [String(x.id)], since: ms(x.since), deadline: ms(x.deadline), n: x.n == null ? 1 : Number(x.n) || 0 });
  // aibd 的清單 + 這一頁手上的卡:同一個編號是同一件(按鈕用手上那張)。兩邊編號取法不同的只有 SAME 這幾種,照內容對,不照位置對;對上的兩邊編號都留在 ids(晚點再說、系統通知要用)。
  //   手上有、清單沒有的:會自己好起來的三種照清單(拿掉),其餘留著,不藏東西;清單說讀不到的那一種,用手上的
  const AIBD = ['broken', 'login', 'council'], ONLY = ['merge', 'net', 'quota', 'owner']; // ONLY:只有 aibd 知道的,這一頁自己看不出來
  const uniq = (a) => [...new Set(a.filter(Boolean))], obj = (v) => (v && typeof v === 'object' ? v : {}), meet = (a, b) => a.seats.some((s) => b.seats.includes(s));
  const SAME = { broken: meet, next: meet, login: (d, c) => meet(d, c) || (!!d.acct && c.acct === d.acct), council: (d, c) => !!d.about.council && c.id === 'council:' + d.about.council, persona: (d, c) => !!d.ask && c.id === 'pp:' + d.ask };
  function row(s) {
    const b = obj(s.about), a = obj(s.answer), acct = s.kind === 'login' ? String(b.account || a.account_id || '') : '';
    return norm({ id: s.id, kind: s.kind, seats: [s.seat_id].concat(Array.isArray(s.seats) ? s.seats : []), since: s.since, deadline: s.deadline, title: s.title, why: s.why, about: b, ask: a.request_id, how: a.how, relog: a.act === 'provider_relogin', acct, pv: s.kind === 'login' ? String(a.provider || acct.split(':')[0]) : '', far: true });
  }
  function join(cards, srv, bad) {
    const left = cards.slice(), un = (srv.unread || []).concat(bad ? AIBD : []), take = (f) => { const i = left.findIndex(f); return i < 0 ? null : left.splice(i, 1)[0]; };
    const N = srv.needs.filter((s) => s && typeof s === 'object' && s.id != null).map((s) => ({ d: row(s), c: [take((c) => c.id === String(s.id))].filter(Boolean) }));
    for (const x of N) { const f = Object.prototype.hasOwnProperty.call(SAME, x.d.kind) && SAME[x.d.kind], all = ['login', 'broken'].includes(x.d.kind); while (f && (all || !x.c.length)) { const c = take((c) => c.kind === x.d.kind && f(x.d, c)); if (!c) break; x.c.push(c); } }
    return N.map(({ d, c: C }) => {
      if (!C.length) return d; if (d.kind === 'broken') C.sort((a, b) => b.since - a.since); const c = C[0];
      return Object.assign(c, { since: d.since || c.since, deadline: d.deadline || c.deadline, ids: uniq([c.id, d.id].concat(...C.map((x) => x.ids))) }, d.kind === 'login' ? { seats: uniq(d.seats.concat(...C.map((x) => x.seats))), acct: d.acct || c.acct, pv: d.pv || c.pv, why: d.why } : {});
    }).concat(left.filter((c) => (c.id === 'consent:more' ? un.includes('consent') : un.includes(c.kind) || !AIBD.includes(c.kind)))); // aibd 的清單每一張簽核單都列了 ⇒「還有 n 張」不再加一次
  }
  /** 哪幾種現在讀不到。bad = aibd 的清單這一次沒讀到(srv 是上一次的):只有它知道的都算讀不到,不當成沒有 */
  const unread = (srv, bad, own) => (bad ? uniq(((srv && srv.unread) || []).concat(ONLY, own || [])) : (srv ? srv.unread : own) || []);
  /** o = {cards, srv aibd 的回答或 null, bad 這一次沒讀到(srv 是上一次的), now, gone(id) 已經處理過的}。回排好的清單:一件一個 */
  function list(o) {
    const now = o.now, gone = o.gone || (() => false), ids = new Set(), login = new Map(), broken = new Map();
    let L = (o.cards || []).map(norm); if (o.srv && Array.isArray(o.srv.needs)) L = join(L, o.srv, o.bad);
    L = L.filter((x) => !x.ids.some((i) => gone(i)) && !(x.deadline && x.deadline <= now) && !ids.has(x.id) && ids.add(x.id));
    const stop = new Set(L.filter((x) => ['login', 'quota'].includes(x.kind)).flatMap((x) => x.seats)); // 同一席已經有這幾種 ⇒ 不再多一張「出錯」
    L = L.filter((x) => {
      if (x.kind === 'broken' && x.seats.length) { const s = x.seats[0], p = broken.get(s); if (stop.has(s)) return false; if (!p) { broken.set(s, x); return true; } const ids = [...new Set([...p.ids, ...x.ids])]; if (x.since > p.since) Object.assign(p, x); p.ids = ids; return false; }
      if (x.kind === 'login' && x.acct) { const p = login.get(x.acct); if (!p) { login.set(x.acct, x); return true; } p.seats = [...new Set([...p.seats, ...x.seats])]; p.ids = [...new Set([...p.ids, ...x.ids])]; p.since = Math.min(p.since || x.since, x.since || p.since); return false; } // 一個帳號一張,寫影響哪幾位
      return true;
    });
    // 有期限的先(快到的在上面),再來等最久的,不知道等多久的最後
    return L.map((x, i) => [x, i]).sort(([a, i], [b, j]) => (b.deadline > 0) - (a.deadline > 0) || a.deadline - b.deadline || (b.since > 0) - (a.since > 0) || a.since - b.since || i - j).map((x) => x[0]);
  }
  /** 件數只有這一個算法:seats 不給 = 全部;給了 = 跟那幾位有關的(一件只算一次) */
  const count = (L, seats) => { const W = seats && seats.map(code); return (L || []).reduce((n, x) => n + (!W || x.seats.some((s) => W.includes(s)) ? (x.n == null ? 1 : x.n) : 0), 0); };
  const text = (n, unread) => (n ? n + (unread ? '+' : '') : unread ? '?' : '');
  const due = (x, now) => x.deadline > 0 || (x.since > 0 && now - x.since >= WAIT);
  const left = (d, now) => { const s = Math.max(0, Math.ceil((d - now) / 1000)); return s < 3600 ? Math.floor(s / 60) + ':' + String(s % 60).padStart(2, '0') : ''; };

  // ---------- 外框的數字 ----------
  let D = null, first = null, want = null, G = null;
  const frame = () => { try { return typeof CW === 'object' && CW && CW.f ? CW.f.contentWindow : null; } catch (e) { return null; } }; // eslint-disable-line no-undef
  const some = () => typeof S === 'object' && S && Array.isArray(S.open) && S.open.some((o) => o && o.st === 'ok'); // eslint-disable-line no-undef
  const st = () => (frame() && D) || (some() ? first : null); // 沒有開著的對話 ⇒ 沒有地方按,不寫數字
  function value(k) { const d = st(); return !d ? '' : k === '*' ? text(count(d.list), (d.unread || []).length > 0) : text(count(d.list, k.split(',')), false); }
  const say = (v) => (v === '?' ? '待決的數字現在讀不到' : v ? '待決 ' + v + ' 件' : '');
  const at = (k, v) => `data-nd="${k}"${v ? '' : ' hidden'} aria-label="${say(v)}" title="${say(v)}"`;
  /** 數字:k = '*' 全部、席位碼、或收起來的那幾位(逗號隔開) */
  const mark = (k) => { const v = value(k); return `<i class="ndn" ${at(k, v)}>${v}</i>`; };
  /** 左欄那一位旁邊的:自己一顆鈕,按了到它的對話、打開待決 */
  const go = (c) => { const k = code(c).replace(/[^\w-]/g, ''), v = value(k); return `<button type="button" class="ndn" data-ndgo="${k}" ${at(k, v)}>${v}</button>`; };
  const many = (L) => (L || []).map((o) => code(o && o.code).replace(/[^\w-]/g, '')).filter(Boolean).join(',');
  function paint() {
    let w = false;
    for (const e of document.querySelectorAll('[data-nd]')) { const v = value(e.dataset.nd); if (e.__v === v) continue; e.__v = v; e.textContent = v; e.hidden = !v; e.setAttribute('aria-label', say(v)); e.title = say(v); if (e.dataset.nd === '*') w = true; }
    if (w && typeof topFit === 'function') topFit(); // eslint-disable-line no-undef
  }
  function take(d) { D = d; paint(); if (want && Date.now() - want.at < 20000) open(want.c); want = null; }
  /** 到那一位的對話(空的 = 留在現在這個對話),打開它的「待決」。對話框還沒準備好:記著,第一份清單到了才開 */
  function open(c) { const w = frame(); if (w && D && typeof w.__needOpen === 'function') w.__needOpen(c); else want = { c, at: Date.now() }; }
  const signs = () => (window.r40consent && window.r40consent.needs ? window.r40consent.needs() : { list: [], more: 0, bad: false });
  /** 簽核單那幾件(只有「看全文」,不能從這裡同意) */
  function consent() { const s = signs(), L = s.list.map((x) => ({ id: 'consent:' + x.id, kind: 'consent', seat: x.seat, title: x.name })); if (s.more) L.push({ id: 'consent:more', kind: 'consent', title: '', n: s.more }); return { list: L, unread: s.bad ? ['consent'] : [] }; }
  let sl = null, slBad = false, good = null, bad = false, nth = 0; // good:aibd 整份清單最近一次讀到的;bad:之後有一次沒讀到
  // 對話框還沒開:只算認得準的(題目、簽核單);aibd 有整份清單就照它的
  function early() {
    const c = consent(), own = good && !bad ? [] : ((sl && sl.slots) || []).filter((x) => x && (x.level || x.slot) === 1 && x.origin !== 'history' && /^seat_/.test(x.seat_id || '')).map((x) => ({ id: x.card_id, kind: x.kind === 'seat.asked' ? 'ask' : 'decide', seat: x.seat_id, since: x.since || x.at }));
    first = { list: list({ cards: own.concat(c.list), srv: good, bad, now: Date.now() }), unread: unread(good, bad, (slBad ? ['decide'] : []).concat(c.unread)) }; paint();
  }
  /** 這一次沒讀到,算不算「讀不到」:沒有這一條路(舊 aibd)⇒ 不算;讀到過、或 aibd 自己說壞了 ⇒ 算 */
  const lost = (e, had) => !(e && [404, 405, 501].includes(e.status)) && (!!had || !!(e && e.status === 500));
  async function read() {
    if (!G || (frame() && D) || document.hidden) return;
    const me = ++nth; let r = null, err = null; try { r = await G('/api/v1/needs'); } catch (e) { err = e; }
    if (me !== nth) return; // 後來又讀了一次:用新的那一次
    if (r && Array.isArray(r.needs)) { good = r; bad = slBad = false; return early(); }
    bad = lost(err, good); if (!bad) good = null;
    let s = null; try { s = await G('/api/v1/slots'); } catch (e) { /* 讀不到:下面記著 */ }
    if (me !== nth) return; if (s) sl = s; slBad = !s;
    early();
  }
  /** 簽核單變了:對話框開著就請它重算,沒開就這裡重算 */
  function poke() { const w = frame(); if (w && D && typeof w.__needPoke === 'function') w.__needPoke(); else if (G) early(); }
  /** aibd 說清單變了(rev = 新的那一份,跟手上的一樣就不理)。空的 = 串流剛接上:一定再讀一次 */
  function changed(rev) { const w = frame(); if (w && D && typeof w.__needChanged === 'function') w.__needChanged(rev); else if (G && !(rev && good && !bad && good.rev === rev)) read(); }
  if (typeof document !== 'undefined' && document.addEventListener) {
    document.addEventListener('click', (e) => {
      const t = e.target && e.target.closest ? e.target : null; if (!t) return;
      const b = t.closest('[data-ndgo]') || t.closest('.rb [data-nd]');
      if (b && !/[,*]/.test(b.dataset.nd)) { e.preventDefault(); e.stopImmediatePropagation(); open(b.dataset.ndgo || b.dataset.nd); return; }
      const tab = t.closest('.tab[data-tab="talk"]'); if (!tab || !value('*')) return;
      if ((typeof S === 'object' && S && S.tab !== 'talk') || t.closest('[data-nd]')) setTimeout(() => open(''), 0); // eslint-disable-line no-undef
    }, true);
    document.addEventListener('visibilitychange', () => { if (!document.hidden) read(); });
  }
  window.r40need = { KIND, GROUPS, label, group, code, ms, list, count, text, due, left, mark, go, many, value, paint, take, open, consent, poke, changed, unread, lost, init(o) { G = o.get; read(); } };
  if (typeof window.__r40needHook === 'function') window.__r40needHook();
})();
