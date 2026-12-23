# 交接：專案流程和排程（12-23 16:54，台北時間）

給下一位接手的人或 AI。看這一份就能開始，不需要別的資料。程式還沒有合回 `main`，也沒有發布。

## 先抓這一條
- 分支 `claude/pv28-1223`，提交 `61d4a4363be2271ff4d055f26b295475aef1a062`（版本 0.2.0-preview.28）。已經定稿，專案流程和排程都在裡面，也有別條線的改動。
- 這條由整合的那條線管。從它開自己的分支，不要往它推。
- 只想看專案流程和排程的改動，看 `claude/wip-flow-chain-1223`，最後的提交 `492b90263423a19f75393c0bb7db912d1f56b6a8`。起點 `68167a1f2823292ea7acaaa8d7278bca0df49e15`，往後 60 個提交，動到 118 個檔。沒有 PR。它只往後接，不改寫。
- 再下一批改動還沒有可以公開的程式。要接那一批，看專案內部的交接檔。
- 這份文件在 `claude/wip-flow-fix-1223`，不在上面兩條。

舊的四條留作備份，內容都已經在上面兩條，而且比較舊，不用看：

| 分支 | 內容 |
|---|---|
| `claude/wip-flow-fix-1223` | 流程走不通的地方，和這份交接 |
| `claude/wip-flow-r40-1223` | 新畫面六站 |
| `claude/wip-sandbox-check-1223` | 開工前先試跑測試要用的程式 |
| `claude/wip-schedule-1223` | 排程 |

## 目標
- **專案流程**（外掛 `ai-dev-flow`）：從討論一路走到驗收，不卡住。保留原本所有流程和動態頁面。
- **排程**（外掛「AIB 排程」`aib-schedule`）：看得到、加得了、停得掉。沒做成的不會寫成已送出。
- 兩個都是外掛，預設關。關著就不出現、不送、不叫、不寫檔。再打開時，關著的那段不補。
- 判斷都在 Rust，頁面只顯示。要能在 macOS、Windows、Linux 用。不加外部套件，不加新的 Python。

## 現在走到哪
- **專案流程**：在 Linux 上用替身 AI，能自動從第一句話走到完成。走法在 `crates/aibd/tests/dev_flow_whole.rs`。
- 按一次「同意，開始做」，aibd 就把寫的和兩位審查都開好、任務派下去。中途關掉頁面也會做完，再按一次只補缺的。
- AI 停著、收起來、在排隊、沒有工具，畫面都會說，也有路可以換人或再啟動。
- **排程**：可以每隔一段時間，或每天、每週幾點。錯過的補最近一次。單一排程可以先停。
- 外掛關著時，流程的信一封都不寄。打開後不自動補寄，等人決定。

### 裝上去會看到的改變
- 舊的排程會先停著，本人看過、按「全部繼續」才會送。
- 以前驗收過、還沒合回的任務，會重新出現在「等你」。那是真的還沒合回。
- 專案設了用量上限就真的會擋。以前用量一直寫 0，上限等於沒有。

## 主要的檔
| 檔 | 做什麼 |
|---|---|
| `crates/aibd/src/dev_flow_next.rs` | 這個專案下一步是什麼 |
| `crates/aibd/src/dev_flow_crew.rs`、`dev_flow_team_open.rs` | 組隊的每一位開好了沒、一次開好整隊 |
| `crates/aibd/src/dev_flow_desk.rs`、`seat_send.rs` | 叫 AI 的信怎麼寄 |
| `crates/aibd/src/dev_flow_try.rs` | 開工前試跑測試要用的程式 |
| `crates/aibd/src/seat_tick.rs`、`seat_tick_when.rs` | 排程，和什麼時候該送 |
| `crates/aibd/src/seat_wake.rs` | 固定時間叫醒，錯過只補一次 |
| `apps/web/dist/dev-flow*.js` | 流程的舊畫面 |
| `apps/web/dist/r40/r40-flow-live.js`、`r40-sched.js` | 新畫面的流程和排程 |
| `crates/aibd/docs/dev-flow-api.md` | 流程的動作和回答 |

## 為什麼這樣做
- **關席會關錯人**：面板的鈕抄自「對話開著的那一位」，不是面板上的那一位。現在兩邊不同時只留「切到這一位」，送出前再問一次。
- **AI 拆出來的任務收不到信**：寄信只認手做項目的編號。現在兩種都認，形狀仍然固定。
- **沒送到不等於送到**：第一次沒送成的信，下次不能當成已送。真的送到的不寄第二次。
- **舊信不自動補寄**：外掛關過、或專案超過一天沒動靜的，放「等你」，人按了才寄，免得舊專案的 AI 自己動起來。
- **每一格組員有自己的鑰匙**：用「誰先被指派」認人會認錯，也會重複開。現在 aibd 用自己的開席紀錄認。
- **排程的「打進去」和「做完」分開記**，先寫進硬碟才打字，所以重開不會送兩次。
- **排程的時間照主機時鐘**：同一天只跑一次，夏令時間、換時區都一樣。
- **開工前試跑只是提醒**：不算測試紀錄，沒有放鬆沙盒。

## 怎麼編、怎麼測
需要 Rust、node 和 git。從倉根跑：
```
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
cargo test -p aibd --locked --lib -- dev_flow
cargo test -p aibd --locked --lib -- seat_tick seat_wake seat_remind seat_send plugins_page timers
cargo test -p aibd --locked --test dev_flow_whole
cargo test -p aibd --locked --test seat_tick --test seat_tick_rounds --test seat_tick_bot --test seat_tick_bot_paused
cargo test -p aibd --locked --test page_static --test page_flow_live --test host_seat_person_only
cargo test -p aib-xtask --locked
cargo clippy -p aibd -p aib-store -p aib-core --locked --all-targets -- -D warnings
node apps/web/test/ws-static.test.cjs
node apps/web/test/r40-flow-live.test.cjs
cargo run -q -p aib-xtask -- knife-anchors
```
16 GB 記憶體的機器一次只編一份 aibd。

