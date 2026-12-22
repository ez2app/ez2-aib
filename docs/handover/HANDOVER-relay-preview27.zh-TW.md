# 交接:帳號接力(preview.27)

給接手開發的人。這一版要用的提交是 `68167a1f2823292ea7acaaa8d7278bca0df49e15`,在分支 `claude/relay-auto-continue-1222-final`;草稿 PR #1038 在 12-23 00:37 已推成同一個提交。不要再推那條分支:會取消正在跑的測試。
沒有註明「沒驗證」或「推測」的,都跑過或讀過程式。

## 0. 先做這五步
1. **先讀**:第 5 節(測試和做到一半的)、第 9 節(下一步)。要改程式再讀第 4 節的流程和 docs/DEV-RULES.zh-TW.md。
2. **拿程式**:分支 `claude/relay-auto-continue-1222-final`。資料夾路徑裡**不要有 claude 這個字**(見第 10 節)。
   ```sh
   git clone https://github.com/ez2app/ez2-aib /build/src && cd /build/src && git switch claude/relay-auto-continue-1222-final
   ```
3. **確認是對的提交**:`git rev-parse HEAD` 是 `68167a1f2823292ea7acaaa8d7278bca0df49e15`;`git merge-base HEAD 3373c7675` 是 3373c7675;`Cargo.toml` 的版號是 0.2.0-preview.27。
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

### 五個品牌怎麼說「不能用了」，aib 怎麼接
「倒數後換」＝先等 30 秒的時鐘看到、再顯示 30 秒倒數（可按「這次不換」），所以實際約 1 到 2 分鐘；要有同品牌、可自動用的另一個帳號。第二、第三席跟第一席一樣，除非另外寫。

| 品牌 | 怎麼說 | 原文（出處） | 認得 | 會怎樣 |
|---|---|---|---|---|
| Claude | result 行：額滿 | You've hit your weekly limit · resets …（實機錄到，測試台檔） | 是 | 馬上換，對話帶過去 |
| Claude | result 行：429、402、登入失效 | API Error: 429 …、payment is past due、authentication_failed、Not logged in（實機） | 是 | 馬上換，對話帶過去 |
| Codex | `turn/completed` 失敗：額滿 | You've hit your usage limit …（實機；codex 0.173.0 對測試伺服器跑，dev.to its-tahir） | 是（這次才接上） | 倒數後換 |
| Codex | 同上，`codexErrorInfo` = `usageLimitExceeded` | openai/codex 62416、pingdotgg/t3code 10472 | 是 | 倒數後換 |
| Codex | 團隊方案沒有額度、到花費上限 | Your workspace is out of credits …、You hit your spend cap …（t3code 10472、dev.to） | 是 | 倒數後換 |
| Codex | 登入失效 | `unauthorized`、access token could not be refreshed（t3code 23720） | 是 | 第一次：等 15 分鐘；第二次被拒：倒數後換 |
| Codex | 只寫 429 | exceeded retry limit … 429 | 是 | 先等，最多一小時，再叫它接著做；帳號已知還要一小時以上才恢復：倒數後換 |
| Agy | result 行：額滿 | Individual quota reached … Resets in 118h1m6s（1.5.19 實測；google-antigravity/antigravity-cli 1018） | 是（這次才認得，也讀得到時間） | 倒數後換 |
| Agy | 只寫 RESOURCE_EXHAUSTED | 同上 1018 | 是 | 先等；帳號已知要更久：倒數後換 |
| Agy | 登入失效 | authentication failed or timed out（1.5.19 實測） | 是（這次才認得） | 第一次等 15 分鐘，第二次倒數後換 |
| Copilot | `session.error` 後面接空的 result | 402 {"error":{"message":"You have no quota","code":"quota_exceeded"}}、Quota exceeded. Upgrade to increase your limit（github/copilot-cli 730、3431） | 是（這次才把兩行接起來） | 倒數後換 |
| Copilot | 只印在 stderr | 同上 | 是（只認它自己的字） | 倒數後換 |
| Copilot | 登入失效 | No authentication information found（GitHub 官方文件） | 只有寫在 `session.error` 時 | 同 Codex；**若只印在 stderr，不認得** |
| Grok | `error` 行：額滿 | You've reached your free Grok Build usage limit for now、403 內文 run out of credits（Pullwright/agent-ops 2246，引自 grok-build 原始碼） | 是 | 倒數後換 |
| Grok | 付費方案用完、登入失效 | **找不到可靠原文** | 只有剛好含 429／402／usage limit 時 | 已知限制 |
| 五個品牌 | 付款被拒 402 | status 402、payment_required、insufficient credits | 是（result 或錯誤行） | Claude 馬上換，其他倒數後換 |

