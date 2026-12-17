// 品牌圖整頁量測(換預覽前的固定驗收;Andy 11-29「整個對話與設定的 AI logo 都跑掉了」)。
// 真的 index.html + ws.js + ws.css 整頁載入到無頭 Chrome / Edge,API 回假資料(五家品牌、七席、一段項目對話),
// 在頁面裡量 getBoundingClientRect。不抽元件、不用樣張。
// 量五處:頭像列、席窗抬頭、訊息列、新增夥伴的品牌分頁、AI 登入宮格(收合 / 展開)。
// 每張圖要:寬 = 高、不超出內框、置中、內框正方、外環正方(頭像列與宮格)、同一處的圖與框同尺寸。
// 再量「圖裡畫出來的東西」對圓心(Andy 11-29 12:02「claude 沒有在圓裡置中」):只量 <img> 框是 0,看得出偏是因為
// 圖本身的視覺中心不在畫布中心。Claude 取星芒中心團(最大內切圓),其他家取墨色外框中心;容許 0.3 px。
// 另量展開的膠囊(焦點停在那一席)。
// 某一處一張都沒量到算失敗(不是通過)。
//
// 用法:node apps/web/test/logo-measure.test.cjs [dist 夾] [--json 檔] [--allow-skip]
//   找不到 Chrome / Edge / Chromium ⇒ 印原因、結束碼 2(3e53b L1:沒量不能算綠)。
//   --allow-skip:明講可以跳過時才印 SKIP、結束碼 0。--need-browser 照收(現在是預設)。
//   環境變數 AIB_PAGE_BROWSER = 瀏覽器執行檔路徑(優先用它)。
// 只用 node 內建模組;Mac / Windows / Linux 同一支。伺服器只綁 127.0.0.1、埠由系統挑。
'use strict';
if (process.env.AIB_TEST_MACHINE !== '1' && process.env.CI !== 'true') { console.error('這支會開無頭瀏覽器,只在測試機或 CI 跑:測試機上加 AIB_TEST_MACHINE=1 再跑。沒量不算通過。'); process.exit(2); } // 9ad07 ISSUES 241(12-17):在本人那台跑,瀏覽器落在 aibd 的 coalition 裡,換版時席會回不來。這是提示,不是防線(afb95 附錄 11):同一個使用者的 AI 設了旗標照樣能跑;換版真正擋的是 b3w;旗標只放行測試,不放行權限
const http = require('http');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { spawn } = require('child_process');

const argv = process.argv.slice(2);
const flag = (n) => argv.includes(n);
const optv = (n) => { const i = argv.indexOf(n); return i >= 0 ? argv[i + 1] : null; };
const jsonOut = optv('--json');
const pos = argv.filter((a, i) => !a.startsWith('--') && argv[i - 1] !== '--json');
const DIST = path.resolve(pos[0] || path.join(__dirname, '..', 'dist'));
const TOL = 0.5; // 像素容許差(次像素排版)
const TOL_ART = 0.3; // 圖裡畫出來的東西對圓心

// ---------- 找瀏覽器 ----------
function browserCandidates() {
  const out = [];
  const env = process.env;
  if (process.platform === 'darwin') {
    for (const root of ['/Applications', path.join(os.homedir(), 'Applications')]) {
      out.push(path.join(root, 'Google Chrome.app/Contents/MacOS/Google Chrome'));
      out.push(path.join(root, 'Microsoft Edge.app/Contents/MacOS/Microsoft Edge'));
      out.push(path.join(root, 'Chromium.app/Contents/MacOS/Chromium'));
      out.push(path.join(root, 'Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing'));
    }
  } else if (process.platform === 'win32') {
    for (const root of [env.PROGRAMFILES, env['PROGRAMFILES(X86)'], env.LOCALAPPDATA].filter(Boolean)) {
      out.push(path.join(root, 'Google', 'Chrome', 'Application', 'chrome.exe'));
      out.push(path.join(root, 'Microsoft', 'Edge', 'Application', 'msedge.exe'));
      out.push(path.join(root, 'Chromium', 'Application', 'chrome.exe'));
    }
  } else {
    const names = ['google-chrome', 'google-chrome-stable', 'chromium', 'chromium-browser', 'microsoft-edge', 'microsoft-edge-stable'];
    for (const dir of String(env.PATH || '').split(path.delimiter).filter(Boolean)) for (const n of names) out.push(path.join(dir, n));
  }
  return out;
}
function findBrowser() {
  const forced = process.env.AIB_PAGE_BROWSER;
  if (forced) return fs.existsSync(forced) ? { bin: forced, tried: [forced] } : { bin: null, tried: [forced], why: 'AIB_PAGE_BROWSER 指的檔不存在' };
  const tried = browserCandidates();
  for (const c of tried) { try { if (fs.statSync(c).isFile()) return { bin: c, tried }; } catch (e) { /* 沒有就試下一個 */ } }
  return { bin: null, tried, why: '這台找不到 Chrome / Edge / Chromium' };
}

