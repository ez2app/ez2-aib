// 網站清單:整頁載入到無頭 Chrome / Edge,量每一列的高度(40 px 以內)、三條細條對齊(差 0 px)、左緣和圓點、右緣和箭頭切齊、網址不折行、沒滑到時不出用量的字;
// 滑到那一列要出小框(四行),小框不推動版面、不蓋清單;全部收合後每組只剩一列。
// 真的 index.html + ws.js + ws.css,API 回假資料。四種語言 × 六種欄寬(視窗 320、1200、390、1400、1920、900 px 時實際的寬度)。
// 用法:node apps/web/test/meters-measure.test.cjs [dist 夾]。找不到瀏覽器 ⇒ 結束碼 2(沒量不算通過);AIB_PAGE_BROWSER = 執行檔路徑。
// 只用 node 內建模組;伺服器只綁 127.0.0.1、埠由系統挑;整支只開一個瀏覽器(用完即丟的設定夾),用瀏覽器自己的關閉。
'use strict';
if (process.env.AIB_TEST_MACHINE !== '1' && process.env.CI !== 'true') { console.error('這支會開無頭瀏覽器,只在測試機或 CI 跑:測試機上加 AIB_TEST_MACHINE=1 再跑。沒量不算通過。'); process.exit(2); } // 9ad07 ISSUES 241(12-17):在本人那台跑,瀏覽器落在 aibd 的 coalition 裡,換版時席會回不來。這是提示,不是防線(afb95 附錄 11):同一個使用者的 AI 設了旗標照樣能跑;換版真正擋的是 b3w;旗標只放行測試,不放行權限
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
const ROWS = SITES.a.length + SITES.b.length, PAGE = '/r40/ez2.html';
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
  const wait = (ms) => new Promise((r) => setTimeout(r, ms)), q = (s) => [...document.querySelectorAll(s)], out = [], R = (e) => e.getBoundingClientRect(), rows = () => q('.ezli[data-ez="site"]');
  for (let i = 0; i < 100 && !q('[data-ftab]').length && !rows().length; i++) await wait(100);
  for (const t of q('[data-ftab]').map((e) => e.dataset.ftab)) { if (q('[data-ez="tab"]').length) break; const e = document.querySelector(`[data-ftab="${t}"]`); if (e) e.click(); await wait(400); }
  for (let i = 0; i < 200 && (rows().length < ROWS || !q('.ezm i').length); i++) await wait(100);
  const css = new CSSStyleSheet(); document.adoptedStyleSheets = [css];
  for (const w of WIDTHS) {
    css.replaceSync(`.ezbox{width:${w}px!important;max-width:none!important;box-sizing:border-box}`); await wait(300);
    const n = rows().length;
    for (let i = 0; i < n; i++) {
      const b = rows()[i], bars = [...b.querySelectorAll('.ezm')], B = bars.map((e) => { const r = R(e); return { mid: (r.top + r.bottom) / 2, left: r.left, right: r.right, width: r.width }; }), gap = (k) => Math.max(...B.map((r) => r[k])) - Math.min(...B.map((r) => r[k])), name = b.querySelector('.ezln'), car = R(b.querySelector('.ezcar')), box = R(b), top = !!b.closest('.ezgr'), cnt = b.querySelector('.ezcnt');
      const rg = document.createRange(); rg.selectNodeContents(name); const at = rows().map((e) => R(e).top).join();
      b.dispatchEvent(new PointerEvent('pointerover', { bubbles: true, pointerType: 'mouse' })); const t = document.getElementById('eztip'), tr = t && !t.hidden ? R(t) : null, col = R(b.closest('.box'));
      out.push({ lang: LANG, w, top, site: name.textContent, n: bars.length, high: Math.max(box.height, b.parentElement.matches('.ezgr') ? R(b.parentElement).height : 0), mid: gap('mid'), wide: gap('width'), bar: Math.min(...B.map((r) => r.width)), dot: B[0].left - R(b.querySelector('.ezd')).left, car: Math.abs(B[2].right - car.right), lines: new Set([...rg.getClientRects()].map((x) => Math.round(x.top))).size, name: R(name).width,
        text: b.innerText, over: b.scrollWidth - b.clientWidth, cnt: cnt ? cnt.scrollWidth - cnt.clientWidth + Math.max(0, R(cnt).right - box.right) : 0, plus: top && cnt ? (() => { const p = R(b.parentElement.querySelector('.ezgp')), c = R(cnt); return c.right > p.left && c.left < p.right && c.bottom > p.top + 1 && c.top < p.bottom - 1; })() : false,
        tip: tr ? [...t.children].length : 0, tipIn: !!tr && tr.left >= 0 && tr.right <= innerWidth && tr.top >= 0 && tr.bottom <= innerHeight, cover: !!tr && tr.left < col.right && tr.right > col.left && tr.top < box.bottom && tr.bottom > box.top, moved: at !== rows().map((e) => R(e).top).join() });
      document.body.dispatchEvent(new PointerEvent('pointerover', { bubbles: true, pointerType: 'mouse' })); if (t && !t.hidden) out[out.length - 1].moved = true;
    }
  }
  q('[data-ez="gall"]')[0].click(); await wait(300); const shut = { groups: q('.ezgr').length, left: q('.ezg .ezl li').length, high: Math.max(...q('.ezgr').map((e) => R(e).height)), cnt: q('.ezgr .ezcnt').length, look: q('.ezlook').length }; q('[data-ez="gall"]')[0].click(); await wait(300);
  return { out, shut };
}

