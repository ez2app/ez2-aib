// 在測試 aibd 的內建頁裡開一份 r40 html(同源、帶配對好的憑證),走 R40-0 的最小一圈,每步截圖。
// 用法: node realopen.mjs <r40 html> <acc.json(acc-up.mjs 產的)> <截圖資料夾>
// html 給 http 網址(r40proxy):產品 CSP 照常,這才算驗收。給檔案:document.write 換掉內建頁、要 Page.setBypassCSP,結果標「CSP 關掉」(aeb5c L1)。
import { spawn } from 'node:child_process';
import fs from 'node:fs';
// Andy 12-15 測試資源規矩 3:不管跑完、出錯、被中止,開過的瀏覽器都關掉
const KIDS = new Set();
for (const ev of ['exit', 'SIGINT', 'SIGTERM', 'uncaughtException', 'unhandledRejection']) process.on(ev, (e) => { for (const k of KIDS) { try { k.kill(); } catch {} } if (ev !== 'exit') { if (e && e.stack) console.error(e.stack); process.exit(1); } });
const [html, accFile, out] = process.argv.slice(2);
const acc = JSON.parse(fs.readFileSync(accFile, 'utf8')), cred = fs.readFileSync(acc.cred, 'utf8').trim();
fs.mkdirSync(out, { recursive: true });
const CHROME = process.env.R40_CHROME || (process.env.HOME || '') + '/.cache/puppeteer/chrome-headless-shell/mac_arm-150.0.7871.24/chrome-headless-shell-mac-arm64/chrome-headless-shell';
const PORT = Number(process.env.R40_CDP_PORT || 9499), prof = fs.mkdtempSync('/tmp/r40real-prof-');
const c = spawn(CHROME, ['--headless', '--disable-gpu', `--user-data-dir=${prof}`, `--remote-debugging-port=${PORT}`, '--lang=zh-TW', 'about:blank'], { stdio: 'ignore' }); KIDS.add(c);
const zz = (ms) => new Promise((r) => setTimeout(r, ms));
let t; for (let i = 0; i < 40 && !t; i++) { await zz(250); try { t = (await (await fetch(`http://127.0.0.1:${PORT}/json`)).json()).find((x) => x.type === 'page'); } catch {} }
const ws = new WebSocket(t.webSocketDebuggerUrl); await new Promise((r) => { ws.onopen = r; });
let n = 0; const w = {}, errs = [], logs = [], ok = [];
ws.onmessage = (m) => { const d = JSON.parse(m.data); if (d.id) w[d.id]?.(d); else if (d.method === 'Runtime.exceptionThrown') errs.push(d.params.exceptionDetails.exception?.description?.slice(0, 300)); else if (d.method === 'Log.entryAdded' && /Content Security Policy|Refused/.test(d.params.entry.text)) logs.push('csp ' + d.params.entry.text.slice(0, 300)); else if (d.method === 'Runtime.consoleAPICalled' && /warn|error/.test(d.params.type)) logs.push(d.params.type + ' ' + d.params.args.map((a) => a.value ?? a.description).join(' ').slice(0, 300)); };
const s = (method, params = {}) => new Promise((r) => { w[++n] = r; ws.send(JSON.stringify({ id: n, method, params })); });
const ev = async (e) => { const r = await s('Runtime.evaluate', { expression: e, awaitPromise: true, returnByValue: true }); if (r.result.exceptionDetails) errs.push(e.slice(0, 100) + ' => ' + r.result.exceptionDetails.exception?.description?.slice(0, 200)); return r.result.result?.value; };
const shot = async (k) => { const r = await s('Page.captureScreenshot', { format: 'png' }); fs.writeFileSync(`${out}/${k}.png`, Buffer.from(r.result.data, 'base64')); };
const want = async (k, e) => ok.push(((await ev(e)) ? 'ok   ' : 'FAIL ') + k);
const cl = (q) => ev(`(()=>{const e=document.querySelector(${JSON.stringify(q)});if(!e)throw new Error('missing '+${JSON.stringify(q)});e.click();return 1})()`);
const CD = "document.querySelector('#chat iframe').contentDocument";
await s('Runtime.enable'); await s('Page.enable'); if (!/^https?:/.test(html)) await s('Page.setBypassCSP', { enabled: true });
await s('Emulation.setDeviceMetricsOverride', { width: 1440, height: 846, deviceScaleFactor: 1, mobile: false });
// html 是 http(s) 網址(例如 r40proxy 的 /r40/shell.html):直接開那一頁(先在同源放憑證);是檔案:在內建頁裡 document.write
if (/^https?:/.test(html)) {
  await s('Log.enable');
  await s('Page.navigate', { url: new URL('/r40/r40-st.js', html).href }); await zz(800);
  await ev(`sessionStorage.setItem('aib.page_credential', ${JSON.stringify(cred)});1`);
  await s('Page.navigate', { url: html }); await zz(6000);
} else {
  await s('Page.navigate', { url: acc.url }); await zz(1500);
  await ev(`sessionStorage.setItem('aib.page_credential', ${JSON.stringify(cred)});1`);
  const H = fs.readFileSync(html, 'utf8');
  await ev(`document.open();document.write(${JSON.stringify(H)});document.close();1`); await zz(5000);
}
await want('real data loaded (personas, projects)', `(typeof R40DATA!=='undefined'?R40DATA.loaded()?.ok===true:!!window.r40data) && D.people.length>0 && D.projects.length>0`);
await want('fake login skipped: main view', `S.v==='main'`);
await want('no fake project date: shows —', `D.projects.every(p=>p.d==='—'&&p.k==='—')`);
await shot('r0-1-main');
await ev(`to('proj');1`); await zz(400); await shot('r0-2-proj');
await want('project cards are the real ones', `document.querySelectorAll('.grid .pj').length>=D.projects.length`);
await ev(`to('ai');1`); await zz(400); await shot('r0-3-ai');
// 勾兩位有開著的席的人格,全部打開
const two = await ev(`JSON.stringify(S.A.filter(a=>a.s.some(x=>!x.old)).slice(0,2).map(a=>a.u))`);
await ev(`(()=>{for(const u of ${two})S.as.add(u);draw();return 1})()`); await zz(300);
await ev(`A.openall();1`); await zz(3000);
await want('opened seats are ok (real seat_open / existing)', `S.open.length>=2&&S.open.every(o=>o.st==='ok')`);
await want('codes are real seats', `S.open.every(o=>!!R40_FULL[o.code])`);
await zz(4000); await shot('r0-4-talk');
console.log('seats in chat vs ok:', await ev(`[document.querySelector('#chat iframe').contentWindow.__SEATS.map(s=>s.id).join(),S.open.filter(o=>o.st==='ok').map(o=>o.code).join(),S.open.length].join(' | ')`)); await want('every opened seat is in the chat (add message handled)', `document.querySelector('#chat iframe').contentWindow.__SEATS.length===S.open.filter(o=>o.st==='ok').length`);
await want('chat frame on real data: thread opened, no fake reply', `!!document.querySelector('#chat iframe') && !(${CD}.querySelector('.tl')?.innerText||'').includes('預覽的假回覆')`);
// 在共同對話送一句(不 @,只寫進對話)
await ev(`(()=>{const d=${CD},i=d.querySelector('#inp');i.value='R40-0 試送一句';i.dispatchEvent(new Event('input',{bubbles:true}));const w=d.defaultView;i.dispatchEvent(new w.KeyboardEvent('keydown',{key:'Enter',code:'Enter',keyCode:13,metaKey:true,bubbles:true}));return 1})()`); await zz(5000);
await shot('r0-5-sent');
const thr = await (await fetch(acc.url + 'api/v1/threads', { headers: { authorization: 'Bearer ' + cred } })).json();
const tid = (thr.threads || []).find((x) => x.title === '共同對話')?.thread_id;
const posts = tid ? (await (await fetch(acc.url + 'api/v1/threads/' + tid, { headers: { authorization: 'Bearer ' + cred } })).json()).posts || [] : [];
ok.push((posts.some((p) => p.body === 'R40-0 試送一句') ? 'ok   ' : 'FAIL ') + 'the line reached aibd (thread ' + tid + ', ' + posts.length + ' posts)');
await want('the line shows in the group from aibd', `${CD}.body.textContent.includes('R40-0 試送一句')`);
// 開一位沒有席的人格:真的 seat_open 開新席(假 provider,不花額度)
const nu = await ev(`(S.A.find(a=>!a.s.length)||{}).u||''`);
const before = (await (await fetch(acc.url + 'api/v1/seats', { headers: { authorization: 'Bearer ' + cred } })).json()).seats.length;
await ev(`(()=>{to('ai');S.as.add(${JSON.stringify(nu)});draw();A.openall();return 1})()`); await zz(5000);
const after = (await (await fetch(acc.url + 'api/v1/seats', { headers: { authorization: 'Bearer ' + cred } })).json()).seats.length;
ok.push((after === before + 1 ? 'ok   ' : 'FAIL ') + `new seat opened in aibd (${before} → ${after}, persona ${nu})`);
await want('new seat shows with its real code', `(()=>{const o=S.open[S.open.length-1];return o.st==='ok'&&!!R40_FULL[o.code]})()`);
await shot('r0-6-newseat');
await want('models: providers with no real list show —', `Object.values(MODELS).every(L=>L.length>0)&&MODELS.claude[0][1]==='—'`);
await want('gauge: memory and disk from /host, cpu not drawn', `(()=>{const w=document.querySelector('#chat iframe').contentWindow,R=w.__RES;return R&&R.mem.length===1&&R.disk.length===1&&R.cpu.length===0})()`);
const MODE = /^https?:/.test(html) ? 'http,產品 CSP 照常' : 'document.write,CSP 關掉(Page.setBypassCSP;只當開發用,不算驗收)';
console.log('mode:', MODE); fs.writeFileSync(`${out}/realopen.json`, JSON.stringify({ mode: MODE, html, ok, errors: errs, logs }, null, 1));
console.log(ok.join('\n')); console.log('errors:', errs.length, errs.join('\n')); console.log('warn/error logs:', logs.length, logs.slice(0, 12).join('\n'));
ws.close(); c.kill(); await zz(300); try { fs.rmSync(prof, { recursive: true, force: true }); } catch {}
process.exit(ok.some((x) => x.startsWith('FAIL')) || errs.length ? 1 : 0);
