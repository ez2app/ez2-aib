// 起一個驗收用的獨立 aibd、配對一頁、灌種子資料(b58db 12-15,MAP-r40b-real §3)
// 用法: node acc-up.mjs <aibd 執行檔> <aibd-fake-provider> [--port 7461] [--dir /tmp/r40acc] [--seed data.json] [--keep]
// - 全部在 --dir 底下:AIBD_DATA_DIR=<dir>/data、HOME=<dir>/home;不讀、不碰這台正在用的 aibd
// - 五家 AI 指令(claude codex copilot grok agy)都指到 aibd-fake-provider:開席、對話不花任何帳號額度
// - 配對走 AIBD_PAIRING=terminal-unverified(弱配對,只用在這個測試資料夾):ctl web 出碼 → headless 頁送出 → 這支回 y
// - 種子:人格卡、專案、席都照 data.json(r40b 的快照);不讀這台的人格卡(aeb5c L4)
// - AIBD_SESSION_POLICY 指到 bin/ 的替身,開的席真的在跑(aeb5c M5;寫法照 aeb5c start-aibd.mjs)
// - --seed 必填
// - --preview:AIBD_PREVIEW=1(當成預覽版:health.preview=true,首頁配好直接進 /r40/shell.html);不給 AIBD_SEAT_HOME:給了 aibd 會對席也設 AIBD_PREVIEW=1,替身(aibd-fake-provider)看到就走預覽分支、馬上結束(session.rs preview_seat_home);不給時席的 HOME 就是 aibd 的 HOME(測試 HOME)
// 產出 <dir>/acc.json:{url, port, pid, cred(檔名), seeded}
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const A = process.argv.slice(2), opt = (k, d) => { const i = A.indexOf(k); return i < 0 ? d : A[i + 1]; };
const [AIBD, FAKE] = A;
if (!AIBD || !FAKE || !fs.existsSync(AIBD) || !fs.existsSync(FAKE)) { console.error('用法: node acc-up.mjs <aibd> <aibd-fake-provider> [--port N] [--dir D] [--seed data.json]'); process.exit(2); }
const PREVIEW = A.includes('--preview'), PORT = Number(opt('--port', 7461)), DIR = path.resolve(opt('--dir', '/tmp/r40acc')), SEED = opt('--seed', '');
if (!DIR.startsWith('/tmp/')) { console.error('--dir 要在 /tmp 底下'); process.exit(2); }
const CHROME = process.env.R40_CHROME || (process.env.HOME || '') + '/.cache/puppeteer/chrome-headless-shell/mac_arm-150.0.7871.24/chrome-headless-shell-mac-arm64/chrome-headless-shell';
const zz = (ms) => new Promise((r) => setTimeout(r, ms));
const BASE = `http://127.0.0.1:${PORT}`;

