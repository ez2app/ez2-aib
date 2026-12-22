// AI 開發流程:每個 AI 走到哪(dev-flow.html「開發」那一站的一段;FLOW 3.3.7 做法 r3 甲)。
// 規矩:
//   1. 誰在做、該做什麼、在等什麼,全是 AIB 算的(GET /api/v1/dev-flow/projects/{id}/seats),這裡只排順序、換成一句話;名字另讀 GET /api/v1/seats?all=1(收掉的也有名字)。
//      寫只有一種:「再叫一次」 POST /api/v1/act {type:'dev_flow_call_again', seat, idem_key}(叫它的信沒寄出去的那一位)。
//   2. 收著不讀:外框的 'dfw:seen' 說這一段看得到(seats)才讀,外框重讀過(fresh)才重讀。不輪詢、不計時(R2、R15、R16);藏起來不讀不畫。
//   3. 讀不到就寫讀不到,不留舊的、不寫 0(R25)。在別的專案的只寫「在別的專案」;有單要審的不寫成沒在做事。名字讀不到不寫成沒有名字。
//   4. 名稱是別人的字:一律 textContent。畫面不出現內部名字(R23);字四語(R22),同 docs/i18n/GLOSSARY-aib2.json 的 ui.devflow.seats.*;等你的那幾種用外框同一組字(window.dfKind)。
'use strict';
(() => {
  const KEY = 'aib.page_credential'; // 同 dev-flow.js:配對交換頁存在這個分頁的 sessionStorage
  const W_ALL = {
    'zh-TW': { head: '每個 AI 走到哪', all: '一共 {n} 位', none: '這個專案還沒有派 AI。', reading: '讀取中…', e_read: '讀不到每個 AI 走到哪。收起來再打開會再讀一次,其他的照常可以用。', e_judge: 'AIB 現在判斷不出誰該做什麼。收起來再打開會再讀一次,其他的照常可以用。', someone: '沒有名字的 AI', unread: '讀不到名字', unnamed: '還有 {n} 件讀不到名字', s_working: '在做', s_waiting: '在等', s_waiting_back: '停過,等它回來', s_waiting_callback: '中斷了,等你叫它回來', s_interrupted: '外掛關著,先停', s_wait_resource: '等空間', unknown: '在等,原因這一版看不懂', idle: '沒有在做事', elsewhere: '在別的專案', gone: '已收掉', removed: '已拿掉,還沒結束', reviews: '有 {n} 件要審', d_claim: '該領任務', d_done: '該交完成單', d_review: '該再看一次自己的', d_cell_report: '該回報自己的格子', d_receipt_ask: '該去要收據', d_lookback: '該寫回頭看', w_needs: '等要先做完的那一項', w_review: '等別的 AI 審', w_tester: '等測的 AI', w_receipt: '等收據', w_space: '等磁碟空間', y_rollback_running: '等退回做完', y_no_copy_of_its_own: '它沒有自己的資料夾,要換一位寫', since: '{at} 起', before: '前面已做 {d}', est: '估 {d}', go: '去看', call: '去工作區叫它', untold: '還沒叫到它', u_not_a_letter: '這一件的編號 AIB 認不得,再叫也沒用,要更新 AIB', u_mode: '它的權限不能收信,要換一位', u_other: '信沒送進去', again: '再叫一次', againing: '正在叫…', again_ok: '叫到了,它開始做就會顯示', again_no: '還是沒叫到', again_bad: '沒送成,請再按一次', held: '在等你按「再叫一次」', u_was_off: '專案功能關掉過,重新打開後不會自己叫它接著做', u_old: '這個專案很久沒有動靜,所以沒有自己叫它', u_not_known: '不確定它收到了沒有,所以沒有自己再叫', again_wait: '已經排進去了,它一啟動或做完手上這一段就會收到', again_had: '它早就收到了,沒有再寄第二次', again_none: '現在沒有要叫它做的事', again_unread: '這次讀不到它該做什麼,請再按一次', i_no_place: '在排隊,還沒有位子', i_no_place_d: '同時最多 {max} 位,現在都在用。關掉一位用不到的,它就會自己開始', i_not_running: '停著,沒有開始', i_not_running_d: '有事等它做。把它開起來,它就會接著做', to_open: '去看開著的 AI', to_start: '去把它開起來', s_resting: '停下來了，還沒交', s_resting_d: '它這一輪說完了，任務還沒交。到它的對話問一句「做到哪了」，它就會繼續。' },
    'en': { head: 'Where each AI is', all: '{n} in all', none: 'No AI is assigned to this project yet.', reading: 'Reading…', e_read: 'Could not read where each AI is. Fold and open this again to retry; everything else still works.', e_judge: 'AIB cannot tell right now who is to do what. Fold and open this again to retry; everything else still works.', someone: 'An AI with no name', unread: 'Name could not be read', unnamed: '{n} more whose name could not be read', s_working: 'Working', s_waiting: 'Waiting', s_waiting_back: 'Stopped; waiting for it to be back', s_waiting_callback: 'Cut off; waiting for you to call it back', s_interrupted: 'Paused: the plugin is off', s_wait_resource: 'Waiting for space', unknown: 'Waiting, for a reason this version does not know', idle: 'Nothing to do', elsewhere: 'In another project', gone: 'Put away', removed: 'Taken off, not finished yet', reviews: '{n} to review', d_claim: 'To take its task', d_done: 'To hand in its work', d_review: 'To look at its own work again', d_cell_report: 'To report on your own cell', d_receipt_ask: 'To ask for a test receipt', d_lookback: 'To write its look back', w_needs: 'Waiting for what is needed first', w_review: 'Waiting for another AI to review', w_tester: 'Waiting for the AI that tests it', w_receipt: 'Waiting for a test receipt', w_space: 'Waiting for disk space', y_rollback_running: 'Waiting for the rollback to finish', y_no_copy_of_its_own: 'It has no folder of its own; choose another writer', since: 'since {at}', before: '{d} worked before', est: 'estimated {d}', go: 'Show me', call: 'Call it in the workspace', untold: 'Not told yet', u_not_a_letter: 'AIB does not know this task’s number; calling again will not help. Update AIB', u_mode: 'Its permissions do not let it take messages; choose another AI', u_other: 'The message did not get through', again: 'Call again', againing: 'Calling…', again_ok: 'Told. It will show here once it starts', again_no: 'Still not told', again_bad: 'Not sent; press again', held: 'Waiting for you to press “Call again”', u_was_off: 'Projects was turned off. After it is turned back on, AIB does not call it by itself', u_old: 'Nothing has happened in this project for a long time, so AIB did not call it by itself', u_not_known: 'It is not known whether it got the message, so AIB did not call it again by itself', again_wait: 'The message is waiting. It gets it when it starts or finishes what it is doing', again_had: 'It already has the message; it was not sent twice', again_none: 'There is nothing to call it for now', again_unread: 'What it is to do could not be read this time; press again', i_no_place: 'Waiting for a place', i_no_place_d: 'At most {max} at once, and all are in use. Close one you do not need and this one starts by itself', i_not_running: 'Stopped; it has not begun', i_not_running_d: 'There is work for it. Start it and it goes on', to_open: 'See the open AIs', to_start: 'Go and start it', s_resting: 'Stopped before handing in', s_resting_d: 'It ended its turn without handing in. Ask “How far are you?” in its conversation and it goes on.' },
    'ja': { head: '各 AI の進み具合', all: '全部で {n} 人', none: 'このプロジェクトにはまだ AI が割り当てられていません。', reading: '読み込み中…', e_read: '各 AI の進み具合を読み取れません。たたんでもう一度開くと読み直します。ほかは通常どおり使えます。', e_judge: 'だれが何をするべきか、いま AIB には判断できません。たたんでもう一度開くと読み直します。ほかは通常どおり使えます。', someone: '名前のない AI', unread: '名前を読み取れません', unnamed: '名前を読み取れないものがあと {n} 件', s_working: '作業中', s_waiting: '待機中', s_waiting_back: '一度止まり、戻るのを待っています', s_waiting_callback: '中断しました。あなたが呼び戻すのを待っています', s_interrupted: 'プラグインがオフのため停止中', s_wait_resource: '空き待ち', unknown: '待機中(理由はこの版では分かりません)', idle: 'いまは作業なし', elsewhere: '別のプロジェクトにいます', gone: '片付け済み', removed: '担当から外れましたが、まだ終わっていません', reviews: 'レビュー待ち {n} 件', d_claim: 'タスクを受け取る番', d_done: '完了票を出す番', d_review: '自分の分を見直す番', d_cell_report: '自分のマスを報告する番', d_receipt_ask: 'テストのレシートを頼む番', d_lookback: '振り返りを書く番', w_needs: '先に必要な項目を待っています', w_review: 'ほかの AI のレビュー待ち', w_tester: 'テストする AI を待っています', w_receipt: 'テストのレシート待ち', w_space: 'ディスクの空き待ち', y_rollback_running: '巻き戻しが終わるのを待っています', y_no_copy_of_its_own: '自分のフォルダーがありません。書く AI を替えてください', since: '{at} から', before: 'これまでに {d} 作業', est: '見積もり {d}', go: '見る', call: 'ワークスペースで呼ぶ', untold: 'まだ伝わっていません', u_not_a_letter: 'この項目の番号を AIB が認識できません。もう一度呼んでも届かないので、AIB を更新してください', u_mode: '権限の都合でメッセージを受け取れません。別の AI に替えてください', u_other: 'メッセージが届きませんでした', again: 'もう一度呼ぶ', againing: '呼んでいます…', again_ok: '伝わりました。作業を始めるとここに表示されます', again_no: 'まだ伝わっていません', again_bad: '送信できませんでした。もう一度押してください', held: '「もう一度呼ぶ」が押されるのを待っています', u_was_off: 'プロジェクト機能が一度オフになりました。オンに戻しても、自動では呼びません', u_old: 'このプロジェクトは長い間動きがなかったため、自動では呼びませんでした', u_not_known: '届いたかどうか分からないため、自動ではもう一度呼びませんでした', again_wait: 'メッセージは待機中です。起動するか、今の作業が終わると届きます', again_had: 'すでに届いています。二度は送っていません', again_none: '今は呼ぶ用件がありません', again_unread: '今回は、何をするのかを読み取れませんでした。もう一度押してください', i_no_place: '空きを待っています', i_no_place_d: '同時に動かせるのは {max} 人までで、すべて使用中です。使わない AI を閉じると自動で始まります', i_not_running: '止まっていて、まだ始めていません', i_not_running_d: '待っている作業があります。起動すると続きを始めます', to_open: '動いている AI を見る', to_start: '起動しに行く', s_resting: '提出しないまま止まっています', s_resting_d: 'この回の返事は終わりましたが、まだ提出していません。会話で「どこまで進んだ？」と聞くと続けます。' },
    'ko': { head: 'AI마다 어디까지 왔나', all: '모두 {n}명', none: '이 프로젝트에는 아직 배정된 AI가 없습니다.', reading: '읽는 중…', e_read: 'AI마다 어디까지 왔는지 읽지 못했습니다. 접었다가 다시 열면 다시 읽습니다. 나머지는 그대로 쓸 수 있습니다.', e_judge: '누가 무엇을 해야 하는지 지금 AIB가 판단하지 못합니다. 접었다가 다시 열면 다시 읽습니다. 나머지는 그대로 쓸 수 있습니다.', someone: '이름 없는 AI', unread: '이름을 읽지 못함', unnamed: '이름을 읽지 못한 것이 {n}건 더 있음', s_working: '작업 중', s_waiting: '대기 중', s_waiting_back: '멈췄다가 돌아오기를 기다리는 중', s_waiting_callback: '중단됨. 당신이 다시 부르기를 기다립니다', s_interrupted: '플러그인이 꺼져 있어 멈춤', s_wait_resource: '공간을 기다리는 중', unknown: '대기 중(이유는 이 버전에서 알 수 없음)', idle: '지금은 할 일 없음', elsewhere: '다른 프로젝트에 있음', gone: '정리됨', removed: '담당에서 빠졌지만 아직 끝나지 않음', reviews: '검토할 것 {n}건', d_claim: '작업을 받을 차례', d_done: '완료표를 낼 차례', d_review: '자기 것을 다시 볼 차례', d_cell_report: '자기 칸을 보고할 차례', d_receipt_ask: '테스트 영수증을 요청할 차례', d_lookback: '돌아보기를 쓸 차례', w_needs: '먼저 필요한 항목을 기다리는 중', w_review: '다른 AI의 검토를 기다리는 중', w_tester: '테스트할 AI를 기다립니다', w_receipt: '테스트 영수증을 기다리는 중', w_space: '디스크 공간을 기다리는 중', y_rollback_running: '되돌리기가 끝나기를 기다리는 중', y_no_copy_of_its_own: '자기 폴더가 없습니다. 작성할 AI를 바꾸세요', since: '{at}부터', before: '앞서 {d} 작업', est: '예상 {d}', go: '보기', call: '작업 공간에서 부르기', untold: '아직 전달되지 않음', u_not_a_letter: 'AIB가 이 항목의 번호를 알지 못합니다. 다시 불러도 소용없으니 AIB를 업데이트하세요', u_mode: '권한 때문에 메시지를 받을 수 없습니다. 다른 AI로 바꾸세요', u_other: '메시지가 전달되지 않았습니다', again: '다시 부르기', againing: '부르는 중…', again_ok: '전달되었습니다. 시작하면 여기에 표시됩니다', again_no: '여전히 전달되지 않음', again_bad: '보내지 못했습니다. 다시 누르세요', held: '“다시 부르기”를 누르기를 기다립니다', u_was_off: '프로젝트 기능이 꺼진 적이 있습니다. 다시 켜도 AIB가 스스로 부르지 않습니다', u_old: '이 프로젝트는 오랫동안 움직임이 없어서 AIB가 스스로 부르지 않았습니다', u_not_known: '받았는지 알 수 없어서 AIB가 스스로 다시 부르지 않았습니다', again_wait: '메시지가 대기 중입니다. 시작하거나 지금 하는 일을 마치면 받습니다', again_had: '이미 받았습니다. 두 번 보내지 않았습니다', again_none: '지금은 부를 일이 없습니다', again_unread: '이번에는 무엇을 해야 하는지 읽지 못했습니다. 다시 누르세요', i_no_place: '자리를 기다리는 중', i_no_place_d: '동시에 최대 {max}명이며 모두 사용 중입니다. 필요 없는 AI를 닫으면 스스로 시작합니다', i_not_running: '멈춰 있어 시작하지 않았습니다', i_not_running_d: '기다리는 일이 있습니다. 시작하면 이어서 합니다', to_open: '열려 있는 AI 보기', to_start: '시작하러 가기', s_resting: '제출 전에 멈춤', s_resting_d: '이번 답은 끝났지만 아직 제출하지 않았습니다. 대화에서 “어디까지 했어?”라고 물으면 이어서 합니다.' },
  };
  const lang = (() => { try { const v = localStorage.getItem('aib.ws.lang'); if (/^(zh-TW|en|ja|ko)$/.test(v)) return v; } catch (e) { /* 讀不到就看瀏覽器 */ } const l = String((navigator.languages && navigator.languages[0]) || navigator.language || '').toLowerCase(); return /^zh/.test(l) ? 'zh-TW' : /^ja/.test(l) ? 'ja' : /^ko/.test(l) ? 'ko' : /^en/.test(l) ? 'en' : 'zh-TW'; })();
  const W = W_ALL[lang];
  const $ = (id) => document.getElementById(id);
  const own = (o, k) => Object.prototype.hasOwnProperty.call(o, k);
  const fill = (t, o) => String(t).replace(/\{(\w+)\}/g, (m, k) => (k in o ? String(o[k]) : m));
  function el(tag, cls, text) { const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e; }
  function btn(text, cls, fn) { const b = el('button', cls, text); b.type = 'button'; b.addEventListener('click', fn); return b; }
  function tell(type, detail) { document.dispatchEvent(new CustomEvent(type, { detail })); }
  async function read(path) {
    let t = '';
    try { t = sessionStorage.getItem(KEY) || ''; } catch (e) { /* 沒有憑證:當作讀不到 */ }
    if (!t) return { code: 0, body: null };
    try {
      const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
      const r = await fetch(path, { headers: tabH({ Accept: 'application/json', Authorization: 'Bearer ' + t }), cache: 'no-store', credentials: 'omit' });
      return { code: r.status, body: r.ok ? await r.json() : null };
    } catch (e) { return { code: 0, body: null }; }
  }

  async function act(body) {
    let t = '';
    try { t = sessionStorage.getItem(KEY) || ''; } catch (e) { /* 沒有憑證 */ }
    if (!t) return null;
    try {
      const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h);
      const r = await fetch('/api/v1/act', { method: 'POST', headers: tabH({ 'Content-Type': 'application/json', Accept: 'application/json', Authorization: 'Bearer ' + t }), body: JSON.stringify(body), cache: 'no-store', credentials: 'omit' });
      return r.ok ? await r.json() : null;
    } catch (e) { return null; }
  }
  const newKey = () => Array.from(crypto.getRandomValues(new Uint8Array(16)), (b) => b.toString(16).padStart(2, '0')).join('');

  // on:這一段看得到;got:讀到的那幾列(null:還沒讀或讀不到);bad:讀不到的那一句;names:席 → 名字('' 沒取名字,null 讀不到);ask:打開後還沒重讀名字;rev:哪一位的「要審」攤開著;calling:正在再叫的那一位;called:席 → 再叫之後的那一句
  const S = { id: '', on: false, got: null, bad: '', names: {}, ask: true, rev: '', busy: false, again: false, drawn: '', calling: '', called: {} };

  // ── 一列:先說最要緊的那一句,其餘放後面 ──
  // 順序:等你 → 在做 → 停了 → 輪到它 → 等別的 → 沒有事(做法第 8 點)
  const YOU = 0, WORK = 1, STOP = 2, TURN = 3, WAIT = 4, NONE = 5;
  const DOT = ['waiting', 'working', 'idle', 'working', 'idle', 'idle'];
  const NOT_YOURS = ['rollback_running']; // AIB 自己會做完,沒有你要按的
  const word = (k) => (own(W, k) ? W[k] : '');
  function whyWord(why) { return (window.dfKind && window.dfKind(why)) || word('y_' + why) || W.unknown; }
  const HELD = { was_off: 'u_was_off', old: 'u_old' }; // AIB 自己不寄、等人按的
  const IDLE = { no_place: 'i_no_place', not_running: 'i_not_running' }; // 排不到位子、停著
  function mainOf(r) {
    const st = r.state ? String(r.state) : '', waits = r.waits ? String(r.waits) : '';
    if (st === 'waiting_callback') return [YOU, W.s_waiting_callback];
    if (r.untold) return [YOU, own(HELD, String(r.untold)) ? W.held : W.untold]; // 派了任務,叫它的信沒寄出去:它不會自己開始
    if (own(IDLE, String(r.idle))) return [YOU, W[IDLE[r.idle]]]; // 有事要做卻沒在跑:叫了也不會開始
    if (st === 'working') return r.resting ? [YOU, W.s_resting] : [WORK, W.s_working]; // 任務在手上、可是沒有在做:不寫「在做」
    if (waits === 'person') return [NOT_YOURS.includes(String(r.why)) ? WAIT : YOU, whyWord(String(r.why || ''))];
    if (r.gone) return [STOP, W.gone];
    if (st === 'waiting_back' || st === 'interrupted' || st === 'wait_resource') return [STOP, W['s_' + st]];
    if (r.do) return [TURN, word('d_' + r.do) || W.unknown];
    if (waits) return [WAIT, word('w_' + waits) || W.unknown];
    if (st) return [WAIT, st === 'waiting' ? W.s_waiting : W.unknown];
    if (r.elsewhere) return [WAIT, W.elsewhere];
    const n = reviewsOf(r);
    return n ? [TURN, ''] : [NONE, W.idle]; // 只有要審的:那顆鈕自己就是那一句
  }
  const reviewsOf = (r) => { const n = r.reviews ? Number(r.reviews.n) : 0; return Number.isInteger(n) && n > 0 ? n : 0; };
  function moreOf(r, main) {
    const all = [r.do ? word('d_' + r.do) : '', r.gone ? W.gone : '', r.removed ? W.removed : ''];
    return all.filter((t) => t && t !== main);
  }
  function timeOf(r) {
    const H = window.dfHelp, out = [];
    if (!H) return '';
    if (r.since && H.short(r.since)) out.push(fill(W.since, { at: H.short(r.since) }));
    if (Number(r.worked_ms) > 0) out.push(fill(W.before, { d: H.dur(r.worked_ms) })); // 只有做事的時間,不含等待和中斷,才能和估的並排
    if (Number(r.est_min) > 0) out.push(fill(W.est, { d: H.dur(r.est_min * 60000) }));
    return out.join(' · ');
  }
  // 為什麼沒叫到:不認得的代碼只說信沒送進去(R23)
  const NO_INPUT = ['seat_mode_takes_no_input', 'origin_not_allowed', 'safe_cannot_send_to_dgrs'];
  const untoldWhy = (r) => (!r.untold ? '' : own(HELD, String(r.untold)) ? W[HELD[r.untold]] : r.untold === 'internal' ? W.u_not_known : r.untold === 'not_a_letter' ? W.u_not_a_letter : NO_INPUT.includes(String(r.untold)) ? W.u_mode : W.u_other);
  const idleWhy = (r) => (r.resting ? W.s_resting_d : !own(IDLE, String(r.idle)) ? '' : r.idle === 'no_place' ? (Number(S.max) > 0 ? fill(W.i_no_place_d, { max: S.max }) : '') : W.i_not_running_d);
  // 按完說的是真的發生的事(複核 B2):寄了、排著、早就有了、沒有要叫的、讀不到,各一句
  const saidOf = (v) => (!v ? W.again_bad : Number(v.left) > 0 ? W.again_no : Number(v.queued) > 0 ? W.again_wait : Number(v.sent) > 0 ? W.again_ok : v.judged === false ? W.again_unread : Number(v.before) > 0 ? W.again_had : W.again_none);
  async function callAgain(seat) {
    if (S.calling) return;
    S.calling = seat; delete S.called[seat]; draw();
    const id = S.id, v = await act({ type: 'dev_flow_call_again', seat, idem_key: newKey() });
    S.calling = '';
    if (S.id !== id) return;
    S.called[seat] = saidOf(v);
    draw(); load();
  }
  const nameOf = (id) => S.names[id] || (S.names[id] === '' ? W.someone : W.unread); // 沒有名字和讀不到是兩回事(R25)
  const toReview = (r) => (S.rev === r.seat && Array.isArray(r.reviews.items) ? r.reviews.items.map((id) => [id, (window.dfName && window.dfName(id)) || '']) : null);
  const brandOf = (r) => (r.brand && window.dfHelp ? window.dfHelp.brand(r) : '');
  const cellOf = (r) => (r.cell && window.dfHelp ? window.dfHelp.cell(r.cell) : '');
  // 等你、AIB 沒說是哪一項的:那一種只有一件就寫那一項(aeb5c ede5d241e L3)
  const oneOf = (r) => { const id = r.why && !r.item && window.dfWaitOne ? window.dfWaitOne(r.why) : '', name = id && window.dfName ? window.dfName(id) : ''; return name ? [id, name] : null; };
  function lines() {
    const all = S.got.map((r) => { const [rank, main] = mainOf(r); return { r, rank, main, one: rank === YOU ? oneOf(r) : null, more: moreOf(r, main), n: reviewsOf(r), open: reviewsOf(r) ? toReview(r) : null, name: nameOf(r.seat), brand: brandOf(r), cell: cellOf(r), time: timeOf(r), why: untoldWhy(r) || idleWhy(r), calling: S.calling === r.seat, called: S.called[r.seat] || '' }; });
    return [YOU, WORK, STOP, TURN, WAIT, NONE].flatMap((k) => all.filter((x) => x.rank === k)); // 同一類照 AIB 給的順序
  }
  function rowOf(x) {
    const li = el('li', 'dfrow dfse'), who = el('div', 'dfsew'), is = el('div', 'dfses'), what = el('div', 'dfsei'), r = x.r;
    const dot = el('span', 'dfdot ' + DOT[x.rank]); dot.setAttribute('aria-hidden', 'true');
    who.appendChild(dot); who.appendChild(el('span', 'dfnm', x.name));
    if (x.brand) who.appendChild(el('span', 'dfai', x.brand));
    li.dataset.seat = String(r.seat);
    if (x.main) is.appendChild(el('span', x.rank === YOU ? 'dfsem gold' : 'dfsem', x.main));
    if (x.n) { // 要審的是哪幾件:點了攤開在這一列下面
      const b = btn(fill(W.reviews, { n: x.n }), 'dfser', () => { S.rev = x.open ? '' : r.seat; draw(); });
      b.setAttribute('aria-expanded', x.open ? 'true' : 'false'); is.appendChild(b);
    }
    for (const t of x.more.concat(x.why, x.called)) if (t) is.appendChild(el('span', 'dfst', t));
    if (r.item) what.appendChild(btn(String(r.item_name || ''), 'dfseo', () => tell('dfw:open-card', { id: r.item }))); // 這顆鈕鋪滿整列:點哪裡都是開卡片
    else if (x.one) what.appendChild(btn(x.one[1], 'dfseo', () => tell('dfw:open-card', { id: x.one[0] })));
    if (x.cell) what.appendChild(el('span', 'dfst', x.cell));
    if (x.time) what.appendChild(el('span', 'dfat', x.time));
    for (const e of [who, is, what]) li.appendChild(e);
    if (x.rank === YOU && r.state === 'waiting_callback') {
      const a = el('a', 'k', W.call); a.setAttribute('href', './#seat=' + encodeURIComponent(String(r.seat))); li.appendChild(a);
    } else if (r.untold) {
      const b = btn(x.calling ? W.againing : W.again, 'k g', () => callAgain(String(r.seat))); b.disabled = x.calling; li.appendChild(b);
    } else if (r.resting) { // 去它的對話問一句,它就接著做
      const a = el('a', 'k g', W.call); a.setAttribute('href', './#seat=' + encodeURIComponent(String(r.seat))); li.appendChild(a);
    } else if (own(IDLE, String(r.idle))) { // 這一頁沒有開關 AI 的鈕:帶去工作區
      const a = el('a', 'k g', r.idle === 'no_place' ? W.to_open : W.to_start); a.setAttribute('href', r.idle === 'no_place' ? './' : './#seat=' + encodeURIComponent(String(r.seat))); li.appendChild(a);
    } else if (x.rank === YOU) li.appendChild(btn(W.go, 'k g', () => tell('dfw:lead', { kind: String(r.why || ''), item: r.item || '' })));
    if (x.open) {
      const of = el('div', 'dfsev');
      for (const [id, name] of x.open) if (name) of.appendChild(btn(name, 'k', () => tell('dfw:open-card', { id })));
      const left = x.open.filter((y) => !y[1]).length;
      if (left) of.appendChild(el('span', 'dfat', fill(W.unnamed, { n: left })));
      li.appendChild(of);
    }
    return li;
  }
  const keysOf = (li) => Array.from(li.querySelectorAll('button')).concat(Array.from(li.querySelectorAll('a')));
  function draw() {
    if (document.hidden || !S.id || !S.on) return;
    const all = S.got ? lines() : [], note = S.bad || (!S.got ? W.reading : all.length ? fill(W.all, { n: all.length }) + (all.some((x) => S.names[x.r.seat] === undefined) ? ' · ' + W.unread : '') : W.none);
    const sig = JSON.stringify([note, all]);
    if (sig === S.drawn) return; // 一樣不重畫:正按著的鈕不會掉焦點
    S.drawn = sig;
    $('dfSeatsNote').textContent = note;
    const box = $('dfSeats'), at = document.activeElement, li = at && Array.from(box.childNodes).find((e) => e.contains(at)); // 鍵盤停在哪一位的第幾顆鈕,重畫後放回去
    const was = li && li.dataset.seat, nth = li ? keysOf(li).indexOf(at) : -1;
    box.textContent = '';
    for (const x of all) box.appendChild(rowOf(x));
    const now = li && Array.from(box.childNodes).find((e) => e.dataset.seat === was), to = now && keysOf(now)[nth];
    if (to) to.focus({ preventScroll: true });
  }

  async function load() {
    if (document.hidden || !S.id || !S.on) return;
    if (S.busy) { S.again = true; return; }
    S.busy = true;
    const id = S.id;
    try {
      const a = await read('/api/v1/dev-flow/projects/' + encodeURIComponent(id) + '/seats');
      if (S.id !== id) return; // 讀的時候換了專案
      const rows = a.body && Array.isArray(a.body.seats) ? a.body.seats.filter((r) => r && typeof r === 'object') : null;
      if (rows && rows.length && (S.ask || rows.some((r) => !own(S.names, r.seat)))) { // 打開後第一次、有不認得的才讀名字:改過名的看得到,讀到為止,不是每個事件都讀
        const n = await read('/api/v1/seats?all=1');
        if (S.id !== id) return;
        const list = n.body && Array.isArray(n.body.seats) ? n.body.seats : null;
        S.names = {}; S.ask = !list;
        for (const r of list ? rows : []) S.names[r.seat] = null; // 讀到了、裡面沒有這一位:不再一直問
        for (const x of list || []) if (x && typeof x.seat_id === 'string') S.names[x.seat_id] = window.dfSeat(x);
      }
      S.max = (rows && a.body && a.body.places && Number(a.body.places.max)) || 0;
      S.got = rows; S.bad = rows ? '' : a.code === 503 ? W.e_judge : W.e_read;
      draw();
    } finally {
      S.busy = false;
      if (S.again) { S.again = false; load(); }
    }
  }

  function reset(id) { Object.assign(S, { id, on: false, got: null, bad: '', rev: '', drawn: '', calling: '', called: {} }); $('dfSeats').textContent = ''; $('dfSeatsNote').textContent = ''; }
  document.addEventListener('dfw:open', (ev) => reset(String((ev.detail && ev.detail.id) || '')));
  document.addEventListener('dfw:close', () => reset(''));
  document.addEventListener('dfw:seen', (ev) => {
    const d = ev.detail || {}, was = S.on;
    S.on = d.seats === true;
    if (!S.on) return;
    if (!was) { S.got = null; S.bad = ''; S.ask = true; draw(); } // 剛打開:先說讀取中,不拿上次的充數
    if (!was || d.fresh) load();
  });
  document.addEventListener('dfw:words', draw); // 格子的名字讀到了
  $('dfSeatsHead').textContent = W.head;
})();
