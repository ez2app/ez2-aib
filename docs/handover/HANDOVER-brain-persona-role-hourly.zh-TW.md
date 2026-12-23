# 第二大腦、人格、角色：現在到哪裡（每小時更新）

狀態：開發中，下一版定稿了（程式在備份分支，不開 PR；人格過了安全審查，其他的還在等）。更新：12-23 16:55（台北時間），第 21 輪。

這條線專門修「第二大腦、人格、角色」三塊的使用邏輯。到 12-23 01:00 為止只讀程式、整理問題、做設計；之後開始在備份分支寫程式。
這條分支只放交接文件，不開 PR。設計檔在頻道檔案夾，不在這個 repo。

## 接手先看這裡

**負責人 12-23 13:24 同意繼續更新這些備份分支。** 只限下表這幾條，由原本寫的那條線自己推，別人不代推。不開 PR、不合併、不強推；要新開別的分支先問。

程式在備份分支，都以 27 的最後提交為底，**都沒有 PR，只有人格那條過了安全審查，都還不能合併**：

| 分支 | 40 碼（16:55） | 是什麼 |
|---|---|---|
| **`claude/wip-brain-28-1223`** | **`2fd382085d5658cd553978b71904d9d672c8aaa2`**（凍結） | **從這條看起。** 下一版的合成：人格、合併大腦、對話用量、新筆記格式、開席帶大腦重點（預設關著）都在裡面。自己初審過 |
| `claude/wip-brain-role-1223` | `ed459b959c14a5b53fd5e330859be75a79f1d9e2` | 疊在上面那條，只多一個提交：頁面選的角色會跟著席位存起來，每次啟動都告訴 AI（下面第 6 項）。只有後端，不進下一版 |
| `claude/wip-brain-direct-1223` | `caf9163499d7b7181b52e75204857367c9556217` | 疊在 27 上，只多一個提交：直接打給某一席的話，和共同對話的背景分清楚，AI 才不會回「沒人點名我」。不進下一版 |
| `claude/wip-brain-1223-ejeddf` | `c334a5d22d572aec0477710c8c080fc4f96ce99b`（凍結） | 人格送到五家（下面第 1 項）；席位清單會說真正綁的大腦（第 7 項）；人格卡被手改或封存時，開著的一般席照上次確認的版本接著跑；重新啟動時可選全新開或接回舊對話（只有後端）。**12-23 14:16 通過安全審查，照原樣進下一版** |
| `claude/wip-brain-fixes-1223` | `eb8f62c9b5851d19cdb34d2c018efa601e78ca99`（凍結） | 合併大腦：重複編號（第 18 項）、做到一半斷掉可以還原、席位下次開才換到留下的大腦（第 17 項的大腦那半）、連續合併後照任何順序還原；Claude 對話用量的百分比。自己初審過 |
| `claude/wip-brain-notes-1223` | `d293caae6655c85cbce1478848ada1ef2f9434f0` | 筆記格式、開席重點、角色卡、六個內建角色的四語文字等。全是新檔，只處理文字和判斷。已在合成裡 |
| `claude/wip-brain-brief-1223` | `9da6a4d1769dd9b936c337aff37b4d8eecab4093` | 席位啟動時把大腦的重點帶給 AI（第 4 項的一半）。這是較早的版本，新的在合成裡 |
| `claude/wip-brain-notefile-1223` | `ea3bdfb0b47c98c1ebe1df16844b41112ea5cd8f`（凍結） | 席位寫的筆記改用 1.x 看得懂的格式。已在合成裡。自己初審過 |

後面五條都已經包在合成裡，不用另外拿（用 `git merge-base --is-ancestor` 逐條查過）。下一版由另一條線收，**12-23 15:54 定稿**：`claude/pv28-1223` 的 `61d4a4363be2271ff4d055f26b295475aef1a062`（0.2.0-preview.28）。上面那個合成在裡面，用同一個指令查過。定稿後還要過安全審查和大輪跑刀才會換版。那條分支不是這條線的，只看不推。

第一個指令，看編號有沒有變：
```sh
git ls-remote origin 'refs/heads/claude/wip-brain*' refs/heads/claude/relay-auto-continue-1222-final refs/pull/1038/head
```
標「凍結」的編號不應該再變；變了就先問這條線，不要接著推。拿程式來看（只看，不推）：
```sh
git fetch origin claude/wip-brain-28-1223 && git switch --detach 2fd382085d5658cd553978b71904d9d672c8aaa2
```

