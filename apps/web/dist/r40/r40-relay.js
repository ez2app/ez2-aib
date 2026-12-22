// r45 撞上限自動換帳號的倒數卡(b58db 12-17;9ad07 q_c7e4a4cd 派，Andy 定：全自動、不用確認、可跨品牌、倒數 30 秒、換了要有紀錄)
// 形狀(18992 a2ef0895f / 2d52bc2ac,9ad07 q_e4d8a68f 定版):
//   事件 account.relay_countdown {seat, from, to|null, why, ends_at(unix 秒)}
//   動作 relay_choose {seat_id, chose: "now"|"skip"} → {done, seat_id, chose};沒有倒數 409 no_countdown;只給內建頁面
//   事件 account.relay {seat, from_label, to_label, auto, why}:實際換到的帳號以這個為準(可能跟倒數卡上的 to 不同)
//   skip 記在 aibd 帳本，只有真人在那一席動作(傳訊息、自己選帳號)才解除;重開 aibd 也記得
//   (18992 q_ 12-17 五點，fixture RELAY-CARD-FIXTURE-18992-1217 b5e308d773bc0089)
//   事件 account.relay_chosen {seat, chose}(每次 relay_choose 都出)、account.relay_countdown_end {seat, outcome: moving|not_needed}、
//   account.relay_failed {seat, why, auto}(換不成;10 分鐘內不再倒數);relay_choose now 對停著的席(relay_held)也收 =「改成現在換」
//   重開頁面:acct_list 帶 relay_countdown {<seat>: {...}}(進行中，記憶體裡)與 relay_held [<seat>](停著的，帳本裡)讀一次，之後跟事件
// 兩個角色，同一支檔:
//   - 對話頁(chat.html,ws.js 在):收事件 → 每一席對話裡各一行(ws.js seatWin 叫 __r40Relay.rows);整理好的清單交給外框
//   - 外框(shell.html):右下一張卡;一位 =「A 額滿，N 秒後換到 B 接著做」+ 現在就換 / 這次不換;多位 = 合併成一張「N 位 AI 額滿…」可展開、可全部這次不換
// 倒數照 ends_at 算(不本機累加);到時間還沒收到換好 ⇒「換帳號中…」;再過 STUCK_S 秒還沒消息 ⇒ 寫沒換成和下一步(不能沒聲音)
// 不蓋輸入框和停止鈕(擺在它們上面)、不搶焦點(不呼叫 focus)、按鈕都是 <button>;倒數的計時器只在有卡要畫時跑、只重畫數字，不問 aibd
// 不用 MutationObserver、不寫瀏覽器儲存
(function () {
  'use strict';
  const STUCK_S = 120;
  const FAIL_SHOW_S = 600; // 換不成的那張卡留多久(aibd 10 分鐘內不再倒數)
  const WHY = { account_full: '帳號額度用完了', account_payment: '帳號付款有問題', account_login: '帳號登入失效', person_chose: '你選的', turn_hit_limit: '這一輪撞到上限', all_full: '所有帳號都滿了', relayed_recently: '剛換過，10 分鐘內不再換', dgrs_input_off: '這台沒開 dgrs 輸入', seat_busy: '這一席還有信在排', stop_unconfirmed: '沒確認這一席停好了', restart_refused: '重開這一席被擋下' };
  // 帳號換好了、這一席卻沒重新開起來(18992 084bb5d2d1 事件 account.relay_not_started {seat, why, auto, to_label, path}):帳號已經是新的，所以不能寫「沒換成」;
  //   每一種原因寫「為什麼 + 要你做什麼」;表外的 why 照 other。重開的地方 = 左欄「停著的 AI」(r40-stop.js)
  const NS_WHY = {
    waits_for_owner: '這一席要由你來開，AIB 不會自己開。請在左欄「已關閉的 AI」按「再啟動」',
    start_failed: 'AI 程式沒能啟動。請在左欄「已關閉的 AI」按「再啟動」',
    runs_already: '這一席已經在開或在跑了，你不用做什麼',
    other: '請在左欄「已關閉的 AI」按「再啟動」，再開不起來會寫原因',
  };
  const nsWhy = (w) => (Object.prototype.hasOwnProperty.call(NS_WHY, w) ? NS_WHY[w] : NS_WHY.other);
  const nsHead = (x) => (x.why === 'runs_already' ? (x.to ? '帳號換到 ' + x.to + ' 了' : '帳號換好了') : x.to ? '帳號換到 ' + x.to + ' 了，但這一席還沒重新開' : '帳號換好了，但這一席還沒重新開');
  // 要換的時候它手上還有背景工作(18992 479cbb9da3 relay_wait.rs):先不換，等它做完。事件:
  //   account.relay_waits {seat, why, since, cap_at(秒或 null), work {procs, kinds, names}}:why 變了會再來一筆;cap_at = 等到那時開始倒數(那張倒數卡帶 cap:true 與 work,時間到會停掉它的程式);null = 不會自己停掉它
  //   account.relay_wait_end {seat, outcome: moved|forced|freed|changed|gone|skipped}、account.relay_forced {seat, stopped, still_running}(null = 沒讀到)
  const WAIT_WHY = {
    lease_held_or_queued: '它還佔著測試機，或在排隊;用完就換，AIB 不會自己停掉它',
    receipt_in_flight: '它送出的測試還沒有結果;有結果就換，AIB 不會自己停掉它',
    lease_unknown: '讀不到它手上還有沒有工作，先不換;AIB 不會自己停掉它', receipt_unknown: '讀不到它手上還有沒有工作，先不換;AIB 不會自己停掉它', procs_unread: '讀不到它手上還有沒有工作，先不換;AIB 不會自己停掉它',
    held_by_the_person: '你按過這次不換，先等你',
    other: '它手上還有工作，先不換;AIB 不會自己停掉它',
  };
  const namesOf = (w) => { const L = (w && Array.isArray(w.names) ? w.names : []).filter((x) => typeof x === 'string').map(lbl).filter(Boolean).slice(0, 8); return L.join(', ') + (L.length && num(w.kinds) > L.length ? '…' : ''); };
  const listOf = (a) => (Array.isArray(a) ? namesOf({ names: a }) : null); // null = aibd 沒讀到
  const waitWhy = (x) => x.why === 'background_work' && x.cap ? (x.names ? '它的背景工作還在跑(' + x.names + ')，做完就換;最晚 ' + hm(x.cap) + ' 開始倒數，再換' : '它的背景工作還在跑，做完就換;最晚 ' + hm(x.cap) + ' 開始倒數，再換')
    : Object.prototype.hasOwnProperty.call(WAIT_WHY, x.why) ? WAIT_WHY[x.why] : WAIT_WHY.other;
  const WAIT_HEAD = '先不換帳號，等它做完手上的工作';
  // 等到上限那張倒數卡:人不按，它正在跑的程式就會被停掉 ⇒ 一定要寫
  const killWord = (x) => (!x.kill ? '' : x.names ? '它的背景工作還沒做完，換的時候會停掉:' + x.names : '它的背景工作還沒做完，換的時候會停掉它正在跑的程式');
  // 零寬字與雙向控制字(RLO 等)拿掉，不然「A → B」可能顯示成反方向(afb95 REVIEW-r45-relay-cd L1;照 ws.js updPlain)
  const plain = (t) => String(t == null ? '' : t).replace(/[\u061C\u200B-\u200F\u202A-\u202E\u2066-\u2069\uFEFF]/g, '');
  const whyText = (w) => (w && WHY[w]) || plain(w || '').replace(/[\u0000-\u001f\u007f]/g, ' ').slice(0, 80); // 認不得的照原文
  const num = (x) => { const n = Number(x); return Number.isFinite(n) ? n : 0; };
  const lbl = (x) => plain(x).replace(/[\u0000-\u001f\u007f]/g, ' ').slice(0, 40);
  const tsOf = (t) => { const n = Date.parse(t); return Number.isFinite(n) ? n / 1000 : 0; };
  function fresh() { return { cd: {}, wait: {}, held: new Set(), fail: {}, log: [], seen: new Set(), n: 0 }; }
  const keyOf = (e) => String(e.global_seq != null ? e.global_seq : e.event_id || e.id || (e.type + ':' + (e.occurred_at || '') + ':' + JSON.stringify(e.payload || {})));
  // 收一筆事件;有變才回 true
  function keep(st, e) {
    if (!e || typeof e.type !== 'string' || !/^account\.re(lay|sumed$)/.test(e.type)) return false;
    const k = keyOf(e); if (st.seen.has(k)) return false; st.seen.add(k);
    const p = e.payload || {}, seat = String(p.seat || p.seat_id || ''); if (!seat) return false;
    const at = tsOf(e.occurred_at) || Date.now() / 1000, push = (kind, x) => { st.log.push(Object.assign({ seat, at, kind, i: ++st.n }, x)); if (st.log.length > 300) st.log.splice(0, st.log.length - 300); };
    if (e.type === 'account.relay_countdown') {
      const ends = num(p.ends_at); if (!ends) return false;
      const old = st.cd[seat]; if ((old && old.at > at) || (st.wait[seat] && st.wait[seat].at > at)) return false; // 舊的不蓋新的(讀歷史和串流順序不一定)
      st.cd[seat] = { seat, from: lbl(p.from), to: p.to == null ? '' : lbl(p.to), why: String(p.why || ''), ends, at, chose: '', kill: p.cap === true, names: namesOf(p.work), waited: p.cap === true }; st.held.delete(seat); delete st.fail[seat];
      push('cd', { why: String(p.why || ''), from: lbl(p.from), to: p.to == null ? '' : lbl(p.to), secs: Math.max(1, Math.round(ends - at)), kill: p.cap === true, names: namesOf(p.work) });
      return true;
    }
    const c = st.cd[seat], mine = c && c.at <= at; // 這筆是在目前這個倒數之後才發生的
    const w = st.wait[seat], mineW = w && w.at <= at;
    if (e.type === 'account.relay_waits') {
      if (w && w.at > at) return false;
      if (mine) delete st.cd[seat]; delete st.fail[seat]; // 「換帳號中…」收掉:這一次沒有換，在等
      const x = { why: String(p.why || ''), cap: num(p.cap_at), names: namesOf(p.work) };
      st.wait[seat] = Object.assign({ seat, from: '', to: '', at, ends: at, wait: true, chose: '' }, x);
      push('waits', x); return true;
    }
    if (e.type === 'account.relay_wait_end') {
      if (mine) delete st.cd[seat]; if (!mineW && !mine) return false;
      delete st.wait[seat]; if (p.outcome === 'freed' || p.outcome === 'changed') push('waitend', { how: p.outcome }); // 換好、停掉、你按了不換:別的事件已經寫一行
      return true;
    }
    // 原本的帳號可以再用了，aibd 請它接著做(account.resumed {seat, typed});typed:false = 那句沒送進去。按過「這次不換」的也一樣會接
    if (e.type === 'account.resumed') {
      if (mine) delete st.cd[seat]; if (mineW) delete st.wait[seat]; if (st.fail[seat] && st.fail[seat].at <= at) delete st.fail[seat];
      const L = st.log.filter((x) => x.seat === seat && x.at <= at), i = L.map((x) => ['ok', 'resumed', 'nostart', 'notneeded', 'waitend'].includes(x.kind)).lastIndexOf(true), from = L.slice(i + 1).find((x) => ['cd', 'fail', 'waits', 'skip'].includes(x.kind));
      push('resumed', { typed: p.typed !== false, secs: from ? Math.max(0, Math.round(at - from.at)) : 0 });
      return true;
    }
    if (e.type === 'account.relay_forced') { if (st.cd[seat]) st.cd[seat].waited = false; /* 真的停了 ⇒ 沒開起來要看得到紅卡(afb95 L4) */ push('forced', { gone: listOf(p.stopped), still: listOf(p.still_running), unseen: p.stop === 'observed_clean' }); return true; }
    if (mineW && (e.type === 'account.relay' || e.type === 'account.relay_failed' || e.type === 'account.relay_not_started' || (e.type === 'account.relay_chosen' && p.chose === 'skip'))) delete st.wait[seat];
    if (e.type === 'account.relay') {
      if (mine) delete st.cd[seat]; st.held.delete(seat); delete st.fail[seat];
      push('ok', { from: lbl(p.from_label), to: lbl(p.to_label), why: String(p.why || ''), auto: p.auto === true });
      return true;
    }
    if (e.type === 'account.relay_chosen') {
      if (p.chose === 'skip') { if (mine) { delete st.cd[seat]; push('skip', { from: c.from, to: c.to, why: c.why }); } else if (!st.held.has(seat)) push('skip', { from: '' }); st.held.add(seat); return true; }
      if (p.chose === 'now') { if (mine) c.chose = 'now'; else if (st.held.has(seat)) { st.held.delete(seat); push('nowrow', {}); } return true; }
      return false;
    }
    if (e.type === 'account.relay_countdown_end') {
      if (!mine) return false;
      if (p.outcome === 'moving') { c.chose = 'now'; return true; }
      delete st.cd[seat]; push('notneeded', { from: c.from }); return true; // not_needed:帳號空出來了 / 開始了一輪 / 停了
    }
    if (e.type === 'account.relay_failed') {
      if (mine) delete st.cd[seat];
      st.fail[seat] = { seat, from: c ? c.from : '', to: '', why: String(p.why || ''), at, ends: at, fail: true, chose: '' };
      push('fail', { why: String(p.why || '') });
      return true;
    }
    if (e.type === 'account.relay_not_started') {
      if (mine) delete st.cd[seat]; st.held.delete(seat);
      const to = lbl(p.to_label), why = String(p.why || '');
      // 已經在開 / 在跑:對話留一行就好，不跳紅卡;停用帳號那條路(path disabled):停用窗的結果已經寫這一席(r40-acct.js rjNoStart),不再跳第二次(aeb5c L2)
      if (why === 'runs_already' || p.path === 'disabled') delete st.fail[seat];
      else st.fail[seat] = { seat, from: '', to, why, at, ends: at, fail: true, ns: true, chose: '' };
      push('nostart', { to, why });
      return true;
    }
    return false;
  }
  // 頁面這邊按了(或外框告訴的):now ⇒ 換帳號中;skip ⇒ 收卡，對話寫一行「已停」
  function chose(st, seat, how, nowS) {
    const c = st.cd[seat];
    if (how === 'skip' && c) { delete st.cd[seat]; st.held.add(seat); st.log.push({ seat, at: nowS, kind: 'skip', from: c.from, to: c.to, why: c.why, i: ++st.n }); return true; }
    if (how === 'now' && c) { c.chose = 'now'; return true; }
    if (how === 'now' && st.held.has(seat)) { st.held.delete(seat); st.log.push({ seat, at: nowS, kind: 'nowrow', i: ++st.n }); return true; }
    return false;
  }
  // 重開頁面:acct_list 的 relay_countdown / relay_held 讀一次(歷史事件之外的捷徑;不蓋掉事件已經給的)
  function seed(st, r) {
    let ch = false;
    const cds = r && r.relay_countdown && typeof r.relay_countdown === 'object' ? r.relay_countdown : {};
    for (const k of Object.keys(cds)) { const p = cds[k] || {}, seat = String(p.seat || k), ends = num(p.ends_at); if (!/^seat_/.test(seat) || !ends || st.cd[seat]) continue; st.cd[seat] = { seat, from: lbl(p.from), to: p.to == null ? '' : lbl(p.to), why: String(p.why || ''), ends, at: ends - 30, chose: '', kill: p.cap === true, names: namesOf(p.work) }; ch = true; }
    for (const s of Array.isArray(r && r.relay_held) ? r.relay_held : []) if (typeof s === 'string' && /^seat_/.test(s) && !st.held.has(s) && !st.cd[s]) { st.held.add(s); ch = true; }
    return ch;
  }
  // 「還沒重新開」的那幾席:之後真的有一段開起來(還沒結束)就收卡;對話裡那一行是當時的紀錄，留著。有收才回 true
  function settle(st, sessions) {
    let ch = false;
    for (const f of Object.values(st.fail)) if (f.ns && (Array.isArray(sessions) ? sessions : []).some((x) => x && x.seat_id === f.seat && x.ended_at == null && x.state === 'running' && tsOf(x.started_at) > f.at)) { delete st.fail[f.seat]; ch = true; }
    return ch;
  }
  // 一席現在的樣子:cd 倒數中 / going 換帳號中 / stuck 太久沒消息
  function stateOf(c, nowS) {
    if (!c) return '';
    if (c.wait) return 'wait';
    if (c.ns) return 'nostart';
    if (c.fail) return 'fail';
    if (nowS > c.ends + STUCK_S) return 'stuck';
    if (c.chose === 'now' || nowS >= c.ends) return 'going';
    return 'cd';
  }
  // 不是用完，是付款或登入被拒:不寫「額滿」
  const cant = (x) => (x.why === 'account_payment' || x.why === 'account_login' ? ' 不能用，' : ' 額滿，');
  const left = (c, nowS) => Math.max(0, Math.ceil(c.ends - nowS));
  // 一席最多一張:倒數 > 沒換成 / 沒重新開 > 在等工作做完;後兩種只留 FAIL_SHOW_S,之後看對話裡那一行
  function cards(st, nowS) {
    // 等過才到上限的那張:時間到了又被同一個原因擋下(aibd 不再寫事件)⇒ 還在等,不跳「還沒換好」紅卡(aeb5c L1)
    const L = Object.values(st.cd).filter((c) => !(c.waited && nowS > c.ends + STUCK_S)).concat(Object.values(st.fail || {}).filter((f) => nowS - f.at < FAIL_SHOW_S)), has = new Set(L.map((x) => x.seat));
    return L.concat(Object.values(st.wait || {}).filter((x) => !has.has(x.seat) && nowS - x.at < FAIL_SHOW_S));
  }
  // 卡片要畫的:照 ends_at 先到的排前面
  function view(st, nowS) {
    const L = cards(st, nowS).map((c) => Object.assign({}, c, { state: stateOf(c, nowS), left: left(c, nowS) })).sort((a, b) => a.ends - b.ends);
    const cd = L.filter((x) => x.state === 'cd');
    return { list: L, n: L.length, ncd: cd.length, left: cd.length ? Math.min(...cd.map((x) => x.left)) : 0 };
  }
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const hm = (s) => { const d = new Date(s * 1000); return String(d.getHours()).padStart(2, '0') + ':' + String(d.getMinutes()).padStart(2, '0'); };
  // 額度用完之後會怎樣(f = 外框 r40-src.js full();null = 已經恢復、換過了，或這一席沒有停在額度上 ⇒ 不寫以後的事)。
  //   會不會自己接著做照實寫:多帳號接力開著，aibd 才會在恢復後請它接著做;沒開就要人傳一句話
  const dayHm = (s) => { const d = new Date(s * 1000); return (d.toDateString() === new Date().toDateString() ? '' : (d.getMonth() + 1) + '/' + d.getDate() + ' ') + hm(s); };
  const SOON = '多帳號接力打開了，等一下會自己換到別的帳號接著做';
  const cont = (f) => { if (!f || f.why || (f.on !== true && f.on !== false)) return ''; if (f.soon) return SOON;
    if (f.on) return !f.at ? '還不知道幾點恢復，恢復了它會自己接著做' : f.sure ? dayHm(f.at) + ' 恢復，到時候它會自己接著做' : dayHm(f.at) + ' 再試一次，能用了它會自己接著做';
    return !f.at ? '還不知道幾點恢復。恢復後要你傳一句話，它才會接著做' : f.sure ? dayHm(f.at) + ' 恢復。到時候要你傳一句話，它才會接著做' : '大約 ' + dayHm(f.at) + ' 可以再試。到時候要你傳一句話，它才會接著做'; };
  const auto = (x) => !!(x.f && x.f.on === true && !x.f.why); // 不換也會自己接著做
  const NONE_LEFT = '每個帳號都用完了，這次沒有換';
  const lasted = (s) => { const m = Math.round(s / 60), h = Math.floor(m / 60); return !m ? '' : h ? '停了 ' + h + ' 小時 ' + (m % 60) + ' 分' : '停了 ' + m + ' 分鐘'; };
  // 這幾種一行有兩段字，各放一個 span(翻譯表一段一段對;時間也分開，倒數那句除外:它的翻譯本來就帶時間)
  function rowParts(x) {
    if (x.kind === 'cd' && x.kill) return [rowText(Object.assign({}, x, { kill: false })), killWord(x)];
    if (x.kind === 'waits') return [WAIT_HEAD, waitWhy(x)];
    if (x.kind === 'fail' && x.why === 'all_full') return [NONE_LEFT, cont(x.f)].filter(Boolean);
    if (x.kind === 'skip' && auto(x)) return ['這次不換帳號', cont(x.f)];
    if (x.kind === 'skip' && x.past) return ['這次不換帳號'];
    if (x.kind === 'resumed') return x.typed ? ['帳號可以再用了，已經請它接著做', lasted(x.secs)].filter(Boolean) : ['帳號可以再用了，但沒能叫它接著做。請你傳一句話給它'];
    if (x.kind === 'waitend') return [x.how === 'freed' ? '不用換了，原本的帳號空出來了' : '不用等了，這一席的帳號已經變了'];
    if (x.kind === 'forced') {
      if (x.gone === null || x.still === null) return ['換帳號時停了這一席;它的程式有沒有全停，沒有讀到'];
      const a = x.gone ? '換帳號時停掉了它的程式:' + x.gone : x.still ? '換帳號時停了這一席' : '換帳號時停了這一席;它的程式已經自己結束了';
      return [a].concat(x.still ? ['還沒停的:' + x.still + '。它們可能還在寫同一個資料夾'] : [], x.unseen ? ['可能還有 AIB 看不到的程式沒停'] : []);
    }
    return null;
  }
  // 對話裡那一行的字(一席一行;時間由呼叫的人放前面)
  function rowText(x) {
    const P = rowParts(x); if (P) return P.join('。');
    if (x.kind === 'cd') return x.to ? x.from + cant(x) + x.secs + ' 秒後自動換到 ' + x.to + ' 接著做' : x.from + cant(x) + x.secs + ' 秒後自動換到下一個帳號接著做';
    if (x.kind === 'skip') return x.from ? '已停，這位 AI 會等你(' + x.from + ' 額滿，這次不換)' : '已停，這位 AI 會等你';
    if (x.kind === 'ok') return x.why ? '從 ' + (x.from || '原本的帳號') + ' 換到 ' + (x.to || '另一個帳號') + ' · ' + whyText(x.why) : '從 ' + (x.from || '原本的帳號') + ' 換到 ' + (x.to || '另一個帳號');
    if (x.kind === 'nowrow') return '已改成現在換，換好了會在這裡寫一行';
    if (x.kind === 'note') return String(x.text || '');
    if (x.kind === 'notneeded') return '不用換了(帳號空出來了，或這一席已經接著做 / 停了)';
    if (x.kind === 'nostart') return nsHead(x) + ':' + nsWhy(x.why);
    if (x.kind === 'fail') return '沒換成帳號:' + whyText(x.why) + '。10 分鐘內不會再自動換，要換請按左下「AI 登入」';
    if (x.kind === 'stuck') return '還沒換好:' + x.from + ' 額滿，' + STUCK_S / 60 + ' 分鐘沒有換好的消息。請按左下「AI 登入」看這一席現在用哪個帳號';
    return '';
  }
  // 卡片(外框右下):一位 / 多位合併 / 換帳號中 / 太久沒消息;can = 這版 aibd 收不收 relay_choose
  function cardHtml(v, o) {
    const can = !!(o && o.can), open = !!(o && o.open), names = (o && o.names) || {}, note = (o && o.note) || '';
    if (!v.n) return note ? `<div class="rlc" data-rlstate="note" role="status"><b class="rlt">${esc(note)}</b></div>` : '';
    const nm = (x) => esc(names[x.seat] || '這位 AI');
    const btns = (x) => (can && x.state === 'cd' ? `<span class="rlb"><button type="button" class="rlnow" data-rlnow="${esc(x.seat)}">現在就換</button><button type="button" data-rlskip="${esc(x.seat)}">這次不換</button></span>` : '');
    const head1 = (x) => x.state === 'cd' ? (x.to ? `${x.from}${cant(x)}${x.left} 秒後換到 ${x.to} 接著做` : `${x.from}${cant(x)}${x.left} 秒後換到下一個帳號接著做`)
      : x.state === 'going' ? '換帳號中…' : x.state === 'wait' ? WAIT_HEAD : x.state === 'nostart' ? nsHead(x) : x.state === 'fail' ? (x.why === 'all_full' ? NONE_LEFT : '沒換成帳號') : '還沒換好';
    const sub1 = (x) => x.state === 'wait' ? waitWhy(x) : x.state === 'cd' && x.kill ? killWord(x) : x.state === 'nostart' ? nsWhy(x.why) : x.state === 'fail' && x.why === 'all_full' ? cont(x.f) : x.state === 'fail' ? whyText(x.why) + '。10 分鐘內不會再自動換，要換請按左下「AI 登入」' : x.state === 'stuck' ? `${STUCK_S / 60} 分鐘沒有換好的消息。請按左下「AI 登入」看這一席現在用哪個帳號`
      : x.state === 'going' ? (x.to ? `${x.from} → ${x.to}` : x.from) : '原因:' + whyText(x.why);
    const tail = note ? `<p class="rlnote" role="status">${esc(note)}</p>` : '';
    const ro = can ? '' : '<p class="rlnote">這版 AIB 還不能在這裡改，時間到會自動換</p>';
    const ack = (x) => bad(x) || x.state === 'wait'; // 沒有倒數的卡:看過就收
    const bad = (x) => x.state === 'stuck' || x.state === 'fail' || x.state === 'nostart';
    if (v.n === 1) {
      const x = v.list[0];
      return `<div class="rlc${bad(x) ? ' bad' : ''}" data-rlstate="${x.state}" role="region" aria-label="自動換帳號"><p class="rlw">${nm(x)}</p><b class="rlt">${esc(head1(x))}</b>${sub1(x) ? `<span class="rls">${esc(sub1(x))}</span>` : ''}${btns(x)}${x.state === 'cd' ? ro : ''}${ack(x) ? `<span class="rlb"><button type="button" data-rlok="${esc(x.seat)}">知道了</button></span>` : ''}${tail}</div>`;
    }
    const nf = v.list.filter((x) => x.state === 'fail').length, ns = v.list.filter((x) => x.state === 'nostart').length, nw = v.list.filter((x) => x.state === 'wait').length, wait = v.list.some((x) => x.state === 'going');
    const head = v.ncd ? `${v.n} 位 AI 額滿，${v.left} 秒後自動換帳號` : nf === v.n ? `${v.n} 位 AI 沒換成帳號` : nw === v.n ? `${v.n} 位 AI 先不換帳號，等做完手上的工作` : ns === v.n ? `${v.n} 位 AI 換了帳號，但還沒重新開` : !wait ? `${v.n} 位 AI 換帳號沒完成` : `${v.n} 位 AI 換帳號中…`;
    const li = (x) => `<li data-rlseat="${esc(x.seat)}" data-rlstate="${x.state}"><b>${nm(x)}</b><span>${esc(x.state === 'cd' ? (x.to ? `${x.from} → ${x.to}` : x.from) : x.state === 'going' ? '換帳號中…' : x.state === 'wait' ? waitWhy(x) : x.state === 'nostart' ? nsHead(x) + ':' + nsWhy(x.why) : x.state === 'fail' && x.why === 'all_full' ? NONE_LEFT : x.state === 'fail' ? '沒換成帳號:' + whyText(x.why) : '還沒換好')}</span>${x.state === 'cd' && x.kill ? `<span>${esc(killWord(x))}</span>` : ''}${x.state === 'fail' && x.why === 'all_full' && cont(x.f) ? `<span>${esc(cont(x.f))}</span>` : ''}${btns(x)}${ack(x) ? `<span class="rlb"><button type="button" data-rlok="${esc(x.seat)}">知道了</button></span>` : ''}</li>`;
    const all = can && v.ncd ? `<button type="button" data-rlskipall>全部這次不換</button>` : '';
    return `<div class="rlc many${v.list.some(bad) ? ' bad' : ''}" data-rlstate="many" role="region" aria-label="自動換帳號"><b class="rlt">${esc(head)}</b><span class="rlb"><button type="button" data-rlopen aria-expanded="${open}">${open ? '收起' : '逐位看'}</button>${all}</span>${v.ncd && !can ? ro : ''}${open ? `<ul class="rll">${v.list.map(li).join('')}</ul>` : ''}${tail}</div>`;
  }
  const api = { STUCK_S, FAIL_SHOW_S, WHY, NS_WHY, WAIT_WHY, whyText, rowParts, fresh, keep, chose, seed, settle, stateOf, view, rowText, cardHtml, lbl, cont };
  if (typeof module === 'object' && module.exports) { module.exports = api; return; }

  const tok = () => { try { return sessionStorage.getItem('aib.page_credential') || ''; } catch (e) { return ''; } };
  const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
  async function act(body) {
    const r = await fetch('/api/v1/act', { method: 'POST', headers: tabH({ Authorization: 'Bearer ' + tok(), 'Content-Type': 'application/json' }), body: JSON.stringify(body), cache: 'no-store', credentials: 'omit' });
    const j = await r.json().catch(() => ({}));
    if (!r.ok) { const e = new Error(j.code || j.reason || 'HTTP ' + r.status); e.code = j.code || j.reason || ''; e.status = r.status; throw e; }
    return j;
  }
  const nowS = () => Date.now() / 1000;
  const failWord = (e) => (e && (e.code === 'no_countdown' || e.status === 409) ? '這一席的倒數已經結束了' : e && (e.status === 404 || e.status === 400) ? '這版 AIB 還不能在這裡改' : '沒送到 AIB,時間到還是會自動換');

  // ---------- 對話頁 ----------
  const inChat = typeof window.__seatMode === 'function' && window.parent && window.parent !== window;
  if (inChat || window.__r40RelayMock) {
    const ST = fresh();
    const can = () => (window.__r40RelayMock ? true : typeof window.__hasAct === 'function' && window.__hasAct('relay_choose') === true);
    const nameOf = (s) => { try { return typeof window.__seatNameOf === 'function' ? String(window.__seatNameOf(s) || '') : ''; } catch (e) { return ''; } };
    const fullOf = (s) => { try { return typeof window.__seatFull === 'function' ? window.__seatFull(s, ST.held.has(s) || undefined) : null; } catch (e) { return null; } };
    const plug = () => { try { const p = window.parent, a = p && p !== window ? p.r40acct : null; return a && typeof a.openLb === 'function' ? a : null; } catch (e) { return null; } }, canPlug = () => !!plug(); // 外框左下「外掛」那一格(r40-acct.js openLb)
    const post = () => {
      const L = cards(ST, nowS()).map((c) => Object.assign({}, c, { name: nameOf(c.seat), f: fullOf(c.seat) }));
      const m = { r40relay: { list: L, can: can() } };
      if (window.__r40RelayMock) window.__r40RelayMock.toShell(m); else { try { window.parent.postMessage(m, location.origin); } catch (e) { /* 外框不在 */ } }
    };
    const redraw = () => { if (typeof window.__wsRender === 'function') window.__wsRender(); };
    // ws.js 串流與事件歷史都叫這個(同一筆只收一次)
    let SS = []; // 最近一次的 sessions:重開頁面時它比事件歷史先到，收到「沒重新開」就自己再對一次(aeb5c line3 L1)
    const ev = (e) => { if (keep(ST, e)) { if (e.type === 'account.relay_not_started') settle(ST, SS); post(); redraw(); } };
    // 「這次不換」以後你自己傳了話:aibd 放掉、不送事件;外框比較新的那一份裡沒有它 ⇒ 這裡也放掉
    const HA = {}, free = (seat, t) => { if (!ST.held.has(seat)) { delete HA[seat]; return; } if (!HA[seat]) HA[seat] = t; try { if (window.parent.r40src.heldNow(seat, HA[seat]) === false) { ST.held.delete(seat); delete HA[seat]; } } catch (e) { /* 外框不在 */ } };
    let FS = ''; // 停在額度上的席、幾點恢復有變 ⇒ 卡重送、對話行重畫(chat-boot.js 每讀一次、外框讀到帳號時叫)
    const full = () => { const L = new Set([...ST.held, ...ST.log.map((x) => x.seat), ...(window.__SEATS || []).map((s) => s && s.id)]), k = JSON.stringify([...L].filter(Boolean).map((s) => [s, fullOf(s)]).filter((x) => x[1])); if (k === FS) return; FS = k; post(); redraw(); };
    // 一席的對話行:事件的那幾行 + 太久沒消息的那一行(算出來的，不是事件)
    const rows = (seat) => {
      const t = nowS(), aft = (a, b) => a.at - b.at || a.i - b.i, L = ST.log.filter((x) => x.seat === seat).slice(-20).sort(aft), c = ST.cd[seat], out = [];
      const lastQ = L.filter((x) => ['cd', 'waits', 'fail', 'skip', 'ok', 'nowrow', 'resumed'].includes(x.kind)).pop(), f = fullOf(seat); // 以後會怎樣只寫在最新的那一行，舊的只留當時的事
      let told = false; // 以後會怎樣，已經寫在紀錄的最後一行了
      free(seat, t);
      for (const x0 of L) {
        const x = x0.kind === 'fail' || x0.kind === 'skip' ? Object.assign({}, x0, { f: x0 === lastQ ? f : null, past: L.some((y) => y.kind === 'resumed' && aft(y, x0) > 0) }) : x0;
        const P = rowParts(x), live = x.kind === 'skip' && can() && ST.held.has(seat) && !L.some((y) => aft(y, x) > 0 && (y.kind === 'skip' || y.kind === 'resumed'));
        if (x.f && (x.kind === 'fail' ? x.why === 'all_full' : auto(x)) && cont(x.f)) told = true;
        out.push({ t: new Date(x.at * 1000).toISOString(), h: `<div class="ev rlline${x.kind === 'ok' ? ' ok' : ''}" role="status" data-rlk="${x.kind}">${P ? (x.kind === 'cd' ? esc(hm(x.at) + ' ' + P.shift()) : esc(hm(x.at))) + P.map((y) => ` <span>${esc(y)}</span>`).join('') : esc(hm(x.at) + ' ' + rowText(x))}${live ? ` <button type="button" class="ppo" data-rlnowrow="${esc(seat)}">改成現在換</button>` : ''}</div>` });
      }
      const rs = L.map((x) => x.kind).lastIndexOf('resumed'); // aibd 的「先不換」要等人說話才解除:恢復過一次、又用完了，也照樣停著，那顆「改成現在換」要在
      if (ST.held.has(seat) && !L.slice(rs + 1).some((x) => x.kind === 'skip') && (rs < 0 || f)) { if (auto({ f }) && cont(f)) told = true; out.push({ t: rs < 0 ? '' : '9998', h: `<div class="ev rlline" role="status" data-rlk="held">${(rowParts({ kind: 'skip', from: '', f }) || [rowText({ kind: 'skip', from: '' })]).map((y) => `<span>${esc(y)}</span>`).join(' ')}${can() ? ` <button type="button" class="ppo" data-rlnowrow="${esc(seat)}">改成現在換</button>` : ''}</div>` }); } // 重開頁面，歷史裡沒有那一筆
      // 停在額度上、又沒開多帳號接力:aibd 不會有倒數也不會請它接著做 ⇒ 照實寫什麼時候可以、要你做什麼，旁邊放去開的地方。只跟著現在，不是紀錄:永遠在最後一行，恢復就不見
      if (f && f.on && f.all && cont(f) && !told && !c && !ST.wait[seat]) out.push({ t: '9999', h: `<div class="ev rlline" role="status" data-rlk="back"><span>${esc(cont(f))}</span></div>` }); // 都用完了、沒有倒數過:aibd 不送事件，也要說它會接著做
      if (f && f.on === false && cont(f)) out.push({ t: '9999', h: `<div class="ev rlline" role="status" data-rlk="off"><span>${esc(cont(f))}</span>${canPlug() && !f.late ? ' <button type="button" class="ppo" data-rlplug>打開多帳號接力</button><small>' + (f.free ? '打開後，等一下就會自己換到別的帳號接著做；以後都用完了，就等恢復再接著做' : '打開後，下次用完會自己換帳號，都用完了就等恢復再接著做。這一次還是要你傳一句話') + '</small>' : ''}</div>` });
      if (c && !c.waited && stateOf(c, t) === 'stuck') out.push({ t: new Date((c.ends + STUCK_S) * 1000).toISOString(), h: `<div class="ev rlline bad" role="status" data-rlk="stuck">${esc(hm(c.ends + STUCK_S) + ' ' + rowText({ kind: 'stuck', from: c.from }))}</div>` });
      return out;
    };
    // 外框按了 ⇒ 告訴這邊(對話行要寫已停 / 換帳號中)
    const onChose = (seat, how) => { if (chose(ST, seat, how, nowS())) { post(); redraw(); } };
    window.addEventListener('message', (e) => {
      if (e.origin !== location.origin) return;
      if (e.source !== window.parent) return;
      const d = e.data; if (!d || typeof d !== 'object') return;
      if (d.r40relayAsk) post();
      if (d.r40relayChose && typeof d.r40relayChose.seat === 'string') onChose(d.r40relayChose.seat, d.r40relayChose.chose);
    });
    document.addEventListener('click', (e) => { const b = e.target && e.target.closest && e.target.closest('[data-rlplug]'), a = b && plug(); if (a) { e.preventDefault(); a.openLb('plug'); } });
    // 「改成現在換」(已停那一行上)
    document.addEventListener('click', async (e) => {
      const b = e.target && e.target.closest && e.target.closest('[data-rlnowrow]'); if (!b) return;
      e.preventDefault(); const seat = b.getAttribute('data-rlnowrow'); b.disabled = true;
      try { await (window.__r40RelayMock ? window.__r40RelayMock.act({ type: 'relay_choose', seat_id: seat, chose: 'now' }) : act({ type: 'relay_choose', seat_id: seat, chose: 'now' })); chose(ST, seat, 'now', nowS()); }
      catch (x) { ST.log.push({ seat, at: nowS(), kind: 'note', text: failWord(x), i: ++ST.n }); }
      redraw();
    });
    window.__r40Relay = { ev, rows, post, full, sess: (L) => { SS = Array.isArray(L) ? L : []; if (settle(ST, SS)) post(); }, chose: onChose, _st: () => ST };
    // 開頁讀一次 acct_list(進行中的倒數、停著的席);沒有這兩欄(舊 aibd)就只靠事件
    if (!window.__r40RelayMock) act({ type: 'acct_list' }).then((r) => { if (seed(ST, r)) { post(); redraw(); } }, () => {});
    post();
  }

  // ---------- 外框 ----------
  const inShell = !inChat && !!document.getElementById('nst');
  if (inShell || window.__r40RelayMock) {
    let LIST = [], CAN = false, OPEN = false, NOTE = '', noteTo = 0, tm = 0, box = null, gone = new Set();
    const chatWin = () => (window.__r40RelayMock ? null : typeof CW === 'object' && CW && CW.f ? CW.f.contentWindow : null); // eslint-disable-line no-undef
    const toChat = (m) => { if (window.__r40RelayMock) return window.__r40RelayMock.toChat(m); const w = chatWin(); if (w) w.postMessage(m, location.origin); };
    const ST = { cd: {} };
    const hidden = () => (typeof S === 'object' && S ? !!(S.locked || S.v !== 'main') : false); // eslint-disable-line no-undef
    // 擺在輸入框 / 底列上面(跟通知小卡同一個算法:外框 .foot 或對話頁輸入列的上緣),通知小卡在就再往上
    function place() {
      if (!box) return;
      let y = innerHeight - 54; const f = document.querySelector('.foot'); if (f) y = f.getBoundingClientRect().top;
      const ch = document.getElementById('chat');
      if (ch && !ch.hidden && typeof CW === 'object' && CW && CW.f) { // eslint-disable-line no-undef
        let D = null; try { D = CW.f.contentDocument; } catch (e) { D = null; } // eslint-disable-line no-undef
        const r = D ? [...D.querySelectorAll('.box.ctr>.rowb,.box.ctr>.ctw,#inp')].map((x) => x.getBoundingClientRect()).find((x) => x.height) : null;
        y = r ? ch.getBoundingClientRect().top + r.top : ch.getBoundingClientRect().bottom;
      }
      const nst = document.getElementById('nst'); if (nst && !nst.hidden && nst.querySelector('.nt')) y = Math.min(y, nst.getBoundingClientRect().top);
      box.style.bottom = Math.max(12, innerHeight - y + 12) + 'px';
    }
    function draw() {
      if (!box) { box = document.createElement('div'); box.id = 'rlc'; document.body.append(box); }
      const t = nowS(); ST.cd = {}; for (const c of LIST) if (!gone.has(c.seat + ':' + c.ends)) ST.cd[c.seat] = c;
      const v = view(ST, t), names = {}; for (const c of LIST) names[c.seat] = c.name;
      box.hidden = hidden() || (!v.n && !NOTE);
      const h = v.n ? cardHtml(v, { can: CAN, open: OPEN, names, note: NOTE }) : '';
      // 倒數每秒只換標題那一行的字(不重做按鈕：滑鼠按到一半不會被換掉);卡的樣子變了才整張換
      const sk = h.replace(/<b class="rlt">[^<]*<\/b>/, '');
      if (box.__k === sk && box.__h !== h) { const tp = document.createElement('template'); tp.innerHTML = h; const a = tp.content.querySelector('.rlt'), b = box.querySelector('.rlt'); if (a && b && b.textContent !== a.textContent) b.textContent = a.textContent; box.__h = h; }
      if (box.__h !== h) {
        box.__k = sk;
        const a = document.activeElement, keepSel = a && box.contains(a) ? ['data-rlnow', 'data-rlskip', 'data-rlopen', 'data-rlskipall', 'data-rlok'].map((k) => (a.hasAttribute(k) ? `[${k}="${a.getAttribute(k)}"]` : '')).find(Boolean) : '';
        box.innerHTML = h; box.__h = h;
        if (keepSel) { const b = box.querySelector(keepSel); if (b) b.focus({ preventScroll: true }); } // 鍵盤正停在卡上的鈕 ⇒ 重畫後留在同一顆(不是搶焦點)
      }
      place();
      clearTimeout(tm); tm = 0;
      if (v.list.some((x) => x.state === 'cd' || x.state === 'going')) tm = setTimeout(draw, 1000 - (Date.now() % 1000) + 20); // 只在有倒數 / 換帳號中時跑
    }
    const say = (s) => { NOTE = s; clearTimeout(noteTo); noteTo = setTimeout(() => { NOTE = ''; draw(); }, 6000); };
    async function choose(seat, how, quiet) {
      try {
        await (window.__r40RelayMock ? window.__r40RelayMock.act({ type: 'relay_choose', seat_id: seat, chose: how }) : act({ type: 'relay_choose', seat_id: seat, chose: how }));
        const c = LIST.find((x) => x.seat === seat);
        if (how === 'skip') { if (c) gone.add(c.seat + ':' + c.ends); LIST = LIST.filter((x) => x.seat !== seat); // 對話頁剛好再送一份舊清單也不會閃回來(afb95 L2)
          if (!quiet) say((c && c.name ? c.name + ':' : '') + (c && auto(c) ? '這次不換。等帳號恢復，它會自己接著做。要換的話，在它的對話裡按「改成現在換」' : '已停，這位 AI 會等你。要換的話，在它的對話裡按「改成現在換」')); }
        else if (c) c.chose = 'now';
        toChat({ r40relayChose: { seat, chose: how } });
      } catch (e) { say(failWord(e)); draw(); return false; }
      draw(); return true;
    }
    document.addEventListener('click', (e) => {
      const b = e.target && e.target.closest && e.target.closest('#rlc button'); if (!b) return;
      e.preventDefault();
      if (b.hasAttribute('data-rlnow')) choose(b.getAttribute('data-rlnow'), 'now');
      else if (b.hasAttribute('data-rlskip')) choose(b.getAttribute('data-rlskip'), 'skip');
      else if (b.hasAttribute('data-rlskipall')) { const L = view({ cd: Object.fromEntries(LIST.map((c) => [c.seat, c])) }, nowS()).list.filter((x) => x.state === 'cd'); Promise.all(L.map((x) => choose(x.seat, 'skip', true))).then((r) => { const k = r.filter(Boolean).length; if (k) { say(L.every(auto) ? k + ' 位這次不換。等帳號恢復，它們會自己接著做。要換的話，在各自的對話裡按「改成現在換」' : '已停 ' + k + ' 位，它們會等你。要換的話，在各自的對話裡按「改成現在換」'); draw(); } }); }
      else if (b.hasAttribute('data-rlopen')) { OPEN = !OPEN; draw(); }
      else if (b.hasAttribute('data-rlok')) { const c = LIST.find((x) => x.seat === b.getAttribute('data-rlok')); if (c) gone.add(c.seat + ':' + c.ends); draw(); }
    });
    const take = (m) => { const had = new Set(LIST.map((c) => c.seat + ':' + c.ends)); LIST = Array.isArray(m.list) ? m.list.filter((c) => c && typeof c.seat === 'string' && Number.isFinite(c.ends)) : []; CAN = m.can === true; if (LIST.some((c) => !had.has(c.seat + ':' + c.ends))) NOTE = ''; draw(); }; // 新的倒數來了 ⇒ 上一句「已停」收掉
    window.addEventListener('message', (e) => {
      if (e.origin !== location.origin) return;
      const w = chatWin(); if (!w || e.source !== w) return;
      if (e.data && typeof e.data === 'object' && e.data.r40relay) take(e.data.r40relay);
    });
    addEventListener('resize', () => place());
    window.__r40RelayCard = { take, draw, _list: () => LIST };
    toChat({ r40relayAsk: 1 }); // 對話頁可能比這支先載好：要一次現在的
  }
})();
