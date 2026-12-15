// AI 開發流程:誰來測、這次不跑(dev-flow.html「開發」那一站「等你」裡的一塊;FLOW 2.4.6 做法 r9 §1、§5;規定 R2、R15、R16、R22、R23、R24、R25)。
// 規矩:
//   1. 誰能測、在等什麼、哪一顆鈕按得下去,全是 AIB 算的(GET /api/v1/dev-flow/items/{id}/testers),這裡只換成字;名字另讀 GET /api/v1/seats?all=1。
//      寫只有 POST /api/v1/act:dev_flow_item_assign(role tester)、dev_flow_cell_not_run。
//   2. 一次指定一個小項的好幾個任務 = 一個任務送一次,送的是畫面上看到的那幾個;後來才多出來的不會被順便指定。有的不成就說幾個不成、為什麼。
//   3. 「這次不跑」一定要寫為什麼;上次寫過的先填好。這一步不是「可以」,沒有替任何工具放行。
//   4. 不輪詢、不計時:只聽 dev-flow.js 轉來的每一塊('dfw:event')和自己做完;收著不讀,藏起來不讀不畫;打到一半的字重畫後還在。
//   5. 別的專案的任務只說「別的專案」,名字不寫(AIB 也沒給)。讀不到就寫讀不到。
//   6. 名字、原因是別人的字:一律 textContent。畫面不出現內部名字;字四語,四語同 docs/i18n/GLOSSARY-aib2.json 的 ui.devflow.testers.*。
'use strict';
(() => {
  const KEY = 'aib.page_credential'; // 同 dev-flow.js:配對交換頁存在這個分頁的 sessionStorage
  // aib_core::flowrec::event:任務走了一步、格子回報、不跑、收據、格子改了、項目有變
  const EVENTS = ['dev_flow.step.moved', 'dev_flow.cell.reported', 'dev_flow.cell.not_run', 'dev_flow.receipt.changed', 'dev_flow.custom_cell.changed'];
  const W_ALL = {
    'zh-TW': { head: '誰來測', fold: '收起來', reading: '讀取中…', none: '這個項目沒有要別的 AI 測的格。', is: '測的 AI:{name}', is_gone: '測的 AI「{name}」已經收掉了，請換一位。', is_none: '還沒有測的 AI', pick: '選誰來測', pick_first: '選一位', before: '前面還有 {n} 個要測', not_it: '這裡有它寫或審的任務，不能測', unheard: 'AIB 聽不到它跑的指令，不能測這裡的格', has: '它還有要寫或要審的「{name}」:沒做完以前，這一格的工具會停。', has_else: '它在別的專案還有要寫或要審的任務:沒做完以前，這一格的工具會停。', warn_tools: '指定以後，到任務驗收以前，這個 AI 只能用這一格說好的工具，流程以外的主機、推站工作會停。', warn_writer: '測完以前，寫的 AI 不做下一個。同一個任務不能 Mac、Windows 各一位。', assign: '這 {n} 個都請它測', assign_one: '請它測', only: '只看這一個', assigned_one: '交給它測了。', assigned: '{n} 個都交給它測了。', part: '{n} 個好了，{m} 個沒有:{why}', nobody: '沒有可以選的 AI。到「總結與組隊」開一位。', to_team: '去開一位', leave: '這次不跑', leave_all: '這 {n} 個都不跑', go_on: '沒過也先往下走', run: '改成要跑', why: '為什麼', why_need: '先寫為什麼。', sure: '就這樣', cancel: '先不要', left: '這次不跑:{why}', late: '已經走過測試那一段。要再測，請在驗收按「不對」。', left_done: '記下了，這次不跑。', run_done: '改成要跑了。', q_busy: '排隊:測的 AI 正在測「{name}」', q_busy_else: '排隊:測的 AI 正在測別的專案的任務', q_asks: '排隊:「{name}」在等你按可以', q_asks_else: '排隊:別的專案的任務在等你按可以', q_nobody: '停在這裡等測的 AI，寫的 AI 也在等', q_too_many: '這個 AI 已經說了 20 次沒過。請換一位，或這一格不跑。', q_failed: '測過，沒過。等寫的 AI 改好再交一次', q_turn: '下一個就是它', behind: '後面還有 {n} 個任務在等這一個', someone: '沒取名字的 AI', unread: '名字讀不到', cell: '自訂格子', e_read: '讀不到誰來測，稍後回到這一頁再看。', e_net: '連不上，再按一次(同一件事不會做兩次)。', e_page: '這個頁面不能做這件事，請用 AIB 內建的頁面。', e_act: '沒做成，再按一次。', e_moved: '任務剛剛有變，已經重新讀過，請再看一次。', e_role: '它寫或審這個任務，不能測。', e_away: '這個 AI 已經收掉了，請換一位。', e_passed: '這一格這次已經過了，不用按。', e_over: '這個任務已經驗收，或先不做。', e_back: '這個專案正在回到先前的樣子，等它好了再按。', half: '「{name}」做了 {n} 格，還有 {m} 格沒做。', its: '已經是它在測了。', swap_one: '「{name}」正在測這個任務。換了會從頭測，你按過的「可以」要再按一次。', swap: '其中 {n} 個已經有別的 AI 在測。換了會從頭測，你按過的「可以」要再按一次。', free: '只請它測還沒有人測的 {n} 個' },
    'en': { head: 'Who tests it', fold: 'Fold', reading: 'Reading…', none: 'No cell here is tested by another AI.', is: 'Tested by: {name}', is_gone: '{name}, the AI that tested it, was put away. Choose another one.', is_none: 'No AI to test it yet', pick: 'Choose who tests', pick_first: 'Choose one', before: '{n} to test before this', not_it: 'It writes or reviews a task here, so it cannot test', unheard: 'AIB does not hear what it runs, so it cannot test a cell here', has: 'It still has “{name}” to write or review: until that is done, the tools of this cell stop for it.', has_else: 'It still has a task to write or review in another project: until that is done, the tools of this cell stop for it.', warn_tools: 'Once named, and until the task is accepted, this AI may only use the tools agreed for this cell; its host and site work outside the flow stops.', warn_writer: 'Until it is tested, the AI that writes does not begin the next one. One task cannot have one AI for Mac and another for Windows.', assign: 'Have it test these {n}', assign_one: 'Have it test this', only: 'This one only', assigned_one: 'It tests it.', assigned: 'It tests all {n}.', part: '{n} done, {m} not: {why}', nobody: 'There is no AI to choose. Open one under “Summary and team”.', to_team: 'Open one', leave: 'Do not run this time', leave_all: 'Do not run these {n}', go_on: 'Go on though it did not pass', run: 'Run it after all', why: 'Why', why_need: 'Write why first.', sure: 'Do it', cancel: 'Not now', left: 'Not run this time: {why}', late: 'The testing part is past. To test again, press “Not right” where you accept it.', left_done: 'Noted: not run this time.', run_done: 'It is run after all.', q_busy: 'In line: its tester is on “{name}”', q_busy_else: 'In line: its tester is on a task of another project', q_asks: 'In line: “{name}” waits for your yes', q_asks_else: 'In line: a task of another project waits for your yes', q_nobody: 'Stopped here for an AI to test it; the one that writes waits too', q_too_many: 'This AI has said 20 times that it did not pass. Choose another one, or do not run this cell.', q_failed: 'Tested, and it did not pass. It waits for the AI that writes to hand it in again', q_turn: 'It is next', behind: '{n} more wait behind this one', someone: 'An AI with no name', unread: 'Name not read', cell: 'Own cell', e_read: 'Could not read who tests it. Come back to this page later.', e_net: 'Not connected. Press again; nothing is done twice.', e_page: 'This page cannot do that. Use the page built into AIB.', e_act: 'It was not done. Press again.', e_moved: 'The task just changed and was read again. Look once more.', e_role: 'It writes or reviews this task, so it cannot test it.', e_away: 'This AI was put away. Choose another one.', e_passed: 'This cell passed this time already.', e_over: 'The task is accepted already, or put aside.', e_back: 'This project is being taken back to how it was. Press once that is over.', half: '“{name}”: {n} cells done, {m} not.', its: 'It tests this already.', swap_one: '“{name}” tests this task. After a change it is tested from the start, and a yes you gave has to be given again.', swap: 'Another AI already tests {n} of them. After a change they are tested from the start, and a yes you gave has to be given again.', free: 'Only the {n} nobody tests yet' },
    'ja': { head: 'だれがテストするか', fold: 'たたむ', reading: '読み込み中…', none: 'ここには、ほかの AI がテストするマスはありません。', is: 'テストする AI:{name}', is_gone: 'テストする AI「{name}」は片付けられました。別の AI を選んでください。', is_none: 'テストする AI がまだいません', pick: 'テストする AI を選ぶ', pick_first: '選んでください', before: '先に {n} 件のテスト', not_it: 'ここに自分が書く、またはレビューするタスクがあるため、テストできません', unheard: 'AIB はこの AI の実行を確認できないため、ここのマスはテストできません', has: '「{name}」の執筆かレビューが残っています。終わるまで、このマスの道具は使えません。', has_else: '別のプロジェクトに執筆かレビューのタスクが残っています。終わるまで、このマスの道具は使えません。', warn_tools: '指定すると、タスクの受け入れまで、この AI はこのマスで決めた道具だけを使えます。フロー外のホストやサイトの作業は止まります。', warn_writer: 'テストが終わるまで、書く AI は次を始めません。同じタスクに Mac 用と Windows 用の AI を一人ずつは付けられません。', assign: 'この {n} 件のテストを頼む', assign_one: 'テストを頼む', only: 'これだけ見る', assigned_one: '任せました。', assigned: '{n} 件すべてを任せました。', part: '{n} 件は完了、{m} 件はできませんでした:{why}', nobody: '選べる AI がいません。「まとめとチーム」で開いてください。', to_team: '開きに行く', leave: '今回は実行しない', leave_all: 'この {n} 件は実行しない', go_on: '不合格でも先へ進む', run: 'やはり実行する', why: '理由', why_need: '先に理由を書いてください。', sure: 'これで決定', cancel: 'やめておく', left: '今回は実行しない:{why}', late: 'テストの段階は過ぎました。もう一度テストするには、受け入れで「不合格」を押してください。', left_done: '記録しました。今回は実行しません。', run_done: '実行することにしました。', q_busy: '順番待ち:テストする AI は「{name}」をテスト中', q_busy_else: '順番待ち:テストする AI は別のプロジェクトのタスクをテスト中', q_asks: '順番待ち:「{name}」があなたの「よい」を待っています', q_asks_else: '順番待ち:別のプロジェクトのタスクがあなたの「よい」を待っています', q_nobody: 'テストする AI を待って止まっています。書く AI も待っています', q_too_many: 'この AI は不合格と 20 回言いました。別の AI を選ぶか、このマスを実行しないでください。', q_failed: 'テスト済み、不合格。書く AI の再提出待ち', q_turn: '次はこれです', behind: 'この後ろで {n} 件が待っています', someone: '名前のない AI', unread: '名前を読み取れません', cell: '自分のマス', e_read: 'だれがテストするかを読み取れません。あとでこのページに戻ってください。', e_net: '接続できません。もう一度押してください(同じことは二度行いません)。', e_page: 'このページではできません。AIB に組み込みのページを使ってください。', e_act: 'できませんでした。もう一度押してください。', e_moved: 'タスクがいま変わったので読み直しました。もう一度確認してください。', e_role: 'このタスクを書く、またはレビューする AI なので、テストできません。', e_away: 'この AI は片付けられました。別の AI を選んでください。', e_passed: 'このマスは今回すでに合格しています。', e_over: 'このタスクは受け入れ済みか、後回しです。', e_back: 'このプロジェクトは以前の状態に戻しています。終わってから押してください。', half: '「{name}」は {n} マス済み、{m} マスはまだです。', its: 'すでにこの AI がテスト担当です。', swap_one: '「{name}」がこのタスクのテスト担当です。変えると最初からテストし直し、押した「よい」ももう一度必要です。', swap: 'そのうち {n} 件はすでに別の AI がテスト担当です。変えると最初からテストし直し、押した「よい」ももう一度必要です。', free: 'まだ担当のいない {n} 件だけ頼む' },
    'ko': { head: '누가 테스트할까요', fold: '접기', reading: '읽는 중…', none: '여기에는 다른 AI가 테스트하는 칸이 없습니다.', is: '테스트하는 AI: {name}', is_gone: '테스트하는 AI \'{name}\'은(는) 정리되었습니다. 다른 AI를 고르세요.', is_none: '아직 테스트할 AI가 없음', pick: '테스트할 AI 고르기', pick_first: '하나 고르세요', before: '먼저 테스트할 것 {n}개', not_it: '여기에 직접 쓰거나 검토하는 작업이 있어 테스트할 수 없음', unheard: 'AIB가 이 AI의 실행을 들을 수 없어 여기 칸을 테스트할 수 없음', has: '아직 쓰거나 검토할 \'{name}\'이(가) 있습니다. 끝날 때까지 이 칸의 도구는 멈춥니다.', has_else: '다른 프로젝트에 아직 쓰거나 검토할 작업이 있습니다. 끝날 때까지 이 칸의 도구는 멈춥니다.', warn_tools: '지정하면 작업을 승인할 때까지 이 AI는 이 칸에서 정한 도구만 쓸 수 있습니다. 흐름 밖의 호스트와 사이트 작업은 멈춥니다.', warn_writer: '테스트가 끝날 때까지 쓰는 AI는 다음을 시작하지 않습니다. 같은 작업에 Mac용과 Windows용 AI를 따로 둘 수 없습니다.', assign: '이 {n}개를 테스트하게 하기', assign_one: '테스트하게 하기', only: '이것만 보기', assigned_one: '맡겼습니다.', assigned: '{n}개를 모두 맡겼습니다.', part: '{n}개 완료, {m}개 안 됨: {why}', nobody: '고를 수 있는 AI가 없습니다. \'요약과 팀\'에서 하나 여세요.', to_team: '열러 가기', leave: '이번에는 실행 안 함', leave_all: '이 {n}개 모두 실행 안 함', go_on: '통과하지 못해도 계속 진행', run: '다시 실행하기로', why: '이유', why_need: '먼저 이유를 쓰세요.', sure: '이대로 하기', cancel: '그만두기', left: '이번에는 실행 안 함: {why}', late: '테스트 단계는 지났습니다. 다시 테스트하려면 승인에서 \'아님\'을 누르세요.', left_done: '기록했습니다. 이번에는 실행하지 않습니다.', run_done: '실행하기로 바꿨습니다.', q_busy: '대기 중: 테스트하는 AI가 \'{name}\'을(를) 테스트 중', q_busy_else: '대기 중: 테스트하는 AI가 다른 프로젝트의 작업을 테스트 중', q_asks: '대기 중: \'{name}\'이(가) 당신의 허락을 기다림', q_asks_else: '대기 중: 다른 프로젝트의 작업이 당신의 허락을 기다림', q_nobody: '테스트할 AI를 기다리며 멈춤. 쓰는 AI도 기다리는 중', q_too_many: '이 AI가 통과하지 못했다고 20번 말했습니다. 다른 AI를 고르거나 이 칸을 실행하지 마세요.', q_failed: '테스트했지만 통과하지 못함. 쓰는 AI가 다시 내기를 기다림', q_turn: '다음 차례입니다', behind: '이 뒤에 {n}개가 기다림', someone: '이름 없는 AI', unread: '이름을 읽지 못함', cell: '직접 만든 칸', e_read: '누가 테스트하는지 읽지 못했습니다. 나중에 이 페이지로 돌아와 보세요.', e_net: '연결되지 않습니다. 다시 누르세요(같은 일은 두 번 하지 않습니다).', e_page: '이 페이지에서는 할 수 없습니다. AIB 내장 페이지를 사용하세요.', e_act: '되지 않았습니다. 다시 누르세요.', e_moved: '작업이 방금 바뀌어 다시 읽었습니다. 다시 확인하세요.', e_role: '이 작업을 쓰거나 검토하는 AI라서 테스트할 수 없습니다.', e_away: '이 AI는 정리되었습니다. 다른 AI를 고르세요.', e_passed: '이 칸은 이번에 이미 통과했습니다.', e_over: '이 작업은 이미 승인되었거나 미뤄 두었습니다.', e_back: '이 프로젝트를 이전 상태로 되돌리는 중입니다. 끝난 뒤에 누르세요.', half: '「{name}」은 {n}칸을 했고 {m}칸이 남았습니다.', its: '이미 이 AI가 테스트합니다.', swap_one: '\'{name}\'이(가) 이 작업을 테스트합니다. 바꾸면 처음부터 다시 테스트하고, 누른 승인도 다시 눌러야 합니다.', swap: '그중 {n}개는 이미 다른 AI가 테스트합니다. 바꾸면 처음부터 다시 테스트하고, 누른 승인도 다시 눌러야 합니다.', free: '아직 맡은 AI가 없는 {n}개만 맡기기' },
  };
  const lang = (() => { try { const v = localStorage.getItem('aib.ws.lang'); if (/^(zh-TW|en|ja|ko)$/.test(v)) return v; } catch (e) { /* 讀不到就看瀏覽器 */ } const l = String((navigator.languages && navigator.languages[0]) || navigator.language || '').toLowerCase(); return /^zh/.test(l) ? 'zh-TW' : /^ja/.test(l) ? 'ja' : /^ko/.test(l) ? 'ko' : /^en/.test(l) ? 'en' : 'zh-TW'; })();
  const W = W_ALL[lang];
  const $ = (id) => document.getElementById(id);
  const own = (o, k) => Object.prototype.hasOwnProperty.call(o, k);
  const obj = (v) => (v && typeof v === 'object' && !Array.isArray(v) ? v : {});
  const arr = (v) => (Array.isArray(v) ? v.filter((x) => x && typeof x === 'object') : []);
  const fill = (t, o) => String(t).replace(/\{(\w+)\}/g, (m, k) => (k in o ? String(o[k]) : m));
  const newKey = () => {
    if (crypto.randomUUID) return crypto.randomUUID();
    const b = new Uint8Array(16); crypto.getRandomValues(b);
    return Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');
  };
  function el(tag, cls, text) { const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e; }
  function btn(key, text, fn, cls) { const b = el('button', 'k' + (cls ? ' ' + cls : ''), text); b.type = 'button'; b.setAttribute('data-k', key); b.disabled = S.acting; b.addEventListener('click', fn); return b; }
  async function call(method, path, body) {
    let t = '';
    try { t = sessionStorage.getItem(KEY) || ''; } catch (e) { /* 沒有憑證 */ }
    if (!t) return { ok: false, status: 401, code: 'no_credential', body: {} };
    const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
    const h = tabH({ Accept: 'application/json', Authorization: 'Bearer ' + t }), init = { method, headers: h, cache: 'no-store', credentials: 'omit' };
    if (body !== undefined) { h['Content-Type'] = 'application/json'; init.body = JSON.stringify(body); }
    let r, j = null;
    try { r = await fetch(path, init); } catch (e) { return { ok: false, status: 0, code: 'offline', body: {} }; }
    try { j = await r.json(); } catch (e) { j = null; }
    return { ok: r.ok, status: r.status, code: typeof obj(j).code === 'string' ? j.code : '', body: obj(j) };
  }

  // id:打開的那一項('' 沒有);got:讀到的那一份(null 還沒讀或讀不到);pick:選了誰;ask:正在寫為什麼的那一顆 {task, cell, can}(task '' = 全部);why:打到一半的字;keys:不確定送到沒有的那幾件,再按送同一把
  const S = { id: '', got: null, bad: false, names: null, pick: '', ask: null, why: '', msg: '', busy: false, again: false, acting: false, land: false, drawn: '', keys: {} };
  const testersUrl = (id) => '/api/v1/dev-flow/items/' + encodeURIComponent(id) + '/testers';
  async function load() {
    if (document.hidden || !S.id) return; // 收著、藏起來不讀不畫
    if (S.busy) { S.again = true; return; }
    S.busy = true;
    const id = S.id;
    try {
      const r = await call('GET', testersUrl(id));
      if (r.ok && Array.isArray(r.body.tasks)) {
        const n = await call('GET', '/api/v1/seats?all=1');
        if (n.ok && Array.isArray(n.body.seats)) { S.names = {}; for (const s of arr(n.body.seats)) S.names[s.seat_id] = window.dfSeat(s); }
      }
      if (S.id !== id) return; // 讀的時候換了一項
      S.got = r.ok && Array.isArray(r.body.tasks) ? r.body : null; S.bad = !S.got;
      draw();
    } finally {
      S.busy = false;
      if (S.again || (S.id && S.id !== id)) { S.again = false; load(); }
    }
  }

  // ── 送 ──
  const WHY = { step_moved: 'e_moved', left_out_already: 'e_moved', nothing_left_out: 'e_moved', not_a_testers_cell: 'e_moved', cannot_check: 'e_moved', tester_has_role: 'e_role', tester_not_heard: 'unheard', seat_not_open: 'e_away', cell_passed: 'e_passed', past_the_tests: 'late', item_done: 'e_over', item_deferred: 'e_over', rollback_running: 'e_back', why: 'why_need', offline: 'e_net' };
  const whyOf = (r) => W[own(WHY, r.code) ? WHY[r.code] : r.status === 401 || r.status === 403 ? 'e_page' : 'e_act'];
  // 連不上或 AIB 自己出錯:不確定做了沒有,留著同一把鑰匙,再按送同一把
  async function post(body) {
    const sig = JSON.stringify(body), key = S.keys[sig] || newKey();
    S.keys[sig] = key;
    const r = await call('POST', '/api/v1/act', Object.assign({}, body, { idem_key: key }));
    if (r.status !== 0 && r.status < 500) delete S.keys[sig];
    // 同一件後來換成別的也成了:之前不確定的那一次不再重送,不然會回當時的答案(18992 b3ced842d N1)
    if (r.ok) for (const k of Object.keys(S.keys)) { const o = JSON.parse(k); if (o.type === body.type && o.item === body.item && o.cell === body.cell) delete S.keys[k]; }
    return r;
  }
  // 好幾件一件一件送;回成了幾件、第一個不成的
  async function each(list, one) {
    let n = 0, bad = null;
    for (const x of list) { const r = await one(x); if (r.ok) n++; else if (!bad) bad = r; if (r.code === 'offline') break; }
    return { n, bad };
  }
  async function act(list, one, done) {
    if (S.acting) return;
    S.acting = true; S.msg = ''; draw();
    const id = S.id;
    let r;
    try { r = await each(list, one); } finally { S.acting = false; }
    if (S.id === id) { // 送的時候打開了另一項:這一句不是它的
      S.msg = !r.bad ? done : list.length === 1 ? whyOf(r.bad) : fill(W.part, { n: r.n, m: list.length - r.n, why: whyOf(r.bad) }) + (r.bad.half ? ' ' + fill(W.half, r.bad.half) : '');
      if (!r.bad) { S.ask = null; S.why = ''; }
    }
    draw();
    await load();
    document.dispatchEvent(new CustomEvent('dfw:did'));
  }
  const isBy = (t, seat) => !!t.tester && !t.tester.gone && t.tester.seat === seat; // 已經是它在測:不再送
  const byOther = (t, seat) => !!t.tester && !t.tester.gone && t.tester.seat !== seat;
  const name = (item, seat) => post({ type: 'dev_flow_item_assign', item, role: 'tester', seat });
  const assign = (tasks, seat) => act(tasks.filter((t) => !isBy(t, seat)), (t) => name(t.id, seat), tasks.length > 1 ? fill(W.assigned, { n: tasks.length }) : W.assigned_one);
  // 組隊那裡開好一位,要它測這一項:小項就是它底下每個要測的任務。已經有人測的不換:換人會把測到一半的位子和你按過的「可以」一起拿掉,要換在這一塊換
  async function nameAll(item, seat) {
    const r = await call('GET', testersUrl(item)), tasks = r.ok ? arr(r.body.tasks) : [];
    if (!tasks.length) return r.ok ? { ok: false, status: 409, code: 'nothing_to_test' } : r;
    const kept = tasks.filter((t) => byOther(t, seat)).length;
    if (kept === tasks.length) return { ok: false, status: 409, code: 'all_tested' };
    const out = await each(tasks.filter((t) => !t.tester || t.tester.gone), (t) => name(t.id, seat));
    return out.bad || { ok: true, status: 200, code: '', kept };
  }
  const word = (t, c, why, undo) => {
    const b = { type: 'dev_flow_cell_not_run', item: t.id, cell: String(c.cell), why, undo };
    if (t.step) b.step = t.step;
    return post(b);
  };
  // 一個任務的每一個還能不跑的格:做完一格,任務可能往前走了,下一格照新讀到的送
  async function leaveTask(t, why) {
    let at = t, n = 0, missed = false;
    const keys = arr(t.cells).filter((c) => c.can === 'leave').map((c) => c.cell);
    const bad = (r) => (n ? Object.assign({}, r, { half: { name: String(t.name || ''), n, m: keys.length - n } }) : r); // 前面的格已經標了,不能說整個沒做
    for (const key of keys) {
      const c = arr(at.cells).find((x) => x.cell === key && x.can === 'leave');
      if (c) {
        const r = await word(at, c, why, false);
        if (!r.ok) return bad(r);
        n++;
      } else missed = true; // 讀的時候這一格已經不能標了:沒有送,不算做了
      if (key === keys[keys.length - 1]) break;
      const r = await call('GET', testersUrl(t.id));
      if (!r.ok) return bad(r);
      at = obj(arr(r.body.tasks)[0]);
    }
    return missed ? bad({ ok: false, status: 409, code: 'step_moved' }) : { ok: true, status: 200, code: '' };
  }
  function sure() {
    const a = S.ask, why = S.why.trim(), tasks = arr(obj(S.got).tasks);
    if (!a) return;
    if (!why) { S.msg = W.why_need; draw(); return; }
    if (!a.task) { act(leaving(tasks), (t) => leaveTask(t, why), W.left_done); return; }
    const t = tasks.find((x) => x.id === a.task), c = t && arr(t.cells).find((x) => x.cell === a.cell);
    if (!c || c.can !== a.can) { S.ask = null; S.msg = W.e_moved; draw(); return; } // 寫字的時候任務走了
    act([t], () => word(t, c, why, false), W.left_done);
  }
  const back = (t, c) => act([t], () => word(t, c, '', true), W.run_done);

  // ── 畫 ──
  const leaving = (tasks) => tasks.filter((t) => arr(t.cells).some((c) => c.can === 'leave'));
  const nameOf = (id) => (!S.names ? W.unread : S.names[id] || (S.names[id] === '' ? W.someone : W.unread)); // 沒有名字和讀不到是兩回事(R25)
  function ask(task, cell, can, last) { S.ask = { task, cell, can }; S.why = String(last || ''); S.msg = ''; draw(); const x = $('dfTeWhy'); if (x) x.focus(); }
  function askBox() {
    const box = el('div', 'dfcnf'), bs = el('div', 'dfbtns'), x = el('textarea', 'dfin'), l = el('label', 'dfat', W.why);
    l.htmlFor = x.id = 'dfTeWhy'; x.rows = 2; x.maxLength = 500; x.value = S.why; x.disabled = S.acting;
    x.addEventListener('input', () => { S.why = x.value; });
    bs.appendChild(btn('sure', W.sure, sure, 'g')); bs.appendChild(btn('cancel', W.cancel, () => { S.ask = null; S.why = ''; S.msg = ''; draw(); }));
    for (const e of [l, x, bs]) box.appendChild(e);
    return box;
  }
  function waitsWord(w) {
    if (w.for === 'busy') {
      const b = obj(w.before), k = b.asks ? 'q_asks' : 'q_busy';
      return b.name ? fill(W[k], { name: b.name }) : W[k + '_else'];
    }
    return { nobody: W.q_nobody, gone: W.q_nobody, too_many: W.q_too_many, failed: W.q_failed, turn: W.q_turn }[w.for] || '';
  }
  function cellBox(t, c) {
    const li = el('div', 'dfteC'), left = typeof c.left_out === 'string';
    li.appendChild(el('span', 'dfnm', String(c.name || '') || W.cell));
    if (left) li.appendChild(el('span', 'dfat', fill(W.left, { why: c.left_out })));
    const k = t.id + ':' + c.cell, here = S.ask && S.ask.task === t.id && S.ask.cell === c.cell;
    if (here) { li.appendChild(askBox()); return li; }
    if (c.can === 'leave' || c.can === 'go_on') li.appendChild(btn(k, W[c.can], () => ask(t.id, c.cell, c.can, c.last_why)));
    else if (c.can === 'run') li.appendChild(btn(k, W.run, () => back(t, c)));
    else if (left && !t.over) li.appendChild(el('p', 'dfat', W.late)); // 驗收過、先不做的:那裡沒有「不對」可按
    return li;
  }
  function taskBox(t, alone) {
    const box = el('div', 'dfcnbox'), by = obj(t.tester), w = obj(t.waits);
    if (!alone) { // 選的人寫或審其中一個時,別的那幾個還是可以一個一個請它測
      const h = el('div', 'dfithead');
      h.appendChild(el('span', 'dfnm', String(t.name || ''))); h.appendChild(btn('only:' + t.id, W.only, () => open(t.id)));
      box.appendChild(h);
    }
    box.appendChild(el('p', 'dfat', by.seat ? fill(by.gone ? W.is_gone : W.is, { name: nameOf(by.seat) }) : W.is_none));
    const say = waitsWord(w);
    if (say) box.appendChild(el('p', 'dfat gold', say));
    if (Number(t.behind) > 0) box.appendChild(el('p', 'dfat gold', fill(W.behind, { n: Number(t.behind) })));
    for (const c of arr(t.cells)) box.appendChild(cellBox(t, c));
    return box;
  }
  function pickBox(tasks, seats) {
    const box = el('div', 'dfcnf');
    if (!seats.length) {
      box.appendChild(el('p', 'dfat', W.nobody));
      box.appendChild(btn('team', W.to_team, () => document.dispatchEvent(new CustomEvent('dfw:at', { detail: { at: 'team' } }))));
      return box;
    }
    const l = el('label', 'dfat', W.pick), sel = el('select', 'dfsel'), todo = S.pick ? tasks.filter((t) => !isBy(t, S.pick)) : tasks, go = btn('assign', tasks.length > 1 ? fill(W.assign, { n: todo.length }) : W.assign_one, () => assign(tasks, S.pick), 'g');
    l.htmlFor = sel.id = 'dfTePick'; sel.disabled = S.acting;
    sel.appendChild(el('option', '', W.pick_first)); sel.childNodes[0].value = '';
    for (const s of seats) {
      const no = Array.isArray(s.not) && s.not.length > 0, n = Number(s.before) || 0;
      const brand = window.dfHelp ? window.dfHelp.brand(s) : String(s.brand || '');
      const o = el('option', '', [nameOf(s.seat), brand, no ? W.not_it : s.unheard ? W.unheard : n ? fill(W.before, { n }) : ''].filter(Boolean).join(' · '));
      o.value = s.seat; o.disabled = no || !!s.unheard; o.selected = s.seat === S.pick; sel.appendChild(o);
    }
    sel.addEventListener('change', () => { S.pick = sel.value; draw(); });
    const it = seats.find((s) => s.seat === S.pick && !s.unheard && !(Array.isArray(s.not) && s.not.length));
    go.disabled = S.acting || !it || !todo.length;
    box.appendChild(l); box.appendChild(sel);
    const has = obj(it && it.has);
    if (has.item || has.elsewhere) box.appendChild(el('p', 'dfat gold', has.item ? fill(W.has, { name: String(has.name || '') }) : W.has_else));
    box.appendChild(el('p', 'dfat', W.warn_tools)); box.appendChild(el('p', 'dfat', W.warn_writer));
    const taken = it ? todo.filter((t) => byOther(t, S.pick)) : [], free = todo.filter((t) => !byOther(t, S.pick)), who = new Set(taken.map((t) => t.tester.seat));
    if (it && !todo.length) box.appendChild(el('p', 'dfat', W.its));
    // 換掉正在測的人之前先說:測到一半的和按過的「可以」都不算了(afb95 b3ced842d L1)
    if (taken.length) box.appendChild(el('p', 'dfat gold', who.size === 1 && tasks.length === 1 ? fill(W.swap_one, { name: nameOf(taken[0].tester.seat) }) : fill(W.swap, { n: taken.length })));
    const bs = el('div', 'dfbtns'); bs.appendChild(go); box.appendChild(bs);
    if (taken.length && free.length) bs.appendChild(btn('free', fill(W.free, { n: free.length }), () => assign(free, S.pick)));
    return box;
  }
  function draw() {
    const box = $('dfTest');
    box.hidden = !S.id;
    if (document.hidden || !S.id) return;
    const sig = JSON.stringify([S.id, S.got, S.bad, S.names, S.pick, S.ask, S.msg, S.acting]);
    if (sig === S.drawn) return; // 一樣不重畫:正打著的字、正按著的鈕不動
    S.drawn = sig;
    const at = document.activeElement, was = at && box.contains(at) ? at.id || at.getAttribute('data-k') : '', caret = at && at.id === 'dfTeWhy' ? [at.selectionStart, at.selectionEnd] : null;
    box.textContent = '';
    const top = el('div', 'dfithead'), tasks = arr(obj(S.got).tasks), head = (window.dfName && window.dfName(S.id)) || '';
    top.appendChild(el('span', 'dfnm', [W.head, head].filter(Boolean).join(' · ')));
    top.appendChild(btn('fold', W.fold, close));
    box.appendChild(top);
    if (!S.got) box.appendChild(el('p', 'dfat', S.bad ? W.e_read : W.reading));
    else if (!tasks.length) box.appendChild(el('p', 'dfat', W.none));
    else {
      box.appendChild(pickBox(tasks, arr(S.got.seats)));
      const some = leaving(tasks);
      if (some.length > 1) box.appendChild(S.ask && !S.ask.task ? askBox() : btn('all', fill(W.leave_all, { n: some.length }), () => ask('', '', 'leave', '')));
      for (const t of tasks) box.appendChild(taskBox(t, tasks.length === 1));
    }
    const m = el('p', 'dfmsg', S.msg); m.setAttribute('role', 'status'); m.hidden = !S.msg; box.appendChild(m);
    const to = was && Array.from(box.querySelectorAll('button,select,textarea')).find((e) => (e.id || e.getAttribute('data-k')) === was);
    if (to) { to.focus({ preventScroll: true }); if (caret) to.setSelectionRange(caret[0], caret[1]); }
    if (S.land && (S.got || S.bad)) { S.land = false; box.scrollIntoView({ block: 'nearest' }); const f = $('dfTePick') || box.querySelector('button'); if (f) f.focus({ preventScroll: true }); }
  }
  function close() { Object.assign(S, { id: '', got: null, bad: false, pick: '', ask: null, why: '', msg: '', drawn: '' }); const b = $('dfTest'); b.textContent = ''; b.hidden = true; }
  // 打開那一項的這一塊:從「等你」的去看、正在自己格子裡的那一列、卡片的站點來
  function open(id) {
    if (!id) return;
    if (id !== S.id) close();
    S.id = String(id); S.land = true; S.drawn = '';
    document.dispatchEvent(new CustomEvent('dfw:uncard'));
    document.dispatchEvent(new CustomEvent('dfw:at', { detail: { at: 'dev', fold: 'wait' } }));
    draw(); load();
  }
  window.dfTesters = { open, nameAll, warn: [W.warn_tools, W.warn_writer] }; // warn:組隊選「測」也寫這兩句

  document.addEventListener('dfw:open', close);
  document.addEventListener('dfw:close', close);
  document.addEventListener('dfw:event', (ev) => {
    const blk = String(ev.detail || '');
    if (S.id && !S.acting && /^data:/m.test(blk) && EVENTS.some((t) => blk.includes('"type":"' + t + '"'))) load();
  });
  document.addEventListener('dfw:items', () => { if (S.id && !S.acting) load(); }); // 組隊那裡指定了、樹有變:指定沒有事件(別的分頁指定的,要這一頁有別的動靜才看得到)
  document.addEventListener('visibilitychange', () => { if (!document.hidden && S.id) { draw(); load(); } });
})();
