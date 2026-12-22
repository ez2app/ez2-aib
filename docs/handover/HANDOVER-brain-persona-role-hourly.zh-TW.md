# 第二大腦、人格、角色：現在到哪裡（每小時更新）

狀態：開發中（程式先寫在備份分支，不開 PR、不進 27，待安全審查）。更新：12-23 01:06（台北時間），第 5 輪。

這條線專門修「第二大腦、人格、角色」三塊的使用邏輯。到 12-23 01:00 為止只讀程式、整理問題、做設計；之後開始在備份分支寫程式。
這條分支只放交接文件，不開 PR。設計檔在頻道檔案夾，不在這個 repo。

## 接手先看這裡
1. 程式草稿在兩條備份分支，**都還沒過安全審查，不能合併**：
   - `claude/wip-brain-1223`：讓人格送到五家（下面第 1 項）和它的測試。
   - `claude/wip-brain-notes-1223`：第二大腦的筆記格式。
   - 01:06 查的時候兩條都還沒推上。查最新：`git ls-remote origin 'refs/heads/claude/wip-brain*'`。各有一條線在推，先確認它停了才接著寫。
2. 看 preview.27 測完沒：草稿 PR #1038 的檢查，和 `claude/handover-relay-preview27` 分支的 `docs/handover/`。
3. 測完就照最後一節做。

## 版本

- 25 ＝ `base/r40-ui-same` 的 `902a4b03`。下面的行號都是這一版的。
- 27 ＝ 草稿 PR #1038 的 `05f4a215`。開席窗在 27 沒改，所以下面的問題 27 都還在。
- 27 的最後提交是 `68167a1f2823292ea7acaaa8d7278bca0df49e15`，分支 `claude/relay-auto-continue-1222-final`。它和 `05f4a215` 比，只多了測試和刀，產品程式一樣。#1038 現在也是這個提交，檢查還在上面跑（01:03 看：21 項過、13 項在跑、8 項排隊、依賴漏洞檢查 1 項紅，那條線說是舊紅）。**還沒全部測過，可能換提交**，用之前先看那條線的最新交接。這兩條分支都不要推，一推就會取消正在跑的測試。
- 標【按過】的是在預覽 25 的畫面上實際操作過；其他都是讀程式得到的，沒有開席實測。

## 三塊現在實際的樣子

| | 開席時後台有存嗎 | AI 會知道嗎 | 開好後能換嗎 |
|---|---|---|---|
| 第二大腦（筆記資料夾） | 有 | 一般席位不會 | 不能，但畫面看起來可以 |
| 人格（人格卡） | 有 | Claude、Codex 會；Grok、Copilot、Antigravity 不會 | 一般席位不能 |
| 角色（作者、審查、驗收…） | 新畫面：沒有 | 不會 | 不能，但畫面看起來可以 |

角色的設計是「某個工作項目 × 某一席 × 某角色」，存在工作項目的指派上，不是席位的屬性。

## 已知的問題（照對新手的影響排）

路徑簡寫：`aibd/` ＝ `crates/aibd/src/`；`r40/` ＝ `apps/web/dist/r40/`。

**說有，實際沒有**
1. Grok、Copilot、Antigravity 的席位沒有拿到人格內容，開席回覆卻寫已套用。這三家啟動時會去拿（`aibd/sessions.rs:2180`、`2211`），但放進去的 `set_persona` 只有兩處呼叫，都只給 Codex（`aibd/seats.rs:4183-4191`、`aibd/revive.rs:944-954`）。回覆只看卡片檔準備好了沒（`aibd/seats.rs:4009`）。
2. 「數據與設定」窗改第二大腦或角色，畫面會變，但沒有送出。【按過】`r40/shell.js:142-143`
3. 「一次設定好，一起開啟」選使用中的舊席位時，改的模型、大腦、角色、專案都不送，畫面卻寫會改用新的模型。【按過】`r40/shell.js:82`、`r40/r40-data.js:791-792`。停著的舊席位只送席位編號，照原設定啟動：`r40/r40-stop.js:174`
4. 綁了第二大腦，一般席位的 AI 不會被告知綁了哪個，也沒有讀的工具；開席窗沒有說明。`aibd/seats.rs:1250-1294`
5. 能加筆記的只有 Claude 的「沙盒開發」席位（`aibd/brain_note.rs:62`、`aibd/seats.rs:1319`），新畫面開新席卻只有「安全」和「完全權限」可選。
6. 新畫面選的角色，後台收下但不存。`aibd/seats.rs:2623-2626`
7. 重新整理後，席位顯示的是這個人格「常用」的大腦，不一定是真的綁的那個。`r40/r40-data.js:595`、`620`

**看不懂或找不到**

