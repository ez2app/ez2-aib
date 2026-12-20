// 問答板(r44,39ac5 12-17;DESIGN-qa-pair-9ad07-1217 r6、18992 QA-FIXTURE e9ed1d979e7fc5bf):對話那一框(chat.html)右側浮出的一層。
//   上緣 = 回覆區頂、下緣 = 打字框 / 按鈕列上方 8 px,貼右;永遠不蓋打字框、按鈕列、送出鈕。回覆區太矮(< 240 px,回到 260 px 才換回)就整個回覆區切成問答。
//   由右往左滑入 + 淡入(CSS transition,r40-qa.css);📌 釘住 = 常駐、回覆區讓位;✕ / Esc / 再按「問答」收起(釘住時只有 ✕)。
//   本席 / 全席兩個分頁;同寬卡;只有最新一則展開，其他收合成兩行(標題 + 大綱,大綱是 aibd 算好的 outline);使用者自己點開的不動。
//   有更新(新問、答填入、答更新)照舊畫面「即時熱度」換位:那一則滑到第 1 位、原位以上各降一格、以下不動;5 秒合併;滑鼠在板上 / 剛捲動時先標 ▲。
//   收合超過 10 則換頁;在第 2 頁以後不拉回，出「▲ n 則更新」。問與答的原文一律不翻(data-no-t)。
//   aibd:qa_list / qa_pin / qa_delete(只有本機配對的內建頁面能用);事件 qa.changed(不帶字)⇒ 重讀;page_prefs 名字 qa_board {pin, tab, per}。
(() => {
  if (window.r40qa) return;
  const TR = { // R22:四語表(鍵 = 繁中)
    en: { '還沒答,就有別的訊息先進來': 'Another message came in before it answered', '問答': 'Q&A', '本席': 'This AI', '全席': 'All AIs', '搜尋問答': 'Search Q&A', '釘住': 'Pin', '取消釘住': 'Unpin', '關閉': 'Close', '你問': 'You asked', '它答': 'It answered', '已更新': 'Updated', '展開全文': 'Show all', '收起全文': 'Show less', '複製': 'Copy', '刪除': 'Delete', '已刪除這一則': 'Deleted this one', '復原': 'Undo', '大綱:': 'Outline: ', '(圖片)': '(picture)', '這一問看起來含密碼或權杖,沒有存': 'This question looked like it held a password or token, so it was not kept', '這一答看起來含密碼或權杖,沒有存': 'This answer looked like it held a password or token, so it was not kept', '太長,只存了前面一段': 'Too long; only the first part was kept', '等它回答…': 'Waiting for its answer…', '沒等到答': 'No answer came', '被下一問蓋掉,沒答完': 'Replaced by the next question before it answered', '沒答完': 'Not answered', '它被停了': 'it was stopped', '它結束了': 'it ended', '出錯了': 'it failed', '這一位已封存': 'this AI is archived', '已封存': 'Archived', '之後有別的訊息進來,這一則不再更新': 'Other messages came in after this, so this one is no longer updated', '還沒有問答': 'No Q&A yet', '滿了,請刪舊的(不會自動丟)': 'Full. Delete old ones (nothing is dropped automatically)', '這一版 AIB 還沒有問答': 'This AIB version has no Q&A yet', '讀不到問答:{w}': 'Could not read Q&A: {w}', '▲ {n} 則更新': '▲ {n} updated', '上一頁': 'Previous page', '下一頁': 'Next page', '同一輪又補了 {n} 句': '{n} more added in the same turn', '把這一則釘在最上面': 'Pin this one to the top', '複製好了': 'Copied', '沒有複製(這個瀏覽器不讓複製)': 'Not copied (this browser does not allow it)', '沒有刪掉:{w}': 'Not deleted: {w}', '沒有釘:{w}': 'Not pinned: {w}', '只看這一位': 'Show only this AI', '讀取中…': 'Loading…', '連不上': 'Cannot connect', '當時沒有記錄，這是現在的名字': 'Not recorded at the time; this is the name now', '現在叫 {n}': 'Now called {n}', '打開這一位': 'Open this AI', '找不到這一位': 'This AI was not found', '自動收回': 'Auto close', '不收': 'Never', '{n} 秒': '{n} s', '自訂': 'Custom', '秒數(3–300)': 'Seconds (3–300)', '請填 3 到 300 的整數': 'Enter a whole number from 3 to 300', '釘住時不會收': 'Never closes while pinned', '這一版 AIB 還不能存,只在這個分頁有效': 'This AIB version cannot save it yet; it applies to this tab only', '沒有存到:{w}': 'Not saved: {w}', '問答板設定': 'Q&A board settings', '可能已在這則回答': 'May already be answered here' },
    ja: { '還沒答,就有別的訊息先進來': '回答の前に別のメッセージが入りました', '問答': 'Q&A', '本席': 'この AI', '全席': 'すべての AI', '搜尋問答': 'Q&A を検索', '釘住': 'ピン留め', '取消釘住': 'ピン留めを外す', '關閉': '閉じる', '你問': 'あなたの質問', '它答': '回答', '已更新': '更新あり', '展開全文': '全文を表示', '收起全文': '短く表示', '複製': 'コピー', '刪除': '削除', '已刪除這一則': 'この 1 件を削除しました', '復原': '元に戻す', '大綱:': '要点:', '(圖片)': '(画像)', '這一問看起來含密碼或權杖,沒有存': 'この質問はパスワードやトークンを含むようなので保存していません', '這一答看起來含密碼或權杖,沒有存': 'この回答はパスワードやトークンを含むようなので保存していません', '太長,只存了前面一段': '長すぎるため最初の部分だけ保存しました', '等它回答…': '回答を待っています…', '沒等到答': '回答が来ませんでした', '被下一問蓋掉,沒答完': '回答の前に次の質問に置き換わりました', '沒答完': '回答なし', '它被停了': '停止されました', '它結束了': '終了しました', '出錯了': 'エラーになりました', '這一位已封存': 'この AI はアーカイブ済みです', '已封存': 'アーカイブ済み', '之後有別的訊息進來,這一則不再更新': 'この後に別のメッセージが来たため、これ以上更新しません', '還沒有問答': 'まだ Q&A がありません', '滿了,請刪舊的(不會自動丟)': 'いっぱいです。古いものを削除してください(自動では消しません)', '這一版 AIB 還沒有問答': 'この版の AIB にはまだ Q&A がありません', '讀不到問答:{w}': 'Q&A を読めません:{w}', '▲ {n} 則更新': '▲ {n} 件更新', '上一頁': '前のページ', '下一頁': '次のページ', '同一輪又補了 {n} 句': '同じターンで {n} 件追加', '把這一則釘在最上面': 'この 1 件を一番上に固定', '複製好了': 'コピーしました', '沒有複製(這個瀏覽器不讓複製)': 'コピーできませんでした(このブラウザでは不可)', '沒有刪掉:{w}': '削除できませんでした:{w}', '沒有釘:{w}': 'ピン留めできませんでした:{w}', '只看這一位': 'この AI だけ表示', '讀取中…': '読み込み中…', '連不上': '接続できません', '當時沒有記錄，這是現在的名字': '当時の記録がないため、今の名前を表示しています', '現在叫 {n}': '今の名前:{n}', '打開這一位': 'この AI を開く', '找不到這一位': 'この AI が見つかりません', '自動收回': '自動で閉じる', '不收': '閉じない', '{n} 秒': '{n} 秒', '自訂': 'カスタム', '秒數(3–300)': '秒数(3–300)', '請填 3 到 300 的整數': '3〜300 の整数を入力してください', '釘住時不會收': 'ピン留め中は閉じません', '這一版 AIB 還不能存,只在這個分頁有效': 'この版の AIB ではまだ保存できず、このタブだけで有効です', '沒有存到:{w}': '保存できませんでした:{w}', '問答板設定': 'Q&A ボードの設定', '可能已在這則回答': 'この回答で答えている可能性があります' },
    ko: { '還沒答,就有別的訊息先進來': '답하기 전에 다른 메시지가 먼저 들어왔습니다', '問答': 'Q&A', '本席': '이 AI', '全席': '모든 AI', '搜尋問答': 'Q&A 검색', '釘住': '고정', '取消釘住': '고정 해제', '關閉': '닫기', '你問': '내 질문', '它答': '답변', '已更新': '업데이트됨', '展開全文': '전체 보기', '收起全文': '짧게 보기', '複製': '복사', '刪除': '삭제', '已刪除這一則': '이 항목을 삭제했습니다', '復原': '되돌리기', '大綱:': '요점: ', '(圖片)': '(이미지)', '這一問看起來含密碼或權杖,沒有存': '이 질문은 비밀번호나 토큰이 들어 있는 것 같아 저장하지 않았습니다', '這一答看起來含密碼或權杖,沒有存': '이 답변은 비밀번호나 토큰이 들어 있는 것 같아 저장하지 않았습니다', '太長,只存了前面一段': '너무 길어서 앞부분만 저장했습니다', '等它回答…': '답변을 기다리는 중…', '沒等到答': '답변이 오지 않았습니다', '被下一問蓋掉,沒答完': '답하기 전에 다음 질문으로 바뀌었습니다', '沒答完': '답변 없음', '它被停了': '중지되었습니다', '它結束了': '종료되었습니다', '出錯了': '오류가 났습니다', '這一位已封存': '이 AI는 보관되었습니다', '已封存': '보관됨', '之後有別的訊息進來,這一則不再更新': '이후 다른 메시지가 들어와 이 항목은 더 이상 업데이트되지 않습니다', '還沒有問答': '아직 Q&A가 없습니다', '滿了,請刪舊的(不會自動丟)': '가득 찼습니다. 오래된 것을 지우세요(자동으로 지우지 않습니다)', '這一版 AIB 還沒有問答': '이 버전의 AIB에는 아직 Q&A가 없습니다', '讀不到問答:{w}': 'Q&A를 읽지 못했습니다: {w}', '▲ {n} 則更新': '▲ {n}건 업데이트', '上一頁': '이전 페이지', '下一頁': '다음 페이지', '同一輪又補了 {n} 句': '같은 차례에 {n}개 더 추가', '把這一則釘在最上面': '이 항목을 맨 위에 고정', '複製好了': '복사했습니다', '沒有複製(這個瀏覽器不讓複製)': '복사하지 못했습니다(이 브라우저에서는 불가)', '沒有刪掉:{w}': '삭제하지 못했습니다: {w}', '沒有釘:{w}': '고정하지 못했습니다: {w}', '只看這一位': '이 AI만 보기', '讀取中…': '불러오는 중…', '連不上': '연결할 수 없습니다', '當時沒有記錄，這是現在的名字': '당시 기록이 없어 지금 이름을 보여 줍니다', '現在叫 {n}': '지금 이름: {n}', '打開這一位': '이 AI 열기', '找不到這一位': '이 AI를 찾을 수 없습니다', '自動收回': '자동으로 닫기', '不收': '닫지 않음', '{n} 秒': '{n}초', '自訂': '직접 입력', '秒數(3–300)': '초(3–300)', '請填 3 到 300 的整數': '3에서 300 사이의 정수를 입력하세요', '釘住時不會收': '고정하면 닫히지 않습니다', '這一版 AIB 還不能存,只在這個分頁有效': '이 버전의 AIB는 아직 저장할 수 없어 이 탭에서만 적용됩니다', '沒有存到:{w}': '저장하지 못했습니다: {w}', '問答板設定': 'Q&A 보드 설정', '可能已在這則回答': '이 답변에서 이미 답했을 수 있습니다' },
  };
  const lg = () => { const l = String((document.documentElement && document.documentElement.lang) || 'zh-TW').toLowerCase(); return /^ja/.test(l) ? 'ja' : /^ko/.test(l) ? 'ko' : /^en/.test(l) ? 'en' : ''; };
  const tr = (s, v) => { const T = TR[lg()], o = (T && T[s]) || s; return v ? o.replace(/\{(\w+)\}/g, (m, k) => (k in v ? String(v[k]) : m)) : o; };
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  // 席代號只認 5 個小寫十六進位字;其他(怪的 by.code、外來字)一律當沒有：畫「@?」、不進 data-st(afb95 L1:data-st 走 style.cssText,esc 不擋 ; 和 ))
  const code = (s) => { const c = String(s || '').replace(/^(seat:)+/, '').replace(/^seat_/, '').slice(0, 5); return /^[0-9a-f]{5}$/.test(c) ? c : ''; };
  const plain = (x) => String(x == null ? '' : x).replace(/[\p{Cc}\p{Cf}]/gu, ''); // 名字去掉控制字元與格式字元(afb95 N;同 ws.js toolPlain),不只靠 aibd
  const full = (c) => { try { const F = parent.R40_FULL || {}; return F[c] || 'seat_' + c; } catch (e) { return 'seat_' + c; } };
  const calm = () => { try { return matchMedia('(prefers-reduced-motion: reduce)').matches; } catch (e) { return false; } };
  const GAP = 5000, SLIDE = 1100, FADE = 900, EASE = 'cubic-bezier(.22,.9,.24,1)', LOW = 240, HIGH = 260, MAXL = 12;
  const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
  const tok = () => { try { return sessionStorage.getItem('aib.page_credential') || ''; } catch (e) { return ''; } };
  async function api(method, path, body) {
    const H = tabH({ Authorization: 'Bearer ' + tok() }); if (body) H['Content-Type'] = 'application/json';
    const r = await fetch(path, { method, headers: H, body: body ? JSON.stringify(body) : undefined, cache: 'no-store', credentials: 'omit' });
    const j = await r.json().catch(() => ({}));
    if (!r.ok) { const e = new Error(j.code || ('HTTP ' + r.status)); e.code = j.code || ''; e.status = r.status; throw e; }
    return j;
  }
  let A = { act: (b) => api('POST', '/api/v1/act', b), get: (p) => api('GET', p) };
  const ST = { open: false, pin: false, tab: 'seat', per: 10, pick: '', room: null, q: '', items: [], byId: {}, order: [], seen: {}, at: 0, page: 0, up: 0, held: false, hover: false, scrolled: 0, user: {}, auto: '', full: {}, err: '', off: false, loaded: false, wide: false, small: false, rev: null, ev: -1, gone: {}, longs: {}, tick: null, prefOk: false, ah: 10, ahRev: null, ahOk: false, ahErr: '', ahBad: false, aht: null, ahHold: 0, ahRow: false, ahC: false };
  const box = () => document.querySelector('.box.ctr');
  const TL = () => document.querySelector('.box.ctr>.gzs:not([hidden])') || document.querySelector('.box.ctr>.tl');
  const room = () => (window.__dlg && typeof window.__dlg.cur === 'string' ? window.__dlg.cur : '');
  const seatOf = () => ST.pick || room();
  const act = (p) => Math.max(Date.parse(p.asked_at) || 0, Date.parse(p.answered_at) || 0);
  const hhmm = (t) => { const d = new Date(t); if (isNaN(d)) return ''; const p = (n) => String(n).padStart(2, '0'), n = new Date(); return (d.toDateString() === n.toDateString() ? '' : p(d.getMonth() + 1) + '/' + p(d.getDate()) + ' ') + p(d.getHours()) + ':' + p(d.getMinutes()); };
  // 誰答的(9ad07 q_981409a8;Andy 12-18「問答 也要帶出 回答的 當時席位是誰」):by = aibd 答的當下記的 {seat, code, name, provider, model, at}。
  //   改過名 ⇒ 寫當時的名字、提示寫現在的;沒有 by(舊的一對、舊 aibd)⇒ 代號 + 現在的名字;沒有 model ⇒ 不寫(不猜)。名字與代號不翻。
  const mdl = (b, m) => { if (!m) return ''; try { const f = parent.r40data && parent.r40data.modelOf; if (typeof f === 'function') return String(f(String(b || ''), String(m))); } catch (e) { /* 不在外框裡 */ } return String(m); };
  function whoOf(p) {
    const by = p.by && typeof p.by === 'object' ? p.by : null, sc = code((by && (by.code || by.seat)) || p.seat), now = plain(p.seat_name);
    if (!by) return { sc, name: now, tip: tr('當時沒有記錄，這是現在的名字'), m: '', at: p.answered_at };
    const then = plain(by.name);
    return { sc, name: then || now, tip: then && now && then !== now ? tr('現在叫 {n}', { n: now }) : '', m: mdl(by.provider, by.model), at: by.at || p.answered_at };
  }
  const whoHtml = (w) => `<button type="button" class="qawho" data-qa="go" data-seat="${esc(w.sc)}" title="${esc([w.tip, tr('打開這一位')].filter(Boolean).join('\n'))}"${w.sc ? ` data-st="--kc:var(--sk-${esc(w.sc)},var(--gold))"` : ''}><span data-no-t>@${esc(w.sc || '?')}${w.name ? ' ' + esc(w.name) : ''}</span></button>`;
  // 同一輪有別席的信進來(qa_list mixed,9ad07 q_59c28246):不寫成單純答完,寫「可能已在這則回答」,點了展開並捲到答的那一段
  const mixHtml = (p) => (p.mixed === true && p.a ? `<button type="button" class="qamix" data-qa="mix">${esc(tr('可能已在這則回答'))}</button>` : '');
  const first = (t, n) => { const s = String(t || '').replace(/\s+/g, ' ').trim(), m = s.match(/^.*?[\u3002\uff01\uff1f!?](?=\s|$)|^.*?[\u3002\uff01\uff1f]/); const x = Array.from(m ? m[0] : s); return x.length > n ? x.slice(0, n).join('') + '…' : x.join(''); };

  // 讀 aibd:這一頁的 qa_list(搜尋時不分頁)
  async function load() {
    const s = seatOf(), b = { type: 'qa_list', scope: ST.tab === 'seat' && s ? 'seat' : 'all', limit: 50 };
    if (b.scope === 'seat') b.seat = full(s);
    if (ST.q) b.q = ST.q.slice(0, 200);
    let r;
    try { r = await A.act(b); ST.err = ''; ST.off = false; }
    catch (e) { ST.off = e && (e.status === 400 || e.status === 404) && /unknown|unsupported|invalid_type|not_found/.test(String(e.code)); ST.err = ST.off ? '' : String((e && e.code) || tr('連不上')); paint(); return; }
    ST.loaded = true; ST.full = (r && r.full) || {};
    const it = Array.isArray(r && r.items) ? r.items.filter((p) => p && typeof p.id === 'string') : [];
    let moved = 0;
    for (const p of it) { const o = ST.seen[p.id], k = act(p) + ':' + (p.turn_n || 0) + ':' + p.state; if (o !== undefined && o !== k) moved++; if (o === undefined && ST.loaded && ST.order.length) moved++; ST.seen[p.id] = k; }
    ST.items = it; ST.byId = Object.fromEntries(it.map((p) => [p.id, p]));
    const sorted = it.filter((p) => !p.pinned && !ST.gone[p.id]).sort((a, b) => act(b) - act(a)).map((p) => p.id);
    const now = Date.now(), quiet = !ST.hover && now - ST.scrolled > 1500;
    if (!ST.order.length || (quiet && now - ST.at >= GAP)) { if (sorted.join() !== ST.order.join()) { ST.order = sorted; ST.at = now; } ST.held = false; }
    else { const known = new Set(sorted); ST.order = ST.order.filter((id) => known.has(id)); for (const id of sorted) if (!ST.order.includes(id)) ST.order.unshift(id); ST.held = sorted.join() !== ST.order.join(); }
    if (moved && ST.page > 0) ST.up += moved;
    const was = ST.auto; ST.auto = ST.order[0] || ''; if (was && was !== ST.auto && ST.user[was] !== true) delete ST.user[was];
    say(); paint();
  }
  // 共同對話(全席)發 seat:null + 全部還沒答的數(b58db 的鈕只認 null)
  const say = () => { const c = room(), n = ST.items.filter((p) => (!c || code(p.seat) === c) && p.state === 'asked' && p.session_live).length; try { window.dispatchEvent(new CustomEvent('r40qa', { detail: { seat: c || null, unanswered: n } })); } catch (e) { /* 舊瀏覽器 */ } };
  // 頁:釘住的另算;每頁 = 最新展開 1 則 + 收合最多 per 則;搜尋時全列
  function pageIds() {
    const P = ST.items.filter((p) => p.pinned && !ST.gone[p.id]).map((p) => p.id), L = ST.order.filter((id) => ST.byId[id] && !ST.gone[id]);
    if (ST.q) return { ids: P.concat(L), pages: 1 };
    const per = ST.per, pages = Math.max(1, 1 + Math.ceil(Math.max(0, L.length - 1 - per) / per));
    if (ST.page >= pages) ST.page = pages - 1;
    const ids = ST.page === 0 ? P.concat(L.slice(0, 1 + per)) : L.slice(1 + per * ST.page, 1 + per * (ST.page + 1));
    return { ids, pages };
  }
  const isOpen = (p) => (ST.user[p.id] !== undefined ? ST.user[p.id] : (ST.q ? true : p.id === ST.auto));
  function stateSay(p) {
    if (p.state === 'asked') return p.session_live ? tr('等它回答…') : tr('沒等到答');
    if (p.state === 'superseded') return tr('被下一問蓋掉,沒答完');
    if (p.state === 'no_answer') return tr('沒答完') + ({ stopped: ' · ' + tr('它被停了'), exited: ' · ' + tr('它結束了'), failed: ' · ' + tr('出錯了'), archived: ' · ' + tr('這一位已封存'), other_write: ' · ' + tr('還沒答,就有別的訊息先進來') }[p.no_answer_why] || '');
    return '';
  }
  function cardsOf(p, from) {
    const C = (Array.isArray(p.cards) ? p.cards : []).filter((c) => c && c.from === from); if (!C.length) return '';
    if (typeof window.r40qaCards === 'function') { try { const h = window.r40qaCards(C, p); if (typeof h === 'string') return h; } catch (e) { /* b58db 的小卡壞了:照下面最小的畫 */ } }
    return `<div class="qacs">${C.map((c) => `<span class="qacd" data-k="${esc(c.kind)}" data-no-t>${esc(c.kind === 'link' ? c.host || c.url : c.name || c.path || '')}</span>`).join('')}</div>`;
  }
  function qText(p) { const b = window.r40qaBtn && typeof window.r40qaBtn.qText === 'function' ? window.r40qaBtn.qText(p) : null; if (typeof b === 'string') return b; return p.secret_withheld && p.secret_withheld.q ? tr('這一問看起來含密碼或權杖,沒有存') : p.attach_only || !p.q ? tr('(圖片)') : p.q; }
  function cardHtml(p, o) {
    const sc = code(p.seat), sp = ST.tab === 'all' ? `<button type="button" class="qasp" data-qa="seat" data-seat="${esc(sc)}" title="${esc(tr('只看這一位'))}"${sc ? ` data-st="--kc:var(--sk-${esc(sc)},var(--gold))"` : ''}><b data-no-t>@${esc(sc || '?')}${plain(p.seat_name) ? ' ' + esc(plain(p.seat_name)) : ''}</b>${p.archived ? ` <i>${esc(tr('已封存'))}</i>` : ''}</button>` : '';
    const t = hhmm(p.answered_at || p.asked_at), grey = p.state === 'superseded' || p.state === 'no_answer' || (p.state === 'asked' && !p.session_live);
    const tools = `<span class="qatl"><button type="button" data-qa="pinone" aria-pressed="${!!p.pinned}" title="${esc(tr('把這一則釘在最上面'))}" aria-label="${esc(tr('把這一則釘在最上面'))}">📌</button><button type="button" data-qa="copy" title="${esc(tr('複製'))}" aria-label="${esc(tr('複製'))}">⧉</button><button type="button" data-qa="del" title="${esc(tr('刪除'))}" aria-label="${esc(tr('刪除'))}">🗑</button></span>`;
    const head = `<div class="qa1"><button type="button" class="qaht" data-qa="fold" aria-expanded="${o}"><span aria-hidden="true">${o ? '▾' : '▸'}</span> <span data-no-t>${esc(first(qText(p), 40))}</span></button><time>${esc(t)}</time>${tools}</div>`;
    const ss = stateSay(p);
    if (!o) {
      const n = (k) => (p.cards || []).filter((c) => c && c.kind === k).length, ic = (n('image') ? ' 📸' + n('image') : '') + (n('link') ? ' 🔗' + n('link') : '') + (n('file') ? ' 📄' + n('file') : '');
      const line2 = grey || p.state === 'asked' ? esc(ss) : `${mixHtml(p)}${esc(tr('大綱:'))}<span data-no-t>${(p.outline || []).slice(0, 5).map((x, i) => esc('①②③④⑤'[i] + ' ' + Array.from(String(x)).slice(0, 12).join(''))).join(' ')}</span>${esc(ic)}`;
      return `<article class="qa" role="listitem" data-qid="${esc(p.id)}"${grey ? ' data-grey' : ''}${p.pinned ? ' data-pin' : ''}>${head}${sp}<p class="qa2">${line2}</p></article>`;
    }
    const md = typeof window.__aibMd === 'function' ? window.__aibMd : null; // 答照對話泡泡同一份 Markdown(ws.js mdHtml:先 esc 再轉)
    const a = p.secret_withheld && p.secret_withheld.a ? `<p class="qan">${esc(tr('這一答看起來含密碼或權杖,沒有存'))}</p>` : p.a ? `<div class="qatx${md ? ' qamd' : ''}${ST.longs[p.id] ? '' : ' qacl'}" data-no-t>${md ? md(p.a) : esc(p.a)}</div>${String(p.a).split('\n').length > MAXL || p.a.length > 900 ? `<button type="button" class="qamore" data-qa="more">${esc(ST.longs[p.id] ? tr('收起全文') : tr('展開全文'))}</button>` : ''}` : '';
    const notes = [p.truncated && (p.truncated.q || p.truncated.a) ? tr('太長,只存了前面一段') : '', p.frozen ? tr('之後有別的訊息進來,這一則不再更新') : '', ss].filter(Boolean).map((x) => `<p class="qan">${esc(x)}</p>`).join('');
    return `<article class="qa on" role="listitem" data-qid="${esc(p.id)}"${grey ? ' data-grey' : ''}>${head}${sp}`
      + `<div class="qaq"><small>${esc(tr('你問'))}${p.q_added ? ' · ' + esc(tr('同一輪又補了 {n} 句', { n: p.q_added })) : ''}</small><div class="qatx" data-no-t>${esc(qText(p))}</div>${cardsOf(p, 'q')}</div>`
      + (p.a || (p.secret_withheld && p.secret_withheld.a) ? `<div class="qaa"><small class="qaby">${((w) => whoHtml(w) + (w.m ? `<span data-no-t> · ${esc(w.m)}</span>` : '') + (w.at ? `<span> · ${esc(hhmm(w.at))}</span>` : ''))(whoOf(p))}${(p.turn_n || 0) > 1 ? `<span> · <b>${esc(tr('已更新'))}</b></span>` : ''}${mixHtml(p) ? `<span> · </span>${mixHtml(p)}` : ''}</small>${a}${cardsOf(p, 'a')}</div>` : '')
      + `${notes}</article>`;
  }

  // 板:一次建好常駐;卡照 id 留著節點，只換有變的那張(R15),換位用 FLIP
  let el = null;
  function build() {
    if (el) return el;
    el = document.createElement('section'); el.className = 'qab'; el.setAttribute('role', 'dialog'); el.setAttribute('aria-label', tr('問答'));
    el.innerHTML = '<header class="qah"><b></b><button type="button" class="qapin" data-qa="pin" aria-pressed="false">📌</button><button type="button" class="qagear" data-qa="gear" aria-expanded="false">⚙</button><button type="button" class="qax" data-qa="x">✕</button></header>'
      + '<div class="qaah" role="group" hidden><span class="qaahl"></span><span class="qaseg">' + ['0', '5', '10', '30', 'c'].map((v) => `<button type="button" data-qa="ah" data-v="${v}" aria-pressed="false"></button>`).join('') + '</span><input class="qaahn" type="number" min="3" max="300" step="1" inputmode="numeric" hidden><small class="qaahm" role="status"></small></div>'
      + '<div class="qatb" role="tablist"><button type="button" role="tab" data-qa="tab" data-v="seat"></button><button type="button" role="tab" data-qa="tab" data-v="all"></button><input class="qas" type="search" maxlength="200" autocomplete="off"></div>'
      + '<button type="button" class="qaup" data-qa="top" hidden></button><div class="qal" role="list"></div><p class="qam" role="status"></p>'
      + '<nav class="qapg" hidden><button type="button" data-qa="prev">‹</button><span></span><button type="button" data-qa="next">›</button></nav>';
    document.body.append(el);
    el.addEventListener('click', onClick);
    el.addEventListener('pointerenter', (e) => { if (e.pointerType !== 'touch') ST.hover = true; poke(); }); el.addEventListener('pointerleave', () => { ST.hover = false; poke(); });
    el.querySelector('.qal').addEventListener('scroll', () => { ST.scrolled = Date.now(); poke(); }, { passive: true });
    for (const t of ['pointerdown', 'keydown', 'input', 'focusin', 'wheel']) el.addEventListener(t, poke, { passive: true }); // 有動作 ⇒ 從頭數(觸控沒有 hover:從最後一次碰算)
    const n = el.querySelector('.qaahn'); n.addEventListener('change', () => ahCustom(n.value)); n.addEventListener('keydown', (e) => { if (e.key === 'Enter') ahCustom(n.value); });
    el.querySelector('.qas').addEventListener('input', (e) => { ST.q = String(e.target.value || '').trim(); clearTimeout(ST.qt); ST.qt = setTimeout(load, 300); });
    return el;
  }
  function paint() {
    if (!el) return;
    const s = seatOf(), grp = !room() && !ST.pick;
    const setT = (q, v) => { const x = el.querySelector(q); if (x && x.textContent !== v) x.textContent = v; };
    setT('.qah b', '💬 ' + tr('問答'));
    for (const b of el.querySelectorAll('[data-qa="tab"]')) { const on = b.dataset.v === (ST.tab === 'seat' && s ? 'seat' : 'all'); b.setAttribute('aria-selected', String(on)); b.textContent = (b.dataset.v === 'seat' ? tr('本席') : tr('全席')); b.disabled = b.dataset.v === 'seat' && grp; }
    const pin = el.querySelector('[data-qa="pin"]'); pin.setAttribute('aria-pressed', String(ST.pin)); pin.title = (ST.pin ? tr('取消釘住') : tr('釘住')); pin.setAttribute('aria-label', pin.title);
    ahPaint();
    const x = el.querySelector('[data-qa="x"]'); x.title = tr('關閉'); x.setAttribute('aria-label', x.title);
    const qs = el.querySelector('.qas'); qs.placeholder = tr('搜尋問答'); qs.setAttribute('aria-label', qs.placeholder);
    const up = el.querySelector('.qaup'); up.hidden = !(ST.page > 0 && ST.up > 0) && !ST.held; up.textContent = tr('▲ {n} 則更新', { n: Math.max(1, ST.up) });
    const m = ST.off ? tr('這一版 AIB 還沒有問答') : ST.err ? tr('讀不到問答:{w}', { w: ST.err }) : !ST.loaded ? tr('讀取中…') : (ST.tab === 'seat' && s ? ST.full.seat : ST.full.all) ? tr('滿了,請刪舊的(不會自動丟)') : !ST.items.length ? tr('還沒有問答') : '';
    setT('.qam', m);
    const { ids, pages } = pageIds(), pg = el.querySelector('.qapg'); pg.hidden = pages < 2;
    setT('.qapg span', (ST.page + 1) + ' / ' + pages); pg.querySelector('[data-qa="prev"]').disabled = ST.page <= 0; pg.querySelector('[data-qa="next"]').disabled = ST.page >= pages - 1;
    pg.querySelector('[data-qa="prev"]').setAttribute('aria-label', tr('上一頁')); pg.querySelector('[data-qa="next"]').setAttribute('aria-label', tr('下一頁'));
    list(ids);
    if (window.r40qaBtn && typeof window.r40qaBtn.thumbs === 'function') { try { window.r40qaBtn.thumbs(el); } catch (e) { /* b58db 的縮圖壞了:卡照樣在 */ } } // 縮圖(b58db r40-qa-btn.js)
  }
  function list(ids) {
    const L = el.querySelector('.qal'), before = {}, nodes = {};
    for (const n of L.children) { nodes[n.dataset.qid] = n; before[n.dataset.qid] = n.getBoundingClientRect().top; }
    const keep = new Set(ids);
    for (const [id, n] of Object.entries(nodes)) if (!keep.has(id)) n.remove();
    let prev = null;
    for (const id of ids) {
      const p = ST.byId[id]; if (!p) continue;
      const h = cardHtml(p, isOpen(p)); let n = nodes[id];
      if (!n) { const t = document.createElement('div'); t.innerHTML = h; n = t.firstChild; n.__h = h; }
      else if (n.__h !== h) { const t = document.createElement('div'); t.innerHTML = h; const nn = t.firstChild; nn.__h = h; n.replaceWith(nn); n = nn; }
      const want = prev ? prev.nextSibling : L.firstChild; if (n !== want) L.insertBefore(n, want);
      prev = n;
    }
    if (calm() || !ST.open) return;
    for (const n of L.children) { // FLIP:只動位置變了的卡;新的淡入
      const id = n.dataset.qid, y = n.getBoundingClientRect().top;
      if (!(id in before)) { if (n.animate && Object.keys(before).length) n.animate([{ opacity: 0 }, { opacity: 1 }], { duration: FADE, easing: 'ease' }); continue; }
      const d = before[id] - y; if (Math.abs(d) > 0.5 && n.animate) n.animate([{ transform: `translateY(${d}px)` }, { transform: 'none' }], { duration: SLIDE, easing: EASE });
    }
  }
  // 位置:量回覆區與打字框 / 按鈕列(.rowb、.ctw、.send、.gz-rep 裡最上面那個)
  function place() {
    if (!el) return;
    const b = box(), t = TL(); if (!b || !t) return;
    const br = b.getBoundingClientRect(), r = t.getBoundingClientRect();
    let bottom = br.bottom;
    for (const s of ['.box.ctr>.rowb', '.box.ctr>.ctw', '.box.ctr>.send', '.box.ctr>.gz-rep', '.box.ctr .rowb']) { const x = document.querySelector(s); if (!x || x.offsetParent === null) continue; const y = x.getBoundingClientRect().top; if (y > r.top && y < bottom) bottom = y; }
    bottom -= 8;
    const h = bottom - r.top;
    if (ST.small ? h >= HIGH : h < LOW) ST.small = !ST.small; // 240 / 260:中間不來回換
    // 左右照打字框那一列(釘住時回覆區會變窄,打字框不動;實走:照外框算會比回覆區多出 22 px)
    const row = ['.box.ctr>.send', '.box.ctr>.ctw'].map((q) => document.querySelector(q)).find((x) => x && x.offsetParent !== null), rr = row ? row.getBoundingClientRect() : r;
    const area = rr.right - rr.left, w = ST.small ? area : Math.round(Math.max(320, Math.min(520, area * 0.4)));
    const right = rr.right, left = Math.max(rr.left, right - w);
    const S = el.style; S.top = Math.round(r.top) + 'px'; S.height = Math.max(0, Math.round(h)) + 'px'; S.left = Math.round(left) + 'px'; S.width = Math.round(right - left) + 'px';
    el.toggleAttribute('data-small', ST.small);
    b.toggleAttribute('data-qapin', ST.pin && ST.open && !ST.small); b.style.setProperty('--qaw', Math.round(right - left + 12) + 'px');
  }
  let ro = null;
  function watch() {
    if (!ro && typeof ResizeObserver === 'function') ro = new ResizeObserver(() => place());
    if (ro) for (const s of ['.box.ctr', '.box.ctr>.tl', '.box.ctr>.gzs', '.box.ctr>.rowb', '.box.ctr>.ctw', '.box.ctr>.send', '.box.ctr>.gz-rep']) { const x = document.querySelector(s); if (x && !x.__qaro) { x.__qaro = 1; ro.observe(x); } }
    place();
  }
  // 事件:qa.changed 不帶字 ⇒ 重讀;types 篩選不收時改成每 5 秒重讀
  async function tick() {
    ST.tick = null; if (!ST.open) return;
    const r = room(); if (r !== ST.room) { ST.room = r; ST.pick = ''; ST.tab = r ? 'seat' : 'all'; ST.order = []; ST.user = {}; ST.page = 0; ST.up = 0; await load(); }
    try {
      if (ST.push) { ST.tick = setTimeout(tick, 3000); return; } // ws.js 已經在讀事件,收到 qa.changed 會發 r40qa:changed(b58db):不再自己讀
      if (ST.ev < 0) { const t = await A.get('/api/v1/events?tail=1&limit=1&types=qa.changed'); ST.ev = Number(t && t.next_cursor) || 0; }
      else { const e = await A.get('/api/v1/events?cursor=' + ST.ev + '&limit=50&types=qa.changed'); if (e && e.next_cursor != null) ST.ev = Number(e.next_cursor); if (e && Array.isArray(e.events) && e.events.some((x) => x && x.type === 'qa.changed')) await load(); else if (ST.held) await load(); }
      ST.tick = setTimeout(tick, 3000);
    } catch (e) { await load(); ST.tick = setTimeout(tick, 5000); }
  }
  // 設定存 aibd page_prefs qa_board;讀不到 ⇒ 只記在這一頁(不寫瀏覽器)
  async function prefs() { try { const j = await A.get('/api/v1/prefs/qa_board'); const v = j && j.value; ST.rev = Number(j && j.revision); ST.prefOk = Number.isFinite(ST.rev); if (v && typeof v === 'object') { ST.pin = v.pin === true; if (v.tab === 'all' || v.tab === 'seat') ST.tab = v.tab; if ([5, 10, 20].includes(v.per)) ST.per = v.per; } } catch (e) { ST.prefOk = false; } }
  async function save(n) {
    if (!ST.prefOk) return;
    try { const r = await A.act({ type: 'prefs_set', name: 'qa_board', expected_revision: ST.rev, value: { pin: ST.pin, tab: ST.tab, per: ST.per } }); ST.rev = Number(r && r.revision) || ST.rev + 1; }
    catch (e) { if (e && e.status === 409 && !(n >= 2)) { const keep = { pin: ST.pin, tab: ST.tab, per: ST.per }; await prefs(); Object.assign(ST, keep); return save((n || 0) + 1); } }
  }
  // 自動收回(9ad07 q_74f40e4b;Andy 12-18「要有個設定，n秒不動、或未 hover 他就要收回去」):整塊板一個計時器，收起時清掉;不每秒重畫。
  //   沒釘住 + 游標不在板上 + 板上 n 秒沒動作 ⇒ 照原本的滑出收起。進板、捲動、點、打字、鍵盤焦點在裡面移動 ⇒ 從頭數;新答案進來不重數、也不打開。
  //   不收:釘住、游標在板上(停著也算:人可能在讀)、搜尋框有字且焦點在那裡、刪除的「復原」還在、從板上開的大圖 / 預覽還開著(hold)。分頁在背景不數,回來從 n 重數。
  //   設定存 aibd page_prefs qa_autohide {sec}(0 = 不收;不是 qa_board 的鍵：退版本 qa_board 照樣能用);這版 aibd 沒有這個名字 ⇒ 只放這個分頁(sessionStorage)並在那一列說。
  const AHK = 'aib.r40.qa_autohide';
  const ahOk = (v) => Number.isInteger(v) && (v === 0 || (v >= 3 && v <= 300));
  function blocked() {
    if (ST.pin || ST.hover || ST.ahHold > 0 || Object.keys(ST.gone).length) return true;
    const q = el && el.querySelector('.qas'); return !!(q && q.value && document.activeElement === q);
  }
  function arm() {
    clearTimeout(ST.aht); ST.aht = null;
    if (!ST.open || ST.pin || !(ST.ah > 0) || document.hidden) return;
    ST.aht = setTimeout(() => { ST.aht = null; if (!ST.open) return; if (blocked()) return arm(); close(); }, ST.ah * 1000);
  }
  function poke() { if (ST.open) arm(); }
  async function ahLoad() {
    try { const j = await A.get('/api/v1/prefs/qa_autohide'); const r = Number(j && j.revision); if (!Number.isFinite(r)) throw new Error('prefs qa_autohide'); ST.ahRev = r; ST.ahOk = true; const v = j.value && j.value.sec; if (ahOk(v)) ST.ah = v; }
    catch (e) { ST.ahOk = false; ST.ahRev = -1; try { const v = Number(sessionStorage.getItem(AHK)); if (sessionStorage.getItem(AHK) !== null && ahOk(v)) ST.ah = v; } catch (x) { /* 這個分頁不能存 */ } }
  }
  async function ahSave(n) {
    if (!ST.ahOk) { try { sessionStorage.setItem(AHK, String(ST.ah)); } catch (x) { /* 這個分頁不能存:照樣生效 */ } return; }
    try { const r = await A.act({ type: 'prefs_set', name: 'qa_autohide', expected_revision: ST.ahRev, value: { sec: ST.ah } }); ST.ahRev = Number(r && r.revision) || ST.ahRev + 1; ST.ahErr = ''; }
    catch (e) { if (e && e.status === 409 && !(n >= 2)) { const keep = ST.ah; await ahLoad(); ST.ah = keep; return ahSave((n || 0) + 1); } ST.ahErr = String((e && e.code) || tr('連不上')); }
    ahPaint();
  }
  function ahSet(v) { ST.ah = v; ST.ahBad = false; arm(); ahPaint(); return ahSave(); }
  function ahCustom(t) { const v = Number(String(t).trim()); if (!/^\d+$/.test(String(t).trim()) || v < 3 || v > 300) { ST.ahBad = true; return ahPaint(); } return ahSet(v); }
  function ahPaint() {
    if (!el) return; const row = el.querySelector('.qaah'), g = el.querySelector('[data-qa="gear"]'); if (!row || !g) return;
    g.setAttribute('aria-expanded', String(ST.ahRow)); g.title = tr('問答板設定'); g.setAttribute('aria-label', g.title); row.hidden = !ST.ahRow;
    row.querySelector('.qaahl').textContent = tr('自動收回'); row.setAttribute('aria-label', tr('自動收回'));
    const preset = [0, 5, 10, 30].includes(ST.ah) && !ST.ahC;
    for (const b of row.querySelectorAll('[data-qa="ah"]')) { const v = b.dataset.v; b.textContent = v === '0' ? tr('不收') : v === 'c' ? tr('自訂') : tr('{n} 秒', { n: v }); b.setAttribute('aria-pressed', String(v === 'c' ? !preset : preset && Number(v) === ST.ah)); b.disabled = ST.pin; }
    const n = row.querySelector('.qaahn'); n.hidden = preset; n.placeholder = tr('秒數(3–300)'); n.setAttribute('aria-label', n.placeholder); n.disabled = ST.pin; if (!preset && document.activeElement !== n) n.value = ST.ah > 0 ? String(ST.ah) : ''; n.toggleAttribute('aria-invalid', ST.ahBad);
    row.querySelector('.qaahm').textContent = ST.pin ? tr('釘住時不會收') : ST.ahBad ? tr('請填 3 到 300 的整數') : ST.ahErr ? tr('沒有存到:{w}', { w: ST.ahErr }) : !ST.ahOk && ST.ahRev !== null ? tr('這一版 AIB 還不能存,只在這個分頁有效') : '';
  }
  async function open() {
    build(); if (ST.open) return;
    if (ST.rev === null) await prefs();
    if (ST.ahRev === null) await ahLoad();
    ST.open = true; ST.room = room(); if (!ST.room) ST.tab = 'all';
    watch(); paint();
    (window.requestAnimationFrame || ((f) => setTimeout(f, 0)))(() => { el.setAttribute('data-open', ''); place(); });
    arm(); await load(); say(); if (!ST.tick) ST.tick = setTimeout(tick, 3000);
    const f = el.querySelector(ST.pin ? '.qas' : '[data-qa="x"]'); if (f) f.focus({ preventScroll: true });
  }
  function close() {
    if (!el || !ST.open) return;
    ST.open = false; el.removeAttribute('data-open'); clearTimeout(ST.tick); ST.tick = null; clearTimeout(ST.aht); ST.aht = null;
    if (ST.pin) { ST.pin = false; save(); }
    place(); say();
  }
  const toggle = () => (ST.open ? (ST.pin ? undefined : close()) : open()); // 釘住時再按「問答」不收(只有 ✕)
  async function onClick(e) {
    const b = e.target.closest('[data-qa]'); if (!b || !el.contains(b)) return;
    const k = b.dataset.qa, card = b.closest('[data-qid]'), id = card && card.dataset.qid, p = id && ST.byId[id];
    if (k === 'x') return close();
    if (k === 'go') { const g = window.__dlg, sc = b.dataset.seat; if (g && typeof g.go === 'function') g.go(sc); if (!g || g.cur !== sc) toast(tr('找不到這一位')); return; } // 點誰答的 ⇒ 打開那一位
    if (k === 'pin') { ST.pin = !ST.pin; save(); place(); arm(); return paint(); }
    if (k === 'gear') { ST.ahRow = !ST.ahRow; return ahPaint(); }
    if (k === 'ah') { if (ST.pin) return; if (b.dataset.v === 'c') { ST.ahC = true; ahPaint(); const n = el.querySelector('.qaahn'); if (n) n.focus({ preventScroll: true }); return; } ST.ahC = false; return ahSet(Number(b.dataset.v)); }
    if (k === 'tab') { ST.tab = b.dataset.v; if (ST.tab === 'all') ST.pick = ''; ST.order = []; ST.user = {}; ST.page = 0; save(); paint(); return load(); }
    if (k === 'seat') { ST.pick = b.dataset.seat; ST.tab = 'seat'; ST.order = []; ST.user = {}; ST.page = 0; paint(); return load(); }
    if (k === 'top') { ST.page = 0; ST.up = 0; ST.at = 0; return load(); }
    if (k === 'prev' || k === 'next') { ST.page = Math.max(0, ST.page + (k === 'next' ? 1 : -1)); if (ST.page === 0) ST.up = 0; el.querySelector('.qal').scrollTop = 0; return paint(); }
    if (!p) return;
    if (k === 'fold') { ST.user[id] = !isOpen(p); return paint(); }
    if (k === 'more') { ST.longs[id] = !ST.longs[id]; return paint(); }
    if (k === 'mix') { ST.user[id] = true; paint(); const a = el.querySelector(`[data-qid="${id}"] .qaa`); if (a && a.scrollIntoView) a.scrollIntoView({ block: 'start', behavior: calm() ? 'auto' : 'smooth' }); return; }
    if (k === 'copy') { const t = tr('你問') + ':' + qText(p) + (p.a ? '\n' + tr('它答') + ':' + p.a : ''); try { await navigator.clipboard.writeText(t); toast(tr('複製好了')); } catch (x) { toast(tr('沒有複製(這個瀏覽器不讓複製)')); } return; }
    if (k === 'pinone') { try { await A.act({ type: 'qa_pin', id, on: !p.pinned }); } catch (x) { toast(tr('沒有釘:{w}', { w: (x && x.code) || tr('連不上') })); } ST.at = 0; return load(); }
    if (k === 'del') { // 不問確認、10 秒內可復原:10 秒後才送 qa_delete
      ST.gone[id] = setTimeout(async () => { try { await A.act({ type: 'qa_delete', id }); } catch (x) { toast(tr('沒有刪掉:{w}', { w: (x && x.code) || tr('連不上') })); } delete ST.gone[id]; load(); }, 10000);
      toast(tr('已刪除這一則'), () => { clearTimeout(ST.gone[id]); delete ST.gone[id]; paint(); }); return paint();
    }
  }
  function toast(m, undo) {
    if (!el) return; let t = el.querySelector('.qato'); if (!t) { t = document.createElement('p'); t.className = 'qato'; t.setAttribute('role', 'status'); el.append(t); }
    t.textContent = m; if (undo) { const u = document.createElement('button'); u.type = 'button'; u.textContent = tr('復原'); u.addEventListener('click', () => { undo(); t.hidden = true; }); t.append(' ', u); }
    t.hidden = false; clearTimeout(t.__t); t.__t = setTimeout(() => { t.hidden = true; }, undo ? 10000 : 2600);
  }
  if (typeof addEventListener === 'function') addEventListener('r40qa:changed', () => { ST.push = true; if (ST.open) load(); });
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && ST.open && !ST.pin && (!document.activeElement || document.activeElement === document.body || el.contains(document.activeElement))) { e.preventDefault(); close(); } });
  if (typeof addEventListener === 'function') addEventListener('resize', () => place());
  document.addEventListener('visibilitychange', () => { if (document.hidden) { clearTimeout(ST.aht); ST.aht = null; } else poke(); }); // 背景不數;回來從 n 重數
  if (typeof MutationObserver === 'function') new MutationObserver(() => { if (el) { el.setAttribute('aria-label', tr('問答')); paint(); } }).observe(document.documentElement, { attributes: true, attributeFilter: ['lang'] });
  if (typeof document.createElement === 'function') { const c = document.createElement('link'); c.rel = 'stylesheet'; c.href = 'r40-qa.css'; (document.head || document.documentElement).append(c); }
  window.r40qa = {
    open, close, toggle, isOpen: () => ST.open, pinned: () => ST.pin,
    hold(on) { ST.ahHold = Math.max(0, ST.ahHold + (on ? 1 : -1)); if (!on) poke(); }, // 從板上開的大圖 / 預覽:開著時叫 hold(true)、關了 hold(false)
    unanswered: (c) => ST.items.filter((p) => code(p.seat) === (c || room()) && p.state === 'asked' && p.session_live).length,
    tr, _TR: TR, _st: ST, _load: load, _paint: paint, _place: place, _card: cardHtml, _who: whoOf, _click: onClick, _arm: arm, _ahLoad: ahLoad, _ahSet: ahSet, _ahCustom: ahCustom, _ahPaint: ahPaint, _pageIds: pageIds, _isOpen: isOpen, _tick: tick, _prefs: prefs, _save: save, _use(o) { A = Object.assign({}, A, o); }, _bind(x) { el = x; }, // ws-static / 實走在 vm 或頁面裡換假的 aibd
  };
})();
