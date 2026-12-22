# 交接:帳號接力(preview.27)

給接手開發的人。寫的時候還是**進度版,不是最後提交**;以草稿 PR #1038 開頭那段寫的為準。
沒有註明「沒驗證」或「推測」的,都跑過或讀過程式。

## 0. 先做這五步
1. **先讀**:第 5 節(測試和做到一半的)、第 9 節(下一步)。要改程式再讀第 4 節的流程和 docs/DEV-RULES.zh-TW.md。
2. **拿程式**:分支 `claude/relay-auto-continue-1222`。資料夾路徑裡**不要有 claude 這個字**(見第 10 節)。
   ```sh
   git clone https://github.com/ez2app/ez2-aib /build/src && cd /build/src && git switch claude/relay-auto-continue-1222
   ```
3. **確認是對的提交**:寫這份時 `git rev-parse HEAD` 是 `07e4982f4a472993d1e4bcb91882e043dba8aa32`;`git merge-base HEAD 3373c7675` 是 3373c7675;`Cargo.toml` 的版號是 0.2.0-preview.27。
4. **接著做**:第 9 節。
5. **不要動**:別人在跑的刀;沙箱與讀取名單、aib-knife、xtask、收據工具、換版腳本、*.sql、aib-sys、aib-core、aib-store、crates/aibd/tests/common。只開草稿 PR,不合併。

## 1. 要解決什麼
一席 AI 的帳號到上限、付款被拒或登入失效時,席不會自己接著做。這一版處理**同一品牌**的自動和手動換帳號;跨品牌留給下一版,要先寫設計、過安全審查。

規則:
- 「多帳號接力」沒開:只用主帳號,選項變灰並寫原因,存過的選擇都留著,正在跑的席不停。
- API Key:有設花費上限、而且 aibd 數得到花費,才會自動用。沒設上限的只有本人替某一席排在第一位才用。
- 手動「現在就換」要本人驗證,窗裡先列出會停什麼。
- 本人停掉的席,任何換帳號的動作都不會把它開回來。
- Claude 的席回到主帳號時,把自己的對話寫回主帳號的 Claude 資料夾,舊的那份留在旁邊。

## 2. 程式在哪裡
- 分支 `claude/relay-auto-continue-1222`,疊在 `claude/bot-batch6-9-integration` 的 3373c7675(preview.26)上;草稿 PR #1038。
- 看改了哪些檔:`git diff --stat 3373c7675 HEAD`。沒有資料表變更、沒有 Python、沒有新套件。

## 3. 做好了什麼、怎麼驗的
| 做了什麼 | 主要檔案 | 怎麼驗 |
|---|---|---|
| 到上限、付款被拒、登入失效都認得，同品牌自動換下一個 | account_relay.rs、usage.rs | 單元測試＋流程測試 |
| 頁面看到「到上限」會自己把席停掉，所以沒人接：接力開著就不停 | ws.js `autoStopFatal`、seat_input.rs `session_stop` | 頁面測試、流程測試 |
| API Key 有上限才自動用；沒上限的只有本人排第一位才用 | account_relay.rs `may_take` | 單元測試＋刀 |
| 「現在就換」：指紋窗列出會停什麼，之後多出的工作不會被砍 | account_relay.rs `pin_act`、`switch_now` | 單元＋流程測試 |
| 外掛沒開只用主帳號，選項變灰寫原因，以前存的留著 | account_relay.rs、r40-src.js、r40-relay.js | 單元＋頁面測試 |
| 你自己停的席、先休息的席，不會被任何換帳號動作開回來 | account_relay.rs `Stops`／`Moving`、sessions.rs `start_gated`、ghost_act.rs | 單元測試、複審 |
| 拖曳順序、用量格子、LOGO | r40-acct.js、r40-src.js、r40-sort.js | 頁面測試（**沒有在真瀏覽器看過**） |
| Claude 席的對話搬移，回主帳號時寫回並留舊檔 | seats.rs `carry_transcript` | 流程測試；審查單獨看過 |
| Grok／Copilot／Agy：工具印的 429 不再把帳號當額滿 | turn_wire.rs `run_turn`、account_relay.rs `stderr_said` | 單元測試 |
| Windows 3 項舊紅測試（copilot_box、grok_box、work_folder） | work_folder.rs `real_or_to_be` | 審過；**GitHub 的 Windows 還沒跑** |
| 23 個位址紅燈：真實位址 0 個（18 個示範主機、2 個版本號或壞格式、3 個圖示座標） | keyguard.rs 測試、plugin_sig.rs、aib-host.js | 檢查通過，ci.yml 那 4 把刀都擋得住；規則沒放寬 |
| 刀 LV14 以前永遠擋不住 | model_seen.rs 測試直接問上限 | 這把刀單獨跑過，擋得住 |
| 版本說明四種語言，含 preview.26 內容和退回 25／26 的步驟 | docs/aibd/RELEASE-NOTES-0.2.0-preview.27.md | 退回的說法對過 902a4b032（preview.25）的程式 |

