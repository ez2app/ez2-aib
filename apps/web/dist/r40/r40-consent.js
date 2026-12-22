// r40 簽核單全文(b58db 12-16;9ad07 定「甲」):Andy 按指紋之前,頁面先把等著簽的單列出來 —— 名稱、目的、HOST、檢查 / 彩排收據、整張單的全文,
//   加上 sha256 前 16 碼(跟系統指紋視窗那一行對)。指紋視窗是系統的,放不下全文也不能捲,所以全文在這裡看。
// 讀 GET /api/v1/consent/pending(18992 cfd02286d;只給確認過的本機頁,其他 403)。只讀:這頁不核准、不改任何狀態,也不寫瀏覽器儲存。
//   aibd 沒有這條(404)= 舊版,不畫,登記 R40_TODO consent.pending;403 = 不是本機頁,不畫。
// 不定時讀(R2 / R13,ADR 0005 / 0006;9ad07 12-16):載入讀一次;之後只在事件串流來了 consent.pending 才再讀、consent.done 就把那張拿掉;
//   分頁回到前景補讀一次。串流斷了才退避重連(重連後也補讀一次)。
// 畫法:document.body 底下自己一塊 #r40cs,資料沒變不重畫,只換這一塊;放在頂列底下、底列上面;疊在 z-index 6,對話窗、選單、跳出來的都蓋在它上面(aeb5c M1);畫面鎖住(#app inert)時整塊收掉。
(function () {
  'use strict';
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  // 看不見的字:跟 aibd 的 aib_approve::text::is_bad_char 同一套(afb95 M3,REVIEW-r40z-consent-efd6c901be):
  //   Cc / Cf / Zl / Zp / Co / Cn / Cs、U+0020 以外的 Zs,加上 invisible_extra 那張表(034f、115f、1160、17b4、17b5、180b–180f、2800、3164、fe00–fe0f、ffa0、e0100–e01ef)。
  //   要 u 旗標:沒有它 \p{…} 不能用,BMP 以外的字(tag 字元 e0000 段、異體選擇符補充)也比不到。\n \t 保留(換行、縮排本來就看得到)。
  //   照原樣藏著會騙人 ⇒ 換成看得見的 ⟦U+XXXX⟧。原始碼裡一律寫跳脫,不放字本身。
  const HIDDEN = /(?![\n\t ])[\p{Cc}\p{Cf}\p{Zl}\p{Zp}\p{Co}\p{Cn}\p{Cs}\p{Zs}\u{34f}\u{115f}\u{1160}\u{17b4}\u{17b5}\u{180b}-\u{180f}\u{2800}\u{3164}\u{fe00}-\u{fe0f}\u{ffa0}\u{e0100}-\u{e01ef}]/gu;
  const show = (s) => esc(s).replace(HIDDEN, (c) => `<mark class="r40cs-hid" title="${esc(W.hid)}">⟦U+${c.codePointAt(0).toString(16).toUpperCase().padStart(4, '0')}⟧</mark>`);
  const URL_ = '/api/v1/consent/pending';
  const STREAM = '/api/v1/events/stream?cursor=9007199254740991&types=consent.pending,consent.done,needs.changed';
  const EV = ['consent.pending', 'consent.done'];
  const LONG_LINES = 12, LONG_CHARS = 1200;
  // 指紋視窗的上限(001c4 b01adc7447:超過就整張拒收):名稱 60、目的 80、HOST 那一行 80(字數照字算)
  const MAX = { name: 60, purpose: 80, hosts: 80 };
  const len = (s) => [...String(s == null ? '' : s)].length;
  const WZ = {
    title: '等你按指紋的單', hint: '按指紋之前:先對 sha256 前 16 碼,跟系統指紋視窗寫的一樣才按;不一樣,或不是你在等的單,就在指紋視窗按取消。這一頁不能核准,只給你看全文。',
    more: (n) => `另外還有 ${n} 張沒列出來(一次最多列 20 張)`,
    sha: 'sha256 前 16', shaFull: '完整 sha256', shaBad: 'sha256 格式不對:別按指紋,在指紋視窗按取消。',
    stage: { queued: '排隊中', deciding: '指紋視窗開著,或正在跑' },
    kind: { sign_script: '簽核單', aib: 'AIB 的動作', claude_plugin: 'Claude 外掛', shared_program: '共用程式' },
    seat: '誰送的', whoUnknown: '另一位 AI', summary: '送件說明(送件的席自己寫的)',
    purpose: '目的(單子自己寫的)', hosts: 'HOST(單子寫的)', noHosts: '單子沒寫 HOST=',
    lint: '檢查', lintOk: '檢查通過', lintBad: '檢查沒過', lintNone: '沒能檢查', lintMore: (n) => `還有 ${n} 條沒列出來`,
    acked: '送件的席事先確認過的', ackedMore: (n) => `還有 ${n} 條`, line: (n) => `第 ${n} 行`,
    reh: '彩排', noReh: '沒有彩排紀錄', rehEnv: '在哪裡彩排', rehRc: '收據',
    full: '全文', open: (n) => `展開全文(共 ${n} 行)`,
    why: {
      not_sign: '這不是簽核單', sign_unreadable: '讀不到這張簽核單', lint_ack_code: '事先確認的代碼對不上',
      not_utf8: '全文不是 UTF-8 文字,這裡顯示不出來', unreadable: '讀不到這張單的檔案',
    },
    whyTail: '別按指紋,在指紋視窗按取消。', noText: '讀不到全文',
    tooLong: { name: '名稱', purpose: '目的', hosts: 'HOST 那一行' }, tooLongN: (k, n) => `${W.tooLong[k]}超過 ${n} 字`,
    tooLongTail: ',指紋視窗會拒收,請送件的席改短。',
    hide: '收起', showN: (n) => `等你按指紋的單 · ${n} 張`,
    // 不是簽核單的請求(why=not_sign;aeb5c M2):不是單子有問題 ⇒ 不畫紅框、不叫他取消。
    //   18992 12-16(q_10b7b4f15c4c8478):2.x 的核准只收簽核單,aib / claude plugin / 共用程式的請求一律退回(only_sign_in_2x),不會跳指紋視窗
    nsTitle: { aib: 'AIB 動作', claude_plugin: 'Claude 外掛指令', shared_program: '共用程式' }, nsUnknown: '認不得的請求',
    nsKnown: '這不是簽核單:這一版 AIB 只核准簽核單,這個請求會被退回,不會跳指紋視窗。要做,請送件的席寫成一張簽核單。',
    nsNull: 'AIB 認不得這個請求,會被退回,不會跳指紋視窗。', nsWhy: '認不得的原因', cmd: '要做的動作',
    // 認不得的原因(aibd 的 kind_why = aib-consent request.rs classify 的錯誤碼)寫成字;代碼只放在滑過(aeb5c L2、9ad07 12-16);認不得的代碼寫成最後那句
    kwSay: {
      argv_shape: '請求的格式不對', argv_chars: '請求裡有不允許的字元', argv_too_long: '請求太長',
      aib_subcommand: '這一版不收這種 AIB 指令', aib_allow_unsigned: '這種 AIB 指令要寫成簽核單送',
      claude_subcommand: '這一版不收這種 Claude 外掛指令', claude_flag: 'Claude 外掛指令帶了不允許的選項', claude_install_ref: '要裝的外掛名稱寫法不對',
      sign_shape: '簽核單的送法不對', sign_missing: '找不到這張簽核單', sign_path: '簽核單不在規定的資料夾', sign_needs_strong: '簽核單要用本人指紋送',
      generic_shape: '共用程式的送法不對', generic_missing: '找不到共用程式要用的參數檔', generic_needs_strong: '共用程式要用本人指紋送',
      not_allowed: '這一版不收這種請求',
    },
    kwElse: '這一版不收這種請求',
    // 請求檔本身讀不到(why=unreadable;只有 id、stage):可能只是請求檔還沒寫完,runner 晚一點讀得到仍可能跳窗(afb95 N8)⇒ 不說「不會跳」,叫他跳了先按取消
    unreadable: '讀不到這個請求;如果跳出指紋視窗,先按取消。',
    hid: '看不見的字', count: (n) => `${n} 張`, stop: '。', colon: ':',
  };
  // 四語(R22;9ad07 r41 擴大第 2 項):en / ja / ko 跟上面的繁中同一組鍵(ws-static r40_consent_four_lang 核);畫的時候照 <html lang> 挑
  const WEN = {
    title: 'Requests waiting for your fingerprint', hint: 'Before you press the fingerprint: compare the first 16 characters of the sha256, and press only if they match what the system fingerprint window shows. If they differ, or this is not a request you are expecting, press Cancel in the fingerprint window. This page cannot approve anything; it only shows you the full text.',
    more: (n) => `${n} more not listed (at most 20 are listed at a time)`,
    sha: 'sha256 first 16', shaFull: 'Full sha256', shaBad: 'The sha256 is not in the right format: do not press the fingerprint; press Cancel in the fingerprint window.',
    stage: { queued: 'Queued', deciding: 'Fingerprint window open, or running' },
    kind: { sign_script: 'Sign sheet', aib: 'AIB action', claude_plugin: 'Claude plugin', shared_program: 'Shared program' },
    seat: 'Sent by', whoUnknown: 'Another AI', summary: "Sender's note",
    purpose: 'Purpose (from the sheet)', hosts: 'HOST (from the sheet)', noHosts: 'The sheet has no HOST=',
    lint: 'Check', lintOk: 'Check passed', lintBad: 'Check failed', lintNone: 'Could not check', lintMore: (n) => `${n} more not listed`,
    acked: 'Confirmed in advance by the sending seat', ackedMore: (n) => `${n} more`, line: (n) => `Line ${n}`,
    reh: 'Rehearsal', noReh: 'No rehearsal record', rehEnv: 'Where it was rehearsed', rehRc: 'Receipt',
    full: 'Full text', open: (n) => `Show the full text (${n} lines)`,
    why: {
      not_sign: 'This is not a sign sheet', sign_unreadable: 'This sign sheet cannot be read', lint_ack_code: 'The codes confirmed in advance do not match',
      not_utf8: 'The full text is not UTF-8 text, so it cannot be shown here', unreadable: "This request's file cannot be read",
    },
    whyTail: 'Do not press the fingerprint; press Cancel in the fingerprint window.', noText: 'The full text cannot be read',
    tooLong: { name: 'The name', purpose: 'The purpose', hosts: 'The HOST line' }, tooLongN: (k, n) => `${W.tooLong[k]} is over ${n} characters`,
    tooLongTail: '; the fingerprint window will refuse it. Ask the sending seat to shorten it.',
    hide: 'Collapse', showN: (n) => `Requests waiting for your fingerprint · ${n}`,
    nsTitle: { aib: 'AIB action', claude_plugin: 'Claude plugin command', shared_program: 'Shared program' }, nsUnknown: 'Unrecognised request',
    nsKnown: 'This is not a sign sheet: this version of AIB approves sign sheets only, so this request will be returned and no fingerprint window will appear. To do it, the sending seat should write it as a sign sheet.',
    nsNull: 'AIB does not recognise this request; it will be returned and no fingerprint window will appear.', nsWhy: 'Why it is not recognised', cmd: 'Action requested',
    kwSay: {
      argv_shape: 'The request is not in the right format', argv_chars: 'The request contains characters that are not allowed', argv_too_long: 'The request is too long',
      aib_subcommand: 'This version does not accept this kind of AIB command', aib_allow_unsigned: 'This kind of AIB command must be sent as a sign sheet',
      claude_subcommand: 'This version does not accept this kind of Claude plugin command', claude_flag: 'The Claude plugin command has an option that is not allowed', claude_install_ref: 'The name of the plugin to install is not written correctly',
      sign_shape: 'The sign sheet was not sent the right way', sign_missing: 'This sign sheet cannot be found', sign_path: 'The sign sheet is not in the required folder', sign_needs_strong: 'The sign sheet must be sent with your own fingerprint',
      generic_shape: 'The shared program was not sent the right way', generic_missing: "The shared program's parameter file cannot be found", generic_needs_strong: 'The shared program must be sent with your own fingerprint',
      not_allowed: 'This version does not accept this kind of request',
    },
    kwElse: 'This version does not accept this kind of request',
    unreadable: 'This request cannot be read; if a fingerprint window appears, press Cancel first.',
    hid: 'invisible character', count: (n) => String(n), stop: '. ', colon: ': ',
  };
  const WJA = {
    title: '指紋認証を待っている依頼', hint: '指紋を押す前に: sha256 の先頭 16 文字を照らし合わせ、システムの指紋ウィンドウの表示と同じときだけ押してください。違う場合や、待っている依頼でない場合は、指紋ウィンドウでキャンセルを押してください。このページでは承認できません。全文を表示するだけです。',
    more: (n) => `ほかに ${n} 件あります(一度に表示するのは最大 20 件)`,
    sha: 'sha256 先頭 16', shaFull: 'sha256 全体', shaBad: 'sha256 の形式が正しくありません: 指紋を押さず、指紋ウィンドウでキャンセルを押してください。',
    stage: { queued: '順番待ち', deciding: '指紋ウィンドウが開いているか、実行中' },
    kind: { sign_script: '署名シート', aib: 'AIB の操作', claude_plugin: 'Claude プラグイン', shared_program: '共有プログラム' },
    seat: '送信元', whoUnknown: '別の AI', summary: '送信メモ(送信した席が書いたもの)',
    purpose: '目的(シートに書かれたもの)', hosts: 'HOST(シートに書かれたもの)', noHosts: 'シートに HOST= がありません',
    lint: 'チェック', lintOk: 'チェック合格', lintBad: 'チェック不合格', lintNone: 'チェックできませんでした', lintMore: (n) => `ほかに ${n} 件`,
    acked: '送信した席が事前に確認した項目', ackedMore: (n) => `ほかに ${n} 件`, line: (n) => `${n} 行目`,
    reh: 'リハーサル', noReh: 'リハーサルの記録がありません', rehEnv: 'リハーサルした場所', rehRc: '受領記録',
    full: '全文', open: (n) => `全文を表示(${n} 行)`,
    why: {
      not_sign: 'これは署名シートではありません', sign_unreadable: 'この署名シートを読み取れません', lint_ack_code: '事前確認のコードが一致しません',
      not_utf8: '全文が UTF-8 テキストではないため、ここに表示できません', unreadable: 'この依頼のファイルを読み取れません',
    },
    whyTail: '指紋を押さず、指紋ウィンドウでキャンセルを押してください。', noText: '全文を読み取れません',
    tooLong: { name: '名前', purpose: '目的', hosts: 'HOST の行' }, tooLongN: (k, n) => `${W.tooLong[k]}が ${n} 文字を超えています`,
    tooLongTail: '。指紋ウィンドウで拒否されるので、送信した席に短くしてもらってください。',
    hide: '閉じる', showN: (n) => `指紋認証を待っている依頼 · ${n} 件`,
    nsTitle: { aib: 'AIB の操作', claude_plugin: 'Claude プラグインのコマンド', shared_program: '共有プログラム' }, nsUnknown: '認識できない依頼',
    nsKnown: 'これは署名シートではありません: この版の AIB は署名シートしか承認しないため、この依頼は差し戻され、指紋ウィンドウは表示されません。実行するには、送信した席が署名シートとして書き直す必要があります。',
    nsNull: 'AIB はこの依頼を認識できません。差し戻され、指紋ウィンドウは表示されません。', nsWhy: '認識できない理由', cmd: '依頼された操作',
    kwSay: {
      argv_shape: '依頼の形式が正しくありません', argv_chars: '依頼に使えない文字が含まれています', argv_too_long: '依頼が長すぎます',
      aib_subcommand: 'この版ではこの種類の AIB コマンドを受け付けません', aib_allow_unsigned: 'この種類の AIB コマンドは署名シートとして送る必要があります',
      claude_subcommand: 'この版ではこの種類の Claude プラグインコマンドを受け付けません', claude_flag: 'Claude プラグインコマンドに使えないオプションがあります', claude_install_ref: 'インストールするプラグイン名の書き方が正しくありません',
      sign_shape: '署名シートの送り方が正しくありません', sign_missing: 'この署名シートが見つかりません', sign_path: '署名シートが決められたフォルダにありません', sign_needs_strong: '署名シートは本人の指紋で送る必要があります',
      generic_shape: '共有プログラムの送り方が正しくありません', generic_missing: '共有プログラムが使うパラメータファイルが見つかりません', generic_needs_strong: '共有プログラムは本人の指紋で送る必要があります',
      not_allowed: 'この版ではこの種類の依頼を受け付けません',
    },
    kwElse: 'この版ではこの種類の依頼を受け付けません',
    unreadable: 'この依頼を読み取れません。指紋ウィンドウが表示されたら、まずキャンセルを押してください。',
    hid: '見えない文字', count: (n) => `${n} 件`, stop: '。', colon: ':',
  };
  const WKO = {
    title: '지문 인증을 기다리는 요청', hint: '지문을 누르기 전에: sha256 앞 16자를 비교해서 시스템 지문 창에 표시된 것과 같을 때만 누르세요. 다르거나 기다리던 요청이 아니면 지문 창에서 취소를 누르세요. 이 페이지에서는 승인할 수 없고 전문만 보여 줍니다.',
    more: (n) => `목록에 없는 요청이 ${n}개 더 있습니다(한 번에 최대 20개까지 표시)`,
    sha: 'sha256 앞 16자', shaFull: 'sha256 전체', shaBad: 'sha256 형식이 올바르지 않습니다: 지문을 누르지 말고 지문 창에서 취소를 누르세요.',
    stage: { queued: '대기 중', deciding: '지문 창이 열려 있거나 실행 중' },
    kind: { sign_script: '서명 시트', aib: 'AIB 작업', claude_plugin: 'Claude 플러그인', shared_program: '공유 프로그램' },
    seat: '보낸 쪽', whoUnknown: '다른 AI', summary: '보낸 메모(보낸 좌석이 쓴 것)',
    purpose: '목적(시트에 쓰인 것)', hosts: 'HOST(시트에 쓰인 것)', noHosts: '시트에 HOST= 가 없습니다',
    lint: '검사', lintOk: '검사 통과', lintBad: '검사 실패', lintNone: '검사하지 못했습니다', lintMore: (n) => `${n}건 더 있음`,
    acked: '보낸 좌석이 미리 확인한 항목', ackedMore: (n) => `${n}건 더`, line: (n) => `${n}번째 줄`,
    reh: '리허설', noReh: '리허설 기록이 없습니다', rehEnv: '리허설한 곳', rehRc: '영수증',
    full: '전문', open: (n) => `전문 펼치기(총 ${n}줄)`,
    why: {
      not_sign: '이것은 서명 시트가 아닙니다', sign_unreadable: '이 서명 시트를 읽을 수 없습니다', lint_ack_code: '미리 확인한 코드가 맞지 않습니다',
      not_utf8: '전문이 UTF-8 텍스트가 아니라서 여기에 표시할 수 없습니다', unreadable: '이 요청의 파일을 읽을 수 없습니다',
    },
    whyTail: '지문을 누르지 말고 지문 창에서 취소를 누르세요.', noText: '전문을 읽을 수 없습니다',
    tooLong: { name: '이름', purpose: '목적', hosts: 'HOST 줄' }, tooLongN: (k, n) => `${W.tooLong[k]}이(가) ${n}자를 넘습니다`,
    tooLongTail: '. 지문 창에서 거부되니 보낸 좌석에 줄여 달라고 하세요.',
    hide: '접기', showN: (n) => `지문 인증을 기다리는 요청 · ${n}건`,
    nsTitle: { aib: 'AIB 작업', claude_plugin: 'Claude 플러그인 명령', shared_program: '공유 프로그램' }, nsUnknown: '인식할 수 없는 요청',
    nsKnown: '이것은 서명 시트가 아닙니다: 이 버전의 AIB는 서명 시트만 승인하므로 이 요청은 반려되고 지문 창은 뜨지 않습니다. 실행하려면 보낸 좌석이 서명 시트로 다시 써야 합니다.',
    nsNull: 'AIB가 이 요청을 인식하지 못합니다. 반려되며 지문 창은 뜨지 않습니다.', nsWhy: '인식하지 못한 이유', cmd: '요청한 작업',
    kwSay: {
      argv_shape: '요청 형식이 올바르지 않습니다', argv_chars: '요청에 허용되지 않는 문자가 있습니다', argv_too_long: '요청이 너무 깁니다',
      aib_subcommand: '이 버전은 이런 AIB 명령을 받지 않습니다', aib_allow_unsigned: '이런 AIB 명령은 서명 시트로 보내야 합니다',
      claude_subcommand: '이 버전은 이런 Claude 플러그인 명령을 받지 않습니다', claude_flag: 'Claude 플러그인 명령에 허용되지 않는 옵션이 있습니다', claude_install_ref: '설치할 플러그인 이름 형식이 올바르지 않습니다',
      sign_shape: '서명 시트를 보낸 방식이 올바르지 않습니다', sign_missing: '이 서명 시트를 찾을 수 없습니다', sign_path: '서명 시트가 정해진 폴더에 없습니다', sign_needs_strong: '서명 시트는 본인 지문으로 보내야 합니다',
      generic_shape: '공유 프로그램을 보낸 방식이 올바르지 않습니다', generic_missing: '공유 프로그램이 쓸 매개변수 파일을 찾을 수 없습니다', generic_needs_strong: '공유 프로그램은 본인 지문으로 보내야 합니다',
      not_allowed: '이 버전은 이런 요청을 받지 않습니다',
    },
    kwElse: '이 버전은 이런 요청을 받지 않습니다',
    unreadable: '이 요청을 읽을 수 없습니다. 지문 창이 뜨면 먼저 취소를 누르세요.',
    hid: '보이지 않는 문자', count: (n) => `${n}건`, stop: '. ', colon: ': ',
  };
  const WS = { 'zh-TW': WZ, en: WEN, ja: WJA, ko: WKO };
  const pickW = () => { const L = String(document.documentElement.lang || ''); return WS[L] || WS[L.slice(0, 2)] || WZ; };
  let W = WZ;
  const ST = { get: null, sse: null, last: '', list: [], more: 0, off: false, small: true, open: new Set(), busy: false, again: false, ctl: null, gen: 0, back: 0, bad: false, told: '' };
  // 預設收成一顆「等你按指紋的單 · N 張」(9ad07 12-16 第二輪:不蓋頁面內容、不動外框排版);按了才展開,收起回到這一顆;新單進來只換數字,不自己展開

  const box = () => {
    let b = document.getElementById('r40cs');
    if (!b) { b = document.createElement('div'); b.id = 'r40cs'; b.setAttribute('role', 'region'); b.setAttribute('aria-label', W.title); document.body.append(b); }
    return b;
  };
  const locked = () => { const a = document.getElementById('app'); return !!(a && a.inert); };
  const isSha = (s) => typeof s === 'string' && /^[0-9a-f]{64}$/i.test(s);
  const lines = (t) => String(t).split('\n').length;
  const num = (v) => (Number.isFinite(v) && v > 0 ? v : 0);
  // 誰送的(9ad07 12-16):不給內部碼 ⇒ 人格名 · 五碼(r40data 的 AI 名單:people[].n、people[].s[].id 五碼);對不到寫「另一位 AI」,不露原本的 seat id
  const whoName = (seat) => {
    const c = String(seat).replace(/^seat_/, '').slice(0, 5).toLowerCase();
    const D = window.r40data && window.r40data.D, P = D && Array.isArray(D.people) ? D.people : [];
    const a = c && P.find((x) => x && Array.isArray(x.s) && x.s.some((y) => y && String(y.id).toLowerCase() === c));
    return a && a.n ? `${a.n} · ${c}` : W.whoUnknown;
  };

  // 欄位不認得時的通用畫法(字串 / 陣列 / 物件的每一欄)
  function val(v) {
    if (v == null) return '';
    if (typeof v === 'string') return `<span>${show(v)}</span>`;
    if (typeof v === 'number' || typeof v === 'boolean') return `<span>${esc(String(v))}</span>`;
    const row = (x) => (x && typeof x === 'object' && !Array.isArray(x) ? Object.keys(x).map((k) => `<b>${show(k)}</b>:${val(x[k])}`).join(' · ') : val(x));
    if (Array.isArray(v)) return v.length ? `<ul>${v.map((x) => `<li>${row(x)}</li>`).join('')}</ul>` : '';
    if (typeof v === 'object') return `<ul>${Object.keys(v).map((k) => `<li><b>${show(k)}</b>:${val(v[k])}</li>`).join('')}</ul>`;
    return '';
  }
  // 一條檢查發現 {rule, line, state, msg}:「第 N 行 · rule · msg(state)」
  const finding = (f) => {
    if (!f || typeof f !== 'object') return `<li>${val(f)}</li>`;
    const a = [];
    if (Number.isFinite(f.line)) a.push(esc(W.line(f.line)));
    if (f.rule != null) a.push(`<code>${show(f.rule)}</code>`);
    if (f.msg != null) a.push(show(f.msg));
    if (f.state != null) a.push(`<small>${show(f.state)}</small>`);
    return `<li>${a.join(' · ')}</li>`;
  };
  function lintHtml(l) {
    if (!l || typeof l !== 'object') return `<dd class="dim">${esc(W.lintNone)}</dd>`;
    const fs = Array.isArray(l.findings) ? l.findings : [], ak = Array.isArray(l.acked) ? l.acked : [];
    const head = l.ok === true ? `<span class="r40cs-ok">${esc(W.lintOk)}</span>` : `<span class="r40cs-lint">${esc(W.lintBad)}</span>`;
    const list = fs.length ? `<ul class="r40cs-lint">${fs.map(finding).join('')}</ul>` : '';
    const more = num(l.findings_more) ? `<p class="r40cs-lint">${esc(W.lintMore(l.findings_more))}</p>` : '';
    const acked = ak.length || num(l.acked_more) ? `<div class="r40cs-acked"><span>${esc(W.acked)}</span><ul>${ak.map(finding).join('')}</ul>${num(l.acked_more) ? `<p>${esc(W.ackedMore(l.acked_more))}</p>` : ''}</div>` : '';
    return `<dd>${head}${list}${more}${acked}</dd>`;
  }
  function rehHtml(r) {
    if (!r || typeof r !== 'object') return `<dd class="dim">${esc(W.noReh)}</dd>`;
    const known = r.env != null || r.receipt != null;
    if (!known) return `<dd>${val(r)}</dd>`;
    return `<dd><ul class="r40cs-hosts">${r.env != null ? `<li>${esc(W.rehEnv)}${esc(W.colon)}${show(r.env)}</li>` : ''}${r.receipt != null ? `<li>${esc(W.rehRc)}${esc(W.colon)}<code>${show(r.receipt)}</code></li>` : ''}</ul></dd>`;
  }

  function one(p) {
    const id = String(p.id == null ? '' : p.id);
    const why = typeof p.why === 'string' && p.why ? p.why : '';
    if (why === 'not_sign') return notSign(p, id);
    if (why === 'unreadable' && p.kind == null && p.sha256 == null) return `<article class="r40cs-one r40cs-ns" data-r40csone="${esc(id)}"><h4>${W.stage[p.stage] ? `<span class="r40cs-tag">${esc(W.stage[p.stage])}</span>` : ''}${esc(W.nsUnknown)}</h4><p class="r40cs-note">${esc(W.unreadable)}</p></article>`;
    const sha = isSha(p.sha256) ? p.sha256.toLowerCase() : '';
    // sha256 是 aibd 讀檔算的(不從全文裡抓);讀不到 / 不是簽核單時是 null,那時只寫原因,不另畫 sha 的紅字
    const head = sha
      ? `<p class="r40cs-sha"><span>${esc(W.sha)}</span><b class="num">${esc(sha.slice(0, 16))}</b></p><p class="r40cs-shaf dim"><span>${esc(W.shaFull)}</span> <code>${esc(sha)}</code></p>`
      : (p.sha256 == null && why ? '' : `<p class="r40cs-bad" role="alert">${esc(W.shaBad)}</p>`);
    const whyP = why ? `<p class="r40cs-bad" role="alert">${esc(W.why[why] || W.noText)}${esc(W.stop)}${esc(W.whyTail)}</p>` : '';
    const hs = Array.isArray(p.hosts) ? p.hosts.filter((h) => typeof h === 'string') : [];
    const purp = typeof p.purpose === 'string' ? p.purpose : '';
    // 超過指紋視窗上限的:照樣整段給他看,另外寫一行「會拒收」
    // aibd 給 too_long(= 指紋視窗 consent_run::window() 的 TooLong{field,max},同一段程式量的)⇒ 照它寫;
    //   舊版沒有這一欄 ⇒ 頁面自己粗量(字數照字算;HOST 以「、」連接)。視窗的量法(no_sha 兩次、HOST 尾巴「 等 N 個」)頁面算不準,邊界可能差一點
    const tl = p.too_long, over = tl && typeof tl === 'object' && W.tooLong[tl.field] ? [[tl.field, Number.isFinite(tl.max) ? tl.max : MAX[tl.field]]]
      : 'too_long' in p ? []
      : [len(p.name) > MAX.name && ['name', MAX.name], len(purp) > MAX.purpose && ['purpose', MAX.purpose], len(hs.join('、')) > MAX.hosts && ['hosts', MAX.hosts]].filter(Boolean);
    const overP = over.map(([k, n]) => `<p class="r40cs-bad" role="alert">${esc(W.tooLongN(k, n) + W.tooLongTail)}</p>`).join('');
    const tag = [W.kind[p.kind], W.stage[p.stage]].filter(Boolean).map((t) => `<span class="r40cs-tag">${esc(t)}</span>`).join('');
    const who = typeof p.seat === 'string' && p.seat ? `<dt>${esc(W.seat)}</dt><dd>${show(whoName(p.seat))}</dd>` : '';
    const sum = typeof p.summary === 'string' && p.summary ? `<dt>${esc(W.summary)}</dt><dd>${show(p.summary)}</dd>` : '';
    const purpose = purp ? `<dt>${esc(W.purpose)}</dt><dd>${show(purp)}</dd>` : '';
    const hosts = `<dt>${esc(W.hosts)}</dt>` + (hs.length ? `<dd><ul class="r40cs-hosts">${hs.map((h) => `<li><code>${show(h)}</code></li>`).join('')}</ul></dd>` : `<dd class="dim">${esc(W.noHosts)}</dd>`);
    let full = '';
    if (typeof p.text === 'string') {
      const n = lines(p.text), pre = `<pre class="r40cs-pre" tabindex="0">${show(p.text)}</pre>`;
      full = n <= LONG_LINES && p.text.length <= LONG_CHARS ? pre
        : `<details data-r40csid="${esc(id)}"${ST.open.has(id) ? ' open' : ''}><summary>${esc(W.open(n))}</summary>${pre}</details>`;
    } else if (!why) full = `<p class="r40cs-bad" role="alert">${esc(W.noText)}${esc(W.stop)}${esc(W.whyTail)}</p>`;
    return `<article class="r40cs-one" data-r40csone="${esc(id)}"><h4>${tag}<code>${show(p.name || '')}</code></h4>${head}${whyP}${overP}`
      + `<dl>${who}${sum}${purpose}${hosts}<dt>${esc(W.lint)}</dt>${lintHtml(p.lint)}<dt>${esc(W.reh)}</dt>${rehHtml(p.rehearsal)}${full ? `<dt>${esc(W.full)}</dt><dd>${full}</dd>` : ''}</dl></article>`;
  }

  // 不是簽核單的請求:標題寫它是什麼(kind + 送件說明),灰字說明會被退回、不跳指紋視窗;不畫 sha、全文、檢查,也不叫他取消(aeb5c M2,9ad07 12-16;18992 cmd / kind_why)
  // 這一張是不是簽核單(要按指紋的那種):不是簽核單(not_sign)、讀不到的請求檔(只有 id / stage)都不算;一張都沒有時,欄頭不寫「…就在指紋視窗按取消」(aeb5c L1)
  function sheet(p) {
    const why = p && typeof p.why === 'string' ? p.why : '';
    return !!p && why !== 'not_sign' && !(why === 'unreadable' && p.kind == null && p.sha256 == null);
  }
  function notSign(p, id) {
    const t = W.nsTitle[p.kind] || W.nsUnknown;
    const sum = typeof p.summary === 'string' && p.summary ? p.summary : '';
    const tag = W.stage[p.stage] ? `<span class="r40cs-tag">${esc(W.stage[p.stage])}</span>` : '';
    const who = typeof p.seat === 'string' && p.seat ? `<dt>${esc(W.seat)}</dt><dd>${show(whoName(p.seat))}</dd>` : '';
    const cmd = typeof p.cmd === 'string' && p.cmd ? `<dt>${esc(W.cmd)}</dt><dd><code>${show(p.cmd)}</code></dd>` : '';
    const kw = !W.nsTitle[p.kind] && typeof p.kind_why === 'string' && p.kind_why ? `<dt>${esc(W.nsWhy)}</dt><dd title="${esc(p.kind_why)}">${esc(Object.prototype.hasOwnProperty.call(W.kwSay, p.kind_why) ? W.kwSay[p.kind_why] : W.kwElse)}</dd>` : '';
    return `<article class="r40cs-one r40cs-ns" data-r40csone="${esc(id)}"><h4>${tag}${esc(t)}${sum ? ':' + show(sum) : ''}</h4>`
      + `<p class="r40cs-note">${esc(W.nsTitle[p.kind] ? W.nsKnown : W.nsNull)}</p>${cmd || kw || who ? `<dl>${cmd}${kw}${who}</dl>` : ''}</article>`;
  }

  // 放在頂列底下、底列上面(9ad07:不蓋住頂列的分頁、鎖、語言鈕,也不蓋底列)
  function place(b) {
    const h = document.querySelector('#app header.head'), f = document.querySelector('#app footer.foot'), vh = window.innerHeight || 0;
    const top = h ? Math.max(0, Math.round(h.getBoundingClientRect().bottom)) + 8 : 12;
    const bot = f && vh ? Math.max(0, Math.round(vh - f.getBoundingClientRect().top)) + 8 : 12;
    if (!ST.small) { b.style.left = ''; b.style.right = ''; b.style.top = top + 'px'; b.style.bottom = bot + 'px'; return; }
    // 收著的那一顆:找一個不壓到能按的東西的角落(9ad07 第二輪實走:右上壓到「新專案名稱 / 新增」,左下在對話頁壓到打開的「功能」那一排)
    const r = b.getBoundingClientRect ? b.getBoundingClientRect() : { width: 0, height: 0 };
    const k = pickSpot(r.width || 200, r.height || 44, window.innerWidth || 0, vh, top, bot, obstacles());
    b.style.left = k[0] === 'l' ? '12px' : 'auto'; b.style.right = k[0] === 'r' ? '12px' : 'auto';
    b.style.top = k[1] === 't' ? top + 'px' : 'auto'; b.style.bottom = k[1] === 'b' ? bot + 'px' : 'auto';
  }
  // 角落照順序試:左下 → 右下 → 右上 → 左上;第一個一個都不壓到的就用,都壓到就挑壓到最少的
  const SPOTS = ['lb', 'rb', 'rt', 'lt'];
  function pickSpot(w, h, vw, vh, top, bot, R) {
    let best = null;
    for (const k of SPOTS) {
      const x = k[0] === 'l' ? 12 : vw - 12 - w, y = k[1] === 'b' ? vh - bot - h : top;
      const n = R.filter((q) => q.left < x + w && q.right > x && q.top < y + h && q.bottom > y).length;
      if (!n) return k;
      if (!best || n < best[1]) best = [k, n];
    }
    return best ? best[0] : SPOTS[0];
  }
  // 頁面上看得到、能按的東西(對話頁的 #chat 整塊算一個:裡面在別的框,量不到)
  function obstacles() {
    if (!document.querySelectorAll) return [];
    const seen = (x) => { for (let e = x; e && e.nodeType === 1; e = e.parentElement) { const c = getComputedStyle(e); if (c.visibility === 'hidden' || +c.opacity === 0 || e.inert) return false; } return true; };
    return [...document.querySelectorAll('#app button,#app a[href],#app input,#app select,#app textarea,#app [role=button],#app label,#app [tabindex],#chat')]
      .filter((x) => !x.closest('#r40cs') && x.getClientRects().length && seen(x)).map((x) => x.getBoundingClientRect()).filter((q) => q.width > 0 && q.height > 0);
  }
  // 外框重畫(#app 換內容)、點了什麼(選單打開 / 收起)之後,下一個畫面再找一次角落;不定時
  function replace() { const b = document.getElementById('r40cs'); if (b && !b.hidden && ST.small) place(b); }
  const soon = () => (typeof requestAnimationFrame === 'function' ? requestAnimationFrame(replace) : replace());

  function paint() {
    W = pickW(); // 照 <html lang> 挑語言(R22);換語言時下面的 MutationObserver 會再叫一次
    const b = box(), L = ST.list;
    if (b.getAttribute('aria-label') !== W.title) b.setAttribute('aria-label', W.title);
    if (!L.length || locked()) { if (b.innerHTML) b.innerHTML = ''; b.hidden = true; return; }
    b.hidden = false;
    place(b);
    if (ST.small) { b.className = 'r40cs small'; b.innerHTML = `<button type="button" class="r40cs-pill" data-r40cs="big">${esc(W.showN(L.length + ST.more))}</button>`; place(b); return; }
    // 正在捲的全文:重畫後捲回原位
    const sc = {}; for (const x of b.querySelectorAll('[data-r40csone]')) { const pr = x.querySelector('.r40cs-pre'); if (pr) sc[x.getAttribute('data-r40csone')] = pr.scrollTop; }
    const top = b.scrollTop;
    b.className = 'r40cs';
    b.innerHTML = `<div class="r40cs-hd"><h3>${esc(W.title)} · ${esc(W.count(L.length + ST.more))}</h3><button type="button" class="s" data-r40cs="small">${esc(W.hide)}</button></div>`
      + `${L.some(sheet) ? `<p class="r40cs-hint">${esc(W.hint)}</p>` : ''}${L.map(one).join('')}${ST.more ? `<p class="r40cs-hint">${esc(W.more(ST.more))}</p>` : ''}`;
    b.scrollTop = top;
    for (const x of b.querySelectorAll('[data-r40csone]')) { const k = x.getAttribute('data-r40csone'), pr = x.querySelector('.r40cs-pre'); if (pr && sc[k]) pr.scrollTop = sc[k]; }
  }

  // 讀一次(載入、事件來了、回到前景、串流重連);讀的中途又來事件 ⇒ 讀完再讀一次
  async function read() {
    if (ST.off || !ST.get || document.hidden) return;
    if (ST.busy) { ST.again = true; return; }
    ST.busy = true;
    try {
      const j = await ST.get(URL_);
      const L = j && Array.isArray(j.pending) ? j.pending.filter((p) => p && typeof p === 'object') : [];
      const more = num(j && j.more), k = JSON.stringify([L, more]);
      if (k !== ST.last) {
        ST.last = k; ST.list = L; ST.more = more;
        const ids = new Set(L.map((p) => String(p.id))); for (const x of [...ST.open]) if (!ids.has(x)) ST.open.delete(x);
        if (!L.length) ST.small = true; // 清空了 ⇒ 下一次有單照樣先收著
        paint();
      }
      told(false, k);
    } catch (e) {
      const s = e && e.status;
      if (s === 404 || s === 403 || s === 401) { ST.off = s; ST.list = []; ST.more = 0; ST.last = ''; paint(); stop(); } // 404 = R40_TODO consent.pending
      // 其他(一時讀不到):畫面照舊,不清掉正在看的單;下一個事件或回到前景再讀
      told(!ST.off, '');
    }
    ST.busy = false;
    if (ST.again && !ST.off) { ST.again = false; read(); }
  }

  // 事件串流:只收 consent.pending / consent.done(舊 aibd 不認 types= 會全送,這裡再挑一次)
  // needs.changed(待決清單變了,uiux 5A)也走這一條:aibd 只給點名要的,三種都是只推、不存的。對話框那條主串流不寫 types(每一種都要),動它會漏,所以不碰;不認得這個名字的舊 aibd 照收、只是永遠不會送
  const need = (rev) => { const n = window.r40need; if (n && n.changed) n.changed(rev); };
  async function listen() {
    if (ST.off || !ST.sse || document.hidden || ST.ctl) return;
    const g = ++ST.gen, ctl = new AbortController(); ST.ctl = ctl;
    let fed = false, dead = false;
    try {
      const r = await ST.sse(STREAM, ctl.signal);
      if (r.status === 404 || r.status === 403 || r.status === 401) dead = true;
      if (!r.ok || !r.body) throw new Error('HTTP ' + r.status);
      need(''); // 先接上、再讀清單:中間變的才不會漏(第一次、第二個分頁、斷線重連都一樣)
      const rd = r.body.getReader(), dec = new TextDecoder(); let buf = '';
      for (;;) {
        const { value, done } = await rd.read(); if (done) break;
        buf += dec.decode(value, { stream: true }).replace(/\r\n/g, '\n');
        let i;
        while ((i = buf.indexOf('\n\n')) >= 0) {
          const blk = buf.slice(0, i); buf = buf.slice(i + 2);
          const data = blk.split('\n').filter((l) => l.startsWith('data:')).map((l) => l.slice(5).trim()).join('\n');
          if (!data || (data.indexOf('"consent.') < 0 && data.indexOf('"needs.changed"') < 0)) continue;
          let m = null; try { m = JSON.parse(data); } catch (e) { continue; }
          if (m && m.type === 'needs.changed') { fed = true; ST.back = 0; need(String((m.payload && m.payload.rev) || '')); continue; }
          if (!m || !EV.includes(m.type)) continue;
          fed = true; ST.back = 0;
          // consent.done(18992 d4955f15c:payload {id, how})= 那張不再等指紋 ⇒ 直接拿掉,不再讀;consent.pending 只帶 id ⇒ 讀整張清單
          if (m.type === 'consent.done' && m.payload && m.payload.id != null) drop(String(m.payload.id)); else read();
        }
      }
    } catch (e) { /* 斷了:藏起來 / 關頁是我們自己斷的;其他退避重連 */ }
    if (ST.ctl === ctl) ST.ctl = null;
    if (dead || g !== ST.gen || ctl.signal.aborted || document.hidden || ST.off) return;
    // 斷線重連(不是定時讀):2、4、8… 秒,最多 120 秒;連回來先補讀一次
    ST.back = fed ? 2 : Math.min(120, (ST.back || 1) * 2);
    setTimeout(() => { if (g === ST.gen && !ST.ctl && !document.hidden) { read(); listen(); } }, ST.back * 1000);
  }
  function drop(id) {
    const L = ST.list.filter((p) => String(p.id) !== id); if (L.length === ST.list.length) return;
    ST.list = L; ST.open.delete(id); ST.last = JSON.stringify([L, ST.more]); if (!L.length) ST.small = true; paint(); told(ST.bad, ST.last);
  }
  // 待決那邊(r40-need.js)的數字跟著換:單變了、或這一次讀不到
  function told(bad, k) { const was = ST.bad + '|' + ST.told; ST.bad = !!bad; if (k) ST.told = k; if (was !== ST.bad + '|' + ST.told && window.r40need) window.r40need.poke(); }
  const plain = (s) => String(s == null ? '' : s).replace(HIDDEN, (x) => `⟦U+${x.codePointAt(0).toString(16).toUpperCase().padStart(4, '0')}⟧`);
  function stop() { ST.gen++; if (ST.ctl) { try { ST.ctl.abort(); } catch (e) { /* 已斷 */ } ST.ctl = null; } }

  document.addEventListener('click', (e) => {
    const t = e.target && e.target.closest && e.target.closest('#r40cs [data-r40cs]'); if (!t) return;
    ST.small = t.getAttribute('data-r40cs') === 'small'; paint();
    const f = document.querySelector(ST.small ? '#r40cs [data-r40cs="big"]' : '#r40cs [data-r40cs="small"]'); if (f) f.focus();
  });
  // 展開全文的開合記在記憶體(不寫瀏覽器儲存),重畫時照舊
  document.addEventListener('toggle', (e) => {
    const d = e.target; if (!d || !d.matches || !d.matches('#r40cs details[data-r40csid]')) return;
    const k = d.getAttribute('data-r40csid'); if (d.open) ST.open.add(k); else ST.open.delete(k);
  }, true);
  // 藏起來就斷串流;回到前景補讀一次、再接串流
  // 頁面換語言(<html lang> 變了)就照新語言重畫這一塊;不定時
  if (typeof MutationObserver === 'function') new MutationObserver(() => { if (pickW() !== W) paint(); }).observe(document.documentElement, { attributes: true, attributeFilter: ['lang'] });
  document.addEventListener('visibilitychange', () => { if (document.hidden) stop(); else if (ST.get && !ST.off) { read(); listen(); } });
  window.addEventListener('resize', () => { const b = document.getElementById('r40cs'); if (b && !b.hidden) place(b); });
  document.addEventListener('click', soon);

  window.r40consent = {
    init(o) {
      if (ST.get) return; ST.get = o.get; ST.sse = o.sse || null;
      read().then(() => listen());
      // 畫面一鎖(shell.js lock() 把 #app 設成 inert)就收掉,解鎖再畫回來
      const a = document.getElementById('app'); if (a) new MutationObserver(() => paint()).observe(a, { attributes: true, attributeFilter: ['inert'] });
      if (a) new MutationObserver(soon).observe(a, { childList: true });
    },
    /** 等著按指紋的簽核單(不是簽核單的會被退回、不用按,不算);只給待決列名字,同意照舊只在指紋視窗 */
    needs: () => ({ list: ST.list.filter(sheet).map((p) => ({ id: String(p.id), seat: typeof p.seat === 'string' ? p.seat : '', name: plain(p.name).slice(0, 60) })), more: ST.more, bad: !!ST.bad }),
    open() { ST.small = false; paint(); const f = document.querySelector('#r40cs [data-r40cs="small"]'); if (f) f.focus(); },
    paint, read, _st: ST, _one: one, _pick: pickSpot, _ws: WS,
  };
  if (typeof window.__r40consentHook === 'function') window.__r40consentHook();
})();
