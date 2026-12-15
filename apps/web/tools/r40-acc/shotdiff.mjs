// r40b 畫面一致版驗收:真頁面截圖 vs shots40 逐張比(b58db 12-15,MAP-r40b-real §3)
// 用法: node shotdiff.mjs <基準資料夾 shots40> <新截圖資料夾> <輸出資料夾> [遮罩.json]
// - 比法照 pixelmatch:YIQ 色差,threshold 0.1,反鋸齒的像素不算(includeAA:false)
// - 遮罩.json: { "<截圖名>": [[x,y,w,h,"為什麼"],...], "*": [...] } 遮住的格子不比(「—」取代真數字、時間字)
// - 通過:不同的像素 ≤ 0.5%,且尺寸一樣;沒有對應新圖的算「缺」
// - 不需要另外裝套件:圖在 headless Chrome 的 canvas 裡解、在頁面裡算
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

const [base, got, out, maskFile] = process.argv.slice(2);
if (!base || !got || !out) { console.error('用法: node shotdiff.mjs <shots40> <新截圖> <輸出> [遮罩.json]'); process.exit(2); }
const LIMIT = Number(process.env.R40_DIFF_LIMIT || 0.5); // %
// r40b 的截圖底下有 54px 的預覽工具列(position:fixed,#app 高 = 視窗 − 54);真頁面用 (W, H−54) 截,基準圖切掉底下 54px 再比
const CROP = Number(process.env.R40_CROP_BOTTOM ?? 54);
const CHROME = process.env.R40_CHROME || (process.env.HOME || '') + '/.cache/puppeteer/chrome-headless-shell/mac_arm-150.0.7871.24/chrome-headless-shell-mac-arm64/chrome-headless-shell';
const PORT = Number(process.env.R40_CDP_PORT || 9493);
const masks = maskFile ? JSON.parse(fs.readFileSync(maskFile, 'utf8')) : {};
// R40_EMIT_MASK=<檔>:把這次有差的地方寫成遮罩(用來量 r40b 自己重跑一次會動的區塊)
const EMIT = process.env.R40_EMIT_MASK || '', emitted = {};
fs.mkdirSync(out, { recursive: true });

const prof = fs.mkdtempSync('/tmp/r40diff-');
const c = spawn(CHROME, ['--headless', '--disable-gpu', `--user-data-dir=${prof}`, `--remote-debugging-port=${PORT}`, 'about:blank'], { stdio: 'ignore' });
const zz = (ms) => new Promise((r) => setTimeout(r, ms));
let t;
for (let i = 0; i < 40 && !t; i++) { await zz(250); try { t = (await (await fetch(`http://127.0.0.1:${PORT}/json`)).json()).find((x) => x.type === 'page'); } catch {} }
if (!t) { console.error('Chrome 沒起來'); c.kill(); process.exit(1); }
const ws = new WebSocket(t.webSocketDebuggerUrl);
await new Promise((r) => { ws.onopen = r; });
let n = 0; const w = {};
ws.onmessage = (m) => { const d = JSON.parse(m.data); if (d.id) w[d.id]?.(d); };
const s = (method, params = {}) => new Promise((r) => { w[++n] = r; ws.send(JSON.stringify({ id: n, method, params })); });
const ev = async (e) => { const r = await s('Runtime.evaluate', { expression: e, awaitPromise: true, returnByValue: true }); if (r.result.exceptionDetails) throw new Error(r.result.exceptionDetails.exception?.description || 'eval'); return r.result.result?.value; };

