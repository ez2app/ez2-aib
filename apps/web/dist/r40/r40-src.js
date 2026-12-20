// r40 頭像左下「算力來源」小標(b58db 12-15;Andy 定，9ad07 SPEC-host-plugin-seat-source A)
// 右下 = AI 品牌(照舊);左下 = 這一席現在花哪一組帳號:API Key 畫鑰匙、訂閱(OAuth)畫循環箭頭，跟右下同大小。
//   顏色照實際：正常 / 快用完 / 到上限(aibd accounts[].level ok | near | full;訂閱的 5 小時 / 每週 ≥ 80% 這裡另算)；指定的那組到上限、暫用下一組 = 警告色。
//   滑過:哪一組、本月已用 / 上限(或 5 小時 / 每週 %)、指定或照順序。點小標 → 選這一席的來源:預設(照 AI 登入順序)或指定某一組。
//   點兩下頭像照舊「打開本席」:小標的點擊在捕獲階段就吃掉，不傳給頭像。
// 資料:acct_list 的 seat_running {席: 帳號 id | <家>:first}(實際在跑)、providers[].accounts;沒有 seat_running 這一席 = 小標不畫。
// 指定(18992 7c5dae45fc):acct_list.seat_pinned[席] = {id, label, state: on_pin | pin_full | pin_next_start | pin_gone};不在裡面 = 預設(照 AI 登入順序)。
//   換 = act seat_acct_pin {seat_id, id | null},一律要本人驗證(r40owner.act 叫驗證窗、帶 ticket 重送);回 {done, next_start} 或 {nothing}(就是現在這組)。
//   該席下次重開生效，對話照樣帶過去。舊 aibd 沒有 seat_pinned ⇒ 小標照畫實際來源，選窗寫「這個功能還沒接上」(seat_acct_order 已收掉，不接)。
// 畫法:shell.js 的 sav() 與對話框 chat-group40 的 av() 叫 tag(席)(r40-split S31 / r40-chat C29);資料一變只換已畫好的小標屬性，不叫整塊重畫。
(function () {
  'use strict';
  const tok = () => { try { return sessionStorage.getItem('aib.page_credential') || ''; } catch (e) { return ''; } };
  const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
  const post = (b) => fetch('/api/v1/act', { method: 'POST', headers: tabH({ Authorization: 'Bearer ' + tok(), 'Content-Type': 'application/json' }), body: JSON.stringify(b), cache: 'no-store', credentials: 'omit' })
    .then((r) => (r.ok ? r.json() : Promise.reject(new Error('HTTP ' + r.status))));
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  // R22 四語(b58db 12-17,9ad07 r41:跟 39ac5 的 r40data.tr 同一套):中文那句就是鍵,{x} 換成值;語言看 <html lang>,表裡沒有的照中文
  const TR = {
    en: { '主帳號': 'Main account', '{p} 原本的登入': '{p} original sign-in', '訂閱': 'Subscription', '已停用': 'Disabled', '本月已用 {a} / 上限 {b}': 'Used {a} of {b} this month', '本月已用 {a} · 沒設上限': 'Used {a} this month · no cap', '本月用量 —': 'Usage this month —', '5 小時已用 {n}%': '{n}% of 5 hours used', '每週已用 {n}%': '{n}% of the week used', '用量 —': 'Usage —', '到上限 · {t} 恢復': 'At limit · back at {t}', '到上限': 'At limit', '算力來源:{n}({h})': 'Compute source: {n} ({h})', '指定的那組到上限，暫用下一組(指定的是「{p}」{l})': 'The chosen one is at its limit; using the next one for now (chosen: "{p}"{l})', '指定的那組已移除，照順序(原本指定「{p}」;點小標重新選)': 'The chosen one was removed; going in order (it was "{p}"; click the badge to choose again)', '已指定「{p}」:下次重開這一席才換': 'Chosen "{p}": switches when this seat next restarts', '這一席指定用這一組': 'This seat is set to use this one', '照 AI 登入的順序': 'In AI sign-in order', '點這個小標換來源': 'Click this badge to change the source', '點這裡換來源': 'Click here to change the source', '算力來源': 'Compute source', '暫用下一組': 'Using the next one', '指定': 'Chosen', '照順序': 'In order', '現在': 'Now', '預設(照 AI 登入順序)': 'Default (AI sign-in order)', '排前面的到上限才換下一組': 'Moves to the next only when the one ahead hits its limit', '{s} 用哪一組算力': 'Compute source for {s}', '現在在用:{n}({h})': 'In use now: {n} ({h})', '指定的那組最優先;它到上限就照順序暫用下一組，小標變警告色，恢復後這一席下次重開回到它。換來源 = 改花哪一組的錢，要本人驗證;該席下次重開生效，對話照樣帶過去。': 'The chosen one comes first; when it hits its limit the next one in order is used for now and the badge turns to a warning colour; once it recovers, this seat goes back to it at its next restart. Changing the source changes whose money is spent, so you confirm it yourself; it takes effect when the seat next restarts, and the conversation carries over.', ' 指定來源:這個功能還沒接上': ' Choosing a source: not connected yet', '關閉': 'Close', '取消': 'Cancel', '送出中…': 'Sending…', '換成這一組': 'Switch to this one', '把 {s} 的算力來源換成「{w}」': 'Change the compute source of {s} to "{w}"', '指定的就是現在這一組，沒有改。': 'That is already the chosen one; nothing changed.', '換好了:這一席下次重開時用「{w}」,對話照樣帶過去。': 'Done: this seat uses "{w}" from its next restart, and the conversation carries over.', '沒有換:{w}': 'Not changed: {w}', '連不上': 'Cannot connect' },
    ja: { '主帳號': 'メインアカウント', '{p} 原本的登入': '{p} 元のログイン', '訂閱': 'サブスクリプション', '已停用': '停止中', '本月已用 {a} / 上限 {b}': '今月の使用 {a} / 上限 {b}', '本月已用 {a} · 沒設上限': '今月の使用 {a} · 上限なし', '本月用量 —': '今月の使用量 —', '5 小時已用 {n}%': '5 時間で {n}% 使用', '每週已用 {n}%': '週 {n}% 使用', '用量 —': '使用量 —', '到上限 · {t} 恢復': '上限到達 · {t} に回復', '到上限': '上限到達', '算力來源:{n}({h})': '計算リソース: {n}({h})', '指定的那組到上限，暫用下一組(指定的是「{p}」{l})': '指定したものが上限のため、次のものを一時使用(指定:「{p}」{l})', '指定的那組已移除，照順序(原本指定「{p}」;點小標重新選)': '指定したものは削除されたため順番どおり(元の指定「{p}」;バッジを押して選び直し)', '已指定「{p}」:下次重開這一席才換': '「{p}」を指定: この席を次に再起動したときに切り替え', '這一席指定用這一組': 'この席はこれを使うよう指定', '照 AI 登入的順序': 'AI ログインの順番どおり', '點這個小標換來源': 'このバッジを押して切り替え', '點這裡換來源': 'ここを押して切り替え', '算力來源': '計算リソース', '暫用下一組': '次を一時使用', '指定': '指定', '照順序': '順番どおり', '現在': '現在', '預設(照 AI 登入順序)': '既定(AI ログインの順番)', '排前面的到上限才換下一組': '前のものが上限になったら次へ', '{s} 用哪一組算力': '{s} が使う計算リソース', '現在在用:{n}({h})': '現在使用中: {n}({h})', '指定的那組最優先;它到上限就照順序暫用下一組，小標變警告色，恢復後這一席下次重開回到它。換來源 = 改花哪一組的錢，要本人驗證;該席下次重開生效，對話照樣帶過去。': '指定したものが最優先です。上限に達すると順番どおり次のものを一時使用し、バッジが警告色になります。回復後、この席は次の再起動で元に戻ります。ソースを変えると支払うアカウントが変わるため本人確認が必要です。次の再起動で有効になり、会話は引き継がれます。', ' 指定來源:這個功能還沒接上': ' ソースの指定: まだつながっていません', '關閉': '閉じる', '取消': 'キャンセル', '送出中…': '送信中…', '換成這一組': 'これに切り替え', '把 {s} 的算力來源換成「{w}」': '{s} の計算リソースを「{w}」に変更', '指定的就是現在這一組，沒有改。': 'すでにそれが指定されています。変更はありません。', '換好了:這一席下次重開時用「{w}」,對話照樣帶過去。': '完了: この席は次の再起動から「{w}」を使い、会話は引き継がれます。', '沒有換:{w}': '変更されませんでした: {w}', '連不上': '接続できません' },
    ko: { '主帳號': '기본 계정', '{p} 原本的登入': '{p} 원래 로그인', '訂閱': '구독', '已停用': '사용 중지됨', '本月已用 {a} / 上限 {b}': '이번 달 사용 {a} / 한도 {b}', '本月已用 {a} · 沒設上限': '이번 달 사용 {a} · 한도 없음', '本月用量 —': '이번 달 사용량 —', '5 小時已用 {n}%': '5시간 {n}% 사용', '每週已用 {n}%': '주간 {n}% 사용', '用量 —': '사용량 —', '到上限 · {t} 恢復': '한도 도달 · {t}에 복구', '到上限': '한도 도달', '算力來源:{n}({h})': '컴퓨팅 소스: {n}({h})', '指定的那組到上限，暫用下一組(指定的是「{p}」{l})': '지정한 것이 한도라 다음 것을 임시 사용(지정:「{p}」{l})', '指定的那組已移除，照順序(原本指定「{p}」;點小標重新選)': '지정한 것이 삭제되어 순서대로 사용(원래 지정「{p}」;배지를 눌러 다시 선택)', '已指定「{p}」:下次重開這一席才換': '「{p}」 지정: 이 자리를 다음에 다시 시작할 때 전환', '這一席指定用這一組': '이 자리는 이것을 쓰도록 지정됨', '照 AI 登入的順序': 'AI 로그인 순서대로', '點這個小標換來源': '이 배지를 눌러 소스 변경', '點這裡換來源': '여기를 눌러 소스 변경', '算力來源': '컴퓨팅 소스', '暫用下一組': '다음 것 임시 사용', '指定': '지정', '照順序': '순서대로', '現在': '현재', '預設(照 AI 登入順序)': '기본(AI 로그인 순서)', '排前面的到上限才換下一組': '앞의 것이 한도에 도달해야 다음으로', '{s} 用哪一組算力': '{s}의 컴퓨팅 소스', '現在在用:{n}({h})': '지금 사용 중: {n}({h})', '指定的那組最優先;它到上限就照順序暫用下一組，小標變警告色，恢復後這一席下次重開回到它。換來源 = 改花哪一組的錢，要本人驗證;該席下次重開生效，對話照樣帶過去。': '지정한 것이 가장 먼저입니다. 한도에 도달하면 순서대로 다음 것을 임시로 쓰고 배지가 경고 색으로 바뀝니다. 복구되면 이 자리는 다음 재시작 때 다시 돌아갑니다. 소스를 바꾸면 비용을 내는 계정이 바뀌므로 본인 확인이 필요합니다. 다음 재시작부터 적용되며 대화는 그대로 이어집니다.', ' 指定來源:這個功能還沒接上': ' 소스 지정: 아직 연결되지 않음', '關閉': '닫기', '取消': '취소', '送出中…': '보내는 중…', '換成這一組': '이것으로 변경', '把 {s} 的算力來源換成「{w}」': '{s}의 컴퓨팅 소스를 「{w}」(으)로 변경', '指定的就是現在這一組，沒有改。': '이미 지정된 것이라 바꾸지 않았습니다.', '換好了:這一席下次重開時用「{w}」,對話照樣帶過去。': '완료: 이 자리는 다음 재시작부터 「{w}」을(를) 쓰고 대화는 그대로 이어집니다.', '沒有換:{w}': '변경되지 않음: {w}', '連不上': '연결할 수 없음' },
  };
  const lgOf = () => { const l = String((document.documentElement && document.documentElement.lang) || 'zh-TW'); return TR[l] ? l : TR[l.split('-')[0]] ? l.split('-')[0] : ''; };
  const tr = (k, v) => { const T = TR[lgOf()], o = (T && T[k]) || k; return v ? o.replace(/\{(\w+)\}/g, (m, x) => (x in v ? String(v[x]) : m)) : o; };
  const NAME = { claude: 'Claude', codex: 'Codex', agy: 'Antigravity', grok: 'Grok', copilot: 'Copilot', gemini: 'Gemini' };
  const nowS = () => Math.floor(Date.now() / 1000);
  const p2 = (n) => String(n).padStart(2, '0');
  const when = (u) => { const d = new Date(u * 1000), t = new Date(); return (d.toDateString() === t.toDateString() ? '' : (d.getMonth() + 1) + '/' + d.getDate() + ' ') + p2(d.getHours()) + ':' + p2(d.getMinutes()); };
  const usd = (v) => '$' + (Math.round(Number(v) * 100) / 100).toFixed(2);

  // 指定的讀寫(18992 7c5dae45fc seat_pinned / seat_acct_pin)
  const PIN = {
    can: (d) => !!d && !!d.seat_pinned && typeof d.seat_pinned === 'object' && !Array.isArray(d.seat_pinned),
    get(d, key) { const v = PIN.can(d) ? d.seat_pinned[key] : null; return v && typeof v === 'object' && typeof v.id === 'string' && v.id ? v : null; },
    act: (key, id) => ['seat_acct_pin', { seat_id: key, id: id || null }],
  };

  let D = null, at = 0, loading = null;
  const load = (force) => {
    if (!force && D && Date.now() - at < 60000) return Promise.resolve(D);
    if (loading) return loading;
    loading = post({ type: 'acct_list' }).then((r) => { D = r && typeof r === 'object' ? r : null; at = Date.now(); return D; }, () => D).finally(() => { loading = null; paint(); });
    return loading;
  };
  const SR = () => (D && D.seat_running && typeof D.seat_running === 'object' && !Array.isArray(D.seat_running) ? D.seat_running : null);
  // 頁面上的席碼(fa75f / fa75f… / seat_fa75f…)對到 seat_running 的鍵
  function seatKey(id) {
    const m = SR(); if (!m || !id) return '';
    const s = String(id).replace(/^seat_/, '');
    if (s.length < 5) return '';
    return Object.keys(m).find((k) => k === id || k.replace(/^seat_/, '') === s) || Object.keys(m).find((k) => k.replace(/^seat_/, '').startsWith(s)) || '';
  }
  const accts = (pv) => { const P = D && Array.isArray(D.providers) ? D.providers.find((p) => p && p.provider === pv) : null; return P && Array.isArray(P.accounts) ? P.accounts.filter((a) => a && typeof a.id === 'string') : []; };
  const acctOf = (v) => { if (typeof v !== 'string' || !v) return null; const pv = v.split(':')[0]; return accts(pv).find((a) => a.id === v || (a.first && v === pv + ':first')) || null; };
  const isKey = (a) => a.method === 'api_key';
  // r42(18992 195e17085b label_kind):aibd 的預設名("default",每家第一組的「主帳號」)照這一頁的語言;owner 或沒這欄(舊 aibd)照 label
  const lbOf = (o) => (o && o.label_kind === 'default' ? tr('主帳號') : o && o.label);
  const nameOf = (a, pv) => lbOf(a) || (a.first ? tr('{p} 原本的登入', { p: NAME[pv] || pv }) : a.id);
  const howOf = (a) => (isKey(a) ? 'API Key' + (a.key_last4 ? ' …' + String(a.key_last4).slice(-4) : '') : tr('訂閱'));
  const pctMax = (a) => { const L = (Array.isArray(a.usage) ? a.usage : []).filter((x) => x && typeof x.used_pct === 'number' && !x.stale); return L.length ? Math.max(...L.map((x) => x.used_pct)) : null; };
  const capPct = (a) => (Number(a.cap_usd) > 0 && Number.isFinite(Number(a.spent_usd)) ? Number(a.spent_usd) / Number(a.cap_usd) * 100 : null);
  // aibd 給 level(ok / near / full)就只照它，不自己算(9ad07 12-15);舊 aibd 沒有 level 才照自己算(Key 本月花費 / 上限、訂閱 5 小時 / 每週 % ≥ 80)
  const atLimit = (a) => a.level ? a.level === 'full' || Number(a.disabled_at) > 0 : a.state === 'limit' || Number(a.limited_until) > nowS() || !!a.cap_reached || Number(a.disabled_at) > 0;
  const nearLimit = (a) => { if (a.level) return a.level === 'near'; const p = isKey(a) ? capPct(a) : pctMax(a); return p != null && p >= 80; };
  function useLine(a) {
    if (Number(a.disabled_at) > 0) return tr('已停用');
    if (isKey(a)) return Number(a.cap_usd) > 0 ? tr('本月已用 {a} / 上限 {b}', { a: usd(a.spent_usd || 0), b: usd(a.cap_usd) }) : Number.isFinite(Number(a.spent_usd)) ? tr('本月已用 {a} · 沒設上限', { a: usd(a.spent_usd) }) : tr('本月用量 —');
    const L = Array.isArray(a.usage) ? a.usage : [], f = (n) => L.find((x) => x && (x.name === n) && typeof x.used_pct === 'number');
    const h = f('five_hour'), w = f('seven_day');
    return h || w ? [h ? tr('5 小時已用 {n}%', { n: Math.round(h.used_pct) }) : '', w ? tr('每週已用 {n}%', { n: Math.round(w.used_pct) }) : ''].filter(Boolean).join(' · ') : tr('用量 —');
  }
  const limitLine = (a) => (Number(a.limited_until) > nowS() ? tr('到上限 · {t} 恢復', { t: when(Number(a.limited_until)) }) : Number(a.disabled_at) > 0 ? tr('已停用') : tr('到上限'));

  // 一席的樣子:null = 不畫
  function info(id) {
    const key = seatKey(id); if (!key) return null;
    const v = SR()[key], a = acctOf(v); if (!a) return null;
    const pv = String(v).split(':')[0], P = PIN.get(D, key), pa = P ? acctOf(P.id) : null, pn = P ? lbOf(P) || (pa ? nameOf(pa, pv) : P.id) : '';
    // 指定的樣子照 aibd 的 state:pin_full = 那組到上限、照順序暫用(警告色);pin_gone = 那組刪掉了(警告色);pin_next_start = 下次重開換過去
    const away = !!P && (P.state === 'pin_full' || P.state === 'pin_gone');
    const st = atLimit(a) ? 'lim' : away || nearLimit(a) ? 'warn' : 'ok';
    const L = [tr('算力來源:{n}({h})', { n: nameOf(a, pv), h: howOf(a) }), atLimit(a) ? limitLine(a) : useLine(a)];
    if (P && P.state === 'pin_full') L.push(tr('指定的那組到上限，暫用下一組(指定的是「{p}」{l})', { p: pn, l: pa ? ',' + limitLine(pa) : '' }));
    else if (P && P.state === 'pin_gone') L.push(tr('指定的那組已移除，照順序(原本指定「{p}」;點小標重新選)', { p: pn }));
    else if (P && P.state === 'pin_next_start') L.push(tr('已指定「{p}」:下次重開這一席才換', { p: pn }));
    else L.push(P ? tr('這一席指定用這一組') : tr('照 AI 登入的順序'));
    L.push(tr('點這個小標換來源'));
    return { key, pv, a, st, kind: isKey(a) ? 'key' : 'sub', tip: L.join('\n') };
  }
  const ICON = {
    key: '<svg viewBox="0 0 16 16" aria-hidden="true"><circle cx="5.2" cy="8" r="2.9"/><path d="M8.1 8H14M12 8v2.6M14 8v1.8"/></svg>',
    sub: '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3.2 7.2A4.9 4.9 0 0 1 12 5l1 1.2M13 3v3.2H9.8M12.8 8.8A4.9 4.9 0 0 1 4 11l-1-1.2M3 13V9.8h3.2"/></svg>',
  };
  const cls = (x) => 'r40src k-' + x.kind + ' st-' + x.st;
  // shell.js sav() / chat-group40 av() 呼叫;還沒讀到資料先放一個藏起來的位子，讀到再填
  // 右上角的外掛角標(widgets/r40-badge.js,插槽 seat-badge)跟著同一條路畫
  const bdg = (id) => (window.r40badge ? window.r40badge.html(id) : '');
  function tag(id) {
    if (!D) load();
    const x = D ? info(id) : null;
    if (!x) return `<span class="r40src" data-r40src="${esc(id)}" hidden></span>` + bdg(id);
    return `<span class="${cls(x)}" data-r40src="${esc(id)}" title="${esc(x.tip)}">${ICON[x.kind]}</span>` + bdg(id);
  }
  // 設定窗裡「算力來源」那一格(shell.js panel() 的設定區;外觀跟模型 / 第二大腦 / 角色那幾格一樣):
  //   點它開同一個選來源的窗 ⇒ 同一支 act、同一個指紋規則(r40owner.act);關掉回到設定窗。讀不到這一席的帳號 ⇒ 「—」、不能點
  let ROWBACK = null;
  function row(id, back) {
    if (!D) load();
    ROWBACK = typeof back === 'function' ? back : null;
    const x = D ? info(id) : null;
    if (!x) return `<button class="fd r40srcrow" type="button" disabled data-r40srcrow="${esc(id)}"><em>${esc(tr('算力來源'))}</em><b>—</b></button>`;
    const P = PIN.get(D, x.key), sm = x.st === 'lim' ? tr('到上限') : P && (P.state === 'pin_full' || P.state === 'pin_gone') ? tr('暫用下一組') : P ? tr('指定') : tr('照順序');
    return `<button class="fd r40srcrow st-${x.st}" type="button" data-r40srcrow="${esc(id)}" aria-haspopup="dialog" title="${esc(x.tip.replace(tr('點這個小標換來源'), tr('點這裡換來源')))}"><em>${esc(tr('算力來源'))}</em><b>${esc(nameOf(x.a, x.pv))} · ${esc(howOf(x.a))} <small>${esc(sm)}</small></b></button>`;
  }
  // 只換變了的屬性(效能守則 5):外框與對話框兩份文件
  function paintIn(doc) {
    if (!doc) return;
    for (const e of doc.querySelectorAll('[data-r40src]')) {
      const x = D ? info(e.dataset.r40src) : null;
      if (!x) { if (!e.hidden) e.hidden = true; continue; }
      const c = cls(x);
      if (e.className !== c) { e.className = c; e.innerHTML = ICON[x.kind]; }
      if (e.hidden) e.hidden = false;
      if (e.title !== x.tip) e.title = x.tip;
    }
  }
  const chatDoc = () => { try { const f = document.querySelector('#chat iframe'); return f && f.contentDocument; } catch (e) { return null; } };
  function paint() { paintIn(document); paintIn(chatDoc()); }

  // ── 選來源的窗(外框 #over,r40b sys() 那種確認窗)
  let M = null; // {id, key, pv, pick, busy, msg}
  const $o = () => document.getElementById('over');
  const seatName = (id) => { try { const s = String(id).replace(/^seat_/, ''), o = S.open.find((x) => String(x.code).replace(/^seat_/, '').startsWith(s) || s.startsWith(String(x.code).replace(/^seat_/, ''))); return o ? o.n : s.slice(0, 5); } catch (e) { return String(id).replace(/^seat_/, '').slice(0, 5); } }; // eslint-disable-line no-undef
  function drawMenu() {
    const box = $o(); if (!box || !M) return;
    const x = info(M.id); if (!x) { close(); return; }
    const L = accts(x.pv), cp = PIN.get(D, x.key), cur = cp ? cp.id : '', can = PIN.can(D);
    const opt = (v, main, sub, st) => `<button type="button" class="r40srco${M.pick === v ? ' on' : ''}" role="radio" aria-checked="${M.pick === v}" data-r40srcv="${esc(v)}"${M.busy ? ' disabled' : ''}><b>${esc(main)}</b>${sub ? `<small class="${st || ''}">${esc(sub)}</small>` : ''}${cur === v ? `<em>${esc(tr('現在'))}</em>` : ''}</button>`;
    const rows = [opt('', tr('預設(照 AI 登入順序)'), tr('排前面的到上限才換下一組'))]
      .concat(L.map((a) => { const s = atLimit(a) ? 'lim' : nearLimit(a) ? 'warn' : ''; return opt(a.id, nameOf(a, x.pv) + ' · ' + howOf(a), atLimit(a) ? limitLine(a) : useLine(a), s); }));
    const changed = M.pick !== cur;
    box.innerHTML = `<div class="ov"><div class="sys r40srcm" role="dialog" aria-modal="true" aria-labelledby="r40srct"><h2 id="r40srct">${esc(tr('{s} 用哪一組算力', { s: seatName(M.id) }))}</h2>`
      + `<p class="sm">${esc(tr('現在在用:{n}({h})', { n: nameOf(x.a, x.pv), h: howOf(x.a) }))}</p>`
      + `<div class="r40srcl" role="radiogroup" aria-label="${esc(tr('算力來源'))}">${rows.join('')}</div>`
      + `<p class="sm dim">${esc(tr('指定的那組最優先;它到上限就照順序暫用下一組，小標變警告色，恢復後這一席下次重開回到它。換來源 = 改花哪一組的錢，要本人驗證;該席下次重開生效，對話照樣帶過去。'))}</p>`
      + (can ? '' : `<p class="sm">${window.r40data && window.r40data.todo ? window.r40data.todo('seat.src') : ''}${esc(tr(' 指定來源:這個功能還沒接上'))}</p>`)
      + (M.msg ? `<p class="sm ${M.msg.bad ? 'bad' : ''}" role="status">${esc(M.msg.text)}</p>` : '')
      + `<div class="acts"><button class="s" type="button" data-r40srcx="no">${esc(M.msg && !M.msg.bad ? tr('關閉') : tr('取消'))}</button><button class="s g" type="button" data-r40srcx="yes"${!can || !changed || M.busy ? ' disabled' : ''}>${esc(M.busy ? tr('送出中…') : tr('換成這一組'))}</button></div></div></div>`;
    const f = box.querySelector('.r40srco.on') || box.querySelector('[data-r40srcx="no"]'); if (f) f.focus();
  }
  // 從設定窗(連點兩下頭像)打開的:關掉選來源的窗就回到那個設定窗(9ad07 r41 空檔第 2 項)
  let BACK = null;
  function close() { const box = $o(); if (box && box.querySelector('.r40srcm')) box.innerHTML = ''; M = null; const b = BACK; BACK = null; if (typeof b === 'function') b(); }
  async function open(id, back) {
    if (!D) await load(true);
    const x = info(id); if (!x) return;
    BACK = typeof back === 'function' ? back : null;
    M = { id, key: x.key, pv: x.pv, pick: (PIN.get(D, x.key) || { id: '' }).id, busy: false, msg: null };
    drawMenu();
    load(true).then(() => { if (M && !M.busy) drawMenu(); }); // 打開時再讀一次，顯示最新的用量
  }
  async function save() {
    if (!M || M.busy || !window.r40owner || !PIN.can(D)) return;
    const m = M, L = accts(m.pv), a = L.find((y) => y.id === m.pick), what = a ? nameOf(a, m.pv) : tr('預設(照 AI 登入順序)');
    const [type, body] = PIN.act(m.key, m.pick);
    m.busy = true; m.msg = null; drawMenu();
    try {
      const r = await window.r40owner.act(type, body, tr('把 {s} 的算力來源換成「{w}」', { s: seatName(m.id), w: what }));
      m.msg = { text: r && r.nothing ? tr('指定的就是現在這一組，沒有改。') : tr('換好了:這一席下次重開時用「{w}」,對話照樣帶過去。', { w: what }) };
    } catch (e) {
      m.msg = { bad: true, text: tr('沒有換:{w}', { w: window.r40owner.said(e) || (e && e.body && e.body.message) || (e && e.code) || tr('連不上') }) };
    }
    m.busy = false;
    await load(true);
    if (M === m) { if (!m.msg.bad) m.pick = (PIN.get(D, m.key) || { id: '' }).id; drawMenu(); }
  }
  // 小標的點擊在捕獲階段吃掉，頭像的單擊 / 雙擊照舊
  function onClick(e) {
    const rw = e.type === 'click' && e.target && e.target.closest && e.target.closest('[data-r40srcrow]');
    if (rw && !rw.disabled) { e.preventDefault(); e.stopImmediatePropagation(); open(rw.dataset.r40srcrow, ROWBACK); return; }
    const t = e.target && e.target.closest && e.target.closest('[data-r40src]');
    if (!t || t.hidden) return;
    e.preventDefault(); e.stopImmediatePropagation();
    if (e.type === 'click') open(t.dataset.r40src);
  }
  for (const k of ['click', 'dblclick', 'pointerdown', 'mousedown']) window.addEventListener(k, onClick, true);
  document.addEventListener('click', (e) => {
    if (!M) return;
    const o = e.target.closest && e.target.closest('[data-r40srcv]');
    if (o) { e.preventDefault(); e.stopImmediatePropagation(); if (!M.busy) { M.pick = o.dataset.r40srcv; M.msg = null; drawMenu(); } return; }
    const b = e.target.closest && e.target.closest('[data-r40srcx]');
    if (b) { e.preventDefault(); e.stopImmediatePropagation(); if (b.dataset.r40srcx === 'yes') save(); else if (!M.busy) close(); }
  }, true);
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && M && !M.busy) { e.preventDefault(); e.stopImmediatePropagation(); close(); } }, true);
  // 60 秒讀一次;看不到這一頁就不讀
  setInterval(() => { const c = chatDoc(); if (!document.hidden && (document.querySelector('[data-r40src]') || (c && c.querySelector('[data-r40src]')))) load(); }, 60000);
  document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });
  window.r40src = { tag, row, paint, open, load, onClick, _TR: TR, tr, _info: info, _pin: PIN, _set: (d) => { D = d; at = Date.now(); } };
})();
