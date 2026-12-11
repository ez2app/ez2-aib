// AI 開發流程(dev-flow.html)— FLOW 1.1b(做法 r2 第 1、6、7 節;規定 R14、R15、R22、R23)。從外掛頁打開,左邊選單不加。
// 規矩:
//   1. 只用 /api/v1:讀 GET /api/v1/dev-flow/projects,寫 POST /api/v1/act {type:'dev_flow_project_create', name, idem_key}(docs/api/dev-flow.md)。
//   2. 不輪詢(R15):清單只在事件串流來了 dev_flow.project.created(aib-core flowrec::event::PROJECT_CREATED)、分頁回到前景時重讀;
//      串流斷了照 Last-Event-ID 重連(1、2、4… 秒,最多 30 秒),重連不是重讀,接回來才補讀一次。
//   3. 有變才重畫;分頁藏起來時不讀也不畫,回到前景那一下再讀。
//   4. 專案名稱是用戶的字:一律 textContent,不用 HTML 字串。
//   5. 每按一次「建立」一把新的 idem_key;連不上之後同一個名字再按,送同一把(不會建出兩個)。
//   6. 畫面不出現內部名字(外掛代號、資料庫、席號,R23);字四語(R22),語系同工作區(aib.ws.lang)。
'use strict';
(() => {
  const KEY = 'aib.page_credential'; // pair_api.rs STORAGE_KEY:配對交換頁存在這個分頁的 sessionStorage
  const EV_CREATED = 'dev_flow.project.created';
  const W_ALL = {
    'zh-TW': {
      title: 'AI 開發流程', back: '回工作區', loading: '讀取中', all: '全部專案',
      empty: '還沒有專案。在下面建第一個。', newHead: '建一個專案', nameLab: '專案名稱', go: '建立', going: '建立中',
      created: '已建立:', st_draft: '草稿',
      off_t: 'AI 開發流程已關閉', off_d: '到外掛頁打開它,這裡才會列出專案。', off_go: '到外掛頁',
      unavail_t: 'AI 開發流程現在打不開', unpaired_t: '這個分頁還沒配對', unpaired_d: '從工作區打開這一頁。',
      offline_t: '連不上 AIB', offline_d: '分頁回到前景時會再讀一次。', bad_t: '讀不到專案清單',
      e_empty: '請輸入專案名稱', e_long: '名稱最多 200 字',
      e_name: '這個名稱不能用:1–200 字,前後不能有空白,不能有控制字元或方向字元',
      e_conflict: '這次送出和先前同一次的內容不同,沒有建立;請再按一次',
      e_page: '只有從這台電腦的 AIB 工作區打開的頁面能建立專案',
      e_net: '連不上 AIB,不確定有沒有建好;再按一次會重送同一次,不會建出兩個',
      e_other: '沒有建立',
    },
    en: {
      title: 'AI Dev Flow', back: 'Back to workspace', loading: 'Loading', all: 'All projects',
      empty: 'No projects yet. Create the first one below.', newHead: 'Create a project', nameLab: 'Project name', go: 'Create', going: 'Creating',
      created: 'Created: ', st_draft: 'Draft',
      off_t: 'AI Dev Flow is switched off', off_d: 'Switch it on in Plugins to see your projects here.', off_go: 'Go to Plugins',
      unavail_t: 'AI Dev Flow cannot open right now', unpaired_t: 'This tab is not paired', unpaired_d: 'Open this page from the workspace.',
      offline_t: 'Cannot reach AIB', offline_d: 'It reads again when this tab comes back to the front.', bad_t: 'Cannot read the project list',
      e_empty: 'Enter a project name', e_long: 'A name has at most 200 characters',
      e_name: "This name can't be used: 1–200 characters, no space at either end, no control or direction characters",
      e_conflict: 'This differs from what was sent before under the same request, so nothing was created; press again',
      e_page: "Only a page opened from this computer's AIB workspace can create a project",
      e_net: 'Cannot reach AIB, so it is not known whether it was created; pressing again resends the same request and will not create two',
      e_other: 'Not created',
    },
    ja: {
      title: 'AI 開発フロー', back: 'ワークスペースに戻る', loading: '読み込み中', all: 'すべてのプロジェクト',
      empty: 'プロジェクトはまだありません。下で最初の一つを作成してください。', newHead: 'プロジェクトを作成', nameLab: 'プロジェクト名', go: '作成', going: '作成中',
      created: '作成しました:', st_draft: '下書き',
      off_t: 'AI 開発フローはオフです', off_d: '拡張ページでオンにすると、ここにプロジェクトが表示されます。', off_go: '拡張ページへ',
      unavail_t: 'AI 開発フローを今は開けません', unpaired_t: 'このタブはまだペアリングされていません', unpaired_d: 'ワークスペースからこのページを開いてください。',
      offline_t: 'AIB に接続できません', offline_d: 'このタブが前面に戻ると読み直します。', bad_t: 'プロジェクト一覧を読み込めません',
      e_empty: 'プロジェクト名を入力してください', e_long: '名前は 200 文字までです',
      e_name: 'この名前は使えません:1〜200 文字、前後に空白なし、制御文字や方向制御文字なし',
      e_conflict: '同じ送信として先に送った内容と違うため作成しませんでした。もう一度押してください',
      e_page: 'このコンピューターの AIB ワークスペースから開いたページだけがプロジェクトを作成できます',
      e_net: 'AIB に接続できず、作成されたか分かりません。もう一度押すと同じ送信をやり直し、二つは作られません',
      e_other: '作成されませんでした',
    },
    ko: {
      title: 'AI 개발 플로우', back: '워크스페이스로', loading: '불러오는 중', all: '전체 프로젝트',
      empty: '아직 프로젝트가 없습니다. 아래에서 첫 프로젝트를 만드세요.', newHead: '프로젝트 만들기', nameLab: '프로젝트 이름', go: '만들기', going: '만드는 중',
      created: '만들었습니다: ', st_draft: '초안',
      off_t: 'AI 개발 플로우가 꺼져 있습니다', off_d: '플러그인 페이지에서 켜면 여기에 프로젝트가 표시됩니다.', off_go: '플러그인 페이지로',
      unavail_t: '지금은 AI 개발 플로우를 열 수 없습니다', unpaired_t: '이 탭은 아직 페어링되지 않았습니다', unpaired_d: '워크스페이스에서 이 페이지를 여세요.',
      offline_t: 'AIB에 연결할 수 없습니다', offline_d: '이 탭이 다시 앞으로 오면 다시 읽습니다.', bad_t: '프로젝트 목록을 읽을 수 없습니다',
      e_empty: '프로젝트 이름을 입력하세요', e_long: '이름은 최대 200자입니다',
      e_name: '이 이름은 쓸 수 없습니다: 1–200자, 앞뒤 공백 없이, 제어 문자나 방향 문자 없이',
      e_conflict: '같은 요청으로 먼저 보낸 내용과 달라 만들지 않았습니다. 다시 누르세요',
      e_page: '이 컴퓨터의 AIB 워크스페이스에서 연 페이지만 프로젝트를 만들 수 있습니다',
      e_net: 'AIB에 연결할 수 없어 만들어졌는지 알 수 없습니다. 다시 누르면 같은 요청을 다시 보내며 두 개가 만들어지지 않습니다',
      e_other: '만들지 못했습니다',
    },
  };
  // 語系、配色跟工作區同一個設定(ws.js LANG_KEY / THEME_KEY)
  const lang = (() => { try { const v = localStorage.getItem('aib.ws.lang'); if (/^(zh-TW|en|ja|ko)$/.test(v)) return v; } catch (e) { /* 讀不到就看瀏覽器 */ } const l = String((navigator.languages && navigator.languages[0]) || navigator.language || '').toLowerCase(); return /^zh/.test(l) ? 'zh-TW' : /^ja/.test(l) ? 'ja' : /^ko/.test(l) ? 'ko' : /^en/.test(l) ? 'en' : 'zh-TW'; })();
  const W = W_ALL[lang];
  try { const t = localStorage.getItem('aib.ws.theme'); if (/^(ocean|forest|light)$/.test(t || '')) document.documentElement.dataset.theme = t; } catch (e) { /* 預設配色 */ }
  const $ = (id) => document.getElementById(id);
  const STATION = { draft: 'st_draft' };

  function token() { try { return sessionStorage.getItem(KEY) || ''; } catch (e) { return ''; } }

  // 一次呼叫:{ok, status, code, message, body};連不上是 status 0、code 'offline'
  async function call(method, path, body) {
    const t = token();
    if (!t) return { ok: false, status: 401, code: 'no_credential', message: '' };
    const h = { Accept: 'application/json', Authorization: 'Bearer ' + t };
    const init = { method, headers: h, cache: 'no-store', credentials: 'omit' };
    if (body !== undefined) { h['Content-Type'] = 'application/json'; init.body = JSON.stringify(body); }
    let r;
    try { r = await fetch(path, init); } catch (e) { return { ok: false, status: 0, code: 'offline', message: '' }; }
    let j = null;
    try { j = await r.json(); } catch (e) { j = null; }
    const o = j && typeof j === 'object' ? j : {};
    return { ok: r.ok, status: r.status, code: typeof o.code === 'string' ? o.code : '', message: typeof o.message === 'string' ? o.message : '', body: o };
  }

  // ── 畫面 ──
  function setNote(kind, title, why, back) {
    const n = $('dfNote');
    n.textContent = '';
    n.className = 'dfnote' + (kind === 'bad' ? ' bad' : '');
    const b = document.createElement('b'); b.textContent = title; n.appendChild(b);
    if (why) { const s = document.createElement('span'); s.className = 'dfwhy'; s.textContent = why; n.appendChild(s); }
    if (back) n.appendChild(back);
    n.hidden = false;
  }
  // 外掛關著:回外掛頁(工作區記住的功能分頁設成「外掛」再回去)
  function toPlugins() {
    const a = document.createElement('a');
    a.className = 'k'; a.href = './'; a.textContent = W.off_go;
    a.addEventListener('click', () => { try { localStorage.setItem('aib.ws.ftab', 'ext'); } catch (e) { /* 存不了:回工作區自己點外掛 */ } });
    return a;
  }
  const fmtAt = (s) => { const d = new Date(String(s || '')); if (!s || isNaN(d)) return ''; try { return d.toLocaleString(lang, { dateStyle: 'medium', timeStyle: 'short' }); } catch (e) { return d.toLocaleString(); } };
  function rowOf(p) {
    const li = document.createElement('li'); li.className = 'dfrow';
    const nm = document.createElement('span'); nm.className = 'dfnm'; nm.textContent = String(p.name || '');
    li.appendChild(nm);
    const sk = STATION[String(p.station || '')];
    if (sk) { const st = document.createElement('span'); st.className = 'dfst'; st.textContent = W[sk]; li.appendChild(st); }
    const at = fmtAt(p.created_at);
    if (at) { const t = document.createElement('span'); t.className = 'dfat'; t.textContent = at; li.appendChild(t); }
    return li;
  }

  let drawn = null; // 上一次畫出來的樣子(字串);一樣就不動畫面
  function draw(state, list, why) {
    const sig = JSON.stringify([state, why || '', (list || []).map((p) => [p.id, p.name, p.station, p.created_at])]);
    if (document.hidden || sig === drawn) return; // 藏起來不畫;一樣不動
    drawn = sig;
    const ok = state === 'ok';
    $('dfList').hidden = !ok;
    $('dfForm').hidden = !ok;
    if (state === 'plugin_off') setNote('bad', W.off_t, W.off_d, toPlugins());
    else if (state === 'unavailable') setNote('bad', W.unavail_t, why || '');
    else if (state === 'no_credential') setNote('bad', W.unpaired_t, W.unpaired_d);
    else if (state === 'offline') setNote('bad', W.offline_t, W.offline_d);
    else if (!ok) setNote('bad', W.bad_t, '');
    else $('dfNote').hidden = true;
    if (!ok) return;
    const rows = $('dfRows');
    rows.textContent = '';
    // 新的在上面(API 給的是舊的在前)
    for (const p of list.slice().reverse()) rows.appendChild(rowOf(p));
    $('dfEmpty').hidden = list.length > 0;
  }

  // ── 讀清單:只在開頁、事件、回到前景、建好之後 ──
  let busy = false, again = false;
  async function load() {
    if (document.hidden) return; // 藏起來不讀不畫:回到前景那一下會讀
    if (busy) { again = true; return; }
    busy = true;
    try {
      const r = await call('GET', '/api/v1/dev-flow/projects');
      if (r.ok && r.body && Array.isArray(r.body.projects)) draw('ok', r.body.projects.filter((p) => p && typeof p === 'object'));
      else if (r.status === 409 && r.code === 'plugin_off') draw('plugin_off');
      else if (r.status === 503 && r.code === 'dev_flow_unavailable') draw('unavailable', null, r.message);
      else if (r.status === 401 || r.status === 403) draw('no_credential');
      else if (r.code === 'offline') draw('offline');
      else draw('bad');
    } finally {
      busy = false;
      if (again) { again = false; load(); }
    }
  }

  // ── 建一個專案 ──
  const newKey = () => {
    if (crypto.randomUUID) return crypto.randomUUID();
    const b = new Uint8Array(16); crypto.getRandomValues(b);
    return Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');
  };
  let pending = null; // 連不上的那一次 {name, key}:同一個名字再按就送同一把鑰匙
  let sending = false;
  function say(text, good) { const m = $('dfMsg'); m.textContent = text; m.className = 'dfmsg' + (good ? ' ok' : ''); m.hidden = !text; }
  async function create(ev) {
    ev.preventDefault();
    if (sending) return;
    const name = $('dfName').value.trim(); // 前後的空白不算名字(AIB 會拒)
    if (!name) return say(W.e_empty);
    if ([...name].length > 200) return say(W.e_long);
    const key = pending && pending.name === name ? pending.key : newKey();
    pending = { name, key };
    sending = true; $('dfGo').disabled = true; $('dfGo').textContent = W.going; say('');
    let r;
    try { r = await call('POST', '/api/v1/act', { type: 'dev_flow_project_create', name, idem_key: key }); }
    finally { sending = false; $('dfGo').disabled = false; $('dfGo').textContent = W.go; }
    if (r.code === 'offline') return say(W.e_net); // 不確定有沒有建好:留著同一把鑰匙
    pending = null; // 有回答了(成功或拒絕):下一次是新的一次
    if (r.ok && r.body && r.body.project) {
      $('dfName').value = '';
      say(W.created + String(r.body.project.name || name), true);
      return load();
    }
    if (r.status === 409 && r.code === 'plugin_off') return draw('plugin_off');
    if (r.status === 503 && r.code === 'dev_flow_unavailable') return draw('unavailable', null, r.message);
    if (r.status === 409 && r.code === 'idem_conflict') return say(W.e_conflict);
    if (r.status === 400 && r.code === 'name') return say(W.e_name);
    if (r.status === 403) return say(W.e_page);
    if (r.status === 401) return draw('no_credential');
    return say(W.e_other);
  }

  // ── 事件串流(同 ws.js pushLoop:fetch 讀,要帶憑證,不用 EventSource)──
  const PUSH = { last: '', fails: 0, up: false, off: false, t: 0 };
  function poke() { clearTimeout(PUSH.t); PUSH.t = setTimeout(load, 250); } // 一串事件只讀一次
  async function pushLoop() {
    if (PUSH.off || !token()) return;
    try {
      const h = { Accept: 'text/event-stream', Authorization: 'Bearer ' + token() };
      if (PUSH.last) h['Last-Event-ID'] = PUSH.last;
      const r = await fetch('/api/v1/events/stream', { headers: h, cache: 'no-store', credentials: 'omit' });
      if (r.status === 404 || r.status === 405 || r.status === 501 || r.status === 401 || r.status === 403) { PUSH.off = true; return; } // 沒有這條:只在回到前景時讀
      if (!r.ok || !r.body) throw new Error(String(r.status));
      PUSH.fails = 0;
      if (PUSH.up) poke(); // 斷線又接上:斷著時的事件可能漏了,補讀一次
      PUSH.up = true;
      const rd = r.body.getReader(), dec = new TextDecoder();
      let buf = '';
      for (;;) {
        const { value, done } = await rd.read();
        if (done) break;
        buf += dec.decode(value, { stream: true }).replace(/\r\n/g, '\n');
        let i;
        while ((i = buf.indexOf('\n\n')) >= 0) {
          const blk = buf.slice(0, i); buf = buf.slice(i + 2);
          for (const ln of blk.split('\n')) if (ln.startsWith('id:')) PUSH.last = ln.slice(3).trim();
          if (/^data:/m.test(blk) && blk.includes('"type":"' + EV_CREATED + '"')) poke();
        }
      }
    } catch (e) { /* 斷線:下面重連 */ }
    if (PUSH.off) return;
    setTimeout(pushLoop, Math.min(30000, 1000 * 2 ** Math.min(5, PUSH.fails++)));
  }

  // ── 開頁 ──
  document.documentElement.lang = lang;
  document.title = W.title;
  $('dfTitle').textContent = W.title;
  $('dfBack').textContent = W.back;
  $('dfAllHead').textContent = W.all;
  $('dfEmpty').textContent = W.empty;
  $('dfNewHead').textContent = W.newHead;
  $('dfNameLab').textContent = W.nameLab;
  $('dfGo').textContent = W.go;
  setNote('', W.loading, '');
  $('dfForm').addEventListener('submit', create);
  document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });
  load();
  pushLoop();
})();
