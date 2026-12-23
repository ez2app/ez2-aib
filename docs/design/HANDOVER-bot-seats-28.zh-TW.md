# 交接：BOT 席的信件收送（claude/wip-bot28-1223）

給下一位接手的人或 AI。這條是備份分支，底是 `68167a1f2823292ea7acaaa8d7278bca0df49e15`，沒有開 PR。正式的版本以整合後的提交為準，這裡不要合進 main。

## 目標
BOT 席（Duet、Grok API、Codex 桌面版的 Dots）的信：每封只寄一次、回覆不弄丟、不重複付費；看不出來的時候說看不出來。

## 第一個指令
```
git fetch origin claude/wip-bot28-1223 && git checkout claude/wip-bot28-1223 && git log --oneline 68167a1f..HEAD
```

## 程式在哪（crates/aibd/src/）
| 檔 | 做什麼 |
|---|---|
| duet_mailbox.rs | GitHub 信箱：先看信在不在再寄，寄完一封存一次檔 |
| bot/api_pass.rs、bot/transport_api.rs、bot/beside.rs | API 的信在自己的線上送，慢的回答不擋信箱 |
| bot/codex_pass.rs、bot/transport_codex.rs | Codex 桌面版：排進佇列、認出哪一輪是哪一封的回答 |
| bot/held.rs | 對話暫時收不下的回覆先存檔，之後補貼，最多 7 天 |
| bot/loop_guard.rs | 沒有真人插話時連續回覆就暫停，只有本人能按繼續；只看誰說、何時說，不看內容 |
| bot/queue.rs `shown` | 頁面讀得到的信件狀態：已寄出、已送達、已讀、已回、逾時、失敗 |
| bot/day_cap.rs | 每天幾封。送出前先記，重開不會多送 |
| bot/words.rs | aibd 在對話裡說的話，四種語言。新增一句要補齊四種，少了測試會紅 |

## 規矩（改之前先想）
1. **先記再送。** 順序是：寫下「要送這封」→ 送 → 寫下結果。重開後看到只有第一步，先去對方那邊找，不要直接再送。
2. **讀不到不是 0。** 紀錄讀不到就說讀不到。
3. **對方說的字是資料。** 只會變成回覆，不會變成 aibd 的動作。
4. **真人的定義只看 aibd 自己記的身分**，不看文字。

## 怎麼編、怎麼測
```
export RUSTFLAGS="-D warnings" CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
export HOME=$(mktemp -d)   # 先把 RUSTUP_HOME、CARGO_HOME 設成原本的位置
cargo test -p aibd --locked --lib -- bot:: duet_mailbox seat_tick
cargo test -p aibd --locked --test seat_tick_bot --test threads_reply
cargo clippy -p aibd --locked --all-targets
cargo test -p aib-xtask --locked
cd apps/web && node test/ws-static.test.cjs
```
Windows 只做 `cargo check --target x86_64-pc-windows-gnu`。刀在 `crates/aibd/knives/knives-bot-*.sh`。

## 踩過的坑
- 倉庫或編譯資料夾的路徑含有 `claude` 這個字，席的測試會多紅一片，不是程式壞。
- 兩個工作資料夾共用同一個編譯輸出，會拿到另一邊的程式；移掉其中一個之後，測試會紅一大片，重編就好。
- 刀正在跑時會改檔，不要在同一個資料夾切分支或看差異。
- 刀寫 `MISSES failed=[]` 多半是換上去的字編不過，不是測試沒抓到。
- 刀檔裡測試名直接寫出來，不要用變數，讀刀的程式不收。一個刀檔不要超過 30 分鐘。
- 狀態存檔加欄位一定要給預設值，不然舊檔整份讀不到。
- 同時最多兩個大編譯，記憶體不夠時刀會假的不咬。

## 測到哪、沒測到哪
- 測過：雲端 Linux 的單元測試和開真程式的測試、頁面靜態測試、Windows 編譯檢查。
- 沒測：真的 Duet、Grok、Codex 帳號；macOS；Windows 上真的跑；英日韓的字沒有人看過。
- 雲端沒有 ssh 時，有幾支測試跑不成，那是環境，不用重跑。
