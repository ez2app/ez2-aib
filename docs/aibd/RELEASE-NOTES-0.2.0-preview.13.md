# aibd 0.2.0-preview.13（預覽版）

> AIB 2.0 Rust 核心的第十三個預覽版。左上標題會告訴你目前版本、有新版時亮紅點並列出中間每一版改了什麼；Ez2 代管客戶可以在 AIB 裡加入自己的主機卡，看網站、用量和方案。它仍與 Python `aib` 並存、不取代現有環境。

> **管理主機仍是預覽功能：請只交給它可以丟掉的測試容器，不要交正式站。**

> **勘誤（12-04）**：下面「Claude 工作席讀不到 AIB 自己的資料夾」那條，結果對（工作席讀不到），原因只說對一半。Claude 工作席的讀檔工具本來就只能讀自己的工作夾；AIB 的憑證夾另外加進它的禁讀清單，是讓沙盒裡跑的指令也讀不到。
>
> **Erratum (12-04)**: the line below that a Claude work seat cannot read AIB's own credentials folder is right in its result (the seat cannot read it) but only half right in its reason. A Claude work seat's file tools can read only its own work folder in the first place; AIB's credentials folder is also put on its read-deny list so that commands run in the sandbox cannot read it either.

## 這一版改了什麼
- **左上標題看得到版本、有新版會提醒**：
  - 滑鼠移到標題（或用鍵盤移過去）會顯示「目前版本」。
  - 有更新的版本時，標題旁亮一個會呼吸的紅點；點一下就熄，AIB 重新啟動前不會再亮。
  - 升級視窗從最新 5 筆版本中列出你這一版之後的版本說明（只顯示純文字），並寫出升級會停掉幾個正在跑的席與步驟。
  - AIB 只去 GitHub 查最新的 5 筆版本清單（不帶任何金鑰；成功結果快取 6 小時，失敗或強制查詢為 5 分鐘間隔），**不會自己下載換版**；升級照視窗裡的步驟做。設定 `"update_check": false` 可以關掉。
- **標題偶爾會自己打字**：平常只寫 AIB，開頁時與離開超過 30 分鐘再回來時，會打出 AI Basic → AI Best → 完整名稱再收回 AIB。打字時右邊的「開發中 · 未驗 · 驗過」計數會慢慢淡出，收回 AIB 才淡入。系統設定「減少動態」、正在打字或有視窗開著時不播。
- **Ez2 代管主機卡（Ez2 代管客戶用）**：
  - 在主機欄貼上 Ez2 給你的測試碼就能加入主機，要按一次本人指紋才保存；貼進來的私鑰會在落地時清掉，不會留在頁面上。
  - 卡片分三頁：**網站**（每個站的回應時間與 SSL 到期日）、**用量**（單張主機卡旗下所有網站加總；有站讀不到時報磁碟量下限與未讀站數，如「至少 X（N 個站讀不到）」，有方案上限才報百分比）、**方案**（你買的資源、已用 / 上限、使用期限）。
  - 用量達 80%、90%、100% 時只出當下最高級距一次（只在頁面開著且讀過該主機用量時發現）；授權到期提醒依卡片清單剩餘 0 到 3 天觸發（於頁面開啟並讀取主機卡片清單時發現）。兩種提醒都從右下角浮出並自動淡出，同時留在右上「等你決定」直到按「知道了」才收。
  - 量網站回應時間與 SSL 只連主機名單上的網域、只走 https、不跟轉址、10 秒逾時，網頁內容直接丟掉。
  - 這張卡需要 Ez2 主機端同步更新後才有資料；主機端更新前會顯示讀不到。
- **Claude 工作席讀不到 AIB 自己的資料夾**：開 Claude 工作席時，AIB 會把存放 AIB 憑證的資料夾加進它的禁讀清單。Codex 工作席照舊用它自己的白名單（本來就讀不到這個資料夾）。
- **網站開站**：Ez2 代管客戶的第一個網站，只看網域名稱就能找到它在 Cloudflare 的區域；每個區域用自己的專用金鑰，不用主機的總金鑰。
- **管主機席現在 Windows 也能開**：只用 Claude；Windows 沒有像 Mac 那樣的網路隔離，網路規則只是提示、擋不住，請只交給可丟的測試容器。