## 4. 接力從頭到尾怎麼走（函式都在 crates/aibd/src）
1. **看到上限**：一輪結束，`usage.rs apply` 讀品牌程式自己的 result 行。失敗的字先給 `saw_rate_limit_seat` → `saw_quota` → `reading_in_book`，把帳號記成額滿（`limits`）或有問題（`trouble`：付款、登入），席放進 `waiting`。接著 `turn_ended` 記下「這一席是因為帳號而失敗」（`limit_failed`）。Grok／Copilot／Agy 另外經過 `turn_wire.rs formal_error`，stderr 經 `stderr_said`。
   - 正常回答、工具輸出、被切斷的回答（`result_is_answer`）都不會算。
   - 登入第一次被拒只換那一席，15 分鐘後可再試；同一輪 20 秒內的重複行只算一次；第二次才算整個帳號壞了，6 小時後再試（付款被拒也是 6 小時）。沒寫恢復時間的上限先猜 1 小時。
2. **外掛沒開**：`relay_unavailable` 回 `plugin_off`，`reading_kept` 只記帳號狀態，不排隊、不動席。
3. **排隊**：`ensure_started` 起一輪，對每個等候的席跑 `relay_one`。另外 `start_recompute` 每 30 秒看一次閒著而帳號已滿的席，倒數 30 秒（`seats_to_move`），再由 `share_out` 分到同類帳號（訂閱歸訂閱、Key 歸 Key）。
4. **能不能換**：`relay_ready` 和 `relay_wait.rs wait_why`：十分鐘內換過、全部額滿、佔著測試機、收據還沒回、還有背景工作，都先等（背景工作通常最多 30 分鐘）。
5. **兩種換法**：有交接檔 → `relay_go`（開新對話、先讀交接檔）；卡在上限寫不出交接檔 → `relay_rejoin`（同一段對話接著做）。
6. **停**：`stop_for_relay` 停之前再問一次 `seat_runs`；停完再問 `person_stopped`。
7. **選帳號**：`relay_pick` → `pick_in_chain` → `relay_to`，自動的都要過 `may_take`。一串接力裡每個帳號最多試一次。沒得選 → `nowhere_after_stop` 在原帳號開回來。
8. **搬對話**：`seats.rs carry_transcript`（只有 Claude）。兩邊都有新內容時，新的繼續，另一份留在旁邊（`.old-`）；不穿過連結；失敗就把最後幾輪用文字帶過去。其他品牌開新對話，送 `ANEW_LINE`。
9. **開**：`revive::rejoin_held` 或 `start_fresh` → `sessions.rs start_gated`。這裡是最後一道門：移動途中本人按過停（`stopped_while_moving`）就不開。開好後 `stopped_in_the_start` 再看一次。
10. **接著做**：送 `SWITCH_LINE`／交接檔第一行；排著的信在席開好、這一輪結束時照原本的流程送出。寫 `account.relay` 事件和 `last_relay`。
11. **帳號恢復**：等候中的席 `resume_freed`，送 `RESUME_LINE`。
12. **手動**：`pin_act`（seat_acct_pin，帶 `now`）→ 指紋窗 → `switch_now`。停用帳號：`disable_act` → `disable_stop_one` → `disable_rejoin`。

### 新的欄位和代碼
- 請求：`seat_acct_pin` 多 `ids`（整個順序）、`now`；`session_stop` 多 `auto`（頁面自己停的，不算本人停）。
- 回應：`acct_list` 多 `relay_unavailable`、每個帳號的 `trouble`／`retry_at`／`not_auto`；「現在就換」成功回 `switched`。
- `book.json` 多 `trouble`（舊版會忽略，下次寫檔時丟掉）；`seat_order`、`key_caps_usd`、`disabled` 是 preview.25 就有的。
- 拒絕代碼：`plugin_off`、`key_no_cap`、`key_spend_not_counted`、`seat_not_running`、`seat_work_changed`、`account_full`、`order_changed`、`lease_unknown`、`receipt_unknown`、`procs_unread`、`relay_goes_on`。
- 四種語言：頁面的字在 r40-i18n.js、r40-src.js（`moreOf`、`NO`）、r40-acct.js、r40-relay.js，中英日韓都有。aibd 打進席裡的那幾句（`SWITCH_LINE`、`ANEW_LINE`、`RESUME_LINE`）和指紋窗的字**只有中文**。