// ---------- 假資料(形狀照 aibd 的 API v1) ----------
const PV = ['claude', 'codex', 'agy', 'grok', 'copilot'];
function stubApi() {
  const iso = new Date().toISOString();
  const names = ['花媽總監', '程式工兵', '花媽情報探子', '花媽口吻文案', '尹天仇', '清展研究專家', '第二探子'];
  const seats = PV.concat(['codex', 'agy']).map((p, i) => ({ seat_id: 'seat_' + i + 'abcd' + i, code: i + 'abcd', provider: p, display: names[i], name: 'n' + i, mode: 'safe', model: p === 'claude' ? 'opus' : null, state: 'open' }));
  const sessions = seats.slice(0, 3).map((s, i) => ({ id: 's_' + i, session_id: 's_' + i, seat_id: s.seat_id, state: i === 0 ? 'running' : 'stopped', started_at: iso }));
  const version = { version: '0.2.0-measure', capabilities: { acts: ['seat_open', 'default_model_set', 'session_policy_add'], providers: PV.map((p, i) => ({ id: p, open: i < 3, reason: i < 3 ? undefined : 'not_set_up', modes: ['safe'], models: p === 'claude' ? [{ id: 'opus', label: 'opus', default: true, seen_id: 'claude-opus-5-5' }, { id: 'fable', label: 'fable' }] : null })) } };
  const tid = 't_measure1';
  const posts = seats.slice(0, 5).map((s, i) => ({ id: 'p_' + i, post_id: 'p_' + i, from_seat: s.seat_id, sender_kind: 'seat', body: '量測用的一句話 ' + i, created: new Date(Date.now() - (9 - i) * 60000).toISOString(), calls: [] }));
  return {
    exact: {
      '/api/v1/pair/status': { state: 'confirmed' }, '/api/v1/seats': { seats }, '/api/v1/sessions': { sessions },
      '/api/v1/now': { now: [{ seat_id: seats[0].seat_id, state: 'reply', item: 'x' }] }, '/api/v1/version': version,
      '/api/v1/usage': { usage: [] }, '/api/v1/contacts': { contacts: [{ kind: 'human', self: true, key: 'andy' }] },
      '/api/v1/inbox': { rows: [], counts: {} }, '/api/v1/slots': { slots: [] }, '/api/v1/hosts': { hosts: [] },
      '/api/v1/threads': { threads: [{ thread_id: tid, node: 'n_measure', title: '量測項目', category: 'item' }] },
    },
    prefix: { ['/api/v1/threads/' + tid]: { thread_id: tid, posts, messages: [] } },
  };
}

