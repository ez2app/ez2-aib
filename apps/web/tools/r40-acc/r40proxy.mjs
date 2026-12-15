// 測試用的小代理(b58db 12-15):在新版 aibd 包好之前,用舊的測試 aibd 實開 dist/r40/。
// /api/ 轉給測試 aibd(Origin 改成 aibd 自己的,等於內建頁);其他路徑讀這份工作樹的 apps/web/dist/。
// 只聽 127.0.0.1。用法: node r40proxy.mjs <dist 資料夾> <aibd 網址 http://127.0.0.1:7461> [port 7462]
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
const [dist, up, port = '7462'] = process.argv.slice(2);
const U = new URL(up), ROOT = path.resolve(dist);
const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8', '.json': 'application/json', '.png': 'image/png', '.svg': 'image/svg+xml', '.woff2': 'font/woff2' };
http.createServer((q, r) => {
  if (q.url.startsWith('/api/')) {
    const h = { ...q.headers, host: U.host }; if (h.origin) h.origin = U.origin; delete h.referer;
    const p = http.request({ host: U.hostname, port: U.port, path: q.url, method: q.method, headers: h }, (x) => { r.writeHead(x.statusCode, x.headers); x.pipe(r); });
    p.on('error', (e) => { r.writeHead(502); r.end(String(e)); });
    q.pipe(p); return;
  }
  const u0 = decodeURIComponent(q.url.split('?')[0].split('#')[0]), f = path.resolve(ROOT, '.' + (u0 === '/' ? '/index.html' : u0)); // 首頁 = 產品配對頁(入口走 /?to=r40)
  if (!f.startsWith(ROOT + path.sep) || !fs.existsSync(f) || !fs.statSync(f).isFile()) { r.writeHead(404); r.end('404'); return; }
  r.writeHead(200, { 'content-type': TYPES[path.extname(f)] || 'application/octet-stream', 'cache-control': 'no-store',
    'content-security-policy': "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data: blob:; connect-src 'self'; frame-ancestors 'self'" });
  fs.createReadStream(f).pipe(r);
}).listen(Number(port), '127.0.0.1', () => console.log('r40proxy http://127.0.0.1:' + port + '/r40/shell.html → ' + up));
