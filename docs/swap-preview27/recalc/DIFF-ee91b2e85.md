> **進度版，公開摘要；完整版在專案內。**（2026-12-22）

# 第二席對排刀單那一席的練習答案（ee91b2e85）：逐把比的差異（整合串，12-22 16:2x，練習，不算數）

## 先後順序（照說明）
1. 16:12 用 r1 工具（`recalc.sh` sha256 8d47dc1e…006fd、`sensitive-files.txt` ba6f56a7…339d）算 ee91b2e85，存成 `recalc-ee91b2e85.tsv`（b8b18b88…f331）。
2. 存好之後才打開他們的 逐把名單和開跑條件草稿。
3. 比完發現自己四個錯，另存 r2（`recalc-r2.sh` e2b0a8cc…、`sensitive-files-r2.txt` 93b57fa1…、結果 `recalc-r2-ee91b2e85.tsv` 7ca5e6c9…）。r1 的檔原樣留著。r2 改了什麼見 METHOD.md。

## 數字
| | r1 對他們 | r2 對他們 |
|---|---|---|
| 兩邊都先跑 | 13,548 | 13,887 |
| 兩邊都這次不跑 | 4,431 | 4,266 |
| 他們不跑、我先跑 | 569 | 734 |
| 他們先跑、我不跑 | 726 | 387 |
| 他們有、我沒有（引擎讀不到） | 41 | 0（r2 以 3 個刀檔列出，把數沒數） |

照說明「不同的一律先跑」：r2 合起來先跑 15,008 把加 3 個刀檔（41 把），這次不跑 4,266 把。
照 R39 原文仍是全部先跑（送字那條路、Cargo 版號行、主程式算法、成績與引擎），這四點他們的條件草稿 r2 第 4 節都寫了，要安全席寫定。

## 他們先跑、我不跑（r2 剩 387 把）：差在定義
| 他們的理由 | 把數 | 差在哪 | 例子 |
|---|---|---|---|
| 建置與資料表檔（含「測試檔算不出」） | 223 | 他們把 Cargo.toml、Cargo.lock 當建置檔，拉進 xtask 和 aib-knife 的刀；我照說明第 3 點把「只改版號行」當不算。這兩個套件在永遠重清單的「改了就全部跑」裡，但它們本身沒改。 | k00825beb596f0187 knives-run-knives.sh:50；k00996521eb184a3d knives-count-file-18992.sh:18；k00b1690e6dd5187d xtask knives-precheck.sh:14 |
| 席位啟動與送字 | 61 | 他們的敏感清單比我寬：aib-dmq、aib-dmq-store（訊息佇列）、aib-drive 的 store queue。我沒列。 | k01b54ffde60eaa08 aib-drive knives-store-queue.sh:12；k0670e14648e909b7 aib-dmq-store knives-01-cli.sh:38；k05c5288d20649d0c aibd.yml:2255 |
| 登入與接力 | 53 | 同上：aib-cloud-host 的 loginlink.rs、usagecmd.rs，aib-cloud 的 quota.rs，aibd 的 consent_agent.rs。我沒列。 | k0937440ccf6cf1ec knives-consent-agent-6770f.sh:13；k0ebe091edaba745a aib-cloud knives-cloud-decision-3.sh:438 |
| 永遠重同組 | 19 | 分組方式不同：他們把 egress、agy 工作席、host_ssh、managed_test 這類算進碰到的組；我照清單的值分組，這幾個檔所屬的組沒改到。 | k004a455fb2738269 knives-52-egress-review.sh:24；k1d1b336a2c9d7906 knives-agywork-001c4.sh:19 |
| 用到改過的模組 | 17 | 他們第 5 條明寫「aib-plugin 的刀」都算；我的「直接用到」只套在 aibd。aib-plugin 的 card.rs、info.rs 有改，測試 plugin.rs 用到它們。 | k01fb364c98070330、k0244c1db77b5259d、k1c230987627561cf（knives-01-plugin.sh） |
| 沙盒與權限 | 7 | 他們把 platform/fork_watch.rs、aib-store 的 perm_templates.rs 算沙盒；我沒列。 | k2b8eaf50482869b8 aibd.yml:1636；k60d0cadb8ae1bb93 aibd.yml:1606 |
| 只能在 Mac 跑 | 6 | 工作流程裡 macOS 才跑的步驟；我只看清單種類有沒有 macos，沒看步驟跑在哪。 | k30c3cc413e6aa8f7 aibd.yml:991；k8fe805075ba30815 aibd.yml:981 |

