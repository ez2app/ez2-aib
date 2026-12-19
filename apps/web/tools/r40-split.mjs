// r40b → 產品外框(39ac5 12-15,DESIGN-r40b-port-39ac5-1215 r0 §5;9ad07「可以動」:外框那一層 + r40-data.js + R40_TODO 骨架)
// 用法(倉根):node apps/web/tools/r40-split.mjs <index-r40b.html> [輸出資料夾,預設 apps/web/dist/r40]
// 只拆外框(A 層)。r40b 的程式一字不動，只換下面列出的點，每一點都要剛好找到一次，找不到或找到兩次就停:
//   S1 行內 <style>            → shell.css
//   S2 行內 <script>           → shell.js(由 r40-data.js 拿到真資料後才載入)
//   S3 const D=…,CHAT="…"      → const D=r40data.D,CHAT=''(假資料拿掉;對話層另一片做)
//   S4 const TK=…              → const TK=r40data.TK(每席 token 歷史:後端還沒有)
//   S5 AF 的 kids 示範樹       → r40data.flowTree()
//   S6 品牌圖用 JS 塞 <style>  → brands.css(CSP 不准頁面自己塞 <style>)
//   S7 style="…"              → data-st="…"(CSP 不准行內 style;r40-data.js 用 CSSOM 套上)
//   S8 iframe srcdoc=CHAT      → src="chat.html"(對話層那一片接)
//   S9 預覽工具列 .bar         → 留著給程式讀值，加 hidden(K12)
//   S10 localStorage 的 'aib.X' → 'aib.r40.X'(C8,不跟產品其他頁撞)
//   S11 開發流程外掛那一列寫死的日期、項數 → r40data.todo 的「—」
//   S12 左上字牌寫死的版本(VN)        → r40data.VN(GET /api/v1/version)
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { pmLock } from './r40-pm.mjs';

const [src, outArg] = process.argv.slice(2);
if (!src) { console.error('用法:node apps/web/tools/r40-split.mjs <index-r40b.html> [輸出資料夾]'); process.exit(2); }
const out = outArg || 'apps/web/dist/r40';
const html = fs.readFileSync(src, 'utf8');
const once = (s, a, b, why) => {
  const n = s.split(a).length - 1;
  if (n !== 1) { console.error(`${why}:應該剛好 1 處，找到 ${n} 處`); process.exit(1); }
  return s.replace(a, () => b);
};
const between = (s, a, b, from = 0) => { const i = s.indexOf(a, from); const j = s.indexOf(b, i + a.length); if (i < 0 || j < 0) throw new Error('找不到 ' + a); return [i, j]; };

// S1:外層只有一個 <style>、一個 <script>(CHAT 字串裡的 < 都是 \u003c,不會被當成標籤)
const [st0, st1] = between(html, '<style>', '</style>');
let css = html.slice(st0 + 7, st1);
const [b0] = between(html, '<body>', '<script>');
const [sc0, sc1] = between(html, '<script>', '</script>', b0);
let body = html.slice(b0 + 6, sc0).trim();
let js = html.slice(sc0 + 8, sc1);
const head = html.slice(0, st0).replace(/<title>[^<]*<\/title>/, '<title>AIB</title>');
if ((html.match(/<script\b/g) || []).length !== 1 || (html.match(/<style\b/g) || []).length !== 1) { console.error('外層的 <script> / <style> 不是各一個'); process.exit(1); }