// ---------- 在頁面裡跑的量測(整段轉成字串送進頁面;不能用外面的變數) ----------
function pageMeasure() {
  const r1 = (n) => Math.round(n * 10) / 10;
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const seen = new Set();
  // 每張可見的品牌圖:圖 / 內框(.lg)/ 外層(頭像環、宮格格子…)的大小,與圖心對框心的偏移
  function scan(at, keep) {
    const out = [];
    for (const im of document.querySelectorAll('img.lgi')) {
      const b = im.getBoundingClientRect(); if (!b.width && !b.height) continue;
      const lg = im.closest('.lg'); if (!lg) continue;
      const wrap = lg.closest('.ppi,.acgi,.acgxh,.who,.sh,.aptabs button') || lg.parentElement;
      const wsel = wrap.matches('.ppi') ? 'ppi' : wrap.matches('.acgi') ? 'acgi' : wrap.matches('.acgxh') ? 'acgxh' : wrap.matches('.who') ? 'who' : wrap.matches('.sh') ? 'sh' : wrap.matches('.aptabs button') ? 'aptab' : 'other';
      if (keep && !keep(wsel, lg, wrap)) continue;
      if (seen.has(im)) continue; seen.add(im);
      const l = lg.getBoundingClientRect(), w = wrap.getBoundingClientRect();
      const cs = getComputedStyle(im), pl = parseFloat(cs.paddingLeft), pr = parseFloat(cs.paddingRight), pt = parseFloat(cs.paddingTop), pb = parseFloat(cs.paddingBottom);
      const mx = (cs.transform.match(/matrix\(([^)]*)\)/) || [])[1], tx = mx ? +mx.split(',')[4] : 0, ty = mx ? +mx.split(',')[5] : 0; // 刻意的視覺校正位移:判圖框置中時扣掉,圖中物那一關另量
      out.push({ src: im.src, art: { x: b.left + pl + (b.width - pl - pr) / 2 - (l.left + l.width / 2), y: b.top + pt + (b.height - pt - pb) / 2 - (l.top + l.height / 2), w: b.width - pl - pr, h: b.height - pt - pb }, at, brand: [...im.classList].filter((c) => c !== 'lgi').join(' '), iw: r1(b.width), ih: r1(b.height), box: lg.className.replace(/\s+/g, ' ').trim(), bw: r1(l.width), bh: r1(l.height),
        dx: r1((b.left + b.width / 2 - tx) - (l.left + l.width / 2)), dy: r1((b.top + b.height / 2 - ty) - (l.top + l.height / 2)),
        over: r1(Math.max(l.left - b.left, l.top - b.top, b.right - l.right, b.bottom - l.bottom, 0)), wrap: wsel, ww: r1(w.width), wh: r1(w.height) });
    }
    return out;
  }
  return (async () => {
    let res = []; const notes = [];
    for (let i = 0; i < 80 && !document.querySelector('.pp .lg'); i++) await wait(100);
    for (let i = 0; i < 80 && !document.querySelector('.msg .who .lg'); i++) await wait(100);
    await wait(900);
    res = res.concat(scan('頭像列', (k) => k === 'ppi'));
    res = res.concat(scan('訊息列', (k, lg) => k === 'who' && !!lg.closest('.msg')));
    // 展開的膠囊:每家的第一席,焦點停上去量
    const capBrand = new Set();
    for (const id of [...document.querySelectorAll('.pp .ppi .lg[data-seat]')].map((e) => e.dataset.seat)) {
      const q = () => document.querySelector('.pp .ppi .lg[data-seat="' + id + '"]'), br = ((q() && q().querySelector('img.lgi')) || {}).className; if (!br || capBrand.has(br)) continue; capBrand.add(br);
      q().focus(); await wait(600); const lg = q(); if (lg) { seen.delete(lg.querySelector('img.lgi')); res = res.concat(scan('膠囊展開', (k, e) => e === lg)); lg.blur(); } await wait(500);
    }
    // 席窗抬頭:每家開一席(點兩下頭像)
    const doneBrand = new Set();
    const first = [...document.querySelectorAll('.pp .lg[data-seat]')].map((s) => ({ id: s.dataset.seat, br: (s.querySelector('img.lgi') || {}).className || '' }));
    for (const f of first) {
      if (!f.br || doneBrand.has(f.br)) continue; doneBrand.add(f.br);
      // b58db 12-17:每一家都先回共同對話再從頭像列點兩下(舊頁 39ac5 12-15 起是新版面,開了一席之後頭像列以外的同席頭像不一定在 #app 裡);
      // 開不出那一家就寫下席窗抬頭實際是哪一家,不默默少量
      const back = document.querySelector('[data-mode="shared"]'); if (back) { back.click(); await wait(300); }
      const s = document.querySelector('.pp .lg[data-seat="' + f.id + '"]') || [...document.querySelectorAll('.lg[data-seat]')].find((e) => e.dataset.seat === f.id && !e.closest('.sh')); if (!s) { notes.push('席 ' + f.id + ' 的頭像找不到,開不了席窗'); continue; }
      s.dispatchEvent(new MouseEvent('dblclick', { bubbles: true })); await wait(700);
      const sh = document.querySelector('.sh img.lgi'); if (!sh || sh.className !== f.br) notes.push('點兩下 ' + f.id + '(' + f.br + ')後席窗抬頭是 ' + (sh ? sh.className : '沒有') + ';點的那顆在 ' + (s.closest('#app') ? (s.parentElement && s.parentElement.className) : '#app 外'));
      res = res.concat(scan('席窗抬頭', (k) => k === 'sh'));
    }
    // AI 登入宮格:收合 → 逐格展開
    // b58db 12-17:舊頁 39ac5 12-15 起是新版面(useNewUi),AI 登入不在左欄分頁,在「設定」(npAcctHtml 畫 aiLoginHtml);舊三欄的分頁還在就照舊點
    const lt = document.querySelector('[data-ftab="login"]') || document.querySelector('[data-nptab="set"]');
    if (lt) {
      if (document.querySelector('[data-mode="shared"]')) { document.querySelector('[data-mode="shared"]').click(); await wait(300); }
      lt.click(); await wait(600);
      const g = document.querySelector('[data-icview="login:grid"]'); if (g) { g.click(); await wait(400); }
      res = res.concat(scan('宮格收合', (k) => k === 'acgi'));
      const n = document.querySelectorAll('[data-acgt]').length;
      for (let i = 0; i < n; i++) { const t = document.querySelectorAll('[data-acgt]')[i]; if (!t) break; t.click(); await wait(300); res = res.concat(scan('宮格展開', (k) => k === 'acgxh')); seen.forEach((e) => { if (e.closest && e.closest('.acgxh')) seen.delete(e); }); }
      if (!document.querySelector('[data-acgt]')) notes.push('點了 ' + (lt.dataset.ftab ? '左欄 AI 登入' : '設定') + ' 還是沒有宮格([data-acgt]);[data-icview] = ' + [...document.querySelectorAll('[data-icview]')].map((e) => e.dataset.icview).join(','));
      const tk = document.querySelector('[data-nptab="talk"]'); if (tk && !lt.dataset.ftab) { tk.click(); await wait(500); } // 後面「新增夥伴」在共同對話那頁
    } else notes.push('找不到 AI 登入([data-ftab="login"] / [data-nptab="set"])');
    // 新增夥伴 → 自訂 → AI 那一列 ⇒ 品牌分頁
    const add = document.querySelector('[data-add="1"]');
    if (add) {
      add.click(); await wait(500);
      const cat = document.querySelector('[data-apcat="custom"]'); if (cat) { cat.click(); await wait(500); }
      const ai = [...document.querySelectorAll('[data-aprow]')].find((e) => e.dataset.aprow === 'brand' || e.dataset.aprow === 'ai' || e.dataset.aprow === 'pv' || /^AI/.test(e.textContent.trim()));
      if (ai) { ai.click(); await wait(600); }
      res = res.concat(scan('品牌分頁', (k) => k === 'aptab'));
      notes.push('品牌分頁=' + [...document.querySelectorAll('.aptabs button')].map((b) => b.textContent.trim() + (/\boff\b/.test(b.className) ? '(關)' : '')).join(' | '));
    } else notes.push('找不到新增夥伴鈕([data-add="1"])');
    // 圖裡畫出來的東西的視覺中心(占畫布的比例,中心 = 0)
    const ART = {};
    const artOf = async (src, hub) => {
      if (ART[src]) return ART[src];
      const i = new Image(); i.src = src; await i.decode();
      const N = 300, nw = i.naturalWidth || N, nh = i.naturalHeight || N, k = N / Math.max(nw, nh), c = document.createElement('canvas'); c.width = c.height = N;
      const g = c.getContext('2d'); g.drawImage(i, (N - nw * k) / 2, (N - nh * k) / 2, nw * k, nh * k);
      const d = g.getImageData(0, 0, N, N).data, on = (x, y) => d[(y * N + x) * 4 + 3] > (hub ? 127 : 40);
      let pts = [];
      if (hub) {
        const D = new Float32Array(N * N); for (let y = 0; y < N; y++) for (let x = 0; x < N; x++) D[y * N + x] = on(x, y) ? 1e9 : 0;
        const rel = (x, y, dx, dy, w) => { const X = x + dx, Y = y + dy, v = X < 0 || Y < 0 || X >= N || Y >= N ? 0 : D[Y * N + X]; if (v + w < D[y * N + x]) D[y * N + x] = v + w; };
        for (let y = 0; y < N; y++) for (let x = 0; x < N; x++) { rel(x, y, -1, 0, 1); rel(x, y, 0, -1, 1); rel(x, y, -1, -1, 1.414); rel(x, y, 1, -1, 1.414); }
        for (let y = N - 1; y >= 0; y--) for (let x = N - 1; x >= 0; x--) { rel(x, y, 1, 0, 1); rel(x, y, 0, 1, 1); rel(x, y, 1, 1, 1.414); rel(x, y, -1, 1, 1.414); }
        let m = 0; for (const v of D) if (v > m) m = v;
        for (let y = 0; y < N; y++) for (let x = 0; x < N; x++) if (D[y * N + x] >= m * 0.85) pts.push([x + 0.5, y + 0.5]);
        pts = [pts.reduce((a, p) => [a[0] + p[0] / pts.length, a[1] + p[1] / pts.length], [0, 0])];
      } else {
        let x0 = N, x1 = 0, y0 = N, y1 = 0; for (let y = 0; y < N; y++) for (let x = 0; x < N; x++) if (on(x, y)) { x0 = Math.min(x0, x); x1 = Math.max(x1, x + 1); y0 = Math.min(y0, y); y1 = Math.max(y1, y + 1); }
        pts = [[(x0 + x1) / 2, (y0 + y1) / 2]];
      }
      return (ART[src] = { x: pts[0][0] / N - 0.5, y: pts[0][1] / N - 0.5 });
    };
    for (const r of res) {
      const a = await artOf(r.src, r.brand === 'lgi-claude'), side = Math.min(r.art.w, r.art.h);
      r.ax = Math.round((r.art.x + a.x * side) * 100) / 100; r.ay = Math.round((r.art.y + a.y * side) * 100) / 100; delete r.src; delete r.art;
    }
    return { res, notes, ua: navigator.userAgent, dpr: window.devicePixelRatio, vw: window.innerWidth, vh: window.innerHeight };
  })();
}
const PAGE_JS = '(' + pageMeasure.toString() + ')().then(function(r){return r;},function(e){return {res:[],notes:["量測腳本丟例外:"+(e&&e.stack||e)]};})'
  + '.then(function(r){return fetch("/__result",{method:"POST",body:JSON.stringify(r)});});';

