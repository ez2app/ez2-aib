// r40b 流程層(C 層，對話框裡的 .flw iframe)→ 產品的 r40/flow.html(39ac5 12-15 R40-0)
// 用法(倉根):node apps/web/tools/r40-flow.mjs <index-r40b.html> [輸出資料夾,預設 apps/web/dist/r40]
// r40b 把流程頁(9ad07 VIEW-ai-flow-plugin r33 經 merge40.py 併過)當字串塞在對話框 srcdoc 裡的 window.__FLOW;這裡解出來拆成檔。照搬，只換:
//   F1 行內 <style> → flow.css;選擇器 [style= → [data-st=
//   F2 第一段 <script>(就是 meet40.js,逐字相同才放行)→ <script src="meet40.js">
//   F2b meet40.js、flow.js 不放進 flow.html:r40-flow-data.js 讀完真資料才依序載入(flow.js 一載入就從 R 算樹與規章;aeb5c 12-15)
//   F3 第二段 <script> → flow.js;開頭的 const R={…}(12-14 那一刻的記錄快照，假資料)→ const R=r40flow.R(r40-flow-data.js)
//   F5 steps() 遇到沒有 st 的任務當成還沒走(R40-0 樹還沒接上)
//   F4 模板裡的 style="…" → data-st="…"(r40-st.js 套上)
import fs from 'node:fs';
import path from 'node:path';

const [src, outArg] = process.argv.slice(2);
if (!src) { console.error('用法:node apps/web/tools/r40-flow.mjs <index-r40b.html> [輸出資料夾]'); process.exit(2); }
const out = outArg || 'apps/web/dist/r40';
const die = (m) => { console.error(m); process.exit(1); };
const str = (s, at) => { if (s[at] !== '"') die('不是字串開頭'); let k = at + 1; while (s[k] !== '"') { if (s[k] === '\\') k++; k++; } return [JSON.parse(s.slice(at, k + 1)), k + 1]; };
const html = fs.readFileSync(src, 'utf8');
const ci = html.indexOf(',CHAT="');
if (ci < 0) die('找不到 CHAT');
const [chat] = str(html, ci + 6);
const fi = chat.indexOf('window.__FLOW=');
if (fi < 0 || chat.indexOf('window.__FLOW=', fi + 1) >= 0) die('window.__FLOW 不是剛好一處');
const [flow] = str(chat, fi + 14);

const tags = [...flow.matchAll(/<(script|style)\b[^>]*>/g)];
if (tags.map((m) => m[1]).join() !== 'style,script,script') die('流程頁不是 style + 兩段 script:' + tags.map((m) => m[1]).join());
const body = (m) => flow.slice(m.index + m[0].length, flow.indexOf('</' + m[1] + '>', m.index));
let css = body(tags[0]);
const meet = body(tags[1]);
let js = body(tags[2]);
const R = path.dirname(src);
const meetFile = path.join(R, 'meet40.js');
if (!fs.existsSync(meetFile) || fs.readFileSync(meetFile, 'utf8').trim() !== meet.trim()) die('F2:流程頁裡的 meet 和 meet40.js 不一樣');
const markup = flow.slice(flow.indexOf('</style>') + 8, tags[1].index).trim();
const head = flow.slice(0, tags[0].index).replace(/<title>[^<]*<\/title>/, '<title>這個專案</title>');
if (/\sstyle=/.test(markup)) die('流程頁的骨架有行內 style');

// F3
if (!js.startsWith('\nconst R={')) die('F3:第二段 script 不是 const R= 開頭');
{
  let d = 0, i = js.indexOf('{');
  for (;; i++) { const c = js[i]; if (c === '{') d++; else if (c === '}') { if (--d === 0) break; } else if (c === '"') { i++; while (js[i] !== '"') { if (js[i] === '\\') i++; i++; } } }
  if (js[i + 1] !== ';') die('F3:const R 後面不是分號');
  js = '\nconst R=r40flow.R' + js.slice(i + 1);
}
// F5 沒有記錄的任務(還沒接上的專案樹)沒有 st:當成還沒走，不讓整頁停掉
{
  const a = 'steps=a=>[a.reduce((n,i)=>n+i.st.filter(x=>x===2).length,0),a.length*10]';
  if (js.split(a).length !== 2) die('F5:steps 不是剛好一處');
  js = js.replace(a, () => 'steps=a=>[a.reduce((n,i)=>n+(i.st||[]).filter(x=>x===2).length,0),a.length*10]');
}
// F1、F4
css = css.replace(/\[style="/g, '[data-st="');
const nSt = (js.match(/\sstyle=\\?"/g) || []).length;
js = js.replace(/(\s)style=(\\?)"/g, '$1data-st=$2"');
if (/\sstyle=\\?"/.test(js) || /createElement\('style'\)/.test(js) || /\bsrcdoc\b/.test(js)) die('F4:還有行內 style / srcdoc');

fs.mkdirSync(out, { recursive: true });
fs.writeFileSync(path.join(out, 'flow.css'), '/* 由 apps/web/tools/r40-flow.mjs 從 r40b 的流程頁搬過來 */\n' + css.trim() + '\n');
fs.writeFileSync(path.join(out, 'flow.js'), '// 由 apps/web/tools/r40-flow.mjs 從 r40b 的流程頁搬過來;要改請改 r40b 原稿或搬法，不要手改這個檔\n' + js.trim() + '\n');
fs.writeFileSync(path.join(out, 'flow.html'), `${head.trim().replace('<html lang="zh-TW">', '<html lang="zh-TW" data-frame="r40">')}
<meta name="referrer" content="no-referrer">
<link rel="stylesheet" href="flow.css">
<link rel="stylesheet" href="r40-extra.css">
<script src="r40-st.js"></script>
<script src="r40-flow-data.js"></script>
${markup}
</html>
`);
console.log(JSON.stringify({ out, flow: flow.length, css: css.length, js: js.length, styleAttrs: nSt }));
