// 全新用戶實走(9ad07 12-15 合併版第 (1) 條;b58db)。打 acc-up --preview --empty 起的 aibd 自己的內建頁(不經 proxy)。
// 用法: node newuserwalk.mjs <acc.json> <截圖夾>
// 1 沒權杖開 /r40/shell.html → 配對 → 回外框;人格只有內建的「AIB 夥伴」
// 2 開它一席 → 開好(st ok)
// 3 不 @ 打一句:輸入框下面「會送給全部 N 位」;送出 → 提示列「已送給全部 N 位」;thread 那則 to = 在場全部的席,替身收到(calls received)
//   泡泡是一般泡泡,不是遇事不決卡(沒有「已讀 x/y」+ 名單)
// 4 從 @ 選單點「AIB 夥伴」再送一句 → 送得出去,to 只有那一席,提示列「已送給 @AIB 夥伴」
// 5 重新整理 → 共同對話還在(席、兩句都在)
// 6 開一個不存在的人格 → 「沒開成 · 按一下重試」;按一下 → 真的再送一次 seat_open(重試能用)
import { spawn } from 'node:child_process';
import fs from 'node:fs';
// Andy 12-15 測試資源規矩 3:不管跑完、出錯、被中止,開過的瀏覽器都關掉
const KIDS = new Set();
for (const ev of ['exit', 'SIGINT', 'SIGTERM', 'uncaughtException', 'unhandledRejection']) process.on(ev, (e) => { for (const k of KIDS) { try { k.kill(); } catch {} } if (ev !== 'exit') { if (e && e.stack) console.error(e.stack); process.exit(1); } });
const [accFile, out] = process.argv.slice(2);
if (!accFile || !out) { console.error('用法: node newuserwalk.mjs <acc.json> <截圖夾>'); process.exit(2); }
const acc = JSON.parse(fs.readFileSync(accFile, 'utf8')), BASE = acc.url.replace(/\/$/, ''), TOK = fs.readFileSync(acc.token, 'utf8').trim();
fs.mkdirSync(out, { recursive: true });
const CHROME = process.env.R40_CHROME || (process.env.HOME || '') + '/.cache/puppeteer/chrome-headless-shell/mac_arm-150.0.7871.24/chrome-headless-shell-mac-arm64/chrome-headless-shell';
const zz = (ms) => new Promise((r) => setTimeout(r, ms));
const res = [], want = (k, v, why = '') => res.push((v ? 'ok   ' : 'FAIL ') + k + (why ? ' — ' + why : ''));
const prof = fs.mkdtempSync('/tmp/r40nu-prof-'), PORT = Number(process.env.R40_CDP_PORT || 9488);
const c = spawn(CHROME, ['--headless', '--disable-gpu', `--user-data-dir=${prof}`, `--remote-debugging-port=${PORT}`, '--lang=zh-TW', 'about:blank'], { stdio: 'ignore' }); KIDS.add(c);
let t; for (let i = 0; i < 40 && !t; i++) { await zz(250); try { t = (await (await fetch(`http://127.0.0.1:${PORT}/json`)).json()).find((x) => x.type === 'page'); } catch {} }
const ws = new WebSocket(t.webSocketDebuggerUrl); await new Promise((r) => (ws.onopen = r));
let n = 0; const w = {}, errs = [], csp = [], acts = [];
ws.onmessage = (m) => { const x = JSON.parse(m.data); if (x.id) w[x.id]?.(x);
  if (x.method === 'Runtime.exceptionThrown') errs.push(x.params.exceptionDetails.exception?.description?.split('\n')[0] || x.params.exceptionDetails.text);
  if (x.method === 'Log.entryAdded' && /Content Security Policy/.test(x.params.entry.text)) csp.push(x.params.entry.text.slice(0, 160));
  if (x.method === 'Network.requestWillBeSent' && /\/api\/v1\/act$/.test(x.params.request.url)) { try { acts.push(JSON.parse(x.params.request.postData || '{}')); } catch {} } };
const s = (method, params = {}) => new Promise((r) => { w[++n] = r; ws.send(JSON.stringify({ id: n, method, params })); });
const ev = async (e) => { const r = await s('Runtime.evaluate', { expression: e, awaitPromise: true, returnByValue: true }); return r.result?.exceptionDetails ? { err: (r.result.exceptionDetails.exception?.description || '').slice(0, 200) } : r.result?.result?.value; };
const until = async (e, ms = 15000) => { for (let i = 0; i < ms / 300; i++) { if ((await ev(e)) === true) return true; await zz(300); } return false; };
const shot = async (k) => { const r = await s('Page.captureScreenshot', { format: 'png' }); fs.writeFileSync(`${out}/${k}.png`, Buffer.from(r.result.data, 'base64')); };
await s('Runtime.enable'); await s('Log.enable'); await s('Page.enable'); await s('Network.enable');
await s('Emulation.setDeviceMetricsOverride', { width: 1440, height: 846, deviceScaleFactor: 1, mobile: false });
const CD = "document.querySelector('#chat iframe')?.contentDocument";
const papi = async (p) => (await fetch(BASE + p, { headers: { Authorization: 'Bearer ' + (await ev(`sessionStorage.getItem('aib.page_credential')||''`)) } })).json();
const lastPost = async () => { const L = (await papi('/api/v1/threads')).threads || []; const T = L.find((x) => x.title === '共同對話'); if (!T) return null; const P = (await papi('/api/v1/threads/' + T.thread_id)).posts || []; return P[P.length - 1] || null; };