### 每個決定的原因
- **先寫測試、看它變紅，再改：** 以前對「人格有沒有送到」說法相反，測試不花額度就能定案。結果：沒改的 27 上，Grok、Antigravity 真的沒收到。
- **給 AI 的規矩只由一個檔產生（`seat_pack.rs`）：** 以前開席和重新啟動各寫一份，才會一邊有一邊沒有。
- **權限放在人格前面：** 前面的贏後面的。
- **第一句話失敗就再帶一次人格：** 不然沒登入或額度滿那一次，人格就掉了。代價是可能聽到兩次。
- **還沒交出去，就不回報已套用。**
- **筆記那條全用新檔、先不接線：** 不跟別條衝突，接線前要先審查。
- **合併大腦時原本那則保留編號，複本換新的：** 原資料夾完全不動，復原最簡單。
- **新編號往過去的時間找，不往未來找：** 編號就是寫下的那一秒，用掉未來的秒數，之後新寫的筆記會再撞號。
- **合併後，席位下次開才換大腦：** 開著的席半路換，AI 會前後不一致，也比較難還原。
- **接不回舊對話就拒絕，不默默開新的：** 默默開新的，人會以為 AI 還記得。
- **送審的提交要凍結：** 差一個字都要重審。
- **先合成一條底再接線：** 三條要動同一批檔，各自接線最後要合三次。
- **用量只照 Claude 自己說的上限算，不照模型名猜：** 同一個模型的上限會因設定不同。還沒說就寫不確定。

## 版本

- 25 ＝ `base/r40-ui-same` 的 `902a4b03`。下面的行號都是這一版的。
- 27 ＝ 草稿 PR #1038 的 `05f4a215`。開席窗在 27 沒改，所以下面的問題 27 都還在。
- 27 的最後提交是 `68167a1f2823292ea7acaaa8d7278bca0df49e15`，分支 `claude/relay-auto-continue-1222-final`。它和 `05f4a215` 比，只多了測試和刀，產品程式一樣。#1038 現在也是這個提交，檢查已經跑完（07:53 看：25 項過、20 項紅：依賴漏洞檢查、Windows、Python 3.9、3.12、3.14 的煙霧測試，和全部的 `crate knives`。Linux 刀 14 組裡有 12 組是跑滿 300 分鐘被切掉，沒有跑完，不是刀測出錯；第 1、2 組原因沒查；macOS 那項是跟著 Linux 紅的）。12-23 凌晨已經換上使用，新開的席和接回舊對話都試過有回（別條線說的，這條線沒有自己驗）。Windows 還沒測完，大輪跑刀還沒跑。這兩條分支都不要推，一推就會重新跑一輪。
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
2. preview.27 的提交不動。備份分支是從它的最後提交開的，不從 main 開。只推自己那條備份分支，不推別條線的。`revive.rs` 的 `rejoin_with` 由帳號登入接力那條線改，要動先講好。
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

工具鏈是 Rust 1.99.1，看 `rust-toolchain.toml`。先設 `export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`，每次都要設，不然會整包重編。

**寫程式的幾條線說跑過的**（雲端 Linux；整包測試、Mac、Windows、真的 AI 都沒跑過）：

| 分支 | 指令 | 結果 |
|---|---|---|
| 人格 | `cargo test -p aibd --locked --test seat_first_words` | 沒改的 27 紅，改完 1 過 |
| 人格 | `cargo test -p aibd --locked --test seat_talk --test seat_persona_kept --test builtin_persona_revive --test seat_clear --test brain_library --test rejoin --test perm_switch --test seat_restart --test seats` | 前七支各 1、`seat_restart` 4、`seats` 5，都過 |
| 人格 | 相關的單元測試 | 339 過、1 紅（下面說的 root 環境問題） |
| 筆記 | `cargo test --locked -p aibd --test note_fmt --test brain_brief --test role_card --test role_builtin --test seat_draft --test memo_steps` | 80 過 |
| 小錯 | `cargo test -p aibd --locked --lib -- merge_ seat_next brain_note` | 122 過 |
| 小錯 | `cargo test -p aibd --locked --test merge_notes_owner --test merge_acts_owner --test merge_cut_owner --test merge_seats_owner` | 4 過 |
| 小錯（較早的提交） | `cargo test -p aibd --locked --test usage`；`cargo test -p aib-store --locked --lib registry_archive`；`node apps/web/test/ws-static.test.cjs` | 2 過；15 過；10234 項過 |
| 新筆記格式 | `cargo test -p aibd --locked --test brain_note_new_form --test brain_note_take_back_row --test note_fmt --test merge_notes_owner --test merge_cut_owner --test merge_seats_owner` | 1、1、21、1、1、1 過；相關單元 344 過 |
| 各塊合成一個提交 | 26 組整合測試、相關的單元測試、`node apps/web/test/ws-static.test.cjs` | 109 支全過；361 過、1 略過；過 |
| 刀檔寫法和名單照規則修好之後 | `cargo test -p aib-xtask`；改過寫法的 29 把刀重切 | 261 過（修之前 3 支不過）；29 把都抓得到 |
| 角色 `ed459b95` | `cargo test -p aibd --locked --test seat_role_told`，和另外 18 支相關的整合測試；相關的單元測試；`cargo clippy -p aibd --all-targets --locked -- -D warnings` | 68 條全過；205 過、1 紅（下面說的 root 環境問題）、1 略過；過 |
| 直接說的話 `caf91634` | `cargo test -p aibd --locked --test threads_catchup --test threads_catchup_dgrs --test host_seat_person_only --test asks`；`cargo test -p aibd --locked --lib catch_up` | 4、1、1、2 過；6 過 |
| 再疊上另一條線收好的下一版 | 37 支整合測試、相關的單元測試、`ws-static` | 107 條全過；804 過、1 略過；10698 項過 |