- **閒著的席**：Claude 照舊，帳號額滿就倒數後換。其他四個品牌只有帳號還要一小時以上才恢復時才換；一小時內會恢復就留著，不丟對話。
- **工具印的字**：stderr 只認品牌自己的那幾句，npm、gh 印的 429 或別家的 quota 不會讓席換走（但那一輪如果剛好也失敗，帳號仍會被當成額滿一小時）。
- **全部帳號都用完**：不會來回一直換。同一串接力每個帳號只試一次；沒寫恢復時間的，第二次起改成 6 小時才再試。
- **要在實機上錄的**（之後遇到時，把那一行原文留下來就好，不用刻意弄到額滿）：Grok 付費方案用完、Grok 登入失效、Copilot 登入失效各印了什麼、印在哪裡。

### 新的欄位和代碼
- 請求：`seat_acct_pin` 多 `ids`（整個順序）、`now`；`session_stop` 多 `auto`（頁面自己停的，不算本人停）。
- 回應：`acct_list` 多 `relay_unavailable`、每個帳號的 `trouble`／`retry_at`／`not_auto`；「現在就換」成功回 `switched`。
- `book.json` 多 `trouble`、`said_used_up`（舊版會忽略，下次寫檔時丟掉）；`seat_order`、`key_caps_usd`、`disabled` 是 preview.25 就有的。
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
| 10 | 1M 4L | Grok／Copilot／Agy 的第二席撞到額滿會白等 |
| 11 | 2H 5M | 第一種改法（多做一套倒數）不夠：**Codex 失敗的那一輪根本沒送到接力**、Agy 的額滿字認不得；改成五個品牌走同一條路（SGO58–74） |
| 12 | 1H 3M、之後 5M | 一席的 429 不該讓同帳號閒著的席也換走（SGO75、76）；全部用完時不每小時繞一圈（SGO77）；沒開時被拒的席、停用帳號上的席也要走（SGO81–83）；工具印的字不能說帳號用完（SGO80） |
| 13 | 1H 2M | 手上有工作的席，倒數卡會一直重複跳（SGO87） |
| 14 | 4M | 換失敗的席十分鐘後再倒數（SGO89）；自己動不了的席不倒數（SGO90）；倒數用過就算完（SGO91） |
| 15 | 0H，沒有擋路的 | 剩下幾個輕的，寫在已知限制 |

第九輪之後的修正，第十輪起都有沒看過的審查者看過。最後一個程式提交由第十五輪看，沒有擋路的。

沒修、當成已知的 LOW：排隊等空位的席在離開佇列那一瞬間按停會回 404（舊有的）；某些開席途中送到的舊停席會讓那一席這次不自動接力，下次開就好；重試到時間用完的上限不會標帳號。

## 5. 測試結果和做到一半的
- 雲端 Linux：最後提交的內容用空的家目錄跑過整包 `cargo test -p aibd`，沒有新增失敗；家目錄沒有多出任何 aib 的檔。
- 有 17 個在這台雲端過不了，preview.26 上同名也過不了：
  - 缺 ssh／ssh-keygen：單元 ez2_host、host_sampler、trusted_hosts 各 1；流程 ez2_host_page、repo_push、owner_batch_collect_all、site_revoke_page、site_revoke_run 各 1（aib-seathook 的 keyguard 另有 3 個）
  - 用 root 跑：單元 passphrase_keep、persona_write 各 1；流程 linux_reaper 1
  - 這台的 git 是包裝過的：單元 seat_worktree 3、send_back 1
  - 流程 tree 2（行程樹；其中一項時好時壞，preview.26 在同一台也一樣）。work_folder_restart 已修好：Codex 沙盒開發只有 macOS 有，測試以前沒分開寫
