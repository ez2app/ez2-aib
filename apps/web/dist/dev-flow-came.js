// AI 開發流程:自己的格子做得怎麼樣(FLOW 2.4.6 做法 r9 §6;規定 R15、R16、R22、R23、R24)。
// 規矩:
//   1. 五種結果由 AIB 給(GET …/projects/{id}/tree 每個任務的 own、…/items/{id}/card 每一格的 came),這裡只換成字和點,不自己判斷過沒過。
//   2. 這一支不讀、不送、不計時:dev-flow.js 讀到樹就叫 put。別支在畫面上放 data-came(短的一句)或 data-came-box(一格一行)和項目 id,由這裡填。
//   3. 「AI 說做好了」「沒跑」「沒過」「要重測」都不畫成綠的點,也都有字:不靠顏色分。
//   4. AI 說的話、你寫的原因、格子和任務的名字一律 textContent。
//   5. 字四語,四語同 docs/i18n/GLOSSARY-aib2.json 的 ui.devflow.came.*。
'use strict';
(() => {
  const W_ALL = {
    'zh-TW': { receipt: 'AIB 讀過收據:{os}，過 {p} 條，跳過 {s} 條', knives: '故意弄壞 {k} 次，都抓到', said: 'AI 說做好了，沒有收據', heard: 'AI 說做好了，AIB 也聽到它的測試是綠的；沒有核它測的是不是交出來的這一版', heard_knives: 'AI 說做好了，AIB 也聽到測試和「故意弄壞的檢查」是綠的；沒有核它測的是不是交出來的這一版', failed: '測過，沒過', go_on: '你決定先往下走:{why}', which: '不知道是哪一次交的', not_run: '沒跑:{why}', old_changed: '程式改過了，要重測', old_same: '又交了一次，要重測', old_kept: '這是上一版程式的結果', words: 'AI 說:{said}', n_not_run: '{n} 格沒跑:{names}', n_failed: '{n} 格沒過:{names}', n_old: '{n} 格是上一版的結果:{names}', n_said: '{n} 格只有 AI 說的', n_heard: '{n} 格 AIB 聽到測試是綠的，沒有收據', sep: '、', head: '自己的格子:不是都有收據，先看這幾格', bad: '讀不到自己的格子做得怎麼樣，先不要當成都過了。', nameless: '自訂格子', none_yet: '還沒有結果', none_then: '這一項完成時沒有這一格的結果（格子可能是後來才加的）', reading: '還在讀，先不要當成都過了。' },
    'en': { receipt: 'AIB read the receipt: {os}, {p} passed, {s} skipped', knives: 'broken on purpose {k} times, all caught', said: 'The AI says it is done; no receipt', heard: 'The AI says it is done, and AIB heard its tests green; whether they ran on the version handed in is not checked', heard_knives: 'The AI says it is done, and AIB heard its tests and the break-on-purpose check green; whether they ran on the version handed in is not checked', failed: 'Tested, and it did not pass', go_on: 'You let it go on: {why}', which: 'not known which hand-in', not_run: 'Not run: {why}', old_changed: 'The code changed; to be tested again', old_same: 'Handed in again; to be tested again', old_kept: 'The result of the code before', words: 'The AI said: {said}', n_not_run: '{n} not run: {names}', n_failed: '{n} did not pass: {names}', n_old: '{n} from the code before: {names}', n_said: '{n} on the AI\'s word only', n_heard: '{n} with tests AIB heard green, no receipt', sep: ', ', head: 'Your own cells: not all have a receipt; look at these first', bad: 'How your own cells went could not be read; do not take them as passed.', nameless: 'Own cell', none_yet: 'No result yet', none_then: 'No result when this was completed (the cell may have been added later)', reading: 'Still reading; do not take them as passed yet.' },
    'ja': { receipt: 'AIB がレシートを確認:{os}、合格 {p} 件、スキップ {s} 件', knives: 'わざと壊した {k} 回をすべて検出', said: 'AI は完了と言っています。レシートなし', heard: 'AI は完了と言い、AIB もテストの緑を確認しました。提出された版で実行したかは未確認です', heard_knives: 'AI は完了と言い、AIB もテストと「わざと壊すチェック」の緑を確認しました。提出された版で実行したかは未確認です', failed: 'テストして不合格', go_on: '先に進むと決めました:{why}', which: 'どの提出分かは不明', not_run: '未実行:{why}', old_changed: 'コードが変わったので再テスト', old_same: 'もう一度提出されたので再テスト', old_kept: '前の版のコードの結果です', words: 'AI の言葉:{said}', n_not_run: '未実行 {n} マス:{names}', n_failed: '不合格 {n} マス:{names}', n_old: '前の版の結果 {n} マス:{names}', n_said: 'AI の言葉だけ {n} マス', n_heard: 'AIB が緑を確認したマス {n} 個、レシートなし', sep: '、', head: '自分のマス:レシートのないものがあります。先に見てください', bad: '自分のマスの結果が読めません。合格とみなさないでください。', nameless: '自分のマス', none_yet: 'まだ結果がありません', none_then: '完了した時点でこのマスの結果はありません（マスは後から追加された可能性があります）', reading: '読み込み中です。まだ合格とは思わないでください。' },
    'ko': { receipt: 'AIB가 영수증을 읽음: {os}, 통과 {p}개, 건너뜀 {s}개', knives: '일부러 망가뜨린 {k}번을 모두 잡음', said: 'AI가 끝났다고 함, 영수증 없음', heard: 'AI가 끝났다고 했고 AIB도 테스트가 초록인 것을 들음. 제출한 버전으로 실행했는지는 확인하지 않음', heard_knives: 'AI가 끝났다고 했고 AIB도 테스트와 "일부러 망가뜨리는 검사"가 초록인 것을 들음. 제출한 버전으로 실행했는지는 확인하지 않음', failed: '테스트했고 통과하지 못함', go_on: '먼저 진행하기로 함: {why}', which: '어느 제출분인지 모름', not_run: '실행 안 함: {why}', old_changed: '코드가 바뀌어 다시 테스트해야 함', old_same: '다시 제출되어 다시 테스트해야 함', old_kept: '이전 판 코드의 결과', words: 'AI의 말: {said}', n_not_run: '실행 안 한 칸 {n}개: {names}', n_failed: '통과 못 한 칸 {n}개: {names}', n_old: '이전 판 결과 {n}칸: {names}', n_said: 'AI의 말뿐인 칸 {n}개', n_heard: 'AIB가 초록을 들은 칸 {n}개, 영수증 없음', sep: ', ', head: '직접 만든 칸: 영수증이 없는 칸이 있으니 먼저 보세요', bad: '직접 만든 칸의 결과를 읽지 못했습니다. 통과로 여기지 마세요.', nameless: '직접 만든 칸', none_yet: '아직 결과 없음', none_then: '완료할 때 이 칸의 결과가 없었음(칸이 나중에 추가되었을 수 있음)', reading: '아직 읽는 중입니다. 통과한 것으로 보지 마세요.' },
  };
  const lang = (() => { try { const v = localStorage.getItem('aib.ws.lang'); if (/^(zh-TW|en|ja|ko)$/.test(v)) return v; } catch (e) { /* 讀不到就看瀏覽器 */ } const l = String((navigator.languages && navigator.languages[0]) || navigator.language || ''); return /^ja/i.test(l) ? 'ja' : /^ko/i.test(l) ? 'ko' : /^zh/i.test(l) ? 'zh-TW' : 'en'; })();
  const W = W_ALL[lang];
  const fill = (t, o) => String(t).replace(/\{(\w+)\}/g, (m, k) => (k in o ? String(o[k]) : m));
  const arr = (v) => (Array.isArray(v) ? v.filter((x) => x && typeof x === 'object') : []);
  const obj = (v) => (v && typeof v === 'object' && !Array.isArray(v) ? v : {});
  const num = (v) => Number(v) || 0;
  const own = (o, k) => Object.prototype.hasOwnProperty.call(o, k);
  function el(tag, cls, text) { const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e; }
  const OS = { mac: 'Mac', macos: 'Mac', windows: 'Windows', linux: 'Linux' };
  // 點:只有 AIB 讀過收據的是綠的實心;不認得的(較新的 AIB)當沒有收據,不當過
  const DOT = { receipt: 'done', said: 'said', failed: 'failed', not_run: 'notrun', old_done: 'said', none: 'idle' }; // none:AIB 沒給結果的格(樹的 own_none),不是一種結果
  const dot = (c) => (own(DOT, String(obj(c).result)) ? DOT[c.result] : 'said');
  const nameOf = (c) => String(c.name || '') || W.nameless;

  // 一格的字,一句一個;第一句是結果
  function words(c) {
    const r = obj(obj(c).receipt), why = String(obj(c).why || ''), out = [];
    if (c.result === 'receipt') {
      out.push(fill(W.receipt, { os: own(OS, String(r.os)) ? OS[r.os] : String(r.os || ''), p: num(r.passed), s: num(r.skipped) }));
      if (num(r.knives)) out.push(fill(W.knives, { k: num(r.knives) }));
    } else if (c.result === 'failed') {
      out.push(W.failed);
      if (c.done_unknown) out.push(W.which);
      if (why) out.push(fill(W.go_on, { why }));
    } else if (c.result === 'not_run') out.push(fill(W.not_run, { why }));
    else if (c.result === 'old_done') out.push(!c.again ? W.old_kept : c.same_head ? W.old_same : W.old_changed);
    else out.push(c.result === 'none' ? (c.over ? W.none_then : W.none_yet) : c.heard ? (c.heard.knives ? W.heard_knives : W.heard) : W.said);
    const said = String(obj(c.report).said || '');
    if (said) out.push(fill(W.words, { said }));
    return out;
  }
  // 好幾格合起來的短句:沒過、沒跑、上一版的寫出名字,只有 AI 說的寫幾格;都有收據就沒有字
  function sum(list) {
    const out = [];
    for (const [k, w] of [['failed', 'n_failed'], ['not_run', 'n_not_run'], ['old_done', 'n_old']]) {
      const of = list.filter((c) => c.result === k);
      if (of.length) out.push(fill(W[w], { n: of.length, names: Array.from(new Set(of.map(nameOf))).slice(0, 3).join(W.sep) }));
    }
    const said = list.filter((c) => !own(DOT, String(c.result)) || c.result === 'said'), heard = said.filter((c) => c.heard).length; // 2.1.5 AIB 聽到它的測試是綠的才收的
    if (heard) out.push(fill(W.n_heard, { n: heard }));
    if (said.length > heard) out.push(fill(W.n_said, { n: said.length - heard }));
    return out;
  }

  // wait:打開專案後還沒讀到樹:和「讀到了、都有收據」不是同一回事
  const S = { rows: [], bad: false, wait: false };
  // 這一項自己和它下面每個任務的格;先不做的不算。id 是空的:整個專案
  // none:也要還沒有結果的格(「你試過」、完成頁);做到一半的任務本來就有很多,整個專案時只算做完的任務
  function under(id, none) {
    const by = {}, out = [];
    for (const r of S.rows) by[r.id] = r;
    for (const r of S.rows) {
      let at = r, n = 0;
      while (id && at && at.id !== id && n < 6) { at = by[at.parent || '']; n++; }
      if (r.state === 'cancelled' || (id && (!at || at.id !== id))) continue;
      const task = r.id === id ? '' : String(r.name || '');
      for (const c of arr(r.own)) out.push({ c, task });
      if (none && (id || r.state === 'done')) for (const name of Array.isArray(r.own_none) ? r.own_none : []) out.push({ c: { name, result: 'none', over: r.state === 'done' }, task }); // over:做完以後規章才加的格,不會再有結果
    }
    return out;
  }
  function chip(x) {
    const t = S.bad || S.wait ? [] : sum(under(x.getAttribute('data-came')).map((o) => o.c)), text = t.join(' · ');
    x.hidden = !text;
    if (x.textContent !== text) x.textContent = text;
  }
  // 按之前先看:除了有收據的,一格一行
  function box(x) {
    const no = S.bad || S.wait, all = no ? [] : under(x.getAttribute('data-came-box'), true), left = all.filter((o) => o.c.result !== 'receipt');
    const sig = JSON.stringify([S.bad, S.wait, left]);
    x.hidden = !no && !left.length;
    if (x.dataset.drawn === sig) return; // 一樣不重畫
    x.dataset.drawn = sig;
    x.textContent = '';
    x.appendChild(el('p', 'dfcameh', S.bad ? W.bad : S.wait ? W.reading : W.head));
    for (const o of left) {
      const p = el('div', 'dfcamel'), t = el('span', '');
      p.appendChild(el('span', 'dfdot ' + dot(o.c), ''));
      t.appendChild(el('b', '', (o.task ? o.task + ' · ' : '') + nameOf(o.c)));
      for (const w of words(o.c)) t.appendChild(el('span', 'dfcamew', w));
      p.appendChild(t);
      x.appendChild(p);
    }
  }
  function mark(at) {
    for (const x of at.querySelectorAll('[data-came]')) chip(x);
    for (const x of at.querySelectorAll('[data-came-box]')) box(x);
  }
  // rows:樹的每一列;讀不到是 null,畫面說讀不到,不當成都過了(R25)
  function put(rows) { S.wait = false; S.bad = !Array.isArray(rows); S.rows = S.bad ? [] : arr(rows); mark(document); }
  window.dfCame = { dot, words, put, mark };
  document.addEventListener('dfw:open', () => { S.rows = []; S.bad = false; S.wait = true; mark(document); });
  document.addEventListener('dfw:close', () => put([]));
})();