各條都說 clippy 過。最後一列是在本機試疊，沒有推。疊上另一條線時只有兩個測試用的檔會撞：`apps/web/test/ws-static.test.cjs` 檔尾兩段都留；`src/bin/aibd-fake-provider.rs` 兩邊的行為都留。產品程式沒有衝突。

**跑 `tests/seat_input.rs` 時，編譯資料夾的路徑不要有「claude」這個字，** 不然 11 支會有 8 支不過，27 上也一樣。用 `CARGO_TARGET_DIR` 換一個路徑就全過。`seat_send`、`perm_raise_restart` 也會這樣假紅，測試用的資料夾路徑也不要有這個字。**跑 `cargo test -p aib-xtask` 時正好相反，不要設 `CARGO_TARGET_DIR`，** 不然 `suite_run` 會假紅。兩組分開跑。

用 root 跑，`persona_write` 有一個靠唯讀資料夾的測試會紅，是環境問題。

其他指令（從 `.github/workflows/aibd.yml` 和刀檔讀到的）：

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
- 也要測第一句話失敗的情況。27 有兩處在確認成功前就記成「送過了」：`src/agy_work.rs:513-523`，和 `src/turn_wire.rs` 的那一輪（AI 自己回錯是 `Ok(false)`，不是 `Err`）。人格那條分支兩處都改了。

