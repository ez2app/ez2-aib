// 網站列的 CPU、記憶體、空間三格:整頁載入到無頭 Chrome / Edge,量三格的名稱、數字、條有沒有對齊(差 0 px)、左緣和圓點、右緣和箭頭切齊、字不小於 11 px。
// 真的 index.html + ws.js + ws.css,API 回假資料。四種語言 × 六種欄寬(視窗 320、1200、390、1400、1920、900 px 時實際的寬度);列有主站、縮排的、數字很長的、一格讀不到、整列讀不到、沒有分組的。
// 用法:node apps/web/test/meters-measure.test.cjs [dist 夾]。找不到瀏覽器 ⇒ 結束碼 2(沒量不算通過);AIB_PAGE_BROWSER = 執行檔路徑。
// 只用 node 內建模組;伺服器只綁 127.0.0.1、埠由系統挑;瀏覽器用完即丟的設定夾。
'use strict';
const http = require('http'), fs = require('fs'), os = require('os'), path = require('path'), { spawn } = require('child_process');
const DIST = path.resolve(process.argv[2] || path.join(__dirname, '..', 'dist'));
const LANGS = ['zh-TW', 'en', 'ja', 'ko'], WIDTHS = [220, 249, 290, 301, 380, 800];

function browser() {
  if (process.env.AIB_PAGE_BROWSER) return process.env.AIB_PAGE_BROWSER;
  const e = process.env, L = process.platform === 'darwin' ? ['Google Chrome', 'Microsoft Edge', 'Chromium'].map((n) => `/Applications/${n}.app/Contents/MacOS/${n}`)
    : process.platform === 'win32' ? [e.PROGRAMFILES, e['PROGRAMFILES(X86)'], e.LOCALAPPDATA].filter(Boolean).flatMap((r) => [path.join(r, 'Google', 'Chrome', 'Application', 'chrome.exe'), path.join(r, 'Microsoft', 'Edge', 'Application', 'msedge.exe')])
      : String(e.PATH || '').split(path.delimiter).filter(Boolean).flatMap((d) => ['google-chrome', 'chromium', 'chromium-browser', 'microsoft-edge'].map((n) => path.join(d, n)));
  return L.find((f) => fs.existsSync(f));
}

const GiB = 1073741824, full = { cpu_used: 620, cpu_cap: 2000, mem_used: 1.2 * GiB, mem_cap: 2 * GiB, disk_used: 6.2e9, disk_size: 21.5e9 };
const SITES = { a: [
  ['first.example', 'first.example', undefined, full],
  ['shop.first.example', 'first.example', undefined, { ...full, cpu_used: 2000, mem_used: 14.5 * GiB, mem_cap: 16 * GiB, disk_used: 18.8e9 }],
  ['big.first.example', 'first.example', false, { ...full, mem_used: 120.5 * GiB, mem_cap: 256 * GiB, disk_used: 1234.5e9, disk_size: 2000e9 }],
  ['test.first.example', 'first.example', true, { ...full, mem_used: null, mem_cap: null }],
  ['gone.first.example', 'first.example', undefined, null]],
b: [['flat.example', undefined, undefined, full], ['flat2.example', undefined, undefined, { ...full, cpu_used: null, cpu_cap: null }]] };
const ROWS = SITES.a.length + SITES.b.length;
const now = new Date().toISOString(), seat = { seat_id: 'seat_0abcd0', code: '0abcd', provider: 'claude', display: 'AI', name: 'n0', mode: 'safe', model: 'opus', state: 'open' };
const GET = { '/api/v1/pair/status': { state: 'confirmed' }, '/api/v1/seats': { seats: [seat] }, '/api/v1/sessions': { sessions: [{ id: 's_0', session_id: 's_0', seat_id: seat.seat_id, state: 'running', started_at: now }] },
  '/api/v1/version': { version: '0.2.0-measure', capabilities: { acts: ['ez2_host_add', 'ez2_host_list', 'ez2_host_run', 'ez2_host_remove'], providers: [{ id: 'claude', open: true, modes: ['safe'], models: [{ id: 'opus', label: 'opus', default: true }] }] } },
  '/api/v1/now': { now: [] }, '/api/v1/usage': { usage: [] }, '/api/v1/contacts': { contacts: [{ kind: 'human', self: true, key: 'me' }] }, '/api/v1/inbox': { rows: [], counts: {} }, '/api/v1/hosts': { hosts: [] }, '/api/v1/slots': { slots: [] }, '/api/v1/threads': { threads: [] } };
