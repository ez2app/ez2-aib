// r40 分類夾接 AIB(39ac5 12-15;DESIGN-分類夾正式版-9ad07-1215 r2,寫碼附記)
// 外框(shell.js,r40b 原樣)自己有一整套分類夾:SD.cat(夾)、SD.in(東西放哪一夾)、SD.ord(順序)、SD.pin(置頂)。
// 這支不改那一套的畫法和操作,只做兩件事:
//   讀:folders_get(tab = ai、proj)→ 換掉 SD 裡這兩頁的夾、放置、順序、置頂。開頁、分頁回到前景、視窗拿回焦點時各讀一次。
//   寫:外框每次存 SD(sdKeep,r40-split S22 接到這裡)後,拿「畫面上的樣子」和「上次讀到的 AIB」比,
//       一次只送一筆 folder_*(帶 if_rev、新的 idempotency_key),回來讀一次最新的再比下一筆,直到兩邊一樣。
// 409(另一個視窗剛改過 / 鑰匙卡住):讀最新、照 AIB 重畫、小字說「另一個視窗剛改過,已更新」;不自動重送。
// 被拒(太深、太多、名稱不行…):照 AIB 重畫(畫面退回去)、小字說原因。
// AIB 沒有 folder_put(舊版):不顯示分類夾,只有「全部」一個清單;不拿 localStorage 頂替。
// 夾名是用戶自己的字:只進 SD(外框畫時一律 esc),不寫 console、不進網址。
(function () {
  'use strict';
  const TABS = ['ai', 'proj'];
  const SAY = {
    'zh-TW': { rev: '另一個視窗剛改過,已更新', long: '名稱太長或有不能用的字', many: '分類太多了', deep: '分類最多四層', loop: '不能放進自己裡面', gone: '這個分類已經不在了,已更新', fail: '存不進去,請再試一次' },
    en: { rev: 'Another window just changed this. Updated.', long: 'The name is too long or has characters that cannot be used', many: 'Too many folders', deep: 'Folders go four levels deep at most', loop: 'A folder cannot go inside itself', gone: 'That folder is gone. Updated.', fail: 'Could not save. Please try again.' },
    ja: { rev: '別のウィンドウで変更されたため、更新しました', long: '名前が長すぎるか、使えない文字があります', many: 'フォルダが多すぎます', deep: 'フォルダは4階層までです', loop: '自分の中には入れられません', gone: 'このフォルダはもうありません。更新しました', fail: '保存できませんでした。もう一度お試しください' },
    ko: { rev: '다른 창에서 방금 바꿨습니다. 새로 고쳤습니다', long: '이름이 너무 길거나 쓸 수 없는 글자가 있습니다', many: '분류가 너무 많습니다', deep: '분류는 4단계까지입니다', loop: '자기 안에는 넣을 수 없습니다', gone: '이 분류는 이제 없습니다. 새로 고쳤습니다', fail: '저장하지 못했습니다. 다시 해 주세요' },
  };
  const WHY = { folder_rev_changed: 'rev', idempotency_conflict: 'rev', folder_name_bad: 'long', folder_too_many: 'many', folder_items_too_many: 'many', folder_too_deep: 'deep', folder_loop: 'loop', folder_not_found: 'gone', folder_not_deleted: 'gone' };
  const say = (k) => { const lg = (document.documentElement.lang || 'zh-TW'); const T = SAY[lg] || SAY[lg.split('-')[0]] || SAY['zh-TW']; return T[k] || T.fail; };

  // ---------- 純函式(ws-static 在 vm 裡實跑) ----------
  const fid = (k) => (typeof k === 'string' && k.startsWith('p:c:') ? k.slice(4) : null); // 'p:c:<id>' → id
  const ctabOf = (c) => c.tab || 'ai';
  /** AIB 的樹:同一層照 ord 排好 */
  function norm(t) {
    const F = (t && t.folders) || [], I = (t && t.items) || [];
    const by = (L, g) => L.slice().sort((a, b) => (a.ord - b.ord) || String(a[g]).localeCompare(String(b[g])));
    return { rev: (t && t.rev) || 0, folders: by(F, 'folder_id'), items: by(I, 'item_key') };
  }
  /**
   * 畫面上的樣子 → 跟 AIB 同形狀的「想要的樹」。
   * v = { cats: SD.cat, inn: SD.in, ord: SD.ord, pin: [...SD.pin], keyOf: (sd 的鍵) → item_key 或 null, keysOf: item_key → sd 的鍵們, items: [這一頁現在有的 item_key],
   *       froot: 最上層的夾排在哪張順序表('p:#c' = AI分類底下 / 'ptop'), iroot: 沒夾的東西排在哪張('p:#ai' / 'ptop'), seen / seenPin: 上次跟 AIB 對齊時每個鍵的樣子 }
   * AI 頁:AIB 的最上層 = 外框的「AI分類」(up 'p:');外框放在最外層(沒有 up)的夾也算最上層
   */
  function want(tab, v, mirror) {
    const cats = v.cats.filter((c) => ctabOf(c) === tab);
    const ids = new Set(cats.map((c) => c.id));
    const pin = new Set(v.pin);
    const parentOf = (c) => { const p = fid(c.up); return p && ids.has(p) ? p : null; };
    const pos = (q) => { const m = new Map(); (v.ord[q] || []).forEach((k, i) => m.set(k, i)); return m; };
    // 夾:同一層的順序 = 外框的順序表(根:root 表 + 家 'p:#c';子:'p:c:<id>#c'),沒排過的照 AIB 原本的順序
    const mOrd = new Map(mirror.folders.map((f, i) => [f.folder_id, i]));
    const kids = (p) => {
      const L = cats.filter((c) => parentOf(c) === p);
      const qs = p ? ['p:c:' + p + '#c'] : [v.froot].concat(v.froot === 'p:#c' ? ['top'] : []);
      const P = qs.map(pos);
      const at = (c) => { for (let j = 0; j < P.length; j++) if (P[j].has('p:c:' + c.id)) return j * 1e5 + P[j].get('p:c:' + c.id); return 1e9 + (mOrd.has(c.id) ? mOrd.get(c.id) : 1e5 + cats.indexOf(c)); };
      return L.sort((a, b) => at(a) - at(b));
    };
    const folders = [];
    const walk = (p) => { for (const c of kids(p)) { folders.push({ folder_id: c.id, parent_id: p, name: String(c.n || ''), pinned: pin.has('p:c:' + c.id) }); walk(c.id); } };
    walk(null);
    // 一夾一份的「東西」:同一個 item_key 有好幾個鍵(AI 頁的 h:uid、對話左欄每一席的 a:五碼)時,跟 AIB 不一樣的那一個說了算
    const mItem = new Map(mirror.items.map((i) => [i.item_key, i]));
    const items = [];
    for (const key of v.items) {
      const ks = v.keysOf(key), was = mItem.get(key);
      const wasF = was ? was.folder_id : null, wasP = !!(was && was.pinned);
      let f = wasF, p = wasP;
      for (const k of ks) { if (v.inn[k] === v.seen[k]) continue; const g = fid(v.inn[k]); const gg = g && ids.has(g) ? g : null; if (gg !== wasF) f = gg; }
      for (const k of ks) { const on = pin.has(k); if (on === v.seenPin.has(k)) continue; if (on !== wasP) p = on; }
      items.push({ item_key: key, folder_id: f, pinned: p, keys: ks, ex: false });
    }
    // 東西在一夾裡的順序:那一夾的順序表('p:c:<id>#ai';沒夾 = 家 'p:#ai' 或根表),沒排過的照 AIB
    const mIdx = new Map(mirror.items.map((i, n) => [i.item_key, n]));
    const order = (f) => {
      const L = items.filter((i) => i.folder_id === f);
      const P = pos(f ? 'p:c:' + f + '#ai' : v.iroot);
      const at = (i) => { let b = Infinity; for (const k of i.keys) if (P.has(k)) b = Math.min(b, P.get(k)); if (b !== Infinity) i.ex = true; return b !== Infinity ? b : 1e9 + (mIdx.has(i.item_key) ? mIdx.get(i.item_key) : 1e5 + items.indexOf(i)); };
      return L.sort((a, b) => at(a) - at(b));
    };
    const fs = [null].concat(folders.map((f) => f.folder_id));
    return { folders, items: fs.flatMap((f) => order(f).map(({ item_key, folder_id, pinned, ex }) => ({ item_key, folder_id, pinned, ex }))) };
  }
  /** 兩棵樹差在哪:回「下一筆要送的」或 null。gone = 這一頁刪過、還能復原的夾 id */
  function next(tab, mirror, w, gone) {
    const M = new Map(mirror.folders.map((f) => [f.folder_id, f]));
    const W = new Map(w.folders.map((f) => [f.folder_id, f]));
    const sib = (L, p) => L.filter((f) => f.parent_id === p).map((f) => f.folder_id);
    const prev = (L, id, ok) => { const i = L.indexOf(id); for (let j = i - 1; j >= 0; j--) if (ok(L[j])) return L[j]; return null; };
    // 1. 復原、新增(上一層要先在 AIB 上)
    for (const f of w.folders) {
      if (M.has(f.folder_id)) continue;
      if (f.parent_id && !M.has(f.parent_id)) continue;
      if (gone.has(f.folder_id)) return { type: 'folder_restore', tab, folder_id: f.folder_id };
      const after = prev(sib(w.folders, f.parent_id), f.folder_id, (x) => M.has(x));
      return { type: 'folder_add', tab, parent_id: f.parent_id, name: f.name, after, local: f.folder_id };
    }
    // 2. 刪除(最下層先,上一層刪的時候就沒有要搬的子夾)
    const dels = mirror.folders.filter((f) => !W.has(f.folder_id));
    const deep = (f) => { let n = 0; for (let x = f; x && n < 9; x = M.get(x.parent_id)) n++; return n; };
    if (dels.length) { const f = dels.sort((a, b) => deep(b) - deep(a))[0]; return { type: 'folder_del', tab, folder_id: f.folder_id }; }
    // 3. 夾:名字、置頂、搬到別層、同一層的順序
    for (const f of w.folders) {
      const m = M.get(f.folder_id);
      if (m.name !== f.name) return { type: 'folder_set', tab, folder_id: f.folder_id, name: f.name };
      if (!!m.pinned !== f.pinned) return { type: 'folder_set', tab, folder_id: f.folder_id, pinned: f.pinned };
      if ((m.parent_id || null) !== f.parent_id) return { type: 'folder_set', tab, folder_id: f.folder_id, parent_id: f.parent_id, after: prev(sib(w.folders, f.parent_id), f.folder_id, (x) => M.has(x) && (M.get(x).parent_id || null) === f.parent_id) };
    }
    for (const p of [null].concat(w.folders.map((f) => f.folder_id))) {
      const L = sib(w.folders, p), S = sib(mirror.folders.map((f) => ({ ...f, parent_id: f.parent_id || null })), p);
      for (let i = 0; i < L.length; i++) { const want1 = i ? S.indexOf(L[i - 1]) + 1 : 0; if (S.indexOf(L[i]) !== want1) return { type: 'folder_set', tab, folder_id: L[i], parent_id: p, after: i ? L[i - 1] : null }; }
    }
    // 4. 東西:放哪一夾、置頂、同一夾裡的順序
    const MI = new Map(mirror.items.map((i) => [i.item_key, i]));
    const inF = (L, f) => L.filter((i) => (i.folder_id || null) === f).map((i) => i.item_key);
    for (const i of w.items) {
      const m = MI.get(i.item_key), mf = m ? (m.folder_id || null) : null;
      if (mf !== i.folder_id) {
        const after = prev(inF(w.items, i.folder_id), i.item_key, (x) => MI.has(x) && (MI.get(x).folder_id || null) === i.folder_id);
        return { type: 'folder_put', tab, item_key: i.item_key, folder_id: i.folder_id, after };
      }
      if (!!(m && m.pinned) !== i.pinned && (m || i.pinned)) return { type: 'folder_put', tab, item_key: i.item_key, folder_id: i.folder_id, pinned: i.pinned };
    }
    for (const f of [null].concat(w.folders.map((x) => x.folder_id))) {
      const L = inF(w.items, f), S = inF(mirror.items, f).filter((k) => L.includes(k)), X = new Set(w.items.filter((i) => i.ex).map((i) => i.item_key));
      for (let i = 0; i < L.length; i++) {
        if (!S.includes(L[i])) { if (X.has(L[i])) return { type: 'folder_put', tab, item_key: L[i], folder_id: f, after: prev(L, L[i], (x) => S.includes(x)) }; continue; } const want1 = i ? S.indexOf(L[i - 1]) + 1 : 0; if (S.indexOf(L[i]) !== want1) return { type: 'folder_put', tab, item_key: L[i], folder_id: f, after: i ? L[i - 1] : null }; }
    }
    return null;
  }
  /** AIB 的樹 → 換掉 SD 裡這一頁的夾、放置、順序、置頂(其他頁、其他東西不動) */
  function apply(tab, t, SD, v) {
    const T = norm(t), have = new Set(T.items.map((i) => i.item_key));
    const old = new Set(SD.cat.filter((c) => ctabOf(c) === tab).map((c) => 'p:c:' + c.id));
    SD.cat = SD.cat.filter((c) => ctabOf(c) !== tab).concat(T.folders.map((f) => Object.assign({ id: f.folder_id, n: f.name }, tab === 'ai' ? {} : { tab }, f.parent_id ? { up: 'p:c:' + f.parent_id } : v.froot === 'p:#c' ? { up: 'p:' } : {})));
    const mine = (k) => old.has(k) || v.keyOf(k) != null;
    for (const k of Object.keys(SD.in)) if (mine(k) || old.has(SD.in[k])) delete SD.in[k];
    for (const k of [...SD.pin]) if (mine(k)) SD.pin.delete(k);
    const fromAib = (k) => old.has(k) || (v.keyOf(k) != null && have.has(v.keyOf(k)));
    for (const q of Object.keys(SD.ord)) { if (old.has(q.replace(/#(c|ai)$/, ''))) delete SD.ord[q]; else SD.ord[q] = SD.ord[q].filter((k) => !fromAib(k)); }
    const kidsOf = (p) => T.folders.filter((f) => (f.parent_id || null) === p).map((f) => 'p:c:' + f.folder_id);
    for (const f of T.folders) { if (f.pinned) SD.pin.add('p:c:' + f.folder_id); const K = kidsOf(f.folder_id); if (K.length) SD.ord['p:c:' + f.folder_id + '#c'] = K; }
    const R = kidsOf(null), rest = (SD.ord[v.froot] || []).filter((k) => !old.has(k));
    SD.ord[v.froot] = R.concat(rest.filter((k) => !R.includes(k)));
    const by = new Map();
    for (const i of T.items) {
      const ks = v.keysOf(i.item_key); if (!ks.length) continue;
      for (const k of ks) { if (i.folder_id) SD.in[k] = 'p:c:' + i.folder_id; if (i.pinned) SD.pin.add(k); }
      const q = i.folder_id ? 'p:c:' + i.folder_id + '#ai' : v.iroot;
      if (!by.has(q)) by.set(q, []); by.get(q).push(...ks);
    }
    for (const [q, L] of by) { const o = SD.ord[q] || []; SD.ord[q] = o.concat(L.filter((k) => !o.includes(k))); }
    return T;
  }

  // ---------- 接上外框 ----------
  const st = { put: false, seen: {}, seenPin: new Set(), on: false, ready: false, mirror: {}, gone: { ai: new Set(), proj: new Set() }, busy: false, again: false, t: 0, api: null };
  /** 這一頁的「東西」和鍵:ai = 人格卡 uid(AI 頁 h:uid、對話左欄每一席 a:五碼);proj = 專案 id(p:id) */
  function view(tab) {
    /* global S, SD */
    const D = st.api.D;
    if (tab === 'ai') {
      const seatUid = new Map(), left = (S.open || []).concat(window.r40stop && window.r40stop.gone ? window.r40stop.gone() : []); // 左欄畫著的:開著的 + 重新整理以前關的
      for (const a of D.people) for (const x of a.s || []) seatUid.set(x.id, a.u);
      for (const o of left) { const u = o.gone ? o.uid : o.re ? o.re.u : String(o.k || '').split('-')[0]; if (o.code && u && !seatUid.has(o.code)) seatUid.set(o.code, u); }
      const uids = D.people.map((a) => a.u);
      return {
        froot: 'p:#c', iroot: 'p:#ai', items: uids,
        keyOf: (k) => (k.startsWith('h:') ? k.slice(2) : k.startsWith('a:') ? (seatUid.get(k.slice(2)) || null) : null),
        keysOf: (u) => ['h:' + u].concat(left.filter((o) => seatUid.get(o.code) === u).map((o) => 'a:' + o.code)),
      };
    }
    const ids = (S.P || []).filter((p) => p.id && !p.isNew && p.id !== 'aiflow').map((p) => p.id);
    return { froot: 'ptop', iroot: 'ptop', items: ids, keyOf: (k) => (/^p:[^/]+$/.test(k) && !k.startsWith('p:c:') && k !== 'p:' ? k.slice(2) : null), keysOf: (id) => ['p:' + id] };
  }
  const cur = (tab) => ({ cats: SD.cat, inn: SD.in, ord: SD.ord, pin: [...SD.pin], seen: st.seen, seenPin: st.seenPin, ...view(tab) });
  /** 跟 AIB 對齊了:記下每個鍵現在的樣子,之後只有變了的鍵才算用戶動過 */
  const mark = () => { st.seen = Object.assign({}, SD.in); st.seenPin = new Set(SD.pin); };
  const busyUi = () => (typeof ED !== 'undefined' && ED) || (typeof DG2 !== 'undefined' && DG2 && DG2.g) || (typeof PD !== 'undefined' && PD); // eslint-disable-line no-undef
  const redraw = () => { try { if (typeof sdDraw === 'function' && typeof pgm === 'function' && !pgm()) sdDraw(); else draw(); } catch (e) { /* 畫不了就等下一次 */ } }; // eslint-disable-line no-undef
  const tell = (k, bad) => { try { notify(say(k), '', 'r40fold', bad); } catch (e) { /* 沒有通知列就算了 */ } }; // eslint-disable-line no-undef
  async function read(tab) { return norm(await st.api.act({ type: 'folders_get', tab })); }
  async function pull(force) {
    let changed = false;
    for (const tab of TABS) {
      const t = await read(tab);
      if (force || !st.mirror[tab] || st.mirror[tab].rev !== t.rev) { st.mirror[tab] = apply(tab, t, SD, view(tab)); changed = true; }
    }
    mark();
    return changed;
  }
  const key = () => 'r40f-' + Date.now().toString(36) + '-' + Math.random().toString(36).slice(2, 10);
  /** 兩邊不一樣就一次送一筆,直到一樣;撞到就讀最新、照 AIB 重畫 */
  async function sync() {
    if (!st.on || !st.ready) return;
    if (st.busy) { st.again = true; return; }
    if (busyUi()) { clearTimeout(st.t); st.t = setTimeout(sync, 400); return; }
    st.busy = true;
    const sent = new Set();
    try {
      for (let n = 0; n < 60; n++) {
        let op = null, tab = null;
        for (const t of TABS) { op = next(t, st.mirror[t], want(t, cur(t), st.mirror[t]), st.gone[t]); if (op) { tab = t; break; } }
        if (!op) {
          // 對齊了:照 AIB 重排一次(同一位 AI 的每一席跟著它的人格卡),記下現在的樣子。這一段沒有 await,用戶插不進來
          if (st.put) { st.put = false; sent.add('ai'); }
          for (const t of sent) st.mirror[t] = apply(t, st.mirror[t], SD, view(t));
          mark(); if (sent.size) redraw();
          break;
        }
        sent.add(tab);
        const { local } = op; delete op.local;
        const body = Object.assign({}, op, { if_rev: st.mirror[tab].rev, idempotency_key: key() });
        let r;
        try { r = await st.api.act(body); } catch (e) {
          const why = WHY[e.code] || 'fail';
          await pull(true); redraw(); tell(why, why !== 'rev');
          return;
        }
        if (body.type === 'folder_add' && r.folder_id && local && local !== r.folder_id) rename(local, r.folder_id);
        if (body.type === 'folder_del') st.gone[tab].add(body.folder_id);
        if (body.type === 'folder_restore') st.gone[tab].delete(body.folder_id);
        // afb95 M1:回應的 rev 是「只有我這一筆」的樣子;重讀對不上 = 中間有別的視窗寫了。
        // 這時再拿畫面去比,會把別人刪的夾用新 id 建回來、別人的搬動改名改回去 ⇒ 停下來照 AIB 重畫
        const t2 = await read(tab);
        if (typeof r.rev !== 'number' || t2.rev !== r.rev) { await pull(true); redraw(); tell('rev', false); return; }
        st.mirror[tab] = t2;
      }
    } catch (e) { tell('fail', true); } finally {
      st.busy = false;
      if (st.again) { st.again = false; setTimeout(sync, 0); }
    }
  }
  /** 新夾拿到 AIB 給的 id:SD 裡每一處 'p:c:<舊>' 換成新的 */
  function rename(a, b) {
    const A = 'p:c:' + a, B = 'p:c:' + b, sw = (k) => (k === A ? B : k.startsWith(A + '#') ? B + k.slice(A.length) : k);
    for (const c of SD.cat) { if (c.id === a) c.id = b; if (c.up === A) c.up = B; }
    for (const k of Object.keys(SD.in)) if (SD.in[k] === A) SD.in[k] = B;
    for (const q of Object.keys(SD.ord)) { const L = SD.ord[q].map(sw); delete SD.ord[q]; SD.ord[sw(q)] = L; }
    if (SD.pin.delete(A)) SD.pin.add(B);
    if (SD.o && SD.o.delete(A)) SD.o.add(B);
    if (typeof ED !== 'undefined' && ED === A) ED = B; // eslint-disable-line no-undef, no-global-assign
    if (typeof NEWC !== 'undefined' && NEWC && NEWC.k === A) NEWC.k = B; // eslint-disable-line no-undef
    if (typeof CF === 'function') { const c = CF(); for (const t of Object.keys(c)) if (c[t] === A) c[t] = B; } // eslint-disable-line no-undef
  }
  /** 沒有 folder_put 的 AIB:不顯示分類夾(只有「全部」),不寫 localStorage 頂替 */
  function off() {
    SD.cat = SD.cat.filter((c) => !TABS.includes(ctabOf(c)));
    for (const k of Object.keys(SD.in)) delete SD.in[k];
    document.documentElement.classList.add('r40-nofold');
  }
  async function init(api) {
    st.api = api;
    const acts = (api._ver && api._ver.capabilities && api._ver.capabilities.acts) || null;
    st.on = Array.isArray(acts) && acts.includes('folder_put');
    // 上一版存在瀏覽器裡的夾不算數:先拿掉,等 AIB 的
    SD.cat = SD.cat.filter((c) => !TABS.includes(ctabOf(c)));
    for (const k of Object.keys(SD.in)) delete SD.in[k];
    if (!st.on) { off(); redraw(); return; }
    try { await pull(true); st.ready = true; redraw(); } catch (e) { off(); redraw(); tell('fail', true); return; }
    const back = () => { if (document.visibilityState !== 'visible' || st.busy || busyUi()) return; pull(false).then((c) => { if (c) redraw(); }, () => {}); };
    document.addEventListener('visibilitychange', back);
    window.addEventListener('focus', back);
    // 對話框(ws.js)的事件串流聽到 nav_folders.changed 會告訴外框:只認同源、而且是這一頁自己的子框
    window.addEventListener('message', (e) => {
      if (e.origin !== location.origin) return;
      if (!e.data || e.data.r40fold !== 1) return;
      if (![...document.querySelectorAll('iframe')].some((f) => f.contentWindow === e.source)) return;
      // 串流剛接上會把舊事件一口氣送來:收在一起,讀一次就好
      clearTimeout(st.hear); st.hear = setTimeout(() => { if (st.busy || busyUi()) { st.again = true; return; } pull(false).then((c) => { if (c) redraw(); }, () => {}); }, 300);
    });
  }
  window.r40fold = {
    init,
    kick: () => { if (st.ready) { clearTimeout(st.t); st.t = setTimeout(sync, 150); } },
    /** 左欄多了 / 少了已關閉的(r40-stop.js):照 AIB 的樣子把它們放回自己的分類;還沒讀到 AIB 就等讀到 */
    place: () => { st.put = true; if (st.ready) { clearTimeout(st.t); st.t = setTimeout(sync, 0); } },
    get on() { return st.on; },
    _pure: { norm, want, next, apply, fid }, // ws-static 在 vm 裡實跑
    _sync: () => sync(), // ws-static:同一個視窗連送幾筆時,中間有別人寫要停
  };
})();
