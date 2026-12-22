#!/usr/bin/env node
// 39ac5 12-17(9ad07:錨點檢查程式放進 apps/web/tools/):頁面刀檔的每一把刀,OLD 在目標檔裡要剛好出現 1 次。
// 用法(在倉的根):node apps/web/tools/knife-anchors.mjs <刀檔> [<刀檔> …] [--root <倉根>]
// 怎麼讀刀檔:先找刀檔自己定義的小函式(例:k() { python3 -I scripts/knife.py "apps/web/dist/r40/$1" "$2" "$3" …,python3 -I 的位置寫 aib-knife 也讀),
//   從那一行讀出「目標檔怎麼組」和「OLD 是第幾個參數」;之後每一行以那個函式名開頭的就是一把刀。
//   所以 r40/ 前綴照每個刀檔自己的寫法,不會像舊的 anch.sh 那樣把 r40/ 疊兩次、報「沒有這個檔」卻看不出錨壞了。
// 刀行只認一行、三種引號:'…'、"…"(裡面沒有 $)、$'…'(只用跳脫字);讀不懂的行、找不到的檔都算失敗,不跳過。
// 只讀檔、不改檔、不跑測試;要看刀咬不咬照舊跑刀檔本身。結果:每把有問題的印一行,全部剛好 1 次印 OK,有問題 exit 1。
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