// 頁面裡的比對程式(pixelmatch 的算法,MIT,照原意重寫)
await ev(`(()=>{
const y=(r,g,b)=>r*0.29889531+g*0.58662247+b*0.11448223,i=(r,g,b)=>r*0.59597799-g*0.2741761-b*0.32180189,q=(r,g,b)=>r*0.21147017-g*0.52261711+b*0.31114694,bl=(c,a)=>255+(c-255)*a;
function cd(a,b,k,m,yo){let r1=a[k],g1=a[k+1],b1=a[k+2],a1=a[k+3],r2=b[m],g2=b[m+1],b2=b[m+2],a2=b[m+3];if(a1===a2&&r1===r2&&g1===g2&&b1===b2)return 0;
 if(a1<255){a1/=255;r1=bl(r1,a1);g1=bl(g1,a1);b1=bl(b1,a1)}if(a2<255){a2/=255;r2=bl(r2,a2);g2=bl(g2,a2);b2=bl(b2,a2)}
 const y1=y(r1,g1,b1),y2=y(r2,g2,b2),dy=y1-y2;if(yo)return dy;const di=i(r1,g1,b1)-i(r2,g2,b2),dq=q(r1,g1,b1)-q(r2,g2,b2),d=0.5053*dy*dy+0.299*di*di+0.1957*dq*dq;return y1>y2?-d:d}
function sib(img,x1,y1,w,h){const x0=Math.max(x1-1,0),y0=Math.max(y1-1,0),x2=Math.min(x1+1,w-1),y2=Math.min(y1+1,h-1),p=(y1*w+x1)*4;let z=x1===x0||x1===x2||y1===y0||y1===y2?1:0;
 for(let x=x0;x<=x2;x++)for(let yy=y0;yy<=y2;yy++){if(x===x1&&yy===y1)continue;const p2=(yy*w+x)*4;if(img[p]===img[p2]&&img[p+1]===img[p2+1]&&img[p+2]===img[p2+2]&&img[p+3]===img[p2+3])z++;if(z>2)return true}return false}
function aa(img,x1,y1,w,h,img2){const x0=Math.max(x1-1,0),y0=Math.max(y1-1,0),x2=Math.min(x1+1,w-1),y2=Math.min(y1+1,h-1),p=(y1*w+x1)*4;let z=x1===x0||x1===x2||y1===y0||y1===y2?1:0,mn=0,mx=0,mnX,mnY,mxX,mxY;
 for(let x=x0;x<=x2;x++)for(let yy=y0;yy<=y2;yy++){if(x===x1&&yy===y1)continue;const d=cd(img,img,p,(yy*w+x)*4,true);if(d===0){z++;if(z>2)return false}else if(d<mn){mn=d;mnX=x;mnY=yy}else if(d>mx){mx=d;mxX=x;mxY=yy}}
 if(mn===0||mx===0)return false;return(sib(img,mnX,mnY,w,h)&&sib(img2,mnX,mnY,w,h))||(sib(img,mxX,mxY,w,h)&&sib(img2,mxX,mxY,w,h))}
const load=u=>new Promise((ok,no)=>{const im=new Image();im.onload=()=>ok(im);im.onerror=no;im.src=u});
const px=(im,hh)=>{const c=document.createElement('canvas');c.width=im.width;c.height=hh;const x=c.getContext('2d',{willReadFrequently:true});x.drawImage(im,0,0);return x.getImageData(0,0,im.width,hh)};
window.__cmp=async(ua,ub,mask,th,crop)=>{const A=await load(ua),B=await load(ub);const ah=A.height-crop===B.height?B.height:A.height;if(A.width!==B.width||ah!==B.height)return{size:[A.width,A.height,B.width,B.height]};
 const w=A.width,h=ah,a=px(A,h).data,b=px(B,h).data,o=new ImageData(w,h),od=o.data,M=new Uint8Array(w*h);let masked=0;
 for(const[mx,my,mw,mh]of mask)for(let yy=Math.max(0,my);yy<Math.min(h,my+mh);yy++)for(let x=Math.max(0,mx);x<Math.min(w,mx+mw);x++){if(!M[yy*w+x])masked++;M[yy*w+x]=1}
 const max=35215*th*th;let diff=0,aac=0;const TL=new Set();
 for(let yy=0;yy<h;yy++)for(let x=0;x<w;x++){const k=yy*w+x,p=k*4,g=Math.round(255+(y(a[p],a[p+1],a[p+2])-255)*0.1);od[p]=od[p+1]=od[p+2]=g;od[p+3]=255;
  if(M[k]){od[p]=80;od[p+1]=80;od[p+2]=200;continue}const d=cd(a,b,p,p,false);if(Math.abs(d)>max){if(aa(a,x,yy,w,h,b)||aa(b,x,yy,w,h,a)){aac++;od[p]=255;od[p+1]=255;od[p+2]=0}else{diff++;od[p]=255;od[p+1]=0;od[p+2]=0;TL.add((yy>>4)*4096+(x>>4))}}}
 const c=document.createElement('canvas');c.width=w;c.height=h;c.getContext('2d').putImageData(o,0,0);
 return{w,h,diff,aa:aac,masked,pct:diff/(w*h-masked||1)*100,png:diff?c.toDataURL('image/png').split(',')[1]:'',tiles:[...TL]}};
return 1})()`);

