// 測試用的小代理(b58db 12-15):在新版 aibd 包好之前,用舊的測試 aibd 實開 dist/r40/。
// /api/ 轉給測試 aibd(Origin 改成 aibd 自己的,等於內建頁);其他路徑讀這份工作樹的 apps/web/dist/。
// 只聽 127.0.0.1。用法: node r40proxy.mjs <dist 資料夾> <aibd 網址 http://127.0.0.1:7461> [port 7462]
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
const [dist, up, port = '7462'] = process.argv.slice(2);
const U = new URL(up), ROOT = path.resolve(dist);
const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8', '.json': 'application/json', '.png': 'image/png', '.svg': 'image/svg+xml', '.woff2': 'font/woff2' };
http.createServer((q, r) => {
  if (q.url.startsWith('/api/')) {
    // R40_FAIL_HOST=1:/api/v1/host 回 503(看「讀不到」時畫面長怎樣;39ac5 12-15 資源曲線空框)
    if (process.env.R40_FAIL_HOST && q.url.startsWith('/api/v1/host')) { r.writeHead(503, { 'content-type': 'application/json' }); r.end('{"code":"test_fail"}'); return; }
    const h = { ...q.headers, host: U.host }; if (h.origin) h.origin = U.origin; delete h.referer;
    const p = http.request({ host: U.hostname, port: U.port, path: q.url, method: q.method, headers: h }, (x) => { r.writeHead(x.statusCode, x.headers); x.pipe(r); });
    p.on('error', (e) => { r.writeHead(502); r.end(String(e)); });
    // R40_SLOW_OPEN=毫秒:thread_open 的回應晚這麼久才回(重現「共同對話還在建、席陸續開好」那一段,9ad07 12-15 急件)
    // R40_SLOW_SEAT=毫秒:seat_open 隨機晚 0..毫秒 才送出(席陸續開好)
    // R40_LOG_ACTS=檔名:每一個 POST /api/v1/act 記一行「送出的頁(referer 的路徑) act 名」(39ac5 12-15:數對話框開著時發了幾次 ez2_host_*)
    const slow = Number(process.env.R40_SLOW_OPEN || 0), slowSeat = Number(process.env.R40_SLOW_SEAT || 0), logActs = process.env.R40_LOG_ACTS || '';
    const from = (() => { try { return new URL(q.headers.referer || '').pathname; } catch (e) { return '?'; } })();
    if ((!slow && !slowSeat && !logActs) || q.method !== 'POST') { q.pipe(p); return; }
    const B = []; q.on('data', (d) => B.push(d)); q.on('end', () => { const b = Buffer.concat(B), t = b.toString(); const go = () => p.end(b);
      if (logActs && q.url.startsWith('/api/v1/act')) fs.appendFileSync(logActs, from + ' ' + ((/"type":"([a-z0-9_]+)"/.exec(t) || [])[1] || '?') + '\n');
      if (slow && /"type":"thread_open"/.test(t)) setTimeout(go, slow); else if (slowSeat && /"type":"seat_open"/.test(t)) setTimeout(go, Math.random() * slowSeat); else go(); });
    return;
  }
  const u0 = decodeURIComponent(q.url.split('?')[0].split('#')[0]), f = path.resolve(ROOT, '.' + (u0 === '/' ? '/index.html' : u0)); // 首頁 = 產品配對頁(入口走 /?to=r40)
  if (!f.startsWith(ROOT + path.sep) || !fs.existsSync(f) || !fs.statSync(f).isFile()) { r.writeHead(404); r.end('404'); return; }
  // R40_ETAG=1:跟 aibd static_files.rs 一樣送 no-cache + 內容 ETag、帶 If-None-Match 對得上回 304(量 ⌘R 快取用;預設照舊 no-store)
  const etag = process.env.R40_ETAG ? '"' + crypto.createHash('sha256').update(fs.readFileSync(f)).digest('hex').slice(0, 32) + '"' : '';
  if (etag && q.headers['if-none-match'] === etag) { r.writeHead(304, { etag, 'cache-control': 'no-cache' }); r.end(); return; }
  r.writeHead(200, { 'content-type': TYPES[path.extname(f)] || 'application/octet-stream', 'cache-control': etag ? 'no-cache' : 'no-store', ...(etag ? { etag } : {}),
    'content-security-policy': "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data: blob:; connect-src 'self'; frame-ancestors 'self'" });
  fs.createReadStream(f).pipe(r);
}).listen(Number(port), '127.0.0.1', () => console.log('r40proxy http://127.0.0.1:' + port + '/r40/shell.html → ' + up));
