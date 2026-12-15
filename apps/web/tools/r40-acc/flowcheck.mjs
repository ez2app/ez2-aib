// 流程層(C 層)驗收:b58db 驗 aeb5c 寫的 r40-flow-data.js(DESIGN-r40-flowdata-aeb5c-1215「會怎麼驗」第 2、3 點;9ad07 分工「流程層你跑、你判」)
// 用法: node flowcheck.mjs <acc.json> <頁面根網址(r40proxy http://127.0.0.1:7472 或 release 內建頁)> <截圖夾>
// 1. 在測試 aibd 造一個 3 層的專案(dev_flow_project_create + dev_flow_item_add:A、A 底下 A1、A1 底下 A1a,再一個 B)
// 2. 開 /r40/flow.html?project=<id>(產品 CSP):r40flow.R.tree 的名字、層次要和 GET projects/{id}/tree 的 rows 一樣
// 3. 頁面上每一格 data-todo 的鍵都要在 r40flow.TODO;頁面不能出現 r40b 假資料的字
// 4. 沒有 CSP 擋下、沒有未接住的錯
import { spawn } from 'node:child_process';
import fs from 'node:fs';
// Andy 12-15 測試資源規矩 3:不管跑完、出錯、被中止,開過的瀏覽器都關掉
const KIDS = new Set();
for (const ev of ['exit', 'SIGINT', 'SIGTERM', 'uncaughtException', 'unhandledRejection']) process.on(ev, (e) => { for (const k of KIDS) { try { k.kill(); } catch {} } if (ev !== 'exit') { if (e && e.stack) console.error(e.stack); process.exit(1); } });
const [accFile, root, out] = process.argv.slice(2);
if (!accFile || !root || !out) { console.error('用法: node flowcheck.mjs <acc.json> <頁面根網址> <截圖夾>'); process.exit(2); }
const acc = JSON.parse(fs.readFileSync(accFile, 'utf8')), cred = fs.readFileSync(acc.cred, 'utf8').trim(), BASE = acc.url.replace(/\/$/, ''), ROOT = root.replace(/\/$/, '');
fs.mkdirSync(out, { recursive: true });
const zz = (ms) => new Promise((r) => setTimeout(r, ms));
const H = { authorization: 'Bearer ' + cred, 'content-type': 'application/json', origin: BASE };
const act = async (b) => { const r = await fetch(BASE + '/api/v1/act', { method: 'POST', headers: H, body: JSON.stringify(b) }); return [r.status, await r.json().catch(() => ({}))]; };
const get = async (p) => (await fetch(BASE + p, { headers: H })).json();
const res = [], want = (k, v, why = '') => res.push((v ? 'ok   ' : 'FAIL ') + k + (why && !v ? ' — ' + why : ''));
const run = Date.now().toString(36);

// 1. 造專案
const [s0, p] = await act({ type: 'dev_flow_project_create', name: '流程驗收 ' + run, idem_key: 'fc-p-' + run });
const pid = p.project_id || p.id || p.project?.id;
want('造專案', s0 < 300 && !!pid, s0 + ' ' + JSON.stringify(p).slice(0, 200));
let nk = 0;
const add = async (name, parent) => { const [st, j] = await act({ type: 'dev_flow_item_add', project: pid, ...(parent ? { parent } : {}), name, how_to_test: '打開看 ' + name, idem_key: 'fc-i-' + run + '-' + ++nk }); if (st >= 300) want('加項 ' + name, false, st + ' ' + (j.code || j.error)); return j.item_id || j.id || j.item?.id; };
const a = await add('甲 外層'), a1 = await add('甲一 中層', a), a1a = await add('甲一a 內層', a1), b = await add('乙 外層');
want('加了 4 項(3 層)', !!(a && a1 && a1a && b));
const tree = await get(`/api/v1/dev-flow/projects/${pid}/tree`);
fs.writeFileSync(`${out}/tree-api.json`, JSON.stringify(tree, null, 1));

