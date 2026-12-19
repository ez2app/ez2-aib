// r40b 流程層(C 層，對話框裡的 .flw iframe)→ 產品的 r40/flow.html(39ac5 12-15 R40-0)
// 用法(倉根):node apps/web/tools/r40-flow.mjs <index-r40b.html> [輸出資料夾,預設 apps/web/dist/r40]
// r40b 把流程頁(9ad07 VIEW-ai-flow-plugin r33 經 merge40.py 併過)當字串塞在對話框 srcdoc 裡的 window.__FLOW;這裡解出來拆成檔。照搬，只換:
//   F1 行內 <style> → flow.css;選擇器 [style= → [data-st=
//   F2 第一段 <script>(就是 meet40.js,逐字相同才放行)→ <script src="meet40.js">
//   F2b meet40.js、flow.js 不放進 flow.html:r40-flow-data.js 讀完真資料才依序載入(flow.js 一載入就從 R 算樹與規章;aeb5c 12-15)
//   F3 第二段 <script> → flow.js;開頭的 const R={…}(12-14 那一刻的記錄快照，假資料)→ const R=r40flow.R(r40-flow-data.js)
//   F5 steps() 遇到沒有 st 的任務當成還沒走(R40-0 樹還沒接上)
//   F4 模板裡的 style="…" → data-st="…"(r40-st.js 套上)
//   F8 現在在哪一站照 waiting 的 at;「進行中」「正在試用」照真的狀態(9ad07 定 F5)
//   F7 沒有值不畫假的:「—」可按(data-todo)、預計沒有數字不算 NaN、時間紀錄的篩選鈕從真的席名來(b58db F1–F4;aeb5c)
//   F9 按 × 拿掉的預覽圖當場 revokeObjectURL(9ad07 12-15 記憶體)
//   F6 站數照真規章：十站、「Mac 測試全過」「6 位」「新版已裝」這些寫死的字改成由 R.cols / r40flow.si 算(9ad07 12-15;aeb5c)
import fs from 'node:fs';
import path from 'node:path';
import { pmLock } from './r40-pm.mjs';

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
// F6 站數照真規章(9ad07 12-15 定;aeb5c):r40b 寫死十站與「Mac / Windows / Linux / 你試過」那幾站。改成照 R.cols(這個專案那本規章的站)算，
//    站的角色由 r40-flow-data.js 的 r40flow.si 給(code 寫程式、s2 審成果、you 你審;沒有那一站 = -1,畫「—」)。每一處都要剛好一處。
{
  const F6 = [
    ['steps', 'a.length*10]', 'a.length*R.cols.length]'],
    ['mark', "+' / 10'", "+' / '+R.cols.length"],
    ['wrote', 'wrote=i=>full(i,2)', 'wrote=i=>full(i,r40flow.si.code)'],
    ['state2', 'a.every(x=>full(x,4))?2', 'a.every(x=>full(x,r40flow.si.s2))?2'],
    ['word2', "'Mac 測試過了'", "(R.cols[r40flow.si.s2]||'—')+' 過了'"],
    ['chip2', "'Mac 測過'", "(R.cols[r40flow.si.s2]||'—')+' 過了'"],
    ['sdn', "'右邊是 10 站走完幾站。只過 Mac 測試是 5 站,所以 50%;Windows、Linux、真的畫面、你試過都走完,才算做完。'", "'右邊是 '+R.cols.length+' 站走完幾站;'+(R.cols.join('、')||'—')+' 都走完,才算做完。'"],
    ['kpi', "[['走完',pct(T)+'%',I.length+' 個任務 × 10 站'],['經過時間',(R.gone/60).toFixed(1)+' 時','從你授權開始'],['程式寫完',c(wrote)+' / '+I.length,'一部分的不算'],['Mac 測試全過',c(i=>full(i,4))+' / '+I.length,'最近全過:'+(R.green||'還沒有')],['Win、Linux 實跑',c(i=>full(i,6)&&full(i,7))+' / '+I.length,'Windows 編譯過'],['你試過',c(i=>full(i,9))+' / '+I.length,'新版已裝,正在試']]",
      "[['走完',pct(T)+'%',I.length+' 個任務 × '+R.cols.length+' 站'],['經過時間','—','還沒接上'],['程式寫完',c(wrote)+' / '+I.length,'一部分的不算'],[(R.cols[r40flow.si.s2]||'—')+' 全過',r40flow.si.s2>=0?c(i=>full(i,r40flow.si.s2))+' / '+I.length:'—',r40flow.si.s2>=0?'':'這套規章沒有這一站'],['Win、Linux 實跑','—','還沒接上'],[R.cols[r40flow.si.you]||'你審',r40flow.si.you>=0?c(i=>full(i,r40flow.si.you))+' / '+I.length:'—',r40flow.si.you>=0?'':'這套規章沒有你審這一站']]"],
    // 39ac5 12-15(9ad07):細部狀態的副標照真規章的站數
    ['detail-sub', "'十站走到哪,照記錄'", "R.cols.length+' 站走到哪,照記錄'"],
    ['team', "'6 位'", "(R.team.length?R.team.reduce((a,t)=>a+t[1].split('、').length,0)+' 位':'—')"],
    ['do', "DO=['寫做法','審做法','寫程式','審程式','用 Mac 測試','故意弄壞來試','用 Windows 測試','用 Linux 測試','看真的畫面','等你試']", 'DO=R.cols.slice()'],
  ];
  for (const [k, a, b] of F6) { if (js.split(a).length !== 2) die('F6 ' + k + ':不是剛好一處'); js = js.replace(a, () => b); }
  if (/[^.\w]10 站|十站走到哪|Mac 測試全過|新版已裝/.test(js)) die('F6:還有寫死十站的字');
}
// F7 沒有值不畫假的(b58db REVIEW-r40flow F1–F4;aeb5c):
//    el() 收得下元素(r40flow.dash(key) 回一個 data-todo 的「—」,按了跳「還沒接上」);後端沒有的格子改用它;
//    預計 / 經過沒有數字時畫「—」,不算 NaN;時間紀錄的篩選鈕從真的席名來，沒有就不畫;r40b 的五個席碼顏色 / 分工拿掉。
{
  const num = '(v=>typeof v==="number"&&isFinite(v))';
  const F7 = [
    ['el', "el=(t,c,x)=>{const e=document.createElement(t);if(c)e.className=c;if(x!==undefined)e.textContent=x;return e}", "el=(t,c,x)=>{const e=document.createElement(t);if(c)e.className=c;if(x!==undefined){if(x&&x.nodeType)e.append(x);else e.textContent=x}return e}"],
    ['kpi-gone', "['經過時間','—','還沒接上']", "['經過時間',r40flow.dash('flow.gone'),'還沒接上']"],
    ['kpi-os', "['Win、Linux 實跑','—','還沒接上']", "['Win、Linux 實跑',r40flow.dash('flow.tests'),'還沒接上']"],
    ['tests', "'最近:'+R.tests.filter(t=>t[3]<2).slice(-1).map(t=>t[0]+' '+['要改','全過'][t[3]])+',排隊 '+R.tests.filter(t=>t[3]===2).length+' 個'", "(R.tests.length?'最近:'+R.tests.filter(t=>t[3]<2).slice(-1).map(t=>t[0]+' '+['要改','全過'][t[3]])+',排隊 '+R.tests.filter(t=>t[3]===2).length+' 個':r40flow.dash('flow.tests'))"],
    ['git', "'從 '+R.first+' 起 '+R.ncom+' 次,都在本機,還沒推到 GitHub'", "(R.ncom?'從 '+R.first+' 起 '+R.ncom+' 次,都在本機,還沒推到 GitHub':r40flow.dash('flow.git'))"],
    ['eta-mx', 'Math.max(...R.eta.flatMap(e=>[e[2],e[3]]),1)', `Math.max(...R.eta.flatMap(e=>[e[2],e[3]]).filter(${num}),1)`],
    ['eta-tot', 'const tot=R.eta.reduce((a,e)=>a+e[2],0)', `const tot=R.eta.reduce((a,e)=>a+(${num}(e[2])?e[2]:0),0)`],
    ['eta-sum', "'預計一共 '+hm(tot)", `'預計一共 '+(R.eta.some(e=>${num}(e[2]))?hm(tot):'—')`],
    ['eta-w', "i.style.width=e[3]/mx*100+'%'", `i.style.width=(${num}(e[3])?e[3]:0)/mx*100+'%'`],
    ['eta-l', "u.style.left='calc('+e[2]/mx*100+'% - 2px)'", `u.style.left='calc('+(${num}(e[2])?e[2]:0)/mx*100+'% - 2px)'`],
    ['eta-est', "el('span','r dim',hm(e[2]))", `el('span','r dim',${num}(e[2])?hm(e[2]):'—')`],
    ['eta-took', "e[3]?hm(e[3]):'—'", `${num}(e[3])&&e[3]?hm(e[3]):'—'`],
    ['who', "const W=['','Andy','18992','aeb5c','afb95','001c4']", "const W=['',...new Set(R.seats.map(s=>s[0]).filter(Boolean))]"],
    ['who-none', "for(const w of W){const c=el('button','',w||'全部')", "for(const w of (W.length>1?W:[])){const c=el('button','',w||'全部')"],
    ['sc', "const SC={'9ad07':'#338ced','18992':'#e76624','aeb5c':'#00a888','afb95':'#d28e05','001c4':'#e24d8b'},DOES={'9ad07':'寫做法、程式','18992':'審架構','aeb5c':'驗收','afb95':'審安全','001c4':'編譯、測試'},", 'const SC={},DOES={},'],
  ];
  for (const [k, a, b] of F7) { if (js.split(a).length !== 2) die('F7 ' + k + ':不是剛好一處'); js = js.replace(a, () => b); }
  if (/'Andy','18992'|'9ad07':'#338ced'/.test(js)) die('F7:r40b 的席名還在');
}
// F8 現在在哪一站照後端算(9ad07 定 F5;b58db REVIEW-r40flow):r40flow.stage = waiting 的 at(沒有才看 station_now)對到六站(算不出來 = -1,六站都不標);
//    前面的站只有真的走過(waiting.walked)才標走過;「進行中」只在開發那一站時寫，「正在試用」只在真的有項目做完(tree progress.done > 0)時寫。不畫假的狀態。
{
  const F8 = [
    ['nav', 's=demo?demo.s:!cur?4:leaves(cur).every(x=>state(x)===3)?5:4', 's=demo?demo.s:!cur?r40flow.stage:leaves(cur).every(x=>state(x)===3)?5:r40flow.stage'],
    ['sub', "'進行中','正在試用']", "r40flow.stage===4?'進行中':'',r40flow.anyDone?'正在試用':'']"],
    ['past', "b=el('button',(k<s||end?'past':k===s?'cur':'')", "b=el('button',((demo?k<s:k<s&&r40flow.walked.includes(k))||end?'past':k===s?'cur':'')"],
  ];
  for (const [k, a, b] of F8) { if (js.split(a).length !== 2) die('F8 ' + k + ':不是剛好一處'); js = js.replace(a, () => b); }
}
// F9(9ad07 12-15 記憶體;合併時 F8 已被 b58db 的「現在在哪一站」用掉，改名 F9):貼上 / 選的圖用 createObjectURL 預覽;按 × 拿掉的那張沒送出、以後不會再用 ⇒ 當場 revoke。
//    送出的那幾張還掛在對話記錄上(attV 用 x.u 畫),不收
{
  const a = "q.onclick=()=>{F.splice(k,1);show()}";
  if (js.split(a).length !== 2) die('F9:拿掉圖那一處不是剛好一處');
  js = js.replace(a, () => "q.onclick=()=>{if(x.u)URL.revokeObjectURL(x.u);F.splice(k,1);show()}");
  if (js.split('URL.createObjectURL(').length !== 2 || js.split('URL.revokeObjectURL(').length !== 2) die('F9:createObjectURL / revokeObjectURL 不是各一處');
}
// F10(39ac5 12-17,9ad07 r41 #10B;aeb5c M1「專案無法運作」):簡易流程的「討論 → 同意,存成草稿」接真的 aibd(r40-flow-talk.js 的 r40talk)。
//    畫面照設計稿不改;接上的兩站拿掉「示範」字、不再放寫死的 AI 回話與預填的示範句;拆解以後四站按了照實說「還沒接上」。
//    沒有 r40talk(沒有憑證)就照原本的示範。每一處都要剛好一處。
{
  const F10 = [
    ['play', "demo=begin(t);DISC.unshift(demo);OPEN.delete('');tell(t,F)}", "demo=begin(t);DISC.unshift(demo);OPEN.delete('');if(window.r40talk)return r40talk.start(demo,t);tell(t,F)}"],
    ['tell', 'function tell(t,F=[]){const D=demo.d,', 'function tell(t,F=[]){if(demo.real)return r40talk.tell(demo,t);const D=demo.d,'],
    ['toDraft', 'function toDraft(){const D=demo.d,', "function toDraft(){if(demo.real)return r40talk.toDraft(demo,put('draft',1));const D=demo.d,"],
    ['draftV', 'function draftV(ro){const D=demo.d;if(ro)return[lockNote(1),card(rows(D.draft))];',
      "function draftV(ro){const D=demo.d;if(demo.real)return[card(one(r40talk.tr('草稿第 {v} 版',{v:D.ver})+r40talk.tr(demo.dr&&demo.dr.locked?',已存好':',還沒確認')),...(D.draft?[rows(D.draft)]:[])),card(acts(btn(r40talk.tr('同意開始'),()=>{demo.err=r40talk.tr(r40talk.TODO_SAY);draw(1)},1),btn2(r40talk.tr('回去再討論'),()=>{put('talk',0)()})),el('p','shint',r40talk.tr('存好的草稿不能直接改;要改就回去再討論,再存一版。')))];if(ro)return[lockNote(1),card(rows(D.draft))];"],
    ['head', "h.append(b,el('b','',d.d.name),el('span','sdemo','示範:只換畫面,不會真的做'));const o=[h];",
      "h.append(b,el('b','',d.d.name),...(d.real?[]:[el('span','sdemo','示範:只換畫面,不會真的做')]));const o=[h];if(d.real&&(d.wait||d.err))o.push(el('p','shint'+(d.err?' bad':''),d.wait||d.err));"],
    ['prefill-talk', 'if(n===1&&!D.r0&&!D.own)f.querySelector', 'if(n===1&&!D.r0&&!D.own&&!demo.real)f.querySelector'],
    ['meet', ',meetAsk(D)))}return o}', ',...(demo.real?[]:[meetAsk(D)])))}return o}'],
    // 真的 AI 不一定馬上回:等的時候照樣能再說(示範是等 0.9 秒的假回話才給打字)
    ['wait-hint', "if(wait&&!ro)w.append(el('p','shint','AI 正在想'));", "if(wait&&!ro)w.append(el('p','shint',demo.real?r40talk.tr('等 AI 回話;想補充可以直接再說'):'AI 正在想'));"],
    ['wait-say', 'if(!wait){const n=mine(D)', 'if(!wait||demo.real){const n=mine(D)'],
    // R22(39ac5 12-17):真的討論裡「你」照語言換(資料裡留 '你',flow.js 拿它認自己說的)
    ['me-name', "el('small','',a+' · '+h)", "el('small','',(demo.real&&a==='你'?r40talk.tr('你'):a)+' · '+h)"],
    ['prefill-new', "f.querySelector('input:not([type=file])').value='做一個 hello 小程式,要有測試';", "f.querySelector('input:not([type=file])').value=window.r40talk?'':'做一個 hello 小程式,要有測試';"],
  ];
  for (const [k, a, b] of F10) { if (js.split(a).length !== 2) die('F10 ' + k + ':不是剛好一處'); js = js.replace(a, () => b); }
}
// F1、F4
css = css.replace(/\[style="/g, '[data-st="');
const nSt = (js.match(/\sstyle=\\?"/g) || []).length;
js = js.replace(/(\s)style=(\\?)"/g, '$1data-st=$2"');
if (/\sstyle=\\?"/.test(js) || /createElement\('style'\)/.test(js) || /\bsrcdoc\b/.test(js)) die('F4:還有行內 style / srcdoc');

// F8(39ac5 12-18,r46 字的大小):流程頁也載 r40-look.js(這一頁只套字的大小,顏色還沒進流程頁)
// F7(afb95 M1 / M2):送收都只認同源;流程頁只收外框(parent)的
js = pmLock(js, 'flow.js', (m) => die('F7 ' + m), { parentOnly: true }).s;
fs.mkdirSync(out, { recursive: true });
fs.writeFileSync(path.join(out, 'flow.css'), '/* 由 apps/web/tools/r40-flow.mjs 從 r40b 的流程頁搬過來 */\n' + css.trim() + '\n');
fs.writeFileSync(path.join(out, 'flow.js'), '// 由 apps/web/tools/r40-flow.mjs 從 r40b 的流程頁搬過來;要改請改 r40b 原稿或搬法，不要手改這個檔\n' + js.trim() + '\n');
fs.writeFileSync(path.join(out, 'flow.html'), `${head.trim().replace('<html lang="zh-TW">', '<html lang="zh-TW" data-frame="r40">')}
<meta name="referrer" content="no-referrer">
<link rel="stylesheet" href="flow.css">
<link rel="stylesheet" href="r40-extra.css">
<script src="../aib-page.js"></script>
<script src="r40-idle.js"></script>
<script src="r40-st.js"></script>
<script src="r40-flow-core.js"></script>
<script src="r40-flow-data.js"></script>
<script src="r40-look.js" defer></script>
${markup}
</html>
`);
console.log(JSON.stringify({ out, flow: flow.length, css: css.length, js: js.length, styleAttrs: nSt }));
