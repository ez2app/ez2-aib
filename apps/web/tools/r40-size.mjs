// r46 字的大小(39ac5 12-18,9ad07 派;做法見 pending/NOTE-r45-textsize-39ac5-1218.md B2):
//   原本的 css 一行都不改。照每一頁實際載入的 css(順序照載入),把每條「寫死大小」的字級 / 行高抄一條出來,
//   值改成 calc(原值*var(--fz,1)),選擇器最後一節加 :not(#r40fz)(權重 +1 個 id,比到的元素不變)⇒
//   每條覆寫都蓋過它的原條,覆寫條彼此的勝負跟原條一樣(同權重照順序)。
//   產出 dist/r40/r40-size-<頁>.css;r40-look.js 只在字的大小不是預設(fz ≠ 1)時才插進這一頁 ⇒ 預設時畫面一位元不變。
//   相對大小(em / % / 關鍵字)本來就跟著父層,照原值抄(只為了權重一致,值不變)。
// 用法(倉根):node apps/web/tools/r40-size.mjs          寫四張表
//             node apps/web/tools/r40-size.mjs --check  只比對(跟 dist 不同就結束碼 1;ws-static 也照這個比)
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const R40 = path.join(HERE, '../dist/r40');
// 每一頁載入的 css,照載入順序:<link> 的順序,再加 JS 後來插進來的(r40-qa / aib-host / aib-brain-lib)、calendar.js 裡的 CSS 字串
export const DOCS = {
  shell: ['shell.css', 'brands.css', 'r40-extra.css', 'widgets/aib-brain-lib/aib-brain-lib.css'],
  chat: ['../ws.css', 'chat.css', 'chat-brands.css', 'r40-extra.css', 'widgets/nixie.css', 'widgets/calendar.css', 'widgets/r40-widgets.css', 'js:widgets/calendar.js', 'r40-qa.css', 'widgets/aib-host/aib-host.css', 'widgets/aib-brain-lib/aib-brain-lib.css'],
  flow: ['flow.css', 'r40-extra.css'],
  ez2: ['../ws.css', 'r40-extra.css'],
};
const BUMP = ':not(#r40fz)';