const names = fs.readdirSync(base).filter((f) => f.endsWith('.png')).sort();
const rows = []; let pass = 0, fail = 0, miss = 0;
const url = (f) => 'data:image/png;base64,' + fs.readFileSync(f).toString('base64');
for (const f of names) {
  const k = f.slice(0, -4), g = path.join(got, f);
  if (!fs.existsSync(g)) { rows.push([k, '缺', '', '', '']); miss++; continue; }
  const side = (dir) => { try { return JSON.parse(fs.readFileSync(path.join(dir, k + '.rects.json'), 'utf8')); } catch { return []; } };
  const mask = [...(masks['*'] || []), ...(masks[k] || []), ...side(base), ...side(got)];
  const r = await ev(`__cmp(${JSON.stringify(url(path.join(base, f)))},${JSON.stringify(url(g))},${JSON.stringify(mask)},0.1,${CROP})`);
  if (r.size) { rows.push([k, '尺寸不同', `${r.size[0]}×${r.size[1]} → ${r.size[2]}×${r.size[3]}`, '', '']); fail++; continue; }
  const ok = r.pct <= LIMIT;
  if (r.png) fs.writeFileSync(path.join(out, k + '.diff.png'), Buffer.from(r.png, 'base64'));
  rows.push([k, ok ? '過' : '不過', r.pct.toFixed(3) + '%', String(r.aa), String(r.masked)]);
  if (EMIT && r.tiles.length) { // 有差的 16px 格子往外擴一格,同一列相連的併成一個框
    const on = new Set(); for (const v of r.tiles) { const ty = Math.floor(v / 4096), tx = v % 4096; for (let dy = -1; dy <= 1; dy++) for (let dx = -1; dx <= 1; dx++) on.add((ty + dy) * 4096 + tx + dx); }
    const L = [], byRow = {}; for (const v of on) { const ty = Math.floor(v / 4096), tx = v % 4096; if (ty < 0 || tx < 0) continue; (byRow[ty] ||= []).push(tx); }
    for (const ty of Object.keys(byRow).map(Number).sort((a, b) => a - b)) { const xs = byRow[ty].sort((a, b) => a - b); let x0 = xs[0], px = xs[0]; for (const x of [...xs.slice(1), Infinity]) { if (x === px + 1) { px = x; continue; } L.push([x0 * 16, ty * 16, (px - x0 + 1) * 16, 16, 'noise']); x0 = px = x; } }
    emitted[k] = L;
  }
  ok ? pass++ : fail++;
}
const md = [`# shots40 逐張比對(${new Date().toISOString()})`, '',
  `基準 ${base}  新圖 ${got}  遮罩 ${maskFile || '無'}  門檻 ≤ ${LIMIT}%(反鋸齒不算,threshold 0.1;新圖若比基準矮 ${CROP}px,基準切掉底下預覽工具列再比)`, '',
  `合計 ${names.length} 張:過 ${pass}、不過 ${fail}、缺 ${miss}`, '',
  '| 截圖 | 結果 | 不同像素 | 反鋸齒(不算) | 遮罩像素 |', '|---|---|---|---|---|',
  ...rows.map((r) => `| ${r.join(' | ')} |`), '',
  '紅 = 不同,黃 = 反鋸齒,藍 = 遮罩。差異圖在同一資料夾 <名>.diff.png。'].join('\n');
fs.writeFileSync(path.join(out, 'REPORT.md'), md);
fs.writeFileSync(path.join(out, 'report.json'), JSON.stringify({ base, got, limit: LIMIT, pass, fail, miss, rows }, null, 1));
if (EMIT) { fs.writeFileSync(EMIT, JSON.stringify(emitted)); console.log(`遮罩 ${Object.keys(emitted).length} 張 → ${EMIT}`); }
console.log(`過 ${pass} 不過 ${fail} 缺 ${miss} → ${out}/REPORT.md`);
ws.close(); c.kill(); await zz(300); try { fs.rmSync(prof, { recursive: true, force: true }); } catch {}
process.exit(fail || miss ? 1 : 0);
