// AI 開發流程:合版後清理(dev-flow.html 打開一個專案後的「合版後清理」;乙段 6.3 做法 r2,aeb5c r1/r2、afb95 r1/r2;
// 規定 R2、R15、R16、R22、R23、R24、R25)。
// 規矩:
//   1. 只用 /api/v1:讀 GET /api/v1/dev-flow/afterclean,項目名稱讀 GET /api/v1/dev-flow/items/{id}(一項讀一次);
//      寫 POST /api/v1/act:dev_flow_cleanup_confirm(清單 id)、dev_flow_afterclean_list、dev_flow_afterclean_restore
//      (crates/aibd/docs/dev-flow-api.md)。
//   2. 不輪詢(R2、R15、R16):不自己接事件串流,只聽 dev-flow.js 轉來的每一塊('dfw:event'),dev_flow.afterclean.* 才重讀;
//      打開專案、回到前景、自己做完一件事時讀一次;藏起來不讀不畫。什麼時候到期是 AIB 的計時器(dev_flow.clean_due),這裡不計時。
//   3. 路徑、分支名是工作夾裡的字,AI 說的話是 AI 的字:一律 textContent,不用 HTML 字串;AI 說的只寫成「AI 說」,不當成核過(R24)。
//   4. 清之前一定先列出、再按一次確定(不用瀏覽器的確認框);沒辦法核的那份照實寫原因,什麼都不清(R25)。
//   5. 每按一次新鑰匙;連不上之後同一件事再按,送同一把(不會做兩次)。
//   6. 畫面不出現內部名字(R23);字四語(R22),語系同工作區(aib.ws.lang),四語同 docs/i18n/GLOSSARY-aib2.json 的 ui.devflow.afterclean.*。
'use strict';
(() => {
  const KEY = 'aib.page_credential'; // 同 dev-flow.js:配對交換頁存在這個分頁的 sessionStorage
  const EV_PREFIX = 'dev_flow.afterclean.'; // aib_core::flowrec::event AFTERCLEAN_DUE、AFTERCLEAN_CHANGED
  const MARKS = ['checked', 'ai_missed', 'ai_said'];
  const KINDS = ['file', 'link', 'build', 'branch'];
  const WHYS = ['tracked', 'gone', 'link_above', 'busy', 'work_open', 'other_disk', 'move_failed', 'trash_not_real', 'cannot_check', 'repo_unsafe', 'not_on_mainline', 'copy_on_it', 'author_on_it', 'upstream_of_another', 'head_moved', 'packed_refs_delete_by_hand', 'ai_said_only', 'too_many', 'index_unreadable', 'refs_unreadable', 'config_unreadable', 'folder_unreadable'];
  const RESULTS = ['trashed', 'branch_waits', 'cleaned', 'partly', 'purged', 'branch_deleted', 'branch_restored', 'restored', 'kept', 'left'];
  const W_ALL = {
    'zh-TW': { head: "合版後清理", none: "合回、驗收過 24 小時以後，這裡列出這次工作在工作夾留下的東西；你按確定才清。", at: "列出於 {at}", m_checked: "AIB 核過", m_ai_missed: "AI 沒報", m_ai_said: "AI 說的", said: "AI 說:{text}", k_file: "檔案", k_link: "連結", k_build: "編譯產物", k_branch: "分支", nothing: "沒有留下東西。", cannot: "這一份沒辦法核，什麼都不清:{why}", confirm: "清理…", sure: "檔案移到 AIB 的垃圾桶(7 天內可以救回，除非你先清空待刪)；分支 7 天後再核一次才刪。確定嗎?", yes: "確定清理", cancel: "取消", again: "重新列出", expired: "這份清單超過 10 分鐘了，請重新列出。", confirmed: "已確認清理", wait_head: "在垃圾桶裡等 7 天的", until: "{at} 以後刪", restore: "救回", keep: "留著不刪", ended_head: "最近處理的", restored_to: "已救回到 {path}", moved_aside: "原來的地方不能放，已放在 {path}", done: "清好了:{each}", win: "Windows 這一版只列出，不清。", w_tracked: "已提交的檔案不清", w_gone: "已經不在了", w_link_above: "路上有連結，不碰", w_busy: "有程式在用這個工作夾", w_work_open: "這位 AI 還有工作開著", w_other_disk: "在別的磁碟上，不搬", w_move_failed: "搬不動", w_trash_not_real: "垃圾桶不是一般的資料夾", w_cannot_check: "沒辦法核", w_repo_unsafe: "作者那邊的設定 AIB 不在裡面執行", w_not_on_mainline: "還沒併進主線", w_copy_on_it: "還有工作夾在這個分支上", w_author_on_it: "作者那邊正用著這個分支", w_upstream_of_another: "別的分支跟著它", w_head_moved: "分支動過了", w_packed_refs_delete_by_hand: "這個分支請你自己刪", w_ai_said_only: "只是 AI 說的，不清", w_too_many: "檔案太多，沒辦法核", w_index_unreadable: "讀不懂工作夾記的檔案清單", w_refs_unreadable: "讀不懂分支", w_config_unreadable: "讀不懂工作夾的設定", w_folder_unreadable: "工作夾讀不到", r_trashed: "移到垃圾桶", r_branch_waits: "分支等 7 天", r_cleaned: "已刪", r_partly: "刪了一部分", r_purged: "已刪", r_branch_deleted: "分支已刪", r_branch_restored: "分支留著", r_restored: "已救回", r_kept: "留著", r_left: "沒清", e_read: "讀不到清理清單，稍後回到這一頁再看。", e_act: "沒做成，再按一次。", e_net: "連不上，再按一次(同一件事不會做兩次)。", e_page: "這個頁面不能做這件事，請用 AIB 內建的頁面。", e_changed: "工作夾換了，請重新列出。", e_used: "這份清單已經清過了。", e_ended: "這一項已經救回或刪掉了。", e_not_due: "還不到時候:要合回、驗收過 24 小時。" },
    'en': { head: "Cleanup after merging", none: "24 hours after a merge back is accepted, what the work left in its folder is listed here; nothing is cleaned until you confirm.", at: "Listed {at}", m_checked: "Checked by AIB", m_ai_missed: "The AI did not report it", m_ai_said: "The AI says", said: "The AI says: {text}", k_file: "File", k_link: "Link", k_build: "Build output", k_branch: "Branch", nothing: "Nothing was left.", cannot: "This one cannot be checked; nothing is cleaned: {why}", confirm: "Clean up…", sure: "Files go to AIB's trash (you can bring them back for 7 days, unless you empty the trash first); branches are checked again after 7 days before they are deleted. Go ahead?", yes: "Clean up", cancel: "Cancel", again: "List again", expired: "This list is more than 10 minutes old; list it again.", confirmed: "Cleanup confirmed", wait_head: "Waiting 7 days in the trash", until: "Deleted after {at}", restore: "Bring back", keep: "Keep it", ended_head: "Recently handled", restored_to: "Brought back to {path}", moved_aside: "Its old place was not free; it is at {path}", done: "Cleaned: {each}", win: "On Windows this version only lists; nothing is cleaned.", w_tracked: "Committed files are not cleaned", w_gone: "Not there any more", w_link_above: "A link on the way; not touched", w_busy: "A program is using this folder", w_work_open: "This AI still has work open", w_other_disk: "On another disk; not moved", w_move_failed: "Could not be moved", w_trash_not_real: "The trash is not a plain folder", w_cannot_check: "Cannot be checked", w_repo_unsafe: "AIB does not run in the author's repository with its settings", w_not_on_mainline: "Not merged into the main line yet", w_copy_on_it: "A folder is still on this branch", w_author_on_it: "The author is using this branch", w_upstream_of_another: "Another branch follows it", w_head_moved: "The branch moved", w_packed_refs_delete_by_hand: "Please delete this branch yourself", w_ai_said_only: "Only the AI says so; not cleaned", w_too_many: "Too many files to check", w_index_unreadable: "The folder's list of files could not be read", w_refs_unreadable: "The branches could not be read", w_config_unreadable: "The folder's settings could not be read", w_folder_unreadable: "The folder could not be read", r_trashed: "Moved to the trash", r_branch_waits: "Branch waits 7 days", r_cleaned: "Deleted", r_partly: "Partly deleted", r_purged: "Deleted", r_branch_deleted: "Branch deleted", r_branch_restored: "Branch kept", r_restored: "Brought back", r_kept: "Kept", r_left: "Not cleaned", e_read: "The cleanup could not be read; come back to this page later.", e_act: "That did not go through; press again.", e_net: "Cannot connect; press again (it will not be done twice).", e_page: "This page cannot do that; use the page built into AIB.", e_changed: "The folder changed; list it again.", e_used: "This list was cleaned already.", e_ended: "This one was brought back or deleted already.", e_not_due: "Not yet: it needs a merge back and 24 hours after it is accepted." },
    'ja': { head: "マージ後の片付け", none: "マージが受け入れられて 24 時間たつと、作業がフォルダーに残したものがここに並びます。確定するまで何も片付けません。", at: "{at} に一覧", m_checked: "AIB が確認", m_ai_missed: "AI の報告なし", m_ai_said: "AI の申告", said: "AI の申告:{text}", k_file: "ファイル", k_link: "リンク", k_build: "ビルド成果物", k_branch: "ブランチ", nothing: "残したものはありません。", cannot: "これは確認できないので、何も片付けません:{why}", confirm: "片付ける…", sure: "ファイルは AIB のゴミ箱へ移します(7 日以内なら戻せます。先にゴミ箱を空にした場合は戻せません)。ブランチは 7 日後にもう一度確認してから削除します。よろしいですか?", yes: "片付ける", cancel: "キャンセル", again: "一覧し直す", expired: "この一覧は 10 分以上前のものです。一覧し直してください。", confirmed: "片付けを確定しました", wait_head: "ゴミ箱で 7 日待っているもの", until: "{at} 以降に削除", restore: "戻す", keep: "残す", ended_head: "最近の処理", restored_to: "{path} に戻しました", moved_aside: "元の場所に置けないので {path} に置きました", done: "片付けました:{each}", win: "Windows ではこの版は一覧だけで、片付けません。", w_tracked: "コミット済みのファイルは片付けません", w_gone: "もうありません", w_link_above: "途中にリンクがあるので触りません", w_busy: "プログラムがこのフォルダーを使っています", w_work_open: "この AI はまだ作業中です", w_other_disk: "別のディスクにあるので移しません", w_move_failed: "移せませんでした", w_trash_not_real: "ゴミ箱が普通のフォルダーではありません", w_cannot_check: "確認できません", w_repo_unsafe: "作者のリポジトリの設定では AIB は動きません", w_not_on_mainline: "まだ本線に入っていません", w_copy_on_it: "まだこのブランチにいるフォルダーがあります", w_author_on_it: "作者がこのブランチを使っています", w_upstream_of_another: "別のブランチがこれを追っています", w_head_moved: "ブランチが動きました", w_packed_refs_delete_by_hand: "このブランチはご自分で削除してください", w_ai_said_only: "AI の申告だけなので片付けません", w_too_many: "ファイルが多すぎて確認できません", w_index_unreadable: "フォルダーのファイル一覧を読めません", w_refs_unreadable: "ブランチを読めません", w_config_unreadable: "フォルダーの設定を読めません", w_folder_unreadable: "フォルダーを読めません", r_trashed: "ゴミ箱へ移動", r_branch_waits: "ブランチは 7 日待ち", r_cleaned: "削除済み", r_partly: "一部削除", r_purged: "削除済み", r_branch_deleted: "ブランチ削除済み", r_branch_restored: "ブランチを残す", r_restored: "戻しました", r_kept: "残しました", r_left: "片付けていません", e_read: "片付けの一覧を読めませんでした。あとでこのページに戻ってください。", e_act: "できませんでした。もう一度押してください。", e_net: "接続できません。もう一度押してください(二重には行われません)。", e_page: "このページではできません。AIB に内蔵のページを使ってください。", e_changed: "フォルダーが変わりました。一覧し直してください。", e_used: "この一覧はもう片付けました。", e_ended: "これはもう戻したか削除しました。", e_not_due: "まだです:マージして、受け入れから 24 時間たってからです。" },
    'ko': { head: "병합 후 정리", none: "병합이 받아들여지고 24시간이 지나면, 작업이 폴더에 남긴 것이 여기 나옵니다. 확인하기 전에는 아무것도 정리하지 않습니다.", at: "{at}에 목록", m_checked: "AIB 확인", m_ai_missed: "AI가 보고하지 않음", m_ai_said: "AI가 말한 것", said: "AI가 말함: {text}", k_file: "파일", k_link: "링크", k_build: "빌드 결과물", k_branch: "브랜치", nothing: "남긴 것이 없습니다.", cannot: "이것은 확인할 수 없어 아무것도 정리하지 않습니다: {why}", confirm: "정리…", sure: "파일은 AIB 휴지통으로 옮깁니다(7일 안에 되살릴 수 있음. 휴지통을 먼저 비우면 안 됨). 브랜치는 7일 뒤 다시 확인하고 지웁니다. 진행할까요?", yes: "정리하기", cancel: "취소", again: "다시 목록 만들기", expired: "이 목록은 10분이 넘었습니다. 다시 목록을 만드세요.", confirmed: "정리를 확인함", wait_head: "휴지통에서 7일 기다리는 것", until: "{at} 이후 삭제", restore: "되살리기", keep: "남겨 두기", ended_head: "최근 처리", restored_to: "{path}(으)로 되살렸습니다", moved_aside: "원래 자리에 둘 수 없어 {path}에 두었습니다", done: "정리함: {each}", win: "Windows에서는 이번 버전이 목록만 보여 주고 정리하지 않습니다.", w_tracked: "커밋된 파일은 정리하지 않음", w_gone: "이미 없음", w_link_above: "가는 길에 링크가 있어 건드리지 않음", w_busy: "프로그램이 이 폴더를 쓰는 중", w_work_open: "이 AI에 아직 열린 작업이 있음", w_other_disk: "다른 디스크에 있어 옮기지 않음", w_move_failed: "옮기지 못함", w_trash_not_real: "휴지통이 일반 폴더가 아님", w_cannot_check: "확인할 수 없음", w_repo_unsafe: "작성자 저장소 설정으로는 AIB가 실행하지 않음", w_not_on_mainline: "아직 본선에 병합되지 않음", w_copy_on_it: "아직 이 브랜치에 있는 폴더가 있음", w_author_on_it: "작성자가 이 브랜치를 쓰는 중", w_upstream_of_another: "다른 브랜치가 이것을 따라감", w_head_moved: "브랜치가 움직임", w_packed_refs_delete_by_hand: "이 브랜치는 직접 지워 주세요", w_ai_said_only: "AI가 말한 것뿐이라 정리하지 않음", w_too_many: "파일이 너무 많아 확인할 수 없음", w_index_unreadable: "폴더의 파일 목록을 읽을 수 없음", w_refs_unreadable: "브랜치를 읽을 수 없음", w_config_unreadable: "폴더 설정을 읽을 수 없음", w_folder_unreadable: "폴더를 읽을 수 없음", r_trashed: "휴지통으로 옮김", r_branch_waits: "브랜치 7일 대기", r_cleaned: "삭제함", r_partly: "일부 삭제", r_purged: "삭제함", r_branch_deleted: "브랜치 삭제함", r_branch_restored: "브랜치 남김", r_restored: "되살림", r_kept: "남김", r_left: "정리 안 함", e_read: "정리 목록을 읽지 못했습니다. 나중에 이 페이지로 돌아오세요.", e_act: "되지 않았습니다. 다시 누르세요.", e_net: "연결할 수 없습니다. 다시 누르세요(두 번 처리되지 않습니다).", e_page: "이 페이지에서는 할 수 없습니다. AIB 내장 페이지를 쓰세요.", e_changed: "폴더가 바뀌었습니다. 다시 목록을 만드세요.", e_used: "이 목록은 이미 정리했습니다.", e_ended: "이것은 이미 되살렸거나 지웠습니다.", e_not_due: "아직입니다: 병합하고 받아들인 지 24시간이 지나야 합니다." },
  };
  const lang = (() => { try { const v = localStorage.getItem('aib.ws.lang'); if (/^(zh-TW|en|ja|ko)$/.test(v)) return v; } catch (e) { /* 讀不到就看瀏覽器 */ } const l = String((navigator.languages && navigator.languages[0]) || navigator.language || '').toLowerCase(); return /^zh/.test(l) ? 'zh-TW' : /^ja/.test(l) ? 'ja' : /^ko/.test(l) ? 'ko' : /^en/.test(l) ? 'en' : 'zh-TW'; })();
  const W = W_ALL[lang];
  const $ = (id) => document.getElementById(id);
  const fill = (t, o) => String(t).replace(/\{(\w+)\}/g, (m, k) => (k in o ? String(o[k]) : m));
  const fmtAt = (s) => { const d = new Date(typeof s === 'number' ? s : String(s || '')); if (s === undefined || s === null || s === '' || isNaN(d)) return ''; try { return d.toLocaleString(lang, { dateStyle: 'medium', timeStyle: 'short' }); } catch (e) { return d.toLocaleString(); } };
  const sizeText = (b) => { const n = Number(b) || 0; return n >= 1e9 ? (Math.round(n / 1e8) / 10) + ' GB' : n >= 1e6 ? Math.round(n / 1e6) + ' MB' : n >= 1e3 ? Math.round(n / 1e3) + ' KB' : n + ' B'; };
  const newKey = () => {
    if (crypto.randomUUID) return crypto.randomUUID();
    const b = new Uint8Array(16); crypto.getRandomValues(b);
    return Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');
  };
  const arr = (v) => (Array.isArray(v) ? v.filter((x) => x && typeof x === 'object') : []);
  const word = (prefix, list, code) => (list.includes(code) ? W[prefix + code] : W.w_cannot_check);
  const outcome = (code) => (RESULTS.includes(code) ? W['r_' + code] : word('w_', WHYS, code)); // 沒清的寫原因
  function el(tag, cls, text) { const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e; }
  function btn(text, fn, cls) { const b = el('button', 'k' + (cls ? ' ' + cls : ''), text); b.type = 'button'; b.addEventListener('click', fn); return b; }
  function token() { try { return sessionStorage.getItem(KEY) || ''; } catch (e) { return ''; } }
  async function call(method, path, body) {
    const t = token();
    if (!t) return { ok: false, status: 401, code: 'no_credential', body: {} };
    const h = { Accept: 'application/json', Authorization: 'Bearer ' + t };
    const init = { method, headers: h, cache: 'no-store', credentials: 'omit' };
    if (body !== undefined) { h['Content-Type'] = 'application/json'; init.body = JSON.stringify(body); }
    let r;
    try { r = await fetch(path, init); } catch (e) { return { ok: false, status: 0, code: 'offline', body: {} }; }
    let j = null;
    try { j = await r.json(); } catch (e) { j = null; }
    const o = j && typeof j === 'object' ? j : {};
    return { ok: r.ok, status: r.status, code: typeof o.code === 'string' ? o.code : '', body: o };
  }

  // 打開的專案時才畫;清單是 AIB 的,不分專案,項目名稱一項讀一次
  const S = { id: '', got: null, busy: false, again: false, acting: false, pending: null, sure: '', names: {}, msg: '' };
  function say(text) { S.msg = text; const m = $('dfAcMsg'); m.textContent = text; m.hidden = !text; }
  async function load() {
    if (document.hidden || !S.id) return; // 藏起來不讀不畫
    if (S.busy) { S.again = true; return; }
    S.busy = true;
    try {
      const r = await call('GET', '/api/v1/dev-flow/afterclean');
      S.got = r.ok && Array.isArray(r.body.lists) ? r.body : null;
      if (!S.got) say(W.e_read);
      for (const id of new Set(arr(S.got && S.got.lists).map((l) => String(l.item_id || '')))) {
        if (!id || id in S.names) continue;
        const it = await call('GET', '/api/v1/dev-flow/items/' + encodeURIComponent(id));
        S.names[id] = it.ok && it.body.item && typeof it.body.item.name === 'string' ? it.body.item.name : '';
      }
      draw();
    } finally {
      S.busy = false;
      if (S.again) { S.again = false; load(); }
    }
  }

  // 一次動作:每次新鑰匙;連不上之後同一件事再按,送同一把
  const WHY = { page_only: 'e_page', act_needs_a_paired_page: 'e_page', workdir_changed: 'e_changed', list_used: 'e_used', list_expired: 'expired', already_ended: 'e_ended', not_due: 'e_not_due', not_yet_windows_verified: 'win' };
  async function send(body) {
    if (S.acting) return null;
    const sig = JSON.stringify(body);
    const key = S.pending && S.pending.sig === sig ? S.pending.key : newKey();
    S.pending = { sig, key };
    S.acting = true;
    let r;
    try { r = await call('POST', '/api/v1/act', Object.assign({}, body, { idem_key: key })); } finally { S.acting = false; }
    if (r.code === 'offline') { say(W.e_net); return null; } // 不確定做了沒:留著同一把鑰匙
    S.pending = null;
    if (r.ok) { say(''); return r; }
    say(Object.prototype.hasOwnProperty.call(WHY, r.code) ? W[WHY[r.code]] : r.status === 403 ? W.e_page : W.e_act);
    load();
    return null;
  }
  async function confirmList(l) {
    S.sure = '';
    const r = await send({ type: 'dev_flow_cleanup_confirm', list_id: l.list_id });
    if (r) say(fill(W.done, { each: arr(r.body.entries).map((e) => String(e.name || '') + ' ' + outcome(e.result)).join(' · ') }));
    load();
  }
  async function listAgain(item) {
    if (await send({ type: 'dev_flow_afterclean_list', item })) load();
  }
  async function restore(id) {
    const r = await send({ type: 'dev_flow_afterclean_restore', id });
    if (r && r.body.path) say(fill(r.body.moved_aside ? W.moved_aside : W.restored_to, { path: String(r.body.path) }));
    load();
  }

  // ── 一份清單:每一項寫它是什麼、誰報的、能不能清;AI 說的只寫成 AI 說 ──
  function entryRow(e) {
    const li = el('li', 'dfrow dfacrow');
    li.appendChild(el('span', 'dfst', KINDS.includes(e.kind) ? W['k_' + e.kind] : W.k_file));
    li.appendChild(el('span', 'dfnm', String(e.name || '')));
    if (Number(e.bytes) > 0) li.appendChild(el('span', 'dfat', sizeText(e.bytes)));
    if (MARKS.includes(e.mark)) li.appendChild(el('span', 'dfst' + (e.mark === 'checked' ? '' : ' warn'), W['m_' + e.mark]));
    if (!e.can && e.why) li.appendChild(el('span', 'dfat', word('w_', WHYS, e.why)));
    if (typeof e.said === 'string' && e.said) li.appendChild(el('p', 'dfbody dfsaid', fill(W.said, { text: e.said })));
    return li;
  }
  function listBox(l) {
    const box = el('div', 'dfacbox');
    const name = S.names[l.item_id] || String(l.item_id || '');
    box.appendChild(el('p', 'dfnm', name));
    box.appendChild(el('p', 'dfat', fill(W.at, { at: fmtAt(l.at) })));
    const es = arr(l.entries);
    const cant = es.find((e) => e.kind === 'cannot');
    if (cant) { box.appendChild(el('p', 'dfwarn', fill(W.cannot, { why: word('w_', WHYS, cant.why) }))); return box; }
    if (!es.length) { box.appendChild(el('p', 'dfempty', W.nothing)); return box; }
    const ul = el('ul', 'dfrows');
    for (const e of es) ul.appendChild(entryRow(e));
    box.appendChild(ul);
    const bs = el('div', 'dfbtns');
    if (l.confirmed) bs.appendChild(el('span', 'dfat', W.confirmed));
    else if (l.expired) { bs.appendChild(el('span', 'dfat', W.expired)); bs.appendChild(btn(W.again, () => listAgain(l.item_id))); }
    else if (S.got && S.got.windows) bs.appendChild(el('span', 'dfat', W.win));
    else if (S.sure === l.list_id) {
      bs.appendChild(el('span', 'dfat dfsaid', W.sure));
      bs.appendChild(btn(W.yes, () => confirmList(l), 'g'));
      bs.appendChild(btn(W.cancel, () => { S.sure = ''; draw(); }));
    } else if (es.some((e) => e.can)) bs.appendChild(btn(W.confirm, () => { S.sure = l.list_id; draw(); }));
    box.appendChild(bs);
    return box;
  }
  function waitBox(g) {
    const w = g.waiting && typeof g.waiting === 'object' ? g.waiting : {};
    const files = arr(w.files), branches = arr(w.branches);
    if (!files.length && !branches.length) return null;
    const box = el('div', 'dfacbox');
    box.appendChild(el('p', 'dfnm', W.wait_head));
    const ul = el('ul', 'dfrows');
    for (const f of files) {
      const li = el('li', 'dfrow dfacrow');
      li.appendChild(el('span', 'dfst', W.k_file));
      li.appendChild(el('span', 'dfnm', String(f.path || '')));
      li.appendChild(el('span', 'dfat', sizeText(f.bytes) + ' · ' + fill(W.until, { at: fmtAt(f.until_ms) })));
      li.appendChild(btn(W.restore, () => restore(f.id)));
      ul.appendChild(li);
    }
    for (const b of branches) {
      const li = el('li', 'dfrow dfacrow');
      li.appendChild(el('span', 'dfst', W.k_branch));
      li.appendChild(el('span', 'dfnm', String(b.branch || '')));
      li.appendChild(el('span', 'dfat', fill(W.until, { at: fmtAt(b.until_ms) })));
      li.appendChild(btn(W.keep, () => restore(b.id)));
      ul.appendChild(li);
    }
    box.appendChild(ul);
    return box;
  }
  function endedBox(g) {
    const es = arr(g.ended).slice(0, 20);
    if (!es.length) return null;
    const box = el('div', 'dfacbox');
    box.appendChild(el('p', 'dfnm', W.ended_head));
    const ul = el('ul', 'dfrows');
    for (const e of es) ul.appendChild(el('li', 'dfrow', outcome(e.result) + (e.why ? ' · ' + word('w_', WHYS, e.why) : '') + ' · ' + fmtAt(e.at)));
    box.appendChild(ul);
    return box;
  }
  function draw() {
    const sec = $('dfAc'), body = $('dfAcBody');
    sec.hidden = !S.id || !S.got;
    body.textContent = '';
    if (!S.got) return;
    const lists = arr(S.got.lists);
    $('dfAcNone').hidden = lists.length > 0;
    for (const l of lists) body.appendChild(listBox(l));
    const w = waitBox(S.got), e = endedBox(S.got);
    if (w) body.appendChild(w);
    if (e) body.appendChild(e);
  }

  // ── dev-flow.js 轉來的:打開、關上一個專案,串流的每一塊 ──
  document.addEventListener('dfw:open', (ev) => {
    S.id = String((ev.detail && ev.detail.id) || ''); S.got = null; S.pending = null; S.sure = '';
    say(''); $('dfAc').hidden = true;
    load();
  });
  document.addEventListener('dfw:close', () => { S.id = ''; S.got = null; S.sure = ''; $('dfAc').hidden = true; });
  document.addEventListener('dfw:event', (ev) => {
    const blk = String(ev.detail || '');
    if (!S.id || !/^data:/m.test(blk)) return;
    if (blk.includes('"type":"' + EV_PREFIX)) load();
  });
  document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });

  $('dfAcHead').textContent = W.head;
  $('dfAcNone').textContent = W.none;
})();
