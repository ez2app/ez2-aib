/* r40「AI 在做什麼」自訂格子(39ac5 12-16;9ad07 DESIGN-r40-ai-slots-9ad07-1216 sha256 d299af2ca86f3622…,Andy 01:4x / 01:5x 同意)
   不是產生檔:chat-room40.js 的 C32 規則(apps/web/tools/r40-chat.mjs)在分格、畫格、畫完之後各叫這支一次;沒有這支就照原本的八個狀態格。
   - 兩種格子:狀態格(深色、圓點、沒人不畫)與自訂格(虛線、半透明底、⠿ 把手、空的也畫格名)。「等你決定」永遠第一,不能移。
   - AI 的家:拉進自訂格 = 家。閒置待在家;做事的狀態撐滿 3 秒才搬到狀態格,3 秒內又換就從換的那一刻重算(「等你決定」也一樣);
     回到閒置立刻回家;出門時家裡留一個淡的影子,它在「等你決定」時影子那格亮「!」。「做事也留在家」的格:不搬,
     只是在「等你決定」撐滿 3 秒時,第一格也多放一份。
   - 圖示:b58db 的 r40-slotpal.js(16 個,靜止 + 會動兩份),一律 <img src="data:…">,src 用 DOM 設,不把 SVG 字串塞進 innerHTML。
     會動的那份只給 view().animating 裡的格(預設滑過才動;最多 3 格;分頁藏起來、系統減少動態時一份都不給)。
   - 存讀:aibd page_prefs ai_slots,照 r40-data.js pinLoad / pinSave(帶 expected_revision,409 重讀 revision 再送)。
     讀不到(舊 aibd)⇒ 不畫自訂格,「新增格子」說這一版還不支援。
   - 測試介面(aeb5c 12-16 對過):window.__r40AiSlots._t.create({prefs, reduced, hidden, setTimeout, clearTimeout}) → state / prefs / hover /
     setReduced / setHidden / view;不碰畫面,計時器用傳進來的。 */
