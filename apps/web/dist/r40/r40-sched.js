// 「排程」分頁(內建外掛「AIB 排程」aib-schedule;12-23):時間到了，替本人對一位 AI 說一句寫好的話。外掛關著 ⇒ 分頁不出現(r40-plug.js 的 BRINGS)。
// 這裡只顯示、只送:什麼時候到、錯過幾次、補不補、做完了沒，全部由 aibd 判斷(crates/aibd/src/seat_tick.rs、seat_tick_when.rs)。
//   seat_tick_list → {ticks[], paused, can_sign, unreadable?};409 plugin_off {kept} = 外掛關著、清單還留著幾個
//   seat_tick_set {seat_id, every_min | daily, days?, text | file, record_only}(指紋)、seat_tick_clear {seat_id}、seat_tick_pause {on}(停不用指紋，繼續要)
// 時間:「每天幾點」照 AIB 那台主機的時鐘;畫面寫「再 12 分鐘」「明天 09:00」,不拿瀏覽器的時區去換算。
// 卡住提醒(第一方外掛 stuck-alert 的設定)和 BOT 固定醒來時間(「BOT 串接」duet-mailbox 的設定)是別的外掛的，這裡只是同一份設定的另一個入口，不改它們的做法。
// shell.js 是產生器的產出檔，不改:它載好後由 r40-data.js 載這一支，換掉 TBI.sched 的登記。不輪詢:打開這一頁、做完一件事、切回這個視窗才讀。
(function () {
  'use strict';
  const TR = {
    en: { '這是舊版設的，還沒有你的指紋': 'This was set in an older version and does not have your fingerprint yet', '內容跟你同意的那一版不同': 'The content is not the version you agreed to', '你的指紋簽章對不上': 'Your fingerprint signature does not match', '你的同意滿 30 天了': 'Your agreement has reached 30 days', '這個已經停掉過': 'This one was stopped before', '找不到要送的那個檔案': 'The file to send was not found', '那個檔案讀不了': 'That file cannot be read', '那個檔案的名字不能用': 'That file name cannot be used', '它的額度用完了，恢復後送一次': 'Its usage limit is reached; sent once when it is back', '它還在忙，忙完就送': 'It is still busy; sent when it is done', '它在排隊等位子': 'It is waiting for a free place', '它正在打開': 'It is opening', '它沒開著，打開後就送': 'It is not open; sent once it is', 'AIB 正在換版，等一下就送': 'AIB is changing versions; sent in a moment', '寫不進硬碟，所以先不送(怕送兩次)': 'The disk cannot be written, so it is held (it might go twice)', '「BOT 串接」外掛關著，信送不出去': 'The BOT connection plugin is off, so letters cannot go out', '現在讀不到它的信箱': 'Its mailbox cannot be read right now', '現在讀不到它的資料': 'Its record cannot be read right now', '信放進去了，還沒送到': 'The letter is in, not delivered yet', '信送到了，等它回': 'The letter arrived; waiting for its answer', '做完了': 'Done', '試跑:只記錄，沒有送': 'Trial: written down, not sent', '中途額度用完，後來接著做了': 'The limit cut it off; it went on later', '送到了，沒看到它做完': 'Sent; it was not seen to finish', '送了 3 次，都遇到額度用完': 'Sent 3 times, each time at the usage limit', '信沒送成': 'The letter did not go', '信送到了，它一直沒回': 'The letter arrived; it never answered', '找不到這位 AI': 'This AI was not found', '它的模式收不了字': 'Its mode takes no typed text', '這句話的格式不能送': 'This sentence cannot be sent in this form', '它還沒有對話可以放信': 'It has no conversation to put a letter in yet', '管主機的 AI 不接排程': 'An AI that manages hosts takes no schedule', '現在的畫面是自己換過的，只送給一般權限的 AI': 'A custom page is in use, so only AIs with normal permission are sent to', '沒做({c})': 'Not done ({c})', '最短 5 分鐘，最長 24 小時。': 'Between 5 minutes and 24 hours.', '時間或星期不對，再選一次。': 'The time or the days are not right; choose again.', '先寫要它做什麼，最多 2000 個字。': 'Write what it should do first, 2000 characters at most.', '排程滿了，先停掉一個。': 'The schedule is full; stop one first.', '找不到這位 AI。': 'This AI was not found.', '管主機的 AI 不接排程。': 'An AI that manages hosts takes no schedule.', '這個排程已經不在了。': 'This schedule is no longer there.', 'AIB 讀不到排程清單，什麼都沒改。': 'AIB cannot read the schedule list; nothing was changed.', '這台電腦現在不能驗證是不是你本人，所以不能新增、修改或繼續。': 'This computer cannot check that it is you right now, so nothing can be added, changed or resumed.', '只有這台 AIB 自己的畫面能改排程。': 'Only AIB\'s own page on this computer can change the schedule.', '「AIB 排程」外掛關著。': 'The AIB Schedule plugin is off.', '設定剛被別處改過，已經重讀，請再存一次。': 'The settings were just changed elsewhere and were read again; please save once more.', '這個值不能用。': 'This value cannot be used.', '設定檔讀不到，沒有改。': 'The settings file cannot be read; nothing was changed.', '只有這台 AIB 自己的畫面能改。': 'Only AIB\'s own page on this computer can change this.', '沒做成，什麼都沒改({c})。': 'It did not work; nothing was changed ({c}).', '連不上 AIB，什麼都沒改。': 'AIB cannot be reached; nothing was changed.', '一': 'Mon', '二': 'Tue', '三': 'Wed', '四': 'Thu', '五': 'Fri', '六': 'Sat', '日': 'Sun', '{n} 分鐘': '{n} min', '{h} 小時 {m} 分鐘': '{h} h {m} min', '{h} 小時': '{h} h', '{n} 天': '{n} days', '每週{d} {t}': 'Every {d} at {t}', '、': ', ', '每天 {t}': 'Every day at {t}', '每 {x}': 'Every {x}', '讀不到這台主機的時間': 'This host\'s clock cannot be read', '今天 {t}': 'Today at {t}', '明天 {t}': 'Tomorrow at {t}', '{n} 天後 {t}': 'In {n} days at {t}', '馬上會排好': 'Being set up', '馬上': 'Any moment', '再 {x}': 'In {x}', '剛剛': 'Just now', '{x}前': '{x} ago', '全部先停中': 'All paused', '要你按指紋': 'Needs your fingerprint', '送不出去': 'Cannot be sent', '等額度': 'Waiting for usage', '它沒開著': 'It is not open', '送到了，還在做': 'Sent, still working', '在等': 'Waiting', '試跑:只記錄': 'Trial: written down only', '還沒跑過': 'Not run yet', '補做了': 'Made up', '不確定做完沒': 'Not sure it finished', '上次沒做': 'Last one not done', '到時間': 'Time came', '送進去': 'Sent in', '做完這一輪': 'Finished the round', '還在做': 'Still working', '它現在收不了，等一下再送': 'It cannot take it now; sent a little later', '還沒到': 'Not yet', '先選交給哪一位 AI。': 'Choose which AI first.', '至少選一天。': 'Choose at least one day.', '最近 {n} 次': 'Last {n} rounds', '還沒有紀錄。': 'No records yet.', '什麼時候': 'When', '結果': 'Result', '錯過 {n} 次，只補這一次': '{n} missed; made up only this once', '「做完了」是說它那一輪好好結束，不代表做對了。': '"Done" means that round ended properly, not that the work is right.', '檔案 {f} 的內容': 'What is in the file {f}', '時間到也不會送': 'It will not be sent when the time comes', '原因:{c}': 'Reason: {c}', '再同意一次，要按指紋': 'Agree again (fingerprint)', '連續 {n} 次沒做成': 'Not done {n} times in a row', '排程不會自己幫你開 AI。看它是不是關著，或換一位做。': 'The schedule does not open an AI for you. See whether it is closed, or choose another one.', '停掉這個排程？': 'Stop this schedule?', '會從清單拿掉。想再用要重新設一次、按指紋。': 'It is taken off the list. To use it again, set it up anew with your fingerprint.', '停掉': 'Stop', '不要': 'No', '送法:放一封信叫醒它': 'How: a letter that wakes it', '送法:直接打字給它': 'How: typed straight to it', '現在不會送': 'Not sent for now', '下次:{x}': 'Next: {x}', '你的同意還有 {n} 天': 'Your agreement has {n} days left', '改': 'Change', '收起紀錄': 'Hide records', '看紀錄': 'Records', '每 30 分鐘看一次大家的進度': 'Look at everyone\'s progress every 30 minutes', '看一次大家的進度，有卡住的列出來。': 'Look at everyone\'s progress and list what is stuck.', '每天早上整理昨天做了什麼': 'Sum up yesterday\'s work every morning', '把昨天做完的整理成三行。': 'Sum up in three lines what was finished yesterday.', '每週一列出這週要做的': 'List this week\'s work every Monday', '列出這週要做的事，最急的放前面。': 'List what needs doing this week, the most urgent first.', '每隔一段': 'Every so often', '每天': 'Every day', '每週': 'Every week', '改這個排程': 'Change this schedule', '新增排程': 'Add a schedule', '不改了，回清單': 'Leave it, back to the list', '交給誰': 'Who does it', '選一位 AI': 'Choose an AI', '它已經有一個排程，存了會換成這一個。一位 AI 只能有一個。': 'It already has a schedule; saving replaces it with this one. Each AI has one at most.', '會放一封信到它的對話，再叫醒它。': 'A letter is put in its conversation, and it is woken.', '會直接打字給它，跟你自己打字一樣。它在忙就等它忙完。': 'It is typed straight to it, as if you typed. If it is busy, it waits until it is done.', '要它做什麼': 'What it should do', '例:看一次大家的進度，有卡住的列出來。': 'For example: look at everyone\'s progress and list what is stuck.', '多久一次': 'How often', '單位': 'Unit', '分鐘': 'minutes', '小時': 'hours', '星期{d}': '{d}', '幾點': 'At what time', '時間照 AIB 那台主機的時鐘。夏令時間換日那天也只跑一次。': 'Times follow the clock of the host AIB runs on. When the clocks change, it still runs once that day.', '先試跑:時間到只記錄，不真的送': 'Trial first: when the time comes, only write it down, do not send', '存起來，要按指紋': 'Save (fingerprint)', '開始排程，要按指紋': 'Start (fingerprint)', '同意一次管 30 天。停掉不用指紋。': 'One agreement lasts 30 days. Stopping needs no fingerprint.', '卡住了，先送你寫好的提醒': 'When one is stuck, send the reminder you wrote', '一位 AI 太久沒動靜，AIB 會送你寫的這句話。它在忙就等它忙完。這是「卡住提醒」的設定，跟左下「外掛」裡是同一份。': 'When an AI is quiet for too long, AIB sends it the sentence you wrote; if it is busy, it waits until it is done. These are the stuck reminder\'s settings, the same ones as under Plugins at the lower left.', '自動送提醒': 'Send the reminder by itself', '幾分鐘沒動靜算卡住': 'Minutes of quiet that count as stuck', '提醒的話': 'The reminder', '例:還在嗎？卡在哪一步？': 'For example: still there? Which step is it stuck on?', '同一次卡住最多提醒幾次': 'Most reminders for one stuck spell', '存提醒設定': 'Save the reminder', 'BOT 的固定醒來時間': 'When BOTs wake', '這是「BOT 串接」外掛的設定:到了時間，每一位 BOT 都會收到一封叫醒的信。清空再存就停掉。': 'These are the BOT connection plugin\'s settings: at each time, every BOT gets a letter that wakes it. Clear it and save to stop.', '「BOT 串接」現在關著，所以不會送。': 'The BOT connection plugin is off now, so nothing is sent.', '幾點，最多 8 個': 'Times, 8 at most', '存醒來時間': 'Save the times', '排程': 'Schedule', '讀取中…': 'Loading…', '這版 AIB 還沒有排程': 'This AIB version has no schedule yet', '更新 AIB 以後再打開這一頁。': 'Update AIB, then open this page again.', '「AIB 排程」外掛關著': 'The AIB Schedule plugin is off', '你以前設好的 {n} 個排程還留著，但現在不會送。到左下「外掛」打開才會再送，關著的這段時間不會補送。': 'The {n} schedules you set before are still here but are not sent now. Turn the plugin on under Plugins at the lower left to send them again; the time it was off is not made up.', '到左下「外掛」打開，才會跑排程。': 'Turn it on under Plugins at the lower left to run schedules.', '再讀一次': 'Read again', '現在讀不到排程清單': 'The schedule list cannot be read right now', '排程清單的檔案壞了，AIB 讀不懂': 'The schedule list file is broken; AIB cannot read it', '為了安全，現在一個都不會送，檔案也原樣留著沒有動。請找人看這台主機上的 seat_ticks.json。': 'To be safe, none is sent now, and the file was left as it is. Please have someone look at seat_ticks.json on this host.', '這台電腦還不能新增排程': 'Schedules cannot be added on this computer yet', '排程要你本人用指紋簽名，AIB 每次送之前都會核對。這台電腦還沒有能簽名的鑰匙，所以不能新增、修改，也不會送。看和停掉都可以。': 'A schedule is signed with your fingerprint, and AIB checks that before each send. This computer has no key that can sign yet, so none can be added, changed or sent. Looking and stopping both work.', '全部先停了': 'All paused', '清單都還在，時間到也不會送。停的這段時間不會補送。': 'The list is kept, but nothing is sent when the time comes. The time it is paused is not made up.', '全部繼續，要按指紋': 'Resume all (fingerprint)', '時間到了，AIB 會替你對一位 AI 說一句話，再告訴你它有沒有做完。': 'When the time comes, AIB says a sentence to one AI for you, and tells you whether it finished.', '從一個例子開始': 'Start from an example', '點一下就填好，還可以改': 'One press fills it in; you can still change it', '{n} 個排程': '{n} schedules', '全部先停': 'Pause all', '電腦睡著或 AIB 沒開的時候都不會跑。醒來後，錯過的只補一次。': 'Nothing runs while the computer sleeps or AIB is closed. After that, what was missed is made up once.', '關著的 AI {c}': 'Closed AI {c}', '跟原本一樣，沒有改。': 'The same as before; nothing was changed.', '存好了。': 'Saved.', '設好了。': 'Set.', '設定排程': 'Set a schedule', '再同意一次這個排程': 'Agree to this schedule again', '停掉了。': 'Stopped.', '全部接著跑了。': 'All are running again.', '讓全部排程接著跑': 'Resume all schedules', '分鐘要 5 到 240，次數要 1 到 5。': 'Minutes must be 5 to 240, times 1 to 5.', '先寫提醒的話，才能自動送。': 'Write the reminder first; then it can be sent by itself.', '寫成 09:00 這樣，最多 8 個，用頓號或逗號分開。': 'Write times like 09:00, 8 at most, separated by commas.' },
    ja: { '這是舊版設的，還沒有你的指紋': '古い版で設定されたもので、まだあなたの指紋がありません', '內容跟你同意的那一版不同': '内容が、あなたが同意した版と違います', '你的指紋簽章對不上': '指紋の署名が一致しません', '你的同意滿 30 天了': '同意してから 30 日たちました', '這個已經停掉過': 'これは以前に停止したものです', '找不到要送的那個檔案': '送るファイルが見つかりません', '那個檔案讀不了': 'そのファイルを読めません', '那個檔案的名字不能用': 'そのファイル名は使えません', '它的額度用完了，恢復後送一次': '利用上限に達しました。回復したら 1 回送ります', '它還在忙，忙完就送': 'まだ作業中です。終わったら送ります', '它在排隊等位子': '空きを待っています', '它正在打開': '起動中です', '它沒開著，打開後就送': '開いていません。開いたら送ります', 'AIB 正在換版，等一下就送': 'AIB の版を切り替え中です。少し待って送ります', '寫不進硬碟，所以先不送(怕送兩次)': 'ディスクに書けないため送りません(二重送信を防ぐため)', '「BOT 串接」外掛關著，信送不出去': '「BOT 連携」プラグインがオフなので送れません', '現在讀不到它的信箱': '今はメールボックスを読めません', '現在讀不到它的資料': '今は記録を読めません', '信放進去了，還沒送到': '手紙を入れました。まだ届いていません', '信送到了，等它回': '手紙は届きました。返事を待っています', '做完了': '完了', '試跑:只記錄，沒有送': '試運転:記録だけで送っていません', '中途額度用完，後來接著做了': '途中で上限に達し、あとで続きをしました', '送到了，沒看到它做完': '送りましたが、完了を確認できていません', '送了 3 次，都遇到額度用完': '3 回送りましたが、毎回上限でした', '信沒送成': '手紙を送れませんでした', '信送到了，它一直沒回': '手紙は届きましたが、返事がありません', '找不到這位 AI': 'この AI が見つかりません', '它的模式收不了字': 'このモードは文字を受け取れません', '這句話的格式不能送': 'この文の形式では送れません', '它還沒有對話可以放信': '手紙を入れる会話がまだありません', '管主機的 AI 不接排程': 'ホスト管理の AI はスケジュールを受けません', '現在的畫面是自己換過的，只送給一般權限的 AI': '独自の画面を使用中のため、通常権限の AI にだけ送ります', '沒做({c})': '未実行({c})', '最短 5 分鐘，最長 24 小時。': '5 分から 24 時間までです。', '時間或星期不對，再選一次。': '時刻か曜日が正しくありません。選び直してください。', '先寫要它做什麼，最多 2000 個字。': 'してほしいことを先に書いてください(2000 字まで)。', '排程滿了，先停掉一個。': 'スケジュールがいっぱいです。先に 1 つ停止してください。', '找不到這位 AI。': 'この AI が見つかりません。', '管主機的 AI 不接排程。': 'ホスト管理の AI はスケジュールを受けません。', '這個排程已經不在了。': 'このスケジュールはもうありません。', 'AIB 讀不到排程清單，什麼都沒改。': 'AIB がスケジュール一覧を読めません。何も変更していません。', '這台電腦現在不能驗證是不是你本人，所以不能新增、修改或繼續。': 'このパソコンでは今、本人確認ができないため、追加・変更・再開はできません。', '只有這台 AIB 自己的畫面能改排程。': 'この AIB の画面からだけスケジュールを変更できます。', '「AIB 排程」外掛關著。': '「AIB スケジュール」プラグインはオフです。', '設定剛被別處改過，已經重讀，請再存一次。': '設定が別の場所で変更されたため読み直しました。もう一度保存してください。', '這個值不能用。': 'この値は使えません。', '設定檔讀不到，沒有改。': '設定ファイルを読めません。変更していません。', '只有這台 AIB 自己的畫面能改。': 'この AIB の画面からだけ変更できます。', '沒做成，什麼都沒改({c})。': 'できませんでした。何も変更していません({c})。', '連不上 AIB，什麼都沒改。': 'AIB に接続できません。何も変更していません。', '一': '月', '二': '火', '三': '水', '四': '木', '五': '金', '六': '土', '日': '日', '{n} 分鐘': '{n} 分', '{h} 小時 {m} 分鐘': '{h} 時間 {m} 分', '{h} 小時': '{h} 時間', '{n} 天': '{n} 日', '每週{d} {t}': '毎週{d} {t}', '、': '・', '每天 {t}': '毎日 {t}', '每 {x}': '{x}ごと', '讀不到這台主機的時間': 'このホストの時刻を読めません', '今天 {t}': '今日 {t}', '明天 {t}': '明日 {t}', '{n} 天後 {t}': '{n} 日後 {t}', '馬上會排好': 'まもなく決まります', '馬上': 'まもなく', '再 {x}': 'あと {x}', '剛剛': 'たった今', '{x}前': '{x}前', '全部先停中': 'すべて一時停止中', '要你按指紋': '指紋の確認が必要', '送不出去': '送れません', '等額度': '利用枠を待機中', '它沒開著': '開いていません', '送到了，還在做': '送信済み、作業中', '在等': '待機中', '試跑:只記錄': '試運転:記録のみ', '還沒跑過': 'まだ実行していません', '補做了': '補って実行しました', '不確定做完沒': '完了したか不明', '上次沒做': '前回は未実行', '到時間': '時刻になった', '送進去': '送った', '做完這一輪': 'この回を完了', '還在做': '作業中', '它現在收不了，等一下再送': '今は受け取れません。少し後で送ります', '還沒到': 'まだです', '先選交給哪一位 AI。': '先にどの AI に任せるか選んでください。', '至少選一天。': '1 日以上選んでください。', '最近 {n} 次': '直近 {n} 回', '還沒有紀錄。': 'まだ記録がありません。', '什麼時候': 'いつ', '結果': '結果', '錯過 {n} 次，只補這一次': '{n} 回逃し、この 1 回だけ補いました', '「做完了」是說它那一輪好好結束，不代表做對了。': '「完了」はその回が正常に終わったという意味で、内容が正しいとは限りません。', '檔案 {f} 的內容': 'ファイル {f} の内容', '時間到也不會送': '時刻になっても送りません', '原因:{c}': '理由:{c}', '再同意一次，要按指紋': 'もう一度同意する(指紋)', '連續 {n} 次沒做成': '{n} 回続けてできませんでした', '排程不會自己幫你開 AI。看它是不是關著，或換一位做。': 'スケジュールは AI を自動で開きません。閉じていないか確認するか、別の AI に変えてください。', '停掉這個排程？': 'このスケジュールを停止しますか?', '會從清單拿掉。想再用要重新設一次、按指紋。': '一覧から外れます。もう一度使うには、設定し直して指紋で確認します。', '停掉': '停止', '不要': 'やめる', '送法:放一封信叫醒它': '送り方:手紙を入れて起こす', '送法:直接打字給它': '送り方:直接文字を入力', '現在不會送': '今は送りません', '下次:{x}': '次回:{x}', '你的同意還有 {n} 天': '同意はあと {n} 日', '改': '変更', '收起紀錄': '記録を閉じる', '看紀錄': '記録を見る', '每 30 分鐘看一次大家的進度': '30 分ごとにみんなの進み具合を見る', '看一次大家的進度，有卡住的列出來。': 'みんなの進み具合を見て、止まっているものを挙げてください。', '每天早上整理昨天做了什麼': '毎朝、昨日したことをまとめる', '把昨天做完的整理成三行。': '昨日終わったことを 3 行にまとめてください。', '每週一列出這週要做的': '毎週月曜に今週することを並べる', '列出這週要做的事，最急的放前面。': '今週することを、急ぎの順に並べてください。', '每隔一段': '一定の間隔で', '每天': '毎日', '每週': '毎週', '改這個排程': 'このスケジュールを変更', '新增排程': 'スケジュールを追加', '不改了，回清單': '変更せず一覧へ', '交給誰': 'だれに任せるか', '選一位 AI': 'AI を選ぶ', '它已經有一個排程，存了會換成這一個。一位 AI 只能有一個。': 'すでにスケジュールがあります。保存するとこれに置き換わります。1 人の AI に 1 つまでです。', '會放一封信到它的對話，再叫醒它。': '会話に手紙を入れて起こします。', '會直接打字給它，跟你自己打字一樣。它在忙就等它忙完。': 'あなたが入力するのと同じように直接入力します。作業中なら終わるまで待ちます。', '要它做什麼': 'してほしいこと', '例:看一次大家的進度，有卡住的列出來。': '例:みんなの進み具合を見て、止まっているものを挙げてください。', '多久一次': 'どのくらいの間隔で', '單位': '単位', '分鐘': '分', '小時': '時間', '星期{d}': '{d}曜日', '幾點': '何時に', '時間照 AIB 那台主機的時鐘。夏令時間換日那天也只跑一次。': '時刻は AIB が動くホストの時計に従います。夏時間の切り替え日も 1 回だけです。', '先試跑:時間到只記錄，不真的送': 'まず試運転:時刻になっても記録だけで送らない', '存起來，要按指紋': '保存する(指紋)', '開始排程，要按指紋': '開始する(指紋)', '同意一次管 30 天。停掉不用指紋。': '1 回の同意で 30 日有効です。停止に指紋は要りません。', '卡住了，先送你寫好的提醒': '止まったら、あなたが書いたリマインダーを送る', '一位 AI 太久沒動靜，AIB 會送你寫的這句話。它在忙就等它忙完。這是「卡住提醒」的設定，跟左下「外掛」裡是同一份。': 'AI が長く動かないとき、あなたが書いた一言を AIB が送ります。作業中なら終わるまで待ちます。左下「プラグイン」の「停滞リマインダー」と同じ設定です。', '自動送提醒': '自動でリマインダーを送る', '幾分鐘沒動靜算卡住': '何分動きがなければ停滞とするか', '提醒的話': 'リマインダーの文', '例:還在嗎？卡在哪一步？': '例:まだいますか?どこで止まっていますか?', '同一次卡住最多提醒幾次': '1 回の停滞で送る最大回数', '存提醒設定': 'リマインダーを保存', 'BOT 的固定醒來時間': 'BOT の決まった起動時刻', '這是「BOT 串接」外掛的設定:到了時間，每一位 BOT 都會收到一封叫醒的信。清空再存就停掉。': '「BOT 連携」プラグインの設定です。時刻になると、すべての BOT に起こす手紙が届きます。空にして保存すると止まります。', '「BOT 串接」現在關著，所以不會送。': '「BOT 連携」は今オフなので送りません。', '幾點，最多 8 個': '時刻(8 つまで)', '存醒來時間': '時刻を保存', '排程': 'スケジュール', '讀取中…': '読み込み中…', '這版 AIB 還沒有排程': 'この版の AIB にはまだスケジュールがありません', '更新 AIB 以後再打開這一頁。': 'AIB を更新してから、このページを開いてください。', '「AIB 排程」外掛關著': '「AIB スケジュール」プラグインはオフです', '你以前設好的 {n} 個排程還留著，但現在不會送。到左下「外掛」打開才會再送，關著的這段時間不會補送。': '以前に設定した {n} 件は残っていますが、今は送りません。左下の「プラグイン」でオンにすると再び送ります。オフの間の分は補いません。', '到左下「外掛」打開，才會跑排程。': '左下の「プラグイン」でオンにするとスケジュールが動きます。', '再讀一次': 'もう一度読む', '現在讀不到排程清單': '今はスケジュール一覧を読めません', '排程清單的檔案壞了，AIB 讀不懂': 'スケジュール一覧のファイルが壊れていて、AIB が読めません', '為了安全，現在一個都不會送，檔案也原樣留著沒有動。請找人看這台主機上的 seat_ticks.json。': '安全のため今は一つも送らず、ファイルもそのままにしています。このホストの seat_ticks.json を確認してもらってください。', '這台電腦還不能新增排程': 'このパソコンではまだ追加できません', '排程要你本人用指紋簽名，AIB 每次送之前都會核對。這台電腦還沒有能簽名的鑰匙，所以不能新增、修改，也不會送。看和停掉都可以。': 'スケジュールは本人の指紋で署名し、AIB は送るたびに確認します。このパソコンには署名できる鍵がまだないため、追加・変更・送信はできません。見ることと停止はできます。', '全部先停了': 'すべて一時停止しました', '清單都還在，時間到也不會送。停的這段時間不會補送。': '一覧は残っていますが、時刻になっても送りません。停止中の分は補いません。', '全部繼續，要按指紋': 'すべて再開(指紋)', '時間到了，AIB 會替你對一位 AI 說一句話，再告訴你它有沒有做完。': '時刻になると、AIB があなたに代わって AI に一言伝え、終わったかどうかを知らせます。', '從一個例子開始': '例から始める', '點一下就填好，還可以改': '押すと入力されます。あとで変えられます', '{n} 個排程': '{n} 件のスケジュール', '全部先停': 'すべて一時停止', '電腦睡著或 AIB 沒開的時候都不會跑。醒來後，錯過的只補一次。': 'パソコンのスリープ中や AIB が起動していない間は動きません。その後、逃した分は 1 回だけ補います。', '關著的 AI {c}': '閉じている AI {c}', '跟原本一樣，沒有改。': '元と同じです。変更していません。', '存好了。': '保存しました。', '設好了。': '設定しました。', '設定排程': 'スケジュールを設定', '再同意一次這個排程': 'このスケジュールにもう一度同意', '停掉了。': '停止しました。', '全部接著跑了。': 'すべて再開しました。', '讓全部排程接著跑': 'すべてのスケジュールを再開', '分鐘要 5 到 240，次數要 1 到 5。': '分は 5～240、回数は 1～5 です。', '先寫提醒的話，才能自動送。': '先にリマインダーの文を書いてください。そのあと自動で送れます。', '寫成 09:00 這樣，最多 8 個，用頓號或逗號分開。': '09:00 の形で、8 つまで、読点かコンマで区切ってください。' },
    ko: { '這是舊版設的，還沒有你的指紋': '이전 버전에서 설정한 것이라 아직 지문 확인이 없습니다', '內容跟你同意的那一版不同': '내용이 동의한 버전과 다릅니다', '你的指紋簽章對不上': '지문 서명이 맞지 않습니다', '你的同意滿 30 天了': '동의한 지 30일이 되었습니다', '這個已經停掉過': '이전에 중지한 항목입니다', '找不到要送的那個檔案': '보낼 파일을 찾을 수 없습니다', '那個檔案讀不了': '그 파일을 읽을 수 없습니다', '那個檔案的名字不能用': '그 파일 이름은 쓸 수 없습니다', '它的額度用完了，恢復後送一次': '사용량 한도에 도달했습니다. 회복되면 한 번 보냅니다', '它還在忙，忙完就送': '아직 작업 중입니다. 끝나면 보냅니다', '它在排隊等位子': '빈자리를 기다리는 중입니다', '它正在打開': '여는 중입니다', '它沒開著，打開後就送': '열려 있지 않습니다. 열리면 보냅니다', 'AIB 正在換版，等一下就送': 'AIB 버전을 바꾸는 중입니다. 잠시 뒤 보냅니다', '寫不進硬碟，所以先不送(怕送兩次)': '디스크에 쓸 수 없어 보내지 않습니다(두 번 보낼 수 있어서)', '「BOT 串接」外掛關著，信送不出去': '「BOT 연결」 플러그인이 꺼져 있어 보낼 수 없습니다', '現在讀不到它的信箱': '지금 메일함을 읽을 수 없습니다', '現在讀不到它的資料': '지금 정보를 읽을 수 없습니다', '信放進去了，還沒送到': '편지를 넣었고 아직 전달되지 않았습니다', '信送到了，等它回': '편지가 도착했습니다. 답을 기다립니다', '做完了': '완료', '試跑:只記錄，沒有送': '시험 실행: 기록만 하고 보내지 않음', '中途額度用完，後來接著做了': '중간에 한도에 걸렸고 나중에 이어서 했습니다', '送到了，沒看到它做完': '보냈지만 끝나는 것은 확인하지 못했습니다', '送了 3 次，都遇到額度用完': '3번 보냈지만 매번 한도에 걸렸습니다', '信沒送成': '편지를 보내지 못했습니다', '信送到了，它一直沒回': '편지는 도착했지만 답이 없습니다', '找不到這位 AI': '이 AI를 찾을 수 없습니다', '它的模式收不了字': '이 모드는 글을 받을 수 없습니다', '這句話的格式不能送': '이 문장 형식은 보낼 수 없습니다', '它還沒有對話可以放信': '아직 편지를 넣을 대화가 없습니다', '管主機的 AI 不接排程': '호스트를 관리하는 AI는 예약을 받지 않습니다', '現在的畫面是自己換過的，只送給一般權限的 AI': '직접 바꾼 화면을 쓰는 중이라 일반 권한 AI에게만 보냅니다', '沒做({c})': '실행 안 됨({c})', '最短 5 分鐘，最長 24 小時。': '5분에서 24시간 사이여야 합니다.', '時間或星期不對，再選一次。': '시간이나 요일이 맞지 않습니다. 다시 고르세요.', '先寫要它做什麼，最多 2000 個字。': '할 일을 먼저 쓰세요. 최대 2000자입니다.', '排程滿了，先停掉一個。': '예약이 가득 찼습니다. 먼저 하나를 중지하세요.', '找不到這位 AI。': '이 AI를 찾을 수 없습니다.', '管主機的 AI 不接排程。': '호스트를 관리하는 AI는 예약을 받지 않습니다.', '這個排程已經不在了。': '이 예약은 이제 없습니다.', 'AIB 讀不到排程清單，什麼都沒改。': 'AIB가 예약 목록을 읽을 수 없습니다. 아무것도 바꾸지 않았습니다.', '這台電腦現在不能驗證是不是你本人，所以不能新增、修改或繼續。': '이 컴퓨터에서 지금 본인 확인을 할 수 없어 추가, 수정, 재개를 할 수 없습니다.', '只有這台 AIB 自己的畫面能改排程。': '이 AIB의 화면에서만 예약을 바꿀 수 있습니다.', '「AIB 排程」外掛關著。': '「AIB 예약」 플러그인이 꺼져 있습니다.', '設定剛被別處改過，已經重讀，請再存一次。': '설정이 다른 곳에서 바뀌어 다시 읽었습니다. 한 번 더 저장하세요.', '這個值不能用。': '이 값은 쓸 수 없습니다.', '設定檔讀不到，沒有改。': '설정 파일을 읽을 수 없습니다. 바꾸지 않았습니다.', '只有這台 AIB 自己的畫面能改。': '이 AIB의 화면에서만 바꿀 수 있습니다.', '沒做成，什麼都沒改({c})。': '실패했습니다. 아무것도 바꾸지 않았습니다({c}).', '連不上 AIB，什麼都沒改。': 'AIB에 연결할 수 없습니다. 아무것도 바꾸지 않았습니다.', '一': '월', '二': '화', '三': '수', '四': '목', '五': '금', '六': '토', '日': '일', '{n} 分鐘': '{n}분', '{h} 小時 {m} 分鐘': '{h}시간 {m}분', '{h} 小時': '{h}시간', '{n} 天': '{n}일', '每週{d} {t}': '매주 {d} {t}', '、': ', ', '每天 {t}': '매일 {t}', '每 {x}': '{x}마다', '讀不到這台主機的時間': '이 호스트의 시간을 읽을 수 없습니다', '今天 {t}': '오늘 {t}', '明天 {t}': '내일 {t}', '{n} 天後 {t}': '{n}일 뒤 {t}', '馬上會排好': '곧 정해집니다', '馬上': '곧', '再 {x}': '{x} 뒤', '剛剛': '방금', '{x}前': '{x} 전', '全部先停中': '모두 일시 중지됨', '要你按指紋': '지문 확인 필요', '送不出去': '보낼 수 없음', '等額度': '사용량 대기 중', '它沒開著': '열려 있지 않음', '送到了，還在做': '보냈고 작업 중', '在等': '대기 중', '試跑:只記錄': '시험 실행: 기록만', '還沒跑過': '아직 실행 안 됨', '補做了': '보충 실행함', '不確定做完沒': '끝났는지 불확실', '上次沒做': '지난번 실행 안 됨', '到時間': '시간 됨', '送進去': '보냄', '做完這一輪': '이번 회차 완료', '還在做': '작업 중', '它現在收不了，等一下再送': '지금은 받을 수 없습니다. 잠시 뒤 보냅니다', '還沒到': '아직', '先選交給哪一位 AI。': '먼저 어느 AI에게 맡길지 고르세요.', '至少選一天。': '하루 이상 고르세요.', '最近 {n} 次': '최근 {n}회', '還沒有紀錄。': '아직 기록이 없습니다.', '什麼時候': '언제', '結果': '결과', '錯過 {n} 次，只補這一次': '{n}회 놓쳤고 이번 한 번만 보충', '「做完了」是說它那一輪好好結束，不代表做對了。': '「완료」는 그 회차가 정상적으로 끝났다는 뜻이며, 결과가 맞다는 뜻은 아닙니다.', '檔案 {f} 的內容': '파일 {f}의 내용', '時間到也不會送': '시간이 되어도 보내지 않습니다', '原因:{c}': '이유: {c}', '再同意一次，要按指紋': '다시 동의(지문)', '連續 {n} 次沒做成': '{n}회 연속으로 실행되지 않음', '排程不會自己幫你開 AI。看它是不是關著，或換一位做。': '예약은 AI를 대신 열지 않습니다. 닫혀 있는지 보거나 다른 AI로 바꾸세요.', '停掉這個排程？': '이 예약을 중지할까요?', '會從清單拿掉。想再用要重新設一次、按指紋。': '목록에서 빠집니다. 다시 쓰려면 새로 설정하고 지문으로 확인해야 합니다.', '停掉': '중지', '不要': '아니요', '送法:放一封信叫醒它': '방식: 편지를 넣어 깨움', '送法:直接打字給它': '방식: 직접 입력', '現在不會送': '지금은 보내지 않음', '下次:{x}': '다음: {x}', '你的同意還有 {n} 天': '동의 기간 {n}일 남음', '改': '수정', '收起紀錄': '기록 접기', '看紀錄': '기록 보기', '每 30 分鐘看一次大家的進度': '30분마다 모두의 진행 상황 보기', '看一次大家的進度，有卡住的列出來。': '모두의 진행 상황을 보고 막힌 것을 적어 주세요.', '每天早上整理昨天做了什麼': '매일 아침 어제 한 일 정리', '把昨天做完的整理成三行。': '어제 끝낸 일을 세 줄로 정리해 주세요.', '每週一列出這週要做的': '매주 월요일 이번 주 할 일 정리', '列出這週要做的事，最急的放前面。': '이번 주에 할 일을 급한 순서대로 적어 주세요.', '每隔一段': '일정 간격', '每天': '매일', '每週': '매주', '改這個排程': '이 예약 수정', '新增排程': '예약 추가', '不改了，回清單': '그만두고 목록으로', '交給誰': '누구에게 맡길지', '選一位 AI': 'AI 선택', '它已經有一個排程，存了會換成這一個。一位 AI 只能有一個。': '이미 예약이 있습니다. 저장하면 이것으로 바뀝니다. AI 하나에 하나만 가능합니다.', '會放一封信到它的對話，再叫醒它。': '대화에 편지를 넣고 깨웁니다.', '會直接打字給它，跟你自己打字一樣。它在忙就等它忙完。': '직접 입력하는 것과 똑같이 입력합니다. 바쁘면 끝날 때까지 기다립니다.', '要它做什麼': '할 일', '例:看一次大家的進度，有卡住的列出來。': '예: 모두의 진행 상황을 보고 막힌 것을 적어 주세요.', '多久一次': '얼마나 자주', '單位': '단위', '分鐘': '분', '小時': '시간', '星期{d}': '{d}요일', '幾點': '몇 시에', '時間照 AIB 那台主機的時鐘。夏令時間換日那天也只跑一次。': '시간은 AIB가 실행되는 호스트의 시계를 따릅니다. 서머타임이 바뀌는 날에도 한 번만 실행됩니다.', '先試跑:時間到只記錄，不真的送': '먼저 시험 실행: 시간이 되면 기록만 하고 보내지 않음', '存起來，要按指紋': '저장(지문)', '開始排程，要按指紋': '시작(지문)', '同意一次管 30 天。停掉不用指紋。': '한 번 동의하면 30일 동안 유효합니다. 중지에는 지문이 필요 없습니다.', '卡住了，先送你寫好的提醒': '막히면 미리 쓴 알림 보내기', '一位 AI 太久沒動靜，AIB 會送你寫的這句話。它在忙就等它忙完。這是「卡住提醒」的設定，跟左下「外掛」裡是同一份。': 'AI가 오래 조용하면 미리 쓴 한마디를 AIB가 보냅니다. 바쁘면 끝날 때까지 기다립니다. 왼쪽 아래 「플러그인」의 「멈춤 알림」과 같은 설정입니다.', '自動送提醒': '알림 자동 보내기', '幾分鐘沒動靜算卡住': '몇 분 조용하면 막힌 것으로 볼지', '提醒的話': '알림 문구', '例:還在嗎？卡在哪一步？': '예: 아직 있나요? 어느 단계에서 막혔나요?', '同一次卡住最多提醒幾次': '한 번 막혔을 때 최대 알림 횟수', '存提醒設定': '알림 설정 저장', 'BOT 的固定醒來時間': 'BOT가 깨어나는 고정 시간', '這是「BOT 串接」外掛的設定:到了時間，每一位 BOT 都會收到一封叫醒的信。清空再存就停掉。': '「BOT 연결」 플러그인의 설정입니다. 시간이 되면 모든 BOT에게 깨우는 편지가 갑니다. 비우고 저장하면 중지됩니다.', '「BOT 串接」現在關著，所以不會送。': '「BOT 연결」이 지금 꺼져 있어 보내지 않습니다.', '幾點，最多 8 個': '시간, 최대 8개', '存醒來時間': '시간 저장', '排程': '예약', '讀取中…': '읽는 중…', '這版 AIB 還沒有排程': '이 버전의 AIB에는 아직 예약이 없습니다', '更新 AIB 以後再打開這一頁。': 'AIB를 업데이트한 뒤 이 페이지를 다시 여세요.', '「AIB 排程」外掛關著': '「AIB 예약」 플러그인이 꺼져 있습니다', '你以前設好的 {n} 個排程還留著，但現在不會送。到左下「外掛」打開才會再送，關著的這段時間不會補送。': '전에 설정한 예약 {n}개는 남아 있지만 지금은 보내지 않습니다. 왼쪽 아래 「플러그인」에서 켜면 다시 보내며, 꺼져 있던 동안의 것은 보충하지 않습니다.', '到左下「外掛」打開，才會跑排程。': '왼쪽 아래 「플러그인」에서 켜야 예약이 실행됩니다.', '再讀一次': '다시 읽기', '現在讀不到排程清單': '지금 예약 목록을 읽을 수 없습니다', '排程清單的檔案壞了，AIB 讀不懂': '예약 목록 파일이 손상되어 AIB가 읽을 수 없습니다', '為了安全，現在一個都不會送，檔案也原樣留著沒有動。請找人看這台主機上的 seat_ticks.json。': '안전을 위해 지금은 하나도 보내지 않으며 파일도 그대로 두었습니다. 이 호스트의 seat_ticks.json을 확인해 달라고 하세요.', '這台電腦還不能新增排程': '이 컴퓨터에서는 아직 예약을 추가할 수 없습니다', '排程要你本人用指紋簽名，AIB 每次送之前都會核對。這台電腦還沒有能簽名的鑰匙，所以不能新增、修改，也不會送。看和停掉都可以。': '예약은 본인의 지문으로 서명하고 AIB가 보낼 때마다 확인합니다. 이 컴퓨터에는 아직 서명할 수 있는 키가 없어 추가, 수정, 전송을 할 수 없습니다. 보기와 중지는 됩니다.', '全部先停了': '모두 일시 중지했습니다', '清單都還在，時間到也不會送。停的這段時間不會補送。': '목록은 그대로지만 시간이 되어도 보내지 않습니다. 멈춘 동안의 것은 보충하지 않습니다.', '全部繼續，要按指紋': '모두 재개(지문)', '時間到了，AIB 會替你對一位 AI 說一句話，再告訴你它有沒有做完。': '시간이 되면 AIB가 대신 AI에게 한마디를 전하고, 끝냈는지 알려 줍니다.', '從一個例子開始': '예시로 시작', '點一下就填好，還可以改': '누르면 채워지고, 수정할 수 있습니다', '{n} 個排程': '예약 {n}개', '全部先停': '모두 일시 중지', '電腦睡著或 AIB 沒開的時候都不會跑。醒來後，錯過的只補一次。': '컴퓨터가 잠자거나 AIB가 꺼져 있으면 실행되지 않습니다. 이후 놓친 것은 한 번만 보충합니다.', '關著的 AI {c}': '닫힌 AI {c}', '跟原本一樣，沒有改。': '전과 같습니다. 바꾸지 않았습니다.', '存好了。': '저장했습니다.', '設好了。': '설정했습니다.', '設定排程': '예약 설정', '再同意一次這個排程': '이 예약에 다시 동의', '停掉了。': '중지했습니다.', '全部接著跑了。': '모두 다시 실행됩니다.', '讓全部排程接著跑': '모든 예약 재개', '分鐘要 5 到 240，次數要 1 到 5。': '분은 5~240, 횟수는 1~5여야 합니다.', '先寫提醒的話，才能自動送。': '알림 문구를 먼저 써야 자동으로 보낼 수 있습니다.', '寫成 09:00 這樣，最多 8 個，用頓號或逗號分開。': '09:00처럼 쓰고, 최대 8개를 쉼표로 구분하세요.' },
  };
  const lg = () => { const l = typeof document === 'object' && document.documentElement ? String(document.documentElement.lang || '').toLowerCase() : ''; return /^ja/.test(l) ? 'ja' : /^ko/.test(l) ? 'ko' : /^en/.test(l) ? 'en' : ''; };
  const tr = (s, v) => { const T = TR[lg()], o = (T && T[s]) || s; return v ? o.replace(/\{(\w+)\}/g, (m, k) => (k in v ? String(v[k]) : m)) : o; };
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

  /* ---------- aibd 的代碼 → 白話 ---------- */
  // 現在不會送的原因(not_sent);第二格 1 = 再按一次指紋就好
  const HELD = {
    unsigned_not_sent: ['這是舊版設的，還沒有你的指紋', 1], changed_since_approved: ['內容跟你同意的那一版不同', 1], bad_signature: ['你的指紋簽章對不上', 1],
    expired: ['你的同意滿 30 天了', 1], revoked: ['這個已經停掉過', 1], file_missing: ['找不到要送的那個檔案', 0], file_bad: ['那個檔案讀不了', 0], file_name: ['那個檔案的名字不能用', 0],
  };
  // 時間到了，為什麼還沒送(waits)
  const WAITS = {
    account_limit: '它的額度用完了，恢復後送一次', seat_in_turn: '它還在忙，忙完就送', seat_input_busy: '它還在忙，忙完就送', seat_queued: '它在排隊等位子', seat_starting: '它正在打開',
    seat_not_running: '它沒開著，打開後就送', seat_swapping: 'AIB 正在換版，等一下就送', round_not_written: '寫不進硬碟，所以先不送(怕送兩次)', bot_plugin_off: '「BOT 串接」外掛關著，信送不出去',
    letters_not_read: '現在讀不到它的信箱', seat_not_read: '現在讀不到它的資料', letter_queued: '信放進去了，還沒送到', letter_open: '信送到了，等它回',
  };
  // 上一次怎麼了(last、hist 的 end):[字, 樣子] y 好了 / w 不確定、等 / x 沒做
  const ENDS = {
    sent: ['做完了', 'y'], planned: ['試跑:只記錄，沒有送', 'y'], went_on: ['中途額度用完，後來接著做了', 'y'], end_unknown: ['送到了，沒看到它做完', 'w'],
    account_limit_again: ['送了 3 次，都遇到額度用完', 'x'], letter_failed: ['信沒送成', 'x'], letter_not_answered: ['信送到了，它一直沒回', 'x'], seat_not_found: ['找不到這位 AI', 'x'],
    seat_mode_takes_no_input: ['它的模式收不了字', 'x'], seat_takes_no_input: ['它的模式收不了字', 'x'], text_refused: ['這句話的格式不能送', 'x'], bot_no_conversation: ['它還沒有對話可以放信', 'x'],
    host_seat_no_tick: ['管主機的 AI 不接排程', 'x'], user_page_serves_safe_only: ['現在的畫面是自己換過的，只送給一般權限的 AI', 'x'],
  };
  const endOf = (c) => { if (ENDS[c]) return [tr(ENDS[c][0]), ENDS[c][1]]; if (HELD[c]) return [tr(HELD[c][0]), 'x']; return [tr('沒做({c})', { c: String(c || '') }), 'x']; };
  const ERR = {
    every_min_out_of_range: '最短 5 分鐘，最長 24 小時。', daily_time: '時間或星期不對，再選一次。', text_length: '先寫要它做什麼，最多 2000 個字。', too_many: '排程滿了，先停掉一個。', too_many_ticks: '排程滿了，先停掉一個。',
    seat_not_found: '找不到這位 AI。', host_seat_no_tick: '管主機的 AI 不接排程。', no_tick: '這個排程已經不在了。', list_unreadable: 'AIB 讀不到排程清單，什麼都沒改。',
    owner_check_unavailable: '這台電腦現在不能驗證是不是你本人，所以不能新增、修改或繼續。', seat_tick_built_in_page_only: '只有這台 AIB 自己的畫面能改排程。', plugin_off: '「AIB 排程」外掛關著。',
    revision_conflict: '設定剛被別處改過，已經重讀，請再存一次。', bad_plugin_setting: '這個值不能用。', store_unreadable: '設定檔讀不到，沒有改。', page_only: '只有這台 AIB 自己的畫面能改。',
  };
  const errOf = (e) => {
    const own = typeof window === 'object' && window.r40owner && window.r40owner.said ? window.r40owner.said(e) : '';
    const c = String((e && e.code) || '');
    return own || (ERR[c] ? tr(ERR[c]) : c ? tr('沒做成，什麼都沒改({c})。', { c: c.slice(0, 60) }) : tr('連不上 AIB，什麼都沒改。'));
  };

  /* ---------- 時間的說法 ---------- */
  const DOW = ['一', '二', '三', '四', '五', '六', '日'];
  const howLong = (s) => { const m = Math.max(1, Math.round(s / 60)); if (m < 60) return tr('{n} 分鐘', { n: m }); const h = Math.floor(m / 60), r = m % 60; if (h < 48) return r ? tr('{h} 小時 {m} 分鐘', { h, m: r }) : tr('{h} 小時', { h }); return tr('{n} 天', { n: Math.round(h / 24) }); };
  const often = (t) => (t.daily ? (t.days ? tr('每週{d} {t}', { d: [...String(t.days)].map((c) => tr(DOW[+c - 1] || '')).join(tr('、')), t: t.daily }) : tr('每天 {t}', { t: t.daily })) : tr('每 {x}', { x: howLong(t.every_min * 60) }));
  function nextOf(t, now) {
    if (t.daily) { const d = t.next_in_days; if (d == null) return tr('讀不到這台主機的時間'); return d === 0 ? tr('今天 {t}', { t: t.daily }) : d === 1 ? tr('明天 {t}', { t: t.daily }) : tr('{n} 天後 {t}', { n: d, t: t.daily }); }
    if (!t.next_at) return tr('馬上會排好');
    const s = t.next_at - now; return s <= 60 ? tr('馬上') : tr('再 {x}', { x: howLong(s) });
  }
  const ago = (at, now) => { const s = now - at; return s < 90 ? tr('剛剛') : tr('{x}前', { x: howLong(s) }); };

  /* 一張卡現在的樣子:{t 字, lv 等級(左欄用 shell 的 lv), c 顏色} */
  function stateOf(t, L) {
    if (L.paused) return { t: tr('全部先停中'), lv: 'idle', c: 'dim' };
    if (t.not_sent) return HELD[t.not_sent] && HELD[t.not_sent][1] ? { t: tr('要你按指紋'), lv: 'you', c: 'yo' } : { t: tr('送不出去'), lv: 'red', c: 'no' };
    if (t.waits === 'account_limit') return { t: tr('等額度'), lv: 'look', c: 'yo' };
    if (t.waits === 'seat_not_running') return { t: tr('它沒開著'), lv: 'red', c: 'no' };
    if (t.handed_at) return { t: tr('送到了，還在做'), lv: 'go', c: 'yo' };
    if (t.waits) return { t: tr('在等'), lv: 'look', c: 'yo' };
    if (t.record_only) return { t: tr('試跑:只記錄'), lv: 'idle', c: 'dim' };
    if (!t.last) return { t: tr('還沒跑過'), lv: 'idle', c: 'dim' };
    const e = endOf(t.last)[1];
    return e === 'y' ? { t: t.last_missed ? tr('補做了') : tr('做完了'), lv: 'ok', c: 'ok' } : e === 'w' ? { t: tr('不確定做完沒'), lv: 'look', c: 'yo' } : { t: tr('上次沒做'), lv: 'red', c: 'no' };
  }
  /* 三個圈:到時間、送進去、真的做完。y 好了 w 在等 x 沒成 */
  function rings(t, now) {
    const miss = (n) => (n ? tr('錯過 {n} 次，只補這一次', { n }) : '');
    if (t.handed_at) return [['y', '到時間', miss(t.missed)], ['y', '送進去', ago(t.handed_at, now)], ['w', '做完這一輪', t.waits && t.waits !== 'seat_in_turn' ? tr(WAITS[t.waits] || '在等') : tr('還在做')]];
    if (t.waits) return [['y', '到時間', miss(t.missed)], ['w', '送進去', WAITS[t.waits] ? tr(WAITS[t.waits]) : tr('它現在收不了，等一下再送')], ['', '做完這一輪', '']];
    if (!t.last) return [['', '到時間', tr('還沒到')], ['', '送進去', ''], ['', '做完這一輪', '']];
    const [w, k] = endOf(t.last), when = t.last_at ? ago(t.last_at, now) : '';
    if (k === 'y') return [['y', '到時間', miss(t.last_missed)], ['y', '送進去', ''], ['y', '做完這一輪', when + (t.last === 'sent' ? '' : ' · ' + w)]];
    if (k === 'w') return [['y', '到時間', miss(t.last_missed)], ['y', '送進去', ''], ['w', '做完這一輪', w]];
    return [['y', '到時間', miss(t.last_missed)], ['x', '送進去', w], ['', '做完這一輪', when]];
  }

  /* ---------- 表單 ---------- */
  const F0 = () => ({ seat: '', old: '', text: '', file: '', kind: 'every', num: '30', unit: 'm', at: '09:00', days: '1', rec: false, err: '' });
  const formOf = (t) => Object.assign(F0(), {
    seat: t.seat_id, old: t.seat_id, text: t.text || '', file: t.file || '', rec: t.record_only === true, kind: t.daily ? (t.days ? 'week' : 'day') : 'every',
    num: String(!t.daily && t.every_min % 60 === 0 ? t.every_min / 60 : t.every_min), unit: !t.daily && t.every_min % 60 === 0 ? 'h' : 'm', at: t.daily || '09:00', days: t.days || '1',
  });
  // 送給 aibd 的那一份;不合用 ⇒ {err: 句}。範圍 aibd 會再查一次
  function bodyOf(f) {
    if (!f.seat) return { err: '先選交給哪一位 AI。' };
    const b = { seat_id: f.seat };
    if (f.file) b.file = f.file;
    else { const s = String(f.text || ''), n = [...s.trim()].length; if (!n || n > 2000) return { err: '先寫要它做什麼，最多 2000 個字。' }; b.text = s; }
    if (f.kind === 'every') {
      const n = String(f.num).trim(), m = /^\d{1,4}$/.test(n) ? +n * (f.unit === 'h' ? 60 : 1) : 0;
      if (m < 5 || m > 1440) return { err: '最短 5 分鐘，最長 24 小時。' };
      b.every_min = m;
    } else {
      if (!/^([01]\d|2[0-3]):[0-5]\d$/.test(f.at)) return { err: '時間或星期不對，再選一次。' };
      b.daily = f.at;
      if (f.kind === 'week') { const d = [...new Set(String(f.days))].filter((c) => /[1-7]/.test(c)).sort().join(''); if (!d) return { err: '至少選一天。' }; if (d.length < 7) b.days = d; }
    }
    if (f.rec) b.record_only = true;
    return { b };
  }
  const againOf = (t) => bodyOf(formOf(t));
  // BOT 醒來時間:「9:00、18:30」⇒ 「09:00,18:30」;不合用 ⇒ null
  function wakeOf(s) {
    const L = String(s || '').split(/[\s,、，;；]+/).filter(Boolean).map((x) => x.replace(/：/g, ':').replace(/^(\d):/, '0$1:'));
    return L.length <= 8 && L.every((x) => /^([01]\d|2[0-3]):[0-5]\d$/.test(x)) ? [...new Set(L)].sort().join(',') : null;
  }

  /* ---------- 畫 ---------- */
  const btn = (a, t, c, x) => `<button type="button" class="${c || 's'}" data-r40s="${a}"${x || ''}>${esc(t)}</button>`;
  const HM = { y: '✓', x: '✕', w: '…' };
  function hist(t) {
    const H = (Array.isArray(t.hist) ? t.hist : []).slice(-8); if (!H.length) return '';
    const E = H.map((h) => endOf(h.end));
    return `<span class="hs" role="img" aria-label="${esc(tr('最近 {n} 次', { n: H.length }) + ':' + E.map((e) => e[0]).join(tr('、')))}">${E.map((e) => `<i class="${e[1]}" aria-hidden="true">${HM[e[1]]}</i>`).join('')}</span>`;
  }
  function log(t, now) {
    const H = (Array.isArray(t.hist) ? t.hist : []).slice().reverse(); if (!H.length) return `<p class="dim">${esc(tr('還沒有紀錄。'))}</p>`;
    return `<table class="tb"><tr><th>${esc(tr('什麼時候'))}</th><th>${esc(tr('結果'))}</th></tr>${H.map((h) => `<tr><td>${esc(ago(h.at, now))}</td><td>${esc(endOf(h.end)[0])}${h.missed ? ' · ' + esc(tr('錯過 {n} 次，只補這一次', { n: h.missed })) : ''}</td></tr>`).join('')}</table>`
      + `<p class="dim sm">${esc(tr('「做完了」是說它那一輪好好結束，不代表做對了。'))}</p>`;
  }
  function card(t, st, now) {
    const s = stateOf(t, st.L), who = st.name(t.seat_id), bot = st.bot(t.seat_id), id = ` data-seat="${esc(t.seat_id)}"`, see = st.see === t.seat_id, held = t.not_sent && HELD[t.not_sent];
    const say = t.file ? tr('檔案 {f} 的內容', { f: t.file }) : t.text;
    let box = '';
    if (t.not_sent) box = `<div class="nb ${held && held[1] ? 'y' : 'r'}"><b>${esc(tr('時間到也不會送'))}</b><p>${esc(held ? tr(held[0]) : tr('原因:{c}', { c: t.not_sent }))}</p>${held && held[1] ? btn('again', tr('再同意一次，要按指紋'), 'go', id) : ''}</div>`;
    else if (t.stuck >= 3) box = `<div class="nb r"><b>${esc(tr('連續 {n} 次沒做成', { n: t.stuck }))}</b><p>${esc(tr('排程不會自己幫你開 AI。看它是不是關著，或換一位做。'))}</p></div>`;
    const days = t.until ? Math.ceil((t.until - now) / 86400) : null;
    const ask = st.ask === t.seat_id ? `<div class="nb y" role="alertdialog" aria-label="${esc(tr('停掉這個排程？'))}"><b>${esc(tr('停掉這個排程？'))}</b><p>${esc(tr('會從清單拿掉。想再用要重新設一次、按指紋。'))}</p><div class="bt">${btn('stopyes', tr('停掉'), 's bad', id)}${btn('stopno', tr('不要'), 's', id)}</div></div>` : '';
    return `<article class="job${st.L.paused || t.not_sent ? ' off' : ''}${st.at === t.seat_id ? ' sel' : ''}" data-r40sj="${esc(t.seat_id)}"><div class="j1"><div><b class="t">${esc(say)}</b><span class="wh">${esc(who)} · ${esc(often(t))}<br><span class="via">${esc(bot ? tr('送法:放一封信叫醒它') : tr('送法:直接打字給它'))}</span></span></div><b class="${s.c}">${esc(s.t)}</b></div>`
      + `<div class="trk">${rings(t, now).map((r) => `<div class="${r[0]}"><i aria-hidden="true">${HM[r[0]] || ''}</i>${esc(tr(r[1]))}<small>${esc(r[2])}</small></div>`).join('')}</div>${box}${ask}`
      + `<div class="ft"><span>${esc(st.L.paused || t.not_sent ? tr('現在不會送') : tr('下次:{x}', { x: nextOf(t, now) }))}${days != null && days <= 7 && days > 0 ? ' · ' + esc(tr('你的同意還有 {n} 天', { n: days })) : ''}<br>${hist(t)}</span>`
      + `${btn('edit', tr('改'), 's', id + (st.L.can_sign === false ? ' disabled' : ''))}${btn('stop', tr('停掉'), 's bad', id)}${btn('see', see ? tr('收起紀錄') : tr('看紀錄'), 's', id + ` aria-expanded="${see}"`)}</div>${see ? log(t, now) : ''}</article>`;
  }
  const EX = [['每 30 分鐘看一次大家的進度', '看一次大家的進度，有卡住的列出來。', 'every'], ['每天早上整理昨天做了什麼', '把昨天做完的整理成三行。', 'day'], ['每週一列出這週要做的', '列出這週要做的事，最急的放前面。', 'week']];
  function formHtml(st) {
    const f = st.form, seats = st.seats(), has = f.seat && f.seat !== f.old && st.L.ticks.some((t) => t.seat_id === f.seat), K = [['every', '每隔一段'], ['day', '每天'], ['week', '每週']];
    if (f.seat && !seats.some((s) => s.id === f.seat)) seats.unshift({ id: f.seat, n: st.name(f.seat) });
    return `<form class="fm" data-r40sform><div class="top"><h2>${esc(tr(f.old ? '改這個排程' : '新增排程'))}</h2>${btn('fx', tr('不改了，回清單'))}</div>`
      + `<h3><label for="r40sw">${esc(tr('交給誰'))}</label></h3><select id="r40sw" class="in" data-r40sf="seat"${f.old ? ' disabled' : ''}><option value="">${esc(tr('選一位 AI'))}</option>${seats.map((s) => `<option value="${esc(s.id)}"${s.id === f.seat ? ' selected' : ''}>${esc(s.n)}${s.bot ? ' · BOT' : ''}</option>`).join('')}</select>`
      + `<p class="dim sm">${esc(has ? tr('它已經有一個排程，存了會換成這一個。一位 AI 只能有一個。') : f.seat && st.bot(f.seat) ? tr('會放一封信到它的對話，再叫醒它。') : tr('會直接打字給它，跟你自己打字一樣。它在忙就等它忙完。'))}</p>`
      + `<h3><label for="r40st">${esc(tr('要它做什麼'))}</label></h3>${f.file ? `<p>${esc(tr('檔案 {f} 的內容', { f: f.file }))}</p>` : `<textarea id="r40st" rows="3" data-r40sf="text" placeholder="${esc(tr('例:看一次大家的進度，有卡住的列出來。'))}">${esc(f.text)}</textarea>`}`
      + `<h3>${esc(tr('多久一次'))}</h3><div class="tl" role="group" aria-label="${esc(tr('多久一次'))}">${K.map((k) => `<button type="button" data-r40s="kind" data-v="${k[0]}" aria-pressed="${f.kind === k[0]}"><b>${esc(tr(k[1]))}</b></button>`).join('')}</div>`
      + `<div class="ln">${f.kind === 'every'
        ? `<input type="number" id="r40sn" min="1" max="1440" data-r40sf="num" value="${esc(f.num)}" aria-label="${esc(tr('多久一次'))}"> <select class="in" id="r40su" data-r40sf="unit" aria-label="${esc(tr('單位'))}"><option value="m"${f.unit === 'm' ? ' selected' : ''}>${esc(tr('分鐘'))}</option><option value="h"${f.unit === 'h' ? ' selected' : ''}>${esc(tr('小時'))}</option></select>`
        : `${f.kind === 'week' ? DOW.map((d, i) => `<button type="button" class="d" data-r40s="day" data-v="${i + 1}" aria-pressed="${f.days.includes(String(i + 1))}" aria-label="${esc(tr('星期{d}', { d: tr(d) }))}">${esc(tr(d))}</button>`).join('') : ''}<input type="time" id="r40sa" data-r40sf="at" value="${esc(f.at)}" aria-label="${esc(tr('幾點'))}">`}</div>`
      + `${f.kind === 'every' ? '' : `<p class="dim sm">${esc(tr('時間照 AIB 那台主機的時鐘。夏令時間換日那天也只跑一次。'))}</p>`}`
      + `<label class="ck"><input type="checkbox" id="r40sr" data-r40sf="rec"${f.rec ? ' checked' : ''}> ${esc(tr('先試跑:時間到只記錄，不真的送'))}</label>`
      + `${f.err ? `<p class="no" role="alert">${esc(f.err)}</p>` : ''}<div class="bt">${btn('save', tr(f.old ? '存起來，要按指紋' : '開始排程，要按指紋'), 'go', st.busy ? ' disabled' : '')}<span class="dim sm">${esc(tr('同意一次管 30 天。停掉不用指紋。'))}</span></div></form>`;
  }
  // 卡住提醒的三格(外掛 stuck-alert 的設定，同「外掛」面板那一份)
  function remindHtml(st) {
    const R = st.rem; if (!R || !R.v) return '';
    const v = Object.assign({}, R.v, R.f || {});
    return `<section class="rem"><h3>${esc(tr('卡住了，先送你寫好的提醒'))}</h3><p class="dim sm">${esc(tr('一位 AI 太久沒動靜，AIB 會送你寫的這句話。它在忙就等它忙完。這是「卡住提醒」的設定，跟左下「外掛」裡是同一份。'))}</p>`
      + `<label class="ck"><input type="checkbox" data-r40sr="auto_remind"${v.auto_remind ? ' checked' : ''}> ${esc(tr('自動送提醒'))}</label>`
      + `<div class="sset"><label><span>${esc(tr('幾分鐘沒動靜算卡住'))}</span><input type="number" min="5" max="240" data-r40sr="minutes" value="${esc(v.minutes)}"></label><label><span>${esc(tr('提醒的話'))}</span><input type="text" data-r40sr="remind_text" value="${esc(v.remind_text)}" placeholder="${esc(tr('例:還在嗎？卡在哪一步？'))}"></label><label><span>${esc(tr('同一次卡住最多提醒幾次'))}</span><input type="number" min="1" max="5" data-r40sr="remind_times" value="${esc(v.remind_times)}"></label></div>`
      + `<div class="bt">${btn('remsave', tr('存提醒設定'), 's', R.busy ? ' disabled' : '')}${R.say ? `<span class="${R.bad ? 'no' : 'ok'}" role="status">${esc(R.say)}</span>` : ''}</div></section>`;
  }
  // 「BOT 串接」裡已經設好的固定醒來時間:看得到、改得到、清掉就停
  function wakeHtml(st) {
    const W = st.wake; if (!W || W.v == null) return '';
    const cur = W.v ? W.v.split(',').join(tr('、')) : '';
    return `<section class="rem"><h3>${esc(tr('BOT 的固定醒來時間'))}</h3><p class="dim sm">${esc(tr('這是「BOT 串接」外掛的設定:到了時間，每一位 BOT 都會收到一封叫醒的信。清空再存就停掉。'))}${W.on ? '' : ' ' + esc(tr('「BOT 串接」現在關著，所以不會送。'))}</p>`
      + `<div class="sset"><label><span>${esc(tr('幾點，最多 8 個'))}</span><input type="text" data-r40sk value="${esc(W.f != null ? W.f : cur)}" placeholder="09:00${esc(tr('、'))}18:00"></label></div>`
      + `<div class="bt">${btn('wakesave', tr('存醒來時間'), 's', W.busy ? ' disabled' : '')}${W.say ? `<span class="${W.bad ? 'no' : 'ok'}" role="status">${esc(W.say)}</span>` : ''}</div></section>`;
  }
  // 整頁。st = {mode, L, form, see, ask, at, say, bad, busy, name(id), bot(id), seats(), rem, wake}
  function page(st, now) {
    const head = (sub, b) => `<div class="top"><div><h2>${esc(tr('排程'))}</h2>${sub ? `<span class="dim">${esc(sub)}</span>` : ''}</div>${b ? `<div class="bt">${b}</div>` : ''}</div>`;
    const say = st.say ? `<p class="${st.bad ? 'no' : 'ok'}" role="${st.bad ? 'alert' : 'status'}">${esc(st.say)}</p>` : '';
    const box = (c, t, p, b) => `<div class="nb ${c}"${c === 'r' ? ' role="alert"' : ''}><b>${esc(t)}</b>${p ? `<p>${esc(p)}</p>` : ''}${b || ''}</div>`;
    if (st.mode === 'load') return head('') + `<p class="dim">${esc(tr('讀取中…'))}</p>`;
    if (st.mode === 'old') return head('') + box('y', tr('這版 AIB 還沒有排程'), tr('更新 AIB 以後再打開這一頁。'));
    if (st.mode === 'off') return head('') + box('y', tr('「AIB 排程」外掛關著'), st.kept ? tr('你以前設好的 {n} 個排程還留著，但現在不會送。到左下「外掛」打開才會再送，關著的這段時間不會補送。', { n: st.kept }) : tr('到左下「外掛」打開，才會跑排程。'), btn('reread', tr('再讀一次'))) + remindHtml(st) + wakeHtml(st);
    if (st.mode === 'err') return head('') + box('r', tr('現在讀不到排程清單'), st.why || '', btn('reread', tr('再讀一次'), 'go'));
    if (st.form) return formHtml(st);
    const L = st.L, T = L.ticks, nokey = L.can_sign === false;
    let b = say;
    if (L.unreadable) return head('') + say + box('r', tr('排程清單的檔案壞了，AIB 讀不懂'), tr('為了安全，現在一個都不會送，檔案也原樣留著沒有動。請找人看這台主機上的 seat_ticks.json。'), btn('reread', tr('再讀一次'), 'go')) + remindHtml(st) + wakeHtml(st);
    if (nokey) b += box('y', tr('這台電腦還不能新增排程'), tr('排程要你本人用指紋簽名，AIB 每次送之前都會核對。這台電腦還沒有能簽名的鑰匙，所以不能新增、修改，也不會送。看和停掉都可以。'));
    if (L.paused && T.length) b += box('y', tr('全部先停了'), tr('清單都還在，時間到也不會送。停的這段時間不會補送。'), btn('allon', tr('全部繼續，要按指紋'), 'go', st.busy || nokey ? ' disabled' : ''));
    const add = btn('new', '+ ' + tr('新增排程'), 'go', nokey ? ' disabled' : '');
    if (!T.length) return head('') + b + `<p>${esc(tr('時間到了，AIB 會替你對一位 AI 說一句話，再告訴你它有沒有做完。'))}</p>${nokey ? '' : `<h3>${esc(tr('從一個例子開始'))}</h3><div class="tl">${EX.map((p, i) => `<button type="button" data-r40s="ex" data-v="${i}"><b>${esc(tr(p[0]))}</b><small>${esc(tr('點一下就填好，還可以改'))}</small></button>`).join('')}</div>`}<div class="bt">${add}</div>` + remindHtml(st) + wakeHtml(st);
    return head(tr('{n} 個排程', { n: T.length }), (L.paused ? '' : btn('alloff', tr('全部先停'), 's', st.busy ? ' disabled' : '')) + add) + b + T.map((t) => card(t, st, now)).join('')
      + `<p class="dim sm">${esc(tr('電腦睡著或 AIB 沒開的時候都不會跑。醒來後，錯過的只補一次。'))}</p>` + remindHtml(st) + wakeHtml(st);
  }
  const pure = { TR, tr, howLong, often, nextOf, ago, stateOf, rings, endOf, bodyOf, formOf, againOf, wakeOf, page, F0, HELD, WAITS, ENDS, ERR };
  if (typeof module === 'object' && module.exports) { module.exports = pure; return; }

  /* ---------- 接上外框 ---------- */
  if (typeof TBI !== 'object' || !TBI || !TBI.sched || !window.r40owner) return; // eslint-disable-line no-undef
  const ACT = (type, body, what, more) => window.r40owner.act(type, body || {}, what || '', more || []);
  const opens = () => (typeof S === 'object' && S && Array.isArray(S.open) ? S.open : []); // eslint-disable-line no-undef
  const code5 = (id) => String(id || '').replace(/^seat_/, '').slice(0, 5);
  const isBot = (a) => !!(a && window.r40bot && window.r40bot.isBot && window.r40bot.isBot(a.brand));
  const seatOf = (id) => opens().find((o) => (window.R40_FULL || {})[o.code] === id);
  const st = {
    mode: 'load', L: { ticks: [], paused: false }, kept: 0, why: '', form: null, see: '', ask: '', at: '', say: '', bad: false, busy: false, rem: null, wake: null,
    name: (id) => { const a = seatOf(id); return a ? a.n + ' ' + code5(id) : tr('關著的 AI {c}', { c: code5(id) }); },
    bot: (id) => isBot(seatOf(id)),
    seats: () => opens().map((o) => ({ id: (window.R40_FULL || {})[o.code], n: o.n + ' ' + o.code, bot: isBot(o) })).filter((x) => x.id),
  };
  const nowS = () => Math.floor(Date.now() / 1000);
  const box = () => document.querySelector('#app .r40sched');
  const inner = () => page(st, nowS());
  function paint() {
    const b = box(); if (!b) return;
    const h = inner(); if (b.__h === h) return;
    const a = document.activeElement, id = a && b.contains(a) ? a.id : '', sel = id && typeof a.selectionStart === 'number' ? [a.selectionStart, a.selectionEnd] : null;
    b.innerHTML = h; b.__h = h;
    if (id) { const n = document.getElementById(id); if (n) { n.focus({ preventScroll: true }); if (sel) try { n.setSelectionRange(sel[0], sel[1]); } catch (e) { /* 數字、時間格沒有游標 */ } } }
  }
  // 左欄那一份只在清單真的變了才重畫(R15)
  let left = '';
  function sideDraw() {
    const k = JSON.stringify(st.L.ticks.map((t) => [t.seat_id, t.text, t.file, stateOf(t, st.L).t])) + st.mode;
    if (k === left) return; left = k;
    try { if (document.querySelector('#app .who') && typeof sdDraw === 'function') sdDraw(); } catch (e) { /* 左欄還沒畫:下次畫就對 */ } // eslint-disable-line no-undef
  }
  const show = () => { sideDraw(); paint(); };
  function take(r) { st.mode = 'ok'; st.L = { ticks: Array.isArray(r.ticks) ? r.ticks : [], paused: r.paused === true, unreadable: r.unreadable === true, can_sign: 'can_sign' in r ? r.can_sign !== false : st.L.can_sign }; if (st.see && !st.L.ticks.some((t) => t.seat_id === st.see)) st.see = ''; }
  let loading = null;
  let last = 0; // 外框每畫一次就會叫 page():十秒內讀過就不再讀
  function load(soft) {
    if (loading || (soft && Date.now() - last < (st.mode === 'ok' ? 10000 : 1000))) return loading;
    last = Date.now();
    loading = (async () => {
      try { take(await ACT('seat_tick_list')); }
      catch (e) {
        const c = (e && e.code) || '';
        if (c === 'plugin_off') { st.mode = 'off'; st.kept = (e.body && e.body.kept) || 0; st.L = { ticks: [], paused: false }; }
        else if (/unknown_act|HTTP 404/.test(c)) st.mode = 'old';
        else if (st.mode !== 'ok') { st.mode = 'err'; st.why = errOf(e); }
      }
      await Promise.all([setLoad('rem', 'stuck-alert'), setLoad('wake', 'duet-mailbox')]);
      loading = null; show();
    })();
    return loading;
  }
  /* 兩份別的外掛的設定:讀不到(舊版、沒有這一格)就不畫那一塊 */
  async function setLoad(k, id) {
    try {
      const r = await ACT('plugin_settings_get', { id }); if (!r || !r.values || !Number.isInteger(r.revision)) throw new Error('odd');
      const o = st[k] || {}; o.rev = r.revision;
      if (k === 'rem') o.v = r.values;
      else { o.v = typeof r.values.wake_times === 'string' ? r.values.wake_times : null; const P = window.r40plug && window.r40plug._st && window.r40plug._st.d; const p = P && P.plugins.find((x) => x.name === id); o.on = !p || p.on === true; }
      st[k] = o;
    } catch (e) { st[k] = null; }
  }
  async function setSave(k, id, patch) {
    const o = st[k]; if (!o || o.busy) return;
    if (!Object.keys(patch).length) { o.say = tr('跟原本一樣，沒有改。'); o.bad = false; return paint(); }
    o.busy = true; o.say = ''; paint();
    try { await ACT('plugin_settings_set', { id, expected_revision: o.rev, patch }); o.f = null; o.say = tr('存好了。'); o.bad = false; }
    catch (e) { o.say = errOf(e); o.bad = true; }
    o.busy = false; const keep = { say: o.say, bad: o.bad, f: o.f }; await setLoad(k, id); if (st[k]) Object.assign(st[k], keep);
    if (k === 'rem' && window.r40badge && window.r40badge.reload) window.r40badge.reload(id);
    paint();
  }
  async function run(type, body, ok, what, more) {
    if (st.busy) return false; st.busy = true; st.say = ''; paint();
    let good = false;
    try { take(await ACT(type, body, what, more)); st.say = ok; st.bad = false; good = true; }
    catch (e) { st.say = errOf(e); st.bad = true; if (e && (e.code === 'plugin_off' || e.code === 'list_unreadable')) { st.busy = false; await load(); } }
    st.busy = false; show(); return good;
  }
  const what = (b) => [[tr('交給誰'), st.name(b.seat_id)], [tr('多久一次'), often({ daily: b.daily || '', days: b.days || '', every_min: b.every_min || 1440 })], [tr('要它做什麼'), b.file ? tr('檔案 {f} 的內容', { f: b.file }) : [...b.text].slice(0, 80).join('')]].concat(b.record_only ? [['', tr('先試跑:時間到只記錄，不真的送')]] : []);
  const goPage = () => { if (typeof to === 'function' && S.tab !== 'sched') to('sched'); else paint(); }; // eslint-disable-line no-undef
  const open = (f) => { st.form = f; st.say = ''; goPage(); };
  async function save() {
    const r = bodyOf(st.form); if (r.err) { st.form.err = tr(r.err); return paint(); }
    st.form.err = '';
    const f = st.form;
    if (await run('seat_tick_set', r.b, tr('設好了。'), tr('設定排程'), what(r.b))) { st.form = null; st.at = r.b.seat_id; } else if (st.form === f) { f.err = st.say; st.say = ''; }
    paint();
  }
  const DO = {
    reread: () => { load(); }, new: () => open(F0()), fx: () => { st.form = null; paint(); }, save,
    ex: (b) => { const p = EX[+b.dataset.v]; open(Object.assign(F0(), { text: tr(p[1]), kind: p[2] })); },
    kind: (b) => { st.form.kind = b.dataset.v; paint(); },
    day: (b) => { const d = b.dataset.v, f = st.form; f.days = f.days.includes(d) ? f.days.replace(d, '') : [...f.days + d].sort().join(''); paint(); },
    edit: (b) => { const t = st.L.ticks.find((x) => x.seat_id === b.dataset.seat); if (t) open(formOf(t)); },
    again: (b) => { const t = st.L.ticks.find((x) => x.seat_id === b.dataset.seat), r = t && againOf(t); if (r && r.b) run('seat_tick_set', r.b, tr('設好了。'), tr('再同意一次這個排程'), what(r.b)); },
    see: (b) => { st.see = st.see === b.dataset.seat ? '' : b.dataset.seat; paint(); },
    stop: (b) => { st.ask = b.dataset.seat; paint(); const n = box() && box().querySelector('[data-r40s=stopno]'); if (n) n.focus(); }, stopno: () => { st.ask = ''; paint(); },
    stopyes: (b) => { st.ask = ''; run('seat_tick_clear', { seat_id: b.dataset.seat }, tr('停掉了。')); },
    alloff: () => { run('seat_tick_pause', { on: true }, ''); },
    allon: () => { run('seat_tick_pause', { on: false }, tr('全部接著跑了。'), tr('讓全部排程接著跑'), st.L.ticks.map((t) => [st.name(t.seat_id), often(t)])); },
    remsave: () => {
      const o = st.rem, f = o.f || {}, p = {}; for (const k of Object.keys(f)) if (f[k] !== o.v[k]) p[k] = f[k];
      const n = (k, a, z) => !(k in p) || (Number.isInteger(p[k]) && p[k] >= a && p[k] <= z);
      if (!n('minutes', 5, 240) || !n('remind_times', 1, 5)) { o.say = tr('分鐘要 5 到 240，次數要 1 到 5。'); o.bad = true; return paint(); }
      if ((p.auto_remind || (o.v.auto_remind && !('auto_remind' in p))) && !String('remind_text' in p ? p.remind_text : o.v.remind_text).trim()) { o.say = tr('先寫提醒的話，才能自動送。'); o.bad = true; return paint(); }
      setSave('rem', 'stuck-alert', p);
    },
    wakesave: () => { const o = st.wake, v = wakeOf(o.f != null ? o.f : o.v); if (v == null) { o.say = tr('寫成 09:00 這樣，最多 8 個，用頓號或逗號分開。'); o.bad = true; return paint(); } setSave('wake', 'duet-mailbox', v === o.v ? {} : { wake_times: v }); },
  };
  document.addEventListener('click', (e) => {
    const g = e.target.closest && e.target.closest('[data-r40sgo]');
    if (g) { e.preventDefault(); st.at = g.getAttribute('data-r40sgo'); st.form = null; goPage(); const c = box() && box().querySelector(`[data-r40sj="${CSS.escape(st.at)}"]`); if (c) c.scrollIntoView({ block: 'nearest' }); return; }
    const b = e.target.closest && e.target.closest('.r40sched [data-r40s]'); if (!b || b.disabled) return;
    const f = DO[b.getAttribute('data-r40s')]; if (f) { e.preventDefault(); f(b); }
  });
  document.addEventListener('submit', (e) => { if (e.target.closest && e.target.closest('[data-r40sform]')) { e.preventDefault(); save(); } });
  document.addEventListener('input', (e) => {
    const x = e.target; if (!x || !x.closest || !x.closest('.r40sched')) return;
    const k = x.getAttribute('data-r40sf'), r = x.getAttribute('data-r40sr');
    if (k && st.form) { st.form[k] = x.type === 'checkbox' ? x.checked : x.value; if (k === 'seat') paint(); }
    else if (r && st.rem) { st.rem.f = Object.assign({}, st.rem.f, { [r]: x.type === 'checkbox' ? x.checked : x.type === 'number' ? (x.value.trim() === '' ? NaN : Number(x.value)) : x.value }); st.rem.say = ''; }
    else if (x.hasAttribute('data-r40sk') && st.wake) { st.wake.f = x.value; st.wake.say = ''; }
  });
  document.addEventListener('visibilitychange', () => { if (!document.hidden && box()) load(); });
  if (typeof MutationObserver === 'function') new MutationObserver(() => { left = ''; show(); }).observe(document.documentElement, { attributes: true, attributeFilter: ['lang'] });

  { const c = document.createElement('link'); c.rel = 'stylesheet'; c.href = 'r40-sched.css'; document.head.append(c); }
  Object.assign(TBI.sched, { // eslint-disable-line no-undef
    by: 'AIB 排程', fold: 0, list: () => (load(true), st.L.ticks).map((t) => Object.assign({}, t, { ky: 's:' + t.seat_id, n: t.file || t.text })),
    row: (x, q) => { const N = nm(x.ky, x.n), s = stateOf(x, st.L); return `<section class="pjs job ${q === topQ() ? '' : 'tn'}" data-g="${esc(x.ky)}">${rw(x.ky, q, N, `<button class="pr lv0" data-r40sgo="${esc(x.seat_id)}" title="${esc(N)}"><span class="tg"></span><span class="jd ${s.lv === 'red' ? 'bad' : s.lv === 'idle' || st.L.paused ? 'off' : ''}" aria-hidden="true"></span><span class="t" data-no-t>${esc(N)}</span>${stTag({ lv: s.lv, t: s.t })}</button>`)}</section>`; }, // eslint-disable-line no-undef
    state: (k) => { const t = st.L.ticks.find((x) => 's:' + x.seat_id === k); return t ? { lv: stateOf(t, st.L).lv, t: stateOf(t, st.L).t } : null; },
    chips: { n: '篩選', list: [], count: () => 0, show: () => false }, // 登記了篩選(空的)，外框就不寫「外掛還在開發中」
    foot: () => [{ t: tr('新增排程'), icon: 'add', go: () => open(F0()) }],
    top: { n: '排程', icon: 'sched', page: () => { load(true); return `<div class="page r40sched" data-no-t>${inner()}</div>`; } },
  });
  window.r40sched = { load, _st: st, _paint: paint };
  load().then(() => { try { if (typeof draw === 'function' && S && S.v === 'main') sdDraw(); } catch (e) { /* 還沒進主畫面 */ } }); // eslint-disable-line no-undef
})();