### 為什麼這樣設計
- **一份「帳號壞了」的名單**（`stops_account`）：以前標帳號和標席用兩份名單，對不上的字就讓席永遠等交接檔。
- **自動用的帳號只有一個關卡**（`may_take`）：避免從某條路漏掉，花到沒上限的 Key。
- **停是最後的話**：把檢查放在 `start_gated`，任何人要開席都會經過，不用在每條路各補一次。
- **「現在就換」的票綁整個順序和目標**；窗裡看過的工作可以停，之後新開始的不行。
- **寫回主帳號的對話**：不寫的話，回主帳號會掉最近的對話；所以寫，但舊的一定留。
- **stderr 只在那一輪失敗時才算**：工具也印在那裡；完全不讀又可能漏掉只印在 stderr 的真上限。

### 試過、後來不用的做法
- 用「某時間之後有沒有被停」判斷本人停席：會漏掉剛好在開的那一刻按停，改成 `Stops`（停、開、移動中三個記號）。
- 頁面停席時直接標整個席：舊頁面還顯示上一段時會標錯，改成用 `session_meant` 找真正在跑的那段。
- 從 stderr 讀付款或登入被拒：工具（例如 gh）也會印「沒登入」，改成只看那一輪自己的結果。
- 帳號已額滿就不理 stderr 的上限：同帳號的第二席會沒人叫醒，改成保留時間、照樣排隊。
- 對話檔直接覆蓋：會蓋掉另一邊的新內容，改成兩份都留。
- 刀名用 RG／RB：和別的檔案撞名，改成 SGO／SBK。

### 審查一輪一輪改了什麼
審查者每次都是沒寫過這份程式的人。H＝嚴重，M＝中等。
| 輪 | 找到 | 修在哪（刀名用現在的） |
|---|---|---|
| 1 | 5H 8M | 「現在就換」不能砍測試機、讀不到的工作、窗之後新開始的工作（SGO16、21–24）；沒開時說過的上限打開後要認得（SGO25）；本人停的席不排隊（SGO26）；停用後的舊記號不擋換帳號（SGO27）；沒上限的 Key 不會被排到第一（SGO28）、已在用的下次重開離開（SGO29）；沒開時排著的席不在別組開（SGO30）；對話複製失敗不丟舊檔、窗裡字太長要說共幾種 |
| 2 | 1H 8M | 停下的席不被開（SGO31、32）；重新打開外掛時先前排隊的席也走、倒數清掉（SGO33、34）；一次登入被拒不搬全部（SGO35）；沒開時停用不接到已停用的主帳號（SGO36）；agy 被切斷的回答不當錯誤（SGO37）；別組的讀數不擋主帳號的信（SGO38）；兩邊的對話都留 |
| 3 | 2H 5M | 接力停席時本人按停（SGO39、40）；同一輪的重複行只算一次（SGO41）；開新對話的品牌不因一次登入被拒就換（SGO42） |
| 4 | 1H 4M | 開席途中按停（SGO43）；舊頁面按停（SGO44）；第二次登入被拒要算（SGO45） |
| 5 | 2H 2M | 資料夾比較（WF25）、把停的檢查移到 `start_gated`（SGO46） |
| 6 | 1H 2M 4L | 停用時逐一處理途中被停的席（SGO47）；頁面關掉也會做完；`Moving` 只在真的拿到席時才記 |
| 7 | 1M 3L | 窗之後本人停的席（SGO48、49）；先休息算本人停；記號先放再放席 |
| 8 | 2M 5L | 已知恢復時間不被縮短（SGO54）；本人停的那一輪不算失敗；換了帳號不標錯（SGO55）；登入字不蓋掉前面的上限（SGO56） |
| 9 | 2M | 第二席也排隊；換帳號途中先休息（SGO57） |

**第九輪之後的修正沒有審查者看過**（提交 2f7394251，約 100 行）：`stderr_said` 改成保留已知時間並讓席排隊、`person_stops_moving` 和 ghost_act.rs 兩處呼叫。之後的提交只有測試。