- 語法檢查（clippy，警告當錯誤）：Linux、Windows、Mac 三個目標在最後提交上都過。Windows、Mac 只是檢查，不是實機。
- **Mac 還沒驗**：草稿 PR 的 macOS 那格不會真的跑，綠燈不算。
- **Windows**：GitHub 的真 Windows 在 05f4a2158 跑過單元測試，3,863 過、2 沒過（測試的路徑寫法，最後提交已改好）；preview.26 是 3,830 過、3 沒過。流程測試還沒在真的 Windows 上跑過，最後提交要進 #1038 之後才會在那裡跑。
- **GitHub 的套件安全檢查（cargo-audit）是紅的，只有一筆**：fips204 0.5.0（RUSTSEC-2026-0682）。preview.26（3373c76）同樣紅、同一筆；修正在另一個 PR #1037（升到 0.5.1），不放進這版。
- **不要在 Linux 跑沒修過的 aib-lease tests/run.rs，也不要跑整個專案的測試**：它用 `kill -KILL -<群組>`，Linux 的 procps 會把某些群組編號讀成「所有程序」，**整台機器的程式都可能被停掉**。修正是提交 54e869af70d8685e717f878fdc0fa0177ca3ca14（只在那個測試加 `--`），已放進這個分支（5dc0f31ef）；先確認你手上的版本有它。我這邊沒跑過這個檔，只確認編得過。

第三版補上的事（17:13 之後）：
1. **五個品牌都接得上了**。之前只有 Claude 完整：Codex 用 `turn/completed` 結束一輪，不是 result 行，所以失敗的原因沒人聽到；Copilot 先說原因、再給空的 result；Agy 的額滿字不在名單裡。現在三種都送到同一個地方（`turn_ended`），表在第 4 節後面。
2. **換的方式**：Claude 馬上換、對話帶過去。Codex、Copilot、Grok、Agy 換帳號是新對話，所以先倒數、可以按「這次不換」，實際約 1 到 2 分鐘。
3. 新增一個從頭到尾的測試 `crates/aibd/tests/codex_goes_on.rs`（約 90 秒）：額滿 → 看到倒數 → 換到第二個帳號。它抓到 aib 剛啟動的前 3 分鐘不會倒數，已修。
4. 刀：清單上和動到的 225 把、`knives-dev-flow-now` 和 `-tree` 整支 237 把，共 462 把，開 `RUSTFLAGS="-D warnings"` 重切，全部擋得住，紅的理由逐把對過。先前沒開這個設定，有 18 把其實編不過，指定的測試沒跑到，等於沒驗；跑刀引擎自己不開，跑的機器要先設好。全部 19318 把的整輪還沒跑。
5. **還沒驗**：GitHub 上最後提交的測試 12-23 00:37 開跑、還沒跑完（舊的 14 組刀會撞 300 分鐘上限）；真的 Windows 上編譯和 clippy 過了，測試還在跑；**Mac 還沒驗**；真的帳號、真的瀏覽器都還沒試。最後提交的內容在雲端 Linux 用空的家目錄跑過 aibd 的單元測試和全部流程測試，沒過的都不是這版造成的。發公開版時，要在那個提交上重跑完整 Windows。
6. SBK3 改的是刀本身：「現在就換」的票綁窗裡的字和 `ids`／`now` 兩樣。弄壞後者時前者仍會擋，所以改由直接看票內容的單元測試來驗。窗裡的字那一道由 `owner_ok::tests::a_record_approves_only_this_act_once_before_it_expires` 守著，沒有專屬的刀。
7. 順手修好 4 個舊的（preview.26 就在）：host_plugin.rs、static_files.rs、ws-static 的測試，和 knives-14-threads.sh 的 TH8（改指 `move_read_mark`；舊分支 `(false, None)` 現在沒有刀）。

## 6. 刀
新的刀在 `crates/aibd/knives/knives-relay-goes-on-1222.sh`(SGO1–SGO91)、`knives-relay-back-1222.sh`(SBK1–SBK5)、`knives-work-folder-18992.sh` 的 WF25;另外有約 26 把因為程式改了而重新定位,用 `git diff 3373c7675 HEAD -- crates/aibd/knives` 看。
第二版那 89 把全部擋得住(83 把在 2f7394251 試,SGO1、15、33、34、39 在 61bb33197 試,SBK3 在 a72858021 試),LV14 也擋得住。第三版新增 SGO58–SGO91;連同動到的舊刀都擋得住,見第 5 節。

