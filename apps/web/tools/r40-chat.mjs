// r40b 對話層(B 層)→ 產品的 r40/chat.html(39ac5 12-15 R40-0;DESIGN-r40b-port-39ac5-1215 §3、9ad07「對話層用現在的 ws.js 加 frame 旗標」)
// 用法(倉根):node apps/web/tools/r40-chat.mjs <src-r40b 資料夾> <輸入檔資料夾(chat-post.js、chat-gauge13.js、mg29/)> [輸出資料夾,預設 apps/web/dist/r40]
// r40b 的 build40.mjs 把下面這些檔拼成一個 srcdoc;這裡改成一個個獨立檔，由 chat.html 用 <script src> 載入(CSP script-src 'self')。
// 檔案內容照搬，只換這幾點(每一點都要剛好對到，不然就停):
//   C1 ws.js / ws.css / usercss.js:不拷貝，直接用產品現在的 ../ws.js(<html data-frame="r40"> 讓它畫舊版面)
//   C2 chat-pre40.js(假 aibd,換掉 window.fetch)、chat-demo40.js(示範對話):不搬
//   C3 css 三份(chat-css40、meet40、mg29/chat)併成 chat.css;選擇器 [style= → [data-st=
//   C4 模板裡的 style="…" → data-st="…"(r40-st.js 用 CSSOM 套上)
//   C5 localStorage 'aib.X' → 'aib.r40.X'(和外框同一套鍵)
//   C6 mg29/chat.js 的流程框 srcdoc=window.__FLOW → src="flow.html"
//   C7 品牌圖 __BRANDS:建置時從產品 ws.js 的 RELOG_LOGO 算出來，寫成 chat-brands.js
//   C9 群組品牌小標的 JS <style> → chat-brands.css
//   C10 r40b 的假席 id 就是五碼，真席是 seat_ + 16 碼(五碼是前五碼):分隔室用五碼對席(不然「AI 在做什麼」一直 0 位)、名牌小字只顯示五碼(b58db G6)
//   C11 / C12 不 @ 也說「會送給全部 N 位」;@ 對不上在場的席 ⇒ 擋下來、字留著、提示列說為什麼(9ad07 M2;__noAt / __atBad / __wsSay 在 r40-chat-data.js、ws.js)
//   C14 群組泡泡內文 E(t) → (window.__aibMd||E)(t):產品 ws.js 的 markdown 顯示(先跳脫再轉)
//   C8 曲線(chat-gauge13)沒有序列時每一格都當「讀不到」(r40b 自己的規則：讀不到的不佔位)
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { pmLock } from './r40-pm.mjs';

