# AIB 外掛規格 v1(草稿 r2)

狀態：草稿 r2(照 9ad07 r1 審稿 8 點與 §9 決定改);第 4 節(權限)送 afb95 審。還沒有寫任何程式。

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
- 第三方:`<iframe sandbox="allow-scripts">`,**沒有 allow-same-origin**(DESIGN-resource-budget §20.2);`ctx` 是外框用 postMessage 做的同一組介面。外框先核 `event.source === 那個 iframe 的 contentWindow`,不看 origin(會是 "null")。
- **CSP 從哪裡來**:iframe 的 `src` 一律是 aibd 專門的路由 `GET /plugins/<id>/w/<path>`(只送靜態檔;路徑正規化後還在 `<data>/plugins/<id>/w/` 裡、不跟連結、`..` 與編碼過的 `..` ⇒ 404)。CSP 由這支路由在**回應 header** 送,每個回應都帶:`Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; connect-src 'none'; frame-ancestors 'self'; sandbox allow-scripts`。不用 srcdoc、不靠外掛檔裡的 meta(外掛改得到)。刀量的是這支路由實際送出的 header。

---

## 3. API

### 3.1 頁面端 `ctx`(第一方直接呼叫,第三方經 postMessage,形狀一樣)
| 介面 | 說明 |
|---|---|
| `ctx.read(stream)` → `Promise<data>` | 讀一次資料流的最新值(外框快取,不額外打 aibd) |
| `ctx.subscribe(stream, cb)` → `off()` | 訂閱共享資料流;同一頁同一流只有一條請求,分給所有訂閱者 |
| `ctx.act(type, body)` → `Promise<result>` | 只能叫 `permissions.acts` 裡的;回 202(要本人驗證)時**由外框自己開確認窗、自己帶 ticket 重送**,外掛只拿到最後結果,永遠拿不到 ticket |
| `ctx.settings.get()` / `ctx.settings.set(patch)` | 外掛自己的設定,存在 aibd 的 `<data>/plugins/<id>/settings.json`(≤ 64 KB),照 `settings` 欄位驗型別;`owner_when` 命中的那一改由外框走確認窗 |
| `ctx.store.get(k)` / `ctx.store.set(k, v)` | 外掛自己的小資料,**另一個檔** `<data>/plugins/<id>/store.json`(≤ 64 KB),只驗大小與 JSON;寫壞只影響它自己,不連帶害到 settings |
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

## 4. 權限(之後送 afb95 審)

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
- **本人驗證**:任何 owner_ok 動作只走 AIB 自己的確認窗(系統指紋 / 密碼框)。外掛拿不到 ticket、不能代按、不能自己畫一個長得像的框(第三方在 iframe 裡,畫不到外框上)。
- `hosts`:能讀哪幾類主機的資料。`lease` = aib-lease 的測試機;`managed` = 主機頁登記的(收回那批);`ez2:status` = Ez2 主機只有狀態。**外掛自己不開 ssh**:遠端只跑 aibd 內建、寫死的取樣指令。
- `net`:v1 第三方一律空(CSP `connect-src 'none'`,由第 2.2 節那支路由的 header 實際送出);要網路的資料由 aibd 代拿、變成資料流。
- `files`:v1 第三方一律空。v1 第三方沒有背景程式(第 3.3 節),所以這兩格對第三方是由 iframe 沙盒實際擋住,不是只寫在紙上。
- 權限只宣告現在真的要用的;還沒做的功能(例如真的刪檔)等那一顆送審時再加,不提早宣告。
- **瀏覽器儲存**:不准寫。第三方在不透明 origin,localStorage / IndexedDB / cookie 本來就拿不到;第一方也照這條,只用 `ctx.settings` / `ctx.store`(r40 小工具列要搬,見 3.4)。
- 第三方安裝 / 打開 / 加權限都要本人驗證(現在 `plugin_set` 只有「內建頁才行」,沒有指紋:這是 v1 要補的)。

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
| 審核 | 倉內 PR,權限段送 afb95 | 上架前審清單檔與權限;程式碼只在 iframe 沙盒裡跑(v1 沒有第三方子程式) |
| 簽章 | 跟 aibd 同一個簽章 | ed25519(收自 aib-ext)。被簽的位元組:把 `aib-plugin.json` 去掉 `signature` 欄後,照 **RFC 8785(JCS)** 正規化;`files{path:sha256}` 是這份清單檔裡的一個欄位,所以一起被簽。aibd 內建信任金鑰清單;簽章不對 ⇒ 不跑 |
| 安裝來源 | 隨 aibd | 市集 `aib-marketplace/v1`(現有:GitHub、sha256)+ 簽章。**v1 aibd 沒有開發模式**:未簽章的本機資料夾外掛只列出、不跑;開發者用 `aib-plugin-devhost`(第 7 節)試自己的小工具 |
| 付費 | — | `paid: true` 照現有規則不跑,直到授權那一節定案 |

---

## 7. 測試

- **假 aibd**(`aib-plugin-devhost`,Rust 小程式):送外框頁、用 fixture 檔當資料流、記錄每個 `ctx.act` 呼叫,本人驗證用替身(回 yes / no 可設)。第三方開發只要它就能跑自己的小工具。
- **清單檔刀**:每個欄位型別錯 / 缺 / 多一個未知欄位,各自一把;`first_party` 自稱、`requires_aib` 不合、`compute_tier` 數字。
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
  "permissions": {"acts": ["host_limits_get", "host_limits_set", "host_clean_plan"], "data": ["host.samples@1"], "hosts": ["lease", "managed", "ez2:status"], "net": [], "files": [], "words": ["hosts.read"]},
  "settings": {"low_free_gb": {"type": "int", "default": 25, "min": 5, "max": 500}, "on_low": {"type": "enum", "enum": ["warn", "auto_clean", "no_compile"], "default": "warn", "owner_when": "auto_clean"}}
}
```
- 預設開關(9ad07 定,`"default": "auto"`,只寫在內建表):這台已登記非本機主機(aib-lease 測試機或 managed 主機)⇒ 開;沒有 ⇒ 關。開關檔已有它的值就照使用者的。
- 權限只宣告 v1 真的用的:`host_clean_plan` 只列不刪;真的刪檔那顆送 afb95 時再加 `files.delete.listed`。
- 主機:aib-lease 測試機 + managed 主機全讀數;Ez2 主機只有狀態(面板寫「Ez2 主機只看狀態」)。「＋ 加主機」開主機整頁現有的新增流程。
- 取樣器沿用連線:每台一條長住 ssh(系統 ssh 絕對路徑、BatchMode、不帶 agent、不轉發),遠端跑固定的讀行迴圈,aibd 每輪只寫一個字觸發;不靠 ControlMaster(Windows 沒有、host_ssh 刻意關)。
- 讀數:macOS `sysctl` / `vm_stat` / `df` / `pmset -g therm`;Linux `/proc/stat`、`/proc/meminfo`、`df`;Windows 遠端 not_yet_windows_verified。
- 門檻:`host_limits_set` 時由 aibd 把門檻寫進 aib-lease 自己的設定(跟 hosts 檔同處),aib-lease 讀不到用 15 G(9ad07 定第 4 點)。
- 清理:`host_clean_plan` 只列(四類白名單:舊版 AI 工具、快取、跑完的編譯暫存、已交付打包檔;正在用的跳過);真的刪另一顆,送 afb95。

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