## 我先跑、他們不跑（r2 734 把）：多半是我讀得比較寬
| 我的第一個理由 | 把數 | 差在哪 | 例子 |
|---|---|---|---|
| 永遠重整組改過 | 291 | 我照清單的值分組（例如「送字與訊息」「刪除與停程式」「權限、沙盒、拒讀」），組裡任一檔改過，刀寫到組裡任一檔就先跑。他們的分組可能是按套件或更窄。 | k00000d2713ec88a7 knives-merge-notes.sh:65；k00b47f39e956cf04 knives-dev-flow-brings-9ad07.sh:165 |
| 永遠重核心 | 251 | **r2 讀錯（統籌席指出）**：清單 core 的值「整個套件」是分組名，不是「整個套件都算核心」；核心只有 core 列出的檔（aib-sys 9 個、aib-approve 7 個，aibd 等其他檔）。我把 aib-sys、aib-approve 整個套件都當核心。r3 已改。逐把讀刀自己那一行和輔助函式、對測試所在檔後，**這 251 把裡真的改到或測到核心檔的是 0 把**，沒有一把算他們漏。原本寫「我認為他們要改」是錯的，已撤回。 | k00a79d573870691b aib-sys knives-endone-18992.sh:28；k00fdd43fc47bd94f knives-winsetup-90856.sh:12 |
| 測試讀的資料檔改過 | 228 | r2 新加：測試檔用 include_str! 或字串寫到的檔改過。我照三種位置解讀路徑，比較寬。 | k03f1581dd78d7c80 knives-receipt-gate.sh:96；k015f9cf12ff92deb aibd.yml:3257 |
| 敏感路徑整條都跑 | 223 | r2 新加，照他們第 4 條的意思。我的清單有 seats.rs、sessions.rs、workspace.rs 等整檔，所以寫到這些檔的刀都算。 | k0357131449fa4677 knives-34-work-audit.sh:129；k03ad5fcf27a9bf39 knives-dev-flow-rules-9ad07.sh:98 |
| 產品或測試檔改過 | 276 | 我讀 .sh 刀是整個刀檔寫到的路徑，比一把一把讀寬。例：knives-09-wake.sh 檔裡別處寫到 aibd 的 timers.rs。 | k00f056e1f57fd964、k0355c14c63f4f6ee（aib-drive knives-09-wake.sh） |
| 主程式直接用到 | 72 | 我看整個測試檔寫到的 crate::模組，他們可能只看那個測試函式。 | k071779bbf798bfc1 knives-nowin-pair-216d5.sh:13；k079c05e1f03d8e94 knives-agywork-001c4.sh:21 |
| 共用測試夾改過 | 72 | aibd 的 tests/ 有改，測試在 tests/ 下我就全算。 | k03bb1817e263e61f knives-dev-flow-checks-9ad07.sh:187 |
| 判不了 | 68 | 我找不到測試函式（多半是 .cjs 頁面測試、或名字是巨集組的），一律先跑。 | k04ee1a65767f9fa9 aib-accept knives-by-hand-devflow-walk.sh:49；k08113f78778f2862 knives-r40-lamp.sh:75 |
| 刀檔改過 | 2 | 我是整個刀檔改過就全算；他們是一把一把比字。R39 寫「刀的字改過」，他們的讀法比較貼原文。 | kd5b6fb40267ea941 knives-seat-clear.sh:67；kf351dc894048eb01 knives-talk-open-18992.sh:102 |
（一把刀可以有好幾個理由，上表各列加起來會大於 734。）

