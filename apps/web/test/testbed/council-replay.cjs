'use strict';
// 可重播的一場「遇事不決」(aeb5c 12-16;9ad07 交辦，給 b58db 走查 r40 對話框)。
// 資料:apps/web/test/fixtures/testbed/council-replay.json(形狀照 aibd 的 GET 回應;gaps 列出跟真後端還對不上的地方)。
//   const R = require('./council-replay.cjs');
//   R.at(秒) → { thread, council | null, media }   第幾秒時 aibd 會回什麼(posts 只到那一秒;表情、已讀照時間長出來)
//   R.serve(port, { speed: 1, from: 0 })          小伺服器:GET /api/v1/threads/<id>、/api/v1/dev-flow/councils/<id>、/api/v1/media/<id>
//                                                 從啟動那一刻照時間往前走(speed 倍速);可以接在 r40proxy 後面
// 命令列:node council-replay.cjs serve [port] [speed]   或   node council-replay.cjs at <秒>
const fs = require('fs');
const path = require('path');
const http = require('http');

const DOC = JSON.parse(fs.readFileSync(path.join(__dirname, '../fixtures/testbed/council-replay.json'), 'utf8'));
const T0 = Date.parse(DOC.steps[0].post.created);
const secOf = (iso) => (Date.parse(iso) - T0) / 1000;

function at(sec) {
  const posts = DOC.steps.filter((s) => s.at <= sec).map((s) => {
    const p = JSON.parse(JSON.stringify(s.post));
    const rx = (DOC.rx[p.message_id] || []).filter((r) => secOf(r.at) <= sec);
    if (rx.length) p.rx = rx;
    if (sec >= DOC.reads.at) {
      p.read_by = DOC.reads.readers.filter((r) => r !== p.from_seat);
      p.read_at = Object.fromEntries(p.read_by.map((r) => [r, new Date(T0 + DOC.reads.at * 1000).toISOString()]));
    }
    return p;
  });
  return {
    thread: Object.assign({}, DOC.thread, { posts }),
    council: sec >= DOC.council_ready_at ? Object.assign({}, DOC.council, {
      marks: (DOC.council.marks || []).filter((m) => secOf(m.at) <= sec),
      state: (DOC.council_states || []).filter(([t]) => t <= sec).map(([, st]) => st).pop() || DOC.council.state,
    }) : null,
    media: DOC.media,
  };
}

function serve(port, o = {}) {
  const speed = Number(o.speed) || 1, from = Number(o.from) || 0, start = Date.now();
  const now = () => from + ((Date.now() - start) / 1000) * speed;
  const send = (res, code, type, body) => { res.writeHead(code, { 'content-type': type, 'cache-control': 'no-store' }); res.end(body); };
  const srv = http.createServer((req, res) => {
    const u = decodeURIComponent((req.url || '').split('?')[0]), s = at(now());
    let m;
    if ((m = u.match(/^\/api\/v1\/threads\/([^/]+)$/)) && m[1] === DOC.thread.thread_id) return send(res, 200, 'application/json', JSON.stringify(s.thread));
    if ((m = u.match(/^\/api\/v1\/dev-flow\/councils\/([^/]+)$/)) && m[1] === DOC.council.id) {
      return s.council ? send(res, 200, 'application/json', JSON.stringify(s.council)) : send(res, 404, 'application/json', '{"code":"not_found"}');
    }
    if ((m = u.match(/^\/api\/v1\/media\/([^/]+)$/)) && DOC.media[m[1]]) return send(res, 200, DOC.media[m[1]].type, Buffer.from(DOC.media[m[1]].b64, 'base64'));
    send(res, 404, 'application/json', '{"code":"not_found"}');
  });
  srv.listen(port, '127.0.0.1');
  return srv;
}

