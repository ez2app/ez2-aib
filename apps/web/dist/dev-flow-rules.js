// AI 開發流程:流程規章那一頁的數字和標題旁的字(dev-flow.html「流程規章」;FLOW 2.1.4 做法 r3 乙、補 r3)。
// 規矩:
//   1. 規章有哪幾格、看的是哪一格,全照 dev-flow.js(window.dfRulebook、事件 'dfw:rules');每一格過了幾個、走過幾次、多久,全是 AIB 算的(GET /api/v1/dev-flow/projects/{id}/cells)。這裡只除出平均、換成一句話。只讀不寫。
//   2. 1、2、6 任一塊開著才讀,共用一份;開第二塊不再讀一次;都收著時事件來了不讀,打開時讀新的。不輪詢、不計時(R2、R15、R16)。
//   3. 平均 = 時間 ÷ timed;沒有就寫「—」。讀不到就寫讀不到,不留舊的、不寫 0(R25);規章照樣能看能改。
//   4. 名稱是別人的字:一律 textContent。畫面不出現內部名字(R23);字四語(R22),同 docs/i18n/GLOSSARY-aib2.json 的 ui.devflow.rulepage.*。
'use strict';
(() => {
  const KEY = 'aib.page_credential'; // 同 dev-flow.js:配對交換頁存在這個分頁的 sessionStorage
  const W_ALL = {
    'zh-TW': { t_rb_pick: '選一種規章', t_rb_flow: '流程', t_rb_todo: '要做的事', t_rb_rule: '要守的規章', t_rb_who: '什麼時候、誰來審', t_rb_word: 'AI 會讀到的字', t_rb_time: '每一格花多久', t_rb_more: '還原與改過的紀錄', s_kinds: '{name} · 一共 {n} 種', s_cells: '{n} 格', s_todo: '{cell} · {n} 件', s_rules: '{cell} · {n} 條', s_real: '真的記錄', unused: '這個專案沒用到', before: '現在沒有任務照這一種;下面是以前走過的。', reading: '數字讀取中…', bad: '數字讀不到,規章照樣能看能改。', again: '重試', used: '這個專案 {n} 個任務', passed: '過了 {n} / {m}', skipped: '跳過 {n}', said: 'AI 說的 {n}', not_run: '沒跑 {n}', not_passed: '沒過 {n}', old: '上一版的結果 {n}', c_cell: '格子', c_times: '走過幾次', c_work: '平均做事', c_wait: '平均等待', c_stop: '平均中斷', c_failed: '退回幾次', now: '正在走 {n}', gone: '已經拿掉的格 {n}', unmatched: '有 {n} 次對不出是哪一種規章', none: '「—」是還沒有紀錄,或這一格不會有。', moved: '有任務是從別種規章換過來的,之前的時間記在那一種。', w_when: '什麼時候', w_who: '誰來審', when_plan: '一個小項審一次,最先領的那個任務寫好做法以後', when_self: '每一個任務交完成單以後', when_all: '一個小項審一次,底下的任務都交完成單以後', who_other: '審的 AI,選到的每一位都要說過', who_self: '寫的 AI 自己再看一次', who_you: '你' },
    'en': { t_rb_pick: 'Choose a rulebook', t_rb_flow: 'The flow', t_rb_todo: 'What to do', t_rb_rule: 'Rules to keep', t_rb_who: 'When, and who reviews', t_rb_word: 'What the AI reads', t_rb_time: 'Time spent in each cell', t_rb_more: 'Restore, and what was changed', s_kinds: '{name} · {n} in all', s_cells: '{n} cells', s_todo: '{cell} · {n}', s_rules: '{cell} · {n}', s_real: 'From real records', unused: 'Not used by this project', before: 'No task follows it now; below is what was walked before.', reading: 'Reading the numbers…', bad: 'Could not read the numbers. The rules can still be read and changed.', again: 'Try again', used: '{n} tasks in this project', passed: 'Passed {n} / {m}', skipped: 'Skipped {n}', said: "On the AI's word {n}", not_run: 'Not run {n}', not_passed: 'Did not pass {n}', old: 'From the code before {n}', c_cell: 'Cell', c_times: 'Times', c_work: 'Average work', c_wait: 'Average wait', c_stop: 'Average stop', c_failed: 'Sent back', now: '{n} now', gone: 'Cells taken out: {n}', unmatched: '{n} times could not be matched to a rulebook', none: '“—”: nothing recorded yet, or this cell never has it.', moved: 'Some tasks came from another rulebook; their earlier time is recorded under that one.', w_when: 'When', w_who: 'Who reviews', when_plan: 'Once for a small item, after its first task has its plan', when_self: 'After each task is handed in', when_all: 'Once for a small item, after all its tasks are handed in', who_other: 'The reviewing AIs; each one chosen must pass it', who_self: 'The writing AI looks again itself', who_you: 'You' },
    'ja': { t_rb_pick: '規則を選ぶ', t_rb_flow: '流れ', t_rb_todo: 'やること', t_rb_rule: '守る規則', t_rb_who: 'いつ、だれがレビューするか', t_rb_word: 'AI が読む文', t_rb_time: 'マスごとの時間', t_rb_more: '元に戻す・変更の記録', s_kinds: '{name} · 全部で {n} 種', s_cells: '{n} マス', s_todo: '{cell} · {n} 件', s_rules: '{cell} · {n} 件', s_real: '実際の記録', unused: 'このプロジェクトでは未使用', before: 'いまこれに従うタスクはありません。下は以前の記録です。', reading: '数字を読み込み中…', bad: '数字を読み取れません。規則の表示と変更はできます。', again: 'もう一度', used: 'このプロジェクトのタスク {n} 件', passed: '通過 {n} / {m}', skipped: 'スキップ {n}', said: 'AI の言葉だけ {n}', not_run: '未実行 {n}', not_passed: '不合格 {n}', old: '前の版の結果 {n}', c_cell: 'マス', c_times: '回数', c_work: '平均作業', c_wait: '平均待ち', c_stop: '平均中断', c_failed: '差し戻し', now: '進行中 {n}', gone: '外したマス {n}', unmatched: '{n} 回はどの規則か判別できません', none: '「—」はまだ記録がないか、このマスにはありません。', moved: '別の規則から移ってきたタスクがあります。以前の時間はその規則に記録されています。', w_when: 'いつ', w_who: 'だれが', when_plan: '小項目ごとに 1 回。最初のタスクのやり方が書けた後', when_self: 'タスクごとに、完了票を出した後', when_all: '小項目ごとに 1 回。下のタスクがすべて完了票を出した後', who_other: 'レビューする AI。選ばれた全員の合格が必要', who_self: '書いた AI 自身がもう一度見る', who_you: 'あなた' },
    'ko': { t_rb_pick: '규칙 고르기', t_rb_flow: '흐름', t_rb_todo: '할 일', t_rb_rule: '지킬 규칙', t_rb_who: '언제, 누가 검토하나', t_rb_word: 'AI가 읽는 글', t_rb_time: '칸마다 걸린 시간', t_rb_more: '되돌리기와 바뀐 기록', s_kinds: '{name} · 모두 {n}가지', s_cells: '{n}칸', s_todo: '{cell} · {n}건', s_rules: '{cell} · {n}개', s_real: '실제 기록', unused: '이 프로젝트에서 안 씀', before: '지금 이 규칙을 따르는 작업이 없습니다. 아래는 이전 기록입니다.', reading: '숫자를 읽는 중…', bad: '숫자를 읽지 못했습니다. 규칙은 그대로 보고 바꿀 수 있습니다.', again: '다시 시도', used: '이 프로젝트 작업 {n}개', passed: '통과 {n} / {m}', skipped: '건너뜀 {n}', said: 'AI의 말뿐 {n}', not_run: '실행 안 함 {n}', not_passed: '통과 못 함 {n}', old: '이전 판 결과 {n}', c_cell: '칸', c_times: '횟수', c_work: '평균 작업', c_wait: '평균 대기', c_stop: '평균 중단', c_failed: '되돌림', now: '진행 중 {n}', gone: '뺀 칸 {n}', unmatched: '{n}번은 어느 규칙인지 알 수 없음', none: '“—”는 아직 기록이 없거나 이 칸에는 없는 것입니다.', moved: '다른 규칙에서 옮겨 온 작업이 있습니다. 이전 시간은 그 규칙에 기록되어 있습니다.', w_when: '언제', w_who: '누가', when_plan: '소항목마다 한 번, 첫 작업의 방법이 쓰인 뒤', when_self: '작업마다 완료표를 낸 뒤', when_all: '소항목마다 한 번, 아래 작업이 모두 완료표를 낸 뒤', who_other: '검토하는 AI, 고른 모두가 통과시켜야 함', who_self: '작성한 AI가 스스로 다시 봄', who_you: '당신' },
  };
  const lang = (() => { try { const v = localStorage.getItem('aib.ws.lang'); if (/^(zh-TW|en|ja|ko)$/.test(v)) return v; } catch (e) { /* 讀不到就看瀏覽器 */ } const l = String((navigator.languages && navigator.languages[0]) || navigator.language || '').toLowerCase(); return /^zh/.test(l) ? 'zh-TW' : /^ja/.test(l) ? 'ja' : /^ko/.test(l) ? 'ko' : /^en/.test(l) ? 'en' : 'zh-TW'; })();
  const W = W_ALL[lang];
  const $ = (id) => document.getElementById(id);
  const own = (o, k) => Object.prototype.hasOwnProperty.call(o, k);
  const fill = (t, o) => String(t).replace(/\{(\w+)\}/g, (m, k) => (k in o ? String(o[k]) : m));
  const num = (v) => { const n = Number(v); return Number.isFinite(n) && n > 0 ? n : 0; };
  function el(tag, cls, text) { const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e; }
  function put(e, text) { if (e.textContent !== text) e.textContent = text; }
  async function read(path) {
    let t = '';
    try { t = sessionStorage.getItem(KEY) || ''; } catch (e) { /* 沒有憑證:當作讀不到 */ }
    if (!t) return null;
    try {
      const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
      const r = await fetch(path, { headers: tabH({ Accept: 'application/json', Authorization: 'Bearer ' + t }), cache: 'no-store', credentials: 'omit' });
      const b = r.ok ? await r.json() : null;
      return b && Array.isArray(b.rulebooks) ? b : null;
    } catch (e) { return null; }
  }

  const FOLDS = ['rb_pick', 'rb_flow', 'rb_todo', 'rb_rule', 'rb_who', 'rb_word', 'rb_time', 'rb_more']; // 塊用名字記,不用號碼(審查格會多一塊)
  const NUMBERED = ['rb_pick', 'rb_flow', 'rb_todo', 'rb_rule', 'rb_word', 'rb_time'];
  const NEED = ['rb_pick', 'rb_flow', 'rb_time'];
  // on:要數字的那幾塊有一塊開著;got:讀到的;bad:讀不到;gone:「已經拿掉的格」攤開著
  const S = { id: '', on: false, got: null, bad: false, busy: false, again: false, gone: false, drawn: '', back: '' };
  const view = () => (window.dfRulebook ? window.dfRulebook() : null);
  const bookOf = (id) => (S.got ? S.got.rulebooks.find((b) => b && b.ruleset === id) || null : null);
  const tasksOf = (id) => { const b = bookOf(id); return b ? num(b.tasks) : 0; };

  // ── 標題旁的一句:收著也看得到。還沒讀到規章就空著,不寫 0 格 ──
  function sums(v) {
    const at = v && v.at, o = {};
    o.rb_pick = v && v.name ? fill(W.s_kinds, { name: v.name, n: v.kinds }) : '';
    o.rb_flow = v && v.cells ? fill(W.s_cells, { n: v.cells.length }) : '';
    o.rb_todo = at ? fill(W.s_todo, { cell: at.name, n: at.todo }) : '';
    o.rb_rule = at ? fill(W.s_rules, { cell: at.name, n: at.rules }) : '';
    o.rb_who = at && at.review ? at.name : '';
    o.rb_word = at ? at.name : '';
    o.rb_time = v && S.got ? (bookOf(v.id) ? W.s_real : W.unused) : '';
    o.rb_more = '';
    return o;
  }

  // ── 審查格:什麼時候、誰來審(照 AIB 走的規矩:docs/dev-flow-api.md「Cells walked」)──
  const WHEN = { review_plan: ['when_plan', 'who_other'], review_self: ['when_self', 'who_self'], review_other: ['when_all', 'who_other'], review_person: ['when_all', 'who_you'] };
  function who(box, kind) {
    const w = own(WHEN, kind) ? WHEN[kind] : null;
    if (!w) return;
    const dl = el('dl', 'dfrbwho');
    for (const [k, t] of [['w_when', w[0]], ['w_who', w[1]]]) { dl.appendChild(el('dt', '', W[k])); dl.appendChild(el('dd', '', W[t])); }
    box.appendChild(dl);
  }

  // ── 數字 ──
  function note(id, text) {
    const p = $(id);
    p.hidden = !text;
    if (p.dataset.said === text) return;
    p.dataset.said = text; p.textContent = text;
    if (text === W.bad) { const b = el('button', 'k', W.again); b.type = 'button'; b.addEventListener('click', () => { S.back = id; p.tabIndex = -1; p.focus({ preventScroll: true }); load(); }); p.appendChild(b); } // 鈕會換掉:焦點留在這一句
    else if (S.back === id) { S.back = ''; let d = p; while (d && !(d.dataset && d.dataset.fold)) d = d.parentNode; const h = d && d.querySelector('.dffb'); if (h) h.focus({ preventScroll: true }); } // 讀到了,這一句收起來:焦點到這一塊的標題
  }
  function marks(v) { // 填進 dev-flow.js 畫好的那幾格,不重畫:打到一半的字、拖到一半的格都不動
    const b = v && bookOf(v.id), m = v ? tasksOf(v.id) : 0;
    for (const e of $('dfCells').querySelectorAll('[data-passed]')) {
      const c = b && m ? (b.cells || []).find((x) => x && x.key === e.getAttribute('data-passed')) : null;
      put(e, c ? fill(W.passed, { n: num(c.passed), m }) + ['skipped', 'said', 'not_run', 'not_passed', 'old'].filter((k) => num(c[k])).map((k) => ' · ' + fill(W[k], { n: num(c[k]) })).join('') : ''); // 2.4.6:說的算在過了裡,沒跑、沒過、上一版的都不算
    }
    for (const e of $('dfRbTable').querySelectorAll('[data-used]')) {
      const id = e.getAttribute('data-used');
      put(e, !S.got ? e.getAttribute('data-minors') : tasksOf(id) ? fill(W.used, { n: tasksOf(id) }) : W.unused);
    }
  }
  const avg = (c, k) => (num(c.timed) && num(c[k]) && window.dfHelp ? window.dfHelp.dur(num(c[k]) / num(c.timed)) : '—');
  const IN_TICKET = ['plan', 'hand_in']; // 在單子裡做完的兩格:平常沒有步走進去,times 只是退回來重做的次數,不當成走過幾次
  function row(name, c, kind) {
    const tr = el('tr'), n = el('td', '', name), wait = avg(c, 'waited_ms'), stop = avg(c, 'stopped_ms'), run = c.running ? num(c.running.n) : 0;
    n.appendChild(el('span', 'dfrbsub', W.c_wait + ' ' + wait + ' · ' + W.c_stop + ' ' + stop)); // 窄畫面少兩欄,寫在名字下面
    tr.appendChild(n);
    tr.appendChild(el('td', '', (IN_TICKET.includes(kind) ? '—' : String(num(c.times))) + (run ? ' · ' + fill(W.now, { n: run }) : '')));
    tr.appendChild(el('td', '', avg(c, 'worked_ms')));
    tr.appendChild(el('td', 'dfwide', wait));
    tr.appendChild(el('td', 'dfwide', stop));
    tr.appendChild(el('td', num(c.failed) ? 'dfno' : '', num(c.failed) ? String(num(c.failed)) : '—'));
    return tr;
  }
  function table(rows) {
    const t = el('table', 'dfrbt'), hr = el('tr');
    for (const k of ['c_cell', 'c_times', 'c_work', 'c_wait', 'c_stop', 'c_failed']) hr.appendChild(el('th', k === 'c_wait' || k === 'c_stop' ? 'dfwide' : '', W[k]));
    t.appendChild(hr);
    for (const [name, c, kind] of rows) t.appendChild(row(name, c, kind));
    return t;
  }
  function time(v) {
    const b = v && bookOf(v.id), box = $('dfRbTime'), cells = (v && v.cells) || [], lost = S.got && S.got.unmatched ? num(S.got.unmatched.times) : 0;
    const name = (c) => { const x = cells.find((y) => y.key === c.key); return x ? x.name : window.dfHelp ? window.dfHelp.cell({ kind: c.kind, name: c.name, cell: c.key }) : ''; };
    const kind = (c) => { const x = cells.find((y) => y.key === c.key); return x ? x.kind : c.kind; };
    const rows = b ? (b.cells || []).map((c) => [name(c), c, kind(c)]) : [], gone = b ? (b.gone || []).map((c) => [name(c), c, kind(c)]) : [];
    const sig = JSON.stringify([rows, gone, lost, S.gone]);
    if (sig === S.drawn) return; // 一樣不重畫
    S.drawn = sig;
    box.textContent = '';
    if (b) box.appendChild(table(rows));
    if (gone.length) {
      const k = el('button', 'k', fill(W.gone, { n: gone.length })); k.type = 'button'; k.setAttribute('aria-expanded', S.gone ? 'true' : 'false');
      k.addEventListener('click', () => { S.gone = !S.gone; time(view()); const a = $('dfRbTime').querySelector('button'); if (a) a.focus({ preventScroll: true }); });
      box.appendChild(k);
      if (S.gone) box.appendChild(table(gone));
    }
    if (lost) box.appendChild(el('p', 'dfempty', fill(W.unmatched, { n: lost })));
    if (rows.some(([, c, k]) => num(c.passed) && !num(c.times) && !IN_TICKET.includes(k))) box.appendChild(el('p', 'dfempty', W.moved)); // 過了、可是沒走過:換過規章(aeb5c L1)
    if (b) box.appendChild(el('p', 'dfempty', W.none));
  }
  function draw() {
    if (document.hidden) return;
    const v = view(), b = v && bookOf(v.id), say = S.bad ? W.bad : !S.got ? (S.on ? W.reading : '') : '';
    window.dfRules.sums = sums(v);
    $('dfF_rb_who').parentNode.hidden = !(v && v.at && v.at.review);
    put($('dfRbAt'), v && v.at ? v.at.name : '');
    note('dfRbNums1', S.bad ? W.bad : '');
    note('dfRbNums2', say || (v && v.cells && !tasksOf(v.id) ? W.unused : ''));
    note('dfRbNums6', say || (!b ? W.unused : num(b.tasks) ? '' : W.before));
    marks(v); time(v);
    document.dispatchEvent(new CustomEvent('dfw:sums'));
  }

  async function load() {
    if (document.hidden || !S.id || !S.on) return;
    if (S.busy) { S.again = true; return; }
    S.busy = true;
    const id = S.id;
    try {
      const b = await read('/api/v1/dev-flow/projects/' + encodeURIComponent(id) + '/cells');
      if (S.id !== id) return; // 讀的時候換了專案
      S.got = b; S.bad = !b;
      draw();
    } finally {
      S.busy = false;
      if (S.again) { S.again = false; load(); }
    }
  }
  function reset(id) { Object.assign(S, { id, on: false, got: null, bad: false, gone: false, drawn: '' }); $('dfRbTime').textContent = ''; }
  window.dfRules = { who, sums: sums(null) };
  document.addEventListener('dfw:open', (ev) => reset(String((ev.detail && ev.detail.id) || '')));
  document.addEventListener('dfw:close', () => reset(''));
  document.addEventListener('dfw:seen', (ev) => {
    const d = ev.detail || {}, was = S.on;
    S.on = Array.isArray(d.rules) && d.rules.some((k) => NEED.includes(k));
    if (!S.on) return;
    if (!was) { S.got = null; S.bad = false; draw(); } // 收著時可能漏了事件:先說讀取中,不拿舊的充數
    if (!was || d.fresh) load();
  });
  document.addEventListener('dfw:rules', () => { if (S.id) draw(); }); // 規章讀到了、換了一種、點了一格
  for (const k of FOLDS) { const i = NUMBERED.indexOf(k); $('dfT_' + k).textContent = (i < 0 ? '' : i + 1 + ' ') + W['t_' + k]; }
})();
