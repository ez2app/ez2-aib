// r47 暫時提權的頁面(b58db 12-19;做法 DESIGN-r47-talk-perm-page-b58db-1219-r3 二,兩審過;接口 API-talk-open-perm-raise-18992-1219-r3 二)
// 對話頁(chat.html,ws.js 在)用。一份資料畫在三個地方:那一席最後一句話正下方的卡、「待決」分頁同一張、那一席對話頂端一行
//   讀 perm_raise_list:開頁一次、事件 seat.perm.raise、串流斷線接回來、自己按完,各重讀一次。不輪詢
//   aibd 沒有 perm_raise_list(舊版)⇒ 什麼都不畫
// 放權限的卡:沒有哪一顆看起來像「照建議」、不放號碼(打數字按不到)、不搶焦點(Enter 按不到)
// AI 寫的理由是別人的字:照字印、不翻、不做連結,太長收起來但看得到還有
(function () {
  'use strict';
  const LIST = 'perm_raise_list', ANSWER = 'perm_raise_answer', REFUSE = 'perm_raise_refuse', BACK = 'perm_raise_back';
  const LANGS = ['zh-TW', 'en', 'ja', 'ko'];
  // 每句四種語言,順序照 LANGS
  const W = {
    safe: ['討論(討論研究)', 'Discuss (read and talk)', '相談(相談・調査)', '상의(상의·조사)'], work: ['開發(沙盒開發)', 'Develop (sandbox)', '開発(サンドボックス)', '개발(샌드박스)'], dgrs: ['全開(完全權限)', 'Full access', 'すべて許可(完全な権限)', '전체 허용(전체 권한)'], host: ['管理(管理主機)', 'Manage (hosts)', '管理(ホスト)', '관리(호스트)'], site: ['管理(管理網站)', 'Manage (sites)', '管理(サイト)', '관리(사이트)'],
    sSafe: ['討論', 'Discuss', '相談', '상의'], sWork: ['開發', 'Develop', '開発', '개발'], sDgrs: ['全開', 'Full access', 'すべて許可', '전체 허용'], sHost: ['管理', 'Manage', '管理', '관리'],
    ask: ['{w}:「{a}」想暫時變成「{b}」', '{w}: “{a}” asks to become “{b}” for a while', '{w}:「{a}」から一時的に「{b}」になりたいと言っています', '{w}: “{a}”에서 잠시 “{b}”로 바꾸고 싶어 합니다'],
    why: ['它寫的理由:', 'Its own reason: ', '本人が書いた理由:', '직접 쓴 이유: '], noWhy: ['它沒有寫理由。', 'It gave no reason.', '理由は書かれていません。', '이유를 쓰지 않았습니다.'],
    more: ['看完整的理由', 'Show the whole reason', '理由をすべて見る', '이유 전체 보기'], less: ['收起來', 'Show less', '折りたたむ', '접기'],
    toWork: ['它可以改自己資料夾裡的檔、在裡面跑指令和測試;看不到你其他專案的資料夾。', 'It can change files in its own folder and run commands and tests there; it cannot see your other project folders.', '自分のフォルダのファイルを変更し、その中でコマンドやテストを実行できます。ほかのプロジェクトのフォルダは見えません。', '자기 폴더의 파일을 바꾸고 그 안에서 명령과 테스트를 실행할 수 있습니다. 다른 프로젝트 폴더는 보이지 않습니다.'],
    toDgrs1: ['這段時間它能做你能做的任何事,收回後做過的事還在。', 'During this time it can do anything you can do, and what it did stays after you take it back.', 'この間、あなたにできることは何でもできます。戻した後も、行ったことは残ります。', '이 시간 동안 당신이 할 수 있는 모든 일을 할 수 있고, 되돌린 뒤에도 한 일은 남습니다.'],
    toDgrs2: ['這段時間它也能寫信給別的全開席。', 'During this time it can also write to other full-access seats.', 'この間、ほかの「すべて許可」の席にも書けます。', '이 시간 동안 다른 전체 허용 자리에도 편지를 쓸 수 있습니다.'],
    let0: ['過去 7 天沒有收過別席的信。', 'No messages from other seats in the past 7 days.', '過去 7 日間、ほかの席からの手紙はありません。', '지난 7일 동안 다른 자리의 편지가 없었습니다.'],
    letN: ['過去 7 天它收過別席 {n} 封信:{w}', 'In the past 7 days it got {n} messages from other seats: {w}', '過去 7 日間にほかの席から {n} 通:{w}', '지난 7일 동안 다른 자리에서 {n}통: {w}'],
    etc: ['{w} 等 {n} 位', '{w} and others ({n} in all)', '{w} など {n} 名', '{w} 등 {n}명'], sep: ['、', ', ', '、', ', '],
    h30: ['30 分鐘', '30 minutes', '30 分', '30분'], h1: ['1 小時', '1 hour', '1 時間', '1시간'], today: ['今天', 'Today', '今日', '오늘'], no: ['不用', 'No', '不要', '아니요'],
    always: ['永久', 'Permanent', 'ずっと', '영구'], alwaysS: ['一直開著,不會自動降回', 'Stays on; it does not go back by itself', 'ずっとオンのまま。自動では戻りません', '계속 켜져 있고 저절로 돌아가지 않습니다'],
    how: ['選了要做一次本人確認。它做完手上這一步才換,最晚等 60 分鐘;這段時間別席的信會先留著。選「今天」可能留到半夜。', 'Choosing one asks you to confirm it is you. It changes after the step it is on, 60 minutes at the latest; messages from other seats wait until it goes back. With “Today” they may wait until midnight.', '選ぶと本人確認が 1 回あります。今の作業が終わってから切り替わり、最長 60 分待ちます。その間、ほかの席からの手紙は保留されます。「今日」は夜中まで保留になることがあります。', '고르면 본인 확인을 한 번 합니다. 지금 하던 단계가 끝나야 바뀌며 길어도 60분입니다. 그동안 다른 자리의 편지는 보관됩니다. “오늘”은 자정까지 갈 수 있습니다.'],
    noWin: ['要先打開本人確認,才能同意。', 'Turn on owner confirmation first to allow this.', '許可するには、先に本人確認をオンにしてください。', '허락하려면 먼저 본인 확인을 켜세요.'],
    wait: ['等你確認…', 'Waiting for you to confirm…', '確認を待っています…', '확인을 기다리는 중…'], send: ['送出中…', 'Sending…', '送信中…', '보내는 중…'],
    okd: ['已同意,等它做完手上這步。', 'Allowed; waiting for it to finish the step it is on.', '許可しました。今の作業が終わるのを待っています。', '허락했습니다. 지금 하던 단계가 끝나기를 기다립니다.'],
    notYou: ['沒有確認,權限沒有變。', 'Not confirmed; nothing changed.', '確認されなかったため、権限は変わっていません。', '확인하지 않아 권한이 바뀌지 않았습니다.'],
    unsure: ['不確定有沒有成,正在重讀。先不要再按。', 'Not sure it went through; reading again. Don’t press again yet.', '届いたか分かりません。読み直しています。まだ押さないでください。', '됐는지 확실하지 않아 다시 읽는 중입니다. 아직 다시 누르지 마세요.'],
    notDone: ['沒有成。要的話再按一次。', 'It did not go through. Press again if you want it.', 'できていませんでした。必要ならもう一度押してください。', '되지 않았습니다. 원하면 다시 누르세요.'],
    unread: ['讀不到 AIB,不確定有沒有成。', 'Can’t read AIB, so it is not clear whether it went through.', 'AIB を読み取れず、できたか分かりません。', 'AIB를 읽지 못해 됐는지 알 수 없습니다.'],
    sWait: ['已同意「{b}」,等它做完手上這步 · 最晚 {t}', '“{b}” allowed; after the step it is on · {t} at the latest', '「{b}」を許可済み。今の作業が終わるのを待っています · 遅くとも {t}', '“{b}” 허락됨, 지금 하던 단계가 끝나기를 기다림 · 늦어도 {t}'],
    drop: ['不要了', 'Never mind', 'やめる', '취소'], sOn: ['{b} · 到 {t}', '{b} · until {t}', '{b} · {t} まで', '{b} · {t}까지'], sKept: ['{b} · 永久', '{b} · permanent', '{b} · ずっと', '{b} · 영구'],
    back: ['現在收回', 'Take it back now', '今すぐ戻す', '지금 되돌리기'], backEnd: ['做完這步再收', 'After this step', 'この作業の後で戻す', '이 단계가 끝나면'], backNow: ['馬上停', 'Stop at once', 'すぐ止める', '바로 멈추기'],
    sBack: ['{b} · 做完這步就收回,最晚 {t}', '{b} · goes back after this step, {t} at the latest', '{b} · この作業の後で戻します。遅くとも {t}', '{b} · 이 단계가 끝나면 되돌림, 늦어도 {t}'], backHard: ['現在就收', 'Take it back at once', '今すぐ戻す', '지금 바로 되돌리기'],
    keep: ['改成永久', 'Make it permanent', 'ずっとにする', '영구로 바꾸기'],
    un: ['沒有確認它停掉', 'Not confirmed that it stopped', '止まったことを確認できていません', '멈췄는지 확인되지 않았습니다'],
    unP: ['{w}:權限要收回,但程式 {p} 還沒確認停掉。AIB 每 30 秒會再停一次;你也可以自己關掉它。', '{w}: access is being taken back, but program {p} is not confirmed stopped. AIB tries again every 30 seconds; you can also close it yourself.', '{w}:権限を戻す途中ですが、プログラム {p} の停止を確認できていません。AIB は 30 秒ごとに止め直します。自分で閉じることもできます。', '{w}: 권한을 되돌리는 중이지만 프로그램 {p}이(가) 멈췄는지 확인되지 않았습니다. AIB가 30초마다 다시 멈춥니다. 직접 닫아도 됩니다.'],
    unN: ['{w}:權限還寫不回去,這一位先擋著不開。AIB 每 30 秒會再試一次。', '{w}: access could not be written back yet, so this one stays closed. AIB tries again every 30 seconds.', '{w}:権限をまだ書き戻せないため、この席は開かないままです。AIB は 30 秒ごとに試し直します。', '{w}: 권한을 아직 되돌려 쓰지 못해 이 자리는 열리지 않습니다. AIB가 30초마다 다시 시도합니다.'],
    ns: ['時間到,權限已降回;它沒有重開成功。', 'Time is up and access is back to before, but it did not start again.', '時間になり権限は戻りましたが、再起動できませんでした。', '시간이 되어 권한은 돌아갔지만 다시 열리지 않았습니다.'],
    has: ['它的資料夾裡有 {f},先移走再按重開。', 'Its folder has {f}; move that away, then start it again.', 'フォルダに {f} があります。先に移してから再起動してください。', '폴더에 {f}이(가) 있습니다. 먼저 옮긴 뒤 다시 여세요.'], again: ['再啟動', 'Start again', '再起動', '다시 시작'],
    late: ['最近沒成的 {n} 件', '{n} that did not go through lately', '最近できなかったもの {n} 件', '최근 되지 않은 {n}건'],
    carry: ['這一頁的配對是換版前延續的。重新確認一次,才看得到有沒有 AI 想暫時提高權限、有沒有哪一席正開著。', 'This page’s pairing was carried over from before the update. Confirm once more to see whether an AI asks for more access and whether any seat has it on now.', 'このページのペアリングは更新前から引き継いだものです。もう一度確認すると、権限を上げたい AI がいるか、今オンの席があるかを見られます。', '이 페이지의 페어링은 업데이트 전에서 이어진 것입니다. 한 번 더 확인하면 권한을 올리려는 AI가 있는지, 지금 켜져 있는 자리가 있는지 볼 수 있습니다.'], carryGo: ['重新確認', 'Confirm again', 'もう一度確認', '다시 확인'],
    blind: ['讀不到暫時提權的清單,不知道有沒有席還開著。', 'Can’t read the list of raised access, so it is not known whether any seat still has it on.', '一時的な権限の一覧を読めず、まだオンの席があるか分かりません。', '임시 권한 목록을 읽지 못해 아직 켜진 자리가 있는지 알 수 없습니다.'],
    blind1: ['讀不到,不知道這一席的權限是不是還開著。', 'Can’t read it, so it is not known whether this seat’s access is still raised.', '読み取れず、この席の権限がまだ上がったままか分かりません。', '읽지 못해 이 자리의 권한이 아직 올라가 있는지 알 수 없습니다.'],
    fail: ['沒做成:', 'Not done: ', 'できませんでした:', '하지 못했습니다: '], gone: ['這一筆已經不在了。', 'This one is no longer there.', 'この件はもうありません。', '이 건은 이제 없습니다.'], odd: ['AIB 的回答不對,沒有送出。', 'AIB’s answer did not look right; not sent.', 'AIB の返事が正しくないため、送っていません。', 'AIB의 응답이 올바르지 않아 보내지 않았습니다.'], offline: ['連不上 AIB', 'can’t reach AIB', 'AIB につながりません', 'AIB에 연결할 수 없음'],
    e_already_full: ['它現在已經是全開。', 'It already has full access.', 'すでに「すべて許可」です。', '이미 전체 허용입니다.'], e_raise_open: ['已經有一筆在等。', 'One is already waiting.', 'すでに 1 件待っています。', '이미 기다리는 건이 있습니다.'], e_not_a_raise: ['這不是提高權限。', 'This would not raise its access.', 'これは権限を上げるものではありません。', '권한을 올리는 것이 아닙니다.'],
    e_brand_loses_talk: ['這一家 AI 換權限會忘記前面的對話,這一版先不給。', 'This brand of AI forgets the earlier conversation when its access changes, so this version does not allow it.', 'この AI は権限を変えると前の会話を忘れるため、この版では使えません。', '이 AI는 권한을 바꾸면 앞의 대화를 잊어버려서 이 버전에서는 허용하지 않습니다.'],
    e_manage_not_yet: ['網站和主機這一版還不能暫時提高。', 'Sites and hosts can’t be raised for a while in this version.', 'サイトとホストは、この版ではまだ一時的に上げられません。', '사이트와 호스트는 이 버전에서 아직 잠시 올릴 수 없습니다.'], e_dgrs_needs_switch: ['這台沒有開放全開。', 'Full access is not switched on for this computer.', 'このパソコンでは「すべて許可」がオフです。', '이 컴퓨터에서는 전체 허용이 꺼져 있습니다.'],
    e_today_too_late: ['今天剩不到 10 分鐘,請選別的時間。', 'Less than 10 minutes of today are left; choose another length.', '今日は残り 10 分もありません。ほかの時間を選んでください。', '오늘이 10분도 남지 않았습니다. 다른 시간을 고르세요.'], e_today_unknown: ['這台讀不到本地時間,不知道今天幾點結束,請選別的時間。', 'This computer’s local time can’t be read, so when today ends is not known; choose another length.', 'このパソコンの現地時刻を読めず、今日の終わりが分かりません。ほかの時間を選んでください。', '이 컴퓨터의 현지 시각을 읽지 못해 오늘이 언제 끝나는지 모릅니다. 다른 시간을 고르세요.'],
    e_pair_touch_cooling: ['剛才按了不同意,等半分鐘再按。', 'It was just declined; wait half a minute and press again.', 'さきほど拒否されました。30 秒ほど待ってから押してください。', '방금 거절했습니다. 30초쯤 뒤에 다시 누르세요.'], e_pair_touch_busy: ['已經有一個確認視窗開著,先回那一個。', 'A confirmation window is already open; answer that one first.', '確認ウィンドウがすでに開いています。先にそちらに答えてください。', '확인 창이 이미 열려 있습니다. 먼저 그 창에 답하세요.'],
    e_pair_touch_limited: ['剛才確認太多次,晚點再按。', 'Too many confirmations just now; try again later.', '確認が多すぎます。しばらくしてから押してください。', '방금 확인이 너무 많았습니다. 나중에 다시 누르세요.'],
    e_work_cwd_outside_root: ['它的工作資料夾不是 AIB 建的,開發的席不能用;要開發請另開一席。', 'Its work folder was not made by AIB, so a development AI can’t use it; open another one for development.', '作業フォルダが AIB の作ったものではないため、開発の席では使えません。開発するには別の席を開いてください。', '작업 폴더를 AIB가 만든 것이 아니어서 개발 자리에서는 쓸 수 없습니다. 개발하려면 다른 자리를 여세요.'],
    e_codex_work_own_folder: ['它不在自己的資料夾,Codex 的開發席只能用自己的資料夾;要開發請另開一席。', 'It is not in its own folder, and a Codex development AI can only use its own; open another one for development.', '自分専用のフォルダにいません。Codex の開発の席は専用フォルダしか使えません。開発するには別の席を開いてください。', '자기 폴더에 있지 않습니다. Codex 개발 자리는 자기 폴더만 쓸 수 있습니다. 개발하려면 다른 자리를 여세요.'],
    e_work_cwd_gone: ['它的資料夾現在不在,開不起來;請先把資料夾放回來。', 'Its folder is not there now, so it cannot start; put the folder back first.', 'フォルダが今は見つからないため、起動できません。先にフォルダを元に戻してください。', '폴더가 지금 없어서 시작할 수 없습니다. 먼저 폴더를 되돌려 놓으세요.'],
    e_seat_not_read: ['剛才讀不到它的紀錄,什麼都沒改;等一下再試一次。', 'Its record could not be read just now, so nothing was changed; try again in a moment.', '今この席の記録を読めなかったため、何も変更していません。少し待ってからもう一度試してください。', '방금 이 자리의 기록을 읽지 못해 아무것도 바꾸지 않았습니다. 잠시 뒤 다시 시도하세요.'],
    e_work_cwd_unread: ['這次讀不到它的工作資料夾在哪裡,不知道能不能用來開發;等一下再試一次。', 'Its work folder could not be read this time, so it is not known whether it can be used for development; try again in a moment.', '今回は作業フォルダの場所を読めず、開発に使えるか分かりません。少し待ってからもう一度試してください。', '이번에는 작업 폴더가 어디인지 읽지 못해 개발에 쓸 수 있는지 알 수 없습니다. 잠시 뒤 다시 시도하세요.'],
    e_period_bad: ['確認太久了,請再選一次。', 'The confirmation took too long; choose again.', '確認に時間がかかりすぎました。もう一度選んでください。', '확인이 너무 오래 걸렸습니다. 다시 골라 주세요.'], e_seat_not_found: ['找不到這一位。', 'This one can’t be found.', 'この相手が見つかりません。', '이 자리를 찾을 수 없습니다.'],
    l_not_answered: ['12 小時沒有人回', 'nobody answered for 12 hours', '12 時間返事がありませんでした', '12시간 동안 답이 없었습니다'], l_waited_too_long: ['等太久,沒有換成', 'waited too long; not changed', '待ち時間が長すぎ、切り替わりませんでした', '너무 오래 기다려 바뀌지 않았습니다'], l_perm_changed: ['它的權限中間改過,沒有換成', 'its access changed in between; not changed', '途中で権限が変わり、切り替わりませんでした', '중간에 권한이 바뀌어 적용되지 않았습니다'],
    l_seat_changed: ['這一位中間換過,沒有換成', 'this one changed in between; not changed', '途中でこの席が変わり、切り替わりませんでした', '중간에 이 자리가 바뀌어 적용되지 않았습니다'], l_seat_archived: ['這一位已經封存', 'this one was archived', 'この席は保管されました', '이 자리는 보관되었습니다'], l_stop_unconfirmed: ['沒有確認舊的停掉,沒有換成', 'the old one was not confirmed stopped; not changed', '前の停止を確認できず、切り替わりませんでした', '이전 것이 멈췄는지 확인되지 않아 바뀌지 않았습니다'],
    l_start_failed: ['沒有開起來', 'it did not start', '起動できませんでした', '열리지 않았습니다'], l_not_written: ['AIB 存不進去,沒有換成', 'AIB could not save it; not changed', 'AIB が保存できず、切り替わりませんでした', 'AIB가 저장하지 못해 바뀌지 않았습니다'], l_interrupted: ['AIB 中途被關掉', 'AIB was closed in the middle', '途中で AIB が閉じられました', '도중에 AIB가 닫혔습니다'], l_aibd_stopped: ['AIB 中途關掉', 'AIB stopped in the middle', '途中で AIB が停止しました', '도중에 AIB가 멈췄습니다'],
    l_stopped_later: ['後來確認停掉了,權限已收回', 'confirmed stopped later; access taken back', '後で停止を確認し、権限を戻しました', '나중에 멈춘 것을 확인하고 권한을 되돌렸습니다'], l_none: ['沒有換成', 'not changed', '切り替わりませんでした', '바뀌지 않았습니다'], l_took: ['已收回,沒有再接著', 'taken back; it did not go on', '戻しました。続きは行っていません', '되돌렸고, 이어서 하지 않았습니다'],
  };
  const own = (o, k) => Object.prototype.hasOwnProperty.call(o, k);
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  // 控制字(換行除外)、零寬、雙向控制字拿掉:理由、席名、檔名都是別人寫得到的字
  const plain = (t) => String(t == null ? '' : t).replace(/[\u0000-\u0009\u000B-\u001F\u007F\u061C\u200B-\u200F\u202A-\u202E\u2060-\u2069\uFEFF]/g, '');
  const p2 = (n) => String(n).padStart(2, '0');
  function when(sec, li, now) {
    const d = new Date(sec * 1000), hm = p2(d.getHours()) + ':' + p2(d.getMinutes());
    if (!Number.isFinite(sec) || sec <= 0) return '?';
    if (d.toDateString() === new Date(now).toDateString()) return hm;
    return ['{m} 月 {d} 日 ', '{m}/{d} ', '{m}月{d}日 ', '{m}월 {d}일 '][li].replace('{m}', d.getMonth() + 1).replace('{d}', d.getDate()) + hm;
  }
  // 設:li = 第幾種語言;now;name(席)、code(席的五碼 → 名字);busy(席)、run(席)。st = 這一頁按過的東西。都給進來 ⇒ 下面只是畫
  const tr = (C, k, v) => { const s = W[k][C.li]; return v ? s.replace(/\{(\w)\}/g, (m, x) => (own(v, x) ? String(v[x]) : m)) : s; };
  const mode = (C, m, short) => { const k = short ? { safe: 'sSafe', work: 'sWork', dgrs: 'sDgrs', host: 'sHost', site: 'sHost' } : { safe: 'safe', work: 'work', dgrs: 'dgrs', host: 'host', site: 'site' }; return own(k, m) ? tr(C, k[m]) : plain(m).slice(0, 40); };
  const btn = (id, seat, k, t, off, cls) => `<button type="button" class="${cls || 'chip'}" data-lift="${k}" data-lid="${esc(id)}" data-lseat="${esc(seat)}"${off ? ' disabled' : ''}>${esc(t)}</button>`;
  const LONG = 160;
  function whyHtml(C, r) {
    const w = plain(r.why).trim(), open = !!C.st.open[r.raise_id]; if (!w) return `<div class="dw">${esc(tr(C, 'noWhy'))}</div>`;
    const long = w.length > LONG || w.split('\n').length > 4, cut = w.split('\n').slice(0, 4).join('\n').slice(0, LONG).replace(/[\uD800-\uDBFF]$/, '');
    return `<div class="dw">${esc(tr(C, 'why'))}<span class="lfw">${esc(long && !open ? cut + '…' : w)}</span>${long ? ' ' + btn(r.raise_id, r.seat_id, 'more', tr(C, open ? 'less' : 'more'), false, 'lfm') : ''}</div>`;
  }
  function letHtml(C, r) {
    const l = r.letters; if (!l || !Number.isInteger(l.n) || l.n < 0) return '';
    if (!l.n) return `<div class="dw">${esc(tr(C, 'let0'))}</div>`;
    const F = (Array.isArray(l.from) ? l.from : []).map((c) => plain(C.code(String(c))).replace(/\n/g, ' ')), w = F.slice(0, 3).join(tr(C, 'sep'));
    return `<div class="dw">${esc(tr(C, 'letN', { n: l.n, w: F.length > 3 ? tr(C, 'etc', { w, n: F.length }) : w }))}</div>`;
  }
  const HOLD = [['30m', 'h30'], ['1h', 'h1'], ['today', 'today']];
  function askCard(C, r) {
    const id = r.raise_id, P = C.st.act[id] || {}, off = !!P.lock, can = r.to === 'work' || r.to === 'dgrs', noGo = off || !C.offered || !can, day = C.st.day[id];
    return `<div class="dcd lft" data-no-t role="group"><div class="dq">${esc(tr(C, 'ask', { w: plain(C.name(r.seat_id)), a: mode(C, r.from), b: mode(C, r.to) }))}</div>${whyHtml(C, r)}`
      + (r.to === 'dgrs' ? `<div class="lfl">${esc(tr(C, 'toDgrs1'))}<br>${esc(tr(C, 'toDgrs2'))}</div>` : r.to === 'work' ? `<div class="lfl">${esc(tr(C, 'toWork'))}</div>` : '') + letHtml(C, r)
      + `<div class="dopt">${HOLD.map(([h, t]) => btn(id, r.seat_id, h, tr(C, t), noGo || (h === 'today' && !!day))).join('')}${btn(id, r.seat_id, 'no', tr(C, 'no'), off)}</div>`
      + `<div class="dopt lfk">${btn(id, r.seat_id, 'always', tr(C, 'always'), noGo)}<span>${esc(tr(C, 'alwaysS'))}</span></div>`
      + (day ? `<div class="askst">${esc(tr(C, day))}</div>` : '') + `<div class="dw">${esc(tr(C, !can ? 'e_manage_not_yet' : C.offered ? 'how' : 'noWin'))}</div>${said(C, id)}</div>`;
  }
  const said = (C, id) => { const P = C.st.act[id]; return P && P.k ? `<div class="askst${P.bad ? ' unsure' : ''}" role="${P.bad ? 'alert' : 'status'}">${esc(P.pre ? tr(C, 'fail') + P.pre : tr(C, P.k))}</div>` : ''; };
  const stopHtml = (C, r) => { const L = (Array.isArray(r.left) ? r.left : r.left == null ? [] : [r.left]).map((x) => plain(x).slice(0, 40)).filter(Boolean); return `<div class="dcd lft lfred" data-no-t role="alert"><div class="dq">${esc(tr(C, 'un'))}</div><div class="lfl">${esc(tr(C, L.length ? 'unP' : 'unN', { w: plain(C.name(r.seat_id)), p: L.join(', ') }))}</div></div>`; };
  const nsSay = (C, r) => tr(C, 'ns') + (r.folder_has ? (C.li === 0 || C.li === 2 ? '' : ' ') + tr(C, 'has', { f: plain(r.folder_has).replace(/\n/g, ' ').slice(0, 80) }) : '');
  const nsBtn = (C, r) => `<button type="button" class="k g" data-restart="${esc(r.seat_id)}">${esc(tr(C, 'again'))}</button>`;
  function lateSay(C, r) {
    const k = r.over_why === 'row_bad' ? (r.took_at ? 'l_took' : 'l_none') : r.over_why === 'seat_unread' ? 'l_none' : 'l_' + r.over_why;
    return own(W, k) ? tr(C, k) + (r.over_why === 'start_failed' && r.folder_has ? tr(C, 'sep') + tr(C, 'has', { f: plain(r.folder_has).replace(/\n/g, ' ').slice(0, 80) }) : '') : plain(r.over_why).slice(0, 60);
  }
  const KNOWN = ['asked', 'waiting', 'on', 'parked', 'unstopped'];
  const arr = (x) => (Array.isArray(x) ? x.filter((r) => r && typeof r === 'object' && typeof r.seat_id === 'string' && typeof r.raise_id === 'string') : []);
  // 沒重開成功的:那一席又在跑、或後來又有新的一筆 ⇒ 不再說
  // 這一頁看過它在那之後又開起來一次 ⇒ 記住那一筆,後來人自己停掉也不再說。只認那之後才開始的那一段(舊的那一段可能還沒從清單拿掉)
  const cameBack = (C, r) => { const B = C.st.back; if (!B[r.raise_id] && C.run(r.seat_id) && Number(C.since(r.seat_id)) > Number(r.over_at) * 1000) B[r.raise_id] = true; return !!B[r.raise_id]; };
  const notStarted = (C, D) => D.lately.filter((r, i, L) => r.over_why === 'not_started' && !cameBack(C, r) && !C.run(r.seat_id) && !D.raises.some((x) => x.seat_id === r.seat_id && x.state !== 'asked') && !L.some((x) => x.seat_id === r.seat_id && Number(x.over_at) > Number(r.over_at)));
  /** 「待決」的卡:first 排在一般題目上面;last = 最近沒成的那一行,放最下面、不算件數 */
  function cards(C, D) {
    const R = D.raises, first = [], one = (r, h) => first.push({ k: 'lift', id: 'raise:' + r.raise_id, seat: r.seat_id, since: r.asked_at, h });
    if (D.carried) first.push({ k: 'lift', seat: '', h: `<div class="dcd lft" data-no-t><div class="lfl">${esc(tr(C, 'carry'))}</div><div class="dopt">${btn('carry', '', 'carry', tr(C, 'carryGo'), !!(C.st.act.carry || {}).lock)}</div>${said(C, 'carry')}</div>` });
    if (D.unread) first.push({ k: 'lift', seat: '', h: `<div class="dcd lft" data-no-t role="status"><div class="lfl">${esc(tr(C, 'blind'))}</div></div>` });
    for (const r of R) if (r.state === 'unstopped') one(r, stopHtml(C, r));
    for (const r of R) if (r.state === 'asked') one(r, askCard(C, r));
    for (const r of notStarted(C, D)) one(r, `<div class="dcd lft" data-no-t><div class="dq">${esc(plain(C.name(r.seat_id)))}</div><div class="lfl">${esc(nsSay(C, r))}</div><div class="dopt">${nsBtn(C, r)}</div></div>`);
    for (const r of R) if (!KNOWN.includes(r.state)) one(r, `<div class="dcd lft" data-no-t><div class="dq">${esc(plain(C.name(r.seat_id)))}</div><div class="lfl">${esc(plain(r.state).slice(0, 60))}</div></div>`); // 不認得的:只寫原字,沒有鈕
    const L = D.lately.filter((r) => r.over_why !== 'not_started'), open = !!C.st.late;
    const last = L.length ? [{ k: 'liftlast', quiet: true, seat: '', h: `<div class="lfz" data-no-t><button type="button" class="lfm" data-lift="late" aria-expanded="${open}">${esc(tr(C, 'late', { n: L.length }))}</button>${open ? `<ul>${L.map((r) => `<li>${esc(plain(C.name(r.seat_id)))} — ${esc(lateSay(C, r))}</li>`).join('')}</ul>` : ''}</div>` }] : [];
    return { first, last };
  }
  /** 那一席最後一句話下面的卡(asked 才有) */
  const row = (C, D, seat) => { const r = D.raises.find((x) => x.seat_id === seat && x.state === 'asked'); return r ? askCard(C, r) : ''; };
  /** 那一席對話頂端的一行 */
  function top(C, D, seat) {
    const r = D.raises.find((x) => x.seat_id === seat && ['waiting', 'on', 'unstopped'].includes(x.state)), kp = !r && D.kept.find((x) => x.seat_id === seat), id = 'b:' + seat;
    const line0 = (D.blind || []).includes(seat) ? `<div class="lftop lfred" data-no-t role="status"><b>${esc(tr(C, 'blind1'))}</b></div>` : ''; if (line0) return line0;
    const line = (h, cls) => `<div class="lftop${cls || ''}" data-no-t role="status">${h}${said(C, id)}</div>`, off = !!(C.st.act[id] || {}).lock;
    if (r && r.state === 'unstopped') return line(`<b>${esc(tr(C, 'un'))}</b>`, ' lfred');
    if (r && r.state === 'waiting') return line(`<b>${esc(tr(C, 'sWait', { b: mode(C, r.to, true), t: when(Number(r.latest), C.li, C.now) }))}</b>${btn(r.raise_id, seat, 'drop', tr(C, 'drop'), off)}`);
    const x = r || kp;
    if (x) {
      const b = mode(C, x.to, true), by = Number(x.back_by) > 0;
      const t = by ? tr(C, 'sBack', { b, t: when(Number(x.back_by), C.li, C.now) }) : kp ? tr(C, 'sKept', { b }) : tr(C, 'sOn', { b, t: when(Number(x.until), C.li, C.now) });
      const two = !!C.st.two[seat] && !by, more = !!C.st.more[seat] && !kp && !by;
      return line((kp || by ? `<b>${esc(t)}</b>` : `<button type="button" class="lfm" data-lift="opt" data-lseat="${esc(seat)}" aria-expanded="${more}">${esc(t)}</button>`)
        + (by ? btn(x.raise_id, seat, 'backnow', tr(C, 'backHard'), off) : two ? btn(x.raise_id, seat, 'backend', tr(C, 'backEnd'), off) + btn(x.raise_id, seat, 'backnow', tr(C, 'backNow'), off) : btn(x.raise_id, seat, 'back', tr(C, 'back'), off))
        + (more && C.offered ? btn(x.raise_id, seat, 'keep', tr(C, 'keep'), off) + `<span>${esc(tr(C, 'alwaysS'))}</span>` : ''));
    }
    const n = notStarted(C, D).find((y) => y.seat_id === seat);
    return n ? line(`<b>${esc(nsSay(C, n))}</b>${nsBtn(C, n)}`, ' lfred') : '';
  }
  const codeOf = (e) => String((e && ((e.body && e.body.reason) || e.reason || (e.body && e.body.error && e.body.error.code) || e.code)) || '');
  const notYou = (c) => /^(finger_|owner_check_)/.test(c);
  // 沒有明確的回答:網路斷了、5xx 沒有自己的代碼 ⇒ aibd 可能已經做了
  const lost = (e) => !e || !e.status || (e.status >= 500 && /^(|internal|offline|HTTP 5.*|http_5.*)$/i.test(codeOf(e)));
  const carriedBy = (e) => !!(e && e.status === 403 && e.body && e.body.reconfirm_act === 'perm_raise');
  // 三份有一份不是清單 ⇒ 當讀不到,不當成「一筆都沒有」(kept 是後來才加的:整個沒有這一格才算空的)
  const whole = (x) => arr(x).length === (x || []).length; // 開著或在等的那幾列少一列都算讀不到:不能讓人以為沒有席開著
  const take = (r) => (r && typeof r === 'object' && Array.isArray(r.raises) && Array.isArray(r.lately) && (r.kept === undefined || Array.isArray(r.kept)) && whole(r.raises) && whole(r.kept) ? { raises: arr(r.raises), lately: arr(r.lately), kept: arr(r.kept), offered: r.offered === true, carried: false } : null);

  /** ws.js 給:act、finger(type, body, extra)、confirm(body)、paint、lang、name、code、busy、run、has、since(在跑的那一段幾點開始,毫秒) */
  function make(X) {
    const EMPTY = { raises: [], lately: [], kept: [], offered: false, carried: false };
    let D = EMPTY, reading = null, again = false;
    const st = { act: {}, open: {}, day: {}, two: {}, more: {}, back: {}, late: false };
    const paint = () => { try { X.paint(); } catch (e) { /* 這次沒畫到:下一次再畫,不能讓鈕卡著 */ } };
    const ctx = () => ({ li: Math.max(0, LANGS.indexOf(X.lang())), now: Date.now(), st, offered: D.offered, name: X.name, code: X.code, busy: X.busy, run: X.run, since: X.since });
    // 讀不到之前正開著(或在等、沒確認停掉)的席:權限可能還開著,不能什麼都不說
    const heldIds = () => [...new Set((D.blind || []).concat(D.raises.filter((r) => r.state !== 'asked').concat(D.kept).map((r) => r.seat_id)))];
    const find = (id) => D.raises.find((r) => r.raise_id === id);
    const ask = () => new Promise((ok, no) => { const t = setTimeout(() => no(Object.assign(new Error('slow'), { status: 0 })), 10000); X.act(LIST, {}).then(ok, no).finally(() => clearTimeout(t)); });
    // 回有沒有讀到;正在讀時又有人要讀 ⇒ 讀完再讀一次
    function load() {
      if (!X.has(LIST)) return Promise.resolve(false);
      if (reading) { again = true; return reading; }
      reading = (async () => {
        let good;
        do {
          again = false;
          try { const n = take(await ask()); good = !!n; if (n) D = n; }
          catch (e) { good = false; if (carriedBy(e)) D = Object.assign({}, EMPTY, { carried: true, blind: heldIds() }); else if (e && (e.status === 403 || e.status === 404)) D = Object.assign({}, EMPTY, { unread: true, blind: heldIds() }); /* 別的讀不到:留著上一次的 */ }
        } while (again);
        // 這次讀到了才算:成了的收掉;卡不在了、那一席頂端沒有列了的也收掉(正在問人的不動)
        if (good) for (const k of Object.keys(st.act)) { const P = st.act[k], gone = k === 'carry' ? !D.carried : k.startsWith('b:') ? !D.raises.concat(D.kept).some((r) => 'b:' + r.seat_id === k && r.state !== 'asked') : !find(k); if ((P.done && P.done()) || (!P.lock && gone)) { if (P.t) clearTimeout(P.t); delete st.act[k]; } }
        for (const k of ['open', 'day']) for (const id of Object.keys(st[k])) if (!find(id)) delete st[k][id];
        for (const k of ['two', 'more']) for (const s of Object.keys(st[k])) if (!D.raises.concat(D.kept).some((r) => r.seat_id === s && r.state !== 'asked')) delete st[k][s];
        paint(); return good;
      })().finally(() => { reading = null; });
      return reading;
    }
    const set = (id, k, o) => { const P = st.act[id]; if (P && P.t) clearTimeout(P.t); st.act[id] = Object.assign({ k }, o); paint(); };
    // 延續的配對:先重新確認,再送同一個一次;只有人按了才問,開頁讀清單不會自己跳窗
    async function carried(seat, f) { try { return await f(); } catch (e) { if (!carriedBy(e)) throw e; await X.confirm(Object.assign({ act: 'perm_raise' }, seat ? { seat_id: seat } : {})); return f(); } }
    /** 一件事:f() 送;word = 等的時候寫什麼;yes = 成了而清單還沒換時寫什麼;done() = 照剛讀到的清單看它成了沒;until() = 這張確認單到什麼時候(0 = 這件不用確認單) */
    async function run(id, seat, f, word, yes, done, until) {
      if ((st.act[id] || {}).lock) return;
      set(id, word, { lock: true });
      // 還沒看到結果:鈕先不還,到時再讀一次,照讀到的寫(鈕還回去,done 留著)。事件不管早來晚來,load 看到成了就把字收掉
      const settle = async (k, bad, ms) => {
        set(id, k, { lock: true, bad, done }); await load(); if (!st.act[id] || st.act[id].done !== done) return;
        st.act[id].t = setTimeout(async () => { const good = await load(); if (st.act[id] && st.act[id].done === done) set(id, good ? 'notDone' : 'unread', { bad: true, done }); }, ms);
      };
      try { await carried(seat, f); return settle(yes, false, 15000); }
      catch (e) {
        const c = codeOf(e), end = until();
        if (notYou(c)) set(id, 'notYou', { bad: true });
        else if (!end && e.status === 500 && c === 'internal') set(id, 'notDone', { bad: true, done }); // 不用確認單的兩個動作:aibd 說寫不進去 = 等於沒按
        else if (lost(e)) return settle('unsure', true, (end > Date.now() ? Math.min(end - Date.now(), 900000) : 15000) + 1000); // 單子到期前 aibd 可能還在做
        else if (c === 'today_too_late' || c === 'today_unknown') { st.day[id] = 'e_' + c; set(id, '', {}); }
        else if (c === 'seat_not_found') set(id, 'e_seat_not_found', { bad: true });
        else if (c === 'raise_gone' || e.status === 404) set(id, 'gone', { bad: true });
        else if (c === 'odd_answer') set(id, 'odd', { bad: true });
        else if (own(W, 'e_' + c)) set(id, 'e_' + c, { bad: true });
        else if (c === 'owner_window_none') set(id, 'noWin', { bad: true });
        else set(id, 'fail', { bad: true, pre: plain(c).slice(0, 60) || W.offline[ctx().li] });
        await load();
      }
    }
    /** 同意 / 改成永久:第二次帶回第一次給的 at;少了就不問人 */
    function grant(id, seat, body, done) {
      let end = 0;
      const extra = (f) => { if (f.at == null) throw Object.assign(new Error('odd_answer'), { status: 200, code: 'odd_answer' }); const n = typeof f.expires_at === 'number' ? f.expires_at * (f.expires_at < 1e12 ? 1000 : 1) : Date.parse(String(f.expires_at || '')); end = Number.isFinite(n) ? n : Date.now() + 120000; return { at: f.at }; };
      return run(id, seat, () => X.finger(ANSWER, Object.assign({ seat_id: seat }, body), extra), 'wait', body.raise_id ? 'okd' : '', done, () => end || 1);
    }
    /** 按了哪一顆;回 true = 這裡處理掉了。卡號照畫出來的那一張,送之前再對一次還在不在 */
    function press(k, id, seat) {
      const r = find(id), held = () => D.raises.concat(D.kept).find((x) => x.seat_id === seat && x.state !== 'asked'), bid = 'b:' + seat;
      if (k === 'late') { st.late = !st.late; paint(); return true; }
      if (k === 'more') { st.open[id] = !st.open[id]; paint(); return true; }
      if (k === 'opt') { st.more[seat] = !st.more[seat]; paint(); return true; }
      if (k === 'carry') { run('carry', '', () => X.confirm({ act: 'perm_raise' }), 'wait', '', () => !D.carried, () => 1); return true; }
      if (k === '30m' || k === '1h' || k === 'today' || k === 'always') {
        if (!r || r.state !== 'asked' || r.seat_id !== seat || !D.offered || !['work', 'dgrs'].includes(r.to)) { load(); return true; }
        grant(id, seat, { raise_id: id, hold: k }, () => { const n = find(id); return !n || n.state !== 'asked'; }); return true;
      }
      if (k === 'no' || k === 'drop') { const key = k === 'no' ? id : bid; if (!r) { load(); return true; } run(key, seat, () => X.act(REFUSE, { raise_id: id }), 'send', '', () => !find(id), () => 0); return true; }
      if (k === 'keep') { const h = held(); if (!h) { load(); return true; } st.more[seat] = false; grant(bid, seat, { to: h.to, hold: 'always' }, () => D.kept.some((x) => x.seat_id === seat)); return true; }
      if (k === 'back' && X.busy(seat)) { st.two[seat] = true; paint(); return true; } // 它在忙:問是做完這步再收,還是馬上停
      if (k === 'back' || k === 'backend' || k === 'backnow') { if (!held()) { load(); return true; } run(bid, seat, () => X.act(BACK, Object.assign({ seat_id: seat }, k === 'backnow' ? { now: true } : {})), 'send', '', () => { const h = held(); return !h || h.state === 'unstopped' || (k !== 'backnow' && Number(h.back_by) > 0); }, () => 0); return true; }
      return false;
    }
    load();
    return { load, press, cards: () => cards(ctx(), D), row: (seat) => row(ctx(), D, seat), top: (seat) => top(ctx(), D, seat), _st: st, _D: () => D };
  }
  const api = { make, cards, row, top, take, when, lost, W, LANGS };
  if (typeof module === 'object' && module.exports) { module.exports = api; return; }
  window.__r40Lift = api;
})();
