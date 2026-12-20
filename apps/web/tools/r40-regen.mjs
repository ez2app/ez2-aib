// r40 三支產生器重跑 = dist(39ac5 12-15,9ad07:手改不能留在 dist,下次有人重跑就會蓋掉)
// 用法(倉根):node apps/web/tools/r40-regen.mjs <src-r40b 資料夾>
//   在暫存夾重跑 r40-split(<src>/index-r40b.html)、r40-chat(<src>、<src>/ob-inputs)、r40-flow(<src>/index-r40b.html),
//   每個產出檔都要和 apps/web/dist/r40 的同名檔逐位元相同;全部相同才寫 apps/web/tools/r40-gen.sums.json(每個檔的 sha256)。
//   ws-static 核 dist 的這些檔還是那個 sha256:直接改 dist 的產出檔會變紅 ⇒ 改法要寫成產生器的規則，重跑這支。
//   src-r40b 要用同資料夾有 meet40.js 的那一份(預覽根目錄那份旁邊沒有，r40-flow 會在 F2 停)。
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import crypto from 'node:crypto';
import { execFileSync } from 'node:child_process';

const src = process.argv[2];
if (!src || !fs.existsSync(path.join(src, 'index-r40b.html'))) { console.error('用法:node apps/web/tools/r40-regen.mjs <src-r40b 資料夾>'); process.exit(2); }
const DIST = 'apps/web/dist/r40', SUMS = 'apps/web/tools/r40-gen.sums.json';
const RUNS = [
  ['r40-split', [path.join(src, 'index-r40b.html')]],
  ['r40-chat', [src, path.join(src, 'ob-inputs')]],
  ['r40-flow', [path.join(src, 'index-r40b.html')]],
];
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'r40-regen-'));
const sha = (f) => crypto.createHash('sha256').update(fs.readFileSync(f, 'utf8').replace(/\r\n/g, '\n')).digest('hex'); // 照 LF 算(Windows 取出可能是 CRLF)
const files = {}, bad = [];
try {
  for (const [tool, args] of RUNS) {
    const out = path.join(tmp, tool);
    fs.mkdirSync(out);
    execFileSync(process.execPath, [`apps/web/tools/${tool}.mjs`, ...args, out], { stdio: ['ignore', 'ignore', 'inherit'] });
    for (const f of fs.readdirSync(out).sort()) {
      const d = path.join(DIST, f);
      if (files[f]) { bad.push(`${f}:兩支產生器都寫這個檔(${files[f].tool}、${tool})`); continue; }
      if (!fs.existsSync(d)) { bad.push(`${f}:dist 沒有這個檔`); continue; }
      if (!fs.readFileSync(path.join(out, f)).equals(fs.readFileSync(d))) bad.push(`${f}:${tool} 重跑跟 dist 不一樣`);
      files[f] = { tool, sha256: sha(d) };
    }
  }
} finally {
  fs.rmSync(tmp, { recursive: true, force: true });
}
if (bad.length) { console.error('重跑跟 dist 不一樣,沒有寫 ' + SUMS + ':\n  ' + bad.join('\n  ')); process.exit(1); }
const body = { note: '由 apps/web/tools/r40-regen.mjs 寫:這些 dist/r40 的檔是產生器的產出(重跑逐位元相同時的 sha256);要改請改 r40b 原稿或產生器的規則，再跑 r40-regen.mjs', files };
fs.writeFileSync(SUMS, JSON.stringify(body, null, 1) + '\n');
console.log(JSON.stringify({ ok: true, files: Object.keys(files).length, sums: SUMS }));
