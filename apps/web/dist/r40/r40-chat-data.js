/* r40 對話層的真資料 R40-0(b58db 12-15;MAP-r40b-real §1 K7、K8)。chat.html 裡放在 chat-boot.js 之後、ws.js 之前。
   chat-boot.js(39ac5)放好空的全域變數和 /now;這支把共同對話接上真 aibd:
   - window.__posts ← GET /api/v1/threads/{共同對話}(每 2 秒;頁面看不到時 15 秒)。同一個陣列,只換內容(chat-group40 一開始就抓住它)
   - window.__say() → thread_send(@ 誰就 to 誰;沒 @ 就只寫進對話、不點名;@ 全部 = "all")
   - window.__act   保持同一個物件(chat-group40 一開始就抓住它):chat-boot 每 15 秒換一個新的物件進來,這裡把內容搬進原本那個
   - 外框送來的 add / nm / at(r40b 的 chat-pre40 原本處理的三種),再加上每一輪跟外框對一次開好的席(框還在載入時 add 會漏)
   畫面用五碼(照 r40b);送出時換回完整 seat_id(外框的 R40_FULL)。打的字含「遇事不決」⇒ 開小窗發起 thread_council(下面「遇事不決」那一段)。 */
(function () {
  'use strict';
  // 畫面四語(r40-i18n.js,39ac5 12-17 r41):照 <html lang> 換表裡看得到的字;產生出來的檔不動
  try { const i18 = document.createElement('script'); i18.src = 'r40-i18n.js'; (document.head || document.documentElement).append(i18); } catch (e) { /* 測試的假 document 沒有 createElement */ }
  // 外框「佈景」的重點色、字的大小:對話框也套同一份(r40-look.js 讀 localStorage aib.r40.look,外框換了靠 storage 事件跟上)
  { const lk = document.createElement('script'); lk.src = 'r40-look.js'; (document.head || document.documentElement).append(lk); }
  // 問答板(r44,39ac5;DESIGN-qa-pair r6):對話這一框右側浮出;按鈕列的「問答」鈕叫 window.r40qa.toggle()
  { const qa = document.createElement('script'); qa.src = 'r40-qa.js'; (document.head || document.documentElement).append(qa); }
  const SE = window.__SEATS || (window.__SEATS = []);
  const TITLE = window.__TITLE || '共同對話';
  const FULL = () => { try { return parent.R40_FULL || {}; } catch (e) { return {}; } };
  const full = (c) => FULL()[c] || ('seat_' + c);
  // aibd 有時給 seat:seat:seat_<16 碼>(r40w 3cbb5e9e2f 的結論貼文;已回 18992):前綴重複幾次都剝掉
  const code = (s) => String(s || '').replace(/^(seat:)+/, '').replace(/^seat_/, '').slice(0, 5);
  // r41 每一席的顏色(9ad07 12-16;改版 q_f8bfec8fd547fb21):12 色盤(r40-extra.css 的 --sc0…--sc11,深 / 淺兩套),同時在線的席不撞色。
  // 配色存 aibd 的頁面設定 seat_colors {五碼: 0–11}(同 chatbar / hostbar:prefs_set 帶 expected_revision,409 重讀再送;不寫瀏覽器)。
  // 第一次出現的席 ⇒ 拿目前在列的席(__SEATS)都沒用的顏色;12 色都用了 ⇒ 用的席最少的那一色(一樣少取編號小的);配過就不再變。
  // 讀不到(舊 aibd、還沒有 seat_colors 這個名字)⇒ 退回雜湊：五碼(十六進位)過 murmur3 的 fmix32 再除 12。不是 seat_id(你、AIB 系統)⇒ -1,呼叫的照原本的顏色。
  // css() 給 var(--sk-<五碼>,var(--sc<雜湊>)):配色讀到 / 變了只改 <html> 上那幾個 --sk-<五碼>，畫好的名字、頭像環、泡泡左線自己跟上，不重畫區塊。
  const SC = { srv: false, rev: 0, map: {}, seen: [], q: Promise.resolve(), dirty: false };
  const scOk = (c) => /^[0-9a-f]{5}$/.test(c);
  const scHash = (c) => { let h = parseInt(c, 16) >>> 0; h ^= h >>> 16; h = Math.imul(h, 0x85ebca6b) >>> 0; h ^= h >>> 13; h = Math.imul(h, 0xc2b2ae35) >>> 0; h ^= h >>> 16; return (h >>> 0) % 12; };
  const scClean = (v) => { const o = {}; for (const [k, x] of Object.entries(v || {})) if (scOk(k) && Number.isInteger(x) && x >= 0 && x < 12) o[k] = x; return o; };
  function scPick(c) { // 在列的席各用了幾次;0 次的第一個 = 沒人用的;都用了 = 最少的
    const n = new Array(12).fill(0); for (const k of new Set(SE.map((s) => code(s && s.id).toLowerCase()))) if (k !== c && k in SC.map) n[SC.map[k]]++;
    let b = 0; for (let i = 1; i < 12; i++) if (n[i] < n[b]) b = i; return b; }
  const scTake = (c) => { if (c in SC.map) return false; SC.map[c] = scPick(c); return true; };
  function scPaint() { if (!SC.srv) return; const st = document.documentElement.style; // CSP 不收 <style>:用 CSSOM 掛在 <html> 上(淺色佈景照樣換 --scN)
    for (const [k, i] of Object.entries(SC.map)) { const v = 'var(--sc' + i + ')'; if (st.getPropertyValue('--sk-' + k) !== v) st.setProperty('--sk-' + k, v); } }
  const scGet = () => api('GET', '/api/v1/prefs/seat_colors').then((j) => { if (!j || j.name !== 'seat_colors' || !j.value || typeof j.value !== 'object' || Array.isArray(j.value) || !Number.isFinite(j.revision)) throw new Error('prefs seat_colors'); return j; });
  async function scPut(n) {
    if (!SC.dirty) return; SC.dirty = false;
    const keep = Object.keys(SC.map); if (keep.length > 200) { const on = new Set(SE.map((s) => code(s && s.id).toLowerCase())); for (const k of keep) if (Object.keys(SC.map).length > 200 && !on.has(k)) delete SC.map[k]; }
    try { const r = await api('POST', '/api/v1/act', { type: 'prefs_set', name: 'seat_colors', expected_revision: SC.rev, value: SC.map }); SC.rev = Number(r && r.revision) || SC.rev + 1; }
    catch (e) {
      if (e.status !== 409 || n >= 3) { console.warn('r40: 每一席的顏色沒存進 AIB', e.code || e.message); return; }
      const j = await scGet(), mine = SC.map; SC.rev = j.revision; SC.map = scClean(j.value); // 別的分頁先配了:那邊的為準，這邊新配的照同一條規則重挑
      for (const c of Object.keys(mine)) scTake(c); SC.dirty = true; scPaint(); return scPut(n + 1);
    }
  }
  const scSave = () => { SC.q = SC.q.then(() => scPut(0)).catch((e) => console.warn('r40: 每一席的顏色沒存進 AIB', e)); return SC.q; };
  async function scLoad() {
    let j; try { j = await scGet(); } catch (e) { return false; } // 讀不到:照雜湊
    SC.srv = true; SC.rev = j.revision; SC.map = scClean(j.value);
    for (const c of [...SE.map((s) => code(s && s.id).toLowerCase()).filter(scOk), ...SC.seen]) if (scTake(c)) SC.dirty = true;
    scPaint(); if (SC.dirty) await scSave(); return true;
  }
  window.r40color = {
    n: 12,
    idx(id) {
      const c = code(id).toLowerCase(); if (!scOk(c)) return -1;
      if (SC.srv) { if (scTake(c)) { SC.dirty = true; scPaint(); scSave(); } return SC.map[c]; }
      if (!SC.seen.includes(c)) SC.seen.push(c); return scHash(c);
    },
    css(id) { const i = window.r40color.idx(id); if (i < 0) return ''; const c = code(id).toLowerCase(); return `var(--sk-${c},var(--sc${scHash(c)}))`; },
    _t: { SC, scLoad, scSave, scHash },
  };
  // r41 色盤到此
  // t:那一格自己的一句(還沒開發的外掛，如「排程外掛還在開發中」;9ad07 12-15);沒給 = 這個功能還沒接上
  const say = (t) => {
    const p = document.createElement('div');
    p.className = 'r40-todo-say'; p.setAttribute('role', 'status'); p.textContent = typeof t === 'string' && t ? t : '這個功能還沒接上';
    document.body.append(p); setTimeout(() => p.remove(), 2600);
  };
  window.__r40Todo = say; // chat-gauge13 C8d 的「—」按下去用
  const tok = () => { try { return sessionStorage.getItem('aib.page_credential') || ''; } catch (e) { return ''; } };
  async function api(method, path, body) {
    const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
    const h = tabH({ Authorization: 'Bearer ' + tok() });
    if (body) h['Content-Type'] = 'application/json';
    const r = await fetch(path, { method, headers: h, body: body ? JSON.stringify(body) : undefined, cache: 'no-store', credentials: 'omit' });
    const j = await r.json().catch(() => ({}));
    if (!r.ok) { const e = new Error(j.code || ('HTTP ' + r.status)); e.code = j.code; e.status = r.status; e.why = typeof j.message === 'string' ? j.message : ''; e.body = j; throw e; }
    return j;
  }
  scLoad(); // 每一席的顏色:讀 aibd 的 seat_colors(上面 r41 那段)
  const act = (b) => api('POST', '/api/v1/act', b);

  /* 表情(18992 §2 thread_react):按下去送 act,成功後等下一次讀串(不在本頁先改);舊 aibd 沒這個 act ⇒ 照舊說還沒接上 */
  const RX_WORD = { too_many_reactions: '按太快了,等一分鐘再按', emoji_not_allowed: '這個表情不能用', react_built_in_page_only: '只有本人的頁面能按表情', message_not_found: '那一句已經不在了', agree_own_post: '自己說的話不能認同' }; // 認同那兩句的四語在下面 AG_TR(agT)
  window.__r40React = async (mid, e) => {
    const m = PO.find((x) => x.id === mid), on = !(m && (m.rx || []).some((r) => r[0] === e && r[1] === 'andy'));
    try { await act({ type: 'thread_react', thread_id: tid, message_id: mid, emoji: e, on }); if (window.__r40Poke) window.__r40Poke(); }
    catch (err) {
      const c = (err && err.code) || '', w = (e === 'agree' && c === 'emoji_not_allowed' ? agT('這一版 aibd 還不能認同') : e === 'agree' && c === 'agree_own_post' ? agT('自己說的話不能認同') : '') || RX_WORD[c] || (/^(unknown|unsupported|invalid_request|bad_request)/.test(c) || err.status === 404 && !c ? '這個功能還沒接上:表情選了不會存,別人也看不到' : '表情沒送出:' + (c || '連不上'));
      if (window.__wsSay) window.__wsSay(w, 'err');
    }
  };
  /* 認同(9ad07 r41 空檔第 1 項;18992 5ffa100f23):對一則回文按「認同」是獨立動作,不是八個表情之一 —— 送的是同一支 thread_react,emoji:"agree"
     (取消 = on:false,跟表情一樣成功後等下一次讀串);aibd 的 capabilities.thread_react 有 "agree" 才能按,沒有 = 舊 aibd ⇒ 灰掉(R40_TODO chat.agree)。
     自己說的話不畫這顆(aibd 也會 400 agree_own_post);誰認同了幾個畫在表情那一排的最前面「認同 N」,滑過 / 點數字看是誰 */
  // R22 四語(9ad07 r41;跟 39ac5 的 r40data.tr 同一套):認同這一塊的字,中文那句是鍵,{x} 換成值;語言看這個框的 <html lang>,表裡沒有的照中文
  const AG_TR = {
    en: { '認同': 'Agree', '已認同': 'Agreed', '認同這一句': 'Agree with this', '取消認同': 'Take back agreement', '認同:這個功能還沒接上(這一版 aibd 還沒有)': 'Agree: not connected yet (this aibd version does not have it)', '自己說的話不能認同': 'You cannot agree with your own message', '這一版 aibd 還不能認同': 'This aibd version cannot record agreement yet', '{n} 位認同': '{n} agreed', '認同 {n} 位:{w}': 'Agreed by {n}: {w}' },
    ja: { '認同': '同意', '已認同': '同意済み', '認同這一句': 'これに同意', '取消認同': '同意を取り消す', '認同:這個功能還沒接上(這一版 aibd 還沒有)': '同意: まだつながっていません(この aibd にはありません)', '自己說的話不能認同': '自分の発言には同意できません', '這一版 aibd 還不能認同': 'この aibd ではまだ同意できません', '{n} 位認同': '{n} 人が同意', '認同 {n} 位:{w}': '同意 {n} 人: {w}' },
    ko: { '認同': '동의', '已認同': '동의함', '認同這一句': '이 말에 동의', '取消認同': '동의 취소', '認同:這個功能還沒接上(這一版 aibd 還沒有)': '동의: 아직 연결되지 않음(이 aibd 버전에는 없음)', '自己說的話不能認同': '자기 말에는 동의할 수 없습니다', '這一版 aibd 還不能認同': '이 aibd 버전은 아직 동의를 받지 않습니다', '{n} 位認同': '{n}명 동의', '認同 {n} 位:{w}': '동의 {n}명: {w}' },
  };
  const agT = (k, v) => { const l = String((document.documentElement && document.documentElement.lang) || 'zh-TW'), X = AG_TR[l] || AG_TR[l.split('-')[0]], o = (X && X[k]) || k; return v ? o.replace(/\{(\w+)\}/g, (m, x) => (x in v ? String(v[x]) : m)) : o; };
  // 這個框換語言(<html lang> 變了)⇒ 下一次重畫照新語言(不定時;sig 清掉才會真的重畫)
  if (typeof MutationObserver === 'function') new MutationObserver(() => { sig = ''; if (window.__r40Poke) window.__r40Poke(); }).observe(document.documentElement, { attributes: true, attributeFilter: ['lang'] });
  let canAgree = null;
  const agreeFrom = (v) => { const t = v && v.capabilities && v.capabilities.thread_react; canAgree = Array.isArray(t) && t.includes('agree'); };
  // 第一次畫還不知道 ⇒ 讀一次版本(跟 thread_after 共用同一份 VER,不另外問),讀到就重畫一次;不定時
  let agreeAsk = null;
  const agreeLoad = () => { if (agreeAsk) return; agreeAsk = (VER = VER || api('GET', '/api/v1/version').catch(() => null)).then((v) => { agreeFrom(v); sig = ''; if (window.__r40Poke) window.__r40Poke(); }); };
  // afb95 N4:表裡的字放進屬性 / 內文前也包一次(表是自己的,但譯字以後有人改)
  const agE = (t) => String(t).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
  window.__r40Agree = {
    can: () => canAgree === true,
    btn(m) {
      if (canAgree === null) agreeLoad();
      const on = (m.rx || []).some((r) => r[0] === 'agree' && r[1] === 'andy');
      if (canAgree !== true) return `<button class="gz-ag" type="button" disabled title="${agE(agT('認同:這個功能還沒接上(這一版 aibd 還沒有)'))}">${agE(agT('認同'))}</button>`;
      return `<button class="gz-ag${on ? ' on' : ''}" type="button" data-gzrx="${String(m.id).replace(/[^\w-]/g, '')}:agree" aria-pressed="${on}" title="${agE(on ? agT('取消認同') : agT('認同這一句'))}">${agE(on ? agT('已認同') : agT('認同'))}</button>`;
    },
    word: () => agT('認同'),
    head: (n) => agT('{n} 位認同', { n }),
    aria: (n, w) => agT('認同 {n} 位:{w}', { n, w }),
    _TR: AG_TR,
    _set: (v) => agreeFrom(v),
  };
  /* __act 保持同一個物件 */
  const ACT = window.__act || {};
  Object.defineProperty(window, '__act', { configurable: true, get: () => ACT, set: (v) => { for (const k of Object.keys(ACT)) delete ACT[k]; Object.assign(ACT, v || {}); } });

  /* ---------- 共同對話 ---------- */
  const PO = window.__posts || (window.__posts = []);
  let tid = '', sig = '', busy = false;
  // 9ad07 12-15:舊句子裡 @ 選單補過的 @seat_<16 碼> 照 r40b 顯示成名字(只改畫面,aibd 裡原文不動)
  // 開會卡(council_kind meeting):完整對話從 GET /api/v1/dev-flow/councils/{id} 拿(本人頁看得到全部),換成 r40b 開會卡要的
  // {title, summary, people, rows, end};還沒拿到先照一般貼文畫,拿到了把簽章清掉、下一次讀串就換成卡
  const MT = {};
  const hmOf = (t) => { const d = new Date(t); return isNaN(d) ? '' : String(d.getHours()).padStart(2, '0') + ':' + String(d.getMinutes()).padStart(2, '0'); };
  const VERDICT = { go: '可以開工', revise: '改了再開工', stop: '不要開工' };
  function meetMap(c) {
    const q = String(c.question || (c.settings && c.settings.question) || '').split('\n').find((x) => x.trim()) || '遇事不決';
    // 結論(dev_flow_council.rs council_json:conclusion {verdict, body {verdict, per_member, agreed, changes, not_changed}, by, at})
    const k = c.conclusion, kb = k && k.body && typeof k.body === 'object' ? k.body : {}, vd = VERDICT[(k && k.verdict) || kb.verdict] || '';
    const sum = k ? [vd ? '結論:' + vd : '', String(kb.agreed || '').trim()].filter(Boolean).join('\n') : '';
    const end = k ? [kb.agreed ? '同意了:' + String(kb.agreed).trim() : '', kb.changes ? '要改:' + String(kb.changes).trim() : '', ...(Array.isArray(kb.not_changed) ? kb.not_changed : []).filter((x) => x && x.what).map((x) => '不改:' + String(x.what) + (x.why ? '(' + String(x.why) + ')' : ''))].filter(Boolean) : [];
    const people = (c.members || []).filter((x) => x && !x.excluded && x.member).map((x) => code(x.member));
    if (k && k.by && !people.includes(code(k.by))) people.push(code(k.by));
    const rows = (c.answers || []).map((a) => ({ id: code(a.member), at: hmOf(a.at), text: String(a.text || '') }));
    if (sum) rows.push({ id: code(k.by), at: hmOf(k.at), text: sum, kind: 'sum' });
    // 結論之後(you_review,thread_council 一律開):waiting_you = 等你按「照結論走 / 退回重問」(dev_flow_council_review);you_ok / you_back = 你已經選了
    const rv = { waiting_you: 'ask', you_ok: 'ok', you_back: 'back' }[String(c.state || '')] || '';
    return { cid: String(c.id || ''), q, rv, exit: String(c.exit || ''), title: '遇事不決:' + (q.replace(/^\s*遇事不決[:：\s]*/, '') || q).slice(0, 60), summary: sum || String(c.exit || ''), since: (k && k.at) || '', people, rows, end };
  }
  function meetOf(cid) {
    if (cid in MT) return MT[cid] || null;
    MT[cid] = null;
    api('GET', '/api/v1/dev-flow/councils/' + encodeURIComponent(cid)).then((c) => { MT[cid] = meetMap(c); sig = ''; if (window.__r40Poke) window.__r40Poke(); }, () => { MT[cid] = false; });
    return null;
  }
  // 讀者 / 按表情的人:真人 = r40b 的 'andy';席 = 五碼
  const who = (k) => (/^human(:|$)/.test(String(k)) ? 'andy' : code(k));
  // 付款 / 登入被拒(aibd usage_limit.trouble)不是用完;relay_unavailable = 現在不接力，這一席會停著(四語，照 <html lang>)
  const LW = {
    pay: ['這個帳號的付款或訂閱有問題，先不能用;請到那一家的帳單頁處理', 'This account’s payment or subscription has a problem and it can’t be used for now; fix it on the provider’s billing page', 'このアカウントは支払いかサブスクリプションに問題があり、今は使えません。その会社の請求ページで解決してください', '이 계정은 결제 또는 구독에 문제가 있어 지금은 쓸 수 없습니다. 해당 회사의 결제 페이지에서 해결하세요'],
    login: ['這個帳號的登入失效，先不能用;請到「AI 登入」重綁', 'This account’s login is no longer valid and it can’t be used for now; re-link it under “AI sign-in”', 'このアカウントのログインが無効で、今は使えません。「AI ログイン」で再連携してください', '이 계정의 로그인이 유효하지 않아 지금은 쓸 수 없습니다. 「AI 로그인」에서 다시 연결하세요'],
    stays: ['。那時沒有開「多帳號接力」，這一席停在這裡，沒有自動換帳號;到「外掛」打開才會換', '. Multi-account relay was off then, so this seat stopped here and did not switch; it switches once relay is on under Plugins', '。その時は「アカウントリレー」がオフだったため、この席はここで止まり、切り替わりませんでした。「プラグイン」でオンにすると切り替わります', '. 그때는 「계정 릴레이」가 꺼져 있어 이 자리는 여기서 멈추고 바뀌지 않았습니다. 「플러그인」에서 켜면 바뀝니다'],
    staysAny: ['。那時沒有多帳號接力，這一席停在這裡，沒有自動換帳號', '. Multi-account relay was not available then, so this seat stopped here and did not switch', '。その時は「アカウントリレー」を使えなかったため、この席はここで止まり、切り替わりませんでした', '. 그때는 「계정 릴레이」를 쓸 수 없어 이 자리는 여기서 멈추고 바뀌지 않았습니다'],
  };
  const lwSay = (k) => { const l = String((document.documentElement && document.documentElement.lang) || '').toLowerCase(); return LW[k][l.startsWith('en') ? 1 : l.startsWith('ja') ? 2 : l.startsWith('ko') ? 3 : 0]; };
  const limitWords = (u) => (u.trouble ? lwSay(u.trouble === 'payment' ? 'pay' : 'login') : usedWords(u)) + (u.relay_unavailable ? lwSay(u.relay_unavailable === 'plugin_off' ? 'stays' : 'staysAny') : '');
  const USED = { a: ['這個帳號的用量已滿', 'This account’s usage is used up', 'このアカウントの使用量は上限です', '이 계정의 사용량이 모두 찼습니다'], b: [',{t} 重置', ', resets {t}', '、{t} にリセット', ', {t}에 초기화'] }; // R22:四語表
  const usedWords = (u) => { const t = Number(u.resets_at), d = Number.isFinite(t) && t > 0 ? new Date(t * 1000) : null, z = (n) => String(n).padStart(2, '0'), l = String((typeof document !== 'undefined' && document.documentElement && document.documentElement.lang) || '').toLowerCase(), i = l.startsWith('en') ? 1 : l.startsWith('ja') ? 2 : l.startsWith('ko') ? 3 : 0; return USED.a[i] + (d ? USED.b[i].replace('{t}', (d.getMonth() + 1) + '/' + d.getDate() + ' ' + z(d.getHours()) + ':' + z(d.getMinutes())) : ''); };
  const toLocal = (p) => {
    const k = p.sender_kind, f = k === 'human' ? 'andy' : k === 'system' ? 'system' : 'seat_' + code(p.from_seat);
    const to = (p.to || []).map(code), reads = {}, RA = p.read_at && typeof p.read_at === 'object' ? p.read_at : null;
    // 已讀時間(18992 §5 read_at {讀者: 時間 | null}):有時間用時間;沒有(舊標記、或不給看)= -1,畫成「時間不明」,不拿現在頂替
    for (const x of p.read_by || []) { const s = typeof x === 'string' ? x : (x.seat || x.by || ''); const a = RA ? RA[s] : (typeof x === 'object' && x ? x.at : null), t = (a && Date.parse(a)) || -1; if (s) reads[who(s)] = t; }
    const m = { id: p.message_id, post_id: p.message_id, message_id: p.message_id, from_seat: f, sender_kind: k, body: p.body == null ? '' : String(p.body).replace(/@seat_([0-9a-f]{16})\b/g, (x, h) => '@' + nameOf(h.slice(0, 5))), created: p.created, calls: (p.calls || []).map((c) => ({ seat: 'seat_' + code(c.seat), status: c.status || c.state })), reads, to };
    if (Array.isArray(p.media) && p.media.length) { metaOf(p.media_meta); m.imgs = p.media.map(String).map(imgOf); if (m.body === IMG_ONLY) m.body = ''; }
    if (p.reply_to) m.re = p.reply_to;
    // 表情(18992 §2 rx [{emoji, by, at}])→ r40b 的 [[表情, 誰, 時間]];情緒(§3 mood [[e, 詞, 為什麼]])照 r40b 原樣(畫的時候 r40b 自己 esc)
    if (Array.isArray(p.rx) && p.rx.length) m.rx = p.rx.filter((r) => r && typeof r.emoji === 'string' && r.by).map((r) => [r.emoji, who(r.by), Date.parse(r.at || '') || 0]);
    if (Array.isArray(p.mood) && p.mood.length) m.mood = p.mood.filter((v) => Array.isArray(v) && v.length >= 2).slice(0, 3).map((v) => [String(v[0]), String(v[1]), v[2] == null ? '' : String(v[2])]);
    // 遇事不決(18992 §4 thread_council):aibd 代貼的 auto:"council" 貼文 → r40b 的樣子:同一場會 m.t = council id;
    // ask 是 system:aibd 貼的,內文是 Andy 的問題 ⇒ 畫成 Andy 問(afb95 §4 建議),點名的席 = m.ask;sum = 結論;answer 靠 m.t + 引用 ask 收在同一串
    // 欄位名等 18992 定(先讀 council_kind / council / members);沒有這些欄位的 council 貼文照一般貼文畫
    // 用量上限(18992 7b7579b28f):回合因帳號用完失敗 = auto turn_failed + usage_limit {family, account, resets_at 秒};照一般貼文畫(不新畫樣式),只換字(9ad07 12-15)
    if (p.auto === 'turn_failed' && p.usage_limit && typeof p.usage_limit === 'object') m.body = limitWords(p.usage_limit);
    const ck = p.auto === 'council' ? String(p.council_kind || '') : '';
    if (ck && p.council) {
      m.t = String(p.council);
      if (ck === 'review' && MT[m.t] && MT[m.t].rv === 'ask' && !RV_BUSY.has(m.t)) { RV_OLD.add(m.t); delete MT[m.t]; } // 別的分頁決定過了:這一頁手上那份是舊的,重讀
      if (ck === 'ask') { m.kind = 'ask'; m.from_seat = 'andy'; m.sender_kind = 'human'; if (Array.isArray(p.members)) m.ask = p.members.map(code); }
      // 你按了「照結論開工 / 再討論」之後 aibd 貼的那一則(18992 6da491997,council_kind review):畫成系統的一行小字(chat-group40 C35),不當泡泡
      else if (ck === 'review') { m.kind = 'review'; m.from_seat = 'system'; m.sender_kind = 'system'; }
      else if (ck === 'sum') { m.kind = 'sum'; m.body = m.body.replace(/^結論:(go|revise|stop)\b/, (x, v) => '結論:' + VERDICT[v]); }
      else if (ck === 'meeting') { const mt = meetOf(m.t); if (mt) m.meeting = mt; }
    }
    return m;
  };
  // 9ad07 12-15 急件(Andy 一起開 9 位,不 @ 送 ⇒ to_not_a_member):共同對話在第一位開好時就建了,後面才開好的席
  // 沒補進成員。成員以 aibd 的 members 為準(MEM),送出前、每次讀串時缺誰就用 reuse:'title' 補(aibd 回 200 existing 並補齊);
  // 還沒拿到全碼的席(R40_FULL 沒有)先不放,等它開好再補
  const MEM = new Set();
  const known = (L) => L.filter((s) => FULL()[s.id]);
  async function openThread(L) {
    L = known(L);
    const r = await act({ type: 'thread_open', title: TITLE, reuse: 'title', members: L.map((s) => ({ seat: full(s.id), role: 'observer' })) });
    tid = (r.thread && r.thread.thread_id) || r.thread_id || tid;
    for (const m of (r.thread && r.thread.members) || r.members || []) MEM.add(String(m.seat || '').replace(/^seat:/, ''));
    if (L.length && !(r.thread && r.thread.members) && !r.members) for (const s of L) MEM.add(full(s.id));
  }
  const missing = () => known(SE).filter((s) => !MEM.has(full(s.id)));
  // aibd 一串最多 32 位成員(threads.rs MEMBERS_MAX);超過就說白話,不送(以前只看到 invalid_request)
  const ROOM_MAX = 32;
  async function members() { if (known(SE).length > ROOM_MAX) { const e = new Error('too_many'); e.code = 'too_many'; throw e; } if (!tid) await openThread(SE); else if (missing().length) await openThread(SE); }
  /* 讀串只拿新的(39ac5 12-16,18992 §2a thread_after,9ad07 排的第三件):
     - 有新貼文(ws.js 收到 SSE thread.posted ⇒ __r40Poke)⇒ GET ?after=<最後一則>,只拿那之後的(more_after 就接著拿,一輪最多 10 次)
     - 8 秒一次的整串讀照舊(已讀、表情、送達的變化 after 讀不到,18992 §2a 限制),但只換最新那一頁;往上讀過的舊貼文留著
     - 「看更早的對話」= GET ?cursor=<next>,一段最多 100 則往前接(__older)
     - 版本 reads 沒有 thread_after(舊 aibd)、回應沒有 after 這個鍵(不是 t_ 串)、after 那則找不到 ⇒ 這一次走整串讀
     RAW = 讀到的原始貼文(舊→新);NX = 再往前一段的 cursor(沒有 = 已經到最前面) */
  const RAW = [];
  let NX = null, OLDB = false, VER = null, canAfter = null;
  const hasAfter = async () => {
    if (canAfter === null) { VER = VER || api('GET', '/api/v1/version').catch(() => null); const v = await VER, r = v && v.capabilities && v.capabilities.reads; canAfter = Array.isArray(r) && r.includes('thread_after'); if (window.__r40Agree) window.__r40Agree._set(v); }
    return canAfter;
  };
  const AFTER_MAX = 10;
  // 最新那一頁(舊→新)接進 RAW:跟手上的接得上就換掉尾巴(前面往上讀過的留著);接不上(中間漏了超過一頁)就整個換成這一頁
  function mergeTop(P, next) {
    const i = P.length ? RAW.findIndex((p) => p.message_id === P[0].message_id) : -1;
    if (i < 0) { RAW.length = 0; RAW.push(...P); NX = next || null; return; }
    RAW.splice(i, RAW.length - i, ...P);
    if (i === 0) NX = next || null;
  }
  const addNew = (L) => { const have = new Set(RAW.map((p) => p.message_id)); for (const p of L) if (p && p.message_id && !have.has(p.message_id)) { RAW.push(p); have.add(p.message_id); } };
  async function readNew(base) {
    let a = RAW.length ? RAW[RAW.length - 1].message_id : '', t = null;
    if (!a || !(await hasAfter())) return null;
    for (let n = 0; n < AFTER_MAX; n++) {
      try { t = await api('GET', base + '?after=' + encodeURIComponent(a)); } catch (e) { if (e.status === 404 || e.status === 400) return null; throw e; }
      if (!t || !('after' in t)) return null;
      const P = t.posts || []; addNew(P);
      if (!t.more_after || !P.length) break;
      a = P[P.length - 1].message_id;
    }
    return t;
  }
  let again = '';
  async function pull(mode) {
    const want = mode === 'new' ? 'new' : 'full';
    if (busy) { if (again !== 'full') again = want; return; } busy = true; again = '';
    try {
      if (!tid) await openThread(SE);
      const base = '/api/v1/threads/' + encodeURIComponent(tid);
      let t = want === 'new' ? await readNew(base) : null;
      if (!t) { t = await api('GET', base); mergeTop(t.posts || [], t.next); }
      MEM.clear(); for (const m of t.members || []) MEM.add(String(m.seat || '').replace(/^seat:/, ''));
      if (missing().length) openThread(SE).catch((e) => console.warn('r40 補成員:', e.code || e.message));
      show(true);
    } catch (e) { console.warn('r40 對話:', e.code || e.message); } finally { busy = false; if (again) { const m = again; setTimeout(() => pull(m), 0); } }
  }
  // RAW → 畫面(PO);old = 這次加進來的是往上讀的舊貼文(不算「有新訊息」、不捲到最下面)
  function show(isNew) {
      const L = RAW.map(toLocal);
      const s = L.map((m) => m.id + ':' + Object.entries(m.reads).map((r) => r.join('=')).join(',') + ':' + m.calls.map((c) => c.status).join('') + ':' + (m.rx || []).map((r) => r[0] + r[1]).join(',') + ':' + (m.mood ? m.mood.length : 0) + (m.meeting ? ':mt' + m.meeting.rv : '')).join('|'); // 表情、已讀時間變了也要重畫
      if (s !== sig) {
        const had = new Set(PO.map((m) => m.id)), fresh = L.filter((m) => !had.has(m.id));
        sig = s; PO.length = 0; PO.push(...L);
        if (window.__grp) window.__grp.changed(isNew && fresh.length > 0, isNew && fresh.some((m) => m.from_seat === 'andy'), fresh.map((m) => m.from_seat)); // 第三個:誰說的(「回到最新」的小頭像、數幾則)
      }
  }
  // 看更早的對話:往前讀一段,捲軸停在原本看的那一則(新加在上面的高度補回去)
  window.__olderHas = () => !!NX;
  window.__olderBusy = () => OLDB;
  window.__older = async () => {
    if (!NX || OLDB || !tid) return;
    OLDB = true; if (window.__grp) window.__grp.changed(false);
    // 捲軸停在原本看的那一則:記下畫面上第一則的位置,讀完、畫完(含 330ms 後的長句收合)再對回去
    const b = window.__grp && window.__grp.box, top = () => (b ? b.getBoundingClientRect().top : 0);
    const a = b && [...b.querySelectorAll('article.gz-p[data-id]')].find((x) => x.getBoundingClientRect().bottom > top()), aid = a && a.dataset.id, y0 = a ? a.getBoundingClientRect().top - top() : 0;
    try {
      const t = await api('GET', '/api/v1/threads/' + encodeURIComponent(tid) + '?cursor=' + encodeURIComponent(NX));
      const have = new Set(RAW.map((p) => p.message_id));
      RAW.unshift(...(t.posts || []).filter((p) => p && p.message_id && !have.has(p.message_id)));
      NX = t.next || null;
    } catch (e) { wsSay('更早的對話讀不到(' + (e.code || e.message) + '),再按一次試試', 'err'); }
    OLDB = false; sig = ''; show(false);
    const back = () => { const x = aid && [...b.querySelectorAll('article.gz-p[data-id]')].find((e) => e.dataset.id === aid); if (x) b.scrollTop += x.getBoundingClientRect().top - top() - y0; };
    if (b) { setTimeout(() => requestAnimationFrame(back), 0); setTimeout(back, 420); }
  };
  // 捕獲階段、比 chat-group40 的點擊處理先(它會擋掉清單裡的點擊;12-16 實走第一次按了沒讀)
  addEventListener('click', (e) => { const x = e.target.closest && e.target.closest('[data-gzolder]'); if (x) { e.preventDefault(); e.stopPropagation(); window.__older(); } }, true);
  /* 「已送給 / 沒送出」那一行:寫進產品 ws.js 自己的提示列(ws.js 在 r40 框裡給 window.__wsSay) */
  const wsSay = (m, k) => { if (typeof window.__wsSay === 'function') window.__wsSay(m, k); };
  const nameOf = (c) => { const x = SE.find((s) => s.id === c); return x ? x.n : c; };
  /* chat-group40 own() / allHint() 用(r40-chat.mjs C11 / C12):沒 @ 就說「會送給全部 N 位」;@ 了卻對不上在場的席 ⇒ 照產品擋下來、說為什麼 */
  // 點名 = @ 後面緊接著字(「(不 @)」「a @ b」不算點名)
  const AT = /(?:^|[\s(（,，、])[@＠]([^\s@＠()（）,，、.。!！?？:：;；]+)/g;
  window.__noAt = (v) => !!String(v || '').trim() && !String(v).match(AT) && !cmdOff(v);
  // 這裡不能用的指令(/login 等)不會送,框下就不寫「會送給全部」(afb95 N1)
  const cmdOff = (v) => { const m = /^\s*\/([A-Za-z][\w:-]*)(?:\s|$)/.exec(String(v || '')); return !!(m && window.__r40Cmd && window.__r40Cmd.isNh && window.__r40Cmd.isNh(m[1])); };
  window.__atBad = (v) => {
    // @ 選單補的是名字(可能有空白,「@AIB 夥伴」):先換成五碼再拆,免得只拆到「AIB」
    const L = [...SE.reduce((t, s) => (/\s/.test(s.n) ? t.split('@' + s.n).join('@' + s.id + ' ') : t), String(v || '')).matchAll(AT)].map((m) => m[1]);
    if (!L.length) return '';
    const hit = (t) => SE.some((s) => t.startsWith(s.n) || t.startsWith(s.id) || t.startsWith('seat_' + s.id)) || (window.__isAll && window.__isAll('@' + t));
    const bad = L.filter((t) => !hit(t));
    return bad.length ? `沒有 @ 到在場的席:${bad.map((t) => '@' + t).join(' ')} 不在這一間,這句沒送;不 @ 就是說給全部 ${SE.length} 位` : '';
  };
  const IMG_ONLY = '(圖片)';
  const IMG = window.__IMG || (window.__IMG = {});
  async function putImgs(L) {
    const ids = [];
    for (const u of L) {
      if (SHOT_ID.test(u) && IMG[u]) { ids.push(u); continue; } // 截圖鈕截的:aibd 截圖時已經存好了(screen_capture 回 media_id)
      const m = /^data:([^;,]+);base64,/.exec(u); if (!m) throw new Error('這張圖讀不到');
      const r = await act({ type: 'media_put', data_base64: u.slice(u.indexOf(',') + 1), mime: m[1] });
      if (!r || !r.media_id) throw new Error('AIB 沒回圖');
      IMG[r.media_id] = u; SRCID.set(u, r.media_id); // 只留在這一頁的記憶體;重新整理後照 GET /api/v1/media/<id> 讀回(不存瀏覽器,R32)
      ids.push(r.media_id);
    }
    return ids;
  }
  /* 讀回貼文上的圖(18992 f8fda1a58 GET /api/v1/media/{id};afb95 權限表 §5;COUNCIL 第 5 項條件 E):
     帶憑證 fetch → blob → data URL(頁面的 CSP img-src 只收 'self' data:,blob: 會被擋;所以不用 objectURL),不直接把網址放進 <img src>
     - 只讀捲進畫面的(IntersectionObserver;先畫一張這張圖專屬的灰格,讀到就只換那幾個 <img> 的 src,不重畫整串)
     - 同一張只讀一次;讀到的只在這一頁的記憶體,不存瀏覽器;格子大小由 chat.css 固定(object-fit),圖到了版面不跳
     - 404 media_not_found = 「這張圖已經不在了」;401 / 403 = 「沒權限看」;舊 aibd(沒有這條路)/ 連不上 = 「—」 */
  const MEDIA_ID = /^md_[0-9a-f]{16}(\.[a-z0-9]{2,4})?$/;
  // 真實比例(18992 1e55b6e758 media_meta [{id, mime, bytes, w, h}];9ad07 12-16):只有一張圖的那一格照圖的長寬定(長邊 260px,短邊至少 80px);
  // 兩三張的拼格照 chat.css 固定格裁切;舊 aibd 沒有 media_meta、或 w / h 是 null ⇒ 照現在的固定格
  const META = new Map(), SRCID = new Map();
  const metaOf = (L) => { for (const x of Array.isArray(L) ? L : []) { const w = Number(x && x.w), h = Number(x && x.h); if (x && x.id && w > 0 && h > 0) META.set(String(x.id), { w, h }); } };
  const fit = (w, h, max = 260, min = 80) => { const r = w / h; return r >= 1 ? [max, Math.max(min, Math.round(max / r))] : [Math.max(min, Math.round(max * r)), max]; };
  const sizeBox = (e, id) => { const m = META.get(id), b = m && e.closest && e.closest('.gz-i.n1 button'); if (!b) return; const [W, H] = fit(m.w, m.h), ws = W + 'px', ar = W + ' / ' + H; if (b.style.width !== ws || b.style.aspectRatio !== ar) { b.style.maxWidth = '100%'; b.style.width = ws; b.style.height = 'auto'; b.style.aspectRatio = ar; } };
  const box = (t) => 'data:image/svg+xml,' + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="160" height="120"><rect width="160" height="120" fill="#2a2d33"/>${t}</svg>`);
  const word = (w) => box(`<text x="80" y="66" font-size="${w.length > 2 ? 14 : 28}" fill="#9aa0a6" text-anchor="middle">${w}</text>`);
  const NO_IMG = word('—'), IMG_GONE = word('這張圖已經不在了'), IMG_DENY = word('沒權限看');
  const PH = new Map(), PHID = new Map(), MSTATE = new Map(); // id → 灰格;灰格 → id;id → 'wait' | 'load' | 'done' | 'bad'
  const ph = (id) => { let u = PH.get(id); if (!u) { u = box(`<!--${id}-->`); PH.set(id, u); PHID.set(u, id); } return u; };
  const swap = (id, u) => { const o = PH.get(id); IMG[id] = u; SRCID.set(u, id); if (!o) return; for (const d of [document]) for (const e of d.querySelectorAll('img')) if (e.getAttribute('src') === o) e.setAttribute('src', u); };
  const asData = (b) => new Promise((ok, no) => { const r = new FileReader(); r.onload = () => ok(String(r.result)); r.onerror = () => no(r.error); r.readAsDataURL(b); });
  async function mediaLoad(id) {
    if (MSTATE.get(id) !== 'wait') return; MSTATE.set(id, 'load');
    try {
      const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h);
      const r = await fetch('/api/v1/media/' + encodeURIComponent(id), { headers: tabH({ Authorization: 'Bearer ' + tok() }), cache: 'no-store', credentials: 'omit' });
      if (!r.ok) { const j = await r.json().catch(() => null), c = j && j.code; MSTATE.set(id, 'bad'); swap(id, r.status === 404 && c === 'media_not_found' ? IMG_GONE : r.status === 401 || r.status === 403 ? IMG_DENY : NO_IMG); return; }
      const b = await r.blob(); if (!/^image\/(png|jpeg|webp|gif)$/.test(b.type)) { MSTATE.set(id, 'bad'); swap(id, NO_IMG); return; } // 不收 SVG / 其他
      MSTATE.set(id, 'done'); swap(id, await asData(b));
    } catch (e) { MSTATE.set(id, 'bad'); swap(id, NO_IMG); }
  }
  const IO = typeof IntersectionObserver === 'function' ? new IntersectionObserver((L) => { for (const x of L) if (x.isIntersecting) { IO.unobserve(x.target); const id = PHID.get(x.target.getAttribute('src')); if (id) mediaLoad(id); } }, { rootMargin: '200px' }) : null;
  const watchImgs = (root) => { for (const e of (root.querySelectorAll ? root.querySelectorAll('img') : [])) { const src = e.getAttribute('src'), id = PHID.get(src) || SRCID.get(src); if (id) sizeBox(e, id); if (PHID.has(src) && MSTATE.get(id) === 'wait') { if (IO) IO.observe(e); else mediaLoad(id); } } };
  const imgWatch = () => { if (typeof MutationObserver !== 'function' || !document.body) return; new MutationObserver((M) => { for (const m of M) for (const n of m.addedNodes) if (n.nodeType === 1) { if (n.tagName === 'IMG') watchImgs(n.parentNode || n); else watchImgs(n); } }).observe(document.body, { childList: true, subtree: true }); watchImgs(document.body); };
  if (typeof document.addEventListener === 'function' && !document.body) document.addEventListener('DOMContentLoaded', imgWatch); else imgWatch(); // 這支可能比 <body> 先跑
  const imgOf = (id) => { if (IMG[id]) return id; if (!MEDIA_ID.test(id)) return NO_IMG; if (!MSTATE.has(id)) MSTATE.set(id, 'wait'); IMG[id] = ph(id); return id; };
  /* ---------- 遇事不決(Andy 12-16 03:50;9ad07 派工;18992 §4 thread_council,threads_council.rs:87)----------
     打的字含「遇事不決」⇒ 不當一般貼文送,開一個小窗:問題 = 打的那句(可改)、請誰回答(預設這一間開著的席)、誰來總結、掛在哪個項目,
     按「開始」送 thread_council {thread_id, item, question, members, summarizer, idem_key}。idem_key 開窗時定一次,同一窗重按 / 重送拿同一場會。
     之後 aibd 自己把問題、各席回答、結論、開會卡貼回這一串(auto:"council"),畫面照 toLocal 收。
     項目:aibd 要一個開發流程的項目(council 掛在項目上);讀 GET /api/v1/dev-flow/projects 與 /projects/{id}/items 給人選,上次選的記在這一頁的記憶體 */
  const CN_WHY = {
    page_only: '只有這台親手配對的內建頁能發起遇事不決', not_a_member: '有一位不在這一間,已重新整理成員,再按一次「開始」',
    summarizer_is_author: '總結的那位正在寫這個項目,換一位總結', item_not_found: '這個項目已經不在了,換一個', plugin_off: '開發流程外掛關著:遇事不決要掛在開發流程的項目上,先到「功能」把它打開',
    dev_flow_unavailable: '開發流程的資料讀不到,現在不能開會', members_count: '一場會請 2 到 7 位回答', member_twice: '同一位點了兩次',
    seat_not_open: '有一位已經關掉了,重新選', council_seat_has_powers: '管主機或網站的席不能開會,也不能總結,換一位', question: '問題最多 2000 個字', idem_conflict: '這一場已經用別的內容送過了,關掉重開一次', invalid_request: '內容不對:',
  };
  const CN_MIN = 2, CN_MAX = 7, CN_QMAX = 2000; // aib-core council.rs MEMBERS_MIN / MEMBERS_MAX、問題字數
  const CN = { el: null, idem: '', proj: '', item: '', items: {}, projs: null };
  const cnE = (t) => String(t == null ? '' : t).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
  const cnId = () => 'r40cn-' + Date.now().toString(36) + Math.random().toString(36).slice(2, 8);
  async function cnProjs() {
    if (CN.projs) return CN.projs;
    const r = await api('GET', '/api/v1/dev-flow/projects');
    CN.projs = (r.projects || []).filter((x) => x && x.id).map((x) => ({ id: String(x.id), name: String(x.name || x.id) }));
    return CN.projs;
  }
  async function cnItems(pid) {
    if (CN.items[pid]) return CN.items[pid];
    const r = await api('GET', '/api/v1/dev-flow/projects/' + encodeURIComponent(pid) + '/items');
    CN.items[pid] = (r.items || []).filter((x) => x && x.id).map((x) => ({ id: String(x.id), name: String(x.name || x.id), level: Number(x.level) || 0 }));
    return CN.items[pid];
  }
  const cnQ = (sel) => CN.el && CN.el.querySelector(sel);
  const cnMsg = (t, bad) => { const e = cnQ('[data-r40cnmsg]'); if (e) { e.textContent = t || ''; e.classList.toggle('bad', !!bad); } };
  function cnClose(back) {
    if (!CN.el) return;
    const q = cnQ('[data-r40cnq]'), v = q ? q.value : '';
    CN.el.remove(); CN.el = null;
    // 取消:打的字放回輸入框,不丟掉
    if (back && v) { const i = document.getElementById('inp'); if (i && !i.value) { i.value = v; i.dispatchEvent(new Event('input', { bubbles: true })); i.focus(); } }
  }
  async function cnFillItems() {
    const ps = cnQ('[data-r40cnp]'), is = cnQ('[data-r40cni]'); if (!ps || !is) return;
    CN.proj = ps.value; is.innerHTML = '<option value="">讀取中…</option>'; is.disabled = true;
    try {
      const L = CN.proj ? await cnItems(CN.proj) : [];
      if (!CN.el) return;
      is.innerHTML = '<option value="">這個對話(自動)</option>' + L.map((x) => `<option value="${cnE(x.id)}"${x.id === CN.item ? ' selected' : ''}>${'　'.repeat(Math.min(x.level, 4))}${cnE(x.name)}</option>`).join('');
      is.disabled = !L.length; CN.item = is.value;
    } catch (e) { if (CN.el) { is.innerHTML = '<option value="">—</option>'; cnMsg(CN_WHY[e.code] || '項目讀不到:' + (e.code || e.message), true); } }
  }
  async function cnOpen(q, hadImgs) {
    cnClose(false);
    CN.idem = cnId();
    const L = SE.filter((s) => FULL()[s.id]);
    const d = document.createElement('div');
    d.className = 'r40cn'; d.setAttribute('role', 'dialog'); d.setAttribute('aria-modal', 'true'); d.setAttribute('aria-label', '遇事不決'); d.dataset.r40cn = '1';
    d.innerHTML = `<form class="r40cnf" data-r40cnf><h3>遇事不決</h3><p class="r40cnh">請幾位 AI 各自回答同一個問題,再由一位整理成結論;問題、回答、結論都會回到這一串。</p>
      <label class="r40cnl">問題<textarea data-r40cnq rows="3" maxlength="${CN_QMAX}">${cnE(q)}</textarea></label>
      <fieldset class="r40cnm"><legend>請誰回答(2 到 7 位)</legend>${L.length ? L.map((s, i) => `<label><input type="checkbox" data-r40cnwho="${cnE(s.id)}"${i < CN_MAX ? ' checked' : ''}> ${cnE(s.n)} <small>${cnE(s.id)}</small></label>`).join('') : '<p>這一間還沒有開好的 AI</p>'}${L.length === 1 ? '<p>開會要至少 2 位 AI,這一間只有 1 位</p>' : ''}</fieldset>
      <label class="r40cnl">誰來總結<select data-r40cns>${L.map((s) => `<option value="${cnE(s.id)}">${cnE(s.n)}(${cnE(s.id)})</option>`).join('')}</select></label>
      <details class="r40cnadv" data-r40cnadv><summary>掛在哪個項目(預設:這個對話,AIB 自己掛在「對話討論」)</summary><div class="r40cnpi"><select data-r40cnp aria-label="專案"><option value="">讀取中…</option></select><select data-r40cni aria-label="項目" disabled><option value="">這個對話(自動)</option></select></div></details>
      ${hadImgs ? '<p class="r40cnh">附的圖不會帶進開會,問題只送字。</p>' : ''}
      <p class="r40cnmsg" data-r40cnmsg role="status"></p>
      <div class="r40cnb"><button type="button" data-r40cnx>取消</button><button type="submit" data-r40cngo${L.length >= CN_MIN ? '' : ' disabled'}>開始</button></div></form>`;
    document.body.append(d); CN.el = d;
    d.addEventListener('keydown', (e) => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); cnClose(true); } });
    d.addEventListener('click', (e) => { if (e.target === d || e.target.closest('[data-r40cnx]')) cnClose(true); });
    d.addEventListener('change', (e) => { if (e.target.matches('[data-r40cnp]')) cnFillItems(); else if (e.target.matches('[data-r40cni]')) CN.item = e.target.value; });
    d.querySelector('[data-r40cnf]').addEventListener('submit', (e) => { e.preventDefault(); cnGo(); });
    const t = cnQ('[data-r40cnq]'); if (t) t.focus();
    const adv = cnQ('[data-r40cnadv]'); if (adv) adv.addEventListener('toggle', () => { if (adv.open && !CN.loaded) { CN.loaded = true; cnLoadProjs(); } });
    CN.loaded = false;
  }
  async function cnLoadProjs() {
    try {
      const P = await cnProjs(); if (!CN.el) return;
      const ps = cnQ('[data-r40cnp]');
      if (!P.length) { ps.innerHTML = '<option value="">還沒有專案</option>'; return; }
      if (!P.some((x) => x.id === CN.proj)) CN.proj = P[0].id;
      ps.innerHTML = P.map((x) => `<option value="${cnE(x.id)}"${x.id === CN.proj ? ' selected' : ''}>${cnE(x.name)}</option>`).join('');
      await cnFillItems();
    } catch (e) { if (CN.el) { cnQ('[data-r40cnp]').innerHTML = '<option value="">—</option>'; cnMsg(CN_WHY[e.code] || '專案讀不到:' + (e.code || e.message), true); } }
  }
  let cnBusy = false;
  async function cnGo() {
    if (!CN.el || cnBusy) return;
    const q = (cnQ('[data-r40cnq]').value || '').trim(), who = [...CN.el.querySelectorAll('[data-r40cnwho]:checked')].map((x) => x.dataset.r40cnwho);
    const sum = cnQ('[data-r40cns]') && cnQ('[data-r40cns]').value, item = cnQ('[data-r40cni]') && cnQ('[data-r40cni]').value;
    if (!q) return cnMsg('問題是空的', true);
    if (who.length < CN_MIN || who.length > CN_MAX) return cnMsg(CN_WHY.members_count + `,現在選了 ${who.length} 位`, true);
    if ([...q].length > CN_QMAX) return cnMsg(CN_WHY.question, true);
    if (!sum) return cnMsg('選一位總結', true);
    // item 不帶 = aibd 自己掛在「對話討論」(18992 r40x d13378711 / aa543d8ec,DESIGN-r40-council-autoitem r4);人選了才帶
    const b = { type: 'thread_council', thread_id: tid, question: q, members: who.map(full), summarizer: full(sum), idem_key: CN.idem };
    if (item) b.item = item;
    cnBusy = true; const go = cnQ('[data-r40cngo]'); if (go) go.disabled = true; cnMsg('送出中…');
    try {
      await members(); b.thread_id = tid;
      let r; try { r = await act(b); } catch (e) { if (e && e.code === 'not_a_member') { MEM.clear(); await openThread(SE); b.thread_id = tid; r = await act(b); } else throw e; }
      CN.item = item; cnClose(false); sig = ''; pull();
      wsSay(`已請 ${who.length} 位 AI 開會,${nameOf(sum)} 總結;回答和結論會回到這一串` + (r && r.item_made ? '(AIB 新開了一個「對話討論」項目來掛)' : ''));
    } catch (e) {
      const c = (e && e.code) || '', w = CN_WHY[c];
      // 還沒有自動掛項目的 aibd(r40w 3cbb5e9e2f 以前)item 必填:打開「掛在哪個項目」請人選
      if (c === 'invalid_request' && !b.item && /\bitem\b/.test(e.why || '')) { const adv = cnQ('[data-r40cnadv]'); if (adv && !adv.open) adv.open = true; cnMsg('這一版 AIB 開會要掛在一個項目上:在下面選一個再按「開始」', true); return; }
      cnMsg(c === 'invalid_request' ? w + (e.why || c) : w || (e && e.status === 404 && !c ? '這一版 AIB 還沒有遇事不決,要等更新' : '沒送出:' + (c || (e && e.message) || '連不上')), true);
      console.warn('r40 遇事不決:', c || (e && e.message));
    } finally { cnBusy = false; const g = cnQ('[data-r40cngo]'); if (g) g.disabled = false; }
  }
  /* 結論之後人要按的「照結論開工 / 再討論」(9ad07 q_38a128169fd9c4ae;18992 q_600090771954a322:dev_flow_council_review {council, choice you_ok | you_back, idem_key},只有本人頁;
     這個 act 只記下選擇,不動項目、不貼新貼文 ⇒ 畫面讀 council.state)。chat-group40 C34 在開會卡下面叫這支拿 HTML */
  const RV_WHY = { not_reviewing: '這場會還沒有結論,或已經停了,不用選', already_reviewed: '這場已經決定過了(可能是另一個分頁按的),畫面重讀一次', page_only: '只有這台親手配對的內建頁能選', invalid_request: '內容不對' };
  const EXIT = (x) => (x === 'next' ? '往下一步' : x === 'stop' ? '停下來' : /^back:/.test(x) ? '退回去改' : '');
  window.__r40Review = (m) => {
    const t = m && m.meeting; if (!t || !t.rv || !t.cid) return '';
    const c = cnE(t.cid);
    if (t.rv === 'ask') return `<div class="r40rv" data-r40rvbox="${c}"><span>AI 的結論出來了,你要怎麼做?</span><button type="button" data-r40rv="you_ok" data-r40rvc="${c}">照結論開工</button><button type="button" data-r40rv="you_back" data-r40rvc="${c}">再討論</button></div>`;
    if (t.rv === 'ok') return `<div class="r40rv done"><span>已決定:照結論開工${EXIT(t.exit) ? '(' + EXIT(t.exit) + ')' : ''}</span></div>`;
    return `<div class="r40rv done"><span>已決定:再討論</span><button type="button" data-r40rvagain="${c}">再問一次</button></div>`;
  };
  const RV_BUSY = new Set();
  const RV_OLD = new Set(), RV_SAID = {}; // RV_OLD:別的分頁已經決定過(串裡有那一則),這一頁手上的是舊的;RV_SAID:沒送出去的原因,寫在待決那張卡上
  // 待決(ws.js needView):等你決定的結論。bad = 有幾場現在讀不到
  window.__r40Reviews = () => { const L = Object.values(MT); return { list: L.filter((t) => t && t.cid && t.rv === 'ask' && !RV_OLD.has(t.cid)).map((t) => ({ cid: t.cid, title: t.title, summary: t.summary, since: t.since, meeting: t, err: RV_SAID[t.cid] || '' })), bad: L.filter((t) => t === false).length }; };
  async function rvGo(cid, choice) {
    if (RV_BUSY.has(cid)) return; RV_BUSY.add(cid); delete RV_SAID[cid];
    try {
      await act({ type: 'dev_flow_council_review', council: cid, choice, idem_key: 'r40rv-' + cid + '-' + choice });
      wsSay(choice === 'you_ok' ? '已決定:照結論開工' : '已決定:再討論;按「再問一次」可以重開一場');
    } catch (e) { const c = (e && e.code) || ''; if (c === 'already_reviewed') RV_OLD.add(cid); else RV_SAID[cid] = RV_WHY[c] || '沒送出:' + (c || (e && e.message) || '連不上'); wsSay(c === 'already_reviewed' ? '已經處理過了' : (RV_WHY[c] || '沒送出') + (RV_WHY[c] ? '' : ':' + (c || (e && e.message) || '連不上')), 'err'); }
    finally { RV_BUSY.delete(cid); delete MT[cid]; sig = ''; pull(); }
    if (typeof window.__needPoke === 'function') window.__needPoke();
  }
  document.addEventListener('click', (e) => {
    const b = e.target && e.target.closest && e.target.closest('[data-r40rv],[data-r40rvagain]'); if (!b) return;
    // chat-group40 也掛在 document 的捕獲階段:只 stopPropagation 擋不住它,鈕在泡泡(.gz-b)裡 ⇒ 它會把開會卡收成一行(r40x ee0be55819 真走看到)
    e.preventDefault(); e.stopImmediatePropagation();
    if (b.dataset.r40rv) { b.disabled = true; rvGo(b.dataset.r40rvc, b.dataset.r40rv); return; }
    const t = MT[b.dataset.r40rvagain]; cnOpen(t && t.q ? t.q : '遇事不決', 0);
  }, true);
  window.__r40Council = { open: cnOpen, go: cnGo, close: cnClose, st: CN };
  /* chat-group40 的 own() 叫這支:to = ['seat_<五碼>', …] */
  window.__say = (body, to) => {
    const c = (window.__compose && window.__compose.take()) || { re: '', imgs: [] };
    // 人貼的圖(GAP 第 8 列):先 media_put 存進 aibd,thread_send 帶 media:[id](只有內建頁能貼);重新整理後照 imgOf 從 aibd 讀回
    // r46:張數照 ws.js attMax()(aibd 的 capabilities.attach;舊 aibd = 4);超過的不丟,放回框裡、跳同一個小窗
    const all = c.imgs || [], most = typeof window.__attMax === 'function' ? window.__attMax() : 4, imgs = all.slice(0, most), rest = all.slice(most);
    if (rest.length) { for (const k of rest) if (window.__compose) window.__compose.add(k); }
    if (/遇事不決/.test(body || '')) { cnOpen(String(body || '').trim(), imgs.length); return; }
    const typed = String(body || '');
    if (!typed.trim() && imgs.length) body = IMG_ONLY;
    const r = c.re && PO.find((x) => x.id === c.re);
    if (!to.length && r && r.from_seat.startsWith('seat_')) to = [r.from_seat];
    const b = { type: 'thread_send', thread_id: tid, body, idem_key: 'r40-' + Date.now().toString(36) + Math.random().toString(36).slice(2, 6) };
    // 9ad07 12-15 M2:不 @ = 照 r40b chat-group40 說給在場全部的席,to 真的帶上每一席(不用 "all",免得帶到不在這一間的成員)
    const each = !to.length;
    if (each) to = SE.map((s) => 'seat_' + s.id);
    if (!to.length) { wsSay('還沒有開 AI,這句沒送', 'err'); return; }
    b.to = to.map((x) => full(code(x)));
    const who = each || to.length === SE.length ? `全部 ${SE.length} 位` : to.map((x) => '@' + nameOf(code(x))).join(' ');
    // 回覆某一句(18992 27552697be:thread_send 收 reply_to,只能是同一串的貼文,不叫醒人;叫醒照 to)。
    // 舊 aibd 回 400 field_not_allowed ⇒ 拿掉 reply_to 照送,提示列說引用還沒接上
    if (r) b.reply_to = r.id;
    let reNote = '';
    const send = () => { b.thread_id = tid; return act(b).catch((e) => { if (b.reply_to && e && e.code === 'field_not_allowed') { delete b.reply_to; reNote = ';引用那一句這一版還沒接上,只送了字'; return act(b); } throw e; }); };
    // 39ac5 12-16(9ad07,盤點 ❌ 6):圖存不進去 / aibd 不收這幾張圖 ⇒ 字照送,提示列明說圖沒送出;只有圖、沒有字 ⇒ 整句沒送,照實說
    let imgNote = '';
    // 圖沒送出的原因寫白話,代號只留在 console(9ad07 12-19);沒有代號的中文句子(putImgs 自己寫的)照原樣
    const IMG_WHY = { too_large: '一張最多 12 MB', image_too_large: '一張最多 12 MB', too_many_pixels: '圖的尺寸太大', not_a_picture: '不是看得懂的圖檔', type_mismatch: '不是看得懂的圖檔', media_not_found: 'AIB 找不到這張圖', page_only: '只有 AIB 自己的畫面能送圖', media_page_only: '只有 AIB 自己的畫面能送圖' };
    const imgWhy = (e) => { const c = String((e && e.code) || ''), m = String((e && e.message) || ''); return Object.prototype.hasOwnProperty.call(IMG_WHY, c) ? IMG_WHY[c] : !c && e && !e.status && /[\u4e00-\u9fff]/.test(m) ? m : !c && !(e && e.status) ? '沒連上 AIB' : 'AIB 沒收下'; };
    const noImg = (e) => { if (body !== IMG_ONLY) { console.warn('r40 圖沒送出:', (e && (e.code || e.message)) || ''); imgNote = ';圖沒送出(' + imgWhy(e) + '),只送了字;圖還在輸入框'; putBack(); } if (body === IMG_ONLY) throw e; delete b.media; };
    const putBack = (re, noPics) => { const C = window.__compose, L = noPics ? [] : imgs; if (!C) return; if (C.back) C.back(re || '', L); else for (const k of L) C.add(k); }; // re:整句沒送才帶(字已送出的,回覆也送出了)
    const textBack = () => { if (typed.trim() && window.__sharedBack) window.__sharedBack(typed); };
    const tooMany = (e) => !!e && e.code === 'too_many_attachments';
    members().then(() => (imgs.length ? putImgs(imgs).then((ids) => { b.media = ids; }, noImg) : null))
      .then(() => send().catch((e) => { if (tooMany(e)) throw e; if (e && e.code === 'to_not_a_member') { MEM.clear(); return openThread(SE).then(send); } if (b.media && body !== IMG_ONLY && e && (e.status === 400 || e.status === 403 || /media|picture|attach/.test(String(e.code || '')))) { noImg(e); return send(); } throw e; }))
      .then(() => { sig = ''; pull(); wsSay('已送給' + who + ';回答會回到這裡' + reNote + imgNote, reNote || imgNote ? 'err' : ''); if (rest.length && !imgNote && typeof window.__attOver === 'function') window.__attOver(rest.length, imgs.length); }, (e) => {
        // aibd 說超過張數(別的分頁把上限調低,這一頁的數字是舊的;afb95 L1)⇒ 整句沒送:換成它說的數字,圖和字都放回輸入框,跳同一個小窗
        if (tooMany(e)) {
          const mx = e.body && Number.isInteger(e.body.max) ? e.body.max : 0; if (mx && window.__attSet) window.__attSet(mx);
          textBack(); putBack(c.re);
          if (typeof window.__attOver === 'function') window.__attOver(0); wsSay('沒送出:附件超過一次的上限;字和圖都放回共同對話的輸入框了', 'err'); return;
        }
        if (body === IMG_ONLY && imgs.length && !(e && e.code === 'too_many')) { console.warn('r40 圖沒送出:', (e && (e.code || e.message)) || ''); if (c.re && window.__compose && window.__compose.back) window.__compose.back(c.re, []); for (const k of imgs) if (window.__compose) window.__compose.add(k); wsSay('沒送出:圖送不進去(' + imgWhy(e) + '),圖還放著,可以再送一次', 'err'); return; } putBack(c.re, !!imgNote); textBack(); say(); wsSay(e && e.code === 'too_many' ? `沒送出:共同對話一間最多 ${ROOM_MAX} 位 AI,這一間開了 ${known(SE).length} 位;先關掉幾位再送` : '沒送出:' + (e.code || e.message || e), 'err'); console.warn('r40 送出:', e.code || e.message); });
  };

  /* 共同對話的 📸(39ac5 12-16,9ad07:盤點 ❌ 6,原本只塞一個 'shot' 字串、送出時整句沒了):
     跟單席對話同一條路(ws.js ctShot):aibd 有 screen_capture ⇒ 叫 aib-capture 在螢幕上拖框選,回來的 media_id 已經存在 aibd,
     放進要送的圖;沒有 ⇒ 瀏覽器自己的分享螢幕(getDisplayMedia)截一張;都沒有 ⇒ 說怎麼用系統截圖貼上。標註窗是單席才有的,這裡不開 */
  const SHOT_ID = /^[A-Za-z0-9_-]{6,80}$/;
  const SHOT_WORD = { capture_busy: '上一張還在截,截完再按', screen_permission_needed: '截圖要先在系統設定打開 AIB 的「螢幕錄製」權限', aibd_has_screen_permission: '截圖要先在系統設定打開 AIB 的「螢幕錄製」權限' };
  const SHOT_SELF = '改用 ⌘⇧4(Mac)或 Win+Shift+S(Windows)截好,在輸入框貼上';
  let shooting = false, capOk = null;
  const canShot = async () => { if (capOk === null) { try { const v = await api('GET', '/api/v1/version'), a = v && v.capabilities && v.capabilities.acts; capOk = Array.isArray(a) ? a.includes('screen_capture') : false; } catch (e) { return false; } } return capOk; };
  const shotPut = (id, u) => { IMG[id] = u; if (window.__compose) window.__compose.add(id); }; // 9ad07 r40w:不存瀏覽器(r40_media_read;對話頁不寫瀏覽器儲存),圖本來就在 aibd
  window.__r40Shot = async () => {
    if (shooting) return; shooting = true;
    try {
      if (await canShot()) {
        wsSay('📸 在螢幕上拖框選一塊(按空白鍵改選視窗、Esc 取消)');
        const r = await act({ type: 'screen_capture' });
        if (r && r.result === 'capture_cancelled') { wsSay('已取消截圖'); return; }
        if (!r || !r.media_id || !SHOT_ID.test(String(r.media_id)) || typeof r.data_base64 !== 'string' || !/^iVBORw0KGgo[A-Za-z0-9+/]*={0,2}$/.test(r.data_base64)) throw new Error('AIB 沒回圖');
        shotPut(String(r.media_id), 'data:image/png;base64,' + r.data_base64); wsSay('截圖放進來了,送出時一起送');
        return;
      }
      if (!(navigator.mediaDevices && navigator.mediaDevices.getDisplayMedia)) { wsSay('這裡還不能直接截圖:' + SHOT_SELF, 'err'); return; }
      let st = null;
      try {
        st = await navigator.mediaDevices.getDisplayMedia({ video: true, audio: false });
        const v = document.createElement('video'); v.srcObject = st; v.muted = true; await v.play();
        await new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok)));
        const c = document.createElement('canvas'); c.width = v.videoWidth || 1280; c.height = v.videoHeight || 720; c.getContext('2d').drawImage(v, 0, 0, c.width, c.height);
        if (window.__compose) window.__compose.add(c.toDataURL('image/png')); wsSay('截圖放進來了,送出時一起送');
      } catch (e) { wsSay(e && e.name === 'NotAllowedError' ? '已取消截圖' : '截圖沒成功:' + SHOT_SELF, e && e.name === 'NotAllowedError' ? '' : 'err'); }
      finally { if (st) for (const t of st.getTracks()) t.stop(); }
    } catch (e) { const c = (e && (e.code || e.reason)) || ''; wsSay(SHOT_WORD[c] || '截圖沒成功(' + (c || (e && e.message) || '不明') + '):' + SHOT_SELF, 'err'); }
    finally { shooting = false; }
  };

  /* 正在打字:GET /api/v1/usage 每列有 turn_started_at(回合中 = 時間,結束 = null;ws.js turnOf 也以它為準)。
     每席取最新一場;chat-group40 C15 只畫這裡有的席。讀不到(舊 aibd)⇒ null,退回 /now */
  window.__turn = {};
  async function turns() {
    try {
      const u = await api('GET', '/api/v1/usage'), last = {}, T = {};
      for (const r of (u && u.usage) || []) { const c = code(r.seat_id); if (!last[c] || String(r.at) > String(last[c].at)) last[c] = r; }
      for (const [c, r] of Object.entries(last)) if (r.turn_started_at) T[c] = Date.parse(r.turn_started_at) || Date.now();
      window.__turn = T;
      if (window.__actTurn && window.__act) window.__actTurn(window.__act); // 狀態不等 15 秒那一輪 /now(chat-boot.js)
    } catch (e) { if (e && (e.status === 404 || e.status === 405)) window.__turn = null; }
  }
  turns(); setInterval(turns, 3000);

  /* ---------- @ 選單的鍵盤與多選(Andy 12-15 原話:「@預設選 全部,應該可以用 上/下/左/右 選要對話的 ai,shift按住加上下左右、
     或點選可多選、或取消選取多ai,enter 後就將選中的回對話,準備送出接下來要打的對話」)----------
     格子 = #atpop 裡看得到的 [data-gzall](r40b 的「@全部」)和 [data-at](ws.js 的席);'all' = 全部。
     打開時選「全部」;方向鍵照畫面上的位置移一格(選取跟著走);Shift + 方向鍵 = 經過的那格加進 / 拿出選取;點一下 = 加進 / 拿出;
     選了任何一位就不再是「全部」,全部拿掉就回到「全部」;Enter 把選的補成「@名字 」;Esc 關、不補 */
  const AS = { open: false, sel: new Set(), cur: '' };
  const atBox = () => { const p = document.getElementById('atpop'); return p && !p.hidden && p.offsetParent !== null ? p : null; };
  const keyOf = (x) => (x.dataset.gzall || x.dataset.at === 'all' ? 'all' : x.dataset.at);
  const cells = (p) => [...p.children].filter((x) => (x.dataset.gzall || x.dataset.at) && !x.hidden && getComputedStyle(x).display !== 'none');
  function atFix(p) {
    const C = cells(p), K = C.map(keyOf);
    if (!AS.open) { AS.open = true; AS.sel = new Set([K.includes('all') ? 'all' : K[0]].filter(Boolean)); AS.cur = [...AS.sel][0] || ''; }
    for (const k of [...AS.sel]) if (!K.includes(k)) AS.sel.delete(k);
    if (!AS.sel.size && K.length) AS.sel.add(K.includes('all') ? 'all' : K[0]);
    if (!K.includes(AS.cur)) AS.cur = [...AS.sel][0] || K[0] || '';
    for (const x of C) { const k = keyOf(x); x.classList.toggle('atsel', AS.sel.has(k)); x.classList.toggle('atcur', k === AS.cur); x.setAttribute('aria-selected', AS.sel.has(k) ? 'true' : 'false'); }
    p.setAttribute('role', 'listbox'); p.setAttribute('aria-multiselectable', 'true');
    return C;
  }
  function atToggle(k) {
    if (k === 'all') AS.sel = new Set(['all']);
    else { AS.sel.delete('all'); AS.sel.has(k) ? AS.sel.delete(k) : AS.sel.add(k); if (!AS.sel.size) AS.sel.add('all'); }
  }
  // 照畫面位置找下一格:左右 = 同一列最近的;上下 = 上一列 / 下一列裡橫向最近的
  function atMove(C, dir) {
    const R = (x) => x.getBoundingClientRect(), cur = C.find((x) => keyOf(x) === AS.cur) || C[0]; if (!cur) return null;
    const a = R(cur), cx = (r) => r.left + r.width / 2, cy = (r) => r.top + r.height / 2, row = (r) => Math.abs(cy(r) - cy(a)) < a.height / 2;
    let L = C.filter((x) => x !== cur).map((x) => [x, R(x)]);
    if (dir === 'ArrowLeft') L = L.filter(([, r]) => row(r) && cx(r) < cx(a)).sort((p, q) => cx(q[1]) - cx(p[1]));
    else if (dir === 'ArrowRight') L = L.filter(([, r]) => row(r) && cx(r) > cx(a)).sort((p, q) => cx(p[1]) - cx(q[1]));
    else {
      const up = dir === 'ArrowUp', M = L.filter(([, r]) => (up ? cy(r) < cy(a) - a.height / 2 : cy(r) > cy(a) + a.height / 2));
      if (!M.length) return null;
      const y = up ? Math.max(...M.map(([, r]) => cy(r))) : Math.min(...M.map(([, r]) => cy(r)));
      L = M.filter(([, r]) => Math.abs(cy(r) - y) < a.height / 2).sort((p, q) => Math.abs(cx(p[1]) - cx(a)) - Math.abs(cx(q[1]) - cx(a)));
    }
    return L.length ? L[0][0] : null;
  }
  function atCommit(p) {
    const i = document.getElementById('inp'); if (!i) return;
    const K = cells(p).map(keyOf).filter((k) => AS.sel.has(k));
    const words = K.map((k) => (k === 'all' ? '全部' : (window.__atWord ? window.__atWord(k) : k)));
    const c = i.selectionStart == null ? i.value.length : i.selectionStart, head = i.value.slice(0, c).replace(/[@＠][^\s@＠]*$/, ''), tail = i.value.slice(c);
    const put = (head && !/\s$/.test(head) ? head + ' ' : head) + words.map((w) => '@' + w).join(' ') + ' ';
    i.value = put + tail; i.setSelectionRange(put.length, put.length);
    AS.open = false; i.dispatchEvent(new Event('input', { bubbles: true }));
    if (window.__atClose) window.__atClose();
    i.focus();
  }
  addEventListener('keydown', (e) => {
    if (!e.target || e.target.id !== 'inp' || e.isComposing || e.keyCode === 229) return;
    const p = atBox(); if (!p) { AS.open = false; return; }
    const C = atFix(p); if (!C.length) return;
    if (/^Arrow(Up|Down|Left|Right)$/.test(e.key) && !e.altKey && !e.metaKey && !e.ctrlKey) {
      e.preventDefault(); e.stopPropagation();
      const n = atMove(C, e.key); if (!n) return;
      const k = keyOf(n); AS.cur = k;
      if (e.shiftKey) atToggle(k); else AS.sel = new Set([k]);
      atFix(p); n.scrollIntoView && n.scrollIntoView({ block: 'nearest' });
    } else if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); e.stopPropagation(); atCommit(p); }
    else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); AS.open = false; if (window.__atClose) window.__atClose(); }
  }, true);
  // 點一下 = 加進 / 拿出選取(不直接補字;Enter 才補)。比 ws.js 和 r40b 的點選都早接到,別的不再處理這一下
  const atCell = (e) => { const p = atBox(), x = p && e.target && e.target.closest && e.target.closest('#atpop [data-gzall], #atpop [data-at]'); return x && p.contains(x) ? x : null; };
  // aeb5c f2f1f4d1e L:選取在 click 做(真滑鼠、el.click()、只送 click 的都一樣);按下那一刻只擋掉(焦點留在輸入框)
  for (const t of ['pointerdown', 'mousedown', 'pointerup', 'mouseup']) addEventListener(t, (e) => { if (atCell(e)) { e.preventDefault(); e.stopPropagation(); } }, true);
  addEventListener('click', (e) => { const x = atCell(e); if (!x) return; e.preventDefault(); e.stopPropagation(); const p = atBox(); atFix(p); const k = keyOf(x); AS.cur = k; atToggle(k); atFix(p); const i = document.getElementById('inp'); if (i) i.focus(); }, true);
  // 選單打開、打字過濾、ws.js 重畫選單、r40b 補上「@全部」之後:重畫選取(一個畫格最多一次)
  let atRaf = 0;
  // 效能(9ad07 12-15 page-perf):整頁的 MutationObserver 只在選單開著時掛,關了就拿掉(ws.js 一直重畫時不陪著跑)
  let atObs = null;
  const atWatch = (on) => { if (on && !atObs) { atObs = new MutationObserver(atMut); atObs.observe(document.documentElement, { childList: true, subtree: true, attributes: true, attributeFilter: ['hidden', 'style'] }); } else if (!on && atObs) { atObs.disconnect(); atObs = null; } };
  const atRepaint = () => { if (atRaf) return; atRaf = requestAnimationFrame(() => { atRaf = 0; const p = atBox(); if (p) atFix(p); else AS.open = false; atWatch(AS.open); }); };
  // 這一次輸入後游標前不是「@字」⇒ 選單算關過,下一次打 @ 重新從「全部」開始(就算同一個畫格內關了又開)
  addEventListener('input', (e) => { const i = e.target; if (!i || i.id !== 'inp') return; if (!/(^|\s)[@＠][^\s@＠]*$/.test(i.value.slice(0, i.selectionStart == null ? i.value.length : i.selectionStart))) AS.open = false; atRepaint(); }, true);
  function atMut(L) { if (L.some((m) => (m.target.id === 'atpop' || (m.target.closest && m.target.closest('#atpop')) || [...m.addedNodes].some((n) => n.id === 'atpop' || (n.querySelector && n.querySelector('#atpop')))) && !(m.type === 'attributes' && m.attributeName === 'class'))) atRepaint(); }

  /* ---------- 框線曲線:真的量測(Andy 12-15 實測 r40r:展開的曲線不會動、只有一筆)----------
     chat-gauge13 一載入就抓住 window.__RES,所以這裡先放一個物件、之後只改內容。live = true ⇒ gauge 照真的時間取點(C26),不重播。
     看得到這一頁時每 10 秒讀一次 GET /api/v1/host(記憶體、空間)與 /api/v1/budget 的溫度(001c4;沒有這支 = 404 就不再問);
     點 = [秒, 值],留最近 11 分鐘,存在 sessionStorage(重新整理不會從頭量)。aibd 沒有歷史:從這一頁打開才開始量。
     CPU(18992 709f361cbb,9ad07 12-15):/api/v1/host 的 cpu {used_pct 整台 0–100、top [{name, pid, pct}] 前 5 名};aibd 開後第一次問 used_pct 是 null(下一次才有)
     ⇒ 有 cpu 欄位就記 RES.cpuOn(小工具列那一格先寫「—」),有數字才加點;top 給 10 分鐘面板的「最吃 CPU 的」。舊 aibd 沒有 cpu 欄位 = 那一格不出現。
     chat-gauge13 只在整張重畫(all)時才幫「之前沒有點」的那格開曲線 ⇒ 某一格第一次有點時請外框送 {res} 讓它重畫一次(r40-data 轉)。 */
  const RES_KEEP = 660, RES_KEY = 'aib.r40.res';
  const RES = window.__RES = { live: true, span: 600, at: '—', to: '—', cpu: [], temp: [], mem: [], disk: [], topc: [[0, []]], topm: [[0, []]] };
  const hmOfS = (t) => { const d = new Date(t * 1000); return `${d.getHours()}:${String(d.getMinutes()).padStart(2, '0')}`; };
  try { const o = JSON.parse(sessionStorage.getItem(RES_KEY) || 'null'); const cut = Date.now() / 1000 - RES_KEEP; if (o && typeof o === 'object') for (const k of ['mem', 'disk', 'temp', 'cpu']) if (Array.isArray(o[k])) RES[k] = o[k].filter((x) => Array.isArray(x) && x[0] > cut && x.slice(1).every((v) => typeof v === 'number')); } catch (e) { /* 讀不到就從現在量 */ }
  const resMark = () => { const f = RES.mem[0] || RES.disk[0] || RES.temp[0]; RES.at = f ? hmOfS(f[0]) : '—'; RES.to = hmOfS(Date.now() / 1000); };
  resMark();
  const resPush = (k, pt) => { const L = RES[k], cut = pt[0] - RES_KEEP; L.push(pt); while (L.length && L[0][0] < cut) L.shift(); };
  let budgetOk = true, thermOk = true, hostBusy = false;
  // force = 空間面板的「現在重量」/ 打開面板(看不到頁面也量這一次);量完發 r40res,面板只換標題那一行(b58db 12-17 r45,Andy 21:50「何時會重新偵測」)
  async function host(force) {
    if ((document.hidden && !force) || hostBusy) return false;
    hostBusy = true;
    const t = Math.round(Date.now() / 1000), was = RES.cpu.length + ':' + RES.mem.length + ':' + RES.disk.length + ':' + RES.temp.length;
    try {
      const h = await api('GET', '/api/v1/host');
      if (h.cpu && typeof h.cpu === 'object') {
        RES.cpuOn = true; const v = h.cpu.used_pct == null ? NaN : Number(h.cpu.used_pct);
        if (Number.isFinite(v)) resPush('cpu', [t, Math.round(Math.min(100, Math.max(0, v)) * 10) / 10]);
        const top = (Array.isArray(h.cpu.top) ? h.cpu.top : []).filter((x) => x && x.name && Number.isFinite(Number(x.pct))).slice(0, 5).map((x) => [String(x.name), Math.round(Number(x.pct) * 10) / 10]);
        RES.topc = [[t, top]];
      } else RES.cpuOn = false;
      if (h.memory && h.memory.total_bytes) resPush('mem', [t, Math.round((1 - h.memory.available_bytes / h.memory.total_bytes) * 1000) / 10]);
      if (h.disk && h.disk.total_bytes) resPush('disk', [t, Math.round(h.disk.available_bytes / 1e8) / 10, Math.round(h.disk.total_bytes / 1e9)]);
    } catch (e) { /* 下一輪再試 */ }
    if (budgetOk) {
      try { const b = await api('GET', '/api/v1/budget'), x = b && b.temp, c = x && x.cpu_c; if (typeof c === 'number' && x.level !== 'unmeasured') { resPush('temp', [t, c]); RES.tempLv = String(x.level || ''); } else RES.tempLv = ''; }
      catch (e) { if (e && (e.status === 404 || /404|not_found/.test(String(e.code || '')))) budgetOk = false; }
    }
    // 溫度(Andy 12-15「熱度與溫度是同一個,之前為什麼能測」,9ad07):/api/v1/budget 從沒做出來 ⇒ 沒有它就讀 /api/v1/thermal(正式 aibd 就有,舊頁的「溫度」):
    //   guard.last {level ok / warn / hot / crit / unknown, avg, max}(°C;thermal.rs);unknown 或沒有 guard(Windows / Linux、沒感測器)= 不加點,那一格不出現
    if (!budgetOk && thermOk) {
      try { const th = await api('GET', '/api/v1/thermal'), L = th && th.guard && th.guard.last, lv = L ? String(L.level || '') : '';
        if (L && typeof L.avg === 'number' && Number.isFinite(L.avg) && lv && lv !== 'unknown') { resPush('temp', [t, Math.round(L.avg * 10) / 10]); RES.tempLv = lv; } else RES.tempLv = ''; }
      catch (e) { if (e && (e.status === 404 || /404|not_found/.test(String(e.code || '')))) thermOk = false; }
    }
    if (window.__gauge && was.split(':').some((n, i) => n === '0' && RES[['cpu', 'mem', 'disk', 'temp'][i]].length)) parent.postMessage({ r40resfill: 1 }, location.origin);
    resMark();
    try { sessionStorage.setItem(RES_KEY, JSON.stringify({ mem: RES.mem, disk: RES.disk, temp: RES.temp, cpu: RES.cpu })); } catch (e) { /* 存不了:這一頁照樣量 */ }
    hostBusy = false;
    try { window.dispatchEvent(new CustomEvent('r40res')); } catch (e) { /* 舊瀏覽器：面板等下次打開再讀 */ }
    return true;
  }
  window.__r40ResNow = () => host(true);
  host(); setInterval(host, 10000);
  document.addEventListener('visibilitychange', () => { if (!document.hidden) host(); });

  /* ---------- 外框送來的 ---------- */
  function add(s) {
    if (!s || SE.some((x) => x.id === s.id)) return;
    SE.push(s);
    // 新的席也要是共同對話的成員才能被 @(reuse 會補上缺的成員)
    if (tid) openThread(SE).catch((e) => console.warn('r40 補成員:', e.code || e.message));
    if (window.__grp) window.__grp.changed();
    if (window.__dlg && window.__dlg.place) window.__dlg.place();
    if (typeof window.__wsWhereBack === 'function') window.__wsWhereBack(); // r45 M3:換版前停的那一席剛進來 ⇒ 現在才換過去
  }
  addEventListener('message', (e) => {
    if (e.source !== parent || e.origin !== location.origin || !e.data) return;
    if (e.data.add) add(e.data.add);
    if (e.data.nm) { const q = e.data.nm, x = SE.find((v) => v.id === q.id); if (x) { x.n = q.n; if (window.__grp) window.__grp.changed(); } }
    if ('at' in e.data && window.__dlg) window.__dlg.go(e.data.at);
    // 語系(9ad07 12-17 r41;R22):外框換語系 / 開頁回的 {lg:[代碼,名稱,簡稱]} ⇒ 這一框的 <html lang> 跟著換(流程框由 meet40 轉過去)
    // 換了才重畫 ws.js 那一層(待決卡的鈕字照 <html lang>,39ac5 12-17 真 build 實走:不叫的話要等約 40 秒)
    if (Array.isArray(e.data.lg)) { const c = String(e.data.lg[0] || ''), v = /^[a-z]{2,3}(-[A-Za-z]{2,4})?$/.test(c) ? c : 'zh-TW'; if (document.documentElement.lang !== v) { document.documentElement.lang = v; if (typeof window.__wsRender === 'function') window.__wsRender(); } }
  });
  const sync = () => { let L = []; try { L = parent.R40_OPEN ? parent.R40_OPEN() : []; } catch (e) { return; } L.forEach(add); };

  // 效能(9ad07 12-15 page-perf):aibd 的 thread GET 只有往前翻的 cursor、沒有 since(一次最多 PAGE_MAX 100 則),
  // 所以改成「有新貼文才讀」:ws.js 在 r40 框裡收到 SSE thread.posted 就叫 __r40Poke(合併 300ms;12-16 起只拿新的,見 readNew);
  // 已讀、送達的變化沒有事件,另外 8 秒補讀一次最新那一頁(背景分頁 30 秒)
  let pokeT = 0;
  window.__r40Poke = () => { if (pokeT) return; pokeT = setTimeout(() => { pokeT = 0; pull('new'); }, 300); }; // 有新貼文:只拿新的(thread_after)
  const loop = () => { sync(); pull(); setTimeout(loop, document.hidden ? 30000 : 8000); };
  setTimeout(loop, 300);
  // 對話框頭像左下的算力來源小標(外框 r40-src.js 畫的):點它在捕獲階段交給外框開選來源的窗，頭像的單擊 / 雙擊照舊
  const srcClick = (e) => { try { if (parent.r40src) parent.r40src.onClick(e); } catch (x) { /* 外框還沒載好 */ } };
  for (const k of ['click', 'dblclick', 'pointerdown', 'mousedown']) addEventListener(k, srcClick, true);
})();
