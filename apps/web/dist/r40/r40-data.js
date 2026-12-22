// r40 外框的資料接口(39ac5 12-15,DESIGN-r40b-port-39ac5-1215 r0 §4;b58db MAP-r40b-real §1 的 K1–K15)
// 1. 外框的程式(shell.js,r40-split 從 r40b 拆出來)只認 r40data.D / r40data.TK / r40data.flowTree();這裡把真 aibd 的回答轉成 r40b 原本的形狀。
// 2. 還沒接上的功能只登記在 R40_TODO 一張表:鍵 = 功能，值 = { why: 'no_backend' | 'not_wired', say: 一句白話 }。
//    畫面用 r40data.todo(key) 畫「—」;按到 [data-todo] 跳「這個功能還沒接上」。不放假數字、不藏。補好一項就刪一個鍵(r40-static 會核兩邊對得上)。
// 3. CSP(style-src 'self')不准行內 style:r40-split 把模板的 style="…" 換成 data-st="…",這裡用 CSSOM(el.style.cssText)套上。
// 4. 只讀 GET;沒有配對(沒有頁面憑證)就不畫外框，請人回 AIB 首頁配對。
(function () {
  'use strict';
  // 畫面四語(r40-i18n.js,39ac5 12-17 r41):照 <html lang> 換表裡看得到的字;產生出來的檔不動
  try { const i18 = document.createElement('script'); i18.src = 'r40-i18n.js'; (document.head || document.documentElement).append(i18); } catch (e) { /* 測試的假 document 沒有 createElement */ }
  const R40_TODO = { // R22:整塊不給人看(開發用的備註;只有 not_built 的 say 會給人看,那一句在 TR 裡)
    'seat.brand_set': { why: 'not_wired', say: '席位設定窗「AI 品牌」換別家:要 aibd 的 seat_brand_set(本人驗證、同一席重開 + 交接摘要;18992 q_69a55fc2,b58db 12-17)' },
    'tk.hourly': { why: 'not_wired', say: '席位「數據與設定」底下的 Token 消耗曲線:要 aibd 給每小時用量(capabilities.seat_usage_hourly,GET /api/v1/seats/<id>/usage?by=hour;b58db 12-17 請 18992);舊 aibd 寫「—」' },
    'chat.agree': { why: 'not_wired', say: '對話裡的「認同」:要 aibd 的 thread_react 收 emoji "agree"(capabilities.thread_react 有 agree;18992 5ffa100f23);舊 aibd 灰掉' },
    'proj.date': { why: 'not_wired', say: '專案的最後日期(這版 AIB 沒有開發流程看板)' },
    // 看板每列的 ai_ever(18992 cd8ec6eada)接上了;這兩個鍵只剩看板沒有 ai_ever 的舊 aibd 會用到
    'proj.count': { why: 'not_wired', say: '一個專案有幾位 AI 做過(這版 AIB 的看板沒有這一欄)' },
    'people.hist': { why: 'not_wired', say: '一位 AI 做過哪些專案(這版 AIB 的看板沒有這一欄)' },
    // 39ac5 12-15 查過:GET /api/v1/brains 只給 uid、name、what;資料夾(route_key)aibd 刻意不給頁面
    'brain.folder': { why: 'no_backend', say: '第二大腦對到哪個資料夾' },
    tok: { why: 'no_backend', say: '每一席每小時的 token' },
    'flow.date': { why: 'not_wired', say: '開發流程外掛那一列的日期與任務數(這版 AIB 沒有開發流程看板)' },
    'people.role': { why: 'no_backend', say: '人的角色(寫程式 / 審查 / 驗收);人格卡沒有這一欄' },
    'ver.at': { why: 'not_wired', say: '這一版裝在這台的時間' },
    'perm.switch': { why: 'not_wired', say: '換一席的權限(要接 seat_perm 與本人指紋)' },
    'perm.item': { why: 'no_backend', say: '權限一項一項開關:aibd 還沒有(只能整組換,用上面的常用模板;要 seat_perm_set 之類)' },
    'lb.host': { why: 'not_wired', say: '左下「主機」:主機清單與狀態(要接 test_host_list / managed_host_list / host_reach)' },
    'lb.host.add': { why: 'no_backend', say: '左下「主機」的「+ 新增一台主機」:這一版 AIB 沒有 managed_host_add(要新版 AIB)' },
    'lb.ai.disable.stop': { why: 'no_backend', say: '緊急停用時「一併停下在用它的 AI」(18992 提案,等 afb95 定)' },
    'lb.ai': { why: 'not_wired', say: '左下「AI 登入」:各家帳號、順序、剩多少(要接 account_usage / account_order)' },
    'lb.skill': { why: 'not_wired', say: '左下「SKILL」:技能清單與開關(要接 skill_*)' },
    'lb.gh': { why: 'not_wired', say: '左下「GitHub」:gh 帳號與倉庫(要接 repo_gh_token / gh_view)' },
    'lb.gh.repo': { why: 'no_backend', say: '左下「GitHub」每個倉的連線狀態:aibd 還沒給倉的 GitHub 位址、有沒有存權杖、在途 PR 數(頁面讀 PR 的 gh_view 只給信任席)' },
    'lb.gh.account': { why: 'no_backend', say: '左下「GitHub」的帳號:aibd 還沒給這台 gh 登入的是哪個帳號' },
    // 按指紋前在頁面看簽核單全文(r40-consent.js;9ad07 甲):舊 aibd 沒有 GET /api/v1/consent/pending(404)就不畫
    'consent.pending': { why: 'not_wired', say: '按指紋前在頁面看簽核單全文(這版 AIB 沒有 /api/v1/consent/pending)' },
    'ver.next': { why: 'not_wired', say: '有新版、升級(要接 update_check)' },
    'res.gauge': { why: 'not_wired', say: '這台電腦的即時狀況(這一次讀不到 /api/v1/host)' },
    // not_built(9ad07 12-15,Andy):排程是還沒開發的另一個外掛「AIB 排程」,按下去說「排程外掛還在開發中」,不說「還沒接上」
    sched: { why: 'not_built', say: '排程外掛還在開發中' },
    'plug.page': { why: 'no_backend', say: '外掛帶來的上方頁(網站、檔案、備份、用量)' },
    'plug.list': { why: 'not_wired', say: '左下「外掛」:這一版 AIB 沒有外掛區(舊 aibd 才會看到)' },
    'plug.more': { why: 'no_backend', say: '找更多外掛:這一版 AIB 沒有官方外掛目錄' },
    'plug.brainlib': { why: 'no_backend', say: '第二大腦庫:這一版 AIB 還沒有 brain_lib_* 動作(18992 做中)' },
    'theme.more': { why: 'no_backend', say: '佈景的重點色與字的大小' },
    // 9ad07 12-16:重點色、字大小算這台螢幕自己的顯示偏好(換電腦字大小本來就可能不同),外框與對話框靠 storage 事件同步;這輪不搬進 aibd,等 Andy 說要跨裝置同步再做
    'look.sync': { why: 'no_backend', say: '重點色、字的大小跟著人換電腦(現在記在這台瀏覽器)' },
    // 39ac5 12-15 查過:aibd 沒有翻語系的 act 或讀口(也沒有語系包的讀寫),不是「還沒接」是後端沒有
    'lang.add': { why: 'no_backend', say: '用自己的 AI 翻新語系(AIB 還沒有翻譯語系的功能)' },
    'seat.src': { why: 'not_wired', say: '頭像左下的算力來源:指定某一組要 aibd 的 acct_list.seat_pinned 與 act seat_acct_pin(18992 7c5dae45fc);這台 aibd 沒有,小標照常顯示實際來源,只是不能換' },
    // 舊畫面才有的設定(39ac5 12-16 實開舊頁 ⚙️ 設定對過;9ad07 q_487):新畫面設定頁「其他設定」每項前面畫「—」,搬過來一項刪一個鍵
    'theme.size': { why: 'not_wired', say: '佈景的字的大小:r40 的字都寫死 px,要先改成跟著一個大小變數(shell.css / chat.css),整頁 zoom 會讓量位置擺的窗跑掉' },
  };
  const TODO_TEXT = { 'zh-TW': '這個功能還沒接上', en: 'This is not connected yet', ja: 'この機能はまだつながっていません', ko: '이 기능은 아직 연결되지 않았습니다' }; // R22:四語表
  // R22 四語(39ac5 12-17,9ad07 r41):模型選單、預設、「常用」、開 AI / 建專案的通知與原因、席位狀態、樹的層級;中文那句就是鍵,{x} 換成值;語言看 <html lang>,表裡沒有的照中文。api.tr 給 shell.js 的 S50/S51 與 r40-model.js 用
  const TR = {
    en: { '權限說明和人格卡裡寫的，會送到 {x}': 'The permission rules and what its persona card says are sent to {x}', '權限說明和人格卡裡寫的，會跟第一句話一起送到 {x}': 'The permission rules and what its persona card says are sent to {x} with your first message', '權限說明會送到 {x}': 'The permission rules are sent to {x}', '用沙盒開發開 {n}': 'Open {n} in Sandbox dev', '權限範本': 'Permission preset', '在哪裡做': 'Works in', '開不起來:AI 程式沒能啟動': 'Couldn\'t start: the AI program didn\'t start', '開不起來:AI 程式沒有回答自己是哪一版;重開 AIB 一次,還不行請聯絡我們': 'Couldn\'t start: the AI program didn\'t say which version it is. Restart AIB once; if that doesn\'t help, contact us', '這一家': 'this AI', '還沒登入 {x},這次沒有開。先到左下「AI 登入」登入': 'Not signed in to {x}. Nothing was opened. Sign in first under "AI sign-in" at the bottom left', '{x} 的帳號額度都用完,{t} 恢復': 'All {x} accounts are used up. Back at {t}', '{x} 的帳號額度都用完': 'All {x} accounts are used up', '{x} 的帳號都停用了,這次沒有開。到左下「AI 登入」打開一個': 'All {x} accounts are turned off. Nothing was opened. Turn one on under "AI sign-in" at the bottom left', '這台電腦還沒允許從頁面開這種權限,這次沒有開': 'This computer doesn\'t allow opening this permission from the page yet. Nothing was opened', '{n} 換模型': '{n}: model change', '{n} 的模型沒有換': '{n}: the model wasn\'t changed', '開不起來:{w}': 'Couldn\'t start: {w}', '{n} 的席位建好了,但 AI 沒有開起來': '{n}: the seat was made, but the AI didn\'t start', '{n} 排隊中,第 {p} 位': '{n} is in line, number {p}', '{n} 排隊中': '{n} is in line', '同時開著的 AI 滿了,前面有一位停下來它就會開始': 'As many AIs as allowed are open. It starts when one ahead of it stops', '開好後不能換,要換請開新席位': 'This can\'t change after opening. Open a new seat instead', '照開席時選的': 'As chosen when opened', '開過的席位,第二大腦、角色、專案不能換;要換請開新席位。': 'For a seat that has been opened, the second brain, role and project can\'t change. Open a new seat instead.', '{n} 位是別家,沒有改': '{n} use another brand and were not changed', '{n} 位已經開過,沒有改': '{n} have been opened before and were not changed', '先開 {a} 席,另外 {b} 席排隊,前面有一位停下來就輪到': '{a} open now and {b} wait in line; each starts when one ahead stops', '排隊中,第 {n} 位': 'In line, number {n}', '這版 AIB 還沒有每小時用量': 'This AIB version has no hourly usage yet', '讀取中…': 'Loading…', '讀不到用量': "Couldn't read usage", ' · 最新': ' · latest', '{a} · 還不知道版號': '{a} · version not known yet', '預設 · {v}': 'Default · {v}', '預設(還沒有夥伴說過是哪一版)': 'Default (no partner has said which version yet)', '預設({m})': 'Default ({m})', '預設({b} 自己選)': 'Default ({b} chooses)', '常用': 'Usual', ' 等 {n} 席': ' ({n} seats in all)', '、': ', ', '專案': 'Project', '大項': 'Main item', '小項': 'Sub-item', '任務': 'Task', '已封存': 'Archived', '已停用': 'Disabled', '出錯了': 'Error', '恢復中': 'Recovering', '排隊等空位': 'Waiting in line for a free slot', '上次沒啟動成功': 'Did not start last time', '排程外掛還在開發中': 'The scheduling plugin is still in development', '開 AI': 'open an AI', '存釘選': 'save pins', '建專案': 'create a project', '做這件事': 'do this', '這個專案已經不在了': 'This project no longer exists', '專案的代號不對': 'The project id is not valid', '這台找不到這個人格': 'This computer cannot find this persona', '這一家 AI 現在開不了': 'This AI provider cannot be opened right now', '同時開著的 AI 太多了': 'Too many AIs are open at once', '讀不到帳號紀錄,這次沒開席': 'Could not read the account records, so no seat was opened', 'aibd 剛換過版,這一頁要重新配對才能開 AI': 'aibd was just updated; pair this page again to open an AI', '你按了取消,沒有開': 'You pressed Cancel, so it was not opened', 'aibd 剛換過版,重新確認沒有成功': 'aibd was just updated and the re-confirmation failed', '沒有再啟動': 'Not restarted', '{n} 已送出再啟動': 'Restart sent for {n}', '{n} 開好了': '{n} is open', '可以開始派工': 'You can start giving it work', '{n} 沒有開成': '{n} did not open', '不確定 {n} 有沒有開成': 'Not sure whether {n} opened', '{w}。重新配對後,再在左邊那一位上按一下重試': '{w}. After pairing again, click that AI on the left to retry', '{w}。在左邊那一位上按一下就重試': '{w}. Click that AI on the left to retry', '「{n}」沒建成': '"{n}" was not created', '新增專案要先到左下「外掛」打開「AI 開發流程」': 'To add a project, first turn on "AI dev flow" under "Plugins" at the bottom left', '這個配對不能建專案': 'This pairing cannot create projects', '請再試一次': 'Please try again', '配對好了但這一頁讀不到資料。請關掉這個分頁,從 AIB 再按一次「打開」。': 'Paired, but this page cannot read its data. Close this tab and press "Open" in AIB again.', '讀不到 AIB 的資料,請重新整理。': 'Cannot read AIB data. Please reload.', '。這台的驗證窗還開著的話,也請按取消': '. If the check window on this computer is still open, press Cancel there too', ',{t} 後再試': '; try again after {t}', ',晚點再試': '; try again later', '前一位沒有確認,這位還沒問': 'The one before was not confirmed, so this one was not asked yet', '系統的驗證窗還開著,先在那裡按取消,或等 2 分鐘': 'The system check window is still open; press Cancel there first, or wait 2 minutes', '剛剛才拒絕過': 'It was declined just now', '剛才確認太多次': 'Too many checks just now', '有一個驗證窗還開著': 'A check window is still open', '確認的次數用完了(10 分鐘最多 3 次、一小時最多 6 次)': 'No checks left (at most 3 in 10 minutes, 6 in an hour)', '預覽裡不能開完全權限': 'Full permission cannot be opened in a preview', '這一家 AI 不能用完全權限': 'This AI brand has no full permission', 'AIB 沒有回報開好的席位': 'AIB did not report an opened seat', '不確定有沒有開成,再按一次會接著查(可能要再按一次指紋)': 'Not sure whether it opened; press again to check on (you may need the fingerprint once more)', '用完全權限開 {n}': 'Open {n} with full permission', '{n} 沒有開': '{n} was not opened', '{w}。前一次不確定有沒有開成,先看左欄有沒有多這一位': '{w}. It is not certain whether the last try opened; first check the left column for an extra one', '上一次還在開。先看左欄有沒有多這一位;沒有的話,再從 AI 頁重新開': 'The last try is still opening. First check the left column for it; if it is not there, open it again from the AI page', 'AI 品牌': 'AI brand', 'AI 模型': 'AI model', '角色': 'Role' },
    ja: { '權限說明和人格卡裡寫的，會送到 {x}': '権限の説明と人格カードの内容は {x} に送られます', '權限說明和人格卡裡寫的，會跟第一句話一起送到 {x}': '権限の説明と人格カードの内容は、最初のメッセージと一緒に {x} に送られます', '權限說明會送到 {x}': '権限の説明は {x} に送られます', '用沙盒開發開 {n}': '{n} をサンドボックス開発で開く', '權限範本': '権限テンプレート', '在哪裡做': '作業する場所', '開不起來:AI 程式沒能啟動': '起動できません:AI プログラムを起動できませんでした', '開不起來:AI 程式沒有回答自己是哪一版;重開 AIB 一次,還不行請聯絡我們': '起動できません:AI プログラムがバージョンを返しませんでした。AIB を一度再起動し、それでもだめならご連絡ください', '這一家': 'この AI', '還沒登入 {x},這次沒有開。先到左下「AI 登入」登入': '{x} にログインしていないため、開いていません。左下の「AI ログイン」で先にログインしてください', '{x} 的帳號額度都用完,{t} 恢復': '{x} のアカウントはすべて上限です。{t} に回復します', '{x} 的帳號額度都用完': '{x} のアカウントはすべて上限です', '{x} 的帳號都停用了,這次沒有開。到左下「AI 登入」打開一個': '{x} のアカウントはすべて停止中のため、開いていません。左下の「AI ログイン」で 1 つオンにしてください', '這台電腦還沒允許從頁面開這種權限,這次沒有開': 'このパソコンでは、この権限をページから開くことがまだ許可されていません。開いていません', '{n} 換模型': '{n} のモデル変更', '{n} 的模型沒有換': '{n} のモデルは変わっていません', '開不起來:{w}': '起動できません:{w}', '{n} 的席位建好了,但 AI 沒有開起來': '{n} の席は作成しましたが、AI を起動できませんでした', '{n} 排隊中,第 {p} 位': '{n} は順番待ち、{p} 番目', '{n} 排隊中': '{n} は順番待ちです', '同時開著的 AI 滿了,前面有一位停下來它就會開始': '同時に開ける AI の数がいっぱいです。前の 1 つが止まると始まります', '開好後不能換,要換請開新席位': '開いた後は変更できません。新しい席を開いてください', '照開席時選的': '開いたときに選んだもの', '開過的席位,第二大腦、角色、專案不能換;要換請開新席位。': '開いたことのある席では、セカンドブレイン・役割・プロジェクトは変更できません。新しい席を開いてください。', '{n} 位是別家,沒有改': '{n} 名は別の会社の AI のため変更していません', '{n} 位已經開過,沒有改': '{n} 名はすでに開いたことがあるため変更していません', '先開 {a} 席,另外 {b} 席排隊,前面有一位停下來就輪到': '先に {a} 席を開き、残り {b} 席は順番待ちです。前の 1 つが止まると始まります', '排隊中,第 {n} 位': '順番待ち、{n} 番目', '這版 AIB 還沒有每小時用量': 'この版の AIB には 1 時間ごとの使用量がまだありません', '讀取中…': '読み込み中…', '讀不到用量': '使用量を読めません', ' · 最新': ' · 最新', '{a} · 還不知道版號': '{a} · 版はまだ不明', '預設 · {v}': '既定 · {v}', '預設(還沒有夥伴說過是哪一版)': '既定(どのバージョンかはまだ誰も報告していません)', '預設({m})': '既定({m})', '預設({b} 自己選)': '既定({b} が選びます)', '常用': 'いつもの', ' 等 {n} 席': ' など {n} 席', '、': '、', '專案': 'プロジェクト', '大項': '大項目', '小項': '小項目', '任務': 'タスク', '已封存': 'アーカイブ済み', '已停用': '停止中', '出錯了': 'エラー', '恢復中': '復旧中', '排隊等空位': '空き待ち', '上次沒啟動成功': '前回起動できませんでした', '排程外掛還在開發中': 'スケジュール プラグインは開発中です', '開 AI': 'AIを開く', '存釘選': 'ピン留めを保存', '建專案': 'プロジェクトを作成', '做這件事': 'これを行う', '這個專案已經不在了': 'このプロジェクトはもうありません', '專案的代號不對': 'プロジェクトのIDが正しくありません', '這台找不到這個人格': 'このパソコンにこのペルソナが見つかりません', '這一家 AI 現在開不了': 'このAIは今開けません', '同時開著的 AI 太多了': '同時に開いているAIが多すぎます', '讀不到帳號紀錄,這次沒開席': 'アカウントの記録を読めないため、今回は席を開いていません', 'aibd 剛換過版,這一頁要重新配對才能開 AI': 'aibd が更新されたばかりです。AIを開くにはこのページを再ペアリングしてください', '你按了取消,沒有開': 'キャンセルが押されたため、開いていません', 'aibd 剛換過版,重新確認沒有成功': 'aibd が更新されたばかりで、再確認に失敗しました', '沒有再啟動': '再起動していません', '{n} 已送出再啟動': '{n} の再起動を送信しました', '{n} 開好了': '{n} を開きました', '可以開始派工': '作業を割り当てられます', '{n} 沒有開成': '{n} を開けませんでした', '不確定 {n} 有沒有開成': '{n} が開いたか分かりません', '{w}。重新配對後,再在左邊那一位上按一下重試': '{w}。再ペアリングしてから、左のそのAIを押して再試行してください', '{w}。在左邊那一位上按一下就重試': '{w}。左のそのAIを押すと再試行します', '「{n}」沒建成': '「{n}」を作成できませんでした', '新增專案要先到左下「外掛」打開「AI 開發流程」': 'プロジェクトを追加するには、先に左下の「プラグイン」で「AI開発フロー」をオンにしてください', '這個配對不能建專案': 'このペアリングではプロジェクトを作成できません', '請再試一次': 'もう一度お試しください', '配對好了但這一頁讀不到資料。請關掉這個分頁,從 AIB 再按一次「打開」。': 'ペアリングは済みましたが、このページはデータを読めません。このタブを閉じ、AIB からもう一度「開く」を押してください。', '讀不到 AIB 的資料,請重新整理。': 'AIB のデータを読めません。再読み込みしてください。', '。這台的驗證窗還開著的話,也請按取消': '。このパソコンの確認ウィンドウがまだ開いていたら、そちらもキャンセルしてください', ',{t} 後再試': '。{t} 以降にもう一度お試しください', ',晚點再試': '。少し後でもう一度お試しください', '前一位沒有確認,這位還沒問': '前の方が確認されなかったため、この方はまだ確認していません', '系統的驗證窗還開著,先在那裡按取消,或等 2 分鐘': 'システムの確認ウィンドウがまだ開いています。そちらでキャンセルするか、2 分お待ちください', '剛剛才拒絕過': 'さきほど拒否されました', '剛才確認太多次': '確認の回数が多すぎます', '有一個驗證窗還開著': '確認ウィンドウがまだ開いています', '確認的次數用完了(10 分鐘最多 3 次、一小時最多 6 次)': '確認できる回数を使い切りました(10 分に 3 回、1 時間に 6 回まで)', '預覽裡不能開完全權限': 'プレビューでは完全権限を開けません', '這一家 AI 不能用完全權限': 'この AI では完全権限を使えません', 'AIB 沒有回報開好的席位': 'AIB から開いた席の報告がありません', '不確定有沒有開成,再按一次會接著查(可能要再按一次指紋)': '開いたかどうか分かりません。もう一度押すと続きを確認します(指紋がもう一度必要な場合があります)', '用完全權限開 {n}': '{n} を完全権限で開く', '{n} 沒有開': '{n} は開きませんでした', '{w}。前一次不確定有沒有開成,先看左欄有沒有多這一位': '{w}。前回開いたかどうか分かりません。先に左の一覧に増えていないか確認してください', '上一次還在開。先看左欄有沒有多這一位;沒有的話,再從 AI 頁重新開': '前回の分をまだ開いています。先に左の一覧を確認し、なければ AI ページから開き直してください', 'AI 品牌': 'AI ブランド', 'AI 模型': 'AI モデル', '角色': '役割' },
    ko: { '權限說明和人格卡裡寫的，會送到 {x}': '권한 설명과 인격 카드에 적힌 내용은 {x}(으)로 보내집니다', '權限說明和人格卡裡寫的，會跟第一句話一起送到 {x}': '권한 설명과 인격 카드에 적힌 내용은 첫 메시지와 함께 {x}(으)로 보내집니다', '權限說明會送到 {x}': '권한 설명은 {x}(으)로 보내집니다', '用沙盒開發開 {n}': '{n}을(를) 샌드박스 개발로 열기', '權限範本': '권한 템플릿', '在哪裡做': '작업할 곳', '開不起來:AI 程式沒能啟動': '시작할 수 없음: AI 프로그램이 시작되지 않았습니다', '開不起來:AI 程式沒有回答自己是哪一版;重開 AIB 一次,還不行請聯絡我們': '시작할 수 없음: AI 프로그램이 버전을 알려 주지 않았습니다. AIB를 한 번 다시 시작하고, 그래도 안 되면 문의하세요', '這一家': '이 AI', '還沒登入 {x},這次沒有開。先到左下「AI 登入」登入': '{x}에 로그인하지 않아 열지 않았습니다. 왼쪽 아래 「AI 로그인」에서 먼저 로그인하세요', '{x} 的帳號額度都用完,{t} 恢復': '{x} 계정이 모두 한도에 도달했습니다. {t}에 회복됩니다', '{x} 的帳號額度都用完': '{x} 계정이 모두 한도에 도달했습니다', '{x} 的帳號都停用了,這次沒有開。到左下「AI 登入」打開一個': '{x} 계정이 모두 꺼져 있어 열지 않았습니다. 왼쪽 아래 「AI 로그인」에서 하나를 켜세요', '這台電腦還沒允許從頁面開這種權限,這次沒有開': '이 컴퓨터는 아직 페이지에서 이 권한으로 여는 것을 허용하지 않습니다. 열지 않았습니다', '{n} 換模型': '{n} 모델 변경', '{n} 的模型沒有換': '{n}의 모델은 바뀌지 않았습니다', '開不起來:{w}': '시작할 수 없음: {w}', '{n} 的席位建好了,但 AI 沒有開起來': '{n}의 자리는 만들었지만 AI가 시작되지 않았습니다', '{n} 排隊中,第 {p} 位': '{n} 대기 중, {p}번째', '{n} 排隊中': '{n} 대기 중', '同時開著的 AI 滿了,前面有一位停下來它就會開始': '동시에 열 수 있는 AI가 가득 찼습니다. 앞의 하나가 멈추면 시작합니다', '開好後不能換,要換請開新席位': '연 뒤에는 바꿀 수 없습니다. 새 자리를 여세요', '照開席時選的': '열 때 고른 것', '開過的席位,第二大腦、角色、專案不能換;要換請開新席位。': '연 적이 있는 자리는 세컨드 브레인, 역할, 프로젝트를 바꿀 수 없습니다. 새 자리를 여세요.', '{n} 位是別家,沒有改': '{n}명은 다른 브랜드라 바꾸지 않았습니다', '{n} 位已經開過,沒有改': '{n}명은 이미 연 적이 있어 바꾸지 않았습니다', '先開 {a} 席,另外 {b} 席排隊,前面有一位停下來就輪到': '먼저 {a}자리를 열고 {b}자리는 대기합니다. 앞의 하나가 멈추면 차례가 됩니다', '排隊中,第 {n} 位': '대기 중, {n}번째', '這版 AIB 還沒有每小時用量': '이 버전의 AIB에는 아직 시간별 사용량이 없습니다', '讀取中…': '불러오는 중…', '讀不到用量': '사용량을 읽을 수 없음', ' · 最新': ' · 최신', '{a} · 還不知道版號': '{a} · 버전 아직 모름', '預設 · {v}': '기본 · {v}', '預設(還沒有夥伴說過是哪一版)': '기본(아직 어느 버전인지 알려 준 파트너가 없습니다)', '預設({m})': '기본({m})', '預設({b} 自己選)': '기본({b}이(가) 고름)', '常用': '자주 씀', ' 等 {n} 席': ' 등 {n}자리', '、': ', ', '專案': '프로젝트', '大項': '큰 항목', '小項': '작은 항목', '任務': '작업', '已封存': '보관됨', '已停用': '사용 중지됨', '出錯了': '오류', '恢復中': '복구 중', '排隊等空位': '빈자리 대기 중', '上次沒啟動成功': '지난번에 시작하지 못했습니다', '排程外掛還在開發中': '일정 플러그인은 아직 개발 중입니다', '開 AI': 'AI 열기', '存釘選': '고정 저장', '建專案': '프로젝트 만들기', '做這件事': '이 작업 하기', '這個專案已經不在了': '이 프로젝트는 더 이상 없습니다', '專案的代號不對': '프로젝트 ID가 올바르지 않습니다', '這台找不到這個人格': '이 컴퓨터에서 이 페르소나를 찾을 수 없습니다', '這一家 AI 現在開不了': '이 AI는 지금 열 수 없습니다', '同時開著的 AI 太多了': '동시에 열린 AI가 너무 많습니다', '讀不到帳號紀錄,這次沒開席': '계정 기록을 읽지 못해 이번에는 자리를 열지 않았습니다', 'aibd 剛換過版,這一頁要重新配對才能開 AI': 'aibd가 방금 업데이트되었습니다. AI를 열려면 이 페이지를 다시 페어링하세요', '你按了取消,沒有開': '취소를 눌러 열지 않았습니다', 'aibd 剛換過版,重新確認沒有成功': 'aibd가 방금 업데이트되었고 다시 확인하지 못했습니다', '沒有再啟動': '다시 시작하지 않았습니다', '{n} 已送出再啟動': '{n} 다시 시작을 보냈습니다', '{n} 開好了': '{n} 열림', '可以開始派工': '이제 일을 맡길 수 있습니다', '{n} 沒有開成': '{n}을(를) 열지 못했습니다', '不確定 {n} 有沒有開成': '{n}이(가) 열렸는지 확실하지 않습니다', '{w}。重新配對後,再在左邊那一位上按一下重試': '{w}. 다시 페어링한 뒤 왼쪽의 그 AI를 눌러 다시 시도하세요', '{w}。在左邊那一位上按一下就重試': '{w}. 왼쪽의 그 AI를 누르면 다시 시도합니다', '「{n}」沒建成': '「{n}」을(를) 만들지 못했습니다', '新增專案要先到左下「外掛」打開「AI 開發流程」': '프로젝트를 추가하려면 먼저 왼쪽 아래 「플러그인」에서 「AI 개발 흐름」을 켜세요', '這個配對不能建專案': '이 페어링으로는 프로젝트를 만들 수 없습니다', '請再試一次': '다시 시도하세요', '配對好了但這一頁讀不到資料。請關掉這個分頁,從 AIB 再按一次「打開」。': '페어링은 됐지만 이 페이지가 데이터를 읽지 못합니다. 이 탭을 닫고 AIB에서 다시 「열기」를 누르세요.', '讀不到 AIB 的資料,請重新整理。': 'AIB 데이터를 읽을 수 없습니다. 새로 고치세요.', '。這台的驗證窗還開著的話,也請按取消': '. 이 컴퓨터의 확인 창이 아직 열려 있으면 거기서도 취소를 눌러 주세요', ',{t} 後再試': '. {t} 이후에 다시 시도하세요', ',晚點再試': '. 잠시 후 다시 시도하세요', '前一位沒有確認,這位還沒問': '앞의 자리가 확인되지 않아 이 자리는 아직 묻지 않았습니다', '系統的驗證窗還開著,先在那裡按取消,或等 2 分鐘': '시스템 확인 창이 아직 열려 있습니다. 먼저 거기서 취소하거나 2분 기다려 주세요', '剛剛才拒絕過': '방금 거부했습니다', '剛才確認太多次': '방금 확인을 너무 많이 했습니다', '有一個驗證窗還開著': '확인 창이 아직 열려 있습니다', '確認的次數用完了(10 分鐘最多 3 次、一小時最多 6 次)': '확인 횟수를 다 썼습니다(10분에 3번, 1시간에 6번까지)', '預覽裡不能開完全權限': '미리보기에서는 전체 권한을 열 수 없습니다', '這一家 AI 不能用完全權限': '이 AI는 전체 권한을 쓸 수 없습니다', 'AIB 沒有回報開好的席位': 'AIB가 열린 자리를 알려 주지 않았습니다', '不確定有沒有開成,再按一次會接著查(可能要再按一次指紋)': '열렸는지 확실하지 않습니다. 다시 누르면 이어서 확인합니다(지문이 한 번 더 필요할 수 있습니다)', '用完全權限開 {n}': '{n} 을(를) 전체 권한으로 열기', '{n} 沒有開': '{n} 은(는) 열리지 않았습니다', '{w}。前一次不確定有沒有開成,先看左欄有沒有多這一位': '{w}. 지난번에 열렸는지 확실하지 않습니다. 먼저 왼쪽 목록에 하나 더 있는지 보세요', '上一次還在開。先看左欄有沒有多這一位;沒有的話,再從 AI 頁重新開': '지난번 것이 아직 열리는 중입니다. 먼저 왼쪽 목록을 보고, 없으면 AI 페이지에서 다시 여세요', 'AI 品牌': 'AI 브랜드', 'AI 模型': 'AI 모델', '角色': '역할' },
  };
  const lgOf = () => { const l = String((document.documentElement && document.documentElement.lang) || 'zh-TW'); return TR[l] ? l : TR[l.split('-')[0]] ? l.split('-')[0] : ''; };
  const tr = (s, v) => { const T = TR[lgOf()], o = (T && T[s]) || s; return v ? o.replace(/\{(\w+)\}/g, (m, k) => (k in v ? String(v[k]) : m)) : o; };
  const todoText = () => { const l = String((document.documentElement && document.documentElement.lang) || 'zh-TW'); return TODO_TEXT[l] || TODO_TEXT[l.split('-')[0]] || TODO_TEXT['zh-TW']; };
  const DASH = '—';
  const KEY = 'aib.page_credential';
  const R40_BACK = 'aib.r40.back'; // ⌘R 重整前的頂列分頁與開著的對話(sessionStorage,這一個分頁自己的)
  const tok = () => { try { return sessionStorage.getItem(KEY) || ''; } catch (e) { return ''; } };
  async function get(p) {
    const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
    const r = await fetch(p, { headers: tabH({ Authorization: 'Bearer ' + tok() }), cache: 'no-store' });
    if (!r.ok) throw Object.assign(new Error(p + ' ' + r.status), { status: r.status });
    return r.json();
  }
  const pad = (n) => String(n).padStart(2, '0');
  const fmt = (v) => { const t = Date.parse(v || ''); if (!Number.isFinite(t)) return ''; const d = new Date(t); return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`; };
  const code = (id) => String(id || '').replace(/^seat_/, '').slice(0, 5);
  const old = (s) => String(s.state || '').toUpperCase() === 'ARCHIVED';

  // K1:dev-flow/projects → [{id,t,d,k}]。d(最近)= 開發流程看板(dev-flow/board)那個專案最後一步的時間(39ac5 12-15,R40_TODO proj.date);
  //   還沒走過一步 = 空，外框寫「沒有使用紀錄」;看板讀不到(舊 aibd)= DASH(還沒接上)。
  //   k(幾位 AI 做過,原 R40_TODO proj.count)= 看板那一列 ai_ever 裡不同的席數(在這個專案交過任何單;真人單不算;18992 cd8ec6eada);
  //   一位都沒有 = 空(外框不寫那一句);看板沒有 ai_ever 這一欄(舊 aibd)= DASH
  const seatOf = (v) => { const s = String(v || '').replace(/^seat:/, ''); return s && !s.startsWith('seat_') ? 'seat_' + s : s; };
  const hasEver = (B) => !!B && [...B.values()].some((x) => Array.isArray(x.ai_ever));
  const boardMap = (bd) => (bd && Array.isArray(bd.projects) ? new Map(bd.projects.filter((x) => x && x.id != null).map((x) => [String(x.id), x])) : null);
  const projects = (b, bd) => {
    const B = boardMap(bd), ever = hasEver(B);
    return ((b && b.projects) || []).map((p) => { const r = B && B.get(String(p.id)), n = new Set(((r && r.ai_ever) || []).map((x) => seatOf(x && x.seat)).filter(Boolean)).size;
      return { id: String(p.id), t: String(p.name || ''), d: B ? (r && r.last_at ? fmt(r.last_at) : '') : DASH, o: (r && Date.parse(r.last_at || '')) || 0, k: ever ? (n ? String(n) : '') : DASH }; });
  };
  // 一位 AI(人格)做過哪些專案(原 R40_TODO people.hist):看板每列 ai_ever 的席 → 那一席的人格(seats?all=1);[專案 id, 時間, 席五碼],新到舊。
  //   persona_name 可能是 null:這裡照席的人格對，不用名字也不用席碼頂(18992)
  //   全部專案(39ac5 12-16,GET /api/v1/projects):每個專案 seats_ever 裡的 2.0 席也算(id 同 allProjects)
  const hist = (bd, seats, uid, TE) => {
    const B = boardMap(bd), E = [];
    if (hasEver(B)) for (const [id, r] of B) for (const x of r.ai_ever || []) E.push([id, seatOf(x && x.seat), (x && x.at) || '']);
    for (const [id, L] of TE || []) for (const x of L) E.push([id, x.seat, x.at]);
    if (!E.length) return [];
    const mine = new Set(seats.filter((s) => s.persona && s.persona.uid === uid).map((s) => s.seat_id)), M = new Map(); // 同一個專案同一席只列一次(最新的那次)
    for (const [id, sid, at] of E) { const t = Date.parse(at) || 0, k = id + ' ' + sid; if (mine.has(sid) && (!M.has(k) || M.get(k)[3] < t)) M.set(k, [id, fmt(at), code(sid), t]); }
    return [...M.values()].sort((a, b) => b[3] - a[3]).map(([id, at, c]) => [id, at, c]);
  };
  // 全部專案(39ac5 12-16;9ad07 更正:不是進度樹頂層，是專案卡 ~/.ez2-aib/projects/proj:*/card.json + 開發流程):GET /api/v1/projects(18992)
  //   → [{uid, title, last_open_at, seats_ever:[{seat, code, at}], source:'card'|'dev-flow', …開發流程原欄位}](也收 {projects:[…]})。
  //   d / o = last_open_at(null = 沒開過 ⇒ 空，外框寫「沒有使用紀錄」,排在最後照名字);k = seats_ever 不同的席數(2.0 席 + 只有代號的舊席)。
  //   seat 是 2.0 席才帶得回 AI(人格的專案歷史 hist);seat 是 null 的只有 1.x 代號(code),卡上寫「舊席 …」,不能勾。
  //   開發流程的照舊用 dev-flow 的 id(流程頁、左欄、建專案都認它),看板有更新的 last_at / ai_ever 就取新的;卡片的 id 前綴 pc:。
  //   舊 aibd(這條 404 / 讀不到)= null ⇒ 照舊只列開發流程(projects())
  const SAFE_ID = /[^A-Za-z0-9_.:-]/g;
  const everOf = (p) => (Array.isArray(p && p.seats_ever) ? p.seats_ever : []).filter((x) => x && typeof x === 'object')
    .map((x) => ({ seat: x.seat ? seatOf(x.seat) : '', code: String(x.code || (x.seat ? code(seatOf(x.seat)) : '')).replace(/^@/, '').slice(0, 12), at: String(x.at || '') })).filter((x) => x.seat || x.code);
  const apList = (ap) => (Array.isArray(ap) ? ap : ap && Array.isArray(ap.projects) ? ap.projects : null);
  const apId = (p) => (p.source === 'dev-flow' ? String(p.id != null ? p.id : p.uid) : 'pc:' + String(p.uid).replace(SAFE_ID, '_'));
  const allProjects = (ap, pj, bd) => {
    const L = apList(ap), base = projects(pj, bd); if (!L) return base;
    const B = new Map(base.map((x) => [x.id, x])), out = [];
    for (const p of L) {
      if (!p || (p.uid == null && p.id == null)) continue;
      // 最近(aeb5c L1,9ad07 12-16):只算 AI 真的開過的時間 = seats_ever 裡最新的 at。last_open_at(卡片檔的修改時間也會進去)、看板的最後一步都不算;沒人開過 = 0,排到「其他專案」照名字
      const id = apId(p), E = everOf(p), o = Math.max(0, ...E.map((x) => Date.parse(x.at) || 0)), b = B.get(id); B.delete(id);
      const n = new Set(E.map((x) => x.seat || '@' + x.code)).size, old = [...new Set(E.filter((x) => !x.seat).map((x) => x.code))];
      const r = b ? { ...b } : { id, t: '', d: '', o: 0, k: '' }; r.uid = String(p.uid != null ? p.uid : p.id); // 從專案開 AI 時 seat_open 帶 project_uid(18992 062f19bbe)
      r.t = String(p.title || p.name || r.t || id);
      r.o = o; r.d = o ? fmt(new Date(o).toISOString()) : '';
      if (n && !(Number(r.k) >= n)) r.k = String(n); else if (r.k === DASH) r.k = '';
      if (old.length) r.on = old.length; const cr = fmt(p.created_at); if (cr) r.cr = cr.slice(5, 10).replace('-', '/'); // 小卡列:舊席幾個;同名的專案寫哪一天建立
      if (old.length) r.oc = old.slice(0, 3).join(tr('、')) + (old.length > 3 ? tr(' 等 {n} 席', { n: old.length }) : '');
      out.push(r);
    }
    return out.concat([...B.values()]); // 開發流程有、這條沒列到的照舊列
  };
  const apEver = (ap) => (apList(ap) || []).filter((p) => p && (p.uid != null || p.id != null)).map((p) => [apId(p), everOf(p).filter((x) => x.seat)]);
  // K16:左欄「AI 開發流程外掛」的樹(39ac5 12-15,9ad07 定，原 R40_TODO flow.tree):每個開發流程專案一組 → 大項 → 小項;
  //   小項的站 = 那個專案規章的格子(r40-flow-core.js,和流程頁同一份;不寫死十站):co 站名、s 每站 0 還沒到 / 1 有任務在這站或過了 / 2 底下任務都過了,
  //   g = 底下有任務正在做的那一站。沒有任何項目的專案不列(專案頁已經列了)。外框的 tnode 讀 n.lv(層的名字)、n.co(站名)。
  function flowGroup(no, p, T, keys, names) {
    const FC = window.r40flowcore, at = (n) => { if (n.k === '任務') return T.live[n.no]; for (const t of n.kids) if (T.live[t.no] != null) return T.live[t.no]; return undefined; }; // R22:鍵在 r40flowcore(資料的種類,不給人看)
    const leaf = (n) => { const o = { no: n.no, n: n.name, lv: tr(n.k), s: FC.stUp(keys, n).slice(), co: names }; const g = at(n); if (g != null) o.g = g; return o; };
    return { no, n: String((p && p.name) || (p && p.id) || DASH), lv: tr('專案'), c: T.top.kids.map((n) => (n.k === '大項' /* R22:鍵在 r40flowcore(資料的種類) */ ? { no: n.no, n: n.name, lv: tr('大項'), c: n.kids.map(leaf) } : leaf(n))) };
  }
  // 「AI 開發流程外掛」那一列(原 R40_TODO flow.date):d = 看板上所有專案最後一步裡最新的(還沒走過一步 = 空，外框寫「沒有使用紀錄」);k = 全部任務數。看板讀不到 = DASH
  const flowRow = (bd) => {
    if (!bd || !Array.isArray(bd.projects)) return { d: DASH, k: DASH };
    const at = bd.projects.map((x) => (x && x.last_at) || '').filter((v) => Number.isFinite(Date.parse(v))).sort((a, b) => Date.parse(b) - Date.parse(a))[0];
    return { d: at ? fmt(at) : '', k: String(bd.projects.reduce((a, x) => a + (x && Number.isFinite(x.total) ? x.total : 0), 0)) };
  };
  // 一席現在為什麼不能直接用(seats?all=1 的 state / queue / start_refused_why;aibd seats.rs read_all);能用 = 空
  const seatWhy = (s) => { const st = String(s.state || '').toUpperCase();
    if (st === 'ARCHIVED') return tr('已封存'); if (st === 'SUSPENDED') return tr('已停用'); if (st === 'ERROR') return tr('出錯了'); if (st === 'RECOVERING') return tr('恢復中');
    if (s.queue) return tr('排隊等空位'); if (s.start_refused_why) return tr('上次沒啟動成功'); return ''; };
  // K2:personas + seats?all=1 + sessions → r40b 的 people(u n c at d s b r h)。on = 這一席現在有 running / pending 的 session(r40b 的「使用中」,同 ws.js present())
  // 還在的席(18992 12-16:看 ended_at,不看 state;秒退的那段是 stop_unconfirmed + ended_at)
  const liveOf = (L) => new Set((Array.isArray(L) ? L : []).filter((x) => x && x.ended_at == null && ['running', 'pending', 'stop_unconfirmed'].includes(x.state)).map((x) => x.seat_id));
  // aeb5c N4:一段停得怎樣。ended_at 沒有 = 還在 '';有 ⇒ 看同一筆的 holds_slot(9ad07 12-17:finish() 停不停得乾淨都寫 ended_at,
  //   分得出來的是 holds_slot = !releases_slot):false = 已停止 'ed';true = 還有程序佔著位子 'dirty'(還沒停乾淨);
  //   讀不到 holds_slot(舊後端)⇒ state 是 stop_unconfirmed 算 'dirty',其他算 'ed'。18992 的 ended_at 規則只判「還在不在跑」,不拿來寫字
  const stopKind = (x) => (!x || typeof x !== 'object' ? undefined : x.ended_at == null ? '' : typeof x.holds_slot === 'boolean' ? (x.holds_slot ? 'dirty' : 'ed') : x.state === 'stop_unconfirmed' ? 'dirty' : 'ed');
  // 這一席最新那一段(sessions 新到舊,第一筆)停得怎樣;沒有它的段 undefined
  const stopOf = (L, sid) => stopKind(sid && (Array.isArray(L) ? L : []).find((y) => y && y.seat_id === sid));
  function people(pb, sb, ssb, bd, TE) {
    const seats = (sb && sb.seats) || [];
    const live = liveOf(ssb && ssb.sessions);
    return ((pb && pb.personas) || []).map((p) => {
      const mine = seats.filter((s) => s.persona && s.persona.uid === p.uid)
        .map((s) => ({ id: code(s.seat_id), m: s.model || '', at: fmt(s.updated_at), mode: s.mode || '', ai: s.provider || '', on: !old(s) && live.has(s.seat_id), old: old(s), t: Date.parse(s.updated_at || '') || 0 }))
        .sort((a, b) => b.t - a.t);
      const at = mine.length ? mine[0].t : 0;
      // 排法照 r40b 的 data.py(aeb5c VERIFY-r40-0 M3):席 = 在跑的先、再新到舊;人 = 有在跑的席先、再新到舊、再名字
      //   不再只取 4 席(9ad07 12-16 Andy「AI 席位有些不見了」:一位人格的每一席都要找得到、都能再啟動)
      const s4 = mine.slice().sort((a, b) => (b.on - a.on) || (b.t - a.t));
      // w(39ac5 12-15,q_25a88):這位的席裡現在不能直接用的 {席五碼: 白話原因};專案頁勾了專案、AI 頁把那個專案的席排最上時，有原因的照排、不預勾
      // 最近開過(39ac5 12-16,DESIGN-r40-pick-recent):personas 的 last_open_at(18992;這位任一席最近一次開始工作,null = 沒開過);
      //   舊 aibd 沒有這個鍵 ⇒ 退回各席 updated_at 最新的那筆,of = true(卡片寫「最近更新」,滑過說「這是最後更新時間」)
      const has = Object.prototype.hasOwnProperty.call(p, 'last_open_at'), o = has ? Date.parse(p.last_open_at || '') || 0 : at;
      const w = {}; for (const s of seats) if (s.persona && s.persona.uid === p.uid) { const y = seatWhy(s); if (y) w[code(s.seat_id)] = y; }
      return { u: String(p.uid), n: String(p.display_name || p.uid), c: '', at, d: at ? fmt(new Date(at).toISOString()) : '', s: s4.map(({ t, ...x }) => x), b: p.usual_brain || '', r: '', h: hist(bd, seats, p.uid, TE), w, o, od: o ? fmt(new Date(o).toISOString()) : '', of: !has };
    }).sort((a, b) => (b.s.some((x) => x.on) - a.s.some((x) => x.on)) || (b.at - a.at) || (a.n < b.n ? -1 : a.n > b.n ? 1 : 0));
  }
  // 釘選(39ac5 12-16,DESIGN-r40-pick-recent;18992):AI 頁、專案頁各一份,存 aibd 的頁面設定 pins_ai / pins_project(act prefs_set 帶 expected_revision)。
  //   讀到 revision 0 而且是空的:把這個瀏覽器的舊釘選(aib-newuser-pins)搬過去一次(409 = 別的分頁搬過了,照 aibd 的);之後不再寫 localStorage。
  //   舊 aibd(GET prefs/pins_* 讀不到):AI 頁照舊存這個瀏覽器;專案頁的釘選只留在這一頁(舊 aibd 沒地方放)
  const PIN_OLD = 'aib-newuser-pins';
  const PINS = { ai: { v: [], rev: 0, srv: false, q: Promise.resolve() }, project: { v: [], rev: 0, srv: false, q: Promise.resolve() } };
  const pinOld = () => { try { const v = JSON.parse(localStorage.getItem(PIN_OLD) || '[]'); return Array.isArray(v) ? v.map(String) : []; } catch (e) { return []; } };
  const pinGet = async (k) => { const j = await get('/api/v1/prefs/pins_' + k); if (!j || j.name !== 'pins_' + k || !Array.isArray(j.value) || !Number.isFinite(j.revision)) throw new Error('pins_' + k); return j; };
  const pinTake = (P, j) => { P.v = j.value.map(String); P.rev = j.revision; P.srv = true; };
  async function pinLoad() {
    await Promise.all(['ai', 'project'].map(async (k) => {
      const P = PINS[k];
      let j; try { j = await pinGet(k); } catch (e) { if (k === 'ai') P.v = pinOld(); return; }
      pinTake(P, j);
      const was = k === 'ai' && !j.revision && !j.value.length ? pinOld() : [];
      if (!was.length) return;
      try { const r = await act({ type: 'prefs_set', name: 'pins_ai', expected_revision: 0, value: was }); P.v = was; P.rev = Number(r.revision) || 1; } catch (e) {
        if (e.status === 409) { try { pinTake(P, await pinGet(k)); } catch (x) { /* 讀不到就先用剛才那份 */ } } else P.v = was; // 存不進去(403 等):這一頁先照舊的排,下次再搬
      }
    }));
  }
  // 存:照順序一筆一筆送;revision 不對(別的分頁改過)⇒ 重讀 revision 再送一次這一頁的(本人剛按的為準)
  function pinSave(k, v) {
    const P = PINS[k]; if (!P) return; P.v = v.map(String);
    if (!P.srv) { if (k === 'ai') try { localStorage.setItem(PIN_OLD, JSON.stringify(P.v)); } catch (e) { /* 存不了就只留在這一頁 */ } return; }
    const val = P.v.slice(), put = () => act({ type: 'prefs_set', name: 'pins_' + k, expected_revision: P.rev, value: val }).then((r) => { P.rev = Number(r.revision) || P.rev + 1; });
    P.q = P.q.then(put).catch(async (e) => { if (e.status !== 409) throw e; P.rev = (await pinGet(k)).revision; return put(); }).catch((e) => console.warn('r40: 釘選沒存進 AIB', e) /* R22:鍵在 主控台(給開發看) */);
  }
  // 語系(9ad07 12-17 r41;R22):外框右上換語系 ⇒ 外框、對話框、流程框三個 <html lang> 一起換、重畫(shell.js S52 lgKeep / S53 lgHtml,框裡的 r40-chat-data / r40-flow-data 收 {lg})。
  //   選的存 aibd 頁面設定 lang {v, add}(prefs_set 帶 expected_revision;409 重讀 revision 再送這一頁的),不寫瀏覽器。
  //   讀到 revision 0 而且是空的:把這個瀏覽器舊的 aib.r40.lang(shell 開頁時已讀進 LG)搬過去一次。舊 aibd(不認 lang):只留在這一頁
  const LANG = { rev: 0, srv: false, q: Promise.resolve(), want: null }; // want:aibd 存的語系讀到時外框(shell.js)還沒載 ⇒ 載好再套(39ac5 12-17 真 build 實走:重開頁回到中文)
  const LANG_ST = ['none', 'draft', 'on'];
  // aibd 收的樣子(18992 r41 7881e9ade3 q_d2b57066):v = auto / zh-TW / en / ja / ko,或 x:<名字>,整個 ≤ 64 位元組;名字 1–40 個字(照 Array.from 數)、
  //   前後沒空白、沒有控制字元 / 方向與零寬記號 / U+0020 以外的空白;add ≤ 32 筆、名字不重複、st none|draft|on、by 1–16 個 0-9a-z(可不給)。不合的不送(v 退回 auto、那一筆拿掉)
  const LANG_V = ['auto', 'zh-TW', 'en', 'ja', 'ko'];
  const LANG_BAD = /[\p{Cc}\p{Cf}\p{Zl}\p{Zp}\p{Co}\p{Cn}\p{Cs}\u034f\u115f\u1160\u17b4\u17b5\u180b-\u180f\u2800\u3164\ufe00-\ufe0f\uffa0\u{e0100}-\u{e01ef}]|(?! )\p{Zs}/u; // 跟 aibd is_bad_char 同一條(afb95 N1 附錄 4)
  const langName = (n) => typeof n === 'string' && n === n.trim() && Array.from(n).length >= 1 && Array.from(n).length <= 40 && !LANG_BAD.test(n);
  const langV = (v) => typeof v === 'string' && (LANG_V.includes(v) || (v.startsWith('x:') && langName(v.slice(2)))) && Array.from(v).reduce((n, c) => { const p = c.codePointAt(0); return n + (p < 0x80 ? 1 : p < 0x800 ? 2 : p < 0x10000 ? 3 : 4); }, 0) <= 64; // UTF-8 位元組
  /** 只留 aibd 收的欄位(v、add 的 n / st / by),照 aibd 的上限 */
  const langPick = (L) => {
    const seen = new Set(), add = [];
    for (const x of Array.isArray(L && L.add) ? L.add : []) {
      if (add.length >= 32 || !x || !langName(x.n) || seen.has(x.n)) continue;
      seen.add(x.n); add.push(Object.assign({ n: x.n, st: LANG_ST.includes(x.st) ? x.st : 'none' }, typeof x.by === 'string' && /^[0-9a-z]{1,16}$/.test(x.by) ? { by: x.by } : {}));
    }
    return { v: langV(L && L.v) ? L.v : 'auto', add };
  };
  const langGet = async () => { const j = await get('/api/v1/prefs/lang'); if (!j || j.name !== 'lang' || !Number.isFinite(j.revision)) throw new Error('lang'); return j; };
  /** 外框把語系換成 L:三框跟著換(shell 的 lgHtml / draw / lgSend;不在外框時什麼都不做) */
  const langApply = (L) => { try { if (typeof LG !== 'object' || !LG) { LANG.want = L; return; } const P = langPick(L); LG.v = P.v; LG.add = P.add; if (typeof lgHtml === 'function') lgHtml(); if (typeof draw === 'function') draw(); if (typeof lgSend === 'function') lgSend(); } catch (e) { /* 外框還沒好:下次換語系再說 */ } }; /* global LG, lgHtml, lgSend */
  async function langLoad() {
    const caps = api._ver && api._ver.capabilities && api._ver.capabilities.prefs; // aibd 存哪些頁面設定(18992 r41):有這張單、上面沒有 lang ⇒ 不去試
    if (Array.isArray(caps) && !caps.includes('lang')) return;
    let j; try { j = await langGet(); } catch (e) { return; } // 舊 aibd:只留在這一頁
    LANG.srv = true; LANG.rev = j.revision;
    const v = j.value;
    if (v && typeof v === 'object' && typeof v.v === 'string') return langApply(v);
    // 還沒存過:這個瀏覽器有舊的(不是預設)才搬一次
    if (j.revision || typeof LG !== 'object' || !LG || (LG.v === 'auto' && !(LG.add || []).length)) return;
    try { const r = await act({ type: 'prefs_set', name: 'lang', expected_revision: 0, value: langPick(LG) }); LANG.rev = Number(r.revision) || 1; } catch (e) {
      if (e.status === 409) { try { const k = await langGet(); LANG.rev = k.revision; if (k.value && typeof k.value.v === 'string') langApply(k.value); } catch (x) { /* 讀不到就照這一頁的 */ } }
    }
  }
  /** shell 的 lgKeep:存這一頁選的(照順序一筆一筆送;別的分頁改過 ⇒ 重讀 revision 再送一次,本人剛按的為準) */
  function langSave(L) {
    if (!LANG.srv) return; // 舊 aibd:只留在這一頁,不寫瀏覽器
    const val = langPick(L), put = () => act({ type: 'prefs_set', name: 'lang', expected_revision: LANG.rev, value: val }).then((r) => { LANG.rev = Number(r.revision) || LANG.rev + 1; });
    LANG.q = LANG.q.then(put).catch(async (e) => { if (e.status !== 409) throw e; LANG.rev = (await langGet()).revision; return put(); }).catch((e) => console.warn('r40: 語系沒存進 AIB', e) /* R22:鍵在 主控台(給開發看) */);
  }
  // K3:brains → {uid: name}
  const brains = (b) => Object.fromEntries(((b && b.brains) || []).map((x) => [String(x.uid), String(x.name || x.uid)]));

  const FT = [], FPJ = {};
  let FROW = { d: DASH, k: DASH };
  const api = {
    D: { asof: '', projects: [], people: [], brains: {} },
    TK: { at: '', h: {} },
    VN: { cur: '', at: '', next: '' },
    // r44(9ad07 轉 Andy 12-17 18:3x「為什麼看不到目前用的 r xx 版本?」):aibd /api/v1/version 有 local_label(例 r42-86911aa61f)就寫在版本前面:「r42(86911aa61f) · 0.2.0-preview.21」;沒有照舊只寫版本
    verWith(ver) { const v = api._ver, l = v && typeof v.local_label === 'string' && /^[0-9A-Za-z._-]{1,40}$/.test(v.local_label) ? v.local_label : '', m = /^(r\d+)-([0-9a-f]{7,40})$/.exec(l), L = m ? m[1] + '(' + m[2] + ')' : l; return L && ver ? L + ' · ' + ver : ver; },
    TODO: R40_TODO,
    real: false,
    // 外框一載入就拿這個陣列(AF.kids);讀到樹以後就地換內容再 draw()(不換陣列本身)
    flowTree: () => FT,
    flowRow: () => FROW,
    // 開發流程外掛開著(讀得到 dev-flow/projects)才列「AI 開發流程外掛」那一列(shell.js S41);還沒讀 = 照列
    flowOn: () => api._pj !== null,
    flowPj: (no) => FPJ[no] || '',
    // 釘選(外框的 PIN / PINP 從這裡拿一份、改了交回來)
    pins: (k) => (PINS[k] ? PINS[k].v.slice() : []),
    pinSave,
    // r46 草稿停手幾秒暫存(1–30,預設 3):存這個瀏覽器 localStorage 'aib.r40.draftSecs';對話框(ws.js dsSecs)讀同一個鍵,設定頁(r40-set.js 不碰瀏覽器存取)經這兩支讀寫
    draftSecs: () => { let v = NaN; try { v = Number(localStorage.getItem('aib.r40.draftSecs')); } catch (e) { /* 讀不到用預設 */ } return Number.isInteger(v) && v >= 1 && v <= 30 ? v : 3; },
    draftSecsSave: (n) => { if (!(Number.isInteger(n) && n >= 1 && n <= 30)) return false; try { localStorage.setItem('aib.r40.draftSecs', String(n)); return true; } catch (e) { return false; } },
    langSave, _lang: LANG, _langLoad: () => langLoad(), _langPick: langPick,
    // 還沒接上的格子:畫「—」,按下去跳一行
    todo: (key) => (R40_TODO[key] ? `<span class="r40-todo" data-todo="${key}" title="${todoText()}">${DASH}</span>` : ''),
    isTodo: (key) => !!R40_TODO[key],
    _models: models,
    _conv: { projects, people, brains, flowGroup, flowRow, pinLoad, PINS, allProjects, apEver, langPick }, // ws-static 在 vm 裡實跑這幾支
  };
  window.r40data = api;

  // data-st → CSSOM(CSP 下唯一能用的方式)
  const put = (el) => { const v = el.getAttribute('data-st'); if (el.__st !== v) { el.style.cssText = v || ''; el.__st = v; } };
  const sweep = (n) => { if (n.nodeType !== 1) return; if (n.hasAttribute('data-st')) put(n); for (const x of n.querySelectorAll('[data-st]')) put(x); };
  new MutationObserver((ms) => { for (const m of ms) { if (m.type === 'attributes') put(m.target); else for (const n of m.addedNodes) sweep(n); } })
    .observe(document.documentElement, { subtree: true, childList: true, attributes: true, attributeFilter: ['data-st'] });

  // 按到還沒接上的元件
  document.addEventListener('click', (e) => {
    const t = e.target.closest && e.target.closest('[data-todo]');
    if (!t) return;
    // 外框自己也在 document 的捕獲階段聽 click(語系、外掛開關…):這支先登記，用 stopImmediatePropagation 才擋得住它們
    e.preventDefault(); e.stopImmediatePropagation();
    // 放 body:#nst 有 z-index 12,放裡面會被對話窗的暗底(.ov z 20)蓋住(39ac5 12-15 真頁面實走：新增語系窗裡按了看不到)
    const box = document.body;
    if (!box) return;
    const p = document.createElement('div');
    p.className = 'r40-todo-say';
    p.setAttribute('role', 'status');
    const it = R40_TODO[t.dataset.todo];
    p.textContent = it && it.why === 'not_built' ? tr(it.say) : todoText();
    box.append(p);
    setTimeout(() => p.remove(), 2600);
  }, true);

  function startShell() {
    // 分類夾接 AIB(r40-fold.js)先載,shell.js 一存 SD 就叫得到 r40fold.kick
    const f = document.createElement('script');
    f.src = 'r40-fold.js';
    document.body.append(f);
    // 帳號列共用:拖曳、用量格子、品牌 LOGO(r40-sort.js,Andy 12-22;AI 登入與選算力的窗都用)
    const so = document.createElement('script');
    so.src = 'r40-sort.js';
    document.body.append(so);
    // 派工單:開席視窗的「交給誰、要它做什麼、可以做到哪裡」,和開好以後只送給那一位的第一句(r40-dispatch.js)
    const dp = document.createElement('script');
    dp.src = 'r40-dispatch.js';
    document.body.append(dp);
    // 派工單裡「我的範本」那一排:自己存的權限(r40-tpl.js)
    const tp = document.createElement('script');
    tp.src = 'r40-tpl.js';
    document.body.append(tp);
    // LOGO 小卡、專案下面的 LOGO(r40-card.js,Andy 12-22 22:47)
    const cd = document.createElement('script');
    cd.src = 'r40-card.js';
    document.body.append(cd);
    // 左下「AI 登入」接帳號接力(b58db 12-15;r40-acct.js)
    const ac = document.createElement('script');
    ac.src = 'r40-acct.js';
    document.body.append(ac);
    // 左下「外掛」接真的外掛區(39ac5 12-15;r40-plug.js)
    const pl = document.createElement('script');
    pl.src = 'r40-plug.js';
    document.body.append(pl);
    // 左下「功能」四頁的畫面:介紹、圖示、狀態、固定的四顆按鈕(r40-four.js + r40-four.css,Andy 12-23)
    const f4c = document.createElement('link');
    f4c.rel = 'stylesheet';
    f4c.href = 'r40-four.css';
    document.head.append(f4c);
    const f4 = document.createElement('script');
    f4.src = 'r40-four.js';
    document.body.append(f4);
    // 左上 AIB:有新版、升級、安裝時間(b58db 12-15;r40-upd.js)
    const up = document.createElement('script');
    up.src = 'r40-upd.js';
    document.body.append(up);
    // 席位面板的「權限」接真的權限(b58db 12-15;r40-perm.js)
    const pm = document.createElement('script');
    pm.src = 'r40-perm.js';
    document.body.append(pm);
    // 頂列「設定」頁下半:本人確認方式、自動接續上限、AI 互傳上限、結束 AIB(b58db 12-16;r40-set.js,shell.js 的 set() 叫它)
    const se = document.createElement('script');
    se.src = 'r40-set.js';
    document.body.append(se);
    // 「設定」頁最下面的問題回報(r40-report.js,r40-set.js 的 html() 叫它)
    const rp = document.createElement('script');
    rp.src = 'r40-report.js';
    document.body.append(rp);
    // 左下「GitHub」接登記倉、連一個倉庫、存權杖(b58db 12-15;r40-gh.js)
    const gh = document.createElement('script');
    gh.src = 'r40-gh.js';
    document.body.append(gh);
    // 左下「佈景」接重點色、字的大小(這個瀏覽器的顯示設定;b58db 12-15;r40-look.js)
    const lk = document.createElement('script');
    lk.src = 'r40-look.js';
    document.body.append(lk);
    // 左下「主機」接真的主機清單、檢查連線、登記伺服器(b58db 12-15;r40-host.js)
    const hs = document.createElement('script');
    hs.src = 'r40-host.js';
    document.body.append(hs);
    // 左下「功能 → SKILL」接技能清單與開關(b58db 12-15;r40-skill.js,skill_list 跟對話框的「/」共用)
    const sk = document.createElement('script');
    sk.src = 'r40-skill.js';
    document.body.append(sk);
    // 共用「本人驗證」(r40-owner.js):要 Touch ID / Windows Hello 的動作都走這支
    const ow = document.createElement('script');
    ow.src = 'r40-owner.js';
    document.body.append(ow);
    // 雙擊頭像的面板:開啟本席 / 關閉本席(r40-seat.js,用上面的本人驗證)
    const sw = document.createElement('script');
    sw.src = 'r40-seat.js';
    document.body.append(sw);
    // 設定窗的「AI 模型」選了別的版本先問、確定才換(r40-model.js,39ac5 12-16 r41;shell.js choose() 交過來，用上面的本人驗證)
    const mo = document.createElement('script');
    mo.src = 'r40-model.js';
    document.body.append(mo);
    // 設定窗「AI 品牌」:換別家要本人驗證(r40-brand.js,b58db 12-17 Andy;aibd 沒有 seat_brand_set 就寫不能換、不送)
    const bd = document.createElement('script');
    bd.src = 'r40-brand.js';
    document.body.append(bd);
    // 左欄「停著的 AI」與再啟動(r40-stop.js,39ac5 12-16 Andy 急件:換版後席都停了,新畫面找不到、開不回來;也用上面的本人驗證)
    const st = document.createElement('script');
    st.src = 'r40-stop.js';
    document.body.append(st);
    // 左欄運作中的 AI 緩緩往上(r40-heat.js,b58db 12-17 Andy 19:5x;讀 39ac5 的 __seatState,30 秒最多換一次)
    const ht = document.createElement('script');
    ht.src = 'r40-heat.js';
    document.body.append(ht);
    // 撞上限自動換帳號的倒數卡(r40-relay.js,b58db 12-17 r45;9ad07 派):右下一張(多位合併),對話頁交清單過來
    const rl = document.createElement('script');
    rl.src = 'r40-relay.js';
    document.body.append(rl);
    // 整艙停發時上方那一條與「繼續」(r40-halt.js,b58db 12-19 r46;9ad07 派)
    const hl = document.createElement('script');
    hl.src = 'r40-halt.js';
    document.body.append(hl);
    // AI 互傳「全不設限」:頂列標記、開與重讀、五種提醒卡(r40-raise.js,b58db 12-19 r47)
    const tl = document.createElement('script');
    tl.src = 'r40-raise.js';
    document.body.append(tl);
    // 頭像左下的算力來源小標與選來源的窗(r40-src.js;9ad07 SPEC-host-plugin-seat-source A)。shell.js 的 sav() 叫它,要先載
    const sc = document.createElement('script');
    sc.src = 'r40-src.js';
    document.body.append(sc);
    // 頭像右上角的外掛角標插槽 seat-badge 與第一方的卡住提醒(widgets/r40-badge.js;規格 r5 §2.3,COUNCIL-r40-chat-next6 2)
    // 按指紋前列出等著簽的單與全文(b58db 12-16,9ad07 甲;r40-consent.js 讀 GET /api/v1/consent/pending)
    const cs = document.createElement('script');
    cs.src = 'r40-consent.js';
    document.body.append(cs);
    // 待決收齊:一份清單的規則、左欄和「工作台」旁邊的數字(r40-need.js)。shell.js 畫的時候叫它,要先載
    const nd = document.createElement('script');
    nd.src = 'r40-need.js';
    document.body.append(nd);
    const bg = document.createElement('script');
    bg.src = 'widgets/r40-badge.js';
    document.body.append(bg);
    const s = document.createElement('script');
    s.src = 'shell.js';
    s.onload = () => {
      try { afterShell(); } catch (e) { console.error('r40 afterShell', e); }
      // 外框沒有 ws.js:效能報告由共用的 aib-page.js 量、送(page=shell;重畫次數數 shell.js 的 draw)
      if (typeof AIB_PAGE === 'object' && AIB_PAGE) AIB_PAGE.perfStart({ tok, draw: 'draw' });
      // boot 讀語系時 shell.js 還沒載(langApply 先記在 LANG.want):現在套上,三框一起換
      if (LANG.want) { const w = LANG.want; LANG.want = null; langApply(w); }
      // §6.14 Claude Duet（bot）:開 AI 窗的品牌多一列(r40-bot.js;要等 shell.js 的 AIS / MODELS / fd 在)
      const bt = document.createElement('script');
      bt.src = 'r40-bot.js';
      document.body.append(bt);
      // 「排程」分頁與上方頁(r40-sched.js,外掛「AIB 排程」;要等 shell.js 的 TBI / PLG 在)
      const sd = document.createElement('script');
      sd.src = 'r40-sched.js';
      document.body.append(sd);
    };
    document.body.append(s);
  }

  /* ---------- shell.js 載入以後(b58db R40-0):shell.js 的頂層 const / function(S、MODELS、openAll …)在全域語彙範圍,這裡拿得到 ---------- */
  // 9ad07 12-16:換版延續的配對被擋(403 pair_carried)⇒ 跟 r40owner.act 同一條:就地按指紋重新確認,成功就同一個 act 再送一次(開 AI 是換版後最常用的)
  const ACT_WHAT = { seat_open: '開 AI', prefs_set: '存釘選', dev_flow_project_create: '建專案' }; // R22:值是 tr 的鍵
  const act = async (b, again) => {
    const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
    const r = await fetch('/api/v1/act', { method: 'POST', headers: tabH({ Authorization: 'Bearer ' + tok(), 'Content-Type': 'application/json' }), body: JSON.stringify(b), cache: 'no-store', credentials: 'omit' });
    const j = await r.json().catch(() => ({}));
    if (!r.ok) {
      const c = j.reason || j.code || ('HTTP ' + r.status); const e = new Error(c); e.code = c; e.status = r.status; e.body = j;
      if (!again && window.r40owner && typeof window.r40owner._carried === 'function' && window.r40owner.isCarried(e)) { await window.r40owner._carried(b.type, b, (ACT_WHAT[b.type] ? tr(ACT_WHAT[b.type]) : tr('做這件事')), j.reconfirm_act); return act(b, true); }
      throw e;
    } // aibd 的 Refusal 把細的原因放在 reason(persona_missing 等)
    return j;
  };
  // 開席視窗、設定窗的幾句(shell.js 由 aib-xtask page-rules 接過來)
  // 開過的席位:第二大腦、角色、專案 aibd 沒有動作可以換 ⇒ 那一格變灰、寫原因,不讓人選了以為有用
  const LOCKS = ['brain', 'role', 'pj'];
  api.lock = (a, f) => (a && a.seat && a.seat !== 'new' && LOCKS.includes(f) ? tr('開好後不能換,要換請開新席位') : '');
  // 變灰的那一格寫什麼:專案照 aibd 記的;第二大腦、角色這一頁還讀不到這一席真的綁哪個,不拿人格「常用」的冒充
  api.lockSay = (a, f) => (f === 'pj' ? '' : tr('照開席時選的'));
  api.lockNote = (L) => (L.some((a) => api.lock(a, 'brain')) ? tr('開過的席位,第二大腦、角色、專案不能換;要換請開新席位。') : '');
  api.mulNote = (f, n) => (!n ? '' : f === 'model' ? tr('{n} 位是別家,沒有改', { n }) : tr('{n} 位已經開過,沒有改', { n }));
  // 按「一起開啟」之前先說會不會排隊:aibd 同時最多跑 max_sessions 席;讀不到上限就不寫
  const isBot = (b) => !!(window.r40bot && window.r40bot.isBot(b));
  api.queueNote = (L, open) => {
    const max = Number(api._ver && api._ver.max_sessions) || 0; if (!max) return '';
    const run = (open || []).filter((o) => o.st !== 'bad' && o.stop !== 'ed' && !isBot(o.brand));
    const need = L.filter((a) => !isBot(a.brand) && (a.seat === 'new' || !run.some((o) => o.code === a.seat))).length, free = Math.max(0, max - run.length);
    return need > free ? tr('先開 {a} 席,另外 {b} 席排隊,前面有一位停下來就輪到', { a: free, b: need - free }) : '';
  };
  api.queueAt = (n) => tr('排隊中,第 {n} 位', { n }); // 左欄(shell.js sst);位子讀對話框的 __seatQueueAt(ws.js)
  /** 五碼 → 完整 seat_id:畫面照 r40b 顯示五碼,送出時換回完整的(對話層也讀這張) */
  const FULL = window.R40_FULL = {};
  const fillFull = (sb) => { for (const s of (sb && sb.seats) || []) FULL[code(s.seat_id)] = s.seat_id; };
  /** 各家模型:只用 aibd 向帳號查到的(內建別名不算)。查不到的那一家寫「—」(9ad07 12-15:不留 r40b 的清單);
      選「—」開席就不帶 model,由 aibd 用那一家的預設 */
  function models(M, v) {
    const got = {};
    for (const p of (v && v.capabilities && v.capabilities.providers) || []) {
      // 別名(source alias)照舊不列;但這一家只有別名(claude:fable / opus / sonnet / haiku)就列別名，不然選單一個都沒有(9ad07 12-16;aibd default_model_set 也收別名)
      //   「有真型號就濾掉別名」是 2a37a1bea(12-16)為有自己型號清單的那幾家寫的(grok 的 grok_known、codex 的型號、seen 補的列):那幾家的別名(fast…)跟真型號重複
      //   C9 (d)(9ad07;18992 d24403dbca):source cli_list = aibd 替「有席被設成、目錄沒有」的型號補的一列(例 claude-fable-5-2)⇒ 不算真型號、不擠掉別名,
      //   原本的列(預設、fable / opus / sonnet / haiku)照舊全在,cli_list 的列加在最後(跟聊天框 /model 選單同一個順序)
      const A0 = (p.models || []).filter((m) => m && m.id), cli = A0.filter((m) => m.source === 'cli_list'), L = A0.filter((m) => m.source !== 'cli_list'), real = L.filter((m) => m.source !== 'alias');
      //   只有別名時第一項放「預設(…)」(不帶 model,照 aibd 的 default_models):新席預設選第一項，不能因為列了別名就改成每次都送 fable
      got[p.id] = (real.length ? [] : L.length ? [['', '']] : []).concat((real.length ? real : L).map((m) => [String(m.id), verLabel(m)])).concat(cli.map((m) => [String(m.id), verLabel(m)]));
    }
    for (const k of Object.keys(M)) M[k] = got[k] && got[k].length ? got[k].map((x) => (x[0] === '' ? ['', api.dfltName(k)] : x)) : [['', api.dfltName(k)]];
  }
  // r41 版本目錄(18992;9ad07 r41 1):providers[].models[] 有 model_id(真的版號 id)、version_label(「Fable 5.2」)、alias、latest。
  //   知道 ⇒「Fable 5.2(claude-fable-5-2)」;claude 別名還沒有夥伴說過是哪一版(model_id null)⇒ 只寫別名 + 一小句「· 還不知道版號」(18992 r46 模型列:清單沒給、也沒席說過的列;原本的長句拿掉),不寫最新、不編號碼;
  //   舊 aibd 沒有這幾欄 ⇒ 照舊(label 去掉括號)。最新 = latest 而且 version_label 有值
  const str = (x) => typeof x === 'string' && !!x;
  api.tr = tr; api._TR = TR;
  function verLabel(m) {
    const old = String(m.label || m.id).replace(/[((].*$/, '').trim() || String(m.id);
    if (!('model_id' in m) && !('version_label' in m)) return old;
    if (str(m.model_id) && str(m.version_label)) return m.version_label + '(' + m.model_id + ')' + (m.latest === true ? tr(' · 最新') : '');
    if (str(m.model_id)) return m.model_id;
    return tr('{a} · 還不知道版號', { a: str(m.alias) ? m.alias : String(m.id) });
  }
  const provOf = (b) => ((api._ver && api._ver.capabilities && api._ver.capabilities.providers) || []).find((p) => p && p.id === b) || null;
  // 沒指定模型的席 / 新席：寫它實際會用的(9ad07 12-16,原本寫「—」或「沒有版號紀錄」):開席沒帶模型時 aibd 用 version.default_models 這一家的(default_model.rs pick);
  //   這一家沒設預設 = 交給那家 AI 程式自己選。r41:provider.default_resolves {model, model_id, version_label} 是預設實際用的那一版(18992)
  api.dfltName = (b) => {
    const r = (provOf(b) || {}).default_resolves;
    if (r && typeof r === 'object') return str(r.model_id) && str(r.version_label) ? tr('預設 · {v}', { v: r.version_label + '(' + r.model_id + ')' }) : str(r.model_id) ? tr('預設 · {v}', { v: r.model_id }) : tr('預設(還沒有夥伴說過是哪一版)');
    const m = api._ver && api._ver.default_models && api._ver.default_models[b]; return typeof m === 'string' && m ? tr('預設({m})', { m }) : tr('預設({b} 自己選)', { b: (typeof AIS === 'object' && AIS && AIS[b]) || b });
  };
  /** 預設實際用的那一版 id(換模型選「預設」時送這個;不知道 = '',不送) */
  api.dfltId = (b) => { const r = (provOf(b) || {}).default_resolves; return r && str(r.model_id) ? r.model_id : ''; };
  // r41 #9(9ad07;18992 GET /api/v1/brains 的 library_why / library_skipped / demo):第二大腦下拉是空的時寫為什麼，不只留「先不指定」;四語(R22)
  const BRAIN_WHY = { // R22:四語表
    missing: { 'zh-TW': '找不到第二大腦庫(預設 ~/Ez2/Vault)', en: 'No second-brain library found (default ~/Ez2/Vault)', ja: 'セカンドブレインのライブラリが見つかりません(既定 ~/Ez2/Vault)', ko: '세컨드 브레인 라이브러리를 찾을 수 없습니다(기본 ~/Ez2/Vault)' },
    link: { 'zh-TW': '~/Ez2/Vault 是捷徑(連結),為了安全不讀', en: '~/Ez2/Vault is a shortcut (link); not read, for safety', ja: '~/Ez2/Vault はショートカット(リンク)なので、安全のため読みません', ko: '~/Ez2/Vault 는 바로가기(링크)라서 안전을 위해 읽지 않습니다' },
    bad: { 'zh-TW': '第二大腦資料夾不能用', en: 'The second-brain folder cannot be used', ja: 'セカンドブレインのフォルダが使えません', ko: '세컨드 브레인 폴더를 사용할 수 없습니다' },
    empty: { 'zh-TW': '第二大腦庫裡還沒有大腦', en: 'The second-brain library has no brains yet', ja: 'セカンドブレインのライブラリにまだブレインがありません', ko: '세컨드 브레인 라이브러리에 아직 브레인이 없습니다' },
    demo: { 'zh-TW': '還沒接上第二大腦的庫', en: 'Not connected to a second-brain library yet', ja: 'セカンドブレインのライブラリにまだつながっていません', ko: '아직 세컨드 브레인 라이브러리에 연결되지 않았습니다' },
    unread: { 'zh-TW': '讀不到第二大腦清單', en: 'Could not read the second-brain list', ja: 'セカンドブレインの一覧を読めません', ko: '세컨드 브레인 목록을 읽을 수 없습니다' },
    skipped: { 'zh-TW': '有 {n} 個大腦撞號,沒有列出', en: '{n} brains share an id and are not listed', ja: '{n} 個のブレインが ID 重複のため表示されていません', ko: '{n}개 브레인이 ID 가 겹쳐 표시되지 않았습니다' },
  };
  /** 下拉是空的(或有撞號沒列出)時那一句;有大腦、沒撞號 = '' */
  api.brainWhy = (b = api._br, lg = (document.documentElement && document.documentElement.lang) || 'zh-TW') => {
    const T = (k) => BRAIN_WHY[k][lg] || BRAIN_WHY[k][lg.split('-')[0]] || BRAIN_WHY[k]['zh-TW'];
    const L = (b && Array.isArray(b.brains) && b.brains) || [], sk = (b && Array.isArray(b.library_skipped) && b.library_skipped.length) || 0;
    const skip = sk ? T('skipped').replace('{n}', String(sk)) : '';
    if (L.length && !(b && b.demo === true)) return skip;
    const w = !b ? 'unread' : b.library_why === 'default_missing' || b.library_why === 'unset' ? 'missing' : b.library_why === 'root_is_link' ? 'link' : b.library_why ? 'bad' : b.demo === true ? 'demo' : 'empty';
    return T(w) + (skip ? ';' + skip : '');
  };
  // r41 #10A(aeb5c L1):重新整理後讀回在跑的席，專案不能變空的。aibd 還記著這一席綁哪個專案:
  //   先看席位清單那一列的 project_uid(18992 加的話);沒有就看 /api/v1/projects 的 seats_ever 裡這一席最新的那一筆。對到專案頁上的 id(apId)
  const PJN = {}; api.pjNew = (sid, pj) => { PJN[sid] = pj; };
  api.pjOf = (sid) => {
    if (!sid) return '';
    if (PJN[sid]) return PJN[sid];
    const L = apList(api._ap) || [], row = ((api._se && api._se.seats) || []).find((x) => x && x.seat_id === sid);
    const byUid = (u) => { const p = L.find((y) => y && (y.uid === u || (y.source === 'dev-flow' && String(y.id) === u))); return p ? apId(p) : ''; };
    if (row && typeof row.project_uid === 'string' && row.project_uid) { const id = byUid(row.project_uid); if (id) return id; }
    let best = '', at = -1;
    for (const p of L) for (const x of everOf(p)) if (x && x.seat === sid) { const t = Date.parse(x.at) || 0; if (t > at) { at = t; best = apId(p); } }
    return best;
  };
  /** 席記的模型不在選單上(例如記的是 claude-opus-5-5,選單是別名):照目錄找同一版的名字;找不到照原樣 */
  // aeb5c VERIFY-r45-pv7-model L(a):⌘R 後席位設定那格寫原始 id(claude-opus-5-5):席是換過去的,別名列沒記到這個 id(M1 後端),清單對不到 ⇒
  //   再看這一家預設實際用的那一版(default_resolves);對得到就跟沒重整時一樣寫「Opus 5.5(claude-opus-5-5)」,都對不到才照原 id(不編)
  api.verName = (b, m) => {
    const P = provOf(b) || {}, L = P.models || [], x = L.find((y) => y && (y.id === m || y.model_id === m)); if (x) return verLabel(x);
    const d = P.default_resolves; return d && str(d.model_id) && d.model_id === m && str(d.version_label) ? d.version_label + '(' + d.model_id + ')' : m;
  };
  // 給對話那一框用：問答板「誰答的」寫模型的名字(39ac5 r45,9ad07 q_981409a8);外框的 modelName 是這一框的全域 const,別框拿不到
  api.modelOf = (b, m) => { try { return String(modelName(b, m)); } catch (e) { return String(m); } };
  /** 兩個寫法是不是同一版(別名 opus 跟它說過的 claude-opus-5-5):換模型時同一版不問、不送 */
  // r45 當場換模型(b58db,9ad07 派;18992 形狀定了只換這兩支的來源):aibd 說能當場換(capabilities.seat_model_live)、這家每個版本的貴不貴(models[].cost_rank,數字大 = 貴)
  // aeb5c VERIFY-r45-pv7-model M2:aibd 知道版號後 /version 的別名列當下就變了,頁面卻要 ⌘R。用到版號的時候(打開 /model 選單、換模型送出成功)重讀一次:
  //   換掉 _ver、重算 MODELS(左欄 / 席位設定下拉照它畫),有變才重畫外框;同時只跑一次,不輪詢。回 true = 有變
  let verP = null;
  // 開著的席那格的名字是開的當下算好存著的(o.model):版號剛知道 ⇒ 照新的清單重算一次(L(a):不用 ⌘R 也不會停在原始 id)
  const relabel = () => { try { for (const o of (typeof S === 'object' && S && S.open) || []) if (o && o.brand && o.mid && typeof modelName === 'function') o.model = modelName(o.brand, o.mid); } catch (e) { /* 外框還沒好 */ } };
  api.verRefresh = () => verP || (verP = get('/api/v1/version').then((ve) => {
    if (!ve || typeof ve !== 'object') return false;
    const pv = (v) => JSON.stringify((v && v.capabilities && v.capabilities.providers) || null), ch = pv(api._ver) !== pv(ve);
    api._ver = ve;
    if (ch && typeof MODELS === 'object' && MODELS) { models(MODELS, ve); relabel(); if (typeof draw === 'function') draw(); }
    return ch;
  }).catch(() => false).finally(() => { verP = null; }));
  // 開席、再啟動、換品牌以前寫明:人格和權限說明會送到哪家公司。只寫知道的:
  //   capabilities.persona_told {品牌: 'first_message' 跟第一句話一起 / 別的字 = 一開始就給 / null 不給}(還沒有這一欄的 aibd ⇒ 看這一頁剛才開席的回答 persona.by);
  //   都沒有 ⇒ 只有 Claude、Codex 本來就會交,別家不寫。這張人格卡沒有內文(by 是 null)⇒ 只寫權限說明;開席以前看不出卡是不是空的 ⇒ 寫「人格卡裡寫的」,空的也不會說錯
  const TOLD = {}, own = (o, k) => !!o && typeof o === 'object' && Object.prototype.hasOwnProperty.call(o, k);
  api.told = (u, brand, r) => { const p = r && r.persona; if (!own(p, 'by')) return; if (p.by === null) TOLD[u + '|' + brand] = null; else { delete TOLD[u + '|' + brand]; TOLD[brand] = String(p.by); } };
  api.goes = (a) => {
    const b = String((a && a.brand) || ''), mk = typeof AIB_PAGE === 'object' && AIB_PAGE && own(AIB_PAGE.MAKER, b) ? AIB_PAGE.MAKER[b] : '', s = a && Array.isArray(a.s) ? a.s.find((x) => x.id === a.seat) : null;
    if (!mk || (s && s.on)) return ''; // 開著的不重帶
    const C = api._ver && api._ver.capabilities && api._ver.capabilities.persona_told, by = own(TOLD, a.u + '|' + b) ? null : own(C, b) ? C[b] : own(TOLD, b) ? TOLD[b] : b === 'claude' || b === 'codex' ? 'start' : '', to = mk + ' (' + ((typeof AIS === 'object' && AIS[b]) || b) + ')';
    return by === null ? tr('權限說明會送到 {x}', { x: to }) : by === 'first_message' ? tr('權限說明和人格卡裡寫的，會跟第一句話一起送到 {x}', { x: to }) : by ? tr('權限說明和人格卡裡寫的，會送到 {x}', { x: to }) : '';
  };
  api.liveModel = () => { const C = api._ver && api._ver.capabilities; return !!(C && C.seat_model_live === true); };
  api.modelRank = (b, id) => { const L = (provOf(b) || {}).models || [], r = L.find((z) => z && (z.id === id || z.model_id === id)); return r && Number.isFinite(r.cost_rank) ? r.cost_rank : null; };
  // afb95 M1(C6 審):兩個別名對到同一個 model_id(例 opus / opus[1m] 都回 claude-opus-5-5)時不算同一個 —— 只有字面相同、或清單裡只有一列對到那個 model_id 才算;
  // 否則「已經是」會擋住、席位設定會灰掉,兩條路都換不過去。用它的三處(r40-cmd isCur、ws.js mswSame、shell S57)和 r40-model differs 同一條規則,讓 aibd 判
  // M1b(18992 實測 claude 2.1.351:清單有 default → claude-opus-5-5,跟 opus 同一個):「default」這一列不拿來比、也不算進「幾列對到」——
  //   不然 opus 永遠有兩列對到、永遠標不出「現在用的」;default 只在字面相同時算同一個
  api.sameVer = (b, x, y) => { if (x === y) return true; if (!x || !y) return false; const L = ((provOf(b) || {}).models || []).filter((z) => z && z.id !== 'default'), id = (m) => { const r = L.find((z) => z.id === m); return r && str(r.model_id) ? r.model_id : m; }, a = id(x); return a === id(y) && L.filter((z) => z.model_id === a).length < 2; };
  // 外框畫出來的「—」(r40b 的版面照畫，值是 DASH)標成 R40_TODO 的鍵:按下去跳「這個功能還沒接上」、驗收時當遮罩(aeb5c M2)。
  // 認得的才標 data-todo;認不得的標 data-dash(不擋點、不遮),todocheck 會列出來，要回來補規則或登記鍵。
  const DASH_RULES = [[/最近 —/, 'proj.date'], [/— 位 AI 做過/, 'proj.count']]; // R22:鍵在 shell.js(認外框畫出來的字)
  function markDash(root) {
    const w = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, { acceptNode: (t) => (t.data.includes(DASH) && t.parentElement && !t.parentElement.closest('[data-todo],[data-dash],select,option,textarea,script,style') ? 1 : 2) });
    const L = []; for (let t = w.nextNode(); t; t = w.nextNode()) L.push(t);
    for (const t of L) {
      if (!t.parentNode) continue;
      const i = t.data.indexOf(DASH), ctx = t.data.slice(Math.max(0, i - 6), i + 9), rule = DASH_RULES.find(([re]) => re.test(ctx));
      // 名字裡的破折號(「場景地圖 — 島嶼」):兩邊都是字、又不是規則認得的,不動
      if (!rule && /[^\s·:：(（]$/.test(t.data.slice(0, i).trimEnd()) && /^[^\s·:：)）]/.test(t.data.slice(i + 1).trimStart())) continue; // R22:鍵在 標點(認字的界線)
      const mid = t.splitText(i); mid.splitText(DASH.length);
      const s = document.createElement('span');
      if (rule && R40_TODO[rule[1]]) { s.className = 'r40-todo'; s.dataset.todo = rule[1]; s.title = todoText(); } else s.dataset.dash = '';
      mid.replaceWith(s); s.append(mid);
    }
  }
  function watchDash() {
    const app = document.getElementById('app') || document.body; let q = 0;
    markDash(app);
    new MutationObserver(() => { if (!q) q = requestAnimationFrame(() => { q = 0; markDash(app); }); }).observe(app, { subtree: true, childList: true, characterData: true });
  }

  // K16 的讀法(只讀 GET):外框載好以後在背景讀，不擋外框。每個專案的 tree + items(同時最多 4 個專案)、規章各讀一次;
  //   先畫樹(站都還是 0),再讀每個任務的卡(同時最多 6 張)補站的狀態，再畫一次。一個專案讀不到就不列它，記在 r40data.flowErr。
  const DF = '/api/v1/dev-flow';
  const pool = async (L, n, f) => { let i = 0; await Promise.all(Array.from({ length: Math.min(n, L.length) }, async () => { while (i < L.length) { const k = i++; await f(L[k], k); } })); };
  async function flowFill(pj, g = get) {
    const FC = window.r40flowcore; if (!FC) return;
    const L = ((pj && pj.projects) || []).filter((p) => p && p.id != null), books = {}, got = [];
    const book = (id) => books[id] || (books[id] = g(`${DF}/rulebooks/${encodeURIComponent(id)}`).catch((e) => { api.flowErr.push(String(e.message || e)); return null; }));
    await pool(L, 4, async (p, i) => {
      try {
        const id = encodeURIComponent(String(p.id)), [tb, ib] = await Promise.all([g(`${DF}/projects/${id}/tree`), g(`${DF}/projects/${id}/items`)]);
        if (!tb || !Array.isArray(tb.rows) || !tb.rows.length) return;
        const B = await book((ib && ib.rulebook) || p.ruleset || 'builtin:general'), keys = FC.cellKeys(B);
        got[i] = { p, T: FC.tree(p, tb, ib, keys), keys, names: FC.cols(B) };
      } catch (e) { api.flowErr.push(String(e.message || e)); }
    });
    const G = got.filter(Boolean);
    const put = () => {
      const out = G.map((x, i) => flowGroup(String(i + 1), x.p, x.T, x.keys, x.names));
      for (const k of Object.keys(FPJ)) delete FPJ[k];
      G.forEach((x, i) => { FPJ[String(i + 1)] = String(x.p.id); });
      FT.splice(0, FT.length, ...out);
      if (typeof draw === 'function') draw();
    };
    if (!G.length) return;
    put();
    const tasks = G.flatMap((x) => [...x.T.node.values()].filter((n) => n.k === '任務').map((n) => [x, n])); // R22:鍵在 r40flowcore(資料的種類,不給人看)
    await pool(tasks, 6, async ([x, n]) => { try { n.st = FC.stOfCard(x.keys, await g(`${DF}/items/${encodeURIComponent(n.id)}/card`)); } catch (e) { api.flowErr.push(String(e.message || e)); } });
    if (tasks.length) put();
  }
  api.flowErr = [];
  api._flowFill = flowFill;

  function afterShell() {
    watchDash();
    // 左欄「AI 開發流程外掛」的樹(K16):共用的 r40-flow-core.js 載好才讀
    const fc = document.createElement('script');
    fc.src = 'r40-flow-core.js';
    fc.onload = () => { flowFill(api._pj).catch((e) => api.flowErr.push(String(e.message || e))); };
    document.body.append(fc);
    /* global S, MODELS, SDS, SD, openTo, catOf, seatName, modelName, liveModel, sdKeep, close, to, notify, draw, chatSeat, last, TABS, CW */
    models(MODELS, api._ver);
    // shell.js 一載入就用 r40b 的清單挑了預設模型:換成真的清單以後,挑不到的改成那一家的第一個(可能是「—」)
    if (S && MODELS[S.aidef] && !MODELS[S.aidef].some((x) => x[0] === S.modef)) { S.modef = MODELS[S.aidef][0][0]; if (typeof applyDef === 'function') applyDef(); }
    // 對話層自己來問現在開好的是哪幾席(外框只在框建好之後補送 add,框還在載入時會漏)
    window.R40_OPEN = () => S.open.filter((o) => o.st === 'ok').map(chatSeat);
    // r40-stop.js 再啟動成功的席:跟一進來就在跑的席一樣放進左欄(39ac5 12-16)
    // r40-stop.js 每次讀 sessions(開頁、打開停著的窗、按了再啟動)都交過來:AI 頁卡片的「使用中」跟著改,有變才重畫(R15;不另外輪詢)
    // 在跑、左欄還沒有的那一席放進左欄(開頁那一次、之後每次讀 sessions 都走這裡;有放進去回 true)
    //   r45 M3(aeb5c VERIFY-r45-pv3;9ad07):換版後新頁開起來時 aibd 還在一席一席接回,開頁那一下沒在跑的席以前就一直不進左欄、要手動重整
    const liveAdd = (a, x) => {
      if (S.open.some((o) => o.code === x.id)) return false;
      S.open.push({ k: a.u + '-live-' + x.id, n: (SD.nm && SD.nm['a:' + x.id]) || a.n, n0: a.n, pj: api.pjOf(FULL[x.id]), seat: seatName(a, x.id), code: x.id, brand: x.ai, mid: x.m, ctx: 0, model: liveModel(x.ai, x.m), brain: a.b, role: a.r, st: 'ok' });
      return true;
    };
    window.R40_SESS = (L) => {
      const live = liveOf(L); let ch = false; if (window.r40dispatch) window.r40dispatch.sess(L); // 排隊的那一席開始跑了 ⇒ 送它的第一句
      for (const p of api.D.people || []) for (const x of p.s || []) { const on = !x.old && live.has(FULL[x.id]); if (x.on !== on) { x.on = on; ch = true; } if (on && liveAdd(p, x)) ch = true; }
      // aeb5c N4:左欄開著的那幾位,最新那一段結束了(ended_at)寫「已停止」、又在跑了拿掉;sessions 裡沒有它的不動(剛開、還沒讀到)
      // 'ing'(剛按關閉、AIB 還沒回)遇到還在的段不動;結束了寫 'ed' / 'dirty';又在跑了拿掉
      for (const o of S.open) { const k = stopOf(L, FULL[o.code]); if (k !== undefined && (o.stop || '') !== k && (k || o.stop !== 'ing')) { o.stop = k || undefined; ch = true; } }
      if (ch) { draw(); if (typeof sdTick === 'function') sdTick(); }
    };
    // aeb5c N4(9ad07 12-17:新停一席左欄 18 秒沒變、要重整才看到):r40-seat.js 按了「關閉」就叫這支,左欄那一位馬上寫「停止中…」(shell sst S16n)
    //   how = 'ing'(送出中)/ AIB 回的那一段(照 stopKind:'ed' 已停止 / 'dirty' 還沒停乾淨;還在跑 = 'ing' 不動)/ ''(沒關成,照原樣)
    window.R40_STOP = (sid, how) => {
      if (how && typeof how === 'object') { const k = stopKind(how); how = k === '' || k === undefined ? 'ing' : k; }
      const c = code(sid); let ch = false;
      for (const o of S.open) if (o.code === c && o.stop !== (how || undefined)) { o.stop = how || undefined; ch = true; }
      if (ch) { draw(); if (typeof sdTick === 'function') sdTick(); }
    };
    window.R40_LIVE = (sid, uid, brand, model) => {
      const c = code(sid); if (!c) return; FULL[c] = sid;
      const was = S.open.find((o) => o.code === c && o.st !== 'bad');
      if (was) { if (was.stop) { was.stop = undefined; draw(); } return; } // 剛停的那位再啟動:左欄拿掉「已停止」(aeb5c N4)
      const bad = S.open.find((o) => o.code === c && o.st === 'bad' && o.re && o.re.seat === c); if (bad) { bad.st = 'ok'; bad.err = ''; draw(); return; } // 沒開成的那一列從別處啟動了:同一列變好,不多一列
      const a = api.D.people.find((p) => p.u === String(uid)) || { u: String(uid || c), n: c, b: '', r: '' };
      for (const x of a.s || []) if (x.id === c) x.on = true; // AI 頁那位的卡跟著寫在跑
      S.open.push({ k: a.u + '-live-' + c, n: (SD.nm && SD.nm['a:' + c]) || a.n, n0: a.n, pj: api.pjOf(sid), seat: seatName(a, c), code: c, brand, mid: model, ctx: 0, model: liveModel(brand, model), brain: a.b, role: a.r, st: 'ok' });
      draw();
    };
    // 已經在 AIB 首頁配對過才會走到這裡:r40b 的模擬指紋登入跳過,直接進主畫面
    if (S && S.v === 'login') { S.v = 'main'; S.msg = ''; last = Date.now(); draw(); }
    // aeb5c VERIFY-r40-0 M1:已經在跑(running / pending)的席算「開了」,第一次進、重新載入都一樣(r40b 原檔開 #talk 就看到開著的席)
    // 分類夾:讀寫都走 AIB(DESIGN-分類夾正式版 r2);AIB 沒有 folder_put 就只有「全部」
    // 左下「AI 登入」:shell.js 不改,把面板內容換成讀 acct_list 的那份;舊 aibd(沒有 acct_list)照原本那段
    //   r40-acct.js 跟 shell.js 一起非同步載入,誰先到不一定:還沒到就讓它載完自己叫
    const acctHook = () => { if (!window.r40acct || typeof LBP !== 'object' || !LBP.ai || LBP.ai.__r40) return; const orig = LBP.ai.body; LBP.ai.body = () => { const h = window.r40acct.body(); return h == null ? orig() : h; }; LBP.ai.__r40 = 1; window.r40acct.init({ act, get, ver: () => api._ver }); };
    if (window.r40acct) acctHook(); else window.__r40acctHook = acctHook;
    // 左下「外掛」:同上，換成讀 plugin_list 的那份(r40-plug.js);舊 aibd 照原本那段
    const plugHook = () => { if (!window.r40plug || typeof LBP !== 'object' || !LBP.plug || LBP.plug.__r40) return; const orig = LBP.plug.body; LBP.plug.body = () => { const h = window.r40plug.body(); return h == null ? orig() : h; }; LBP.plug.__r40 = 1; window.r40plug.init({ act }); };
    if (window.r40plug) plugHook(); else window.__r40plugHook = plugHook;
    // 左下「SKILL」:同上,把面板內容換成讀 skill_list 的那份;舊 aibd(沒有 skill_list)照原本那段
    const skillHook = () => { if (!window.r40skill || typeof LBP !== 'object' || !LBP.skill || LBP.skill.__r40) return; const orig = LBP.skill.body; LBP.skill.body = () => { const h = window.r40skill.body(); return h == null ? orig() : h; }; LBP.skill.__r40 = 1; window.r40skill.init({ act, ver: () => api._ver }); };
    if (window.r40skill) skillHook(); else window.__r40skillHook = skillHook;
    // 左下「主機」:同上;LBP.host 整頁打開也用這一份
    const hostHook = () => { if (!window.r40host || typeof LBP !== 'object' || !LBP.host || LBP.host.__r40) return; const orig = LBP.host.body; LBP.host.body = () => { const h = window.r40host.body(); return h == null ? orig() : h; }; LBP.host.__r40 = 1; window.r40host.init({ act, get, ver: () => api._ver }); if (typeof lbFull === 'function' && !lbFull.__r40) { const of = lbFull; lbFull = function (k) { const r = of.apply(this, arguments); if (k === 'host') window.r40host.full(); return r; }; lbFull.__r40 = 1; } }; // 主機整頁:下面放 Ez2 主機那一盒(r40/ez2.html)
    if (window.r40host) hostHook(); else window.__r40hostHook = hostHook;
    // 左上 AIB 的新版 / 升級窗:shell.js 的 upDlg 換成 r40-upd.js 的真流程;VN 是 shell 讀的同一個物件
    const updHook = () => { if (!window.r40upd || typeof upDlg !== 'function' || upDlg.__r40) return; upDlg = window.r40upd.dlg; upDlg.__r40 = 1; window.r40upd.init({ act, ver: () => api._ver, VN: api.VN }); };
    if (window.r40upd) updHook(); else window.__r40updHook = updHook;
    // 左下「GitHub」:同「主機」;舊 aibd(version 沒有 repos)照原本那段
    const ghHook = () => { if (!window.r40gh || typeof LBP !== 'object' || !LBP.gh || LBP.gh.__r40) return; const orig = LBP.gh.body; LBP.gh.body = () => { const h = window.r40gh.body(); return h == null ? orig() : h; }; LBP.gh.__r40 = 1; window.r40gh.init({ act, get, ver: () => api._ver }); };
    if (window.r40gh) ghHook(); else window.__r40ghHook = ghHook;
    const lookHook = () => { if (!window.r40look || typeof LBP !== 'object' || !LBP.theme || LBP.theme.__r40) return; LBP.theme.body = window.r40look.body; LBP.theme.__r40 = 1; };
    if (window.r40look) lookHook(); else window.__r40lookHook = lookHook;
    // 席位「數據與設定」底下的 Token 消耗(Andy 12-17「最底下沒有帶出他的算力動畫曲線，我要很豐富的超炫動畫、但要能節能」):
    //   shell.js 的 tokBox 吃 TK.h[五碼] = [[小時序號, 新輸入, 輸出, 重讀, 回覆次數], …];這裡在窗「剛打開」時讀一次 aibd 的每小時用量,
    //   讀到再重畫那個窗。不輪詢(R2 / R13):窗開著不再讀,關了再開才讀。aibd 沒有這支(capabilities.seat_usage_hourly)⇒ TK.why 給「—」(R40_TODO tk.hourly)
    const TKS = {}; // 五碼 → 'load' | 'ok' | 錯誤碼
    api.TK.why = (c) => { const st = TKS[c]; if (!tkCan()) return DASH + ' ' + tr('這版 AIB 還沒有每小時用量'); if (st === 'load' || st === undefined) return tr('讀取中…'); if (st === 'ok') return ''; return tr('讀不到用量') + '(' + st + ')'; };
    const tkCan = () => !!(api._ver && api._ver.capabilities && api._ver.capabilities.seat_usage_hourly);
    const tkRows = (j) => (Array.isArray(j && j.hours) ? j.hours : []).filter((x) => x && Number.isInteger(x.h) && x.h > 0).map((x) => [x.h, Math.max(0, Number(x.input) || 0) + Math.max(0, Number(x.cache_write) || 0), Math.max(0, Number(x.output) || 0), Math.max(0, Number(x.cache_read) || 0), Math.max(0, Number(x.turns) || 0)]).sort((a, b) => a[0] - b[0]);
    async function tkLoad(c) {
      const id = FULL[c]; if (!id || !tkCan()) return;
      TKS[c] = 'load';
      try { const L = tkRows(await get('/api/v1/seats/' + encodeURIComponent(id) + '/usage?by=hour')); if (L.length) api.TK.h[c] = L; else delete api.TK.h[c]; TKS[c] = 'ok'; }
      catch (e) { TKS[c] = String((e && e.status) || 'net'); }
      if (typeof S === 'object' && S.sp === c && document.querySelector('.box.sp') && typeof panel === 'function') panel();
    }
    //   動畫(r40-extra.css .tkc.go):曲線第一次出現在這個窗時跑一次(畫線、面積升起、尖峰光環、沿線流光幾輪就停);窗因別的事重畫不再跑
    const TKA = {}; // 五碼 → 這次開窗已經跑過動畫
    const spHook = () => { if (typeof panel !== 'function' || panel.__r40) return; const orig = panel; panel = function () { const opening = !document.querySelector('.box.sp'); const r = orig.apply(this, arguments); const c = typeof S === 'object' ? S.sp : ''; if (!c) return r; if (opening) TKA[c] = false; const k = document.querySelector('.box.sp .tkc'); if (k && !TKA[c]) { k.classList.add('go'); TKA[c] = true; } if (opening && TKS[c] !== 'load') tkLoad(c); return r; }; panel.__r40 = 1; };
    spHook();
    // 席位面板的「權限」:shell.js 的 perm() 換成 r40-perm.js(PI / RISK 是 shell 的表,照它畫)
    const permHook = () => { if (!window.r40perm || typeof perm !== 'function' || perm.__r40) return; window.__r40PI = PI; window.__r40RISK = RISK; perm = window.r40perm.open; perm.__r40 = 1; window.r40perm.init({ act, get, ver: () => api._ver }); };
    if (window.r40perm) permHook(); else window.__r40permHook = permHook;
    // 事件串流(只讀):consent.pending / consent.done 來了才再讀,不定時讀(R2 / R13)
    const sse = (u, signal) => {
      const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
      return fetch(u, { headers: tabH({ Accept: 'text/event-stream', Authorization: 'Bearer ' + tok() }), cache: 'no-store', credentials: 'omit', signal });
    };
    window.r40sse = sse; // 「排程」分頁也聽事件(r40-sched.js)
    const csHook = () => { if (!window.r40consent) return; window.r40consent.init({ get, sse }); };
    if (window.r40consent) csHook(); else window.__r40consentHook = csHook;
    const needHook = () => { if (!window.r40need || window.r40need.__r40) return; window.r40need.__r40 = 1; window.r40need.init({ get }); };
    if (window.r40need) needHook(); else window.__r40needHook = needHook;
    const setHook = () => { if (!window.r40set || window.r40set.__r40) return; window.r40set.__r40 = 1; window.r40set.init({ act, get, ver: () => api._ver }); window.r40set.repaint(); };
    if (window.r40set) setHook(); else window.__r40setHook = setHook;
    const dpHook = () => { if (window.r40dispatch) window.r40dispatch.init({ act, get, ver: () => api._ver, refresh: api.verRefresh }); };
    if (window.r40dispatch) dpHook(); else window.__r40dispatchHook = dpHook;
    const tpHook = () => { if (window.r40tpl) window.r40tpl.init({ act, ver: () => api._ver }); };
    if (window.r40tpl) tpHook(); else window.__r40tplHook = tpHook;
    const reportHook = () => window.r40report.init({ act, ver: () => api._ver });
    if (window.r40report) reportHook(); else window.__r40reportHook = reportHook;
    const talkHook = () => { if (!window.r40talk || window.r40talk.__r40) return; window.r40talk.__r40 = 1; window.r40talk.init({ act, get, ver: () => api._ver }); };
    if (window.r40talk) talkHook(); else window.__r40talkHook = talkHook;
    if (window.r40fold) window.r40fold.init({ act, get D() { return api.D; }, _ver: api._ver }).catch((e) => console.error('r40 分類夾', e && e.code) /* R22:鍵在 主控台(給開發看) */);
    let live = 0;
    for (const a of api.D.people) for (const x of a.s) if (x.on && liveAdd(a, x)) live++;
    // 9ad07 12-15(Andy:「⌘R 快,但不會回到預覽的多 AI,會被帶回專案」):重整前記下頂列分頁、開著的對話,左欄(SD.at / SD.tab)
    //   跟著寫進 aib.r40.sd;重整後頂列照記下的,對話等框裡那一席的鈕出來再換過去(框回 {room} 就停,最多 30 秒)
    addEventListener('pagehide', () => { try { const o = S.open.find((x) => x.k === S.room); sessionStorage.setItem(R40_BACK, JSON.stringify({ tab: S.tab, room: o ? o.code : '' })); sdKeep(); } catch (e) {} });
    let back = null; try { back = JSON.parse(sessionStorage.getItem(R40_BACK) || 'null'); } catch (e) {}
    if (back && TABS.some((x) => x[0] === back.tab)) S.tab = back.tab;
    if (live || back) draw();
    if (back && back.room) {
      let n = 0; const want = back.room;
      const t = setInterval(() => {
        const o = S.open.find((x) => x.k === S.room);
        if ((o && o.code === want) || ++n > 50) return clearInterval(t);
        // r45 M3:那一席還在接回、還沒進左欄 ⇒ 這一輪先不送,等 liveAdd 放進來(最多 50 次 × 600ms = 30 秒)
        if (!S.open.some((x) => x.code === want && x.st === 'ok')) return;
        if (CW && CW.f && CW.f.contentWindow) CW.f.contentWindow.postMessage({ at: want }, location.origin);
      }, 600);
    }
    // aeb5c N4(9ad07 12-17:別處停的席,左欄「停著的 AI」與那一位的字 18 秒沒變、要重整):對話框收到 session.* 開始 / 結束的事件就叫外框讀一次
    //   r40stop.load(sessions → 停著的卡、R40_SESS 寫「已停止」);一陣子來好幾筆只多讀一次(讀著的時候又來 ⇒ 讀完再讀一次)
    let sessQ = 0;
    const sessRead = () => { if (!window.r40stop || sessQ++) return; Promise.resolve(window.r40stop.load()).finally(() => { const again = sessQ > 1; sessQ = 0; if (again) sessRead(); }); };
    // r45(aeb5c VERIFY-r45-pv5 M;9ad07):換版後開頁那一下一席都還沒接回 ⇒ 「還沒有開 AI」那頁沒有對話框、沒有事件串流,沒人叫 sessRead,席都回來了這一頁也不知道
    //   ⇒ 開頁後兩分鐘內,左欄還是空的就每 3 秒讀一次 sessions;有席進來(R40_SESS → liveAdd → draw)或滿 40 次就停
    let emptyN = 0; const emptyT = setInterval(() => { if (S.open.length || ++emptyN > 40) return clearInterval(emptyT); sessRead(); }, 3000);
    // 曲線那幾格第一次有點(例:CPU 第一次問是 null、下一次才有):對話框請外框送一次 {res},chat-gauge13 整張重畫才會幫那格開曲線(9ad07 12-15 CPU)
    addEventListener('message', (e) => {
      if (e.origin !== location.origin) return;
      if (e.data && e.data.r40sess && CW && CW.f && e.source === CW.f.contentWindow) sessRead(); // aeb5c N4:對話框的事件串流說有一席開始 / 結束了
      if (e.data && e.data.r40resfill && CW && CW.f && e.source === CW.f.contentWindow) { const r = document.getElementById('res'); CW.f.contentWindow.postMessage({ res: (r && r.value) || 'real' }, location.origin); }
    });
    // 「全部打開」= 真的 seat_open;舊席直接接上。照 r40b openAll 的寫法,只把「500ms 後假裝開好」換成等 aibd 回來
    // eslint-disable-next-line no-global-assign
    // 開席失敗的白話(9ad07 12-15 急件 b);沒列到的照 aibd 的代碼寫
    // aeb5c VERIFY-r5 r2 Low:延續配對擋下的,沒重新配對前按重試一樣被擋 ⇒ 先說重新配對
    const CARRY_RE = /^(pair_carried|carried_pair_[a-z_]+|reconfirm_failed)$/;
    const OPEN_WHY = { project_unknown: '這個專案已經不在了', project_uid: '專案的代號不對', persona_missing: '這台找不到這個人格', provider_unavailable: '這一家 AI 現在開不了', too_many_sessions: '同時開著的 AI 太多了', account_book_unread: '讀不到帳號紀錄,這次沒開席', pair_carried: 'aibd 剛換過版,這一頁要重新配對才能開 AI', carried_pair_read_and_safe_only: 'aibd 剛換過版,這一頁要重新配對才能開 AI', finger_cancel: '你按了取消,沒有開', reconfirm_failed: 'aibd 剛換過版,重新確認沒有成功' }; // R22:值是 tr 的鍵
    // 幾點:今天只寫時間,別天加日期(aibd 給秒)
    const whenAt = (sec) => { const d = new Date(Number(sec) * 1000), z = (n) => String(n).padStart(2, '0'), t = z(d.getHours()) + ':' + z(d.getMinutes()); return d.toDateString() === new Date(Date.now()).toDateString() ? t : (d.getMonth() + 1) + '/' + d.getDate() + ' ' + t; };
    // 沒開成的那一位:按一下就用同一組設定重開(9ad07 12-15 急件 b)
    document.addEventListener('click', (e) => {
      const b = e.target && e.target.closest && e.target.closest('[data-room]'); if (!b) return;
      const i = S.open.findIndex((x) => x.k === b.dataset.room && x.st === 'bad'); if (i < 0 || !S.open[i].re) return;
      e.preventDefault(); e.stopImmediatePropagation();
      if (S.open[i].job && window.r40dispatch) return window.r40dispatch.cards(); // 派工單開的:先看原因和你寫的字,再選要怎樣
      const o0 = S.open[i]; S.open.splice(i, 1); openAll([o0.re], o0); // 權限照當時那一種;斷線的帶同一把 idem_key
    }, true);
    // r47(b58db 12-19,DESIGN-r47-open-202 r2):完全權限要本人在驗證窗按過才開得起來。aibd 先回 202 + 單號 ⇒ 走 r40owner(畫確認窗、問單、帶單重送);
    //   aibd 同時只准一個窗 ⇒ 一位一位問;沒同意或被限次 ⇒ 同一批後面的完全權限席不再問
    const FIN = ['finger_cancel', 'finger_denied', 'finger_expired', 'finger_timeout'], TOUCH = /^pair_touch_(busy|cooling|limited)$/;
    const ownW = (k) => (window.r40owner ? window.r40owner.tr(window.r40owner._SAY[k] || k) : k);
    const finSay = (c) => ownW(c) + (c === 'finger_cancel' ? tr('。這台的驗證窗還開著的話,也請按取消') : '');
    // 沒開成的白話;不是這裡管的回 ''(照 OPEN_WHY / aibd 的代碼)
    function askWhy(e) {
      const c = e && e.code, b = (e && e.body) || {}, at = Number(b.retry_at) > 0 ? new Date(Number(b.retry_at) * 1000) : null;
      const t = at ? String(at.getHours()).padStart(2, '0') + ':' + String(at.getMinutes()).padStart(2, '0') : '';
      const when = (w) => w + (t ? tr(',{t} 後再試', { t }) : tr(',晚點再試'));
      if (c === 'halted') return tr('前一位沒有確認,這位還沒問');
      if (c === 'pair_touch_busy') return tr('系統的驗證窗還開著,先在那裡按取消,或等 2 分鐘');
      if (c === 'pair_touch_cooling') return when(tr('剛剛才拒絕過'));
      if (c === 'pair_touch_limited') return b.limit === 'uncounted' ? when(tr('剛才確認太多次')) : !t && b.remaining === 0 ? tr('有一個驗證窗還開著') : when(tr('確認的次數用完了(10 分鐘最多 3 次、一小時最多 6 次)'));
      if (c === 'owner_check_unavailable') return ownW('owner_check_unavailable');
      if (c === 'preview_no_dgrs') return tr('預覽裡不能開完全權限');
      if (c === 'provider_mode_unsupported') return tr('這一家 AI 不能用完全權限');
      if (c === 'idempotency_conflict') return tr('上一次還在開。先看左欄有沒有多這一位;沒有的話,再從 AI 頁重新開');
      if (c === 'no_seat') return tr('AIB 沒有回報開好的席位');
      const x = (typeof AIS === 'object' && AIS && AIS[b.provider]) || b.provider || tr('這一家');
      if (c === 'not_logged_in') return tr('還沒登入 {x},這次沒有開。先到左下「AI 登入」登入', { x });
      if (c === 'accounts_all_limited') return Number(b.until) > 0 ? tr('{x} 的帳號額度都用完,{t} 恢復', { x, t: whenAt(b.until) }) : tr('{x} 的帳號額度都用完', { x });
      if (c === 'account_disabled') return tr('{x} 的帳號都停用了,這次沒有開。到左下「AI 登入」打開一個', { x });
      if (c === 'dgrs_needs_switch') return tr('這台電腦還沒允許從頁面開這種權限,這次沒有開');
      if (e && e.lost) return tr('不確定有沒有開成,再按一次會接著查(可能要再按一次指紋)');
      return '';
    }
    openAll = function (L, was) {
      const md = (was && was.md) || S.mode || 'safe'; // 按下那一刻的權限:排隊、重試都用這個,之後改設定不影響
      // 派工單(r40-dispatch.js):每一位自己的權限、要做的事;重試的跟著那一列(was.job)。不是派工單開的 = null,照舊
      const dp = window.r40dispatch ? window.r40dispatch.take() : null, mdOf = (a) => (dp && dp.md(a)) || md, jobOf = (a) => (was && was.job) || (dp && dp.job(a)) || null;
      // 開過的席位選了別的模型(r40-model.js swap):以前按了不送也不說。已經在左欄的直接換、不多一列;停著的用新的模型開
      const swOf = (a) => (window.r40model && typeof window.r40model.swap === 'function' ? window.r40model.swap(a) : null);
      const setOf = (a, w) => () => window.r40model.put1(FULL[a.seat], a.brand, w, a.n);
      const swaps = L.filter((a) => a.seat !== 'new' && S.open.some((o) => o.code === a.seat && o.st !== 'bad')).map((a) => [a, swOf(a)]).filter((x) => x[1]);
      // 已經開著的舊席(含上面那段把在跑的席放進來的)不再放第二次,只換到對話
      L = L.filter((a) => a.seat === 'new' || !S.open.some((o) => o.code === a.seat && o.st !== 'bad'));
      const jobs = L.map((a, i) => {
        const k = a.u + '-' + S.open.length + '-' + i;
        if (!SDS || S.open.length && L.length === 1) { openTo('p:'); if (a.pj) openTo('p:' + a.pj); }
        const tmp = a.seat === 'new' ? 'n' + Math.random().toString(16).slice(2, 6) : a.seat;
        if (a.seat === 'new' && catOf(SD.in['h:' + a.u] || '')) SD.in['a:' + tmp] = SD.in['h:' + a.u];
        S.open.push({ k, n: SD.nm['a:' + tmp] || a.n, n0: a.n, pj: (a.seat !== 'new' && typeof api.pjOf === 'function' ? api.pjOf(FULL[a.seat]) : a.pj) || '', seat: seatName(a), code: tmp, brand: a.brand, mid: a.model, ctx: 0, model: liveModel(a.brand, a.model), brain: a.brain, role: a.role, st: 'wait', re: a, md: mdOf(a), job: jobOf(a), body: (was && was.lost && was.job && was.body) || null, ik: (was && was.lost && was.ik) || '', lost: !!(was && was.lost) }); // lost:帶單時斷過線,到拿到席位之前一直用同一把 idem_key(換了可能多開一位)
        return { k, a, tmp };
      });
      if (!(dp && dp.quiet)) { S.room = ''; S.as.clear(); sdKeep(); close(); to('talk'); } // quiet:斷線後自己再查一次,不動你現在看的畫面
      const me = S;
      // 停著的舊席一位一位再啟動(39ac5 12-16 專案頁實走:一次勾三位停著的,r40stop 同時只做一位,後兩位回「另一位正在再啟動」):排成一串，前一位有結果才送下一位
      let rsq = Promise.resolve();
      //   下一位不等前一位「開起來沒」(r40stop 送出後還要等 2+3+5 秒看結果),只等它送出去(go 的 sent;aeb5c L3:一起開啟後後面幾位晚好幾秒才「啟動中」)
      const rsGo = (id) => { let p; rsq = new Promise((sent) => { p = rsq.catch(() => {}).then(() => window.r40stop.go(id, sent)); p.then(sent, sent); }); return p; };
      let halt = null; // 這一批停在哪個原因
      const haltBy = (e) => { if (FIN.includes(e && e.code)) halt = { code: 'halted' }; else if (TOUCH.test((e && e.code) || '')) halt = { code: e.code, body: e.body }; };
      const gate = () => { if (S !== me) throw Object.assign(new Error('left'), { code: 'left' }); if (halt) throw Object.assign(new Error(halt.code), halt); };
      const askGo = (fn) => { const p = rsq.catch(() => {}).then(() => { gate(); return fn(); }); rsq = p.catch(haltBy); return p; };
      // 停著的完全權限席:跟 rsGo 一樣排隊,輪到時先看這一批有沒有停
      const rsAsk = (id) => { let p; rsq = new Promise((sent) => { p = rsq.catch(() => {}).then(() => { gate(); return window.r40stop.go(id, sent); }); p.then(sent, sent); }); return p; };
      //   r40stop 回的是一句話,換回原因(它自己的字照留)
      const stopErr = (v) => { const say = (v && v.say) || '', T = /pair_touch_(busy|cooling|limited)/.exec(say), c = FIN.find((x) => window.r40owner && window.r40owner.said({ code: x }) === say) || (T && T[0]) || (v && v.code && (FIN.includes(v.code) || TOUCH.test(v.code)) ? v.code : '') || say || tr('沒有再啟動'), e = Object.assign(new Error('restart'), { code: c }); haltBy(e); return e; };
      // 從專案開(AI 綁了專案 a.pj):新開的席帶 project_uid,開好後那一席就算做過這個專案(18992 062f19bbe;卡 proj:…、開發流程 = id)。舊 aibd 不帶
      const puOf = (pj) => (pj && api._ap ? (S.P.find((p) => p.id === pj) || {}).uid || '' : '');
      // 9ad07:不能因為 project_uid 開不成。400 project_uid(形狀錯)/ project_unknown(專案不在了)/ body(舊 aibd 不認這一欄)⇒ 拿掉再送一次，只是這一席不記在專案下
      const openAct = (b) => act(b).catch((e) => { if (b.project_uid && e && e.status === 400 && ['project_uid', 'project_unknown', 'body'].includes(e.code)) { const c = Object.assign({}, b); delete c.project_uid; return act(c).then((r) => Object.assign({ no_pj: true }, r)); } throw e; });
      // 完全權限的新席:帶的內容不拿掉專案再送一次(那樣會再叫一次窗);斷線時不知道有沒有開成,記下 idem_key 給重試用
      const openAsk = (k, a, b) => askGo(() => window.r40owner.act('seat_open', b, b.mode === 'dgrs' ? tr('用完全權限開 {n}', { n: a.n }) : tr('用沙盒開發開 {n}', { n: a.n }), [[tr('權限範本'), ((S.open.find((x) => x.k === k) || {}).job || {}).tn || ''], [tr('在哪裡做'), b.repo || ''], [tr('AI 品牌'), AIS[a.brand] || a.brand], [tr('AI 模型'), a.model ? modelName(a.brand, a.model) : ''], [tr('角色'), a.role ? (typeof ROLES === 'object' && ROLES[a.role]) || a.role : ''], [tr('專案'), a.pj ? (S.P.find((p) => p.id === a.pj) || {}).n || a.pj : '']].filter((x) => x[1]))
        .catch((e) => { if (e && (!e.code || /^HTTP 5/.test(e.code) || (e.status >= 500 && e.code === 'internal'))) { e.lost = true; const o = S.open.find((x) => x.k === k); if (o) { o.ik = b.idem_key; o.lost = true; } } throw e; }));
      const whyT = (s) => { const t = tr(s); return t !== s ? t : window.r40i18n && typeof window.r40i18n.t === 'function' ? window.r40i18n.t(s) : s; }; // r40-stop 的整句:這裡的表沒有就查 r40-i18n
      // 換模型:一位一位送(要指紋的一次只能開一個窗)。它正在做事 ⇒ 沒有換、沒有停它,勾選和選的模型都留著,做完再按一次就好
      for (const [a, w] of swaps) {
        const o0 = S.open.find((o) => o.code === a.seat), n = (o0 && o0.n) || a.n, k = o0 ? o0.k : '';
        askGo(setOf(a, w)).then((r) => { if (S !== me) return; notify(tr('{n} 換模型', { n }), r.say, k); if (dp && dp.swapped) dp.swapped(a); draw(); },
          (e) => { if (S !== me) return; const why = (e && e.say) || askWhy(e) || String((e && e.code) || e); notify(tr('{n} 的模型沒有換', { n }), why, k, true); if (!(dp && dp.unswapped && dp.unswapped(a, e, why)) && e && e.busy) S.as.add(a.u); draw(); }); // 有第一句的:不送,字留著回派工單
      }
      // 停著的舊席先排,完全權限的新席在後面
      const isStop = ({ a }) => a.seat !== 'new' && Array.isArray(a.s) && a.s.some((x) => x.id === a.seat && !x.on && !x.old);
      jobs.map((j, i) => [j, i]).sort((x, y) => isStop(y[0]) - isStop(x[0]) || x[1] - y[1]).forEach(([{ k, a, tmp }, i]) => {
        // 選的是停著的舊席(含 stop_unconfirmed、ended_at 有值的):不能直接當開好了,走再啟動(r40-stop go,同一條本人驗證),照它真的結果寫
        const sx = a.seat !== 'new' && Array.isArray(a.s) ? a.s.find((x) => x.id === a.seat) : null;
        const stopped = !!(sx && !sx.on && !sx.old && FULL[a.seat] && window.r40stop && typeof window.r40stop.go === 'function');
        const w = swOf(a), set = w ? setOf(a, w) : undefined; // 選了別的模型
        const row1 = S.open.find((x) => x.k === k), md = row1.md, jb = row1.job;
        const body0 = () => Object.assign({}, row1.body || (row1.body = Object.assign({ provider: a.brand, mode: md, persona_uid: a.u, idem_key: ik }, puOf(a.pj) ? { project_uid: puOf(a.pj) } : {}, a.model ? { model: a.model } : {}, a.brain ? { brain: a.brain } : {}, a.role ? { role: a.role } : {}, jb && a.seat === 'new' ? jb.add : {}))); // 斷線後再問:跟上次送的一字不差
        // §6.14 bot 席(r40-bot.js):只開一般權限、不帶模型;第二大腦照帶,選了「可寫回」(值尾 #w)就加 brain_write
        const bot = !!(window.r40bot && window.r40bot.isBot(a.brand));
        const body = () => { const b = body0(); if (bot) { b.mode = 'safe'; delete b.model; if (b.brain) { b.brain_write = /#w$/.test(b.brain); b.brain = b.brain.replace(/#w$/, ''); } } return b; };
        const newAsk = a.seat === 'new' && md === 'dgrs' && window.r40owner, ik = S.open.find((x) => x.k === k).ik || 'r40-' + a.u + '-' + Date.now().toString(36) + i;
        const came = (v) => { if (v.busy) S.as.add(a.u); return v.model ? { seat_id: FULL[a.seat], model: v.say, modelBad: v.model === 'bad' } : { seat_id: FULL[a.seat], wait: v.kind === 'up' ? '' : v.say }; };
        const start = () => { // 停著的完全權限席走 rsAsk,別的照舊
          if (stopped && set && window.r40stop.withModel) window.r40stop.withModel(FULL[a.seat], set);
          if (stopped && sx.mode === 'dgrs') return rsAsk(FULL[a.seat]).then((v) => { if (!v || v.kind === 'fail') throw stopErr(v); return came(v); });
          const open = stopped ? rsGo(FULL[a.seat]).then((v) => { if (!v || v.kind === 'fail') throw stopErr(v); return came(v); })
            : a.seat !== 'new' && FULL[a.seat] && set ? askGo(set).then((r) => ({ seat_id: FULL[a.seat], model: r.say }), (e) => { if (e && e.busy) S.as.add(a.u); return { seat_id: FULL[a.seat], model: (e && e.say) || askWhy(e) || String((e && e.code) || e), modelBad: true }; }) // 它在跑:換不成也還是在跑,不寫沒開成
            : a.seat !== 'new' && FULL[a.seat] ? Promise.resolve({ seat_id: FULL[a.seat] })
            : jb && (jb.add.repo || jb.add.tpl_uid) && window.r40owner ? openAsk(k, a, body()) // 選了倉庫、自己的範本:要不要本人驗證由 aibd 說
            : newAsk ? openAsk(k, a, body()) : openAct(Object.assign({ type: 'seat_open' }, body())).catch((e) => { if (jb && e && (!e.status || e.status >= 500)) { e.lost = true; row1.lost = true; row1.ik = ik; } throw e; }); // 派工的那幾位:斷線 = 不知道有沒有開成,之後都用同一把 idem_key、同一份內容問
          return open;
        };
        start().then((r) => {
          if (!(r && (r.seat_id || (r.seat && r.seat.seat_id)))) throw Object.assign(new Error('no_seat'), { code: 'no_seat' }); // 沒有席位就不准寫「開好了」
          if (api.told) api.told(a.u, a.brand, r);
          return r;
        }).then((r) => {
          if (S !== me) return;
          const o = S.open.find((x) => x.k === k); if (!o) return;
          const id = r.seat_id || (r.seat && r.seat.seat_id), c = code(id);
          if (id) FULL[c] = id;
          if (id && a.seat === 'new' && puOf(a.pj) && !r.no_pj && api.pjNew) api.pjNew(id, a.pj); // 剛開的這一席在哪個專案:重新讀之前 pjOf 還不知道
          if (c && c !== tmp) { if (SD.in['a:' + tmp]) { SD.in['a:' + c] = SD.in['a:' + tmp]; delete SD.in['a:' + tmp]; sdKeep(); } o.code = c; }
          // aibd 建好了席位、程式卻沒有開起來(201 帶 session_error):不寫「開好了」。按一下重試 = 把這一席再啟動,不是再開一席
          const se = a.seat === 'new' && r.session_error && typeof r.session_error === 'object' ? r.session_error : null;
          if (se) {
            const s1 = { id: c, m: a.model || '', at: fmt(new Date().toISOString()), mode: md, ai: a.brand || '', on: false, old: false };
            if (Array.isArray(a.s) && !a.s.some((x) => x.id === c)) a.s.unshift(s1);
            o.re = Object.assign({}, a, { seat: c, s: [s1] }); o.st = 'bad'; o.lost = false;
            const T = window.r40stop && window.r40stop._t;
            o.err = r.accounts_all_disabled ? askWhy({ code: 'account_disabled', body: { provider: a.brand } }) : r.accounts_all_limited_until ? askWhy({ code: 'accounts_all_limited', body: { provider: a.brand, until: r.accounts_all_limited_until } }) : T && typeof T.refusedSay === 'function' ? whyT(T.refusedSay(se.why || se.code)) : tr('開不起來:{w}', { w: se.why || se.code || '' });
            if (a.pj && Array.isArray(a.h) && puOf(a.pj) && !r.no_pj) { o.re.h = a.h = [[a.pj, s1.at, c]].concat(a.h); S.pjKey = null; }
            notify(tr('{n} 的席位建好了,但 AI 沒有開起來', { n: o.n }), tr('{w}。在左邊那一位上按一下就重試', { w: o.err }), k, true); if (o.job) window.r40dispatch.stuck(o); return draw();
          }
          o.st = 'ok'; o.lost = false;
          // 從專案開的:記進這位的專案歷史(a.h)與席表(a.s)。人格清單只在載頁時讀一次,不記的話不重新整理、再選同一個專案帶不回剛開的這一席(aeb5c 12-17 L1)
          if (c && a.pj && Array.isArray(a.h)) {
            const at = fmt(new Date().toISOString());
            if (!a.seat || a.seat === 'new' || o.pj === a.pj) // 開過的席位照它真的在的專案;這次勾的別的專案不算它做過
              a.h = [[a.pj, at, c]].concat(a.h.filter((h) => !(h[0] === a.pj && h[2] === c)));
            if (Array.isArray(a.s)) { const s0 = a.s.find((x) => x.id === c); if (s0) Object.assign(s0, { on: true, old: false, at }); else a.s.unshift({ id: c, m: a.model || '', at, mode: S.mode || 'safe', ai: a.brand || '', on: true, old: false }); }
            if (a.seat === 'new') { const s0 = a.s && a.s.find((x) => x.id === c); if (s0) s0.mode = md; }
            S.pjKey = null; // shell 的 pjAuto 看勾的專案沒變就不重算(取消再勾是在專案頁做的,AI 頁畫的時候還是同一組)⇒ 歷史變了,下次畫 AI 頁要重算
          }
          // 同時開著的滿了:這一席在排隊,還沒開好,不能叫人開始派工
          const q = r.session && r.session.state === 'pending' ? r.session.queue || {} : null;
          const told = o.job ? window.r40dispatch.opened(o, id, r) : false; // 有第一句的:那邊會說「已交給」
          if (told && !r.model) { /* 等第一句送出去再說 */ } else if (r.model) notify(r.modelBad ? tr('{n} 的模型沒有換', { n: o.n }) : tr('{n} 換模型', { n: o.n }), r.model, k, !!r.modelBad);
          else if (q) notify(Number(q.position) > 0 ? tr('{n} 排隊中,第 {p} 位', { n: o.n, p: Number(q.position) }) : tr('{n} 排隊中', { n: o.n }), tr('同時開著的 AI 滿了,前面有一位停下來它就會開始'), k);
          else if (r.wait) notify(tr('{n} 已送出再啟動', { n: o.n }), r.wait, k); else notify(tr('{n} 開好了', { n: o.n }), tr('可以開始派工'), k);
          if (i === jobs.length - 1 && !S.first) S.first = [Math.round((Date.now() - S.t0) / 1000), S.clicks];
          draw();
        }, (e) => {
          if (stopped && set && window.r40stop.withModel) window.r40stop.withModel(FULL[a.seat]); // 沒輪到就停的:不要留給下一次按「再啟動」
          if (S !== me) return;
          const o = S.open.find((x) => x.k === k); if (!o) return;
          if (o.job && window.r40dispatch.refused(o, e, (FIN.includes(e && e.code) && !o.lost && finSay(e.code)) || askWhy(e) || (OPEN_WHY[e && e.code] ? tr(OPEN_WHY[e.code]) : String((e && (e.code || e.message)) || e)))) { // 沒有開成:回派工單,字留著,左欄不留這一列
            if (S.open.includes(o)) S.open.splice(S.open.indexOf(o), 1); if (S.room === k) S.room = '';
            if (a.seat === 'new') { for (const m of [SD.in, SD.nm]) delete m['a:' + tmp]; sdKeep(); }
            return draw();
          }
          if (FIN.includes(e && e.code) && !o.lost) { // 本人沒同意:沒有這一席,左欄那一列拿掉
            S.open.splice(S.open.indexOf(o), 1); if (S.room === k) S.room = '';
            if (a.seat === 'new') { delete SD.in['a:' + tmp]; delete SD.nm['a:' + tmp]; sdKeep(); }
            notify(tr('{n} 沒有開', { n: o.n }), finSay(e.code), k, true); return draw();
          }
          const why = FIN.includes(e && e.code) ? finSay(e.code) : askWhy(e);
          o.st = 'bad'; o.err = (why && o.lost && !(e && e.lost) && e.code !== 'idempotency_conflict' ? tr('{w}。前一次不確定有沒有開成,先看左欄有沒有多這一位', { w: why }) : why) || String(e.code || e.message || e); notify(o.lost ? tr('不確定 {n} 有沒有開成', { n: o.n }) : tr('{n} 沒有開成', { n: o.n }), e && e.code === 'idempotency_conflict' ? o.err : CARRY_RE.test(o.err) ? tr('{w}。重新配對後,再在左邊那一位上按一下重試', { w: OPEN_WHY[o.err] ? tr(OPEN_WHY[o.err]) : o.err }) : tr('{w}。在左邊那一位上按一下就重試', { w: OPEN_WHY[o.err] ? tr(OPEN_WHY[o.err]) : o.err }), k, true); if (o.job) window.r40dispatch.stuck(o); draw();
        });
      });
    };
    // 「新增專案」:r40b 先在畫面加一列(isNew),這裡送真的 dev_flow_project_create,成功後換成 aibd 給的 id
    document.addEventListener('submit', (e) => {
      if (!e.target || e.target.id !== 'np') return;
      const n = ((document.getElementById('npi') || {}).value || '').trim(); if (!n) return;
      setTimeout(() => {
        const p = S.P.find((x) => x.isNew && x.t === n && /^n\d+$/.test(x.id)); if (!p) return;
        act({ type: 'dev_flow_project_create', name: n, idem_key: 'r40-' + p.id }).then((r) => {
          const id = (r.project && r.project.id) || r.id; if (!id) return;
          const was = p.id; p.id = String(id); p.uid = String(id); p.isNew = false; // uid:沒有它,重新整理前從這個專案開的席位不會記在它底下(puOf)
          if (S.ps.delete(was)) S.ps.add(p.id);
          if (SD.in['p:' + was]) { SD.in['p:' + p.id] = SD.in['p:' + was]; delete SD.in['p:' + was]; sdKeep(); }
          draw();
        }, (err) => { // 沒建成(39ac5 12-16):先畫上去的那一列拿掉，右下說為什麼;外掛關著(plugin_off)說去哪裡打開
          S.P = S.P.filter((x) => x !== p); S.ps.delete(p.id); draw();
          const c = (err && err.code) || '';
          notify(tr('「{n}」沒建成', { n }), c === 'plugin_off' ? tr('新增專案要先到左下「外掛」打開「AI 開發流程」') : err && err.status === 403 ? tr('這個配對不能建專案') : tr('請再試一次'), 'np:' + p.id, true);
        });
      }, 0);
    }, true);
  }
  // 9ad07 12-15(DESIGN C5):沒有配對 ⇒ 直接到產品的配對畫面(同分頁),配好 ws.js r40Go() 帶回這一頁;預覽的開門票 #pv= 一起帶過去
  function toPair() {
    // 防繞圈:10 秒內第二次被送回來(首頁說配好了、這裡卻讀不到)就停在這一頁說明,不再來回跳
    let back = 0; try { back = Number(sessionStorage.getItem('aib.r40.topair') || 0); sessionStorage.setItem('aib.r40.topair', String(Date.now())); } catch (e) { /* 存不了就不擋 */ }
    if (Date.now() - back < 10000) { const m = document.getElementById('app') || document.body; if (m) m.textContent = tr('配對好了但這一頁讀不到資料。請關掉這個分頁,從 AIB 再按一次「打開」。'); return; }
    const h = /^#pv=[A-Za-z0-9_-]{43}$/.test(location.hash || '') ? location.hash : '';
    location.replace('/?to=r40' + h);
  }
  async function boot() {
    if (!tok()) return toPair();
    const [pj, bd, pe, se, br, ve, ss, ap] = await Promise.all([
      get('/api/v1/dev-flow/projects').catch(() => null), // 外掛關著(409 plugin_off)= 沒有專案
      get('/api/v1/dev-flow/board').catch(() => null), // 各專案最後一步的時間(proj.date)
      get('/api/v1/personas'),
      get('/api/v1/seats?all=1'),
      get('/api/v1/brains').catch(() => null),
      get('/api/v1/version').catch(() => null),
      get('/api/v1/sessions').catch(() => null),
      get('/api/v1/projects').catch(() => null), // 全部專案(專案卡 + 開發流程;外掛關著也有)。舊 aibd 404 ⇒ 只列開發流程
    ]);
    api._ver = ve;
    api.VN = { cur: api.verWith(String((ve && ve.version) || '')), at: '', next: '' };
    api._br = br; // 第二大腦下拉空的時候寫原因(brainWhy)
    api._se = se; // 重新整理後開著的席照 aibd 記的專案補回 pj(pjOf)
    fillFull(se);
    const vs = document.getElementById('ver');
    if (vs) vs.value = 'same'; // 有沒有新版:還沒接上(ver.next)
    api._pj = pj;
    api._ap = apList(ap); // 有 /api/v1/projects 的 aibd 才認 seat_open 的 project_uid(舊的 RawOpen deny_unknown_fields,不能送)
    FROW = flowRow(bd);
    await Promise.all([pinLoad(), langLoad()]);
    api.D = { asof: fmt(new Date().toISOString()), projects: allProjects(ap, pj, bd), people: people(pe, se, ss, bd, apEver(ap)), brains: brains(br) };
    if (window.r40consent) window.r40consent.paint(); // 簽核單欄的「誰送的」照 AI 名單寫名字:名單讀到了就換一次
    // r40b 的「身份」:有 AI 或專案就是老用戶，什麼都沒有就是全新用戶
    api.real = api.D.people.some((a) => a.s.length) || api.D.projects.length > 0;
    const d = document.getElementById('data');
    if (d) d.value = api.real ? 'real' : 'new';
    startShell();
  }
  const go = () => boot().catch((e) => { if (e && e.status === 401) { try { sessionStorage.removeItem(KEY); } catch (x) { /* 拿不掉也照樣去配對 */ } return toPair(); } const m = document.getElementById('app'); if (m) m.textContent = tr('讀不到 AIB 的資料,請重新整理。'); console.error(e); });
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', go); else go();
})();
