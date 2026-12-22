// AI 開發流程:從談話到草稿(dev-flow.html 打開一個專案後的「討論」;乙段 4.1 做法 r3,規定 R14、R15、R22、R23、R24、R32)。
// 規矩:
//   1. 只用 /api/v1:讀 GET /api/v1/dev-flow/projects/{id}/talk(討論、整理、草稿)和 GET /api/v1/threads/{id}(談話本身);
//      寫 POST /api/v1/act:dev_flow_talk_open、thread_send、dev_flow_point_put、dev_flow_collector_set、dev_flow_draft_make、
//      dev_flow_draft_confirm(crates/aibd/docs/dev-flow-api.md)。
//   2. 不輪詢(R15):不自己接事件串流,只聽 dev-flow.js 轉來的每一塊(document 的 'dfw:event');有 thread.posted、
//      dev_flow.point.put(收整理寫了一條)、dev_flow.draft.made、dev_flow.draft.locked 才重讀;打開專案('dfw:open')、回到前景時讀一次;藏起來不讀不畫。
//   3. 談話、整理、草稿裡的字都是人或 AI 的字:一律 textContent,不用 HTML 字串。
//   4. 每按一次新鑰匙;連不上之後同一件事再按,送同一把(不會做兩次)。
//   5. 確認草稿要本人指紋(R24):202 帶單,等 owner.answer 那一塊(不計時、不輪詢),approved 才帶單用同一把鑰匙重送。
//   6. 草稿的「內容」欄標明是 AI 整理的,「誰說的」只指「你的原話」那一格(afb95 r1 L1)。
//   7. 畫面不出現內部名字(R23);字四語(R22),語系同工作區(aib.ws.lang),四語同 docs/i18n/GLOSSARY-aib2.json 的 ui.devflow.talk.*。
'use strict';
(() => {
  const KEY = 'aib.page_credential'; // 同 dev-flow.js:配對交換頁存在這個分頁的 sessionStorage
  const OWNER_ANSWER = 'owner.answer';
  const EV_READ = ['thread.posted', 'dev_flow.point.put', 'dev_flow.draft.made', 'dev_flow.draft.locked'];
  const W_ALL = {
    'zh-TW': { head: "討論", none: "這個專案還沒有討論。勾要一起談的 AI,第一位負責收整理。", no_ai: "沒有開著的 AI。先到工作區開一位。", go: "開始討論", say_lab: "說一句", say_go: "送出", you: "你", sys: "AIB", points: "整理", points_empty: "還沒有整理。", collector: "收整理:{who}", collector_set: "改由這位收整理", decided: "已定", open: "還沒定", not_this: "這一版不做", ai_suggest: "AI 建議", ai_agreed: "AI 建議 · 你同意", ai_collected: "AI 收的，點了看原話", mine: "你寫的", agree: "同意", mine_lab: "加一條已定的(你自己寫)", mine_go: "加入", earlier: "改過 {n} 次", hidden: "(看不到原話)", make: "整理成草稿", version: "草稿第 {v} 版", open_left: "還有 {n} 件沒定", confirm: "確認草稿", confirmed: "已確認", th_item: "項目(AI 整理)", th_text: "內容(AI 整理)", th_words: "你的原話", th_who: "誰說的", th_at: "時間", who_you: "你", who_ai: "AI", finger: "請在跳出的確認窗按指紋。", denied: "沒有確認，草稿沒鎖。", nowin: "這台電腦叫不出確認窗，不能確認草稿。", changed: "草稿變了，請看新的一版再確認。", locked: "這一版已經確認過了。", e_read: "讀不到討論,稍後回到這一頁再看。", e_act: "沒做成，再按一次。", e_net: "連不上，再按一次(同一件事不會做兩次)。", e_page: "這個頁面不能做這件事，請用 AIB 內建的頁面。", e_member: "這位不在這個討論裡。", e_stale: "別處先改了，已重讀。", e_text: "字數要在 1 到 2000 之間。", only_talk: "只能一起談，不能收整理", go_mine: "不用 AI 收，我自己記整理", by_you: "整理由你自己記", pick_one: "先勾至少一位要一起談的 AI。", e_collect: "勾的這幾位都不能收整理，所以還沒開始。多勾一位能收的，或按「不用 AI 收，我自己記整理」。", none_can: "開著的 AI 都不能收整理。先到工作區開一位權限是「沙盒開發」的，或按「不用 AI 收，我自己記整理」。", doing: "送出了，稍等一下…" },
    'en': { head: "Talk", none: "This project has no talk yet. Tick the AIs to talk with; the first one collects the points.", no_ai: "No AI is open. Open one in the workspace first.", go: "Start the talk", say_lab: "Say something", say_go: "Send", you: "You", sys: "AIB", points: "Points", points_empty: "No points yet.", collector: "Collecting: {who}", collector_set: "Let this one collect", decided: "Settled", open: "Not settled", not_this: "Not in this version", ai_suggest: "AI suggests", ai_agreed: "AI suggests · you agreed", ai_collected: "Collected by an AI; click to see the words", mine: "Written by you", agree: "Agree", mine_lab: "Add a settled point (in your words)", mine_go: "Add", earlier: "Changed {n} times", hidden: "(words not shown)", make: "Make a draft", version: "Draft, version {v}", open_left: "{n} not settled yet", confirm: "Confirm the draft", confirmed: "Confirmed", th_item: "Item (written by the AI)", th_text: "Content (written by the AI)", th_words: "Your words", th_who: "Who said it", th_at: "Time", who_you: "You", who_ai: "AI", finger: "Confirm with your fingerprint in the window that opened.", denied: "Not confirmed; the draft is not locked.", nowin: "This computer cannot show the confirm window, so the draft cannot be confirmed.", changed: "The draft changed; look at the new version and confirm again.", locked: "This version is confirmed already.", e_read: "The talk could not be read; come back to this page later.", e_act: "That did not go through; press again.", e_net: "Cannot connect; press again (it will not be done twice).", e_page: "This page cannot do that; use the page built into AIB.", e_member: "That AI is not in this talk.", e_stale: "It was changed elsewhere first; read again.", e_text: "Write 1 to 2000 characters.", only_talk: "Can talk, cannot collect the points", go_mine: "No AI collects; I write the points myself", by_you: "You write the points yourself", pick_one: "Tick at least one AI to talk with first.", e_collect: "None of the ones you ticked can collect the points, so nothing was started. Tick one that can, or press “No AI collects; I write the points myself”.", none_can: "No open AI can collect the points. Open one in “Sandbox dev” in the workspace first, or press “No AI collects; I write the points myself”.", doing: "Sent; one moment…" },
    'ja': { head: "話し合い", none: "このプロジェクトにはまだ話し合いがありません。一緒に話す AI を選んでください。最初の AI がまとめ係です。", no_ai: "開いている AI がありません。先にワークスペースで開いてください。", go: "話し合いを始める", say_lab: "ひとこと", say_go: "送信", you: "あなた", sys: "AIB", points: "まとめ", points_empty: "まとめはまだありません。", collector: "まとめ係:{who}", collector_set: "この AI をまとめ係にする", decided: "決定", open: "未決定", not_this: "この版ではやらない", ai_suggest: "AI の提案", ai_agreed: "AI の提案 · あなたが同意", ai_collected: "AI がまとめたもの。押すと元の言葉", mine: "あなたが書いた", agree: "同意する", mine_lab: "決定したことを追加(自分で書く)", mine_go: "追加", earlier: "{n} 回変更", hidden: "(元の言葉は表示されません)", make: "下書きにまとめる", version: "下書き 第 {v} 版", open_left: "まだ {n} 件が未決定", confirm: "下書きを確認", confirmed: "確認済み", th_item: "項目(AI がまとめたもの)", th_text: "内容(AI がまとめたもの)", th_words: "あなたの言葉", th_who: "誰の言葉", th_at: "時刻", who_you: "あなた", who_ai: "AI", finger: "開いた確認ウィンドウで指紋を押してください。", denied: "確認されなかったため、下書きはロックされていません。", nowin: "このコンピューターでは確認ウィンドウを出せないため、下書きを確認できません。", changed: "下書きが変わりました。新しい版を見てから確認してください。", locked: "この版は確認済みです。", e_read: "話し合いを読めませんでした。あとでこのページに戻ってください。", e_act: "できませんでした。もう一度押してください。", e_net: "接続できません。もう一度押してください(二重には行われません)。", e_page: "このページではできません。AIB に内蔵のページを使ってください。", e_member: "その AI はこの話し合いにいません。", e_stale: "別の場所で先に変更されました。読み直しました。", e_text: "1〜2000 文字で書いてください。", only_talk: "話せますが、まとめ係にはなれません", go_mine: "AI に任せず、自分でまとめを書く", by_you: "まとめは自分で書きます", pick_one: "先に、一緒に話す AI を 1 つ以上選んでください。", e_collect: "選んだ AI はどれもまとめ係になれないので、まだ始めていません。できる AI を選ぶか、「AI に任せず、自分でまとめを書く」を押してください。", none_can: "開いている AI はどれもまとめ係になれません。先にワークスペースで「サンドボックス開発」の AI を開くか、「AI に任せず、自分でまとめを書く」を押してください。", doing: "送りました。少しお待ちください…" },
    'ko': { head: "논의", none: "이 프로젝트에는 아직 논의가 없습니다. 함께 이야기할 AI를 고르세요. 첫 번째 AI가 정리를 맡습니다.", no_ai: "열려 있는 AI가 없습니다. 먼저 작업 공간에서 여세요.", go: "논의 시작", say_lab: "한마디", say_go: "보내기", you: "나", sys: "AIB", points: "정리", points_empty: "아직 정리가 없습니다.", collector: "정리 담당: {who}", collector_set: "이 AI가 정리 담당", decided: "확정", open: "미정", not_this: "이번 버전에서 안 함", ai_suggest: "AI 제안", ai_agreed: "AI 제안 · 동의함", ai_collected: "AI가 정리함. 누르면 원래 말", mine: "직접 씀", agree: "동의", mine_lab: "확정된 항목 추가(직접 쓰기)", mine_go: "추가", earlier: "{n}번 바뀜", hidden: "(원래 말은 보이지 않음)", make: "초안으로 정리", version: "초안 {v}판", open_left: "아직 {n}건 미정", confirm: "초안 확인", confirmed: "확인됨", th_item: "항목(AI가 정리함)", th_text: "내용(AI가 정리함)", th_words: "내가 한 말", th_who: "누가 말함", th_at: "시간", who_you: "나", who_ai: "AI", finger: "열린 확인 창에서 지문을 누르세요.", denied: "확인되지 않아 초안이 잠기지 않았습니다.", nowin: "이 컴퓨터에서는 확인 창을 띄울 수 없어 초안을 확인할 수 없습니다.", changed: "초안이 바뀌었습니다. 새 판을 보고 다시 확인하세요.", locked: "이 판은 이미 확인되었습니다.", e_read: "논의를 읽지 못했습니다. 나중에 이 페이지로 돌아오세요.", e_act: "되지 않았습니다. 다시 누르세요.", e_net: "연결할 수 없습니다. 다시 누르세요(두 번 처리되지 않습니다).", e_page: "이 페이지에서는 할 수 없습니다. AIB 내장 페이지를 쓰세요.", e_member: "그 AI는 이 논의에 없습니다.", e_stale: "다른 곳에서 먼저 바뀌어 다시 읽었습니다.", e_text: "1~2000자로 쓰세요.", only_talk: "대화만 가능, 정리는 맡을 수 없음", go_mine: "AI 없이 내가 직접 정리하기", by_you: "정리는 직접 적습니다", pick_one: "먼저 함께 이야기할 AI를 하나 이상 고르세요.", e_collect: "고른 AI 중 정리를 맡을 수 있는 AI가 없어 시작하지 않았습니다. 맡을 수 있는 AI를 고르거나 “AI 없이 내가 직접 정리하기”를 누르세요.", none_can: "열려 있는 AI 중 정리를 맡을 수 있는 AI가 없습니다. 먼저 작업 공간에서 “샌드박스 개발” 권한의 AI를 열거나 “AI 없이 내가 직접 정리하기”를 누르세요.", doing: "보냈습니다. 잠시만 기다리세요…" },
  };
  const lang = (() => { try { const v = localStorage.getItem('aib.ws.lang'); if (/^(zh-TW|en|ja|ko)$/.test(v)) return v; } catch (e) { /* 讀不到就看瀏覽器 */ } const l = String((navigator.languages && navigator.languages[0]) || navigator.language || '').toLowerCase(); return /^zh/.test(l) ? 'zh-TW' : /^ja/.test(l) ? 'ja' : /^ko/.test(l) ? 'ko' : /^en/.test(l) ? 'en' : 'zh-TW'; })();
  const W = W_ALL[lang];
  const $ = (id) => document.getElementById(id);
  const fill = (t, o) => String(t).replace(/\{(\w+)\}/g, (m, k) => (k in o ? String(o[k]) : m));
  const fmtAt = (s) => { const d = new Date(String(s || '')); if (!s || isNaN(d)) return ''; try { return d.toLocaleString(lang, { dateStyle: 'medium', timeStyle: 'short' }); } catch (e) { return d.toLocaleString(); } };
  const newKey = () => {
    if (crypto.randomUUID) return crypto.randomUUID();
    const b = new Uint8Array(16); crypto.getRandomValues(b);
    return Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');
  };
  function el(tag, cls, text) { const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e; }
  function btn(text, fn, cls) { const b = el('button', 'k' + (cls ? ' ' + cls : ''), text); b.type = 'button'; b.addEventListener('click', fn); return b; }
  function token() { try { return sessionStorage.getItem(KEY) || ''; } catch (e) { return ''; } }
  async function call(method, path, body) {
    const t = token();
    if (!t) return { ok: false, status: 401, code: 'no_credential', message: '', body: {} };
    const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
    const h = tabH({ Accept: 'application/json', Authorization: 'Bearer ' + t });
    const init = { method, headers: h, cache: 'no-store', credentials: 'omit' };
    if (body !== undefined) { h['Content-Type'] = 'application/json'; init.body = JSON.stringify(body); }
    let r;
    try { r = await fetch(path, init); } catch (e) { return { ok: false, status: 0, code: 'offline', message: '', body: {} }; }
    let j = null;
    try { j = await r.json(); } catch (e) { j = null; }
    const o = j && typeof j === 'object' ? j : {};
    return { ok: r.ok, status: r.status, code: typeof o.code === 'string' ? o.code : '', body: o };
  }

  // 一個打開的專案的討論
  const T = { id: '', got: null, posts: [], members: [], names: {}, busy: false, again: false, pending: null, acting: false, wait: null, lit: '' };
  function say(text, good) { const m = $('dfTalkMsg'); m.textContent = text; m.className = 'dfmsg' + (good ? ' ok' : ''); m.hidden = !text; }
  // 人或 AI 的字:字串照寫;AIB 只給長度和雜湊的({len, sha256})寫「看不到原話」
  const words = (v) => (typeof v === 'string' ? v : v == null ? '' : W.hidden);
  const seatOf = (k) => String(k || '').replace(/^seat:/, '');
  const nameOf = (k) => T.names[seatOf(k)] || W.who_ai;
  function sender(p) {
    if (p.sender_kind === 'human') return W.you;
    if (p.sender_kind === 'system') return W.sys;
    return nameOf(p.from_seat);
  }

  async function readNames() {
    const r = await call('GET', '/api/v1/seats');
    const list = r.ok && Array.isArray(r.body.seats) ? r.body.seats : [];
    T.names = {};
    for (const s of list) if (s && typeof s.seat_id === 'string') T.names[s.seat_id] = window.dfSeat(s, true) || W.who_ai;
    return list.filter((s) => s && typeof s.seat_id === 'string' && s.state !== 'archived');
  }
  async function load() {
    if (document.hidden || !T.id) return; // 藏起來不讀不畫
    if (T.busy) { T.again = true; return; }
    T.busy = true;
    try {
      const r = await call('GET', '/api/v1/dev-flow/projects/' + encodeURIComponent(T.id) + '/talk');
      if (!r.ok || !r.body || !Array.isArray(r.body.points)) { say(W.e_read); return; }
      const seats = await readNames();
      T.got = r.body; T.posts = []; T.members = [];
      if (r.body.talk) {
        const t = await call('GET', '/api/v1/threads/' + encodeURIComponent(r.body.talk.thread_id));
        T.posts = t.ok && Array.isArray(t.body.posts) ? t.body.posts.slice().sort((a, b) => String(a.created).localeCompare(String(b.created))) : [];
        T.members = t.ok && Array.isArray(t.body.members) ? t.body.members.filter((m) => m && /^seat:/.test(String(m.seat))).map((m) => seatOf(m.seat)) : [];
      }
      draw(seats);
    } finally {
      T.busy = false;
      if (T.again) { T.again = false; load(); }
    }
  }

  // 一次動作:每次新鑰匙;連不上之後同一件事再按,送同一把
  const WHY = { revision_mismatch: 'e_stale', collector_not_member: 'e_member', collector_cannot_collect: 'e_collect', text: 'e_text', page_only: 'e_page', draft_changed: 'changed', draft_locked: 'locked', owner_check_unavailable: 'nowin', denied: 'denied', expired: 'denied', pair_touch_busy: 'denied', pair_touch_cooling: 'denied', pair_touch_limited: 'denied' };
  async function send(body, done) {
    if (T.acting) return null;
    const sig = JSON.stringify(body);
    const key = T.pending && T.pending.sig === sig ? T.pending.key : newKey();
    T.pending = { sig, key };
    T.acting = true; say(W.doing, true); // 按下去就說收到了:等的那幾秒不讓人以為沒按到
    let r;
    try { r = await call('POST', '/api/v1/act', Object.assign({}, body, { idem_key: key })); } finally { T.acting = false; say(''); }
    if (r.code === 'offline') { say(W.e_net); return null; } // 不確定做了沒:留著同一把鑰匙
    if (r.status === 202 && typeof r.body.ticket === 'string') return Object.assign(r, { key });
    T.pending = null;
    if (r.ok) { say(''); if (done) done(r.body); load(); return r; }
    const w = Object.prototype.hasOwnProperty.call(WHY, r.code) ? WHY[r.code] : r.status === 403 ? 'e_page' : 'e_act';
    say(W[w]);
    if (r.code === 'revision_mismatch' || r.code === 'draft_changed') load();
    return null;
  }

  // ── 確認草稿:202 帶單 → 等 owner.answer(串流那一塊)→ approved 才帶單重送,同一把鑰匙 ──
  async function confirm(d) {
    const body = { type: 'dev_flow_draft_confirm', project: T.id, version: d.version, sha256: d.sha256 };
    const r = await send(body);
    if (!r || r.status !== 202) return;
    say(W.finger, true);
    T.wait = { ticket: r.body.ticket, body, key: r.key };
  }
  function ownerSaid(blk) {
    if (!T.wait || !blk.includes('"type":"' + OWNER_ANSWER + '"')) return;
    let v = null;
    try { v = JSON.parse(blk.split('\n').filter((l) => l.startsWith('data:')).map((l) => l.slice(5)).join('\n')); } catch (e) { return; }
    const p = v && v.payload && typeof v.payload === 'object' ? v.payload : {};
    if (p.ticket !== T.wait.ticket) return;
    const w = T.wait; T.wait = null;
    if (p.outcome !== 'approved') { T.pending = null; say(W.denied); return; }
    const again = Object.assign({}, w.body, { ticket: w.ticket });
    T.pending = { sig: JSON.stringify(again), key: w.key }; // 同一把鑰匙:AIB 算雜湊時不算 ticket
    send(again, () => say(W.confirmed, true));
  }

  // ── 畫 ──
  function stateWord(s) { return s === 'decided' ? W.decided : s === 'not_this_version' ? W.not_this : W.open; }
  function sourceWord(p) {
    if (p.source === 'ai_suggest') return p.state === 'decided' ? W.ai_agreed : W.ai_suggest;
    if (p.source === 'human_page') return W.mine;
    return W.ai_collected;
  }
  // 點一條整理:左邊那則原話亮起來、捲到看得到
  function light(postId) {
    T.lit = postId || '';
    for (const li of $('dfPosts').children) li.classList.toggle('lit', !!T.lit && li.dataset.post === T.lit);
    const at = [...$('dfPosts').children].find((li) => li.dataset.post === T.lit);
    if (at) at.scrollIntoView({ block: 'nearest' });
  }
  // 能不能收整理照 AIB 說的(can_collect);沒讀到就不說誰不能,送了由 AIB 擋
  const collects = (id) => !T.got || !Array.isArray(T.got.can_collect) || T.got.can_collect.includes(id);
  function drawOpen(seats) {
    const box = $('dfTalkSeats');
    box.textContent = '';
    $('dfTalkNone').textContent = seats.length ? W.none : W.no_ai;
    for (const s of seats) {
      const li = el('li', 'dfrow');
      const c = el('input'); c.type = 'checkbox'; c.value = s.seat_id; c.id = 'dfTalkSeat' + box.children.length;
      const lab = el('label', 'dfnm', T.names[s.seat_id] || W.who_ai); lab.htmlFor = c.id;
      li.appendChild(c); li.appendChild(lab);
      if (!collects(s.seat_id)) li.appendChild(el('span', 'dfat', W.only_talk));
      box.appendChild(li);
    }
    if (seats.length && !seats.some((s) => collects(s.seat_id))) $('dfTalkNone').textContent = W.none_can;
    $('dfTalkGo').disabled = $('dfTalkMine').disabled = !seats.length;
  }
  function drawPosts() {
    const box = $('dfPosts');
    box.textContent = '';
    for (const p of T.posts) {
      const li = el('li', 'dfrow dfpost');
      li.dataset.post = String(p.message_id || '');
      li.appendChild(el('span', 'dfst', sender(p)));
      li.appendChild(el('span', 'dfnm', words(p.body)));
      li.appendChild(el('span', 'dfat', fmtAt(p.created)));
      box.appendChild(li);
    }
    light(T.lit);
  }
  function drawPoints() {
    const g = T.got, box = $('dfPoints');
    box.textContent = '';
    $('dfCollector').textContent = collects(seatOf(g.talk.collector)) ? fill(W.collector, { who: nameOf(g.talk.collector) }) : W.by_you;
    $('dfPointsEmpty').hidden = g.points.length > 0;
    for (const p of g.points) {
      const li = el('li', 'dfrow dfpt');
      li.appendChild(el('span', 'dfst', stateWord(p.state)));
      li.appendChild(el('span', 'dfnm', words(p.text)));
      li.appendChild(el('span', 'dfkd', sourceWord(p)));
      if (Array.isArray(p.earlier) && p.earlier.length) li.appendChild(el('span', 'dfat', fill(W.earlier, { n: p.earlier.length })));
      if (p.post_id) li.addEventListener('click', () => light(p.post_id));
      if (p.source === 'ai_suggest' && p.state === 'open') {
        li.appendChild(btn(W.agree, (ev) => { ev.stopPropagation(); send({ type: 'dev_flow_point_put', project: T.id, id: p.id, rev: p.rev, text: words(p.text), state: 'decided', source: 'ai_suggest' }); }));
      }
      box.appendChild(li);
    }
    const sel = $('dfCollectorSel');
    sel.textContent = '';
    for (const m of T.members) {
      const o = el('option', '', collects(m) ? nameOf(m) : nameOf(m) + ' · ' + W.only_talk); o.value = m; o.disabled = !collects(m);
      if ('seat:' + m === g.talk.collector) o.selected = true;
      sel.appendChild(o);
    }
  }
  function drawDrafts() {
    const box = $('dfDrafts');
    box.textContent = '';
    const list = T.got.drafts.slice().sort((a, b) => b.version - a.version);
    list.forEach((d, i) => {
      const one = el('div', 'dfdr');
      const top = el('div', 'dfithead dfdrh');
      top.appendChild(el('span', 'dfnm', fill(W.version, { v: d.version })));
      top.appendChild(el('span', 'dflv', d.sha256 ? String(d.sha256).slice(0, 8) : ''));
      if (d.open_left) top.appendChild(el('span', 'dfst bad', fill(W.open_left, { n: d.open_left })));
      if (d.locked_at) top.appendChild(el('span', 'dfst', W.confirmed + ' ' + fmtAt(d.locked_at)));
      else if (i === 0) top.appendChild(btn(W.confirm, () => confirm(d), 'g'));
      one.appendChild(top);
      const tb = el('table', 'dftb'), hr = el('tr');
      for (const k of ['th_item', 'th_text', 'th_words', 'th_who', 'th_at']) hr.appendChild(el('th', '', W[k]));
      tb.appendChild(hr);
      const rows = Array.isArray(d.rows) ? d.rows : [], open = (r) => r.state === 'open';
      for (const row of rows.filter(open).concat(rows.filter((r) => !open(r)))) { // 還沒定的排最上面、寫出來:按了確認就鎖住(aeb5c ede5d241e r2 M1)
        const tr = el('tr', open(row) ? 'open' : ''), first = el('td', '', words(row.item));
        if (row.state && row.state !== 'decided') first.appendChild(el('span', open(row) ? 'dfst bad' : 'dfst', stateWord(row.state)));
        tr.appendChild(first);
        tr.appendChild(el('td', '', words(row.text)));
        tr.appendChild(el('td', '', row.said_by === 'you' ? words(row.quote) : ''));
        tr.appendChild(el('td', '', row.said_by === 'you' ? W.who_you : row.said_by === 'ai_agreed' ? W.ai_agreed : W.who_ai));
        tr.appendChild(el('td', '', fmtAt(row.at)));
        ['th_item', 'th_text', 'th_words', 'th_who', 'th_at'].forEach((k, n) => tr.children[n].setAttribute('data-th', W[k])); // 窄畫面一列一塊,欄名寫在每一格前面
        tb.appendChild(tr);
      }
      one.appendChild(tb);
      box.appendChild(one);
    });
  }
  function draw(seats) {
    if (document.hidden || !T.got) return;
    const has = !!T.got.talk;
    $('dfTalkOpen').hidden = has;
    $('dfTalkBody').hidden = !has;
    $('dfDraft').hidden = !has;
    if (!has) return drawOpen(seats);
    drawPosts(); drawPoints(); drawDrafts();
  }

  // ── 按鈕 ──
  // 勾的那幾位;能收整理的排前面(第一位收整理)。一位都沒勾就說要先勾
  function ticked() {
    const all = [...$('dfTalkSeats').querySelectorAll('input:checked')].map((c) => c.value);
    if (!all.length) say(W.pick_one);
    return all.filter(collects).concat(all.filter((x) => !collects(x)));
  }
  function openTalk(ev) {
    ev.preventDefault();
    const members = ticked();
    if (!members.length) return;
    if (!collects(members[0])) return say(W.e_collect); // 都不能收:不送,說兩條路
    send({ type: 'dev_flow_talk_open', project: T.id, members, lang });
  }
  // 自己記:討論照開,整理由人在這一頁寫,不叫 AI 收
  function openMine() {
    const members = ticked();
    if (members.length) send({ type: 'dev_flow_talk_open', project: T.id, members, lang, no_collector: true });
  }
  function sayOne(ev) {
    ev.preventDefault();
    const text = $('dfSayText').value.trim();
    if (!text || !T.got || !T.got.talk) return;
    send({ type: 'thread_send', thread_id: T.got.talk.thread_id, body: text, to: 'all' }, () => { $('dfSayText').value = ''; });
  }
  function addMine(ev) {
    ev.preventDefault();
    const text = $('dfMineText').value.trim();
    if (!text || [...text].length > 2000) return say(W.e_text);
    send({ type: 'dev_flow_point_put', project: T.id, text, state: 'decided', source: 'human_page' }, () => { $('dfMineText').value = ''; });
  }
  function setCollector() {
    const seat = $('dfCollectorSel').value;
    if (seat) send({ type: 'dev_flow_collector_set', project: T.id, seat });
  }

  // ── dev-flow.js 轉來的:打開、關上一個專案,串流的每一塊 ──
  document.addEventListener('dfw:open', (ev) => {
    T.id = String((ev.detail && ev.detail.id) || ''); T.got = null; T.lit = ''; T.pending = null; T.wait = null;
    say(''); $('dfTalk').hidden = !T.id; $('dfDraft').hidden = true; // 草稿自己一站(3.3.5)
    load();
  });
  document.addEventListener('dfw:close', () => { T.id = ''; T.got = null; T.wait = null; $('dfTalk').hidden = true; $('dfDraft').hidden = true; });
  document.addEventListener('dfw:event', (ev) => {
    const blk = String(ev.detail || '');
    if (!T.id || !/^data:/m.test(blk)) return;
    ownerSaid(blk);
    if (EV_READ.some((t) => blk.includes('"type":"' + t + '"'))) load();
  });
  document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });

  $('dfTalkHead').textContent = W.head;
  $('dfTalkGo').textContent = W.go;
  $('dfTalkMine').textContent = W.go_mine;
  $('dfSayLab').textContent = W.say_lab;
  $('dfSayGo').textContent = W.say_go;
  $('dfPointsHead').textContent = W.points;
  $('dfPointsEmpty').textContent = W.points_empty;
  $('dfCollectorGo').textContent = W.collector_set;
  $('dfMineLab').textContent = W.mine_lab;
  $('dfMineGo').textContent = W.mine_go;
  $('dfMake').textContent = W.make;
  $('dfTalkOpen').addEventListener('submit', openTalk);
  $('dfTalkMine').addEventListener('click', openMine);
  $('dfSay').addEventListener('submit', sayOne);
  $('dfMine').addEventListener('submit', addMine);
  $('dfCollectorGo').addEventListener('click', setCollector);
  $('dfMake').addEventListener('click', () => send({ type: 'dev_flow_draft_make', project: T.id }));
})();