## 7. 已知限制
- **Grok、Copilot、Agy 一直重試到 10 分鐘上限才被停**：不算額滿（分不出是工具還是帳號的 429），那一席要按「現在就換」。版本說明四種語言都寫了。
- 額滿但沒說什麼時候恢復的（Copilot、Grok、Codex 團隊額度）：先等 1 小時，再被拒就等 6 小時。中間加買了額度，要重新登入那個帳號才會馬上再試。
- Grok 付費方案用完、Grok 和 Copilot 登入失效的原文沒有找到，要在實機遇到時錄下來。
- Codex「某個模型用完」的訊息，會把整個帳號當成額滿。
- 以前按過「這次不換」的席，之後再撞額滿也不會自己倒數，要本人在那一席做點什麼才會恢復。
- 品牌自己的額滿字如果是從檔案內容印到 stderr（例如在這個專案裡跑測試），那一輪又剛好失敗，會跳一次倒數。
- 測試機的狀態讀不到時，自動接手照舊進行（手動換會擋）。
- 一輪做到一半被換掉，那一輪的 Key 花費不會計入。
- 只有 Claude 的 Key 會回報花費；其他品牌的 Key 設上限也擋不住，所以從不自動用。
- 一輪因為別的原因失敗，同時工具又印了 429，帳號還是會被當成額滿一小時。
- 換版前就排在第一位的無上限 Key，仍算本人選的，不會再問一次。
- codex、grok、copilot、agy 換帳號是開新對話；只有 Claude 會帶對話過去。
- `~/.claude/projects` 如果是連結，不會寫進去，只把最後幾輪用文字告訴它（續接舊對話時，新版 Claude Code 可能看不到，見下面那條）。
- 退回舊版不會還原已寫回 `~/.claude` 的對話；舊檔在旁邊（`.old-`）。
- 沒量過的帳號（Copilot、Grok、沒在用的）格子是空的，寫「沒量過」。
- **AI 自己開始的那種回合，aib 看成閒著**：`in_turn` 只認「有人送字進去、結果還沒回來」。所以手動「現在就換」或閒置倒數，仍可能切到 AI 自己開始的回合。這版**沒有解決**；有背景程式在跑時會先等，能擋掉一部分。沒有實測。
- aibd 打進席裡的句子和指紋窗的字只有中文。
- **接力開著時，額滿的席留著等換帳號**：定時句子到點仍會打進去、當場失敗，紀錄卻記成已送出。不會弄亂接力。讀程式看到，沒實測。
- **續接時 Claude 看不到新的附加提示**（preview.26 就這樣）：Claude Code 2.1.265 起，`--resume` 沿用對話第一次記下的系統提示，要到壓縮或新對話才換。影響換帳號時搬不過去的最後幾輪、改過的人格卡和模式說明；真正的權限不受影響。讀程式和官方 CLI reference 看到，沒實測。下一版：缺的那幾句改接在接力第一句話後面；人格卡和模式說明先實測 `--system-prompt-snapshot off`。
- **測試會不會碰到真的家目錄**：最後提交之前的版本有兩個單元測試會寫執行者的 `~/.ez2-aib/state/accounts/book.json`，不要在有真 AIB 的電腦上跑；最後提交已改好，還有 9 個測試只讀不寫，跑刀的機器請用乾淨的家目錄。

## 8. 換版和還原
- 接力沒開時,aibd 重開後,用別組帳號的席會回主帳號,Claude 的對話帶過去;主帳號已滿就停在那裡。
- 打開接力**之前**,先替沒上限的 Key 設上限,或按「緊急停用」。設上限要接力開著;緊急停用隨時可按。
- 退回 preview.25／26 的步驟寫在 docs/aibd/RELEASE-NOTES-0.2.0-preview.27.md 的「更新前先知道」。

## 9. 接下來照這個順序
1. **第一步:看 #1038 上最後提交的結果**(12-23 00:37 推入;前一個提交的 14 組刀已停,沒有新的沒擋住)。真的有漏洞才改程式,改了就不再是最後提交,受影響的刀和審查要重來。**在 GitHub 跑刀一定要分組,不要再用舊的 14 組**:每組 300 分鐘跑不完。
2. 看 #1038 的 GitHub 結果:Linux 完整測試、Windows 那 3 項、文件檢查。紅的先跟 3373c7675 比。
3. 改了程式就重跑:
   ```sh
   cargo fmt --all -- --check
   cargo clippy -p aibd -p aib-seathook --all-targets --locked -- -D warnings
   cargo test -p aibd --lib --locked -- turn_wire usage:: account_relay work_folder model_seen plugin_sig reply_back copilot_box grok_box seat_input sessions ghost
   cargo test -p aibd --locked --test seat_acct_pin --test seat_acct_order --test acct_use_owner --test limit_card_page --test turn_usage_limit --test seat_restart_account_folder --test acct_key_book --test codex_goes_on
   node apps/web/test/ws-static.test.cjs
   python3 -I scripts/check-ip-literals.py
   cargo run -q -p aib-xtask -- knife-anchors
   cargo run -q -p aib-public-leak -- --repo . --base 3373c7675 --head HEAD
   ```
4. 最後提交已定(見開頭),不再改;改了整輪刀作廢。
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