function act(b) {
  if (b.type === 'ez2_host_list') return { hosts: ['a', 'b'].map((x) => ({ id: 'z_' + x, code: 'K7Q' + x.toUpperCase(), customer: 'c' + x, role: 'owner', state: 'ok', expires_at: Math.floor(Date.now() / 1000) + 40 * 86400 })), actions: ['sites', 'usage', 'plan'].map((name) => ({ name, arg: 'none', min_role: 'viewer', writes: false })) };
  const T = b.type === 'ez2_host_run' && SITES[String(b.id).slice(2)]; if (!T) return {};
  if (b.action === 'sites') return { done: true, sites: T.map(([domain, main, stage], i) => ({ domain, main, stage, state: 'running', site_code: 'abcd234' + (i + 2) })) };
  if (b.action === 'usage') return { done: true, usage: T.filter((x) => x[3]).map(([domain, , , u]) => ({ domain, ...u })) };
  return { done: true };
}

// 在頁面裡跑(整段轉成字串)
async function measure(LANG, WIDTHS, ROWS) {
  const wait = (ms) => new Promise((r) => setTimeout(r, ms)), q = (s) => [...document.querySelectorAll(s)], out = [];
  for (let i = 0; i < 100 && !q('[data-ftab]').length; i++) await wait(100);
  for (const t of q('[data-ftab]').map((e) => e.dataset.ftab)) { if (q('[data-ez="tab"]').length) break; const e = document.querySelector(`[data-ftab="${t}"]`); if (e) e.click(); await wait(400); }
  for (let i = 0; i < 200 && q('.ezms:not(.ezmsw)').length < ROWS; i++) await wait(100);
  const css = new CSSStyleSheet(); document.adoptedStyleSheets = [css];
  for (const w of WIDTHS) {
    css.replaceSync(`.ezbox{width:${w}px!important;max-width:none!important;box-sizing:border-box}`); await wait(300);
    for (const m of q('.ezms:not(.ezmsw)')) {
      const L = (s) => [...m.querySelectorAll(s)], at = (s) => L(s).map((e) => e.getBoundingClientRect()), N = at('.ezmt>span'), V = at('.ezmt>b'), B = at('.ezbar'), li = m.closest('li'), dot = li.querySelector('.ezd').getBoundingClientRect(), car = li.querySelector('.ezcar').getBoundingClientRect();
      const gap = (R, k) => Math.max(...R.map((r) => r[k])) - Math.min(...R.map((r) => r[k])), mid = (r) => (r.top + r.bottom) / 2, down = B[0].top < B[1].top - 1, most = (f) => Math.max(...N.map((_, i) => f(i)));
      const lines = Math.max(...L('.ezmt>*').map((e) => { const r = document.createRange(); r.selectNodeContents(e); return new Set([...r.getClientRects()].map((x) => Math.round(x.top))).size; }));
      out.push({ lang: LANG, w, site: li.querySelector('.ezln').textContent, n: [N.length, V.length, B.length], text: m.textContent, down, lines, font: Math.min(...L('.ezmt>*').map((e) => parseFloat(getComputedStyle(e).fontSize))), over: Math.max(...L('.ezmt>*').map((e) => e.scrollWidth - e.clientWidth)),
        dot: Math.abs(N[0].left - dot.left), car: Math.abs(B[2].right - car.right), wide: gap(B, 'width'), bar: Math.min(...B.map((r) => r.width)),
        // 橫排:名稱、數字、條各自同一個上緣,每格靠左;直排:名稱同一個左緣、數字同一個右緣、條同一個左緣;名稱和數字同一行,條在下面
        a: down ? gap(N, 'left') : gap(N, 'top'), b: down ? gap(V, 'right') : gap(V, 'top'), c: down ? gap(B, 'left') : gap(B, 'top'), d: down ? most((i) => Math.max(Math.abs(mid(N[i]) - mid(V[i])), Math.abs(N[i].left - B[i].left), Math.abs(V[i].right - B[i].right))) : most((i) => Math.max(Math.abs(N[i].left - B[i].left), Math.abs(V[i].left - B[i].left))),
        order: N.every((r, i) => (down ? r.right <= V[i].left && V[i].bottom <= B[i].top : r.bottom <= V[i].top + 0.01 && V[i].bottom <= B[i].top + 0.01)) });
    }
  }
  return out;
}