// ---------- 伺服器 ----------
const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8', '.json': 'application/json', '.png': 'image/png', '.svg': 'image/svg+xml', '.webp': 'image/webp', '.ico': 'image/x-icon' };
function serve(onResult) {
  const api = stubApi();
  const srv = http.createServer((q, r) => {
    const u = new URL(q.url, 'http://x'); let p = u.pathname;
    if (p === '/__result' && q.method === 'POST') { let b = ''; q.on('data', (c) => { b += c; }); q.on('end', () => { r.writeHead(204); r.end(); try { onResult(JSON.parse(b)); } catch (e) { onResult({ res: [], notes: ['結果不是 JSON'] }); } }); return; }
    if (p.startsWith('/api/')) {
      let body = api.exact[p]; if (body === undefined) body = api.prefix[p];
      r.writeHead(200, { 'content-type': 'application/json' }); return r.end(JSON.stringify(body || {}));
    }
    if (p === '/__pre.js') { r.writeHead(200, { 'content-type': TYPES['.js'] }); return r.end("try{sessionStorage.setItem('aib.page_credential','t')}catch(e){}"); }
    if (p === '/__m.js') { r.writeHead(200, { 'content-type': TYPES['.js'] }); return r.end(PAGE_JS); }
    if (p === '/') p = '/index.html';
    let dp; try { dp = decodeURIComponent(p); } catch (e) { r.writeHead(404); return r.end(); } // 3e53b N2:壞的 % 不讓測試行程掛掉
    const f = path.join(DIST, path.normalize(dp));
    if (!f.startsWith(DIST + path.sep) || !fs.existsSync(f) || !fs.statSync(f).isFile()) { r.writeHead(404); return r.end(); }
    let b = fs.readFileSync(f);
    if (p === '/index.html') {
      const tag = '<script src="ws.js" defer></script>';
      const s = String(b); if (!s.includes(tag)) { r.writeHead(500); return r.end('index.html 沒有 ' + tag); }
      b = Buffer.from(s.replace(tag, '<script src="/__pre.js"></script>' + tag + '<script src="/__m.js" defer></script>'));
    }
    r.writeHead(200, { 'content-type': TYPES[path.extname(f).toLowerCase()] || 'application/octet-stream', 'cache-control': 'no-store' }); r.end(b);
  });
  return new Promise((ok) => srv.listen(0, '127.0.0.1', () => ok(srv)));
}