const [R, IN, outArg] = process.argv.slice(2);
if (!R || !IN) { console.error('用法:node apps/web/tools/r40-chat.mjs <src-r40b> <輸入檔資料夾> [輸出資料夾]'); process.exit(2); }
const out = outArg || 'apps/web/dist/r40';
const rd = (f) => fs.readFileSync(f, 'utf8');
const die = (m) => { console.error(m); process.exit(1); };
const once = (s, a, b, why) => { const n = s.split(a).length - 1; if (n !== 1) die(`${why}:應該剛好 1 處，找到 ${n} 處`); return s.replace(a, () => b); };
const KEYS = ['dlg', 'grp.auto', 'grp.fold', 'lang', 'rooms', 'rooms.size', 'sd', 'side.off', 'gauge'];
const keyed = (s) => s.replace(/localStorage\.(getItem|setItem|removeItem)\('aib\.([a-z.]+)'/g, (m, f, k) => (KEYS.includes(k) ? `localStorage.${f}('aib.r40.${k}'` : m));
const st = (s, why) => {
  const t = s.replace(/(\s)style=(\\?)"/g, '$1data-st=$2"');
  if (/\sstyle=\\?"/.test(t)) die(why + ':還有 style=');
  return t;
};
const HEAD = (f) => `// 由 apps/web/tools/r40-chat.mjs 從 r40b 搬過來(${f});要改請改 r40b 原稿或搬法，不要手改這個檔\n`;

// C3
let css = [rd(path.join(R, 'chat-css40.css')), rd(path.join(R, 'meet40.css')), rd(path.join(IN, 'mg29/chat.css'))].join('\n');
css = css.replace(/\[style="/g, '[data-st="');
// C48(Andy 12-18 預覽 6 退件 B「在共用對話應該特別看得出在共用對話」,9ad07 定只動 chat.css;b58db):
//   共同對話時(框的名牌沒有 .one = 不是單席)輸入框加重點色框,框上方一行字照實際行為寫:房裡的 AI 都看得到;沒 @ 叫全部回、有 @ 只叫 @ 到的回(C11 / C12)。
//   afb95 REVIEW-r45pv7 M1:舊字「有 @ 只送給 @ 到的」不是實話(有 @ 那句別的 AI 一樣讀得到,只是不叫醒)⇒「都看得到」排在 @ 那段前面,窄視窗被 ellipsis 裁也先裁 @ 那段
//   框用 --gold(奶油、自訂底色時 r40-look.js 算過對比),字用 --text(深 / 淺 / 奶油都讀得到);四語照 <html lang>
{
  const SH = '.box.ctr:has(>.frh:not(.one))>.send';
  const W = [['', '共同對話 · 房裡的 AI 都看得到 · 沒有 @ 叫全部回、有 @ 只叫 @ 到的回'], ['en', 'Group chat · every AI here can read it · no @ asks all to reply; with @ only those you @'], ['ja', '共同チャット · ここの AI は全員読めます · @ なしは全員に返信を頼み、@ ありは @ した AI だけに'], ['ko', '공동 대화 · 여기 AI 모두 읽을 수 있음 · @ 없으면 모두에게 답을 요청, @ 하면 @ 한 AI에게만']];
  css += `\n${SH}{margin-top:24px;outline:2px solid var(--gold);outline-offset:4px;border-radius:12px}`
    + `\n${SH}::before{position:absolute;left:0;bottom:100%;margin-bottom:7px;font-size:12px;line-height:1.3;font-weight:600;color:var(--text);pointer-events:none;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;max-width:100%}`
    + W.map(([l, t]) => `\n${l ? `:root:lang(${l}) ` : ''}${SH}::before{content:"● ${t}"}`).join('') + '\n';
  // aeb5c VERIFY-r45-pv7 L1(9ad07 r46 第 7 顆;afb95 核過短句):<=800px 長句尾巴被省略號吃 ⇒ 換短句,仍單行(那行絕對定位貼在框上方,兩行會蓋到上一則);
  //   「都看得到 / can read」那段仍在 @ 段前:最窄也只會吃到 @ 那段的尾巴
  const WS = [['', '共同對話 · AI 都看得到 · 沒 @ 叫全部回、有 @ 只叫到的'], ['en', 'Group chat · every AI can read · no @ asks all; @ asks only them'], ['ja', '共同チャット · 全 AI が読めます · @ なしは全員、@ ありはその AI だけ'], ['ko', '공동 대화 · 모든 AI가 읽음 · @ 없으면 모두, @ 하면 그 AI만']];
  css += '@media (max-width:800px){' + WS.map(([l, t]) => `${l ? `:root:lang(${l}) ` : ''}${SH}::before{content:"● ${t}"}`).join('') + '}\n';
}
// C26(Andy 12-15 親口,9ad07 轉;這一條刻意偏離 r40b):「AI 在做什麼」小要更小、大要更大,中不動(小 24 → 18 px、大 38 → 52 px)。
//   頭像格 .rmo 是之後放人偶的容器:三個尺寸變數 --rm-d-s / -m / -l、比例 --rm-ar(寬 / 高,預設 1;人偶可設 3/4)、圓角 --rm-r(預設圓);
//   狀態 class 掛在容器上(st-you / st-work / st-wait / st-idle / st-err,JS 那半在 chat-room40 的 C26b);st-wait 樣式先跟 st-idle 同
css = once(css, '.rm{order:9;display:flex;', '.rm{--rm-d-s:18px;--rm-d-m:31px;--rm-d-l:52px;--rm-ar:1;--rm-r:50%;order:9;display:flex;', 'C26a');
css = once(css, '.rm .rmo,.rm .rmo.lg.big{position:relative;width:var(--d)!important;height:var(--d)!important;min-width:0;border-radius:50%;', '.rm .rmo,.rm .rmo.lg.big{position:relative;width:var(--d)!important;height:auto!important;aspect-ratio:var(--rm-ar);min-width:0;border-radius:var(--rm-r);', 'C26c');
css = once(css, '.rm.z-s{--d:24px;--w:44px;--i:14px;--t:11.5px}', '.rm.z-s{--d:var(--rm-d-s);--w:36px;--i:11px;--t:10.5px}', 'C26d');
css = once(css, '.rm.z-m{--d:31px;--w:48px;--i:18px;--t:12px}', '.rm.z-m{--d:var(--rm-d-m);--w:48px;--i:18px;--t:12px}', 'C26e');
css = once(css, '.rm.z-l{--d:38px;--w:52px;--i:22px;--t:12.5px}', '.rm.z-l{--d:var(--rm-d-l);--w:68px;--i:30px;--t:13.5px}', 'C26f');
css = once(css, '.rmc.k-idle .rmo{opacity:.6}', '.rm .rmo.st-idle,.rm .rmo.st-wait{opacity:.6}', 'C26g');
// 照 build40 的順序(chat-pre40 / chat-demo40 不搬)
const JS = [
  ['chat-post.js', path.join(IN, 'chat-post.js')],
  ['meet40.js', path.join(R, 'meet40.js')],
  ['chat-group40.js', path.join(R, 'chat-group40.js')],
  ['chat-room40.js', path.join(R, 'chat-room40.js')],
  ['chat-frame40.js', path.join(R, 'chat-frame40.js')],
  ['chat-gauge13.js', path.join(IN, 'chat-gauge13.js')],
  ['chat-lock40.js', path.join(R, 'chat-lock40.js')],
  ['chat-flow.js', path.join(IN, 'mg29/chat.js')],
];
fs.mkdirSync(out, { recursive: true });
const made = {};
for (const [name, f] of JS) {
  let s = keyed(st(rd(f), name));
  if (name === 'chat-room40.js') s = once(s, "src[i.dataset.pph.replace(/^seat_/,'')]=w", "src[i.dataset.pph.replace(/^seat_/,'').slice(0,5)]=w", 'C10a');
  // C14 群組泡泡的內文走產品 ws.js 的 markdown 顯示(window.__aibMd:先整段跳脫再轉;沒有就照舊 E)(18992 12-15)
  if (name === 'chat-group40.js') s = once(s, "const body=(t)=>{let h=E(t).replace(ALLG,", "const body=(t)=>{let h=(window.__aibMd||E)(t).replace(ALLG,", 'C14');
  // C19(9ad07 12-15 page-perf):分隔室的簽章不放 ws.js 頭像的 HTML 長度(title 帶時間,一直在變 ⇒ 每 400ms 整塊重建);
  // 改放 [席、房間、頭像的 class(狀態環、品牌、危險)、進度值]:長相真的變了才重建
  if (name === 'chat-room40.js') s = once(s, "src[s.id].innerHTML.length,", "src[s.id].querySelector('.lg')?.className||'',", 'C19');
  // C20(page-perf 實測:d5d0 對話框 34 秒裡 .rm 有 13932 次 mutation,全是 title 每 400ms 重設同一個值):字一樣就不寫
  if (name === 'chat-room40.js') s = once(s, "for(const b of box.querySelectorAll('[data-rs]'))b.title=tip(b.dataset.rs);return}", "for(const b of box.querySelectorAll('[data-rs]')){const t=tip(b.dataset.rs);if(b.title!==t)b.title=t}return}", 'C20');
  // C22(9ad07 12-15,Andy):對話框裡點 AI 頭像要跟下方「AI 在做什麼」那排完全一樣 ⇒ 那排的處理抽成 seatTap(單擊開個別對話、400ms 內再點一下看數據與設定),
  // 提示字 tip 也給出去;chat-group40 的頭像(C23)直接叫這兩個,不另寫一份
  if (name === 'chat-room40.js') s = once(s, "const b=t.closest('[data-rs]');if(b){const id=b.dataset.rs,c=Date.now(),two=tap.id===id&&c-tap.at<400;tap=two?{}:{id,at:c};window.__dlg.go(id);if(two)parent.postMessage({panel:id},'*')}});",
    "const b=t.closest('[data-rs]');if(b)seatTap(b.dataset.rs)});\nfunction seatTap(id){const c=Date.now(),two=tap.id===id&&c-tap.at<400;tap=two?{}:{id,at:c};window.__dlg.go(id);if(two)parent.postMessage({panel:id},'*')}\nwindow.__seatTap=seatTap;window.__seatTip=(id)=>SE.some((x)=>x.id===id)?tip(id):'';", 'C22');
  // C22b:頭像提示字跟著狀態變(同 C20:字一樣就不寫)
  if (name === 'chat-room40.js') s = once(s, "{const t=tip(b.dataset.rs);if(b.title!==t)b.title=t}return}", "{const t=tip(b.dataset.rs);if(b.title!==t)b.title=t}for(const a of document.querySelectorAll('.gz-ab[data-gzgo][title]')){const t=window.__seatTip(a.dataset.gzgo);if(t&&a.title!==t){a.title=t;a.setAttribute('aria-label',t)}}return}", 'C22b');
  // C25(Andy 12-15 實測 r40r:單擊頭像 / 左欄 AI 沒進個人對話,雙擊的設定沒有「權限」):r40b 假 ws.js 的席按鈕是 seat_<五碼>,
  // 真的 ws.js 是完整 seat_id(seat_ + 16 碼)⇒ go() 找不到按鈕就 return。改成用開頭比(五碼是 seat_id 的頭五碼)
  // C26b(Andy 12-15,見上面 C26):頭像格掛狀態 class;內容先問 window.__rmFace(席, 間)(之後的人偶),沒有就照 r40b 放頭像
  if (name === 'chat-room40.js') s = once(s, "const i=document.createElement('span');i.className='rmo '+lg.className;i.innerHTML=lg.innerHTML;", "const i=document.createElement('span');i.className='rmo st-'+({you:'you',idle:'idle',wait:'wait',err:'err'}[r]||'work')+' '+lg.className;i.innerHTML=(window.__rmFace&&window.__rmFace(s.id,r))||lg.innerHTML;", 'C26b');
  // C32(39ac5 12-16,9ad07 DESIGN-r40-ai-slots,Andy 01:4x / 01:5x 同意):「AI 在做什麼」自訂格子。格子、家、3 秒門檻、影子、圖示都在 r40-aislots.js(不是產生檔);
  //   這裡只在四個地方接它:分格(有家的席給它當下的狀態,沒家的照原本慢慢搬的結果)、重畫判斷、畫格(自訂格 + 「新增格子」)、畫完(影子 / 圖示 / 拖曳)。
  //   沒有 r40-aislots.js(window.__r40AiSlots 不在)⇒ 每一處都照原本的八個狀態格
  if (name === 'chat-room40.js') {
    s = once(s, "L.forEach((s,i)=>{const k=settle(s,i);(by[k]=by[k]||[]).push(s)})", "const SL=window.__r40AiSlots&&window.__r40AiSlots.view?window.__r40AiSlots:null;L.forEach((s,i)=>{const k=settle(s,i);if(SL)SL.feed(s.id,SL.homed(s.id)?want(s,i)[0]:k);else(by[k]=by[k]||[]).push(s)});const SV=SL?SL.view(L.map((s)=>s.id)):null;if(SV)for(const r of Object.keys(SV.cells))by[r]=SV.cells[r].seats.map((id)=>L.find((s)=>s.id===id)).filter(Boolean)", 'C32a');
    s = once(s, "const k=JSON.stringify([open,size,", "const k=JSON.stringify([open,size,SV?SL.sig(SV):0,", 'C32b');
    s = once(s, "live=R.filter(([r])=>by[r])", "live=SV?SV.order.map((r)=>[r,SL.name(r)]):R.filter(([r])=>by[r])", 'C32c');
    s = once(s, '${live.map(([r,n])=>`<div class="rmc k-${r}" data-r="${r}"><h4>${n}<b>${by[r].length}</b></h4><div class="rmi" data-in="${r}"></div></div>`).join(\'\')}<button class="rma"', '${live.map(([r,n])=>SV?SL.cell(r,n,SV):`<div class="rmc k-${r}" data-r="${r}"><h4>${n}<b>${by[r].length}</b></h4><div class="rmi" data-in="${r}"></div></div>`).join(\'\')}${SV?SL.addH():\'\'}<button class="rma"', 'C32d');
    s = once(s, '<button class="rml" data-rmt aria-label="展開 ${L.length} 位 AI">${live.map(', '<button class="rml" data-rmt aria-label="展開 ${L.length} 位 AI">${live.filter(([r])=>by[r]&&by[r].length).map(', 'C32e');
    s = once(s, "if(keep){const e=keep.rs?", "if(SV&&open)SL.decorate(box,SV);if(keep){const e=keep.rs?", 'C32f');
    s = once(s, "[r]||'work')+' '+lg.className;i.innerHTML=(window.__rmFace&&window.__rmFace(s.id,r))", "[SV?SL.st(s.id,r):r]||'work')+' '+lg.className;i.innerHTML=(window.__rmFace&&window.__rmFace(s.id,SV?SL.st(s.id,r):r))", 'C32g');
  }
  if (name === 'chat-frame40.js') s = once(s, '`.pp [data-openseat="seat_${id}"]`', '`.pp [data-openseat^="seat_${id}"]`', 'C25');
  // C30(b58db 12-16,9ad07 排程「對話框裡頭像上的卡住提醒」;r40w 真後端實看:左欄亮、這排沒有位子):「AI 在做什麼」每一格也接外掛角標
  //   位子放在按鈕上(不放頭像格:等別席 / 閒置中那格半透明,角標會跟著變淡);有沒有亮、亮什麼照外框 r40badge,之後只改這一小格
  if (name === 'chat-room40.js') s = once(s, "c.textContent=s.id;b.append(i,c);", "c.textContent=s.id;b.append(i,c);{const g=window.parent.r40badge&&window.parent.r40badge.html(s.id);if(g)b.insertAdjacentHTML('beforeend',g)}", 'C30');
  // C40(b58db 12-16,9ad07 r41 第 1 項;Andy 截圖:深底上名字只差一點點):每一席的顏色改由 r40-chat-data.js 的 r40color(seat_id 固定雜湊 → 12 色盤 --sc0…11,深 / 淺兩套)給;
  //   名字、頭像環(--c)、泡泡左邊 3px 線、收起的一行的名字、「AI 在做什麼」那排的五碼用同一色。你(andy)照舊金色,AIB 系統用 --dim;沒有 r40color 才照 r40b 的 COL
  if (name === 'chat-group40.js') {
    s = once(s, "const col=(id)=>id==='andy'?'#e8b83a':COL[Math.max(0,ix(id))%COL.length];", "const col=(id)=>id==='andy'?'#e8b83a':id==='system'?'var(--dim)':(window.r40color&&window.r40color.css(id))||COL[Math.max(0,ix(id))%COL.length];", 'C40a');
    s = once(s, '<div class="gz-b" title="點一下收成一行">', '<div class="gz-b${me?\'\':\' sc\'}"${me?\'\':` data-st="--c:${col(id)}"`} title="點一下收成一行">', 'C40b');
    s = once(s, "${av(id,'s')}<b>${E(name(id))}</b>", "${av(id,'s')}<b data-st=\"--c:${col(id)}\">${E(name(id))}</b>", 'C40c');
  }
  if (name === 'chat-room40.js') {
    s = once(s, "c.textContent=s.id;b.append(i,c);", "c.textContent=s.id;{const v=window.r40color&&window.r40color.css(s.id);if(v){c.className='sc';c.style.setProperty('--c',v)}}b.append(i,c);", 'C40d');
    // C41(9ad07 r41 第 2 項):連點兩下 AI 頭像 = 開那一席自己的設定窗(數據 / AI 模型 / 權限;外框 shell.js 的 {panel} → panel(),39ac5 的窗)。
    //   原本第一下就開個別對話:對話框的頭像跟著整個換掉,第二下點不到。改成第一下先等 250ms(一次性的 setTimeout,第二下清掉;不是一直在跑的計時器),
    //   250ms 內第二下 ⇒ 只開設定窗、不開對話;沒有第二下 ⇒ 開個別對話。鍵盤:Enter = 開對話(按鈕本來就會),Shift+Enter = 開設定窗。下方那排與對話框頭像共用
    s = once(s, "function seatTap(id){const c=Date.now(),two=tap.id===id&&c-tap.at<400;tap=two?{}:{id,at:c};window.__dlg.go(id);if(two)parent.postMessage({panel:id},'*')}",
      "function seatTap(id){if(tap.t&&tap.id===id){clearTimeout(tap.t);tap={};parent.postMessage({panel:id},location.origin);return}clearTimeout(tap.t);tap={id,t:setTimeout(()=>{tap={};window.__dlg.go(id)},250)}}\ndocument.addEventListener('keydown',(e)=>{if(e.key!=='Enter'||!e.shiftKey||e.isComposing)return;const b=e.target&&e.target.closest&&e.target.closest('[data-rs],.gz-ab[data-gzgo]');if(!b||b.disabled)return;e.preventDefault();e.stopPropagation();parent.postMessage({panel:b.dataset.rs||b.dataset.gzgo},location.origin)},true);", 'C41a');
    s = once(s, '點一下開個別對話,連點兩下看數據與設定', '${({ en: "Click to open its own chat; double-click (or Shift+Enter) for stats and settings", ja: "クリックで個別の会話、ダブルクリック(または Shift+Enter)でデータと設定", ko: "클릭하면 개별 대화, 두 번 클릭(또는 Shift+Enter)하면 데이터와 설정" })[(document.documentElement.lang || "").slice(0, 2)] || "點一下開個別對話,連點兩下(或 Shift+Enter)看數據與設定"}', 'C41b'); // R22 四語(9ad07 r41 擴大第 2 項)
  }
  if (name === 'chat-post.js') s = once(s, "c.textContent=i.dataset.pph.replace(/^seat_/,'')", "c.textContent=i.dataset.pph.replace(/^seat_/,'').slice(0,5)", 'C10b');
  if (name === 'chat-group40.js') {
    s = once(s, "on=!!b&&!box.hidden&&window.__isAll(i?.value)", "on=!!b&&!box.hidden&&(window.__isAll(i?.value)||!!(window.__noAt&&window.__noAt(i?.value)))", 'C11');
    // C13(aeb5c REVIEW e5d6aaebb M):@ 選單點名字有空白的席,輸入框補的是 @seat_<16 碼> ⇒ 也算點到在場的席,交給 ws.js 送
    s = once(s, "if(SE.some((s)=>v.includes('@'+s.n)||v.includes('@'+s.id)))return false;", "if(SE.some((s)=>v.includes('@'+s.n)||v.includes('@'+s.id)||v.includes('@seat_'+s.id)))return false;", 'C13');
    // C14(9ad07 12-15):表情照 r40b 畫(☺ 表情、選單八個),aibd 還沒有 reaction ⇒ 選了不假裝按到,提示列說還沒接上(後端 thread_react 做好再換)
    // 18992 §2 thread_react 做好了 ⇒ 送給 r40-chat-data 的 __r40React(成功後等下一次讀串,不在本頁先改);沒有它才說還沒接上
    // C23:對話框頭像點下去走下方那排的 seatTap(C22),提示字用同一個 tip;沒有那排(還沒載好)才照 r40b 原本只開個別對話
    // C29(b58db 12-15,9ad07 SPEC-host-plugin-seat-source A):對話框頭像左下 = 算力來源小標(外框 r40-src.js 畫;右下品牌照舊)。小頭像(s)跟品牌一樣不畫
    s = once(s, "${c.includes('s')&&!c.includes('k')?'':bm(id)}</span>`;", "${c.includes('s')&&!c.includes('k')?'':bm(id)+((window.parent.r40src&&window.parent.r40src.tag(id))||'')}</span>`;", 'C29');
    s = once(s, "else if(b=g('[data-gzgo]'))window.__dlg.go(b.dataset.gzgo);", "else if(b=g('[data-gzgo]'))(window.__seatTap||window.__dlg.go)(b.dataset.gzgo);", 'C23');
    s = once(s, "aria-label=\"開 ${E(name(id))} 的個別對話\" title=\"開個別對話\"", "aria-label=\"${E((window.__seatTip&&window.__seatTip(id))||'開 '+name(id)+' 的個別對話')}\" title=\"${E((window.__seatTip&&window.__seatTip(id))||'開個別對話')}\"", 'C23b');
    s = once(s, "function react(b){const v=b.dataset.gzrx,", "function react(b){if(window.__r40React){const v=b.dataset.gzrx,i=v.indexOf(':');card(null);window.__r40React(v.slice(0,i),v.slice(i+1));return}card(null);if(window.__wsSay){window.__wsSay('這個功能還沒接上:表情選了不會存,別人也看不到','err');return}const v=b.dataset.gzrx,", 'C14');
    // C21(18992 §5 read_at):aibd 沒給時間(升級前的標記)⇒ r40-chat-data 記 -1,已讀名單寫「時間不明」,不拿現在頂替
    s = once(s, "<span>${E(name(s))}</span><time>${hm(t)}</time></p>`).join('')}${N.length?", "<span>${E(name(s))}</span><time>${t>0?hm(t):'時間不明'}</time></p>`).join('')}${N.length?", 'C21');
    // C15(b58db GAP 第 5 列):三個點只在那一席「這一回合在跑」時出現(aibd GET usage 的 turn_started_at,r40-chat-data.js 給 window.__turn),
    // 字用 seat_now 的 item,秒數從回合開始算;讀不到 usage(舊 aibd)⇒ __turn = null,照舊用 /now
    s = once(s, "function typing(){const L=Object.entries(ACT).filter(([id])=>seat(id));", "function typing(){const TU=window.__turn,L=TU?Object.keys(TU).filter((id)=>seat(id)).map((id)=>[id,{l:(ACT[id]&&ACT[id].l)||'想與回覆',at:TU[id]}]):Object.entries(ACT).filter(([id])=>seat(id));", 'C15a');
    s = once(s, "const a=ACT[x.dataset.ty],s=a?", "const a=TU?{at:TU[x.dataset.ty]}:ACT[x.dataset.ty],s=a&&a.at?", 'C15b');
    s = once(s, "if(typ.firstChild||Object.keys(ACT).length)typing()", "if(typ.firstChild||Object.keys(window.__turn||ACT).length)typing()", 'C15c');
    // C16(GAP 第 8 列;reply_to 之後也含回覆):帶了圖或回覆某一句的一律由 r40-chat-data.js 送(media_put → thread_send media);有 @ 就只送給 @ 到的席,@ 對不上照擋
    s = once(s, "if(window.__isAll(v)){", "if((comp.imgs.length||comp.re)&&!window.__isAll(v)){const why=window.__atBad&&window.__atBad(v);if(why){window.__wsSay&&window.__wsSay(why,'err');return true}window.__say(v,SE.filter((s)=>v.includes('@'+s.n)||v.includes('@'+s.id)||v.includes('@seat_'+s.id)).map((s)=>'seat_'+s.id));if(i){i.value='';i.dispatchEvent(new Event('input',{bubbles:true}))}return true}if(window.__isAll(v)){", 'C16');
    // C18(afb95 REVIEW reply_to N2):回覆的原句只畫同一串讀回來的那一則;找不到(刪了、不在這一串)寫「原訊息已不在」,不留白
    s = once(s, "${r.imgs?.length?`<img src=\"${img(r.imgs[0])}\" alt=\"\">`:''}</button>`:''}", "${r.imgs?.length?`<img src=\"${img(r.imgs[0])}\" alt=\"\">`:''}</button>`:m.re?'<div class=\"gz-q\"><span>原訊息已不在</span></div>':''}", 'C18');
    s = once(s, "return false;window.__say(v,[]);", "return false;{const why=window.__atBad&&window.__atBad(v);if(why){window.__wsSay&&window.__wsSay(why,'err');return true}}window.__say(v,[]);", 'C12');
    // C31–C33(b58db 12-16,afb95 REVIEW-thread-images-shape M4 / REVIEW-seat-images-r0 M2,18992 fc14eee6c 席可以貼圖):
    //   AI 貼的圖只在那一席自己的泡泡裡 ⇒ 別人泡泡裡的引用、收合列不放那一席的縮圖(真人的照舊);
    //   放大時上面固定一條「<席名>(席碼)貼的圖」;圖上不做可以點的東西(放大窗本來就只有 ‹ › ×)
    s = once(s, "${r.imgs?.length?`<img src=\"${img(r.imgs[0])}\" alt=\"\">`:''}</button>`", "${r.imgs?.length&&(sid(r)==='andy'||sid(r)===id)?`<img src=\"${img(r.imgs[0])}\" alt=\"\">`:''}</button>`", 'C31');
    s = once(s, "im=T.flatMap((x)=>x.imgs||[])[0];", "im=T.filter((x)=>sid(x)==='andy'||sid(x)===id).flatMap((x)=>x.imgs||[])[0];", 'C32');
    s = once(s, "lb.innerHTML=`<figure><img src=\"${img(L[i])}\"", "lb.innerHTML=`${sid(m)!=='andy'?`<p class=\"gz-lbw\" data-lbw>${E(name(sid(m)))}(${E(sid(m))})貼的圖</p>`:''}<figure><img src=\"${img(L[i])}\"", 'C33');
    // C35(b58db 12-16,9ad07 q_38a128169fd9c4ae;18992 6da491997):council_kind review 那一則(「你決定:…」)畫成系統的一行小字,跟日期那行同一種樣子
    s = once(s, "  const id=sid(m),first=!p||", "  if(m.kind==='review'){rows.push({id:m.id,k,c:'gz-d gz-rvl',h:`<span>${E(bare(m.body))}</span>`});p=null;continue}\n  const id=sid(m),first=!p||", 'C35');
    // C36(b58db 12-16,aeb5c REVIEW-r40-council-replay-walk L):system:aibd 代貼的(會議結束、會議沒開成)作者寫「AIB」,不寫成「AI system」像一位 AI;頭像不能點開個別對話
    s = once(s, "name=(id)=>id==='andy'?'你':", "name=(id)=>id==='andy'?'你':id==='system'?'AIB':", 'C36a');
    s = once(s, '<small>${E(id)}</small>', "${id==='system'?'':`<small>${E(id)}</small>`}", 'C36b');
    s = once(s, '<button class="gz-ab" data-gzgo="${E(id)}" ', '<button class="gz-ab" ${id===\'system\'?\'disabled \':\'\'}data-gzgo="${E(id)}" ', 'C36c');
    // C34(b58db 12-16,9ad07 e;18992 dev_flow_council_review):開會卡下面接「照結論走 / 退回重問」;樣子和按下去由 r40-chat-data 的 __r40Review 管
    s = once(s, "${m.meeting?AIBMeet.cardHTML(mtM(m)):''}", "${m.meeting?AIBMeet.cardHTML(mtM(m))+((window.__r40Review&&window.__r40Review(m))||''):''}", 'C34');
  }
  if (name === 'chat-flow.js') s = once(s, 'f.srcdoc=window.__FLOW;', "f.src='flow.html';", 'C6');
  // C8 曲線沒有序列(__RES = null):照 r40b 自己「讀不到的不佔位」走，不畫假曲線
  if (name === 'chat-gauge13.js') {
    s = once(s, "const at=(k,t)=>{if(k==='temp'&&OS!=='mac')return null;", "const at=(k,t)=>{if(!REC||!(REC[k]&&REC[k].length)||(k==='temp'&&OS!=='mac'))return null;", 'C8a');
    s = once(s, "const clock=()=>(240+(Date.now()-t0)/1000)%REC.span;", "const clock=()=>(240+(Date.now()-t0)/1000)%(REC?REC.span:1);", 'C8b');
    s = once(s, '${REC.at}–${REC.to}', "${REC?REC.at:'—'}–${REC?REC.to:'—'}", 'C8c');
    // C8d(39ac5 12-15):一格都讀不到(序列和 /host 都沒有)⇒ 不留空黑框,照 R40 規矩寫「—」、按下去說還沒接上(R40_TODO res.gauge)
    s = once(s, "function fit(){const s=shown();for(const w of bx.querySelectorAll('.gw')){const o=!s.includes(w.dataset.w);w.classList.toggle('off',o);w.firstChild.tabIndex=o?-1:0}", "function fit(){const s=shown();for(const w of bx.querySelectorAll('.gw')){const o=!s.includes(w.dataset.w);w.classList.toggle('off',o);w.firstChild.tabIndex=o?-1:0}{let d=bx.querySelector('[data-todo=\"res.gauge\"]');if(!s.length&&!d){d=document.createElement('button');d.type='button';d.className='g gdash';d.dataset.todo='res.gauge';d.textContent='—';d.title='這台電腦的即時狀況:讀不到';d.setAttribute('aria-label',d.title);d.addEventListener('click',(e)=>{e.stopPropagation();window.__r40Todo&&window.__r40Todo()});bx.append(d)}else if(s.length&&d)d.remove()}", 'C8d');
    // C26(Andy 12-15 實測 r40r:展開的曲線不會動、只有一筆、「最吃記憶體的」空的):r40b 播的是錄好的 10 分鐘(REC 重播);
    //   r40 接真的量測(r40-chat-data.js 每 10 秒讀 /api/v1/host,REC.live = true,點 = [秒, 值]):照真的時間取點、不重播、不套「吃緊」示範;
    //   大圖只畫有量到的那一段(靠右,左邊空著),軸寫「HH:MM 開始量」;前幾名沒有就不畫標題;頁尾寫真話,不寫「預覽播的是…紀錄」
    s = once(s, "const clock=()=>(240+(Date.now()-t0)/1000)%(REC?REC.span:1);", "const clock=()=>REC&&REC.live?Date.now()/1000:(240+(Date.now()-t0)/1000)%(REC?REC.span:1);", 'C26a');
    s = once(s, "const x=raw(k,(t+REC.span)%REC.span);if(mode==='hot'){", "const x=REC.live?raw(k,t):raw(k,(t+REC.span)%REC.span);if(mode==='hot'&&!REC.live){", 'C26b');
    s = once(s, "L=Array.from({length:62},(_,i)=>at(k,c-(61-i)*10)),p=path(L,330,104,0,100)", "n=REC.live?Math.max(3,Math.min(62,Math.floor((c-REC[k][0][0])/10)+2)):62,L=Array.from({length:n},(_,i)=>at(k,c-(n-1-i)*10)),W=5.5*(n-2),p=path(L,W,104,0,100)", 'C26c');
    s = once(s, '<path class="ar" d="${p.d}L330,104L${-p.s},104Z"/><path class="li" d="${p.d}"/>', '<g transform="translate(${330-W} 0)"><path class="ar" d="${p.d}L${W},104L${-p.s},104Z"/><path class="li" d="${p.d}"/></g>', 'C26d');
    s = once(s, '<div class="ax"><span>10 分鐘前</span>', '<div class="ax"><span>${n<62?REC.at+\' 開始量\':\'10 分鐘前\'}</span>', 'C26e');
    s = once(s, "${T?`<h5>", "${T&&T.length?`<h5>", 'C26f');
    s = once(s, "<footer>每 ${m.ev} 秒一個新數字 · 看不到這個畫面時不量<br>預覽播的是這台 Mac 今天 ${REC?REC.at:'—'}–${REC?REC.to:'—'} 的真實紀錄${mode==='hot'?',再調高成吃緊的樣子':''}</footer>",
      "<footer>每 ${m.ev} 秒一個新數字 · 看不到這個畫面時不量<br>${REC&&REC.live?`從 ${REC.at} 開始量(這一頁打開才開始量,更早的沒有紀錄)`:`預覽播的是這台 Mac 今天 ${REC?REC.at:'—'}–${REC?REC.to:'—'} 的真實紀錄${mode==='hot'?',再調高成吃緊的樣子':''}`}</footer>", 'C26g');
    // C29(39ac5 12-15,9ad07):① 面板頂上的分頁只列有值的(「熱度 讀不到」那種不掛;正在看的那格照留);
    //   ② 「每 N 秒一個新數字」照真的:r40 量測(REC.live)每 10 秒才問一次 /api/v1/host、/api/v1/thermal,CPU 原本每 2 秒取一點是同一個數字重複 ⇒
    //      取點間隔 = max(r40b 原本的間隔, 資料最後兩點相隔的秒數;還沒兩點就當 10 秒),小圖、頁尾都用它;
    //   ③ 熱度改叫「溫度」(b58db 5703a6626 溫度只有一格,資料讀 /api/v1/thermal)
    s = once(s, "temp:{n:'熱度',", "temp:{n:'溫度',", 'C29a');
    s = once(s, "CPU / 記憶體 / 空間 / 熱度。", "CPU / 記憶體 / 空間 / 溫度。", 'C29b');
    s = once(s, "const free=()=>raw('disk',clock());", "const free=()=>raw('disk',clock());\nconst ev=(k)=>{if(!REC||!REC.live)return M[k].ev;const L=REC[k],g=L&&L.length>1?Math.round(L[L.length-1][0]-L[L.length-2][0]):0;return Math.max(M[k].ev,g>0?g:10)};", 'C29c');
    s = once(s, "Array.from({length:N},(_,i)=>at(k,c-(N-1-i)*M[k].ev));due[k]=Date.now()+M[k].ev*1000", "Array.from({length:N},(_,i)=>at(k,c-(N-1-i)*ev(k)));due[k]=Date.now()+ev(k)*1000", 'C29d');
    s = once(s, "due[k]=c+(slow?Math.max(10,M[k].ev):M[k].ev)*1000", "due[k]=c+(slow?Math.max(10,ev(k)):ev(k))*1000", 'C29e');
    s = once(s, "<footer>每 ${m.ev} 秒一個新數字", "<footer>每 ${ev(k)} 秒一個新數字", 'C29f');
    s = once(s, "<nav>${K.map((x)=>`<button data-gt=", "<nav>${K.filter((x)=>H[x]||x===k).map((x)=>`<button data-gt=", 'C29g');
  }
  // C31(39ac5 12-16,9ad07 排的第三件「讀串只拿新的 + 舊的分段讀」):共同對話最上面一列「看更早的對話」,還有更早的(r40-chat-data 的 NX)才畫;
  //   按了交給 r40-chat-data 的 __older(GET ?cursor= 往前讀一段,捲軸停在原本那一則)
  if (name === 'chat-group40.js') s = once(s, "function draw(){const near=atEnd(),rows=[];let p=null,d='';", "function draw(){const near=atEnd(),rows=[];let p=null,d='';if(window.__olderHas&&window.__olderHas()){const w=window.__olderBusy&&window.__olderBusy();rows.push({id:'older',c:'gz-older',h:`<button type=\"button\" data-gzolder${w?' disabled':''}>${w?'讀取中…':'看更早的對話'}</button>`})}", 'C31');
  // C50(b58db 12-19 r46,afb95 REVIEW-r46-sendrow2 L1):對話框那一層已經在某一席 / 某一項(輸入框寫「只對某位說」),框卻還在共同對話 ⇒ 群組不接手送出,
  //   讓 ws.js 送去輸入框寫的那一位;以後再漏一顆只換內層的鈕,也不會送給全部人
  if (name === 'chat-group40.js') s = once(s, "function own(){", "function own(){if(typeof window.__seatMode==='function'&&window.__seatMode()!=='shared')return false;", 'C50');
  // C51(b58db 12-19 r46,afb95 REVIEW-r46-seven L3、N5):整句沒送 ⇒ 「回覆某一句」也放回(不放回,再按就變成送給全部);人已另點回覆就不蓋。圖放回原本的順序(排在留下的前面)
  if (name === 'chat-group40.js') s = once(s, "add(k){comp.imgs.push(k);comps()}};", "add(k){comp.imgs.push(k);comps()},back(re,L){if(!comp.re)comp.re=re||'';comp.imgs.unshift(...L);comps()}};", 'C51');
  // C9 群組的品牌小標用 JS 塞 <style>(CSP 擋):建置時算好寫進 chat-brands.css
  // C30(39ac5 12-16,9ad07:盤點 ❌ 6):共同對話的 📸 原本只塞一個 'shot' 字串(打不開的圖,送出時整句沒了)⇒ 交給 r40-chat-data 的 __r40Shot(跟單席同一條 aib-capture 路)
  if (name === 'chat-group40.js') s = once(s, "if(!box.hidden&&g('[data-ct=\"shot\"]')){stop();window.__compose.add('shot');return}", "if(!box.hidden&&g('[data-ct=\"shot\"]')){stop();window.__r40Shot();return}", 'C30');
  if (name === 'chat-group40.js') s = once(s, "{const z=document.createElement('style');z.textContent=Object.entries(window.__BRANDS||{}).map(([k,u])=>`.gz-bm.${BK[k]||'bn'} i{background-image:url(\"${u}\")}`).join('');document.head.append(z)}", '/* r40-chat C9:品牌小標移到 chat-brands.css */', 'C9');
  // C45(b58db 12-17,9ad07 r41 空檔第 1 項;18992 5ffa100f23):回文底下加「認同」(r40-chat-data 的 __r40Agree.btn;自己的話不畫;舊 aibd 灰掉),
  //   表情那一排把 agree 畫成「認同 N」排最前面,誰認同的卡片寫「N 位認同」(9ad07:不寫「認同 N 位認同」;字四語走 __r40Agree.word / head / aria);按下去跟表情同一條 react() → __r40React(id,'agree')
  if (name === 'chat-group40.js') s = once(s, '<button data-gzup="${m.id}" aria-label="選一個表情">☺ 表情</button>', '<button data-gzup="${m.id}" aria-label="選一個表情">☺ 表情</button>${!me&&window.__r40Agree?window.__r40Agree.btn(m):\'\'}', 'C45a');
  if (name === 'chat-group40.js') s = once(s, '${Object.entries(rx).map(([e,w])=>`<button class="gz-rx${w.includes(\'你\')?\' on\':\'\'}" data-gzrx="${m.id}:${e}" data-gzwho="r|${m.id}|${e}" aria-label="${e} ${w.length} 位:${E(w.join(\'、\'))}">${e}<b>${w.length}</b></button>`).join(\'\')}', '${Object.entries(rx).sort((a,b)=>(b[0]===\'agree\')-(a[0]===\'agree\')).map(([e,w])=>`<button class="gz-rx${e===\'agree\'?\' gz-agc\':\'\'}${w.includes(\'你\')?\' on\':\'\'}" data-gzrx="${m.id}:${e}" data-gzwho="r|${m.id}|${e}" aria-label="${e===\'agree\'&&window.__r40Agree?E(window.__r40Agree.aria(w.length,w.join(\'、\'))):`${e} ${w.length} 位:${E(w.join(\'、\'))}`}">${e===\'agree\'?(window.__r40Agree?E(window.__r40Agree.word()):\'認同\'):e}<b>${w.length}</b></button>`).join(\'\')}', 'C45b');
  if (name === 'chat-group40.js') s = once(s, 'h=`<h5>${v} ${L.length} 位按的</h5>', 'h=`<h5>${v===\'agree\'&&window.__r40Agree?E(window.__r40Agree.head(L.length)):`${v} ${L.length} 位按的`}</h5>', 'C45c');
  // C46(b58db 12-17 r42,aeb5c r42pre N、9ad07 派):「AI 在做什麼」把排隊中的席算進閒置中 ⇒ 仍放閒置那格(格的鍵 aibd page_prefs STATES 只收 8 個，不另開格),
  //   但那格的標題寫「閒置中 · 排隊 n」,排隊那位的提示寫排隊中;排隊有變就重畫(簽章帶排隊旗標)。排隊只有 ws.js 的 __seatQueued 知道
  // C47(b58db 12-17 r44,Andy 20:0x「AI 產生的截圖、網頁旁邊都要有個預覽可以點擊」):共同對話裡 AI 的回覆，內文下方畫成品小卡(r40-arts.js);真人 / AIB 自己的不畫
  if (name === 'chat-group40.js') s = once(s, "<button class=\"gz-m\" data-gzm=\"${m.id}\" hidden>${full.has(m.id)?'收短':'展開全文'}</button>`:''}", "<button class=\"gz-m\" data-gzm=\"${m.id}\" hidden>${full.has(m.id)?'收短':'展開全文'}</button>`:''}${m.body&&window.__r40Arts&&sid(m)!=='andy'&&sid(m)!=='system'&&!/^human:/.test(String(m.from_seat||''))?window.__r40Arts.block(m.body,'g:'+m.id,String(m.from_seat||'')):''}", 'C47');
  if (name === 'chat-room40.js') {
    s = once(s, "function want(s,i){const a=window.__act[s.id];", "function want(s,i){if(window.__seatQueued?.(s.id))return ['idle','排隊中'];const a=window.__act[s.id];", 'C46a');
    s = once(s, "live=SV?SV.order.map((r)=>[r,SL.name(r)]):R.filter(([r])=>by[r]);", "live=(SV?SV.order.map((r)=>[r,SL.name(r)]):R.filter(([r])=>by[r])).map(([r,n])=>{const q=r==='idle'&&by[r]?by[r].filter((x)=>window.__seatQueued?.(x.id)).length:0;return [r,n,q]});", 'C46b');
    // C46d(aeb5c REVIEW-r42n3 M):排隊數不能併進格名 n ⇒ 左欄(shell 讀 h4 第一個文字節點當每一席的狀態)會讀成「閒置中 · 排隊 2」;另放一個 <i class="rmq">,h4 第一個文字節點照舊只有格名
    s = once(s, "${live.map(([r,n])=>SV?SL.cell(r,n,SV):`<div class=\"rmc k-${r}\" data-r=\"${r}\"><h4>${n}<b>${by[r].length}</b></h4><div class=\"rmi\" data-in=\"${r}\"></div></div>`).join('')}", "${live.map(([r,n,q])=>(SV?SL.cell(r,n,SV):`<div class=\"rmc k-${r}\" data-r=\"${r}\"><h4>${n}<b>${by[r].length}</b></h4><div class=\"rmi\" data-in=\"${r}\"></div></div>`).replace('<b>',q?'<i class=\"rmq\"> · 排隊 '+q+'</i><b>':'<b>')).join('')}", 'C46d');
    s = once(s, "const k=JSON.stringify([open,size,", "const k=JSON.stringify([open,size,L.map((x)=>window.__seatQueued?.(x.id)?1:0).join(''),", 'C46c');
  }
  if (/createElement\('style'\)/.test(s)) die(name + ':還有 JS 塞 <style>');
  if (/\bsrcdoc\b/.test(s)) die(name + ':還有 srcdoc');
  s = pmLock(s, name, (m) => die('C11 ' + m)).s; // C11(afb95 M1 / M2):postMessage 送收都只認同源
  fs.writeFileSync(path.join(out, name), HEAD(path.basename(f)) + s.trim() + '\n');
  made[name] = s.length;
}
// C7
const ws = rd('apps/web/dist/ws.js');
const m = ws.match(/const RELOG_LOGO = (\{[\s\S]*?\n  \});/);
if (!m) die('C7:ws.js 找不到 RELOG_LOGO');
const BR = vm.runInNewContext('(' + m[1] + ')');
const BK = { claude: 'bc', codex: 'bx', agy: 'bg', grok: 'bk', copilot: 'bp' };
fs.writeFileSync(path.join(out, 'chat-brands.css'), '/* r40-chat C9:群組品牌小標(原本 chat-group40 用 JS 塞的 <style>) */\n' + Object.entries(BR).map(([k, u]) => `.gz-bm.${BK[k] || 'bn'} i{background-image:url("${u}")}`).join('') + '\n');
fs.writeFileSync(path.join(out, 'chat-brands.js'), HEAD('ws.js RELOG_LOGO') + 'window.__BRANDS=' + JSON.stringify(BR) + ';\n');
// C17(Andy 12-15 @ 選單鍵盤):選了的格子 = 金框 + 淡金底(同 r40b 的「@全部」);鍵盤停的那一格 = 焦點框
css += '\n#atpop .atsel{border-color:#e8b83a!important;background:color-mix(in srgb,#e8b83a 16%,transparent)!important}#atpop .atcur{outline:2px solid #e8b83a;outline-offset:2px}\n';
// C27(39ac5 12-15,9ad07 轉 b58db:佈景重點色要用):寫死的金色換成變數，換藍 / 綠佈景時才不會留金色。
//   新變數的預設值就是原本的字(預設佈景一模一樣);#e8b83a 換成 var(--gold)(ws.css / shell.css 的 --gold 是 #e8b93a,綠差 1)。
//   其他金色系(#231a05、#2b2514、#14110a、#f3c64b、#f3cb55、#dfac2c、#f0b429、#8a6300)還沒有對應的變數，照舊
{
  const GOLD = [['#e8b83a', 'var(--gold)'], ['#f6d778', 'var(--gold2)'], ['#c9982f', 'var(--gold3)'], ['#d9c48c', 'var(--gold-soft)'], ['#f0d68c', 'var(--gold-pale)'], ['#4a3d22', 'var(--gold-line)'], ['#1a1405', 'var(--gold-ink)']];
  for (const [h, r] of GOLD) css = css.replace(new RegExp('(?<!--(gold[\\w-]*|ink|upd-[\\w-]+|mc):)' + h + '(?![0-9a-f])', 'gi'), r); // 重點色變數自己的定義、更新燈、標記色盤(--mc:綠 / 金 / 藍各一,不是重點色)不換
  const left = css.match(/(?<!--(gold[\w-]*|ink|upd-[\w-]+|mc):)#(e8b83a|f6d778|c9982f|d9c48c|f0d68c|4a3d22|1a1405)(?![0-9a-f])/i); if (left) { console.error('C27:還有寫死的金色 ' + left[0]); process.exit(1); }
  css = once(css, "html,body{height:100%;margin:0!important;", ":root{--gold3:#c9982f;--gold-soft:#d9c48c;--gold-pale:#f0d68c;--gold-line:#4a3d22}\nhtml,body{height:100%;margin:0!important;", 'C27');
}
// C28(39ac5 12-15,9ad07:b58db 藍 / 綠佈景實測還是金色的地方):收合鈕的黃三角、深金底 / 深金字、hover 深金底、膠囊黑金底、淺色深金字也換成變數(名字同 shell.css S30)。
//   預設值就是原本的字;藍 / 綠的值由 b58db 補進 r40-extra.css 佈景表。.m-p 的 --mc:#e8b83a 是標記色盤(綠 / 金 / 藍各一)、#f0b429 是「等你」狀態色，都不是重點色，不換
{
  const GOLD = [['#f3c64b', 'var(--gold-arrow)'], ['#231a05', 'var(--gold-deep)'], ['#2b2514', 'var(--gold-hov)'], ['#14110a', 'var(--gold-cap)'], ['#8a6300', 'var(--gold-tx)']];
  for (const [h, r] of GOLD) css = css.replace(new RegExp('(?<!--(gold[\\w-]*|ink|upd-[\\w-]+|mc):)' + h + '(?![0-9a-f])', 'gi'), r);
  const left = css.match(/(?<!--(gold[\w-]*|ink|upd-[\w-]+|mc):)#(f3c64b|231a05|2b2514|14110a|8a6300)(?![0-9a-f])/i); if (left) { console.error('C28:還有寫死的金色 ' + left[0]); process.exit(1); }
  css = once(css, ":root{--gold3:#c9982f;", ":root{--gold-arrow:#f3c64b;--gold-deep:#231a05;--gold-hov:#2b2514;--gold-cap:#14110a;--gold-tx:#8a6300;--gold3:#c9982f;", 'C28');
}
// C49(39ac5 12-17,9ad07 主機膠囊 VIEW-hostcapsule-9ad07-1217):右上 .gs 的高、邊、圈、底、圓角搬到 widgets/r40-widgets.css 跟主機膠囊共用一條(.gs,.send>.hb),這裡拿掉,兩顆以後不會走樣
css = once(css, '.gs{position:absolute;right:18px;top:0;transform:translateY(-50%);display:flex;align-items:center;height:32px;padding:0 5px 0 2px;background:var(--gold-cap);border:2px solid #000;border-radius:999px;box-shadow:0 0 0 2px var(--gold3);color:var(--gold-pale);box-sizing:border-box}', '.gs{position:absolute;right:18px;top:0;transform:translateY(-50%);display:flex;align-items:center;padding:0 5px 0 2px;color:var(--gold-pale)}', 'C49');
fs.writeFileSync(path.join(out, 'chat.css'), '/* 由 apps/web/tools/r40-chat.mjs 從 r40b 搬過來(chat-css40.css + meet40.css + mg29/chat.css) */\n' + css.trim() + '\n');
const tags = JS.map(([n]) => `<script src="${n}"></script>`).join('\n');
fs.writeFileSync(path.join(out, 'chat.html'), `<!doctype html>
<html lang="zh-TW" data-frame="r40">
<head>
<meta charset="utf-8">
<meta name="referrer" content="no-referrer">
<title>多 AI 對話</title>
<link rel="stylesheet" href="../ws.css">
<link rel="stylesheet" href="chat.css">
<link rel="stylesheet" href="chat-brands.css">
<link rel="stylesheet" href="r40-extra.css">
<link rel="stylesheet" href="widgets/nixie.css">
<link rel="stylesheet" href="widgets/calendar.css">
<link rel="stylesheet" href="widgets/r40-widgets.css">
<script src="../aib-page.js"></script>
<script src="r40-idle.js"></script>
<script src="../usercss.js"></script>
<script src="r40-st.js"></script>
<script src="chat-boot.js"></script>
<script src="r40-chat-data.js"></script>
</head>
<body>
<div class="frame" id="app"></div>
<script src="../ws.js"></script>
<script src="chat-brands.js"></script>
<script src="r40-slotpal.js"></script>
<script src="r40-aislots.js"></script>
<script src="r40-qa-btn.js"></script>
<script src="r40-cmd.js"></script>
<script src="r40-relay.js"></script>
<script src="r40-lift.js"></script>
<script src="r40-arts.js"></script>
${tags}
<script src="widgets/nixie-tick.js"></script>
<script src="widgets/wx.js"></script>
<script src="widgets/calendar.js"></script>
<script src="widgets/r40-widgets.js"></script>
</body>
</html>
`);
console.log(JSON.stringify({ out, css: css.length, js: made, brands: Object.keys(BR) }));