在 `492b9026` 上的結果（Linux，合進定稿以前）：
- 流程、席位、寄信、排程這些後端測試 1296 過、0 紅、3 略過。
- `aib-xtask` 260 過、0 紅。自動走完整流程過。頁面檢查 10358 項過。clippy 乾淨。
- 刀的切點 19641 把，0 個對不上。

## 刀怎麼分組跑
刀是「故意改壞一行，測試一定要變紅」，在 `crates/aibd/knives/`，規矩看 `docs/DEV-RULES.md`。我們的分法是：每一組估時間在 3 小時內，超過 30 分鐘的刀檔拆開跑。沒跑到的刀要列出來，不能當成過了。

在 `492b9026` 上新加或改過的刀和量到的時間（Linux，每台機器會不同）：

| 組 | 刀檔 | 約 |
|---|---|---|
| 一（73 把） | `summary` 25 把 45 分、`next` 24 把 28 分、`draft`、`split`、`custom`、`rules-told` | 1 小時 36 分 |
| 二（202 把） | `letters` 55 把 39 分、`try`、`try-run`、`off`、`usage-line`、`whole`、`pages`、`four`、`team`、`r40-flow-live`、`r40-seat-own`、`08-seat-send`、`17-page-open` | 1 小時 30 分 |
| 三（104 把） | `knives-seat-tick-when.sh` 59 把約 30 分、`knives-seat-tick.sh` 35 把、`knives-seat-wake.sh` 10 把 | 估 1 小時 |

- 名字省掉了前面的 `knives-dev-flow-` 和後面的編號。`summary`、`letters` 整份跑會超過 30 分鐘，要拆。
- 舊刀檔裡沒有動到的舊刀，這次沒有跑。
- 跑的時候加 `RUSTFLAGS="-D warnings"`。看到「編不過」不能算抓到，那是刀寫壞了。
- 這幾組都抓得到。`492b9026` 上有三把要先改刀才行（`letters` 的 DLT15、`next` 的 NX14、`knives-seat-wake.sh` 的 SW2），程式沒有錯。`claude/pv28-1223` 裡三把都改好了，用那一條就不用再改。
- `knives-seat-wake.sh` 在 `claude/pv28-1223` 裡是 12 把。
- 有些刀檔裡有一把只改註解的對照刀，它要保持綠。

## 踩過的坑
- 測試不要用手寫的項目編號，要從真的拆解走起，不然抓不到寄信那個錯。
- 不要用假的 `load()` 測關席，要用真的 `r40-stop.js` 和 `r40-seat.js` 一起跑。
- 不要只用空資料夾走流程。要有「已經有人格卡、有 AI 在跑、也有停著的」這一種。
- 頁面的字，四種語言要和 `docs/i18n/GLOSSARY-aib2.json` 一模一樣。
- 加一個新動作，要登記的地方不只一處：`dev_flow_api.rs`、`dev_flow_read.rs`、`seat_input.rs`、文件的表，還有頁面測試的表。數量要一起加。
- 改到刀對照的那一句，刀要在同一個提交一起改，再跑 `knife-anchors`。它看得出對不上，看不出編不過。
- 刀檔裡每個函式要自己叫 `scripts/knife.py`。函式叫函式的寫法，檢查工具讀不到。
- 只跑 `cargo test --lib` 會漏掉正式版編不過的錯，要加 `cargo clippy --lib`。
- 測試不能讀 `docs/` 的檔：只改文件時不跑 Rust 測試，`docs_only_ci` 會擋。
- `ws-static` 紅一條就停，後面的都沒跑。修好要整份重跑。
- 編譯和測試不要同時跑好幾份，機器忙會出現假的紅燈。
- 兩份工作樹不要共用同一個 target 資料夾，會拿到舊的編譯結果。
- `r40/shell.js` 和 `r40/flow.js` 是產生的檔，不要直接改。
- 改 `Cargo.lock`、`aib-login-ticket`、`aib-cloud`、`aib-cloud-host` 會叫出雲端的工作。
- `git bisect` 要跳過第 13、14 個提交（`c9d04ec5`、`cdffb9fe`）：這兩個單獨編正式版會不過，到第 15 個才好。

## 還沒驗證的
- 真的 Mac、Windows、瀏覽器、手機寬度都沒看過。
- 真的指紋、真的 AI 收整理和審查、電腦真的睡著再醒，都沒走過。
- 沙盒裡的 AI 有時跑不起 node，原因還沒證實。跑不起來，寫的那位就交不出測試紀錄，流程會停在審成果。
- 所有測試和所有刀，沒有在 `492b9026` 上整份跑過。
- 日文、韓文沒有母語的人看過。
- 用 root 跑、沒有裝 ssh、或 git 被包了一層的機器，會有幾條測試紅，跟這次的改動無關。

## 還沒有的
- 排程的「只做一次」。一位 AI 現在只能有一個排程。
- 收件匣裡「等你看」的信，後端可以放行，頁面還沒有按鈕。
- 單一任務的「組隊」還是由頁面開人再派工，中途關掉頁面最多漏一位。

## 接手第一步
```
git fetch origin claude/pv28-1223 && git checkout -b my-work FETCH_HEAD
git rev-parse HEAD
node apps/web/test/ws-static.test.cjs
cargo test -p aibd --locked --test dev_flow_whole
```
第二行要印出 `61d4a4363be2271ff4d055f26b295475aef1a062`；不一樣就是有人往後接了，先看新的提交。接著到真的瀏覽器走一次六站。
