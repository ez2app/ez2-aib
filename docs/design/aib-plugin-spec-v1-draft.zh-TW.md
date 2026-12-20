# AIB 外掛規格 v1(草稿 r4b)

狀態：草稿 r3(照 afb95 權限段審稿 4 M + 6 N 改,pending/REVIEW-plugin-spec-v1-r2-perm-afb95-1215.md sha256 8ba97304…);第三方相關的碼(iframe 外框、`/plugins/<id>/w/` 路由、授權紀錄)照 r3 寫。主機外掛(第一方)的後端已開工。

**r4 改了什麼**(afb95 r3 審稿 pending/REVIEW-plugin-spec-v1-r3-perm-afb95-1215.md sha256 566544e6…;001c4 PV22):M5 授權紀錄不綁 version / 清單雜湊,改簽 (name, 簽發者金鑰 id, 授權 permissions JCS, 起始 version),升版 permissions 沒變大照跑、不叫 helper;M6 驗授權照 1.x `approve_grants`:se-pub 重算公鑰、不准互動的試簽探弱鑰、helper 只認系統錨定路徑、kid 登記只算提示、非 Mac v1 第三方一律不跑;N7 威脅表寫清 MessageChannel 防哪一種;N8 `file_changed` 不自動恢復;加第一方插槽 `saved-card`(省時看板,001c4 DESIGN-pv22-three-plugins T4)。

**r3 改了什麼**(afb95 審稿):M1 `net: []` / CSP 改寫成「提示」,防線是 `data` 宣告 + 安裝窗明講「可能被送到網路上」;M2 外框改用 MessageChannel 握手、之後只認那條 port,第二次 load 就收掉;M3 選**甲**:第三方授權紀錄用 se-sign 簽,驗不過 ⇒ 列出不跑 `grant_unsigned`;`owner_when` 的值在用的那一刻再驗;M4 路由逐檔核簽過的 `files` 表;Q1 第一方三條件寫進 §6;Q3 路徑規則寫進 2.2;N1–N6 照改。

**r2 改了什麼**(9ad07 q_65b9ebef02b2ef72):① v1 第三方只能做 widget(iframe),service / bundle 只給第一方,背景子程式協定搬到附錄 A 標 v2;② 要本人驗證的設定一律 `owner_when`;③ 主機外掛不先宣告 `files.delete.listed`;④ 加 `"default": "auto"` 與舊版的退法;⑤ settings.json / store.json 拆開;⑥ 簽章用 RFC 8785 JCS;⑦ 第三方 iframe 的 CSP 由 aibd 專門路由的回應 header 送;⑧ 第一方超預算只降頻、不自動停用;§9 改成已定。
寫的人:18992。日期:2026-12-15。
來源:Andy 12-15(經 9ad07):「外掛要形成 AIB 自己的正式規格 / API,之後給所有其他人開發」;主機外掛只准用這套公開介面做(自己吃自己的狗糧)。

本草稿不另起爐灶：以現有的 `aib-plugin/v1`(Rust,`crates/aib-plugin`)為主幹，把另外三套收進來。

---

## 0. 現在有四套，各管一塊(盤點結果)

| 套 | 清單檔 | 開關存哪 | 信任 / 安裝 | 現在用在哪 |
|---|---|---|---|---|
| A. `aib-plugin/v1`(Rust) | `<home>/plugins/<name>/aib-plugin.json`;內建的寫死在 `plugins_page::BUILTIN` | `<home>/state/aib-plugin/switches.json` | 只有 SHA-256(防手滑，不是防線);市集 `aib-marketplace/v1`(GitHub)下載 | 清理空間、效能溫度、帳號接力、AI 開發流程;`aib-plugin run` 跑外部程式 |
| B. r40 頁面小工具 | `apps/web/dist/r40/widgets/<id>/plugin.json`(`id, title, kind:"widget", version, compute_tier, entry, first_party, note`) | 瀏覽器 localStorage `aib.r40.chatbar` | 跟頁面一起出貨;`reg({id, title, icon, mount(el)→unmount, warn, has})` | 燈管時鐘、行事曆、曲線格(b58db 線上) |
| C. `aib-ext/v1`(1.x 套件) | `aib-ext.json`(`name, kind, version, requires_aib, files{path:sha256}, signature`) | — | ed25519 簽章，內建信任金鑰;`--allow-unsigned` | 1.x 的 mod / skill / 艦長室 |
| D. 1.x Python 外掛 | `plugins/<n>/plugin.json`(`name, version, module, provides[], requires_addon`) | `.aib/ship.toml [plugins]` | `plugin_catalog.py`(`v:1`,ez2.page 目錄 + 簽章) | 1.x ship 派工等 |

v1 的決定:
- **A 是主幹**:清單檔名、`schema: "aib-plugin/v1"`、開關檔、「未知欄位忽略、已知欄位型別錯就整份不採用」都照舊。新欄位都加在 A 上;舊檔不用改就照讀(未知欄位本來就忽略)。
- **B 併進 A**:小工具的 `plugin.json` 改名為 `aib-plugin.json`、欄位照下面第 1 節;第一方小工具照樣寫死在程式裡(同 `BUILTIN`)。localStorage 的版面設定搬到 aibd(第 3.4 節)。
- **C 的簽章與 `requires_aib`、`files` 收進 A**(第 6 節);1.x 的 `aib-ext.json` 只讀、列成「1.x 外掛」,不寫、不搬(紅線)。
- **D 凍結**:不進 v1;2.0 不載入 Python 模組。列在設定頁「1.x 外掛(只看)」。

