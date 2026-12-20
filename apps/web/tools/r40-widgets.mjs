// r40 對話框上緣小工具(9ad07 12-15 派工;SPEC-chatbar-widgets-9ad07-1215;外掛宣告照 001c4 DESIGN-resource-budget §19.6 / §20)
// 燈管時鐘、萬年行事曆的樣式與邏輯「照搬」艦長室(~/.ez2-aib/plugins/captain-room/page,只讀),不手畫:
//   - nixie.css:index.html 裡 .nixie / @keyframes nx* 的規則原樣抄出
//   - nixie-tick.js:index.html「真空管 HH:MM:SS」那一段原樣抄出,只換兩個地方:找元素改成參數、EZ2_PREF.reduce() 改成 prefers-reduced-motion
//   - calendar.js:doll/calendar.js 原樣(Apache-2.0),只把「自己塞 <style>」那一行拿掉(框的 CSP style-src 'self' 不收行內樣式);C2 / C3 天氣錯誤的中文白話(001c4 約定 none / http / key)
//   - wx.js:doll/wx.js 原樣(萬年曆天氣的地點 / 圖示)
//   - calendar.css:calendar.js 裡的 CSS 常數 + index.html 的 .caldlg 規則
// 用法(在倉根):node apps/web/tools/r40-widgets.mjs <captain-room/page 資料夾>
import fs from 'node:fs';
import path from 'node:path';
const src = process.argv[2];
if (!src || !fs.existsSync(path.join(src, 'index.html'))) { console.error('用法: node apps/web/tools/r40-widgets.mjs <captain-room/page>'); process.exit(2); }
const OUT = 'apps/web/dist/r40/widgets';
const die = (m) => { console.error('r40-widgets: ' + m); process.exit(1); };
const once = (s, a, b, why) => { const n = s.split(a).length - 1; if (n !== 1) die(`${why}:應該剛好 1 處,找到 ${n} 處`); return s.replace(a, () => b); };
const html = fs.readFileSync(path.join(src, 'index.html'), 'utf8');
const css = [...html.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)].map((m) => m[1]).join('\n');
// CSS 規則照大括號配對切開
const rules = []; for (let i = 0; i < css.length;) { const j = css.indexOf('{', i); if (j < 0) break; let d = 0, k = j; for (; k < css.length; k++) { if (css[k] === '{') d++; else if (css[k] === '}' && --d === 0) break; } rules.push(css.slice(i, k + 1).trim()); i = k + 1; }
const pick = (re) => rules.filter((r) => re.test(r.replace(/\/\*[\s\S]*?\*\//g, '')));
let nix = pick(/\.nixie|@keyframes nx/).join('\n');
nix = nix.replace(/, \.chip\.heat \.hl/g, ''); // 艦長室同一條規則順便藏熱度膠囊的字,r40 沒有那顆
if (!/\.nixie \.nt \{/.test(nix) || !/@keyframes nxDot/.test(nix)) die('nixie 規則沒抄到');
const HEAD = (from) => `/* 由 apps/web/tools/r40-widgets.mjs 從艦長室 ${from} 照搬;要改請改來源或搬法,不要手改 */\n`;
fs.mkdirSync(OUT, { recursive: true });
fs.writeFileSync(path.join(OUT, 'nixie.css'), HEAD('page/index.html') + nix + '\n');
// 燈管時鐘的那一段
const a = html.indexOf("{ const box = document.getElementById('nixieClock');"), b = html.indexOf('  // ---- 10-29 Andy:頂列二段收合', a);
if (a < 0 || b < 0) die('燈管時鐘那一段沒找到');
let tick = html.slice(a, b).trim();
tick = once(tick, "{ const box = document.getElementById('nixieClock');", "window.__nixieMount = (box) => {", 'N1');
tick = once(tick, 'still = EZ2_PREF.reduce();', "still = matchMedia('(prefers-reduced-motion: reduce)').matches;", 'N2');
tick = once(tick, "tick(); setTimeout(() => { tick(); setInterval(() => { if (!document.hidden) tick(); }, 1000); }, 1000 - Date.now() % 1000);\n    } }",
  "let iv = 0; const st = setTimeout(() => { tick(); iv = setInterval(() => { if (!document.hidden) tick(); }, 1000); }, 1000 - Date.now() % 1000); tick();\n      return () => { clearTimeout(st); clearInterval(iv); box.textContent = ''; };\n    } };", 'N3');
fs.writeFileSync(path.join(OUT, 'nixie-tick.js'), HEAD('page/index.html「真空管 HH:MM:SS」') + tick + '\n');
// 萬年行事曆
let cal = fs.readFileSync(path.join(src, 'doll/calendar.js'), 'utf8');
const ci = cal.indexOf('const CSS = `') + 'const CSS = `'.length, cj = cal.indexOf('`;', ci); if (ci < 13 || cj < 0) die('calendar CSS 沒找到');
const calCss = cal.slice(ci, cj); if (calCss.includes('${')) die('calendar CSS 有插值');
cal = once(cal, "if (!doc.getElementById('ez2cal-css')) { const st = doc.createElement('style'); st.id = 'ez2cal-css'; st.textContent = CSS; doc.head.appendChild(st); }", "/* r40:樣式在 widgets/calendar.css(框的 CSP 不收行內 <style>) */", 'C1');
// C2 / C3(001c4 經 9ad07 12-15):aibd /api/v1/wx 有這支就一律 200,錯誤只有 none / http / key 三種,頁面各寫成白話;http(氣象單位沒回應)另一句,其他(含 AI 憑證 403)= 讀不到
cal = once(cal, "    wxkey: ['天氣要{src}授權碼，尚未設定',", "    wxkey: ['天氣:授權碼要重搬',", 'C2a');
cal = once(cal, "    wxnone: ['這個地區還沒接氣象單位資料',", "    wxnone: ['天氣:地點不支援',", 'C2b');
cal = once(cal, "    wxerr: ['天氣暫時取不到',", "    wxhttp: ['天氣:氣象單位沒回應', 'Weather: the weather service did not answer', '天気:気象機関から応答がありません', '날씨: 기상청이 응답하지 않습니다'],\n    wxerr: ['天氣:讀不到',", 'C2c');
cal = once(cal, "W.err === 'none' ? U('wxnone') : U('wxerr')", "W.err === 'none' ? U('wxnone') : W.err === 'http' ? U('wxhttp') : U('wxerr')", 'C3');
// C4–C6(Andy 12-15 行事曆定稿,9ad07 轉;樣稿 cal-mock-9ad07):艦長室這支沒有「在日子上標記」「點日子多寫幾行」的口,開三個最小的口,不給就跟原本一樣
//   C4 opt.mark(y, m, d) ⇒ [{icon, title, k}]:畫在格子底下一排(🔑 帳號恢復日、Key 每月歸零),停留看全文
//   C5 opt.detail(y, m, d) ⇒ 一個節點:接在點選那天的農曆 / 節日後面(當天紀錄;沒有就「這一天沒有紀錄」)
//   C6 opt.footFold [短句, 展開鈕的字]:底部資料來源收成一行、按了才展開全文;opt.after(root):每次重畫完叫一次(右下「今天 / 本週」那一格才不會被重畫洗掉)
cal = once(cal, "        c.append(h('div', 'n', String(dd)), lab); c.onclick =", "        c.append(h('div', 'n', String(dd)), lab); if (opt.mark) { const mk = opt.mark(yy, mm, dd) || []; if (mk.length) { const ds = h('div', 'dots'); for (const m of mk) { const s = h('span', 'mk' + (m.k ? ' ' + m.k : ''), m.icon || ''); s.title = m.title || ''; ds.append(s); } c.append(ds); c.title = (c.title ? c.title + ' · ' : '') + mk.map(m => m.title).join(' · '); } } c.onclick =", 'C4');
cal = once(cal, "      if (opt.weather && WXM) { const S = WXM.SRC[region], sn", "      if (opt.detail) { const ex = opt.detail(py, pm, pd); if (ex) dt.append(ex); }\n      if (opt.weather && WXM) { const S = WXM.SRC[region], sn", 'C5');
cal = once(cal, "ft.append(' · ', cb); } root.append(dt, ft); }", "ft.append(' · ', cb); } if (opt.footFold) { const fd = h('details', 'ez2cal-fd'), sm = h('summary'); sm.append(h('span', '', opt.footFold[0]), h('span', 'more', opt.footFold[1])); fd.append(sm, ft); root.append(dt, fd); } else root.append(dt, ft); if (opt.after) opt.after(root); }", 'C6');
fs.writeFileSync(path.join(OUT, 'calendar.js'), HEAD('page/doll/calendar.js') + cal);
const dlg = pick(/\.caldlg/).join('\n');
if (!dlg) die('.caldlg 規則沒找到');
fs.writeFileSync(path.join(OUT, 'calendar.css'), HEAD('page/doll/calendar.js 的 CSS 常數 + index.html .caldlg') + calCss + '\n' + dlg + '\n');
// wx.js:doll/wx.js 原樣(Apache-2.0;萬年曆的天氣:地點清單、圖示,CALENDAR.mount 讀 window.WX)。9ad07 12-15:照搬規矩 = 天氣也要有
const wx = fs.readFileSync(path.join(src, 'doll/wx.js'), 'utf8'); if (!wx.includes('window.WX') && !wx.includes('WX =')) die('wx.js 不像艦長室那支');
fs.writeFileSync(path.join(OUT, 'wx.js'), HEAD('page/doll/wx.js') + wx);
// 9ad07 12-15(倉是公開的,開源檢查):照搬艦長室的註解 / 選擇器不能帶出遊戲化的字(Andy 還沒公開的方向)。
// 每支照搬的產出都過一次 SCRUB;換完還有 BAN 的字就停下來,在 SCRUB 加一條中性的換法(不要手改產出)
const SCRUB = [
  ['空白紙(遊戲裡用,日期由這支每格畫上去)', '空白月曆底圖(日期由這支每格畫上去)'],
  ['看島主時區', '看使用者時區'],
  [', .gamedlg', ''],
];
const BAN = /遊戲|島主|game/i;
for (const f of ['nixie.css', 'nixie-tick.js', 'calendar.js', 'calendar.css', 'wx.js']) {
  const p = path.join(OUT, f); let t = fs.readFileSync(p, 'utf8');
  for (const [x, y] of SCRUB) t = t.split(x).join(y);
  const m = t.match(BAN); if (m) die(`${f} 還有「${m[0]}」:在 SCRUB 加一條中性的換法`);
  fs.writeFileSync(p, t);
}
console.log(JSON.stringify({ out: OUT, nixie_css: nix.length, tick: tick.length, calendar: cal.length, calendar_css: calCss.length + dlg.length, wx: wx.length }));
