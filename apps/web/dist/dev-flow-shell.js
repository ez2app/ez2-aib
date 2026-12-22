// AI 開發流程:六站的外框(dev-flow.html 打開一個專案後的右邊;FLOW 3.3.5 做法 r1、r2、r3、r3a、r3b)。
// 規矩:
//   1. 一次只看一站;流程規章是右上一顆鈕。這裡只藏自己的 .dfpan 和收合的 .dffx,不碰區塊自己的 hidden(18992 M2)。
//   2. 停在哪一站、做到哪一站、等你幾件,都是 AIB 算的(GET /api/v1/dev-flow/projects/{id}/waiting);打開專案時決定一次,之後不替人換站。
//   3. 第 5、6 站與流程規章的段先收著;有「等你」的那一段自己打開,真人收起來後,有新的才再開。不替人收:裡面可能有還沒送出的字。
//   4. 讀不到就寫讀不到,不寫 0(R25)。不輪詢(R2、R15、R16):打開專案、流程的事件、自己做完一件事、回到前景時讀,一串只讀一次;藏起來不讀不畫。
//   5. 名稱是別人的字:一律 textContent。畫面不出現內部名字(R23);字四語(R22),同 docs/i18n/GLOSSARY-aib2.json 的 ui.devflow.shell.*。
'use strict';
(() => {
  const KEY = 'aib.page_credential'; // 同 dev-flow.js:配對交換頁存在這個分頁的 sessionStorage
  const KEEP = 'aib.devflow.shell'; // localStorage:每個專案 {o: 真人打開的段, s: 真人收起來時在等的那幾件};只有代號,不記名字
  const KEEP_MAX = 30; // 記最近的幾個專案
  const STATIONS = ['talk', 'draft', 'split', 'team', 'dev', 'done'];
  const RULES = 'rules';
  // 哪一站的「等你」在哪一段裡看得到那顆鈕
  const FOLD_OF = { dev: 'wait', rules: 'cells' };
  // 這幾種在同一段裡本來就有自己的一列和鈕(dev-flow-four.js、dev-flow-custom.js),不再列一次
  const OWN_ROW = ['small_grown', 'usage_limit', 'usage_80', 'rollback_stopped', 'council_waiting', 'guard'];
  // 按「去看」到哪裡:here 在這一段打開那一項的驗收或組隊;side 左邊的樹;其餘是站、段、裡面哪一塊
  const GO = {
    accept: { here: 'accept' }, answer: { here: 'accept' },
    assign_writer: { here: 'team' }, assign_reviewers: { here: 'team' }, assign_tester: { here: 'test' }, receipt_owner: { at: 'dev', fold: 'wait', box: 'dfCuIn' }, receipt: { at: 'dev', fold: 'wait', box: 'dfCuIn' }, merge_not_here: { here: 'team', also: { at: 'split', box: 'dfSplitTree', off: 'needs' } }, cannot_merge: { here: 'team' }, copy_off_old_folder: { here: 'team' }, take_off_writer: { here: 'team' },
    agree: { here: 'side' },
    not_told: { at: 'dev', fold: 'seats', box: 'dfSeats', seat: true }, // 那一位的列上有原因和「再叫一次」
    no_place: { at: 'dev', fold: 'seats', box: 'dfSeats', seat: true }, not_running: { at: 'dev', fold: 'seats', box: 'dfSeats', seat: true }, // 有事做卻沒在跑:列上有去哪裡處理
    how_to_test: { at: 'split', box: 'dfSplitTree' }, // 拆解那一站的那個小項,鈕在它的列上
    merge: { at: 'dev', fold: 'prog', box: 'dfProgRows' }, space: { at: 'dev', fold: 'prog', box: 'dfProgRows' },
    put_aside: { at: 'split', box: 'dfAside', off: 'back' }, needs_empty: { at: 'split', box: 'dfTreeRows' }, needs_round: { at: 'split', box: 'dfSplitTree', off: 'of' },
  };
  const W_ALL = {
    'zh-TW': { st_talk: '討論', st_draft: '草稿', st_split: '拆解', st_team: '總結與組隊', st_dev: '開發', st_done: '完成', stations: '這個專案的六站', rules: '流程規章', was: '做完了', now: '現在做到這裡', n: '等你 {n}', none: '沒有等你的事。', bad: '讀不到現在有哪些事在等你。其他的照常可以用。', empty: '這一站現在沒有東西。', go: '去看', since: '{at} 起', count: '{n} 項', zero: '沒有', project: '這個專案', k_accept: '等你驗收', k_answer: '等你說對不對', k_agree: '等你同意新任務', k_merge: '等你按合回', k_merge_not_here: '要用它的 AI 拿不到:換人寫,或拿掉「要先有」', k_cannot_merge: '合不進這個專案,要換一位寫', k_of_a_later_aib: '要更新 AIB 才認得這一件', k_copy_off_old_folder: '用的是以前的資料夾,要換一位寫', k_assign_writer: '要選哪一位 AI 來寫', k_assign_reviewers: '審的 AI 不夠,要再選', k_assign_tester: '還沒選測的 AI,要選一位', k_receipt_owner: '收據等你按指紋', k_receipt: '收據沒跑成或不夠用,要不要再要一次', k_put_aside: '先不做,但還佔著那位 AI', k_take_off_writer: '換了人,但舊的那位還佔著', k_needs_round: '「要先有」繞成一圈,要拿掉一條', k_needs_empty: '別項要先有它,但它底下沒有任務', k_space: '等磁碟空間超過一天,要你再看一次', k_other: '有一件事等你', sum_busy: '{n} 位在做', sum_you: '{n} 件等你', sum_back: '{n} 位等你叫回', k_not_told: '這位 AI 還沒收到任務,可以再叫一次', k_no_place: '這位 AI 在排隊,等別位停下來才會開始', k_not_running: '這位 AI 停著,把它開起來才會接著做', k_how_to_test: '確認怎麼試' },
    'en': { st_talk: 'Talk', st_draft: 'Draft', st_split: 'Breakdown', st_team: 'Summary and team', st_dev: 'Development', st_done: 'Done', stations: 'The six stages of this project', rules: 'Flow rules', was: 'finished', now: 'the work is here now', n: '{n} for you', none: 'Nothing is waiting for you.', bad: 'Could not read what is waiting for you. Everything else still works.', empty: 'There is nothing at this stage yet.', go: 'Show me', since: 'since {at}', count: '{n} items', zero: 'none', project: 'This project', k_accept: 'Waiting for you to accept it', k_answer: 'Waiting for you to say if it is right', k_agree: 'A new task waits for your agreement', k_merge: 'Waiting for you to merge it', k_merge_not_here: 'It cannot reach the AI that needs it: choose another writer, or take the need off', k_cannot_merge: 'It cannot be merged into this project; choose another writer', k_of_a_later_aib: 'Update AIB to see what this one is', k_copy_off_old_folder: 'It works in the earlier folder; choose another writer', k_assign_writer: 'Choose an AI to write it', k_assign_reviewers: 'Not enough AIs to review it; choose more', k_assign_tester: 'Choose an AI to test it', k_receipt_owner: 'A test receipt waits for your fingerprint', k_receipt: 'The test receipt did not come or is not enough: ask for it again?', k_put_aside: 'Set to not now, but it still holds its AI', k_take_off_writer: 'Another AI was chosen, but the earlier one still holds it', k_needs_round: 'The “needs first” links go round in a circle; remove one', k_needs_empty: 'Another item needs this first, but it has no task', k_space: 'Waiting over a day for disk space; look again', k_other: 'Something waits for you', sum_busy: '{n} working', sum_you: '{n} for you to do', sum_back: '{n} for you to call back', k_not_told: 'This AI has not been told of its task; you can call it again', k_no_place: 'This AI waits for a place; it starts when another one stops', k_not_running: 'This AI is stopped; start it and it goes on', k_how_to_test: 'Confirm how to test' },
    'ja': { st_talk: '話し合い', st_draft: '下書き', st_split: '分解', st_team: 'まとめとチーム', st_dev: '開発', st_done: '完了', stations: 'このプロジェクトの 6 つの段階', rules: 'フロー規則', was: '完了済み', now: 'いまここまで進んでいます', n: 'あなた待ち {n}', none: 'あなたを待っているものはありません。', bad: 'いま何があなたを待っているか読み取れません。ほかは通常どおり使えます。', empty: 'この段階にはまだ何もありません。', go: '見る', since: '{at} から', count: '{n} 件', zero: 'なし', project: 'このプロジェクト', k_accept: 'あなたの検収待ち', k_answer: '正しいかどうか、あなたの返事待ち', k_agree: '新しいタスクの同意待ち', k_merge: 'あなたがマージを押すのを待っています', k_merge_not_here: '必要としている AI に届きません。書く AI を替えるか、「先に必要」を外してください', k_cannot_merge: 'このプロジェクトにマージできません。書く AI を替えてください', k_of_a_later_aib: 'AIB を更新しないと内容が分からない項目です', k_copy_off_old_folder: '以前のフォルダーで作業しています。書く AI を替えてください', k_assign_writer: '書く AI を選んでください', k_assign_reviewers: 'レビューする AI が足りません。追加で選んでください', k_assign_tester: 'テストする AI を選んでください', k_receipt_owner: 'テストのレシートが指紋を待っています', k_receipt: 'テストのレシートが得られないか足りません。もう一度頼みますか', k_put_aside: '後回しですが、AI がまだ抱えています', k_take_off_writer: '担当を替えましたが、前の AI がまだ抱えています', k_needs_round: '「先に必要」が輪になっています。1 つ外してください', k_needs_empty: 'ほかの項目が先に必要としていますが、タスクがありません', k_space: 'ディスクの空きを 1 日以上待っています。もう一度確認してください', k_other: 'あなたを待っていることがあります', sum_busy: '{n} 人が作業中', sum_you: 'あなた待ち {n} 件', sum_back: '呼び戻し待ち {n} 人', k_not_told: 'この AI にはまだタスクが伝わっていません。もう一度呼べます', k_no_place: 'この AI は空き待ちです。ほかの AI が止まると始まります', k_not_running: 'この AI は止まっています。起動すると続きを始めます', k_how_to_test: '試し方を確認' },
    'ko': { st_talk: '논의', st_draft: '초안', st_split: '분해', st_team: '요약과 팀', st_dev: '개발', st_done: '완료', stations: '이 프로젝트의 여섯 단계', rules: '흐름 규칙', was: '끝남', now: '지금 여기까지 진행됨', n: '당신 대기 {n}', none: '당신을 기다리는 일이 없습니다.', bad: '지금 무엇이 당신을 기다리는지 읽지 못했습니다. 나머지는 그대로 쓸 수 있습니다.', empty: '이 단계에는 아직 아무것도 없습니다.', go: '보기', since: '{at}부터', count: '{n}개', zero: '없음', project: '이 프로젝트', k_accept: '당신의 검수 대기', k_answer: '맞는지 당신의 답 대기', k_agree: '새 작업 동의 대기', k_merge: '병합 버튼을 누르기를 기다림', k_merge_not_here: '필요한 AI에게 전달되지 않습니다. 작성할 AI를 바꾸거나 \'먼저 필요\'를 해제하세요', k_cannot_merge: '이 프로젝트에 병합할 수 없습니다. 작성할 AI를 바꾸세요', k_of_a_later_aib: 'AIB를 업데이트해야 알 수 있는 항목입니다', k_copy_off_old_folder: '이전 폴더에서 작업 중입니다. 작성할 AI를 바꾸세요', k_assign_writer: '작성할 AI를 고르세요', k_assign_reviewers: '검토할 AI가 모자랍니다. 더 고르세요', k_assign_tester: '테스트할 AI를 고르세요', k_receipt_owner: '테스트 영수증이 지문을 기다립니다', k_receipt: '테스트 영수증이 없거나 모자랍니다. 다시 요청할까요', k_put_aside: '나중에 하기로 했지만 아직 AI를 잡고 있습니다', k_take_off_writer: '담당을 바꿨지만 이전 AI가 아직 잡고 있습니다', k_needs_round: '‘먼저 필요’가 고리로 이어졌습니다. 하나를 빼세요', k_needs_empty: '다른 항목이 먼저 필요로 하지만 작업이 없습니다', k_space: '디스크 공간을 하루 넘게 기다렸습니다. 다시 확인하세요', k_other: '당신을 기다리는 일이 있습니다', sum_busy: '{n}명 작업 중', sum_you: '당신을 기다리는 일 {n}건', sum_back: '다시 부르기를 기다리는 AI {n}명', k_not_told: '이 AI는 아직 작업을 전달받지 못했습니다. 다시 부를 수 있습니다', k_no_place: '이 AI는 자리를 기다립니다. 다른 AI가 멈추면 시작합니다', k_not_running: '이 AI는 멈춰 있습니다. 시작하면 이어서 합니다', k_how_to_test: '시험 방법 확인' },
  };
  const lang = (() => { try { const v = localStorage.getItem('aib.ws.lang'); if (/^(zh-TW|en|ja|ko)$/.test(v)) return v; } catch (e) { /* 讀不到就看瀏覽器 */ } const l = String((navigator.languages && navigator.languages[0]) || navigator.language || '').toLowerCase(); return /^zh/.test(l) ? 'zh-TW' : /^ja/.test(l) ? 'ja' : /^ko/.test(l) ? 'ko' : /^en/.test(l) ? 'en' : 'zh-TW'; })();
  const W = W_ALL[lang];
  const $ = (id) => document.getElementById(id);
  const own = (o, k) => Object.prototype.hasOwnProperty.call(o, k);
  const fill = (t, o) => String(t).replace(/\{(\w+)\}/g, (m, k) => (k in o ? String(o[k]) : m));
  const arr = (v) => (Array.isArray(v) ? v : []);
  function el(tag, cls, text) { const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e; }
  function btn(text, fn, cls) { const b = el('button', 'k' + (cls ? ' ' + cls : ''), text); b.type = 'button'; b.addEventListener('click', fn); return b; }
  function put(e, text) { if (e.textContent !== text) e.textContent = text; } // 一樣就不動:下面的觀察者才會停
  function token() { try { return sessionStorage.getItem(KEY) || ''; } catch (e) { return ''; } }
  async function read(path) {
    const t = token();
    if (!t) return null;
    try {
      const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
      const r = await fetch(path, { headers: tabH({ Accept: 'application/json', Authorization: 'Bearer ' + t }), cache: 'no-store', credentials: 'omit' });
      const j = r.ok ? await r.json() : null;
      return j && typeof j === 'object' ? j : null;
    } catch (e) { return null; }
  }

  // at:看的那一站;now:AIB 說做到哪一站;set:停在哪一站決定過了;picked:真人點過站了;got:讀到的那一份(null:讀不到或還沒讀);open:開著的段;mine:真人打開的;shut:收起來時在等的
  // walked:AIB 說開發之前真的做過的站(null:還沒讀或讀不到,一站都不標做完)
  const S = { id: '', at: '', now: '', walked: null, set: false, picked: false, asked: false, got: null, open: {}, mine: {}, shut: [], busy: false, again: false, t: 0 };
  const pans = () => Array.from(document.querySelectorAll('.dfpan'));
  const folds = () => Array.from(document.querySelectorAll('.dffd'));
  const waits = () => arr(S.got && S.got.waiting).filter((w) => w && typeof w === 'object');
  const sigOf = (w) => [w.kind, w.item || '', w.id || ''].join(':');
  const whenAt = (t) => { const d = new Date(String(t || '')); return isNaN(d.getTime()) ? '' : d.toLocaleString(lang, { month: 'numeric', day: 'numeric', hour: '2-digit', minute: '2-digit' }); };

  // ── 記住打開過哪幾段(這台瀏覽器,每個專案分開)──
  function kept() { try { const v = JSON.parse(localStorage.getItem(KEEP) || 'null'); return v && typeof v === 'object' && !Array.isArray(v) ? v : {}; } catch (e) { return {}; } }
  function keep() {
    const all = kept();
    delete all[S.id];
    const ids = Object.keys(all).slice(-(KEEP_MAX - 1)), next = {};
    for (const k of ids) next[k] = all[k];
    next[S.id] = { o: Object.keys(S.mine).filter((k) => S.mine[k]), s: S.shut.slice(0, 200) };
    try { localStorage.setItem(KEEP, JSON.stringify(next)); } catch (e) { /* 存不了:這一次照樣用 */ }
  }

  // ── 段 ──
  function setFold(key, on) {
    S.open[key] = on;
    for (const f of folds()) {
      if (f.dataset.fold !== key) continue;
      const b = f.querySelector('.dffb');
      b.setAttribute('aria-expanded', on ? 'true' : 'false');
      f.querySelector('.dffx').hidden = !on; // 用 hidden:收著的 Tab 走不進去(aeb5c r3 L5)
    }
  }
  function press(key) {
    const on = !S.open[key];
    S.mine[key] = on;
    const at = Object.keys(FOLD_OF).find((k) => FOLD_OF[k] === key);
    const here = waits().filter((w) => w.station === at).map(sigOf);
    S.shut = S.shut.filter((s) => !here.includes(s)).concat(on ? [] : here);
    setFold(key, on); keep(); seen();
  }
  // 有「等你」的段自己打開;真人收起來時就在等的那幾件不算新的
  function openWaits() {
    const all = waits();
    S.shut = S.shut.filter((s) => all.some((w) => sigOf(w) === s)); // 做完的忘掉:同一件再來一次算新的
    for (const at of Object.keys(FOLD_OF)) if (!S.open[FOLD_OF[at]] && all.some((w) => w.station === at && !S.shut.includes(sigOf(w)))) setFold(FOLD_OF[at], true);
  }

  // ── 站 ──
  function go(at) { S.at = at; seen(); draw(); }
  // 逐項讀的那兩段(進度、卡在資源上)看得到才讀(L5)
  // rules:流程規章那一頁開著哪幾塊(dev-flow.js、dev-flow-rules.js 照它決定讀不讀;2.1.4);seats:「每個 AI 走到哪」看不看得到;fresh:等你的剛重讀過,它也該重讀(3.3.7)
  function seen(fresh) { document.dispatchEvent(new CustomEvent('dfw:seen', { detail: { items: S.at === 'dev' && !!(S.open.prog || S.open.res), seats: S.at === 'dev' && !!S.open.seats, rules: S.at === RULES ? Object.keys(S.open).filter((k) => S.open[k]) : [], fresh: fresh === true } })); }
  function pick(at) { S.picked = true; go(at); }
  const countAt = (at) => { const n = S.got && S.got.n && typeof S.got.n === 'object' ? Number(S.got.n[at]) : 0; return Number.isInteger(n) && n > 0 ? n : 0; };
  function drawStations() {
    const list = $('dfStations'), now = STATIONS.indexOf(S.now), busy = S.got && Number(S.got.working) > 0;
    if (!list.childNodes.length) {
      for (const at of STATIONS) {
        const li = el('li', 'dfst1'), b = el('button', 'dfstb'); b.type = 'button'; b.dataset.at = at;
        const dot = el('span', 'dfdot'); dot.setAttribute('aria-hidden', 'true');
        b.appendChild(dot); b.appendChild(el('span', 'dfstw', W['st_' + at])); b.appendChild(el('span', 'dfwn')); b.appendChild(el('span', 'dfvh'));
        b.addEventListener('click', () => pick(at));
        li.appendChild(b); list.appendChild(li);
      }
    }
    Array.from(list.childNodes).forEach((li, i) => {
      const b = li.childNodes[0], at = STATIONS[i], n = countAt(at), [dot, , badge, said] = Array.from(b.childNodes);
      const been = i < STATIONS.indexOf('dev') ? arr(S.walked).includes(at) : true; // 沒做過的站不說做完(手加的專案沒有討論、草稿)
      const how = now < 0 ? 'idle' : i < now || S.now === 'done' ? (been ? 'done' : 'idle') : i === now ? 'working' : 'idle';
      li.className = 'dfst1 ' + how;
      dot.className = 'dfdot ' + how + (how === 'working' && busy ? ' live' : ''); // 沒有 AI 在做就不動
      b.className = 'dfstb' + (S.at === at ? ' on' : '');
      if (S.at === at) b.setAttribute('aria-current', 'step'); else b.removeAttribute('aria-current');
      badge.hidden = !n; put(badge, n ? fill(W.n, { n }) : '');
      put(said, how === 'done' ? W.was : how === 'working' ? W.now : '');
    });
    const r = countAt(RULES), g = $('dfRulesN');
    g.hidden = !r; put(g, r ? fill(W.n, { n: r }) : '');
    $('dfRulesGo').setAttribute('aria-pressed', S.at === RULES ? 'true' : 'false');
  }
  function draw() {
    if (document.hidden || !S.id) return;
    for (const p of pans()) p.hidden = p.dataset.at !== S.at;
    drawStations(); drawWaits(); sums(); marks(); flows();
    const m = $('dfShMsg'), bad = S.asked && !S.got;
    m.hidden = !bad; put(m, bad ? W.bad : '');
  }

  // ── 粒子(r2a):畫的與停的都是 graph.js 那一支;從第一站流到正在做的那一站,左邊收起來的那一排也一樣。沒有 AI 在做就不放 ──
  const FLOW = {};
  const busyNow = () => !!S.got && Number(S.got.working) > 0;
  function flow(id, pts) {
    const host = $(id), on = pts.length > 1;
    host.hidden = !on;
    if (!window.AibGraph || (!on && !FLOW[id])) return;
    const size = [host.clientWidth, host.clientHeight], sig = JSON.stringify([pts, size]);
    const f = FLOW[id] || (FLOW[id] = { sig: '', g: window.AibGraph.create(host, { lang, power: () => read('/api/v1/power') }) });
    if (f.sig === sig) return; // 一樣的線:讓它繼續走,不從頭來
    f.sig = sig;
    f.g.show({ cells: [], layout: { edges: on ? [{ kind: 'ok', lit: true, points: pts }] : [], box: { min: [0, 0], max: size } } }, on);
  }
  function flows() {
    const now = STATIONS.indexOf(S.now), all = Array.from($('dfStations').childNodes), from = all[0], to = all[now];
    const mid = (x) => x.offsetLeft + x.offsetWidth / 2;
    const line = busyNow() && now > 0 && S.now !== 'done' && from.offsetTop === to.offsetTop; // 窄畫面排成兩排:沒有一條線可走
    flow('dfStnFlow', line ? [[mid(from), 18], [mid(to), 18]] : []);
    const mini = $('dfMini'), kids = mini.hidden ? [] : Array.from(mini.childNodes), top = kids[0];
    const at = kids.filter((x) => x.dataset && x.dataset.live).pop(); // 一列裡最下面那個有人在做的:小項先於它上面的大項
    const down = busyNow() && at && at.offsetTop > top.clientHeight; // 窄畫面橫著排:不放
    flow('dfMiniFlow', down ? [[mid(at), top.clientHeight], [mid(at), at.offsetTop + at.offsetHeight / 2]] : []);
    $('dfSide').dataset.live = busyNow() ? '1' : '';
  }
  // 收起來的光點:有事等你的,外面多一圈、右上一個數字;任務沒有點,算在它上面那一個
  function marks() {
    const mini = $('dfMini'), dots = mini.hidden ? [] : Array.from(mini.childNodes).filter((x) => x.dataset && x.dataset.item), n = {};
    for (const w of waits()) {
      const on = (w.item && window.dfUp ? window.dfUp(w.item) : []).find((id) => dots.some((d) => d.dataset.item === id));
      if (on) n[on] = (n[on] || 0) + 1;
    }
    for (const d of dots) {
      const k = n[d.dataset.item] || 0, had = d.querySelector('.dfwn');
      if (!d.dataset.say) d.dataset.say = d.getAttribute('aria-label');
      const b = had || d.appendChild(el('span', 'dfwn'));
      b.hidden = !k; put(b, k ? String(k) : '');
      d.className = d.className.replace(/ wt\b/, '') + (k ? ' wt' : '');
      d.setAttribute('aria-label', d.dataset.say + (k ? ' · ' + fill(W.n, { n: k }) : ''));
    }
  }

  // ── 等你 ──
  const nameOf = (id) => (id && window.dfName ? window.dfName(id) : '');
  function drawWaits() {
    const box = $('dfShWaits'), all = waits().filter((w) => w.station === 'dev');
    const sig = JSON.stringify(all.map((w) => [sigOf(w), w.since, nameOf(w.item)]));
    $('dfShNone').hidden = !S.got || all.length > 0;
    if (box.dataset.drawn === sig) return; // 一樣不重畫:正按著的鈕不會掉焦點
    box.dataset.drawn = sig;
    box.textContent = '';
    for (const w of all.filter((x) => !OWN_ROW.includes(x.kind))) {
      const li = el('li', 'dfrow dfwt');
      li.appendChild(el('span', 'dfnm', nameOf(w.item) || W.project));
      li.appendChild(el('span', 'dfst gold', own(W, 'k_' + w.kind) ? W['k_' + w.kind] : W.k_other)); // 認不得的種類不露代號(R23)
      const at = whenAt(w.since);
      if (at) li.appendChild(el('span', 'dfat', fill(W.since, { at })));
      const g = own(GO, w.kind) ? GO[w.kind] : null; // 這一版不認得的(of_a_later_aib):沒有地方可去,不給鈕
      if (g && (w.item || !g.here)) li.appendChild(btn(W.go, () => lead(w, g), 'g'));
      if (g && g.also) li.appendChild(btn(W['st_' + g.also.at], () => lead(w, g.also)));
      box.appendChild(li);
    }
  }
  // 帶到那一項:區塊讀完會整塊重畫,鈕換了一顆,重畫後焦點再放一次;真人一動手就不再放。捲只捲一次(18992 83027e205 N1)
  // off:要按的那一顆:needs = 拿掉先要有這一項的那條「要先有」,of = 拿掉這一項自己的,back = 加回來;那條或先不做可能記在上層,就近一層一層找(aeb5c 12020eb69 L1、L2)。焦點只放在該按的那顆,沒有就放那一列;列還沒讀到只捲到那一塊(aeb5c 83027e205 M1)
  function land() {
    const a = S.aim;
    if (!a) return;
    const box = $(a.box), at = document.activeElement, find = (q, has) => Array.from(box.querySelectorAll(q)).find(has);
    const ups = a.off && window.dfUp ? window.dfUp(a.item) : [];
    const row = a.seat ? find('[data-seat]', (x) => x.dataset.seat === a.seat) : a.off ? (ups.length ? ups : [a.item]).map((id) => find('[data-' + a.off + ']', (x) => x.dataset[a.off] === id)).find(Boolean) : a.item ? find('[data-item],[data-id]', (x) => (x.dataset.item || x.dataset.id) === a.item) : box;
    if ((row || box).hidden) return;
    const first = a.seen !== (row ? 2 : 1);
    if (first) { a.seen = row ? 2 : 1; (row || box).scrollIntoView({ block: a.box === 'dfHere' ? 'nearest' : 'center' }); }
    if (!row || (at && at !== row && row.contains(at))) return;
    const can = (e, q) => e && Array.from(e.querySelectorAll(q)).find((x) => !x.disabled);
    const b = a.off ? row : a.seat ? can(row, '.g') : a.box === 'dfHere' ? can(row, 'input,select') || can(row, '.g') : a.box === 'dfSideRows' ? can(row.querySelector('.dfq'), '.g') : a.box === 'dfProgRows' ? can(row, '.g') : null;
    const to = b || row;
    if (to === at) return;
    if (to === row && !a.off && !row.hasAttribute('tabindex')) row.setAttribute('tabindex', '-1');
    to.focus({ preventScroll: first });
  }
  function lead(w, g) {
    S.picked = true;
    if (g.here === 'test') { S.aim = null; window.dfTesters.open(w.item); return; } // 誰來測、這次不跑:dev-flow-testers.js 自己打開、自己放焦點
    S.aim = { box: g.here === 'side' ? 'dfSideRows' : g.here ? 'dfHere' : g.box, item: g.here && g.here !== 'side' ? '' : w.item, off: g.off, seat: g.seat ? String(w.seat || '') : '' };
    if (g.here) {
      document.dispatchEvent(new CustomEvent('dfw:here', { detail: { item: w.item, what: g.here } })); // dev-flow.js 打開那一項的那一塊
      land();
      return;
    }
    if (g.fold && !S.open[g.fold]) { S.mine[g.fold] = true; setFold(g.fold, true); keep(); }
    go(g.at);
    land();
  }

  // 「每個 AI 走到哪」裡等你的那一列(3.3.7):剛好對到一件、知道去哪裡,就帶到那顆鈕;不只一件或說不準,打開「等你」讓真人挑
  document.addEventListener('dfw:lead', (ev) => {
    const d = ev.detail || {};
    if (d.kind === 'no_copy_of_its_own') return lead({ item: '' }, { at: 'team', box: 'dfTeam' }); // 「等你」裡沒有這一種:直接帶到換人的地方
    const same = waits().filter((w) => w.kind === d.kind), of = same.filter((w) => w.item === d.item), hit = d.item ? of : same; // 說得出哪一項就只帶到那一項,不拿別項的同一種充數
    const g = hit.length === 1 && own(GO, d.kind) ? GO[d.kind] : null;
    if (g && (hit[0].item || !g.here)) lead(hit[0], g); else lead({ item: '' }, { at: 'dev', fold: 'wait', box: 'dfF_wait' });
  });
  window.dfWaitOne = (k) => { const same = waits().filter((w) => w.kind === k); return same.length === 1 ? String(same[0].item || '') : ''; }; // 這一種只有一件時是哪一項:和「去看」帶到的同一件
  window.dfKind = (k) => (own(W, 'k_' + k) ? W['k_' + k] : ''); // 等你的那幾種:dev-flow-seats.js 用同一組字

  // ── 收著時標題旁的一句:幾項、第一項是哪一項;站裡什麼都沒有時說一聲 ──
  function sumOf(e) {
    if (!/^(OL|UL)$/.test(e.tagName)) return String(e.textContent || '');
    const n = e.children.length;
    if (!n) return W.zero;
    const first = e.children[0].querySelector('.dfnm');
    return fill(W.count, { n }) + (first ? ' · ' + first.textContent : '');
  }
  // 每個 AI 走到哪:不必打開就知道幾位在做、幾件等你(和站上那個數一樣)、幾位中斷了等你叫回;讀不到就不寫,不寫 0
  function seatsSum() {
    if (!S.got) return '';
    const num = (v) => { const n = Number(v); return Number.isInteger(n) && n > 0 ? n : 0; }, you = num(S.got.total), back = num(S.got.call_back);
    return fill(W.sum_busy, { n: num(S.got.working) }) + (you ? ' · ' + fill(W.sum_you, { n: you }) : '') + (back ? ' · ' + fill(W.sum_back, { n: back }) : '');
  }
  function sums() {
    for (const f of folds()) {
      const key = f.dataset.fold, s = f.querySelector('.dffs'), at = Object.keys(FOLD_OF).find((k) => FOLD_OF[k] === key), n = at ? countAt(at) : 0;
      const from = s.dataset.sum ? $(s.dataset.sum) : null;
      const cls = 'dffs' + (n ? ' gold' : '');
      if (s.className !== cls) s.className = cls;
      put(s, key === 'seats' ? seatsSum() : window.dfRules && key in window.dfRules.sums ? window.dfRules.sums[key] : n ? (key === 'wait' ? String(n) : fill(W.n, { n })) : from ? sumOf(from) : '');
    }
    for (const p of pans()) {
      const none = p.querySelector('.dfpane0'), empty = !Array.from(p.children).some((c) => c.tagName === 'SECTION' && !c.hidden);
      if (none.hidden === empty) none.hidden = !empty;
      put(none, empty ? W.empty : '');
    }
  }

  // ── 讀 ──
  async function load() {
    if (document.hidden || !S.id) return; // 藏起來不讀不畫
    if (S.busy) { S.again = true; return; }
    S.busy = true;
    const id = S.id;
    try {
      const b = await read('/api/v1/dev-flow/projects/' + encodeURIComponent(id) + '/waiting');
      if (S.id !== id) return; // 讀的時候換了專案
      S.got = b && Array.isArray(b.waiting) ? b : null; S.asked = true;
      if (b && STATIONS.includes(b.at)) S.now = b.at; // 等你的讀不到時,站還是有
      if (b) S.walked = arr(b.walked); // 同上
      if (S.got) openWaits();
      if (!S.set && !S.picked) S.at = S.now || STATIONS[0]; // 只在打開專案時決定一次,之後不替人換站(L2)
      S.set = S.set || !!S.now;
      seen(true);
      draw();
    } finally {
      S.busy = false;
      if (S.again) { S.again = false; load(); }
    }
  }
  function poke() { clearTimeout(S.t); S.t = setTimeout(load, 250); } // 一串事件只讀一次

  document.addEventListener('dfw:open', (ev) => {
    const id = String((ev.detail && ev.detail.id) || ''), was = kept()[id] || {};
    Object.assign(S, { id, aim: null, at: '', now: '', walked: null, set: false, picked: false, asked: false, got: null, open: {}, mine: {}, shut: arr(was.s).map(String) });
    for (const f of folds()) { const k = f.dataset.fold, on = arr(was.o).includes(k); if (on) S.mine[k] = true; setFold(k, on); }
    for (const p of pans()) p.hidden = true;
    seen();
    $('dfShWaits').dataset.drawn = ''; $('dfShWaits').textContent = '';
    drawStations();
    load();
  });
  document.addEventListener('dfw:close', () => { S.id = ''; S.got = null; S.aim = null; clearTimeout(S.t); flows(); });
  document.addEventListener('dfw:event', (ev) => {
    const blk = String(ev.detail || '');
    if (!S.id || !/^data:/m.test(blk) || !/"type":"(?:dev_flow\.|seat\.merged_back")/.test(blk)) return;
    const of = blk.match(/"project_id":"([^"]*)"/);
    if (!of || of[1] === S.id) poke(); // 沒寫是哪個專案的也讀
  });
  document.addEventListener('dfw:did', () => { if (S.id) poke(); }); // 別支程式的派人、換夾、要先有:沒有事件的,自己做完就讀
  document.addEventListener('dfw:again', () => load()); // 事件串流斷了又接上:斷著時的可能漏了
  document.addEventListener('dfw:items', () => { if (S.id) { drawWaits(); poke(); } }); // 名字讀到了;自己改了樹、派了人也會走到這裡
  document.addEventListener('dfw:side', () => { if (S.id) { marks(); flows(); land(); } }); // 左邊的樹重畫了
  window.addEventListener('resize', () => { if (S.id) flows(); });
  // 流程規章點一格(2.1.4):那幾塊自己打開,不算真人打開的,不記;go:先打開、再捲過去、焦點放標題(18992 L1)
  document.addEventListener('dfw:unfold', (ev) => {
    const d = ev.detail || {};
    if (!S.id) return;
    for (const k of arr(d.keys)) if (!S.open[k]) setFold(k, true);
    seen();
    const f = d.go && folds().find((x) => x.dataset.fold === d.keys[0]);
    if (f) { f.scrollIntoView({ block: 'start' }); f.querySelector('.dffb').focus({ preventScroll: true }); }
  });
  document.addEventListener('dfw:sums', () => { if (S.id) sums(); });
  document.addEventListener('dfw:at', (ev) => { // dev-flow.js 要人看某一站的某一段
    const d = ev.detail || {};
    if (!S.id) return;
    S.picked = true;
    if (d.fold && !S.open[d.fold]) setFold(d.fold, true);
    go(String(d.at));
  });
  // 卡片裡:拆解(要先有、放回、確認怎麼試)與組隊那兩站的動作,關掉卡片帶過去:拆解停在那一項,組隊那一站沒有一項一列,只到那一塊
  document.addEventListener('dfw:acts', (ev) => {
    const d = ev.detail || {}, bar = el('div', 'dfbtns');
    for (const [at, box] of [['split', 'dfSplitTree'], ['team', 'dfSum']]) bar.appendChild(btn(W['st_' + at], () => {
      document.dispatchEvent(new CustomEvent('dfw:uncard'));
      S.aim = { box, item: d.item };
      pick(at); land();
    }));
    d.box.appendChild(bar);
  });
  for (const t of ['pointerdown', 'keydown', 'wheel']) document.addEventListener(t, (ev) => { if (!ev.repeat) S.aim = null; }, { passive: true });
  // 按住 Enter 不算第二次按:焦點換到下一顆,也不會一路按下去(afb95 83027e205 L1)
  document.addEventListener('keydown', (ev) => { if (ev.repeat && ev.key === 'Enter' && ev.target.tagName !== 'TEXTAREA') { ev.preventDefault(); ev.stopPropagation(); } }, true);
  document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });

  for (const f of folds()) f.querySelector('.dffb').addEventListener('click', () => press(f.dataset.fold));
  $('dfRulesGo').addEventListener('click', () => pick(RULES));
  $('dfRulesWord').textContent = W.rules;
  $('dfStations').setAttribute('aria-label', W.stations);
  $('dfShNone').textContent = W.none;
  $('dfDraftHead').textContent = W.st_draft;
  // 區塊自己打開、收起來,清單多一列少一列:標題旁那一句跟著變(不計時、不輪詢)
  new MutationObserver(() => { if (!document.hidden && S.id) { sums(); land(); } }).observe(document.querySelector('.dfpane'), { subtree: true, childList: true, attributes: true, attributeFilter: ['hidden'] });
})();
