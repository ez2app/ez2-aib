// 39ac5 12-17:apps/web/tools/knife-anchors.mjs(頁面刀檔的錨點檢查)自己的測試。node apps/web/test/knife-anchors.test.cjs
const fs = require('fs');
const os = require('os');
const path = require('path');
const { pathToFileURL } = require('url');

(async () => {
  const M = await import(pathToFileURL(path.join(__dirname, '../tools/knife-anchors.mjs')).href);
  let n = 0;
  const ok = (c, why) => { if (!c) { console.error('knife-anchors: 失敗 ' + why); process.exit(1); } n++; };

  // 三種引號照 bash 展開;變數、指令替換讀不懂(算失敗,不跳過)
  const W = M.words;
  ok(JSON.stringify(W(`k a.js 'x "y"' "p \\"q\\" \\\\ r\\n"`)) === JSON.stringify(['k', 'a.js', 'x "y"', 'p "q" \\ r\\n']), 'quotes ' + JSON.stringify(W(`k a.js 'x "y"' "p \\"q\\" \\\\ r\\n"`)));
  ok(JSON.stringify(W(`w $'a\\'b\\nc' ''`)) === JSON.stringify(['w', "a'b\nc", '']), 'dollar_quote ' + JSON.stringify(W(`w $'a\\'b\\nc' ''`)));
  ok(W('k a.js "$X" y') === null && W('k a.js $(x) y') === null && W("k a.js 'open") === null && W('k a.js "a`b`" y') === null, 'refuses_vars');

  // 刀檔:函式定義決定目標檔(含 r40/ 前綴)與 OLD 是第幾個參數;續行接起來
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'knife-anchors-'));
  try {
    fs.mkdirSync(path.join(dir, 'apps/web/dist/r40'), { recursive: true });
    fs.writeFileSync(path.join(dir, 'apps/web/dist/r40/a.js'), 'const one = 1;\nconst two = 2; const two = 2;\n');
    fs.writeFileSync(path.join(dir, 'apps/web/dist/ws.js'), "const q = 'x';\n");
    const kf = path.join(dir, 'k.sh');
    fs.writeFileSync(kf, [
      'k() { python3 -I scripts/knife.py "apps/web/dist/r40/$1" "$2" "$3" \\',
      '  -- true; }',
      'w() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" -- true; }',
      '# RS1 好的',
      "k a.js 'const one = 1;' 'const one = 0;'",
      '# RS2 出現兩次',
      "k a.js 'const two = 2;' 'x'",
      '# RS3 沒有這個字',
      "k a.js 'const three' 'x'",
      '# RS4 沒有這個檔(前綴疊兩次)',
      "k r40/a.js 'const one = 1;' 'x'",
      '# RS5 ws.js,$\'…\' 裡有單引號',
      "w $'const q = \\'x\\';' 'y'",
      '# RS6 讀不懂',
      'w "$Q" y',
      '# RS7 OLD 以 - 開頭',
      "w '-x' y",
    ].join('\n') + '\n');
    const r = M.check(kf, dir);
    const by = Object.fromEntries(r.bad.map((b) => [b.knife, b.why]));
    ok(r.knives === 7, 'count ' + r.knives);
    ok(!by.RS1 && !by.RS5, 'good_ones ' + JSON.stringify(by));
    ok(/出現 2 次/.test(by.RS2 || '') && /出現 0 次/.test(by.RS3 || '') && /找不到目標檔 apps\/web\/dist\/r40\/r40\/a\.js/.test(by.RS4 || '') && /讀不懂/.test(by.RS6 || '') && /K4/.test(by.RS7 || ''), 'bad_ones ' + JSON.stringify(by));
    // 沒有函式定義的檔不能報 OK
    const empty = path.join(dir, 'e.sh'); fs.writeFileSync(empty, "k a.js 'x' 'y'\n");
    ok(M.check(empty, dir).bad.length === 1, 'no_defs');
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
  console.log(`knife-anchors: ${n} 項全部通過`);
})().catch((e) => { console.error(e); process.exit(1); });
