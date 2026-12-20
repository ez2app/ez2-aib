// 「—」遮罩對清單(aeb5c 審查 M2;b58db 12-15)
// 用法: node todocheck.mjs <shots 夾(aeb5c prelude 存的 <k>.meta.json)> <r40-data.js> <MAP-r40b-real-*.md> [--flow r40-flow-data.js] [--out 報告.md] [--cap 2]
// --flow:流程頁的鍵(flow.*)照 r40-flow-data.js 的 TODO 表收;那張表的依據是 DESIGN-r40-flowdata-aeb5c-1215(aeb5c 審查 M)
// 每一張圖：列出畫面上每一格「—」([data-todo] 的鍵)和它佔整張的 %。
// 紅:
//   - 鍵不在 R40_TODO(r40-data.js 那張表)——頁面自己畫了「—」,沒登記
//   - 鍵在 R40_TODO,但下面 KEYMAP 沒寫它對到 MAP §2 哪一列,或那一列的字對不上(MAP 改了要回來改這裡)
//   - 一格「—」大於 --cap %(預設 2%):遮罩會蓋掉真的差異
// 黃:鍵對到的 MAP 列是 ✅(有後端，只是還沒接)——R40-0 可以，R40-1 要接上
// 黃:畫面上有「—」但認不得是哪個鍵(r40-data.js markDash 標 data-dash):要補規則或登記鍵
// 另外列出 R40_TODO 裡、這次所有圖都沒出現的鍵(沒走到，不算紅)
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';

const A = process.argv.slice(2), opt = (k, d) => { const i = A.indexOf(k); return i < 0 ? d : A[i + 1]; };
const [SHOTS, DATAJS, MAP] = A;
if (!SHOTS || !DATAJS || !MAP) { console.error('用法: node todocheck.mjs <shots 夾> <r40-data.js> <MAP.md> [--out 報告.md] [--cap 2]'); process.exit(2); }
const CAP = Number(opt('--cap', 2)), OUT = opt('--out', path.join(SHOTS, '..', 'todocheck.md'));

// R40_TODO:從 r40-data.js 抽那張表出來算(不載整支)
const src = fs.readFileSync(DATAJS, 'utf8'), m = src.match(/const R40_TODO = (\{[\s\S]*?\n {2}\});/);
if (!m) { console.error('r40-data.js 找不到 const R40_TODO = {…}'); process.exit(2); }
const TODO = vm.runInNewContext('(' + m[1] + ')');
const FLOWJS = opt('--flow', ''), FTODO = {};
if (FLOWJS) { const f = fs.readFileSync(FLOWJS, 'utf8').match(/const TODO = (\{[\s\S]*?\n {2}\});/); if (!f) { console.error('r40-flow-data.js 找不到 const TODO = {…}'); process.exit(2); } Object.assign(FTODO, vm.runInNewContext('(' + f[1] + ')')); }

// 每個鍵對到 MAP 的哪一列:[行號, 那一列裡一定要有的字, 那一列的有沒有]
const KEYMAP = {
  'proj.date': [91, '日期、項數「—」', '◐'],
  'proj.count': [91, '日期、項數「—」', '◐'],
  'people.cat': [114, 'AI 分類', '✅'],
  'people.hist': [110, '做過勾選專案', '◐'],
  'brain.folder': [37, 'storage.gallery', 'K3'],
  tok: [178, 'token 曲線', '✗'],
  'flow.tree': [127, '專案分頁', '✅'],
  'flow.date': [216, '功能 → 外掛', '✅'],
  'ver.next': [123, 'logo 牌', '✅'],
};
const ML = fs.readFileSync(MAP, 'utf8').split('\n');
const keyState = {};
for (const k of Object.keys(TODO)) {
  const e = KEYMAP[k];
  if (!e) { keyState[k] = ['RED', 'R40_TODO 有、KEYMAP 沒寫它對 MAP 哪一列']; continue; }
  const [ln, must, has] = e, line = ML[ln - 1] || '';
  if (!line.includes(must)) { keyState[k] = ['RED', `MAP 第 ${ln} 行找不到「${must}」(MAP 改過?)`]; continue; }
  if (has === 'K3') keyState[k] = ['RED', `只在 MAP §1 切點 K3(第 ${ln} 行),§2 沒有這一列`];
  else if (has === '✅') keyState[k] = ['YEL', `MAP 第 ${ln} 行是 ✅(有後端、還沒接):R40-1 要接`];
  else keyState[k] = ['ok', `MAP 第 ${ln} 行 ${has}`];
}