/** 把一行 shell 參數拆開(只認 '…'、"…" 不含 $、$'…' 與裸字);讀不懂回 null */
export function words(line) {
  const out = [];
  let i = 0;
  const n = line.length;
  while (i < n) {
    while (i < n && (line[i] === ' ' || line[i] === '\t')) i++;
    if (i >= n || line[i] === '#') break;
    let w = '';
    let any = false;
    while (i < n && line[i] !== ' ' && line[i] !== '\t') {
      const c = line[i];
      if (c === "'") {
        const j = line.indexOf("'", i + 1);
        if (j < 0) return null;
        w += line.slice(i + 1, j);
        i = j + 1;
      } else if (c === '$' && line[i + 1] === "'") {
        i += 2;
        let done = false;
        while (i < n) {
          const d = line[i];
          if (d === "'") { i++; done = true; break; }
          if (d !== '\\') { w += d; i++; continue; }
          const e = line[i + 1];
          const simple = { n: '\n', t: '\t', r: '\r', '\\': '\\', "'": "'", '"': '"', a: '\x07', b: '\b', e: '\x1b', f: '\f', v: '\v', '?': '?' };
          if (e in simple) { w += simple[e]; i += 2; continue; }
          let m;
          if ((m = /^x([0-9A-Fa-f]{1,2})/.exec(line.slice(i + 1)))) { w += String.fromCharCode(parseInt(m[1], 16)); i += 1 + m[0].length; continue; }
          if ((m = /^u([0-9A-Fa-f]{1,4})/.exec(line.slice(i + 1)))) { w += String.fromCharCode(parseInt(m[1], 16)); i += 1 + m[0].length; continue; }
          if ((m = /^U([0-9A-Fa-f]{1,8})/.exec(line.slice(i + 1)))) { w += String.fromCodePoint(parseInt(m[1], 16)); i += 1 + m[0].length; continue; }
          return null; // 其他跳脫(八進位等)刀檔不用,讀不懂就算失敗
        }
        if (!done) return null;
      } else if (c === '"') {
        // 雙引號照 bash:\" \\ \$ \` 是跳脫,其他反斜線照留;沒跳脫的 $、反引號不收(K2)
        i++;
        let done = false;
        while (i < n) {
          const d = line[i];
          if (d === '"') { i++; done = true; break; }
          if (d === '$' || d === '`') return null;
          if (d === '\\' && i + 1 < n && '"\\$`'.includes(line[i + 1])) { w += line[i + 1]; i += 2; continue; }
          w += d; i++;
        }
        if (!done) return null;
      } else if (/[$`\\;&|<>()]/.test(c)) {
        return null; // K3:刀行不用變數、指令替換、管線
      } else {
        w += c;
        i++;
      }
      any = true;
    }
    if (any) out.push(w);
  }
  return out;
}

/** 刀檔裡的小函式:名字 → { file: 目標檔樣板(可能含 $1), old: OLD 是第幾個參數 } */
export function knifeFns(src) {
  const fns = {};
  for (const line of src.split('\n')) {
    const m = /^([A-Za-z_][A-Za-z0-9_]*)\(\) \{\s*(?:python3 -I|aib-knife) scripts\/knife\.py (.*)$/.exec(line);
    if (!m) continue;
    const t = m[2].trim().replace(/\\$/, '').trim().split(/\s+/).map((x) => x.replace(/^"|"$/g, ''));
    const o = /^\$([1-9])$/.exec(t[1] || '');
    if (!t[0] || !o) continue;
    fns[m[1]] = { file: t[0], old: Number(o[1]) };
  }
  return fns;
}

/** 檢查一個刀檔:回 { knives, bad:[{line, knife, why}] } */
export function check(knifeFile, repoRoot) {
  const src = fs.readFileSync(knifeFile, 'utf8');
  const fns = knifeFns(src);
  const bad = [];
  let knives = 0;
  let cur = '';
  const cache = new Map();
  const read = (p) => { if (!cache.has(p)) { try { cache.set(p, fs.readFileSync(path.join(repoRoot, p), 'utf8')); } catch (e) { cache.set(p, null); } } return cache.get(p); };
  // 結尾是 \ 的續行接成一行(fr / tb 這種多行的刀),行號記第一行
  const raw = src.split('\n'), lines = [];
  for (let i = 0; i < raw.length; i++) { let l = raw[i]; const at = i; while (/\\$/.test(l) && i + 1 < raw.length) l = l.slice(0, -1) + ' ' + raw[++i]; lines.push([l, at]); }
  lines.forEach(([line, idx]) => {
    const h = /^# ([A-Z]+[0-9]+[a-z]?)\b/.exec(line);
    if (h) { cur = h[1]; return; }
    const fm = /^([A-Za-z_][A-Za-z0-9_]*) /.exec(line);
    if (!fm || !fns[fm[1]]) return;
    knives++;
    const where = { line: idx + 1, knife: cur || '?' };
    const a = words(line);
    if (!a) return bad.push({ ...where, why: '這一行的引號讀不懂(只認 \'…\'、"…" 不含 $、$\'…\')' });
    const f = fns[fm[1]];
    const args = a.slice(1);
    const target = f.file.replace(/\$([1-9])/g, (_, d) => args[Number(d) - 1] ?? '');
    const old = args[f.old - 1];
    if (typeof old !== 'string' || !old) return bad.push({ ...where, why: 'OLD 是空的' });
    if (old.startsWith('-') || (typeof args[f.old] === 'string' && args[f.old].startsWith('-'))) return bad.push({ ...where, why: 'OLD / NEW 以 - 開頭(K4)' });
    const s = read(target);
    if (s == null) return bad.push({ ...where, why: '找不到目標檔 ' + target });
    const c = s.split(old).length - 1;
    if (c !== 1) bad.push({ ...where, why: `${target} 裡出現 ${c} 次:${old.slice(0, 100).replace(/\n/g, '\\n')}` });
  });
  if (!Object.keys(fns).length) bad.push({ line: 0, knife: '-', why: '刀檔裡找不到 k() { python3 -I scripts/knife.py … 這種定義' });
  return { knives, bad };
}

const isMain = process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (isMain) {
  const argv = process.argv.slice(2);
  let root = process.cwd();
  const files = [];
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] === '--root') root = argv[++i];
    else files.push(argv[i]);
  }
  if (!files.length) {
    console.error('用法:node apps/web/tools/knife-anchors.mjs <刀檔> [<刀檔> …] [--root <倉根>]');
    process.exit(2);
  }

  let fail = 0;
  for (const f of files) {
    const r = check(f, root);
    for (const b of r.bad) console.log(`${f}:${b.line} ${b.knife} ${b.why}`);
    console.log(`${f}: ${r.knives} 把,${r.bad.length ? r.bad.length + ' 處有問題' : 'OK'}`);
    if (r.bad.length) fail = 1;
  }
  process.exit(fail);
}
