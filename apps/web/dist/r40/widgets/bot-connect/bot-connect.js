/* BOT 串接(duet-mailbox 這個內建外掛的一格;共用核心計畫第 12 節、第 4 批，Andy 12-20「外掛打開要先能設定共用類的，設定好，下方才是 tab
   各個 tab 就是對應不同品牌的ai」、選「變灰顯示」)。畫在外掛面板那一列底下(slot "card",r40-plug.js 給格子和 ctx)。
   上方共用設定：信箱 repo、GitHub 通行碼、私人同步 repo、安全上限、附件資料夾與保留天數、排程喚醒預設;每項寫「已設好」或還缺什麼。
   下方品牌分頁(Claude Duet、Grok、Dots、Muse):綁定狀態、API 金鑰、「測一下」(五段)。信箱沒設好時，靠信箱的分頁看得到但變灰，上面寫先完成哪一項;別的送法不用信箱，照常能設定。
   只走 ctx:不 fetch、不打 /api、不寫瀏覽器儲存。動作:
     bot_connect_status {} → {store, shared:{ready, first_missing, items[{id,title,ok,required,say}]}, settings:{revision, values, fields}, tabs[{brand,title,soon,bots[]}]}
     plugin_settings_get / plugin_settings_set {id:'duet-mailbox', expected_revision, patch}(只送改了的格)
     bot_key_set {bot, key}(要本人確認：回 202 由外框的確認窗處理);bot_key_forget {bot};bot_check {bot} → {ok, line, steps[{step,title,state,say}]}
   bot_api_set {bot, base_url, model}(第 5 批，Andy 12-20「外掛頁加兩格」):API 類 bot(Grok)的網址與模型;只改模型直接存，網址換了要本人確認(金鑰會送到那裡，回 202 由外框的確認窗處理)。
   bot_codex_set {bot, endpoint, thread_id}(第 8 批 Dots):Codex 桌面版 App Server 的位址(只收這台電腦的 ws://127.0.0.1:埠、localhost、[::1],Mac/Linux 也可 unix:///路徑)與桌面對話編號(UUID);直接存，不送金鑰。
   用量(28):bots[].api 多 {sent_day, per_day}、bots[].codex 多 {sent, replied, waiting}、最外層 synced_at(上次同步，unix 秒);sent_day 或 sent 是 null ＝紀錄讀不到，那時不送。
   金鑰：只在送出那一刻從輸入框讀，送完就清掉;不畫回頁面、不放進狀態、不寫進錯誤字。
   第 9 批(Andy 12-20):bot 席預設的連線方式改成「本機資料夾」:預設用第二大腦外掛設定的資料夾，在裡面的 aib-bots 底下每一席一個資料夾(inbox、outbox),
   aibd 只讀寫這些，不碰第二大腦的其他檔;可以在這裡改成別的資料夾(local_folder,留空＝第二大腦的)。第二大腦沒設資料夾時，這一格變灰、寫先去設第二大腦。
   GitHub 信箱和 Email 改成備用(給連不到這台電腦的雲端 bot)。回應多一段 local = {available, source, path, why, fallbacks[{id,title}]}。
   共用設定多一格「寄件信箱」(備用 Email 送法的寄件地址;信箱 Andy 自己建，這裡只存地址、不存密碼)。
   Muse 分頁(走本機資料夾：@Muse 時 aibd 把信放進這一席的 inbox,Muse 大約每分鐘看一次、從 outbox 回到同一串):座位代號、每小時上限(預設 30)、這一小時已送幾封;
   兩格都走 plugin_settings_set。tabs[].muse = {via, via_title, seat, seat_ok, per_hour, table_per_hour, cap_now, unlimited, sent_last_hour, wired, spec_pending[], paused[]};spec_pending 是還在等 Muse 規格書的項目。
   「長時間不限制」(Andy 12-20):每個 bot 一個開關，預設關;打開後那個 bot 不受每小時上限，直到你手動關掉。存在共用設定 unlimited_bots(逗號分隔的 bot 代號)。
   開著時照樣有：同一封不送兩次、每分鐘上限、卡住提醒、bot 互相回覆的迴圈偵測(偵測到就暫停那一席，bots[].paused / muse.paused 列出，按「繼續」送 bot_resume {seat})。 */