// ---------- 判定 ----------
const NEED = { '膠囊展開': 5, '頭像列': 5, '訊息列': 5, '席窗抬頭': 5, '宮格收合': 5, '宮格展開': 5, '品牌分頁': 5 };
const RING = { '頭像列': true, '宮格收合': true }; // 這兩處外層是環 / 格子,要正方
function judge(res) {
  const bad = [];
  const near = (a, b) => Math.abs(a - b) <= TOL;
  for (const r of res) {
    const id = r.at + ' ' + r.brand;
    if (!near(r.iw, r.ih)) bad.push(`${id}:圖不是正方 ${r.iw}x${r.ih}`);
    if (r.iw > r.bw + TOL || r.ih > r.bh + TOL || r.over > TOL) bad.push(`${id}:圖超出內框(圖 ${r.iw}x${r.ih}、框 ${r.bw}x${r.bh}、超出 ${r.over})`);
    if (Math.abs(r.dx) > TOL || Math.abs(r.dy) > TOL) bad.push(`${id}:沒置中,偏 (${r.dx},${r.dy})`);
    if (!(Math.abs(r.ax) <= TOL_ART && Math.abs(r.ay) <= TOL_ART)) bad.push(`${id}:看起來沒在圓中心,偏 (${r.ax},${r.ay})`);
    if (!near(r.bw, r.bh)) bad.push(`${id}:內框不是正方 ${r.bw}x${r.bh}`);
    if (RING[r.at] && !near(r.ww, r.wh)) bad.push(`${id}:外環不是正方 ${r.ww}x${r.wh}`);
    if (r.iw < 4) bad.push(`${id}:圖太小 ${r.iw}x${r.ih}(沒畫出來)`);
  }
  for (const at of Object.keys(NEED)) {
    const g = res.filter((r) => r.at === at);
    const brands = new Set(g.map((r) => r.brand));
    if (brands.size < NEED[at]) { bad.push(`${at}:只量到 ${brands.size} 家品牌(要 ${NEED[at]});量到 ${[...brands].join(',') || '0 張'}`); }
    if (!g.length) continue;
    const img = new Set(g.map((r) => r.iw + 'x' + r.ih)), box = new Set(g.map((r) => r.bw + 'x' + r.bh));
    if (img.size > 1) bad.push(`${at}:各家圖尺寸不一 ${[...img].join(' / ')}`);
    if (box.size > 1) bad.push(`${at}:各家內框尺寸不一 ${[...box].join(' / ')}`);
    if (RING[at]) { const ring = new Set(g.map((r) => r.ww + 'x' + r.wh)); if (ring.size > 1) bad.push(`${at}:各家外環尺寸不一 ${[...ring].join(' / ')}`); }
  }
  return bad;
}
const pad = (s, n) => { s = String(s); let w = 0; for (const ch of s) w += ch.charCodeAt(0) > 0x2e7f ? 2 : 1; return s + ' '.repeat(Math.max(0, n - w)); };
function table(res) {
  return res.map((r) => `${pad(r.at, 10)} ${pad(r.brand, 12)} 圖 ${pad(r.iw + 'x' + r.ih, 9)} 框 ${pad(r.bw + 'x' + r.bh, 9)} 偏 (${r.dx},${r.dy}) 圖中物 (${r.ax},${r.ay})  外 ${pad(r.wrap, 6)} ${r.ww}x${r.wh}`).join('\n');
}

