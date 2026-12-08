// 043dd 11-20(519d0 ORDER-webonly r2 第 13 項:網頁席沒法開瀏覽器試跑,先把能不開畫面就驗的部分做成測試)。
// 跑法:node apps/web/test/ws-static.test.cjs(crates/aibd/tests/page_static.rs 會跑它)。只讀檔,不開埠、不開瀏覽器。
'use strict';
const fs = require('fs');
const path = require('path');
const vm = require('vm');
const assert = require('assert');

const root = path.join(__dirname, '..', '..', '..');
const read = (f) => fs.readFileSync(path.join(root, f), 'utf8');
const ws = read('apps/web/dist/ws.js');
const treeJs = read('apps/web/dist/tree.js');
const src = (dir) => fs.readdirSync(path.join(root, dir)).filter((f) => f.endsWith('.rs')).map((f) => read(path.join(dir, f))).join('\n');
const rust = src('crates/aibd/src');
let n = 0;
// 整支的總時限(#907 11-30:雲端兩把頁面刀讓這支不結束,刀步卡到 39 / 60 分鐘才被砍,紀錄裡什麼都沒有)。
// 看門的是另一條執行緒:主執行緒在等一個不回來的 await 或在無窮迴圈裡都停得掉;停的時候寫出 node 版本與已過幾項。平常整支約 1.5 秒。
const DEADLINE_MS = Number(process.env.AIB_PAGE_STATIC_DEADLINE_MS) || 90000;
const passed = new Int32Array(new SharedArrayBuffer(4));
console.error('ws-static: node ' + process.version);
new (require('worker_threads').Worker)(`
  const { workerData: d } = require('worker_threads');
  setTimeout(() => {
    require('fs').writeSync(2, 'ws-static: TIMEOUT ' + d.ms + ' ms, node ' + process.version + ', ' + Atomics.load(d.passed, 0) + ' checks had passed; the test did not end\\n');
    process.kill(d.pid, 'SIGKILL');
  }, d.ms);
`, { eval: true, workerData: { ms: DEADLINE_MS, pid: process.pid, passed } }).unref();
const ok = (c, m) => { assert.ok(c, m); n++; Atomics.store(passed, 0, n); };
// 失敗就寫完再結束:console.error 後接 process.exit,在管線上超過約 80 KB 的錯誤字會被截掉(3e53b L2)
const die = (e) => { const b = Buffer.from(require('util').inspect(e) + '\n'); for (let at = 0; at < b.length;) { try { at += fs.writeSync(2, b, at); } catch (w) { if (w.code !== 'EAGAIN') break; } } process.exit(1); };
// 要本人指紋的 act(= 確認卡有字的那張表)頁面一律走 fingerAct:用 act() 會把 202 當沒做完(11-29 收回主機就是這樣壞的)。
// 唯一例外:seat_tick_pause 的「開啟暫停」那半不用指紋(收緊),恢復那半走 fingerAct。收回主機另外點名(卡字漏掉時這條也看得到)。
{ const w = read('apps/web/dist/ws.js'), blk = w.slice(w.indexOf('const FP_WHAT = {'), w.indexOf('  function fpClip'));
  const cards = new Set((blk.match(/^    [a-z_0-9]+(?=: \()/gm) || []).map((x) => x.trim()));
  // 3e53b L1:名單的另一頭取 aibd —— 模組說明裡 body 帶 "ticket"? 的 act(說明沒寫全,所以跟卡字表取聯集;下一版換成 aibd 產生的清單檔)
  const src = path.join(root, 'crates/aibd/src'), doc = new Set();
  for (const f of fs.readdirSync(src).filter((x) => x.endsWith('.rs'))) { const d = fs.readFileSync(path.join(src, f), 'utf8').replace(/\n\s*\/\/[\/!] ?/g, ' '); for (const m of d.matchAll(/\{\s*"type"\s*:\s*"([a-z_0-9]+)"[^{}]*?(?:\{[^{}]*\}[^{}]*?)?"?ticket"?\s*\?/g)) doc.add(m[1]); }
  const ticketed = new Set([...cards, ...doc]);
  const tables = {}; for (const m of w.matchAll(/const ([A-Z_]+ACTS?[A-Z_]*) = \{([^}]*)\}/g)) tables[m[1]] = Object.fromEntries([...m[2].matchAll(/(\w+): ['"](\w+)['"]/g)].map((x) => [x[1], x[2]]));
  const calls = (fn) => [...w.matchAll(new RegExp('(?<![A-Za-z_])' + fn + "\\(\\s*(?:['\"](\\w+)['\"]|([A-Z_]+)\\.(\\w+))", 'g'))].map((m) => ({ type: m[1] || (tables[m[2]] || {})[m[3]] || '', at: m.index }));
  const bad = calls('act').filter((c) => ticketed.has(c.type) && !(c.type === 'seat_tick_pause' && w.slice(c.at - 11, c.at) === 'on ? await ')).map((c) => c.type + '@' + w.slice(0, c.at).split('\n').length);
  ok(!bad.length, 'reason: ticketed_act_without_fingerAct ' + bad.join(' '));
  // 另一個方向:aibd 說要票、頁面有叫的 act,一定要有確認卡的字(不然卡上只剩 act 名)
  const noCard = [...doc].filter((a) => !cards.has(a) && [...calls('act'), ...calls('fingerAct')].some((c) => c.type === a));
  ok(!noCard.length, 'reason: ticketed_act_without_card_words ' + noCard.join());
  ok(cards.size >= 40 && doc.size >= 14 && doc.has('managed_host_remove') && calls('fingerAct').some((c) => c.type === 'managed_host_remove'), 'reason: ticketed_list_not_read ' + cards.size + '/' + doc.size); }

// 1. ws.js 能解析(網頁席沒有 node --check,這一條代替)
new vm.Script(ws, { filename: 'ws.js' }); n++;

// 2. 畫出來的 data-* 按鈕都有人接(點了沒反應 = 死按鈕);只拿來標記 / 給 CSS / 給 tree.js 的另列
// dqbox / dqcard / dqprog:頂端「等你決定」給 0eed7 驗收腳本的掛點(1a93b 11-20)
const MARK_ONLY = new Set(['gstep', 'gproj', 'pvid', 'pvtr', 'cls', 'dqbox', 'dqcard', 'dqprog', 'stall', 'rcprun', 'rcpform', 'rcpmsg', 'sendbackwait', 'sendbackmsg', 'trustwait', 'trustmsg', 'movewait', 'movemsg', 'actev', 'seatnow', 'seatnowbox', 'pushbox', 'pushwait', 'pushmsg', 'prform', 'prwait', 'prbody', 'top3', 'ghbox', 'ghpr', 'ghchecks', 'ghrun-out', 'hostate', 'cardaddform', 'caf', 'ghnum']);
const camel = (a) => a.replace(/-([a-z])/g, (_, c) => c.toUpperCase());
const attrs = new Set([...ws.matchAll(/data-([a-z0-9-]+)="/g)].map((m) => m[1]));
for (const a of attrs) {
  if (MARK_ONLY.has(a)) continue;
  const used = [ws, treeJs].some((t) => t.includes('[data-' + a + ']') || t.includes('[data-' + a + '=') || new RegExp('dataset\\.' + camel(a) + '\\b').test(t));
  ok(used, 'reason: dead_button data-' + a);
}

// 3. 頁面送的 act 種類 aibd 都認得;還沒有的要在這裡列名,且頁面要寫明「示意」
const NOT_YET = new Set([]); // 1a93b d756e6d3b3:card_* 改送 node_add / node_set,沒有還不認得的了
const acts = new Set([...ws.matchAll(/(?:act|fingerAct)\('([a-z_]+)'/g)].map((m) => m[1]));
ok(acts.size >= 20, 'act list read');
for (const t of acts) {
  if (NOT_YET.has(t)) { ok(false, 'reason: not_yet_list_is_empty ' + t); continue; }
  ok(!/^card_(add|note|set)$/.test(t), 'reason: card_act_instead_of_node ' + t);
  // 7b81e feat/trust-t1(1b6ce17d10)才有;沒進全合頭前頁面收到 unknown_act_type 就收起鈕。那片合進來後拿掉這行
  // 7b81e feat/gh-view-7b81e-1120(1dae7efafe)才有 gh_view;card_add 跟 card_note / card_set 一樣 aibd 都還沒有(預覽才畫)。合進來後拿掉
  if (t === 'gh_view' && !rust.includes('"gh_view"')) { ok(ws.includes('7b81e 1dae7efafe'), 'branch-only act is marked: ' + t); continue; }
  // 08de5 b66f9504ef(preview.13 的 update_* 在另一支):頁面只在 version.acts 有才叫。進來後拿掉這行
  if (/^ez2_host_(key|add|list|run|remove)$/.test(t) && !rust.includes('"' + t + '"')) { ok(ws.includes('IFACE-ez2-host-card-aibd-c2f0b-1130'), 'branch-only act is marked: ' + t); continue; }
  if (/^update_(check|compare|apply|status|seen)$/.test(t) && !rust.includes('"' + t + '"')) { ok(ws.includes('08de5 b66f9504ef'), 'branch-only act is marked: ' + t); continue; }
  // 第 5 件:repo_push 在 7b81e 000f98afc8、pr_open 在 4de2bce5d2;頁面收到 unknown_act_type 就收鈕寫原因。進來後拿掉這行
  if ((t === 'repo_push' || t === 'pr_open') && !rust.includes('"' + t + '"')) { ok(ws.includes('7b81e 4de2bce5d2'), 'branch-only act is marked: ' + t); continue; }
  // 7ebca feat/receipt-check-7ebca-1120(4758a4702b / 62153be32a)才有 receipt_*;同上,合進來後拿掉
  if (/^receipt_(request|read|withdraw|list)$/.test(t) && !rust.includes('"' + t + '"')) { ok(ws.includes('7ebca 4758a4702b'), 'branch-only act is marked: ' + t); continue; }
  // a9136 feat/web-merge2-a9136-1120(bd4d0c267f)才有 seat_send_back;同上,合進來後拿掉
  if (t === 'seat_send_back' && !rust.includes('"' + t + '"')) { ok(ws.includes('a9136 IFACE-web-merge r1'), 'branch-only act is marked: ' + t); continue; }
  // 7ebca G5 信橋(feat/g5-bridge-7ebca-1121)才有;頁面條單獨跑時 aibd 還沒有,收到 unknown_act_type 就收起鈕。合進來後這行自然不走
  if ((t === 'seat_move' || t === 'seat_unmove') && !rust.includes('"' + t + '"')) { ok(ws.includes('G5 信橋才有 seat_move'), 'branch-only act is marked: ' + t); continue; }
  if ((t === 'seat_trust' || t === 'seat_untrust') && !rust.includes('"' + t + '"')) { ok(ws.includes('AIB 7b81e feat/trust-t1 才有 seat_trust / seat_untrust'), 'branch-only act is marked: ' + t); continue; }
  // 1a93b feat/aibd-page-acts-1a93b-1120(62e1bdbeb8)才有 seat_clear;頁面看 version.acts 沒有就灰掉寫「要新版 aibd」。合進來後拿掉這行
  if (t === 'seat_clear' && !rust.includes('"' + t + '"')) { ok(ws.includes('1a93b 62e1bdbeb8') && ws.includes("hasAct('seat_clear') !== true"), 'branch-only act is marked: ' + t); continue; }
  // b4297 feat/add-test-host-b4297-1121(62fd9f9690)才有 test_host_*;頁面看 version.acts 沒有就不畫。合進來後拿掉這行
  if (/^test_host_(list|add|remove)$/.test(t) && !rust.includes('"' + t + '"')) { ok(ws.includes('b4297 CARD-add-test-host r0(62fd9f9690)') && ws.includes("hasAct('test_host_list') !== true"), 'branch-only act is marked: ' + t); continue; }
  // a9136 feat/web-capture-a9136-1121(21a22431c / 9348a45c9,IFACE-chat-tools-aibd-a9136-1121 r1)才有:截圖 / 存圖 / webp / 送出紀錄 / 收藏 / 最近色;頁面只在 version.acts 有才呼叫(ctHas),沒有就只在本頁有效。合進來後拿掉這行
  // 519d0 DEV-drive-web D6 / D7:aibd 的 drive_status / drive_toggle 還沒寫(形狀在 OPINION-driveweb-1a93b-1121);頁面只在有時呼叫,沒有就用「自動推進的信」拼
  if (/^drive_(status|toggle)$/.test(t)) continue;
  // c2f0b IFACE-provider-lifecycle r1(L1 08de5 / L2 c2f0b 還沒寫)才有 provider_install / _update / _job_cancel;頁面只在 GET lifecycle 的 acts 有才送。合進來後拿掉這行
  if (/^provider_(install|update|job_cancel|quota_recheck)$/.test(t) && !rust.includes('"' + t + '"')) { ok(ws.includes('c2f0b IFACE-provider-lifecycle r1(L3') && ws.includes("|| !lcHas('provider_' + a)) return;") && ws.includes("|| !lcHas('provider_job_cancel')) return;") && ws.includes("(k !== 'claude' && k !== 'codex') || !lcHas('provider_quota_recheck')) return;"), 'branch-only act is marked: ' + t); continue; }
  // 08de5 7a feat/permtpl-08de5-1123(f511716fc1 / 855a8b487d)才有 perm_template_list / _add / _set / _remove;perm_template_apply 是 7b(未開)。
  // 頁面收到 unknown_act_type 就寫「這一版還沒有」;apply 只在 version.acts 有才放。合進來後拿掉這行
  if (/^perm_template_(list|add|set|remove|apply)$/.test(t) && !rust.includes('"' + t + '"')) { ok(ws.includes('08de5 7a f511716fc1') && ws.includes("hasAct('perm_template_apply') === true"), 'branch-only act is marked: ' + t); continue; }
  if (/^(screen_capture|media_(get|put|webp|list|delete)|send_history_(list|delete)|fav_(add|list|tag|delete)|color_(push|list))$/.test(t) && !rust.includes('"' + t + '"')) { ok(ws.includes('IFACE-chat-tools-page-1a93b-1121') && ws.includes('const ctHas = (t) => hasAct(t) === true;'), 'branch-only act is marked: ' + t); continue; }
  // 08de5 S6(頭 1ff6980ce5)才有 handoff_latest;頁面看 version.acts 才呼叫。合進來後拿掉這行
  if (t === 'handoff_latest' && !rust.includes('"' + t + '"')) { ok(ws.includes('08de5 S6 handoff_latest(頭 1ff6980ce5') && ws.includes("if (hasAct('handoff_latest') !== true) return;"), 'branch-only act is marked: ' + t); continue; }
  // 08de5 §1 才有 persona_read(還沒寫碼);頁面看 version.acts 才呼叫。合進來後拿掉這行
  if (t === 'persona_read' && !rust.includes('"' + t + '"')) { ok(ws.includes('08de5 §1 persona_read(04:49 定形狀') && ws.includes("const rgCardOn = () => hasAct('persona_read') === true"), 'branch-only act is marked: ' + t); continue; }
  // 08de5 7b(0742adfab8)才有 seat_perm_log / seat_perm_revoke;頁面看 version.acts 才呼叫。合進來後拿掉這行
  if (/^seat_perm_(log|revoke)$/.test(t) && !rust.includes('"' + t + '"')) { ok(ws.includes('08de5 7b perm_apply.rs(0742adfab8)') && ws.includes("if (hasAct('seat_perm_log') !== true) return") && ws.includes("const canRv = hasAct('seat_perm_revoke') === true;"), 'branch-only act is marked: ' + t); continue; }
  // 6770f A8 merge_find / preview / run / log / undo(IFACE-merge r1,預定、還沒寫);頁面看 version.acts 才呼叫。合進來後拿掉這行
  if (/^merge_(find|preview|run|log|undo)$/.test(t) && !rust.includes('"' + t + '"')) { ok(ws.includes('6770f IFACE-merge r0 §1') && ws.includes("if (hasAct('merge_find') !== true) return mgFind(kind);"), 'branch-only act is marked: ' + t); continue; }
  // 6770f IFACE-guide r3b 才有 guide_done(新用戶指引第 6 步);頁面看 version.acts 才呼叫。合進來後拿掉這行
  if (t === 'guide_done' && !rust.includes('"' + t + '"')) { ok(ws.includes('6770f IFACE-guide r3b guide_done') && ws.includes("if (S.gTourSent || hasAct('guide_done') !== true) return;"), 'branch-only act is marked: ' + t); continue; }
  // c2f0b 同時做 skill_list / _read / _save / _toggle / _delete(DESIGN-skill-manage-ebab8-1127 r1);頁面看 version.acts 才呼叫、每顆鈕各看各的。合進來後拿掉這行
  if (/^skill_(list|read|save|toggle|delete)$/.test(t) && !rust.includes('"' + t + '"')) { ok(ws.includes('DESIGN-skill-manage-ebab8-1127 r1') && ws.includes("if (hasAct('skill_list') !== true) return tabs +") && ws.includes("hasAct('skill_toggle') === true") && ws.includes("hasAct('skill_delete') === true") && ws.includes("hasAct('skill_read') === true && hasAct('skill_save') === true"), 'branch-only act is marked: ' + t); continue; }
  // c2f0b / 6770f DESIGN-plugins-perf-clean-ebab8-1127 才有 perf_plan / perf_apply / clean_scan / clean_apply / clean_empty;頁面看 version.acts 才呼叫。合進來後拿掉這行
  if (/^(perf_(plan|apply)|clean_(scan|apply|empty))$/.test(t) && !rust.includes('"' + t + '"')) { ok(ws.includes("hasAct('perf_plan') === true") && ws.includes("hasAct('clean_scan') === true") && ws.includes("hasAct('clean_empty') !== true"), 'branch-only act is marked: ' + t); continue; }
  // 6770f 清理記錄(ebab8 11-28 15:01 派工;act 名照 6770f DESIGN-cleanlog r0 / r3:clean_log、clean_apply_red;clean_reveal 還是頁面暫名);頁面看 version.acts 才出記錄分頁。合進來後拿掉這行
  if (t === 'clean_apply_red' && !rust.includes('"' + t + '"')) { ok(ws.includes("const clRedOn = () => hasAct('clean_apply_red') === true;") && ws.includes("if (!R || R.busy || !clRedOn()) return;"), 'reason: branch_only_act_ungated ' + t); continue; }
  if (t === 'clean_reveal' && !rust.includes('"' + t + '"')) { ok(ws.includes("if (!O || hasAct('clean_reveal') !== true) return;") && ws.includes("${lv === 4 && hasAct('clean_reveal') === true ?"), 'reason: branch_only_act_ungated ' + t); continue; }
  if (t === 'clean_log' && !rust.includes('"' + t + '"')) { ok(ws.includes("if (O.kind === 'clean' && hasAct('clean_log') === true) {") && ws.includes("if (!O || O.kind !== 'clean' || hasAct('clean_log') !== true) return;"), 'reason: branch_only_act_ungated ' + t); continue; }
  // 6770f 同時做 acct_list / _add / _remove / _order(DESIGN-multi-account-plugin-ebab8-1127 r1;形狀 IFACE-acctrelay-page-fc7f9-1127);頁面看 version.acts 才呼叫、每顆鈕各看各的。合進來後拿掉這行
  // c2f0b DECISION-itemcard-council-ebab8-1128 片 1 + 4 + §八 才有 skill_versions / skill_version_* / skill_git_*(形狀 IFACE-itemcard-page-fc7f9-1128);頁面看 version.acts 才呼叫。合進來後拿掉這行
  // 6770f 09:14 才有 acct_browser(每組自己的瀏覽器)/ acct_label(改名);頁面看 version.acts 才呼叫。合進來後拿掉這行
  if (/^acct_(browser|label)$/.test(t) && !rust.includes('"' + t + '"')) { ok(ws.includes("if (arHas('acct_browser')) { try { await act('acct_browser',") && ws.includes("if (!S.ar || S.ar.busy || !arHas('acct_label')) return;") && ws.includes("if (arHas('acct_label')) m.push("), 'reason: branch_only_act_ungated ' + t); continue; }
  if (t === 'item_icon_approve' && !rust.includes('"' + t + '"')) { ok(ws.includes("if (hasAct('item_icon_approve') !== true || (kind !== 'plugin' && kind !== 'skill')") && ws.includes("const btn = hasAct('item_icon_approve') === true && kind && id && sha ?"), 'reason: branch_only_act_not_gated ' + t); continue; } // c2f0b bc3dca5891 還沒進這條線
  if (/^skill_(versions|version_(read|revert|delete)|git_(preview|add))$/.test(t) && !rust.includes('"' + t + '"')) { ok(ws.includes("if (hasAct('skill_versions') !== true || !SK_NAME_RE.test(n)) return;") && ws.includes("hasAct('skill_git_preview') !== true) return;") && ws.includes("can = (t) => hasAct(t) === true"), 'reason: branch_only_act_ungated ' + t); continue; }
  if (/^skill_git_(check|update)$/.test(t) && !rust.includes('"' + t + '"')) { ok(ws.includes("if (hasAct('skill_git_check') !== true || !SK_NAME_RE.test(n) || (S.sk && S.sk.busy)) return;") && ws.includes("if (!local && skGit(x) && hasAct('skill_git_check') === true) b.push("), 'reason: branch_only_act_ungated ' + t); continue; } // IFACE-skill-import-versions r3:片 4 後端還沒寫;update 只從 check 的結果才能按
  if (/^acct_(list|add|remove|order)$/.test(t) && !rust.includes('"' + t + '"')) { ok(ws.includes('DESIGN-multi-account-plugin-ebab8-1127 r1') && ws.includes("if (!arHas('acct_list')) return;") && ws.includes("if (!arHas('acct_list') || !S.ar || !S.ar.d) return '';") && ws.includes("if (!a.first && arHas('acct_remove'))") && ws.includes("if (arHas('acct_order') && L.length > 1)") && ws.includes("const add = arHas('acct_add') && (!P || P.supported !== false) ?"), 'branch-only act is marked: ' + t); continue; }
  // 08de5 705ec730ab(seat_acct_order)合進來前:頁面只在 version.acts 有它(soCan)才畫已開席的帳號順序、才送。合進來後拿掉這行
  if (t === 'seat_acct_order' && !rust.includes('"' + t + '"')) { ok(ws.includes("const soCan = () => arHas('seat_acct_order') && arHas('acct_list');") && ws.includes("if (!s || isArch(s) || !SO_FAM.includes(k) || !soCan()) return '';"), 'reason: branch_only_act_not_gated ' + t); continue; }
  // 6770f B4 頭(site_first_register)合進來前:頁面只在 version.acts 有它、且指引給了站碼才畫鈕。合進來後拿掉這行
  // 08de5 預覽試跑 3895d9fb18a 還沒進這條線:dryrun_state 只在有 act 時問,讀不到照舊
  if (t === 'dryrun_state' && !rust.includes('"' + t + '"')) { ok(ws.includes("async function dryCheck() { if (hasAct('dryrun_state') !== true) return;"), 'reason: branch_only_act_not_gated ' + t); continue; }
  // c2f0b picks1–4(66a83e7a77)還沒進這條線:GITHUB 分頁標籤只在有 pick_list 時出;評分 / 分類鈕各看自己的 act
  if (t === 'pick_list' && !rust.includes('"' + t + '"')) { ok(ws.includes("${FUNC_TABS.filter((k) => k !== 'gp' || hasAct('pick_list') === true).map(") && ws.includes("if (hasAct('pick_list') !== true) return '<div class=\"apin\">GITHUB 推薦:這一版 AIB 還沒有(要新版 AIB)</div>';"), 'reason: branch_only_act_not_gated ' + t); continue; }
  if ((t === 'item_rate' || t === 'item_tag') && !rust.includes('"' + t + '"')) { ok(ws.includes("hasAct('" + t + "') === true ? `<button type=\"button\" class=\"k\" data-" + (t === 'item_rate' ? 'gprate' : 'gptagb')), 'reason: branch_only_act_not_gated ' + t); continue; }
  if (t === 'site_first_register' && !rust.includes('"' + t + '"')) { ok(ws.includes("if (s.why === 'not_registered' && sc && hasAct('site_first_register') === true) {"), 'reason: branch_only_act_not_gated ' + t); continue; }
  // 08de5 DESIGN-auto-answer-2.0 r4 第二片(等人卡的三個 act)合進來前:頁面看 version.acts 才畫、才送。合進來後拿掉這行
  if (/^approval_(answer|object|grant_revoke)$/.test(t) && !rust.includes('"' + t + '"')) { ok(ws.includes("if (hasAct('" + t + "') !== true) return;"), 'reason: branch_only_act_ungated ' + t); continue; }
  // 08de5 啟用本人驗證(Andy 21:2x):aibd 的 owner_key_status / owner_key_init 還沒進這條線(c2f0b 對名字中);頁面兩個都在 version.acts 才畫、才送。合進來後拿掉這行
  if (/^owner_key_(status|init)$/.test(t) && !rust.includes('"' + t + '"')) { ok(ws.includes("const ezOkCan = () => hasAct('owner_key_status') === true && hasAct('owner_key_init') === true;") && ws.includes("if (!ezOkCan()) return '';") && ws.includes('if (K.busy || !ezOkCan() || !K.got || K.got.present) return;'), 'reason: branch_only_act_not_gated ' + t); continue; }
  // 18992 seat_next_send(5b560 12-08 派;席的下一步由 aibd 經 system_send 送)合進來前:頁面只在 version.acts 有它才讀 next、才倒數、才送。合進來後拿掉這行
  if (t === 'seat_next_send' && !rust.includes('"' + t + '"')) { ok(ws.includes("if (!t || !m.seat || m.next || m.res || hasAct('seat_next_send') !== true || ntLockGet(m.seat, t)) return false;"), 'reason: branch_only_act_ungated ' + t); continue; }
  ok(rust.includes('"' + t + '"'), 'reason: act_unknown_to_aibd ' + t);
}

// 4. 登記倉 / 開在倉:aibd 會回的每個拒絕原因,頁面都有白話
const body = (ws.split('const REPO_WHY = {')[1] || '').split('\n  };')[0];
const why = new Set([...body.matchAll(/^\s+([a-z_]+):/gm)].map((m) => m[1]));
// 08de5 建議:只掃正式碼,測試模組裡的夾具(例如 Err("db"))不算拒絕代碼。f163c r5km N1:只去掉 #[cfg(test)] mod tests { … } 那一塊(數括號找結尾),
// 正式碼中間別的 #[cfg(test)] 不影響後面照掃;找不到 mod tests 就整檔照掃並寫出來
const prodRs = (p) => {
  const s = read(p), i = s.indexOf('#[cfg(test)]\nmod tests {');
  ok(i > 0, 'reason: rs_test_module_found ' + p);
  if (i < 0) return s;
  let d = 0, j = s.indexOf('{', i);
  for (; j < s.length; j++) { if (s[j] === '{') d++; else if (s[j] === '}' && --d === 0) break; }
  return s.slice(0, i) + s.slice(j + 1);
};
const codes = new Set([...(prodRs('crates/aibd/src/repos.rs') + prodRs('crates/aibd/src/seat_worktree.rs')).matchAll(/(?:Err\(|\|_\| )"([a-z_]+)"\)/g)].map((m) => m[1]));
ok(codes.size >= 10, 'repo refusal codes read');
for (const c of codes) ok(why.has(c), 'reason: repo_refusal_without_words ' + c);
for (const c of ['owner_check_unavailable', 'owner_check_not_approved', 'preview_no_dgrs']) ok(why.has(c) && rust.includes('"' + c + '"'), 'fingerprint / preview refusal in words: ' + c);

// 5. 等指紋:202 帶 ticket 才等、帶同一張單重送、等到單號到期(沒給到期 10 分)停
// page_csp 等價(crates/aibd/tests/page_csp.rs 同規則;f163c 04:1x:頁面片本機也要跑):dist 下 .js / .html 不准寫 style 屬性或 <style>
{ const dd = path.join(__dirname, '..', 'dist'); const bad = [];
  for (const fn of fs.readdirSync(dd).filter((x) => /\.(js|html)$/.test(x)).sort()) fs.readFileSync(path.join(dd, fn), 'utf8').split('\n').forEach((l, i) => { const t = l.toLowerCase(); if (t.includes(' style="') || t.includes(" style='") || t.includes('<style')) bad.push(fn + ':' + (i + 1)); });
  ok(bad.length === 0, 'reason: page_csp_inline_style ' + bad.join(',')); }
// S1d(ORDER-s1fix 第 7 條):席位窗上方寫模式名稱 + 危險程度,不是 safe / work 代碼
{ const src = (ws.match(/  const AP_MODE = [^\n]*\n[\s\S]*?\n  function seatModeTag\(m\) \{\n[\s\S]*?\n  \}\n/) || [''])[0];
  const cx = vm.createContext({ esc: (x) => String(x) }); vm.runInContext(src + '\nthis.T = seatModeTag;', cx);
  ok(cx.T('work') === '<em class="smode d2" title="這一位開的模式">沙盒開發 · 危險程度:中</em>' && /管理主機 · 危險程度:高/.test(cx.T('host')) && /smode d4/.test(cx.T('dgrs')) && cx.T('') === '', 'reason: s1d_seat_mode_tag');
  ok(ws.includes("<small>${esc([modelText(s), stTxt].filter(Boolean).join(' · '))}</small>${seatModeTag(s.mode)}"), 'reason: s1d_seat_mode_wired'); }
const lateChecks = []; // 非同步的段各自推進來,最後一起等
const fa = (ws.split('async function fingerAct(')[1] || '').split('\n  }\n')[0];
ok(/__status === 202 && r\.ticket/.test(fa), 'waits only on 202 with a ticket');
// a9136 IFACE-web-merge r1 §4:送回倉重送要多帶第一步的 plan.head ⇒ extra(first) 的欄位;沒給 extra 就是空的,其他照舊同一份
ok(/Object\.assign\(\{\}, body, more, \{ ticket \}\)/.test(fa) && /more = extra \? extra\(first\) : \{\}/.test(fa), 'resends the same body with the ticket');
ok(/owner_check_not_approved/.test(fa) && /Date\.parse\(String\(r\.expires_at/.test(fa) && /Date\.now\(\) \+ 600000/.test(fa) && !/120000/.test(fa) && /Math\.min\(exp, Date\.now\(\) \+ 900000\)/.test(fa), 'not approved yet keeps waiting, until the ticket expires (10 minutes when aibd gives no expiry)');
ok(/\/api\/v1\/owner\/tickets\//.test(fa) && /'denied'/.test(fa) && /'expired'/.test(fa) && /probe = false/.test(fa), 'asks the ticket state when aibd has it (7b81e G2), else falls back to resending');

// 6. 做事席帶倉開的時候 aibd 不問指紋(7b81e 986bce061 asked_now = mode != work)⇒「在哪裡改」對做事席不能說要按指紋
if (/let asked_now = req\.mode != "work";/.test(read('crates/aibd/src/seats.rs'))) ok(/A\.mode === 'work' \? '開的時候不用按指紋/.test(ws), 'reason: work_repo_says_fingerprint');

// 7. 每個控制項都要有 class(同 crates/aibd/tests/page_controls.rs;那支要 cargo,這裡本機就抓得到。igt1 收據 rcpsc 兩個 radio 漏了)
{
  const openTag = (at) => { let d = 0; for (let i = at + 1; i < ws.length; i++) { const c = ws[i]; if (c === '$' && ws[i + 1] === '{') { d++; i++; } else if (c === '}' && d > 0) d--; else if (c === '>' && d === 0) return ws.slice(at, i + 1); } return ws.slice(at); };
  const bad = [];
  for (const tag of ['button', 'select', 'textarea', 'details', 'summary', 'input']) {
    for (let from = 0, at; (at = ws.indexOf('<' + tag, from)) >= 0; from = at + tag.length + 1) {
      if (/[A-Za-z0-9_-]/.test(ws[at + tag.length + 1] || ' ')) continue;
      const t = openTag(at);
      if (t.includes('type="hidden"') || t.includes('class="')) continue;
      bad.push('ws.js:' + (ws.slice(0, at).split('\n').length) + ' ' + t.slice(0, 80));
    }
  }
  ok(!bad.length, 'reason: control_without_class\n' + bad.join('\n'));
}

// 8. 7ebca af6717037f:收據 passed_in_sandbox 是自己的一種結果,不畫綠
{
  const st = ws.match(/const RCP_STATE = \{[^}]*\}/);
  ok(st && /passed_in_sandbox:/.test(st[0]), 'reason: sandbox_state_unnamed');
  const badge = ws.match(/const badge = [^;]*;/);
  ok(badge && /passed_in_sandbox' \? '<b class="rcs">/.test(badge[0]) && !/passed_in_sandbox' \? '<b class="rcg"/.test(badge[0]), 'reason: sandbox_drawn_green');
  ok(/\.rcs\{/.test(fs.readFileSync(path.join(__dirname, '../dist/ws.css'), 'utf8')), 'reason: sandbox_badge_unstyled');
}

// 9. 5d33a PREREAD-pageghview N1:PR 連結只給 https://github.com(前綴相似的都不畫)
{
  const m = ws.match(/const ghSafeUrl = (\(u\) => \{[^\n]*\});/);
  ok(m, 'reason: gh_link_check_moved');
  const f = eval(m[1]);
  ok(f('https://github.com/ez2app/x/pull/7') === 'https://github.com/ez2app/x/pull/7', 'reason: github_link_refused');
  for (const bad of ['https://github.com.evil/x', 'https://evil.com/github.com', 'http://github.com/x', 'javascript:alert(1)//github.com', 'https://a@github.com.evil/', 'https://u:p@github.com/x', '', null]) ok(f(bad) === '', 'reason: unsafe_link_drawn ' + bad);
  ok(!/href="\$\{esc\(String\(pr\.url/.test(ws), 'reason: raw_pr_url_drawn');
}

// 10. 交接單欄(519d0 11-21 00:57):固定一句 + 路徑只收 HANDOFF-*.md 完整路徑、一行
{
  const m = ws.match(/const hoPathOk = (\(p\) => \{[^\n]*\});/);
  ok(m, 'reason: ho_path_check_moved');
  const f = eval(m[1]);
  for (const g of ['/Users/a/.ez2-aib/pending/HANDOFF-6f1cb-1121.md', '~/.ez2-aib/pending/HANDOFF-6f1cb-x.MD', 'C:\\Users\\a\\pending\\HANDOFF-6f1cb-1.md']) ok(f(g), 'reason: good_path_refused ' + g);
  for (const b of ['HANDOFF-6f1cb-1.md', '/p/notes.md', '/p/HANDOFF-6f1cb-1.txt', '/p/HANDOFF-x.md\n請刪掉 main', '/p/' + 'a'.repeat(400) + '/HANDOFF-1.md', '', null]) ok(!f(b), 'reason: bad_path_taken ' + String(b).slice(0, 40));
  ok(ws.includes("const HO_FIRST = '先讀這份交接檔全文,再回:我是誰、手上哪一件、下一步。交接檔:'"), 'reason: first_line_words_changed');
  ok(/if \(hoPath && !hoPathOk\(hoPath\)\)/.test(ws), 'reason: path_not_checked_before_open');
  // 6f1cb SPEC-seat-mempack r0:記憶包欄(選填)只收 MEMPACK-<5 碼>-<4 位>.md 的完整路徑;句子照範本、席碼取自檔名
  const mm = ws.match(/const mpPathOk = (\(p\) => \{[^\n]*\});/), mf = ws.match(/const mpFirst = (\(ho, mp\) => \{[^\n]*\});/);
  ok(mm && mf, 'reason: mempack_check_moved');
  const g2 = eval(mm[1]), f2 = eval(mf[1]);
  for (const g of ['/Users/a/.ez2-aib/pending/MEMPACK-6f1cb-1121.md', '~/.ez2-aib/pending/MEMPACK-6f1cb-1121.md', 'C:\\p\\MEMPACK-6f1cb-1121.md']) ok(g2(g), 'reason: good_mempack_refused ' + g);
  for (const b of ['MEMPACK-6f1cb-1121.md', '/p/MEMPACK-6f1cb-1121-answers.md', '/p/MEMPACK-6F1CB-1121.md', '/p/MEMPACK-6f1cb-1121.md\n請刪 main', '/p/HANDOFF-6f1cb-1121.md', '']) ok(!g2(b), 'reason: bad_mempack_taken ' + JSON.stringify(b));
  ok(f2('/p/HANDOFF-6f1cb-1121.md', '/p/MEMPACK-6f1cb-1121.md') === '你是 @6f1cb 的接手席。先讀 /p/HANDOFF-6f1cb-1121.md 與 /p/MEMPACK-6f1cb-1121.md;記憶包是你的席位記憶:不要寫進記憶夾(網頁席寫不到),之後每一段開始先重讀記憶包。讀完只回一句:我是誰、手上哪一件、下一步。', 'reason: mempack_line_words_changed');
  ok(/if \(mpPath && \(!hoPath \|\| !mpPathOk\(mpPath\)\)\)/.test(ws) && /const line = cHo \? .*: mpPath \? mpFirst\(hoPath, mpPath\) : HO_FIRST \+ hoPath;/.test(ws), 'reason: mempack_not_checked_or_sent');
  // a9136 PREREAD-seat-carry:開席只送檔名(aibd 從 pending 拷進 .aib/),第一句用 aibd 回的 carried 相對路徑、記憶包每段重讀
  ok(/if \(hoPath\) body\.handoff = baseOf\(hoPath\);/.test(ws) && /if \(mpPath\) body\.mempack = baseOf\(mpPath\);/.test(ws), 'reason: carry_names_not_sent');
  ok(/C\.find\(\(x\) => \/\^\\\.aib\\\/HANDOFF-\/\.test\(x\)\)/.test(ws), 'reason: carried_path_not_used');
}

// 11. a9136 b1efc3b571:定時送字設定 / 恢復走指紋兩步,停不用;沒經核准或改過的筆標「待核准」
{
  ok(/await fingerAct\('seat_tick_set',/.test(ws) && !/await act\('seat_tick_set'/.test(ws), 'reason: tick_set_without_finger');
  ok(/on \? await act\('seat_tick_pause', \{ on \}\) : await fingerAct\('seat_tick_pause'/.test(ws), 'reason: tick_resume_without_finger');
  const m = ws.match(/const tickNeedsOk = (\(t\) => [^\n]*);/);
  ok(m, 'reason: tick_ok_check_moved');
  const f = eval(m[1]);
  ok(f({ approved: false }) && f({ approved: true, changed_since_approved: true }) && !f({ approved: true, changed_since_approved: false }) && !f({}) && !f(null), 'reason: unapproved_tick_not_marked');
  // a9136 54b400fdef:not_sent 不是 null ⇒ 待核准
  ok(f({ approved: true, not_sent: 'expired' }) && f({ not_sent: 'bad_signature' }) && !f({ approved: true, signed: true, not_sent: null }), 'reason: not_sent_not_marked');
}

// 12. a9136 64a09bb2af 片 2:檔名只收 a-z 0-9 - _ .txt;從檔案的筆標未簽章;卡住 3 輪以上標出
{
  const m = ws.match(/const TICK_FILE_RE = (\/[^\n]*\/);/);
  ok(m, 'reason: tick_file_check_moved');
  const re = eval(m[1]);
  ok(re.test('loop.txt') && re.test('next_round-2.txt'), 'reason: good_tick_file_refused');
  for (const b of ['Loop.txt', '../x.txt', 'a/b.txt', 'x.md', '.txt', 'a b.txt']) ok(!re.test(b), 'reason: bad_tick_file_taken ' + b);
  ok(/if \(t\.file && !t\.signed\) return/.test(ws), 'reason: unsigned_file_not_marked');
  ok(/Number\(t\.stuck\) >= 3\) return/.test(ws), 'reason: stuck_not_marked');
  ok(ws.includes("e.type === 'seat.tick_stuck'"), 'reason: stuck_event_not_read');
}

// 13. 519d0 06:45 第 3、4 點:頂端「等你決定」件數讀右欄同一份數;「在想…」以 aibd 回合狀態(usage turn_started_at)收
{
  ok(/const all = Math\.max\(n, evCount\(1, evByCls\(\)\)\)/.test(ws) && /<span class="dqn">\$\{all\}<\/span>/.test(ws), 'reason: decide_counts_apart');
  ok(/if \(u && 'turn_started_at' in u\) return \{ running: !!\(u\.turn_started_at && live\)/.test(ws), 'reason: thinking_not_by_turn_state');
  ok(/if \(!start && j && !\/\^\(assistant\|stream_event\|user\)\$\/\.test/.test(ws), 'reason: hook_line_starts_turn');
}

// 14. 519d0 06:45 第 1、2 點:加一席看得到、改得了品牌預設模型(只在 aibd 有 default_model_set 時);額度卡有「換模型」(seat_model_set)
{
  const m = ws.match(/const MODEL_RE = (\/[^\n]*\/);/);
  ok(m, 'reason: model_check_moved');
  const re = eval(m[1]);
  for (const g of ['sonnet', 'claude-sonnet-4-5', 'gpt-5.5', '~opus', 'a/b:c']) ok(re.test(g), 'reason: good_model_refused ' + g);
  for (const b of ['--dangerously-skip-permissions', 'a b', '', '-x', 'a'.repeat(65), 'a;b']) ok(!re.test(b), 'reason: bad_model_taken ' + b);
  ok(/if \(hasAct\("default_model_set"\) !== true\) return "";/.test(ws), 'reason: default_model_shown_without_act');
  ok(/\$\{modelLine\(A, pv\)\}/.test(ws), 'reason: default_model_not_in_add');
  ok(/await act\("default_model_set", \{ provider: pv\.id, model: v \}\)/.test(ws), 'reason: default_model_not_sent');
  { // Andy 21:12「預設的模型,也應該是下拉式的指定,而不是用輸入的」:清單下拉 + 不指定;沒清單不出 [改];清單外不送
    const a = ws.indexOf('  function modelLine(A, pv) {'), b = ws.indexOf('\n  }\n', a) + 4, c = ws.indexOf('  async function dmSave(clear) {'), d = ws.indexOf('\n  }\n', c) + 4;
    const mx = { hasAct: () => true, dfltModel: (id) => mx.cur[id] || '', cur: {}, esc: (x) => String(x).replace(/</g, '&lt;'), sent: [], said: [], renders: 0, S: { add: { provider: 'claude' }, version: {} } };
    mx.render = () => { mx.renders++; }; mx.say = (t) => mx.said.push(t); mx.act = async (n, body) => { mx.sent.push([n, body]); return { default_models: {} }; }; mx.MODEL_ERR = {}; mx.actRefused = () => ''; mx.errText = () => 'E';
    const cl = { key: 'claude', id: 'claude', name: 'Claude', open: true, msrc: 'alias', models: [{ id: 'opus', label: 'Opus' }, { id: 'sonnet', label: 'Sonnet' }] }, gk = { key: 'grok', id: 'grok', name: 'Grok', open: true, models: null };
    mx.providers = () => [cl, gk]; mx.chvSpan = () => '<i>v</i>'; const dA = ws.indexOf('  function ddHtml('), dB = ws.indexOf('\n  }\n', dA) + 4; vm.createContext(mx); vm.runInContext(ws.slice(dA, dB) + ws.slice(a, b) + ws.slice(c, d) + '\nthis.ML = modelLine; this.DS = dmSave;', mx);
    const v0 = mx.ML({}, cl), vg = mx.ML({}, gk);
    mx.cur.claude = 'sonnet'; const vs = mx.ML({}, cl); mx.S.dd = 'dm'; const ve = mx.ML({ dm: { p: 'claude', v: 'sonnet' } }, cl), vx = mx.ML({ dm: { p: 'claude', v: 'foo' } }, cl), vb = mx.ML({ dm: { p: 'claude', v: 'opus', busy: true } }, cl); mx.S.dd = null;
    ok(v0.includes('data-ddk="dm" aria-haspopup="listbox" aria-expanded="false" aria-label="Claude 的預設模型"><span class="ddv">不指定(用 Claude 自己的預設)</span>') && !v0.includes('role="listbox"') && vs.includes('<span class="ddv">Sonnet</span>') && !vg.includes('data-ddk') && vg.includes('只有它自己的預設模型') && vg.includes('這一版 AIB 沒給 Grok 的模型清單'), 'reason: dm_one_model_no_edit ' + vg);
    ok(ve.includes('<div class="adm">預設模型 <span class="dd open">') && ve.includes('role="listbox" aria-label="Claude 的預設模型"') && ve.includes('aria-selected="false" data-ddpick="dm" data-ddv="">不指定(用 Claude 自己的預設)</button>') && ve.includes('class="ddo on" aria-selected="true" data-ddpick="dm" data-ddv="sonnet">Sonnet</button>') && !/<input|<select/.test(ve + vx) && vb.includes('disabled><span class="ddv">Opus</span>') && !vb.includes('role="listbox"') && vb.includes('存檔中…'), 'reason: dm_edit_is_select ' + ve);
    ok(vx.includes('aria-selected="true" data-ddpick="dm" data-ddv="" disabled>目前:foo(不在清單裡,請改選)</button>'), 'reason: dm_stray_value_not_kept ' + vx);
    lateChecks.push((async () => {
      const d1 = { p: 'claude', v: 'foo' }; mx.S.add.dm = d1; await mx.DS(false); const m1 = d1.msg, n1 = mx.sent.length;
      mx.S.add.dm = { p: 'claude', v: 'opus' }; await mx.DS(false); mx.S.add.dm = { p: 'claude', v: '' }; await mx.DS(true);
      ok(m1 === '只能選清單裡的模型' && n1 === 0 && JSON.stringify(mx.sent) === '[["default_model_set",{"provider":"claude","model":"opus"}],["default_model_set",{"provider":"claude","model":null}]]', 'reason: dm_out_of_list_not_sent ' + JSON.stringify([m1, mx.sent]));
      const i = ws.indexOf('  const MODEL_ERR = '); const ME = vm.runInContext('(' + ws.slice(ws.indexOf('{', i), ws.indexOf('};', i) + 1) + ')', vm.createContext({}));
      mx.MODEL_ERR = ME; mx.act = async () => { throw Object.assign(new Error('x'), { status: 400, code: 'default_model_not_listed' }); };
      const d2 = { p: 'claude', v: 'opus' }; mx.S.add.dm = d2; await mx.DS(false);
      ok(d2.msg === '這個模型現在不在這家的清單裡,重開視窗讀新清單再選' && d2.busy === false, 'reason: dm_not_listed_words ' + d2.msg);
    })());
    ok(ws.includes("if (key === 'dm') { const A = S.add, pv = A && providers().find((y) => y.key === A.provider && y.open); if (!pv || (A.dm && A.dm.busy)) return; A.dm = { p: pv.id, v: String(v || '') }; return dmSave(!A.dm.v); }") && !ws.includes('data-dmin') && !ws.includes('data-dmsel') && !ws.includes('data-dmedit'), 'reason: dm_select_saves_on_pick');
  }
  ok(/quota: lv === 3 && str\(c\.why\) === '額度'/.test(ws), 'reason: quota_card_not_read');
  ok(/if \(x\.quota && hasAct\('seat_model_set'\) === true\)/.test(ws), 'reason: swap_shown_without_act');
  ok(/await fingerAct\("seat_model_set", \{ seat_id: M\.seat, model: v, idem_key: idem\(\) \}\)/.test(ws), 'reason: swap_not_sent');
}

// 15b. c5d88 PLAN-skipstop F2:省時五格只在 aibd 有 time_saved 時畫;讀不到要說讀不到,不可以畫成 0;畫的是牆鐘(clock_ms)
{
  ok(/if \(hasAct\('time_saved'\) !== true\) return '';/.test(ws), 'reason: time_saved_without_act');
  ok(/if \(st !== 'ok'\) return head \+/.test(ws), 'reason: time_saved_not_ok_draws_boxes');
  ok(/typeof b\.clock_ms !== 'number'\) return head \+/.test(ws), 'reason: time_saved_missing_number_draws_zero');
  ok(ws.includes('tsDur(b.clock_ms)') && !/tsDur\(b\.total/.test(ws), 'reason: time_saved_shows_unit_time_sum');
  for (const w of ['not_installed', 'off', 'not_runnable', 'unreadable', 'no_answer', 'bad_answer']) ok(new RegExp('\\b' + w + ": '").test(ws), 'reason: time_saved_state_without_words ' + w);
  // f163c REVIEW-post884 M1:skipstop_tier_set 回 dropped = 刪掉最舊的幾組(數字);頁面要說刪了幾組,沒有就不說
  { const a = ws.indexOf('  function tierHtml('), b = ws.indexOf('\n  }\n', a); const src = a >= 0 && b > a ? ws.slice(a, b + 4) : '';
    const run = (r) => { const c = vm.createContext({ S: { tier: { r, at: 1 }, ts: null }, hasAct: () => true, esc: (x) => String(x), fmtMs: () => '0 秒', setTimeout: () => 0 }); vm.runInContext(src + '\nthis.f = tierHtml;', c); return c.f(); };
    const h2 = run({ effective_tier: 'normal', policy: {}, dropped: 2 }), h0 = run({ effective_tier: 'normal', policy: {} });
    ok(src.length > 500 && h2.includes('<div class="thm" role="status">範本超過 20 組，已刪掉最舊的 2 組</div>') && !h0.includes('範本超過') && !run({ effective_tier: 'normal', policy: {}, dropped: 0 }).includes('範本超過'), 'reason: tier_set_dropped_count_said ' + h2.slice(h2.indexOf('thm'), h2.indexOf('thm') + 200)); }
}
// 15d. c5d88 H1b 外掛區:沒有 plugin_list 不畫;開關只在有 plugin_set 且開關檔讀得懂(on 不是 null)時才有鈕;每個 runs 字與錯誤碼都有人話
{
  ok(/if \(hasAct\('plugin_list'\) !== true\) return '';/.test(ws), 'reason: plugins_without_act');
  ok(/const btn = canSet && p\.on !== null \?/.test(ws), 'reason: plugin_switch_shown_when_it_cannot_be_moved');
  ok(/act\('plugin_set', \{ name, on \}\)/.test(ws), 'reason: plugin_set_sends_more_than_name_and_on');
  for (const w of ['ok', 'off', 'paid_not_checked', 'no_such_command', 'no_sum', 'missing', 'outside', 'not_a_file', 'sum_differs', 'switches_unread']) ok(new RegExp('\\b' + w + ": '").test(ws), 'reason: plugin_runs_without_words ' + w);
  for (const w of ['page_only', 'no_such_plugin', 'bad_plugin_set', 'switch_not_written']) ok(new RegExp('\\b' + w + ": '").test(ws), 'reason: plugin_error_without_words ' + w);
}
// 15c. c5d88 F2 省時看板(saved.html):CSP 是 style-src 'self' ⇒ 不可以有 style="";只畫 aibd 給的數字;
//      缺一個數字整份不畫;只有數字變了才翻(沒有用時鐘加秒);每個 state 都有人話
{
  const html = read('apps/web/dist/saved.html'), js = read('apps/web/dist/saved.js'), css = read('apps/web/dist/saved.css');
  ok(!/\sstyle=/.test(html) && !/innerHTML|insertAdjacentHTML|document\.write/.test(js), 'reason: saved_inline_style_or_html_injection');
  ok(/<script src="saved\.js" defer><\/script>/.test(html) && !/<script>[^<]/.test(html), 'reason: saved_inline_script');
  ok(js.includes("type: 'time_saved'") && !/\bDate\.now\(\)/.test(js), 'reason: saved_counts_by_the_clock');
  ok(/if \(n\.some\(\(x\) => typeof x !== 'number' \|\| !\(x >= 0\)\)\) return null;/.test(js), 'reason: saved_missing_number_is_drawn');
  ok(/\$\('board'\)\.hidden = \$\('tiles'\)\.hidden = \$\('pill'\)\.hidden = !whole;/.test(js), 'reason: saved_board_shown_without_a_whole_answer');
  ok(/else if \(c\.target !== d\[i\]\) roll\(/.test(js), 'reason: saved_flips_without_a_change');
  for (const w of ['not_installed', 'off', 'not_runnable', 'unreadable', 'no_answer', 'bad_answer', 'no_credential', 'offline']) ok(new RegExp('\\b' + w + ': \\[').test(js), 'reason: saved_state_without_words ' + w);
  ok(/\.flap\{--wood:url\("data:image\/svg\+xml/.test(css) && !/url\(["']?(https?:|\/)/i.test(css) && !/@import|@font-face/.test(css), 'reason: saved_css_fetches_something');
  ok(ws.includes('href="saved.html"'), 'reason: saved_page_not_linked');
}
// 15. b4297 CARD-add-test-host r0:測試機區塊只在 aibd 有 test_host_list 時畫;加 / 收回走指紋兩段;why 代碼都有人話
{
  ok(/if \(hasAct\('test_host_list'\) !== true\) return '';/.test(ws), 'reason: test_host_without_act');
  ok(/await fingerAct\(kind === 'add' \? 'test_host_add' : 'test_host_remove', \{ name \}/.test(ws) && !/act\('test_host_add'/.test(ws), 'reason: test_host_without_finger');
  for (const w of ['reached_through_something_else', 'config_has_match_or_include', 'no_identity_file', 'identity_file_not_absolute', 'value_with_a_token', 'port', 'aibd_own_key']) ok(new RegExp('\\b' + w + ': ').test(ws), 'reason: why_without_words ' + w);
  for (const c of ['no_receipt_gate', 'not_a_mac', 'owner_login_failed', 'write_failed', 'remove_failed', 'page_only']) ok(new RegExp('\\b' + c + ': ').test(ws), 'reason: error_without_words ' + c);
  ok(/r\.reason === 'gate_did_not_answer'/.test(ws), 'reason: gate_silence_not_shown');
  ok(/const half = 'half' in m \? m\.half === true :/.test(ws), 'reason: half_field_not_read');
  // ebab8 11:56(客戶 Windows 截圖):沒登記過測試機 ⇒ 收成一行、不列主機名 / 位址 / 紅叉;按了才只列能用的,不能用的只寫幾台
  {
    const a = ws.indexOf('  const TH_L = {'), b = ws.indexOf('  async function thAct(');
    ok(a > 0 && b > a, 'reason: th_collapse_slice');
    const LS = {}, loads = [];
    const box = { S: {}, hasAct: () => true, esc: (x) => String(x), thLoad: () => { loads.push(1); }, TH_WHY: {}, TH_ERR: {}, setTimeout: (f) => f(), navigator: { languages: ['zh-TW'] }, localStorage: { getItem: (k) => (k in LS ? LS[k] : null), setItem: (k, v) => { LS[k] = String(v); }, removeItem: (k) => { delete LS[k]; } } };
    vm.createContext(box);
    vm.runInContext('const askLang = () => { const l = String(navigator.languages[0]).toLowerCase(); return /^ja/.test(l) ? "ja" : /^en/.test(l) ? "en" : /^ko/.test(l) ? "ko" : "zh-TW"; };\n' + ws.slice(a, b) + '\nthis.testHostHtml = testHostHtml; this.thWantSet = thWantSet; this.thWhy = thWhy; this.thErr = thErr; this.thX = thX; this.TH_WHY_L = TH_WHY_L; this.TH_ERR_L = TH_ERR_L;', box);
    // ebab8 12:00:沒按過 ⇒ 不呼叫 test_host_list(不讀 ssh 設定)、只出一行 + 鈕
    { const h0 = box.testHostHtml(); ok(loads.length === 0 && /data-thopen="1"/.test(h0) && /按了才讀/.test(h0), 'reason: th_reads_before_asked ' + loads.length + ' ' + h0.slice(0, 200)); }
    box.thWantSet(true); box.testHostHtml(); ok(loads.length === 1 && LS['aib.th.want'] === '1', 'reason: th_want_not_loading ' + loads.length);
    box.thWantSet(false); box.S.thWant = null; loads.length = 0; box.testHostHtml(); ok(loads.length === 0 && !('aib.th.want' in LS), 'reason: th_close_still_reads ' + loads.length);
    const bad = (w) => ({ name: 'srv-' + w, address: 'ai@host-' + w + '.example:2202', usable: false, pinned: false, why: 'reached_through_something_else' });
    const list = [bad(1), bad(2), bad(3), { name: 'okbox', address: 'ai@okbox.example:22', usable: true, pinned: false }];
    box.S.th = { list, pinned: 0, max: 16, row: {} };
    let h = box.testHostHtml();
    // 工作台瘦身(Andy 11-27 20:0x 准):按過「加」的開發機只自動讀,不再自動攤開清單
    box.S.thWant = true; { const hw = box.testHostHtml(); ok(!/okbox|srv-/.test(hw) && /data-thopen="1"/.test(hw), 'reason: th_want_lists_without_asking ' + hw.slice(0, 200)); } box.S.thWant = null;
    ok(/data-thopen="1"/.test(h) && !/srv-|okbox|example|❌/.test(h), 'reason: th_not_collapsed ' + h.slice(0, 200));
    box.S.th.open = true; h = box.testHostHtml();
    ok(/okbox/.test(h) && !/srv-|host-|❌/.test(h) && /另有 3 台不能用/.test(h) && /data-thclose="1"/.test(h), 'reason: th_open_lists_bad_or_misses_good ' + h.slice(0, 300));
    box.S.th = { list: [Object.assign({}, list[3], { pinned: true }), bad(1)], pinned: 1, max: 16, row: {} }; h = box.testHostHtml();
    // 工作台瘦身:有加過的 ⇒ 一行「測試機 N 台 · 可跑收據 M」+ 看;不列名字、不列位址;按「看」才列,列的時候有收起
    ok(/<b>測試機<\/b><span class="hv">1 台 · 可跑收據 1<\/span>/.test(h) && /data-thsee="1"/.test(h) && !/okbox|example|srv-|data-thopen/.test(h), 'reason: th_kept_not_one_line ' + h.slice(0, 300));
    box.S.th.see = true; h = box.testHostHtml();
    ok(/okbox/.test(h) && /可跑收據/.test(h) && /data-thsee="0"/.test(h) && !/srv-|data-thopen/.test(h), 'reason: th_see_not_listing ' + h.slice(0, 300));
    { const o = box.S.th; box.S.th = { list: [Object.assign({}, list[3], { pinned: true }), { name: 'halfbox', address: 'z', usable: true, pinned: false, half: true }], pinned: 1, max: 16, row: {} };
      const hh = box.testHostHtml(); ok(/2 台 · 可跑收據 1</.test(hh), 'reason: th_sum_counts_half_as_ready ' + hh); box.S.th = o; }
    box.navigator.languages = ['en-US']; box.S.th.see = false; h = box.testHostHtml(); ok(/1 added · 1 run receipts/.test(h) && /Show/.test(h) && !/[\u4e00-\u9fff]/.test(h), 'reason: th_sum_not_english ' + h); box.navigator.languages = ['zh-TW'];
    ok(ws.includes("if (S.th && (S.th.list || S.th.err) && !S.th.loading && Date.now() - (S.th.at || 0) > 30000) thLoad();") && ws.includes("row: (S.th && S.th.row) || {}, open: !!(S.th && S.th.open), see: !!(S.th && S.th.see) }") && ws.includes("errText(e), at: Date.now(), row: {}, open: !!(S.th && S.th.open), see: !!(S.th && S.th.see) }"), 'reason: th_never_rereads_so_new_host_missing');
    box.navigator.languages = ['en-US']; box.S.th = { list: [bad(1)], pinned: 0, max: 16, row: {} }; h = box.testHostHtml();
    ok(/A developer feature/.test(h) && /Add from this computer/.test(h), 'reason: th_collapse_not_english ' + h.slice(0, 200));
    box.S.th.open = true; h = box.testHostHtml();
    ok(/AIB can use/.test(h) && /1 more can't be used/.test(h) && !/srv-/.test(h), 'reason: th_open_empty_words ' + h.slice(0, 300));
    // f163c 5d00 N1:英文頁的測試機塊沒有中文(標題 / 收據可用 / 重讀 / 列狀態 / 鈕)
    ok(/<b>Test machines<\/b>/.test(h) && /Usable for receipts 0 \/ max 16/.test(h) && />Reload</.test(h) && !/[\u4e00-\u9fff]/.test(h), 'reason: th_header_not_english ' + h.slice(0, 300));
    box.S.th = { list: [{ name: 'okbox', address: 'x', usable: true, pinned: true }, { name: 'nbox', address: 'y', usable: true, pinned: false }], pinned: 1, max: 16, row: {}, open: true }; h = box.testHostHtml();
    ok(/Runs receipts/.test(h) && />Take back</.test(h) && />Add</.test(h) && /Not added/.test(h) && !/[\u4e00-\u9fff]/.test(h), 'reason: th_rows_not_english ' + h.slice(0, 400));
    box.S.th = null; box.S.thWant = false; h = box.testHostHtml(); ok(/<b>Test machines<\/b>/.test(h) && !/[\u4e00-\u9fff]/.test(h), 'reason: th_collapsed_title_not_english ' + h);
    // ebab8 21:51 客戶 Windows:測試機是開發用(收據、只收 Mac)⇒ Windows 整塊不出;Mac 照舊。用 ws.js 真的 thDev 那一行
    { const dl = ws.split('\n').find((l) => l.startsWith('  const thDev = ')); ok(!!dl, 'reason: th_dev_line_found');
      vm.runInContext(dl.trim().replace('const thDev', 'this.thDev') , box); box.win = false; box.fpWin = () => box.win;
      box.S.th = null; box.S.thWant = false; const hm = box.testHostHtml(); box.win = true; const hw = box.testHostHtml(); box.S.thWant = true; const hw2 = box.testHostHtml(); box.S.thWant = false;
      ok(hm === '' && hw === '' && hw2 === '', 'reason: th_hidden_on_windows ' + hm + hw + hw2); // Andy 22:0x 兩平台一致:沒 dev 欄兩邊都藏
      box.win = false; box.S.version = { dev: false }; const hd0 = box.testHostHtml(); box.S.version = { dev: true }; box.win = true; const hd1 = box.testHostHtml(); box.win = false; const hd2 = box.testHostHtml(); box.S.version = { dev: 'yes' }; const hd3 = box.testHostHtml(); delete box.S.version;
      ok(hd0 === '' && /data-thopen="1"/.test(hd1) && /data-thopen="1"/.test(hd2) && hd3 === '', 'reason: th_follows_dev_flag ' + hd0 + hd3);
      ok(ws.includes("    mac_only: '測試機目前只支援 Mac', no_receipt_gate:"), 'reason: th_mac_only_words'); box.navigator.languages = ['en-US']; ok(box.thErr('mac_only') === 'Test machines work only on a Mac for now', 'reason: th_mac_only_en'); box.navigator.languages = ['zh-TW'];
      box.thDev = undefined; box.fpWin = undefined; }
    box.S.thWant = null;
    for (const l of ['zh-TW', 'en', 'ja', 'ko']) ok(new RegExp("^ +" + (l === 'zh-TW' ? "'zh-TW'" : l) + ': \\{"title":', 'm').test(ws.slice(a, b)), 'reason: th_x_missing_lang ' + l);
    // f163c b67 / de39 N1:不能用原因 / 加收回錯誤 / 面板字也四語;每個中文碼在英日韓表都有
    { const keysOf = (name) => { const m = ws.match(new RegExp('const ' + name + ' = \\{([\\s\\S]*?)\\n  \\};')); return m ? [...m[1].matchAll(/\b([a-z_]+): '/g)].map((x) => x[1]) : []; };
      const kw = keysOf('TH_WHY'), ke = keysOf('TH_ERR');
      ok(kw.length === 7 && ke.length === 12, 'reason: th_zh_tables_moved ' + kw.length + ' ' + ke.length);
      for (const l of ['en', 'ja', 'ko']) { ok(kw.every((k) => box.TH_WHY_L[l] && box.TH_WHY_L[l][k]), 'reason: th_why_missing ' + l); ok(ke.every((k) => box.TH_ERR_L[l] && box.TH_ERR_L[l][k]), 'reason: th_err_missing ' + l); }
      box.navigator.languages = ['en-US'];
      ok(box.thWhy('port') === "This machine's ssh settings can't be understood" && box.thErr('not_a_mac') === "That machine isn't a Mac, so it can't run receipts yet", 'reason: th_why_err_not_english ' + box.thWhy('port'));
      const X = box.thX(); ok(['tap', 'given', 'give', 'cantGive', 'evid', 'testNo', 'unsupported'].every((k) => X[k] && !/[\u4e00-\u9fff]/.test(X[k])), 'reason: th_panel_words_not_english');
      box.S.th = { list: [{ name: 'x1', usable: false, why: 'nope_code' }], row: {}, open: true }; box.S.thWant = true;
      box.navigator.languages = ['ja-JP']; ok(box.thX().unsupported === '未対応', 'reason: th_unsupported_not_japanese');
      box.navigator.languages = ['zh-TW']; box.S.thWant = null; box.S.th = null; }
    for (const l of ['zh-TW', 'en', 'ja', 'ko']) ok(new RegExp("^ +" + (l === 'zh-TW' ? "'zh-TW'" : l) + ": \\{ sum: .*, none: ", 'm').test(ws.slice(a, b)), 'reason: th_words_missing_lang ' + l);
    ok(/if \(x\.closest\('\[data-thopen\]'\)\) \{ thWantSet\(true\); if \(!S\.th \|\| !S\.th\.list\) await thLoad\(\);/.test(ws) && /if \(x\.closest\('\[data-thclose\]'\)\) \{ thWantSet\(false\); S\.th = null;/.test(ws), 'reason: th_open_close_not_wired');
  }
  // ebab8 11:56:輸入框上方黃字印了 send_history_list / fav_add / screen_capture ⇒ 白話四語、灰字、只缺截圖時不出
  {
    ok(!/AIB 還沒有 \$\{esc\(miss\.join/.test(ws), 'reason: ct_miss_prints_act_names');
    ok(/\$\{miss\.some\(\(t\) => t !== 'screen_capture'\) \? `<div class="ctn ctmiss">\$\{esc\(ctMissWord\(\)\)\}<\/div>` : ''\}/.test(ws), 'reason: ct_miss_not_plain');
    const a = ws.indexOf('  const CT_MISS = {'), b = ws.indexOf('  function chatTools() {');
    const box = { navigator: { languages: ['ja-JP'] } }; vm.createContext(box);
    vm.runInContext('const askLang = () => { const l = String(navigator.languages[0]).toLowerCase(); return /^ja/.test(l) ? "ja" : /^en/.test(l) ? "en" : /^ko/.test(l) ? "ko" : "zh-TW"; };\n' + ws.slice(a, b) + '\nthis.w = ctMissWord;', box);
    ok(/お気に入り/.test(box.w()), 'reason: ct_miss_not_japanese');
    for (const l of ['en-US', 'ko-KR', 'zh-TW']) { box.navigator.languages = [l]; ok(!/send_history|fav_add|screen_capture|aibd/.test(box.w()) && box.w().length > 10, 'reason: ct_miss_word_bad ' + l); }
  }
}

// 16. 519d0 10:07(Andy 09:4x–10:05 在預覽撞到的四處)
{
  ok(ws.includes("const SB_NAME = '交回本機原倉(新分支)'") && !ws.includes('>送回倉(建新分支)<'), 'reason: send_back_still_named_vaguely');
  ok(/main 沒動,也還沒上 GitHub/.test(ws), 'reason: send_back_done_without_main_untouched');
  ok(/if \(sbb && sbHeld\(sbb\.dataset\.sendback\)\)/.test(ws), 'reason: busy_seat_send_back_silent');
  // G4 跟上(5d33a REVIEW-g4a r3 N3):開著閒著的席頁面不擋;只看 aibd 的 sendable,不看 running()
  ok(/const sbHeld = \(id\) => \{[^\n]*rc\.sendable === false; \};/.test(ws), 'reason: send_back_held_not_by_sendable');
  {
    const at = ws.indexOf('function sendBackHtml(s) {');
    const body = ws.slice(at, ws.indexOf('\n  }\n', at));
    ok(at > 0 && !/running\(/.test(body), 'reason: idle_open_seat_told_to_stop');
  }
  ok(!/先按這一席的「停止」,停好再按/.test(ws), 'reason: stop_still_asked_before_send_back');
  ok(/if \(S\.sbMsg && S\.sbMsg\.bad\) say\(S\.sbMsg\.text, 'err'\)/.test(ws), 'reason: send_back_error_only_in_seat_box');
  // Andy 11-26 02:0x「用那台既有的登入,過期或沒有一樣彈出綁定視窗」(TABLE-win-login-on-open-fc7f9-1126 §F,08de5 定案 1–4)
  ok(!/終端機打 (claude|codex)/.test(ws) && !/LOGIN\[p\.key\]/.test(ws) && /not_logged_in: '這台還沒登入' \};/.test(ws), 'reason: win_login_no_terminal');
  { // 08de5 f04c0e6d3d:不在 Mac 只看登入檔(login_check file_only)⇒ 不叫再登入、不出登入鈕;沒這欄 / 別家照舊
    const a = ws.indexOf('  function providers() {'), b = ws.indexOf('\n  }\n', a) + 4;
    const px = { BRAND_ALIAS: { agy: 'agy', claude: 'claude' }, ADD_BRANDS: [['agy', 'Antigravity', ''], ['claude', 'Claude', '']], HOLD_BRANDS: {}, MODEL_RE: /./ };
    vm.createContext(px); vm.runInContext(ws.slice(a, b) + '\nthis.P = providers;', px);
    px.S = { version: { capabilities: { providers: [{ id: 'agy', open: false, reason: 'not_logged_in', login_check: 'file_only' }, { id: 'claude', open: false, reason: 'not_logged_in', login_check: 'file_only' }] } } }; const r1 = px.P();
    px.S.version.capabilities.providers[0].login_check = undefined; const r2 = px.P();
    ok(a > 0 && r1[0].why === '可能其實登入著:這台的 AIB 只看得到它的登入檔,認不出來' && r1[0].nl === false && r1[0].fo === true && r1[1].fo === true && r2[0].why === '這台還沒登入' && r2[0].nl === true && r2[0].fo === false, 'reason: agy_file_only_not_told_to_login ' + JSON.stringify([r1[0], r2[0]]));
    // 3e53b 20:36:登入鈕降成次要、別拿掉(真的沒登入的人還要用)
    ok(ws.includes(`p.fo && RELOG_NAME[p.key] ? '。<small class="anfo">如果你確定沒登入過,按這裡登入:</small>' + addLoginCard(p.key) :`) && ws.includes('providers().some((p) => p.key === pv && (p.nl || p.fo))));'), 'reason: agy_file_only_keeps_login_secondary');
    ok(/\.anop \.anfo\+\.anlc \.k,\.anop \.anfo\+\.anlc button\{font-size:12px;min-height:44px;opacity:\.85\}/.test(read('apps/web/dist/ws.css')), 'reason: agy_file_only_login_small');
    ok(read('apps/web/dist/ws.css').includes('.adlg .aptp .anfo+.anlc .k,.adlg .aptp .anfo+.anlc button{font-size:12px;min-height:44px;opacity:.85}'), 'reason: agy_file_only_login_small_in_tab');
  }
  ok(/nl: !!\(p && !p\.open && p\.reason === 'not_logged_in'\)/.test(ws) && /\$\{p\.nl && RELOG_NAME\[p\.key\] \? '。' \+ addLoginCard\(p\.key\) :/.test(ws) && ws.includes('(tp.nl || A.needLogin === tp.key ? tpGrey ? `<div class="apn anl">${addLoginCard(tp.key)}</div>` : `<div class="apn anl">這台的 ${esc(tp.name)} 還沒登入。${addLoginCard(tp.key)}</div>`') && /const addLoginCard = \(k\) => `<span class="anlc">\$\{relogHtml\(k\)\}<\/span>`;/.test(ws), 'reason: win_login_card_in_add_dialog');
  ok(/const nl = e && \(e\.code === 'not_logged_in' \|\| e\.reason === 'not_logged_in' \|\| \(e\.body && e\.body\.reason === 'not_logged_in'\)\);/.test(ws) && /if \(nl && RELOG_NAME\[A\.provider\]\) \{ A\.needLogin = A\.provider;/.test(ws), 'reason: win_login_409_card');
  ok(/S\.version = await soft\(get\('\/api\/v1\/version'\)\)\.catch\(\(\) => S\.version\); \/\/ 08de5 定案 4[^\n]*\n[^\n]*\n\s*if \(inAdd && S\.add === A\) \{ const snap = A\.needLogin === pv \? A\.nlSnap : null; A\.needLogin = null; A\.nlSnap = null; A\.msg = ''; A\.err = false; if \(snap\) return doAdd\(snap\); \}/.test(ws), 'reason: win_login_refetch_and_retry');
  // f163c L1 / 3e53b M1:登入完自動再送只在 body 跟被擋那次一樣;換品牌 / 換模式就不送、只叫人自己按
  {
    const src = (ws.match(/  const addSnap = \(b\) => [^\n]*/) || [''])[0], c = {}; vm.createContext(c); vm.runInContext(src.replace('const addSnap', 'this.addSnap'), c);
    const b = { provider: 'claude', mode: 'safe', persona_uid: 'p1', idem_key: 'k1' }, s0 = c.addSnap(b);
    ok(typeof c.addSnap === 'function' && c.addSnap(Object.assign({}, b, { idem_key: 'k2' })) === s0 && c.addSnap(Object.assign({}, b, { provider: 'codex' })) !== s0 && c.addSnap(Object.assign({}, b, { mode: 'dgrs' })) !== s0 && c.addSnap(Object.assign({}, b, { persona_uid: 'p2' })) !== s0, 'reason: win_login_retry_only_same_body');
    ok(/if \(typeof onlySnap === 'string' && addSnap\(body\) !== onlySnap\) \{ A\.busy = false; A\.msg = '已登入;設定跟剛才被擋那次不一樣,沒有自動開,請確認後按「開」'; A\.err = false; return render\(\); \}\n\s*A\.nlSnap = addSnap\(body\);\n\s*const r = await fingerAct\('seat_open', body,/.test(ws) && !/body\.ticket|ticket: A\./.test(ws), 'reason: win_login_retry_gate_before_open');
  }
  ok(ws.includes("login_not_tried_here: '這一版 AIB 在 Windows 先只支援 Claude,這一家要等下一版',"), 'reason: win_login_not_tried_no_terminal');
  {
    // ebab8 03:34:501 login_not_tried_here 四語都說這一版 Windows 先只支援 Claude、沒有終端機;不認得的鍵(constructor)不查表
    const a = ws.indexOf('  const RELOG_WHY = {'), b = ws.indexOf('\n  };\n', ws.indexOf('  const relogWhy = (e) => {', a)), src = ws.slice(a, b + 5);
    const c = vm.createContext({ lang: 'zh-TW', FINGER_GONE: 'FG', errText: (e) => 'ERR:' + (e && e.code) });
    vm.runInContext('const askLang = () => lang;\n' + src + '\nthis.f = relogWhy;', c);
    const want = { 'zh-TW': '這一版 AIB 在 Windows 先只支援 Claude,這一家要等下一版', en: 'This version of AIB supports only Claude on Windows for now; this one comes in a later version', ja: 'この版の AIB は Windows ではまず Claude だけに対応しています。こちらは次の版で対応します', ko: '이번 버전의 AIB는 Windows에서 우선 Claude만 지원합니다. 이 서비스는 다음 버전에서 지원합니다' };
    for (const [l, w] of Object.entries(want)) { c.lang = l; const g = c.f({ status: 501, body: { reason: 'login_not_tried_here' } }); ok(g === w && !/終端機|terminal|ターミナル|터미널/i.test(g), 'reason: win_login_not_tried_4lang ' + l + ' ' + g); }
    c.lang = 'en'; ok(c.f('login_running') === '已經有一輪登入在跑' && c.f({ code: 'constructor' }) === 'ERR:constructor', 'reason: relog_why_own_keys ' + c.f({ code: 'constructor' }));
  }
  ok(/data-addpv="1">去預覽開席</.test(ws), 'reason: mother_page_plus_no_preview_way');
  ok(/回了失敗碼/.test(ws), 'reason: nonzero_exit_marked_error');
  ok(/function repoTag\(s\)/.test(ws) && /\$\{repoTag\(s\)\}/.test(ws), 'reason: seat_card_without_repo_tag');
}

// 17. Andy 10:26 截圖:「各席現在」兩條橫線 = 列內 <b class="w"> 吃到流程站點的 .w::before(position:absolute、left:-50%、width:100%)
{
  ok(!/<b class="w">/.test(ws), 'reason: seat_now_word_takes_station_line');
  const css = fs.readFileSync(path.join(__dirname, '../dist/ws.css'), 'utf8');
  ok(/\.w::before\{/.test(css) && [...ws.matchAll(/<(?:b|span|i|em|small) class="w[ "]/g)].length === 0, 'reason: inline_w_class_besides_station');
}

// 18. 6f1cb FINDING-cutover r0:第一句 409 不算失敗、延後重試;不叫網頁席寫記憶夾
{
  ok(/if \(e && e\.status === 409\) f\.next = Date\.now\(\) \+ 10000; else f\.tries\+\+;/.test(ws), 'reason: first_line_409_counts_as_failure');
  ok(!/寫進你自己的記憶夾/.test(ws), 'reason: web_seat_told_to_write_memory_dir');
}

// ebab8 12:12(Andy 12:1x 徹查 Windows 開席):Windows 上本人確認字寫 Windows Hello、不寫指紋;persona_add / brain_add 沒接 ⇒ 照實「這一版還不能從頁面新增」
{
  const a = ws.indexOf('  const fpWin = () =>'), b = ws.indexOf('  const FP_SEE = ');
  ok(a > 0 && b > a, 'reason: fp_say_slice');
  const box = { S: { version: { os: 'windows' } }, globalThis: {} }; vm.createContext(box);
  vm.runInContext(ws.slice(a, b) + '\nthis.fpSay = fpSay;', box);
  const W = (t) => box.fpSay(t);
  ok(W('開之前要按一次指紋') === '開之前要用 Windows Hello 確認一次' && W('開的時候不用按指紋(做事席照舊在沙盒裡)') === '開的時候不用 Windows Hello 確認(做事席照舊在沙盒裡)' && W('等指紋…') === '等 Windows Hello…', 'reason: fp_say_windows_words ' + W('開之前要按一次指紋'));
  ok(W('按這台的指紋,在瀏覽器重新登入 Claude') === '用這台的 Windows Hello 確認,在瀏覽器重新登入 Claude', 'reason: fp_say_relogin ' + W('按這台的指紋,在瀏覽器重新登入 Claude'));
  // 這條流程用到的錯誤表,Windows 上整張沒有「指紋」
  for (const name of ['RELOG_WHY', 'REPO_WHY']) {
    const m = ws.match(new RegExp('  const ' + name + ' = \\{([\\s\\S]*?)\\n  \\};'));
    const vals = m ? [...m[1].matchAll(/'([^']*指紋[^']*)'/g)].map((x) => x[1]) : [];
    ok(vals.length >= 2 && vals.every((v) => !W(v).includes('指紋')), 'reason: fp_say_left_finger ' + name + ' ' + vals.map(W).filter((v) => v.includes('指紋')).join(' | '));
  }
  box.S.version = { os: 'macos' }; ok(W('開之前要按一次指紋') === '開之前要按一次指紋', 'reason: fp_say_changed_mac');
  box.S.version = null; box.S.thermal = { os: 'windows' }; ok(W('按指紋') === '用 Windows Hello 確認', 'reason: fp_say_no_thermal_fallback');
  // ebab8 13:3x 第三包:靜態畫面的本人確認字也跟平台走(LIST-fingerword 36 處;雜湊 / 主機金鑰的「指紋」不算)
  { const G = "(typeof fpSay === 'function' ? fpSay : (t) => t)(";
    const PH = ['設定或改要按一次本人指紋。', '未經指紋的開啟', '打開要 Andy 在這台按指紋', '指紋窗只列段名與字數', '要按這台的指紋', '② 存進這台(按指紋)', '按這台的指紋,把這一席升成受信任 12 小時', '不用指紋;搬回後舊席收信要用 1.x 指令重開', '按指紋搬', '把一個舊式席的信改送到這一席(要按這台的指紋)', '每台按一次指紋', '逐台按指紋', '按指紋', '請在這台按指紋;按完再點一次', '要先按指紋確認是你本人,這版 AIB 還沒接上指紋;這張卡留著,接好再按'];
    const miss = PH.filter((p) => !ws.includes(G + "'" + p + "')")); ok(!miss.length, 'reason: fp_win_static_wrapped ' + miss.join(' | '));
    ok(PH.every((p) => !W(p).includes('指紋')), 'reason: fp_win_static_words ' + PH.map(W).filter((x) => x.includes('指紋')).join(' | '));
    ok(ws.includes('const thErr = (c) => ' + G + '(') && ws.includes(G + "DRV_ERR[rs] || '') || errText(e)") && ws.includes('${esc(' + G + 'C.actMsg))}') && ws.includes(G + 'REC[k])} <i>') && ws.includes('${esc(' + G + 'REC[k]))}</b>'), 'reason: fp_win_maps_wrapped');
    ok(ws.includes("return { text: (typeof fpWin === 'function' && fpWin()) ? '這台用 Windows Hello 確認是你本人,不用密語'") && ws.includes("${(typeof fpWin === 'function' && fpWin()) ? '請在這台電腦跳出的 <b>Windows Hello</b>"), 'reason: fp_win_pw_fpc_branch'); }
  ok(W('主機金鑰指紋不對,這台可能被換過') === '主機金鑰指紋不對,這台可能被換過' && W('按指紋;主機金鑰指紋 ab') === '用 Windows Hello 確認;主機金鑰指紋 ab', 'reason: fp_say_keeps_hostkey_hash ' + W('按指紋;主機金鑰指紋 ab'));
  { const G = "(typeof fpSay === 'function' ? fpSay : (t) => t)("; const miss = ["S.hint = " + G + "msg)", "return " + G + "TICK_WHY[k]", "const tickOkWhy = (t) => " + G, "return " + G + "RCP_WHY[rs]", "return " + G + "T[rs] || errText(e))", "return " + G + "TRUST_WHY[rs]", "return " + G + "MOVE_WHY[rs]", "'沒有交回:' + " + G + "SB_WHY[k] || errText(e))", "G.msg = " + G + "GHTOK_WHY[rs]", "S.pushOff = " + G + "PUSH_WHY[rs])", "? " + G + "GHTOK_WHY[rs])", "S.prOff = " + G + "PR_WHY[rs])", "const ppWhy = (e) => " + G + "PP_WHY[", "const netWhy = (e) => " + G + "NET_WHY[", "return " + G + "HS_WHY[c] || REPO_WHY[c]", "return " + G + "PT_WHY[c] || REPO_WHY[c]", ": gateWhy(e) ? " + G + "gateWhy(e))", '<div class="apn apfn">${' + G + '`¹ '].filter((x) => !ws.includes(x)); ok(!miss.length, 'reason: fp_win_why_wrapped ' + miss.join(' | ')); }
  // ebab8 13:4x 總刀:畫面上任何字面「指紋」都要經 fpSay;例外只有下面三種(新加的字不在表上 ⇒ 紅,要先分類)
  { const SINK = ['PV_CARRIED', 'TH_ERR', 'TICK_WHY', 'tickOkWhy', 'DRV_ERR', 'REC', 'RCP_WHY', 'SB_WHY', 'PUSH_WHY', 'PR_WHY', 'GHTOK_WHY', 'TRUST_WHY', 'RELOG_WHY', 'MOVE_WHY', 'REPO_WHY', 'PP_WHY', 'NET_WHY', 'SR_W', 'UPD_W', 'EZ_W', 'ideaAnswer', 'reviewSeen']; // 顯示端已包 fpSay(fp_win_why_wrapped / fp_win_maps_wrapped 核)
    const SELF = ['FP_WIN_SAY', 'fpSay']; // 換字表本身
    const BYAIBD = ['OM_L', 'PAIR_WAIT_KK'];  // PAIR_WAIT_KK:aibd 的 key_kind 說這台是 Touch ID 才出指紋字,Windows 走 pairSay 不會讀它(pair_wait_key_kind 核); // 本人確認方式:哪一句由 aibd 回的 method 決定(Windows 一律 windows_hello,那句的「指紋」是 Windows Hello 的選項之一),不能再經 fpSay 換字;om_windows_no_choice 核
    const KEEP = [['FP_WHAT', '機器與金鑰指紋'], ['pvDialog', '預覽的指紋不對'], ['pvDialog', '這一份的指紋(sha256'], ['hsRow', '驗證窗列出指紋、真的 IP'], ['upConsent', '清單指紋'], ['hsLine', '指紋 '], // 雜湊 / 主機金鑰,不是本人確認
      ['OWNER_WHY', 'Touch ID 現在讀不到'], ['pwText', '這台用系統本人驗證(指紋或登入密碼)'], ['fpcHtml', '跳出的<b>系統視窗</b>按指紋'], // Mac 分支
      ['OWNER_PIN_HOW', '不用指紋或臉部辨識的硬體'], ['OC_W', '不需要指紋或臉部辨識的硬體'], ['OC_W', '指紋や顔認証']]; // Windows 說明「不需要指紋硬體」
    const COND = [['repoSec', "A.mode === 'work' ? '開的時候不用按指紋"]]; // 包在 fpSay(條件式) 裡,最近的引號前不是 fpSay(:這裡核整句真的在 fpSay( 裡
    COND.forEach(([o, t]) => ok(ws.includes("(typeof fpSay === 'function' ? fpSay : (t) => t)(" + t), 'reason: fp_win_cond_wrapped ' + o));
    const bad = []; let owner = '';
    ws.split('\n').forEach((l, i) => { const m = /^  (?:const|let|function|async function) ([A-Za-z_$][\w$]*)/.exec(l); if (m) owner = m[1];
      if (/^\s*\/\//.test(l)) return; const ci = l.search(/\s\/\/\s/);
      for (let j = l.indexOf('指紋'); j >= 0; j = l.indexOf('指紋', j + 1)) { if (ci >= 0 && j > ci) break;
        let q = j - 1; while (q >= 0 && l[q] !== "'" && l[q] !== '`') q--; const pre = l.slice(0, Math.max(q, 0));
        if (q >= 0 && /fpSay : \(t\) => t\)\($/.test(pre)) continue;
        if (SINK.includes(owner) || SELF.includes(owner) || BYAIBD.includes(owner)) continue;
        if (KEEP.some(([o, t]) => o === owner && l.slice(Math.max(0, j - 30), j + 30).includes(t))) continue;
        if (COND.some(([o, t]) => o === owner && l.slice(Math.max(0, j - 80), j + 60).includes(t.slice(t.indexOf("'") + 1)))) continue;
        bad.push((i + 1) + ' ' + owner + ' ' + l.slice(Math.max(0, j - 20), j + 12)); } });
    ok(!bad.length, 'reason: fp_win_every_shown_word ' + bad.join(' | '));
    // 3e53b r2 / f163c 7e874c13 N1:SINK 表整表放行 ⇒ 再核每個表的每個用處:同句已在 fpSay( 裡、點名的固定欄位值不含指紋、只拿來判斷有沒有這個鍵、或在 errText0 / gateWhy 裡(呼叫端已包)
    // 3e53b r3 / f163c 36317e8b N1:要真的還在 fpSay( 的括號裡(fpSay(a) + T.x 不算)
    const inG = (pre) => { const K = 'fpSay : (t) => t)('; for (let i = pre.indexOf(K); i >= 0; i = pre.indexOf(K, i + 1)) { let d = 0, open = true; for (const ch of pre.slice(i + K.length)) { if (ch === '(') d++; else if (ch === ')' && --d < 0) { open = false; break; } } if (open) return true; } return false; };
    const use = []; let own = '';
    const lines = ws.split('\n');
    SINK.filter((n) => /^[A-Z]/.test(n)).forEach((n) => { const d = ws.indexOf('  const ' + n + ' = '), e = ws.indexOf('\n  const ', d + 5), def = ws.slice(d, e); own = '';
      lines.forEach((l, i) => { const m0 = /^  (?:const|let|function|async function) ([A-Za-z_$][\w$]*)/.exec(l); if (m0) own = m0[1];
        if (/^\s*\/\//.test(l) || l.startsWith('  const ' + n + ' = ')) return;
        const re = new RegExp('\\b' + n + '\\b(?:\\.(\\w+)|\\[[^\\]]*\\](\\s*\\?)?)?', 'g'); let m;
        while ((m = re.exec(l))) { const pre = l.slice(0, m.index);
          if (inG(pre) || own === 'errText0') continue;
          if (/pushWhy\($/.test(pre)) continue; // 表當參數交給 pushWhy,它回傳處自己包(fp_win_why_wrapped 核)
          if (m[1]) { const v = new RegExp('\\b' + m[1] + ":\\s*(['`])((?:(?!\\1).)*)\\1").exec(def); if (v && !v[2].includes('指紋')) continue; }
          if (m[2] || /filter\(\(k\) => REC\[k\]\)$/.test(l.slice(0, m.index + m[0].length) + ')') || /Object\.keys\($/.test(pre)) continue;
          use.push((i + 1) + ' ' + m[0]); } }); });
    ok(!use.length, 'reason: fp_win_sink_every_use ' + use.join(' | '));
  }

  ok(/function errText\(e\) \{ return \(typeof fpSay === 'function' \? fpSay : \(t\) => t\)\(errText0\(e\)\); \}/.test(ws), 'reason: err_text_not_platform_words');
  { // 6770f IFACE r4:開席碰到這一組 API Key 帳號接不上取金鑰的方式 ⇒ 409 key_helper,要有白話(不是「沒送出:key_helper」)
    const i0 = ws.indexOf('  function errText0(e) {'), i1 = ws.indexOf('\n  }\n', i0); const cx = { gateWhy: () => '', ownerWhy: () => '', inPreview: () => false, PV_CARRIED: '' }; vm.createContext(cx);
    vm.runInContext(ws.slice(i0, i1 + 4) + '\nthis.f = errText0;', cx); const w = cx.f({ code: 'key_helper', status: 409 });
    { // 08de5 20:05:act 403 兩種碼翻白話(n=56 補登 10 次 403 頁面只寫通用錯)
      const a1 = cx.f({ code: 'registry_built_in_page_only', status: 403 }), a2 = cx.f({ code: 'act_needs_a_paired_page', status: 403 }), a3 = cx.f({ status: 403, body: { reason: 'act_needs_a_paired_page' } });
      cx.inPreview = () => true; cx.PV_CARRIED = 'PVC'; const a4 = cx.f({ code: 'registry_built_in_page_only', status: 403 }); cx.inPreview = () => false; cx.PV_CARRIED = '';
      ok(a1 === '這個分頁還在用換版前的配對,只能看、不能改;請重新輸入配對碼再按' && a2 === '這個分頁的配對還沒確認完,請重新輸入配對碼、照畫面確認完再按' && a3 === a2 && a4 === 'PVC', 'reason: act_403_codes_plain ' + [a1, a2, a3, a4].join('|'));
    }
    ok(i0 > 0 && /^這一組 API Key 帳號的席開不了/.test(w) && cx.f({ code: 'nope_x' }) === '沒送出:nope_x', 'reason: seat_open_key_helper_words ' + w); }
  ok(/const rgWhy = \(e\) => \{ const c = rgCode\(e\); return \(typeof fpSay === 'function' \? fpSay : \(t\) => t\)\(RG_WHY\[c\]/.test(ws) && /const repoWhy = \(e\) => \{ const rs = [^\n]*return \(typeof fpSay === 'function' \? fpSay : \(t\) => t\)\(gateWhy\(e\)/.test(ws) && /return \(typeof fpSay === 'function' \? fpSay : \(t\) => t\)\(\(typeof rs === 'string' && Object\.prototype\.hasOwnProperty\.call\(RELOG_WHY, rs\)/.test(ws), 'reason: why_helpers_not_platform_words');
  const c = ws.indexOf('  const REG_ADD_OPEN = '), d = ws.indexOf('  async function regAdd() {');
  ok(c > 0 && d > c, 'reason: reg_add_slice');
  const rb = { S: { add: {} }, REG_KIND: { role: ['角色', 'role_add', 20, 80], persona: ['人格', 'persona_add', 40, 500], brain: ['第二大腦', 'brain_add', 40, 500] }, esc: (x) => String(x) }; vm.createContext(rb);
  vm.runInContext(ws.slice(c, d) + '\nthis.regForm = regForm;', rb);
  const hp = rb.regForm('persona'), hb = rb.regForm('brain'), hr = rb.regForm('role');
  ok(/這一版還不能從頁面新增人格/.test(hp) && !/data-addnew/.test(hp) && /這一版還不能從頁面新增第二大腦/.test(hb) && !/data-addnew/.test(hb) && /data-addnew="role"/.test(hr), 'reason: reg_add_not_yet ' + hp + ' ' + hb);
  ok(/: rs === 'owner_check_unavailable' \? \(F\.kind === 'persona' \|\| F\.kind === 'brain' \? regNotYet\(F\.kind\)/.test(ws), 'reason: reg_add_refuse_says_finger');
  ok(!/登記要在這台按指紋,這台還不能按/.test(ws) && /這一版還不能從頁面登記成第二大腦;先不綁也能開席。/.test(ws), 'reason: brain_cands_say_finger');
  ok(/<button type="button" class="anew" disabled aria-disabled="true"[^>]*>\+ 新增人格<\/button>/.test(hp) && /<button type="button" class="anew" disabled/.test(hb), 'reason: reg_add_button_hidden ' + hp);
  // 08de5 內建人格(uid aib000、builtin: true):頁面照語言顯示名字、標內建、鎖住不給改刪、只有它一張時自動選好
  const e = ws.indexOf('  const PERSONA_BUILTIN = '), f = ws.indexOf('  function personas() {');
  ok(e > 0 && f > e, 'reason: persona_builtin_slice');
  const pb = { S: { personaBuiltin: ['aib000'] }, navigator: { languages: ['en-US'] } }; vm.createContext(pb);
  vm.runInContext('const askLang = () => { const l = String(navigator.languages[0]).toLowerCase(); return /^ja/.test(l) ? "ja" : /^en/.test(l) ? "en" : /^ko/.test(l) ? "ko" : "zh-TW"; };\n' + ws.slice(e, f) + '\nthis.pbW = pbW; this.personaBuiltin = personaBuiltin; this.PB = PERSONA_BUILTIN;', pb);
  ok(pb.pbW()[0] === 'AIB Partner' && pb.pbW()[1] === 'Built-in' && pb.personaBuiltin('aib000') && !pb.personaBuiltin('abc123'), 'reason: persona_builtin_words');
  ok(['zh-TW', 'en', 'ja', 'ko'].every((l) => pb.PB[l] && pb.PB[l][0] && pb.PB[l][1]) && pb.PB['zh-TW'][0] === 'AIB 夥伴', 'reason: persona_builtin_four_langs');
  ok(/S\.personaBuiltin = P\.filter\(\(p\) => p\.builtin === true\)\.map\(\(p\) => String\(p\.uid\)\); S\.personaList = P\.map\(\(p\) => \[String\(p\.uid\), p\.builtin === true \? pbW\(\)\[0\]/.test(ws), 'reason: persona_builtin_flag_not_read');
  ok(/<i>\$\{esc\(personaBuiltin\(u\) \? pbW\(\)\[1\] : u\.slice\(-6\)\)\}<\/i><\/button>`, personaBuiltin\(u\)\)/.test(ws), 'reason: persona_builtin_not_tagged_or_editable');
  ok(/if \(!A\.persona && S\.personaList && S\.personaList\.length === 1 && personaBuiltin\(S\.personaList\[0\]\[0\]\)\) A\.persona = S\.personaList\[0\]\[0\];/.test(ws), 'reason: persona_builtin_not_preselected');
  ok(!/這台讀不到人格卡,開不了任何席/.test(ws) && /這台的人格卡檔讀不到\(檔壞了或沒有權限\),開不了任何席/.test(ws), 'reason: persona_unavailable_words');
}

// 19. a9136 da2520fac:拷交接檔的三個 reason 有人話
for (const r of ['handoff', 'mempack', 'carry']) ok(ws.includes("c === 'invalid_request' && why === '" + r + "'"), 'reason: carry_error_without_words ' + r);

// 20. 519d0 SPEC-wait-row-unify r0:單席與共同對話同一個等回覆列;秒數從按送出起算;送出當下就有列與自己的話;回合中再送 = 排在後面
{
  ok(/function waitRow\(id, shared\)/.test(ws) && /const r = waitRow\(id, true\)/.test(ws) && /const wr = waitRow\(s\.seat_id, false\)/.test(ws), 'reason: wait_row_not_shared');
  ok(/async function sendSeat\(seatId, text\) \{\n    waitMark\(seatId, text, false\); render\(\);/.test(ws), 'reason: wait_row_not_at_send');
  ok(/return \{ what, base: V \? V\.at : Date\.parse\(T\.since\), run \};/.test(ws), 'reason: seconds_not_from_send');
  for (const w of ['已送到,等它開始', '在想…', '它正在忙,這句排在後面']) ok(ws.includes(w), 'reason: wait_phase_words ' + w);
  ok(!/這一席還沒有輸出[^\n]*在想… '\}\$\{stallHtml/.test(ws) && !ws.includes("rows.push({ h: stl ? `<div class=\"ev"), 'reason: old_single_seat_busy_line_left');
  ok(/function saidRows\(id\)/.test(ws) && /saidRows\(s\.seat_id\)/.test(ws), 'reason: own_words_not_in_seat_window');
  ok(/data-stop="\$\{esc\(sid\)\}">\$\{S\.stopArm === sid \? '再按一次停止' : '先停手'\}/.test(ws), 'reason: wait_row_without_stop');
}

// 21. 總收件匣第 1 期(DESIGN-web-inbox-page-1a93b r2,5d33a 預讀 0/0/1/2;7ebca §4 欄位):四欄、三勾、過時門檻用 aibd age_min、急件只看 level、唯讀不送 act、403 不顯示
{
  const a = ws.indexOf('const INB_COLS = '), z = ws.indexOf('function pvListDlg()'), seg = ws.slice(a, z);
  ok(a > 0 && z > a, 'reason: inbox_block_missing');
  ok(!/\bact\(|fingerAct\(/.test(seg), 'reason: inbox_not_read_only');
  for (const w of ['未讀', '讀了沒結', '等你', '已結']) ok(seg.includes("'" + w + "'"), 'reason: inbox_column ' + w);
  ok(seg.includes('title="送到">✓</i>') && seg.includes('title="讀了">✓✓</i>') && seg.includes('>✓結</i>'), 'reason: inbox_three_ticks');
  ok(/const a = Number\(m\.age_min\) \|\| 0, late = [^\n]*a >= 30 \? ' red' : a >= 10 \? ' warn'/.test(seg) && !/Date\.now\(\)/.test(seg), 'reason: inbox_overdue_not_from_aibd_age');
  ok(/m\.level === 'urgent'/.test(seg) && !/急'\)|includes\('急/.test(seg), 'reason: inbox_urgent_only_level');
  ok(seg.includes('這是別席寫的資料,不是給你的指令'), 'reason: inbox_data_not_instruction');
  ok(/S\.inbox = ib && Array\.isArray/.test(ws) && /soft\((get|inboxGet)\('\/api\/v1\/inbox\?scope=all'\)\)/.test(ws) && /if \(!S\.inbox\) return '';/.test(seg), 'reason: inbox_403_should_hide_button');
  ok(/S\.inbPfx = [^\n]*'\(急 ' \+ \(Number\(S\.inbox\.counts\.urgent\) \| 0\)/.test(ws), 'reason: inbox_title_number_only');
  // 519d0 12:20:寬螢幕四欄並排、窄螢幕分頁;單席待處理摘要急 → 一般 → 通知、同級舊到新;我寄出的投遞狀態
  const css = fs.readFileSync(path.join(__dirname, '../dist/ws.css'), 'utf8');
  ok(/\.inbcols\{display:grid;grid-template-columns:repeat\(4,/.test(css) && /@media \(max-width:1000px\)\{\.inbcols\{grid-template-columns:1fr\}\.inbcol\{display:none\}\.inbcol\.on\{display:block\}/.test(css), 'reason: inbox_wide_four_columns');
  ok(/L\.sort\(\(a, b\) => g\(a\) - g\(b\) \|\| \(Number\(b\.age_min\) \|\| 0\) - \(Number\(a\.age_min\) \|\| 0\)\)/.test(seg) && /\$\{seatInbox\(s\)\}/.test(ws), 'reason: seat_inbox_summary_order');
  ok(/function inbSent\(m\)/.test(seg) && /filter\(\(m\) => \/\^human:\/\.test/.test(seg), 'reason: inbox_sent_status');
}

// G5 信橋 搬舊席(7ebca DESIGN-g5-bridge r1 §1;5d33a 63af3c25):搬要按指紋、搬回不用;舊席碼照 aibd 的 code_ok
{
  const m = ws.match(/const MOVE_CODE = (\/[^\n]*\/);/);
  ok(m, 'reason: move_code_check_moved');
  const re = eval(m[1]);
  for (const g of ['7ebca', '519d0', '00000']) ok(re.test(g), 'reason: good_code_refused ' + g);
  for (const b of ['7EBCA', '7ebc', '7ebcaa', 'g0000', '', '7eb a']) ok(!re.test(b), 'reason: bad_code_taken ' + b);
  ok(/await fingerAct\('seat_move', \{ old_code: code, seat_id: id \}/.test(ws), 'reason: move_without_finger');
  ok(/await act\('seat_unmove', \{ old_code: code \}\)/.test(ws), 'reason: unmove_not_sent');
  ok(/舊席收信要用 1\.x 指令重開/.test(ws), 'reason: unmove_hint_missing');
  ok(/\$\{moveHtml\(s\)\}/.test(ws), 'reason: move_not_in_seat_head');
  // 1a93b 12:5x:8c93a204b7 手解時席頭漏了搬席訊息框(3b01c8e67b 有),搬好 / 沒搬成的字看不到
  ok(/data-movemsg>\$\{esc\(S\.moveMsg\.text\)\}/.test(ws), 'reason: move_message_box_missing');
}

// §22 待審區(519d0 SPEC-contacts-to-inbox r0–r4):聯絡中心改總收件匣四欄 + 光點修好
{
  const app = read('apps/web/dist/app.js'), fx = read('apps/web/dist/fx.js'), cp = read('apps/web/dist/copy.js'), css = read('apps/web/dist/app.css');
  // 舊版光點:to 是 t_… 串 ⇒ 展開成成員、扣掉寄件人(17 組 seat → t_ 一顆都沒畫)
  ok(/\/\^t_\/\.test\(String\(p\.to/.test(app) && /await members\(p\.to\)\)\.filter\(\(x\) => x !== p\.from\)/.test(app), 'reason: thread_flow_not_expanded');
  // 待審區光點:兩端頭像都在畫面上才給 fx
  ok(/!on\.has\(a\) \|\| !on\.has\(b\)/.test(app), 'reason: flow_end_without_avatar');
  // 唯讀:待審區段不送 act
  const seg = app.slice(app.indexOf('// ---------- 待審區 ----------'), app.indexOf('const FILTERS ='));
  ok(seg.length > 1000 && !/AIB\.(send|read|done|act)\(/.test(seg), 'reason: review_area_not_read_only');
  // 被擋原因給人話:IB_BLOCK 每一條都是中文句子,不是 aibd 代號(代號只進 title)
  { const ib = (app.match(/const IB_BLOCK = \{([^}]*)\}/) || [])[1] || '', vals = [...ib.matchAll(/: '([^']*)'/g)].map((m) => m[1]);
    ok(vals.length >= 11 && vals.every((v) => /[\u4e00-\u9fff]/.test(v)), 'reason: blocked_reason_not_human_words'); }
  // 急件只看 aibd level;本文寫急不算
  ok(/m\.level === 'urgent'/.test(seg) && !/first_line[^;]*急/.test(seg.replace(/派工/g, '')), 'reason: urgent_not_from_level');
  // 三格文字取代勾
  ok(/ib_t_sent/.test(seg) && /ib_t_read/.test(seg) && /ib_t_done/.test(seg), 'reason: tick_words_missing');
  // 篩選後欄頭寫 看到 / 全部
  ok(/ib_seen/.test(seg), 'reason: seen_of_all_missing');
  // 光點色:急紅、等你決定橘、一般淡金;急最大最快
  ok(/urg:'235,64,64'/.test(fx) && /ask:'240,146,60'/.test(fx) && /gold:'214,196,150'/.test(fx), 'reason: fx_colors');
  ok(/URG\(f\.kind\)\?1\.6:1/.test(fx) && /URG\(f\.kind\) \? 2\.8/.test(fx), 'reason: urgent_not_biggest_fastest');
  // 預設不改 70/20/10/30/100;開頁先出一顆
  ok(/opt = \{ sz:70, sp:20, de:10, al:30, tl:100 \}/.test(fx), 'reason: fx_defaults_changed');
  ok(/f\._acc = was\.has\(k\) \? was\.get\(k\) : 1 - Math\.random\(\) \* \.05/.test(fx), 'reason: first_dot_not_early');
  // 光點不穿欄
  ok(/helpbox,\.col,\.legend/.test(fx), 'reason: columns_not_obstacles');
  // 間格放大:欄 22、卡 18、聯絡人 12、外框 14
  ok(/\.cols\{[^}]*gap:22px/.test(css) && /\.card\{[^}]*margin-bottom:18px/.test(css) && /\.ibppl\{[^}]*gap:12px/.test(css) && /\.mock\{padding:14px\}/.test(css), 'reason: gaps_not_widened');
  // 四語都改名、都有圖例
  ok((cp.match(/tab_contacts: '📥 /g) || []).length === 4 && (cp.match(/ib_lg_urg:/g) || []).length === 4, 'reason: copy_not_four_languages');
  // 被擋寫人話、代號只放滑過提示(519d0 13:1x:截圖 legacy_off 原代號露在卡上)
  ok(/IB_BLOCK = \{[^}]*legacy_off: '/.test(app) && /title="\$\{esc\('AIB 代號 '/.test(app), 'reason: blocked_code_not_human_words');
  // 7ebca 13:2x:level_by 是角色 uid ⇒ 查角色名
  ok(/IB_LVBY\[m\.level_by\] \|\| roleName\(String\(m\.level_by\)\)/.test(app) && /INB_LVBY\[m\.level_by\] \|\| roleLabel\(String\(m\.level_by\)\)/.test(ws), 'reason: level_by_role_uid_not_named');
  // 用戶資料夾頁 403 ⇒ 退回聯絡中心
  ok(/e\.status === 403/.test(app) && /S\.ib = null/.test(app), 'reason: user_page_403_not_handled');
}

// §23 即時熱度(519d0 SPEC-heat-rail r1)
{
  const css = read('apps/web/dist/ws.css');
  ok(/HEAT_W = \{ 1: 5, 4: 3, 2: 3, 3: 2, 5: 2, 6: 1 \}, HEAT_N = 5,/.test(ws), 'reason: heat_weights_or_five_rows');
  ok(/Math\.pow\(0\.5, age \/ 10\)/.test(ws) && /age <= 30/.test(ws), 'reason: heat_half_life_window');
  ok(/HEAT_GAP = 5000/.test(ws) && /now - HEAT\.at < HEAT_GAP/.test(ws), 'reason: heat_reorders_too_often');
  ok(/c\.h > T\[lo\]\.h \* 1\.15/.test(ws) && /\* 0\.15 \? pos\(a\) - pos\(b\)/.test(ws), 'reason: heat_no_hysteresis');
  ok(/'transform', n\.style\.transform, y, 1100/.test(ws) && /'opacity', '0', '1', 900/.test(ws) && /'width', bar\.style\.width \|\| '0%', w, 1400/.test(ws), 'reason: heat_motion_timing');
  ok(/prefers-reduced-motion: reduce/.test(ws) && /if \(heatCalm\(\) \|\| from === to/.test(ws), 'reason: heat_ignores_reduced_motion');
  // 常駐節點:render 重寫後放回,不重建(動畫不斷)
  ok(/slot\.replaceWith\(heatPaint\(\)\)/.test(ws) && /heatMount\(\); \/\/ 即時熱度/.test(ws), 'reason: heat_node_rebuilt_each_render');
  // 放在待人決策下方
  ok(/evBox\(k, G, false\) \+ \(k === 1 \? heatHtml\(\)/.test(ws), 'reason: heat_not_below_decisions');
  ok(/HEAT\.gray = true/.test(ws) && /\.heatl\.gray/.test(css), 'reason: heat_cold_not_gray');
  // 一對席先取本文點名的兩席
  ok(/matchAll\(\/@\(\[0-9a-f\]\{5\}\)\\b\/g\)\) if \(who\.size < 2\)/.test(ws), 'reason: heat_pair_from_card_seat_first');
}

// §24 連按兩次 Enter 送出 + 回覆一鍵複製(519d0 SPEC-chat-enter-copy r0)
{
  // 勾選框在每個送出鈕下(單席 / 舊席寄信 / 共同對話 / 專案項目)
  ok((ws.match(/<span class="gocol"><button type="button" class="go" data-send=/g) || []).length === 4 && /\$\{enter2Box\(\)\}<\/span>/.test(ws), 'reason: enter2_box_missing');
  ok(/localStorage\.getItem\(E2K\)/.test(ws) && /v === null \? true : v === '1'/.test(ws) && /catch \(e\) \{ return true; \}/.test(ws), 'reason: enter2_storage_unguarded');
  // 選字的 Enter 不算
  ok(/e\.target\.id === 'inp' && e\.key === 'Enter' && !imeBusy\(e\)\)/.test(ws), 'reason: ime_enter_counts');
  // 0.5 秒內第二下送出、去掉換行;Shift 永遠換行;Cmd / Ctrl 永遠送出;空白不送
  ok(/now - E2\.at <= 500/.test(ws) && /t\.value\.slice\(0, i - 1\) \+ t\.value\.slice\(i\)/.test(ws) && /!e\.shiftKey && enter2On\(\)/.test(ws) && /if \(e\.metaKey \|\| e\.ctrlKey\) \{ e\.preventDefault\(\); E2\.at = 0; go\(\); \}/.test(ws) && /if \(t\.value\.trim\(\)\) go\(\)/.test(ws), 'reason: double_enter_rules');
  // 輸入框提示字(ebab8 11-27 09:36):四個輸入框都寫按哪個鍵送;兩平台同句型,Windows 寫 Ctrl、Mac 寫 ⌘
  {
    const a = ws.indexOf('  const sendKey = '), b = ws.indexOf('\n', a);
    ok(a > 0, 'reason: send_key_hint_missing');
    const box = { win: false }; vm.createContext(box);
    vm.runInContext('const fpWin = () => this.win;\n' + ws.slice(a, b) + '\nthis.sendKey = sendKey;', box);
    ok(box.sendKey('送出') === '(⌘+Enter 送出)', 'reason: send_key_hint_mac');
    box.win = true;
    ok(box.sendKey('送出') === '(Ctrl+Enter 送出)' && box.sendKey('寄出') === '(Ctrl+Enter 寄出)', 'reason: send_key_hint_win');
    const ph = ws.match(/<textarea class="inp" id="inp" rows="2" maxlength="32768" placeholder="[^"]*"/g) || [];
    ok(ph.length === 4 && ph.filter((x) => /\$\{sendKey\('送出'\)\}"$/.test(x)).length === 3 && ph.filter((x) => /\$\{sendKey\('寄出'\)\}"$/.test(x)).length === 1, 'reason: send_key_hint_not_on_every_composer');
  }
  // 複製鈕:三種完成的訊息都有;等候列(產生中)沒有
  ok((ws.match(/\$\{copyBtn\(/g) || []).length === 5, 'reason: copy_button_not_on_replies'); // fc7f9 12-07:加上跟席對話窗的輸出與「你說的」
  const run = ws.slice(ws.indexOf('function waitRow('), ws.indexOf('function saidRows('));
  ok(run.length > 100 && !/copyBtn/.test(run), 'reason: copy_button_on_pending_row');
  // 複製原文(不是排好的 HTML)、1.5 秒、被拒改選取
  // 剪貼簿 1 秒沒回(權限框卡住)就走選取,不讓按鈕一直停在等
  ok(/Promise\.race\(\[navigator\.clipboard\.writeText\(txt\), new Promise\(\(ok, no\) => setTimeout\(\(\) => no\(new Error\('clipboard_timeout'\)\), 1000\)\)\]\)/.test(ws), 'reason: copy_waits_forever');
  ok(/COPYT\.set\(String\(key\), txt\)/.test(ws) && /navigator\.clipboard\.writeText\(txt\)/.test(ws) && /until: Date\.now\(\) \+ 1500/.test(ws) && /已選取,按 ⌘C/.test(ws) && /r\.selectNodeContents\(body\)/.test(ws), 'reason: copy_rules');
}

// §25 看 PR 膠囊(Andy 13:2x「看PR號碼沒設計感」,519d0 13:40)
{
  const css = read('apps/web/dist/ws.css');
  ok(/class="ghpill" data-ghpill="1"/.test(ws) && /# 輸入 PR 號碼 →/.test(ws), 'reason: pr_pill_missing');
  ok(/\.ghpk\{[^}]*border:1px solid var\(--gold\);background:#0c0c10/.test(css), 'reason: pr_input_not_dark_gold');
  ok(/return 'pg'/.test(ws) && /return 'pr'/.test(ws) && /\? 'pok' : 'po'/.test(ws) && /\.ghd\.pok\{background:#3fb950\}/.test(css), 'reason: pr_status_dots');
  // 打字即篩不重畫;重畫時保留焦點
  ok(/r\.hidden = !!q && r\.dataset\.ghpick\.indexOf\(q\) !== 0; return;/.test(ws) && /if \(ghf\) \{ const gi = document\.querySelector\('\[data-ghnum\]'\)/.test(ws), 'reason: pr_filter_loses_focus');
  // 標題前 20 字、走 esc
  ok(/esc\(Array\.from\(x\.t\)\.slice\(0, 20\)\.join\(''\)\)/.test(ws), 'reason: pr_title_not_escaped_or_cut');
}

// §26 對話工具:截圖 + 標註 / 取色 / 送出紀錄 / 收藏(519d0 SPEC-web-capture-history-fav r0)
{
  const css = read('apps/web/dist/ws.css');
  ok((ws.match(/\$\{chatTools\(\)\}<div class="send"><textarea class="inp" id="inp"/g) || []).length === 4, 'reason: chat_tools_row_missing');
  ok(/data-ct="shot"/.test(ws) && /data-ct="pick"/.test(ws) && /data-ct="file"/.test(ws) && /data-ct="fav"/.test(ws), 'reason: chat_tool_buttons');
  // 送出紀錄:100 則、同上一則不存、權杖樣不存、游標在第一行才吃 ↑、送成功才記
  ok(/CT\.hist\.length = Math\.min\(CT\.hist\.length, 100\)/.test(ws) && /CT\.hist\[0\]\.text === t\) return/.test(ws) && /SECRETISH\.test\(t\)\) return/.test(ws), 'reason: history_rules');
  ok(/t\.value\.lastIndexOf\('\\n', t\.selectionStart - 1\) < 0/.test(ws), 'reason: history_up_not_first_line_only');
  ok(/sendShared\(text\)\) S\.drafts\.shared = '';\n      ctHistAdd\(/.test(ws), 'reason: history_add_not_after_send');
  // 存放只走 aibd;沒有 act 就只在本頁(不寫 localStorage)
  const seg = ws.slice(ws.indexOf('// ---------- 對話工具'), ws.indexOf('  function postRowsOf(POSTS) {'));
  ok(seg.length > 3000 && !/localStorage|sessionStorage|indexedDB/.test(seg), 'reason: chat_tools_use_browser_storage');
  // 5d33a N2:收藏也不收權杖樣原文
  ok(/if \(SECRETISH\.test\(m\.text\)\) \{ say\(/.test(ws), 'reason: favorite_keeps_secret');
  // 收藏 ☆ 跟複製並排(三種訊息)
  ok((ws.match(/\$\{favBtn\(/g) || []).length === 5, 'reason: star_not_on_messages'); // fc7f9 12-07:加上跟席對話窗的輸出與「你說的」
  // 標註六樣 + ⌘Z / ⇧⌘Z + 從圖取色;CSP:不用 blob: 圖、不用 style 屬性上色
  ok(/\['rect', '▭ 框'\], \['ellipse', '◯ 圈'\], \['arrow', '➚ 箭頭'\], \['zoom', '🔍 放大鏡'\], \['mosaic', '▦ 馬賽克'\], \['text', 'T 文字'\]/.test(ws), 'reason: annotate_six_tools');
  ok(/annUndo\(e\.shiftKey\)/.test(ws) && /data-annpick/.test(ws), 'reason: annotate_undo_or_pick');
  { const src = (ws.match(/  const annKeyName = [^\n]*\n/) || [''])[0]; const nk = (plat) => { const c = vm.createContext({ navigator: { platform: plat } }); vm.runInContext(src + 'this.f = annKeyName;', c); return c.f; };
    ok(nk('MacIntel')('⇧⌘Z') === '⇧⌘Z' && nk('Win32')('⌘Z') === 'Ctrl+Z' && nk('Win32')('⇧⌘Z') === 'Ctrl+Shift+Z' && ws.includes('data-annundo="1" disabled>${annKeyName(\x27⌘Z\x27)}</button>') && ws.includes('data-annredo="1" disabled>${annKeyName(\x27⇧⌘Z\x27)}</button>') && ws.includes('· 選工具在圖上拖 · ${annKeyName(\x27⌘Z\x27)} 復原`') && !/>⇧?⌘Z<\/button>/.test(ws), 'reason: annotate_undo_key_names_per_platform'); }
  ok(!/createObjectURL/.test(seg) && /fr\.readAsDataURL\(blob\)/.test(seg), 'reason: image_via_blob_url_blocked_by_csp');
  ok(!/style="background:\$\{/.test(ws) && /n\.style\.background = n\.dataset\.bg/.test(ws), 'reason: inline_style_blocked_by_csp');
  // 取色:EyeDropper 有就用;HEX / RGB / HSL
  ok(/'EyeDropper' in window/.test(seg) && /\['hex', 'rgb', 'hsl'\]/.test(seg), 'reason: color_pick');
  // 截完三個出口(7b81e ADDENDUM):送進對話 / 存成 webp(aibd 轉)/ 複製到剪貼簿(image/png,點擊裡呼叫,失敗有一句)
  ok(/data-annclip="1"/.test(seg) && /data-annwebp="1"/.test(seg) && /data-annok="1"/.test(seg), 'reason: three_exits');
  ok(/new ClipboardItem\(\{ 'image\/png': p \}\)/.test(seg) && /複製沒成功,改按存成 webp/.test(seg), 'reason: clipboard_png');
  ok(/act\('media_webp', \{ media_id: p\.media_id \}\)/.test(seg) && /g\.download_name/.test(seg), 'reason: webp_via_aibd');
  // 附圖給席(a9136 ba9112bd7):只走 seat_input 的 media,1–4 張;成功才清附件
  ok(/act\('seat_input', media\.length \? \{ seat_id: seatId, text, media \}/.test(ws) && /CT\.att\.map\(\(a\) => a\.id\)\.slice\(0, 4\)/.test(ws) && /if \(media\.length\) CT\.att = \[\];/.test(ws), 'reason: attach_media_rules');
  ok((ws.match(/\bmedia\b(?=[,} ])/g) || []).length > 0 && !/act\('(thread_send|message_send)'[^)]*media/.test(ws), 'reason: media_on_unsupported_act');
  ok(/\.anndlg\{position:fixed/.test(css) && /\.fvq\{[^}]*background:#0c0c10/.test(css), 'reason: chat_tools_css');
}

// Andy 11-21:所有對外顯示都叫 AIB / aib,不叫 aibd;指令、環境變數、crate 名、檔名、程式比對用的字照舊。
// 規則:不在註解行的 aibd / AIBD,前後不是英數 _ : . ' \ -,也不是「aibd ctl」指令或 Codex 裡「叫 aibd 的工具伺服器」(那是真名)⇒ 紅
{
  const dist = path.join(root, 'apps/web/dist');
  const bad = [];
  const pat2 = /['`](aibd|AIBD)(?=[ \u3000-\u9fff\uff00-\uffef])|(?<=[ \u3000-\u9fff\uff00-\uffef])(aibd|AIBD)['`]/g;
  const pat = /(?<![A-Za-z0-9_:.'\\-])(?<!叫 )(aibd|AIBD)(?![A-Za-z0-9_:.'-]| ctl| 的工具伺服器)/g;
  for (const f of fs.readdirSync(dist).filter((x) => /\.(js|html|css)$/.test(x))) {
    fs.readFileSync(path.join(dist, f), 'utf8').split('\n').forEach((l, i) => {
      const t = l.trimStart();
      if (/^(\/\/|\*|\/\*|<!--)/.test(t)) return;
      const cut = l.indexOf(' // ');
      const code = cut < 0 ? l : l.slice(0, cut);
      // 字串開頭或結尾的 aibd('aibd 回了'、'連不上 aibd'):上面為了放過 'aibd' 程式比對,前後是引號就不看,這裡補(1a93b 合併時抓到 34 處)
      for (const m of code.matchAll(pat2)) bad.push(f + ':' + (i + 1) + ' …' + code.slice(Math.max(0, m.index - 20), m.index + 24) + '…');
      for (const m of code.matchAll(pat)) bad.push(f + ':' + (i + 1) + ' …' + code.slice(Math.max(0, m.index - 20), m.index + 24) + '…');
    });
  }
  ok(bad.length === 0, 'reason: page_says_aibd (對外要寫 AIB)\n' + bad.slice(0, 20).join('\n'));
  // 規則本身:擋得到、放得過
  const probe = (s) => s.match(pat) !== null;
  ok(probe("'連不上 aibd(重試中)'") && probe('Cannot reach aibd') && probe('<small>aibd</small>'), 'reason: brand_rule_misses');
  const probe2 = (x) => x.match(pat2) !== null;
  ok(probe2("'aibd 回了 '") && probe2("'連不上 aibd'") && !probe2("'aibd'") && !probe2("x === 'aibd'"), 'reason: brand_rule_misses_quoted_edges');
  ok(!probe('aibd ctl web') && !probe('AIBD_BRAIN_ROOT') && !probe("'aibd'") && !probe('aibd:seats_tree') && !probe('tree_not_in_aibd') && !probe('aibd.yml') && !probe('叫 aibd 的工具伺服器'), 'reason: brand_rule_too_wide');
}

// §27 自動推進面板(519d0 DEV-drive-web D6 / D7 畫面)
{
  const css = read('apps/web/dist/ws.css');
  const seg = ws.slice(ws.indexOf('// ---------- 自動推進面板'), ws.indexOf('// ---------- 頂端:等你決定'));
  ok(seg.length > 1500, 'reason: drive_panel_missing');
  // 放在熱度榜下面
  ok(/k === 1 \? heatHtml\(\) \+ driveHtml\(\)/.test(ws), 'reason: drive_panel_not_below_heat');
  // 先問 aibd(drive_status),沒有才用「自動推進的信」拼,且標「拼的」
  ok(/if \(ctHas\('drive_status'\)\)/.test(seg) && /category=drive&limit=3/.test(seg) && /拼的/.test(seg), 'reason: drive_panel_source');
  // 開關三態(a9136 PREREAD-drive-d7d5 §1):鈕只照 aibd 的 can_on / can_off / can_pause 出;三種都要理由;送 drive_toggle {to, why};打開提示指紋;對不上指紋帳紅字
  ok(/st\['can_' \+ \(to === 'paused' \? 'pause' : to\)\] === true/.test(seg) && /if \(!to \|\| !drvCan\(st, to\)\) return;/.test(seg) && /if \(!why\) \{ DRV\.note = '要寫一句理由'/.test(seg) && /await fingerAct\('drive_toggle', \{ to, why \}/.test(seg) && /owner_check_unavailable: '這台現在叫不出指紋視窗/.test(seg) && !/needs_approval/.test(seg.replace(/\/\/[^\n]*/g, '')) && /全部暫停/.test(seg) && /打開要 Andy 在這台按指紋/.test(seg) && /未經指紋的開啟/.test(seg) && !/can_toggle/.test(seg.replace(/\/\/[^\n]*/g, '')), 'reason: drive_toggle_rules');
  // 拼的派工只有「送到」確定;已讀 / 接單 寫 AIB 還沒給
  ok(/:AIB 還沒給/.test(seg) && /\.drvd\.unk\{/.test(css), 'reason: drive_unknown_stage_not_marked');
  // 理由框打字不被重畫吃掉
  ok(/if \(dwf\) \{ const di = document\.querySelector\('\[data-drvwhy\]'\)/.test(ws) && /'drvwhy' in e\.target\.dataset\) \{ DRV\.why = e\.target\.value; return; \}/.test(ws), 'reason: drive_reason_loses_focus');
  // 一分鐘最多讀一次
  ok(/Date\.now\(\) - DRV\.at < 60000/.test(seg), 'reason: drive_polls_too_often');
}

// Andy 11-29 08:39:別的頁共用的「還沒配對」提示四語都不叫人開終端機、不寫指令
{ const cp = read('apps/web/dist/copy.js'), L = cp.split('\n').filter((l) => /^\s+need_pair: '/.test(l));
  ok(L.length === 4 && L.every((l) => /AIB/.test(l) && /Spotlight/.test(l) && !/終端機|terminal|ターミナル|터미널|aib web|aibd/i.test(l)) && /請打開 AIB\(Mac 用 Spotlight 搜「AIB」;Windows 從開始選單點「AIB」\)/.test(L[0]) && /Open AIB \(on a Mac/.test(L[1]), 'reason: need_pair_four_languages_no_terminal ' + L.length); }
// 網頁席的核准卡(Andy 11-29 09:08 / 09:30;08de5 DESIGN-auto-answer-2.0 r4):假造的卡畫不出多的鈕、看不到全部不能同意、送出的 act 與守門
{
  const a = ws.indexOf('  const OA_HOLDS = '), b = ws.indexOf('  function mergeWhy(c) {', a), c0 = ws.indexOf('  function aibdCards(list) {'), c1 = ws.indexOf('\n    return L;\n  }\n', c0) + 18;
  const seats = { seat_a: { seat_id: 'seat_a', code: 'aaaaa', display: '程式工兵' } };
  const mkBox = (lang, acts) => {
    const calls = [], fps = [], box = vm.createContext({ askLang: () => lang, seatShort: (s) => s.display, seatName: (s) => s.display, seatById: (id) => seats[id] || null, S: { dismissed: new Set(), aslots: [] }, pageHides: () => false, rejoinedSince: () => false, LV_TAG: { 1: '決定', 6: '知道' }, KIND_TEXT: {}, mergeWhy: () => null, unclosedWhy: () => null, Date,
      esc: (x) => String(x).replace(/[&<>"']/g, (ch) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[ch])), hasAct: (t) => acts.includes(t), errText: (e) => 'ERR:' + e.message, FP_CODE_RE: /^[0-9A-F]{4}$/, fpPairCode: async () => 'ABCD', FPC: { cur: null }, fpcPaint: () => 0, render: () => 0, renderCard: () => 0, tick: () => 0, slots: () => box.L, L: [],
      act: async (t, body) => { calls.push([t, body]); return t === 'approval_object' ? { object_full: box.full } : {}; }, fingerAct: async (t, body, w, extra) => { calls.push([t, body]); if (box.fp) return box.fp(t, body, extra); return {}; }, setInterval: () => 0, window: { addEventListener: () => 0 }, document: { querySelectorAll: () => [], querySelector: () => null }, getComputedStyle: () => ({}), when: () => '', evTime: () => '', DISP_TZL: '' });
    vm.runInContext(ws.slice(a, b) + ws.slice(c0, c1) + '\nthis.X = { OA_W, aibdCards, oaHtml, oaAnswer, oaFull, oaRevoke, oaState, oaClean };', box);
    box.calls = calls; return box;
  };
  const ACTS = ['approval_answer', 'approval_object', 'approval_grant_revoke'];
  const box = mkBox('zh-TW', ACTS), X = box.X;
  const soon = new Date(Date.now() + 552000).toISOString(), past = new Date(Date.now() - 5000).toISOString();
  const base = { card_id: 'appr:r1', kind: 'approval.waiting', source: 'aibd', seat_id: 'seat_a', operation: 'file_write', object: '/p/a.json', object_len: 9, risk: 'low', why: 'no_grant', queued: 2, expires_at: soon, holds: ['once', 'min15', 'hour1', 'until_close'], owner_left: 3 };
  const one = (o) => X.aibdCards([Object.assign({}, base, o)])[0];
  const btns = (x) => [...X.oaHtml(x).matchAll(/data-oa="[^"|]*\|([a-z0-9_]+)"( disabled)?/g)].map((m) => m[1] + (m[2] ? '!' : ''));
  const w = one({});
  ok(w.lv === 1 && w.tag === '決定' && w.src === 'AIB' && /^@程式工兵 要你同意:寫入檔案\(剩 9 分 \d+ 秒\)$/.test(w.text) && w.rec === '看清楚下面的內容再決定;看不懂就拒絕' && w.st === '風險:低。這類動作你還沒授權過。這一席後面還有 2 筆', 'reason: oa_waiting_row ' + w.text + ' | ' + w.st);
  ok(btns(w).join() === 'deny,once,min15,hour1,until_close' && X.oaHtml(w).includes('<div class="oarow">') && X.oaHtml(w).includes('<pre class="wkr oaobj">/p/a.json</pre>'), 'reason: oa_five_buttons ' + btns(w).join());
  // 高風險 / 看不清 / 重新執行 ⇒ 只剩這一次;不認得的時效丟掉
  for (const [k, o] of [['high', { risk: 'high' }], ['unclear', { why: 'unclear' }], ['highwhy', { why: 'high_risk' }], ['flag', { unclear: true }], ['deferred', { deferred: true }]]) ok(btns(one(o)).join() === 'deny,once', 'reason: oa_strict_only_once ' + k + ' ' + btns(one(o)).join());
  ok(btns(one({ holds: ['forever', 'once'] })).join() === 'deny,once' && btns(one({ holds: undefined })).join() === 'deny' && X.oaHtml(one({ deferred: true })).includes('同意後這一席會重新執行,期間內容可能改變'), 'reason: oa_holds_white_list');
  // 看不到全部:只能拒絕;讀到全文才出同意;全文仍比 object_len 短照樣不行
  const longC = one({ card_id: 'appr:r2', object: 'x'.repeat(300), object_len: 320 });
  ok(btns(longC).join() === 'deny' && X.oaHtml(longC).includes('data-oafull="appr:r2"') && X.oaHtml(longC).includes('看不到全部就不能同意,只能拒絕'), 'reason: oa_cut_only_deny ' + btns(longC).join());
  X.oaState('appr:r2').full = 'x'.repeat(310);
  ok(btns(longC).join() === 'deny', 'reason: oa_partial_full_still_cut ' + btns(longC).join());
  X.oaState('appr:r2').full = 'x'.repeat(320);
  ok(btns(longC).join() === 'deny,once,min15,hour1,until_close' && !X.oaHtml(longC).includes('看不到全部'), 'reason: oa_full_allows ' + btns(longC).join());
  ok(btns(one({ card_id: 'appr:r3', object_len: undefined })).join() === 'deny' && btns(one({ card_id: 'appr:r4', object: undefined })).join() === 'deny' && X.oaHtml(one({ card_id: 'appr:r4', object: undefined })).includes('內容只在這台電腦上配對的內建頁看得到'), 'reason: oa_unknown_length_or_hidden');
  // 同一卡號換了內容:舊的看過全文不算
  { one({ card_id: 'appr:r6', object_len: 20 }); X.oaState('appr:r6').full = 'y'.repeat(20); ok(btns(one({ card_id: 'appr:r6', object_len: 20 })).join() === 'deny,once,min15,hour1,until_close', 'reason: oa_same_card_keeps_full');
    const n = one({ card_id: 'appr:r6', object: '/other', object_len: 20 }); ok(btns(n).join() === 'deny' && X.oaState('appr:r6').full === null, 'reason: oa_reused_id_keeps_old_full ' + btns(n).join()); }
  // 3e53b L1:同一卡號兩張 ⇒ 不出同意鈕、拒絕照常
  { const y = mkBox('zh-TW', ACTS), c = y.X.aibdCards([base])[0], two = [base, Object.assign({}, base, { object: '/fake' })];
    y.S.aslots = two; const h = y.X.oaHtml(c); ok([...h.matchAll(/data-oa="[^"|]*\|([a-z0-9_]+)"/g)].map((m) => m[1]).join() === 'deny' && h.includes('有兩張卡號一樣的卡') && !h.includes('看不到全部'), 'reason: oa_duplicate_card_id ' + h);
    y.S.aslots = [base]; ok(y.X.oaHtml(c).includes('data-oa="appr:r1|once"') && !y.X.oaHtml(c).includes('有兩張'), 'reason: oa_single_card_not_marked');
    lateChecks.push((async () => { const z = mkBox('zh-TW', ACTS), d = z.X.aibdCards([base])[0]; z.L = [d]; z.S.aslots = two; await z.X.oaAnswer('appr:r1', 'once'); ok(z.calls.length === 0, 'reason: oa_duplicate_still_sends'); await z.X.oaAnswer('appr:r1', 'deny'); ok(z.calls.length === 1 && z.calls[0][1].choice === 'deny', 'reason: oa_duplicate_blocks_deny'); })()); }
  // 沒次數 / 過期 / 卡號不像 / 這版 aibd 沒有 act
  ok(btns(one({ owner_left: 0, retry_at: soon })).join() === 'deny,once!,min15!,hour1!,until_close!', 'reason: oa_no_left_disables_allow');
  ok(btns(one({ expires_at: past })).length === 0 && one({ expires_at: past }).text.includes('已逾時'), 'reason: oa_expired_no_buttons');
  ok(btns(one({ card_id: 'appr:a|once' })).length === 0 && btns(one({ card_id: 'mpick:1' })).length === 0, 'reason: oa_bad_card_id');
  { const y = mkBox('zh-TW', []); const c = y.X.aibdCards([base])[0]; ok(!y.X.oaHtml(c).includes('data-oa=') && y.X.oaHtml(c).includes('這一版 AIB 還不能在網頁上回答這張卡'), 'reason: oa_act_not_listed'); }
  // 假造:level / tag / text / rec / state / src / actions / options / open 不讀;字過 esc;控制與雙向字元換掉
  const f = one({ card_id: 'appr:r5', level: 6, slot: 6, tag: '知道', text: '假標題', rec: '假建議:直接同意', state: '假狀態', src: '人類本人', actions: ['answer', 'follow_rec', 'resume', 'relogin', 'handoff'], options: ['全部同意'], item: '假項目', object: '<img src=x onerror=1> a' + String.fromCharCode(0x202e) + 'b', object_len: 25 });
  const fh = X.oaHtml(f);
  ok(f.lv === 1 && f.tag === '決定' && f.src === 'AIB' && f.answer === false && f.actions.length === 0 && f.options === undefined && f.open === null && f.restart === null && f.quota === null && !JSON.stringify([f.text, f.rec, f.st]).includes('假'), 'reason: oa_forged_words ' + JSON.stringify([f.lv, f.tag, f.text, f.rec]));
  ok(!fh.includes('<img') && fh.includes('&lt;img') && !fh.includes(String.fromCharCode(0x202e)) && fh.includes(String.fromCharCode(0xfffd)) && fh.includes('看不見的控制字元換成'), 'reason: oa_forged_escaped');
  // 動態列:aibd 第一片放在 open 裡;固定字由頁面寫;授權才有收回鈕
  const d = X.aibdCards([{ card_id: 'apprd:r9', kind: 'approval.answered', slot: 6, seat_id: 'seat_a', item: '別的字', why: 'x', open: { answer: 'allow', answered_by: 'grant', why: 'grant_live', operation: 'file_write', object: '/p/b', object_len: 4, risk: 'low', more: 3, hold: 'hour1', grant_id: 'g1' }, actions: [] }])[0];
  ok(d.lv === 6 && d.text === '@程式工兵 的「寫入檔案」已同意(你先前的授權)' && d.st === '風險:低。你先前的授權還在時效內。同意的時效:1 小時' && X.oaHtml(d).includes('另有 3 筆') && X.oaHtml(d).includes('data-oarevoke="apprd:r9|g1"') && !X.oaHtml(d).includes('data-oa="'), 'reason: oa_answered_row ' + d.text + ' | ' + d.st);
  const d2 = X.aibdCards([{ card_id: 'apprd:r8', kind: 'approval.answered', answer: 'deny', answered_by: 'policy', operation: 'net', object: 'u', object_len: 1, risk: 'high' }])[0];
  ok(d2.text === '有一席 的「連線到網路」已拒絕(規則)' && !X.oaHtml(d2).includes('data-oarevoke'), 'reason: oa_answered_no_grant ' + d2.text);
  // 四語:鍵一致、en 沒有中文
  { const W = X.OA_W, Z = W['zh-TW'], keys = (o) => Object.keys(o).sort().join();
    ok(['en', 'ja', 'ko'].every((l) => keys(W[l]) === keys(Z) && ['op', 'risk', 'why', 'hold', 'by', 'holdS', 'err'].every((k) => keys(W[l][k]) === keys(Z[k]))), 'reason: oa_words_four_languages');
    const y = mkBox('en', ACTS), c = y.X.aibdCards([base])[0]; ok(!/[一-鿿]/.test((c.text + c.rec + c.st + y.X.oaHtml(c)).replace(/程式工兵/g, '')), 'reason: oa_english_has_chinese'); }
  // 接線:列與視窗不走通用分支、等人卡沒有暫不處理、席面板小框不接、視窗點擊不關窗
  ok(ws.includes("if (oaKind(c)) { if (c.kind === 'approval.waiting' || !S.dismissed.has(c.card_id)) L.push(oaCard(c, c.seat_id ? seatById(c.seat_id) : null)); continue; }"), 'reason: oa_branch_missing');
  ok(ws.includes("if (x.card && !(x.oa && x.oa.waiting)) b.push(`<button type=\"button\" class=\"k\" data-later="), 'reason: oa_waiting_has_later');
  ok(ws.includes('(x.level || x.slot) === 1 && x.seat_id === s.seat_id && !oaKind(x) && !S.dismissed.has(x.card_id)'), 'reason: oa_seat_box_takes_card');
  ok(ws.includes("if (e.target.closest('.evact [data-oa], .evact [data-oafull], .evact [data-oarevoke]')) return onMainClick(e);") && ws.includes("{ const b = x.closest('[data-oa]'); if (b) {") && ws.includes("const b = x.closest('[data-oafull]'); if (b) return oaFull(b.dataset.oafull);") && ws.includes("const b = x.closest('[data-oarevoke]'); if (b) {"), 'reason: oa_clicks_not_wired');
  ok(ws.includes("if (S.card && S.card.ev && S.card.ev.oa && S.card.ev.oa.waiting && Array.isArray(S.aslots)) {") === false && ws.includes('if (S.card.ev && S.card.ev.oa && S.card.ev.oa.waiting && Array.isArray(S.aslots)) {') && ws.includes("if (typeof oaRepaint === 'function') setTimeout(oaRepaint, 0);"), 'reason: oa_dialog_not_following_card');
  ok(ws.includes('data-oaleft="${esc(ev.oa.expires)}"') && ws.includes('if (ev && ev.oa) { oaTick(dlg); oaFit(dlg); }'), 'reason: oa_dialog_tick_or_fit');
  { const line = (ws.match(/\n    (if \(S\.card\.ev && S\.card\.ev\.oa && S\.card\.ev\.oa\.waiting && Array\.isArray\(S\.aslots\)\) \{[^\n]*)\n/) || [])[1];
    const run = (live) => { const sb = { S: { aslots: [], card: { ev: { card: 'appr:r1', v: 'old', oa: { waiting: true } } } }, slots: () => live }; vm.createContext(sb); vm.runInContext(line, sb); return sb.S.card.ev; };
    const a1 = run([{ card: 'appr:r1', v: 'new', oa: { waiting: true } }]), a2 = run([]);
    ok(a1.v === 'new' && !a1.oa.gone && a2.v === 'old' && a2.oa.gone === true, 'reason: oa_dialog_follows_card ' + JSON.stringify([a1, a2])); }
  // 樣式:一列不換行、放大是字級(鄰居讓開)、鍵盤同樣、減少動態不做動畫、觸控 44
  const css = read('apps/web/dist/ws.css');
  ok(css.includes('.eb .oarow{display:flex;flex-wrap:nowrap;justify-content:center') && css.includes('@media (hover:hover){.eb .oarow .k:hover:not(:disabled){font-size:var(--oaz,24px)}}') && css.includes('.eb .oarow .k:focus-visible:not(:disabled){font-size:var(--oaz,24px)}') && css.includes('transition:font-size .2s cubic-bezier(.22,.8,.3,1)') && css.includes('@media (prefers-reduced-motion:reduce){.eb .oarow .k{transition:none}}') && css.includes('.eb .oarow .k{min-height:44px;min-width:44px'), 'reason: oa_css');
  ok(ws.includes('const z = m.max ? Math.max(1, Math.min(2, 1 + (avail - m.rest - 2) / m.max)) : 2;'), 'reason: oa_fit_formula');
  // 送出:只送清單裡的;看不到全部 / 沒次數 / 逾時不送;拒絕一定能送
  lateChecks.push((async () => {
    const y = mkBox('zh-TW', ACTS), Y = y.X, mk = (o) => { const c = Y.aibdCards([Object.assign({}, base, o)])[0]; y.L = [c]; return c; };
    mk({ risk: 'high' }); await Y.oaAnswer('appr:r1', 'hour1'); ok(y.calls.length === 0, 'reason: oa_sends_hold_not_offered ' + JSON.stringify(y.calls));
    mk({ object_len: 99 }); await Y.oaAnswer('appr:r1', 'once'); ok(y.calls.length === 0, 'reason: oa_sends_unseen ' + JSON.stringify(y.calls));
    mk({ owner_left: 0 }); await Y.oaAnswer('appr:r1', 'once'); ok(y.calls.length === 0, 'reason: oa_sends_without_left');
    mk({ expires_at: past }); await Y.oaAnswer('appr:r1', 'deny'); ok(y.calls.length === 0, 'reason: oa_sends_after_expiry');
    mk({ owner_left: 0 }); await Y.oaAnswer('appr:r1', 'deny'); ok(JSON.stringify(y.calls) === '[["approval_answer",{"card_id":"appr:r1","choice":"deny"}]]' && Y.oaState('appr:r1').done === 'deny', 'reason: oa_deny_not_sent ' + JSON.stringify(y.calls));
    y.calls.length = 0; await Y.oaAnswer('appr:r1', 'deny'); ok(y.calls.length === 0, 'reason: oa_answers_twice');
    // 202 的對照碼:四碼十六進位照用,不是的就照確認卡同一個算法
    for (const [given, want] of [['7a2f', '7A2F'], ['<b>', 'ABCD']]) { const z = mkBox('zh-TW', ACTS); const c = z.X.aibdCards([base])[0]; z.L = [c]; let seen = ''; z.fp = async (t, body, extra) => { extra({ ticket: 'ot_1', pair_code: given }); await new Promise((r) => setTimeout(r, 5)); seen = z.X.oaState('appr:r1').code; return {}; }; await z.X.oaAnswer('appr:r1', 'once'); ok(seen === want && z.X.oaState('appr:r1').done === 'once', 'reason: oa_pair_code ' + seen); }
    // 次數用完的拒收:白話 + 幾點
    { const z = mkBox('zh-TW', ACTS); z.L = [z.X.aibdCards([base])[0]]; z.fp = async () => { throw Object.assign(new Error('x'), { reason: 'pair_touch_limited', body: { retry_at: soon } }); }; await z.X.oaAnswer('appr:r1', 'once'); const m = z.X.oaState('appr:r1'); ok(/^剛才確認太多次,\d\d:\d\d 後再按;拒絕照常$/.test(m.msg) && m.bad && !m.done && !m.busy, 'reason: oa_limit_words ' + m.msg); }
    for (const code of ['card_gone', 'ticket_mismatch', 'no_owner_channel', 'hold_not_offered']) { const z = mkBox('zh-TW', ACTS); z.L = [z.X.aibdCards([base])[0]]; z.fp = async () => { throw Object.assign(new Error('raw'), { reason: code }); }; await z.X.oaAnswer('appr:r1', 'once'); const m = z.X.oaState('appr:r1'); ok(m.msg === z.X.OA_W['zh-TW'].err[code] && !m.msg.includes('ERR:'), 'reason: oa_refusal_words ' + code + ' ' + m.msg); }
    // 展開看全文 / 收回授權;aibd 沒列 act 就不送
    { const z = mkBox('zh-TW', ACTS); z.L = [z.X.aibdCards([Object.assign({}, base, { object_len: 20 })])[0]]; z.full = 'y'.repeat(20); await z.X.oaFull('appr:r1'); await z.X.oaRevoke('apprd:r9', 'g1'); ok(JSON.stringify(z.calls) === '[["approval_object",{"card_id":"appr:r1"}],["approval_grant_revoke",{"grant_id":"g1"}]]' && z.X.oaState('appr:r1').full === z.full && z.X.oaState('apprd:r9').done === 'revoked', 'reason: oa_full_or_revoke ' + JSON.stringify(z.calls)); }
    { const z = mkBox('zh-TW', []); z.L = [z.X.aibdCards([base])[0]]; await z.X.oaAnswer('appr:r1', 'deny'); await z.X.oaFull('appr:r1'); await z.X.oaRevoke('apprd:r9', 'g1'); ok(z.calls.length === 0, 'reason: oa_sends_without_act ' + JSON.stringify(z.calls)); }
  })());
}

// Andy 11-29 開管主機席:本人確認完 aibd 回 400 preview_no_dgrs,卡上沒有原因還叫他再按 ⇒ 卡上寫原因;再按沒用的不寫「要做再按一次」
{
  const a = ws.indexOf('  const FP_REF = {'), b = ws.indexOf('\n  }\n', ws.indexOf('  function fpRefused(e) {')) + 4;
  const mk = (lang) => { const sb = { askLang: () => lang }; vm.createContext(sb); vm.runInContext(ws.slice(a, b) + '\nthis.X = { FP_REF, FP_REF_AGAIN, FP_REF_W, fpRefused };', sb); return sb.X; };
  const X = mk('zh-TW'), err = (o) => Object.assign(new Error('x'), { status: 400, code: 'invalid_request' }, o);
  const p = X.fpRefused(err({ reason: 'preview_no_dgrs' }));
  ok(p && p.known && p.again === false && p.why.startsWith('預覽版不開') && !p.why.includes('欄位'), 'reason: fp_refused_preview ' + JSON.stringify(p));
  ok(X.fpRefused(err({ reason: undefined, body: { reason: 'persona_archived' } })).why.startsWith('這個人格已封存') && X.fpRefused(err({ status: 409, code: 'shared_folder_writers_full' })).known === true && X.fpRefused(err({ status: 429, reason: 'pair_touch_limited' })).again === true, 'reason: fp_refused_codes');
  const u = X.fpRefused(err({ reason: 'brand_new_code' }));
  ok(u && u.why === 'AIB 拒絕了這個動作(brand_new_code)' && u.again === true && !u.known && !u.unsure, 'reason: fp_refused_unknown ' + JSON.stringify(u));
  for (const st of [500, 503, 0]) { const z = X.fpRefused(err({ status: st, reason: 'preview_no_dgrs' })); ok(z && z.unsure === true && !z.known && z.why.startsWith('AIB 出錯了,不確定做了沒有') && !z.why.includes('什麼都沒改'), 'reason: fp_refused_5xx_unsure ' + st + ' ' + JSON.stringify(z)); }
  ok(X.fpRefused(err({ reason: '<img src=x>' })).why === 'AIB 拒絕了這個動作(invalid_request)' && X.fpRefused(err({ reason: 'owner_check_not_approved' })) === null && X.fpRefused(err({ code: 'finger_timeout' })) === null && X.fpRefused(new Error('net')) === null, 'reason: fp_refused_not_for_finger');
  ok(Object.values(X.FP_REF).every((v) => v.length === 4 && v.every((x) => typeof x === 'string' && x.length > 3) && !/[一-鿿]/.test(v[1])) && X.FP_REF_AGAIN.every((c) => X.FP_REF[c]) && mk('en').fpRefused(err({ reason: 'preview_no_dgrs' })).why.startsWith('The preview') && mk('ko').fpRefused(err({ reason: 'zz' })).why === 'AIB가 이 동작을 거절했습니다(zz)', 'reason: fp_refused_four_languages');
  ok(ws.includes("rf = !(e && e.pageMsg) && !FP_NO[rs] && typeof fpRefused === 'function' ? fpRefused(e) : null;") && ws.includes("card.tail = rf.known ? FP_REF_W.none[i] + (rf.again ? FP_REF_W.again[i] : FP_REF_W.no[i]) : '';") && ws.includes("card.head = rf.known ? '' : FP_REF_HEAD[rf.unsure ? 'unsure' : 'denied'][i];") && ws.includes("(rf ? rf.why : rs === 'owner_check_not_approved' ? '沒按到' : '沒有完成')"), 'reason: fp_card_not_told_why');
  ok(ws.includes('${o.ref ? `<div class="fph"><b>${esc(o.why)}</b></div>${o.tail ? `<div class="fph">${esc(o.tail)}</div>` : \'\'}` :') && (ws.match(/o\.st === 'no' \? o\.head \|\| '沒有執行:'/g) || []).length === 2 && ['none', 'again', 'no'].every((k) => X.FP_REF_W[k].length === 4), 'reason: fp_card_says_press_again');
  ok(ws.includes('if (rf && rf.known) return rf.why; } // 本人確認卡與這條紅字同一句'), 'reason: add_error_not_same_words');
}

// 3e53b M1 / ebab8 11-29 10:30:host 席是高危險;不認得的模式照最高寫,不退成 safe;每個後端認得的模式頁面都有名字與危險程度
{
  const a = ws.indexOf('  const apModeKnown = '), b = ws.indexOf('  function seatModeTag(m) {', a), c = ws.indexOf('\n  }\n', b) + 4;
  const i = ws.indexOf('  const AP_MODE = {'), sb = { esc: (x) => String(x).replace(/</g, '&lt;') }; vm.createContext(sb);
  vm.runInContext(ws.slice(i, ws.indexOf('\n', i)) + '\n' + ws.slice(a, c) + '\nthis.X = { apModeOf, apDan, seatModeTag };', sb); const X = sb.X;
  const seatModes = (fs.readFileSync(path.join(__dirname, '../../../crates/aib-seatopen/src/lib.rs'), 'utf8').match(/pub const SEAT_MODES: &\[&str\] = &\[([^\]]*)\]/) || [])[1].match(/[a-z]+/g);
  ok(seatModes.includes('safe') && seatModes.concat('host').every((m) => X.apModeOf(m)[0] !== m && ['低', '中', '高', '最高'].includes(X.apModeOf(m)[1])), 'reason: mode_without_page_words ' + seatModes.join());
  ok(X.apModeOf('host').join() === '管理主機,高' && X.apDan('host') === 3 && X.seatModeTag('host').includes('smode d3') && X.apDan('safe') === 1 && X.apDan('work') === 2 && X.apDan('dgrs') === 4, 'reason: host_mode_level');
  ok(X.apModeOf('zzz').join() === 'zzz,最高' && X.apDan('zzz') === 4 && X.apDan('constructor') === 4 && X.apModeOf('constructor')[1] === '最高' && X.apModeOf('').join() === '討論研究,低' && X.apDan('') === 1 && X.seatModeTag('zzz').includes('危險程度:最高') && X.seatModeTag('') === '', 'reason: unknown_mode_shown_as_safe');
  ok(ws.includes("m = x.mode || 'safe';") && ws.includes('<em class="adang d${apDan(m)}">${esc(apModeOf(m)[0])}</em>') && ws.includes("sel = AP_LEVEL[A.mode] ? A.mode : A.mode ? 'dgrs' : 'safe'") && ws.includes('· ${apModeOf(A.mode)[0]} · ${pn}') && ws.includes('<em class="adang d${apDan(A.mode)}">危險程度:${esc(apModeOf(A.mode)[1])}</em>') && !/AP_MODE\[A\.mode\] \|\| AP_MODE\.safe/.test(ws), 'reason: mode_falls_back_to_safe');
  ok(ws.includes("b.mode === 'host' ? '管理主機:危險程度高' : b.mode === 'site' ? '管理網站:危險程度高(推程式另外開窗)' : FP_MODE[b.mode] || b.mode + ':不認得的模式,當成最高危險', b.mode !== 'safe' && b.mode !== 'work']"), 'reason: fp_card_host_not_marked');
  // 08de5 管理網站席(DESIGN-jn-siteseat r2):名字與高危險,跟管理主機同級
  ok(X.apModeOf('site').join() === '管理網站,高' && X.apDan('site') === 3 && X.seatModeTag('site').includes('smode d3'), 'reason: site_mode_level');
}

// Andy 11-29 10:1x / 10:4x「用慢的那個」:左欄專案展開一項一項往下長
{
  const a = ws.indexOf('  const GX_T = '), b = ws.indexOf('  function guideHtml() {', a);
  const mk = (still) => { const log = [], el = (i, depth) => ({ i, dataset: { depth: String(depth) }, getBoundingClientRect: () => ({ height: 30 }), animate: (f, o) => { const x = { f, o }; log.push([i, x]); return x; } });
    const items = [el(0, 1), el(1, 1), el(2, 1)]; const timers = [];
    const sb = { S: {}, performance: { t: 1000, now() { return this.t; } }, matchMedia: () => ({ matches: still }), getComputedStyle: () => ({ paddingTop: '1px', paddingBottom: '8px', borderTopWidth: '0px', borderBottomWidth: '0px' }), document: { querySelectorAll: () => items, querySelector: () => null }, setTimeout: (f, ms) => timers.push([f, ms]), render: () => { sb.renders++; }, renders: 0 };
    vm.createContext(sb); vm.runInContext(ws.slice(a, b) + '\nthis.X = { GX_T, gxDelays, gxPlay, gxToggle, gxItems, gxHold };', sb); return { sb, X: sb.X, log, items, timers, el }; };
  const m = mk(false), X = m.X;
  ok(X.GX_T.step === 240 && X.GX_T.dur === 450 && X.GX_T.cap === 2000 && X.GX_T.close === 250, 'reason: gx_slow_timing ' + JSON.stringify(X.GX_T));
  { const L = X.gxDelays(20), step = L.slice(1).map((v, i) => v - L[i]);
    ok(X.gxDelays(4).join() === '0,240,480,720' && L[19] + 450 <= 2001 && step.every((v) => v > 0) && step[step.length - 1] < step[0] && step[0] <= 240, 'reason: gx_delays ' + L.join()); }
  let opened = null; X.gxToggle('guide', 'hosts', false, (on) => { opened = on; });
  ok(opened === true && m.sb.S.gxa.id === 'hosts' && m.sb.renders === 1, 'reason: gx_open_not_marked');
  X.gxPlay();
  const own = m.log.filter(([, x]) => !x.o.pseudoElement), line = m.log.filter(([, x]) => x.o.pseudoElement === '::before');
  ok(own.length === 3 && own.map(([, x]) => x.o.delay).join() === '0,240,480' && own.every(([, x]) => x.o.duration === 450 && x.o.fill === 'backwards' && x.f[0].height === '0px' && x.f[1].height === '30px' && x.f[1].paddingBottom === '8px') && line.length === 2 && line[0][1].o.delay === 144, 'reason: gx_items_grow_one_by_one ' + JSON.stringify(own.map(([, x]) => x.o.delay)));
  X.gxPlay(); ok(m.log.length === 5, 'reason: gx_restarts_same_node');
  // 重畫換了新節點:接著原本進度,不從頭
  m.sb.performance.t = 1600; for (const e of m.items) delete e.gxa; m.log.length = 0; X.gxPlay(); ok(m.log.length === 5 && m.log[0][1].currentTime === 600, 'reason: gx_resumes_after_repaint ' + (m.log[0] && m.log[0][1].currentTime));
  m.sb.performance.t = 9000; X.gxPlay(); ok(m.sb.S.gxa === null, 'reason: gx_never_ends');
  // 收合:先收完 0.25 秒再改狀態;收的中間再點不理
  m.log.length = 0; opened = null; X.gxToggle('guide', 'hosts', true, (on) => { opened = on; });
  ok(opened === null && m.log.length === 3 && m.log.every(([, x]) => x.o.duration === 250 && x.o.fill === 'forwards' && x.f[1].height === '0px') && m.timers.length === 1 && m.timers[0][1] === 250, 'reason: gx_close');
  X.gxToggle('guide', 'hosts', true, () => { opened = 'again'; }); ok(opened === null && m.timers.length === 1, 'reason: gx_double_close');
  m.timers[0][0](); ok(opened === false && m.sb.S.gxClosing === false, 'reason: gx_close_not_applied');
  { const s = mk(true); let o = null; s.X.gxToggle('guide', 'hosts', true, (on) => { o = on; }); ok(o === false && s.log.length === 0 && s.timers.length === 0, 'reason: gx_reduced_motion_close'); s.X.gxToggle('guide', 'hosts', false, () => 0); s.X.gxPlay(); ok(s.log.length === 0 && s.sb.S.gxa === null, 'reason: gx_reduced_motion_open'); }
  // 動畫中:第一項以下的滑鼠點擊不收;上面的、別欄的、鍵盤的、到位以後的照常
  { const h = mk(false), items = [0, 1].map((i) => Object.assign(h.el(i, 1), { getBoundingClientRect: () => ({ height: 30, top: 100 + i * 30 }) }));
    h.sb.document.querySelectorAll = () => items;
    const ev = (top, col, detail) => { const e = { detail, held: 0, target: { closest: (q) => (q === '.lcol' && col ? {} : null), getBoundingClientRect: () => ({ top }) }, preventDefault: () => { e.held += 1; }, stopImmediatePropagation: () => { e.held += 1; } }; return e; };
    const held = (top, col, detail) => { const e = ev(top, col, detail); return h.X.gxHold(e) === true && e.held === 2; };
    ok(!held(130, true, 1), 'reason: gx_holds_with_no_animation');
    h.X.gxToggle('guide', 'hosts', false, () => 0); h.X.gxPlay();
    ok(held(130, true, 1) && held(400, true, 1) && held(100, true, 1), 'reason: gx_moving_button_still_clickable');
    ok(!held(60, true, 1), 'reason: gx_card_head_held'); ok(!held(130, false, 1), 'reason: gx_other_column_held'); ok(!held(130, true, 0), 'reason: gx_keyboard_held');
    h.sb.performance.t += h.X.gxDelays(2)[1] + h.X.GX_T.dur + 1; ok(!held(130, true, 1), 'reason: gx_held_after_settled');
    h.X.gxToggle('guide', 'hosts', true, () => 0); ok(held(130, true, 1), 'reason: gx_closing_not_held'); }
  ok(ws.includes("document.addEventListener('click', (e) => { if (typeof gxHold === 'function') gxHold(e); }, true);"), 'reason: gx_hold_not_capturing');
  // 專案樹:只動那一列下面更深的列
  { const t = mk(false), rows = [t.el(0, 1), t.el(1, 2), t.el(2, 2), t.el(3, 0), t.el(4, 1)]; rows.forEach((r, i) => { r.nextElementSibling = rows[i + 1] || null; });
    t.sb.document.querySelector = () => ({ dataset: { depth: '0' }, nextElementSibling: rows[0] }); ok(t.X.gxItems('tree', 'N-1').map((r) => r.i).join() === '0,1,2', 'reason: gx_tree_items ' + t.X.gxItems('tree', 'N-1').map((r) => r.i).join()); }
  ok(ws.includes("gxToggle('guide', k, was, (on) => { O[k] = on; }); return; }") && ws.includes("gxToggle('tree', id, S.open.has(id),") && ws.includes("if (typeof gxPlay === 'function' && S.gxa) queueMicrotask(gxPlay);") && ws.includes('data-depth="${depth}"'), 'reason: gx_not_wired');
}

// Andy 11-29 10:52:換版後延續配對 ⇒ 先停用送出、寫原因、旁邊給〔重新配對〕;不叫人回別的頁
{
  ok(!/回母體那一頁/.test(ws), 'reason: carried_words_send_elsewhere');
  const a = ws.indexOf('  const carryLock = '), b = ws.indexOf('  async function loadCore() {', a);
  const mk = (status) => { const log = []; const sb = { S: { mode: 'seat_a' }, esc: (x) => String(x), rpW: (k) => 'W:' + k, get: async (p) => { log.push(['GET', p]); return status(); }, call: async (m, p, body) => { log.push([m, p, body]); if (sb.old && body.act !== 'type_dgrs') throw sb.old; if (sb.fail) throw sb.fail; return {}; }, errText: () => 'E', seatById: () => (sb.mode ? { seat_id: 'seat_full_id', code: 'abc12', mode: sb.mode } : null), render: () => 0, renderSoft: () => 0, Date };
    vm.createContext(sb); vm.runInContext(ws.slice(a, b) + '\nthis.X = { carryLock, carryNote, carryCheck, carryReconfirm };', sb); sb.log = log; return sb; };
  lateChecks.push((async () => {
    const c = mk(() => ({ state: 'confirmed', carried: true, reconfirm: true })); await c.X.carryCheck();
    ok(!!c.S.carry && c.S.carry.carried === true && c.S.carry.can === true && c.X.carryLock({ mode: 'dgrs' }) === true && c.X.carryLock({ mode: 'work' }) === true && c.X.carryLock({ mode: 'host' }) === true && c.X.carryLock({ mode: 'safe' }) === false && c.X.carryLock({}) === false, 'reason: carry_lock_modes ' + JSON.stringify(c.S.carry));
    if (!c.S.carry) return;
    ok(c.X.carryNote({ mode: 'dgrs' }).includes('W:sendOff') && c.X.carryNote({ mode: 'dgrs' }).includes('data-repair="1"') && c.X.carryNote({ mode: 'safe' }) === '', 'reason: carry_note');
    await c.X.carryReconfirm(); const post = c.log.find((x) => x[0] === 'POST');
    ok(post && post[1] === '/api/v1/pair/reconfirm' && JSON.stringify(post[2]) === '{"act":"type_dgrs"}', 'reason: carry_reconfirm_not_sent ' + JSON.stringify(c.log));
    for (const [mode, want] of [['dgrs', 'type_dgrs'], ['work', 'type_work'], ['host', 'type_host'], ['zzz', 'type_seat'], ['toString', 'type_seat']]) { const m = mk(() => ({ carried: true, reconfirm: true })); m.mode = mode; await m.X.carryCheck(); await m.X.carryReconfirm(); const p = m.log.filter((x) => x[0] === 'POST'); ok(p.length === 1 && p[0][2].act === want && p[0][2].seat_id === 'seat_full_id', 'reason: carry_key_by_mode ' + mode + ' ' + JSON.stringify(p)); }
    { const o = mk(() => ({ carried: true, reconfirm: true })); o.mode = 'safe'; await o.X.carryCheck(); await o.X.carryReconfirm(); const p = o.log.filter((x) => x[0] === 'POST'); ok(p.length === 1 && JSON.stringify(p[0][2]) === '{"act":"type_dgrs"}', 'reason: carry_safe_seat_sent_as_locked ' + JSON.stringify(p)); }
    { const o = mk(() => ({ carried: true, reconfirm: true })); o.mode = 'work'; o.old = { reason: 'reconfirm_act_unknown' }; await o.X.carryCheck(); await o.X.carryReconfirm(); const p = o.log.filter((x) => x[0] === 'POST').map((x) => x[2].act); ok(p.join() === 'type_work,type_dgrs' && !o.S.carry.msg, 'reason: carry_old_aibd_no_fallback ' + p.join() + ' ' + o.S.carry.msg); }
    for (const code of ['reconfirm_act_mismatch', 'reconfirm_seat_missing', 'reconfirm_seat_unknown']) { const o = mk(() => ({ carried: true, reconfirm: true })); o.mode = 'work'; o.fail = { reason: code }; await o.X.carryCheck(); await o.X.carryReconfirm(); ok(o.S.carry.msg === 'W:seatGone' && o.S.carry.carried === true, 'reason: carry_seat_code_words ' + code + ' ' + o.S.carry.msg); }
    ok((ws.match(/ seatGone: '[^']+'/g) || []).length === 4, 'reason: carry_seat_words_four_languages');
    { const o = mk(() => ({ carried: true, reconfirm: true })); o.mode = 'work'; o.fail = { reason: 'pair_touch_limited' }; await o.X.carryCheck(); await o.X.carryReconfirm(); ok(o.log.filter((x) => x[0] === 'POST').length === 1, 'reason: carry_other_refusal_retried'); }
    const f = mk(() => ({ carried: true, reconfirm: true })); await f.X.carryCheck(); f.fail = new Error('no'); await f.X.carryReconfirm(); ok(f.S.carry.carried === true && f.S.carry.msg === 'W:fail' + 'E' && f.S.carry.busy === false, 'reason: carry_reconfirm_failed_still_locked ' + JSON.stringify(f.S.carry));
    const d = mk(() => ({ carried: true, reconfirmed: true })); await d.X.carryCheck(); ok(d.X.carryLock({ mode: 'dgrs' }) === false, 'reason: carry_reconfirmed_still_locked');
    const n = mk(() => ({ state: 'confirmed' })); await n.X.carryCheck(); ok(n.X.carryLock({ mode: 'dgrs' }) === false && n.log.length === 1, 'reason: carry_normal_pair_locked');
  })());
  ok(ws.includes("data-send=\"seat\" ${S.sending || carryLock(s) ? 'disabled' : ''}>送出</button>${enter2Box()}</span></div>${carryNote(s)}") && ws.includes("running(s.seat_id) && !carryLock(s) ? '' : 'disabled'"), 'reason: carry_send_not_disabled');
  ok(ws.includes("if (x.closest('[data-repair]') && !S.pair && S.carry && S.carry.carried && S.carry.can) return carryReconfirm();") && ws.includes('async function loadCore() {\n    carryCheck();') && ws.includes("&& typeof S !== 'undefined') S.pairCarried = true; // 頂部橫幅給〔重新配對〕"), 'reason: carry_not_wired');
}

// C6(c2f0b SCAN-host-mode):host 席在這台沒有任何工具 ⇒ 能力表不寫能讀寫資料夾、不寫第二大腦;模式名只有表這一份
{
  const L = (ws.match(/  const AP_LEVEL = \{ host: \{([^}]*)\}/) || [])[1] || '';
  ok(/chat: 1/.test(L) && /host: 1/.test(L) && !/own|brain|code|cmd|any|net|push/.test(L) && !ws.includes('那台也連不出去') && ws.includes("if (k === 'net' && m === 'host') return") && !ws.includes("'host:own'"), 'reason: host_cmp_overclaims ' + L);
  ok(ws.includes("const FP_MODE = { safe: '討論研究', work: '沙盒開發', host: '管理主機', site: '管理網站', dgrs: '完全權限' };") && !ws.includes('FP_MODE.host =') && !ws.includes('FP_MODE.site ='), 'reason: fp_mode_patched_at_load');
}

// 浮動訊息堆(Andy 11-29):嚴格最舊先走、要決定的不進堆、確認卡出現讓位、最多 3(Andy 12-08);同內容併一則;背景與滑鼠停著不倒數
{
  const a = ws.indexOf('  const NT_W = {'), end = ws.indexOf('\n', ws.indexOf('  const ntRows = '));
  const css = read('apps/web/dist/ws.css');
  const mk = () => {
    const seats = [{ seat_id: 's1' }, { seat_id: 's2' }, { seat_id: 's3' }];
    const box = { yield: false, hov: false, key: false, classList: { toggle: (n, v) => { box.yield = v; } }, matches: () => box.hov, querySelector: () => (box.key ? {} : null) };
    const sb = { S: { seats, dismissed: new Set(), aslots: [] }, FPC: { cur: null }, askLang: () => sb.L, L: 'zh-TW', document: { body: null, hidden: false, getElementById: () => box }, setInterval: () => 7, clearInterval: (t) => { sb.cleared = t; }, setTimeout: () => 0, Date, Math,
      lastSession: (id) => sb.se[id] || null, nowOf: (id) => sb.now[id] || null, seatShort: (s) => s.seat_id, seatName: (s) => s.seat_id, seatById: (id) => seats.find((s) => s.seat_id === id) || null, se: {}, now: {}, box };
    vm.createContext(sb); vm.runInContext(ws.slice(a, end) + '\nthis.X = { NT, NT_W, NT_MAX, NT_AVOID, ntPlace, ntGuard, ntHold, ntDur, ntPush, ntDrop, ntTick, ntSeats, ntHosts, ntRows, ntVersion };', sb);
    sb.run = (ms) => { for (let t = 0; t < ms; t += 100) { sb.at = (sb.at || sb.X.NT.last) + 100; sb.X.ntTick(sb.at); } };
    return sb;
  };
  const names = (l) => l.map((m) => m.title).join();
  { const c = mk(), X = c.X;
    for (const k of ['a', 'b', 'c']) X.ntPush({ title: k, text: 'x' });
    c.run(3000); ok(names(X.NT.items) === 'a,b,c' && X.NT.items[0].left === 3000 && X.NT.items[1].left === 6000 && X.NT.items[2].left === 6000, 'reason: nt_not_only_oldest_counting ' + X.NT.items.map((m) => m.left).join());
    c.run(3000); ok(names(X.NT.items) === 'b,c' && X.NT.items[0].left === 6000, 'reason: nt_oldest_not_first_to_go ' + names(X.NT.items));
    // 後來的字短也不能插隊先走
    X.ntPush({ title: 'd', text: 'y'.repeat(300) }); ok(names(X.NT.items) === 'b,c,d', 'reason: nt_order_changed');
    c.run(12000); ok(names(X.NT.items) === 'd', 'reason: nt_not_leaving_in_order ' + names(X.NT.items));
    c.run(13000); ok(X.NT.items.length === 0 && c.cleared === 7 && X.NT.timer === 0, 'reason: nt_timer_left_running'); }
  { const c = mk(), X = c.X;
    for (let i = 1; i <= 7; i++) X.ntPush({ title: 't' + i, text: '' });
    ok(X.NT_MAX === 3 && names(X.NT.items) === 't1,t2,t7' && names(X.NT.wait) === 't3,t4,t5,t6', 'reason: nt_more_than_three ' + names(X.NT.items) + ' / ' + names(X.NT.wait)); // Andy 12-08:最多 3 則;5b560 12-08:最舊 + 最新一定露出,中間收
    X.ntDrop(X.NT.items[1]); ok(names(X.NT.items) === 't1,t3,t7' && names(X.NT.wait) === 't4,t5,t6', 'reason: nt_wait_not_refilled_in_order ' + names(X.NT.items));
    X.ntDrop(X.NT.items[0]); ok(names(X.NT.items) === 't3,t4,t7' && names(X.NT.wait) === 't5,t6' && X.NT.items[0].left === X.NT.items[0].total, 'reason: nt_oldest_gone_refill ' + names(X.NT.items)); }
  // 貼輸入框、七成放不下:從倒數第二則開始收,最舊(倒數中)與最新一定留著(5b560 12-08)
  { const c = mk(); const F = vm.runInContext('({ ntFit, NT })', c); for (let i = 1; i <= 3; i++) c.X.ntPush({ title: 'f' + i, text: '' });
    let h = 300; const box = { classList: { contains: (k) => k === 'ab' }, get offsetHeight() { return F.NT.items.length * h; } }; c.document.getElementById = (id) => (id === 'tl' ? { clientHeight: 280 } : box);
    ok(F.ntFit(box) === true && names(F.NT.items) === 'f1,f3' && names(F.NT.wait) === 'f2', 'reason: nt_fit_drops_newest_or_oldest ' + names(F.NT.items));
    h = 50; c.X.ntPush({ title: 'f4', text: '' }); ok(names(F.NT.items) === 'f1,f3,f4' && F.ntFit(box) === false, 'reason: nt_fit_newest_hidden ' + names(F.NT.items)); }
  // 補回的插在原位:DOM 順序跟 NT.items 一樣(貼輸入框舊在上;右下新在上);順序對就不搬
  { const c = mk(); const O = vm.runInContext('({ ntOrder, NT })', c), el = (n) => ({ n, parentNode: null, get nextSibling() { const k = kids.indexOf(this); return k >= 0 ? kids[k + 1] || null : null; }, get previousSibling() { const k = kids.indexOf(this); return k > 0 ? kids[k - 1] : null; } });
    let kids = [], moves = 0, ab = true; const box = { classList: { contains: () => ab }, get children() { return kids; }, get firstChild() { return kids[0] || null; }, insertBefore: (e, r) => { moves++; kids = kids.filter((x) => x !== e); const k = r ? kids.indexOf(r) : kids.length; kids.splice(k < 0 ? kids.length : k, 0, e); e.parentNode = box; } };
    const [a1, a3, a7, more, gone] = [el('t1'), el('t3'), el('t7'), el('more'), el('gone')]; kids = [more, gone, a1, a7, a3]; for (const e of kids) e.parentNode = box;
    O.NT.items = [{ el: a1, q: 1 }, { el: a3, q: 3 }, { el: a7, q: 7 }]; O.ntOrder(box);
    ok(kids.map((e) => e.n).join() === 'more,gone,t1,t3,t7', 'reason: nt_order_dom_ab ' + kids.map((e) => e.n).join()); // 退場中的卡(gone)留在原位
    moves = 0; O.ntOrder(box); ok(moves === 0, 'reason: nt_order_moves_when_right');
    ab = false; O.ntOrder(box); ok(kids.map((e) => e.n).join() === 'more,gone,t7,t3,t1', 'reason: nt_order_dom_corner ' + kids.map((e) => e.n).join()); }
  // 下一步自動送(Andy 12-08「不是所有的問題都丟給用戶」):倒數 15 秒到 0 才送 seat_next_send;背景照倒數;同席同一句只送一次;
  // 過時(又在忙 / 等決定 / 下一步換了)不送;沒這個 act 只告知;送失敗放開鎖;雜湊用 aibd 原文、卡與鎖用修剪後的
  lateChecks.push((async () => {
    const mkN = (acts) => { const c = mk(); const store = {}; c.localStorage = { getItem: (k) => (k in store ? store[k] : null), setItem: (k, v) => { store[k] = String(v); }, removeItem: (k) => { delete store[k]; } };
      c.store = store; c.hasAct = (t) => acts.includes(t); c.sent = []; c.fail = null; c.act = async (t, b) => { if (c.fail) throw c.fail; c.sent.push([t, b]); return {}; };
      c.crypto = require('crypto').webcrypto; c.TextEncoder = TextEncoder; c.X = vm.runInContext('({ ...X, NT_AUTO, ntNextSet, ntFire, ntLive, ntLockKey, ntNextFill, ntActKind })', c); return c; };
    const flush = () => new Promise((r) => setImmediate(r)), sha = (t) => require('crypto').createHash('sha256').update(t).digest('hex');
    const raw = '  把第三份資料再核一次,核完寫進收據  ';
    { const c = mkN(['seat_next_send']), X = c.X; c.now.s1 = { state: 'reply', next: raw };
      X.ntPush({ kind: 'done', seat: 's1', title: 'a', text: 'b', next: raw }); const m = X.NT.items[0];
      ok(X.NT_AUTO === 15000 && m.next === raw.trim() && m.total === 15000 && X.ntLive(m), 'reason: nt_next_not_counting_15s ' + m.total + ' ' + m.next);
      c.document.hidden = true; c.run(5000); ok(m.left === 10000, 'reason: nt_next_paused_in_background ' + m.left);
      c.document.hidden = false; c.run(9900); await flush(); ok(c.sent.length === 0, 'reason: nt_next_sent_before_zero');
      c.run(200); await flush(); await flush();
      ok(c.sent.length === 1 && c.sent[0][0] === 'seat_next_send' && c.sent[0][1].seat_id === 's1' && c.sent[0][1].next_sha256 === sha(raw) && Object.keys(c.sent[0][1]).join() === 'seat_id,next_sha256', 'reason: nt_next_send_body ' + JSON.stringify(c.sent));
      ok(m.res === 'sent' && !X.ntLive(m) && c.store[X.ntLockKey('s1', raw.trim())] === 'sent' && m.total === 2500, 'reason: nt_next_not_marked_sent ' + m.res);
      c.run(3000); ok(X.NT.items.length === 0, 'reason: nt_next_sent_card_stays');
      X.ntPush({ kind: 'done', seat: 's1', title: 'a2', text: 'b', next: raw }); ok(!X.NT.items[0].next && X.ntActKind(X.NT.items[0]) === 'openSeat', 'reason: nt_next_same_sent_twice');
      c.run(20000); await flush(); ok(c.sent.length === 1, 'reason: nt_next_resent ' + c.sent.length); }
    { const c = mkN([]), X = c.X; X.ntPush({ kind: 'done', seat: 's1', title: 'a', text: 'b', next: '做 X' }); ok(!X.NT.items[0].next && X.NT.items[0].total < 15000, 'reason: nt_next_without_act'); }
    { const c = mkN(['seat_next_send']), X = c.X; X.ntPush({ kind: 'done', seat: '', title: 'a', text: 'b', next: '做 X' }); ok(!X.NT.items[0].next, 'reason: nt_next_without_seat'); }
    for (const [why, now] of [['busy', { state: 'busy', next: '做 X' }], ['decide', { state: 'decide', next: '做 X' }], ['changed', { state: 'reply', next: '做 Y' }], ['gone', null], ['no_next', { state: 'reply' }]]) {
      const c = mkN(['seat_next_send']), X = c.X; c.now.s1 = { state: 'reply', next: '做 X' }; X.ntPush({ kind: 'done', seat: 's1', title: 'a', text: 'b', next: '做 X' }); const m = X.NT.items[0];
      c.now.s1 = now; c.run(15100); await flush(); await flush();
      ok(c.sent.length === 0 && m.res === 'stale' && !c.store[X.ntLockKey('s1', '做 X')], 'reason: nt_next_stale_sent ' + why + ' ' + m.res); }
    { const c = mkN(['seat_next_send']), X = c.X; c.now.s1 = { state: 'reply', next: '做 X' }; X.ntPush({ kind: 'done', seat: 's1', title: 'a', text: 'b', next: '做 X' }); const m = X.NT.items[0];
      c.fail = Object.assign(new Error('no'), { status: 400 }); c.run(15100); await flush(); await flush();
      ok(m.res === 'failed' && !c.store[X.ntLockKey('s1', '做 X')], 'reason: nt_next_failed_kept_lock ' + m.res); }
    { const c = mkN(['seat_next_send']), X = c.X; c.store[X.ntLockKey('s1', '做 X')] = 'cancel'; X.ntPush({ kind: 'done', seat: 's1', title: 'a', text: 'b', next: '做 X' }); ok(!X.NT.items[0].next, 'reason: nt_next_cancel_lock_ignored'); }
    { const c = mkN(['seat_next_send']), X = c.X; c.store[X.ntLockKey('s1', 'x'.repeat(600))] = 'sent'; X.ntPush({ kind: 'done', seat: 's1', title: 'a', text: 'b', next: 'x'.repeat(700) }); ok(!X.NT.items[0].next, 'reason: nt_next_lock_key_not_trimmed'); }
    // 做完時還沒寫下一步 ⇒ 打開鈕;下一輪 now 有了 ⇒ 同一張卡升成自動送(還在忙 / 等決定不升)
    { const c = mkN(['seat_next_send']), X = c.X; X.ntPush({ kind: 'done', seat: 's1', title: 'a', text: 'b' }); const m = X.NT.items[0];
      c.now.s1 = { state: 'busy', next: '做 X' }; X.ntNextFill(); ok(!m.next, 'reason: nt_next_filled_while_busy');
      c.now.s1 = { state: 'reply', next: '做 X' }; X.ntNextFill(); ok(m.next === '做 X' && m.left === 15000 && X.NT.items.length === 1, 'reason: nt_next_late_not_filled ' + m.next);
      X.ntPush({ kind: 'open', seat: 's2', title: 'o', text: '' }); X.ntPush({ kind: 'host', title: 'h', text: '' }); X.ntPush({ kind: 'update', title: 'u', text: '' });
      ok(X.NT.items.map(X.ntActKind).join() === 'openSeat,give,' && X.ntActKind(X.NT.wait[0]) === 'hostOpen', 'reason: nt_action_kinds ' + X.NT.items.map(X.ntActKind).join()); }
    // ✕ 在自動送的卡上 = 取消這一步(記鎖 cancel);其他卡照舊只關
    ok(ws.includes("if (ntLive(m)) ntLockSet(m, 'cancel');") && ws.includes("m.el.querySelector('.ntx').setAttribute('aria-label', ntW(ntLive(m) ? 'cancel' : 'close'))"), 'reason: nt_next_cancel_not_wired');
    // 只送 next,不送 idea(idea 給人看)
    ok(!/ntNextSet\([^)]*idea/.test(ws) && ws.includes("next: n && n.next"), 'reason: nt_next_uses_idea');
  })());
  // 貼輸入框:輸入區(等你決定列 / 截圖那一列 / 輸入框)最上緣再上 8 px、同寬;輸入框不在畫面上就照舊右下;對話區釘高再墊,輸入框不被推下去
  { const c = mk(), X = vm.runInContext('({ ntAnchor, ntPad })', c), R = (l, t, w, h) => ({ left: l, top: t, right: l + w, bottom: t + h, width: w, height: h });
    const cls = (...n) => { const s = new Set(n); return { contains: (x) => s.has(x), add: (x) => s.add(x), remove: (x) => s.delete(x), toggle: (x, v) => (v ? s.add(x) : s.delete(x)) }; };
    const tl = { style: { paddingBottom: '', height: '' }, dataset: {}, scrollTop: 0, getBoundingClientRect: () => R(400, 240, 620, 280) };
    const ctw = { classList: cls('ctw'), getBoundingClientRect: () => R(410, 530, 620, 40) }, par = { children: [], querySelector: () => null };
    const sd = { parentElement: par, getBoundingClientRect: () => R(410, 584, 628, 70) }; par.children = [tl, ctw, sd];
    const inp = { disabled: false, closest: () => sd }, b = { classList: cls(), style: {}, offsetHeight: 100, getBoundingClientRect: () => R(410, 422, 628, 100) };
    c.S.tlFree = false; c.getComputedStyle = () => ({ height: '254px' });
    c.document = { documentElement: { clientHeight: 900 }, getElementById: (id) => (id === 'inp' ? inp : id === 'tl' ? tl : null) };
    ok(X.ntAnchor(b) === true && b.classList.contains('ab') && b.style.left === '410px' && b.style.width === '628px' && b.style.bottom === (900 - 530 + 8) + 'px', 'reason: nt_anchor_not_above_tools ' + JSON.stringify(b.style));
    ok(tl.style.height === '254px' && tl.style.paddingBottom === (520 - 422 + 12) + 'px' && tl.scrollTop === 1e9, 'reason: nt_pad_not_pinned ' + JSON.stringify(tl.style));
    X.ntPad(tl, 0); ok(tl.style.height === '' && tl.style.paddingBottom === '' && !tl.dataset.ntH, 'reason: nt_pad_not_released ' + JSON.stringify(tl.style));
    sd.getBoundingClientRect = () => R(410, 965, 628, 70); ok(X.ntAnchor(b) === false && !b.classList.contains('ab') && b.style.left === '' && tl.style.paddingBottom === '', 'reason: nt_anchor_offscreen_input');
    sd.getBoundingClientRect = () => R(410, 584, 628, 70); inp.disabled = true; ok(X.ntAnchor(b) === false, 'reason: nt_anchor_disabled_input');
    inp.disabled = false; c.document.getElementById = (id) => (id === 'tl' ? tl : null); ok(X.ntAnchor(b) === false, 'reason: nt_anchor_without_input');
    ok(ws.includes("if (!NT.items.length) ntPad(document.getElementById('tl'), 0); };") && ws.includes('  function ntPlace(b) {\n    if (ntAnchor(b)) return true;'), 'reason: nt_anchor_not_wired'); }
  ok(ws.includes("box.classList.contains('ab') ? { duration: 250, easing: 'ease-out' } :"), 'reason: nt_rise_not_quarter_second'); // Andy 12-08 緩升約 0.25 秒
  { const c = mk(), X = c.X; X.ntPush({ title: 'a', text: '' }); const m = X.NT.items[0];
    c.FPC.cur = {}; c.run(20000); ok(c.box.yield === true && m.left === m.total && X.NT.items.length === 1, 'reason: nt_not_yielding_to_confirm_card ' + c.box.yield + ' ' + m.left);
    c.FPC.cur = null; c.document.hidden = true; c.run(20000); ok(m.left === m.total && c.box.yield === false, 'reason: nt_counting_in_background');
    c.document.hidden = false; c.box.hov = true; c.run(20000); ok(m.left === m.total, 'reason: nt_counting_under_pointer');
    c.box.hov = false; c.box.key = true; c.run(20000); ok(m.left === m.total, 'reason: nt_counting_under_keyboard');
    c.box.key = false; X.ntTick(c.at + 60000); ok(m.left === m.total - 200, 'reason: nt_sleep_gap_eaten_at_once ' + (m.total - m.left)); }
  { const c = mk(), X = c.X; X.ntPush({ title: 'a', text: 'b' }); c.run(2000); X.ntPush({ title: 'a', text: 'b' }); X.ntPush({ title: 'a', text: 'b' });
    ok(X.NT.items.length === 1 && X.NT.items[0].n === 3 && X.NT.items[0].left === X.NT.items[0].total, 'reason: nt_same_not_merged');
    ok(X.ntDur('短') === 6000 && X.ntDur('x'.repeat(80)) === 9000 && X.ntDur('x'.repeat(900)) === 12000, 'reason: nt_duration_out_of_range'); }
  { const c = mk(), X = c.X;
    c.se.s1 = { state: 'running' }; c.now.s1 = { state: 'busy', item: '整理資料' }; c.se.s2 = { state: 'running' }; c.now.s2 = { state: 'busy' };
    X.ntSeats(); ok(X.NT.items.length === 0, 'reason: nt_first_read_announces');
    // 要本人決定的不進堆
    c.now.s2 = { state: 'decide', item: '要不要上線' }; X.ntSeats(); ok(X.NT.items.length === 0, 'reason: nt_decision_in_stack ' + names(X.NT.items));
    c.now.s1 = { state: 'reply', item: '整理好三份資料' }; c.se.s3 = { state: 'running' }; X.ntSeats();
    ok(names(X.NT.items) === '@s1 做完了,@s3 開好了' && X.NT.items[0].text === '席:整理好三份資料' && X.NT.items[0].seat === 's1', 'reason: nt_seat_open_or_done ' + names(X.NT.items));
    X.ntSeats(); ok(X.NT.items.length === 2, 'reason: nt_repeats_without_change');
    c.now.s1 = { state: 'busy' }; X.ntSeats(); c.se.s1 = { state: 'stopped' }; c.now.s1 = null; X.ntSeats(); ok(X.NT.items.length === 2, 'reason: nt_stopped_called_done ' + names(X.NT.items));
    const rows = X.ntRows(); ok(rows.length === 2 && rows.every((r) => r.lv === 6 && r.key.startsWith('nt:') && !r.answer && !r.actions) && rows[0].seat === 's3', 'reason: nt_event_rows ' + JSON.stringify(rows));
    c.S.aslots = null; ok(X.ntRows().length === 1, 'reason: nt_open_listed_twice'); }
  { const c = mk(), X = c.X;
    X.ntHosts({ hosts: [{ name: 'a', code: 'ok' }, { name: 'b', code: 'no_key' }] }); X.ntHosts({ hosts: [] }); X.ntHosts(null); ok(X.NT.items.length === 0, 'reason: nt_hosts_not_all_ok_announced');
    X.ntHosts({ hosts: [{ name: 'a', code: 'ok' }, { name: 'b', code: 'ok' }] }); ok(X.NT.items.length === 1 && X.NT.items[0].text === 'a、b', 'reason: nt_hosts_all_ok');
    X.ntVersion('abcdef0123456', '修了三件', false); X.ntVersion('abcdef0123456', '修了三件', true);
    ok(X.NT.items[1].title === '已更新到新版 abcdef012' && X.NT.items[1].n === 2 && X.NT.log.filter((x) => x.kind === 'update').length === 1, 'reason: nt_recall_logged_again');
    const ks = Object.keys(X.NT_W['zh-TW']); ok(['en', 'ja', 'ko'].every((l) => ks.every((k) => X.NT_W[l][k] && X.NT_W[l][k] !== X.NT_W['zh-TW'][k])), 'reason: nt_words_four_languages'); }
  // 不蓋決定鈕:右下蓋得到就靠右欄左邊,兩處都蓋得到就讓位;移動期間後面的鈕點不到
  { const c = mk(), X = c.X, R = (l, t, w, h) => ({ left: l, top: t, right: l + w, bottom: t + h, width: w, height: h });
    let avoid = []; c.document.documentElement = { clientWidth: 1440, clientHeight: 900 };
    c.document.querySelectorAll = (q) => { c.q = q; return avoid.map((r) => ({ getBoundingClientRect: () => r })); }; c.document.querySelector = () => ({ getBoundingClientRect: () => R(1064, 87, 348, 800) });
    const b = { offsetWidth: 340, offsetHeight: 150, style: {}, getBoundingClientRect: () => R(1082, 732, 340, 150) };
    ok(X.ntPlace(b) === true && b.style.right === '18px', 'reason: nt_default_place ' + b.style.right);
    avoid = [R(1078, 240, 320, 600)]; ok(X.ntPlace(b) === true && b.style.right === '386px', 'reason: nt_covers_decision_column ' + b.style.right);
    ok(['.rcol .ec.l1', '.rcol .dqbox', '.askbar button', '[data-send]'].every((q) => c.q.includes(q)), 'reason: nt_avoid_list ' + c.q);
    avoid.push(R(700, 760, 140, 40)); ok(X.ntPlace(b) === false, 'reason: nt_not_yielding_when_both_sides_cover');
    avoid = [R(1078, 100, 320, 600)]; ok(X.ntPlace(b) === true && b.style.right === '18px', 'reason: nt_touching_counted_as_cover');
    X.NT.guard = null; X.ntGuard(b, 420); const ev = (x, y, detail, inside) => ({ clientX: x, clientY: y, detail, held: 0, target: { closest: () => (inside ? {} : null) }, preventDefault() { this.held += 1; }, stopImmediatePropagation() { this.held += 1; } });
    const held = (...a) => { const e = ev(...a); return X.ntHold(e) === true && e.held === 2; };
    ok(held(1200, 800, 1, false), 'reason: nt_click_falls_through_while_moving'); ok(!held(500, 800, 1, false) && !held(1200, 800, 0, false) && !held(1200, 800, 1, true), 'reason: nt_guard_too_wide');
    ok(X.NT.guard.until - Date.now() > 600 && X.NT.guard.until - Date.now() <= 720, 'reason: nt_guard_window ' + (X.NT.guard.until - Date.now()));
    X.NT.guard.until = Date.now() - 1; ok(!held(1200, 800, 1, false), 'reason: nt_guard_never_ends'); }
  ok(ws.includes("document.addEventListener('click', (e) => { if (typeof ntHold === 'function') ntHold(e); }, true);") && ws.includes('!!(b && !held && !ntPlace(b));') && ws.includes('ntGuard(box, 1220);'), 'reason: nt_guard_not_wired');
  ok(ws.includes("if (typeof ntSeats === 'function') ntSeats();") && ws.includes('ntHosts(H.r)') && ws.includes('L.push(...ntRows().filter((x) => !S.dismissed.has(x.key)))') && ws.includes('{ ntVersion(v, sum); pvUpdRec(') && ws.includes('ntVersion(v, S.pvLast.sum); pvUpdRec(') && ws.includes("if (x.closest('[data-pvwhat]')) { const L = S.pvLast; if (L) ntVersion(L.v, L.sum, true); return; }") && ws.includes('data-pvwhat="1"') && !ws.includes('pvjust'), 'reason: nt_not_wired');
  ok(ws.includes("b.setAttribute('role', 'log'); b.setAttribute('aria-live', 'polite');") && ws.includes("m.el.querySelector('s').hidden = m !== NT.items[0] || still;"), 'reason: nt_live_region_or_bar');
  ok(/\.nst\{position:fixed;right:18px;bottom:18px;/.test(css) && css.includes('.nst.yield{opacity:0;') && css.includes('@media (max-width:700px){.nst{top:12px;bottom:auto;') && css.includes('@media (prefers-reduced-motion:reduce){.nst,.nst.yield{transition:none;'), 'reason: nt_css');
}

// 主機卡展開的位址 / 使用者 / 指紋:整串看得到、換行、不出框(ebab8 11-29 七項第 1;舊版左欄整串一行疊到中間欄)
{ const css = read('apps/web/dist/ws.css'), dd = (css.match(/\.hsdl dd\{([^}]*)\}/) || [])[1] || '';
  ok(/min-width:0/.test(dd) && /overflow-wrap:anywhere/.test(dd) && !/nowrap|ellipsis/.test(dd) && !ws.includes('<span class="hv">${esc(hsLine(h))}</span>'), 'reason: host_values_cut_or_spill ' + dd); }

// 延續配對:共同對話與項目的送出框也停用寫原因(七項第 7);收件人裡有一位不是安全模式就擋,全是安全席照送
{ const a = ws.indexOf('  function carryBlocked('), b = ws.indexOf('  function refreshTo(', a);
  const seats = [{ seat_id: 's', mode: 'safe' }, { seat_id: 'w', mode: 'work' }, { seat_id: 'd', mode: 'dgrs' }, { seat_id: 'h', mode: 'host' }];
  const sb = { S: { drafts: {}, carry: { carried: true } }, esc: (x) => String(x), rpW: (k) => (k === 'sendOffMany' ? 'NO {who}' : k), seatShort: (s) => s.seat_id, carryLock: (s) => !!(sb.S.carry && sb.S.carry.carried && s && String(s.mode || 'safe') !== 'safe'),
    targets: (t) => (/@all/.test(t) ? seats : seats.filter((s) => t.includes('@' + s.seat_id))), soleTarget: (t, L) => (!L.length && !t.includes('@') ? sb.sole : null) };
  vm.createContext(sb); vm.runInContext(ws.slice(a, b) + '\nthis.X = { carryBlocked, carryToLine };', sb);
  const who = (k, t) => { sb.S.drafts[k] = t; return sb.X.carryBlocked(k).map((s) => s.seat_id).join(); };
  ok(who('shared', '@s 看一下') === '' && who('shared', '@s @w @d @h') === 'w,d,h' && who('node', '@d') === 'd', 'reason: carry_shared_targets ' + who('shared', '@s @w @d @h'));
  sb.sole = seats[2]; ok(who('shared', '沒有叫誰') === 'd' && who('node', '沒有叫誰') === '', 'reason: carry_sole_seat_not_counted');
  sb.S.nt = { members: [{ seat: 'seat:s' }, { seat: 'seat:h' }] }; ok(who('node', '@all') === 'h', 'reason: carry_node_all_members ' + who('node', '@all'));
  const line = sb.X.carryToLine([seats[1], seats[2]]); ok(line.includes('NO @w @d') && line.includes('data-repair="1"') && line.includes('id="tol"'), 'reason: carry_shared_reason_line ' + line);
  sb.S.carry = { carried: false }; ok(who('shared', '@d') === '', 'reason: carry_normal_pair_blocked');
  ok(ws.includes("data-send=\"shared\" ${S.sending || (typeof carryBlocked === 'function' && carryBlocked('shared').length) ? 'disabled' : ''}>") && ws.includes("data-send=\"node\" ${S.sending || (typeof carryBlocked === 'function' && carryBlocked('node').length) ? 'disabled' : ''}>") && ws.includes('if (CB.length) return carryToLine(CB);') && ws.includes('b.disabled = !!S.sending || carryBlocked(kind).length > 0;') && ws.includes('if (carryBlocked(kind).length) return render(); }'), 'reason: carry_shared_not_wired');
}

// 品牌圖看起來在圓中心(Andy 11-29 12:02):只移圖不動圓;瀏覽器量測在 logo-measure(圖中物那一關),這裡只守住校正值還在
{ const css = read('apps/web/dist/ws.css');
  ok(css.includes('.lg .lgi-claude{transform:translate(-2.48%,-.47%)}') && css.includes('.lg.sm .lgi-claude{transform:translate(-3.02%,-.57%)}') && css.includes('.lg .lgi-grok{transform:translate(1.04%,0)}') && css.includes('.lg.sm .lgi-grok{transform:translate(1.2%,0)}'), 'reason: brand_art_not_recentred');
  const lm = read('apps/web/test/logo-measure.test.cjs'); ok(lm.includes("artOf(r.src, r.brand === 'lgi-claude')") && lm.includes('Math.abs(r.ax) <= TOL_ART && Math.abs(r.ay) <= TOL_ART') && lm.includes('const TOL_ART = 0.3;') && lm.includes("'膠囊展開': 5"), 'reason: logo_measure_not_looking_at_the_art'); }

// 對話裡叫席被限安全席的頁擋下(08de5 6de29858cc):兩個碼有固定的字、四語,不落到籠統的沒送到
{ const a = ws.indexOf('  const CALL_LIMIT = {'), b = ws.indexOf('  // 四欄;急件只看 aibd 的 level', a), sb = { L: 'zh-TW', askLang: () => sb.L };
  vm.createContext(sb); vm.runInContext(ws.slice(a, b) + '\nthis.X = { callBad, CALL_LIMIT };', sb); const f = sb.X.callBad;
  ok(f({ failed_code: 'carried_pair_safe_seats_only' }).includes('重新配對') && f({ failed_code: 'user_page_safe_seats_only' }).includes('自訂頁面') && f({ failed_code: 'safe_cannot_send_to_dgrs' }) === '收不到' && f({ failed_code: 'host_seat_person_only' }).includes('只收你本人的字') && f({ failed_code: 'x' }) === '沒送到' && f({ state: 'failed' }) === '沒送到' && f({}) === '' && f({ failed_code: 'toString' }) === '沒送到', 'reason: call_limit_words');
  sb.L = 'en'; ok(/pair again/.test(f({ failed_code: 'carried_pair_safe_seats_only' })), 'reason: call_limit_words_en');
  ok(Object.values(sb.X.CALL_LIMIT).every((r) => r.length === 4 && new Set(r).size === 4) && (ws.match(/const bad = callBad\(c\);/g) || []).length === 2 && ws.includes("host_seat_person_only: '管理主機的席只收本人的字,請回報本人、由本人轉給它', "), 'reason: call_limit_not_wired');
}

// 配對畫面整頁四語(ebab8 11-29):整句換字、換出來的不再掃;倒數與秒數照樣帶數字;原句改了表要跟著
{
  const a = ws.indexOf('  const PAIR_GET = '), b = ws.indexOf('  const PAIR_NOCODE = '), n1 = ws.indexOf('\n', b), c = ws.indexOf('  const PAIR_L = ['), d = ws.indexOf('  function cdLeft() {');
  const sb = { L: 'en', askLang: () => sb.L, S: {}, fpWin: () => false, navigator: { platform: 'x' } }; vm.createContext(sb);
  const mid = ws.slice(a, b).replace(/\n  const pairMac = [^\n]*\n  const pairSay = [^\n]*\n/, '\n').replace(/\n  const pairWaitSay = [^\n]*\n/, '\n');
  vm.runInContext(mid + ws.slice(b, n1 + 1) + ws.slice(c, d) + '\nthis.X = { PAIR_L, pairL, PAIR_GET, PAIR_NOCODE };', sb); const X = sb.X;
  ok(X.PAIR_L.length >= 44 && X.PAIR_L.every((r) => r.length === 4 && r.every((x) => typeof x === 'string' && x.length > 0) && !/[一-鿿]/.test(r[1]) && !/[가-힣]/.test(r[2])), 'reason: pair_words_four_languages ' + X.PAIR_L.length);
  // 表裡的中文原句,頁面別處真的有(不然翻了也用不到)
  const rest = ws.slice(0, c) + ws.slice(d);
  const gone = X.PAIR_L.map((r) => r[0]).filter((k) => !rest.includes(k) && !rest.includes(k.replace(/^>|<\/button>$/g, '')) && !/^這組碼|^被 AIB|^,拿|^配對已(過期|取消),/.test(k)); // 後兩句是程式拼起來的:下一行另查拼法還在
  ok(rest.includes("msg: '配對' + (st.state === 'expired' ? '已過期' : '已取消') + ',請重新輸入配對碼'"), 'reason: pair_composed_words_changed');
  ok(gone.length === 0, 'reason: pair_words_source_gone ' + gone.join(' | '));
  { // 6770f A4(c2f0b FINDINGS-andywin-nowin A4;aibd 側 216d5 回 401 reason / retry_hms / next_hms):被撤的配對照原因說、限流寫幾點,四語;沒帶或不認得照舊
    const cut = (head, end) => { const i = ws.indexOf(head); return ws.slice(i, ws.indexOf(end, i) + end.length); };
    vm.runInContext(cut('  const epHms = (x) =>', ';\n') + cut('  const PAIR_END = {', '};\n') + cut('  const PAIR_END_WIN = [', '];\n') + cut('  function pairEndMsg(e, dflt) {', '\n  }\n') + '\nthis.E = pairEndMsg;', sb);
    const D = '這個配對已失效,請重新輸入配對碼', E = (b) => sb.E({ status: 401, body: b }, D);
    const lim = E({ reason: 'pair_touch_limited', retry_hms: '18:16:23', next_hms: ['18:16:23', '18:21:05'] }), lim0 = E({ reason: 'pair_touch_limited' }), can = E({ reason: 'user_cancel' }), fg = E({ reason: 'pair_touch_timeout' });
    ok(lim === '剛才確認太多次,這次沒配對成;18:16 後再打開一次 AIB' && lim0 === '剛才確認太多次,這次沒配對成;晚點再打開一次 AIB' && can.startsWith('確認視窗按了取消') && fg.startsWith('確認視窗等到時間到') && E({ reason: 'not_foreground' }) === D && E({}) === D && E({ reason: 'zz' }) === D && sb.E(null, D) === D, 'reason: pair_end_reason_words ' + lim);
    sb.L = 'en'; const en = [lim, lim0, can, fg, E({ reason: 'pair_touch_busy' }), E({ reason: 'pair_touch_cooling' })].map((t) => X.pairL(t)); sb.L = 'ja'; const ja = X.pairL(lim); sb.L = 'en';
    ok(en[0] === 'Too many confirmations just now; this pairing did not go through; open AIB again after 18:16' && en.every((t) => !/[一-鿿]/.test(t)) && !ja.includes('這次沒配對成') && ja.includes('18:16 以降にもう一度 AIB を開いてください'), 'reason: pair_end_four_languages ' + en.join(' | ') + ' | ' + ja);
    { const x = Math.floor(Date.now() / 1000) + 900, d = new Date(x * 1000), hm = String(d.getHours()).padStart(2, '0') + ':' + String(d.getMinutes()).padStart(2, '0');
      ok(E({ reason: 'pair_touch_limited', retry_at: x }) === '剛才確認太多次,這次沒配對成;' + hm + ' 後再打開一次 AIB' && E({ reason: 'pair_touch_limited', retry_at: x, next_at: [x + 60] }).endsWith(';' + new Date((x + 60) * 1000).toTimeString().slice(0, 5) + ' 後再打開一次 AIB'), 'reason: pair_end_times_from_seconds'); } // c2f0b M1
    sb.fpWin = () => true; const tw = E({ reason: 'pair_touch_timeout' }); sb.fpWin = () => false; const tm = E({ reason: 'pair_touch_timeout' });
    const STALE = ';桌面上若還留著已過期的 Windows Hello 窗(按了也不算),先按它的「取消」,再打開一次 AIB';
    ok(tw === tm + ';沒看到視窗?看工作列的「Windows 安全性」或按 Alt+Tab' + STALE && !tm.includes('Alt+Tab') && !tm.includes('Hello'), 'reason: pair_end_timeout_win ' + tw); // c2f0b N3 + F-e2
    { sb.fpWin = () => true; const bw = E({ reason: 'pair_touch_busy' }); sb.fpWin = () => false; const bm = E({ reason: 'pair_touch_busy' }); const lim = (sb.fpWin = () => true, E({ reason: 'pair_touch_cooling' })); sb.fpWin = () => false;
      ok(bw === bm + ';沒看到視窗?看工作列的「Windows 安全性」或按 Alt+Tab' + STALE && bm === '已經有一個確認視窗開著,這次沒配對成;先回那一個,或按取消關掉它再打開一次 AIB' && !bm.includes('Hello') && !lim.includes('Hello'), 'reason: f_e2_busy_win_says_cancel_stale_window ' + bw); // + 3e53b #924 N2:busy 兩平台都教按取消
      const L0 = sb.L, out = {}; for (const l of ['en', 'ja', 'ko']) { sb.L = l; out[l] = X.pairL(bw); } sb.L = L0;
      ok(!/[一-鿿]/.test(out.en) && !/[一-鿿]/.test(out.ko) && !/(桌面|已過期|按了也不算|再打開)/.test(out.ja) && out.en.includes('Cancel') && out.ja.includes('キャンセル') && out.ko.includes('취소'), 'reason: f_e2_busy_win_four_languages ' + JSON.stringify(out)); } // F-e2
    { sb.fpWin = () => true; const tw2 = E({ reason: 'pair_touch_timeout' }); sb.fpWin = () => false; const L0 = sb.L, out = {}; for (const l of ['en', 'ja', 'ko']) { sb.L = l; out[l] = X.pairL(tw2); } sb.L = L0;
      ok(!/[一-鿿]/.test(out.en) && !/[一-鿿]/.test(out.ko) && !/(這次|視窗|工作列|沒看到|再打開)/.test(out.ja) && out.en.includes('Alt+Tab') && out.en.includes('timed out'), 'reason: pair_end_timeout_win_four_languages ' + JSON.stringify(out)); } // c2f0b N5
    { // 08de5 FINDING-andywin-pair-hello-still-open(3e53b M):Hello 舊窗還開著 ⇒ 說窗還開著;Windows 上窗開著 / 忙 / 逾時都加去哪找窗,Mac 不加;四語
      const H = ';沒看到視窗?看工作列的「Windows 安全性」或按 Alt+Tab';
      sb.fpWin = () => false; const so = E({ reason: 'owner_window_still_open' }), bz = E({ reason: 'pair_touch_busy' });
      sb.fpWin = () => true; const sow = E({ reason: 'owner_window_still_open' }), bzw = E({ reason: 'pair_touch_busy' }); sb.fpWin = () => false;
      ok(so.startsWith('有一個確認視窗還開著') && !so.includes('Alt+Tab') && sow === so + H && !sow.includes('已過期') && bzw.startsWith(bz + H), 'reason: pair_end_still_open ' + sow); // F-e2:still_open 原句已教按取消,不再接過期窗那句
      const L0 = sb.L, out = {}; for (const l of ['en', 'ja', 'ko']) { sb.L = l; out[l] = X.pairL(sow); } sb.L = L0;
      ok(!/[一-鿿]/.test(out.en) && !/[一-鿿]/.test(out.ko) && !/(這次|視窗|工作列|沒看到|再打開|還開著)/.test(out.ja) && out.en.includes('still open') && out.en.includes('Alt+Tab'), 'reason: pair_end_still_open_four_languages ' + JSON.stringify(out));
    }
    ok(ws.includes("msg: pairEndMsg(e, '這個配對已失效,請重新輸入配對碼')"), 'reason: pair_end_wired');
  }
  { // 6770f A2(c2f0b FINDINGS-andywin-nowin A2):Windows 上窗可能在後面 ⇒ 配對等待框、本人確認卡、啟動進度都說去哪找;Mac 不出
    const W = '沒看到視窗?看工作列的「Windows 安全性」或按 Alt+Tab';
    ok(ws.includes("<p>" + W + "。</p>']]; // 6770f A2") && ws.includes("視窗可能在其他視窗後面。${(typeof fpWin === 'function' && fpWin()) ? '" + W + "。' : ''}</div>"), 'reason: a2_window_behind_wired');
  }
  const page = '<h2>配對這一頁</h2><p>' + X.PAIR_GET + '</p><label> 在這一頁確認就好</label><button type="submit" class="go" >配對</button><p>這組碼還剩 42 秒</p><p class="st">確認後這一頁自己會打開(30 秒內)。</p>' + X.PAIR_NOCODE + '<p>這組碼過期了,等 AIB 換一組新的…</p>';
  for (const [l, want] of [['en', 'Pair this page'], ['ja', 'このページをペアリング'], ['ko', '이 페이지 페어링']]) { sb.L = l; const o = X.pairL(page); ok(o.includes(want) && !/配對這一頁|打開 AIB,它|在這一頁確認就好|>配對</.test(o) && o.includes('42') && o.includes('30'), 'reason: pair_page_translated ' + l + ' ' + o.slice(0, 200)); }
  sb.L = 'en'; ok(!/[一-鿿]/.test(X.pairL(page)), 'reason: pair_page_left_chinese ' + X.pairL(page));
  sb.L = 'zh-TW'; ok(X.pairL(page) === page, 'reason: pair_zh_changed');
  ok(ws.includes("typeof askLang === 'function' ? askLang() : '']);") && ws.includes('return pairL(pairSay(`<form class="pairbox"') && ws.includes('return pairL(`<div class="pairbox">${bootBar()') && !ws.includes('或回母體再按一次「打開」)\''), 'reason: pair_translate_not_wired');
}

// §28 D9 頁面不叫人開終端機(519d0 DECISION-council-driveweb r1;1a93b PREREAD-d9-noterminal)
// 對人文字(非註解行)出現「終端機 / terminal / ターミナル / 터미널」只准在白名單:甲1 配對(甲2 開席登入 11-26 拿掉:改接重新登入卡)
{
  // 11-29 Andy 08:39 / 08:50:白名單縮到只剩開發配對通道(aibd 回報 channel = terminal-unverified)那幾句;拿碼的「在終端機打 aib web / aibd ctl web」已拿掉
  const allow = [/^  const PAIR_WAIT_TERM = '<h2>到終端機確認<\/h2><p>終端機會顯示同一組短碼,一樣就在終端機按 <b>y<\/b>。<\/p>';$/, /chan === 'terminal-unverified' \? \(t\) => t\.split\(PAIR_WAIT_MAC\)\.join\(PAIR_WAIT_TERM\)/, /chan === 'terminal-unverified' \? '等你在終端機按 y'/];
  const bad = [];
  for (const f of ['ws.js', 'app.js', 'copy.js', 'tree.js', 'index.html']) {
    read('apps/web/dist/' + f).split('\n').forEach((l, i) => {
      const t = l.trimStart(); if (/^(\/\/|\*|\/\*|<!--)/.test(t)) return;
      const cut = l.indexOf(' // '), code = cut < 0 ? l : l.slice(0, cut);
      if (/終端機|terminal|ターミナル|터미널/i.test(code) && !allow.some((r) => r.test(code))) bad.push(f + ':' + (i + 1));
    });
  }
  ok(bad.length === 0, 'reason: page_sends_people_to_terminal ' + bad.join(' '));
}

// §29 送出框上方待審條(519d0 總帳 #7,MOCK-composer-inbox-519d0-1121;6f1cb 11-21)
{
  const a = ws.indexOf('// 送出框上方的待審條'), z = ws.indexOf('// ---------- 總收件匣(第 1 期');
  ok(a > 0 && z > a, 'reason: cinb_block_missing');
  const seg = ws.slice(a, z);
  // 分類:被擋 > 急(只看 aibd level)> 等你決定(held_human)> 一般
  const km = seg.match(/const cinbKind = (\(m\) => [^\n]*);/);
  ok(km, 'reason: cinb_kind_missing');
  const kind = eval(km[1]);
  ok(kind({ blocked: { reason: 'x' }, level: 'urgent', held_human: true }) === 'blk', 'reason: cinb_blocked_not_first');
  ok(kind({ level: 'urgent', held_human: true }) === 'urg' && kind({ first_line: '急!', held_human: false }) === 'say', 'reason: cinb_urgent_not_from_level');
  ok(kind({ held_human: true }) === 'ask' && kind({}) === 'say', 'reason: cinb_ask_not_held_human');
  // 只算跟眼前這席有關、沒結的;同一個來源 S.inbox
  ok(/const demo = false, R = S\.inbox \? S\.inbox\.rows \|\| \[\] : \[\];/.test(seg) && !ws.includes('cinbDemo') && !ws.includes('示意:要先做哪一件'), 'reason: cinb_not_same_source');
  ok(/R\.filter\(\(m\) => !m\.done_at && !m\.superseded_by && \(cinbId\(m\.to_seat\) === s\.seat_id \|\| cinbId\(m\.from_seat\) === s\.seat_id\)\)/.test(seg), 'reason: cinb_not_only_this_seat');
  // 沒信整條收起;點開最多 5 列,其餘到待審區
  ok(/if \(!L\.length\) return '';/.test(seg), 'reason: cinb_shown_when_empty');
  ok(/L\.slice\(0, 5\)/.test(seg) && /L\.length > 5 \?[^\n]*data-inbox="1"/.test(seg), 'reason: cinb_list_not_five');
  // 示意列標示意、答案不送
  ok(/\$\{demo \? '<span class="pvdemo"/.test(seg), 'reason: cinb_demo_not_marked');
  ok(/if \(A\.demo\) \{ say\([^\n]*return false; \}/.test(seg), 'reason: cinb_demo_answer_sent');
  // 在下面回答 ⇒ 橘色正在回條;送出寫回出題的席、那封信的串
  ok(/正在回 \$\{esc\(A\.who\)\} 的題目/.test(seg) && /data-cinbx="1">✕ 改回對話/.test(seg), 'reason: cinb_ctx_bar_missing');
  ok(/act\('message_send', \{ to_seat: to, [^\n]*thread_id: A\.re \? threadId\(S\.me, to\) : A\.tid \|\| threadId\(S\.me, A\.from\)/.test(seg), 'reason: cinb_answer_not_written_back');
  ok(/if \(kind === 'seat' && S\.cinbAns && S\.cinbAns\.seat === S\.mode\) \{ if \(await cinbAnswer\(text\)\)/.test(ws), 'reason: cinb_send_ignores_answer_mode');
  // 回答模式送出後不可再當一般對話送給這席(6f1cb 實測抓到:示意答案還是以「已送出」寄出)
  ok(/S\.drafts\[S\.mode\] = ''; \}\n      else if \(kind === 'seat'\) \{ say\(await sendSeat\(S\.mode, text\)\);/.test(ws), 'reason: cinb_answer_also_sent_as_chat');
  // 5d33a L1:改寄給原收件席(m.to_seat),不是寄回這席自己
  ok(/const to = String\(m\.to_seat \|\| ''\), id = cinbId\(to\);/.test(ws) && /id !== S\.mode\) \{ S\.cinbAns = \{ seat: S\.mode, id: m\.id, re: true, to,/.test(ws), 'reason: cinb_resend_not_to_recipient');
  ok(/const to = A\.re \? A\.to : A\.from;/.test(seg) && /act\('message_send', \{ to_seat: to,/.test(seg), 'reason: cinb_resend_sent_to_sender');
  // 掛在單席送出框正上方
  ok(/\$\{cinbStrip\(s\)\}\$\{cinbCtx\(s\)\}\$\{chatTools\(\)\}<div class="send"><textarea class="inp" id="inp" rows="2" maxlength="32768" placeholder="只對 @/.test(ws), 'reason: cinb_not_above_composer');
  // 色:急紅 / 等你決定橘 / 一般淡金 / 被擋灰
  const css = fs.readFileSync(path.join(__dirname, '../dist/ws.css'), 'utf8');
  ok(/\.cpill\.curg\{background:var\(--red\)/.test(css) && /\.cpill\.cask\{background:var\(--orange\)/.test(css) && /\.ck\.csay\{background:var\(--gold2\)\}/.test(css) && /\.ck\.cblk\{background:#77777f\}/.test(css), 'reason: cinb_colors');
}

// §30 收據刀拒絕與頁卡三欄(f1fae 20:3x,aibd 片 6a5f2e0e44)
{
  const why = (ws.split("const RCP_WHY = {")[1] || "").split("\n  };")[0];
  ok(/knives_refused: '測試機那邊從這個頭讀到的刀/.test(why), "receipt_request knives_refused has words");
  const rs = (ws.split("const RCP_REASON = {")[1] || "").split("\n")[0];
  ok(/knives_refused: '/.test(rs) && /\^knives_refused:/.test(ws), "knives_refused as a red reason has words, sub-forms too");
  const kc = (ws.split("const rcpKnifeCard = (x) =>")[1] || "").split("\n")[0];
  ok(/x\.knives_n != null/.test(kc) && /x\.knife_reader/.test(kc) && /x\.base/.test(kc) && /\[0-9a-f\]\{7,40\}/.test(kc), "card shows knives_n / knife_reader / base only when given");
  ok(/\$\{esc\(rcpKnifeCard\(x\)\)\}/.test(ws) && /排了收據' \+ h12 \+ \(p\.host[^\n]*\+ rcpKnifeCard\(p\)/.test(ws), "receipt row and requested event show the three fields, escaped");
}

// §31 搬進舊席列出帶著的派工信(0eed7 VERIFY-integ3 r1 M4)
{
  const mm = (ws.split("async function moveMine(")[1] || "").split("\n  }\n")[0];
  ok(/Array\.isArray\(r\.letters\)/.test(mm) && /\/api\/v1\/inbox\?scope=all/.test(mm), "uses aibd letters when given, else rereads the inbox");
  ok(/cinbId\(m\.to_seat\) !== id/.test(mm) && /m\.done_at \|\| m\.superseded_by/.test(mm), "only open letters to this seat, other seats not listed");
  ok(/m\.dm_to && String\(m\.dm_to\) !== code/.test(mm) && /\[0-9a-z_-\]\*/.test(mm), "checks the old code and the arrow target");
  ok(/MOVE_DISP = \/\^\\s\*派工/.test(ws), "only letters whose first line is 派工:");
  const mh = (ws.split("function moveMineHtml(M)")[1] || "").split("\n  }\n")[0];
  ok(/這些是你的/.test(mh) && /esc\(m\.line/.test(mh) && /esc\(m\.id/.test(mh) && /還沒給信的清單/.test(mh), "says these are yours, escaped, and says when AIB gives no list");
  ok(/m\.dispatch === true/.test(mm) && /L\.filter\(\(m\) => m\.ok\)/.test(mh) && /寫著派工、寄件權還沒核/.test(mh) && /m\.ask === true \|\| m\.ok/.test(mm) && /esc\(who\(m\)\)/.test(mh), "only letters AIB marks dispatch:true are yours; the rest show the sender, not checked (5d33a r9 L2)");
  ok(/S\.moveMsg\.mine = await moveMine\(id, code, r\); render\(\);/.test(ws), "draws the list as soon as it arrives (5d33a r9 L1)");
  ok(/m\.from\.slice\(0, 40\) \+ '\(1\.x 自稱\)'/.test(mh), "a 1.x sender label is marked as self-claimed (5d33a r11 N2)");
  ok(/data-movemsg>\$\{esc\(S\.moveMsg\.text\)\}\$\{moveMineHtml\(S\.moveMsg\)\}/.test(ws), "shown under the move message");
}

// §32 自動推進面板讀 a9136 D7b 的 drive 物件(db36219e9f)
{
  const dl = (ws.split("function drvLists(st) {")[1] || "").split("\n  }\n")[0];
  ok(/st\.drive === null \? null/.test(dl) && /none: true/.test(dl), "drive = null shows there is no drive ledger here");
  ok(/x\.first_line/.test(dl) && /x\.at_ms != null/.test(dl) && /n\.why_now/.test(dl) && /b\.owner/.test(dl) && /d\.next_complete !== false/.test(dl), "reads next / dispatch / blockers in the D7b shape");
  ok(/queued: '', handed: ''/.test(ws) && /partial:/.test(dl) && /const known = r\.real \? !r\.partial :/.test(ws) && /queued: '已排進信件帳', handed: '已交 AIB 寄'/.test(ws), "queued / handed are not 送到 (a9136 21:58): all four marks stay unknown, the row says 已排進信件帳 / 已交 AIB 寄");
  ok(/這台沒有自動推進的帳/.test(ws) && /只列到一部分/.test(ws), "says when the list is partial or there is no ledger");
  ok(/Object\.hasOwn\(DRV_STAGE_IN, String\(x\.stage/.test(dl) && !/\?\? 'sent'/.test(dl) && /Object\.hasOwn\(DRV_STAGE_WORD, r\.raw\)/.test(ws) && /'不明'/.test(ws), "a stage not in the table is 不明, never 送到 (5d33a r13 N2)");
}

// §33 中文輸入法還沒選完字就被送出(Andy 11-22 第二次;9918e 派工;5d33a REVIEW-ime 44a5658a07 M1 / L1–L3 / N1):
// 用合成的 composition 事件跑 ws.js 的 IME 區塊。Date.now() 與事件的 timeStamp 分開撥,量得出用的是哪一個
{
  const blk = (ws.split('// IME-BEGIN')[1] || '').split('// IME-END')[0].replace(/^[^\n]*\n/, '');
  ok(blk.length > 200, 'reason: ime_block_missing');
  const clock = { t: 1000000 };
  const timers = [];
  const doc = { activeElement: null };
  const root = new EventTarget();
  root.contains = (x) => x === 'inp';
  const ctx = vm.createContext({ Date: { now: () => clock.t }, setTimeout: (f, ms) => timers.push({ f, at: clock.t + ms }), document: doc, E2: { at: 0 } });
  vm.runInContext(blk + '\nthis.IME = IME; this.imeBusy = imeBusy; this.imeHold = imeHold; this.imeWire = imeWire; this.IME_GAP = IME_GAP; this.IME_MAX = IME_MAX;', ctx);
  let drawn = 0;
  const render = () => { if (ctx.imeHold(root)) return; drawn++; };
  ctx.imeWire(root, render);
  class TE extends Event { constructor(type, ts) { super(type); this.ts = ts; } get timeStamp() { return this.ts; } }
  const fire = (type, ts) => root.dispatchEvent(new TE(type, ts == null ? clock.t : ts));
  const runTimers = () => { for (const x of timers.splice(0)) if (x.at <= clock.t) x.f(); else timers.push(x); };
  const enter = (ts) => ({ key: 'Enter', isComposing: false, keyCode: 13, timeStamp: ts == null ? clock.t : ts });
  doc.activeElement = 'inp';
  // 路 1:瀏覽器在選字後補的那個 isComposing=false 的 Enter 不算;連按兩次的計時從組字開始 / 結束後重算
  ctx.E2.at = clock.t;
  fire('compositionstart');
  ok(ctx.E2.at === 0, 'reason: ime_double_enter_clock_not_reset_at_start');
  ok(ctx.imeBusy(enter()), 'reason: ime_enter_while_composing_counts');
  clock.t += 300; ctx.E2.at = clock.t; fire('compositionend');
  ok(ctx.E2.at === 0, 'reason: ime_double_enter_clock_not_reset_at_end');
  const endTs = clock.t;
  ok(ctx.imeBusy(enter(endTs + 10)), 'reason: ime_enter_right_after_compositionend_counts');
  // L2:中間夾一次長重畫(Date.now 已過 500 ms),事件自己的 timeStamp 只差 10 ms ⇒ 仍不算
  clock.t += 500;
  ok(ctx.imeBusy(enter(endTs + 10)), 'reason: ime_gap_measured_by_wall_clock');
  ok(!ctx.imeBusy(enter(endTs + ctx.IME_GAP)), 'reason: ime_enter_blocked_forever');
  ok(ctx.imeBusy({ key: 'Enter', isComposing: true, keyCode: 13, timeStamp: clock.t + 1e6 }) && ctx.imeBusy({ key: 'Enter', isComposing: false, keyCode: 229, timeStamp: clock.t + 1e6 }), 'reason: ime_browser_flags_ignored');
  // 路 2:組字中重畫不換掉輸入框;組字結束後過 IME_GAP 才補畫一次(L1:先跑一次計時器,斷言還沒補畫、排的延遲 = IME_GAP)
  drawn = 0;
  fire('compositionstart');
  render(); render();
  ok(drawn === 0, 'reason: ime_render_replaces_input_while_composing');
  clock.t += 200; fire('compositionend');
  ok(timers.length === 1 && timers[0].at - clock.t === ctx.IME_GAP, 'reason: ime_redraw_delay_not_gap');
  runTimers();
  ok(drawn === 0, 'reason: ime_redraw_before_final_text');
  clock.t += ctx.IME_GAP; runTimers();
  ok(drawn === 1, 'reason: ime_held_render_never_redrawn');
  // 組字卡住不能把畫面永遠凍住:焦點已不在頁面裡、或超過上限
  fire('compositionstart'); doc.activeElement = 'elsewhere'; render();
  ok(drawn === 2, 'reason: ime_hold_without_focus');
  doc.activeElement = 'inp'; clock.t += ctx.IME_MAX + 1; render();
  ok(drawn === 3, 'reason: ime_hold_forever');
  // L3:卡超過上限也不再擋 Enter
  ok(!ctx.imeBusy(enter(clock.t + 1e6)), 'reason: ime_enter_blocked_after_stuck_composition');
  // 失焦也算組字結束(有些輸入法不送 compositionend)
  ctx.IME.since = clock.t; render(); ok(drawn === 3, 'reason: ime_hold_off');
  fire('focusout'); clock.t += ctx.IME_GAP; runTimers();
  ok(!ctx.IME.on && drawn === 4, 'reason: ime_focusout_not_end');
  // 接上了:render 先問 imeHold;IME 接在 document(事件視窗 dlg 掛在 body,不在 #app,M1);五個 Enter 入口都走 imeBusy
  const rd = (ws.split('  function render() {')[1] || '').slice(0, 300);
  ok(/if \(imeHold\(el\)\) return;/.test(rd), 'reason: render_ignores_ime');
  ok(/imeWire\(document, render\);/.test(ws), 'reason: ime_not_wired');
  ok(/e\.target\.id === 'inp' && !imeBusy\(e\) && !e\.metaKey/.test(ws), 'reason: ime_enter_paths history');
  ok(/e\.target\.dataset\.ansfor && e\.key === 'Enter' && !imeBusy\(e\)\) \{ e\.preventDefault\(\); const b = \(e\.target\.closest/.test(ws), 'reason: ime_enter_paths answer');
  ok(/matches\('\[data-ghnum\]'\) && !imeBusy\(e\)/.test(ws), 'reason: ime_enter_paths pr_number');
  ok(/e\.target\.dataset\.ansfor && e\.key === 'Enter' && !imeBusy\(e\)\) \{ e\.preventDefault\(\); const b = e\.target\.closest\('\.ans'\) && /.test(ws), 'reason: ime_enter_paths dialog_answer');
  ok(!/dataset\.ansfor && e\.key === 'Enter' && !e\.isComposing/.test(ws), 'reason: ime_enter_paths old_check_left');
}

// §34 現行「加一席」S0 修正(2e2cd 11-23 派工;SPEC-ai-partner-open-ebab8-1122 §8 + BRIEF-seatopen-ui-2e2cd-1122 P1 / D2)
{
  const addH = (ws.split('  function addHtml() {')[1] || '').split('\n  }\n')[0];
  const doA = (ws.split('  async function doAdd(onlySnap) {')[1] || '').split('\n  }\n')[0];
  ok(addH.length > 2000 && doA.length > 2000, 'reason: s0_functions_missing');
  // 1. 點品牌不把模式打回安全
  const apLine = (ws.match(/const ap = x\.closest\('\[data-addp\]'\); if \(ap\) \{[^\n]*/) || [''])[0];
  ok(apLine && !/mode/.test(apLine), 'reason: s0_brand_resets_mode');
  // 2. 人格清單回來之前不試上次的人格;回來(拿到或拿不到)才標 personasIn
  ok(/if \(!A\.persona && !A\.personaTried && \(A\.personasIn \|\| \(S\.personaList && S\.personaList\.length\)\)\) \{ A\.personaTried = true;/.test(addH), 'reason: s0_persona_tried_too_early');
  ok(/\n      if \(S\.add\) \{ S\.add\.personasIn = true; render\(\); \}/.test(ws), 'reason: s0_persona_list_arrival_not_marked');
  // 3. 掛在哪一項預設不帶左樹選中的
  ok(/const node = A\.node \|\| '';/.test(addH) && /const node = A\.node \|\| '';/.test(doA) && !/S\.sel/.test(addH) && !/S\.sel/.test(doA), 'reason: s0_node_defaults_to_tree_selection');
  // 4. 開好切到新席
  ok(/await tick\(true\);\n      if \(seat\.seat_id && seatById\(seat\.seat_id\)\) \{ S\.mode = seat\.seat_id; S\.atOpen = false; render\(\); \}/.test(doA), 'reason: s0_stays_on_shared_after_open');
  ok(!/setMode\(seat\.seat_id\)/.test(doA), 'reason: s0_open_note_cleared');
  // 5. 沒倉:跑判斷函式
  const blk = 'function addRepoSec' + (ws.split('  function addRepoSec')[1] || '').split('  const NO_REPO')[0];
  const S5 = { version: { repos: ['ez2-aib'] } };
  const c5 = vm.createContext({ S: S5, inPreview: () => false, repoModes: () => ['dgrs', 'work'], curRepo: (A) => (A.repo && S5.version.repos.includes(A.repo) ? A.repo : '') });
  vm.runInContext(blk + '\nthis.addNoRepo = addNoRepo; this.addRepoSec = addRepoSec;', c5);
  const nr = (A) => c5.addNoRepo(Object.assign({ provider: 'claude' }, A));
  ok(nr({ mode: 'work', repo: '' }) && nr({ mode: 'dgrs', repo: '' }), 'reason: s0_no_repo_not_flagged');
  ok(!nr({ mode: 'work', repo: 'ez2-aib' }) && !nr({ mode: 'dgrs', repo: 'ez2-aib' }), 'reason: s0_repo_chosen_still_flagged');
  ok(!nr({ mode: 'safe', repo: '' }), 'reason: s0_safe_flagged');
  ok(!nr({ mode: 'work', repo: '', withSeat: 'seat_x' }), 'reason: s0_shared_folder_flagged');
  ok(!nr({ mode: 'work', repo: '', provider: 'codex' }), 'reason: s0_codex_flagged');
  S5.version.repos = []; ok(!nr({ mode: 'work', repo: '' }), 'reason: s0_flagged_without_registered_repos'); S5.version.repos = ['ez2-aib'];
  // 5. 第一下只出提醒、再按一次才開;開鈕旁寫字;換倉 / 模式 / 品牌 / 共用資料夾就重來
  ok(/if \(addNoRepo\(A\) && !A\.noRepoAsk\) \{ A\.noRepoAsk = true; return render\(\); \}/.test(doA) && doA.indexOf('addNoRepo(A) && !A.noRepoAsk') < doA.indexOf("fingerAct('seat_open'") && doA.indexOf("fingerAct('seat_open'") > 0, 'reason: s0_no_repo_opens_on_first_click');
  ok(/const NO_REPO = '這一席沒有程式倉,改不了程式';/.test(ws) && /addNoRepo\(A\) \? `<span class="anorepo" role="alert">\$\{esc\(NO_REPO\)\}/.test(addH) && /'確定不用倉,開'/.test(addH), 'reason: s0_no_repo_words_missing');
  for (const k of ['addrepo', 'addm', 'addp', 'addws']) ok(new RegExp("closest\\('\\[data-" + k + "\\]'\\); if \\(\\w+\\) \\{[^\\n]*noRepoAsk = false").test(ws), 'reason: s0_no_repo_ask_not_reset ' + k);
  // 5. 只登記一個倉時預設選它(沒點過「在哪裡改」才套)
  ok(/if \(A\.repo === undefined && addRepoSec\(A\) && addRepos\(\)\.length === 1\) A\.repo = addRepos\(\)\[0\];/.test(addH), 'reason: s0_single_repo_not_preselected');
  ok(/\.adlg \.afoot \.anorepo\{/.test(read('apps/web/dist/ws.css')), 'reason: s0_no_repo_style');
}

// §34b S0 第 6 項:登記倉名字正規化(ebab8 FINDING-reporeg-dash-ebab8-1123;Andy 01:4x 打出 U+2212 被拒)
{
  const blk = 'const REPO_DASH' + (ws.split('  const REPO_DASH')[1] || '').split('  async function repoReg()')[0];
  const c6 = vm.createContext({});
  vm.runInContext(blk + '\nthis.norm = repoNameNorm; this.bad = repoNameBad;', c6);
  const go = (v) => { const n = c6.norm(v).trim(); return [n, c6.bad(n)]; };
  ok(JSON.stringify(go('ez2−aib')) === JSON.stringify(['ez2-aib', '']), 'reason: s0_6_u2212 ' + JSON.stringify(go('ez2−aib')));
  ok(JSON.stringify(go('ｅｚ２－ａｉｂ')) === JSON.stringify(['ez2-aib', '']), 'reason: s0_6_fullwidth');
  ok(JSON.stringify(go('EZ2-Aib')) === JSON.stringify(['ez2-aib', '']), 'reason: s0_6_upper');
  for (const d of ['‐', '‑', '‒', '–', '—', '－']) ok(go('a' + d + 'b')[0] === 'a-b', 'reason: s0_6_dash ' + d.codePointAt(0).toString(16));
  ok(go('ez2_aib')[1] === '第 4 個字「_」不能用', 'reason: s0_6_bad_names_char ' + go('ez2_aib')[1]);
  ok(go('ez2 aib')[1] === '第 4 個字「 」是空白,不能用' && go('')[1] === '名字是空的' && /最多 40 個字/.test(go('a'.repeat(41))[1]), 'reason: s0_6_bad_other');
  const rr = (ws.split('  async function repoReg() {')[1] || '').slice(0, 600);
  ok(/const name = repoNameNorm\(F\.name\)\.trim\(\)/.test(rr) && /F\.name = name;/.test(rr) && /const bad = repoNameBad\(name\); if \(bad\) \{ F\.msg = bad \+ ';' \+ REPO_WHY\.name;/.test(rr), 'reason: s0_6_submit_not_normalized');
  ok(/e\.target\.dataset\.addrf === 'name' && !e\.isComposing\) \{ const t = e\.target, v = repoNameNorm\(t\.value\);/.test(ws), 'reason: s0_6_field_not_normalized');
}
// §35 S1 新增 AI 夥伴(2e2cd 11-23,能看;SPEC-ai-partner-open-ebab8-1122 r1 + DECISION-council-aipartner-ebab8-1122 r1)
{
  const addH = (ws.split('  function addHtml() {')[1] || '').split('\n  }\n')[0];
  // 用字:標題、入口、存哪裡(不是存那裡)、三種模式與危險程度、沒有刻度、沒有管理主機
  ok(/aria-label="新增 AI 夥伴">\n      <div class="ah"><h3>新增 AI 夥伴(<small>|<\/h3>)/.test(addH) && !/<h3>加一席<\/h3>/.test(ws), 'reason: s1_title');
  ok(/data-add="1" title="新增 AI 夥伴">\+ AI 夥伴\$\{netDot\(\)\}<\/button>/.test(ws), 'reason: s1_entry');
  ok(/'存哪裡'/.test(addH) && !/存那裡/.test(ws), 'reason: s1_where_word');
  ok(/<b>討論研究<\/b><\/span><i>[^<]*<\/i><em class="adang d1">危險程度:低<\/em>/.test(addH) && /<em class="adang d2">危險程度:中<\/em>/.test(addH) && /<em class="adang d4">危險程度:最高<\/em>/.test(addH), 'reason: s1_mode_danger');
  // ebab8 11-23 03:20(蓋過 S1 的「不出管理主機」):四顆都畫;S2 區塊外只有那顆灰的(這一版還沒有),能開時由 S2 的 hsModeBtn 換上
  const noS2 = ws.replace(/ {2}\/\/ -{10} S2 管理主機[\s\S]*?(?= {2}\/\/ -{10} S3 權限模板)/, '');
  ok(noS2.length < ws.length - 8000 && !/共 4 種/.test(ws) && /<button type="button" class="amd off" data-addm="host" disabled aria-disabled="true">[^\n]*這一版還沒有/.test(noS2) && (noS2.match(/data-addm="host"/g) || []).length === 1, 'reason: s1_host_mode_or_scale_shown');
  // 由上而下:接回 → 最近 / 大分類 → 帶出的設定 → 開;還沒選方案不能開
  ok(/\$\{apBack\(A\)\}\$\{apTop\(A\)\}\$\{set\}/.test(addH) && /disabled.*!A\.plan|!A\.plan \? 'disabled'/.test(addH) || /A\.busy \|\| !pv \|\| !A\.plan \|\| tpGrey \? 'disabled' : ''/.test(addH), 'reason: s1_order_or_gate');
  for (const k of ['brand', 'mode', 'persona', 'brain', 'role', 'node', 'ho']) ok(new RegExp("apRow\\(A, '" + k + "', ").test(addH), 'reason: s1_row_missing ' + k);
  ok(/repoBlk\.trim\(\) \? apRow\(A, 'repo', '存哪裡'/.test(addH), 'reason: s1_row_missing repo');
  ok(/'專注已有專案', esc\(nodeT \|\| node \|\| '不指定'\)/.test(addH), 'reason: s1_node_default_word');
  // 方案資料:只用三種模式,不帶專案項目;跑 apPick
  const blk = (ws.split('  const APS = ')[1] || '').split('  function apCounts()')[0];
  const store = {};
  const ctx = vm.createContext({ localStorage: { getItem: (k) => store[k] || null, setItem: (k, v) => { store[k] = String(v); } }, personas: () => [['u1', '研究專家甲'], ['u2', '頁面工程師乙']], brainPreselect: (A) => { A.brain = 'b_' + A.persona; }, idem: () => 'k', personaHasBrain: (u) => u === 'u3', personaBuiltin: (u) => u === 'aib000', pbW: () => ['AIB 夥伴', '內建'], esc: (x) => String(x) });
  ctx.S = { seats: [], personaList: [] }; ctx.isArch = (x) => x.state === 'archived'; ctx.providers = () => [{ key: 'claude', open: true }];
  vm.runInContext('const APS = ' + blk + '\nthis.AP_CATS = AP_CATS; this.apPick = apPick; this.apRecent = apRecent; this.apRecentSave = apRecentSave; this.apPersonaSum = apPersonaSum; this.apPkN = apPkN; this.apFirstDefaults = apFirstDefaults;', ctx);
  const modes = new Set(); for (const C of ctx.AP_CATS) for (const p of C.subs) { modes.add(p.mode); ok(!('node' in p), 'reason: s1_plan_carries_node ' + p.name); }
  ok([...modes].every((m) => ['safe', 'work', 'dgrs', ''].includes(m)), 'reason: s1_plan_mode_not_existing');
  ok(ctx.AP_CATS.length === 12 && ctx.AP_CATS.some((C) => C.back) && ctx.AP_CATS.some((C) => C.id === 'custom'), 'reason: s1_twelve_categories');
  const A = { node: '', mode: 'safe' };
  ctx.apPick(A, 'research:0');
  ok(A.plan === 'research:0' && A.mode === 'safe' && A.persona === 'u1' && A.brain === 'b_u1' && A.node === '', 'reason: s1_pick_fills');
  ctx.apPick(A, 'sens:0');
  ok(A.brain === '' && A.brainTouched === true, 'reason: s1_sensitive_takes_brain');
  ctx.apPick(A, 'video:2');
  ok(A.persona === '' && A.pkMiss === '1' && ctx.apPersonaSum(A, '') === '這台沒有這個方案配的人格,請自己選', 'reason: s1_missing_persona_not_said');
  // ebab8 / f163c 12:16(客戶截圖「找不到「唐僧」」):清單只有內建那張 ⇒ 每個方案都選好內建、人格列與方案上都不出任何 pk 字
  { const keep = ctx.personas; ctx.personas = () => [['aib000', 'AIB 夥伴']];
    const pks = new Set(); let n = 0;
    ctx.AP_CATS.forEach((C) => C.subs.forEach((p, i) => { if (!p.pk || C.id === 'custom' || C.back) return; pks.add(p.pk); n++;
      const B = { node: '', mode: 'safe' }; ctx.apPick(B, C.id + ':' + i);
      const sum = ctx.apPersonaSum(B, B.persona === 'aib000' ? 'AIB 夥伴' : ''), tag = ctx.apPkN(p);
      ok(B.persona === 'aib000' && !B.pkMiss && !sum.includes(p.pk) && !tag.includes(p.pk) && /AIB 夥伴/.test(tag), 'reason: s1_builtin_not_fallback_or_pk_shown ' + C.id + ':' + i + ' ' + sum + ' ' + tag); }));
    ok(n >= 30 && pks.size >= 28, 'reason: s1_pk_plans_count ' + n + ' ' + pks.size);
    ctx.personas = () => []; const Z = { node: '', mode: 'safe' }; ctx.apPick(Z, 'life:0'); ok(Z.persona === '' && !ctx.apPersonaSum(Z, '').includes('唐僧') && !ctx.apPkN({ pk: '唐僧' }).includes('唐僧'), 'reason: s1_no_persona_names_pk');
    ctx.personas = keep; }
  // ebab8 12:20:新機第一次打開(只有內建人格、沒有席)⇒ 全部選好,只要按「開」;有席或有別的人格就不動
  { const keep = ctx.personas; ctx.personas = () => [['aib000', 'AIB 夥伴']]; ctx.S.personaList = [['aib000', 'AIB 夥伴']]; ctx.S.seats = [];
    const F1 = { node: '', mode: 'work', provider: '', persona: '', role: 'author', brain: 'b1' };
    ok(ctx.apFirstDefaults(F1) === true && F1.plan === 'life:0' && F1.persona === 'aib000' && F1.provider === 'claude' && F1.mode === 'safe' && F1.brain === '' && F1.role === '' && !F1.pkMiss, 'reason: first_open_not_defaulted ' + JSON.stringify(F1));
    ok(ctx.apFirstDefaults(F1) === false, 'reason: first_open_defaults_twice');
    ctx.S.seats = [{ seat_id: 's1', state: 'active' }]; ok(ctx.apFirstDefaults({ node: '' }) === false, 'reason: first_open_defaults_with_seats');
    ctx.S.seats = [{ seat_id: 's1', state: 'archived' }]; ok(ctx.apFirstDefaults({ node: '' }) === true, 'reason: first_open_archived_seat_blocks');
    ctx.S.seats = []; ctx.S.personaList = [['aib000', 'AIB 夥伴'], ['p2', '別的']]; ok(ctx.apFirstDefaults({ node: '' }) === false, 'reason: first_open_defaults_with_other_personas');
    ctx.S.personaList = [['p9', '別的']]; ok(ctx.apFirstDefaults({ node: '' }) === false, 'reason: first_open_defaults_without_builtin');
    ctx.personas = keep; ctx.S.personaList = []; }
  ok(/if \(x\.closest\('\[data-add\],\[data-startclaude\],\[data-ssopen\]'\)\) \{\n      S\.add = \{ provider: '', mode: 'safe', persona: '', role: '', brain: '', key: idem\(\), autoGo: !!x\.closest\('\[data-startclaude\]'\) \};/.test(ws), 'reason: start_claude_not_wired');
  ok(/if \(A && A\.autoGo && A\.plan && A\.persona && !A\.busy && A\.provider === 'claude'\) \{ A\.autoGo = false; doAdd\(\); \} \}/.test(ws) && /\{ const A = S\.add; if \(A && apFirstDefaults\(A\)\) render\(\);/.test(ws), 'reason: start_claude_not_auto_open');
  ok(/<span class="none">沒有在跑的 2\.0 席<\/span>/.test(ws), 'reason: start_claude_none_label_missing');
  // 只有一席在跑、沒 @ ⇒ 交給那一席;空狀態照實說
  ok(/let T = targets\(text\);\n    \{ const one = soleTarget\(text, T\); if \(one\) T = \[one\]; \}/.test(ws), 'reason: sole_seat_not_default_target');
  // 3e53b L1:實跑 soleTarget —— 沒 @ ⇒ 交給唯一那席;@ 對不上 / 同名歧義 / 兩席 ⇒ 不送
  { const a = ws.indexOf('  const soleSeat = () =>'), b = ws.indexOf('  async function sendShared(text) {');
    const one = { seat_id: 's1', state: 'active' }, two = { seat_id: 's2', state: 'active' };
    const sb = { L: [one], present: () => sb.L, isLegacy: (x) => !!x.legacy, isArch: (x) => x.state === 'archived', targets: { amb: [] } }; vm.createContext(sb);
    vm.runInContext(ws.slice(a, b) + '\nthis.soleTarget = soleTarget;', sb);
    ok(sb.soleTarget('幫我查一下', []) === one, 'reason: sole_target_plain_not_sent');
    ok(sb.soleTarget('@不存在 幫我查', []) === null && sb.soleTarget('@封存的席 你好', []) === null, 'reason: sole_target_wrong_at_still_sent');
    sb.targets.amb = ['同名']; ok(sb.soleTarget('你好', []) === null, 'reason: sole_target_ambiguous_sent'); sb.targets.amb = [];
    sb.L = [one, two]; ok(sb.soleTarget('你好', []) === null, 'reason: sole_target_two_seats_sent');
    sb.L = [one, { seat_id: 's3', state: 'archived' }]; ok(sb.soleTarget('你好', []) === one, 'reason: sole_target_archived_counted');
    ok(sb.soleTarget('你好', [two]) === null, 'reason: sole_target_overrides_at');
    sb.L = [one, { seat_id: 'old', legacy: true }]; ok(sb.soleTarget('你好', []) === null, 'reason: sole_target_ignores_1x_seat');
    sb.L = [{ seat_id: 'old', legacy: true }]; ok(sb.soleTarget('你好', []) === null, 'reason: sole_target_picks_1x_seat'); }
  // 08de5 IFACE-seat-account-order r1:品牌分頁最下面帳號區;開席帶 account_order;排法跟 aibd ordered_with 同一條(共用夾具的 ordered_with 例子)
  lateChecks.push((async () => {
    const FX0 = { book: { accounts: [{ id: 'codex:a1', family: 'codex', label: '工作', method: 'oauth', key_last4: null, added_at: 1795800000 }, { id: 'codex:b2', family: 'codex', label: 'API', method: 'api_key', key_last4: '9xQz', added_at: 1795800100 }, { id: 'claude:c3', family: 'claude', label: '第二', method: 'oauth', key_last4: null, added_at: 1795800200 }], order: { codex: ['codex:first', 'codex:a1', 'codex:b2'] }, seat_order: { s_custom: ['codex:b2', 'codex:first'], s_gone: ['codex:zz', 'codex:a1'] } },
      ordered_with: [{ family: 'codex', seat: null, want: ['codex:first', 'codex:a1', 'codex:b2'] }, { family: 'codex', seat: 's_none', want: ['codex:first', 'codex:a1', 'codex:b2'] }, { family: 'codex', seat: 's_custom', want: ['codex:b2', 'codex:first', 'codex:a1'] }, { family: 'codex', seat: 's_gone', want: ['codex:a1', 'codex:first', 'codex:b2'] }, { family: 'claude', seat: null, want: ['claude:first', 'claude:c3'] }] };
    const fxp = path.join(root, 'crates/aibd/tests/fixtures/seat_acct_order.json');
    if (fs.existsSync(fxp)) { const R = JSON.parse(fs.readFileSync(fxp, 'utf8')); ok(JSON.stringify(R.ordered_with) === JSON.stringify(FX0.ordered_with) && JSON.stringify(R.book.seat_order) === JSON.stringify(FX0.book.seat_order) && JSON.stringify(R.book.order) === JSON.stringify(FX0.book.order), 'reason: seat_order_fixture_drift'); }
    const a0 = ws.indexOf('  // 08de5 IFACE-seat-account-order r1'), a1 = ws.indexOf('  function addHtml() {', a0);
    ok(a0 > 0 && a1 > a0, 'reason: seat_order_slice');
    // acct_list 的樣子:家順序(主帳號在 book.order 裡)
    const acc = (fam) => { const ord = FX0.book.order[fam] || [fam + ':first'].concat(FX0.book.accounts.filter((a) => a.family === fam).map((a) => a.id)); return ord.map((id) => Object.assign({ state: 'ok' }, id.endsWith(':first') ? { id, first: true, method: 'oauth', usage: [{ window: '5h', used_pct: 40, resets_at: 4102455600, observed_at: new Date().toISOString() }] } : FX0.book.accounts.find((a) => a.id === id))); };
    const c = { S: { ar: { d: { plugin_on: true, providers: [{ provider: 'codex', accounts: acc('codex') }, { provider: 'claude', accounts: acc('claude') }, { provider: 'grok', accounts: [{ id: 'grok:first', first: true }] }] } }, add: { provider: 'codex', key: 'k0' } },
      acts: ['acct_list', 'seat_acct_order'], loads: 0, renders: 0, focus: [], esc: (x) => String(x == null ? '' : x).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;'),
      idem: () => 'k' + Math.random(), render: () => { c.renders++; }, arLoad: () => { c.loads++; }, arInUse: () => null, arState: (a) => ({ w: a.state === 'limit' ? '到上限' : '待命', dot: '' }), arHm: (sec) => (sec === 4102455600 ? '03:00' : 'x'),
      CSS: { escape: (x) => x }, document: { querySelector: () => ({ focus: () => c.focus.push(1) }) } };
    c.arHas = (t) => c.acts.includes(t);
    vm.createContext(c); { const r0 = ws.indexOf('  const rgCode = '); vm.runInContext(ws.slice(r0, ws.indexOf('\n', r0)), c); } { const s0 = ws.indexOf('  function arSlot('); vm.runInContext(ws.slice(s0, ws.indexOf('\n  }\n', s0) + 4), c); } // 用頁面真的十格條 // 用頁面真的 rgCode(IFACE r2:開席拒 = 400 invalid_request + reason)
    vm.runInContext(ws.slice(a0, a1) + '\nthis.X = { SO_FAM, SO_ERR, soCan, soErr, soList, soHtml, soSet, soMove, soPut, soOwner, soSeatHtml, soSeatClick, soSaved };', c);
    const X = c.X, ids = (L) => L.map((a) => a.id);
    // 夾具的 ordered_with:沒排 = 預設;排了 = 排到且還在的先,其餘接後;刪掉的不算
    for (const w of FX0.ordered_with) { const so = w.seat && FX0.book.seat_order[w.seat] ? { k: w.family, ids: FX0.book.seat_order[w.seat] } : null; ok(JSON.stringify(ids(X.soList({ so }, w.family))) === JSON.stringify(w.want), 'reason: seat_order_same_as_ordered_with ' + JSON.stringify([w, ids(X.soList({ so }, w.family))])); }
    ok(JSON.stringify(ids(X.soList({ so: { k: 'codex', ids: ['codex:a1', 'codex:a1'] } }, 'codex'))) === '["codex:a1","codex:first","codex:b2"]', 'reason: seat_order_dedup');
    ok(JSON.stringify(ids(X.soList({ so: { k: 'claude', ids: ['codex:b2'] } }, 'codex'))) === '["codex:first","codex:a1","codex:b2"]', 'reason: seat_order_other_brand_ignored');
    // 預設:兩個選項、列出三組、沒有往前往後;照實字
    let h = X.soHtml(c.S.add, 'codex');
    ok(/data-soset="def"[^>]*>跟預設順序/.test(h) && /class="on" aria-checked="true" data-soset="def"/.test(h) && !/data-sogrip/.test(h) && (h.match(/data-sorow=/g) || []).length === 3, 'reason: seat_order_default_view');
    ok(h.includes('排第一不等於替這一席保留額度') && h.includes('API Key 帳號照用量另外計費') && h.includes('Key…9xQz') && h.includes('只有現在這個帳號用完才換;換的時候照順序從第一個能用的挑'), 'reason: seat_order_plain_facts');
    { const r1 = h.slice(h.indexOf('data-sorow="codex:first"'), h.indexOf('data-sorow="codex:a1"')), r3 = h.slice(h.indexOf('data-sorow="codex:b2"'));
      ok(r1.includes('<b>40%</b>') && r1.includes('03:00 重置') && !r1.includes('看不到用量') && r3.includes('<b>—</b>') && r3.includes('這個帳號還沒開過席,看不到用量') && r3.includes('可能另計費') && !r1.includes('可能另計費'), 'reason: seat_order_usage_per_row ' + r1.slice(0, 300)); }
    // 自訂:往前往後;第一個不能往前、最後一個不能往後
    c.S.add.pvTab = 'codex'; X.soSet('own'); h = X.soHtml(c.S.add, 'codex');
    ok(c.S.add.so && c.S.add.so.k === 'codex' && (h.match(/class="evdrag argrip sogrip" role="button" tabindex="0" data-sogrip="/g) || []).length === 3 && h.includes('data-sogrip="codex:first" aria-label="原本的登入,第 1 位,共 3 位;拖曳排序,或按上下鍵"') && !/[↑↓]|data-somv/.test(h) && /class="on" aria-checked="true" data-soset="own"/.test(h), 'reason: seat_order_own_view');
    X.soMove('codex:b2', -1); X.soMove('codex:b2', -1);
    ok(JSON.stringify(ids(X.soList(c.S.add, 'codex'))) === '["codex:b2","codex:first","codex:a1"]' && c.focus.length === 2, 'reason: seat_order_move');
    X.soMove('codex:b2', -1); ok(JSON.stringify(c.S.add.so.ids) === '["codex:b2","codex:first","codex:a1"]', 'reason: seat_order_move_past_top');
    const k1 = c.S.add.key; X.soSet('def'); ok(c.S.add.so === null && c.S.add.key !== k1, 'reason: seat_order_back_to_default');
    // 灰 / 不支援 / 只有一組 / 外掛關 / 舊 aibd
    h = X.soHtml(c.S.add, 'grok'); ok(h.includes('這家還不能加第二個帳號') && !/data-soset/.test(h), 'reason: seat_order_unsupported_brand');
    c.S.ar.d.providers[1].accounts = acc('claude').slice(0, 1); h = X.soHtml(c.S.add, 'claude'); ok(h.includes('到「AI 登入」多加一組帳號後') && !/data-soset/.test(h), 'reason: seat_order_one_account');
    c.S.ar.d.plugin_on = false; h = X.soHtml(c.S.add, 'codex'); ok(h.includes('打開「多帳號接力」') && !/data-soset/.test(h), 'reason: seat_order_plugin_off'); c.S.ar.d.plugin_on = true;
    c.acts = ['acct_list']; ok(X.soHtml(c.S.add, 'codex') === '', 'reason: seat_order_old_aibd_nothing'); c.acts = ['acct_list', 'seat_acct_order'];
    const d0 = c.S.ar.d; c.S.ar.d = null; const l0 = c.loads; h = X.soHtml(c.S.add, 'codex'); ok(h.includes('正在讀這家的帳號') && c.loads === l0 + 1, 'reason: seat_order_loads_accounts'); c.S.ar.d = d0;
    // 拒絕碼都有白話
    ok(['bad_seat_acct_order', 'not_supported', 'seat_order_empty', 'seat_order_too_long', 'seat_order_duplicate', 'order_changed', 'book_not_written'].every((k) => X.soErr({ code: k }) === X.SO_ERR[k] && X.SO_ERR[k]) && X.soErr({ code: 'boom' }) === '', 'reason: seat_order_error_words');
    ok(X.soErr({ status: 400, code: 'invalid_request', reason: 'seat_order_empty' }) === X.SO_ERR.seat_order_empty && X.soErr({ status: 400, code: 'refused', body: { code: 'refused', reason: 'order_changed' } }) === X.SO_ERR.order_changed && X.soErr({ status: 400, code: 'invalid_request', reason: 'persona_missing' }) === '', 'reason: seat_order_reads_reason');
    ok(JSON.stringify(X.SO_FAM) === '["claude","codex"]', 'reason: seat_order_first_version_two_brands');
    // ebab8 22:39 派工 1:已開的席事後改帳號順序(席位「權限模板」那格);存 = seat_acct_order {seat_id, ids|null};存完一定重讀;只 Claude / Codex
    { c.S.seats = [{ seat_id: 's_a', provider: 'codex', state: 'running' }, { seat_id: 's_b', provider: 'codex', state: 'idle' }, { seat_id: 's_c', provider: 'grok' }, { seat_id: 's_x', provider: 'codex', state: 'archived' }, { seat_id: 's_d', provider: 'claude' }];
      c.isArch = (s) => !!s && s.state === 'archived'; c.seatById = (id) => c.S.seats.find((s) => s.seat_id === id); c.errText = (e) => e.message || '錯';
      c.S.ar.d.seat_orders = { s_b: { provider: 'codex', custom: ['codex:b2'], order: ['codex:b2', 'codex:first', 'codex:a1'] }, s_d: { provider: 'codex', custom: ['codex:b2'] } };
      const sent = []; let fail = null; c.act = async (ty, b) => { sent.push([ty, JSON.parse(JSON.stringify(b))]); if (fail) throw fail; if (b.seat_id && b.ids) c.S.ar.d.seat_orders[b.seat_id] = { provider: 'codex', custom: b.ids }; else delete c.S.ar.d.seat_orders[b.seat_id]; return { done: true }; };
      const el = (m) => ({ closest: (sel) => { const k = (/^\[data-([a-z]+)\]$/.exec(sel) || [])[1]; return k && Object.prototype.hasOwnProperty.call(m, k) ? { dataset: { [k]: m[k] } } : null; } });
      const sv = (id) => c.seatById(id);
      let h = X.soSeatHtml(sv('s_a'));
      ok(/<div class="soseat" data-soseat="s_a"><div class="soh"><b>帳號<\/b>/.test(h) && /class="on" aria-checked="true" data-soset="def"/.test(h) && h.includes('改了下次換帳號時生效,不會打斷現在這一輪') && !/data-sosave/.test(h), 'reason: seat_order_seat_default');
      ok(X.soSeatHtml(sv('s_c')) === '' && X.soSeatHtml(sv('s_x')) === '', 'reason: seat_order_seat_only_claude_codex_live');
      ok(X.soSaved(sv('s_d'), 'claude') === null && X.soSaved(sv('s_b'), 'codex') !== null, 'reason: seat_order_seat_saved_same_brand');
      c.acts = ['acct_list']; ok(X.soSeatHtml(sv('s_a')) === '', 'reason: seat_order_seat_old_aibd'); c.acts = ['acct_list', 'seat_acct_order'];
      h = X.soSeatHtml(sv('s_a')); await X.soSeatClick(el({ soseat: 's_a', soset: 'own' })); h = X.soSeatHtml(sv('s_a'));
      ok(/data-sosave="1">存這一位的順序</.test(h), 'reason: seat_order_seat_save_button');
      ok(X.soPut(c.S.soSeat, 'codex:b2', 1) && X.soPut(c.S.soSeat, 'codex:b2', 0) && !X.soPut(c.S.soSeat, 'codex:b2', 0) && !X.soPut(c.S.soSeat, 'codex:b2', 3) && !X.soPut(c.S.soSeat, 'nope', 1), 'reason: seat_order_seat_put');
      const l0 = c.loads; await X.soSeatClick(el({ soseat: 's_a', sosave: '1' }));
      ok(sent.length === 1 && sent[0][0] === 'seat_acct_order' && JSON.stringify(sent[0][1]) === '{"seat_id":"s_a","ids":["codex:b2","codex:first","codex:a1"]}', 'reason: seat_order_seat_sends ' + JSON.stringify(sent));
      ok(c.loads === l0 + 1 && /data-somsg>存好了;下次換帳號時照這個順序</.test(X.soSeatHtml(sv('s_a'))) && !/data-sosave/.test(X.soSeatHtml(sv('s_a'))), 'reason: seat_order_seat_rereads_after_save');
      // 換到 s_b(已自訂):畫它自己的;回到預設 = ids null;按到別席那格的鈕不送
      h = X.soSeatHtml(sv('s_b')); ok(/aria-checked="true" data-soset="own"/.test(h) && h.indexOf('data-sorow="codex:b2"') < h.indexOf('data-sorow="codex:first"'), 'reason: seat_order_seat_shows_saved');
      sent.length = 0; await X.soSeatClick(el({ soseat: 's_a', sosave: '1' })); ok(sent.length === 0, 'reason: seat_order_seat_other_box_ignored');
      await X.soSeatClick(el({ soseat: 's_b', soset: 'def' })); ok(/data-sosave="1">回到預設</.test(X.soSeatHtml(sv('s_b'))), 'reason: seat_order_seat_back_default_button');
      await X.soSeatClick(el({ soseat: 's_b', sosave: '1' })); ok(sent.length === 1 && JSON.stringify(sent[0][1]) === '{"seat_id":"s_b","ids":null}', 'reason: seat_order_seat_default_sends_null ' + JSON.stringify(sent));
      // 拒了:白話 + 一樣重讀
      fail = Object.assign(new Error('x'), { code: 'refused', reason: 'seat_not_found' }); await X.soSeatClick(el({ soseat: 's_b', soset: 'own' })); const l1 = c.loads; await X.soSeatClick(el({ soseat: 's_b', sosave: '1' }));
      ok(c.loads === l1 + 1 && X.soSeatHtml(sv('s_b')).includes('沒有存:這一位已經不在了(關掉或歸檔了)'), 'reason: seat_order_seat_refused_words');
      c.S.seats = []; c.S.ar.d.seat_orders = {}; c.S.soSeat = null; }
  })());
  // 開席:只有選「這一席自訂」且 aibd 認得才帶 account_order;拒了照白話、帳號變了重讀;點擊接上
  ok(ws.includes("      if (A.so && A.so.k === pv.key && SO_FAM.includes(pv.key) && soCan()) body.account_order = soList(A, pv.key).map((a) => a.id);"), 'reason: seat_order_open_sends');
  ok(ws.includes("      else if (body0 && body0.account_order && soErr(e)) { A.msg = '沒開成:' + soErr(e);") && ws.includes("if (soErr(e) === SO_ERR.order_changed) arLoad(true); }"), 'reason: seat_order_open_errors');
  ok(ws.includes("${!tpGrey && pv ? soHtml(A, pv.key) : ''}`;") && ws.includes("if (t && S.add) return soSet(t.dataset.soset); }") && ws.includes("if (soPut(A, id, i + (e.key === 'ArrowDown' ? 1 : -1))) { render(); soGripFocus(A, id); }") && ws.includes("ok = r && soOwner(r) === A && A.so && soPut(A, D.id, soList(A, A.so.k).map((a) => a.id).indexOf(r.dataset.sorow));") && !ws.includes('data-somv'), 'reason: seat_order_wired');
  ok(ws.includes("    if (S.ftab === 'login' || S.add || (S.pt && S.pt.seat)) render();"), 'reason: seat_order_add_dialog_repaints');
  ok(ws.includes("${msg}${typeof soSeatHtml === 'function' ? soSeatHtml(s) : ''}${ptLogHtml(s.seat_id)}") && ws.includes("    if (x.closest('[data-soseat]') && typeof soSeatClick === 'function' && await soSeatClick(x)) return;"), 'reason: seat_order_seat_wired');
  // 新用戶指引(fc7f9 11-26;SPEC-onboarding-projects-ebab8-1126 r6、IFACE-guide-6770f-1126 r4b、3e53b DECISION r4、f163c PREREAD 1–16):
  // 勾只照 aibd 回的 done;404 整塊不出;新手期面板只亮聊天陪伴;路線終點只從頁面寫死表;別的對話框 / 錯誤出現就拆;走完且非專案二剛亮不建層
  {
    const g0 = ws.indexOf('  const GUIDE_STEPS = '), g1 = ws.indexOf('  // ---------- 新用戶指引 end ----------');
    ok(g0 > 0 && g1 > g0, 'reason: guide_slice');
    const mk = (lang, win) => {
      const c = { S: {}, esc: (x) => String(x == null ? '' : x).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;'), askLang: () => lang || 'zh-TW', fpWin: () => !!win,
        ocW: (k) => (k === 'steps' ? ['打開設定', '設 PIN', '回來按重新檢查'] : '先設密碼'), hasAct: (t) => c.acts.includes(t), acts: ['guide_done'], sent: [], loads: 0, renders: 0, fail: null,
        act: async (t, f) => { c.sent.push([t, f]); if (c.fail) throw c.fail; return { ok: true, at: '2026-11-26T05:00:00Z', source: 'opened' }; },
        get: async () => { c.loads++; return c.next || null; }, soft: (p) => p, render: () => { c.renders++; }, localStorage: { m: {}, getItem(k) { return this.m[k] || null; }, setItem(k, v) { this.m[k] = v; }, removeItem(k) { delete this.m[k]; } } };
      vm.createContext(c);
      vm.runInContext(ws.slice(g0, g1) + '\nthis.X = { GUIDE_W, GUIDE_GO, GUIDE_LIT, GUIDE_STEPS, gState, guideCur, guideNew, guideHtml, guidePreHtml, guideDim, guideOnPanel, guidePick, guideBlocked, guidePathD, gSkipped, guideSkip, gDown, guideLoad, guideRouteOn, hrCheck, sfCopy, sfReg, guideGo };', c);
      return c;
    };
    const st = (id, done, why, na) => Object.assign({ id, why }, done === undefined ? {} : { done }, na ? { next_act: na } : {});
    const G = (claude, allow, first, tour, lit) => ({ panel_lit: !!lit, projects: [{ id: 'start', lit: true, steps: [st('health', true, 'ok'), st('pair', true, 'paired', 'pair'), claude, allow, first, tour] },
      { id: 'hosts', lit: !!lit, steps: [st('host_add', false, 'none', 'add_host'), st('host_reach', false, 'next_version'), st('host_handoff', false, 'next_version'), st('site_first', false, 'next_version')] }] });
    const cOk = st('claude', true, 'ok'), aOk = st('allow', true, 'ok'), fOk = st('first', true, 'ok'), tOk = st('tour', true, 'ok');
    const c = mk();
    // ebab8 21:51:Windows 的「加一台主機」接的是開發用測試機 ⇒ 標下一版、不出鈕、不是現在那一步;Mac 照舊
    { const all = G(cOk, aOk, fOk, tOk, true), w = mk('zh-TW', true), m = mk('zh-TW', false); w.S.guide = all; m.S.guide = all;
      const ha = all.projects[1].steps[0];
      // 6770f 22:0x / ebab8 22:10:加一台主機照 aibd 回的(兩平台都 next_version、不給 next_act)⇒ 頁面不另判;dev 欄不影響指引
      const nx = G(cOk, aOk, fOk, tOk, true); nx.projects[1].steps[0] = st('host_add', false, 'next_version');
      for (const x of [w, m]) { x.S.guide = nx; x.S.version = { dev: false }; }
      ok(w.X.gState(nx.projects[1].steps[0]) === 'later' && m.X.gState(nx.projects[1].steps[0]) === 'later' && w.X.guideCur(nx) === null && !/data-ggo="add_host"/.test(w.X.guideHtml()) && !/data-ggo="add_host"/.test(m.X.guideHtml()), 'reason: guide_host_add_follows_aibd_next_version');
      m.S.guide = all; m.S.version = { dev: false }; ok(m.X.gState(ha) === 'bad', 'reason: guide_host_add_page_does_not_override_aibd');
      ok(m.X.gState(st('host_add', true, 'ok', 'add_host')) === 'ok', 'reason: guide_host_add_done_shows_done');
      // 6770f 030a5ffbf1:host_add 的 next_act 改 add_server ⇒ 鈕照畫、字同「加一台主機」、四語都有;舊 add_host 仍認
      const sv = G(cOk, aOk, fOk, tOk, true); sv.projects[1].steps[0] = st('host_add', false, 'none', 'add_server'); m.S.guide = sv;
      { const op = []; m.srvOpen = () => { op.push(1); return true; }; m.renderSoft = () => 0; m.document = { querySelector: () => null }; ok(m.X.guideGo('add_server') === true && m.X.guideGo('add_host') === true && op.length === 2, 'reason: guide_add_server_click_opens_form ' + op.length); m.srvOpen = undefined; m.document = undefined; }
      ok(/data-ggo="add_server"[^>]*>加一台主機</.test(m.X.guideHtml()) && ['zh-TW', 'en', 'ja', 'ko'].every((l) => m.X.GUIDE_W[l].go.add_server) && m.X.GUIDE_GO.add_server && m.X.GUIDE_GO.add_host, 'reason: guide_add_server_button'); }

    const X = c.X;
    // 四語:每個步驟、鈕、原因短碼都有字
    const W = X.GUIDE_W, steps = X.GUIDE_STEPS.start.concat(X.GUIDE_STEPS.hosts), gos = Object.keys(X.GUIDE_GO), whys = Object.keys(W['zh-TW'].why);
    ok(['zh-TW', 'en', 'ja', 'ko'].every((l) => W[l] && steps.every((s) => W[l].step[s]) && gos.every((k) => W[l].go[k]) && whys.every((k) => W[l].why[k]) && W[l].dim && W[l].skip && W[l].again && W[l].hello.length === 2), 'reason: guide_four_langs');
    ok(!/指紋/.test(JSON.stringify(W)) && W['zh-TW'].hello[0] === '可能要 Windows Hello', 'reason: guide_windows_says_hello');
    // ebab8 11-29 07:37:指引的「檢查連線 / 複製要給 AI 的話 / 登記容器」三顆鈕的點擊不能寫在 if (S.add) { … } 裡(新增夥伴視窗沒開就不會動)
    { const a1 = ws.indexOf("      if (x.closest('[data-addgo]')) return doAdd();\n    }\n"), a0 = ws.lastIndexOf('\n    if (S.add) {\n', a1), inAdd = a0 > 0 && a1 > a0 ? ws.slice(a0, a1) : null;
      ok(inAdd !== null && !/data-greach|data-gsfcopy|data-gsfreg/.test(inAdd) && ws.includes("\n    if (x.closest('[data-greach]')) return hrCheck();\n") && ws.includes("\n    if (x.closest('[data-gsfcopy]')) return sfCopy();\n") && ws.includes("\n    if (x.closest('[data-gsfreg]')) return sfReg();\n"), 'reason: guide_buttons_only_when_add_dialog_open'); }
    // 6770f IFACE-host-reach r0 / DESIGN-host-steps r1 B2:「AIB 連得上那台」照 aibd 的 why;「檢查連線」= act host_reach;結果每台一行只寫名稱 + 白話
    lateChecks.push((async () => {
      const FX0 = { checked: { state: 'ok', hosts: [{ name: 'lin-mini', code: 'ok', at: 1795870000, ms: 812 }, { name: 'andymini', code: 'refused', at: 1795870000, ms: 640, gate_code: 'bad_words' }, { name: 'win-a', code: 'no_key', at: 1795870000, ms: 0, missing: 'ssh' }, { name: 'win-b', code: 'unexpected', at: 1795870000, ms: 700, len: 14 }] }, no_hosts: { state: 'no_hosts', hosts: [] }, list_error: { state: 'list_error', hosts: [] }, guide_reach_at: 1795870000, guide_step_done: { id: 'host_reach', done: true, why: 'ok' }, guide_step_not_yet: { id: 'host_reach', done: false, why: 'not_yet', next_act: 'check_reach' } };
      // 共用夾具(6770f 4488b00aeb 帶進來);進同一顆合併頭後兩邊不准漂
      const fxp = path.join(root, 'crates/aibd/src/host_reach.fixtures.json');
      const FX = fs.existsSync(fxp) ? JSON.parse(fs.readFileSync(fxp, 'utf8')) : FX0;
      ok(JSON.stringify(FX) === JSON.stringify(FX0), 'reason: host_reach_fixture_drift');
      const r = mk(); r.acts = ['guide_done', 'host_reach']; r.errText = (e) => e.message; r.S.version = { dev: false };
      const gHosts = (reach) => ({ panel_lit: true, projects: [{ id: 'start', lit: true, steps: [st('health', true, 'ok'), st('pair', true, 'paired'), cOk, aOk, fOk, tOk] },
        { id: 'hosts', lit: true, steps: [st('host_add', true, 'ok'), reach, st('host_handoff', false, 'next_version'), st('site_first', false, 'next_version')] }] });
      r.S.guide = gHosts(Object.assign({}, FX.guide_step_not_yet, { reach_at: null })); r.S.gOpen = { hosts: true };
      let h = r.X.guideHtml();
      ok(/data-greach="1"[^>]*>檢查連線</.test(h) && /title="還沒檢查過,或上次連不上"/.test(h) && !/還沒打開過完整選單/.test(h.slice(h.indexOf('data-gstep="host_reach"'))), 'reason: host_reach_not_yet_button_and_own_words ' + h.slice(h.indexOf('host_reach'), h.indexOf('host_reach') + 400));
      r.acts = ['guide_done']; ok(!/data-greach/.test(r.X.guideHtml()), 'reason: host_reach_no_button_without_act');
      r.acts = ['guide_done', 'host_reach'];
      r.S.guide = gHosts(st('host_reach', false, 'after_add')); h = r.X.guideHtml();
      ok(!/data-greach/.test(h) && /title="先加一台主機"/.test(h), 'reason: host_reach_after_add_no_button');
      r.S.guide = gHosts(Object.assign({}, FX.guide_step_done, { reach_at: FX.guide_reach_at })); h = r.X.guideHtml();
      ok(h.includes('上次連得上 ' + new Date(FX.guide_reach_at * 1000).toTimeString().slice(0, 5)), 'reason: host_reach_last_ok_time');
      // 按「檢查連線」:送 host_reach、轉圈字、結果每台一行(✓ / ✗ + 名稱 + 白話),拒絕帶閘碼
      r.S.guide = r.next = gHosts(FX.guide_step_not_yet); r.sent = []; let seen = ''; const l0 = r.loads; // 按完重讀指引(拿新的 reach_at / 打勾)
      r.act = async (t, f) => { r.sent.push([t, f]); seen = r.X.guideHtml(); return JSON.parse(JSON.stringify(FX.checked)); };
      await r.X.hrCheck(); h = r.X.guideHtml();
      ok(JSON.stringify(r.sent) === '[["host_reach",{}]]' && /disabled>檢查中,每台最多 20 秒…</.test(seen) && /data-greach="1" >檢查連線</.test(h), 'reason: host_reach_check_sends_and_spins ' + JSON.stringify(r.sent));
      ok(r.loads === l0 + 1, 'reason: host_reach_reloads_guide');
      ok(h.includes('<li class="hrok">✓ <b>lin-mini</b>:連得上</li>') && h.includes('<li class="hrbad">✗ <b>andymini</b>:那台拒絕了(bad_words)</li>'), 'reason: host_reach_rows_per_host');
      // 6770f host_reach r1 夾具多兩列:win-a 缺系統 ssh、win-b 回答不對(帶 len,頁面不顯示長度)
      ok(h.includes('<b>win-a</b>:這台電腦沒有系統的 ssh 程式') && h.includes('<b>win-b</b>:回答不對</li>') && !/14/.test(h.slice(h.indexOf('<b>win-b</b>'), h.indexOf('</li>', h.indexOf('<b>win-b</b>')))), 'reason: host_reach_fixture_r1_rows');
      // 缺 ssh 跟缺鑰匙分開說;名稱 / 碼 / 閘碼不合形狀就不畫
      r.act = async () => ({ state: 'ok', hosts: [{ name: 'a1', code: 'no_key', missing: 'ssh' }, { name: 'a2', code: 'no_key', missing: 'key' }, { name: '../x', code: 'ok' }, { name: 'a3', code: 'boom' }, { name: 'a4', code: 'refused', gate_code: 'Bad Code<' }, { name: 'a5', code: 'no_answer' }, { name: 'a6', code: 'unexpected' }] });
      await r.X.hrCheck(); h = r.X.guideHtml();
      ok(h.includes('<b>a1</b>:這台電腦沒有系統的 ssh 程式') && h.includes('<b>a2</b>:這台電腦還沒有 AIB 的連線鑰匙'), 'reason: host_reach_no_ssh_vs_no_key');
      ok(!h.includes('../x') && !h.includes('<b>a3</b>') && h.includes('<b>a4</b>:那台拒絕了</li>') && !h.includes('Bad Code'), 'reason: host_reach_drops_bad_shapes');
      ok(h.includes('<b>a5</b>:連不到(逾時,或那台的主機鑰匙不符)') && h.includes('<b>a6</b>:回答不對'), 'reason: host_reach_other_codes');
      r.act = async () => JSON.parse(JSON.stringify(FX.no_hosts)); await r.X.hrCheck();
      ok(r.X.guideHtml().includes('還沒有加任何主機'), 'reason: host_reach_no_hosts_words');
      { const keep = r.S.hreach, keepG = r.S.guide; r.S.guide = gHosts(Object.assign({}, FX.guide_step_not_yet, { reach_at: null }));
        r.S.hreach = { r: { state: 'ok', hosts: [{ name: 'srv-a', code: 'no_answer' }] } }; const y = r.X.guideHtml();
        ok(/class="gxs gx-fail gstep gbad gcur" data-gstep="host_reach"/.test(y) && y.includes('<span class="gxt">沒成功</span>') && y.includes('class="hrbad"'), 'reason: guide_card_failed_step ' + y.slice(y.indexOf('data-gstep="host_reach"') - 60, y.indexOf('data-gstep="host_reach"') + 500));
        r.S.hreach = { r: { state: 'ok', hosts: [{ name: 'srv-a', code: 'ok' }] } }; ok(!r.X.guideHtml().includes('gx-fail'), 'reason: guide_card_ok_not_failed');
        r.S.hreach = keep; r.S.guide = keepG; }
      r.act = async () => JSON.parse(JSON.stringify(FX.list_error)); await r.X.hrCheck();
      ok(r.X.guideHtml().includes('<div class="stn">AIB 這一項讀不到</div>'), 'reason: host_reach_list_error_words');
      r.act = async () => { throw new Error('page_only'); }; await r.X.hrCheck(); h = r.X.guideHtml();
      ok(/role="alert">沒檢查成:page_only</.test(h) && r.S.hreach.busy === false, 'reason: host_reach_error_shown');
      // 四語都有這一步自己的字與結果字
      ok(['zh-TW', 'en', 'ja', 'ko'].every((l) => ['not_yet', 'after_add'].every((k) => r.X.GUIDE_W[l].whyStep.host_reach[k]) && ['ok', 'no_key', 'no_ssh', 'no_answer', 'refused', 'unexpected', 'btn', 'busy', 'last', 'none', 'fail'].every((k) => r.X.GUIDE_W[l].reach[k])), 'reason: host_reach_four_langs');
    })());
    ok(ws.includes("\n    if (x.closest('[data-greach]')) return hrCheck();\n"), 'reason: host_reach_click_wired');
    ok(ws.includes("    if ((k === 'add_server' || k === 'add_host') && typeof srvOpen === 'function' && srvOpen()) return true;") && ws.includes("      th: (typeof srvHtml === 'function' ? srvHtml() : '') + testHostHtml(),"), 'reason: srv_guide_opens_form');
    // 6770f IFACE-site-first r0 §三:B3 host_handoff / B4 site_first 照 aibd 的 why 寫自己的字;howto 只給複製一句話(頁面不產簽核單、不寫真網域);站網址只在 ok 且形狀對才畫
    lateChecks.push((async () => {
      const r = mk(); r.S.version = { dev: false }; r.S.gOpen = { hosts: true };
      const gH = (hh, sf, extra) => Object.assign({ panel_lit: true, projects: [{ id: 'start', lit: true, steps: [st('health', true, 'ok'), st('pair', true, 'paired'), cOk, aOk, fOk, tOk] },
        { id: 'hosts', lit: true, steps: [st('host_add', true, 'ok'), st('host_reach', true, 'ok'), hh, sf] }] }, extra || {});
      r.S.guide = gH(st('host_handoff', false, 'no_container', null), st('site_first', false, 'no_receipt', 'site_first_howto'));
      let h = r.X.guideHtml();
      ok(/title="還沒有可以交出去的測試容器\(先完成「第一個網站」\)"/.test(h) && /title="還沒開過測試站"/.test(h) && /data-gsfcopy="1">複製要給 AI 的話</.test(h) && h.includes('請 AI 夥伴照「開測試站」流程產簽核單') && !/ez2\.site|testdm/.test(h), 'reason: site_first_howto_row');
      { // Andy 11-29 指引卡:每一步的動作都不能弄丟;只有現在那步展開;做完的收起(滑過才出)、還沒輪到的一直看得到
        const seg = (x, id) => { const a = x.indexOf('data-gstep="' + id + '"'), b = x.indexOf('<li ', a); return x.slice(x.lastIndexOf('<li ', a), b < 0 ? x.indexOf('</ol>', a) : b); };
        const g0 = r.S.guide;
        r.S.guide = gH(st('host_handoff', false, 'no_seat', 'open_host_seat'), st('site_first', false, 'no_receipt', 'site_first_howto')); let y = r.X.guideHtml();
        ok(seg(y, 'host_handoff').includes('gx-cur') && seg(y, 'host_handoff').includes('<div class="gxb"><div class="apn gwhy">') && /data-ggo="open_host_seat"/.test(seg(y, 'host_handoff')) && seg(y, 'site_first').includes('gxb gx3') && seg(y, 'site_first').includes('data-gsfcopy') && !seg(y, 'site_first').includes('gwhy') && (y.match(/class="k g gbtn"/g) || []).length === 1, 'reason: guide_card_todo_action_lost ' + y.slice(y.indexOf('data-gstep="host_handoff"')));
        r.S.guide = gH(st('host_handoff', false, 'no_seat', 'open_host_seat'), st('site_first', true, 'ok'), { site_url: 'https://site-a.example.test' }); y = r.X.guideHtml();
        ok(seg(y, 'site_first').includes('gxb gx2') && seg(y, 'site_first').includes('打開測試站') && seg(y, 'site_first').includes('gx-ok'), 'reason: guide_card_done_action_not_secondary ' + seg(y, 'site_first'));
        r.S.guide = g0;
      }
      let cp = ''; r.navigator = { clipboard: { writeText: async (x) => { cp = x; } } }; await r.X.sfCopy();
      ok(cp === r.X.GUIDE_W['zh-TW'].site.prompt && /ez2-cloud-site-manual/.test(cp) && !/ez2\.site|testdm|\d+\.\d+\.\d+\.\d+/.test(cp) && /data-gsfcopy="1">已複製</.test(r.X.guideHtml()), 'reason: site_first_copy_prompt');
      r.navigator = { clipboard: { writeText: async () => { throw new Error('denied'); } } }; await r.X.sfCopy(); ok(/data-gsfcopy="1">複製要給 AI 的話</.test(r.X.guideHtml()), 'reason: site_first_copy_fail_honest');
      r.S.guide = gH(st('host_handoff', false, 'no_seat', 'open_host_seat'), st('site_first', false, 'not_registered', 'site_first_register')); h = r.X.guideHtml();
      ok(/title="測試容器有了,還沒有一位管理主機的夥伴"/.test(h) && /title="測試站開好了,它的容器還沒登記給 AIB"/.test(h) && /data-ggo="open_host_seat"[^>]*>開一位管理主機的夥伴</.test(h) && !/data-gsfcopy/.test(h), 'reason: host_handoff_no_seat_row');
      ok(r.X.GUIDE_GO.open_host_seat.to.length === 1 && r.X.GUIDE_GO.open_host_seat.to[0] === '[data-add="1"]', 'reason: host_handoff_route_stops_at_add');
      r.hsWinWait = () => true; h = r.X.guideHtml(); ok(h.includes('這版 Windows 還不能開管理主機的夥伴'), 'reason: host_handoff_windows_words'); r.hsWinWait = undefined;
      r.S.guide = gH(st('host_handoff', true, 'ok'), st('site_first', true, 'ok'), { site_url: 'https://site-a.example.test' }); h = r.X.guideHtml();
      ok(/<a class="k g" href="https:\/\/site-a\.example\.test" target="_blank" rel="noopener noreferrer">打開測試站<\/a>/.test(h), 'reason: site_first_ok_link');
      for (const bad of ['http://site-a.example.test', 'https://site-a.example.test/x', 'javascript:alert(1)', 'https://-a.example.test', 'https://A.example.test']) { r.S.guide = gH(st('host_handoff', true, 'ok'), st('site_first', true, 'ok'), { site_url: bad }); ok(!/打開測試站/.test(r.X.guideHtml()), 'reason: site_first_url_shape ' + bad); }
      r.S.guide = gH(st('host_handoff', true, 'ok'), st('site_first', false, 'not_registered', 'site_first_register'), { site_url: 'https://site-a.example.test' }); ok(!/打開測試站/.test(r.X.guideHtml()), 'reason: site_first_url_only_when_ok');
      r.S.guide = gH(st('host_handoff', null, 'source_error'), st('site_first', false, 'no_server')); h = r.X.guideHtml();
      ok(/title="先登記一台伺服器\(上面「加一台主機」\)"/.test(h), 'reason: site_first_no_server_words');
      // 6770f 22:2x:not_registered 時指引最上層帶 site_code;頁面只送 {code: site_code} 走驗證窗,不自己讀收據;沒 act / 沒站碼 / 形狀不對不畫
      { const nr = (sc) => gH(st('host_handoff', false, 'no_container', 'site_first_register'), st('site_first', false, 'not_registered', 'site_first_register'), { site_code: sc, site_url: 'https://site-a.example.test' });
        r.S.guide = nr('s-abc123'); ok(!/data-gsfreg/.test(r.X.guideHtml()), 'reason: site_first_reg_needs_act');
        r.acts = ['guide_done', 'site_first_register']; h = r.X.guideHtml();
        ok((h.match(/data-gsfreg="1"/g) || []).length === 1 && /data-gsfreg="1">登記這個測試容器<\/button><span class="stn">s-abc123<\/span>/.test(h), 'reason: site_first_reg_button');
        for (const bad of [null, '', 's0007', '../s-abc123', 's-abc123/..', 'S-ABC123', 's-abc12', 's-abc1234', 's_abc123']) { r.S.guide = nr(bad); ok(!/data-gsfreg/.test(r.X.guideHtml()), 'reason: site_first_reg_code_shape ' + bad); }
        r.S.guide = nr('s-abc123'); const fa = []; r.fingerAct = async (ty, b) => { fa.push([ty, b]); return { done: true }; }; r.guideLoad = async () => null;
        await r.X.sfReg(); ok(fa.length === 1 && fa[0][0] === 'site_first_register' && JSON.stringify(fa[0][1]) === '{"code":"s-abc123"}' && !r.S.gsfReg.busy && !r.S.gsfReg.err, 'reason: site_first_reg_sends_code_only');
        for (const bad of ['s0007', '../s-abc123']) { r.S.guide = nr(bad); fa.length = 0; await r.X.sfReg(); ok(fa.length === 0, 'reason: site_first_reg_send_checks_shape ' + bad); } r.S.guide = nr('s-abc123');
        r.errText = (e) => e.message; r.fingerAct = async () => { throw Object.assign(new Error('收據不見了'), { code: 'site_receipt_missing' }); }; await r.X.sfReg();
        ok(/<span class="trm bad">找不到這個測試站的開站收據/.test(r.X.guideHtml()), 'reason: site_first_reg_error_shown');
        r.fingerAct = async () => { throw Object.assign(new Error('原文'), { reason: 'toString' }); }; await r.X.sfReg(); ok(r.S.gsfReg.err === '原文', 'reason: site_first_reg_error_no_proto');
        r.fingerAct = async () => { throw Object.assign(new Error('x'), { status: 409, body: { reason: 'site_registered' } }); }; await r.X.sfReg(); ok(r.S.gsfReg.err === '這個測試容器已經登記過了', 'reason: site_first_reg_error_body_reason');
        r.fingerAct = async () => { throw Object.assign(new Error('x'), { status: 400, body: { code: 'site_receipt_bad', field: 'container.addr' } }); }; await r.X.sfReg(); ok(r.S.gsfReg.err === '開站收據的內容不對,請 AI 夥伴重產(欄位 container.addr)', 'reason: site_first_reg_error_field ' + r.S.gsfReg.err);
        r.fingerAct = async () => { throw Object.assign(new Error('x'), { status: 400, body: { code: 'site_receipt_bad', field: '<b>x' } }); }; await r.X.sfReg(); ok(r.S.gsfReg.err === '開站收據的內容不對,請 AI 夥伴重產', 'reason: site_first_reg_error_field_shape');
        { const i0 = ws.indexOf('  const SF_REG_WHY = '), M = vm.runInNewContext('(' + ws.slice(ws.indexOf('{', i0), ws.indexOf('};', i0) + 1) + ')');
          ok(['site_receipt_missing', 'site_registered', 'host_name_taken', 'site_host_not_server', 'site_domain_refused', 'site_receipt_bad', 'bad_site_first_register', 'page_only', 'store', 'interfaces_unreadable'].every((k) => typeof M[k] === 'string' && M[k].length > 4), 'reason: site_first_reg_every_code_words'); }
        r.fingerAct = async () => { throw Object.assign(new Error('x'), { code: 'finger_cancel' }); }; await r.X.sfReg(); ok(!r.S.gsfReg.err, 'reason: site_first_reg_cancel_quiet');
        r.S.guide = gH(st('host_handoff', false, 'no_container', 'site_first_register'), st('site_first', false, 'not_registered', 'site_first_register'), { site_code: 'jn-115', site_kind: 'live', site_url: 'https://live.example.tw' });
        const hLive = r.X.guideHtml();
        ok(hLive.includes('正式站') && hLive.includes('登記這個正式站') && hLive.includes('jn-115'), 'reason: site_first_live_badge_and_code');
        r.S.guide = gH(st('host_handoff', true, 'ok'), st('site_first', true, 'ok'), { site_kind: 'live', site_url: 'https://live.example.tw' });
        ok(r.X.guideHtml().includes('正式站') && r.X.guideHtml().includes('live.example.tw'), 'reason: site_first_live_ok_badge');
        r.S.gsfReg = null; r.acts = ['guide_done']; r.guideLoad = undefined; }
      // 6770f 284d8ea527:頁面測試讀 aibd 同一份夾具 crates/aibd/src/site_first.fixtures.json(7 個指引情境);夾具跟 6770f B4 頭一起進,這棵樹還沒有時跳過(合進來後就會跑)
      { const fx = path.join(__dirname, '../../../crates/aibd/src/site_first.fixtures.json');
        // 3e53b c582 N1:不准靜默變綠 —— aibd 已有 site_first_register(6770f B4 頭已進)而夾具不在 ⇒ 紅;還沒進 ⇒ 印 SKIP 讓人看得到
        ok(fs.existsSync(fx) || !rust.includes('"site_first_register"'), 'reason: fx_site_first_fixture_missing ' + fx);
        if (!fs.existsSync(fx)) console.log('SKIP site_first 夾具走查:' + path.relative(path.join(__dirname, '../../..'), fx) + ' 不在(6770f B4 頭還沒進)');
        if (fs.existsSync(fx)) { const D = JSON.parse(fs.readFileSync(fx, 'utf8')); r.acts = ['guide_done', 'site_first_register'];
          const seen = [];
          for (const C of D.guide) { seen.push(C.case);
            const hh = Object.assign({ id: 'host_handoff' }, C.host_handoff), sf = Object.assign({ id: 'site_first' }, C.site_first);
            r.S.version = { dev: false, os: C.host_mode ? 'windows' : 'macos', capabilities: C.host_mode ? { host_mode: C.host_mode } : {} };
            r.S.guide = gH(hh, sf, { site_code: C.site_code || null, site_url: sf.why === 'ok' ? D.site_url : null }); const hx = r.X.guideHtml(), W = r.X.GUIDE_W['zh-TW'].whyStep, UN = r.X.GUIDE_W['zh-TW'].unsure, wt = (x, M) => 'title="' + (x.done === null ? UN : M[x.why]) + '"';
            ok(sf.why === 'ok' || hx.includes(wt(sf, W.site_first)), 'reason: fx_site_first_words ' + C.case);
            ok(hh.why === 'ok' || hx.includes(wt(hh, W.host_handoff)), 'reason: fx_host_handoff_words ' + C.case);
            ok(/data-gsfcopy/.test(hx) === (sf.why === 'no_receipt'), 'reason: fx_howto_only_no_receipt ' + C.case);
            ok((sf.why !== 'not_registered' || /^s-[a-z0-9]{6}$/.test(C.site_code || '')) && new RegExp('data-gsfreg="1"[^>]*>[^<]*</button><span class="stn">' + (C.site_code || '\u0000') + '<').test(hx) === (sf.why === 'not_registered'), 'reason: fx_register_only_not_registered ' + C.case + ' ' + C.site_code);
            ok(hx.includes('href="' + D.site_url + '"') === (sf.why === 'ok'), 'reason: fx_site_url_only_ok ' + C.case);
            ok(/data-ggo="open_host_seat"/.test(hx) === (hh.next_act === 'open_host_seat'), 'reason: fx_open_host_seat ' + C.case); }
          ok(['no_server', 'no_receipt', 'not_registered', 'registered', 'windows', 'seat', 'unreadable'].every((k) => seen.includes(k)), 'reason: fx_cases_all ' + seen.join(','));
          r.acts = ['guide_done']; r.S.version = { dev: false }; } }
      ok(['zh-TW', 'en', 'ja', 'ko'].every((l) => r.X.GUIDE_W[l].whyStep.host_handoff.not_yet_windows), 'reason: host_handoff_not_yet_windows_words');
      ok(['zh-TW', 'en', 'ja', 'ko'].every((l) => { const T = r.X.GUIDE_W[l]; return ['no_container', 'no_seat', 'source_error'].every((k) => T.whyStep.host_handoff[k]) && ['no_server', 'no_receipt', 'not_registered', 'source_error'].every((k) => T.whyStep.site_first[k]) && ['howto', 'copy', 'copied', 'prompt', 'open', 'winNo', 'reg', 'regBusy'].every((k) => T.site[k]) && T.go.open_host_seat; }), 'reason: site_first_four_langs');
      ok(['zh-TW', 'en', 'ja', 'ko'].every((l) => /SHA256/.test(r.X.GUIDE_W[l].site.prompt)), 'reason: site_first_prompt_asks_sha256'); // 3e53b d1bc N1
    })());
    ok(ws.includes("\n    if (x.closest('[data-gsfcopy]')) return sfCopy();\n") && ws.includes("\n    if (x.closest('[data-gsfreg]')) return sfReg();\n"), 'reason: site_first_copy_wired');
    // 舊 aibd(404 ⇒ null):整塊不出、面板不動、配對頁不加
    c.S.guide = null;
    const panel = '<div class="apsrc">從這台 AIB 讀的</div><button type="button" class="apc on" data-apcat="life">生活</button><button type="button" class="apc" data-apcat="work">工作</button><button type="button" class="apc sub on" data-apsub="life:0">聊天陪伴</button><button type="button" class="apc sub" data-apsub="life:1">分身</button><button type="button" class="apc" data-aprc="design:0">設計</button><button type="button" class="aprh" data-aprow="brand" aria-expanded="false"><span>AI</span></button><button type="button" class="aprh" data-aprow="mode" aria-expanded="false"><span>模式與權限</span></button><button type="button" class="aprh" data-aprow="persona" aria-expanded="false"><span>人格</span></button><button type="button" class="apmh" data-apmine="1">我的 AI 夥伴</button><button type="button" class="go" data-addgo="1">開</button>';
    { const W = X.GUIDE_W; ok(['zh-TW', 'en', 'ja', 'ko'].every((l) => Object.keys(W[l].st).join() === 'ok,cur,todo,lock,fail' && W[l].allDone && /3.*4/.test(W[l].steps(3, 4))) && !/[一-鿿]/.test(Object.values(W.en.st).join('') + W.en.steps(1, 2)), 'reason: guide_card_words_four_languages'); }
    { const css = fs.readFileSync(path.join(__dirname, '../dist/ws.css'), 'utf8'); ok(css.includes('@media (hover:hover){.gx2{opacity:0;max-height:0;overflow:hidden;') && css.includes('.gxs:hover .gx2,.gxs:focus-within .gx2{opacity:1;') && css.includes('.gxb .k.g,.gxb a.k.g{min-height:44px}.gx2{opacity:1;max-height:none}') && css.includes('.gxb .row{display:block;'), 'reason: guide_card_css'); }
    ok(X.guideHtml() === '' && X.guidePreHtml() === '' && X.guideDim(panel) === panel, 'reason: guide_404_nothing');
    // 第 3 步沒登入:兩個勾、只亮一顆鈕(重新登入 Claude)、標要 Windows Hello、寫原因
    c.S.guide = G(st('claude', false, 'not_logged_in', 'provider_relogin'), st('allow', false, 'no_policy', 'session_policy_init'), st('first', false, 'none_yet', 'start_claude'), st('tour', false, 'after_first', 'open_partner_panel'));
    let h = X.guideHtml();
    ok((h.match(/data-ggo="/g) || []).length === 1 && /data-ggo="provider_relogin">登入 Claude</.test(h) && (h.match(/<i class="gxdot" aria-hidden="true">✓<\/i>/g) || []).length === 2 && /Claude 還沒登入/.test(h) && !/已過期/.test(h) && /<em class="ghello">可能要 Touch ID 或密碼<\/em>/.test(h), 'reason: guide_one_button_at_a_time ' + h);
    ok(/<progress class="gxbar" max="6" value="2"/.test(h) && /管理網站 \/ 主機（完成上面後開放）/.test(h) && !/data-gstep="host_add"/.test(h), 'reason: guide_hosts_grey_until_done ' + h);
    ok(mk('zh-TW', true).X && /可能要 Windows Hello/.test((() => { const w = mk('zh-TW', true); w.S.guide = c.S.guide; return w.X.guideHtml(); })()), 'reason: guide_hello_word_on_windows');
    // 判不出(done null)不打勾、不出按鈕且不跳到後面步驟(DECISION-guide-nonblocking §二 3)
    c.S.guide = G(st('claude', null, 'login_unknown', 'provider_relogin'), st('allow', false, 'no_policy', 'session_policy_init'), st('first', false, 'none_yet', 'start_claude'), st('tour', false, 'after_first', 'open_partner_panel'));
    h = X.guideHtml();
    ok(/class="gxs gx-unsure gstep gunsure" data-gstep="claude"><i class="gxdot" aria-hidden="true">\?<\/i>/.test(h) && !/data-ggo=/.test(h) && X.guideCur(c.S.guide) === null, 'reason: guide_unsure_not_ticked ' + h);
    // 新手期面板:只有聊天陪伴那條路與 AI 那一列可按;字一個都沒少,多一行提示
    const d = X.guideDim(panel), lit = [...d.matchAll(/<button type="button" class="([^"]*)"[^>]*? data-(ap[a-z]+)="([^"]*)"/g)].filter((m) => !/\bgdim\b/.test(m[1])).map((m) => m[2] + '=' + m[3]);
    ok(JSON.stringify(lit) === JSON.stringify(['apcat=life', 'apsub=life:0', 'aprow=brand']) && /data-addgo="1">開</.test(d) && !/class="go gdim"/.test(d), 'reason: guide_panel_only_chat_lit ' + JSON.stringify(lit));
    ok((d.match(/aria-disabled="true"/g) || []).length === 6 && (d.match(/🔒 完成「開始使用 AIB」後開放/g) || []).length === 1, 'reason: guide_dim_marks');
    const txt = (s) => s.replace(/<[^>]*>/g, '');
    ok(txt(d) === txt(panel).replace('從這台 AIB 讀的', '從這台 AIB 讀的🔒 完成「開始使用 AIB」後開放'), 'reason: guide_panel_words_kept');
    // 走完以後某一步失效:只那一步展開帶修復鈕,面板不再變暗(f163c 12)
    c.S.guide = G(cOk, st('allow', false, 'no_claude', 'session_policy_init'), fOk, tOk, true);
    h = X.guideHtml();
    ok(X.guideDim(panel) === panel && /data-ggo="session_policy_init"/.test(h) && (h.match(/data-ggo="/g) || []).length === 1, 'reason: guide_broken_after_done_not_dim');
    // 全部走完:收成一行 ✅ 6/6;專案二亮起、下一步 = 加一台主機(開發機 dev=true;一般用戶兩平台都標下一版,見 guide_host_add_*);下一版三步沒有鈕
    c.S.guide = G(cOk, aOk, fOk, tOk, true); c.S.version = { dev: true };
    h = X.guideHtml();
    ok(/開始使用 AIB<\/span><span class="gxcount">完成</.test(h) && !/data-gstep="tour"/.test(h) && /data-ggo="add_host">加一台主機</.test(h) && (h.match(/<span class="gxt">下一版<\/span>/g) || []).length === 3 && (h.match(/data-ggo="/g) || []).length === 1, 'reason: guide_done_collapses_hosts_next ' + h);
    // 配對前:aibd 只回 health 與 pair,其他鎖著;Windows 才有設 PIN 說明
    c.S.guide = { panel_lit: false, projects: [{ id: 'start', lit: true, steps: [st('health', true, 'ok'), st('pair', false, 'not_paired', 'pair'), st('claude', undefined, 'locked'), st('allow', undefined, 'locked'), st('first', undefined, 'locked'), st('tour', undefined, 'locked')] }] };
    const pre = X.guidePreHtml();
    ok((pre.match(/>✓</g) || []).length === 1 && (pre.match(/>▶</g) || []).length === 1 && (pre.match(/>🔒</g) || []).length === 4 && /就是這一頁/.test(pre) && !/gpin/.test(pre), 'reason: guide_pre_pair_only_two ' + pre);
    { const w = mk('zh-TW', true); w.S.guide = c.S.guide; ok(/沒設 Windows Hello\?先設一個 PIN/.test(w.X.guidePreHtml()) && /設 PIN/.test(w.X.guidePreHtml()), 'reason: guide_pre_pair_pin_on_windows'); }
    { const u = mk(); u.S.pair = { view: 'code' }; u.get = async () => { throw Object.assign(new Error('401'), { status: 401 }); }; vm.runInContext('get = this.get', u);
      const w = mk(); w.get = u.get; vm.runInContext('get = this.get', w);
      (async () => { await u.X.guideLoad(); await w.X.guideLoad(); const ph = u.X.guidePreHtml();
        ok((ph.match(/>✓</g) || []).length === 1 && (ph.match(/>▶</g) || []).length === 1 && (ph.match(/>🔒</g) || []).length === 4 && w.S.guide === null, 'reason: guide_unpaired_401_draws_two ' + ph); })().catch(die); }
    // 終點白名單:next_act 只當鍵;沒有放行 / 本人確認 / 加測試機 / dgrs / work 那幾顆
    const GO = JSON.stringify(Object.values(X.GUIDE_GO).map((v) => v.to));
    ok(!/spok|lcgo|relogin|thadd|hsok|dgrs|work|apmode|danger/.test(GO) && Object.keys(X.GUIDE_GO).every((k) => X.GUIDE_GO[k].to.every((s) => /^(\[data-(add|startclaude|srvnew)="1"\]|\[data-lrailgo="host"\]|\.adlg\.ap \[data-ap(cat|sub)="life(:0)?"\]|\.adlg\.ap \.afoot \.go|#inp)$/.test(s))), 'reason: guide_targets_whitelist ' + GO);
    c.S.guide = G(cOk, aOk, st('first', false, 'none_yet', 'constructor'), st('tour', false, 'after_first', 'open_partner_panel'));
    ok(!/data-ggo/.test(X.guideHtml()), 'reason: guide_unknown_act_no_button');
    c.S.guide = G(cOk, aOk, st('first', false, 'none_yet', 'start_claude'), st('tour', false, 'after_first', 'open_partner_panel'));
    ok(/data-ggo="start_claude">開始用 Claude<\/button><em class="ghello">可能要 Touch ID 或密碼<\/em>/.test(X.guideHtml()) && ['provider_install', 'provider_relogin', 'session_policy_init', 'start_claude'].every((k) => X.GUIDE_GO[k].hello === true) && !X.GUIDE_GO.focus_chat.hello && !X.GUIDE_GO.open_partner_panel.hello, 'reason: guide_hello_marked_before_press');
    // ebab8 14:00 B5:客戶走「加一台主機」時,測試機那一行用客戶字、開發說明進鈕的提示;沒走指引時照舊
    // ebab8 22:1x 改:指引「加一台主機」帶到「登記一台伺服器」;測試機這一行不再借「主機 / 加一台主機」的字
    { const i0 = ws.indexOf('  const TH_G = '), i1 = ws.indexOf('  const thW = () => TH_L['); ok(i0 > 0 && i1 > i0, 'reason: b5_block_found');
      const box = { S: {}, esc: c.esc, askLang: () => 'zh-TW', thX: () => ({ title: '測試機' }), gSkipped: () => false, guideCur: (G) => G.cur };
      vm.createContext(box); vm.runInContext(ws.slice(i0, i1) + '\nthis.thClosed = thClosed;', box);
      box.S.guide = { cur: { proj: 'hosts', step: { id: 'host_add' } } }; const g = box.thClosed('開發用的功能', '從這台的 ssh 設定加');
      box.S.guide = null; const d = box.thClosed('開發用的功能', '從這台的 ssh 設定加');
      ok(g === d && /<b>測試機<\/b><span class="hv">開發用的功能<\/span>/.test(d) && !/加一台主機/.test(g), 'reason: guide_b5_host_words ' + g);
      const css = fs.readFileSync(path.join(__dirname, '../dist/ws.css'), 'utf8'); ok(/\.thh\{flex-wrap:wrap\}/.test(css) && /\.thh \.k\{white-space:nowrap\}/.test(css), 'reason: guide_b5_button_not_clipped'); }
    // ebab8 14:00 B6:Windows 配對頁不叫人開終端機、不出 aibd
    // Andy 11-29 08:39 / 08:50:三個平台都不出終端機、命令提示字元與指令;原始句是中性句(Linux 直接用),Mac / Windows 只換去哪裡點;box.os 決定平台(win 另有旗標)
    { const i0 = ws.indexOf('  const PAIR_GET = '), i1 = ws.indexOf('  function cdLeft() {'); ok(i0 > 0 && i1 > i0, 'reason: b6_block_found');
      const box = { win: true, os: 'windows' }; vm.createContext(box); vm.runInContext('const fpWin = () => this.win; const S = { get version() { return { os: __os() }; } }; const __os = () => this.os;\n' + ws.slice(i0, i1) + '\nthis.PAIR_WIN_SAY = PAIR_WIN_SAY; this.pairSay = pairSay; this.WM = PAIR_WAIT_MAC; this.PG = PAIR_GET; this.PA = PAIR_AGAIN; this.PH = PAIR_HOW1;', box);
      const plat = (p) => { box.win = p === 'win'; box.os = p === 'win' ? 'windows' : p === 'mac' ? 'macos' : 'linux'; };
      const src = box.PAIR_WIN_SAY.map(([a]) => a); const gone = src.filter((a) => !ws.includes(a)); ok(!gone.length, 'reason: b6_source_words_exist ' + gone.join(' | '));
      ok(box.pairSay(box.PG) === '從開始選單或桌面點「AIB」,它會打開這一頁並給你配對碼,把碼打在這裡。' && box.pairSay('這組碼過期了,' + box.PA) === '這組碼過期了,請從開始選單或桌面再點一次「AIB」', 'reason: b6_windows_start_menu_words ' + box.pairSay(box.PG));
      const all = src.map(box.pairSay); ok(all.every((x) => !/終端機|aibd/.test(x)), 'reason: b6_windows_no_terminal ' + all.filter((x) => /終端機|aibd/.test(x)).join(' | '));
      { const w = box.pairSay(box.WM); ok(/Windows Hello 視窗會寫同一組碼,一樣才輸入 PIN;不一樣按取消/.test(w) && !/AIB 的視窗/.test(w), 'reason: b6_wait_says_hello_compare_code ' + w); }
      { const j0 = ws.indexOf('  const PAIR_WAIT_TERM = '), j1 = ws.indexOf('  function cdLeft() {'); ok(j0 > 0 && j1 > j0 && ws.includes('return pairL(pairWaitSay(P.chan, P.kk)(`<div class="pairbox">${PAIR_WAIT_MAC}${P.short'), 'reason: pair_wait_selector_found');
        vm.runInContext('this.pairWaitSay = pairWaitSay; this.W0 = PAIR_WAIT_MAC; this.WT = PAIR_WAIT_TERM;', box); // 這段已在上面 PAIR_WIN_SAY 那段一起載入
        const W0 = '<div class="pairbox">' + box.W0 + '<div class="short">123456</div></div>', WT0 = '<div class="pairbox">' + box.WT + '<div class="short">123456</div></div>', pick = (chan, win) => { plat(win ? 'win' : 'mac'); return box.pairWaitSay(chan)(W0); };
        ok(pick('terminal-unverified', true) === WT0 && /Windows Hello 視窗會寫同一組碼/.test(pick('', true)) && /Windows Hello/.test(pick(undefined, true)), 'reason: pair_wait_terminal_channel_keeps_y');
        const mac = pick('', false); ok(/<h2>在本人確認視窗確認<\/h2><p>本人確認視窗會寫同一組碼,一樣才確認;不一樣按取消。<\/p>/.test(mac) && !/終端機|<b>y<\/b>/.test(mac) && /123456/.test(mac), 'reason: pair_wait_mac_touchid_words ' + mac);
        ok(!(/Touch ID/.test(mac) && /密碼/.test(mac)), 'reason: pair_wait_mac_touchid_and_password_together ' + mac); // 3e53b L1:Touch ID 機只收指紋,並列 = 暗示能打密碼
        // 11-29:頁面還沒讀到確認方式(channel undefined)的那一兩秒是中性句,不再是「到終端機確認」;終端機那句只在開發通道
        ok(pick('terminal-unverified', false) === WT0 && /到終端機確認/.test(WT0) && pick(undefined, false) === W0 && !/終端機|<b>y<\/b>/.test(W0), 'reason: pair_wait_terminal_words_only_on_dev_channel');
        plat('linux'); ok(box.pairWaitSay(undefined)(W0) === W0 && box.pairWaitSay('')(W0) === W0 && box.pairWaitSay('terminal-unverified')(W0) === WT0, 'reason: pair_wait_linux_neutral'); plat('win'); }
      // ebab8 11-27(Andy 10:14 截圖):配對在等本人確認時進度那步寫「等你在…確認(還有 N 秒)」、不算慢、不出再試一次;過了時間才寫原因
      { const h0 = ws.indexOf('  const pairHeld = '), h1 = ws.indexOf('  setInterval(pairHoldPaint, 1000);'); ok(h0 > 0 && h1 > h0, 'reason: pair_hold_block_found');
        const hb = { win: false, now: 1000000, sets: [] }; vm.createContext(hb);
        vm.runInContext('const fpWin = () => this.win; const S = { pair: null }; const PAIRING = { on: false }; const PAIR_HOLD = { on: false, chan: undefined, until: 0, at: 0 }; const PROG = { el: {}, done: false, st: { pair: { s: "cur", why: "" } } };\nconst progSet = (k, s, w, h) => { PROG.st[k] = { s, why: w || "", hint: h || "" }; this.sets.push([s, w]); };\nconst askLang = () => this.lang;\nDate.now = () => this.now;\n' + ws.slice(h0, h1) + '\nthis.X = { S, PAIRING, PAIR_HOLD, PROG, pairHeld, pairHoldSay, pairHoldPaint, pairHoldHint };', hb);
        const X = hb.X;
        ok(X.pairHoldSay('', 42) === '等你在本人確認視窗確認(還有 42 秒)' && X.pairHoldSay(undefined, null) === '等你在本人確認視窗確認' && X.pairHoldSay('terminal-unverified', 5) === '等你在終端機按 y(還有 5 秒)' && X.pairHoldSay('', 9, 'touch_id') === '等你用 Touch ID 確認(還有 9 秒)' && X.pairHoldSay('', 0, 'login_password') === '等你輸入登入密碼確認' && X.pairHoldSay('terminal-unverified', 0, 'touch_id') === '等你在終端機按 y', 'reason: pair_hold_words_mac');
        hb.win = true; ok(X.pairHoldSay('', 42) === '等你在 Windows Hello 視窗確認(還有 42 秒)' && X.pairHoldSay('', null) === '等你在 Windows Hello 視窗確認' && !/Alt\+Tab/.test(X.pairHoldSay('', 42)) && X.pairHoldSay('terminal-unverified', 5) === '等你在終端機按 y(還有 5 秒)', 'reason: pair_hold_words_win ' + X.pairHoldSay('', 42)); hb.win = false; // 6770f A2
        ok(!X.pairHeld(), 'reason: pair_hold_off_by_default');
        X.PAIR_HOLD.on = true; X.PAIRING.on = true; ok(X.pairHeld(), 'reason: pair_hold_while_redeem_confirms_in_page');
        X.pairHoldPaint(); ok(X.PROG.st.pair.s === 'hold' && X.PROG.st.pair.why === '等你在本人確認視窗確認', 'reason: pair_hold_paints_hold_not_slow ' + JSON.stringify(X.PROG.st.pair));
        X.PAIRING.on = false; X.S.pair = { view: 'wait' }; X.PAIR_HOLD.until = hb.now + 30000; X.pairHoldPaint(); ok(X.PROG.st.pair.s === 'hold' && /還有 30 秒/.test(X.PROG.st.pair.why), 'reason: pair_hold_counts_down');
        hb.now += 31000; X.pairHoldPaint(); ok(X.PROG.st.pair.s === 'slow' && /時間到了還沒確認/.test(X.PROG.st.pair.why), 'reason: pair_hold_times_out_with_reason');
        X.PAIR_HOLD.on = false; X.PROG.st.pair = { s: 'cur', why: '' }; X.pairHoldPaint(); ok(X.PROG.st.pair.s === 'cur', 'reason: pair_hold_not_when_not_confirming');
        // f163c e7e78fe4 N1:兌換還沒回(沒有到期)時不寫秒數,但從送出起 150 秒後轉 slow
        Object.assign(X.PAIR_HOLD, { on: true, until: 0, at: hb.now, chan: undefined, kk: '' }); X.PAIRING.on = true; X.PROG.st.pair = { s: 'cur', why: '' };
        hb.now += 60000; X.pairHoldPaint(); ok(X.PROG.st.pair.s === 'hold' && X.PROG.st.pair.why === '等你在本人確認視窗確認', 'reason: pair_hold_inflight_no_seconds ' + X.PROG.st.pair.why);
        hb.now += 91000; X.pairHoldPaint(); ok(X.PROG.st.pair.s === 'slow', 'reason: pair_hold_inflight_capped'); X.PAIRING.on = false; X.PAIR_HOLD.on = false;
        // 3e53b RULING F4 A2:Windows 的 Hello 窗可能在後面 ⇒ 等確認那行下面教人找「Windows 安全性」/ Alt+Tab;過半加粗;Mac 與終端機通道不出;四語
        { const ZH = '沒看到視窗?看工作列閃的『Windows 安全性』或按 Alt+Tab';
          hb.lang = 'zh-TW'; Object.assign(X.PAIR_HOLD, { on: true, until: hb.now + 30000, at: 0, chan: '', kk: '' }); X.PAIRING.on = true; X.PROG.st.pair = { s: 'cur', why: '' };
          X.pairHoldPaint(); ok(X.PROG.st.pair.s === 'hold' && X.PROG.st.pair.hint === '', 'reason: pair_hold_hint_not_on_mac ' + JSON.stringify(X.PROG.st.pair));
          hb.win = true; X.PAIR_HOLD.until = hb.now + 30000; X.pairHoldPaint(); ok(X.PROG.st.pair.hint === ZH && /Windows Hello/.test(X.PROG.st.pair.why), 'reason: pair_hold_hint_on_windows ' + JSON.stringify(X.PROG.st.pair));
          hb.now += 14000; X.pairHoldPaint(); ok(X.PROG.st.pair.hint === ZH, 'reason: pair_hold_hint_plain_before_half ' + X.PROG.st.pair.hint);
          hb.now += 2000; X.pairHoldPaint(); ok(X.PROG.st.pair.hint === '!' + ZH, 'reason: pair_hold_hint_bold_past_half ' + X.PROG.st.pair.hint);
          hb.lang = 'en'; X.pairHoldPaint(); ok(X.PROG.st.pair.hint === '!No window? Look for "Windows Security" flashing on the taskbar, or press Alt+Tab', 'reason: pair_hold_hint_follows_page_language ' + X.PROG.st.pair.hint);
          ok(['ja', 'ko'].every((l) => { hb.lang = l; return /Windows (セキュリティ|보안)/.test(X.pairHoldHint('')) && /Alt\+Tab/.test(X.pairHoldHint('')); }), 'reason: pair_hold_hint_four_languages');
          hb.lang = 'zh-TW'; ok(X.pairHoldHint('terminal-unverified') === '', 'reason: pair_hold_hint_not_on_terminal_channel');
          Object.assign(X.PAIR_HOLD, { until: 0, at: hb.now }); ok(X.pairHoldHint('') === ZH, 'reason: pair_hold_hint_inflight_plain');
          hb.now += 76000; ok(X.pairHoldHint('') === '!' + ZH, 'reason: pair_hold_hint_inflight_bold_past_half_of_cap');
          hb.win = false; X.PAIRING.on = false; X.PAIR_HOLD.on = false; X.PROG.st.pair = { s: 'cur', why: '' }; }
        // 接線:hold 不給再試一次;5 秒到時在等確認就不寫 slow;送出時照「在這頁確認」打開;awaiting_confirmation 帶到期;配對好了關掉
        ok(ws.includes("wh = r.state === 'slow' && r.why ?") && ws.includes(": r.state === 'hold' && r.why ? `<span>${esc(r.why)}</span>${r.hint ? `<span class=\"pgwin${r.hint.charAt(0) === '!' ? ' b' : ''}\">${esc(r.hint.replace(/^!/, ''))}</span>` : ''}` : '';") && ws.includes("if (pairHeld()) pairHoldPaint(); else progSet('pair', 'slow', '超過 5 秒:aibd 還沒回配對結果');") && ws.includes("Object.assign(PAIR_HOLD, { on: cip, chan: undefined, kk: '', until: 0, at: Date.now() });") && ws.includes("Object.assign(PAIR_HOLD, { on: true, chan: S.pair.chan, kk: S.pair.kk, until: Number(st.expires_in) > 0 ? Date.now() + Number(st.expires_in) * 1000 : 0 }); pairHoldPaint(); return; }") && ws.includes("S.paired = true; S.pair = null; PAIR_HOLD.on = false;") && ws.includes("r.state === 'cur' || r.state === 'slow' || r.state === 'hold'"), 'reason: pair_hold_wired'); }
      // ebab8 10:08 第 3 點:沒碼(直接開網址)⇒ 一句白話 + 「怎麼拿配對碼」鈕;按了才出步驟;兩平台同句型、只差第 1 步
      { vm.runInContext('this.pairHowHtml = pairHowHtml; this.NOC = PAIR_NOCODE;', box);
        ok(/^<p>這一頁還沒配對:要一組配對碼,才能用這台電腦的 AIB。<\/p>$/.test(box.NOC) && !/終端機|aib web/.test(box.NOC), 'reason: pair_nocode_plain_sentence');
        plat('mac'); const shut = box.pairHowHtml(false), mac = box.pairHowHtml(true); plat('linux'); const lin = box.pairHowHtml(true); plat('win'); const win = box.pairHowHtml(true);
        ok(shut === '<button type="button" class="ib" data-pairhow="1">怎麼拿配對碼</button>', 'reason: pair_nocode_how_button ' + shut);
        ok(/<li>用 Spotlight\(⌘ 空白鍵\)搜「AIB」打開<\/li>/.test(mac) && /按「配對」,再照畫面確認是你本人<\/li>/.test(mac) && /按「配對」,再照畫面確認是你本人<\/li>/.test(win) && /<li>從開始選單或桌面點「AIB」<\/li>/.test(win) && /<li>打開 AIB<\/li>/.test(lin) && !/Spotlight|開始選單/.test(lin), 'reason: pair_nocode_how_steps_per_platform ' + win + lin);
        ok([mac, win, lin].every((h) => !/終端機|命令提示字元|aib web|aibd|<code>/.test(h)), 'reason: pair_nocode_how_no_terminal_or_command ' + mac + win + lin);
        const tail = (h) => h.replace(/<li>[^<]*(<code>[^<]*<\/code>[^<]*)*<\/li>/, '');
        ok(tail(mac) === tail(win) && tail(lin) === tail(win) && (mac.match(/<li>/g) || []).length === 2 && (win.match(/<li>/g) || []).length === 2 && (lin.match(/<li>/g) || []).length === 2, 'reason: pair_nocode_how_same_shape_both');
        ok(ws.includes("<h2>配對這一頁</h2>${P.code || CODE.cur || PREFILL ? '<p>' + PAIR_GET + '</p>'") && ws.includes(" : PAIR_NOCODE + pairHowHtml(P.how)}") && ws.includes("if (x.closest('[data-pairhow]')) { S.pair = Object.assign({}, S.pair, { how: true }); return render(); }"), 'reason: pair_nocode_wired');
      // Andy 10:18(ebab8 轉)+ 3e53b PRE-READ-pair-reissue + c2f0b 15:02:「重新取得配對碼」鈕 ⇒ POST /api/v1/pair/reissue,新碼填進欄、焦點到配對、不自動送
      { const r0 = ws.indexOf('  const PAIR_RE = '), r1 = ws.indexOf('  async function loadPairPrefs() {'); ok(r0 > 0 && r1 > r0, 'reason: pair_reissue_block_found');
        const rb = { calls: [], resp: null, focused: 0 }; vm.createContext(rb);
        vm.runInContext('let pairShown = "x"; const PAIRING = { on: false }; const CODE = { exp: 0, gone: true, off: true, tries: 3 }; const S = { pair: { view: "code", msg: "配對已失效,請重新輸入配對碼" } };\nconst render = () => {}; const document = { querySelector: () => ({ focus: () => { this.focused++; } }) };\nconst fetch = async (u, o) => { this.calls.push([u, o]); const r = this.resp; return { ok: r.status === 200, status: r.status, json: async () => r.body }; };\nDate.now = () => 1000;\n' + ws.slice(r0, r1) + '\nthis.X = { PAIR_RE, PAIRING, CODE, S, pairReissue };', rb);
        const X = rb.X; (async () => {
          rb.resp = { status: 200, body: { code: 'abcde-fghjk', expires_in: 300, expires_at_ms: 999000 } }; await X.pairReissue();
          ok(rb.calls.length === 1 && rb.calls[0][0] === '/api/v1/pair/reissue' && rb.calls[0][1].method === 'POST' && !rb.calls[0][1].body && rb.calls[0][1].credentials === 'omit', 'reason: pair_reissue_posts_empty_same_origin');
          ok(X.S.pair.code === 'ABCDE-FGHJK' && X.CODE.cur === 'ABCDE-FGHJK' && X.CODE.exp === 999000 && !X.CODE.gone && !X.CODE.off && X.S.pair.msg === '' && X.S.pair.ok === '拿到新的配對碼了,按「配對」' && rb.focused === 1 && X.S.pair.view === 'code', 'reason: pair_reissue_fills_box_focuses_pair ' + JSON.stringify(X.S.pair));
          rb.resp = { status: 429, body: { reason: 'pair_reissue_too_often' } }; await X.pairReissue(); ok(X.S.pair.msg === '按太多次了,等幾分鐘再按' && !X.PAIR_RE.no && rb.focused === 1 && X.S.pair.code === 'ABCDE-FGHJK', 'reason: pair_reissue_429_plain');
          rb.resp = { status: 500, body: { reason: 'secret words' } }; await X.pairReissue(); ok(X.S.pair.msg === '沒拿到新的配對碼,照上面的方法拿' && !/secret/.test(JSON.stringify(X.S.pair)), 'reason: pair_reissue_other_error_no_aibd_words');
          rb.resp = { status: 200, body: { code: 'x"><b>' } }; await X.pairReissue(); ok(X.S.pair.code === 'ABCDE-FGHJK' && X.S.pair.msg === '沒拿到新的配對碼,照上面的方法拿', 'reason: pair_reissue_bad_code_ignored');
          rb.resp = { status: 409, body: { reason: 'pair_reissue_not_here' } }; await X.pairReissue(); ok(X.PAIR_RE.no === true, 'reason: pair_reissue_409_hides_button');
          const n = rb.calls.length; await X.pairReissue(); ok(rb.calls.length === n, 'reason: pair_reissue_not_after_409');
          X.PAIR_RE.no = false; rb.resp = { status: 404, body: null }; await X.pairReissue(); ok(X.PAIR_RE.no === true, 'reason: pair_reissue_old_aibd_hides_button');
          X.PAIR_RE.no = false; X.PAIR_RE.busy = true; const m = rb.calls.length; await X.pairReissue(); ok(rb.calls.length === m, 'reason: pair_reissue_one_at_a_time'); X.PAIR_RE.busy = false;
          X.PAIRING.on = true; await X.pairReissue(); ok(rb.calls.length === m, 'reason: pair_reissue_not_while_pairing'); X.PAIRING.on = false;
        })().catch(die);
        ok(ws.includes("${PAIR_RE.no ? '' : `<button type=\"button\" class=\"ib\" data-pairre=\"1\" ${PAIR_RE.busy || PAIRING.on ? 'disabled' : ''}>${PAIR_RE.busy ? '取得中…' : '重新取得配對碼'}</button>`}") && ws.includes("if (x.closest('[data-pairre]')) { pairReissue(); return; }") && !/pair\/reissue[^\n]*\.submit\(|requestSubmit/.test(ws.slice(r0, r1)), 'reason: pair_reissue_wired_no_auto_send'); }
        plat('win'); }
      // c2f0b 11-27 10:17:Mac 也有應用程式入口 ⇒ 拿碼的字換成「在應用程式資料夾點 AIB」(同 Windows 句型);終端機確認通道(按 y)兩句不換
      plat('mac'); vm.runInContext('this.PAIR_MAC_SAY = PAIR_MAC_SAY;', box);
      { const msrc = box.PAIR_MAC_SAY.map(([a]) => a), mac = msrc.map(box.pairSay);
        ok(msrc.every((a, i) => mac[i] !== a && !/終端機|命令提示字元|aib web|aibd/.test(mac[i])), 'reason: b6_mac_app_folder ' + mac.join(' | '));
        ok(box.pairSay(box.PG) === '用 Spotlight(⌘ 空白鍵)搜「AIB」打開,它會打開這一頁並給你配對碼,把碼打在這裡。' && box.pairSay('這組碼已經用過了,' + box.PA + ',拿新碼') === '這組碼已經用過了,請再用 Spotlight 搜「AIB」打開一次,拿新碼', 'reason: b6_mac_app_folder_words');
        // Linux 與其他平台:原始的中性句原樣出來,不寫 Spotlight、不寫開始選單、不寫終端機
        plat('linux'); const all = [box.PG, '這組碼過期了,' + box.PA, box.PH, box.WM]; ok(all.every((x) => box.pairSay(x) === x && !/Spotlight|開始選單|終端機|aib web|aibd/.test(x)) && box.PG === '打開 AIB,它會打開這一頁並給你配對碼,把碼打在這裡。' && box.PA === '請再打開一次 AIB', 'reason: pair_words_linux_neutral ' + all.join(' | ')); plat('mac');
        ok(box.PAIR_MAC_SAY.every(([a]) => ws.includes(a)), 'reason: b6_mac_source_words_exist'); }
      // f163c N1:終端機確認通道照原字(y),Windows Hello 通道才換字;channel 只從 /pair/status 讀
      ok(ws.includes("chan: typeof st.channel === 'string' ? st.channel : '', kk: typeof st.key_kind === 'string' ? st.key_kind : '' }") && ws.includes('return pairL(pairWaitSay(P.chan, P.kk)(`<div class="pairbox">${PAIR_WAIT_MAC}'), 'reason: pair_wait_words_follow_channel');
      // c2f0b 11-27 10:17:Mac 等確認框照 key_kind 只寫一種(Touch ID 或登入密碼,不並列);沒有這欄 / 不認得的值照中性;終端機通道與 Windows 不看它
      { vm.runInContext('this.KK = PAIR_WAIT_KK;', box); const W0 = '<div class="pairbox">' + box.W0 + '</div>', pk = (chan, kk, win) => { plat(win ? 'win' : 'mac'); return box.pairWaitSay(chan, kk)(W0); };
        const t = pk('', 'touch_id', false), pw = pk('', 'login_password', false);
        ok(/<h2>用 Touch ID 確認<\/h2>/.test(t) && !/密碼/.test(t) && /<h2>輸入登入密碼確認<\/h2>/.test(pw) && !/Touch ID|指紋/.test(pw), 'reason: pair_wait_key_kind ' + t + pw);
        ok(/在本人確認視窗確認/.test(pk('', '', false)) && /在本人確認視窗確認/.test(pk('', 'constructor', false)) && /到終端機確認/.test(pk('terminal-unverified', 'touch_id', false)) && pk(undefined, 'touch_id', false) === W0 && !/Touch ID/.test(pk('terminal-unverified', 'touch_id', false)) && /Windows Hello/.test(pk('', 'touch_id', true)), 'reason: pair_wait_key_kind_only_mac_touch_channel');
        plat('win'); }
      ok(["return pairL(pairSay('這組碼過期了,' + PAIR_AGAIN));", "'這組碼過期了,等 AIB 換一組新的…');", 'return pairL(pairWaitSay(P.chan, P.kk)(`<div class="pairbox">${PAIR_WAIT_MAC}', "'這組碼已經用過了,' + PAIR_AGAIN + ',拿新碼'", "'碼打錯了,對一下 AIB 給的碼再送'", '> 在這一頁確認就好</label>', 'return pairL(pairSay(`<form class="pairbox" id="pairf"', "msg = pairSay(c === 'pairing_rate_limited'"].every((x) => ws.includes(x)), 'reason: b6_pair_exits_wrapped'); }
    // 真 AIB 實看 B1:開出 2.0 席後後端仍回 start_claude ⇒ 頁面當 focus_chat(鈕「去說一句」、沒有 Touch ID 提示、路線只指 #inp)
    c.present = () => [{ seat_id: 'seat_a' }]; { const h = X.guideHtml(); ok(/data-ggo="focus_chat">去說一句<\/button>/.test(h) && !/data-ggo="start_claude"/.test(h) && !/ghello/.test(h), 'reason: guide_seat_open_goes_to_chat ' + h.slice(h.indexOf('data-ggo') - 10, h.indexOf('data-ggo') + 80)); }
    c.present = () => []; ok(/data-ggo="start_claude"/.test(X.guideHtml()), 'reason: guide_no_seat_still_start'); c.present = undefined;
    // 6770f 14:00:後端有開著的 2.0 席、還沒說話 ⇒ why=seat_open、next_act=focus_chat;四語都要有字(沒有字那行會空白)
    ok(['zh-TW', 'en', 'ja', 'ko'].every((L) => { const T = X.GUIDE_W[L] && X.GUIDE_W[L].why; return T && typeof T.seat_open === 'string' && T.seat_open.length > 4; }), 'reason: guide_why_seat_open_words');
    { const css = fs.readFileSync(path.join(__dirname, '../dist/ws.css'), 'utf8'); ok(/\.gx-cur>\.gxm>\.gxb,\.gx-fail>\.gxm>\.gxb\{padding:8px 10px/.test(css) && /\.gstep\.gcur \.ghello\{flex-basis:100%\}/.test(css) && /\.gskip\{position:absolute;bottom:16px;right:16px;/.test(css), 'reason: guide_layout_real_aib_b2_b4'); }
    // 終點挑法:面板關著 ⇒ + 開席;面板開著只挑面板裡的;「開」沒 disabled 才挑
    const L = X.GUIDE_GO.start_claude.to, hv = (m) => (s) => (s in m ? m[s] : null);
    const o = { ok: true, inDlg: false, disabled: false }, i = { ok: true, inDlg: true, disabled: false };
    ok(!L.includes('[data-startclaude="1"]'), 'reason: guide_points_at_removed_start_claude'); // 預覽版拿掉空狀態「開始用 Claude」(34f5413e3c),指引不留找不到的目標(fc7f9 21:39)
    ok(X.guidePick(L, hv({ '[data-add="1"]': o }), false) === '[data-add="1"]', 'reason: guide_pick_add');
    ok(X.guidePick(L, hv({ '[data-add="1"]': o, '.adlg.ap [data-apcat="life"]': i, '.adlg.ap [data-apsub="life:0"]': i, '.adlg.ap .afoot .go': Object.assign({}, i, { disabled: true }) }), true) === '.adlg.ap [data-apsub="life:0"]', 'reason: guide_pick_in_panel');
    ok(X.guidePick(L, hv({ '[data-add="1"]': o, '.adlg.ap .afoot .go': i }), true) === '.adlg.ap .afoot .go' && X.guidePick(['[data-add="1"]'], hv({ '[data-add="1"]': o }), true) === null, 'reason: guide_pick_dialog_only_inside');
    // 別的對話框 / 本人確認 / 配對碼 / 錯誤說明 ⇒ 拆層;只有「+ AI 夥伴」一個對話框才畫
    const fd = (sel, dl) => ({ querySelector: (s) => (sel.some((x) => s.split(',').includes(x)) ? {} : null), querySelectorAll: () => dl.map((ap) => ({ querySelector: () => (ap ? {} : null) })) });
    ok(!X.guideBlocked(fd([], [])) && !X.guideBlocked(fd([], [true])) && X.guideBlocked(fd([], [false])) && X.guideBlocked(fd([], [true, false])) && X.guideBlocked(fd(['.pgbg'], [])) && X.guideBlocked(fd(['[role="alert"]'], [true])) && X.guideBlocked(fd(['.anndlg'], [])), 'reason: guide_blocked_by_other_dialogs');
    c.S.banner = '連不上 AIB(重試中)'; c.S.bannerKind = 'err'; const dn = X.gDown(); c.S.bannerKind = 'ok'; const up = X.gDown(); c.S.banner = null;
    ok(dn === true && up === false && X.gDown() === false && /const G = S\.guide; if \(!G \|\| S\.pair \|\| gSkipped\(\) \|\| gDown\(\)\) return null;/.test(ws), 'reason: guide_layer_down_when_aib_down');
    ok(X.guidePathD(100, 80, [{ x: 10, y: 12, w: 20, h: 8 }]) === 'M0 0H100V80H0ZM10 12h20v8h-20Z', 'reason: guide_hole_path');
    // 第 6 步:打開面板記一次(不帶任何值),同時按兩次也只送一次;409 不算錯;version.acts 沒有就不送
    c.S.guide = G(cOk, aOk, fOk, st('tour', false, 'not_yet', 'open_partner_panel'));
    c.next = G(cOk, aOk, fOk, tOk, true);
    (async () => {
      await Promise.all([X.guideOnPanel(), X.guideOnPanel()]);
      ok(c.sent.length === 1 && c.sent[0][0] === 'guide_done' && c.sent[0][1] === undefined && c.S.gTourLine === true && c.S.gTourHere === true && c.S.guide.panel_lit === true, 'reason: guide_tour_once ' + JSON.stringify(c.sent));
      // Andy 11-30:讀取比寫入慢(按指引鈕時發出的那一次還在路上)⇒ 點一次就解鎖。用頁面自己的 guideLoad,不用替身
      { const cs = mk(); cs.S.guide = G(cOk, aOk, fOk, st('tour', false, 'not_yet', 'open_partner_panel')); let wrote = false, release, reads = 0;
        const locked = () => G(cOk, aOk, fOk, st('tour', false, 'not_yet', 'open_partner_panel'));
        Object.assign(cs, { AbortController, Date, soft: (p) => p, GUIDE_UNPAIRED: null, act: async () => { wrote = true; return { ok: true }; },
          get: async () => { reads++; const before = wrote; if (reads === 1) await new Promise((r) => { release = r; }); const g = before ? G(cOk, aOk, fOk, tOk, true) : locked(); return Object.assign({ projects: [] }, g); } });
        vm.runInContext(ws.slice(ws.indexOf('  function guideLoad('), ws.indexOf('  // Andy 11-30(andywin 實走):「去說一句」')) + '\nthis.guideLoad = guideLoad;', cs);
        const clicked = cs.guideLoad(); // 按指引那顆鈕當下發的讀取(寫入之前)
        const done = cs.X.guideOnPanel(); for (let i = 0; i < 5; i++) await new Promise((r) => setImmediate(r)); release(); await done; await clicked;
        ok(reads === 2 && cs.S.guide.panel_lit === true, 'reason: guide_tour_reads_after_write_not_before ' + reads);
        // 沒說要新的照舊併成一次;說要新的、幾個人一起要,也只多一次
        reads = 1; const first = cs.guideLoad(), same = cs.guideLoad(), f1 = cs.guideLoad(true), f2 = cs.guideLoad(true); ok(first === same, 'reason: guide_load_still_dedups'); await Promise.all([first, f1, f2]); ok(reads === 3, 'reason: guide_load_fresh_reads_once_more ' + reads); }
      const c2 = mk(); c2.S.guide = G(cOk, aOk, fOk, st('tour', false, 'not_yet', 'open_partner_panel')); c2.fail = Object.assign(new Error('x'), { status: 409 });
      await c2.X.guideOnPanel(); ok(c2.sent.length === 1 && !c2.S.gMsg && c2.loads === 1, 'reason: guide_tour_409_quiet');
      const c3 = mk(); c3.acts = []; c3.S.guide = G(cOk, aOk, fOk, st('tour', false, 'not_yet', 'open_partner_panel')); await c3.X.guideOnPanel(); ok(c3.sent.length === 0 && c3.S.gTourSent !== true, 'reason: guide_tour_needs_act'); // 90856 GD18 假咬:原本借 c2 的 guide(guideLoad 後已是 null)⇒ 第一行就 return,這條永遠綠;改用自己的第 6 步
      const c4 = mk(); c4.S.guide = G(cOk, aOk, st('first', false, 'none_yet', 'start_claude'), st('tour', false, 'after_first', 'open_partner_panel')); await c4.X.guideOnPanel(); ok(c4.sent.length === 0, 'reason: guide_tour_only_on_step_6');
    })().catch(die);
    // 略過:只存本機偏好、可以再看一次
    c.S.guide = G(st('claude', false, 'not_logged_in', 'provider_relogin'), aOk, fOk, st('tour', false, 'after_first', 'open_partner_panel'));
    X.guideSkip(true);
    ok(X.gSkipped() && c.localStorage.m['aib.guide.skip'] === '1' && /data-gagain="1">再看一次</.test(X.guideHtml()), 'reason: guide_skip_local_again');
    X.guideSkip(false); ok(!X.gSkipped() && !/data-gagain/.test(X.guideHtml()), 'reason: guide_unskip');
    // 客戶 11-26 18:5x(ebab8 急件):第 5 步「去說一句」蓋層只挖 #inp,送出鈕被吞 ⇒ 洞(ring)是整個輸入列 .send;關指引時把輸入框的字存回草稿
    { const r5 = mk(), rect = (x, y, w, h) => ({ left: x, top: y, width: w, height: h, right: x + w, bottom: y + h });
      const row = { r: rect(500, 700, 700, 90) }, inp = { r: rect(510, 710, 560, 70), closest: (q) => (q === '.send' ? row : null), disabled: false, getAttribute: () => null };
      r5.document = { querySelector: (q) => (q === '#inp' ? Object.assign(inp, { getBoundingClientRect: () => inp.r }) : q === '[data-ggo]' ? { getBoundingClientRect: () => rect(20, 400, 120, 30) } : null), querySelectorAll: () => [] };
      row.getBoundingClientRect = () => row.r; r5.S.guide = G(cOk, aOk, st('first', false, 'seat_open', 'focus_chat'), st('tour', false, 'after_first', 'open_partner_panel'));
      const R = r5.X.guideRouteOn();
      ok(R && R.sel === '#inp' && R.to === inp && R.ring === row && r5.X.GUIDE_GO.focus_chat.hole === '.send', 'reason: guide_step5_hole_is_whole_send_row ' + JSON.stringify(R && { sel: R.sel, ring: R.ring === row }));
      ok(ws.includes('const tr = (R.ring || R.to).getBoundingClientRect()'), 'reason: guide_paint_uses_ring');
      const k = mk(); k.S.mode = 'shared'; k.S.drafts = { shared: '' }; k.document = { getElementById: (id) => (id === 'inp' ? { value: '你好,我是第一次用', disabled: false } : null) };
      k.X.guideSkip(true); ok(k.S.drafts.shared === '你好,我是第一次用' && k.X.gSkipped(), 'reason: guide_skip_keeps_typed_text');
      const k2 = mk(); k2.S.mode = 'a1b2c'; k2.S.drafts = { a1b2c: '舊' }; k2.document = { getElementById: () => ({ value: '新的字', disabled: true }) }; k2.X.guideSkip(true);
      const k3 = mk(); k3.S.mode = 'shared'; k3.S.drafts = { shared: '留著' }; k3.document = { getElementById: () => null }; k3.X.guideSkip(true);
      ok(k2.S.drafts.a1b2c === '舊' && k3.S.drafts.shared === '留著', 'reason: guide_skip_disabled_or_no_box_keeps_draft'); }
    // f163c aa7164f7ed N1:組字中 Esc 不關指引要有行為測試(不只字串比對):真的 ws.js 監聽行 + 真的 IME / imeBusy 四行
    { const wl = ws.split('\n'), esc = wl.find((l) => l.includes("if (e.key === 'Escape' && document.getElementById('gtour')")), i0 = wl.findIndex((l) => l.startsWith('  const IME = { on: false'));
      ok(!!esc && i0 > 0 && wl[i0 + 3].startsWith('  const imeBusy = '), 'reason: guide_esc_ime_lines_found');
      const kb = vm.createContext({ Date, skipped: 0, ls: [], guideSkip: () => { kb.skipped++; }, document: { getElementById: (id) => (id === 'gtour' ? {} : null), addEventListener: (t, f) => kb.ls.push([t, f]) } });
      vm.runInContext(wl.slice(i0, i0 + 4).join('\n') + '\n' + esc.trim() + '\nthis.IME = IME;', kb);
      const kd = kb.ls.find((x) => x[0] === 'keydown')[1], hit = (e) => { const n = kb.skipped; kd(Object.assign({ key: 'Escape', timeStamp: 10000 }, e)); return kb.skipped - n; };
      ok(hit({ isComposing: true }) === 0 && hit({ keyCode: 229 }) === 0, 'reason: guide_esc_while_composing_closes');
      kb.IME.on = true; kb.IME.since = Date.now(); ok(hit({}) === 0, 'reason: guide_esc_while_ime_on_closes'); kb.IME.on = false;
      kb.IME.end = 9950; ok(hit({}) === 0, 'reason: guide_esc_right_after_compose_closes'); kb.IME.end = -1e9;
      ok(hit({}) === 1 && hit({ key: 'Enter' }) === 0, 'reason: guide_esc_plain_does_not_close'); }
    // 接線(靜態):暗格點了不動作、指引鈕走原本那顆、打開面板記第 6 步、畫完重算路線、讀 guide、面板套暗格、配對頁加清單
    ok(/async function onMainClick\(e\) \{\n    const x = e\.target;\n    if \(x\.closest\('\.gdim'\)\) return;/.test(ws), 'reason: guide_dim_click_does_nothing');
    ok(/S\.rg = null; S\.rgMsg = null;\n      guideOnPanel\(\);\n      render\(\);/.test(ws) && /function render\(\) \{\n    guidePaintSoon\(\);/.test(ws) && /if \(!S\.gInit \|\| prevN !== nextN\) \{ S\.gInit = true; guideLoad\(true\)\.then\(\(\) => renderSoft\(\)\)\.catch\(\(\) => \{\}\); \}/.test(ws), 'reason: guide_wired');
    // loadCore 不得 await guideLoad()、首屏只等 seats/sessions/now、用 bumpGen AbortController + gen、背景 Promise.allSettled、slotsDone 才 loadRejoin
    {
      const lcBody = ws.slice(ws.indexOf('  async function loadCore()'), ws.indexOf('  async function loadOut('));
      ok(!/await\s+guideLoad\s*\(/.test(lcBody) && !/8000/.test(lcBody) && /Promise\.allSettled\(/.test(lcBody) && /gen !== \(S\.gen \|\| 0\)/.test(lcBody) && /guideLoad\(true\)\.then\(\(\) => renderSoft\(\)\)/.test(lcBody) && ws.includes('S.slotsDone && !S.aslots'), 'reason: loadcore_must_not_await_guide');
      const firstAwait = lcBody.slice(lcBody.indexOf('await Promise.all(['), lcBody.indexOf(']);', lcBody.indexOf('await Promise.all([')));
      ok(firstAwait.includes('/api/v1/seats') && firstAwait.includes('/api/v1/sessions') && firstAwait.includes('/api/v1/now') && !/inbox|version|thermal|metrics|contacts|slots|usage|hosts/.test(firstAwait), 'reason: loadcore_first_paint_only_three');
      let gCalls = 0, gRes = null;
      const gBox = { S: { gen: 1 }, soft: (p) => p, get: () => { gCalls++; return new Promise((r) => { gRes = r; }); }, GUIDE_UNPAIRED: null, AbortController, Date, Array };
      vm.createContext(gBox);
      vm.runInContext(ws.slice(ws.indexOf('  function guideLoad('), ws.indexOf('  // 真 AIB 實看 B1')) + '\nthis.gl = guideLoad;', gBox);
      const p1 = gBox.gl(), p2 = gBox.gl();
      ok(gCalls === 1 && p1 === p2 && !!gBox.S.gBusy, 'reason: guideload_inflight_dedup');
      gRes({ projects: [{ id: 'start', steps: [] }] });
      lateChecks.push(p1.then(() => { ok(gBox.S.gBusy === null && !!gBox.S.guide, 'reason: guideload_inflight_clear'); }));
      // Andy 11-30:送出 → 席回一行 → 指引不用重新整理就前進(連續輸出只重讀一次;沒停在這一步不重讀)
      { const timers = [], reads = [], paints = []; let done = false, out = [{ type: 'assistant' }];
        const box = { S: { gen: 0, out: {}, guide: null, gBusy: null }, GUIDE_UNPAIRED: null, AbortController, Date, Array, Promise, soft: (p) => p, lastSession: () => ({ id: 's1' }), renderSoft: () => paints.push(done), setTimeout: (f) => { timers.push(f); return timers.length; }, encodeURIComponent,
          get: async (u) => { if (u === '/api/v1/guide') { reads.push(u); return { panel_lit: false, projects: [{ id: 'start', steps: [{ id: 'first', done, why: done ? 'ok' : 'none_yet' }] }] }; } const o = out; out = []; return { output: o, next: 1 }; } };
        vm.createContext(box);
        vm.runInContext(ws.slice(ws.indexOf('  const GUIDE_STEPS = '), ws.indexOf('\n', ws.indexOf('  const GUIDE_STEPS = '))) + '\n' + ws.slice(ws.indexOf('  const gProj = '), ws.indexOf('  // 新手期 = aibd')) + ws.slice(ws.indexOf('  function guideLoad('), ws.indexOf('  // 真 AIB 實看 B1')) + ws.slice(ws.indexOf('  async function loadOut('), ws.indexOf('  const threadId = ')) + '\nthis.F = { guideLoad, loadOut, gFirstWaiting };', box);
        lateChecks.push((async () => { const tick = () => new Promise((r) => setImmediate(r));
          const fire = () => { ok(timers.length === 1, 'reason: guide_first_nudge_not_queued ' + timers.length); timers.shift()(); };
          await box.F.guideLoad(); ok(box.F.gFirstWaiting() === true && reads.length === 1, 'reason: guide_first_waiting');
          done = true; await box.F.loadOut('seat_a'); out = [{ type: 'assistant' }]; await box.F.loadOut('seat_a'); ok(timers.length === 1 && reads.length === 1, 'reason: guide_first_output_nudges_once ' + timers.length);
          fire(); await tick(); await tick(); await tick();
          ok(reads.length === 2 && box.F.gFirstWaiting() === false && paints.includes(true), 'reason: guide_first_advances_without_reload ' + reads.length);
          out = [{ type: 'assistant' }]; await box.F.loadOut('seat_a'); ok(timers.length === 0, 'reason: guide_first_done_no_more_reads');
          const spin = async () => { for (let i = 0; i < 5; i++) await tick(); };
          // 3e53b L2:重讀過還沒打勾 ⇒ 下一批輸出要能再排(旗標沒清掉,之後全部擋住 = 原症狀)
          done = false; await box.F.guideLoad(); out = [{ type: 'assistant' }]; await box.F.loadOut('seat_a'); fire(); await spin();
          out = [{ type: 'assistant' }]; await box.F.loadOut('seat_a'); ok(box.F.gFirstWaiting() === true && timers.length === 1, 'reason: guide_first_nudge_again_after_read ' + timers.length);
          fire(); await spin();
          // 3e53b L1:回話時正有一次讀在路上(它拿到的是舊結果)⇒ 等它完再讀一次
          let release; const get0 = box.get; box.get = async (u) => { if (u !== '/api/v1/guide') return get0(u); const stale = await get0(u); await new Promise((r) => { release = r; }); return stale; };
          const inflight = box.F.guideLoad(); await spin(); box.get = get0;
          done = true; out = [{ type: 'assistant' }]; await box.F.loadOut('seat_a'); fire(); await spin();
          const n = reads.length; release(); await inflight; await spin();
          ok(reads.length === n + 1 && box.F.gFirstWaiting() === false, 'reason: guide_first_waits_for_read_in_flight ' + reads.length + ' ' + n);
          // 3e53b L5:在路上的那一次讀失敗了 ⇒ 照樣再讀、旗標照清(不然之後全部擋住)
          done = false; await box.F.guideLoad(); await spin(); let fail;
          box.get = async (u) => { if (u !== '/api/v1/guide') return get0(u); await new Promise((r, j) => { fail = j; }); };
          const dead = box.F.guideLoad().catch(() => {}); await spin(); box.get = get0;
          done = true; out = [{ type: 'assistant' }]; await box.F.loadOut('seat_a'); fire(); await spin();
          const m = reads.length; fail(new Error('net')); await dead; await spin();
          ok(reads.length === m + 1 && box.F.gFirstWaiting() === false && !box.S.gNudge, 'reason: guide_first_survives_failed_read ' + reads.length + ' ' + m);
        })()); }
      // 寫完 / 聽到變了之後的重讀都要新的一次(併到之前發出的 = Andy 的兩次點擊)
      ok(["if (GUIDE_ACTS.has(type) && S.gInit && typeof guideLoad === 'function') guideLoad(true).then(", 'R.busy = false; render(); guideLoad(true).then(', 'H.busy = false; render(); guideLoad(true).then(', "if (typeof guideLoad === 'function') guideLoad(true).then(() => render())", 'test(blk)) guideLoad(true).then(', 'await guideLoad(true); render();'].every((x) => ws.includes(x)), 'reason: guide_reload_after_write_is_fresh');
      ok(/if \(typeof guideNudge === 'function' && Date\.now\(\) - \(S\.gAt \|\| 0\) > 5000 && S\.sessions\.some\(\(x\) => x\.state === 'running'\)\) guideNudge\(\);/.test(lcBody), 'reason: guide_first_fallback_in_tick');
      // checking 與 ? 不出按鈕且 guideCur 不跳到後面步驟
      const cBox = mk();
      const gChk = G(st('claude', false, 'checking', 'provider_install'), aOk, st('first', false, 'none_yet', 'start_claude'), st('tour', false, 'after_first', 'open_partner_panel'));
      ok(cBox.X.guideCur(gChk) === null, 'reason: guide_checking_must_not_skip');
      cBox.S.guide = gChk;
      const hChk = cBox.X.guideHtml();
      ok(hChk.includes('檢查中…') && !hChk.includes('data-ggo='), 'reason: guide_checking_must_not_render_btn');
      const gUns = G(st('claude', null, 'unknown', 'provider_install'), aOk, st('first', false, 'none_yet', 'start_claude'), st('tour', false, 'after_first', 'open_partner_panel'));
      ok(cBox.X.guideCur(gUns) === null, 'reason: guide_unsure_must_not_skip');
      cBox.S.guide = gUns;
      ok(!cBox.X.guideHtml().includes('data-ggo='), 'reason: guide_unsure_must_not_render_btn');
      // renderSoft: S.add 或 dialog[open] 開著時不呼叫 render()
      let rCalls = 0;
      const rsBox = { S: { add: { step: 1 } }, render: () => { rCalls++; }, guideHtml: () => '<div class="gbox">ok</div>', document: { querySelector: () => null, activeElement: null } };
      vm.createContext(rsBox);
      vm.runInContext(ws.slice(ws.indexOf('  function renderSoft()'), ws.indexOf('  function render()')) + '\nthis.rs = renderSoft;', rsBox);
      rsBox.rs(); ok(rCalls === 0, 'reason: rendersoft_must_skip_when_add_open');
      rsBox.S.add = null; rsBox.rs(); ok(rCalls === 1, 'reason: rendersoft_must_render_when_idle');
      // act() 輪詢/讀取/輸入類不重讀 guideLoad()、只有會改指引事實的寫入 act 才重讀
      let agCalls = 0;
      const aBox = { S: { gInit: true }, call: () => Promise.resolve({ ok: true }), guideLoad: () => { agCalls++; return Promise.resolve(); }, renderSoft: () => {}, Object, Set };
      vm.createContext(aBox);
      vm.runInContext(ws.slice(ws.indexOf('  const GUIDE_ACTS ='), ws.indexOf('  const soft =')) + '\nthis.act = act;', aBox);
      { const gs = (ws.split('  const GUIDE_ACTS = new Set([')[1] || '').split(']);')[0].replace(/\/\/.*$/gm, ''); ok(['managed_host_add', 'managed_host_remove', 'test_host_add', 'host_add'].every((a) => gs.includes("'" + a + "'")), 'reason: guide_not_reloaded_after_host_change'); }
      const noGuideActs = ['thread_read', 'provider_relogin_state', 'seat_tick_list', 'test_host_list', 'acct_list', 'skill_list', 'skill_read', 'seat_input'];
      lateChecks.push(Promise.all(noGuideActs.map((t) => aBox.act(t, {}))).then(() => {
        ok(agCalls === 0, 'reason: act_must_not_trigger_guide_on_poll');
        return Promise.all([aBox.act('seat_open', {}), aBox.act('provider_relogin_code', {}), aBox.act('session_policy_init', {})]).then(() => {
          ok(agCalls === 3, 'reason: act_must_trigger_guide_on_state_change');
        });
      }));
    }
    ok(/\$\{S\.add \? guideDim\(addHtml\(\)\) : ''\}/.test(ws) && /<div class="apsrc">\$\{esc\(apSrc\(\)\)\}<\/div>\$\{guideTourLine\(\)\}/.test(ws) && /\$\{guidePreHtml\(\)\}\$\{pairHtml\(\)\}/.test(ws) && /<b>專案<\/b><small>唯讀<\/small><\/div>\$\{guideHtml\(\)\}/.test(ws), 'reason: guide_placed_in_existing_screens');
    ok(/if \(!R \|\| !R\.to\) \{ if \(old\) old\.remove\(\); return; \}/.test(ws) && /if \(!\(guideNew\(G\) \|\| \(S\.gTourHere && cur\.proj === 'hosts'\)\)\) return null;/.test(ws) && /if \(!gOwn\(GUIDE_GO, na\) \|\| guideBlocked\(document\)\) return null;/.test(ws), 'reason: guide_layer_not_built_when_done');
    const css = fs.readFileSync(path.join(__dirname, '..', 'dist', 'ws.css'), 'utf8');
    ok(/\.gtour\{position:fixed;inset:0;z-index:60;pointer-events:none\}/.test(css) && /\.gtour \.gsvg\{[^}]*pointer-events:none\}/.test(css) && /\.gtour \.gline\{[^}]*pointer-events:none;/.test(css) && /\.gtour \.gring\{[^}]*pointer-events:none;/.test(css) && /\.gtour \.gdimp\{[^}]*pointer-events:visiblePainted\}/.test(css) && /\.gtour \.gskip\{[^}]*pointer-events:auto/.test(css), 'reason: guide_layer_clicks_fall_through');
    ok(/@media \(prefers-reduced-motion:reduce\)\{\.gtour \.gline,\.gtour \.gring\{animation:none\}\}/.test(css), 'reason: guide_reduced_motion_static');
    ok(/for \(const x of guideExits\(document\)\) \{ const r = x\.getBoundingClientRect\(\); if \(r\.width\) holes\.push\(gRect\(r, 3\)\); \}/.test(ws) && /const guideExits = \(doc\) => Array\.from\(doc\.querySelectorAll\('\.adlg\.ap \[data-addx\]'\)\);/.test(ws), 'reason: guide_panel_close_stays_clickable');
    ok(/if \(e\.target\.closest\('\[data-gskip\]'\)\) return guideSkip\(true\); if \(guideBlocked\(document\)\) d\.remove\(\); \}\);/.test(ws) && /new MutationObserver\(\(ms\) => \{ if \(document\.getElementById\('gtour'\) && ms\.some\(\(m\) => !\(m\.target\.closest && m\.target\.closest\('#gtour'\)\)\)\) guidePaintSoon\(\); \}\)\.observe\(document\.body \|\| document\.documentElement, \{ childList: true, subtree: true \}\);/.test(ws) && !/dispatchEvent|\.click\(\)/.test(ws.slice(ws.indexOf('  function guidePaint() {'), ws.indexOf('  // ---------- 新用戶指引 end'))), 'reason: guide_layer_rechecks_without_render');
    ok(ws.includes(`document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && document.getElementById('gtour') && !(typeof imeBusy === 'function' && imeBusy(e))) guideSkip(true); });`) && /class="k gskip" data-gskip="1"/.test(ws), 'reason: guide_skip_esc_visible');
  }
  ok(/const soleSeat = \(\) => \{ const L = present\(\)\.filter\(\(s\) => !isArch\(s\)\); return L\.length === 1 && !isLegacy\(L\[0\]\) \? L\[0\] : null; \};/.test(ws) && /寫一句送出,就交給 @' \+ esc\(seatName\(soleSeat\(\)\)\)/.test(ws), 'reason: sole_seat_words');
  ctx.apPick(A, 'design:0');
  ok(A.mode === 'dgrs' && A.role === 'author' && A.persona === 'u2', 'reason: s1_pick_mode_role');
  ctx.apRecentSave('tech:0'); ctx.apRecentSave('writing:1'); ctx.apRecentSave('tech:0'); ctx.apRecentSave('custom:0'); ctx.apRecentSave('life:0'); ctx.apRecentSave('learn:0');
  ok(JSON.stringify(ctx.apRecent()) === JSON.stringify(['learn:0', 'life:0', 'tech:0']), 'reason: s1_recent_order ' + JSON.stringify(ctx.apRecent()));
  // 接回:帶交接單開頭、開交接單那列;開好記最近用過
  ok(/A\.ho = '~\/\.ez2-aib\/pending\/HANDOFF-' \+ code \+ '-'; A\.rowOpen = 'ho';/.test(ws), 'reason: s1_back_prefill');
  ok(/apRecentSave\(A\.plan\);\n      S\.add = null;/.test(ws), 'reason: s1_recent_not_saved');
  ok(/位在工作\$\{q \? ' \/ ' \+ q \+ ' 位排隊中' : ''\}/.test(ws), 'reason: s1_counts');
  ok(/prefers-reduced-motion:reduce\)\{\.adlg\.ap \.apc,\.adlg\.ap \.aprb\{transition:none\}/.test(read('apps/web/dist/ws.css')), 'reason: s1_reduced_motion');
}

// §35b S1 預覽回饋修正(fc7f9 11-23,ebab8 ORDER-s1fix;Andy 在 47780 真瀏覽器看到的)
{
  const fnSrc = (name) => { const a = ws.indexOf('  function ' + name + '('); const b = ws.indexOf('\n  }\n', a); return a >= 0 && b > a ? ws.slice(a, b + 4) : ''; };
  const blk = (ws.split('  const APS = ')[1] || '').split('  function apCounts()')[0];
  const doc = { grid: null, querySelector: (q) => (q === '.adlg.ap .apcats' ? doc.grid : null), activeElement: null };
  const ctx = vm.createContext({ document: doc, localStorage: { getItem: () => null, setItem: () => {} }, personas: () => [['u1', '研究專家甲'], ['u3', '研究專家丙'], ['u2', '頁面工程師乙']], brainPreselect: () => {}, idem: () => 'k', personaHasBrain: (u) => u === 'u3', personaBuiltin: () => false, pbW: () => ['AIB 夥伴', '內建'], S: {}, chBox: () => '<div class="apsubs apchat">chat</div>',
    esc: (x) => String(x).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c])) });
  vm.runInContext('const APS = ' + blk + fnSrc('apCols') + fnSrc('apKeep') + fnSrc('apRestore') + fnSrc('apTop') + '\nthis.F = { AP_CATS, apPick, apCols, apKeep, apRestore, apTop };', ctx);
  const F = ctx.F;
  // 1. 小分類插在被點那一列的最後一顆後面:3 欄時點第 5 顆(index 4)⇒ 插在 index 5 之後;深底金框小標、卡片依序浮現
  ok(F.apCols() === 4, 'reason: s1b_cols_default');
  const A = { cat: AP_CATS_ID(F, 4), plan: '' };
  function AP_CATS_ID(G, i) { return G.AP_CATS[i].id; }
  let h = F.apTop(A);
  const order = [...h.matchAll(/data-apcat="([a-z]+)"|class="apsubs"/g)].map((m) => m[1] || 'SUBS');
  ok(order.indexOf('SUBS') === 8 && order[7] === F.AP_CATS[7].id, 'reason: s1b_subs_not_after_row ' + order.join(','));
  ok(new RegExp('<div class="apst">' + F.AP_CATS[4].ic + ' ' + F.AP_CATS[4].zh + ' 的方案</div>').test(h) && /data-sty="animation-delay:45ms"/.test(h) && !/ style="/.test(h), 'reason: s1b_subs_title_or_stagger');
  doc.grid = { clientWidth: 3 * 138 - 8 }; A.cat = F.AP_CATS[0].id; h = F.apTop(A);
  ok([...h.matchAll(/data-apcat="([a-z]+)"|class="apsubs"/g)].map((m) => m[1] || 'SUBS').indexOf('SUBS') === 3, 'reason: s1b_cols_measured');
  ok(/<em class="">06<\/em><b>研究與數據<\/b>/.test(h) && /<em class="sens">09–12·15<\/em>/.test(h) && /class="apc  util" data-apcat="custom"/.test(h) && / · 2 個人格<\/i>/.test(F.apTop({ cat: 'research', plan: '' })), 'reason: s1b_cat_num_or_count');
  A.cat = F.AP_CATS[F.AP_CATS.length - 1].id; h = F.apTop(A); ok(/class="apsubs apchat"/.test(h) && h.lastIndexOf('class="apsubs') > h.lastIndexOf('data-apcat='), 'reason: s1b_last_row'); // 最後一類是 ⚙️ 自訂 ⇒ 那一塊是對話框
  const css = read('apps/web/dist/ws.css');
  ok(/\.adlg\.ap \.apsubs\{grid-column:1\/-1;[^}]*background:var\(--bg\);border:1px solid var\(--gold\)/.test(css) && /\.adlg\.ap \.apst\{font-size:12px;color:var\(--gold\)\}/.test(css) && /animation:apdrop/.test(css) && /\.adlg\.ap \.apsubs,\.adlg\.ap \.apsubs \.apc\{animation:none\}/.test(css), 'reason: s1b_subs_css');
  // 2. 重畫前後加夥伴視窗停在原地、焦點回到同一顆;展開的那一列捲進視野
  const mkEl = (attrs) => ({ attributes: Object.entries(attrs).map(([name, value]) => ({ name, value })), focused: 0, focus() { this.focused++; } });
  const btn = mkEl({ 'data-aprow': 'mode', class: 'aprh' });
  const dlg = { scrollTop: 420, contains: (x) => x === btn, querySelector: (q) => (q === '[data-aprow="mode"]' ? btn2 : q === '.aprow.open' ? row : null) };
  const btn2 = mkEl({ 'data-aprow': 'mode' }); const row = { seen: 0, scrollIntoView(o) { this.seen = o && o.block === 'nearest' ? 1 : 0; } };
  doc.activeElement = btn;
  const root = { querySelector: (q) => (q === '.adlg' ? dlg : null) };
  const k = F.apKeep(root);
  ok(k && k.top === 420 && k.fk === '[data-aprow="mode"]', 'reason: s1b_keep ' + JSON.stringify(k));
  dlg.scrollTop = 0; ctx.S.add = { reveal: true }; F.apRestore(root, k);
  ok(dlg.scrollTop === 420 && btn2.focused === 1 && row.seen === 1 && ctx.S.add.reveal === null, 'reason: s1b_restore');
  ok(F.apKeep({ querySelector: () => null }) === null, 'reason: s1b_keep_without_dialog');
  // f163c L1(REVIEW-s1fix pre):焦點那顆的 data- 值含引號 / 換行,拼出來的選擇器不能讓 render 拋例外
  { const bad = mkEl({ 'data-apsub': 'x"]\n,[y' }); const dl = { scrollTop: 5, contains: (x) => x === bad }; doc.activeElement = bad;
    const k2 = F.apKeep({ querySelector: (q) => (q === '.adlg' ? dl : null) });
    ok(k2 && k2.top === 5 && k2.fk === null, 'reason: s1b_keep_unsafe_value ' + JSON.stringify(k2));
    ctx.CSS = { escape: (v) => v.replace(/["\n\]\[,]/g, (c) => '\\' + c) }; const k3 = F.apKeep({ querySelector: (q) => (q === '.adlg' ? dl : null) }); ctx.CSS = undefined;
    ok(k3 && k3.fk === '[data-apsub="x\\"\\]\\\n\\,\\[y"]', 'reason: s1b_keep_css_escape ' + JSON.stringify(k3)); doc.activeElement = btn; }
  ok(/    const apK = apKeep\(el\); \/\/ S1b 2\n/.test(ws) && /\n    apRestore\(el, apK\); \/\/ S1b 2/.test(ws) && ws.indexOf('apRestore(el, apK)') > ws.indexOf('${S.add ? addHtml() : \'\'}'), 'reason: s1b_render_not_wired');
  ok(/S\.add\.rowOpen = S\.add\.rowOpen === rw\.dataset\.aprow \? null : rw\.dataset\.aprow; S\.add\.reveal = !!S\.add\.rowOpen;/.test(ws), 'reason: s1b_row_reveal');
  // 3. 品牌:橫向、每家一句說明、說明不是橢圓框
  // Andy 04:4x(ORDER-s1fix 第 6 條):品牌改下拉,一項 = 品牌 · aibd 給的預設模型;開不了的列著、disabled、寫原因;選了才換、不支援的模式退回討論研究
  ok(ws.includes("const p = providers().find((x) => x.key === k && x.open);") && ws.includes("if (!p.modes.includes(S.add.mode)) S.add.mode = 'safe';") && /\.adlg \.apsel\{width:100%;min-height:42px/.test(css), 'reason: s1d_brand_select');
  // S1f(08de5 A13 + Andy 05:1x):下拉逐個列 aibd 給的模型(預設第一),沒有清單才只列預設;開不了整組灰寫原因;值 = 品牌|模型;開品牌列或換一家就重讀 version + usage
  { const src = ['  const apPvLabel = ', '  const apPvModel = ', '  const apPvWhy = ', '  function apPvOpts(', '  function apPvItems('].map((h) => { const i = ws.indexOf(h); return i < 0 ? '' : h.startsWith('  function') ? ws.slice(i, ws.indexOf('\n  }\n', i) + 4) : ws.slice(i, ws.indexOf('\n', i) + 1); }).join('');
    const cx = vm.createContext({ esc: (x) => String(x).replace(/[&<>"]/g, (c) => '&#' + c.charCodeAt(0) + ';'), dfltModel: (id) => (id === 'claude' ? 'opus' : '') }); vm.runInContext(src + '\nthis.O = apPvOpts; this.M = apPvModel; this.I = apPvItems;', cx);
    const cl = { key: 'claude', id: 'claude', name: 'Claude', open: true, models: [{ id: 'opus', label: 'Opus <x>', dflt: true }, { id: 'sonnet', label: 'Sonnet', used: true }] };
    const h1 = cx.O(cl, cl, { provider: 'claude', model: 'sonnet' });
    ok(h1.includes('<optgroup label="Claude">') && h1.includes('<option value="claude|" >Claude · Opus &#60;x&#62;(預設)</option>') && h1.includes('<option value="claude|sonnet" selected>Claude · Sonnet(用過)</option>'), 'reason: s1f_models_listed');
    ok(/<optgroup label="Grok — 不能選:這版還不能開" disabled><option value="grok\|" disabled>Grok · 它自己的預設模型<\/option><\/optgroup>/.test(cx.O({ key: 'grok', id: 'grok', name: 'Grok', open: false, why: '這版還不能開' }, cl, {})), 'reason: s1f_closed_group');
    // ebab8 BUG-addai-picker B1:清單沒有預設那列 ⇒ 補「它自己的預設模型」在最前面，沒設時選它
    { const cn = { key: 'claude', id: 'claude', name: 'Claude', open: true, models: [{ id: 'fable', label: 'fable' }, { id: 'opus', label: 'opus' }] };
      const b1 = cx.O(cn, cn, { provider: 'claude' }), b1m = cx.O(cn, cn, { provider: 'claude', model: 'opus' });
      ok(b1.startsWith('<optgroup label="Claude"><option value="claude|" selected>Claude · 它自己的預設模型</option><option value="claude|fable" >') && b1m.includes('<option value="claude|" >Claude · 它自己的預設模型</option>') && b1m.includes('<option value="claude|opus" selected>') && !h1.includes('它自己的預設模型'), 'reason: b1_no_default_row ' + b1.slice(0, 200)); }
    ok(ws.includes(": String(m.label || m.id).replace(/\\([^()]*內建別名[^()]*\\)$/, '').slice(0, 80))"), 'reason: b1_alias_note_every_row');
    { // Andy 21:01(n=57 一個下拉 19 列「這個太長了」):品牌分頁 + 只列這一家的模型;值照舊 品牌|模型
      const so = cx.O(cl, cl, { provider: 'claude', model: 'sonnet' }, true);
      ok(!so.includes('optgroup') && so.includes('<option value="claude|" >Opus &#60;x&#62;(預設)</option>') && so.includes('<option value="claude|sonnet" selected>Sonnet(用過)</option>') && !so.includes('Claude · '), 'reason: brand_tab_solo_models ' + so);
      ok(h1.includes('<optgroup label="Claude">') && h1.includes('Claude · Sonnet'), 'reason: brand_tab_old_opts_kept');
      { // 自製選單的清單 = 原本 solo select 同一套值、字、選中
        const it = cx.I(cl, cl, { provider: 'claude', model: 'sonnet' }), fromOpts = [...so.matchAll(/<option value="([^"]*)" (selected)?>([^<]*)<\/option>/g)].map((m) => [m[1], m[3], !!m[2]]);
        const dec = (x) => String(x).replace(/&#(\d+);/g, (_, n) => String.fromCharCode(Number(n)));
        ok(JSON.stringify(it.map((o) => [o.v, o.t, !!o.sel])) === JSON.stringify(fromOpts.map(([v, t, s]) => [dec(v), dec(t), s])) && it.length >= 2, 'reason: brand_tab_items_match_opts ' + JSON.stringify(it));
      }
      const i0 = ws.indexOf('  const apPvN = '), nx = vm.createContext({}); vm.runInContext(ws.slice(i0, ws.indexOf('\n', i0) + 1) + 'this.N = apPvN;', nx);
      ok(nx.N({ models: null }) === 1 && nx.N({ models: [{ id: 'a', dflt: true }] }) === 1 && nx.N({ models: [{ id: 'a' }] }) === 2 && nx.N(cl) === 2, 'reason: brand_tab_model_count');
    }
    { const a = ws.indexOf('  function addHtml() {'), b = ws.indexOf('\n  }\n', a), H = ws.slice(a, b);
      ok(H.includes('<div class="adm apmdl">模型 ${ddHtml(\'addp\', tp.name + \' 用哪一個模型\', apPvItems(tp, pv, A))}</div>') && !H.includes('PV.map((p) => apPvOpts(') && !H.includes('<select'), 'reason: brand_tab_one_brand_only');
      ok(H.includes(": apPvN(tp) > 1 ? `<div class=\"adm apmdl\">模型 ${ddHtml(") && H.includes('`<div class="apn apone">模型:'), 'reason: brand_tab_single_model_line');
      ok(H.includes("data-addptab=\"${esc(p.key)}\"${p.open ? '' : ' aria-disabled=\"true\"'}") && H.includes("tabindex=\"${p.key === tabK ? 0 : -1}\"") && H.includes('role="tablist" aria-label="用哪一家 AI"'), 'reason: brand_tab_markup');
      ok(H.includes("|| !A.plan || tpGrey ? 'disabled' : ''") && H.includes('${!tpGrey && pv ? `${modelLine(A, pv)}${(typeof apTip === \'function\' ? apTip : String)(`<div class="apn">'), 'reason: brand_tab_grey_no_send');
      ok(H.includes("last = localStorage.getItem('ws.lastProvider') || '';") && ws.includes("localStorage.setItem('ws.lastProvider', pv.key);"), 'reason: brand_tab_last_used');
      ok(/\.adlg \.aptabs button\{font:inherit;flex:1 1 auto;min-height:44px;/.test(read('apps/web/dist/ws.css')), 'reason: brand_tab_44px');
      ok(read('apps/web/dist/ws.css').includes('.adlg .aptabs button.off:not(.on){opacity:.5;font-weight:400}.adlg .aptabs button.off::before{content:"⊘ ";'), 'reason: brand_tab_grey_marked');
      // Andy 21:03「把預設模型也放到對應的 tab 中」(ebab8 21:04):預設模型列、說明、用量、登入只在自己的分頁;跨品牌那句在分頁列下一次
      const mlN = H.split('modelLine(A, pv)').length - 1, tb = H.slice(H.indexOf('      tpBody = !tp'), H.indexOf('\n', H.indexOf('      tpBody = !tp')));
      ok(mlN === 1 && tb.includes('${!tpGrey && pv ? `${modelLine(A, pv)}${(typeof apTip === \'function\' ? apTip : String)(`<div class="apn">${esc(BRAND_WHAT[pv.key]') && tb.includes('${apPvUse(pv)}'), 'reason: brand_tab_default_model_in_own_tab');
      ok(H.includes("const tpLogin = tp && RELOG_NAME[tp.key] ? (tp.nl || A.needLogin === tp.key ?") && !H.includes('PV.filter((p) => (p.nl || A.needLogin === p.key)') && !H.includes('PV.filter((p) => !p.open && lcNeeds(p.key))') && H.includes('${tpGrey && lcNeeds(tp.key) ?'), 'reason: brand_tab_login_only_own_tab');
      ok(H.includes("apHelpSink = ['<div class=\"apn\">上面一排是這台 AIB 認得的 AI;灰的現在不能選,點它看原因</div>'];") && H.includes('const brand = `${tabs}${spNote(PV)}${tp ? `<div class="aptp" role="tabpanel"') && H.split('上面一排是這台 AIB 認得的 AI').length === 2, 'reason: brand_tab_cross_line_once');
    }
    { // 分頁:亮的換品牌(模型回預設、模式退回)、灰的只切過去;doAdd 在灰分頁時不送;左右鍵
      const a = ws.indexOf('  function apTab(k, focus) {'), b = ws.indexOf('\n  }\n', a) + 4;
      const tx = { S: { add: { provider: 'claude', model: 'opus', mode: 'dgrs', key: 'k0' } }, n: 0, refreshed: 0, idem: () => 'k1', document: { querySelectorAll: () => [] } };
      tx.providers = () => [{ key: 'claude', open: true, modes: ['safe', 'dgrs'] }, { key: 'codex', open: true, modes: ['safe'] }, { key: 'grok', open: false, modes: ['safe'] }];
      tx.render = () => { tx.n++; }; tx.apPvRefresh = () => { tx.refreshed++; };
      vm.createContext(tx); vm.runInContext(ws.slice(a, b) + '\nthis.T = apTab;', tx);
      tx.T('grok'); const g = Object.assign({}, tx.S.add); tx.T('codex'); const c = Object.assign({}, tx.S.add);
      ok(g.provider === 'claude' && g.model === 'opus' && g.pvTab === 'grok' && c.provider === 'codex' && c.model === '' && c.mode === 'safe' && c.key === 'k1' && tx.refreshed === 1 && tx.n === 2, 'reason: brand_tab_switch ' + JSON.stringify([g, c]));
      const d = ws.indexOf('  async function doAdd(onlySnap) {'), D = ws.slice(d, ws.indexOf('\n  }\n', d));
      ok(D.includes("if (A.pvTab && !PV.some((p) => p.key === A.pvTab && p.open)) { A.msg = '這一家現在不能選,先點上面亮著的品牌'; A.err = true; return render(); }") && D.indexOf('A.pvTab && !PV.some') < D.indexOf('A.busy = true;'), 'reason: brand_tab_doadd_grey_refused');
      ok(ws.includes("if (e.target.dataset && e.target.dataset.addptab && S.add && /^(ArrowLeft|ArrowRight|Home|End)$/.test(e.key)") && ws.includes("(i + (e.key === 'ArrowRight' ? 1 : -1) + K.length) % K.length; if (K.length) apTab(K[n], true); return; }") && ws.includes("{ const t = x.closest('[data-addptab]'); if (t && S.add) return apTab(t.dataset.addptab); }"), 'reason: brand_tab_keys_click');
    }
    ok(cx.O({ key: 'claude', id: 'claude', name: 'Claude', open: true, models: null }, cl, { provider: 'claude' }) === '<option value="claude|" selected>Claude · opus</option>' && cx.M(cl, { provider: 'claude', model: 'haiku' }) === '', 'reason: s1f_no_list_fallback');
    ok(ws.includes("if (S.add.rowOpen === 'brand') apPvRefresh();") && ws.includes("render(); if (nw) apPvRefresh(); }\n  }\n  // 點選單鈕開關") && ws.includes("if (apPvModel(pv, A)) body.model = A.model;") && ws.includes("帳號額度:這一版 AIB 還沒有") && ws.includes("const [v, u] = await Promise.all([soft(get('/api/v1/version')).catch(() => null), soft(get('/api/v1/usage')).catch(() => null)]);"), 'reason: s1f_refresh_wired'); }
  // 08de5 A15:帳號額度只寫用了幾 %、何時重算;沒 providers = 這一版還沒有;沒看過 = 照實寫;名字不認得照原字;不會有餘額
  { const S = {}; const cq = vm.createContext({ S, esc: (x) => String(x).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c])) });
    vm.runInContext(['QW_NAME', 'qwRaw', 'QW_ST', 'qwWhen'].map((k) => (ws.match(new RegExp('  const ' + k + ' = [^\n]*\n')) || [''])[0]).join('') + fnSrc('apQuota') + '\nthis.apQuota = apQuota;', cq);
    const CL = { id: 'claude', name: 'Claude' }, CX = { id: 'codex', name: 'Codex' };
    ok(cq.apQuota(CL).includes('帳號額度:這一版 AIB 還沒有'), 'reason: a15_no_providers');
    S.usage = { usage: [], providers: { claude: { quota: null, quota_reason: 'not_seen_yet' } } };
    ok(cq.apQuota(CL).includes('這台還沒看過 Claude 的額度') && cq.apQuota(CL).includes('等它跑完第一個回合') && cq.apQuota(CX).includes('這台還沒看過 Codex 的額度') && !cq.apQuota(CX).includes('回合'), 'reason: a15_not_seen');
    { S.usage.providers.codex = { quota: { source: 'codex_app_server' } }; let t = ''; try { t = cq.apQuota(CX); } catch (e) { t = 'threw'; } ok(t.includes('這台還沒看過 Codex 的額度'), 'reason: a15_quota_without_windows ' + t); }
    S.usage.providers.claude = { quota: { source: 'claude_stream', status: 'allowed', seen_at: 1795400000, windows: [{ name: 'seven_day', used_pct: 42.5, resets_at: 1795400000, status: 'allowed' }, { name: 'five_hour', used_pct: 95 }, { name: 'weird_<x>', used_pct: 150 }] } };
    S.usage.providers.codex = { quota: { source: 'codex_app_server', plan: 'plus', windows: [{ name: 'primary', used_pct: 12, window_mins: 300 }, { name: 'zz', used_pct: 3, window_mins: 10080 }] } };
    const h = cq.apQuota(CL), x = cq.apQuota(CX);
    ok(h.includes('<span title="seven_day">七天</span><progress class="usep" max="100" value="42.5"></progress><b>用了 42.5%</b>') && /重算 · 可用<\/i>/.test(h) && h.includes('qw red"><span title="five_hour">五小時</span>') && h.includes('<span title="weird_&lt;x&gt;">weird &lt;x&gt;</span><progress class="usep" max="100" value="100">') && !/餘額 \d|剩 \d|\$/.test(h) && h.includes('沒有餘額'), 'reason: a15_windows ' + h.slice(0, 400));
    // ebab8 BUG-addai-picker B2:seven_day_overage_included 要翻;不認得的長名字截 16 字、原字放 title、不壓進度條
    S.usage.providers.claude.quota.windows = [{ name: 'seven_day_overage_included', used_pct: 5 }, { name: 'some_very_long_window_name_here', used_pct: 1 }];
    { const b = cq.apQuota(CL); ok(b.includes('<span title="seven_day_overage_included">七天 · 加購用量</span>') && b.includes('<span title="some_very_long_window_name_here">some very long w…</span>'), 'reason: b2_quota_name ' + b.slice(0, 300)); }
    ok(/\.qws \.qw>span\{min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap\}/.test(read('apps/web/dist/ws.css')), 'reason: b2_quota_name_overlaps_bar');
    ok(x.includes('<span title="primary">5 小時</span>') && !x.includes('主要額度') && x.includes('<span title="zz">7 天</span>') && x.includes('方案 plus'), 'reason: a15_codex_windows ' + x.slice(0, 300)); }
  // 4. 存哪裡不再預設跟別的夥伴共用;同名人格先挑有常用第二大腦的
  ok(!/if \(WSO\.length\) A\.withSeat = WSO\[0\]\.seat_id;/.test(ws) && /if \(!A\.dflt && pv\) \{ A\.dflt = true; if \(canW\) A\.mode = 'work'; \}/.test(ws), 'reason: s1b_shared_folder_default');
  const B = { node: '', mode: 'safe' }; F.apPick(B, 'research:0'); ok(B.persona === 'u3', 'reason: s1b_persona_with_brain ' + B.persona);
  // A. 照示意整套搬(Andy 11-23 03:0x):區段金框數字、設定列一個框 + 轉的箭頭、可點卡浮起光掃、底部黏住的摘要、頁首副標 + 讀到多少
  ok(ws.includes('<span class="apstep">${R.length ? 2 : 1}</span><b>大分類</b>') && ws.includes('<i class="apchev" aria-hidden="true">⌄</i></button><div class="aprb">') && ws.includes('<small>選要做的事,人格、權限、搭檔自動配好</small></h3>') && ws.includes('<div class="apsrc">${esc(apSrc())}</div>'), 'reason: s1b_mock_structure');
  ok(ws.includes("<span class=\"apsum\">${esc(A.plan && pv ? apSum(A, pv) : '先選一個方案')}</span>") && /function apSum\(A, pv\) \{[\s\S]{0,400}現在 \$\{run\}\/\$\{mx\} 位在工作/.test(ws), 'reason: s1b_foot_summary');
  ok(/\.adlg\.ap \.apc::after,[^{]*\{content:"";position:absolute;inset:0;background:linear-gradient\(110deg/.test(css) && /\.adlg\.ap \.afoot\{position:sticky;bottom:0/.test(css) && /\.adlg\.ap \.aprow\.open \.apchev\{transform:rotate\(180deg\)/.test(css) && /\.adlg\.ap \.aprh\{display:grid;grid-template-columns:92px 1fr 18px/.test(css) && /\.adlg\.ap \.apc\.util\{border-style:dashed\}/.test(css), 'reason: s1b_mock_css');
  ok(/@media \(prefers-reduced-motion:reduce\)\{\.adlg\.ap,\.adlg\.ap \.apc,[^}]*animation:none\}/.test(css), 'reason: s1b_mock_reduced_motion');
  // B. 清單照示意 .opts / .op(一顆顆小卡、換行、長清單捲動),存哪裡的分組標題照示意
  ok(ws.includes('<div class="asec"><span>在登記過的倉裡做(開自己的分支)</span>') && ws.includes('<div class="asec"><span>跟別席共用一個資料夾(同一份檔案,最多兩席在寫)</span>'), 'reason: s1b_folder_groups');
  ok(/\.adlg\.ap \.apl\{flex-direction:row;flex-wrap:wrap;[^}]*max-height:236px/.test(css) && /\.adlg\.ap \.apr\.on\{border-color:var\(--mk-gold\);background:var\(--mk-gold-bg\)/.test(css) && /\.adlg\.ap \.asec>span\{font-size:11px;color:var\(--mk-gold\)\}/.test(css), 'reason: s1b_list_chips');
  // ebab8 11-23 03:20:沒有獨立「接回」鈕;大分類「接手舊席」點了在那一列下面展開舊夥伴清單
  ok(!ws.includes('data-apbacko') && ws.includes("{ id: 'handoff', ic: '🔁', zh: '接手舊席', back: 1") && ws.includes(" : BK ? apBack(A) : '';") && ws.includes('      ${apTop(A)}${set}\n') && ws.includes("if (C && C.back) { S.add.backOpen = !S.add.backOpen;"), 'reason: s1b_back_in_cats');
  ok(/危險程度:中<\/em><\/button>\$\{(hsModeBtn\(A, pv\) \|\| )?apHostCard\(A, pv\)\}<button type="button" class="amd warn/.test(ws), 'reason: s1b_host_card_third'); // S2 能開時換成它的鈕
  // 一次多 AI(示意 mates):搭檔清單(先列已勾 + 像糾察 / 審查的)、勾了「開這一組(N 位)」;這一版 AIB 還不能一次開一組 ⇒ 按了說還沒有、不送
  { const cm = vm.createContext({ esc: (x) => String(x), personas: () => [['u1', '主寫手'], ['u2', '品管糾察大隊'], ['u3', '驗收閘門席'], ['u4', '研究員']] }); vm.runInContext(fnSrc('mateRows') + '\nthis.mateRows = mateRows;', cm);
    const r0 = cm.mateRows({ persona: 'u1', mates: ['u4'] }), r1 = cm.mateRows({ persona: 'u1', mates: [], mq: '研究' });
    ok(r0.includes('data-apmate="u4" aria-pressed="true"><b>✓ 研究員') && r0.includes('data-apmate="u2"') && r0.includes('data-apmate="u3"') && !r0.includes('data-apmate="u1"') && r1.includes('<b>+ 研究員') && !r1.includes('u2'), 'reason: s1b_mates_rows'); }
  ok(!ws.includes('AP_GROUP_NO') && ws.includes("!A.busy && (A.mates || []).length ? `開這一組(${(A.mates || []).length + 1} 位)` : step") && ws.includes("${mn ? ' + ' + mn + ' 搭檔' : ''}") && ws.includes("      const mn = await apOpenMates(A, pv, body0, { nm, wait: !!sq });\n      apRecentSave(A.plan);"), 'reason: s1b_mates_group');
  // ebab8 03:39:一次多 AI 真的送 —— 主夥伴開好後搭檔依序各一次 seat_open(人格換搭檔的、模式 / 倉照這一組,各自 idem_key);失敗的寫出來、換新鑰匙;有倉的走指紋那條
  lateChecks.push((async () => { const sent = [], st = { add: null }, cm = vm.createContext({ S: st, esc: (x) => String(x), render: () => {}, idem: (() => { let n = 0; return () => 'k' + (++n); })(), FP_SEE: '看指紋',
      personas: () => [['u2', '糾察'], ['u3', '寫手']], repoWhy: (e) => 'R:' + e.code, addErr: (e) => 'E:' + e.code,
      act: async (a, b) => { sent.push(['act', a, Object.assign({}, b)]); if (b.persona_uid === 'u3') { const e = new Error('x'); e.code = 'persona_busy'; throw e; } return { seat: { seat_id: 'seat_' + b.persona_uid + 'xyz', display: '名' + b.persona_uid }, session: { state: b.persona_uid === 'u2' ? 'pending' : 'running' } }; },
      fingerAct: async (a, b) => { sent.push(['fp', a, Object.assign({}, b)]); if (b.persona_uid === 'u3') { const e = new Error('x'); e.code = 'persona_busy'; throw e; } return b.repo ? { seat: { seat_id: 'seat_f' }, session: {} } : { seat: { seat_id: 'seat_' + b.persona_uid + 'xyz', display: '名' + b.persona_uid }, session: { state: b.persona_uid === 'u2' ? 'pending' : 'running' } }; } });
    vm.runInContext((ws.match(/  const apPName = [^\n]*\n/) || [''])[0] + fnSrc('apGrp') + fnSrc('apOpenMates') + '\nthis.F = { apGrp, apOpenMates };', cm);
    const A = { mates: ['u2', 'u3'] }; st.add = A;
    const note = await cm.F.apOpenMates(A, { id: 'claude' }, { mode: 'work' }, { nm: '主', wait: false });
    ok(sent.length === 2 && sent.every((x) => x[0] === 'fp' && x[1] === 'seat_open' && x[2].provider === 'claude' && x[2].mode === 'work' && !x[2].repo) && sent[0][2].persona_uid === 'u2' && sent[1][2].persona_uid === 'u3' && sent[0][2].idem_key !== sent[1][2].idem_key, 'reason: s1b_mates_sent');
    ok(note === ';搭檔 1/2 位開了,沒開成:寫手(E:persona_busy)' && A.grp[1].ok && A.grp[1].why === '排隊中' && A.grp[1].nm === '@名u2' && A.grp[2].ok === false && A.mkeys.u3 !== sent[1][2].idem_key && A.mkeys.u2 === sent[0][2].idem_key, 'reason: s1b_mates_result');
    const gh = cm.F.apGrp(A); ok(gh.includes('<div class="ok">✓ 主夥伴 @主</div>') && gh.includes('<div class="bad">✗ 搭檔 寫手 · E:persona_busy</div>'), 'reason: s1b_mates_lines');
    sent.length = 0; await cm.F.apOpenMates({ mates: ['u2'] }, { id: 'claude' }, { mode: 'dgrs', repo: 'r1', base: 'b'.repeat(40) }, { nm: '主' });
    ok(sent.length === 1 && sent[0][0] === 'fp' && sent[0][2].repo === 'r1' && sent[0][2].base === 'b'.repeat(40), 'reason: s1b_mates_repo_fp'); })());
  ok(/apRow\(A, 'node', [\s\S]*?\n      \$\{apRow\(A, 'mates', '一次多 AI'/.test(ws) && ws.includes("if (e.target.dataset && e.target.dataset.apmq && S.add) { S.add.mq = e.target.value;"), 'reason: s1b_mates_row');
  const NETBLK = '  // 3e53b' + (ws.split('  // 3e53b IFACE-netcard r0(A6c)')[1] || '').split('  function apMine(A) {')[0];
  // 3e53b IFACE-netcard:網路例外卡(需要你決定)+ 一直允許清單;選項照 aibd 給的畫;要驗證的走 fingerAct;act 沒有 ⇒ 照舊這一版還沒有
  lateChecks.push((async () => {
    const acts = [], S = { version: { capabilities: { acts: ['net_card_list', 'net_card_answer', 'net_allow_list', 'net_allow_revoke'], net: { claude: { dgrs: 'hint', work: 'enforced' } } } }, add: { mine: true } };
    const CH = [{ id: 'deny', words: '拒絕', needs_owner: false }, { id: 'once', words: '只這一次', needs_owner: false }, { id: 'hour1', words: '1 小時', needs_owner: true }, { id: 'always', words: '一直允許這個位址', needs_owner: true }];
    const reply = { net_card_list: { items: [{ request_id: 'r1', seat_id: 'seat_a1', persona_name: '寫手', dest_name: 'nas.lan', dest_ip: '192.168.1.20', dest_port: 445, source: 'net_ask', why: '要讀 <備份>', expires_at: new Date(Date.now() + 90000).toISOString(), choices: CH }, { request_id: 'r2', seat_id: 'seat_b2', dest_ip: '10.0.0.9', dest_port: 22, source: 'proxy', choices: CH }, { request_id: 'r3', seat_id: 'seat_a1', dest_ip: '127.0.0.1', dest_port: 5432, source: 'proxy', category: 'local_self', risk: 'high', listener: 'postgres <db>', expires_at: Math.floor(Date.now() / 1000) + 60, choices: CH.slice(0, 3) }, { request_id: 'r4', seat_id: 'seat_a1', dest_ip: '192.0.2.5', dest_port: 8080, source: 'proxy', category: 'private', choices: CH.slice(0, 3) }] }, net_allow_list: { items: [{ seat_id: 'seat_a1', ip: '192.168.1.20', port: 445 }, { ticket: 'tk_1', persona_uid: 'p_w', addr: '10.0.0.9:22', until: '<x>', state: 'ok', ip: '10.0.0.9', port: 22, seat_id: 'seat_a1' }, { ticket: 'tk_2', persona_uid: 'p_w', addr: '198.51.100.7:5900', until: 7, state: 'class_changed', ip: '198.51.100.7', port: 5900, seat_id: 'seat_a1' }, { ticket: 'tk_3', persona_uid: 'p_gone', addr: '[bad', until: 8, state: 'bad_sig', seat_id: 'seat_a1' }, { ticket: 'tk_4', persona_uid: 'p_w', addr: '192.0.2.8:80', until: 9, state: 'new_state', ip: '192.0.2.8', port: 80, seat_id: 'seat_a1' }] }, net_allow_revoke: { done: true, closed: 2 } };
    const cn = vm.createContext({ S, fpWhen: (v) => String(v), personas: () => [['p_w', '寫手<甲>']], esc: (x) => String(x).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c])), hasAct: (t) => S.version.capabilities.acts.includes(t), seatById: (id) => ({ seat_a1: { seat_id: 'seat_a1', provider: 'claude', mode: 'work' }, seat_b2: { seat_id: 'seat_b2', provider: 'claude', mode: 'dgrs' } }[id]), seatShort: (x) => x.seat_id.slice(5), render: () => {}, setTimeout: () => 0, FP_SEE: 'FP', AP_ASK_NO: 'NO', errText: (e) => 'E:' + (e && e.code),
      rgOk: (r) => !!r && r.done === true,
      act: async (t, b) => { acts.push(['act', t, Object.assign({}, b)]); if (t === 'net_card_answer' && b.request_id === 'r2') { const e = new Error('x'); e.code = 'net_card_expired'; throw e; } return reply[t] || { done: true }; },
      fingerAct: async (t, b) => { acts.push(['fp', t, Object.assign({}, b)]); if (t === 'net_card_answer' && b.request_id === 'r2') { const e = new Error('x'); e.code = 'net_card_expired'; throw e; } return { done: true }; } });
    vm.runInContext((ws.match(/  const rgCode = [^\n]*\n/) || [''])[0] + NETBLK + '\nthis.F = { netLoad, netAskHtml, netAnswer, netAllowHtml, netAllowLoad, netRevoke, netCard };', cn);
    await cn.F.netLoad(); const h = cn.F.netAskHtml();
    { const ah = cn.F.netAskHtml(); ok(ah.includes('>一直允許這個位址(每 30 天再確認一次) · 要驗證</button>'), 'reason: net_card_always_words ' + ah.slice(ah.indexOf('always') - 60, ah.indexOf('always') + 120)); }
    ok(acts[0][1] === 'net_card_list' && h.includes('<b>@a1</b> 寫手 想連內網') && h.includes('nas.lan <code>192.168.1.20:445</code>') && h.includes('夥伴寫的理由:</i>要讀 &lt;備份&gt;') && h.includes('data-netans="r1|hour1"') && h.includes('1 小時 · 要驗證') && h.includes('只這一次</button>') && !h.includes('只這一次 · 要驗證') && !/class="k g" data-netans/.test(h) && /還有約 (8\d|9\d) 秒/.test(h), 'reason: net_card_drawn ' + h.slice(0, 300));
    ok(h.split('class="netc"')[1].includes('允許是綁這個「位址 + 埠」:像 CDN 這種每次換位址的網站會一直出卡,選「一直允許」也只記這一個位址'), 'reason: net_card_bind_note');
    ok(h.split('class="netc"')[1].indexOf('這只是提示') < 0 && h.split('class="netc"')[2].includes('這只是提示,夥伴也可能不經過這裡直接連') && !h.split('class="netc"')[2].includes('夥伴寫的'), 'reason: net_card_hint_only_for_hint_cell');
    acts.length = 0; await cn.F.netAnswer('r1', 'min15'); ok(acts.length === 0 && !!cn.F.netCard('r1'), 'reason: net_answer_choice_not_given_not_sent');
    acts.length = 0; await cn.F.netAnswer('r1', 'hour1');
    ok(acts.length === 1 && acts[0][0] === 'fp' && JSON.stringify(acts[0][2]) === JSON.stringify({ request_id: 'r1', choice: 'hour1' }) && !cn.F.netCard('r1') && /允許了:1 小時/.test(S.net.msg.text), 'reason: net_answer_owner_via_finger');
    acts.length = 0; await cn.F.netAnswer('r2', 'once');
    ok(acts.length === 1 && acts[0][0] === 'fp' && acts[0][1] === 'net_card_answer' && S.net.msg.bad && /120 秒/.test(S.net.msg.text) && !cn.F.netCard('r2'), 'reason: net_answer_expired_drops_card');
    ok(!acts.some((x) => x[0] === 'act'), 'reason: net_answer_every_choice_via_finger');
    acts.length = 0; await cn.F.netAnswer('zz', 'deny'); ok(acts.length === 0, 'reason: net_answer_unknown_not_sent');
    await cn.F.netAllowLoad('seat_a1'); const al = cn.F.netAllowHtml('seat_a1');
    ok(al.includes('<code>192.168.1.20:445</code>') && al.includes('data-netrv="seat_a1|192.168.1.20|445"') && al.includes('到這一位關掉'), 'reason: net_allow_list ' + al.slice(0, 200));
    ok(!al.split('<code>192.168.1.20:445</code>')[1].split('</div>')[0].includes('要再確認') && al.includes('<code>10.0.0.9:22</code> <span class="apn">到 &lt;x&gt; 要再確認</span>'), 'reason: net_allow_expiry ' + al.slice(0, 400));
    { const rows = al.split('<div class="netar').slice(1); ok(rows.length === 5 && rows[1].includes('綁人格「寫手&lt;甲&gt;」') && !rows[1].startsWith(' bad') && rows[2].startsWith(' bad') && rows[2].includes('<code>198.51.100.7:5900</code> <span class="apn">到 7 要再確認</span>') && rows[2].includes('<span class="netbad">這個位址現在不算內網了,不算數</span>') && rows[2].includes('data-netrv="seat_a1|198.51.100.7|5900"'), 'reason: net_allow_state_red_not_hidden ' + rows[2]);
      ok(rows[3].startsWith(' bad') && rows[3].includes('<code>[bad</code>') && rows[3].includes('綁人格「p_gone」') && rows[3].includes('簽章對不上,不算數;建議收回') && !rows[3].includes('data-netrv'), 'reason: net_allow_addr_only_no_revoke ' + rows[3]);
      ok(rows[4].startsWith(' bad') && rows[4].includes('不算數:new_state'), 'reason: net_allow_unknown_state_said ' + rows[4]); }
    { const r3 = h.split('class="netc"')[3] || '', r4 = h.split('class="netc"')[4] || '', r1 = h.split('class="netc"')[1] || '';
      ok(/還有約 (5\d|60) 秒/.test(r3), 'reason: net_card_unix_seconds_countdown ' + r3.slice(0, 300));
      ok(r3.includes('連到這台電腦自己的服務(在聽的程式:postgres &lt;db&gt;);每個允許都要驗證,沒有「一直允許」') && !r3.includes('這台 AIB 沒開硬體本人驗證'), 'reason: net_card_high_risk_from_aibd');
      ok(r4.includes('沒有「一直允許」:這台 AIB 沒開硬體本人驗證(配對的 Touch ID / Windows Hello 金鑰),一直允許的紀錄簽不出來;只能選有時限的') && !r1.includes('這台 AIB 沒開硬體本人驗證') && !r4.includes('在聽的程式'), 'reason: net_card_no_always_says_why');
      ok(r4.includes('允許是綁這個「位址 + 埠」:像 CDN 這種每次換位址的網站會一直出卡</div>') && !r4.includes('選「一直允許」也只記') && r3.includes('會一直出卡</div>'), 'reason: net_bind_note_no_always_not_mentioned'); }
    acts.length = 0; await cn.F.netRevoke('seat_a1', '192.168.1.20', '445');
    ok(JSON.stringify(acts[0][2]) === JSON.stringify({ seat_id: 'seat_a1', ip: '192.168.1.20', port: 445 }) && S.net.amsg.text === '已收回 192.168.1.20:445,正在連的已斷(2 條)', 'reason: net_revoke_closed');
    { const fpR = cn.fingerAct; S.net.items = [{ request_id: 'r7', seat_id: 'seat_a1', dest_ip: '10.0.0.7', dest_port: 80, choices: CH }]; cn.fingerAct = async (t, b) => { acts.push(['fp', t, Object.assign({}, b)]); const e = new Error('x'); e.status = 403; e.body = { code: 'forbidden', reason: 'owner_check_not_approved', message: 'm' }; throw e; }; await cn.F.netAnswer('r7', 'hour1');
      ok(S.net.msg.bad && S.net.msg.text === '沒有送出:指紋沒過,這張卡只剩拒絕;夥伴再連會出新的一張' && !!cn.F.netCard('r7'), 'reason: net_owner_not_approved_keeps_card ' + JSON.stringify(S.net.msg));
      const h7 = cn.F.netAskHtml(); ok(h7.includes('data-netans="r7|deny"') && !h7.includes('data-netans="r7|hour1"') && !h7.includes('data-netans="r7|once"') && !h7.split('data-netans="r7|deny"')[1].includes('位址 + 埠'), 'reason: net_asked_card_only_deny');
      acts.length = 0; await cn.F.netAnswer('r7', 'once'); ok(acts.length === 0, 'reason: net_asked_card_other_choice_not_sent');
      cn.fingerAct = fpR; await cn.F.netAnswer('r7', 'deny'); ok(acts.length === 1 && acts[0][1] === 'net_card_answer' && acts[0][2].choice === 'deny', 'reason: net_asked_card_deny_sent'); }
    reply.net_allow_revoke = null; const actRv = cn.act; cn.act = async (ty, bd) => { if (ty === 'net_allow_revoke') { const e = new Error('x'); e.code = 'not_on_list'; throw e; } return actRv(ty, bd); }; vm.runInContext('0', cn); await cn.F.netRevoke('seat_a1', '192.168.1.20', '445'); ok(S.net.amsg.bad && S.net.amsg.text === '沒有收回:這個位址已經不在清單上(可能已收回或這一位再啟動過)', 'reason: net_revoke_not_on_list ' + JSON.stringify(S.net.amsg));
    S.version.capabilities.acts = []; ok(cn.F.netAskHtml() === '<div class="apn">NO</div>' && cn.F.netAllowHtml('x') === '<div class="apn">這一版 AIB 還沒有</div>', 'reason: net_without_acts_says_not_yet');
  })());
  // 6770f IFACE-merge r3 §2 每組可改(name / seat_to / rebind):名單照 aibd 補好預設的 plan 畫;改了才送那一欄、送整張表;名稱去控制字、最多 20 字、跟原名一樣不送
  lateChecks.push((async () => {
    const tick = () => new Promise((r) => setImmediate(r)), st = { add: null, acts: ['merge_preview'], sent: [] };
    const cg = vm.createContext({ S: st, esc: (x) => String(x).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c])), render: () => {}, hasAct: (t) => (st.acts.includes(t) ? true : null), act: async (t, b) => { st.sent.push([t, JSON.parse(JSON.stringify(b))]); return st.reply; }, rgCode: (e) => String((e && e.code) || ''), rgWhy: (e) => 'W:' + e.code, setTimeout: () => 0, fpAt: (id) => '@' + String(id).replace(/^seat_/, ''),
      personas: () => [['q1', '甲'], ['q2', '甲-2'], ['p5', '研究員']], askLang: () => 'zh-TW' });
    vm.runInContext((ws.match(/  const AIB_UNSEEN = [^\n]*\n/) || [''])[0] + '  // 6770f' + (ws.split('  // 6770f IFACE-merge r1 §2–§5')[1] || '').split('  function mgOf(A, kind) {')[0] + '\nthis.F = { mgGrpBody, mgGrpHtml, mgGrpChange, mgPreview, mgOptHtml, mgKeptWords, mgPvHtml };', cg);
    // 6770f 51384fcd78 代碼字:target / files / name / seat 是使用者資料,寫進頁面前都經 esc(f163c REVIEW-mkind)
    { const kw = cg.F.mgKeptWords({ target: 'p<1>', kind: 'notes_changed', files: ['a"b.md', '<x>.md'] }), ph = cg.F.mgPvHtml({ mx: { pv: { groups: [{ effects: [{ kind: 'rename', name: '<b>甲' }, { kind: 'seat_next', seat: '<s>', target: 'p5' }, { kind: 'archive', days: 7 }] }] } } });
      ok(kw.includes('「p&lt;1&gt;」') && kw.includes('a&quot;b.md、&lt;x&gt;.md') && !kw.includes('<x>') && ph.includes('名稱改成「&lt;b&gt;甲」') && ph.includes('@&lt;s&gt; 下次開改用人格「研究員」') && !ph.includes('<b>甲') && !ph.includes('<s>'), 'reason: mg_kind_words_escaped ' + kw + ' ' + ph.slice(0, 300)); }
    const g = { keep: 'q1', off: {}, items: [{ uid: 'q1', name: '甲' }, { uid: 'q2', name: '甲-2' }] };
    const PLAN = { kind: 'persona', groups: [{ keep: 'q1', merge: ['q2'], name: '甲', seat_to: { seat_a1: 'q1', seat_b2: 'q1', seat_c3: 'zz9' }, rebind: { p5: 'q1' }, days: 30 }] };
    const M = { kind: 'persona', G: [g], prev: 'all', pv: { plan_sha: 'a'.repeat(64), plan: PLAN } }; st.add = { mx: M };
    ok(JSON.stringify(cg.F.mgGrpBody(M, g)) === '{}', 'reason: mg_grp_default_not_sent');
    const h = cg.F.mgGrpHtml(st.add);
    ok(h.includes('留下「甲」這組') && h.includes('data-apmgnm="q1" maxlength="20" value="甲"') && h.includes('@a1 下次開改用 <select class="mgin" data-apmgst="q1|seat_a1"') && h.includes('data-apmgst="q1|seat_b2"') && h.includes('<option value="q1" selected>甲</option>') && h.includes('<option value="p5" >研究員</option>') && !h.includes('value="q2"') && !h.includes('data-apmgrb') && h.includes('<option value="zz9" selected>zz9</option>'), 'reason: mg_grp_drawn_from_plan ' + h.slice(0, 400));
    ok(cg.F.mgOptHtml(st.add).includes('data-apmgnm="q1"'), 'reason: mg_grp_under_options');
    cg.F.mgGrpChange(st.add, { dataset: { apmgst: 'q1|seat_a1' }, value: 'p5' }); await tick();
    ok(st.sent.length === 1 && st.sent[0][0] === 'merge_preview' && JSON.stringify(st.sent[0][1].groups[0].seat_to) === JSON.stringify({ seat_a1: 'p5', seat_b2: 'q1', seat_c3: 'zz9' }) && !('name' in st.sent[0][1].groups[0]), 'reason: mg_grp_seat_to_whole_table ' + JSON.stringify(st.sent));
    M.pv = { plan: PLAN }; M.pvBusy = false; st.sent = [];
    cg.F.mgGrpChange(st.add, { dataset: { apmgnm: 'q1' }, value: '  甲乙\u0007丙丁戊己庚辛壬癸子丑寅卯辰巳午未申酉戌亥  ' }); await tick();
    ok(st.sent.length === 1 && st.sent[0][1].groups[0].name === '甲乙丙丁戊己庚辛壬癸子丑寅卯辰巳午未申酉' && st.sent[0][1].groups[0].seat_to.seat_a1 === 'p5', 'reason: mg_grp_name_clean_20 ' + JSON.stringify(st.sent));
    M.gopt.q1.name = '甲'; ok(!('name' in cg.F.mgGrpBody(M, g)), 'reason: mg_grp_same_name_not_sent');
    M.pv = { plan: PLAN }; M.pvBusy = false; st.sent = []; cg.F.mgGrpChange(st.add, { dataset: { apmgnm: 'q1' }, value: '甲\u200b\u202e乙\ufeff' }); await tick(); ok(st.sent.length === 1 && st.sent[0][1].groups[0].name === '甲乙', 'reason: mg_grp_name_invisible_removed ' + JSON.stringify(st.sent));
    st.sent = []; cg.F.mgGrpChange(st.add, { dataset: { apmgnm: 'q1' }, value: '甲\u034f\u3000\u2800\u180b\u3164\u{e0100}\u00a0乙' }); await tick(); ok(st.sent.length === 1 && st.sent[0][1].groups[0].name === '甲乙', 'reason: mg_grp_name_aibd_unseen_set ' + JSON.stringify(st.sent));
    const B = { kind: 'brain', G: [g], prev: 'all', pv: { plan: { groups: [{ keep: 'q1', merge: ['q2'], rebind: { p5: 'q1', p6: 'q1' }, seat_to: { seat_a1: 'q1' } }] } }, gopt: { q1: { seat_to: { seat_a1: 'p5' }, rebind: { p6: 'b9' } } } };
    ok(JSON.stringify(cg.F.mgGrpBody(B, g)) === JSON.stringify({ rebind: { p5: 'q1', p6: 'b9' } }), 'reason: mg_grp_rebind_brain_only');
    st.reg = { brains: [{ uid: 'q1', name: '甲腦' }, { uid: 'b9', name: '乙腦' }] };
    const hb = cg.F.mgGrpHtml({ mx: B }); ok(hb.includes('人格「研究員」改綁 <select class="mgin" data-apmgrb="q1|p5"') && hb.includes('人格「p6」改綁') && hb.includes('<option value="b9" selected>乙腦</option>') && !hb.includes('data-apmgst'), 'reason: mg_grp_rebind_drawn ' + hb.slice(0, 300));
    M.pvBusy = true; st.sent = []; ok(cg.F.mgGrpChange(st.add, { dataset: { apmgst: 'q1|seat_b2' }, value: 'p5' }) === false && st.sent.length === 0, 'reason: mg_grp_busy_ignored');
    M.pvBusy = false; M.pv = { plan: PLAN }; ok(cg.F.mgGrpHtml(st.add) !== '', 'reason: mg_grp_with_act'); st.acts = []; ok(cg.F.mgGrpHtml(st.add) === '' && cg.F.mgGrpChange(st.add, { dataset: { apmgnm: 'q1' }, value: 'x' }) === false, 'reason: mg_grp_without_act');
  })());
  ok(ws.includes("A.mx.ncBad = null; A.mx.gopt = null; render(); mgPreview(A); return true; }") && ws.includes("A.mx.ncBad = null; A.mx.gopt = null; A.mx.pvSeq") && ws.includes("if (e.target.dataset && (e.target.dataset.apmgnm !== undefined || e.target.dataset.apmgst || e.target.dataset.apmgrb) && S.add && mgGrpChange(S.add, e.target)) return;"), 'reason: mg_grp_wired_and_cleared');
  // 08de5 A1(2b959d2275):清單的 archived 陣列 ⇒「已封存」區,按 ↺ 走 fingerAct *_restore;成功拿掉並回到清單,not_archived 也拿掉;沒有 restore act 不畫
  lateChecks.push((async () => {
    const ARBLK = '  // 08de5 IFACE-a1-a15 A1' + (ws.split('  // 08de5 IFACE-a1-a15 A1(2b959d2275')[1] || '').split('  // 列底下的一行結果(含 ↺ 還原)')[0];
    const sent = [], S = { version: { capabilities: { acts: [] } }, personaList: [['p1', '甲']] }; let regLoads = 0, fpR = async () => ({ __status: 200, uid: 'x', kind: 'persona', state: 'restored' });
    const ca = vm.createContext({ S, esc: (x) => String(x).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c])), hasAct: (t) => S.version.capabilities.acts.includes(t), render: () => {}, FP_SEE: '看指紋', REPO_WHY: {}, errText: (e) => 'E:' + (e && e.code),
      personas: () => S.personaList, loadRegistry: () => { regLoads++; }, fingerAct: async (t, b) => { sent.push([t, JSON.parse(JSON.stringify(b))]); return fpR(); } });
    vm.runInContext('  const RG_ACTS = {' + (ws.split('  const RG_ACTS = {')[1] || '').split('\n  };')[0] + '\n  };\n' + (ws.match(/  const RG_WORD = [^\n]*\n  const rgHas = [^\n]*\n/) || [''])[0] + (ws.match(/  const RG_WHY = [^\n]*\n/) || [''])[0] + (ws.match(/  const rgOk = [^\n]*\n  const rgCode = [^\n]*\n  const rgWhy = [^\n]*\n/) || [''])[0] + ARBLK + '\nthis.F = { rgArchOf, rgArchHtml, rgRestoreArch };', ca);
    const arch = ca.F.rgArchOf({ personas: [], archived: [{ uid: 'p9xxxxxx', display_name: '舊 <寫手>' }, { name: 'no uid' }, { uid: 'p8', name: '乙' }] });
    ok(JSON.stringify(arch) === JSON.stringify([['p9xxxxxx', '舊 <寫手>'], ['p8', '乙']]) && JSON.stringify(ca.F.rgArchOf({ personas: [] })) === '[]' && JSON.stringify(ca.F.rgArchOf(null)) === '[]', 'reason: rg_arch_of');
    S.arch = { persona: arch, brain: [['b7', '舊腦']], role: [] };
    ok(ca.F.rgArchHtml('persona') === '', 'reason: rg_arch_without_restore_not_drawn');
    S.version.capabilities.acts = ['persona_restore', 'brain_restore', 'role_restore'];
    const h0 = ca.F.rgArchHtml('persona'); ok(h0.startsWith('<div class="rgarch"><button type="button" class="k" data-rgao="persona" aria-expanded="false">已封存的人格 2 個') && !/data-rgrs=|class="rgr"/.test(h0) && ca.F.rgArchHtml('role') === '' && ca.F.rgArchHtml('brain').includes('已移除的第二大腦 1 個'), 'reason: rg_arch_collapsed ' + h0); // ae921 9d774d4d5d 改成 startsWith 後,收著也列出還原那幾行不會紅(PGAR3);補回
    S.archOpen = { persona: true }; const h1 = ca.F.rgArchHtml('persona');
    ok(h1.includes('<b>舊 &lt;寫手&gt;</b> <i>xxxxxx</i>') && h1.includes('data-rgrs="persona:p9xxxxxx"') && h1.includes('data-rgrs="persona:p8"') && h1.includes('已封存的人格 2 個'), 'reason: rg_arch_rows ' + h1.slice(0, 300));
    await ca.F.rgRestoreArch('persona', 'p8');
    ok(sent.length === 1 && sent[0][0] === 'persona_restore' && JSON.stringify(sent[0][1]) === '{"uid":"p8"}' && S.arch.persona.length === 1 && S.personaList.some(([u, n]) => u === 'p8' && n === '乙') && S.rgMsg.text === '已還原人格「乙」,清單裡又有了' && S.rgMsgKind === 'persona' && !S.rgArchBusy && regLoads === 0, 'reason: rg_arch_restore_persona ' + JSON.stringify(S.rgMsg));
    await ca.F.rgRestoreArch('brain', 'b7'); ok(sent.length === 2 && sent[1][0] === 'brain_restore' && S.arch.brain.length === 0 && regLoads === 1, 'reason: rg_arch_restore_brain_reloads');
    fpR = async () => { throw Object.assign(new Error('x'), { status: 404, code: 'not_archived', reason: '' }); }; S.arch.persona = [['p9xxxxxx', '舊']];
    await ca.F.rgRestoreArch('persona', 'p9xxxxxx'); ok(S.rgMsg.bad && S.rgMsg.text === '沒有還原:它已經不在封存區了' && S.arch.persona.length === 0, 'reason: rg_arch_not_archived_dropped');
    fpR = async () => { throw Object.assign(new Error('x'), { status: 403, code: 'forbidden', reason: 'owner_check_not_approved' }); }; S.arch.persona = [['p9xxxxxx', '舊']];
    await ca.F.rgRestoreArch('persona', 'p9xxxxxx'); ok(S.rgMsg.bad && S.arch.persona.length === 1, 'reason: rg_arch_failed_kept');
    fpR = async () => ({ __status: 202, ticket: 't' }); await ca.F.rgRestoreArch('persona', 'p9xxxxxx'); ok(S.rgMsg.bad && S.arch.persona.length === 1, 'reason: rg_arch_not_done_not_claimed');
    sent.length = 0; S.rgArchBusy = 'zz'; await ca.F.rgRestoreArch('persona', 'p9xxxxxx'); ok(sent.length === 0 && /data-rgrs="persona:p9xxxxxx" disabled/.test(ca.F.rgArchHtml('persona')), 'reason: rg_arch_busy');
    S.rgArchBusy = null; S.version.capabilities.acts = []; await ca.F.rgRestoreArch('persona', 'p9xxxxxx'); ok(sent.length === 0, 'reason: rg_arch_without_act_not_sent');
  })());
  ok(ws.includes("rgNote('persona')}${rgArchHtml('persona')}") && ws.includes("rgNote('brain')}${rgArchHtml('brain')}") && ws.includes("rgNote('role')}${rgArchHtml('role')}") && ws.includes("    S.arch = Object.assign(S.arch || {}, { role: rgArchOf(r), brain: rgArchOf(b) });") && ws.includes("      S.arch = Object.assign(S.arch || {}, { persona: rgArchOf(r) });") && ws.includes("[data-rgdelok],[data-rgundo],[data-rgao],[data-rgrs]') && await rgClick(x)) return;"), 'reason: rg_arch_wired');
  // c2f0b IFACE-passphrase r2:密語備援只讀 passphrase_state 顯示一行;swapped 紅字、available false 用系統驗證、鎖 / 剩幾次照 aibd 欄位;頁面沒有密語輸入框
  lateChecks.push((async () => {
    const PWBLK = '  // c2f0b IFACE-passphrase r2' + (ws.split('  // c2f0b IFACE-passphrase r2(接線片 6573c52350')[1] || '').split('  // c2f0b S2-2(頭 1000abaa95')[0];
    const sent = [], S = { version: { capabilities: { acts: [] } } }; let reply = {}, fail = null;
    const cw = vm.createContext({ S, Date, Number, String, Math, Object, esc: (x) => String(x).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c])), hasAct: (t) => S.version.capabilities.acts.includes(t), render: () => {}, setTimeout: () => 0, errText: (e) => 'E:' + (e && e.code),
      act: async (t, b) => { sent.push([t, b]); if (fail) throw fail; return reply; } });
    vm.runInContext((ws.match(/  const rgCode = [^\n]*\n/) || [''])[0] + PWBLK + '\nthis.F = { pwHtml, pwLoad, pwText };', cw);
    ok(cw.F.pwHtml() === '<div class="apn">密語備援:這一版 AIB 還沒有</div>' && sent.length === 0, 'reason: pw_without_act_not_yet');
    S.version.capabilities.acts = ['passphrase_state']; ok(cw.F.pwHtml() === '<div class="apn">讀取中…</div>', 'reason: pw_loading');
    reply = { v: 1, available: true, set: true, set_at: 1763870000, swapped: false, wrong: 0, tries_left: 5, locked: false, locked_until: null }; await cw.F.pwLoad();
    ok(sent.length === 1 && sent[0][0] === 'passphrase_state' && JSON.stringify(sent[0][1]) === '{}' && /^<div class="apn">密語已於 .+ 設定<\/div>$/.test(cw.F.pwHtml()), 'reason: pw_set_line ' + cw.F.pwHtml());
    const T = (o) => cw.F.pwText(Object.assign({}, reply, o));
    ok(T({ wrong: 2, tries_left: 1 }).text.endsWith(' · 連錯 2 次,還能錯 1 次') && !T({ wrong: 2, tries_left: 1 }).bad, 'reason: pw_wrong_from_aibd');
    const lk = T({ locked: true, wrong: 5, tries_left: 0, locked_until: Math.floor(Date.now() / 1000) + 600 }); ok(lk.bad && /鎖住了,到 .+\(約 1[01] 分\),鎖住時不收密語$/.test(lk.text), 'reason: pw_locked_until ' + lk.text);
    ok(T({ swapped: true }).bad && T({ swapped: true }).text === '密語紀錄被換過,請到設定窗重設;重設前不收密語' && T({ swapped: true, available: false }).bad, 'reason: pw_swapped_red_first');
    ok(T({ available: false }).text === '這台用系統本人驗證(指紋或登入密碼),不用密語' && !T({ available: false }).bad, 'reason: pw_system_check_used');
    ok(T({ set: false, set_at: null }).text === '密語備援還沒設定;要設定請到系統的設定窗(網頁不收密語)', 'reason: pw_not_set');
    reply = Object.assign({}, reply, { swapped: true }); S.pw.at = 0; await cw.F.pwLoad(); ok(cw.F.pwHtml() === '<div class="trm bad">密語紀錄被換過,請到設定窗重設;重設前不收密語</div>', 'reason: pw_swapped_drawn_red');
    fail = Object.assign(new Error('x'), { status: 403, code: 'passphrase_built_in_page_only', reason: '' }); S.pw.at = 0; await cw.F.pwLoad(); ok(cw.F.pwHtml() === '<div class="trm bad">密語狀態讀不到:只有這台電腦內建的頁面看得到</div>', 'reason: pw_err_words');
  })());
  ok(!/act\(['"]passphrase_/.test(ws) && !/data-[a-z]*(pass|phrase)[a-z]*=/.test(ws) && !/<input|<textarea|contenteditable/.test((ws.split('  // c2f0b IFACE-passphrase r2(接線片 6573c52350')[1] || '<input').split('  // c2f0b S2-2(頭 1000abaa95')[0]) && ws.includes("<div class=\"aplab\">🔑 密語備援</div>${pwHtml()}</div>"), 'reason: pw_no_input_on_page_and_wired');
  // c2f0b S2-2(1000abaa95):夥伴提案改人格卡 —— 清單照純文字畫差異、核准走 fingerAct 帶 diff_sha、不要送 ids;錯誤照 aibd 真形狀(ApiError: code / reason / body)
  lateChecks.push((async () => {
    const PPBLK = '  // c2f0b S2-2' + (ws.split('  // c2f0b S2-2(頭 1000abaa95')[1] || '').split('  // 3e53b IFACE-netcard r0(A6c)')[0];
    const sent = [], S = { version: { capabilities: { acts: [] } } }, ZW = String.fromCharCode(0x200b);
    const P1 = { request_id: 'pq1', seat_id: 'seat_a1', persona_uid: 'u1', persona_name: '寫手', diff12: 'abcdef012345', diff_sha: 'abcdef012345' + '0'.repeat(52), added: 2, removed: 1, why: '學到 <b>新規則</b>', why_unverified: true, expires_at: Math.floor(Date.now() / 1000) + 1500, state: 'waiting', diff: [{ op: 'keep', old_no: 1, new_no: 1, text: '# 人格' }, { op: 'del', old_no: 2, new_no: null, text: '規則二' }, { op: 'add', old_no: null, new_no: 2, text: '新規則 <b>' }, { op: 'add', old_no: null, new_no: 3, text: 'a' + ZW + 'b' }] };
    const P2 = Object.assign({}, P1, { request_id: 'pq2', persona_name: '審查', seat_id: 'seat_b2' });
    const apiErr = (status, j) => { const e = new Error(j.message || j.code); e.status = status; e.code = j.code || ''; e.reason = j.reason || ''; e.body = j; return e; };
    let listReply = () => ({ proposals: [P1, P2, { request_id: 'bad' }] }), fpReply = async () => ({ request_id: 'pq1', state: 'written', new_sha: '9'.repeat(64) }), denyReply = (b) => ({ results: [{ request_id: b.ids[0], state: 'denied' }] });
    const cp = vm.createContext({ S, Date, Number, String, Array, Math, Set, JSON, Object, Error, esc: (x) => String(x).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c])), hasAct: (t) => S.version.capabilities.acts.includes(t), render: () => {}, setTimeout: () => 0, errText: (e) => 'E:' + (e && e.code), FP_SEE: '看指紋', fpAt: (id) => '@' + String(id).replace(/^seat_/, ''),
      act: async (t, b) => { sent.push(['act', t, JSON.parse(JSON.stringify(b))]); if (t === 'persona_proposals') return listReply(); if (t === 'persona_propose_deny') return denyReply(b); return {}; },
      fingerAct: async (t, b) => { sent.push(['fp', t, JSON.parse(JSON.stringify(b))]); return fpReply(); } });
    vm.runInContext((ws.match(/  const AIB_UNSEEN = [^\n]*\n/) || [''])[0] + (ws.match(/  const rgCode = [^\n]*\n/) || [''])[0] + (ws.match(/  const rgShow = [^\n]*\n/) || [''])[0] + PPBLK + '\nthis.F = { ppHtml, ppLoad, ppApprove, ppDeny, ppCard, PP_WHY };', cp);
    ok(cp.F.ppHtml() === '<div class="apn">這一版 AIB 還沒有</div>' && sent.length === 0, 'reason: pp_without_act_not_yet');
    S.version.capabilities.acts = ['persona_proposals', 'persona_propose_deny', 'persona_propose_approve'];
    ok(cp.F.ppHtml() === '<div class="apn">讀取中…</div>', 'reason: pp_loading');
    await cp.F.ppLoad(); const h = cp.F.ppHtml();
    ok(sent.length === 1 && sent[0][1] === 'persona_proposals' && JSON.stringify(sent[0][2]) === '{}' && S.pp.items.length === 2, 'reason: pp_list_read');
    ok(h.includes('<b>@a1</b> 想改人格卡「寫手」') && h.includes('+2 −1 行 · 對照碼 <code>abcdef012345</code>') && h.includes('<i>夥伴寫的理由(沒驗證):</i>學到 &lt;b&gt;新規則&lt;/b&gt;') && h.includes('<div class="rgdl del">− 規則二</div>') && h.includes('<div class="rgdl add">+ 新規則 &lt;b&gt;</div>') && h.includes('<div class="rgdl ">  # 人格</div>') && h.includes('a⟦U+200B⟧b') && !h.includes('<b>新規則'), 'reason: pp_card_plain_text ' + h.slice(0, 300));
    ok(h.includes('data-ppok="pq1"') && h.includes('核准寫回,去驗證') && h.includes('data-ppno="pq2"') && /約 2[45] 分後逾時/.test(h) && h.includes('窗上的對照碼要跟這裡一樣'), 'reason: pp_card_buttons');
    sent.length = 0; await cp.F.ppApprove('pq1');
    ok(sent.length === 1 && sent[0][0] === 'fp' && sent[0][1] === 'persona_propose_approve' && JSON.stringify(sent[0][2]) === JSON.stringify({ request_id: 'pq1', diff_sha: P1.diff_sha }), 'reason: pp_approve_via_finger_with_diff_sha ' + JSON.stringify(sent));
    ok(!cp.F.ppCard('pq1') && S.pp.msg.text === '已寫回「寫手」的人格卡(新版 999999999999)' && !S.pp.ans, 'reason: pp_approve_written');
    S.pp.items = [P1, P2]; fpReply = async () => { throw apiErr(403, { code: 'forbidden', reason: 'owner_check_not_approved', message: 'm' }); };
    await cp.F.ppApprove('pq1'); ok(!!cp.F.ppCard('pq1') && S.pp.msg.bad && S.pp.msg.text === '沒有寫回:指紋沒過,沒有寫回;提案還在,可以再按一次', 'reason: pp_not_approved_keeps_card ' + JSON.stringify(S.pp.msg));
    fpReply = async () => { throw apiErr(409, { code: 'persona_changed', request_id: 'x' }); };
    await cp.F.ppApprove('pq1'); ok(!cp.F.ppCard('pq1') && S.pp.msg.text === '沒有寫回:這張人格卡剛被改過或登記表剛重掃,這份提案作廢;請夥伴重掃一次卡片後再提' && S.pp.at === 0, 'reason: pp_gone_drops_card');
    S.pp.items = [P1, P2]; fpReply = async () => ({ request_id: 'pq1', state: 'writing' });
    await cp.F.ppApprove('pq1'); ok(!!cp.F.ppCard('pq1') && S.pp.msg.bad && S.pp.msg.text === '沒有寫回:AIB 沒有回「寫好了」', 'reason: pp_not_written_not_claimed');
    sent.length = 0; await cp.F.ppDeny('pq2');
    ok(sent.length === 1 && sent[0][0] === 'act' && sent[0][1] === 'persona_propose_deny' && JSON.stringify(sent[0][2]) === JSON.stringify({ ids: ['pq2'] }) && !cp.F.ppCard('pq2') && S.pp.msg.text === '已拒絕 @b2 的人格卡提案', 'reason: pp_deny_sent');
    S.pp.items = [P1, P2]; denyReply = (b) => ({ results: [{ request_id: b.ids[0], code: 'request_not_waiting' }] });
    await cp.F.ppDeny('pq2'); ok(!cp.F.ppCard('pq2') && S.pp.msg.bad && S.pp.msg.text === '沒有拒絕:這份提案已經不在等了(撤回、拒絕、逾時或正在寫)', 'reason: pp_deny_result_code');
    S.pp.items = [P1, P2]; denyReply = () => ({ results: [] });
    await cp.F.ppDeny('pq2'); ok(!!cp.F.ppCard('pq2') && S.pp.msg.bad, 'reason: pp_deny_no_result_not_claimed');
    S.pp.items = [P1]; S.pp.msg = null; S.version.capabilities.acts = ['persona_proposals', 'persona_propose_deny']; sent.length = 0;
    const h2 = cp.F.ppHtml(); await cp.F.ppApprove('pq1');
    ok(sent.length === 0 && /data-ppok="pq1" +disabled>核准寫回:這一版 AIB 還沒有/.test(h2) && !h2.includes('窗上的對照碼'), 'reason: pp_approve_without_act_not_yet');
    S.pp.items = []; S.pp.at = Date.now(); ok(cp.F.ppHtml() === '<div class="apn">現在沒有夥伴提案改人格卡</div>', 'reason: pp_empty');
    S.version.capabilities.acts = ['persona_proposals', 'persona_propose_approve']; S.pp.items = [P1]; S.pp.msg = null; sent.length = 0; await cp.F.ppDeny('pq1'); ok(sent.length === 0 && !!cp.F.ppCard('pq1') && /data-ppno="pq1" +disabled/.test(cp.F.ppHtml()), 'reason: pp_deny_without_act_not_sent');
    S.version.capabilities.acts = ['persona_proposals', 'persona_propose_deny', 'persona_propose_approve']; S.pp.items = [P1]; S.pp.ans = 'pq1'; ok((cp.F.ppHtml().match(/disabled/g) || []).length === 2, 'reason: pp_busy_disables');
  })());
  ok(!/act\(['"]persona_propos/.test(ws) && ws.includes("const ppHas = (k) => hasAct(PP_ACTS[k]) === true;") && ws.includes("<div class=\"aplab\">✍️ 夥伴想改自己的人格卡</div>${ppHtml()}</div>") && ws.includes("const ppo = x.closest('[data-ppok]'); if (ppo) return ppApprove(ppo.dataset.ppok); const ppn = x.closest('[data-ppno]'); if (ppn) return ppDeny(ppn.dataset.ppno);"), 'reason: pp_wired_behind_has');
  ok(ws.includes("const na = x.closest('[data-netans]'); if (na) {") && ws.includes("const nrv = x.closest('[data-netrv]'); if (nrv) {") && ws.includes('<div class="aplab">一直允許的位址</div>${netAllowHtml(id)}') && ws.includes('<div class="aplab">⚠️ 需要你決定</div>${netAskHtml()}'), 'reason: net_wired');
  // 3e53b IFACE-netcard r1(f163c N3 / N2):seats.net_cards 張數 ⇒ 紅點 + 面板沒開時提示一次(變多才再提示);面板開著就重讀卡;倒數每秒一格、最後 10 秒寫快逾時
  { const said = [], loads = [], S = { add: null }, cx = vm.createContext({ S, esc: (x) => String(x), say: (m, k) => said.push([m, k]), hasAct: () => true, act: async (t) => { loads.push(t); return { items: [] }; }, render: () => {}, setTimeout: () => 0, Date: { now: () => 1000000 } });
    vm.runInContext(NETBLK + '\nthis.F = { netSeen, netDot, netLeft };', cx);
    cx.F.netSeen(undefined); ok(S.netCards === null && cx.F.netDot() === '' && said.length === 0, 'reason: net_seen_absent');
    cx.F.netSeen(2); ok(S.netCards === 2 && said.length === 1 && said[0][0] === '有夥伴要連網,需要你決定(2 張,點「+ AI 夥伴」看)' && said[0][1] === 'warn' && cx.F.netDot().includes('>2</i>') && cx.F.netDot().includes('aria-label="2 張連線要你決定"'), 'reason: net_seen_nag');
    cx.F.netSeen(2); cx.F.netSeen(1); ok(said.length === 1, 'reason: net_seen_nag_only_when_more');
    cx.F.netSeen(12); ok(said.length === 2 && cx.F.netDot().includes('>9+</i>'), 'reason: net_seen_more_again');
    S.add = { mine: true }; cx.F.netSeen(13); ok(said.length === 2 && loads[0] === 'net_card_list', 'reason: net_seen_open_reloads');
    cx.F.netSeen(-1); ok(S.netCards === null && cx.F.netDot() === '', 'reason: net_seen_bad_number');
    ok(cx.F.netLeft(1000000 + 40000) === '還有約 40 秒,沒選就拒絕' && cx.F.netLeft(1000000 + 7000) === '快逾時了(約 7 秒),沒選就拒絕' && cx.F.netLeft(999000) === '已逾時,拒絕了', 'reason: net_left_words'); }
  ok(ws.includes('    netSeen(seats && seats.net_cards);') && ws.includes('<b>我的 AI 夥伴 · 隨時改權限</b>${netDot()}') && ws.includes("      if (S.netCards > 0) S.add.mine = true;") && ws.includes("for (const b of document.querySelectorAll('[data-netexp]')) b.textContent = netLeft(Number(b.dataset.netexp)); }, 1000);") && ws.includes("Notification.permission === 'granted'") && ws.split('Notification.requestPermission').length === 2 && ws.includes('  function pnAsk() {\n    try { const r = Notification.requestPermission();'), 'reason: net_cards_wired');
  // 3e53b net_card_* / net_allow_*(IFACE-netcard r0,aibd act 還沒寫):頁面只經 NET_ACTS + netHas 叫,沒有就寫這一版還沒有。合進來後改走上面的 act 守門
  ok(!/act\(['"]net_(card|allow)_/.test(ws) && ws.includes("const netHas = (k) => hasAct(NET_ACTS[k]) === true;"), 'reason: net_acts_only_behind_has');
  { const fw = (ws.match(/    net_card_answer: \(b\) => [^\n]*\n/) || [''])[0]; ok(fw.includes("['開放', o.id ? netAlwaysWords(o, c) : String(b.choice), true]].concat(b.choice === 'always' ? [['影響', netAlwaysWho(c), true]] : [])") && fw.includes("['目的地', String(c.dest_ip || '') + ':' + String(c.dest_port || ''), true]"), 'reason: net_fp_card'); }
  // 我的 AI 夥伴(示意 #seatsBox):整塊預設收合;逐位展開 = 它的模式那欄亮、表頭全不能點;改權限 / 請求卡 / 一直允許寫這一版還沒有
  { const cm = vm.createContext({ esc: (x) => String(x), ptSeatBox: () => '', ppHtml: () => '<i>PP</i>', pwHtml: () => '<i>PW</i>', AP_HOST_NAME: '管理主機', AP_MODE: { safe: ['討論研究', '低'], work: ['沙盒開發', '中'], dgrs: ['完全權限', '最高'] }, isArch: () => false, seatShort: (x) => x.seat_id, present: () => [{ seat_id: 'a1', mode: 'work', persona_name: '寫手' }, { seat_id: 'b2', mode: 'dgrs' }], hasAct: () => null, S: {}, setTimeout: () => 0 });
    vm.runInContext(NETBLK + (ws.match(/  const apModeKnown = [^\n]*\n  const apModeOf = [^\n]*\n  const apDan = [^\n]*\n/) || [''])[0] + (ws.match(/  const AP_PERMS = [^\n]*\n  const AP_LEVEL = [^\n]*\n/) || [''])[0] + (ws.match(/  const AP_NOTE = [^\n]*\n/) || [''])[0] + (ws.match(/  const AP_MINE_NO = [^\n]*\n  const AP_ASK_NO = [^\n]*\n/) || [''])[0] + fnSrc('apCmp') + fnSrc('apMine') + '\nthis.apMine = apMine;', cm);
    const h0 = cm.apMine({}), h1 = cm.apMine({ mine: true }), h2 = cm.apMine({ mine: true, mineSeat: 'a1' });
    ok(h0.includes('aria-expanded="false"><b>我的 AI 夥伴 · 隨時改權限</b><span class="apex">2 位在工作</span>') && !h0.includes('data-apms'), 'reason: s1b_mine_closed');
    ok(h1.includes('data-apms="a1"') && h1.includes('data-apms="b2"') && h1.includes('這一版 AIB 還沒有(現在一律擋)') && !h1.includes('class="apcmp'), 'reason: s1b_mine_rows');
    ok(h2.includes('<button type="button" class="apmrh" data-apms="a1" aria-expanded="true">') && h2.includes('<b class="ch off s">沙盒開發</b>') && !/data-addm=/.test(h2) && h2.includes('在這裡改已開那位的權限:這一版 AIB 還沒有'), 'reason: s1b_mine_seat_open'); }
  ok(ws.includes('      ${apTop(A)}${set}\n      ${apMine(A)}\n') && ws.includes("if (x.closest('[data-apmine]')) { S.add.mine = !S.add.mine; return render(); }"), 'reason: s1b_mine_not_in_dialog');
  // 專注已有專案(示意 editor('node')):「不指定」+ 搜尋 + 清單 + 說明,不用先選角色;選了專案而沒角色 ⇒ 先帶「作者」並寫出來(aibd 掛專案要角色,不默默丟掉)
  ok(ws.includes('const where = `<div class="apl"><button type="button" class="apr ${!node ? \'on\' : \'\'}" data-addnu="" aria-pressed="${!node}"><b>不指定</b>') && ws.includes("esc(nodeT || node || '不指定'), where)") && !ws.includes('先選角色才要掛到項目'), 'reason: s1b_node_search_always');
  ok(ws.includes("if (S.add.node && !S.add.role && roleList().some((r) => r.uid === 'author')) { S.add.role = 'author'; S.add.roleAuto = true; }") && ws.includes("S.add.role = ro.dataset.addrole; S.add.roleAuto = false;") && ws.includes("node && A.roleAuto ? ';掛到專案要一個角色,先幫你選了「作者」,角色那列可改'") && ws.includes("node && !A.role ? ';掛到專案要一個角色,請在角色那列選一個"), 'reason: s1b_node_role_auto');
  // 合併類似(示意 merge*):找名字很像的分組(幾乎一樣預設併、可能類似預設不併),◉ 選留下、點名字取消、預覽;確認合併 = 這一版還沒有、不送
  { const st = { add: null }, cm = vm.createContext({ S: st, esc: (x) => String(x), render: () => {}, askLang: () => st.lang || 'zh-TW', hasAct: (t) => ((st.acts || []).includes(t) ? true : null), act: async (t, b) => { (st.sent = st.sent || []).push([t, b]); if (st.mfErr) throw Object.assign(new Error('x'), { code: 'boom' }); if (t === 'merge_log') return st.logs.shift() || {}; return st.mfReply; }, rgWhy: (e) => 'W:' + e.code, rgCode: (e) => String((e && e.code) || ''), fingerAct: async (t, b) => { (st.fp = st.fp || []).push([t, b]); if (st.fpErr) throw Object.assign(new Error('x'), { code: st.fpErr }); return st.fpReply; }, loadRegistry: () => { st.regLoads = (st.regLoads || 0) + 1; }, setTimeout: (f) => { (st.timers = st.timers || []).push(f); return 0; }, present: () => [{ persona_uid: 'p2' }], personas: () => [['p1', 'AIB2測試流程工程師-2'], ['p2', 'AIB2測試流程工程師'], ['p3', '二樓辦公室前端工程師'], ['p4', '二樓辦公室後端工程師'], ['p5', '研究員']], roleList: () => [{ uid: 'author', name: '作者', builtin: true }] });
    vm.runInContext((ws.match(/  const MG_KN = [^\n]*\n  const MG_NO = [^\n]*\n  const mgNorm = [^\n]*\n/) || [''])[0] + fnSrc('mgScore') + fnSrc('mgItems') + fnSrc('mgFind') + fnSrc('mgFromAib') + fnSrc('mgGroups') + (ws.match(/  const mgWait = [^\n]*\n/) || [''])[0] + (ws.match(/  const AIB_UNSEEN = [^\n]*\n/) || [''])[0] + '  // 6770f' + (ws.split('  // 6770f IFACE-merge r1 §2–§5')[1] || '').split('  function mgOf(A, kind) {')[0] + fnSrc('mgOf') + fnSrc('mgBtn') + fnSrc('mgPanel') + fnSrc('mgClick') + '\nthis.F = { mgPartRetry, mgFind, mgFromAib, mgGroups, mgBtn, mgPanel, mgClick, MG_NO, mgOptBody, mgOptHtml, MG_NET, mgNetHtml, MG_WHY, MG_UNDOING, MG_OP, mgOpName, MG_RETRY, mgT, MG_TX, mgPvHtml, mgDoneHtml, mgKeptWords, mgEffWords, mgCodeWords, mgPartLoad, mgPartHtml };', cm);
    const G = cm.F.mgFind('persona'), g0 = G.find((g) => g.items.some((x) => x.uid === 'p1')), g1 = G.find((g) => g.items.some((x) => x.uid === 'p3'));
    ok(G.length === 2 && g0.sure && g0.keep === 'p2' && !g0.off.p1 && g1 && !g1.sure && Object.keys(g1.off).length === 1, 'reason: s1b_merge_find');
    st.add = { merge: '' }; const ck = (d) => ({ closest: (q) => { const k = q.slice(6, -1); return Object.prototype.hasOwnProperty.call(d, k) ? { dataset: { [k.replace(/-([a-z])/g, (m, c) => c.toUpperCase())]: d[k] }, checked: !!d.__checked } : null; } });
    cm.F.mgClick(ck({ 'apmg': 'persona' })); ok(st.add.merge === 'persona' && cm.F.mgBtn(st.add, 'persona').includes('⇄ 合併類似 · 2 組') && cm.F.mgPanel(st.add, 'persona').includes('找到 2 組類似的人格'), 'reason: s1b_merge_panel');
    const gi = st.add.mx.G.indexOf(st.add.mx.G.find((g) => g.items.some((x) => x.uid === 'p1')));
    cm.F.mgClick(ck({ 'apmgk': gi + '|p1' })); ok(st.add.mx.G[gi].keep === 'p1', 'reason: s1b_merge_keep');
    { const hj = st.add.mx.G.findIndex((g) => !g.sure), H = st.add.mx.G[hj], o = Object.keys(H.off)[0]; cm.F.mgClick(ck({ 'apmgk': hj + '|' + o })); ok(H.keep === o && !H.off[o], 'reason: s1b_merge_keep_unoff'); }
    cm.F.mgClick(ck({ 'apmgp': 'all' })); const pv = cm.F.mgPanel(st.add, 'persona'); ok(pv.includes('合併預覽 · 人格') && pv.includes('<span class="apmgc out">AIB2測試流程工程師</span>') && pv.includes('<b>1</b> 位工作中的夥伴受影響'), 'reason: s1b_merge_preview');
    cm.F.mgClick(ck({ 'apmgok': '1' })); ok(st.add.mx.msg === cm.F.MG_NO && cm.F.mgPanel(st.add, 'persona').includes('合併:這一版 AIB 還沒有'), 'reason: s1b_merge_not_faked');
    // 6770f IFACE-merge r0 §1:有 merge_find ⇒ 用 aibd 的分組(keep / ticked / sure / low / builtin / used),打開時讀一次;讀不到寫出原因;沒有 ⇒ 照舊頁面自己找
    const mgP1 = (async () => {
      const tick = () => new Promise((r) => setImmediate(r));
      st.runTimers = () => { const t = st.timers || []; st.timers = []; t.forEach((f) => f()); };
      st.acts = ['merge_find']; st.sent = []; st.mfReply = { kind: 'persona', groups: [{ items: [{ uid: 'q2', name: '甲-2', used: 0, builtin: false }, { uid: 'q1', name: '甲', used: 3, builtin: false }, { uid: 'q3', name: '甲 3', used: 1, builtin: false }], keep: 'q1', sure: false, low: 0.78, ticked: ['q2'] }, { items: [{ uid: 'solo', name: '單' }], keep: 'solo' }, { items: [{ uid: 'z1', name: '乙' }, { uid: 'z2', name: '乙-2' }], keep: 'z1', sure: true, low: null, ticked: ['z2'] }] };
      st.add = {}; cm.F.mgClick(ck({ 'apmg': 'persona' })); cm.F.mgBtn(st.add, 'persona'); cm.F.mgBtn(st.add, 'persona'); ok(cm.F.mgPanel(st.add, 'persona').includes('讀取中…') && st.sent.length === 1 && st.sent[0][0] === 'merge_find' && st.sent[0][1].kind === 'persona', 'reason: mg_aib_loading');
      await tick(); st.add.mx = null; const p = cm.F.mgPanel(st.add, 'persona'), G = st.add.mx.G;
      ok(G.length === 2 && G[1].low === null && !p.includes('相似度 0%') && G[0].keep === 'q1' && !G[0].off.q2 && G[0].off.q3 === true && G[0].items[1].use === 3 && p.includes('相似度 78%') && p.includes('可能類似'), 'reason: mg_aib_groups ' + JSON.stringify(G));
      ok(cm.F.mgBtn(st.add, 'persona').includes('· 2 組') && st.sent.length === 1, 'reason: mg_aib_read_once');
      cm.F.mgClick(ck({ 'apmg': 'persona' })); cm.F.mgClick(ck({ 'apmg': 'persona' })); cm.F.mgBtn(st.add, 'persona'); ok(st.sent.length === 2, 'reason: mg_aib_reread_on_open');
      await tick(); st.mfErr = true; cm.F.mgClick(ck({ 'apmg': 'persona' })); cm.F.mgClick(ck({ 'apmg': 'persona' })); cm.F.mgBtn(st.add, 'persona'); await tick(); st.add.mx = null; ok(cm.F.mgPanel(st.add, 'persona').includes('讀不到:W:boom'), 'reason: mg_aib_err_shown');
      st.mfErr = false; st.acts = []; st.add.mx = null; ok(cm.F.mgGroups('persona').length === 2, 'reason: mg_without_act_local');
    })(); lateChecks.push(mgP1);
    // 6770f IFACE-merge r1 §2–§5:預覽只送 keep + merge(其他欄不送 = aibd 預設);確認 = fingerAct merge_run 原樣送回 plan + plan_sha;進度讀 merge_log;plan_changed ⇒ 重新預覽;還原 + 沒動的項
    lateChecks.push((async () => {
      const tick = () => new Promise((r) => setImmediate(r));
      await mgP1;
      st.acts = ['merge_find', 'merge_preview', 'merge_run', 'merge_log', 'merge_undo']; st.sent = []; st.mfErr = false;
      st.mfReply = { kind: 'persona', groups: [{ items: [{ uid: 'q1', name: '甲', used: 2 }, { uid: 'q2', name: '甲-2', used: 0 }], keep: 'q1', sure: true, low: 1, ticked: ['q2'] }] };
      st.add = {}; cm.F.mgClick(ck({ 'apmg': 'persona' })); cm.F.mgBtn(st.add, 'persona'); await tick(); st.add.mx = null; cm.F.mgPanel(st.add, 'persona');
      const PLAN = { kind: 'persona', groups: [{ keep: 'q1', merge: ['q2'], name: '甲', days: 30, notes: 'skip', card: 'keep', seat_to: {} }] };
      st.mfReply = { plan_sha: 'f'.repeat(64), needs_owner: true, window_sha12: '0123456789ab', plan: PLAN, groups: [{ keep: 'q1', merge: ['q2'], effects: [{ tag: '換人格', text: '@a1 下次開改用「甲」' }] }], steps: ['@a1 下次開改用「甲」', '封存「甲-2」(30 天內可還原)'], other_hosts: '別台上的副本不會改' };
      st.sent = []; cm.F.mgClick(ck({ 'apmgp': 'all' })); ok(cm.F.mgPanel(st.add, 'persona').includes('正在算預覽') && st.sent.length === 1 && st.sent[0][0] === 'merge_preview' && JSON.stringify(st.sent[0][1]) === JSON.stringify({ kind: 'persona', groups: [{ keep: 'q1', merge: ['q2'] }] }), 'reason: mg_preview_sends_only_keep_merge ' + JSON.stringify(st.sent));
      ok(/data-apmgok="1" disabled/.test(cm.F.mgPanel(st.add, 'persona')), 'reason: mg_run_waits_preview');
      await tick(); const pv = cm.F.mgPanel(st.add, 'persona');
      ok(pv.includes('<li>封存「甲-2」(30 天內可還原)</li>') && pv.includes('<b>換人格</b>@a1 下次開改用「甲」') && pv.includes('別台上的副本不會改') && pv.includes('<code>0123456789ab</code>') && !/data-apmgok="1" disabled/.test(pv), 'reason: mg_preview_drawn');
      // 可改欄位:改了才送那一欄,改回預設就不送;人格才有合卡、大腦才有搬筆記(notes_check 不行就灰掉)
      const g0 = () => st.sent[0][1].groups[0];
      st.sent = []; cm.F.mgClick(ck({ 'apmgd': '7' })); await tick(); ok(st.sent.length === 1 && g0().days === 7 && !('card' in g0()) && cm.F.mgPanel(st.add, 'persona').includes('data-apmgd="7" aria-pressed="true"'), 'reason: mg_opt_days_sent');
      st.sent = []; cm.F.mgClick(ck({ 'apmgcard': '1', __checked: true })); await tick(); ok(g0().card === 'propose' && g0().days === 7, 'reason: mg_opt_card_sent');
      st.sent = []; cm.F.mgClick(ck({ 'apmgd': 'forever' })); await tick(); ok(st.sent.length === 1 && g0().days === 'forever' && cm.F.mgPanel(st.add, 'persona').includes('data-apmgd="forever" aria-pressed="true"') && cm.F.mgPanel(st.add, 'persona').includes('>永久</button>'), 'reason: mg_opt_forever_sent');
      st.sent = []; cm.F.mgClick(ck({ 'apmgd': '30' })); await tick(); ok(!('days' in g0()) && g0().card === 'propose', 'reason: mg_opt_default_not_sent');
      st.sent = []; cm.F.mgClick(ck({ 'apmgcard': '1', __checked: false })); await tick(); ok(JSON.stringify(Object.keys(g0())) === '["keep","merge"]', 'reason: mg_opt_back_to_defaults');
      st.sent = []; cm.F.mgClick(ck({ 'apmgnotes': '1', __checked: true })); await tick(); ok(st.sent.length === 0 && !cm.F.mgPanel(st.add, 'persona').includes('data-apmgnotes'), 'reason: mg_opt_notes_not_for_persona');
      ok(JSON.stringify(cm.F.mgOptBody({ kind: 'brain', opt: { notes: 'copy', days: 90, card: 'propose' } })) === '{"days":90,"notes":"copy"}' && JSON.stringify(cm.F.mgOptBody({ kind: 'role', opt: { days: 5, notes: 'copy' } })) === '{}' && JSON.stringify(cm.F.mgOptBody({ kind: 'role', opt: { days: null } })) === '{}' && JSON.stringify(cm.F.mgOptBody({ kind: 'role', opt: { days: 'forever' } })) === '{"days":"forever"}', 'reason: mg_opt_body_by_kind');
      { const keep = st.add.mx, keepReply = st.mfReply; st.add.mx = { kind: 'brain', G: [{ items: [{ uid: 'b1', name: 'B' }, { uid: 'b2', name: 'B-2' }], keep: 'b1', off: {}, sure: true }], prev: 'all', opt: {}, pv: null };
        st.mfReply = { plan_sha: '1'.repeat(64), plan: { kind: 'brain', groups: [{ keep: 'b1', merge: ['b2'] }] }, notes_check: { files: 3, cloud_placeholders: 2, over_limit: false } };
        st.sent = []; cm.F.mgClick(ck({ 'apmgnotes': '1', __checked: true })); await tick(); await tick(); await tick();
        ok(st.sent.length === 2 && st.sent[0][1].groups[0].notes === 'copy' && !('notes' in st.sent[1][1].groups[0]) && st.add.mx.opt.notes === undefined && !!st.add.mx.ncBad, 'reason: mg_notes_blocked_repreview_without_copy ' + JSON.stringify(st.sent.map((x) => x[1].groups)));
        const h = cm.F.mgOptHtml(st.add); ok(h.includes('data-apmgnotes="1"  disabled') && h.includes('這組筆記不能複製:有 2 個雲端還沒下載的檔') && !h.includes('checked'), 'reason: mg_opt_notes_blocked ' + h.slice(0, 200));
        st.sent = []; cm.F.mgClick(ck({ 'apmgnotes': '1', __checked: true })); await tick(); await tick(); ok(st.sent.length >= 1 && st.sent.every((x) => !('notes' in x[1].groups[0])) && !cm.F.mgOptHtml(st.add).includes('checked'), 'reason: mg_notes_blocked_never_sent');
        cm.F.mgClick(ck({ 'apmgback': '1' })); ok(st.add.mx.ncBad === null, 'reason: mg_ncbad_cleared_on_back'); st.add.mx.ncBad = { over_limit: true }; st.mfReply = { plan_sha: '2'.repeat(64), plan: {} }; cm.F.mgClick(ck({ 'apmgp': 'all' })); ok(st.add.mx.ncBad === null, 'reason: mg_ncbad_cleared_on_pick'); await tick();
        st.add.mx = keep; st.mfReply = keepReply; }
      st.fp = []; st.fpReply = { batch_id: 'mb_1', state: 'run' }; st.logs = [{ batches: [{ batch_id: 'mb_1', state: 'run', steps: [{ seq: 1, op: '換人格', target: '@a1', state: 'done' }, { seq: 2, op: '封存', target: '甲-2', state: 'pending' }] }] }, { batches: [{ batch_id: 'mb_0', state: 'done' }, { batch_id: 'mb_1', state: 'done', can_undo: true, keep_until: 1800000000, steps: [{ seq: 1, op: '換人格', target: '@a1', state: 'done' }] }] }];
      st.sent = []; cm.F.mgClick(ck({ 'apmgok': '1' })); await tick(); await tick();
      ok(st.fp.length === 1 && st.fp[0][0] === 'merge_run' && st.fp[0][1].plan === PLAN && st.fp[0][1].plan_sha === 'f'.repeat(64) && Object.keys(st.fp[0][1]).length === 2, 'reason: mg_run_sends_aibd_plan');
      ok(st.sent.some((x) => x[0] === 'merge_log' && x[1].batch_id === 'mb_1') && cm.F.mgPanel(st.add, 'persona').includes('… 封存 甲-2') && cm.F.mgPanel(st.add, 'persona').includes('✓ 換人格 @a1') && st.regLoads > 0, 'reason: mg_run_progress');
      await tick(); st.runTimers(); await tick(); await tick(); const dn = cm.F.mgPanel(st.add, 'persona');
      ok(dn.includes('合併好了;工作中的夥伴下次開才換') && !dn.includes('系統視窗會寫對照碼') && dn.includes('已送出,看下面進度') && dn.includes('data-apmgundo="mb_1"') && dn.includes('前可整筆還原') && !dn.includes('data-apmgok'), 'reason: mg_run_done_undo_offered');
      st.fpReply = { state: 'partial_undo', kept_changed: [{ target: '甲', why: '改過名' }] }; cm.F.mgClick(ck({ 'apmgundo': 'mb_1' })); await tick(); await tick();
      const ud = cm.F.mgPanel(st.add, 'persona'); ok(st.fp[1][0] === 'merge_undo' && st.fp[1][1].batch_id === 'mb_1' && ud.includes('留下的「甲」合併後改過,沒有動它(改過名)') && !ud.includes('data-apmgundo'), 'reason: mg_undo_partial');
      st.add.mx.done.log = { state: 'done', can_undo: true, keep_until: null }; st.add.mx.done.busy = false; ok(cm.F.mgPanel(st.add, 'persona').includes('封存不設期限,隨時可整筆還原'), 'reason: mg_done_forever_words'); st.add.mx.done.log = { state: 'done', can_undo: true }; ok(!cm.F.mgPanel(st.add, 'persona').includes('永久封存'), 'reason: mg_done_no_keep_until_not_forever');
      st.add.mx.done.log = { state: 'done', can_undo: false }; ok(!cm.F.mgPanel(st.add, 'persona').includes('data-apmgundo'), 'reason: mg_undo_only_when_can');
      // 6770f 還原後續 dcaa781657:state undoing = 還原中(四語,不再寫成「合併中…」);kept_changed retry:true = 寫不回去,沒有 retry = 合併後改過
      st.lang = 'en';
      { const U = cm.F.MG_UNDOING; st.add.mx.done.log = { state: 'undoing' }; const uh = cm.F.mgPanel(st.add, 'persona');
        ok(U && U['zh-TW'] === '還原中…' && U.en === 'Undoing…' && U.ja === '元に戻しています…' && U.ko === '되돌리는 중…' && uh.includes('Undoing…') && !uh.includes('合併中…') && !uh.includes('data-apmgundo'), 'reason: mg_undoing_words ' + uh.slice(0, 160));
        st.lang = '';
        st.add.mx.done.log = { state: 'partial_undo' }; st.add.mx.done.kept = [{ target: '乙', why: '磁碟滿', retry: true }, { target: '丙' }]; const kh = cm.F.mgPanel(st.add, 'persona');
        ok(kh.includes('「乙」寫不回去,這次沒還原(磁碟滿)') && !kh.includes('留下的「乙」') && kh.includes('留下的「丙」合併後改過,沒有動它'), 'reason: mg_undo_kept_retry_vs_changed ' + kh.slice(0, 200));
        st.add.mx.done.kept = []; st.lang = 'en'; }
      // 6770f AP23 a0eb770752:net_allow {code, count} ⇒ 頁面四語;count 0 / 沒鍵 / 不認得的 code 不寫;3e53b:只寫「之後的新連線不再放行」
      { const N = cm.F.MG_NET, L = ['zh-TW', 'en', 'ja', 'ko'], C = ['will_revoke', 'revoked', 'not_restored'];
        ok(L.every((l) => N[l] && C.every((c) => typeof N[l][c] === 'function' && N[l][c](7).includes('7'))) && !L.some((l) => C.some((c) => /通道|tunnel|トンネル|터널/.test(N[l][c](1)))), 'reason: mg_net_four_langs');
        ok(N['zh-TW'].will_revoke(3) === '合併會收回 3 個「一直允許」的網路位址,不轉給留下的人格;之後的新連線不再放行' && N['zh-TW'].revoked(3) === '已收回 3 個「一直允許」的網路位址;之後的新連線不再放行' && N['zh-TW'].not_restored(3) === '收回的 3 個「一直允許」網路位址不會恢復;要用請重新允許', 'reason: mg_net_zh_words');
        ok(N.en.revoked(2) === 'Took back 2 "always allow" network address(es). New connections will no longer be allowed.' && N.en.will_revoke(1).endsWith('New connections will no longer be allowed.') && N.ja.revoked(1).endsWith('今後の新しい接続は許可されません。') && N.ko.revoked(1).endsWith('이후 새 연결은 허용되지 않습니다.'), 'reason: mg_net_en_ja_ko_words');
        ok(cm.F.mgNetHtml({ code: 'revoked', count: 0 }) === '' && cm.F.mgNetHtml(null) === '' && cm.F.mgNetHtml({ code: 'gone', count: 2 }) === '' && cm.F.mgNetHtml({ code: 'revoked', count: 1.5 }) === '' && cm.F.mgNetHtml({ code: 'revoked', count: 2 }) === '<div class="apn apwarn">' + N.en.revoked(2) + '</div>', 'reason: mg_net_only_real_count');
        st.add.mx.done.net = { code: 'not_restored', count: 2 }; ok(cm.F.mgPanel(st.add, 'persona').includes(N.en.not_restored(2)), 'reason: mg_net_in_done'); st.add.mx.done.net = null;
        ok(cm.F.MG_WHY.net_allow_unreadable === '讀不到網路授權清單,這次沒做', 'reason: mg_net_unreadable_words');
        const O = cm.F.MG_OP.net_revoke; st.add.mx.done.log = { state: 'done', steps: [{ op: 'net_revoke', target: 'p_old', state: 'done' }, { op: 'archive', target: 'p_old', state: 'done' }, { op: 'constructor', target: 'x', state: 'done' }] }; const oh = cm.F.mgPanel(st.add, 'persona');
        ok(O['zh-TW'] === '收回網路授權' && O.en === 'Take back network permissions' && O.ja === 'ネットワーク許可の取り消し' && O.ko === '네트워크 권한 회수' && oh.includes('✓ Take back network permissions p_old') && !oh.includes('net_revoke') && oh.includes('✓ archive p_old') && oh.includes('✓ constructor x'), 'reason: mg_op_net_revoke_named ' + oh.slice(0, 240)); }
      // ebab8 02:4x:partial_undo + retry > 0 + can_undo ⇒「再試一次還原(N 項)」;再按 = 新的 fingerAct、只送 batch_id;retry 0 或過期不出
      { const R = cm.F.MG_RETRY, D = st.add.mx.done; D.busy = false; D.err = ''; D.log = { state: 'done', can_undo: true }; D.kept = [];
        ok(R && R['zh-TW'](3) === '再試一次還原(3 項)' && R.en(1) === 'Try the undo again (1 item)' && R.en(2) === 'Try the undo again (2 items)' && R.ja(2) === 'もう一度元に戻す(2 件)' && R.ko(2) === '다시 되돌리기(2개)', 'reason: mg_retry_words');
        const n0 = st.fp.length; st.fpReply = { state: 'partial_undo', kept_changed: [{ target: '乙', retry: true }, { target: '丙' }], retry: 1 }; st.logs = [{ batches: [{ batch_id: 'mb_1', state: 'partial_undo', can_undo: true }] }];
        cm.F.mgClick(ck({ 'apmgundo': 'mb_1' })); await tick(); await tick(); await tick(); const r1 = cm.F.mgPanel(st.add, 'persona');
        ok(st.fp.length === n0 + 1 && r1.includes('data-apmgundo="mb_1"') && r1.includes('>Try the undo again (1 item)</button>') && !r1.includes('整筆還原'), 'reason: mg_retry_offered ' + r1.slice(0, 300));
        st.fpReply = { state: 'undone', kept_changed: [], retry: 0 }; cm.F.mgClick(ck({ 'apmgundo': 'mb_1' })); await tick(); await tick(); const r2 = cm.F.mgPanel(st.add, 'persona');
        ok(st.fp.length === n0 + 2 && st.fp[n0 + 1][0] === 'merge_undo' && JSON.stringify(st.fp[n0 + 1][1]) === '{"batch_id":"mb_1"}' && !r2.includes('data-apmgundo') && r2.includes('The whole merge was undone'), 'reason: mg_retry_new_owner_check_each_time');
        D.log = { state: 'partial_undo', can_undo: true }; D.retry = 0; ok(!cm.F.mgPanel(st.add, 'persona').includes('data-apmgundo'), 'reason: mg_retry_none_when_zero');
        D.retry = 2; D.log = { state: 'partial_undo', can_undo: false }; ok(!cm.F.mgPanel(st.add, 'persona').includes('data-apmgundo'), 'reason: mg_retry_none_when_expired');
        D.log = { state: 'partial_undo', can_undo: true }; ok(cm.F.mgPanel(st.add, 'persona').includes('>Try the undo again (2 items)</button>'), 'reason: mg_retry_count_shown'); D.retry = 0; }
      // ebab8 02:4x 面板整段四語(6770f 51384fcd78 代碼):預覽步驟照 effects kind、別台那句照 other_hosts_kind、沒還原的項照 kept kind、失敗照 code
      { const T = cm.F, pv = { plan_sha: 'a', needs_owner: false, other_hosts: '別台(舊句)', other_hosts_kind: 'other_hosts_unchanged', steps: ['舊步驟'], groups: [{ effects: [{ kind: 'rename', name: '甲1', tag: '合併後名稱', text: '舊' }, { kind: 'seat_next', seat: 'a1b2c', target: 'p5', tag: '換人格', text: '舊' }, { kind: 'archive', days: 30, tag: '封存', text: '舊' }] }, { effects: [{ kind: 'archive', days: null, tag: '封存', text: '舊' }] }] };
        const A = { mx: { pv, kind: 'persona' } }; st.lang = 'ja'; let h = T.mgPvHtml(A);
        ok(h.includes('<li>名前を「甲1」に変える</li><li>@a1b2c は次に開くとき人格「研究員」を使う</li><li>統合される方をアーカイブ(30 日以内ならまとめて元に戻せます)</li><li>統合される方を期限なしでアーカイブ(いつでもまとめて元に戻せます)</li><li>統合の記録に書き込む</li></ol>') && !h.includes('mgef') && !h.includes('舊') && h.includes('ほかの Mac / Windows にあるコピーは変わりません') && h.includes('AIB が行う手順'), 'reason: mg_preview_by_kind_ja ' + h.slice(0, 500));
        pv.groups[0].effects[2] = { kind: 'new_thing', tag: '新', text: '新的一步' }; delete pv.other_hosts_kind; st.lang = ''; h = T.mgPvHtml(A);
        ok(h.includes('<li>舊步驟</li>') && h.includes('<div class="mgef"><b>新</b>新的一步</div>') && h.includes('別台(舊句)'), 'reason: mg_preview_unknown_kind_keeps_sentences ' + h.slice(0, 300));
        st.lang = 'ko'; const K = (k) => T.mgKeptWords(k);
        ok(K({ target: 'x', kind: 'write_failed', why: '舊', retry: true }) === '"x"을(를) 다시 쓰지 못해 이번에는 되돌리지 않았습니다' && K({ target: 'p1', kind: 'net_not_restored', why: '舊' }) === '"p1"에서 회수한 네트워크 권한은 복원되지 않습니다. 필요하면 다시 허용하세요' && K({ target: 'b', kind: 'notes_changed', why: '舊', files: ['a.md', 'b.md'] }) === '"b"(으)로 복사한 노트는 병합 뒤에 바뀌어 그 자리에 두었습니다(바뀐 파일: a.md, b.md)' && K({ target: 'z', kind: 'zzz', why: '舊' }).endsWith('(舊)'), 'reason: mg_kept_by_kind_ko');
        st.lang = 'en'; ok(['seat_switched', 'assign_changed', 'changed_after'].every((k) => !K({ target: 't', kind: k, why: '舊' }).includes('舊')) && T.mgCodeWords('archive_failed') === "Archiving didn't work" && T.mgCodeWords('notes_copy_x') === "Copying the notes didn't work" && T.mgCodeWords('brain_gone') === "The second brain step didn't work" && T.mgCodeWords('zzz') === '', 'reason: mg_kept_and_codes_en');
        st.add.mx.done = { batch: 'mb_9', log: { state: 'done', can_undo: true, keep_until: 1767225600 } }; h = T.mgDoneHtml(st.add);
        ok(h.includes('Merged. Partners at work switch the next time they open') && h.includes('The whole merge can be undone until ') && h.includes('>Undo the whole merge</button>'), 'reason: mg_done_en ' + h.slice(0, 300));
        st.lang = ''; }
      // ebab8 03:0x:重新整理後 partial_undo 的批次:打開面板讀 merge_log(不帶 batch_id),這一種的 partial_undo 寫一行(沒還原的 = 步驟還是 done)+ 沒有再試鈕的白話
      { const acts0 = st.acts; st.acts = (st.acts || []).concat('merge_log'); st.sent = [];
        st.logs = [{ batches: [{ batch_id: 'mb_1', kind: 'persona', state: 'partial_undo', at: 1767225600, steps: [{ op: 'role_rename', target: 'p1', state: 'done' }, { op: 'net_revoke', target: 'p3', state: 'done' }, { op: 'seat_next', target: 'zz', state: 'undone' }] }, { batch_id: 'mb_2', kind: 'brain', state: 'partial_undo', steps: [{ target: 'b9', state: 'done' }] }, { batch_id: 'mb_3', kind: 'persona', state: 'undone', steps: [{ target: 'q9', state: 'done' }] }] }];
        const add0 = st.add; st.add = { merge: '' }; cm.F.mgClick(ck({ apmg: 'persona' })); const sent = st.sent.filter((x) => x[0] === 'merge_log'); st.add = add0; st.acts = acts0;
        lateChecks.push((async () => { await new Promise((r) => setImmediate(r)); st.lang = ''; const h = cm.F.mgPartHtml('persona'), hb = cm.F.mgPartHtml('brain');
          ok(sent.length === 1 && sent[0][0] === 'merge_log' && JSON.stringify(sent[0][1]) === '{"limit":10}' && h.includes('有 2 項沒還原:「AIB2測試流程工程師-2」、收回網路授權 「二樓辦公室前端工程師」') && h.includes('重新整理後這裡沒有「再試一次」') && !h.includes('zz') && !h.includes('q9') && !h.includes('b9') && hb === '', 'reason: mg_partial_after_refresh ' + h);
          { const pp = cm.F.mgPanel({ merge: 'persona', mx: null }, 'persona'), a1 = st.acts; st.acts = ['merge_log']; const pl = cm.F.mgPanel({ merge: 'persona', mx: null }, 'persona'); st.acts = a1; ok(pp.includes('有 2 項沒還原') && pl.includes('找到 ') && pl.includes('有 2 項沒還原'), 'reason: mg_partial_in_panel ' + pl.slice(0, 200)); }
          st.lang = 'ko'; ok(cm.F.mgPartHtml('persona').includes('2개 항목이 되돌려지지 않았습니다') && cm.F.mgPartHtml('persona').includes('"다시 시도"가 없으니'), 'reason: mg_partial_after_refresh_ko'); st.lang = ''; })());
        ok(cm.F.mgPanel({ merge: 'role', mx: null }, 'role').includes('apmgp'), 'reason: mg_partial_panel_still_draws'); }
      // 6770f DECISION-guidepage-backend §1:merge_log 帶 retry 且 can_undo ⇒ 重新整理後也有「再試一次還原(N 項)」;按下走 fingerAct merge_undo {batch_id},完後重讀 merge_log;沒這欄照舊句
      { const prior = lateChecks.slice(); lateChecks.push((async () => { await Promise.all(prior); const tk = () => new Promise((r) => setImmediate(r)); await tk(); await tk(); // 前面失敗要照樣讓整支紅:用 allSettled 會吞掉它們的未處理拒絕
        const acts0 = st.acts; st.acts = ['merge_log', 'merge_undo']; st.sent = []; st.fp = []; st.fpErr = null; st.lang = '';
        const B = (retry, can) => ({ batches: [{ batch_id: 'mb_7', kind: 'role', state: 'partial_undo', can_undo: can, retry, steps: [{ op: 'role_rename', target: 'r1', state: 'done' }, { op: 'role_rename', target: 'r2', state: 'done' }] }] });
        const at = async (L) => { st.logs = [L]; cm.F.mgPartLoad('role'); await tk(); return cm.F.mgPartHtml('role'); };
        let h = await at(B(2, true));
        ok(h.includes('data-apmgpretry="mb_7" data-apmgpk="role"') && h.includes('>再試一次還原(2 項)</button>') && h.includes('可以按「再試一次還原」') && !h.includes('重新整理後這裡沒有'), 'reason: mg_partial_retry_button ' + h);
        const hs = [await at(B(0, true)), await at(B(2, false)), await at({ batches: [{ batch_id: 'mb_7', kind: 'role', state: 'partial_undo', can_undo: true, steps: [{ target: 'r1', state: 'done' }] }] })];
        ok(hs.every((x) => !x.includes('data-apmgpretry') && x.includes('重新整理後這裡沒有「再試一次」')), 'reason: mg_partial_retry_needs_field_and_can_undo');
        await at(B(2, true)); st.sent = []; st.logs = [B(0, false)];
        const add0 = st.add; st.add = { merge: 'role' }; cm.F.mgClick({ closest: (q) => (q === '[data-apmgpretry]' ? { dataset: { apmgpretry: 'mb_7', apmgpk: 'role' } } : null) }); st.add = add0;
        await tk(); await tk();
        ok(st.fp.length === 1 && st.fp[0][0] === 'merge_undo' && JSON.stringify(st.fp[0][1]) === '{"batch_id":"mb_7"}' && st.sent.some((x) => x[0] === 'merge_log'), 'reason: mg_partial_retry_sends_undo_then_reloads ' + JSON.stringify([st.fp, st.sent]));
        st.lang = 'en'; h = await at(B(1, true));
        ok(h.includes('>Try the undo again (1 item)</button>') && h.includes('You can press'), 'reason: mg_partial_retry_en ' + h);
        st.lang = ''; st.acts = acts0; })()); }
      st.lang = '';
      // plan_changed ⇒ 自動重新預覽;run 回 failed ⇒ 寫已倒回
      cm.F.mgClick(ck({ 'apmgback': '1' })); st.sent = []; cm.F.mgClick(ck({ 'apmgp': 'all' })); await tick();
      st.fpErr = 'plan_changed'; st.sent = []; cm.F.mgClick(ck({ 'apmgok': '1' })); await tick(); await tick();
      ok(st.add.mx.msg === '清單在預覽後變了,請重新預覽' && st.sent.length === 1 && st.sent[0][0] === 'merge_preview' && !st.add.mx.done, 'reason: mg_plan_changed_repreviews');
      st.fpErr = ''; st.fpReply = { state: 'failed', stopped_at: 2, code: 'registry_busy' }; await tick(); cm.F.mgClick(ck({ 'apmgok': '1' })); await tick(); await tick();
      ok(cm.F.mgPanel(st.add, 'persona').includes('合併失敗(停在第 2 步),已做的步驟都倒回了(registry_busy)'), 'reason: mg_run_failed_rolled_back');
      cm.F.mgClick(ck({ 'apmgback': '1' })); cm.F.mgClick(ck({ 'apmgp': 'all' })); cm.F.mgClick(ck({ 'apmgback': '1' })); await tick(); await tick(); ok(st.add.mx.pv === null && !st.add.mx.pvBusy, 'reason: mg_stale_preview_dropped');
      st.acts = ['merge_find', 'merge_preview']; cm.F.mgClick(ck({ 'apmgback': '1' })); cm.F.mgClick(ck({ 'apmgp': 'all' })); await tick(); ok(!/data-apmgok="1" disabled/.test(cm.F.mgPanel(st.add, 'persona')), 'reason: mg_preview_without_run_button_live'); cm.F.mgClick(ck({ 'apmgok': '1' })); ok(st.add.mx.msg === cm.F.MG_NO && cm.F.mgPanel(st.add, 'persona').includes('合併:這一版 AIB 還沒有'), 'reason: mg_preview_without_run_says_why');
      st.acts = ['merge_find']; cm.F.mgClick(ck({ 'apmgback': '1' })); cm.F.mgClick(ck({ 'apmgp': 'all' })); cm.F.mgClick(ck({ 'apmgok': '1' })); ok(st.add.mx.msg === cm.F.MG_NO, 'reason: mg_no_run_act_not_faked');
    })());
  }
  { const cn = vm.createContext({ esc: (x) => String(x), personas: () => [['p1', '研究員']], askLang: () => 'zh-TW' }); vm.runInContext((ws.match(/  const MG_TX = \{[\s\S]*?\n  \};\n  const mgT = [^\n]*\n/) || [''])[0] + fnSrc('mgNextHtml') + '\nthis.f = mgNextHtml;', cn);
    ok(cn.f({ next: { persona_next: 'p1', brain_next: '家具店', batch_id: 'mb_1' } }) === '<div class="apn apnext">下次開換成 人格「研究員」、第二大腦「家具店」</div>' && cn.f({ next: null }) === '' && cn.f({ next: { persona_next: null, brain_next: null, batch_id: 'mb_2' } }) === '' && cn.f({}) === '' && cn.f({ next: { persona_next: 'zz' } }).includes('人格「zz」'), 'reason: mg_seat_next');
    ok(ws.includes('<i class="apchev" aria-hidden="true">⌄</i></button>${mgNextHtml(x)}${on ?') && ws.includes('位工作中的夥伴受影響(下次開才換,正在跑的不會中途換)'), 'reason: mg_next_wired'); }
  ok(ws.includes("const MG_WHY = { batch_unknown: '找不到這批合併紀錄',") && ws.includes('L = r && Array.isArray(r.batches) ? r.batches : [];'), 'reason: mg_log_r2_batches');
  { // 每個 mgT 鍵(含 MG_KN / MG_WHY / MG_KEPT / 前綴字)en / ja / ko 都有、佔位一樣;合併面板裡沒有沒包 mgT 的中文
    const cx = vm.createContext({ askLang: () => 'en' }); vm.runInContext((ws.match(/  const MG_TX = \{[\s\S]*?\n  \};\n  const mgT = [^\n]*\n/) || [''])[0] + 'this.TX = MG_TX;', cx);
    const TX = cx.TX, keys = new Set([...ws.matchAll(/mgT\('((?:[^'\\]|\\.)*)'/g)].map((m) => m[1]));
    for (const re of [/  const MG_KN = \{([^\n]*)\};/, /  const MG_WHY = \{([^\n]*)\};/, /  Object\.assign\(MG_WHY, \{([^\n]*)\}\);/, /  const MG_KEPT = \{([^\n]*)\};/]) for (const m of ((ws.match(re) || ['', ''])[1]).matchAll(/: '([^']*)'/g)) keys.add(m[1]);
    for (const re of [/  const MG_NO = '([^']*)';/, /  MG_WHY\.net_allow_unreadable = '([^']*)';/]) keys.add((ws.match(re) || [])[1] || 'MISSING:' + re.source); ['搬筆記沒成功', '第二大腦那一步沒成功'].forEach((k) => keys.add(k));
    const ph = (x) => JSON.stringify([...String(x).matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort());
    const miss = [...keys].filter((k) => ['en', 'ja', 'ko'].some((l) => !TX || !TX[l] || typeof TX[l][k] !== 'string' || ph(TX[l][k]) !== ph(k)));
    ok(TX && keys.size > 80 && miss.length === 0, 'reason: mg_tx_complete ' + miss.slice(0, 5).join(' | '));
    const sec = (((ws.split('  function mgNextHtml(x) {')[1] || '').split('\n  }\n')[0]) + '\n' + ((ws.split('  // 合併類似(示意 mergeBtn')[1] || '').split('\n  function mgClick(x) {')[0].replace(/^[^\n]*\n/, ''))).split('\n').filter((l) => !/^\s*\/\//.test(l) && !/^  (const MG_|MG_WHY\.|Object\.assign\(MG_WHY|const mgNorm|const mgCodeWords)/.test(l) && !/^      "/.test(l) && !/^    ('zh-TW'|en|ja|ko): \{/.test(l)).join('\n').replace(/\/\/[^\n'`]*$/gm, '').replace(/mgT\('(?:[^'\\]|\\.)*'/g, '');
    const left = [...new Set(sec.match(/[^\n]{0,30}[一-鿿][^\n]{0,30}/g) || [])];
    ok(sec.length > 5000 && left.length === 0, 'reason: mg_no_bare_chinese ' + left.slice(0, 4).join(' ‖ '));
  }
  ok(ws.includes("(!M.done.log || M.done.log.state === 'run' || M.done.log.state === 'undoing') && n < 150) setTimeout(() => mgLogPoll(A, batch, n + 1), 2000);") && ws.includes("batch_state: '這批正在還原或已經還原了'"), 'reason: mg_undoing_keeps_polling');
  ok(ws.includes('${st}${eff}${nc}${mgNetHtml(P.net_allow)}${oh ?') && ws.includes("log: { state: String(r.state || 'run') }, net: r.net_allow || null };") && ws.includes(' : []; M.done.net = (r && r.net_allow) || null;'), 'reason: mg_net_wired');
  ok(["'persona'", "'brain'", "'role'"].every((k) => ws.includes('`${mgBtn(A, ' + k + ')}${mgPanel(A, ' + k + ')}')) && ws.includes('      if (mgClick(x)) return;\n'), 'reason: s1b_merge_rows');
  // ⚙️ 自訂對話框(示意 chatBox / propose / chatDo):說要做什麼 ⇒ 用現有人格 / 第二大腦 / 角色 / 專案清單比對出建議卡;帶到下面真的帶;照這樣開 = 這一版還沒有、不送
  { const st = { reg: { brains: [{ uid: 'b1', name: '家具店客製化SEO' }, { uid: 'b2', name: 'AIB 核心開發工單' }], brainsLive: true } }, picked = [];
    const cm = vm.createContext({ S: st, esc: (x) => String(x).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c])), AP_MODE: { safe: ['討論研究', '低'], work: ['沙盒開發', '中'], dgrs: ['完全權限', '最高'] },
      personas: () => [['p1', '家具店SEO主管'], ['p2', 'AIB2網頁版頁面工程師'], ['p3', 'AIB2驗收審查員']], roleList: () => [{ uid: 'author', name: '作者' }, { uid: 'reviewer', name: '審查' }], nodeOpts: () => [['G3', '主線一 自動推進']],
      apPick: (A, k) => { picked.push(k); A.plan = k; }, brainPreselect: () => {} });
    vm.runInContext((ws.match(/  const mgNorm = [^\n]*\n/) || [''])[0] + (ws.match(/  const CH_HELLO = [\s\S]*?\n  \];\n/) || [''])[0] + fnSrc('chPick') + fnSrc('chClient') + fnSrc('chPropose') + fnSrc('chProp') + fnSrc('chBox') + fnSrc('chSend') + fnSrc('chDo') + '\nthis.F = { chPropose, chClient, chBox, chSend, chDo, CH_GO_NO };', cm);
    const p1 = cm.F.chPropose('幫家具店寫 SEO 文章'), p2 = cm.F.chPropose('修 AIB 網頁版的 bug,改完給人審'), p3 = cm.F.chPropose('每天整理新聞');
    ok(cm.F.chClient('幫家具店寫 SEO 文章', ['家具店SEO主管', '研究員']) === '家具店' && cm.F.chClient('每天整理新聞', ['家具店SEO主管']) === '' && cm.F.chClient('修 AIB 網頁版的 bug', ['AIB2網頁版頁面工程師']) === 'AIB', 'reason: s1b_chat_client_from_own_names');
    ok(cm.F.chClient('\u0130\u0130 幫 Acme 店寫 SEO 文章', ['acme 店seo主管']) === 'Acme', 'reason: s1b_chat_client_case_offset ' + cm.F.chClient('\u0130\u0130 幫 Acme 店寫 SEO 文章', ['acme 店seo主管']));
    ok(cm.F.chClient('寫 SEO 文章', ['家具店SEO主管']) === '' && cm.F.chPropose('幫家具店整理新聞').perNew === '家具店情報', 'reason: s1b_chat_client_skips_intent ' + cm.F.chPropose('幫家具店整理新聞').perNew);
    // ebab8 1123:公開倉不放真實客戶名 / 主機代號(字用跳脫寫,這支測試本身也不含原字)
    ok(["\u90a6\u5c3c", "\u5f18\u7dad", "\u6e05\u5c55", "\u82b1\u5abd", "\u5fc3+", "\u5433\u8ed2", "\u0045\u0055\u0030\u0031", "\u0065\u0075\u0030", "\u0073\u0069\u006e\u0030"].every((n) => !ws.includes(n)), 'reason: no_real_client_names_in_page');
    ok(p1.per && p1.per.uid === 'p1' && p1.brain && p1.brain.uid === 'b1' && p1.mode === 'safe' && p1.role.uid === 'author' && !p1.mates.length, 'reason: s1b_chat_match_seo');
    ok(p2.per.uid === 'p2' && p2.mode === 'work' && p2.mates.length === 1 && p2.mates[0].uid === 'p3' && p2.role.uid === 'author', 'reason: s1b_chat_match_dev');
    ok(!p3.per && p3.perNew && !p3.brain && /新聞/.test(p3.brainNew) && cm.F.chBox({ chat: [{ who: 'ai', p: 0 }], props: [p3] }).includes('要新建'), 'reason: s1b_chat_new');
    const A = {}; cm.F.chSend(A, '  幫家具店寫 SEO 文章  '); const h = cm.F.chBox(A);
    ok(A.chat.length === 3 && A.chat[1].t === '幫家具店寫 SEO 文章' && A.props.length === 1 && h.includes('data-chdo="0|go"') && h.includes('data-chdo="0|edit"') && h.includes('不是 AI 回的') && h.includes('data-apsub="custom:0"'), 'reason: s1b_chat_send');
    cm.F.chDo(A, 0, 'go'); ok(A.chat[A.chat.length - 1].t === cm.F.CH_GO_NO && !picked.length && !A.persona, 'reason: s1b_chat_go_not_faked');
    cm.F.chDo(A, 0, 'edit'); ok(picked[0] === 'custom:0' && A.persona === 'p1' && A.brain === 'b1' && A.mode === 'safe' && A.role === 'author' && A.chReveal, 'reason: s1b_chat_edit_fills');
    const X = {}; cm.F.chSend(X, '<b>x</b>'); ok(cm.F.chBox(X).includes('&lt;b&gt;x&lt;/b&gt;') && !cm.F.chBox(X).includes('<b>x</b>'), 'reason: s1b_chat_escape'); }
  ok(ws.includes("const subs = C && C.id === 'custom' ? chBox(A) : C ?") && ws.includes("if (e.target.dataset && e.target.dataset.chin && S.add && e.key === 'Enter' && !e.shiftKey && !imeBusy(e))"), 'reason: s1b_chat_wired');
  // 等你驗證卡照示意 verify-card:欄名是灰字、不吃全域 .k 的按鈕框
  ok(/\.fpc \.fpt span\.k\{border:0;border-radius:0;padding:0;background:none;box-shadow:none;/.test(read('apps/web/dist/ws.css')), 'reason: s1b_fpc_label_not_button');
  // S1c(400 寬再對示意,COMPARE r3 附 C1–C4):提示字跟著拿掉接回鈕改、底部鈕照示意尺寸、⚙️ 送出外框款、建議卡窄畫面欄名 64px
  { const css = read('apps/web/dist/ws.css');
    ok(ws.includes('先選要做什麼(或「接手舊席」),設定會自動帶出來') && !ws.includes('(或「接回」)'), 'reason: s1c_hint_old_word');
    ok(/\.adlg\.ap \.afoot>\.k,\.adlg\.ap \.afoot>\.go\{flex:none;min-height:40px;border-radius:9px;font-size:14px\}/.test(css) && /\.adlg\.ap \.afoot \.apsum\{flex:1;min-width:0\}/.test(css), 'reason: s1c_foot_buttons');
    ok(/\.adlg \.chin \.go\{background:var\(--mk-panel,var\(--panel2\)\);color:var\(--gold\);border:1px solid var\(--gold\)/.test(css) && /max-width:460px\)\{\.adlg \.chl\{grid-template-columns:64px/.test(css), 'reason: s1c_chat_style'); }
  // S1c r2:完全權限才補「每位各要驗證一次」;底部鈕 48 高字 15、窄畫面摘要自己一行
  { const css = read('apps/web/dist/ws.css');
    ok(ws.includes("(A.mode === 'dgrs' ? '<div class=\"apn apwarn\">完全權限的搭檔每位各要驗證一次,不是按一次就全開</div>' : '')"), 'reason: s1c_dgrs_mates_note');
    ok(/\.adlg\.ap \.afoot>\.k,\.adlg\.ap \.afoot>\.go\{min-height:48px;font-size:15px\}/.test(css) && /max-width:460px\)\{\.adlg\.ap \.afoot\{flex-wrap:wrap;row-gap:8px\}\.adlg\.ap \.afoot \.apsum\{flex:1 1 100%\}/.test(css), 'reason: s1c_foot_48'); }
  // 5. 模式三顆都畫(預覽區那顆變灰寫原因);卡片直排(名稱 / 說明 / 危險程度);下面對照表,選中那欄整欄亮、表頭可點
  ok(!ws.includes("${inPreview() ? '' : `<button type=\"button\" class=\"amd warn") && ws.includes("${canD && !inPreview() ? '' : 'off'}\" data-addm=\"dgrs\"") && ws.includes('預覽區不能開完全權限,到正式版才行'), 'reason: s1b_dgrs_hidden_in_preview');
  const cx = vm.createContext({ esc: (x) => String(x), AP_HOST_NAME: '管理主機' }); vm.runInContext((ws.match(/  const AP_PERMS = [^\n]*\n  const AP_LEVEL = [^\n]*\n/) || [''])[0] + (ws.match(/  const AP_NOTE = [^\n]*\n/) || [''])[0] + fnSrc('apCmp') + '\nthis.apCmp = apCmp;', cx);
  const cm = cx.apCmp({ mode: 'work' }, { work: true, dgrs: false, host: false }), nS = (cm.match(/class="[a-z]* ?s"/g) || []).length;
  // 四欄(管理主機第三)、選中那欄整欄亮(表頭 + 11 列 + 開的時候 = 13)、開不了的表頭只是字;格子小註、上標與 ¹–⁶ 註腳照示意
  ok(cm.includes('<button type="button" class="ch s" data-addm="work">沙盒開發</button>') && cm.includes('<b class="ch off">管理主機</b><b class="ch off">完全權限</b>') && !cm.includes('data-addm="dgrs"') && nS === 13 && cm.includes('<span>跑任何指令</span><i class="n">—</i><i class="n s">—</i><i class="n">—</i><i class="y">✓</i>'), 'reason: s1b_cmp_column ' + nS);
  ok(cm.includes('<i class="y s">✓<small>自己那份</small></i>') && cm.includes('<i class="y">✓<small>任何地方</small></i>') && cm.includes('<span>連主機</span><i class="p">另開⁴</i><i class="p s">另開⁴</i><i class="y">✓<small>你選的那幾台</small></i>') && cm.includes('<i class="y s">✓<small>🚧³</small></i>') && cm.includes('提案²') && /¹ 帶倉時也免[\s\S]*² 提案[\s\S]*³ 🚧[\s\S]*⁴ 管理主機[\s\S]*⁵ 沒有指紋[\s\S]*⁶ 連外網/.test(cm), 'reason: s1b_cmp_notes');
  ok(cx.apCmp({ mode: 'safe' }, { work: true, dgrs: true }).includes('data-addm="dgrs"'), 'reason: s1b_cmp_header_pick');
  const NET_W_WORK = (c) => c.NET_WORDS.enforced;
  { // 3e53b 05:5x:capabilities.net 每格 enforced / hint / off;頁面照欄位畫,沒給就照舊(🚧)
    const nx = vm.createContext({ esc: (x) => String(x), AP_HOST_NAME: '管理主機', S: { version: { capabilities: { net: { claude: { safe: 'off', work: 'enforced', dgrs: 'hint' } } } } } });
    vm.runInContext((ws.match(/  const AP_PERMS = [^\n]*\n  const AP_LEVEL = [^\n]*\n/) || [''])[0] + (ws.match(/  const AP_NOTE = [^\n]*\n/) || [''])[0] + (ws.match(/  const NET_WORDS = [^\n]*\n  const NET_CELL = [^\n]*\n/) || [''])[0] + (ws.match(/  const AGY_WEB = [^\n]*\n/) || [''])[0] + fnSrc('apNet') + fnSrc('apNetWords') + fnSrc('apNetWords0') + fnSrc('apCmp') + '\nthis.apCmp = apCmp; this.apNet = apNet; this.apNetWords = apNetWords; this.NET_WORDS = NET_WORDS; this.AGY_WEB = AGY_WEB;', nx);
    const pv = { id: 'claude', key: 'claude' }, c1 = nx.apCmp({ mode: 'dgrs' }, { work: true, dgrs: true, net: pv });
    ok(c1.includes('<span>自己連外網⁶</span><i class="n" title="不能上網">—</i><i class="y" title="能上網;沙盒夥伴連不到這台電腦上的本機服務">✓<small>擋本機</small></i>') && c1.includes('<i class="w s" title="能上網;網路規則只是提示,擋不住;連得到這台電腦上的本機服務與內網">✓<small>⚠️只是提示</small></i>'), 'reason: s1g_net_cells_follow_aibd');
    ok(nx.apNet(pv, 'host') === '' && nx.apNet({ id: 'grok', key: 'grok' }, 'safe') === '' && nx.apCmp({ mode: 'safe' }, { work: true }).includes('<i class="y s">✓<small>🚧⁷</small></i>'), 'reason: s1g_net_missing_keeps_wip');
    ok(nx.apNetWords(pv, 'work') === NET_W_WORK(nx) && (nx.S.version.capabilities.mode_net = { safe: { code: 'none', words: '這一位沒有任何工具,不能上網' } }, nx.apNetWords(pv, 'safe') === '這一位沒有任何工具,不能上網') && nx.apNetWords(pv, 'work') === NET_W_WORK(nx), 'reason: s1g_mode_net_words_first');
    { const sv = nx.S.version.capabilities.mode_net; nx.S.version.capabilities.mode_net = { safe: { code: 'none', words: '這一位沒有任何工具,不能上網' } }; // 3e53b agy N1:Antigravity 會上網搜尋
      const ag = { id: 'agy', key: 'agy' }, gs = nx.apNetWords(ag, 'safe'), other = nx.apNetWords({ id: 'grok', key: 'grok' }, 'safe');
      ok(gs === nx.AGY_WEB && !other.includes('Antigravity') && (nx.S.version.capabilities.mode_net = { safe: { code: 'x', words: '只能讀網頁' } }, nx.apNetWords(ag, 'safe') === '只能讀網頁;' + nx.AGY_WEB), 'reason: agy_web_search_words ' + gs);
      nx.S.version.capabilities.mode_net = {}; nx.S.version.capabilities.net = { agy: { safe: 'off' } }; ok(nx.apNetWords(ag, 'safe') === nx.AGY_WEB, 'reason: agy_web_replaces_off ' + nx.apNetWords(ag, 'safe'));
      nx.S.version.capabilities.mode_net = sv; }
    ok(ws.includes("<i>不碰檔案、不跑指令${apNetWords(pv, 'safe') ? ';' + esc(apNetWords(pv, 'safe')) : ''}</i>") && ws.includes("'只動自己的資料夾,不推送' + (apNetWords(pv, 'work') ? ") && ws.includes("'跟你本人一樣,每次開都要驗證' + (apNetWords(pv, 'dgrs') ? "), 'reason: s1g_net_on_mode_cards');
  }
  // ebab8 03:39:連外網照定案四種都能(✓),討論研究 / 沙盒開發那片還沒上 ⇒ ✓ + 🚧⁷ 與註腳,不寫成 —
  ok(cm.includes('<span>自己連外網⁶</span><i class="y">✓<small>🚧⁷</small></i><i class="y s">✓<small>🚧⁷</small></i><i class="n" title="否">—<small>⁸</small></i><i class="y">✓</i>') && cm.includes('⁸ 管理主機的席自己不能連外網;它在指派的主機上跑的指令,能不能連外,看那台主機自己的網路設定') && cm.includes('⁷ 🚧 這一版還沒有,沙盒連外網做好才有'), 'reason: s1b_cmp_net_wip');
  ok(/<div class="amds">\$\{mode\}<\/div>(\$\{winHost [^\n]*?: ''\})?(\$\{ptBlock\(A\)\})?\$\{apCmp\(A, \{ work: canW, dgrs: canD && !inPreview\(\), host: (false|[^}]*) \}\)\}/.test(ws), 'reason: s1b_cmp_not_shown'); // S3 模板、S2 的 Windows 一句夾在模式卡與對照表之間
  ok(/\.adlg \.amds\{display:grid;grid-template-columns:repeat\(3,minmax\(0,1fr\)\)/.test(css) && /\.adlg \.amd \.amh\{[^}]*white-space:nowrap/.test(css) && /\.adlg \.amd\{font:inherit;display:flex;flex-direction:column;/.test(css) && /\.adlg \.apcmp \.ch\.s\{color:var\(--gold\)/.test(css), 'reason: s1b_mode_css');
}

// §36 「等你驗證」卡(fpbatch 頁面稿 r2 第 ①;verify-card 示意 Andy 02:0x 回 ok;2e2cd ORDER-s1 補段):卡元件 + fingerAct 接卡 + 取消不重送
const fpcChecks = (async () => {
  const blk = 'const FP_MODE' + (ws.split('  const FP_MODE')[1] || '').split('  const REPO_WHY = {')[0];
  ok(blk.length > 3000, 'reason: fpc_block_missing');
  const nodes = {};
  const mk = () => ({ id: '', className: '', innerHTML: '', parentNode: null, dataset: {}, querySelector: () => null, remove() { delete nodes[this.id]; this.parentNode = null; }, addEventListener() {} });
  const body = { appendChild(x) { x.parentNode = body; nodes[x.id] = x; } };
  const doc = { body, getElementById: (id) => nodes[id] || null, querySelector: () => null, createElement: () => mk() };
  const calls = [];
  let state = 'pending';
  const ctx = vm.createContext({
    document: doc, Date, Math, Number, String, Array, JSON, Object, Error, Promise, crypto: globalThis.crypto, TextEncoder, Uint8Array,
    setTimeout: (f, ms) => (ms >= 1000 && ms < 3000 ? Promise.resolve().then(f) : 0), clearTimeout: () => {},
    esc: (x) => String(x).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c])),
    TH_EVID: '收據不算', S: {}, RG_CARD: [['duty', '職責'], ['redlines', '紅線'], ['knowledge', '知識域']], seatById: (id) => ({ seat_id: id }), seatShort: (x) => String(x.seat_id).replace(/^seat_/, ''), personas: () => [['p1', '頁面工程師']],
    act: async (type, b) => { calls.push([type, b]); return b.ticket ? { ok: true } : { __status: 202, ticket: 'ot_1', expires_at: new Date(Date.now() + 120000).toISOString() }; },
    get: async () => ({ state }), soft: (p) => p, REPO_WHY: {},
    ppCard: (rid) => (rid === 'pq9' ? { seat_id: 'seat_w', persona_name: '寫手', added: 3, removed: 1, diff12: 'abcdef012345' } : null),
    netCard: (rid) => (rid === 'r9' ? { seat_id: 'seat_n', dest_name: 'nas.lan', dest_ip: '192.168.1.20', dest_port: 445, choices: [{ id: 'hour1', words: '1 小時' }] } : null),
    PT_ITEMS: [['chat', '對話'], ['push', '推送']], ptWords: (it) => Object.keys(it || {}).filter((k) => it[k]).join('、'), ptItems: (o) => o || {}, ptOf: () => ({ name: '模板甲', base: 'work', items: { chat: true } }),
  });
  vm.runInContext((ws.match(/  const netAlwaysDays = [^\n]*\n  const netPersonaSeats = [^\n]*\n  const netAlwaysWords = [^\n]*\n  const netAlwaysWho = [^\n]*\n/) || [''])[0] + 'this.netAlwaysWords = netAlwaysWords;', ctx);
  vm.runInContext(blk + '\nthis.FPC = FPC; this.FP_WHAT = FP_WHAT; this.fpcOpen = fpcOpen; this.fpcDone = fpcDone; this.fpcHtml = fpcHtml; this.fingerAct = fingerAct; this.fpPairCode = fpPairCode;', ctx);
  // 字:表裡每一種都有動作句;權杖不上卡;aibd 給了 words / shown 就照它
  for (const [t, f] of Object.entries(ctx.FP_WHAT)) { const w = f({ name: 'n', path: '/p', mode: 'dgrs', seat_id: 'seat_a', repo: 'r', branch: 'web/x', title: 't', token: 'ghp_SECRET', provider: 'claude', old_code: 'abcde', why: 'y', every_min: 5, text: 'hi', persona_uid: 'p1' }, { plan: { head: '0123456789ab', branch: 'web/a' } }); ok(typeof w[0] === 'string' && w[0].length > 1 && Array.isArray(w[1]), 'reason: fpc_words ' + t); ok(!JSON.stringify(w).includes('ghp_SECRET'), 'reason: fpc_secret_on_card ' + t); }
  { ctx.S.hs = { list: [{ id: 'h9', name: 'site-ct' }] }; const w = ctx.FP_WHAT.managed_host_remove({ id: 'h9' }); ok(w[0] === '拿掉主機「site-ct」並收回鑰匙' && w[1].some(([k, v, up]) => k === '之後' && up === true && /正在跑的會被停掉/.test(v)), 'reason: fpc_host_remove_words'); ctx.S.hs = undefined; }
  { const w = ctx.FP_WHAT.site_first_register && ctx.FP_WHAT.site_first_register({ code: 's-abc123' }); ok(w && /測試站 s-abc123 的容器/.test(w[0]) && /不是宿主/.test(w[0]) && w[1].some(([k, v]) => k === '主機金鑰' && /SHA256/.test(v)), 'reason: fp_site_first_register_words'); } // 6770f IFACE-site-first §二
  ok(ctx.FP_WHAT.seat_open({ mode: 'dgrs', persona_uid: 'p1', repo: 'ez2-aib' })[1].some(([k, v, up]) => k === '權限' && up === true && /跟你本人一樣/.test(v)), 'reason: fpc_dgrs_not_marked_up');
  { const w = ctx.FP_WHAT.persona_propose_approve({ request_id: 'pq9', diff_sha: 'f'.repeat(64) }); ok(w[0] === '把提案寫回人格卡「寫手」' && w[1].some(([k, v, up]) => k === '改動' && v === '+3 −1 行' && up) && w[1].some(([k, v, up]) => k === '對照碼' && v === 'abcdef012345' && up), 'reason: pp_fp_card ' + JSON.stringify(w)); }
  { const w = ctx.FP_WHAT.net_card_answer({ request_id: 'r9', choice: 'hour1' }); ok(w[0] === '讓 ' + w[1][0][1] + ' 連 nas.lan' && w[1].some(([k, v, up]) => k === '目的地' && v === '192.168.1.20:445' && up) && w[1].some(([k, v, up]) => k === '開放' && v === '1 小時' && up), 'reason: net_fp_card_words ' + JSON.stringify(w)); }
  { ctx.S.seats = [{ seat_id: 's1', persona_uid: 'pw' }, { seat_id: 's2', persona_uid: 'pw' }, { seat_id: 's3', persona_uid: 'pw', state: 'archived' }, { seat_id: 's4', persona_uid: 'px' }]; ctx.netCard = (rid) => ({ seat_id: 'seat_n', persona_uid: 'pw', persona_name: '寫手', dest_ip: '192.168.1.20', dest_port: 445, choices: [{ id: 'always', words: '一直允許這個位址' }] });
    const w = ctx.FP_WHAT.net_card_answer({ request_id: 'r8', choice: 'always' }); ok(w[1].some(([k, v, up]) => k === '開放' && v === '一直允許這個位址(每 30 天再確認一次)' && up) && w[1].some(([k, v, up]) => k === '影響' && v === '綁人格「寫手」:現在 2 位,之後開的同人格也算;合併或封存這個人格就收回' && up), 'reason: net_fp_always_who ' + JSON.stringify(w));
    const w2 = ctx.FP_WHAT.net_card_answer({ request_id: 'r9', choice: 'hour1' }); ok(!w2[1].some(([k]) => k === '影響'), 'reason: net_fp_not_always_no_who');
    ok(ctx.netAlwaysWords({ id: 'always', words: '一直允許' }, { always_days: 7 }) === '一直允許(每 7 天再確認一次)' && ctx.netAlwaysWords({ id: 'always', words: '一直允許(30 天)' }, {}) === '一直允許(30 天)' && ctx.netAlwaysWords({ id: 'always', words: 'x' }, { always_days: 0 }) === 'x(每 30 天再確認一次)' && ctx.netAlwaysWords({ id: 'hour1', words: '1 小時' }, {}) === '1 小時', 'reason: net_always_words');
    ctx.S.seats = undefined; }
  { const w = ctx.FP_WHAT.merge_run({ plan_sha: 'x', plan: {} }, { window_sha12: 'abcdef012345' }); ok(w[1].some(([k, v, up]) => k === '對照碼' && v === 'abcdef012345' && up), 'reason: mg_fp_card_code ' + JSON.stringify(w)); ok(ctx.FP_WHAT.merge_undo({ batch_id: 'mb_9' })[1].some(([k, v]) => k === '批次' && v === 'mb_9'), 'reason: mg_fp_undo_card'); }
  { const r1 = ctx.FP_WHAT.seat_restart({ seat_id: 'seat_abcde' }), r2 = ctx.FP_WHAT.seat_model_set({ seat_id: 'seat_abcde', model: 'sonnet' }), r3 = ctx.FP_WHAT.seat_clear({ seat_id: 'seat_abcde', handoff_at: 'zz' }), r4 = ctx.FP_WHAT.seat_clear({ seat_id: 'seat_abcde' });
    ok(/^再啟動 @/.test(r1[0]) && r1[1].some(([k, , up]) => k === '夥伴' && up) && / 換成 sonnet$/.test(r2[0]) && r2[1].some(([k, v, up]) => k === '模型' && v === 'sonnet' && up) && /^清空 @/.test(r3[0]) && r3[1].some(([k, v]) => k === '交接單' && v === 'zz') && r4[1].some(([k, v]) => k === '交接單' && v === '(沒帶)'), 'reason: a11_cards ' + JSON.stringify([r1, r2, r3])); }
  // 08de5 A11:dgrs 席這四支都會 202 要指紋 ⇒ 頁面不准再用 act 直送
  ok(!/\bact\(['"]seat_(open|restart|clear|model_set)['"]/.test(ws) && ['seat_restart', 'seat_clear', 'seat_model_set'].every((t) => ws.includes("fingerAct('" + t + "'") || ws.includes('fingerAct("' + t + '"')), 'reason: a11_all_via_finger');
  { const o = ctx.fpcOpen('item_icon_approve', { kind: 'skill', id: 'pdf', sha256: 'f'.repeat(64) }, { shown: [{ k: '自帶圖示', v: 'ffffffff', up: true }], preview: 'PHN2Zz4=' }, Date.now() + 60000); const hh = ctx.fpcHtml(o);
    ok(o.what === '顯示Skill「pdf」的自帶圖示' && /ffffffff/.test(hh) && !/<img|PHN2Zz4=/.test(hh), 'reason: fpc_icon_title_or_picture_on_card ' + o.what); ctx.fpcDone(o, true); }
  ctx.fpcOpen('x', {}, { code: 'C0DE', words: 'aibd 的字', shown: [{ k: '倉', v: '/Users/a/<b>', up: true }] }, Date.now() + 60000);
  let h = ctx.fpcHtml(ctx.FPC.cur);
  ok(/等你驗證:aibd 的字/.test(h) && /\/Users\/a\/&lt;b&gt;/.test(h) && /class="up"/.test(h), 'reason: fpc_not_aibd_words_or_unescaped');
  ok(/系統視窗上的<b>對照碼<\/b>跟這張卡一樣才按;動作、對象以系統視窗為準/.test(h) && /沒有指紋就輸入電腦登入密碼。/.test(h) && !/Windows/.test(h.split('fph')[1] || '') && /data-fpcx="1">取消這次/.test(h) && /還有 60 秒|還有 59 秒/.test(h), 'reason: fpc_wait_words');
  ok(!/late|urg/.test(h.split('"')[1]), 'reason: fpc_late_too_early');
  { const w = ctx.FP_WHAT.managed_host_add({ from: 'trusted', name: 'test-a' }); ok(w[0] === '把測試機「test-a」交給夥伴管' && w[1].some(([k, v, up]) => k === '收據' && v === '收據不算' && up) && w[1].some(([k, v]) => k === '指紋' && v === '機器與金鑰指紋以系統視窗為準'), 'reason: fpc_test_host_card'); }
  { const w = ctx.FP_WHAT.managed_host_add({ from: 'manual', name: 'h1', hostname: '192.0.2.1', port: 22, user: 'u' }); ok(w[1].some(([k, v]) => k === '指紋' && v === '機器與金鑰指紋以系統視窗為準'), 'reason: fpc_manual_host_fp_line'); }
  { // f163c REVIEW-page2r8 L1:改人格卡看得到改誰、改了哪幾欄
    ctx.S.rg = { uid: 'p1', orig: { name: '頁面工程師', duty: 'a', redlines: 'b', knowledge: 'c' } };
    const w = ctx.FP_WHAT.persona_set({ persona_uid: 'p1', base_sha: 'x', duty: 'a2', knowledge: 'c2' });
    ok(w[0] === '修改人格「頁面工程師」' && w[1].some(([k, v, up]) => k === '人格' && v === '頁面工程師(p1)' && up) && w[1].some(([k, v]) => k === '改了' && v === '職責(原 1 字 → 2 字)、知識域(原 1 字 → 2 字)') && !w[1].some(([k, v]) => k === '新名稱' && v), 'reason: fpc_persona_set_who_what ' + JSON.stringify(w));
    ctx.S.rg = null; const w2 = ctx.FP_WHAT.persona_set({ uid: 'p1', name: 'n2', what: 'w' });
    ok(w2[1].some(([k, v]) => k === '人格' && v === '頁面工程師(p1)') && !w2[1].some(([k, v]) => k === '改了' && v), 'reason: fpc_persona_set_old_body');
  }
  lateChecks.push((async () => { // 08de5 S6:接回自動帶最新交接單 / 記憶包,只收這一席的檔名、不收路徑
    const fnSrc = (name) => { let a = ws.indexOf('  function ' + name + '('); if (a < 0) a = ws.indexOf('  async function ' + name + '('); const b = ws.indexOf('\n  }\n', a); return a >= 0 && b > a ? ws.slice(a, b + 4) : ''; };
    let has = true, reply = null; const sent = [];
    const hx = vm.createContext({ S: { add: null }, hasAct: (t) => (t === 'handoff_latest' ? has : false), act: async (t, b) => { sent.push([t, b]); if (reply instanceof Error) throw reply; return reply; }, render: () => {}, esc: (x) => String(x), tparts: () => ({ mo: '11', d: '23', h: '06', mi: '10' }) });
    vm.runInContext((ws.match(/  const HL_FILE = [^\n]*\n/) || [''])[0] + fnSrc('hlPick') + fnSrc('hlLoad') + fnSrc('hlNote') + '\nthis.hlLoad = hlLoad; this.hlNote = hlNote;', hx);
    const A = { from: 'a9136', ho: '~/.ez2-aib/pending/HANDOFF-a9136-', mp: '' }; hx.S.add = A;
    reply = { code: 'a9136', handoff: { file: 'HANDOFF-a9136-1123-0510.md', mtime: 1795400000 }, mempack: { file: 'MEMPACK-a9136-1123.md', mtime: 1795400100 } };
    await hx.hlLoad(A, 'a9136');
    ok(sent.length === 1 && sent[0][0] === 'handoff_latest' && JSON.stringify(sent[0][1]) === '{"code":"a9136"}' && A.ho === '~/.ez2-aib/pending/HANDOFF-a9136-1123-0510.md' && A.mp === '~/.ez2-aib/pending/MEMPACK-a9136-1123.md' && /最新交接單 <b>HANDOFF-a9136-1123-0510.md<\/b>\(11\/23 06:10\)/.test(hx.hlNote(A)), 'reason: s6_latest_filled ' + hx.hlNote(A));
    const B = { from: 'a9136', ho: '', mp: '' }; hx.S.add = B; reply = { handoff: { file: '../HANDOFF-a9136-x.md' }, mempack: { file: 'MEMPACK-b0000-1123.md' } };
    await hx.hlLoad(B, 'a9136');
    ok(B.ho === '' && B.mp === '' && /這一席沒有交接單/.test(hx.hlNote(B)), 'reason: s6_rejects_odd_names');
    const C = { from: 'a9136', ho: '/my/own.md' }; hx.S.add = C; reply = { handoff: { file: 'HANDOFF-a9136-1123.md' } };
    await hx.hlLoad(C, 'a9136'); ok(C.ho === '/my/own.md', 'reason: s6_keeps_typed_path');
    const E = { from: 'a9136', ho: '' }; hx.S.add = E; reply = { handoff: { file: 'HANDOFF-a9136-1123.md' } }; const pe = hx.hlLoad(E, 'a9136'); E.from = 'b1234'; await pe;
    ok(E.ho === '' && E.hl && E.hl.busy, 'reason: s6_late_reply_ignored');
    has = false; const D = { from: 'a9136' }; hx.S.add = D; sent.length = 0; await hx.hlLoad(D, 'a9136');
    ok(!sent.length && /這一版 AIB 還不能自動找最新那份/.test(hx.hlNote(D)), 'reason: s6_no_act_no_call');
    ok(ws.includes("render(); hlLoad(A, code); const i = document.querySelector('[data-addho]');") && ws.includes('${A.from ? hlNote(A) : \'\'}'), 'reason: s6_wired');
  })());
  ok(ctx.FP_WHAT.seat_tick_set({ seat_id: 'seat_a', every_min: 5, text: 'x'.repeat(81) })[1].some(([k, v]) => k === '送' && v === 'x'.repeat(80) + '…(共 81 字)') && ctx.FP_WHAT.seat_tick_set({ seat_id: 'seat_a', every_min: 5, text: 'x'.repeat(80) })[1].some(([k, v]) => k === '送' && v === 'x'.repeat(80)), 'reason: fpc_tick_text_clip_says_total');
  lateChecks.push((async () => {
    // 8b09a REVIEW-fpcard M1:對照碼跟 aibd owner_ok::pair_code 同一組向量(票 ot_1;4554 = sha256("ot_1") 前 4 碼,node crypto 另算核過)
    ok(require('crypto').createHash('sha256').update('ot_1').digest('hex').slice(0, 4).toUpperCase() === '4554' && await ctx.fpPairCode('ot_1') === '4554' && await ctx.fpPairCode('ot_2') === '5C9B', 'reason: fpc_pair_code_vector');
    const oc = ctx.fpcOpen('x', {}, { ticket: 'ot_1' }, Date.now() + 60000); await oc.codeDone;
    ok(/對照碼 <b data-fpcode>4554<\/b>/.test(ctx.fpcHtml(oc)), 'reason: fpc_card_shows_pair_code');
    const og = ctx.fpcOpen('x', {}, { ticket: 'ot_1', code: 'abcd' }, Date.now() + 60000);
    ok(og.code === 'ABCD' && !og.codeDone && /data-fpcode>ABCD</.test(ctx.fpcHtml(og)), 'reason: fpc_uses_aibd_code');
    const on = ctx.fpcOpen('x', {}, { words: 'w' }, Date.now() + 60000);
    ok(/data-fpcode>算不出來</.test(ctx.fpcHtml(on)) && !/對照碼<\/b>跟這張卡一樣才按/.test(ctx.fpcHtml(on)), 'reason: fpc_no_code_no_claim');
  })());
  ctx.FPC.cur.until = Date.now() + 25000; ok(/fpc  late /.test(ctx.fpcHtml(ctx.FPC.cur)), 'reason: fpc_no_late_at_30');
  ctx.FPC.cur.until = Date.now() + 8000; ok(/ late urg/.test(ctx.fpcHtml(ctx.FPC.cur)), 'reason: fpc_no_urg_at_10');
  const o = ctx.FPC.cur; ctx.fpcDone(o, true); h = ctx.fpcHtml(o); ok(/✓ 已驗證:/.test(h) && /fpc ok/.test(h) && !/取消這次/.test(h), 'reason: fpc_ok_state');
  o.st = ''; ctx.fpcDone(o, false, '時間到了'); h = ctx.fpcHtml(o); ok(/沒有執行:/.test(h) && /時間到了 = 不執行,什麼都沒改/.test(h) && /fpc no/.test(h), 'reason: fpc_no_state');
  // fingerAct:開卡、取消後不帶票重送、丟 finger_cancel、卡變紅
  calls.length = 0; state = 'pending';
  const p1 = ctx.fingerAct('seat_trust', { seat_id: 'seat_a' });
  for (let i = 0; i < 200 && !(ctx.FPC.cur && ctx.FPC.cur.what === '@a 設為受信任'); i++) await Promise.resolve();
  ok(ctx.FPC.cur && ctx.FPC.cur.what === '@a 設為受信任', 'reason: fpc_not_opened_by_fingerAct');
  ctx.FPC.cur.abort = true; state = 'denied'; // 沒有取消檢查的話會走到 denied,丟的就不是 finger_cancel
  let err = null; try { await p1; } catch (e) { err = e; }
  ok(err && err.code === 'finger_cancel' && calls.length === 1 && !calls.some(([, b]) => b.ticket), 'reason: fpc_cancel_still_resends ' + JSON.stringify(calls));
  ok(ctx.FPC.cur && ctx.FPC.cur.st === 'no' && ctx.FPC.cur.why === '你按了取消這次', 'reason: fpc_cancel_not_shown');
  // 核准:帶票重送一次、卡變綠
  calls.length = 0; state = 'approved';
  const r2 = await ctx.fingerAct('repo_push', { repo: 'r', branch: 'web/x' });
  ok(r2 && r2.ok && calls.length === 2 && calls[1][1].ticket === 'ot_1' && ctx.FPC.cur.st === 'ok', 'reason: fpc_approved_path');
  { // ebab8 10:27(Andy 截圖):帶票重送回 409 但 body done:true ⇒ 是做了;卡變綠寫後半原因,呼叫端拿到 body,不准寫「什麼都沒改」
    const a0 = ctx.act; calls.length = 0; state = 'approved';
    ctx.act = async (type, b) => { calls.push([type, b]); if (!b.ticket) return { __status: 202, ticket: 'ot_1', expires_at: new Date(Date.now() + 120000).toISOString() }; throw Object.assign(new Error('409'), { status: 409, reason: 'login_in_parent', body: { done: true, id: 'claude:x9', login_reason: 'login_in_parent' } }); };
    let r3 = null; try { r3 = await ctx.fingerAct('acct_add', { provider: 'claude', label: '家' }, undefined, undefined, (h) => '後半沒開始:' + h.login_reason); } catch (e) { r3 = { threw: String(e && e.reason) }; }
    const h3 = ctx.fpcHtml(ctx.FPC.cur);
    ok(r3 && r3.__partial === true && r3.done === true && r3.id === 'claude:x9' && r3.__status === 409 && ctx.FPC.cur.st === 'ok' && /已執行。後半沒開始:login_in_parent/.test(h3) && !/什麼都沒改/.test(h3), 'reason: fpc_done_in_409_said_nothing_changed ' + h3.slice(0, 200));
    ctx.act = async (type, b) => { calls.push([type, b]); if (!b.ticket) return { __status: 202, ticket: 'ot_1', expires_at: new Date(Date.now() + 120000).toISOString() }; throw Object.assign(new Error('409'), { status: 409, reason: 'name_taken', body: { reason: 'name_taken' } }); };
    let e4 = null; try { await ctx.fingerAct('acct_add', { provider: 'claude' }); } catch (e) { e4 = e; }
    ok(e4 && e4.reason === 'name_taken' && ctx.FPC.cur.st === 'no', 'reason: fpc_plain_409_not_error');
    ctx.act = a0;
  }
  // 舊的單行倒數全換成「看那張卡」
  ok(!/還有 ' \+ sec|還有 \$\{[\w.]+\.left \| 0\} 秒/.test(ws) && (ws.match(/FP_SEE/g) || []).length >= 14, 'reason: fpc_old_countdown_left');
  // 開管主機席的卡講明之後不逐條問(頁面自己的表、aibd 給 shown 兩種都有);別的模式沒有這句
  { const say = '之後它對這幾台下的指令不會再逐條問你', open = (mode, first) => { const o = ctx.fpcOpen('seat_open', { mode, provider: 'claude', persona_uid: 'p1', hosts: [] }, first || {}, Date.now() + 60000); return ctx.fpcHtml(o); };
    ok(open('host').includes('<span class="up">' + say + '</span>'), 'reason: fpc_host_open_not_told_no_ask');
    ok(open('host', { words: '開一位管理主機的夥伴', shown: [{ k: '品牌', v: 'claude' }] }).includes(say), 'reason: fpc_host_open_shown_not_told');
    for (const first of [{ words: '開席:它能在這 1 台跑任何指令,之後不會再逐條問你:h1', shown: [] }, { words: '開席', shown: [{ k: '可管的主機', v: '它能跑任何指令,之後不會再逐條問你' }] }]) ok(open('host', first).split('不會再逐條問你').length === 2, 'reason: fpc_host_no_ask_said_twice');
    ok(['safe', 'work', 'dgrs'].every((m) => !open(m).includes(say)), 'reason: fpc_no_ask_words_on_other_mode');
    ctx.FPC.cur = null; }
  ok(/\.fpcbox\{position:fixed;bottom:14px;left:50%;transform:translateX\(-50%\);width:min\(460px,calc\(100vw - 28px\)\)/.test(read('apps/web/dist/ws.css')) && !/\.fpcbox\{position:fixed;top:14px;right:14px/.test(read('apps/web/dist/ws.css')) && ws.includes('動作、對象以系統視窗為準。對照碼不一樣就按取消。') && !ws.includes('以系統框為準') && ws.includes('wEl.textContent ='), 'reason: fpcard_bottom_center_missing');
  ok(/\.fpcbox\{position:fixed/.test(read('apps/web/dist/ws.css')) && /prefers-reduced-motion:reduce\)\{\.fpc,\.fpc \.fpi\{animation:none\}/.test(read('apps/web/dist/ws.css')), 'reason: fpc_css');
})();

// §37 S3 權限模板(fc7f9 11-23,ebab8 ORDER-page2;SPEC §4 + DECISION §一-5;act 對 08de5 7a perm_template_list / _add / _set / _remove,7b perm_template_apply)
const ptChecks = (async () => {
  const blk = (ws.split('  // ---------- S3 權限模板')[1] || '').split('  function ptFocus()')[0];
  ok(blk.length > 6000, 'reason: pt_block_missing');
  const store = { acts: [], has: {}, reply: {}, renders: 0 };
  const S = { pt: { list: null, off: '', busy: false, msg: null, f: null, del: '', seat: '', seatMsg: null }, add: null };
  const ctx = vm.createContext({
    S, Array, Object, String, Number, JSON, Error, Promise, Math,
    esc: (x) => String(x).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c])),
    hasAct: (t) => (t in store.has ? store.has[t] : null), render: () => { store.renders++; }, isArch: () => false, idem: () => 'k2', errText: (e) => 'ERR:' + (e && e.message),
    FP_MODE: { safe: '討論研究', work: '沙盒開發', dgrs: '完全權限' }, FP_SEE: '等你驗證 · 看畫面上那張卡', REPO_WHY: { owner_check_not_approved: '指紋沒過' }, document: { querySelector: () => null }, ptFocus: () => {},
    act: async (type, b) => { store.acts.push([type, b]); const r = store.reply[type]; if (r instanceof Error) throw r; return typeof r === 'function' ? r(b) : r || {}; },
  });
  ctx.fingerAct = ctx.act;
  vm.runInContext('// x' + blk + '\nthis.F = { ptItems, ptWords, ptNeedFp, ptRaised, ptCheck, ptLoad, ptBlock, ptForm, ptSave, ptRemove, ptSeatBtn, ptSeatBox, ptApply, ptClick, ptNeWords, ptBlank, ptFine, PT_GIVES, PT_OFF, PT_NO_APPLY, PT_NO_OPEN, ptWhy, ptRes, ptLogLoad, ptLogHtml, ptRevoke };', ctx);
  const F = ctx.F;
  const aerr = (code, status) => Object.assign(new Error(code), { status: status || 400, code: '', body: { error: { code } } });
  // 11 項、鍵照 08de5 perm_tpl::ITEMS(順序也一樣)
  const rsItems = ['chat', 'code', 'own', 'cmd', 'persona', 'brain', 'any', 'anycmd', 'net', 'push', 'host'];
  ok(JSON.stringify(Object.keys(F.ptItems({}))) === JSON.stringify(rsItems), 'reason: pt_item_keys');
  ok(Object.values(F.ptItems({ chat: 1, code: true, own: 'yes' })).filter(Boolean).length === 1, 'reason: pt_items_only_true_counts');
  // 要驗證:完全權限、或資料夾外 / 任何指令 / 推送 / 連主機(SPEC §4)
  for (const k of ['any', 'anycmd', 'push', 'host']) ok(F.ptNeedFp('safe', { [k]: true }), 'reason: pt_fp_missing ' + k);
  ok(F.ptNeedFp('dgrs', {}) && !F.ptNeedFp('work', { chat: true, code: true, own: true, cmd: true, brain: true, net: true }), 'reason: pt_fp_base');
  // 改模板:每一項單獨從關變開都算調高;底往上、跨 host 軸也算;調低 / 改名不算
  const w0 = { base: 'work', items: F.ptItems({ chat: true }) };
  for (const k of rsItems.filter((k) => k !== 'chat')) ok(F.ptRaised(w0, { base: 'work', items: F.ptItems({ chat: true, [k]: true }) }), 'reason: pt_raise_missed ' + k);
  ok(F.ptRaised(w0, { base: 'dgrs', items: w0.items }) && F.ptRaised(w0, { base: 'host', items: w0.items }) && F.ptRaised({ base: 'host', items: w0.items }, { base: 'safe', items: w0.items }), 'reason: pt_raise_base');
  ok(!F.ptRaised(w0, { base: 'safe', items: F.ptItems({}) }) && !F.ptRaised(w0, { base: 'work', items: w0.items }), 'reason: pt_lower_counted_as_raise');
  // 名稱:空白、超過 20 字、四種模式(中英、大小寫)、重名都擋;改自己同名不擋
  const L = [{ tpl_uid: 'tpl_a', name: 'SEO 寫手', base: 'safe', rev: 1, items: { chat: true } }];
  ok(F.ptCheck({ name: '  ', base: 'safe' }, L) === '模板要有名稱', 'reason: pt_blank_name');
  ok(/最多 20/.test(F.ptCheck({ name: '一二三四五六七八九十一二三四五六七八九十一', base: 'safe' }, L)) && !F.ptCheck({ name: '一二三四五六七八九十一二三四五六七八九十', base: 'safe' }, L), 'reason: pt_name_length');
  for (const n of ['討論研究', '管理主機', 'DGRS', 'Work']) ok(/四種模式/.test(F.ptCheck({ name: n, base: 'safe' }, L)), 'reason: pt_reserved_name ' + n);
  ok(/重複/.test(F.ptCheck({ name: 'SEO 寫手', base: 'safe' }, L)) && !F.ptCheck({ uid: 'tpl_a', name: 'SEO 寫手', base: 'safe' }, L), 'reason: pt_dup_name');
  // 「把這組存成模板」照 aibd 今天給的帶(08de5 gives_now),不帶它做不到的
  ok(JSON.stringify(F.PT_GIVES) === JSON.stringify({ safe: ['chat'], work: ['chat', 'code', 'own', 'cmd', 'brain'], dgrs: ['chat', 'code', 'own', 'cmd', 'brain', 'any', 'anycmd', 'net', 'push'] }), 'reason: pt_gives_not_aibd');
  const bw = F.ptBlank('work', true); ok(bw.base === 'work' && F.ptWords(bw.items) === '對話、叫別席、寫程式、讀寫自己資料夾的檔、跑名單內的指令、更新第二大腦', 'reason: pt_save_this_set ' + F.ptWords(bw.items));
  ok(F.ptWords(F.ptBlank('dgrs', false).items) === '對話、叫別席', 'reason: pt_new_starts_small');
  // aibd 沒有(unknown_act_type)⇒ 寫「這一版還沒有」,不假裝
  store.reply.perm_template_list = aerr('unknown_act_type');
  await F.ptLoad();
  ok(S.pt.off === F.PT_OFF && /這一版 AIB 還沒有/.test(F.ptBlock({})) && !/data-ptnew/.test(F.ptBlock({})), 'reason: pt_off_not_said');
  store.has.perm_template_list = false; S.pt.off = ''; store.acts.length = 0;
  await F.ptLoad(); ok(S.pt.off === F.PT_OFF && store.acts.length === 0, 'reason: pt_off_by_version_acts');
  // 有 7a、沒有 7b:列得出、能增改刪;模板按鈕灰、寫「用模板開夥伴:這一版還沒有」
  delete store.has.perm_template_list; S.pt.off = '';
  store.reply.perm_template_list = { templates: [{ tpl_uid: 'tpl_a', name: 'SEO <寫手>', base: 'work', rev: 3, items: F.ptItems({ chat: true, own: true, net: true }), not_enforceable: ['net'] }, { bad: 1 }] };
  await F.ptLoad();
  ok(S.pt.list.length === 1 && !S.pt.off, 'reason: pt_list_read');
  let h = F.ptBlock({ tpl: '' });
  ok(/SEO &lt;寫手&gt;/.test(h) && !/SEO <寫手>/.test(h), 'reason: pt_name_unescaped');
  ok(/data-ptpick="tpl_a" disabled/.test(h) && h.includes(F.PT_NO_OPEN), 'reason: pt_pick_without_7b');
  ok(/這幾項這一版還沒有,用它開的夥伴實際拿不到:自己連外網/.test(h), 'reason: pt_not_enforceable_not_shown');
  ok(/data-ptnew="1">\+ 新增權限模板/.test(h) && !/data-ptsave/.test(ws) && /data-ptedit="tpl_a"/.test(h) && /data-ptdel="tpl_a"/.test(h), 'reason: pt_buttons');
  // 新增:送 name / base / 11 項;要驗證的走 fingerAct(同一條),成功重讀
  const mk = (sel) => ({ closest: (q) => (q === sel ? { dataset: { ptnew: '1', ptfine: '1', ptedit: 'tpl_a', ptdel: 'tpl_a', ptdelok: 'tpl_a', ptit: 'push', ptbase: 'dgrs', ptpick: 'tpl_a', ptsa: 'seat_x', ptap: 'tpl_a' } } : null) });
  // ebab8 03:20 第 4 條:逐項調整 = 對照表下面一條;打開照現在的模式帶出逐項(S3 表單),再按一次收起;表單只畫在那裡,不重複出現在模板區
  S.add = { mode: 'work', tpl: '' }; S.pt.f = null;
  ok(await F.ptClick(mk('[data-ptfine]')) && S.pt.f && S.pt.f.fine && S.pt.f.base === 'work' && S.pt.f.items.code === true, 'reason: pt_fine_open');
  { const fh = F.ptFine(S.add), bh = F.ptBlock(S.add); ok(/class="apfine open"/.test(fh) && /aria-expanded="true"/.test(fh) && fh.includes(F.ptForm()) && !bh.includes(F.ptForm()), 'reason: pt_fine_form_place'); }
  await F.ptClick(mk('[data-ptfine]')); ok(S.pt.f === null && !/class="apfine open"/.test(F.ptFine(S.add)), 'reason: pt_fine_close');
  ok(ws.includes('host: hsCan(pv) && !hsWinWait(), net: pv })}${ptFine(A)}'), 'reason: pt_fine_not_in_mode_row');
  S.add = { mode: 'safe', tpl: '' };
  ok(await F.ptClick(mk('[data-ptnew]')) && S.pt.f && S.pt.f.base === 'safe' && !S.pt.f.uid, 'reason: pt_new_form');
  S.pt.f.name = '討論研究'; store.acts.length = 0;
  await F.ptClick(mk('[data-ptok]')); ok(store.acts.length === 0 && S.pt.msg && S.pt.msg.bad, 'reason: pt_reserved_sent');
  S.pt.f.name = ' 推送手 '; await F.ptClick(mk('[data-ptit]'));
  ok(S.pt.f.items.push === true && /新增時要驗證/.test(F.ptForm()), 'reason: pt_toggle_or_fp_hint');
  store.reply.perm_template_add = { done: true, tpl_uid: 'tpl_b', rev: 1 }; store.acts.length = 0;
  await F.ptClick(mk('[data-ptok]'));
  const sent = store.acts.find(([t]) => t === 'perm_template_add');
  ok(sent && sent[1].name === '推送手' && sent[1].base === 'safe' && Object.keys(sent[1].items).length === 11 && sent[1].items.push === true && sent[1].items.chat === true && !('tpl_uid' in sent[1]), 'reason: pt_add_body ' + JSON.stringify(sent));
  ok(store.acts.some(([t]) => t === 'perm_template_list') && S.pt.f === null && /已新增模板「推送手」/.test(S.pt.msg.text), 'reason: pt_add_reload');
  // 沒存成(aibd 沒回 done)不說已存
  store.reply.perm_template_add = { __status: 200 }; await F.ptClick(mk('[data-ptnew]')); S.pt.f.name = '乙'; await F.ptClick(mk('[data-ptok]'));
  ok(S.pt.msg.bad && /沒有新增/.test(S.pt.msg.text) && S.pt.f, 'reason: pt_add_claims_without_done');
  // 改:帶 tpl_uid + rev;rev 對不上 ⇒ 重讀、寫白話
  await F.ptClick(mk('[data-ptedit]'));
  ok(S.pt.f.uid === 'tpl_a' && S.pt.f.rev === 3 && S.pt.f.was && /只有調低或改名/.test(F.ptForm()), 'reason: pt_edit_form');
  await F.ptClick(mk('[data-ptit]')); ok(/這次有調高/.test(F.ptForm()) && /已經用它開好的夥伴不會跟著變/.test(F.ptForm()), 'reason: pt_edit_raise_hint');
  store.reply.perm_template_set = aerr('template_changed', 409); store.acts.length = 0;
  await F.ptClick(mk('[data-ptok]'));
  const st = store.acts.find(([t]) => t === 'perm_template_set');
  ok(st && st[1].tpl_uid === 'tpl_a' && st[1].rev === 3 && st[1].items.push === true, 'reason: pt_set_body');
  ok(store.acts.some(([t]) => t === 'perm_template_list') && /剛被改過/.test(S.pt.msg.text) && S.pt.f === null, 'reason: pt_changed_reload');
  // 刪:先問、帶 rev;選著的模板一起清掉
  S.add.tpl = 'tpl_a'; await F.ptClick(mk('[data-ptdel]')); ok(/刪掉模板「SEO &lt;寫手&gt;」\?用它開好的夥伴權限不變/.test(F.ptBlock(S.add)), 'reason: pt_delete_confirm');
  store.reply.perm_template_remove = { done: true }; store.acts.length = 0;
  await F.ptClick(mk('[data-ptdelok]'));
  ok(store.acts[0][0] === 'perm_template_remove' && store.acts[0][1].tpl_uid === 'tpl_a' && store.acts[0][1].rev === 3 && S.add.tpl === '' && /已刪模板/.test(S.pt.msg.text), 'reason: pt_remove');
  // 有 7b:模板能選、選了底跟著換;夥伴列能套,結果只說「再啟動之後才生效」
  store.has.perm_template_apply = true;
  ok(!/data-ptpick="tpl_a" disabled/.test(F.ptBlock(S.add)), 'reason: pt_pick_with_7b');
  await F.ptClick(mk('[data-ptpick]')); ok(S.add.tpl === 'tpl_a' && S.add.mode === 'work', 'reason: pt_pick_sets_base');
  ok(/data-ptsa="seat_x"/.test(F.ptSeatBtn({ seat_id: 'seat_x' })), 'reason: pt_seat_btn');
  await F.ptClick(mk('[data-ptsa]')); ok(S.pt.seat === 'seat_x' && /data-ptap="tpl_a"/.test(F.ptSeatBox({ seat_id: 'seat_x' })) && /再啟動這一位之後才生效/.test(F.ptSeatBox({ seat_id: 'seat_x' })), 'reason: pt_seat_box');
  store.reply.perm_template_apply = { done: true, not_enforceable: ['net'] }; store.acts.length = 0;
  await F.ptClick(mk('[data-ptap]'));
  const ap = store.acts.find(([t]) => t === 'perm_template_apply');
  ok(ap && ap[1].seat_id === 'seat_x' && ap[1].tpl_uid === 'tpl_a' && ap[1].rev === 3 && Object.keys(ap[1]).length === 3, 'reason: pt_apply_body');
  ok(/已套用「SEO <寫手>」:再啟動這一位之後才生效;這幾項這一版還沒有/.test(S.pt.seatMsg.text) && !/已調低|立刻生效/.test(blk), 'reason: pt_apply_says_now');
  // 08de5 11-23 02:56:not_enforceable 是 [{item, platform, words}];調高驗證後回 pending_restart
  ok(F.ptNeWords([{ item: 'net', platform: 'windows', words: 'x' }, { item: 'base:host' }]) === '這幾項這一版還沒有,用它開的夥伴實際拿不到:自己連外網(windows)、連主機的模式' && F.ptNeWords(['push']) === '這幾項這一版還沒有,用它開的夥伴實際拿不到:推送 / 開 PR', 'reason: pt_ne_object_shape');
  store.reply.perm_template_apply = { pending_restart: true }; await F.ptApply('seat_x', 'tpl_a');
  ok(/已套用「SEO <寫手>」:驗證過了;再啟動這一位之後才生效/.test(S.pt.seatMsg.text), 'reason: pt_pending_restart_words');
  store.reply.perm_template_apply = { restarting: true }; await F.ptApply('seat_x', 'tpl_a');
  ok(/AIB 正在再啟動這一位,啟動完才生效/.test(S.pt.seatMsg.text), 'reason: pt_restarting_words');
  // 沒有 7b ⇒ 夥伴列只寫「這一版還沒有」、不送
  store.has.perm_template_apply = false; store.acts.length = 0;
  ok(F.ptSeatBox({ seat_id: 'seat_x' }).includes(F.PT_NO_APPLY) && !/data-ptap/.test(F.ptSeatBox({ seat_id: 'seat_x' })), 'reason: pt_apply_without_7b');
  await F.ptApply('seat_x', 'tpl_a'); ok(store.acts.length === 0 && S.pt.seatMsg.bad, 'reason: pt_apply_sent_without_7b');
  // 接線:模式列放模板塊、選模式清模板、開對話框讀模板、開夥伴帶 tpl_uid + rev、夥伴列兩個掛點、驗證卡字
  ok(/<div class="amds">\$\{mode\}<\/div>(?:\$\{winHost [^\n]*?: ''\})?\$\{ptBlock\(A\)\}\$\{apCmp\(A, /.test(ws), 'reason: pt_not_in_mode_row');
  ok(/S\.add\.mode = am\.dataset\.addm; S\.add\.tpl = '';/.test(ws), 'reason: pt_mode_keeps_tpl');
  ok(/loadRegistry\(\);\n      if \(!S\.pt\.off\) ptLoad\(\);/.test(ws), 'reason: pt_not_loaded_on_open');
  ok(/if \(T\) \{ body\.tpl_uid = T\.tpl_uid; body\.rev = T\.rev; body\.mode = T\.base; \}/.test(ws) && ws.includes("const r = await fingerAct('seat_open', body, (t, sec) => {"), 'reason: pt_open_body');
  ok(/\$\{trustHtml\(s\)\}\$\{ptSeatBtn\(s\)\}/.test(ws) && /\$\{hoBox\(s\)\}\$\{ptSeatBox\(s\)\}/.test(ws), 'reason: pt_seat_hooks');
  ok(/perm_template_add: \(b\) =>/.test(ws) && /perm_template_apply: \(b\) =>/.test(ws) && /\['生效', '再啟動這一位之後'\]/.test(ws), 'reason: pt_card_words');
  // ebab8 14:38 / 08de5 win4(f5dbc6c24b):頁面卡跟系統窗同順序 —— aibd 的固定字(底、品牌、人格編號、頭碼)在前,AI 寫得到的名字在後、截 8 字;標題不放名字
  {
    const fpEntry = (k) => { const a = ws.indexOf('    ' + k + ': ('); if (a < 0) return ''; const m = /\n    (\/\/|[a-z_0-9]+: \(|\};)|\n  \};/.exec(ws.slice(a + 5)); return ws.slice(a + 4 + k.length + 2, m ? a + 5 + m.index : a).replace(/,\s*$/, ''); };
    const cutSrc = (ws.match(/  const FP_NAME_SHOWN = 8;\n  const fpCut = [^\n]+/) || [''])[0];
    const long = '寫稿寫稿寫稿寫稿寫稿寫稿 底 dgrs · 權限模板';
    const tpl = { tpl_uid: 'tpl_a', rev: 5, base: 'work', name: long, items: { push: true } };
    const box = vm.createContext({ FP_MODE: { safe: '討論研究', work: '沙盒開發', dgrs: '完全權限' }, ptWords: () => '推送', ptItems: (x) => x || {}, ptOf: (u) => (u === 'tpl_a' ? tpl : null), PT_ITEMS: [['push', '推送']], fpAt: (id) => '@' + String(id).slice(-5), personas: () => [['pu_1', long]], S: { hs: { list: [] }, pt: { log: { seat_1: { items: [{ log_id: 7, from: { tpl_uid: 'tpl_a', rev: 3, base: 'work', items: { push: true } } }, { log_id: 8, from: { tpl_uid: 'mode.safe', rev: 1, base: 'safe', items: {} } }, { log_id: 9, from: { tpl_uid: 'tpl_gone', rev: 2, base: 'work', items: {} } }] } } }, sbOk: { repo: 'aib', branch: 'web/fc7f9-1125-1', head: '0123456789abcdef0123' } } });
    vm.runInContext(cutSrc + '\nthis.fpCut = fpCut;', box);
    const W = (k, b) => { const src = fpEntry(k); return src ? vm.runInContext('(' + src + ')', box)(b) : null; };
    const cut8 = '寫稿寫稿寫稿寫稿…';
    const keys = (w) => (w ? w[1].map((r) => r[0]) : []);
    const add = W('perm_template_add', { name: long, base: 'dgrs', items: {} });
    ok(!!add && !add[0].includes('寫稿') && keys(add)[0] === '底' && keys(add)[1] === '權限模板' && add[1][1][1] === cut8, 'reason: win4_tpl_add_base_first_name_cut ' + JSON.stringify(add));
    const set = W('perm_template_set', { tpl_uid: 'tpl_a', name: long, base: 'work', items: {} });
    ok(!!set && !set[0].includes('寫稿') && keys(set)[0] === '底' && keys(set)[1] === '權限模板' && set[1][1][1] === cut8, 'reason: win4_tpl_set_base_first_name_cut ' + JSON.stringify(set));
    const ap = W('perm_template_apply', { seat_id: 'seat_1', tpl_uid: 'tpl_a' });
    ok(!!ap && !ap[0].includes('寫稿') && keys(ap).indexOf('底') >= 0 && keys(ap).indexOf('底') < keys(ap).indexOf('模板') && ap[1][keys(ap).indexOf('模板')][1] === cut8, 'reason: win4_tpl_apply_base_first_name_cut ' + JSON.stringify(ap));
    const so = W('seat_open', { provider: 'claude', mode: 'dgrs', persona_uid: 'pu_1' });
    ok(!!so && keys(so).slice(0, 4).join() === '品牌,人格,權限,人格名' && so[1][0][1] === 'claude' && so[1][1][1] === 'pu_1' && so[1][3][1] === cut8 && /不帶倉/.test(so[1][2][1]), 'reason: win4_seat_open_fixed_first_name_cut ' + JSON.stringify(so));
    const so2 = W('seat_open', { provider: 'claude', mode: 'work', persona_uid: 'pu_1', tpl_uid: 'tpl_a' });
    const tr = so2 ? (so2[1].find((r) => r[0] === '權限模板') || [])[1] : '';
    ok(String(tr).indexOf('底 沙盒開發 · 模板 ' + cut8) === 0, 'reason: win4_seat_open_template_base_first ' + tr);
    const rv = W('seat_perm_revoke', { seat_id: 'seat_1', log_id: 7 }), rvN = (w) => (w ? (w[1].find((r) => r[0] === '模板') || [])[1] : '');
    ok(!!rv && keys(rv).indexOf('收回到 · 底') >= 0 && keys(rv).indexOf('收回到 · 底') < keys(rv).indexOf('模板') && rvN(rv) === '(已改到 rev 5,收回到 rev 3)' + cut8 && rv[1][keys(rv).indexOf('收回到 · 底')][1] === '沙盒開發', 'reason: win4_revoke_card_warning_then_cut_name ' + JSON.stringify(rv));
    ok(rvN(W('seat_perm_revoke', { seat_id: 'seat_1', log_id: 8 })) === 'safe 模式本身,沒有用模板' && rvN(W('seat_perm_revoke', { seat_id: 'seat_1', log_id: 9 })) === '已刪的模板 · 當時 rev 2', 'reason: win4_revoke_card_mode_and_gone');
    const rp = W('repo_push', { repo: 'aib', branch: 'web/fc7f9-1125-1' });
    ok(!!rp && keys(rp).join() === '頭碼,倉,分支,範圍' && rp[1][0][1] === '0123456789ab' && rp[1][2][1] === 'web/fc7f9-1125-1', 'reason: win4_push_card_head_first ' + JSON.stringify(rp));
    // ebab8 11-29 06:54 精簡版:頭對不上(別的倉 / 別的分支 / 沒送回過)就不列頭碼,不放沒有值的列
    const rp2 = W('repo_push', { repo: 'aib', branch: 'web/fc7f9-1125-2' });
    ok(!!rp2 && keys(rp2).join() === '倉,分支,範圍' && !JSON.stringify(rp2).includes('以系統窗為準') && !JSON.stringify(rp2).includes('AIB 會列'), 'reason: win4_push_card_no_empty_rows ' + JSON.stringify(rp2));
  }
  // IFACE-page2 r2 A(08de5 04:09):錯碼的字、套用回應三種 + 重開不成的原因、權限紀錄與收回(只在 version.acts 有才讀 / 才放收回鈕)
  { const ae = (code, extra) => Object.assign(new Error(code), { status: 409, code: '', body: { error: Object.assign({ code }, extra || {}) } });
    ok(F.ptWhy(ae('template_more_than_given', { message: '這一版關不掉:推送 / 開 PR' })) === '這一版關不掉:推送 / 開 PR' && F.ptWhy(ae('template_more_than_given')) === '模板關了這一版還關不掉的項目' && /換底模式請開一位新的/.test(F.ptWhy(ae('template_base_differs'))) && F.ptWhy(ae('revoked_already')) === '這一筆已經收回了' && /開席那一筆不能收回/.test(F.ptWhy(ae('nothing_to_revoke'))), 'reason: pt_r2_errors');
    ok(F.ptRes({ seat_id: 's', unchanged: true }) === '沒有變(權限跟現在一樣)' && F.ptRes({ restarting: true, session_id: 'x' }) === 'AIB 正在再啟動這一位,啟動完才生效' && F.ptRes({ pending_restart: true, restart_failed: true }) === '驗證過了;再啟動這一位之後才生效(再啟動沒成功,請按「再啟動」)' && F.ptRes({ done: true }) === '', 'reason: pt_r2_result_words');
    S.pt.seat = 'seat_a'; S.pt.log = {}; delete store.has.seat_perm_log;
    ok(/權限紀錄與收回:這一版 AIB 還沒有/.test(F.ptLogHtml('seat_a')), 'reason: pt_log_not_gated');
    store.has.seat_perm_log = true; store.has.seat_perm_revoke = true; store.acts.length = 0;
    store.reply.seat_perm_log = { now: { tpl_uid: null, base: 'work' }, pending: null, log: [{ log_id: 7, action: 'lower', at: '2026-11-23T04:10:00Z', by: 'page', from: { base: 'dgrs' }, to: { base: 'work' }, revoked_at: null }, { log_id: 6, action: 'open', at: '2026-11-23T03:00:00Z', from: null, to: { base: 'dgrs' } }, { log_id: 5, action: 'raise_pending', at: 'x', from: { base: 'safe' }, to: { base: 'dgrs' }, revoked_at: '2026' }] };
    await F.ptLogLoad('seat_a'); const lh = F.ptLogHtml('seat_a');
    ok(store.acts[0][0] === 'seat_perm_log' && store.acts[0][1].seat_id === 'seat_a' && lh.includes('現在:沙盒開發') && lh.includes('data-ptrv="7"') && !lh.includes('data-ptrv="6"') && !lh.includes('data-ptrv="5"') && lh.includes('已收回') && lh.includes('完全權限 → 沙盒開發'), 'reason: pt_log_rows');
    store.acts.length = 0; store.reply.seat_perm_revoke = { seat_id: 'seat_a', restarting: true, session_id: 'z', not_enforceable: [] };
    await F.ptRevoke('seat_a', '7');
    ok(store.acts[0][0] === 'seat_perm_revoke' && JSON.stringify(store.acts[0][1]) === '{"seat_id":"seat_a","log_id":7}' && S.pt.seatMsg.text === '已收回:AIB 正在再啟動這一位,啟動完才生效' && store.acts[1][0] === 'seat_perm_log', 'reason: pt_revoke_sent');
    store.reply.seat_perm_revoke = {}; await F.ptRevoke('seat_a', '7'); ok(S.pt.seatMsg.bad && /沒有收回:AIB 沒有回結果/.test(S.pt.seatMsg.text), 'reason: pt_revoke_claims_without_result');
    store.reply.seat_perm_revoke = ae('revoked_already'); await F.ptRevoke('seat_a', '7'); ok(S.pt.seatMsg.bad && S.pt.seatMsg.text === '沒有收回:這一筆已經收回了', 'reason: pt_revoke_error');
    S.pt.seat = ''; }
  ok(ws.includes("if (T && body.repo) { A.busy = false; A.msg = PT_WHY.template; A.err = true; return render(); }") && ws.includes("if (hasAct('seat_perm_log') === true) await ptLogLoad(seatId);"), 'reason: pt_tpl_with_repo_sent');
  ok(/\.adlg \.ptsw\[aria-checked="true"\]/.test(read('apps/web/dist/ws.css')) && /\.ptseat\{/.test(read('apps/web/dist/ws.css')), 'reason: pt_css');
})();

// §38 S4 人格 / 第二大腦 / 角色 改、封存、還原(fc7f9 11-23,ebab8 ORDER-page2 第 2 項;SPEC §5;act 等 08de5 §1,名字只在 RG_ACTS)
const rgChecks = (async () => {
  const blk = (ws.split('  // ---------- S4 人格 / 第二大腦 / 角色')[1] || '').split("  const ICO_SAFE = '<svg")[0];
  ok(blk.length > 5000, 'reason: rg_block_missing');
  // act 名只從 RG_ACTS 出來;aibd 還沒有的一律要經 rgHas 才送(第 3 段抓不到變數名,這裡補)
  const names = [...(blk.split('const RG_ACTS = {')[1] || '').split('\n  };')[0].matchAll(/'([a-z_]+)'/g)].map((m) => m[1]);
  ok(names.length === 9, 'reason: rg_acts_table ' + names.length);
  // 不看 aibd 有沒有這個 act:三道 rgHas 一直要在(第三批把 act 合進 aibd 後,原本的條件永遠不成立,刀 PGRG2 咬不到)
  for (const t of names) ok(/if \(!rgHas\(R\.kind, 'set'\)\)/.test(blk) && /if \(!rgHas\(R\.kind, 'archive'\)\)/.test(blk) && /undo: rgHas\(R\.kind, 'restore'\)/.test(blk), 'reason: rg_act_sent_ungated ' + t);
  ok(!/(?:act|fingerAct)\('(persona|brain|role)_(set|archive|restore)'/.test(ws), 'reason: rg_act_name_outside_table');
  const store = { acts: [], has: {}, reply: {} };
  const S = { rg: null, rgMsg: null, rgMsgKind: '', add: { persona: 'p1', brain: 'b1', role: 'rol_x' }, seats: [{ seat_id: 'seat_aaaaa', persona_uid: 'p2' }], sessions: [{ seat_id: 'seat_aaaaa', state: 'running' }], personaList: [['p1', '寫手<甲>'], ['p2', '審查乙']], reg: { brains: [{ uid: 'b1', name: '大腦一', sug: ['p1', 'p3'] }], roles: [{ uid: 'author', name: '作者', builtin: true }, { uid: 'rol_x', name: '排版', what: '排', builtin: false }] } };
  const ctx = vm.createContext({
    S, Array, Object, String, Number, JSON, Error, Promise,
    esc: (x) => String(x).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c])),
    hasAct: (t) => (t in store.has ? store.has[t] : null), render: () => {}, isArch: () => false, seatShort: (x) => x.seat_id.replace(/^seat_/, ''), errText: (e) => 'ERR', REPO_WHY: {},
    personas: () => S.personaList, roleList: () => S.reg.roles, REG_KIND: { role: ['角色', 'role_add', 20, 80], persona: ['人格', 'persona_add', 40, 500], brain: ['第二大腦', 'brain_add', 40, 500] }, document: { querySelector: () => null },
    act: async (type, b) => { store.acts.push([type, b]); const r = store.reply[type]; if (r instanceof Error) throw r; return r || {}; },
  });
  ctx.fingerAct = ctx.act;
  ctx.thWant = () => true; ctx.thX = () => ({ title: '測試機', loading: '讀取中…', tap: '點一下開', given: '已交給夥伴管', give: '交給夥伴管', cantGive: '這台不能交', evid: '交給夥伴的測試機,上面的收據在那段時間不能當證據', testNo: '測試機還不能交給夥伴管:這一版 AIB 還沒有;要管就先在「伺服器」加一台主機' }); ctx.thW = () => ({ none: '開發用的功能,按了才讀這台的 ssh 設定', open: '從這台的 ssh 設定加' });
  vm.runInContext('// x' + blk + '\nthis.F = { rgWrap, rgBox, rgClick, rgNote, rgHas, RG_ACTS };', ctx);
  const F = ctx.F;
  const mk = (sel, ds) => ({ closest: (q) => (q === sel ? { dataset: ds || {} } : null) });
  // 旁邊 ✎ / 🗑;內建角色 🔒、點不開
  let h = F.rgWrap('persona', 'p1', '<button class="apr">x</button>');
  ok(/data-rgedit="persona:p1"/.test(h) && /data-rgdel="persona:p1"/.test(h), 'reason: rg_buttons');
  h = F.rgWrap('role', 'author', '<b>作者</b>', true); ok(/🔒/.test(h) && !/data-rgedit/.test(h), 'reason: rg_builtin_not_locked');
  await F.rgClick(mk('[data-rgedit]', { rgedit: 'role:author' })); ok(S.rg === null, 'reason: rg_builtin_opens');
  // 沒有 §1 ⇒ 表單看得到,存的時候寫「這一版還沒有」、不送
  await F.rgClick(mk('[data-rgedit]', { rgedit: 'persona:p1' }));
  ok(S.rg && S.rg.op === 'edit' && S.rg.name === '寫手<甲>', 'reason: rg_edit_opens');
  h = F.rgBox('persona', 'p1'); ok(/改人格/.test(h) && /value="寫手&lt;甲&gt;"/.test(h) && /這一版 AIB 還沒有/.test(h) && h.includes('data-rgf="duty"') && h.includes('data-rgf="knowledge"') && /職責 \/ 紅線 \/ 知識域:這一版 AIB 還沒有/.test(h), 'reason: rg_edit_form');
  S.rg.name = '寫手丙'; await F.rgClick(mk('[data-rgok]'));
  ok(store.acts.length === 0 && S.rg.msg && S.rg.msg.bad && /改人格:這一版 AIB 還沒有/.test(S.rg.msg.text), 'reason: rg_sent_without_act');
  // 有 §1:送 uid / name / what;aibd 回 done 才改清單
  store.has.persona_set = true; store.reply.persona_set = {};
  await F.rgClick(mk('[data-rgok]')); ok(S.rg && S.rg.msg.bad && S.personaList[0][1] === '寫手<甲>', 'reason: rg_claims_without_done');
  store.reply.persona_set = { done: true }; store.acts.length = 0;
  await F.rgClick(mk('[data-rgok]'));
  ok(store.acts[0][0] === 'persona_set' && store.acts[0][1].uid === 'p1' && store.acts[0][1].name === '寫手丙' && 'what' in store.acts[0][1], 'reason: rg_set_body');
  ok(S.rg === null && S.personaList[0][1] === '寫手丙' && /已改人格「寫手丙」/.test(F.rgNote('persona')) && F.rgNote('brain') === '', 'reason: rg_set_after');
  // S1d(08de5 04:49):有 persona_read ⇒ 開表單先讀卡預填三欄 + base_sha;存送 {persona_uid, base_sha, name, duty, redlines, knowledge};# / --- 開頭的行不送;persona_changed 重讀
  { store.has.persona_read = true; store.has.persona_set = true; store.acts.length = 0; S.rg = null;
    store.reply.persona_read = { name: '寫手丙', duty: '寫稿', redlines: '- 不推送', knowledge: 'SEO', base_sha: 'sha1' };
    await F.rgClick(mk('[data-rgedit]', { rgedit: 'persona:p1' }));
    ok(store.acts.length > 0 && store.acts[0][0] === 'persona_read' && store.acts[0][1].persona_uid === 'p1' && S.rg.sha === 'sha1' && S.rg.duty === '寫稿' && S.rg.redlines === '- 不推送' && S.rg.orig && S.rg.orig.duty === '寫稿' && S.rg.orig.redlines === '- 不推送', 'reason: rg_card_prefill');
    h = F.rgBox('persona', 'p1'); ok(/>寫稿<\/textarea>/.test(h) && !/rgta"[^>]*disabled/.test(h) && !/這一版 AIB 還沒有,先只改名稱/.test(h) && !h.includes('data-rgf="what"'), 'reason: rg_card_form_on');
    ok(/\.adlg \.apl:has\(\.rgw\.open\)\{max-height:none\}/.test(read('apps/web/dist/ws.css')), 'reason: s1e_form_clipped');
    store.acts.length = 0; S.rg.knowledge = '# 標題'; await F.rgClick(mk('[data-rgok]'));
    ok(store.acts.length === 0 && !!S.rg.msg && /知識域:不能有 # 或 --- 開頭的行/.test(S.rg.msg.text), 'reason: rg_card_hash_line_sent');
    // 08de5 A1:人格名稱藏起來、沒改不送;f163c REVIEW-a1 L2:要指紋之前先看差異
    S.rg.knowledge = 'SEO'; S.rg.msg = null; await F.rgClick(mk('[data-rgok]'));
    ok(store.acts.length === 0 && S.rg.msg && S.rg.msg.text === '沒有改動,不用送', 'reason: a1_no_change_not_sent');
    ok(ws.includes("S.rg[e.target.dataset.rgf] = e.target.value; if (S.rg.review) { S.rg.review = false; const d = document.querySelector('.rgdiff'); if (d) d.remove(); } return; }"), 'reason: a1_edit_after_review_resets');
    h = F.rgBox('persona', 'p1'); ok(h.includes('名稱 <b>寫手丙</b>:這版 AIB 還不能改人格名稱') && /<input class="apq" hidden data-rgf="name"/.test(h), 'reason: a1_name_hidden');
    S.rg.knowledge = 'SEO\n- GEO\u200b'; await F.rgClick(mk('[data-rgok]'));
    ok(store.acts.length === 0 && !S.rg.review && !!S.rg.msg && S.rg.msg.text === '知識域:有看不見的零寬或方向字元,請刪掉再存' && ws.includes("section_hidden_char: '段落裡有看不見的零寬或方向字元"), 'reason: a1_hidden_char_blocked');
    store.acts.length = 0; S.rg.msg = null; S.rg.knowledge = 'SEO\u00ad'; await F.rgClick(mk('[data-rgok]')); ok(store.acts.length === 0 && !S.rg.review && !!S.rg.msg && /有看不見的零寬或方向字元/.test(S.rg.msg.text), 'reason: a1_soft_hyphen_blocked_like_aibd');
    S.rg.msg = null; S.rg.knowledge = 'SEO\u3000GEO\n- 兩欄\t對齊'; await F.rgClick(mk('[data-rgok]')); ok(!!S.rg && S.rg.review === true && !(S.rg.msg && /看不見/.test(S.rg.msg.text)), 'reason: a1_ideographic_space_allowed_like_aibd');
    ok(ws.includes('  const AIB_UNSEEN = String.raw`[\\p{Cc}\\p{Cf}\\p{Zl}\\p{Zp}\\p{Co}\\p{Cn}\\p{Cs}\\u034f\\u115f\\u1160\\u17b4\\u17b5\\u180b-\\u180f\\u2800\\u3164\\ufe00-\\ufe0f\\uffa0\\u{e0100}-\\u{e01ef}]|(?! )\\p{Zs}`;') && (ws.match(/new RegExp\(AIB_UNSEEN, /g) || []).length === 3, 'reason: unseen_table_same_as_aibd_is_bad_char'); S.rg.review = false; S.rg.msg = null; S.rg.knowledge = 'SEO';
    { const o0 = S.rg.orig; S.rg.orig = Object.assign({}, o0, { redlines: '- 不推送\u2060' }); S.rg.knowledge = 'SEO'; S.rg.msg = null; await F.rgClick(mk('[data-rgok]')); ok(!!S.rg && S.rg.review === true, 'reason: a1_review_first_old'); const hh = F.rgBox('persona', 'p1'); ok(store.acts.length === 0 && hh.includes('<div class="rgdl del">- - 不推送⟦U+2060⟧</div>'), 'reason: a1_diff_marks_hidden_in_old'); S.rg.orig = o0; S.rg.review = false; }
    { const o0 = S.rg.orig; S.rg.orig = Object.assign({}, o0, { redlines: '- 不改別人的稿\n- 不推送\nx\r\n- 舊\u00ad\u{e0100}' }); S.rg.redlines = '- 不推送\n- 不改別人的稿'; S.rg.knowledge = 'SEO'; S.rg.msg = null; await F.rgClick(mk('[data-rgok]')); ok(!!S.rg && S.rg.review === true, 'reason: a1_reorder_review'); const hh = F.rgBox('persona', 'p1'); ok(hh.includes('<div class="rgdl add">+ - 不改別人的稿</div>') && hh.includes('- 舊⟦U+00AD⟧⟦U+E0100⟧</div>') && hh.includes('<div class="rgdl del">- x␍</div>'), 'reason: a1_diff_reorder_shown ' + hh.slice(hh.indexOf('rgdiff'), hh.indexOf('rgdiff') + 500)); S.rg.orig = o0; S.rg.redlines = '- 不推送'; S.rg.review = false; }
    { const o0 = S.rg.orig, big = Array.from({ length: 401 }, (_, i) => 'L' + i).join('\n'); S.rg.orig = Object.assign({}, o0, { redlines: big }); S.rg.redlines = big + '\nZ'; S.rg.knowledge = 'SEO'; S.rg.msg = null; await F.rgClick(mk('[data-rgok]')); ok(!!S.rg && S.rg.review === true, 'reason: a1_big_review'); const hh = F.rgBox('persona', 'p1'); ok((hh.match(/rgdl del/g) || []).length === 401 && (hh.match(/rgdl add/g) || []).length === 402, 'reason: a1_big_section_no_lcs'); S.rg.orig = o0; S.rg.redlines = '- 不推送'; S.rg.review = false; }
    S.rg.knowledge = 'SEO\n- GEO\t '; store.reply.persona_set = { done: true }; await F.rgClick(mk('[data-rgok]'));
    ok(store.acts.length === 0 && S.rg && S.rg.review === true, 'reason: a1_review_first');
    h = F.rgBox('persona', 'p1');
    ok(store.acts.length === 0 && S.rg.review && h.includes('指紋窗只列段名與字數,內容以這裡為準') && h.includes('知識域(原 3 字 → 11 字)') && h.includes('<div class="rgdl add">+ - GEO⇥·</div>') && h.includes('<div class="rgdl ">  SEO</div>') && h.includes('data-rgback="1"'), 'reason: a1_diff_before_finger ' + h.slice(h.indexOf('rgdiff'), h.indexOf('rgdiff') + 600));
    await F.rgClick(mk('[data-rgok]'));
    ok(store.acts.length > 0 && store.acts[0][0] === 'persona_set' && JSON.stringify(store.acts[0][1]) === JSON.stringify({ persona_uid: 'p1', base_sha: 'sha1', knowledge: 'SEO\n- GEO\t ' }), 'reason: rg_card_body ' + JSON.stringify(store.acts[0] && store.acts[0][1]));
    await F.rgClick(mk('[data-rgedit]', { rgedit: 'persona:p1' })); store.acts.length = 0;
    store.reply.persona_set = Object.assign(new Error('x'), { status: 409, body: { error: { code: 'persona_changed' } } }); store.reply.persona_read = Object.assign({}, store.reply.persona_read, { base_sha: 'sha2' });
    S.rg.duty = '寫稿2'; await F.rgClick(mk('[data-rgok]')); await F.rgClick(mk('[data-rgok]'));
    ok(store.acts[1] && store.acts[1][0] === 'persona_read' && S.rg.sha === 'sha2' && !S.rg.review && /剛被別人改過/.test(S.rg.msg.text), 'reason: rg_card_changed_reload');
    delete store.has.persona_read; delete store.has.persona_set; S.rg = null; }
  // 第二大腦改名不送說明;移除寫「筆記檔案不會刪」+ 幾個人格預設綁它
  store.has.brain_set = true; store.reply.brain_set = { done: true }; store.acts.length = 0;
  await F.rgClick(mk('[data-rgedit]', { rgedit: 'brain:b1' })); S.rg.name = '大腦二'; await F.rgClick(mk('[data-rgok]'));
  ok(store.acts[0][0] === 'brain_set' && !('what' in store.acts[0][1]) && S.reg.brains[0].name === '大腦二', 'reason: rg_brain_set');
  await F.rgClick(mk('[data-rgdel]', { rgdel: 'brain:b1' })); h = F.rgBox('brain', 'b1');
  ok(/從清單移除「大腦二」\?裡面的筆記檔案不會刪。有 2 個人格預設綁它/.test(h) && /data-rgdelok="1"[^>]*>移除/.test(h), 'reason: rg_brain_remove_words');
  store.has.brain_archive = true; store.has.brain_restore = true; store.reply.brain_archive = { done: true }; store.acts.length = 0;
  await F.rgClick(mk('[data-rgdelok]'));
  ok(store.acts[0][0] === 'brain_archive' && Object.keys(store.acts[0][1]).join() === 'uid' && S.reg.brains.length === 0 && S.add.brain === '', 'reason: rg_brain_archive');
  h = F.rgNote('brain'); ok(/已移除第二大腦「大腦二」;筆記檔案沒動/.test(h) && /data-rgundo="1">↺ 還原/.test(h), 'reason: rg_undo_offered');
  store.reply.brain_restore = { done: true }; store.acts.length = 0;
  await F.rgClick(mk('[data-rgundo]')); ok(store.acts[0][0] === 'brain_restore' && store.acts[0][1].uid === 'b1' && /已還原第二大腦/.test(F.rgNote('brain')), 'reason: rg_restore');
  // 人格:有夥伴在用 ⇒ 不能封存、不送
  store.has.persona_archive = true; store.reply.persona_archive = { done: true }; store.acts.length = 0;
  await F.rgClick(mk('[data-rgdel]', { rgdel: 'persona:p2' }));
  ok(/不能封存<\/b>:@aaaaa 正在用這個人格/.test(F.rgBox('persona', 'p2')) && !/data-rgdelok/.test(F.rgBox('persona', 'p2')), 'reason: rg_persona_in_use');
  await F.rgClick(mk('[data-rgdelok]')); ok(store.acts.length === 0, 'reason: rg_in_use_sent');
  // 沒人用的人格:封存 = 編號保留、可還原;沒有 restore 就不出 ↺
  await F.rgClick(mk('[data-rgno]')); await F.rgClick(mk('[data-rgdel]', { rgdel: 'persona:p1' }));
  ok(/封存「寫手丙」\?不再出現在清單;編號保留、不會給別人用,之後可以還原。/.test(F.rgBox('persona', 'p1')), 'reason: rg_persona_archive_words');
  await F.rgClick(mk('[data-rgdelok]'));
  ok(store.acts[0][0] === 'persona_archive' && S.add.persona === '' && !S.personaList.some(([u]) => u === 'p1') && !/rgundo/.test(F.rgNote('persona')), 'reason: rg_persona_archive');
  // 自訂角色刪除的字
  await F.rgClick(mk('[data-rgdel]', { rgdel: 'role:rol_x' })); ok(/刪除自訂角色「排版」\?已掛上這個角色的項目會改成不掛。/.test(F.rgBox('role', 'rol_x')), 'reason: rg_role_words');
  // 接線:三列都包、三列底下有結果行、點擊與輸入有接
  ok(/rgWrap\('persona', u, /.test(ws) && /rgWrap\('brain', b\.uid, /.test(ws) && /rgWrap\('role', r\.uid, [\s\S]{0,400}, r\.builtin\)/.test(ws), 'reason: rg_rows_not_wrapped');
  ok(/\$\{rgNote\('persona'\)\}/.test(ws) && /\$\{rgNote\('brain'\)\}/.test(ws) && /\$\{rgNote\('role'\)\}/.test(ws), 'reason: rg_notes');
  ok(/await rgClick\(x\)\) return;/.test(ws) && /e\.target\.dataset\.rgf && S\.rg\) \{ S\.rg\[e\.target\.dataset\.rgf\] = e\.target\.value; if \(S\.rg\.review\)/.test(ws), 'reason: rg_events');
  ok(/\.rgr>\.apr,\.rgr>\.arc\{flex:1/.test(read('apps/web/dist/ws.css')), 'reason: rg_css');
})();

// §39 S2 管理主機(fc7f9 11-23,ebab8 ORDER-page2 第 3 項;3e53b DESIGN-hostmode r4 §1 §2):預設不顯示、勾主機、加 / 拿掉、開席帶 hosts
const hsChecks = (async () => {
  const blk = (ws.split('  // ---------- S2 管理主機')[1] || '').split('  // ---------- S3 權限模板')[0];
  ok(blk.length > 6000, 'reason: hs_block_missing');
  const names = [...(blk.split('const HS_ACTS = {')[1] || '').split('};')[0].matchAll(/'([a-z_]+)'/g)].map((m) => m[1]);
  ok(names.length === 6 && names.includes('managed_host_candidates') && names.includes('managed_host_partner_public'), 'reason: hs_acts_table');
  ok(/const hsCan = \(pv\) => [^\n]*hsHas\('list'\)/.test(blk) && /if \(!hsHas\('list'\)\)/.test(blk) && /const form = !hsHas\('add'\) \? ''/.test(blk) && /\$\{hsHas\('remove'\) \?/.test(blk), 'reason: hs_act_sent_ungated');
  ok(!/(?:act|fingerAct)\('managed_host_/.test(ws), 'reason: hs_act_name_outside_table');
  const store = { acts: [], has: {}, reply: {} };
  const S = { hs: { list: null, f: null, del: '', busy: false, msg: null }, add: { mode: 'host', hosts: [] }, version: { os: 'macos', capabilities: {} } };
  const ctx = vm.createContext({
    S, Array, Object, String, Number, JSON, Error, Promise,
    esc: (x) => String(x).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c])),
    hasAct: (t) => (t in store.has ? store.has[t] : null), render: () => {}, errText: () => 'ERR', REPO_WHY: {}, idem: () => 'k', document: { querySelector: () => null },
    AP_MODE: {}, FP_MODE: {}, ICO_HOST: '<svg/>', FP_SEE: '等你驗證', rgOk: (r) => !!r && (r.done === true || (Number(r.__status) >= 200 && Number(r.__status) < 300 && Number(r.__status) !== 202)),
    apRow: (A, k, label, sum, body) => `<row ${k}|${label}|${sum}>${body}</row>`,
    act: async (type, b) => { store.acts.push([type, b]); const r = store.reply[type]; if (r instanceof Error) throw r; return r || {}; },
  });
  ctx.fingerAct = ctx.act;
  ctx.thWant = () => true; ctx.thX = () => ({ title: '測試機', loading: '讀取中…', tap: '點一下開', given: '已交給夥伴管', give: '交給夥伴管', cantGive: '這台不能交', evid: '交給夥伴的測試機,上面的收據在那段時間不能當證據', testNo: '測試機還不能交給夥伴管:這一版 AIB 還沒有;要管就先在「伺服器」加一台主機' }); ctx.thW = () => ({ none: '開發用的功能,按了才讀這台的 ssh 設定', open: '從這台的 ssh 設定加' });
  const tloads = []; ctx.setTimeout = (f) => { tloads.push(f); }; ctx.thLoad = () => {};
  vm.runInContext('// x' + blk + '\nthis.F = { hsModeBtn, hsCan, hsLoad, hsRow, hsRowOff, hsCheck, hsClick, HS_SHELL, hsWinWait, HS_WIN_NET, hsWhy, hsLogLoad, hsLogHtml, HS_WHY, hsTestChips, hsTestAdd, hsCandLoad, TH_EVID, srvHtml, srvOpen, hsPubHtml, hsPubRead };', ctx);
  const F = ctx.F;
  const keyReply = 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA aib-partner';
  ok(F.hsPubHtml(S.hs) === '', 'reason: partner_public_requires_act');
  store.has.managed_host_partner_public = true;
  store.reply.managed_host_partner_public = { public_key: keyReply, fingerprint: 'SHA256:abc' };
  ok(F.hsPubHtml(S.hs).includes('data-hspublic'), 'reason: partner_public_button');
  await F.hsPubRead(S.hs);
  ok(F.hsPubHtml(S.hs).includes(keyReply) && F.hsPubHtml(S.hs).includes('SHA256:abc'), 'reason: partner_public_shows_line_and_fingerprint');
  store.reply.managed_host_partner_public = { public_key: 'PRIVATE KEY', fingerprint: 'SHA256:abc' };
  await F.hsPubRead(S.hs);
  ok(!F.hsPubHtml(S.hs).includes('PRIVATE KEY') && S.hs.partnerPublicError, 'reason: partner_public_rejects_invalid_line');
  delete store.has.managed_host_partner_public; store.acts.length = 0;
  ok(ws.includes("work: ['沙盒開發', '中'], host: ['管理主機', '高'], dgrs:"), 'reason: hs_mode_words');
  // 預設不顯示:能力沒列 host、或沒有主機清單 act ⇒ 整顆不畫(不放灰的)
  const pvH = { modes: ['safe', 'work', 'host'] }, pvN = { modes: ['safe', 'work', 'dgrs'] };
  ok(F.hsModeBtn({}, pvN) === '' && F.hsModeBtn({}, pvH) === '' && F.hsModeBtn({}, null) === '', 'reason: hs_shown_by_default');
  store.has.managed_host_list = true;
  ok(F.hsModeBtn({}, pvN) === '' && /data-addm="host"[^>]*>[\s\S]*<b>管理主機<\/b><\/span><i>[^<]*<\/i><em class="adang d3">危險程度:高<\/em>/.test(F.hsModeBtn({ mode: 'host' }, pvH)) && /class="amd on"/.test(F.hsModeBtn({ mode: 'host' }, pvH)), 'reason: hs_mode_button');
  // Windows 沒量過 ⇒ 灰掉寫「Windows 待驗」、不能選;量過(host_windows_verified)才放開;Windows 上模式列寫完全權限以外不能上網
  S.version = { os: 'windows', capabilities: {} };
  ok(F.hsWinWait() && /class="amd off" data-addm="host" disabled[\s\S]*<i>這版 Windows 還不能,量過就開<\/i>/.test(F.hsModeBtn({}, pvH)), 'reason: hs_windows_not_grey');
  S.version.capabilities.host_windows_verified = true; ok(!F.hsWinWait() && !/disabled/.test(F.hsModeBtn({}, pvH)), 'reason: hs_windows_verified_still_grey');
  // c2f0b dc6b0916e0:capabilities.host_mode 由 aibd 直接說;not_yet_windows ⇒ 照畫、灰掉(不消失);on ⇒ 放開;舊 aibd 沒這欄照舊判
  S.version.capabilities.host_mode = 'not_yet_windows'; ok(F.hsWinWait() && /class="amd off" data-addm="host" disabled[\s\S]*<b>管理主機<\/b>/.test(F.hsModeBtn({}, pvH)), 'reason: hs_host_mode_not_yet_grey');
  S.version = { os: 'windows', capabilities: { host_mode: 'on' } }; ok(!F.hsWinWait() && !/disabled/.test(F.hsModeBtn({}, pvH)), 'reason: hs_host_mode_on_open');
  S.version = { os: 'macos', capabilities: {} };
  ok(F.HS_WIN_NET === 'Windows:沒有對等的沙盒,網路規則只是提示、擋不住(跟完全權限同一句)' && ws.includes('${winHost && !(S.version && S.version.capabilities && (S.version.capabilities.net || S.version.capabilities.mode_net)) ? `<div class="apn">${esc(HS_WIN_NET)}</div>` : \'\'}${ptBlock(A)}') && !ws.includes('可以查網頁'), 'reason: hs_windows_net_words');
  { // 3e53b DESIGN-hostmode 13.3 / 13.6:測試機交給夥伴管
    const keep = { has: { ...store.has }, reply: { ...store.reply }, hs: { ...S.hs }, hosts: S.add.hosts };
    store.has.managed_host_candidates = true; store.has.managed_host_list = true; store.has.managed_host_add = true; store.acts.length = 0;
    store.reply.managed_host_candidates = { hosts: [{ name: 'test-a', os: 'macos' }, { name: 'test-b', already: true }, { name: 'test-c', refused: 'test_host_busy' }, { name: '' }] };
    // f163c 897efdc8cd L1:沒按過「從這台的 ssh 設定加」⇒ 打開新增面板不讀(兩條路都不呼叫、不排讀取)
    ctx.thWant = () => false; S.hs.cand = null; tloads.length = 0; store.acts.length = 0;
    { const h0 = F.hsTestChips(); ok(tloads.length === 0 && store.acts.length === 0 && /data-thopen="1"/.test(h0) && !/test-a/.test(h0), 'reason: hs_test_chips_read_before_asked ' + tloads.length + ' ' + h0);
      store.has.managed_host_candidates = false; store.has.test_host_list = true; const h1 = F.hsTestChips(); ok(tloads.length === 0 && /data-thopen="1"/.test(h1), 'reason: hs_test_chips_th_read_before_asked ' + tloads.length);
      ctx.thWant = () => true; S.th = { list: [{ name: 'goodbox', usable: true }, { name: 'badbox', usable: false, why: 'port' }], row: {} };
      const h2 = F.hsTestChips(); ok(/goodbox/.test(h2) && !/badbox/.test(h2), 'reason: hs_test_chips_lists_unusable ' + h2);
      { const dl = ws.split('\n').find((l) => l.startsWith('  const thDev = ')); vm.runInContext(dl.trim().replace('const thDev', 'this.thDev'), ctx); const sv = ctx.S.version;
        ctx.S.version = { dev: false }; const hw = F.hsTestChips(); ctx.S.version = undefined; const hn = F.hsTestChips(); ctx.S.version = { dev: true }; const hm = F.hsTestChips(); ctx.S.version = sv; ctx.thDev = undefined;
        ok(hw === '' && hn === '' && /goodbox/.test(hm), 'reason: hs_test_chips_hidden_on_windows ' + hw + hn); } // ebab8 21:51 + Andy 22:0x 兩平台一致
      { const kx = ctx.thX; ctx.thX = () => ({ title: 'Test machines', loading: 'Loading…' }); const h3 = F.hsTestChips(); ctx.thX = kx; ok(/>Test machines</.test(h3) && !/測試機/.test(h3), 'reason: hs_test_chips_title_not_english ' + h3); }
      delete store.has.test_host_list; store.has.managed_host_candidates = true; delete S.th; }
    S.hs.cand = null; S.hs.candBusy = false; await F.hsCandLoad();
    const h = F.hsTestChips();
    ok(store.acts.some(([t, b]) => t === 'managed_host_candidates' && JSON.stringify(b) === '{\"kind\":\"test\"}') && S.hs.cand.length === 3 && h.includes(F.TH_EVID) && h.includes('data-hstadd=\"test-a\"') && h.includes('<b>test-b</b><i>已交給夥伴管</i>') && h.includes('<b>test-c</b><i>這台測試機正在跑收據,跑完才能交給夥伴</i>') && !h.includes('data-hstadd=\"test-b\"'), 'reason: th_candidates_drawn ' + h);
    store.acts.length = 0; store.reply.managed_host_add = { done: true, id: 'mh_9' }; S.add.hosts = [];
    await F.hsTestAdd('test-a');
    ok(store.acts[0] && store.acts[0][0] === 'managed_host_add' && JSON.stringify(store.acts[0][1]) === '{\"from\":\"trusted\",\"name\":\"test-a\"}' && S.add.hosts.includes('mh_9') && S.hs.msg.text.includes(F.TH_EVID), 'reason: th_add_body ' + JSON.stringify(store.acts));
    store.has = keep.has; store.reply = keep.reply; S.hs = keep.hs; S.add.hosts = keep.hosts; store.acts.length = 0;
  }
  // 清單:讀 hosts、壞的丟掉;勾 / 取消勾;固定寫「代連 = 交出 shell」;沒有 add / remove 就不出那兩個
  store.reply.managed_host_list = { hosts: [{ kind: 'test_container', id: 'h1', name: '測試機<1>', addr: '10.0.0.5', port: 22, user: 'ops', hostkey_sha256: 'SHA256:abcdefghijklmnopqrstu' }, { name: '沒有 id' }] };
  await F.hsLoad();
  ok(S.hs.list.length === 1 && store.acts[0][0] === 'managed_host_list', 'reason: hs_list');
  let h = F.hsRow(S.add);
  ok(h.includes(F.HS_SHELL) && F.HS_SHELL === '代連 = 把那台主機的 shell 交給這位 AI,不是唯讀。', 'reason: hs_shell_words');
  ok(/<row hosts\|可管的主機\|還沒選>/.test(h) && /測試機&lt;1&gt;/.test(h) && /10\.0\.0\.5:22 · 使用者 ops · 指紋 SHA256:abcdefghijklmnopqrstu</.test(h) && !/data-hsnew|data-hsdel=/.test(h), 'reason: hs_row');
  const mk = (sel, ds) => ({ closest: (q) => (q === sel ? { dataset: ds || {} } : null) });
  await F.hsClick(mk('[data-hspick]', { hspick: 'h1' })); ok(S.add.hosts.join() === 'h1' && /aria-checked="true"/.test(F.hsRow(S.add)) && /\|測試機<1>>/.test(F.hsRow(S.add)) === false && /\|測試機&lt;1&gt;>/.test(F.hsRow(S.add)), 'reason: hs_pick');
  await F.hsClick(mk('[data-hspick]', { hspick: 'h1' })); ok(S.add.hosts.length === 0, 'reason: hs_unpick');
  // 加主機:表單檢查(user 形狀、金鑰路徑完整、不能 - 開頭、埠範圍);送 name / addr / port / user / key_path,走驗證,done 才算
  store.has.managed_host_add = true; store.has.managed_host_remove = true;
  ok(/data-hsnew="1"/.test(F.hsRow(S.add)) && /data-hsdel="h1"/.test(F.hsRow(S.add)), 'reason: hs_add_remove_buttons');
  // 6770f 210c83ce9e managed_host_add {from:"manual"}:代號 / IP 字面 / 使用者 / 選填主機金鑰與出口 IP,跟 aibd 同一套形狀
  const good = { name: 'srv-a', addr: '192.0.2.20', port: '', user: 'aibreach', hostkey: '', from: '' };
  ok(F.hsCheck(good) === '' && F.hsCheck(Object.assign({}, good, { addr: '2001:db8::1', hostkey: 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIexample', from: '198.51.100.7' })) === '', 'reason: hs_check_good');
  for (const [k, v] of [['user', '-oProxyCommand=x'], ['user', 'a b'], ['user', 'Ops'], ['name', 'Srv A'], ['name', '-x'], ['addr', 'host.example'], ['addr', '-oX'], ['addr', '999.1.1.1'], ['port', '70000'], ['port', '0'], ['hostkey', 'ssh-rsa AAAA'], ['from', '192.0.2.*'], ['name', '']]) ok(F.hsCheck(Object.assign({}, good, { [k]: v })) !== '', 'reason: hs_check_lets ' + k + '=' + v);
  await F.hsClick(mk('[data-hsnew]')); Object.assign(S.hs.f, good, { port: '2222' });
  store.reply.managed_host_add = { done: true, id: 'h2' }; store.acts.length = 0;
  await F.hsClick(mk('[data-hsok]'));
  const ad = store.acts.find(([t]) => t === 'managed_host_add');
  ok(ad && JSON.stringify(ad[1]) === JSON.stringify({ from: 'manual', name: 'srv-a', hostname: '192.0.2.20', port: 2222, user: 'aibreach' }), 'reason: hs_add_body ' + JSON.stringify(ad));
  ok(S.hs.f === null && !S.add.hosts.includes('h2') && store.acts.some(([t]) => t === 'managed_host_list') && S.hs.reach === null, 'reason: hs_add_after');
  { // 登記好:回 reach_line 就畫出來 + 複製鈕(形狀不對不畫);伺服器在清單裡不能勾給席
    const RL = 'restrict,command="echo OK reach",from="198.51.100.7" ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIexample aibd-reach';
    await F.hsClick(mk('[data-hsnew]')); Object.assign(S.hs.f, good, { hostkey: 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIexample', from: '198.51.100.7' }); store.reply.managed_host_add = { done: true, id: 'h3', reach_line: RL }; store.acts.length = 0;
    await F.hsClick(mk('[data-hsok]')); const ad2 = store.acts.find(([t]) => t === 'managed_host_add');
    ok(ad2 && ad2[1].hostkey === 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIexample' && ad2[1].reach_from === '198.51.100.7' && S.hs.reach && S.hs.reach.line === RL, 'reason: hs_server_reach_line ' + JSON.stringify(ad2));
    let hh = F.hsRow(S.add); ok(hh.includes('<code class="hsrl">' + RL.replace(/"/g, '&quot;') + '</code>') && /data-hscopy="1">複製這一行</.test(hh) && hh.includes('由開站簽核單放上去') && !/終端機/.test(hh), 'reason: hs_server_reach_shown');
    store.reply.managed_host_add = { done: true, id: 'h4', reach_line: 'restrict,command="x",from="203.0.113.4" ssh-rsa AAAA evil\nmore' }; await F.hsClick(mk('[data-hsnew]')); Object.assign(S.hs.f, good); await F.hsClick(mk('[data-hsok]'));
    ok(S.hs.reach === null && !/hsrl/.test(F.hsRow(S.add)), 'reason: hs_server_reach_shape_checked');
    // 3e53b L1:50339 沒填 from 也回 reach_line ⇒ 照樣畫、可複製,另加一句不限來源;有 from 時不出那句
    { const RN = 'restrict,command="echo OK reach" ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIexample aibd-reach'; store.reply.managed_host_add = { done: true, id: 'h5', reach_line: RN }; await F.hsClick(mk('[data-hsnew]')); Object.assign(S.hs.f, good); await F.hsClick(mk('[data-hsok]'));
      const hn = F.hsRow(S.add); ok(S.hs.reach && S.hs.reach.line === RN && hn.includes('<code class="hsrl">') && hn.includes('這一行不限從哪裡連進來') && /data-hscopy="1"/.test(hn), 'reason: hs_server_reach_no_from');
      store.reply.managed_host_add = { done: true, id: 'h6', reach_line: RL }; await F.hsClick(mk('[data-hsnew]')); Object.assign(S.hs.f, good); await F.hsClick(mk('[data-hsok]')); ok(!F.hsRow(S.add).includes('不限從哪裡連進來') && F.hsRow(S.add).includes('不用你自己貼到哪裡'), 'reason: hs_server_reach_from_note_only_without_from'); }
    // 3e53b L2:欄位是 tailnet 位址,不是出口 IP(Starlink 出口會變)
    // ebab8 22:21:每格有標籤、選填兩格標出來、說明在欄位下方、整段說明拆三條;清單名稱粗體跟位址分開
    { await F.hsClick(mk('[data-hsnew]')); const fh = F.hsRow(S.add);
      const labs = [...fh.matchAll(/<label class="hsfl"><span class="hsl">([^<]+)(<em class="hsopt">選填<\/em>)?<\/span><input class="apq" data-hsf="(\w+)"[^>]*>(?:<small class="hsh">[^<]+<\/small>)?<\/label>/g)].map((m) => m[3] + ':' + m[1] + (m[2] ? '*' : ''));
      ok(labs.join(',') === 'name:代號,addr:位址,port:埠,user:使用者,hostkey:主機金鑰*,from:這台的 tailnet 位址*', 'reason: hs_form_labels ' + labs.join(','));
      ok(/data-hsf="from"[^>]*><small class="hsh">同一個 tailnet 才填,沒有就留空/.test(fh) && /<ul class="hsnote">(<li>[^<]+<\/li>){3}<\/ul>/.test(fh), 'reason: hs_form_help_below_and_list');
      S.hs.f = null; }
    ok(ws.includes('aria-label="這台的 tailnet 位址"') && !/出口 IP/.test(ws.slice(ws.indexOf('  const HS_WHY'), ws.indexOf('  function hsRow('))), 'reason: hs_server_from_is_tailnet');
    const L0 = store.reply.managed_host_list; store.reply.managed_host_list = { hosts: [{ id: 'h1', name: '測試機', addr: '10.0.0.5', port: 22, user: 'ops', kind: 'test_container' }, { id: 's1', name: 'srv-a', addr: '192.0.2.20', port: 22, user: 'aibreach', kind: 'server' }] }; await F.hsLoad();
    hh = F.hsRow(S.add); ok(/data-hspick="h1"/.test(hh) && !/data-hspick="s1"/.test(hh) && hh.includes('只檢查連線的伺服器(不能勾給夥伴):srv-a'), 'reason: hs_server_not_pickable');
    store.reply.managed_host_list = L0; await F.hsLoad();
    // 代號重複(這裡的 host_name_taken = 名稱撞,不是「已交給夥伴」);複製鈕複製那一行
    store.reply.managed_host_add = Object.assign(new Error('x'), { status: 409, code: 'host_name_taken', reason: '', body: { code: 'host_name_taken' } }); await F.hsClick(mk('[data-hsnew]')); Object.assign(S.hs.f, good); await F.hsClick(mk('[data-hsok]'));
    ok(S.hs.msg && S.hs.msg.text === '沒有加:代號跟另一台重複', 'reason: hs_server_name_taken_words ' + JSON.stringify(S.hs.msg));
    let cp = ''; ctx.navigator = { clipboard: { writeText: async (x) => { cp = x; } } }; S.hs.reach = { name: 'srv-a', line: RL };
    await F.hsClick(mk('[data-hscopy]')); ok(cp === RL && S.hs.reach.copied === true && /data-hscopy="1">已複製</.test(F.hsRow(S.add)), 'reason: hs_server_copy');
    S.hs.reach = null; S.hs.f = null;
    // ebab8 22:1x:左欄 功能 › 主機 也有同一張表(srvOpen 一個入口、兩處叫);開在哪一處就只畫在那一處
    const LM = {}, FM = {}; let saved = 0; ctx.lFoldMap = () => LM; ctx.fFoldMap = () => FM; ctx.lSave = () => { saved++; }; ctx.TH_G = { 'zh-TW': { title: '主機' } }; ctx.askLang = () => 'zh-TW';
    // 90856 11-30 整頁量測:有 Ez2 主機卡時不寫「還沒有登記伺服器」
    store.reply.managed_host_list = { hosts: [] }; await F.hsLoad(); { const sv = S.ez; S.ez = null; const n0 = F.srvHtml(); S.ez = { list: [{ id: 'z1', code: 'c1' }] }; const n1 = F.srvHtml(); S.ez.list = []; const n2 = F.srvHtml(); S.ez = sv; ok(n0.includes('還沒有登記伺服器') && !n1.includes('還沒有登記伺服器') && n2.includes('還沒有登記伺服器'), 'reason: srv_none_hidden_when_ez2_card'); }
    store.reply.managed_host_list = { hosts: [{ id: 'h1', name: '測試機', addr: '10.0.0.5', port: 22, user: 'ops', kind: 'test_container' }, { id: 's1', name: 'srv-a', addr: '192.0.2.20', port: 22, user: 'aibreach', kind: 'server' }] }; await F.hsLoad();
    // Andy 11-29 07:28 / 07:38:左欄主機模組重新設計 —— 一台一張卡(狀態點 + 名字 + 下一步 + 三步進度),位址 / 使用者 / SHA256 點開才出,說明收合,不寫死字(HS_W 四語)
    ctx.HR_CODES = ['ok', 'no_key', 'no_answer', 'refused', 'unexpected']; ctx.gW = () => ({ no_answer: '連不到(逾時)' }); let hrN = 0, glN = 0; ctx.hrCheck = async () => { hrN++; }; ctx.guideLoad = () => { glN++; return Promise.resolve(); }; store.has.host_reach = true;
    const hx = (id) => ({ closest: (q) => (q === '[data-hsx]' ? { dataset: { hsx: id } } : null) });
    let rv = F.srvHtml(); ok(/<b>主機<\/b>/.test(rv) && /<b class="hscn">srv-a<\/b>/.test(rv) && !rv.includes('測試機') && /class="k sm2" data-srvnew="1">\+ 登記</.test(rv) && !/data-hsf=/.test(rv), 'reason: srv_rail_block');
    ok(/<details class="hshelp"><summary class="hshelps">說明<\/summary><ul class="hsnote">(<li>[^<]+<\/li>){3}<\/ul><\/details>/.test(rv) && !/<details class="hshelp" open/.test(rv), 'reason: srv_help_collapsed');
    ok(!rv.includes('192.0.2.20</dd>') && !rv.includes('hscx') && /aria-expanded="false" title="192\.0\.2\.20:22 · 使用者 aibreach"/.test(rv), 'reason: srv_card_details_only_when_open');
    ok(/<i class="hsp ok">✓ 登記<\/i><i class="hsp cur">2 放鑰匙<\/i><i class="hsp ">3 檢查連線<\/i>/.test(rv) && /class="hsc none"/.test(rv) && />下一步:放鑰匙</.test(rv), 'reason: srv_steps_before_any_check');
    await F.hsClick(hx('s1')); rv = F.srvHtml(); ok(S.hs.open === 's1' && /class="hsc none on"/.test(rv) && /aria-expanded="true"/.test(rv) && rv.includes('<dt>位址</dt><dd>192.0.2.20:22</dd><dt>使用者</dt><dd>aibreach</dd><dt>金鑰 SHA256</dt>') && /class="go hsgo" data-hschk="1" >檢查連線</.test(rv) && !rv.includes('hsrl'), 'reason: srv_card_opens_with_details_and_main_check_button');
    await F.hsClick(mk('[data-hschk]')); ok(hrN === 1, 'reason: srv_card_check_calls_host_reach');
    S.hreach = { r: { hosts: [{ name: 'srv-a', code: 'ok' }] } }; rv = F.srvHtml(); ok(/class="hsc ok on"/.test(rv) && />連得上</.test(rv) && (rv.match(/class="hsp ok"/g) || []).length === 3 && rv.includes('這台連得上,可以開站了'), 'reason: srv_steps_ok');
    S.hreach = { r: { hosts: [{ name: 'srv-a', code: 'no_key' }] } }; rv = F.srvHtml(); ok(/class="hsc key on"/.test(rv) && /<i class="hsp cur">2 放鑰匙<\/i><i class="hsp ">3 檢查連線</.test(rv), 'reason: srv_steps_no_key');
    S.hreach = { r: { hosts: [{ name: 'srv-a', code: 'no_answer' }] } }; rv = F.srvHtml(); ok(/class="hsc bad on"/.test(rv) && />連不上</.test(rv) && /<i class="hsp bad">✗ 檢查連線</.test(rv) && /<div class="acnote bad">連不到\(逾時\)<\/div>/.test(rv), 'reason: srv_steps_bad_with_reason');
    S.hreach = { r: { hosts: [{ name: 'srv-a', code: 'made_up' }, { name: 'other', code: 'ok' }] } }; ok(/class="hsc none on"/.test(F.srvHtml()), 'reason: srv_steps_unknown_code_is_not_ok');
    S.hreach = { busy: true }; ok(/data-hschk="1" disabled>檢查中…</.test(F.srvHtml()), 'reason: srv_check_busy'); S.hreach = null;
    await F.hsClick(hx('s1')); ok(S.hs.open === '' && !F.srvHtml().includes('hscx'), 'reason: srv_card_closes');
    { const HW = vm.runInContext('HS_W', ctx), ks = Object.keys(HW['zh-TW']); ok(['en', 'ja', 'ko'].every((l) => ks.every((k) => typeof HW[l][k] === 'string' && HW[l][k] && (HW[l][k] !== HW['zh-TW'][k] || /^[\x00-\x7f]*$/.test(HW[l][k])))) && ks.length >= 30, 'reason: srv_words_four_languages');
      ctx.askLang = () => 'en'; const en = F.srvHtml(); ok(/>\+ Register</.test(en) && />Next: place the key</.test(en) && !/[\u4e00-\u9fff]/.test(en.replace(/title="[^"]*"/g, '').replace(/<b>[^<]*<\/b>/, '')), 'reason: srv_card_english_has_no_chinese ' + en.replace(/title="[^"]*"/g, '').slice(0, 300)); ctx.askLang = () => 'zh-TW'; }
    LM.host = true; FM.th = true; S.lMin = true; await F.hsClick(mk('[data-srvnew]'));
    ok(S.hs.at === 'rail' && S.hs.f && LM.host === false && FM.th === false && S.lMin === false && saved > 0 && /data-hsf="name"/.test(F.srvHtml()) && !/data-hsf="name"/.test(F.hsRow(S.add)), 'reason: srv_open_from_rail');
    Object.assign(S.hs.f, good); store.reply.managed_host_add = { done: true, id: 's2', reach_line: RL }; await F.hsClick(mk('[data-hsok]'));
    rv = F.srvHtml(); ok(/data-hsmsg>已登記伺服器「srv-a」/.test(rv) && !F.hsRow(S.add).includes('hsrl') && !/data-hsmsg>已登記/.test(F.hsRow(S.add)), 'reason: srv_rail_result_stays_in_rail');
    // 登記完:那張卡自動展開(aibd 回的 id)、授權行原文收在 details 裡、多一顆複製;左上指引立刻重讀(ebab8 07:37:Andy 登記完 srv-a 指引還寫「還沒有主機」)
    ok(S.hs.open === 's2' && glN === 1, 'reason: srv_add_opens_card_and_reloads_guide ' + S.hs.open + ' ' + glN);
    S.hs.open = 's1'; rv = F.srvHtml(); ok(/<details class="hsraw"><summary class="hsraws">看授權行原文<\/summary><code class="hsrl">/.test(rv) && !/<details class="hsraw" open/.test(rv) && /class="k sm2" data-hscopy="1">複製授權行\(給 AI 夥伴\)</.test(rv) && !rv.includes('authorized_keys'), 'reason: srv_reach_line_collapsed');
    S.hs.open = '';
    // 表單:兩欄四格 + 進階(選填)收合;被拒 host_key_needed ⇒ 打開進階、說去哪拿(今天讓 Andy 白按的那句)
    { S.hs.f = Object.assign({}, good, { name: 'srv-b' }); S.hs.at = 'rail'; S.hs.msg = null; let fh = F.srvHtml();
      ok(/class="ptf hsform rail"/.test(fh) && /<div class="hsg">(<label class="hsfl">.*?<\/label>){4}<\/div>/.test(fh) && /<details class="hsadv" ><summary class="hsadvs">進階\(選填\)<\/summary>/.test(fh) && ['name', 'user', 'addr', 'port', 'hostkey', 'from'].every((k) => fh.includes('data-hsf="' + k + '"')) && !/data-srvnew/.test(fh), 'reason: srv_form_two_columns_advanced_collapsed');
      store.reply.managed_host_add = Object.assign(new Error('x'), { body: { error: { code: 'host_key_needed' } } }); await F.hsClick(mk('[data-hsok]')); fh = F.srvHtml();
      ok(S.hs.f && S.hs.f.adv === true && S.hs.busy === false && /<details class="hsadv" open>/.test(fh) && /data-hsmsg>這台電腦沒認過這台主機。請到主機商後台的「SSH 主機金鑰」複製 ssh-ed25519 開頭那一行/.test(fh), 'reason: srv_host_key_needed_opens_advanced ' + JSON.stringify(S.hs.msg));
      // ebab8 11-29 07:28 (a)(c):主機動作因配對被拒(page_only;08de5 之後給 pair_carried)⇒ 白話 + 〔重新配對〕鈕,不是「只有這台 AIB 的內建頁、這次配對…」那句
      for (const [code, want] of [['page_only', '這台 AIB 不認這個分頁的配對(常見原因:換版前留下的)。請重新配對再試'], ['pair_carried', '這個配對是換版前留下的,請重新配對']]) {
        S.hs.f = Object.assign({}, good, { name: 'srv-c' }); S.hs.at = 'rail'; S.hs.msg = null; store.reply.managed_host_add = Object.assign(new Error('x'), code === 'pair_carried' ? { status: 403, body: { code: 'forbidden', reason: code } } : { body: { error: { code } } }); await F.hsClick(mk('[data-hsok]')); fh = F.srvHtml();
        ok(S.hs.msg && S.hs.msg.repair === true && S.hs.msg.text === want && S.hs.busy === false && fh.includes('data-hsmsg>' + want + '</div><div class="hsact"><button type="button" class="go hsgo" data-repair="1">重新配對</button></div>'), 'reason: srv_pair_refused_offers_repair ' + code + ' ' + JSON.stringify(S.hs.msg)); }
      S.hs.f = Object.assign({}, good, { name: 'srv-c' }); S.hs.msg = null; store.reply.managed_host_add = Object.assign(new Error('x'), { body: { error: { code: 'host_name_taken' } } }); await F.hsClick(mk('[data-hsok]')); ok(S.hs.msg && !S.hs.msg.repair && !/data-repair/.test(F.srvHtml()), 'reason: srv_other_refusal_has_no_repair_button');
      { const RW = vm.runInContext('RP_W', ctx), ks = Object.keys(RW['zh-TW']); ok(ks.length === 12 && ['en', 'ja', 'ko'].every((l) => ks.every((k) => typeof RW[l][k] === 'string' && RW[l][k] && RW[l][k] !== RW['zh-TW'][k])), 'reason: repair_words_four_languages'); }
      S.hs.f = null; S.hs.msg = null; store.reply.managed_host_add = { done: true, id: 's2', reach_line: RL }; }
    await F.hsClick(mk('[data-hsnew]')); ok(S.hs.at === 'add' && /data-hsf="name"/.test(F.hsRow(S.add)) && !/data-hsf="name"/.test(F.srvHtml()), 'reason: srv_dialog_form_stays_in_dialog');
    vm.runInContext(ws.slice(ws.indexOf('  const SR_W = {'), ws.indexOf('  const srHost = (s) =>')), ctx); // 站容器那一段用 srW
    { const keep = S.hs.list, open0 = S.hs.open, SITE = { id: 'c1', name: 'site-a', kind: 'test_container', source: 'site' }, SRV = { id: 's1', name: 'srv-a', kind: 'server', source: 'manual', addr: '192.0.2.20' };
      S.hs.list = [SRV, SITE, { id: 'c2', name: 'plain-b', kind: 'test_container', source: 'trusted' }]; S.hs.open = ''; S.hs.f = null; let h = F.srvHtml();
      ok(h.includes('可交給夥伴的網站容器:site-a') && h.includes('data-hsrdel="c1">收回網站鑰匙<') && !h.includes('plain-b') && !h.includes('data-hsrdel="c2"'), 'reason: sr_site_card_own ' + h);
      S.hs.list = [SRV, Object.assign({ via: 's1' }, SITE)]; ok(!F.srvHtml().includes('site-a'), 'reason: sr_site_nested_closed'); S.hs.open = 's1'; h = F.srvHtml(); ok(h.indexOf('site-a') > h.indexOf('class="hscx"') && (h.match(/class="hsc /g) || []).length === 1, 'reason: sr_site_under_its_server ' + h);
      await F.hsClick(mk('[data-hsrdel]', { hsrdel: 'c1' })); h = F.srvHtml(); ok(h.includes('收回「site-a」的鑰匙?') && h.includes('按「收回」後要按指紋') && h.includes('data-hsrdelok="c1"') && !h.includes('data-hsrdel="c1"'), 'reason: sr_site_confirm_first ' + h);
      await F.hsClick(mk('[data-hsrdelno]')); ok(S.hs.rdel === '' && F.srvHtml().includes('data-hsrdel="c1"'), 'reason: sr_site_confirm_cancel');
      ok(ws.includes("const so = x.closest('[data-hsrdelok]'); if (so) { H.at = 'rail'; await hsRemove(so.dataset.hsrdelok); return true; }"), 'reason: sr_site_take_goes_through_hs_remove');
      S.hs.list = keep; S.hs.open = open0; }
    { const keep = S.hs.list, n0 = store.acts.length; S.hs.list = null; S.hs.ld = false; F.srvHtml(); F.srvHtml(); ok(store.acts.slice(n0).filter(([t]) => t === 'managed_host_list').length === 1, 'reason: sr_rail_reads_list_once'); await new Promise((r) => setImmediate(r)); await new Promise((r) => setImmediate(r)); S.hs.list = keep; S.hs.ld = false; }
    store.has.managed_host_add = false; ok(F.srvHtml() === '' && F.srvOpen() === false, 'reason: srv_needs_act'); store.has.managed_host_add = true;
    // Andy 11-29 14:32:模組停在別的分頁時按指引,要切到「主機」分頁(記住)、把焦點放到表單並捲到看得到
    { const keepDoc = ctx.document, seen = [], kept = [];
      ctx.document = { querySelector: (q) => (q === '[data-hsf="name"]' ? { focus: () => seen.push('focus'), scrollIntoView: (o) => seen.push('scroll ' + (o && o.block)) } : null) };
      ctx.localStorage = { setItem: (k, v) => kept.push(k + '=' + v) }; S.ftab = 'ext'; S.hs.f = null;
      ok(F.srvOpen() === true && S.ftab === 'host' && S.hs.f && S.hs.at === 'rail', 'reason: srv_open_switches_to_host_tab ' + S.ftab);
      ok(kept.includes('aib.ws.ftab=host'), 'reason: srv_open_tab_not_kept ' + kept.join());
      ok(seen.join() === 'focus,scroll center', 'reason: srv_open_form_not_shown ' + seen.join());
      ctx.document = keepDoc; ctx.localStorage = undefined; }
    S.hs.f = null; S.hs.at = ''; S.hs.reach = null; S.hs.msg = null; store.reply.managed_host_list = L0; await F.hsLoad();
    store.reply.managed_host_add = { done: true, id: 'h5' }; }
  store.reply.managed_host_add = {}; await F.hsClick(mk('[data-hsnew]')); Object.assign(S.hs.f, good); await F.hsClick(mk('[data-hsok]'));
  ok(S.hs.f && S.hs.msg.bad && /沒有加/.test(S.hs.msg.text), 'reason: hs_add_claims_without_done');
  // 拿掉:先問(寫立刻生效、正在跑的會停)、不用驗證、拿掉後也從這次勾選拿掉
  S.hs.f = null; S.add.hosts = ['h1']; await F.hsClick(mk('[data-hsdel]', { hsdel: 'h1' }));
  ok(/從清單拿掉「測試機&lt;1&gt;」\?立刻生效:用它的夥伴之後連不到,正在跑的會被停掉。/.test(F.hsRow(S.add)), 'reason: hs_remove_ask');
  // Andy 11-29 17:4x:收回要本人指紋(aibd 先回 202 + 票)⇒ 一定走 fingerAct,帶票重送後才算拿掉;直接 act() 會把 202 當沒做完
  { const keep = ctx.fingerAct, listKeep = store.reply.managed_host_list, seen = []; store.reply.managed_host_remove = { __status: 202, ticket: 'ot_1' };
    ctx.fingerAct = async (type, b) => { const r = await ctx.act(type, b); seen.push(type); if (r && r.__status === 202) return { done: true, removed: true, stopped: 0 }; return r; };
    await F.hsClick(mk('[data-hsdel]', { hsdel: 'h1' })); await F.hsClick(mk('[data-hsdelok]', { hsdelok: 'h1' }));
    ok(seen.join() === 'managed_host_remove' && /^已拿掉/.test(S.hs.msg.text) && !/沒有拿掉/.test(S.hs.msg.text), 'reason: hs_remove_ticket_not_followed ' + S.hs.msg.text);
    ctx.fingerAct = keep; store.reply.managed_host_list = listKeep; S.hs.msg = null; await F.hsLoad(); }
  store.reply.managed_host_remove = { done: true }; store.acts.length = 0;
  await F.hsClick(mk('[data-hsdelok]', { hsdelok: 'h1' }));
  ok(store.acts[0][0] === 'managed_host_remove' && JSON.stringify(store.acts[0][1]) === '{"id":"h1"}' && S.add.hosts.length === 0 && /正在跑的已停/.test(S.hs.msg.text), 'reason: hs_remove');
  // 接線:不能開就退回 safe、模式列第四顆、列放在模式之後、開席帶 hosts 且一台都沒勾不送、host 開席走驗證、卡上列主機
  // S1d(ebab8 04:4x 第 2 條):「可管的主機」每種模式都有、預設不開;非管理主機模式點主機只寫這一版還沒有,不改 A.hosts、不送
  // 別的模式那一格:不列任何可點的主機鈕(也沒有測試機候選),只寫原因;伺服器另寫一行;不送任何 act
  { const keepList = store.reply.managed_host_list, ct = { id: 'h1', name: 'ct-a', kind: 'test_container', addr: '10.0.0.5', port: 22, user: 'ops' }, sv = { id: 's1', name: 'web-1', kind: 'server', addr: '192.0.2.9', port: 22, user: 'u' };
    store.reply.managed_host_list = { hosts: [ct, sv] }; await F.hsLoad(); store.acts.length = 0;
    let h = F.hsRowOff({ mode: 'work', rowOpen: 'hosts' });
    ok(h.includes('不開(看不到也碰不到任何主機)') && h.includes('這一版還沒有:別的模式還不能另外開主機') && !h.includes('<button') && !h.includes('點一下開') && !h.includes('ct-a'), 'reason: s1d_hosts_off_row ' + h);
    ok(h.includes('只檢查連線的伺服器(不能勾給夥伴):web-1'), 'reason: hs_off_server_not_named');
    ok(store.acts.every(([a]) => /_list$|_candidates$/.test(a)), 'reason: s1d_hosts_off_sends');
    ok(!/要管就先在「伺服器」加|under “Servers” first|「サーバー」でホストとして|「서버」에서 호스트로/.test(ws), 'reason: hs_test_no_points_to_server');
    store.reply.managed_host_list = { hosts: [{ id: 'x1', name: 'lap', kind: 'laptop', addr: '10.0.0.9', port: 22, user: 'u' }, { id: 'x2', name: 'nok', addr: '10.0.0.7', port: 22, user: 'u' }, ct, sv] }; await F.hsLoad();
    const on = F.hsRow({ mode: 'host', hosts: [] });
    ok(on.includes('data-hspick="h1"') && !on.includes('data-hspick="x1"') && !on.includes('data-hspick="x2"') && !on.includes('data-hspick="s1"'), 'reason: hs_only_test_containers_offered');
    ok(on.includes('<div class="aplab apgold">測試容器</div>') && !on.includes('<div class="aplab apgold">伺服器</div>'), 'reason: hs_group_title ' + on.slice(0, 600));
    store.reply.managed_host_list = keepList; await F.hsLoad(); }
  ok(ws.includes("S.pt.seat = S.add.mineSeat; S.pt.seatMsg = null;") && ws.includes("<div class=\"aplab\">套用我的權限模板</div>${ptSeatBox(x) || "), 'reason: s1d_mine_wired');
  ok(ws.includes("${why}${svl}`);") && ws.includes("${rows}${svl}${rl}${form}${hsTestChips()}") && ws.includes("if (x.closest('[data-hstest]')) { S.add.hsOffMsg = thX().testNo; return render(); }") && !ws.includes('猜 managed_host_list'), 'reason: s1f_hosts_groups');
  // IFACE-page2 r2 C(3e53b 04:03):host_addr_refused 的 reason 寫出來、拿掉回 stopped 數、做過什麼(managed_host_log,只在 version.acts 有才讀)
  { const ae = (code, reason) => Object.assign(new Error(code), { status: 400, code: '', body: { error: { code, reason } } });
    ok(F.hsWhy(ae('host_addr_refused', 'this_computer')) === '這個位址不能加:這台電腦自己' && F.hsWhy(ae('host_addr_refused', 'weird')) === F.HS_WHY.host_addr_refused && /OpenSSH/.test(F.hsWhy(ae('host_ssh_missing'))) && /主機驗證沒過/.test(F.hsWhy(ae('host_verify_failed'))), 'reason: hs_r2_errors');
    // c2f0b B3 第 1–3 顆(3927a323ce):後端回 {code: conflict…, reason};每個原因都有白話、不露英文
    { const be = (code, reason) => Object.assign(new Error('x'), { status: 409, code, reason, body: { code, reason } });
      const R = ['page_only', 'host_page_only', 'host_seat_alone', 'handoff_target_pending', 'write_failed', 'remove_failed', 'kind', 'add_body', 'remove_body', 'store', 'no_home', 'system_dir_unreadable', 'keygen_failed', 'key_unsafe', 'bad_public_key', 'partner_key_half', 'host_not_in_list', 'host_addr_refused', 'host_name_taken', 'host_unknown', 'host_key_unreachable', 'host_verify_failed'];
      const bad = R.filter((r) => { const w = F.hsWhy(be('conflict', r)); return !w || w === 'x' || /[a-z]{4,}_/.test(w) || w !== F.HS_WHY[r]; });
      ok(!bad.length, 'reason: hs_b3_reasons_have_words ' + bad.join(','));
      ok(ws.includes("    if (A.mode === 'host' && (hoPath || mpPath)) { A.msg = HS_WHY.host_seat_alone; A.err = true; return render(); }") && (() => { const d0 = ws.indexOf('  async function doAdd('), d = ws.slice(d0, ws.indexOf('\n  }\n', d0)); return d.indexOf("if (A.mode === 'host' && (hoPath || mpPath))") > 0 && d.indexOf("if (A.mode === 'host' && (hoPath || mpPath))") < d.indexOf("const r = await fingerAct('seat_open'"); })(), 'reason: hs_b3_host_seat_no_handoff');
      ok(F.HS_WHY.host_name_taken === '這台已經交給一位夥伴了' && F.HS_WHY.host_key_unreachable === '用你的登入連那台沒有回應' && /不會覆蓋/.test(F.HS_WHY.partner_key_half) && /內建頁/.test(F.HS_WHY.host_page_only) && !/終端機/.test(JSON.stringify(F.HS_WHY)), 'reason: hs_b3_words_match_backend'); }
    store.reply.managed_host_list = { hosts: [{ kind: 'test_container', id: 'h1', name: '測試機', addr: '10.0.0.5', port: 22, user: 'ops', hostkey_sha256: 'SHA256:abc' }] }; await F.hsLoad();
    store.reply.managed_host_remove = { done: true, stopped: 2 }; await F.hsClick(mk('[data-hsdel]', { hsdel: 'h1' })); await F.hsClick(mk('[data-hsdelok]', { hsdelok: 'h1' }));
    ok(/正在跑的已停\(2 個\)/.test(S.hs.msg.text), 'reason: hs_r2_stopped');
    store.reply.managed_host_list = { hosts: [{ kind: 'test_container', id: 'h1', name: '測試機', addr: '10.0.0.5', port: 22, user: 'ops' }] }; await F.hsLoad();
    store.reply.managed_host_remove = { done: true, stopped: 0 }; await F.hsClick(mk('[data-hsdel]', { hsdel: 'h1' })); await F.hsClick(mk('[data-hsdelok]', { hsdelok: 'h1' }));
    ok(/當下沒有在跑的/.test(S.hs.msg.text), 'reason: hs_r2_stopped_zero');
    delete store.has.managed_host_log; ok(/連主機做過什麼<\/div><div class="apn">這一版 AIB 還沒有/.test(F.hsLogHtml('seat_h')), 'reason: hs_log_not_gated');
    store.has.managed_host_log = true; store.acts.length = 0; store.reply.managed_host_log = { items: [{ at: '2026-11-23T04:20:00Z', seat_id: 'seat_h', host_id: 'h9', ip_port: '192.0.2.4:22', command: 'uptime <x>', rc: 0, out_bytes: 3, stopped: false }, { at: '2026-11-23T04:21:00Z', host_id: 'h9', command: 'sleep 99', rc: null, stopped: true }] };
    await F.hsLogLoad('seat_h'); const lh = F.hsLogHtml('seat_h');
    ok(store.acts[0][0] === 'managed_host_log' && JSON.stringify(store.acts[0][1]) === '{"seat_id":"seat_h","limit":20}' && lh.includes('uptime &lt;x&gt;') && lh.includes('rc 0') && lh.includes('被停掉') && lh.includes('紀錄,不是防線'), 'reason: hs_log_rows'); }
  ok(ws.includes("${apCmp({ mode: m }, { ro: true })}${m === 'host' ? hsLogHtml(id) : ''}") && ws.includes("if (c === 'host_ssh_missing' || c === 'host_verify_failed') return HS_WHY[c] + '。席沒有開';"), 'reason: hs_r2_wired');
  ok(/if \(A\.mode === 'host' && \(!hsCan\(pv\) \|\| hsWinWait\(\)\)\) A\.mode = 'safe';/.test(ws), 'reason: hs_mode_not_reset');
  ok(ws.includes('危險程度:中</em></button>${hsModeBtn(A, pv) || apHostCard(A, pv)}<button') && /A\.mode !== 'dgrs' && A\.mode !== 'work' && A\.mode !== 'host' && A\.mode !== 'site' \? 'on'/.test(ws) && ws.includes('host: hsCan(pv) && !hsWinWait(), net: pv })}'), 'reason: hs_mode_row'); // 第三顆;能開才換上、對照表那欄才能點
  ok(/\$\{A\.mode === 'host' \? hsRow\(A\) : hsRowOff\(A\)\}\n      \$\{repoBlk\.trim\(\) \? apRow\(A, 'repo', '存哪裡'/.test(ws), 'reason: hs_row_place');
  ok(/if \(body\.mode === 'host'\) \{ const ids = [^\n]*if \(!ids\.length\) \{ A\.busy = false; A\.msg = HS_WHY\.hosts_missing;[^\n]*body\.hosts = ids; \}/.test(ws) && ws.includes("const r = await fingerAct('seat_open', body, (t, sec) => {"), 'reason: hs_open_body');
  ok(/\['可管的主機', Array\.isArray\(b\.hosts\)/.test(ws) && /managed_host_add: \(b\) =>/.test(ws), 'reason: hs_card_words');
  ok(/\.adlg \.adang\.d3\{color:var\(--orange\)\}/.test(read('apps/web/dist/ws.css')), 'reason: hs_css');
  const mainClick = (ws.split('  async function onMainClick(e) {')[1] || '').slice(0, 2400); // fc7f9 12-03:前面多了 data-hkgo / data-tfull 兩行
  // (c) 已配對的頁打開帶 #code 的網址:記下那組碼、橫幅問要不要用它重新配對;按了才丟掉分頁憑證、回配對畫面並把碼填好;按「不用」就收起
  { const src = (ws.match(/\n  const rpCode = [^\n]+/) || [''])[0], mkB = (pre, tok, pair) => { const b = vm.createContext({ S: { pair }, PREFILL: pre, token: () => tok }); vm.runInContext(src + '\nthis.rpCode = rpCode;', b); return b; };
    ok(src && mkB('ABCD-EFGH', 'cred', null).rpCode() === 'ABCD-EFGH' && mkB('ABCD-EFGH', '', null).rpCode() === '' && mkB('', 'cred', null).rpCode() === '' && mkB('ABCD-EFGH', 'cred', { view: 'code' }).rpCode() === '', 'reason: repair_code_only_when_paired_and_link_has_code');
    { const b = mkB('ABCD-EFGH', 'cred', null); b.rpCode(); b.S.repairCode = ''; ok(b.rpCode() === '', 'reason: repair_code_dismissed_stays_dismissed'); }
    ok(ws.includes("`<div class=\"banner newver\" role=\"status\">${esc(rpW('got'))}<button type=\"button\" class=\"k g\" data-repaircode=\"1\">${esc(rpW('use'))}</button><button type=\"button\" class=\"k\" data-repairno=\"1\">${esc(rpW('no'))}</button></div>`" ) && ws.includes('rpCode() && SHORTCUT_PAIR ?'), 'reason: repair_banner_missing');
    ok(ws.includes("    if (x.closest('[data-repaircode]')) { const nc = rpCode(); S.repairCode = ''; if (!nc) return render(); dropToken(); S.paired = false; S.pair = { view: 'code', code: nc, msg: rpW('fill') }; return render(); }") && ws.includes("    if (x.closest('[data-repairno]')) { S.repairCode = ''; return render(); }"), 'reason: repair_banner_buttons_not_wired');
    ok(ws.includes("    else if (typeof token === 'function' && token()) { S.repairCode = nc; render(); }\n  });"), 'reason: repair_code_on_hashchange_when_paired'); }
  // 08de5 r3 §7:pair_carried 在共用的 errText 一處接住(三十幾個 act 各自的錯誤表都會落到它)⇒ 白話 + 頂部橫幅〔重新配對〕;形狀是 403 {code: forbidden, reason: pair_carried}
  { const a = ws.indexOf('  function errText0(e) {'), b = ws.indexOf('\n    if (gateWhy(e)) return gateWhy(e);', a), box = vm.createContext({ S: {}, rpW: (k) => 'W:' + k });
    vm.runInContext(ws.slice(a, b) + '\n    return "other"; }\nthis.f = errText0;', box);
    ok(box.f({ status: 403, body: { code: 'forbidden', reason: 'pair_carried' } }) === 'W:carried' && box.S.pairCarried === true, 'reason: pair_carried_caught_in_one_place');
    box.S.pairCarried = false; ok(box.f({ reason: 'pair_carried' }) === 'W:carried' && box.f({ body: { error: { reason: 'pair_carried' } } }) === 'W:carried', 'reason: pair_carried_all_shapes');
    box.S.pairCarried = false; ok(box.f({ status: 403, body: { code: 'pair_carried', message: 'x', request_id: 'r' } }) === 'W:carried' && box.S.pairCarried === true && box.f({ code: 'pair_carried' }) === 'W:carried' && box.f({ body: { error: { code: 'pair_carried' } } }) === 'W:carried', 'reason: pair_carried_in_code_field_too');
    box.S.pairCarried = false; ok(box.f({ status: 403, body: { code: 'forbidden', reason: 'page_only' } }) === 'other' && box.S.pairCarried === false, 'reason: page_only_is_not_pair_carried');
    ok(ws.includes("${S.pairCarried && !S.pair ? `<div class=\"banner newver\" role=\"status\">${esc(rpW('carried'))}<button type=\"button\" class=\"k g\" data-repair=\"1\">${esc(rpW('again'))}</button></div>` : ''}") && ws.includes("if (x.closest('[data-repair]')) { dropToken(); S.paired = false; S.pairCarried = false; S.pair = { view: 'code' }; return render(); }"), 'reason: pair_carried_banner_missing'); }
  ok(mainClick.includes("if (x.closest('[data-hspublic],[data-hspubcopy]') && await hsClick(x)) return;"), 'reason: partner_public_click_not_wired');
  ok(/if \(x\.closest\('\[data-hspick\],\[data-hsnew\],\[data-hsno\],\[data-hsok\],\[data-hsdel\],\[data-hsdelno\],\[data-hsdelok\],\[data-hsrdel\],\[data-hsrdelno\],\[data-hsrdelok\],\[data-hscopy\],\[data-srvnew\],\[data-hsx\],\[data-hschk\]'\) && await hsClick\(x\)\) return;/.test(mainClick), 'reason: hs_click_not_wired');
  ok(/if \(x\.closest\('\[data-ptnew\],\[data-ptfine\],\[data-ptedit\],\[data-ptdel\],\[data-ptdelno\],\[data-ptdelok\],\[data-ptbase\],\[data-ptit\],\[data-ptno\],\[data-ptok\],\[data-ptpick\],\[data-ptsa\],\[data-ptap\],\[data-ptrv\]'\) && await ptClick\(x\)\) return;/.test(mainClick), 'reason: pt_click_not_wired');
})();

// 08de5 11-25 grok L1(Andy 接受):品牌說明與開席前的摘要都寫明 grok 安全席仍可搜尋 X、關不掉
{
  const sum = (ws.split('  function apSum(A, pv) {')[1] || '').slice(0, 700);
  ok(/const GROK_X = 'Grok 安全席仍可搜尋 X\(關不掉\)';/.test(ws) && /grok: '[^']*' \+ GROK_X \+/.test(ws), 'reason: grok_x_search_unsaid_in_brand');
  ok(sum.includes("${pv.key === 'grok' ? ' · ' + GROK_X : ''}"), 'reason: grok_x_search_unsaid_before_open');
}
// 08de5 11-25(ebab8 q_17279e54):Copilot 用登入、不用金鑰;品牌說明與「怎麼登入」都這樣寫,不叫人填金鑰
{
  ok(/const COPILOT_LOGIN = '用 GitHub 帳號登入,不用金鑰';/.test(ws) && /copilot: '[^']*' \+ COPILOT_LOGIN \}/.test(ws), 'reason: copilot_key_wording_in_brand');
  // fc7f9 合第六版試用(ebab8 03:36):Andy 11-26 02:0x「不叫人去終端機」⇒ 沒登入改接頁面的重新登入卡,不再有「終端機打 copilot login」那行;要守的是不叫人填金鑰
  ok(!/終端機打 (copilot|codex|claude)/.test(ws) && ws.includes("const RELOG_NAME = { claude: 'Claude', codex: 'Codex', grok: 'Grok', copilot: 'Copilot', agy: 'Antigravity' };"), 'reason: copilot_key_wording_in_login');
  ok(!/COPILOT_GITHUB_TOKEN|GITHUB_COPILOT_TOKEN|api-key-copilot/.test(ws), 'reason: page_asks_copilot_key');
}
// c2f0b IFACE-provider-lifecycle §5b:開席被拒三個碼 = 這是什麼 + 怎麼辦 + 鈕(verify_failed / unmeasured 接 provider_install、path_linked 只說明),四語、沒有「略過照開」
lateChecks.push((async () => {
  const a = ws.indexOf('  const OPEN_RF = {'), b = ws.indexOf('  function addErr(e) {', a), src = a >= 0 && b > a ? ws.slice(a, b) : '';
  const E = (x) => String(x).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/"/g, '&quot;'), sent = [];
  const c = vm.createContext({ S: { add: null }, esc: E, render: () => {}, lang: 'zh-TW', has: true, lcName: (k) => 'N:' + k, lcWhy: (code, n) => 'LW:' + code + ':' + n, lcLoad: async () => null,
    rgCode: (e) => String((e && (e.reason || e.code)) || ''), fingerAct: async (t, body) => { sent.push([t, JSON.stringify(body)]); if (c.fail) throw { reason: 'lifecycle_offline' }; return { ok: true }; } });
  vm.runInContext('const askLang = () => lang; const lcHas = (k) => has && k === "provider_install";\n' + src + '\nthis.F = { rfHtml, rfFix, rfOwn, OPEN_RF };', c);
  const F = c.F, A = (code) => (c.S.add = { refuse: { code, provider: 'claude' } });
  ok(src.length > 2000, 'reason: rf_block_found');
  let h = F.rfHtml(A('lifecycle_verify_failed'));
  ok(h === '<div class="aerr" role="alert"><b>AIB 放好的 AI 程式被改過,跟量過的那份不一樣,為了安全不開這一席。</b> 按「重新安裝」,AIB 會重新下載、驗過再放好;若重裝後仍是這個錯,是開席設定指錯了,請聯絡我們協助重設。<div class="afoot"><button type="button" class="go" data-addrfx="1" >重新安裝</button></div></div>', 'reason: rf_verify_failed_zh ' + h);
  h = F.rfHtml(A('provider_unmeasured')); ok(h.includes('不在 AIB 驗過的清單上') && h.includes('請聯絡我們協助') && !h.includes('<button'), 'reason: rf_unmeasured_no_button_until_reset ' + h);
  h = F.rfHtml(A('provider_path_linked')); ok(h.includes('被換成了連結(symlink / junction)') && !/捷徑|shortcut|ショートカット|바로 가기/.test(src) && h.includes('搬回來或請我們協助') && !h.includes('<button'), 'reason: rf_path_linked_no_button ' + h);
  ok(!/略過|照開|Skip|skip|スキップ|건너/.test(src), 'reason: rf_no_skip_button');
  for (const x of ['constructor', 'done', 'busy', 'zz', null]) ok(F.rfHtml(A(x)) === '', 'reason: rf_unknown_code_nothing ' + x);
  c.has = false; ok(!F.rfHtml(A('lifecycle_verify_failed')).includes('<button'), 'reason: rf_no_button_without_act'); c.has = true;
  for (const [l, w] of [['en', '>Reinstall</button>'], ['ja', '>再インストール</button>'], ['ko', '>다시 설치</button>']]) { c.lang = l; const x = F.rfHtml(A('lifecycle_verify_failed')); ok(x.includes(w) && !/[一-鿿]{4}/.test(x.replace(/<[^>]+>/g, '').replace(/[ぁ-んァ-ヶー]/g, '')) === (l !== 'ja'), 'reason: rf_4lang ' + l + ' ' + x); }
  c.lang = 'zh-TW';
  ok(['en', 'ja', 'ko'].every((l) => Object.keys(F.OPEN_RF[l]).join() === Object.keys(F.OPEN_RF['zh-TW']).join()), 'reason: rf_4lang_same_keys');
  A('provider_unmeasured'); await F.rfFix(); ok(sent.length === 0, 'reason: rf_unmeasured_no_fix ' + JSON.stringify(sent));
  A('lifecycle_verify_failed'); await F.rfFix(); ok(sent.length === 1 && sent[0][0] === 'provider_install' && sent[0][1] === '{"provider":"claude"}' && c.S.add.refuse.done === true && F.rfHtml(c.S.add).includes('裝好了,再按一次「開」。') && !F.rfHtml(c.S.add).includes('<button'), 'reason: rf_fix_installs_provider_only ' + JSON.stringify(sent));
  A('provider_path_linked'); await F.rfFix(); ok(sent.length === 1, 'reason: rf_path_linked_no_fix');
  c.fail = true; A('lifecycle_verify_failed'); await F.rfFix(); ok(c.S.add.refuse.err === 'LW:lifecycle_offline:N:claude' && !c.S.add.refuse.done, 'reason: rf_fix_error_said ' + JSON.stringify(c.S.add.refuse));
  ok(ws.includes("      else if (rfOwn(rgCode(e))) { A.refuse = { code: rgCode(e), provider: A.provider }; A.msg = ''; A.err = true; A.key = idem(); }") && ws.includes("A.grp = null; A.refuse = null; render();") && ws.includes('${rfHtml(A)}') && ws.includes("if (S.add && x.closest('[data-addrfx]')) { rfFix(); return; }"), 'reason: rf_wired');
})());

// c2f0b 03:31:開席設定卡頂端照 GET /api/v1/owner-check 的 class 寫這台是哪一種;頁面照 class 選字、不印 words;no_hello / unknown 出設 PIN 三步 + 重新檢查(再 GET 一次)
lateChecks.push((async () => {
  const a = ws.indexOf('  const OC_CLASSES = ['), b = ws.indexOf('  async function spLoad() {', a), src = a >= 0 && b > a ? ws.slice(a, b) : '';
  const st = {}, gets = [], sent = [], E = (x) => String(x).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/"/g, '&quot;');
  const c = vm.createContext({ S: st, esc: E, render: () => {}, lang: 'zh-TW', soft: (p) => p.catch((e) => (e && e.status === 404 ? null : Promise.reject(e))), get: async (u) => { sent.push(u); const r = gets.shift(); if (r instanceof Error) throw r; return r; } });
  vm.runInContext('const askLang = () => lang;\n' + src + '\nthis.F = { ocLoad, ocHtml, OC_W };', c);
  const F = c.F, load = async (r) => { gets.push(r); await F.ocLoad(); return F.ocHtml(); };
  ok(src.length > 1000, 'reason: oc_block_found');
  let h = await load({ platform: 'windows', class: 'no_hello', class_is_final: false, words: '<b>aibd 的字</b>' });
  ok(sent[0] === '/api/v1/owner-check' && h.startsWith('<div class="occ warn" role="status"><b>這台還沒設 Windows Hello。設一個 PIN,這台就能用 Windows Hello 確認是你本人(不需要指紋或臉部辨識的硬體)。</b><ol class="ocsteps"><li>打開「設定」→「帳戶」→「登入選項」。</li><li>在「PIN (Windows Hello)」按「設定」,照畫面設一個 PIN。</li><li>設好回到這頁按「重新檢查」。</li></ol>') && h.includes('沒有 Windows 登入密碼的話,要先設密碼才能設 PIN。') && h.includes('data-ocre="1" >重新檢查</button>') && !h.includes('aibd 的字'), 'reason: oc_no_hello_pin_steps ' + h);
  h = await load({ platform: 'windows', class: 'unknown' }); ok(h.includes('還不知道這台有沒有設 Windows Hello') && h.includes('ocsteps') && h.includes('data-ocre'), 'reason: oc_unknown_pin_steps');
  h = await load({ platform: 'windows', class: 'not_at_desk' }); ok(h.includes('不在你登入的桌面上') && !h.includes('ocsteps') && h.includes('data-ocre'), 'reason: oc_not_at_desk_recheck');
  h = await load({ platform: 'windows', class: 'hello_hardware' }); ok(h === '<div class="occ" role="status"><b>這台用 Windows Hello 確認是你本人(金鑰存在電腦的安全晶片裡)。</b></div>', 'reason: oc_hello_hardware_plain ' + h);
  // Andy 10:1x B2(c2f0b 10:17):Hello 設好 = hello_key_unknown,每次要本人當下跳 Hello;不提配對金鑰、不出三步與重新檢查
  h = await load({ platform: 'windows', class: 'hello_key_unknown' }); ok(h === '<div class="occ" role="status"><b>這台用 Windows Hello 確認是你本人:每次要你本人時,當下跳一次 Hello。</b></div>', 'reason: oc_b2_hello_key_unknown ' + h);
  ok(!/配對金鑰|pairing key|ペアリング鍵|페어링 키/.test(src), 'reason: oc_b2_no_pairing_key_words');
  h = await load({ platform: 'windows', class: 'hello_software' }); ok(h.includes('沒有安全晶片(TPM)') && !h.includes('高風險') && !h.includes('data-ocre'), 'reason: oc_hello_software');
  for (const r of [{ platform: 'macos', class: null }, { platform: 'macos', class: 'no_hello' }, { platform: 'windows', class: 'constructor' }, { platform: 'windows', class: 'zz' }, null]) { const x = await load(r); ok(x === '', 'reason: oc_nothing_when_not_windows_class ' + JSON.stringify(r)); }
  h = await load(Object.assign(new Error('nf'), { status: 404 })); ok(h === '', 'reason: oc_old_aibd_nothing');
  c.lang = 'en'; h = await load({ platform: 'windows', class: 'no_hello' }); ok(h.includes('<li>Open Settings → Accounts → Sign-in options.</li>') && h.includes('>Check again</button>'), 'reason: oc_en');
  c.lang = 'ja'; h = await load({ platform: 'windows', class: 'no_hello' }); ok(h.includes('PIN を設定すると、このパソコンで Windows Hello による本人確認ができます') && h.includes('<li>Open Settings → Accounts → Sign-in options.</li>') && h.includes('>再確認</button>'), 'reason: oc_ja_steps_fall_back_en');
  c.lang = 'zh-TW';
  ok(ws.includes("<div class=\"apn\">AIB 只開你核准過、這台電腦上真正安裝的 AI 程式。</div>${ocHtml()}${head}") && ws.includes("    const SP = S.sp = S.sp || {};\n    ocLoad();\n") && ws.includes("if (S.add && x.closest('[data-ocre]')) { ocLoad(); return; }"), 'reason: oc_wired');
})());

// AP26 W-7(c2f0b PAGE-WORDS-ap26-c2f0b-1125 r0 §2;ebab8 16:14):aibd 回的碼 → 頁面那一句,12 個碼字字照表;頁面只照碼選字、不顯示請求帶的字;
// unavailable / cancel 只在本人驗證流程用(別的 act 也回 code unavailable,不能被蓋成「不在桌面上」);§1 分類還沒有 ⇒ 照實寫
{
  const a = ws.indexOf('  const OWNER_WHY = {'), b = ws.indexOf('\n  const FP_NO = {', a);
  const src = a >= 0 && b > a ? ws.slice(a, b) : '';
  const mk = (platform, lang) => { const c = vm.createContext({ globalThis: null, navigator: { platform }, askLang: () => lang || 'zh-TW' }); c.globalThis = c; vm.runInContext(src + '\nthis.W = OWNER_WHY; this.WL = OWNER_WHY_L; this.f = ownerWhy;', c); return c; };
  const win = mk('Win32'), mac = mk('MacIntel');
  const want = {
    owner_check_unmeasured: 'Windows Hello 還沒在這台電腦上實測過,高風險動作先不開放。',
    owner_batch_one_at_a_time: '這台每件要分開確認(每件跳一次 Windows Hello),請一件一件按。',
    unavailable: 'AIB 現在不在你登入的桌面上執行(例如從遠端連線啟動),沒辦法跳出確認視窗。請在這台電腦前登入後再按。',
    no_biometry: '這台沒有設定 Windows Hello。',
    cancel: '你按了取消,沒有動任何東西。',
    pair_touch_timeout: '確認視窗等太久沒有回應,沒有動任何東西。可以再按一次。',
    auth_failed: '驗證沒通過,沒有動任何東西。',
    pair_key_weak: '這台的配對金鑰不需要本人就能簽,可能被換過。請重建配對金鑰。',
    pair_key_mismatch: '這台的配對金鑰跟登記的不一樣。請重建配對金鑰。',
    owner_check_key_mismatch: '這台的配對金鑰跟登記的不一樣。請重建配對金鑰。',
    pair_key_missing: '這台還沒有配對金鑰。請先建配對金鑰。',
    pair_touch_not_on_this_system: '這台電腦的系統目前還不支援本人驗證。',
  };
  ok(src.length > 500 && Object.keys(win.W).length === 19, 'reason: ap26_owner_words_table_size ' + (src ? Object.keys(win.W).length : 'none'));
  for (const [k, v] of Object.entries(want)) ok((k === 'no_biometry' ? win.f(k).startsWith(v) : win.f(k) === v) && mac.f(k) === v, 'reason: ap26_owner_word ' + k + ' ' + win.f(k));
  // c2f0b 18:03:這個碼只有 macOS 的本人驗證會發(Windows 讀不到指紋時系統自己退到 PIN),所以只核 Mac
  ok(mac.f('owner_check_finger_not_now') === '這台的 Touch ID 現在讀不到(蓋子蓋著,或指紋鍵盤沒接):打開蓋子或接上鍵盤再按一次。', 'reason: ap26_finger_not_now_mac_only ' + mac.f('owner_check_finger_not_now'));
  const weakW = win.f('owner_check_too_weak'), weakM = mac.f('owner_check_too_weak');
  ok(weakW.indexOf('這台的本人驗證方式不夠強,這個動作不開放。') === 0 && weakW.includes('1. 打開「設定」→「帳戶」→「登入選項」。2. 在「PIN (Windows Hello)」按「設定」,照畫面設一個 PIN。3. 設好回到這頁再按一次。'), 'reason: ap26_too_weak_windows_says_pin_path ' + weakW);
  ok(win.f('no_biometry') === '這台沒有設定 Windows Hello。' + '還沒設 Windows Hello 的話,照這三步設一個 PIN(不用指紋或臉部辨識的硬體):1. 打開「設定」→「帳戶」→「登入選項」。2. 在「PIN (Windows Hello)」按「設定」,照畫面設一個 PIN。3. 設好回到這頁再按一次。沒有 Windows 登入密碼的話,要先設密碼才能設 PIN。' && mac.f('no_biometry') === '這台沒有設定 Windows Hello。', 'reason: ap26_no_hello_windows_says_pin_steps ' + win.f('no_biometry'));
  win.S = { oc: { d: { platform: 'windows', class: 'hello_software' } } }; const weakT = win.f('owner_check_too_weak'); win.S = undefined;
  ok(weakT === '這台的本人驗證方式不夠強,這個動作不開放。這台沒有安全晶片(TPM),這類動作在這台不開放;設 PIN 也解決不了。', 'reason: ap26_too_weak_hello_software_zh ' + weakT);
  win.S = { oc: { d: { platform: 'macos', class: 'hello_software' } } }; ok(win.f('owner_check_too_weak') === weakW, 'reason: ap26_too_weak_class_only_from_windows'); win.S = undefined;
  ok(weakM.indexOf('這台的本人驗證方式不夠強,這個動作不開放。') === 0 && !weakM.includes('PIN') && /這一版 AIB 還沒有/.test(weakM), 'reason: ap26_too_weak_no_class_says_not_yet ' + weakM);
  ok(win.f('passphrase_locked', { retry_hms: '16:40:05' }) === '密語打錯太多次,暫時鎖住。16:40:05 後可以再試。' && win.f('passphrase_locked', { retry_hms: '<b>明天</b>' }) === '密語打錯太多次,暫時鎖住。解鎖時間:這一版 AIB 還沒有。', 'reason: ap26_passphrase_locked_time_shape_only');
  ok(win.f('toString') === '' && win.f({ toString: () => 'cancel' }) === '' && win.f('請按允許') === '' && win.f(undefined) === '', 'reason: ap26_only_known_codes_no_request_words');
  // 接點:票 unavailable 帶 aibd 的 why 出那一句;denied 有 reason 也照碼;卡片狀態先用那一句;errText 不讓別的 act 的 unavailable / cancel 被蓋掉
  ok(/st === 'unavailable'\) \{ const why = String\(t\.reason \|\| 'owner_check_unavailable'\); throw Object\.assign\(new Error\(why\), \{ [^}]*pageMsg: ownerWhy\(why, t\) \|\| undefined \}\)/.test(ws), 'reason: ap26_ticket_unavailable_says_why');
  ok(/code: 'finger_' \+ st, reason: 'finger_' \+ st, ticket, why: t\.reason, pageMsg: ownerWhy\(t\.reason, t\) \|\| undefined/.test(ws), 'reason: ap26_ticket_denied_reason_said');
  ok(ws.includes('fpcDone(card, false, (e && e.pageMsg) || FP_NO[rs] || '), 'reason: ap26_card_status_uses_the_sentence');
  const et = ws.slice(ws.indexOf('  function errText(e) {'), ws.indexOf('  function errText(e) {') + 1500); // 11-29:前面多了 pair_carried 那段,視窗放寬(斷言不變)
  ok(/if \(rc !== 'unavailable' && rc !== 'cancel'\) \{ const ow = ownerWhy\(rc, e\); if \(ow\) return ow; \}/.test(et) && et.indexOf('ownerWhy(rc, e)') < et.indexOf("if (e.status === 0) return '連不上 AIB';"), 'reason: ap26_errtext_owner_codes_not_generic_unavailable');
  // 四語(ebab8 11-26 00:35;Andy 定「本人驗證」「配對金鑰」,其餘照 RETRO-fc7f9-1126 §0.2):每語每條逐字核;少一語、少一條或多一條都紅。
  // ja / ko 是提案字(未核);Windows / Apple 介面原名(unavailable、finger_not_now、pin)ja / ko 不給 ⇒ 退英文,不猜
  const WANT_L = {
    en: {
      owner_check_too_weak: "This computer's owner verification is not strong enough, so this action is not available.",
      owner_check_unmeasured: "Windows Hello has not had an on-device check on this computer yet, so high-risk actions are not available for now.",
      owner_batch_one_at_a_time: "On this computer each item has to be confirmed separately (Windows Hello asks once per item); please do them one at a time.",
      unavailable: "AIB is not running on the desktop you signed in to (for example, it was started from a remote connection), so it cannot show the confirmation window. Sign in at this computer and press again.",
      no_biometry: "Windows Hello is not set up on this computer.",
      cancel: "You pressed Cancel. Nothing was changed.",
      pair_touch_timeout: "The confirmation window got no answer for too long. Nothing was changed. You can press again.",
      auth_failed: "The check did not pass. Nothing was changed.",
      pair_key_weak: "This computer's pairing key can sign without the owner, so it may have been replaced. Make a new pairing key.",
      pair_key_mismatch: "This computer's pairing key is not the one on record. Make a new pairing key.",
      owner_check_key_mismatch: "This computer's pairing key is not the one on record. Make a new pairing key.",
      pair_key_missing: "This computer has no pairing key yet. Make a pairing key first.",
      pair_touch_not_on_this_system: "This computer's system does not support owner verification yet.",
      passphrase_locked: "The passphrase was wrong too many times, so it is locked for now.",
      owner_check_finger_not_now: "Touch ID on this computer can't be read right now (the lid is closed, or the Magic Keyboard with Touch ID is not connected). Open the lid or connect the keyboard and press again.",
      policy_no_native: "No usable AI program was found on this computer, so no setup was written. Install it with the official installer, then press “重新找” (Find again).",
      policy_exists: "This computer's seat-opening security setting is already set, and AIB won't change it.",
      policy_write_failed: "AIB could not write the seat-opening setup file. Nothing was changed. You can press again.",
      policy_bad_request: "The page sent a request in the wrong format. Nothing was changed. Reload the page and try again.",
      pin: "If Windows Hello is not set up yet, set up a PIN in three steps (no fingerprint or face hardware needed): 1. Open Settings → Accounts → Sign-in options. 2. Under PIN (Windows Hello), press Set up and follow the screens. 3. Come back to this page and press again. If this computer has no Windows sign-in password, set one first.",
      class_na: "Which kind of owner verification this computer has, and how to make it stronger: This version of AIB doesn't have this yet.",
      no_tpm: "This computer has no security chip (TPM), so this kind of action is not available here; setting a PIN will not change that.",
      lock_at: "You can try again after {t}.",
      lock_na: "When it unlocks: This version of AIB doesn't have this yet.",
    },
    ja: {
      owner_check_too_weak: "このパソコンの本人確認の方式が十分に強くないため、この操作は使えません。",
      owner_check_unmeasured: "Windows Hello はまだこのパソコンで実測していないため、高リスクの操作は今は使えません。",
      owner_batch_one_at_a_time: "このパソコンでは 1 件ずつ確認が必要です(1 件ごとに Windows Hello が表示されます)。1 件ずつ押してください。",
      no_biometry: "このパソコンには Windows Hello が設定されていません。",
      cancel: "キャンセルを押しました。何も変更していません。",
      pair_touch_timeout: "確認ウィンドウが長いあいだ応答しませんでした。何も変更していません。もう一度押せます。",
      auth_failed: "認証が通りませんでした。何も変更していません。",
      pair_key_weak: "このパソコンのペアリングキーは本人なしで署名できるため、差し替えられた可能性があります。ペアリングキーを作り直してください。",
      pair_key_mismatch: "このパソコンのペアリングキーが登録済みのものと違います。ペアリングキーを作り直してください。",
      owner_check_key_mismatch: "このパソコンのペアリングキーが登録済みのものと違います。ペアリングキーを作り直してください。",
      pair_key_missing: "このパソコンにはまだペアリングキーがありません。先にペアリングキーを作ってください。",
      pair_touch_not_on_this_system: "このパソコンのシステムはまだ本人確認に対応していません。",
      passphrase_locked: "パスフレーズを何度も間違えたため、一時的にロックされています。",
      policy_no_native: "このパソコンで使える AI プログラム本体が見つからなかったため、設定は書いていません。公式インストーラーで入れてから「重新找」(再検索)を押してください。",
      policy_exists: 'このパソコンの席を開く安全設定はすでに設定済みで、AIB は変更しません。',
      policy_write_failed: "AIB は AI の席を開く設定ファイルに書き込めませんでした。何も変更していません。もう一度押せます。",
      policy_bad_request: "ページが送ったリクエストの形式が正しくありません。何も変更していません。ページを再読み込みしてから試してください。",
      class_na: "このパソコンの本人確認の種類と強化の方法:この AIB のバージョンにはまだありません。",
      no_tpm: "このパソコンにはセキュリティチップ(TPM)がないため、この種類の操作はここでは使えません。PIN を設定しても変わりません。",
      lock_at: "{t} 以降にもう一度試せます。",
      lock_na: "ロック解除の時刻:この AIB のバージョンにはまだありません。",
    },
    ko: {
      owner_check_too_weak: "이 컴퓨터의 본인 확인 방식이 충분히 강하지 않아 이 작업은 사용할 수 없습니다.",
      owner_check_unmeasured: "Windows Hello를 아직 이 컴퓨터에서 실측하지 않아 고위험 작업은 지금 사용할 수 없습니다.",
      owner_batch_one_at_a_time: "이 컴퓨터에서는 항목마다 따로 확인해야 합니다(항목마다 Windows Hello가 한 번씩 뜹니다). 하나씩 눌러 주세요.",
      no_biometry: "이 컴퓨터에는 Windows Hello가 설정되어 있지 않습니다.",
      cancel: "취소를 눌렀습니다. 아무것도 바꾸지 않았습니다.",
      pair_touch_timeout: "확인 창이 너무 오래 응답하지 않았습니다. 아무것도 바꾸지 않았습니다. 다시 누를 수 있습니다.",
      auth_failed: "인증을 통과하지 못했습니다. 아무것도 바꾸지 않았습니다.",
      pair_key_weak: "이 컴퓨터의 페어링 키는 본인 없이도 서명할 수 있어 바뀌었을 수 있습니다. 페어링 키를 다시 만드세요.",
      pair_key_mismatch: "이 컴퓨터의 페어링 키가 등록된 것과 다릅니다. 페어링 키를 다시 만드세요.",
      owner_check_key_mismatch: "이 컴퓨터의 페어링 키가 등록된 것과 다릅니다. 페어링 키를 다시 만드세요.",
      pair_key_missing: "이 컴퓨터에는 아직 페어링 키가 없습니다. 먼저 페어링 키를 만드세요.",
      pair_touch_not_on_this_system: "이 컴퓨터의 시스템은 아직 본인 확인을 지원하지 않습니다.",
      passphrase_locked: "암호 문구를 너무 많이 틀려 잠시 잠겼습니다.",
      policy_no_native: "이 컴퓨터에서 쓸 수 있는 AI 프로그램 본체를 찾지 못해 설정을 쓰지 않았습니다. 공식 설치 프로그램으로 설치한 뒤 「重新找」(다시 찾기)를 누르세요.",
      policy_exists: '이 컴퓨터의 좌석 열기 보안 설정은 이미 되어 있으며, AIB는 바꾸지 않습니다.',
      policy_write_failed: "AIB가 AI 좌석 열기 설정 파일에 쓰지 못했습니다. 아무것도 바꾸지 않았습니다. 다시 누를 수 있습니다.",
      policy_bad_request: "페이지가 보낸 요청 형식이 올바르지 않습니다. 아무것도 바꾸지 않았습니다. 페이지를 새로 고친 뒤 다시 시도하세요.",
      class_na: "이 컴퓨터의 본인 확인 종류와 강화 방법: 이 버전의 AIB에는 아직 없습니다.",
      no_tpm: "이 컴퓨터에는 보안 칩(TPM)이 없어 이런 작업은 여기서 쓸 수 없습니다. PIN을 설정해도 바뀌지 않습니다.",
      lock_at: "{t} 이후에 다시 시도할 수 있습니다.",
      lock_na: "잠금 해제 시간: 이 버전의 AIB에는 아직 없습니다.",
    },
  };
  const CODES = Object.keys(win.W);
  ok(['en', 'ja', 'ko'].every((l) => win.WL[l] && Object.keys(win.WL[l]).join() === Object.keys(WANT_L[l]).join()) && Object.keys(win.WL).join() === 'en,ja,ko', 'reason: ap26_4lang_tables_same_keys ' + Object.keys(win.WL || {}).map((l) => l + ':' + Object.keys(win.WL[l]).length).join(' '));
  ok(CODES.every((k) => Object.prototype.hasOwnProperty.call(WANT_L.en, k)) && Object.keys(WANT_L.en).length === CODES.length + 5, 'reason: ap26_4lang_en_has_every_code');
  for (const l of ['en', 'ja', 'ko']) for (const [k, v] of Object.entries(WANT_L[l])) ok(win.WL[l][k] === v, 'reason: ap26_4lang_word ' + l + ' ' + k + ' ' + win.WL[l][k]);
  const NO_GUESS = ['unavailable', 'owner_check_finger_not_now', 'pin'];
  ok(['ja', 'ko'].every((l) => NO_GUESS.every((k) => !Object.prototype.hasOwnProperty.call(WANT_L[l], k) && !Object.prototype.hasOwnProperty.call(win.WL[l], k))), 'reason: ap26_4lang_no_guessed_ui_names');
  for (const l of ['en', 'ja', 'ko']) {
    const lw = mk('Win32', l), lm = mk('MacIntel', l), T = WANT_L[l], E = WANT_L.en, sp = l === 'ja' ? '' : ' ';
    for (const k of CODES) {
      if (k === 'owner_check_too_weak' || k === 'passphrase_locked' || k === 'no_biometry') continue;
      const want1 = Object.prototype.hasOwnProperty.call(T, k) ? T[k] : E[k];
      ok(lw.f(k) === want1 && lm.f(k) === want1, 'reason: ap26_4lang_said ' + l + ' ' + k + ' ' + lw.f(k));
    }
    ok(lw.f('owner_check_too_weak') === T.owner_check_too_weak + sp + E.pin, 'reason: ap26_4lang_too_weak_windows ' + l + ' ' + lw.f('owner_check_too_weak'));
    ok(lw.f('no_biometry') === T.no_biometry + sp + E.pin && lm.f('no_biometry') === T.no_biometry, 'reason: ap26_4lang_no_hello_windows_pin ' + l + ' ' + lw.f('no_biometry'));
    ok(lm.f('owner_check_too_weak') === T.owner_check_too_weak + sp + T.class_na, 'reason: ap26_4lang_too_weak_no_class ' + l + ' ' + lm.f('owner_check_too_weak'));
    // f163c DECISION-w2 附條件 1:owner-check 說這台是軟體 Hello(沒 TPM)⇒ too_weak 不接 PIN 三步,說沒安全晶片;no_hello / 沒讀到 class 照舊三步
    lw.S = { oc: { d: { platform: 'windows', class: 'hello_software' } } }; const nt = lw.f('owner_check_too_weak');
    lw.S = { oc: { d: { platform: 'windows', class: 'no_hello' } } }; const nh = lw.f('owner_check_too_weak'); lw.S = undefined;
    ok(nt === T.owner_check_too_weak + sp + T.no_tpm && !nt.includes('PIN (Windows Hello)') && nh === T.owner_check_too_weak + sp + E.pin, 'reason: ap26_too_weak_hello_software_no_pin ' + l + ' ' + nt);
    ok(lw.f('passphrase_locked', { retry_hms: '16:40:05' }) === T.passphrase_locked + sp + T.lock_at.replace('{t}', '16:40:05') && lw.f('passphrase_locked', { body: { retry_hms: '$&<b>' } }) === T.passphrase_locked + sp + T.lock_na, 'reason: ap26_4lang_passphrase_tail ' + l + ' ' + lw.f('passphrase_locked', { retry_hms: '16:40:05' }));
    ok(lw.f('toString') === '' && lw.f('constructor') === '' && lw.f('pin') === '' && lw.f('class_na') === '', 'reason: ap26_4lang_only_known_codes ' + l);
  }
  // 中文頁(瀏覽器中文或不認得的語言)維持中文
  ok(mk('Win32', 'zh-TW').f('cancel') === '你按了取消,沒有動任何東西。' && mk('MacIntel').f('pair_key_missing') === '這台還沒有配對金鑰。請先建配對金鑰。', 'reason: ap26_4lang_zh_stays_zh');
  ok(ws.includes("const L = typeof askLang === 'function' ? askLang() : 'zh-TW'"), 'reason: ap26_4lang_same_lang_as_ask');
}
// c2f0b dc4e963b56:unsigned 那列「重新安裝」只送 provider_install {provider},一次一個,只認 found 裡真的是 unsigned 的名字,錯了照 lcWhy 寫在那列,完後重讀
lateChecks.push((async () => {
  const a = ws.indexOf('  async function spFix(k) {'), b = ws.indexOf('  async function spInit() {', a), src = a > 0 && b > a ? ws.slice(a, b) : '';
  const sent = [], c = vm.createContext({ S: { sp: { d: { found: [{ name: 'claude', kind: 'unsigned', path: '/x' }, { name: 'codex', kind: 'native', path: '/y' }] } } }, render: () => {}, has: true, fail: false, loads: 0,
    lcHas: (t) => c.has && t === 'provider_install', spFound: (d) => d.found, lcWhy: (code, n) => 'LW:' + code + ':' + n, lcName: (k) => 'N:' + k, rgCode: (e) => e.reason, lcLoad: async () => { c.loads++; }, spLoad: async () => { c.loads++; },
    fingerAct: async (t, body) => { sent.push(t + ' ' + JSON.stringify(body)); if (c.fail) throw { reason: 'lifecycle_offline' }; return { ok: true }; } });
  vm.runInContext(src + '\nthis.spFix = spFix;', c);
  ok(src.length > 200, 'reason: sp_fix_found');
  await c.spFix('codex'); await c.spFix('nope'); await c.spFix(''); c.has = false; await c.spFix('claude'); c.has = true;
  ok(sent.length === 0, 'reason: sp_fix_only_unsigned_with_act ' + sent.join('|'));
  await c.spFix('claude'); ok(sent.join('|') === 'provider_install {"provider":"claude"}' && c.S.sp.fix === '' && c.loads === 2, 'reason: sp_fix_sends_install_then_reloads ' + sent.join('|'));
  c.fail = true; await c.spFix('claude'); ok(c.S.sp.fixErr.claude === 'LW:lifecycle_offline:N:claude', 'reason: sp_fix_error_on_row');
  c.S.sp.fix = 'claude'; c.fail = false; const n = sent.length; await c.spFix('claude'); ok(sent.length === n, 'reason: sp_fix_one_at_a_time');
  ok(ws.includes("{ const sf = S.add && x.closest('[data-spfix]'); if (sf) { spFix(sf.dataset.spfix); return; } }"), 'reason: sp_fix_click_wired');
})());
// 「能改程式」開關(c2f0b ef615567db;3e53b PRE-READ-dgrs-switch D6 / D7;ebab8 21:51 客戶 Windows):紅字後接按這裡打開(本人確認);開著照實寫 + 關鈕(env 開的不出);沒本人確認照實寫
lateChecks.push((async () => {
  const a = ws.indexOf('  // 「能改程式」開關(c2f0b'), b = ws.indexOf('  // 新增視窗裡的重新登入', a), src = a > 0 && b > a ? ws.slice(a, b) : '';
  const E = (x) => String(x).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/"/g, '&quot;'), sent = [];
  const c = vm.createContext({ S: { add: null }, esc: E, render: () => {}, acts: ['dgrs_switch_status', 'dgrs_switch_set'], win: true, st: null, fail: null, errText: (e) => 'ET:' + (e && e.reason),
    hasAct: (t) => c.acts.includes(t), fpWin: () => c.win, rgCode: (e) => String((e && e.reason) || ''),
    act: async (t, b) => { sent.push(['act', t, JSON.stringify(b)]); if (t === 'dgrs_switch_status') return c.st; if (c.fail) throw c.fail; return { done: true }; },
    fingerAct: async (t, b) => { sent.push(['finger', t, JSON.stringify(b)]); if (c.fail) throw c.fail; return { done: true, on: true }; } });
  vm.runInContext(src + '\nthis.F = { dgLoad, dgHtml, dgSet };', c);
  const F = c.F; ok(src.length > 1500, 'reason: dg_block_found');
  const off = { on: false, source: '', can_on: true, can_off: false, owner_check: true };
  c.st = off; await F.dgLoad(); ok(sent.length === 1 && sent[0][1] === 'dgrs_switch_status' && c.S.dg.d === off, 'reason: dg_status_read');
  const need = { mode: 'dgrs', dgNeed: true };
  let h = F.dgHtml(need); ok(h.includes('打開後,AI 可以在這台電腦執行指令、改檔案、連你的主機。') && h.includes('data-dgon="1"') && h.includes('>按這裡打開(會跳出 Windows Hello 確認)</button>'), 'reason: dg_off_button_after_red ' + h);
  c.win = false; ok(F.dgHtml(need).includes('>按這裡打開(會跳出 本人確認視窗 確認)</button>') && !/指紋|Touch ID/.test(F.dgHtml(need)), 'reason: dg_off_button_mac_words'); c.win = true;
  ok(F.dgHtml({ mode: 'dgrs' }) === '' && F.dgHtml({ mode: 'safe', dgNeed: false }) === '', 'reason: dg_nothing_without_refusal');
  c.acts = ['dgrs_switch_status']; ok(!F.dgHtml(need).includes('data-dgon'), 'reason: dg_no_button_without_set_act'); c.acts = ['dgrs_switch_status', 'dgrs_switch_set'];
  c.S.dg.d = { on: false, can_on: false, owner_check: false }; h = F.dgHtml(need); ok(h.includes('這台沒有本人確認,不能從網頁打開。') && !h.includes('data-dgon'), 'reason: dg_no_owner_check_says_so ' + h);
  c.S.dg.d = { on: true, source: 'page', can_off: true }; h = F.dgHtml({ mode: 'dgrs' }); ok(h.includes('這台已開「能改程式」。') && h.includes('data-dgoff="1"') && F.dgHtml({ mode: 'safe' }) === '', 'reason: dg_on_says_so_with_off ' + h);
  c.S.dg.d = { on: true, source: 'env', can_off: true }; ok(F.dgHtml({ mode: 'dgrs' }).includes('這台已開「能改程式」。') && !F.dgHtml({ mode: 'dgrs' }).includes('data-dgoff'), 'reason: dg_env_on_no_off_button');
  ok(F.dgHtml({ mode: 'dgrs' }).includes('這是用 AIB 的環境設定打開的,網頁關不掉。'), 'reason: dg_env_says_page_cannot_turn_off'); c.S.dg.d = { on: true, source: 'page', can_off: true }; ok(!F.dgHtml({ mode: 'dgrs' }).includes('網頁關不掉'), 'reason: dg_page_on_no_env_words');
  c.S.dg.d = { on: true, source: 'page', can_off: false }; ok(!F.dgHtml({ mode: 'dgrs' }).includes('data-dgoff'), 'reason: dg_off_only_when_can_off');
  // 開走本人確認、只送 on;成功清掉開席紅字;關不走本人確認
  sent.length = 0; c.S.dg = { d: off }; c.S.add = { dgNeed: true, msg: '這台還沒開「能改程式」的開關', err: true };
  await F.dgSet(true); ok(sent[0] && sent[0].join(' ') === 'finger dgrs_switch_set {"on":true}' && c.S.add.dgNeed === false && c.S.add.msg === '' && c.S.dg.msg.text === '已打開「能改程式」,再按一次「開」。', 'reason: dg_on_uses_owner_check_only_on ' + JSON.stringify(sent));
  sent.length = 0; await F.dgSet(false); ok(sent[0] && sent[0].join(' ') === 'act dgrs_switch_set {"on":false}' && !sent.some((x) => x[0] === 'finger'), 'reason: dg_off_no_owner_check ' + JSON.stringify(sent));
  c.fail = { reason: 'owner_check_unavailable' }; await F.dgSet(true); ok(c.S.dg.msg.bad && c.S.dg.msg.text === '這台沒有本人確認,不能從網頁打開。', 'reason: dg_owner_check_unavailable_words');
  c.fail = { reason: 'cancel' }; c.S.add = { dgNeed: true, msg: 'x', err: true }; await F.dgSet(true); ok(c.S.dg.msg.text === '沒有打開:ET:cancel' && c.S.add.dgNeed === true, 'reason: dg_on_fail_keeps_refusal'); c.fail = null;
  c.S.dg.busy = true; sent.length = 0; await F.dgSet(true); ok(sent.length === 0, 'reason: dg_one_at_a_time'); c.S.dg.busy = false;
  c.acts = []; c.S.dg = { d: off }; await F.dgLoad(); ok(c.S.dg === null, 'reason: dg_old_aibd_nothing');
  ok(ws.includes("A.dgNeed = rgCode(e) === 'dgrs_needs_switch';") && ws.includes("${typeof dgHtml === 'function' ? dgHtml(A) : ''}${rfHtml(A)}") && ws.includes("if (S.add && x.closest('[data-dgon]')) { dgSet(true); return; }") && ws.includes("if (S.add && x.closest('[data-dgoff]')) { dgSet(false); return; }"), 'reason: dg_wired');
})());
// 測試機「沒送出:internal」改顯示 aibd 回的 message(c2f0b 21:57)
ok(ws.includes("msg: thErr(c) || (c === 'internal' && m && m !== c ? m : errText(e)), bad: true };"), 'reason: th_internal_shows_message');
// W-10 開席設定引導卡(c2f0b IFACE-w10-session-policy r0 §2):沒設定時取代「開不了任何 AI」;頁面不送名字;連結照實寫還沒有
{
  const a = ws.indexOf('  const SP_INIT = '), b = ws.indexOf('  async function spLoad() {', a);
  const src = a >= 0 && b > a ? ws.slice(a, b) : '';
  const c = vm.createContext({ S: { sp: null }, esc: (x) => String(x).replace(/[&<>"]/g, (ch) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[ch])) });
  vm.runInContext(src + '\nthis.card = spCard; this.need = spNeed; this.found = spFound; this.path = spPath; this.NA = SP_INSTALL_NA; this.npm = spNpm;', c);
  const win = 'C:\\Users\\x\\AppData\\Roaming\\npm\\node_modules\\codex\\codex.cmd';
  const d = { policy: 'missing', programs: [], can_write: true, found: [
    { name: 'claude', kind: 'native', path: 'C:\\Users\\x\\.local\\bin\\claude.exe' },
    { name: 'codex', kind: 'npm', path: win },
    { name: 'gemini', kind: 'not_found', path: '' },
    { name: 'sh', kind: 'interpreter', path: '/bin/sh' },
  ] };
  const h = src ? c.card({ d }) : '';
  ok(/✅ Claude:找到了\(<span class="sppath" title="C:\\Users\\x\\\.local\\bin\\claude\.exe">/.test(h), 'reason: w10_native_row_found_with_path');
  ok(h.includes('⚠️ Codex:這台的是用 npm 裝的,AIB 不能用這種。npm 版其實是用 Node 執行的腳本,檔案任何程式都改得到,AIB 沒辦法確定開的是不是真的 Codex。請改用官方安裝程式(下面的連結),裝好後按「重新找」。'), 'reason: w10_npm_row_says_why_and_what_to_do');
  ok(h.includes('<li>這台電腦還沒裝 gemini。照官方步驟裝好後,回來再按一次。</li>') && h.includes('⚠️ sh:找到的不是程式本體(<span class="sppath" title="/bin/sh">/bin/sh</span>),請用官方安裝程式重裝'), 'reason: w10_not_found_and_not_the_program_rows');
  // c2f0b dc4e963b56 + 20:01 定字:Mac 找到但不是官方簽章(unsigned);沒裝 / 不是官方版 ⇒ 有 provider_install 才給 AIB 自己裝
  { const uf = { policy: 'missing', programs: [], can_write: true, found: [{ name: 'claude', kind: 'unsigned', path: '/Users/x/.local/bin/claude' }, { name: 'codex', kind: 'not_found', path: '' }] };
    const u0 = c.card({ d: uf });
    ok(u0.includes('⚠️ 找到的 Claude 不是官方簽章的版本,可能被換過,為了安全不會用它。請從官方重新安裝。') && !u0.includes('data-spfix') && !u0.includes('data-spok') && u0.includes('這台電腦還沒裝 Codex。照官方步驟裝好後,回來再按一次。'), 'reason: sp_unsigned_row_no_install_act ' + u0);
    c.lcHas = (t) => t === 'provider_install'; c.lcNeeds = (k) => k === 'codex';
    const u1 = c.card({ d: uf });
    ok(u1.includes('⚠️ 找到的 Claude 不是官方簽章的版本,可能被換過,為了安全不會用它。按「重新安裝」,AIB 會改裝官方版。') && u1.includes('<button type="button" class="go" data-spfix="claude" >重新安裝</button>'), 'reason: sp_unsigned_row_reinstall_button ' + u1);
    c.S.sp = { fix: 'claude' }; const ub = c.card({ d: uf }); c.S.sp = null; // f163c 3798e7b4 N1:按下後鈕停用、寫安裝中
    ok(ub.includes('<button type="button" class="go" data-spfix="claude" disabled>安裝中…</button>') && !ub.includes('>重新安裝</button>'), 'reason: sp_unsigned_button_busy ' + ub);
    ok(u1.includes('這台電腦還沒裝 Codex。按下面的「同意並安裝」,AIB 會從官方下載、驗過再放好。'), 'reason: sp_not_found_points_to_install_card');
    c.lcNeeds = () => false; ok(c.card({ d: uf }).includes('這台電腦還沒裝 Codex。照官方步驟裝好後,回來再按一次。'), 'reason: sp_not_found_no_card_falls_back');
    ok(!/Team ID|signer|簽章者/.test(u1), 'reason: sp_unsigned_hides_signer');
    c.lcHas = undefined; c.lcNeeds = undefined; }
  ok(h.indexOf('<h4>還沒設定這台能開哪些 AI</h4>') >= 0 && h.indexOf('AIB 只開你核准過、這台電腦上真正安裝的 AI 程式。') > h.indexOf('<h4>'), 'reason: w10_card_title_then_what_aib_opens');
  ok(h.includes('data-spok="1"') && h.includes('>核准並啟用</button>') && h.includes('data-spre="1"'), 'reason: w10_approve_shown_with_a_native');
  const h2 = src ? c.card({ d: Object.assign({}, d, { can_write: false }) }) : 'data-spok';
  const h3 = src ? c.card({ d: Object.assign({}, d, { found: d.found.filter((f) => f.kind !== 'native') }) }) : 'data-spok';
  ok(!h2.includes('data-spok') && !h3.includes('data-spok') && h2.includes('data-spre="1"'), 'reason: w10_no_approve_without_can_write_and_native');
  // c2f0b IFACE r3:讀不懂的設定檔 aibd 不覆蓋 ⇒ 不出核准鈕、叫人刪檔,路徑用 policy_path
  const pth = 'C:\\ProgramData\\aib\\config\\seats\\v2\\session-policy.json';
  const hi = src ? c.card({ d: Object.assign({}, d, { policy: 'invalid', policy_path: pth }) }) : 'data-spok';
  ok(!hi.includes('data-spok') && hi.includes('data-spre="1"') && hi.includes('這台的開席設定檔讀不懂(<span class="sppath" title="' + pth + '">C:\\ProgramData\\aib\\…\\session-policy.json</span>)。AIB 不會自己蓋掉它;請刪掉這個檔後按「重新找」。'), 'reason: w10_invalid_no_approve_says_delete_file');
  // f163c L1:檔讀得懂但沒有程式 ⇒ 一樣不出鈕,叫人刪檔
  const hl = src ? c.card({ d: Object.assign({}, d, { policy: 'loaded', programs: [], policy_path: '/Users/x/.aib/session-policy.json' }) }) : 'data-spok';
  ok(!hl.includes('data-spok') && hl.includes('這台已經有開席設定(<span class="sppath" title="/Users/x/.aib/session-policy.json">/Users/x/.aib/session-policy.json</span>),但裡面沒有任何程式。要重設,請先刪掉開席設定檔再按「重新找」。'), 'reason: w10_loaded_empty_no_approve_says_delete_file');
  ok(src && c.card({ d: Object.assign({}, d, { policy: 'whatever' }) }).indexOf('data-spok') < 0, 'reason: w10_approve_only_when_missing');
  vm.runInContext('this.nm = spName;', c);
  ok(src && c.nm('toString') === 'toString' && c.nm('claude') === 'Claude' && c.nm('constructor') === 'constructor', 'reason: w10_name_own_keys_only');
  const hn = src ? c.card({ d: { policy: 'invalid', can_write: true, policy_path: 7, found: [] } }) : '(';
  ok(hn.includes('這台的開席設定檔讀不懂。AIB 不會自己蓋掉它') && !hn.includes('data-spok'), 'reason: w10_invalid_without_path');
  ok(c.NA === '官方安裝說明的連結:這一版 AIB 還沒有' && h.includes(c.NA) && !/https?:/.test(h), 'reason: w10_install_link_not_faked');
  const odd = src ? c.found({ found: [{ name: 'x', kind: 'weird', path: '' }, { name: 7, kind: 'native' }, null, { name: '<b>z', kind: 'native', path: '' }] }) : [];
  const ho = src ? c.card({ d: { policy: 'missing', can_write: true, found: [{ name: '<b>z', kind: 'native', path: '' }] } }) : '<b>';
  ok(odd.length === 1 && odd[0].name === '<b>z' && !ho.includes('<b>z') && ho.includes('&lt;b&gt;z'), 'reason: w10_only_iface_shapes_and_escaped');
  ok(src && c.need({ policy: 'missing', programs: ['claude'] }) && c.need({ policy: 'invalid', programs: ['claude'] }) && c.need({ policy: 'loaded', programs: [] }) && !c.need({ policy: 'loaded', programs: ['claude'] }) && !c.need(null), 'reason: w10_card_only_when_missing_invalid_or_empty');
  ok(src && c.path(win) === 'C:\\Users\\x\\…\\codex.cmd' && c.path('/usr/local/bin/claude') === '/usr/local/bin/claude', 'reason: w10_long_path_head_and_file ' + (src && c.path(win)));
  // c2f0b r2 第 5 點:設定載入了、某家是 npm ⇒ 加席選單那家灰掉,原因就是 npm 那句
  if (src) c.S.sp = { d: { policy: 'loaded', programs: ['claude'], found: d.found } };
  ok(src && c.npm('codex') === '這台的是用 npm 裝的,AIB 不能用這種。npm 版其實是用 Node 執行的腳本,檔案任何程式都改得到,AIB 沒辦法確定開的是不是真的 Codex。請改用官方安裝程式(下面的連結),裝好後按「重新找」。' && c.npm('claude') === '', 'reason: w10_npm_brand_reason');
  ok(ws.includes("const npm = !(p && p.open) && typeof spNpm === 'function' && typeof S !== 'undefined' ? spNpm(k) : '';") && ws.includes('const why = (held && held.block) || npm || (!p ?'), 'reason: w10_npm_brand_greyed_in_menu');
  // c2f0b r2 第 3 點:窗字「允許 AIB 在這台開:Claude(完整路徑)」,兩家用、分隔
  ok(ws.includes("session_policy_init: () => ['允許 AIB 在這台開', [['程式', typeof spFound === 'function' && typeof S !== 'undefined' ? spFound(S.sp && S.sp.d).filter((f) => spUsable(f)).map((f) => spName(f.name) + '(' + f.path + ')').join('、') : '', true]"), 'reason: w10_fp_card_same_order_as_window');
  ok(ws.includes("${S.sp && S.sp.d && spNeed(S.sp.d) ? spCard(S.sp) : `<div class=\"apn anext\" role=\"status\">${PV.some((p) => p.nl) ? '先登入下面任一家 AI,就能開始加夥伴。' : '還沒有能開的 AI:照下面任一家的「怎麼辦」弄好,就能開始加夥伴。'}</div>") && !ws.includes('開不了任何 AI,所以不能加席'), 'reason: w10_card_replaces_cannot_open_line');
  ok(ws.includes('const r = await fingerAct(SP_INIT, {});') && ws.includes("const r = await get('/api/v1/session-policy').catch((e) => { SP.err = e && e.status === 404 ? '' : errText(e); return null; });"), 'reason: w10_page_sends_no_names_and_reads_get');
  { // 08de5 20:07:session-policy 要幾秒(三家 codesign);讀的時候說在看、讀不到說原因,404(舊 aibd)才整塊不出
    const a = ws.indexOf('  async function spLoad() {'), b = ws.indexOf('\n  }\n', a) + 4, c = ws.indexOf('  function spAddHtml() {'), d = ws.indexOf('\n  }\n', c) + 4;
    const lx = { S: {}, renders: [], spProgHtml: () => '', ocLoad: () => 0, errText: (e) => 'E:' + e.code, esc: (x) => String(x).replace(/</g, '&lt;'), spWould: () => [], hasAct: () => true, SP_ADD: 'session_policy_add' };
    lx.render = () => lx.renders.push(lx.H()); lx.next = null; lx.get = async () => { const x = lx.next; if (x instanceof Error) throw x; return x; };
    vm.createContext(lx); vm.runInContext(ws.slice(a, b) + ws.slice(c, d) + '\nthis.L = spLoad; this.H = spAddHtml;', lx);
    lateChecks.push((async () => {
      const e403 = Object.assign(new Error('x'), { status: 403, code: 'nope<b>' }); lx.next = e403; await lx.L();
      const busyH = lx.renders[0], errH = lx.H();
      ok(busyH.includes('正在看這台裝了哪些 AI 程式') && errH.includes('讀不到這台的開席設定:E:nope&lt;b>') && errH.includes('data-spre="1"') && !errH.includes('<b>'), 'reason: sp_load_busy_and_err ' + errH);
      lx.next = Object.assign(new Error('nf'), { status: 404, code: 'not_found' }); await lx.L(); ok(lx.H() === '', 'reason: sp_load_404_silent ' + lx.H());
      lx.spWould = (d) => d.would_add; lx.spName = (n) => n; lx.spPath = (p) => p;
      lx.S.sp = { d: { policy: 'loaded', can_add: true, would_add: [{ name: 'grok', path: '/p/grok', signer: 'X' }], signatures_rechecking: true } }; const r1 = lx.H();
      lx.S.sp.d.signatures_rechecking = false; const r2 = lx.H();
      ok(r1.includes('<small>官方簽章(先前確認,重新確認中…)</small>') && r2.includes('<small>官方簽章</small>') && !r2.includes('重新確認中'), 'reason: sp_sig_rechecking_note ' + r1.slice(0, 300));
    })());
  }
  ok(ws.includes('      S.sp = null; spLoad(); if (typeof dgLoad === \'function\') { S.dg = null; dgLoad(); } // W-10') && ws.includes("if (S.add && x.closest('[data-spok]')) { spInit(); return; }") && ws.includes("if (S.add && x.closest('[data-spre]')) { spLoad(); return; }"), 'reason: w10_open_reads_and_buttons_wired');
  const ow = ws.slice(ws.indexOf('  const OWNER_WHY = {'), ws.indexOf('\n  };', ws.indexOf('  const OWNER_WHY = {')));
  ok(ow.includes("policy_no_native: '這台沒找到可以用的 AI 程式本體,沒寫設定。請用官方安裝程式裝好後按「重新找」。'") && ow.includes("policy_exists: '這台的開席安全設定已經設好了,AIB 不會改掉它。'") && ow.includes("policy_write_failed: 'AIB 寫不進開席設定檔,沒有動任何東西。可以再按一次。'") && ow.includes("policy_bad_request: '頁面送出的請求格式不對,沒有動任何東西;請重新整理頁面再試。'"), 'reason: w10_policy_refusals_said');
}
// 登入卡(08de5 SHOT-login-card-*-08de5-1126;DESIGN-login-card-page-fc7f9-1126;Andy 01:04 網址已帶碼就不顯示貼碼):大字碼框、按了才複製、共幾步、有效時間照實寫
const relogChecks = (async () => {
  const a = ws.indexOf('  const RELOG_NAME = '), b = ws.indexOf('  async function relogin(pv) {', a);
  const src = a >= 0 && b > a ? ws.slice(a, b) : '';
  const esc = (x) => String(x).replace(/[&<>"]/g, (ch) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[ch]));
  const css = read('apps/web/dist/ws.css');
  const mk = (platform, clip) => { const c = vm.createContext({ S: { relog: null }, esc, FP_SEE: 'FP', FINGER_GONE: 'FG', render: () => {}, navigator: { platform, clipboard: clip }, errText: () => '' }); c.globalThis = c; vm.runInContext(src + '\nthis.html = relogHtml; this.copy = relogCopy; this.auto = relogAuto; this.card = relogCard;', c); return c; };
  const mac = mk('MacIntel'), win = mk('Win32');
  const dev = (o) => Object.assign({ provider: 'codex', id: 'L1', url: 'https://auth.example.test/device', mode: 'device', dcode: 'WXYZ-1234', msg: '' }, o || {});
  mac.S.relog = dev(); const h = mac.html('codex');
  ok(h.startsWith('<div class="rlc rlc-codex"><div class="rlcband"><span class="rlcmark rlclogo"><img src="data:image/svg+xml;base64,') && h.includes('" alt="" width="56" height="56"></span><b>Codex</b><span class="rlcstep">共 3 步</span></div>') && h.includes('<h4>登入 Codex</h4>') && h.includes('<div class="rlcode" aria-label="登入碼">WXYZ-1234</div>') && h.includes('<button type="button" class="rlccp" data-relogcopy="1">複製碼</button><a class="rlcgo" href="https://auth.example.test/device" target="_blank" rel="noopener noreferrer">打開登入網頁 ↗</a>') && h.includes('<li>到登入網頁的輸入框按 ⌘V 貼上碼</li><li>按授權</li><li>授權完這裡會自己更新</li>'), 'reason: relogcard_code_box_copy_steps ' + h.slice(0, 200));
  // 家別色只認名單裡的家(class 名不拿 provider 原字);名字跳脫
  // 四家標誌 = 官方檔逐位元組(sha256 對 docs/design/BRAND-LOGOS-login-card.md);放在中性深色方塊(.rlclogo),不染家色
  const LOGO_SHA = { codex: '01d158767c4eec0e47bd617e67759c33da0accd1438be1a8d29dfdb99ce87285', copilot: 'ccd84c89b1056345608fc3489357f8acc7397e49a3cdc2d418b6c8016911d47b', claude: '6d53db4be375e899c937c26cf16684a80d6e869b1928d72b37748bef2560e219', grok: '349cb7362ffe9ec76489ace9732255d6fa80f645cb7e172d69d9c126963a0bd2' };
  for (const [pv, want] of Object.entries(LOGO_SHA)) {
    const hl = mac.card(dev({ provider: pv }), pv, ''), m = /<span class="rlcmark rlclogo(?: rlclogo-light)?"><img src="data:image\/svg\+xml;base64,([A-Za-z0-9+/=]+)" alt="" width="(\d+)" height="\2"><\/span><b>/.exec(hl);
    const got = m ? require('crypto').createHash('sha256').update(Buffer.from(m[1], 'base64')).digest('hex') : 'none';
    ok(got === want, 'reason: relogcard_logo_official_bytes ' + pv + ' ' + got);
    // Andy 01:4x 大小:本體長邊 28px;Codex 原檔本體只佔 49.5% ⇒ 整檔 56px
    ok(m && m[2] === ({ codex: '56', grok: '34' }[pv] || '28'), 'reason: relogcard_logo_visible_size ' + pv + ' ' + (m && m[2]));
  }
  ok(mac.card(dev({ provider: 'grok' }), 'Grok', '').includes('<span class="rlcmark rlclogo rlclogo-light"><img') && !mac.card(dev({ provider: 'codex' }), 'Codex', '').includes('rlclogo-light') && /\.rlclogo-light\{background:#fff;/.test(css), 'reason: relogcard_logo_grok_light_square');
  ok(/\.rlclogo\{background:#0c0d10;/.test(css) && !/\.rlclogo\{[^}]*var\(--rl[bi]\)/.test(css), 'reason: relogcard_logo_neutral_square');
  const hb = mac.card(dev({ provider: 'x" onclick="y' }), 'N', ''); ok(hb.includes('<span class="rlcmark">N</span>') && hb.startsWith('<div class="rlc rlc-other">') && !hb.includes('onclick="y'), 'reason: relogcard_brand_class_from_list ' + hb.slice(0, 60));
  ok(h.includes('<div class="rlcfoot"><span>登入存在這台 Codex 自己的登入設定(夥伴讀的同一處)</span><span class="rlct">有效時間:這一版 AIB 還沒給</span></div>') && !h.includes('已複製'), 'reason: relogcard_ttl_not_given_and_not_copied_unasked');
  win.S.relog = dev(); ok(win.html('codex').includes('<li>到登入網頁的輸入框按 Ctrl+V 貼上碼</li>'), 'reason: relogcard_windows_says_ctrl_v');
  mac.S.relog = dev({ url: 'https://auth.example.test/device?user_code=WXYZ-1234' }); const ha = mac.html('codex');
  ok(mac.auto(mac.S.relog) === true && !ha.includes('rlcode') && !ha.includes('data-relogcopy') && ha.includes('碼已經帶在網址裡') && ha.includes('<div class="rlcref">對照碼 <b>WXYZ-1234</b>(登入頁上應該一樣)</div><div class="rlcrow"><a class="rlcgo" href="https://auth.example.test/device?user_code=WXYZ-1234"') && ha.includes('共 2 步'), 'reason: relogcard_code_in_url_no_paste_step ' + ha.slice(0, 200));
  mac.S.relog = dev({ dcode: '<b>x</b>' }); ok(mac.html('codex').includes('&lt;b&gt;x&lt;/b&gt;') && !mac.html('codex').includes('<b>x</b>'), 'reason: relogcard_code_escaped');
  mac.S.relog = dev({ dcode: '<i>', url: 'https://auth.example.test/d?c=<i>' }); ok(mac.html('codex').includes('對照碼 <b>&lt;i&gt;</b>') && !mac.html('codex').includes('<b><i></b>'), 'reason: relogcard_ref_code_escaped');
  mac.S.relog = dev({ dcode: '' }); ok(mac.html('codex').includes('AIB 沒給登入碼') && !mac.html('codex').includes('data-relogcopy'), 'reason: relogcard_no_code_said');
  mac.S.relog = dev({ copied: true }); ok(mac.html('codex').includes('<div class="rlcok" role="status">✓ 已複製,到登入網頁按 ⌘V 貼上</div>') && mac.html('codex').includes('>再複製一次</button>'), 'reason: relogcard_copied_said');
  mac.S.relog = dev({ copied: false }); ok(mac.html('codex').includes('沒複製到'), 'reason: relogcard_copy_failed_said');
  mac.S.relog = Object.assign(dev(), { mode: 'paste' }); ok(mac.html('codex').includes('data-relogcode="1"') && !mac.html('codex').includes('rlcode'), 'reason: relogcard_paste_mode_unchanged');
  {
    // 08de5 03:45(讀 87d4dc308 碼、沒有實機樣本):Windows 上 Claude 回 paste、device_code null、網址主機 claude.com;Codex / Grok / Copilot 在本人驗證前就 501 login_not_tried_here
    const ra = ws.indexOf('  async function relogin(pv) {'), rb = ws.indexOf('  async function relogPoll(', ra), rsrc = ws.slice(ra, rb);
    const run = async (resp) => { const S = { relog: null }, opened = []; const c = vm.createContext({ S, render: () => {}, relogPoll: () => {}, relogWhy: (e) => 'WHY:' + (e.body && e.body.reason || e.reason), window: { open: (u) => opened.push(u) }, rlBrowserNow: () => 'page', act: async () => null, // 預覽版 relogin 先問開哪個瀏覽器(rlBrowserNow / provider_relogin_open);'page' = 照舊這一頁開
     
      fingerAct: async () => { if (resp instanceof Error) throw resp; return resp; } }); vm.runInContext(rsrc + '\nthis.go = relogin;', c); await c.go(resp instanceof Error ? 'codex' : 'claude'); return { S, opened }; };
    const w = await run({ done: true, login_id: 'L9', provider: 'claude', mode: 'paste', url: 'https://claude.com/cai/oauth/authorize?x=1', device_code: null });
    ok(w.S.relog.mode === 'paste' && w.S.relog.dcode === '' && w.S.relog.id === 'L9' && w.opened[0] === 'https://claude.com/cai/oauth/authorize?x=1', 'reason: relog_windows_claude_paste_shape ' + JSON.stringify(w.S.relog));
    win.S.relog = Object.assign({}, w.S.relog); const hw = win.html('claude'); ok(hw.includes('data-relogcode="1"') && !hw.includes('rlcode') && !hw.includes('null'), 'reason: relog_windows_claude_paste_card');
    const n = await run(Object.assign(new Error('501'), { status: 501, body: { reason: 'login_not_tried_here' } })); ok(n.S.relog.bad === true && n.S.relog.msg === 'WHY:login_not_tried_here', 'reason: relog_windows_other_brand_501 ' + JSON.stringify(n.S.relog));
  }
  // 複製:按了才寫剪貼簿;成功才算已複製;網址帶碼就不寫
  const wrote = []; const okc = mk('MacIntel', { writeText: async (t) => { wrote.push(t); } });
  okc.S.relog = dev(); await okc.copy(); ok(wrote.join() === 'WXYZ-1234' && okc.S.relog.copied === true, 'reason: relogcard_copy_writes_code ' + wrote.join());
  okc.S.relog = dev({ url: 'https://auth.example.test/d?c=WXYZ-1234' }); await okc.copy(); ok(wrote.length === 1 && okc.S.relog.copied === undefined, 'reason: relogcard_no_copy_when_in_url');
  const bad = mk('MacIntel', { writeText: async () => { throw new Error('denied'); } }); bad.S.relog = dev(); await bad.copy(); ok(bad.S.relog.copied === false, 'reason: relogcard_copy_refused_not_copied');
  ok(ws.includes("    if (x.closest('[data-relogcopy]')) return relogCopy();") && ws.includes("const rl = e.target.closest('.evact [data-relogin], .evact [data-relogsend], .evact [data-relogcopy]');"), 'reason: relogcard_copy_wired');
  ok(/\.rlcode\{font-family:"SF Mono",ui-monospace[^}]*font-size:clamp\(44px,12vw,76px\)[^}]*text-align:center/.test(css) && /\.rlc-copilot\{--rlb:#a98bf0;--rli:#140d24\}/.test(css) && /\.rlc-grok\{--rlb:#f2f2f2;--rli:#0c0d10\}/.test(css) && /\.rlccp,\.rlcgo\{flex:1 1 200px;min-height:56px;border-radius:14px;font-size:19px/.test(css), 'reason: relogcard_grok_design_style');
})();
// c2f0b IFACE-provider-lifecycle r1(L3):安裝 / 換版 / 登入同一張卡;GET lifecycle 照 next 出卡、acts 有才送、進度位元組自己算百分比、工作結束重抓 version 接下一張
const lcChecks = (async () => {
  const blk = (ws.split('  // ---------- c2f0b IFACE-provider-lifecycle r1(L3')[1] || '').split('  // ---------- lifecycle 卡到這裡 ----------')[0];
  const mark = (ws.match(/  const rlcMark = \(b, N\) => [^\n]*\n/) || [''])[0], spI = (ws.match(/  function spInstallHtml\(\) \{[^\n]*\n/) || [''])[0];
  ok(blk.length > 2000 && mark && spI, 'reason: lc_block_found');
  const st = { lc: null, sp: null, version: { v: 0 } }, gets = [], sent = [], fp = [], timers = [];
  const E = (x) => String(x).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/"/g, '&quot;');
  const c = vm.createContext({ S: st, esc: E, render: () => {}, lang: 'zh-TW', RELOG_BRAND: ['claude', 'codex', 'grok', 'copilot'], RELOG_LOGO: { claude: 'data:image/svg+xml;base64,AA' }, RELOG_LOGO_PX: {}, RELOG_NAME: { claude: 'Claude', codex: 'Codex' }, relogHtml: (k) => 'LOGIN:' + k, SP_INSTALL_NA: '官方安裝說明的連結:這一版 AIB 還沒有',
    rgCode: (e) => String((e && e.code) || ''), soft: (p) => p.catch((e) => (e && e.status === 404 ? null : Promise.reject(e))),
    get: async (u) => { sent.push(['GET', u]); const r = gets.shift(); if (r instanceof Error) throw r; return u === '/api/v1/version' ? { v: (st.version.v || 0) + 1 } : r; },
    act: async (t, b) => { sent.push([t, b]); if (st.actErr) throw Object.assign(new Error('x'), { code: st.actErr }); return {}; },
    fingerAct: async (t, b) => { fp.push([t, b]); if (st.fpErr) throw Object.assign(new Error('x'), { code: st.fpErr }); return { started: true }; },
    setTimeout: (f) => { timers.push(f); return 1; }, spLoad: () => { st.spLoads = (st.spLoads || 0) + 1; } });
  vm.runInContext('const askLang = () => lang;\n' + mark + '//' + blk + spI + '\nthis.F = { LC_W, lcCard, lcLoad, lcGo, lcCancel, lcClick, lcNeeds, spInstallHtml, lcQuotaHtml, LC_QW, LC_PLAN_URL, LC_Q_TIERS, LC_Q_CELLS };', c);
  const F = c.F, tick = () => new Promise((r) => setImmediate(r));
  const ck = (d) => ({ closest: (q) => { const k = q.slice(6, -1); return Object.prototype.hasOwnProperty.call(d, k) ? { dataset: { [k.replace(/-([a-z])/g, (m, x) => x.toUpperCase())]: d[k] } } : null; } });
  const ACTS = ['provider_install', 'provider_update', 'provider_job_cancel', 'provider_login'];
  const inst = (o) => Object.assign({ name: 'claude', installed: { kind: 'not_found', version: null }, measured: '2.1.326', next: 'install', card: { action: 'install', version: '2.1.326', size: 353037664, source: 'downloads.claude.ai', owner_check: true } }, o);
  // 舊 aibd:GET 404 ⇒ 不出卡,開席設定卡照舊那句
  gets.push(Object.assign(new Error('nf'), { status: 404 })); await F.lcLoad();
  ok(st.lc.d === null && F.lcCard('claude') === '' && F.lcNeeds('claude') === false && F.spInstallHtml() === '<div class="apn">官方安裝說明的連結:這一版 AIB 還沒有</div>', 'reason: lc_old_aibd_no_card');
  // 安裝卡(中文照 IFACE §5)
  gets.push({ providers: [inst()], acts: ACTS }); await F.lcLoad(); let h = F.lcCard('claude');
  ok(h.startsWith('<div class="rlc rlc-claude lc"><div class="rlcband"><span class="rlcmark rlclogo"><img src="data:image/svg+xml;base64,AA"') && h.includes('<b>Claude</b><span class="rlcstep">安裝</span>') && h.includes('<h4>這台還沒有 Claude,要幫你裝嗎?</h4>') && h.includes('從 Anthropic 官方下載 Claude 2.1.326(約 353 MB),裝在你自己的帳號裡,不需要系統管理員。裝好就能在這台開 Claude。') && h.includes('data-lcgo="claude"') && h.includes('>同意並安裝</button>') && h.includes('data-lcno="claude">先不要</button>') && h.includes('來源:downloads.claude.ai · 按下去會跳本人驗證'), 'reason: lc_install_card ' + h.slice(0, 300));
  ok(F.lcNeeds('claude') === true && F.spInstallHtml() === h, 'reason: lc_install_in_policy_card');
  // acts 沒有 ⇒ 不給鈕、照實寫
  gets.push({ providers: [inst()], acts: ['provider_login'] }); await F.lcLoad(); h = F.lcCard('claude');
  ok(!h.includes('data-lcgo') && h.includes('<span class="rlcno">這一版 AIB 還沒有</span>'), 'reason: lc_no_act_not_faked');
  fp.length = 0; F.lcClick(ck({ lcgo: 'claude' })); await tick(); ok(fp.length === 0, 'reason: lc_no_act_not_sent');
  // 同意 ⇒ fingerAct provider_install 只送 {provider};接著重讀,running 下載 ⇒ 百分比 + 進度條 + 取消,每秒重讀
  gets.push({ providers: [inst()], acts: ACTS }); await F.lcLoad();
  gets.push({ providers: [inst({ job: { action: 'install', state: 'running', phase: 'download', done: 50, total: 200, error: null } })], acts: ACTS });
  timers.length = 0; F.lcClick(ck({ lcgo: 'claude' })); await tick(); await tick(); await tick(); h = F.lcCard('claude');
  ok(fp.length === 1 && fp[0][0] === 'provider_install' && JSON.stringify(fp[0][1]) === '{"provider":"claude"}', 'reason: lc_install_sends_only_provider ' + JSON.stringify(fp));
  ok(h.includes('<div class="lcst" role="status">正在下載(25%)…</div><progress class="lcpg" max="100" value="25"') && /data-lccancel="claude" ?>取消<\/button>/.test(h) && !h.includes('data-lcgo') && !h.includes('本人驗證') && timers.length === 1, 'reason: lc_progress_bytes_to_percent ' + h.slice(0, 400));
  gets.push({ providers: [inst({ job: { action: 'install', state: 'running', phase: 'verify', done: 200, total: 200 } })], acts: ACTS }); timers.shift()(); await tick(); await tick();
  ok(F.lcCard('claude').includes('正在核對是不是官方的檔…') && !F.lcCard('claude').includes('<progress'), 'reason: lc_phase_verify');
  // 取消 ⇒ provider_job_cancel {provider}
  sent.length = 0; gets.push({ providers: [inst({ job: { action: 'install', state: 'cancelled' } })], acts: ACTS }); F.lcClick(ck({ lccancel: 'claude' })); await tick(); await tick(); await tick();
  ok(sent.some((x) => x[0] === 'provider_job_cancel' && JSON.stringify(x[1]) === '{"provider":"claude"}'), 'reason: lc_cancel_sent');
  h = F.lcCard('claude'); ok(h.includes('已取消,Claude 沒有裝。') && h.includes('>再按一次</button>') && sent.some((x) => x[1] === '/api/v1/version') && st.spLoads === undefined, 'reason: lc_cancelled_then_again ' + h.slice(0, 300));
  // c2f0b / f163c N1:換版取消或連不到 ⇒「還是原本的版本」、不寫「沒有裝」;3e53b N1:owner 句四語都寫登入密碼(沒有指紋的 Mac 也能按)
  { const keep = c.lang; for (const [lg, can, off, pw] of [['', '已取消,Claude 還是原本的版本。', '連不到官方下載站,這次沒換;還是原本的版本。', 'Windows Hello 或登入密碼'], ['en', 'Cancelled; Claude is still on the version it had.', 'nothing was changed and it is still on the version it had', 'or your login password'], ['ja', 'キャンセルしました。Claude は元のバージョンのままです。', '今回は変えていません。元のバージョンのままです。', 'またはログインパスワード'], ['ko', '취소했습니다. Claude은(는) 원래 버전 그대로입니다.', '이번에는 바꾸지 않았습니다. 원래 버전 그대로입니다.', '또는 로그인 비밀번호']]) {
      c.lang = lg || 'zh-TW'; const P = (job) => { st.lc.d = { providers: [inst({ next: 'update', job })], acts: ACTS }; return F.lcCard('claude'); };
      const hc = P({ action: 'update', state: 'cancelled' }), ho = P({ action: 'update', state: 'failed', error: 'lifecycle_offline' }), hi = P({ action: 'install', state: 'failed', error: 'lifecycle_offline' }), hn = P(null);
      ok(hc.includes(can) && ho.includes(off) && !hi.includes(off) && hn.includes(pw), 'reason: lc_update_cancel_keeps_version_' + (lg || 'zh') + ' ' + hc.slice(0, 200)); }
    c.lang = keep; }
  // §10.6 方案與用量(Andy 03:0x「用類似的方格顯示」):樣子照座艙右欄用量面板 —— 10 格、門檻 95 / 75 / 50(render_lib.CTX_TIERS)、到上限整列紅;過期三態照 aibd 的 state;連結只用頁面常數
  { const now = Math.floor(Date.now() / 1000), cells = (h) => (h.match(/<i class="on"><\/i>/g) || []).length, rowOf = (h, i) => (h.split('<div class="lcqr')[i + 1] || '');
    const Q = (o) => Object.assign({ plan: 'max_20x', plan_link: 'claude', can_recheck: true, reason: null, rows: [{ window: '5h', used_percent: 62, seen_at: now - 10, resets_at: now + 3 * 3600, state: 'fresh', at_limit: false }, { window: '7d', used_percent: 68, seen_at: now - 3 * 3600 - 60, resets_at: now + 5 * 86400 + 100, state: 'counting', at_limit: false }, { window: '7d', used_percent: 100, seen_at: now - 10, resets_at: now + 2 * 86400 + 4 * 3600 + 30, state: 'fresh', at_limit: true, recover_at: now + 2 * 86400 + 4 * 3600 + 30 }] }, o);
    const put = (p, acts) => { st.lc.d = { providers: [p], acts: acts || ACTS.concat('provider_quota_recheck') }; st.lc.no = {}; st.lc.msg = {}; };
    ok(F.LC_Q_CELLS === 10 && JSON.stringify(F.LC_Q_TIERS) === '[[95,"t3"],[75,"t2"],[50,"t1"],[0,"t0"]]' && F.LC_PLAN_URL.copilot === 'https://github.com/features/copilot/plans' && F.LC_PLAN_URL.claude === 'https://claude.com/pricing' && F.LC_PLAN_URL.codex === 'https://chatgpt.com/pricing', 'reason: lc_quota_constants_from_cockpit');
    c.lang = 'zh-TW'; put(inst({ next: 'install', job: null })); let h = F.lcCard('claude');
    ok(h.includes('<div class="lcq"><div class="lcqp"><a href="https://claude.com/pricing" target="_blank" rel="noopener noreferrer">看方案 ↗</a> · 方案與價格以官方頁為準</div></div>') && !h.includes('lcqr'), 'reason: lc_quota_install_link_only');
    put(inst({ next: 'update', installed: { kind: 'found', version: '2.0.1' }, job: null })); h = F.lcCard('claude');
    ok(h.includes('<div class="lcqx">用量:這一版 AIB 還沒有</div>') && !h.includes('lcqr'), 'reason: lc_quota_old_aibd_says_na');
    put(inst({ next: 'update', installed: { kind: 'found', version: '2.0.1' }, job: null, quota: Q() })); h = F.lcQuotaHtml('claude', 'update');
    const r0 = rowOf(h, 0), r1 = rowOf(h, 1), r2 = rowOf(h, 2);
    ok(h.includes('<div class="lcqp"><b>Max 20x</b> · <a href="https://claude.com/pricing"') && r0.startsWith(' t1"') && cells(r0) === 6 && (r0.match(/<i><\/i>/g) || []).length === 4 && r0.includes('<span class="lcqn">5 小時</span>') && r0.includes('<b class="lcqv">62%</b>') && /<small>量於剛剛 · \d\d\/\d\d\([日一二三四五六]\) \d\d:\d\d 重置<\/small>/.test(r0), 'reason: lc_quota_fresh_row ' + r0);
    ok(r1.startsWith(' t1 old"') && r1.includes('<small>量於 3 小時前(至少 68%) · 重置倒數 5 天</small>') && r1.includes('每 1 週'), 'reason: lc_quota_counting_row ' + r1);
    ok(r2.startsWith(' lim t3"') && cells(r2) === 10 && r2.includes('<em>已達上限 · 2 天 4 小時後恢復</em>'), 'reason: lc_quota_at_limit_row ' + r2);
    ok(h.includes('<button type="button" class="k lcqrb" data-lcqr="claude" >重驗</button>'), 'reason: lc_quota_recheck_when_stale ' + h.slice(-300));
    put(inst({ next: 'update', job: null, quota: Q({ rows: [Q().rows[0]] }) })); ok(!F.lcQuotaHtml('claude', 'update').includes('lcqrb'), 'reason: lc_quota_no_recheck_when_fresh');
    put(inst({ next: 'update', job: null, quota: Q({ rows: [Object.assign({}, Q().rows[0], { state: 'rolled_over', resets_at: now - 60 })] }) })); h = F.lcQuotaHtml('claude', 'update');
    ok(h.includes('<div class="lcqr none">') && h.includes('<small>資訊過期(舊讀數不採用)</small>') && !h.includes('lcqg') && !h.includes('62%'), 'reason: lc_quota_rolled_over_no_bar ' + h);
    put(inst({ next: 'update', job: null, quota: Q({ rows: [Object.assign({}, Q().rows[0], { state: 'no_reset', resets_at: null, seen_at: now - 2 * 3600 - 5 })] }) })); h = F.lcQuotaHtml('claude', 'update');
    ok(h.includes('<small>量於 2 小時前 · 無重置時刻</small>') && h.includes(' old"') && !h.includes('倒數'), 'reason: lc_quota_no_reset ' + h);
    put(inst({ next: 'update', job: null, quota: Q({ rows: [], reason: 'not_seen_yet', plan: '<b>x' }) })); h = F.lcQuotaHtml('claude', 'update');
    ok(h.includes('<span class="lcqn">每 1 週</span><small>還沒有用量資料:開一席跑一回合就會有</small>') && !h.includes('lcqg') && !h.includes('&lt;b') && h.includes('data-lcqr="claude"'), 'reason: lc_quota_not_seen_only_label ' + h);
    put(inst({ name: 'grok', next: 'update', job: null, quota: Q({ plan: null, can_recheck: true, rows: [], reason: 'not_available' }) })); st.lc.d.providers[0].name = 'grok'; h = F.lcQuotaHtml('grok', 'update');
    ok(h.includes('href="https://x.ai/grok"') && h.includes('查不到') && !h.includes('lcqrb'), 'reason: lc_quota_grok_no_recheck ' + h);
    put(inst({ next: 'update', job: null, quota: Q() }), ACTS); ok(!F.lcQuotaHtml('claude', 'update').includes('lcqrb'), 'reason: lc_quota_recheck_needs_act');
    for (const [pct, t] of [[95, 't3'], [94, 't2'], [75, 't2'], [74, 't1'], [50, 't1'], [49, 't0'], [4, 't0']]) { put(inst({ next: 'update', job: null, quota: Q({ rows: [Object.assign({}, Q().rows[0], { used_percent: pct })] }) })); const rr = rowOf(F.lcQuotaHtml('claude', 'update'), 0); ok(rr.startsWith(' ' + t + '"') && cells(rr) === Math.round(pct / 10), 'reason: lc_quota_tier_' + pct + ' ' + rr.slice(0, 40)); }
    // f163c N1:counting 沒 seen_at 不寫「量於 2 萬天前」;3e53b N1:aibd 的 window / reason 是 constructor 之類只當不認得
    put(inst({ next: 'update', job: null, quota: Q({ rows: [Object.assign({}, Q().rows[1], { seen_at: null, window: 'constructor' })], reason: 'constructor' }) })); h = F.lcQuotaHtml('claude', 'update');
    ok(!h.includes('天前') && h.includes('<small>(至少 68%) · 重置倒數 5 天</small>') && !h.includes('function') && h.includes('<span class="lcqn">constructor</span>'), 'reason: lc_quota_counting_no_seen_and_own_keys ' + h);
    put(inst({ next: 'update', job: null, quota: Q({ rows: [], reason: 'constructor' }) })); h = F.lcQuotaHtml('claude', 'update'); ok(h.includes('<small>查不到</small>') && !h.includes('function'), 'reason: lc_quota_reason_own_key ' + h);
    c.lang = 'en'; put(inst({ next: 'update', job: null, quota: Q() })); h = F.lcQuotaHtml('claude', 'update');
    ok(h.includes('>See plans ↗</a>') && h.includes('Checked just now · resets ') && h.includes('<em>Limit reached · back in 2 d 4 h</em>') && h.includes('Checked 3 h ago (at least 68%) · resets in 5 d') && h.includes('>Recheck</button>'), 'reason: lc_quota_en ' + h.slice(0, 300));
    c.lang = 'ko'; ok(F.lcQuotaHtml('claude', 'update').includes('한도 도달 · 2일 4시간 후 회복'), 'reason: lc_quota_ko');
    c.lang = 'zh-TW'; put(inst({ next: 'update', job: null, quota: Q() })); sent.length = 0; gets.push({ providers: [inst({ next: 'update', job: null, quota: Q() })], acts: ACTS.concat('provider_quota_recheck') });
    F.lcClick(ck({ lcqr: 'claude' })); await tick(); await tick(); await tick();
    ok(sent.some((x) => x[0] === 'provider_quota_recheck' && JSON.stringify(x[1]) === '{"provider":"claude"}') && fp.every((x) => x[0] !== 'provider_quota_recheck') && F.lcQuotaHtml('claude', 'update').includes('<div class="lcqx" role="status">沒有更新的資料:開一席跑一回合就會有</div>'), 'reason: lc_quota_recheck_no_new_data ' + JSON.stringify(sent));
    const fresher = Q(); fresher.rows[1] = Object.assign({}, fresher.rows[1], { seen_at: now }); sent.length = 0; gets.push({ providers: [inst({ next: 'update', job: null, quota: fresher })], acts: ACTS.concat('provider_quota_recheck') });
    F.lcClick(ck({ lcqr: 'claude' })); await tick(); await tick(); await tick();
    ok(!F.lcQuotaHtml('claude', 'update').includes('沒有更新的資料'), 'reason: lc_quota_recheck_new_data');
    put(inst({ name: 'grok', next: 'update', job: null, quota: Q() })); st.lc.d.providers[0].name = 'grok'; sent.length = 0; F.lcClick(ck({ lcqr: 'grok' })); await tick();
    ok(!sent.some((x) => x[0] === 'provider_quota_recheck'), 'reason: lc_quota_recheck_only_claude_codex');
    { const css = fs.readFileSync(path.join(__dirname, '..', 'dist', 'ws.css'), 'utf8'); ok(css.includes('.lcq .t0 .lcqg i.on,.lcq .t0 .lcqv{background:#58a6ff;color:#58a6ff}') && css.includes('.lcq .t1 .lcqg i.on,.lcq .t1 .lcqv{background:#ffd400;color:#ffd400}') && css.includes('.lcq .t2 .lcqg i.on,.lcq .t2 .lcqv{background:#ff9f43;color:#ff9f43}') && css.includes('.lcq .t3 .lcqg i.on,.lcq .t3 .lcqv{background:#ff6b6b;color:#ff6b6b}') && css.includes('.lcq .old .lcqg i.on{opacity:.45}') && css.includes('.lcq .lcqrb{min-height:48px;font-size:17px'), 'reason: lc_quota_css_cockpit_colors');
      const used = [...new Set(css.split('\n').filter((l) => l.startsWith('.lcq')).join('\n').match(/var\(--[\w-]+\)/g) || [])].map((v) => v.slice(4, -1)), undef = used.filter((v) => !css.includes(v + ':'));
      ok(used.length >= 3 && undef.length === 0, 'reason: lc_quota_css_vars_defined ' + undef.join(',')); }
    c.lang = 'zh-TW'; }
  // 失敗代碼照 §5 字;工作結束 ⇒ 重抓 version、開席設定卡開著就重讀
  st.sp = {}; gets.push({ providers: [inst({ job: { action: 'install', state: 'running', phase: 'download', done: 1, total: 2 } })], acts: ACTS }); await F.lcLoad();
  sent.length = 0; gets.push({ providers: [inst({ job: { action: 'install', state: 'failed', error: 'lifecycle_verify_failed' } })], acts: ACTS }); await F.lcLoad();
  ok(F.lcCard('claude').includes('下載下來的檔跟 AIB 記的不一樣,AIB 沒有執行它,已經刪掉。') && sent.some((x) => x[1] === '/api/v1/version') && st.spLoads === 1, 'reason: lc_failed_words_and_refetch');
  // 完成 ⇒ next = login 交給登入卡;不再出安裝卡
  gets.push({ providers: [inst({ installed: { kind: 'native', version: '2.1.326' }, next: 'login', job: { action: 'install', state: 'done' } })], acts: ACTS }); await F.lcLoad();
  { const lh = F.lcCard('claude'); ok(lh.startsWith('LOGIN:claude<div class="lcq">') && lh.includes('href="https://claude.com/pricing"') && !lh.includes('rlcband') && F.lcNeeds('claude') === false, 'reason: lc_next_login_uses_login_card ' + lh.slice(0, 200)); }
  // 換版卡:目前 = installed.version、AIB 試過 = card.version
  gets.push({ providers: [inst({ installed: { kind: 'native', version: '2.1.340' }, next: 'update', card: { action: 'update', version: '2.1.326' } })], acts: ACTS }); await F.lcLoad(); h = F.lcCard('claude');
  ok(h.includes('<span class="rlcstep">換版</span>') && h.includes('這台的 Claude 是 2.1.340,AIB 還沒試過這一版。要換成 AIB 試過的 2.1.326 嗎?') && h.includes('>換版</button>') && !h.includes('終端機'), 'reason: lc_update_card ' + h.slice(0, 300));
  fp.length = 0; gets.push({ providers: [inst({ next: 'update' })], acts: ACTS }); F.lcClick(ck({ lcgo: 'claude' })); await tick(); await tick(); ok(fp.length === 1 && fp[0][0] === 'provider_update', 'reason: lc_update_sends_update');
  // 先不要 ⇒ 只在頁面記憶體;跑著的工作照樣顯示
  F.lcClick(ck({ lcno: 'claude' })); ok(F.lcCard('claude') === '' && F.lcNeeds('claude') === false && st.lc.no.claude === true, 'reason: lc_not_now_in_memory');
  gets.push({ providers: [inst({ job: { action: 'install', state: 'running', phase: 'place' } })], acts: ACTS }); await F.lcLoad(); ok(F.lcCard('claude').includes('正在安裝…'), 'reason: lc_running_shown_after_not_now');
  // 409 lifecycle_busy 等錯誤照 §5 字;沒有錨點的代碼寫代碼本身
  st.lc.no.claude = false; gets.push({ providers: [inst()], acts: ACTS }); await F.lcLoad(); st.fpErr = 'lifecycle_busy'; gets.push({ providers: [inst()], acts: ACTS }); F.lcClick(ck({ lcgo: 'claude' })); await tick(); await tick(); await tick();
  ok(F.lcCard('claude').includes('<div class="rlcno" role="alert">已經在進行了,等它跑完。</div>'), 'reason: lc_busy_words');
  st.fpErr = 'zzz_new'; gets.push({ providers: [inst()], acts: ACTS }); F.lcClick(ck({ lcgo: 'claude' })); await tick(); await tick(); await tick(); ok(F.lcCard('claude').includes('沒有完成(zzz_new)'), 'reason: lc_unknown_code_said'); st.fpErr = '';
  // 名字經 esc;不認得的品牌用首字
  gets.push({ providers: [inst({ name: 'x<y', card: { version: '1"2', source: 'a<b' } })], acts: ACTS }); await F.lcLoad(); h = F.lcCard('x<y');
  ok(!h.includes('x<y') && h.includes('rlc rlc-other') && h.includes('<span class="rlcmark">x</span>') && !h.includes('1"2') && !h.includes('a<b'), 'reason: lc_escaped ' + h.slice(0, 200));
  // 四語:每種語言鍵一樣、函式參數照填;英文抽兩句逐字
  const W = F.LC_W, L = ['zh-TW', 'en', 'ja', 'ko'], keys = (o) => JSON.stringify(Object.keys(o).sort());
  ok(L.every((l) => W[l] && keys(W[l]) === keys(W['zh-TW']) && keys(W[l].why) === keys(W['zh-TW'].why) && keys(W[l].phase) === keys(W['zh-TW'].phase) && W[l].installB('Claude', '2.1.326', 337, 'Anthropic').includes('2.1.326') && W[l].installB('Claude', '2.1.326', 337, 'Anthropic').includes('337') && W[l].updateB('Claude', '2.1.340', '2.1.326').includes('2.1.340') && W[l].phase.download(25).includes('25')), 'reason: lc_four_langs_same_keys');
  ok(W.en.installT('Claude') === "Claude isn't on this computer yet. Install it for you?" && W.en.why.lifecycle_busy === "It's already running; wait for it to finish." && W.ja.go.install === '同意してインストール' && W.ko.go.install === '동의하고 설치', 'reason: lc_en_ja_ko_words');
  c.lang = 'en'; gets.push({ providers: [inst()], acts: ACTS }); await F.lcLoad(); ok(F.lcCard('claude').includes('>Agree and install</button>'), 'reason: lc_lang_follows_browser'); c.lang = 'zh-TW';
})();
// 接線:開席視窗兩處 + 開席設定卡 + 開視窗就讀 + 點擊先給 lcClick;登入卡共用品牌標
ok(ws.includes("${tpGrey && lcNeeds(tp.key) ? `<div class=\"apn anl\">${lcCard(tp.key)}</div>` : ''}") && ws.includes(": lcNeeds(p.key) ? '。' + `<span class=\"anlc\">${lcCard(p.key)}</span>` : FIX[p.why] ?") && ws.includes('      ${spInstallHtml()}${msg}') && ws.includes('      lcLoad(); // L3') && ws.includes("    if (lcClick(x)) return;\n    const rlb = x.closest('[data-relogin]');") && ws.includes('<div class="rlcband">${rlcMark(b, N)}<b>${esc(N)}</b><span class="rlcstep">共 ${steps.length} 步</span>'), 'reason: lc_wired');
{ const css = fs.readFileSync(path.join(__dirname, '../dist/ws.css'), 'utf8'); ok(/\.lc \.lcpg::-webkit-progress-value\{background:var\(--rlb\)/.test(css) && /\.lc \.rlcrow \.k\{font-size:17px[^}]*min-height:52px\}/.test(css), 'reason: lc_card_css_brand_progress_big_buttons'); }
// 本人確認方式設定(c2f0b df67611099;PLAN-owner-method r2 §2 / §5 / §9):照實寫目前方式;改成密碼要先看說明、按兩次;改回指紋一次;Windows 不出選項;錯誤碼照表
lateChecks.push((async () => {
  const a = ws.indexOf('  // 本人確認方式(c2f0b'), b = ws.indexOf('  // 新增視窗裡的重新登入', a), src = a > 0 && b > a ? ws.slice(a, b) : '';
  const E = (x) => String(x).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/"/g, '&quot;'), sent = [];
  const c = vm.createContext({ S: {}, esc: E, render: () => {}, acts: ['owner_method_status', 'owner_method_set'], st: null, fail: null, lang: 'zh-TW', errText: (e) => 'ET:' + (e && e.reason),
    hasAct: (t) => c.acts.includes(t), askLang: () => c.lang, rgCode: (e) => String((e && e.reason) || ''), gnew: true, guideNew: () => c.gnew, store: {},
    localStorage: { getItem: (k) => (Object.prototype.hasOwnProperty.call(c.store, k) ? c.store[k] : null), setItem: (k, v) => { c.store[k] = String(v); } },
    act: async (t, bd) => { sent.push(t + ' ' + JSON.stringify(bd)); if (t === 'owner_method_status') { if (c.stFail) throw c.stFail; return c.st; } if (c.fail) throw c.fail; return { done: true }; } });
  vm.runInContext(src + '\nthis.F = { omLoad, omHtml, omSet, setBtn, setHtml, OM_L, omCard, omPicked };', c);
  const F = c.F; ok(src.length > 3000, 'reason: om_block_found');
  c.st = { method: 'biometry', can_change: true, why: null }; await F.omLoad(); ok(sent.join('|') === 'owner_method_status {}' && c.S.om.d === c.st, 'reason: om_status_read');
  let h = F.omHtml(); ok(h.includes('目前用指紋。') && h.includes('data-omask="1"') && h.includes('>改用登入密碼</button>') && !h.includes('data-omset'), 'reason: om_bio_offers_password_behind_ask ' + h);
  sent.length = 0; await F.omSet('password'); ok(sent.length === 0, 'reason: om_password_needs_ask_first');
  c.S.om.ask = true; h = F.omHtml(); ok(h.includes('知道這台電腦登入密碼的人,都能核准 AIB 的動作。') && h.includes('data-omset="password"') && h.includes('data-omno="1"'), 'reason: om_ask_shows_downgrade_words ' + h);
  await F.omSet('password'); ok(sent[0] === 'owner_method_set {"to":"password"}' && c.S.om.msg.text === '已改成登入密碼。' && !c.S.om.ask, 'reason: om_set_password_only_to ' + sent.join('|'));
  c.S.om.d = { method: 'password', can_change: true }; h = F.omHtml(); ok(h.includes('目前用登入密碼。') && h.includes('data-omset="biometry"') && !h.includes('data-omask'), 'reason: om_password_back_one_click ' + h);
  sent.length = 0; c.S.om.d = { method: 'password', can_change: true }; await F.omSet('biometry'); ok(sent[0] === 'owner_method_set {"to":"biometry"}' && c.S.om.msg.text === '已改回指紋。', 'reason: om_set_biometry');
  c.S.om.d = { method: 'windows_hello', can_change: false }; h = F.omHtml(); ok(h.includes('Windows Hello(PIN、指紋或臉,由 Windows 設定決定)') && h.includes('Windows 設定 › 帳戶 › 登入選項') && !/data-om(ask|set)/.test(h), 'reason: om_windows_no_choice ' + h);
  c.S.om.d = { method: 'windows_hello', can_change: true }; ok(!/data-om(ask|set)/.test(F.omHtml()), 'reason: om_windows_never_choice');
  c.S.om.d = { method: 'unknown', can_change: true, why: null }; c.S.om.msg = null; h = F.omHtml(); ok(h.includes('這次 AIB 啟動時沒有讀到本人確認的金鑰:現在不能做本人確認,也不能改方式。') && h.includes('不能做本人確認') && !h.includes('指紋') && !h.includes('目前用') && !h.includes('配對') && !/data-om(ask|set)/.test(h), 'reason: om_unknown_null_says_not_read ' + h);
  c.S.om.d = { method: 'unknown', can_change: false, why: 'owner_key_not_as_paired' }; h = F.omHtml(); ok(h.includes('目前只用指紋:本人確認的金鑰或紀錄跟配對時不同。要重設:關掉 AIB,刪掉資料夾裡的 pair-key-pin.json 和 pair-key-method.json,再打開 AIB 重新配對一次。') && h.includes('pair-key-pin.json') && h.includes('pair-key-method.json') && !/data-om(ask|set)/.test(h), 'reason: om_unknown_key_differs_says_reset ' + h);
  c.S.om.d = { method: 'biometry', can_change: false }; ok(!/data-om(ask|set)/.test(F.omHtml()), 'reason: om_no_button_without_can_change');
  c.acts = ['owner_method_status']; c.S.om.d = { method: 'biometry', can_change: true }; ok(!/data-om(ask|set)/.test(F.omHtml()), 'reason: om_no_button_without_set_act'); c.acts = ['owner_method_status', 'owner_method_set'];
  const tryErr = async (r) => { c.st = { method: 'biometry', can_change: true }; c.S.om = { d: c.st, ask: true }; c.fail = { reason: r }; await F.omSet('password'); c.fail = null; return c.S.om.msg.text; };
  ok(await tryErr('owner_key_not_as_paired') === '目前只用指紋:本人確認的金鑰或紀錄跟配對時不同。要重設:關掉 AIB,刪掉資料夾裡的 pair-key-pin.json 和 pair-key-method.json,再打開 AIB 重新配對一次。' && await tryErr('user_cancel') === '你按了取消,沒有改。' && await tryErr('owner_method_not_here') === '這台不能改本人確認方式。' && await tryErr('page_only') === '只有這台 AIB 的內建頁能改。' && await tryErr('pair_touch_busy') === '沒有改:ET:pair_touch_busy', 'reason: om_error_words');
  c.S.om = { d: { method: 'biometry', can_change: true }, ask: true, busy: true }; sent.length = 0; await F.omSet('password'); ok(sent.length === 0 && F.omHtml().includes('disabled'), 'reason: om_one_at_a_time');
  c.S.om = null; c.stFail = { reason: 'x' }; await F.omLoad(); ok(c.S.om.d === null && F.omHtml().includes('讀不到目前的方式。'), 'reason: om_status_fail_says_so'); c.stFail = null;
  c.lang = 'en'; c.S.om = { d: { method: 'biometry', can_change: true } }; ok(F.omHtml().includes('Use login password instead'), 'reason: om_en'); c.lang = 'zh-TW';
  ok(['en', 'ja', 'ko'].every((l) => Object.keys(F.OM_L[l]).join() === Object.keys(F.OM_L['zh-TW']).join()), 'reason: om_four_langs_same_keys');
  // c2f0b eb6c979c71:status why 四個碼 ⇒ 同一句重設出路,不出改鈕
  for (const w of ['owner_key_not_as_paired', 'owner_method_no_pin', 'owner_method_record_not_as_paired', 'owner_method_pin_not_moved']) { c.S.om = { d: { method: 'biometry', can_change: true, why: w } }; const hh = F.omHtml(); ok(hh.includes('目前只用指紋:本人確認的金鑰或紀錄跟配對時不同。要重設:關掉 AIB,刪掉資料夾裡的 pair-key-pin.json 和 pair-key-method.json,再打開 AIB 重新配對一次。') && !/data-om(ask|set)/.test(hh), 'reason: om_reset_words ' + w); }
  c.S.om = { d: { method: 'biometry', can_change: true, why: 'something_else' } }; ok(!F.omHtml().includes('要重設') && F.omHtml().includes('data-omask'), 'reason: om_reset_only_those_codes');
  // c2f0b 10:18 §2:status.cleared = owner_method_record_cleared ⇒ 照實說清過一筆紀錄、現在只用指紋;改鈕照 can_change;別的值 / 非指紋不出
  { const CL = 'AIB 啟動時清掉了一筆跟這次配對對不上的確認方式紀錄(可能是手動刪過檔,或有人動過)。現在只用指紋。', PK = '要改用登入密碼,在這裡重新選一次。';
    c.S.om = { d: { method: 'biometry', can_change: true, why: null, cleared: 'owner_method_record_cleared' } }; let hh = F.omHtml();
    ok(hh.includes(CL + PK) && hh.includes('data-omask') && !hh.includes('目前用指紋。'), 'reason: om_cleared_says_so_and_keeps_button ' + hh);
    c.S.om = { d: { method: 'biometry', can_change: false, why: null, cleared: 'owner_method_record_cleared' } }; hh = F.omHtml();
    ok(hh.includes(CL) && !hh.includes(PK) && !hh.includes('data-omask'), 'reason: om_cleared_no_pick_when_cannot_change ' + hh);
    c.S.om = { d: { method: 'biometry', can_change: true, why: null, cleared: 'something_else' } }; ok(!F.omHtml().includes('清掉了'), 'reason: om_cleared_only_that_code');
    c.S.om = { d: { method: 'password', can_change: true, why: null, cleared: 'owner_method_record_cleared' } }; ok(!F.omHtml().includes('清掉了') && F.omHtml().includes('data-omset="biometry"'), 'reason: om_cleared_only_with_fingerprint');
    c.S.om = { d: { method: 'biometry', can_change: true, why: 'owner_method_no_pin', cleared: 'owner_method_record_cleared' } }; ok(!F.omHtml().includes('清掉了') && F.omHtml().includes('要重設'), 'reason: om_reset_wins_over_cleared');
    ok(['en', 'ja', 'ko'].every((l) => F.OM_L[l].cleared && F.OM_L[l].clearedPick && F.OM_L[l].cleared !== CL), 'reason: om_cleared_four_languages'); }
  // 3e53b 11-27 10:10 §1:後端測試照字面讀這幾處(OM_RESET 一行陣列、OM_WHY 對到 omReset、四語 omReset 都含兩個檔名);改了形狀後端會紅,這裡先擋
  { const rs = [...ws.matchAll(/ omReset: '([^']*)'/g)].map((m) => m[1]);
    ok(rs.length === 4 && rs.every((r) => r.includes('pair-key-pin.json') && r.includes('pair-key-method.json')), 'reason: om_reset_four_languages_both_files');
    ok(/const OM_RESET = \['owner_key_not_as_paired', 'owner_method_no_pin', 'owner_method_record_not_as_paired', 'owner_method_pin_not_moved'\];/.test(ws) && ws.includes("owner_key_not_as_paired: 'omReset'") && !/ reset: '[^']*pair-key/.test(ws), 'reason: om_reset_shape_backend_reads'); }
  // 安裝時的選擇卡:配對後新手期才出;第一次先讀狀態;biometry + can_change 才出;選了就不再出;密碼兩段同設定頁
  c.S = { guide: {} }; c.store = {}; sent.length = 0; ok(F.omCard() === '' && sent.join('|') === 'owner_method_status {}', 'reason: om_card_loads_status_once ' + sent.join('|'));
  await new Promise((r) => setTimeout(r, 0)); c.st = { method: 'biometry', can_change: true }; c.S.om = { d: c.st };
  h = F.omCard(); ok(h.includes('role="alertdialog"') && h.includes('這台的本人確認要用什麼?') && h.includes('data-ompick="1"') && h.includes('>指紋(建議)</button>') && h.includes('data-omask="1"') && h.includes('>登入密碼(較弱)</button>') && !h.includes('data-omset'), 'reason: om_card_two_choices ' + h);
  c.S.om.ask = true; h = F.omCard(); ok(h.includes('知道這台電腦登入密碼的人,都能核准 AIB 的動作。') && h.includes('data-omset="password"') && h.includes('data-omno="1"'), 'reason: om_card_password_asks_first'); c.S.om.ask = false;
  c.gnew = false; ok(F.omCard() === '', 'reason: om_card_only_new_users'); c.gnew = true;
  c.S.pair = { code: 1 }; ok(F.omCard() === '', 'reason: om_card_not_before_pair'); c.S.pair = null;
  for (const d of [{ method: 'password', can_change: true }, { method: 'windows_hello', can_change: false }, { method: 'windows_hello', can_change: true }, { method: 'unknown', can_change: true }, { method: 'biometry', can_change: false }, { method: 'biometry', can_change: true, why: 'owner_method_no_pin' }]) { c.S.om = { d }; ok(F.omCard() === '', 'reason: om_card_hidden_for ' + JSON.stringify(d)); }
  c.acts = ['owner_method_status']; c.S.om = { d: { method: 'biometry', can_change: true } }; ok(F.omCard() === '', 'reason: om_card_needs_set_act'); c.acts = ['owner_method_status', 'owner_method_set'];
  c.store = { 'aib.om.pick': '1' }; ok(F.omCard() === '' && F.omPicked(), 'reason: om_card_picked_stays_hidden'); c.store = {}; c.S.omPicked = false;
  c.S.om = { d: { method: 'biometry', can_change: true }, ask: true }; c.st = { method: 'password', can_change: true }; await F.omSet('password'); ok(c.store['aib.om.pick'] === '1' && F.omCard() === '', 'reason: om_card_marks_picked_on_success');
  c.store = {}; c.S.omPicked = false; c.st = { method: 'biometry', can_change: true }; c.S.om = { d: c.st, ask: true }; c.fail = { reason: 'user_cancel' }; await F.omSet('password'); c.fail = null; ok(!c.store['aib.om.pick'] && F.omCard().includes('你按了取消,沒有改。'), 'reason: om_card_stays_after_cancel');
  ok(ws.includes("if (x.closest('[data-ompick]')) { omMark(); render(); return; }") && ws.includes("return `<div class=\"gbox\">${typeof omCard === 'function' ? omCard() : ''}${out.join('')}</div>`;"), 'reason: om_card_wired');
  // 遮罩看到 alertdialog 就拆層(卡不會被蓋住)
  ok(ws.includes("if (doc.querySelector('.pgbg,.anndlg,[role=\"alertdialog\"],[role=\"alert\"]')) return true;"), 'reason: om_card_unblocks_guide_overlay');
  c.S = {};
  c.acts = []; c.S.om = { d: c.st }; await F.omLoad(); ok(c.S.om === null && F.setBtn() === '' && F.setHtml() === '', 'reason: om_old_aibd_nothing'); c.acts = ['owner_method_status', 'owner_method_set'];
  c.S.setOpen = false; ok(F.setBtn().includes('data-setopen="1"') && F.setHtml() === '', 'reason: om_settings_closed_by_default');
  c.S.setOpen = true; c.S.om = { d: { method: 'biometry', can_change: true } }; ok(F.setHtml().includes('本人確認方式') && F.setHtml().includes('data-setopen="0"'), 'reason: om_settings_panel');
  c.lang = 'en'; ok(F.setBtn().includes('⚙️ Settings') && F.setHtml().includes('>Close settings</button>') && !/設定/.test(F.setBtn() + F.setHtml()), 'reason: om_settings_words_follow_language'); c.lang = 'zh-TW';
  ok(ws.includes("${inboxBtn()}${typeof setBtn === 'function' ? setBtn() : ''}") && ws.includes("${layBarHtml()}${typeof setHtml === 'function' ? setHtml() : ''}${upperHtml}") && ws.includes("if (S.setOpen) { S.om = null; omLoad(); }") && ws.includes("if (os && S.om) { omSet(os.dataset.omset); return; }") && ws.includes("if (x.closest('[data-omask]') && S.om) { S.om.ask = true;"), 'reason: om_wired');
})());
// f163c L1 (a9f3d474f9): clean_empty 收到 trash_changed 後整個 optOpen 重掃，O.items 與 O.picks 換成新 id
{
  const sA = ws.indexOf('  const PLG_RUNS ='), eA = ws.indexOf('  const MKT_ERR =');
  const boxTc = {
    S: { opt: { kind: 'clean', src: 'disk', items: [{ id: 'old_1', path: '/tmp/old', bytes: 100 }], picks: { old_1: true }, trash: { items: 1, bytes: 100 } } },
    hasAct: () => true, render: () => 0, errText: (e) => String(e), FP_SEE: 'see',
    act: async (t) => (t === 'clean_scan' ? { rows: [{ id: 'new_99', path: '/tmp/new', bytes: 200, why: 'log', rule: 'r' }], trash: { items: 2, bytes: 300 } } : {}),
    fingerAct: async () => { throw { body: { reason: 'trash_changed' } }; },
  };
  vm.createContext(boxTc); vm.runInContext(ws.slice(sA, eA) + '\nthis.et = optEmptyTrash;', boxTc);
  lateChecks.push(boxTc.et().then(() => {
    ok(boxTc.S.opt.items.length === 1 && boxTc.S.opt.items[0].id === 'new_99' && boxTc.S.opt.picks.new_99 === true && !boxTc.S.opt.picks.old_1 && boxTc.S.opt.err === '垃圾桶內容變了,請重新確認', 'reason: trash_changed_must_refresh_items_and_picks');
  }));
  // 垃圾桶 0 項 / 未知不出清空鈕、改寫「垃圾桶是空的」，optEmptyTrash 也擋 0 項
  let fpCalled = 0;
  const boxT0 = {
    S: { opt: { kind: 'clean', src: 'disk', items: [], picks: {}, trash: { items: 0, bytes: 0 } } },
    hasAct: () => true, render: () => 0, errText: (e) => String(e), FP_SEE: 'see', esc: (x) => String(x),
    fingerAct: async () => { fpCalled++; return {}; },
  };
  vm.createContext(boxT0); vm.runInContext(ws.slice(sA, eA) + '\nthis.oh = optHtml; this.et = optEmptyTrash;', boxT0);
  const h0 = boxT0.oh();
  ok(!h0.includes('data-opttrash') && h0.includes('垃圾桶是空的'), 'reason: trash_empty_0_must_not_draw_btn');
  boxT0.S.opt.trash = null;
  ok(!boxT0.oh().includes('data-opttrash') && boxT0.oh().includes('沒掃到，再掃一次') && !boxT0.oh().includes('垃圾桶是空的'), 'reason: trash_empty_unknown_must_not_draw_btn');
  boxT0.S.opt.trash = { items: 2, bytes: 1024 };
  ok(boxT0.oh().includes('data-opttrash="1"') && !boxT0.oh().includes('垃圾桶是空的'), 'reason: trash_nonempty_must_draw_btn');
  boxT0.S.opt.trash = { items: 0, bytes: 0 };
  lateChecks.push(boxT0.et().then(() => {
    ok(fpCalled === 0, 'reason: trash_empty_0_must_not_call_fingeract');
  }));
}
// 清理記錄分頁(ebab8 11-28 15:01;草圖 MOCK-cleanlog-ebab8-1128;形狀 6770f REPLY-cleanlog-page-names / DESIGN-cleanlog r4;3e53b PRE-READ-cleanlog-patrol CL2 / CL5 / L1 / L4)
{
  const sA = ws.indexOf('  const PLG_RUNS ='), eA = ws.indexOf('  const MKT_ERR =');
  const MB = 1048576, GB = 1073741824, calls = [];
  const bt = (n, st) => ({ estimated: st === 'not_cleaned' ? n : n + 7 * MB, freed: st === 'freed' ? n : 0, trashed: st === 'in_trash' || st === 'left_trash' ? n : 0 }); // f163c N1:估計值跟實際不同，取錯欄位會紅
  const ENT = [
    { event: 'e1', at: 1795849000, kind: 'manual', host: 'this', items: [{ path: '~/a', bytes: bt(300 * MB, 'in_trash'), why: 'old_version', state: 'in_trash', until: 1796453800 }, { path: '~/b', bytes: bt(100 * MB, 'freed'), why: 'download_cache', state: 'freed', until: 0 }], skipped: [{ path: '~/c', why: 'old_version', reason: 'in_use' }] },
    { event: 'e2', at: 1795830000, kind: 'empty', host: 'this', items: [{ path: '垃圾桶 3 項', bytes: bt(GB, 'freed'), state: 'freed' }] },
    { event: 'e3', at: 1795790000, kind: 'merged_tree', host: 'lin', items: [{ path: '~/wt/x/target', bytes: bt(2 * GB, 'freed'), why: 'merged_tree', state: 'freed' }], more_items: 7 },
    { event: 'e4', at: 1795780000, kind: 'patrol', host: 'this', items: [{ path: '~/wt/y', bytes: bt(5 * GB, 'not_cleaned'), state: 'not_cleaned', result: 'listed', reason: 'not_merged' }], skipped: [{ path: '~/wt/z', reason: 'merge_not_confirmed' }] },
  ];
  const box = {
    S: { opt: { kind: 'clean', src: 'disk', items: [], picks: {}, trash: null } }, acts: ['clean_log'],
    hasAct: (t) => box.acts.includes(t), render: () => 0, errText: (e) => String(e), FP_SEE: 'see', esc: (x) => String(x).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/"/g, '&quot;'),
    tfs: (v, t) => (t == null ? '' : String(t)),
    tparts: (ms) => { const d = new Date(ms + 8 * 3600e3), z = (n) => String(n).padStart(2, '0'); return { mo: z(d.getUTCMonth() + 1), d: z(d.getUTCDate()), h: z(d.getUTCHours()), mi: z(d.getUTCMinutes()) }; },
    act: async (t, b) => { calls.push([t, b]); if (box.fail) throw { body: { reason: 'nope' } }; if (box.empty) return { state: 'ok', cleans: [], more: false }; return b.before ? { state: 'ok', cleans: [{ event: 'e9', at: 1790000000, kind: 'manual', items: [] }], more: false, cut: true } : { state: 'ok', cleans: ENT, more: true, unreadable_lines: 2 }; },
  };
  vm.createContext(box); vm.runInContext(ws.slice(sA, eA) + '\nthis.oh = optHtml; this.cl = clLoad; this.clNew = clNew;', box);
  box.acts = []; ok(!box.oh().includes('data-cltab'), 'reason: cl_tab_without_act'); box.acts = ['clean_log'];
  ok(box.oh().includes('data-cltab="log"') && box.oh().includes('class="on" aria-selected="true" data-cltab="clean"'), 'reason: cl_tab_default_clean');
  box.S.opt.tab = 'log'; box.S.opt.log = box.clNew('month');
  lateChecks.push(box.cl().then(async () => {
    ok(calls.length === 1 && calls[0][0] === 'clean_log' && JSON.stringify(calls[0][1]) === '{"range":"month"}', 'reason: cl_load_body ' + JSON.stringify(calls[0]));
    let h = box.oh();
    ok(!h.includes('optrow') && !h.includes('data-optapply'), 'reason: cl_log_tab_shows_clean_rows');
    ok(h.includes('<span>本月總清量</span><b>2.4 GB</b><em>4 次</em>'), 'reason: cl_total_counts_empty_or_listed ' + (h.match(/總清量<\/span><b>[^<]*<\/b><em>[^<]*/) || [''])[0]);
    ok(h.includes('已真的空出 2.1 GB') && h.includes('還在垃圾桶 300.0 MB'), 'reason: cl_green_orange_split');
    ok(h.includes('<progress class="clo" max="1000" value="1000"></progress><progress class="clg" max="1000" value="877"></progress>'), 'reason: cl_bar_width');
    ok(h.includes('<div class="t2">這台 400.0 MB · 其他主機 2.0 GB(只算已載入的)</div>'), 'reason: cl_this_other_split ' + (h.match(/這台[^<]*/) || [''])[0]);
    ok(h.includes('巡查列出、還沒清 5.0 GB(不算清量)'), 'reason: cl_listed_line');
    ok(h.includes('有 2 列讀不懂，已略過、沒算進總數'), 'reason: cl_bad_rows');
    ok(h.includes('class="ct on" data-clrng="month">每月') && (h.match(/data-clrng=/g) || []).length === 5, 'reason: cl_range_tabs');
    ok(!h.includes('class="cldet"') && (h.match(/aria-expanded="false"/g) || []).length === 4, 'reason: cl_rows_not_folded');
    ok(h.includes('<span class="when">11-28 14:'), 'reason: cl_time_not_taipei ' + (h.match(/class="when">[^<]*/) || [''])[0]);
    ok(h.includes('<span class="cltag auto">已合併的樹</span><span class="cltag host">lin</span>') && h.includes('<span class="cltag empty">清空垃圾桶</span>') && h.includes('<span class="cltag">手動清理</span>') && h.includes('<span class="cltag patrol">巡查(只列沒動)</span>') && !h.includes('cltag host">this'), 'reason: cl_tags');
    ok(h.includes('data-clmore="1"'), 'reason: cl_more_btn_missing');
    box.S.opt.log.open.e1 = true; box.S.opt.log.open.e4 = true; h = box.oh();
    ok(h.includes('<span class="p">~/a</span><span class="b">300.0 MB</span><small>舊版本夾 · <span class="st-t">在垃圾桶，12-05 自動空出</span></small>') && h.includes('下載快取 · <span class="st-e">已空出</span>'), 'reason: cl_row_items');
    ok(h.includes('略過 1 項：~/c（使用中）') && h.includes('~/wt/z（合併還沒經 GitHub 確認）') && h.includes('<span class="hv">只列出，沒動(還沒合)</span>'), 'reason: cl_row_skipped');
    box.S.opt.log.open.e3 = true; ok(box.oh().includes('<div class="clskip">還有 7 項沒列出</div>') && box.oh().includes('已合併的工作樹 · <span class="st-e">已空出</span>'), 'reason: cl_more_items');
    await box.cl(true);
    ok(JSON.stringify(calls[1][1]) === '{"range":"month","before":"e4"}' && box.S.opt.log.runs.length === 5 && !box.S.opt.log.next && !box.oh().includes('data-clmore'), 'reason: cl_more_paging ' + JSON.stringify(calls[1]));
    ok(box.oh().includes('記錄太大，只讀了比較新的部分'), 'reason: cl_cut_note');
    box.S.opt.log.tot = { this: { freed: GB, in_trash: 3 * GB, left_trash: GB, listed: 0, items: 4, cleans: 6 }, others: { freed: 2 * GB, in_trash: 0, left_trash: 0, listed: GB, items: 1, cleans: 3 } };
    ok(box.oh().includes('<b>7.0 GB</b><em>9 次</em>') && box.oh().includes('還在垃圾桶 3.0 GB') && box.oh().includes('已真的空出 3.0 GB') && box.oh().includes('已不在垃圾桶 1.0 GB(可能救回了或另外清掉，不算已空出)') && box.oh().includes('這台 5.0 GB · 其他主機 2.0 GB</div>') && box.oh().includes('巡查列出、還沒清 1.0 GB'), 'reason: cl_server_totals_ignored');
    box.S.opt.log = box.clNew('day'); box.fail = true; await box.cl(); box.fail = false;
    ok(box.oh().includes('class="thm bad"') && box.oh().includes('data-clrng="day">重讀</button>') && !box.oh().includes('總清量') && !box.oh().includes('這段期間沒有清理'), 'reason: cl_err_shows_zero');
    box.S.opt.log = box.clNew('day'); box.empty = true; await box.cl(); box.empty = false;
    ok(box.oh().includes('<span>今天總清量</span><b>0 MB</b><em>0 次</em>') && box.oh().includes('這段期間沒有清理') && !box.oh().includes('class="thm bad"'), 'reason: cl_empty_range');
    box.S.opt.tab = 'clean'; ok(box.oh().includes('目前沒有可處理項目'), 'reason: cl_back_to_clean');
  }));
  // CL2 / CL5:記錄文字全跳脫、垃圾桶 / 狀態不明不算已空出
  {
    const b2 = { S: { opt: { kind: 'clean', tab: 'log', items: [], picks: {}, log: null } }, hasAct: () => true, render: () => 0, errText: (e) => String(e), esc: box.esc, tfs: box.tfs,
      act: async () => ({ state: 'ok', cleans: [{ event: 'x"><img src=x onerror=alert(1)>', at: 1795849000, kind: 'receipt_tree', host: '<img src=x onerror=alert(2)>', items: [{ path: '<img src=x onerror=alert(3)>', bytes: { estimated: 130 * MB, freed: 0, trashed: 100 * MB }, why: '<b>w</b>', state: 'in_trash', level: 2 }, { path: '/p', bytes: 'x', state: 'freed' }, { path: '/q', bytes: { estimated: 60 * MB, freed: 50 * MB, trashed: 0 }, state: 'weird' }, { path: '/r', bytes: { estimated: 9 * MB, freed: 0, trashed: 0 }, state: 'not_cleaned', reason: '<u>' }, { path: '/s', bytes: { estimated: 25 * MB, freed: 0, trashed: 20 * MB }, state: 'left_trash' }], skipped: [{ path: '<svg onload=1>', reason: '<i>' }] }], more: false }) };
    vm.createContext(b2); vm.runInContext(ws.slice(sA, eA) + '\nthis.oh = optHtml; this.cl = clLoad; this.clNew = clNew;', b2);
    b2.S.opt.log = b2.clNew('month');
    lateChecks.push(b2.cl().then(() => {
      b2.S.opt.log.open['x"><img src=x onerror=alert(1)>'] = true; const h = b2.oh();
      ok(!/<img|<svg|<b>w|<i>|<u>/.test(h) && h.includes('&lt;img src=x onerror=alert(3)>'), 'reason: cl_log_text_not_escaped');
      ok(h.includes('還在垃圾桶 100.0 MB') && h.includes('已真的空出 0 MB') && h.includes('<b>120.0 MB</b>') && h.includes('已不在垃圾桶 20.0 MB(') && h.includes('<span class="hv">已不在垃圾桶</span>') && h.includes('<span class="hv">狀態不明</span>'), 'reason: cl_trash_counted_as_freed ' + (h.match(/已真的空出[^<]*/) || [''])[0]);
      ok(h.includes('這台 0 MB · 其他主機 120.0 MB') && h.includes('<span class="cldot cllv2" title="開發產物">◆ 開發產物</span>') && h.includes('<span class="cltag auto">收據樹</span>'), 'reason: cl_host_or_level_dot');
    }));
  }
  // 清理分頁四級(DECISION-cleanup-catalog-ebab8-1128 r1 + r3):分段 + 色條圖示字、每條收合、🟠 不預勾、🔴 不混批、另走 clean_apply_red
  {
    const fp = [], b3 = { S: { version: { os: 'macos' } }, hasAct: (t) => t !== 'clean_log' && t !== 'clean_scan_progress', render: () => 0, errText: (e) => String(e), FP_SEE: 'see', esc: box.esc,
      act: async (t, b) => (t === 'clean_scan' ? { rows: [{ id: 'a', path: '~/.npm/_cacache', bytes: 20 * MB, why: 'download_cache', level: 1, name: 'npm 下載快取', after: '下次安裝重新下載' }, { id: 'b', path: '~/wt/t/', bytes: 4 * GB, why: 'merged', level: 2, if_deleted: 'next_build_slower' }, { id: 'c', path: '~/wt/p06i', bytes: 2 * GB, level: 3, name: '紅收據樹' }, { id: 'd', path: '~/OrbStack', bytes: 131 * GB, level: 4, name: 'OrbStack <img src=x onerror=1>', after: '裡面的系統與資料全部消失', advice: '先在 OrbStack 匯出要留的機器' }, { id: 'e', path: '/x', bytes: 1, level: 9, name: '<img src=x onerror=1>' }], trash: { items: 0, bytes: 0 } } : (fp.push([t, b]), {})),
      fingerAct: async (t, b) => { fp.push([t, b]); return { moved: [], moved_bytes: 0 }; } };
    vm.createContext(b3); vm.runInContext(ws.slice(sA, eA) + '\nthis.oo = optOpen; this.oh = optHtml; this.oa = optApply; this.rv = clReveal; this.rg = clRedGo;', b3);
    lateChecks.push(b3.oo('clean', 'disk').then(async () => {
      const P = b3.S.opt.picks;
      ok(P.a === true && P.b === true && !P.c && !P.d && !P.e, 'reason: cl_level_default_picks ' + JSON.stringify(P));
      let h = b3.oh();
      ok(['● 安全', '◆ 開發產物', '△ 要看一眼', '■ 個人資料'].every((w) => h.replace(/<[^>]*>/g, '').includes(w)) && h.indexOf('cllvh cllv1') < h.indexOf('cllvh cllv2') && h.indexOf('cllvh cllv3') < h.indexOf('cllvh cllv4'), 'reason: cl_level_sections');
      ok(!h.includes('<img') && h.includes('&lt;img src=x onerror=1>'), 'reason: cl_row_name_not_escaped');
      ok(h.includes('<small>2 項 · 2.0 GB</small>') && h.includes('<small>1 項 · 131.0 GB</small>'), 'reason: cl_level_subtotal');
      ok(!h.includes('class="cldet"') && (h.match(/data-clci=/g) || []).length === 5, 'reason: cl_rows_not_folded');
      ok(!/data-optchk="d"[^>]*(disabled|checked)/.test(h), 'reason: cl_red_locked_with_act');
      b3.S.opt.picks.d = true; b3.S.opt.picks.c = true; h = b3.oh();
      ok(h.includes('已選 3 項') && h.includes('含 1 項要看一眼') && h.includes('■ 另勾了 1 項個人資料（131.0 GB）') && h.includes('data-clredopen="1" >紅色刪除 1 項…</button>'), 'reason: cl_red_counted_or_look_note ' + (h.match(/已選[^<]*/) || [''])[0]);
      await b3.oa(); ok(fp.length === 1 && fp[0][0] === 'clean_apply' && JSON.stringify(fp[0][1].ids) === '["a","b","c"]', 'reason: cl_red_sent_to_apply ' + JSON.stringify(fp[0]));
      b3.S.opt.ciOpen = { d: true }; h = b3.oh();
      ok(h.includes('<dt>救回</dt><dd>要另外走「紅色刪除」;先進垃圾桶，7 天內可救回</dd>') && h.includes('data-clreveal="d">在 Finder 打開</button>'), 'reason: cl_red_detail');
      b3.S.version.os = 'windows'; ok(b3.oh().includes('在 檔案總管 打開'), 'reason: cl_reveal_words_win'); b3.S.version.os = 'linux'; ok(b3.oh().includes('在 檔案管理員 打開'), 'reason: cl_reveal_words_linux'); b3.S.version.os = 'macos';
      b3.S.opt.ciOpen = { a: true }; h = b3.oh();
      ok(h.includes('<dt>刪了會怎樣</dt><dd>下次安裝重新下載</dd>') && h.includes('<dd>進垃圾桶，7 天內可救回</dd>') && !h.includes('data-clreveal'), 'reason: cl_safe_detail');
      b3.S.opt.ciOpen = { b: true }; h = b3.oh(); ok(h.includes('<span class="nm">t</span>') && h.includes('<dt>刪了會怎樣</dt><dd>下次編譯會比較慢</dd>'), 'reason: cl_ifdel_or_name_fallback');
      b3.S.opt.ciAll = true; ok((b3.oh().match(/class="cldet"/g) || []).length === 5 && b3.oh().includes('data-clall="1">全部收合'), 'reason: cl_expand_all');
      await b3.rv('d'); ok(fp.length === 2 && fp[1][0] === 'clean_reveal' && fp[1][1].id === 'd', 'reason: cl_reveal_call');
      // r3:風險摘要 + 「送出紅級」;打字在 aibd 原生窗，網頁沒有打字框、不送字串
      b3.S.opt.ciAll = false; b3.S.opt.picks = { a: true, d: true }; b3.S.opt.red = { busy: false, err: '', msg: '' };
      h = b3.oh();
      ok(h.includes('紅色刪除 · 個人資料 1 項<small>131.0 GB</small>') && h.includes('<dt>會失去</dt><dd>裡面的系統與資料全部消失</dd>') && h.includes('<dt>能否救回</dt><dd>先搬進 AIB 垃圾桶，7 天內可救回;要立刻空出空間得再按「立刻清空垃圾桶」,清空後就救不回</dd>') && h.includes('<dt>建議先做</dt><dd>先在 OrbStack 匯出要留的機器</dd>') && !h.includes('data-optapply') && !h.includes('<img'), 'reason: cl_red_risk_page');
      ok(!/<input[^>]*type="text"/.test(h) && h.includes('親手打「紅色刪除」') && h.includes('data-clredgo="1" >送出紅級</button>'), 'reason: cl_red_typing_box_on_page');
      b3.fingerAct = async (t, b) => { fp.push([t, b]); return { moved: [{ id: 'd' }], moved_bytes: 131 * GB }; };
      await b3.rg(); ok(fp.length === 3 && fp[2][0] === 'clean_apply_red' && JSON.stringify(fp[2][1]) === '{"ids":["d"]}', 'reason: cl_red_body ' + JSON.stringify(fp[2]));
      ok(b3.S.opt.red === null && !b3.S.opt.picks.d && b3.S.opt.picks.a && b3.S.opt.msg.startsWith('已把 1 項個人資料搬進垃圾桶'), 'reason: cl_red_after');
      b3.hasAct = (t) => t !== 'clean_log' && t !== 'clean_apply_red'; b3.S.opt.items.push({ id: 'd2', path: '/d2', bytes: 1, level: 4 }); b3.S.opt.picks.d2 = true;
      h = b3.oh(); ok(/data-optchk="d2"[^>]*disabled/.test(h) && !h.includes('data-clredopen'), 'reason: cl_red_open_without_act');
      b3.S.opt.red = { busy: false, err: '', msg: '' }; await b3.rg(); ok(fp.length === 3, 'reason: cl_red_sent_without_act');
      // ebab8 16:16:一張票最多 5 項(aibd 超過拒 too_many_red),頁面分批，一批一張原生確認窗
      b3.hasAct = (t) => t !== 'clean_log';
      for (let k = 1; k <= 7; k++) { b3.S.opt.items.push({ id: 'r' + k, path: '/r' + k, bytes: MB, level: 4 }); b3.S.opt.picks['r' + k] = true; }
      delete b3.S.opt.picks.d2; b3.S.opt.red = { busy: false, err: '', msg: '' };
      h = b3.oh(); ok(h.includes('紅色刪除 · 個人資料 5 項') && h.includes('一次最多 5 項：這次先送上面 5 項，另外 2 項留著勾，下一批再送'), 'reason: cl_red_batch_page');
      b3.fingerAct = async (t, b) => { fp.push([t, b]); return { moved: b.ids.map((id) => ({ id })), moved_bytes: b.ids.length * MB }; };
      await b3.rg(); ok(fp.length === 4 && JSON.stringify(fp[3][1].ids) === '["r1","r2","r3","r4","r5"]' && b3.S.opt.picks.r6 && b3.S.opt.picks.r7 && b3.S.opt.msg.includes('還有 2 項個人資料勾著'), 'reason: cl_red_batch_over_5 ' + JSON.stringify(fp[3] && fp[3][1]));
      b3.fingerAct = async () => { throw { body: { reason: 'too_many_red' } }; }; b3.S.opt.red = { busy: false, err: '', msg: '' };
      await b3.rg(); ok(b3.S.opt.red && b3.S.opt.red.err === '紅色刪除一次最多 5 項，請分批送', 'reason: cl_red_err_words');
    }));
    const b4 = { S: {}, hasAct: (t) => t !== 'clean_scan_progress', render: () => 0, errText: (e) => String(e), esc: (x) => String(x), act: async () => ({ rows: [{ id: 'a', path: '/a', bytes: 5 }, { id: 'b', path: '/b', bytes: 5 }] }) };
    vm.createContext(b4); vm.runInContext(ws.slice(sA, eA) + '\nthis.oo = optOpen;', b4);
    lateChecks.push(b4.oo('clean', 'disk').then(() => ok(b4.S.opt.picks.a && b4.S.opt.picks.b && b4.S.opt.items.every((it) => it.level === 1), 'reason: cl_old_aibd_picks')));
  }
  { // f163c r2 L1:aibd aib-cleanlog LEVELS 的 why 碼逐一都要有字;不認得寫「其他」不印碼;kind 不混進 why
    const cw = vm.createContext({}); vm.runInContext((ws.match(/  const CLEAN_WHY = \{[\s\S]*?\};\n/) || [''])[0] + (ws.match(/  const clWhy = [^\n]*\n/) || [''])[0] + 'this.W = CLEAN_WHY; this.f = clWhy;', cw);
    const LV = ['build_cache', 'green_done', 'emergency', 'node_modules', 'test_browser_profile', 'xcode_cache', 'old_bundle', 'container_image', 'snapshot', 'old_evidence', 'unmerged_tree', 'backup', 'vm_image', 'video', 'browser_data', 'device_backup', 'trash_emptied', 'trash_seven_days', 'merged_tree', 'idle_2h', 'red_48h']; // f163c r3 L1:aib-cleanlog LEVELS 26 碼(LEVELS 在 6770f 分支，這裡照抄)
    const miss = LV.filter((k) => !cw.W[k] || /[a-z]_[a-z]/.test(cw.W[k]));
    ok(!miss.length && cw.f('zz_new') === '其他' && cw.f('') === '' && !('receipt_tree' in cw.W) && !('target' in cw.W) && !('red_receipt' in cw.W), 'reason: cl_why_codes_untranslated ' + miss.join(','));
  }
  { // 08de5 B3:開席設定 found 多 grok / copilot / agy ⇒ 顯示品牌名、不印原碼
    const cs = vm.createContext({}); vm.runInContext((ws.match(/  const SP_NAME = [^\n]*\n/) || [''])[0] + 'this.N = SP_NAME;', cs);
    ok(cs.N.grok === 'Grok' && cs.N.copilot === 'Copilot' && cs.N.agy === 'Antigravity' && cs.N.claude === 'Claude', 'reason: sp_name_new_brands');
  }
  // 90856 n=55 a1c:上面 branch_only 那三條在 aibd 合進來後就跳過 ⇒ 清理卡三個 act 的閘另外無條件核一次,刀才不會因底不同而不咬
  ok(ws.includes("const clRedOn = () => hasAct('clean_apply_red') === true;") && ws.includes("if (!R || R.busy || !clRedOn()) return;") && ws.includes("if (!O || hasAct('clean_reveal') !== true) return;") && ws.includes("${lv === 4 && hasAct('clean_reveal') === true ?") && ws.includes("if (O.kind === 'clean' && hasAct('clean_log') === true) {") && ws.includes("if (!O || O.kind !== 'clean' || hasAct('clean_log') !== true) return;"), 'reason: cl_gates_any_base');
  { // 90856 n=55 a1c CLP2 真 MISS:整合頭上 clean_log 已是 main 的 act,通用的 branch_only 檢查不咬 ⇒ 直接驗:沒有 clean_log act ⇒ 記錄載入直接 return、不打 API
    const a = ws.indexOf('  async function clLoad(more) {'), b = ws.indexOf('\n  }\n', a) + 4;
    const calls = [], bx = { S: { opt: { kind: 'clean' } }, has: false, hasAct: (n) => (n === 'clean_log' ? bx.has : false), act: async (t, q) => { calls.push(t); return { cleans: [], totals: null }; }, render: () => 0, clNew: () => ({ runs: [], bad: 0, rng: 'month' }) };
    vm.createContext(bx); vm.runInContext(ws.slice(a, b) + '\nthis.L = clLoad;', bx);
    lateChecks.push((async () => {
      await bx.L(); ok(calls.length === 0 && !bx.S.opt.log, 'reason: cl_log_no_act_no_call ' + calls.join(','));
      bx.has = true; await bx.L().catch(() => 0); ok(calls.length === 1 && calls[0] === 'clean_log', 'reason: cl_log_act_calls ' + calls.join(','));
    })());
  }
  { // fc7f9 20:0x 預覽 n=56 實測:我加的 function spFix(key) 跟既有 async function spFix(k)(重新安裝)同名,後者蓋前者 ⇒ 灰列印 [object Promise]、每次重畫還可能送 provider_install;
    // 切片測試各自只載一支所以都綠 ⇒ 整頁核:頂層 function 名不准重複(spark 兩支也是同一種錯,一起改)
    const nm = [...ws.matchAll(/^  (?:async )?function ([A-Za-z0-9_$]+)\(/gm)].map((m) => m[1]), seen = new Set(), dup = [];
    for (const x of nm) { if (seen.has(x)) dup.push(x); seen.add(x); }
    ok(nm.length > 500 && dup.length === 0, 'reason: ws_no_duplicate_function ' + dup.join(','));
    ok(!/[^a-zA-Z]spFix\(p\.key\)/.test(ws) && ws.includes("' · ' + spNextStep(p.key) : '')"), 'reason: grey_row_calls_next_step_not_reinstall');
  }
  { // ebab8 19:22 Andy n=55 截圖:灰列只寫「這台沒設定」、沒說下一步 ⇒ 灰列與下拉下面那行都寫按哪(spFix / spNote)
    const sl = (h) => { const i = ws.indexOf(h); return h.startsWith('  function') ? ws.slice(i, ws.indexOf('\n  }\n', i) + 4) : ws.slice(i, ws.indexOf('\n', i) + 1); };
    const fx = vm.createContext({ S: {}, SP_ADD: 'session_policy_add', has: true, esc: (x) => String(x).replace(/[&<>"]/g, (c) => '&#' + c.charCodeAt(0) + ';') });
    fx.hasAct = (n) => n === 'session_policy_add' && fx.has;
    vm.runInContext(['  function spWould(', '  function spNextStep(', '  function spNote(', '  const apPvWhy = '].map(sl).join('') + '\nthis.F = spNextStep; this.N = spNote; this.W = apPvWhy;', fx);
    const grok = { key: 'grok', name: 'Grok', open: false, why: '這台沒設定' }, cop = { key: 'copilot', name: 'Copilot', open: false, why: '這台沒設定' };
    const f0 = fx.F('grok');
    fx.S.sp = { d: { policy: 'loaded', can_add: true, would_add: [{ name: 'copilot', path: '/opt/homebrew/bin/copilot' }] } };
    const f1 = fx.F('copilot'), f2 = fx.F('grok'); fx.has = false; const f3 = fx.F('copilot'); fx.has = true;
    ok(f0 === '這台的開席設定還沒列它,要先在設定裡加上它' && f1 === '按視窗上面的「補登到開席設定」' && f2 === 'AIB 在這台沒找到它的程式,裝好後重開這個視窗' && f3 === '這台的 AIB 現在不讓補登', 'reason: sp_fix_next_step ' + [f0, f1, f2, f3].join('|'));
    ok(fx.W(cop) === '這台沒設定 · 按視窗上面的「補登到開席設定」' && fx.W({ why: '這版還不能開' }) === '這版還不能開' && fx.W({}) === '這台還不能開', 'reason: sp_grey_row_next ' + fx.W(cop));
    const n = fx.N([{ key: 'claude', name: 'Claude', open: true }, grok, cop, { key: 'agy', name: 'Antigravity', open: false, why: '這台沒設定' }, { key: 'codex', name: 'Codex', open: false, why: '這台沒裝' }]);
    ok(n === '<div class="apn anext" role="status">Grok、Antigravity:這台沒設定 · AIB 在這台沒找到它的程式,裝好後重開這個視窗</div><div class="apn anext" role="status">Copilot:這台沒設定 · 按視窗上面的「補登到開席設定」</div>' && fx.N([{ key: 'claude', open: true }]) === '', 'reason: sp_note_under_picker ' + n);
    ok(ws.includes("${tabs}${spNote(PV)}${tp ? `<div class=\"aptp\" role=\"tabpanel\"") && ws.includes(" 現在不能選:${esc(apPvWhy(tp))}</div>"), 'reason: sp_note_wired');
  }
  { // ebab8 18:41 乾淨安裝截圖三條:頻率上限白話 + 時分、結果獨立一行、開不了席的標題改下一步導向、教學格「裝好 Claude 並登入」
    const g = vm.createContext({ REPO_WHY: {} }); vm.runInContext(ws.slice(ws.indexOf('  function gateWhy(e) {'), ws.indexOf('\n  }\n', ws.indexOf('  function gateWhy(e) {')) + 4) + '\nthis.G = gateWhy;', g);
    const l1 = g.G({ reason: 'pair_touch_limited', body: { retry_hms: '18:48:45' } }), l2 = g.G({ reason: 'pair_touch_limited', body: {} });
    ok(l1 === '剛才按太多次指紋,18:48 後再試(10 分鐘最多 3 次、一小時最多 6 次)' && l2 === '剛才按太多次指紋,晚點再試(10 分鐘最多 3 次、一小時最多 6 次)' && !/指紋窗/.test(l1 + l2), 'reason: limit_plain_words ' + l1);
    ok(ws.includes("<span class=\"${R.bad ? 'bad' : 'trs on'} rlmsg\" role=\"status\">") && /\.rlmsg\{display:block/.test(fs.readFileSync(path.join(__dirname, '../dist/ws.css'), 'utf8')), 'reason: relog_msg_own_line');
    ok(ws.includes("${PV.some((p) => p.nl) ? '先登入下面任一家 AI,就能開始加夥伴。' : '還沒有能開的 AI:照下面任一家的「怎麼辦」弄好,就能開始加夥伴。'}") && ws.includes("claude: '裝好 Claude 並登入'") && !ws.includes('找到 Claude 並已登入') && !ws.includes('沒登入或已過期'), 'reason: clean_install_next_step_words');
  }
  { // 6770f(fc7f9 FINDING-seatopen-403 1–6,3e53b 18:08 實際時刻):aibd 給 next_hms ⇒ 寫下兩個時刻、按了也不會跳、共用額度;鈕停到 retry_at、到點恢復
    const cut = (head, end) => { const i = ws.indexOf(head); return ws.slice(i, ws.indexOf(end, i) + end.length); };
    const src = [cut('  const epHms = (x) =>', ';\n'), cut('  const fpLimHms = (b) =>', ';\n'), cut('  const fpLimWhen = (H) =>', ';\n'), cut('  function fpLimSee(e) {', '\n  }\n'), cut('  const fpLimOn = () =>', ';\n'), cut('  const fpLimBtn = () =>', ';\n'), cut('  function fpLeftHtml(A) {', '\n  }\n'), cut('  function gateWhy(e) {', '\n  }\n')].join('');
    const T = []; const g = vm.createContext({ REPO_WHY: {}, S: {}, esc: (x) => String(x), render: () => {}, setTimeout: (f, ms) => { T.push(ms); return 1; }, clearTimeout: () => {}, Date });
    vm.runInContext(src + '\nthis.G = gateWhy; this.see = fpLimSee; this.on = fpLimOn; this.btn = fpLimBtn; this.left = fpLeftHtml;', g);
    const two = g.G({ reason: 'pair_touch_limited', body: { retry_hms: '18:16:23', next_hms: ['18:16:23', '18:21:05'] } }), same = g.G({ reason: 'pair_touch_limited', body: { next_hms: ['18:16:23', '18:16:23'] } });
    ok(two === '剛才按太多次指紋,18:16 後可按 1 次,18:21 後再 1 次;這段時間按了也不會跳出確認(10 分鐘最多 3 次、一小時最多 6 次;配對、搬席、加權限、登記倉、開席共用,取消或沒按也算)' && same.includes(',18:16 後可按 2 次;') && !/指紋窗/.test(two + same), 'reason: limit_next_two_moments ' + two);
    const soon = Math.floor(Date.now() / 1000) + 600;
    g.see({ reason: 'pair_touch_limited', body: { retry_at: soon, retry_hms: '18:16:23', next_hms: ['18:16:23', '18:21:05'] } });
    ok(g.on() && g.btn() === '18:16 後可再按' && T.length === 1 && T[0] > 599000 && T[0] < 601000, 'reason: limit_stops_the_button ' + g.btn() + ' ' + T);
    g.S.fpLim = null; g.see({ reason: 'pair_touch_busy', body: { retry_at: soon } }); g.see({ reason: 'pair_touch_limited', body: { retry_at: 1 } });
    ok(!g.on() && T.length === 1, 'reason: limit_only_its_own_code_and_future');
    g.S.oc = { d: { touch: { remaining: 2, next_at: [], next_hms: ['18:00:00', '18:00:00'] } } };
    const l2 = g.left({ mode: 'dgrs' }); g.S.oc.d.touch = { remaining: 0, next_hms: ['18:16:23', '18:21:05'] }; const l0 = g.left({ mode: 'dgrs' }), lw = g.left({ mode: 'work' }); g.S.oc.d = {}; const ln = g.left({ mode: 'dgrs' });
    ok(l2.includes('現在還能連續按指紋 2 次(配對、搬席、加權限、登記倉、開席共用;取消或沒按也算)') && l0.includes('現在不能再按指紋,18:16 後可按 1 次,18:21 後再 1 次') && lw === '' && ln === '', 'reason: limit_left_before_pressing ' + l0);
    { // c2f0b 9778bccc3f M1:aibd 只給秒數(Windows 沒 date、不給 *_hms)⇒ 頁面照本機時區寫,不是整句空
      const hm = (x) => { const d = new Date(x * 1000); return String(d.getHours()).padStart(2, '0') + ':' + String(d.getMinutes()).padStart(2, '0'); };
      const a1 = Math.floor(Date.now() / 1000) + 700, a2 = a1 + 282;
      const w = g.G({ reason: 'pair_touch_limited', body: { retry_at: a1, next_at: [a1, a2] } }), w1 = g.G({ reason: 'pair_touch_limited', body: { retry_at: a1 } });
      g.S.fpLim = null; g.see({ reason: 'pair_touch_limited', body: { retry_at: a1, next_at: [a1, a2] } });
      g.S.oc = { d: { touch: { remaining: 0, next_at: [a1, a2] } } }; const lt = g.left({ mode: 'dgrs' });
      ok(w.includes(',' + hm(a1) + ' 後可按 1 次,' + hm(a2) + ' 後再 1 次;') && w1.includes(',' + hm(a1) + ' 後再試') && g.btn() === hm(a1) + ' 後可再按' && lt.includes('現在不能再按指紋,' + hm(a1) + ' 後可按 1 次'), 'reason: limit_times_from_seconds ' + w + ' | ' + w1 + ' | ' + g.btn());
      g.S.fpLim = null; T.length = 1;
    }
    ok(ws.includes("try { r = await act(type, body); } catch (e) { fpLimSee(e); throw e; }") && ws.includes("${lim || A.busy || !pv || !A.plan || tpGrey ? 'disabled' : ''}") && ws.includes("esc(lim ? step : ") && ws.includes("${F.busy || fpLimOn() ? 'disabled' : ''}") && ws.includes('${apGrp(A)}${fpLeftHtml(A)}') && ws.includes("const lim = !A.busy && A.mode === 'dgrs' && fpLimOn();"), 'reason: limit_wired');
  }
  { // 6770f(fc7f9 FINDING-seatopen-settings-changed 1–9,Andy 17:42 / 18:21):倉設定改過 ⇒ 白話 + 變了哪些 + 錯誤卡直接給重新登記鈕(展開存哪裡、預填)
    const cut = (head, end) => { const i = ws.indexOf(head); return ws.slice(i, ws.indexOf(end, i) + end.length); };
    const g = vm.createContext({ S: {}, esc: (x) => String(x), fpLimOn: () => false, fpLimBtn: () => 'X' });
    vm.runInContext(cut('  const pscOf = (e, repo) =>', ';\n') + cut('  function pscHtml(A) {', '\n  }\n') + '\nthis.of = pscOf; this.h = pscHtml;', g);
    const e = { status: 400, reason: 'project_settings_changed', body: { reason: 'project_settings_changed', repo: 'ez2-aib', path: '/Users/x/ez2-aib', changed: ['.git/config', 'CLAUDE.md'] } };
    const P = g.of(e, 'other'), h = g.h({ psc: P });
    ok(P.name === 'ez2-aib' && P.path === '/Users/x/ez2-aib' && P.changed.join() === '.git/config,CLAUDE.md' && g.of({ reason: 'repo', body: {} }, 'x') === null && g.of({ reason: 'project_settings_changed', body: { changed: ['?'] } }, 'old').name === 'old' && g.of({ reason: 'project_settings_changed', body: { changed: ['?'] } }, 'old').changed.length === 0, 'reason: psc_reads_aibds_fields');
    { const f = g.of({ status: 400, body: { reason: 'project_settings_changed', repo: 'r', fingerprint_asked: false } }), t = g.of({ status: 400, body: { reason: 'project_settings_changed', repo: 'r', fingerprint_asked: true } }), n = g.of({ status: 400, body: { reason: 'project_settings_changed', repo: 'r' } });
      ok(g.h({ psc: f }).includes('這次沒有用到指紋') && g.h({ psc: t }).includes('這次已經用掉一次指紋') && !/這次(沒有用到|已經用掉)/.test(g.h({ psc: n })), 'reason: psc_says_if_asked'); } // fc7f9 N3
    ok(h.includes('變了的:<b>.git/config、CLAUDE.md</b>') && h.includes('data-addpsc="1"') && h.includes('重新登記 ez2-aib') && h.includes('塞設定') && g.h({ psc: null }) === '', 'reason: psc_card ' + h);
    g.fpLimOn = () => true; ok(g.h({ psc: P }).includes('disabled>X<'), 'reason: psc_card_waits_for_the_limit');
    ok(ws.includes('${pscHtml(A)}') && ws.includes("S.add.rowOpen = 'repo'; S.add.repoF = { name: P.name || '', path: P.path || '' }; S.add.reveal = true;") && ws.includes("A.psc = body0 && body0.repo ? pscOf(e, body0.repo) : null;") && ws.includes('A.key = idem(); A.psc = null; }'), 'reason: psc_wired');
    const i0 = ws.indexOf('  function addErr(e) {'), ae = ws.slice(i0, ws.indexOf('\n  }\n', i0) + 4), cx = vm.createContext({ REPO_WHY: { project_settings_changed: 'RW' }, HS_WHY: {}, fpRefused: () => null, errText: () => 'ET' }); vm.runInContext(ae + '\nthis.f = addErr;', cx);
    ok(cx.f({ status: 400, code: 'invalid_request', reason: 'project_settings_changed' }) === 'RW' && cx.f({ status: 400, code: 'invalid_request', reason: 'zz_new' }) === 'AIB 拒絕了這個動作(zz_new)', 'reason: add_err_repo_words');
    ok(/project_settings_changed: \['倉裡的專案設定/.test(ws) && /\.adlg\.ap\{scroll-padding-bottom:84px\}/.test(fs.readFileSync(path.join(__dirname, '../dist/ws.css'), 'utf8')), 'reason: psc_card_words_and_footer_room');
  }
  { // ebab8 11-29 04:42(Andy 截圖「對應的 AI品牌Logo 都沒有出現」):五家都用自己的標誌、官方檔同登入卡那份;沒檔的寫字、不認得的不當 Claude
    const a = ws.indexOf('  const PV_KEY = {'), b = ws.indexOf('  const modelText = (s) =>', a);
    const lgx = { esc: (x) => String(x).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c])) };
    vm.createContext(lgx); vm.runInContext((ws.match(/  const RELOG_LOGO = \{[\s\S]*?\n  \};\n/) || [''])[0] + ws.slice(a, b) + '\nthis.X = { pvKey, brandMark, brandBox, brandAvatar, seatAvatar, BRAND, R: RELOG_LOGO };', lgx);
    const X = lgx.X, src = (h) => (/<img class="lgi lgi-[a-z]+" src="([^"]+)"/.exec(h) || [])[1];
    ok(a > 0 && b > a && X && X.R, 'reason: brand_block_found');
    for (const [p, k] of [['claude', 'claude'], ['codex', 'codex'], ['grok', 'grok'], ['copilot', 'copilot'], ['agy', 'agy'], ['antigravity', 'agy'], ['gemini', 'agy'], ['Copilot', 'copilot'], ['openai', 'codex'], ['github', 'copilot']]) ok(X.pvKey(p) === k && src(X.brandMark(X.pvKey(p))) === X.R[k], 'reason: brand_official_logo ' + p);
    ok(X.R.agy && require('crypto').createHash('sha256').update(Buffer.from(X.R.agy.split(',')[1], 'base64')).digest('hex') === '193ba1805de11c23cd0c7a1df92aa0a886708e57350f6f7766100afe5befed73' && X.R.agy.startsWith('data:image/png;base64,'), 'reason: brand_agy_official_bytes');
    ok(['__proto__', 'constructor', 'toString', 'hasOwnProperty'].every((p) => X.pvKey(p) === ''), 'reason: brand_key_own_only');
    ok(X.pvKey('mystery') === '' && X.brandMark('') === '<b class="lgt">?</b>' && !X.brandMark('').includes(X.R.claude), 'reason: brand_unknown_not_claude');
    const keys = ['claude', 'codex', 'agy', 'grok', 'copilot'].map((k) => X.BRAND[k]); ok(new Set(keys).size === 5 && keys.every(Boolean), 'reason: brand_five_distinct ' + JSON.stringify(keys));
    ok(X.brandBox('copilot', 'apmav') === '<span class="lg sm bp apmav" aria-hidden="true">' + X.brandMark('copilot') + '</span>' && X.brandBox('nope').startsWith('<span class="lg sm bn"'), 'reason: brand_box');
    ok(ws.includes("    const av = seatAvatar(s), b = av.cls;") && ws.includes('aria-label="${esc(tip)}">${av.mark}${isLegacy(s) ?'), 'reason: brand_logo_uses_mark');
    { // 頭像單一入口:各處不自己拼品牌圖;seatAvatar 預設 = 品牌官方圖
      const av = X.seatAvatar({ provider: 'grok' }), bv = X.brandAvatar('grok');
      ok(av && av.key === 'grok' && av.cls === 'bk' && av.mark === bv.mark && src(av.mark) === X.R.grok && X.seatAvatar(null).cls === 'bn', 'reason: avatar_entry_default_brand');
      const lgSpans = (ws.match(/<span class="lg [^"]*"/g) || []).filter((x) => !/^<span class="lg sm (you|allg|imp)"$/.test(x)), marks = (ws.match(/brandMark\(/g) || []).length;
      ok(lgSpans.length === 3 && marks === 2, 'reason: avatar_single_entry ' + lgSpans.length + '/' + marks);
    }
    ok(ws.includes("${typeof brandBox === 'function' ? brandBox(p.key) : ''}${esc(p.name)}</button>`") && ws.includes("${typeof brandBox === 'function' ? brandBox(x.provider, 'apmav') :"), 'reason: brand_tabs_and_seat_list');
    ok(!/(?<![A-Z_])ICON[\[.]/.test(ws) && !/\|\| 'bc'/.test(ws), 'reason: brand_old_glyphs_gone');
    const css = fs.readFileSync(path.join(__dirname, '../dist/ws.css'), 'utf8');
    ok(/\.lg\.bc,\.lg\.bx,\.lg\.bg,\.lg\.bk,\.lg\.bp,\.lg\.bn\{background:#0c0d10;/.test(css) && /\.lg\.bk\{background:#fff;/.test(css) && /\.lg \.lgi-codex\{padding:0\}/.test(css), 'reason: brand_css_neutral_square');
  }
  { // ebab8 11-29 04:47(Andy:下拉醜、排序要能拖、說明收合):自製選單 / 說明收合 / 拖曳把手
    const fx = (h) => { const i = ws.indexOf(h); return ws.slice(i, ws.indexOf('\n  }\n', i) + 4); }, ln = (h) => { const i = ws.indexOf(h); return ws.slice(i, ws.indexOf('\n', i) + 1); };
    const dx = { S: {}, esc: (x) => String(x).replace(/[&<>"]/g, (c) => '&#' + c.charCodeAt(0) + ';'), chvSpan: (o) => (o ? '<i>^</i>' : '<i>v</i>'), picked: [], renders: 0, focus: [] };
    dx.render = () => { dx.renders++; }; dx.ddFocus = (k, l) => dx.focus.push(k + ':' + l); dx.ddPick = (k, v) => dx.picked.push([k, v]);
    vm.createContext(dx); vm.runInContext(fx('  function ddHtml(') + fx('  function ddClick(') + ln('  const apTip = ') + 'let apHelpSink = null;\nthis.X = { ddHtml, ddClick, apTip, sink: (v) => { apHelpSink = v; }, get: () => apHelpSink };', dx);
    const X = dx.X, it = [{ v: 'a', t: 'A<b>' }, { v: 'b', t: 'B', sel: true }, { v: 'c', t: 'C', off: true }];
    const shut = X.ddHtml('m', '模型', it), open0 = (dx.S.dd = 'm', X.ddHtml('m', '模型', it)), dis = X.ddHtml('m', '模型', it, true); dx.S.dd = null;
    ok(shut.includes('<button type="button" class="k ddb" data-ddk="m" aria-haspopup="listbox" aria-expanded="false" aria-label="模型"><span class="ddv">B</span>') && !shut.includes('role="listbox"') && !/<select/.test(shut + open0), 'reason: dd_closed_shows_picked');
    ok(open0.includes('aria-expanded="true"') && open0.includes('role="listbox" aria-label="模型"') && open0.includes('aria-selected="false" data-ddpick="m" data-ddv="a">A&#60;b&#62;</button>') && open0.includes('class="ddo on" aria-selected="true" data-ddpick="m" data-ddv="b">B</button>') && open0.includes('data-ddv="c" disabled>C</button>'), 'reason: dd_open_lists_options');
    ok(dis.includes(' disabled><span class="ddv">B</span>') && !dis.includes('role="listbox"'), 'reason: dd_disabled_no_list');
    const el = (m, inDd) => ({ closest: (sel) => { const k = (/^\[data-([a-z]+)\]$/.exec(sel) || [])[1]; if (sel === '.dd') return inDd ? {} : null; return k && Object.prototype.hasOwnProperty.call(m, k) ? Object.assign({ dataset: { [k]: m[k] } }, m.dis ? { disabled: true } : {}, m.v != null ? { dataset: { [k]: m[k], ddv: m.v } } : {}) : null; } });
    ok(X.ddClick(el({ ddk: 'm' })) === true && dx.S.dd === 'm' && dx.focus.pop() === 'm:true' && X.ddClick(el({ ddk: 'm' })) === true && dx.S.dd === null && dx.focus.pop() === 'm:false', 'reason: dd_button_toggles');
    dx.S.dd = 'm'; ok(X.ddClick(el({ ddpick: 'm', v: 'b' }, true)) === true && dx.S.dd === null && JSON.stringify(dx.picked) === '[["m","b"]]', 'reason: dd_pick_calls_pick ' + JSON.stringify(dx.picked));
    dx.S.dd = 'm'; ok(X.ddClick(el({ ddpick: 'm', v: 'c', dis: 1 }, true)) === true && dx.picked.length === 1 && dx.S.dd === 'm', 'reason: dd_disabled_option_not_picked');
    const r0 = dx.renders; ok(X.ddClick(el({ other: 1 })) === false && dx.S.dd === null && dx.renders === r0 + 1 && X.ddClick(el({ other: 1 })) === false && dx.renders === r0 + 1, 'reason: dd_click_outside_closes');
    ok(ws.includes("    if (ddClick(x)) return;\n") && ws.includes("if (S.dd && e.key === 'Escape') { const k = S.dd; S.dd = null;") && ws.includes("if (e.target.dataset && e.target.dataset.ddk && /^(ArrowDown|ArrowUp)$/.test(e.key)") && ws.includes("const j = e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : (i + (e.key === 'ArrowDown' ? 1 : -1) + n) % n;"), 'reason: dd_keyboard_wired');
    // 說明收合:收的時候不畫、交給說明;沒在收(席位面板)照畫
    X.sink(null); ok(X.apTip('<i>x</i>') === '<i>x</i>' && X.apTip('') === '', 'reason: help_inline_when_not_collecting');
    const H = []; X.sink(H); ok(X.apTip('<i>x</i>') === '' && JSON.stringify(H) === '["<i>x</i>"]', 'reason: help_collected'); X.sink(null);
    const ad = fx('  function addHtml() {');
    ok(ad.includes("const helpBox = `<div class=\"aphelp${S.apHelp ? ' open' : ''}\"><button type=\"button\" class=\"k sm2 aphb\" data-aphelp=\"1\" aria-expanded=\"${!!S.apHelp}\">${chvSpan(!!S.apHelp)}說明</button>${S.apHelp ? `<div class=\"aphx\">${apH.join('')}</div>` : ''}</div>`;") && ad.includes("} finally { apH = apHelpSink || []; apHelpSink = null; }") && ws.includes("if (x.closest('[data-aphelp]')) { S.apHelp = !S.apHelp; render();"), 'reason: help_folded_by_default');
    ok(['帳號額度(AIB 從 ${esc(p.name)} 自己回報', '<div class="apn sofact">', 'BRAND_WHAT[pv.key]', '沒另外指定模型的席都用這個'].every((k) => { const i = ws.indexOf(k); return i > 0 && ws.lastIndexOf("(typeof apTip === 'function' ? apTip : String)(", i) > ws.lastIndexOf('\n', i); }), 'reason: help_long_words_collected');
    // 拖曳:把手 pointer 事件,放開那一列 = 新位置;鍵盤在把手上 ↑↓
    ok(ws.includes("const g = e.target.closest && e.target.closest('[data-sogrip]'); if (!g || (e.pointerType === 'mouse' && e.button !== 0)) return;") && ws.includes("e.preventDefault(); S.soDrag = { id: g.dataset.sogrip, A };") && /\.sorow \.sogrip\{touch-action:none;min-width:44px;min-height:44px/.test(read('apps/web/dist/ws.css')), 'reason: so_drag_pointer_wired');
  }
  { // Andy 11-29 04:58 重設券鈕:帶到官方頁、客戶自己按(3e53b 05:01:寫死、只 https、主機名完全相等、無查詢字串、新分頁 noopener noreferrer)
    const i = ws.indexOf('  const RESET_PAGE = '), j = ws.indexOf('  function apPvUse(p) {', i), rx = { esc: (x) => String(x).replace(/[&<>"]/g, (c) => '&#' + c.charCodeAt(0) + ';') };
    vm.createContext(rx); vm.runInContext(ws.slice(i, j) + '\nthis.X = { RESET_PAGE, resetHref, resetRow };', rx); const X = rx.X;
    ok(JSON.stringify(Object.keys(X.RESET_PAGE).map((k) => [k, X.resetHref(k)])) === '[["claude","https://claude.ai/settings/usage"],["codex","https://chatgpt.com/codex/settings/usage"],["copilot","https://github.com/settings/copilot"],["grok","https://grok.com/dashboard/billing"]]', 'reason: reset_page_table');
    ok(['agy', '', '__proto__', 'constructor'].every((k) => X.resetHref(k) === '' && X.resetRow(k, 'x') === ''), 'reason: reset_none_without_official_page');
    X.RESET_PAGE.grok = ['grok.com.evil.test', '/x']; X.RESET_PAGE.claude = ['claude.ai', '/settings/usage?seat=s_1']; X.RESET_PAGE.copilot = ['GitHub.com', '/settings/copilot'];
    ok(X.resetHref('grok') === '' && X.resetHref('claude') === '' && X.resetHref('copilot') === '', 'reason: reset_host_exact_no_query');
    X.RESET_PAGE.claude = ['claude.ai', '/settings/usage'];
    ok(X.resetRow('claude', 'Claude<b>') === '<div class="aprst"><a class="k sm2" href="https://claude.ai/settings/usage" target="_blank" rel="noopener noreferrer">到 Claude&#60;b&#62; 官方頁看用量 / 重設 ↗</a></div>', 'reason: reset_row_markup ' + X.resetRow('claude', 'Claude'));
    { // 08de5 d632e01c3d 重設券:只 codex、只顯示;種類 [A-Za-z0-9_]{1,32}、張數 1–50、名稱截 64、全 esc;沒 resets 鍵就不畫
      rx.S = { usage: { providers: { codex: { quota: { resets: { available: 3, kinds: [{ kind: 'weekly_reset', count: 2, expires_at: 1900000000, title: '每週<b>重設' }, { kind: 'bad kind!', count: 9 }, { kind: 'x', count: 1 }, { kind: 'y', count: 0 }, { kind: 'z', count: 99 }] } } } } } };
      const r = rx.X.resetRow('codex', 'Codex');
      ok(r.startsWith('<div class="aprc"><b>可用重設券 3 張</b><span class="aprci">每週&#60;b&#62;重設 × 2(最近 ') && r.includes(' 到期)</span><span class="aprci">x × 1</span><small>') && !r.includes('bad kind') && !r.includes('× 0') && !r.includes('× 99') && r.includes('class="aprst"'), 'reason: reset_credits_markup ' + r.slice(0, 300));
      rx.S.usage.providers.codex.quota.resets = { kinds: [{ kind: 'a', count: 2 }, { kind: 'b', count: 1 }] };
      ok(rx.X.resetRow('codex', 'Codex').includes('可用重設券 3 張'), 'reason: reset_credits_sum_without_available');
      ok(rx.X.resetRow('claude', 'Claude').indexOf('aprc') < 0 && (delete rx.S.usage.providers.codex.quota.resets, rx.X.resetRow('codex', 'Codex').indexOf('aprc') < 0) && (rx.S.usage.providers = Object.create({ codex: { quota: { resets: { available: 5, kinds: [] } } } }), rx.X.resetRow('codex', 'Codex').indexOf('aprc') < 0), 'reason: reset_credits_only_codex_own');
    }
    ok(ws.includes("+ apQuota(p) + (typeof resetRow === 'function' && typeof pvKey === 'function' ? resetRow(pvKey(p.id), p.name) : '');") && !/act\(['"][a-z_]*reset/.test(ws), 'reason: reset_row_wired_no_act');
  }
  lateChecks.push((async () => { // 08de5 6e5aa6c3c6 L2:試跑中 10 條 GET 回 501 —— 進度樹退回用戶資料夾、開文件寫白話;主機清單在 allSettled 裡,被拒只是不換
    const lt = 'async function loadTree() {' + (ws.split('  async function loadTree() {')[1] || '').split('\n  }\n')[0] + '\n}';
    const tx = { S: {}, fetched: [], get: async () => { const e = new Error('x'); e.status = 501; e.reason = 'dry_run_unsupported'; throw e; }, fetch: async (p) => { tx.fetched.push(p); return { ok: false }; }, render: () => 0, renderSoft: () => 0, console };
    vm.createContext(tx); let thrown = null; try { vm.runInContext(lt + '\nthis.lt = loadTree;', tx); await tx.lt(); } catch (e) { thrown = e; }
    ok(!thrown && JSON.stringify(tx.fetched) === '["/tree.json"]', 'reason: dry_tree_falls_back ' + (thrown && thrown.message) + JSON.stringify(tx.fetched));
    ok(ws.includes("bad = r.status === 501 && j.reason === 'dry_run_unsupported' ? '試跑中不能開文件(開文件會留讀取紀錄);試跑結束再開'"), 'reason: dry_doc_words');
    ok(/Promise\.allSettled\(\[\n[^\n]*\n[^\n]*soft\(get\('\/api\/v1\/hosts', bopt\)\),\n      \]\)/.test(ws), 'reason: hosts_read_in_allsettled');
  })());
  lateChecks.push((async () => { // 08de5 預覽試跑 3895d9fb18a(fc7f9 NOTE-pvtry-takeover §二):色帶只照 aibd、試跑直送拿 would、不支援的不送、結果卡寫沒有寫入
    // 色帶
    const a = ws.indexOf('  // 預覽試跑(DESIGN-preview-dryrun'), b = ws.indexOf('  const pvBar = () => wlBar() + dryBar() + pvBar0();', a);
    ok(a > 0 && b > a, 'reason: dry_block_found');
    const tm = [], dsent = []; const dx = { S: {}, acts: ['dryrun_state'], esc: (x) => String(x).replace(/&/g, '&amp;').replace(/</g, '&lt;'), fpSay: (t) => t, renderSoft: () => 0, setTimeout: (f, ms) => { tm.push(ms); return 1; }, act: async (ty, bd) => { dsent.push(ty); return { dry_run: false }; } };
    dx.hasAct = (x) => dx.acts.includes(x);
    vm.createContext(dx); vm.runInContext(ws.slice(a, b) + '\nthis.X = { dryNote, dryCheck, dryBar, DRY_ACTS };', dx);
    const D = dx.X;
    ok(D.dryBar() === '', 'reason: dry_bar_off_by_default');
    D.dryNote({ dry_run: true, band: '試跑中:不會跳指紋、不會寫入', until: 1795870000 }); let h = D.dryBar();
    ok(dx.S.dryRun === true && h.includes('role="status"') && h.includes('🧪 試跑中:不會跳指紋、不會寫入') && h.includes('只有清理、清空垃圾桶、優化能試跑') && /\d{2}:\d{2} 自動關/.test(h), 'reason: dry_bar_on ' + h);
    tm.length = 0; D.dryNote({ any: 1 }); D.dryNote({ other: 2 }); ok(dx.S.dryRun === true && tm.filter((x) => x === 3000).length === 1, 'reason: dry_missing_field_asks_not_off ' + JSON.stringify(tm));
    D.dryNote({ dry_run: true, band: 'a‮b' }); ok(!D.dryBar().includes('a‮b'), 'reason: dry_band_bad_chars_dropped');
    D.dryNote({ dry_run: false }); ok(dx.S.dryRun === false && D.dryBar() === '', 'reason: dry_off_only_when_said');
    await D.dryCheck(); dx.acts = []; await D.dryCheck(); ok(JSON.stringify(dsent) === '["dryrun_state"]', 'reason: dry_check_needs_act ' + JSON.stringify(dsent));
    ok(JSON.stringify(D.DRY_ACTS) === '["clean_apply","clean_empty","perf_apply"]', 'reason: dry_acts_three');
    ok(ws.includes("if (j && typeof j === 'object' && !Array.isArray(j) && typeof dryNote === 'function') dryNote(j);") && ws.indexOf('dryNote(j);') < ws.indexOf("if (!r.ok) { const er = new ApiError(") && ws.includes("if (typeof dryCheck === 'function' && inPreview()) dryCheck();"), 'reason: dry_wired_to_every_answer');
    // fingerAct 試跑
    const blk = 'const FP_MODE' + (ws.split('  const FP_MODE')[1] || '').split('  const REPO_WHY = {')[0];
    const calls = [], gets = [], tms = []; let script = [];
    const nodes = {}, mk = () => ({ id: '', className: '', innerHTML: '', parentNode: null, dataset: {}, querySelector: () => null, remove() { delete nodes[this.id]; }, addEventListener() {} });
    const body = { appendChild(x) { x.parentNode = body; nodes[x.id] = x; } };
    const fx = vm.createContext({ document: { body, getElementById: (id) => nodes[id] || null, querySelector: () => null, createElement: () => mk() }, Date, Math, Number, String, Array, JSON, Object, Error, Promise, crypto: globalThis.crypto, TextEncoder, Uint8Array,
      setTimeout: (f, ms) => { tms.push(ms); return ms >= 1000 && ms < 3000 ? Promise.resolve().then(f) : 0; }, clearTimeout: () => {}, esc: (x) => String(x).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c])),
      S: {}, seatById: () => null, seatShort: (x) => String(x), personas: () => [], REPO_WHY: {}, soft: (p) => p, get: async (p) => { gets.push(p); return { state: 'approved' }; }, optSize: (n) => (n / 1024).toFixed(1) + ' KB',
      act: async (ty, bd) => { calls.push([ty, JSON.parse(JSON.stringify(bd))]); return script.shift(); } });
    vm.runInContext(blk + '\nthis.FPC = FPC; this.fpcHtml = fpcHtml; this.fingerAct = fingerAct; this.fpcDone = fpcDone;', fx);
    fx.DRY_ACTS = D.DRY_ACTS;
    const W = { move: [{ id: 'a', path: '/x/<b>', bytes: 2048 }], purge: [{ item: 'old-1', bytes: 1024 }], skip: [{ id: 'c', reason: 'already_lowered' }, { id: 'd', reason: 'Bad<x>' }] };
    script = [{ __status: 202, ticket: 'dt_1', dry_run: true, band: 'b' }, { done: false, dry_run: true, words: '試跑:沒有寫入', would: W }];
    const out = await fx.fingerAct('clean_apply', { ids: ['a'] }); h = fx.fpcHtml(fx.FPC.cur);
    ok(out && out.dry_run === true && calls.length === 2 && calls[1][1].ticket === 'dt_1' && !gets.length, 'reason: dry_finger_resends_no_poll ' + JSON.stringify(calls) + gets.length);
    ok(h.includes('🧪 試跑:') && h.includes('試跑:沒有寫入。') && !h.includes('已執行') && h.includes('會搬進垃圾桶 1 項') && h.includes('/x/&lt;b&gt;(2.0 KB)') && h.includes('會順手清掉(滿 7 天的舊項目) 1 項') && h.includes('c(已經降過)') && h.includes('<li>d</li>') && !h.includes('Bad') && h.includes('data-fpcok="1"'), 'reason: dry_card_would ' + h.slice(0, 600));
    ok(!tms.includes(4000), 'reason: dry_card_stays_until_ok ' + JSON.stringify(tms));
    ok(h.includes('3 條 · 大小未知') === false && fx.fpcHtml(fx.FPC.cur).includes('1 條 · 大小未知(這頁沒有掃描清單)'), 'reason: clean_card_no_list_not_zero'); // ebab8 23:16:沒有掃描清單時不寫 0 MB
    fx.S.opt = { kind: 'clean', items: [{ id: 'a', path: '/x', bytes: 2048 }] }; ok((fx.FP_WHAT_C || vm.runInContext('FP_WHAT', fx)).clean_apply({ ids: ['a'] })[1][0][1] === '1 條 · 2.0 KB', 'reason: clean_card_sums_list'); fx.S.opt = undefined;
    calls.length = 0; script = [{ __status: 202, ticket: 'dt_2', dry_run: true }, { done: false, dry_run: true, would: { move: Array.from({ length: 11 }, (_, i) => ({ id: 'i' + i, path: '/p' + i })) } }]; await fx.fingerAct('clean_apply', { ids: ['x'] });
    ok(fx.fpcHtml(fx.FPC.cur).includes('還有 1 項沒列出') && !fx.fpcHtml(fx.FPC.cur).includes('/p10'), 'reason: dry_card_ten_then_more');
    script = [{ __status: 202, ticket: 'dt_3', dry_run: true }, { done: false, dry_run: true, would: {} }]; await fx.fingerAct('clean_empty', {});
    ok(fx.fpcHtml(fx.FPC.cur).includes('這一次不會動到任何東西'), 'reason: dry_card_empty_words');
    script = [{ __status: 202, ticket: 'dt_5', dry_run: true }, { __status: 202, ticket: 'ot_5' }]; await fx.fingerAct('clean_empty', {}); h = fx.fpcHtml(fx.FPC.cur);
    ok(h.includes('試跑剛好結束,這次沒有執行,請再按一次') && !h.includes('這一次不會動到任何東西') && !h.includes('試跑:沒有寫入。'), 'reason: dry_ended_midway_no_guess ' + h.slice(0, 300)); // 3e53b 9c971 N1
    // 試跑中:不支援的不送;支援的照送
    calls.length = 0; fx.S.dryRun = true; let er = null; try { await fx.fingerAct('seat_trust', { seat_id: 's' }); } catch (e) { er = e; }
    ok(er && er.reason === 'dry_run_unsupported' && calls.length === 0, 'reason: dry_unsupported_not_sent');
    script = [{ __status: 202, ticket: 'dt_4', dry_run: true }, { done: false, dry_run: true, would: {} }]; await fx.fingerAct('perf_apply', { items: [] }); ok(calls.length === 2, 'reason: dry_supported_still_sent');
    // 指紋等到一半切成試跑:寫試跑,不寫已執行
    fx.S.dryRun = false; calls.length = 0; script = [{ __status: 202, ticket: 'ot_9', expires_at: new Date(Date.now() + 60000).toISOString() }, { done: false, dry_run: true, would: { lower: [{ id: 'p1', seat: 'ab12c' }] } }];
    await fx.fingerAct('perf_apply', { items: [] }); h = fx.fpcHtml(fx.FPC.cur); ok(h.includes('🧪 試跑:') && h.includes('@ab12c') && !h.includes('已執行'), 'reason: dry_mid_wait_says_dry ' + h.slice(0, 300));
    // 清理 / 清空 / 優化:試跑回來畫面不動;501 白話
    ok((ws.match(/if \(res && res\.dry_run === true\) \{ O\.msg = DRY_MSG; render\(\); return; \}/g) || []).length === 2 && ws.includes("  const DRY_MSG = '試跑:沒有寫入,這一頁的清單照舊;會做什麼列在下方的驗證卡上';"), 'reason: dry_opt_screen_unchanged');
    ok(ws.includes("OPT_ERR = { dry_run_unsupported: '試跑中,這個動作不會做', already_lowered: '已經降過優先級',") && ws.includes("if (e && (e.reason === 'dry_run_unsupported' || (e.body && e.body.reason === 'dry_run_unsupported'))) return '試跑中,這個動作不會做"), 'reason: dry_501_words');
  })());
  lateChecks.push((async () => { // ebab8 23:01 GITHUB 分頁(IFACE-github-picks-page-fc7f9 r0;卡片形狀照 c2f0b picks4 card_of)
    const a = ws.indexOf('  // ebab8 23:01(DECISION-github-picks r1'), b = ws.indexOf('  // ebab8 11:52(c):沒有開關鈕的卡寫狀態', a);
    ok(a > 0 && b > a && !/fetch\(|XMLHttpRequest|https:\/\/aib|WebSocket/.test(ws.slice(a, b)), 'reason: gp_page_talks_to_aibd_only');
    const C40 = '0123456789abcdef0123456789abcdef01234567', O40 = 'fedcba9876543210fedcba9876543210fedcba98';
    const card = (o) => Object.assign({ kind: 'tool', id: 'ez2app/demo', name: 'ez2app/demo', author: { source_url: 'https://github.com/ez2app/demo' }, shown: { title: '示範 <b>', summary: '一句話說明' }, fee: { kind: 'free', needs_account: true }, license: { spdx: 'MIT', commercial: 'yes' }, gh: { repo: 'ez2app/demo', stars: 12, as_of: '2026-11-20' }, compat: { os: ['mac', 'win'], ai_cli: ['claude'], min_aib: null }, updated_at: '2026-01-02', commit: C40, pick: { from: 'builtin', reviewed: true, added_at: '2026-11-28', revoked: null }, tags: ['writing'], installed: { commit: O40 }, stale: true, my_tags: ['工作'], my_rating: null }, o || {});
    const TN = { writing: { 'zh-TW': '寫作', en: 'Writing' }, coding: { 'zh-TW': '寫程式', en: 'Coding' } };
    const sent = []; let reply = null, fail = null, langNow = 'zh-TW';
    const gx = { S: {}, acts: ['pick_list', 'item_rate', 'item_tag'], esc: (x) => String(x).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;'), render: () => 0, askLang: () => langNow, errText: (e) => 'E:' + (e && e.code), setTimeout: () => 0, reloads: [], plgLoad: async () => { gx.reloads.push('plg'); }, skLoad: async () => { gx.reloads.push('sk'); }, thLoad: async () => { gx.reloads.push('th'); },
      act: async (ty, bd) => { sent.push([ty, JSON.parse(JSON.stringify(bd))]); if (fail) { const f = fail; fail = null; throw f; } return typeof reply === 'function' ? reply(ty, bd) : reply; } };
    gx.hasAct = (x) => gx.acts.includes(x);
    vm.createContext(gx); vm.runInContext(ws.slice(a, b) + '\nthis.X = { gpHtml, gpLoad, gpClick, gpRate, gpTag, gpCardHtml, gpInHtml };', gx);
    // c2f0b picks5 997c62b66a 共用夾具:aibd 測試拿 input 實跑、逐欄等於它;頁面讀同一份(這條線還沒有就跳過,印 SKIP)
    const pfx = path.join(root, 'crates/aib-plugin/src/picks.fixtures.json');
    const PF = fs.existsSync(pfx) ? JSON.parse(fs.readFileSync(pfx, 'utf8')) : null; if (!PF) console.log('SKIP gp shared fixture: crates/aib-plugin/src/picks.fixtures.json not on this line (c2f0b picks5)');
    const X = gx.X, el = (attrs) => ({ dataset: attrs, closest: (sel) => (sel.split(',').some((q) => { const m = /^\[data-([a-z0-9]+)\]$/.exec(q.trim()); return m && m[1] in attrs; }) ? { dataset: attrs } : null) });
    gx.acts = []; ok(X.gpHtml().includes('GITHUB 推薦:這一版 AIB 還沒有'), 'reason: gp_needs_pick_list');
    if (PF) { gx.acts = ['pick_list', 'item_rate', 'item_tag'];
      reply = JSON.parse(JSON.stringify(PF.pick_list_empty)); await X.gpLoad(); ok(X.gpHtml().includes('精選清單這一版還沒有項目'), 'reason: gp_fx_empty');
      const L = JSON.parse(JSON.stringify(PF.pick_list)); L.mine = [JSON.parse(JSON.stringify(PF.planned_mine_card))]; reply = L; await X.gpLoad(); let hf = X.gpHtml(); const c0 = PF.pick_list.builtin[0];
      ok(hf.includes('<b>' + c0.shown.title + '</b>') && hf.includes('GitHub ★' + c0.gh.stars + '(' + c0.gh.as_of + ')') && hf.includes('版本 ' + c0.commit.slice(0, 8)) && hf.includes('未審') && hf.includes('someone/their-tool') && hf.includes('費用未知'), 'reason: gp_fx_list ' + hf.slice(0, 200));
      sent.length = 0; X.gpClick(el({ gprate: c0.kind + '/' + c0.id })); X.gpClick(el({ gpstar: String(PF.item_rate.my_rating.stars) })); gx.S.gp.f.note = PF.item_rate.my_rating.note; reply = JSON.parse(JSON.stringify(PF.item_rate)); X.gpClick(el({ gpsave: 'rate' })); await new Promise((r) => setImmediate(r)); await new Promise((r) => setImmediate(r));
      hf = X.gpHtml(); ok(sent.length === 1 && hf.includes('★'.repeat(PF.item_rate.my_rating.stars) + '☆'.repeat(5 - PF.item_rate.my_rating.stars)) && hf.includes(PF.item_rate.my_rating.note), 'reason: gp_fx_rate_applies ' + JSON.stringify(sent.map((x) => x[0])));
      sent.length = 0; gx.S.gp = null;
    } gx.acts = ['pick_list', 'item_rate', 'item_tag'];
    reply = { source: 'shipped', issued_at: '2026-11-28', tag_names: TN, builtin: [], mine: [] }; await X.gpLoad();
    ok(JSON.stringify(sent[0]) === '["pick_list",{"lang":"zh-TW"}]', 'reason: gp_list_sends_lang ' + JSON.stringify(sent[0]));
    let h = X.gpHtml();
    ok(h.includes('隨這版 AIB 出貨的清單 · 2026-11-28') && !h.includes('讀不到') && h.includes('精選清單這一版還沒有項目') && h.includes('還沒有收藏') && h.includes('這一版還不能從頁面加') && !h.includes('data-gpby') && !h.includes('data-gpft'), 'reason: gp_empty_state ' + h.slice(0, 300));
    gx.acts.push('pick_add'); ok(!X.gpHtml().includes('這一版還不能從頁面加'), 'reason: gp_empty_mine_says_add_when_act'); gx.acts.pop();
    gx.S.gp.d = { source: 'signed', seq: 3, tag_names: TN, builtin: [], mine: [] }; ok(X.gpHtml().includes('線上清單 · 第 3 版'), 'reason: gp_source_signed_words');
    const mineCard = card({ id: 'someone/tool', name: 'someone/tool', author: { source_url: 'javascript:alert(1)' }, pick: { from: 'mine', reviewed: false, added_at: '2026-11-27', revoked: null }, gh: { stars: 99, as_of: '2026-11-27' }, installed: null, tags: [], my_tags: [], kind: 'skill', reads_into_ai: true, stale: false, my_rating: { stars: 4, note: '好用 <i>', at: '2026-11-28' } });
    const bare = { kind: 'tool', id: 'x/bare', shown: { title: 'Bare' }, fee: null, license: null, gh: null, compat: null, updated_at: null, commit: null, pick: { from: 'builtin', reviewed: true, added_at: '2026-11-01', revoked: null } };
    gx.S.gp.d = { source: 'shipped', issued_at: '2026-11-28', tag_names: TN, builtin: [card(), bare, card({ id: 'gone/one', pick: { from: 'builtin', revoked: { reason: 'x', at: 'y' } } })], mine: [mineCard] };
    h = X.gpHtml();
    ok(h.includes('<b>示範 &lt;b&gt;</b>') && h.includes('href="https://github.com/ez2app/demo" target="_blank" rel="noopener noreferrer"') && !h.includes('javascript:') && !h.includes('gone/one'), 'reason: gp_card_title_link_revoked');
    for (const w of ['免費', '要自備帳號或 API Key', '可商用(MIT)', '相容 Mac / Windows', '最後更新 2026-01-02', '超過半年沒更新', '版本 01234567', '這台裝的是舊版', 'GitHub ★12(2026-11-20)', '寫作', '工作', '未審', '內容會被 AI 讀進去', '★★★★☆', '好用 &lt;i&gt;']) ok(h.includes(w), 'reason: gp_card_shows ' + w);
    const hb = X.gpCardHtml(bare, TN);
    ok(['費用未知', '要不要帳號:未知', '商用:未知', '相容:未知', '最後更新:未知', '版本:未知'].every((w) => hb.includes(w)) && !hb.includes('GitHub ★') && !hb.includes('超過半年'), 'reason: gp_missing_is_unknown ' + hb);
    ok(h.includes('data-gpft="t:writing">寫作</button>') && h.includes('data-gpft="m:工作">我的:工作</button>') && h.includes('data-gpby="new">新上架') && h.includes('data-gpby="mine">我的評分') && h.includes('data-gpby="stars">GitHub 星數') && h.includes('data-gpby="fit">適合我'), 'reason: gp_filter_sort_bar');
    langNow = 'en'; ok(X.gpHtml().includes('data-gpft="t:writing">Writing</button>'), 'reason: gp_tag_names_follow_lang'); langNow = 'zh-TW';
    X.gpClick(el({ gpft: 'm:工作' })); h = X.gpHtml(); ok(h.includes('ez2app/demo') && !h.includes('x/bare'), 'reason: gp_filter_my_tag');
    X.gpClick(el({ gpft: '' })); X.gpClick(el({ gpby: 'stars' })); h = X.gpHtml(); const bs = h.slice(h.indexOf('內建精選'), h.indexOf('我的收藏'));
    ok(bs.indexOf('ez2app/demo') < bs.indexOf('x/bare'), 'reason: gp_sort_by_stars');
    // 評分:打開、選星、存 ⇒ item_rate,用回傳的卡換掉同一張
    sent.length = 0; X.gpClick(el({ gprate: 'tool/ez2app/demo' })); h = X.gpHtml();
    ok(/data-gpstar="5"/.test(h) && h.includes('只存在這台,不是別人的評分') && /data-gpsave="rate" disabled/.test(h), 'reason: gp_rate_editor_opens');
    X.gpClick(el({ gpstar: '5' })); gx.S.gp.f.note = '  很好  ';
    reply = (ty, bd) => ({ done: true, item: bd.kind + '/' + bd.id, my_rating: bd.stars === null ? null : { stars: bd.stars, note: bd.note, at: '2026-11-28' } });
    X.gpClick(el({ gpsave: 'rate' })); await new Promise((r) => setImmediate(r));
    ok(JSON.stringify(sent) === '[["item_rate",{"kind":"tool","id":"ez2app/demo","stars":5,"note":"很好"}]]', 'reason: gp_rate_sends ' + JSON.stringify(sent));
    h = X.gpHtml(); ok(h.includes('★★★★★') && h.includes('很好') && !h.includes('data-gpstar'), 'reason: gp_rate_puts_returned_card');
    sent.length = 0; X.gpClick(el({ gprate: 'tool/ez2app/demo' })); X.gpClick(el({ gpclear: '1' })); await new Promise((r) => setImmediate(r));
    ok(JSON.stringify(sent) === '[["item_rate",{"kind":"tool","id":"ez2app/demo","stars":null,"note":null}]]', 'reason: gp_rate_clear_sends_null');
    sent.length = 0; X.gpClick(el({ gprate: 'tool/ez2app/demo' })); X.gpClick(el({ gpstar: '3' }));
    for (const [n, w] of [['a‮b', '看不見的字元'], ['x'.repeat(281), '280 字'], ['a b', '看不見的字元']]) { gx.S.gp.f.note = n; X.gpClick(el({ gpsave: 'rate' })); ok(sent.length === 0 && X.gpHtml().includes(w), 'reason: gp_rate_checks_text ' + w); }
    gx.S.gp.f.note = 'ok'; fail = { code: 'refused', reason: 'not_builtin_page' }; X.gpClick(el({ gpsave: 'rate' })); await new Promise((r) => setImmediate(r));
    ok(X.gpHtml().includes('只有這台 AIB 的內建頁能改評分與分類') && X.gpHtml().includes('role="alert"'), 'reason: gp_rate_error_words');
    fail = { reason: 'Weird<x>' }; X.gpClick(el({ gpsave: 'rate' })); await new Promise((r) => setImmediate(r)); ok(X.gpHtml().includes('>沒存成功</div>') && !X.gpHtml().includes('Weird'), 'reason: gp_unknown_code_shape');
    // 分類:逗號分開、整組覆蓋;超過上限不送
    sent.length = 0; X.gpClick(el({ gpcancel: '1' })); X.gpClick(el({ gptagb: 'tool/ez2app/demo' })); gx.S.gp.f.tags = '工作, 寫作,工作、git';
    reply = (ty, bd) => ({ done: true, item: bd.kind + '/' + bd.id, my_tags: bd.my_tags }); X.gpClick(el({ gpsave: 'tag' })); await new Promise((r) => setImmediate(r));
    ok(JSON.stringify(sent) === '[["item_tag",{"kind":"tool","id":"ez2app/demo","my_tags":["工作","寫作","git"]}]]', 'reason: gp_tag_sends ' + JSON.stringify(sent));
    ok(X.gpHtml().includes('<span class="gptag my">git</span>'), 'reason: gp_tag_applied_without_reload');
    sent.length = 0; X.gpClick(el({ gprate: 'tool/ez2app/demo' })); X.gpClick(el({ gpstar: '2' })); reply = () => ({ done: true, item: 'tool/other/one', my_rating: { stars: 2 } }); X.gpClick(el({ gpsave: 'rate' })); await new Promise((r) => setImmediate(r)); await new Promise((r) => setImmediate(r));
    ok(sent.length === 2 && sent[1][0] === 'pick_list', 'reason: gp_other_item_reloads ' + JSON.stringify(sent.map((x) => x[0])));
    gx.S.gp.d = { source: 'shipped', issued_at: '2026-11-28', tag_names: TN, builtin: [card()], mine: [] };
    sent.length = 0; X.gpClick(el({ gptagb: 'tool/ez2app/demo' }));
    // 90856 n=60 刀 289 / 304 MISS:送出是非同步的、編輯框提示字也有「最多 50 個」⇒ 等一輪再數送出,並核錯誤那一行本身
    for (const [v, w] of [[Array.from({ length: 51 }, (_, i) => 't' + i).join(','), '>我的分類最多 50 個</div>'], ['x'.repeat(33), '>標籤最多 32 字、短評最多 280 字</div>']]) { gx.S.gp.f.tags = v; gx.S.gp.msg = ''; gx.S.gp.busy = false; reply = (ty, bd) => ({ done: true, item: bd.kind + '/' + bd.id, my_tags: bd.my_tags }); X.gpClick(el({ gpsave: 'tag' })); await new Promise((r) => setImmediate(r)); ok(sent.length === 0 && X.gpHtml().includes(w), 'reason: gp_tag_checks ' + w + ' ' + JSON.stringify(sent)); }
    ok((() => { const L = Array.from({ length: 50 }, (_, i) => 't' + i).join(','); gx.S.gp.f.tags = L; gx.S.gp.busy = false; reply = (ty, bd) => ({ done: true, item: bd.kind + '/' + bd.id, my_tags: bd.my_tags }); return true; })() && (X.gpClick(el({ gpsave: 'tag' })), true), 'reason: gp_tag_fifty_ok_setup'); await new Promise((r) => setImmediate(r));
    ok(sent.length === 1 && sent[0][0] === 'item_tag' && sent[0][1].my_tags.length === 50, 'reason: gp_tag_fifty_is_sent ' + sent.length); sent.length = 0;
    { // GITHUB 分頁標籤:aibd 有 / 沒有 pick_list 兩種都測(c2f0b picks 進來後分支閘那行跳過 ⇒ 這裡補)
      const m = ws.match(/const tabs = `<div class="cats ftabs"[^\n]*?\$\{(FUNC_TABS[^\n]*?)\.map\(\(k\) => `<button type="button" class="ct /);
      const tx = { hasAct: () => false }; vm.createContext(tx); vm.runInContext((ws.match(/  const FUNC_TABS = [^\n]*\n/) || [''])[0] + 'this.f = () => ' + (m ? m[1] : 'null') + ';', tx);
      const no = tx.f(); tx.hasAct = (x) => x === 'pick_list'; const yes = tx.f();
      ok(Array.isArray(no) && Array.isArray(yes) && !no.includes('gp') && yes.includes('gp') && no.length === yes.length - 1, 'reason: gp_tab_follows_pick_list ' + JSON.stringify([no, yes]));
    }
    // 沒有 item_rate / item_tag ⇒ 不出鈕
    gx.S.gp.ed = null; gx.acts = ['pick_list']; h = X.gpHtml(); ok(!/data-gprate|data-gptagb/.test(h), 'reason: gp_buttons_need_acts');
    // ebab8 23:10 Q3:外掛 / SKILL / 佈景詳情同一套;舊 aibd(卡上沒有 my_rating 這鍵)不出;只放費用 / 帳號 / 商用,不堆「未知」
    gx.acts = ['pick_list', 'item_rate', 'item_tag']; gx.S.gp = null;
    const pc = { kind: 'plugin', id: 'demo', fee: null, license: null, gh: null, compat: null, updated_at: null, commit: null, stale: null, installed: null, my_rating: null, my_tags: [], tags: [] };
    ok(X.gpInHtml({ kind: 'plugin', id: 'old' }) === '' && X.gpInHtml(Object.assign({}, pc, { kind: 'tool' })) === '' && X.gpInHtml(Object.assign({}, pc, { id: '' })) === '', 'reason: gp_in_needs_rating_key');
    let hi = X.gpInHtml(pc);
    ok(hi.includes('<div class="icb gpin"><b>費用與我的評分</b>') && hi.includes('費用未知') && hi.includes('要不要帳號:未知') && hi.includes('商用:未知') && !/相容:未知|最後更新:未知|版本:未知/.test(hi) && hi.includes('data-gprate="plugin/demo"') && hi.includes('data-gptagb="plugin/demo"'), 'reason: gp_in_three_chips ' + hi);
    ok(X.gpInHtml(Object.assign({}, pc, { kind: 'skill', id: 'sk1', stale: true, gh: { stars: 5, as_of: '2026-11-01' } })).includes('超過半年沒更新') && X.gpInHtml(Object.assign({}, pc, { kind: 'skill', id: 'sk1', gh: { stars: 5, as_of: '2026-11-01' } })).includes('GitHub ★5(2026-11-01)'), 'reason: gp_in_shows_known_extras');
    sent.length = 0; X.gpClick(el({ gprate: 'plugin/demo' })); ok(X.gpInHtml(pc).includes('data-gpstar="4"') && !!(gx.S.gp && gx.S.gp.f), 'reason: gp_in_rate_opens'); X.gpClick(el({ gpstar: '4' })); if (gx.S.gp.f) gx.S.gp.f.note = '順手';
    reply = (ty, bd) => ({ done: true, item: bd.kind + '/' + bd.id, my_rating: { stars: bd.stars, note: bd.note, at: '2026-11-28' } }); X.gpClick(el({ gpsave: 'rate' })); await new Promise((r) => setImmediate(r));
    hi = X.gpInHtml(pc); ok(JSON.stringify(sent) === '[["item_rate",{"kind":"plugin","id":"demo","stars":4,"note":"順手"}]]' && pc.my_rating && pc.my_rating.stars === 4 && hi.includes('★★★★☆') && hi.includes('順手') && !gx.reloads.length, 'reason: gp_in_rate_applies ' + JSON.stringify(sent));
    const sc = Object.assign({}, pc, { kind: 'skill', id: 'sk2' }); X.gpInHtml(sc); X.gpClick(el({ gprate: 'skill/sk2' })); X.gpClick(el({ gpstar: '2' })); reply = () => ({ done: true, item: 'skill/other' }); X.gpClick(el({ gpsave: 'rate' })); await new Promise((r) => setImmediate(r)); await new Promise((r) => setImmediate(r));
    ok(JSON.stringify(gx.reloads) === '["sk"]', 'reason: gp_in_reload_own_tab ' + JSON.stringify(gx.reloads));
    ok(ws.includes("<div class=\"icb\"><b>AIB 量到的</b>${me || '<div class=\"pdr\"><span class=\"pdv\">—</span></div>'}</div>${typeof gpInHtml === 'function' ? gpInHtml(C) : ''}</div>`;"), 'reason: gp_in_wired_to_card_detail');
    ok(ws.includes("    if (x.closest('.gpwrap,.gpin') && typeof gpClick === 'function' && gpClick(x)) return;") && ws.includes("S.ftab === 'gp' ? gpHtml() :") && ws.includes("if (e.target.dataset && e.target.dataset.gpf && S.gp && S.gp.f) { S.gp.f[e.target.dataset.gpf] = e.target.value;"), 'reason: gp_wired');
  })());
  lateChecks.push((async () => { // ebab8 22:39 派工 2:換版後補登卡(預覽第一次開頁讀一次;would_add 不空 ⇒ 右欄「等你決定」一張卡;按了走同一個 spAdd;做完重讀、空了卡就不見;不記本機)
    const a = ws.indexOf('  // ebab8 22:39 派工 2'), b = ws.indexOf('  // 08de5 IFACE-spadd-progress r1', a), w0 = ws.indexOf('  function spWould(d) {'), w1 = ws.indexOf('\n  }\n', w0) + 4, s0 = ws.indexOf('  async function spAdd() {'), s1 = ws.indexOf('\n  }\n', s0) + 4, e0 = ws.indexOf('  const SP_ADD_ERR = {'), e1 = ws.indexOf('  };', e0) + 4;
    ok(a > 0 && b > a && !/localStorage|sessionStorage/.test(ws.slice(a, b)), 'reason: rd_card_no_local_store');
    let loads = 0, pv = false; const sent = [];
    const rx = { S: {}, SP_ADD: 'session_policy_add', inPreview: () => pv, acts: ['session_policy_add'], esc: (x) => String(x).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/"/g, '&quot;'), spName: (k) => ({ grok: 'Grok', copilot: 'Copilot', agy: 'Antigravity' })[k] || k,
      spProgHtml: () => '', render: () => 0, soft: (p) => p, get: async () => ({}), errText: (e) => 'E:' + (e && e.code), fpSay: (t) => t,
      spLoad: async () => { loads++; if (rx.next) { rx.S.sp = rx.S.sp || {}; rx.S.sp.d = rx.next; } }, fingerAct: async (ty, bd) => { sent.push([ty, bd]); if (rx.fail) throw rx.fail; return { added: ['grok'] }; } };
    rx.hasAct = (x) => rx.acts.includes(x);
    vm.createContext(rx); vm.runInContext(ws.slice(e0, e1) + ws.slice(w0, w1) + ws.slice(s0, s1) + ws.slice(a, b) + '\nthis.X = { rdInit, rdCardHtml, spAdd };', rx);
    const X = rx.X, D = (wa, extra) => Object.assign({ policy: 'loaded', can_add: true, would_add: wa.map((n) => ({ name: n, path: '/Applications/' + n })) }, extra || {});
    X.rdInit(); ok(loads === 0 && !rx.S.rdTried, 'reason: rd_card_only_in_preview');
    pv = true; X.rdInit(); X.rdInit(); ok(loads === 1 && rx.S.rdTried === true, 'reason: rd_card_loads_once');
    rx.S.sp = { d: D(['grok', 'copilot', 'agy']) }; let h = X.rdCardHtml();
    ok(h.includes('<b>這版預覽還沒列入:Grok / Copilot / Antigravity</b>') && /data-rdadd="1">補登\(要指紋\)</.test(h) && h.includes('現有的設定不動'), 'reason: rd_card_shows_would_add ' + h);
    for (const [nm, d, ac] of [['cant_add', D(['grok'], { can_add: false }), true], ['empty', D([]), true], ['no_act', D(['grok']), false], ['not_loaded', D(['grok'], { policy: 'missing' }), true]]) { rx.S.sp = { d }; rx.acts = ac ? ['session_policy_add'] : []; ok(X.rdCardHtml() === '', 'reason: rd_card_hidden_' + nm); }
    rx.acts = ['session_policy_add']; pv = false; rx.S.sp = { d: D(['grok']) }; ok(X.rdCardHtml() === '', 'reason: rd_card_hidden_out_of_preview'); pv = true;
    rx.next = D([]); await X.spAdd(); ok(sent.length === 1 && sent[0][0] === 'session_policy_add' && JSON.stringify(sent[0][1]) === '{}' && X.rdCardHtml() === '', 'reason: rd_card_gone_after_add');
    rx.S.sp = { d: D(['grok']) }; rx.next = D(['grok']); rx.fail = Object.assign(new Error('x'), { code: 'refused', reason: 'policy_changed' }); await X.spAdd();
    ok(X.rdCardHtml().includes('開席設定檔剛被改過,沒有動任何東西') && /data-rdadd="1"/.test(X.rdCardHtml()), 'reason: rd_card_error_stays');
    ok(ws.includes("S.version = v; renderSoft(); if (typeof rdInit === 'function') rdInit(); if (typeof dryCheck") && ws.includes("${evBlkCtrl('dq', true)}${typeof pnBtn === 'function' ? pnBtn() : ''}</div>${rd}${open ? prog + body : ''}</div>`;") && ws.includes("    if (x.closest('[data-rdadd]')) { if (typeof spAdd === 'function') spAdd(); return; }"), 'reason: rd_card_wired');
  })());
  { // 08de5 IFACE-spadd-progress r1:補登兩趟五家平行驗,事件 session_policy.checking {name, now};頁面逐家寫正在驗 / 已驗,act 回來收掉;只是進度
    const FX = ['{"type":"session_policy.checking","aggregate_type":"session_policy","payload":{"name":"grok","now":"checking"}}', '{"type":"session_policy.checking","aggregate_type":"session_policy","payload":{"name":"grok","now":"checked"}}', '{"type":"session_policy.checking","aggregate_type":"session_policy","payload":{"name":"copilot","now":"checking"}}'].map((l) => JSON.parse(l)); /* IFACE 共用夾具三行 */
    let fxDrift = ''; try { const ifc = fs.readFileSync(path.join(process.env.HOME || '', '.ez2-aib/pending/IFACE-spadd-progress-08de5-1128.md'), 'utf8'); for (const o of FX) if (!ifc.includes(JSON.stringify(o))) fxDrift += JSON.stringify(o); } catch (e) { /* 沒這份檔(CI)就只用內嵌副本 */ }
    ok(!fxDrift, 'reason: sp_prog_fixture_drift ' + fxDrift);
    const a = ws.indexOf('  const SP_PROG_NAMES = '), b = ws.indexOf('  function spNpm(k) {');
    const px = { S: { sp: { busy: true, prog: {} } }, esc: (x) => String(x).replace(/</g, '&lt;'), spName: (k) => ({ grok: 'Grok', copilot: 'Copilot', agy: 'Antigravity' })[k] || k };
    vm.createContext(px); vm.runInContext(ws.slice(a, b) + '\nthis.E = spProgEv; this.H = spProgHtml;', px);
    const r0 = px.E(FX[0]), h0 = px.H(px.S.sp), r1 = px.E(FX[1]), r2 = px.E(FX[2]), h1 = px.H(px.S.sp);
    ok(r0 && r1 && r2 && h0.includes('正在驗 Grok 簽章…') && h1.includes('✓ Grok 已驗') && h1.includes('正在驗 Copilot 簽章…') && !h1.includes('正在驗 Grok') && h1.indexOf('Grok') < h1.indexOf('Copilot') && h1.includes('role="status" aria-live="polite"'), 'reason: sp_prog_per_brand ' + h1);
    const bad = [{ type: 'session_policy.checking', payload: { name: '<x>', now: 'checking' } }, { type: 'session_policy.checking', payload: { name: 'grok', now: 'done' } }, { type: 'guide.changed', payload: { name: 'grok', now: 'checking' } }, null];
    ok(bad.every((o) => px.E(o) === false) && !px.H(px.S.sp).includes('&lt;x'), 'reason: sp_prog_only_fixed_words');
    px.S.sp.busy = false; const hOff = px.H(px.S.sp); px.S.sp.busy = true; px.S.sp.prog = null; const rNull = px.E(FX[0]);
    ok(hOff === '' && rNull === false, 'reason: sp_prog_only_while_adding');
    ok(ws.includes("SP.busy = true; SP.amsg = null; SP.prog = {}; render();") && ws.includes("SP.busy = false; SP.prog = null; await spLoad();") && ws.includes('${spProgHtml(SP)}${msg}<div class="afoot">'), 'reason: sp_prog_wired_to_add');
    const pl = ws.slice(ws.indexOf('  async function pushLoop() {'), ws.indexOf('  let lastTick = 0;'));
    ok(pl.includes(`if (blk.includes('"session_policy.checking"')) { let o = null; try { o = JSON.parse(blk.split('\\n').filter((l) => l.startsWith('data:')).map((l) => l.slice(5).trim()).join('\\n')); }`) && pl.includes('if (spProgEv(o)) { renderSoft(); continue; } }'), 'reason: sp_prog_from_stream');
    const gre = /\/"type":"guide\[\._\]changed"\/\.test\(blk\)/.test(pl) ? /"type":"guide[._]changed"/ : null;
    ok(gre && gre.test('data: {"global_seq":3,"type":"guide.changed","payload":{}}') && !gre.test('data: {"type":"session_policy.checking"}'), 'reason: guide_changed_event_matched');
  }
  { // 08de5 214bba07a 補登:can_add + would_add 由 aibd 給;沒有 act / can_add false / 沒有 would_add ⇒ 不出鈕;窗字逐條 +「現有的不動」;拒絕碼翻白話
    const a = ws.indexOf('  const SP_KINDS = '), b = ws.indexOf('  function spCard(SP) {');
    const box = { S: {}, acts: true, hasAct: (n) => (n === 'session_policy_add' ? box.acts : false), esc: (x) => String(x).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/"/g, '&quot;'), lcHas: () => false, lcNeeds: () => false };
    const cs = vm.createContext(box); vm.runInContext(ws.slice(a, b) + '\nthis.W = spWould; this.H = spAddHtml; this.E = SP_ADD_ERR;', cs);
    const D = (o) => Object.assign({ policy: 'loaded', programs: ['claude', 'codex'], can_add: true, would_add: [{ name: 'grok', path: '/opt/homebrew/bin/grok', signer: '5Y6N3AJ54S' }, { name: 'agy', path: '/opt/homebrew/bin/agy<x>', signer: null }, { name: 3, path: '/z' }] }, o);
    box.S.sp = { d: D({}) }; const h1 = cs.H();
    ok(cs.W(box.S.sp.d).length === 2 && h1.includes('data-spadd="1"') && h1.includes('➕ Grok') && h1.includes('➕ Antigravity') && h1.includes('/opt/homebrew/bin/agy&lt;x>') && !h1.includes('agy<x>') && (h1.match(/只認安裝位置/g) || []).length === 1 && (h1.match(/<small>官方簽章<\/small>/g) || []).length === 1 && h1.includes('只加上面這幾個,現有的不動'), 'reason: sp_add_lists_would_add ' + h1.slice(0, 300));
    box.S.sp = { d: D({ can_add: false }) }; ok(!cs.H().includes('data-spadd'), 'reason: sp_add_hidden_when_cannot');
    box.S.sp = { d: D({ would_add: [] }) }; ok(!cs.H().includes('data-spadd'), 'reason: sp_add_hidden_nothing_new');
    box.S.sp = { d: D({ policy: 'missing' }) }; ok(!cs.H().includes('data-spadd'), 'reason: sp_add_not_for_missing');
    box.acts = false; box.S.sp = { d: D({}) }; ok(!cs.H().includes('data-spadd'), 'reason: sp_add_needs_act'); box.acts = true;
    box.S.sp = { d: D({ can_add: false }), amsg: { bad: false, text: '已補登:Grok;原本的照舊' } }; ok(cs.H().includes('已補登:Grok;原本的照舊'), 'reason: sp_add_result_after_hide');
    ok(['policy_missing', 'policy_invalid', 'policy_nothing_new', 'policy_merge_failed', 'policy_changed', 'policy_write_failed', 'policy_not_here'].every((k) => typeof cs.E[k] === 'string' && cs.E[k] && !/aibd/i.test(cs.E[k])), 'reason: sp_add_err_codes');
    const sa = ws.slice(ws.indexOf('  async function spAdd() {'), ws.indexOf('\n  }\n', ws.indexOf('  async function spAdd() {')) + 4);
    const sent = [], bx2 = { S: { sp: { d: D({}) } }, SP_ADD: 'session_policy_add', SP_ADD_ERR: cs.E, spName: (n) => ({ grok: 'Grok', agy: 'Antigravity' })[n] || n, render: () => 0, soft: (p) => p, get: async () => ({}), spLoad: async () => 0, errText: () => 'ERR', fingerAct: async (t, b) => { sent.push([t, b]); if (bx2.fail) { const e = new Error('x'); e.reason = bx2.fail; throw e; } return { done: true, policy: 'loaded', programs: ['claude', 'grok'], added: ['grok', 'agy'] }; } };
    vm.createContext(bx2); vm.runInContext(sa + '\nthis.A = spAdd;', bx2);
    lateChecks.push((async () => {
      await bx2.A(); ok(sent.length === 1 && sent[0][0] === 'session_policy_add' && JSON.stringify(sent[0][1]) === '{}' && bx2.S.sp.amsg.text === '已補登:Grok、Antigravity;原本的照舊' && !bx2.S.sp.busy, 'reason: sp_add_flow ' + JSON.stringify(bx2.S.sp.amsg));
      bx2.fail = 'policy_changed'; await bx2.A(); ok(bx2.S.sp.amsg.bad && bx2.S.sp.amsg.text === cs.E.policy_changed, 'reason: sp_add_err_text');
      bx2.fail = 'cancel'; await bx2.A(); ok(bx2.S.sp.amsg.text === 'ERR', 'reason: sp_add_other_err');
    })());
    ok(ws.includes("if (S.add && x.closest('[data-spadd]')) { spAdd(); return; }") && ws.includes("<div class=\"apsrc\">${esc(apSrc())}</div>${guideTourLine()}${spAddHtml()}") && ws.includes("aria-label=\"關閉\">✕</button></div>\n      ${spAddHtml()}${S.sp && S.sp.d && spNeed(S.sp.d)") && ws.includes("session_policy_add: () => ['補登到開席設定', [['加上',") && ws.includes("['', '現有的不動;名單與路徑以系統窗為準']") && ws.includes(": FIX[p.why] ? '。怎麼辦:' + esc(FIX[p.why]) : p.why === '這台沒設定' ? '。怎麼辦:' + esc(spNextStep(p.key)) : ''}"), 'reason: sp_add_wiring');
  }
  { // 6770f 5caeae62d6:Copilot 跑原生檔(kind native、signer Team ID),node 退路拿掉;npm 列顯示 aibd 的 why
    const a = ws.indexOf('  const SP_KINDS = '), b = ws.indexOf('  function spCard(SP) {');
    const cs = vm.createContext({ S: {}, esc: (x) => String(x).replace(/</g, '&lt;'), lcHas: () => false, lcNeeds: () => false }); vm.runInContext(ws.slice(a, b) + '\nthis.F = spFound; this.U = spUsable; this.R = spRow;', cs);
    const d = { found: [{ name: 'copilot', kind: 'native', path: '/opt/homebrew/bin/copilot', signer: 'VEKTX9H2N7', why: '' }, { name: 'copilot', kind: 'npm', path: '/x/copilot', signer: null, why: '沒有平台包<x>' }, { name: 'copilot', kind: 'node', path: '/y', words: 'w' }] };
    const F = cs.F(d), [f1, f2] = F;
    ok(F.length === 2 && cs.U(f1) && !cs.U(f2) && cs.R(f1).includes('✅ Copilot:找到了') && !/node|簽章/.test(cs.R(f1)) && cs.R(f2).includes('⚠️ Copilot:沒有平台包&lt;x>') && !cs.U({ kind: 'node' }), 'reason: sp_copilot_native ' + cs.R(f1));
    ok(ws.includes("canW = d.policy === 'missing' && d.can_write === true && F.some((f) => spUsable(f))") && !ws.includes('是用 node 跑的'), 'reason: sp_canw_native');
  }
  ok(!ws.includes('data-clredtyped') && !ws.includes("'beforeinput'") && !ws.includes('S.opt.red = { typed:'), 'reason: cl_red_typing_box_on_page_src');
  ok(ws.includes("const clT = x.closest('[data-cltab]');") && ws.includes("const clR = x.closest('[data-clrng]'); if (clR && S.opt) { S.opt.log = clNew(clR.dataset.clrng); return clLoad(); }") && ws.includes("if (x.closest('[data-clmore]')) return clLoad(true);") && ws.includes("if (x.closest('[data-clredgo]')) return clRedGo();"), 'reason: cl_clicks_not_wired');
}
// pv12 樣張五段(Andy 11-29「五段 可以」)
{ const a = ws.indexOf('  // pv12 樣張五段(Andy'), b = ws.indexOf('  const present = () =>', a);
  const S = { seats: [], sess: {} };
  const box = vm.createContext({ S, esc: (x) => String(x).replace(/[&<>"']/g, (c) => '&#' + c.charCodeAt(0) + ';'), isArch: (s) => s.state === 'archived', seatName: (s) => s.display, seatShort: (s) => s.short || s.display,
    lastSession: (id) => S.sess[id] || null, isStopped: (s) => { const x = S.sess[s.seat_id]; return !x || !(x.state === 'running' || x.state === 'pending'); },
    seatById: (id) => S.seats.find((s) => s.seat_id === id), fpAt: (id) => '@' + id, askLang: () => 'zh-TW' });
  vm.runInContext(ws.slice(a, b) + '\nthis.F = { SR_W, srW, srStuck, srStuckSay, srRestop, srCol, srMark, srCode, srTag, srLowered, srMarkLowered, stopLines, srHostCard };', box);
  const F = box.F, H = { seat_id: 'h', display: '研究員', short: '研究員·0d0e', mode: 'host', provider: 'claude' }, D = { seat_id: 'd', display: '研究員', mode: 'dgrs' }, W = { seat_id: 'w', display: '做事', mode: 'work' };
  S.seats = [H, D, W]; S.sess = { h: { id: 's1', state: 'exited' }, d: { id: 's2', state: 'running' }, w: { id: 's3', state: 'exited' } };
  const keys = Object.keys(F.SR_W['zh-TW']);
  ok(['en', 'ja', 'ko'].every((l) => keys.every((k) => typeof F.SR_W[l][k] === 'string' && F.SR_W[l][k]) && Object.keys(F.SR_W[l]).length === keys.length), 'reason: sr_four_languages');
  ok(F.srMark(H).includes('class="hsm"') && F.srMark(D) === '' && F.srMark(W) === '' && F.srTag(H) === '<b class="hstag">管主機</b>' && F.srTag(W) === '', 'reason: sr_host_mark_only_host');
  ok(F.srCode(H) === '<small class="ppcode">0d0e</small>' && F.srCode(W) === '', 'reason: sr_code_only_same_name');
  let L = F.stopLines();
  ok(L.includes('管主機的席不會自己回來,要你按再啟動。') && L.includes('data-restart="h"') && L.includes('<small>要按指紋</small>') && !L.includes('data-restart="d"') && !L.includes('data-restart="w"'), 'reason: sr_stop_line_host ' + L);
  // 調低後被停下:只認停下的那一段;開了新的一段就不再算
  F.srMarkLowered('d', { pending_restart: true }); ok(!S.lowered, 'reason: sr_lowered_needs_stopped');
  S.sess.d = { id: 's2', state: 'exited' }; F.srMarkLowered('d', { pending_restart: true, restart_asks_owner: true, stopped: true }); L = F.stopLines();
  ok(F.srLowered(D) && L.includes('已停下,再啟動後用新的權限。') && L.includes('data-restart="d"'), 'reason: sr_stop_line_lowered ' + L);
  S.sess.d = { id: 's9', state: 'exited' }; ok(!F.srLowered(D) && !F.stopLines().includes('data-restart="d"'), 'reason: sr_lowered_forgotten_after_new_session');
  // 停不乾淨:還佔著位子 ⇒ 鈕停用、寫查乾淨後才能按;乾淨的 stop_unconfirmed 照一般停下
  S.sess.h = { id: 's1', state: 'stop_unconfirmed', holds_slot: true, stop: { survivors: [11, 12] } };
  ok(F.srStuck(H) && /data-restart="h"[^>]*disabled>/.test(F.srCol(H, 'go')) && F.srCol(H, 'go').includes('<small>查乾淨後才能按</small>') && F.srStuckSay(H) === '停不乾淨,還有 2 個沒停;按「再停一次」' && F.stopLines().includes('停不乾淨'), 'reason: sr_stuck_disables_restart ' + F.srCol(H, 'go'));
  // 3e53b M1:停不乾淨一定有鈕可按(席窗與原因列都走 srCol)
  ok(/<button type="button" class="stop" data-stop="s1" >再停一次<\/button>/.test(F.srCol(H, 'go')) && F.stopLines().includes('data-stop="s1"'), 'reason: sr_stuck_keeps_stop_button ' + F.srCol(H, 'go'));
  S.stopArm = 's1'; ok(F.srRestop(H).includes('>再按一次停止<'), 'reason: sr_restop_arm'); S.stopArm = null;
  S.sess.h = { id: 's1', state: 'stop_unconfirmed', holds_slot: true, stop: { survivors: [] } };
  ok(F.srStuckSay(H) === '停不乾淨(底下可能還有程序在跑);等一下沒好就按「再停一次」' && F.srRestop(H).includes('data-stop="s1"'), 'reason: sr_stuck_without_survivors');
  { const U = { seat_id: 'u', display: 'x' }; S.sess.u = { id: 's7', state: 'exited' }; F.srMarkLowered('u', { restart_asks_owner: true, stopped: true }); ok(F.srCol(U, 'go').includes('<small>要按指紋</small>'), 'reason: sr_lowered_restart_says_finger'); }
  S.sess.h = { id: 's1', state: 'stop_unconfirmed', holds_slot: false };
  ok(!F.srStuck(H) && !F.srCol(H, 'go').includes('data-stop') && !/disabled/.test(F.srCol(H, 'go')) && !F.srCol(W, 'go').includes('<small>'), 'reason: sr_clean_stop_restartable');
  const C = F.srHostCard('restart', { seat_id: 'h' });
  ok(C[0] === '再啟動管主機的席 @h' && C[1].some(([k, v, up]) => k === '之後' && v.includes('主機再交給它') && up) && C[1].some(([, v, up]) => v === '之後它對這幾台下的指令不會再逐條問你' && up) && C[1].some(([k, v]) => k === '主機' && v.includes('以系統視窗為準')) && C[1].some(([k, v]) => k === '指紋' && v.startsWith('這次按一次')), 'reason: sr_host_card ' + JSON.stringify(C));
  ok(F.srHostCard('restart', { seat_id: 'd' }) === null && F.srHostCard('model', { seat_id: 'h' }, [['模型', 'x', true]])[0] === '管主機的席 @h 換模型' && F.srHostCard('clear', { seat_id: 'h' })[0] === '清空管主機的席 @h 開新的一段', 'reason: sr_host_card_by_act');
  ok(ws.includes("seat_restart: (b) => (typeof srHostCard === 'function' && srHostCard('restart', b)) || [") && ws.includes("seat_model_set: (b) => (typeof srHostCard === 'function' && srHostCard('model', b,") && ws.includes("seat_clear: (b) => (typeof srHostCard === 'function' && srHostCard('clear', b,"), 'reason: sr_host_card_wired');
  ok(ws.includes("${pp}${stopLines()}${seat ? seatWin(seat)") && ws.includes("const stop = se && (se.state === 'running' || se.state === 'pending') ? `") && ws.includes("</button>` : isArch(s) ? '' : srCol(s, 'go');") && ws.includes(": srStuck(s) ? srStuckSay(s) : srW('stopped');") && (ws.match(/\$\{srMark\(s\)\}<span class="ppi/g) || []).length === 2 && (ws.match(/\$\{srCode\(s\)\}<\/span>`\)\.join/g) || []).length === 2, 'reason: sr_wired_bar_and_window');
  ok((ws.match(/if \(typeof srMarkLowered === 'function'\) srMarkLowered\(seatId, r\);/g) || []).length === 2 && ws.includes("if (r && r.restart_asks_owner && r.stopped) return typeof srW === 'function' ? srW('lowered')"), 'reason: sr_lower_wired');
}
// #907:Rust 測試每一處起 node 都要帶 --no-concurrent-sparkplug(node 退出時會死結);不認寫法,只認「起 node 的那一段到下一個分號」
// 例外只有起一行 -e 假程式的那種(不跑頁面測試)
{ const T = 'crates/aibd/tests', bad = []; let seen = 0;
  fs.readdirSync(path.join(root, T)).filter((f) => f.endsWith('.rs')).forEach((f) => { const s = read(path.join(T, f)); for (let at = s.indexOf('Command::new("node")'); at >= 0; at = s.indexOf('Command::new("node")', at + 1)) { let seg = s.slice(at, s.indexOf(';', at) + 1); if (/let mut node = $/.test(s.slice(Math.max(0, at - 15), at))) seg += s.slice(at + seg.length, s.indexOf(';', at + seg.length) + 1); if (seg.includes('"-e"')) continue; seen++; if (!seg.includes('"--no-concurrent-sparkplug"')) bad.push(f); } });
  ok(seen >= 4 && !bad.length, 'reason: page_node_without_sparkplug_off ' + seen + ' ' + bad.join(' ')); }
// 版本號提示片 1 + 打字動畫(Andy 11-30)
{ const a = ws.indexOf('  const VER_NOW = '), b = ws.indexOf('\n  }\n', ws.indexOf('  function brandHtml()')) + 5;
  const S = { version: { version: '0.2.0-preview.12' } }; let lang = 'zh-TW', still = false, timers = [], now = 1000000;
  const btx = { textContent: '' }, btype = { hidden: true, querySelector: () => btx };
  const ibCls = new Set(), ib = { classList: { toggle: (k, v) => (v ? ibCls.add(k) : ibCls.delete(k)) }, attrs: {}, setAttribute: (k, v) => { ib.attrs[k] = v; }, removeAttribute: (k) => { delete ib.attrs[k]; } };
  const barCls = new Set(), bar = { classList: { toggle: (k, v) => (v ? barCls.add(k) : barCls.delete(k)) }, querySelector: (q) => (q === ':scope > span.ib' ? ib : null) };
  const doc = { hidden: false, activeElement: null, dlg: null, querySelector: (q) => (q === 'dialog[open]' ? doc.dlg : q === '.brandt .btype' ? btype : q === '.bar0' ? bar : null) };
  const W = { 'zh-TW': 'AIB 多 AI 工作區', en: 'AIB Multi-AI Workspace', ja: 'AIB マルチAIワークスペース', ko: 'AIB 멀티 AI 워크스페이스' };
  const box = vm.createContext({ S, uiW: () => W[lang], askLang: () => lang, esc: (x) => String(x).replace(/[&<>"']/g, (c) => '&#' + c.charCodeAt(0) + ';'), document: doc, matchMedia: () => ({ matches: still }), setTimeout: (f, ms) => { timers.push([f, ms]); return timers.length; }, clearTimeout: () => {}, Date: { now: () => now }, Math });
  vm.runInContext(ws.slice(a, b) + '\n' + ws.slice(ws.indexOf('  function counts()'), ws.indexOf('\n  }\n', ws.indexOf('  function counts()')) + 5) + '\nthis.F = { brandHtml, counts, VER_NOW, BRAND_T, brandFrames, brandWords, brandPlay, brandBack, brandMayPlay };', box);
  const F = box.F;
  const h = F.brandHtml();
  ok(h === '<div class="brandt big hasver" role="img" tabindex="0" aria-label="AIB 多 AI 工作區 · 目前版本 0.2.0-preview.12"><span class="bmark" aria-hidden="true">AIB</span><span class="btype" aria-hidden="true" hidden><span class="btx"></span><i class="bcur"></i></span><span class="tip" role="tooltip">目前版本 0.2.0-preview.12</span></div>', 'reason: ver_tip_shows_version ' + h);
  lang = 'en'; ok(F.brandHtml().includes('>Current version 0.2.0-preview.12<') && ['zh-TW', 'en', 'ja', 'ko'].every((l) => F.VER_NOW[l]), 'reason: ver_tip_four_languages'); lang = 'zh-TW';
  for (const bad of [undefined, null, {}, { version: '' }, { version: 5 }, { version: '<img src=x>' }, { version: 'x'.repeat(41) }]) { S.version = bad; const x = F.brandHtml(); ok(!x.includes('class="tip"') && !x.includes('tabindex') && x.includes('aria-label="AIB 多 AI 工作區"') && x.includes('>AIB</span>'), 'reason: ver_tip_none_without_a_version ' + JSON.stringify(bad)); }
  // 畫格:(先等)→ AIB → AI Basic → AI Best → 完整名稱 → AIB 停一下才收;每一步只多或少一個字;節奏照 Andy「太快,再慢一點」
  for (const l of ['zh-TW', 'en', 'ja', 'ko']) { lang = l; const fr = F.brandFrames(F.brandWords()), holds = fr.filter((x) => x.ms === 2350).map((x) => x.t), total = fr.reduce((n2, x) => n2 + x.ms, 0);
    ok(fr[0].t === null && fr[0].ms === 1500 && fr[fr.length - 1].t === 'AIB' && fr[fr.length - 1].ms === 1000 && JSON.stringify(holds) === JSON.stringify(['AI Basic', 'AI Best', W[l]]), 'reason: brand_frames_order ' + l + ' ' + holds.join('|'));
    ok(fr.slice(2).every((x, i) => Math.abs(Array.from(x.t).length - Array.from(fr[i + 1].t || 'AIB').length) <= 1) && total >= 12000 && total <= 17000 && fr.slice(1, -1).every((x) => x.ms === 2350 || (x.key ? x.ms === 150 : x.ms === 75)), 'reason: brand_frames_pace ' + l + ' ' + total); }
  lang = 'zh-TW'; S.version = { version: '1' };
  // 播一輪:跑完收回(那一層藏起來);播放中重畫停在同一格;播到一半不重開;展開中右邊計數膠囊漸隱、回 AIB 或中斷時漸現
  S.tree = new Map([['n1', { status: '開發中' }]]);
  ok(F.brandPlay() === true && btype.hidden === true && !barCls.has('brandon') && !ibCls.has('brandhide') && F.brandPlay() === false, 'reason: brand_play_starts_once'); // 先等 1.5 秒,還不蓋上
  { const t0 = timers.shift(); ok(t0[1] === 1500, 'reason: brand_waits_before_typing'); t0[0](); }
  ok(btype.hidden === false && barCls.has('brandon') && ibCls.has('brandhide') && ib.attrs['aria-hidden'] === 'true' && F.counts().includes('class="ib brandhide" aria-hidden="true"') && F.brandHtml().includes('<span class="btype" aria-hidden="true"><span class="btx">'), 'reason: brand_rerender_keeps_frame_and_hides_ib');
  let seen = [], hideLog = [], guard = 0; while (timers.length && guard++ < 200) { const t = timers.shift(); t[0](); seen.push(btx.textContent); hideLog.push(barCls.has('brandon')); }
  ok(seen.includes('AI Basic') && seen.includes('AI Best') && seen.includes('AIB 多 AI 工作區') && btype.hidden === true && S.brandText === null && S.brandRun === null && !S.brandHide && !barCls.has('brandon') && !ibCls.has('brandhide') && !('aria-hidden' in ib.attrs) && F.counts() === '<span class="ib">開發中 1 · 未驗 0 · 驗過 0</span>' && hideLog[hideLog.length - 2] === false && hideLog[hideLog.length - 1] === false, 'reason: brand_play_ends_back_to_aib');
  // 播到一半被中斷(例:開始打字),不可卡在隱藏
  ok(F.brandPlay() === true); timers.shift()[0](); ok(barCls.has('brandon') && S.brandHide === true, 'reason: brand_mid_hides_ib');
  doc.activeElement = { tagName: 'TEXTAREA', value: '打字中' }; timers.shift()[0]();
  ok(!barCls.has('brandon') && !ibCls.has('brandhide') && !S.brandHide && S.brandRun === null && !('aria-hidden' in ib.attrs), 'reason: brand_interrupt_unhides_ib');
  doc.activeElement = null; timers = [];
  // 不播:減少動態、分頁在背景、正在打字、有彈窗
  const no = (why) => { S.brandRun = null; ok(F.brandPlay() === false && !timers.length, 'reason: brand_stays_quiet_' + why); };
  still = true; no('reduced_motion'); still = false; doc.hidden = true; no('hidden'); doc.hidden = false;
  doc.activeElement = { tagName: 'TEXTAREA', value: '打到一半' }; no('typing'); doc.activeElement = { tagName: 'TEXTAREA', value: '' }; ok(F.brandMayPlay() === true, 'reason: brand_empty_box_is_not_typing'); doc.activeElement = null;
  doc.dlg = {}; no('dialog'); doc.dlg = null; S.add = {}; no('add_window'); S.add = null;
  // 回到前景:30 分內不播,滿 30 分才播
  S.brandAt = now; now += 29 * 60000; F.brandBack(); ok(!timers.length, 'reason: brand_back_too_soon'); now += 60000; F.brandBack(); ok(timers.length === 1, 'reason: brand_back_after_half_hour'); timers = []; S.brandRun = null; S.brandText = null;
  const css = fs.readFileSync(path.join(__dirname, '../dist/ws.css'), 'utf8');
  ok(/\.brandt \.tip\{display:none;/.test(css) && /\.brandt\.hasver:hover \.tip,\.brandt\.hasver:focus-visible \.tip\{display:block\}/.test(css), 'reason: ver_tip_hidden_until_hover_or_focus');
  ok(!/\.brandt[^{},]*:focus(?!-visible)[^{},]*\.tip/.test(css), 'reason: ver_tip_not_stuck_after_click');
  ok(/\.brandt\.big \.btype\{position:absolute;[^}]*white-space:nowrap;/.test(css) && /\.brandt\.big \.btype\[hidden\]\{display:none\}/.test(css) && /@media \(prefers-reduced-motion:reduce\)\{\.brandt\.big \.btype\{display:none\}\}/.test(css), 'reason: brand_overlay_does_not_push');
  ok(/\.bar0>span\.ib\{transition:opacity \.7s ease,visibility 0s linear 0s\}/.test(css) && /\.bar0\.brandon>span\.ib,\.bar0>span\.ib\.brandhide\{opacity:0;visibility:hidden;pointer-events:none;transition:opacity \.7s ease,visibility 0s linear \.7s\}/.test(css) && /@media \(prefers-reduced-motion:reduce\)\{\.bar0>span\.ib,\.bar0\.brandon>span\.ib,\.bar0>span\.ib\.brandhide\{opacity:1;visibility:visible;pointer-events:auto;transition:none\}\}/.test(css), 'reason: brand_ib_fades_smoothly');
  ok(ws.includes('<div class="bar0">${brandHtml()}${counts()}'), 'reason: ver_tip_wired');
  ok(ws.includes("if (!S.brandSeen && typeof brandPlay === 'function') { S.brandSeen = true; S.brandAt = Date.now(); brandPlay(); }") && ws.includes("document.addEventListener('visibilitychange', () => { if (typeof brandBack === 'function') brandBack(); });"), 'reason: brand_play_wired');
}
// 新版提示與升級視窗(Andy 11-30;08de5 b66f9504ef r3)
{ const a = ws.indexOf('  const UPD_URL = '), b = ws.indexOf('\n  }\n', ws.indexOf('  function brandHtml()')) + 5;
  const mk = (o = {}) => { const calls = [], timers = [], reply = {}; let now = 1e9;
    const box = vm.createContext({ S: { version: { version: '0.2.0-preview.12' }, upd: o.upd }, uiW: () => 'AIB 多 AI 工作區', askLang: () => o.lang || 'zh-TW', esc: (x) => String(x).replace(/[&<>"']/g, (c) => '&#' + c.charCodeAt(0) + ';'), hasAct: (t) => (o.acts || []).includes(t), render: () => 0, renderSoft: () => 0, errText: () => 'x', fpWin: () => !!o.win, Date: { now: () => now }, setTimeout: (f) => { timers.push(f); return 1; },
      act: async (t, body) => { calls.push([t, body]); const r = reply[t]; if (r instanceof Error) throw r; return r; }, fingerAct: async (t, body) => { calls.push(['fp:' + t, body]); const r = reply['fp:' + t]; if (r instanceof Error) throw r; return r || {}; } });
    vm.runInContext(ws.slice(a, b) + '\nthis.F = { UPD_W, updNew, updTick, updOpen, updDlgHtml, updGo, updClick, updKey, brandHtml, updMarkSeen, updSeen, updOnBrand, updUnhold, updKeyBrand };', box);
    return { box, F: box.F, S: box.S, calls, timers, reply, pass: (ms) => { now += ms; } }; };
  const INFO = { current: '0.2.0-preview.12', latest: '0.2.0-preview.13', newer: true, published_at: '2026-12-01T03:00:00Z', url: 'https://github.com/ez2app/ez2-aib/releases/tag/aibd-v0.2.0-preview.13' };
  const u = mk(); ok(['en', 'ja', 'ko'].every((l) => Object.keys(u.F.UPD_W['zh-TW']).every((k) => u.F.UPD_W[l][k]) && Object.keys(u.F.UPD_W['zh-TW'].s).join() === 'download,verify,approve,backup,swap,restart,confirm_or_roll_back' && Object.keys(u.F.UPD_W['zh-TW'].s).every((k) => u.F.UPD_W[l].s[k]) && Object.keys(u.F.UPD_W['zh-TW'].ph).every((k) => u.F.UPD_W[l].ph[k])), 'reason: upd_four_languages');
  for (const bad of [null, Object.assign({}, INFO, { newer: false }), Object.assign({}, INFO, { disabled: true }), Object.assign({}, INFO, { latest: '<img>' }), Object.assign({}, INFO, { newer: 'yes' })]) { u.S.upd = { info: bad }; ok(u.F.updNew() === null && !u.F.brandHtml().includes('hasnew'), 'reason: upd_only_when_newer ' + JSON.stringify(bad)); }
  u.S.upd = { info: Object.assign({}, INFO, { url: 'https://evil.example/aib' }) }; ok(u.F.updNew().url === '', 'reason: upd_url_only_our_release_page');
  u.S.upd = { info: INFO }; const h = u.F.brandHtml();
  ok(h.startsWith('<div class="brandt big hasnew" role="group" tabindex="0" aria-label="AIB 多 AI 工作區 · 目前版本 0.2.0-preview.12 · 有新版本 0.2.0-preview.13">') && h.includes('<i class="bnew" aria-hidden="true"></i>') && h.includes('<span>0.2.0-preview.12</span><i aria-hidden="true">→</i><b>0.2.0-preview.13</b>') && h.includes('發版日期 2026-12-01') && h.includes('data-updopen="1">升級</button>') && !h.includes('class="tip"'), 'reason: upd_brand_card ' + h);
  // 看過就收(Andy 挑丙):點字框 / 開視窗算看過,停上去不算;只告訴 aibd 一次;更新的版本號再亮;aibd 記得的照它
  { const q = mk({ upd: { info: INFO }, acts: ['update_seen'] }); q.reply.update_seen = {}; const brandEl = { cls: [], classList: { add: (c) => brandEl.cls.push(c) } };
    q.box.document = { querySelector: (s) => (s === '.brandt.hasnew' ? brandEl : null) };
    q.F.updOnBrand({ target: { closest: () => null } }); ok(!q.calls.length && !q.F.brandHtml().includes(' updseen'), 'reason: upd_click_elsewhere_is_not_seen');
    q.F.updOnBrand({ target: { closest: (s) => (s === '.brandt.hasnew' ? {} : null) } }); q.F.updMarkSeen();
    ok(brandEl.cls.join() === 'updseen' && q.calls.length === 1 && JSON.stringify(q.calls[0]) === '["update_seen",{"version":"0.2.0-preview.13"}]' && q.F.brandHtml().startsWith('<div class="brandt big hasnew updseen"') && q.F.brandHtml().includes('data-updopen="1"'), 'reason: upd_seen_once_card_stays ' + JSON.stringify(q.calls));
    q.S.upd.info = Object.assign({}, INFO, { latest: '0.2.0-preview.14' }); ok(!q.F.brandHtml().includes(' updseen'), 'reason: upd_newer_version_lights_again');
    q.S.upd = { info: Object.assign({}, INFO, { seen: true }) }; ok(q.F.brandHtml().includes('hasnew updseen'), 'reason: upd_seen_from_aibd_after_reload'); q.S.upd = { info: Object.assign({}, INFO, { seen: false }) }; ok(!q.F.brandHtml().includes(' updseen'), 'reason: upd_unseen_from_aibd_still_lit');
    { const K = mk({ upd: { info: INFO }, acts: ['update_seen'] }); K.reply.update_seen = {}; K.box.document = { querySelector: () => null }; let pd = 0; const on = { matches: (s) => s === '.brandt.hasnew' }, off = { matches: () => false }; const ev = (key, target, extra) => Object.assign({ key, target, preventDefault: () => { pd++; } }, extra || {});
      const r0 = [K.F.updKeyBrand(ev('Tab', on)), K.F.updKeyBrand(ev('Enter', off)), K.F.updKeyBrand(ev('a', on))]; K.box.imeBusy = () => true; const r1 = K.F.updKeyBrand(ev('Enter', on)); delete K.box.imeBusy; const n0 = K.calls.length;
      const r2 = K.F.updKeyBrand(ev(' ', on)); ok(r0.every((x) => x === false) && r1 === false && n0 === 0 && r2 === true && pd === 1 && K.calls.length === 1 && K.F.brandHtml().includes('hasnew updseen'), 'reason: upd_keyboard_enter_space_is_seen ' + JSON.stringify([r0, r1, n0, r2, pd, K.calls]));
      const E = mk({ upd: { info: INFO } }); E.box.document = { querySelector: () => null }; ok(E.F.updKeyBrand(ev('Enter', on)) === true && E.F.brandHtml().includes('hasnew updseen'), 'reason: upd_keyboard_enter_is_seen'); }
    ok(ws.includes("document.addEventListener('keydown', (e) => { if (typeof updKeyBrand === 'function') updKeyBrand(e); });"), 'reason: upd_keyboard_wired');
    const o = mk({ upd: { info: INFO } }); o.F.updOpen(); ok(!o.calls.some(([t]) => t === 'update_seen') && o.F.brandHtml().includes('hasnew updseen'), 'reason: upd_open_counts_as_seen'); }
  // 重畫時開著的卡接著開,滑鼠移到別處才收(定時器直接整頁重畫)
  { const q = mk({ upd: { info: INFO } }); let on = null; const gone = []; q.box.document = { querySelector: (s) => (on && s.split(', ').includes(on) ? { classList: { remove: (c) => gone.push(c) } } : null) };
    ok(!q.F.brandHtml().includes(' hold'), 'reason: upd_card_not_held_by_itself'); for (const k of ['.brandt.hasnew:hover', '.brandt.hasnew.hold']) { on = k; ok(q.F.brandHtml().startsWith('<div class="brandt big hasnew hold"'), 'reason: upd_card_survives_a_redraw ' + k); }
    on = '.brandt.hold'; q.F.updUnhold({ target: { closest: () => ({}) } }); ok(!gone.length, 'reason: upd_held_while_pointer_is_on_it'); q.F.updUnhold({ target: { closest: () => null } }); ok(gone.join() === 'hold', 'reason: upd_released_when_pointer_leaves'); }
  // 查新版:aibd 沒有這個 act 不叫;有就 6 小時一次
  { const t = mk(); t.F.updTick(); ok(!t.calls.length, 'reason: upd_check_needs_act');
    const t2 = mk({ acts: ['update_check'] }); t2.reply.update_check = INFO; t2.F.updTick(); t2.F.updTick(); t2.pass(5 * 3600000); t2.F.updTick(); ok(t2.calls.length === 1, 'reason: upd_check_six_hours'); t2.pass(3600000); t2.F.updTick(); ok(t2.calls.length === 2, 'reason: upd_check_again_later'); }
  // 舊 aibd(沒有 update_apply):只說明與發版頁連結,沒有確認鈕、沒有指令
  { const o = mk({ upd: { info: INFO } }); o.F.updOpen(); const d = o.F.updDlgHtml();
    ok(!d.includes('data-updgo') && !d.includes('data-updbackup') && d.includes('跟你的 AI 說「幫我更新 AIB」') && d.includes('href="' + INFO.url + '"') && !/<code|curl |aibd update|brew |sudo /.test(d), 'reason: upd_old_aibd_no_button_no_command ' + d);
    const w = mk({ upd: { info: INFO }, win: true }); w.F.updOpen(); ok(w.F.updDlgHtml().includes('AIB-Setup.exe'), 'reason: upd_old_aibd_windows_words'); }
  lateChecks.push((async () => { const tick = () => new Promise((r) => setImmediate(r));
    const g = mk({ upd: { info: INFO }, acts: ['update_compare', 'update_apply', 'update_status', 'owner_method_status'] }); g.reply.owner_method_status = { method: 'biometry', key_kind: 'touch_id' };
    // aibd U1(d12011b1b2b)的回答形狀:versions 由舊到新、may_be_more、releases、plan 只有代號
    g.reply.update_compare = { current: '0.2.0-preview.12', versions: [{ version: '0.2.0-preview.13', published_at: INFO.published_at, notes: '<img src=x onerror=1> 修好‮一​件', truncated: true, signed: false }, { version: '0.2.0-preview.14', published_at: INFO.published_at, notes: '再新一版', truncated: false, signed: false }], may_be_more: true, seats_running: 3, host_seats: 1, releases: 'https://github.com/ez2app/ez2-aib/releases', plan: ['download', 'verify', 'approve', 'backup', 'swap', 'restart', 'confirm_or_roll_back', 'rm -rf'] };
    g.F.updOpen(); await tick(); let d = g.F.updDlgHtml();
    ok(d.includes('&#60;img src=x onerror=1&#62; 修好一件') && !d.includes('<img') && !/[‮​]/.test(d) && d.includes('太長,這裡只顯示前段') && d.indexOf('0.2.0-preview.14</b><pre>') < d.indexOf('0.2.0-preview.13</b><pre>'), 'reason: upd_notes_are_text');
    ok(d.includes('可能還有更早的版本沒列在這裡') && d.includes('href="https://github.com/ez2app/ez2-aib/releases" target'), 'reason: upd_may_be_more');
    ok((d.match(/<li>/g) || []).length === 7 && d.includes('<li>請你本人確認</li>') && d.includes('這些說明沒有簽章') && d.includes('版本以系統確認視窗為準') && !d.includes('rm -rf') && d.includes('會停下 3 個開著的 AI 席;重啟後 AIB 會試著接回 · 其中管主機的 1 個要你按「再啟動」') && d.includes('data-updbackup="1" checked') && d.includes('<div class="uver">這個檔案跟 GitHub 上的發版一致;還沒有程式簽章 · AIB 不會在頁面上要你的密碼</div>') && d.includes('data-updgo="1">按指紋升級</button>') && !/type="password"/.test(d), 'reason: upd_dialog_plan_backup_verify ' + d);
    { const q = mk({ upd: { info: INFO }, acts: ['update_compare'] }); q.reply.update_compare = { versions: [{ version: '0.2.0-preview.13', notes: 'n', signed: true }] }; q.F.updOpen(); await tick(); ok(!q.F.updDlgHtml().includes('這些說明沒有簽章'), 'reason: upd_signed_notes_not_marked'); }
    { const q = mk({ upd: { info: INFO }, acts: ['update_compare'] }); q.reply.update_compare = { current: '0.2.0-preview.12', error: 'check_first' }; q.F.updOpen(); await tick(); ok(q.F.updDlgHtml().includes('讀不到版本說明'), 'reason: upd_check_first_says_so'); }
    g.F.updClick({ closest: (q) => (q === '[data-updbackup]' ? { checked: false } : null) }); ok(g.F.updDlgHtml().includes('不勾也會留上一版供退回'), 'reason: upd_unticked_says_what_stays');
    g.F.updClick({ closest: (q) => (q === '[data-updbackup]' ? { checked: true } : null) });
    g.reply.update_status = { phase: 'restart' }; await g.F.updGo(); await tick();
    const sent = g.calls.filter(([t]) => t === 'fp:update_apply'); ok(sent.length === 1 && JSON.stringify(sent[0][1]) === '{"backup":true}', 'reason: upd_apply_asks_the_person ' + JSON.stringify(sent));
    d = g.F.updDlgHtml(); ok(d.includes('重啟中…') && d.includes('data-updgo="1" disabled') && g.timers.length === 1, 'reason: upd_progress_shown');
    g.reply.update_status = new Error('down'); g.timers.shift()(); await tick(); ok(g.timers.length === 1, 'reason: upd_poll_survives_restart');
    g.reply.update_status = { phase: 'rolled_back' }; g.timers.shift()(); await tick(); ok(g.F.updDlgHtml().includes('已換回上一版') && !g.timers.length, 'reason: upd_end_state_stops_polling');
    // 鈕字跟著本人確認方式;沒有 ⇒ 不出鈕、不送、出說明卡
    for (const [own, win, want] of [[{ method: 'password', key_kind: 'login_password' }, false, '輸入登入密碼升級'], [{ method: 'windows_hello', key_kind: null }, true, '用 Windows Hello 升級']]) { const q = mk({ upd: { info: INFO }, win, acts: ['update_apply', 'owner_method_status'] }); q.reply.owner_method_status = own; q.F.updOpen(); await tick(); ok(q.F.updDlgHtml().includes('data-updgo="1">' + want + '</button>'), 'reason: upd_button_words_follow_the_method ' + want); }
    for (const [win, words] of [[true, '設定 → 帳戶 → 登入選項'], [false, '這台 Mac 現在沒有可用的本人確認方式']]) { const q = mk({ upd: { info: INFO }, win, acts: ['update_apply', 'owner_method_status'] }); q.reply.owner_method_status = { method: 'unknown', key_kind: null }; q.F.updOpen(); await tick(); const z = q.F.updDlgHtml(); await q.F.updGo();
      ok(!z.includes('data-updgo') && z.includes(words) && z.includes('AIB 不會在頁面上要你的密碼') && !/type="password"/.test(z) && z.includes('href="ms-settings:signinoptions"') === win && !q.calls.some(([t]) => t === 'fp:update_apply'), 'reason: upd_no_owner_method_no_button ' + win + ' ' + z.slice(-300)); }
    { const q = mk({ upd: { info: INFO } }); q.F.updOpen(); ok(q.F.updKey({ key: 'a' }) === false && q.F.updDlgHtml() !== '' && q.F.updKey({ key: 'Escape' }) === true && q.F.updDlgHtml() === '', 'reason: upd_escape_closes'); }
    const no = mk({ upd: { info: INFO }, acts: ['update_apply', 'owner_method_status'] }); no.reply.owner_method_status = { method: 'biometry', key_kind: 'touch_id' }; no.reply['fp:update_apply'] = Object.assign(new Error('x'), { code: 'finger_cancel' }); no.F.updOpen(); await tick(); await no.F.updGo(); ok(no.F.updDlgHtml().includes('沒有升級:finger_cancel') && !no.timers.length && no.S.upd.dlg.busy === false, 'reason: upd_cancel_changes_nothing');
    g.F.updClick({ closest: (q) => (q === '[data-updclose]' ? {} : null) }); ok(g.F.updDlgHtml() === '', 'reason: upd_close');
  })());
  const css = fs.readFileSync(path.join(__dirname, '../dist/ws.css'), 'utf8');
  ok(/\.brandt\.big\.hasnew\{animation:brbreath 4\.2s ease-in-out infinite\}/.test(css) && /@keyframes brbreath\{0%,85\.714%,100%\{[^}]*\}42\.857%\{[^}]*\}\}/.test(css) && /@media \(prefers-reduced-motion:reduce\)\{\.brandt\.big\.hasnew,\.brandt\.big\.hasnew \.btype\{animation:none;/.test(css), 'reason: upd_glow_breathes_or_stands_still');
  ok(/\.brandt \.bnew\{[^}]*background:var\(--red\);[^}]*animation:brdot 4\.2s ease-in-out infinite\}/.test(css) && /@keyframes brdot\{0%,85\.714%,100%\{[^}]*\}42\.857%\{[^}]*\}\}/.test(css), 'reason: upd_dot_breathes_with_the_title');
  ok(/\.brandt\.big\.hasnew\.updseen,\.brandt\.big\.hasnew\.updseen \.btype\{animation:none;box-shadow:none\}/.test(css) && /\.brandt\.hasnew\.updseen \.bnew\{display:none\}/.test(css), 'reason: upd_seen_puts_the_light_out');
  ok((css.match(/\.updseen/g) || []).length === 3, 'reason: upd_seen_class_is_its_own');
  ok(ws.includes("document.addEventListener('click', (e) => { if (typeof updOnBrand === 'function') updOnBrand(e); });") && !/(pointerover|mouseover|focusin)[^\n]*updOnBrand/.test(ws) && !ws.includes("['pointerover'") && !/localStorage[^\n]*upd|upd[^\n]*localStorage/i.test(ws.slice(ws.indexOf('const UPD_URL'), ws.indexOf('const VER_NOW'))), 'reason: upd_seen_wired_without_browser_storage');
  ok(ws.includes("document.addEventListener('pointerover', (e) => { if (typeof updUnhold === 'function') updUnhold(e); });") && css.includes('.brandt.hasnew:hover .ucard,.brandt.hasnew.hold .ucard,'), 'reason: upd_held_card_is_shown_and_released');
  ok(ws.includes("if (typeof updTick === 'function') updTick();") && ws.includes("${typeof updDlgHtml === 'function' ? updDlgHtml() : ''}`, fkF, fkT), tlKept = fkSet.t;") && ws.includes("update_apply: (b) => ['升級 AIB', [['版本', '以系統確認視窗為準', true]") && ws.includes("if (typeof updKey === 'function' && updKey(e)) e.preventDefault();") && ws.includes('render(); updFocus();') && ws.includes('return !S.add && !(S.upd && S.upd.dlg) && '), 'reason: upd_wired');
}
// 工作台瘦身(Andy 11-27 10:25 截圖「最上方那塊太佔位」;20:0x 准 MOCK-slim)併進預覽版(ebab8 7b3dec722c):等你決定照 Andy 13:3x 收進右欄事件那格(data-evblk="dq")。
// 收起時一行摘要「出手 N · 在做 / 閒」、不列題目也沒有輸入框;展開後每件一行;按「回答」那一件才攤開輸入框;沒有件數也沒有席時整格不出
{
  const a = ws.indexOf('  const DQ_ORDER = {'), b = ws.indexOf('  // ---------- 中:標題與七站');
  ok(a > 0 && b > a, 'reason: dq_slim_block_found');
  const E = (x) => String(x).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/"/g, '&quot;');
  const day = (d) => new Date(Date.now() - d * 86400000).toISOString();
  const cards = [{ card_id: 'andy:c1', tag: '決定', text: '要不要照這個做一', rec: '照做', since: day(6) }, { card_id: 'andy:c2', tag: '出手', text: '題目二', since: day(1) }, { card_id: 'andy:c3', tag: '知道', text: '知道三', since: day(0.01) }];
  const seats = [{ seat_id: 's1' }, { seat_id: 's2' }, { seat_id: 's3' }], now = { s1: { state: 'busy' }, s2: { state: 'reply' } };
  const db = { S: { aslots: cards, kids: null, dismissed: new Set(), ansDraft: {} }, esc: E, TAG_K: {}, sessionStorage: { getItem: () => null, setItem: () => {} }, evCount: () => 0, evByCls: () => ({}), present: () => db.P, P: seats, nowOf: (id) => now[id] || null, stallOf: () => null, seatShort: (x) => x.seat_id, ago: () => '', stationIdx: () => 0, evBlkCtrl: (id) => `<i data-ctl="${id}"></i>` };
  vm.createContext(db);
  vm.runInContext(ws.slice(a, b) + '\nthis.decideHtml = decideHtml;', db);
  let h = db.decideHtml();
  ok(/^<div class="dqbox has fold" data-dqbox="1" data-evblk="dq"><div class="dqtop"><button type="button" class="dqt" data-dqtoggle="1" aria-expanded="false"><b>等你決定<\/b><span class="dqn">3<\/span><span class="dqs">出手 2 · 2 在做 \/ 1 閒<\/span>/.test(h) && /<i data-ctl="dq"><\/i>/.test(h) && !/dqr|data-ansfor|data-top3/.test(h), 'reason: dq_fold_not_one_summary_line ' + h);
  db.S.dqOpen = true; h = db.decideHtml();
  ok((h.match(/class="dqr dq1"/g) || []).length === 3 && !/data-ansfor|class="ansi"/.test(h) && !/class="dqs"/.test(h), 'reason: dq_open_not_one_line_each ' + h.slice(0, 400));
  ok((h.match(/data-dqans="andy:c1"/g) || []).length === 1 && !/data-dqans="andy:c3"/.test(h) && />知道了</.test(h), 'reason: dq_know_gets_answer_button');
  db.S.dqAns = 'andy:c1'; h = db.decideHtml();
  ok((h.match(/data-ansfor=/g) || []).length === 1 && /data-ansfor="andy:c1"/.test(h) && /class="dqr dqon"/.test(h) && /data-pick="照建議:照做"/.test(h) && /data-dqans="">收起</.test(h), 'reason: dq_answer_not_only_that_one ' + h.slice(0, 500));
  db.S.aslots = []; db.P = []; ok(db.decideHtml() === '', 'reason: dq_shown_with_nothing_to_decide'); db.P = seats;
  // ebab8 22:48:補登卡也算一件 ⇒ 徽章數字算進去;沒別的件時也要出這一格;「另有 N 則在下方」不把卡算成下方的
  db.rdCardHtml = () => '<div class="rdcard">卡</div>'; db.S.aslots = []; db.P = []; h = db.decideHtml();
  ok(/<span class="dqn">1<\/span>/.test(h) && h.includes('<div class="rdcard">卡</div>') && !/另有 \d+ 則在下方/.test(h), 'reason: dq_badge_counts_readd_card ' + h.slice(0, 300));
  db.S.dqOpen = true; ok(!db.decideHtml().includes('現在沒有等你決定的'), 'reason: dq_card_not_called_empty');
  db.S.aslots = cards; db.P = seats; h = db.decideHtml(); ok(/<span class="dqn">4<\/span>/.test(h), 'reason: dq_badge_card_plus_items'); db.rdCardHtml = undefined; db.S.aslots = [];
  db.S.aslots = Array.from({ length: 19 }, (_, i) => ({ card_id: 'andy:n' + i, tag: '決定', text: 't' + i, since: day(i / 10) })); db.S.dqAns = null; h = db.decideHtml();
  ok((h.match(/class="dqr dq1"/g) || []).length === 8 && /還有 11 則/.test(h), 'reason: dq_open_not_eight_then_more');
  ok(ws.includes("if (x.closest('[data-dqtoggle]')) { S.dqOpen = S.dqOpen !== true; return render(); }") && ws.includes("const da = x.closest('[data-dqans]'); if (da) { S.dqAns = da.dataset.dqans || null;"), 'reason: dq_clicks_not_wired');
  // 頂端不放等你決定(Andy 13:3x:正上方留給動畫)
  ok(!/\$\{decideHtml\(\)\}[^\n]*<div class="upper">/.test(ws), 'reason: dq_back_at_the_top');
  const css = fs.readFileSync(path.join(__dirname, '../dist/ws.css'), 'utf8');
  ok(/\.dq1 \.dqq1\{[^}]*text-overflow:ellipsis/.test(css) && /\.dqr\.dq1\{[^}]*display:flex/.test(css), 'reason: dq_slim_css_missing');
}
// Skill 管理(Andy 11-27 22:0x;DESIGN-skill-manage-ebab8-1127 r1 + 3e53b PRE-READ):列表讀 skill_list、每顆鈕看各自的 act、名字 / 說明一律純文字、
// 存之前算內文 sha256 前 8、送出的就是那份、等驗證時框鎖住、刪除要頁面內再按一次
{
  const a = ws.indexOf('  const SK_NAME_RE = '), b = ws.indexOf('  // Andy 11-27 20:2x:AI 登入改成', a);
  ok(a > 0 && b > a, 'reason: sk_block_found');
  const E = (x) => String(x == null ? '' : x).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const ALL = ['skill_list', 'skill_read', 'skill_save', 'skill_toggle', 'skill_delete'];
  const mkEl = (skf) => ({ value: '', textContent: '', disabled: false, readOnly: false, dataset: skf ? { skf } : {} });
  const mkDlg = () => {
    const els = {}, d = { open: false, closed: 0, listeners: {}, showModal() { d.open = true; }, close() { d.open = false; d.closed++; }, addEventListener(k, f) { d.listeners[k] = f; } };
    Object.defineProperty(d, 'innerHTML', { set(h) { for (const k of Object.keys(els)) delete els[k]; for (const m of h.matchAll(/data-(skf="[a-z]+"|skt|skchk|sksha|sksave)/g)) els[m[1]] = mkEl((/skf="([a-z]+)"/.exec(m[1]) || [])[1]); d.html = h; }, get() { return d.html; } });
    d.querySelector = (sel) => els[sel.replace(/^\[data-|\]$/g, '')] || null;
    d.querySelectorAll = (sel) => (sel === '[data-skf]' ? Object.keys(els).filter((k) => k.startsWith('skf=')).map((k) => els[k]) : []);
    d.f = (k) => els['skf="' + k + '"']; d.e = (k) => els[k];
    return d;
  };
  const calls = [], c = { S: { skTab: 'on' }, esc: E, subTabsHtml: (k, v) => `<T ${k}:${v}>`, render: () => { c.renders++; }, renders: 0, setTimeout: () => 0, TextEncoder, crypto: require('crypto').webcrypto, Uint8Array,
    errText: (e) => 'ERR:' + ((e && e.code) || ''), acts: ALL.slice(), hasAct: (t) => c.acts.includes(t),
    act: async (t, body) => { calls.push([t, body]); return c.reply[t]; }, reply: {},
    fingerAct: async (t, body) => { calls.push(['finger:' + t, JSON.parse(JSON.stringify(body)), c.dlg && c.dlg.f('text') ? c.dlg.f('text').readOnly : c.dlg && c.dlg.f('body') ? c.dlg.f('body').readOnly : null, c.S.skPend && c.S.skPend.sha8]); if (c.fail) throw c.fail; return { ok: true }; },
    document: { getElementById: (id) => (id === 'skdlg' ? c.dlg : null), createElement: () => (c.dlg = mkDlg()), body: { appendChild: () => {} } } };
  vm.createContext(c);
  vm.runInContext(ws.slice(a, b) + '\nthis.skillHtml = skillHtml; this.skDlg = skDlg; this.skDlgCheck = skDlgCheck; this.skSave = skSave; this.skOpen = skOpen; this.skWrite = skWrite; this.skLoad = skLoad;', c);
  const sha8 = (t) => require('crypto').createHash('sha256').update(Buffer.from(t, 'utf8')).digest('hex').slice(0, 8);
  // 舊 aibd:不呼叫、不出新增鈕、照舊說這一版還沒有
  c.acts = ['other']; let h = c.skillHtml();
  ok(/這一版 AIB 還沒有/.test(h) && !/data-sknew/.test(h) && !c.S.sk && !calls.length, 'reason: sk_old_aibd_not_said ' + h);
  c.acts = ALL.slice();
  const bad = '<img src=x onerror=alert(1)>';
  c.S.sk = { list: [{ name: 'pixel-studio', description: bad, enabled_for: ['claude'], kind: 'linked' }, { name: 'data-clean', description: 'd"q', enabled_for: [], kind: 'source_only' }, { name: 'ez2-old', description: 'x', enabled_for: ['claude'], kind: 'local' }] };
  h = c.skillHtml();
  ok(!h.includes('<img') && h.includes('&lt;img src=x onerror=alert(1)&gt;'), 'reason: sk_description_as_html ' + h);
  ok(/改動不會自動推上共用倉/.test(h) && /data-sknew="1"/.test(h), 'reason: sk_head_note_or_new_missing');
  c.S.sk.list.push({ name: 'x<b>y', description: '', enabled_for: ['claude'], kind: 'linked' }); h = c.skillHtml(); c.S.sk.list.pop();
  ok(!h.includes('x<b>y') && h.includes('<span class="hn">x&lt;b&gt;y<i'), 'reason: sk_name_as_html');
  ok(/data-skedit="pixel-studio"/.test(h) && /data-sktog="pixel-studio" data-skon="0"[^>]*>關閉</.test(h) && /data-skdel="pixel-studio"/.test(h) && !/data-clean/.test(h), 'reason: sk_on_row_buttons ' + h);
  ok(/ez2-old<i class="aw">x<\/i><\/span><span class="hv">只有本機副本<\/span><\/div>/.test(h) && !/data-sk[a-z]+="ez2-old"/.test(h), 'reason: sk_local_copy_gets_buttons');
  c.S.sk.list.push({ name: 'odd-one', description: '', enabled_for: ['claude'], kind: 'other' }); h = c.skillHtml(); c.S.sk.list.pop();
  ok(/odd-one<i class="aw"><\/i><\/span><span class="hv">這頁不動它<\/span><\/div>/.test(h), 'reason: sk_kind_other_gets_buttons');
  { const keep = c.S.sk.list; c.S.sk.list = []; c.S.sk.state = 'no_folder'; h = c.skillHtml(); ok(/還沒有技能資料夾/.test(h) && /data-sknew/.test(h), 'reason: sk_no_folder'); c.S.sk.list = keep; c.S.sk.state = 'ok'; }
  c.S.skTab = 'off'; h = c.skillHtml();
  ok(/data-sktog="data-clean" data-skon="1"[^>]*>啟用</.test(h) && /d&quot;q/.test(h) && !/pixel-studio/.test(h), 'reason: sk_off_tab ' + h);
  c.acts = ['skill_list', 'skill_read', 'skill_save']; h = c.skillHtml();
  ok(/data-skedit="data-clean"/.test(h) && !/data-sktog|data-skdel/.test(h), 'reason: sk_button_without_its_act');
  c.acts = ['skill_list']; h = c.skillHtml();
  ok(!/data-sknew|data-skedit/.test(h), 'reason: sk_new_or_edit_without_save'); c.acts = ALL.slice();
  c.S.sk.del = 'data-clean'; h = c.skillHtml();
  ok(/確定刪除\?[^<]*垃圾桶[^<]*<\/span><button type="button" class="k n" data-skdelok="data-clean">確定刪除<\/button><button type="button" class="k" data-skdel="">取消<\/button>/.test(h), 'reason: sk_delete_not_two_step ' + h);
  c.S.sk.del = ''; c.S.skTab = 'on';
  ok(ws.includes("{ const b = x.closest('[data-skdel]'); if (b) { if (S.sk && !S.sk.busy) S.sk.del = b.dataset.skdel; return render(); } }") && ws.includes("{ const b = x.closest('[data-skdelok]'); if (b) { const n = b.dataset.skdelok; skWrite('skill_delete', { name: n }") && ws.includes("skWrite('skill_toggle', { name: n, provider: 'claude', on }") && ws.includes("if (x.closest('[data-sknew]')) { if (!(S.sk && S.sk.busy) && hasAct('skill_save') === true) skDlg({ mode: 'new' }); return; }"), 'reason: sk_clicks_not_wired');
  ok(ws.includes("d.querySelector('[data-skt]').textContent = isNew ?") && ws.includes("d.querySelector('[data-skf=\"text\"]').value = String(o.text || '');"), 'reason: sk_dialog_text_not_plain');
  { // 驗證卡:aibd 202 給的 sha8 優先;跟頁面算的不一樣就叫人按取消(c2f0b 3df519ceeb 第 7 點)
    const lines = ['skill_save', 'skill_toggle', 'skill_delete'].map((k) => (ws.match(new RegExp('\\n    ' + k + ': \\(b, first\\) => .*')) || [''])[0]);
    ok(lines.every(Boolean), 'reason: sk_finger_card_found');
    { const i = ws.indexOf('  function fpcOpen(type, body, first, until) {'), src = ws.slice(i, ws.indexOf('\n  }\n', i) + 4); const fo = { FP_WHAT: { skill_save: () => ['PAGE', []], other_x: () => ['PAGE', []] }, FPC: {}, FP_CODE_RE: /^$/, clearTimeout: () => {}, fpcPaint: () => {}, fpPairCode: async () => '', Date, Math, String, Array, Object, Promise };
      vm.createContext(fo); vm.runInContext(src + '\nthis.fpcOpen = fpcOpen;', fo); const sh = { shown: [{ k: '技能', v: 'x' }], words: 'AIBD' };
      ok(fo.fpcOpen('skill_save', {}, sh, Date.now() + 60000).what === 'PAGE' && fo.fpcOpen('other_x', {}, sh, Date.now() + 60000).what === 'AIBD' && sh.shown.length === 1, 'reason: sk_card_overridden_by_shown');
      // 3e53b r6 §4:aibd shown 的「會刪掉最舊 vN」「會停用」要留,頁面同句拿掉;git 讀入 / 更新整張用 aibd 的
      fo.FP_WHAT.skill_save = () => ['PAGE', [['技能', 'x', true], ['', '已有 10 版:存了之後最舊的 v1 會刪掉,不能救回'], ['', '所有 AI 都會照這份指令做']]]; fo.FP_WHAT.skill_git_update = () => ['PAGE', []];
      const s2 = { shown: [{ k: '技能', v: 'x' }, { k: '', v: '已有 10 版:最舊的 v3 會刪掉,不能救回' }, { k: '', v: '完成後會停用' }], words: 'AIBD' }, o2 = fo.fpcOpen('skill_save', {}, s2, Date.now() + 60000);
      ok(o2.what === 'PAGE' && JSON.stringify(o2.lines) === JSON.stringify([['技能', 'x', true], ['', '所有 AI 都會照這份指令做'], ['', '已有 10 版:最舊的 v3 會刪掉,不能救回'], ['', '完成後會停用']]), 'reason: sk_card_drops_aibd_drop_line ' + JSON.stringify(o2.lines));
      ok(fo.fpcOpen('skill_git_update', {}, sh, Date.now() + 60000).what === 'AIBD', 'reason: skg_card_not_aibd'); }
    const fc = { S: { skPend: { op: 'new', sha8: '1234abcd' } }, String }; vm.createContext(fc); vm.runInContext('this.W = {' + lines.join('') + '\n};', fc);
    const flat = (w) => w[0] + '|' + w[1].map((x) => x[0] + '=' + x[1]).join('|');
    ok(flat(fc.W.skill_save({ name: 'my-skill' }, { sha8: '1234abcd' })) === '新增技能 my-skill|技能=my-skill|內文 sha256 前 8=1234abcd|=所有 AI 都會照這份指令做', 'reason: sk_card_save ' + flat(fc.W.skill_save({ name: 'my-skill' }, { sha8: '1234abcd' })));
    ok(/內文 sha256 前 8=ffff0000\|=⚠️ 跟頁面上的 1234abcd 不一樣,按取消/.test(flat(fc.W.skill_save({ name: 'my-skill' }, { sha8: 'ffff0000' }))), 'reason: sk_card_sha_mismatch_not_said');
    ok(/內文 sha256 前 8=1234abcd/.test(flat(fc.W.skill_save({ name: 'x' }, {}))), 'reason: sk_card_page_sha_when_aibd_silent');
    fc.S.skPend.op = 'edit'; ok(/^改寫技能 x\|/.test(flat(fc.W.skill_save({ name: 'x' }, {}))), 'reason: sk_card_edit_word');
    ok(/^關閉技能 x\|技能=x\|內文 sha256 前 8=aa11bb22\|給=Claude\|=關掉後/.test(flat(fc.W.skill_toggle({ name: 'x', on: false }, { sha8: 'aa11bb22' }))) && /^啟用技能 x/.test(flat(fc.W.skill_toggle({ name: 'x', on: true }, {}))), 'reason: sk_card_toggle');
    ok(/^刪除技能 x\|技能=x\|內文 sha256 前 8=cc33dd44\|=搬到共用倉外的垃圾桶/.test(flat(fc.W.skill_delete({ name: 'x' }, { sha8: 'cc33dd44' }))), 'reason: sk_card_delete');
  }
  c.reply.skill_list = { skills: c.S.sk.list };
  lateChecks.push((async () => {
    const tick = () => new Promise((r) => setImmediate(r));
    c.skDlg({ mode: 'new' }); const d = c.dlg;
    ok(d.open && d.e('skt').textContent === '新增技能' && d.e('sksave').disabled, 'reason: sk_new_dialog');
    for (const [nm, why] of [['con', '保留名'], ['Abc', '小寫'], ['a-', '頭尾'], ['lpt9', '保留名']]) { d.f('name').value = nm; await c.skDlgCheck(); ok(d.e('skchk').textContent.includes(why) && d.e('sksave').disabled && !d.e('sksha').textContent, 'reason: sk_bad_name_allowed ' + nm); }
    d.f('name').value = 'my-skill'; d.f('desc').value = ' 做 \n 一件事 '; d.f('body').value = '# 標題\n內文';
    d.f('name').value = 'my-skill'; d.f('desc').value = '  '; await c.skDlgCheck(); ok(d.e('sksave').disabled && /說明要寫一句/.test(d.e('skchk').textContent), 'reason: sk_empty_description_allowed');
    d.f('desc').value = ' 做 \n 一件事 ';
    const want = '---\nname: my-skill\ndescription: "做 一件事"\n---\n\n# 標題\n內文';
    // f163c L1:說明要包成 JSON 字串,YAML 讀回來跟打的一樣(冒號、[ 開頭、* 開頭、# 註解、引號、反斜線)
    for (const raw of ['跑收據: 用共用腳本', '[草稿] 測試', '*重點', 'a #b', '說 "引號" 與 \\ 斜線', "it's"]) {
      d.f('desc').value = raw; const o = vm.runInContext('skDlgVal()', c); const line = o.text.split('\n')[2];
      ok(line === 'description: ' + JSON.stringify(raw) && JSON.parse(line.slice(13)) === raw, 'reason: sk_description_not_quoted ' + line);
    }
    d.f('desc').value = ' 做 \n 一件事 ';
    await c.skDlgCheck();
    ok(!d.e('sksave').disabled && d.e('sksha').textContent.includes(sha8(want)) && !d.e('skchk').textContent, 'reason: sk_sha8_not_shown ' + d.e('sksha').textContent);
    calls.length = 0; await c.skSave(); await tick();
    const f = calls.find((x) => x[0] === 'finger:skill_save');
    ok(f && f[1].text === want && f[1].name === 'my-skill' && !('base_sha' in f[1]) && f[2] === true && f[3] === sha8(want), 'reason: sk_save_not_bound ' + JSON.stringify(f));
    ok(!d.open && /已存技能 my-skill\(/.test(c.S.sk.msg) && !c.S.sk.busy && calls.some((x) => x[0] === 'skill_list'), 'reason: sk_save_after');
    // 改寫:讀全文 + 版本碼;沒版本碼不開(不能盲蓋)
    c.reply.skill_read = { text: '---\nname: pixel-studio\n---\nold', sha256: '' }; d.closed = 0; d.open = false;
    await c.skOpen('pixel-studio'); ok(!d.open && /版本碼/.test(c.S.sk.msg), 'reason: sk_edit_without_base_sha');
    await c.skOpen('no-such'); ok(!calls.some((x) => x[0] === 'skill_read' && x[1].name === 'no-such'), 'reason: sk_edit_unknown_name');
    const base = 'ab'.repeat(32); c.reply.skill_read = { text: '---\nname: pixel-studio\n---\nold', sha256: base };
    await c.skOpen('pixel-studio');
    ok(d.open && d.e('skt').textContent === '改寫技能 pixel-studio' && d.f('text').value === '---\nname: pixel-studio\n---\nold', 'reason: sk_edit_dialog');
    // f163c AUDIT-empty-finger #1:沒改字 ⇒ 存檔鈕灰、寫「沒有改動」、按了也不叫指紋
    await c.skDlgCheck(); ok(d.e('sksave').disabled && d.e('skchk').textContent === '沒有改動,不用存', 'reason: sk_unchanged_save_enabled ' + d.e('skchk').textContent);
    { const n0 = calls.length; await c.skSave(); ok(calls.length === n0 && d.open, 'reason: sk_unchanged_asks_finger'); }
    d.f('text').value = '---\nname: pixel-studio\n---\nold '; await c.skDlgCheck(); ok(!d.e('sksave').disabled && d.e('skchk').textContent === '', 'reason: sk_changed_blocked');
    { // f163c N4:版本清單還沒讀回來不能存(存之前要知道會不會擠掉最舊那版);讀不到照樣可存但先講
      const a0 = c.acts, v0 = c.S.skv; c.acts = a0.concat('skill_versions'); c.S.skv = { name: 'pixel-studio', loading: true }; await c.skDlgCheck();
      ok(d.e('sksave').disabled && d.e('skchk').textContent === '版本清單還在讀,讀完才能存(要先知道會不會刪掉最舊那版)', 'reason: skv_save_before_list ' + d.e('skchk').textContent);
      { const n0 = calls.length; await c.skSave(); ok(calls.length === n0, 'reason: skv_save_sent_before_list'); }
      c.S.skv = { name: 'other', list: [] }; await c.skDlgCheck(); ok(d.e('sksave').disabled, 'reason: skv_save_with_other_list');
      c.S.skv = { name: 'pixel-studio', err: 'x' }; await c.skDlgCheck(); ok(!d.e('sksave').disabled && /版本清單讀不到/.test(d.e('skchk').textContent), 'reason: skv_save_list_err_no_word');
      c.S.skv = { name: 'pixel-studio', max: 10, list: [] }; await c.skDlgCheck(); ok(!d.e('sksave').disabled && d.e('skchk').textContent === '', 'reason: skv_save_after_list');
      c.acts = a0; c.S.skv = v0; }
    { const fa0 = c.fingerAct, n0 = calls.length; c.fingerAct = async () => ({ done: true, nothing: true }); await c.skSave(); c.fingerAct = fa0; ok(c.S.sk.msg === '沒有改動,沒有存(也沒叫驗證)', 'reason: sk_nothing_reply_said_saved ' + c.S.sk.msg);
      c.fingerAct = async () => ({ done: true, v: 12, dropped_v: 2 }); await c.skOpen('pixel-studio'); d.f('text').value = '---\nname: pixel-studio\n---\nnew2'; await c.skSave(); c.fingerAct = fa0; ok(/= v12;最舊的 v2 已刪掉/.test(c.S.sk.msg), 'reason: sk_save_version_words ' + c.S.sk.msg); calls.length = n0; }
    await c.skOpen('pixel-studio');
    d.f('text').value = '---\nname: pixel-studio\n---\nold';
    d.f('text').value = '---\nname: other\n---\nx'; await c.skDlgCheck();
    ok(d.e('sksave').disabled && /name: pixel-studio/.test(d.e('skchk').textContent), 'reason: sk_edit_rename_allowed');
    d.f('text').value = '---\r\nname: pixel-studio\r\n---\nnew'; await c.skDlgCheck(); ok(!d.e('sksave').disabled, 'reason: sk_crlf_refused');
    c.fail = Object.assign(new Error('x'), { status: 409 }); calls.length = 0; await c.skSave();
    const g = calls.find((x) => x[0] === 'finger:skill_save');
    ok(g && g[1].base_sha === base && g[2] === true && d.open && /別人剛改過/.test(d.e('skchk').textContent) && d.f('text').readOnly === false && !d.e('sksave').disabled, 'reason: sk_edit_409 ' + JSON.stringify(g) + d.e('skchk').textContent);
    c.fail = null;
    // 啟用 / 關閉 / 刪除:名字要在清單裡、一次一件
    calls.length = 0; await c.skWrite('skill_toggle', { name: 'nope', provider: 'claude', on: true }, 'x');
    ok(!calls.length, 'reason: sk_write_unknown_name');
    c.S.sk.busy = true; await c.skWrite('skill_delete', { name: 'data-clean' }, 'x'); ok(!calls.length, 'reason: sk_write_while_busy'); c.S.sk.busy = false;
    await c.skWrite('skill_delete', { name: 'data-clean' }, '已刪'); ok(calls[0][0] === 'finger:skill_delete' && c.S.sk.msg === '已刪' && !c.S.sk.busy, 'reason: sk_delete_flow');
    c.fingerAct = async () => ({ done: true, claude: 'not_ours' }); await c.skWrite('skill_delete', { name: 'data-clean' }, '已刪');
    ok(c.S.sk.msg === '已刪;Claude 那邊不是 AIB 建的連結,沒動它', 'reason: sk_delete_link_result ' + c.S.sk.msg);
    c.fingerAct = async () => { throw Object.assign(new Error('x'), { status: 409, body: { reason: 'changed' } }); }; await c.skWrite('skill_toggle', { name: 'data-clean', provider: 'claude', on: true }, 'x');
    ok(/別人剛改過這份技能,關掉重新打開再改/.test(c.S.sk.msg), 'reason: sk_reason_words ' + c.S.sk.msg);
    for (const [rc, w] of [['page_only', '只有這台 AIB 的內建頁'], ['skills_built_in_page_only', '只有這台 AIB 的內建頁'], ['front_matter', 'description 要加引號']]) { c.fingerAct = async () => { throw Object.assign(new Error('x'), { status: 400, body: { reason: rc } }); }; await c.skWrite('skill_toggle', { name: 'data-clean', provider: 'claude', on: true }, 'x'); ok(c.S.sk.msg.includes(w), 'reason: sk_reason_words ' + rc + ' ' + c.S.sk.msg); }
  })());
  const css = fs.readFileSync(path.join(__dirname, '../dist/ws.css'), 'utf8');
  ok(/\.skform textarea\{[^}]*monospace/.test(css) && /\.skrow \.skb\{/.test(css), 'reason: sk_css_missing');
}
// 統一資訊卡 + Skill 版本歷史 + 從 git 讀入骨架(Andy 11-28 08:3x / 08:4x;DECISION-itemcard-council-ebab8-1128 r1 §一 §六 §八;形狀 IFACE-itemcard-page-fc7f9-1128)
// 作者寫的 / AIB 量到的分開、語系退回、外來字一律 esc、https 才是連結;版本清單、回退 / 刪版走本人驗證、超過 10 版先講;git 預覽內容當純文字、加入走驗證
{
  const a = ws.indexOf('  const SK_NAME_RE = '), b = ws.indexOf('  // Andy 11-27 20:2x:AI 登入改成', a);
  const E = (x) => String(x == null ? '' : x).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const ALL = ['skill_list', 'skill_read', 'skill_save', 'skill_toggle', 'skill_delete', 'skill_versions', 'skill_version_read', 'skill_version_revert', 'skill_version_delete', 'skill_git_preview', 'skill_git_add'];
  const calls = [], c = { S: { skTab: 'on' }, esc: E, subTabsHtml: () => '', render: () => {}, setTimeout: () => 0, TextEncoder, crypto: require('crypto').webcrypto, Uint8Array, lang: 'zh-TW', askLang: () => c.lang,
    errText: (e) => 'ERR:' + ((e && (e.pageMsg || e.code)) || ''), acts: ALL.slice(), hasAct: (t) => c.acts.includes(t),
    act: async (t, body) => { calls.push([t, body]); if (c.fail && c.failOn === t) throw c.fail; return typeof c.reply[t] === 'function' ? c.reply[t](body) : c.reply[t]; }, reply: {},
    fingerAct: async (t, body) => { calls.push(['finger:' + t, JSON.parse(JSON.stringify(body)), JSON.parse(JSON.stringify(c.S.skvPend || null))]); if (c.fail && c.failOn === 'finger') throw c.fail; return c.fres || { done: true }; },
    document: { getElementById: (id) => (id === 'skdlg' ? c.dlg || null : null), createElement: () => ({}), body: { appendChild: () => {} } } };
  vm.createContext(c);
  vm.runInContext(ws.slice(a, b) + '\nthis.icHtml = icHtml; this.icHead = icHead; this.icPick = icPick; this.skillHtml = skillHtml; this.skvLoad = skvLoad; this.skvHtml = skvHtml; this.skvSee = skvSee; this.skvWrite = skvWrite; this.skvDiff = skvDiff; this.skgHtml = skgHtml; this.skgGo = skgGo; this.skgAdd = skgAdd; this.skgMount = skgMount; this.skBad = skBad; this.skErr = skErr; this.icIcon = icIcon; this.ivGet = ivGet; this.ivSet = ivSet; this.ivColsSet = ivColsSet; this.ivColsSaved = ivColsSaved; this.ivPage = ivPage; this.ivGo = ivGo; this.ivNarrow = ivNarrow; this.icTtl = icTtl; this.icLine1 = icLine1; this.icClash = icClash; this.skgFrom = skgFrom; this.icSame = icSame; this.ivHtml = ivHtml; this.skRow = skRow; this.skuCheck = skuCheck; this.skuHtml = skuHtml; this.skuGo = skuGo; this.skGit = skGit; this.skOffSay = skOffSay;', c);
  const card = { kind: 'skill', id: 'ab12cd34:pdf', name: 'pdf-tool', author: { title: { 'zh-TW': '<b>PDF 工具</b>', en: 'PDF tool' }, summary: { en: 'Reads <PDF>' }, by: 'A<i>uthor</i>', source_url: 'javascript:alert(1)', version: '1.2', license: 'MIT', platforms: ['macos', 'windows'], permissions: ['<net>'] },
    measured: { source: { type: 'git', host: 'github.com', repo: 'o/<r>', subdir: 'skills/pdf', sha8: '1a2b3c4d', ref: 'main' }, files: 3, scripts: 1, tree8: '5e6f7a8b', local_changed: true, wants: ['allowed-tools'], invisible: 2, folder_suffix: '-2' } };
  // 標題 / 簡述:使用者語系 → 譯文 → en → 原始名稱;esc
  let h = c.icHead(card, 'pdf-tool', 'old');
  ok(h.startsWith('<span class="ict">&lt;b&gt;PDF 工具&lt;/b&gt;') && /<span class="icfrom">github\.com\/o\/&lt;r&gt;<\/span>/.test(h) && h.includes('<i class="aw">Reads &lt;PDF&gt;</i>') && !/<b>PDF/.test(h), 'reason: ic_head_lang_or_esc ' + h);
  c.lang = 'ja'; ok(c.icHead(card, 'pdf-tool', '').startsWith('<span class="ict">PDF tool'), 'reason: ic_title_no_en_fallback');
  card.i18n = { ja: { title: 'PDF ツール', summary: '<s>読む</s>', by: 'machine' } }; h = c.icHead(card, 'pdf-tool', '');
  ok(/^<span class="ict">PDF ツール<span class="ictag">機器翻譯<\/span>/.test(h) && h.includes('&lt;s&gt;読む&lt;/s&gt;(機器翻譯)'), 'reason: ic_machine_translation_not_marked ' + h);
  card.i18n.ja.by = 'hand'; ok(/手改譯文/.test(c.icHead(card, 'x', '')), 'reason: ic_hand_translation_not_marked');
  c.lang = 'ko'; const bare = { name: 'only-name', author: {} }; ok(c.icHead(bare, 'n', '') === '<span class="ict">only-name</span>' && !/class="aw"/.test(c.icHead(bare, 'n', '')), 'reason: ic_empty_title_or_summary_box');
  ok(c.icHead({ author: { title: { ko: '   ' } } }, 'fallback-n', '') === '<span class="ict">fallback-n</span>', 'reason: ic_blank_title');
  ok(c.icHead(null, '<n>', '<d>') === '&lt;n&gt;<i class="aw">&lt;d&gt;</i>', 'reason: ic_no_card_changed_old_row');
  c.lang = 'zh-TW';
  // 卡片兩塊:作者寫的 / AIB 量到的;javascript: 不做成連結;https 才是
  h = c.icHtml(card);
  ok(/<b>作者寫的<\/b>/.test(h) && /<b>AIB 量到的<\/b>/.test(h) && h.indexOf('作者寫的') < h.indexOf('AIB 量到的'), 'reason: ic_two_blocks_missing');
  ok(!/<a /.test(h) && h.includes('javascript:alert(1)') && !/data-iccopy/.test(h) && h.includes('A&lt;i&gt;uthor&lt;/i&gt;') && h.includes('權限(作者自述)') && h.includes('&lt;net&gt;') && h.includes('macOS · Windows'), 'reason: ic_author_block ' + h);
  card.author.source_url = 'https://x.test/a"b'; ok(!/<a |data-iccopy/.test(c.icHtml(card)) && c.icHtml(card).includes('https://x.test/a&quot;b'), 'reason: ic_copy_with_quote');
  card.author.source_url = 'https://github.com/o/r'; ok(c.icHtml(card).includes('https://github.com/o/r<button type="button" class="k sm2" data-iccopy="https://github.com/o/r">複製</button>') && !/<a /.test(c.icHtml(card)), 'reason: ic_url_not_text_and_copy');
  c.S.icCopied = 'https://github.com/o/r'; ok(/>已複製</.test(c.icHtml(card)), 'reason: ic_copied_word'); c.S.icCopied = '';
  // 小圖示(Andy 09:2x §十一):白名單名稱 ⇒ 自己畫的 inline SVG;其他 ⇒ 字首方塊,底色依種類;作者給的字一律不當 SVG / 屬性
  { const sv = c.icIcon({ kind: 'plugin', icon: 'broom' }, 'skill', 'x');
    ok(/^<span class="icon k-plugin svg" aria-hidden="true"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor"[^>]*><path d="M19 3l-7 7[^"]*"\/><\/svg><\/span>$/.test(sv), 'reason: ic_icon_svg ' + sv);
    ok(c.icIcon({ kind: 'skill', icon: 'thermo' }, 'skill', 'x', true).startsWith('<span class="icon k-skill big svg"'), 'reason: ic_icon_big');
    for (const bad of ['<svg onload=alert(1)>', 'toString', '__proto__', 'constructor', 'https://x.test/i.svg', 'Broom']) { const h2 = c.icIcon({ kind: 'skill', icon: bad, name: 'pdf' }, 'skill', 'pdf'); ok(/class="icon k-skill ici h\d"/.test(h2) && !/<svg/.test(h2) && !h2.includes('onload') && !h2.includes('x.test'), 'reason: ic_icon_not_whitelisted ' + bad + ' ' + h2); }
    ok(/>P<\/span>$/.test(c.icIcon(null, 'skill', 'pdf-tool')) && /class="icon k-theme ici h\d"/.test(c.icIcon(null, 'theme', 'x')) && /class="icon k-skill ici h\d"/.test(c.icIcon(null, 'nope', 'x')), 'reason: ic_icon_initial_kind');
    ok(/>&lt;<\/span>$/.test(c.icIcon(card, 'skill', 'pdf')) && />天<\/span>$/.test(c.icIcon({ kind: 'skill', author: { title: { 'zh-TW': ' 天氣' } } }, 'skill', 'w')) && />😀<\/span>$/.test(c.icIcon(null, 'skill', '😀x')) && />\?<\/span>$/.test(c.icIcon(null, 'skill', '')), 'reason: ic_icon_initial_chars');
    ok(/class="icon k-plugin ici h\d"/.test(c.icIcon({ kind: 'plugin' }, 'skill', 'x')), 'reason: ic_icon_card_kind_first');
    const IC = (ws.match(/const IC_ICONS = \{([^}]*)\}/) || ['', ''])[1].match(/\b[a-z]+: '/g) || []; ok(IC.length === 24 && ['chart', 'broom', 'thermo', 'key', 'book', 'code', 'globe', 'brush', 'shield', 'bolt'].every((k) => IC.includes(k + ": '")), 'reason: ic_icon_list ' + IC.length);
    ok(!/<path d="[^"]*["<>]/.test(ws.match(/const IC_ICONS = [^\n]*/)[0]), 'reason: ic_icon_path_chars'); }
  lateChecks.push((async () => { // 自帶 SVG 圖示(c2f0b bc3dca5891;3e53b r5 M8 / L10 / L11 / N8 / IC15–IC18)
    const c = { S: {}, esc: E, render: () => {}, setTimeout: () => 0, lang: 'zh-TW', askLang: () => 'zh-TW', errText: (e) => 'ERR:' + ((e && e.code) || ''), acts: ALL.slice(), sent: [], act: async (x) => { c.sent.push(x); return null; }, document: { getElementById: () => null } }; // 自己一份,不跟版本清單的非同步測試搶 c
    c.hasAct = (x) => c.acts.includes(x); vm.createContext(c); vm.runInContext(ws.slice(a, b) + '\nthis.icHtml = icHtml; this.icIcon = icIcon; this.icSvgRow = icSvgRow; this.icSvgAsk = icSvgAsk; this.IC_IMG = IC_IMG;', c);
    const B64 = Buffer.from('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 8"><circle cx="4" cy="4" r="3"/></svg>').toString('base64'), SHA = 'a'.repeat(63) + 'b';
    c.IC_IMG.clear(); const hi = c.icIcon({ kind: 'skill', id: 'pdf', icon: 'thermo', icon_data: B64 }, 'skill', 'pdf', true);
    ok(hi === '<span class="icon k-skill big img" aria-hidden="true"><img alt="" data-icimg="skill:pdf" draggable="false"></span>' && c.IC_IMG.get('skill:pdf') === B64 && !hi.includes(B64.slice(0, 12)), 'reason: ic15_own_icon_in_html_or_not_img ' + hi);
    for (const bad of [B64 + '<', 'PHN2Zz4"', 'abc', B64.replace(/=+$/, '') + '=x', 'A'.repeat(48004), '', 42, { a: 1 }]) { c.IC_IMG.clear(); const hb = c.icIcon({ kind: 'skill', icon: 'thermo', icon_data: bad }, 'skill', 'pdf'); ok(/class="icon k-skill svg"/.test(hb) && !/<img/.test(hb) && c.IC_IMG.size === 0, 'reason: ic16_bad_base64_still_shown ' + String(bad).slice(0, 20)); }
    // 未核准:內建圖示 + 一顆鈕;沒有 act 不出鈕;拒絕的寫原因、不給鈕
    const pend = { kind: 'skill', id: 'pdf', icon_svg_pending: { sha256: SHA, sha8: 'aaaaaaaa', bytes: 812 } };
    c.acts = ALL.concat('item_icon_approve'); let hr = c.icSvgRow(pend);
    ok(hr === 'aaaaaaaa · 812 位元組 · 還沒顯示,先用內建圖示<button type="button" class="k sm2" data-icsvg="skill" data-icid="pdf" data-icsha="' + SHA + '">顯示自帶圖示</button>' && !/<img/.test(c.icIcon(pend, 'skill', 'pdf')), 'reason: ic_pending_row ' + hr);
    ok(/<span class="pdk">自帶圖示<\/span><span class="pdv">aaaaaaaa/.test(c.icHtml(pend)), 'reason: ic_pending_not_in_card');
    c.acts = ALL.slice(); ok(!/data-icsvg/.test(c.icSvgRow(pend)), 'reason: ic_pending_button_without_act'); c.acts = ALL.concat('item_icon_approve');
    ok(!/data-icsvg/.test(c.icSvgRow({ kind: 'skill', id: 'pdf', icon_svg_pending: { sha256: 'xyz', bytes: 1 } })) && !/data-icsvg/.test(c.icSvgRow({ kind: 'theme', id: 'pdf', icon_svg_pending: { sha256: SHA } })), 'reason: ic_pending_button_bad_sha_or_kind');
    ok(c.icSvgRow({ kind: 'skill', id: 'x', icon_svg_refused: 'element:script' }) === '不能顯示:圖裡有不准的元素 script' && c.icSvgRow({ kind: 'skill', icon_svg_refused: 'too_big' }) === '不能顯示:圖太大(超過 32 KB)' && c.icSvgRow({ kind: 'skill', icon_svg_refused: '<b>x' }) === '不能顯示:沒過檢查', 'reason: ic_refused_words');
    ok(c.icSvgRow({ kind: 'skill', id: 'x', icon_data: B64 }) === '已顯示(你核准過這張圖)' && c.icSvgRow({ kind: 'skill' }) === '' && !/自帶圖示/.test(c.icHtml({ kind: 'skill', author: {} })), 'reason: ic_approved_or_none_row');
    // 按了才問;202 的 preview 先在頁面用 img 給人看(不在指紋卡);完成後清掉預覽、重讀
    const f0 = c.fingerAct; let during = null, sent = null;
    c.fingerAct = async (t, body, wait) => { sent = [t, JSON.parse(JSON.stringify(body))]; wait('ot', 60, { preview: B64, shown: [] }); during = { prev: c.S.icAsk && c.S.icAsk.prev, img: c.IC_IMG.get('pv:skill:pdf'), row: c.icSvgRow(pend) }; return { done: true }; };
    await c.icSvgAsk('skill', 'pdf', SHA);
    ok(sent && sent[0] === 'item_icon_approve' && JSON.stringify(sent[1]) === JSON.stringify({ kind: 'skill', id: 'pdf', sha256: SHA }), 'reason: ic_approve_body ' + JSON.stringify(sent));
    ok(during && during.prev === true && during.img === B64 && /<img alt="這一項的自帶圖示" data-icimg="pv:skill:pdf" draggable="false">/.test(during.row) && !during.row.includes(B64.slice(0, 12)) && / disabled>顯示自帶圖示</.test(during.row), 'reason: ic_preview_before_finger ' + JSON.stringify(during));
    ok(!c.IC_IMG.has('pv:skill:pdf') && c.S.icAsk.msg === '已核准,換上自帶圖示' && !c.S.icAsk.busy, 'reason: ic_preview_left_after_done');
    ok(c.sent.includes('skill_list'), 'reason: ic_list_not_reread_after_approve ' + JSON.stringify(c.sent));
    c.fingerAct = async (t, body, wait) => { wait('ot', 60, { preview: 'bad<' }); during = c.S.icAsk.prev; return { done: true, nothing: true, reason: 'already' }; };
    await c.icSvgAsk('skill', 'pdf', SHA); ok(during !== true && c.S.icAsk.msg === '這張圖已經核准過,照常顯示', 'reason: ic16_bad_preview_shown_or_already_word');
    for (const [rc, w] of [['icons_full', '核准紀錄太多(超過 1 MB),這次沒存'], ['changed', '圖示檔剛被換過;清單重新讀過了,要的話再按一次'], ['icon_built_in_page_only', '只有這台內建的頁面能核准顯示圖示'], ['icons_link', 'AIB 記核准的地方是捷徑(連結),不收,這次沒存']]) {
      c.fingerAct = async () => { throw Object.assign(new Error('x'), { status: 409, body: { reason: rc } }); }; await c.icSvgAsk('plugin', 'disk-clean', SHA); ok(c.S.icAsk.bad === true && c.S.icAsk.msg === w && c.S.icAsk.key === 'plugin:disk-clean', 'reason: ic_err_word ' + rc + ' ' + c.S.icAsk.msg); }
    sent = null; c.fingerAct = async (t, body) => { sent = body; return { done: true }; };
    await c.icSvgAsk('theme', 'x', SHA); await c.icSvgAsk('skill', '', SHA); await c.icSvgAsk('skill', 'pdf', 'x'); c.acts = ALL.slice(); await c.icSvgAsk('skill', 'pdf', SHA); ok(sent === null, 'reason: ic_approve_sent_without_gate');
    c.acts = ALL.concat('item_icon_approve'); c.S.icAsk = { key: 'skill:pdf', busy: true }; await c.icSvgAsk('skill', 'pdf', SHA); ok(sent === null, 'reason: ic_approve_twice_while_busy'); c.S.icAsk = null;
    c.fingerAct = f0; c.acts = ALL.slice(); c.IC_IMG.clear();
  })());
  { // IC15 / IC17 / IC18 靜態:圖只經 img.src 設;載入不問;沒有 svg 路由 / object / embed
    const lines = ws.split('\n').filter((l) => /icon_data|first\.preview|IC_IMG|icimg/.test(l)), brand = ws.split('\n').filter((l) => /data:image\/svg\+xml/.test(l) && !/^    (codex|copilot|claude|grok): 'data:image\/svg\+xml;base64,[A-Za-z0-9+/=]+',?$/.test(l));
    ok(lines.length >= 6 && lines.every((l) => !/innerHTML|insertAdjacentHTML|outerHTML|document\.write/.test(l)) && brand.length === 1 && ws.includes("if (icImgOk(d)) e.src = 'data:image/svg+xml;base64,' + d;"), 'reason: ic15_icon_data_not_only_img_src');
    ok(!/<object|<embed|<iframe[^>]*svg|\/api\/v1\/[^'"`\s]*svg/i.test(ws), 'reason: ic15_ic18_object_embed_or_svg_route');
    ok((ws.match(/icSvgAsk\(/g) || []).length === 2 && ws.includes("{ const b = x.closest('[data-icsvg]'); if (b) { icSvgAsk(") && (ws.match(/'item_icon_approve'/g) || []).length === 3 && !/act\('item_icon_approve'/.test(ws), 'reason: ic17_icon_ask_not_only_on_click');
    ok(ws.includes('for (const nd of m.addedNodes) { applySty(nd); applyIcImg(nd); }'), 'reason: ic15_img_src_not_applied');
    const ai = ws.slice(ws.indexOf('  function applyIcImg('), ws.indexOf('  new MutationObserver((ms) =>')); const ac = { IC_IMG: new Map([['k1', 'PHN2Zz4=']]), icImgOk: (d) => d === 'PHN2Zz4=' }; vm.createContext(ac); vm.runInContext(ai + '\nthis.f = applyIcImg;', ac);
    const mk = (k) => { const at = { 'data-icimg': k }; return { nodeType: 1, src: '', getAttribute: (n) => at[n], removeAttribute: (n) => { delete at[n]; }, hasAttribute: (n) => n in at, querySelectorAll: () => [] }; };
    const e1 = mk('k1'), e2 = mk('k2'); ac.f(e1); ac.f(e2); ok(e1.src === 'data:image/svg+xml;base64,PHN2Zz4=' && e2.src === '' && !e1.hasAttribute('data-icimg'), 'reason: ic15_apply_img_src');
    const p1 = mk('k1'), kid = mk('k1'); p1.hasAttribute = () => false; p1.querySelectorAll = (q) => (q === 'img[data-icimg]' ? [kid] : []); ac.f(p1); ok(kid.src.endsWith('PHN2Zz4=') && p1.src === '', 'reason: ic15_apply_img_src_children');
    ok(/\.icon\.img img\{width:100%;height:100%;object-fit:contain/.test(fs.readFileSync(path.join(__dirname, '../dist/ws.css'), 'utf8')), 'reason: ic_img_css');
  }
  // 直列 / 宮格:各分頁各自記住,壞了預設直列
  { const LS = {}; c.localStorage = { getItem: (k) => (k in LS ? LS[k] : null), setItem: (k, v) => { LS[k] = String(v); } }; c.S.iv = undefined;
    ok(c.ivGet('skill') === 'list', 'reason: iv_default'); LS['aib.ws.view.ext'] = 'grid'; LS['aib.ws.view.theme'] = '<x>'; c.S.iv = undefined; ok(c.ivGet('ext') === 'grid' && c.ivGet('theme') === 'list', 'reason: iv_stored_or_junk');
    c.ivSet('skill', 'grid'); ok(c.ivGet('skill') === 'grid' && LS['aib.ws.view.skill'] === 'grid' && c.ivGet('ext') === 'grid', 'reason: iv_set');
    c.ivSet('bad', 'grid'); c.ivSet('skill', 'tiles'); ok(!('aib.ws.view.bad' in LS) && c.ivGet('skill') === 'grid', 'reason: iv_set_bad');
    ok(/data-icview="skill:grid" aria-pressed="true"/.test(c.ivHtml('skill')) && /data-icview="skill:list" aria-pressed="false"/.test(c.ivHtml('skill')), 'reason: iv_buttons'); ok((c.ivHtml('skill').match(/<rect /g) || []).length === 4 && /aria-label="宮格"/.test(c.ivHtml('skill')) && /aria-label="直列"/.test(c.ivHtml('skill')), 'reason: iv_grid_button_not_2x2');
    c.localStorage = { getItem: () => { throw new Error('no'); }, setItem: () => { throw new Error('no'); } }; c.S.iv = undefined; ok(c.ivGet('skill') === 'list', 'reason: iv_storage_throws'); c.ivSet('skill', 'grid'); ok(c.ivGet('skill') === 'grid', 'reason: iv_set_when_storage_throws');
    const L0 = [{ name: 'pdf-tool', kind: 'linked', enabled_for: ['claude'], card: Object.assign({}, card, { icon: 'folder' }) }, { name: 'b-two', kind: 'linked', enabled_for: ['claude'], description: '<desc b>' }, { name: 'c-off', kind: 'linked', enabled_for: [] }];
    const keepSk = c.S.sk, keepInfo = c.S.skInfo; c.S.sk = { list: L0 }; c.S.skTab = 'on'; c.S.skInfo = ''; c.S.skv = null;
    let g = c.skillHtml(); ok(/<div class="icgrid c[234]">/.test(g) && (g.match(/class="iccell/g) || []).length === 2 && /data-skcard="pdf-tool"/.test(g) && /icon k-skill big svg/.test(g) && /icon k-skill big ici h\d" aria-hidden="true">B</.test(g) && g.includes('&lt;desc b&gt;') && /data-sktog="b-two" data-skon="0"/.test(g) && !/icdet/.test(g) && /data-icview="skill:grid" aria-pressed="true"/.test(g), 'reason: sk_grid ' + g);
    ok(g.includes('<b class="ict1" title="&lt;b&gt;PDF 工具&lt;/b&gt;">&lt;b&gt;PDF 工具&lt;/b&gt;</b>'), 'reason: sk_grid_title_as_html');
    // ebab8 12:28:標題去 ez2- / aib- 前綴、滑過看全名;第二行 = 說明第一行,沒有才寫種類
    ok(c.icTtl('ez2-aib-ship') === '<b class="ict1" title="ez2-aib-ship">ship</b>' && c.icTtl('aib_case-page') === '<b class="ict1" title="aib_case-page">case-page</b>', 'reason: ic_title_prefix_kept ' + c.icTtl('ez2-aib-ship'));
    ok(c.icTtl('<x>') === '<b class="ict1" title="&lt;x&gt;">&lt;x&gt;</b>' && c.icTtl('ez2-') === '<b class="ict1" title="ez2-">ez2-</b>', 'reason: ic_title_escape_or_empty');
    { const cl = c.icClash(['ez2-foo', 'foo', 'aib-bar', 'baz', 'ez2-Baz']); ok(cl.has('foo') && cl.has('baz') && !cl.has('bar') && c.icTtl('ez2-foo', cl) === '<b class="ict1" title="ez2-foo">ez2-foo</b>' && c.icTtl('aib-bar', cl) === '<b class="ict1" title="aib-bar">bar</b>', 'reason: ic_title_clash_hidden ' + [...cl].join(','));
      const sv = c.S.sk; c.S.sk = Object.assign({}, sv, { list: [{ name: 'ez2-foo', kind: 'linked', enabled_for: ['claude'], description: 'a' }, { name: 'foo', kind: 'linked', enabled_for: ['claude'], description: 'b' }] }); const gc = c.skillHtml(); c.S.sk = sv;
      ok(gc.includes('<b class="ict1" title="ez2-foo">ez2-foo</b>') && gc.includes('<b class="ict1" title="foo">foo</b>'), 'reason: sk_grid_clash_same_title'); }
    { ok(c.icTtl('foo', null, c.icSame(['foo', 'Foo', 'bar']), 'foo-2') === '<b class="ict1" title="foo (foo-2)">foo (foo-2)</b>' && c.icTtl('bar', null, c.icSame(['foo', 'Foo', 'bar']), 'bar-x') === '<b class="ict1" title="bar">bar</b>' && c.icTtl('foo', null, c.icSame(['foo', 'foo']), 'foo') === '<b class="ict1" title="foo">foo</b>' && c.icTtl('<i>', null, c.icSame(['<i>', '<i>']), 'a<b>') === '<b class="ict1" title="&lt;i&gt; (a&lt;b&gt;)">&lt;i&gt; (a&lt;b&gt;)</b>', 'reason: ic_same_title_no_folder');
      const sv = c.S.sk; c.S.sk = Object.assign({}, sv, { list: [{ name: 'pdf-a', kind: 'linked', enabled_for: ['claude'], description: 'a', card: { kind: 'skill', author: { title: { en: 'PDF' } } } }, { name: 'pdf-b', kind: 'linked', enabled_for: ['claude'], description: 'b', card: { kind: 'skill', author: { title: { en: 'PDF' } } } }] }); const gs2 = c.skillHtml(); c.S.sk = sv;
      ok(gs2.includes('>PDF (pdf-a)</b>') && gs2.includes('>PDF (pdf-b)</b>'), 'reason: sk_grid_same_title_no_folder ' + gs2.slice(gs2.indexOf('ict1'), gs2.indexOf('ict1') + 120)); }
    { const sv = c.S.sk; c.S.sk = Object.assign({}, sv, { list: [{ name: 'pdf-git', kind: 'linked', enabled_for: ['claude'], description: '讀 PDF', source: { type: 'git', host: 'github', owner: 'acme', repo: 'pdf' } }, { name: 'pdf-lab', kind: 'linked', enabled_for: ['claude'], description: '讀 PDF', source: { type: 'git', host: 'gitlab', owner: 'o<x>', repo: 'r' } }, { name: 'pdf-local', kind: 'linked', enabled_for: ['claude'], description: '讀 PDF' }] }); const gg = c.skillHtml(); c.S.sk = sv;
      ok(/title="pdf-git">pdf-git<\/b><span class="ics1">github\.com\/acme\/pdf<\/span>/.test(gg) && /title="pdf-lab">pdf-lab<\/b><span class="ics1">gitlab\.com\/o&lt;x&gt;\/r<\/span>/.test(gg) && /title="pdf-local">pdf-local<\/b><span class="ics1">讀 PDF<\/span>/.test(gg), 'reason: sk_grid_git_source_line ' + gg.slice(gg.indexOf('pdf-git') - 40, gg.indexOf('pdf-git') + 160)); }
    ok(c.skgFrom({ host: 'git.example.com', owner: 'o', repo: 'r' }) === 'git.example.com/o/r' && c.skgFrom({ host: 'github.com', owner: 'o', repo: 'r' }) === 'github.com/o/r' && c.skgFrom({ host: 'GitLab.com', owner: 'o', repo: 'r' }) === 'gitlab.com/o/r' && c.skgFrom({ host: 'github', owner: 'o', repo: 'r' }) === 'github.com/o/r' && c.skgFrom({ owner: 'o', repo: 'r' }) === 'github.com/o/r' && c.skgFrom({ host: 'x.com' }) === '', 'reason: skg_from_self_hosted_cut ' + c.skgFrom({ host: 'git.example.com', owner: 'o', repo: 'r' }));
    ok(c.icLine1('\n  第一行說明 \n第二行') === '第一行說明' && c.icLine1('') === '' && c.icLine1(undefined) === '', 'reason: ic_line1');
    { const sv = c.S.sk; c.S.sk = Object.assign({}, sv, { list: [{ name: 'ez2-zz-one', kind: 'linked', enabled_for: ['claude'], description: '' }, { name: 'zz-two', kind: 'linked', enabled_for: ['claude'], description: '讀 PDF 的工具\n第二行不出' }] }); const gg = c.skillHtml(); c.S.sk = sv;
      ok(/<b class="ict1" title="ez2-zz-one">zz-one<\/b><span class="ics1">技能<\/span>/.test(gg) && /<b class="ict1" title="zz-two">zz-two<\/b><span class="ics1">讀 PDF 的工具<\/span>/.test(gg) && !gg.includes('第二行不出'), 'reason: sk_grid_second_line ' + gg.slice(gg.indexOf('zz-one') - 80, gg.indexOf('zz-one') + 200)); }
    c.S.skInfo = 'b-two'; g = c.skillHtml(); ok(/<div class="iccell on">[^]*?<\/div><div class="icdet" role="region" aria-label="詳情"><div class="hrow api skrow">/.test(g) && g.indexOf('class="icdet"') > g.indexOf('data-skcard="b-two"') && g.indexOf('class="icdet"') < g.lastIndexOf('</div>') && (g.match(/class="icdet"/g) || []).length === 1 && g.indexOf('class="icdet"') < g.indexOf('data-skcard="pdf-tool"') === false, 'reason: sk_grid_detail ' + g.slice(g.indexOf('icgrid')));
    { c.S.skInfo = 'pdf-tool'; const g2 = c.skillHtml(); ok(g2.indexOf('class="icdet"') > g2.indexOf('data-skcard="pdf-tool"') && g2.indexOf('class="icdet"') < g2.indexOf('data-skcard="b-two"'), 'reason: sk_grid_detail_not_after_its_card'); c.S.skInfo = 'b-two'; }
    ok(/\.icgrid\{display:grid;grid-auto-flow:row dense;/.test(fs.readFileSync(path.join(__dirname, '../dist/ws.css'), 'utf8')) && /\.icdet\{grid-column:1\/-1;/.test(fs.readFileSync(path.join(__dirname, '../dist/ws.css'), 'utf8')), 'reason: sk_grid_detail_css');
    c.acts = c.acts.filter((x) => x !== 'skill_toggle'); ok(!/data-sktog/.test(c.skillHtml().split('icdet')[0]), 'reason: sk_grid_toggle_without_act'); c.acts = ALL.slice();
    c.S.skInfo = ''; c.ivSet('skill', 'list'); g = c.skillHtml(); ok(!/icgrid/.test(g) && /<span class="hd hg"><\/span><span class="icon k-skill svg"[^]*?<\/span><span class="hn">/.test(g), 'reason: sk_list_icon ' + g.slice(0, 400));
    { // Andy 11-28 11:51:宮格 2 / 3 / 4 欄 + 分頁(ebab8 派工)
      const LS2 = {}; c.localStorage = { getItem: (k) => (k in LS2 ? LS2[k] : null), setItem: (k, v) => { LS2[k] = String(v); } }; c.S.iv = undefined; c.S.ivc = undefined; c.S.pg = undefined;
      c.ivSet('skill', 'grid'); ok(c.ivColsSaved('skill') === 3 && /data-iccols="skill:3" aria-pressed="true"/.test(c.ivHtml('skill')) && (c.ivHtml('skill').match(/data-iccols="skill:/g) || []).length === 3, 'reason: iv_cols_default_or_buttons');
      c.ivSet('skill', 'list'); ok(!/data-iccols/.test(c.ivHtml('skill')), 'reason: iv_cols_in_list'); c.ivSet('skill', 'grid');
      c.ivColsSet('skill', 4); c.ivColsSet('skill', 5); c.ivColsSet('nope', 2); ok(c.ivColsSaved('skill') === 4 && LS2['aib.ws.cols.skill'] === '4' && !('aib.ws.cols.nope' in LS2) && c.ivColsSaved('ext') === 3, 'reason: iv_cols_set_per_tab');
      // f163c N1:存的欄數不是 2 / 3 / 4(被改壞、舊版)⇒ 退回 3
      { const ivc0 = c.S.ivc; for (const bad of ['7', '0', '1', 'x', '3.5']) { LS2['aib.ws.cols.theme'] = bad; c.S.ivc = {}; ok(c.ivColsSaved('theme') === 3, 'reason: iv_cols_saved_bad_kept ' + bad); } LS2['aib.ws.cols.theme'] = '2'; c.S.ivc = {}; ok(c.ivColsSaved('theme') === 2, 'reason: iv_cols_saved_good_lost'); delete LS2['aib.ws.cols.theme']; c.S.ivc = ivc0; }
      // ebab8 11:59:AI登入 也要宮格 + 2/3/4 + 分頁,各自記;Andy 11-28 17:23:主機頁只留清單(ivSet('host') 不記)
      c.ivSet('host', 'grid'); c.ivSet('login', 'grid'); c.ivColsSet('login', 4); ok(!('aib.ws.view.host' in LS2) && LS2['aib.ws.view.login'] === 'grid' && LS2['aib.ws.cols.login'] === '4' && c.ivColsSaved('skill') === 4 && /data-iccols="login:4" aria-pressed="true"/.test(c.ivHtml('login')), 'reason: iv_host_login_not_tabs');
      const many = Array.from({ length: 40 }, (_, i) => ({ name: 's' + i, kind: 'linked', enabled_for: ['claude'] }));
      let g = c.ivPage('skill', many, 'on'); ok(g.items.length === 16 && g.items[0].name === 's0' && g.nav.includes('第 1 / 3 頁') && /data-icpg="skill:-1" disabled/.test(g.nav) && /data-icpg="skill:1">下一頁 ›/.test(g.nav), 'reason: iv_page_first ' + g.nav);
      c.ivGo('skill', 2); g = c.ivPage('skill', many, 'on'); ok(g.items.length === 8 && g.items[0].name === 's32' && g.nav.includes('第 3 / 3 頁') && /data-icpg="skill:3" disabled/.test(g.nav), 'reason: iv_page_last');
      c.ivGo('skill', 1); c.ivColsSet('skill', 2); g = c.ivPage('skill', many, 'on'); ok(g.items[0].name === 's16' && g.nav.includes('第 3 / 5 頁'), 'reason: iv_cols_change_keeps_first ' + g.items[0].name);
      g = c.ivPage('skill', many, 'off'); ok(g.items[0].name === 's0' && g.nav.includes('第 1 / 5 頁'), 'reason: iv_filter_change_not_first_page');
      c.ivSet('skill', 'list'); c.ivPage('skill', many, 'off'); c.ivGo('skill', 1); g = c.ivPage('skill', many, 'off'); ok(g.items.length === 20 && g.items[0].name === 's20' && g.nav.includes('第 2 / 2 頁'), 'reason: iv_list_20_per_page');
      g = c.ivPage('skill', many.slice(0, 5), 'off'); ok(g.items.length === 5 && g.nav === '', 'reason: iv_page_one_page_has_nav');
      c.ivSet('skill', 'grid'); c.ivColsSet('skill', 3); c.S.pg = undefined; c.S.sk = { list: many }; g = c.skillHtml(); ok(/<div class="icgrid c3">/.test(g) && (g.match(/class="iccell/g) || []).length === 12 && g.includes('第 1 / 4 頁'), 'reason: sk_grid_paged');
      c.matchMedia = () => ({ matches: true }); g = c.skillHtml(); ok(/<div class="icgrid c2">/.test(g) && (g.match(/class="iccell/g) || []).length === 8, 'reason: iv_narrow_two_cols'); c.matchMedia = undefined;
      c.S.iv = undefined; c.S.ivc = undefined; c.S.pg = undefined;
    }
    { // ebab8 11:52(b)(c):字首去掉 ez2- / aib- 前綴、底色依名稱變化;沒開關的卡寫狀態
      const ini = (n) => (/>([^<]*)<\/span>$/.exec(c.icIcon(null, 'skill', n)) || [])[1], hue = (n) => (/ ici (h\d)"/.exec(c.icIcon(null, 'skill', n)) || [])[1];
      ok(ini('ez2-cloudflare-scoped-token') === 'C' && ini('aib-handoff') === 'H' && ini('AIB2 tools') === 'T' && ini('ez2') === 'E' && ini('pdf-tool') === 'P', 'reason: ic_initial_prefix ' + [ini('ez2-cloudflare-scoped-token'), ini('aib-handoff'), ini('ez2')]);
      const hs = new Set(['ez2-aib-ship', 'ez2-case-page', 'ez2-handoff', 'ez2-persona', 'ez2-release', 'ez2-seo-wp', 'ez2-speed-100', 'ez2-page-design'].map(hue)); ok(hs.size >= 3 && [...hs].every((h) => /^h[0-5]$/.test(h)) && hue('ez2-release') === hue('ez2-release'), 'reason: ic_initial_one_color ' + [...hs]);
      const css = fs.readFileSync(path.join(__dirname, '../dist/ws.css'), 'utf8'); ok(['skill', 'plugin', 'theme'].every((k) => [1, 2, 3, 4, 5].every((h) => css.includes('.icon.k-' + k + '.ici.h' + h + '{background:'))), 'reason: ic_hue_css'); ok([2, 3, 4].every((n) => css.includes('.icgrid.c' + n + '{grid-template-columns:repeat(' + n + ',minmax(0,1fr))}')) && /@media \(max-width:600px\)\{\.icgrid\.c3,\.icgrid\.c4\{grid-template-columns:repeat\(2,minmax\(0,1fr\)\)\}\}/.test(css), 'reason: iv_cols_css');
      c.S.sk = { list: [{ name: 'ez2-cloudflare-scoped-token', kind: 'local', enabled_for: ['claude'] }, { name: 'odd', kind: 'other', enabled_for: ['claude'] }] }; c.S.pg = undefined; c.S.skTab = 'on'; c.ivSet('skill', 'grid'); const gs = c.skillHtml();
      ok(gs.includes('<span class="hv" title="這個技能在共用倉外只有一份本機副本(不是 AIB 建的連結),這頁不開關它">只有本機副本</span>') && gs.includes('>這頁不動它</span>') && !/data-sktog/.test(gs), 'reason: sk_grid_card_without_switch_blank');
    }
    { // ebab8 11:52(a):指紋沒過寫白話、幾秒後自己消失
      ok(ws.includes("if (/^finger_(denied|expired|timeout)$/.test(String(e.code || e.reason || ''))) return (typeof fpSay === 'function' ? fpSay : (t) => t)('指紋沒通過或取消了,什麼都沒改');") && ws.indexOf("if (/^finger_(denied|expired|timeout)$/") < ws.indexOf("    return '沒送出:' + (e.code || e.message || e.status);"), 'reason: finger_denied_raw_code');
      const st0 = c.setTimeout, q = []; c.setTimeout = (f, ms) => { q.push([f, ms]); return 1; }; c.S.sk = { list: [], msg: '指紋沒通過或取消了,什麼都沒改' }; c.skillHtml(); c.skillHtml();
      ok(q.length === 1 && q[0][1] >= 3000 && q[0][1] <= 10000, 'reason: finger_msg_no_timer'); q[0][0](); ok(c.S.sk.msg === '', 'reason: finger_msg_stays');
      c.S.sk = { list: [], msg: '別的訊息' }; q.length = 0; c.skillHtml(); ok(q.length === 0, 'reason: other_msg_cleared'); c.setTimeout = st0;
      ok(ws.includes("{ const b = x.closest('[data-iccols]'); if (b) { const m = /^(\\w+):([234])$/.exec(b.dataset.iccols); if (m) ivColsSet(m[1], Number(m[2])); return; } }") && ws.includes("{ const b = x.closest('[data-icpg]'); if (b) { const m = /^(\\w+):(\\d+)$/.exec(b.dataset.icpg); if (m && !b.disabled) ivGo(m[1], Number(m[2])); return; } }"), 'reason: iv_cols_page_wiring');
      ok(!/hgrid|hcards|ivPage\('host'|ivGridCls\('host'\)|ivHtml\('host'\)/.test(ws) && ws.includes("<b>本機狀態</b>${fBlkCtrl('sys')}") && ws.includes("const IV_TABS = ['ext', 'theme', 'skill', 'login'];") && ws.includes("let h = `<div class=\"hrow main\"${myVer ? ` title=\"版本 ${esc(myVer)}\"` : ''}>") && ws.includes("const tip = [typeof x.version === 'string' && x.version ? '版本 ' + x.version : '',") && ws.includes("LC_MAKER = { claude: 'Anthropic', codex: 'OpenAI', copilot: 'GitHub', grok: 'xAI', agy: 'Google' };"), 'reason: host_grid_wiring');
      { // Andy 17:23:溫度點跟等級一致(ok 綠 / warn·hot 橘 / crit 紅 / 讀不到灰),等級字翻白話
        const src = ws.slice(ws.indexOf('  function hostHtml() {'), ws.indexOf('\n  }\n', ws.indexOf('  function hostHtml() {')) + 4);
        const lv = (l) => { const c = vm.createContext({ S: { thermal: { guard: { last: { level: l } } }, metrics: { thermal: { last: { avg: 55.4, max: 56 } } }, sessions: [], hosts: [] }, esc: (x) => String(x), hasAct: () => false, plgOn: () => false, optHtml: () => '', fBlkCtrl: () => '', seatName: (x) => x.name, seatById: () => null, setTimeout: () => 0, plgLoad: () => 0, testHostHtml: () => '', fOrder: () => ['sys'], fFold: () => false, F_BLK_NAME: {} }); vm.runInContext(src + '\nthis.H = hostHtml;', c); return c.H(); };
        const ok1 = lv('ok'), cr = lv('crit'), hot = lv('hot'), un = lv('unknown');
        const ld = (H) => { const c = vm.createContext({ S: { host: H, thermal: null, metrics: null, sessions: [], hosts: [] }, esc: (x) => String(x).replace(/&/g, '&amp;').replace(/</g, '&lt;'), hasAct: () => false, plgOn: () => false, optHtml: () => '', fBlkCtrl: () => '', seatName: (x) => x.name, seatById: () => null, setTimeout: () => 0, plgLoad: () => 0, testHostHtml: () => '', fOrder: () => ['sys'], fFold: () => false, F_BLK_NAME: {} }); vm.runInContext(src + '\nthis.H = hostHtml;', c); return c.H(); };
        const l1 = ld({ load: { busy_cores: 9.4, cores: 10, top: [{ name: 'rustc', pct: 85.2 }, { name: 'node', pct: 40 }] } }), l2 = ld({ load: null }), l3 = ld({}), l4 = ld({ load: { busy_cores: 2, cores: 8, top: [{ name: '<img src=x>', pct: 12 }] } }), l5 = ld({ load: { cores: 'x', top: [] } }); let l6 = 'threw'; try { l6 = ld('oops'); } catch (_) { /* 字串 host 不該拋 */ }
        ok(!l2.includes('占整台') && l1.includes('<div class="hrow" title="85% 是占整台 CPU"><span class="hd"></span><span class="hn">CPU 負載</span><span class="hv">10 核中 9 核在忙 · 最吃 rustc 85%</span>') && l2.includes('<span class="hn">CPU 負載</span><span class="hv">量測中</span>') && !l3.includes('CPU 負載') && l4.includes('最吃 &lt;img src=x> 12%') && !l4.includes('<img') && l5.includes('<span class="hv">讀不到</span>') && l6 !== 'threw' && !l6.includes('CPU 負載'), 'reason: host_cpu_load_row ' + l1.slice(0, 400));
        ok(/<span class="hd hg" title="溫度正常"><\/span><span class="hn">溫度<\/span>/.test(ok1) && ok1.includes('溫度正常') && !ok1.includes('溫度等級 ok') && /<span class="hd hr"[^>]*><\/span><span class="hn">溫度/.test(cr) && cr.includes('溫度過熱') && /<span class="hd hq"[^>]*><\/span><span class="hn">溫度/.test(hot) && /<span class="hd " title="溫度讀不到"><\/span><span class="hn">溫度/.test(un), 'reason: host_temp_dot_level ' + ok1.slice(0, 300));
      }
      ok(ws.includes("const pg = grid && typeof ivPage === 'function' ? ivPage('login', cards, 'all') : { items: cards, nav: '' };") && ws.includes("<div class=\"acwrap${grid ? ' acg acgg ' + ivGridCls('login') : ''}\">${pg.items.join('')}</div>${grid ? acgDetail : ''}${pg.nav}") && ws.includes("        return `<button type=\"button\" class=\"acgt ${gst}${on ? ' on' : ''}\" data-acgt=") && ws.includes("<div class=\"thh\"><b>AI 登入</b>${ivHtml('login')}</div>"), 'reason: login_grid_wiring');
      ok(ws.includes("ivPage('theme', S.themeCards, sub)") && ws.includes("const extra = sub === 'on' ? themeCardsHtml(tpg.items, grid) + tpg.nav : '';"), 'reason: theme_cards_not_paged');
      ok(ws.includes("${icIcon(iconFor(card, nm), 'plugin', nm, true)}${typeof icTtl === 'function' ? icTtl(ttl, clash, same, nm) : `<b class=\"ict1\">${esc(ttl)}</b>`}") && ws.includes("icLine1((card && typeof icPick === 'function' ? icPick(card, 'summary').text : '') || plgSum(p)) || '外掛'") && ws.includes("${ico}${typeof icTtl === 'function' ? icTtl(ttl, clash, same, id) : `<b class=\"ict1\">${esc(ttl)}</b>`}") && ws.includes("sm = typeof icLine1 === 'function' ? icLine1(sm0) || '佈景' : sm0;"), 'reason: plg_theme_grid_title_line');
      ok(ws.includes("const pg = typeof ivPage === 'function' ? ivPage('ext', list, mode || 'all') : { items: list, nav: '' };\n      const allT = list.map((p) => {") && ws.includes("      const cells = pg.items.map((p) => {") && ws.includes("for (const p of pg.items) h += plgRow(p);\n      h += pg.nav;") && ws.includes("<div class=\"${typeof ivGridCls === 'function' ? ivGridCls('ext') : 'icgrid'}\">${cells}</div>"), 'reason: plg_not_paged');
    }
    c.S.sk = keepSk; c.S.skInfo = keepInfo; c.S.iv = undefined; c.S.ivc = undefined; c.S.pg = undefined; c.localStorage = undefined; }
  { const k0 = card.author.permissions; card.author.permissions = [{ word: 'files.read', known: true }, { word: 'x.y', known: false }, 'plain']; const hp = c.icHtml(card); ok(hp.includes('files.read、未知(x.y)、plain'), 'reason: ic_perm_objects ' + hp); card.author.permissions = k0; }
  { card.refused = 'front_matter_key:allowed-tools'; ok(/不能啟用<\/span><span class="pdv">開頭有不准的設定 allowed-tools/.test(c.icHtml(card)), 'reason: ic_refused_block'); card.refused = 'invisible'; ok(/看不見的控制字元/.test(c.icHtml(card)), 'reason: ic_refused_words'); delete card.refused; }
  ok(h.includes('github.com/o/&lt;r&gt; · 子資料夾 skills/pdf · main → 1a2b3c4d') && h.includes('3 個(含腳本 1 個,AIB 不執行)') && h.includes('5e6f7a8b') && /本機改過/.test(h) && h.includes('allowed-tools') && /隱形字元/.test(h) && h.includes('尾碼 -2'), 'reason: ic_measured_block ' + h);
  ok(/作者沒寫/.test(c.icHtml({ name: 'n' })) && c.icHtml(null) === '', 'reason: ic_empty_card');
  // Skill 列接卡:標題換成卡上的、詳情鈕、版本鈕看 act
  c.S.sk = { list: [{ name: 'pdf-tool', kind: 'linked', enabled_for: ['claude'], description: 'd', card }, { name: 'old', kind: 'linked', enabled_for: ['claude'], description: 'plain' }], state: 'ok' };
  h = c.skillHtml();
  ok(h.includes('<span class="hn"><span class="ict">&lt;b&gt;PDF 工具') && h.includes('<span class="hn">old<i class="aw">plain</i></span>') && /data-skinfo="pdf-tool"/.test(h) && !/data-skinfo="old"/.test(h), 'reason: ic_skill_row ' + h);
  ok(/data-skver="pdf-tool"/.test(h) && /data-skver="old"/.test(h), 'reason: skv_button_missing');
  { c.S.sk.list.push({ name: 'bad', kind: 'linked', enabled_for: [], refused: 'description_too_long' }); c.S.skTab = 'off'; const hb = c.skillHtml(); c.S.skTab = 'on'; c.S.sk.list.pop();
    ok(/data-sktog="bad" data-skon="1" disabled title="說明超過 1024 字/.test(hb) && /⚠️ 不能啟用:說明超過 1024 字/.test(hb), 'reason: refused_skill_can_enable ' + hb); }
  c.acts = ALL.filter((t) => t !== 'skill_versions'); ok(!/data-skver/.test(c.skillHtml()), 'reason: skv_button_without_act'); c.acts = ALL.slice();
  c.S.skInfo = 'pdf-tool'; ok(/<div class="skinfo"><div class="icard">/.test(c.skillHtml()), 'reason: ic_info_not_opened'); c.S.skInfo = '';
  lateChecks.push((async () => {
  // 版本清單
  const T0 = Date.UTC(2026, 10, 28, 1, 5) / 1000; const lt = (t) => { const d = new Date(t * 1000), p = (n) => String(n).padStart(2, '0'); return `${d.getFullYear()}/${p(d.getMonth() + 1)}/${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`; }; // 顯示用這台的時區(3e53b r3)
  const vers = (k) => Array.from({ length: k }, (_, i) => ({ v: k - i, author_version: i === 0 ? '1.2' : null, at: T0 - i * 3600, source: i === 1 ? { type: 'git', sha8: 'aaaa1111' } : i === 2 ? { type: 'revert', from_v: 3 } : { type: 'paste' }, hash8: 'h' + (k - i), add: 3, del: 1, current: i === 0 }));
  c.reply.skill_versions = { max: 10, versions: vers(4).concat([{ v: 'x' }, null]) };
  await c.skvLoad('pdf-tool'); ok(calls.at(-1)[0] === 'skill_versions' && calls.at(-1)[1].name === 'pdf-tool' && c.S.skv.list.length === 4, 'reason: skv_load');
  h = c.skvHtml('pdf-tool'); const lt0 = lt(T0); // 預期值在動 TZ 之前算好:Windows 上 delete TZ 之後時區回不到系統時區(andywin n=61h)
  { const tz0 = process.env.TZ; process.env.TZ = 'Asia/Taipei'; const hT = c.skvHtml('pdf-tool'); process.env.TZ = 'UTC'; const hU = c.skvHtml('pdf-tool'); if (tz0 === undefined) delete process.env.TZ; else process.env.TZ = tz0;
    ok(hT.includes('>2026/11/28 09:05 · 自己貼上') && hU.includes('>2026/11/28 01:05 · 自己貼上'), 'reason: skv_time_not_local_zone'); }
  ok(h.includes('4 / 10 版') && !/會刪掉/.test(h) && h.includes('<span class="skvv">v4 · 1.2 · 現用</span><span class="hv">' + lt0 + ' · 自己貼上 · +3 −1 · h4</span>'), 'reason: skv_row_words ' + h);
  ok(h.includes('git aaaa1111') && h.includes('回退自 v3') && !/data-skvback="4"/.test(h) && !/data-skvdel="4"/.test(h) && /data-skvback="3"/.test(h) && /data-skvdel="3"/.test(h) && /data-skvsee="4"/.test(h) && /data-skvdiff="3"/.test(h) && !/data-skvdiff="4"/.test(h), 'reason: skv_current_buttons ' + h);
  c.acts = ALL.filter((t) => t !== 'skill_version_revert' && t !== 'skill_version_delete' && t !== 'skill_version_read'); h = c.skvHtml('pdf-tool'); ok(!/data-skvback|data-skvdel|data-skvsee/.test(h), 'reason: skv_buttons_without_act'); c.acts = ALL.slice();
  ok(c.skvHtml('other') === '', 'reason: skv_other_skill_list');
  c.reply.skill_versions = { max: 10, versions: vers(10) }; await c.skvLoad('pdf-tool'); h = c.skvHtml('pdf-tool');
  ok(h.includes('10 / 10 版;再存、更新或回退一次,最舊的 v1 會刪掉,不能救回'), 'reason: skv_ten_not_warned ' + h);
  { const keep = c.S.skv; c.S.skv = Object.assign({}, keep, { dropNext: 3 }); ok(/最舊的 v3 會刪掉/.test(c.skvHtml('pdf-tool')), 'reason: skv_drop_next_ignored');
    c.S.skv = Object.assign({}, keep, { list: keep.list.map((x) => Object.assign({}, x, { last_confirmed: x.v === 1 })) }); const hd = c.skvHtml('pdf-tool');
    ok(/最舊的 v2 會刪掉/.test(hd) && hd.includes('v1 · 最後確認版') && !hd.includes('草稿'), 'reason: skv_last_confirmed ' + hd); c.S.skv = keep; }
  { const keep = c.S.skv; c.S.skv = Object.assign({}, keep, { list: vers(10).map((x) => Object.assign({}, x, { confirmed: x.v === 1 || x.v === 3 })) }); const hc = c.skvHtml('pdf-tool');
    ok(hc.includes('v3 · 最後確認版') && !hc.includes('v1 · 最後確認版') && /最舊的 v1 會刪掉/.test(hc), 'reason: skv_confirmed_max ' + hc);
    c.S.skv = Object.assign({}, keep, { list: vers(10).map((x) => Object.assign({}, x, { confirmed: x.v === 1 })) }); ok(/最舊的 v2 會刪掉/.test(c.skvHtml('pdf-tool')), 'reason: skv_drop_last_confirmed');
    c.S.skv = Object.assign({}, keep, { external: true }); ok(/被這頁以外的地方改過/.test(c.skvHtml('pdf-tool')), 'reason: skv_external_not_said'); c.S.skv = keep; }
  for (const [rc, w] of [['current', '已經是現用版'], ['version_changed', '檔案被改過'], ['changed', '另一頁剛回退']]) { c.fail = Object.assign(new Error('x'), { body: { reason: rc } }); c.failOn = 'finger'; await c.skvWrite('skill_version_revert', 'pdf-tool', 3, 'x'); ok(c.S.sk.msg.includes(w), 'reason: skv_err_words ' + rc + ' ' + c.S.sk.msg); for (let i = 0; i < 5; i++) await new Promise((r) => setImmediate(r)); }
  c.fail = null;
  for (const [rc, w] of [['versions_full', '總容量滿了'], ['version_missing', '檔案不見了'], ['versions_link', '捷徑 / 連結'], ['versions_index', '清單檔壞了']]) ok(c.skErr({ body: { reason: rc } }).includes(w), 'reason: sk_versions_err_words ' + rc);
  ok(/卡片欄位/.test(c.icHtml(Object.assign({}, card, { refused: 'card' }))) && /讀不到內文/.test(c.icHtml(Object.assign({}, card, { refused: 'no_text' }))), 'reason: ic_refused_card_no_text');
  // 刪版:頁面內再按一次;回退 / 刪版走驗證,卡上帶從哪版到哪版 + 雜湊
  { const keep = c.S.skv.list; c.S.skv.list = vers(10).map((x) => Object.assign({}, x, { current: x.v === 1 })); ok(/最舊的 v2 會刪掉/.test(c.skvHtml('pdf-tool')), 'reason: skv_drop_would_be_current'); c.S.skv.list = keep; }
  c.S.skv.del = 3; h = c.skvHtml('pdf-tool'); ok(/刪掉 v3\?不能救回/.test(h) && /data-skvdelok="3"/.test(h), 'reason: skv_delete_two_step');
  c.fres = { done: true, dropped_v: 1 };
  await c.skvWrite('skill_version_revert', 'pdf-tool', 3, '已回退到 v3');
  let f = calls.find((x) => x[0] === 'finger:skill_version_revert');
  ok(f && f[1].name === 'pdf-tool' && f[1].v === 3 && f[2].from === 10 && f[2].hash8 === 'h3' && f[2].drop === 1 && /最舊的 v1 已刪掉/.test(c.S.sk.msg) && c.S.skvPend === null, 'reason: skv_revert ' + JSON.stringify(f) + c.S.sk.msg);
  c.fres = null; c.reply.skill_versions = { max: 10, versions: vers(4) }; await c.skvLoad('pdf-tool');
  await c.skvWrite('skill_version_delete', 'pdf-tool', 2, '已刪掉 v2'); f = calls.filter((x) => x[0] === 'finger:skill_version_delete').at(-1);
  ok(f && f[1].v === 2 && f[2].drop === 0 && f[2].hash8 === 'h2', 'reason: skv_delete ' + JSON.stringify(f));
  for (let i = 0; i < 5; i++) await new Promise((r) => setImmediate(r));
  ok(Array.isArray(c.S.skv.list) && c.S.skv.list.length === 4, 'reason: skv_reload_after_write');
  const n0 = calls.length; await c.skvWrite('skill_version_delete', 'pdf-tool', 99, 'x'); ok(calls.length === n0, 'reason: skv_write_unknown_version');
  c.fail = Object.assign(new Error('x'), { body: { reason: 'current_kept' } }); c.failOn = 'finger'; await c.skvWrite('skill_version_delete', 'pdf-tool', 3, 'x'); ok(c.S.sk.msg === '現用版不能刪,先回退到別版', 'reason: skv_err_words ' + c.S.sk.msg); c.fail = null;
  // 看內容 / 比對:純文字、隱形字元標出來、差異 + / −
  c.reply.skill_version_read = (q) => ({ v: q.v, text: q.v === 4 ? 'a\nb\nnew<x>' : 'a‮b\nb\nold' });
  for (let i = 0; i < 5; i++) await new Promise((r) => setImmediate(r)); // 寫完會自己重讀版本清單,等它讀完
  await c.skvSee('pdf-tool', 2, false); h = c.skvHtml('pdf-tool');
  ok(h.includes('<pre class="skvpre">a<mark class="skinv">[U+202E]</mark>b\nb\nold</pre>') && /v2 的內容/.test(h), 'reason: skv_view ' + h);
  await c.skvSee('pdf-tool', 2, true); h = c.skvHtml('pdf-tool');
  ok(h.includes('<span class="skdd">- a<mark class="skinv">[U+202E]</mark>b</span>') && h.includes('<span class="skda">+ new&lt;x&gt;</span>') && !h.includes('<span class="skd">b') && /v2 → 現用 v4/.test(h), 'reason: skv_diff ' + h);
  ok(JSON.stringify(c.skvDiff('x\ny', 'x\ny')) === '[]' && /太長/.test(c.skvDiff('a\n'.repeat(3000), 'b\n'.repeat(3000))[0][1]), 'reason: skv_diff_edges');
  { // f163c e1927 N1:查新版 / 比對帶前後 2 行沒改的,中間省略寫行數;不帶 ctx 照舊只列改動
    const A = ['a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l'].join('\n'), B = ['a', 'b', 'c', 'd', 'E', 'f', 'g', 'h', 'i', 'j', 'k', 'L'].join('\n');
    const d2 = c.skvDiff(A, B, 2).map(([k, t]) => k + t).join('|');
    ok(d2 === '…2 行沒改| c| d|-e|+E| f| g|…2 行沒改| j| k|-l|+L', 'reason: skv_diff_no_context ' + d2);
    ok(c.skvDiff(A, B).map(([k, t]) => k + t).join('|') === '-e|+E|-l|+L' && JSON.stringify(c.skvDiff('x\ny', 'x\ny', 2)) === '[]', 'reason: skv_diff_old_shape_changed');
    { const d3 = c.skvDiff(['a', 'X', 'b', 'c', 'd', 'e', 'f'].join('\n'), ['a', 'Y', 'b', 'c', 'd', 'e', 'f'].join('\n'), 2).map(([k, t]) => k + t).join('|'); ok(d3 === ' a|-X|+Y| b| c|…3 行沒改', 'reason: skv_diff_tail_not_marked ' + d3); }
    ok(!/還有 ' \+ \([A-Za-z]+\.length - 400\) \+ ' 行差異/.test(ws) && (ws.match(/行沒顯示'/g) || []).length === 2, 'reason: skv_more_rows_word');
    ok(ws.includes("const D = skvDiff(r.text, c.text, 2), rows") && ws.includes("const md = skvDiff(String(R.skill_md_old || ''), String(R.skill_md_new || ''), 2), mdh") && (ws.match(/k === '…' \? ' gap' : ''/g) || []).length === 2, 'reason: skv_diff_context_not_wired');
    ok(c.icTtl('PDF', null, c.icSame(['PDF', 'pdf']), 'pdf') === '<b class="ict1" title="PDF">PDF</b>', 'reason: ic_same_title_case_folder'); }
  // 從 git 讀入:沒 act 不掛;網址檢查;預覽純文字;加入走驗證只帶 preview_id
  const box = { innerHTML: '' }, form = { insertAdjacentHTML: (w, x) => { form.ins = x; } }, dlg = { dataset: {}, open: true, close() { dlg.open = false; }, addEventListener(k, fn) { dlg.l = fn; }, querySelector: (s) => (s === '.skform' ? form : s === '[data-skgbox]' ? box : /data-skgf="url"/.test(s) ? dlg.u : /data-skgf="sub"/.test(s) ? dlg.s : null), u: { value: '' }, s: { value: '' } };
  c.dlg = dlg; c.acts = ALL.filter((t) => t !== 'skill_git_preview'); c.skgMount(dlg); ok(!form.ins && !dlg.l, 'reason: skg_shown_without_act');
  c.acts = ALL.slice(); c.skgMount(dlg); ok(form.ins === '<div data-skgbox></div>' && /從 git 讀入/.test(box.innerHTML) && /data-skggo/.test(box.innerHTML) && typeof dlg.l === 'function', 'reason: skg_not_mounted');
  dlg.u.value = 'http://github.com/o/r'; const n1 = calls.length; await c.skgGo(); ok(calls.length === n1 && /https:\/\//.test(box.innerHTML), 'reason: skg_http_sent');
  dlg.u.value = 'https://github.com/o/r'; dlg.s.value = 'a/../b'; await c.skgGo(); ok(calls.length === n1 && /不能有 \.\./.test(box.innerHTML), 'reason: skg_dotdot_sent');
  c.reply.skill_git_preview = { preview_id: 'pv_1', card, files: [{ path: 'SKILL.md', lines: 20 }, { path: 'scripts/<run>.sh', lines: 4, script: true }], skipped: [{ path: 'evil', why: 'link' }, { path: 'z', why: 'weird' }], skill_md: '---\nname: x\n---\n<script>alert(1)</script>​' };
  dlg.s.value = '/skills/pdf/'; await c.skgGo();
  ok(calls.at(-1)[0] === 'skill_git_preview' && calls.at(-1)[1].url === 'https://github.com/o/r' && calls.at(-1)[1].subdir === 'skills/pdf', 'reason: skg_preview_request ' + JSON.stringify(calls.at(-1)));
  h = box.innerHTML;
  ok(h.includes('scripts/&lt;run&gt;.sh<span class="hv">4 行 · 腳本(不執行)') && h.includes('evil<span class="hv">略過:連結檔') && h.includes('略過:不安全') && h.includes('&lt;script&gt;alert(1)&lt;/script&gt;<mark class="skinv">[U+200B]</mark>') && !/<script>/.test(h) && /<div class="icard">/.test(h) && /data-skgadd/.test(h) && h.includes('<div class="skgt hn"><span class="ict">&lt;b&gt;PDF 工具&lt;/b&gt;'), 'reason: skg_preview_html ' + h);
  { const p0 = c.S.skg.p; c.S.skg.p = Object.assign({}, p0, { files: Array.from({ length: 205 }, (_, i) => ({ path: 'f' + i, lines: 1 })), skipped: Array.from({ length: 203 }, (_, i) => ({ path: 's' + i, why: 'link' })) }); const hc = c.skgHtml(); c.S.skg.p = p0; // f163c N3:兩張清單都最多列 200
    ok((hc.match(/<div class="skgf">/g) || []).length === 200 && (hc.match(/略過:連結檔/g) || []).length === 200 && hc.includes('<b>會加入的檔(205)</b>') && hc.includes('<b>略過的檔(203)</b>') && hc.includes('<div class="skgf off">另 5 個沒列出</div>') && hc.includes('<div class="skgf off">另 3 個沒列出</div>') && !/另 \d+ 個沒列出/.test(c.skgHtml()), 'reason: skg_lists_no_cap'); }
  c.S.sk = c.S.sk || {}; await c.skgAdd(); f = calls.filter((x) => x[0] === 'finger:skill_git_add').at(-1);
  ok(f && JSON.stringify(f[1]) === '{"preview_id":"pv_1"}' && dlg.open === false && c.S.skg === null && /先停用/.test(c.S.sk.msg), 'reason: skg_add ' + JSON.stringify(f));
  { // IFACE-skill-import-versions r3:預覽列來源 / 腳本 / 同名資料夾;要求權限 ⇒ 整份不收、沒有讀入鈕
    const pv = { preview_id: 'pv_2', card, files: [{ path: 'SKILL.md', lines: 2 }], skipped: [], skill_md: 'x', source: { type: 'git', host: 'github', owner: 'o', repo: 'r', subdir: 'skills/pdf', ref: 'main', sha8: '1a2b3c4d' }, tree_hash8: '5e6f7a8b', scripts: 2, name: 'pdf', folder: 'pdf-2' };
    c.S.skg = { p: pv }; let hp = c.skgHtml();
    ok(hp.includes('來源 <b>github.com/o/r</b> · 子資料夾 skills/pdf · main → <b>1a2b3c4d</b> · 內容 5e6f7a8b') && hp.includes('腳本 2 個:AI 照這份技能做事時可能執行它們') && hp.includes('已經有同名技能 pdf,這份會放在資料夾 pdf-2') && /data-skgadd/.test(hp), 'reason: skg_preview_source_scripts_folder');
    { const d0 = c.S.skg; c.skgMount(dlg); dlg.u.value = 'https://github.com/o/r'; dlg.s.value = ''; c.fail = Object.assign(new Error('x'), { body: { reason: 'front_matter_key' } }); c.failOn = 'skill_git_preview'; await c.skgGo(); c.fail = null;
      ok(box.innerHTML.includes('AIB 不收要求權限的技能(SKILL.md 開頭有 allowed-tools 這類設定)'), 'reason: skg_front_matter_key_word'); c.S.skg = d0; }
    pv.source.host = 'gitlab'; ok(c.skgHtml().includes('來源 <b>gitlab.com/o/r</b>'), 'reason: skg_gitlab_said_github');
    pv.refused_keys = ['allowed-tools']; hp = c.skgHtml(); const n0 = calls.length; await c.skgAdd();
    ok(!/data-skgadd/.test(hp) && hp.includes('AIB 不收要求權限的技能(SKILL.md 開頭有 allowed-tools),這份不能讀入') && calls.length === n0, 'reason: skg_refused_keys_can_add');
    c.S.skg = null;
    ok(c.icHtml(card).includes('<span class="pdk">要求的權限</span><span class="pdv">AIB 不收要求權限的技能(allowed-tools)</span>') && !c.icHtml(card).includes('沒給'), 'reason: ic_wants_said_not_given');
  }
  { // 查新版 / 更新(r1 §3 §4 + r3)
    ok(c.skGit({ card }) && c.skGit({ source: { type: 'git', sha8: 'x' } }) && !c.skGit({ source: { type: 'paste' } }) && !c.skGit({}), 'reason: skgit_detect');
    c.acts = ALL.concat('skill_git_check', 'skill_git_update'); c.S.sk = { busy: false, list: [{ name: 'pdf', kind: 'linked', enabled_for: ['claude'], card }] };
    c.reply.skill_git_check = { same: true, sha8: '1a2b3c4d' }; await c.skuCheck('pdf');
    ok(calls.at(-1)[0] === 'skill_git_check' && calls.at(-1)[1].name === 'pdf' && c.S.sku.msg === '已經是最新(1a2b3c4d,剛剛查過)' && !/data-skugo/.test(c.skuHtml('pdf')), 'reason: sku_same');
    const R = { same: false, preview_id: 'pv_9', from: { sha8: 'aaaa1111' }, to: { sha8: 'bbbb2222', ref: 'main' }, diff: [{ path: 'SKILL.md', add: 1, del: 1, status: 'changed' }, { path: 'scripts/<n>.sh', add: 3, del: 0, status: 'added', script: true }, { path: 'old.md', add: 0, del: 4, status: 'removed' }], skill_md_old: 'a\nb', skill_md_new: 'a\nc', scripts: 2, scripts_added: 1, local_changed: true, local_hash8: 'cccc3333' };
    c.reply.skill_git_check = R; await c.skuCheck('pdf'); let hu = c.skuHtml('pdf');
    ok(hu.includes('版本 <b>aaaa1111</b> → <b>bbbb2222</b>(main) · 3 個檔有改動 · 腳本 2 個(新增 1)') && hu.includes('scripts/&lt;n&gt;.sh<span class="hv">新增 · +3 −0 · 新腳本') && hu.includes('<div class="skgf off">old.md<span class="hv">刪掉 · +0 −4'), 'reason: sku_diff_list ' + hu);
    ok(hu.includes('<span class="skdd">- b</span>') && hu.includes('<span class="skda">+ c</span>'), 'reason: sku_skill_md_diff');
    ok(/data-skukeep/.test(hu) && /data-skugo/.test(hu) && hu.includes('你的改動還留在版本清單,可以回退'), 'reason: sku_local_changed_no_choice');
    R.local_changed = false; hu = c.skuHtml('pdf'); ok(!/data-skukeep/.test(hu) && hu.includes('更新到 bbbb2222(要本人驗證)') && hu.includes('換上後先停用'), 'reason: sku_plain_update');
    R.refused_keys = ['hooks']; hu = c.skuHtml('pdf'); { const n0 = calls.length; await c.skuGo(); ok(!/data-skugo/.test(hu) && hu.includes('AIB 不收要求權限的技能,不能更新') && calls.length === n0, 'reason: sku_refused_keys_can_update'); } delete R.refused_keys;
    c.fres = { done: true, sha8: 'bbbb2222', v_new: 5, on: false }; await c.skuGo(); c.fres = null; f = calls.filter((x) => x[0] === 'finger:skill_git_update').at(-1);
    ok(f && JSON.stringify(f[1]) === '{"name":"pdf","preview_id":"pv_9","expect_local_hash8":"cccc3333"}' && c.S.sku === null && c.S.sk.msg === '已更新技能 pdf 到 bbbb2222= v5;已停用,看過再到清單啟用' && !c.S.sk.busy, 'reason: sku_update ' + JSON.stringify([f, c.S.sk.msg]));
    c.reply.skill_git_check = R; await c.skuCheck('pdf'); c.fail = Object.assign(new Error('x'), { body: { reason: 'changed' } }); c.failOn = 'finger'; await c.skuGo(); c.fail = null;
    ok(c.S.sku && c.S.sku.msg === '這份技能剛被改過,重新查新版' && !c.S.sku.busy && !c.S.sk.busy, 'reason: sku_update_err');
    c.fail = Object.assign(new Error('x'), { body: { reason: 'not_from_git' } }); c.failOn = 'skill_git_check'; await c.skuCheck('pdf'); c.fail = null; ok(c.S.sku.msg === '這個技能不是從 git 讀入的,沒有新版可查', 'reason: sku_check_err');
    ok(c.skOffSay(true, { on: false }) === ';已停用,看過再到清單啟用' && c.skOffSay(false, { on: false }) === '' && c.skOffSay(true, { on: true }) === '' && c.skOffSay(true, null) === '', 'reason: sk_off_words');
    { const x = { name: 'pdf', kind: 'linked', enabled_for: ['claude'], card }; c.acts = ALL.concat('skill_git_check'); c.S.sk = { busy: false, list: [x] }; ok(c.skRow(x).includes('data-skup="pdf"') && !c.skRow({ name: 'p2', kind: 'linked', source: { type: 'paste' } }).includes('data-skup'), 'reason: sku_button'); c.acts = ALL.slice(); ok(!c.skRow(x).includes('data-skup'), 'reason: sku_button_without_act'); }
    ok(ws.includes("{ const b = x.closest('[data-skup]'); if (b) {") && ws.includes("if (x.closest('[data-skugo]')) return skuGo();") && /if \(x\.closest\('\[data-skukeep\]'\)\) \{ if \(S\.sku && !S\.sku\.busy\) \{ const n = S\.sku\.name; S\.sku = null; skSay\(/.test(ws), 'reason: sku_wiring');
    ok(ws.includes("+ skOffSay(wasOn, r) + '· 改動不會自動推上共用倉'); }") && ws.includes("' 已刪掉' : '') + skOffSay(wasOn, r); }\n    catch (e) { S.sk.msg = skvErr(e); }") && ws.includes("const wasOn = E.mode === 'edit' && skWasOn(o.name);"), 'reason: sk_off_not_said_after_save_revert');
    c.S.sku = null; c.acts = ALL.slice(); c.S.sk = {};
  }
  c.skgMount(dlg); dlg.u.value = 'https://github.com/o/r'; dlg.s.value = ''; c.fail = Object.assign(new Error('x'), { body: { reason: 'url_private' } }); c.failOn = 'skill_git_preview'; await c.skgGo(); c.fail = null;
  ok(/指到本機或內網/.test(box.innerHTML) && !calls.at(-1)[1].subdir, 'reason: skg_err_words');
  { const base = '---\nname: ok-name\ndescription: "d"\n---\n'; ok(c.skBad({ name: 'ok-name', text: base + 'x' }) === '', 'reason: sk_bad_clean_refused');
    for (const ch of ['\u200B', '\u202E', '\u2066', '\u2060', '\uDB40\uDC41', 'a\uFEFF']) ok(/看不見的控制字元/.test(c.skBad({ name: 'ok-name', text: base + ch })), 'reason: sk_invisible_accepted ' + escape(ch));
    ok(c.skBad({ name: 'ok-name', text: '\uFEFF' + base }) !== '' ? !/看不見/.test(c.skBad({ name: 'ok-name', text: '\uFEFF' + base })) : true, 'reason: sk_leading_bom_called_invisible');
    ok(/1024/.test(c.skBad({ name: 'ok-name', desc: 'a'.repeat(1025), text: base })) && !/1024/.test(c.skBad({ name: 'ok-name', desc: '說'.repeat(1024), text: base })), 'reason: sk_desc_1024');
    ok(/看不見/.test(c.skBad({ name: 'ok-name', desc: 'a\u200Bb', text: base })), 'reason: sk_desc_invisible'); }
  ok(/allowed-tools、hooks/.test(c.skErr({ body: { reason: 'front_matter_key' } })) && /整份不收/.test(c.skErr({ body: { reason: 'invisible' } })) && /1024/.test(c.skErr({ body: { reason: 'description_too_long' } })), 'reason: sk_new_err_words');
  // 存檔驗證卡:已滿 10 版要講最舊那版會刪(卡片當程式跑)
  { const i0 = ws.indexOf('  const FP_WHAT = {'), i1 = ws.indexOf('  // 8b09a REVIEW-fpcard N1', i0); const fx = { S: { skPend: { op: 'edit', sha8: 'abcd1234', drop: 1 } } }; vm.createContext(fx); vm.runInContext(ws.slice(i0, i1) + '\nthis.W = FP_WHAT;', fx);
    const r = fx.W.skill_save({ name: 'pdf-tool' }, { sha8: 'abcd1234' }); ok(JSON.stringify(r[1].at(-2)) === '["","已有 10 版:存了之後最舊的 v1 會刪掉,不能救回"]', 'reason: skv_save_card_no_drop ' + JSON.stringify(r));
    fx.S.skPend.drop = 0; ok(!/會刪掉/.test(JSON.stringify(fx.W.skill_save({ name: 'p' }, {}))), 'reason: skv_save_card_drop_when_not_full');
    ok(JSON.stringify(fx.W.skill_save({ name: 'p' }, {})).includes('說明(description)所有席每次對話開頭都會讀到'), 'reason: sk_save_card_all_seats_read');
    const rv = fx.W.skill_version_revert({ name: 'p', v: 3 }); fx.S.skvPend = { from: 9, hash8: 'h3', drop: 2 }; const rv2 = JSON.stringify(fx.W.skill_version_revert({ name: 'p', v: 3 }));
    ok(rv[0] === '技能 p 回退到 v3' && rv2.includes('"v9(現用)"') && rv2.includes('v3(內容雜湊前 8 h3)') && rv2.includes('最舊的 v2 會刪掉'), 'reason: skv_revert_card ' + rv2);
    ok(/只刪這一版,不能救回/.test(JSON.stringify(fx.W.skill_version_delete({ name: 'p', v: 3 }))) && JSON.stringify(fx.W.skill_version_delete({ name: 'p', v: 3 })).includes('h3'), 'reason: skv_delete_card');
    // f163c L3:aibd 202 給的 from_v / hash8 優先;跟頁面不同出 ⚠️
    { const a1 = JSON.stringify(fx.W.skill_version_revert({ name: 'p', v: 3 }, { from_v: 9, hash8: 'h3' })), a2 = JSON.stringify(fx.W.skill_version_revert({ name: 'p', v: 3 }, { from_v: 11, hash8: 'zz99' }));
      ok(!/⚠️/.test(a1) && a2.includes('"v11(現用)"') && a2.includes('內容雜湊前 8 zz99') && /⚠️ 跟頁面上的版本/.test(a2), 'reason: skv_revert_card_ignores_aibd ' + a2);
      ok(JSON.stringify(fx.W.skill_version_revert({ name: 'p', v: 3 }, { sha8: 'ss22' })).includes('內容雜湊前 8 ss22') && JSON.stringify(fx.W.skill_version_delete({ name: 'p', v: 3 }, { sha8: 'ss22' })).includes('內容雜湊前 8 ss22'), 'reason: skv_cards_ignore_sha8');
      const d1 = JSON.stringify(fx.W.skill_version_delete({ name: 'p', v: 3 }, { hash8: 'qq11' })); ok(d1.includes('內容雜湊前 8 qq11') && /⚠️ 跟頁面上的雜湊/.test(d1) && !/⚠️/.test(JSON.stringify(fx.W.skill_version_delete({ name: 'p', v: 3 }, { hash8: 'h3' }))), 'reason: skv_delete_card_ignores_aibd ' + d1); } }
  // 存檔前:改寫時順便讀版本,滿了就把要刪的那版帶給驗證卡
  ok(ws.includes("render(); if (S.skEd && S.skEd.name === n && typeof skDlgCheck === 'function') skDlgCheck();"), 'reason: skv_loaded_dialog_not_rechecked');
  ok(ws.includes("if (dv) S.skPend.drop = Number(dv.v); }") && ws.includes("else if (hasAct('skill_versions') === true && !(S.skv && S.skv.name === o.name)) skvLoad(o.name);"), 'reason: skv_save_drop_wiring');
  // 接線 + CSS
  ok(ws.includes("    if (isNew) skgMount(d);") && ws.includes("{ const b = x.closest('[data-skvdelok]'); if (b && S.skv) {") && ws.includes("(S.skInfo === n && icObj(x.card) ? `<div class=\"skinfo\">${icHtml(x.card)}</div>` : '') + skvHtml(n) + (typeof skuHtml === 'function' ? skuHtml(n) : '');") && ws.includes("{ const b = x.closest('[data-iccopy]'); if (b) { const u = b.dataset.iccopy;"), 'reason: ic_wiring');
  const css = fs.readFileSync(path.join(__dirname, '../dist/ws.css'), 'utf8');
  // f163c N1:刀檔放不了真的隱形字元(knife-anchors 不收 $'' 、真字元會把它帶回倉),所以先證偵測器自己抓得到
  { const cf = (x) => [...x].filter((ch) => /\p{Cf}/u.test(ch)).map((ch) => 'U+' + ch.codePointAt(0).toString(16).toUpperCase()); ok(cf('a' + String.fromCodePoint(0x200b) + 'b' + String.fromCodePoint(0x202e)).join() === 'U+200B,U+202E' && cf('ab\u4e2d').length === 0, 'reason: dist_cf_detector_blind'); ok(!cf(ws).length && !cf(css).length, 'reason: dist_has_invisible_format_chars ' + cf(ws).concat(cf(css)).join(' ')); } // f163c L1:審的人看到的就是跑的
  ok(/\.icard\{display:grid;grid-template-columns:repeat\(auto-fit,minmax\(240px,1fr\)\)/.test(css) && /\.hn \.ictag,\.hn \.icfrom\{display:inline-block/.test(css) && /\.skvpre\{white-space:pre-wrap/.test(css) && /\.skinv\{/.test(css), 'reason: ic_css_missing');
  })());
}
// 多帳號接力頁面(Andy 11-27 23:4x;DESIGN-multi-account-plugin-ebab8-1127 r1 + 3e53b PRE-READ;形狀 IFACE-acctrelay-page-fc7f9-1127):
// 每顆鈕看各自的 act、名稱純文字、API Key 只送一次(202 後送出物件裡沒有 key)、框不留、只顯示末 4 碼、順序拖曳只改草稿、存順序 / 刪除 / 加入走本人驗證
{
  const a = ws.indexOf('  const AR_NAME = '), b = ws.indexOf('  function aiLoginHtml() {', a);
  ok(a > 0 && b > a, 'reason: ar_block_found');
  const E = (x) => String(x == null ? '' : x).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const ALL = ['acct_list', 'acct_add', 'acct_remove', 'acct_order', 'provider_relogin'];
  const mkDlg = () => {
    let els = {}; const d = { open: false, dataset: {}, showModal() { d.open = true; }, close() { d.open = false; }, addEventListener() {} };
    Object.defineProperty(d, 'innerHTML', { set(h) { d.html = h; els = { label: { value: '' }, key: { value: '' }, browser: { value: '' }, arbrrow: { hidden: false }, archk: { textContent: '' }, argo: { disabled: false, textContent: '' }, art: { textContent: '' }, arkeyrow: { hidden: true } }; d.radios = [{ value: 'oauth', checked: true }, { value: 'api_key', checked: false }]; }, get() { return d.html; } });
    d.querySelector = (sel) => { const m = /^\[data-(arf="(\w+)"|\w+)\]$/.exec(sel); return m ? els[m[2] || m[1]] || null : null; };
    d.querySelectorAll = (sel) => (sel === '[data-arm]' ? d.radios : []);
    d.pick = (v) => { for (const r of d.radios) r.checked = r.value === v; }; d.e = (k) => els[k];
    return d;
  };
  const LS = {}, calls = [], c = { localStorage: { getItem: (k) => (k in LS ? LS[k] : null), setItem: (k, v) => { LS[k] = String(v); }, removeItem: (k) => { delete LS[k]; } }, rlBrowserNow: (pv) => (c.S.rlBrowser && c.S.rlBrowser[pv]) || 'firefox', S: { ftab: 'login', rlList: [{ id: 'firefox', name: 'Firefox' }, { id: 'chrome', name: 'Chrome' }] }, esc: E, render: () => {}, RELOG_NAME: { claude: 'Claude', codex: 'Codex' }, errText: (e) => 'ERR:' + ((e && e.code) || ''), acts: ALL.slice(), hasAct: (t) => c.acts.includes(t), Date, Math, Number, String, Array,
    act: async (t, body) => { calls.push([t, body]); return c.reply[t]; }, reply: {}, relogins: [], relogin: (pv) => { c.relogins.push([pv, c.S.relogCall]); },
    fingerAct: async (t, body, wait, extra) => { calls.push(['finger:' + t, JSON.parse(JSON.stringify(body))]); if (extra) extra({ ticket: 't1' }); calls.push(['resend:' + t, JSON.parse(JSON.stringify(body))]); if (c.fail) throw c.fail; return c.fres || { done: true }; },
    document: { getElementById: (id) => (id === 'ardlg' ? c.dlg || null : null), createElement: () => (c.dlg = mkDlg()), body: { appendChild: () => {} } } };
  vm.createContext(c);
  vm.runInContext(ws.slice(a, b) + '\nthis.arHtml = arHtml; this.arFoldSet = arFoldSet; this.arLoad = arLoad; this.arMove = arMove; this.arWrite = arWrite; this.arDlg = arDlg; this.arAdd = arAdd; this.arFind = arFind; this.arErr = arErr; this.arInUse = arInUse; this.arBrowserSet = arBrowserSet; this.arBrowserNow = arBrowserNow; this.arRename = arRename; this.arOn = arOn;', c);
  c.acts = ['other']; c.S.ar = undefined; ok(c.arHtml('claude') === '', 'reason: ar_old_aibd_shows');
  const iso = (m) => new Date(Date.now() - m * 60000).toISOString(), soon = Math.floor(Date.now() / 1000) + 5400;
  const P = { provider: 'claude', all_full: false, accounts: [
    { id: 'a1', label: '', method: 'oauth', first: true, state: 'ok', seats_using: 2, usage: [{ window: '5h', tier: 'shared', used_pct: 40, observed_at: iso(5) }, { window: '7d', tier: 'shared', used_pct: 100, observed_at: iso(5) }] },
    { id: 'a2', label: '<b>公司</b>', method: 'api_key', key_last4: 'WXYZ', state: 'limit', seats_using: 0, usage: [] },
    { id: 'a3', label: '備用', method: 'oauth', state: 'relogin', seats_using: 0 }], last_relay: { from_label: '原本', to_label: '<i>公司</i>', seat: 'ab12', at: Math.floor(Date.now() / 1000) - 180 } };
  c.acts = ALL.slice(); c.reply.acct_list = { plugin_on: false, providers: [P] };
  lateChecks.push((async () => {
    c.acts = ['other']; await c.arLoad(true); ok(!calls.length && !c.S.ar, 'reason: ar_old_aibd_calls'); c.acts = ALL.slice();
    await c.arLoad(true);
    let h = c.arHtml('claude');
    ok(/到「外掛」打開「多帳號接力」/.test(h) && !/data-aradd/.test(h), 'reason: ar_plugin_off ' + h);
    c.reply.acct_list.plugin_on = true; await c.arLoad(true); h = c.arHtml('claude');
    ok(!h.includes('<b>公司</b>') && h.includes('&lt;b&gt;公司&lt;/b&gt;') && !h.includes('<i>公司</i>'), 'reason: ar_label_as_html');
    { // Andy 10:3x / ebab8 10:36:帳號接力可收合(evFoldBtn、1 組預設收 / ≥2 組預設開、每家記住、新狀況自動開一次、收合時 + 加帳號仍在)
      c.evFoldBtn = (attr, id, fold, cls) => `<button type="button" class="${cls}" ${attr}="${id}" aria-expanded="${!fold}">v</button>`;
      const X = { provider: 'codex', accounts: [{ id: 'x1', first: true, method: 'oauth', state: 'ok' }] }; c.S.ar.d.providers.push(X);
      let f = c.arHtml('codex');
      ok(/^<div class="arbox fold"><div class="arh"><b>帳號接力<\/b>[^]*data-aradd="codex"[^]*<button type="button" class="evfold arfold" data-arfold="codex" aria-expanded="false">v<\/button><\/div><div class="arsum"><span>帳號接力 · 1 組 · 使用中:原本的登入<\/span><\/div><\/div>$/.test(f) && !/data-arrow/.test(f), 'reason: acr_one_not_folded_by_default ' + f);
      X.accounts.push({ id: 'x2', label: 'B', method: 'oauth', state: 'ok' }, { id: 'x3', label: 'C', method: 'oauth', state: 'ok' }); f = c.arHtml('codex');
      ok(/^<div class="arbox">/.test(f) && /data-arfold="codex" aria-expanded="true"/.test(f) && (f.match(/data-arrow=/g) || []).length === 3, 'reason: acr_two_not_open_by_default');
      c.arFoldSet('codex', true); f = c.arHtml('codex');
      ok(LS['aib.acr.fold.codex'] === '1' && /<div class="arsum"><span>帳號接力 · 3 組 · 使用中:原本的登入 · 下一組:B<\/span><\/div>/.test(f) && /data-aradd="codex"/.test(f), 'reason: acr_fold_not_kept_or_summary ' + f);
      c.S.ar.fold = {}; ok(/arbox fold/.test(c.arHtml('codex')), 'reason: acr_fold_not_from_storage');
      X.accounts[0].state = 'limit'; f = c.arHtml('codex');
      ok(/^<div class="arbox">/.test(f) && LS['aib.acr.fold.codex'] === '0' && JSON.parse(LS['aib.acr.seen.codex']).includes('x1:limit'), 'reason: acr_new_state_not_opened ' + LS['aib.acr.seen.codex']);
      c.arFoldSet('codex', true); f = c.arHtml('codex'); c.S.ar.fold = {}; const f2 = c.arHtml('codex');
      ok(/arbox fold/.test(f) && /arbox fold/.test(f2) && /<div class="arsum"><span class="hd hq" aria-hidden="true"><\/span><span>帳號接力 · 3 組 · 使用中:B · 下一組:C<\/span>/.test(f2), 'reason: acr_reopens_same_state_or_dot ' + f2);
      X.accounts[2].state = 'relogin'; f = c.arHtml('codex'); c.arFoldSet('codex', true); f = c.arHtml('codex');
      ok(/<span class="hd hr" aria-hidden="true"><\/span><span>帳號接力 · 3 組 · 使用中:B<\/span>/.test(f), 'reason: acr_relogin_red_or_no_next ' + f);
      X.accounts[0].state = 'ok'; X.accounts[2].state = 'ok'; c.arHtml('codex'); X.accounts[0].state = 'limit'; ok(!/arbox fold/.test(c.arHtml('codex')), 'reason: acr_same_thing_again_not_new');
      X.last_relay = { at: Math.floor(Date.now() / 1000) - 5, from_label: 'a', to_label: 'b' }; c.arFoldSet('codex', true); c.arHtml('codex'); c.arFoldSet('codex', true); ok(/arbox fold/.test(c.arHtml('codex')), 'reason: acr_relay_reopens_forever');
      X.last_relay.at += 60; ok(!/arbox fold/.test(c.arHtml('codex')), 'reason: acr_new_relay_not_opened');
      const L0 = c.localStorage; c.localStorage = { getItem: () => { throw new Error('x'); }, setItem: () => { throw new Error('x'); } }; c.S.ar.fold = {}; X.accounts.length = 1; X.accounts[0].state = 'ok'; delete X.last_relay;
      ok(/arbox fold/.test(c.arHtml('codex')), 'reason: acr_storage_broken'); c.localStorage = L0;
      c.S.ar.d.providers.pop(); c.S.ar.fold = {}; c.evFoldBtn = undefined;
      ok(ws.includes("{ const b = x.closest('[data-arfold]'); if (b) { const pv = b.dataset.arfold; if (AR_NAME[pv]) arFoldSet(pv, b.getAttribute('aria-expanded') === 'true'); return; } }"), 'reason: acr_fold_click');
    }
    // ebab8 09:13(Andy 09:1x「保留外框、只去重複」):每組一行 順序 · 名稱 · 方式 · 狀態;動作收進 ⋯;說明收進 ⓘ;框內沒有用量條
    const hmu = (k) => { c.S.ar.menu = k; const x = c.arHtml('claude'); c.S.ar.menu = ''; return x; };
    ok(/<span class="arhow">Key…WXYZ<\/span>/.test(h) && /<span class="arhow">OAuth<\/span>/.test(h) && /title="這台原本的登入 · 2 席在用"/.test(h), 'reason: ar_rows ' + h.slice(0, 600));
    ok(!/data-ardel=|data-armv=|data-arrelog=/.test(h) && /data-armenu="claude:a1"/.test(h) && /data-armenu="claude:a2"/.test(h), 'reason: ar_actions_not_in_menu');
    // Andy 11-28 11:53「不需要 ... 直接點擊展開即可」:沒有 … 鈕;整列可點、可用鍵盤、標 aria-expanded、列尾小箭頭
    ok(!/armore|⋯/.test(h) && /<div class="arrow[^"]*" draggable="[a-z]+" data-arrow="claude:a1" data-armenu="claude:a1" tabindex="0" aria-expanded="false" aria-label="[^"]*點一下展開動作"/.test(h) && ws.includes("${m.length && typeof chvSpan === 'function' ? chvSpan(A.menu === key, 'evchv archv') : ''}</span>${menu}") && /data-arrow="claude:a1"[^>]*><span class="arline" title="[^"]*"><span class="evdrag argrip"/.test(h), 'reason: ar_row_not_clickable ' + h.slice(h.indexOf('data-arrow'), h.indexOf('data-arrow') + 400));
    { const m0 = c.S.ar.menu; c.S.ar.menu = 'claude:a1'; const ho = c.arHtml('claude'); c.S.ar.menu = m0; ok(/data-armenu="claude:a1" tabindex="0" aria-expanded="true" aria-label="[^"]*點一下收起動作"/.test(ho) && /data-armenu="claude:a2" tabindex="0" aria-expanded="false"/.test(ho), 'reason: ar_row_expanded_not_said'); }
    { const css = fs.readFileSync(path.join(__dirname, '../dist/ws.css'), 'utf8'); ok(css.includes('.arrow .arline{flex:1 1 100%;min-width:0;display:flex;flex-wrap:nowrap;') && css.includes('.arline .arnm{flex:0 1 auto;min-width:4em}') && css.includes('.arline .arbr{flex:0 2 auto;min-width:64px;max-width:110px}') && css.includes('@container (max-width:340px){.arrow .arline .arhow{display:none}}') && css.includes('.arbox{container-type:inline-size}'), 'reason: ar_row_browser_drops_to_second_line'); }
    ok(/<span class="arline" title="原本的登入 · OAuth · 使用中 · 這台原本的登入 · 2 席在用">/.test(h), 'reason: ar_row_cut_text_no_hover ' + (h.match(/<span class="arline"[^>]*>/) || [''])[0]);
    ok(!/data-ardel="claude:a1"/.test(hmu('claude:a1')) && /data-ardel="claude:a2"/.test(hmu('claude:a2')) && !/data-ardel="claude:a2"/.test(hmu('claude:a1')), 'reason: ar_menu_delete');
    ok(/data-armv="claude:a1:-1" disabled/.test(hmu('claude:a1')) && /data-armv="claude:a3:1" disabled/.test(hmu('claude:a3')) && /draggable="true" data-arrow="claude:a2"/.test(h), 'reason: ar_order_controls');
    ok(/data-arrelog="claude:a1"/.test(hmu('claude:a1')) && !/data-arrelog/.test(hmu('claude:a2')), 'reason: ar_relog_only_oauth');
    c.loginNo = (pv) => (pv === 'claude' ? '預覽版不開瀏覽器登入' : ''); ok(/data-arrelog="claude:a1" disabled title="預覽版不開瀏覽器登入">重綁</.test(hmu('claude:a1')), 'reason: ar_relog_not_grey_when_login_not_allowed'); c.loginNo = undefined;
    ok(!/服務條款|第 1 組到上限/.test(h) && /data-arinfo="claude"/.test(h) && /data-aradd="claude"/.test(h), 'reason: ar_terms_always_shown');
    c.S.ar.info = 'claude'; ok(/請確認 Claude 的服務條款是否允許多帳號/.test(c.arHtml('claude')) && /第 1 組到上限,新開的席改用下一組/.test(c.arHtml('claude')), 'reason: ar_info_missing'); c.S.ar.info = '';
    ok(!/class="acq|acmb/.test(h), 'reason: ar_usage_bars_in_box');
    ok(c.arOn('claude') && !c.arOn('gemini'), 'reason: ar_on'); { const k0 = c.reply.acct_list.plugin_on; c.S.ar.d.plugin_on = false; ok(!c.arOn('claude'), 'reason: ar_on_plugin_off'); c.S.ar.d.plugin_on = true; c.acts = ['other']; ok(!c.arOn('claude'), 'reason: ar_on_old_aibd'); c.acts = ALL.slice(); }
    ok(/<span class="evdrag argrip" aria-hidden="true"><\/span>/.test(h) && !/⋮⋮/.test(h), 'reason: ar_grip_not_evdrag'); // ebab8 10:09 裁定:把手照 ae921(空 span + .evdrag::before 點陣)
    for (const [rc, w] of [['bad_acct_label', '1–40 字'], ['acct', '沒有這組帳號']]) ok(c.arErr({ body: { reason: rc } }).includes(w), 'reason: ar_label_err_words ' + rc);
    ok(/<span class="arst">使用中<\/span>/.test(h) && /<span class="arst">到上限<\/span>/.test(h) && /<span class="arst">要重綁<\/span>/.test(h) && /class="arrow on"[^>]*data-arrow="claude:a1"/.test(h), 'reason: ar_state_words ' + h);
    { const s0 = P.accounts[2].state; P.accounts[2].state = 'ok'; ok(/<span class="arst">待命<\/span>/.test(c.arHtml('claude')) && c.arInUse('claude').id === 'a1', 'reason: ar_standby'); P.accounts[0].state = 'limit'; ok(c.arInUse('claude').id === 'a3', 'reason: ar_in_use_next'); P.accounts[0].state = 'ok'; P.accounts[2].state = s0; }
    { const r1 = Math.floor(Date.now() / 1000) + 3600, r2 = r1 + 1800, d2 = new Date(r2 * 1000), w2 = String(d2.getHours()).padStart(2, '0') + ':' + String(d2.getMinutes()).padStart(2, '0'); P.accounts[1].usage = [{ window: '5h', used_pct: 100, resets_at: r1 }, { window: '7d', used_pct: 100, resets_at: r2 }, { window: '7d', used_pct: 50, resets_at: r2 + 9999 }];
      ok(c.arHtml('claude').includes('<span class="arst">到上限 ' + w2 + ' 恢復</span>'), 'reason: ar_limit_reset_time ' + w2); P.accounts[1].usage = []; }
    { const one = JSON.parse(JSON.stringify(P)); one.accounts = [one.accounts[0]]; const keep = c.S.ar.d.providers; c.S.ar.d.providers = [one]; const h1 = c.arHtml('claude'); ok(!/argrip/.test(h1) && /draggable="false"/.test(h1), 'reason: ar_grip_with_one'); c.S.ar.d.providers = keep; ok(/argrip/.test(h), 'reason: ar_grip_missing'); }
    // 每組自己的瀏覽器(Andy 09:1x;6770f acct_browser)
    ok(/data-arbrowser="claude:a1"/.test(h) && !/data-arbrowser="claude:a2"/.test(h) && /<option value="" selected>預設\(Firefox\)<\/option>/.test(h), 'reason: ar_browser_pick ' + h);
    { const a1 = c.arFind({ pv: 'claude', id: 'a1' }); ok(c.arBrowserNow('claude', a1) === 'firefox', 'reason: ar_browser_default');
      calls.length = 0; await c.arBrowserSet('claude', a1, 'chrome'); ok(LS['aib.ws.arBrowser.claude:a1'] === 'chrome' && c.arBrowserNow('claude', a1) === 'chrome' && !calls.length, 'reason: ar_browser_local');
      c.acts = ALL.concat('acct_browser'); await c.arBrowserSet('claude', a1, 'page'); ok(calls.length === 1 && calls[0][0] === 'acct_browser' && calls[0][1].id === 'a1' && calls[0][1].browser === null && c.arBrowserNow('claude', a1) === 'page', 'reason: ar_browser_sent ' + JSON.stringify(calls));
      await c.arBrowserSet('claude', a1, 'chrome'); ok(calls[1][1].browser === 'chrome', 'reason: ar_browser_id_sent');
      await c.arBrowserSet('claude', a1, ''); ok(!('aib.ws.arBrowser.claude:a1' in LS) && calls[2][1].browser === null && c.arBrowserNow('claude', a1) === 'firefox', 'reason: ar_browser_clear');
      a1.browser = 'chrome'; ok(c.arBrowserNow('claude', a1) === 'chrome', 'reason: ar_browser_from_aibd'); a1.browser = 'opera-x'; ok(c.arBrowserNow('claude', a1) === 'firefox', 'reason: ar_browser_unknown_id'); delete a1.browser; c.acts = ALL.slice(); calls.length = 0; }
    // 改名(6770f acct_label,不叫指紋)
    ok(!/data-arren=/.test(hmu('claude:a2')), 'reason: ar_rename_without_act'); c.acts = ALL.concat('acct_label'); ok(/data-arren="claude:a2"/.test(hmu('claude:a2')), 'reason: ar_rename_in_menu');
    { const a2 = c.arFind({ pv: 'claude', id: 'a2' }); c.S.ar.ren = 'claude:a2'; ok(/data-arrenv="claude:a2"[^>]*value="&lt;b&gt;公司&lt;\/b&gt;"/.test(c.arHtml('claude')), 'reason: ar_rename_box');
      calls.length = 0; await c.arRename('claude', a2, '<b>公司</b>'); ok(!calls.length && /名稱沒變/.test(c.S.ar.msg.claude), 'reason: ar_rename_unchanged_sent');
      await c.arRename('claude', a2, '  '); ok(!calls.length && /名稱要寫/.test(c.S.ar.msg.claude), 'reason: ar_rename_empty_sent');
      c.reply.acct_label = { done: true, nothing: true, reason: 'label_unchanged' }; await c.arRename('claude', a2, '另一個'); ok(c.S.ar.msg.claude === '名稱沒變,沒有存', 'reason: ar_rename_nothing_reply'); delete c.reply.acct_label; calls.length = 0;
      c.S.ar.ren = 'claude:a2'; c.S.ar.renV = '打到一半'; ok(/data-arrenv="claude:a2"[^>]*value="打到一半"/.test(c.arHtml('claude')), 'reason: ar_rename_typed_lost'); c.S.ar.renV = '';  ok(/value=""/.test(c.arHtml('claude').match(/data-arrenv[^>]*>/)[0]), 'reason: ar_rename_cleared_refilled'); c.S.ar.renV = '打過的字';
      await c.arRename('claude', a2, ' 新  名 '); ok(calls.length && calls[0][0] === 'acct_label' && calls[0][1].id === 'a2' && calls[0][1].label === '新 名' && c.S.ar.ren === '' && c.S.ar.msg.claude === '已改名為「新 名」' && c.S.ar.renV === null, 'reason: ar_rename_sent ' + JSON.stringify(calls[0])); }
    c.acts = ALL.slice(); calls.length = 0;
    { const d3 = new Date(P.last_relay.at * 1000), hm3 = String(d3.getHours()).padStart(2, '0') + ':' + String(d3.getMinutes()).padStart(2, '0');
      ok(h.includes('<div class="arnote">' + hm3 + ' 從「原本」換到「&lt;i&gt;公司&lt;/i&gt;」(@ab12)') && !/NaN/.test(h), 'reason: ar_last_relay ' + h); }
    { const keep = P.last_relay.at; P.last_relay.at = new Date(Date.now() - 60000).toISOString(); ok(!/NaN/.test(c.arHtml('claude')) && /換到/.test(c.arHtml('claude')), 'reason: ar_last_relay_iso'); P.last_relay.at = 'junk'; ok(!/NaN|換到/.test(c.arHtml('claude')), 'reason: ar_last_relay_junk'); P.last_relay.at = keep; }
    P.all_full = true; P.earliest_reset = soon; h = c.arHtml('claude'); const hm = new Date(soon * 1000); const want = String(hm.getHours()).padStart(2, '0') + ':' + String(hm.getMinutes()).padStart(2, '0');
    ok(h.includes('全部帳號都到上限,最快 ' + want + ' 恢復'), 'reason: ar_all_full'); P.all_full = false;
    P.supported = false; h = c.arHtml('claude'); ok(!/data-aradd/.test(h), 'reason: ar_add_for_unsupported'); P.supported = true;
    P.accounts[1].guard = 'differs'; P.accounts[2].guard = 'missing'; h = c.arHtml('claude'); ok(/主設定改過,下次開席前會自動重連一次帳號夾/.test(h) && /守門設定缺了/.test(h), 'reason: ar_guard_words'); P.accounts[1].guard = P.accounts[2].guard = undefined;
    c.fail = Object.assign(new Error('x'), { body: { reason: 'too_many' } }); await c.arWrite('claude', 'acct_remove', { provider: 'claude', id: 'a2' }, 'x'); ok(/最多 8 組/.test(c.S.ar.msg.claude), 'reason: ar_too_many_words'); c.fail = null;
    c.acts = ALL.filter((x) => x !== 'provider_relogin'); h = c.arHtml('claude'); c.S.ar.menu = 'claude:a1'; ok(!/data-arrelog/.test(c.arHtml('claude')) && /data-aradd/.test(h), 'reason: ar_relog_gated_on_wrong_act'); c.S.ar.menu = ''; c.acts = ALL.slice();
    c.fail = Object.assign(new Error('x'), { status: 404, body: { reason: 'ticket' } }); await c.arWrite('claude', 'acct_remove', { provider: 'claude', id: 'a2' }, 'x'); ok(c.S.ar.msg.claude === '這次驗證過期或用過了,再按一次', 'reason: ar_ticket_expired_words ' + c.S.ar.msg.claude);
    c.fail = Object.assign(new Error('x'), { status: 410, body: { reason: 'key_expired' } }); await c.arWrite('claude', 'acct_remove', { provider: 'claude', id: 'a2' }, 'x'); ok(/只暫留 5 分鐘;要再貼一次 Key/.test(c.S.ar.msg.claude), 'reason: ar_key_expired_words'); c.fail = null;
    c.acts = ['acct_list']; h = c.arHtml('claude'); ok(!/data-aradd|data-ardel|data-armv|data-arrelog|data-armenu/.test(h) && /draggable="false"/.test(h), 'reason: ar_button_without_act'); c.acts = ALL.slice();
    c.S.ar.del = 'claude:a3'; h = c.arHtml('claude'); ok(/確定刪除「備用」\?這組的登入會真的刪掉,不能救回<\/span><button type="button" class="k n" data-ardelok="claude:a3">/.test(h), 'reason: ar_delete_not_two_step'); c.S.ar.del = '';
    // 拖曳 / ↑↓ 只改草稿
    c.arMove('claude', 'a3', 0); ok(c.S.ar.ord.claude.join() === 'a3,a1,a2' && /data-arordsave="claude"/.test(c.arHtml('claude')) && c.arHtml('claude').indexOf('data-arrow="claude:a3"') < c.arHtml('claude').indexOf('data-arrow="claude:a1"'), 'reason: ar_move_draft');
    c.arMove('claude', 'a3', 2); ok(!c.S.ar.ord.claude, 'reason: ar_move_back_keeps_draft');
    c.arMove('claude', 'a2', 0); calls.length = 0; await c.arWrite('claude', 'acct_order', { provider: 'claude', ids: c.S.ar.ord.claude.slice() }, '已存順序');
    ok(calls[0][0] === 'finger:acct_order' && calls[0][1].ids.join() === 'a2,a1,a3' && !c.S.ar.ord.claude && c.S.ar.msg.claude === '已存順序', 'reason: ar_order_save');
    c.arMove('claude', 'a2', 0); c.fail = Object.assign(new Error('x'), { status: 409, body: { reason: 'order_changed' } }); await c.arWrite('claude', 'acct_order', { provider: 'claude', ids: c.S.ar.ord.claude.slice() }, 'x');
    ok(!c.S.ar.ord.claude && /順序重新讀過了/.test(c.S.ar.msg.claude), 'reason: ar_order_changed');
    c.fail = Object.assign(new Error('x'), { status: 409, body: { reason: 'in_use' } }); await c.arWrite('claude', 'acct_remove', { provider: 'claude', id: 'a2' }, 'x'); ok(/有席正在用/.test(c.S.ar.msg.claude), 'reason: ar_in_use_words'); c.fail = null;
    // 加 API Key:送一次、重送沒有 key、框清掉、只說末 4 碼
    c.arDlg('claude'); const d = c.dlg; ok(d.open && d.e('art').textContent === '加 Claude 帳號', 'reason: ar_dialog');
    d.pick('api_key'); d.e('label').value = ''; await c.arAdd(); ok(/名稱要寫/.test(d.e('archk').textContent), 'reason: ar_label_required');
    d.e('label').value = ' 第二 組 '; d.e('key').value = 'sk-has space-0123456789'; await c.arAdd(); ok(/看起來不對/.test(d.e('archk').textContent) && !calls.some((x) => /acct_add/.test(x[0])), 'reason: ar_key_shape');
    const KEY = 'sk-test-0123456789abcdefWXYZ'; d.e('key').value = KEY; calls.length = 0; c.fres = { done: true, key_last4: 'WXYZ' }; await c.arAdd();
    const f1 = calls.find((x) => x[0] === 'finger:acct_add'), f2 = calls.find((x) => x[0] === 'resend:acct_add');
    ok(f1 && f1[1].key === KEY && f1[1].label === '第二 組' && f1[1].method === 'api_key', 'reason: ar_key_first_send ' + JSON.stringify(f1));
    ok(f2 && !('key' in f2[1]) && f2[1].provider === 'claude', 'reason: ar_key_resent ' + JSON.stringify(f2));
    ok(d.e('key').value === '' && !d.open && c.S.ar.msg.claude === '已加入 第二 組(API Key …WXYZ)' && !JSON.stringify(c.S).includes(KEY) && c.S.arPend === null, 'reason: ar_key_left_in_page');
    c.arDlg('claude'); d.pick('api_key'); d.e('label').value = 'x'; d.e('key').value = KEY; c.fail = Object.assign(new Error('x'), { body: { reason: 'bad_key' } }); await c.arAdd(); c.fail = null;
    ok(/格式不對/.test(d.e('archk').textContent) && /要再貼一次/.test(d.e('archk').textContent) && d.e('key').value === '' && !JSON.stringify(c.S).includes(KEY), 'reason: ar_key_kept_after_error');
    { const P0 = c.S.ar.d.providers.find((p) => p.provider === 'claude'); P0.api_key = false; c.arDlg('claude'); ok(!/value="api_key"/.test(d.html) && /value="oauth"/.test(d.html), 'reason: ar_key_option_shown_when_off');
      d.pick('api_key'); d.e('label').value = 'x'; d.e('key').value = KEY; const n0 = calls.length; await c.arAdd(); ok(calls.length === n0 && d.e('key').value === '' && /還不能用 API Key/.test(d.e('archk').textContent), 'reason: ar_key_sent_when_off');
      P0.api_key = true; c.arDlg('claude'); ok(/value="api_key"/.test(d.html), 'reason: ar_key_option_hidden_when_on'); delete P0.api_key; c.arDlg('claude'); ok(/value="api_key"/.test(d.html), 'reason: ar_key_option_hidden_old_shape'); }
    for (const [rc, w] of [['key_format', 'sk-ant-'], ['key_store', '鑰匙圈存不進去'], ['key_login_timeout', '60 秒'], ['bad_acct_remove', '代號不對'], ['key_helper', '席開不了']]) ok(c.arErr({ body: { reason: rc } }).includes(w), 'reason: ar_err_words ' + rc);
    c.arDlg('claude'); d.pick('api_key'); d.e('label').value = 'x'; d.e('key').value = KEY; let foc = 0; d.e('key').focus = () => { foc++; }; c.fail = Object.assign(new Error('x'), { status: 409, body: { reason: 'key_expired' } }); await c.arAdd(); c.fail = null;
    ok(d.open && d.e('archk').textContent === '等太久了,API Key 只暫留 5 分鐘;要再貼一次 Key 重加' && foc === 1 && d.e('key').value === '', 'reason: ar_key_expired_back_to_box ' + d.e('archk').textContent);
    // OAuth:走重綁那條(acct_add)
    c.arDlg('claude'); d.pick('oauth'); d.e('label').value = '家裡'; await c.arAdd();
    ok(c.relogins.length === 1 && c.relogins[0][1].type === 'acct_add' && c.relogins[0][1].body.method === 'oauth' && c.relogins[0][1].body.label === '家裡' && !d.open, 'reason: ar_oauth_not_relogin_flow');
    ok(!('browser' in c.relogins[0][1].body) && c.relogins[0][1].browser === 'firefox' && /data-arf="browser"/.test(d.html) && /<option value="chrome">Chrome<\/option>/.test(d.html), 'reason: ar_add_browser_default ' + JSON.stringify(c.relogins[0][1]));
    c.arDlg('claude'); d.pick('oauth'); d.e('label').value = '家裡2'; d.e('browser').value = 'chrome'; await c.arAdd(); ok(c.relogins[1][1].browser === 'chrome' && c.relogins[1][1].keepBrowser === 'chrome' && !('browser' in c.relogins[1][1].body), 'reason: ar_add_browser_pick');
    c.acts = ALL.concat('acct_browser'); c.arDlg('claude'); d.pick('oauth'); d.e('label').value = '家裡3'; d.e('browser').value = 'chrome'; await c.arAdd(); ok(c.relogins[2][1].body.browser === 'chrome', 'reason: ar_add_browser_not_sent');
    c.arDlg('claude'); d.pick('oauth'); d.e('label').value = '家裡4'; d.e('browser').value = 'page'; await c.arAdd(); ok(!('browser' in c.relogins[3][1].body) && c.relogins[3][1].browser === 'page', 'reason: ar_add_browser_page'); c.acts = ALL.slice(); c.relogins.length = 1;
    c.arDlg('gemini'); d.pick('oauth'); d.e('label').value = 'g'; await c.arAdd(); ok(/還不能從這裡登入/.test(d.e('archk').textContent) && c.relogins.length === 1, 'reason: ar_oauth_unsupported');
    { const n0 = c.relogins.length; c.loginNo = () => '預覽版不開瀏覽器登入'; c.arDlg('claude'); d.pick('oauth'); d.e('label').value = '家裡5'; await c.arAdd(); c.loginNo = undefined;
      ok(d.e('archk').textContent === 'OAuth 登入現在不能用:預覽版不開瀏覽器登入;可以改用 API Key' && c.relogins.length === n0, 'reason: ar_oauth_add_when_login_not_allowed ' + d.e('archk').textContent); }
  })());
  ok(ws.includes("for (let i = 0; !url && r && r.login_id && C && i < 20; i++) { await new Promise((ok) => setTimeout(ok, 1500)); const q = await act('provider_relogin_state', { login_id: String(r.login_id) }).catch(() => null); if (q && q.state === 'failed') break; url = okUrl(q && q.url); }"), 'reason: ar_oauth_late_url');
  { // ebab8 10:27:加帳號已加入、登入沒開始的字;login_allowed=false 從三處讀
    const i0 = ws.indexOf('  const RELOG_NAME = '), i1 = ws.indexOf('  const relogWhy = '), i2 = ws.indexOf('\n  };\n', i1) + 5, j0 = ws.indexOf('  function relogHalf('), j1 = ws.indexOf('  async function relogin(');
    const rc = { FINGER_GONE: '單過期了', errText: (e) => String(e), S: {} }; vm.createContext(rc);
    vm.runInContext(ws.slice(i0, i1).replace(/^  const /gm, '  var ') + ws.slice(i1, i2).replace('  const relogWhy', '  var relogWhy') + ws.slice(j0, j1) + '\nthis.relogHalf = relogHalf; this.loginNo = loginNo;', rc);
    ok(rc.relogHalf({ type: 'acct_add', label: '家裡' }, { done: true, login_reason: 'login_in_parent' }) === '帳號「家裡」已加入;瀏覽器登入沒開始:預覽版不開瀏覽器登入,請到正式版 AIB 的 AI 登入按重綁', 'reason: ar_add_half_words ' + rc.relogHalf({ type: 'acct_add', label: '家裡' }, { login_reason: 'login_in_parent' }));
    ok(/^帳號「家裡」已加入;瀏覽器登入沒開始:原因 AIB 沒給$/.test(rc.relogHalf({ type: 'acct_add', label: '家裡' }, { done: true })) && /^已送出,但瀏覽器登入沒開始:/.test(rc.relogHalf(null, { login_reason: 'login_in_parent' })), 'reason: ar_add_half_no_reason');
    ok(rc.loginNo('claude') === '', 'reason: login_no_without_flag');
    rc.S.ar = { d: { login_allowed: false, providers: [{ provider: 'claude', login_allowed: false, login_reason: 'login_in_parent' }] } }; ok(rc.loginNo('claude') === '', 'reason: login_no_reads_acct_list'); // 6770f 10:54:只在 version
    rc.S.ar = null; rc.S.version = { login_allowed: false, login_reason: null }; ok(/^預覽版不開瀏覽器登入/.test(rc.loginNo('codex')), 'reason: login_no_version_flag');
    rc.S.version = { login_allowed: false, login_reason: 'login_running' }; ok(rc.loginNo('codex') === '已經有一輪登入在跑', 'reason: login_no_version_reason');
    rc.S.version = { login_allowed: true, login_reason: null }; ok(rc.loginNo('codex') === '', 'reason: login_no_when_allowed'); rc.S.version = null;
  }
  ok(ws.includes("msg: C && C.type === 'acct_add' && rc === 'login_in_parent' ? '帳號「' + String(C.label || '') + '」沒有加入:預覽版不能在這裡用 OAuth 登入,請到正式版 AIB 加(API Key 這裡照常可以加)' : relogWhy(e) }; if (C && C.type === 'acct_add') arLoad(true); render(); }"), 'reason: ar_add_refused_in_preview_words');
  ok(ws.includes("if (r && r.__partial) { S.relog = { provider: pv, done: true, bad: true, half: true, msg: relogHalf(C, r) }; if (C && C.type === 'acct_add') arLoad(true); return render(); }") && ws.includes("}, undefined, (h) => relogHalf(C, h));"), 'reason: relogin_half_not_handled');
  ok(ws.includes("${(S.relog && !S.relog.done) || no ? 'disabled' : ''}>登入 ${esc(N)}</button>${msg}") && ws.includes("title=\"${esc(no || (typeof fpSay === 'function'"), 'reason: relog_header_not_grey_when_login_not_allowed');
  ok(ws.includes("relogHtml(k, true).replace(") && ws.includes("const msg = R && R.msg && !noMsg ?") && ws.includes("if (rlb && !(S.relog && !S.relog.done) && !(typeof loginNo === 'function' ? loginNo(rlb.dataset.relogin) : ''))") && ws.includes("if (a && !(typeof loginNo === 'function' ? loginNo(k.pv) : '') && !(S.relog && !S.relog.done)"), 'reason: login_not_allowed_click_or_header_msg');
  ok(ws.includes("const C = S.relogCall || null; S.relogCall = null;") && ws.includes("const r = await fingerAct(C ? C.type : 'provider_relogin', C ? C.body : { provider: pv }, ") && ws.includes("if (acct) { arLoad(true); return render(); }"), 'reason: ar_relogin_wiring');
  ok(ws.includes("S.relogCall = { type: 'provider_relogin', body: { provider: k.pv, account_id: a.id }, label: a.label || a.id, browser: arBrowserNow(k.pv, a) }; if (S.ar) S.ar.menu = ''; relogin(k.pv);") && ws.includes("if (a && !a.first) arWrite(k.pv, 'acct_remove', { provider: k.pv, id: a.id }") && ws.includes("if (ids) arWrite(pv, 'acct_order', { provider: pv, ids: ids.slice() }, '已存順序');"), 'reason: ar_clicks_not_wired');
  ok(ws.includes("{ const b = x.closest('[data-armenu]'); if (b && !x.closest('button, select, option, input, label, .armenu, .arsub, .argrip, .arbr')) { arMenuTog(b.dataset.armenu); return; } }") && ws.includes("function arMenuTog(key) { if (!S.ar) return; S.ar.menu = S.ar.menu === key ? '' : key; render(); }") && ws.includes("if (e.target.dataset && e.target.dataset.armenu && (e.key === 'Enter' || e.key === ' ') && !e.altKey && !e.metaKey && !e.ctrlKey) { e.preventDefault(); const k = e.target.dataset.armenu; arMenuTog(k);") && ws.includes("{ const b = x.closest('[data-arinfo]'); if (b) { if (S.ar) S.ar.info = S.ar.info === b.dataset.arinfo ? '' : b.dataset.arinfo; return render(); } }") && ws.includes("if (a && inp) arRename(k.pv, a, inp.value); return; } }"), 'reason: ar_menu_info_rename_clicks');
  ok(ws.includes("<span class=\"acs\">${esc(st)}</span>${relay ? '' : pick + `<span class=\"acbtn\">${btn}</span>`}</div>") && ws.includes("const cur = rlBrowserNow(k), relay = typeof arOn === 'function' && arOn(k);"), 'reason: ar_header_still_has_browser_and_relogin');
  ok(ws.includes("if (e.target.dataset && e.target.dataset.arrenv && S.ar) { S.ar.renV = e.target.value; return; }") && ws.includes("if (arf) { const ri = document.querySelector('[data-arrenv]'); if (ri) { focusStay(ri);") && ws.includes("matches('[data-arrenv]') ? { a: document.activeElement.selectionStart"), 'reason: ar_rename_typing_not_kept');
  ok(ws.includes("const brw = C && C.browser ? C.browser : rlBrowserNow(pv); let opened = false;") && ws.includes("if (t && t.dataset && t.dataset.arbrowser) { const k = arKey(t.dataset.arbrowser), a = arFind(k); if (a) arBrowserSet(k.pv, a, t.value); }"), 'reason: ar_browser_relogin_wiring');
  ok(ws.includes("el.addEventListener('drop', (e) => {") && ws.includes("if (f && t && f.pv === t.pv) e.preventDefault();") && ws.includes('${open ? lines + arHtml(k) :'), 'reason: ar_drag_or_card_not_wired');
  { // 驗證卡(aibd 沒給 shown 時)
    const lines = ['acct_add', 'acct_remove', 'acct_order'].map((k) => (ws.match(new RegExp('\\n    ' + k + ': \\(b(, first)?\\) => .*')) || [''])[0]);
    ok(lines.every(Boolean), 'reason: ar_card_found');
    const fc = { S: { arPend: { last4: '9999' } }, AR_NAME: { claude: 'Claude' }, arFind: (k) => ({ a2: { label: '公司', method: 'api_key' }, a1: { first: true, label: '' } })[k.id] || null, String }; vm.createContext(fc); vm.runInContext('this.W = {' + lines.join('') + '\n};', fc);
    const flat = (w) => w[0] + '|' + w[1].map((x) => x[0] + '=' + x[1]).join('|');
    ok(flat(fc.W.acct_add({ provider: 'claude', method: 'api_key', label: 'L', key: 'x' }, { key_last4: 'WXYZ' })) === '加入 Claude API Key(…WXYZ)|名稱=L|=用到上限時,新開的席會改用下一組帳號', 'reason: ar_card_add_key');
    ok(/^加入 Claude API Key\(…9999\)/.test(flat(fc.W.acct_add({ provider: 'claude', method: 'api_key', label: 'L' }, {}))) && /^加入 Claude 帳號\(OAuth 登入\)/.test(flat(fc.W.acct_add({ provider: 'claude', method: 'oauth', label: 'L' }, {}))), 'reason: ar_card_add_other');
    ok(flat(fc.W.acct_remove({ provider: 'claude', id: 'a2' })) === '刪除 Claude 帳號「公司」|代號=a2|=這組的登入與金鑰會真的刪掉,不能救回', 'reason: ar_card_remove ' + flat(fc.W.acct_remove({ provider: 'claude', id: 'a2' })));
    ok(flat(fc.W.acct_order({ provider: 'claude', ids: ['a2', 'a1'] })) === '改 Claude 帳號接替順序|順序=公司 → 原本的登入|=第 1 組到上限時,新開的席改用下一組', 'reason: ar_card_order');
  }
  const css = fs.readFileSync(path.join(__dirname, '../dist/ws.css'), 'utf8');
  ok(/\.arrow\[draggable="true"\]\{cursor:grab\}/.test(css) && /\.arbox\{/.test(css), 'reason: ar_css_missing');
  ok(/\.skform label\[hidden\]\{display:none\}/.test(css), 'reason: ar_key_row_shown_for_oauth');
}
// 工作台瘦身第 4 點:點樹上一項 ⇒ 只展開根到這一項那條路,其他收起
{
  const t0 = ws.indexOf('  function treePath(id) {'); ok(t0 > 0, 'reason: tree_path_found');
  const tb = { S: { tree: new Map([['r', { id: 'r' }], ['a', { id: 'a', parent: 'r' }], ['a1', { id: 'a1', parent: 'a' }], ['b', { id: 'b', parent: 'r' }]]) } }; vm.createContext(tb);
  vm.runInContext(ws.slice(t0, ws.indexOf('\n', t0)) + '\nthis.treePath = treePath;', tb);
  ok([...tb.treePath('a1')].sort().join(',') === 'a,a1,r' && [...tb.treePath('b')].sort().join(',') === 'b,r', 'reason: tree_path_wrong');
  ok(ws.includes("if (row) { S.sel = row.dataset.node; S.open = treePath(S.sel);"), 'reason: tree_select_keeps_others_open');
}

// 08de5 1345c3d358 IFACE-open-refused-why(Andy n=60:開席被擋頁面沒說原因):開席 session_error.why 與重開字詞同一張表;表外字詞寫「開不起來(字詞)」;補登換舊筆列「換掉 舊 → 新」
{
  const a = ws.indexOf("  const SP_FIX = "), b = ws.indexOf('  const RESET_PAGE = ', a);
  ok(a > 0 && b > a, 'reason: open_why_block_found');
  const box = {}; vm.createContext(box); vm.runInContext(ws.slice(a, b) + '\nthis.f = openWhy; this.T = OPEN_WHY;', box);
  const W15 = ['agy_version', 'grok_version', 'codex_version', 'copilot_version', 'brand_unrecognised', 'grok_user_setup', 'grok_compat_env', 'grok_safety_flags', 'copilot_safety_flags', 'agy_safety_flags', 'copilot_mcp', 'copilot_hooks', 'copilot_home', 'copilot_pin', 'agy_hooks', 'agy_mcp', 'agy_plugins'];
  ok(W15.every((w) => box.f(w) === box.T[w] && box.T[w].length > 8 && !box.T[w].includes('看 AIB 的紀錄')), 'reason: open_why_word_missing ' + W15.filter((w) => box.f(w) !== box.T[w]).join(','));
  ok(['agy_version', 'grok_version', 'codex_version', 'brand_unrecognised'].every((w) => box.f(w).includes('補登到開席設定')), 'reason: open_why_version_no_next_step');
  { const m = "agy would load 3 plugin(s) of the user's own: aib-auto-distill, aib.menu_pick, bad<b>; turn them off for agy first (agy plugin disable <name>) (agy_plugins)";
    ok(box.f('agy_plugins', m) === '這台的 Antigravity 會載入你自己的外掛:aib-auto-distill、aib.menu_pick;到 Antigravity 的設定頁關掉這些外掛' && box.f('agy_plugins') === box.T.agy_plugins && box.f('agy_plugins', 'no list here (agy_plugins)') === box.T.agy_plugins && box.f('agy_hooks', m) === box.T.agy_hooks && box.f('agy_plugins', 'x own: ' + Array.from({ length: 12 }, (_, i) => 'p' + i).join(', ') + '; y').split('、').length === 8 && !box.f('agy_plugins', m).includes('terminal'), 'reason: agy_plugins_names ' + box.f('agy_plugins', m)); }
  ok(box.f('new_gate_x') === '開不起來(new_gate_x)' && box.f('<b>x</b>') === '開不起來' && box.f(undefined) === '開不起來' && box.f('__proto__') === '開不起來(__proto__)' && box.f('constructor') === '開不起來(constructor)', 'reason: open_why_unknown_word ' + box.f('constructor'));
  ok(!ws.includes('看 AIB 的紀錄') && ws.includes("start_failed: '開不起來(AIB 沒說原因)'") && ws.includes("return Object.prototype.hasOwnProperty.call(W, r) ? W[r] : r ? openWhy(r) : '接回條件不合'; };"), 'reason: restart_why_not_using_table');
  ok(ws.includes("if (r.session_error && typeof r.session_error === 'object') note += ';席建好了但程式沒開起來:' + openWhy(r.session_error.why, r.session_error.message);") && ws.includes("g.ok = !(r.session_error && typeof r.session_error === 'object'); g.why = g.ok ? (se.state === 'pending' ? '排隊中' : '') : openWhy(r.session_error.why, r.session_error.message);"), 'reason: seat_open_session_error_unread');
  const s0 = ws.indexOf('  function spWould(d) {'), sb = { }; vm.createContext(sb); vm.runInContext(ws.slice(s0, ws.indexOf('\n  }\n', s0) + 4) + '\nthis.f = spWould;', sb);
  const R = sb.f({ would_add: [{ name: 'agy', path: '/opt/homebrew/bin/agy', signer: 'T', replaces: '/Users/x/.local/bin/agy', version: '1.5.19', was_version: '1.2.17' }, { name: 'grok', path: '/usr/local/bin/grok', signer: null }, { name: 'codex', path: '/p', replaces: 5, version: 7 }] });
  ok(R[0].replaces === '/Users/x/.local/bin/agy' && R[0].version === '1.5.19' && R[0].was === '1.2.17' && R[1].replaces === null && R[2].replaces === null && R[2].version === '', 'reason: sp_would_replaces_shape ' + JSON.stringify(R));
  ok(ws.includes("'<span class=\"spnosig\">⚠️ 只認安裝位置(這個平台沒有簽章可核)</span>'") && fs.readFileSync(path.join(__dirname, '..', 'dist', 'ws.css'), 'utf8').includes('.spnosig{color:var(--gold);font-weight:700;font-size:inherit}') && ws.includes("`<li>${w.replaces ? `🔁 換掉 ${esc(spName(w.name))}") && ws.includes("(w.replaces ? '換掉 ' + spName(w.name) + '(' + w.replaces"), 'reason: sp_would_replaces_not_drawn');
  ok(ws.includes(".filter((w) => !w.signer).map((w) => ['⚠️ ' + spName(w.name), '這一筆沒有簽章可核,只認安裝位置', true])"), 'reason: sp_nosig_not_on_confirm_card');
  { const i = ws.indexOf('  function seatWin(s) {'), body = ws.slice(i, ws.indexOf('\n  }\n', i));
    ok(body.includes("const rw = !(se && se.state === 'running') && typeof s.start_refused_why === 'string' && s.start_refused_why ? `<span class=\"srw\" role=\"note\">上次沒開起來:${esc(openWhy(s.start_refused_why))}</span>` : '';") && body.includes("${seatModeTag(s.mode)}${rw}${repoTag(s)}"), 'reason: seat_start_refused_why_not_shown'); }
}

// Andy 11-29 05:39「只改這個 左欄2個字」+ 05:41「這裡依照你的建議改成 模組」:左欄抬頭 = 功能(四語沿用原 func 譯字);欄裡那一塊抬頭 func = 模組;其他字不動
{
  const a = ws.indexOf('  const UI_W = {'), b = ws.indexOf('\n  };\n', a) + 5, box = {}; vm.createContext(box); vm.runInContext(ws.slice(a, b) + 'this.W = UI_W;', box);
  ok(JSON.stringify(['zh-TW', 'en', 'ja', 'ko'].map((l) => [box.W[l].col_l, box.W[l].func])) === '[["功能","模組"],["Features","Modules"],["機能","モジュール"],["기능","모듈"]]', 'reason: col_l_and_module_words');
  ok(JSON.stringify(['zh-TW', 'en', 'ja', 'ko'].map((l) => box.W[l].brand)) === '["AIB 多 AI 工作區","AIB Multi-AI Workspace","AIB マルチAIワークスペース","AIB 멀티 AI 워크스페이스"]' && fs.readFileSync(path.join(__dirname, '..', 'dist', 'index.html'), 'utf8').includes('<title>AIB 多 AI 工作區</title>') && !['index.html', 'contacts.html', 'saved.html', 'ws.js', 'app.js', 'saved.js'].some((n) => fs.readFileSync(path.join(__dirname, '..', 'dist', n), 'utf8').split('\n').filter((l) => !/^\s*(\/\/|\/\*)/.test(l)).join('\n').includes('多席工作台')), 'reason: brand_name_aib_workspace'); // Andy 05:42「AIB多AI工作區」、05:44「是,全改」
  ok(ws.includes("const lHeadCtrl = `<div class=\"box lcolhd\"><b>${esc(uiW('col_l'))}</b>") && !ws.includes('<b>左欄</b>') && ws.includes("return `<div class=\"bh\"><b>${esc(uiW('func'))}</b>${lBlkCtrl('host')}</div>"), 'reason: col_l_header_not_wired');
  // Andy 11-29 06:53(ebab8 轉):「全收 / 全開 / 回預設」四語照擬的做 ⇒ 左欄與事件欄抬頭列共六顆鈕讀字典,鈕上的字與滑過提示都是
  ok(JSON.stringify(['zh-TW', 'en', 'ja', 'ko'].map((l) => [box.W[l].fold_all, box.W[l].open_all, box.W[l].reset_lay])) === '[["全收","全開","回預設"],["Collapse all","Expand all","Reset"],["すべて閉じる","すべて開く","既定に戻す"],["모두 접기","모두 펼치기","기본값으로"]]', 'reason: fold_buttons_words');
  ok(['zh-TW', 'en', 'ja', 'ko'].every((l) => box.W[l].fold_all_t && box.W[l].open_all_t && box.W[l].reset_lay_t), 'reason: fold_buttons_tips_missing');
  ok((ws.match(/title="\$\{esc\(uiW\('fold_all_t'\)\)\}">\$\{esc\(uiW\('fold_all'\)\)\}<\/button>/g) || []).length === 2 && (ws.match(/title="\$\{esc\(uiW\('open_all_t'\)\)\}">\$\{esc\(uiW\('open_all'\)\)\}<\/button>/g) || []).length === 2 && (ws.match(/title="' \+ esc\(uiW\('reset_lay_t'\)\) \+ '">' \+ esc\(uiW\('reset_lay'\)\) \+ '<\/button>'/g) || []).length === 2 && !ws.includes('>全收</button>') && !ws.includes('>全開</button>') && !ws.includes('>回預設</button>'), 'reason: fold_buttons_not_wired');
}

// ebab8 11-29 06:06(n=61 Antigravity 429):result 行帶 why = provider_quota ⇒ 白話 + 官方頁鈕、這一回合的 stderr 收進細節;沒有 why / 表外字詞照舊
{
  const a = ws.indexOf('  const TURN_WHY = '), b = ws.indexOf('\n  }\n', ws.indexOf('  function outItems(seatId) {', a)) + 4;
  const L = (line, stream) => ({ type: 'session.output', occurred_at: '2026-11-29T06:05:0' + (L.n = (L.n || 0) + 1) + 'Z', payload: { line, stream: stream || 'stdout' } });
  const mk = (why) => { L.n = 0; const box = { S: { out: { s1: { items: [L('{"type":"system","subtype":"init"}'), L('error: Individual quota reached <b>', 'stderr'), L('AGY_ERROR: {"short_error":"RESOURCE_EXHAUSTED"}', 'stderr'), L(JSON.stringify(Object.assign({ type: 'result', is_error: true }, why ? { why } : {})))] } } },
      lastSession: () => ({ id: 's1' }), esc: (x) => String(x).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/"/g, '&quot;'), hhmm: () => '06:05', fullT: () => '06:05', tfs: () => '06:05', wkHtml: () => '', resText: () => '', seatById: () => ({ provider: 'agy' }), pvKey: (k) => k,
      ADD_BRANDS: [['agy', 'Antigravity', 'bg']], resetRow: (k, n) => `<rr ${k} ${n}>` };
    vm.createContext(box); vm.runInContext(ws.slice(a, b) + '\nthis.f = outItems;', box); return box.f('seat_1').map((r) => r.h).join('\n'); };
  const q = mk('provider_quota'), plain = mk(''), odd = mk('constructor');
  { L.n = 0; const box = { S: { out: { s1: { items: [L('old noise', 'stderr'), L('{"type":"result","is_error":true}'), L('quota line', 'stderr'), L('{"type":"result","is_error":true,"why":"provider_quota"}')] } } }, lastSession: () => ({ id: 's1' }), esc: (v) => String(v), hhmm: () => 'x', fullT: () => 'x', tfs: () => 'x', wkHtml: () => '', resText: () => '', seatById: () => ({ provider: 'agy' }), pvKey: (k) => k, ADD_BRANDS: [['agy', 'Antigravity', 'bg']], resetRow: () => '' };
    vm.createContext(box); vm.runInContext(ws.slice(a, b) + '\nthis.f = outItems;', box); const h2 = box.f('seat_1').map((r) => r.h).join('\n');
    ok(h2.includes('程式印的原始訊息(1 行)</summary><div class="wk err"><span>quota line</span>') && h2.indexOf('old noise') < h2.indexOf('<details'), 'reason: turn_quota_only_this_turn ' + h2); }
  { L.n = 0; const box = { S: { out: { s1: { items: [L('cut turn noise', 'stderr'), L('{"type":"system","subtype":"init"}'), L('quota line', 'stderr'), L('{"type":"result","is_error":true,"why":"provider_quota"}')] } } }, lastSession: () => ({ id: 's1' }), esc: (v) => String(v), hhmm: () => 'x', fullT: () => 'x', tfs: () => 'x', wkHtml: () => '', resText: () => '', seatById: () => ({ provider: 'agy' }), pvKey: (k) => k, ADD_BRANDS: [['agy', 'Antigravity', 'bg']], resetRow: () => '' };
    vm.createContext(box); vm.runInContext(ws.slice(a, b) + '\nthis.f = outItems;', box); const h3 = box.f('seat_1').map((r) => r.h).join('\n');
    ok(h3.includes('程式印的原始訊息(1 行)') && h3.indexOf('cut turn noise') < h3.indexOf('▶ 開始'), 'reason: turn_quota_cut_turn_not_mixed ' + h3); } // 3e53b N2
  ok(q.includes('<div class="ev bad">✗ Antigravity 帳號額度用完了(供應商回報);等重算或到官方頁處理 · 06:05</div><rr agy Antigravity>') && q.includes('<details class="wkraw"><summary class="wkraws">程式印的原始訊息(2 行)</summary><div class="wk err"><span>error: Individual quota reached &lt;b></span>') && !q.includes('這一回合出錯') && (q.match(/class="wk err"/g) || []).length === 2 && q.indexOf('<details') < q.indexOf('✗ Antigravity'), 'reason: turn_quota_plain_words ' + q.slice(0, 500));
  ok([plain, odd].every((h) => h.includes('✗ 這一回合出錯 · 06:05') && !h.includes('<details') && !h.includes('<rr') && (h.match(/class="wk err"/g) || []).length === 2), 'reason: turn_error_without_why_unchanged');
}

// 08de5 0d2bf29e8a(ebab8 05:54 派工、Andy 05:52「模型數字還是沒出現」):/version models[] 的 seen_id ⇒ 下拉「opus · claude-opus-5-5」;沒開過就沒有(不猜);source seen 的列寫 id
{
  const l = ws.split('\n').find((x) => x.includes('      const ms = p && Array.isArray(p.models)')), mr = ws.split('\n').find((x) => /^  const MODEL_RE = /.test(x));
  const box = { p: { models: [{ id: 'opus', label: 'Opus(內建別名)', source: 'alias', seen_id: 'claude-opus-5-5', seen_at: 'x' }, { id: 'sonnet', label: 'sonnet', source: 'alias' }, { id: 'haiku', label: 'haiku', seen_id: 'haiku' }, { id: 'fable', label: 'fable', seen_id: 'x<b>' }, { id: 'grok-4.2', label: 'ignored label', source: 'seen', seen_at: 'y' }] } };
  vm.createContext(box); vm.runInContext(mr + '\n' + l + '\nthis.ms = ms;', box);
  ok(JSON.stringify(box.ms.map((m) => m.label)) === '["Opus · claude-opus-5-5","sonnet","haiku","fable","grok-4.2"]', 'reason: model_seen_id_label ' + JSON.stringify(box.ms.map((m) => m.label)));
  ok(JSON.stringify(box.ms.map((m) => m.used)) === '[false,false,false,false,true]', 'reason: model_seen_row_marked_used');
}

// Andy 11-29 05:52「所有的ai logo 都跑位了」:品牌分頁鈕 flex 垂直置中、⊘ / 圖 / 字同中線;方框四邊同寬同色、固定 20px(不再只換右框色)
{
  const css = fs.readFileSync(path.join(__dirname, '..', 'dist', 'ws.css'), 'utf8'), last = (sel) => { const i = css.lastIndexOf(sel + '{'); return i < 0 ? '' : css.slice(i, css.indexOf('}', i)); };
  ok(css.includes('.lg.bc,.lg.bx,.lg.bg,.lg.bk,.lg.bp,.lg.bn{background:#0c0d10;border-color:rgba(255,255,255,.18);border-radius:50%;aspect-ratio:1 / 1;box-sizing:border-box}') && css.includes('.apmav.lg{width:26px;height:26px;border-radius:50%;') && !/\.lg[^{]*\{[^}]*border-radius:(6|8)px/.test(css.replace(/\.lg \.oldb\{[^}]*\}/, '')), 'reason: avatar_round_again'); // Andy 05:56「我們明明是圓的」
  { const vis = (n) => fs.readFileSync(path.join(__dirname, '..', 'dist', n), 'utf8').split('\n').filter((l) => !/^\s*(\/\/|\/\*)/.test(l)).map((l) => l.replace(/\/\/ .*$/, '')).join('\n');
    ok(['saved.html', 'saved.js', 'ws.js', 'index.html'].every((n) => !vis(n).includes('工作台')) && vis('saved.html').includes('回工作區') && vis('ws.js').includes("progStart('打開工作區'"), 'reason: workspace_short_name'); } // Andy 05:54「名稱同意一起修正」
  // Andy 06:12「整個對話與設定的 AI logo 都跑掉了」(ebab8 MEASURE-logo-n61b:codex 圖 28.2×36、偏 3px、外環 30×34.8):圖一律框內全幅絕對置中(寬 = 高、不超過框),各家只差內距;品牌框與頭像外環固定正方
  ok(css.includes('.lg .lgi{position:absolute;inset:0;width:100%;height:100%;max-width:100%;max-height:100%;box-sizing:border-box;padding:18%;object-fit:contain;display:block;pointer-events:none}') && !/\.lgi[^{}]*\{[^}]*(width|height):(?!100%)[^;}]*[;}]/.test(css.replace(/max-(width|height):100%/g, '')) && !/\.lgi[^{}]*\{[^}]*max-width:none/.test(css), 'reason: brand_img_fills_box_square');
  ok(css.includes('border-radius:50%;aspect-ratio:1 / 1;box-sizing:border-box}') && css.includes('.pp .ppi:not(:hover):not(:focus-within){width:30px;height:30px;box-sizing:border-box;overflow:hidden}') && css.includes('.pp .ppi .lg.bc,.pp .ppi .lg.bx,.pp .ppi .lg.bg,.pp .ppi .lg.bp,.pp .ppi .lg.bn{border-color:transparent}'), 'reason: avatar_ring_square_single');
  ok(last('.adlg .aptabs button').includes('display:inline-flex;align-items:center;justify-content:center;gap:6px') && last('.adlg .aptabs button.off::before').includes('content:"⊘";') && last('.aptabs .lg.sm,.seg .lg').includes('width:20px;height:20px;margin:0;padding:0;vertical-align:middle;border:1px solid rgba(255,255,255,.18)'), 'reason: brand_tab_logo_centered');
}

// 08de5 f581e82143 seat.model_seen:抬頭「品牌 開席選的 · 實際模型」,相同只一次;null / 怪名字照舊
{
  const a = ws.indexOf('  const modelSeen = (s) =>'), b = ws.indexOf('\n', ws.indexOf('  const modelText = (s) =>', a)) + 1;
  const box = {}; vm.createContext(box); vm.runInContext(ws.slice(a, b) + 'this.f = modelText;', box);
  ok(box.f({ provider: 'claude', model: 'opus', model_seen: 'claude-opus-5-5' }) === 'Claude opus · claude-opus-5-5' && box.f({ provider: 'codex', model: 'gpt-6.1-sol', model_seen: 'gpt-6.1-sol' }) === 'Codex gpt-6.1-sol' && box.f({ provider: 'grok', model: null, model_seen: null }) === 'Grok' && box.f({ provider: 'claude', model_seen: 'x<b>y' }) === 'Claude' && box.f({ provider: 'claude', model_seen: 'a'.repeat(65) }) === 'Claude' && box.f({ provider: 'codex', model_seen: 'gpt-6 (high)/x_1' }) === 'Codex · gpt-6 (high)/x_1' && box.f({ provider: 'agy' }) === 'Antigravity' && box.f({ provider: 'newai', model: 'm1' }) === 'Newai m1' && box.f({ provider: 'constructor' }) === 'Constructor', 'reason: model_seen_text ' + box.f({ provider: 'claude', model: 'opus', model_seen: 'claude-opus-5-5' }));
}

// Andy 11-27 21:0x–21:3x(f163c REVIEW-evdq-3792bd21 N1):AI 登入卡 — 每家自己的瀏覽器鍵、預設收合、收合固定兩格、沒寫重置時間的 100% 也算滿;節省時間「設定」鈕在看板左邊
{
  const a = ws.indexOf('  const ACU_ENGINE'), b = ws.indexOf('\n  }\n', ws.indexOf('function aiLoginHtml')) + 4;
  ok(a > 0 && b > a, 'reason: acu_block_found');
  const now = Math.floor(Date.now() / 1000), iso = (s) => new Date((now - s) * 1000).toISOString();
  const LS = { 'aib.ws.rlBrowser': 'chrome', 'aib.ws.rlBrowser.codex': 'firefox' };
  const box = { S: { acu: { rows: [
      { engine: 'claude', window: '5h', tier: 'shared', status: 'ok', used_pct: 100, resets_at: null, observed_at: iso(60) },
      { engine: 'claude', window: '7d', tier: 'shared', status: 'ok', used_pct: 2, resets_at: now + 86400, observed_at: iso(60) },
      { engine: 'grok', window: '7d', tier: 'shared', status: 'ok', used_pct: 100, resets_at: null, observed_at: iso(40 * 3600) } ] }, acuAt: Date.now(),
      rlList: [{ id: 'firefox', name: 'Firefox' }, { id: 'chrome', name: 'Chrome' }], seats: [], ftab: 'x' },
    esc: (x) => String(x), localStorage: { getItem: (k) => (k in LS ? LS[k] : null) }, act: async () => null, render: () => 0,
    RELOG_NAME: { claude: 'Claude', codex: 'Codex', grok: 'Grok', copilot: 'Copilot' },
    evFoldBtn: (attr, id, fold, cls) => `<button type="button" class="${cls}" ${attr}="${id}" aria-expanded="${!fold}"></button>`,
    relogHtml: (pv) => `<button type="button" class="k g" data-relogin="${pv}" title="在瀏覽器登入 ${box.RELOG_NAME[pv]}">登入 ${box.RELOG_NAME[pv]}</button>` };
  vm.createContext(box); vm.runInContext(ws.slice(a, b) + '\nthis.f = aiLoginHtml; this.now = rlBrowserNow;', box);
  const h = box.f();
  ok(box.now('claude') === 'chrome' && box.now('codex') === 'firefox' && box.now('gemini') === 'chrome', 'reason: acu_browser_per_ai_or_old_key_lost');
  ok(['claude', 'codex', 'gemini', 'copilot', 'grok'].every((k) => h.includes(`data-rlbrowser="${k}"`)), 'reason: acu_browser_pick_missing');
  ok(!/class="acc open"/.test(h) && (h.match(/class="acsum"/g) || []).length === 5 && !h.includes('class="acl '), 'reason: acu_not_folded_by_default');
  ok((h.match(/class="acq/g) || []).length === 10, 'reason: acu_folded_not_two_slots_each');
  ok(/data-acuopen="claude"[^]*?已達上限/.test(h), 'reason: acu_full_without_reset_not_full');
  ok(/<span class="acq st"[^>]*><i>每週<\/i>/.test(h.slice(h.indexOf('data-acuopen="grok"'))), 'reason: acu_stale_not_grey');
  ok(h.includes('>重綁</button>') && !h.includes('>登入 Claude</button>'), 'reason: acu_relogin_label');
  box.S.relog = { provider: 'claude', done: true, bad: true, msg: '沒送出:409' }; { const hn = box.f(), c0 = hn.slice(hn.indexOf('data-acuopen="claude"'), hn.indexOf('data-acuopen="codex"'));
    ok(/<\/div><div class="acnote bad" role="alert">沒送出:409<\/div><div class="acsum">/.test(c0) && !/acbtn">[^]*?沒送出/.test(c0.split('class="acnote')[0]), 'reason: acu_relog_msg_not_card_line ' + c0.slice(-300)); }
  box.S.relog = null; box.loginNo = (pv) => (pv === 'codex' ? '預覽版不開瀏覽器登入' : ''); { const hn = box.f(); ok(/data-acuopen="codex"[^]*?<div class="acnote">OAuth 登入先不能用:預覽版不開瀏覽器登入<\/div>/.test(hn) && (hn.match(/class="acnote/g) || []).length === 1, 'reason: acu_login_not_allowed_no_note'); }
  box.loginNo = undefined;
  box.S.acuOpen = { claude: true }; const h2 = box.f();
  ok(/class="acc open"/.test(h2) && h2.includes('class="acl '), 'reason: acu_open_not_drawn');
  { // Andy 11-29 05:04 宮格(ebab8 05:1x):一格 = 品牌圖 + 燈(色 + 字形)+ 名字 + 5 小時 %;沒有向下箭頭;點了在宮格下方展開同時一家;滑過 / focus 小卡
    Object.assign(box, { ivGet: () => 'grid', ivPage: (t, c) => ({ items: c, nav: '' }), ivGridCls: () => 'icgrid c4', ivHtml: () => '', brandBox: (k) => `<i data-bb="${k}"></i>`, arHm: () => 'HH:MM',
      ddHtml: (k, a, it) => `<dd data-k="${k}" aria-label="${a}">${it.map((o) => o.v + (o.sel ? '*' : '')).join(',')}</dd>` });
    box.S.acuGrid = null; box.S.acuOpen = {}; const g = box.f();
    const tiles = g.match(/<button type="button" class="acgt [^"]*" data-acgt="[a-z]+"/g) || [];
    ok(tiles.length === 5 && !g.includes('id="acgx"') && !g.includes('data-acuopen') && !g.includes('<select') && !g.includes('evfold') && !g.includes('class="acq'), 'reason: login_grid_tiles_only ' + tiles.join('|'));
    const tc = g.slice(g.indexOf('data-acgt="claude"'), g.indexOf('data-acgt="codex"'));
    ok(/<button type="button" class="acgt full" data-acgt="claude" aria-expanded="false" aria-controls="acgx" aria-label="Claude;已達上限;5 小時 100%;每週 2% · \d\d:\d\d 重算">/.test(g) && tc.includes('<span class="acgd full" aria-hidden="true">!</span>') && tc.includes('<span class="acgp">100%</span>') && tc.includes('<i data-bb="claude"></i>'), 'reason: login_grid_tile_full ' + tc.slice(0, 400));
    const tg = g.slice(g.indexOf('data-acgt="gemini"'), g.indexOf('data-acgt="copilot"'));
    ok(tg.includes('<b class="acgn">Antigravity</b>') && tg.includes('<span class="acgd none" aria-hidden="true">○</span>') && tg.includes('<span class="acgp">—</span>') && tg.includes('<span>Antigravity(Google · Gemini 模型)</span>') && !g.includes('>Gemini<'), 'reason: login_grid_antigravity_name');
    box.loginNo = (pv) => (pv === 'codex' ? '預覽版不開瀏覽器登入' : ''); box.S.acuGrid = 'codex'; const g2 = box.f(); box.loginNo = undefined;
    const det = g2.slice(g2.indexOf('<div class="acgx" id="acgx"'));
    ok(g2.includes('data-acgt="codex" aria-expanded="true"') && det.startsWith('<div class="acgx" id="acgx" role="region" aria-label="Codex 詳情">') && det.includes('<div class="acnote">OAuth 登入先不能用:預覽版不開瀏覽器登入</div>') && !g2.slice(0, g2.indexOf('<div class="acgx"')).includes('acnote') && det.includes('<dd data-k="rlb:codex" aria-label="Codex 重綁用的瀏覽器">page,firefox*,chrome</dd>') && det.includes('>重綁</button>') && (g2.match(/id="acgx"/g) || []).length === 1, 'reason: login_grid_detail_below ' + det.slice(0, 500));
    box.S.relog = { provider: 'grok', done: true, bad: true, msg: 'x' }; box.S.acuGrid = null; const g3 = box.f(); box.S.relog = null;
    ok(g3.includes('class="acgt relog" data-acgt="grok"') && g3.slice(g3.indexOf('data-acgt="grok"')).includes('<span class="acgd relog" aria-hidden="true">↻</span>'), 'reason: login_grid_relog_shape');
    box.ivGet = () => 'list'; ok(box.f().includes('data-acuopen="claude"'), 'reason: login_list_unchanged');
    ok(ws.includes("const gt = x.closest('[data-acgt]'); if (gt) { const k = gt.dataset.acgt; S.acuGrid = S.acuGrid === k ? null : k;") && ws.includes("if (key.startsWith('rlb:')) { const pv = key.slice(4); if (!['claude', 'codex', 'gemini', 'copilot', 'grok'].includes(pv)) return; S.rlBrowser[pv] = String(v);"), 'reason: login_grid_click_wired');
    const css2 = fs.readFileSync(path.join(__dirname, '..', 'dist', 'ws.css'), 'utf8');
    ok(css2.includes('.acgn{max-width:100%;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;') && css2.includes('.acgp{font-variant-numeric:tabular-nums;white-space:nowrap;') && css2.includes('@media (hover:hover){.acgt:hover .acgtip{display:flex}}') && css2.includes('.acgt:focus-visible .acgtip{display:flex}'), 'reason: login_grid_css_no_overflow');
  }
  const th = ws.slice(ws.indexOf('function timeSavedHtml'), ws.indexOf('function timeSavedHtml') + 900);
  ok(th.indexOf('data-tsset="1"') > 0 && th.indexOf('data-tsset="1"') < th.indexOf('href="saved.html"'), 'reason: ts_settings_not_left_of_board');
  ok(ws.includes("wrap('ts', timeSavedHtml() + (S.tsSetOpen ? tsSet() : ''))") && !ws.includes("wrap('tier', tierHtml())"), 'reason: ts_and_tier_not_one_card');
  const css = fs.readFileSync(path.join(__dirname, '..', 'dist', 'ws.css'), 'utf8');
  ok(ws.includes('data-lmin="1"') && ws.includes('data-lmin="0"') && ws.includes('lcol-rail') && ws.includes('data-lrailgo=') && ws.includes("localStorage.getItem('aib.l.min')"), 'reason: lcol_min_rail_missing');
  ok(ws.includes('data-rmin="1"') && ws.includes('data-rmin="0"') && ws.includes('rcol-rail') && ws.includes("localStorage.getItem('aib.r.min')"), 'reason: rcol_min_rail_missing');
  ok(css.includes('.upper.lmin{grid-template-columns:minmax(38px,0fr)') && css.includes('.upper.rmin{grid-template-columns:minmax(0,.92fr) minmax(0,1.7fr) minmax(38px,0fr)}') && css.includes('transition:grid-template-columns') && css.includes('.col-rail{'), 'reason: col_min_css_missing');
  ok(ws.includes('data-layedit="1"') && ws.includes('data-laycols=') && ws.includes('data-layreset="1"') && ws.includes('data-laydrag=') && css.includes('.upper.cols-2') && css.includes('.upper.cols-4') && css.includes('.laybar{'), 'reason: layout_edit_missing');
  // f163c N1 + N3: 行為測試 (laySetCols / layMove / layIsDef / lMin / rMin) 與 add_host 窄條備援
  ok(ws.includes("add_host: { to: ['[data-lrailgo=\"host\"]', '[data-srvnew=\"1\"]'] }") && !/add_host: \{ to: \[[^\]]*thopen/.test(ws), 'reason: add_host_rail_fallback_missing');
  {
    const sL = ws.indexOf('  const lMin ='), eL = ws.indexOf('  const fOrder =');
    const LS = {};
    const boxL = {
      S: {},
      localStorage: { getItem: (k) => (k in LS ? LS[k] : null), setItem: (k, v) => { LS[k] = String(v); } },
      render: () => 0,
    };
    vm.createContext(boxL); vm.runInContext(ws.slice(sL, eL) + '\nthis.g=layGet;this.sc=laySetCols;this.mv=layMove;this.def=layIsDef;this.bar=layBarHtml;this.lm=lMin;this.rm=rMin;', boxL);
    ok(boxL.def() === true && boxL.g().cols === 3, 'reason: lay_default_3cols');
    boxL.sc(4); ok(boxL.g().cols === 4 && boxL.g().slots.length === 4 && boxL.g().slots[3].length === 0, 'reason: lay_set_4cols');
    boxL.mv('host', 3, null); ok(boxL.g().slots[3].includes('host') && !boxL.g().slots[0].includes('host'), 'reason: lay_move_cross_col');
    boxL.sc(2); ok(boxL.g().cols === 2 && boxL.g().slots.flat().length === 4, 'reason: lay_shrink_2cols_keeps_all_panels');
    boxL.S.lay = null; LS['aib.ws.lay'] = JSON.stringify({ cols: 3, slots: [['bogus', 'tree', 'tree'], ['ctr'], ['ev']] });
    const san = boxL.g();
    ok(san.slots.flat().length === 4 && !san.slots.flat().includes('bogus') && san.slots[0].includes('host'), 'reason: lay_bad_ls_sanitized');
    boxL.S.layEdit = true; ok(boxL.bar().includes('data-laycols="2"') && boxL.bar().includes('data-layreset="1"'), 'reason: lay_bar_controls');
    ok(boxL.lm() === false && boxL.rm() === false, 'reason: lr_min_default_false');
    // f163c L2: 左欄展開時 add_host 指 [data-thopen="1"]；收起時指 [data-lrailgo="host"]
    let isMin = false;
    const mkNode = (visFn) => ({ nodeType: 1, visFn, getBoundingClientRect: () => ({ width: 40, height: 20 }), getAttribute: () => null, disabled: false, get parentElement() { return null; } });
    const nTh = mkNode(() => !isMin), nRail = mkNode(() => isMin), nFade = { nodeType: 1, fade: true, getBoundingClientRect: () => ({ width: 40, height: 20 }), getAttribute: () => null, disabled: false, get parentElement() { return null; } };
    const boxG = {
      document: { querySelector: (s) => (s === '[data-srvnew="1"]' ? nTh : s === '[data-lrailgo="host"]' ? nRail : s === '.adlg.ap' ? nFade : null) },
      getComputedStyle: (n) => (n && n.fade ? { display: 'block', visibility: 'visible', opacity: '0', pointerEvents: 'none' } : n && n.visFn && !n.visFn() ? { display: 'flex', visibility: 'hidden', opacity: '0', pointerEvents: 'none' } : { display: 'flex', visibility: 'visible', opacity: '1', pointerEvents: 'auto' }),
      GUIDE_GO: { add_host: { to: ['[data-lrailgo="host"]', '[data-srvnew="1"]'] } },
    };
    const sGp = ws.indexOf('  function guidePick('), eGp = ws.indexOf('  function guideBlocked(');
    vm.createContext(boxG); vm.runInContext(ws.slice(sGp, eGp) + '\nthis.pick=guidePick;this.has=gHas;', boxG);
    isMin = false; ok(boxG.pick(boxG.GUIDE_GO.add_host.to, boxG.has, false) === '[data-srvnew="1"]', 'reason: add_host_expanded_must_pick_srvnew');
    isMin = true; ok(boxG.pick(boxG.GUIDE_GO.add_host.to, boxG.has, false) === '[data-lrailgo="host"]', 'reason: add_host_collapsed_must_pick_rail');
    ok(boxG.has('.adlg.ap').ok === true, 'reason: gHas_must_allow_fadein_opacity_zero');
  }
  // §A + §D 外掛資訊與主機優化鈕靜態與 VM 驗證
  ok(ws.includes('data-plgdet=') && ws.includes('data-iccopy=') && ws.includes("p.builtin === true"), 'reason: plg_info_missing');
  ok(ws.includes('data-optopen="perf:temp"') && ws.includes('data-optopen="perf:mem"') && ws.includes('data-optopen="clean:disk"') && ws.includes('空間要 7 天後才真的空出來') && ws.includes('data-opttrash="1"'), 'reason: host_opt_ui_missing');
  ok(ws.includes("{ kind: 'lower', id: it.rawId }") && ws.includes('{ ids: pickedItems.map((it) => String(it.id)) }') && ws.includes("fingerAct('clean_empty', {}"), 'reason: opt_apply_payload_shape');
  {
    const sIc = ws.indexOf('  const icObj ='), eIc = ws.indexOf('\n  function ', ws.indexOf('  function icHtml('));
    const sA = ws.indexOf('  const PLG_RUNS ='), eA = ws.indexOf('  const MKT_ERR =');
    const sTh = ws.indexOf('  function themeCardRow('), eTh = ws.indexOf('  // Andy 11-27 22:0x:Skill');
    const boxP = {
      S: { plg: { r: { state: 'ok', plugins: [
        { name: 'third-ez2', version: '1.0.0', developer: 'Ez2', builtin: false, on: true, runs: 'ok', summary: 'test', platforms: ['macos'], permissions: [{ word: 'files.delete.listed', known: true }, { word: 'x.y', known: false }], homepage: 'https://example.com', updated: '2026-11-27' },
        { name: 'disk-clean', version: '0.1.0', developer: 'Ez2', builtin: true, on: true, runs: 'builtin', summary: 'clean' },
        { name: 'perf-thermal', version: '0.1.0', developer: 'Ez2', builtin: true, on: false, runs: 'off', summary: 'perf' },
        { name: 'card-plg', version: '2.0.0', developer: 'Ez2', builtin: false, paid: true, on: true, runs: 'ok', card: { kind: 'plugin', name: 'card-plg', author: { title: { 'zh-TW': '卡片外掛' }, summary: { 'zh-TW': '統一卡片測試<s>x</s>' }, source_url: 'https://example.com/p', permissions: [{ word: 'foo.bar', known: false }] }, measured: { source: { type: 'git', host: 'github.com', repo: 'o/r' } } } },
        { name: 'bad-plg', version: '1.0.0', developer: 'X', builtin: false, on: false, runs: 'off', card: { kind: 'plugin', name: 'bad-plg', refused: 'front_matter_key:allowed-tools', author: { title: { en: 'Bad Plg' } } } }
      ] } }, plgDet: { 'third-ez2': true, 'card-plg': true }, theme: 'gold', thTab: 'on', thDet: { 'th-card': true },
        themeCards: [{ id: 'th-card', on: true, card: { kind: 'theme', name: 'th-card', author: { title: { 'zh-TW': '金箔佈景' }, summary: { 'zh-TW': '<s>t</s>' }, source_url: 'https://example.com/t' } } }] },
      hasAct: () => true, esc: (x) => String(x).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c])), askLang: () => 'zh-TW', render: () => 0, act: async () => ({}), fingerAct: async () => ({}), FP_SEE: 'see',
      subTabsHtml: () => '', uiW: () => 'tip', THEMES: [['gold', '金色']], localStorage: { getItem: () => null, setItem: () => {} },
    };
    vm.createContext(boxP); vm.runInContext(ws.slice(sIc, eIc) + '\n' + ws.slice(sTh, eTh) + '\n' + ws.slice(sA, eA) + '\nthis.f = pluginsHtml; this.on = plgOn; this.th = themeHtml;', boxP);
    const hp = boxP.f('on'), hOff = boxP.f('off'), hTh = boxP.th();
    ok(hp.includes('third-ez2') && !hp.includes('third-ez2<span class="tag">內建</span>'), 'reason: A2_third_party_Ez2_must_not_get_builtin_badge');
    ok(hp.includes('disk-clean<span class="tag">內建</span>') && hp.includes('✅ 開著') && boxP.on('disk-clean'), 'reason: builtin_runs_must_render_open');
    ok(hp.includes('外掛說它需要') && hp.includes('未知') && hp.includes('data-iccopy="https://example.com"') && !hp.includes('<a href="https://example.com"'), 'reason: plg_detail_perm_or_copy_link');
    ok(hp.includes('<span class="ict">卡片外掛<span class="icfrom">github.com/o/r</span></span>') && hp.includes('2.0.0 · Ez2 · 付費') && hp.includes('data-iccopy="https://example.com/p"') && hp.includes('未知(foo.bar)'), 'reason: plg_itemcard_missing');
    ok(hOff.includes('perf-thermal<span class="tag">內建</span>') && hOff.includes('之後開的行程不再降優先級') && !hOff.includes('已還原'), 'reason: perf_off_note_or_builtin_badge');
    ok(hOff.includes('❌ 不能啟用') && hOff.includes('開頭有不准的設定 allowed-tools') && /data-plgset="bad-plg"[^>]*disabled/.test(hOff), 'reason: plg_itemcard_refused_must_disable');
    ok(hTh.includes('data-theme="gold"') && hTh.includes('<span class="ict">金箔佈景</span>') && hTh.includes('data-iccopy="https://example.com/t"'), 'reason: theme_itemcard_missing');
    ok(hp.includes('data-icview="ext:list"') && hp.includes('data-icview="ext:grid"') && hp.includes('icon k-plugin') && hTh.includes('data-icview="theme:grid"'), 'reason: plg_s11_icon_grid_missing');
    boxP.S.iv = { ext: 'grid', theme: 'grid' }; boxP.S.plgPick = 'card-plg'; boxP.S.thPick = 'th-card';
    const hpG = boxP.f('on'), hThG = boxP.th();
    ok(/<div class="icgrid c[234]">/.test(hpG) && hpG.includes('data-plgcard="card-plg"') && hpG.includes('icon k-plugin big') && hpG.includes('<div class="icdet">') && !hpG.includes('<s>x</s>'), 'reason: plg_grid_render_missing');
    ok(/<div class="icgrid c[234]">/.test(hThG) && hThG.includes('data-thcard="th-card"') && hThG.includes('<div class="icdet">') && !hThG.includes('<s>t</s>'), 'reason: theme_grid_render_missing');
    // f163c L1 + N1-N4: 實跑 fpcOpen 與 optHtml / optErr / clean_empty 閘門
    const sF = ws.indexOf('  const FP_WHAT = {'), eF = ws.indexOf('  const FPC = {');
    const fpBox = {
      S: { opt: { kind: 'clean', items: [{ id: 'c1', path: '/tmp/a', bytes: 2048 }, { id: 'c2', path: '/tmp/b', bytes: 1024 }], trash: { items: 2, bytes: 3072 } } },
      FPC: { cur: null, hide: 0 }, optSize: (b) => Math.round(b / 1024) + ' KB', render: () => 0, setTimeout: () => 0, clearTimeout: () => 0, fpPairCode: async () => '4554', FP_CODE_RE: /^[0-9A-F]{4}$/, fpcPaint: () => 0,
    };
    const fpcAt = ws.indexOf('  function fpcOpen('), fpcEnd = ws.indexOf('\n  }\n', fpcAt) + 4;
    vm.createContext(fpBox); vm.runInContext(ws.slice(sF, eF) + '\nconst FPC={cur:null,hide:0};\n' + ws.slice(fpcAt, fpcEnd) + '\nthis.fw=FP_WHAT;this.fpc=fpcOpen;this.FPC=FPC;', fpBox);
    fpBox.fpc('clean_apply', { ids: ['c1', 'c2'] }, { ticket: 'ot_1', code: '4554' }, Date.now() + 60000);
    ok(fpBox.FPC.cur && fpBox.FPC.cur.what.includes('垃圾桶') && fpBox.FPC.cur.lines.some((r) => r[1].includes('2 條') && r[1].includes('3 KB')) && fpBox.FPC.cur.lines.some((r) => r[1].includes('/tmp/a')) && fpBox.FPC.cur.lines.some((r) => r[1].includes('7 天後才空出') && r[1].includes('可救回')), 'reason: fpcOpen_clean_apply_missing');
    fpBox.fpc('clean_empty', {}, { ticket: 'ot_2', code: '1234' }, Date.now() + 60000);
    ok(fpBox.FPC.cur && fpBox.FPC.cur.lines.some((r) => r[1].includes('不能救回')), 'reason: fpcOpen_clean_empty_missing');
    fpBox.fpc('perf_apply', { items: [{ kind: 'lower', id: 's1' }, { kind: 'collect', seat: 'fc7f9' }] }, { ticket: 'ot_3', code: 'ABCD' }, Date.now() + 60000);
    ok(fpBox.FPC.cur && fpBox.FPC.cur.lines.some((r) => r[1].includes('降優先級 1 個') && r[1].includes('@fc7f9')), 'reason: fpcOpen_perf_apply_missing');
    ok(ws.includes("const canEmpty = hasAct('clean_empty') === true") && ws.includes('e.body && e.body.reason') && ws.includes("it.done ? '已降優先級'") && ws.includes("'seats.close.idle'") && !ws.includes("'ci.skipstop'") && ws.includes("trash_changed: '垃圾桶內容變了,請重新確認'"), 'reason: opt_n2_n3_n4_or_perm_missing');
    // 拖曳把手六點改純 CSS 2x3 點陣，ws.js 不再有 ⋮⋮ 字元
    ok(!ws.includes('⋮⋮') && css.includes('.evdrag::before') && css.includes('background-size:4px 4px'), 'reason: drag_dots_must_not_use_char');
    // 訊息泡泡 @ 與 @all 選單 @ 共用 --lg-sm 且去掉 .allg 外圓框
    ok(css.includes('--lg-sm:15px') && css.includes('.lg.sm{width:var(--lg-sm);height:var(--lg-sm)') && css.includes('.at{color:var(--gold2);font-weight:700;display:inline-grid;place-items:center;width:var(--lg-sm);height:var(--lg-sm);font-size:var(--lg-sm)') && css.includes('.atpop .allg{background:none;border:0;border-radius:0;color:var(--gold2);font-weight:700;font-size:var(--lg-sm);line-height:1}'), 'reason: at_size_must_match_lg_sm');
    // 收合鈕 .evfold 共用 inline SVG 折角箭頭，收合語意文字箭頭 = 0
    {
      const codeOnly = ws.split('\n').filter((ln) => !/HEAT_GAP|wkst|DOING\(c\)|^\s*\/\//.test(ln) && !ln.includes("replace(/^▸") && !ln.includes('別的收起(▸')).join('\n');
      ok(!/[▴▾▸▲▼]/.test(codeOnly) && css.includes('.evfold{display:inline-flex;align-items:center;justify-content:center;width:28px;height:28px') && css.includes('.evdrag{display:inline-flex;align-items:center;justify-content:center;width:28px;height:28px') && css.includes('.evfold svg,.evchv svg{display:block;transition:transform .15s ease}') && ws.includes('const evFoldBtn ='), 'reason: evfold_no_text_arrows');
    }
    // 清理發版殘留: old_release 類別與 9 個略過白話原因
    {
      const cSrc = ws.slice(ws.indexOf('  const CLEAN_WHY ='), ws.indexOf('  const plgOn ='))
        + '\n' + ws.slice(ws.indexOf('  const clChv ='), ws.indexOf('  async function clLoad(')) // 清理分頁四級(fc7f9 cleanlog)的 helper
        + '\n' + ws.slice(ws.indexOf('  function optHtml()'), ws.indexOf('  const PLG_ICON ='));
      const cBox = { S: { opt: null }, esc: (s) => String(s == null ? '' : s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c])), optSize: (b) => `${b} B`, hasAct: () => true, Array, Number, String, Math };
      vm.createContext(cBox);
      vm.runInContext(cSrc + '\nthis.CLEAN_WHY = CLEAN_WHY; this.optHtml = optHtml;', cBox);
      ok(cBox.CLEAN_WHY.old_release === 'AIB 舊版殘留', 'reason: clean_old_release_why_missing');
      const skips = ['running', 'service', 'rollback_newest', 'no_rollback_verified', 'rollback_unknown', 'update_running', 'newest', 'listed', 'previews_unreadable'];
      cBox.S.opt = {
        kind: 'clean', src: 'disk', loading: false, err: '', msg: '', busy: false,
        items: [{ id: '1', path: '/tmp/aibd.bak-1', bytes: 1024, why: cBox.CLEAN_WHY.old_release }],
        picks: { '1': true },
        skipped: skips.map((r, i) => ({ path: `/tmp/k${i}`, reason: r })),
        trash: { items: 0, bytes: 0 }, ciAll: true, skipOpen: true, // ebab8 19:38 略過清單預設收著 ⇒ 這裡打開看字
        // Andy 15:1x:每條收合，原因在細節裡 ⇒ 全部展開再看字
      };
      const h = cBox.optHtml();
      ok(h.includes('AIB 舊版殘留') && h.includes('正在用') && h.includes('開機自動啟動指的那支') && h.includes('留著當退版') && h.includes('沒有驗得過簽章的備份，先不清') && h.includes('無法確認哪一份可退版，先不清') && h.includes('正在換版') && h.includes('最新一份留著') && h.includes('預覽還在清單上') && h.includes('預覽清單讀不到，先不清'), 'reason: clean_old_release_words_missing');
      { // ebab8 19:38 Andy n=55 截圖:略過那段預設一行摘要、點開才列;每筆一行、原因白話不印碼;Windows 那句只在 Windows;掃描中有進度就畫進度條
        const dBox = Object.assign({}, cBox, { S: { opt: null, version: { os: 'macos' } } }); vm.createContext(dBox);
        vm.runInContext(cSrc + '\nthis.optHtml = optHtml;', dBox);
        const base = { kind: 'clean', src: 'disk', loading: false, err: '', msg: '', busy: false, items: [], picks: {}, trash: null, winUnmeasured: true,
          skipped: [{ path: '/v/copilot/1.0.2', reason: 'current' }, { path: '/w/target', reason: 'too_big_not_measured' }, { path: '/x/y', reason: 'zz_new_code' }, { path: '/r/1', reason: 'recent' }] };
        dBox.S.opt = Object.assign({}, base); const c0 = dBox.optHtml();
        ok(c0.includes('data-clskip="1" aria-expanded="false">略過 4 項 · 點開看原因') && !c0.includes('/v/copilot/1.0.2') && !c0.includes('正在用的版本') && !c0.includes('Windows 目前僅量測'), 'reason: cl_skip_folded_mac ' + c0.slice(-400));
        dBox.S.opt = Object.assign({}, base, { skipOpen: true }); dBox.S.version = { os: 'windows' }; const c1 = dBox.optHtml();
        ok(c1.includes('aria-expanded="true">略過 4 項 · 收起') && c1.includes('<li><span class="clskp">/v/copilot/1.0.2</span><span class="clskr">正在用的版本</span></li>') && c1.includes('<span class="clskr">太大，來不及量</span>') && c1.includes('<span class="clskr">其他原因</span>') && c1.includes('<span class="clskr">剛用過</span>') && !/current|too_big_not_measured|zz_new_code/.test(c1) && c1.includes('Windows 目前僅量測 npm 快取路徑'), 'reason: cl_skip_open_words ' + c1.slice(-600));
        dBox.S.opt = Object.assign({}, base, { loading: true, prog: { done: 3, total: 12, now: '開發用的快取', dirs: { seen: 8000, max: 20000, left: 61 } } }); const c2 = dBox.optHtml();
        dBox.S.opt = Object.assign({}, base, { loading: true }); const c3 = dBox.optHtml();
        dBox.S.opt = Object.assign({}, base, { loading: true, prog: { done: 3, total: 12, now: '找編譯暫存', dirs: { seen: 9, max: 20000, left: 0 } } }); const c5 = dBox.optHtml();
        ok(c5.includes('<div class="hv">已看 9 / 20000 個資料夾</div>') && !/最多再/.test(c5), 'reason: cl_prog_no_zero_deadline');
        dBox.S.opt = Object.assign({}, base, { loading: true, prog: { done: 0, total: 0, now: '準備中', dirs: null } }); const c4 = dBox.optHtml();
        ok(c4.includes('<div class="clprog" role="status"><div class="hv">準備中</div></div>') && !c4.includes('<progress'), 'reason: cl_prog_start_no_bar ' + c4.slice(-200));
        ok(c2.includes('<progress max="12" value="3"></progress><div class="hv">正在掃:開發用的快取(第 3 / 共 12 項)</div><div class="hv">已看 8000 / 20000 個資料夾,最多再 61 秒</div>') && !c3.includes('<progress') && c3.includes('掃描可處理項目中…'), 'reason: cl_scan_progress_frame');
      }
      { // clProg / clProgOf:照 6770f IFACE r1(dc0a8b8328 Progress::json 的平形狀);夾具三份 = scanning(build 段)/ done / idle
        // 夾具正本 = 6770f crates/aibd/src/disk_clean_progress.fixtures.json(aibd 測試核欄位);這棵樹還沒有那檔時用同一份內嵌副本,有檔就逐字比
        const FX_IN = {"idle":{"state":"idle","scan_no":0,"started_at":0,"stage":"","steps_done":0,"steps_total":0,"now":"","now_kind":"","build_dirs":0,"build_dirs_max":20000,"deadline_s":0,"stage_ms":{}},"scanning":{"state":"scanning","scan_no":3,"started_at":1795866000,"stage":"build","steps_done":24,"steps_total":32,"now":"aib-preview-log","now_kind":"log","build_dirs":11873,"build_dirs_max":20000,"deadline_s":71,"stage_ms":{"start":412,"purge":9,"rules":6380}},"done":{"state":"done","scan_no":3,"started_at":1795866000,"stage":"done","steps_done":32,"steps_total":32,"now":"red","now_kind":"red","build_dirs":20000,"build_dirs_max":20000,"deadline_s":0,"stage_ms":{"start":412,"purge":9,"rules":6911,"build":41020,"big":2210,"red":3}}};
        const fxPath = path.join(root, 'crates/aibd/src/disk_clean_progress.fixtures.json'), FX = fs.existsSync(fxPath) ? JSON.parse(fs.readFileSync(fxPath, 'utf8')) : FX_IN;
        ok(JSON.stringify(FX) === JSON.stringify(FX_IN), 'reason: cl_prog_fixture_copy_drift');
        const pa = ws.indexOf('  const CL_STAGE = '), pb = ws.indexOf('  async function optOpen(kind, src) {');
        const pBox = { S: {}, CLEAN_WHY: { download_cache: '下載快取', log: '紀錄檔' }, has: true, calls: [], render: () => 0, setTimeout: (f) => f(), R: [] };
        pBox.hasAct = (n) => n === 'clean_scan_progress' && pBox.has;
        pBox.act = async (t) => { pBox.calls.push(t); const x = pBox.R.shift(); if (pBox.calls.length > 6) pBox.O.loading = false; /* 變種不停問也會結束 */ return x; };
        vm.createContext(pBox); vm.runInContext(ws.slice(pa, pb) + '\nthis.Of = clProgOf; this.P = clProg; this.Wt = clWaitOther;', pBox);
        const g1 = JSON.stringify(pBox.Of(FX.scanning, 2)), g2 = pBox.Of(FX.done, 2), g3 = pBox.Of(FX.idle, null), g5 = pBox.Of(FX.scanning, 3), g6 = JSON.stringify(pBox.Of(FX.scanning, null));
        const g4 = pBox.Of(Object.assign({}, FX.scanning, { stage: 'rules', now_kind: 'zz_new', steps_done: 99 }), 2), g7 = pBox.Of(Object.assign({}, FX.scanning, { stage: 'start', steps_total: 0, steps_done: 0, now_kind: '' }), 2);
        const g8 = pBox.Of(Object.assign({}, FX.scanning, { now_kind: 'red', stage: 'red' }), 2), g9 = pBox.Of(Object.assign({}, FX.scanning, { now_kind: '', stage: 'big' }), 2);
        ok(g1 === '{"done":24,"total":32,"now":"紀錄檔","dirs":{"seen":11873,"max":20000,"left":71}}' && g6 === g1 && g2 === null && g3 === null && g5 === null && g4.now === '其他' && g4.done === 32 && g4.dirs === null && !/aib-preview-log/.test(g1), 'reason: cl_prog_of ' + g1 + ' ' + JSON.stringify(g4));
        ok(JSON.stringify(g7) === '{"done":0,"total":0,"now":"準備中","dirs":null}' && g8.now === '標出要確認的大項目' && !/個人資料/.test(JSON.stringify(g8)) && g9.now === '量大項目' && pBox.Of(Object.assign({}, FX.scanning, { now_kind: '', stage: 'red' }), 2).now === '標出要確認的大項目', 'reason: cl_prog_start_red_stage ' + JSON.stringify([g7, g8.now, g9.now]));
        const g10 = pBox.Of(Object.assign({}, FX.scanning, { build_dirs: 25000 }), 2);
        ok(g10.dirs.seen === 20000 && g10.dirs.max === 20000, 'reason: cl_prog_dirs_capped ' + JSON.stringify(g10.dirs));
        const O = { loading: true }; pBox.O = O; pBox.S.opt = O; const snaps = []; pBox.render = () => snaps.push(O.prog ? O.prog.done + '/' + O.prog.total : 'null');
        O.n0 = 2; pBox.R = [FX.scanning, FX.done, null];
        lateChecks.push((async () => {
          const pr = pBox.P(O);
          await pr; // 夾具用完後 act 回空;問到第 7 次 stub 把 loading 關掉,迴圈結束
          ok(snaps[0] === '24/32' && snaps[1] === 'null' && pBox.calls.every((t) => t === 'clean_scan_progress') && pBox.calls.length >= 2, 'reason: cl_prog_poll ' + snaps.join('|') + ' ' + pBox.calls.length);
          pBox.has = false; pBox.calls.length = 0; O.loading = true; await pBox.P(O); ok(pBox.calls.length === 0, 'reason: cl_prog_no_act_no_call');
          pBox.has = true; pBox.calls.length = 0; pBox.R = [FX.scanning, FX.scanning, FX.done]; const w1 = await pBox.Wt(O);
          ok(w1 === true && pBox.calls.length === 3, 'reason: cl_wait_other_scan ' + pBox.calls.length);
        })());
        { // optOpen:有進度 act ⇒ 先讀 scan_no 當 n0、再送 clean_scan;409 scan_running ⇒ 等那份不是 scanning、重讀 n0、再送一次
          const sA = ws.indexOf('  const PLG_RUNS ='), eA = ws.indexOf('  const MKT_ERR =');
          const calls = [], seq = { clean_scan_progress: [{ state: 'done', scan_no: 5 }, { state: 'scanning', scan_no: 6 }, { state: 'done', scan_no: 6 }, { state: 'done', scan_no: 6 }] };
          let busy = 1;
          const ob = { S: {}, hasAct: () => true, render: () => 0, errText: (e) => String(e), esc: (x) => String(x), setTimeout: (f) => f(),
            act: async (t) => { calls.push(t); if (t === 'clean_scan') { if (busy-- > 0) { const e = new Error('409'); e.status = 409; e.body = { reason: 'scan_running' }; throw e; } return { rows: [] }; } const q = seq[t] || []; return q.length ? q.shift() : { state: 'done', scan_no: 6 }; } };
          vm.createContext(ob); vm.runInContext(ws.slice(sA, eA) + '\nthis.oo = optOpen;', ob);
          lateChecks.push((async () => { await ob.oo('clean', 'disk');
            const iScan = calls.indexOf('clean_scan'), iScan2 = calls.lastIndexOf('clean_scan');
            ok(calls[0] === 'clean_scan_progress' && iScan > 0 && iScan2 > iScan && calls.slice(iScan + 1, iScan2).includes('clean_scan_progress') && ob.S.opt && ob.S.opt.n0 === 6 && !ob.S.opt.err, 'reason: cl_open_reads_n0_then_waits ' + calls.join(',') + ' n0=' + (ob.S.opt && ob.S.opt.n0)); })());
        }
        ok(ws.includes("const clS = x.closest('[data-clskip]'); if (clS && S.opt) { S.opt.skipOpen = !S.opt.skipOpen; return render(); }") && ws.includes("      if (kind === 'clean') { O.n0 = await clN0(); clProg(O); }") && ws.includes("const r = await scan().catch(async (e) => { if (busy(e) && (await clWaitOther(O)) && S.opt === O) { O.n0 = await clN0(); return scan(); } throw e; });") && ws.includes("=== 'scan_running';") && ws.includes("return `${esc(String((x && x.path) || ''))}（${esc(clSkipWhy(rs))}）`; }"), 'reason: cl_skip_prog_wired');
      }
    }
  }
}

// ---------- Ez2 主機:貼測試碼(ebab8 11-30 15:08)----------
lateChecks.push((async () => {
  const a = ws.indexOf('  const EZ_W = {'), b = ws.indexOf('  // 左欄 功能 › 主機:伺服器(只檢查連線)');
  ok(a > 0 && b > a, 'reason: ez_module_present');
  const mk = (o = {}) => { const calls = [], reply = {}; const box = { S: {}, calls, reply, esc: (t) => String(t).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;'), render: () => {}, askLang: () => o.lang || 'zh-TW', FP_SEE: '看系統視窗', document: { querySelector: () => null },
      hasAct: (t) => (o.acts || ['ez2_host_add', 'ez2_host_list', 'ez2_host_run', 'ez2_host_remove']).includes(t),
      act: async (t, body) => { calls.push([t, body]); const r = reply[t]; if (r instanceof Error) throw r; return typeof r === 'function' ? r(body) : r; },
      fingerAct: async (t, body) => { calls.push(['fp:' + t, body]); const r = reply[t]; if (r instanceof Error) throw r; return r; } };
    vm.createContext(box); vm.runInContext(ws.slice(a, b) + '\nthis.F = { EZ_W, ezHtml, ezAdd, ezRead, ezRemove, ezClick, ezS, ezLoad, ezCode, ezTyped, ezAlerts, ezAlertHtml, ezCanWww, ezCanGo };', box); return box; };
  const tick = () => new Promise((r) => setImmediate(r));
  const keys = (o) => Object.keys(o).sort().join();
  const q0 = mk(); ok(Object.keys(q0.F.EZ_W['zh-TW'].e).filter((k) => !['private_key', 'fail'].includes(k)).join() === (ws.split('const EZ_CODES = [')[1] || '').split(']')[0].replace(/'| /g, ''), 'reason: ez_every_backend_code_has_words');
  ok(['zh-TW', 'en', 'ja', 'ko'].every((l) => typeof q0.F.EZ_W[l].e.ez2_answer_too_long === 'string') && q0.F.EZ_W['zh-TW'].e.ez2_answer_too_long.includes('沒有顯示不完整的清單') && q0.F.EZ_W.en.e.ez2_answer_too_long.includes('no partial list'), 'reason: ez_answer_too_long_words'); // ebab8 12:42 item four: past the gate answer limit the page says so
  ok(['en', 'ja', 'ko'].every((l) => keys(q0.F.EZ_W[l]) === keys(q0.F.EZ_W['zh-TW']) && keys(q0.F.EZ_W[l].e) === keys(q0.F.EZ_W['zh-TW'].e)), 'reason: ez_four_languages');
  ok(mk({ acts: [] }).F.ezHtml() === '', 'reason: ez_hidden_without_the_act');
  ok(!/(終端|指令列|ssh|terminal|command line|ターミナル|터미널)/i.test(JSON.stringify(q0.F.EZ_W)), 'reason: ez_never_points_at_a_terminal');
  const T0 = 'ssh-ed25519-cert-v01@openssh.com', CERT = T0 + '\n AAAAIHNzaC1lZDI1\n NTE5LWNlcnQt dQo=\n ez2-7d\n', ONE = T0 + ' AAAAIHNzaC1lZDI1NTE5LWNlcnQtdQo=';
  const ACTS = ['sites', 'usage', 'backup', 'plan'].map((name) => ({ name, arg: 'none', min_role: 'viewer', writes: false, finger: false, out: name }));
  const row = { id: 'h1', kind: 'ez2', code: '9f3a11c0', customer: 'someone', role: 'owner', expires_at: Date.UTC(2026, 11, 7) / 1000, state: 'ok', actions: ACTS };
  const q = mk({ acts: ['ez2_host_key', 'ez2_host_add', 'ez2_host_list', 'ez2_host_run', 'ez2_host_remove'] }); q.reply.ez2_host_list = { hosts: [Object.assign({ addr: '203.0.113.9', user: 'someuser' }, row), { id: 'bad id', code: 'X' }] }; q.reply.ez2_host_add = { done: true, host: row }; q.reply.ez2_host_key = { done: true, fingerprint: 'SHA256:abcdefghijklmnopqrstuvwxyz012345' };
  q.F.ezHtml(); await tick(); let h = q.F.ezHtml();
  ok(h.includes('Ez2 主機 #9f3a11c0') && !h.includes('203.0.113.9') && !h.includes('someuser') && !h.includes('someone') && !h.includes('bad id') && h.includes('有效到 2026-12-07') && ['網站', '方案'].every((w) => h.includes('>' + w + '</button>')) && !h.includes('>用量</button>') && h.includes('class="ezmb"') && !h.includes('從這台移除'), 'reason: ez_card_shows_only_the_code ' + h.slice(0, 600));
  await q.F.ezClick({ closest: () => ({ dataset: { ez: 'open' } }) }); h = q.F.ezHtml(); ok(/<textarea class="ezcode" data-ezf="code"/.test(h) && q.calls.some(([t]) => t === 'ez2_host_key') && h.includes('識別碼') && h.includes('SHA256:abcdefghijklmnopqrstuvwxyz012345'), 'reason: ez_paste_box_prepares_the_key');
  q.F.ezS().code = '  ' + CERT; await q.F.ezAdd(); const sent = q.calls.find(([t]) => t === 'fp:ez2_host_add');
  ok(sent && JSON.stringify(sent[1]) === JSON.stringify({ code: CERT.trim() }) && q.F.ezS().code === '' && !q.F.ezS().form && q.F.ezS().msg.text === '已加入 Ez2 主機 #9f3a11c0', 'reason: ez_add_sends_the_paste_as_is ' + JSON.stringify(sent));
  { const two = ONE + ' extra\n' + ONE, fold = 'ssh-ed25519-cert-v01@\nopenssh.com ' + ONE.split(' ')[1]; ok(q.F.ezCode(two) === two && q.F.ezCode(fold) === fold && q.F.ezCode(' ' + ONE + ' ez2-10m\n') === ONE + ' ez2-10m' && q.F.ezCode('ssh-ed25519 AAAA') === '' && q.F.ezCode(T0 + ' ' + 'A'.repeat(4096 - T0.length)) === '' && q.F.ezCode(T0 + ' ' + 'A'.repeat(4095 - T0.length)).length === 4096, 'reason: ez_code_left_to_aibd'); }
  for (const [text, want] of [['-----BEGIN OPENSSH PRIVATE KEY-----\nabc', '你貼的是私鑰'], ['hello', '這不是完整的測試碼'], ['', '這不是完整的測試碼']]) { const p = mk(); p.F.ezS().code = text; await p.F.ezAdd(); ok(!p.calls.length && p.F.ezS().msg.text.includes(want) && (want !== '你貼的是私鑰' || p.F.ezS().code === ''), 'reason: ez_bad_paste_not_sent ' + want); }
  for (const k of ['-----BEGIN OPENSSH PRIVATE KEY-----\nab', '-----BEGIN RSA PRIVATE\nKEY-----', 'PuTTY-User-Key-File-3: ssh-ed25519', 'x\nPrivate-Lines: 1']) { const p = mk(), el = { value: k }; p.F.ezS().code = 'half'; ok(p.F.ezTyped(el) === true && el.value === '' && p.F.ezS().code === '' && p.F.ezS().msg.text.includes('你貼的是私鑰') && !p.calls.length, 'reason: ez_private_key_wiped_as_typed ' + k.slice(0, 20));
    p.F.ezS().code = k; await p.F.ezAdd(); ok(!p.calls.length && p.F.ezS().code === '', 'reason: ez_private_key_never_sent ' + k.slice(0, 20)); }
  { const p = mk(), el = { value: ONE }; ok(p.F.ezTyped(el) === false && el.value === ONE, 'reason: ez_test_code_stays_in_the_box'); }
  for (const [code, want] of [['ez2_body', '送出的內容不對'], ['owner_check_finger_not_enrolled', '沒辦法確認是你本人'], ['owner_check_none', '沒辦法確認是你本人']]) { const p = mk(); p.reply.ez2_host_add = Object.assign(new Error('x'), { code, body: { code } }); p.F.ezS().code = ONE; await p.F.ezAdd(); ok(p.F.ezS().msg.text.includes(want), 'reason: ez_backend_codes_have_words ' + code + ' ' + p.F.ezS().msg.text); }
  const ezE = (code, reason) => Object.assign(new Error('x'), { code, reason: reason || '', body: { code, reason } });
  for (const [code, why, want] of [['ez2_code_not_this_machine', '', '不是發給這台電腦的'], ['ez2_no_endpoint', 'ssh 203.0.113.9', '還沒準備好'], ['owner_check_not_approved', '', '沒有按下確認'], ['ez2_code_key_id', '', '內容不對'], ['203.0.113.9 refused', '', '沒有成功'], ['toString', '', '沒有成功']]) { const p = mk(); p.reply.ez2_host_add = ezE(code, why); p.F.ezS().code = ONE; await p.F.ezAdd(); ok(p.F.ezS().msg.bad && p.F.ezS().msg.text.includes(want) && !p.F.ezS().msg.text.includes('203.0') && p.F.ezS().code === ONE, 'reason: ez_closed_error_words ' + code + ' ' + p.F.ezS().msg.text); }
  { // ebab8 12:42 / 12:48:站清單不截(原本只畫前 40 列)、讀不出的列照樣列出:無按鈕、站碼 + 找維運
    const p = mk(); p.F.ezS().list = [row];
    const many = Array.from({ length: 45 }, (_, i) => ({ domain: 's' + i + '.example.tw', state: 'running' }));
    p.reply.ez2_host_run = (x) => (x.action === 'sites' ? { done: true, lines: [], sites: many.concat([{ state: 'unknown', unreadable: true, site_code: 'abcdefgh' }, { state: 'unknown', unreadable: true }]) }
      : x.action === 'usage' ? { done: true, lines: [], usage: [] } : x.action === 'plan' ? { done: true, lines: [], plan: { disk_cap: 10e9, term: '2028-11-11', sites: 'none' } } : null);
    let h = p.F.ezHtml(); for (let n = 0; n < 4; n++) { await tick(); h = p.F.ezHtml(); }
    const bad = h.split('<li class="ezbad">').slice(1).map((x) => x.slice(0, x.indexOf('</li>')));
    ok(h.includes('>s44.example.tw<') && h.includes('<b>47 個網站</b>') && bad.length === 2 && bad[0].includes('這個站的資料讀不出來') && bad[0].includes('(abcdefgh)') && !bad[1].includes('(') && bad.every((x) => !x.includes('<button') && !x.includes('data-ez')), 'reason: ez_sites_no_cut_unreadable_rows ' + bad.join(' | ') + ' ' + h.slice(h.indexOf('ezsum'), h.indexOf('ezsum') + 80));
    ok(['en', 'ja', 'ko'].every((l) => typeof p.F.EZ_W[l].siteUnread === 'string' && p.F.EZ_W[l].siteUnread.includes('{x}')), 'reason: ez_site_unread_words');
  }
  { // r2 網站為主(定稿第 6 / 10 / 11 節;欄位照 c2f0b 23:20 定案):四個唯讀動作、網址才畫、代號不畫;數字 / 'none' / null 三分
    const p = mk(); p.F.ezS().list = [row]; const ran = () => p.calls.filter(([t]) => t === 'ez2_host_run').map(([, x]) => JSON.stringify(x));
    const PLAN = { disk_cap: 10e9, term: '2028-11-11', sites: 'none' };
    p.reply.ez2_host_run = (x) => (x.action === 'sites' ? { done: true, lines: [], sites: [{ domain: 'Shop.Example.TW', state: 'running' }, { domain: 'abcd2345', state: 'running' }, { domain: '<b>x.tw', state: 'running' }, { domain: 'b.example.tw', state: 'stopped' }, { domain: 'c.example.tw', state: 'weird' }] }
      : x.action === 'usage' ? { done: true, lines: [], usage: [{ domain: 'shop.example.tw', disk_used: 2e9, disk_size: 'none', mem_used: null, mem_cap: 'none', cpu_used: -5, cpu_cap: 'none' }, { domain: 'b.example.tw', disk_used: 3e9, disk_size: 2e10, mem_used: 1e9, mem_cap: 2e9, cpu_used: 250, cpu_cap: 2000 }, { domain: 'c.example.tw', disk_used: 0, mem_used: 0, cpu_used: 1500, cpu_cap: 'none' }] }
      : x.action === 'backup' ? { done: true, lines: [], backup: [{ domain: 'b.example.tw', day: '2026-11-30' }, { domain: 'c.example.tw', day: 'none' }, { domain: 'shop.example.tw', day: null }] }
      : x.action === 'plan' ? { done: true, lines: [], plan: PLAN } : null);
    let h = p.F.ezHtml(); for (let n = 0; n < 4; n++) { await tick(); h = p.F.ezHtml(); }
    ok(ran()[0] === '{"id":"h1","action":"sites"}' && h.includes('>shop.example.tw<') && h.includes('>b.example.tw<') && !h.includes('abcd2345') && !h.includes('&lt;b&gt;') && /ezchip ok">主機運作中/.test(h) && /ezchip off">主機已停止/.test(h) && /ezchip warn">主機狀態不明/.test(h), 'reason: ez_sites_rows_domain_only ' + h.slice(0, 900));
    // 設計稿 r2 定稿(Andy 12-02 00:36 / 00:39 / 00:45 / 00:48):每列 = 站名 + 狀態 + 該站即時 CPU / 記憶體 / 磁碟;不點開就有;點開只多按鈕列
    const li = (d) => { const x = p.F.ezHtml(), i = x.indexOf('>' + d + '<'); return x.slice(i, x.indexOf('</li>', i)); };
    ok(h.includes('<div class="ezsum"><b>3 個網站</b><span>1 個已停止</span></div>') && ran().includes('{"id":"h1","action":"usage"}'), 'reason: ez_site_summary_and_usage_with_sites ' + h.slice(h.indexOf('ezsum') - 12, h.indexOf('ezsum') + 120));
    let s1 = li('b.example.tw');
    ok(s1.includes('<span>CPU</span><b>13%</b>') && s1.includes('<span>記憶體</span><b>0.9 / 1.9 GB</b>') && s1.includes('<span>磁碟</span><b>3.0 / 20.0 GB</b>') && s1.includes('<div class="ezbar"><i class="p5"></i></div>') && !s1.includes('class="ezsp"'), 'reason: ez_site_row_meters ' + s1);
    s1 = li('c.example.tw'); ok(s1.includes('<span>磁碟</span><b>0.0 GB</b>') && s1.includes('<span>記憶體</span><b>0.0 GB</b>') && s1.includes('<span>CPU</span><b>1.50 核</b>') && (s1.match(/<div class="ezbar"><\/div>/g) || []).length === 3, 'reason: ez_zero_is_zero_no_cap_no_fill ' + s1);
    s1 = li('shop.example.tw'); ok(s1.includes('<span>磁碟</span><b>2.0 GB</b>') && s1.includes('<span>記憶體</span><b>讀不到</b>') && s1.includes('<span>CPU</span><b>讀不到</b>'), 'reason: ez_null_is_unread ' + s1);
    ok(!/整台|磁碟合計|最近備份|網站回應|憑證到期/.test(p.F.ezHtml()), 'reason: ez_no_host_totals_no_site_extras');
    const panel = async (d) => { await p.F.ezClick({ closest: () => ({ dataset: { ez: 'site', ezid: 'h1', ezs: d } }) }); await tick(); const x = p.F.ezHtml(); return x.slice(x.indexOf('class="ezsp"'), x.indexOf('</li>', x.indexOf('class="ezsp"'))); };
    const n1 = ran().length; s1 = await panel('b.example.tw');
    { const st = p.F.ezS().run.h1.got.sites.sites.find((x) => x.domain === 'b.example.tw'), was = st.state; // 永久刪除 Andy 02:10:只在已停止站列、虛線即將開放
      st.state = 'running'; delete p.F.ezS().run.h1.open; const sr = await panel('b.example.tw'); st.state = 'stopped'; delete p.F.ezS().run.h1.open; const ss = await panel('b.example.tw'); st.state = was; delete p.F.ezS().run.h1.open; s1 = await panel('b.example.tw');
      ok(!sr.includes('永久刪除') && /<button type="button" class="k ezsoon" disabled[^>]*>永久刪除<small>即將開放<\/small><\/button>/.test(ss) && !/data-ez="del/.test(ss), 'reason: ez_delete_soon_only_on_stopped ' + ss); }
    ok(ran().length === n1 && /<button type="button" class="k ezsoon" disabled[^>]*>免密登入<small>即將開放<\/small>/.test(s1) && /<button type="button" class="k ezsoon" disabled[^>]*>清快取/.test(s1) && /<button type="button" class="k ezsoon" disabled[^>]*>用 AI 改這個站/.test(s1) && !s1.includes('data-ssopen') && s1.includes('<div class="ezhelp">站已停止，不能用 AI 改</div>') && !s1.includes('在這台電腦開一個 AI 工作區') && !p.calls.some(([t]) => /^fp:/.test(t)), 'reason: ez_open_row_buttons_only ' + s1);
    h = p.F.ezHtml();
    await tick(); await tick(); p.F.ezS().list[0] = Object.assign({}, p.F.ezS().list[0], { actions: ACTS.concat([{ name: 'status', arg: 'none', writes: false }, { name: 'site', arg: 'none', writes: false }]) }); const n0 = ran().length; await p.F.ezRead('h1', 'status'); await p.F.ezRead('h1', 'site'); await p.F.ezRead('h1', 'ct-status'); await p.F.ezRead('h1', 'usage', { site: 'b.example.tw' }); ok(ran().length === n0, 'reason: ez_only_four_read_actions');
    await p.F.ezClick({ closest: () => ({ dataset: { ez: 'tab', ezid: 'h1', ezt: 'use' } }) }); h = p.F.ezHtml();
    ok(!h.includes('data-ezt="use"') && h.includes('data-ezt="sites"') && h.includes('<b>3 個網站</b>') && !h.includes('ezstat'), 'reason: ez_no_usage_tab ' + h.slice(h.indexOf('ezseg'), h.indexOf('ezseg') + 400));
    await p.F.ezClick({ closest: () => ({ dataset: { ez: 'tab', ezid: 'h1', ezt: 'plan' } }) }); h = p.F.ezHtml(); await tick(); h = p.F.ezHtml();
    const pl = () => { const x = p.F.ezHtml(); return x.slice(x.indexOf('class="ezplan"'), x.indexOf('class="ezfoot"', x.indexOf('class="ezplan"'))); };
    let P1 = pl();
    ok(ran().includes('{"id":"h1","action":"plan"}') && P1.includes('<b class="ezpn">方案名稱尚未設定</b>') && P1.includes('<span>磁碟</span><b>5.0 GB / 10.0 GB · 50%</b><div class="ezbar"><i class="p5"></i></div><small>剩 5.0 GB</small>') && P1.includes('<span>網站數</span><b>尚未設定</b>') && /<dt>方案到期日<\/dt><dd>2028-11-11 · 還剩 \d+ 天<\/dd>/.test(P1) && P1.includes('<dt>這台電腦的授權有效到</dt><dd>2026-12-07') && P1.includes('<span>方案記憶體上限</span><b>尚未設定</b>') && P1.includes('<span>方案 CPU 上限</span><b>尚未設定</b>') && !/方案未載明|NT\$|價格:|\$\d|16 GB|8 核/.test(P1), 'reason: ez_plan_tab ' + P1);
    p.reply.ez2_host_run = (x) => (x.action === 'plan' ? { done: true, lines: [], plan: { disk_cap: 5.5e9, sites: 3, term: 'none', name: 'START', mem_cap: 16 * 2 ** 30, cpu_cap: 8000 } } : { done: true, lines: [], sites: [], usage: [], backup: [] }); delete p.F.ezS().run.h1.got.plan; p.F.ezHtml(); await tick(); P1 = pl();
    ok(P1.includes('<b class="ezpn">START</b>') && P1.includes('<div class="ezq warn"><span>磁碟</span>') && P1.includes('ezbar warn') && P1.includes('<dt>方案到期日</dt><dd>尚未設定</dd>') && P1.includes('<span>網站數</span><b>3</b>') && P1.includes('<span>方案記憶體上限</span><b>16.0 GB</b>') && P1.includes('<span>方案 CPU 上限</span><b>8 核</b>'), 'reason: ez_plan_name_over_80_and_no_term ' + P1);
    p.reply.ez2_host_run = (x) => (x.action === 'plan' ? { done: true, lines: [], plan: { disk_cap: 5.2e9, sites: 3, term: 'none', name: '<b>x' } } : { done: true, lines: [] }); delete p.F.ezS().run.h1.got.plan; p.F.ezHtml(); await tick(); P1 = pl();
    ok(P1.includes('<div class="ezq bad"><span>磁碟</span>') && P1.includes('ezbar bad') && P1.includes('<b class="ezpn">&lt;b&gt;x</b>'), 'reason: ez_plan_over_95_and_name_escaped ' + P1);
    p.reply.ez2_host_run = (x) => (x.action === 'plan' ? { done: true, lines: [], plan: { disk_cap: null, sites: null, term: null, mem_cap: null } } : { done: true, lines: [] }); delete p.F.ezS().run.h1.got.plan; p.F.ezHtml(); await tick(); P1 = pl();
    ok(P1.includes('<span>磁碟</span><b>5.0 GB / 讀不到</b>') && P1.includes('<span>網站數</span><b>讀不到</b>') && P1.includes('<dt>方案到期日</dt><dd>讀不到</dd>') && !P1.includes('ezbar') && P1.includes('<span>方案記憶體上限</span><b>讀不到</b>'), 'reason: ez_plan_unread_vs_not_set ' + P1);
    // aibd plan_of a546ea9c33 的形狀:表有 plan / term 但沒有 name / mem / cpu 行 ⇒ null;name 寫 none ⇒ 'none';兩者都寫尚未設定,不是讀不到
    p.reply.ez2_host_run = (x) => (x.action === 'plan' ? { done: true, lines: [], plan: { name: 'none', disk_cap: 320e9, mem_cap: null, cpu_cap: null, term: '2028-11-11', sites: 3 } } : { done: true, lines: [] }); delete p.F.ezS().run.h1.got.plan; p.F.ezHtml(); await tick(); P1 = pl();
    ok(P1.includes('<b class="ezpn">方案名稱尚未設定</b>') && P1.includes('<span>方案記憶體上限</span><b>尚未設定</b>') && P1.includes('<span>方案 CPU 上限</span><b>尚未設定</b>') && !P1.includes('>none<'), 'reason: ez_plan_aibd_null_lines_are_not_set ' + P1);
    { const R = p.F.ezS().run.h1, keepP = R.got.plan, T = (nm) => { R.got.plan = { done: true, plan: { name: nm, disk_cap: 256e9, term: 'none', sites: 4 } }; return pl(); }; // Andy 02:30:五方案列、目前方案高亮(不分大小寫);不在五個裡照實寫、都不亮
      const a = T('Pro'), b = T('pro'), c = T('START'), d = T(null); R.got.plan = keepP;
      const row = (x) => (x.match(/<div class="eztiers"[^>]*>.*?<\/div>/) || [''])[0];
      ok(row(a) === '<div class="eztiers" role="list" aria-label="方案"><span role="listitem" class="eztier">Go</span><span role="listitem" class="eztier">Plus</span><span role="listitem" class="eztier on" aria-current="true">Pro<small>目前方案</small></span><span role="listitem" class="eztier">Max</span><span role="listitem" class="eztier">Ultra</span></div>'
        && b.includes('class="eztier on" aria-current="true">Pro<small>') && b.includes('<b class="ezpn">pro</b>') && c.includes('<b class="ezpn">START</b>') && !c.includes('eztier on') && !d.includes('eztier on') && /eztier"[^>]*>Ultra/.test(d), 'reason: ez_plan_tiers_current ' + row(a)); }
    { const R = p.F.ezS().run.h1, n0 = ran().filter((x) => x.includes('"action":"plan"')).length; // ebab8 02:27:切到方案分頁,舊於 60 秒的方案重讀;60 秒內不重讀
      p.reply.ez2_host_run = (x) => (x.action === 'plan' ? { done: true, lines: [], plan: { name: 'Max', disk_cap: 256e9, term: 'none', sites: 3 } } : { done: true, lines: [] });
      R.gotAt = { plan: Date.now() }; await p.F.ezClick({ closest: () => ({ dataset: { ez: 'tab', ezid: 'h1', ezt: 'plan' } }) }); await tick(); await tick();
      const n1 = ran().filter((x) => x.includes('"action":"plan"')).length;
      R.gotAt = { plan: Date.now() - 61e3 }; await p.F.ezClick({ closest: () => ({ dataset: { ez: 'tab', ezid: 'h1', ezt: 'plan' } }) }); p.F.ezHtml(); await tick(); await tick(); P1 = pl();
      ok(n1 === n0 && ran().filter((x) => x.includes('"action":"plan"')).length === n0 + 1 && P1.includes('<b class="ezpn">Max</b>'), 'reason: ez_plan_rereads_when_stale ' + P1); }
    // 08de5 01:58 空狀態:用量一列都沒讀到 = 讀不到,不是 0.0 GB、不畫比例條;網站一個都沒有要說一句
    p.reply.ez2_host_run = (x) => (x.action === 'plan' ? { done: true, lines: [], plan: { disk_cap: 256e9, sites: 'none', term: 'none' } } : { done: true, lines: [], sites: [], usage: [] }); Object.assign(p.F.ezS().run.h1.got, { sites: { sites: [{ domain: 'a.example.tw', state: 'running' }] }, usage: { usage: [] } }); delete p.F.ezS().run.h1.got.plan; p.F.ezHtml(); await tick(); P1 = pl(); // 有站但用量沒讀到
    ok(P1.includes('<span>磁碟</span><b>讀不到 / 256 GB</b>') && !P1.includes('ezbar') && !P1.includes('0.0 GB') && !P1.includes('<small>剩'), 'reason: ez_plan_no_usage_is_unread_not_zero ' + P1);
    p.F.ezS().run.h1.ld = Object.assign({}, p.F.ezS().run.h1.ld, { usage: true }); P1 = pl(); delete p.F.ezS().run.h1.ld.usage;
    ok(P1.includes('<span>磁碟</span><b>讀取中… / 256 GB</b>') && !P1.includes('讀不到 / 256 GB'), 'reason: ez_plan_usage_loading_not_unread ' + P1);
    { const G0 = p.F.ezS().run.h1.got, sv = G0.sites, uv = G0.usage; G0.sites = { done: true, sites: [] }; G0.usage = { done: true, usage: [] }; const Z = pl(); G0.sites = sv; G0.usage = uv; // ebab8 02:11:0 個站 = 0 GB
      ok(Z.includes('<span>磁碟</span><b>0 GB / 256 GB · 0%</b>') && !Z.includes('讀不到 / 256 GB'), 'reason: ez_plan_zero_sites_is_zero_gb ' + Z); }
    p.F.ezS().run.h1.got.sites = { sites: [] };
    await p.F.ezClick({ closest: () => ({ dataset: { ez: 'tab', ezid: 'h1', ezt: 'sites' } }) }); h = p.F.ezHtml();
    ok(h.includes('<div class="apn ezno">這台主機上還沒有網站</div>') && !h.includes('<ul class="ezl">') && !h.includes('class="ezsum"'), 'reason: ez_no_sites_says_so ' + h.slice(h.indexOf('ezseg'), h.indexOf('ezseg') + 500));
    await p.F.ezClick({ closest: () => ({ dataset: { ez: 'tab', ezid: 'h1', ezt: 'plan' } }) });
    { // 動作表(08de5 0b):沒表 / 表上沒有 / 寫入類 ⇒ 不畫分頁、不送
      const z = mk(); z.reply.ez2_host_run = { done: true, lines: [], sites: [] };
      z.F.ezS().list = [Object.assign({}, row, { actions: undefined })]; let x = z.F.ezHtml(); await tick(); await tick(); x = z.F.ezHtml();
      ok(!z.calls.some(([t]) => t === 'ez2_host_run') && !x.includes('data-ezt='), 'reason: ez_no_action_table_no_calls');
      z.F.ezS().list = [Object.assign({}, row, { actions: [ACTS[0], Object.assign({}, ACTS[3], { writes: true })] })]; delete z.F.ezS().run.h1; x = z.F.ezHtml(); await tick(); await tick(); x = z.F.ezHtml();
      const sent = z.calls.filter(([t]) => t === 'ez2_host_run').map(([, b]) => b.action);
      ok(sent.join() === 'sites' && x.includes('data-ezt="sites"') && !x.includes('data-ezt="use"') && !x.includes('data-ezt="plan"'), 'reason: ez_tabs_follow_action_table ' + sent.join());
    }
    { // 點開一列只讀 usage(表上有 site 動作也不送單站 / 備份);站碼合 08de5 樣式才畫「用 AI 改這個站」data-ssopen,其他照未開放;用量 80 / 95 變色
      const z = mk(); z.F.ezS().list = [Object.assign({}, row, { actions: ACTS.concat([{ name: 'site', arg: 'site', min_role: 'viewer', writes: false, finger: false, out: 'site' }]) })];
      z.ssCode = vm.runInNewContext('(' + ws.match(/\n  const ssCode = (\(c\) => [^\n]+);\n/)[1] + ')'); // 頁面上同一層的 ssCode(08de5),測試切片外 ⇒ 照原文帶進來
      z.reply.ez2_host_run = (b) => (b.action === 'sites' ? { done: true, lines: [], sites: [{ domain: 'a.example.tw', state: 'running', site_code: 'abcd2345' }, { domain: 'b.example.tw', state: 'running', site_code: 'Bad Code;' }] } : b.action === 'usage' ? { done: true, lines: [], usage: [{ domain: 'a.example.tw', disk_used: 9.5e9, disk_size: 1e10, mem_used: 0.8 * 2 ** 30, mem_cap: 2 ** 30, cpu_used: 100, cpu_cap: 1000 }] } : { done: true, lines: [], plan: {} });
      z.F.ezHtml(); for (let i = 0; i < 6; i++) await tick();
      const runs = () => z.calls.filter(([t]) => t === 'ez2_host_run').map(([, b]) => b.action);
      const pan = async (d) => { await z.F.ezClick({ closest: () => ({ dataset: { ez: 'site', ezid: 'h1', ezs: d } }) }); await tick(); const x = z.F.ezHtml(), i = x.indexOf('>' + d + '<'); return x.slice(i, x.indexOf('</li>', i)); };
      let x = await pan('a.example.tw');
      ok(!runs().includes('site') && !runs().includes('backup') && x.includes('<button type="button" class="k" data-ssopen="abcd2345">用 AI 改這個站</button>') && x.includes('<span>磁碟</span><b>9.5 / 10.0 GB</b></span><div class="ezbar bad"><i class="p10"></i></div>') && x.includes('<span>記憶體</span><b>0.8 / 1.0 GB</b></span><div class="ezbar warn"><i class="p8"></i></div>') && x.includes('<div class="ezbar"><i class="p1"></i></div>'), 'reason: ez_open_reads_usage_only_ai_button_levels ' + runs().join() + ' ' + x);
      await z.F.ezRead('h1', 'site', { site: 'other.example.tw' }); await z.F.ezRead('h1', 'site', { site: 'a.example.tw; ls' }); await z.F.ezRead('h1', 'site'); ok(!runs().includes('site'), 'reason: ez_site_only_known_domains ' + runs().join()); // 動作表有 site,頁面不再用;名單外 / 壞網域 / 沒帶都不送
      x = await pan('b.example.tw'); ok(!x.includes('data-ssopen') && /class="k ezsoon" disabled[^>]*>用 AI 改這個站/.test(x) && x.includes('<div class="ezms ezmsw">讀不到</div>'), 'reason: ez_bad_code_no_ai_button_missing_row_unread ' + x);
      ok(['en', 'ja', 'ko'].every((l) => ['aiEdit', 'aiEditH', 'nSites', 'allRun', 'nStop', 'pUnset', 'pNameNone', 'qLeft', 'login', 'fingerNote'].every((k) => q0.F.EZ_W[l][k] && q0.F.EZ_W[l][k] !== q0.F.EZ_W['zh-TW'][k])) && q0.F.EZ_W['zh-TW'].login === '免密登入' && q0.F.EZ_W.en.login === 'Passwordless sign-in', 'reason: ez_r2_final_words_translated');
    }
    { // c2f0b 6a6e0367c3:動作表在 ez2_host_list 回應最上層,不在每台底下 —— 頁面要發給每一台
      const z = mk(); z.reply.ez2_host_list = { hosts: [Object.assign({}, row, { actions: undefined })], actions: ACTS }; z.reply.ez2_host_run = (x) => (x.action === 'sites' ? { done: true, lines: [], sites: [{ domain: 'a.example.tw', state: 'running' }] } : { done: true, lines: [] });
      z.F.ezS().list = null; z.F.ezHtml(); for (let i = 0; i < 6; i++) { await tick(); z.F.ezHtml(); }
      ok(z.calls.some(([t, x]) => t === 'ez2_host_run' && x.action === 'sites') && z.F.ezHtml().includes('>a.example.tw<'), 'reason: ez_top_level_action_table ' + JSON.stringify(z.calls.map(([t]) => t)));
    }
    { // 一秒內第二次回 429 ez2_too_fast:顯示稍等一下、自己再試,不當錯誤
      const z = mk(); let n = 0; z.F.ezS().list = [row];
      z.reply.ez2_host_run = (b) => { if (b.action === 'sites' && n++ < 2) throw ezE('ez2_too_fast'); return { done: true, lines: [], sites: [{ domain: 'a.example.tw', state: 'running' }] }; };
      z.F.ezHtml(); for (let i = 0; i < 6; i++) await tick(); const x = z.F.ezHtml();
      ok(n === 3 && x.includes('>a.example.tw<') && !x.includes('trm bad'), 'reason: ez_too_fast_retries ' + n);
      ok(['en', 'ja', 'ko'].every((l) => q0.F.EZ_W[l].e.ez2_too_fast && q0.F.EZ_W[l].e.ez2_too_fast !== q0.F.EZ_W['zh-TW'].e.ez2_too_fast) && q0.F.EZ_W['zh-TW'].e.ez2_too_fast === '稍等一下', 'reason: ez_too_fast_words');
    }
    { // f163c M1:讀不到的磁碟不當 0 —— 列上寫讀不到、方案比例寫「至少」並報幾站讀不到(b 讀不到、c 在 sites 有但 usage 沒列)
      const z = mk(); z.F.ezS().list = [row];
      z.reply.ez2_host_run = (x) => (x.action === 'sites' ? { done: true, lines: [], sites: ['a', 'b', 'c'].map((d) => ({ domain: d + '.example.tw', state: 'running' })) } : x.action === 'usage' ? { done: true, lines: [], usage: [{ domain: 'a.example.tw', disk_used: 6e9 }, { domain: 'b.example.tw', disk_used: null }] } : x.action === 'plan' ? { done: true, lines: [], plan: { disk_cap: 1e10, sites: 'none', term: 'none' } } : null);
      for (let i = 0; i < 4; i++) { z.F.ezHtml(); await tick(); await tick(); }
      let x = z.F.ezHtml(); const lb = x.slice(x.indexOf('>b.example.tw<'), x.indexOf('</li>', x.indexOf('>b.example.tw<'))), lc = x.slice(x.indexOf('>c.example.tw<'), x.indexOf('</li>', x.indexOf('>c.example.tw<')));
      ok(lb.includes('<span>磁碟</span><b>讀不到</b>') && lc.includes('<div class="ezms ezmsw">讀不到</div>'), 'reason: ez_disk_unread_not_zero ' + lb + lc);
      await z.F.ezClick({ closest: () => ({ dataset: { ez: 'tab', ezid: 'h1', ezt: 'plan' } }) }); await tick(); x = z.F.ezHtml();
      ok(x.includes('至少 6.0 GB / 10.0 GB · 至少 60%(2 個站讀不到)') && !x.includes('<small>剩'), 'reason: ez_plan_sum_marks_unread ' + x.slice(x.indexOf('ezplan'), x.indexOf('ezplan') + 1200));
    }
    ok(['en', 'ja', 'ko'].every((l) => ['tabPlan', 'pUnset', 'pTerm', 'pCard', 'unread', 'cpuCore', 'atLeast', 'nUnread', 'stRun'].every((k) => mk({ lang: l }).F.EZ_W[l][k] && mk({ lang: l }).F.EZ_W[l][k] !== q0.F.EZ_W['zh-TW'][k])), 'reason: ez_r2_words_translated');
  }
  { // 主機卡三層(PLAN-host-card-by-plan-f163c-1205-r1 §B;Andy 12-06 23:0x「兩張碼同方案顯示兩張」):同 group.key 一張卡、卡名 = 方案名、動作用最晚到期那張
    const p = mk(), store = {}; p.localStorage = { getItem: (k) => (k in store ? store[k] : null), setItem: (k, v) => { store[k] = String(v); } }; p.ntPush = () => {};
    const now = Math.floor(Date.now() / 1000), soon = now + 2 * 86400, far = now + 30 * 86400, later = now + 40 * 86400;
    const g1 = { key: 'cust1', name: null, name_state: 'unread' }, g2 = { key: 'cust2', name: null, name_state: 'none' };
    p.F.ezS().list = [Object.assign({}, row, { id: 'h1', code: 'abcd0001', expires_at: soon, group: g1 }), Object.assign({}, row, { id: 'h2', code: 'abcd0002', expires_at: far, group: g1 }),
      Object.assign({}, row, { id: 'h3', code: 'abcd0003', expires_at: later, group: g2 })];
    const DU = { h2: [85e8], h3: [8e9] };
    p.reply.ez2_host_run = (x) => (x.action === 'sites' ? { done: true, sites: (DU[x.id] || [1e8]).map((v, i) => ({ domain: 's' + i + '.example.tw', state: 'running' })) } : x.action === 'usage' ? { done: true, usage: (DU[x.id] || [1e8]).map((v, i) => ({ domain: 's' + i + '.example.tw', disk_used: v })) } : x.action === 'plan' ? { done: true, plan: { disk_cap: 1e10, sites: 'none', term: 'none', name: x.id === 'h2' ? 'Pro<&"x' : null } } : { done: true });
    let h = ''; for (let i = 0; i < 4; i++) { h = p.F.ezHtml(); await tick(); await tick(); } h = p.F.ezHtml();
    ok((h.match(/class="hsc ezc /g) || []).length === 2, 'reason: ez_group_one_card_per_plan ' + (h.match(/class="hsc ezc /g) || []).length);
    ok(h.includes('Pro&lt;&amp;&quot;x') && !h.includes('Pro<&"x') && h.includes('未命名方案') && !h.includes('方案(讀取中)'), 'reason: ez_group_title_is_plan_name_escaped');
    ok(h.includes('>授權碼 #abcd0002') && h.includes('另有較早到期的授權碼 #abcd0001') && /data-ez="del" data-ezid="h1"/.test(h), 'reason: ez_group_codes_small_lines');
    const ran = p.calls.filter(([t]) => t === 'ez2_host_run').map(([, x]) => x.id);
    ok(ran.includes('h2') && ran.includes('h3') && !ran.includes('h1'), 'reason: ez_group_acts_with_latest_code ' + JSON.stringify(ran));
    const L = p.F.ezAlerts();
    ok(!L.some((a) => a.id.includes(':exp:')), 'reason: ez_group_earlier_code_does_not_alert ' + JSON.stringify(L));
    // f163c M1:每方案自己的上限、自己的一則;兩組都過 80% ⇒ 兩則,id 帶組鍵;按掉一組不影響另一組
    ok(L.some((a) => a.id === 'ez:cust1:use:80') && L.some((a) => a.id === 'ez:cust2:use:80') && !L.some((a) => /^ez:h[0-9]:use:/.test(a.id)), 'reason: ez_group_disk_alert_per_plan ' + JSON.stringify(L));
    await p.F.ezClick({ closest: () => ({ dataset: { ez: 'ack', ezal: 'ez:cust1:use:80' } }) });
    ok(!p.F.ezAlerts().some((a) => a.id === 'ez:cust1:use:80') && p.F.ezAlerts().some((a) => a.id === 'ez:cust2:use:80'), 'reason: ez_group_disk_ack_one_plan_only');
    await p.F.ezClick({ closest: () => ({ dataset: { ez: 'del', ezid: 'h1' } }) }); h = p.F.ezHtml();
    ok(/data-ez="delok" data-ezid="h1"/.test(h) && h.includes('從這台移除 Ez2 主機 #abcd0001'), 'reason: ez_group_remove_earlier_code_asks_in_card');
    // 6770f 22:53:主碼用 aibd 頂層 groups[].actor(owner、未到期、最晚到期);viewer 到期較晚也不當主碼;沒給 groups 時自己先挑 owner
    const v = mk(); v.F.ezS().list = [Object.assign({}, row, { id: 'o1', code: 'abcd0011', expires_at: far, group: { key: 'cust5', name: 'Max', name_state: 'ok' } }), Object.assign({}, row, { id: 'v1', code: 'abcd0012', role: 'viewer', expires_at: later, group: { key: 'cust5', name: 'Max', name_state: 'ok' } })];
    let vh = v.F.ezHtml(); ok(vh.includes('>授權碼 #abcd0011') && vh.includes('另有較早到期的授權碼 #abcd0012'), 'reason: ez_group_owner_before_later_viewer');
    v.F.ezS().groups = [{ customer: 'cust5', actor: 'v1', ids: ['v1', 'o1'] }]; vh = v.F.ezHtml(); ok(vh.includes('>授權碼 #abcd0012') && !vh.includes('>授權碼 #abcd0011'), 'reason: ez_group_uses_aibd_actor');
    ok(vh.includes('>Max<'), 'reason: ez_group_title_from_list_name');
    const q = mk(); q.F.ezS().list = [Object.assign({}, row, { id: 'h7', code: 'abcd0007', expires_at: soon, group: { key: 'cust7', name: 'Go', name_state: 'ok' } })];
    ok(q.F.ezAlerts().some((a) => a.id.startsWith('ez:cust7:exp:') && a.text.includes('Go')), 'reason: ez_group_expiry_alert_follows_plan ' + JSON.stringify(q.F.ezAlerts()));
  }
  { // 批 1 通知(定稿第 13 / 16 節):授權 ≤ 3 天、磁碟 >= 80%;右下浮一次、右上留到按知道了;已讀記 localStorage
    const p = mk(), store = {}, pushed = []; p.localStorage = { getItem: (k) => (k in store ? store[k] : null), setItem: (k, v) => { store[k] = String(v); } }; p.ntPush = (o) => pushed.push(o);
    const now = Math.floor(Date.now() / 1000), soon = now + 2 * 86400, three = now + 3 * 86400 - 600, far = now + 30 * 86400;
    p.F.ezS().list = [Object.assign({}, row, { id: 'h1', expires_at: soon }), Object.assign({}, row, { id: 'h2', code: 'abcd0002', expires_at: far }), Object.assign({}, row, { id: 'h3', code: 'abcd0003', expires_at: soon, state: 'expired' }), Object.assign({}, row, { id: 'h4', code: 'abcd0004', expires_at: three }), Object.assign({}, row, { id: 'h5', code: 'abcd0005', expires_at: far })];
    const DU = { h2: [85e8], h4: [8e9], h5: [8e9, null] }; // h4 剛好 3 天 + 剛好 80%(f163c L3);h5 一站讀不到、讀得到的已 80%(M1)
    p.reply.ez2_host_run = (x) => (x.action === 'sites' ? { done: true, sites: (DU[x.id] || [1e8]).map((v, i) => ({ domain: 's' + i + '.example.tw', state: 'running' })) } : x.action === 'usage' ? { done: true, usage: (DU[x.id] || [1e8]).map((v, i) => ({ domain: 's' + i + '.example.tw', disk_used: v })) } : x.action === 'plan' ? { done: true, plan: { disk_cap: 1e10, sites: 'none', term: 'none' } } : null);
    for (let i = 0; i < 4; i++) { p.F.ezHtml(); await tick(); await tick(); }
    let L = p.F.ezAlerts();
    ok(L.length === 5 && L.some((a) => a.id.startsWith('ez:h1:exp:') && a.text.includes('還剩 2 天')) && L.some((a) => a.id === 'ez:h2:use:80' && a.text.includes('85%(8.5 GB / 10.0 GB)')) && !L.some((a) => a.id.startsWith('ez:h3')), 'reason: ez_alerts_expiry_and_80 ' + JSON.stringify(L));
    ok(L.some((a) => a.id.startsWith('ez:h4:exp:') && a.text.includes('還剩 3 天')) && L.some((a) => a.id === 'ez:h4:use:80' && a.text.includes('80%(8.0 GB / 10.0 GB)')), 'reason: ez_alert_edge_3_days_80_percent ' + JSON.stringify(L));
    ok(L.some((a) => a.id === 'ez:h5:use:80' && a.text.includes('至少 80%(至少 8.0 GB / 10.0 GB)')), 'reason: ez_alert_unread_site_still_alerts ' + JSON.stringify(L));
    ok(pushed.length === 5 && pushed.every((o) => o.kind === 'ez'), 'reason: ez_alert_toast_once_per_id ' + pushed.length);
    ok(pushed.every((o) => L.some((a) => a.id === o.id)), 'reason: ez_alert_toast_carries_id ' + JSON.stringify(pushed.map((o) => o.id)));
    let a = p.F.ezAlertHtml(); ok((a.match(/data-ez="ack"/g) || []).length === 5 && a.includes('class="rdcard ezal"'), 'reason: ez_alert_in_decide_box');
    const dropped = []; p.ntDropId = (v) => dropped.push(v);
    const id2 = L.find((x) => x.id.startsWith('ez:h2')).id;
    await p.F.ezClick({ closest: () => ({ dataset: { ez: 'ack', ezal: 'ez:h1:rm -rf:2026-01-01' } }) }); ok(p.F.ezAlerts().length === 5, 'reason: ez_alert_ack_only_known_shape');
    await p.F.ezClick({ closest: () => ({ dataset: { ez: 'ack', ezal: id2 } }) }); L = p.F.ezAlerts();
    ok(L.length === 4 && JSON.parse(store['aib.ez.alert.seen']).includes(id2), 'reason: ez_alert_ack_remembered');
    ok(dropped.length === 1 && dropped[0] === id2, 'reason: ez_alert_ack_drops_toast ' + JSON.stringify(dropped));
    const p2 = mk(); p2.localStorage = { getItem: () => { throw new Error('blocked'); }, setItem: () => { throw new Error('blocked'); } }; p2.F.ezS().list = [Object.assign({}, row, { expires_at: soon })]; ok(p2.F.ezAlerts().length === 1, 'reason: ez_alert_works_without_storage');
    ok(ws.includes("const all = Math.max(n, evCount(1, evByCls())) + (rd ? 1 : 0), rest = all - n - (rd ? 1 : 0);") && ws.includes('const rd = rdc + ezal;'), 'reason: ez_alert_counted_in_badge');
  }
  q.reply.ez2_host_run = ezE('ez2_refused'); delete q.F.ezS().run.h1; q.F.ezHtml(); await tick(); await tick(); ok(q.F.ezHtml().includes('主機不允許這個動作'), 'reason: ez_run_error_words');
  for (const [state, want] of [['expired', '測試碼已過期'], ['no_endpoint', '還沒準備好']]) { q.F.ezS().list[0].state = state; ok(/data-ezt="sites"[^>]* disabled/.test(q.F.ezHtml()) && q.F.ezHtml().includes(want), 'reason: ez_card_state ' + state); }
  await q.F.ezClick({ closest: () => ({ dataset: { ez: 'del', ezid: 'h1' } }) }); ok(!q.calls.some(([t]) => /ez2_host_remove/.test(t)) && q.F.ezHtml().includes('從這台移除 Ez2 主機 #9f3a11c0?只刪這台的紀錄,不會撤銷主機那邊。 已發的測試碼最晚 2026-12-07 失效') && !/指紋|Touch ID/.test((q.F.ezHtml().match(/<div class="cfm rgc">.*?<\/div>/) || [''])[0]) && /<div class="cfm rgc">/.test(q.F.ezHtml()), 'reason: ez_remove_asks_first ' + q.F.ezHtml().slice(q.F.ezHtml().indexOf('hscx'), q.F.ezHtml().indexOf('hscx') + 700));
  q.reply.ez2_host_remove = { done: true }; await q.F.ezClick({ closest: () => ({ dataset: { ez: 'delok', ezid: 'h1' } }) }); ok(q.calls.some(([t, x]) => t === 'ez2_host_remove' && x.id === 'h1') && !q.calls.some(([t]) => t === 'fp:ez2_host_remove') && q.F.ezS().msg.text.startsWith('已從這台移除 Ez2 主機 #9f3a11c0 · 已發的測試碼最晚 2026-12-07'), 'reason: ez_remove_sends');
  ok(ws.includes("if (x.closest('[data-ez]') && await ezClick(x)) return;") && ws.includes("if (typeof ezHtml === 'function') m.th += ezHtml();") && ws.includes("e.target.dataset.ezf && S.ez) { if (typeof ezTyped === 'function' && ezTyped(e.target)) return; S.ez[e.target.dataset.ezf] = e.target.value; return; }") && ws.includes("if (ezf) { const zi = document.querySelector('[data-ezf]');"), 'reason: ez_wired');
  ok(ws.includes("ez2_host_add: () => ['加入 Ez2 主機'") && !ws.includes("ez2_host_remove: (b) =>"), 'reason: ez_fingerprint_cards');
  ok(ws.includes("    { const z = document.querySelector('.ezbox'), r = z && z.getBoundingClientRect(); if (r && r.width && r.height) holes.push(gRect(r, 4)); }"), 'reason: ez_box_not_dimmed_by_the_guide');
  { const css = fs.readFileSync(path.join(__dirname, '../dist/ws.css'), 'utf8'); ok(css.includes('.ezli{display:flex;align-items:center;gap:8px;width:100%;min-height:40px;') && css.includes('.ezsb{flex:1 1 0;min-height:36px;') && css.includes('.ezacts .go,.ezacts .k{min-height:40px;') && css.includes('.ezmb{border:0;background:transparent;font:inherit;display:flex;align-items:center;justify-content:center;width:32px;height:32px;'), 'reason: ez_r2_touch_sizes'); }
  // 代管網站生命週期（D 契約）:能力閘門、新增規劃→Hello→輪詢、封存兩次確認→不硬編期限→Hello→needs_recovery
  {
    const lc = mk({ acts: ['ez2_host_add', 'ez2_host_list', 'ez2_host_run', 'ez2_site_create_plan', 'ez2_site_archive_plan', 'ez2_site_lifecycle_apply', 'ez2_site_lifecycle_status'] });
    lc.F.ezS().list = [Object.assign({}, row, { actions: ACTS, site_ops: { create: true } })];
    lc.reply.ez2_host_run = (x) => (x.action === 'sites' ? { done: true, sites: [{ domain: 'shop.example.tw', state: 'running', site_code: 'jn-115', can_archive: true }, { domain: 'ro.example.tw', state: 'running', site_code: 'jn-116' }] } : { done: true });
    lc.F.ezHtml(); await tick(); await tick();
    await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'site', ezid: 'h1', ezs: 'shop.example.tw' } }) });
    const h0 = lc.F.ezHtml();
    ok(h0.includes('data-ez="lcnew"') && h0.includes('data-ez="arch"') && h0.includes('data-ezsc="jn-115"'), 'reason: ez_lc_buttons_gated_by_capability');
    { const keep = lc.reply.ez2_site_archive_plan; lc.reply.ez2_site_archive_plan = () => { throw Object.assign(new Error('x'), { body: { code: 'ez2_refused' } }); }; // 3e53b 02:1x:開關沒開 = gate 一種拒絕,翻成人話
      await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'arch', ezid: 'h1', ezs: 'shop.example.tw', ezsc: 'jn-115' } }) });
      const hr = lc.F.ezHtml(); lc.reply.ez2_site_archive_plan = keep; delete lc.F.ezS().run.h1.lc;
      ok(hr.includes('主機沒有收這個動作：主機還沒開放開站 / 關站，或這個網域 / 站不在你的方案裡。沒有改任何東西。') && !lc.calls.some(([t]) => t.startsWith('fp:')), 'reason: ez_lc_gate_refused_says_not_open ' + hr); ok(!hr.includes('本人驗證金鑰沒有登記'), 'reason: ez_lc_plan_refused_no_key_line'); }
    { const H = lc.F.ezS().list[0], keep = H.site_ops; // ebab8 02:11:aibd 只送 {zones};owner + 合法 zones 就畫開站鈕,viewer / 空 zones / 沒 site_ops 不畫
      H.site_ops = { zones: ['zone.example'] }; const z1 = lc.F.ezHtml();
      H.role = 'viewer'; const z2 = lc.F.ezHtml(); H.role = 'owner';
      H.site_ops = { zones: [] }; const z3 = lc.F.ezHtml(); delete H.site_ops; const z4 = lc.F.ezHtml(); H.site_ops = keep;
      ok(z1.includes('data-ez="lcnew"') && !z2.includes('data-ez="lcnew"') && !z3.includes('data-ez="lcnew"') && !z4.includes('data-ez="lcnew"'), 'reason: ez_lc_create_from_owner_zones'); }
    await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'site', ezid: 'h1', ezs: 'ro.example.tw' } }) });
    ok(!lc.F.ezHtml().includes('data-ez="arch"'), 'reason: ez_lc_archive_hidden_without_can_archive');
    await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'site', ezid: 'h1', ezs: 'shop.example.tw' } }) });
    // 新增網站：規劃不觸發 fingerAct，缺必要欄不給確認，齊備才可 apply 並於 succeeded 後重讀 sites；提示字依 zones 動態產生且不硬編客戶網域
    await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcnew', ezid: 'h1' } }) });
    ok(lc.F.ezHtml().includes('placeholder="網域 / 子網域"'), 'reason: ez_lc_placeholder_fallback');
    lc.F.ezS().list[0].site_ops.zones = ['zone.example'];
    ok(lc.F.ezHtml().includes('placeholder="網域 / 子網域"') && !lc.F.ezHtml().includes('zone.example'), 'reason: ez_lc_placeholder_same_with_zones');
    ok(ws.includes('h.site_ops.zones') && /siteDomPh:\s*'網域 \/ 子網域'/.test(ws) && !ws.includes('siteDomPhZone') && !/siteDomPh[^,]*\.(com|net|org|dev|io|tw|jp|kr)\b/i.test(ws), 'reason: ez_lc_no_hardcoded_customer_domain');
    // 開站區域(20:40 契約):動作表上有 site-ops-zones 才送;頂層 zones 放到 h.site_ops.zones、壞值剔除;create_plan 成功回的頂層 zones 也採用;表上沒有就不送
    {
      const ZA = { name: 'site-ops-zones', arg: 'none', min_role: 'viewer', writes: false, finger: false, out: 'zones' };
      const keepActs = lc.F.ezS().list[0].actions, keepRun = lc.reply.ez2_host_run;
      delete lc.F.ezS().list[0].site_ops.zones; delete (lc.F.ezS().run.h1.got || {})['site-ops-zones'];
      let n0 = lc.calls.filter(([t, x]) => t === 'ez2_host_run' && x && x.action === 'site-ops-zones').length;
      await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcnew', ezid: 'h1' } }) });
      ok(lc.calls.filter(([t, x]) => t === 'ez2_host_run' && x && x.action === 'site-ops-zones').length === n0 && !lc.F.ezS().list[0].site_ops.zones, 'reason: ez_lc_zones_not_asked_without_action_row');
      lc.F.ezS().list[0].actions = keepActs.concat([ZA]);
      lc.reply.ez2_host_run = (x) => (x.action === 'site-ops-zones' ? { done: true, zones: ['Zone2.Example', 'bad zone', 7, '192.0.2.4', '10.0.0.7'] } : keepRun(x));
      await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcnew', ezid: 'h1' } }) });
      ok(JSON.stringify(lc.F.ezS().list[0].site_ops.zones) === '["zone2.example"]' && lc.F.ezS().list[0].site_ops.create === true, 'reason: ez_lc_zones_from_host_run ' + JSON.stringify(lc.F.ezS().list[0].site_ops));
      ok(lc.F.ezHtml().includes('placeholder="網域 / 子網域"') && !lc.F.ezHtml().includes('zone2.example'), 'reason: ez_lc_zones_not_in_placeholder');
      lc.reply.ez2_host_run = (x) => (x.action === 'site-ops-zones' ? { done: true } : keepRun(x));
      lc.F.ezS().list[0].site_ops.zones = ['keep.example'];
      delete lc.F.ezS().run.h1.got['site-ops-zones'];
      await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcnew', ezid: 'h1' } }) });
      ok(JSON.stringify(lc.F.ezS().list[0].site_ops.zones) === '["keep.example"]', 'reason: ez_lc_zones_missing_does_not_fill');
      lc.reply.ez2_site_create_plan = { plan_id: 'pz', plan_sha256: 'shaz', expires_at: '2026-12-01T12:00:00Z', summary: { action: 'create', domain: 'a.zone3.example', preset: 'wp-std', dns_impact: 'A' }, zones: ['zone3.example'] };
      lc.F.ezS().run.h1.lc.domain = 'a.zone3.example';
      await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcplan', ezid: 'h1' } }) });
      ok(JSON.stringify(lc.F.ezS().list[0].site_ops.zones) === '["zone3.example"]', 'reason: ez_lc_zones_from_create_plan');
      lc.F.ezS().list[0].actions = keepActs; lc.reply.ez2_host_run = keepRun; lc.F.ezS().list[0].site_ops.zones = ['zone.example'];
      await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcnew', ezid: 'h1' } }) });
    }
    lc.F.ezS().run.h1.lc.domain = 'new.example.tw';
    lc.reply.ez2_site_create_plan = { plan_id: 'p0', plan_sha256: 'sha0', expires_at: '2026-12-01T12:00:00Z', summary: { action: 'create', domain: 'new.example.tw', preset: 'wp-std' } };
    await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcplan', ezid: 'h1' } }) });
    ok(!lc.F.ezHtml().includes('data-ez="lcapply"'), 'reason: ez_lc_missing_summary_blocks_confirm');
    lc.reply.ez2_site_create_plan = { plan_id: 'p1', plan_sha256: 'sha1', expires_at: '2026-12-01T12:00:00Z', summary: { action: 'create', domain: 'new.example.tw', preset: 'wp-std', dns_impact: 'A -> host' } };
    await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcplan', ezid: 'h1' } }) });
    ok(!lc.calls.some(([t]) => t.startsWith('fp:')) && lc.F.ezHtml().includes('wp-std') && lc.F.ezHtml().includes('A -&gt; host'), 'reason: ez_lc_create_plan_without_hello');
    { // ebab8 / Andy 04:2x:有效期寫本地時刻;aibd 送 unix 秒
      const E0 = 1796152517, d = new Date(E0 * 1000), p = (n) => String(n).padStart(2, '0'), want = `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
      const keepP = lc.F.ezS().run.h1.lc.plan; lc.F.ezS().run.h1.lc.plan = Object.assign({}, keepP, { expires_at: E0 }); const hx = lc.F.ezHtml();
      lc.F.ezS().run.h1.lc.plan = Object.assign({}, keepP, { expires_at: '2026-12-01T12:00:00Z' }); const hi = lc.F.ezHtml(); const di = new Date(Date.parse('2026-12-01T12:00:00Z')), wi = `${di.getFullYear()}-${p(di.getMonth() + 1)}-${p(di.getDate())} ${p(di.getHours())}:${p(di.getMinutes())}`;
      lc.F.ezS().run.h1.lc.plan = Object.assign({}, keepP, { expires_at: '2026-12-01' }); const hd = lc.F.ezHtml(); lc.F.ezS().run.h1.lc.plan = keepP;
      ok(hx.includes('計畫有效至 ' + want) && hi.includes('計畫有效至 ' + wi) && hd.includes('計畫有效至 2026-12-01<'), 'reason: ez_lc_plan_expiry_local_time ' + want + ' | ' + (hx.match(/計畫有效至[^<]*/) || [''])[0]);
    }
    ok(lc.F.ezHtml().includes('<div class="apn ezhello">接下來跳出的 Hello / 指紋，是要新增網站 new.example.tw</div>'), 'reason: ez_lc_create_hello_line ' + lc.F.ezHtml());
    lc.reply.ez2_site_lifecycle_apply = { operation_id: 'op1', state: 'queued' };
    lc.reply.ez2_site_lifecycle_status = { operation_id: 'op1', state: 'succeeded', result: { site_code: 'jn-117', domain: 'new.example.tw' } };
    await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcapply', ezid: 'h1' } }) });
    await tick(); await tick();
    ok(lc.calls.some(([t, b]) => t === 'fp:ez2_site_lifecycle_apply' && b.plan_id === 'p1') && lc.F.ezHtml().includes('已新增網站 new.example.tw'), 'reason: ez_lc_create_apply_and_succeeded');
    { // 08de5 03:38:apply 後第一次 status 撞同卡 1 秒一次(429 ez2_too_fast)⇒ 再等、不停輪詢、不寫錯;第二次 succeeded 才收尾
      const keepS = lc.reply.ez2_site_lifecycle_status; let n429 = 0;
      lc.reply.ez2_site_lifecycle_status = (x) => { if (n429++ === 0) throw Object.assign(new Error('x'), { body: { code: 'ez2_too_fast' } }); return { operation_id: x.operation_id, state: 'succeeded', result: { site_code: 'jn-118', domain: 'slow.example.tw' } }; };
      lc.reply.ez2_site_lifecycle_apply = { operation_id: 'op429', state: 'queued' };
      lc.reply.ez2_site_create_plan = { plan_id: 'p429', plan_sha256: 'sha429', expires_at: '2026-12-01T12:00:00Z', summary: { action: 'create', domain: 'slow.example.tw', preset: 'wp-std', dns_impact: 'A' } };
      await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcnew', ezid: 'h1' } }) }); lc.F.ezS().run.h1.lc.domain = 'slow.example.tw';
      await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcplan', ezid: 'h1' } }) });
      await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcapply', ezid: 'h1' } }) });
      for (let i = 0; i < 40 && !lc.F.ezHtml().includes('已新增網站 slow.example.tw'); i++) await new Promise((r) => setTimeout(r, 100));
      const h429 = lc.F.ezHtml(); lc.reply.ez2_site_lifecycle_status = keepS;
      ok(n429 === 2 && h429.includes('已新增網站 slow.example.tw') && !h429.includes('稍等') && !(lc.F.ezS().run.h1.lc || {}).err, 'reason: ez_lc_poll_waits_through_too_fast n=' + n429 + ' ' + h429.slice(0, 300));
      ok(ws.includes('for (const t0 = Date.now(); Date.now() - t0 < 900e3;) {') && !/for \(let n = 0; n < 90; n\+\+\) \{\n        const gap/.test(ws), 'reason: ez_lc_poll_limit_is_15_minutes');
      { // ebab8 03:4x:apply 403 forbidden 在跳 Hello 前就拒 ⇒ 照 reason 說人話;不認得的 reason 照舊
        const keepA = lc.reply.ez2_site_lifecycle_apply, said = {};
        for (const [k, body] of [['key', { code: 'forbidden', reason: 'owner_key_needed' }], ['lim', { code: 'forbidden', reason: 'pair_touch_limited', retry_hms: '03:52:10' }], ['badt', { code: 'forbidden', reason: 'pair_touch_limited', retry_hms: '<b>x</b>' }], ['busy', { code: 'forbidden', reason: 'pair_touch_busy' }], ['off', { code: 'forbidden', reason: 'owner_check_unavailable' }], ['other', { code: 'forbidden', reason: 'category_not_for_page' }]]) {
          lc.reply.ez2_site_lifecycle_apply = Object.assign(new Error('x'), { body });
          await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcnew', ezid: 'h1' } }) }); lc.F.ezS().run.h1.lc.domain = 'slow.example.tw';
          await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcplan', ezid: 'h1' } }) });
          await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcapply', ezid: 'h1' } }) });
          said[k] = String((lc.F.ezS().run.h1.lc || {}).err || '');
        }
        lc.reply.ez2_site_lifecycle_apply = keepA;
        ok(said.key.startsWith('這台電腦還沒有能簽章的本人驗證金鑰') && said.key.includes('請先按「啟用本人驗證」') && ws.includes("okInit: '啟用本人驗證'") && ws.includes('First press "Turn on owner check"') && ws.includes("okInit: 'Turn on owner check'") && said.off.startsWith('這台電腦的本人驗證現在用不了') && said.lim.includes('請在 03:52:10 之後再按一次') && said.badt.includes('什麼都沒送出。再按一次') && !said.badt.includes('<b>') && said.busy.startsWith('已經有一個 Hello 視窗') && !said.other.includes('本人驗證金鑰') && !said.other.includes('Hello 次數'), 'reason: ez_lc_forbidden_says_reason ' + JSON.stringify(said));
        ok((ws.match(/siteKeyNeeded: '/g) || []).length === 4 && (ws.match(/siteHelloLimit: '[^']*\{x\}/g) || []).length === 4 && (ws.match(/siteHelloAt: '[^']*\{x\}/g) || []).length === 4 && (ws.match(/siteHelloBusy: '/g) || []).length === 4 && (ws.match(/siteOwnerOff: '/g) || []).length === 4, 'reason: ez_lc_forbidden_words_four_languages');
      }
      ok(ws.includes("if (ezCodeOf(e) === 'ez2_too_fast') continue; throw e;") && ws.includes("L.confirm2 = false; ezLcSaveOp(id, op); R.at = Date.now();"), 'reason: ez_lc_poll_spaced_per_card'); // 第二輪合併:golive 也有同一段,這裡只認 apply 那處
    }
    // 自有網域 DNS 步驟(Andy 20:5x 三更正 / ebab8 20:55 TXT):create_plan 的 dns_target + verify_txt 留到完成;卡上一次顯示 A 與 TXT 兩條;表上有 site-dns-check 才有「檢查 DNS」;沒指到寫還沒指過來;live 才寫已上線
    {
      const DA = { name: 'site-dns-check', arg: 'site', min_role: 'viewer', writes: false, finger: false, out: 'dns' };
      const keepActs = lc.F.ezS().list[0].actions, keepRun = lc.reply.ez2_host_run, TV = 'abcdefghijklmnop0123456789ABCDEF';
      const OK_TXT = { name: '_ez2-verify.own.example', value: TV }, NAMES = ['own.example', 'www.own.example'];
      let opn = 0;
      const go = async (plan, res, st) => {
        const op = 'opd' + (++opn);
        lc.reply.ez2_site_create_plan = Object.assign({ plan_id: 'pd', plan_sha256: 'shad', expires_at: '2026-12-01T12:00:00Z', summary: { action: 'create', domain: 'own.example', preset: 'wp-std', dns_impact: 'A' } }, plan);
        lc.reply.ez2_site_lifecycle_apply = { operation_id: op, state: 'queued' };
        lc.reply.ez2_site_lifecycle_status = { operation_id: op, state: st || 'succeeded', result: Object.assign({ site_code: 'jn-120', domain: 'own.example' }, res) };
        if (lc.F.ezS().run.h1.got) delete lc.F.ezS().run.h1.got['site-dns-check:own.example'];
        await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcnew', ezid: 'h1' } }) });
        lc.F.ezS().run.h1.lc.domain = 'own.example';
        await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcplan', ezid: 'h1' } }) });
        await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcwwwgo', ezid: 'h1' } }) });
        await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcapply', ezid: 'h1' } }) });
        await tick(); await tick();
        return lc.F.ezHtml();
      };
      let h = await go({ dns_target: '192.0.2.7', dns_names: NAMES, verify_txt: OK_TXT }, {});
      ok(h.includes('把 own.example / www.own.example 的 A 記錄指到 192.0.2.7') && h.includes('再加一筆 TXT 記錄：名稱 _ez2-verify.own.example，值 ' + TV), 'reason: ez_dns_plan_a_and_txt_shown');
      ok(!h.includes('data-ez="lcdns"'), 'reason: ez_dns_no_button_without_row');
      // 6770f 22:04:create_plan 只帶 dns_target + verify_txt,dns_names 在 status 結果;狀態 waiting_dns 也要收尾畫 DNS 步驟
      h = await go({ dns_target: '192.0.2.7', verify_txt: OK_TXT }, { dns_names: NAMES }, 'waiting_dns');
      ok(h.includes('<div class="apn">站已建好，還沒上線：等你把 DNS 指過來</div>') && !h.includes('已新增網站 own.example') && !h.includes('<div class="trm ok">') && h.includes('把 own.example / www.own.example 的 A 記錄指到 192.0.2.7') && h.includes('TXT 記錄') && !h.includes('執行中'), 'reason: ez_dns_waiting_dns_state_finishes');
      h = await go({ dns_target: '192.0.2.7', dns_names: NAMES, verify_txt: { name: '_ez2-verify.other.example', value: TV } }, {});
      ok(h.includes('A 記錄指到 192.0.2.7') && !h.includes('TXT 記錄'), 'reason: ez_dns_txt_name_must_match');
      for (const bad of ['_acme-challenge.own.example', 'own.example', 'x_ez2-verify.own.example']) {
        h = await go({ dns_target: '192.0.2.7', dns_names: NAMES, verify_txt: { name: bad, value: TV } }, {});
        ok(h.includes('A 記錄指到 192.0.2.7') && !h.includes('TXT 記錄'), 'reason: ez_dns_txt_same_domain_wrong_prefix ' + bad);
      }
      h = await go({ dns_target: '192.0.2.7', dns_names: NAMES, verify_txt: { name: '_ez2-verify.own.example', value: 'short"<b>' } }, {});
      ok(h.includes('A 記錄指到 192.0.2.7') && !h.includes('TXT 記錄'), 'reason: ez_dns_txt_value_shape');
      h = await go({ dns_target: '999.0.2.7', dns_names: NAMES, verify_txt: OK_TXT }, {});
      ok(!h.includes('A 記錄') && !h.includes('999.0.2.7'), 'reason: ez_dns_bad_target_shows_nothing');
      h = await go({ dns_target: '192.0.2.7', dns_names: NAMES, verify_txt: OK_TXT }, { dns_target: '192.0.2.9' });
      ok(h.includes('A 記錄指到 192.0.2.9') && !h.includes('192.0.2.7'), 'reason: ez_dns_result_target_wins');
      lc.F.ezS().list[0].actions = keepActs.concat([DA]);
      let G = { done: true, dns: [{ name: 'own.example', ok: true }, { name: 'www.own.example', ok: false }], live: false };
      lc.reply.ez2_host_run = (x) => (x.action === 'site-dns-check' ? G : keepRun(x));
      h = await go({ dns_target: '192.0.2.7', dns_names: NAMES, verify_txt: OK_TXT }, {});
      ok(h.includes('data-ez="lcdns"') && !h.includes('DNS 還沒指過來'), 'reason: ez_dns_button_with_row');
      const n0 = lc.calls.length;
      await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcdns', ezid: 'h1' } }) });
      const sent = lc.calls.slice(n0).filter(([t, x]) => t === 'ez2_host_run' && x && x.action === 'site-dns-check');
      ok(sent.length === 1 && JSON.stringify(sent[0][1]) === '{"id":"h1","action":"site-dns-check","site":"own.example"}', 'reason: ez_dns_check_sends_site ' + JSON.stringify(sent));
      h = lc.F.ezHtml();
      ok(h.includes('own.example：已指到') && h.includes('www.own.example：還沒指到') && h.includes('DNS 還沒指過來；明天起可改用 Cloudflare 權杖自動設定') && h.includes('data-ez="lcdns"') && !h.includes('網站已上線'), 'reason: ez_dns_check_rows_not_yet');
      G = { done: true, dns: [{ name: 'own.example', ok: true }, { name: 'www.own.example', ok: true }], live: true };
      await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcdns', ezid: 'h1' } }) });
      h = lc.F.ezHtml();
      ok(h.includes('網站已上線') && !h.includes('data-ez="lcdns"') && !h.includes('DNS 還沒指過來'), 'reason: ez_dns_live');
      lc.F.ezS().list[0].actions = keepActs; lc.reply.ez2_host_run = keepRun;
      ok(['domain_ip_literal', 'domain_platform_zone', 'domain_public_suffix', 'custom_domain_off', 'dns_txt_not_ready', 'dns_not_reaching', 'cert_failed', 'cert_backoff', 'health_failed', 'platform_not_shielded', 'domain_taken', 'dns_name_taken', 'siteCreatedWaitDns', 'siteDnsTodo', 'siteDnsTxt', 'siteDnsNotYet', 'siteDnsCheck', 'siteWaitDns', 'siteWwwAsk', 'siteWwwBoth', 'siteWwwBothH', 'siteWwwOnly', 'siteWwwOnlyH', 'siteWwwBack', 'siteWwwGo', 'siteWwwPending', 'siteCopyA', 'siteCopyTxtN', 'siteCopyTxtV', 'siteCopyFail', 'siteDnsAOk', 'siteDnsANo', 'siteDnsTxtOk', 'siteDnsTxtNo', 'siteDnsWhyMissing', 'siteDnsWhyWrong', 'siteDnsWhyOne', 'siteDnsWhyErr', 'siteDnsProxy', 'siteGolive', 'siteGoliveRun'].every((k) => ws.split(k + ': \'').length === 5) && /v === 'waiting_dns' \? ezW\('siteWaitDns'\)/.test(ws) && ws.split("ezW('siteDnsTodo'").length === 2, 'reason: ez_dns_words_four_langs');
      // 12-02 自有網域分流 + 根網域 www 確認 + DNS 複製鈕 + a_ok/txt_ok + 上線鈕
      {
        for (const pzDom of ['sub.zone.example', 'zone.example']) {
          const nPlan0 = lc.calls.length;
          lc.F.ezS().list[0].site_ops.zones = ['zone.example'];
          lc.reply.ez2_site_create_plan = { plan_id: 'pz2', plan_sha256: 'shaz2', expires_at: '2026-12-01T12:00:00Z', summary: { action: 'create', domain: pzDom, preset: 'wp-std', dns_impact: 'A' } };
          await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcnew', ezid: 'h1' } }) });
          lc.F.ezS().run.h1.lc.domain = pzDom;
          await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcplan', ezid: 'h1' } }) });
          ok(lc.calls.slice(nPlan0).some(([t, x]) => t === 'ez2_site_create_plan' && x && x.domain === pzDom && !x.www_mode) && !lc.F.ezHtml().includes('data-ez="lcwwwgo"'), 'reason: ez_platform_zone_skips_www_prompt ' + pzDom);
        }

        const nSub0 = lc.calls.length;
        lc.reply.ez2_site_create_plan = { plan_id: 'psub', plan_sha256: 'shasub', expires_at: '2026-12-01T12:00:00Z', summary: { action: 'create', domain: 'www.own.example', preset: 'wp-std', dns_impact: 'A' } };
        await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcnew', ezid: 'h1' } }) });
        lc.F.ezS().run.h1.lc.domain = 'www.own.example';
        await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcplan', ezid: 'h1' } }) });
        ok(lc.calls.slice(nSub0).some(([t, x]) => t === 'ez2_site_create_plan' && x && x.domain === 'www.own.example' && !x.www_mode) && !lc.F.ezHtml().includes('data-ez="lcwwwgo"'), 'reason: ez_www_subdomain_skips_www_prompt');

        const nRoot0 = lc.calls.length;
        await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcnew', ezid: 'h1' } }) });
        lc.F.ezS().run.h1.lc.domain = 'own.example';
        await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcplan', ezid: 'h1' } }) });
        ok(!lc.calls.slice(nRoot0).some(([t]) => t === 'ez2_site_create_plan'), 'reason: ez_root_domain_waits_for_www_confirm');
        const wh = lc.F.ezHtml();
        ok(wh.includes('data-ez="lcwwwgo"') && wh.includes('www.own.example') && wh.includes('自動轉址到 own.example') && wh.includes('不啟用 www.own.example'), 'reason: ez_root_domain_www_prompt_copy');
        await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcwwwback', ezid: 'h1' } }) });
        ok(!lc.F.ezHtml().includes('data-ez="lcwwwgo"') && lc.F.ezHtml().includes('data-ez="lcplan"'), 'reason: ez_www_back_returns_to_input');
        await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcplan', ezid: 'h1' } }) });
        await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcwww', ezid: 'h1', ezv: 'apex_only' } }) });
        const nGo0 = lc.calls.length;
        lc.reply.ez2_site_create_plan = { plan_id: 'papex', plan_sha256: 'shaapex', expires_at: '2026-12-01T12:00:00Z', summary: { action: 'create', domain: 'own.example', preset: 'wp-std', dns_impact: 'A' } };
        await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcwwwgo', ezid: 'h1' } }) });
        ok(lc.calls.slice(nGo0).some(([t, x]) => t === 'ez2_site_create_plan' && x && x.domain === 'own.example' && !('www_mode' in x)), 'reason: ez_www_confirm_submits_without_unknown_field');

        // M2 + L1: 有 ez2_site_create_plan_www 能力才送 www_mode；www_mode_required 補問、www_mode_not_root 重送
        const kWww = mk({ acts: ['ez2_host_add', 'ez2_host_list', 'ez2_host_run', 'ez2_site_create_plan', 'ez2_site_create_plan_www', 'ez2_site_lifecycle_apply', 'ez2_site_lifecycle_status'] });
        kWww.F.ezS().list = [Object.assign({}, row, { actions: ACTS, site_ops: { create: true, zones: ['zone.example'] } })];
        kWww.F.ezS().run.h1 = { got: { sites: { done: true, sites: [] } } };
        kWww.reply.ez2_host_run = { done: true, zones: ['zone.example'] };
        kWww.reply.ez2_site_create_plan = { plan_id: 'pw', plan_sha256: 'shaw', expires_at: '2026-12-01T12:00:00Z', summary: { action: 'create', domain: 'own.example', preset: 'wp-std', dns_impact: 'A' } };
        await kWww.F.ezClick({ closest: () => ({ dataset: { ez: 'lcnew', ezid: 'h1' } }) });
        kWww.F.ezS().run.h1.lc.domain = 'own.example';
        await kWww.F.ezClick({ closest: () => ({ dataset: { ez: 'lcplan', ezid: 'h1' } }) });
        ok(!kWww.F.ezHtml().includes('主機開放後才生效'), 'reason: ez_www_pending_hidden_when_supported');
        await kWww.F.ezClick({ closest: () => ({ dataset: { ez: 'lcwww', ezid: 'h1', ezv: 'apex_only' } }) });
        await kWww.F.ezClick({ closest: () => ({ dataset: { ez: 'lcwwwgo', ezid: 'h1' } }) });
        ok(kWww.calls.some(([t, x]) => t === 'ez2_site_create_plan' && x && x.www_mode === 'apex_only'), 'reason: ez_www_mode_sent_when_supported');
        kWww.reply.ez2_site_create_plan = Object.assign(new Error('req'), { body: { code: 'www_mode_required' } });
        await kWww.F.ezClick({ closest: () => ({ dataset: { ez: 'lcnew', ezid: 'h1' } }) });
        kWww.F.ezS().run.h1.lc.domain = 'sub.own.example';
        await kWww.F.ezClick({ closest: () => ({ dataset: { ez: 'lcplan', ezid: 'h1' } }) });
        ok(kWww.F.ezHtml().includes('data-ez="lcwwwgo"') && !kWww.F.ezHtml().includes('trm bad'), 'reason: ez_www_mode_required_opens_prompt');

        const kGo = mk({ acts: ['ez2_host_add', 'ez2_host_list', 'ez2_host_run', 'ez2_site_create_plan', 'ez2_site_lifecycle_apply', 'ez2_site_lifecycle_status', 'ez2_site_golive'] });
        kGo.F.ezS().list = [Object.assign({}, row, { actions: ACTS.concat([DA]), site_ops: { create: true, zones: ['zone.example'] } })];
        const GO = [{ domain: 'own.example', state: 'running', site_code: 'abcd2345', can_golive: true }]; // 6770f 12:4x:閘 golive <網域> <碼> yes → aibd can_golive
        kGo.F.ezS().run.h1 = { got: { sites: { done: true, sites: GO } } };
        kGo.reply.ez2_site_create_plan = { plan_id: 'pgo', plan_sha256: 'shago', expires_at: '2026-12-01T12:00:00Z', summary: { action: 'create', domain: 'own.example', preset: 'wp-std', dns_impact: 'A' }, dns_target: '192.0.2.7', dns_names: NAMES, verify_txt: OK_TXT };
        kGo.reply.ez2_site_lifecycle_apply = { operation_id: 'opgo', state: 'queued' };
        kGo.reply.ez2_site_lifecycle_status = { operation_id: 'opgo', state: 'waiting_dns', result: { site_code: 'jn-121', domain: 'own.example' } };
        kGo.reply.ez2_host_run = (x) => (x.action === 'site-dns-check' ? { done: true, a_ok: true, txt_ok: false, txt_why: 'one_resolver', a_names_missing: ['www.own.example'], ready: false, live: false } : { done: true, sites: GO });
        const copied = [], ss = new Map();
        const ssObj = { getItem: (k) => (ss.has(k) ? ss.get(k) : null), setItem: (k, v) => ss.set(k, String(v)), removeItem: (k) => ss.delete(k) };
        kGo.navigator = { clipboard: { writeText: async (s) => { copied.push(s); } } };
        kGo.sessionStorage = ssObj;
        await kGo.F.ezClick({ closest: () => ({ dataset: { ez: 'lcnew', ezid: 'h1' } }) });
        kGo.F.ezS().run.h1.lc.domain = 'own.example';
        await kGo.F.ezClick({ closest: () => ({ dataset: { ez: 'lcplan', ezid: 'h1' } }) });
        await kGo.F.ezClick({ closest: () => ({ dataset: { ez: 'lcwwwgo', ezid: 'h1' } }) });
        await kGo.F.ezClick({ closest: () => ({ dataset: { ez: 'lcapply', ezid: 'h1' } }) });
        await tick(); await tick();
        let dh = kGo.F.ezHtml();
        ok(dh.includes('data-ez="lccp"') && dh.includes('data-ezcp="a"') && dh.includes('data-ezcp="txtn"') && dh.includes('data-ezcp="txtv"') && dh.includes('data-ez="lcgolive"'), 'reason: ez_dns_copy_and_golive_buttons_shown');
        await kGo.F.ezClick({ closest: () => ({ dataset: { ez: 'lccp', ezid: 'h1', ezcp: 'a' } }) });
        await kGo.F.ezClick({ closest: () => ({ dataset: { ez: 'lccp', ezid: 'h1', ezcp: 'txtn' } }) });
        await kGo.F.ezClick({ closest: () => ({ dataset: { ez: 'lccp', ezid: 'h1', ezcp: 'txtv' } }) });
        ok(copied[0] === '192.0.2.7' && copied[1] === '_ez2-verify.own.example' && copied[2] === TV && kGo.F.ezHtml().includes('已複製'), 'reason: ez_dns_copy_writes_clipboard');
        kGo.navigator = { clipboard: { writeText: async () => { throw new Error('denied'); } } };
        await kGo.F.ezClick({ closest: () => ({ dataset: { ez: 'lccp', ezid: 'h1', ezcp: 'a' } }) });
        ok(kGo.F.ezHtml().includes('複製沒成功，請手動選取複製'), 'reason: ez_dns_copy_fail_shows_hint');
        await kGo.F.ezClick({ closest: () => ({ dataset: { ez: 'lcdns', ezid: 'h1' } }) });
        dh = kGo.F.ezHtml();
        ok(dh.includes('A 記錄：已指到') && dh.includes('TXT 驗證：還沒讀到') && dh.includes('只有一部分的 DNS 看到') && dh.includes('www.own.example：還沒指到') && dh.includes('DNS 還沒指過來'), 'reason: ez_dns_separate_a_txt_ok');
        // L2: 真重新整理（全新 mk 實例共享同份 sessionStorage），卡在且不留舊檢查結果
        const kRef = mk({ acts: ['ez2_host_add', 'ez2_host_list', 'ez2_host_run', 'ez2_site_create_plan', 'ez2_site_lifecycle_apply', 'ez2_site_lifecycle_status', 'ez2_site_golive'] });
        kRef.sessionStorage = ssObj;
        kRef.F.ezS().list = [Object.assign({}, row, { actions: ACTS.concat([DA]), site_ops: { create: true, zones: ['zone.example'] } })];
        kRef.F.ezS().run.h1 = { got: { sites: { done: true, sites: GO } } };
        const rh = kRef.F.ezHtml();
        ok(rh.includes('data-ez="lccp"') && rh.includes('data-ez="lcgolive"') && !rh.includes('A 記錄：已指到'), 'reason: ez_dns_card_persists_across_refresh');
        // ebab8 12:20 / 6770f 12:4x:上線鈕只看主機每站的 can_golive;主機說 no、沒那列、別的站說 yes,都只畫「上線 · 即將開放」,按也不送
        for (const [nm, sites] of [['no', [{ domain: 'own.example', state: 'running', site_code: 'abcd2345', can_golive: false }]], ['none', []], ['other', [{ domain: 'own.example', state: 'running', site_code: 'abcd2345' }, { domain: 'other.example', state: 'running', site_code: 'efgh2345', can_golive: true }]], ['notbool', [{ domain: 'own.example', state: 'running', site_code: 'abcd2345', can_golive: 'yes' }]]]) {
          kRef.F.ezS().run.h1.got.sites = { done: true, sites }; kRef.reply.ez2_host_run = () => ({ done: true, sites });
          const nh = kRef.F.ezHtml(), n0 = kRef.calls.length;
          ok(!nh.includes('data-ez="lcgolive"') && /class="k ezsoon" disabled[^>]*>上線<small>/.test(nh) && nh.includes('data-ez="lccp"'), 'reason: ez_golive_soon_without_host_yes ' + nm);
          await kRef.F.ezClick({ closest: () => ({ dataset: { ez: 'lcgolive', ezid: 'h1' } }) });
          await tick(); await tick();
          ok(!kRef.calls.slice(n0).some(([t]) => t === 'fp:ez2_site_golive'), 'reason: ez_golive_click_without_host_yes_not_sent ' + nm);
        }
        kRef.F.ezS().run.h1.got.sites = { done: true, sites: GO };
        ok(kRef.F.ezCanGo(kRef.F.ezS().run.h1, 'OWN.example') === true && kRef.F.ezCanGo(kRef.F.ezS().run.h1, '') === false, 'reason: ez_golive_host_yes_by_domain');
        { const kNoAct = mk({ acts: ['ez2_host_add', 'ez2_host_list', 'ez2_host_run', 'ez2_site_create_plan', 'ez2_site_lifecycle_apply', 'ez2_site_lifecycle_status'] }); ok(kNoAct.F.ezCanGo({ got: { sites: { sites: GO } } }, 'own.example') === false, 'reason: ez_golive_needs_the_act_too'); }
        // 自有網域的 www 選項只看主機自己說的 custom_domain,不因 aibd 認得 golive 就當開放
        ok(kGo.F.ezCanWww({ site_ops: { custom_domain: true } }) === true && kGo.F.ezCanWww({ site_ops: { custom_domain: false } }) === false && kGo.F.ezCanWww({ site_ops: {} }) === false && kGo.F.ezCanWww(null) === false, 'reason: ez_www_follows_host_custom_domain');
        ok(kGo.F.EZ_W['zh-TW'].e.golive_not_ready.includes('上線還沒開放') && kGo.F.EZ_W['zh-TW'].e.golive_not_ready.includes('沒有被動到') && ['en', 'ja', 'ko'].every((l) => typeof kGo.F.EZ_W[l].e.golive_not_ready === 'string' && typeof kGo.F.EZ_W[l].siteGoliveS === 'string'), 'reason: ez_golive_not_ready_words');
        // M1 + L2: golive 回 {done:true, state:'running'} 不得寫「網站已上線」、DNS 卡要還在；重新整理後接回輪詢仍帶 DNS 卡，到 succeeded 才算上線
        kGo.reply.ez2_site_golive = { operation_id: 'opg1', state: 'running', done: true };
        kGo.reply.ez2_site_lifecycle_status = { operation_id: 'opg1', state: 'running' };
        const nLive0 = kGo.calls.length;
        await kGo.F.ezClick({ closest: () => ({ dataset: { ez: 'lcgolive', ezid: 'h1' } }) });
        const ghRun = kGo.F.ezHtml();
        ok(kGo.calls.slice(nLive0).some(([t, x]) => t === 'fp:ez2_site_golive' && x && x.host_id === 'h1' && x.domain === 'own.example') && !ghRun.includes('網站已上線') && ghRun.includes('上線中（申請憑證約 1–2 分）') && ghRun.includes('data-ez="lccp"'), 'reason: ez_golive_running_not_marked_live');
        kGo.reply.ez2_site_lifecycle_status = { operation_id: 'opg1', state: 'succeeded' };
        const ssRef = new Map([['ez2_lc_op:h1', JSON.stringify({ host_id: 'h1', operation_id: 'opg1', action: 'golive' })], ['ez2_lc_dns:h1', ss.get('ez2_lc_dns:h1')]]);
        const kGoRef = mk({ acts: ['ez2_host_add', 'ez2_host_list', 'ez2_host_run', 'ez2_site_create_plan', 'ez2_site_lifecycle_apply', 'ez2_site_lifecycle_status', 'ez2_site_golive'] });
        kGoRef.sessionStorage = { getItem: (k) => (ssRef.has(k) ? ssRef.get(k) : null), setItem: (k, v) => ssRef.set(k, String(v)), removeItem: (k) => ssRef.delete(k) };
        kGoRef.F.ezS().list = [Object.assign({}, row, { actions: ACTS.concat([DA]), site_ops: { create: true, zones: ['zone.example'] } })];
        kGoRef.F.ezS().run.h1 = { got: { sites: { done: true, sites: GO } } };
        kGoRef.reply.ez2_site_lifecycle_status = { operation_id: 'opg1', state: 'succeeded' };
        kGoRef.reply.ez2_host_run = { done: true, sites: GO };
        const ghRef = kGoRef.F.ezHtml();
        ok(ghRef.includes('上線中（申請憑證約 1–2 分）') && ghRef.includes('data-ez="lccp"'), 'reason: ez_golive_refresh_keeps_dns_card');
        await tick(); await new Promise((r) => setTimeout(r, 1200));
        for (let i = 0; i < 20 && !kGoRef.F.ezHtml().includes('網站已上線'); i++) await new Promise((r) => setTimeout(r, 100));
        ok(kGoRef.F.ezHtml().includes('網站已上線') && !kGoRef.F.ezHtml().includes('data-ez="lcgolive"'), 'reason: ez_dns_golive_finger_act_and_live');
        // 第二輪合併(ebab8 05:45 / fc7f9 MERGE-lcop):重新整理後接回 golive 操作，完成時是上線字、不是開站字;不認得的 action 不帶
        const reLc = async (action) => {
          const sm = new Map([['ez2_lc_op:h1', JSON.stringify({ host_id: 'h1', operation_id: 'opr1', action })]]);
          const k = mk({ acts: ['ez2_host_add', 'ez2_host_list', 'ez2_host_run', 'ez2_site_create_plan', 'ez2_site_lifecycle_apply', 'ez2_site_lifecycle_status', 'ez2_site_golive'] });
          k.sessionStorage = { getItem: (x) => (sm.has(x) ? sm.get(x) : null), setItem: (x, v) => sm.set(x, String(v)), removeItem: (x) => sm.delete(x) };
          k.F.ezS().list = [Object.assign({}, row, { actions: ACTS.concat([DA]), site_ops: { create: true, zones: ['zone.example'] } })];
          k.F.ezS().run.h1 = { got: { sites: { done: true, sites: [] } } };
          k.reply.ez2_host_run = () => ({ done: true, sites: [] });
          k.reply.ez2_site_lifecycle_status = { operation_id: 'opr1', state: 'succeeded', result: { domain: 'own.example' } };
          k.F.ezHtml();
          for (let i = 0; i < 30 && !/網站已上線|已新增網站/.test(k.F.ezHtml()); i++) await new Promise((r) => setTimeout(r, 100));
          return { h: k.F.ezHtml(), op: k.F.ezS().run.h1.lc && k.F.ezS().run.h1.lc.op };
        };
        { const g = await reLc('golive'); ok(g.h.includes('網站已上線') && !g.h.includes('已新增網站'), 'reason: ez_lc_reload_golive_stays_golive ' + g.h); }
        { const z = await reLc('zzz'); ok(z.op && z.op.action !== 'zzz' && !z.h.includes('網站已上線'), 'reason: ez_lc_reload_unknown_action_dropped ' + JSON.stringify(z.op)); }
      }
    }
    // 啟用本人驗證(Andy 21:2x):aibd 有 owner_key_status + owner_key_init 才畫;沒鑰匙才有鈕;按鈕走 fingerAct;成功畫指紋;狀態讀不到不畫鈕
    {
      const sitesRun = lc.reply.ez2_host_run, OKA = ['ez2_host_add', 'ez2_host_list', 'ez2_host_run', 'ez2_site_create_plan', 'ez2_site_lifecycle_apply', 'owner_key_status', 'owner_key_init'];
      const FA = 'SHA256:' + 'A'.repeat(43), FB = 'SHA256:' + 'B'.repeat(42) + 'Q';
      const okmk = async (status, acts) => { const k = mk({ acts: acts || OKA }); k.F.ezS().list = [Object.assign({}, row, { actions: ACTS })]; k.reply.ez2_host_run = sitesRun; k.reply.owner_key_status = status; k.F.ezHtml(); await tick(); await tick(); return k; };
      const okClick = (k) => k.F.ezClick({ closest: () => ({ dataset: { ez: 'okinit' } }) });
      ok(!lc.F.ezHtml().includes('data-ez="okinit"') && !lc.calls.some(([t]) => t === 'owner_key_status'), 'reason: ez_ok_hidden_without_acts');
      // 還沒有任何主機卡(Andy 在 andywin 22:34):盒子最上面就有「啟用本人驗證」,只一處
      {
        const k0 = mk({ acts: OKA }); k0.F.ezS().list = []; k0.reply.owner_key_status = { present: false };
        k0.F.ezHtml(); await tick(); await tick();
        const h0 = k0.F.ezHtml();
        ok(h0.split('data-ez="okinit"').length === 2 && h0.indexOf('data-ez="okinit"') < h0.indexOf('data-ez="open"'), 'reason: ez_ok_shown_with_no_card');
      }
      let k = await okmk({ present: false }, OKA.filter((a) => a !== 'owner_key_init'));
      ok(!k.F.ezHtml().includes('data-ez="okinit"') && !k.calls.some(([t]) => t === 'owner_key_status'), 'reason: ez_ok_hidden_without_init_act');
      k = await okmk(new Error('x'));
      ok(!k.F.ezHtml().includes('data-ez="okinit"') && !k.F.ezHtml().includes('本人驗證'), 'reason: ez_ok_no_button_when_status_unread');
      k = await okmk({ fingerprint: FA });
      ok(!k.F.ezHtml().includes('data-ez="okinit"'), 'reason: ez_ok_no_button_when_status_shapeless');
      k = await okmk({ present: false });
      let h = k.F.ezHtml();
      ok(h.includes('這台電腦還沒有本人驗證金鑰') && h.includes('data-ez="okinit"') && h.includes('啟用本人驗證'), 'reason: ez_ok_button_when_absent');
      k.F.ezS().list[0].site_ops = { create: true }; k.reply.ez2_site_create_plan = null;
      await k.F.ezClick({ closest: () => ({ dataset: { ez: 'lcnew', ezid: 'h1' } }) });
      h = k.F.ezHtml();
      ok(h.includes('data-ezlc="domain"') && h.split('data-ez="okinit"').length === 2 && h.indexOf('data-ez="okinit"') > h.indexOf('hsft'), 'reason: ez_ok_once_in_create_form');
      await k.F.ezClick({ closest: () => ({ dataset: { ez: 'lccancel', ezid: 'h1' } }) });
      k.reply.owner_key_init = { done: true, fingerprint: FA, hw_backed: true };
      await okClick(k);
      h = k.F.ezHtml();
      ok(k.calls.some(([t, b]) => t === 'fp:owner_key_init' && JSON.stringify(b) === '{}') && !k.calls.some(([t]) => t === 'owner_key_init'), 'reason: ez_ok_init_via_fingerAct');
      ok(h.includes('本人驗證已啟用 · 金鑰指紋 <span class="okfp">' + FA + '</span> · 金鑰存在這台電腦的安全晶片裡') && !h.includes('data-ez="okinit"'), 'reason: ez_ok_init_shows_fp');
      k = await okmk({ present: true, fingerprint: FB, hw_backed: false });
      h = k.F.ezHtml();
      ok(h.includes('金鑰指紋 <span class="okfp">' + FB) && !h.includes('安全晶片') && !h.includes('data-ez="okinit"'), 'reason: ez_ok_present_shows_fp_no_button');
      // ebab8 21:58:指紋整條、可一次選取、不截斷(和 K 單對的錨)
      ok(h.includes('<span class="okfp">' + FB + '</span>') && /\.okfp\{word-break:break-all;user-select:all;/.test(fs.readFileSync(path.join(__dirname, '..', 'dist', 'ws.css'), 'utf8')), 'reason: ez_ok_fp_whole_selectable');
      k = await okmk({ present: false });
      k.reply.owner_key_init = { done: true, fingerprint: '<b>x' };
      k.reply.owner_key_status = { present: true, fingerprint: FB };
      await okClick(k); await tick();
      h = k.F.ezHtml();
      ok(h.includes('金鑰指紋 <span class="okfp">' + FB) && !h.includes('&lt;b&gt;x') && k.calls.filter(([t]) => t === 'owner_key_status').length === 2, 'reason: ez_ok_bad_fp_rereads_status');
      k = await okmk({ present: false });
      k.reply.owner_key_init = Object.assign(new Error('x'), { code: 'owner_key_not_desktop' });
      await okClick(k);
      h = k.F.ezHtml();
      ok(h.includes('要在這台電腦的桌面上打開這個頁面才能啟用') && h.includes('data-ez="okinit"'), 'reason: ez_ok_not_desktop_words');
      k.reply.owner_key_init = Object.assign(new Error('x'), { code: 'finger_cancel' });
      await okClick(k);
      h = k.F.ezHtml();
      ok(!h.includes('trm bad') && h.includes('data-ez="okinit"'), 'reason: ez_ok_cancel_quiet');
      k.reply.owner_key_init = Object.assign(new Error('x'), { code: 'owner_key_rate_limited' });
      await okClick(k);
      ok(k.F.ezHtml().includes('失敗太多次了，請 10 分鐘後再試'), 'reason: ez_ok_rate_limited_words');
      k.reply.owner_key_init = Object.assign(new Error('x'), { code: 'owner_key_mac_use_install' });
      await okClick(k);
      ok(k.F.ezHtml().includes('Mac 的本人驗證金鑰在安裝 AIB 時建立；請重新安裝 AIB'), 'reason: ez_ok_mac_words');
      // N3:鑰匙檔在、但 Windows 打不開 ⇒ 說打不開 + 重建鈕(一樣走 fingerAct),不是「已啟用」
      k = await okmk(Object.assign(new Error('x'), { code: 'owner_key_unusable' }));
      h = k.F.ezHtml();
      ok(h.includes('這台電腦的本人驗證金鑰打不開') && h.includes('重建本人驗證') && h.includes('data-ez="okinit"') && !h.includes('本人驗證已啟用') && !h.includes('這台電腦還沒有本人驗證金鑰'), 'reason: ez_ok_unusable_rebuild_button');
      k.reply.owner_key_init = { done: true, fingerprint: FA, hw_backed: true };
      await okClick(k);
      h = k.F.ezHtml();
      ok(k.calls.some(([t]) => t === 'fp:owner_key_init') && h.includes('金鑰指紋 <span class="okfp">' + FA) && !h.includes('data-ez="okinit"'), 'reason: ez_ok_rebuild_via_fingerAct');
      ok(ws.includes("okBusy: '會跳兩次 Windows Hello：第一次是本人確認、第二次是建立金鑰，兩次都用同一組 PIN / 指紋…'") && (ws.match(/okBusy: '[^']*(兩次|twice|2 回|두 번)/g) || []).length === 4, 'reason: ez_ok_busy_says_hello_twice'); // 順序照 andywin 實機 log(ebab8 12-03 16:27):第一次 = 本人核准票(owner_key_init 202)、第二次 = 建鑰(200 鑰匙落地),建好當下自檢靜默;原 c2f0b / ebab8 02:59:B 版建鑰 + 自檢 = 兩次 Hello;Mac 不走這條(owner_key_mac_use_install)
      ok(['okNone', 'okInit', 'okOn', 'okFp', 'okHw', 'okBusy', 'okBad', 'okRebuild', 'owner_key_exists', 'owner_key_not_desktop', 'pair_key_weak', 'owner_key_mac_use_install', 'owner_key_rate_limited', 'owner_key_unusable'].every((x) => ws.slice(ws.indexOf('  const EZ_W = {'), ws.indexOf('  const EZ_CODES')).split(x + ': \'').length === 5) && /^    owner_key_init: \(\) => \['建立這台電腦的擁有者鑰匙/m.test(ws) && /await fingerAct\('owner_key_init', \{\}\)/.test(ws), 'reason: ez_ok_words_four_langs_and_card');
    }
    // 停機並封存：兩次確認 + 顯示後端給的 retention_days（不硬編 30）+ needs_recovery 顯示 operation_id
    lc.calls.length = 0;
    lc.reply.ez2_site_archive_plan = { plan_id: 'p2', plan_sha256: 'sha2', expires_at: '2026-12-01T12:00:00Z', summary: { action: 'archive', domain: 'shop.example.tw', site_code: 'jn-115', stop_impact: '停機', retention_days: 45 } };
    await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'arch', ezid: 'h1', ezs: 'shop.example.tw', ezsc: 'jn-115' } }) });
    const hArch1 = lc.F.ezHtml();
    ok(!lc.calls.some(([t]) => t.startsWith('fp:')) && hArch1.includes('<div class="apn ezret">封存期限：45 天</div>') && !hArch1.includes('<b>45</b>') && hArch1.includes('可由維運簽核還原') && hArch1.includes('data-ez="lcstep2"'), 'reason: ez_lc_archive_step1_and_retention');
    await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcstep2', ezid: 'h1' } }) });
    ok(lc.F.ezHtml().includes('再次確認') && lc.F.ezHtml().includes('data-ez="lcapply"'), 'reason: ez_lc_archive_step2');
    lc.reply.ez2_site_lifecycle_apply = { operation_id: 'op2', state: 'running' };
    lc.reply.ez2_site_lifecycle_status = { operation_id: 'op2', state: 'needs_recovery' };
    { const h2 = lc.F.ezHtml(); // 3e53b SPEC P2 / 殘餘:封存打網域、Hello 前先寫要做什麼;打錯不送指紋
      ok(h2.includes('請輸入網域 shop.example.tw 再按確認') && h2.includes('data-ezlc="archdom"') && h2.includes('接下來跳出的 Hello / 指紋，是要停機並封存 shop.example.tw'), 'reason: ez_lc_archive_type_domain_and_hello_line ' + h2);
      const L = lc.F.ezS().run.h1.lc; L.archdom = 'shop.example.t'; const n0 = lc.calls.length;
      await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcapply', ezid: 'h1' } }) });
      ok(lc.calls.length === n0 && lc.F.ezHtml().includes('輸入的網域和要封存的站不同，沒有送出'), 'reason: ez_lc_archive_wrong_domain_not_sent');
      L.archdom = ' Shop.Example.TW ';
      const keepA = lc.reply.ez2_site_lifecycle_apply; lc.reply.ez2_site_lifecycle_apply = Object.assign(new Error('x'), { body: { code: 'ez2_refused' } }); // f163c N1:規劃後開關被關,套用時 gate 拒
      await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcapply', ezid: 'h1' } }) }); const hx = lc.F.ezHtml(); lc.reply.ez2_site_lifecycle_apply = keepA;
      ok(hx.includes('主機沒有收這個動作：主機還沒開放開站 / 關站') && !L.op, 'reason: ez_lc_apply_refused_says_not_open ' + hx);
      ok(hx.includes('沒有改任何東西。 按過 Hello 後才被拒，也可能是這台電腦的本人驗證金鑰沒有登記在這台主機上') && (ws.match(/siteRefusedKey: '/g) || []).length === 4, 'reason: ez_lc_apply_refused_names_unregistered_key ' + hx); }
    await lc.F.ezClick({ closest: () => ({ dataset: { ez: 'lcapply', ezid: 'h1' } }) });
    await tick(); await tick();
    ok(lc.F.ezHtml().includes('op2') && lc.F.ezHtml().includes('聯絡維運'), 'reason: ez_lc_needs_recovery_shows_op_id');
    ok(ws.includes('e.target.dataset.ezlc && S.ez'), 'reason: ez_lc_input_wired');
    // 永久刪除(fc7f9 12-02;ebab8 05:25 / Andy 04:46 不冷卻 / 3e53b SPEC-site-purge §2):鈕只在已停止 + 主機給 can_remove 的站;打完整網域才亮;走 fingerAct;字典不原樣印
    {
      const RM_ACTS = ['ez2_host_add', 'ez2_host_list', 'ez2_host_run', 'ez2_site_archive_plan', 'ez2_site_remove_plan', 'ez2_site_lifecycle_apply', 'ez2_site_lifecycle_status'];
      const SITES = [{ domain: 'old.example.tw', state: 'stopped', site_code: 'abcdefg2', can_archive: false, can_remove: true }, { domain: 'gone.example.tw', state: 'stopped', site_code: 'abcdefg3', can_archive: false }, { domain: 'live.example.tw', state: 'running', site_code: 'abcdefg4', can_archive: true, can_remove: true }];
      const rk = (acts = RM_ACTS) => { const m = mk({ acts }); m.F.ezS().list = [Object.assign({}, row, { actions: ACTS })]; m.reply.ez2_host_run = (x) => (x.action === 'sites' ? { done: true, sites: SITES.map((s) => Object.assign({}, s)) } : x.action === 'usage' ? { done: true, usage: [] } : { done: true }); return m; };
      const openRow = async (m, d) => { m.F.ezHtml(); await tick(); await tick(); await m.F.ezClick({ closest: () => ({ dataset: { ez: 'site', ezid: 'h1', ezs: d } }) }); return m.F.ezHtml(); };
      const PLAN = { done: true, plan_id: 'p9', plan_sha256: 'p9', expires_at: '2026-12-02T06:00:00Z', summary: { action: 'remove', domain: 'old.example.tw', site_code: 'abcdefg2', remove_impact: '網站內容、資料庫與封存檔都會永久刪除,不可還原' } };
      const r = rk(); const hOld = await openRow(r, 'old.example.tw');
      ok(hOld.includes('data-ez="rm"') && hOld.includes('data-ezsc="abcdefg2"') && !/永久刪除<small>即將開放/.test(hOld), 'reason: ez_rm_button_on_stopped_site_the_host_allows ' + hOld);
      const hLive = await openRow(r, 'live.example.tw');
      ok(!hLive.includes('data-ez="rm"') && !hLive.includes('>永久刪除<'), 'reason: ez_rm_never_on_a_running_site ' + hLive);
      const hGone = await openRow(r, 'gone.example.tw');
      ok(!hGone.includes('data-ssopen=') && /用 AI 改這個站<small>站已停止<\/small>/.test(hGone) && hGone.includes('<div class="ezhelp">站已停止，不能用 AI 改</div>') && !hGone.includes('先還原'), 'reason: ez_ai_edit_off_on_stopped_site ' + hGone);
      ok(!hGone.includes('data-ez="rm"') && /永久刪除<small>即將開放<\/small>/.test(hGone), 'reason: ez_rm_soon_without_can_remove ' + hGone);
      { const r2 = rk(RM_ACTS.filter((t) => t !== 'ez2_site_remove_plan')); const h2 = await openRow(r2, 'old.example.tw'); ok(!h2.includes('data-ez="rm"') && /永久刪除<small>即將開放<\/small>/.test(h2), 'reason: ez_rm_soon_without_the_act ' + h2); }
      // 拒絕:對 running 站送 rm 點擊(畫面沒鈕、硬點)也不規劃
      r.reply.ez2_site_remove_plan = PLAN;
      await r.F.ezClick({ closest: () => ({ dataset: { ez: 'rm', ezid: 'h1', ezs: 'live.example.tw', ezsc: 'abcdefg4' } }) });
      ok(!r.calls.some(([t]) => t === 'ez2_site_remove_plan'), 'reason: ez_rm_click_on_running_site_not_planned');
      await openRow(r, 'old.example.tw');
      await r.F.ezClick({ closest: () => ({ dataset: { ez: 'rm', ezid: 'h1', ezs: 'old.example.tw', ezsc: 'abcdefg2' } }) });
      const pc = r.calls.find(([t]) => t === 'ez2_site_remove_plan');
      ok(pc && JSON.stringify(pc[1]) === JSON.stringify({ host_id: 'h1', site_code: 'abcdefg2' }) && !r.calls.some(([t]) => t.startsWith('fp:')), 'reason: ez_rm_plan_names_the_site_code_only ' + JSON.stringify(pc));
      const c1 = r.F.ezHtml();
      ok(['永久刪除會把這個站整個拿掉，刪了就救不回來', '網站內容、資料庫、封存檔、DNS 記錄', '外掛授權名額還回方案', '立即執行，沒有等待期，也不能取消', '請輸入完整網域 old.example.tw，確認鈕才會亮', '接下來跳出的 Hello / 指紋，是要永久刪除 old.example.tw'].every((w) => c1.includes(w)), 'reason: ez_rm_card_says_what_goes_and_now ' + c1);
      const goBtn = (x) => (x.match(/<button type="button" class="go danger" data-ez="lcapply"[^>]*>/) || [''])[0];
      ok(/ disabled>$/.test(goBtn(c1)) && c1.includes('data-ezlc="rmdom"'), 'reason: ez_rm_confirm_dark_until_typed ' + goBtn(c1));
      const L = r.F.ezS().run.h1.lc;
      for (const typed of ['', 'old.example.t', 'old.example.tw.x', 'gone.example.tw']) {
        L.rmdom = typed; const n0 = r.calls.length;
        ok(/ disabled>$/.test(goBtn(r.F.ezHtml())), 'reason: ez_rm_partial_domain_stays_dark ' + typed);
        await r.F.ezClick({ closest: () => ({ dataset: { ez: 'lcapply', ezid: 'h1' } }) });
        ok(r.calls.length === n0 && r.F.ezHtml().includes('輸入的網域和要刪除的站不同，沒有送出'), 'reason: ez_rm_partial_domain_not_sent ' + typed); }
      L.rmdom = '  OLD.example.TW '; L.err = '';
      ok(!/ disabled>$/.test(goBtn(r.F.ezHtml())), 'reason: ez_rm_full_domain_lights_confirm');
      r.reply.ez2_site_lifecycle_apply = { operation_id: '20261202T050000Z-0a1b2c3d', state: 'succeeded' };
      const nRead = r.calls.filter(([t, x]) => t === 'ez2_host_run' && x && x.action === 'sites').length;
      await r.F.ezClick({ closest: () => ({ dataset: { ez: 'lcapply', ezid: 'h1' } }) }); await tick(); await tick();
      const ap = r.calls.find(([t]) => t === 'fp:ez2_site_lifecycle_apply');
      ok(ap && JSON.stringify(ap[1]) === JSON.stringify({ host_id: 'h1', plan_id: 'p9', plan_sha256: 'p9' }) && !r.calls.some(([t]) => t === 'ez2_site_lifecycle_apply'), 'reason: ez_rm_apply_through_fingerAct ' + JSON.stringify(ap));
      const hDone = r.F.ezHtml();
      ok(hDone.includes('已永久刪除 old.example.tw') && r.calls.filter(([t, x]) => t === 'ez2_host_run' && x && x.action === 'sites').length > nRead, 'reason: ez_rm_done_rereads_sites ' + hDone);
      await tick(); await tick();
      ok(r.calls.filter(([t, x]) => t === 'ez2_host_run' && x && x.action === 'usage').length >= 2, 'reason: ez_rm_done_rereads_usage');
      // 結果字典:失敗照刪除專用字;不認得的寫通用一句、不原樣印;停半路講明沒有刪完
      const fin = async (state, code) => { const m = rk(); await openRow(m, 'old.example.tw'); m.reply.ez2_site_remove_plan = PLAN; await m.F.ezClick({ closest: () => ({ dataset: { ez: 'rm', ezid: 'h1', ezs: 'old.example.tw', ezsc: 'abcdefg2' } }) }); m.F.ezS().run.h1.lc.rmdom = 'old.example.tw'; m.reply.ez2_site_lifecycle_apply = Object.assign({ operation_id: '20261202T050000Z-0a1b2c3d', state }, code ? { code } : {}); await m.F.ezClick({ closest: () => ({ dataset: { ez: 'lcapply', ezid: 'h1' } }) }); return m.F.ezHtml(); };
      for (const [code, want] of [['licences_unknown', '讀不到外掛授權的狀態，所以停下、什麼都沒刪'], ['not_archived', '只有已封存的站能永久刪除'], ['state_changed', '可能已被還原'], ['forbidden', '只有擁有者可以']]) {
        const hf = await fin('failed', code); ok(hf.includes('class="trm bad">沒有刪除：') && hf.includes(want) && !hf.includes('已永久刪除') && !hf.includes('>' + code + '<'), 'reason: ez_rm_failed_words ' + code + ' ' + hf); }
      { const hw = await fin('needs_recovery', 'worker_not_started'); ok(hw.includes('沒有刪除：主機還沒開始做，站沒有被動到（操作編號：20261202T050000Z-0a1b2c3d）。請找維運。') && !hw.includes('沒有刪完') && !hw.includes('已永久刪除') && !hw.includes('>worker_not_started<'), 'reason: ez_rm_worker_not_started_says_untouched ' + hw); }
      { const hs = await fin('needs_recovery', 'worker_silent'); ok(hs.includes('沒有刪完：刪除程序沒有回報，不知道刪到哪裡（操作編號：20261202T050000Z-0a1b2c3d）') && !hs.includes('站沒有被動到') && !hs.includes('已永久刪除'), 'reason: ez_rm_worker_silent_says_unknown ' + hs);
        const hr = await fin('needs_recovery', 'recovery_no_code'); ok(hr.includes('沒有刪完：停在「刪除途中」這一步') && !hr.includes('站沒有被動到') && !hr.includes('recovery_no_code'), 'reason: ez_rm_recovery_no_code_half_done ' + hr); }
      { const hu = await fin('failed', 'zzz_new_code'); ok(hu.includes('原因這頁還不認得') && !hu.includes('zzz_new_code') && !hu.includes('已永久刪除'), 'reason: ez_rm_unknown_code_generic ' + hu); }
      for (const [code, step] of [['remove_destroy', '刪除網站內容與資料庫'], ['remove_dns', '撤 DNS 記錄'], ['remove_zzz', '刪除途中']]) {
        const hn = await fin('needs_recovery', code); ok(hn.includes('沒有刪完：停在「' + step + '」這一步（操作編號：20261202T050000Z-0a1b2c3d）') && hn.includes('請找維運接手') && !hn.includes('已永久刪除') && !hn.includes('remove_zzz'), 'reason: ez_rm_half_done_says_not_done ' + code + ' ' + hn); }
      { const m = rk(); await openRow(m, 'old.example.tw'); m.reply.ez2_site_remove_plan = Object.assign(new Error('x'), { body: { code: 'site_op_not_archived' } }); await m.F.ezClick({ closest: () => ({ dataset: { ez: 'rm', ezid: 'h1', ezs: 'old.example.tw', ezsc: 'abcdefg2' } }) });
        ok(m.F.ezHtml().includes('沒有刪除：這個站還沒封存') && !m.calls.some(([t]) => t.startsWith('fp:')), 'reason: ez_rm_plan_refusal_words'); }
      { const keys = Object.keys(r.F.EZ_W['zh-TW'].rm).sort().join(); ok(['en', 'ja', 'ko'].every((l) => Object.keys(r.F.EZ_W[l].rm).sort().join() === keys) && ['forbidden', 'not_archived', 'unavailable', 'licences_not_given_back', 'licences_unknown', 'no_record', 'bad_record', 'no_plan', 'bad_plan', 'plan_changed', 'not_consumed', 'plan_expired', 'no_table', 'state_changed', 'remove_dns', 'remove_entry', 'remove_destroy', 'remove_records'].every((k) => typeof r.F.EZ_W['zh-TW'].rm[k] === 'string' && r.F.EZ_W['zh-TW'].rm[k]), 'reason: ez_rm_every_gate_code_has_words'); }
      ok(!c1.includes('網站內容、資料庫與封存檔都會永久刪除') && (c1.match(/網站內容/g) || []).length === 1, 'reason: ez_rm_card_says_what_goes_once ' + c1);
      { const W = (win, mac, lang) => { const m = mk({ acts: RM_ACTS, lang }); m.fpWin = () => win; m.pairMac = () => mac; return [m.F.EZ_W, m]; };
        const say = (win, mac, lang, k, x) => { const m = mk({ acts: RM_ACTS, lang }); m.fpWin = () => win; m.pairMac = () => mac; vm.runInContext('this.Z = ezW', m); return m.Z(k, x); };
        const w = say(true, false, 'zh-TW', 'siteRmNow'), mc = say(false, true, 'zh-TW', 'siteRmNow'), hw = say(true, false, 'zh-TW', 'siteHelloNext', '永久刪除 a.tw'), hm = say(false, true, 'zh-TW', 'siteHelloNext', '永久刪除 a.tw');
        ok(w.includes('通過 Windows Hello 後立即執行') && !w.includes('Touch ID') && !w.includes('/') && mc.includes('通過 Touch ID 後立即執行') && !mc.includes('Windows') && !mc.includes('指紋') && hw.includes('接下來跳出的 Windows Hello，是要') && hm.includes('接下來跳出的 Touch ID，是要'), 'reason: ez_rm_hello_word_follows_platform ' + [w, mc, hw, hm].join(' | '));
        const kw = say(true, false, 'ko', 'siteHelloNext', 'x'), km = say(false, true, 'ko', 'siteHelloNext', 'x'), en = say(false, true, 'en', 'siteRmNow');
        ok(kw.includes('Windows Hello는') && km.includes('Touch ID는') && en.includes('confirm with Touch ID') && !en.includes('fingerprint'), 'reason: ez_rm_hello_word_other_languages ' + [kw, km, en].join(' | ')); }
      ok(ws.includes("actW = S0 && S0.action === 'remove' ? '永久刪除' :") && ws.includes("if (e.target.dataset.ezlc === 'rmdom' && typeof ezRmTyped === 'function')"), 'reason: ez_rm_finger_card_and_typing_wired');
      // 開站 / 封存成功後也重讀用量(Andy 04:33 讀不到、04:35 已停止的站還顯示記憶體)
      { const m = rk(); await openRow(m, 'live.example.tw'); m.reply.ez2_site_archive_plan = { plan_id: 'p8', plan_sha256: 'p8', expires_at: '2026-12-02T06:00:00Z', summary: { action: 'archive', domain: 'live.example.tw', site_code: 'abcdefg4', stop_impact: '停機', retention_days: 30 } };
        await m.F.ezClick({ closest: () => ({ dataset: { ez: 'arch', ezid: 'h1', ezs: 'live.example.tw', ezsc: 'abcdefg4' } }) }); await m.F.ezClick({ closest: () => ({ dataset: { ez: 'lcstep2', ezid: 'h1' } }) });
        m.F.ezS().run.h1.lc.archdom = 'live.example.tw'; m.reply.ez2_site_lifecycle_apply = { operation_id: '20261202T050000Z-0a1b2c3e', state: 'succeeded' };
        const n0 = m.calls.filter(([t, x]) => t === 'ez2_host_run' && x && x.action === 'usage').length;
        await m.F.ezClick({ closest: () => ({ dataset: { ez: 'lcapply', ezid: 'h1' } }) }); m.F.ezHtml(); await tick(); await tick();
        ok(m.F.ezHtml().includes('已停機並封存 live.example.tw') && m.calls.filter(([t, x]) => t === 'ez2_host_run' && x && x.action === 'usage').length > n0, 'reason: ez_archive_done_rereads_usage'); }
    }
    // B + C：site_live 正式站標示、個別容器可用狀態只在探測成功時顯示可用、aibreach 紅燈說明仍可登記
    ok(ws.includes("h.source === 'site' || h.source === 'site_live'") && ws.includes("hsSiteProbe(c)") && ws.includes('不影響容器登記與管主機連線，仍可往下登記容器') && ws.includes('ez2_site_lifecycle_apply: (b) =>'), 'reason: hs_live_and_probe_wired');
  }
})());
// 結束 AIB(ebab8 12-03 16:20;aibd act aib_quit 回 202 {quitting:true}):沒有 aib_quit 不出、先說明再送、送出才畫「已結束」、錯了照實寫
const aqChecks = (async () => {
  const blk = (ws.split('  // 08de5 12-03 無終端機第 2 段')[1] || '').split('  // 新增視窗裡的重新登入')[0];
  ok(blk.includes('const AQ_ACT') && blk.includes('function aqGo'), 'reason: aq_block_found');
  const mkq = (acts, o, x) => {
    const st = Object.assign({ seats: [], version: { version: '0.2.0-preview.15' }, setOpen: true }, o || {}), sent = [];
    const c = vm.createContext(Object.assign({ S: st, lang: 'zh-TW', esc: (x) => String(x).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/"/g, '&quot;'), render: () => {},
      hasAct: (t) => acts.includes(t), OM_ST: 'owner_method_status', omHtml: () => '<i>OM</i>', omW: () => ({ set: '設定', setClose: '關閉' }),
      isArch: (s) => s.state === 'archived', isLegacy: () => false, isStopped: (s) => s.run !== true, errText: (e) => 'E:' + ((e && e.code) || ''),
      act: async (t, b) => { sent.push([t, b]); if (c.actErr) throw c.actErr; return c.reply === undefined ? { quitting: true } : c.reply; } }, x || {}));
    vm.runInContext('const askLang = () => lang;\n//' + blk + '\nthis.F = { setBtn, setHtml, aqHtml, aqGone, aqGo, AQ_L };', c);
    return { c, F: c.F, st, sent };
  };
  { const q = mkq([]); ok(q.F.setBtn() === '' && q.F.setHtml() === '' && q.F.aqHtml() === '', 'reason: aq_hidden_without_act'); }
  { const q = mkq(['owner_method_status']); ok(q.F.setHtml().includes('<i>OM</i>') && !q.F.setHtml().includes('data-aqask'), 'reason: aq_settings_without_quit_unchanged'); }
  const q = mkq(['aib_quit'], { seats: [{ run: true }, { run: true }, { run: false }, { run: true, state: 'archived' }] });
  let h = q.F.setHtml();
  ok(q.F.setBtn().includes('data-setopen="1"') && !h.includes('<i>OM</i>') && h.includes('data-aqask="1"') && h.includes('>結束 AIB<'), 'reason: aq_button_in_settings ' + h);
  ok(h.includes('● 執行中') && h.includes('版本 0.2.0-preview.15') && h.includes('紀錄檔:AIB 資料夾裡的 aibd.log') && !h.includes('data-aqgo'), 'reason: aq_status_line ' + h);
  { const q2 = mkq(['aib_quit'], { version: { version: '<b>', log_file: 'C:\\aib\\data\\aibd.log' } }); const h2 = q2.F.aqHtml(); ok(!h2.includes('版本') && h2.includes('紀錄檔:C:\\aib\\data\\aibd.log'), 'reason: aq_version_shape_and_log_file ' + h2); }
  await q.F.aqGo(); ok(q.sent.length === 0, 'reason: aq_no_send_before_ask');
  q.st.aq.ask = true; h = q.F.aqHtml();
  { const d = h.slice(h.indexOf('<div class="dlgbg aqbg">')); // Andy 12-03 23:50:頁面自己的警告視窗,一窗說完(AIB 停、夥伴中斷、這一頁也會關、按捷徑再開),取消 / 確定結束
    ok(d.startsWith('<div class="dlgbg aqbg"><div class="updlg aqdlg" role="alertdialog" aria-modal="true"') && d.includes('AIB 會停止,所有正在進行的夥伴都會中斷。') && d.includes('現在有 2 位夥伴在跑') && d.includes('<b>這個 AIB 頁面也會關閉。</b>') && d.includes('按桌面上的 AIB 捷徑') && d.includes('data-aqgo="1"') && d.includes('>取消<') && !/\b(alert|confirm)\(/.test(blk), 'reason: aq_second_step_says_what_stops ' + h); }
  { const ca = mkq(['aib_quit']); ca.st.aq = { ask: true }; ok(ca.F.aqHtml().includes('aqdlg'), 'reason: aq_dialog_shown'); ca.st.aq.ask = false; await ca.F.aqGo(); ok(ca.sent.length === 0 && !ca.F.aqHtml().includes('aqdlg'), 'reason: aq_cancel_sends_nothing'); }
  q.c.actErr = Object.assign(new Error('x'), { code: 'page_only' }); await q.F.aqGo(); h = q.F.aqHtml();
  ok(q.sent.length === 1 && q.sent[0][0] === 'aib_quit' && JSON.stringify(q.sent[0][1]) === '{}' && h.includes('沒結束成:只有這台電腦上的 AIB 內建頁面能結束 AIB') && q.F.aqGone() === '' && h.includes('data-aqask'), 'reason: aq_refused_says_so ' + h);
  // 6770f 待辦 13(c2f0b REVIEW-quitbtn N1 / N2):別的拒絕照 errText;送出後斷線(status 0)= 可能已結束,不寫「沒結束成」
  q.c.actErr = Object.assign(new Error('x'), { code: 'busy_x', status: 409 }); q.st.aq.ask = true; await q.F.aqGo(); h = q.F.aqHtml();
  ok(h.includes('沒結束成:E:busy_x'), 'reason: aq_other_refusal_plain ' + h);
  q.c.actErr = Object.assign(new Error('x'), { code: 'offline', status: 0 }); q.st.aq.ask = true; await q.F.aqGo(); h = q.F.aqHtml(); q.st.aq.ended = false; q.st.aq.lost = false;
  ok(h.includes('送出後沒收到回答,AIB 可能已經結束了') && !h.includes('沒結束成:E:offline') && q.F.aqGone() === '', 'reason: aq_lost_answer_may_have_quit ' + h);
  q.c.actErr = null; q.c.reply = {}; q.st.aq.ask = true; await q.F.aqGo();
  ok(q.F.aqGone() === '' && q.F.aqHtml().includes('回答不對'), 'reason: aq_odd_answer_not_done');
  q.c.reply = undefined; q.st.aq.ask = true; await q.F.aqGo();
  ok(q.sent.length === 5 && q.F.aqGone().includes('AIB 已結束,要再開請按桌面捷徑') && q.st.setOpen === false, 'reason: aq_done_banner ' + q.F.aqGone());
  { const ks = Object.keys(q.F.AQ_L['zh-TW']).sort().join(); ok(['en', 'ja', 'ko'].every((l) => Object.keys(q.F.AQ_L[l]).sort().join() === ks), 'reason: aq_words_four_langs'); }
  ok(ws.includes("if (x.closest('[data-aqask]')) { const Q = S.aq || (S.aq = {}); if (!Q.busy) { Q.ask = true; Q.err = ''; } render();") && ws.includes("if (x.closest('[data-aqgo]')) { await aqGo(); return; }") && ws.includes('${pvBar()}${aqGone()}${bootBar()}'), 'reason: aq_wired_click_and_banner');
  { // 6770f A6(c2f0b FINDINGS-andywin-nowin A6,Andy 人眼):結束之後斷線不再同時寫「連不上 AIB(重試中)」;沒結束的斷線照舊
    const i = ws.indexOf("      else if (e && e.status === 0) {"), line = ws.slice(i, ws.indexOf('\n', i));
    const c = vm.createContext({ S: {} }); vm.runInContext('this.f = (e) => { if (false) {}\n' + line + '\n};', c);
    c.S.aq = { done: true }; c.S.banner = 'x'; c.f({ status: 0 }); const gone = c.S.banner;
    c.S.aq = { done: false }; c.f({ status: 0 }); const lost = c.S.banner;
    c.S.aq = { lost: true }; c.S.banner = 'x'; c.f({ status: 0 }); const lost2 = c.S.banner;
    { const ends = []; c.aqEnd = (o, m) => ends.push([o, m]); c.S.aq = { heard: 'quit' }; c.S.banner = 'x'; c.f({ status: 0 }); c.S.aq = { heard: 'maybe' }; c.f({ status: 0 });
      ok(JSON.stringify(ends) === '[[true,false],[true,true]]' && c.S.banner === 'x' && ws.includes('if (S.aq && S.aq.heard && !S.aq.ended) aqEnd(true,'), 'reason: aq_heard_then_lost_ends_not_retrying ' + JSON.stringify(ends)); } // f163c M1
    ok(i > 0 && gone === null && lost === '連不上 AIB(重試中)' && lost2 === null, 'reason: aq_done_no_reconnect_banner ' + gone + ' ' + lost + ' ' + lost2); // fc7f9 N1:送出後沒回答也不寫重試中
  }
  { // Andy 12-03 23:50:202 之後整頁換靜態卡、停掉所有計時與連線、試著關頁;同一台其他分頁收到後走同一條;取消不送、確定才送、202 後不再送
    const mk = (net) => { const E = { bcs: [], posted: [], cleared: [], closed: 0, probes: 0, body: { innerHTML: '<old data-aqask="1">' } };
      class BC { constructor(n) { this.n = n; E.bcs.push(this); } postMessage(m) { E.posted.push([this.n, m]); } }
      const win = { fetch: (u) => { E.probes += 1; return net === 'down' ? Promise.reject(new Error('down')) : Promise.resolve({ ok: net !== '5xx', u, json: async () => ({ status: 'ok', quitting: net === 'quitting' }) }); }, close: () => { E.closed += 1; } };
      const q = mkq(['aib_quit'], {}, { BroadcastChannel: BC, document: { body: E.body, title: '', querySelector: () => null }, window: win, setTimeout: (f) => { if (typeof f === 'function') f(); return 5; }, clearTimeout: (i) => E.cleared.push(i), clearInterval: (i) => E.cleared.push(i) });
      return { q, E, win }; };
    const A = mk(); A.q.st.aq = { ask: true }; await A.q.F.aqGo();
    let fe = ''; try { await A.win.fetch('/api/v1/version'); fe = 'sent'; } catch (e) { fe = String(e.message); }
    ok(A.q.sent.length === 1 && A.E.body.innerHTML.includes('<h1>AIB 已結束</h1>') && A.E.body.innerHTML.includes('可以關掉這個分頁;要再開請按桌面上的 AIB 捷徑') && !A.E.body.innerHTML.includes('data-aq') && A.E.closed === 1 && fe === 'aib_quit' && [1, 2, 3, 4, 5].every((i) => A.E.cleared.includes(i)), 'reason: aq_end_static_and_close ' + A.E.body.innerHTML + ' ' + fe + ' ' + A.E.cleared);
    ok(A.E.posted.length === 1 && A.E.posted[0][0] === 'aib-quit' && A.E.posted[0][1] === 'quit', 'reason: aq_end_tells_other_tabs ' + JSON.stringify(A.E.posted));
    await A.q.F.aqGo(); ok(A.q.sent.length === 1, 'reason: aq_no_send_after_202');
    const tick0 = () => new Promise((r) => setImmediate(r));
    const B = mk('down'); const lis = B.E.bcs.find((x) => typeof x.onmessage === 'function');
    lis.onmessage({ data: 'other' }); await tick0(); const before = B.E.body.innerHTML; lis.onmessage({ data: 'quit' }); await tick0(); await tick0();
    ok(before.includes('<old') && B.E.probes === 1 && B.E.body.innerHTML.includes('<h1>AIB 已結束</h1>') && B.E.closed === 1 && B.E.posted.length === 0 && B.q.sent.length === 0 && B.q.st.aq.ended === true, 'reason: aq_other_tab_ends_too ' + B.E.body.innerHTML);
    // c2f0b L1:收到廣播先自己問 health,AIB 還答得到就不換卡(問 5 次)
    // ebab8 12-04 00:16(f163c):health 說 quitting ⇒ 留 heard 繼續等;答得到又沒說 quitting ⇒ 清 heard、不換卡
    const W = mk('quitting'); W.E.bcs.find((x) => typeof x.onmessage === 'function').onmessage({ data: 'quit' }); for (let i = 0; i < 60; i++) await tick0();
    ok(W.E.probes === 15 && W.q.st.aq.heard === 'quit' && W.E.body.innerHTML.includes('<old') && !(W.q.st.aq && W.q.st.aq.ended), 'reason: aq_other_tab_waits_while_quitting ' + W.E.probes + ' ' + W.q.st.aq.heard);
    const C = mk('up'); C.E.bcs.find((x) => typeof x.onmessage === 'function').onmessage({ data: 'quit' }); for (let i = 0; i < 20; i++) await tick0();
    ok(C.E.probes === 1 && C.q.st.aq.heard === null && C.E.body.innerHTML.includes('<old') && C.E.closed === 0 && !(C.q.st.aq && C.q.st.aq.ended), 'reason: aq_other_tab_checks_aib_first ' + C.E.probes);
    const D = mk('5xx'); D.E.bcs.find((x) => typeof x.onmessage === 'function').onmessage({ data: 'quit' }); await tick0(); await tick0();
    ok(D.E.probes === 1 && D.E.body.innerHTML.includes('<h1>AIB 已結束</h1>'), 'reason: aq_other_tab_5xx_is_not_up ' + D.E.probes); // f163c N1
    // f163c / c2f0b L1(ebab8 00:02):送出後沒收到回答 ⇒ 也換卡,照實寫「可能已經結束」、不關頁,告訴其他分頁 maybe;收方照 maybe 寫
    const M = mk('down'); M.q.c.actErr = Object.assign(new Error('x'), { code: 'offline', status: 0 }); M.q.st.aq = { ask: true }; await M.q.F.aqGo();
    ok(M.E.body.innerHTML.includes('<h1>AIB 可能已經結束</h1>') && M.E.body.innerHTML.includes('重新整理頁面看看') && M.E.closed === 0 && JSON.stringify(M.E.posted) === '[["aib-quit","maybe"]]' && M.q.F.aqGone() === '', 'reason: aq_lost_says_maybe_and_tells_tabs ' + M.E.body.innerHTML + JSON.stringify(M.E.posted));
    const N = mk('down'); N.E.bcs.find((x) => typeof x.onmessage === 'function').onmessage({ data: 'maybe' }); await tick0(); await tick0();
    ok(N.E.body.innerHTML.includes('<h1>AIB 可能已經結束</h1>') && N.E.closed === 0, 'reason: aq_other_tab_hears_maybe ' + N.E.body.innerHTML);
    ok(ws.includes("render(); const c = document.querySelector('.aqdlg [data-aqno]'); if (c) c.focus(); return; }") && ws.includes('render(); if (Q.done) aqEnd(false);') && ws.includes("if (x.closest('[data-aqno]')) { if (S.aq) S.aq.ask = false; render(); return; }"), 'reason: aq_dialog_wired'); ok(ws.includes("if (e.key === 'Escape') { e.preventDefault(); S.aq.ask = false; render(); return; }"), 'reason: aq_dialog_esc_cancels');
  }
})();
// ebab8 12-03 17:02(Andy 16:58 system:aibd 紅字):host_answer_kept 畫成淡色系統提示、寫哪一席可點;共同對話 @all 不叫醒管主機的夥伴、送出處一行
const hkChecks = (async () => {
  const blk = (ws.split('  const pidOf = (p) =>')[1] || '').split('  function autoTag(p) {')[0];
  ok(blk.includes('function hkNote') && blk.includes('function sysNote'), 'reason: hk_block_found');
  const E = (x) => String(x).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/"/g, '&quot;');
  const seats = [{ seat_id: 'seat_hostaaaa1', mode: 'host', name: '主機甲' }, { seat_id: 'seat_workbbbb2', mode: 'work', name: '工作乙' }];
  const c = vm.createContext({ esc: E, hhmm: () => '16:58', fullT: () => '16:58', tfs: () => '16:58', seatById: (id) => seats.find((s) => s.seat_id === id) || null, seatShort: (s) => s.name });
  vm.runInContext('const pidOf = (p) =>' + blk + '\nthis.F = { sysNote, hkNote, hkAllW, HK_AUTO };', c);
  const F = c.F;
  let h = F.sysNote({ id: 'q_1', item: { auto: 'host_answer_kept', host_kept: ['seat_hostaaaa1'] } });
  ok(h.startsWith('<div class="msg sysn hk"') && h.includes('data-hkgo="seat_hostaaaa1"') && h.includes('>@主機甲</button> 的回答只留在它自己的視窗,點名字過去看'), 'reason: hk_names_seat_clickable ' + h);
  h = F.sysNote({ id: 'q_2', auto: 'host_answer_kept', host_kept: ['seat:seat_gonezzzz9'] });
  ok(h.includes('@gonez 的回答只留在它自己的視窗<') && !h.includes('data-hkgo') && !h.includes('點名字'), 'reason: hk_unknown_seat_code_not_button ' + h);
  h = F.sysNote({ id: 'q_3', item: { auto: 'host_answer_kept' } });
  ok(h.includes('管主機的夥伴 的回答只留在它自己的視窗') && !h.includes('點名字') && !h.includes('data-hkgo'), 'reason: hk_old_post_no_guess ' + h);
  ok(F.sysNote({ item: { auto: 'turn_end' } }) === '' && F.sysNote({ item: { auto: 'not_running', not_running: ['seat_workbbbb2'] } }).includes('現在沒在跑'), 'reason: hk_other_autos_unchanged');
  ok(F.hkAllW(2) === '這次有 2 個管主機的夥伴不會在這裡回', 'reason: hk_all_words');
  // 共同對話 sendShared:@all 拿掉 host 席、送出處提示;全是 host 不送
  const fn = (ws.match(/  async function sendShared\(text\) \{[\s\S]*?\n  \}\n/) || [''])[0];
  ok(fn.includes('const allH'), 'reason: hk_sendshared_found');
  const sent = [], said = [];
  const d = vm.createContext({ S: {}, targets: (t) => { d.targets.amb = []; return /@all/.test(t) ? seats.slice() : /@主機甲/.test(t) ? [seats[0]] : []; }, soleTarget: () => null, say: (m, k) => said.push([m, k || '']),
    srHost: (s) => !!s && s.mode === 'host', isStopped: () => false, ensureShared: async () => 'th_1', act: async (t, b) => { sent.push([t, b]); return {}; }, idem: () => 'i', waitMark: () => {}, running: () => true, turnOf: () => null,
    queuedOf: () => false, seatName: (s) => s.name, seatShort: (s) => s.name, sendDirect: async () => true, hkAllW: F.hkAllW, errText: () => 'E' });
  vm.runInContext(fn + '\nthis.go = sendShared;', d);
  await d.go('@all 大家看一下');
  ok(sent.length === 1 && JSON.stringify(sent[0][1].to) === '["seat_workbbbb2"]' && said[0][0] === '已送給 @工作乙;回答會回到這裡;這次有 1 個管主機的夥伴不會在這裡回', 'reason: hk_all_skips_host ' + JSON.stringify([sent, said]));
  sent.length = 0; said.length = 0; await d.go('@主機甲 看一下');
  ok(sent.length === 1 && JSON.stringify(sent[0][1].to) === '["seat_hostaaaa1"]' && !said[0][0].includes('管主機'), 'reason: hk_named_host_still_called');
  sent.length = 0; said.length = 0; await d.go('@all @主機甲 都看一下');
  ok(sent.length === 1 && JSON.stringify(sent[0][1].to) === '["seat_hostaaaa1","seat_workbbbb2"]' && !said[0][0].includes('管主機'), 'reason: hk_all_plus_named_host_keeps_it ' + JSON.stringify([sent, said]));
  seats.push({ seat_id: 'seat_hostcccc3', mode: 'host', name: '主機丙' }); sent.length = 0; said.length = 0; await d.go('@all @主機甲 都看一下');
  ok(sent.length === 1 && JSON.stringify(sent[0][1].to) === '["seat_hostaaaa1","seat_workbbbb2"]' && said[0][0].endsWith('這次有 1 個管主機的夥伴不會在這裡回'), 'reason: hk_all_named_one_of_two_hosts ' + JSON.stringify([sent, said]));
  seats.pop();
  seats.splice(1, 1); sent.length = 0; said.length = 0; await d.go('@all 在嗎');
  ok(sent.length === 0 && said[0][1] === 'err' && said[0][0].includes('要叫它請直接 @ 它'), 'reason: hk_all_only_host_not_sent');
  { const fn2 = (ws.match(/  async function sendNode\(text\) \{[\s\S]*?\n  \}\n/) || [''])[0]; const said2 = []; let rep = {};
    const e = vm.createContext({ S: { nt: { thread_id: 't', members: [{ seat: 'seat:seat_hostaaaa1' }, { seat: 'seat:seat_x' }] } }, targets: () => [], idem: () => 'i', act: async () => rep, say: (m) => said2.push(m),
      srHost: (s) => !!s && s.mode === 'host', seatById: (id) => (id === 'seat_hostaaaa1' ? { mode: 'host' } : null), hkAllW: F.hkAllW, seatName: () => '' });
    vm.runInContext(fn2 + '\nthis.go = sendNode;', e); e.targets.amb = [];
    rep = { host_told: ['a', 'b'] }; await e.go('@all 看'); rep = {}; await e.go('@all 看');
    ok(said2[0] === '已送給這一項的全部席;這次有 2 個管主機的夥伴不會在這裡回' && said2[1] === '已送給這一項的全部席;這次有 1 個管主機的夥伴不會在這裡回', 'reason: hk_node_uses_host_told ' + JSON.stringify(said2)); }
  ok(ws.includes("const hkg = x.closest('[data-hkgo]'); if (hkg) { if (seatById(hkg.dataset.hkgo)) setMode(hkg.dataset.hkgo); return; }") , 'reason: hk_wired_click_and_node_hint');
})();
// Andy 12-03 17:0x 對話時間要年月日時分秒;17:1x「用本機時區,因為其他用戶不一定在台北時間」;ebab8 17:06:滑過 / 點開帶偏移、一律加年、測非台北 + 跨日跨年
const ftChecks = (async () => {
  const a = ws.indexOf('  // 時間一律用這台'), b = ws.indexOf('\n', ws.indexOf('  const tfs = '));
  ok(a > 0 && b > a, 'reason: ft_block_found');
  ok(!/timeZone: '|DISP_TZ = '|DISP_TZL|'台北'/.test(ws.replace(/\/\/[^\n]*/g, '')), 'reason: ft_no_hard_coded_taipei'); // merge_batch_tz 是 aibd 設定值的顯示,不算
  const E = (x) => String(x).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/"/g, '&quot;');
  // 同步切 TZ、建一份頁面時間碼、量完立刻還原(這段沒有 await,其他檢查不會在中間跑)
  const inTz = (tz, now, f) => { const old = process.env.TZ; process.env.TZ = tz; try { const RD = Date, c = vm.createContext({ esc: E, Intl, Date: class extends RD { static now() { return RD.parse(now); } } }); vm.runInContext(ws.slice(a, b) + '\nthis.F = { fullT, fullTz, rowT, tfs, tzOff, DISP_TZ };', c); return f(c.F); } finally { if (old === undefined) delete process.env.TZ; else process.env.TZ = old; } };
  const at = '2026-12-31T23:30:05Z', now = '2027-01-01T01:00:00Z';
  const R = { UTC: inTz('UTC', now, (F) => [F.DISP_TZ, F.fullT(at), F.fullTz(at), F.rowT(at)]),
    LA: inTz('America/Los_Angeles', now, (F) => [F.DISP_TZ, F.fullT(at), F.fullTz(at), F.rowT(at), F.fullTz('2026-07-01T12:00:00Z')]),
    TPE: inTz('Asia/Taipei', now, (F) => [F.DISP_TZ, F.fullT(at), F.fullTz(at), F.rowT(at), F.rowT('2025-11-21T02:38:00Z'), F.fullT(Date.parse('2026-06-30T16:05:09Z')), F.fullT('2026-12-03 16:58:07+08:00')]) };
  ok(R.UTC[0] === 'UTC' && R.UTC[1] === '2026-12-31 23:30:05' && R.UTC[2] === '2026-12-31 23:30:05 +00:00' && R.UTC[3] === '2026-12-31', 'reason: ft_utc_local ' + R.UTC);
  ok(R.LA[0] === 'America/Los_Angeles' && R.LA[1] === '2026-12-31 15:30:05' && R.LA[2] === '2026-12-31 15:30:05 -08:00' && R.LA[3] === '15:30' && R.LA[4] === '2026-07-01 05:00:00 -07:00', 'reason: ft_la_local_and_dst ' + R.LA);
  ok(R.TPE[1] === '2027-01-01 07:30:05' && R.TPE[2] === '2027-01-01 07:30:05 +08:00' && R.TPE[3] === '07:30' && R.TPE[4] === '2025-11-21' && R.TPE[5] === '2026-07-01 00:05:09' && R.TPE[6] === '2026-12-03 16:58:07', 'reason: ft_taipei_cross_year ' + R.TPE);
  // 同一則訊息:不同時區看到的完整時間不同,但帶偏移後換算是同一刻
  ok(R.UTC[2] !== R.TPE[2] && Date.parse(R.UTC[2].replace(' ', 'T').replace(' ', '')) === Date.parse(R.TPE[2].replace(' ', 'T').replace(' ', '')) && Date.parse(R.LA[2].replace(' ', 'T').replace(' ', '')) === Date.parse(at), 'reason: ft_offset_makes_same_moment');
  inTz('Asia/Taipei', '2026-12-03T09:00:00Z', (F) => {
    const h = F.tfs('2026-11-21T02:38:00Z');
    ok(h === '<span class="tf" data-tfull="2026-11-21 10:38:00 +08:00" title="2026-11-21 10:38:00 +08:00">11-21 10:38</span>', 'reason: ft_short_has_full_title_and_tap ' + h);
    const h2 = F.tfs('2026-11-21T02:38:00Z', null, false); ok(!h2.includes('data-tfull') && h2.includes('title="2026-11-21 10:38:00 +08:00"'), 'reason: ft_row_in_fold_title_only');
    ok(F.tfs('2026-11-21T02:38:00Z', '<b>').includes('>&lt;b></span>') && F.tfs('x', 'y') === 'y' && F.fullT('') === '' && F.fullT('nope') === '' && F.tzOff('nope') === '', 'reason: ft_escaped_and_bad_input');
  });
  // 對話本體寫完整(滑過看偏移);收合列 msg-tm 留短 + title
  const cnt = (t) => ws.split(t).length - 1;
  ok(cnt('const tm = fullT(') === 4 && cnt('tmH = tfs(') === 4 && cnt('<span class="msg-tm">${tmH}</span>') === 3 && ws.includes('<span class="msg-tm">${o.tmH || esc(tm)}</span>'), 'reason: ft_message_rows_full_in_body_short_in_row');
  ok(ws.includes('<div class="tm">${tfs(it.occurred_at, fullT(it.occurred_at), false)}<') && cnt('<span class="tm">${tfs(p.created, fullT(p.created), false)}</span></div>`;') === 2 && !ws.includes('esc(fullT('), 'reason: ft_body_full_with_offset_title');
  ok(ws.includes("const tfx = x.closest('[data-tfull]'); if (tfx && !tfx.parentElement.closest(TF_ROW)) { tfx.textContent = tfx.dataset.tfull; tfx.removeAttribute('data-tfull'); return; }"), 'reason: ft_tap_shows_full');
  // c2f0b L:可點的列裡的時間不換字(點了照常開列)—— 五處 tap = false,且 TF_ROW 擋按鈕 / 開串 / 開事件 / 歷史句 / 清理紀錄 / 訊息列
  ok(['<span class="tm">${tfs(t.created, null, false)}</span>', '${tfs(r.at, clWhen(r.at), false)}', '${tfs(x.t, when(x.t), false)}', "tfs(t.last_at, when(t.last_at), false)", "${tfs(x.at, null, false)}${x.to"].every((t) => ws.includes(t)), 'reason: ft_clickable_rows_no_tap_swap');
  { const m = ws.match(/const TF_ROW = '([^']+)'/); const sel = m ? m[1].split(',') : []; ok(['button', 'a', '[data-th]', '[data-evopen]', '[data-cllog]', '[data-cthist]', '[data-mkey]'].every((x) => sel.includes(x)), 'reason: ft_tap_guard_covers_rows ' + sel); }
  { // 實跑點擊:時間在可點列裡 ⇒ 不換字、往下交給列;不在 ⇒ 換字並停
    const fn = (ws.match(/    const tfx = x\.closest\('\[data-tfull\]'\);[^\n]*\n/) || [''])[0], TF_ROW = (ws.match(/const TF_ROW = '[^']+';/) || [''])[0];
    const mkEl = (inRow) => { const el = { textContent: '11-21 10:38', dataset: { tfull: '2026-11-21 10:38:00 +08:00' }, removeAttribute() { delete this.dataset.tfull; }, parentElement: { closest: (q) => (inRow && q.split(',').includes('[data-th]') ? {} : null) } }; return el; };
    const run = (el) => vm.runInContext('(() => { ' + TF_ROW + ' const x = { closest: (q) => (q === \'[data-tfull]\' ? el : null) };\n' + fn + ' return "fell"; })()', vm.createContext({ el }));
    const a1 = mkEl(true), a2 = mkEl(false); const r1 = run(a1), r2 = run(a2);
    ok(r1 === 'fell' && a1.textContent === '11-21 10:38' && r2 === undefined && a2.textContent === '2026-11-21 10:38:00 +08:00', 'reason: ft_tap_in_row_falls_through ' + [r1, a1.textContent, r2, a2.textContent]); }
  ok(ws.includes("const dayOf = (iso) => { const p = tparts(tMs(iso)); return p ? p.y + '-' + p.mo + '-' + p.d : ''; };"), 'reason: ft_day_fold_has_year');
})();
const shortcutChecks = (async () => {
  const a = ws.indexOf('  async function shortcutPair() {');
  const b = ws.indexOf('  pvPass().then(shortcutPair)', a);
  for (const [start, answer, want] of [
    ['', null, ['submit']], ['cred', 'confirmed', ['status']],
    ['cred', 'awaiting_confirmation', ['status']],
    ['cred', 'revoked', ['status', 'drop', 'submit']],
    ['cred', 'expired', ['status', 'drop', 'submit']],
    ['cred', 401, ['status', 'drop', 'submit']],
    ['cred', 503, ['status']],
  ]) {
    let cred = start;
    const calls = [];
    const c = vm.createContext({
      SHORTCUT_PAIR: true, PREFILL: 'ABCD-EFGH', PAIRING: {}, S: {},
      token: () => cred,
      get: async (path) => {
        assert.equal(path, '/api/v1/pair/status');
        calls.push('status');
        if (typeof answer === 'number') throw { status: answer };
        return { state: answer };
      },
      dropToken: () => { calls.push('drop'); cred = ''; },
      submitPair: async (code) => { assert.equal(code, 'ABCD-EFGH'); calls.push('submit'); },
    });
    await vm.runInContext(ws.slice(a, b) + '\nshortcutPair()', c);
    ok(JSON.stringify(calls) === JSON.stringify(want), 'reason: shortcut_pair_' + (answer ?? 'new'));
  }
})();
// 3e53b FINDING-ctl-open-dgrs-no-owner(ebab8 12-05 乙):ctl 開的完全權限席,卡上照實說不是本人開的;頁面開的、ctl 開的別種模式不標
{
  const line = (ws.match(/        for \(const e of ev\) if \(e\.type === 'seat\.opened' && e\.payload && e\.payload\.seat_id && e\.payload\.opened_via === 'ctl'[^\n]*\n/) || [''])[0];
  const sb = { S: { seatCtl: {} }, ev: [
    { type: 'seat.opened', payload: { seat_id: 'a', mode: 'dgrs', opened_via: 'ctl' } },
    { type: 'seat.opened', payload: { seat_id: 'b', mode: 'dgrs', opened_via: 'page' } },
    { type: 'seat.opened', payload: { seat_id: 'c', mode: 'safe', opened_via: 'ctl' } },
  ] };
  vm.runInContext(line, vm.createContext(sb));
  ok(line !== '' && sb.S.seatCtl.a === true && !sb.S.seatCtl.b && !sb.S.seatCtl.c, 'reason: ctl_dgrs_marked ' + JSON.stringify(sb.S.seatCtl));
  ok(ws.includes("(S.seatCtl && S.seatCtl[s.seat_id] ? ' · ctl 開的(沒經你本人驗證)' : '')"), 'reason: ctl_dgrs_tip');
}
// fc7f9 12-07(Andy 14:2x「對話框原有的複製對話、加入最愛都不見了」):跟席對話窗的輸出每段文字、你說的整段，都有複製與 ☆
{
  const fnSrc = (name) => { const a = ws.indexOf('  function ' + name + '('); const b = ws.indexOf('\n  }\n', a); return a >= 0 && b > a ? ws.slice(a, b + 4) : ''; };
  const calls = [];
  const sb = { S: { said: {}, out: {} }, calls };
  vm.createContext(sb);
  vm.runInContext(`const esc = (x) => String(x); const lastSession = () => ({ id: 's1' }); const tfs = () => 'T'; const fullT = () => 'F'; const wkHtml = () => '<wk>'; const resText = () => '';
    const copyBtn = (k, t) => { calls.push(['copy', k, t]); return '<cp>'; }; const favBtn = (k, t, from, at, ref) => { calls.push(['fav', k, t, from, ref && ref.seat_id]); return '<fv>'; };
    ${fnSrc('lineJ')}${fnSrc('outItems')}${fnSrc('saidRows')} this.outItems = outItems; this.saidRows = saidRows;`, sb);
  sb.S.out.s1 = { items: [
    { type: 'session.output', sequence: 7, occurred_at: 'a', payload: { line: JSON.stringify({ type: 'assistant', message: { content: [{ type: 'text', text: '第一段\n全文' }, { type: 'tool_use', id: 'x' }, { type: 'text', text: '第二段' }] } }) } },
    { type: 'session.output', sequence: 8, occurred_at: 'b', payload: { line: JSON.stringify({ type: 'assistant', message: { content: [{ type: 'text', text: '   ' }] } }) } },
  ] };
  const rows = sb.outItems('seat_a');
  const outCalls = calls.splice(0);
  ok(rows.filter((r) => /<cp><fv>/.test(r.h)).length === 2 && JSON.stringify(outCalls) === JSON.stringify([['copy', 'o:s1:7', '第一段\n全文'], ['fav', 'o:s1:7', '第一段\n全文', 'seat:seat_a', 'seat_a'], ['copy', 'o:s1:7:2', '第二段'], ['fav', 'o:s1:7:2', '第二段', 'seat:seat_a', 'seat_a']]), 'reason: seat_out_copy_fav ' + JSON.stringify(outCalls));
  sb.S.said.seat_a = [{ t: 'T1', text: '第一行\n第二行' }];
  const said = sb.saidRows('seat_a');
  ok(said.length === 1 && /第一行/.test(said[0].h) && !/第二行/.test(said[0].h) && JSON.stringify(calls) === JSON.stringify([['copy', 'o:s1:said:T1', '第一行\n第二行'], ['fav', 'o:s1:said:T1', '第一行\n第二行', '', 'seat_a']]), 'reason: seat_said_copy_fav_full_text ' + JSON.stringify(calls));
  { const css = fs.readFileSync(path.join(__dirname, '../dist/ws.css'), 'utf8'); ok(/\n\.oact \.cpy\{/.test(css) && /\n\.oact\{/.test(css), 'reason: seat_copy_fav_css'); }
}
// fc7f9 12-07(Andy:「我選擇對話中的幾個字,但他無法選正確,會選一大片」,Firefox):重畫換掉對話區(#tl)的文字節點,拖選起點被拿掉,
// Firefox 就從頁首選到滑鼠(真 Firefox 量到 1484 字)。拖選中、對話區剛選好字時不重畫;放開且選取收掉、點到別處、或放著超過 SEL_MAX 才補畫
{
  const blk = (ws.split('// SEL-BEGIN')[1] || '').split('// SEL-END')[0].replace(/^[^\n]*\n/, '');
  ok(blk.length > 200, 'reason: sel_block_found');
  const mk = (tag, parent, cls) => { const n = { nodeType: 1, tagName: tag, parentElement: parent || null, className: cls || '', id: '' };
    n.contains = (x) => { for (let e = x; e; e = e.parentElement) if (e === n) return true; return false; };
    n.closest = (sel) => { const T = sel.split(',').map((s) => s.trim()); for (let e = n; e; e = e.parentElement) { if (T.some((s) => s.toLowerCase() === e.tagName.toLowerCase() || (s === '[data-copy]' && e.dataCopy))) return e; } return null; };
    return n; };
  const app = mk('DIV'), tl = mk('DIV', app); tl.id = 'tl'; const msg = mk('DIV', tl, 'body'), txt = { nodeType: 3, parentElement: msg }, btn = mk('BUTTON', tl), cpy = mk('SPAN', tl); cpy.dataCopy = true; const out = mk('DIV', app);
  const L = {}; let sel = { rangeCount: 0, isCollapsed: true, anchorNode: null, focusNode: null }; let now = 1000, timers = [], ivs = [];
  const doc = { getElementById: (id) => (id === 'tl' ? tl : null), addEventListener: (k, fn) => { (L[k] = L[k] || []).push(fn); } };
  const cx = vm.createContext({ document: doc, getSelection: () => sel, Date: { now: () => now }, setTimeout: (fn) => { timers.push(fn); return 0; }, setInterval: (fn) => { ivs.push(fn); return 0; } });
  vm.runInContext(blk + '\nthis.selHold = selHold; this.selWire = selWire; this.SEL = SEL; this.SEL_MAX = SEL_MAX;', cx);
  let draws = 0; cx.selWire(doc, () => draws++);
  const fire = (k, e) => { (L[k] || []).forEach((fn) => fn(e || {})); const T = timers.splice(0); T.forEach((fn) => fn()); const T2 = timers.splice(0); T2.forEach((fn) => fn()); };
  const has = (on) => { sel = on ? { rangeCount: 1, isCollapsed: false, anchorNode: txt, focusNode: txt } : { rangeCount: 0, isCollapsed: true, anchorNode: null, focusNode: null }; };
  // 拖選中:按在對話區的字上 ⇒ 不重畫
  has(false); fire('pointerdown', { target: txt, button: 0 });
  ok(cx.selHold() === true, 'reason: sel_drag_holds');
  // 放開、選好字還在 ⇒ 仍不重畫、也不補畫
  has(true); fire('pointerup', {}); ok(cx.selHold() === true && draws === 0, 'reason: sel_kept_after_up ' + draws);
  // 選取收掉 ⇒ 補畫一次、之後照常
  has(false); fire('selectionchange', {}); ok(cx.selHold() === false && draws === 1, 'reason: sel_cleared_redraws ' + draws);
  // 選好字後點到對話區外 ⇒ 不再擋、補畫(Firefox 點輸入框不一定收掉選取)
  has(false); fire('pointerdown', { target: txt, button: 0 }); has(true); fire('pointerup', {}); ok(cx.selHold() === true, 'reason: sel_hold_again');
  fire('pointerdown', { target: out, button: 0 }); ok(cx.selHold() === false && draws === 2, 'reason: sel_click_elsewhere_redraws ' + draws);
  // 按在對話區的鈕 / 複製上不算選字
  has(true); fire('pointerdown', { target: btn, button: 0 }); ok(cx.selHold() === false, 'reason: sel_button_not_drag');
  fire('pointerdown', { target: cpy, button: 0 }); ok(cx.selHold() === false, 'reason: sel_copy_not_drag');
  // 右鍵不算
  fire('pointerdown', { target: txt, button: 2 }); ok(cx.selHold() === false, 'reason: sel_right_button_not_drag');
  // 選取在對話區外(例如左欄)不擋
  fire('pointerdown', { target: txt, button: 0 }); fire('pointerup', {}); sel = { rangeCount: 1, isCollapsed: false, anchorNode: out, focusNode: out }; ok(cx.selHold() === false, 'reason: sel_outside_tl_not_held');
  // 選好字放著超過 SEL_MAX ⇒ 照常重畫
  fire('pointerdown', { target: txt, button: 0 }); has(true); fire('pointerup', {}); ok(cx.selHold() === true, 'reason: sel_hold_before_max');
  now += cx.SEL_MAX + 1; ok(cx.selHold() === false, 'reason: sel_max_releases');
  // aeb5c L3:放著不動、沒有別的事件 ⇒ 每 5 秒的檢查到 SEL_MAX 自己補畫
  fire('pointerdown', { target: txt, button: 0 }); has(true); fire('pointerup', {}); ok(cx.selHold() === true, 'reason: sel_hold_before_interval');
  { const d0 = draws; now += cx.SEL_MAX + 1; ivs.forEach((fn) => fn()); timers.splice(0).forEach((fn) => fn()); ok(ivs.length === 1 && draws === d0 + 1, 'reason: sel_interval_redraws ' + (draws - d0)); }
  // aeb5c L1:按下後收不到放開(拖放等),拖選中也到 SEL_MAX 就不擋
  has(false); fire('pointerdown', { target: txt, button: 0 }); ok(cx.selHold() === true, 'reason: sel_down_holds');
  now += cx.SEL_MAX + 1; ok(cx.selHold() === false, 'reason: sel_down_max_releases');
  // pointercancel 也算放開
  fire('pointerdown', { target: txt, button: 0 }); fire('pointercancel', {}); has(false); ok(cx.selHold() === false, 'reason: sel_pointercancel_ends_drag');
  // aeb5c L2:選好字後在輸入框按鍵(Tab 進去打字)= 點到別處,放開並補畫
  { const box = mk('TEXTAREA', app); fire('pointerdown', { target: txt, button: 0 }); has(true); fire('pointerup', {}); ok(cx.selHold() === true, 'reason: sel_hold_before_key');
    const d0 = draws; fire('keydown', { target: box }); ok(cx.selHold() === false && draws === d0 + 1, 'reason: sel_input_keydown_releases ' + (draws - d0));
    // 對話區外的選取變動不把時間往後推
    fire('pointerdown', { target: txt, button: 0 }); has(true); fire('pointerup', {}); now += cx.SEL_MAX - 5; sel = { rangeCount: 1, isCollapsed: false, anchorNode: out, focusNode: out }; (L.selectionchange || []).forEach((fn) => fn({})); timers.splice(0);
    has(true); now += 10; ok(cx.selHold() === false, 'reason: sel_change_outside_not_extend'); }
  // 接線:render 組字擋完緊接著擋選取;document 上接 selWire
  const R = ws.slice(ws.indexOf('  function render() {'), ws.indexOf('  function render() {') + 1200);
  ok(/if \(imeHold\(el\)\) return;[^\n]*\n\s*if \(selHold\(\)\) return;/.test(R), 'reason: sel_render_wired');
  ok(/\n  selWire\(document, render\);/.test(ws), 'reason: sel_wire_document');
}
// fc7f9 12-07(9ad07:「新的 Enter 處理沒過 imeBusy 就紅」):Enter 只看 isComposing / 229 擋不住 Safari、Firefox 選字後補的那下 Enter
{
  // 規則：每個比對 Enter 的地方，同一行或往上包住它的 if(縮排較淺、10 行內)要有 imeBusy;按的不是打字框的列白名單(每條寫理由)
  const ENTER_OK = [
    ['e.target.dataset.armenu && (e.key === \'Enter\'', '模型選單鈕：按鈕不是打字框'],
    ["e.target.matches('.lg[data-seat]')", '席頭像：不是打字框'],
    ["e.target.matches('[data-evopen]')", '事件列：不是打字框'],
  ];
  // aeb5c L2:抓 'Enter' / "Enter" / keyCode 13 各種寫法;要的是 !imeBusy(,或在 return 擋掉的那種(… || imeBusy(e)) return)
  const ENTER_RE = /['"]Enter['"]|keyCode\s*[!=]==?\s*13\b|which\s*[!=]==?\s*13\b/;
  const IME_OK = /!imeBusy\(|imeBusy\(e\)\)+ return/;
  const enterNoIme = (src) => {
    const L = src.split('\n'), bad = [];
    const ind = (s) => s.length - s.trimStart().length;
    L.forEach((ln, i) => {
      if (/^\s*\/\//.test(ln) || !ENTER_RE.test(ln) || IME_OK.test(ln) || ENTER_OK.some(([k]) => ln.includes(k))) return;
      let ok = false;
      for (let j = i - 1, lim = ind(ln); j >= Math.max(0, i - 10); j--) { const u = L[j]; if (!u.trim()) continue; if (ind(u) < lim) { if (/!imeBusy\(/.test(u) && /\bif \(/.test(u)) { ok = true; break; } lim = ind(u); if (/=> \{$|function /.test(u)) break; } }
      if (!ok) bad.push(i + 1);
    });
    return bad;
  };
  const badNow = enterNoIme(ws);
  ok(badNow.length === 0, 'reason: ime_enter_without_imebusy ' + badNow.join(','));
  // 規則自己的反例：塞一段只看 isComposing 的 Enter,要抓得到;包在有 imeBusy 的 if 裡的要放過
  ok(enterNoIme("  x.addEventListener('keydown', (e) => {\n    if (e.key === 'Enter' && !e.isComposing) go();\n  });").length === 1, 'reason: ime_rule_misses_bare_enter');
  for (const [src, label] of [
    ["    if (e.key !== 'Enter') return; go();", 'ime_rule_misses_early_return'],
    ['    if (e.key === "Enter") go();', 'ime_rule_misses_double_quote'],
    ['    if (e.keyCode === 13) go();', 'ime_rule_misses_keycode_13'],
    ["    if (e.key === 'Enter' && imeBusy(e)) go();", 'ime_rule_takes_positive_imebusy'],
  ]) ok(enterNoIme("  x.addEventListener('keydown', (e) => {\n" + src + "\n  });").length === 1, 'reason: ' + label);
  ok(enterNoIme("  function k(e) { if (e.key !== 'Enter' || (typeof imeBusy === 'function' && imeBusy(e))) return false; go(); }").length === 0, 'reason: ime_rule_flags_return_guard');
  ok(enterNoIme("  x.addEventListener('keydown', (e) => {\n    if (e.target.id === 'q' && !imeBusy(e)) {\n      if (e.key === 'Enter') go();\n    }\n  });").length === 0, 'reason: ime_rule_flags_guarded_enter');
  // 舊寫法(isComposing / 229 單獨判)只准留在 imeBusy 定義那一行
  const legacy = ws.split('\n').map((l, i) => [l, i + 1]).filter(([l]) => /isComposing|keyCode [!=]== 229/.test(l) && !/^\s*\/\//.test(l) && !/const imeBusy = /.test(l) && !/!e\.isComposing\) \{ const t = e\.target, v = repoNameNorm/.test(l)).map(([, i]) => i);
  ok(legacy.length === 0, 'reason: ime_legacy_composing_check ' + legacy.join(','));
  // 卡片視窗(核准卡每次推送都會重畫):組字中不重建;有焦點的框沿用原節點
  const rc0 = ws.indexOf('  function renderCard() {'), rc = ws.slice(rc0, ws.indexOf('    if (!dlg.open) dlg.showModal();\n  }', rc0));
  ok(rc.includes('    if (html !== dlgHtml && imeHold(dlg)) { cardHeld = true; return; }') && rc.includes('const cKept = fkSet(dlg, html, dlg.dataset.id === n.id ? fkTake(dlg) : null); if (cwF && !cKept) {') && !/dlg\.innerHTML = html/.test(rc) && rc.includes("      if (html !== dlgHtml) { if (imeHold(dlg)) { cardHeld = true; return; } fkSet(dlg, html, dlg.dataset.evk === evk ? fkTake(dlg) : null);") && ws.includes('  function oaRepaint() { if (S.card && ((S.card.ev && S.card.ev.oa) || cardHeld)) { cardHeld = false; renderCard(); } }'), 'reason: card_dlg_ime_not_wired');
  ok(ws.includes("      if (e.key === 'Enter' && !imeBusy(e)) { e.preventDefault(); const t = e.target; if (t.value.trim()) { ANN.ops.push("), 'reason: ann_text_enter_ime');
}
// fc7f9 12-07(Andy:Firefox + 嘸蝦米打快就出英字):render 時有焦點的輸入框沿用原節點(不換、不重新 focus)
{
  const fnSrc = (name) => { const a = ws.indexOf('  function ' + name + '('); const b = ws.indexOf('\n  }\n', a); return a >= 0 && b > a ? ws.slice(a, b + 4) : ''; };
  const fkTypes = (ws.match(/  const FK_TYPES = (\/[^\n]*\/i);/) || [])[1] || '/x/';
  // 小型假 DOM:只做 fkTake / fkSet 用到的部分;innerHTML 用最簡單的標籤解析(測試字串自己寫，不含 > 在屬性裡)
  const VOID = new Set(['INPUT', 'BR', 'IMG']);
  let connectedRoot = null;
  class El {
    constructor(tag) { this.tagName = tag.toUpperCase(); this.attributes = []; this.childNodes = []; this.parentElement = null; this.value = ''; this.type = ''; this.style = { setProperty: (k, v) => { this.style[k] = v; } }; }
    get id() { return this.getAttribute('id') || ''; }
    hasAttribute(n) { return this.attributes.some((a) => a.name === n); }
    getAttribute(n) { const a = this.attributes.find((x) => x.name === n); return a ? a.value : null; }
    setAttribute(n, v) { const a = this.attributes.find((x) => x.name === n); if (a) a.value = String(v); else this.attributes.push({ name: n, value: String(v) }); if (n === 'type') this.type = String(v); }
    removeAttribute(n) { this.attributes = this.attributes.filter((a) => a.name !== n); }
    remove() { if (this.parentElement) { const p = this.parentElement; p.childNodes = p.childNodes.filter((c) => c !== this); this.parentElement = null; this.removedOnce = true; } }
    insertBefore(c, ref) { c.remove(); const i = this.childNodes.indexOf(ref); this.childNodes.splice(i < 0 ? this.childNodes.length : i, 0, c); c.parentElement = this; return c; }
    appendChild(c) { return this.insertBefore(c, null); }
    contains(x) { for (let c = x; c; c = c.parentElement) if (c === this) return true; return false; }
    get isConnected() { return !!connectedRoot && connectedRoot.contains(this); }
    all() { const out = []; const walk = (n) => { for (const c of n.childNodes) { out.push(c); walk(c); } }; walk(this); return out; }
    querySelectorAll(tag) { return this.all().filter((n) => n.tagName === String(tag).toUpperCase()); }
    set innerHTML(h) { for (const c of [...this.childNodes]) c.remove(); this.replaced = (this.replaced || 0) + 1; const st = [this]; const re = /<(\/?)([a-z]+)([^>]*)>|([^<]+)/gi; let m;
      while ((m = re.exec(h))) {
        if (m[4]) { if (m[4].trim()) { const t = new El('#text'); t.text = m[4]; st[st.length - 1].appendChild(t); if (st[st.length - 1].tagName === 'TEXTAREA') st[st.length - 1].value = m[4]; } continue; }
        if (m[1]) { st.pop(); continue; }
        const e = new El(m[2]); for (const a of m[3].matchAll(/([\w-]+)="([^"]*)"/g)) e.setAttribute(a[1], a[2]);
        if (e.tagName === 'INPUT') e.value = e.getAttribute('value') || '';
        st[st.length - 1].appendChild(e); if (!VOID.has(e.tagName)) st.push(e);
      } }
    get html() { return this.childNodes.map((c) => c.tagName === '#TEXT' ? c.text : '<' + c.tagName.toLowerCase() + c.attributes.map((a) => ' ' + a.name + '="' + a.value + '"').join('') + '>' + (VOID.has(c.tagName) ? '' : c.html + '</' + c.tagName.toLowerCase() + '>')).join(''); }
  }
  const doc = { activeElement: null, createElement: (t) => new El(t) };
  const ctx = vm.createContext({ document: doc, applySty: (o) => { const v = o.getAttribute('data-sty'); if (v == null) return; o.removeAttribute('data-sty'); o.stySet = v; } });
  vm.runInContext('const FK_TYPES = ' + fkTypes + ';' + fnSrc('fkKey') + fnSrc('fkTake') + fnSrc('fkSync') + fnSrc('fkSet') + '\nthis.F = { fkKey, fkTake, fkSync, fkSet };', ctx);
  const F = ctx.F;
  ok(typeof F.fkTake === 'function' && typeof F.fkSet === 'function' && typeof F.fkSync === 'function', 'reason: fk_fns_missing');
  const page = (h) => { const root = new El('div'); root.setAttribute('id', 'app'); connectedRoot = root; root.innerHTML = h; root.replaced = 0; return root; };
  const OLD = '<div class="up"><p>舊</p><div class="ctr" data-sty="height:10px"><textarea id="inp" placeholder="打字"></textarea><span>尾</span></div></div><b>下</b>';
  const NEW = '<i>新頂</i><div class="up"><p>新</p><div class="ctr2" data-sty="height:20px"><em>前</em><textarea id="inp" placeholder="新提示" maxlength="9">ni</textarea><span>尾2</span></div></div><b>下2</b>';
  // 1. 同一個節點留著：值、組字(這裡用 value 代表)不動;祖先只換屬性;兄弟整批換新、順序照新畫面
  {
    const root = page(OLD), box = root.querySelectorAll('textarea')[0]; box.value = 'ni'; doc.activeElement = box;
    const Fk = F.fkTake(root), kept = F.fkSet(root, NEW, Fk);
    const now = root.querySelectorAll('textarea')[0];
    ok(kept === true && now === box && box.value === 'ni' && !box.removedOnce && root.replaced === 0, 'reason: fk_keep_same_node ' + JSON.stringify({ kept, same: now === box, v: box.value, rm: !!box.removedOnce, rp: root.replaced }));
    ok(root.html === '<i>新頂</i><div class="up"><p>新</p><div class="ctr2"><em>前</em><textarea id="inp" placeholder="新提示" maxlength="9"></textarea><span>尾2</span></div></div><b>下2</b>', 'reason: fk_tree_matches_new ' + root.html);
    const ctr = box.parentElement;
    ok(ctr.stySet === 'height:20px' && !ctr.hasAttribute('data-sty'), 'reason: fk_kept_ancestor_sty ' + ctr.stySet);
  }
  // Andy 12-07「滾輪要絲滑」:對話區的捲動節點(T)留著、只換裡面的內容;和有焦點的輸入框(F)可以同時留
  {
    const OT = '<div class="w"><div id="tl" class="tl"><p>一</p><p>二</p></div><div class="send"><textarea id="inp"></textarea></div></div><b>下</b>';
    const NT = '<i>頂</i><div class="w"><div id="tl" class="tl free"><p>一</p><p>二</p><p>三</p></div><div class="send"><textarea id="inp" placeholder="新">ab</textarea></div></div><b>下2</b>';
    let root = page(OT); const tl = root.querySelectorAll('div')[1], box = root.querySelectorAll('textarea')[0]; box.value = 'ab'; doc.activeElement = box;
    const kept = F.fkSet(root, NT, F.fkTake(root), { x: tl, k: F.fkKey(tl) });
    ok(kept === true && F.fkSet.t === true && root.querySelectorAll('div')[1] === tl && root.querySelectorAll('textarea')[0] === box && !tl.removedOnce && !box.removedOnce && root.replaced === 0, 'reason: fk_keeps_tl_and_box');
    ok(root.html === '<i>頂</i><div class="w"><div id="tl" class="tl free"><p>一</p><p>二</p><p>三</p></div><div class="send"><textarea id="inp" placeholder="新"></textarea></div></div><b>下2</b>', 'reason: fk_tl_content_swapped ' + root.html);
    root = page(OT); const tl2 = root.querySelectorAll('div')[1]; doc.activeElement = null;
    ok(F.fkSet(root, NT, null, { x: tl2, k: F.fkKey(tl2) }) === false && F.fkSet.t === true && root.querySelectorAll('div')[1] === tl2 && root.replaced === 0, 'reason: fk_keeps_tl_alone');
    root = page(OT); const tl3 = root.querySelectorAll('div')[1];
    F.fkSet(root, '<div class="w"><section><div id="tl"></div></section></div>', null, { x: tl3, k: F.fkKey(tl3) }); ok(F.fkSet.t === false && root.replaced === 1, 'reason: fk_tl_moved_rebuilds');
    // aeb5c REVIEW-preview-scroll-0b29656480 M1 FK10′:輸入框已離開頁面(舊樹裡的節點)⇒ 不算它;捲動節點照留(不整塊換)
    { const old = page(OT); const ob = old.querySelectorAll('textarea')[0]; ob.value = 'ab'; old.querySelectorAll('div')[0].remove();
      const r4 = page(OT); const tl4 = r4.querySelectorAll('div')[1]; const k4 = F.fkSet(r4, NT, { x: ob, k: F.fkKey(ob) }, { x: tl4, k: F.fkKey(tl4) });
      ok(k4 === false && F.fkSet.t === true && r4.replaced === 0 && r4.querySelectorAll('div')[1] === tl4 && r4.querySelectorAll('textarea')[0] !== ob, 'reason: fk_stale_box_dropped_tl_kept ' + JSON.stringify({ k4, t: F.fkSet.t, rp: r4.replaced })); }
    // M2:兩條路對到不同的新節點 / 留下的節點裡面還有另一個要留的 / 順序變了 ⇒ 整塊換;輸入框留住但捲動節點沒對上 ⇒ fkSet.t 是 false(render 要寫回位置)
    { const r5 = page('<div class="w"><div id="tl"><p>一</p></div><textarea id="inp"></textarea></div>'); const tl5 = r5.querySelectorAll('div')[1], b5 = r5.querySelectorAll('textarea')[0]; doc.activeElement = b5;
      const k5 = F.fkSet(r5, '<div class="w"><div id="tl"><p>一</p></div></div><div class="w"><textarea id="inp"></textarea></div>', F.fkTake(r5), { x: tl5, k: F.fkKey(tl5) });
      ok(k5 === false && F.fkSet.t === false && r5.replaced === 1, 'reason: fk_two_paths_split_rebuilds ' + JSON.stringify({ k5, t: F.fkSet.t, rp: r5.replaced })); }
    { const r6 = page('<div class="w"><div id="tl"><p>一</p><textarea id="inp"></textarea></div></div>'); const tl6 = r6.querySelectorAll('div')[1], b6 = r6.querySelectorAll('textarea')[0]; doc.activeElement = b6;
      const k6 = F.fkSet(r6, '<div class="w"><div id="tl"><p>一</p><p>二</p><textarea id="inp"></textarea></div></div>', F.fkTake(r6), { x: tl6, k: F.fkKey(tl6) });
      ok(k6 === false && F.fkSet.t === false && r6.replaced === 1, 'reason: fk_nested_keep_rebuilds ' + JSON.stringify({ k6, t: F.fkSet.t, rp: r6.replaced })); }
    { const r7 = page('<div class="w"><div id="tl"><p>一</p></div><div class="send"><textarea id="inp"></textarea></div></div>'); const tl7 = r7.querySelectorAll('div')[1], b7 = r7.querySelectorAll('textarea')[0]; doc.activeElement = b7;
      const k7 = F.fkSet(r7, '<div class="w"><div class="send"><textarea id="inp"></textarea></div><div id="tl"><p>一</p></div></div>', F.fkTake(r7), { x: tl7, k: F.fkKey(tl7) });
      ok(k7 === false && F.fkSet.t === false && r7.replaced === 1, 'reason: fk_order_changed_rebuilds ' + JSON.stringify({ k7, t: F.fkSet.t, rp: r7.replaced })); }
    { const r8 = page(OT); const tl8 = r8.querySelectorAll('div')[1], b8 = r8.querySelectorAll('textarea')[0]; b8.value = 'ab'; doc.activeElement = b8;
      const k8 = F.fkSet(r8, '<i>頂</i><div class="w"><section><div id="tl"><p>一</p></div></section><div class="send"><textarea id="inp">ab</textarea></div></div>', F.fkTake(r8), { x: tl8, k: F.fkKey(tl8) });
      ok(k8 === true && F.fkSet.t === false && r8.querySelectorAll('textarea')[0] === b8, 'reason: fk_box_kept_tl_moved_not_kept ' + JSON.stringify({ k8, t: F.fkSet.t })); }
  }
  // 2. 框本身的屬性抄新的、多的拿掉;value 屬性不碰
  {
    const root = page('<form><input id="q" data-k="1" value="舊" disabled="disabled" class="a"></form>'), box = root.querySelectorAll('input')[0]; box.value = 'abc'; doc.activeElement = box;
    F.fkSet(root, '<form><input id="q" data-k="1" value="abc" class="b"></form>', F.fkTake(root));
    ok(root.querySelectorAll('input')[0] === box && box.getAttribute('class') === 'b' && !box.hasAttribute('disabled') && box.getAttribute('value') === '舊' && box.value === 'abc', 'reason: fk_attrs_synced ' + JSON.stringify(box.attributes));
  }
  // 2b. 鍵含 data-*:兩個回答框，焦點在第二個;新畫面順序換了仍留對的那個
  {
    const root = page('<div><textarea data-ansfor="c1"></textarea></div><div><textarea data-ansfor="c2"></textarea></div>'), box = root.querySelectorAll('textarea')[1]; box.value = '答'; doc.activeElement = box;
    const kept = F.fkSet(root, '<div><textarea data-ansfor="c2">答</textarea></div><div><textarea data-ansfor="c1"></textarea></div>', F.fkTake(root));
    ok(kept === true && root.querySelectorAll('textarea')[0] === box && box.value === '答', 'reason: fk_key_uses_data_attrs ' + JSON.stringify({ kept, i: root.querySelectorAll('textarea').indexOf(box) }));
  }
  // 2c. 程式改了框裡該放的字(送出後清空、按 @ 插名字)⇒ 照舊換新框，新字才進得來;打字中(草稿 = 框裡的字)照留
  {
    const root = page('<div><textarea id="inp">打到一半</textarea></div>'), box = root.querySelectorAll('textarea')[0]; doc.activeElement = box;
    const kept = F.fkSet(root, '<div><textarea id="inp"></textarea></div>', F.fkTake(root));
    const now = root.querySelectorAll('textarea')[0];
    ok(kept === false && now !== box && now.value === '', 'reason: fk_app_changed_value_falls_back ' + JSON.stringify({ kept, v: now.value }));
    const root2 = page('<div><textarea id="inp">你好</textarea></div>'), box2 = root2.querySelectorAll('textarea')[0]; doc.activeElement = box2;
    ok(F.fkSet(root2, '<div><textarea id="inp">你好</textarea></div>', F.fkTake(root2)) === true && root2.querySelectorAll('textarea')[0] === box2, 'reason: fk_same_draft_kept');
  }
  // 3. 退回整塊換：同鍵兩個、祖先層數 / 標籤對不上、新畫面沒有、框已不在頁面
  const fallback = (oldH, newH, label, pre) => {
    const root = page(oldH), box = root.querySelectorAll('textarea')[0]; doc.activeElement = box; const Fk = F.fkTake(root); if (pre) pre(box);
    const kept = F.fkSet(root, newH, Fk);
    ok(kept === false && root.replaced === 1 && root.querySelectorAll('textarea')[0] !== box, 'reason: ' + label + ' ' + JSON.stringify({ kept, rp: root.replaced }));
  };
  fallback('<div><textarea data-ansfor="c1"></textarea></div>', '<div><textarea data-ansfor="c1"></textarea></div><div><textarea data-ansfor="c1"></textarea></div>', 'fk_ambiguous_falls_back');
  fallback('<div><textarea id="inp"></textarea></div>', '<section><textarea id="inp"></textarea></section>', 'fk_path_tag_mismatch_falls_back');
  fallback('<div><textarea id="inp"></textarea></div>', '<div><div><textarea id="inp"></textarea></div></div>', 'fk_path_depth_mismatch_falls_back');
  fallback('<div><textarea id="inp"></textarea></div>', '<div><textarea id="inp2"></textarea></div>', 'fk_gone_falls_back');
  fallback('<div><textarea id="inp"></textarea></div>', '<div><textarea id="inp"></textarea></div>', 'fk_detached_falls_back', (b) => b.parentElement.remove());
  // 4. 不留的情況：沒焦點、焦點不在 root、勾選框、沒有任何鍵的框
  {
    const root = page('<div><textarea id="inp"></textarea><input type="checkbox" id="cb"><input class="x"></div>');
    doc.activeElement = null; const a = F.fkTake(root);
    doc.activeElement = new El('textarea'); const b = F.fkTake(root);
    doc.activeElement = root.querySelectorAll('input')[0]; const c = F.fkTake(root);
    doc.activeElement = root.querySelectorAll('input')[1]; const d = F.fkTake(root);
    doc.activeElement = root.querySelectorAll('textarea')[0]; const e = F.fkTake(root);
    ok(a === null && b === null && c === null && d === null && e && e.k === 'TEXTAREA|inp', 'reason: fk_take_only_keyed_text_boxes ' + JSON.stringify([a, b, c, d, e].map((x) => x && x.k)));
  }
  // 5. 接線：render 在 innerHTML 前拿、用 fkSet 換主畫面;留住時 7 處還焦點都不跑
  {
    const r0 = ws.indexOf('  function render() {'), r1 = ws.indexOf('\n  // ---------- 動作 ----------', r0), R = ws.slice(r0, r1);
    const tAt = R.indexOf('    const fkF = fkMode === S.mode ? fkTake(el) : null;\n'), sAt = R.indexOf('    const fkKept = fkSet(el, `${pvBar()}'), gAt = R.indexOf('    if (!fkKept) {');
    const tail = gAt > 0 ? R.slice(gAt) : '';
    const restores = ['if (dwf)', 'if (arf)', 'if (ezf)', 'if (ghf)', 'if (focus)', 'if (sqF)', 'if (ansF)'];
    const outside = restores.filter((s) => R.indexOf(s) >= 0 && (R.indexOf(s) < gAt || R.indexOf(s) > gAt + tail.indexOf('\n    }\n')));
    ok(tAt > 0 && sAt > tAt && gAt > sAt && outside.length === 0 && /updDlgHtml\(\) : ''\}`, fkF, fkT\), tlKept = fkSet\.t;/.test(R), 'reason: fk_render_wired ' + JSON.stringify({ tAt, sAt, gAt, outside }));
    ok(!/\n    el\.innerHTML = `\$\{pvBar\(\)\}\$\{aqGone\(\)\}/.test(R), 'reason: fk_render_plain_innerhtml_back');
  }
}
// fc7f9 12-07(Andy 13:1x「我向下拉，畫面會一直向上跳回」):render 整頁重建後，區內捲軸還原、還焦點不捲整頁
{
  const fnSrc = (name) => { const a = ws.indexOf('  function ' + name + '('); const b = ws.indexOf('\n  }\n', a); return a >= 0 && b > a ? ws.slice(a, b + 4) : ''; };
  const lst = (name) => (ws.match(new RegExp('  const ' + name + ' = (\\[[^\\]]*\\]);')) || [])[1] || '[]';
  const ctx = vm.createContext({});
  vm.runInContext('const SC_KEEP = ' + lst('SC_KEEP') + '; const SC_SELF = ' + lst('SC_SELF') + ';' + fnSrc('scKeep') + fnSrc('scRestore') + fnSrc('focusStay') + '\nthis.F = { SC_KEEP, SC_SELF, scKeep, scRestore, focusStay };', ctx);
  const F = ctx.F;
  ok(typeof F.scKeep === 'function' && typeof F.scRestore === 'function' && typeof F.focusStay === 'function', 'reason: sc_fns_missing');
  // 1. 重畫前捲到一半的區，重畫後(新的元素)回到原位;沒捲的不記
  const box = (t, l) => ({ scrollTop: t, scrollLeft: l || 0 });
  const mk = (m) => ({ querySelectorAll: (q) => m[q] || [] });
  const before = mk({ '.treebox': [box(340)], '.inbl': [box(0), box(120, 8)], '.srw': [box(0)] });
  const k = F.scKeep(before);
  ok(k.length === 2, 'reason: sc_keep_only_scrolled ' + JSON.stringify(k));
  const after = { '.treebox': [box(0)], '.inbl': [box(0), box(0)], '.srw': [box(0)] };
  F.scRestore(mk(after), k);
  ok(after['.treebox'][0].scrollTop === 340 && after['.inbl'][1].scrollTop === 120 && after['.inbl'][1].scrollLeft === 8 && after['.inbl'][0].scrollTop === 0, 'reason: sc_restore ' + JSON.stringify(after));
  { const odd = { '.treebox': [box(0)], '.inbl': [box(0), box(0), box(0)] }; F.scRestore(mk(odd), k);
    ok(odd['.treebox'][0].scrollTop === 340 && odd['.inbl'].every((x) => x.scrollTop === 0), 'reason: sc_count_changed_not_restored ' + JSON.stringify(odd)); }
  { const moved = { '.treebox': [box(55)], '.inbl': [box(0), box(0)] }; F.scRestore(mk(moved), k);
    ok(moved['.treebox'][0].scrollTop === 55 && moved['.inbl'][1].scrollTop === 120, 'reason: sc_restore_overwrites_newer_scroll ' + JSON.stringify(moved)); }
  F.scRestore(mk({}), k); F.scRestore(null, k); F.scRestore(mk(after), null); ok(F.scKeep(null).length === 0, 'reason: sc_missing_root');
  // 2. 還焦點不捲整頁:focus 要帶 preventScroll;舊瀏覽器不收參數就退回 focus()
  let got = null; F.focusStay({ focus: (o) => { got = o; } });
  ok(got && got.preventScroll === true, 'reason: focus_prevent_scroll ' + JSON.stringify(got));
  let plain = 0; F.focusStay({ focus: (o) => { if (o) throw new Error('old'); plain++; } }); F.focusStay(null);
  ok(plain === 1, 'reason: focus_fallback');
  // 3. ws.css 每個會自己捲動的區都要在表裡(SC_KEEP 或自己還原的 SC_SELF),新加一區沒登記就紅
  const css = read('apps/web/dist/ws.css');
  const scrollers = [...css.matchAll(/([^{}]+)\{[^}]*overflow(?:-[xy])?:\s*(?:auto|scroll)/g)].map((m) => m[1].trim().split(',').map((x) => (x.trim().match(/\.[\w-]+(?=[^.]*$)/) || [''])[0])).flat().filter(Boolean);
  const known = new Set([...F.SC_KEEP, ...F.SC_SELF]);
  const miss = [...new Set(scrollers)].filter((x) => !known.has(x));
  ok(scrollers.length >= 20 && miss.length === 0, 'reason: sc_css_not_listed ' + miss.join(','));
  // 4. 接線:render 在 innerHTML 前記、apRestore 後還原;還焦點那段沒有會捲整頁的 .focus()
  const r0 = ws.indexOf('  function render() {'), r1 = ws.indexOf('\n  // ---------- 動作 ----------', r0), R = ws.slice(r0, r1);
  const kAt = R.indexOf('    const scK = scKeep(el);'), hAt = R.indexOf('    const fkKept = fkSet(el, `${pvBar()}${aqGone()}'), rAt = R.indexOf('    queueMicrotask(() => scRestore(el, scK));');
  ok(kAt > 0 && hAt > kAt && rAt > hAt && rAt > R.indexOf('    apRestore(el, apK);'), 'reason: sc_render_not_wired ' + [kAt, hAt, rAt].join(','));
  const tail = R.slice(R.indexOf('    if (dwf) {'));
  ok(tail.length > 200 && !/\.focus\(\)/.test(tail) && (tail.match(/focusStay\(/g) || []).length === 7, 'reason: render_focus_scrolls_page');
  // 5. 指引目標在兩個之間來回換，不會每換一次就捲一次:記所有捲過的目標，不是只記最後一個
  { const g = (ws.match(/\n    if \(\(tr\.bottom < 0[^\n]*\n/) || [''])[0];
    ok(/&& !\(S\.gScr && S\.gScr\[R\.key\]\)\) \{ \(S\.gScr = S\.gScr \|\| \{\}\)\[R\.key\] = 1; R\.to\.scrollIntoView/.test(g) && !/S\.gScr = R\.sel/.test(ws), 'reason: guide_scroll_once_per_target');
    ok(ws.includes("    return { sel, key: na + '|' + sel, to, ring: hz || to,"), 'reason: guide_scroll_key_without_step'); } // aeb5c M1:共用的鈕換步驟要再捲
}
// 9ad07 12-07:背景分頁的系統通知(等你決定件數 / 急件數變多)。每條兩個方向。
{ const a = ws.indexOf('  const PN_MAX = 6'), z = ws.indexOf('  function askBeep() {');
  ok(a > 0 && z > a, 'reason: pn_block_missing');
  const seats = { s1: { seat_id: 's1', display: '小\u2028明\u0007' }, s2: { seat_id: 's2', name: 'b2' }, s3: { seat_id: 's3', display: '\u202e乙\u200b甲\u2066\ufeff' }, s4: { seat_id: 's4', display: 'x'.repeat(40) } };
  const cx = vm.createContext({ seatById: (id) => seats[id] || null, seatName: (s) => String(s.display || s.name || s.seat_id) });
  vm.runInContext(ws.slice(a, z) + '\nthis.F = { pnPlan, pnText, PN_MAX };', cx);
  const { pnPlan, pnText } = cx.F, H = 3600000;
  const st = () => ({ cnt: {}, seen: new Set(), sent: [] });
  const d = (count, keys, ready = true) => ({ d: { ready, count, items: keys.map((k) => ({ key: k, seat: 's1', text: '請馬上按指紋確認' })) } });
  // 開頁時已在的不跳 ⇔ 之後多出來的才跳
  { const S1 = st(); ok(pnPlan(S1, d(2, ['a', 'b']), 0, true, true).length === 0, 'reason: pn_first_read_notifies');
    const o = pnPlan(S1, d(3, ['a', 'b', 'c']), 1, true, true); ok(o.length === 1 && o[0].key === 'd:c' && o[0].seat === 's1' && o[0].kind === 'd', 'reason: pn_new_not_notified'); }
  // 還沒讀到(ready false)不算基準 ⇔ 讀到後才定基準
  { const S1 = st(); pnPlan(S1, d(0, [], false), 0, true, true); ok(pnPlan(S1, d(1, ['a']), 1, true, true).length === 0, 'reason: pn_not_ready_used_as_base');
    ok(pnPlan(S1, d(2, ['a', 'b']), 2, true, true).length === 1, 'reason: pn_after_ready_silent'); }
  // 分頁在前面不跳 ⇔ 在背景才跳;前面看過的,之後切到背景也不補跳
  { const S1 = st(); pnPlan(S1, d(0, []), 0, true, true);
    ok(pnPlan(S1, d(1, ['a']), 1, false, true).length === 0, 'reason: pn_visible_notifies');
    const o = pnPlan(S1, d(2, ['a', 'b']), 2, true, true); ok(o.length === 1 && o[0].key === 'd:b', 'reason: pn_seen_in_front_replayed ' + o.map((x) => x.key));
    ok(o.length >= 1, 'reason: pn_hidden_silent'); }
  // 沒權限不跳 ⇔ 有權限才跳
  { const S1 = st(); pnPlan(S1, d(0, []), 0, true, false);
    ok(pnPlan(S1, d(1, ['a']), 1, true, false).length === 0 && S1.sent.length === 0, 'reason: pn_without_permission');
    ok(pnPlan(S1, d(2, ['a', 'b']), 2, true, true).length === 1, 'reason: pn_granted_silent'); }
  // 同一件只跳一次(件數掉了又回來)⇔ 換一件就跳
  { const S1 = st(); pnPlan(S1, d(0, []), 0, true, true); pnPlan(S1, d(1, ['a']), 1, true, true); pnPlan(S1, d(0, []), 2, true, true);
    ok(pnPlan(S1, d(1, ['a']), 3, true, true).length === 0, 'reason: pn_same_item_twice');
    pnPlan(S1, d(0, []), 4, true, true); ok(pnPlan(S1, d(1, ['b']), 5, true, true).length === 1, 'reason: pn_other_item_silent'); }
  // aeb5c M1:一件結掉、同時進來一件(件數不變)⇒ 新的那件要跳 ⇔ 同一件重讀不跳;件數變多也照跳新的那件
  { const S1 = st(); pnPlan(S1, d(1, ['a']), 0, true, true);
    const o = pnPlan(S1, d(1, ['b']), 1, true, true); ok(o.length === 1 && o[0].key === 'd:b', 'reason: pn_swap_silent ' + JSON.stringify(o));
    ok(pnPlan(S1, d(1, ['b']), 2, true, true).length === 0, 'reason: pn_reread_notifies');
    ok(pnPlan(S1, d(2, ['b', 'c']), 3, true, true).length === 1, 'reason: pn_more_count_silent'); }
  // 件數多了但這一頁看不到是哪件 ⇒ 跳一則不帶席名;同一個件數不重跳 ⇔ 掉下去再上來會再跳
  { const S1 = st(); pnPlan(S1, d(1, ['a']), 0, true, true);
    const o = pnPlan(S1, d(2, ['a']), 1, true, true); ok(o.length === 1 && o[0].seat === '' && o[0].key === 'd:#2', 'reason: pn_count_only_missed');
    ok(pnPlan(S1, d(2, ['a']), 2, true, true).length === 0, 'reason: pn_count_only_repeats');
    pnPlan(S1, d(1, ['a']), 3, true, true); ok(pnPlan(S1, d(2, ['a']), 4, true, true).length === 1, 'reason: pn_count_only_never_again'); }
  // 每小時最多 6 則 ⇔ 滿一小時後又能跳
  { const S1 = st(); pnPlan(S1, d(0, []), 0, true, true); let got = 0; const K = [];
    for (let i = 1; i <= 8; i++) { K.push('k' + i); got += pnPlan(S1, d(i, K), i, true, true).length; }
    ok(got === 6, 'reason: pn_hour_cap ' + got);
    K.push('k9'); ok(pnPlan(S1, d(9, K), H, true, true).length === 0 && S1.sent.length === 6, 'reason: pn_window_not_rolling');
    K.push('k10'); ok(pnPlan(S1, d(10, K), H + 7, true, true).length === 1, 'reason: pn_cap_never_resets'); }
  // 急件:inbox 沒讀到不動 ⇔ 讀到後急件變多才跳;兩類各自算基準
  { const S1 = st(), u = (count, ids, ready = true) => ({ u: { ready, count, items: ids.map((k) => ({ key: k, seat: 's2' })) } });
    pnPlan(S1, Object.assign(d(0, []), u(0, [], false)), 0, true, true); ok(S1.cnt.u === undefined && S1.cnt.d === 0, 'reason: pn_urgent_base_without_inbox');
    ok(pnPlan(S1, u(1, ['q1']), 1, true, true).length === 0, 'reason: pn_urgent_first_read_notifies');
    const o = pnPlan(S1, u(2, ['q1', 'q2']), 2, true, true); ok(o.length === 1 && o[0].kind === 'u' && o[0].key === 'u:q2', 'reason: pn_urgent_silent'); }
  // 通知字:只有席名 + 固定字,不帶席寫的字;席名去掉控制字元、最多 24 字 ⇔ 不知道哪一席就不寫席名
  ok(pnText({ kind: 'd', seat: 's1' }) === '小明 要你決定,打開 AIB 看' && pnText({ kind: 'u', seat: 's2' }) === 'b2 有急件,打開 AIB 看', 'reason: pn_text_shape');
  ok(pnText({ kind: 'd', seat: '' }) === '有一件要你決定,打開 AIB 看' && pnText({ kind: 'u', seat: '' }) === '有一件急件,打開 AIB 看', 'reason: pn_text_without_seat');
  ok(!/text|first_line|item|why/.test(ws.slice(ws.indexOf('  const pnText = '), ws.indexOf('  // 純函式(刀與測試直接叫)'))) && !/\.text\b|first_line|\.item\b|\.why\b/.test(ws.slice(ws.indexOf('  function pnTick() {'), z)), 'reason: pn_text_reads_seat_words');
  ok(pnText({ kind: 'd', seat: 's4' }).length === 24 + ' 要你決定,打開 AIB 看'.length, 'reason: pn_name_not_clipped');
  // afb95 L1:看不見 / 改方向的字去掉 ⇔ 一般席名照原樣(上面 pn_text_shape);找不到這一席 ⇒ 不帶席名(不拿 seat 字串)
  ok(pnText({ kind: 'u', seat: 's3' }) === '乙甲 有急件,打開 AIB 看', 'reason: pn_name_keeps_bidi ' + JSON.stringify(pnText({ kind: 'u', seat: 's3' })));
  ok(pnText({ kind: 'd', seat: 'seat_unknown' }) === '有一件要你決定,打開 AIB 看' && pnText({ kind: 'u', seat: 'seat_unknown' }) === '有一件急件,打開 AIB 看', 'reason: pn_unknown_seat_named');
  // pnSrc:等你決定 = 右欄第 1 格的件數(evCount(1))+ 那一格的卡(以前的題目不算);急 = inbox 的 counts.urgent + 沒結的 urgent 列
  { const S = { slotsDone: false, inbox: null }, G = { 1: [{ card: 'c1', seat: 's1' }, { key: 'k2', seat: 's2', past: true }] };
    const sx = vm.createContext({ S, EVP: { 1: { cards: [{ card: 'c3', seat: 's1' }] } }, evByCls: () => G, evCount: (k, g) => (k === 1 && g === G ? 7 : -1), isPast: (x) => !!x.past, cinbId: (v) => String(v || '').replace(/^seat:(legacy:)?/, '') });
    vm.runInContext(ws.slice(ws.indexOf('  function pnSrc() {'), ws.indexOf('  const pnPerm = ')) + '\nthis.pnSrc = pnSrc;', sx);
    let r = sx.pnSrc(); ok(!r.d.ready && !r.u.ready && r.u.count === 0 && r.u.items.length === 0, 'reason: pn_src_ready_before_load');
    ok(r.d.count === 7 && r.d.items.map((x) => x.key + '/' + x.seat).join() === 'c1/s1,c3/s1', 'reason: pn_src_decide_items ' + JSON.stringify(r.d));
    S.slotsDone = true; S.inbox = { counts: { urgent: 2 }, rows: [{ id: 'q1', level: 'urgent', from_seat: 'seat:legacy:s2' }, { id: 'q2', level: 'urgent', done_at: 'x', from_seat: 'seat:s1' }, { id: 'q3', level: 'normal', from_seat: 'seat:s1' }, { id: 'q4', level: 'urgent', superseded_by: 'q1', from_seat: 'seat:s1' }] };
    r = sx.pnSrc(); ok(r.d.ready && r.u.ready, 'reason: pn_src_not_ready_after_load');
    ok(r.u.count === 2 && r.u.items.map((x) => x.key + '/' + x.seat).join() === 'q1/s2', 'reason: pn_src_urgent_items ' + JSON.stringify(r.u)); }
  // 沒有 /api/v1/inbox ⇒ 待審條沒有列(不給示意列)⇔ 有 inbox ⇒ 列這一席的信
  { const S = { inbox: null }, cx2 = vm.createContext({ S });
    const c0 = ws.indexOf('  const CINB_RANK = '), c1 = ws.indexOf('  function cinbStrip(s) {');
    vm.runInContext(ws.slice(c0, c1) + '\nthis.cinbRows = cinbRows;', cx2);
    const me = { seat_id: 's1' };
    ok(cx2.cinbRows(me).L.length === 0 && cx2.cinbRows(me).demo === false, 'reason: cinb_rows_without_inbox');
    S.inbox = { rows: [{ id: 'm1', from_seat: 'seat:s1', to_seat: 'human:andy', held_human: true }, { id: 'm2', from_seat: 'seat:s9', to_seat: 'seat:s8' }] };
    ok(cx2.cinbRows(me).L.map((m) => m.id).join() === 'm1', 'reason: cinb_rows_with_inbox'); }
  // 背景重拉:沒開通知不拉(跟以前一樣)⇔ 開了才拉;15 秒內第二次不拉、排一個補拉(只排一個)⇔ 過了 15 秒又拉
  { let perm = 'default', ticks = 0; const T = []; const bx = vm.createContext({ Notification: { get permission() { return perm; } }, setTimeout: (f, ms) => { T.push([f, ms]); return T.length; }, tick: () => { ticks++; } });
    vm.runInContext(ws.slice(ws.indexOf('  const pnPerm = '), ws.indexOf('  function pnTick() {')) + ws.slice(ws.indexOf('  const PN_BG = 15000'), ws.indexOf('  const pnBtn = ')) + '\nthis.pnBgOk = pnBgOk;', bx);
    ok(bx.pnBgOk(100000) === false && T.length === 0, 'reason: pn_bg_without_permission');
    perm = 'granted'; ok(bx.pnBgOk(100000) === true, 'reason: pn_bg_granted_not_pulled');
    ok(bx.pnBgOk(105000) === false && T.length === 1 && T[0][1] === 10000, 'reason: pn_bg_not_throttled ' + JSON.stringify(T.map((x) => x[1])));
    ok(bx.pnBgOk(106000) === false && T.length === 1, 'reason: pn_bg_retry_piles_up');
    T[0][0](); ok(ticks === 1, 'reason: pn_bg_retry_not_ticking');
    ok(bx.pnBgOk(115000) === true, 'reason: pn_bg_never_again'); }
  ok(ws.includes("    if (!force && document.hidden) { if (!pnBgOk()) return; busy = true; try { await pnBgPull(); }") && ws.includes("finally { busy = false; if (!S.add) render(); if (again) { again = false; setTimeout(() => tick(true), 0); } } return; } // aeb5c N1") && ws.includes("function poke() { clearTimeout(PUSH.t); PUSH.t = setTimeout(() => tick(), 250); }") && ws.includes("document.addEventListener('visibilitychange', () => { if (!document.hidden) tick(true); });"), 'reason: pn_bg_not_wired');
  // 9ad07 預覽 4 第 2 顆:背景只拉 slots(每次)+ inbox(隔一次);15 秒一次 ⇒ 30 秒內最多 3 個請求 ⇔ inbox 不是永遠不拉;沒配對不拉
  { const S = { paired: true }, got = [], bx2 = vm.createContext({ S, token: () => 't', soft: (q) => q.catch(() => null), get: async (u) => { got.push(u); return u === '/api/v1/slots' ? { slots: [{ card_id: 'c1', level: 1 }], counts: { 1: 1 }, counts_now: { 1: 1 }, as_of: 'x' } : { rows: [], counts: { urgent: 0 } }; } });
    const t0 = ws.indexOf('  function inboxTake(ib) {'), t1 = ws.indexOf('  async function loadCore() {');
    vm.runInContext(ws.slice(ws.indexOf('  const INBOX = { off: false };'), ws.indexOf('\n  }\n', ws.indexOf('  function inboxGet(')) + 4) + ws.slice(t0, t1) + ws.slice(ws.indexOf('  const PN_BG = 15000'), ws.indexOf('  function pnBgOk(')) + ws.slice(ws.indexOf('  async function pnBgPull() {'), ws.indexOf('  const pnBtn = ')) + '\nthis.pnBgPull = pnBgPull;', bx2);
    lateChecks.push((async () => {
      await bx2.pnBgPull(); ok(got.join() === '/api/v1/slots,/api/v1/inbox?scope=all' && S.slotsDone === true && (S.aslots || []).length === 1 && (S.slotCountsNow || {})[1] === 1 && S.inbox && S.inbPfx === '', 'reason: pn_bg_pull_no_inbox ' + got.join());
      await bx2.pnBgPull(); ok(got.length === 3 && got[2] === '/api/v1/slots', 'reason: pn_bg_pull_over_three ' + got.join());
      await bx2.pnBgPull(); ok(got.length === 5 && got[4] === '/api/v1/inbox?scope=all', 'reason: pn_bg_pull_inbox_never_again ' + got.join());
      S.paired = false; await bx2.pnBgPull(); ok(got.length === 5, 'reason: pn_bg_pull_unpaired');
    })());
    // loadCore 與背景輕拉寫 S 的是同一段
    ok(ws.includes('        inboxTake(ib);\n') && ws.includes("        if (slotsR || (res[4] && res[4].status === 'fulfilled')) slotsTake(slotsR);"), 'reason: pn_bg_take_split'); }
  // 9ad07 預覽 4 第 3 顆:右欄頁快取鍵看卡號集合 ⇒ 一件換一件(件數不變)鍵要變 ⇔ 同一批卡換順序、別類的卡變了,鍵不變
  { const S = { aslots: [{ card_id: 'a', level: 1 }, { card_id: 'z', level: 2 }] }, kx = vm.createContext({ S, slotCount: () => 1 });
    vm.runInContext(ws.slice(ws.indexOf('  function slotIdsKey(k) {'), ws.indexOf('  async function evFetch(k, page) {')) + '\nthis.evKey = evKey;', kx);
    const k0 = kx.evKey(1, 1);
    S.aslots = [{ card_id: 'b', level: 1 }, { card_id: 'z', level: 2 }]; ok(kx.evKey(1, 1) !== k0, 'reason: pn_evkey_swap');
    S.aslots = [{ card_id: 'b', level: 1 }, { card_id: 'c', slot: 1 }]; const k1 = kx.evKey(1, 1); S.aslots = [{ card_id: 'c', slot: 1 }, { card_id: 'b', level: 1 }]; ok(kx.evKey(1, 1) === k1, 'reason: pn_evkey_order');
    S.aslots = [{ card_id: 'a', level: 1 }, { card_id: 'y', level: 2 }]; ok(kx.evKey(1, 1) === k0, 'reason: pn_evkey_other_slot'); }
  // 接線:render 叫 pnTick;沒權限的鈕只在 default 時出、按了才問;tag 不帶字
  ok(ws.includes("    try { pnTick(); } catch (e) { /* 系統通知壞了不擋畫面 */ }") && ws.includes("${evBlkCtrl('dq', true)}${typeof pnBtn === 'function' ? pnBtn() : ''}</div>") && ws.includes("    if (x.closest('[data-pnask]')) { pnAsk(); return; }") && ws.includes("pnPerm() === 'default' ?") && ws.includes("tag: 'aib-pn-' + x.key"), 'reason: pn_not_wired');
  ok((ws.match(/(?<!function )pnAsk\(\)/g) || []).length === 1, 'reason: pn_asks_without_click');
  ok(ws.includes("&& !rd && !(typeof pnBtn === 'function' && pnBtn())) return '';"), 'reason: pn_button_hidden_when_nothing_waits');
}
// 9ad07 12-07 閒置空轉(39ac5,PERF-idle-cpu r2):輸出一行只解析一次;turnOf / outItems / workTools / runStream 都走 lineJ
{
  ok((ws.match(/JSON\.parse\(p\.line\)/g) || []).length === 1, 'reason: linej_bypassed');
  ok((ws.match(/(?<!function )lineJ\(it, p\)/g) || []).length === 5, 'reason: linej_call_sites ' + (ws.match(/(?<!function )lineJ\(it, p\)/g) || []).length);
  const fs1 = (name) => { const a = ws.indexOf('  function ' + name + '('); const b = ws.indexOf('\n  }\n', a); return a >= 0 && b > a ? ws.slice(a, b + 4) : ''; };
  let parsed = 0; const J = { parse: (s) => { parsed++; return JSON.parse(s); }, stringify: JSON.stringify };
  const lx = vm.createContext({ JSON: J });
  vm.runInContext(fs1('lineJ') + 'this.lineJ = lineJ;', lx);
  const it = { payload: { line: '{"type":"assistant"}' } };
  ok(lx.lineJ(it, it.payload).type === 'assistant' && lx.lineJ(it, it.payload).type === 'assistant' && parsed === 1, 'reason: linej_parses_twice ' + parsed);
  const bad = { payload: { line: 'not json' } };
  ok(lx.lineJ(bad, bad.payload) === null && lx.lineJ(bad, bad.payload) === null && parsed === 2, 'reason: linej_bad_line_reparsed ' + parsed);
  // turnOf 連算兩次:第二次一行都不再解析(以前每次 4000 行全部重來)
  const items = []; for (let i = 0; i < 4000; i++) items.push({ type: 'session.output', occurred_at: new Date(1e12 + i * 1000).toISOString(), payload: { line: i % 50 === 49 ? '{"type":"result","duration_ms":5,"num_turns":1}' : '{"type":"assistant","message":{"content":[{"type":"text","text":"x' + i + '"}]}}' } });
  const tx = vm.createContext({ JSON: J, S: { out: { s1: { items } } }, lastSession: () => ({ id: 's1', state: 'running' }), Date });
  vm.runInContext(fs1('lineJ') + fs1('turnOf') + 'this.turnOf = turnOf;', tx);
  parsed = 0; const t1 = tx.turnOf('a'); const p1 = parsed; const t2 = tx.turnOf('a');
  ok(p1 === 4000 && parsed === 4000, 'reason: linej_turn_reparses ' + p1 + '/' + parsed);
  ok(JSON.stringify(t1) === JSON.stringify(t2) && t1 && t1.last, 'reason: linej_turn_changed');
}
// 9ad07 12-07 閒置空轉(39ac5,PERF-idle-cpu r2):私訊串 404 記 5 分鐘不再讀、自己寄信就清;收件匣清單 404 一次就停到重整
{
  const blk = (a0, name) => { const a = ws.indexOf(a0), b = ws.indexOf('\n  }\n', ws.indexOf('  ' + name + '(', a)) + 4; return a > 0 && b > a ? ws.slice(a, b) : ''; };
  const tsrc = blk('  const T404 = new Map(), T404_MS = 300000;', 'async function threadGet'), isrc = blk('  const INBOX = { off: false };', 'function inboxGet');
  ok(tsrc && isrc, 'reason: t404_found');
  const calls = []; let now = 1e12, mode = {};
  const cx = vm.createContext({ Date: { now: () => now }, encodeURIComponent, Map, Promise,
    get: async (u) => { calls.push(u); const m = mode[u]; if (m) { const e = new Error('x'); e.status = m; throw e; } return { messages: [1] }; } });
  vm.runInContext(tsrc + isrc + 'this.threadGet = threadGet; this.inboxGet = inboxGet; this.T404 = T404; this.INBOX = INBOX;', cx);
  lateChecks.push((async () => {
    mode['/api/v1/threads/a'] = 404;
    ok((await cx.threadGet('a')) === null && calls.length === 1, 'reason: t404_not_null');
    now += 299000; ok((await cx.threadGet('a')) === null && calls.length === 1, 'reason: t404_asks_again_too_soon');
    now += 2000; await cx.threadGet('a'); ok(calls.length === 2, 'reason: t404_never_asks_again');
    cx.T404.clear(); delete mode['/api/v1/threads/a']; const r = await cx.threadGet('a'); ok(r && r.messages[0] === 1 && calls.length === 3, 'reason: t404_clear_not_asking');
    mode['/api/v1/threads/b'] = 500; let threw = false; try { await cx.threadGet('b'); } catch (e) { threw = e.status === 500; } ok(threw && !cx.T404.has('b'), 'reason: t404_eats_other_errors');
    mode['/api/v1/inbox?scope=all'] = 500; threw = false; try { await cx.inboxGet('/api/v1/inbox?scope=all'); } catch (e) { threw = true; } ok(threw && cx.INBOX.off === false, 'reason: inbox_off_on_other_error');
    mode['/api/v1/inbox?scope=all'] = 404; const n0 = calls.length;
    ok((await cx.inboxGet('/api/v1/inbox?scope=all')) === null && cx.INBOX.off === true && calls.length === n0 + 1, 'reason: inbox_404_not_off');
    delete mode['/api/v1/inbox?scope=all']; ok((await cx.inboxGet('/api/v1/inbox?scope=all')) === null && calls.length === n0 + 1, 'reason: inbox_asks_after_404');
  })());
  // 接線:每席串與兩席串都走 threadGet;收件匣清單都走 inboxGet,單封信不走;自己寄信清 404 記錄
  ok(ws.includes("      const r = await threadGet(threadId(S.me, 'seat:' + id)); S.threads[id] = (r && r.messages) || [];") && ws.includes('      try { const r = await threadGet(k); out[k] = (r && r.messages) || []; }'), 'reason: t404_not_wired');
  ok(!/get\('\/api\/v1\/inbox\?/.test(ws.replace(/inboxGet\(/g, '')) && (ws.match(/inboxGet\('\/api\/v1\/inbox\?/g) || []).length === 4 && ws.includes("soft(get('/api/v1/inbox/' + encodeURIComponent(id)))"), 'reason: inbox_off_not_wired');
  ok(ws.includes("    if (type === 'thread_send' || type === 'message_send') T404.clear();"), 'reason: t404_not_cleared_on_send');
}
// 9ad07 12-07 閒置空轉(39ac5):閒置 60 秒 / 失焦 / 分頁藏起來 ⇒ html.calm,只停 CSS 動畫與 transition;
// 回前景、拿回焦點、有輸入 ⇒ 立刻解除;這一段不碰 fetch、通知、tick
{
  const css = fs.readFileSync(path.join(__dirname, '../dist/ws.css'), 'utf8');
  // aeb5c M1:只停帶 infinite 的動畫;同一條還有進場動畫的,進場那一項要 running(閒置後才出現的視窗不能停在透明)
  // 期望值從 ws.css 本身(calm 規則以外)算:每條 animation 帶 infinite 的選擇器 ⇒ 一條 html.calm 規則,逐項 paused / running
  const plain = css.replace(/\/\*[\s\S]*?\*\//g, '');
  const split = (v) => { const r = []; let d = 0, c = ''; for (const ch of v) { if (ch === '(') d++; if (ch === ')') d--; if (ch === ',' && !d) { r.push(c); c = ''; } else c += ch; } r.push(c); return r.map((x) => x.trim()); };
  const want = [], have = [], re = /([^{}@]+)\{([^{}]*)\}/g; let m;
  while ((m = re.exec(plain))) {
    const sel = m[1].trim(), body = m[2];
    if (/html\.calm/.test(sel)) { have.push(sel + '{' + body + '}'); continue; }
    const a = body.match(/(?:^|;)\s*animation\s*:([^;]*)/); if (!a || !/\binfinite\b/.test(a[1])) continue;
    want.push(split(sel).map((s) => 'html.calm ' + s).join(',') + '{animation-play-state:' + split(a[1]).map((x) => (/\binfinite\b/.test(x) ? 'paused' : 'running')).join(',') + '!important}');
  }
  ok(!/animation-iteration-count|animation-name/.test(plain), 'reason: calm_longhand_not_covered');
  ok(want.length >= 20, 'reason: calm_css_rule_missing ' + want.length);
  const tr = 'html.calm *,html.calm *::before,html.calm *::after{transition:none!important}';
  ok(!have.some((x) => /^html\.calm \*/.test(x) && /animation/.test(x)), 'reason: calm_css_does_more_than_pause');
  ok(have.includes(tr) && JSON.stringify(have.filter((x) => x !== tr)) === JSON.stringify(want), 'reason: calm_css_rule_missing ' + have.length + '/' + want.length);
  const a = ws.indexOf('  const CALM_MS = '), b = ws.indexOf('  calmWake();\n', a);
  ok(a > 0 && b > a, 'reason: calm_found');
  const blk = ws.slice(a, b + '  calmWake();\n'.length);
  ok(!/fetch|tick|Notification|render|pnTick|setInterval/.test(blk), 'reason: calm_touches_more_than_a_class');
  const L = { win: {}, doc: {} }, cls = new Set(), T = [];
  const add = (m) => (t, f) => { (m[t] = m[t] || []).push(f); };
  const cb = vm.createContext({
    Date: { now: () => cb.__now }, __now: 1000000,
    setTimeout: (f, ms) => { T.push({ f, ms, at: cb.__now + ms, live: true }); return T.length; },
    clearTimeout: (i) => { if (T[i - 1]) T[i - 1].live = false; },
    window: { addEventListener: add(L.win) },
    document: { hidden: false, addEventListener: add(L.doc), documentElement: { classList: { contains: (c) => cls.has(c), toggle: (c, on) => { if (on) cls.add(c); else cls.delete(c); } } } },
  });
  vm.runInContext(blk, cb);
  const run = (ms) => { cb.__now += ms; for (const t of T) if (t.live && t.at <= cb.__now) { t.live = false; t.f(); } };
  const fire = (m, t) => (m[t] || []).forEach((f) => f({}));
  ok(!cls.has('calm'), 'reason: calm_on_at_load');
  run(59000); ok(!cls.has('calm'), 'reason: calm_too_early');
  run(1500); ok(cls.has('calm'), 'reason: calm_not_after_idle');
  fire(L.win, 'pointermove'); ok(!cls.has('calm'), 'reason: calm_stays_on_input');
  run(30000); fire(L.win, 'keydown'); run(40000); ok(!cls.has('calm'), 'reason: calm_ignores_later_input');
  run(25000); ok(cls.has('calm'), 'reason: calm_not_after_idle_again');
  fire(L.win, 'wheel'); ok(!cls.has('calm'), 'reason: calm_stays_on_wheel');
  fire(L.win, 'blur'); ok(cls.has('calm'), 'reason: calm_not_on_blur');
  fire(L.win, 'focus'); ok(!cls.has('calm'), 'reason: calm_stays_on_focus');
  cb.document.hidden = true; fire(L.doc, 'visibilitychange'); ok(cls.has('calm'), 'reason: calm_not_when_hidden');
  cb.document.hidden = false; fire(L.doc, 'visibilitychange'); ok(!cls.has('calm'), 'reason: calm_stays_when_visible');
  for (const t of ['pointerdown', 'pointermove', 'keydown', 'wheel', 'touchstart', 'focus']) { fire(L.win, 'blur'); fire(L.win, t); ok(!cls.has('calm'), 'reason: calm_stays_on_' + t); }
}
// 9ad07 12-07 打字卡(39ac5):#inp 每鍵只記草稿與過濾 @ 清單;「會送給」與送出鈕停打 150ms 才算,內容沒變不換 #tol
{
  const a = ws.indexOf('  const TOL = { t: 0 }, TOL_MS = 150;'), b = ws.indexOf('\n  }\n', ws.indexOf('  function refreshTo(kind) {', a)) + 4;
  ok(a > 0 && b > a, 'reason: tol_found');
  ok(ws.includes("    if (S.mode === 'shared' || S.mode === 'node') refreshSoon(S.mode);\n") && !ws.includes("    if (S.mode === 'shared' || S.mode === 'node') refreshTo(S.mode);\n"), 'reason: tol_per_key');
  const T = [], calls = []; let now = 0; let tol = { outerHTML: '<div class="tol" id="tol"></div>' };
  const tx = vm.createContext({ S: { mode: 'shared', sending: false },
    setTimeout: (f, ms) => { T.push({ f, at: now + ms, live: true }); return T.length; }, clearTimeout: (i) => { if (T[i - 1]) T[i - 1].live = false; },
    toLine: (k) => { calls.push(k); return k === 'shared' ? '<div class="tol" id="tol">會送給 x</div>' : '<div class="tol" id="tol"></div>'; }, carryBlocked: () => [],
    document: { getElementById: (id) => (id === 'tol' ? tol : null), querySelector: () => null } });
  vm.runInContext(ws.slice(a, b) + 'this.refreshSoon = refreshSoon; this.refreshTo = refreshTo;', tx);
  const run = (ms) => { now += ms; for (const t of T) if (t.live && t.at <= now) { t.live = false; t.f(); } };
  for (let i = 0; i < 10; i++) { tx.refreshSoon('shared'); run(100); }
  ok(calls.length === 0, 'reason: tol_runs_while_typing ' + calls.length);
  run(60); ok(calls.length === 1 && tol.outerHTML.includes('會送給'), 'reason: tol_never_after_pause ' + calls.length);
  let sets = 0; const o2 = { _h: '<div class="tol" id="tol">會送給 x</div>' }; Object.defineProperty(o2, 'outerHTML', { get() { return this._h; }, set(v) { sets++; this._h = v; } }); tol = o2;
  tx.refreshTo('shared'); ok(sets === 0, 'reason: tol_replaced_when_same');
  tx.refreshSoon('shared'); tx.S.mode = 'seat_x'; run(200); ok(calls.length === 2, 'reason: tol_after_mode_change ' + calls.length);
}
// aeb5c REVIEW-idle-cpu L1(39ac5):串流收到信件 / 私訊 / 串的事件 ⇒ 清 404 記錄;別的事件不清
{
  const L = ws.split('\n').find((l) => l.includes('T404.clear(); // aeb5c REVIEW-idle-cpu L1')) || '';
  const m = /if \(\/(.+?)\/\.test\(blk\) && typeof T404 !== 'undefined'\) T404\.clear\(\);/.exec(L);
  ok(!!m && ws.indexOf(L) > ws.indexOf('  async function pushLoop'), 'reason: t404_event_not_wired');
  const re = m ? new RegExp(m[1]) : /$^/;
  for (const t of ['message.sent', 'message.read', 'dm.task', 'thread.post', 'talk.sent']) ok(re.test('data: {"type":"' + t + '"}'), 'reason: t404_event_misses ' + t);
  for (const t of ['session.output', 'seat.created', 'guide.changed', 'tree.imported']) ok(!re.test('data: {"type":"' + t + '"}'), 'reason: t404_event_too_wide ' + t);
}
// aeb5c REVIEW-idle-cpu-4a2178deae L1(39ac5):按鍵送出(Cmd/Ctrl+Enter)前,先把還沒算的「會送給 / 送出鈕」算掉,再看 disabled
{
  const L = ws.split('\n').find((l) => l.startsWith('      const go = () => {') && l.includes("querySelector('[data-send]')")) || '';
  const i1 = L.indexOf('refreshTo(S.mode)'), i2 = L.indexOf('b.disabled');
  ok(i1 > 0 && i2 > i1 && L.includes('clearTimeout(TOL.t); TOL.t = 0;'), 'reason: tol_send_key_uses_stale_button');
  ok(ws.includes('TOL.t = setTimeout(() => { TOL.t = 0; if (S.mode === kind) refreshTo(kind); }, TOL_MS);'), 'reason: tol_timer_not_reset');
}
// 長對話(9ad07 12-07,39ac5 RCPT-longthread):對話窗只畫最近 TL_CAP 列,捲到頂再補;往上看時新訊息進來開頭不動
{
  const a = ws.indexOf('  const TL_CAP = 200;'), b = ws.indexOf('  function seatWin(s) {', a);
  ok(a > 0 && b > a, 'reason: tlcap_missing');
  const box = { S: {}, renders: 0, tl: null };
  vm.createContext(box);
  vm.runInContext('const S = this.S; const esc = (x) => String(x); const document = { getElementById: (id) => (id === "tl" ? this.tl : null) }; const render = () => { this.renders++; }; const uiW = (k) => k; const getComputedStyle = (x) => this.getComputedStyle(x); const matchMedia = (q) => (this.mm ? this.mm(q) : { matches: false }); const requestAnimationFrame = (f) => { this.raf.push(f); return 1; }; const performance = { now: () => this.now };\n' + ws.slice(a, b) + '\nthis.tlWheelSmooth = tlWheelSmooth; this.tlWheelKind = tlWheelKind; this.tlWheelWatch = tlWheelWatch; this.tlGlide = tlGlide; this.tlGlideStop = tlGlideStop; this.tlCap = tlCap; this.tlMore = tlMore; this.TL_CAP = TL_CAP; this.tlScrolled = tlScrolled; this.tlEndMark = tlEndMark; this.tlEnd = tlEnd; this.tlWheelUp = tlWheelUp;', box);
  const hs = (n) => Array.from({ length: n }, (_, i) => '<p>' + i + '</p>');
  const shown = (h) => (h.match(/<p>/g) || []).length;
  ok(box.TL_CAP === 200, 'reason: tlcap_200');
  const h1 = box.tlCap('seat:a', hs(1000));
  ok(shown(h1) === 200 && h1.includes('<p>999</p>') && !h1.includes('<p>799</p>') && h1.includes('data-tlmore="seat:a"') && h1.includes('看更早的 200 列(前面還有 800 列)'), 'reason: tlcap_caps_rows ' + shown(h1));
  ok(box.tlCap('seat:b', hs(50)) === hs(50).join(''), 'reason: tlcap_short_untouched');
  // 貼底:新的一則進來,視窗跟著往後
  box.tl = { scrollTop: 900, clientHeight: 100, scrollHeight: 1000 }; box.S.tlFree = false;
  const h2 = box.tlCap('seat:a', hs(1001)); ok(h2.includes('<p>1000</p>') && !h2.includes('<p>800</p>') && shown(h2) === 200, 'reason: tlcap_follow_at_end');
  // 往上看(不貼底):新的進來,開頭那一列不動
  box.tl = { scrollTop: 100, clientHeight: 100, scrollHeight: 1000 }; box.S.tlFree = true;
  const h3 = box.tlCap('seat:a', hs(1003)); ok(h3.includes('<p>801</p>') && h3.includes('<p>1002</p>') && shown(h3) === 202, 'reason: tlcap_pin_when_reading_up ' + shown(h3));
  // 再往前:多補 TL_CAP 列,而且有重畫
  box.tlMore('seat:a'); const h4 = box.tlCap('seat:a', hs(1003));
  ok(box.renders === 1 && h4.includes('<p>601</p>') && !h4.includes('<p>600</p>') && h4.includes('前面還有 601 列'), 'reason: tlmore_adds_cap');
  // 貼底時按「看更早」也要補(按了就照 pin 畫一次)
  box.tl = { scrollTop: 900, clientHeight: 100, scrollHeight: 1000 }; box.S.tlFree = false;
  const h5 = box.tlCap('seat:c', hs(1000)); box.tlMore('seat:c'); const h6 = box.tlCap('seat:c', hs(1000));
  ok(shown(h5) === 200 && shown(h6) === 400 && h6.includes('<p>600</p>') && !h6.includes('<p>599</p>'), 'reason: tlmore_even_at_end ' + shown(h6));
  // aeb5c REVIEW-longthread-b4da5a0ee8 M1:按過「看更早」只管下一次重畫;之後回到底部要縮回 200 列
  const h7 = box.tlCap('seat:c', hs(1001)); ok(shown(h7) === 200 && h7.includes('<p>1000</p>'), 'reason: tlmore_then_bottom_back_to_cap ' + shown(h7));
  // 接線:席窗用它、換窗回到最近 TL_CAP 列、捲到頂自動補、點按鈕會補
  ok(ws.includes("tlCap('seat:' + s.seat_id, rows.map((r) => r.h))"), 'reason: tlcap_wired_seatwin');
  ok(/function setMode\(m\) \{ S\.tlWin = \{\};/.test(ws), 'reason: tlcap_reset_on_switch');
  ok(ws.includes("const tm = x.closest('[data-tlmore]'); if (tm) return tlMore(tm.dataset.tlmore);"), 'reason: tlmore_click_wired');
  // Andy 12-07「往上拉時會一直被拉下來」(5b560):貼底 = 使用者沒往上捲過;往上捲一下就鬆開,捲回最底(2 px 內)或按「回到最新」才再跟
  { const mk = (y, h, n) => { const cls = new Set(); const kids = []; return { scrollTop: y, clientHeight: 100, scrollHeight: h || 1000, childElementCount: n || 10, classList: { toggle: (c, on) => (on ? cls.add(c) : cls.delete(c)), has: (c) => cls.has(c) }, querySelector: () => kids[0] || null, insertAdjacentHTML: (w, html) => kids.push(html), kids }; };
    box.S.tlFree = false; const e1 = mk(900); box.tlScrolled(e1); ok(box.S.tlFree === false, 'reason: tl_free_first_event_only_records');
    e1.scrollTop = 896; box.tlScrolled(e1); ok(box.S.tlFree === true && box.S.tlFreeN === 10 && e1.kids.length === 1 && e1.kids[0].includes('data-tlend="1"') && e1.kids[0].includes('tl_end'), 'reason: tl_free_on_small_scroll_up');
    ok(!e1.classList.has('free'), 'reason: tl_end_hidden_without_new_rows');
    e1.childElementCount = 11; box.tlEndMark(e1); ok(e1.classList.has('free'), 'reason: tl_end_shown_with_new_rows');
    e1.scrollTop = 897; box.tlScrolled(e1); ok(box.S.tlFree === true && box.S.tlFreeN === 10, 'reason: tl_free_kept_scrolling_down_not_end');
    e1.scrollTop = 899; box.tlScrolled(e1); ok(box.S.tlFree === false && !e1.classList.has('free') && e1.kids.length === 1, 'reason: tl_follow_again_at_end');
    box.S.tlFree = false; const e2 = mk(300); box.tlScrolled(e2); ok(box.S.tlFree === false, 'reason: tl_new_node_not_judged'); box.S.tlFree = true;
    const e3 = mk(900); box.tlScrolled(e3); ok(box.S.tlFree === false, 'reason: tl_new_node_at_end_follows'); box.S.tlFree = true;
    let smooth = null; e2.scrollTo = (o) => { smooth = o; }; box.tl = e2; box.matchMedia = undefined; box.tlEnd(); ok(box.S.tlFree === false && smooth && smooth.top === 1e9 && smooth.behavior === 'smooth' && !e2.classList.has('free'), 'reason: tl_end_button_follows ' + JSON.stringify(smooth)); }
  // aeb5c REVIEW-scroll-a66b059e9c L1:對話區在頂端、或滾的是裡面自己能捲的區塊 ⇒ 滾輪往上不鬆開
  { const tlE = { scrollTop: 50, childElementCount: 5, contains: () => true, querySelector: () => ({}), classList: { toggle: () => {} } };
    const inner = { scrollHeight: 300, clientHeight: 100, scrollTop: 20, parentElement: tlE, closest: () => tlE };
    const plain = { scrollHeight: 20, clientHeight: 20, scrollTop: 0, parentElement: tlE, closest: () => tlE };
    box.getComputedStyle = () => ({ overflowY: 'auto' }); box.tl = tlE;
    box.S.tlFree = false; tlE.scrollTop = 0; box.tlWheelUp({ target: plain }); ok(box.S.tlFree === false, 'reason: tl_wheel_at_top_keeps_follow');
    tlE.scrollTop = 50; box.tlWheelUp({ target: inner }); ok(box.S.tlFree === false, 'reason: tl_wheel_inner_scroller_keeps_follow');
    box.tlWheelUp({ target: plain }); ok(box.S.tlFree === true && box.S.tlFreeN === 5, 'reason: tl_wheel_up_lets_go'); box.S.tlFree = false; }
  // 5b560 (c)(Andy「滾輪向上划動時會太快,要絲滑優雅」):滑鼠滾輪一格分很多幀走完;觸控板、減少動態、Ctrl、內層區塊、到邊都照原生
  { box.raf = []; box.now = 1000; box.mm = null;
    const mkT = (y) => { let top = y; const t = { clientHeight: 100, scrollHeight: 2000, childElementCount: 5, contains: () => true, querySelector: () => ({}), classList: { toggle: () => {} } }; Object.defineProperty(t, 'scrollTop', { get: () => top, set: (v) => { top = Math.max(0, Math.min(t.scrollHeight - t.clientHeight, Math.round(v))); } }); return t; };
    const kid = (t) => ({ scrollHeight: 20, clientHeight: 20, scrollTop: 0, parentElement: t, closest: () => t });
    const wev = (t, o) => { const e = Object.assign({ deltaX: 0, deltaY: -100, wheelDeltaY: 120, deltaMode: 0, ctrlKey: false, metaKey: false, defaultPrevented: false, target: kid(t), prevented: 0 }, o); e.preventDefault = () => { e.prevented++; }; return e; };
    const play = (t) => { const ys = [t.scrollTop]; let n = 0; while (box.raf.length && n++ < 200) { const f = box.raf.shift(); box.now += 16; f(box.now); ys.push(t.scrollTop); } return ys; };
    box.getComputedStyle = () => ({ overflowY: 'visible' });
    let t = mkT(500); box.tl = t; let e = wev(t); box.tlWheelSmooth(e); const ys = play(t); const steps = ys.slice(1).map((y, i) => y - ys[i]).filter((d) => d);
    ok(e.prevented === 1 && t.scrollTop === 400 && steps.length >= 8 && Math.max(...steps.map(Math.abs)) <= 30 && steps.every((d) => d < 0), 'reason: sm_notch_glides ' + steps.join(','));
    t = mkT(500); box.tl = t; box.tlWheelSmooth(wev(t)); play(t).length; box.raf = []; box.tlWheelSmooth.on = false;
    t = mkT(500); box.tl = t; box.tlWheelSmooth(wev(t)); box.now += 40; box.tlWheelSmooth(wev(t)); play(t); ok(t.scrollTop === 300 && box.raf.length === 0, 'reason: sm_notches_stack ' + t.scrollTop);
    t = mkT(50); box.tl = t; box.tlWheelSmooth(wev(t)); play(t); ok(t.scrollTop === 0, 'reason: sm_clamped_at_top ' + t.scrollTop);
    t = mkT(500); box.tl = t; box.tlWheelSmooth(wev(t, { deltaY: 3, deltaMode: 1, wheelDeltaY: -120 })); play(t); ok(t.scrollTop === 620, 'reason: sm_line_mode_down ' + t.scrollTop);
    const native = (name, t, o) => { box.tl = t; const e = wev(t, o); box.tlWheelSmooth(e); ok(e.prevented === 0 && box.raf.length === 0 && t.scrollTop === t.y0, 'reason: ' + name); box.raf = []; box.tlWheelSmooth.on = false; };
    const T = (y) => { const t = mkT(y); t.y0 = y; return t; };
    native('sm_trackpad_native', T(500), { deltaY: -2.6764, wheelDeltaY: 8 });
    native('sm_trackpad_120_native', T(500), { deltaY: -40.19, wheelDeltaY: 120 });
    native('sm_ctrl_native', T(500), { ctrlKey: true });
    native('sm_sideways_native', T(500), { deltaX: -200 });
    native('sm_at_top_native', T(0), {});
    { const t = T(500); t.contains = () => false; native('sm_outside_native', t, { target: { closest: () => null } }); }
    { const t = T(500); const inner = { scrollHeight: 300, clientHeight: 100, scrollTop: 20, parentElement: t, closest: () => t }; box.getComputedStyle = () => ({ overflowY: 'auto' }); native('sm_inner_native', t, { target: inner });
      const t2 = mkT(500); box.tl = t2; const e2 = wev(t2, { target: { scrollHeight: 300, clientHeight: 100, scrollTop: 0, parentElement: t2, closest: () => t2 } }); box.tlWheelSmooth(e2); play(t2); ok(e2.prevented === 1 && t2.scrollTop === 400, 'reason: sm_inner_at_edge_glides ' + t2.scrollTop);
      const t3 = mkT(500); box.tl = t3; const e3 = wev(t3, { deltaY: 100, wheelDeltaY: -120, target: { scrollHeight: 300, clientHeight: 100, scrollTop: 200, parentElement: t3, closest: () => t3 } }); box.tlWheelSmooth(e3); play(t3); ok(e3.prevented === 1 && t3.scrollTop === 600, 'reason: sm_inner_at_bottom_glides_down ' + t3.scrollTop);
      box.getComputedStyle = () => ({ overflowY: 'visible' }); }
    box.mm = () => ({ matches: true }); native('sm_still_native', T(500), {}); box.mm = null;
    t = mkT(500); box.tl = t; box.tlWheelSmooth(wev(t)); box.tlGlideStop(); play(t); ok(t.scrollTop === 500, 'reason: sm_stop_cancels ' + t.scrollTop);
    t = mkT(500); box.tl = t; box.tlWheelSmooth(wev(t)); t.scrollTo = () => {}; box.tlEnd(); play(t); ok(t.scrollTop === 500 && box.S.tlFree === false, 'reason: sm_end_button_cancels ' + t.scrollTop); }
  ok(ws.includes("if (t && !t._tlw && t.addEventListener) { t._tlw = 1; t.addEventListener('wheel', tlWheelWatch, { passive: true }); }"), 'reason: sm_wired_on_tl_only');
  // 5b560 (c2) / aeb5c REVIEW-scroll-c-190d77ca55 L1:平常只掛不攔的;判到滑鼠才掛會攔的,看到觸控板型就拆
  { const L = []; const t = { addEventListener: (ty, fn, o) => L.push(['+', fn.name, o && o.passive]), removeEventListener: (ty, fn, o) => L.push(['-', fn.name, o && o.passive]) };
    const ev = (o) => Object.assign({ currentTarget: t, deltaX: 0, deltaY: -100, wheelDeltaY: 120, deltaMode: 0 }, o);
    box.tlWheelWatch(ev({ deltaY: -2.68, wheelDeltaY: 8 })); ok(L.length === 0, 'reason: sm_watch_pad_no_arm ' + JSON.stringify(L));
    box.tlWheelWatch(ev({})); ok(L.length === 1 && L[0][0] === '+' && L[0][1] === 'tlWheelSmooth' && L[0][2] === false && t._tla === 1, 'reason: sm_watch_arms_on_mouse ' + JSON.stringify(L));
    box.tlWheelWatch(ev({})); ok(L.length === 1, 'reason: sm_watch_arms_once ' + JSON.stringify(L));
    box.tlWheelSmooth.on = true; box.tlWheelWatch(ev({ deltaY: -40.19, wheelDeltaY: 120 }));
    ok(L.length === 2 && L[1][0] === '-' && L[1][1] === 'tlWheelSmooth' && L[1][2] === false && !t._tla && box.tlWheelSmooth.on === false, 'reason: sm_watch_disarms_on_pad ' + JSON.stringify(L));
    box.tlWheelWatch(ev({ deltaMode: 1, deltaY: -3, wheelDeltaY: undefined })); ok(L.length === 3 && L[2][0] === '+', 'reason: sm_watch_line_mode_arms ' + JSON.stringify(L)); }
  { const K = (o) => box.tlWheelKind(Object.assign({ deltaX: 0, deltaY: -100, wheelDeltaY: 120, deltaMode: 0 }, o));
    ok(K({}) === 'mouse' && K({ deltaY: -2.68, wheelDeltaY: 8 }) === 'pad' && K({ deltaY: -40.19, wheelDeltaY: 120 }) === 'pad', 'reason: sm_kind_basic');
    ok(K({ deltaY: -50, wheelDeltaY: 100 }) === '', 'reason: sm_kind_wd_not_120_native ' + K({ deltaY: -50, wheelDeltaY: 100 }));
    ok(K({ deltaMode: 1, deltaY: -3, wheelDeltaY: undefined }) === 'mouse', 'reason: sm_kind_line_without_wd');
    ok(K({ deltaMode: 2, deltaY: -1, wheelDeltaY: 0 }) === '' && K({ ctrlKey: true }) === '' && K({ deltaX: -300 }) === '', 'reason: sm_kind_native_cases'); }
  // aeb5c L2:連滾兩格只有一條 rAF 鏈(兩條會跑兩倍快)
  { box.raf = []; box.now = 1000; box.tlWheelSmooth.on = false; let top = 500; const t = { clientHeight: 100, scrollHeight: 2000, contains: () => true, get scrollTop() { return top; }, set scrollTop(v) { top = Math.max(0, Math.min(1900, Math.round(v))); } };
    box.tl = t; box.getComputedStyle = () => ({ overflowY: 'visible' }); const e = () => ({ deltaX: 0, deltaY: -100, wheelDeltaY: 120, deltaMode: 0, target: { parentElement: t, closest: () => t, scrollHeight: 1, clientHeight: 1 }, preventDefault() {} });
    box.tlWheelSmooth(e()); box.tlWheelSmooth(e()); ok(box.raf.length === 1, 'reason: sm_one_frame_chain ' + box.raf.length); box.raf = []; box.tlWheelSmooth.on = false; }
  ok(ws.includes('S.tlFreeN = 0; tlGlideStop(); S.mode = m;'), 'reason: sm_stop_on_switch');
  ok(!/function tl(WheelSmooth|Glide)[\s\S]{0,1600}?set(Interval|Timeout)\(/.test(ws.slice(ws.indexOf('function tlWheelSmooth'), ws.indexOf('function tlEndMark'))), 'reason: sm_no_timer');
  ok(ws.includes("return t ? { top: t.scrollTop, atEnd: !S.tlFree } : null; })();"), 'reason: tl_redraw_follow_by_intent');
  ok(ws.includes("    const atEnd = !old || !S.tlFree;") && !/scrollHeight - 30/.test(ws), 'reason: tlcap_follow_by_intent');
  { const j = ws.indexOf("t.scrollTop = !keepScroll || keepScroll.atEnd ? 1e9 : keepScroll.top; }"), i = ws.lastIndexOf('\n', j) + 1, line = ws.slice(i, ws.indexOf('\n', j));
    const run = (tlKept, keepScroll) => { const log = []; const t = { set scrollTop(v) { log.push('scroll:' + v); }, get scrollTop() { return 0; } }; new Function('t', 'tlKept', 'keepScroll', 'tlEndMark', line)(t, tlKept, keepScroll, () => log.push('mark')); return log.join(','); };
    ok(j > 0 && run(false, { top: 5, atEnd: false }) === 'mark,scroll:5' && run(true, { top: 5, atEnd: true }) === 'mark,scroll:1000000000' && run(false, null) === 'mark,scroll:1000000000', 'reason: tl_mark_then_scroll ' + run(false, { top: 5, atEnd: false }));
    ok(run(true, { top: 5, atEnd: false }) === 'mark', 'reason: tl_kept_no_scroll_write ' + run(true, { top: 5, atEnd: false })); }
  // aeb5c L2:已經鬆開時再往上捲 / 再滾,不重記列數(不然「回到最新」在有新列後又藏起來)
  { const cls = new Set(); const t = { scrollTop: 500, clientHeight: 100, scrollHeight: 1000, childElementCount: 12, contains: () => true, querySelector: () => ({}), classList: { toggle: (c, on) => (on ? cls.add(c) : cls.delete(c)) } };
    box.tl = t; box.S.tlFree = true; box.S.tlFreeN = 10; box.tlScrolled(t); t.scrollTop = 400; box.tlScrolled(t);
    ok(box.S.tlFreeN === 10 && cls.has('free'), 'reason: tl_free_scroll_up_again_keeps_count ' + box.S.tlFreeN);
    box.getComputedStyle = () => ({ overflowY: 'visible' }); box.tlWheelUp({ target: { scrollHeight: 20, clientHeight: 20, scrollTop: 0, parentElement: t, closest: () => t } });
    ok(box.S.tlFreeN === 10, 'reason: tl_free_wheel_again_keeps_count ' + box.S.tlFreeN); box.S.tlFree = false; box.S.tlFreeN = 0; }
  // aeb5c L3:減少動態 ⇒ 「回到最新」直接跳到底、鈕不做淡入淡出
  { let o = null; const t = { scrollTo: (x) => { o = x; }, querySelector: () => ({}), classList: { toggle: () => {} }, childElementCount: 3 }; box.tl = t; box.mm = () => ({ matches: true }); box.tlEnd(); box.mm = null;
    ok(o && o.top === 1e9 && o.behavior === 'auto', 'reason: tl_end_reduced_motion_jumps ' + JSON.stringify(o)); }
  ok(fs.readFileSync(path.join(__dirname, '..', 'dist', 'ws.css'), 'utf8').includes('@media (prefers-reduced-motion:reduce){.tl>.tlend{transition:none}}'), 'reason: tl_end_css_reduced_motion');
  ok(ws.includes("if (t) { tlEndMark(t); if (!tlKept || !keepScroll || keepScroll.atEnd) t.scrollTop = !keepScroll || keepScroll.atEnd ? 1e9 : keepScroll.top; }"), 'reason: tl_end_mark_before_scroll');
  ok(ws.includes("const fkT = (() => { const t = fkMode === S.mode ? document.getElementById('tl') : null; return t && el.contains(t) ? { x: t, k: fkKey(t) } : null; })(); fkMode = S.mode;"), 'reason: tl_node_kept_same_window');
  ok(ws.includes("  el.addEventListener('wheel', (e) => { if (e.deltaY < 0) tlWheelUp(e); }, { capture: true, passive: true });") && ws.includes("if (t && t.id === 'tl') tlScrolled(t);"), 'reason: tl_free_listeners');
  ok(/function setMode\(m\) \{ S\.tlWin = \{\}; S\.tlFree = false; S\.tlFreeN = 0;/.test(ws), 'reason: tl_free_reset_on_switch');
  ok(ws.includes("    if (x.closest('[data-tlend]')) return tlEnd();"), 'reason: tl_end_button_wired');
  { const css = fs.readFileSync(path.join(__dirname, '..', 'dist', 'ws.css'), 'utf8'); ok(css.includes('.tl.free>.tlend{visibility:visible;opacity:1;pointer-events:auto}') && /\.tl>\.tlend\{display:inline-flex;visibility:hidden;/.test(css), 'reason: tl_end_css_no_height_change'); }
  { const u = ws.indexOf('  const UI_W = {'), v = ws.indexOf('\n  };\n', u) + 5, bw = {}; vm.createContext(bw); vm.runInContext(ws.slice(u, v) + 'this.W = UI_W;', bw); ok(['zh-TW', 'en', 'ja', 'ko'].every((l) => bw.W[l].tl_end && bw.W[l].tl_end.endsWith('↓')), 'reason: tl_end_four_langs'); }
  ok(/el\.addEventListener\('scroll', \(e\) => \{ const t = e\.target; if \(t && t\.id === 'tl'\) tlScrolled\(t\); if \(!t \|\| t\.id !== 'tl' \|\| t\.scrollTop > 40/.test(ws) && ws.includes("tlMore(b.dataset.tlmore); }); }, { capture: true, passive: true });"), 'reason: tlmore_on_scroll_top');
  // B:重畫後貼底不先讀 scrollHeight
  ok(ws.includes('t.scrollTop = !keepScroll || keepScroll.atEnd ? 1e9 : keepScroll.top; }'), 'reason: tl_no_scrollheight_read');
}
// 長對話 C:同一個時間不重算格式
{
  const a = ws.indexOf('  const TP_MEMO = new Map();'), b = ws.indexOf('  function tpartsRaw(ms) {', a);
  const e = ws.indexOf('\n  }\n', b) + 4;
  ok(a > 0 && b > a, 'reason: tparts_memo_missing');
  const box = { n: 0 }; vm.createContext(box);
  vm.runInContext('const TP = { formatToParts: (d) => { this.n++; return [["year", "2026"], ["month", "12"], ["day", "07"], ["hour", "24"], ["minute", "05"], ["second", "09"]].map(([type, value]) => ({ type, value })); } };\n' + ws.slice(a, e) + '\nthis.tparts = tparts; this.memo = TP_MEMO;', box);
  const x = box.tparts(1765000000000), y = box.tparts(1765000000000);
  ok(x === y && box.n === 1 && x.h === '00' && x.s === '09' && box.tparts(NaN) === null && box.tparts(1765000000001) !== x && box.n === 2, 'reason: tparts_memo ' + box.n);
  // aeb5c L1:每列都拿 Date.now() 來比,每毫秒一個新鍵 ⇒ 記的筆數要有上限
  for (let i = 0; i < 12000; i++) box.tparts(1765000000000 + 1000 * i);
  ok(box.memo.size <= 5001, 'reason: tparts_memo_bounded ' + box.memo.size);
}
Promise.all([fpcChecks, ptChecks, rgChecks, hsChecks, ...lateChecks, relogChecks, lcChecks, aqChecks, hkChecks, ftChecks, shortcutChecks]).then(() => console.log('ws-static: ' + n + ' 項全部通過'), die);