沒修、當成已知的 LOW：排隊等空位的席在離開佇列那一瞬間按停會回 404（舊有的）；某些開席途中送到的舊停席會讓那一席這次不自動接力，下次開就好；重試到時間用完的上限不會標帳號。

## 5. 測試結果和做到一半的
- 雲端 Linux：`cargo test -p aibd` 沒有新增失敗（完整那次跑在推送前的內部版本；之後只重跑相關測試：5dc0f31ef 上 331 項單元測試和 8 個流程測試檔全過，07e4982f4 改到的 4 個舊測試檔也過）。頁面測試 10227 項全過。
- 有 17 個在這台雲端過不了，preview.26 上同名也過不了：
  - 缺 ssh／ssh-keygen：單元 ez2_host、host_sampler、trusted_hosts 各 1；流程 ez2_host_page、repo_push、owner_batch_collect_all、site_revoke_page、site_revoke_run 各 1（aib-seathook 的 keyguard 另有 3 個）
  - 用 root 跑：單元 passphrase_keep、persona_write 各 1；流程 linux_reaper 1
  - 這台的 git 是包裝過的：單元 seat_worktree 3、send_back 1
  - 流程 tree 1、work_folder_restart 1（原因是推測：行程樹、沒有 codex）
- 語法檢查（clippy，警告當錯誤）：Linux、Windows、Mac 三個目標在 07e4982f4 都過。Windows、Mac 只是檢查，不是實機。
- **Mac 還沒驗**：草稿 PR 的 macOS 那格不會真的跑，綠燈不算。
- **Windows 還沒驗**：GitHub 被別的跑刀佔滿，#1038 還在排隊。preview.26 在 Windows 是 3830 過、3 沒過，就是上面那 3 項。
- **GitHub 的套件安全檢查（cargo-audit）是紅的，只有一筆**：fips204 0.5.0（RUSTSEC-2026-0682）。preview.26（3373c76）同樣紅、同一筆；修正在另一個 PR #1037（升到 0.5.1），不放進這版。
- **不要在 Linux 跑沒修過的 aib-lease tests/run.rs，也不要跑整個專案的測試**：它用 `kill -KILL -<群組>`，Linux 的 procps 會把某些群組編號讀成「所有程序」，**整台機器的程式都可能被停掉**。修正是提交 54e869af70d8685e717f878fdc0fa0177ca3ca14（只在那個測試加 `--`），已放進這個分支（5dc0f31ef）；先確認你手上的版本有它。我這邊沒跑過這個檔，只確認編得過。

做到一半的：
1. **只剩等 GitHub**：#1038 的 Linux 完整測試、Windows 那 3 項、文件檢查。
2. 89 把新的和重新定位的刀全部擋得住。第一輪有 6 把沒擋住（SGO1、SGO15、SGO33、SGO34、SGO39、SBK3），都是**測試寫得太鬆**，程式沒有漏；測試補好後單獨重跑，都擋得住。
3. SBK3 改的是刀本身：「現在就換」的票綁兩樣東西，窗裡的字和 `ids`／`now`。刀只弄壞後者時，前者仍會擋，所以流程測試不會紅。現在弄壞的還是同一行，改由直接看票內容的單元測試來驗。窗裡的字那一道由 `owner_ok::tests::a_record_approves_only_this_act_once_before_it_expires`（other_resource）守著，有測試、沒有專屬的刀。
4. 順手修好 4 個舊的（preview.26 就在）：host_plugin.rs 的測試沒放第二個本機名稱；static_files.rs 的 web-live 測試沒算到 r40/ez2.html，本來就紅；ws-static 少查「有卡片時不該說沒有」；knives-14-threads.sh 的 TH8 指到已經不用的那一行，改指 `move_read_mark`。舊的那個分支 `(false, None)` 現在沒有刀。

## 6. 刀
新的刀在 `crates/aibd/knives/knives-relay-goes-on-1222.sh`(SGO1–SGO57)、`knives-relay-back-1222.sh`(SBK1–SBK5)、`knives-work-folder-18992.sh` 的 WF25;另外有約 26 把因為程式改了而重新定位,用 `git diff 3373c7675 HEAD -- crates/aibd/knives` 看。
共 89 把，全部擋得住：83 把在 2f7394251 試，SGO1、15、33、34、39 在 61bb33197 試，SBK3 在 a72858021 試。LV14 另外單獨試過，擋得住。