// 這場會該有的每一樣，和 aibd 的形狀(threads.rs / dev_flow_council.rs / r40-chat-data.js 讀的欄位);回傳缺什麼
const QID = /^q_[0-9a-f]{16}$/, MEDIA_ID = /^md_[0-9a-f]{16}(\.[a-z0-9]{2,4})?$/;
function check(d) {
  const f = [], posts = d.steps.map((s) => s.post), byId = new Map(), kinds = {};
  let last = -1;
  for (const s of d.steps) {
    const p = s.post;
    if (s.at < last) f.push(p.message_id + ' out of time order'); last = s.at;
    if (!QID.test(p.message_id)) f.push(p.message_id + ' is not q_ + 16 hex');
    if (p.reply_to && !byId.has(p.reply_to)) f.push(p.message_id + ' replies to a post not before it: ' + p.reply_to);
    if (p.auto === 'council') {
      if (p.council !== d.council.id) f.push(p.message_id + ' council id ' + p.council);
      kinds[p.council_kind] = (kinds[p.council_kind] || 0) + 1;
      if (p.mood) f.push(p.message_id + ' a council post aibd writes has no mood');
      if (p.council_kind === 'ask' && (p.from_seat !== 'system:aibd' || !Array.isArray(p.members) || !p.members.length)) f.push('ask is system:aibd with members');
    }
    for (const m of p.mood || []) if (!Array.isArray(m) || m.length !== 3 || [...String(m[1])].length > 12 || String(m[2]).length > 200) f.push(p.message_id + ' mood is [emoji, word ≤ 12, why ≤ 200]');
    if ((p.mood || []).length > 3) f.push(p.message_id + ' more than 3 moods');
    for (const id of p.media || []) {
      if (!MEDIA_ID.test(id)) f.push(id + ' is not md_ + 16 hex');
      const meta = (p.media_meta || []).find((x) => x.id === id), file = d.media[id];
      if (!meta || !(meta.w > 0 && meta.h > 0)) f.push(id + ' has no media_meta w / h');
      if (!file) { f.push(id + ' has no file'); continue; }
      const b = Buffer.from(file.b64, 'base64');
      if (b.toString('latin1', 1, 4) !== 'PNG' || b.readUInt32BE(16) !== (meta || {}).w || b.readUInt32BE(20) !== (meta || {}).h) f.push(id + ' is not a PNG of its media_meta size');
    }
    byId.set(p.message_id, p);
  }
  // 每一樣都要有:發起、3 位回答、1 位總結、會議結束卡;互相回覆(一般貼文回別席);情緒;表情;一張圖
  if (kinds.ask !== 1 || kinds.answer !== 3 || kinds.sum !== 1 || kinds.meeting !== 1) f.push('council posts ' + JSON.stringify(kinds) + ', want ask 1 answer 3 sum 1 meeting 1 (review 1)');
  const ask = posts.find((p) => p.council_kind === 'ask') || {};
  const answerers = posts.filter((p) => p.council_kind === 'answer').map((p) => p.from_seat.replace(/^seat:/, ''));
  if ((ask.members || []).slice().sort().join() !== answerers.slice().sort().join()) f.push('the answers are not from the asked members');
  const sum = posts.find((p) => p.council_kind === 'sum') || {}, by = String(sum.from_seat || '').replace(/^seat:/, '');
  if ((ask.members || []).includes(by)) f.push('the summarizer is one of the members');
  const mutual = posts.filter((p) => !p.auto && p.reply_to && byId.get(p.reply_to) && byId.get(p.reply_to).from_seat !== p.from_seat && /^seat:/.test(byId.get(p.reply_to).from_seat));
  if (mutual.length < 2) f.push('fewer than 2 seats answering another seat');
  if (!posts.some((p) => (p.mood || []).length)) f.push('no mood');
  if (!Object.values(d.rx).some((L) => L.length)) f.push('no expression');
  if (!posts.some((p) => (p.media || []).length && /^seat:/.test(p.from_seat))) f.push('no picture from an AI');
  // 開會卡:council GET 的回答與結論要跟串裡那幾句一樣
  const c = d.council;
  for (const a of c.answers) { const p = posts.find((x) => x.council_kind === 'answer' && x.from_seat === 'seat:' + a.member); if (!p || p.body !== a.text) f.push('council answer of ' + a.member + ' is not its post'); }
  // 結論照 dev_flow_council.rs Conclusion:verdict go / revise / stop;body {verdict, per_member, agreed, changes, not_changed};
  // 結論貼文的字 = threads_council sum_text(「結論:<verdict>」+ agreed + changes)(b58db 12-16 指正)
  const k = c.conclusion || {}, kb = k.body || {};
  if (!['go', 'revise', 'stop'].includes(k.verdict) || kb.verdict !== k.verdict) f.push('verdict is go / revise / stop: ' + k.verdict);
  if (String(k.by || '').replace(/^seat:/, '') !== by) f.push('the conclusion is not by the sum post seat');
  const pm = (kb.per_member || []).map((x) => x && x.member).sort().join();
  if (pm !== c.answers.map((a) => a.member).sort().join() || (kb.per_member || []).some((x) => !x.said)) f.push('per_member names each answer once, with what it said');
  if (!Array.isArray(kb.not_changed) || kb.not_changed.some((x) => !x || !x.what || !x.why)) f.push('not_changed is [{what, why}]');
  const want = ['結論:' + k.verdict, kb.agreed, kb.changes].filter(Boolean).join('\n');
  if (sum.body !== want || sum.verdict !== k.verdict) f.push('the sum post is not sum_text of the conclusion');
  // council.state 照 state_of(6da491997):沒有 done;結論出來還沒按 = waiting_you,按了 = you_ok / you_back;exit 照 exit_text
  const STATES = ['asking', 'summarizing', 'waiting_you', 'too_few', 'summarizer_failed', 'you_ok', 'you_back', 'went'];
  for (const [, st] of d.council_states || []) if (!STATES.includes(st)) f.push('council state ' + st + ' is not one aibd has');
  if (!STATES.includes(c.state)) f.push('council state ' + c.state + ' is not one aibd has');
  const EXIT = { go: 'next', stop: 'stop' };
  if (k.verdict in EXIT && c.exit !== EXIT[k.verdict]) f.push('exit ' + c.exit + ' for verdict ' + k.verdict);
  // 你決定(18992 6da491997 threads_council review_text):system:aibd、choice you_ok | you_back、沒有 verdict、在會議結束之後、只有一則
  const rv = posts.filter((p) => p.council_kind === 'review');
  const RT = { go: '你決定:照結論開工', revise: '你決定:照結論修改', stop: '你決定:照結論停下' };
  if (rv.length !== 1) f.push(rv.length + ' review posts, want 1');
  for (const p of rv) {
    const wantBody = p.choice === 'you_back' ? '你決定:再討論' : RT[k.verdict] || '你決定:照結論走';
    if (p.from_seat !== 'system:aibd' || !['you_ok', 'you_back'].includes(p.choice) || 'verdict' in p || p.body !== wantBody || p.reply_to !== ask.message_id) f.push('review post is not review_text of the choice: ' + p.body);
    if (!(c.marks || []).some((m) => m.member === '' && m.kind === p.choice)) f.push('the council has no ' + p.choice + ' mark');
    const last = (d.council_states || []).slice(-1)[0] || [];
    if (last[1] !== p.choice || last[0] !== d.steps.find((s) => s.post === p).at) f.push('the council state is not ' + p.choice + ' from the review post on');
  }
  if (d.council_ready_at < (d.steps.find((s) => s.post.council_kind === 'meeting') || {}).at) f.push('the council is read before the meeting card');
  return f;
}

module.exports = { DOC, at, serve, check };

if (require.main === module) {
  const [cmd, a, b] = process.argv.slice(2);
  if (cmd === 'serve') { const p = Number(a) || 47811; serve(p, { speed: Number(b) || 1 }); console.log('council replay on 127.0.0.1:' + p + ' thread ' + DOC.thread.thread_id + ' council ' + DOC.council.id); }
  else if (cmd === 'at') console.log(JSON.stringify(at(Number(a) || 0), (k, v) => (k === 'b64' ? '(' + v.length + ' chars)' : v), 1));
  else { console.error('usage: node council-replay.cjs serve [port] [speed] | at <sec>'); process.exit(2); }
}
