// 每一頁共用的小工具(39ac5 12-15;9ad07 定「做成一個共用小函式，別各寫各的」)。每一頁(含 r40 的框)在其他程式之前載這一份:
// 1. 分頁號 TAB:開頁時隨機 16 位 hex,只在記憶體(001c4 DESIGN-resource-budget §17.1 的 tab)。
//    帶憑證的請求都經 AIB_PAGE.tabH(h) 補上 X-AIB-Tab,aibd 拿來把讀數分到分頁(18992 B6)。不是憑證、不含任何碼。
// 2. 效能報告的共用欄位:page(照路徑對表)、frame、browser / browser_major(§18.1,由 UA 粗分，不送整串 UA)。
// 3. aibd 回的 over 名字 → 白話一行(不把欄位名放上畫面)。
// 4. 沒有 ws.js 的頁(r40 外框 shell、流程頁 flow):perfStart 由這裡每 60 秒量一份、送 page_perf_report。
//    有 ws.js 的頁(主頁、r40 對話框)由 ws.js 自己數重畫並送，不叫 perfStart。
(function (w) {
  'use strict';
  if (w.AIB_PAGE) return; // 同一頁載到兩次:沿用第一份的分頁號
  const TAB = (() => { try { const a = new Uint8Array(8); w.crypto.getRandomValues(a); return Array.from(a, (x) => x.toString(16).padStart(2, '0')).join(''); } catch (e) { return (Date.now().toString(16) + Math.floor(Math.random() * 1e9).toString(16)).padStart(16, '0').slice(-16); } })();
  // 只在有憑證的請求上加(沒憑證的請求 aibd 不分頁)
  const tabH = (h) => { if (h && h.Authorization) h['X-AIB-Tab'] = TAB; return h; };
  function page(path) {
    const p = String(path || '');
    if (/\/r40\/chat\.html$/.test(p)) return 'chat';
    if (/\/r40\/shell\.html$/.test(p)) return 'shell';
    if (/\/r40\/flow\.html$/.test(p)) return 'flow';
    if (/^\/(?:index\.html)?$/.test(p)) return 'home';
    return 'other';
  }
  function frame(x) { try { return x.self !== x.top ? 'inner' : 'top'; } catch (e) { return 'inner'; } }
  // WebView2 看 window.chrome.webview;WKWebView(Mac 的 AIB 視窗)沒有 Version/…Safari/ 那段
  function browser(ua, x) {
    const u = String(ua || ''), m = (re) => { const r = re.exec(u); return r ? Math.min(999, Number(r[1])) : null; };
    if (x && x.chrome && x.chrome.webview) return ['webview2', m(/Edg\/(\d+)/)];
    if (/Edg(?:e|A|iOS)?\/\d/.test(u)) return ['edge', m(/Edg(?:e|A|iOS)?\/(\d+)/)];
    if (/(?:Firefox|FxiOS)\/\d/.test(u)) return ['firefox', m(/(?:Firefox|FxiOS)\/(\d+)/)];
    if (/(?:Chrome|CriOS)\/\d/.test(u)) return [/OPR\/|Opera|Vivaldi|SamsungBrowser|YaBrowser|Whale\//.test(u) || (x && x.navigator && x.navigator.brave) ? 'chromium_other' : 'chrome', m(/(?:Chrome|CriOS)\/(\d+)/)];
    if (/AppleWebKit\//.test(u)) return /Version\/\d+[^ ]* (?:Mobile\/\S+ )?Safari\//.test(u) ? ['safari', m(/Version\/(\d+)/)] : ['webview_wk', null];
    return ['other', null];
  }
  const cap = (n, hi) => Math.max(0, Math.min(hi, Math.round(n)));
  const SAY = {
    'zh-TW': { names: { heap_mb: '記憶體用量', dom_nodes: '畫面元件總數', renders_per_min: '每分鐘重畫次數', nodes_added_per_min: '每分鐘新增的畫面元件', long_tasks: '卡住的次數', long_task_ms: '卡住的時間', render_ms: '重畫花的時間', timeline_rows: '對話列數', renderer_mb: '視窗的記憶體用量', gets_per_min: '每分鐘讀取次數' }, other: '效能數字', sep: '、', line: (s) => `這一頁的${s}一直在漲 · 重新整理這一頁就可以放掉` },
    en: { names: { heap_mb: 'memory use', dom_nodes: 'element count', renders_per_min: 'redraws per minute', nodes_added_per_min: 'elements added per minute', long_tasks: 'number of freezes', long_task_ms: 'time frozen', render_ms: 'redraw time', timeline_rows: 'conversation rows', renderer_mb: 'window memory', gets_per_min: 'reads per minute' }, other: 'performance numbers', sep: ', ', line: (s) => `This page's ${s} keeps rising · reloading this page frees it` },
    ja: { names: { heap_mb: 'メモリ使用量', dom_nodes: '要素の総数', renders_per_min: '1 分あたりの描き直し', nodes_added_per_min: '1 分あたりの追加要素', long_tasks: '固まった回数', long_task_ms: '固まった時間', render_ms: '描き直しの時間', timeline_rows: '会話の行数', renderer_mb: 'ウィンドウのメモリ', gets_per_min: '1 分あたりの読み込み' }, other: 'パフォーマンスの数値', sep: '、', line: (s) => `このページの${s}が増え続けています · ページを再読み込みすると解放されます` },
    ko: { names: { heap_mb: '메모리 사용량', dom_nodes: '요소 총수', renders_per_min: '1분당 다시 그린 횟수', nodes_added_per_min: '1분당 추가된 요소', long_tasks: '멈춘 횟수', long_task_ms: '멈춘 시간', render_ms: '다시 그리는 시간', timeline_rows: '대화 줄 수', renderer_mb: '창 메모리', gets_per_min: '1분당 읽기 횟수' }, other: '성능 수치', sep: ', ', line: (s) => `이 페이지의 ${s}이(가) 계속 늘고 있습니다 · 페이지를 새로 고치면 풀립니다` },
  };
  const langOf = (l) => { const s = String(l || ''); return SAY[s] ? s : /^en/i.test(s) ? 'en' : /^ja/i.test(s) ? 'ja' : /^ko/i.test(s) ? 'ko' : 'zh-TW'; };
  // over 名字 → 一行白話;不認得的名字寫「效能數字」(同一句只寫一次)
  function overLine(over, lang) { const s = SAY[langOf(lang)]; return s.line([...new Set((over || []).map((k) => s.names[k] || s.other))].join(s.sep)); }

  // ---------- 沒有 ws.js 的頁:自己量、自己送 ----------
  const P = { on: false, born: Date.now(), r: 0, rms: 0, nodes: 0, long: 0, lt: 0, ltOk: false, r0: 0, rm0: 0, n0: 0, l0: 0, lt0: 0, over: [], log: [], acts: null, box: null };
  const now = () => (w.performance && w.performance.now ? w.performance.now() : Date.now());
  function sample(t) {
    const d = w.document, mem = w.performance && w.performance.memory ? w.performance.memory : null, br = browser(w.navigator && w.navigator.userAgent, w), lt = P.ltOk;
    const s = {
      tab: TAB, page: page(w.location && w.location.pathname), frame: frame(w),
      heap_mb: mem ? cap(mem.usedJSHeapSize / 1048576, 65536) : null, heap_limit_mb: mem ? cap(mem.jsHeapSizeLimit / 1048576, 65536) : null,
      dom_nodes: cap(d ? d.getElementsByTagName('*').length : 0, 5000000),
      renders_per_min: cap(P.r - P.r0, 100000), nodes_added_per_min: cap(P.nodes - P.n0, 50000000),
      long_tasks: lt ? cap(P.lt - P.lt0, 100000) : null, long_task_ms: lt ? cap(P.long - P.l0, 60000) : null,
      open_min: cap((t - P.born) / 60000 - 0.5, 100000), render_ms: cap(P.rms - P.rm0, 60000),
      timeline_rows: 0, probe: null, browser: br[0], browser_major: br[1],
    };
    P.r0 = P.r; P.rm0 = P.rms; P.n0 = P.nodes; P.l0 = P.long; P.lt0 = P.lt;
    return s;
  }
  // 提示：只照 aibd 回的 over;點一下收起，下一份回來沒有就收
  function paint() {
    const d = w.document; let b = P.box;
    if (!P.over.length) { if (b) b.hidden = true; return; }
    if (!b) {
      b = P.box = d.createElement('div'); b.className = 'perfnote'; b.setAttribute('role', 'status');
      Object.assign(b.style, { position: 'fixed', right: '12px', bottom: '12px', zIndex: '9000', maxWidth: 'min(560px, calc(100vw - 24px))', padding: '10px 14px', borderRadius: '12px', background: '#1a1d24', color: '#eee', border: '1px solid #e6b93a', font: '13px/1.5 system-ui, sans-serif', cursor: 'pointer' });
      b.addEventListener('click', () => { b.hidden = true; }); d.body.appendChild(b);
    }
    b.hidden = false; b.textContent = overLine(P.over, d.documentElement.lang);
  }
  async function tick(token) {
    const s = sample(Date.now());
    P.log.push(Object.assign({ at: new Date().toISOString() }, s)); if (P.log.length > 60) P.log.shift();
    const t = token(); if (!t) return null; const h = tabH({ Accept: 'application/json', Authorization: 'Bearer ' + t });
    try {
      if (P.acts === null) { const r = await w.fetch('/api/v1/version', { headers: h, cache: 'no-store', credentials: 'omit' }); const j = r.ok ? await r.json() : {}; const c = j && j.capabilities; P.acts = c && Array.isArray(c.acts) ? c.acts : []; }
      if (!P.acts.includes('page_perf_report')) return null; // 這版 aibd 還不收：只留在這一頁(__aibPerf.log)
      h['Content-Type'] = 'application/json';
      const r = await w.fetch('/api/v1/act', { method: 'POST', headers: h, body: JSON.stringify(Object.assign({ type: 'page_perf_report' }, s)), cache: 'no-store', credentials: 'omit' });
      const j = await r.json().catch(() => ({}));
      if (r.ok) { P.over = Array.isArray(j.over) ? j.over.filter((k) => typeof k === 'string').slice(0, 12) : []; try { paint(); } catch (e) { /* 提示壞了不擋頁面 */ } }
      return r.status;
    } catch (e) { return null; }
  }
  // o.tok:讀憑證的函式(這一頁自己的);o.draw:這一頁整塊重畫的全域函式名(shell.js / flow.js 的 draw),包一層數次數與毫秒
  function perfStart(o) {
    if (P.on || !o || typeof o.tok !== 'function') return false; P.on = true;
    const name = o.draw, f = name && w[name];
    if (typeof f === 'function') w[name] = function () { const t0 = now(); try { return f.apply(this, arguments); } finally { P.r++; P.rms += now() - t0; } };
    if (typeof w.MutationObserver === 'function' && w.document) new w.MutationObserver((ms) => { let n = 0; for (const m of ms) for (const x of m.addedNodes) n += 1 + (x.getElementsByTagName ? x.getElementsByTagName('*').length : 0); P.nodes += n; }).observe(w.document.documentElement, { childList: true, subtree: true });
    try { if (typeof w.PerformanceObserver === 'function' && (w.PerformanceObserver.supportedEntryTypes || []).includes('longtask')) { new w.PerformanceObserver((l) => { for (const e of l.getEntries()) { P.long += e.duration; P.lt++; } }).observe({ type: 'longtask', buffered: true }); P.ltOk = true; } } catch (e) { /* 不支援:送 null */ }
    setInterval(() => { tick(o.tok); }, 60000);
    w.__aibPerf = { get log() { return P.log.slice(); }, get now() { return { tab: TAB, renders: P.r, nodes: P.nodes, render_ms: Math.round(P.rms), long_tasks: P.ltOk ? P.lt : null }; }, sample: () => tick(o.tok) };
    return true;
  }
  // ---------- 頁面開著時配對失效 / 連不上(b58db 12-17;9ad07 插件,真人遇到「整個卡死」)----------
  // 每一框都經這裡的 fetch:同源 /api/ 帶 Bearer 的請求，這一頁「讀成功過」之後才看:
  // - 回 401 ⇒ 用同一把憑證問一次 /api/v1/pair/status;也是 401 才算配對失效(單一支 act 的 401、403、404 一律照原樣交回呼叫的人)。
  //   失效 ⇒ 每一框之後的 /api/ 請求都不送(交回一個不會結束的 Promise:等著的輪詢就停在那裡，不再打),最外框整頁蓋上說明 +「重新配對」。
  // - 連不上(fetch 丟錯，不是中止)⇒ 最外框上方一條「連不上 AIB,可能正在換新版」;之後任何一次有回應就收掉。
  // 開頁第一次就 401(還沒讀成功過)照原樣交回:r40 外框 toPair() 直接去配對畫面。/api/v1/pair/ 底下的不看(配對畫面自己處理過期 / 取消)。
  // 「重新配對」:先收各框交來的草稿(keep 登記的)放進這個分頁的 sessionStorage(30 分鐘內、讀一次就刪),拿掉憑證，整頁去配對畫面;
  // 配好回來各框用 kept() 拿回去。草稿只放這個分頁自己的 sessionStorage,不送出去。
  // 配對有帶過去的換版(aeb5c VERIFY-r44swap;9ad07 12-18):r40 外框沒有自己的新版檢查 ⇒ 經過這裡的 /api/v1/version 回覆都看一眼
  // (外框開頁那次、對話框 ws.js verCheck、斷線接回時最外框自己讀一次);version / local_label / preview_version 跟開頁時不同 = 換了版,
  // r40 的頁就自動換到新畫面:先等各框登記的「正在送出」(busy)都送完,草稿照上面收好,再重新載入。只是 aibd 重開(版本沒變)不換。
  const AUTH = { ok: false, lost: false, down: false, keep: new Map(), busy: new Map(), box: null, bar: null, probe: new Map(), ver: null, swap: false, hold: '', busyAt: 0, plan: null, held: false };
  // 草稿放在這個分頁的 sessionStorage(同源的框都讀得到)⇒ 同源的框裡若放 AI 或客戶寫的 HTML,一定要 sandbox 且不給 allow-same-origin,
  // 不然那段 HTML 讀得到草稿和 aib.page_credential(afb95 M2;現在 r40 沒有這種框,之後加的人照這條)
  const KEEP_KEY = 'aib.relogin.keep', KEEP_MS = 30 * 60 * 1000, KEEP_MAX = 200000;
  const RL = {
    'zh-TW': { h: '這個分頁要重新配對一次', p: '配對已經失效(常見的原因:AIB 剛換好新版)。打到一半的字會留著,配好後回到原來的格子。', b: '重新配對', down: '連不上 AIB,可能正在換新版,等一下會自己回來', swap: 'AIB 換好新版了,正在換到新畫面…', secret: '有 {n} 段像密碼或鑰匙沒有留,請重貼。', long: '有 {n} 份字太長沒有留,請先複製。', copy: '先回去複製', swapHeld: 'AIB 換好新版了。', sSecret: '有 {n} 段像密碼的字不會留,先複製再按。', sLong: '有 {n} 份字太長不會留,先複製再按。', busy: '還有東西在送出或上傳,好了會自己換;也可以現在換。', now: '現在換' },
    en: { h: 'This tab needs to pair again', p: 'The pairing is no longer valid (a common reason: AIB was just updated). Anything you were typing is kept and goes back into its box after pairing.', b: 'Pair again', down: 'Cannot reach AIB. It may be updating and will come back by itself shortly', swap: 'AIB has been updated. Switching to the new screen…', secret: '{n} piece(s) that look like a password or key were not kept; please paste them again.', long: '{n} draft(s) were too long to keep; please copy them first.', copy: 'Go back and copy first', swapHeld: 'AIB has been updated.', sSecret: '{n} piece(s) that look like a password will not be kept; copy them before you press.', sLong: '{n} draft(s) are too long to keep; copy them before you press.', busy: 'Something is still sending or uploading; the screen switches by itself when it is done, or you can switch now.', now: 'Switch now' },
    ja: { h: 'このタブはもう一度ペアリングが必要です', p: 'ペアリングが無効になりました(よくある理由:AIB が新しい版に入れ替わったばかり)。入力途中の文字は残り、ペアリング後に元の欄へ戻ります。', b: 'もう一度ペアリング', down: 'AIB につながりません。新しい版に入れ替え中かもしれません。少しすると自動で戻ります', swap: 'AIB が新しい版になりました。新しい画面に切り替えています…', secret: 'パスワードや鍵のように見える {n} か所は残していません。もう一度貼り付けてください。', long: '長すぎて残せなかった入力が {n} 件あります。先にコピーしてください。', copy: '戻ってコピーする', swapHeld: 'AIB が新しい版になりました。', sSecret: 'パスワードのように見える {n} か所は残りません。コピーしてから押してください。', sLong: '長すぎて残せない入力が {n} 件あります。コピーしてから押してください。', busy: 'まだ送信中かアップロード中です。終わると自動で切り替わります。今すぐ切り替えることもできます。', now: '今すぐ切り替え' },
    ko: { h: '이 탭은 다시 페어링해야 합니다', p: '페어링이 더 이상 유효하지 않습니다(흔한 이유: AIB가 방금 새 버전으로 바뀜). 입력 중이던 글은 남아 있고 페어링 후 원래 칸으로 돌아갑니다.', b: '다시 페어링', down: 'AIB에 연결할 수 없습니다. 새 버전으로 바꾸는 중일 수 있으며 잠시 후 저절로 돌아옵니다', swap: 'AIB가 새 버전으로 바뀌었습니다. 새 화면으로 바꾸는 중…', secret: '비밀번호나 키처럼 보이는 {n}곳은 남기지 않았습니다. 다시 붙여 넣으세요.', long: '너무 길어서 남기지 못한 입력이 {n}건 있습니다. 먼저 복사하세요.', copy: '돌아가서 먼저 복사', swapHeld: 'AIB가 새 버전으로 바뀌었습니다.', sSecret: '비밀번호처럼 보이는 {n}곳은 남지 않습니다. 복사한 뒤 누르세요.', sLong: '너무 길어서 남지 않는 입력이 {n}건 있습니다. 복사한 뒤 누르세요.', busy: '아직 보내거나 올리는 중입니다. 끝나면 저절로 바뀌며, 지금 바꿀 수도 있습니다.', now: '지금 바꾸기' },
  };
  const rl = (d) => { const l = String((d && d.documentElement && d.documentElement.lang) || ''); return RL[l] || RL[/^en/i.test(l) ? 'en' : /^ja/i.test(l) ? 'ja' : /^ko/i.test(l) ? 'ko' : 'zh-TW']; };
  const apiPath = (u) => { try { const x = new URL(String(u && typeof u === 'object' && 'url' in u ? u.url : u), w.location.href); return x.origin === w.location.origin && x.pathname.startsWith('/api/') ? x.pathname : ''; } catch (e) { return ''; } };
  const bearer = (i) => { const h = i && i.headers; if (!h) return ''; const v = typeof h.get === 'function' ? h.get('Authorization') : h.Authorization || h.authorization; return /^Bearer [^\s]+$/.test(String(v || '')) ? String(v) : ''; };
  // 同源的最外框(它也載了這一份);拿不到就自己這一框當最外框
  const topA = () => { try { const t = w.top; if (t && t !== w && t.AIB_PAGE && t.AIB_PAGE._auth) return t.AIB_PAGE._auth; } catch (e) { /* 跨來源 */ } return null; };
  const eachA = (x, f) => { try { if (x.AIB_PAGE && x.AIB_PAGE._auth) f(x.AIB_PAGE._auth.A); } catch (e) { /* 跨來源的框不管 */ } let n = 0; try { n = x.frames.length; } catch (e) { n = 0; } for (let k = 0; k < n; k++) eachA(x.frames[k], f); };
  const never = () => new Promise(() => { /* 配對失效：不送、也不結束 */ });
  // 淺色主題(r40 :root[data-theme=light];cream 也算淺)跟著換;讀不到主題 = 深色(b58db 12-18 afb95 / aeb5c)
  const COL = {
    dark: { bg: '#0e1014', card: '#1a1d24', text: '#eee', dim: '#cfd3da', line: '#e6b93a', btn: '#e6b93a', btnText: '#1a1d24', warn: '#ffb4a8' },
    light: { bg: '#f4f5f7', card: '#fff', text: '#1b1e24', dim: '#5a6170', line: '#b8891a', btn: '#8a6510', btnText: '#fff', warn: '#b3362d' },
  };
  const col = (d) => { let t = ''; try { t = String((d && d.documentElement && d.documentElement.dataset.theme) || ''); } catch (e) { t = ''; } return /^(light|cream)$/.test(t) ? COL.light : COL.dark; };
  // 上方那一條(連不上 / 換好新版);有 go = 帶一顆按鈕(像密碼的字不留、一直在忙、配對失效先回去複製)
  function paintBar() {
    const d = w.document; let b = AUTH.bar;
    const on = AUTH.lost ? AUTH.held : AUTH.down || AUTH.swap;
    if (!on) { if (b) b.hidden = true; return; }
    const c = col(d), t = rl(d);
    if (!b) {
      // 72px:在 r40 上方那一排按鈕下面,不蓋住(b58db 12-18 實走截圖)
      b = AUTH.bar = d.createElement('div'); b.className = 'aibdown'; b.setAttribute('role', 'status');
      d.body.appendChild(b);
    }
    Object.assign(b.style, { position: 'fixed', top: '72px', left: '50%', transform: 'translateX(-50%)', zIndex: '9500', maxWidth: 'min(640px, calc(100vw - 24px))', padding: '8px 16px', borderRadius: '999px', background: c.card, color: c.text, border: '1px solid ' + c.line, font: '13px/1.5 system-ui, sans-serif', display: 'flex', gap: '12px', alignItems: 'center', flexWrap: 'wrap', justifyContent: 'center' });
    b.hidden = false; b.textContent = '';
    const msg = d.createElement('span');
    let go = null, label = '';
    if (AUTH.lost) { msg.textContent = t.h + ' ' + heldLine(t, AUTH.plan); go = relogin; label = t.b; }
    else if (AUTH.swap && AUTH.hold) { msg.textContent = [t.swapHeld, AUTH.plan && AUTH.plan.secret ? t.sSecret.replace('{n}', AUTH.plan.secret) : '', AUTH.plan && AUTH.plan.long ? t.sLong.replace('{n}', AUTH.plan.long) : '', AUTH.hold === 'busy' ? t.busy : ''].filter(Boolean).join(' '); go = swapGo; label = t.now; }
    else msg.textContent = AUTH.swap ? t.swap : t.down;
    if (!go) { b.textContent = msg.textContent; return; }
    b.appendChild(msg);
    {
      const k = d.createElement('button'); k.type = 'button'; k.className = 'aibdown-go'; k.textContent = label;
      Object.assign(k.style, { minHeight: '32px', padding: '0 16px', borderRadius: '999px', border: '0', background: c.btn, color: c.btnText, font: '600 13px/1 system-ui, sans-serif', cursor: 'pointer' });
      k.addEventListener('click', go); b.appendChild(k);
    }
  }
  // 各框登記的草稿先算一遍(不寫):收得下的、像密碼沒留的段數、太長沒留的份數
  //   keep 登記的函式可以交回 { v, secret }:v = 要留的,secret = 像密碼或鑰匙、沒放進 v 的段數(ws.js 用 SECRETISH 一段一段看)
  function plan() {
    const keep = {}; let n = 0, secret = 0, long = 0;
    eachA(w, (a) => {
      for (const [k, f] of a.keep) {
        try {
          let v = f();
          if (v && typeof v === 'object' && Object.prototype.hasOwnProperty.call(v, 'v') && typeof v.secret === 'number') { secret += Math.max(0, Math.floor(v.secret)); v = v.v; }
          if (v == null) continue;
          const s = JSON.stringify(v);
          if (!s) continue;
          if (n + s.length <= KEEP_MAX) { keep[k] = v; n += s.length; } else long += 1;
        } catch (e) { /* 這一份收不到就算了 */ }
      }
    });
    return { keep, secret, long };
  }
  const heldLine = (t, p) => [p && p.secret ? t.secret.replace('{n}', p.secret) : '', p && p.long ? t.long.replace('{n}', p.long) : ''].filter(Boolean).join(' ');
  // 收進這個分頁(重新配對、換到新畫面都走這裡);像密碼的、太長的不收(上面已經先說了)
  function stash() {
    const p = plan();
    try { if (Object.keys(p.keep).length) w.sessionStorage.setItem(KEEP_KEY, JSON.stringify({ at: Date.now(), v: p.keep })); } catch (e) { /* 存不了照樣走 */ }
  }
  function relogin() {
    stash();
    try { w.sessionStorage.removeItem('aib.page_credential'); } catch (e) { /* 拿不掉照樣去配對 */ }
    const r40 = /^\/r40\//.test(w.location.pathname), h = /^#pv=[A-Za-z0-9_-]{43}$/.test(w.location.hash || '') ? w.location.hash : '';
    w.location.replace(r40 ? '/?to=r40' + h : '/');
  }
  // 配對失效:整頁蓋上。有像密碼 / 太長沒留的 ⇒ 按「重新配對」之前就寫出來,另給「先回去複製」:收成上方一條(帶「重新配對」),底下的字可以選、可以複製
  function paintLost() {
    const d = w.document; if (AUTH.box || !d.body) return;
    AUTH.plan = plan(); AUTH.held = false; paintBar();
    const c = col(d), t = rl(d), b = AUTH.box = d.createElement('div'), card = d.createElement('div'), h = d.createElement('h2'), p = d.createElement('p'), k = d.createElement('button');
    b.className = 'aiblost'; b.setAttribute('role', 'alertdialog'); b.setAttribute('aria-modal', 'true'); b.setAttribute('aria-labelledby', 'aiblost-h');
    Object.assign(b.style, { position: 'fixed', inset: '0', zIndex: '9600', display: 'flex', alignItems: 'center', justifyContent: 'center', background: c.bg, color: c.text, font: '15px/1.6 system-ui, sans-serif' });
    Object.assign(card.style, { maxWidth: 'min(520px, calc(100vw - 40px))', padding: '28px 30px', borderRadius: '16px', background: c.card, border: '1px solid ' + c.line, textAlign: 'center' });
    h.id = 'aiblost-h'; h.textContent = t.h; Object.assign(h.style, { margin: '0 0 10px', font: '600 20px/1.4 system-ui, sans-serif' });
    p.textContent = t.p; Object.assign(p.style, { margin: '0 0 20px', color: c.dim });
    card.append(h, p);
    const held = heldLine(t, AUTH.plan);
    if (held) { const q = d.createElement('p'); q.className = 'aiblost-held'; q.textContent = held; Object.assign(q.style, { margin: '-8px 0 20px', color: c.warn, fontWeight: '600' }); card.appendChild(q); }
    k.type = 'button'; k.className = 'aiblost-go'; k.textContent = t.b; Object.assign(k.style, { minHeight: '44px', padding: '0 26px', borderRadius: '10px', border: '0', background: c.btn, color: c.btnText, font: '600 15px/1 system-ui, sans-serif', cursor: 'pointer' });
    k.addEventListener('click', relogin); card.appendChild(k);
    if (held) {
      const m = d.createElement('button'); m.type = 'button'; m.className = 'aiblost-copy'; m.textContent = t.copy;
      Object.assign(m.style, { minHeight: '44px', padding: '0 20px', marginLeft: '10px', borderRadius: '10px', border: '1px solid ' + c.line, background: 'transparent', color: c.text, font: '600 15px/1 system-ui, sans-serif', cursor: 'pointer' });
      m.addEventListener('click', () => { b.hidden = true; AUTH.held = true; paintBar(); });
      card.appendChild(m);
    }
    b.appendChild(card); d.body.appendChild(b); try { k.focus(); } catch (e) { /* 焦點給不了不擋 */ }
  }
  const A = {
    keep: AUTH.keep, busy: AUTH.busy, get ok() { return AUTH.ok; }, get lost() { return AUTH.lost; },
    lost1() { AUTH.lost = true; AUTH.down = false; },
    // 只在最外框跑:每一框都停，最外框整頁蓋上
    onLost() { eachA(w, (a) => a.lost1()); paintLost(); },
    onDown(on, b) { if (AUTH.lost || AUTH.down === on) return; AUTH.down = on; paintBar(); if (!on && b) w.fetch('/api/v1/version', { headers: tabH({ Accept: 'application/json', Authorization: b }), cache: 'no-store', credentials: 'omit' }).catch(() => null); },
    // 經過的 /api/v1/version:第一份當基準;之後不同 = 換了版(只在 r40 的頁自動換)
    onVer(v) {
      if (!v || typeof v !== 'object' || AUTH.lost) return;
      const id = [v.version, v.local_label, v.preview_version].map((x) => (x == null ? '' : String(x))).join('|');
      if (AUTH.ver === null) { AUTH.ver = id; return; }
      if (id === AUTH.ver || AUTH.swap || !/^\/r40\//.test(w.location.pathname)) return;
      AUTH.swap = true; AUTH.busyAt = 0; paintBar(); swapNow();
    },
    // 對話框看到回應的 x-aibd-build 換了(ws.js newBuild;aeb5c M1):跟上面同一套、同一次(onVer 先到就不再走);只在 r40 的頁接,接了回 true
    onBuild() {
      if (AUTH.lost) return true; // 配對失效那一套會收草稿、重新配對
      if (!/^\/r40\//.test(w.location.pathname)) return false;
      if (!AUTH.swap) { AUTH.swap = true; AUTH.busyAt = 0; paintBar(); swapNow(); }
      return true;
    },
  };
  // 換到新畫面(9ad07 q_bceb9a6c):
  // - 有像密碼的草稿(或太長收不下的)⇒ 不自動換:上方一條「AIB 換好新版了」+ 有幾段不會留 +「現在換」;按了才收(不含那幾段)、重新載入。
  // - 各框登記的「正在忙」(送出中、標註視窗開著、附件上傳中 / 貼了還沒送)都好了才換;一直忙到 BUSY_MS 就同樣改給「現在換」(之後忙完還是自己換)。
  //   等的時候只在這一頁看(不打 aibd)。
  const BUSY_MS = 60 * 1000;
  function swapNow() {
    if (AUTH.lost || AUTH.hold === 'held') return;
    AUTH.plan = plan();
    if (AUTH.plan.secret || AUTH.plan.long) { AUTH.hold = 'held'; paintBar(); return; }
    let busy = false; eachA(w, (a) => { for (const f of a.busy.values()) { try { if (f()) busy = true; } catch (e) { /* 讀不到當不忙 */ } } });
    if (busy) {
      if (!AUTH.busyAt) AUTH.busyAt = Date.now();
      if (!AUTH.hold && Date.now() - AUTH.busyAt >= BUSY_MS) { AUTH.hold = 'busy'; paintBar(); }
      setTimeout(swapNow, 500); return;
    }
    swapGo();
  }
  function swapGo() { stash(); w.location.reload(); }
  const T = () => { const t = topA(); return t ? t.A : A; };
  const seen = () => AUTH.ok || (topA() ? topA().A.ok : false);
  // 每把憑證各問一次(同一把同時多個 401 共用一次;不同框拿不同憑證時各自問)(afb95 L3)
  const probe = (b) => { let q = AUTH.probe.get(b); if (!q) { q = F0('/api/v1/pair/status', { headers: tabH({ Accept: 'application/json', Authorization: b }), cache: 'no-store', credentials: 'omit' }).then((r) => r.status === 401, () => false).finally(() => { AUTH.probe.delete(b); }); AUTH.probe.set(b, q); } return q; };
  const F0 = typeof w.fetch === 'function' ? w.fetch.bind(w) : null;
  if (F0) w.fetch = function (u, i) {
    const path = apiPath(u);
    if (!path || path.startsWith('/api/v1/pair/')) return F0(u, i);
    if (AUTH.lost) return never();
    const b = bearer(i);
    return F0(u, i).then((r) => {
      T().onDown(false, b); // 有回應 = 連得上;剛接回 ⇒ 最外框讀一次版本
      if (path === '/api/v1/version' && r.ok && typeof r.clone === 'function') r.clone().json().then((v) => T().onVer(v), () => null);
      if (r.status !== 401) { if (b && r.ok) AUTH.ok = true; return r; }
      if (!b || !seen() || AUTH.lost) return r;
      return probe(b).then((gone) => { if (!gone) return r; T().onLost(); return never(); });
    }, (e) => { if (b && seen() && !AUTH.lost && e && e.name === 'TypeError') T().onDown(true); throw e; }); // 只有 TypeError(網路斷)算連不上;中止、逾時(AbortError / TimeoutError)不算(afb95)
  };
  // 草稿：各框登記「要留的東西」(重新配對前收);配好回來拿一次(拿了就刪)
  // ws.js 看到 aibd 換了版:交給最外框(同源拿得到;拿不到 = 自己這一框當最外框)。回 false = 這裡不換,呼叫的人自己收草稿再 reload
  function newBuild() { return T().onBuild() === true; }
  function keep(name, f) { if (typeof name === 'string' && typeof f === 'function') AUTH.keep.set(name, f); }
  function busy(name, f) { if (typeof name === 'string' && typeof f === 'function') AUTH.busy.set(name, f); }
  function kept(name) {
    try {
      const j = JSON.parse(w.sessionStorage.getItem(KEEP_KEY) || 'null'); if (!j || typeof j !== 'object' || !j.v) return null;
      if (!(Date.now() - Number(j.at) < KEEP_MS)) { w.sessionStorage.removeItem(KEEP_KEY); return null; }
      const v = Object.prototype.hasOwnProperty.call(j.v, name) ? j.v[name] : null; delete j.v[name];
      if (Object.keys(j.v).length) w.sessionStorage.setItem(KEEP_KEY, JSON.stringify(j)); else w.sessionStorage.removeItem(KEEP_KEY);
      return v;
    } catch (e) { return null; }
  }
  // 開頁就把過期(30 分鐘)或壞掉的草稿刪掉,不等有人來拿(afb95 L1)
  try { const j = JSON.parse(w.sessionStorage.getItem(KEEP_KEY) || 'null'); if (j !== null && !(j && typeof j === 'object' && j.v && Date.now() - Number(j.at) < KEEP_MS)) w.sessionStorage.removeItem(KEEP_KEY); } catch (e) { try { w.sessionStorage.removeItem(KEEP_KEY); } catch (e2) { /* 讀不到 sessionStorage */ } }
  // 這一頁開在哪一種電腦(39ac5 預覽 3,9ad07):照瀏覽器說的平台判斷,認不出來回 '' —— 寫「這台電腦」,不猜 Mac(外框右上角、示意稿的 #os 只留給示意稿)
  const os = () => { const n = w.navigator || {}, p = String(n.platform || ''); return /^Win/i.test(p) ? 'win' : /^Mac/i.test(p) ? 'mac' : ''; }; // 只看 navigator.platform(Win32 / MacIntel / Linux …),不讀整串瀏覽器字(perf_no_raw_ua)
  // 每一家 AI 是哪家公司做的(= 內容會送到哪家公司);對話框的安裝卡、開席的窗、換品牌的窗都用這一份
  const MAKER = { claude: 'Anthropic', codex: 'OpenAI', copilot: 'GitHub', grok: 'xAI', agy: 'Google' };
  w.AIB_PAGE = { TAB, tabH, os, MAKER, page, frame, browser, cap, overLine, perfStart, keep, kept, busy, newBuild, _auth: { A, paintLost, relogin, probe, swapNow, stash }, _t: { sample, tick, P } };
})(window);
