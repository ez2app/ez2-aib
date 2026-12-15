// r40 入口實走(9ad07 12-15;b58db):打 acc-up --preview 起的獨立 aibd 的內建頁(不經 r40proxy),每條一個全新的 Chrome 設定檔。
// 用法: node entrywalk.mjs <acc.json> <截圖夾>
// A 沒權杖開 /r40/shell.html → 被送到 /?to=r40 的配對畫面 → 用配對碼配好 → 自動回 /r40/shell.html,讀到真資料
// B 從首頁 /#code= 配好(預覽版 health.preview=true)→ 直接進 /r40/shell.html
// C 首頁加 ?home=1 配好 → 留在首頁(r40Go 的出口)
// 配對碼照 aeb5c prelude QA_NAV 的做法:用啟動權杖 POST /api/v1/pair/codes,送出 #pairf,要短碼時用權杖確認。
import { spawn } from 'node:child_process';
import fs from 'node:fs';
// Andy 12-15 測試資源規矩 3:不管跑完、出錯、被中止,開過的瀏覽器都關掉
const KIDS = new Set();
for (const ev of ['exit', 'SIGINT', 'SIGTERM', 'uncaughtException', 'unhandledRejection']) process.on(ev, (e) => { for (const k of KIDS) { try { k.kill(); } catch {} } if (ev !== 'exit') { if (e && e.stack) console.error(e.stack); process.exit(1); } });
const [accFile, out] = process.argv.slice(2);
if (!accFile || !out) { console.error('用法: node entrywalk.mjs <acc.json> <截圖夾>'); process.exit(2); }
const acc = JSON.parse(fs.readFileSync(accFile, 'utf8')), BASE = acc.url.replace(/\/$/, ''), TOK = fs.readFileSync(acc.token, 'utf8').trim();
fs.mkdirSync(out, { recursive: true });
const CHROME = process.env.R40_CHROME || (process.env.HOME || '') + '/.cache/puppeteer/chrome-headless-shell/mac_arm-150.0.7871.24/chrome-headless-shell-mac-arm64/chrome-headless-shell';
const zz = (ms) => new Promise((r) => setTimeout(r, ms));
const res = [];
const want = (k, v, why = '') => { res.push((v ? 'ok   ' : 'FAIL ') + k + (why && !v ? ' — ' + why : '')); };

async function browser(port) {
  const prof = fs.mkdtempSync('/tmp/r40entry-prof-');
  const c = spawn(CHROME, ['--headless', '--disable-gpu', `--user-data-dir=${prof}`, `--remote-debugging-port=${port}`, '--lang=zh-TW', 'about:blank'], { stdio: 'ignore' }); KIDS.add(c);
  let t; for (let i = 0; i < 40 && !t; i++) { await zz(250); try { t = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((x) => x.type === 'page'); } catch {} }
  const ws = new WebSocket(t.webSocketDebuggerUrl); await new Promise((r) => (ws.onopen = r));
  let n = 0; const w = {}, csp = [], errs = [];
  ws.onmessage = (m) => { const x = JSON.parse(m.data); if (x.id) w[x.id]?.(x); if (x.method === 'Runtime.exceptionThrown') errs.push(x.params.exceptionDetails.exception?.description?.split('\n')[0] || x.params.exceptionDetails.text); if (x.method === 'Log.entryAdded' && /Content Security Policy/.test(x.params.entry.text)) csp.push(x.params.entry.text.slice(0, 160)); };
  const s = (method, params = {}) => new Promise((r) => { w[++n] = r; ws.send(JSON.stringify({ id: n, method, params })); });
  const ev = async (e) => { const r = await s('Runtime.evaluate', { expression: e, awaitPromise: true, returnByValue: true }); return r.result?.exceptionDetails ? undefined : r.result?.result?.value; };
  await s('Runtime.enable'); await s('Log.enable'); await s('Page.enable');
  await s('Emulation.setDeviceMetricsOverride', { width: 1440, height: 846, deviceScaleFactor: 1, mobile: false });
  const shot = async (k) => { const r = await s('Page.captureScreenshot', { format: 'png' }); fs.writeFileSync(`${out}/${k}.png`, Buffer.from(r.result.data, 'base64')); };
  const url = () => ev('location.pathname + location.search');
  const until = async (e, ms = 15000) => { for (let i = 0; i < ms / 250; i++) { if (await ev(e)) return true; await zz(250); } return false; };
  const close = async () => { ws.close(); c.kill(); await zz(300); try { fs.rmSync(prof, { recursive: true, force: true }); } catch {} };
  return { s, ev, shot, url, until, close, csp, errs };
}
const code = async () => (await (await fetch(BASE + '/api/v1/pair/codes', { method: 'POST', headers: { Authorization: 'Bearer ' + TOK, 'Content-Type': 'application/json' } })).json());
async function pair(b, pc) {
  if (!(await b.until(`!!document.querySelector('#pairf')`))) return false;
  await b.ev(`(()=>{const c=document.querySelector('#pcip');if(c&&!c.checked)c.click();document.querySelector('#pairf button[type=submit]').click();return 1})()`);
  let ok = await b.until(`!document.querySelector('#pairf') && !!sessionStorage.getItem('aib.page_credential')`, 20000);
  if (!ok && (await b.ev(`!!document.querySelector('.short')`))) {
    const sc = (await (await fetch(BASE + '/api/v1/pair/codes/' + pc.pair_id, { headers: { Authorization: 'Bearer ' + TOK } })).json()).short_code;
    await fetch(BASE + '/api/v1/pair/codes/' + pc.pair_id + '/confirm', { method: 'POST', headers: { Authorization: 'Bearer ' + TOK, 'Content-Type': 'application/json' }, body: JSON.stringify({ short_code: sc }) });
    ok = await b.until(`!!sessionStorage.getItem('aib.page_credential')`, 15000);
  }
  return ok;
}
const realShell = `location.pathname==='/r40/shell.html' && typeof S!=='undefined' && S.v==='main' && typeof D!=='undefined' && D.people.length>0 && D.projects.length>0`;