## 踩到的坑
- 只看註解和中間一段會誤判，要一路追到 AI 收到的第一句。人格有沒有送到，就有人這樣判錯過。
- 預覽版的大腦是空的複本，每次啟動重建，不能拿來測「讀舊筆記」。
- 內建的「AIB 夥伴」沒有人設內文，別用它測人格有沒有送到。
- 要證明人格有沒有送到，最省的是補一個「從開席走到第一句話」的自動測試，不用花 AI 額度。用真 AI 實測前要先問過專案負責人。
- 程式有給新檔，不代表 AI 會用。只看 aib 的程式會判錯，要連外部工具的官方文件一起看。
- 卡片清單上的 `persona_sha` 是這張卡現在的版本（`aibd/personas.rs:265`），不等於某一席正在用的版本，不能拿來當「這一席用的是哪一版」顯示。
- 五家品牌一家一家做，很容易變成五套規則。先找出共用的一段流程，每家只留差別。
- 預設同時只跑 2 到 4 席，看記憶體大小（`aibd/config.rs:49-57`，可用 `AIBD_MAX_SESSIONS` 調，最多 64），多的會排隊。說「開了幾席」時，在跑的和排隊的要分清楚。
- Codex 的人格是在 `thread/start` 用開發者說明交的，不在第一句話裡。只看第一句會誤判成沒收到。
- 席位收下一句話，不等於 AI 聽到了。那一輪沒出錯才算。
- 測「中斷後能還原」時，如果測試自己把檔案擺成中斷的樣子，就測不到真的程式會不會留下那個樣子。要在真的做到一半時檢查。
- 檢查測試有沒有用：故意改壞一處，看它會不會變紅。沒變紅就是沒人守。
- 發新的筆記編號要查整個庫，不能只查一個大腦。
- 算差異檔的 sha256 一定要加 `--full-index`，兩個提交都用 40 碼：`git diff --binary --full-index <40碼> <40碼> | sha256sum`。不加的話，每台電腦的 git 縮寫長度不同，同一個提交會算出不同值。
- 同一秒寫兩則筆記，編號會一樣。測試裡連寫兩則會偶爾失敗，讓第一則早一分鐘就好。
- 兩塊各測各的都會過，不代表接起來會動。要有一支測試從這塊寫、到那塊讀。
- 刀檔裡，測試名要直接寫出來，不要先存成變數，`aib-xtask` 才讀得懂。程式讀到自己套件資料夾外面的檔，要列進 `xtask/src/knife_affected.rs` 的 `EXTRA_INPUTS`。交出去前跑一次 `cargo test -p aib-xtask`。
- 兩條線寫同一個檔，後寫的會把先寫的蓋掉。共用的檔，寫之前先重讀一次；各寫各的檔最穩。
- 改了一行字，就要對全部舊刀的切點，不能只看自己那幾把。別人的刀可能正好切在那一行。跑 `cargo run -q --locked -p aib-xtask -- knife-anchors`。
- 兩份工作樹不要共用編譯資料夾。cargo 可能拿到另一份剛編好的套件，測到的不是自己那份程式。一份工作樹一個。
- GitHub 的 `crate knives` 紅了，先看是不是跑滿 300 分鐘被切掉。那是沒跑完，不是有刀沒抓到，但也不能算過。
- 測試直接寫資料庫，剛好撞到 aib 自己在寫就會偶爾失敗。改成撞到再試。
- 推分支前，先看自己那一席的設定准推哪些分支。沒寫就先問，不要推。
- 測「可以還原」要試全部的順序。連續合併三次，只有「中間、最後、第一次」這種順序會錯，順著和倒著都測不出來。
- 只看 `Err` 會漏掉「程式跑成功、但 AI 回錯」。要看它回的是不是真的答案。
- 官方說明寫，現在的 Claude 預設用到約 40 萬 token 就自己壓縮。上限 100 萬的席，用量不到一半就會壓縮，「用到 85% 才提醒」多半等不到。
- 資料庫只要升了版號，舊版 aib 就拒絕打開（`crates/aib-store/src/migrate.rs`）。能放進現有紀錄的，就不要加欄位；一定要加，先寫好退版怎麼做。
- 比時間的測試，機器忙的時候會假紅。不要等固定秒數，也不要取幾次裡最小的；兩種做法輪流各跑幾十次，比平均。
- 改「判斷規則」時，拿大量隨機組出來的輸入，比新舊兩版的結果，只看不一樣的那些。手寫的例子一定會漏。
- 測試要一次開好幾份同時跑，連跑幾輪。只跑一份會過的，忙的時候不一定過。
- 交接檔的空格（還沒填的編號、時間）收工前要填掉，不然下一個會以為有結果。做完的內容搬到另一份歷史檔，讓第一頁就看得懂。
- 雲端環境的 Claude Code 沒有登入，測不了真的回答。這是環境問題，記下來就好，不重跑。
- Windows、Linux 都沒有這三塊的實機紀錄，照實寫，別寫成驗過。

## 進行中
- 各塊的合成、角色、直接說的話都推上備份分支了，過了自己的初審。人格通過正式安全審查，其他的在等。
- 三塊的設計：已定稿，內容不放在這裡。
- 改人格卡後接回舊席的實測：步驟已備好，等測試機。

## 等誰
- 帳號登入接力那條線：人格那條在 `revive.rs` 的改動請他們看。定稿後給他們最後的編號。合併時 `src/bin/aibd-fake-provider.rs` 會撞一處，兩邊的都留。進度看 `claude/handover-relay-preview27` 分支的 `docs/handover/`。
- 省時外掛那條線：跑刀的新分組方式。
- 安全審查：每一條都要。人格過了，接下來是合併大腦和筆記，已經排隊。
- 專案負責人：之後能不能開草稿 PR。
- 一台已登入 Claude Code 的測試機：接回舊席的實測。

## 下一步
順序是過安全審查 → 問負責人能不能開草稿 PR。每一步沒過就停。

1. 用最上面的指令看編號，只看不推。
2. 之後要疊新的東西，從下一版的定稿開始，不要再從 27 開。
3. 審查要改的，由原本寫的那條線自己改、自己推，別人不代推。用合併，不 rebase，不強推。凍結的提交不改寫，往上疊新的。
4. 重跑上面的測試、格式、語法、刀的定位，再跑一次整包。
5. 送安全審查（R17、R49：先列出全部入口）。
6. 問專案負責人。他同意，而且新的跑刀分組推上了，才開草稿 PR。不合併。
7. 其他問題照設計排好的順序接著改。