// 1 入口 + 配對
await s('Page.navigate', { url: BASE + '/r40/shell.html' }); await zz(2500);
want('1a 沒權杖 → /?to=r40 配對頁', await until(`!!document.querySelector('#pairf')`, 10000));
const pc = await (await fetch(BASE + '/api/v1/pair/codes', { method: 'POST', headers: { Authorization: 'Bearer ' + TOK, 'Content-Type': 'application/json' } })).json();
await s('Page.navigate', { url: BASE + '/?to=r40#code=' + pc.code }); await zz(800);
await until(`!!document.querySelector('#pairf')`, 10000);
await ev(`(()=>{const c=document.querySelector('#pcip');if(c&&!c.checked)c.click();document.querySelector('#pairf button[type=submit]').click();return 1})()`);
await until(`!!sessionStorage.getItem('aib.page_credential')`, 15000);
const inShell = await until(`location.pathname==='/r40/shell.html' && typeof S!=='undefined' && S.v==='main' && typeof D!=='undefined'`, 20000);
want('1b 配好回到外框', inShell);
const people = await ev(`D.people.map(p=>p.n)`);
want('1c 人格只有內建的「AIB 夥伴」', Array.isArray(people) && people.length === 1 && people[0] === 'AIB 夥伴', JSON.stringify(people));
await shot('1-shell');

// 2 開席
await ev(`(()=>{to('ai');S.as.add(D.people[0].u);draw();A.openall();return 1})()`);
const opened = await until(`S.open.length>0 && S.open.every(o=>o.st==='ok')`, 20000);
want('2 開「AIB 夥伴」一席成功', opened, JSON.stringify(await ev(`S.open.map(o=>o.code+':'+o.st+(o.err?':'+o.err:''))`)));
await until(`!!(${CD}) && !!${CD}.querySelector('#inp')`, 15000); await zz(2500);
await shot('2-opened');
const N = await ev(`S.open.filter(o=>o.st==='ok').length`);

// 3 不 @
await ev(`(()=>{const i=${CD}.querySelector('#inp');i.focus();i.value='新用戶第一句,沒有點名';i.dispatchEvent(new Event('input',{bubbles:true}));return 1})()`); await zz(800);
const hint = await ev(`(${CD}.body.innerText.match(/會送給全部 \\d+ 位/)||[''])[0]`);
want(`3a 輸入框下面寫「會送給全部 ${N} 位」`, hint === `會送給全部 ${N} 位`, hint);
await shot('3a-typed');
await ev(`${CD}.querySelector('[data-send]').click()`); await zz(4000);
const said = await ev(`(${CD}.body.innerText.match(/已送給[^\\n]*/)||[''])[0]`);
want(`3b 提示列「已送給全部 ${N} 位」`, said.startsWith(`已送給全部 ${N} 位`), said);
let p = await lastPost(); for (let i = 0; i < 10 && !(p && (p.calls || []).some((x) => x.state === 'received')); i++) { await zz(1000); p = await lastPost(); }
const live = (await ev(`S.open.filter(o=>o.st==='ok').map(o=>R40_FULL[o.code])`)) || [];
want('3c thread 那則 to = 在場全部的席', !!p && p.body === '新用戶第一句,沒有點名' && live.length > 0 && live.every((id) => (p.to || []).includes('seat:' + id)), p ? 'to=' + JSON.stringify(p.to) : '沒有貼文');
want('3d 替身收到(calls received)', !!p && (p.calls || []).some((x) => x.state === 'received'), p ? JSON.stringify((p.calls || []).map((x) => x.state)) : '');
await zz(2500);
const askCard = await ev(`/已讀 \\d+\\/\\d+/.test(${CD}.querySelector('.gz-l')?.innerText||'')`);
want('3e 一般泡泡,不是遇事不決卡(沒有「已讀 x/y」)', askCard === false);
await shot('3b-sent');

