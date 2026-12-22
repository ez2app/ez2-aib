# 第二大腦、人格、角色：現在到哪裡（每小時更新）

狀態：開發中，以下一版為目標（程式在備份分支，不開 PR，待安全審查）。更新：12-23 02:56（台北時間），第 7 輪。

這條線專門修「第二大腦、人格、角色」三塊的使用邏輯。到 12-23 01:00 為止只讀程式、整理問題、做設計；之後開始在備份分支寫程式。
這條分支只放交接文件，不開 PR。設計檔在頻道檔案夾，不在這個 repo。

## 接手先看這裡

程式在三條備份分支，都從 27 的最後提交開，**都沒有 PR、還沒過安全審查，不能合併**：

| 分支 | 40 碼（02:54） | 是什麼 |
|---|---|---|
| `claude/wip-brain-1223-ejeddf` | `972555065f9650d460eb513b941fd40fb5758f73` | 人格送到五家（下面第 1 項）；席位清單會說真正綁的大腦（第 7 項）；人格卡被手改或封存時，開著的席照上次確認的版本接著跑；重新啟動時可選全新開或接回舊對話（只有後端）。自己初審的意見大多修了 |
| `claude/wip-brain-notes-1223` | `d293caae6655c85cbce1478848ada1ef2f9434f0` | 筆記格式、開席重點、角色卡、六個內建角色的四語文字等。全是新檔，只處理文字和判斷，還沒接線。初審的意見修好了 |
| `claude/wip-brain-fixes-1223` | `2f9d6100f7f055f521d82bd7ff0c654d110caca0` | 合併大腦：重複編號（第 18 項）、做到一半斷掉可以還原、席位下次開才換到留下的大腦（第 17 項的大腦那半）；Claude 對話用量的百分比。第二次初審還有意見在修 |

**接下來會把三條合成一條底**，後面的程式都從那條開。02:54 還沒推上，推上後名字也是 `claude/wip-brain` 開頭，下面第一個指令看得到。

另外有一個修正等負責人同意才推，不在這個 repo。

第一個指令，看編號有沒有變：
```sh
git ls-remote origin 'refs/heads/claude/wip-brain*' refs/heads/claude/relay-auto-continue-1222-final refs/pull/1038/head
```
變了就先看那條分支的提交訊息。每條都有一條線在寫，**確認它停了才接**。拿程式：
```sh
git fetch origin claude/relay-auto-continue-1222-final claude/wip-brain-1223-ejeddf && git switch -C claude/wip-brain-1223-ejeddf origin/claude/wip-brain-1223-ejeddf
```
`-C` 會蓋掉本機同名分支，先看有沒有還沒推的提交。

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
- **先合成一條底再接線：** 三條要動同一批檔，各自接線最後要合三次。
- **用量只照 Claude 自己說的上限算，不照模型名猜：** 同一個模型的上限會因設定不同。還沒說就寫不確定。

## 版本

- 25 ＝ `base/r40-ui-same` 的 `902a4b03`。下面的行號都是這一版的。
- 27 ＝ 草稿 PR #1038 的 `05f4a215`。開席窗在 27 沒改，所以下面的問題 27 都還在。
- 27 的最後提交是 `68167a1f2823292ea7acaaa8d7278bca0df49e15`，分支 `claude/relay-auto-continue-1222-final`。它和 `05f4a215` 比，只多了測試和刀，產品程式一樣。#1038 現在也是這個提交，檢查還在上面跑（02:53 看：21 項過、15 項在跑、3 項排隊、4 項紅：依賴漏洞檢查、Windows、Python 3.9 和 3.14 的煙霧測試。原因看那條線）。12-23 凌晨已經換上使用，新開的席和接回舊對話都試過有回（別條線說的，這條線沒有自己驗）。Windows 還沒測完，大輪跑刀還沒跑。這兩條分支都不要推，一推就會取消正在跑的測試。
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
2. preview.27 的提交不動。備份分支從它的最後提交開，不從 main 開，也不推別條線的分支。`revive.rs` 的 `rejoin_with` 由帳號登入接力那條線改，要動先講好。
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

