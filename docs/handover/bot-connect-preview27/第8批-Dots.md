> **進度版，公開摘要；完整版在專案內。**（2026-12-22）

# 第 8 批 Dots（Codex 桌面版）交接 — 只寫 PR #1032 說明看不出來的

分支 claude/bot-batch-8-dots，提交 08d1351d（基底 db64b3f6）。已併進整合線 #1035。

## 1. 為什麼這樣設計
- 照 1.x aib/src/cockpit/codexbot_bridge.py 的「佇列模式」：只用 thread/queue/add 排信，不 thread/resume、不 turn/start。理由：同一條 Codex 對話只准一個寫入者，搶了桌面版就不能打字；佇列在共用的 ~/.codex，誰持有那條對話誰閒下來就跑。
- 回覆怎麼對回哪封信：App Server 回的 turn 裡看不出 clientUserMessageId 會不會帶回來（不確定），所以用「排進去的文字（trim 後）的 SHA-256」比對 turn 的 userMessage。同字的兩封，最早的信配最早的 turn。
- 已讀 = 那一輪開始（inProgress）；回覆 = 那一輪結束時所有 agentMessage 用空行接起來；interrupted/failed 也算回覆，但改成一行「（aibd 代回）沒跑完」。
- 排著的信存在 <data>/codexbot-codex-state.json（Pending＋Tally），aibd 重開也找得回回覆；Transport::poll() 沒參數，所以 Codex 用 closure 讀這份狀態（codex_pass 持有 Arc<Mutex<State>>，呼叫 transport 時不鎖住）。
- 7 天沒輪到就關掉並在對話說明（GIVE_UP_SECS）。
- 只收本機位址：ws://127.0.0.1|localhost|[::1]:埠，Mac/Linux 另可 unix:///絕對路徑。不做 wss、不走代理。所以外掛頁存位址不需要本人指紋（跟 Grok 換網址不同：這裡不送金鑰）。
- WebSocket 自己寫（bot/ws.rs，含 SHA-1），因為規則不准加套件；base64 用現有的。
- 健康檢查第 2 段 = 真的連上＋initialize＋thread/read(includeTurns:false) 確認對話存在；第 3–5 段讀狀態檔，不送測試信。開席前（not_ready）也會連一次；但 capabilities 頁面列（fill_row）只看設定檔，不連線（避免頁面 GET 卡住）。

## 2. 試過又放棄的
- 原本 brief 要同一條線做第 9 批 Email＋Muse；12:03 分工改了，第 9 批交給別條線，我沒寫任何第 9 批程式。
- Muse 曾被當成 Grok 式 API（網址＋模型＋金鑰），後來更正為「檔案信箱」，那是第 9 批的事。
- 本來打算寫 docs/aibd/BOT-DOTS-TEST.md，怕觸發多語文件規則，改把測法寫在 transport_codex.rs 模組說明和 PR 說明。
- 能力表把 Dots 設 wired、Via::carried 加 CodexDesktop，屬第 6 批的檔，沒改在 #1032，做成補丁交出（見下）。外掛頁卡片屬第 9 批，同樣做成補丁。

## 3. 規格檢查／測試找到的
- 都在同一個提交 08d1351d：clippy 提醒 chunks_exact→as_chunks（ws.rs）、cargo fmt；為 R18 補刀 crates/aibd/knives/knives-bot-dots.sh（DOT1 本機位址、DOT2 accept key、DOT3 UUID、DOT4 拒絕核准請求、DOT0 對照），並為 DOT2 加了測試 a_server_with_the_wrong_accept_key_is_refused。CI 上 bit=4 total=4、對照綠。
- health.rs 既有測試原本斷言 codexbot 是 not_wired，改成「wired 時期待 codex_not_set」兩用。
- 雲端全套：lib 9 項沒過（ssh/git/root），原版一樣；整合 47 項沒過，未與原版逐項對照。CI 25 個紅燈在基底 db64b3f6 是同一組；Windows 3 項在 copilot_box/grok_box/work_folder。已在 PR 留言。
- 全套第一次因硬碟滿（帶除錯資訊每個測試檔約 650 MB×246）連結失敗；改用 CI 同設定 CARGO_PROFILE_DEV_DEBUG=0、CARGO_PROFILE_TEST_DEBUG=0。
- Windows cargo check 需要 mingw（libsqlite3-sys 建置腳本）。

## 4. 沒驗的、限制、坑
- 沒接過真的 Codex 桌面版。協定字眼照 1.x（App Server 0.156.1）：initialize 的 capabilities.experimentalApi=true、thread/queue/add 參數 {threadId, clientUserMessageId, input:[{type:text,text}]}、thread/turns/list {threadId, limit, sortDirection:"desc"} 回 {data:[turn]}、turn.status 值、userMessage.content[].text、agentMessage.text。哪一個若在新版 Codex 變了，最先壞的是 match_turns 找不到那一輪（信排進去了但永遠不回）。
- 不確定：桌面版排進佇列的 userMessage 是否原字保存（若被改寫，指紋對不上）。
- clientUserMessageId 每次隨機 UUID；1.x 也是這樣。
- Windows 不能用 unix socket，只能 ws://127.0.0.1:埠。
- Dots 圖片和檔案不送，只在信尾列檔名。
- 補丁兩份：兩份補丁（能力表、外掛頁），已交第 6、9 批與整合線；是否已套進 #1035 我沒確認（不確定）。沒套的話 Dots 一直是「還沒接上」。
- 真機測法：(1) 開一個和桌面版共用對話的 App Server，例 codex app-server --listen ws://127.0.0.1:<埠>（Mac/Linux 可用 unix:///…/app-server.sock，1.x 的 codexbot_server.py 就這樣開）；(2) 桌面版打開那條對話，複製對話編號 UUID；(3) 外掛頁 BOT 串接→Dots 填位址和編號→「測一下」前兩段要過；(4) 開 Dots 席送一句，桌面那條對話應看到排隊訊息，閒著時跑，回覆一兩輪（計時器約每分鐘）後回到 aib；(5) 關掉 App Server 再送，對話應出現「連不上 Codex 桌面版」並重試 3 次。

## 5. 要改這塊先看
- crates/aibd/src/bot/transport_codex.rs（協定、比對、假 App Server 在 mod fake）
- crates/aibd/src/bot/codex_pass.rs（搬信、狀態檔、健康檢查第 3–5 段）
- crates/aibd/src/bot/ws.rs（WebSocket、SHA-1、位址檢查）
- crates/aibd/src/bot/connect_codex.rs（bot_codex_set）
- 掛點：duet_mailbox.rs start() 裡 codex_pass::tick 那段；api_pass.rs not_ready_for/fill_rows；health.rs of_bot 與 say 的 fallback；seats.rs mailbox_off 字。
- 測試：cargo test -p aibd --lib bot::ws bot::transport_codex bot::codex_pass bot::connect_codex bot::health；刀：crates/aibd/knives/knives-bot-dots.sh；改到錨點那幾行要同時改刀。
