# 帳號登入接力 preview.27：Windows 沒測完，下一版的修正開工了（12-23 02:00，台北時間）

狀態：開發中（27 的程式已定稿；下一版在寫）。完整說明在旁邊的 HANDOVER-relay-preview27.zh-TW.md。

## 程式在哪
- **27 最後提交**：`68167a1f2823292ea7acaaa8d7278bca0df49e15`，分支 `claude/relay-auto-continue-1222-final`，和草稿 PR #1038 同一個。一個字都不再改，兩條分支都不要再推。
- **下一版的半成品**：分支 `claude/wip-relay-1223`（沒有 PR，不會觸發跑刀），`40a479e80cffcd94b5313fa3f96ae9a516c8790b`，接在 27 最後提交上面，一件一個提交。

## 27 的測試結果
- 真的 Windows：clippy、編譯過；7,742 項過、0 項不過，接著 `owner_batch_collect_all` 堆疊爆掉（只有測試用的編法會，正式版只用到上限的 12%），**後面 158 個測試檔沒跑**。所以是「沒測完」，不是「只有一個紅」。這 158 個在 Linux 都跑過。
- 已知的錯：Codex 額滿後會換到下一個帳號，但「接著做」那句沒送到，席停著等人打字（接力外掛開著才會）。假的 Codex 量過：開起來慢 50 毫秒以上就會丟。
- **Mac 還沒驗**（草稿 PR 的 macOS 格不會真的跑）。

## 下一版已經寫好的
1. `owner_batch`：每一項在自己的工作裡收，不再疊兩層堆疊。
2. Codex「接著做」：`account_relay.rs` 的 `first_line_typed`，席還在開就每 200 毫秒再試，最多 30 秒，只送一次；本人按停、換了場次、有人先說話就不送。測試 `codex_goes_on`，刀 SGO92、SGO93。
3. 新的流程測試 `relay_other_ways`：帳號被停用並勾接續、付款逾期、登出、按「現在就換」後馬上關頁面，席都會自己換過去、同一段對話、那句最多一次。
4. 截圖鈕那把刀紅的原因不對，測試的小環境補好了。

## 怎麼測
- 用空的家目錄：`HOME=$(mktemp -d) EZ2_AIB_HOME=$HOME/aib`。先 `cargo test --locked -p aibd --test <名字> --no-run`，再分開跑。不要跑整個工作區。
- 改了 `account_relay.rs` 要跑：`--lib account_relay::`、`timers::`（計時器說明 `docs/perf/timers.md` 要一起改），和上面兩支流程測試。

## 踩到的坑
- 幾個工作夾共用同一個編譯輸出夾時，cargo 會把別的夾編好的當成新的。每次編之前先 `touch crates/aibd/src/*.rs`。
- 有些單元測試和刀是直接讀原始碼裡的字。換寫法以前先查 `crates/aibd/knives/` 有沒有用到那一行，改完每把刀要換的字都要剛好出現一次。
- 「換過去了」不等於「有接著做」：測試要數那句話收到幾次。
- 停席用頁面動作 `session_stop`；`acct_disable` 一定要帶 `provider`。
- 在 GitHub 跑刀一定要分組，舊的 14 組每組 300 分鐘跑不完。

## 還沒做完
- 下一版的修正還沒在真的 Windows、Mac 和真的 Codex 上驗。
- 額度回來時送的那句（`resume_freed`）還是只試一次；那時席早就開好了，風險小。

## 下一步
`git fetch origin claude/wip-relay-1223`，接著做下一版；整輪的刀等新的分組。跨品牌接力只有設計，還沒寫程式。
