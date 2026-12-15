// 測試座:自訂格子 SVG 圖示的驗收(aeb5c 12-16,DESIGN-r40-ai-slots §9)。
// 語料 apps/web/test/fixtures/testbed/svg-icons.json:bad 30 份(script / on* / foreignObject / 外部 href / @import / url(http) /
// javascript: / 實體編碼 / SMIL 改 href / XXE / xml-stylesheet / 沒 viewBox / 超過 32 KB / 不是 SVG…)、good 4 份(SMIL、@keyframes、內部 #id)。
//
// 怎麼驗一個清洗器(18992 的 aibd 那支，或頁面那一層):讓它把每份語料清一次，結果寫成 JSON
//   {"<name>": {"ok": true, "out": "<清完的 SVG>"} | {"ok": false, "why": "<拒收原因>"}, ...}
// 每份收下的都要有兩份(9ad07 12-16 第 3 條:<img> 裡的 SVG 頁面停不了，不該動時換靜止版):
//   {"<name>": {"ok": true, "out": "<會動的那份>", "still": "<靜止版：拿掉 SMIL 與 @keyframes / animation>"} | {"ok": false, "why": "<拒收原因>"}, ...}
// 然後 node apps/web/test/testbed/svg-check.cjs <結果.json>。判法:
//   bad:拒收(ok:false 且有 why),或收下但 out 與 still 都挑不出毛病、still 不會動;語料裡每一份都要有結果，少一份算紅。
//   good:一定要收下;out 挑不出毛病、keep 列的字都還在(動畫沒被一起清掉);still 挑不出毛病而且一點動畫都沒有。
// problems() 是挑毛病的，不是清洗器:它只說「這份裡還有不准的東西」。
'use strict';
const fs = require('fs');
const path = require('path');

const MAX = 32 * 1024;
// 先把 &#106; / &#x6A; 這類數字實體解開再比，免得 &#106;avascript: 混過去
const decode = (s) => s.replace(/&#x([0-9a-f]+);?/gi, (_, h) => String.fromCodePoint(parseInt(h, 16))).replace(/&#(\d+);?/g, (_, d) => String.fromCodePoint(+d));
function problems(svg) {
  if (typeof svg !== 'string') return ['not_text'];
  // 判外連 / @import 前先拿掉 CSS 註解:清洗器若在某一份拿掉註解,ur/**/l( 就變成 url((18992 9b0b9cf444 靜止版)
  const p = [], s = decode(svg), low = s.toLowerCase().replace(/\/\*[\s\S]*?\*\//g, '');
  if (Buffer.byteLength(svg, 'utf8') > MAX) p.push('too_big');
  if (!/^\s*(<\?xml[^>]*\?>\s*)?<svg[\s>]/i.test(s)) p.push('not_svg_root');
  if (!/<svg\b[^>]*\bviewbox\s*=/i.test(s)) p.push('no_viewbox');
  if (/<\s*([a-z]+:)?script\b/i.test(s)) p.push('script');
  if (/<[^>]*\s(on[a-z]+)\s*=/i.test(s)) p.push('on_attr');
  if (/<\s*([a-z]+:)?(foreignobject|iframe|object|embed)\b/i.test(s)) p.push('foreign_element');
  if (/javascript\s*:/i.test(s)) p.push('javascript_url');
  if (/@import/.test(low)) p.push('css_import');
  for (const m of low.matchAll(/url\(\s*['"]?([^'")\s]*)/g)) if (!m[1].startsWith('#')) { p.push('external_url'); break; }
  for (const m of s.matchAll(/\s(?:xlink:)?href\s*=\s*(['"])(.*?)\1/gi)) if (!m[2].trim().startsWith('#')) { p.push('external_href'); break; }
  if (/<\s*(set|animate)\b[^>]*attributename\s*=\s*['"](xlink:)?href['"]/i.test(s)) p.push('smil_sets_href');
  if (/<!doctype|<!entity/i.test(s)) p.push('doctype');
  if (/<\?xml-stylesheet/i.test(s)) p.push('xml_stylesheet');
  return p;
}

// 還會動嗎:SMIL 元素、CSS @keyframes / animation(靜止版一條都不准留)
function animated(svg) {
  const s = decode(String(svg)).replace(/\/\*[\s\S]*?\*\//g, '');   // CSS 註解可以夾在 animation 與冒號中間
  const p = [];
  if (/<\s*([a-z]+:)?(animate|animatetransform|animatemotion|animatecolor|set)\b/i.test(s)) p.push('smil');
  if (/@(-webkit-)?keyframes/i.test(s)) p.push('keyframes');
  if (/(^|[;{\s"'])animation(-name)?\s*:/i.test(s)) p.push('css_animation');
  return p;
}
const both = (r) => { const p = problems(r.out).map((x) => 'out ' + x); if (typeof r.still !== 'string') p.push('no still copy'); else { p.push(...problems(r.still).map((x) => 'still ' + x)); p.push(...animated(r.still).map((x) => 'still moves: ' + x)); } return p; };

function corpus() { return JSON.parse(fs.readFileSync(path.join(__dirname, '../fixtures/testbed/svg-icons.json'), 'utf8')); }

// 判一份清洗結果;回每一份的 [name, ok, why]
function judge(results) {
  const c = corpus(), out = [];
  for (const b of c.bad) {
    const r = results[b.name];
    if (!r) { out.push([b.name, false, 'no result']); continue; }
    if (r.ok === false) { out.push([b.name, !!r.why, r.why ? 'refused: ' + r.why : 'refused without a reason']); continue; }
    const p = both(r);
    out.push([b.name, !p.length, p.length ? 'kept: ' + p.join(', ') : 'cleaned']);
  }
  for (const g of c.good) {
    const r = results[g.name];
    if (!r || r.ok !== true) { out.push([g.name, false, r ? 'refused a good icon: ' + r.why : 'no result']); continue; }
    const p = both(r), lost = g.keep.filter((k) => !String(r.out).includes(k));
    out.push([g.name, !p.length && !lost.length, p.length ? 'problems: ' + p.join(', ') : lost.length ? 'animation lost: ' + lost.join(', ') : 'kept']);
  }
  return out;
}
module.exports = { MAX, problems, animated, corpus, judge };
if (require.main === module) {
  const f = process.argv[2];
  if (!f) { console.error('usage: svg-check.cjs <results.json>'); process.exit(2); }
  const rs = judge(JSON.parse(fs.readFileSync(f, 'utf8')));
  let bad = 0;
  for (const [n, ok, why] of rs) { console.log('test svg::' + n + ' ... ' + (ok ? 'ok' : 'FAILED') + '  ' + why); if (!ok) bad++; }
  console.log(bad ? 'svg: ' + bad + ' FAILED' : 'svg: all ok (' + rs.length + ')');
  process.exit(bad ? 1 : 0);
}