(async () => {
  const bin = browser(); if (!bin || !fs.existsSync(bin)) { console.error('FAIL: 這台找不到 Chrome / Edge,三格沒有量'); process.exit(2); }
  const T = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8', '.png': 'image/png', '.svg': 'image/svg+xml', '.webp': 'image/webp', '.json': 'application/json' };
  let lang = '', got = () => {};
  const srv = http.createServer((rq, rs) => {
    let p = decodeURIComponent(new URL(rq.url, 'http://x').pathname); const J = (o) => { rs.writeHead(200, { 'content-type': T['.json'] }); rs.end(JSON.stringify(o)); }, S = (s) => { rs.writeHead(200, { 'content-type': T['.js'] }); rs.end(s); };
    if (rq.method === 'POST') { let b = ''; rq.on('data', (c) => { b += c; }); rq.on('end', () => { const o = JSON.parse(b || '{}'); if (p === '/__result') { J({}); got(o); } else J(act(o)); }); return; }
    if (p.startsWith('/api/')) return J(GET[p] || {});
    if (p === '/__pre.js') return S(`sessionStorage.setItem('aib.page_credential','t');localStorage.setItem('aib.ws.lang',${JSON.stringify(lang)})`);
    if (p === '/__m.js') return S(`(${measure})(${JSON.stringify(lang)},${JSON.stringify(WIDTHS)},${ROWS}).catch((e)=>({err:String(e&&e.stack||e)})).then((r)=>fetch('/__result',{method:'POST',body:JSON.stringify(r)}))`);
    if (p === '/') p = '/index.html';
    const f = path.join(DIST, path.normalize(p)); if (!f.startsWith(DIST + path.sep) || !fs.existsSync(f) || !fs.statSync(f).isFile()) { rs.writeHead(404); return rs.end(); }
    let b = fs.readFileSync(f); const tag = '<script src="ws.js" defer></script>'; if (p === '/index.html') b = String(b).replace(tag, '<script src="/__pre.js"></script>' + tag + '<script src="/__m.js" defer></script>');
    rs.writeHead(200, { 'content-type': T[path.extname(f)] || 'application/octet-stream', 'cache-control': 'no-store' }); rs.end(b);
  });
  await new Promise((ok) => srv.listen(0, '127.0.0.1', ok));
  const all = [], bad = [];
  for (lang of LANGS) {
    const prof = fs.mkdtempSync(path.join(os.tmpdir(), 'aib-meters-')), res = new Promise((ok) => { got = ok; });
    const ch = spawn(bin, ['--headless=new', '--disable-gpu', '--no-first-run', '--no-default-browser-check', '--disable-extensions', '--use-mock-keychain', '--user-data-dir=' + prof, '--window-size=1400,2400', `http://127.0.0.1:${srv.address().port}/`], { stdio: 'ignore', windowsHide: true });
    const gone = new Promise((ok) => ch.on('exit', ok)); ch.on('error', (e) => got({ err: e.message }));
    const t = setTimeout(() => got({ err: '等了 60 秒沒有結果' }), 60000), r = await res; clearTimeout(t); ch.kill(); await Promise.race([gone, new Promise((ok) => setTimeout(ok, 5000))]);
    try { fs.rmSync(prof, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }); } catch (e) { /* Windows 上檔還被占著就留給系統清 */ }
    if (!Array.isArray(r)) bad.push(lang + ':' + r.err); else { all.push(...r); if (r.length !== ROWS * WIDTHS.length) bad.push(`${lang}:量到 ${r.length} 列,要 ${ROWS * WIDTHS.length}`); }
  }
  srv.close();
  for (const r of all) {
    const id = `${r.lang} ${r.w}px ${r.site}`;
    if (r.n.join() !== '3,3,3') bad.push(id + ':不是三格 ' + r.n);
    for (const [k, w] of [['a', '名稱'], ['b', '數字'], ['c', '條']]) if (r[k] > 0.01) bad.push(`${id}:三格的${w}沒對齊,差 ${r[k]} px`);
    if (r.d > 0.1) bad.push(`${id}:同一格裡沒對齊,差 ${r.d} px`);
    if (r.dot > 0.01) bad.push(`${id}:左緣沒和圓點切齊,差 ${r.dot} px`);
    if (r.car > 0.1) bad.push(`${id}:右緣沒和箭頭切齊,差 ${r.car} px`);
    if (r.wide > 0.1) bad.push(`${id}:三格寬度差 ${r.wide} px`);
    if (r.bar < 20) bad.push(`${id}:條只剩 ${r.bar} px`);
    if (r.font < 11) bad.push(`${id}:字 ${r.font} px,小於 11`);
    if (!r.order) bad.push(id + ':不是名稱、數字、條的順序');
    if (r.lines !== 1) bad.push(`${id}:折成 ${r.lines} 行`);
    if (r.over > 0) bad.push(`${id}:字超出格子 ${r.over} px`);
  }
  if (process.env.SHOW) for (const r of all) console.log(JSON.stringify(r));
  for (const b of bad) console.error('FAIL: ' + b);
  console.log(`${bad.length ? 'FAIL' : 'ok'} - 三格對齊:${all.length} 列、不合格 ${bad.length}`); process.exit(bad.length ? 1 : 0);
})().catch((e) => { console.error('FAIL: ' + (e && e.stack || e)); process.exit(1); });