const health = await (await fetch(BASE + '/api/v1/health')).json();
want('aibd 是預覽版(health.preview=true)', health.preview === true, 'B 要預覽版');

// A
{
  const b = await browser(9481);
  await b.s('Page.navigate', { url: BASE + '/r40/shell.html' }); await zz(2500);
  const u1 = await b.url();
  want('A1 沒權杖開 /r40/shell.html → 被送到 /?to=r40', u1 === '/?to=r40', '停在 ' + u1);
  await b.shot('A1-pair-page');
  want('A2 那一頁是配對畫面(#pairf)', await b.until(`!!document.querySelector('#pairf') || !!document.querySelector('[data-pair],.pair')`, 8000));
  const pc = await code();
  await b.s('Page.navigate', { url: BASE + '/?to=r40#code=' + pc.code }); await zz(800);
  const ok = await pair(b, pc);
  want('A3 用配對碼配好', ok);
  want('A4 配好自動回 /r40/shell.html,讀到真資料、跳過模擬登入', await b.until(realShell, 20000), '在 ' + (await b.url()));
  await zz(1500); await b.shot('A4-shell');
  want('A5 沒有 CSP 擋下、沒有未接住的錯', !b.csp.length && !b.errs.length, [...b.csp, ...b.errs].slice(0, 3).join(' | '));
  await b.close();
}
// B
{
  const b = await browser(9482);
  const pc = await code();
  await b.s('Page.navigate', { url: BASE + '/#code=' + pc.code }); await zz(800);
  await b.shot('B1-home-pair');
  const ok = await pair(b, pc);
  want('B1 首頁配好', ok);
  want('B2 預覽版首頁配好 → 直接進 /r40/shell.html,讀到真資料', await b.until(realShell, 20000), '在 ' + (await b.url()));
  await zz(1500); await b.shot('B2-shell');
  // 重新整理不會又跳回配對
  await b.s('Page.reload'); await zz(3000);
  want('B3 重新整理還在外框(權杖留著)', await b.until(realShell, 15000), '在 ' + (await b.url()));
  want('B4 沒有 CSP 擋下、沒有未接住的錯', !b.csp.length && !b.errs.length, [...b.csp, ...b.errs].slice(0, 3).join(' | '));
  await b.close();
}
// C
{
  const b = await browser(9483);
  const pc = await code();
  await b.s('Page.navigate', { url: BASE + '/?home=1#code=' + pc.code }); await zz(800);
  const ok = await pair(b, pc);
  await zz(3000);
  const u = await b.url();
  want('C1 ?home=1 配好 → 留在首頁', ok && u.startsWith('/') && !u.startsWith('/r40/'), '在 ' + u);
  await b.shot('C1-home');
  await b.close();
}
const bad = res.filter((x) => x.startsWith('FAIL')).length;
fs.writeFileSync(`${out}/entrywalk.json`, JSON.stringify({ aibd: acc.aibd, base: BASE, preview: health.preview, label: health.local_label, res }, null, 1));
console.log(`aibd ${health.local_label} · ${BASE}`); console.log(res.join('\n')); console.log(bad ? `紅 ${bad}` : '全過');
process.exit(bad ? 1 : 0);