## 仍然擋不了的（請照實知道）
- 同一台電腦、同一個帳號下別的 AI 工具（例如終端機裡的 AI）讀得到這台的夥伴鑰匙檔，可以不經 AIB 直接連進測試容器。
- 別的 AI 工具若去操作你已經配對的頁面、對管主機席打字，AIB 分不出那不是你。開管主機席的時候，請不要同時讓別的 AI 操作這個瀏覽器。
- 版本提醒讀的是 GitHub 上公開的版本清單；GitHub 連不上時只會寫「查不到」，不會影響其他功能。

## 這一版還沒有
- 管主機席目前只用 Claude（Codex 還沒有）。
- 主機卡的清快取、操作紀錄、網站掛掉 / SSL 快到期的背景通知（下一版）。
- 檔案簽章（Apple / Windows）：還沒有簽章，`aibd update` 還不能直接自動驗證升級；請照下面「安裝」整段重貼。
- 從現在的 `aib` 匯入全部資料並取代。

## 這一版的驗證（照實）
- 雲端那一輪在這一版最終程式碼上跑：Linux、macOS、Windows 的整套編譯檢查與測試（Windows 那一輪就是在內建 Administrator 帳號下跑的），以及 Linux 與 macOS 的變種測試；須全部通過才合併發版。
- 一台 Mac mini（Apple 晶片）在整併頭 `d60a4f7213` 上跑過：aibd 程式庫 1847 項、執行檔 63 項、整合測試 390 項全過，該次收據涵蓋的變種測試（含 SD 7/7、WC1 與 ez2card 48 把）全部咬到，沒有一把是因為編不過才算咬到；後續在該頭上僅補了頁面標題淡出與 `BR10` 刀錨點修正（`6405f8d781`，本機實測 `ws-static` 3866/3866 與 `knife-anchors` 533 檔 9009 把刀全數通過）及版號/文件調整。
- 一台實體 Windows 11 電腦（`andywin`）在 `896cbba256`（含 W6 翻轉 `d5369f1dc6`）上實機量過五項：ssh 路徑、只有你的帳號讀得到執行檔、Claude 開出來沒有內建工具、關席時整組程式停乾淨、暫存檔刪掉。
- 主機卡的頁面只在替身資料上整頁走過；接上真的 Ez2 主機要等主機端更新後再走。
- 還沒驗：Windows 上的變種測試、在 Windows 上「網頁實際對測試容器走一遍」，以及 `benwin` 乾淨機驗收（排在發版後）。

## In English

