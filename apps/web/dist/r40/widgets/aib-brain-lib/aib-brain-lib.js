/* 第二大腦庫(aib-brain-lib,第一方外掛;b58db 12-16,9ad07 #13 Andy 原話「關於 ~/Ez2/Vault 應該要有個外掛，他啟用時要自動掃有沒有 ~/Ez2/Vault
   如果沒有可以選擇 1、全電腦掃出適當的、或2、自定新開」)。畫在外掛面板那一列底下的一格(slot "card",r40-plug.js 給格子和 ctx)。
   只走 ctx:不 fetch、不打 /api、不寫瀏覽器儲存、不碰外框。要本人確認的動作(用這個 / 建立並使用)回 202,由外框的本人確認窗處理。
   動作(18992 做後端;欄位照 q_4dbef5c94609a340 的提案，定了再對):
     brain_lib_status {} → {path, source: default | set, ok, why?, brains, updated_at?}
     brain_lib_scan {} → {scan_id};brain_lib_scan_state {scan_id, after} → {seq, state: running | done | stopped | failed, done, total?, found[{path, brains, updated_at, bytes}], why?}
     brain_lib_scan_stop {scan_id};brain_lib_use {path | null(回到預設)};brain_lib_create {path}(後兩個要本人確認,回來是新的 status)。18992 q_47735a57:名字照這套;why 多 link / not_owner;
     只掃 HOME;found 多 link(照列、不能選);bytes 是兩個索引檔的大小;scan_state 長等;預覽裡 use / create / scan 回 403 preview_no_library_change
   後端還沒有(unknown_act / 404)⇒ 寫「—」和「這個功能還沒接上」(R40_TODO plug.brainlib),不放假的路徑或數字。字四語(R22),不寫保證。 */