// 1. 乾淨的資料夾
fs.rmSync(DIR, { recursive: true, force: true });
for (const d of ['data', 'home/.ez2-aib/identity', 'bin']) fs.mkdirSync(path.join(DIR, d), { recursive: true });
for (const p of ['claude', 'codex', 'copilot', 'grok', 'agy']) { fs.copyFileSync(path.resolve(FAKE), path.join(DIR, 'bin', p)); fs.chmodSync(path.join(DIR, 'bin', p), 0o755); }
// --empty:全新用戶(空 data、沒有人格卡檔、不開外掛、不種);aibd 自己帶內建的「AIB 夥伴」
const EMPTY = A.includes('--empty');
if (!EMPTY && (!SEED || !fs.existsSync(SEED))) { console.error('要給 --seed data.json(或 --empty)'); process.exit(2); }
const D = EMPTY ? {} : JSON.parse(fs.readFileSync(SEED, 'utf8'));
const sha = (u) => (u.repeat(64).replace(/[^0-9a-f]/g, 'c') + 'c'.repeat(64)).slice(0, 64);
const CARDS = path.join(DIR, 'home/.ez2-aib/identity/cards.json'), cards = {};
for (const p of D.people || []) cards[p.u] = { uid: p.u, display_name: p.n, persona_sha: sha(p.u) };
if (!EMPTY) fs.writeFileSync(CARDS, JSON.stringify({ schema_version: 'aib-cards/v2', cards }));
const POLICY = path.join(DIR, 'policy.json');
fs.writeFileSync(POLICY, JSON.stringify({ programs: ['claude', 'codex', 'copilot', 'grok', 'agy'].map((name) => ({ name, path: path.join(DIR, 'bin', name) })), env: [] }));
// 假的登入記號(aibd 開席前看 HOME 裡有沒有登入檔,S/workspace.rs:104):只在測試 HOME,內容是空的,假 provider 不讀它
fs.writeFileSync(path.join(DIR, 'home/.claude.json'), JSON.stringify({ oauthAccount: {} }));
for (const d of ['.codex', '.grok']) { fs.mkdirSync(path.join(DIR, 'home', d), { recursive: true }); fs.writeFileSync(path.join(DIR, 'home', d, 'auth.json'), '{}'); }
const ENV = { PATH: `${DIR}/bin:/usr/bin:/bin`, HOME: `${DIR}/home`, AIBD_DATA_DIR: `${DIR}/data`, AIBD_BIND: `127.0.0.1:${PORT}`, AIBD_PAIRING: 'terminal-unverified', AIBD_SESSION_POLICY: POLICY, ...(A.includes('--preview') ? {} : { AIBD_SEAT_HOME: `${DIR}/home` }), ...(EMPTY ? {} : { AIBD_PERSONA_CARDS: CARDS }), ...(PREVIEW ? { AIBD_PREVIEW: '1' } : {}),
  // 同時跑的上限:沒給時 aibd 照記憶體算(這台 4),種子 8 席會有 4 席排隊、頁面出「卡住」;給成種子席數,替身不花錢
  AIBD_MAX_SESSIONS: String(Math.min(64, Math.max(16, (D.people || []).flatMap((p) => (p.s || []).filter((x) => x.on)).length))), LANG: 'zh_TW.UTF-8' };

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
if (!EMPTY) { const [st, j] = await act({ type: 'plugin_set', name: 'ai-dev-flow', on: true }); if (st >= 300) seeded.errors.push(['plugin', 'ai-dev-flow', st, j.code || j.error]); }
if (!EMPTY) {
  for (const p of (D.projects || []).slice().reverse()) { const [st, j] = await act({ type: 'dev_flow_project_create', name: p.t, idem_key: 'acc-p-' + p.id }); if (st < 300) seeded.projects++; else seeded.errors.push(['project', p.t, st, j.code || j.error]); }
  // --no-seats:人格卡和專案照種,不開席(9ad07 12-15 急件:在頁面上一次開 N 位再送)
  const on = A.includes('--no-seats') ? [] : (D.people || []).flatMap((p) => (p.s || []).filter((x) => x.on).map((x) => ({ u: p.u, m: x.m })));
  for (const o of on) { const prov = /^gpt|codex/.test(o.m) ? 'codex' : 'claude'; const [st, j] = await act({ type: 'seat_open', provider: prov, mode: 'safe', persona_uid: o.u, model: o.m, idem_key: 'acc-' + o.u + '-' + seeded.seats + '-' + seeded.errors.length }); if (st < 300) seeded.seats++; else seeded.errors.push(['seat', o.u, st, j.code || j.error]); }
}
// 5. 種子席要真的在跑(aeb5c M5):席的 state 欄 aibd 不解讀(開完一直是 CREATED),看的是 /sessions 每個 session 的 state。
//    等最多 20 秒到沒有 starting;running 數、pending 數(同時跑的名額滿了在排隊)都寫進 acc.json
const get = async (u) => (await fetch(BASE + u, { headers: H })).json();
let ss = [];
for (let i = 0; i < 40; i++) { await zz(500); ss = (await get('/api/v1/sessions')).sessions || []; if (!ss.some((x) => x.state === 'starting')) break; }
seeded.sessions = {}; for (const x of ss) seeded.sessions[x.state] = (seeded.sessions[x.state] || 0) + 1;
seeded.running = seeded.sessions.running || 0;
seeded.not_running = ss.filter((x) => x.state !== 'running').map((x) => x.seat_id + ' ' + x.state);
const pid = d.pid;
fs.writeFileSync(path.join(DIR, 'acc.json'), JSON.stringify({ url: BASE + '/', port: PORT, pid, cred: credFile, token: path.join(DIR, 'data/run/aibd.token'), preview: PREVIEW, aibd: path.resolve(AIBD), seeded }, null, 1));
console.log(JSON.stringify({ url: BASE + '/', pid, seeded }, null, 1));
try { fs.rmSync(prof, { recursive: true, force: true }); } catch {}
process.exit(seeded.errors.length || seeded.running < seeded.seats ? 3 : 0);