### What is new
- **The title shows your version and tells you about a new one**: hover (or keyboard focus) shows 目前版本 (current version). When a newer version is out, a breathing red dot sits by the title; one click puts it out until aibd starts again. The upgrade window lists the newer versions among the latest 5 releases with their notes (plain text), and says how many running seats an upgrade would stop and the steps. AIB only asks GitHub's release list for the latest 5 releases (no key; a successful check is cached 6 hours, a failed or forced check has a 5-minute interval) and **does not download or swap anything by itself**. `"update_check": false` turns it off.
- **The title types itself now and then**: it normally reads AIB; on opening the page, and when you come back after more than 30 minutes, it types AI Basic → AI Best → the full name and back to AIB. While it types, the 開發中 · 未驗 · 驗過 counts beside it fade out, and fade back in at AIB. It does not play with reduced motion, while you type, or while a dialog is open.
- **Ez2 managed host card (for Ez2 managed customers)**: paste the test code Ez2 gave you to add a host; your fingerprint keeps it, and a pasted private key is wiped as it lands. Three tabs: **sites** (each site's response time and SSL expiry), **usage** (total across the sites under a single host card; when any site cannot be read it reports the disk-usage lower bound and unreadable site count, and reports a percentage only when a plan cap exists), **plan** (what you bought, used / cap, and the term). Usage notices emit only the current highest tier (80%, 90%, or 100%) and are found only while the page is open and has read that host's usage; authorisation-expiry notices trigger when 0 to 3 days remain on the host card list and are found when the page loads that list. Both notices fade out as a bottom-right toast while staying in 等你決定 at the top right until you press 知道了. Site checks reach only the domains on the host's list, https only, no redirects, 10 s at most, and the page body is thrown away. The card shows data once Ez2 has updated the host side.
- **A Claude work seat cannot read AIB's own credentials folder**: it goes on the seat's read-deny list when the seat opens. A Codex work seat keeps its own allow list (which never included that folder).
- **Site create**: an Ez2 managed customer's first site finds its Cloudflare zone from the name alone, and each zone uses its own token, never the host's key.
- **The host seat now opens on Windows too**: Claude only; Windows does not have network isolation like Mac, so network rules are advisory only and cannot block access—use disposable test containers only.

### What it still cannot stop
- Another AI tool of the same account on this computer can read the partner key file and reach the test containers without AIB.
- Another AI tool driving your paired page cannot be told apart from you; while a host seat is open, do not let another AI drive this browser.
- The version notice reads GitHub's public release list; when GitHub cannot be reached it says so and nothing else is affected.

### Not in this version yet
- The host seat uses Claude only (Codex is not supported yet).
- Host card cache clearing, the activity log, and background notices for a site down or an SSL certificate about to expire (next version).
- Signed files (Apple / Windows): paste the whole install block below again to update.
- Importing everything from the current `aib` and replacing it.

### What was verified (as it is)
- The cloud CI run on this version's final code covers the full lint and test suite on Linux, macOS and Windows (the Windows run is under the built-in Administrator account), plus the mutation tests on Linux and macOS, and must pass before merge and release.
- On a Mac mini (Apple silicon), integration head `d60a4f7213` passed aibd's library 1847 tests, binaries 63 and integration 390, and the mutation tests covered in that receipt (including SD 7/7, WC1 and ez2card 48) all caught their mutants without failing to build; follow-up commits on top only updated the title-fade polish and `BR10` knife anchor (`6405f8d781`, verified locally with `ws-static` 3866/3866 and `knife-anchors` passing across 9009 knives in 533 files) plus version/release docs.
- On a physical Windows 11 machine (`andywin`), commit `896cbba256` (including W6 flip `d5369f1dc6`) passed all five checks (`ssh` path, executable readable only by your account, Claude opens with no built-in tools, all child processes stop cleanly when the seat closes, and temporary files are deleted).
- The host card page was walked end to end on stand-in data only; the walk on a real Ez2 host waits for the host-side update.
- Not verified yet: the mutation tests on Windows, walking the web UI against a test container on Windows, and a clean-machine run on `benwin` (scheduled after release).

### Before you update
- From preview.12 or preview.11 the database does not change format. From preview.9 or earlier, the first start changes it (migration 0007) and preview.9 cannot open it afterwards: stop aibd and back up the whole data folder first (see below).

## 支援平台
| 平台 | 檔案 |
|---|---|
| macOS(Apple 晶片 M1 以上) | `aibd-0.2.0-preview.13-aarch64-apple-darwin`、`aib-drive-0.2.0-preview.13-aarch64-apple-darwin`、`aib-slice-0.2.0-preview.13-aarch64-apple-darwin` |
| Windows x64（雲端 Windows CI 在內建 Administrator 帳號下跑過整套編譯與測試） | `aibd-0.2.0-preview.13-x86_64-pc-windows-msvc.exe`、`aib-drive-0.2.0-preview.13-x86_64-pc-windows-msvc.exe`、`aib-slice-0.2.0-preview.13-x86_64-pc-windows-msvc.exe` |

## 更新前先讀：資料庫會換格式

**從 preview.12 或 preview.11 換上這一版，資料庫不換格式。從 preview.9 以前換上，第一次啟動會把資料庫換成新格式（遷移 0007）；更新後不能直接裝回 preview.9：舊版打不開新格式，要退回只能還原備份。**

**更新前請先把 aibd 關掉，再備份整個資料夾：**
- macOS：資料夾 `~/Library/Application Support/app.Ez2.AIB`。先在終端機貼 `launchctl bootout gui/$(id -u)/app.ez2.aibd` 關掉 aibd，再把整個資料夾複製一份。
- Windows：資料夾 `%LOCALAPPDATA%\Ez2\AIB\data`（舊版裝過、已有 `%APPDATA%\Ez2\AIB\data` 的就是那一個）。先在工作管理員結束 `aibd.exe`，再把整個資料夾複製一份。
- 一定要包含的檔：`aibd.sqlite`、`messages.sqlite`、`workspace.sqlite`，以及各自旁邊的 `-wal`、`-shm`（有的話）。整個資料夾一起拷最簡單；只拷 `.sqlite` 不拷 `-wal` 會少掉最近的資料。

要退回 preview.12：關掉 aibd → 再裝回 preview.12（資料庫格式相同）。要退回 preview.9：關掉 aibd → 把備份的資料夾整個放回原位 → 再裝回 preview.9。

## 安裝
已裝 preview.1 到 preview.12 的(preview.10 沒有公開發出)，照下面整段重貼一次就會換成新版。**換版後請把正在跑的 aibd 關掉再開**。

**macOS(終端機,整段貼上)**
```sh
V=0.2.0-preview.13
B=https://github.com/ez2app/ez2-aib/releases/download/aibd-v$V
F=aibd-$V-aarch64-apple-darwin
curl -fLO "$B/$F" && curl -fLO "$B/SHA256SUMS" \
  && grep " $F\$" SHA256SUMS | shasum -a 256 -c - \
  && chmod +x "$F" && mkdir -p ~/.local/bin && mv "$F" ~/.local/bin/aibd \
  && ~/.local/bin/aibd --version && ~/.local/bin/aibd selfcheck
```
檢查碼不一致時會停下，不會安裝。想直接打 `aibd` 執行，要把 `~/.local/bin` 加進 PATH；不加也可以用完整路徑 `~/.local/bin/aibd`。

**Windows(命令提示字元 cmd,整段貼上;Windows 10 1803 以上內建 curl.exe 與 certutil)**
```bat
set V=0.2.0-preview.13
set B=https://github.com/ez2app/ez2-aib/releases/download/aibd-v%V%
set F=aibd-%V%-x86_64-pc-windows-msvc.exe
set D=%LOCALAPPDATA%\aibd
if not exist "%D%" mkdir "%D%"
curl.exe -fL -o "%D%\aibd.exe" "%B%/%F%" && curl.exe -fL -o "%D%\SHA256SUMS" "%B%/SHA256SUMS"
set GOT=none
for /f "delims=" %h in ('certutil -hashfile "%D%\aibd.exe" SHA256 ^| findstr /v ":"') do @set GOT=%h
findstr /b /i /c:"%GOT%  %F%" "%D%\SHA256SUMS" >nul || (del "%D%\aibd.exe" & echo checksum mismatch, download deleted)
if exist "%D%\aibd.exe" "%D%\aibd.exe" --version && "%D%\aibd.exe" selfcheck && "%D%\aibd.exe" setup
```
檢查碼不一致時會停下並刪掉下載的檔案，不會執行。

最後一步 `aibd setup` 會自己做完剩下的事,不用再打任何指令:把程式放到 `%LOCALAPPDATA%\AIB`、登入 Windows 時自動啟動、
在桌面和開始功能表放「AIB」捷徑、在背景啟動、打開網頁。視窗會顯示一組配對碼(網頁上已經自動填好),照網頁的提示確認;網頁進得去之後再關掉這個黑色視窗,AIB 會繼續在背景跑。
之後要開 AIB 就點「AIB」捷徑。
(電腦上已經有別的 `aib` 指令時不會另外放 `aib` 指令,用捷徑開。)請不要用「以系統管理員身分執行」。
AIB 已在跑時,它會先問要不要結束舊的(按 Enter 才結束;開著的 AI 席會一起停,資料留著)。

**自動推進兩支程式(macOS,終端機,整段貼上;先照上面裝好 aibd)**
```sh
V=0.2.0-preview.13
B=https://github.com/ez2app/ez2-aib/releases/download/aibd-v$V
curl -fLO "$B/SHA256SUMS"
for T in aib-drive aib-slice; do
  F=$T-$V-aarch64-apple-darwin
  curl -fLO "$B/$F" && grep " $F\$" SHA256SUMS | shasum -a 256 -c - \
    && chmod +x "$F" && mkdir -p ~/.local/bin && mv "$F" ~/.local/bin/$T || break
done
```
檢查碼不一致時會停下，不會安裝。Windows 版的檔名見「支援平台」，這一版請照 aibd 那段的方式自己下載並比對檢查碼。

## 要知道的
- **Windows 請只照本頁的 cmd 區塊下載執行。**
- **換版後要重開 aibd**：新的 `aibd ctl` 要搭新的 aibd。舊版 aibd 還在跑時，請關掉再開。