// ---------- 主程式 ----------
(async () => {
  for (const f of ['index.html', 'ws.js', 'ws.css']) if (!fs.existsSync(path.join(DIST, f))) { console.error('FAIL: ' + path.join(DIST, f) + ' 不存在'); process.exit(1); }
  const br = findBrowser();
  if (!br.bin) {
    const skip = flag('--allow-skip') && !flag('--need-browser');
    console.log((skip ? 'SKIP' : 'FAIL') + ': 品牌圖整頁量測沒跑 —— ' + br.why + '。試過 ' + br.tried.length + ' 個位置;要跑就裝 Chrome / Edge,或設 AIB_PAGE_BROWSER=<執行檔路徑>' + (skip ? '。' : ';真的要跳過加 --allow-skip。'));
    process.exit(skip ? 0 : 2);
  }
  let got; const done = new Promise((ok) => { got = ok; });
  const srv = await serve(got);
  const url = 'http://127.0.0.1:' + srv.address().port + '/?home=1'; // ?home=1:舊首頁配好後會跳 /r40/shell.html(ws.js r40Go,72749f460 起),量的是舊頁,要留在這一頁(b58db 12-17)
  const prof = fs.mkdtempSync(path.join(os.tmpdir(), 'aib-logo-measure-'));
  const child = spawn(br.bin, ['--headless=new', '--disable-gpu', '--no-first-run', '--no-default-browser-check', '--disable-extensions', '--hide-scrollbars', '--force-device-scale-factor=1',
    '--user-data-dir=' + prof, '--window-size=1400,900', url], { stdio: 'ignore', windowsHide: true });
  let exited = null; child.on('exit', (c, s) => { exited = { c, s }; }); child.on('error', (e) => { exited = { err: e }; got({ res: [], notes: ['瀏覽器起不來:' + e.message] }); });
  const timer = setTimeout(() => got({ res: [], notes: ['等了 90 秒頁面沒回量測結果' + (exited ? '(瀏覽器已結束 ' + JSON.stringify(exited) + ')' : '')] }), 90000);
  const out = await done; clearTimeout(timer);
  try { child.kill(); } catch (e) { /* 已經結束 */ }
  await new Promise((ok) => { if (exited) return ok(); child.on('exit', ok); setTimeout(ok, 5000); });
  srv.close();
  try { fs.rmSync(prof, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }); } catch (e) { /* Windows 上檔還被占著就留給系統清 */ }

  const res = out.res || [], bad = judge(res);
  console.log('瀏覽器:' + br.bin);
  console.log('頁面  :' + DIST + '(視窗 ' + (out.vw || '?') + 'x' + (out.vh || '?') + '、倍率 ' + (out.dpr || '?') + ')');
  console.log(table(res));
  for (const n of out.notes || []) console.log('註:' + n);
  if (jsonOut) fs.writeFileSync(jsonOut, JSON.stringify({ browser: br.bin, dist: DIST, platform: process.platform, ua: out.ua, res, notes: out.notes || [], bad }, null, 1));
  if (bad.length) { for (const b of bad) console.error('FAIL: ' + b); console.error(`品牌圖整頁量測:${res.length} 張、不合格 ${bad.length} 條`); process.exit(1); }
  console.log(`ok - 品牌圖整頁量測:${res.length} 張、不合格 0`);
})().catch((e) => { console.error('FAIL: ' + (e && e.stack || e)); process.exit(1); });