8. 開席失敗的多種原因只顯示英文代碼，例如 `persona_changed`、`persona_text_unreadable`、`brain_archived`，旁邊只叫人重試，但重試不會好。`r40/r40-data.js:717`、`aibd/personas.rs:244-250`
9. 第二大腦選單只有名字，後台給的說明沒有顯示；自動帶入「常用」也沒有提示。【按過】`r40/r40-data.js:248`、`r40/shell.js:35`
10. 沒綁大腦的席，「更新第二大腦」開關照樣能開，沒提醒還沒綁。`r40/r40-perm.js:87-97`
11. 大腦清單最多回 50 個，超過的不見了也不說。`aibd/registry.rs:45`、`442`
12. 索引檔壞掉時，畫面說成「還沒有大腦」。`aibd/registry.rs:418-422`、`r40/r40-data.js:478`
13. 「角色」一詞多義：管網站頁的「換角色」其實是換人格。`apps/web/dist/ws.js:14690`
14. 新畫面看不到人格內容，也沒有建立或修改的入口，也沒說要去舊畫面。
15. 後台內建六個角色，新畫面只有五個，少「相依」。`aibd/registry.rs:33-40`、`r40/shell.js:6`

**較輕**

16. 舊畫面「一次多 AI」的搭檔不帶大腦和角色，也沒說。`apps/web/dist/ws.js:10336-10344`
17. 合併類似時，後台記的人格編號會換，大腦綁定不變。`aibd/merge_acts.rs:1063`。AI 讀到的人格何時才換，看下一節。
18. 合併大腦是把筆記複製一份到留下的那個，原本的不動，所以同一則會有兩個同 uid 的檔案。`aibd/merge_notes.rs:8-11`

**別條線回報、這條線還沒重驗：** 人格卡被手改沒重整，或人格被封存時，自動換帳號可能先停席，再因讀不到卡而開不回來。

## 改了人格卡再接回舊席，AI 會用新的嗎（第 2 輪，讀文件和程式）

第 1 輪以前的說法「下次啟動就換新人格」是錯的。

- **Claude：** 重新啟動時 aibd 會重讀新卡，但有舊對話就用 `--resume` 接回（`aibd/revive.rs:850-854`）。官方文件說，接回時沿用對話第一次送出時記下的內容，所以 AI 讀到的應該還是舊卡，要等對話壓縮或開新對話才換。重開、aibd 重啟、換模型都是接回。
- **Codex：** 每次都開新的一段對話，會拿到新卡，但不記得前面的對話。`aibd/revive.rs:943-954`
- **Grok、Copilot、Antigravity：** 人格本來就沒送到，不適用。

依據是 Claude Code 官方文件（CLI reference 談接回對話的那一節）和程式。**AI 接回後實際怎麼回答，還沒測到**，要等已登入的測試機。

## 動手前要知道的
1. 先做樣稿，專案負責人同意後才寫程式。不動使用者現有的第二大腦、人格、角色內容。
2. preview.27 本身不動。備份分支從它的最後提交開，不從 main 開，也不推別條線的分支。`revive.rs` 的 `rejoin_with` 由帳號登入接力那條線改，要動先講好。
3. 開席（`seats.rs` 的 `open_checked`）和重新啟動（`revive.rs` 的 `rejoin_with`）是兩條路，要一起改。換帳號、清空、換模型、換品牌、aibd 重啟都走後者。
4. 五家品牌分開列、分開測，人格的送法和工具都不一樣。
5. 後端沒有動作的格子要變灰並寫原因，不能只改畫面。四語一起改。
6. 人格寫檔只走 `persona_write::write`，不另開一條路。
7. 給 AI 的內容有增減，要先過安全審查。
8. 動手前跑 `aib-xtask knife-anchors`。直接改這三塊會碰到 348 把刀，能放新檔就放新檔。
9. 絕對不影響或中斷正在跑的刀。只編必要的，編完清掉。環境造成的失敗記下來，不重跑。
10. **在 GitHub 上跑刀一定要分組跑**，不然會撞到 GitHub 的上限。超過 30 分鐘的刀檔要拆；沒跑到的刀要列出來，有一把沒跑到就算紅，一把都不能少。新的分組方式由另一條線在寫，推上之前非必要不開 PR，也不推到已開的 PR（PR 會觸發跑刀）。沒開 PR 的分支只改文件，不會觸發。不取消別人正在跑的工作。
11. 和 `docs/DEV-RULES.zh-TW.md`、`docs/CHAT-VISUALS.zh-TW.md` 不同時，以那兩份為準。

## 怎麼編、怎麼測

**這些是從 repo 讀到的（`.github/workflows/aibd.yml`、刀檔），這條線還沒跑過。** 工具鏈是 Rust 1.99.1，看 `rust-toolchain.toml`。