**寫程式的三條線說跑過的**（雲端 Linux；整包測試、Mac、Windows、真的 AI 都沒跑過）：

| 分支 | 指令 | 結果 |
|---|---|---|
| 人格 | `cargo test -p aibd --locked --test seat_first_words` | 沒改的 27 紅，改完 1 過 |
| 人格 | `cargo test -p aibd --locked --test seat_talk --test seat_persona_kept --test seat_restart --test seats_open` | 1、1、4、18 過 |
| 人格 | 相關的單元測試 | 810 過、1 紅（下面說的 root 環境問題）、1 略過 |
| 筆記 | `cargo test --locked -p aibd --test note_fmt --test brain_brief --test role_card --test role_builtin --test seat_draft --test memo_steps` | 80 過 |
| 小錯 | `cargo test -p aibd --locked --lib -- merge_ usage slots:: seat_next brain_note` | 216 過 |
| 小錯 | `cargo test -p aibd --locked --test usage --test merge_notes_owner --test merge_acts_owner --test merge_cut_owner --test merge_seats_owner` | 6 過 |
| 小錯 | `cargo test -p aib-store --locked --test registry_archive` | 15 過 |
| 小錯 | `node apps/web/test/ws-static.test.cjs` | 10234 項過 |

三條都說 clippy 過。三條合在一起之後的測試還沒有結果。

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
- 只看 `Err` 會漏掉「程式跑成功、但 AI 回錯」。要看它回的是不是真的答案。
- 官方說明寫，現在的 Claude 預設用到約 40 萬 token 就自己壓縮。上限 100 萬的席，用量不到一半就會壓縮，「用到 85% 才提醒」多半等不到。
- 雲端環境的 Claude Code 沒有登入，測不了真的回答。這是環境問題，記下來就好，不重跑。
- Windows、Linux 都沒有這三塊的實機紀錄，照實寫，別寫成驗過。

## 進行中
- 三條備份分支修初審的意見，和合成一條底，見最上面。
- 三塊的設計：已定稿，內容不放在這裡。
- 改人格卡後接回舊席的實測：步驟已備好，等測試機。

## 等誰
- 帳號登入接力那條線：人格那條在 `revive.rs` 的改動請他們看。那一段還會動，定稿後才給他們最後的編號。合併時 `src/bin/aibd-fake-provider.rs` 會撞一處，兩邊的都留。進度看 `claude/handover-relay-preview27` 分支的 `docs/handover/`。
- 省時外掛那條線：跑刀的新分組方式。
- 安全審查：三條分支都要。
- 專案負責人：那個等同意才推的修正，和幾個小選擇。
- 一台已登入 Claude Code 的測試機：接回舊席的實測。

## 下一步
順序是合成一條底 → 接線 → 自己初審 → 過安全審查 → 問專案負責人能不能開草稿 PR。每一步沒過就停。

1. 用最上面的指令看底推上了沒。推上了就從它接，不再往原本三條加新功能。
2. 還沒推、而且確認沒有人在做，才自己合。12-23 02:53 照這個順序試過沒有衝突，但沒有編譯和測試：
   ```sh
   git fetch origin "+refs/heads/claude/relay-auto-continue-1222-final:refs/remotes/origin/claude/relay-auto-continue-1222-final" "+refs/heads/claude/wip-brain*:refs/remotes/origin/claude/wip-brain*" && git switch --detach 68167a1f2823292ea7acaaa8d7278bca0df49e15 && git merge --no-edit origin/claude/wip-brain-1223-ejeddf && git merge --no-edit origin/claude/wip-brain-notes-1223 && git merge --no-edit origin/claude/wip-brain-fixes-1223
   ```
   用合併，不 rebase，不強推。筆記那條的新檔還要加進 `crates/aibd/src/lib.rs`。
3. 重跑上面的測試、格式、語法、刀的定位，再跑一次整包。
4. 送安全審查（R17、R49：先列出全部入口）。
5. 問專案負責人。他同意，而且新的跑刀分組推上了，才開草稿 PR。不合併。
6. 其他問題照設計排好的順序接著改。
