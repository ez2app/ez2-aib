// r40 流程頁「討論 → 同意，存成草稿」接真的(39ac5 12-17;9ad07 r41 #10B,aeb5c M1「專案無法運作」)
// 畫面、流程照設計稿(flow.js 的簡易流程，不改樣子);這支只把資料換成 aibd 的,照舊頁 dev-flow-talk.js 用的同一組 act:
//   開始討論 = dev_flow_project_create {name} → dev_flow_talk_open {project, members}(專案自己的一個串，第一位 AI 收整理)
//             → thread_send 你說的第一句。AI 的回話是那一串真的貼文(不再有寫死的「我先問三件事」)
//   回答 / 補充 = thread_send;談出的結論 = 收整理的 AI 寫的 points(dev_flow_point_put,AI 的建議你按「同意」才算定)
//   同意，存成草稿 = dev_flow_draft_make → dev_flow_draft_confirm(本人驗證窗;202 + ticket,帶同一把 idem_key 重送)
//   重新整理:讀 GET /api/v1/dev-flow/projects 每一個專案的 talk,有討論的照樣列回「討論過的專案」,草稿也在
// 拆解、總結與組隊、開發、完成四站還沒接上:按了照實說「還沒接上」,不跑示範的假進度。
// flow.js(產生的)在幾個地方先問這支(r40-flow.mjs F10);這支用 flow.js 的全域(demo、DISC、begin、draw、now)。
(function () {
  'use strict';
  // R22 四語(39ac5 12-17,9ad07 r41):中文那句就是鍵;en / ja / ko 照表換,{x} 換成值;語言看 <html lang>,表裡沒有的照中文。flow.js(F10)也用 r40talk.tr
  const TR = {
    en: { 'AI 開發流程外掛關著,到「外掛」打開': 'The AI dev flow plugin is off. Turn it on under "Plugins"', '流程的資料檔打不開': 'The flow data file cannot be opened', '只有這台內建的頁面能做': 'Only the built-in page on this computer can do this', '剛剛送過一樣的,請重新整理再看一次': 'The same thing was just sent. Reload the page and check again', '收整理的 AI 不在這個討論裡': 'The AI that collects the notes is not in this discussion', '草稿剛換了一版,已重新讀;請再按一次': 'The draft just got a new version and was reloaded. Press it again', '這一版已經存過了': 'This version was already saved', '專案名稱不能用(1–200 個字)': 'The project name cannot be used (1–200 characters)', '你按了取消,所以沒有存': 'You pressed Cancel, so nothing was saved', '驗證窗按了拒絕,所以沒有存': 'Deny was pressed in the check window, so nothing was saved', '時間到了,所以沒有存': 'Time ran out, so nothing was saved', '這台現在叫不出驗證窗': 'This computer cannot show the check window right now', '沒有開著的 AI:先到 AI 頁開一位,再開始討論': 'No AI is open. Open one on the AI page first, then start the discussion', '連不上': 'Cannot connect', '你': 'You', 'AI 的建議:': 'AI suggestion: ', '還沒定:': 'Not decided yet: ', '(你說:「{q}」)': ' (you said: "{q}")', '正在建專案、找 AI 來談…': 'Creating the project and finding an AI to talk with…', '送出中…': 'Sending…', '正在照結論整理成草稿…': 'Turning the conclusions into a draft…', '{a}:{b}': '{a}: {b}', '沒有開始': 'Not started', '沒有送出': 'Not sent', '沒有存成草稿': 'Not saved as a draft', '等你在這台的驗證窗確認{c} · 還剩 {s} 秒': 'Waiting for you to confirm in this computer\'s check window{c} · {s} s left', '(短碼 {c})': ' (short code {c})', '這一站還沒接上:草稿已經存好了,拆解、總結與組隊、開發、完成要等下一版': 'This station is not connected yet: the draft is saved; Break down, Summary & team, Build and Done come in the next version', '草稿第 {v} 版': 'Draft version {v}', ',已存好': ', saved', ',還沒確認': ', not confirmed yet', '同意開始': 'Agree and start', '回去再討論': 'Back to the discussion', '存好的草稿不能直接改;要改就回去再討論,再存一版。': 'A saved draft cannot be edited directly. To change it, go back to the discussion and save a new version.', '等 AI 回話;想補充可以直接再說': 'Waiting for the AI to reply; you can add more at any time' },
    ja: { 'AI 開發流程外掛關著,到「外掛」打開': 'AI開発フローのプラグインがオフです。「プラグイン」でオンにしてください', '流程的資料檔打不開': 'フローのデータファイルを開けません', '只有這台內建的頁面能做': 'これはこのパソコンの内蔵ページでのみできます', '剛剛送過一樣的,請重新整理再看一次': '同じ内容を送ったばかりです。再読み込みして確認してください', '收整理的 AI 不在這個討論裡': 'まとめ役のAIがこの議論にいません', '草稿剛換了一版,已重新讀;請再按一次': '下書きが新しい版になったため読み込み直しました。もう一度押してください', '這一版已經存過了': 'この版はすでに保存済みです', '專案名稱不能用(1–200 個字)': 'このプロジェクト名は使えません(1〜200文字)', '你按了取消,所以沒有存': 'キャンセルが押されたため、保存していません', '驗證窗按了拒絕,所以沒有存': '確認ウィンドウで拒否されたため、保存していません', '時間到了,所以沒有存': '時間切れのため、保存していません', '這台現在叫不出驗證窗': 'このパソコンでは今、確認ウィンドウを出せません', '沒有開著的 AI:先到 AI 頁開一位,再開始討論': '開いているAIがありません。先にAIページで1つ開いてから議論を始めてください', '連不上': '接続できません', '你': 'あなた', 'AI 的建議:': 'AIの提案:', '還沒定:': '未決定:', '(你說:「{q}」)': '(あなたの発言:「{q}」)', '正在建專案、找 AI 來談…': 'プロジェクトを作成し、話すAIを探しています…', '送出中…': '送信中…', '正在照結論整理成草稿…': '結論を下書きにまとめています…', '{a}:{b}': '{a}:{b}', '沒有開始': '開始していません', '沒有送出': '送信していません', '沒有存成草稿': '下書きとして保存していません', '等你在這台的驗證窗確認{c} · 還剩 {s} 秒': 'このパソコンの確認ウィンドウでの確認を待っています{c} · 残り {s} 秒', '(短碼 {c})': '(短いコード {c})', '這一站還沒接上:草稿已經存好了,拆解、總結與組隊、開發、完成要等下一版': 'このステーションはまだつながっていません:下書きは保存済みです。分解、まとめとチーム編成、開発、完了は次のバージョンです', '草稿第 {v} 版': '下書き 第{v}版', ',已存好': '、保存済み', ',還沒確認': '、未確認', '同意開始': '同意して開始', '回去再討論': '議論に戻る', '存好的草稿不能直接改;要改就回去再討論,再存一版。': '保存した下書きは直接変更できません。変更するには議論に戻り、新しい版を保存してください。', '等 AI 回話;想補充可以直接再說': 'AIの返事を待っています。補足があればそのまま話せます' },
    ko: { 'AI 開發流程外掛關著,到「外掛」打開': 'AI 개발 흐름 플러그인이 꺼져 있습니다. 「플러그인」에서 켜세요', '流程的資料檔打不開': '흐름 데이터 파일을 열 수 없습니다', '只有這台內建的頁面能做': '이 컴퓨터의 내장 페이지에서만 할 수 있습니다', '剛剛送過一樣的,請重新整理再看一次': '방금 같은 내용을 보냈습니다. 새로 고친 뒤 다시 확인하세요', '收整理的 AI 不在這個討論裡': '정리를 맡은 AI가 이 토론에 없습니다', '草稿剛換了一版,已重新讀;請再按一次': '초안이 방금 새 버전이 되어 다시 읽었습니다. 다시 누르세요', '這一版已經存過了': '이 버전은 이미 저장되었습니다', '專案名稱不能用(1–200 個字)': '이 프로젝트 이름은 쓸 수 없습니다(1–200자)', '你按了取消,所以沒有存': '취소를 눌러 저장하지 않았습니다', '驗證窗按了拒絕,所以沒有存': '확인 창에서 거부를 눌러 저장하지 않았습니다', '時間到了,所以沒有存': '시간이 지나 저장하지 않았습니다', '這台現在叫不出驗證窗': '이 컴퓨터에서는 지금 확인 창을 띄울 수 없습니다', '沒有開著的 AI:先到 AI 頁開一位,再開始討論': '열린 AI가 없습니다. 먼저 AI 페이지에서 하나 연 뒤 토론을 시작하세요', '連不上': '연결할 수 없습니다', '你': '나', 'AI 的建議:': 'AI 제안: ', '還沒定:': '아직 미정: ', '(你說:「{q}」)': '(내가 한 말: 「{q}」)', '正在建專案、找 AI 來談…': '프로젝트를 만들고 대화할 AI를 찾는 중…', '送出中…': '보내는 중…', '正在照結論整理成草稿…': '결론을 초안으로 정리하는 중…', '{a}:{b}': '{a}: {b}', '沒有開始': '시작하지 않았습니다', '沒有送出': '보내지 않았습니다', '沒有存成草稿': '초안으로 저장하지 않았습니다', '等你在這台的驗證窗確認{c} · 還剩 {s} 秒': '이 컴퓨터의 확인 창에서 확인하기를 기다리는 중{c} · {s}초 남음', '(短碼 {c})': '(짧은 코드 {c})', '這一站還沒接上:草稿已經存好了,拆解、總結與組隊、開發、完成要等下一版': '이 단계는 아직 연결되지 않았습니다: 초안은 저장되었습니다. 분해, 정리와 팀 구성, 개발, 완료는 다음 버전에서 제공됩니다', '草稿第 {v} 版': '초안 {v}판', ',已存好': ', 저장됨', ',還沒確認': ', 아직 확인 안 됨', '同意開始': '동의하고 시작', '回去再討論': '다시 토론하기', '存好的草稿不能直接改;要改就回去再討論,再存一版。': '저장된 초안은 바로 고칠 수 없습니다. 고치려면 다시 토론하고 새 버전을 저장하세요.', '等 AI 回話;想補充可以直接再說': 'AI의 답을 기다리는 중입니다. 덧붙일 말이 있으면 바로 말하세요' },
  };
  const lg = () => { const l = String((document.documentElement && document.documentElement.lang) || 'zh-TW'); return TR[l] ? l : TR[l.split('-')[0]] ? l.split('-')[0] : ''; };
  const tr = (s, v) => { const T = TR[lg()], o = (T && T[s]) || s; return v ? o.replace(/\{(\w+)\}/g, (m, k) => (k in v ? String(v[k]) : m)) : o; };
  // 開討論時告訴 aibd 用哪種語言談(收整理 AI 的說明照這個);看 <html lang>,不是四種之一就照中文
  const talkLang = () => ({ en: 'en', ja: 'ja', ko: 'ko' }[lg()] || 'zh-TW');
  const KEY = 'aib.page_credential';
  const tok = () => { try { return sessionStorage.getItem(KEY) || ''; } catch (e) { return ''; } };
  async function call(method, path, body) {
    const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
    const h = tabH({ Authorization: 'Bearer ' + tok() });
    if (body) h['Content-Type'] = 'application/json';
    const r = await fetch(path, { method, headers: h, body: body ? JSON.stringify(body) : undefined, cache: 'no-store', credentials: 'omit' });
    const j = await r.json().catch(() => ({}));
    if (!r.ok) { const c = (j && j.error && j.error.code) || j.reason || j.code || 'HTTP ' + r.status; throw Object.assign(new Error(c), { code: c, status: r.status, body: j }); }
    return Object.assign(j && typeof j === 'object' ? j : {}, { __status: r.status });
  }
  const idem = () => (window.crypto && crypto.randomUUID ? crypto.randomUUID() : 'r40t-' + Date.now().toString(36) + Math.random().toString(16).slice(2));
  const act = (type, body, key) => call('POST', '/api/v1/act', Object.assign({ type }, body, { idem_key: key || idem() }));
  const two = (n) => String(n).padStart(2, '0');
  const md = (v) => { const t = Date.parse(v || ''); if (!Number.isFinite(t)) return ''; const d = new Date(t); return two(d.getMonth() + 1) + '-' + two(d.getDate()) + ' ' + two(d.getHours()) + ':' + two(d.getMinutes()); };
  const text = (v) => (typeof v === 'string' ? v : v && typeof v === 'object' && typeof v.text === 'string' ? v.text : '');
  const WHY = { plugin_off: 'AI 開發流程外掛關著,到「外掛」打開', dev_flow_unavailable: '流程的資料檔打不開', page_only: '只有這台內建的頁面能做', idem_conflict: '剛剛送過一樣的,請重新整理再看一次', // R22:值是 tr 的鍵
    collector_not_member: '收整理的 AI 不在這個討論裡', draft_changed: '草稿剛換了一版,已重新讀;請再按一次', draft_locked: '這一版已經存過了', name: '專案名稱不能用(1–200 個字)', // R22:值是 tr 的鍵
    finger_cancel: '你按了取消,所以沒有存', finger_denied: '驗證窗按了拒絕,所以沒有存', finger_expired: '時間到了,所以沒有存', finger_timeout: '時間到了,所以沒有存', owner_check_unavailable: '這台現在叫不出驗證窗', no_ai: '沒有開著的 AI:先到 AI 頁開一位,再開始討論' }; // R22:值是 tr 的鍵
  const why = (e) => (WHY[e && e.code] && tr(WHY[e.code])) || (e && e.code) || tr('連不上');

  // ---- 轉換(純函式;ws-static 在 vm 裡用固定回答實跑) ----
  /** 串的貼文 → flow.js 的 D.talk 一句 [誰, 字, 時間] */
  function posts(L, names) {
    // aibd 開討論時給收整理 AI 的固定說明(flow: collector_intro)是寫給 AI 的，不放進你看的對話
    return (Array.isArray(L) ? L : []).filter((p) => p && p.flow !== 'collector_intro' && p.auto !== 'collector_intro').slice().sort((a, b) => String(a.created).localeCompare(String(b.created))).map((p) => {
      const who = p.sender_kind === 'human' ? '你' /* R22:鍵在 flow.js 畫的時候換(認 '你' 畫成自己的) */ : p.sender_kind === 'system' ? 'AIB' : (names && names[String(p.from_seat || '').replace(/^seat:/, '')]) || String(p.from_seat || 'AI').replace(/^seat:(seat_)?/, '').slice(0, 5);
      return [who, text(p.body), md(p.created)];
    });
  }
  /** points → 談出的結論(一條一句;還沒定的寫在前面「AI 的建議」/「還沒定」;這一版不做的不列) */
  const sum = (P) => (Array.isArray(P) ? P : []).filter((p) => p && p.state !== 'not_this_version').map((p) => (p.state === 'decided' ? '' : p.source === 'ai_suggest' ? tr('AI 的建議:') : tr('還沒定:')) + text(p.text));
  /** 最新的草稿 → flow.js 的 D.draft [[那一項, 寫了什麼]];沒有 = null */
  function draft(D) {
    const d = (Array.isArray(D) ? D : []).slice().sort((a, b) => b.version - a.version)[0];
    if (!d) return null;
    return { ver: Number(d.version) || 0, locked: !!d.locked_at, sha: String(d.sha256 || ''), open: Number(d.open_left) || 0, rows: (Array.isArray(d.rows) ? d.rows : []).map((r) => [text(r.item) || '—', text(r.text) + (r.said_by === 'you' && text(r.quote) ? tr('(你說:「{q}」)', { q: text(r.quote) }) : '')]) };
  }
  /** 讀回來的一份 → 填進一場討論(flow.js 的 demo 物件);回 true = 有變 */
  function fill(d, got) {
    const D = d.d, was = JSON.stringify([D.talk, D.sum, D.draft, D.ver, d.s]);
    D.talk = got.talk; D.sum = got.sum;
    const dr = got.draft;
    D.draft = dr ? dr.rows : null; D.ver = dr ? dr.ver : 0; d.dr = dr;
    if (dr && dr.locked && d.s < 1) d.s = 1; // 存過草稿 = 走到草稿那一站
    return was !== JSON.stringify([D.talk, D.sum, D.draft, D.ver, d.s]);
  }

  // ---- 讀 ----
  let NAMES = {};
  async function names() { try { const r = await call('GET', '/api/v1/seats'); NAMES = {}; for (const s of r.seats || []) if (s && s.seat_id) NAMES[s.seat_id] = String((s.persona && s.persona.name) || s.display || s.seat_id.slice(5, 10)); return r.seats || []; } catch (e) { return []; } }
  async function read(pid) {
    const r = await call('GET', '/api/v1/dev-flow/projects/' + encodeURIComponent(pid) + '/talk');
    let P = [];
    if (r.talk && r.talk.thread_id) { const t = await call('GET', '/api/v1/threads/' + encodeURIComponent(r.talk.thread_id)).catch(() => null); P = (t && t.posts) || []; }
    return { tid: r.talk ? String(r.talk.thread_id || '') : '', talk: posts(P, NAMES), sum: sum(r.points), draft: draft(r.drafts) };
  }
  const real = (pid, name, tid) => { const d = begin(name); d.real = 1; d.pid = pid; d.tid = tid; d.d.t = name; return d; };
  /** 開頁:有討論過的專案照樣列回來(重新整理不會不見) */
  async function boot() {
    if (!tok()) return;
    await names();
    let L = [];
    try { L = ((await call('GET', '/api/v1/dev-flow/projects')).projects || []).filter((p) => p && p.id); } catch (e) { return; }
    const got = [];
    let i = 0;
    await Promise.all(Array.from({ length: Math.min(4, L.length) }, async () => { while (i < L.length) { const p = L[i++]; try { const g = await read(p.id); if (g.tid) got.push([p, g]); } catch (e) { /* 這個專案讀不到就不列 */ } } }));
    if (!got.length) return;
    for (const [p, g] of got.sort((a, b) => String(b[0].created_at).localeCompare(String(a[0].created_at)))) {
      if (DISC.some((d) => d.pid === p.id)) continue;
      const d = real(String(p.id), String(p.name || p.id), g.tid); fill(d, g); DISC.push(d);
    }
    draw();
  }

  // ---- 動作 ----
  const busy = (d, t) => { d.wait = t || ''; draw(1); };
  const fail = (d, e, what) => { d.wait = ''; d.err = tr('{a}:{b}', { a: what, b: why(e) }); draw(1); };
  /** 誰來談:外框開著的 AI(第一位收整理);沒有就這台沒封存的第一位 */
  async function members() {
    try { const t = window.top, L = t && typeof t.R40_OPEN === 'function' ? t.R40_OPEN() : [], F = (t && t.R40_FULL) || {}; const m = L.map((o) => F[o.id]).filter(Boolean); if (m.length) return m.slice(0, 3); } catch (e) { /* 不同來源讀不到 */ }
    const S = await names(); const s = S.find((x) => x && x.seat_id && String(x.state || '').toLowerCase() !== 'archived');
    return s ? [s.seat_id] : [];
  }
  /** 開始討論:建專案、開討論、送第一句 */
  async function start(d, t) {
    d.real = 1; d.d.talk.push(['你', t, now()]); busy(d, tr('正在建專案、找 AI 來談…')); // R22:鍵在 flow.js 畫的時候換('你')
    try {
      const m = await members(); if (!m.length) throw Object.assign(new Error('no_ai'), { code: 'no_ai' });
      const p = await act('dev_flow_project_create', { name: d.d.name || t.slice(0, 24) });
      d.pid = String(p.project && p.project.id);
      const o = await act('dev_flow_talk_open', { project: d.pid, members: m, lang: talkLang() });
      d.tid = String(o.talk && o.talk.thread_id);
      await act('thread_send', { thread_id: d.tid, body: t, to: 'all' });
      d.wait = ''; d.err = ''; await sync(d); poll();
    } catch (e) { fail(d, e, tr('沒有開始')); }
  }
  async function tell(d, t) {
    if (!d.tid) return;
    d.d.talk.push(['你', t, now()]); busy(d, tr('送出中…')); // R22:鍵在 flow.js 畫的時候換('你')
    try { await act('thread_send', { thread_id: d.tid, body: t, to: 'all' }); d.wait = ''; d.err = ''; await sync(d); }
    catch (e) { d.d.talk.pop(); fail(d, e, tr('沒有送出')); }
  }
  /** 同意，存成草稿:先叫 aibd 照結論做一版，再請你在驗證窗確認(確認了才鎖住這一版) */
  async function toDraft(d, onDone) {
    if (!d.pid) return;
    busy(d, tr('正在照結論整理成草稿…'));
    try {
      await act('dev_flow_draft_make', { project: d.pid });
      const g = await read(d.pid); fill(d, g);
      const dr = g.draft; if (!dr) throw Object.assign(new Error('no_draft'), { code: 'no_draft' });
      if (!dr.locked) {
        const key = idem(), body = { project: d.pid, version: dr.ver, sha256: dr.sha };
        const r = await act('dev_flow_draft_confirm', body, key);
        if (r.__status === 202 && r.ticket) await ticket(d, 'dev_flow_draft_confirm', body, key, r);
      }
      d.wait = ''; d.err = ''; await sync(d); if (onDone) onDone();
    } catch (e) { fail(d, e, tr('沒有存成草稿')); sync(d); }
  }
  // 本人驗證:等這台的驗證窗(GET owner/tickets/{t});approved 就帶 ticket、同一把 idem_key 再送一次
  async function ticket(d, type, body, key, first) {
    // 倒數照單期限,沒給 = 120 秒(39ac5 12-17 r41,9ad07;同 r40-owner.js shownUntil / hardUntil;流程框沒載 r40-owner.js);讀得到單的狀態就等到 aibd 說到期為止(hard)
    const e = typeof first.expires_at === 'number' ? (first.expires_at < 1e12 ? first.expires_at * 1000 : first.expires_at) : Date.parse(String(first.expires_at || '')), now = Date.now();
    const ok = Number.isFinite(e) && e > now; let until = ok ? Math.min(e, now + 900000) : now + 120000, hard = ok ? until : now + 900000; // 讀單時 aibd 給了 expires_at 就照它(18992 r41)
    let seen = false;
    const c = String(first.code || '').toUpperCase();
    for (;;) {
      busy(d, tr('等你在這台的驗證窗確認{c} · 還剩 {s} 秒', { c: /^[A-Z0-9]{4,8}$/.test(c) ? tr('(短碼 {c})', { c }) : '', s: Math.max(0, Math.ceil((until - Date.now()) / 1000)) }));
      await new Promise((ok) => setTimeout(ok, 1000));
      if (Date.now() > (seen ? hard : until)) throw Object.assign(new Error('finger_timeout'), { code: 'finger_timeout' });
      const t = await call('GET', '/api/v1/owner/tickets/' + encodeURIComponent(first.ticket)).catch(() => null), st = t && String(t.state || '');
      if (st) seen = true;
      { const te = t && typeof t.expires_at === 'number' ? t.expires_at * 1000 : NaN; if (te > Date.now()) until = hard = Math.min(te, Date.now() + 900000); }
      if (st === 'denied' || st === 'expired') throw Object.assign(new Error('finger_' + st), { code: 'finger_' + st });
      if (st === 'unavailable') throw Object.assign(new Error('owner_check_unavailable'), { code: 'owner_check_unavailable' });
      if (st !== 'approved') continue; // 讀不到(st 空的)也只是再等,不帶 ticket 重送(afb95 N2;能確認的 aibd 一定有 owner/tickets)
      try { const r = await act(type, Object.assign({}, body, { ticket: first.ticket }), key); if (r.__status !== 202) return r; }
      catch (e) { if (e.code !== 'owner_check_not_approved') throw e; }
    }
  }
  async function sync(d) { if (!d.pid) return; try { const g = await read(d.pid); if (g.tid) d.tid = g.tid; if (fill(d, g) && demo === d) draw(1); } catch (e) { /* 下一輪再讀 */ } }
  // 正在看的那一場討論:每 4 秒讀一次(頁面藏起來不讀;正在打字不重畫)
  let tm = 0;
  function poll() {
    clearInterval(tm);
    tm = setInterval(() => {
      const d = typeof demo !== 'undefined' ? demo : null;
      if (!d || !d.real || document.hidden || d.wait) return;
      const a = document.activeElement; if (a && a.tagName === 'INPUT' && a.value) return;
      sync(d);
    }, 4000);
  }
  // 還沒接上的四站
  const TODO_SAY = '這一站還沒接上:草稿已經存好了,拆解、總結與組隊、開發、完成要等下一版'; // R22:值是 tr 的鍵(flow.js 用 r40talk.tr(r40talk.TODO_SAY))

  window.r40talk = { start, tell, toDraft, boot, poll, TODO_SAY, tr, _TR: TR, _conv: { posts, sum, draft, fill }, _act: act, _ticket: ticket };
  if (typeof DISC !== 'undefined') boot().then(poll).catch(() => {});
})();
