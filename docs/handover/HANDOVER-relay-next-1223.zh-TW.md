# 帳號登入接力：換到下一版怎麼接手（12-23 15:16，台北時間）

狀態：開發中。preview.27 已定稿，這條分支是下一版可以公開的部分。還沒公開的工作不寫在這裡，由內部交接。

## 目標
aib 裡的席，帳號額滿或被拒時，自己換到同一品牌的下一個帳號，接著原本的事做。人也可以自己換、排順序、停用某個帳號。有設上限的 API Key 才會自動用；讀不到就說「不知道」，不當成沒有。

## 程式在哪
| 分支 | 提交 | 說明 |
|---|---|---|
| `claude/relay-auto-continue-1222-final`（草稿 PR #1038） | `68167a1f2823292ea7acaaa8d7278bca0df49e15` | preview.27 最後提交。不改、不要再推 |
| `claude/wip-relay-1223`（這條，沒有 PR） | 程式到 `16ad2e335023e8ec731189078374202254b988a4` | 接在 27 後面，一件一個提交；再上面只有這份說明 |
| `claude/handover-relay-preview27` | `767ff53c812cb1e78d39b6ce0e9d3eb756b4806a` | 27 的完整交接 |

這條分支沒有 PR，推文件不會叫起測試或跑刀。

## 這條分支比 27 多了什麼
1. `owner_batch`：每一項在自己的工作裡收，不再疊兩層堆疊（測試用的編法在 Windows 會爆的那個）。
2. Codex 換帳號後的「接著做」：`account_relay.rs` 的 `first_line_typed`，席還在開就再試，最多 30 秒，只送成一次。
3. 截圖鈕那把刀改成紅在對的原因。
4. 讀這段程式的檢查、計時器說明頁，和 Claude 席離開帳號的另外幾種情況（流程測試 `relay_other_ways`）。
5. `codex_goes_on` 不再靠哪一席先換。

## 主要的檔（crates/aibd/src/）
`account_relay.rs` 帳號本、什麼時候換、換到哪；`relay_wait.rs` 為什麼還在等；`revive.rs` 停了再開；`seat_brand.rs` 換品牌；`provider_login.rs` 登入；`account_usage.rs` 額度；`owner_ok.rs`、`owner_batch.rs` 指紋。頁面：`apps/web/dist/r40/r40-relay.js`、`r40-acct.js`。
先讀 `docs/DEV-RULES.zh-TW.md`，特別是 R17（登入、憑證、權限要另外做安全審查）、R27（測試不碰真的帳號）、R49（改權限前列出所有入口）。

## 怎麼編、怎麼測
```
HOME=$(mktemp -d) CARGO_INCREMENTAL=0 cargo test --locked -p aibd --lib account_relay::
HOME=$(mktemp -d) cargo test --locked -p aibd --test relay_other_ways
HOME=$(mktemp -d) cargo test --locked -p aibd --test codex_goes_on
cargo clippy --locked -p aibd --all-targets -- -D warnings
```
- 家目錄一定要用空的（換了 HOME，要先把 `RUSTUP_HOME`、`CARGO_HOME` 指回原本的地方）。不要跑整個工作區。
- 改了程式，除了切新刀，**所有舊刀要換的字也都要還剛好出現一次**，不然那把刀等於沒了。
- 跑刀要分組，一次全跑會撞到時間上限。同一台機器一次只跑一份。

## 踩過的坑
- 兩個工作夾共用同一個編譯輸出夾，cargo 會拿錯別人編好的。各用各的。
- 測試資料夾的路徑裡有「claude」，有些測試會紅。
- 在樹裡放臨時測試檔，`page_static` 會紅；用完馬上拿掉。
- 有些測試直接讀原始碼裡的字，換寫法前先搜。
- 頁面只和假的後端測過不算數：假後端給狀態的順序可能和真的不同。要和真的 aibd 跑一次。
- 指紋的單子用掉以後，狀態馬上就讀成過期。看到過期，要再查那件事做成了沒。
- 「換過去了」不等於「有接著做」：要數那句話收到幾次。
- 等席停、等席開都要在同一把鎖（`revive::hold`）裡，拿到鎖以後再讀一次席的狀態。

## 還沒驗的
- 27：真的 Windows 沒測完（7,742 項過、0 項不過，之後 158 個測試檔沒跑）；草稿 PR 的 Mac 那格不會真的跑。
- 這條分支：只在雲端 Linux 跑過。真的 Mac、真的 Windows、真的五家 AI、真的帳號都沒跑。
- 額度回來時送的那句（`resume_freed`）還是只試一次，風險小。

## 下一個人的第一步
1. `git fetch origin claude/wip-relay-1223`，看這份說明和下面 5 個提交。
2. 用空的家目錄跑上面四行。
3. 再問內部交接要最新的底和還沒公開的部分。**不要直接在這條上開 PR 或合併。**