---

## 1. 清單檔 `aib-plugin.json`

### 1.1 欄位

| 欄位 | 型別 | 必填 | 說明 |
|---|---|---|---|
| `schema` | `"aib-plugin/v1"` | 是 | 不是這個字整份不採用(現有) |
| `name` | `[a-z0-9-]{1,64}`,頭尾不是 `-` | 是 | 外掛的 **id**;必須等於資料夾名(現有)。r40 小工具的 `id` 就是它 |
| `version` | semver `x.y.z` | 是 | 現有只要非空字串;v1 起第三方必須 semver(比新舊、拒降版用),第一方與舊檔讀成字串照列 |
| `requires_aib` | semver 範圍,例 `">=2.0.0"` | 否 | 收自 aib-ext。這台 AIB 不夠新 ⇒ 列出來、狀態 `needs_newer_aib`、不跑 |
| `titles` / `summaries` | `{"zh-TW","en","ja","ko": 文字}` | 標題四語必填(第三方)| 現有欄位;缺語言時照 zh-TW → en 退 |
| `summary` | 文字 | 是 | 現有;四語的預設 |
| `kind` | `"service"` \| `"widget"` \| `"page"` \| `"bundle"` | 否,預設 `"service"` | service = 只有後端(現有外掛);widget = 只有畫面插槽;page = 整頁;bundle = 後端 + 畫面(主機外掛就是 bundle)。卡片的 `plugin/theme/skill` 照舊是另一層。**v1 第三方只能是 `widget`**;service / page / bundle 只給第一方(第三方寫了 ⇒ 列出、`problem: "kind_first_party_only"`、不跑) |
| `entry` | 物件,見 1.2 | widget / page / bundle 必填 | 畫面與後端各自的進入點 |
| `slots` | 陣列,見第 2 節 | widget / bundle 必填 | 掛在哪幾個插槽 |
| `compute_tier` | 字串或 `null` | 否 | DESIGN-resource-budget §19.6:現在一律免費、不扣、不擋,只原樣列出;不是字串也不是 null ⇒ 整份不採用 |
| `first_party` | bool | 否 | **只是顯示用,不被相信**:第一方由「從哪裡找到」決定(`BUILTIN` 表 / 跟 aibd 一起出貨),不看這格。檔案說 true 但不是從內建來 ⇒ 列 `problem: "first_party_claimed"`、不跑 |
| `permissions` | 物件,見第 4 節 | 是(第三方) | 現有是一串字;v1 改成分類物件,舊的一串字照讀成 `{"words": [...]}` |
| `budget` | 物件,見第 5 節 | 否 | 只能比預設更省,不能更多 |
| `settings` | `{key: {type, default, min?, max?, enum?, titles, owner_when?}}` | 否 | 外掛自己的設定欄位,型別 bool / int / number / string / enum;aibd 照這份驗。`owner_when`:`true`(改這格一律要本人驗證)或某一個值(改成那個值才要,例 `"auto_clean"`);不是 true 也不是該欄位型別的值 ⇒ 整份不採用 |
| `default` | `"on"` \| `"off"` \| `"auto"` | 是(現有) | `"auto"` 只給第一方:由 aibd 照外掛自己寫死的規則判斷(主機外掛:這台已登記非本機主機 ⇒ 開,沒有 ⇒ 關),只在開關檔沒有這個外掛的值時才判斷一次並寫進去,之後照使用者的開關。舊 aibd(現有 `parse` 只認 on / off)讀到 `"auto"` 會照第 1.3 條第 2 點整份不採用,所以第一方的 `"auto"` 只寫在內建表裡、不寫進會被舊版讀到的資料夾外掛;第三方寫 `"auto"` ⇒ 整份不採用 |
| `paid`、`commands`、`sha256`、`developer`、`license`、`homepage`、`platforms`、`updated`、`icon` | 現有 | 現有 | 全部照舊。`platforms` 加 `"linux"` |
| `files`、`signature` | 見第 6 節 | 第三方 | 收自 aib-ext |

### 1.2 `entry`
```json
"entry": {
  "web": "w/index.js",          // 第三方:相對外掛資料夾;第一方:"r40-widgets.js#calendar" 這種內建模組名
  "service": "host-sampler"      // commands[] 裡的名字(第三方)或內建取樣器名(第一方)
}
```

### 1.3 版本相容規則
1. `schema` 主版號不同 ⇒ 不採用。v1 內只加欄位、不改欄位意思。
2. 不認得的欄位忽略(新外掛能在舊 AIB 上列出來);認得的欄位型別錯 ⇒ 整份不採用,原因 `not_understood`(現有)。
3. `requires_aib` 不合 ⇒ 列出但不跑(`needs_newer_aib`)。
4. 升版:新 `version` 必須比已裝的新;降版要本人指名版本(照 plugin_catalog.py)。
5. 外掛呼叫的動作 / 資料流都有自己的版本(`host.samples@1`),aibd 同時保留上一個主版號至少一個 AIB 小版本。

