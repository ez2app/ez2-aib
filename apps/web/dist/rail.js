// 側欄(彎曲毛玻璃)+ 待機圓球。樣子照定稿樣稿 r16,設計照 DESIGN-rail-aib2-1207;「還原全畫面」與待機規格是 Andy 12-12。
// 三個狀態:full(主畫面,這裡什麼都不畫)→ orb(閒置,主畫面收起停繪,只剩圓球)→ rail(點圓球展開)→ full(按「還原全畫面」)。
// 只管畫面:不連線、不停席、不動配對。設定存在 aibd(ws.js 的 save 送 rail_set)。資料由 ws.js 的 feed() 給,逐項比對,只改變了的那一顆。
// 這支壞了:window.aibRail 不存在或 fail() 收掉自己,ws.js 照常顯示主畫面。
'use strict';
(function () {
  const W = {
    'zh-TW': { you: '你', owner: '你(擁有者)', crown: '王冠', crown_auto: '輪播', crown_king: '國王', crown_queen: '女王', photo: '頭像照片(只存在這台瀏覽器)', photoPick: '選照片', photoNone: '拿掉照片', photoBad: '這個檔案太大,或讀不出圖片,換一張', photoLeft: '這一頁拿掉了,但瀏覽器沒有刪成,重新整理後可能又出現', photoKeep: '照片這次有顯示,但這個瀏覽器存不下來', nav: 'AIB 側欄', orb: '展開 AIB 側欄', full: '還原全畫面', orbNow: '縮成圓球', open: '展開側欄', close: '收起側欄', pinned: '釘選', work: '工作', decide: '等你決定', seats: '席', shared: '共同對話', inbox: '待審信件', hosts: '主機', online: '{n} 席在線', none: '現在沒有', pin: '釘選', unpin: '取消釘選', set: '側欄設定', idle: '閒置多久縮成圓球(你正在看的 AI 有新輸出時不縮)', off: '不縮', min: '{n} 分', dock: '位置', left: '左', right: '右', top: '上', bottom: '下', slow: '待機時頁面多久讀一次(有新事件照樣馬上更新)', lost: '讀不到 AIB,數字可能是舊的', busy: '先把開著的視窗或確認處理完,再縮成圓球', s0: '照常', waiting: '{n} 件等你決定', tools: '工具', shot: '截圖', pick: '取色', fav: '收藏', ask: '問 AIB', askIn: '問 AIB…', askTo: '送給 {n}', askSend: '送出', askBusy: '送出中…', askNone: '先在主畫面選一席或共同對話', askMore: '主畫面還有沒送的附件或回信,請還原全畫面再送', askLong: '這句太長,請還原全畫面送', askOk: '已送給 {n}', askMoved: '主畫面換了對象,這句沒送;字留在原本那席的草稿。請還原全畫面看一次', askCarry: '這一頁的配對是換版前留下的,不能這樣送;請還原全畫面按「重新配對」', askWait: '已交給 {n},它正在忙,這句排在後面', askFail: '沒送出,字還在', askFile: '圖片和檔案請還原全畫面再放', askKey2: '連按兩次 Enter 送出', askKey1: '{n}+Enter 送出', news: '有新版 {n}', move: '拖到畫面一邊換位置', sort: '可拖曳排序,或按 Alt+上下', gk: "在別的程式裡也能用的快捷鍵", gkOn: "開", gkOff: "關", gkrail: "叫出側欄", gkask: "游標放進對話框", gkshot: "截圖", gkWait: "按下新的組合(Esc 取消,Delete 清掉)", gkNone: "沒設", gkNo: "別的程式用了這一組,換一組", gkStart: '正在向系統登記這幾組鍵…', gkStop: "已經停下來,再按一次「開」就重新啟動", gkVer: "AIB 剛更新,重開 AIB 之後才能用", gkMiss: "上次按了,沒有頁面收到。開著 AIB 的頁面,並先在頁面上點一下", gkBad: "這一組不能用:要 Ctrl 加上 Alt 或 Shift,再加一個字母、數字或 F1–F12,而且不是系統或瀏覽器在用的", gkTaken: "這一組已經有別的功能在用" },
    en: { you: 'You', owner: 'You (owner)', crown: 'Crown', crown_auto: 'Rotate', crown_king: 'King', crown_queen: 'Queen', photo: 'Your photo (kept in this browser only)', photoPick: 'Choose a photo', photoNone: 'Remove the photo', photoBad: 'This file is too large or is not a picture that can be read; choose another', photoLeft: 'Removed on this page, but the browser did not delete it; it may come back after a reload', photoKeep: 'The photo shows now, but this browser could not keep it', nav: 'AIB sidebar', orb: 'Open the AIB sidebar', full: 'Back to full screen', orbNow: 'Shrink to a ball', open: 'Expand sidebar', close: 'Collapse sidebar', pinned: 'Pinned', work: 'Work', decide: 'Waiting for you', seats: 'Seats', shared: 'Shared chat', inbox: 'Inbox', hosts: 'Hosts', online: 'Seats online: {n}', none: 'Nothing now', pin: 'Pin', unpin: 'Unpin', set: 'Sidebar settings', idle: 'Shrink to a ball after (not while the AI you are watching is writing)', off: 'Never', min: '{n} min', dock: 'Position', left: 'Left', right: 'Right', top: 'Top', bottom: 'Bottom', slow: 'How often the page reads while shrunk (new events still show at once)', lost: 'AIB cannot be read; the numbers may be old', busy: 'Finish or close what is open first, then shrink', s0: 'As usual', waiting: '{n} waiting for you', tools: 'Tools', shot: 'Screenshot', pick: 'Pick colour', fav: 'Favourites', ask: 'Ask AIB', askIn: 'Ask AIB…', askTo: 'To {n}', askSend: 'Send', askBusy: 'Sending…', askNone: 'First choose a seat or the shared chat on the main page', askMore: 'The main page has an attachment or a reply not sent yet. Go back to full screen to send', askLong: 'This is too long. Go back to full screen to send it', askOk: 'Sent to {n}', askMoved: 'The main page moved to someone else, so this was not sent. The text is kept as a draft for the first one. Go back to full screen to check', askCarry: 'This pairing is from before the update and cannot send here. Go back to full screen and press Pair again', askWait: 'Given to {n}, who is busy: this waits its turn', askFail: 'Not sent. Your text is still here', askFile: 'Go back to full screen to add pictures or files', askKey2: 'Press Enter twice to send', askKey1: '{n}+Enter to send', news: 'New version {n}', move: 'Drag to a side of the screen', sort: 'Drag to reorder, or press Alt+Up / Down', gk: "Shortcuts that also work in other programs", gkOn: "On", gkOff: "Off", gkrail: "Open the sidebar", gkask: "Put the cursor in the message box", gkshot: "Screenshot", gkWait: "Press the new keys (Esc to cancel, Delete to clear)", gkNone: "Not set", gkNo: "Another program uses these keys; choose others", gkStart: 'Asking the system for these keys…', gkStop: "It has stopped; press On again to restart it", gkVer: "AIB was just updated; restart AIB to use it", gkMiss: "The last press reached no page. Keep an AIB page open and click in it once", gkBad: "These keys cannot be used: Ctrl with Alt or Shift, plus a letter, a digit or F1–F12, and not ones the system or browsers use", gkTaken: "Another feature already uses these keys" },
    ja: { you: 'あなた', owner: 'あなた(所有者)', crown: '王冠', crown_auto: '交互に表示', crown_king: '王', crown_queen: '女王', photo: 'アイコンの写真(このブラウザだけに保存)', photoPick: '写真を選ぶ', photoNone: '写真を外す', photoBad: 'ファイルが大きすぎるか、画像として読めません。別の写真を選んでください', photoLeft: 'このページでは外しましたが、ブラウザから削除できませんでした。再読み込みで戻ることがあります', photoKeep: '写真は今だけ表示しています。このブラウザには保存できませんでした', nav: 'AIB サイドバー', orb: 'AIB サイドバーを開く', full: '全画面に戻す', orbNow: '小さな玉にする', open: 'サイドバーを広げる', close: 'サイドバーをたたむ', pinned: 'ピン留め', work: '作業', decide: 'あなたの決定待ち', seats: '席', shared: '共有チャット', inbox: '受信箱', hosts: 'ホスト', online: '{n} 席オンライン', none: '今はありません', pin: 'ピン留めする', unpin: 'ピン留めを外す', set: 'サイドバーの設定', idle: '小さな玉になるまでの時間(見ている AI が出力している間は縮みません)', off: 'しない', min: '{n} 分', dock: '位置', left: '左', right: '右', top: '上', bottom: '下', slow: '待機中にページが読む間隔(新しい出来事はすぐ反映)', lost: 'AIB を読み取れません。数字は古い可能性があります', busy: '開いている画面や確認を先に終えてから縮めてください', s0: '通常どおり', waiting: '決定待ち {n} 件', tools: 'ツール', shot: 'スクリーンショット', pick: '色を取る', fav: 'お気に入り', ask: 'AIB に聞く', askIn: 'AIB に聞く…', askTo: '宛先:{n}', askSend: '送信', askBusy: '送信中…', askNone: '先にメイン画面で席か共有チャットを選んでください', askMore: 'メイン画面に未送信の添付か返信があります。全画面に戻して送ってください', askLong: '長すぎます。全画面に戻して送ってください', askOk: '{n} に送りました', askMoved: 'メイン画面の相手が変わったため送っていません。文は元の席の下書きに残っています。全画面に戻して確認してください', askCarry: 'このペアリングは更新前のものなので送れません。全画面に戻して「ペアリングし直す」を押してください', askWait: '{n} に渡しました。作業中なので順番を待ちます', askFail: '送れませんでした。文は残っています', askFile: '画像とファイルは全画面に戻して追加してください', askKey2: 'Enter を2回押すと送信', askKey1: '{n}+Enter で送信', news: '新しい版 {n}', move: '画面の端へドラッグして移動', sort: 'ドラッグか Alt+上下 で並べ替え', gk: "ほかのプログラムでも使えるショートカット", gkOn: "オン", gkOff: "オフ", gkrail: "サイドバーを開く", gkask: "入力欄にカーソルを置く", gkshot: "スクリーンショット", gkWait: "新しいキーを押してください(Esc で取消、Delete で消去)", gkNone: "未設定", gkNo: "ほかのプログラムが使っています。別のキーにしてください", gkStart: 'このキーをシステムに登録しています…', gkStop: "停止しました。もう一度「オン」を押すと再開します", gkVer: "AIB が更新されました。AIB を再起動すると使えます", gkMiss: "前回押したとき、受け取るページがありませんでした。AIB のページを開いて一度クリックしてください", gkBad: "このキーは使えません。Ctrl と Alt または Shift に、英字・数字・F1–F12 を組み合わせ、システムやブラウザーが使うものは避けてください", gkTaken: "このキーは別の機能で使われています" },
    ko: { you: '나', owner: '나(소유자)', crown: '왕관', crown_auto: '번갈아 보기', crown_king: '왕', crown_queen: '여왕', photo: '내 사진(이 브라우저에만 저장)', photoPick: '사진 고르기', photoNone: '사진 빼기', photoBad: '파일이 너무 크거나 그림으로 읽을 수 없습니다. 다른 사진을 고르세요', photoLeft: '이 페이지에서는 뺐지만 브라우저에서 지우지 못했습니다. 새로 고치면 다시 보일 수 있습니다', photoKeep: '사진은 지금만 보입니다. 이 브라우저에 저장하지 못했습니다', nav: 'AIB 사이드바', orb: 'AIB 사이드바 열기', full: '전체 화면으로 돌아가기', orbNow: '작은 공으로 줄이기', open: '사이드바 펼치기', close: '사이드바 접기', pinned: '고정됨', work: '작업', decide: '결정을 기다림', seats: '좌석', shared: '공동 대화', inbox: '수신함', hosts: '호스트', online: '{n}석 온라인', none: '지금은 없음', pin: '고정', unpin: '고정 해제', set: '사이드바 설정', idle: '작은 공으로 줄어드는 시간(보고 있는 AI가 출력하는 동안은 줄지 않음)', off: '안 함', min: '{n}분', dock: '위치', left: '왼쪽', right: '오른쪽', top: '위', bottom: '아래', slow: '대기 중 페이지가 읽는 간격(새 이벤트는 바로 반영)', lost: 'AIB를 읽을 수 없습니다. 숫자가 오래되었을 수 있습니다', busy: '열려 있는 창이나 확인을 먼저 마친 뒤 줄이세요', s0: '평소대로', waiting: '결정 대기 {n}건', tools: '도구', shot: '스크린샷', pick: '색 고르기', fav: '즐겨찾기', ask: 'AIB에게 묻기', askIn: 'AIB에게 묻기…', askTo: '받는 곳: {n}', askSend: '보내기', askBusy: '보내는 중…', askNone: '먼저 메인 화면에서 좌석이나 공동 대화를 고르세요', askMore: '메인 화면에 아직 보내지 않은 첨부나 답장이 있습니다. 전체 화면으로 돌아가 보내세요', askLong: '너무 깁니다. 전체 화면으로 돌아가 보내세요', askOk: '{n}에게 보냈습니다', askMoved: '메인 화면의 상대가 바뀌어 보내지 않았습니다. 글은 원래 좌석의 초안에 남아 있습니다. 전체 화면으로 돌아가 확인하세요', askCarry: '업데이트 전의 페어링이라 보낼 수 없습니다. 전체 화면으로 돌아가 다시 페어링을 누르세요', askWait: '{n}에게 전했습니다. 작업 중이라 차례를 기다립니다', askFail: '보내지 못했습니다. 글은 그대로 있습니다', askFile: '사진과 파일은 전체 화면으로 돌아가 넣으세요', askKey2: 'Enter를 두 번 누르면 전송', askKey1: '{n}+Enter로 전송', news: '새 버전 {n}', move: '화면 한쪽으로 끌어 옮기기', sort: '끌거나 Alt+위/아래로 순서 바꾸기', gk: "다른 프로그램에서도 쓰는 단축키", gkOn: "켜기", gkOff: "끄기", gkrail: "사이드바 열기", gkask: "입력란에 커서 놓기", gkshot: "화면 캡처", gkWait: "새 키를 누르세요(Esc 취소, Delete 지우기)", gkNone: "설정 안 됨", gkNo: "다른 프로그램이 쓰는 키입니다. 다른 키를 고르세요", gkStart: '이 키를 시스템에 등록하는 중…', gkStop: "멈췄습니다. '켜기'를 다시 누르면 시작합니다", gkVer: "AIB가 방금 업데이트되었습니다. AIB를 다시 시작하면 쓸 수 있습니다", gkMiss: "지난번에 눌렀을 때 받은 페이지가 없습니다. AIB 페이지를 열고 한 번 클릭하세요", gkBad: "이 키는 쓸 수 없습니다. Ctrl과 Alt 또는 Shift에 글자, 숫자, F1–F12 중 하나를 더하고 시스템이나 브라우저가 쓰는 키는 피하세요", gkTaken: "이미 다른 기능이 쓰는 키입니다" },
  };
  const IC = {
    decide: 'M5 21V4m0 0h11l-2 4 2 4H5', seats: 'M5.8 8a3.2 3.2 0 1 0 6.4 0 3.2 3.2 0 1 0-6.4 0M3 20c.6-3.4 3-5.5 6-5.5s5.4 2.1 6 5.5M15.1 9a2.4 2.4 0 1 0 4.8 0 2.4 2.4 0 1 0-4.8 0M16 14.6c2.6.1 4.4 2 5 5',
    shared: 'M4 5h16v11H9l-5 4zM8 9.5h8M8 12.5h5', inbox: 'M4 6h16v12H4zM4 7l8 6 8-6', hosts: 'M4 4h16v6.5H4zM4 13.5h16V20H4zM8 7.2h.01M8 16.7h.01',
    pin: 'M9 4h6l-1 6 3 3H7l3-3zM12 13v7', full: 'M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5', orb: 'M6 12a6 6 0 1 0 12 0 6 6 0 1 0-12 0', set: 'M4 7h9M17 7h3M13 5v4M4 17h3M11 17h9M7 15v4', fold: 'M4 5v14M20 12H9m5-5-5 5 5 5',
    shot: 'M4 8V6a2 2 0 0 1 2-2h2M16 4h2a2 2 0 0 1 2 2v2M20 16v2a2 2 0 0 1-2 2h-2M8 20H6a2 2 0 0 1-2-2v-2M9 12a3 3 0 1 0 6 0 3 3 0 1 0-6 0', pick: 'm14.5 5.5 4 4M17 3l4 4-2.5 2.5-4-4zM14.5 7.5 6 16l-1 4 4-1 8.5-8.5', fav: 'm12 3.5 2.6 5.3 5.9.9-4.3 4.1 1 5.8-5.2-2.8-5.2 2.8 1-5.8-4.3-4.1 5.9-.9z',
    ask: 'M5 18.5V7a2.5 2.5 0 0 1 2.5-2.5h9A2.5 2.5 0 0 1 19 7v6.5a2.5 2.5 0 0 1-2.5 2.5H9.5zM9 9h6M9 12h3.5', send: 'M12 19V5M6 11l6-6 6 6',
  };
  const TOOLS = ['shot', 'pick', 'fav']; // 這台沒有的不畫(ws.js 的 feed 說有哪幾樣)
  const KINDS = ['decide', 'seats', 'shared', 'inbox', 'hosts'];
  // 設定由 aibd 保管、檢查(rail_status / rail_set);讀到之前先用跟 aibd 一樣的預設
  const C = { idle: [0, 1, 3, 5, 10], slow: [0, 1, 5], dock: ['left', 'right', 'top', 'bottom'] };
  const P = { idle: 3, slow: 0, dock: 'left', open: true, kids: true, pins: ['decide'], orb: null };
  let home = P.dock; // 選定的位置;橫放時沒地方放設定,開著設定的那一下暫時靠左
  let H = null, host = null, root = null, state = 'full', dead = false, cssOk = false, D = { seats: [], decide: 0, inbox: 0, off: false, tools: [], ask: null, news: '', me: { name: '', crown: 'auto', photo: '' } }, ready = false, noteT = 0, idleT = 0, seenAt = Date.now(), draws = 0, beatT = 0, mo = null, ro = null;
  const $ = (q) => root.querySelector(q);
  const lang = () => { const l = H && H.lang ? H.lang() : ''; return W[l] ? l : 'en'; };
  const w = (k, n) => String(W[lang()][k]).replace('{n}', n === undefined ? '' : String(n));
  const still = () => { try { return matchMedia('(prefers-reduced-motion: reduce)').matches; } catch (e) { return true; } };
  const save = (k, v) => { if (H && H.save) H.save({ [k]: v }); };
  // 任何一步丟錯:收掉自己、還主畫面,不再起來
  function fail(e) {
    if (dead) return; dead = true; state = 'full';
    clearTimeout(idleT); clearTimeout(beatT); if (mo) mo.disconnect(); if (ro) ro.disconnect();
    try { if (host) host.remove(); } catch (x) { /* 已經不在 */ }
    try { if (H) H.onState('full'); } catch (x) { /* 主畫面那側自己會收 */ }
    try { console.error('[rail]', e); } catch (x) { /* 沒有 console */ }
  }
  const safe = (f) => function (...a) { if (dead) return undefined; try { return f.apply(this, a); } catch (e) { fail(e); return undefined; } };

  function mk(tag, cls, kids) { const e = document.createElement(tag); if (cls) e.className = cls; if (tag === 'button') e.type = 'button'; for (const k of kids || []) e.append(k); return e; }
  function icon(k) {
    const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg'), p = document.createElementNS('http://www.w3.org/2000/svg', 'path');
    s.setAttribute('viewBox', '0 0 24 24'); s.setAttribute('aria-hidden', 'true'); p.setAttribute('d', IC[k]); s.append(p); return mk('span', 'tileic', [s]);
  }
  function row(k, cls) { const b = mk('button', 'row it ' + (cls || ''), [icon(k), mk('span', 't lbl')]); b.dataset.k = k; return b; }
  // 骨架只建一次;之後只改字與屬性
  const FRAME = `<link rel="stylesheet" href="rail.css"><div class="bg" aria-hidden="true"><svg viewBox="0 0 1600 1000" preserveAspectRatio="xMidYMid slice"><defs><radialGradient id="g0" cx="72%" cy="18%" r="85%"><stop class="b0" offset="0"/><stop class="b1" offset=".45"/><stop class="b2" offset="1"/></radialGradient><linearGradient id="g1" x1="0" y1="0" x2="1" y2="1"><stop class="c0" offset="0"/><stop class="c1" offset=".5"/><stop class="c2" offset="1"/></linearGradient><linearGradient id="g2" x1="0" y1="0" x2="0" y2="1"><stop class="d0" offset="0"/><stop class="d1" offset="1"/></linearGradient><filter id="soft"><feGaussianBlur stdDeviation="6"/></filter></defs><rect width="1600" height="1000" fill="url(#g0)"/><path d="M-50,330 C300,180 640,420 980,330 S1500,140 1700,220 L1700,-50 L-50,-50Z" fill="url(#g1)" opacity=".55"/><path d="M-50,610 C320,420 760,760 1120,560 S1520,380 1700,430 L1700,1100 L-50,1100Z" fill="url(#g2)"/><path class="ln" d="M-50,610 C320,420 760,760 1120,560 S1520,380 1700,430" stroke-width="2.2" opacity=".85"/><path class="ln" d="M-50,640 C320,450 760,790 1120,590 S1520,410 1700,460" stroke-width="18" opacity=".06" filter="url(#soft)"/><path class="ln" d="M-50,330 C300,180 640,420 980,330 S1500,140 1700,220" stroke-width="1.4" opacity=".5"/></svg></div>
<nav class="rail" data-dock="left"><div class="drop"></div><div class="handle" aria-hidden="true"><i></i></div><svg class="halo" aria-hidden="true"><defs><linearGradient id="hg" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#e8f6ff"/><stop offset=".4" stop-color="#b9a8ff"/><stop offset=".7" stop-color="#9ff0d8"/><stop offset="1" stop-color="#ffd6ec"/></linearGradient><filter id="hb" x="-20%" y="-20%" width="140%" height="140%"><feGaussianBlur stdDeviation="9"/></filter></defs><path id="halop" stroke="url(#hg)" filter="url(#hb)"/></svg>
<div class="shape"><div class="glass"></div><canvas class="aurora" width="36" height="96"></canvas><div class="sheen"></div></div><svg class="rim" aria-hidden="true"><defs><linearGradient id="rg" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".85"/><stop offset=".35" stop-color="#ffd9ec" stop-opacity=".55"/><stop offset=".6" stop-color="#cfe3ff" stop-opacity=".5"/><stop offset="1" stop-color="#fff" stop-opacity=".7"/></linearGradient></defs><path id="rimp" fill="none" stroke="url(#rg)" stroke-width="1.2"/><path id="rimi" fill="none" stroke-width="1"/></svg>
<div class="in"><div class="row head"><span class="logo"><b class="glassword">AIB</b></span></div><div class="msg" hidden></div></div></nav>
<button type="button" class="orb"><span class="oi"><span class="glow"></span><span class="ball"><b>AIB</b></span><i class="dot" hidden></i><i class="lost" hidden>!</i></span></button><div class="askfly" hidden></div><div class="snapbar"></div><div class="sr" role="status"></div>`;
  // 頭像上的冠(樣稿 r16):國王、女王各一款,還沒選就輪流;顏色跟色系走。頁面 CSP 不准行內樣式,漸層的顏色在 rail.css
  const CROWN = (() => {
    const g = 'fill="url(#cg)" stroke="#fff" stroke-opacity=".7" stroke-width=".7" stroke-linejoin="round"', K = 'M4 17 L2.5 5.5 L9.5 10.5 L16 1.8 L22.5 10.5 L29.5 5.5 L28 17 Z', Q = 'M3.5 19.5 Q16 14.6 28.5 19.5 L27.4 13.6 Q24.6 9.6 21.6 12.2 Q19.4 5.2 16 2.6 Q12.6 5.2 10.4 12.2 Q7.4 9.6 4.6 13.6 Z', dot = (x, y, r, c) => `<circle cx="${x}" cy="${y}" r="${r}" fill="${c}"/>`, shine = (id) => `<g clip-path="url(#${id})"><rect class="shine" x="-4" y="0" width="8" height="22" fill="url(#cs)"/></g>`;
    return `<svg viewBox="0 0 32 22"><defs><linearGradient id="cg" x1="0" y1="0" x2="0" y2="1"><stop class="cg0" offset="0"/><stop class="cg1" offset=".45"/><stop class="cg2" offset="1"/></linearGradient><linearGradient id="cs" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#fff" stop-opacity="0"/><stop offset=".5" stop-color="#fff" stop-opacity=".95"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></linearGradient><clipPath id="ck"><path d="${K}"/><rect x="3.6" y="16.4" width="24.8" height="4.2" rx="1.4"/></clipPath><clipPath id="cq"><path d="${Q}"/></clipPath></defs><g class="ck"><path d="${K}" ${g}/><rect x="3.6" y="16.4" width="24.8" height="4.2" rx="1.4" ${g}/>${dot(2.5, 5.2, 1.6, '#fff6d0') + dot(16, 1.6, 1.8, '#fff6d0') + dot(29.5, 5.2, 1.6, '#fff6d0') + dot(16, 18.5, 1.4, '#ff5a6a') + dot(9.5, 18.5, 1, '#5ab0ff') + dot(22.5, 18.5, 1, '#5ab0ff') + shine('ck')}</g><g class="cq"><path d="${Q}" ${g}/><path d="M16 6.2 Q18.2 9.2 16 12.6 Q13.8 9.2 16 6.2Z" fill="#ff7ab6" stroke="#fff" stroke-opacity=".8" stroke-width=".5"/>${dot(16, 2.2, 1.3, '#fff') + dot(4.6, 13.2, 1.1, '#fff') + dot(27.4, 13.2, 1.1, '#fff') + dot(10.4, 11.8, 0.9, '#fff') + dot(21.6, 11.8, 0.9, '#fff') + shine('cq')}</g></svg>`;
  })();
  // 宿主自己的擺法寫成行內 !important:用戶樣式(user.css)蓋不掉,rail.css 還沒載到也不會露出沒樣式的側欄
  function show(on) { for (const [k, v] of [['display', on ? 'block' : 'none'], ['visibility', 'visible'], ['opacity', '1'], ['position', 'fixed'], ['inset', '0'], ['width', 'auto'], ['height', 'auto'], ['transform', 'none'], ['clip-path', 'none'], ['pointer-events', 'auto'], ['z-index', '900']]) host.style.setProperty(k, v, 'important'); }
  function build() {
    host = document.createElement('div'); host.id = 'aibrail'; host.dataset.state = 'full';
    root = host.attachShadow({ mode: 'open' }); root.innerHTML = FRAME;
    show(false); const css = $('link'); css.addEventListener('load', () => { cssOk = true; }); css.addEventListener('error', () => fail(new Error('rail.css')));
    const box = $('.in'), fold = mk('button', 'fold', [icon('fold')]); fold.dataset.k = 'fold'; $('.head').append(fold);
    const sec = (id) => { const d = mk('div', 'sec', [mk('span', 'lbl')]); d.dataset.sec = id; return d; };
    const full = row('full', 'full'), zone = (id) => { const z = mk('div', 'zone'); z.dataset.zone = id; return z; };
    const set = mk('div', 'set');
    for (const id of ['idle', 'dock', 'slow']) { const g = mk('div', '', [mk('b')]); g.dataset.set = id; for (const v of C[id]) { const b = mk('button'); b.dataset.v = String(v); g.append(b); } set.append(g); }
    set.prepend(...meSet());
    box.append(meBuild(), full, mk('div', 'mid', [sec('pinned'), zone('pin'), sec('work'), zone('work'), sec('tools'), mk('div', 'tools', TOOLS.map((k) => row(k, 'tool'))), mk('div', 'grow'), set]), newsBuild(), askBuild(), row('set'), row('orb')); // 視窗矮時只有中段捲,還原、輸入框、縮成圓球一直看得到
    for (const k of KINDS) {
      const r = row(k), bd = mk('span', 'badge lbl'), pip = mk('i', 'pip'), pin = mk('button', 'pinb', [icon('pin').firstChild]); bd.hidden = pip.hidden = true; r.append(pip, bd);
      const g = mk('div', 'grp', [mk('div', 'line', [r, pin])]); g.dataset.g = k; pin.dataset.pin = k; if (k === 'seats') g.append(mk('div', 'kids')); $('[data-zone="work"]').append(g);
    }
    document.body.append(host); ro = new ResizeObserver(safe(shapeIt)); ro.observe($('.rail'));
    root.addEventListener('click', safe(click)); root.addEventListener('keydown', safe(key)); wireOrb(); wireDrag();
    addEventListener('resize', safe(() => { if (state === 'orb') placeOrb(); else if (!$('.askfly').hidden) askPlace(); }));
    root.addEventListener('pointerdown', safe((e) => { if (!$('.askfly').hidden && !e.target.closest('.askfly,[data-k="ask"]')) askFly(false); }));
    // ws.js 把 html.calm / data-theme / lang 掛在 <html>:有變才跟著改
    mo = new MutationObserver(safe(follow)); mo.observe(document.documentElement, { attributes: true, attributeFilter: ['class', 'data-theme', 'lang'] });
    follow(); words(); zones(); paintData();
  }
  function follow() {
    const r = document.documentElement, th = r.dataset.theme || '';
    if ((host.dataset.theme || '') !== th) { if (th) host.dataset.theme = th; else delete host.dataset.theme; }
    host.classList.toggle('calm', r.classList.contains('calm')); beat();
  }
  // ---------- 頭像:你的名字、在線幾席、王冠;照片縮成 128×128 只存在這個瀏覽器(ws.js 存),不上傳 ----------
  const CROWNS = ['auto', 'king', 'queen'], PHOTO = /^data:image\/jpeg;base64,[A-Za-z0-9+/]+={0,2}$/, PHOTO_MAX = 60000;
  function meBuild() {
    const on = mk('div', 'uid', [mk('span', 'lbl')]), cr = mk('span', 'crown'), b = mk('button', 'row me', [mk('span', 'av', [mk('b'), mk('i'), cr]), mk('span', 'lbl', [mk('div', 'nm'), on])]);
    on.dataset.sec = 'online'; cr.innerHTML = CROWN; cr.setAttribute('aria-hidden', 'true'); b.dataset.k = 'me'; return b;
  }
  function meSet() {
    const c = mk('div', '', [mk('b')]), p = mk('div', '', [mk('b')]), f = mk('input'); c.dataset.me = 'crown'; p.dataset.me = 'photo';
    for (const v of CROWNS) { const b = mk('button'); b.dataset.cr = v; c.append(b); }
    for (const v of ['pick', 'none']) { const b = mk('button'); b.dataset.ph = v; p.append(b); }
    f.type = 'file'; f.accept = 'image/*'; f.hidden = true; f.tabIndex = -1; p.append(f);
    f.addEventListener('change', safe(() => { const x = f.files && f.files[0]; f.value = ''; if (x) void photoIn(x).catch(fail); })); return [c, p];
  }
  // 讀不出來、太大、不是圖:說一聲,原本那張不動。解圖途中又選了別張、或按了拿掉:先選的那張作廢
  let photoN = 0;
  function photoOut() { photoN++; if (H.photo('') === false) note(w('photoLeft')); }
  async function photoIn(file) {
    const n = ++photoN; let url = ''; seenAt = Date.now();
    try { if (file.size <= 40 * 1048576) { const m = await createImageBitmap(file), c = document.createElement('canvas'), g = c.getContext('2d'), s = Math.min(m.width, m.height); c.width = c.height = 128; g.fillStyle = '#2a2a2f'; g.fillRect(0, 0, 128, 128); g.drawImage(m, (m.width - s) / 2, (m.height - s) / 2, s, s, 0, 0, 128, 128); m.close(); url = c.toDataURL('image/jpeg', 0.85); } } catch (e) { url = ''; }
    if (dead || n !== photoN) return; if (!PHOTO.test(url) || url.length > PHOTO_MAX) return note(w('photoBad')); if (H.photo && !H.photo(url)) note(w('photoKeep'));
  }
  function meWords() {
    for (const [k, on] of [['crown', H && H.crown], ['photo', H && H.photo]]) { const g = $(`[data-me="${k}"]`); g.hidden = !on; put(g.firstChild, w(k)); }
    for (const x of root.querySelectorAll('[data-cr]')) put(x, w('crown_' + x.dataset.cr)); put($('[data-ph="pick"]'), w('photoPick')); put($('[data-ph="none"]'), w('photoNone'));
  }
  function paintMe() {
    const m = D.me, r = $('.rail'), b = $('.av b'), nm = m.name || w('you'), pic = m.photo ? `url("${m.photo}")` : '';
    if (r.dataset.crown !== m.crown) { r.dataset.crown = m.crown; draws++; } put($('.nm'), nm); put(b, [...nm][0].toUpperCase());
    if (b.dataset.pic !== m.photo) { b.dataset.pic = m.photo; b.style.backgroundImage = pic; b.classList.toggle('photo', !!pic); draws++; }
    name($('[data-k="me"]'), (m.name ? m.name + ' · ' : '') + w('owner') + ' · ' + w('online', D.seats.length));
    for (const x of root.querySelectorAll('[data-cr]')) x.setAttribute('aria-pressed', String(x.dataset.cr === m.crown)); $('[data-ph="none"]').hidden = !m.photo;
  }
  const put = (e, t) => { if (e && e.textContent !== t) { e.textContent = t; draws++; } };
  const name = (e, t) => { if (e && e.getAttribute('aria-label') !== t) { e.setAttribute('aria-label', t); e.title = t; } };
  function words() {
    host.lang = lang(); $('.rail').setAttribute('aria-label', w('nav'));
    for (const k of KINDS) { put($(`[data-k="${k}"] .t`), w(k)); const on = P.pins.includes(k), b = $(`[data-pin="${k}"]`); name(b, w(on ? 'unpin' : 'pin') + ' · ' + w(k)); b.setAttribute('aria-pressed', String(on)); }
    $('.handle').title = w('move');
    put($('[data-k="full"] .t'), w('full')); put($('[data-k="orb"] .t'), w('orbNow')); put($('[data-k="set"] .t'), w('set'));
    put($('[data-sec="tools"] .lbl'), w('tools')); for (const k of TOOLS) { put($(`[data-k="${k}"] .t`), w(k)); name($(`[data-k="${k}"]`), w(k)); }
    name($('[data-k="full"]'), w('full')); name($('[data-k="orb"]'), w('orbNow')); name($('[data-k="set"]'), w('set'));
    put($('[data-sec="pinned"] .lbl'), w('pinned')); put($('[data-sec="work"] .lbl'), w('work'));
    for (const g of root.querySelectorAll('[data-set]')) {
      const id = g.dataset.set, cur = P[id]; put(g.firstChild, w(id));
      for (const b of g.querySelectorAll('button')) { const v = b.dataset.v; put(b, id === 'dock' ? w(v) : v === '0' ? w(id === 'idle' ? 'off' : 's0') : w('min', v)); b.setAttribute('aria-pressed', String(String(cur) === v)); }
    }
    meWords(); frame(); askWords();
  }
  function frame() {
    const r = $('.rail'), flat = P.dock === 'top' || P.dock === 'bottom', open = P.open && !flat; r.dataset.dock = P.dock; r.classList.toggle('open', open);
    const f = $('[data-k="fold"]'); name(f, w(open ? 'close' : 'open')); f.setAttribute('aria-expanded', String(open)); f.hidden = flat; const me = $('[data-k="me"]'); if (flat) me.removeAttribute('aria-expanded'); else me.setAttribute('aria-expanded', String(open)); // 橫放時沒得展開
    $('.kids').classList.toggle('on', P.kids); $('[data-k="seats"]').setAttribute('aria-expanded', String(P.kids && open));
    const s = $('[data-k="set"]'); s.setAttribute('aria-expanded', String($('.set').classList.contains('on') && open)); if (open) askFly(false);
  }
  // 釘選照釘選的順序(aibd 存的就是有順序的清單);其他照固定順序
  const orderOf = () => P.pins.concat(KINDS.filter((k) => !P.pins.includes(k)));
  let seen = '';
  function zones() { const sig = P.pins.join(); if (sig === seen) return; seen = sig; draws++; for (const k of orderOf()) { const z = $(`[data-zone="${P.pins.includes(k) ? 'pin' : 'work'}"]`), g = $(`[data-g="${k}"]`); z.append(g); } $('[data-sec="pinned"]').hidden = !P.pins.length; }
  // 數字變了只改那一顆;席清單的字串沒變就不碰 DOM
  function badge(k, n) {
    const r = $(`[data-k="${k}"]`), b = r.querySelector('.badge'), t = n > 99 ? '99+' : String(n); put(b, t);
    if (b.hidden !== !n) { b.hidden = !n; r.querySelector('.pip').hidden = !n; draws++; } name(r, n ? w(k) + ' · ' + t : w(k));
  }
  let kidSig = '';
  function paintData() {
    if (!root) return; let moved = false; // 有東西冒出來 / 收掉:下面的列換了高度,順著彎的內縮要重量
    badge('decide', D.decide); badge('inbox', D.inbox); badge('seats', 0); badge('shared', 0); badge('hosts', 0); put($('[data-sec="online"] .lbl'), w('online', D.seats.length)); paintMe();
    const sig = lang() + JSON.stringify(D.seats);
    if (sig !== kidSig) {
      kidSig = sig; draws++; moved = true; const L = $('.kids'); L.textContent = '';
      for (const s of D.seats) { const b = mk('button', 'kid', [mk('i'), mk('span')]); b.lastChild.textContent = s.name; b.title = s.name; b.dataset.seat = s.id; L.append(b); }
      if (!D.seats.length) { const n = mk('div', 'none'); n.textContent = w('none'); L.append(n); }
    }
    for (const k of TOOLS) { const b = $(`[data-k="${k}"]`), no = !D.tools.includes(k); if (b.hidden !== no) { b.hidden = no; draws++; moved = true; } } $('[data-sec="tools"]').hidden = !D.tools.length; askWords();
    const nw = $('.news'); if (nw.hidden !== !D.news) { nw.hidden = !D.news; draws++; moved = true; } put(nw.firstChild, D.news ? w('news', D.news) : '');
    host.classList.toggle('off', D.off); const lost = $('.orb .lost'); if (lost.hidden !== !D.off) { lost.hidden = !D.off; draws++; } tell();
    const dot = $('.orb .dot'); if (dot.hidden !== !D.decide) { dot.hidden = !D.decide; draws++; }
    name($('.orb'), w('orb') + (D.off ? ' · ' + w('lost') : '') + (D.decide ? ' · ' + w('waiting', D.decide) : '')); if (moved) shapeIt();
  }
  // 側欄裡那一行字:連不上優先;存不進去之類的說 12 秒
  let noteS = '';
  function tell() { const m = $('.msg'), t = D.off ? w('lost') : noteS; put(m, t); if (m.hidden !== !t) { m.hidden = !t; draws++; shapeIt(); } }
  function note(t) { if (!root) return; noteS = String(t || '').slice(0, 200); clearTimeout(noteT); noteT = noteS ? setTimeout(safe(() => { noteS = ''; tell(); }), 12000) : 0; tell(); }
  const num = (v) => Math.max(0, Math.min(9999, Math.floor(Number(v) || 0)));
  function feed(x) {
    const n = { seats: (Array.isArray(x && x.seats) ? x.seats : []).filter((s) => s && typeof s.id === 'string').map((s) => ({ id: s.id, name: String(s.name || s.id).slice(0, 80) })), decide: num(x && x.decide), inbox: num(x && x.inbox), off: !!(x && x.off), news: String((x && x.news) || '').slice(0, 40), tools: TOOLS.filter((k) => Array.isArray(x && x.tools) && x.tools.includes(k)), ask: x && x.ask && typeof x.ask === 'object' ? { to: String(x.ask.to || '').slice(0, 400), no: ['askNone', 'askMore', 'askMoved', 'askCarry'].includes(x.ask.no) ? x.ask.no : '', key: String(x.ask.key || '') } : null };
    { const m = (x && x.me) || {}; n.me = { name: String(m.name || '').trim().slice(0, 40), crown: CROWNS.includes(m.crown) ? m.crown : 'auto', photo: typeof m.photo === 'string' && m.photo.length <= PHOTO_MAX && PHOTO.test(m.photo) ? m.photo : '' }; }
    const more = n.decide > D.decide, cut = n.off && !D.off; if (JSON.stringify(n) === JSON.stringify(D)) return; D = n;
    if (state !== 'full') { paintData(); if (cut) put($('.sr'), w('lost')); else if (more) put($('.sr'), w('waiting', D.decide)); }
  }

  // ---------- 小對話框「問 AIB…」:送到主畫面正在看的那個對話(ws.js 的 send 走跟主畫面同一條),框上一直寫著送給誰 ----------
  // 展開時在側欄裡;收起 / 放上下時只剩一顆圖示,點了在旁邊浮出同一個框(搬同一個節點,草稿不會有兩份)。字只在這一頁的記憶體,跟主畫面的輸入框共用
  const A = { busy: false, msg: '', err: false, t: 0, at: 0 };
  function askBuild() {
    const ta = mk('textarea'), b = mk('button', 'send', [icon('send').firstChild]); ta.rows = 1; b.dataset.k = 'send';
    const ic = row('ask', 'askic'); ic.append(mk('i', 'dr'));
    ta.addEventListener('paste', safe((e) => { const c = e.clipboardData; if (c && c.files && c.files.length) { e.preventDefault(); askSay('askFile'); } }));
    ta.addEventListener('input', safe(() => { if (H.draft) H.draft(ta.value); A.msg = ''; askSize(); askWords(); }));
    return mk('div', 'ask', [ic, mk('div', 'askslot', [mk('div', 'askwrap', [mk('div', 'askto'), mk('div', 'askbox', [ta, b]), mk('div', 'askmsg')])])]);
  }
  const twice = () => !!(H && H.enter2 && H.enter2()), askHow = () => (twice() ? w('askKey2') : w('askKey1', /Mac|iP/.test((typeof navigator !== 'undefined' && navigator.platform) || '') ? '⌘' : 'Ctrl'));
  // Enter 跟主畫面同一個設定:勾了「連按兩次」⇒ 第一下換行,半秒內第二下拿掉那個換行再送;沒勾 ⇒ 只換行。Cmd / Ctrl+Enter 一律送
  function askKey(e) {
    if (e.key !== 'Enter' || e.keyCode === 229 || e.shiftKey || e.altKey) return; const ta = $('.askbox textarea'), now = Date.now(), p = ta.selectionStart;
    if (!(e.metaKey || e.ctrlKey)) { if (!twice()) return; if (!(now - A.at <= 500 && p === ta.selectionEnd && ta.value.slice(0, p).endsWith('\n'))) { A.at = now; return; } ta.value = ta.value.slice(0, p - 1) + ta.value.slice(p); }
    A.at = 0; e.preventDefault(); void askSend().catch(fail);
  }
  const askOff = () => !D.ask || !!D.ask.no || D.off;
  function askWords() {
    const ta = $('.askbox textarea'), b = $('[data-k="send"]'), has = !!ta.value.trim(), to = D.ask && !D.ask.no ? w('askTo', D.ask.to) : '', off = askOff(); $('.ask').hidden = !H || !H.send;
    put($('[data-k="ask"] .t'), w('ask')); name($('[data-k="ask"]'), w('ask') + (to ? ' · ' + to : '')); name(b, w(A.busy ? 'askBusy' : 'askSend'));
    put($('.askto'), to); const m = $('.askmsg'); put(m, D.ask && D.ask.no ? w(D.ask.no) : A.msg || (has && !A.busy ? askHow() : '')); m.classList.toggle('bad', A.err && !!A.msg);
    if (ta.placeholder !== w('askIn')) { ta.placeholder = w('askIn'); } ta.setAttribute('aria-label', w('ask') + (to ? ' · ' + to : ''));
    ta.disabled = off && !has; ta.readOnly = A.busy; b.disabled = off || !has || A.busy; $('.askbox').classList.toggle('ready', !b.disabled); $('.ask').classList.toggle('draft', has);
  }
  function askSay(k) { A.err = true; A.msg = w(k); askWords(); put($('.sr'), A.msg); }
  function askSize() { const ta = $('.askbox textarea'); ta.style.height = '30px'; ta.style.height = Math.min(Math.max(30, ta.scrollHeight || 0), 82) + 'px'; if (!$('.askfly').hidden) askPlace(); }
  function askPlace() {
    const f = $('.askfly'), i = $('[data-k="ask"]').getBoundingClientRect(), r = $('.rail').getBoundingClientRect(), W0 = f.offsetWidth || 340, h = f.offsetHeight || 80, d = P.dock, cl = (v, b) => Math.max(8, Math.min(b, v));
    const x = d === 'left' ? r.right + 12 : d === 'right' ? r.left - W0 - 12 : i.left + i.width / 2 - W0 / 2, y = d === 'top' ? r.bottom + 12 : d === 'bottom' ? r.top - h - 12 : i.top + i.height / 2 - h / 2;
    f.style.left = cl(x, innerWidth - W0 - 8) + 'px'; f.style.top = cl(y, innerHeight - h - 8) + 'px';
  }
  function askFly(on) {
    const f = $('.askfly'); if (f.hidden === !on) return; f.hidden = !on; (on ? f : $('.askslot')).append($('.askwrap')); $('[data-k="ask"]').setAttribute('aria-expanded', String(on)); draws++;
    if (on) { askPlace(); askSize(); }
  }
  function askOpen() { if (!$('.rail').classList.contains('open')) { if (!$('.askfly').hidden) return askFly(false); askFly(true); } $('.askbox textarea').focus(); return undefined; }
  async function askSend() {
    const ta = $('.askbox textarea'), v = ta.value.trim(); if (!v || A.busy) return; if (H.draft) H.draft(ta.value, true); if (askOff()) return; const { to, key: k } = D.ask;
    A.busy = true; A.msg = ''; askWords(); let r; try { r = await H.send(v, k); } catch (e) { r = { ok: false, msg: String((e && e.message) || e) }; }
    if (dead) return; A.busy = false; A.err = !(r && r.ok); A.msg = A.err ? (r && r.key ? w(r.key) : String((r && r.msg) || w('askFail')).slice(0, 200)) : w(r.queued ? 'askWait' : 'askOk', to);
    if (!A.err) ta.value = ''; askSize(); askWords(); put($('.sr'), A.msg); if (state === 'rail') ta.focus();
    clearTimeout(A.t); A.t = A.err ? 0 : setTimeout(safe(() => { A.msg = ''; askWords(); }), 6000);
  }
  // ---------- 形狀(樣稿 r16:上下圓角 28、左右中段往內彎 20)----------
  const R = 28, B = 20;
  function shapePath(W0, h, i) {
    const r = R - i, x = W0 - i, y = h - i;
    return `M${i + r},${i} H${x - r} Q${x},${i} ${x},${i + r} C${x - B},${h * 0.35} ${x - B},${h * 0.65} ${x},${y - r} Q${x},${y} ${x - r},${y} H${i + r} Q${i},${y} ${i},${y - r} C${i + B},${h * 0.65} ${i + B},${h * 0.35} ${i},${i + r} Q${i},${i} ${i + r},${i} Z`;
  }
  function inAt(y, h) {
    if (y <= R || y >= h - R) return 0; let lo = 0, hi = 1;
    for (let i = 0; i < 20; i++) { const t = (lo + hi) / 2, u = 1 - t; if (u * u * u * R + 3 * u * u * t * h * 0.35 + 3 * u * t * t * h * 0.65 + t * t * t * (h - R) < y) lo = t; else hi = t; }
    return 3 * B * lo * (1 - lo);
  }
  function shapeIt() {
    if (state !== 'rail') return; const r = $('.rail'), W0 = r.offsetWidth, h = r.offsetHeight; if (!W0 || !h) return; draws++;
    $('.shape').style.clipPath = `path('${shapePath(W0, h, 0)}')`; $('#rimp').setAttribute('d', shapePath(W0, h, 0.6)); $('#rimi').setAttribute('d', shapePath(W0, h, 2.2));
    $('#halop').setAttribute('d', shapePath(W0, h, 0)); $('#halop').setAttribute('transform', 'translate(30 30)');
    const open = r.classList.contains('open'), top = r.getBoundingClientRect().top;
    for (const e of r.querySelectorAll('.in > :not(.mid), .mid > *, .grp > *')) { const b = e.getBoundingClientRect(); e.style.setProperty('--ci', (open ? inAt(b.top - top + b.height / 2, h) : 0).toFixed(1) + 'px'); }
  }
  // 極光與呼吸:每秒 10 次;只在側欄開著、沒有 calm、分頁看得到、沒要求減少動態時跑,否則連計時器都沒有
  const lights = [[120, 255, 214], [150, 130, 255], [255, 150, 210], [120, 190, 255], [190, 255, 160]].map((c, i) => ({ c, p: i * 1.7, q: 9000 + i * 1900 }));
  const moving = () => !dead && state === 'rail' && !document.hidden && !host.classList.contains('calm') && !still();
  function light(now) {
    const cv = $('.aurora'), g = cv.getContext('2d'); if (g) { g.clearRect(0, 0, cv.width, cv.height); for (const b of lights) { const a = now / b.q * 2 * Math.PI + b.p, x = (0.5 + 0.5 * Math.sin(a)) * cv.width, y = (0.5 + 0.45 * Math.cos(a * 0.7 + b.p)) * cv.height, f = g.createRadialGradient(x, y, 0, x, y, cv.width * 0.6); f.addColorStop(0, `rgba(${b.c},${(0.3 + 0.16 * Math.sin(a * 1.3)).toFixed(3)})`); f.addColorStop(1, `rgba(${b.c},0)`); g.fillStyle = f; g.fillRect(0, 0, cv.width, cv.height); } }
    const k = (1 - Math.cos(now / 7500 * 2 * Math.PI)) / 2; $('.halo').style.opacity = (0.38 + 0.57 * k).toFixed(3); $('.rim').style.opacity = (0.7 + 0.3 * k).toFixed(3); draws++;
  }
  function beat() { clearTimeout(beatT); beatT = 0; if (moving()) beatT = setTimeout(safe(() => { light(performance.now()); beat(); }), 100); }

  // ---------- 狀態 ----------
  function go(s, byHand) {
    if (dead || !host || s === state) return false;
    if (state === 'full' && (!cssOk || H.held(!!byHand))) return false; // 樣式沒載到就不收主畫面;正在打字、對話框開著、配對中也不收
    const was = state; state = s; host.dataset.state = s; show(s !== 'full'); $('.orb').classList.toggle('show', s === 'orb');
    if (s !== 'rail') askFly(false);
    if (s !== 'full') { if (was === 'full' && H.draft) { $('.askbox textarea').value = H.draft(); A.msg = ''; } words(); paintData(); }
    H.onState(s);
    if (s === 'orb') { $('.set').classList.remove('on'); P.dock = home; placeOrb(); $('.orb').focus({ preventScroll: true }); }
    if (s === 'rail') { frame(); askSize(); shapeIt(); light(performance.now()); $('[data-k="full"]').focus({ preventScroll: true }); }
    seenAt = Date.now(); beat(); arm(); return true;
  }
  // 閒置:只記最後一次動作的時間,一支計時器睡到該看的那一刻(圓球時沒有計時器)
  // AI 還在跑的最後一刻(worked)跟人的最後一次動作一樣算「在用」
  const last = () => Math.max(seenAt, Number(H.worked && H.worked()) || 0);
  function arm() {
    clearTimeout(idleT); idleT = 0; if (dead || !ready || !P.idle || state === 'orb') return;
    idleT = setTimeout(safe(() => { if (Date.now() - last() < P.idle * 60000 - 50) return arm(); if (state === 'rail') { if ($('.askbox textarea').value.trim()) { seenAt = Date.now(); return arm(); } go('orb'); return undefined; } if (!go('orb')) { seenAt = Date.now() - P.idle * 60000 + 30000; arm(); } return undefined; }), Math.max(1000, last() + P.idle * 60000 - Date.now()));
  }
  function set(id, v) {
    if (!C[id] || !C[id].includes(v)) return;
    P[id] = v; if (id === 'dock') home = v; save(id, v);
    if (id === 'idle') { seenAt = Date.now(); arm(); } words(); shapeIt();
  }
  // aibd 給的設定;形狀不對的那一項不動(判斷在 aibd,這裡只擋會讓畫面壞掉的)
  function config(r) {
    if (!r || typeof r !== 'object' || !root) return;
    if (!ready) { ready = true; seenAt = Date.now(); } // 設定讀到才開始算閒置:選「不縮」的人不會先被縮
    for (const k of ['idle', 'slow', 'dock']) if (C[k].includes(r[k])) P[k] = r[k];
    for (const k of ['open', 'kids']) if (typeof r[k] === 'boolean') P[k] = r[k];
    if (Array.isArray(r.pins)) P.pins = r.pins.filter((k) => KINDS.includes(k));
    P.orb = Array.isArray(r.orb) && r.orb.length === 2 && r.orb.every((n) => n >= 0 && n <= 1000) ? r.orb : null;
    home = P.dock; zones(); words(); paintData(); shapeIt(); if (state === 'orb') placeOrb(); arm();
  }
  // 設定在中段最下面:打開時捲到它的第一行,不然只露出半排
  function setSee() { const m = $('.mid'); m.scrollTop += $('.set').getBoundingClientRect().top - m.getBoundingClientRect().top; }
  function act(kind, id) { if (go('full')) H.open(kind, id); }
  function click(e) {
    const t = e.target.closest('button'); if (!t) return; seenAt = Date.now(); if (Date.now() < ate) { ate = 0; return; }
    if (t.dataset.seat) return act('seat', t.dataset.seat);
    if (t.dataset.pin) { const k = t.dataset.pin; pinsTo(P.pins.includes(k) ? P.pins.filter((x) => x !== k) : P.pins.concat(k)); t.focus(); return; }
    if (t.dataset.cr) { H.crown(t.dataset.cr); return; } if (t.dataset.ph === 'pick') { $('[data-me="photo"] input').click(); return; } if (t.dataset.ph) { photoOut(); $('[data-ph="pick"]').focus(); return; }
    const g = t.closest('[data-set]');
    if (g) { const v = t.dataset.v; set(g.dataset.set, g.dataset.set === 'dock' ? v : Number(v)); return; }
    const k = t.dataset.k === 'me' ? (P.dock === 'top' || P.dock === 'bottom' ? 'set' : 'fold') : t.dataset.k; // 點頭像 = 展開 / 收起(橫放時沒得展開,開設定)
    if (k === 'full') go('full');
    else if (k === 'orb') go('orb');
    else if (k === 'fold') { P.open = !P.open; save('open', P.open); frame(); shapeIt(); }
    else if (k === 'set') { const s = $('.set'), was = P.open && P.dock !== 'top' && P.dock !== 'bottom' && s.classList.contains('on'); if (was) P.dock = home; else { if (home === 'top' || home === 'bottom') P.dock = 'left'; P.open = true; save('open', true); } s.classList.toggle('on', !was); words(); shapeIt(); if (!was) { setSee(); shapeIt(); } }
    else if (k === 'seats') { const flat = P.dock === 'top' || P.dock === 'bottom'; if (flat) return act('shared', ''); if (P.open) { P.kids = !P.kids; save('kids', P.kids); } else { P.open = P.kids = true; save('open', true); save('kids', true); } frame(); shapeIt(); } // 席:就地展開清單,點一席才回主畫面
    else if (k === 'ask') askOpen();
    else if (k === 'send') void askSend().catch(fail);
    else if (KINDS.includes(k) || TOOLS.includes(k) || k === 'news') act(k, '');
  }
  // 方向鍵在側欄的鈕之間走;Esc 縮回圓球
  function key(e) {
    if (e.isComposing || state !== 'rail') return; seenAt = Date.now();
    const ta = e.target && e.target.tagName === 'TEXTAREA';
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); if (!$('.askfly').hidden) { askFly(false); $('[data-k="ask"]').focus(); } else go('orb'); return; }
    if (ta) { e.stopPropagation(); askKey(e); return; }
    { const a = root.activeElement, k = a && a.dataset.k; if (e.altKey && KINDS.includes(k) && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) { e.preventDefault(); e.stopPropagation(); step(k, e.key === 'ArrowUp' ? -1 : 1); a.focus(); return; } }
    const d = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[e.key]; if (!d) return;
    const L = [...root.querySelectorAll('.rail button')].filter((b) => b.offsetWidth && !b.hidden), i = L.indexOf(root.activeElement); if (i < 0) return;
    e.preventDefault(); L[(i + d + L.length) % L.length].focus();
  }
  // 現在佔的那一塊(通知堆要避開)
  function box() { if (!root || state === 'full') return null; const b = $(state === 'orb' ? '.orb' : '.rail').getBoundingClientRect(); return { left: b.left, top: b.top, right: b.right, bottom: b.bottom }; }
  // ---------- 排序與換邊:項目拖到釘選區的哪裡就排在哪裡,拖出去就取消釘選;Alt+上下同一件事。抓上緣把手或空白處,拖到哪一邊就靠哪一邊 ----------
  function pinsTo(L) { P.pins = L; save('pins', L); zones(); words(); paintData(); shapeIt(); }
  function step(k, d) {
    const L = P.pins.slice(), i = L.indexOf(k);
    if (i < 0) { if (d < 0) pinsTo(L.concat(k)); return; } // 工作區往上 = 釘到最後一個
    L.splice(i, 1); if (i + d <= L.length) L.splice(Math.max(0, i + d), 0, k); pinsTo(L); // 最後一個再往下 = 取消釘選
  }
  const edgeOf = (x, y) => [['left', x], ['right', innerWidth - x], ['top', y], ['bottom', innerHeight - y]].sort((a, b) => a[1] - b[1])[0][0];
  let ate = 0; // 拖完那一下不算點
  function wireDrag() {
    const r = $('.rail'); let d = null;
    const stop = () => { if (!d) return; const e = d.g || r; e.classList.remove('moving'); e.style.translate = ''; r.classList.remove('sorting'); $('.snapbar').dataset.edge = ''; d = null; };
    r.addEventListener('pointerdown', safe((e) => {
      if (e.button !== 0 || d) return; const flat = P.dock === 'top' || P.dock === 'bottom', it = e.target.closest('.grp'), b = e.target.closest('button');
      const g = it && !flat && b && KINDS.includes(b.dataset.k) ? it : null; if (!g && e.target.closest('button,textarea,.ask,.set,.kids')) return;
      d = { x: e.clientX, y: e.clientY, g, on: false, id: e.pointerId, edge: '' };
    }));
    addEventListener('pointermove', safe((e) => {
      if (!d || e.pointerId !== d.id) return; if (e.buttons === 0) return stop(); const dx = e.clientX - d.x, dy = e.clientY - d.y; if (!d.on && Math.hypot(dx, dy) < 6) return;
      if (!d.on) { d.on = true; d.r = r.getBoundingClientRect(); (d.g || r).classList.add('moving'); if (d.g) r.classList.add('sorting'); askFly(false); }
      if (d.g) d.g.style.translate = `0 ${dy}px`; else { const q = d.r, cl = (v, a, b) => Math.max(Math.min(a, 0), Math.min(Math.max(b, 0), v)); r.style.translate = `${cl(dx, 8 - q.left, innerWidth - 8 - q.right)}px ${cl(dy, 8 - q.top, innerHeight - 8 - q.bottom)}px`; // 不拖出畫面
        d.edge = Math.hypot(dx, dy) > 60 ? edgeOf(e.clientX, e.clientY) : ''; $('.snapbar').dataset.edge = d.edge; }
    }));
    const end = (drop) => safe((e) => {
      if (!d || e.pointerId !== d.id) return; const m = d; if (!m.on) { d = null; return; } ate = Date.now() + 350;
      if (!drop) return stop(); if (!m.g) { stop(); if (m.edge && m.edge !== home) set('dock', m.edge); return undefined; }
      const k = m.g.dataset.g, y = e.clientY, mid = (q) => { const b = q.getBoundingClientRect(); return b.top + b.height / 2; }, L = P.pins.filter((x) => x !== k), into = y < $('[data-sec="work"]').getBoundingClientRect().top;
      const at = L.filter((x) => mid($(`[data-g="${x}"]`)) < y).length; stop(); if (into) L.splice(at, 0, k); if (L.join() !== P.pins.join()) pinsTo(L); return undefined;
    });
    addEventListener('pointerup', end(true)); addEventListener('pointercancel', end(false));
  }
  function newsBuild() { const b = mk('button', 'news', [mk('span')]); b.dataset.k = 'news'; b.hidden = true; return b; }
  // ---------- 圓球:可拖;放開記比例位置(換螢幕大小仍在畫面裡)----------
  function placeOrb(x, y) {
    const vw = innerWidth, vh = innerHeight, at = x === undefined ? (P.orb ? { x: P.orb[0] / 1000 * vw, y: P.orb[1] / 1000 * vh } : { x: P.dock === 'right' ? vw - 44 : P.dock === 'left' ? 44 : vw / 2, y: P.dock === 'top' ? 44 : P.dock === 'bottom' ? vh - 44 : vh / 2 }) : { x, y };
    const cx = Math.max(28, Math.min(vw - 28, at.x)), cy = Math.max(28, Math.min(vh - 28, at.y)); $('.orb').style.transform = `translate3d(${(cx - 20).toFixed(1)}px,${(cy - 20).toFixed(1)}px,0)`; return [Math.round(cx / vw * 1000), Math.round(cy / vh * 1000)];
  }
  function wireOrb() {
    const o = $('.orb'); let d = null;
    o.addEventListener('pointerdown', safe((e) => { delete o.dataset.moved; if (e.button === 0) { d = { x: e.clientX, y: e.clientY, on: false, at: null }; o.setPointerCapture(e.pointerId); } }));
    o.addEventListener('pointermove', safe((e) => { if (!d) return; if (!d.on && Math.hypot(e.clientX - d.x, e.clientY - d.y) < 5) return; d.on = true; d.at = placeOrb(e.clientX, e.clientY); }));
    const end = safe(() => { if (d && d.on && d.at) { P.orb = d.at; save('orb', P.orb); o.dataset.moved = '1'; } d = null; });
    o.addEventListener('pointerup', end); o.addEventListener('pointercancel', end);
    // 滑鼠停在圓球上 3 秒就展開(樣稿 r10 的預設);只有停著的時候才有這支計時器。
    // 要在球上真的動過才算:人離開時球剛好出現在滑鼠底下,不會自己展開;剛按過或拖過的,離開再回來才算
    let hv = 0, hp = null; const off = () => { clearTimeout(hv); hv = 0; hp = null; };
    o.addEventListener('pointerenter', safe((e) => { off(); if (e.pointerType === 'mouse' && !e.buttons) hp = [e.clientX, e.clientY]; }));
    o.addEventListener('pointermove', safe((e) => { if (hv || !hp || e.buttons || (e.clientX === hp[0] && e.clientY === hp[1])) return; hv = setTimeout(safe(() => { hv = 0; if (state === 'orb' && !d) go('rail'); }), 3000); }));
    for (const t of ['pointerleave', 'pointerdown']) o.addEventListener(t, off);
    o.addEventListener('click', safe((e) => { off(); e.stopPropagation(); if (o.dataset.moved && e.detail) { delete o.dataset.moved; return; } go('rail'); }));
  }
  function init(h) {
    if (H || dead) return; H = h; build();
    for (const t of ['pointerdown', 'pointermove', 'keydown', 'wheel', 'touchstart', 'focus']) addEventListener(t, () => { seenAt = Date.now(); }, { passive: true, capture: true });
    // 收著時把檔案拖進來:擋掉瀏覽器自己打開那個檔(整頁會不見),說一聲要回全畫面放
    for (const t of ['dragover', 'drop']) addEventListener(t, safe((e) => { if (state === 'full' || !e.dataTransfer || ![...(e.dataTransfer.types || [])].includes('Files')) return; e.preventDefault(); e.stopPropagation(); e.dataTransfer.dropEffect = 'none'; if (t === 'drop') note(w('askFile')); }), { capture: true });
    document.addEventListener('visibilitychange', safe(beat)); arm();
  }
  window.aibRail = { init: safe(init), feed: safe(feed), config: safe(config), note: safe(note), box: safe(box), go: safe(go), set: safe(set), ask: safe(() => { if ($('.askfly').hidden) askOpen(); else $('.askbox textarea').focus(); }), get: () => ({ idle: P.idle, slow: P.slow }), word: w, mins: C.idle, slows: C.slow, state: () => state, dead: () => dead, slowMs: () => (state === 'full' ? 0 : P.slow * 60000), draws: () => draws, words: W, path: shapePath };
})();