const metas = fs.readdirSync(SHOTS).filter((f) => f.endsWith('.meta.json')).sort();
if (!metas.length) { console.error(SHOTS + ' 沒有 .meta.json(要用 aeb5c prelude 的 QA_SHOT 截)'); process.exit(2); }
const rows = [], seen = new Set();
let red = 0, yel = 0;
for (const f of metas) {
  const k = f.replace(/\.meta\.json$/, ''), mt = JSON.parse(fs.readFileSync(path.join(SHOTS, f), 'utf8')), all = mt.w * mt.h;
  const cells = (mt.box || []).filter((b) => /(^|&)todo=/.test(b.key)), dash = (mt.box || []).filter((b) => /(^|&)dash=/.test(b.key));
  if (!cells.length && !dash.length) continue;
  const why = [];
  let area = 0, worst = 'ok';
  for (const b of cells) {
    const key = /(?:^|&)todo=([^&]*)/.exec(b.key)[1], pct = (100 * b.w * b.h) / all;
    area += b.w * b.h; seen.add(key);
    const st = TODO[key] ? keyState[key] : FTODO[key] ? ['ok', '流程層 TODO 表'] : ['RED', FLOWJS ? '不在 R40_TODO 也不在流程層 TODO' : '不在 R40_TODO(流程頁要加 --flow)'];
    if (pct > CAP) { why.push(`${key} 一格 ${pct.toFixed(2)}% > ${CAP}%`); worst = 'RED'; }
    if (st[0] === 'RED') { why.push(`${key}:${st[1]}`); worst = 'RED'; } else if (st[0] === 'YEL' && worst === 'ok') worst = 'YEL';
  }
  if (dash.length) { why.push(`${dash.length} 格「—」沒有鍵(data-dash)`); if (worst === 'ok') worst = 'YEL'; }
  const keys = [...new Set(cells.map((b) => /(?:^|&)todo=([^&]*)/.exec(b.key)[1]))];
  if (worst === 'RED') red++; else if (worst === 'YEL') yel++;
  rows.push(`| ${k} | ${worst} | ${cells.length} | ${keys.join('、')} | ${((100 * area) / all).toFixed(2)} | ${[...new Set(why)].join(';')} |`);
}
const unseen = [...Object.keys(TODO), ...Object.keys(FTODO)].filter((k) => !seen.has(k));
const md = [`# 「—」遮罩對清單 · ${new Date().toISOString()}`, '', `圖:${SHOTS}(${metas.length} 張有 meta)`, `R40_TODO:${DATAJS}(${Object.keys(TODO).length} 個鍵)`, `MAP:${MAP}`, `一格上限 ${CAP}%`, '',
  '## 每個鍵對 MAP', '', '| 鍵 | 判 | 說明 |', '|---|---|---|', ...Object.keys(TODO).map((k) => `| ${k} | ${keyState[k][0]} | ${keyState[k][1]} |`), '',
  `## 每張圖(有「—」的 ${rows.length} 張;紅 ${red}、黃 ${yel})`, '', '| 圖 | 判 | 格數 | 鍵 | 「—」佔整張 % | 為什麼 |', '|---|---|---|---|---|---|', ...rows, '',
  unseen.length ? `R40_TODO 裡、這次沒出現在任何一張圖的:${unseen.join('、')}` : 'R40_TODO 每個鍵都至少出現一次'].join('\n');
fs.writeFileSync(OUT, md + '\n');
console.log(`有「—」的圖 ${rows.length} · 紅 ${red} · 黃 ${yel} · 沒出現的鍵 ${unseen.length} → ${OUT}`);
process.exit(red ? 1 : 0);