---

## 2. 畫面插槽與生命週期

### 2.1 插槽
| 插槽 id | 位置 | 大小 | 例子 |
|---|---|---|---|
| `chatbar` | 對話框上緣小工具列(「＞ 收合… \| 固定… ＋」) | 高 20 px,寬 ≤ 160 px | 燈管時鐘、行事曆、曲線格 |
| `hostbar` | 輸入框右上框線上的主機列 | 每台一格,高 24 px | AIB 主機 |
| `rail` | 左下按鈕 | 一個圖示 | 「主機」整頁入口 |
| `tab` | 上方頁籤 | 一個頁籤 | AI 開發流程 |
| `calendar-day` | 行事曆每一天的格子 | 小標記 ≤ 3 個 | 排程 |
| `panel` | 從上面任一格點開的面板 / 整頁 | 由外框給大小 | 主機面板 |
| `saved-card` | 省時看板頁(saved)上,每個外掛一張卡 | 寬 = 看板欄寬,高 ≤ 160 px;點開走 `{"slot": "panel", "for": "saved-card"}` | timesave-shadow / timesave-precheck / timesave-fleet(多機智配,資料流 timesave.fleet@1) |

`saved-card`(001c4 PV22 T4,9ad07 同意):v1 只給第一方 bundle(寫死在 `BUILTIN`)。看板是 aibd 的內建頁、不是外掛:外掛關著時外框不 mount,由看板自己畫一張「已關」卡;外掛開著但資料流讀不到 ⇒ 卡上寫「讀不到」,不准寫 0。這類外掛沒有定時取樣器:讀一次只讀帳本尾端 ≤ 256 KB、計算 < 50 ms、回傳 ≤ 64 KB、快取 10 s;只有頁面在看、而且有一輪正在跑時才 10 s 更新一次(比第 5 節更省,不加寬)。

`slots` 寫法:`[{"slot": "hostbar", "per": "host"}, {"slot": "panel", "for": "hostbar"}, {"slot": "rail", "opens": "page"}]`。
`per: "host"` 表示每台主機一格(外框照資料流裡的主機清單畫幾格)。