## 7. 已知限制
- 測試機的狀態讀不到時，自動接手照舊進行（手動換會擋）。
- 一輪做到一半被換掉，那一輪的 Key 花費不會計入。
- 只有 Claude 的 Key 會回報花費；其他品牌的 Key 設上限也擋不住，所以從不自動用。
- 一輪因為別的原因失敗，同時工具又印了 429，帳號還是會被當成額滿一小時。
- 換版前就排在第一位的無上限 Key，仍算本人選的，不會再問一次。
- codex、grok、copilot、agy 換帳號是開新對話；只有 Claude 會帶對話過去。
- `~/.claude/projects` 如果是連結，不會寫進去，只把最後幾輪用文字告訴它。
- 退回舊版不會還原已寫回 `~/.claude` 的對話；舊檔在旁邊（`.old-`）。
- 沒量過的帳號（Copilot、Grok、沒在用的）格子是空的，寫「沒量過」。
- **AI 自己開始的那種回合，aib 看成閒著**：`in_turn` 只認「有人送字進去、結果還沒回來」。所以手動「現在就換」或閒置倒數，仍可能切到 AI 自己開始的回合。這版**沒有解決**；有背景程式在跑時會先等，能擋掉一部分。沒有實測。
- aibd 打進席裡的句子和指紋窗的字只有中文。

## 8. 換版和還原
- 接力沒開時,aibd 重開後,用別組帳號的席會回主帳號,Claude 的對話帶過去;主帳號已滿就停在那裡。
- 打開接力**之前**,先替沒上限的 Key 設上限,或按「緊急停用」。設上限要接力開著;緊急停用隨時可按。
- 退回 preview.25／26 的步驟寫在 docs/aibd/RELEASE-NOTES-0.2.0-preview.27.md 的「更新前先知道」。

## 9. 接下來照這個順序
1. 刀已經跑完。之後若改了程式或測試,只重跑受影響的刀。
2. 看 #1038 的 GitHub 結果:Linux 完整測試、Windows 那 3 項、文件檢查。紅的先跟 3373c7675 比。
3. 改了程式就重跑:
   ```sh
   cargo fmt --all -- --check
   cargo clippy -p aibd -p aib-seathook --all-targets --locked -- -D warnings
   cargo test -p aibd --lib --locked -- turn_wire usage:: account_relay work_folder model_seen plugin_sig reply_back copilot_box grok_box seat_input sessions ghost
   cargo test -p aibd --locked --test seat_acct_pin --test seat_acct_order --test acct_use_owner --test limit_card_page --test turn_usage_limit --test seat_restart_account_folder --test acct_key_book
   node apps/web/test/ws-static.test.cjs
   python3 -I scripts/check-ip-literals.py
   cargo run -q -p aib-xtask -- knife-anchors
   cargo run -q -p aib-public-leak -- --repo . --base 3373c7675 --head HEAD
   ```
4. 都過了才在 PR 上寫「最後提交」和 40 碼;之後不再改,改了整輪刀作廢。
5. 實機看過才算完:拖曳手感、LOGO 提示、版面、真的到上限時會不會接,目前都只有自動測試。
6. 下一版:跨品牌。換品牌一定是新對話,要先交接;各品牌的登入和花費規則不同;「為什麼不能用」的代碼(`relay_unavailable`)已經留好。

## 10. 踩過的坑
- **編譯路徑裡有 claude 這個字**，測試的假程式會被當成真的 Claude，46 個流程測試只因為這樣就沒過 38 個。放在 `/build` 之類的路徑。
- **記憶體**：15 GB 的機器上，編一次 aibd 測試約要 5 GB，最多同時兩份；第三份會被系統砍掉，刀會顯示「沒擋住、rc=101、failed=[]」，那其實是沒編成。
- **硬碟**：用 `CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`；跑刀開 `CARGO_INCREMENTAL=1`，一把約 40 秒。
- 記憶體不夠也會讓編譯看起來像卡住；先看 `free -g`，不要再開一份。
- 大範圍取代測試檔時，把別的檢查一起刪掉過；改完用「reason:」字樣對一次有沒有少。
- 正在跑的 shell 腳本不要覆寫它的檔案，bash 會讀到一半的新內容。
- Windows／Mac 的語法檢查要用假的 `cc`／`ar`，只設 `CC_<目標>`、`AR_<目標>`，不要放進 PATH。
- 推到 #1038 會取消這個分支自己排隊或進行中的 GitHub 工作；推之前先看有沒有正在跑的。
- 這幾類檔案這版沒動，也不要動：沙箱與讀取名單、aib-knife、xtask、收據工具、換版腳本、*.sql、aib-sys、aib-core、aib-store、crates/aibd/tests/common。

