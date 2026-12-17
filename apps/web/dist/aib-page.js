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
  const AUTH = { ok: false, lost: false, down: false, keep: new Map(), busy: new Map(), box: null, bar: null, probe: null, ver: null, swap: false };
  const KEEP_KEY = 'aib.relogin.keep', KEEP_MS = 30 * 60 * 1000, KEEP_MAX = 200000;
  const RL = {
    'zh-TW': { h: '這個分頁要重新配對一次', p: '配對已經失效(常見的原因:AIB 剛換好新版)。打到一半的字會留著,配好後回到原來的格子。', b: '重新配對', down: '連不上 AIB,可能正在換新版,等一下會自己回來', swap: 'AIB 換好新版了,正在換到新畫面…' },
    en: { h: 'This tab needs to pair again', p: 'The pairing is no longer valid (a common reason: AIB was just updated). Anything you were typing is kept and goes back into its box after pairing.', b: 'Pair again', down: 'Cannot reach AIB. It may be updating and will come back by itself shortly', swap: 'AIB has been updated. Switching to the new screen…' },
    ja: { h: 'このタブはもう一度ペアリングが必要です', p: 'ペアリングが無効になりました(よくある理由:AIB が新しい版に入れ替わったばかり)。入力途中の文字は残り、ペアリング後に元の欄へ戻ります。', b: 'もう一度ペアリング', down: 'AIB につながりません。新しい版に入れ替え中かもしれません。少しすると自動で戻ります', swap: 'AIB が新しい版になりました。新しい画面に切り替えています…' },
    ko: { h: '이 탭은 다시 페어링해야 합니다', p: '페어링이 더 이상 유효하지 않습니다(흔한 이유: AIB가 방금 새 버전으로 바뀜). 입력 중이던 글은 남아 있고 페어링 후 원래 칸으로 돌아갑니다.', b: '다시 페어링', down: 'AIB에 연결할 수 없습니다. 새 버전으로 바꾸는 중일 수 있으며 잠시 후 저절로 돌아옵니다', swap: 'AIB가 새 버전으로 바뀌었습니다. 새 화면으로 바꾸는 중…' },
  };
  const rl = (d) => { const l = String((d && d.documentElement && d.documentElement.lang) || ''); return RL[l] || RL[/^en/i.test(l) ? 'en' : /^ja/i.test(l) ? 'ja' : /^ko/i.test(l) ? 'ko' : 'zh-TW']; };
  const apiPath = (u) => { try { const x = new URL(String(u && typeof u === 'object' && 'url' in u ? u.url : u), w.location.href); return x.origin === w.location.origin && x.pathname.startsWith('/api/') ? x.pathname : ''; } catch (e) { return ''; } };
  const bearer = (i) => { const h = i && i.headers; if (!h) return ''; const v = typeof h.get === 'function' ? h.get('Authorization') : h.Authorization || h.authorization; return /^Bearer [^\s]+$/.test(String(v || '')) ? String(v) : ''; };
  // 同源的最外框(它也載了這一份);拿不到就自己這一框當最外框
  const topA = () => { try { const t = w.top; if (t && t !== w && t.AIB_PAGE && t.AIB_PAGE._auth) return t.AIB_PAGE._auth; } catch (e) { /* 跨來源 */ } return null; };
  const eachA = (x, f) => { try { if (x.AIB_PAGE && x.AIB_PAGE._auth) f(x.AIB_PAGE._auth.A); } catch (e) { /* 跨來源的框不管 */ } let n = 0; try { n = x.frames.length; } catch (e) { n = 0; } for (let k = 0; k < n; k++) eachA(x.frames[k], f); };
  const never = () => new Promise(() => { /* 配對失效：不送、也不結束 */ });
  function paintBar() {
    const d = w.document; let b = AUTH.bar;
    if (!(AUTH.down || AUTH.swap) || AUTH.lost) { if (b) b.hidden = true; return; }
    if (!b) {
      // 72px:在 r40 上方那一排按鈕下面,不蓋住(b58db 12-18 實走截圖)
      b = AUTH.bar = d.createElement('div'); b.className = 'aibdown'; b.setAttribute('role', 'status');
      Object.assign(b.style, { position: 'fixed', top: '72px', left: '50%', transform: 'translateX(-50%)', zIndex: '9500', maxWidth: 'min(640px, calc(100vw - 24px))', padding: '8px 16px', borderRadius: '999px', background: '#1a1d24', color: '#eee', border: '1px solid #e6b93a', font: '13px/1.5 system-ui, sans-serif' });
      d.body.appendChild(b);
    }
    b.hidden = false; b.textContent = AUTH.swap ? rl(d).swap : rl(d).down;
  }
  // 各框登記的草稿收進這個分頁(重新配對、換到新畫面都走這裡)
  function stash() {
    const keep = {}; let n = 0;
    eachA(w, (a) => { for (const [k, f] of a.keep) { try { const v = f(); const s = JSON.stringify(v); if (v != null && s && n + s.length <= KEEP_MAX) { keep[k] = v; n += s.length; } } catch (e) { /* 這一份收不到就算了 */ } } });
    try { if (Object.keys(keep).length) w.sessionStorage.setItem(KEEP_KEY, JSON.stringify({ at: Date.now(), v: keep })); } catch (e) { /* 存不了照樣走 */ }
  }
  function relogin() {
    stash();
    try { w.sessionStorage.removeItem('aib.page_credential'); } catch (e) { /* 拿不掉照樣去配對 */ }
    const r40 = /^\/r40\//.test(w.location.pathname), h = /^#pv=[A-Za-z0-9_-]{43}$/.test(w.location.hash || '') ? w.location.hash : '';
    w.location.replace(r40 ? '/?to=r40' + h : '/');
  }
  function paintLost() {
    const d = w.document; if (AUTH.box || !d.body) return;
    if (AUTH.bar) AUTH.bar.hidden = true;
    const t = rl(d), b = AUTH.box = d.createElement('div'), c = d.createElement('div'), h = d.createElement('h2'), p = d.createElement('p'), k = d.createElement('button');
    b.className = 'aiblost'; b.setAttribute('role', 'alertdialog'); b.setAttribute('aria-modal', 'true'); b.setAttribute('aria-labelledby', 'aiblost-h');
    Object.assign(b.style, { position: 'fixed', inset: '0', zIndex: '9600', display: 'flex', alignItems: 'center', justifyContent: 'center', background: '#0e1014', color: '#eee', font: '15px/1.6 system-ui, sans-serif' });
    Object.assign(c.style, { maxWidth: 'min(520px, calc(100vw - 40px))', padding: '28px 30px', borderRadius: '16px', background: '#1a1d24', border: '1px solid #e6b93a', textAlign: 'center' });
    h.id = 'aiblost-h'; h.textContent = t.h; Object.assign(h.style, { margin: '0 0 10px', font: '600 20px/1.4 system-ui, sans-serif' });
    p.textContent = t.p; Object.assign(p.style, { margin: '0 0 20px', color: '#cfd3da' });
    k.type = 'button'; k.className = 'aiblost-go'; k.textContent = t.b; Object.assign(k.style, { minHeight: '44px', padding: '0 26px', borderRadius: '10px', border: '0', background: '#e6b93a', color: '#1a1d24', font: '600 15px/1 system-ui, sans-serif', cursor: 'pointer' });
    k.addEventListener('click', relogin);
    c.append(h, p, k); b.appendChild(c); d.body.appendChild(b); try { k.focus(); } catch (e) { /* 焦點給不了不擋 */ }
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
      AUTH.swap = true; paintBar(); swapNow();
    },
  };
  // 各框登記的「正在送出」都送完才換;等的時候只在這一頁看(不打 aibd)
  function swapNow() {
    if (AUTH.lost) return;
    let busy = false; eachA(w, (a) => { for (const f of a.busy.values()) { try { if (f()) busy = true; } catch (e) { /* 讀不到當不忙 */ } } });
    if (busy) { setTimeout(swapNow, 500); return; }
    stash(); w.location.reload();
  }
  const T = () => { const t = topA(); return t ? t.A : A; };
  const seen = () => AUTH.ok || (topA() ? topA().A.ok : false);
  const probe = (b) => { if (!AUTH.probe) AUTH.probe = F0('/api/v1/pair/status', { headers: tabH({ Accept: 'application/json', Authorization: b }), cache: 'no-store', credentials: 'omit' }).then((r) => r.status === 401, () => false).finally(() => { AUTH.probe = null; }); return AUTH.probe; };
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
    }, (e) => { if (b && seen() && !AUTH.lost && !(e && e.name === 'AbortError')) T().onDown(true); throw e; });
  };
  // 草稿：各框登記「要留的東西」(重新配對前收);配好回來拿一次(拿了就刪)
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
  w.AIB_PAGE = { TAB, tabH, page, frame, browser, cap, overLine, perfStart, keep, kept, busy, _auth: { A, paintLost, relogin, probe, swapNow }, _t: { sample, tick, P } };
})(window);