### 2.2 生命週期(外框負責,外掛不自己掛)
```
載入清單 → 外掛開著且這台能跑 → 使用者把它放上插槽 → mount(el, ctx) → 回傳 unmount()
                                                    ↘ ctx.visible 變化:暫停 / 繼續(不卸載)
拿掉 / 外掛被關 / 換版 / 超預算停用 / 頁面關閉 → unmount() → 外框收掉 el、取消訂閱、停 rAF
```
- `mount` 必須在 50 ms 內回來;丟例外 ⇒ 該格不出現、記一筆 `plugin.mount_failed {id, slot}`、不重試到下次載入。
- `unmount` 之後外掛對 `ctx` 的任何呼叫都被忽略。
- 第一方(同源):照 r40 現有的 `reg({id, title, icon, mount, warn, has})`,`mount` 多收一個 `ctx`。
- 第三方:`<iframe sandbox="allow-scripts">`,**沒有 allow-same-origin**(DESIGN-resource-budget §20.2);`ctx` 是外框用 postMessage 做的同一組介面。
- **綁文件不綁視窗**(afb95 M2):只核 `event.source === contentWindow` 綁不住,iframe 換頁後 WindowProxy 不變。改成:iframe 第一次 `load` 後,外框 `new MessageChannel()`,用 `postMessage({aib:"hello"}, "*", [port2])` 把 port 交出去;之後外框**只認 port1 來的訊息**、資料流只從 port1 送,不再對 window 用 `'*'` 推任何東西。文件換掉,port 跟著沒了。外框聽 iframe 的 `load`:第一次之後再有 `load` ⇒ unmount、關 port、記 `plugin.navigated {id, slot}`、該格標「外掛換頁,已收掉」,到下次載入前不再開。這是縮小傷害,不是防線(見 §4)。
- **邊條**(N4):第三方的格子外框畫一條外掛蓋不到的「第三方:<名字>」邊條(在 iframe 外)。
- **路由 `GET /plugins/<id>/w/<path>`**:iframe 的 `src` 一律走這支,只送靜態檔。
  - **防線:逐檔核簽過的 `files` 表**(afb95 M4)。只送 `files` 表裡有的路徑;每次送之前算 sha256 跟簽過的值比。表外的路徑 ⇒ 404;內容不符 ⇒ 404 + 記 `plugin.file_changed {id, path}`,整個外掛停到重新驗證(`problem: "file_changed"`)。外掛夾使用者可寫、簽章只在安裝時核,所以每次送都要比。**停了不自動恢復**(N8):之後檔案雜湊又對上也不算(不然 AI 能來回切換),要本人在設定頁重新打開(走 §4 的授權),或重新安裝並驗證。
  - **第二層:路徑規則**(afb95 Q3)。`<id>` 先過 `[a-z0-9-]{1,64}`;百分比解碼剛好一次,解完還有 `%` ⇒ 404;逐段拒:空段、`.`、`..`、含 `\`、NUL、`:`(Windows ADS)、結尾是點或空白、Windows 保留名(CON、PRN、AUX、NUL、COM1–9、LPT1–9,不分大小寫、帶副檔名也算)、含 `~`(短檔名);不跟連結:dirfd + openat 逐段 `O_NOFOLLOW`(同 #965 做法),不用 canonicalize 後比字串;Windows 用 `FILE_FLAG_OPEN_REPARSE_POINT` 逐段核沒有 reparse 屬性(not_yet_windows_verified)。
  - **回應 header**:`Content-Type` 照副檔名白名單(`.html .js .css .json .svg .png .webp .woff2`,其他 ⇒ 404);`X-Content-Type-Options: nosniff`;`Cache-Control: no-store`;CSP 每個回應都帶:`Content-Security-Policy: default-src 'none'; script-src <origin>/plugins/<id>/w/; style-src <origin>/plugins/<id>/w/; img-src <origin>/plugins/<id>/w/ data:; connect-src 'none'; frame-ancestors 'self'; sandbox allow-scripts`(N1:路徑比對,別的外掛的檔、aibd 自己的腳本都不放行;這支路由不轉址,路徑比對有效)。不用 srcdoc、不靠外掛檔裡的 meta。刀量的是這支路由實際送出的 header 與 404。

---

## 3. API

### 3.1 頁面端 `ctx`(第一方直接呼叫,第三方經 postMessage,形狀一樣)
| 介面 | 說明 |
|---|---|
| `ctx.read(stream)` → `Promise<data>` | 讀一次資料流的最新值(外框快取,不額外打 aibd) |
| `ctx.subscribe(stream, cb)` → `off()` | 訂閱共享資料流;同一頁同一流只有一條請求,分給所有訂閱者 |
| `ctx.act(type, body)` → `Promise<result>` | 只能叫 `permissions.acts` 裡的;回 202(要本人驗證)時**由外框自己開確認窗、自己帶 ticket 重送**,外掛只拿到最後結果,永遠拿不到 ticket |
| `ctx.settings.get()` / `ctx.settings.set(patch)` | 外掛自己的設定,存在 aibd 的 `<data>/<id>/settings.json`(≤ 64 KB;`<data>` = `<AIB home>/state/aib-plugin/data`,不放外掛夾:那裡的資料夾會被當成裝好的外掛讀),照 `settings` 欄位驗型別;`owner_when` 命中的那一改由外框走確認窗 |
| `ctx.store.get(k)` / `ctx.store.set(k, v)` | 外掛自己的小資料,**另一個檔** `<data>/<id>/store.json`(≤ 64 KB),只驗大小與 JSON;寫壞只影響它自己,不連帶害到 settings |
| `ctx.watch({focus})` | 告訴後端「這台 / 這項有人在看」(面板開著 ⇒ 取樣變快) |
| `ctx.raf(cb)` → `off()` | 全頁共用的一個 rAF,最多 30 fps;分頁藏起來 / 插槽收合就不叫 |
| `ctx.visible`、`ctx.reducedMotion`、`ctx.lang`、`ctx.theme` | 唯讀 |
| `ctx.open(target)` | 只能開固定清單(`panel`、`page`、`schedule`…) |

資料流名帶主版號:`host.samples@1`、`budget@1`、`schedule.today@1`。外掛只能讀 `permissions.data` 宣告的流。

### 3.2 HTTP(外框用,不給外掛直接打)
- `GET /api/v1/plugins`:清單(DESIGN-resource-budget §20.1 已定的那支;v1 加 `slots`、`entry.web`、`permissions`、`status`、`problem`)。
- `GET /api/v1/plugins/<id>/data/<stream>`:資料流最新值 + `age_s` + `cadence_s`。只給本機頁面憑證;席 / AI 視窗憑證 403。
- `act plugin_watch {id, visible, focus}`:心跳,45 秒沒來就當沒人看。
- `act plugin_settings_get / plugin_settings_set {id, patch}`:patch 裡有欄位命中它的 `owner_when`(花錢 / 刪檔這類)⇒ 要本人驗證(202 + ticket,外框開確認窗)。
- `act plugin_store_get / plugin_store_set {id, key, value?}`。

### 3.3 後端端(取樣器 / 背景工作)
- **共用一份**:同一個資料流不管幾個分頁、幾個外掛在讀,後端只跑一個取樣器,結果放在記憶體。
- **什麼時候跑**:只在有人看(心跳沒過期)時跑;沒人看就停,連線也關。計時器照 ADR 0005 註冊在 `timers.rs`,種類 Operation,寫明「only while a page watches」。
- **第一方取樣器**是 aibd 裡的 Rust 實作,介面:
  ```rust
  trait Sampler {
      fn stream(&self) -> &'static str;                  // "host.samples@1"
      fn cadence(&self, w: &Watch) -> Option<Duration>;   // None = 停
      fn sample(&mut self, deadline: Instant) -> Value;   // 一輪,超過 deadline 自己放棄
  }
  ```
- **第三方背景工作:v1 不開放。** 子程式是用本人權限跑的原生程式,`net: []`、`files: []` 擋不住它,只是寫在紙上。v1 第三方只能做 `widget`(iframe);背景子程式協定留在附錄 A,標「v2,要先有沙盒」。
- 現有 `aib-plugin run`(資料夾外掛的 `commands[]`)照舊是使用者自己手動叫的工具,不是 v1 外掛介面的一部分,aibd 不會自己開它。

### 3.4 搬家:r40 小工具列的版面設定
現在存在 localStorage `aib.r40.chatbar`。v1 改存 aibd(`ctx.settings` 那個檔,屬於外框自己的 `chatbar` 設定),第一次讀不到時從 localStorage 搬一次、之後刪掉那個 key。

---

## 4. 權限(afb95 r2 審過,r3 照改)

```json
"permissions": {
  "acts":  ["host_limits_get", "host_limits_set", "host_clean_plan"],
  "data":  ["host.samples@1"],
  "hosts": ["lease", "managed", "ez2:status"],
  "net":   [],
  "files": [],
  "words": ["files.delete.listed"]
}
```
- `acts`:能呼叫的動作。不在清單裡的 ⇒ 外框直接拒(第三方)。第一方的碼在倉裡審,這格是給人看、給刀核的。
- **防線與提示**(afb95 威脅表):
  | 項目 | 等級 |
  |---|---|
  | 第三方拿不到頁面憑證 / 同源資料(不透明 origin) | 防線 |
  | 第三方拿不到 ticket、不能代按 Touch ID(確認走系統窗,在瀏覽器外) | 防線 |
  | 第三方叫不到清單外的 act | 防線(條件:2.2 的 MessageChannel) |
  | MessageChannel + 第二次 load 收掉 | 縮小傷害:防的是**正常的**外掛被連結帶去別的網頁、那頁拿到 port;作者本身惡意、第一次 load 前就換頁,換到的頁拿得到 port,但能做的不超過外掛自己宣告的 `data` / `acts`(N7) |
  | `data` 宣告(給哪些資料流) | **真正的防線**:沒給的資料它碰不到 |
  | `net: []` / CSP `connect-src 'none'` | **只是提示**:自己換頁、WebRTC、DNS 預取都擋不到 |
  | 第一方的 `permissions` | 只是提示;防線是倉內審 + 發版簽章(§6) |
  | 第三方授權紀錄 | 防線(條件:下面的 se-sign 簽章) |
  | 簽章 + 內建信任金鑰 | 防線(條件:2.2 逐檔核、§6 金鑰只編進程式) |
- **給了的資料都可能被送出去**(afb95 M1):第三方拿到的任何資料流,都要當成可能被送到網路上。所以 `data` 只給它真的要畫的;安裝 / 加權限的本人驗證窗由 aibd 寫「這個外掛看得到 <每一個資料流的白話名>,而且可能送到網路上」。
- **本人驗證**:任何 owner_ok 動作只走 AIB 自己的確認窗(系統指紋 / 密碼框)。外掛拿不到 ticket、不能代按。AIB 的確認**永遠不在網頁裡要密碼**,只用系統窗(N4:第三方可能在 `panel` 裡畫一個假窗)。確認窗的字由 aibd 照 act 實際的 body 與登記表產生,寫外掛名(用「從哪裡找到」的身分),不收外掛送來的說明字;同一時間只開一個窗;被拒後同一外掛冷卻 60 s;ticket 綁 `(外掛 id, act, body 的 JCS 雜湊)`,外框重送時 body 不同 ⇒ 拒(N2)。
- `hosts`:能讀哪幾類主機的資料。`lease` = aib-lease 的測試機;`managed` = 主機頁登記的(收回那批);`ez2:status` = Ez2 主機只有狀態。**外掛自己不開 ssh**:遠端只跑 aibd 內建、寫死的取樣指令。
- `net`:v1 第三方一律空,CSP 送 `connect-src 'none'`;這擋得住 fetch / XHR / WebSocket,但擋不住換頁、WebRTC,所以是**提示**(見上表)。要網路的資料由 aibd 代拿、變成資料流。
- `files`:v1 第三方一律空。v1 第三方沒有背景程式(第 3.3 節),碰不到檔案系統,這格由沙盒實際擋住。
- 權限只宣告現在真的要用的;還沒做的功能(例如真的刪檔)等那一顆送審時再加,不提早宣告。
- **瀏覽器儲存**:不准寫。第三方在不透明 origin,localStorage / IndexedDB / cookie 本來就拿不到;第一方也照這條,只用 `ctx.settings` / `ctx.store`(r40 小工具列要搬,見 3.4)。
- **第三方的授權紀錄要簽**(afb95 M3 選甲;r4 照 M5 改):開關檔 `switches.json` 同使用者 AI 寫得到,不算防線。第三方安裝 / 打開 / 加權限時,本人驗證通過後用 aib-sehelper `se-sign` 簽 `(name, 清單檔簽發者金鑰 id, 授權的 permissions 的 JCS, 起始 version)`,存成 `<home>/state/aib-plugin/grants/<name>.json`。**不綁 version 與清單檔雜湊**:SE 鑰每次簽都要本人(aib-sehelper.swift:21–22、103),aibd 不能自己再簽。aibd 每次載入第三方外掛都驗:清單檔有信任金鑰的有效簽章、簽發者金鑰 id 同紀錄、`version` ≥ 起始版、清單 `permissions` ⊆ 授權 ⇒ 照跑,不叫 helper。驗不過、沒有紀錄、permissions 超出授權 ⇒ 列出、不跑、`problem: "grant_unsigned"`。只有 `switches.json` 說開、沒有簽過的紀錄 ⇒ 一樣不跑。關掉不用簽(降低能做的事)。
- **驗授權紀錄**(afb95 M6,照 1.x `approve_grants` 踩過的坑,#419 R1 M1):① 公鑰一律用 `se-pub` 從 SE 鑰本體重算,不採信紀錄或鑰檔裡的 `public_key` 欄;② 每次驗都先做一次**不准互動的試簽**:簽得出來 ⇒ 那把鑰沒帶本人 ACL ⇒ `problem: "weak_key"`,紀錄不算、外掛不跑;③ helper 只認系統錨定的固定路徑(root 擁有、往上每一層都不可寫,同 approve_grants「系統錨定驗單第 1 張」),不吃 `EZ2_AIB_STATE_ROOT` / `PATH`;沒裝 ⇒ 第三方一律不跑;④ kid 登記檔只算提示;簽單鑰換過時,驗證窗第一行寫「簽單鑰換過了」;⑤ **不是 Mac(沒有 SE)⇒ v1 第三方不能打開、一律不跑**,不退回較弱的做法;Windows 另外設計(not_yet_windows_verified)。
- **升版 / 降版**(r4 照 M5):清單簽章對、簽發者沒換、permissions ⊆ 授權 ⇒ 照跑,不用重簽;permissions 變大(任何新 act / data / hosts)、降到起始版以下、換了簽發者金鑰 ⇒ 本人重驗、簽一張新的。
- **`owner_when` 的值**:`settings.json` 裡的值 AI 改得到。v1 沒有真的刪檔;規則先寫定:用到 `owner_when` 的值的那一刻(例如真的刪)再要一次本人驗證,或照上面簽。細節留到真刪那顆送 afb95 審。

---

## 5. 效能預算與違規處理

預設預算(外掛的 `budget` 只能更省):
| 項目 | 預算 |
|---|---|
| 取樣頻率 | 平常 30 s;面板開著那一項 10 s;收合 / 連不上 120 s;沒有頁面在前景 = 停 |
| 一輪取樣 | 每台每次 < 0.2 s;超過 5 s 殺掉 |
| 動畫 | 共用一個 rAF、≤ 30 fps;分頁藏起來 / 收合就停;`prefers-reduced-motion` 改靜態 |
| DOM | 閒置時 0 次整塊重畫;只改變了的屬性 |
| 頁面 CPU | 閒置 10 分鐘 < 2% |
| 回傳大小 | 一個資料流 ≤ 64 KB |

量法:外框記每個外掛的 rAF 次數、DOM 變動次數、長任務;後端記每輪耗時。
違規處理(數字是常數,由 9ad07 定;要改走規格改版):
1. 第一次超:該外掛的頻率減半(後端)/ 動畫降到 10 fps(頁面),設定頁那一列寫「已自動降頻」。
2. 第三方 10 分鐘內三次:自動停用,原因 `over_budget`,本人在設定頁重新打開(不用指紋,這只是降低能做的事)。
3. **第一方只降頻、不自動停用**:設定頁那一列標紅「超過效能預算」。理由:主機外掛被停掉,空間不足的提醒也跟著消失,反而更危險。

驗收:主機列開著閒置 10 分鐘,重畫 0、頁面 CPU < 2%;每台每次取樣 < 0.2 s。

---

## 6. 第一方與第三方

| | 第一方 | 第三方 |
|---|---|---|
| 怎麼判定 | 在 `BUILTIN` 表 / 跟 aibd 一起出貨(從哪裡找到決定,不看檔案自稱) | 其他 |
| 審核 | 倉內 PR,權限段送 afb95。第一方同源、`permissions` 沒有技術強制;可接受的三個條件(afb95 Q1):① 第一方的頁面碼一律從編進 aibd 的資源送(`build.rs` 嵌入 `apps/web/dist`),執行時不從任何使用者可寫的夾讀,`AIBD_WEB_DIST` 只在建置時有用;② `BUILTIN` 表寫死在程式裡,不從檔 / 環境變數加;③ 威脅表(§4)寫明第一方的 `permissions` 是提示 | 上架前審清單檔與權限;程式碼只在 iframe 沙盒裡跑(v1 沒有第三方子程式) |
| 簽章 | 跟 aibd 同一個簽章 | ed25519(收自 aib-ext)。被簽的位元組:把 `aib-plugin.json` 去掉 `signature` 欄後,照 **RFC 8785(JCS)** 正規化;`files{path:sha256}` 是這份清單檔裡的一個欄位,所以一起被簽。aibd 內建信任金鑰清單,**只能編進程式**;沒有任何檔 / 環境變數 / 旗標能加金鑰或略過簽章(N3,紅線)。撤銷:撤銷清單(name + version 範圍 + 原因)跟 aibd 一起出貨,命中 ⇒ 列出不跑 `problem: "revoked"`。簽章不對 ⇒ 不跑 |
| 安裝來源 | 隨 aibd | 市集 `aib-marketplace/v1`(現有:GitHub、sha256)+ 簽章。**v1 aibd 沒有開發模式**:未簽章的本機資料夾外掛只列出、不跑;開發者用 `aib-plugin-devhost`(第 7 節)試自己的小工具 |
| 付費 | — | `paid: true` 照現有規則不跑,直到授權那一節定案 |

---

## 7. 測試

- **假 aibd**(`aib-plugin-devhost`,Rust 小程式):送外框頁、用 fixture 檔當資料流、記錄每個 `ctx.act` 呼叫,本人驗證用替身(回 yes / no 可設)。第三方開發只要它就能跑自己的小工具。
- **清單檔刀**:每個欄位型別錯 / 缺 / 多一個未知欄位,各自一把;`first_party` 自稱、`requires_aib` 不合、`compute_tier` 數字。
- **授權刀**(M5 / M6 / N8):升版 permissions 一樣 ⇒ 照跑、不叫 helper;加一個 data ⇒ `grant_unsigned`;降到起始版以下 ⇒ 不跑;不帶 ACL 的鑰簽得出試簽 ⇒ `weak_key`;helper 在可寫路徑 ⇒ 不跑;`file_changed` 後雜湊又對上 ⇒ 仍停。
- **權限刀**:第三方叫清單外的動作 ⇒ 拒;拿 ticket ⇒ 拿不到;寫 localStorage ⇒ 例外;`/plugins/<id>/w/` 實際送出的 header 少 `connect-src 'none'` 或 `sandbox` ⇒ 紅(量回應,不看設定);第三方寫 `kind: "service"` ⇒ 不跑;`owner_when` 型別錯 ⇒ 整份不採用。
- **簽章刀**:清單檔改一個字(不含 signature 欄)⇒ 簽章不對、不跑;欄位換順序、空白不同 ⇒ JCS 後一樣、照跑。
- **預算刀**:替身取樣器每輪 0.3 s ⇒ 降頻;第三方三次 ⇒ 停用;第一方三次 ⇒ 只降頻、標紅、仍開著;沒有心跳 ⇒ 計時器不存在。
- **範例外掛**:`examples/plugins/hello-widget`(只有 chatbar 一格)、`examples/plugins/panel-widget`(chatbar 一格 + 點開 panel)。v1 沒有第三方背景工作的範例。
- **自己吃自己的狗糧**:AIB 主機外掛只用本規格的介面;靜態刀:主機外掛的頁面碼不直接 `fetch('/api/…')`,只走 `ctx`。

---

## 8. 第一個實例:AIB 主機外掛(後端設計,前次寄 9ad07 的設計搬進來)

```json
{
  "schema": "aib-plugin/v1",
  "name": "aib-host",
  "version": "1.0.0",
  "kind": "bundle",
  "titles": {"zh-TW": "AIB 主機", "en": "AIB Hosts", "ja": "AIB ホスト", "ko": "AIB 호스트"},
  "summary": "其他主機的 CPU、記憶體、空間、溫度與誰在用;空間門檻與清理(先列再刪)",
  "paid": false, "default": "auto", "compute_tier": null,
  "entry": {"web": "r40-host.js#aib-host", "service": "host-sampler"},
  "slots": [{"slot": "hostbar", "per": "host"}, {"slot": "panel", "for": "hostbar"}, {"slot": "rail", "opens": "page"}],
  "permissions": {"acts": ["host_limits_get", "host_limits_set", "host_clean_plan"], "data": ["host.samples@1"], "hosts": ["lease", "managed", "ez2:status"], "net": [], "files": [], "words": ["hosts.read", "limits.write"]},
  "settings": {"low_free_gb": {"type": "int", "default": 25, "min": 5, "max": 500}, "on_low": {"type": "enum", "enum": ["warn", "auto_clean", "no_compile"], "default": "warn", "owner_when": "auto_clean"}}
}
```
- 預設開關(9ad07 定,`"default": "auto"`,只寫在內建表):這台已登記非本機主機(aib-lease 測試機或 managed 主機)⇒ 開;沒有 ⇒ 關。開關檔已有它的值就照使用者的。
- 權限只宣告 v1 真的用的:`host_clean_plan` 只列不刪;真的刪檔那顆送 afb95 時再加 `files.delete.listed`。
- 主機:aib-lease 測試機 + managed 主機全讀數;Ez2 主機只有狀態(面板寫「Ez2 主機只看狀態」)。「＋ 加主機」開主機整頁現有的新增流程。
- 取樣器沿用連線:每台一條長住 ssh(系統 ssh 絕對路徑、BatchMode、不帶 agent、不轉發),遠端跑固定的讀行迴圈,aibd 每輪只寫一個字觸發;不靠 ControlMaster(Windows 沒有、host_ssh 刻意關)。遠端指令是程式裡的常數,**不插入任何登記欄位的字**(名字、位址、使用者都只進 ssh 的參數,不進遠端指令);`words` 寫 `limits.write`,看的人才知道 `host_limits_set` 會改東西(N6)。每條連線在 `--` 前強制 `IdentitiesOnly=yes`、`ControlMaster=no`、`ControlPath=none`、`ControlPersist=no`、`PermitLocalCommand=no`、`RemoteCommand=none`、`RequestTTY=no`、`ForwardX11=no`、`StrictHostKeyChecking=yes`、`UpdateHostKeys=no`;開新連線前跑一次 `ssh -G`(3 s):強制值沒生效、有 ProxyCommand、要送出本人的 `id_rsa`(寫明的或預設的;R33:席連測試機只用專用鑰匙的別名)、失敗或逾時 ⇒ 不連;面板顯示 -G 算出的實際 host:port、user、跳板(只給內建頁);關的時候殺整個行程群組(afb95 取樣器審稿 M1–M3、N1)。縮小傷害,不是防線。
- 讀數:macOS `sysctl` / `vm_stat` / `df` / `pmset -g therm`;Linux `/proc/stat`、`/proc/meminfo`、`df`;Windows 遠端 not_yet_windows_verified。
- 門檻:`host_limits_set` 時由 aibd 把門檻寫進 aib-lease 自己的設定(hosts 檔旁的 `hosts-limits.json`),aib-lease 讀不到用 15 G(9ad07 定第 4 點)。**`on_low` 的語意**(9ad07 12-15):`warn` 只提醒(主機列標 low),aib-lease 挑機器照用 15 G;**只有 `no_compile` 才照門檻排除機器**;`auto_clean`(要指紋)v1 只列清單、挑機器也照 15 G,真刪那顆送 afb95。刀:knives-host-limits HN3、HN8。
- `reach`(`ssh -G` 算出的 host:port / user / 跳板)只給本機內建頁;席的憑證、使用者資料夾頁(AI 寫得到的頁)讀資料流一律 403。`GET /api/v1/hosts` 照舊只給暱稱。刀:knives-host-plugin HZ11、HZ12。
- 清理:`host_clean_plan {host}` 只列不刪(9ad07 12-15 定):
  - `"local"`:直接是內建外掛 disk-clean 的 `clean_scan`(同一張表、同一個 id),清理走它的 `clean_apply` + 指紋 + 7 天垃圾桶。「已交付打包檔」另加進 disk-clean 的 RULES:`~/wt.noindex/*.bundle` 與 `~/wt.noindex/r40-builds/aibd-*`,超過 7 天;正在用的(正式版與任何預覽 aibd sha 對得上的那支)、`before-*` 最新 2 份、被行程開著的,一律跳過(另一顆)。
  - 測試機:取樣器同一支常數迴圈的固定字 `p`,開一條自己的短連線(先 `ssh -G`,上限 120 s),只回大小。v1 只列 `~/wt.noindex/tgt-*`(24 h 內沒改過、沒有行程命令列含它、`IN-USE-BY-*.txt` 裡的 id 不在 lease 持有者或隊伍;lease 讀不到而有 IN-USE 檔 ⇒ 當在用)與 `~/wt.noindex/*.bundle` 超過 7 天。快取不列(測試機的快取是別的帳號在用)。
  - 一律不列(常數 `NEVER`):`rv-18992-*`、`drafts-18992*`、runner 的 `_work`。其他測試機上的東西(快取、別席的夾、圖片)靠「只列兩種樣式」這條白名單本身擋,常數裡不寫機器名或使用者名(R28);刀 HE9、HE10 驗白名單外一律不列。IN-USE 檔格式:`IN-USE-BY-<席>.txt`,內容「<席> 正在用(<RID>,<日期>);跑完自己刪。請勿刪除。」,RID 即 aib lease 的 run_id。
  - 真的刪另一顆,送 afb95。

---

## 9. 已定(9ad07 r1 審稿)

1. 第三方 v1 只能做 `widget`,只開放 `chatbar` 與 `panel` 兩個插槽;service / page / bundle 與其他插槽只給第一方。
2. 保留 `kind: "bundle"`。
3. 第 5 節的門檻寫成常數,由 9ad07 定;要改走規格改版。
4. aibd 不做開發模式;開發者用 `aib-plugin-devhost`。
5. 1.x 艦長室照 DESIGN-resource-budget §20.1,當 page 型只讀列出(port 8770)。

---

## 附錄 A. 第三方背景工作協定(v2,要先有沙盒;v1 不開放)

v2 才考慮;前提是有能真的擋住網路與檔案的沙盒(macOS sandbox profile / Windows AppContainer / Linux namespace,三平台都要實機驗)。協定草案:
- `commands[]` 裡的一支程式,aibd 只在有人看時開它,stdin / stdout 一行一個 JSON。
- aibd → `{"op":"sample","deadline_ms":200}`;外掛 → `{"ok":true,"data":{…}}` 或 `{"ok":false,"why":"…"}`。
- 超過 deadline 記一次慢;資料超過 64 KB 丟掉;不能連遠端主機、不能開網路(由沙盒實際擋,不是靠宣告)。