(function () {
  'use strict';
  const C = window.__r40Card; if (!C) return;
  const ID = 'duet-mailbox';
  // 四語(R22):第一欄是中文原字，後面英、日、韓;{0} 是會換的地方。aibd 送來的字(共用設定每項的說明、「測一下」五段)也從這裡找，找不到照原字。
  const W = [
    ['共用設定', 'Shared settings', '共通設定', '공용 설정'],
    ['已設好', 'Set', '設定済み', '설정됨'],
    ['要先完成', 'Do this first', '先に設定してください', '먼저 완료하세요'],
    ['還沒設', 'Not set yet', '未設定', '아직 설정 안 함'],
    ['還沒填', 'Not filled in yet', '未入力', '아직 입력 안 함'],
    ['格式不對', 'Wrong format', '形式が正しくありません', '형식이 맞지 않음'],
    ['上次同步:{0}', 'Last sync: {0}', '前回の同期:{0}', '마지막 동기화: {0}'],
    ['私人同步 repo(帳號/repo 名稱)', 'Private sync repo (account/repo name)', '非公開の同期 repo(アカウント/repo 名)', '비공개 동기화 repo(계정/repo 이름)'],
    ['一封最多幾字(1000–8000)', 'Longest letter, in characters (1000–8000)', '1 通の最大文字数(1000–8000)', '편지 한 통의 최대 글자 수(1000–8000)'],
    ['每席每分鐘最多幾封(1–6)', 'Letters a minute for each seat (1–6)', '1 席あたり毎分の最大通数(1–6)', '좌석마다 1분에 최대 몇 통(1–6)'],
    ['API bot(Grok 等，用多少付多少)24 小時內最多幾封(1–1000)', 'Letters in 24 hours for an API bot such as Grok, paid by use (1–1000)', 'API bot(Grok など、使った分だけ支払い)の 24 時間の最大通数(1–1000)', 'API bot(Grok 등, 쓴 만큼 결제)의 24시간 최대 통수(1–1000)'],
    ['附件保留幾天(1–30)', 'Days attachments are kept (1–30)', '添付を残す日数(1–30)', '첨부 보관 일수(1–30)'],
    ['排程喚醒預設(例如 09:00,14:00)', 'Default wake times (for example 09:00,14:00)', '起こす時刻の既定(例 09:00,14:00)', '기본 깨우기 시각(예: 09:00,14:00)'],
    ['本機資料夾(留空＝用第二大腦外掛設定的資料夾)', 'Local folder (empty = the folder set in the Second brain plugin)', 'ローカルフォルダ(空欄＝セカンドブレインのプラグインで設定したフォルダ)', '로컬 폴더(비워 두면 세컨드 브레인 플러그인에서 정한 폴더)'],
    ['寄件信箱(備用的 Email 送法用;只填地址，不填密碼)', 'Sender mailbox (for the Email fallback; the address only, no password)', '送信元メール(予備の Email 用。アドレスだけ、パスワードは書かない)', '보내는 메일(예비 Email용, 주소만 적고 비밀번호는 적지 않음)'],
    ['座位代號(在 shell 開好 musebot safe 席後貼上)', 'Seat code (open the musebot safe seat in the shell, then paste it here)', '席コード(shell で musebot の safe 席を開いてから貼り付け)', '좌석 코드(shell에서 musebot safe 좌석을 연 뒤 붙여 넣기)'],
    ['每小時最多幾封(1–120)', 'Letters an hour at most (1–120)', '1 時間の最大通数(1–120)', '1시간 최대 통수(1–120)'],
    ['第二大腦還沒設資料夾：先到「第二大腦」外掛設好，這一格才能用。', 'The Second brain has no folder yet. Set it in the Second brain plugin first, then this field can be used.', 'セカンドブレインのフォルダがまだありません。先に「セカンドブレイン」プラグインで設定すると、この欄を使えます。', '세컨드 브레인 폴더가 아직 없습니다. 먼저 「세컨드 브레인」 플러그인에서 정하면 이 칸을 쓸 수 있습니다.'],
    ['存檔中…', 'Saving…', '保存中…', '저장 중…'],
    ['存共用設定', 'Save shared settings', '共通設定を保存', '공용 설정 저장'],
    ['先完成「{0}」:{1}。完成後「{2}」才能用，其他分頁不用等它。', 'First finish "{0}": {1}. "{2}" can be used after that; the other tabs do not wait for it.', '先に「{0}」を済ませてください:{1}。済むと「{2}」が使えます。他のタブはこれを待つ必要はありません。', '먼저 「{0}」을(를) 끝내세요: {1}. 끝나면 「{2}」을(를) 쓸 수 있습니다. 다른 탭은 기다리지 않아도 됩니다.'],
    ['先完成「{0}」:{1}。', 'First finish "{0}": {1}.', '先に「{0}」を済ませてください:{1}。', '먼저 「{0}」을(를) 끝내세요: {1}.'],
    ['長時間不限制', 'No hourly limit', '長時間の制限なし', '시간당 제한 없음'],
    ['開著:不受每小時上限，直到你關掉', 'On: no hourly limit until you switch it off', 'オン:オフにするまで 1 時間の上限なし', '켜짐: 끌 때까지 시간당 상한 없음'],
    ['關著', 'Off', 'オフ', '꺼짐'],
    ['開著時照樣不會重複送同一封、卡住提醒照常，bot 之間互相回覆會自動暫停那一席。', 'While on, a letter is still sent only once, stuck reminders still come, and a seat is still paused when bots keep answering each other.', 'オンでも同じ手紙は 2 度送らず、停滞リマインダーも届き、bot 同士が返信し続けるとその席は自動で一時停止します。', '켜져 있어도 같은 편지는 두 번 보내지 않고, 멈춤 알림도 그대로이며, bot끼리 계속 답하면 그 좌석은 자동으로 일시 정지됩니다.'],
    ['已暫停(bot 互相回覆)', 'Paused (bots answering each other)', '一時停止中(bot 同士の返信)', '일시 정지됨(bot끼리 답함)'],
    ['處理中…', 'Working…', '処理中…', '처리 중…'],
    ['繼續', 'Continue', '続ける', '계속'],
    ['已接上', 'Connected', '接続済み', '연결됨'],
    ['還沒接上(之後的批次)', 'Not connected yet (in a later version)', '未接続(今後の版で対応)', '아직 연결 안 됨(이후 버전)'],
    ['還沒有', 'none yet', 'まだありません', '아직 없음'],
    ['綁定：上方共用設定的信箱 repo 與 GitHub 通行碼 · 上次醒來:{0} · 共送出 {1} 封、收回 {2} 封', 'Uses the mailbox repo and GitHub token above · last awake: {0} · {1} letters sent, {2} replies back', '上の共通設定のメールボックス repo と GitHub トークンを使用 · 前回起きた時刻:{0} · 送信 {1} 通、返信 {2} 通', '위 공용 설정의 메일함 repo와 GitHub 토큰 사용 · 마지막으로 깬 시각: {0} · 보냄 {1}통, 답장 {2}통'],
    ['API 金鑰:', 'API key: ', 'API キー:', 'API 키: '],
    ['已存', 'Saved', '保存済み', '저장됨'],
    ['還沒存', 'Not saved yet', '未保存', '아직 저장 안 함'],
    ['金鑰檔別人也讀得到，所以沒讀;請重存一次', 'Others can read the key file, so it was not read. Save the key again.', 'キーのファイルを他の人も読めるため、読みませんでした。もう一度保存してください。', '다른 사람도 키 파일을 읽을 수 있어 읽지 않았습니다. 다시 저장하세요.'],
    ['存著的金鑰讀不懂，請重存一次', 'The saved key cannot be read. Save it again.', '保存されたキーを読み取れません。もう一度保存してください。', '저장된 키를 읽을 수 없습니다. 다시 저장하세요.'],
    ['存在這台 Mac 的鑰匙圈，只有 aibd 讀得到', 'Kept in this Mac\'s keychain; only aibd can read it', 'この Mac のキーチェーンに保存。読めるのは aibd だけです', '이 Mac의 키체인에 보관, aibd만 읽을 수 있음'],
    ['存成只有你讀得到的金鑰檔', 'Kept in a key file only you can read', 'あなただけが読めるキーファイルに保存', '나만 읽을 수 있는 키 파일로 보관'],
    ['貼上 API 金鑰', 'Paste the API key', 'API キーを貼り付け', 'API 키 붙여 넣기'],
    ['存入中…', 'Saving…', '保存中…', '저장 중…'],
    ['存金鑰', 'Save key', 'キーを保存', '키 저장'],
    ['刪掉金鑰', 'Delete key', 'キーを削除', '키 삭제'],
    ['網址與模型:', 'Address and model: ', 'アドレスとモデル:', '주소와 모델: '],
    ['改網址要本人確認，因為金鑰會送到那裡', 'A new address needs your own confirmation, because the key is sent there', 'アドレスの変更は本人の確認が必要です。キーがそこへ送られるためです', '주소를 바꾸려면 본인 확인이 필요합니다. 키가 그곳으로 전송되기 때문입니다'],
    ['網址', 'Address', 'アドレス', '주소'],
    ['模型名稱', 'Model name', 'モデル名', '모델 이름'],
    ['存網址與模型', 'Save address and model', 'アドレスとモデルを保存', '주소와 모델 저장'],
    ['每日用量紀錄讀不到，為了不多花錢先不送。', 'The daily record cannot be read, so nothing is sent for now, to avoid extra cost.', '1 日の利用記録を読み取れません。余計な費用を避けるため、今は送りません。', '하루 사용 기록을 읽을 수 없어, 추가 비용을 막기 위해 지금은 보내지 않습니다.'],
    ['24 小時內已送 {0} 封 · 每日上限 {1} 封(上方共用設定可調)', '{0} letters sent in the last 24 hours · daily limit {1} (change it in the shared settings above)', '過去 24 時間に {0} 通送信 · 1 日の上限 {1} 通(上の共通設定で変更可)', '최근 24시간에 {0}통 보냄 · 하루 상한 {1}통(위 공용 설정에서 변경 가능)'],
    ['Codex 桌面版:', 'Codex desktop app: ', 'Codex デスクトップ版:', 'Codex 데스크톱 앱: '],
    ['只收這台電腦的位址;信會排進那條桌面對話，桌面版開著、那條對話閒著才會跑', 'Only an address on this computer is taken. Letters queue in that desktop conversation and run while the app is open and the conversation is idle', 'このコンピューターのアドレスだけ使えます。手紙はそのデスクトップの会話に並び、アプリが開いていて会話が空いているときに動きます', '이 컴퓨터의 주소만 받습니다. 편지는 그 데스크톱 대화에 줄을 서고, 앱이 열려 있고 대화가 쉬고 있을 때 실행됩니다'],
    ['App Server 位址', 'App Server address', 'App Server のアドレス', 'App Server 주소'],
    ['桌面對話編號', 'Desktop conversation ID', 'デスクトップの会話 ID', '데스크톱 대화 ID'],
    ['存位址與對話', 'Save address and conversation', 'アドレスと会話を保存', '주소와 대화 저장'],
    ['送信紀錄讀不到，為了不重複送先不送。', 'The record of sent letters cannot be read, so nothing is sent for now, to avoid sending twice.', '送信記録を読み取れません。二重送信を避けるため、今は送りません。', '보낸 기록을 읽을 수 없어, 두 번 보내지 않도록 지금은 보내지 않습니다.'],
    ['共送出 {0} 封、收回 {1} 封 · 還在等 {2} 封', '{0} letters sent, {1} replies back · {2} still waiting', '送信 {0} 通、返信 {1} 通 · 待ち {2} 通', '보냄 {0}통, 답장 {1}통 · 대기 중 {2}통'],
    ['測試中…', 'Testing…', 'テスト中…', '테스트 중…'],
    ['測一下', 'Test', 'テスト', '테스트'],
    ['還沒接上(等 Muse 規格書)', 'Not connected yet (waiting for Muse\'s specification)', '未接続(Muse の仕様書待ち)', '아직 연결 안 됨(Muse 규격서 대기)'],
    ['送法:{0}。在共同對話 @Muse 時，aibd 把信放進本機資料夾裡這一席的 inbox(只有你讀得到),Muse 大約每分鐘看一次、從 outbox 回到同一串。不用網址、模型或金鑰。', 'Sent by: {0}. When you @Muse in the shared chat, aibd puts the letter in this seat\'s inbox in the local folder (only you can read it). Muse looks about once a minute and answers from the outbox in the same thread. No address, model or key is needed.', '送り方:{0}。共同の会話で @Muse すると、aibd がローカルフォルダのこの席の inbox に手紙を置きます(読めるのはあなただけ)。Muse は約 1 分ごとに見て、outbox から同じスレッドに返信します。アドレス、モデル、キーは不要です。', '보내는 방법: {0}. 공동 대화에서 @Muse 하면 aibd가 로컬 폴더의 이 좌석 inbox에 편지를 넣습니다(나만 읽을 수 있음). Muse는 약 1분마다 확인하고 outbox에서 같은 스레드로 답합니다. 주소, 모델, 키는 필요 없습니다.'],
    ['本機資料夾', 'Local folder', 'ローカルフォルダ', '로컬 폴더'],
    ['第二大腦還沒設資料夾：先到「第二大腦」外掛設好，Muse 才有地方收信。', 'The Second brain has no folder yet. Set it in the Second brain plugin first, so Muse has a place to receive letters.', 'セカンドブレインのフォルダがまだありません。先に「セカンドブレイン」プラグインで設定すると、Muse が手紙を受け取れます。', '세컨드 브레인 폴더가 아직 없습니다. 먼저 「세컨드 브레인」 플러그인에서 정해야 Muse가 편지를 받을 수 있습니다.'],
    ['座位代號:', 'Seat code: ', '席コード:', '좌석 코드: '],
    ['這一小時已送 {0} 封，長時間不限制開著', '{0} letters sent this hour; the hourly limit is off', 'この 1 時間に {0} 通送信、1 時間の上限はオフ', '이번 시간에 {0}통 보냄, 시간당 제한은 꺼져 있음'],
    ['這一小時已送 {0} 封，上限 {1} 封(取這裡的設定和內建上限 {2} 封中較小的)', '{0} letters sent this hour; the limit is {1} (the smaller of the setting here and the built-in {2})', 'この 1 時間に {0} 通送信、上限 {1} 通(ここの設定と内蔵の上限 {2} 通の小さい方)', '이번 시간에 {0}통 보냄, 상한 {1}통(여기 설정과 내장 상한 {2}통 중 작은 쪽)'],
    ['存 Muse 設定', 'Save Muse settings', 'Muse の設定を保存', 'Muse 설정 저장'],
    ['等 Muse 規格書再接上的部分:{0}。', 'Waiting for Muse\'s specification: {0}.', 'Muse の仕様書を待っている部分:{0}。', 'Muse 규격서를 기다리는 부분: {0}.'],
    ['{0} 還沒開放，之後接上會出現在這裡。', '{0} is not open yet. It will show here once it is connected.', '{0} はまだ使えません。接続されるとここに表示されます。', '{0}은(는) 아직 열리지 않았습니다. 연결되면 여기에 나타납니다.'],
    ['讀取中…', 'Loading…', '読み込み中…', '불러오는 중…'],
    ['讀不到 BOT 串接的狀態', 'The status of BOT connections cannot be read', 'BOT 連携の状態を読み取れません', 'BOT 연결 상태를 읽을 수 없습니다'],
    ['這個功能還沒接上', 'This is not connected yet', 'この機能はまだつながっていません', '이 기능은 아직 연결되지 않았습니다'],
    ['沒有成功', 'It did not work', 'うまくいきませんでした', '되지 않았습니다'],
    ['沒有改動', 'Nothing changed', '変更はありません', '바뀐 것이 없습니다'],
    ['Muse 設定已存', 'Muse settings saved', 'Muse の設定を保存しました', 'Muse 설정을 저장했습니다'],
    ['共用設定已存', 'Shared settings saved', '共通設定を保存しました', '공용 설정을 저장했습니다'],
    ['長時間不限制已打開', 'The hourly limit is off now', '1 時間の上限をなしにしました', '시간당 제한을 껐습니다'],
    ['長時間不限制已關掉', 'The hourly limit is back on', '1 時間の上限を戻しました', '시간당 제한을 다시 켰습니다'],
    ['先貼上 API 金鑰', 'Paste the API key first', '先に API キーを貼り付けてください', '먼저 API 키를 붙여 넣으세요'],
    ['金鑰已存', 'Key saved', 'キーを保存しました', '키를 저장했습니다'],
    ['網址和模型都要填', 'Fill in both the address and the model', 'アドレスとモデルの両方を入力してください', '주소와 모델을 모두 입력하세요'],
    ['網址與模型已存', 'Address and model saved', 'アドレスとモデルを保存しました', '주소와 모델을 저장했습니다'],
    ['位址和對話編號都要填', 'Fill in both the address and the conversation ID', 'アドレスと会話 ID の両方を入力してください', '주소와 대화 ID를 모두 입력하세요'],
    ['位址與對話已存', 'Address and conversation saved', 'アドレスと会話を保存しました', '주소와 대화를 저장했습니다'],
    ['已繼續', 'Continued', '再開しました', '계속합니다'],
    ['金鑰已刪掉', 'Key deleted', 'キーを削除しました', '키를 삭제했습니다'],
    ['、', ', ', '、', ', '],
    ['這不像 API 金鑰(只能有英數字和 - _ .),沒有存', 'This does not look like an API key (letters, digits, - _ . only); not saved', 'API キーの形ではありません(英数字と - _ . のみ)。保存していません', 'API 키 같지 않습니다(영문, 숫자, - _ . 만 가능). 저장하지 않았습니다'],
    ['送出的內容不對，沒有存', 'What was sent is not right; not saved', '送信内容が正しくありません。保存していません', '보낸 내용이 맞지 않아 저장하지 않았습니다'],
    ['這家不用 API 金鑰', 'This one needs no API key', 'このサービスは API キー不要です', '이 서비스는 API 키가 필요 없습니다'],
    ['沒有這個 bot', 'There is no such bot', 'その bot はありません', '그런 bot이 없습니다'],
    ['外掛關著', 'The plugin is off', 'プラグインがオフです', '플러그인이 꺼져 있습니다'],
    ['只有這台 AIB 的內建頁能改這裡', 'Only this AIB\'s built-in page can change this', 'ここを変えられるのはこの AIB の内蔵ページだけです', '이 AIB의 내장 페이지에서만 바꿀 수 있습니다'],
    ['存不進去，沒有改動', 'It could not be saved; nothing changed', '保存できませんでした。変更はありません', '저장할 수 없어 바뀐 것이 없습니다'],
    ['設定檔讀不到', 'The settings file cannot be read', '設定ファイルを読み取れません', '설정 파일을 읽을 수 없습니다'],
    ['網址要是 https:// 開頭，模型名稱只能有英數字和 . _ - : /,沒有存', 'The address must start with https:// and the model name may hold letters, digits and . _ - : / only; not saved', 'アドレスは https:// で始め、モデル名は英数字と . _ - : / だけです。保存していません', '주소는 https://로 시작하고 모델 이름은 영문, 숫자, . _ - : / 만 가능합니다. 저장하지 않았습니다'],
    ['網址和模型都要填，沒有存', 'Fill in both the address and the model; not saved', 'アドレスとモデルの両方が必要です。保存していません', '주소와 모델을 모두 입력해야 합니다. 저장하지 않았습니다'],
    ['位址要是這台電腦的 ws://127.0.0.1:埠號(Mac、Linux 也可以 unix:///路徑),對話編號要是 UUID,沒有存', 'The address must be this computer\'s ws://127.0.0.1:port (on Mac and Linux also unix:///path) and the conversation ID a UUID; not saved', 'アドレスはこのコンピューターの ws://127.0.0.1:ポート(Mac、Linux は unix:///パス も可)、会話 ID は UUID です。保存していません', '주소는 이 컴퓨터의 ws://127.0.0.1:포트(Mac, Linux는 unix:///경로도 가능), 대화 ID는 UUID여야 합니다. 저장하지 않았습니다'],
    ['位址和對話編號都要填，沒有存', 'Fill in both the address and the conversation ID; not saved', 'アドレスと会話 ID の両方が必要です。保存していません', '주소와 대화 ID를 모두 입력해야 합니다. 저장하지 않았습니다'],
    ['這家不是 Codex 桌面版', 'This one is not the Codex desktop app', 'これは Codex デスクトップ版ではありません', '이것은 Codex 데스크톱 앱이 아닙니다'],
    ['這個值不收', 'This value is not accepted', 'この値は使えません', '이 값은 받지 않습니다'],
    ['不是一個席位，沒有改動', 'That is not a seat; nothing changed', '席ではありません。変更はありません', '좌석이 아니어서 바뀐 것이 없습니다'],
    ['設定剛被別處改過，已重讀，請再按一次', 'The settings were just changed elsewhere and were read again. Press once more.', '設定が別の場所で変わったため読み直しました。もう一度押してください。', '설정이 다른 곳에서 막 바뀌어 다시 읽었습니다. 한 번 더 누르세요.'],
    ['信箱 repo', 'Mailbox repo', 'メールボックス repo', '메일함 repo'],
    ['GitHub 通行碼', 'GitHub token', 'GitHub トークン', 'GitHub 토큰'],
    ['私人同步 repo', 'Private sync repo', '非公開の同期 repo', '비공개 동기화 repo'],
    ['安全上限', 'Safety limits', '安全のための上限', '안전 상한'],
    ['附件資料夾', 'Attachments folder', '添付フォルダ', '첨부 폴더'],
    ['排程喚醒預設', 'Default wake times', '起こす時刻の既定', '기본 깨우기 시각'],
    ['寄件信箱', 'Sender mailbox', '送信元メール', '보내는 메일'],
    ['本機資料夾（預設連線方式）', 'Local folder (the default way to connect)', 'ローカルフォルダ(既定の接続方法)', '로컬 폴더(기본 연결 방식)'],
    ['信箱設定還沒填允許回信的 GitHub 帳號（authors，填 bot 回信用的帳號），填好之前不送信、也不收回信', 'The mailbox settings do not name the GitHub accounts whose replies are taken (authors: the account the bot answers with). Until then nothing is sent or received', '返信を受け付ける GitHub アカウント(authors。bot が返信に使うアカウント)が未入力です。入力するまで送信も受信もしません', '답장을 받을 GitHub 계정(authors, bot이 답장에 쓰는 계정)이 비어 있습니다. 입력할 때까지 보내지도 받지도 않습니다'],
    ['{0} 不是私人 repo（或查不到），信件內容別人看得到，所以已停止送信和收信；請把它改成私人 repo', '{0} is not a private repo (or cannot be found), so others could read the letters. Sending and receiving have stopped. Make it private', '{0} は非公開 repo ではありません(または見つかりません)。手紙を他の人が読めるため、送受信を止めました。非公開にしてください', '{0}은(는) 비공개 repo가 아니거나 찾을 수 없습니다. 다른 사람이 편지를 볼 수 있어 보내기와 받기를 멈췄습니다. 비공개로 바꾸세요'],
    ['信箱的狀態檔（{0}）讀不懂，為了不把同一封信寄兩次，已停止送信和收信', 'The mailbox state file ({0}) cannot be read. Sending and receiving have stopped, so that no letter goes twice', 'メールボックスの状態ファイル({0})を読み取れません。同じ手紙を 2 度送らないよう、送受信を止めました', '메일함 상태 파일({0})을 읽을 수 없습니다. 같은 편지를 두 번 보내지 않도록 보내기와 받기를 멈췄습니다'],
    ['已設好：{0}，PR #{1}', 'Set: {0}, PR #{1}', '設定済み:{0}、PR #{1}', '설정됨: {0}, PR #{1}'],
    ['信箱設定檔讀不懂，請重新設定', 'The mailbox settings file cannot be read. Set it up again', 'メールボックスの設定ファイルを読み取れません。設定し直してください', '메일함 설정 파일을 읽을 수 없습니다. 다시 설정하세요'],
    ['還沒填信箱 repo 和 PR 號碼', 'The mailbox repo and PR number are not filled in yet', 'メールボックス repo と PR 番号が未入力です', '메일함 repo와 PR 번호를 아직 입력하지 않았습니다'],
    ['這台還沒有 GitHub 通行碼；貼一張同時勾了信箱 repo 和私人同步 repo 的通行碼', 'This computer has no GitHub token yet. Paste one that covers both the mailbox repo and the private sync repo', 'このコンピューターには GitHub トークンがありません。メールボックス repo と非公開の同期 repo の両方を許可したものを貼り付けてください', '이 컴퓨터에는 아직 GitHub 토큰이 없습니다. 메일함 repo와 비공개 동기화 repo를 모두 허용한 토큰을 붙여 넣으세요'],
    ['還沒填；文字同步（第 3 批）才用得到，不擋下面的分頁', 'Not filled in yet. Only text sync needs it; the tabs below work without it', '未入力。文字の同期だけに使い、下のタブは使えます', '아직 입력 안 함. 텍스트 동기화에만 쓰이며 아래 탭은 쓸 수 있습니다'],
    ['已設好：{0}（推之前會先確認它是私人 repo）', 'Set: {0} (checked to be private before anything is pushed)', '設定済み:{0}(送る前に非公開か確認します)', '설정됨: {0}(올리기 전에 비공개인지 확인합니다)'],
    ['格式不對，要寫成「帳號/repo 名稱」', 'Wrong format. Write it as account/repo name', '形式が正しくありません。「アカウント/repo 名」と書いてください', '형식이 맞지 않습니다. 「계정/repo 이름」으로 쓰세요'],
    ['一封最多 {0} 字，每席每分鐘最多 {1} 封', 'At most {0} characters a letter and {1} letters a minute for each seat', '1 通は最大 {0} 文字、1 席あたり毎分最大 {1} 通', '편지 한 통에 최대 {0}자, 좌석마다 1분에 최대 {1}통'],
    ['「{0}」，保留 {1} 天', '"{0}", kept for {1} days', '「{0}」、{1} 日間保存', '「{0}」, {1}일 보관'],
    ['還沒設（不叫醒；之後再設也可以）', 'Not set (nothing is woken; you can set it later)', '未設定(起こしません。後で設定できます)', '아직 설정 안 함(깨우지 않음, 나중에 설정 가능)'],
    ['每天 {0}', 'Every day at {0}', '毎日 {0}', '매일 {0}'],
    ['時間格式不對，例如 09:00,14:00', 'Wrong time format. For example 09:00,14:00', '時刻の形式が正しくありません。例 09:00,14:00', '시각 형식이 맞지 않습니다. 예: 09:00,14:00'],
    ['還沒填；用 Email 送信的 bot 才用得到，不擋下面的分頁。信箱請自己建立，這裡只填地址', 'Not filled in yet. Only a bot that is written to by Email needs it; the tabs below work without it. Create the mailbox yourself and put only its address here', '未入力。Email で送る bot だけに使い、下のタブは使えます。メールボックスは自分で作り、ここにはアドレスだけ書いてください', '아직 입력 안 함. Email로 보내는 bot에만 쓰이며 아래 탭은 쓸 수 있습니다. 메일함은 직접 만들고 여기에는 주소만 적으세요'],
    ['已設好：{0}（這裡只存地址，不存密碼）', 'Set: {0} (only the address is kept, no password)', '設定済み:{0}(アドレスだけ保存し、パスワードは保存しません)', '설정됨: {0}(주소만 저장하고 비밀번호는 저장하지 않음)'],
    ['格式不對，要寫成一個信箱地址，例如 name@example.com', 'Wrong format. Write one mail address, for example name@example.com', '形式が正しくありません。メールアドレスを 1 つ書いてください。例 name@example.com', '형식이 맞지 않습니다. 메일 주소 하나를 쓰세요. 예: name@example.com'],
    ['每個 bot 席在「{0}」底下有自己的資料夾，aibd 只讀寫裡面的 inbox 和 outbox，第二大腦的其他檔一律不碰；{1} 改成備用（給連不到這台電腦的雲端 bot）', 'Each bot seat has its own folder under "{0}". aibd reads and writes only the inbox and outbox there and touches no other file of the Second brain. {1} are the fallback, for cloud bots that cannot reach this computer', 'bot の席ごとに「{0}」の下に自分のフォルダがあります。aibd が読み書きするのは中の inbox と outbox だけで、セカンドブレインの他のファイルには触れません。{1} は、このコンピューターに届かないクラウドの bot のための予備です', 'bot 좌석마다 「{0}」 아래에 자기 폴더가 있습니다. aibd는 그 안의 inbox와 outbox만 읽고 쓰며 세컨드 브레인의 다른 파일은 건드리지 않습니다. {1}은(는) 이 컴퓨터에 닿지 못하는 클라우드 bot을 위한 예비입니다'],
    ['已設好：{0} {1}。{2}', 'Set: {0} {1}. {2}', '設定済み:{0} {1}。{2}', '설정됨: {0} {1}. {2}'],
    ['你指定的資料夾', 'the folder you chose', 'あなたが指定したフォルダ', '직접 정한 폴더'],
    ['第二大腦資料夾', 'the Second brain folder', 'セカンドブレインのフォルダ', '세컨드 브레인 폴더'],
    ['先到「第二大腦」外掛設定資料夾，這裡才能用', 'Set the folder in the Second brain plugin first', '先に「セカンドブレイン」プラグインでフォルダを設定してください', '먼저 「세컨드 브레인」 플러그인에서 폴더를 정하세요'],
    ['這個資料夾不能用：要在家目錄底下、已經存在、路上沒有捷徑連結，也不能是 .ssh 這類地方或 aib 自己的資料夾', 'This folder cannot be used. It must be inside your home folder, exist already, have no link on its path, and not be a place like .ssh or one of aib\'s own folders', 'このフォルダは使えません。ホームフォルダの中に既にあり、途中にリンクがなく、.ssh のような場所や aib 自身のフォルダでないことが必要です', '이 폴더는 쓸 수 없습니다. 홈 폴더 안에 이미 있고, 경로에 링크가 없으며, .ssh 같은 곳이나 aib 자체 폴더가 아니어야 합니다'],
    ['設定在不在', 'The settings are there', '設定があるか', '설정이 있는지'],
    ['金鑰或授權有效', 'The key or access works', 'キーか許可が有効か', '키나 권한이 유효한지'],
    ['信寄得出去', 'A letter can be sent', '手紙を送れるか', '편지를 보낼 수 있는지'],
    ['對方收到了（👀 或已讀）', 'The other side got it (👀 or read)', '相手が受け取ったか(👀 か既読)', '상대가 받았는지(👀 또는 읽음)'],
    ['回覆回來了', 'The reply came back', '返信が戻ったか', '답장이 돌아왔는지'],
    ['這台還沒有 GitHub 通行碼', 'This computer has no GitHub token yet', 'このコンピューターには GitHub トークンがありません', '이 컴퓨터에는 아직 GitHub 토큰이 없습니다'],
    ['信箱設定還沒填允許回信的 GitHub 帳號（authors，填 bot 回信用的帳號）；填好之前不送信、也不收回信', 'The mailbox settings do not name the GitHub accounts whose replies are taken (authors: the account the bot answers with). Until then nothing is sent or received', '返信を受け付ける GitHub アカウント(authors。bot が返信に使うアカウント)が未入力です。入力するまで送信も受信もしません', '답장을 받을 GitHub 계정(authors, bot이 답장에 쓰는 계정)이 비어 있습니다. 입력할 때까지 보내지도 받지도 않습니다'],
    ['信箱 repo 不是私人 repo，信件內容別人看得到，所以不送信、也不收信；請把它改成私人', 'The mailbox repo is not private, so others could read the letters. Nothing is sent or received. Make it private', 'メールボックス repo が非公開ではなく、手紙を他の人が読めるため、送受信をしません。非公開にしてください', '메일함 repo가 비공개가 아니어서 다른 사람이 편지를 볼 수 있습니다. 그래서 보내지도 받지도 않습니다. 비공개로 바꾸세요'],
    ['還沒存這家的 API 金鑰', 'No API key is saved for this one yet', 'このサービスの API キーが未保存です', '이 서비스의 API 키를 아직 저장하지 않았습니다'],
    ['金鑰檔別人也讀得到，所以沒讀；請改成只有你能讀，或重存一次', 'Others can read the key file, so it was not read. Make it readable by you alone, or save the key again', 'キーのファイルを他の人も読めるため、読みませんでした。自分だけが読めるようにするか、もう一度保存してください', '다른 사람도 키 파일을 읽을 수 있어 읽지 않았습니다. 나만 읽을 수 있게 바꾸거나 다시 저장하세요'],
    ['這家還沒接上，之後的批次才會開', 'This one is not connected yet; a later version opens it', 'まだ接続されていません。今後の版で対応します', '아직 연결되지 않았고 이후 버전에서 열립니다'],
    ['GitHub 不收這張通行碼，可能過期或被撤銷了', 'GitHub does not accept this token. It may have expired or been revoked', 'GitHub がこのトークンを受け付けません。期限切れか取り消しの可能性があります', 'GitHub가 이 토큰을 받지 않습니다. 만료되었거나 취소되었을 수 있습니다'],
    ['通行碼沒勾到信箱 repo', 'The token does not cover the mailbox repo', 'トークンにメールボックス repo が含まれていません', '토큰에 메일함 repo가 포함되어 있지 않습니다'],
    ['通行碼看得到信箱 repo，但不能留言', 'The token can see the mailbox repo but cannot comment there', 'トークンでメールボックス repo は見えますが、コメントできません', '토큰으로 메일함 repo는 보이지만 댓글을 달 수 없습니다'],
    ['連不上 GitHub（網路或 GitHub 暫時有狀況），不是通行碼的問題', 'GitHub cannot be reached (the network, or GitHub itself for now). The token is not the problem', 'GitHub に接続できません(ネットワークか GitHub の一時的な問題)。トークンの問題ではありません', 'GitHub에 연결할 수 없습니다(네트워크 또는 GitHub의 일시적 문제). 토큰 문제가 아닙니다'],
    ['金鑰已存；實際打一次 API 要等這家的送法接上', 'The key is saved. A real call waits until this one is connected', 'キーは保存済みです。実際の呼び出しは接続後になります', '키는 저장되었습니다. 실제 호출은 연결된 뒤에 합니다'],
    ['還沒設定這家的網址和模型', 'The address and model are not set yet', 'アドレスとモデルが未設定です', '주소와 모델을 아직 설정하지 않았습니다'],
    ['對方不接受這把金鑰，可能打錯、過期或被停用', 'The key is not accepted. It may be mistyped, expired or disabled', 'このキーは受け付けられません。入力ミス、期限切れ、無効化の可能性があります', '이 키를 받지 않습니다. 잘못 입력했거나 만료 또는 비활성화되었을 수 있습니다'],
    ['對方忙線或暫時故障，金鑰本身沒問題，稍後再測', 'The other side is busy or down for now. The key is fine. Test again later', '相手が混雑中か一時的に故障中です。キーに問題はありません。後でもう一度テストしてください', '상대가 바쁘거나 일시적으로 고장입니다. 키는 문제없습니다. 나중에 다시 테스트하세요'],
    ['對方拒絕了這次檢查，多半是網址設錯', 'The check was refused, most likely because the address is wrong', '確認を断られました。アドレスの誤りの可能性が高いです', '확인이 거절되었습니다. 주소가 잘못되었을 가능성이 큽니다'],
    ['連不上對方（網路，或網址設錯）', 'The other side cannot be reached (the network, or a wrong address)', '相手に接続できません(ネットワークかアドレスの誤り)', '상대에 연결할 수 없습니다(네트워크 또는 잘못된 주소)'],
    ['金鑰有效；送一句話給這一席，回覆就會出現在對話裡', 'The key works. Send this seat a message and the reply shows in the conversation', 'キーは有効です。この席に一言送ると、返信が会話に出ます', '키가 유효합니다. 이 좌석에 한마디 보내면 답장이 대화에 나타납니다'],
    ['還沒寄過信；開一席或送一句話後再測', 'No letter has gone yet. Open a seat or send a message, then test again', 'まだ手紙を送っていません。席を開くか一言送ってから、もう一度テストしてください', '아직 편지를 보낸 적이 없습니다. 좌석을 열거나 한마디 보낸 뒤 다시 테스트하세요'],
    ['信寄出了，對方還沒標 👀（通常 1 分鐘內）', 'The letter went; the other side has not marked 👀 yet (usually within 1 minute)', '手紙は送りました。相手の 👀 はまだです(通常 1 分以内)', '편지는 보냈고 상대가 아직 👀를 달지 않았습니다(보통 1분 이내)'],
    ['信寄出很久了，對方一直沒標 👀，它可能沒在讀信箱', 'The letter went long ago and there is still no 👀. The other side may not be reading the mailbox', '手紙を送ってから長く経ちますが、👀 がありません。相手がメールボックスを見ていない可能性があります', '편지를 보낸 지 오래되었지만 👀가 없습니다. 상대가 메일함을 읽지 않을 수 있습니다'],
    ['對方讀了，還在等回覆', 'It was read; the reply is still awaited', '既読です。返信を待っています', '읽었고 답장을 기다리는 중입니다'],
    ['對方讀了很久都沒回', 'It was read long ago, with no reply', '既読から長く経ちますが、返信がありません', '읽은 지 오래되었지만 답장이 없습니다'],
    ['信箱的狀態檔讀不懂', 'The mailbox state file cannot be read', 'メールボックスの状態ファイルを読み取れません', '메일함 상태 파일을 읽을 수 없습니다'],
    ['過了', 'Passed', '問題なし', '통과'],
    ['前一段沒過，這段沒測', 'Not tested, because the step before did not pass', '前の段階を通らなかったため未テスト', '앞 단계를 통과하지 못해 테스트하지 않음'],
    ['五段都過了', 'All five steps passed', '5 段階すべて問題ありません', '다섯 단계 모두 통과했습니다'],
    ['沒過（原因不明）', 'Did not pass (the reason is not known)', '通りませんでした(理由不明)', '통과하지 못함(이유 모름)'],
    ['目前在「{0}」等：{1}', 'Waiting at "{0}": {1}', '「{0}」で待機中:{1}', '「{0}」에서 대기 중: {1}'],
    ['卡在「{0}」：{1}', 'Stuck at "{0}": {1}', '「{0}」で止まっています:{1}', '「{0}」에서 막힘: {1}'],
    ['還沒設定 Codex 桌面版的位址和對話編號', 'The Codex desktop app\'s address and conversation ID are not set yet', 'Codex デスクトップ版のアドレスと会話 ID が未設定です', 'Codex 데스크톱 앱의 주소와 대화 ID를 아직 설정하지 않았습니다'],
    ['連不上 Codex 桌面版（App Server 沒開，或位址設錯）；先打開 Codex 桌面版和它的 App Server', 'The Codex desktop app cannot be reached (its App Server is not on, or the address is wrong). Open the app and its App Server first', 'Codex デスクトップ版に接続できません(App Server が起動していないか、アドレスの誤り)。先にアプリと App Server を開いてください', 'Codex 데스크톱 앱에 연결할 수 없습니다(App Server가 꺼져 있거나 주소가 잘못됨). 먼저 앱과 App Server를 여세요'],
    ['這個位址有東西在聽，但不是 Codex 的 App Server', 'Something answers at this address, but it is not Codex\'s App Server', 'このアドレスで応答はありますが、Codex の App Server ではありません', '이 주소에서 응답은 있지만 Codex의 App Server가 아닙니다'],
    ['連上 Codex 桌面版後斷線，或等太久沒回應，稍後再試', 'The Codex desktop app was reached, then the line dropped or it took too long. Try again later', 'Codex デスクトップ版に接続後、切断されたか応答が遅すぎました。後でもう一度試してください', 'Codex 데스크톱 앱에 연결된 뒤 끊겼거나 응답이 너무 늦었습니다. 나중에 다시 시도하세요'],
    ['這版 Codex 的 App Server 沒有對話佇列，請把 Codex 更新到新版', 'This Codex version\'s App Server has no conversation queue. Update Codex', 'この版の Codex の App Server には会話の待ち行列がありません。Codex を更新してください', '이 버전의 Codex App Server에는 대화 대기열이 없습니다. Codex를 업데이트하세요'],
    ['Codex 桌面版找不到這個對話編號，請確認編號，或先在桌面版打開那條對話', 'The Codex desktop app does not know this conversation ID. Check the ID, or open that conversation in the app first', 'Codex デスクトップ版でこの会話 ID が見つかりません。ID を確認するか、先にアプリでその会話を開いてください', 'Codex 데스크톱 앱에서 이 대화 ID를 찾을 수 없습니다. ID를 확인하거나 먼저 앱에서 그 대화를 여세요'],
    ['Codex 桌面版拒絕了這次要求', 'The Codex desktop app refused this request', 'Codex デスクトップ版がこの要求を断りました', 'Codex 데스크톱 앱이 이 요청을 거절했습니다'],
    ['信已排進 Codex 桌面那條對話的佇列，還沒開始跑（桌面版要開著、那條對話閒著才會接手）', 'The letter is queued in that Codex desktop conversation and has not started (the app must be open and the conversation idle)', '手紙は Codex デスクトップの会話の待ち行列にあり、まだ始まっていません(アプリが開いていて会話が空いている必要があります)', '편지가 Codex 데스크톱 대화의 대기열에 있고 아직 시작되지 않았습니다(앱이 열려 있고 대화가 쉬고 있어야 합니다)'],
    ['Codex 桌面版開始跑很久了還沒回', 'The Codex desktop app started long ago and has not answered', 'Codex デスクトップ版が始めてから長く経ちますが、返信がありません', 'Codex 데스크톱 앱이 시작한 지 오래되었지만 답이 없습니다'],
    ['GitHub 信箱', 'GitHub mailbox', 'GitHub メールボックス', 'GitHub 메일함'],
    ['收件、寄件資料夾裡的分區', 'the parts of the inbox and outbox folders', '受信・送信フォルダの区分', '받은·보낸 폴더의 구역'],
    ['信件檔名與欄位', 'the letters\' file names and fields', '手紙のファイル名と項目', '편지 파일 이름과 항목'],
    ['核准配對', 'approving the pairing', 'ペアリングの承認', '페어링 승인'],
    ['防重複（冪等）鍵', 'the key against sending twice', '二重送信を防ぐキー', '중복 방지 키'],
    ['認領與回覆的方式', 'how letters are claimed and answered', '手紙の受け取り方と返信の仕方', '편지를 받고 답하는 방식'],
  ];
  const LG = { en: 1, ja: 2, ko: 3 };
  const fill = (w, a) => w.replace(/\{(\d)\}/g, (m, i) => (a[i] == null ? '' : String(a[i])));
  const EXACT = new Map(W.map((w) => [w[0], w]));
  const SHAPES = W.filter((w) => w[0].includes('{')).map((w) => {
    const at = [], re = w[0].split(/(\{\d\})/).map((x) => (/^\{\d\}$/.test(x) ? (at.push(Number(x[1])), '([^]*?)') : x.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'))).join('');
    return [new RegExp('^' + re + '$'), at, w];
  });
  const lgOf = (l) => { const m = /^(en|ja|ko)/.exec(String(l || '').toLowerCase()); return m ? LG[m[1]] : 0; };
  // 本頁自己的字:中文原字 + 要填進去的值
  const say = (n, zh, a) => { const w = EXACT.get(zh); return fill(w ? w[n] || zh : zh, a || []); };
  // aibd 送來的一句中文:整句、或有值的句型(填進去的值本身也可能是一句)
  const said4 = (n, zh) => {
    const s = String(zh == null ? '' : zh); if (!n || EXACT.has(s)) return say(n, s);
    for (const [re, at, w] of SHAPES) { const m = re.exec(s); if (m) { const a = []; at.forEach((i, x) => { a[i] = said4(n, m[x + 1]); }); return fill(w[n], a); } }
    // 頓號連起來的幾個名字(備用的送法)一個一個換
    return s.includes('、') ? s.split('、').map((x) => said4(n, x)).join(say(n, '、')) : s;
  };
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const KEYW = { key_set: '已存', no_key: '還沒存', key_file_too_open: '金鑰檔別人也讀得到，所以沒讀;請重存一次', key_unreadable: '存著的金鑰讀不懂，請重存一次' };
  const STORE = { keychain: '存在這台 Mac 的鑰匙圈，只有 aibd 讀得到', key_file: '存成只有你讀得到的金鑰檔' };
  const ERR = {
    bot_key_shape: '這不像 API 金鑰(只能有英數字和 - _ .),沒有存', bot_key_fields: '送出的內容不對，沒有存', bot_takes_no_key: '這家不用 API 金鑰',
    bot_unknown: '沒有這個 bot', plugin_off: '外掛關著', page_only: '只有這台 AIB 的內建頁能改這裡', key_store: '存不進去，沒有改動',
    store_unreadable: '設定檔讀不到', bot_api_shape: '網址要是 https:// 開頭，模型名稱只能有英數字和 . _ - : /,沒有存', bot_api_fields: '網址和模型都要填，沒有存', bot_api_write: '存不進去，沒有改動', bot_codex_shape: '位址要是這台電腦的 ws://127.0.0.1:埠號(Mac、Linux 也可以 unix:///路徑),對話編號要是 UUID,沒有存', bot_codex_fields: '位址和對話編號都要填，沒有存', bot_codex_write: '存不進去，沒有改動', bot_not_codex: '這家不是 Codex 桌面版', bad_plugin_setting: '這個值不收', bot_resume_fields: '不是一個席位，沒有改動', bot_resume_write: '存不進去，沒有改動', revision_conflict: '設定剛被別處改過，已重讀，請再按一次',
  };
  const FIELDS = [
    ['sync_repo', '私人同步 repo(帳號/repo 名稱)', 'text'], ['max_chars', '一封最多幾字(1000–8000)', 'number'], ['per_min', '每席每分鐘最多幾封(1–6)', 'number'], ['api_per_day', 'API bot(Grok 等，用多少付多少)24 小時內最多幾封(1–1000)', 'number'],
    ['keep_days', '附件保留幾天(1–30)', 'number'], ['wake_times', '排程喚醒預設(例如 09:00,14:00)', 'text'],
    ['local_folder', '本機資料夾(留空＝用第二大腦外掛設定的資料夾)', 'text'],
    ['sender_mailbox', '寄件信箱(備用的 Email 送法用;只填地址，不填密碼)', 'email'],
  ];
  const MUSE_FIELDS = [['muse_seat', '座位代號(在 shell 開好 musebot safe 席後貼上)', 'text'], ['muse_per_hour', '每小時最多幾封(1–120)', 'number']];
  const STATE = { pass: ['✓', 'ok'], fail: ['✗', 'bad'], wait: ['…', 'wait'], not_run: ['–', 'dim'] };
  const onList = (v) => String((v && v.unlimited_bots) || '').split(',').map((w) => w.trim()).filter((w) => /^[a-z0-9]{1,32}$/.test(w));
  const old = (e) => /unknown_act|HTTP 404|not_wired/.test((e && e.code) || '');

  function mount(el, ctx) {
    const n = () => lgOf(ctx.lang), t = (zh, ...a) => say(n(), zh, a), T = (zh) => said4(n(), zh);
    const S = { st: null, err: '', tab: 'claude', busy: '', msg: '', check: {}, form: {}, key: {}, api: {}, codex: {} };
    let dead = false;
    const said = (e) => (ERR[e && e.code] ? t(ERR[e.code]) : ctx.said(e) || t('沒有成功'));
    // what must be set first is the GitHub mailbox's: only a bot that goes by it waits for it
    const tabsOf = () => (Array.isArray(S.st && S.st.tabs) ? S.st.tabs : []), mail = (b) => b.via === 'github_mailbox';
    const ready = (id) => !!(S.st && S.st.shared && (S.st.shared.ready || !tabsOf().some((x) => (x.bots || []).some((b) => b.id === id && mail(b)))));
    const greyTab = (x) => (x.bots || []).some((b) => !ready(b.id));

    function sharedHtml() {
      const sh = S.st.shared || {}, items = Array.isArray(sh.items) ? sh.items : [];
      let h = `<h4 class="bc-h">${esc(t('共用設定'))}</h4><ul class="bc-items">`;
      h += items.map((i) => {
        const [mark, cls] = i.ok ? ['已設好', 'ok'] : i.required ? ['要先完成', 'bad'] : ['還沒設', 'dim'];
        return `<li data-bcitem="${esc(i.id)}"><b>${esc(T(i.title))}</b><span class="bc-st ${cls}">${esc(t(mark))}</span><small>${esc(T(i.say))}</small></li>`;
      }).join('') + '</ul>';
      if (Number.isInteger(S.st.synced_at)) h += `<p class="bc-dim">${esc(t('上次同步:{0}', new Date(S.st.synced_at * 1000).toLocaleString()))}</p>`;
      const v = (S.st.settings && S.st.settings.values) || {};
      h += '<div class="bc-form">' + FIELDS.map(([k, label, type]) => {
        const cur = k in S.form ? S.form[k] : v[k] == null ? '' : v[k];
        const grey = k === 'local_folder' && S.st.local && S.st.local.available === false;
        return `<label class="bc-lab${grey ? ' bc-grey' : ''}">${esc(t(label))}<input class="bc-in" type="${type}" spellcheck="false" data-bcf="${k}" value="${esc(cur)}"${S.busy || grey ? ' disabled' : ''}></label>`
          + (grey ? `<small class="bc-dim">${esc(t('第二大腦還沒設資料夾：先到「第二大腦」外掛設好，這一格才能用。'))}</small>` : '');
      }).join('') + `<button type="button" class="bc-sm" data-bc="save"${S.busy ? ' disabled' : ''}>${esc(S.busy === 'save' ? t('存檔中…') : t('存共用設定'))}</button></div>`;
      if (!sh.ready && sh.first_missing) h += `<p class="bc-gate" role="status">${esc(t(tabsOf().some(greyTab) ? '先完成「{0}」:{1}。完成後「{2}」才能用，其他分頁不用等它。' : '先完成「{0}」:{1}。', T(sh.first_missing.title), T(sh.first_missing.say), tabsOf().filter(greyTab).map((x) => x.title).join(t('、'))))}</p>`;
      return h;
    }

    function longRunHtml(id, on, paused, dis) {
      let h = `<label class="bc-line"><input type="checkbox" data-bc="long" data-bcid="${esc(id)}"${on ? ' checked' : ''}${dis}> ${esc(t('長時間不限制'))}`
        + `<span class="bc-st ${on ? 'bad' : 'dim'}">${esc(on ? t('開著:不受每小時上限，直到你關掉') : t('關著'))}</span></label>`
        + `<small class="bc-dim">${esc(t('開著時照樣不會重複送同一封、卡住提醒照常，bot 之間互相回覆會自動暫停那一席。'))}</small>`;
      const P = Array.isArray(paused) ? paused : [];
      // the seat's own name where the page knows it (the code alone otherwise, small)
      const nm = (s) => { try { return typeof window.__seatNameOf === 'function' ? String(window.__seatNameOf(s) || '') : ''; } catch (e) { return ''; } };
      if (P.length) h += '<ul class="bc-items">' + P.map((p) => `<li><b>${esc(nm(p.seat) || p.seat)}</b>${nm(p.seat) ? ` <small class="bc-dim">${esc(p.seat)}</small>` : ''}<span class="bc-st bad">${esc(t('已暫停(bot 互相回覆)'))}</span>`
        + `<button type="button" class="bc-sm" data-bc="resume" data-bcid="${esc(id)}" data-bcseat="${esc(p.seat)}"${dis}>${esc(S.busy === 'resume:' + p.seat ? t('處理中…') : t('繼續'))}</button></li>`).join('') + '</ul>';
      return h;
    }

    function botHtml(b, off) {
      const dis = off || S.busy ? ' disabled' : '';
      let h = `<div class="bc-bot" data-bcbot="${esc(b.id)}"><div class="bc-line"><b>${esc(b.name)}</b><span class="bc-st ${b.wired ? 'ok' : 'dim'}">${esc(b.wired ? t('已接上') : t('還沒接上(之後的批次)'))}</span></div>`;
      if (b.via === 'github_mailbox') {
        const w = Number.isInteger(b.woke) ? new Date(b.woke * 1000).toLocaleString() : t('還沒有');
        h += `<p class="bc-dim">${esc(t('綁定：上方共用設定的信箱 repo 與 GitHub 通行碼 · 上次醒來:{0} · 共送出 {1} 封、收回 {2} 封', w, Number(b.letters_out) || 0, Number(b.replies_in) || 0))}</p>`;
      }
      if (b.needs_key) {
        h += `<p class="bc-line">${esc(t('API 金鑰:'))}<span class="bc-st ${b.key === 'key_set' ? 'ok' : 'dim'}">${esc(t(KEYW[b.key] || '—'))}</span><small class="bc-dim">${esc(t(STORE[S.st.store] || ''))}</small></p>`
          + `<div class="bc-two"><input class="bc-in" type="password" autocomplete="off" spellcheck="false" placeholder="${esc(t('貼上 API 金鑰'))}" data-bckey="${esc(b.id)}"${dis}>`
          + `<button type="button" class="bc-sm" data-bc="key" data-bcid="${esc(b.id)}"${dis}>${esc(S.busy === 'key:' + b.id ? t('存入中…') : t('存金鑰'))}</button>`
          + (b.key && b.key !== 'no_key' ? `<button type="button" class="bc-link" data-bc="forget" data-bcid="${esc(b.id)}"${dis}>${esc(t('刪掉金鑰'))}</button>` : '') + '</div>';
      }
      if (b.via === 'api') {
        const a = b.api || {}, f = S.api[b.id] || {};
        const val = (k) => (k in f ? f[k] : a[k] || '');
        h += `<p class="bc-line">${esc(t('網址與模型:'))}<span class="bc-st ${a.base_url && a.model ? 'ok' : 'dim'}">${esc(a.base_url && a.model ? t('已設好') : t('還沒設'))}</span><small class="bc-dim">${esc(t('改網址要本人確認，因為金鑰會送到那裡'))}</small></p>`
          + `<div class="bc-two"><label class="bc-lab">${esc(t('網址'))}<input class="bc-in" type="url" spellcheck="false" placeholder="https://…/v1" data-bcapi="base_url" data-bcid="${esc(b.id)}" value="${esc(val('base_url'))}"${dis}></label>`
          + `<label class="bc-lab">${esc(t('模型名稱'))}<input class="bc-in" type="text" spellcheck="false" data-bcapi="model" data-bcid="${esc(b.id)}" value="${esc(val('model'))}"${dis}></label>`
          + `<button type="button" class="bc-sm" data-bc="api" data-bcid="${esc(b.id)}"${dis}>${esc(S.busy === 'api:' + b.id ? t('存檔中…') : t('存網址與模型'))}</button></div>`;
        if ('sent_day' in a) h += a.sent_day == null ? `<p class="bc-bad">${esc(t('每日用量紀錄讀不到，為了不多花錢先不送。'))}</p>` : `<p class="bc-dim">${esc(t('24 小時內已送 {0} 封 · 每日上限 {1} 封(上方共用設定可調)', Number(a.sent_day) || 0, Number(a.per_day) || 0))}</p>`;
      }
      if (b.via === 'codex_desktop') {
        const a = b.codex || {}, f = S.codex[b.id] || {}, set = a.endpoint && a.thread_id;
        const val = (k) => (k in f ? f[k] : a[k] || '');
        h += `<p class="bc-line">${esc(t('Codex 桌面版:'))}<span class="bc-st ${set ? 'ok' : 'dim'}">${esc(set ? t('已設好') : t('還沒設'))}</span><small class="bc-dim">${esc(t('只收這台電腦的位址;信會排進那條桌面對話，桌面版開著、那條對話閒著才會跑'))}</small></p>`
          + `<div class="bc-two"><label class="bc-lab">${esc(t('App Server 位址'))}<input class="bc-in" type="text" spellcheck="false" placeholder="ws://127.0.0.1:…" data-bccodex="endpoint" data-bcid="${esc(b.id)}" value="${esc(val('endpoint'))}"${dis}></label>`
          + `<label class="bc-lab">${esc(t('桌面對話編號'))}<input class="bc-in" type="text" spellcheck="false" placeholder="xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx" data-bccodex="thread_id" data-bcid="${esc(b.id)}" value="${esc(val('thread_id'))}"${dis}></label>`
          + `<button type="button" class="bc-sm" data-bc="codex" data-bcid="${esc(b.id)}"${dis}>${esc(S.busy === 'codex:' + b.id ? t('存檔中…') : t('存位址與對話'))}</button></div>`;
        if ('sent' in a) h += a.sent == null ? `<p class="bc-bad">${esc(t('送信紀錄讀不到，為了不重複送先不送。'))}</p>` : `<p class="bc-dim">${esc(t('共送出 {0} 封、收回 {1} 封 · 還在等 {2} 封', Number(a.sent) || 0, Number(a.replied) || 0, Number(a.waiting) || 0))}</p>`;
      }
      h += longRunHtml(b.id, !!b.unlimited, b.paused, dis);
      h += `<button type="button" class="bc-sm" data-bc="check" data-bcid="${esc(b.id)}"${dis}>${esc(S.busy === 'check:' + b.id ? t('測試中…') : t('測一下'))}</button>`;
      const r = S.check[b.id];
      if (r && Array.isArray(r.steps)) {
        h += `<p class="bc-line ${r.ok ? 'ok' : 'bc-msg'}">${esc(T(r.line))}</p><ol class="bc-steps">` + r.steps.map((s) => {
          const [m, c] = STATE[s.state] || STATE.not_run;
          return `<li class="${c}"><span>${m}</span> ${esc(T(s.title))}:${esc(T(s.say))}</li>`;
        }).join('') + '</ol>';
      }
      return h + '</div>';
    }

    function museHtml(tab) {
      const m = tab.muse || {}, dis = S.busy ? ' disabled' : '', v = (S.st.settings && S.st.settings.values) || {};
      const L = S.st.local || {};
      let h = `<div class="bc-bot" data-bcbot="muse"><div class="bc-line"><b>${esc(tab.title)}</b><span class="bc-st dim">${esc(t('還沒接上(等 Muse 規格書)'))}</span></div>`;
      h += `<p class="bc-dim">${esc(t('送法:{0}。在共同對話 @Muse 時，aibd 把信放進本機資料夾裡這一席的 inbox(只有你讀得到),Muse 大約每分鐘看一次、從 outbox 回到同一串。不用網址、模型或金鑰。', T(m.via_title || '本機資料夾')))}</p>`;
      if (L.available === false) h += `<p class="bc-gate" role="status">${esc(t('第二大腦還沒設資料夾：先到「第二大腦」外掛設好，Muse 才有地方收信。'))}</p>`;
      h += `<p class="bc-line">${esc(t('座位代號:'))}<span class="bc-st ${m.seat_ok ? 'ok' : 'dim'}">${esc(t(m.seat ? (m.seat_ok ? '已設好' : '格式不對') : '還沒填'))}</span><small class="bc-dim">${esc(m.cap_now == null ? t('這一小時已送 {0} 封，長時間不限制開著', Number(m.sent_last_hour) || 0) : t('這一小時已送 {0} 封，上限 {1} 封(取這裡的設定和內建上限 {2} 封中較小的)', Number(m.sent_last_hour) || 0, Number(m.cap_now) || 30, Number(m.table_per_hour) || 60))}</small></p>`;
      h += '<div class="bc-form">' + MUSE_FIELDS.map(([k, label, type]) => {
        const cur = k in S.form ? S.form[k] : v[k] == null ? '' : v[k];
        return `<label class="bc-lab">${esc(t(label))}<input class="bc-in" type="${type}" spellcheck="false" data-bcf="${k}" value="${esc(cur)}"${dis}></label>`;
      }).join('') + `<button type="button" class="bc-sm" data-bc="muse"${dis}>${esc(S.busy === 'muse' ? t('存檔中…') : t('存 Muse 設定'))}</button></div>`;
      h += longRunHtml('musebot', !!m.unlimited, m.paused, dis);
      const p = Array.isArray(m.spec_pending) ? m.spec_pending : [];
      if (p.length) h += `<p class="bc-dim">${esc(t('等 Muse 規格書再接上的部分:{0}。', p.map(T).join(t('、'))))}</p>`;
      return h + '</div>';
    }

    function tabsHtml() {
      const tabs = tabsOf();
      if (!tabs.some((x) => x.brand === S.tab) && tabs.length) S.tab = tabs[0].brand;
      let h = '<div class="bc-tabs" role="tablist">' + tabs.map((x) => `<button type="button" role="tab" data-bctab="${esc(x.brand)}" aria-selected="${x.brand === S.tab}"${greyTab(x) ? ' class="bc-grey" aria-disabled="true"' : ''}>${esc(x.title)}</button>`).join('') + '</div>';
      const tab = tabs.find((x) => x.brand === S.tab);
      h += `<div class="bc-pane${tab && greyTab(tab) ? ' bc-grey' : ''}" role="tabpanel">`;
      if (!tab) h += '<p class="bc-dim">—</p>';
      else if (tab.muse) h += museHtml(tab);
      else if (tab.soon) h += `<p class="bc-dim">${esc(t('{0} 還沒開放，之後接上會出現在這裡。', tab.title))}</p>`;
      else h += tab.bots.map((b) => botHtml(b, !ready(b.id))).join('');
      return h + '</div>';
    }

    function paint() {
      if (dead) return;
      let h = '<div class="bc">';
      if (S.err) h += `<p class="bc-bad">${esc(S.err)}</p>`;
      else if (!S.st) h += `<p class="bc-dim">${esc(t('讀取中…'))}</p>`;
      else h += sharedHtml() + tabsHtml();
      if (S.msg) h += `<p class="bc-msg" role="alert">${esc(S.msg)}</p>`;
      el.innerHTML = h + '</div>';
    }

    async function status() {
      try { const r = await ctx.act('bot_connect_status', {}); S.st = r && r.shared && Array.isArray(r.tabs) ? r : null; S.err = S.st ? '' : t('讀不到 BOT 串接的狀態'); }
      catch (e) { S.st = null; S.err = old(e) ? t('這個功能還沒接上') : said(e); }
      paint();
    }

    async function run(busy, fn) {
      if (S.busy) return;
      S.busy = busy; S.msg = ''; paint();
      try { await fn(); } catch (e) { S.msg = said(e); }
      S.busy = ''; paint();
    }

    function saveShared(list, busy) {
      return run(busy || 'save', async () => {
        const v = (S.st.settings && S.st.settings.values) || {}, patch = {};
        for (const [k, , type] of list || FIELDS) {
          if (!(k in S.form)) continue;
          const raw = String(S.form[k]).trim(), val = type === 'number' ? (raw === '' ? null : Number(raw)) : raw;
          if (val !== v[k]) patch[k] = val;
        }
        if (!Object.keys(patch).length) { S.msg = t('沒有改動'); return; }
        try { await ctx.act('plugin_settings_set', { id: ID, expected_revision: S.st.settings.revision, patch }); for (const k of Object.keys(patch)) delete S.form[k]; S.msg = busy === 'muse' ? t('Muse 設定已存') : t('共用設定已存'); }
        finally { await status(); }
      });
    }

    function longRun(bot, on) {
      return run('long:' + bot, async () => {
        const v = (S.st.settings && S.st.settings.values) || {}, l = onList(v).filter((w) => w !== bot);
        if (on) l.push(bot);
        try { await ctx.act('plugin_settings_set', { id: ID, expected_revision: S.st.settings.revision, patch: { unlimited_bots: l.join(',') } }); S.msg = on ? t('長時間不限制已打開') : t('長時間不限制已關掉'); }
        finally { await status(); }
      });
    }

    function keySet(bot) {
      const inp = el.querySelector(`[data-bckey="${bot}"]`), key = inp ? String(inp.value || '').trim() : '';
      if (inp) inp.value = '';
      if (!key) { S.msg = t('先貼上 API 金鑰'); paint(); return undefined; }
      return run('key:' + bot, async () => { await ctx.act('bot_key_set', { bot, key }); S.msg = t('金鑰已存'); await status(); });
    }

    function apiSet(bot) {
      const pick = (k) => { const i = el.querySelector(`[data-bcapi="${k}"][data-bcid="${bot}"]`); return i ? String(i.value || '').trim() : ''; };
      const base_url = pick('base_url'), model = pick('model');
      if (!base_url || !model) { S.msg = t('網址和模型都要填'); paint(); return undefined; }
      return run('api:' + bot, async () => { await ctx.act('bot_api_set', { bot, base_url, model }); delete S.api[bot]; S.msg = t('網址與模型已存'); await status(); });
    }

    function codexSet(bot) {
      const pick = (k) => { const i = el.querySelector(`[data-bccodex="${k}"][data-bcid="${bot}"]`); return i ? String(i.value || '').trim() : ''; };
      const endpoint = pick('endpoint'), thread_id = pick('thread_id');
      if (!endpoint || !thread_id) { S.msg = t('位址和對話編號都要填'); paint(); return undefined; }
      return run('codex:' + bot, async () => { await ctx.act('bot_codex_set', { bot, endpoint, thread_id }); delete S.codex[bot]; S.msg = t('位址與對話已存'); await status(); });
    }

    const click = (e) => {
      const b = e.target.closest && e.target.closest('[data-bc],[data-bctab]'); if (!b || b.disabled) return;
      e.preventDefault();
      if (b.hasAttribute('data-bctab')) { S.tab = b.getAttribute('data-bctab'); paint(); return; }
      const k = b.getAttribute('data-bc'), bot = b.getAttribute('data-bcid');
      if (k === 'save') saveShared(FIELDS, 'save');
      else if (k === 'muse' && ready(bot)) saveShared(MUSE_FIELDS, 'muse');
      else if (k === 'long' && ready(bot)) longRun(bot, !!b.checked);
      else if (k === 'resume' && ready(bot)) { const seat = b.getAttribute('data-bcseat'); run('resume:' + seat, async () => { await ctx.act('bot_resume', { seat }); S.msg = t('已繼續'); await status(); }); }
      else if (k === 'key' && ready(bot)) keySet(bot);
      else if (k === 'api' && ready(bot)) apiSet(bot);
      else if (k === 'codex' && ready(bot)) codexSet(bot);
      else if (k === 'forget' && ready(bot)) run('forget:' + bot, async () => { await ctx.act('bot_key_forget', { bot }); S.msg = t('金鑰已刪掉'); await status(); });
      else if (k === 'check' && ready(bot)) run('check:' + bot, async () => { S.check[bot] = await ctx.act('bot_check', { bot }); });
    };
    const input = (e) => {
      const t = e.target; if (!t || !t.getAttribute) return;
      if (t.getAttribute('data-bcf')) S.form[t.getAttribute('data-bcf')] = t.value;
      const k = t.getAttribute('data-bcapi'), id = t.getAttribute('data-bcid');
      if (k && id) (S.api[id] = S.api[id] || {})[k] = t.value;
      const c = t.getAttribute('data-bccodex');
      if (c && id) (S.codex[id] = S.codex[id] || {})[c] = t.value;
    };
    el.addEventListener('click', click); el.addEventListener('input', input);
    paint(); status();
    return () => { dead = true; el.removeEventListener('click', click); el.removeEventListener('input', input); };
  }

  C.reg({
    id: ID, slot: 'card', title: 'BOT 串接',
    permissions: { acts: ['bot_connect_status', 'plugin_settings_set', 'bot_key_set', 'bot_key_forget', 'bot_check', 'bot_api_set', 'bot_resume', 'bot_codex_set'] },
    mount,
  });
})();