// 4 @ 選單點「AIB 夥伴」
await ev(`(()=>{const i=${CD}.querySelector('#inp');i.focus();i.value='@';i.setSelectionRange(1,1);i.dispatchEvent(new Event('input',{bubbles:true}));return 1})()`); await zz(1200);
await shot('4a-at-menu');
const picked = await ev(`(()=>{const d=${CD};const b=[...d.querySelectorAll('#atpop [data-seat]')].find(x=>/AIB 夥伴/.test(x.getAttribute('aria-label')||x.innerText));if(!b)return 'no item';for(const ty of ['pointerdown','mousedown','pointerup','mouseup'])b.dispatchEvent(new MouseEvent(ty,{bubbles:true}));b.click();return d.querySelector('#inp').value})()`);
// Andy 12-15:點一下只是選取(可多選),Enter 才補名字
await zz(300); await s('Input.dispatchKeyEvent', { type: 'rawKeyDown', key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13 }); await s('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13 });
await zz(600);
await ev(`(()=>{const i=${CD}.querySelector('#inp');i.value=i.value.replace(/\\s*$/,' ')+'這句點名';i.dispatchEvent(new Event('input',{bubbles:true}));return 1})()`); await zz(600);
const typed = await ev(`${CD}.querySelector('#inp').value`);
await ev(`${CD}.querySelector('[data-send]').click()`); await zz(4000);
const said2 = await ev(`(${CD}.body.innerText.match(/已送給[^\\n]*|沒有 @ 到[^\\n]*/)||[''])[0]`);
const p2 = await lastPost();
want('4 從 @ 選單點「AIB 夥伴」送得出去,to 只有那一席', !!p2 && p2.body === typed && (p2.to || []).length === 1, `選單補的:${JSON.stringify(picked)};送出:${JSON.stringify(typed)};提示列:${said2};to=${JSON.stringify(p2 && p2.to)}`);
await shot('4b-at-sent');

// 5 重新整理
await s('Page.reload'); await zz(3000);
await until(`typeof S!=='undefined' && S.v==='main'`, 15000);
await ev(`(document.querySelector('[data-tab=talk]')||{click(){}}).click()`); await zz(500);
await ev(`(()=>{if(typeof to==='function')to('talk');return 1})()`);
const back = await until(`!!(${CD}) && (${CD}.querySelector('.gz-l')?.innerText||'').includes('新用戶第一句') && S.open.length>0 && !document.body.innerText.includes('還沒有開 AI')`, 20000);
want('5 重新整理後共同對話還在(席、剛才的句子)', back, JSON.stringify(await ev(`({open:S.open.map(o=>o.code+':'+o.st),noai:document.body.innerText.includes('還沒有開 AI')})`)));
await zz(1000); await shot('5-reloaded');

// 6 不存在的人格
const before = acts.filter((a) => a.type === 'seat_open').length;
await ev(`(()=>{const a=D.people[0];openAll([{u:'zz-no-such-persona',n:'不存在的人格',seat:'new',brand:'claude',model:'',brain:'',role:'',pj:''}]);return 1})()`);
const bad = await until(`S.open.some(o=>o.n==='不存在的人格'&&o.st==='bad')`, 15000);
await zz(800);
const badTxt = await ev(`document.body.innerText.includes('沒開成 · 按一下重試')`);
want('6a 不存在的人格 →「沒開成 · 按一下重試」', bad && badTxt === true, JSON.stringify(await ev(`S.open.filter(o=>o.n==='不存在的人格').map(o=>o.st+':'+(o.err||''))`)));
await shot('6a-bad');
const n1 = acts.filter((a) => a.type === 'seat_open').length;
await ev(`(()=>{const o=S.open.find(o=>o.n==='不存在的人格');const b=document.querySelector('[data-room="'+o.k+'"]');if(!b)return 'no button';b.click();return 1})()`);
await zz(4000);
const n2 = acts.filter((a) => a.type === 'seat_open').length;
want('6b 按一下重試 → 真的再送一次 seat_open', n2 > n1, `seat_open 次數:開之前 ${before}、第一次後 ${n1}、按重試後 ${n2};現在 ${JSON.stringify(await ev(`S.open.filter(o=>o.n==='不存在的人格').map(o=>o.st+':'+(o.err||''))`))}`);
await shot('6b-retry');
want('7 沒有 CSP 擋下、沒有未接住的錯', !csp.length && !errs.length, [...csp, ...errs].slice(0, 4).join(' | '));
const health = await (await fetch(BASE + '/api/v1/health')).json();
fs.writeFileSync(`${out}/newuserwalk.json`, JSON.stringify({ aibd: acc.aibd, label: health.local_label, preview: health.preview, res }, null, 1));
console.log(`aibd ${health.local_label} · preview ${health.preview}`); console.log(res.join('\n'));
ws.close(); c.kill(); await zz(300); try { fs.rmSync(prof, { recursive: true, force: true }); } catch {}
process.exit(res.some((x) => x.startsWith('FAIL')) ? 1 : 0);
