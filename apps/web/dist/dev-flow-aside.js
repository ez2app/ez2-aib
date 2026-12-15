// AI 開發流程:一次測試「這一條不算」(dev-flow.html 的完成單、測的 AI 那一格;FLOW 2.1.5 做法 打錯的測試指令由人放行 r3 §5;
// 規定 R2、R15、R16、R22、R23、R25)。
// 規矩:
//   1. 只有一個寫:POST /api/v1/act 的 dev_flow_run_put_aside {item, run, why},一次一條;沒有「全部不算」,也沒有收回
//      (要再算,叫 AI 再跑一次)。哪一條能按由 AIB 判斷,這裡只在紅的、沒聽到結果的後面放鈕。
//   2. 不算不是通過:原本的紅照樣列著,旁邊寫「你說不算」和原因。
//   3. 一定要寫為什麼;按之前先看得到那一句說明。打到一半的字重畫後還在。連不上之後再按,送同一把鑰匙。
//   4. 超過 3 條收成一列,點開一條一條按。
//   5. 不讀、不輪詢、不計時:要畫的都是叫它的那一頁讀到的,做完請那一頁重讀。指令和原因是別人的字:一律 textContent。
//   6. 字四語,同 docs/i18n/GLOSSARY-aib2.json 的 ui.devflow.aside.*;畫面不出現內部名字。
'use strict';
(() => {
  const KEY = 'aib.page_credential'; // 同 dev-flow.js:配對交換頁存在這個分頁的 sessionStorage
  const ACT = 'dev_flow_run_put_aside';
  const SHOWN = 3, WHY_MAX = 300;
  const W_ALL = {
    'zh-TW': { btn: '這一條不算', note: '不算不是通過；同一條再跑一次還是會算。指令打錯、再跑也不會綠才用。', why: '為什麼不算', ok: '確定不算', cancel: '先不要', said: '你說不算:{why}', need: '請先寫為什麼不算。', many: '有 {n} 條沒過，可以一條一條看', r_red: '紅', r_unheard: '沒聽到結果', old: '這裡有一條沒有記是哪一次跑的，所以不能按。請 AI 再跑一次，重交完成單。', old_cell: '這裡有一條沒有記是哪一次跑的，所以不能按。請 AI 再跑一次，再回報。', done: '記下來了。AI 再送一次審查或回報就會照這個算。', e_again: '這一條後來又跑過，要看新的那次。請 AI 重交完成單。', e_again_cell: '這一條後來又跑過，要看新的那次。', e_short: '只有紅的、沒聽到結果的才能說不算。', e_missing: '這一次現在已經不算在這個任務裡。', e_read: 'AIB 現在讀不到它跑過什麼，沒有記。請等一下再按。', e_over: '這個任務已經做完或先不做，不能再改。', e_net: '連不上 AIB，不確定有沒有記到。再按一次就好，不會記兩次。', e_act: '沒有記成，請再按一次。' },
    'en': { btn: 'Do not count this one', note: 'Not counted does not mean passed; run again, the same command counts again. Use it only where the command itself was mistyped and can never turn green.', why: 'Why it is not counted', ok: 'Do not count it', cancel: 'Not now', said: 'You said not to count it: {why}', need: 'Write why it is not counted first.', many: '{n} did not pass; look at them one by one', r_red: 'red', r_unheard: 'result not heard', old: 'One here does not say which run it was, so it cannot be set aside. Have the AI run it again and hand the work in again.', old_cell: 'One here does not say which run it was, so it cannot be set aside. Have the AI run it again and report again.', done: 'Noted. It counts this way once the AI sends its review or report again.', e_again: 'This command ran again since; the newer run counts. Have the AI hand the work in again.', e_again_cell: 'This command ran again since; the newer run counts.', e_short: 'Only one that is red, or whose result was not heard, can be left uncounted.', e_missing: 'This run is no longer counted for this task.', e_read: 'AIB cannot read what it ran now; nothing was noted. Try again in a moment.', e_over: 'This task is done or put off, so it cannot be changed.', e_net: 'AIB could not be reached, so it is not certain this was noted. Press again; it is not noted twice.', e_act: 'It was not noted. Press again.' },
    'ja': { btn: 'この 1 件は数えない', note: '数えないのは合格ではありません。同じコマンドをもう一度実行すると、また数えます。コマンドの打ち間違いで、何度実行しても緑にならないときだけ使ってください。', why: '数えない理由', ok: '数えない', cancel: 'やめる', said: '数えないとしました:{why}', need: '先に理由を書いてください。', many: '{n} 件が通っていません。1 件ずつ確認できます', r_red: '赤', r_unheard: '結果を確認できず', old: 'どの実行か記録のないものがあり、指定できません。AI にもう一度実行させ、完了票を出し直させてください。', old_cell: 'どの実行か記録のないものがあり、指定できません。AI にもう一度実行させ、報告し直させてください。', done: '記録しました。AI がレビューや報告をもう一度送ると、これで判定します。', e_again: 'このコマンドはその後また実行されました。新しい実行を見ます。AI に完了票を出し直させてください。', e_again_cell: 'このコマンドはその後また実行されました。新しい実行を見ます。', e_short: '赤のもの、結果を確認できなかったものだけを指定できます。', e_missing: 'この実行は、もうこのタスクでは数えていません。', e_read: 'AIB は今、実行の記録を読めません。何も記録していません。少し待ってからもう一度押してください。', e_over: 'このタスクは完了か保留のため、変更できません。', e_net: 'AIB に接続できず、記録できたか分かりません。もう一度押してください。二重には記録しません。', e_act: '記録できませんでした。もう一度押してください。' },
    'ko': { btn: '이번 실행은 세지 않기', note: '세지 않는 것은 통과가 아닙니다. 같은 명령을 다시 실행하면 다시 셉니다. 명령을 잘못 입력해 몇 번을 실행해도 초록이 되지 않을 때만 쓰세요.', why: '세지 않는 이유', ok: '세지 않기', cancel: '취소', said: '세지 않는다고 하셨습니다: {why}', need: '먼저 이유를 적어 주세요.', many: '{n}개가 통과하지 못했습니다. 하나씩 볼 수 있습니다', r_red: '빨강', r_unheard: '결과를 듣지 못함', old: '어느 실행인지 기록이 없는 항목이 있어 지정할 수 없습니다. AI에게 다시 실행하고 완료표를 다시 내게 하세요.', old_cell: '어느 실행인지 기록이 없는 항목이 있어 지정할 수 없습니다. AI에게 다시 실행하고 다시 보고하게 하세요.', done: '기록했습니다. AI가 검토나 보고를 다시 보내면 이대로 셉니다.', e_again: '이 명령은 그 뒤에 다시 실행되었습니다. 새 실행을 봅니다. AI에게 완료표를 다시 내게 하세요.', e_again_cell: '이 명령은 그 뒤에 다시 실행되었습니다. 새 실행을 봅니다.', e_short: '빨강이거나 결과를 듣지 못한 것만 지정할 수 있습니다.', e_missing: '이 실행은 이제 이 작업에서 세지 않습니다.', e_read: 'AIB가 지금 실행 기록을 읽지 못해 아무것도 기록하지 않았습니다. 잠시 뒤 다시 누르세요.', e_over: '이 작업은 끝났거나 보류되어 바꿀 수 없습니다.', e_net: 'AIB에 연결할 수 없어 기록되었는지 확실하지 않습니다. 다시 누르세요. 두 번 기록되지 않습니다.', e_act: '기록하지 못했습니다. 다시 누르세요.' },
  };
  const lang = (() => { try { const v = localStorage.getItem('aib.ws.lang'); if (/^(zh-TW|en|ja|ko)$/.test(v)) return v; } catch (e) { /* 讀不到就看瀏覽器 */ } const l = String((navigator.languages && navigator.languages[0]) || navigator.language || '').toLowerCase(); return /^zh/.test(l) ? 'zh-TW' : /^ja/.test(l) ? 'ja' : /^ko/.test(l) ? 'ko' : /^en/.test(l) ? 'en' : 'zh-TW'; })();
  const W = W_ALL[lang];
  const own = (o, k) => Object.prototype.hasOwnProperty.call(o, k);
  const arr = (v) => (Array.isArray(v) ? v.filter((x) => x && typeof x === 'object') : []);
  const fill = (t, o) => String(t).replace(/\{(\w+)\}/g, (m, k) => (k in o ? String(o[k]) : m));
  const newKey = () => {
    if (crypto.randomUUID) return crypto.randomUUID();
    const b = new Uint8Array(16); crypto.getRandomValues(b);
    return Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');
  };
  function el(tag, cls, text) { const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e; }
  function btn(text, fn, cls) { const b = el('button', 'k' + (cls ? ' ' + cls : ''), text); b.type = 'button'; b.addEventListener('click', fn); return b; }
  async function act(body) {
    let t = '';
    try { t = sessionStorage.getItem(KEY) || ''; } catch (e) { t = ''; }
    if (!t) return { ok: false, status: 401, code: 'no_credential' };
    const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
    const headers = tabH({ Accept: 'application/json', 'Content-Type': 'application/json', Authorization: 'Bearer ' + t });
    let r;
    try { r = await fetch('/api/v1/act', { method: 'POST', headers, cache: 'no-store', credentials: 'omit', body: JSON.stringify(body) }); } catch (e) { return { ok: false, status: 0, code: 'offline' }; }
    let j = null;
    try { j = await r.json(); } catch (e) { j = null; }
    return { ok: r.ok, status: r.status, code: j && typeof j.code === 'string' ? j.code : '' };
  }
  const WHY = { run_again_since: 'e_again', run_not_short: 'e_short', run_missing: 'e_missing', cannot_check: 'e_read', item_done: 'e_over', item_deferred: 'e_over' };
  // 每一條打到哪、哪一把鑰匙、說了什麼:頁面重畫之後還在
  const ST = {}, OPEN = {};
  const stateOf = (id) => ST[id] || (ST[id] = { open: false, why: '', key: '', sent: '', busy: false, msg: '' });
  async function send(item, run, s, draw, after, cell) {
    const why = s.why.trim();
    if (s.busy) return;
    if (!why) { s.msg = W.need; draw(); return; }
    if (s.sent !== why) { s.sent = why; s.key = newKey(); }
    s.busy = true; s.msg = ''; draw();
    const r = await act({ type: ACT, item, run, why, idem_key: s.key });
    s.busy = false;
    if (r.code === 'offline') s.msg = W.e_net; // 不確定做了沒:留著同一把鑰匙
    else {
      s.sent = '';
      if (r.ok || r.code === 'run_set_aside') { s.open = false; s.msg = W.done; } else s.msg = r.code === 'run_again_since' && cell ? W.e_again_cell : own(WHY, r.code) ? W[WHY[r.code]] : W.e_act;
    }
    draw();
    if (r.code !== 'offline') after();
  }
  const bad = (r) => r.result === 'red' || r.result === 'unheard';
  // 一條:按過的寫原因;還沒按的一顆鈕,點開才問為什麼
  function oneBox(item, r, said, after, cell) {
    const box = el('div', 'dfaside'), s = stateOf(item + ' ' + r.run);
    function draw() {
      box.textContent = '';
      box.appendChild(el('p', 'dfbody', String(r.command || '') + ' · ' + W['r_' + r.result]));
      if (said) { box.appendChild(el('p', 'dfat', fill(W.said, { why: String(said.why || '') }))); return; }
      if (!s.open) {
        const b = btn(W.btn, () => { s.open = true; s.msg = ''; draw(); });
        b.disabled = s.busy;
        box.appendChild(b);
      } else {
        const l = el('label', 'dfcnf'), x = el('textarea', 'dfin'), bs = el('div', 'dfbtns');
        box.appendChild(el('p', 'dfat', W.note));
        l.appendChild(el('span', 'dfat', W.why)); x.rows = 2; x.maxLength = WHY_MAX; x.value = s.why;
        x.addEventListener('input', () => { s.why = x.value; });
        l.appendChild(x); box.appendChild(l);
        const ok = btn(W.ok, () => send(item, r.run, s, draw, after, cell), 'g'), no = btn(W.cancel, () => { s.open = false; s.msg = ''; draw(); });
        ok.disabled = no.disabled = x.disabled = s.busy;
        bs.appendChild(ok); bs.appendChild(no); box.appendChild(bs);
      }
      if (s.msg) box.appendChild(el('p', 'dfat', s.msg));
    }
    draw();
    return box;
  }
  // 那張單或那一格裡,每條指令最後一次跑的、紅的或沒聽到結果的:一條一塊。都好好的就不畫
  //   runs 是 AIB 給的順序(最後一次在後面);同一條 = same 一樣,沒有 same 就看字
  //   cell:在測的 AI 那一格(再回報一次);不是就是完成單(重交)
  function lines(item, runs, asides, after, cell) {
    const all = arr(runs), same = (a, b) => (a.same || b.same ? a.same === b.same : a.command === b.command);
    const last = all.filter((r, i) => !all.slice(i + 1).some((x) => same(x, r))).filter(bad);
    if (!last.length) return null;
    const box = el('div', 'dfasides'), can = last.filter((r) => typeof r.run === 'string' && r.run);
    const saidOf = (r) => arr(asides).find((a) => a.run === r.run);
    const put = (at) => { for (const r of can) at.appendChild(oneBox(item, r, saidOf(r), after, cell)); };
    if (can.length <= SHOWN) put(box);
    else {
      const d = el('details'), id = item;
      d.open = !!OPEN[id];
      d.addEventListener('toggle', () => { OPEN[id] = d.open; });
      d.appendChild(el('summary', 'dfat', fill(W.many, { n: can.length })));
      put(d); box.appendChild(d);
    }
    if (can.length < last.length) box.appendChild(el('p', 'dfat', cell ? W.old_cell : W.old)); // 沒有記是哪一次的:舊的單子
    return box;
  }
  window.dfAside = { lines };
})();