// 字串、括號裡的不算;回傳頂層切開的片段
function splitTop(s, sep) {
  const out = []; let d = 0, q = '', cur = '';
  for (let i = 0; i < s.length; i++) {
    const c = s[i];
    if (q) { cur += c; if (c === '\\') { cur += s[++i] || ''; continue; } if (c === q) q = ''; continue; }
    if (c === '"' || c === "'") { q = c; cur += c; continue; }
    if (c === '(' || c === '[') d++; else if (c === ')' || c === ']') d--;
    if (c === sep && d === 0) { out.push(cur); cur = ''; continue; }
    cur += c;
  }
  out.push(cur); return out;
}
// 一層一層讀:{sel, body} 或 {at, kids}
function parse(s) {
  const nodes = []; let i = 0;
  const skipWs = () => { while (i < s.length && /\s/.test(s[i])) i++; };
  while (i < s.length) {
    skipWs(); if (i >= s.length) break;
    // 讀到 { 或 ;(頂層)
    let j = i, q = '', d = 0;
    for (; j < s.length; j++) { const c = s[j]; if (q) { if (c === '\\') { j++; continue; } if (c === q) q = ''; continue; } if (c === '"' || c === "'") { q = c; continue; } if (c === '(') d++; else if (c === ')') d--; else if (d === 0 && (c === '{' || c === ';' || c === '}')) break; }
    const head = s.slice(i, j).trim();
    if (j >= s.length) break;
    if (s[j] === ';' || s[j] === '}') { i = j + 1; continue; } // @import / @charset / 多的 }
    // 找配對的 }
    let k = j + 1, depth = 1; q = '';
    for (; k < s.length && depth; k++) { const c = s[k]; if (q) { if (c === '\\') { k++; continue; } if (c === q) q = ''; continue; } if (c === '"' || c === "'") { q = c; continue; } if (c === '{') depth++; else if (c === '}') depth--; }
    const inner = s.slice(j + 1, k - 1);
    if (head.startsWith('@')) {
      const name = head.slice(1).split(/[\s(]/)[0].toLowerCase();
      if (['media', 'supports', 'container', 'layer', 'document', 'scope'].includes(name)) nodes.push({ at: head, kids: parse(inner) });
      // @keyframes / @font-face / @page …:不是字級,不抄
    } else nodes.push({ sel: head, body: inner });
    i = k;
  }
  return nodes;
}
// 相對的(em / % / 關鍵字 / 沒單位的行高)照原值也抄一條:覆寫條權重都多一個 id,原本靠權重贏的相對字級不抄就會輸給別條的覆寫
const REL = /^(inherit|initial|unset|revert|revert-layer|smaller|larger|normal|xx-small|x-small|small|medium|large|x-large|xx-large|xxx-large|math)$|^-?[\d.]+(em|rem|%|ex|ch|lh|rlh|cap|ic)$|^-?[\d.]+$/i;
const scale = (v) => (REL.test(v) ? v : `calc(${/^[\w.-]+$/.test(v) ? v : '(' + v + ')'}*var(--fz,1))`);
const SYSF = /^(caption|icon|menu|message-box|small-caption|status-bar)$/i;
// font 簡寫:字級是 font-family 前面那一個(可接 /行高);只有關鍵字(inherit…)就字級、行高都是它;沒寫行高 = normal
function fromFont(v) {
  const w = v.trim(); // 呼叫端在後面補了一個空白(給下面的比對用);關鍵字要用去掉空白的比
  if (/^(inherit|initial|unset|revert|revert-layer)$/i.test(w)) return [['font-size', w], ['line-height', w]];
  if (SYSF.test(w)) return [];
  const m = v.match(/(?:^|\s)((?:-?[\d.]+(?:px|pt|vw|vh|vmin|vmax|cqi|q|mm|cm|in|pc|em|rem|%|ex|ch))|var\([^)]*\)|calc\([^)]*\)|clamp\([^)]*\)|min\([^)]*\)|max\([^)]*\)|xx-small|x-small|small|medium|large|x-large|xx-large|smaller|larger)(?:\s*\/\s*([^\s]+))?\s/i);
  if (!m) return [];
  return [['font-size', scale(m[1])], ['line-height', m[2] ? scale(m[2]) : 'normal']];
}
function decls(body) {
  const out = [];
  for (const d of splitTop(body, ';')) {
    const c = d.indexOf(':'); if (c < 0) continue;
    const p = d.slice(0, c).trim().toLowerCase(); let v = d.slice(c + 1).trim(); if (!v) continue;
    const imp = /!\s*important\s*$/i.test(v); if (imp) v = v.replace(/!\s*important\s*$/i, '').trim();
    const tag = imp ? ' !important' : '';
    if (p === 'font-size' || p === 'line-height') out.push([p, scale(v) + tag]);
    else if (p === 'font') for (const [k, x] of fromFont(v + ' ')) out.push([k, x + tag]);
    else if (p === 'all' && /^(inherit|initial|unset|revert|revert-layer)$/i.test(v)) { out.push(['font-size', v + tag]); out.push(['line-height', v + tag]); } // all:unset 也會改字級(.ar button、.cd>button …)
  }
  return out;
}
// 選擇器最後一節加權重(偽元素前面)
function bump(sel) {
  return splitTop(sel, ',').map((s) => {
    s = s.trim(); if (!s) return s;
    let d = 0, q = '', at = s.length;
    for (let i = 0; i < s.length; i++) { const c = s[i]; if (q) { if (c === '\\') { i++; continue; } if (c === q) q = ''; continue; } if (c === '"' || c === "'") { q = c; continue; } if (c === '(' || c === '[') d++; else if (c === ')' || c === ']') d--; else if (d === 0 && c === ':' && (s[i + 1] === ':' || /^:(before|after|first-line|first-letter)\b/i.test(s.slice(i)))) { at = i; break; } }
    return s.slice(0, at) + BUMP + s.slice(at);
  }).join(',');
}
function emit(nodes, pad = '') {
  let o = '';
  for (const n of nodes) {
    if (n.kids) { const x = emit(n.kids, pad + ' '); if (x) o += `${pad}${n.at}{\n${x}${pad}}\n`; continue; }
    const ds = decls(n.body); if (!ds.length) continue;
    o += `${pad}${bump(n.sel)}{${ds.map(([k, v]) => k + ':' + v).join(';')}}\n`;
  }
  return o;
}
const strip = (s) => s.replace(/\/\*[\s\S]*?\*\//g, '');
function source(f) {
  if (f.startsWith('js:')) { // calendar.js 的 const CSS = `…`(裡面沒有 ${})
    const t = fs.readFileSync(path.join(R40, f.slice(3)), 'utf8'), m = t.match(/const CSS = `([^`]*)`/);
    if (!m || m[1].includes('${')) throw new Error(f + ':找不到 const CSS 字串(或裡面有 ${})');
    return m[1];
  }
  return fs.readFileSync(path.join(R40, f), 'utf8');
}
// 量過的補正(只在字的大小不是預設時才載入,預設畫面不受影響):
//   .pp .ppn(對話框「AI 在做什麼」那一排的角色名)行高 1.2、overflow hidden:字放大到 18 起中文下緣被切 2px(Windows 測試機實量 19/17)⇒ 行高放到 1.4
export const FIX = { chat: ['.pp .ppn:not(#r40fz){line-height:1.4}'], ez2: ['.pp .ppn:not(#r40fz){line-height:1.4}'] };
export function build(doc) {
  let o = `/* r40-size-${doc}.css:tools/r40-size.mjs 產生,不要手改。字的大小不是預設時 r40-look.js 才插進來。來源(照載入順序):${DOCS[doc].join(' ')} */\n`;
  for (const f of DOCS[doc]) { const x = emit(parse(strip(source(f).replace(/\r\n/g, '\n')))); if (x) o += `/* ${f} */\n` + x; }
  if (FIX[doc]) o += `/* 量過的補正 */\n${FIX[doc].join('\n')}\n`;
  return o;
}
if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const check = process.argv.includes('--check'), bad = [];
  for (const doc of Object.keys(DOCS)) {
    const p = path.join(R40, `r40-size-${doc}.css`), want = build(doc), have = fs.existsSync(p) ? fs.readFileSync(p, 'utf8').replace(/\r\n/g, '\n') : null;
    if (have === want) continue;
    if (check) bad.push(doc); else fs.writeFileSync(p, want);
  }
  if (bad.length) { console.error('r40-size:跟來源對不上,請重跑 node apps/web/tools/r40-size.mjs:' + bad.join(' ')); process.exit(1); }
  console.log(JSON.stringify({ ok: true, docs: Object.keys(DOCS).map((d) => [d, build(d).split('\n').length]) }));
}