- 一支測試檔：`cargo test -p aibd --locked --test <檔名>`；單元測試：`cargo test -p aibd --locked --lib '<模組>::'`
- 和這三塊有關的舊測試：`cargo test -p aibd --locked --test seats_open --test seat_restart --test seat_codex --test seat_brand_restart --test builtin_persona_revive`
- 格式和語法：`cargo fmt --all --check`、`cargo clippy -p aibd --all-targets --locked -- -D warnings`
- 刀的定位：`cargo run -q --locked -p aib-xtask -- knife-anchors`，和 `-- knife-os`
- 切刀前先設 `RUSTFLAGS="-D warnings"`，引擎自己不開。刀會改檔再改回來，用乾淨的 worktree 跑。

寫「從開席走到第一句話」的測試，現成能用的（27，`crates/aibd/`）：
- `tests/support/seat_input_harness.rs`：`start_turn_brands` 一次列好 copilot、grok、agy；`open_as` 開席；`act` 送第一句話。用法看 `tests/seat_brand_restart.rs`。
- `src/bin/aibd-fake-provider.rs` 是假 AI，不用額度，會把收到的字寫下來：claude 看 `fake-provider-args.log`，codex 看 `fake-provider.log`，grok、copilot 看席位資料夾的 `fake-turns.log`，agy 看它 HOME 的 `fake-agy-turns.log`。
- grok 的席位資料夾要先放一個叫 `fake-grok-measured` 的檔，不然假 grok 回的版本 aibd 不收，開不了席。
- 測試架子寫的人格卡沒有內文。要自己做一張，照 `tests/seats_open.rs` 的 `a_seat_gets_its_persona_text_and_a_changed_card_is_refused`。
- 也要測第一句話失敗的情況：Antigravity 沙盒開發在第一句確認成功之前就記成「送過了」（27 `src/agy_work.rs:513-523`），接上人格後，失敗一次就不會再送。

## 踩到的坑
- 只看註解和中間一段會誤判，要一路追到 AI 收到的第一句。人格有沒有送到，就有人這樣判錯過。
- 預覽版的大腦是空的複本，每次啟動重建，不能拿來測「讀舊筆記」。
- 內建的「AIB 夥伴」沒有人設內文，別用它測人格有沒有送到。
- 要證明人格有沒有送到，最省的是補一個「從開席走到第一句話」的自動測試，不用花 AI 額度。用真 AI 實測前要先問過專案負責人。
- 程式有給新檔，不代表 AI 會用。只看 aib 的程式會判錯，要連外部工具的官方文件一起看。
- 卡片清單上的 `persona_sha` 是這張卡現在的版本（`aibd/personas.rs:265`），不等於某一席正在用的版本，不能拿來當「這一席用的是哪一版」顯示。
- 五家品牌一家一家做，很容易變成五套規則。先找出共用的一段流程，每家只留差別。
- 預設同時只跑 2 到 4 席，看記憶體大小（`aibd/config.rs:49-57`，可用 `AIBD_MAX_SESSIONS` 調，最多 64），多的會排隊。說「開了幾席」時，在跑的和排隊的要分清楚。
- 雲端環境的 Claude Code 沒有登入，測不了真的回答。這是環境問題，記下來就好，不重跑。
- Windows、Linux 都沒有這三塊的實機紀錄，照實寫，別寫成驗過。

## 進行中
- 兩條備份分支的程式，見最上面。
- 三塊的設計：已定稿，內容不放在這裡。
- 改人格卡後接回舊席的實測：步驟已備好，等測試機。

## 等誰
- 帳號登入接力那條線：preview.27 測完的結果。進度看 `claude/handover-relay-preview27` 分支的 `docs/handover/`。
- 省時外掛那條線：跑刀的新分組方式。
- 一台已登入 Claude Code 的測試機：接回舊席的實測。

## 下一步：27 測完後
順序是接上定稿 → 過安全審查 → 問專案負責人能不能開草稿 PR。每一步沒過就停。

1. 確認最後提交沒換，兩行都要是 `68167a1f2823292ea7acaaa8d7278bca0df49e15`：
   ```sh
   git ls-remote origin refs/heads/claude/relay-auto-continue-1222-final refs/pull/1038/head
   ```
2. 把備份分支接到定稿上（用合併，不 rebase，不強推；本機那條分支不能有還沒推的提交）。這行還沒跑過，因為備份分支還沒推上：
   ```sh
   git fetch origin claude/relay-auto-continue-1222-final claude/wip-brain-1223 && git switch -C claude/wip-brain-1223 origin/claude/wip-brain-1223 && git merge --no-edit origin/claude/relay-auto-continue-1222-final
   ```
   另一條把名稱換成 `claude/wip-brain-notes-1223`。提交換過的話，行號要重對。
3. 重跑相關測試、格式、語法、刀的定位。
4. 送安全審查（R17、R49：先列出全部入口）。
5. 問專案負責人。他同意，而且新的跑刀分組推上了，才開草稿 PR。不合併。
6. 其他問題照設計排好的順序接著改。
