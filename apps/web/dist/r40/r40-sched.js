// 「排程」分頁(內建外掛「AIB 排程」aib-schedule;12-23):時間到了，替本人對一位 AI 說一句寫好的話。外掛關著 ⇒ 分頁不出現(r40-plug.js 的 BRINGS)。
// 這裡只顯示、只送:什麼時候到、錯過幾次、補不補、做完了沒，全部由 aibd 判斷(crates/aibd/src/seat_tick.rs、seat_tick_when.rs)。
//   seat_tick_list → {ticks[], paused, can_sign, unreadable?};409 plugin_off {kept} = 外掛關著、清單還留著幾個
//   seat_tick_set {seat_id, every_min | daily, days?, text | file, record_only, pay}(指紋;pay = 可以用要另外付錢的額度)、seat_tick_clear {seat_id | all}、seat_tick_pause {on, seat_id?}(停不用指紋，繼續要)、
//   seat_tick_set_aside(清單檔壞掉:原檔收到旁邊，從空的開始)
// 時間:「每天幾點」照 AIB 那台主機的時鐘;畫面寫「再 12 分鐘」「明天 09:00」,不拿瀏覽器的時區去換算。
// 卡住提醒(第一方外掛 stuck-alert 的設定)和 BOT 固定醒來時間(「BOT 串接」duet-mailbox 的設定)是別的外掛的，這裡只是同一份設定的另一個入口，不改它們的做法。
// shell.js 是產生器的產出檔，不改:它載好後由 r40-data.js 載這一支，換掉 TBI.sched 的登記。不輪詢:打開這一頁、做完一件事、切回這個視窗，或 aibd 記下一件 seat.tick_* 的事(事件串流)才讀。
(function () {
  'use strict';
  const TR = {
    en: { '這是舊版設的，還沒有你的指紋': 'This was set in an older version and does not have your fingerprint yet', '內容跟你同意的那一版不同': 'The content is not the version you agreed to', '你的指紋簽章對不上': 'Your fingerprint signature does not match', '你的同意滿 30 天了': 'Your agreement has reached 30 days', '這個已經停掉過': 'This one was stopped before', '找不到要送的那個檔案': 'The file to send was not found', '那個檔案讀不了': 'That file cannot be read', '那個檔案的名字不能用': 'That file name cannot be used', '它的額度用完了，恢復後送一次': 'Its usage limit is reached; sent once when it is back', '它還在忙，忙完就送': 'It is still busy; sent when it is done', '它在排隊等位子': 'It is waiting for a free place', '它正在打開': 'It is opening', '它沒開著，打開後就送': 'It is not open; sent once it is', 'AIB 正在換版，等一下就送': 'AIB is changing versions; sent in a moment', '寫不進硬碟，所以先不送(怕送兩次)': 'The disk cannot be written, so it is held (it might go twice)', '「BOT 串接」外掛關著，信送不出去': 'The BOT connection plugin is off, so letters cannot go out', '這位 BOT 先暫停了，到「外掛」的「BOT 串接」按「繼續」才會送，只送一次': 'This BOT is paused; press “Continue” on the BOT connection plugin. One is sent then', '現在讀不到它的信箱': 'Its mailbox cannot be read right now', '現在讀不到它的資料': 'Its record cannot be read right now', '信放進去了，還沒送到': 'The letter is in, not delivered yet', '信送到了，等它回': 'The letter arrived; waiting for its answer', '做完了': 'Done', '試跑:只記錄，沒有送': 'Trial: written down, not sent', '中途額度用完，後來接著做了': 'The limit cut it off; it went on later', '送到了，沒看到它做完': 'Sent; it was not seen to finish', '送了 3 次，都遇到額度用完': 'Sent 3 times, each time at the usage limit', '信沒送成': 'The letter did not go', '找不到這位 AI': 'This AI was not found', '它的模式收不了字': 'Its mode takes no typed text', '這句話的格式不能送': 'This sentence cannot be sent in this form', '它還沒有對話可以放信': 'It has no conversation to put a letter in yet', '管主機的 AI 不接排程': 'An AI that manages hosts takes no schedule', '現在的畫面是自己換過的，只送給一般權限的 AI': 'A custom page is in use, so only AIs with normal permission are sent to', '最短 5 分鐘，最長 24 小時。': 'Between 5 minutes and 24 hours.', '時間或星期不對，再選一次。': 'The time or the days are not right; choose again.', '先寫要它做什麼，最多 2000 個字。': 'Write what it should do first, 2000 characters at most.', '排程滿了，先停掉一個。': 'The schedule is full; stop one first.', '找不到這位 AI。': 'This AI was not found.', '管主機的 AI 不接排程。': 'An AI that manages hosts takes no schedule.', '這個排程已經不在了。': 'This schedule is no longer there.', 'AIB 讀不到排程清單，什麼都沒改。': 'AIB cannot read the schedule list; nothing was changed.', '這台電腦現在不能驗證是不是你本人，所以不能新增、修改或繼續。': 'This computer cannot check that it is you right now, so nothing can be added, changed or resumed.', '只有這台 AIB 自己的畫面能改排程。': 'Only AIB\'s own page on this computer can change the schedule.', '「AIB 排程」外掛關著。': 'The AIB Schedule plugin is off.', '設定剛被別處改過，已經重讀，請再存一次。': 'The settings were just changed elsewhere and were read again; please save once more.', '這個值不能用。': 'This value cannot be used.', '設定檔讀不到，沒有改。': 'The settings file cannot be read; nothing was changed.', '只有這台 AIB 自己的畫面能改。': 'Only AIB\'s own page on this computer can change this.', '連不上 AIB，什麼都沒改。': 'AIB cannot be reached; nothing was changed.', '一': 'Mon', '二': 'Tue', '三': 'Wed', '四': 'Thu', '五': 'Fri', '六': 'Sat', '日': 'Sun', '{n} 分鐘': '{n} min', '{h} 小時 {m} 分鐘': '{h} h {m} min', '{h} 小時': '{h} h', '{n} 天': '{n} days', '每週{d} {t}': 'Every {d} at {t}', '、': ', ', '每天 {t}': 'Every day at {t}', '每 {x}': 'Every {x}', '讀不到這台主機的時間': 'This host\'s clock cannot be read', '今天 {t}': 'Today at {t}', '明天 {t}': 'Tomorrow at {t}', '{n} 天後 {t}': 'In {n} days at {t}', '馬上會排好': 'Being set up', '馬上': 'Any moment', '再 {x}': 'In {x}', '剛剛': 'Just now', '{x}前': '{x} ago', '全部先停中': 'All paused', '要你按指紋': 'Needs your fingerprint', '送不出去': 'Cannot be sent', '等額度': 'Waiting for usage', '它沒開著': 'It is not open', '送到了，還在做': 'Sent, still working', '在等': 'Waiting', '試跑:只記錄': 'Trial: written down only', '還沒跑過': 'Not run yet', '補做了': 'Made up', '不確定做完沒': 'Not sure it finished', '上次沒做': 'Last one not done', '到時間': 'Time came', '送進去': 'Sent in', '做完這一輪': 'Finished the round', '它現在收不了，等一下再送': 'It cannot take it now; sent a little later', '還沒到': 'Not yet', '先選交給哪一位 AI。': 'Choose which AI first.', '至少選一天。': 'Choose at least one day.', '最近 {n} 次': 'Last {n} rounds', '還沒有紀錄。': 'No records yet.', '什麼時候': 'When', '結果': 'Result', '錯過 {n} 次，只補這一次': '{n} missed; made up only this once', '「做完了」是說它那一輪好好結束，不代表做對了。': '"Done" means that round ended properly, not that the work is right.', '檔案 {f} 的內容': 'What is in the file {f}', '時間到也不會送': 'It will not be sent when the time comes', '再同意一次，要按指紋': 'Agree again (fingerprint)', '連續 {n} 次沒做成': 'Not done {n} times in a row', '停掉這個排程？': 'Stop this schedule?', '停掉': 'Stop', '不要': 'No', '送法:放一封信叫醒它': 'How: a letter that wakes it', '送法:直接打字給它': 'How: typed straight to it', '現在不會送': 'Not sent for now', '下次:{x}': 'Next: {x}', '改': 'Change', '收起紀錄': 'Hide records', '看紀錄': 'Records', '每 30 分鐘看一次大家的進度': 'Look at everyone\'s progress every 30 minutes', '看一次大家的進度，有卡住的列出來。': 'Look at everyone\'s progress and list what is stuck.', '每天早上整理昨天做了什麼': 'Sum up yesterday\'s work every morning', '把昨天做完的整理成三行。': 'Sum up in three lines what was finished yesterday.', '每週一列出這週要做的': 'List this week\'s work every Monday', '列出這週要做的事，最急的放前面。': 'List what needs doing this week, the most urgent first.', '每隔一段': 'Every so often', '每天': 'Every day', '每週': 'Every week', '改這個排程': 'Change this schedule', '新增排程': 'Add a schedule', '不改了，回清單': 'Leave it, back to the list', '交給誰': 'Who does it', '選一位 AI': 'Choose an AI', '它已經有一個排程，存了會換成這一個。一位 AI 只能有一個。': 'It already has a schedule; saving replaces it with this one. Each AI has one at most.', '會放一封信到它的對話，再叫醒它。': 'A letter is put in its conversation, and it is woken.', '會直接打字給它，跟你自己打字一樣。它在忙就等它忙完。': 'It is typed straight to it, as if you typed. If it is busy, it waits until it is done.', '要它做什麼': 'What it should do', '例:看一次大家的進度，有卡住的列出來。': 'For example: look at everyone\'s progress and list what is stuck.', '多久一次': 'How often', '單位': 'Unit', '分鐘': 'minutes', '小時': 'hours', '星期{d}': '{d}', '幾點': 'At what time', '時間照 AIB 那台主機的時鐘。夏令時間換日那天也只跑一次。': 'Times follow the clock of the host AIB runs on. When the clocks change, it still runs once that day.', '先試跑:時間到只記錄，不真的送': 'Trial first: when the time comes, only write it down, do not send', '存起來，要按指紋': 'Save (fingerprint)', '開始排程，要按指紋': 'Start (fingerprint)', '同意一次管 30 天。停掉不用指紋。': 'One agreement lasts 30 days. Stopping needs no fingerprint.', '卡住了，先送你寫好的提醒': 'When one is stuck, send the reminder you wrote', '自動送提醒': 'Send the reminder by itself', '幾分鐘沒動靜算卡住': 'Minutes of quiet that count as stuck', '提醒的話': 'The reminder', '例:還在嗎？卡在哪一步？': 'For example: still there? Which step is it stuck on?', '同一次卡住最多提醒幾次': 'Most reminders for one stuck spell', '存提醒設定': 'Save the reminder', 'BOT 的固定醒來時間': 'When BOTs wake', '這是「BOT 串接」外掛的設定:到了時間，每一位 BOT 都會收到一封叫醒的信。清空再存就停掉。': 'These are the BOT connection plugin\'s settings: at each time, every BOT gets a letter that wakes it. Clear it and save to stop.', '「BOT 串接」現在關著，所以不會送。': 'The BOT connection plugin is off now, so nothing is sent.', '幾點，最多 8 個': 'Times, 8 at most', '存醒來時間': 'Save the times', '排程': 'Schedule', '讀取中…': 'Loading…', '這版 AIB 還沒有排程': 'This AIB version has no schedule yet', '更新 AIB 以後再打開這一頁。': 'Update AIB, then open this page again.', '「AIB 排程」外掛關著': 'The AIB Schedule plugin is off', '再讀一次': 'Read again', '現在讀不到排程清單': 'The schedule list cannot be read right now', '排程清單的檔案壞了，AIB 讀不懂': 'The schedule list file is broken; AIB cannot read it', '這台電腦還不能新增排程': 'Schedules cannot be added on this computer yet', '排程要你本人用指紋簽名，AIB 每次送之前都會核對。這台電腦還沒有能簽名的鑰匙，所以不能新增、修改，也不會送。看和停掉都可以。': 'A schedule is signed with your fingerprint, and AIB checks that before each send. This computer has no key that can sign yet, so none can be added, changed or sent. Looking and stopping both work.', '全部先停了': 'All paused', '清單都還在，時間到也不會送。停的這段時間不會補送。': 'The list is kept, but nothing is sent when the time comes. The time it is paused is not made up.', '剛打開，先停著等你看過': 'Just turned on: paused until you have looked', '這些是之前留下的，現在一個都不會送。看過沒問題，按「全部繼續」；不要的可以停掉。': 'These were left from before, and none is sent now. If they look right, press “Resume all”; stop the ones you do not want.', '全部繼續，要按指紋': 'Resume all (fingerprint)', '從一個例子開始': 'Start from an example', '點一下就填好，還可以改': 'One press fills it in; you can still change it', '{n} 個排程': '{n} schedules', '全部先停': 'Pause all', '電腦睡著或 AIB 沒開的時候都不會跑。醒來後，錯過的只補一次。': 'Nothing runs while the computer sleeps or AIB is closed. After that, what was missed is made up once.', '關著的 AI {c}': 'Closed AI {c}', '跟原本一樣，沒有改。': 'The same as before; nothing was changed.', '存好了。': 'Saved.', '設好了。': 'Set.', '設定排程': 'Set a schedule', '再同意一次這個排程': 'Agree to this schedule again', '停掉了。': 'Stopped.', '全部接著跑了。': 'All are running again.', '讓全部排程接著跑': 'Resume all schedules', '分鐘要 5 到 240，次數要 1 到 5。': 'Minutes must be 5 to 240, times 1 to 5.', '先寫提醒的話，才能自動送。': 'Write the reminder first; then it can be sent by itself.', '寫成 09:00 這樣，最多 8 個，用頓號或逗號分開。': 'Write times like 09:00, 8 at most, separated by commas.', '中途出錯，沒做完': 'It broke off with an error', '那一輪結束了，沒看到結果': 'That round ended; how it went was not seen', '沒做，AIB 沒有說明原因': 'Not done; AIB gave no reason', 'AIB 沒有說明原因': 'AIB gave no reason', '沒做成，什麼都沒改。AIB 沒有說明原因，等一下再試一次。': 'It did not work and nothing was changed. AIB gave no reason; try again in a moment.', '清單現在讀得到，不用收起來。': 'The list can be read now; there is no need to put it aside.', '這一個先停著': 'This one is paused', '這一輪做了 {x}': 'This round has run {x}', '已經等了 {x}': 'It has waited {x}', '恢復後就送': 'Sent once it is back', '恢復後就送，大約再 {x}': 'Sent once it is back, in about {x}', '可以收了就送': 'Sent as soon as it can take it', '這一輪做完再數': 'Counted after this round ends', '它沒開著，已經等了 {x}': 'It is not open and has waited {x}', '打開它就會送。排程不會自己幫你開 AI；不想等，可以換一位做。': 'It is sent once you open it. The schedule does not open an AI for you; if you would rather not wait, choose another one.', '看最近的紀錄是什麼原因，修好或換一位做。': 'See in the records why, then fix it or choose another one.', '你的同意剩 {n} 天': 'Your agreement has {n} days left', '滿 30 天就會停送。現在按一次指紋，可以再用 30 天。': 'Sending stops after 30 days. One fingerprint now gives it another 30.', '先停這一個': 'Pause this one', '繼續，要按指紋': 'Resume (fingerprint)', '先停著了。': 'Paused.', '接著跑了。': 'Running again.', '讓這個排程接著跑': 'Resume this schedule', '會從清單拿掉。正在做的那一輪會做完。想再用要重新設一次、按指紋。': 'It is taken off the list. A round that is running will finish. To use it again, set it up anew with your fingerprint.', '為了安全，現在一個都不會送，檔案也原樣留著沒有動。先再讀一次；還是讀不懂，就把壞掉的檔案收到旁邊，從空的清單重新開始。': 'To be safe, none is sent now, and the file was left as it is. Read again first; if it still cannot be read, put the broken file aside and start from an empty list.', '收到旁邊，重新開始': 'Put it aside and start anew', '把壞掉的檔案收到旁邊？': 'Put the broken file aside?', '清單會變成空的，要送的要重新設一次、按指紋。壞掉的檔案會留在同一個資料夾，不會刪掉。': 'The list becomes empty; what should be sent is set up anew with your fingerprint. The broken file stays in the same folder and is not deleted.', '收好了，檔名是 {f}。現在可以重新設了。': 'Done; the file is named {f}. You can set up schedules again now.', '剛剛沒讀到，這是 {x}的': 'It could not be read just now; this is from {x}', '時間到了，AIB 會替你對一位 AI 說一句話。它有沒有做完，這一頁看得到；有事要你處理，上方「排程」會有數字。': 'When the time comes, AIB says a sentence to one AI for you. This page shows whether it finished; when something needs you, Schedule at the top shows a number.', '你以前設好的 {n} 個排程還留著，但現在不會送。按左下角「功能」，在「外掛」打開「AIB 排程」；打開後先停著，你看過、按「全部繼續」才會送。關著的這段時間不會補送。': 'The {n} schedules you set before are still here but are not sent now. Press “Features” at the bottom left and turn on “AIB Schedule” under “Plugins”. They stay paused then, and are sent only after you look and press “Resume all”; the time it was off is not made up.', '按左下角「功能」，在「外掛」打開「AIB 排程」，才會跑排程。': 'Press “Features” at the bottom left and turn on “AIB Schedule” under “Plugins” to run schedules.', '一位 AI 太久沒動靜，AIB 會送你寫的這句話。它在忙就等它忙完。這是「卡住提醒」的設定，跟左下角「功能」的「外掛」裡是同一份。': 'When an AI is quiet for too long, AIB sends it the sentence you wrote; if it is busy, it waits until it is done. These are the stuck reminder\'s settings, the same ones as in “Plugins” under “Features” at the bottom left.', '開著的 AI': 'Open AIs', '停著的 AI，要先打開才會送': 'Stopped AIs; nothing is sent until they are opened', '這位現在停著，時間到會等它打開才送。排程不會替你開 AI。': 'This one is stopped now; when the time comes, it waits until it is open. The schedule does not open an AI for you.', '去打開它': 'Go and open it', '它現在在做事。時間到了會等它忙完才送，不會打斷。': 'It is working now. When the time comes, it is sent after it is done and does not interrupt it.', '這句話會出現在它的對話裡，最前面會寫是排程送的。如果你正在跟它談別的事，選另一位比較好。': 'The sentence shows up in its conversation, and says first that the schedule sent it. If you are talking with it about something else, another AI is a better choice.', '一輪做得比這個間隔久，就從做完那一刻再數。': 'If a round takes longer than this, the next one is counted from its end.', '{n} 個要你處理': '{n} need you', '還留著 {n} 個排程。打開後先停著，你看過、按「全部繼續」才會送。': '{n} schedules are still kept. When this is turned on they stay paused; they are sent only after you look and press “Resume all”.', '這 {n} 個都拿掉？拿掉後要重新設一次。': 'Remove all {n}? They would have to be set up again.', '全部拿掉': 'Remove all', '它現在用的是要花錢的 API Key，等訂閱的額度恢復': 'It is on an API key that costs money now; waiting for the plan\'s usage to be back', '訂閱的額度回來了，但它還在用要花錢的 API Key': 'The plan\'s usage is back, but it is still on an API key that costs money', '它每做一次都要另外付錢，你沒有勾可以用，所以不送': 'Each time it works costs money, and you have not allowed that, so nothing is sent', '要你處理': 'Needs you', '把這位 AI 關掉再打開，它就會換回訂閱，接著送這一次。': 'Close this AI and open it again: it goes back to the plan, and this one is sent.', '要讓它送:按「改」，勾「額度用完時，可以用要另外付錢的額度」，再按一次指紋。不想花錢，就換一位做。': 'To let it go: press “Change”, tick “When the usage limit is reached, it may use what costs extra”, and give your fingerprint again. If you would rather not pay, choose another AI.', '帳號記著額度用完，等恢復再送。': 'The account is marked at its usage limit; it is sent once that is back.', '你沒有勾可以用要另外付錢的額度，所以等訂閱恢復再送。': 'You have not allowed what costs extra, so it waits until the plan is back.', '額度用完時，可以用要另外付錢的額度': 'When the usage limit is reached, it may use what costs extra', '沒勾，額度用完就等恢復，也不會用 API Key。勾了可能會多花錢；這個選擇跟你的指紋一起存。': 'Not ticked: at the limit it waits, and no API key is used. Ticked: it may cost more. The choice is saved with your fingerprint.', '這位只有要花錢的 API Key，要勾才會送。': 'This one only has an API key that costs money; it is sent only when ticked.', '這位 BOT 每一封信都要另外付錢，要勾才會送。': 'Each letter to this BOT costs money; it is sent only when ticked.', '每送一次都會用到它的額度。': 'Each send uses its usage limit.', '它現在是先停著的，存好就會開始送。': 'It is paused now; once saved, it starts sending.', '給回報問題用的代號': 'Code for reporting a problem', '晚了才送': 'Sent late', '比原定的時間晚': 'Later than planned', '信送到了，它一直沒回。可能是它的額度用完，或那個程式沒開': 'The letter arrived; it never answered. Its usage may be used up, or that program is not open' },
    ja: { '這是舊版設的，還沒有你的指紋': '古い版で設定されたもので、まだあなたの指紋がありません', '內容跟你同意的那一版不同': '内容が、あなたが同意した版と違います', '你的指紋簽章對不上': '指紋の署名が一致しません', '你的同意滿 30 天了': '同意してから 30 日たちました', '這個已經停掉過': 'これは以前に停止したものです', '找不到要送的那個檔案': '送るファイルが見つかりません', '那個檔案讀不了': 'そのファイルを読めません', '那個檔案的名字不能用': 'そのファイル名は使えません', '它的額度用完了，恢復後送一次': '利用上限に達しました。回復したら 1 回送ります', '它還在忙，忙完就送': 'まだ作業中です。終わったら送ります', '它在排隊等位子': '空きを待っています', '它正在打開': '起動中です', '它沒開著，打開後就送': '開いていません。開いたら送ります', 'AIB 正在換版，等一下就送': 'AIB の版を切り替え中です。少し待って送ります', '寫不進硬碟，所以先不送(怕送兩次)': 'ディスクに書けないため送りません(二重送信を防ぐため)', '「BOT 串接」外掛關著，信送不出去': '「BOT 連携」プラグインがオフなので送れません', '這位 BOT 先暫停了，到「外掛」的「BOT 串接」按「繼續」才會送，只送一次': 'この BOT は一時停止中です。「BOT 連携」プラグインで「続ける」を押すと 1 回だけ送ります', '現在讀不到它的信箱': '今はメールボックスを読めません', '現在讀不到它的資料': '今は記録を読めません', '信放進去了，還沒送到': '手紙を入れました。まだ届いていません', '信送到了，等它回': '手紙は届きました。返事を待っています', '做完了': '完了', '試跑:只記錄，沒有送': '試運転:記録だけで送っていません', '中途額度用完，後來接著做了': '途中で上限に達し、あとで続きをしました', '送到了，沒看到它做完': '送りましたが、完了を確認できていません', '送了 3 次，都遇到額度用完': '3 回送りましたが、毎回上限でした', '信沒送成': '手紙を送れませんでした', '找不到這位 AI': 'この AI が見つかりません', '它的模式收不了字': 'このモードは文字を受け取れません', '這句話的格式不能送': 'この文の形式では送れません', '它還沒有對話可以放信': '手紙を入れる会話がまだありません', '管主機的 AI 不接排程': 'ホスト管理の AI はスケジュールを受けません', '現在的畫面是自己換過的，只送給一般權限的 AI': '独自の画面を使用中のため、通常権限の AI にだけ送ります', '最短 5 分鐘，最長 24 小時。': '5 分から 24 時間までです。', '時間或星期不對，再選一次。': '時刻か曜日が正しくありません。選び直してください。', '先寫要它做什麼，最多 2000 個字。': 'してほしいことを先に書いてください(2000 字まで)。', '排程滿了，先停掉一個。': 'スケジュールがいっぱいです。先に 1 つ停止してください。', '找不到這位 AI。': 'この AI が見つかりません。', '管主機的 AI 不接排程。': 'ホスト管理の AI はスケジュールを受けません。', '這個排程已經不在了。': 'このスケジュールはもうありません。', 'AIB 讀不到排程清單，什麼都沒改。': 'AIB がスケジュール一覧を読めません。何も変更していません。', '這台電腦現在不能驗證是不是你本人，所以不能新增、修改或繼續。': 'このパソコンでは今、本人確認ができないため、追加・変更・再開はできません。', '只有這台 AIB 自己的畫面能改排程。': 'この AIB の画面からだけスケジュールを変更できます。', '「AIB 排程」外掛關著。': '「AIB スケジュール」プラグインはオフです。', '設定剛被別處改過，已經重讀，請再存一次。': '設定が別の場所で変更されたため読み直しました。もう一度保存してください。', '這個值不能用。': 'この値は使えません。', '設定檔讀不到，沒有改。': '設定ファイルを読めません。変更していません。', '只有這台 AIB 自己的畫面能改。': 'この AIB の画面からだけ変更できます。', '連不上 AIB，什麼都沒改。': 'AIB に接続できません。何も変更していません。', '一': '月', '二': '火', '三': '水', '四': '木', '五': '金', '六': '土', '日': '日', '{n} 分鐘': '{n} 分', '{h} 小時 {m} 分鐘': '{h} 時間 {m} 分', '{h} 小時': '{h} 時間', '{n} 天': '{n} 日', '每週{d} {t}': '毎週{d} {t}', '、': '・', '每天 {t}': '毎日 {t}', '每 {x}': '{x}ごと', '讀不到這台主機的時間': 'このホストの時刻を読めません', '今天 {t}': '今日 {t}', '明天 {t}': '明日 {t}', '{n} 天後 {t}': '{n} 日後 {t}', '馬上會排好': 'まもなく決まります', '馬上': 'まもなく', '再 {x}': 'あと {x}', '剛剛': 'たった今', '{x}前': '{x}前', '全部先停中': 'すべて一時停止中', '要你按指紋': '指紋の確認が必要', '送不出去': '送れません', '等額度': '利用枠を待機中', '它沒開著': '開いていません', '送到了，還在做': '送信済み、作業中', '在等': '待機中', '試跑:只記錄': '試運転:記録のみ', '還沒跑過': 'まだ実行していません', '補做了': '補って実行しました', '不確定做完沒': '完了したか不明', '上次沒做': '前回は未実行', '到時間': '時刻になった', '送進去': '送った', '做完這一輪': 'この回を完了', '它現在收不了，等一下再送': '今は受け取れません。少し後で送ります', '還沒到': 'まだです', '先選交給哪一位 AI。': '先にどの AI に任せるか選んでください。', '至少選一天。': '1 日以上選んでください。', '最近 {n} 次': '直近 {n} 回', '還沒有紀錄。': 'まだ記録がありません。', '什麼時候': 'いつ', '結果': '結果', '錯過 {n} 次，只補這一次': '{n} 回逃し、この 1 回だけ補いました', '「做完了」是說它那一輪好好結束，不代表做對了。': '「完了」はその回が正常に終わったという意味で、内容が正しいとは限りません。', '檔案 {f} 的內容': 'ファイル {f} の内容', '時間到也不會送': '時刻になっても送りません', '再同意一次，要按指紋': 'もう一度同意する(指紋)', '連續 {n} 次沒做成': '{n} 回続けてできませんでした', '停掉這個排程？': 'このスケジュールを停止しますか?', '停掉': '停止', '不要': 'やめる', '送法:放一封信叫醒它': '送り方:手紙を入れて起こす', '送法:直接打字給它': '送り方:直接文字を入力', '現在不會送': '今は送りません', '下次:{x}': '次回:{x}', '改': '変更', '收起紀錄': '記録を閉じる', '看紀錄': '記録を見る', '每 30 分鐘看一次大家的進度': '30 分ごとにみんなの進み具合を見る', '看一次大家的進度，有卡住的列出來。': 'みんなの進み具合を見て、止まっているものを挙げてください。', '每天早上整理昨天做了什麼': '毎朝、昨日したことをまとめる', '把昨天做完的整理成三行。': '昨日終わったことを 3 行にまとめてください。', '每週一列出這週要做的': '毎週月曜に今週することを並べる', '列出這週要做的事，最急的放前面。': '今週することを、急ぎの順に並べてください。', '每隔一段': '一定の間隔で', '每天': '毎日', '每週': '毎週', '改這個排程': 'このスケジュールを変更', '新增排程': 'スケジュールを追加', '不改了，回清單': '変更せず一覧へ', '交給誰': 'だれに任せるか', '選一位 AI': 'AI を選ぶ', '它已經有一個排程，存了會換成這一個。一位 AI 只能有一個。': 'すでにスケジュールがあります。保存するとこれに置き換わります。1 人の AI に 1 つまでです。', '會放一封信到它的對話，再叫醒它。': '会話に手紙を入れて起こします。', '會直接打字給它，跟你自己打字一樣。它在忙就等它忙完。': 'あなたが入力するのと同じように直接入力します。作業中なら終わるまで待ちます。', '要它做什麼': 'してほしいこと', '例:看一次大家的進度，有卡住的列出來。': '例:みんなの進み具合を見て、止まっているものを挙げてください。', '多久一次': 'どのくらいの間隔で', '單位': '単位', '分鐘': '分', '小時': '時間', '星期{d}': '{d}曜日', '幾點': '何時に', '時間照 AIB 那台主機的時鐘。夏令時間換日那天也只跑一次。': '時刻は AIB が動くホストの時計に従います。夏時間の切り替え日も 1 回だけです。', '先試跑:時間到只記錄，不真的送': 'まず試運転:時刻になっても記録だけで送らない', '存起來，要按指紋': '保存する(指紋)', '開始排程，要按指紋': '開始する(指紋)', '同意一次管 30 天。停掉不用指紋。': '1 回の同意で 30 日有効です。停止に指紋は要りません。', '卡住了，先送你寫好的提醒': '止まったら、あなたが書いたリマインダーを送る', '自動送提醒': '自動でリマインダーを送る', '幾分鐘沒動靜算卡住': '何分動きがなければ停滞とするか', '提醒的話': 'リマインダーの文', '例:還在嗎？卡在哪一步？': '例:まだいますか?どこで止まっていますか?', '同一次卡住最多提醒幾次': '1 回の停滞で送る最大回数', '存提醒設定': 'リマインダーを保存', 'BOT 的固定醒來時間': 'BOT の決まった起動時刻', '這是「BOT 串接」外掛的設定:到了時間，每一位 BOT 都會收到一封叫醒的信。清空再存就停掉。': '「BOT 連携」プラグインの設定です。時刻になると、すべての BOT に起こす手紙が届きます。空にして保存すると止まります。', '「BOT 串接」現在關著，所以不會送。': '「BOT 連携」は今オフなので送りません。', '幾點，最多 8 個': '時刻(8 つまで)', '存醒來時間': '時刻を保存', '排程': 'スケジュール', '讀取中…': '読み込み中…', '這版 AIB 還沒有排程': 'この版の AIB にはまだスケジュールがありません', '更新 AIB 以後再打開這一頁。': 'AIB を更新してから、このページを開いてください。', '「AIB 排程」外掛關著': '「AIB スケジュール」プラグインはオフです', '再讀一次': 'もう一度読む', '現在讀不到排程清單': '今はスケジュール一覧を読めません', '排程清單的檔案壞了，AIB 讀不懂': 'スケジュール一覧のファイルが壊れていて、AIB が読めません', '這台電腦還不能新增排程': 'このパソコンではまだ追加できません', '排程要你本人用指紋簽名，AIB 每次送之前都會核對。這台電腦還沒有能簽名的鑰匙，所以不能新增、修改，也不會送。看和停掉都可以。': 'スケジュールは本人の指紋で署名し、AIB は送るたびに確認します。このパソコンには署名できる鍵がまだないため、追加・変更・送信はできません。見ることと停止はできます。', '全部先停了': 'すべて一時停止しました', '清單都還在，時間到也不會送。停的這段時間不會補送。': '一覧は残っていますが、時刻になっても送りません。停止中の分は補いません。', '剛打開，先停著等你看過': 'オンにした直後です。確認するまで止めています', '這些是之前留下的，現在一個都不會送。看過沒問題，按「全部繼續」；不要的可以停掉。': '以前のものが残っています。今は何も送りません。問題なければ「すべて再開」を押し、不要なものは停止してください。', '全部繼續，要按指紋': 'すべて再開(指紋)', '從一個例子開始': '例から始める', '點一下就填好，還可以改': '押すと入力されます。あとで変えられます', '{n} 個排程': '{n} 件のスケジュール', '全部先停': 'すべて一時停止', '電腦睡著或 AIB 沒開的時候都不會跑。醒來後，錯過的只補一次。': 'パソコンのスリープ中や AIB が起動していない間は動きません。その後、逃した分は 1 回だけ補います。', '關著的 AI {c}': '閉じている AI {c}', '跟原本一樣，沒有改。': '元と同じです。変更していません。', '存好了。': '保存しました。', '設好了。': '設定しました。', '設定排程': 'スケジュールを設定', '再同意一次這個排程': 'このスケジュールにもう一度同意', '停掉了。': '停止しました。', '全部接著跑了。': 'すべて再開しました。', '讓全部排程接著跑': 'すべてのスケジュールを再開', '分鐘要 5 到 240，次數要 1 到 5。': '分は 5～240、回数は 1～5 です。', '先寫提醒的話，才能自動送。': '先にリマインダーの文を書いてください。そのあと自動で送れます。', '寫成 09:00 這樣，最多 8 個，用頓號或逗號分開。': '09:00 の形で、8 つまで、読点かコンマで区切ってください。', '中途出錯，沒做完': '途中でエラーになり、終わっていません', '那一輪結束了，沒看到結果': 'その回は終わりましたが、結果は確認できていません', '沒做，AIB 沒有說明原因': '未実行。AIB から理由の説明はありません', 'AIB 沒有說明原因': 'AIB から理由の説明はありません', '沒做成，什麼都沒改。AIB 沒有說明原因，等一下再試一次。': 'できませんでした。何も変更していません。理由の説明がないため、少し後でもう一度試してください。', '清單現在讀得到，不用收起來。': '一覧は今読めるので、退避する必要はありません。', '這一個先停著': 'これは一時停止中', '這一輪做了 {x}': 'この回は {x} 経過', '已經等了 {x}': '{x} 待っています', '恢復後就送': '回復したら送ります', '恢復後就送，大約再 {x}': '回復したら送ります(あと約 {x})', '可以收了就送': '受け取れるようになったら送ります', '這一輪做完再數': 'この回が終わってから数えます', '它沒開著，已經等了 {x}': '開いていないため、{x} 待っています', '打開它就會送。排程不會自己幫你開 AI；不想等，可以換一位做。': '開くと送ります。スケジュールは AI を自動で開きません。待たない場合は別の AI に変えてください。', '看最近的紀錄是什麼原因，修好或換一位做。': '記録で理由を確認し、直すか別の AI に変えてください。', '你的同意剩 {n} 天': '同意はあと {n} 日です', '滿 30 天就會停送。現在按一次指紋，可以再用 30 天。': '30 日たつと送信が止まります。今指紋で確認すると、さらに 30 日使えます。', '先停這一個': 'これだけ一時停止', '繼續，要按指紋': '再開する(指紋)', '先停著了。': '一時停止しました。', '接著跑了。': '再開しました。', '讓這個排程接著跑': 'このスケジュールを再開', '會從清單拿掉。正在做的那一輪會做完。想再用要重新設一次、按指紋。': '一覧から外れます。実行中の回は最後まで続きます。もう一度使うには、設定し直して指紋で確認します。', '為了安全，現在一個都不會送，檔案也原樣留著沒有動。先再讀一次；還是讀不懂，就把壞掉的檔案收到旁邊，從空的清單重新開始。': '安全のため今は一つも送らず、ファイルもそのままです。まずもう一度読んでください。それでも読めない場合は、壊れたファイルを退避して空の一覧から始めます。', '收到旁邊，重新開始': '退避して新しく始める', '把壞掉的檔案收到旁邊？': '壊れたファイルを退避しますか?', '清單會變成空的，要送的要重新設一次、按指紋。壞掉的檔案會留在同一個資料夾，不會刪掉。': '一覧は空になり、送るものは指紋で設定し直します。壊れたファイルは同じフォルダに残り、削除されません。', '收好了，檔名是 {f}。現在可以重新設了。': '退避しました。ファイル名は {f} です。設定し直せます。', '剛剛沒讀到，這是 {x}的': '今は読めませんでした。これは{x}の内容です', '時間到了，AIB 會替你對一位 AI 說一句話。它有沒有做完，這一頁看得到；有事要你處理，上方「排程」會有數字。': '時刻になると、AIB があなたに代わって AI に一言伝えます。終わったかどうかはこのページで分かり、あなたの対応が必要なときは上の「スケジュール」に数字が出ます。', '你以前設好的 {n} 個排程還留著，但現在不會送。按左下角「功能」，在「外掛」打開「AIB 排程」；打開後先停著，你看過、按「全部繼續」才會送。關著的這段時間不會補送。': '以前に設定した {n} 件は残っていますが、今は送りません。左下の「機能」を押し、「プラグイン」で「AIB スケジュール」をオンにしてください。オンにしても止めたままで、確認して「すべて再開」を押すと送ります。オフの間の分は補いません。', '按左下角「功能」，在「外掛」打開「AIB 排程」，才會跑排程。': '左下の「機能」を押し、「プラグイン」で「AIB スケジュール」をオンにするとスケジュールが動きます。', '一位 AI 太久沒動靜，AIB 會送你寫的這句話。它在忙就等它忙完。這是「卡住提醒」的設定，跟左下角「功能」的「外掛」裡是同一份。': 'AI が長く動かないとき、あなたが書いた一言を AIB が送ります。作業中なら終わるまで待ちます。左下の「機能」の「プラグイン」にある「停滞リマインダー」と同じ設定です。', '開著的 AI': '開いている AI', '停著的 AI，要先打開才會送': '停止中の AI(開くまで送りません)', '這位現在停著，時間到會等它打開才送。排程不會替你開 AI。': 'この AI は今停止中です。時刻になっても、開くまで待ってから送ります。スケジュールは AI を自動で開きません。', '去打開它': '開きに行く', '它現在在做事。時間到了會等它忙完才送，不會打斷。': '今作業中です。時刻になっても終わるまで待ち、割り込みません。', '這句話會出現在它的對話裡，最前面會寫是排程送的。如果你正在跟它談別的事，選另一位比較好。': 'この一言は会話の中に表示され、先頭にスケジュールからと書かれます。別の話をしている最中なら、ほかの AI を選ぶほうがよいでしょう。', '一輪做得比這個間隔久，就從做完那一刻再數。': '1 回がこの間隔より長くかかったときは、終わった時点から数えます。', '{n} 個要你處理': '{n} 件の対応が必要', '還留著 {n} 個排程。打開後先停著，你看過、按「全部繼續」才會送。': '{n} 件のスケジュールが残っています。オンにしても止めたままにします。確認して「すべて再開」を押すと送ります。', '這 {n} 個都拿掉？拿掉後要重新設一次。': '{n} 件すべて外しますか?使うには設定し直します。', '全部拿掉': 'すべて外す', '它現在用的是要花錢的 API Key，等訂閱的額度恢復': '今は料金がかかる API キーを使っています。プランの利用枠の回復を待っています', '訂閱的額度回來了，但它還在用要花錢的 API Key': 'プランの利用枠は回復しましたが、まだ料金がかかる API キーを使っています', '它每做一次都要另外付錢，你沒有勾可以用，所以不送': '動くたびに別料金がかかり、使用を許可していないため送りません', '要你處理': 'あなたの対応が必要', '把這位 AI 關掉再打開，它就會換回訂閱，接著送這一次。': 'この AI を閉じて開き直すと、プランに戻り、この 1 回を送ります。', '要讓它送:按「改」，勾「額度用完時，可以用要另外付錢的額度」，再按一次指紋。不想花錢，就換一位做。': '送るには「変更」を押し、「利用上限に達したら、別料金の枠を使ってよい」にチェックを入れ、もう一度指紋で確認してください。お金をかけたくなければ、別の AI を選んでください。', '帳號記著額度用完，等恢復再送。': 'アカウントは利用上限と記録されています。回復したら送ります。', '你沒有勾可以用要另外付錢的額度，所以等訂閱恢復再送。': '別料金の枠の使用を許可していないため、プランの回復を待って送ります。', '額度用完時，可以用要另外付錢的額度': '利用上限に達したら、別料金の枠を使ってよい', '沒勾，額度用完就等恢復，也不會用 API Key。勾了可能會多花錢；這個選擇跟你的指紋一起存。': 'チェックなし:上限に達したら回復を待ち、API キーも使いません。チェックあり:追加料金がかかることがあります。この選択は指紋と一緒に保存されます。', '這位只有要花錢的 API Key，要勾才會送。': 'この AI には料金がかかる API キーしかありません。チェックを入れたときだけ送ります。', '這位 BOT 每一封信都要另外付錢，要勾才會送。': 'この BOT への手紙は 1 通ごとに料金がかかります。チェックを入れたときだけ送ります。', '每送一次都會用到它的額度。': '送るたびにその利用枠を使います。', '它現在是先停著的，存好就會開始送。': '今は一時停止中です。保存すると送信が始まります。', '給回報問題用的代號': '問題を報告するときの番号', '晚了才送': '遅れて送信', '比原定的時間晚': '予定の時刻より遅れました', '信送到了，它一直沒回。可能是它的額度用完，或那個程式沒開': '手紙は届きましたが、返事がありません。利用上限か、そのプログラムが開いていない可能性があります' },
    ko: { '這是舊版設的，還沒有你的指紋': '이전 버전에서 설정한 것이라 아직 지문 확인이 없습니다', '內容跟你同意的那一版不同': '내용이 동의한 버전과 다릅니다', '你的指紋簽章對不上': '지문 서명이 맞지 않습니다', '你的同意滿 30 天了': '동의한 지 30일이 되었습니다', '這個已經停掉過': '이전에 중지한 항목입니다', '找不到要送的那個檔案': '보낼 파일을 찾을 수 없습니다', '那個檔案讀不了': '그 파일을 읽을 수 없습니다', '那個檔案的名字不能用': '그 파일 이름은 쓸 수 없습니다', '它的額度用完了，恢復後送一次': '사용량 한도에 도달했습니다. 회복되면 한 번 보냅니다', '它還在忙，忙完就送': '아직 작업 중입니다. 끝나면 보냅니다', '它在排隊等位子': '빈자리를 기다리는 중입니다', '它正在打開': '여는 중입니다', '它沒開著，打開後就送': '열려 있지 않습니다. 열리면 보냅니다', 'AIB 正在換版，等一下就送': 'AIB 버전을 바꾸는 중입니다. 잠시 뒤 보냅니다', '寫不進硬碟，所以先不送(怕送兩次)': '디스크에 쓸 수 없어 보내지 않습니다(두 번 보낼 수 있어서)', '「BOT 串接」外掛關著，信送不出去': '「BOT 연결」 플러그인이 꺼져 있어 보낼 수 없습니다', '這位 BOT 先暫停了，到「外掛」的「BOT 串接」按「繼續」才會送，只送一次': '이 BOT는 일시 정지 중입니다. “BOT 연결” 플러그인에서 “계속”을 누르면 한 번만 보냅니다', '現在讀不到它的信箱': '지금 메일함을 읽을 수 없습니다', '現在讀不到它的資料': '지금 정보를 읽을 수 없습니다', '信放進去了，還沒送到': '편지를 넣었고 아직 전달되지 않았습니다', '信送到了，等它回': '편지가 도착했습니다. 답을 기다립니다', '做完了': '완료', '試跑:只記錄，沒有送': '시험 실행: 기록만 하고 보내지 않음', '中途額度用完，後來接著做了': '중간에 한도에 걸렸고 나중에 이어서 했습니다', '送到了，沒看到它做完': '보냈지만 끝나는 것은 확인하지 못했습니다', '送了 3 次，都遇到額度用完': '3번 보냈지만 매번 한도에 걸렸습니다', '信沒送成': '편지를 보내지 못했습니다', '找不到這位 AI': '이 AI를 찾을 수 없습니다', '它的模式收不了字': '이 모드는 글을 받을 수 없습니다', '這句話的格式不能送': '이 문장 형식은 보낼 수 없습니다', '它還沒有對話可以放信': '아직 편지를 넣을 대화가 없습니다', '管主機的 AI 不接排程': '호스트를 관리하는 AI는 예약을 받지 않습니다', '現在的畫面是自己換過的，只送給一般權限的 AI': '직접 바꾼 화면을 쓰는 중이라 일반 권한 AI에게만 보냅니다', '最短 5 分鐘，最長 24 小時。': '5분에서 24시간 사이여야 합니다.', '時間或星期不對，再選一次。': '시간이나 요일이 맞지 않습니다. 다시 고르세요.', '先寫要它做什麼，最多 2000 個字。': '할 일을 먼저 쓰세요. 최대 2000자입니다.', '排程滿了，先停掉一個。': '예약이 가득 찼습니다. 먼저 하나를 중지하세요.', '找不到這位 AI。': '이 AI를 찾을 수 없습니다.', '管主機的 AI 不接排程。': '호스트를 관리하는 AI는 예약을 받지 않습니다.', '這個排程已經不在了。': '이 예약은 이제 없습니다.', 'AIB 讀不到排程清單，什麼都沒改。': 'AIB가 예약 목록을 읽을 수 없습니다. 아무것도 바꾸지 않았습니다.', '這台電腦現在不能驗證是不是你本人，所以不能新增、修改或繼續。': '이 컴퓨터에서 지금 본인 확인을 할 수 없어 추가, 수정, 재개를 할 수 없습니다.', '只有這台 AIB 自己的畫面能改排程。': '이 AIB의 화면에서만 예약을 바꿀 수 있습니다.', '「AIB 排程」外掛關著。': '「AIB 예약」 플러그인이 꺼져 있습니다.', '設定剛被別處改過，已經重讀，請再存一次。': '설정이 다른 곳에서 바뀌어 다시 읽었습니다. 한 번 더 저장하세요.', '這個值不能用。': '이 값은 쓸 수 없습니다.', '設定檔讀不到，沒有改。': '설정 파일을 읽을 수 없습니다. 바꾸지 않았습니다.', '只有這台 AIB 自己的畫面能改。': '이 AIB의 화면에서만 바꿀 수 있습니다.', '連不上 AIB，什麼都沒改。': 'AIB에 연결할 수 없습니다. 아무것도 바꾸지 않았습니다.', '一': '월', '二': '화', '三': '수', '四': '목', '五': '금', '六': '토', '日': '일', '{n} 分鐘': '{n}분', '{h} 小時 {m} 分鐘': '{h}시간 {m}분', '{h} 小時': '{h}시간', '{n} 天': '{n}일', '每週{d} {t}': '매주 {d} {t}', '、': ', ', '每天 {t}': '매일 {t}', '每 {x}': '{x}마다', '讀不到這台主機的時間': '이 호스트의 시간을 읽을 수 없습니다', '今天 {t}': '오늘 {t}', '明天 {t}': '내일 {t}', '{n} 天後 {t}': '{n}일 뒤 {t}', '馬上會排好': '곧 정해집니다', '馬上': '곧', '再 {x}': '{x} 뒤', '剛剛': '방금', '{x}前': '{x} 전', '全部先停中': '모두 일시 중지됨', '要你按指紋': '지문 확인 필요', '送不出去': '보낼 수 없음', '等額度': '사용량 대기 중', '它沒開著': '열려 있지 않음', '送到了，還在做': '보냈고 작업 중', '在等': '대기 중', '試跑:只記錄': '시험 실행: 기록만', '還沒跑過': '아직 실행 안 됨', '補做了': '보충 실행함', '不確定做完沒': '끝났는지 불확실', '上次沒做': '지난번 실행 안 됨', '到時間': '시간 됨', '送進去': '보냄', '做完這一輪': '이번 회차 완료', '它現在收不了，等一下再送': '지금은 받을 수 없습니다. 잠시 뒤 보냅니다', '還沒到': '아직', '先選交給哪一位 AI。': '먼저 어느 AI에게 맡길지 고르세요.', '至少選一天。': '하루 이상 고르세요.', '最近 {n} 次': '최근 {n}회', '還沒有紀錄。': '아직 기록이 없습니다.', '什麼時候': '언제', '結果': '결과', '錯過 {n} 次，只補這一次': '{n}회 놓쳤고 이번 한 번만 보충', '「做完了」是說它那一輪好好結束，不代表做對了。': '「완료」는 그 회차가 정상적으로 끝났다는 뜻이며, 결과가 맞다는 뜻은 아닙니다.', '檔案 {f} 的內容': '파일 {f}의 내용', '時間到也不會送': '시간이 되어도 보내지 않습니다', '再同意一次，要按指紋': '다시 동의(지문)', '連續 {n} 次沒做成': '{n}회 연속으로 실행되지 않음', '停掉這個排程？': '이 예약을 중지할까요?', '停掉': '중지', '不要': '아니요', '送法:放一封信叫醒它': '방식: 편지를 넣어 깨움', '送法:直接打字給它': '방식: 직접 입력', '現在不會送': '지금은 보내지 않음', '下次:{x}': '다음: {x}', '改': '수정', '收起紀錄': '기록 접기', '看紀錄': '기록 보기', '每 30 分鐘看一次大家的進度': '30분마다 모두의 진행 상황 보기', '看一次大家的進度，有卡住的列出來。': '모두의 진행 상황을 보고 막힌 것을 적어 주세요.', '每天早上整理昨天做了什麼': '매일 아침 어제 한 일 정리', '把昨天做完的整理成三行。': '어제 끝낸 일을 세 줄로 정리해 주세요.', '每週一列出這週要做的': '매주 월요일 이번 주 할 일 정리', '列出這週要做的事，最急的放前面。': '이번 주에 할 일을 급한 순서대로 적어 주세요.', '每隔一段': '일정 간격', '每天': '매일', '每週': '매주', '改這個排程': '이 예약 수정', '新增排程': '예약 추가', '不改了，回清單': '그만두고 목록으로', '交給誰': '누구에게 맡길지', '選一位 AI': 'AI 선택', '它已經有一個排程，存了會換成這一個。一位 AI 只能有一個。': '이미 예약이 있습니다. 저장하면 이것으로 바뀝니다. AI 하나에 하나만 가능합니다.', '會放一封信到它的對話，再叫醒它。': '대화에 편지를 넣고 깨웁니다.', '會直接打字給它，跟你自己打字一樣。它在忙就等它忙完。': '직접 입력하는 것과 똑같이 입력합니다. 바쁘면 끝날 때까지 기다립니다.', '要它做什麼': '할 일', '例:看一次大家的進度，有卡住的列出來。': '예: 모두의 진행 상황을 보고 막힌 것을 적어 주세요.', '多久一次': '얼마나 자주', '單位': '단위', '分鐘': '분', '小時': '시간', '星期{d}': '{d}요일', '幾點': '몇 시에', '時間照 AIB 那台主機的時鐘。夏令時間換日那天也只跑一次。': '시간은 AIB가 실행되는 호스트의 시계를 따릅니다. 서머타임이 바뀌는 날에도 한 번만 실행됩니다.', '先試跑:時間到只記錄，不真的送': '먼저 시험 실행: 시간이 되면 기록만 하고 보내지 않음', '存起來，要按指紋': '저장(지문)', '開始排程，要按指紋': '시작(지문)', '同意一次管 30 天。停掉不用指紋。': '한 번 동의하면 30일 동안 유효합니다. 중지에는 지문이 필요 없습니다.', '卡住了，先送你寫好的提醒': '막히면 미리 쓴 알림 보내기', '自動送提醒': '알림 자동 보내기', '幾分鐘沒動靜算卡住': '몇 분 조용하면 막힌 것으로 볼지', '提醒的話': '알림 문구', '例:還在嗎？卡在哪一步？': '예: 아직 있나요? 어느 단계에서 막혔나요?', '同一次卡住最多提醒幾次': '한 번 막혔을 때 최대 알림 횟수', '存提醒設定': '알림 설정 저장', 'BOT 的固定醒來時間': 'BOT가 깨어나는 고정 시간', '這是「BOT 串接」外掛的設定:到了時間，每一位 BOT 都會收到一封叫醒的信。清空再存就停掉。': '「BOT 연결」 플러그인의 설정입니다. 시간이 되면 모든 BOT에게 깨우는 편지가 갑니다. 비우고 저장하면 중지됩니다.', '「BOT 串接」現在關著，所以不會送。': '「BOT 연결」이 지금 꺼져 있어 보내지 않습니다.', '幾點，最多 8 個': '시간, 최대 8개', '存醒來時間': '시간 저장', '排程': '예약', '讀取中…': '읽는 중…', '這版 AIB 還沒有排程': '이 버전의 AIB에는 아직 예약이 없습니다', '更新 AIB 以後再打開這一頁。': 'AIB를 업데이트한 뒤 이 페이지를 다시 여세요.', '「AIB 排程」外掛關著': '「AIB 예약」 플러그인이 꺼져 있습니다', '再讀一次': '다시 읽기', '現在讀不到排程清單': '지금 예약 목록을 읽을 수 없습니다', '排程清單的檔案壞了，AIB 讀不懂': '예약 목록 파일이 손상되어 AIB가 읽을 수 없습니다', '這台電腦還不能新增排程': '이 컴퓨터에서는 아직 예약을 추가할 수 없습니다', '排程要你本人用指紋簽名，AIB 每次送之前都會核對。這台電腦還沒有能簽名的鑰匙，所以不能新增、修改，也不會送。看和停掉都可以。': '예약은 본인의 지문으로 서명하고 AIB가 보낼 때마다 확인합니다. 이 컴퓨터에는 아직 서명할 수 있는 키가 없어 추가, 수정, 전송을 할 수 없습니다. 보기와 중지는 됩니다.', '全部先停了': '모두 일시 중지했습니다', '清單都還在，時間到也不會送。停的這段時間不會補送。': '목록은 그대로지만 시간이 되어도 보내지 않습니다. 멈춘 동안의 것은 보충하지 않습니다.', '剛打開，先停著等你看過': '방금 켰습니다. 확인할 때까지 멈춰 둡니다', '這些是之前留下的，現在一個都不會送。看過沒問題，按「全部繼續」；不要的可以停掉。': '예전에 남아 있던 것들이며 지금은 하나도 보내지 않습니다. 괜찮으면 “모두 재개”를 누르고, 필요 없는 것은 중지하세요.', '全部繼續，要按指紋': '모두 재개(지문)', '從一個例子開始': '예시로 시작', '點一下就填好，還可以改': '누르면 채워지고, 수정할 수 있습니다', '{n} 個排程': '예약 {n}개', '全部先停': '모두 일시 중지', '電腦睡著或 AIB 沒開的時候都不會跑。醒來後，錯過的只補一次。': '컴퓨터가 잠자거나 AIB가 꺼져 있으면 실행되지 않습니다. 이후 놓친 것은 한 번만 보충합니다.', '關著的 AI {c}': '닫힌 AI {c}', '跟原本一樣，沒有改。': '전과 같습니다. 바꾸지 않았습니다.', '存好了。': '저장했습니다.', '設好了。': '설정했습니다.', '設定排程': '예약 설정', '再同意一次這個排程': '이 예약에 다시 동의', '停掉了。': '중지했습니다.', '全部接著跑了。': '모두 다시 실행됩니다.', '讓全部排程接著跑': '모든 예약 재개', '分鐘要 5 到 240，次數要 1 到 5。': '분은 5~240, 횟수는 1~5여야 합니다.', '先寫提醒的話，才能自動送。': '알림 문구를 먼저 써야 자동으로 보낼 수 있습니다.', '寫成 09:00 這樣，最多 8 個，用頓號或逗號分開。': '09:00처럼 쓰고, 최대 8개를 쉼표로 구분하세요.', '中途出錯，沒做完': '중간에 오류가 나서 끝내지 못했습니다', '那一輪結束了，沒看到結果': '그 회차는 끝났지만 결과를 확인하지 못했습니다', '沒做，AIB 沒有說明原因': '하지 않았습니다. AIB가 이유를 밝히지 않았습니다', 'AIB 沒有說明原因': 'AIB가 이유를 밝히지 않았습니다', '沒做成，什麼都沒改。AIB 沒有說明原因，等一下再試一次。': '되지 않았고 아무것도 바뀌지 않았습니다. AIB가 이유를 밝히지 않았으니 잠시 후 다시 시도하세요.', '清單現在讀得到，不用收起來。': '지금은 목록을 읽을 수 있으니 치워 둘 필요가 없습니다.', '這一個先停著': '이것은 일시 중지됨', '這一輪做了 {x}': '이번 회차 {x} 진행', '已經等了 {x}': '{x}째 기다리는 중', '恢復後就送': '회복되면 보냅니다', '恢復後就送，大約再 {x}': '회복되면 보냅니다(약 {x} 후)', '可以收了就送': '받을 수 있게 되면 보냅니다', '這一輪做完再數': '이번 회차가 끝난 뒤부터 셉니다', '它沒開著，已經等了 {x}': '열려 있지 않아 {x}째 기다리는 중', '打開它就會送。排程不會自己幫你開 AI；不想等，可以換一位做。': '열면 보냅니다. 예약은 AI를 대신 열지 않습니다. 기다리지 않으려면 다른 AI로 바꾸세요.', '看最近的紀錄是什麼原因，修好或換一位做。': '기록에서 이유를 확인하고 고치거나 다른 AI로 바꾸세요.', '你的同意剩 {n} 天': '동의가 {n}일 남았습니다', '滿 30 天就會停送。現在按一次指紋，可以再用 30 天。': '30일이 지나면 보내지 않습니다. 지금 지문을 한 번 누르면 30일 더 쓸 수 있습니다.', '先停這一個': '이것만 일시 중지', '繼續，要按指紋': '다시 시작(지문)', '先停著了。': '일시 중지했습니다.', '接著跑了。': '다시 실행합니다.', '讓這個排程接著跑': '이 예약 다시 시작', '會從清單拿掉。正在做的那一輪會做完。想再用要重新設一次、按指紋。': '목록에서 빠집니다. 진행 중인 회차는 끝까지 합니다. 다시 쓰려면 새로 설정하고 지문을 눌러야 합니다.', '為了安全，現在一個都不會送，檔案也原樣留著沒有動。先再讀一次；還是讀不懂，就把壞掉的檔案收到旁邊，從空的清單重新開始。': '안전을 위해 지금은 하나도 보내지 않으며 파일도 그대로 두었습니다. 먼저 다시 읽어 보고, 그래도 읽을 수 없으면 손상된 파일을 옆으로 치우고 빈 목록에서 다시 시작합니다.', '收到旁邊，重新開始': '옆으로 치우고 새로 시작', '把壞掉的檔案收到旁邊？': '손상된 파일을 옆으로 치울까요?', '清單會變成空的，要送的要重新設一次、按指紋。壞掉的檔案會留在同一個資料夾，不會刪掉。': '목록이 비워지며, 보낼 것은 지문으로 새로 설정해야 합니다. 손상된 파일은 같은 폴더에 남고 지워지지 않습니다.', '收好了，檔名是 {f}。現在可以重新設了。': '치웠습니다. 파일 이름은 {f}입니다. 이제 다시 설정할 수 있습니다.', '剛剛沒讀到，這是 {x}的': '방금 읽지 못했습니다. {x}의 내용입니다', '時間到了，AIB 會替你對一位 AI 說一句話。它有沒有做完，這一頁看得到；有事要你處理，上方「排程」會有數字。': '시간이 되면 AIB가 대신 AI에게 한마디를 전합니다. 끝났는지는 이 페이지에서 볼 수 있고, 직접 처리할 일이 있으면 위의 「예약」에 숫자가 나타납니다.', '你以前設好的 {n} 個排程還留著，但現在不會送。按左下角「功能」，在「外掛」打開「AIB 排程」；打開後先停著，你看過、按「全部繼續」才會送。關著的這段時間不會補送。': '전에 설정한 예약 {n}개는 남아 있지만 지금은 보내지 않습니다. 왼쪽 아래 “기능”을 누르고 “플러그인”에서 “AIB 예약”을 켜세요. 켜도 멈춘 채로 두며, 확인하고 “모두 재개”를 눌러야 보냅니다. 꺼져 있던 동안의 것은 보충하지 않습니다.', '按左下角「功能」，在「外掛」打開「AIB 排程」，才會跑排程。': '왼쪽 아래 “기능”을 누르고 “플러그인”에서 “AIB 예약”을 켜야 예약이 실행됩니다.', '一位 AI 太久沒動靜，AIB 會送你寫的這句話。它在忙就等它忙完。這是「卡住提醒」的設定，跟左下角「功能」的「外掛」裡是同一份。': 'AI가 오래 조용하면 당신이 쓴 한마디를 AIB가 보냅니다. 작업 중이면 끝날 때까지 기다립니다. 왼쪽 아래 “기능”의 “플러그인”에 있는 「멈춤 알림」과 같은 설정입니다.', '開著的 AI': '열려 있는 AI', '停著的 AI，要先打開才會送': '중지된 AI(열어야 보냅니다)', '這位現在停著，時間到會等它打開才送。排程不會替你開 AI。': '이 AI는 지금 중지되어 있습니다. 시간이 되어도 열릴 때까지 기다렸다가 보냅니다. 예약은 AI를 대신 열지 않습니다.', '去打開它': '열러 가기', '它現在在做事。時間到了會等它忙完才送，不會打斷。': '지금 작업 중입니다. 시간이 되어도 끝난 뒤에 보내며 끼어들지 않습니다.', '這句話會出現在它的對話裡，最前面會寫是排程送的。如果你正在跟它談別的事，選另一位比較好。': '이 말은 그 AI의 대화에 나타나며, 맨 앞에 예약이 보냈다고 적힙니다. 다른 이야기를 하고 있다면 다른 AI를 고르는 편이 좋습니다.', '一輪做得比這個間隔久，就從做完那一刻再數。': '한 회차가 이 간격보다 오래 걸리면 끝난 시점부터 셉니다.', '{n} 個要你處理': '{n}개 처리 필요', '還留著 {n} 個排程。打開後先停著，你看過、按「全部繼續」才會送。': '예약 {n}개가 남아 있습니다. 켜도 멈춘 채로 두며, 확인하고 “모두 재개”를 눌러야 보냅니다.', '這 {n} 個都拿掉？拿掉後要重新設一次。': '{n}개를 모두 뺄까요? 다시 쓰려면 새로 설정해야 합니다.', '全部拿掉': '모두 빼기', '它現在用的是要花錢的 API Key，等訂閱的額度恢復': '지금은 돈이 드는 API 키를 쓰고 있습니다. 구독 사용량이 회복되기를 기다립니다', '訂閱的額度回來了，但它還在用要花錢的 API Key': '구독 사용량은 회복됐지만 아직 돈이 드는 API 키를 쓰고 있습니다', '它每做一次都要另外付錢，你沒有勾可以用，所以不送': '일할 때마다 따로 돈이 들고, 사용을 허락하지 않아서 보내지 않습니다', '要你處理': '처리가 필요합니다', '把這位 AI 關掉再打開，它就會換回訂閱，接著送這一次。': '이 AI를 닫았다가 다시 열면 구독으로 돌아가고 이번 것을 보냅니다.', '要讓它送:按「改」，勾「額度用完時，可以用要另外付錢的額度」，再按一次指紋。不想花錢，就換一位做。': '보내려면 「변경」을 누르고 「한도를 다 쓰면 따로 돈이 드는 사용량을 써도 된다」에 체크한 뒤 지문을 한 번 더 확인하세요. 돈을 쓰고 싶지 않으면 다른 AI를 고르세요.', '帳號記著額度用完，等恢復再送。': '계정이 사용 한도에 도달한 것으로 기록되어 있습니다. 회복되면 보냅니다.', '你沒有勾可以用要另外付錢的額度，所以等訂閱恢復再送。': '따로 돈이 드는 사용량을 허락하지 않았으므로 구독이 회복되면 보냅니다.', '額度用完時，可以用要另外付錢的額度': '한도를 다 쓰면 따로 돈이 드는 사용량을 써도 된다', '沒勾，額度用完就等恢復，也不會用 API Key。勾了可能會多花錢；這個選擇跟你的指紋一起存。': '체크하지 않으면 한도에서 회복을 기다리고 API 키도 쓰지 않습니다. 체크하면 돈이 더 들 수 있습니다. 이 선택은 지문과 함께 저장됩니다.', '這位只有要花錢的 API Key，要勾才會送。': '이 AI는 돈이 드는 API 키만 있습니다. 체크해야 보냅니다.', '這位 BOT 每一封信都要另外付錢，要勾才會送。': '이 BOT에 보내는 편지는 한 통마다 돈이 듭니다. 체크해야 보냅니다.', '每送一次都會用到它的額度。': '보낼 때마다 그 AI의 사용량을 씁니다.', '它現在是先停著的，存好就會開始送。': '지금은 멈춰 둔 상태입니다. 저장하면 보내기 시작합니다.', '給回報問題用的代號': '문제를 알릴 때 쓰는 코드', '晚了才送': '늦게 보냄', '比原定的時間晚': '예정보다 늦었습니다', '信送到了，它一直沒回。可能是它的額度用完，或那個程式沒開': '편지는 도착했지만 답이 없습니다. 사용량을 다 썼거나 그 프로그램이 열려 있지 않을 수 있습니다' },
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
    bot_paused: '這位 BOT 先暫停了，到「外掛」的「BOT 串接」按「繼續」才會送，只送一次', letters_not_read: '現在讀不到它的信箱', seat_not_read: '現在讀不到它的資料', letter_queued: '信放進去了，還沒送到', letter_open: '信送到了，等它回',
    account_costs: '它現在用的是要花錢的 API Key，等訂閱的額度恢復', account_back: '訂閱的額度回來了，但它還在用要花錢的 API Key', costs_not_ticked: '它每做一次都要另外付錢，你沒有勾可以用，所以不送',
  };
  // 上一次怎麼了(last、hist 的 end):[字, 樣子] y 好了 / w 不確定、等 / x 沒做
  const ENDS = {
    sent: ['做完了', 'y'], planned: ['試跑:只記錄，沒有送', 'y'], went_on: ['中途額度用完，後來接著做了', 'y'], end_unknown: ['送到了，沒看到它做完', 'w'], ended_unseen: ['那一輪結束了，沒看到結果', 'w'], turn_failed: ['中途出錯，沒做完', 'x'],
    account_limit_again: ['送了 3 次，都遇到額度用完', 'x'], letter_failed: ['信沒送成', 'x'], letter_not_answered: ['信送到了，它一直沒回。可能是它的額度用完，或那個程式沒開', 'x'], seat_not_found: ['找不到這位 AI', 'x'],
    seat_mode_takes_no_input: ['它的模式收不了字', 'x'], seat_takes_no_input: ['它的模式收不了字', 'x'], text_refused: ['這句話的格式不能送', 'x'], bot_no_conversation: ['它還沒有對話可以放信', 'x'],
    host_seat_no_tick: ['管主機的 AI 不接排程', 'x'], user_page_serves_safe_only: ['現在的畫面是自己換過的，只送給一般權限的 AI', 'x'],
  };
  const endOf = (c) => { if (ENDS[c]) return [tr(ENDS[c][0]), ENDS[c][1]]; if (HELD[c]) return [tr(HELD[c][0]), 'x']; return [tr('沒做，AIB 沒有說明原因'), 'x']; };
  // 等額度:會自己好;要他決定或動手的:錢
  const QUOTA = ['account_limit', 'account_costs'], MONEY = ['account_back', 'costs_not_ticked'];
  const own = (o, k) => Object.prototype.hasOwnProperty.call(o, k);
  // 認不得的代碼不放進句子裡，收在展開裡，回報問題時才有東西可以給(同「專案」分頁)
  const codeOf = (t) => [t.not_sent && !own(HELD, t.not_sent) ? t.not_sent : '', t.waits && !own(WAITS, t.waits) ? t.waits : '', t.last && !own(ENDS, t.last) && !own(HELD, t.last) ? t.last : ''].filter(Boolean).join(' · ');
  const codeBox = (c) => (c ? `<details class="lvcode"><summary>${esc(tr('給回報問題用的代號'))}</summary><p class="dim sm">${esc(c)}</p></details>` : '');
  const SENT = ['turn_failed', 'account_limit_again', 'letter_not_answered']; // 送進去了，是後面沒做成
  const ERR = {
    every_min_out_of_range: '最短 5 分鐘，最長 24 小時。', daily_time: '時間或星期不對，再選一次。', text_length: '先寫要它做什麼，最多 2000 個字。', too_many: '排程滿了，先停掉一個。', too_many_ticks: '排程滿了，先停掉一個。',
    seat_not_found: '找不到這位 AI。', host_seat_no_tick: '管主機的 AI 不接排程。', no_tick: '這個排程已經不在了。', list_reads: '清單現在讀得到，不用收起來。', list_unreadable: 'AIB 讀不到排程清單，什麼都沒改。',
    owner_check_unavailable: '這台電腦現在不能驗證是不是你本人，所以不能新增、修改或繼續。', seat_tick_built_in_page_only: '只有這台 AIB 自己的畫面能改排程。', plugin_off: '「AIB 排程」外掛關著。',
    revision_conflict: '設定剛被別處改過，已經重讀，請再存一次。', bad_plugin_setting: '這個值不能用。', store_unreadable: '設定檔讀不到，沒有改。', page_only: '只有這台 AIB 自己的畫面能改。',
  };
  const errOf = (e) => {
    const own = typeof window === 'object' && window.r40owner && window.r40owner.said ? window.r40owner.said(e) : '';
    const c = String((e && e.code) || '');
    errOf.code = own || ERR[c] ? '' : c;
    return own || (ERR[c] ? tr(ERR[c]) : c ? tr('沒做成，什麼都沒改。AIB 沒有說明原因，等一下再試一次。') : tr('連不上 AIB，什麼都沒改。'));
  };

  /* ---------- 時間的說法 ---------- */
  const DOW = ['一', '二', '三', '四', '五', '六', '日'];
  const howLong = (s) => { const m = Math.max(1, Math.round(s / 60)); if (m < 60) return tr('{n} 分鐘', { n: m }); const h = Math.floor(m / 60), r = m % 60; if (h < 48) return r ? tr('{h} 小時 {m} 分鐘', { h, m: r }) : tr('{h} 小時', { h }); return tr('{n} 天', { n: Math.round(h / 24) }); };
  const often = (t) => (t.daily ? (t.days ? tr('每週{d} {t}', { d: [...String(t.days)].map((c) => tr(DOW[+c - 1] || '')).join(tr('、')), t: t.daily }) : tr('每天 {t}', { t: t.daily })) : tr('每 {x}', { x: howLong(t.every_min * 60) }));
  function nextOf(t, now) {
    if (QUOTA.includes(t.waits)) return t.free_at > now ? tr('恢復後就送，大約再 {x}', { x: howLong(t.free_at - now) }) : tr('恢復後就送');
    if (MONEY.includes(t.waits)) return tr('要你處理');
    if (t.waits && !t.handed_at) return tr('可以收了就送');
    if (t.handed_at && !t.daily && !(t.next_at > now)) return tr('這一輪做完再數');
    if (t.daily) { const d = t.next_in_days; if (d == null) return tr('讀不到這台主機的時間'); return d === 0 ? tr('今天 {t}', { t: t.daily }) : d === 1 ? tr('明天 {t}', { t: t.daily }) : tr('{n} 天後 {t}', { n: d, t: t.daily }); }
    if (!t.next_at) return tr('馬上會排好');
    const s = t.next_at - now; return s <= 60 ? tr('馬上') : tr('再 {x}', { x: howLong(s) });
  }
  const ago = (at, now) => { const s = now - at; return s < 90 ? tr('剛剛') : tr('{x}前', { x: howLong(s) }); };

  /* 一張卡現在的樣子:{t 字, lv 等級(左欄用 shell 的 lv), c 顏色} */
  function stateOf(t, L) {
    if (L.paused) return { t: tr('全部先停中'), lv: 'idle', c: 'dim' };
    if (t.off) return { t: tr('這一個先停著'), lv: 'idle', c: 'dim' };
    if (t.not_sent) return HELD[t.not_sent] && HELD[t.not_sent][1] ? { t: tr('要你按指紋'), lv: 'you', c: 'yo' } : { t: tr('送不出去'), lv: 'red', c: 'no' };
    if (QUOTA.includes(t.waits)) return { t: tr('等額度'), lv: 'look', c: 'yo' };
    if (MONEY.includes(t.waits)) return { t: tr('要你處理'), lv: 'you', c: 'yo' };
    if (t.waits === 'seat_not_running') return { t: tr('它沒開著'), lv: 'red', c: 'no' };
    if (t.handed_at) return { t: tr('送到了，還在做'), lv: 'go', c: 'yo' };
    if (t.waits) return { t: tr('在等'), lv: 'look', c: 'yo' };
    if (t.record_only) return { t: tr('試跑:只記錄'), lv: 'idle', c: 'dim' };
    if (!t.last) return { t: tr('還沒跑過'), lv: 'idle', c: 'dim' };
    const e = endOf(t.last)[1];
    return e === 'y' ? { t: t.last_missed > 1 ? tr('補做了') : t.last_missed ? tr('晚了才送') : tr('做完了'), lv: 'ok', c: 'ok' } : e === 'w' ? { t: tr('不確定做完沒'), lv: 'look', c: 'yo' } : { t: tr('上次沒做'), lv: 'red', c: 'no' };
  }
  // 1 = 只有這一次晚了，中間沒有錯過別次
  const miss = (n) => (n > 1 ? tr('錯過 {n} 次，只補這一次', { n }) : n ? tr('比原定的時間晚') : '');
  /* 三個圈:到時間、送進去、真的做完。y 好了 w 在等 x 沒成 */
  function rings(t, now) {
    if (t.handed_at) return [['y', '到時間', miss(t.missed)], ['y', '送進去', ago(t.handed_at, now)], ['w', '做完這一輪', t.waits && t.waits !== 'seat_in_turn' ? tr(WAITS[t.waits] || '在等') : tr('這一輪做了 {x}', { x: howLong(now - t.handed_at) })]];
    if (t.waits) return [['y', '到時間', miss(t.missed)], ['w', '送進去', (WAITS[t.waits] ? tr(WAITS[t.waits]) : tr('它現在收不了，等一下再送')) + (t.due_at && now - t.due_at >= 120 ? ' · ' + tr('已經等了 {x}', { x: howLong(now - t.due_at) }) : '')], ['', '做完這一輪', '']];
    if (!t.last) return [['', '到時間', tr('還沒到')], ['', '送進去', ''], ['', '做完這一輪', '']];
    const [w, k] = endOf(t.last), when = t.last_at ? ago(t.last_at, now) : '';
    if (k === 'y') return [['y', '到時間', miss(t.last_missed)], ['y', '送進去', ''], ['y', '做完這一輪', when + (t.last === 'sent' ? '' : ' · ' + w)]];
    if (k === 'w') return [['y', '到時間', miss(t.last_missed)], ['y', '送進去', ''], ['w', '做完這一輪', w]];
    if (SENT.includes(t.last)) return [['y', '到時間', miss(t.last_missed)], ['y', '送進去', ''], ['x', '做完這一輪', when + (when ? ' · ' : '') + w]];
    return [['y', '到時間', miss(t.last_missed)], ['x', '送進去', w], ['', '做完這一輪', when]];
  }

  /* ---------- 表單 ---------- */
  const F0 = () => ({ seat: '', old: '', text: '', file: '', kind: 'every', num: '30', unit: 'm', at: '09:00', days: '1', rec: false, pay: false, off: false, err: '' });
  const formOf = (t) => Object.assign(F0(), {
    seat: t.seat_id, old: t.seat_id, text: t.text || '', file: t.file || '', rec: t.record_only === true, pay: t.pay === true, off: t.off === true, kind: t.daily ? (t.days ? 'week' : 'day') : 'every',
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
    if (f.pay) b.pay = true;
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
    return `<table class="tb"><tr><th>${esc(tr('什麼時候'))}</th><th>${esc(tr('結果'))}</th></tr>${H.map((h) => `<tr><td>${esc(ago(h.at, now))}</td><td>${esc(endOf(h.end)[0])}${h.missed ? ' · ' + esc(miss(h.missed)) : ''}</td></tr>`).join('')}</table>`
      + `<p class="dim sm">${esc(tr('「做完了」是說它那一輪好好結束，不代表做對了。'))}</p>`;
  }
  function card(t, st, now) {
    const s = stateOf(t, st.L), who = st.name(t.seat_id), bot = st.bot(t.seat_id), id = ` data-seat="${esc(t.seat_id)}"`, see = st.see === t.seat_id, held = t.not_sent && HELD[t.not_sent];
    const days = t.until ? Math.ceil((t.until - now) / 86400) : null, say = t.file ? tr('檔案 {f} 的內容', { f: t.file }) : t.text;
    let box = '';
    if (t.off) box = '';
    else if (t.not_sent) box = `<div class="nb ${held && held[1] ? 'y' : 'r'}"><b>${esc(tr('時間到也不會送'))}</b><p>${esc(held ? tr(held[0]) : tr('AIB 沒有說明原因'))}</p>${held && held[1] ? btn('again', tr('再同意一次，要按指紋'), 'go', id) : ''}</div>`;
    else if (t.stuck >= 3) box = `<div class="nb r"><b>${esc(tr('連續 {n} 次沒做成', { n: t.stuck }))}</b><p>${esc(tr('看最近的紀錄是什麼原因，修好或換一位做。'))}</p></div>`;
    else if (t.waits === 'seat_not_running' && t.due_at && now - t.due_at >= 600) box = `<div class="nb r"><b>${esc(tr('它沒開著，已經等了 {x}', { x: howLong(now - t.due_at) }))}</b><p>${esc(tr('打開它就會送。排程不會自己幫你開 AI；不想等，可以換一位做。'))}</p>${btn('stopped', tr('去打開它'))}</div>`;
    else if (QUOTA.includes(t.waits)) box = `<p class="dim sm">${esc(tr(t.waits === 'account_limit' ? '帳號記著額度用完，等恢復再送。' : '你沒有勾可以用要另外付錢的額度，所以等訂閱恢復再送。'))}</p>`;
    else if (MONEY.includes(t.waits)) box = `<div class="nb y"><b>${esc(tr(WAITS[t.waits]))}</b><p>${esc(tr(t.waits === 'account_back' ? '把這位 AI 關掉再打開，它就會換回訂閱，接著送這一次。' : '要讓它送:按「改」，勾「額度用完時，可以用要另外付錢的額度」，再按一次指紋。不想花錢，就換一位做。'))}</p></div>`;
    if (!box && !t.off && days != null && days > 0 && days <= 3) box = `<div class="nb y"><b>${esc(tr('你的同意剩 {n} 天', { n: days }))}</b><p>${esc(tr('滿 30 天就會停送。現在按一次指紋，可以再用 30 天。'))}</p>${st.L.can_sign === false ? '' : btn('again', tr('再同意一次，要按指紋'), 'go', id)}</div>`;
    const ask = st.ask === t.seat_id ? `<div class="nb y" role="alertdialog" aria-label="${esc(tr('停掉這個排程？'))}"><b>${esc(tr('停掉這個排程？'))}</b><p>${esc(tr('會從清單拿掉。正在做的那一輪會做完。想再用要重新設一次、按指紋。'))}</p><div class="bt">${btn('stopyes', tr('停掉'), 's bad', id)}${btn('stopno', tr('不要'), 's', id)}</div></div>` : '';
    return `<article class="job${st.L.paused || t.not_sent || t.off ? ' off' : ''}${st.at === t.seat_id ? ' sel' : ''}" data-r40sj="${esc(t.seat_id)}"><div class="j1"><div><b class="t">${esc(say)}</b><span class="wh">${esc(who)} · ${esc(often(t))}<br><span class="via">${esc(bot ? tr('送法:放一封信叫醒它') : tr('送法:直接打字給它'))}</span></span></div><b class="${s.c}">${esc(s.t)}</b></div>`
      + `<div class="trk">${rings(t, now).map((r) => `<div class="${r[0]}"><i aria-hidden="true">${HM[r[0]] || ''}</i>${esc(tr(r[1]))}<small>${esc(r[2])}</small></div>`).join('')}</div>${box}${codeBox(codeOf(t))}${ask}`
      + `<div class="ft"><span>${esc(st.L.paused || t.not_sent || t.off ? tr('現在不會送') : tr('下次:{x}', { x: nextOf(t, now) }))}${days != null && days <= 7 && days > 3 ? ' · ' + esc(tr('你的同意剩 {n} 天', { n: days })) : ''}<br>${hist(t)}</span>`
      + `${btn('edit', tr('改'), 's', id + (st.L.can_sign === false ? ' disabled' : ''))}${t.off ? btn('on1', tr('繼續，要按指紋'), 's', id + (st.busy || st.L.can_sign === false ? ' disabled' : '')) : btn('off1', tr('先停這一個'), 's', id + (st.busy ? ' disabled' : ''))}${btn('stop', tr('停掉'), 's bad', id)}${btn('see', see ? tr('收起紀錄') : tr('看紀錄'), 's', id + ` aria-expanded="${see}"`)}</div>${see ? log(t, now) : ''}</article>`;
  }
  // 這一位每做一次都要另外付錢(aibd 說的:只有 API Key 的 AI、按次收費的 BOT)
  const costs = (st, id) => (st.L.key_seats || []).includes(id) || (st.L.key_brands || []).includes(st.brand ? st.brand(id) : '');
  const EX = [['每 30 分鐘看一次大家的進度', '看一次大家的進度，有卡住的列出來。', 'every'], ['每天早上整理昨天做了什麼', '把昨天做完的整理成三行。', 'day'], ['每週一列出這週要做的', '列出這週要做的事，最急的放前面。', 'week']];
  function formHtml(st) {
    const f = st.form, seats = st.seats(), has = f.seat && f.seat !== f.old && st.L.ticks.some((t) => t.seat_id === f.seat), K = [['every', '每隔一段'], ['day', '每天'], ['week', '每週']];
    if (f.seat && !seats.some((s) => s.id === f.seat)) seats.unshift({ id: f.seat, n: st.name(f.seat) });
    const one = seats.find((s) => s.id === f.seat) || {}, opt = (s) => `<option value="${esc(s.id)}"${s.id === f.seat ? ' selected' : ''}>${esc(s.n)}${s.bot ? ' · BOT' : ''}${s.say ? ' · ' + esc(s.say) : ''}</option>`, grp = (n, L) => (L.length ? `<optgroup label="${esc(tr(n))}">${L.map(opt).join('')}</optgroup>` : '');
    return `<form class="fm" data-r40sform><div class="top"><h2>${esc(tr(f.old ? '改這個排程' : '新增排程'))}</h2>${btn('fx', tr('不改了，回清單'))}</div>`
      + `<h3><label for="r40sw">${esc(tr('交給誰'))}</label></h3><select id="r40sw" class="in" data-r40sf="seat"${f.old ? ' disabled' : ''}><option value="">${esc(tr('選一位 AI'))}</option>${grp('開著的 AI', seats.filter((s) => !s.off))}${grp('停著的 AI，要先打開才會送', seats.filter((s) => s.off))}</select>`
      + `<p class="dim sm">${esc(has || !one.off ? has ? tr('它已經有一個排程，存了會換成這一個。一位 AI 只能有一個。') : f.seat && st.bot(f.seat) ? tr('會放一封信到它的對話，再叫醒它。') : tr('會直接打字給它，跟你自己打字一樣。它在忙就等它忙完。') : '')}</p>`
      + `${one.off ? `<div class="nb y"><p>${esc(tr('這位現在停著，時間到會等它打開才送。排程不會替你開 AI。'))}</p>${btn('stopped', tr('去打開它'))}</div>` : f.seat && !st.bot(f.seat) ? `<p class="dim sm">${one.busy ? esc(tr('它現在在做事。時間到了會等它忙完才送，不會打斷。')) + ' ' : ''}${esc(tr('這句話會出現在它的對話裡，最前面會寫是排程送的。如果你正在跟它談別的事，選另一位比較好。'))}</p>` : ''}`
      + `<h3><label for="r40st">${esc(tr('要它做什麼'))}</label></h3>${f.file ? `<p>${esc(tr('檔案 {f} 的內容', { f: f.file }))}</p>` : `<textarea id="r40st" rows="3" data-r40sf="text" placeholder="${esc(tr('例:看一次大家的進度，有卡住的列出來。'))}">${esc(f.text)}</textarea>`}`
      + `<h3>${esc(tr('多久一次'))}</h3><div class="tl" role="group" aria-label="${esc(tr('多久一次'))}">${K.map((k) => `<button type="button" data-r40s="kind" data-v="${k[0]}" aria-pressed="${f.kind === k[0]}"><b>${esc(tr(k[1]))}</b></button>`).join('')}</div>`
      + `<div class="ln">${f.kind === 'every'
        ? `<input type="number" id="r40sn" min="1" max="1440" data-r40sf="num" value="${esc(f.num)}" aria-label="${esc(tr('多久一次'))}"> <select class="in" id="r40su" data-r40sf="unit" aria-label="${esc(tr('單位'))}"><option value="m"${f.unit === 'm' ? ' selected' : ''}>${esc(tr('分鐘'))}</option><option value="h"${f.unit === 'h' ? ' selected' : ''}>${esc(tr('小時'))}</option></select>`
        : `${f.kind === 'week' ? DOW.map((d, i) => `<button type="button" class="d" data-r40s="day" data-v="${i + 1}" aria-pressed="${f.days.includes(String(i + 1))}" aria-label="${esc(tr('星期{d}', { d: tr(d) }))}">${esc(tr(d))}</button>`).join('') : ''}<input type="time" id="r40sa" data-r40sf="at" value="${esc(f.at)}" aria-label="${esc(tr('幾點'))}">`}</div>`
      + `${f.kind === 'every' ? `<p class="dim sm">${esc(tr('一輪做得比這個間隔久，就從做完那一刻再數。'))}</p>` : `<p class="dim sm">${esc(tr('時間照 AIB 那台主機的時鐘。夏令時間換日那天也只跑一次。'))}</p>`}`
      + `<label class="ck"><input type="checkbox" id="r40sr" data-r40sf="rec"${f.rec ? ' checked' : ''}> ${esc(tr('先試跑:時間到只記錄，不真的送'))}</label>`
      + `<label class="ck"><input type="checkbox" id="r40sy" data-r40sf="pay"${f.pay ? ' checked' : ''}> ${esc(tr('額度用完時，可以用要另外付錢的額度'))}</label>${f.seat && costs(st, f.seat) ? `<p class="yo">${esc(tr(st.bot(f.seat) ? '這位 BOT 每一封信都要另外付錢，要勾才會送。' : '這位只有要花錢的 API Key，要勾才會送。'))}</p>` : ''}<p class="dim sm">${esc(tr('每送一次都會用到它的額度。'))}${esc(tr('沒勾，額度用完就等恢復，也不會用 API Key。勾了可能會多花錢；這個選擇跟你的指紋一起存。'))}</p>${f.off ? `<p class="yo">${esc(tr('它現在是先停著的，存好就會開始送。'))}</p>` : ''}`
      + `${f.err ? `<p class="no" role="alert">${esc(f.err)}</p>${codeBox(f.code)}` : ''}<div class="bt">${btn('save', tr(f.old ? '存起來，要按指紋' : '開始排程，要按指紋'), 'go', st.busy ? ' disabled' : '')}<span class="dim sm">${esc(tr('同意一次管 30 天。停掉不用指紋。'))}</span></div></form>`;
  }
  // 卡住提醒的三格(外掛 stuck-alert 的設定，同「外掛」面板那一份)
  function remindHtml(st) {
    const R = st.rem; if (!R || !R.v) return '';
    const v = Object.assign({}, R.v, R.f || {});
    return `<section class="rem"><h3>${esc(tr('卡住了，先送你寫好的提醒'))}</h3><p class="dim sm">${esc(tr('一位 AI 太久沒動靜，AIB 會送你寫的這句話。它在忙就等它忙完。這是「卡住提醒」的設定，跟左下角「功能」的「外掛」裡是同一份。'))}</p>`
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
    const say = st.say ? `<p class="${st.bad ? 'no' : 'ok'}" role="${st.bad ? 'alert' : 'status'}">${esc(st.say)}</p>${st.bad ? codeBox(st.code) : ''}` : '';
    const box = (c, t, p, b) => `<div class="nb ${c}"${c === 'r' ? ' role="alert"' : ''}><b>${esc(t)}</b>${p ? `<p>${esc(p)}</p>` : ''}${b || ''}</div>`;
    if (st.mode === 'load') return head('') + `<p class="dim">${esc(tr('讀取中…'))}</p>`;
    if (st.mode === 'old') return head('') + box('y', tr('這版 AIB 還沒有排程'), tr('更新 AIB 以後再打開這一頁。'));
    if (st.mode === 'off') return head('') + box('y', tr('「AIB 排程」外掛關著'), st.kept ? tr('你以前設好的 {n} 個排程還留著，但現在不會送。按左下角「功能」，在「外掛」打開「AIB 排程」；打開後先停著，你看過、按「全部繼續」才會送。關著的這段時間不會補送。', { n: st.kept }) : tr('按左下角「功能」，在「外掛」打開「AIB 排程」，才會跑排程。'), btn('reread', tr('再讀一次'))) + remindHtml(st) + wakeHtml(st);
    if (st.mode === 'err') return head('') + box('r', tr('現在讀不到排程清單'), st.why || '', codeBox(st.code) + btn('reread', tr('再讀一次'), 'go'));
    if (st.form) return formHtml(st);
    const L = st.L, T = L.ticks, nokey = L.can_sign === false;
    let b = say + (st.stale ? `<p class="yo" role="status">${esc(tr('剛剛沒讀到，這是 {x}的', { x: ago(st.stale, now) }))} ${btn('reread', tr('再讀一次'))}</p>` : '');
    if (L.unreadable) return head('') + say + box('r', tr('排程清單的檔案壞了，AIB 讀不懂'), tr('為了安全，現在一個都不會送，檔案也原樣留著沒有動。先再讀一次；還是讀不懂，就把壞掉的檔案收到旁邊，從空的清單重新開始。'), `<div class="bt">${btn('reread', tr('再讀一次'), 'go')}${btn('aside', tr('收到旁邊，重新開始'), 's', st.busy ? ' disabled' : '')}</div>`) + (st.ask === '*' ? `<div class="nb y" role="alertdialog" aria-label="${esc(tr('把壞掉的檔案收到旁邊？'))}"><b>${esc(tr('把壞掉的檔案收到旁邊？'))}</b><p>${esc(tr('清單會變成空的，要送的要重新設一次、按指紋。壞掉的檔案會留在同一個資料夾，不會刪掉。'))}</p><div class="bt">${btn('asideyes', tr('收到旁邊，重新開始'), 's bad')}${btn('stopno', tr('不要'))}</div></div>` : '') + remindHtml(st) + wakeHtml(st);
    if (nokey) b += box('y', tr('這台電腦還不能新增排程'), tr('排程要你本人用指紋簽名，AIB 每次送之前都會核對。這台電腦還沒有能簽名的鑰匙，所以不能新增、修改，也不會送。看和停掉都可以。'));
    if (L.paused && T.length) b += box('y', tr(L.look ? '剛打開，先停著等你看過' : '全部先停了'), tr(L.look ? '這些是之前留下的，現在一個都不會送。看過沒問題，按「全部繼續」；不要的可以停掉。' : '清單都還在，時間到也不會送。停的這段時間不會補送。'), btn('allon', tr('全部繼續，要按指紋'), 'go', st.busy || nokey ? ' disabled' : ''));
    const add = btn('new', '+ ' + tr('新增排程'), 'go', nokey ? ' disabled' : '');
    if (!T.length) return head('') + b + `<p>${esc(tr('時間到了，AIB 會替你對一位 AI 說一句話。它有沒有做完，這一頁看得到；有事要你處理，上方「排程」會有數字。'))}</p>${nokey ? '' : `<h3>${esc(tr('從一個例子開始'))}</h3><div class="tl">${EX.map((p, i) => `<button type="button" data-r40s="ex" data-v="${i}"><b>${esc(tr(p[0]))}</b><small>${esc(tr('點一下就填好，還可以改'))}</small></button>`).join('')}</div>`}<div class="bt">${add}</div>` + remindHtml(st) + wakeHtml(st);
    return head(tr('{n} 個排程', { n: T.length }), (L.paused ? '' : btn('alloff', tr('全部先停'), 's', st.busy ? ' disabled' : '')) + add) + b + T.map((t) => card(t, st, now)).join('')
      + `<p class="dim sm">${esc(tr('電腦睡著或 AIB 沒開的時候都不會跑。醒來後，錯過的只補一次。'))}</p>` + remindHtml(st) + wakeHtml(st);
  }
  // 外掛剛打開、等本人看過的:每一個都算;本人自己按全部先停的不算
  const needs = (L) => (L.ticks || []).filter((t) => (L.paused ? L.look === true && !t.off : t.needs_you === true)).length;
  const pure = { needs, codeOf, miss, TR, tr, howLong, often, nextOf, ago, stateOf, rings, endOf, bodyOf, formOf, againOf, wakeOf, page, F0, HELD, WAITS, ENDS, ERR };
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
    name: (id) => { const a = seatOf(id) || (window.r40stopped ? window.r40stopped().find((x) => x.id === id) : null); return a ? (a.n || a.name) + ' ' + code5(id) : tr('關著的 AI {c}', { c: code5(id) }); },
    bot: (id) => isBot(seatOf(id)), brand: (id) => (seatOf(id) || {}).brand || '',
    // 開著的寫它現在在做什麼，停著的另外一組(左欄「停著的 AI」同一份):不替他先選一位
    seats: () => {
      const A = opens().map((o) => { const q = typeof sst === 'function' ? sst(o) : ['', '']; return { id: (window.R40_FULL || {})[o.code], n: o.n + ' ' + o.code, bot: isBot(o), say: q[1], busy: !['idle', 'bad', 'warn', 'wait', 'you', ''].includes(q[0]), off: o.stop === 'ed' }; }).filter((x) => x.id); // eslint-disable-line no-undef
      for (const x of (window.r40stopped ? window.r40stopped() : [])) if (!A.some((a) => a.id === x.id)) A.push({ id: x.id, n: x.name + ' ' + x.code, bot: false, say: '', busy: false, off: true });
      return A;
    },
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
  // 上方「排程」的數字:只算要他處理的(aibd 說的 needs_you);外框重畫就補上
  function badge() {
    const b = document.getElementById('t-sched'); if (!b) return;
    const n = needs(st.L); let i = b.querySelector('i[data-r40sn]');
    if (!n) { if (i) i.remove(); return; }
    if (!i) { i = document.createElement('i'); i.setAttribute('data-r40sn', ''); b.append(i); }
    if (i.textContent !== String(n)) { i.textContent = String(n); i.setAttribute('aria-label', tr('{n} 個要你處理', { n })); }
  }
  // 字裡的「再 12 分鐘」:這一頁開著才每分鐘重寫一次，不讀 AIB
  let clock = 0;
  const tick = () => { clearTimeout(clock); if (box() && !document.hidden) clock = setTimeout(() => { if (!st.form) paint(); tick(); }, 60000 - (Date.now() % 60000) + 200); };
  const show = () => { sideDraw(); paint(); badge(); tick(); };
  function take(r) { st.mode = 'ok'; if (r.unreadable === true) st.say = ''; st.stale = 0; st.read = nowS(); st.L = { ticks: Array.isArray(r.ticks) ? r.ticks : [], paused: r.paused === true, look: r.look === true, unreadable: r.unreadable === true, can_sign: 'can_sign' in r ? r.can_sign !== false : st.L.can_sign, key_seats: Array.isArray(r.key_seats) ? r.key_seats : st.L.key_seats, key_brands: Array.isArray(r.key_brands) ? r.key_brands : st.L.key_brands }; if (st.see && !st.L.ticks.some((t) => t.seat_id === st.see)) st.see = ''; }
  let loading = null;
  let last = 0; // 外框每畫一次就會叫 page():十秒內讀過就不再讀
  function load(soft) {
    if (loading || (soft && Date.now() - last < (st.mode === 'ok' ? 10000 : 1000))) return loading;
    last = Date.now();
    loading = (async () => {
      try { take(await ACT('seat_tick_list')); }
      catch (e) {
        const c = (e && e.code) || '';
        if (c === 'plugin_off') { st.mode = 'off'; st.kept = (e.body && e.body.kept) || 0; st.L = { ticks: [], paused: false }; plugDraw(); }
        else if (/unknown_act|HTTP 404/.test(c)) st.mode = 'old';
        else if (st.mode !== 'ok') { st.mode = 'err'; st.why = errOf(e); st.code = errOf.code; }
        else st.stale = st.read;
      }
      await Promise.all([setLoad('rem', 'stuck-alert'), setLoad('wake', 'duet-mailbox')]);
      loading = null; show(); listen();
    })();
    return loading;
  }
  /* 送了、在等、做完了:aibd 記下就重讀一次。外掛開著、這個分頁看得到才接;斷了退避重連，不輪詢 */
  const EV = ['typed', 'sent', 'ended', 'waits', 'skipped', 'planned', 'stuck', 'set', 'cleared', 'paused', 'list_aside'].map((x) => 'seat.tick_' + x);
  let ear = null, back = 1, soon = 0;
  const heard = () => { clearTimeout(soon); soon = setTimeout(() => load(), 400); };
  const deaf = () => { if (ear) { const c = ear; ear = null; try { c.abort(); } catch (e) { /* 已經斷了 */ } } };
  async function listen() {
    if (st.mode !== 'ok') return deaf();
    if (ear || document.hidden || typeof window.r40sse !== 'function') return;
    const me = ear = new AbortController(); let no = false;
    try {
      const r = await window.r40sse('/api/v1/events/stream?from=now&types=' + EV.join(','), me.signal);
      if ([401, 403, 404].includes(r.status)) no = true;
      if (!r.ok || !r.body) throw new Error('HTTP ' + r.status);
      const rd = r.body.getReader(), dec = new TextDecoder(); let buf = '';
      for (;;) {
        const { value, done } = await rd.read(); if (done) break;
        buf += dec.decode(value, { stream: true }).replace(/\r\n/g, '\n');
        let i; while ((i = buf.indexOf('\n\n')) >= 0) { const b = buf.slice(0, i); buf = buf.slice(i + 2); if (b.includes('"seat.tick_')) { back = 1; heard(); } }
      }
    } catch (e) { /* 斷了:下面退避重連 */ }
    if (ear !== me) return; // 是自己關的
    ear = null; if (no) return;
    back = Math.min(120, back * 2); setTimeout(() => { if (!document.hidden && !ear) load(); }, back * 1000);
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
    try { const r = await ACT(type, body, what, more); take(r); st.aside = r.aside || ''; st.say = ok; st.bad = false; good = true; }
    catch (e) { st.say = errOf(e); st.code = errOf.code; st.bad = true; if (e && (e.code === 'plugin_off' || e.code === 'list_unreadable')) { st.busy = false; await load(); } }
    st.busy = false; show(); return good;
  }
  const what = (b) => [[tr('交給誰'), st.name(b.seat_id)], [tr('多久一次'), often({ daily: b.daily || '', days: b.days || '', every_min: b.every_min || 1440 })], [tr('要它做什麼'), b.file ? tr('檔案 {f} 的內容', { f: b.file }) : [...b.text].slice(0, 80).join('')]].concat(b.record_only ? [['', tr('先試跑:時間到只記錄，不真的送')]] : [], b.pay ? [['', tr('額度用完時，可以用要另外付錢的額度')]] : []);
  const goPage = () => { if (typeof to === 'function' && S.tab !== 'sched') to('sched'); else paint(); }; // eslint-disable-line no-undef
  const open = (f) => { st.form = f; st.say = ''; goPage(); };
  async function save() {
    const r = bodyOf(st.form); if (r.err) { st.form.err = tr(r.err); st.form.code = ''; return paint(); }
    st.form.err = '';
    const f = st.form;
    if (await run('seat_tick_set', r.b, tr('設好了。'), tr('設定排程'), what(r.b))) { st.form = null; st.at = r.b.seat_id; } else if (st.form === f) { f.err = st.say; f.code = st.code; st.say = ''; }
    paint();
  }
  const DO = {
    stopped: () => { if (window.r40stop && window.r40stop.show) window.r40stop.show(); },
    off1: (b) => { run('seat_tick_pause', { seat_id: b.dataset.seat, on: true }, tr('先停著了。')); },
    on1: (b) => { const t = st.L.ticks.find((x) => x.seat_id === b.dataset.seat); if (t) run('seat_tick_pause', { seat_id: t.seat_id, on: false }, tr('接著跑了。'), tr('讓這個排程接著跑'), [[st.name(t.seat_id), often(t)]]); },
    aside: () => { st.ask = '*'; paint(); const n = box() && box().querySelector('[data-r40s=stopno]'); if (n) n.focus(); },
    asideyes: async () => { st.ask = ''; if (await run('seat_tick_set_aside', {}, '')) { st.say = tr('收好了，檔名是 {f}。現在可以重新設了。', { f: st.aside }); paint(); } },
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
  document.addEventListener('visibilitychange', () => { if (document.hidden) { clearTimeout(clock); deaf(); } else if (box() || st.mode === 'ok') load(); });
  if (typeof MutationObserver === 'function') new MutationObserver(() => { left = ''; show(); }).observe(document.documentElement, { attributes: true, attributeFilter: ['lang'] });

  { const c = document.createElement('link'); c.rel = 'stylesheet'; c.href = 'r40-sched.css'; document.head.append(c); }
  Object.assign(TBI.sched, { // eslint-disable-line no-undef
    by: 'AIB 排程', fold: 0, list: () => (load(true), Promise.resolve().then(badge), st.L.ticks).map((t) => Object.assign({}, t, { ky: 's:' + t.seat_id, n: t.file || t.text })),
    row: (x, q) => { const N = nm(x.ky, x.n), s = stateOf(x, st.L); return `<section class="pjs job ${q === topQ() ? '' : 'tn'}" data-g="${esc(x.ky)}">${rw(x.ky, q, N, `<button class="pr lv0" data-r40sgo="${esc(x.seat_id)}" title="${esc(N)}"><span class="tg"></span><span class="jd ${s.lv === 'red' ? 'bad' : s.lv === 'idle' || st.L.paused ? 'off' : ''}" aria-hidden="true"></span><span class="t" data-no-t>${esc(N)}</span>${stTag({ lv: s.lv, t: s.t })}</button>`)}</section>`; }, // eslint-disable-line no-undef
    state: (k) => { const t = st.L.ticks.find((x) => 's:' + x.seat_id === k); return t ? { lv: stateOf(t, st.L).lv, t: stateOf(t, st.L).t } : null; },
    chips: { n: '篩選', list: [], count: () => 0, show: () => false }, // 登記了篩選(空的)，外框就不寫「外掛還在開發中」
    foot: () => [{ t: tr('新增排程'), icon: 'add', go: () => open(F0()) }],
    top: { n: '排程', icon: 'sched', page: () => { load(true); Promise.resolve().then(() => { badge(); tick(); }); return `<div class="page r40sched" data-no-t>${inner()}</div>`; } },
  });
  // 外掛面板「AIB 排程」那一列:關著而清單不是空的，說還留著幾個(不替他打開);不想要的可以全部拿掉，不用先打開
  function kept() {
    if (st.mode !== 'off' || !st.kept) return '';
    const b = (v, t) => `<button type="button" class="add" data-r40skept="${v}">${esc(t)}</button>`;
    return `<p class="st" data-r40keptn>${esc(tr('還留著 {n} 個排程。打開後先停著，你看過、按「全部繼續」才會送。', { n: st.kept }))}</p>` + (st.kask ? `<p class="st bad" role="alert">${esc(tr('這 {n} 個都拿掉？拿掉後要重新設一次。', { n: st.kept }))}</p>${b('yes', tr('全部拿掉'))}${b('no', tr('不要'))}` : b('ask', tr('全部拿掉'))) + (st.ksay ? `<p class="st bad" role="alert">${esc(st.ksay)}</p>` : '');
  }
  const plugDraw = () => { if (window.r40plug && window.r40plug._repaint) window.r40plug._repaint(); };
  document.addEventListener('click', async (e) => {
    const b = e.target.closest && e.target.closest('[data-r40skept]'); if (!b) return;
    e.preventDefault(); const v = b.getAttribute('data-r40skept'); st.kask = v === 'ask'; st.ksay = '';
    if (v === 'yes') { try { await ACT('seat_tick_clear', { all: true }); } catch (x) { st.ksay = errOf(x); } await load(); }
    plugDraw();
  });
  window.r40sched = { load, kept, _st: st, _paint: paint, _listen: listen, _badge: badge };
  load().then(() => { try { if (typeof draw === 'function' && S && S.v === 'main') sdDraw(); } catch (e) { /* 還沒進主畫面 */ } }); // eslint-disable-line no-undef
})();