const L = js.split('\n');
const lineOf = (re, why) => { const i = L.findIndex((l) => re.test(l)); if (i < 0 || L.findIndex((l, k) => k > i && re.test(l)) >= 0) { console.error(why + ':行數不是剛好 1'); process.exit(1); } return i; };
// S3
const iD = lineOf(/^const D=\{"asof"/, 'S3');
const iC = L[iD].indexOf(',CHAT="');
if (iC < 0 || !L[iD].endsWith('";')) { console.error('S3:CHAT 不在 D 那一行的尾巴'); process.exit(1); }
const chat = L[iD].slice(iC + 6, -1);
L[iD] = "const D=r40data.D,CHAT='';";
// S4
const iT = lineOf(/^const TK=\{/, 'S4');
L[iT] = 'const TK=r40data.TK;';
// S5
const iA = lineOf(/^const AF=\{id:'aiflow',t:'AI 開發流程外掛',kids:\[/, 'S5');
{
  const a = L[iA].indexOf('kids:') + 5;
  let d = 0, k = a;
  for (; k < L[iA].length; k++) { const c = L[iA][k]; if (c === '[') d++; else if (c === ']' && --d === 0) break; else if (c === '"') { k++; while (L[iA][k] !== '"') { if (L[iA][k] === '\\') k++; k++; } } }
  L[iA] = L[iA].slice(0, a) + 'r40data.flowTree()' + L[iA].slice(k + 1);
}
// S6
const iB = lineOf(/^\{const z=document\.createElement\('style'\);z\.textContent=Object\.entries\(/, 'S6');
let brands = '';
vm.runInNewContext(L[iB], { document: { createElement: () => ({}), head: { append: (z) => { brands = z.textContent; } } }, Object });
if (!brands.includes('.sbm.k-claude')) { console.error('S6:沒算出品牌 css'); process.exit(1); }
L[iB] = '/* r40-split S6:品牌圖移到 brands.css */';
js = L.join('\n');
// S8
{
  // 原本把 __OS / __RESMODE / __ACTMODE / __GROUPDEMO / __SEATS / 佈景寫進 srcdoc;改成寫進 sessionStorage,chat-boot.js 讀回來
  const a = "f.srcdoc=CHAT.replace('/*SEATS*/',", i = js.indexOf(a), e = js.indexOf(';h.append(f)}', i);
  if (i < 0 || e < 0 || js.indexOf(a, i + 1) >= 0) { console.error('S8:對不到 srcdoc 那一句'); process.exit(1); }
  js = js.slice(0, i) + "try{sessionStorage.setItem('aib.r40.chat',JSON.stringify({os:$('#os').value,seats:ok.map(chatSeat),theme:document.documentElement.dataset.theme||'classic'}))}catch(e){}f.src='chat.html'" + js.slice(e);
}
// S7:模板裡的 style=" 與 css 選擇器裡的 [style="
const keys = new Set();
const nSt = (js.match(/style="/g) || []).length + (js.match(/style=\\"/g) || []).length;
js = js.replace(/(\s)style=(\\?)"/g, '$1data-st=$2"').replace(/'style="border:0"'/g, '\'data-st="border:0"\'');
css = css.replace(/\[style="/g, '[data-st="');
if (/\sstyle=\\?"/.test(js) || /\[style=/.test(css)) { console.error('S7:還有 style= 沒換到'); process.exit(1); }
// S11、S12
let nVN = 0;
js = once(js, "{id:'aiflow',t:AF.t,d:'2026-12-14',k:3}", "{id:'aiflow',t:AF.t,d:'—',k:'—'}", 'S11');
js = js.replace(/const VN=\{cur:'[^']*',at:'[^']*',next:'[^']*'\}/, () => { nVN++; return 'const VN=r40data.VN'; });
if (nVN !== 1) { console.error('S12:VN 不是剛好 1 處'); process.exit(1); }
// S14(Andy 12:4x「—」按下去跳「這個功能還沒接上」、統一標):專案卡的日期與幾位 AI 是「—」時用 r40data.todo() 畫(帶 data-todo)
js = once(js, "${p.d?'最近 '+p.d.slice(0,16):", "${p.d?'最近 '+(p.d==='—'?r40data.todo(p.id==='aiflow'?'flow.date':'proj.date'):p.d.slice(0,16)):", 'S14a');
js = once(js, "${p.k?` · ${p.k} 位 AI 做過`:''}", "${p.k?` · ${p.k==='—'?r40data.todo(p.id==='aiflow'?'flow.date':'proj.count'):p.k} 位 AI 做過`:''}", 'S14b');
// S15:人的角色、這一版的安裝時間後端沒有 ⇒ r40data.todo()(不寫「還沒設」「安裝於 」空白充數)
js = once(js, "<dd>${a.role?ROLES[a.role]:'還沒設'}</dd>", "<dd>${a.role?ROLES[a.role]:r40data.todo('people.role')}</dd>", 'S15a');
js = once(js, "安裝於 ${VN.at}", "安裝於 ${VN.at||r40data.todo('ver.at')}", 'S15b');
js = once(js, "'安裝於 '+VN.at", "'安裝於 '+(VN.at||r40data.todo('ver.at'))", 'S15c');
// S16(9ad07 12-15 急件:全新用戶開席卡「開啟中…」):
//  a 全新用戶不用 r40b 的假人格 aib000/001/002(aibd 沒有 001、002;有卡片檔時連 000 都不收),用 aibd /personas 真的那幾位;一位都沒有才退回內建 aib000
//  b 開席失敗(st='bad')要說沒開成、可以按一下重試,不能永遠「開啟中…」
js = once(js, "A:(real?D.people:NEWP).map(", "A:(D.people.length?D.people:NEWP.filter(a=>a.u==='aib000')).map(", 'S16a');
js = once(js, "sst=o=>{if(o.st!=='ok')return['load','開啟中…'];", "sst=o=>{if(o.st==='bad')return['bad','沒開成 · 按一下重試'];if(o.st!=='ok')return['load','開啟中…'];", 'S16b');
// S16n(aeb5c N4,9ad07 12-17:新停一席左欄 18 秒沒變、要重整才看到):r40-seat.js 按了「關閉」就把那一位寫 o.stop='ing',
//  左欄馬上寫「停止中…」;AIB 回來那一段結束了(ended_at)寫 'ed' =「已停止」;再啟動 / 又在跑了就拿掉(r40-data.js R40_STOP / R40_SESS / R40_LIVE)
js = once(js, "if(o.st!=='ok')return['load','開啟中…'];", "if(o.st!=='ok')return['load','開啟中…'];if(o.stop==='ing')return['load','停止中…'];if(o.stop==='ed')return['idle','已停止'];if(o.stop==='dirty')return['warn','還沒停乾淨'];", 'S16n');
// S16n2(9ad07 12-17:結束了但 holds_slot 還佔著 = 還沒停乾淨;滑過說怎麼辦):左欄那顆點 / 那行字掛 title(r40-i18n 會翻 title;記在 __ti,字一樣不重寫)
js = once(js, "if(e.tagName==='SMALL'&&e.textContent!==t)e.textContent=t;", "if(e.tagName==='SMALL'&&e.textContent!==t)e.textContent=t;const ti=o.stop==='dirty'?'有程序還在跑,可以到它的設定窗按「再停一次」':'';if(e.__ti!==ti){e.__ti=ti;if(ti)e.title=ti;else e.removeAttribute('title')}", 'S16n2');
// S17(9ad07 12-15):真資料下不放假字、不放假指紋
//  a 對話框的開場白是 r40b 假對話用的(「…(預覽的假回覆)」),產品沒有人讀它 ⇒ 整段拿掉
//  b 權限切換的「按指紋(模擬)」會假裝改了權限 ⇒ 換成「還沒接上」(perm.switch),不接 data-pmok
js = once(js, ",hi:(o.pj?`我是${o.n},已經接上「${T(o.pj)}」。要從哪裡開始?`:`我是${o.n}。想聊什麼?`)+'(預覽的假回覆)'}", '}', 'S17a');
js = once(js, '<button class="s g" data-pmok>按指紋(模擬)</button>', '<button class="s g" data-todo="perm.switch">按指紋</button>', 'S17b');
// S18(9ad07 12-15):右下通知卡可以標「失敗」(紅點);ok 的照舊綠點
js = once(js, "const notify=(t,x,k)=>{NT=NT.filter(n=>n.k!==k);NT.push({id:++ntSeq,t,x,k,", "const notify=(t,x,k,bad)=>{NT=NT.filter(n=>n.k!==k);NT.push({id:++ntSeq,t,x,k,bad:!!bad,", 'S18a');
js = once(js, "e.className='nt';e.dataset.nt=n.id;", "e.className='nt'+(n.bad?' bad':'');e.dataset.nt=n.id;", 'S18b');
// S19(aeb5c REVIEW-r40newuser L):外框不留「(模擬)」
//  a 閒置鎖只是畫面上的鎖(前端),r40b 用假的 Touch ID 窗 + 假短碼解開 ⇒ 按「確認是我,解鎖」直接解開,不出假驗證窗
//  b 升級要接真的換版流程(ver.next 還沒接上)⇒ 按鈕改 todo,完成字樣拿掉「(模擬)」
//  c 第一次打開 AIB 的「我打開了(預覽:模擬)」拿掉括號
js = once(js, "function sys(kind){const w=", "function sys(kind){if(kind==='unlock'){unlock();return}const w=", 'S19a');
js = once(js, '<button class="s g" data-upd="go">按指紋升級(模擬)</button>', '<button class="s g" data-todo="ver.next">按指紋升級</button>', 'S19b1');
js = once(js, "升級完成(模擬)", "升級完成", 'S19b2');
js = once(js, "'剛剛升級(模擬)'", "'剛剛升級'", 'S19b3');
js = once(js, "我打開了(預覽:模擬)", "我打開了", 'S19c');
//  d 登入用的驗證窗只在沒配對時出現,r40-data 沒配對會先送去配對頁,走不到;字樣也不留「模擬」
js = once(js, '<small>模擬的系統驗證窗</small>', '', 'S19d1');
js = once(js, "按指紋'}(模擬)</button>", "按指紋'}</button>", 'S19d2');
// S20(Andy 12:4x 不放假資料):左下「主機 / AI 登入 / SKILL / GitHub」面板裡是 r40b 的示範資料(假帳號、假倉庫、假用量)
//  ⇒ 面板照放,內容換成一行「還沒接上」(r40data.todo),新增鈕也標還沒接上;外掛、佈景照舊(佈景是真的)
const LBX = { host: ['lb.host', '主機清單與每台狀態', '+ 新增一台主機'], ai: ['lb.ai', '各家 AI 帳號、順序與剩多少', '+ 登入另一個帳號'], skill: ['lb.skill', '技能清單與開關', '+ 新增技能'], gh: ['lb.gh', '這台 gh 登入的帳號與倉庫', '+ 連一個倉庫'] };
for (const [k, [key, what, add]] of Object.entries(LBX)) {
  const head = new RegExp(`\\n ${k}:\\{t:'[^']*',(full:1,)?body:\\(\\)=>\``), m = js.match(head);
  if (!m || js.split(m[0]).length !== 2) { console.error('S20 ' + k + ':面板開頭不是剛好一處'); process.exit(1); }
  const i = js.indexOf(m[0]) + m[0].length, end = js.indexOf('`}', i);
  if (end < 0) { console.error('S20 ' + k + ':找不到面板收尾'); process.exit(1); }
  js = js.slice(0, i) + `<p class="demo">\${r40data.todo('${key}')} ${what}:這個功能還沒接上</p><button type="button" class="add" data-todo="${key}">${add}</button>` + js.slice(end);
}
{ const m = js.match(/const LBH=\[\[.*?\]\]\];/); if (!m || js.split(m[0]).length !== 2) { console.error('S20d:LBH 不是剛好一處'); process.exit(1); } js = js.replace(m[0], () => 'const LBH=[]; /* S20d:r40b 的示範主機(含「linmini 連不上」那個驚嘆號)不放 */'); }
js = once(js, '面板內容全部是示範資料;正式版:', '面板內容(r40b 是示範資料)產品先標還沒接上(S20);正式版:', 'S20c');
if (/示範資料:|demo">示範/.test(js)) { console.error('S20:還有「示範資料」'); process.exit(1); }
// S22(9ad07 12-15 分類夾讀寫同批):夾、放置不再存在瀏覽器(DESIGN 分類夾正式版 r2 §4),AIB 是唯一的一份;每次存 SD 就叫 r40fold 對一次
js = once(js, "pin:[...SD.pin],cat:SD.cat,in:SD.in,tb:SD.tb,at:SD.at}))}catch(e){}};", "pin:[...SD.pin],cat:[],in:{},tb:SD.tb,at:SD.at}))}catch(e){}window.r40fold&&window.r40fold.kick()};", 'S22');
// S23(39ac5 R40-1 自查 12-15):那一家查不到模型清單時(models() 給 [['','—']]),預設模型和新席是空的;r40b 的「沒有版號紀錄」是講舊席沒記版號,這裡照 R40 規矩寫「—」
js = once(js, "const modelName=(b,m)=>!m?'沒有版號紀錄':", "const modelName=(b,m)=>!m?(MODELS[b]&&MODELS[b].length===1&&MODELS[b][0][0]===''?MODELS[b][0][1]:'沒有版號紀錄'):", 'S23');
// S21(9ad07 G4/G10 外框去假):排程清單、上方外掛頁、外掛清單、佈景、新增語系裡 r40b 的示範內容 → 還沒接上
{ const m = js.match(/const JOBS=\[\{.*?\}\];/); if (!m || js.split(m[0]).length !== 2) { console.error('S21a:JOBS 不是剛好一處'); process.exit(1); } js = js.replace(m[0], () => 'const JOBS=[]; /* S21a:r40b 的示範排程不放;正式版接排程外掛 */'); }
js = once(js, "a==='sched'?'示範內容:AI 排程外掛還沒做好,先看位子和樣子':`示範內容:以後的外掛會把「${ti().n}」放在這裡`", "a==='sched'?`${r40data.todo('sched')} 排程外掛還在開發中`:`${r40data.todo('plug.page')} 「${esc(ti().n)}」:這個功能還沒接上`", 'S21b');
js = once(js, '<p class="dim">示範內容:以後的外掛會把「${esc(t)}」放在這裡。</p>', '<p class="dim">${r40data.todo(\'plug.page\')} 「${esc(t)}」:這個功能還沒接上</p>', 'S21c');
js = once(js, '/* 排程分頁:AI 排程還沒寫,內容是示範 */', '/* 排程分頁:AI 排程還沒寫,產品先標還沒接上(S21) */', 'S21g');
js = once(js, '預覽不會真的翻:譯文是示範。正式版', '產品先標還沒接上(S21f)。正式版', 'S21h');
js = once(js, 'aria-label="${esc(n)}" data-lbtg></button>`', 'aria-label="${esc(n)}" data-lbtg data-todo="plug.list"></button>`', 'S21i1');
js = once(js, 'const lbAdd=t=>`<button type="button" class="add">${esc(t)}</button>`', 'const lbAdd=t=>`<button type="button" class="add" data-todo="plug.list">${esc(t)}</button>`', 'S21i2');
js = once(js, "const DEMO={site:['門市官網','活動報名頁','舊版備份站'],file:['報價單範本','商品照片','合約草稿'],bak:['網站每日備份','資料庫每週備份'],use:['Claude','Codex','Grok']};", "const DEMO={site:[],file:[],bak:[],use:[]}; /* S21j:r40b 的示範網站、檔案、備份、用量不放;頁上標還沒接上 */", 'S21j');
js = once(js, "'帶來:上方「網站」(示範)'", "'帶來:上方「網站」'", 'S21d1');
js = once(js, "'帶來:上方「備份」(示範)'", "'帶來:上方「備份」'", 'S21d2');
js = once(js, '<button type="button" class="on" aria-pressed="true">金(預設)</button><button type="button" aria-pressed="false">藍</button><button type="button" aria-pressed="false">綠</button></div><p class="demo">重點色、字的大小是示範,還不會換。</p><h4>字的大小</h4><div class="seg"><button type="button" aria-pressed="false">小</button><button type="button" class="on" aria-pressed="true">中</button><button type="button" aria-pressed="false">大</button>',
  '<button type="button" class="on" aria-pressed="true" data-todo="theme.more">金(預設)</button><button type="button" aria-pressed="false" data-todo="theme.more">藍</button><button type="button" aria-pressed="false" data-todo="theme.more">綠</button></div><p class="demo">${r40data.todo(\'theme.more\')} 重點色、字的大小:這個功能還沒接上</p><h4>字的大小</h4><div class="seg"><button type="button" aria-pressed="false" data-todo="theme.more">小</button><button type="button" class="on" aria-pressed="true" data-todo="theme.more">中</button><button type="button" aria-pressed="false" data-todo="theme.more">大</button>', 'S21e');
js = once(js, '<p class="hint">這是預覽:不會真的翻,看到的譯文是示範。</p><div class="tiles">${L.map(x=>`<button class="tile" data-lgadd="${x[1]}">', '<p class="hint">${r40data.todo(\'lang.add\')} 用 AI 翻新語系:這個功能還沒接上</p><div class="tiles">${L.map(x=>`<button class="tile" data-todo="lang.add" data-lgadd="${x[1]}">', 'S21f1');
js = once(js, '<button class="s g">新增</button></form>', '<button class="s g" data-todo="lang.add">新增</button></form>', 'S21f2');
js = once(js, '示範估計用每週額度 1% 以下。這是預覽:不會真的翻。', '會用多少額度:翻之前會先估給你看。', 'S21f3');
js = once(js, "'<span class=\"dim\">(示範沒有這個語系的譯文)</span>'", "'<span class=\"dim\">—</span>'", 'S21f4');
js = once(js, '<p class="hint">這是預覽:譯文是示範,只列幾句;正式版每一句都列出來,可以自己改。</p>', '<p class="hint">每一句都列出來,可以自己改。</p>', 'S21f5');
{ const q = js.match(/.{0,60}(示範內容|\(示範\)|字的大小是示範|譯文是示範|這是預覽:不會真的翻|示範估計).{0,30}/); if (q) { console.error('S21:外框還有示範字樣', q[0]); process.exit(1); } }
// S24(b58db 轉 9ad07 12-15):左上更新燈照 VN.kind(r40-upd.js 填):green = 正式版(綠、✓「正式版」、有新版本),其他 = 預覽版(黃);r40b 寫死黃
js = once(js, "function brandt(){", "/* 39ac5 12-15(b58db 轉 9ad07):燈色照 VN.kind(r40-upd.js 從 update_check 填):green = 新的正式版、其他 = 預覽版(黃);沒有新版(none)不進這一支 */\nfunction brandt(){", 'S24a');
js = once(js, '<div class="brandt big hasnew upd-yellow ${VN.seen?', "<div class=\"brandt big hasnew${VN.kind==='green'?'':' upd-yellow'} ${VN.seen?", 'S24b');
js = once(js, 'aria-label="AIB · 目前版本 ${cur} · 有預覽版 ${VN.next}"', "aria-label=\"AIB · 目前版本 ${cur} · ${VN.kind==='green'?'有新版本':'有預覽版'} ${VN.next}\"", 'S24c');
js = once(js, '<div class="ulist"><div class="ul upd-yellow"><i aria-hidden="true">預覽</i>預覽版 <b>${VN.next}</b></div></div>', "<div class=\"ulist\">${VN.kind==='green'?`<div class=\"ul upd-green\"><i aria-hidden=\"true\">✓</i>正式版 <b>${VN.next}</b></div>`:`<div class=\"ul upd-yellow\"><i aria-hidden=\"true\">預覽</i>預覽版 <b>${VN.next}</b></div>`}</div>", 'S24d');
// S25(9ad07 12-15,R40_TODO flow.tree / flow.date):左欄「AI 開發流程外掛」的樹 = 每個專案一組 → 大項 → 小項(r40-data.js K16)。
//   層的名字讀 n.lv、站讀 n.co(那個專案的真規章，不寫死十站;沒有就照 r40b 的 CO)、幾站過了 / 百分比照 n.s 的長度;
//   那一列 = r40data.flowRow()(最新的最後一步 + 全部任務數);按樹裡別的專案帶 pj(r40data.flowPj),流程頁換成那個專案
js = once(js, "{id:'aiflow',t:AF.t,d:'—',k:'—'}", "{id:'aiflow',t:AF.t,...r40data.flowRow()}", "S25a");
js = once(js, "${p.k?` · ${p.k==='—'?r40data.todo(p.id==='aiflow'?'flow.date':'proj.count'):p.k} 位 AI 做過`:''}", "${p.k?` · ${p.id==='aiflow'?(p.k==='—'?r40data.todo('flow.date'):'共 '+p.k+' 個任務'):(p.k==='—'?r40data.todo('proj.count'):p.k)+' 位 AI 做過'}`:''}", "S25b");
js = once(js, "pc=L=>L.length?Math.round(L.reduce((a,x)=>a+dn(x),0)/L.length*10):0", "pc=L=>L.length?Math.round(L.reduce((a,x)=>a+(x.s.length?dn(x)/x.s.length:0),0)/L.length*100):0", "S25c");
js = once(js, "dn(n)===10?'ok'", "n.s.length&&dn(n)===n.s.length?'ok'", "S25d");
js = once(js, "['','大項','小項','任務'][d]", "(n.lv||['','大項','小項','任務'][d])", "S25e");
js = once(js, "${dn(n)} / 10", "${dn(n)} / ${n.s.length}", "S25f");
js = once(js, "${CO.map((c,i)=>`<li class=\"s${n.s[i]}", "${(n.co||CO).map((c,i)=>`<li class=\"s${n.s[i]}", "S25g");
js = once(js, "if(id.startsWith('aiflow/'))return{op:'node',no:id.split('/').pop()};", "if(id.startsWith('aiflow/')){const g=id.split('/'),pj=r40data.flowPj?.(g[1]);return pj?{op:'node',no:g.length>2?g.pop():'',pj}:{op:'node',no:g.pop()}}", "S25h");
// S26(9ad07 12-15,Andy):排程是還沒開發的另一個外掛「AIB 排程」:上方「排程」頁寫「排程外掛還在開發中」(R40_TODO sched not_built),不用「還沒接上」那一頁
js = once(js, "page:()=>pgDemo('排程',", "page:()=>pgSched(", "S26a");
js = once(js, "const pgDemo=(t,body)=>`<div class=\"page pgp\"><h2>${esc(t)}</h2><p class=\"dim\">${r40data.todo('plug.page')} 「${esc(t)}」:這個功能還沒接上</p>${body||''}</div>`", "const pgDemo=(t,body)=>`<div class=\"page pgp\"><h2>${esc(t)}</h2><p class=\"dim\">${r40data.todo('plug.page')} 「${esc(t)}」:這個功能還沒接上</p>${body||''}</div>`,pgSched=body=>`<div class=\"page pgp\"><h2>排程</h2><p class=\"dim\">${r40data.todo('sched')} 排程外掛還在開發中</p>${body||''}</div>`", "S26b");
// S13(afb95 M1 / M2):postMessage 送收都只認同源;流程樹任務編號 d.n 進 HTML 前 esc
js = once(js, '<span>${d.n}.${i+1} ${esc(x)}</span>', '<span>${esc(d.n)}.${i+1} ${esc(x)}</span>', 'S13a');
js = pmLock(js, 'shell.js', (m) => { console.error('S13 ' + m); process.exit(1); }).s;
// S9
body = once(body, '<div class="bar">', '<div class="bar" hidden>', 'S9');
if (/\sstyle=/.test(body)) { console.error('body 有行內 style'); process.exit(1); }
// S10
js = js.replace(/localStorage\.(getItem|setItem|removeItem)\('aib\.([a-z.]+)'/g, (m, f, k) => { keys.add(k); return `localStorage.${f}('aib.r40.${k}'`; });

// S27 / S28(39ac5 12-15,9ad07:手改收回產生器，重跑要跟 dist 逐位元相同):9ad07 12-15 在 dist 直接改的兩件，照原字補回
//   S27 shell.js:開著的席沒帶 model 不寫「沒有版號紀錄」(liveModel;Andy 截圖左欄每位都寫「閒置中・沒有版號紀錄」)
js = once(js, "const modelOpts=a=>{const L=MODELS[a.brand]||[];return opts([...(a.model?[]:[['','沿用原本的(沒有版號紀錄)']]),...L,...(a.model&&!L.some(x=>x[0]===a.model)?[[a.model,a.model]]:[])],a.model)};\n", "const modelOpts=a=>{const L=MODELS[a.brand]||[];return opts([...(a.model?[]:[['','沿用原本的(沒有版號紀錄)']]),...L,...(a.model&&!L.some(x=>x[0]===a.model)?[[a.model,a.model]]:[])],a.model)};\n/* 9ad07 12-15(Andy 截圖:左欄每位都寫「閒置中・沒有版號紀錄」):r40b 那句只給沒記版號的舊席。開著的席沒帶 model = 用那一家的預設,查不到名字就不寫(r40b 的列一律是模型名,沒有這句) */\nconst liveModel=(b,m)=>m||(MODELS[b]&&MODELS[b].length===1&&MODELS[b][0][0]==='')?modelName(b,m):'';\n", 'S27a');
js = once(js, "ata-r=\"${r}\">${esc(t)}</small><small> · ${esc(o.pj?T(o.pj):(o.model||'').replace(/^Claude /,''))}</small></span><co", "ata-r=\"${r}\">${esc(t)}</small>${(o.pj||o.model)?`<small> · ${esc(o.pj?T(o.pj):(o.model||'').replace(/^Claude /,''))}</small>`:''}</span><co", 'S27b');
//   S28 shell.css:面板開著時「功能」那一排疊到面板上面;頂列比左欄高一層(左上 AIB 的版本提示不被左欄蓋住)
css = once(css, "#lbp{position:fixed;z-index:30;display:flex;flex-direction:column;background:var(--panel);border-right:1px solid var(--line);color:var(--text);transform:translateY(100%);opacity:0;transition:transform .8s cubic-bezier(.4,0,.2,1),opacity .4s;pointer-events:none;overflow:hidden;font-size:14px;line-height:20px}\n", "#lbp{position:fixed;z-index:30;display:flex;flex-direction:column;background:var(--panel);border-right:1px solid var(--line);color:var(--text);transform:translateY(100%);opacity:0;transition:transform .8s cubic-bezier(.4,0,.2,1),opacity .4s;pointer-events:none;overflow:hidden;font-size:14px;line-height:20px}\n/* 9ad07 12-15(Andy:點了主機 / AI 登入 / 任一功能項之後,「功能」滑上去沒反應):打開的面板(#lbp,z-index 30)底部蓋住「功能」往上浮出的四顆(.lbst 在 .lbb 的層裡,.lbb 只有 3)。面板開著時底部這一排疊到面板上面 */\nbody:has(#lbp.up) .who .lbb{z-index:31}\n", 'S28a');
css = once(css, ".head.head{height:62px;box-sizing:border-box;padding:0 18px 0 20px;gap:18px;background:linear-gradient(#1c1e24,#121317);border-bottom:2px solid #c9982f;box-shadow:0 2px 0 #000,0 6px 18px rgba(0,0,0,.35);position:relative;z-index:6}\n", ".head.head{height:62px;box-sizing:border-box;padding:0 18px 0 20px;gap:18px;background:linear-gradient(#1c1e24,#121317);border-bottom:2px solid #c9982f;box-shadow:0 2px 0 #000,0 6px 18px rgba(0,0,0,.35);position:relative;z-index:6}\n/* 9ad07 12-15(Andy:「左方 logo hover 不正確」):滑到左上 AIB 時版本提示(.tip)浮在品牌字下面,但左欄頂上那一排(.tree .ph,sticky、z-index 6,排在頂列後面)蓋住它,只露出一條邊。r40b 開場頁沒有左欄看得到整張;頂列比左欄高一層,提示才完整 */\n.head.head{z-index:7}\n", 'S28b');
// S29(39ac5 12-15,9ad07 轉 b58db:佈景重點色要用):寫死的金色換成變數，換藍 / 綠佈景時才不會留金色。
//   新變數的預設值就是原本的字(預設佈景一模一樣);#e8b83a 換成 var(--gold)(ws.css / shell.css 的 --gold 是 #e8b93a,綠差 1)。
//   其他金色系(#231a05、#2b2514、#14110a、#f3c64b、#f3cb55、#dfac2c、#f0b429、#8a6300)還沒有對應的變數，照舊
{
  const GOLD = [['#e8b83a', 'var(--gold)'], ['#f6d778', 'var(--gold2)'], ['#c9982f', 'var(--gold3)'], ['#d9c48c', 'var(--gold-soft)'], ['#f0d68c', 'var(--gold-pale)'], ['#4a3d22', 'var(--gold-line)'], ['#1a1405', 'var(--gold-ink)']];
  for (const [h, r] of GOLD) css = css.replace(new RegExp('(?<!--(gold[\\w-]*|ink|upd-[\\w-]+|mc):)' + h + '(?![0-9a-f])', 'gi'), r); // 重點色變數自己的定義、更新燈、標記色盤(--mc:綠 / 金 / 藍各一,不是重點色)不換
  const left = css.match(/(?<!--(gold[\w-]*|ink|upd-[\w-]+|mc):)#(e8b83a|f6d778|c9982f|d9c48c|f0d68c|4a3d22|1a1405)(?![0-9a-f])/i); if (left) { console.error('S29:還有寫死的金色 ' + left[0]); process.exit(1); }
  css = once(css, ":root{--bg:#0c0d10;", ":root{--gold2:#f6d778;--gold3:#c9982f;--gold-soft:#d9c48c;--gold-pale:#f0d68c;--gold-line:#4a3d22;--bg:#0c0d10;", 'S29');
}
// S30(39ac5 12-15,9ad07:b58db 藍 / 綠佈景實測還是金色的地方):頁籤選中鈕漸層、深金底 / 深金字、hover 深金底、膠囊黑金底、淺色深金字也換成變數。
//   預設值就是原本的字(金色佈景一模一樣);藍 / 綠的值由 b58db 補進 r40-extra.css 佈景表。#f0b429(「等你」狀態色)不是重點色，不換
{
  const GOLD = [['#f3cb55', 'var(--gold-hi)'], ['#dfac2c', 'var(--gold-lo)'], ['#231a05', 'var(--gold-deep)'], ['#2b2514', 'var(--gold-hov)'], ['#14110a', 'var(--gold-cap)'], ['#8a6300', 'var(--gold-tx)']];
  for (const [h, r] of GOLD) css = css.replace(new RegExp('(?<!--(gold[\\w-]*|ink|upd-[\\w-]+|mc):)' + h + '(?![0-9a-f])', 'gi'), r);
  const left = css.match(/(?<!--(gold[\w-]*|ink|upd-[\w-]+|mc):)#(f3cb55|dfac2c|231a05|2b2514|14110a|8a6300)(?![0-9a-f])/i); if (left) { console.error('S30:還有寫死的金色 ' + left[0]); process.exit(1); }
  css = once(css, ":root{--gold2:#f6d778;", ":root{--gold-hi:#f3cb55;--gold-lo:#dfac2c;--gold-deep:#231a05;--gold-hov:#2b2514;--gold-cap:#14110a;--gold-tx:#8a6300;--gold2:#f6d778;", 'S30');
}
// S45(39ac5 12-18,9ad07 預覽 7):佈景面板重點色下面「即將開放」三格:虛線、淡字、游標不變手指(不能按)
css = once(css, '.lb9 h4{margin:14px 0 8px;font-size:13px;color:var(--gold)}', '.lb9 h4{margin:14px 0 8px;font-size:13px;color:var(--gold)}.lksoon{display:flex;flex-wrap:wrap;gap:8px;margin:16px 0 4px}.lksoon .lks{display:inline-flex;align-items:baseline;gap:6px;padding:6px 12px;border:1px dashed var(--dim);border-radius:999px;color:var(--dim);font-size:13px;cursor:default;user-select:none}.lksoon .lks b{font-weight:500}.lksoon .lks small{font-size:11.5px}', 'S45');
// S70(39ac5 12-18,r46 字的大小):佈景面板「自訂」字級框的樣子;鎖定選單兩顆寫在 data-st 的字級也乘 --fz(行內樣式蓋得過 r40-size 表,只能在這裡改)
css = once(css, '.lksoon{display:flex;', '.lkfz{display:flex;align-items:center;gap:8px;margin:10px 0 0;color:var(--dim);font-size:13px}.lkfz input{width:64px;font:inherit;color:var(--text);background:var(--panel);border:1px solid var(--line);border-radius:8px;padding:5px 8px}.lkfz.on input{border-color:var(--gold);border-width:2px}.lkfzs{margin:6px 0 0;min-height:1em;font-size:12.5px}.lkfzw{margin:8px 0 0;padding:10px 12px;border:1px solid var(--gold-line);border-radius:10px;background:var(--panel2);color:var(--text);font-size:13px}.lkfzw ul{margin:6px 0 8px;padding-left:18px}.lkfzw li{margin:2px 0}.lkfzw button{font:inherit;padding:5px 14px;border:1px solid var(--gold);border-radius:999px;background:transparent;color:var(--text);font-weight:600;cursor:pointer}.lkfzw button:hover{background:var(--panel)}.lksoon{display:flex;', 'S70');
js = once(js, 'data-st="font-size:15.5px;padding:10px;margin-top:14px"', 'data-st="font-size:calc(15.5px*var(--fz,1));padding:10px;margin-top:14px"', 'S70');
js = once(js, 'data-st="font-size:16px;padding:10px;margin-top:12px"', 'data-st="font-size:calc(16px*var(--fz,1));padding:10px;margin-top:12px"', 'S70');
// S31(b58db 12-15,9ad07 SPEC-host-plugin-seat-source A):左欄頭像左下 = 算力來源小標(r40-src.js 畫;右下品牌照舊)。r40-src 沒載好就不畫
js = once(js, '<span class="sbm k-${o.brand}"><i></i></span></span>`;', '<span class="sbm k-${o.brand}"><i></i></span>${window.r40src?window.r40src.tag(o.code):\'\'}</span>`;', 'S31');
// S31(39ac5 12-15,9ad07 q_25a88,Andy 定):專案頁勾了專案，到 AI 頁時那個專案的 AI 自動勾、排最上。
//   資料:看板每列 ai_ever → r40-data people().h([專案 id, 時間, 席五碼],新到舊);席不能直接用的原因 → people().w(seats?all=1 的 state / queue / start_refused_why)。
//   一個專案裡照最近做的先;勾了多個專案照勾的順序接著排、同一位只列一次。有原因的照樣排最上，不預勾，卡片上寫原因。
//   換專案(勾的專案變了)時，上次自動勾的換成新專案的;自己勾的(包括自己取消再勾的自動那幾位)不動。專案底下沒有 AI = 照舊，不預勾。搜尋 / 分類時不分區。
js = once(js, "const pinned=()=>PIN.map(u=>S.A.find(a=>a.u===u)).filter(Boolean);", "const pinned=()=>PIN.map(u=>S.A.find(a=>a.u===u)).filter(Boolean);\nconst pjAI=()=>{const R=[],seen=new Set();for(const pid of S.ps)S.A.map(a=>[a,a.h.find(h=>h[0]===pid)]).filter(x=>x[1]).sort((x,y)=>x[1][1]<y[1][1]?1:x[1][1]>y[1][1]?-1:0).forEach(([a,h])=>{if(seen.has(a.u))return;seen.add(a.u);R.push({a,pid,id:h[2],why:(a.w||{})[h[2]]||''})});return R};\nfunction pjAuto(){const k=[...S.ps].join('\\n');if(S.pjKey===k)return;S.pjKey=k;(S.auto||new Set()).forEach(u=>S.as.delete(u));S.auto=new Set();for(const x of pjAI()){const a=x.a;if(x.why||S.as.has(a.u))continue;S.as.add(a.u);S.auto.add(a.u);if(a.s.some(s=>s.id===x.id&&!s.old))pickSeat(a,x.id);a.pj=x.pid}}\nconst cardP=x=>card(x.a).replace('</button><input type=\"checkbox\" data-ai=',`<small class=\"pjt${x.why?' why':''}\">${S.ps.size>1?esc(T(x.pid))+' 的':'這個專案的'}${x.why?' · '+esc(x.why)+',沒有預勾':''}</small></button><input type=\"checkbox\" data-ai=`);", 'S31a');
js = once(js, "function ai(){const find=S.aq.trim()||S.cat||cfAt(),all=aiList(),L=find?all:all.filter(a=>!PIN.includes(a.u)),n=Math.max(1,Math.ceil(L.length/PAGE)),P=pinned();", "function ai(){pjAuto();const find=S.aq.trim()||S.cat||cfAt(),PJ=find?[]:pjAI(),PU=new Set(PJ.map(x=>x.a.u)),all=aiList(),L=find?all:all.filter(a=>!PIN.includes(a.u)&&!PU.has(a.u)),n=Math.max(1,Math.ceil(L.length/PAGE)),P=pinned().filter(a=>!PU.has(a.u));", 'S31b');
js = once(js, "find?'':`<div class=\"sec\"><b>固定</b>", "find?'':`${PJ.length?`<div class=\"sec\"><b>${S.ps.size>1?'勾選專案的':'這個專案的'}</b><span class=\"dim sm\">做過的 AI 已經幫你勾好,不要的取消就好</span></div><div class=\"cards\" id=\"pjai\">${PJ.map(cardP).join('')}</div><hr class=\"pjhr\">`:''}<div class=\"sec\"><b>固定</b>", 'S31c');
js = once(js, "const s=d.pj?S.ps:S.as,k=d.pj||d.ai;t.checked?s.add(k):s.delete(k);draw()}", "const s=d.pj?S.ps:S.as,k=d.pj||d.ai;t.checked?s.add(k):s.delete(k);if(d.ai)S.auto?.delete(k);draw()}", 'S31d');
// S32(b58db 12-16,9ad07 派工:舊頁 ⚙️ 設定的本人確認方式 / 自動接續上限 / AI 互傳上限 / 結束 AIB / 預覽清單搬進新畫面):設定頁最下面接 r40-set.js 畫的那一塊。r40-set 沒載好就不畫
js = once(js, '完全權限</button></div></section></div></div></div>`;', '完全權限</button></div></section>${window.r40set?window.r40set.html():\'\'}</div></div></div>`;', 'S32');
// S34(39ac5 12-16,9ad07 合 r40w:正式版配好就進新畫面,R19 舊頁還要走得到):設定頁最下面、b58db 那一塊(S32)後面接「其他設定 → 打開舊畫面」(/?home=1,同分頁、憑證照樣在)。
//   四塊(本人確認方式等)b58db 已搬進新畫面,所以這裡只說舊畫面還在,不說「還在舊畫面」
js = once(js, "${window.r40set?window.r40set.html():''}", "${window.r40set?window.r40set.html():''}<section class=\"oldset\"><h2>其他設定</h2><p>舊畫面還留著,需要時從這裡打開。</p><a class=\"s\" href=\"/?home=1\" data-st=\"display:inline-block;margin-top:12px\">打開舊畫面</a></section>", 'S34');
// S33(39ac5 12-16,9ad07 轉 Andy,DESIGN-r40-pick-recent-9ad07-1216):選 AI / 選專案頁改成三區清單(共用 zones / zList):
//   釘選 1 行 → (有勾專案時)這個專案的 → 最近開過 2 行(新到舊)→ 其他(還沒開過,照名字);每區自己的頁(ZP),換一區的頁別區不動。
//   一行幾張 = 格子量到的欄數(ResizeObserver,寬度變了才重畫,沒有輪詢;欄數變了每區換到原本第一張所在的那一頁,ZN);每張卡直接寫「最近開過 YYYY-MM-DD HH:MM:SS」(舊 aibd 退回 updated_at 寫「最近更新」)。
//   釘選改存 aibd 的頁面設定(r40data.pins / pinSave;pins_ai、pins_project),外框不再碰 localStorage。專案卡多一個圖釘。搜尋 / 分類照舊一串「找到 N 位」。
js = once(js, "const PINS='aib-newuser-pins';let PIN=[];try{PIN=JSON.parse(localStorage.getItem(PINS)||'[]')}catch{}", "let PIN=r40data.pins('ai'),PINP=r40data.pins('project');", 'S33a');
js = once(js, "const savePin=()=>{try{localStorage.setItem(PINS,JSON.stringify(PIN))}catch{}};", "const savePin=()=>r40data.pinSave('ai',PIN),savePinP=()=>r40data.pinSave('project',PINP);", 'S33b');
js = once(js, "function ai(){pjAuto();", "const ZP={},ZC={},ZN={},zCols=k=>ZC[k]||(innerWidth<=640?2:k==='p'?2:4);\nconst zPart=(key,L,per)=>{if(ZN[key]&&ZN[key]!==per)ZP[key]=Math.floor((ZP[key]||0)*ZN[key]/per);ZN[key]=per;const n=Math.max(1,Math.ceil(L.length/per)),p=ZP[key]=Math.max(0,Math.min(ZP[key]||0,n-1));return {L,now:L.slice(p*per,p*per+per),nav:n>1?`<nav class=\"pg num zpg\" aria-label=\"分頁\"><button data-zpg=\"${key}\" data-to=\"${p-1}\" ${p?'':'disabled'} aria-label=\"上一頁\">‹</button><span>${p+1} / ${n}</span><button data-zpg=\"${key}\" data-to=\"${p+1}\" ${p<n-1?'':'disabled'} aria-label=\"下一頁\">›</button></nav>`:''}};\nfunction zones(k,{pins,list,t,nm}){const c=zCols(k),R=list.filter(x=>t(x)).sort((x,y)=>t(y)-t(x)),O=list.filter(x=>!t(x)).sort((x,y)=>nm(x).localeCompare(nm(y),'zh-Hant'));return {pin:zPart(k+'.pin',pins,c),rec:zPart(k+'.rec',R,c*2),oth:zPart(k+'.oth',O,c*2)}}\nconst zList=(Z,k,cell,o)=>`${Z.rec.L.length?`<div class=\"sec\"><b>${o.rec}</b><span class=\"dim sm\">新到舊</span></div><div class=\"${o.cls}\" id=\"${o.rid}\" data-zg=\"${k}\">${Z.rec.now.map(cell).join('')}</div>${Z.rec.nav}`:''}${Z.oth.L.length?`<div class=\"sec\"><b>${o.oth}</b><span class=\"dim sm\">${o.hint}</span></div><div class=\"${o.cls}\" id=\"${o.oid}\" data-zg=\"${k}\">${Z.oth.now.map(cell).join('')}</div>${Z.oth.nav}`:''}`;\nconst ZRO=window.ResizeObserver?new ResizeObserver(es=>{let ch=0;for(const e of es){const g=e.target,k=g.dataset.zg,n=getComputedStyle(g).gridTemplateColumns.split(' ').filter(Boolean).length;if(n&&ZC[k]!==n){ZC[k]=n;ch=1}}if(ch)requestAnimationFrame(()=>draw())}):null;\nconst zWatch=()=>{if(!ZRO)return;ZRO.disconnect();$$('[data-zg]').forEach(g=>ZRO.observe(g))};\nconst ppinB=id=>{const on=PINP.includes(id);return `<button class=\"mgb ppin\" data-ppin=\"${esc(id)}\" aria-pressed=\"${on}\" aria-label=\"${on?'取消固定':'固定在最上面'}\" title=\"${on?'取消固定':'固定在最上面'}\"><svg viewBox=\"0 0 24 24\"><path d=\"M9 4h6l-1 6 4 4H6l4-4zM12 14v6\"/></svg></button>`};\nfunction pjZ(L,find,pn,cell){if(find)return `<div class=\"grid\">${L.map(cell).join('')}</div>`;const P=PINP.map(id=>L.find(p=>p.id===id)).filter(Boolean),Z=zones('p',{pins:P,list:L.filter(p=>!PINP.includes(p.id)),t:p=>p.isNew?9e15:p.o||(p.d&&p.d!=='—'?Date.parse(p.d.replace(' ','T'))||0:0),nm:pn});\n return `<div class=\"sec\"><b>固定</b>${P.length?'':'<span class=\"dim sm\">按專案上的圖釘,就會固定在最上面</span>'}</div>${P.length?`<div class=\"grid\" id=\"ppins\" data-zg=\"p\">${Z.pin.now.map(cell).join('')}</div>${Z.pin.nav}`:''}${zList(Z,'p',cell,{cls:'grid',rid:'precent',oid:'prest',rec:'最近的專案',oth:'其他專案',hint:'還沒有動靜,照名字排'})}`}\nfunction ai(){pjAuto();", 'S33c');
js = once(js, " const now=L.slice(S.pg*PAGE,S.pg*PAGE+PAGE),", " const Z=find?null:zones('a',{pins:P,list:L,t:a=>a.o,nm:a=>a.n}),now=Z?[...Z.pin.now,...Z.rec.now,...Z.oth.now]:L.slice(S.pg*PAGE,S.pg*PAGE+PAGE),", 'S33d');
js = once(js, "find?'':`${PJ.length?`<div class=\"sec\"><b>${S.ps.size>1?'勾選專案的':'這個專案的'}</b><span class=\"dim sm\">做過的 AI 已經幫你勾好,不要的取消就好</span></div><div class=\"cards\" id=\"pjai\">${PJ.map(cardP).join('')}</div><hr class=\"pjhr\">`:''}<div class=\"sec\"><b>固定</b>", "find?'':`<div class=\"sec\"><b>固定</b>", 'S33e');
js = once(js, "${P.length?`<div class=\"cards\">${P.map(card).join('')}</div>`", "${P.length?`<div class=\"cards\" data-zg=\"a\">${Z.pin.now.map(card).join('')}</div>${Z.pin.nav}`", 'S33f');
js = once(js, "'</div>'}</div>`}<div class=\"sec\"><b>${find?'找到 '+L.length+' 位':S.pg?'其他 AI':'最近使用'}</b>${find||S.pg?'':'<span class=\"dim sm\">最近的 8 位</span>'}</div>${now.length?`<div class=\"cards\" id=\"recent\">${now.map(card).join('')}</div>`:'<p class=\"dim\">這裡還沒有 AI。到「全部」把卡片拖過來,或按卡片上的「放進分類」。</p>'}${n>1?pager(n):''}", "'</div>'}</div>${PJ.length?`<hr class=\"pjhr\"><div class=\"sec\"><b>${S.ps.size>1?'勾選專案的':'這個專案的'}</b><span class=\"dim sm\">做過的 AI 已經幫你勾好,不要的取消就好</span></div><div class=\"cards\" id=\"pjai\">${PJ.map(cardP).join('')}</div><hr class=\"pjhr\">`:''}`}${Z?zList(Z,'a',card,{cls:'cards',rid:'recent',oid:'rest',rec:S.A.some(a=>a.of)?'最近用過':'最近開過',oth:'其他 AI',hint:'還沒開過,照名字排'}):`<div class=\"sec\"><b>找到 ${L.length} 位</b></div>${now.length?`<div class=\"cards\" id=\"recent\">${now.map(card).join('')}</div>`:'<p class=\"dim\">這裡還沒有 AI。到「全部」把卡片拖過來,或按卡片上的「放進分類」。</p>'}${n>1?pager(n):''}`}", 'S33g');
js = once(js, "<div class=\"md\">${esc(a.model?modelName(a.brand,a.model):AIS[a.brand])}</div>", "<div class=\"md\">${esc(a.model?modelName(a.brand,a.model):AIS[a.brand])}</div><div class=\"lo num\"${a.of?' title=\"這是最後更新時間\"':''}>${a.od?(a.of?'最近更新 ':'最近開過 ')+a.od:'還沒開過'}</div>", 'S33h');
js = once(js, "<dt>最近</dt><dd class=\"num when\">${a.d||'還沒用過'}</dd>", "", 'S33i');
js = once(js, "catch{}}tick()}", "catch{}}tick();zWatch()}", 'S33j');
js = once(js, "savePin();draw()}else if(d.exp){", "savePin();draw()}else if(d.ppin){const i=PINP.indexOf(d.ppin);i<0?PINP.push(d.ppin):PINP.splice(i,1);savePinP();draw()}else if(d.zpg){ZP[d.zpg]=+d.to;draw()}else if(d.exp){", 'S33k');
js = once(js, "expall(){const L=$$('#recent .cd')", "expall(){const L=$$('#recent .cd,#rest .cd')", 'S33l');
js = once(js, "if(i>=0)PIN.splice(i,0,u);savePin();draw()", "if(i>=0){const V=$$('#pins .cd').map(c=>c.dataset.card).filter(x=>x!==u&&PIN.includes(x)),j=i<V.length?PIN.indexOf(V[i]):V.length?PIN.indexOf(V[V.length-1])+1:PIN.length;PIN.splice(j<0?PIN.length:j,0,u)}savePin();draw()", 'S33m');
js = once(js, "<div class=\"scroll\" data-keep=\"proj\">${L.length?`<div class=\"grid\">${L.map(p=>`<label", "<div class=\"scroll\" data-keep=\"proj\">${L.length?pjZ(L,q||cf,pn,p=>`<label", 'S33n');
js = once(js, "</span>${mgB('p:'+p.id)}</label>`).join('')}</div>`:q?", "</span>${mgB('p:'+p.id)}${ppinB(p.id)}</label>`):q?", 'S33o');
js = once(js, "<small>${p.d?'最近 '+(p.d==='—'?r40data.todo(p.id==='aiflow'?'flow.date':'proj.date'):p.d.slice(0,16)):", "<small>${p.d?'最近 '+(p.d==='—'?r40data.todo(p.id==='aiflow'?'flow.date':'proj.date'):`<span class=\"lo num\">${p.d}</span>`):", 'S33p');
// S35(39ac5 12-16,9ad07 q_dd91647ac8fc439c / q_368b6486daacdda8):鎖定畫面還看得到左欄面板;面板沒跟著 .who 走
//   a 鎖定時收起左欄面板(#lbp)、整頁(.lbfull)、「功能」浮出的四顆;#lbp 鎖定期間 inert,解鎖再放開(層數 .lockov 在 r40-extra.css 拉到 70)
//   b 捲動(capture)或 .who 大小變了 → 下一格畫面才重算 lbPlace(requestAnimationFrame,一格最多一次;沒打開面板不算)
//   c 左欄收成小圖示(.rail)時面板收起，不蓋住輸入區;在小圖示按主機 / 功能 / AI 登入先把左欄展開再打開
js = once(js, "let LBC=null,LBF=null;", "let LBC=null,LBF=null,LBQ=0,LBW=null;\nconst lbQ=()=>{if(LBC&&!LBQ)LBQ=requestAnimationFrame(()=>{LBQ=0;lbPlace()})},lbRO=typeof ResizeObserver==='function'?new ResizeObserver(lbQ):null,lbInert=v=>{const p=$('#lbp');if(p)p.inert=v};", 'S35b');
js = once(js, "if(!n||!b||!n.offsetParent){p.classList.remove('up');return}const r=n.getBoundingClientRect(),h=", "if(!n||!b||!n.offsetParent){p.classList.remove('up');return}if(lbRO&&LBW!==n){if(LBW)lbRO.unobserve(LBW);LBW=n;lbRO.observe(n)}if(n.classList.contains('rail')){if(LBC)lbClose(false);else p.classList.remove('up');return}const r=n.getBoundingClientRect(),h=", 'S35c');
js = once(js, "function lbOpen(k){if(LBC===k){lbClose();return}LBC=k;", "function lbOpen(k){if(LBC===k){lbClose();return}LBC=k;if(SD.min&&!sm())SD.min=false;", 'S35c2');
// S35d(b58db 12-17,39ac5 WALK-r41f1e 找到、9ad07 派):切到「專案」等看不到左欄時 lbPlace 拿掉 up、LBC 照留;回到對話沒加回 ⇒ 面板不見、「功能」還亮著，點「外掛」第一下是關
//   看得到左欄、位置算好之後：開著哪一格(LBC)就把 up 加回去，面板回到原處(收成小圖示時照 S35c 收起)
//   回到對話時左欄是 draw() 重畫的新 .who,S35b 的 ResizeObserver 還盯著舊的 ⇒ #app 換內容(childList,不看子樹)時，開著面板又沒 up 才排一次 lbQ(下一格 lbPlace;不是輪詢)
js = once(js, "height:Math.max(0,h)+'px'})}", "height:Math.max(0,h)+'px'});if(LBC)p.classList.add('up')}", 'S35d');
// S35e(b58db 12-17,aeb5c 提、9ad07 派):席在排隊(aibd 滿了,seats 的 queue 或場次 pending 在排)時左欄寫「排隊中」,不寫「閒置中」:
//   aibd 的 /now 把沒在跑的都算 idle 間,排隊只有 ws.js 知道(queuedOf),它在對話框那一框掛 __seatQueued(五碼)給外框問;舊 ws.js 沒有就照舊
js = once(js, "if(o.st!=='ok')return['load','開啟中…'];", "if(o.st!=='ok')return['load','開啟中…'];if(CW?.f.contentWindow?.__seatQueued?.(o.code))return['load','排隊中'];", 'S35e');
// S35f(b58db 12-17,Andy「最底下沒有帶出他的算力動畫曲線，我要很豐富的超炫動畫、但要能節能」):席位「數據與設定」的 Token 消耗
//   沒資料時照 r40-data 的 TK.why 寫(舊 aibd「—」、讀取中、讀不到),不再一律寫「剛開的席位」;有資料時曲線多三樣給動畫用:
//   面積漸層(#tkg)、一條沿線流光(.tl3,pathLength=1)、尖峰點與最新那一小時的點(HTML,不會被 preserveAspectRatio 壓扁)。動畫全在 r40-extra.css,只在 .tkc.go 跑
js = once(js, "if(!L)return '<section class=\"tk\"><h3>Token 消耗</h3><p class=\"dim\">剛開的席位,還沒有紀錄。</p></section>';", "if(!L){const w=TK.why?TK.why(id):'';return `<section class=\"tk\"><h3>Token 消耗</h3><p class=\"dim\" data-tkwhy>${esc(w||'剛開的席位,還沒有紀錄。')}</p></section>`}", 'S35f');
js = once(js, "<path class=\"ta\" d=\"${d}V${H}H0Z\"/><path class=\"tl2\" d=\"${d}\"/></svg><u></u>", "<defs><linearGradient id=\"tkg\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\"><stop offset=\"0\" class=\"tg0\"/><stop offset=\"1\" class=\"tg1\"/></linearGradient></defs><path class=\"ta\" d=\"${d}V${H}H0Z\"/><path class=\"tl2\" pathLength=\"1\" d=\"${d}\"/><path class=\"tl3\" pathLength=\"1\" d=\"${d}\"/></svg><i class=\"tpk\" data-st=\"left:${(pk/(n-1)*100).toFixed(1)}%;top:${Y(mx).toFixed(1)}px\"></i><i class=\"tnow\" data-st=\"left:100%;top:${Y(V[n-1]).toFixed(1)}px\"></i><u></u>", 'S35f2');
// S35g(b58db 12-17 r42,測試機 en / ja 實走 Token 消耗還寫「55 萬」):頁面不是中文時，數字照頁面語言縮寫(550K / 55万 / 55만);中文照舊
js = once(js, "const big4=n=>n>=1e8?(n/1e8).toFixed(1)+' 億':n>=1e4?Math.round(n/1e4).toLocaleString()+' 萬':n.toLocaleString();", "const big4=n=>{const l=globalThis.document?.documentElement?.lang||'';if(l&&!/^zh/i.test(l))try{return new Intl.NumberFormat(l,{notation:'compact',maximumFractionDigits:1}).format(n)}catch(e){}return n>=1e8?(n/1e8).toFixed(1)+' 億':n>=1e4?Math.round(n/1e4).toLocaleString()+' 萬':n.toLocaleString()};", 'S35g');
js = once(js, "lbInert=v=>{const p=$('#lbp');if(p)p.inert=v};", "lbInert=v=>{const p=$('#lbp');if(p)p.inert=v};\n{const a=document.getElementById('app');if(a&&typeof MutationObserver==='function')new MutationObserver(()=>{if(LBC&&!$('#lbp')?.classList.contains('up'))lbQ()}).observe(a,{childList:true})}", 'S35d2');
js = once(js, "addEventListener('resize',lbPlace);", "addEventListener('resize',lbPlace);document.addEventListener('scroll',lbQ,{capture:true,passive:true});", 'S35b2');
js = once(js, "closePick();close();draw();$('#app').inert=$('#chat').inert=true;", "closePick();close();lbClose(false);lbFullX();fxShut();draw();$('#app').inert=$('#chat').inert=true;lbInert(true);", 'S35a');
js = once(js, "function unlock(){S.locked=false;$('#app').inert=$('#chat').inert=false;", "function unlock(){S.locked=false;$('#app').inert=$('#chat').inert=false;lbInert(false);", 'S35a2');
// S36(39ac5 12-16,9ad07 轉 Andy 急件 A:換版後席都停了,新畫面找不到、也沒地方再啟動):左欄「共同對話」底下接 r40-stop.js 畫的「停著的 AI · N 位」(沒有停著的不畫;r40-stop 沒載好也不畫)
js = once(js, '<small>${ok} 位 AI</small></span></button>${undB()}', '<small>${ok} 位 AI</small></span></button>${undB()}${window.r40stop?window.r40stop.row():\'\'}', 'S36');
// S36b(b58db 12-17 r44,Andy 18:1x「左上的停著的 AI 與共同對話要能收合」;9ad07 派):「共同對話」那列加 ▾ 收合，收起只剩一行小標;收不收存 aibd page_prefs leftcol(r40-stop.js shFold)
js = once(js, "<button class=\"wr air shr ${S.room?'':'on'}\" data-room=\"\" title=\"大家一起的對話\"><span class=\"sav all\" aria-hidden=\"true\">${IC2.all}</span><span class=\"an\"><b>共同對話</b><small>${ok} 位 AI</small></span></button>", "${window.r40stop&&window.r40stop.shFold&&window.r40stop.shFold()?`<div class=\"r40slim\"><button class=\"wr air shr ${S.room?'':'on'}\" data-room=\"\" title=\"大家一起的對話\"><b>共同對話</b><small>${ok}</small></button><button type=\"button\" class=\"r40fold\" data-r40shfold aria-expanded=\"false\" title=\"展開共同對話\">▸</button></div>`:`<div class=\"r40shw\"><button class=\"wr air shr ${S.room?'':'on'}\" data-room=\"\" title=\"大家一起的對話\"><span class=\"sav all\" aria-hidden=\"true\">${IC2.all}</span><span class=\"an\"><b>共同對話</b><small>${ok} 位 AI</small></span></button><button type=\"button\" class=\"r40fold\" data-r40shfold aria-expanded=\"true\" title=\"收合共同對話\">▾</button></div>`}", 'S36b');
// S37(39ac5 12-16,同一急件 A):席全停時 r40 對話頁是「還沒有開 AI」、沒有左欄,S36 那一行看不到;這頁也放 r40-stop.js 的「N 位 AI 停著」卡(沒有停著的不畫)
js = once(js, '勾選要一起做事的 AI。開好之後,對話會出現在這裡。</p><button class="big" data-tab="ai">', '勾選要一起做事的 AI。開好之後,對話會出現在這裡。</p>${window.r40stop?window.r40stop.big():\'\'}<button class="big" data-tab="ai">', 'S37');
// S38(39ac5 12-16,9ad07 轉 Andy「AI 頁的席位有些不見了」):一位人格不只一席時,卡上寫「N 在跑 / 共 M 席」(9ad07:原本的長句在卡上被截掉,一眼要看到數字);側欄照原句接「· 共 M 席」(使用中照 r40-data 的 on,r40-stop 讀到新的 sessions 會更新)
js = once(js, "const status=(a,full)=>{const n=onCount(a);return n?`<span class=\"st live\">${full?'這個人格':''}有 ${n} 個 AI 使用中</span>`:`<span class=\"st\">${a.d?'目前沒有 AI 使用中':'還沒用過'}</span>`};", "const status=(a,full)=>{const n=onCount(a),m=a.s.length;if(m>1&&!full)return n?`<span class=\"st live\">${n} 在跑 / 共 ${m} 席</span>`:`<span class=\"st\">都停著 / 共 ${m} 席</span>`;const k=m>1?` · 共 ${m} 席`:'';return n?`<span class=\"st live\">${full?'這個人格':''}有 ${n} 個 AI 使用中${k}</span>`:`<span class=\"st\">${a.d?'目前沒有 AI 使用中':'還沒用過'}${k}</span>`};", 'S38');
// S35g3(aeb5c REVIEW-r42n3 N、9ad07 急件):AI 頁設定裡「席位」那格與選席位的清單，排隊的席也寫「排隊中」,不寫「使用中」(qd 在 S35g2)
js = once(js, "s?(s.on?'使用中':s.old?'已封存':'已停'):''", "s?(qd(s)?'排隊中':s.on?'使用中':s.old?'已封存':'已停'):''", 'S35g3a');
js = once(js, "x.on?'使用中':x.old?'已封存':'已停']", "qd(x)?'排隊中':x.on?'使用中':x.old?'已封存':'已停']", 'S35g3b');
// S35g2(b58db 12-17 r42,aeb5c r42pre N、9ad07 派):上方 AI 頁把排隊中的席算成「在跑 / 使用中」⇒ 排隊的另外寫「排隊中」(ws.js __seatQueued)
js = once(js, "const status=(a,full)=>{const n=onCount(a),m=a.s.length;if(m>1&&!full)return n?`<span class=\"st live\">${n} 在跑 / 共 ${m} 席</span>`:`<span class=\"st\">都停著 / 共 ${m} 席</span>`;const k=m>1?` · 共 ${m} 席`:'';return n?`<span class=\"st live\">${full?'這個人格':''}有 ${n} 個 AI 使用中${k}</span>`:`<span class=\"st\">${a.d?'目前沒有 AI 使用中':'還沒用過'}${k}</span>`};", "const qd=x=>!!(x&&x.on&&CW?.f.contentWindow?.__seatQueued?.(x.id));\nconst status=(a,full)=>{const q=a.s.filter(qd).length,n=onCount(a)-q,m=a.s.length;if(m>1&&!full)return n||q?`<span class=\"st live\">${[n?n+' 在跑':'',q?q+' 排隊中':''].filter(Boolean).join(' · ')} / 共 ${m} 席</span>`:`<span class=\"st\">都停著 / 共 ${m} 席</span>`;const k=m>1?` · 共 ${m} 席`:'',w=full?'這個人格':'';return n?`<span class=\"st live\">${w}有 ${n} 個 AI 使用中${q?` · ${q} 個排隊中`:''}${k}</span>`:q?`<span class=\"st live\">${w}有 ${q} 個 AI 排隊中${k}</span>`:`<span class=\"st\">${a.d?'目前沒有 AI 使用中':'還沒用過'}${k}</span>`};", 'S35g2');
// S39(同上):AI 頁側欄「設定」底下列這位的每一席(在跑 / 停著 / 已封存),停著的有自己的再啟動(r40-stop.js seats)
js = once(js, "['seat','brand','model','brain','role'].map(f=>fd(a,f)).join('')}</div>${hint(a)}`", "['seat','brand','model','brain','role'].map(f=>fd(a,f)).join('')}</div>${hint(a)}${window.r40stop?window.r40stop.seats(a,window.R40_FULL):''}`", 'S39');
// S40–S43(39ac5 12-16,9ad07:專案頁列全部專案):上方「專案」不跟著開發流程外掛收(專案卡外掛關著也有,GET /api/v1/projects);
//   開發流程外掛關著(r40data.flowOn() 假)就不列「AI 開發流程外掛」那一列;卡上寫做過的 1.x 舊席代號(p.oc,只有代號、不能勾)
js = once(js, "PLG.filter(p=>p.id!=='ai'&&plOn(p)&&TBI[p.id]?.top).map(p=>[p.id,TBI[p.id].top.n,TBI[p.id].by||p.by||p.t])", "PLG.filter(p=>p.id!=='ai'&&(p.id==='proj'||plOn(p))&&TBI[p.id]?.top).map(p=>[p.id,TBI[p.id].top.n,p.id==='proj'?'':TBI[p.id].by||p.by||p.t])", 'S40');
js = once(js, "P:real?[{id:'aiflow',t:AF.t,...r40data.flowRow()},", "P:real?[...(r40data.flowOn&&!r40data.flowOn()?[]:[{id:'aiflow',t:AF.t,...r40data.flowRow()}]),", 'S41');
js = once(js, "${!cf&&catNm('p:'+p.id)?", "${p.oc?' · 舊席 '+esc(p.oc):''}${!cf&&catNm('p:'+p.id)?", 'S43');
// S44(39ac5 12-16,9ad07):沒有模型紀錄的席寫它實際會用的「預設(型號)」(r40data.dfltName;讀 version.default_models),不寫「沒有版號紀錄」
js = once(js, "MODELS[b][0][1]:'沒有版號紀錄'):(MODELS[b]?.find", "MODELS[b][0][1]:(window.r40data&&r40data.dfltName?r40data.dfltName(b):'沒有版號紀錄')):(MODELS[b]?.find", 'S44');
// S45 S46 S47(39ac5 12-16,9ad07 r41 1):開著的席在設定窗選了別的模型 ⇒ 交給 r40-model.js 先問再換(seat_model_set);拿掉「沿用原本的 · 沒有版號紀錄」,沒指定模型的席照寫它現在用的(預設(…))
js = once(js, "function choose(v){const p=PK,put=", "function choose(v){if(PK&&PK.f==='model'&&PK.u[0]==='+'&&window.r40model&&r40model.differs(PK.u,v)){const u=PK.u;closePick();r40model.ask(u,v);return}const p=PK,put=", 'S45');
// S45b(b58db 12-17):開著的席在設定窗選了別的品牌 ⇒ 一律交給 r40-brand.js(本人驗證才換);沒載到 r40-brand 也不在頁面上假裝換了
js = once(js, "function choose(v){if(PK&&PK.f==='model'", "function choose(v){if(PK&&PK.f==='brand'&&PK.u[0]==='+'){const u=PK.u;closePick();if(window.r40brand)r40brand.ask(u,v);return}if(PK&&PK.f==='model'", 'S45b');
js = once(js, "[...(s&&s.ai===b&&!s.m?[[b+':','沿用原本的','沒有版號紀錄']]:[]),...MODELS[b]", "[...(s&&s.ai===b&&!s.m&&!MODELS[b].some(x=>x[0]==='')?[[b+':',modelName(b,''),'現在用的']]:[]),...MODELS[b]", 'S46');
js = once(js, "...(a.model?[]:[['','沿用原本的(沒有版號紀錄)']])", "...(a.model||(MODELS[a.brand]||[]).some(x=>x[0]==='')?[]:[['',modelName(a.brand,'')]])", 'S47');
// S48(39ac5 12-16 r41 1):席記的模型不在選單上(記 claude-opus-5-5,選單是別名)⇒ 照版本目錄寫「Opus 5.5(claude-opus-5-5)」,不印原碼
js = once(js, "(MODELS[b]?.find(x=>x[0]===m)?.[1]||m)", "(MODELS[b]?.find(x=>x[0]===m)?.[1]||(window.r40data&&r40data.verName?r40data.verName(b,m):m))", 'S48');
// S49(39ac5 12-16 r41 #9):第二大腦下拉是空的(或有撞號沒列出)⇒「先不指定」下面寫為什麼(r40data.brainWhy,四語)
js = once(js, "if(f==='brain')return [['','先不指定','']", "if(f==='brain')return [['','先不指定',window.r40data&&r40data.brainWhy?r40data.brainWhy():'']", 'S49');
// S50/S51(39ac5 12-17 r41;18992 9aa08c9ee9 personas 的 usual_brain):選了人格就預先勾它常用的那顆大腦(people 的 b,fresh 已經帶 brain:a.b),
//   格子和下拉都在那一顆旁邊標「常用」(四語走 r40data.tr,R22);usual_brain 是 null ⇒ 照舊「先不指定」、不標
js = once(js, "brain:()=>[a.brain,a.brain?brain(a.brain):'先不指定','']", "brain:()=>[a.brain,a.brain?brain(a.brain):'先不指定',a.brain&&a.brain===a.b?(window.r40data&&r40data.tr?r40data.tr('常用'):'常用'):'']", 'S50');
js = once(js, "...Object.entries(S.B).map(([k,n])=>[k,n,''])", "...Object.entries(S.B).map(([k,n])=>[k,n,a&&a.b&&k===a.b?(window.r40data&&r40data.tr?r40data.tr('常用'):'常用'):''])", 'S51');
// S52/S53(39ac5 12-17 r41,9ad07;R22):換語系 ⇒ 外框的 <html lang> 跟著換再重畫(lgHtml),對話框、流程框收 {lg} 自己換(r40-chat-data / r40-flow-data);
//   選的存 aibd 頁面設定 lang(r40data.langSave),不再寫 localStorage(開頁時讀一次舊的 aib.r40.lang,r40data 搬進 aibd 一次);開頁先套一次
js = once(js, "const lgKeep=()=>{try{localStorage.setItem('aib.r40.lang',JSON.stringify(LG))}catch(e){}}", "const lgKeep=()=>{if(window.r40data&&r40data.langSave)r40data.langSave(LG)}", 'S52');
js = once(js, "const lgSet=()=>{lgKeep();draw();lgSend()},lgSend=()=>CW?.f.contentWindow?.postMessage({lg:lgCur()},location.origin);", "const lgHtml=()=>{const c=String(lgCur()[0]);document.documentElement.lang=/^[a-z]{2,3}(-[A-Za-z]{2,4})?$/.test(c)?c:'zh-TW'},lgSet=()=>{lgKeep();lgHtml();draw();lgSend()},lgSend=()=>CW?.f.contentWindow?.postMessage({lg:lgCur()},location.origin);lgHtml();", 'S53');
// S54(b58db,合併時由 S52 改名 S54:39ac5 語系已用 S52/S53 12-17,9ad07 r41 空檔第 2 項):連點兩下頭像的設定窗,設定區加「算力來源」一格(r40-src.js row();點了開跟頭像左下小標同一個選來源的窗 ⇒ 同一支 act、同一個指紋規則;關掉回到設定窗)。r40-src 沒載好就不畫
js = once(js, "${['model','brain','role'].map(f=>fd(c,f)).join('')}</div>", "${['model','brain','role'].map(f=>fd(c,f)).join('')}${window.r40src&&r40src.row?r40src.row(o.code,panel):''}</div>", 'S54');
// S54b(b58db 12-17,Andy「AI 模型上方，應該要有個 AI 品牌…切換後要生物辨識」):設定窗多一格 AI 品牌，在模型上面
js = once(js, "${['model','brain','role'].map(f=>fd(c,f)).join('')}${window.r40src", "${['brand','model','brain','role'].map(f=>fd(c,f)).join('')}${window.r40src", 'S54b');
// S55(39ac5 r44,Andy 12-17 19:4x「這兩個的狀態要聯動,也要把他們在那個格子同步,但要注意效能」):
//  a 左欄每席的狀態字與點的顏色讀對話框的 window.__seatState(r40-aislots.js 每次排格算一次),不再去翻格子的 DOM(同一席出現在兩格時只抓到第一格、在自訂格的家裡寫成格名)
//  b 左欄不跟著每秒的鎖定倒數重算:對話框有變才送 'aib-rooms',那時才更新(只改有變的那幾個字)
js = once(js, "const b=CW?.f.contentDocument?.querySelector(`.rmb[data-rs=\"${o.code}\"]`)?.closest('.rmc');return b?[b.dataset.r,b.querySelector('h4').firstChild.textContent]:['idle','閒置中']};", "const w=CW?.f.contentWindow?.__seatState?.[o.code];return w?[w.r,w.t]:['idle','閒置中']};", 'S55a');
js = once(js, "location.origin);sdTick();lkMenu();", "location.origin);lkMenu();", 'S55b');
// S53h(b58db 12-17 r44,Andy 19:5x「左方的 AI 也應該把有在運作中的往上運動，但不要過度」):AI 分類那幾串(…#ai)釘住的照舊最上，再來運作中的(r40-heat.js 30 秒最多換一次的 __r40Heat),同一熱度照使用者拖的順序
js = once(js, "w.sort((a,b)=>SD.pin.has(b.k)-SD.pin.has(a.k)||(at.get(a.k)??1e4+a.i)-(at.get(b.k)??1e4+b.i));", "w.sort((a,b)=>SD.pin.has(b.k)-SD.pin.has(a.k)||(p.endsWith('#ai')&&window.__r40Heat?window.__r40Heat.has(b.k)-window.__r40Heat.has(a.k):0)||(at.get(a.k)??1e4+a.i)-(at.get(b.k)??1e4+b.i));", 'S53h');
// S56(39ac5 12-18,9ad07 r44 F1):左欄收合後重新整理，對話框量到預設的 354(data-st 的 --sw 要等下一輪才套)⇒ 量之前先把左欄寬度寫上去(跟 sdSize 同一個算法)
js = once(js, "const b=slot.getBoundingClientRect();Object.assign(h.style,", "const tk=$('.talk');if(tk)tk.style.setProperty('--sw',(SD.min?64:SD.w)+'px');const b=slot.getBoundingClientRect();Object.assign(h.style,", 'S56');
// S57 預覽 8 C6(b58db 12-18;aeb5c C5,9ad07):模型挑選窗「現在選的」那一格,席存完整 id(claude-haiku-5-5)、清單是別名(haiku)時也亮(照 r40data.sameVer)
js = once(js, "<button class=\"tile ${v===PK.v?'on':''}\"", "<button class=\"tile ${v===PK.v||(PK.f==='model'&&window.r40data&&r40data.sameVer&&v.split(':')[0]===String(PK.v).split(':')[0]&&r40data.sameVer(v.split(':')[0],v.slice(v.indexOf(':')+1),String(PK.v).slice(String(PK.v).indexOf(':')+1)))?'on':''}\"", 'S57');
// S58–S61 r46 每帳號模型清單(b58db 12-18;18992 DESIGN-model-rows-per-account r2,afb95 M3 / M4,9ad07):模型挑選窗的列改由 r40model.mRows 給
//   (這一席跑的帳號的清單;沒有 act / 沒記到帳號 ⇒ 照 MODELS);不能用的列灰、點不到、寫原因;沒記到帳號時上面寫一句實話
js = once(js, "...MODELS[b].map(([k,n])=>[b+':'+k,n,''])]}", "...MODELS[b]&&(window.r40model&&r40model.mRows?r40model.mRows(b,a&&a.brand===b?a.seat:'',MODELS[b]):MODELS[b].map(([k,n])=>[k,n,'',false])).map(([k,n,sm,off])=>[b+':'+k,n,sm,off?'不能用':''])]}", 'S58');
js = once(js, "String(PK.v).indexOf(':')+1)))?'on':''}\" data-pv=\"${esc(v)}\"", "String(PK.v).indexOf(':')+1)))?'on':''}${st==='不能用'?' off\" aria-disabled=\"true':''}\" data-pv=\"${esc(v)}\"", 'S59');
js = once(js, "if(window.r40brand)r40brand.ask(u,v);return}", "if(window.r40brand)r40brand.ask(u,v);return}if(PK&&PK.f==='model'&&[...document.querySelectorAll('#pop .tile.off')].some(t=>t.dataset.pv===v))return;", 'S60');
js = once(js, "`:''}<div class=\"tiles\">${L.map(([v", "`:''}${PK.f==='model'&&window.r40model&&r40model.mNote?(n=>n?`<p class=\"hint\">${esc(n)}</p>`:'')(r40model.mNote(PK.b,(who(PK.u)||{}).brand===PK.b?(who(PK.u)||{}).seat:'')):''}<div class=\"tiles\">${L.map(([v", 'S61');
// S62、S63 r47(b58db 12-19,DESIGN-r47-open-202 r2 第 8 項):完全權限每次開都要按指紋,這兩句原本寫「不用再按」
js = once(js, "改設定都<b>不用再按指紋</b>。</p>", "改設定都<b>不用再按指紋</b>。</p><p>開完全權限的席位,每次都要按指紋。</p>", 'S62');
js = once(js, "align-self:center\">已解鎖,不用再按指紋</span>", "align-self:center\">${L.some(a=>a.seat==='new'?S.mode==='dgrs':(a.s||[]).some(x=>x.id===a.seat&&x.mode==='dgrs'&&!x.on))?'完全權限的每一位都要按一次指紋':'已解鎖,不用再按指紋'}</span>", 'S63');
// S64 r47(b58db 12-19,DESIGN-r47-talk-perm-page r3 一之 2):AIB 標誌右邊留一個位子給「AI 互傳:全不設限」的標記(內容由 r40-raise.js 給;沒開著是空的)
js = once(js, "<header class=\"head\">${brandt()}<div class=\"tabs\"", "<header class=\"head\"><div class=\"hl\">${brandt()}${window.r40talk?r40talk.mark():''}</div><div class=\"tabs\"", 'S64');
// S65、S66 r47(aeb5c REVIEW-r47-talk-page-P1 M1):標記疊到分頁下面。標誌包進 .hl 後 topFit 找不到它;有標記就量標記的右緣,標記先退兩級 → 收外掛分頁 → 再退兩級(r40-raise.js fit)
js = once(js, "br=H?.querySelector(':scope>.brandt'),hr=H?.querySelector('.hr');", "mk=H?.querySelector('#r40tlk:not([hidden])'),bq=()=>mk&&mk.dataset.s!=='4'?mk:H?.querySelector('.brandt'),hr=H?.querySelector('.hr'),TF=k=>{if(mk)window.r40talk?.fit(mk,k)},wide=innerWidth>640;", 'S65');
js = once(js, "const over=()=>{const r=R.getBoundingClientRect();return !!(br&&r.left<br.getBoundingClientRect().right+12||hr&&r.right>hr.getBoundingClientRect().left-12)};if(!over())return;", "const over=()=>{const r=R.getBoundingClientRect(),br=bq();return !!(br&&r.left<br.getBoundingClientRect().right+12||hr&&r.right>hr.getBoundingClientRect().left-12||mk&&hr&&hr.getBoundingClientRect().right>H.getBoundingClientRect().right)};TF(0);for(let k=1;mk&&wide&&k<3&&over();k++)TF(k);if(!over())return;", 'S66');
js = once(js, "M.textContent='⋯ '+hid.length}\n if(!hid.length){M.hidden=true;return}", "M.textContent='⋯ '+hid.length}\n if(!hid.length)M.hidden=true;for(let k=3;mk&&wide&&k<5&&over();k++)TF(k);\n if(!hid.length)return;", 'S67');
// S68 r47(39ac5 12-19,DESIGN-page-timers r2 E 顆;afb95 L2):電腦睡醒時第一下滑鼠 / 按鍵可能比每秒那支先到,原本直接把「最後一次動」改成現在 ⇒ 睡了一小時也不鎖。
//   改成最先收到(window capture,排在外框別的監聽前面)、先算有沒有過期:過了就鎖並吃掉那一下(不會先按到後面的送出),沒過才更新時刻。
//   對話框、Ez2 主機、專案流程三個框由 r40-idle.js 叫同一支 window.r40idle(afb95 M1);只來 click 的(輔助工具)也算(L1);程式自己叫的不算(L2);
//   鎖上之後:那一次按住放開後跟著來的點擊(按多久都算;重新按下去就不算了)、按住不放的連續按鍵都吃掉(aeb5c L2:不然焦點在「解鎖」,等於自己打開)
js = once(js, "let S,last=Date.now();", "let S,last=Date.now();\nlet idEat=0;const idOver=()=>!!S&&S.v==='main'&&!S.locked&&Date.now()-last>=S.idle*1000+GRACE,idStop=e=>{if(e.cancelable)e.preventDefault();e.stopImmediatePropagation()},idHit=e=>{if(!S||e&&e.isTrusted===false)return;const k=e?e.type:'';if(k==='pointerup'||k==='pointercancel'){if(idEat===Infinity)idEat=Date.now()+700;return}if(k==='pointerdown')idEat=0;if(k==='click'&&Date.now()<idEat){idEat=0;return idStop(e)}if(S.locked&&k==='keydown'&&e.repeat)return idStop(e);if(S.locked)return;if(!idOver()){last=Date.now();return}lock();if(e){if(k==='pointerdown')idEat=Infinity;idStop(e)}};window.r40idle=idHit;\nfor(const k of ['pointermove','wheel','touchmove'])addEventListener(k,idHit,{passive:true,capture:true});for(const k of ['pointerdown','pointerup','pointercancel','keydown','click'])addEventListener(k,idHit,true);\ndocument.addEventListener('visibilitychange',()=>{if(!document.hidden&&idOver())lock()});", 'S68a');
js = once(js, "['pointermove','pointerdown','keydown','wheel','touchmove'].forEach(k=>addEventListener(k,()=>{if(!S.locked)last=Date.now()},{passive:true}));\n", '', 'S68b');
js = once(js, "if(e.data==='aib-busy'&&!S.locked)last=Date.now();", "if(e.data==='aib-busy')idHit();", 'S68c');
fs.mkdirSync(out, { recursive: true });
const shell = `${head.trim()}
<link rel="stylesheet" href="shell.css">
<link rel="stylesheet" href="brands.css">
<link rel="stylesheet" href="r40-extra.css">
<script src="../aib-page.js"></script>
<script src="r40-data.js" defer></script>
</head>
<body>
${body}
</body>
</html>
`;
// S57(39ac5 12-18 預覽 3,9ad07:Windows 實走右上角寫「這台 Mac」;r44 起就是這樣):示意稿用 #os 下拉決定 Mac / Windows,真的頁面沒人設它 ⇒ 永遠是 Mac。
//   真的頁面(有 AIB_PAGE)照瀏覽器判斷(AIB_PAGE.os():win / mac / 認不出來是 '');示意稿沒有 AIB_PAGE,照舊看 #os。認不出來寫「這台電腦」,不寫 Mac
{
  const nOs = js.split("$('#os').value").length - 1;
  if (nOs !== 4) { console.error('S57:#os 用到的地方是 ' + nOs + ' 個(預期 4)'); process.exit(1); }
  js = once(js, "${$('#os').value==='win'?'這台 Windows':'這台 Mac'}", "${osName()}", 'S57a');
  js = js.split("$('#os').value").join('osKind()');
  js = once(js, "const $=(s,r=document)=>r.querySelector(s),$$=(s,r=document)=>[...r.querySelectorAll(s)];\n", "const $=(s,r=document)=>r.querySelector(s),$$=(s,r=document)=>[...r.querySelectorAll(s)];\nconst osKind=()=>typeof AIB_PAGE==='object'&&AIB_PAGE&&typeof AIB_PAGE.os==='function'?AIB_PAGE.os():$('#os').value,osName=()=>{const k=osKind();return k==='win'?'這台 Windows':k==='mac'?'這台 Mac':'這台電腦'};\n", 'S57b');
}
fs.writeFileSync(path.join(out, 'shell.html'), shell);
fs.writeFileSync(path.join(out, 'shell.css'), css.trim() + '\n');
fs.writeFileSync(path.join(out, 'brands.css'), brands + '\n');
fs.writeFileSync(path.join(out, 'shell.js'), '// 由 apps/web/tools/r40-split.mjs 從 r40b 拆出來(外框 A 層);要改請改拆法或 r40b 原稿，不要手改這個檔\n' + js.trim() + '\n');
console.log(JSON.stringify({ out, shellJs: js.length, css: css.length, brands: brands.length, styleAttrs: nSt, lsKeys: [...keys], chatBytes: chat.length }));
if (process.env.R40_CHAT_OUT) fs.writeFileSync(process.env.R40_CHAT_OUT, JSON.parse(chat));