// 用瀏覽器自己的關閉,等它結束;接不上(舊的 node 沒有 WebSocket)才結束行程
async function close(ch, prof, gone) {
  const nap = (ms) => new Promise((ok) => setTimeout(ok, ms));
  try { const [port, p] = fs.readFileSync(path.join(prof, 'DevToolsActivePort'), 'utf8').split('\n'), w = new WebSocket(`ws://127.0.0.1:${port}${p}`); await new Promise((ok, no) => { w.onopen = ok; w.onerror = no; }); w.send(JSON.stringify({ id: 1, method: 'Browser.close' })); } catch (e) { ch.kill(); }
  await Promise.race([gone, nap(10000).then(() => ch.kill())]);
}

(async () => {
  const bin = browser(); if (!bin || !fs.existsSync(bin)) { console.error('FAIL: 這台找不到 Chrome / Edge,三格沒有量'); process.exit(2); }
  const T = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8', '.png': 'image/png', '.svg': 'image/svg+xml', '.webp': 'image/webp', '.json': 'application/json' };
  let lang = LANGS[0], got = () => {}, next = () => {};
  const srv = http.createServer((rq, rs) => {
    let p = decodeURIComponent(new URL(rq.url, 'http://x').pathname); const J = (o) => { rs.writeHead(200, { 'content-type': T['.json'] }); rs.end(JSON.stringify(o)); }, S = (s) => { rs.writeHead(200, { 'content-type': T['.js'] }); rs.end(s); };
    if (rq.method === 'POST') { let b = ''; rq.on('data', (c) => { b += c; }); rq.on('end', () => { const o = JSON.parse(b || '{}'); if (p === '/__result') { next = () => J({}); got(o); } else J(act(o)); }); return; }
    if (p.startsWith('/api/')) return J(GET[p] || {});
    if (p === '/__pre.js') return S(`sessionStorage.setItem('aib.page_credential','t');localStorage.setItem('aib.ws.lang',${JSON.stringify(lang)})`);
    if (p === '/__m.js') return S(`(${measure})(${JSON.stringify(lang)},${JSON.stringify(WIDTHS)},${ROWS}).catch((e)=>({err:String(e&&e.stack||e)})).then((r)=>fetch('/__result',{method:'POST',body:JSON.stringify(r)})).then(()=>location.reload())`);
    if (p === '/') p = '/index.html';
    const f = path.join(DIST, path.normalize(p)); if (!f.startsWith(DIST + path.sep) || !fs.existsSync(f) || !fs.statSync(f).isFile()) { rs.writeHead(404); return rs.end(); }
    // b58db 12-17:舊首頁 39ac5 12-15 起是新版面,網站清單(ezHtml)不在那裡了;現在只畫在 r40 主機頁的 Ez2 那一盒(r40/ez2.html,同一支 ws.js 的 R40_EZ)⇒ 量那一頁
    let b = fs.readFileSync(f); const tag = '<script src="../ws.js"></script>'; if (p === PAGE) b = String(b).replace(tag, '<script src="/__pre.js"></script>' + tag + '<script src="/__m.js" defer></script>');
    rs.writeHead(200, { 'content-type': T[path.extname(f)] || 'application/octet-stream', 'cache-control': 'no-store' }); rs.end(b);
  });
  await new Promise((ok) => srv.listen(0, '127.0.0.1', ok));
  const all = [], bad = [], prof = fs.mkdtempSync(path.join(os.tmpdir(), 'aib-meters-'));
  const first = new Promise((ok) => { got = ok; }), ch = spawn(bin, ['--headless=new', '--disable-gpu', '--no-first-run', '--no-default-browser-check', '--disable-extensions', '--disable-background-networking', '--use-mock-keychain', '--remote-debugging-port=0', '--user-data-dir=' + prof, '--window-size=1400,2400', `http://127.0.0.1:${srv.address().port}${PAGE}`], { stdio: 'ignore', windowsHide: true });
  const gone = new Promise((ok) => ch.on('exit', ok)); ch.on('error', (e) => got({ err: e.message }));
  let res = first;
  for (let i = 0; i < LANGS.length; i++) {
    const t = setTimeout(() => got({ err: '等了 60 秒沒有結果' }), 60000), r = await res; clearTimeout(t);
    if (!Array.isArray(r.out)) { bad.push(LANGS[i] + ':' + r.err); break; }
    all.push(...r.out); if (r.out.length !== ROWS * WIDTHS.length) bad.push(`${LANGS[i]}:量到 ${r.out.length} 列,要 ${ROWS * WIDTHS.length}`);
    if (r.shut.groups !== 1 || r.shut.left || r.shut.cnt !== 1 || r.shut.look !== 1 || r.shut.high > 40.01) bad.push(LANGS[i] + ':全部收合後不對 ' + JSON.stringify(r.shut));
    if (i + 1 < LANGS.length) { lang = LANGS[i + 1]; res = new Promise((ok) => { got = ok; }); next(); }
  }
  next(); await close(ch, prof, gone); srv.close(); srv.closeAllConnections();
  try { fs.rmSync(prof, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }); } catch (e) { /* Windows 上檔還被占著就留給系統清 */ }
  for (const r of all) {
    const id = `${r.lang} ${r.w}px ${r.site}`;
    if (r.n !== 3) bad.push(id + ':不是三條 ' + r.n);
    if (r.high > 40.01) bad.push(`${id}:高 ${r.high} px,超過 40`);
    if (r.mid > 0.01) bad.push(`${id}:三條沒在同一條水平線,差 ${r.mid} px`);
    if (r.wide > 0.1) bad.push(`${id}:三條寬度差 ${r.wide} px`);
    if (r.bar < 15) bad.push(`${id}:條只剩 ${r.bar} px`);
    if (r.dot < -0.01 || (r.dot > 0.01 && !r.top)) bad.push(`${id}:左緣沒和圓點切齊,差 ${r.dot} px`);
    if (r.car > 0.1) bad.push(`${id}:右緣沒和箭頭切齊,差 ${r.car} px`);
    if (r.lines !== 1) bad.push(`${id}:網址折成 ${r.lines} 行`);
    if (r.name < 60) bad.push(`${id}:網址只剩 ${r.name} px`);
    if (/CPU|GB|%/.test(r.text)) bad.push(`${id}:沒滑到就出字 ${r.text}`);
    if (r.over > 0 || r.cnt > 0) bad.push(`${id}:超出那一列 ${r.over} ${r.cnt}`);
    if (r.plus) bad.push(`${id}:數量和「＋」疊在一起`);
    if (r.tip !== 4 || !r.tipIn) bad.push(`${id}:小框不對 ${r.tip} ${r.tipIn}`);
    if (r.cover) bad.push(`${id}:小框蓋住那一列`);
    if (r.moved) bad.push(`${id}:小框推動版面或收不掉`);
  }
  if (process.env.SHOW) for (const r of all) console.log(JSON.stringify(r));
  for (const b of bad.slice(0, 40)) console.error('FAIL: ' + b);
  console.log(`${bad.length ? 'FAIL' : 'ok'} - 網站清單:${all.length} 列、不合格 ${bad.length}`); process.exit(bad.length ? 1 : 0);
})().catch((e) => { console.error('FAIL: ' + (e && e.stack || e)); process.exit(1); });