(function () {
  'use strict';
  const ST = ['you', 'code', 'run', 'review', 'look', 'think', 'wait', 'idle'];
  const NAME = { you: '等你決定', code: '寫程式', run: '執行測試', review: '審核中', look: '查資料', think: '想與回覆', wait: '等別席', idle: '閒置中' };
  // 不是八種狀態、沒在跑的兩格(2C):排在最右邊,不能拖、不進 order、不存
  const GONE = { unk: '還不知道', off: '已關閉' }, GKEY = ['unk', 'off'];
  const MAX = 12, NMAX = 8, WAIT = 3000, ANIM_MAX = 3;
  const DMAX = 60; // DMAX:格子描述最多 60 字(r44,Andy 12-17 18:1x)
  const OUT = '-'; // home 的值 '-' = 手動拖出來、不准自動放(r44;aibd 要收這個值,18992)
  // 讀的時候放寬(aibd 只收 s + 6 碼、這一頁新建的也是;測試座用短名),狀態鍵不能當格 id
  const HEX = /^#[0-9a-f]{6}$/i, SID = /^[a-z0-9][a-z0-9_-]{0,31}$/, SEAT = /^[0-9a-z]{4,16}$/i, ICON = /^([a-z][a-z0-9_-]{0,31}|h:[0-9a-f]{64})$/;
  const ANIM = ['hover', 'busy', 'always']; // aibd page_prefs 收的三個(18992 12-16);舊稿 / aeb5c 情境寫的 'work' 讀進來當 'busy'
  const chars = (s) => Array.from(String(s == null ? '' : s));
  const pal = () => (typeof window !== 'undefined' && window.r40slotpal) || null;
  const iconOk = (x) => x === '' || ICON.test(x); // 預設圖示 id(不寫死 16 個,跟 aibd 同)或上傳的 'h:' + sha256

  // r44 自動放 AI(Andy 12-17 18:1x「依照格名與描述自動把 AI 放進來」;9ad07 定:不叫 AI、機械比對):
  //   格名 + 描述照標點 / 空白拆成詞(2 字以上),跟這一席的字(人格名、角色、分類、狀態列 item)比:格的詞出現在席的字裡,或席的詞出現在格的字裡,就算對到
  const words = (t) => String(t || '').toLowerCase().split(/[\s,.;:!?|/\\()[\]{}<>"'`~\u3001\u3002\uff0c\uff1b\uff1a\uff01\uff1f\uff08\uff09\u300c\u300d\u300e\u300f\u00b7\u30fb+=_*#-]+/).filter((w) => chars(w).length >= 2);
  function match(s, text) {
    const t = String(text || '').toLowerCase(), mine = (s.name + ' ' + (s.desc || '')).toLowerCase();
    if (!t) return false;
    const whole = String(s.name || '').trim().toLowerCase(); if (chars(whole).length >= 2 && t.includes(whole)) return true; // 格名整串(含標點、空白也一起)被席的字包含就算(9ad07 12-17)
    return words(mine).some((w) => t.includes(w)) || words(t).some((w) => mine.includes(w));
  }
  // 讀進來的 prefs 一律先洗過:壞的格丟掉,order 補齊('you' 第一、缺的狀態照預設順序接在後面、缺的自訂格再接),home 只留指到還在的格
  function norm(p) {
    if (!p || typeof p !== 'object') return null;
    const slots = [], seen = new Set();
    for (const s of Array.isArray(p.slots) ? p.slots : []) {
      if (!s || typeof s !== 'object' || !SID.test(String(s.id)) || ST.includes(s.id) || seen.has(s.id) || slots.length >= MAX) continue;
      const name = chars(s.name).slice(0, NMAX).join('').trim();
      if (!name) continue;
      seen.add(s.id);
      const color = Number.isInteger(s.color) && s.color >= 0 && s.color <= 9 ? s.color : typeof s.color === 'string' && HEX.test(s.color) ? s.color.toLowerCase() : 0;
      const desc = chars(typeof s.desc === 'string' ? s.desc.replace(/[\u0000-\u001f\u007f]/g, ' ') : '').slice(0, DMAX).join('').trim();
      slots.push({ id: s.id, name, icon: typeof s.icon === 'string' && iconOk(s.icon) ? s.icon : '', color, stay: s.stay === true, anim: s.anim === 'work' ? 'busy' : ANIM.includes(s.anim) ? s.anim : 'hover', desc, auto: s.auto === true });
    }
    const order = ['you'];
    for (const k of Array.isArray(p.order) ? p.order : []) if (k !== 'you' && (ST.includes(k) || seen.has(k)) && !order.includes(k)) order.push(k);
    for (const k of ST) if (!order.includes(k)) order.push(k);
    for (const s of slots) if (!order.includes(s.id)) order.push(s.id);
    const home = {};
    if (p.home && typeof p.home === 'object') for (const [c, id] of Object.entries(p.home)) if (SEAT.test(c) && (seen.has(id) || id === OUT)) home[c] = id;
    return { slots, order, home };
  }

  // 關掉的 / 讀不到的從哪裡畫:有家的留在家那一格、排在開著的後面;沒有家的收到最右邊自己一格。view = create().view() 的結果,run(席) = 'off' / 'unk' / 其他
  function gone(view, run) {
    const C = {}, tail = { unk: [], off: [] };
    for (const [k, c] of Object.entries(view.cells)) {
      const kind = c.seats.map((id) => [id, run(id)]);
      if (ST.includes(k)) { for (const [id, r] of kind) if (tail[r]) tail[r].push(id); C[k] = Object.assign({}, c, { seats: kind.filter(([, r]) => !tail[r]).map(([id]) => id) }); }
      else C[k] = Object.assign({}, c, { seats: kind.filter(([, r]) => r !== 'off').concat(kind.filter(([, r]) => r === 'off')).map(([id]) => id), off: kind.filter(([, r]) => r === 'off').map(([id]) => id) });
    }
    const order = view.order.filter((k) => !ST.includes(k) || C[k].seats.length > 0);
    for (const k of GKEY) if (tail[k].length) { C[k] = { seats: tail[k], shadows: [] }; order.push(k); }
    return Object.assign({}, view, { cells: C, order });
  }

  function create(o) {
    o = o || {};
    const T = o.setTimeout || setTimeout, C = o.clearTimeout || clearTimeout;
    const ping = typeof o.onChange === 'function' ? o.onChange : () => {};
    const info = typeof o.info === 'function' ? o.info : () => ''; // 這一席的字(頁面給;測試傳假的)
    let P = norm(o.prefs), reduced = !!o.reduced, hidden = !!o.hidden, hov = null;
    const S = new Map(); // 席短碼 → { raw: 現在的狀態, out: null = 在家 / 狀態鍵 = 人在哪個狀態格, tm }
    const slot = (id) => (P && P.slots.find((s) => s.id === id)) || null;
    // 手動的家(拖進去 / 選單)先算;拖出來的('-')不准自動放;其餘照順序第一個勾了「自動」又對到的格
    const autoOf = (seat) => { if (!P) return null; const t = info(seat); if (!t) return null; for (const k of P.order) { const s = slot(k); if (s && s.auto && match(s, t)) return k; } return null; };
    const homeOf = (seat) => { const h = P && P.home[seat]; if (h === OUT) return null; if (h && slot(h)) return h; return autoOf(seat); };
    const isAuto = (seat) => !!(P && !P.home[seat] && autoOf(seat));
    const stop = (s) => { if (s.tm) { C(s.tm); s.tm = 0; } };

    // 一位 AI 的狀態。沒有家:照給的狀態直接放(頁面自己先慢慢搬過)。有家:閒置 ⇒ 立刻回家;做事 ⇒ 撐滿 3 秒才出門 / 換格
    // 第一次看到這一席 = 從閒置換過來(載入時正在做事的,一樣等 3 秒才出門)
    function state(seat, key) {
      seat = String(seat); key = ST.includes(key) ? key : 'idle';
      let s = S.get(seat);
      if (!s) S.set(seat, (s = { raw: 'idle', out: null, tm: 0 }));
      else if (s.raw === key) return false;
      s.raw = key; stop(s);
      if (!homeOf(seat)) { s.out = key; return true; }
      if (key === 'idle') { s.out = null; return true; }
      if (s.out !== null) { s.out = key; return true; } // 已經出門:換狀態直接換格
      s.tm = T(() => { s.tm = 0; if (s.raw === key && homeOf(seat)) { s.out = key; ping(); } }, WAIT);
      return true;
    }
    // 換格子 / 換家 / 刪格(= 重讀 page_prefs)。沒家了的立刻照自己的狀態放;新有家、正在做事的留在原來的狀態格
    function prefs(p) {
      P = norm(p);
      for (const [seat, s] of S) {
        if (!homeOf(seat)) { stop(s); s.out = s.raw; } else if (s.raw === 'idle') { stop(s); s.out = null; }
      }
      ping();
    }
    const busy = (k) => { for (const [seat, s] of S) if (homeOf(seat) === k && s.raw !== 'idle') return true; return false; };
    function view() {
      const cells = {};
      for (const k of ST) cells[k] = { seats: [], shadows: [] };
      if (P) for (const s of P.slots) cells[s.id] = { seats: [], shadows: [] };
      for (const [seat, s] of S) {
        const h = homeOf(seat), stay = !!(h && slot(h).stay);
        if (h && (s.out === null || stay)) cells[h].seats.push(seat);
        else cells[s.out || s.raw].seats.push(seat);
        if (h && stay && s.out === 'you') cells.you.seats.push(seat);
        if (h && !stay && s.out !== null) cells[h].shadows.push({ seat, alert: s.out === 'you', st: s.out });
      }
      const order = (P ? P.order : ST).filter((k) => (ST.includes(k) ? cells[k].seats.length > 0 : !!cells[k]));
      const animating = [];
      if (P && !reduced && !hidden) {
        const can = order.filter((k) => { const s = slot(k); if (!s || !s.icon) return false; return s.anim === 'always' || (s.anim === 'busy' ? busy(k) : hov === k); });
        if (hov && can.includes(hov)) animating.push(hov);
        for (const k of can) if (animating.length < ANIM_MAX && !animating.includes(k)) animating.push(k);
      }
      for (const k of order) { const s = slot(k); if (s && s.icon) cells[k].icon = animating.includes(k) ? 'anim' : 'still'; }
      const auto = [...S.keys()].filter((seat) => isAuto(seat));
      return { order, cells, animating, auto, add: !P ? 'unsupported' : P.slots.length >= MAX ? 'full' : 'ok' };
    }
    return {
      state, prefs, view,
      hover(k) { hov = k || null; },
      setReduced(b) { reduced = !!b; },
      setHidden(b) { hidden = !!b; },
      // 頁面用:這一輪還在的席(關掉的席拿掉)、這席的家、現在的狀態、現在這份 prefs
      keep(ids) { const on = new Set(ids.map(String)); for (const [seat, s] of S) if (!on.has(seat)) { stop(s); S.delete(seat); } },
      homeOf, slot, isAuto, manual: (seat) => !!(P && P.home[seat]),
      // r44(Andy 12-17 19:4x「這兩個的狀態要聯動,也要把他們在那個格子同步」):一席一個運作狀態,跟 view() 放的格同一條規則
      stateOf(seat) { const s = S.get(String(seat)); if (!s) return 'idle'; const h = homeOf(String(seat)); if (!h) return s.out || s.raw; if (s.out !== null) return s.out; return slot(h).stay ? s.raw : 'idle'; },
      raw: (seat) => (S.get(String(seat)) || {}).raw || 'idle',
      get P() { return P; },
    };
  }

  const api = { _t: { create, gone, GONE, norm, words, match, ST, NAME, MAX, NMAX, WAIT, ANIM_MAX, DMAX, OUT } };
  if (typeof window !== 'undefined') window.__r40AiSlots = api;
  if (typeof module === 'object' && module && module.exports) module.exports = api._t; // aeb5c 測試座 node apps/web/test/testbed/slots.cjs
  if (typeof document === 'undefined' || !document.documentElement || document.documentElement.dataset.frame !== 'r40' || typeof fetch !== 'function') return;

  /* ---------------- 以下是頁面(chat.html 對話框裡) ---------------- */
  const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
  const say = (t) => (window.__r40Todo ? window.__r40Todo(t) : console.warn(t));
  const theme = () => (document.documentElement.dataset.theme === 'light' ? 'light' : 'dark');
  const mm = typeof matchMedia === 'function' ? matchMedia('(prefers-reduced-motion: reduce)') : null;
  // r44:自動放 AI 比對用的「這一席的字」= 顯示名 + 人格原名 + 角色 + 分類名 + 狀態列 item(外框 S.open / SD 與這一框的 __act;讀不到的略過)
  const ROLE = { author: '作者', reviewer: '審查', verifier: '驗收', deployer: '換上', observer: '旁聽' };
  function info(seat) {
    const se = (window.__SEATS || []).find((x) => x.id === seat), out = [se && se.n];
    try { const W = parent, o = W.S && Array.isArray(W.S.open) ? W.S.open.find((x) => x.code === seat) : null; if (o) { out.push(o.n0, ROLE[o.role] || ''); const SD = W.SD, k = SD && SD.in ? SD.in['a:' + seat] : '', c = k && Array.isArray(SD.cat) ? SD.cat.find((x) => 'p:c:' + x.id === k) : null; if (c) out.push(c.n || c.name || ''); } } catch (e) { /* 外框讀不到:只用這一框有的 */ }
    const a = window.__act && window.__act[seat]; if (a && a.l) out.push(a.l);
    return out.filter(Boolean).join(' ');
  }
  const inst = create({ prefs: null, reduced: !!(mm && mm.matches), hidden: document.hidden, info });
  let LOADED = false, REV = 0, Q = Promise.resolve(), refocus = null, lastV = null, BOX = null;

  // 存讀(照 pinLoad / pinSave):GET prefs/ai_slots;存 = act prefs_set + expected_revision;409 ⇒ 重讀 revision 再送這一頁的
  const tok = () => { try { return sessionStorage.getItem('aib.page_credential') || ''; } catch (e) { return ''; } };
  const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
  async function api2(method, path, body) {
    const H = tabH({ Authorization: 'Bearer ' + tok() });
    if (body) H['Content-Type'] = 'application/json';
    const r = await fetch(path, { method, headers: H, body: body ? JSON.stringify(body) : undefined, cache: 'no-store', credentials: 'omit' });
    const j = await r.json().catch(() => ({}));
    if (!r.ok) { const e = new Error(j.code || 'HTTP ' + r.status); e.code = j.code; e.status = r.status; e.j = j; throw e; }
    return j;
  }
  const slotGet = async () => { const j = await api2('GET', '/api/v1/prefs/ai_slots'); if (!j || j.name !== 'ai_slots' || !Number.isFinite(j.revision)) throw new Error('ai_slots'); return j; };
  const EMPTY = { slots: [], order: [], home: {} };
  async function load() {
    try { const j = await slotGet(); REV = j.revision; inst.prefs(j.value && typeof j.value === 'object' ? j.value : EMPTY); } catch (e) { inst.prefs(null); }
    LOADED = true;
  }
  let EXT = null; // aibd 收不收 desc / auto / home '-'(r44):null 不知道、true 收過、false 被拒過
  const bare = (v) => ({ slots: v.slots.map(({ desc, auto, ...x }) => x), order: v.order.slice(), home: Object.fromEntries(Object.entries(v.home).filter(([, h]) => h !== OUT)) });
  const out = (P) => { const v = { slots: P.slots.map((s) => ({ ...s })), order: P.order.slice(), home: { ...P.home } }; return EXT === false ? bare(v) : v; };
  function save(next) {
    const val = out(norm(next));
    inst.prefs(val);
    const ext = val.slots.some((x) => x.desc || x.auto) || Object.values(val.home).includes(OUT);
    let v = val; const put0 = () => api2('POST', '/api/v1/act', { type: 'prefs_set', name: 'ai_slots', expected_revision: REV, value: v }).then((r) => { REV = Number(r.revision) || REV + 1; if (ext && v === val) EXT = true; });
    const put = () => put0().catch((e) => { if (e.status === 400 && ext && EXT !== true) { EXT = false; v = bare(val); say('這一版 AIB 還不能存格子的描述與自動放;其他照存'); return put0(); } throw e; });
    Q = Q.then(put).catch(async (e) => { if (e.status !== 409) throw e; REV = (await slotGet()).revision; return put(); })
      .catch((e) => { say(e.status === 403 ? '只有本人的頁面能改格子' : '格子沒存進 AIB,等一下再試'); return load(); });
  }
  const P = () => inst.P;
  const newId = () => { const a = new Uint8Array(6); crypto.getRandomValues(a); return 's' + Array.from(a, (x) => '0123456789abcdefghijklmnopqrstuvwxyz'[x % 36]).join(''); };

  // 顏色:格子底 / 格名字 / 虛線框(b58db 算好的;自訂色用 check())
  function look(c) {
    const p = pal(), t = theme();
    if (!p) return { bg: 'transparent', text: 'inherit', line: 'currentColor' };
    if (typeof c === 'string') { const k = p.check(c); return k.hex ? k[t] : p.preset(0, t); }
    return p.preset(c, t);
  }
  // 上傳的圖示(18992 5c2985b96):GET /api/v1/slot-icons/<hex>(會動)與 <hex>-still(靜止),回 image/svg+xml;轉成 data: 網址放 <img>,不進 innerHTML
  const UP = new Map(); // hex → { a: 會動的 data 網址, s: 靜止的, busy, err: 讀不到時的 HTTP 狀態 / 原因 }
  const MOVES = /<animate|<set[\s>/]|@keyframes|animation(\s|\/\*[\s\S]*?\*\/)*:/i; // <set/>、animation/**/: 也算(aeb5c r2 Low) // 靜止版裡不准有這些(aeb5c M1:不該動的時候一律靜止,不拿會動那份頂)
  const upUrl = (hex, moving) => {
    let u = UP.get(hex);
    if (!u) {
      UP.set(hex, (u = { a: '', s: '', busy: true }));
      const one = (k) => fetch('/api/v1/slot-icons/' + hex + k, { headers: tabH({ Authorization: 'Bearer ' + tok() }), cache: 'no-store', credentials: 'omit' })
        .then((x) => (x.ok ? x.text().then((t) => ({ t })) : { e: 'HTTP ' + x.status }), () => ({ e: '連不上' }))
        .then((r) => (r.e ? r : /^\s*<svg[\s>]/.test(r.t) ? (k && MOVES.test(r.t) ? { e: '靜止版還會動' } : { d: 'data:image/svg+xml,' + encodeURIComponent(r.t) }) : { e: '不是 SVG' }));
      Promise.all([one(''), one('-still')]).then(([a, st]) => {
        u.a = a.d || ''; u.s = st.d || ''; u.busy = false; // 靜止版讀不到就不畫,絕不拿會動那份頂
        u.err = u.s ? '' : st.e || a.e || '讀不到'; if (u.err) console.warn('r40: 上傳的圖示讀不到', hex.slice(0, 12), u.err);
        reIcons(); if (DLG && DLG.__paint) DLG.__paint();
      });
    }
    return moving ? u.a || u.s : u.s;
  };
  const iconUrl = (s, moving) => {
    if (!s.icon) return '';
    if (s.icon.startsWith('h:')) return upUrl(s.icon.slice(2), moving);
    const p = pal(); return p ? p.url(p.svg(s.icon, look(s.color).text, moving)) : '';
  };
  // 上傳前頁面先洗一次(aibd 還會再洗;設計稿 §9「核心做,頁面也做一次」):只收 SVG、≤ 32 KB、要有 viewBox;
  // 拿掉 script、on* 屬性、foreignObject、iframe / object / embed、外部連結(href 只准 #…)、<style> 裡的 @import 與 url(外部)
  const UP_MAX = 32 * 1024;
  function svgWash(text) {
    if (typeof text !== 'string' || !text.trim()) return { err: '這不是 SVG' };
    if (new TextEncoder().encode(text).length > UP_MAX) return { err: '超過 32 KB' };
    if (/<!DOCTYPE|<!ENTITY|<\?(?!xml\s)|<!\[CDATA\[/i.test(text)) return { err: 'SVG 裡有不准的宣告(DOCTYPE、實體、處理指令或 CDATA)' };
    const css = []; text = text.replace(/<style\b[^>]*>([\s\S]*?)<\/style>/gi, (m, c) => `<aib-css n="${css.push(c) - 1}"/>`);
    const doc = new DOMParser().parseFromString(text, 'image/svg+xml'), root = doc.documentElement;
    if (!root || root.nodeName !== 'svg' || doc.getElementsByTagName('parsererror').length) return { err: '這不是能讀的 SVG' };
    if (!root.getAttribute('viewBox')) return { err: 'SVG 要有 viewBox' };
    const dropped = [];
    for (const n of [...root.querySelectorAll('script,foreignObject,iframe,object,embed')]) { dropped.push(n.nodeName); n.remove(); }
    for (const n of [root, ...root.querySelectorAll('*')]) for (const a of [...n.attributes]) {
      const v = a.value.trim(), nm = a.name.toLowerCase();
      if (nm.startsWith('on') || ((nm === 'href' || nm === 'xlink:href') && !v.startsWith('#')) || /url\(\s*['"]?(?!#)/i.test(v)) { dropped.push(n.nodeName + ' ' + a.name); n.removeAttribute(a.name); }
    }
    const out = new XMLSerializer().serializeToString(root).replace(/<aib-css n="(\d+)"\s*\/>/g, (m, i) => {
      const t = (css[+i] || '').replace(/\/\*[\s\S]*?\*\//g, ''), c = t.replace(/@import[^;]*;?/gi, '').replace(/url\(\s*['"]?(?!#)[^)]*\)/gi, 'none');
      if (c !== t) dropped.push('style 外部'); return '<style>' + c + '</style>';
    });
    return { svg: out, dropped };
  }
  const UP_WHY = { no_viewbox: 'SVG 要有 viewBox', not_svg: '這不是 SVG', doctype: 'SVG 裡不能有 DOCTYPE', entity: 'SVG 裡不能有實體宣告', processing_instruction: 'SVG 裡不能有處理指令', cdata: 'SVG 裡不能有 CDATA', not_well_formed: 'SVG 格式壞掉了', too_deep: 'SVG 層數太深', not_utf8: '要是 UTF-8 的文字檔' };
  async function upload(text) {
    const w = svgWash(text); if (w.err) return { err: w.err };
    try {
      const j = await api2('POST', '/api/v1/act', { type: 'slot_icon_put', svg: w.svg });
      if (!j || !/^h:[0-9a-f]{64}$/.test(j.icon)) return { err: 'AIB 沒有回圖示' };
      return { icon: j.icon, dropped: [...w.dropped, ...(Array.isArray(j.dropped) ? j.dropped : [])] };
    } catch (e) {
      if (e.status === 413) return { err: '超過 32 KB' };
      if (e.status === 403) return { err: '只有本人的頁面能上傳圖示' };
      if (e.code === 'svg_refused') return { err: 'AIB 不收這個 SVG:' + (UP_WHY[e.j && e.j.reason] || '清不乾淨') };
      if (e.status === 404 || e.code === 'unknown_type' || e.code === 'unknown_act') return { err: '這一版 AIB 還不支援上傳圖示' };
      return { err: '圖示沒傳上去,等一下再試' };
    }
  }

  // chat-room40 C32 叫的幾支
  function feed(id, key) { inst.state(id, key); }
  // 席狀態唯一來源(r44):格子放哪一格、外框左欄寫什麼字與點的顏色、自訂格影子寫什麼,都讀這一份;每次 view() 算一次,只改有變的席
  const SS = (typeof window !== 'undefined' && window.__seatState) || {};
  if (typeof window !== 'undefined') window.__seatState = SS;
  function publish(ids) {
    let ch = 0; const on = new Set(ids.map(String));
    for (const k of Object.keys(SS)) if (!on.has(k)) { delete SS[k]; ch++; }
    for (const id of on) { const z = runs(id), r = GONE[z] ? z : inst.stateOf(id), q = r === 'idle' && window.__seatFull ? fullWord(window.__seatFull(id)) : '', t = q || GONE[r] || NAME[r] || NAME.idle, o = SS[id]; if (!o || o.r !== r || o.t !== t) { SS[id] = q ? { r, t, q: 1 } : { r, t }; ch++; } }
    if (ch) try { parent.postMessage('aib-rooms', location.origin); } catch (e) { /* 沒有外框(單獨開對話框):不用通知 */ }
    return ch;
  }
  // 停在額度上的那一席不寫「閒置中」(q = 1:左欄的點用警告色)。時間是那一家說的才寫「恢復」,不是就寫 aibd 幾點再試;讀不到寫還不知道
  const fullWord = (f) => { if (!f) return ''; if (f.why) return { payment: '付款有問題', login: '登入失效', cap: '這把 Key 用到上限了', disabled: '帳號已停用' }[f.why] || '額度用完'; if (!f.at) return '額度用完 · 還不知道幾點恢復'; let t = ''; try { t = window.parent.r40src.when(f.at); } catch (e) { return '額度用完'; } return '額度用完 · ' + t + (f.sure ? ' 恢復' : ' 再試一次'); };
  const runs = (id) => (typeof window.__seatRun === 'function' ? window.__seatRun(id) : 'on'); // ws.js:外框 r40stop.run 的同一份
  function view(ids) { inst.keep(ids); lastV = gone(inst.view(), runs); publish(ids); return lastV; }
  const name = (r) => (NAME[r] || GONE[r] || (inst.slot(r) || {}).name || r);
  const st = (id, r) => (ST.includes(r) || GONE[r] ? r : GONE[runs(id)] ? runs(id) : inst.raw(id));
  const sig = (V) => JSON.stringify([LOADED, REV, theme(), V.order, V.auto || [], window.r40i18n ? document.documentElement.lang : '', Object.entries(V.cells).map(([k, c]) => [k, c.seats, c.shadows]), P() && P().slots]); // 不含 icon:滑過只換圖(icons),不重畫整排
  function cell(r, n, V) {
    const c = V.cells[r] || { seats: [], shadows: [] };
    if (GONE[r]) return `<div class="rmc k-${r}" data-r="${r}"><h4>${n}<b>${c.seats.length}</b></h4><div class="rmi" data-in="${r}"></div></div>`;
    if (ST.includes(r)) {
      const mv = r === 'you' ? '' : ` tabindex="0" draggable="true" aria-label="${esc(n)}(自動分的格子,左右鍵可移位)"`;
      return `<div class="rmc k-${r}" data-r="${r}"${mv}><h4>${n}<b>${c.seats.length}</b></h4><div class="rmi" data-in="${r}"></div></div>`;
    }
    const s = inst.slot(r), L = look(s.color), cnt = c.seats.length + c.shadows.length, bang = c.shadows.some((x) => x.alert);
    const T = (x) => (window.r40i18n && typeof window.r40i18n.t === 'function' ? window.r40i18n.t(x) : x), tip = [s.name, s.desc || '', T(`現在有 ${cnt} 位`)].filter(Boolean).join('\n'); // R22:數字句走 r40-i18n P 表;格名與描述是使用者的字不翻
    return `<div class="rmc rmcu" data-r="${r}" data-slot="${r}" data-st="--cc:${L.bg};--ct:${L.text};--cl:${L.line}" tabindex="0" draggable="true" role="group" title="${esc(tip)}" aria-label="${esc(s.name)}(你的格子,左右鍵可移位)">`
      + `<button type="button" class="rmh" data-slotedit="${r}" aria-label="編輯格子「${esc(s.name)}」" title="拖曳可移動 · 點一下編輯">⠿</button>`
      + `<h4>${s.icon ? `<img class="rmic" data-ic="${r}" alt="">` : ''}${esc(s.name)}${s.stay ? '<span class="rmst">做事也留在家</span>' : ''}${s.auto ? '<span class="rmst">自動放</span>' : ''}<b>${cnt}</b></h4>`
      + `${bang ? '<span class="rmbang" aria-hidden="true">!</span>' : ''}<div class="rmi" data-in="${r}"></div></div>`;
  }
  function addH() {
    if (!LOADED) return '';
    const V = lastV || inst.view();
    const t = V.add === 'unsupported' ? '這一版 AIB 還不支援自訂格子' : V.add === 'full' ? `最多 ${MAX} 個格子` : '新增一個你自己命名的格子';
    return `<button type="button" class="rmadd2" data-slotadd="${V.add}" title="${t}" aria-label="新增格子:${t}">+ 新增格子</button>`;
  }
  // 畫完頭像之後:影子、圖示、可拖的頭像;第一次順便掛事件
  function decorate(box, V) {
    BOX = box;
    if (!box.__slots) { box.__slots = 1; bind(box); }
    for (const [k, c] of Object.entries(V.cells)) {
      if (ST.includes(k) || GONE[k]) continue;
      const into = box.querySelector(`[data-in="${k}"]`); if (!into) continue;
      for (const sh of c.shadows) {
        const real = box.querySelector(`.rmb[data-rs="${sh.seat}"]`); if (!real) continue;
        const g = real.cloneNode(true);
        g.removeAttribute('data-rs'); g.removeAttribute('title'); g.removeAttribute('draggable');
        g.classList.add('rmsh'); g.dataset.shadow = sh.seat;
        // Andy 12-17 19:0x「出門中改成運作狀態,例如想與回覆就寫想與回覆」:寫它現在在的那個狀態格的名字(四語跟著狀態格),點的顏色也跟那一格
        const w = SS[sh.seat], lbl = (w && w.q ? w.t.split(' · ')[0] : w && w.t) || NAME[sh.st] || (sh.alert ? NAME.you : '出門中'); // 跟外框左欄、格子同一份(__seatState)
        g.setAttribute('aria-label', `${sh.seat} 的家(${sh.alert ? '它在等你決定' : '它出門做事中'}),點一下跳到它現在的位置`);
        g.title = g.getAttribute('aria-label');
        const sm = g.querySelector('small'); if (sm) { sm.textContent = lbl; sm.className = 'rmstx k-' + ((w && w.r) || (ST.includes(sh.st) ? sh.st : 'idle')); }
        for (const p of g.querySelectorAll('progress')) p.remove();
        into.append(g);
      }
    }
    for (const b of box.querySelectorAll('.rmb[data-rs]')) { b.draggable = true; const au = (V.auto || []).includes(b.dataset.rs), m = b.querySelector('.rmauto'); if (au && !m) { const x = document.createElement('span'); x.className = 'rmauto'; x.textContent = '自'; x.title = '依格名與描述自動放進來的(拖出去就不再自動放)'; x.setAttribute('aria-hidden', 'true'); b.append(x); } else if (!au && m) m.remove(); }
    icons(box, V);
    if (refocus) { const e = box.querySelector(refocus); refocus = null; if (e) e.focus({ preventScroll: true }); }
  }
  // 圖示:該動的格給會動那份,其他一律靜止那份(src 只在不同時才換)
  function icons(box, V) {
    for (const im of box.querySelectorAll('img[data-ic]')) {
      const s = inst.slot(im.dataset.ic); if (!s) continue;
      const m = V.cells[s.id] && V.cells[s.id].icon === 'anim' ? '1' : '0', u = iconUrl(s, m === '1'), key = m + s.icon + JSON.stringify(s.color) + theme() + u.length + (s.icon.startsWith('h:') ? (UP.get(s.icon.slice(2)) || {}).err || '' : '');
      if (im.dataset.k === key) continue;
      im.dataset.k = key; if (u) im.src = u; else im.removeAttribute('src'); // 上傳的還沒讀到:先不畫(不出現破圖)
      const bad = s.icon.startsWith('h:') && (UP.get(s.icon.slice(2)) || {}).err; // 讀不到:格上留一個「?」,滑過說原因(aeb5c L1)
      if (bad) { im.alt = '?'; im.title = '圖示讀不到(' + bad + ')'; im.dataset.bad = '1'; } else if (im.dataset.bad) { im.alt = ''; im.removeAttribute('title'); delete im.dataset.bad; }
    }
  }
  const reIcons = () => { if (BOX && LOADED) { lastV = gone(inst.view(), runs); icons(BOX, lastV); } };

  // 改格子:都從現在這份抄一份改,再 save()
  function mutate(f) { const p = P(); if (!p) { say('這一版 AIB 還不支援自訂格子'); return; } const n = out(p); f(n); save(n); }
  // 拖出 / 選單「不要家」:有勾自動的格就記 '-'(手動拿出來,自動不再放回);沒有就照舊刪掉家。id === undefined = 交回自動(刪掉手動)
  function setHome(seat, id) { mutate((n) => { if (id) n.home[seat] = id; else if (id === null && n.slots.some((x) => x.auto)) n.home[seat] = OUT; else delete n.home[seat]; }); }
  // 把 key 移到 target 的左邊 / 右邊('you' 不動,也不能排到它前面)
  function place(key, target, after) {
    mutate((n) => {
      const o = n.order.filter((k) => k !== key); let i = o.indexOf(target); if (i < 0) return;
      if (after) i++; if (i < 1) i = 1; o.splice(i, 0, key); n.order = o;
    });
  }
  // 鍵盤左右:跟畫出來的隔壁那格換
  function nudge(key, dir) {
    const V = lastV, i = V ? V.order.indexOf(key) : -1, j = i + dir;
    if (i < 1 || j < 1 || j >= V.order.length) return;
    refocus = `.rmc[data-r="${key}"]`;
    place(key, V.order[j], dir > 0);
  }

  // 「移到…」選單(右鍵、長按 0.5 秒、對焦時按 M 或選單鍵)
  let MENU = null;
  function closeMenu() { if (MENU) { MENU.remove(); MENU = null; } }
  function openMenu(btn) {
    closeMenu();
    const seat = btn.dataset.rs, p = P(), m = document.createElement('div');
    m.className = 'rmmenu'; m.setAttribute('role', 'menu'); m.setAttribute('aria-label', `${seat} 移到…`);
    const item = (t, f, dis) => { const b = document.createElement('button'); b.type = 'button'; b.setAttribute('role', 'menuitem'); b.textContent = t; if (dis) b.disabled = true; b.addEventListener('click', (e) => { e.stopPropagation(); closeMenu(); if (f) f(); btn.focus({ preventScroll: true }); }); m.append(b); return b; };
    const h = document.createElement('div'); h.className = 'rmmh'; h.textContent = `把 ${seat} 移到…`; m.append(h);
    if (!p) item('這一版 AIB 還不支援自訂格子', null, true);
    else {
      const cur = inst.homeOf(seat);
      for (const s of p.slots) item(`「${s.name}」${s.id === cur ? '(現在的家)' : ''}`, () => setHome(seat, s.id), s.id === cur);
      if (cur) item('不要家(照狀態自動排)', () => setHome(seat, null));
      if (inst.manual(seat) && p.slots.some((x) => x.auto)) item('交回自動放(依格名與描述)', () => setHome(seat, undefined));
      if (!p.slots.length) item('先新增一個格子…', () => openDlg(null));
    }
    item('取消', null);
    document.body.append(m); MENU = m;
    const r = btn.getBoundingClientRect(), w = m.offsetWidth, hh = m.offsetHeight;
    m.style.left = Math.max(8, Math.min(innerWidth - w - 8, r.left)) + 'px';
    m.style.top = (r.bottom + hh + 8 < innerHeight ? r.bottom + 6 : Math.max(8, r.top - hh - 6)) + 'px';
    m.addEventListener('keydown', (e) => {
      const L = [...m.querySelectorAll('button:not(:disabled)')], i = L.indexOf(document.activeElement);
      if (e.key === 'Escape') { e.preventDefault(); closeMenu(); btn.focus({ preventScroll: true }); }
      else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); const n = L[(i + (e.key === 'ArrowDown' ? 1 : -1) + L.length) % L.length]; if (n) n.focus(); }
    });
    const f = m.querySelector('button:not(:disabled)'); if (f) f.focus();
  }
  document.addEventListener('pointerdown', (e) => { if (MENU && !MENU.contains(e.target)) closeMenu(); }, true);

  function bind(box) {
    let press = 0, ate = false, drag = null, p0 = null;
    box.addEventListener('click', (e) => { if (ate) { ate = false; e.stopImmediatePropagation(); e.preventDefault(); } }, true);
    box.addEventListener('click', (e) => {
      const t = e.target;
      const a = t.closest('[data-slotadd]'); if (a) { if (a.dataset.slotadd === 'ok') openDlg(null); else say(a.title); return; }
      const ed = t.closest('[data-slotedit]'); if (ed) { openDlg(ed.dataset.slotedit); return; }
      const g = t.closest('[data-shadow]');
      if (g) { const r = box.querySelector(`.rmb[data-rs="${g.dataset.shadow}"]`); if (r) { r.scrollIntoView({ block: 'nearest', inline: 'nearest' }); r.focus({ preventScroll: true }); r.classList.remove('rmflash'); void r.offsetWidth; r.classList.add('rmflash'); } }
    });
    box.addEventListener('contextmenu', (e) => { const b = e.target.closest('.rmb[data-rs]'); if (b) { e.preventDefault(); openMenu(b); } });
    box.addEventListener('pointerdown', (e) => {
      const b = e.target.closest('.rmb[data-rs]'); clearTimeout(press);
      if (b && e.pointerType === 'touch') { p0 = [e.clientX, e.clientY]; press = setTimeout(() => { ate = true; openMenu(b); }, 500); }
    });
    // 長按:手指離開、被取消、或從按下的地方移動超過 8px(在捲動)⇒ 不算(9ad07 12-16)
    for (const ev of ['pointerup', 'pointercancel', 'pointermove']) box.addEventListener(ev, (e) => { if (ev !== 'pointermove' || !p0 || Math.hypot(e.clientX - p0[0], e.clientY - p0[1]) > 8) clearTimeout(press); });
    box.addEventListener('keydown', (e) => {
      const b = e.target.closest && e.target.closest('.rmb[data-rs]');
      if (b && (e.key === 'm' || e.key === 'M' || e.key === 'ContextMenu' || (e.key === 'F10' && e.shiftKey))) { e.preventDefault(); openMenu(b); return; }
      const c = e.target.classList && e.target.classList.contains('rmc') ? e.target : null;
      if (c && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) { e.preventDefault(); nudge(c.dataset.r, e.key === 'ArrowRight' ? 1 : -1); }
      else if (c && c.dataset.slot && e.key === 'Enter') { e.preventDefault(); openDlg(c.dataset.slot); }
    });
    // 滑過 / 對焦自訂格 ⇒ 那格的圖示動(最多 3 格)
    const hv = (e) => { const c = e.target.closest && e.target.closest('.rmcu'); const k = c ? c.dataset.slot : null; if (k !== hvK) { hvK = k; inst.hover(k); reIcons(); } };
    let hvK = null;
    box.addEventListener('pointerover', hv); box.addEventListener('focusin', hv);
    box.addEventListener('pointerleave', () => { if (hvK) { hvK = null; inst.hover(null); reIcons(); } });
    box.addEventListener('focusout', (e) => { if (!box.contains(e.relatedTarget) && hvK) { hvK = null; inst.hover(null); reIcons(); } });
    // 拖曳:頭像拖進自訂格 = 那格是家;拖到別處 = 沒有家。格子拖到別格左 / 右半邊 = 排在它前 / 後
    const clear = () => { for (const x of box.querySelectorAll('.drop-l,.drop-r,.drop-in')) x.classList.remove('drop-l', 'drop-r', 'drop-in'); };
    box.addEventListener('dragstart', (e) => {
      const b = e.target.closest && e.target.closest('.rmb[data-rs]'), c = !b && e.target.closest && e.target.closest('.rmc[draggable="true"]');
      if (b) drag = { seat: b.dataset.rs }; else if (c) drag = { cell: c.dataset.r }; else return;
      e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', b ? b.dataset.rs : c.dataset.r);
    });
    box.addEventListener('dragover', (e) => {
      if (!drag) return; e.preventDefault(); clear();
      const c = e.target.closest('.rmc'); if (!c) return;
      if (drag.seat) { if (c.dataset.slot) c.classList.add('drop-in'); return; }
      if (c.dataset.r === 'you' || c.dataset.r === drag.cell) return;
      const r = c.getBoundingClientRect(); c.classList.add(e.clientX > r.left + r.width / 2 ? 'drop-r' : 'drop-l');
    });
    box.addEventListener('dragleave', (e) => { if (!box.contains(e.relatedTarget)) clear(); });
    box.addEventListener('drop', (e) => {
      if (!drag) return; e.preventDefault(); clear();
      const d = drag, c = e.target.closest('.rmc'); drag = null;
      if (d.seat) { const to = c && c.dataset.slot ? c.dataset.slot : null; if (to !== inst.homeOf(d.seat) || (to && inst.isAuto(d.seat))) setHome(d.seat, to); return; } // 拖進自動放的同一格 = 改成手動
      if (!c || c.dataset.r === d.cell) return;
      const r = c.getBoundingClientRect(); refocus = `.rmc[data-r="${d.cell}"]`; place(d.cell, c.dataset.r, e.clientX > r.left + r.width / 2);
    });
    box.addEventListener('dragend', () => { drag = null; clear(); });
  }

  // 新增 / 編輯窗(原生 <dialog>;字一律 textContent / esc,圖示一律 <img>)
  const TPL = [['總經理', 'chief', 0], ['指揮軍師', 'compass', 4], ['開發', 'code', 7], ['審查', 'review', 2], ['跑腿', 'runner', 6]];
  function template() {
    mutate((n) => {
      for (const [nm, ic, c] of TPL) {
        if (n.slots.length >= MAX) break;
        if (n.slots.some((s) => s.name === nm)) continue;
        const id = newId(); n.slots.push({ id, name: nm, icon: ic, color: c, stay: false, anim: 'hover' }); n.order.push(id);
      }
    });
  }
  let DLG = null;
  function openDlg(id) {
    const p = P();
    if (!p) { say('這一版 AIB 還不支援自訂格子'); return; }
    const old = id ? p.slots.find((s) => s.id === id) : null;
    if (id && !old) return;
    if (!old && p.slots.length >= MAX) { say(`最多 ${MAX} 個格子`); return; }
    const f = old ? { ...old } : { id: newId(), name: '', icon: '', color: 0, stay: false, anim: 'hover', desc: '', auto: false };
    if (DLG) DLG.remove();
    const d = (DLG = document.createElement('dialog'));
    d.className = 'rmdlg'; d.setAttribute('aria-label', old ? '編輯格子' : '新增格子');
    const P10 = pal() ? pal().PAL : [];
    const left = MAX - p.slots.length;
    d.innerHTML = `<form method="dialog">
<h3>${old ? '編輯格子' : '新增格子'}</h3>
${old ? '' : `<div class="rdt"><button type="button" data-tpl ${left < 1 ? 'disabled' : ''}>一鍵套用範本</button><span>總經理、指揮軍師、開發、審查、跑腿 五格(同名的不重建;之後可改名、刪掉)</span></div>`}
<label class="rdf"><span>格名(最多 ${NMAX} 個字)</span><span class="rdin"><input name="nm" autocomplete="off" required><output data-cnt></output></span></label>
<label class="rdf"><span>描述(最多 ${DMAX} 個字,滑過格子會看到;關鍵詞用「、」或空格分開)</span><span class="rdin"><input name="ds" autocomplete="off" data-no-t><output data-dcnt></output></span></label>
<label class="rdck"><input type="checkbox" name="auto"><span>依照格名與描述自動放 AI(比對人格名、角色、分類、狀態列;拖出去的不再自動放)</span></label><p class="rdwarn" data-extw role="status"></p>
<fieldset class="rdf"><legend>圖示(可不選)</legend><div class="rdic" data-ics></div><button type="button" class="rdup" data-up title="SVG 檔,最多 32 KB,要有 viewBox;可以會動">上傳 SVG…</button><input type="file" accept=".svg,image/svg+xml" data-file hidden><p class="rdwarn" data-upmsg role="status"></p></fieldset>
<fieldset class="rdf"><legend>底色(10 種,亮色主題另有一份)</legend><div class="rdpal" data-pal></div>
<label class="rdcus"><span>自訂</span><input type="color" name="cus"></label><p class="rdwarn" data-warn role="status"></p></fieldset>
<label class="rdck"><input type="checkbox" name="stay"><span>做事時也留在家(只在頭像亮狀態,不搬走)</span></label>
<fieldset class="rdf"><legend>圖示動畫</legend><label class="rdck"><input type="radio" name="anim" value="hover"><span>滑過才動</span></label><label class="rdck"><input type="radio" name="anim" value="busy"><span>有 AI 在做事時才動</span></label><label class="rdck"><input type="radio" name="anim" value="always"><span>一直動</span></label><p class="rdwarn" data-aw role="status"></p></fieldset>
<p class="rdmsg" data-msg role="alert"></p>
<div class="rdbt">${old ? '<button type="button" class="rddel" data-del>刪掉這格</button>' : ''}<button type="button" data-no>取消</button><button type="submit" class="rdok">${old ? '儲存' : '建立'}</button></div>
</form>`;
    const q = (s) => d.querySelector(s), nm = q('[name=nm]');
    nm.value = f.name;
    const cnt = () => { const a = chars(nm.value); if (a.length > NMAX) nm.value = a.slice(0, NMAX).join(''); q('[data-cnt]').textContent = `${chars(nm.value).length} / ${NMAX}`; };
    nm.addEventListener('input', cnt); cnt();
    const ds = q('[name=ds]'), au = q('[name=auto]'); ds.value = f.desc || ''; au.checked = !!f.auto;
    const dcnt = () => { const a = chars(ds.value); if (a.length > DMAX) ds.value = a.slice(0, DMAX).join(''); q('[data-dcnt]').textContent = `${chars(ds.value).length} / ${DMAX}`; };
    ds.addEventListener('input', dcnt); dcnt();
    if (EXT === false) { ds.disabled = true; au.disabled = true; q('[data-extw]').textContent = '這一版 AIB 還不能存描述與自動放'; }
    // 圖示:「不放」+ 16 個
    const ics = q('[data-ics]');
    const icBtn = (ic, label) => {
      const b = document.createElement('button'); b.type = 'button'; b.dataset.ic = ic; b.setAttribute('aria-label', label); b.title = label;
      if (ic) { const im = document.createElement('img'); im.alt = ''; b.append(im); } else b.textContent = '—';
      b.addEventListener('click', () => { f.icon = ic; paint(); }); ics.append(b);
    };
    icBtn('', '不放圖示');
    for (const I of pal() ? pal().ICONS : []) icBtn(I.id, I.name);
    if (f.icon.startsWith('h:')) icBtn(f.icon, '上傳的圖示');
    // 上傳:選檔或在這個窗裡貼上 SVG 文字
    const upMsg = q('[data-upmsg]'), file = q('[data-file]');
    const take = async (text) => {
      upMsg.textContent = '上傳中…';
      const u = await upload(text);
      if (u.err) { upMsg.textContent = u.err; return; }
      if (!ics.querySelector('[data-ic="' + u.icon + '"]')) icBtn(u.icon, '上傳的圖示');
      f.icon = u.icon; upMsg.textContent = u.dropped.length ? '已上傳;清掉了:' + [...new Set(u.dropped)].join('、') : '已上傳'; paint();
    };
    q('[data-up]').addEventListener('click', () => file.click());
    file.addEventListener('change', () => { const x = file.files && file.files[0]; file.value = ''; if (!x) return; if (x.size > UP_MAX) { upMsg.textContent = '超過 32 KB'; return; } x.text().then(take); });
    d.addEventListener('paste', (e) => { const t = e.clipboardData && e.clipboardData.getData('text/plain'); if (t && /<svg[\s>]/i.test(t) && e.target !== nm) { e.preventDefault(); take(t); } });
    // 底色
    const pl = q('[data-pal]');
    P10.forEach((c, i) => { const b = document.createElement('button'); b.type = 'button'; b.dataset.c = String(i); b.textContent = c.name; b.setAttribute('aria-label', '底色:' + c.name); b.addEventListener('click', () => { f.color = i; paint(); }); pl.append(b); });
    const cus = q('[name=cus]');
    cus.addEventListener('input', () => { f.color = cus.value.toLowerCase(); paint(); });
    q('[name=stay]').checked = f.stay;
    q('[name=stay]').addEventListener('change', (e) => { f.stay = e.target.checked; });
    for (const r of d.querySelectorAll('[name=anim]')) { r.checked = r.value === f.anim; r.addEventListener('change', () => { f.anim = r.value; paint(); }); }
    function paint() {
      const L = look(f.color);
      for (const b of pl.children) { const i = +b.dataset.c, k = pal().preset(i, theme()); b.dataset.st = `--cc:${k.bg};--ct:${k.text};--cl:${k.line}`; b.setAttribute('aria-pressed', String(f.color === i)); }
      for (const b of ics.children) {
        b.setAttribute('aria-pressed', String(f.icon === b.dataset.ic));
        const im = b.querySelector('img'); if (im) { const u = iconUrl({ icon: b.dataset.ic, color: f.color }, false); if (u && im.src !== u) im.src = u; }
      }
      if (typeof f.color === 'string') cus.value = f.color;
      const k = typeof f.color === 'string' && pal() ? pal().check(f.color) : null;
      q('[data-warn]').textContent = k && !k.ok ? k.warn : '';
      q('[data-aw]').textContent = f.anim === 'always' ? '一直動會多吃一點電。' : '';
    }
    paint(); d.__paint = paint;
    const tpl = q('[data-tpl]'); if (tpl) tpl.addEventListener('click', () => { template(); d.close(); });
    q('[data-no]').addEventListener('click', () => d.close());
    const del = q('[data-del]');
    if (del) del.addEventListener('click', () => {
      if (del.dataset.sure !== '1') { del.dataset.sure = '1'; del.textContent = '確定刪掉?裡面的 AI 都會沒有家'; return; }
      mutate((n) => { n.slots = n.slots.filter((s) => s.id !== f.id); n.order = n.order.filter((k) => k !== f.id); for (const [c, h] of Object.entries(n.home)) if (h === f.id) delete n.home[c]; });
      d.close();
    });
    d.querySelector('form').addEventListener('submit', (e) => {
      const n = chars(nm.value).join('').trim();
      if (!n) { e.preventDefault(); q('[data-msg]').textContent = '請給這格一個名字'; nm.focus(); return; }
      f.name = n; f.desc = chars(ds.value).join('').trim(); f.auto = au.checked;
      mutate((x) => { const i = x.slots.findIndex((s) => s.id === f.id); if (i >= 0) x.slots[i] = { ...f }; else { x.slots.push({ ...f }); x.order.push(f.id); } });
    });
    d.addEventListener('close', () => { d.remove(); if (DLG === d) DLG = null; });
    document.body.append(d);
    d.showModal();
    nm.focus();
  }

  if (mm && mm.addEventListener) mm.addEventListener('change', () => { inst.setReduced(mm.matches); reIcons(); });
  document.addEventListener('visibilitychange', () => { inst.setHidden(document.hidden); reIcons(); });
  Object.assign(api, { feed, view, homed: (id) => !!inst.homeOf(id), name, st, sig, cell, addH, decorate, load, _page: { inst, publish, SS, openDlg, openMenu, template, setHome, place, nudge, upload, svgWash, upUrl } });
  load();
})();
