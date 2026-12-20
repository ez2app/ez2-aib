// 把 r40b 的 walk40*.mjs 轉成驗收用的版本(b58db 12-15,MAP-r40b-real §3)
// 用法: node walkport.mjs <src-r40b 資料夾> <輸出資料夾>
// 轉出來的 walk 讀這些環境變數:
//   R40_OUT   截圖和 profile 放哪(預設 /tmp/r40run);截圖在 $R40_OUT/shots
//   R40_URL   真頁面網址(例如 http://127.0.0.1:7461/r40/shell.html);沒設就照舊開 argv[2] 的檔
//   R40_REAL  =1 時視窗高度少 54px(真頁面沒有預覽工具列,見 shotdiff.mjs 的 CROP)
//   R40_PORT  CDP port(預設照原檔 +100,免得和原本的走查撞)
// 每張截圖另存 <名>.rects.json:頁面上 [data-todo] / .r40-todo(「還沒接上」的「—」)的位置,
// 給 shotdiff 當遮罩;r40b 自己跑時是空的。
import fs from 'node:fs';
import path from 'node:path';

const [src, dst] = process.argv.slice(2);
if (!src || !dst) { console.error('用法: node walkport.mjs <src-r40b> <輸出>'); process.exit(2); }
fs.mkdirSync(dst, { recursive: true });
const one = (t, a, b, file) => { if (!t.includes(a)) throw new Error(`${file}: 找不到 ${a.slice(0, 60)}`); return t.replace(a, b); };

const HEAD = `const R40_OUT = process.env.R40_OUT || '/tmp/r40run', R40_REAL = process.env.R40_REAL === '1';
const R40_NAV = (f, h = '') => (process.env.R40_URL ? process.env.R40_URL.replace(/#.*$/, '') : 'file://' + f) + h;
fs.mkdirSync(R40_OUT + '/shots', { recursive: true });
`;
// 「—」的格子:頂層和每一層同源 iframe 都找,座標換成頂層視窗的
const RECTS = `(()=>{const L=[];const go=(d,ox,oy)=>{for(const e of d.querySelectorAll('[data-todo],.r40-todo')){const r=e.getBoundingClientRect();if(r.width&&r.height)L.push([Math.floor(r.x+ox),Math.floor(r.y+oy),Math.ceil(r.width)+1,Math.ceil(r.height)+1,'todo:'+(e.dataset.todo||'')])}for(const f of d.querySelectorAll('iframe')){try{const r=f.getBoundingClientRect();if(f.contentDocument)go(f.contentDocument,ox+r.x,oy+r.y)}catch(e){}}};go(document,0,0);return L})()`;

let n = 0;
for (const file of fs.readdirSync(src).filter((f) => /^walk40[a-z]?\.mjs$/.test(f)).sort()) {
  let t = fs.readFileSync(path.join(src, file), 'utf8');
  t = one(t, "import fs from 'node:fs';\n", "import fs from 'node:fs';\n" + HEAD, file);
  t = one(t, "out = '/tmp/ob/shots40'", "out = R40_OUT + '/shots'", file);
  t = t.replace(/--user-data-dir=\/tmp\/ob\/(prof[\w]*)/g, (_, p) => `--user-data-dir=' + R40_OUT + '/${p}`);
  const port = (t.match(/remote-debugging-port=(\d+)/) || [])[1];
  if (!port) throw new Error(file + ': 沒有 port');
  const np = `' + (process.env.R40_PORT || ${Number(port) + 100}) + '`;
  t = t.replaceAll(`--remote-debugging-port=${port}`, `--remote-debugging-port=${np}`).replaceAll(`127.0.0.1:${port}/json`, `127.0.0.1:${np}/json`);
  t = t.replaceAll("url: 'file://' + f + '#talk'", "url: R40_NAV(f, '#talk')").replaceAll("url: 'file://' + f }", 'url: R40_NAV(f) }');
  t = t.replace(/^const size = \(W, H\) => s\('Emulation\.setDeviceMetricsOverride', \{ width: W, height: H,/m,
    "const size = (W, H) => s('Emulation.setDeviceMetricsOverride', { width: W, height: R40_REAL ? H - 54 : H,");
  t = t.replace(/^const shot = async \(k\) => \{ const r = await s\('Page\.captureScreenshot', \{ format: 'png' \}\); fs\.writeFileSync\(`\$\{out\}\/\$\{k\}\.png`, Buffer\.from\(r\.result\.data, 'base64'\)\); \};/m,
    "const shot = async (k) => { const r = await s('Page.captureScreenshot', { format: 'png' }); fs.writeFileSync(`${out}/${k}.png`, Buffer.from(r.result.data, 'base64')); try { fs.writeFileSync(`${out}/${k}.rects.json`, JSON.stringify(await ev(" + JSON.stringify(RECTS) + ") || [])); } catch {} };");
  if (!t.includes('.rects.json')) throw new Error(file + ': shot() 的樣子和預期不同,沒掛上');
  if (!t.includes('R40_NAV(')) throw new Error(file + ': 沒有換到開頁網址');
  // 其餘寫到 /tmp/ob 的(例如 knob 圖)也改到 R40_OUT
  t = t.replaceAll("'/tmp/ob/", "R40_OUT + '/");
  const left = (t.match(/\/tmp\/ob/g) || []).length;
  if (left) throw new Error(`${file}: 還有 ${left} 處 /tmp/ob`);
  fs.writeFileSync(path.join(dst, file), t);
  n++;
}
console.log(`轉好 ${n} 支 → ${dst}`);
