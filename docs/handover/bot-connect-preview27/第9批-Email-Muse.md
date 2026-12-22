> **進度版，公開摘要；完整版在專案內。**（2026-12-22）

# 第 9 批（Email、Muse、本機資料夾、上限、迴圈偵測）交接補充
分支 claude/bot-batch9-email-muse，唯一提交 d31f916（基底 db64b3f），draft PR #1031，已併入整合 #1035。
這裡只寫 PR 說明看不出來的。PR 合進 #1035 之後被整合線改過的地方（例如 12/22 的「迴圈偵測也算一般 AI 席」）不在我手上，細節不確定，以 #1035 為準。

## 1. 為什麼這樣設計
- 寄件信箱只存地址（bot/email.rs 的 addr_ok）：寄件信箱由維護者自己建，帳號密碼不進程式、設定或聊天。Email 送信本身沒做，要等決定寄信方式和密碼怎麼存。
- 本機資料夾當預設（維護者 12-20 指出 Muse 能直接讀本機的 aib，不必經過郵件）：不出這台電腦、不用網址或金鑰。資料夾預設用第二大腦的位置（registry::brain_root），自訂路徑沿用第二大腦庫的位置規則（brain_lib::in_range、walked），沒有另外發明一套。
- 每席一個資料夾 aib-bots/<seat id>/inbox|outbox：用 seat id 當資料夾名，因為 seat_id_ok 能嚴格限制字元。inbox 是給 bot 的信，outbox 是 bot 的回覆，從 bot 的角度命名。
- 上限：維護者 12-20 要求 aib 有原生上限，也要有長時間不限制的方法。原生上限取能力表和外掛頁設定中較小的（long_run::native_cap），外掛頁只能往下調。Muse 的能力表值先暫定 60（local_folder::TABLE_PER_HOUR），等第 6 批的能力表有每小時欄位再改。
- 長時間不限制：每個 bot 一個開關，存在共用設定 unlimited_bots（逗號清單）。只解除每小時上限，每分鐘上限照擋。
- 迴圈偵測（bot/loop_guard.rs）：只看誰說話、什麼時候說，不看內容，bot 騙不過去。暫停後只有人按「繼續」（act bot_resume）才恢復。
- 外掛頁沿用 connect.rs 的 status 加欄位做法（add_muse、add_long_run、add_local 各自一個純函式，好測）。

## 2. 試過又放棄的做法
- 「檔案信箱」：寫進 Muse 自己的 bridge inbox，而且 aib 不建資料夾。12-20 改成本機資料夾之後放棄，模組從 file_mailbox.rs 改名為 local_folder.rs。
- 回覆只靠帳本防重複：帳本有上限（KEYS_KEPT=500），太舊的會再被讀到，所以改成先把回覆搬到 outbox/.aib-read 再讀，帳本只當第二道防線。
- 每個 bot 一個布林設定欄位（unlimited_xxx）：bot 一多欄位就要一直加，改成一格逗號清單。
- 把能力表改法直接寫進 caps.rs：那是第 6 批的檔，改成另外送修補。

## 3. 規格檢查和測試找到的問題（都修在 d31f916，推送前就修好了）
- R25 失敗就關：帳本（bot-file-mailbox.json）和暫停檔（bot-paused.json）原本讀不懂就當作空的。改成帳本讀不懂就不送（Ledger::load 回 Err），暫停檔讀不懂就一律當暫停（Paused.broken）。
- R29 未知欄位：bot_resume 的請求原本沒擋多帶的欄位，改用 ResumeBody 加 deny_unknown_fields（connect.rs）。
- clippy：manual_contains（local_folder.rs 的 Ledger::taken）。
- CI 在 d31f916 上的紅燈，跟基底 db64b3f 名稱一樣、一樣紅。Windows 兩邊都是同 3 項舊測試失敗，新加的 23 項在 Windows 全過，包含權限檢查。已在 PR 留言。

## 4. 沒驗的、已知限制、踩過的坑
- 沒驗：真的在 Mac 或 Windows 打開頁面看，以及跟 Muse 實際收發。Windows 只有 CI 單元測試，沒有實機操作。
- R22：頁面字只有中文。R23：暫停清單顯示 seat id，不是席位名稱。R26：沒加刀測試。
- 暫停檔讀不懂時，頁面看不出「全部暫停」的原因（add_long_run 沒帶 broken 旗標）。
- Muse 的 bot 代號 "musebot" 是暫定的。
- 坑：雲端機器跑全套測試時磁碟滿了，改用 CARGO_PROFILE_DEV_DEBUG=0、CARGO_INCREMENTAL=0。
- 坑：雲端環境沒有 ssh、ssh-keygen，git 被包一層、又以 root 執行，約 12 項 aibd 測試會失敗。在基底跑一樣失敗，屬環境問題，不要重跑。
- 坑：perm_raise_fails 這項測試在雲端會卡住。
- Muse 的規格書到了以後要補：
  - local_folder.rs 的 letter_body：目前一律回 SpecPending。補信件格式、檔名、冪等鍵，send_one 的 key、name 從這裡來。
  - take_replies：目前只把位元組交出去，要補回覆的解析、怎麼對回原本那一串、分區（看規格書是否用 inbox 和 outbox 底下的子資料夾）。
  - 核准配對：muse_seat 座位代號目前只存、只驗格式，規格書會說它怎麼用。
  - PENDING_SPEC 清單要隨之刪除，Via::LocalFolder 的 carried() 也要加回。carried() 在 caps.rs，屬第 6 批或整合線。
  - 1.x 的參考實作：aib/src/cockpit/musebot_mailbox.py（第 8 批提供的線索，我沒讀，內容不確定）。

## 5. 接手先看哪些檔、跑哪些測試
- 檔：crates/aibd/src/bot/{local_folder,long_run,loop_guard,email,connect}.rs、plugin_settings.rs 的 BOT_CONNECT_FIELDS、apps/web/dist/r40/widgets/bot-connect/bot-connect.js、seat_input.rs 的 bot_resume 兩處。
- 測試：
  - cargo test -p aibd --lib bot::
  - cargo test -p aibd --lib plugin_settings
  - node apps/web/test/ws-static.test.cjs（找 bot_connect_ 開頭的 reason）
  - Windows：cargo check -p aibd --target x86_64-pc-windows-gnu（需要 mingw）
  - 推送前：cargo run -p aib-xtask -- knife-anchors