## 要逐檔談的
1. 敏感清單：雙方各自列的檔合起來用，並請安全席定。他們多的：aib-dmq、aib-dmq-store、aib-drive store queue、aib-cloud-host loginlink 與 usagecmd、aib-cloud quota、consent_agent、platform/fork_watch、perm_templates。我多的：seats.rs、sessions.rs、workspace.rs、work_folder.rs、guard.rs 等整檔、aib-seathook、aib-login-ticket、aib-consent，和 `docs/policy/aibd-spawn-allow.tsv`。
2. ~~永遠重核心「沒改也跑」：他們這次沒照字面跑。~~（r2 讀錯，撤回；見上表）
3. Cargo 版號行：他們拉進 xtask、aib-knife，我沒拉；兩邊都等安全席。

## 沒做的
- 沒逐把讀他們的「為什麼」對不對，只按類別看。
- 他們的計畫、小程式、ASK 檔沒打開。
- 30 把抽樣還沒做（要等最後提交和開跑條件）。

## r3（16:2x，只改永遠重核心的讀法）
- r3 工具 `recalc-r3.sh`（sha256 59700a5f…），結果 `recalc-r3-ee91b2e85.tsv`（1235aeec…）。照說明定義：先跑 14,509（含 3 個刀檔列）、這次不跑 4,768。
- r3 對他們：兩邊都先跑 13,878、都不跑 4,372、他們不跑我先跑 628、他們先跑我不跑 396。照「不同的一律先跑」，這次不跑剩 **4,372** 把。
- 我先跑、他們不跑的 628 把裡，仍有 111 把帶「永遠重核心」理由：是我把整個刀檔寫到的路徑都算成那把刀的產品檔（寬讀，統籌席說先不動），不是核心清單讀錯。
- 他們先跑、我不跑多了 9 把（387 → 396）：r2 因整個 aib-sys、aib-approve 當核心而先跑，r3 不再先跑，而他們因別的理由先跑。照規則這些仍算先跑。
- 251 把的逐把核對：讀刀那一行（或它呼叫的輔助函式定義那一行）寫的檔當作它改的檔，再看測試所在檔；兩者都不在 core 的 16 個檔裡。

## r4、r5 對排刀單那一席 r2（16:4x，練習，不算數）
- 他們 r2因「執行時才讀檔」多 29 把先跑：這 29 把在我們 r4、r5 都是先跑，沒有漏。其中 kd27503b293116c07（aib-sys test_only_calls 會掃各套件）在 r3 是碰巧先跑，r5 起是因為「讀到自己套件以外」先跑。
- r4 移了 1,109 把，太寬（見 METHOD.md r4）；r5 改成只移 244 把。
- **只有我們找到的（r5 移到先跑、他們 r2 放不跑）：161 把**，逐把在 `RT-r5-ee91b2e85-只有我們找到.tsv`：
  - aib-cloud-host sitelive.rs 50 把：看不出讀什麼（寫到專案位置但沒有字面檔名）。
  - aib-wincheck lib.rs 26 把：讀 crates/ 底下，aibd 有改。
  - aib-public-leak tree_words.rs 12 把：測試讀整個 repo（CARGO_MANIFEST_DIR/../..）。
  - aib-sys winrun.rs 11 把：測試走訪 ../../crates。
  - aib-seatops tests/close.rs 2 把：讀 ../../aib/src/cockpit。
  - 1 把 k8e8c699279004e9b（aibd 的 knives-hotkey-run.sh:30）：被配到 aib-sys 的 test_only_calls.rs，可能是同名測試函式配錯，留著算先跑。
  - aib-slice gc.rs、tests/gc.rs、scan.rs 59 把：很可能是誤判（產品程式自己跑 git ls-files），留著算先跑。
- 逐把差異（r5 對他們 r2）：`DIFF-r5-ee91b2e85-他們先跑我們不跑.tsv`（313 把）、`DIFF-r5-ee91b2e85-我們先跑他們不跑.tsv`（760 把）。

| 四個數（r5 對他們 r2，共 19,315 把，含引擎讀不到的 41 把） | 把數 |
|---|---|
| 兩邊都先跑 | 14,031（13,990 + 引擎讀不到 41） |
| 兩邊都不跑 | 4,211 |
| 只有他們先跑 | 313 |
| 只有我們先跑 | 760 |

照「不同的一律先跑」：先跑 15,104，這次不跑 4,211。
