# 交接：專案流程和排程（12-23 01:50，台北時間）

給下一位接手的人或 AI。這幾條都還在開發，沒有合回，也還沒有給人裝。

## 目標
- 專案流程（外掛 `ai-dev-flow`）：保留原本所有流程和動態頁面，從討論能一路走到驗收，不卡住。
- 排程（新外掛「AIB 排程」`aib-schedule`）：看得到、加得了、停得掉；沒做成不會寫成已送出。
- 兩個都是外掛，預設關。關著就不出現、不送、不叫、不寫檔；再打開時，關著的那段不補。
- 判斷都在 Rust，頁面只顯示。要能在 macOS、Windows、Linux 用；不加外部套件，不加新的 Python。

## 分支（底都是 68167a1f2823292ea7acaaa8d7278bca0df49e15，沒有 PR）
| 分支 | 內容 |
|---|---|
| `claude/wip-flow-fix-1223` | 流程走不通的地方 |
| `claude/wip-flow-r40-1223` | 新畫面六站，疊在「流程修正」加「開工前試跑」上 |
| `claude/wip-sandbox-check-1223` | 開工前先試跑測試要用的程式，疊在第一條 |
| `claude/wip-schedule-1223` | 排程 |

### 接手看這一條就好：`claude/wip-flow-chain-1223`
- 上面四條已經照「流程修正 → 開工前試跑 → 新畫面 → 排程」合成這一條，共 22 個提交，最後是 `d7b5eb181cc055ed98704e9517cc445ba61dfada`。內容比四條舊分支新，舊四條留作備份。
- 用 `git bisect` 要跳過第 13、14 個提交（`c9d04ec5`、`cdffb9fe`）：這兩個單獨編正式版會不過，到第 15 個才好。
- 合好後只跑過相關的測試和頁面檢查；整份測試、整份刀還沒在這一條上跑。

以後再接新的改動時，會撞的檔：`dev-flow.js`、`dev-flow-summary.js`、`dev_flow_api.rs`、`dev_flow_talk.rs`、`dev-flow-api.md`、`ws-static.test.cjs`、`GLOSSARY-aib2.json`、`plugins_page.rs`、`timers.rs`、`lib.rs`。

## 為什麼這樣做
- **關席會關錯人**：面板的鈕抄自「對話開著的那一位」，不是面板上的那一位。現在兩邊不同時只留「切到這一位」，送出前再問一次。第一份修正單獨用會誰都關不掉，要連後面那份一起。
- **AI 拆出來的任務收不到信**：寄信只認手做項目的編號。現在兩種都認，形狀仍然固定。
- **沒送到不等於送到**：第一次沒送成的信，下次不能被當成已送。真的送到的不寄第二次。
- **舊信不自動補寄**：外掛關過、或專案超過一天沒動靜的，放「等你」，人按了才寄，免得舊專案的 AI 自己動起來。
- **不替人選 AI**：新畫面只會自動用「剛在這裡請來的那一位」，不碰別的、正在做事的 AI。停著的照實標出來。
- **排程的「打進去」和「做完」分開記**，先寫進硬碟才打字，所以重開不會送兩次。錯過的只補最新一次。時間照主機時鐘；同一天只跑一次，夏令時間、換時區都一樣。額度用完先等，恢復後送一次。
- **開工前試跑只是提醒**：不算測試紀錄，沒有放鬆沙盒。

## 怎麼編、怎麼測
```
CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 cargo test -p aibd --locked --lib -- dev_flow
cargo test -p aibd --locked --lib -- seat_tick seat_wake seat_remind plugins_page timers
cargo test -p aibd --locked --test seat_tick --test seat_tick_rounds --test host_seat_person_only
node apps/web/test/ws-static.test.cjs
node apps/web/test/r40-flow-live.test.cjs
cargo run -q -p aib-xtask -- knife-anchors
```
刀在 `crates/aibd/knives/`，這次新加的檔名有 `1223` 或 `seat-tick-when`、`seat-wake`。16 GB 記憶體的機器一次只編一份 aibd。

## 踩過的坑
- 測試不要用手寫的項目編號，要從真的拆解走起，不然抓不到寄信那個錯。
- 不要用假的 `load()` 測關席；要用真的 `r40-stop.js` 和 `r40-seat.js` 一起跑。
- 不要只用空資料夾走流程。要有「已經有人格卡、有 AI 在跑、也有停著的」這一種。
- 頁面的字，四種語言要和 `GLOSSARY-aib2.json` 一模一樣。
- 加一個新動作，要登記的地方不只一處：`dev_flow_api.rs`、`dev_flow_read.rs`、`seat_input.rs`、文件的表，還有頁面測試的表；數量要一起加。
- 改到刀對照的那一句，刀要在同一個提交一起改。
- 改 `Cargo.lock`、`aib-login-ticket`、`aib-cloud`、`aib-cloud-host` 會叫出雲端跑刀。

## 還沒驗證的
- 沒有任何一項在真的 Mac 或 Windows 上看過；新畫面沒有在真的瀏覽器看過，手機寬、淺色、動畫都沒看。
- 真的指紋、真的 AI 收整理和審查、真的額度用完再恢復、真的睡著再醒，都沒走過。
- 沙盒裡的 AI 有時跑不起 node，原因還沒證實。
- Linux 還沒有本人確認的方法，所以要本人確認的步驟會照實說「這裡不能確認」。
- 整份單元測試在雲端有 9 個失敗，看起來是環境（沒有 ssh、用 root 跑、git 設定），沒有碰到這次改的檔。
- 刀還在分批跑。

## 還在修
- 流程：後端真的擋下不能收、不能審的 AI；自動請兩位審查；下一步更好找。
- 新畫面：照複核意見改完後，要再完整走一次。
- 排程：畫面自己更新、等待和失敗分開顯示、改時間後留住紀錄、單一排程暫停。

## 接手第一步
```
git fetch origin claude/wip-flow-chain-1223 && git checkout -b my-work FETCH_HEAD
node apps/web/test/ws-static.test.cjs
```
