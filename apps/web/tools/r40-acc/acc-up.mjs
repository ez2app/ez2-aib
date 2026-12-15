// 起一個驗收用的獨立 aibd、配對一頁、灌種子資料(b58db 12-15,MAP-r40b-real §3)
// 用法: node acc-up.mjs <aibd 執行檔> <aibd-fake-provider> [--port 7461] [--dir /tmp/r40acc] [--seed data.json] [--keep]
// - 全部在 --dir 底下:AIBD_DATA_DIR=<dir>/data、HOME=<dir>/home;不讀、不碰這台正在用的 aibd
// - 五家 AI 指令(claude codex copilot grok agy)都指到 aibd-fake-provider:開席、對話不花任何帳號額度
// - 配對走 AIBD_PAIRING=terminal-unverified(弱配對,只用在這個測試資料夾):ctl web 出碼 → headless 頁送出 → 這支回 y
// - 種子:人格卡照抄這台的 ~/.ez2-aib/identity/cards.json(只讀);專案、席照 data.json(r40b 的快照)
// 產出 <dir>/acc.json:{url, port, pid, cred(檔名), seeded}
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const A = process.argv.slice(2), opt = (k, d) => { const i = A.indexOf(k); return i < 0 ? d : A[i + 1]; };
const [AIBD, FAKE] = A;
if (!AIBD || !FAKE || !fs.existsSync(AIBD) || !fs.existsSync(FAKE)) { console.error('用法: node acc-up.mjs <aibd> <aibd-fake-provider> [--port N] [--dir D] [--seed data.json]'); process.exit(2); }
const PORT = Number(opt('--port', 7461)), DIR = path.resolve(opt('--dir', '/tmp/r40acc')), SEED = opt('--seed', '');
if (!DIR.startsWith('/tmp/')) { console.error('--dir 要在 /tmp 底下'); process.exit(2); }
const CHROME = process.env.R40_CHROME || '/Users/andyimkt/.cache/puppeteer/chrome-headless-shell/mac_arm-150.0.7871.24/chrome-headless-shell-mac-arm64/chrome-headless-shell';
const zz = (ms) => new Promise((r) => setTimeout(r, ms));
const BASE = `http://127.0.0.1:${PORT}`;

// 1. 乾淨的資料夾
fs.rmSync(DIR, { recursive: true, force: true });
for (const d of ['data', 'home/.ez2-aib/identity', 'bin']) fs.mkdirSync(path.join(DIR, d), { recursive: true });
for (const p of ['claude', 'codex', 'copilot', 'grok', 'agy']) fs.symlinkSync(path.resolve(FAKE), path.join(DIR, 'bin', p));
const cards = path.join(os.homedir(), '.ez2-aib/identity/cards.json');
if (fs.existsSync(cards)) fs.copyFileSync(cards, path.join(DIR, 'home/.ez2-aib/identity/cards.json'));
// 假的登入記號(aibd 開席前看 HOME 裡有沒有登入檔,S/workspace.rs:104):只在測試 HOME,內容是空的,假 provider 不讀它
fs.writeFileSync(path.join(DIR, 'home/.claude.json'), JSON.stringify({ oauthAccount: {} }));
for (const d of ['.codex', '.grok']) { fs.mkdirSync(path.join(DIR, 'home', d), { recursive: true }); fs.writeFileSync(path.join(DIR, 'home', d, 'auth.json'), '{}'); }
const ENV = { PATH: `${DIR}/bin:/usr/bin:/bin`, HOME: `${DIR}/home`, AIBD_DATA_DIR: `${DIR}/data`, AIBD_BIND: `127.0.0.1:${PORT}`, AIBD_PAIRING: 'terminal-unverified', LANG: 'zh_TW.UTF-8' };

// 2. 起 aibd(背景,留著給走查用;要停:kill <pid>)
const log = fs.openSync(path.join(DIR, 'aibd.out'), 'a');
const d = spawn(path.resolve(AIBD), [], { env: ENV, cwd: DIR, stdio: ['ignore', log, log], detached: true });
d.unref();
let up = false;
for (let i = 0; i < 60 && !up; i++) { await zz(250); try { up = (await fetch(BASE + '/api/v1/health')).ok; } catch {} }
if (!up) { console.error('aibd 沒起來,看 ' + DIR + '/aibd.out'); process.exit(1); }