// 2. 開頁
const CHROME = process.env.R40_CHROME || (process.env.HOME || '') + '/.cache/puppeteer/chrome-headless-shell/mac_arm-150.0.7871.24/chrome-headless-shell-mac-arm64/chrome-headless-shell';
const prof = fs.mkdtempSync('/tmp/r40flow-prof-'), PORT = Number(process.env.R40_CDP_PORT || 9491);
const c = spawn(CHROME, ['--headless', '--disable-gpu', `--user-data-dir=${prof}`, `--remote-debugging-port=${PORT}`, '--lang=zh-TW', 'about:blank'], { stdio: 'ignore' }); KIDS.add(c);
let t; for (let i = 0; i < 40 && !t; i++) { await zz(250); try { t = (await (await fetch(`http://127.0.0.1:${PORT}/json`)).json()).find((x) => x.type === 'page'); } catch {} }
const ws = new WebSocket(t.webSocketDebuggerUrl); await new Promise((r) => (ws.onopen = r));
let n = 0; const w = {}, csp = [], errs = [];
ws.onmessage = (m) => { const x = JSON.parse(m.data); if (x.id) w[x.id]?.(x); if (x.method === 'Runtime.exceptionThrown') errs.push(x.params.exceptionDetails.exception?.description?.split('\n')[0] || x.params.exceptionDetails.text); if (x.method === 'Log.entryAdded' && /Content Security Policy/.test(x.params.entry.text)) csp.push(x.params.entry.text.slice(0, 160)); };
const s = (method, params = {}) => new Promise((r) => { w[++n] = r; ws.send(JSON.stringify({ id: n, method, params })); });
const ev = async (e) => { const r = await s('Runtime.evaluate', { expression: e, awaitPromise: true, returnByValue: true }); return r.result?.exceptionDetails ? { err: r.result.exceptionDetails.exception?.description || r.result.exceptionDetails.text } : r.result?.result?.value; };
await s('Runtime.enable'); await s('Log.enable'); await s('Page.enable');
await s('Emulation.setDeviceMetricsOverride', { width: 1440, height: 846, deviceScaleFactor: 1, mobile: false });
await s('Page.navigate', { url: ROOT + '/r40/r40-st.js' }); await zz(600);
await ev(`sessionStorage.setItem('aib.page_credential', ${JSON.stringify(cred)});1`);
await s('Page.navigate', { url: `${ROOT}/r40/flow.html?project=${pid}` });
let ready = false; for (let i = 0; i < 60 && !ready; i++) { await zz(500); ready = await ev(`!!(window.r40flow && r40flow.R && r40flow.R.tree && document.body && document.body.innerText.length > 50)`); }
await zz(2500);
want('流程頁讀完(r40flow.R 有樹)', ready === true);
await s('Page.captureScreenshot', { format: 'png' }).then((r) => fs.writeFileSync(`${out}/flow-top.png`, Buffer.from(r.result.data, 'base64')));
// 八段全部打開再截整頁
await ev(`(()=>{for(const b of document.querySelectorAll('button.sh[aria-expanded="false"]'))b.click();return 1})()`); await zz(1500);
const full = await ev(`Math.ceil(Math.max(document.documentElement.scrollHeight, document.body.scrollHeight))`);
await s('Page.captureScreenshot', { format: 'png', captureBeyondViewport: true, clip: { x: 0, y: 0, width: 1440, height: Math.min(full || 846, 12000), scale: 1 } }).then((r) => fs.writeFileSync(`${out}/flow-${pid}.png`, Buffer.from(r.result.data, 'base64')));