(function () {
  'use strict';
  const C = window.__r40Card; if (!C) return;
  const W = {
    cur: { 'zh-TW': '目前用的第二大腦庫', en: 'Second-brain library in use', ja: '使用中のセカンドブレイン庫', ko: '사용 중인 세컨드 브레인 보관함' },
    def: { 'zh-TW': '預設', en: 'default', ja: '既定', ko: '기본값' },
    set: { 'zh-TW': '你設定的', en: 'set by you', ja: 'あなたが設定', ko: '직접 설정' },
    brains: { 'zh-TW': '{n} 個大腦', en: '{n} brains', ja: 'ブレイン {n} 件', ko: '브레인 {n}개' },
    missing: { 'zh-TW': '找不到這個資料夾', en: 'This folder was not found', ja: 'このフォルダが見つかりません', ko: '이 폴더를 찾을 수 없습니다' },
    not_dir: { 'zh-TW': '這個路徑不是資料夾', en: 'This path is not a folder', ja: 'このパスはフォルダではありません', ko: '이 경로는 폴더가 아닙니다' },
    unreadable: { 'zh-TW': '這個資料夾讀不到', en: 'This folder cannot be read', ja: 'このフォルダを読み取れません', ko: '이 폴더를 읽을 수 없습니다' },
    not_vault: { 'zh-TW': '這個資料夾看起來不是第二大腦庫', en: 'This folder does not look like a second-brain library', ja: 'このフォルダはセカンドブレイン庫に見えません', ko: '이 폴더는 세컨드 브레인 보관함으로 보이지 않습니다' },
    link: { 'zh-TW': '這個路徑是連結(捷徑),不能用它當庫', en: 'This path is a link, so it cannot be used as the library', ja: 'このパスはリンクなので庫として使えません', ko: '이 경로는 링크라서 보관함으로 쓸 수 없습니다' },
    not_owner: { 'zh-TW': '這個資料夾不是你的帳號擁有的', en: 'This folder is not owned by your account', ja: 'このフォルダはあなたのアカウントの所有ではありません', ko: '이 폴더는 내 계정 소유가 아닙니다' },
    isLink: { 'zh-TW': '連結，不能選', en: 'Link, cannot be chosen', ja: 'リンクのため選べません', ko: '링크라서 고를 수 없음' },
    reset: { 'zh-TW': '回到預設的庫', en: 'Go back to the default library', ja: '既定の庫に戻す', ko: '기본 보관함으로 돌아가기' },
    reseted: { 'zh-TW': '已回到預設的庫', en: 'Back to the default library', ja: '既定の庫に戻しました', ko: '기본 보관함으로 돌아갔습니다' },
    preview: { 'zh-TW': '預覽不能換書庫，請到正式版設定。', en: "A preview can't change the library. Set it in the main AIB.", ja: 'プレビューではライブラリを変更できません。本番の AIB で設定してください。', ko: '미리보기에서는 라이브러리를 바꿀 수 없습니다. 정식 AIB에서 설정하세요.' },
    setAt: { 'zh-TW': '設定於 {n}', en: 'Set on {n}', ja: '設定日時 {n}', ko: '설정 시각 {n}' },
    src: { 'zh-TW': '來源:{n}', en: 'Source: {n}', ja: '設定元:{n}', ko: '출처: {n}' },
    owner_set_unverified: { 'zh-TW': '這個庫的設定沒有通過驗證(例如這台換過金鑰),請你本人再確認一次;不會自己退回預設', en: 'This library setting could not be verified (for example, the key on this computer changed). Please confirm it again yourself; it will not fall back to the default on its own', ja: 'この庫の設定を検証できませんでした(このコンピューターの鍵が変わった場合など)。本人がもう一度確認してください。自動では既定に戻りません', ko: '이 보관함 설정을 검증하지 못했습니다(예: 이 컴퓨터의 키가 바뀜). 본인이 다시 확인해 주세요. 기본값으로 자동으로 돌아가지 않습니다' },
    again: { 'zh-TW': '再確認一次這個庫', en: 'Confirm this library again', ja: 'この庫をもう一度確認する', ko: '이 보관함 다시 확인' },
    defOnlyNo: { 'zh-TW': '沒有改動;這台只能用預設 ~/Ez2/Vault', en: 'Nothing was changed. This computer can only use the default ~/Ez2/Vault', ja: '何も変更していません。このコンピューターでは既定の ~/Ez2/Vault しか使えません', ko: '아무것도 바뀌지 않았습니다. 이 컴퓨터는 기본 ~/Ez2/Vault만 쓸 수 있습니다' }, // aeb5c N1 / 9ad07 r42:被拒時明講沒有改動
    defOnly: { 'zh-TW': '這台只能用預設 ~/Ez2/Vault', en: 'This computer can only use the default ~/Ez2/Vault', ja: 'このコンピューターでは既定の ~/Ez2/Vault しか使えません', ko: '이 컴퓨터는 기본 ~/Ez2/Vault만 쓸 수 있습니다' },
    window_too_long: { 'zh-TW': '路徑太長,確認窗放不下，沒有改動;請換一個短一點的位置', en: 'The path is too long for the confirmation window; nothing was changed. Choose a shorter location', ja: 'パスが長すぎて確認画面に表示できないため、何も変更していません。短い場所を選んでください', ko: '경로가 너무 길어 확인 창에 표시할 수 없어 아무것도 바꾸지 않았습니다. 더 짧은 위치를 고르세요' },
    // 18992 q 12-17 給的字(繁 / en / ja / ko 照 18992,R22;library_exists 的鈕名改成這一格真的有的「用這個」)
    library_path_link: { 'zh-TW': '這條路徑上有連結(捷徑)。為了安全，書庫不能經過連結;什麼都沒改。', en: 'This path goes through a link (shortcut). For safety the library cannot go through a link; nothing was changed.', ja: 'このパスの途中にリンク(ショートカット)があります。安全のため、ライブラリはリンクを経由できません。何も変更していません。', ko: '이 경로 중간에 링크(바로가기)가 있습니다. 안전을 위해 라이브러리는 링크를 거칠 수 없습니다. 아무것도 바꾸지 않았습니다.' },
    library_is_home: { 'zh-TW': '不能把整個個人資料夾當書庫，請選它底下的一個夾;什麼都沒改。', en: 'Your whole home folder cannot be the library; pick a folder inside it. Nothing was changed.', ja: 'ホームフォルダ全体はライブラリにできません。その中のフォルダを選んでください。何も変更していません。', ko: '홈 폴더 전체는 라이브러리가 될 수 없습니다. 그 안의 폴더를 고르세요. 아무것도 바꾸지 않았습니다.' },
    library_outside_home: { 'zh-TW': '書庫要放在你的個人資料夾裡面;什麼都沒改。', en: 'The library must be inside your home folder; nothing was changed.', ja: 'ライブラリはホームフォルダの中に置く必要があります。何も変更していません。', ko: '라이브러리는 홈 폴더 안에 있어야 합니다. 아무것도 바꾸지 않았습니다.' },
    library_protected: { 'zh-TW': '這個位置是受保護的資料夾，或跟它重疊(例如金鑰、系統設定、AIB 自己的資料、正在工作的夥伴資料夾);什麼都沒改。', en: "This location is, or overlaps, a protected folder (keys, system settings, AIB's own data, or a folder a seat is working in); nothing was changed.", ja: 'この場所は保護されたフォルダ、またはそれと重なっています(鍵、システム設定、AIB 自身のデータ、作業中の席のフォルダなど)。何も変更していません。', ko: '이 위치는 보호된 폴더이거나 그와 겹칩니다(키, 시스템 설정, AIB 자체 데이터, 작업 중인 좌석의 폴더 등). 아무것도 바꾸지 않았습니다.' },
    library_exists: { 'zh-TW': '這個位置已經有東西，新開不會蓋過去;要用現有的請改按「用這個」。', en: 'Something already exists here; creating will not overwrite it. To use what is there, choose "Use this" instead.', ja: 'この場所にはすでに何かがあります。新規作成では上書きしません。既存のものを使うには「これを使う」を選んでください。', ko: '이 위치에 이미 무언가가 있습니다. 새로 만들기는 덮어쓰지 않습니다. 기존 것을 쓰려면 「이것 사용」을 누르세요.' },
    noConfirm: { 'zh-TW': '這台沒有本人確認方式', en: 'This computer has no way to confirm it is you', ja: 'このコンピューターには本人確認の方法がありません', ko: '이 기기에는 본인 확인 방법이 없습니다' },
    bad: { 'zh-TW': '這個庫現在不能用', en: 'This library cannot be used right now', ja: 'この庫は今は使えません', ko: '이 보관함은 지금 사용할 수 없습니다' },
    lead: { 'zh-TW': '可以從下面兩個方法選一個:', en: 'Choose one of the two ways below:', ja: '次のどちらかを選んでください:', ko: '아래 두 가지 중 하나를 고르세요:' },
    scan: { 'zh-TW': '掃描(只掃你的個人資料夾),找出現有的庫', en: 'Scan (your home folder only) for existing libraries', ja: 'スキャン(個人フォルダのみ)して既存の庫を探す', ko: '스캔(개인 폴더만)해서 기존 보관함 찾기' },
    make: { 'zh-TW': '新開一個庫', en: 'Create a new library', ja: '新しい庫を作る', ko: '새 보관함 만들기' },
    swap: { 'zh-TW': '換一個庫', en: 'Use a different library', ja: '別の庫に切り替える', ko: '다른 보관함으로 바꾸기' },
    back: { 'zh-TW': '返回', en: 'Back', ja: '戻る', ko: '뒤로' },
    scanning: { 'zh-TW': '掃描中，已看過 {n} 個資料夾', en: 'Scanning: {n} folders checked', ja: 'スキャン中: {n} 個のフォルダを確認済み', ko: '스캔 중: 폴더 {n}개 확인함' },
    stop: { 'zh-TW': '停止', en: 'Stop', ja: '停止', ko: '중지' },
    stopped: { 'zh-TW': '已停止，下面是停止前找到的', en: 'Stopped. These were found before stopping', ja: '停止しました。停止前に見つかったものです', ko: '중지했습니다. 중지 전에 찾은 항목입니다' },
    done: { 'zh-TW': '掃完了，看過 {n} 個資料夾', en: 'Done: {n} folders checked', ja: '完了: {n} 個のフォルダを確認', ko: '완료: 폴더 {n}개 확인' },
    failed: { 'zh-TW': '掃描沒有完成', en: 'The scan did not finish', ja: 'スキャンが完了しませんでした', ko: '스캔이 완료되지 않았습니다' },
    none: { 'zh-TW': '沒有找到現有的庫', en: 'No existing library was found', ja: '既存の庫は見つかりませんでした', ko: '기존 보관함을 찾지 못했습니다' },
    colPath: { 'zh-TW': '路徑', en: 'Path', ja: 'パス', ko: '경로' },
    colN: { 'zh-TW': '大腦數', en: 'Brains', ja: 'ブレイン数', ko: '브레인 수' },
    colAt: { 'zh-TW': '最後更新', en: 'Last updated', ja: '最終更新', ko: '마지막 업데이트' },
    colSize: { 'zh-TW': '索引大小', en: 'Index size', ja: 'インデックスのサイズ', ko: '인덱스 크기' }, // bytes = 兩個索引檔加起來(18992),不是整個資料夾
    use: { 'zh-TW': '用這個', en: 'Use this', ja: 'これを使う', ko: '이것 사용' },
    where: { 'zh-TW': '新庫的位置', en: 'Location of the new library', ja: '新しい庫の場所', ko: '새 보관함 위치' },
    create: { 'zh-TW': '建立並使用', en: 'Create and use', ja: '作成して使う', ko: '만들고 사용' },
    ask: { 'zh-TW': '按下後會先請你本人確認', en: 'Your confirmation is asked first', ja: '押すと先に本人確認があります', ko: '누르면 먼저 본인 확인을 요청합니다' },
    empty: { 'zh-TW': '請先填位置', en: 'Enter a location first', ja: '先に場所を入力してください', ko: '먼저 위치를 입력하세요' },
    used: { 'zh-TW': '已換成這個庫', en: 'Switched to this library', ja: 'この庫に切り替えました', ko: '이 보관함으로 바꿨습니다' },
    todo: { 'zh-TW': '這個功能還沒接上', en: 'This is not connected yet', ja: 'この機能はまだつながっていません', ko: '이 기능은 아직 연결되지 않았습니다' },
    fail: { 'zh-TW': '沒有完成，什麼都沒改', en: 'It did not finish; nothing was changed', ja: '完了しませんでした。何も変更していません', ko: '완료되지 않았고 아무것도 바꾸지 않았습니다' },
    colon: { 'zh-TW': ':', en: ': ', ja: ':', ko: ': ' },
    paren: { 'zh-TW': '({n})', en: ' ({n})', ja: '({n})', ko: ' ({n})' },
    wait: { 'zh-TW': '讀取中…', en: 'Loading…', ja: '読み込み中…', ko: '불러오는 중…' },
    // 18992 12-17(#13 欄位):default_path 全路徑(找不到個人資料夾時 null ⇒ 不寫);unchanged 只在「用的本來就是這個庫」那一回;confirm = fingerprint / password / none
    defIs: { 'zh-TW': '預設是 {n}', en: 'The default is {n}', ja: '既定は {n}', ko: '기본값은 {n}' },
    same: { 'zh-TW': '本來就是這個庫，沒有改', en: 'This was already the library; nothing changed', ja: 'もともとこの庫です。変更はありません', ko: '원래 이 보관함이라 바꾸지 않았습니다' },
    cf_fingerprint: { 'zh-TW': '會跳指紋確認', en: 'A fingerprint check will appear', ja: '指紋の確認が表示されます', ko: '지문 확인이 뜹니다' },
    // 9ad07 12-17 實走(r41 f05017fdda):這台不能簽、預設的庫又不在 ⇒ 原本一顆鈕都沒有,人卡住。只給唯讀的掃描 + 一句去哪裡換
    scanRo: { 'zh-TW': '掃描我的個人資料夾，看有哪些庫(只看、不換)', en: 'Scan my home folder to see which libraries exist (view only, nothing changes)', ja: '個人フォルダをスキャンして、どの庫があるか見る(見るだけ・変更なし)', ko: '개인 폴더를 스캔해 어떤 보관함이 있는지 보기(보기만, 바꾸지 않음)' },
    noScanWin: { 'zh-TW': '這台 Windows 的 AIB 還不能掃描個人資料夾找庫', en: "AIB on this Windows PC can't scan your home folder for libraries yet", ja: 'この Windows の AIB はまだ個人フォルダをスキャンして庫を探せません', ko: '이 Windows의 AIB는 아직 개인 폴더를 스캔해 보관함을 찾을 수 없습니다' },
    elsewhere: { 'zh-TW': '要換庫，請到能用指紋或登入密碼確認的那台 AIB 設定', en: 'To change the library, set it on an AIB that can confirm it is you with a fingerprint or login password', ja: '庫を変えるには、指紋かログインパスワードで本人確認できる AIB で設定してください', ko: '보관함을 바꾸려면 지문이나 로그인 비밀번호로 본인 확인을 할 수 있는 AIB에서 설정하세요' },
    cf_password: { 'zh-TW': '會問登入密碼', en: 'You will be asked for your login password', ja: 'ログインパスワードを聞かれます', ko: '로그인 비밀번호를 묻습니다' },
  };
  const DEF_PATH = '~/Ez2/Vault';
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const lk = (lang) => { const L = String(lang || ''); return W.cur[L] ? L : W.cur[L.slice(0, 2)] ? L.slice(0, 2) : 'zh-TW'; };
  const num = (v) => { if (v == null || v === '') return null; const n = Number(v); return Number.isFinite(n) && n >= 0 ? Math.floor(n) : null; };
  const size = (b) => { const n = num(b); if (n == null) return '—'; const u = ['B', 'KB', 'MB', 'GB', 'TB']; let x = n, i = 0; while (x >= 1024 && i < 4) { x /= 1024; i++; } return (i ? x.toFixed(x < 10 ? 1 : 0) : String(x)) + ' ' + u[i]; };
  const day = (s, L) => { const t = Date.parse(String(s || '')); if (!Number.isFinite(t)) return '—'; try { return new Intl.DateTimeFormat(L, { year: 'numeric', month: '2-digit', day: '2-digit' }).format(t); } catch (e) { return new Date(t).toISOString().slice(0, 10); } };
  const old = (e) => /unknown_act|not_wired|HTTP 404|no_such_act/.test(String((e && e.code) || '')) || (e && e.status === 404);
  const SCAN_END = ['done', 'stopped', 'failed'];
  const ERRW = ['window_too_long', 'owner_set_unverified', 'link', 'not_owner', 'library_path_link', 'library_is_home', 'library_outside_home', 'library_protected', 'library_exists']; // 有四語字的拒絕碼(18992)

  function mount(el, ctx) {
    let dead = false;
    const S = { st: null, old: false, err: '', mode: 'view', scan: null, path: DEF_PATH, busy: '', msg: '', exists: '' };
    const t = (k, n) => { const v = W[k][lk(ctx.lang)] || W[k]['zh-TW']; return n == null ? v : v.replace('{n}', () => String(n)); };
    const why = (st) => (st && ['missing', 'not_dir', 'unreadable', 'not_vault', 'link', 'not_owner', 'owner_set_unverified'].includes(st.why) ? t(st.why) : t('bad'));
    // 本人確認的方式(status.confirm):按下去會怎樣照實寫;none ⇒ use / create 都會被拒,鈕先灰掉
    const cfw = () => { const c = S.st && S.st.confirm; return c === 'fingerprint' ? t('cf_fingerprint') : c === 'password' ? t('cf_password') : c === 'none' ? t('noConfirm') : t('ask'); };
    const noCf = () => !!(S.st && S.st.confirm === 'none');
    const dis = () => (S.busy || noCf() ? ' disabled' : '');
    const defP = () => (S.st && typeof S.st.default_path === 'string' && S.st.default_path ? S.st.default_path : null);
    const mineOf = (st) => !!st && (st.source === 'owner_set' || st.source === 'set');
    const when = (v) => { const n = num(v); if (n == null) return '—'; const ms = n < 1e12 ? n * 1000 : n; try { return new Intl.DateTimeFormat(lk(ctx.lang), { year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', hour12: false }).format(ms); } catch (e) { return new Date(ms).toISOString().slice(0, 16).replace('T', ' '); } };
    const said = (e) => { const c = String((e && e.code) || ''); if (c === 'preview_no_library_change') return t('preview'); if (c === 'owner_cannot_sign') return t('defOnlyNo'); if (c === 'scan_not_on_windows') return t('noScanWin'); if (ERRW.includes(c)) return t(c); return (ctx.said && ctx.said(e)) || t('fail'); }; // 18992 的拒絕碼:有四語字的照字,library_* 的字 18992 寫好再補 // 預覽裡 use / create / scan 一律 403 這個碼(18992)
    const onWin = () => { const p = String((S.st && (S.st.default_path || S.st.path)) || ''); return /^[A-Za-z]:[\\/]/.test(p) || p.includes('\\'); }; // afb95 N2:scan_act 在 Windows 回 scan_not_on_windows
    const two = () => `<div class="bl-two"><button type="button" class="bl-big" data-bl="scan"${S.busy ? ' disabled' : ''}>${esc(t('scan'))}</button><button type="button" class="bl-big" data-bl="make"${S.busy ? ' disabled' : ''}>${esc(t('make'))}</button></div>`;
    function head() {
      const st = S.st;
      if (S.old) return `<p class="bl-line"><span class="r40-todo" data-todo="plug.brainlib">—</span> ${esc(t('todo'))}</p>`;
      if (S.err) return `<p class="bl-line bl-bad" role="alert">${esc(S.err)}</p>`;
      if (!st) return `<p class="bl-line bl-dim">${esc(t('wait'))}</p>`;
      const mine = st.source === 'owner_set' || st.source === 'set', src = mine ? t('set') : t('def'), n = num(st.brains);
      const where = `${esc(t('cur'))}${esc(t('colon'))}<code class="bl-path">${esc(st.path || '—')}</code>${esc(t('paren', src))}`;
      const meta = `<p class="bl-line bl-dim bl-src">${esc(t('src', src))} · ${esc(t('setAt', when(st.set_at)))}</p>`; // V3:路徑、來源、set_at 一直顯示
      const only = st.can_sign === false ? `<p class="bl-line bl-dim">${esc(t('defOnly'))}</p>` : '';
      if (st.ok === true) return `<p class="bl-line">${where} · ${esc(n == null ? '—' : t('brains', n))}</p>${meta}${only}`;
      const w = st.can_sign === false && st.why === 'owner_set_unverified' ? '' : `<p class="bl-line bl-bad">${esc(why(st))}</p>`; // 這台不能簽：不叫人再確認(按不了),只寫只能用預設
      return `<p class="bl-line">${where}</p>${meta}${w}${only}`;
    }
    const found = () => (S.scan && Array.isArray(S.scan.found) ? S.scan.found.filter((x) => x && typeof x.path === 'string' && x.path) : []);
    function scanHtml() {
      const s = S.scan; if (!s) return '';
      const n = num(s.done) || 0, tot = num(s.total), L = lk(ctx.lang);
      let h = '';
      if (s.state === 'running') h += `<div class="bl-prog"><progress${tot ? ` max="${tot}" value="${Math.min(n, tot)}"` : ''} aria-label="${esc(t('scanning', n))}"></progress><span class="bl-dim">${esc(t('scanning', n))}</span><button type="button" class="bl-sm" data-bl="stop">${esc(t('stop'))}</button></div>`;
      else h += `<p class="bl-line ${s.state === 'failed' ? 'bl-bad' : 'bl-dim'}">${esc(s.state === 'stopped' ? t('stopped') : s.state === 'failed' ? t('failed') : t('done', n))}</p>`;
      const F = found();
      // 面板只有 340 px 寬：一筆一塊，路徑自己一行，底下「大腦數 · 最後更新 · 大小」和「用這個」
      if (F.length) h += '<ul class="bl-list">' + F.map((x, i) => `<li><code class="bl-path">${esc(x.path)}</code><div class="bl-meta"><span>${esc(t('colN'))} ${num(x.brains) == null ? '—' : num(x.brains)}</span><span>${esc(t('colAt'))} ${esc(day(x.updated_at, L))}</span><span>${esc(t('colSize'))} ${esc(size(x.bytes))}</span>`
        + (x.link === true ? `<span class="bl-no">${esc(t('isLink'))}</span>` : S.st && S.st.can_sign === false ? '' : `<button type="button" class="bl-sm bl-go" data-bluse="${i}"${dis()} title="${esc(cfw())}">${esc(t('use'))}</button>`) + '</div></li>').join('') + '</ul>';
      else if (s.state !== 'running') h += `<p class="bl-line bl-dim">${esc(t('none'))}</p>`;
      return h;
    }
    function body() {
      let h = head();
      if (S.old || S.err || !S.st) return h;
      const rsTail = `${defP() ? ` <span class="bl-dim bl-defp">${esc(t('defIs', defP()))}</span>` : ''}${S.st.confirm === 'none' ? ` <span class="bl-dim bl-noc">${esc(t('noConfirm'))}</span>` : ''}`; // afb95 附錄 3:status.confirm none
      const bad = S.st.ok !== true, rs = `<button type="button" class="bl-link" data-bl="reset"${dis()} title="${esc(cfw())}">${esc(t('reset'))}</button>` + rsTail;
      if (S.st.can_sign === false) { // afb95 條件一:這台不能簽，只留回到預設(不叫人確認、不換、不建)
        // aeb5c M1 / 9ad07 r42:這台回到預設送 {path:null}(aibd 清掉設定列，不用本人確認)⇒ 不能因為沒有確認方式就灰掉;只有送出中才灰
        if (mineOf(S.st)) h += `<button type="button" class="bl-link" data-bl="reset"${S.busy ? ' disabled' : ''}>${esc(t('reset'))}</button>` + rsTail;
        // 9ad07 12-17:用的是預設、它又不能用(~/Ez2/Vault 不在等)⇒ 加唯讀的掃描(找到的只列、沒有「用這個」)和一句去哪台換;換 / 建照舊不給
        else if (bad) h += `<p class="bl-line bl-dim">${esc(t('elsewhere'))}</p>` + (S.mode === 'scan' ? scanHtml() + (S.scan && S.scan.state === 'running' ? '' : `<button type="button" class="bl-link" data-bl="back">${esc(t('back'))}</button>`) : onWin() ? `<p class="bl-line bl-dim" data-bl-nowin>${esc(t('noScanWin'))}</p>` : `<div class="bl-two"><button type="button" class="bl-big" data-bl="scan"${S.busy ? ' disabled' : ''}>${esc(t('scanRo'))}</button></div>`);
        if (S.msg) h += `<p class="bl-line bl-msg" role="status">${esc(S.msg)}</p>`; return h;
      }
      if (S.mode === 'view' && S.st.why === 'owner_set_unverified' && S.st.path) h += `<div class="bl-two"><button type="button" class="bl-big bl-go" data-bl="again"${dis()} title="${esc(cfw())}">${esc(t('again'))}</button></div>`;
      if (S.mode === 'view') h += bad ? `<p class="bl-line">${esc(t('lead'))}</p>${two()}` : `<button type="button" class="bl-link" data-bl="pick">${esc(t('swap'))}</button>`;
      else if (S.mode === 'pick') h += `${two()}${mineOf(S.st) ? rs + ' ' : ''}<button type="button" class="bl-link" data-bl="back">${esc(t('back'))}</button>`;
      else if (S.mode === 'scan') h += scanHtml() + (S.scan && S.scan.state === 'running' ? '' : `<button type="button" class="bl-link" data-bl="back">${esc(t('back'))}</button>`);
      else if (S.mode === 'make') h += `<label class="bl-lab">${esc(t('where'))}<input type="text" class="bl-in" data-blpath spellcheck="false" autocomplete="off" value="${esc(S.path)}"></label>`
        + (S.exists && S.exists === S.path ? `<div class="bl-two"><button type="button" class="bl-big bl-go" data-bl="useit"${dis()} title="${esc(cfw())}">${esc(t('use'))}</button></div>` : '')
        + `<div class="bl-two"><button type="button" class="bl-big bl-go" data-bl="create"${dis()} title="${esc(cfw())}">${esc(t('create'))}</button><button type="button" class="bl-link" data-bl="back">${esc(t('back'))}</button></div><p class="bl-line bl-dim">${esc(cfw())}</p>`;
      if (S.msg) h += `<p class="bl-line bl-msg" role="status">${esc(S.msg)}</p>`;
      return h;
    }
    const paint = () => { if (dead) return; const h = body(); if (el.__h !== h) { el.innerHTML = h; el.__h = h; } };
    async function status() {
      try { const r = await ctx.act('brain_lib_status', {}); S.st = r && typeof r === 'object' ? r : null; S.old = false; S.err = S.st ? '' : t('fail'); }
      catch (e) { if (old(e)) S.old = true; else S.err = said(e); }
      paint();
    }
    async function scanRun() {
      S.mode = 'scan'; S.msg = ''; S.scan = { id: '', state: 'running', done: 0, found: [], seq: 0 }; paint();
      let r;
      try { r = await ctx.act('brain_lib_scan', {}); } catch (e) { if (old(e)) { S.old = true; S.mode = 'view'; } else if (e && e.code === 'preview_no_library_change') { S.scan = null; S.mode = 'view'; S.msg = said(e); } else { S.scan.state = 'failed'; S.msg = said(e); } paint(); return; }
      const s = S.scan; s.id = String((r && r.scan_id) || '');
      while (!dead && S.scan === s && s.state === 'running') {
        let q;
        try { q = await ctx.act('brain_lib_scan_state', { scan_id: s.id, after: s.seq }); } catch (e) { s.state = 'failed'; S.msg = said(e); break; }
        if (S.scan !== s) return;
        if (q && typeof q === 'object') { s.seq = num(q.seq) || s.seq; s.done = num(q.done) || s.done; s.total = num(q.total); if (Array.isArray(q.found)) s.found = q.found; if (SCAN_END.includes(q.state)) s.state = q.state; }
        paint(); // scan_state 是長等(有新進度或滿 20 秒才回;18992),不另開計時器
      }
      paint();
    }
    async function scanStop() {
      const s = S.scan; if (!s || s.state !== 'running') return;
      s.state = 'stopped'; paint();
      if (s.id) try { await ctx.act('brain_lib_scan_stop', { scan_id: s.id }); } catch (e) { /* 停不到也不再問進度 */ }
    }
    async function take(type, path) { // path null(只有 use)= 清掉、回到預設
      if (!path && !(type === 'brain_lib_use' && path === null)) { S.msg = t('empty'); paint(); return; }
      const toDef = path === null || (path === defP() && type === 'brain_lib_use');
      S.busy = type; S.msg = ''; paint();
      try {
        const r = await ctx.act(type, { path });
        const same = !!(r && typeof r === 'object' && r.unchanged === true); // 本來就是這個庫:成功、沒寫任何東西,不再讀一次
        if (r && typeof r === 'object' && typeof r.path === 'string') S.st = r; else if (!same) await status();
        S.mode = 'view'; S.scan = null; S.exists = ''; S.msg = same ? t('same') : toDef ? t('reseted') : t('used');
      } catch (e) { S.msg = old(e) ? t('todo') : said(e); S.exists = e && e.code === 'library_exists' && type === 'brain_lib_create' ? path : ''; if (e && e.code === 'owner_cannot_sign') { const m = S.msg; await status(); S.mode = 'view'; S.scan = null; S.msg = m; } }
      S.busy = ''; paint();
    }
    const click = (e) => {
      const b = e.target.closest && e.target.closest('[data-bl],[data-bluse]'); if (!b || b.disabled) return;
      e.preventDefault();
      if (b.hasAttribute('data-bluse')) { const x = found()[Number(b.getAttribute('data-bluse'))]; if (x && x.path && x.link !== true) take('brain_lib_use', String(x.path)); return; }
      const k = b.getAttribute('data-bl');
      if (k === 'scan') scanRun();
      else if (k === 'make') { S.mode = 'make'; S.msg = ''; paint(); const i = el.querySelector('[data-blpath]'); if (i) i.focus(); }
      else if (k === 'pick') { S.mode = 'pick'; S.msg = ''; paint(); }
      else if (k === 'back') { S.mode = 'view'; S.scan = null; S.msg = ''; paint(); }
      else if (k === 'stop') scanStop();
      else if (k === 'reset') take('brain_lib_use', S.st && S.st.can_sign === false ? null : defP()); // 18992:沒有另外的 reset 動作,回到預設 = use default_path(舊 aibd 沒這欄才送 null);這台不能簽 ⇒ 送 null(清掉設定列;送預設路徑一律被拒,aeb5c M1)
      else if (k === 'useit' && S.exists) { const i = el.querySelector('[data-blpath]'), v = i ? i.value.trim() : S.exists; if (v === S.exists) take('brain_lib_use', S.exists); else { S.exists = ''; S.msg = ''; S.path = v; paint(); } } // 新開撞到已存在的夾:直接用它(本人確認);框裡改過路徑就不用舊的
      else if (k === 'again' && S.st && S.st.path) take('brain_lib_use', String(S.st.path)); // 條件二：換過金鑰，請本人再按一次
      else if (k === 'create') { const i = el.querySelector('[data-blpath]'); S.path = i ? i.value.trim() : S.path; take('brain_lib_create', S.path); }
    };
    const input = (e) => { if (e.target && e.target.hasAttribute && e.target.hasAttribute('data-blpath')) S.path = e.target.value; };
    el.addEventListener('click', click); el.addEventListener('input', input);
    paint(); status();
    return () => { dead = true; if (S.scan && S.scan.state === 'running') scanStop(); el.removeEventListener('click', click); el.removeEventListener('input', input); };
  }

  C.reg({
    id: 'aib-brain-lib', slot: 'card', title: '第二大腦庫',
    permissions: { acts: ['brain_lib_status', 'brain_lib_scan', 'brain_lib_scan_state', 'brain_lib_scan_stop', 'brain_lib_use', 'brain_lib_create'] },
    mount,
    _t: { W, lk, size, day, old },
  });
})();
