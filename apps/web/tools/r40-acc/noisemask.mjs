// 雜訊遮罩(aeb5c 審查 M1;b58db 12-15)
// 用法: node noisemask.mjs <run1 shots> <run2 shots> <run3 shots> [--out noise.json] [--cap 1] [--mods <有 pixelmatch、pngjs 的 node_modules>]
// 三次都是 r40b 規格檔本身、QA_PAUSE=1(截圖前停動畫)跑出來的。
// 一個像素算「自己會動」= run1 對 run2 不同,而且 run1 對 run3 也不同(兩次都還在動的交集);不往外擴。
// 比法同 aeb5c compare.mjs:pixelmatch threshold 0.1、includeAA:false;各張 .meta.json 的 mask 框(「—」、時間字)先塗掉，不算雜訊。
// 一張的雜訊 > --cap %(預設 1%):這張不給遮罩，判紅「自己就不穩，要查」;不會用大遮罩蓋過去。
// 輸出 noise.json:{ "<圖>.png": { pct, px, rects:[{x,y,w,h}] } }(只放 ≤ cap 的),和 noise.md 逐張列。
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';

const A = process.argv.slice(2), opt = (k, d) => { const i = A.indexOf(k); return i < 0 ? d : A[i + 1]; };
const [R1, R2, R3] = A;
if (!R1 || !R2 || !R3 || A.slice(0, 3).some((d) => d.startsWith('--'))) { console.error('用法: node noisemask.mjs <run1> <run2> <run3> [--out noise.json] [--cap 1] [--mods node_modules]'); process.exit(2); }
const CAP = Number(opt('--cap', 1)), OUT = path.resolve(opt('--out', 'noise.json'));
const MODS = opt('--mods', path.join(process.env.HOME, 'wt.noindex/r40-qa-aeb5c/tools/node_modules'));
const req = createRequire(path.join(MODS, 'x.js')), pixelmatch = req('pixelmatch'), { PNG } = req('pngjs');

const rd = (d, k) => PNG.sync.read(fs.readFileSync(path.join(d, k)));
const meta = (d, k) => { try { return JSON.parse(fs.readFileSync(path.join(d, k.replace(/\.png$/, '.meta.json')), 'utf8')); } catch { return null; } };
const paint = (img, r) => { const x0 = Math.max(0, Math.floor(r.x)), y0 = Math.max(0, Math.floor(r.y)), x1 = Math.min(img.width, Math.ceil(r.x + r.w)), y1 = Math.min(img.height, Math.ceil(r.y + r.h)); for (let y = y0; y < y1; y++) for (let x = x0; x < x1; x++) { const i = (y * img.width + x) * 4; img.data[i] = img.data[i + 1] = img.data[i + 2] = 0; img.data[i + 3] = 255; } };
// 不同的像素(diffMask:不同的畫紅、其他透明)
const moved = (a, b) => { const d = new PNG({ width: a.width, height: a.height }); pixelmatch(a.data, b.data, d.data, a.width, a.height, { threshold: 0.1, includeAA: false, diffMask: true, diffColor: [255, 0, 0] }); const m = new Uint8Array(a.width * a.height); for (let i = 0; i < m.length; i++) m[i] = d.data[i * 4 + 3] && d.data[i * 4] === 255 && d.data[i * 4 + 1] === 0 ? 1 : 0; return m; };
// 一列一列找連續段，上下一樣的段併成一塊(不擴)
function rects(m, w, h) {
  const out = [], open = new Map();
  for (let y = 0; y <= h; y++) {
    const runs = [];
    if (y < h) for (let x = 0; x < w;) { if (!m[y * w + x]) { x++; continue; } const x0 = x; while (x < w && m[y * w + x]) x++; runs.push(x0 + ',' + (x - x0)); }
    const now = new Set(runs);
    for (const [k, r] of open) if (!now.has(k)) { out.push(r); open.delete(k); }
    for (const k of runs) if (open.has(k)) open.get(k).h++; else { const [x, ww] = k.split(',').map(Number); open.set(k, { x, y, w: ww, h: 1 }); }
  }
  return out;
}

const pngs = (d) => new Set(fs.readdirSync(d).filter((f) => f.endsWith('.png')));
const s1 = pngs(R1), s2 = pngs(R2), s3 = pngs(R3);
const res = {}, rows = [], miss = [];
let over = 0, clean = 0, masked = 0;
for (const k of [...s1].sort()) {
  if (!s2.has(k) || !s3.has(k)) { miss.push(k); continue; }
  const a = rd(R1, k), b = rd(R2, k), c = rd(R3, k);
  if (a.width !== b.width || a.width !== c.width || a.height !== b.height || a.height !== c.height) { rows.push(`| ${k} | RED 三次尺寸不同 | | | |`); over++; continue; }
  for (const d of [R1, R2, R3]) for (const r of meta(d, k)?.mask || []) for (const t of [a, b, c]) paint(t, r);
  const m12 = moved(a, b), m13 = moved(a, c), m = new Uint8Array(m12.length);
  let px = 0, any = 0; for (let i = 0; i < m.length; i++) { if (m12[i] || m13[i]) any++; if ((m[i] = m12[i] & m13[i])) px++; }
  const pct = (100 * px) / m.length;
  if (!px) { clean++; if (any) rows.push(`| ${k} | 不遮(只有一次不同 ${any} px,不算會動) | 0 | 0 | |`); continue; }
  const rs = rects(m, a.width, a.height);
  if (pct > CAP) { over++; rows.push(`| ${k} | RED 自己就不穩(${pct.toFixed(2)}% > ${CAP}%),不給遮罩 | ${px} | ${rs.length} | ${pct.toFixed(3)} |`); continue; }
  masked++; res[k] = { pct: Number(pct.toFixed(4)), px, rects: rs };
  rows.push(`| ${k} | 遮 | ${px} | ${rs.length} | ${pct.toFixed(3)} |`);
}
fs.writeFileSync(OUT, JSON.stringify(res));
const md = [`# 雜訊遮罩 · ${new Date().toISOString()}`, '', `三次:${R1} · ${R2} · ${R3}`, `規則:run1≠run2 且 run1≠run3 的像素(pixelmatch 0.1、不算反鋸齒),不擴;每張上限 ${CAP}%;meta 的 mask 框先塗掉`, '',
  `結果:${s1.size} 張;完全不動 ${clean};遮 ${masked};自己不穩(紅)${over};三次沒都有 ${miss.length}`, '',
  '| 圖 | 判 | 會動的像素 | 塊數 | 佔整張 % |', '|---|---|---|---|---|', ...rows, '', miss.length ? '三次沒都有的:' + miss.join('、') : ''].join('\n');
fs.writeFileSync(OUT.replace(/\.json$/, '') + '.md', md + '\n');
console.log(`${s1.size} 張 · 不動 ${clean} · 遮 ${masked} · 紅 ${over} · 缺 ${miss.length} → ${OUT}`);
process.exit(over ? 1 : 0);