// 3. 配對:ctl web 出碼,headless 頁送出,這裡回 y
const ctl = spawn(path.resolve(AIBD), ['ctl', 'web', '--no-open'], { env: ENV, cwd: DIR, stdio: ['pipe', 'pipe', 'pipe'] });
let said = '', url = '';
const seen = (b) => { said += b; const m = said.match(/Open (http:\/\/\S+#code=\S+)/); if (m) url = m[1]; if (/\[y\/N\]|y\/N|\(y\/n\)/i.test(said) && !ctl.answered) { ctl.answered = true; ctl.stdin.write('y\n'); } };
ctl.stdout.on('data', seen); ctl.stderr.on('data', seen);
for (let i = 0; i < 40 && !url; i++) await zz(250);
if (!url) { console.error('ctl web 沒給網址:\n' + said); process.exit(1); }
const prof = fs.mkdtempSync('/tmp/r40acc-prof-');
const CDP = Number(process.env.R40_CDP_PORT || 9498);
const c = spawn(CHROME, ['--headless', '--disable-gpu', `--user-data-dir=${prof}`, `--remote-debugging-port=${CDP}`, 'about:blank'], { stdio: 'ignore' });
let t; for (let i = 0; i < 40 && !t; i++) { await zz(250); try { t = (await (await fetch(`http://127.0.0.1:${CDP}/json`)).json()).find((x) => x.type === 'page'); } catch {} }
const ws = new WebSocket(t.webSocketDebuggerUrl); await new Promise((r) => { ws.onopen = r; });
let n = 0; const w = {}; ws.onmessage = (m) => { const x = JSON.parse(m.data); if (x.id) w[x.id]?.(x); };
const s = (method, params = {}) => new Promise((r) => { w[++n] = r; ws.send(JSON.stringify({ id: n, method, params })); });
const ev = async (e) => (await s('Runtime.evaluate', { expression: e, awaitPromise: true, returnByValue: true })).result.result?.value;
await s('Page.navigate', { url }); await zz(2500);
await ev(`document.querySelector('#pairf')?.requestSubmit()`);
let cred = '';
for (let i = 0; i < 80 && !cred; i++) { await zz(250); cred = await ev(`sessionStorage.getItem('aib.page_credential')||''`); }
ws.close(); c.kill(); ctl.kill();
if (!cred) { console.error('配對沒成功。ctl 說:\n' + said); process.exit(1); }
const credFile = path.join(DIR, 'cred'); fs.writeFileSync(credFile, cred, { mode: 0o600 });

// 4. 種子
const H = { authorization: 'Bearer ' + cred, 'content-type': 'application/json', origin: BASE };
const act = async (b) => { const r = await fetch(BASE + '/api/v1/act', { method: 'POST', headers: H, body: JSON.stringify(b) }); return [r.status, await r.json().catch(() => ({}))]; };
const seeded = { projects: 0, seats: 0, errors: [] };
{ const [st, j] = await act({ type: 'plugin_set', name: 'ai-dev-flow', on: true }); if (st >= 300) seeded.errors.push(['plugin', 'ai-dev-flow', st, j.code || j.error]); }
if (SEED) {
  const D = JSON.parse(fs.readFileSync(SEED, 'utf8'));
  for (const p of (D.projects || []).slice().reverse()) { const [st, j] = await act({ type: 'dev_flow_project_create', name: p.t, idem_key: 'acc-p-' + p.id }); if (st < 300) seeded.projects++; else seeded.errors.push(['project', p.t, st, j.code || j.error]); }
  const on = (D.people || []).flatMap((p) => (p.s || []).filter((x) => x.on).map((x) => ({ u: p.u, m: x.m })));
  for (const o of on) { const prov = /^gpt|codex/.test(o.m) ? 'codex' : 'claude'; const [st, j] = await act({ type: 'seat_open', provider: prov, mode: 'safe', persona_uid: o.u, model: o.m, idem_key: 'acc-' + o.u + '-' + seeded.seats + '-' + seeded.errors.length }); if (st < 300) seeded.seats++; else seeded.errors.push(['seat', o.u, st, j.code || j.error]); }
}
const pid = d.pid;
fs.writeFileSync(path.join(DIR, 'acc.json'), JSON.stringify({ url: BASE + '/', port: PORT, pid, cred: credFile, seeded }, null, 1));
console.log(JSON.stringify({ url: BASE + '/', pid, seeded }, null, 1));
try { fs.rmSync(prof, { recursive: true, force: true }); } catch {}
process.exit(0);