// 樹:頁面的 R.tree 攤平成 [層, 名字],和 API rows 依 parent / ord 攤平的比
const pageTree = await ev(`(()=>{const L=[];const go=(xs,d)=>{for(const x of xs||[]){L.push([d,String(x.name||'')]);go(x.kids,d+1)}};const T=r40flow.R.tree;go(Array.isArray(T)?T:(T&&T.kids)||[T],0);return L})()`);
const rows = tree.rows || tree.items || tree.nodes || [];
const kids = (pa) => rows.filter((r) => (r.parent || null) === pa).sort((x, y) => (x.ord ?? 0) - (y.ord ?? 0));
const apiTree = []; const walk = (pa, d) => { for (const r of kids(pa)) { apiTree.push([d, String(r.name || r.title || '')]); walk(r.id, d + 1); } }; walk(null, 0);
fs.writeFileSync(`${out}/tree-cmp.json`, JSON.stringify({ page: pageTree, api: apiTree }, null, 1));
const norm = (L) => (Array.isArray(L) ? L : []).filter(([, nm]) => nm).map(([d, nm]) => d + ':' + nm);
const an = norm(apiTree), base = Array.isArray(pageTree) && pageTree.length ? Math.min(...pageTree.map((x) => x[0])) : 0;
const pn0 = (Array.isArray(pageTree) ? pageTree : []).filter(([, nm]) => nm).map(([d, nm]) => (d - base) + ':' + nm);
want('頁面的樹 = API 的樹(名字、順序、層次;至少 4 項)', an.length >= 4 && JSON.stringify(pn0) === JSON.stringify(an), `頁面 ${JSON.stringify(pn0)} / API ${JSON.stringify(an)}`);
const shown = await ev(`['甲 外層','甲一 中層','甲一a 內層','乙 外層'].filter(x=>!document.body.innerText.includes(x))`);
want('四項的名字都畫在頁面上', Array.isArray(shown) && !shown.length, '沒看到:' + JSON.stringify(shown));

// 3. 「—」的鍵、假字
const keys = await ev(`[...new Set([...document.querySelectorAll('[data-todo]')].map(e=>e.dataset.todo))]`);
const TK = await ev(`Object.keys(r40flow.TODO||{})`);
const stray = (keys || []).filter((k) => !(TK || []).includes(k));
want('頁面的 data-todo 都在 r40flow.TODO', Array.isArray(keys) && !stray.length, '不在表裡:' + stray.join('、'));
const txt = await ev(`document.body.innerText`);
const dashes = (String(txt).match(/—/g) || []).length, marked = await ev(`document.querySelectorAll('[data-todo]').length`);
// 「後端沒有」= data-todo(可以按);「真的沒有值」(沒組隊、沒有預計、總綱沒有編號)= 純「—」,aeb5c 12-15 這樣分。純的逐一列出來給人判,不算紅
const plain = await ev(`(()=>{const w=document.createTreeWalker(document.body,4),o=[];for(let n=w.nextNode();n;n=w.nextNode())if(n.data.includes('—')&&!n.parentElement.closest('[data-todo]')){const p=n.parentElement.closest('div,td,li,button')||n.parentElement;o.push(p.innerText.replace(/\\s+/g,' ').slice(0,60))}return o})()`);
want('有「後端沒有」的格子是 data-todo(按下去說還沒接上)', marked > 0, `data-todo ${marked} 個`);
res.push(`note 純「—」(真的沒有值,要人看一眼是不是):${(plain || []).length} 個 — ${(plain || []).join(' | ')}`);
want('沒有 NaN / undefined / null 字樣', !/\bNaN\b|\bundefined\b|\bnull\b/.test(txt), (String(txt).match(/.{0,12}(NaN|undefined|null).{0,8}/g) || []).slice(0, 4).join(' | '));
want('沒有空的標籤(「最近:,」這種)', !/[::]\s*[,,]/.test(txt), (String(txt).match(/.{0,8}[::]\s*[,,].{0,8}/g) || []).slice(0, 4).join(' | '));
const FAKE = ['流程簡化「完成」這一站', '9ad07', 'b58db', 'aeb5c', '39ac5', 'afb95', 'r40b', '00.Ez2_圖庫'];
const fake = await ev(`${JSON.stringify(FAKE)}.filter(x=>document.body.innerText.includes(x))`);
want('頁面沒有 r40b 假資料的字', Array.isArray(fake) && !fake.length, JSON.stringify(fake));
want('沒有 CSP 擋下、沒有未接住的錯', !csp.length && !errs.length && !(await ev('(r40flow.errors||[]).length')), [...csp, ...errs].slice(0, 3).join(' | ') + ' ' + JSON.stringify(await ev('r40flow.errors')));

fs.writeFileSync(`${out}/flowcheck.json`, JSON.stringify({ project: pid, root: ROOT, todoKeys: keys, res }, null, 1));
console.log(`專案 ${pid} · 頁面 ${ROOT}`); console.log(res.join('\n'));
ws.close(); c.kill(); await zz(300); try { fs.rmSync(prof, { recursive: true, force: true }); } catch {}
process.exit(res.some((x) => x.startsWith('FAIL')) ? 1 : 0);
