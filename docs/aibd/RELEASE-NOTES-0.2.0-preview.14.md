# aibd 0.2.0-preview.14（預覽版）

> AIB 2.0 Rust 核心的第十四個預覽版。這一版的重點是 Ez2 代管客戶在主機卡上自己開站、封存站，以及「管理網站」工作席。它仍與 Python `aib` 並存、不取代現有環境。

> **管理主機與管理網站仍是預覽功能：請只交給可以丟掉的測試站與測試容器，不要交正式站。**

> **勘誤（12-04）**：下面「永久刪除……即將開放、按不了」「永久刪除站……開關關著」兩處寫錯。這一版的永久刪除沒有關：已封存且已停機的站，主機回報可以刪時，網站列會出現能按的「永久刪除」鈕（要打完整網域、通過本人驗證才送出），主機端也已開放。自有網域上線那句不變，確實關著。
>
> **Erratum (12-04)**: the two lines below saying permanent removal is "drawn as not yet open" and "switched off" are wrong. In this version permanent removal is not switched off: on an archived and stopped site, when the host answers that it can be removed, the site row shows a 「永久刪除」 (permanent removal) button you can press (you type the whole domain and pass the owner check before anything is sent), and the host side is open too. The own-domain go-live line stands: that one is switched off.

## 這一版改了什麼
- **在主機卡上自己開站、封存站（Ez2 代管客戶用）**：
  - 主機卡的網站頁多了「＋ 新增網站」：填網域 → 先看計畫（會寫出要做哪些事、DNS 由誰設）→ 按一次本人驗證（Mac 指紋 / Windows Hello）才真的開。
  - 已開的站可以「停機並封存」：要先打一次網域確認，封存後網站停止服務、容器與資料保留。
  - 主機一次只做一件站作業；主機忙時拒絕、不排隊、什麼都沒送出。
  - 「永久刪除」只出現在已封存的站上，目前畫成虛線「即將開放」、按不了；主機端放行後之後的版本開放。
  - 自有網域的「上線」也還是「即將開放」：主機端與頁面的程式已在這一版，但開關關著（`GOLIVE_OPEN = false`），不會出現能按的鈕。
- **方案頁**：主機卡的方案頁列出全部五個方案階梯並標出目前方案（名稱大小寫照原樣，例如 Max）、資源上限與使用期限；期限顯示到當地時間的時、分。
- **管理網站工作席（Ez2 代管客戶用）**：
  - 在網站列選好站，可以開一個只管這幾個站的 Claude 工作席；開席要按一次本人驗證。
  - 這個席沒有 Bash，只用它自己的網站工具；AI 收到的是整理過的站點資訊，已遮掉主機位址與主機名稱（站的錯誤紀錄原文仍會交給 AI）。
  - 目前主機端支援查詢站紀錄、查看最近一次整站備份時間與重載 PHP 等作業（須待主機端換上新執行檔後可用）；「把程式推上站」頁面與打包功能已在，但主機端還沒接，推送會被拒絕。
  - 停機或已封存的站不能開管理網站席。
  - Windows 也能開，但 Windows 沒有像 Mac 那樣的網路隔離，請只交給可丟的測試站。
- **本人驗證鑰匙（Windows）**：
  - 「啟用本人驗證」建立的鑰匙改成每次使用都要 Windows Hello（`NgcCacheType = 1`），建立後讀回確認。
  - 建立時 Hello 會問兩次（建立、檢查），兩次用同一個 PIN；頁面會先說。
  - 還沒有可簽章的鑰匙時，按「確認新增網站」會先說原因，不會跳 Hello、什麼都不送。
- **左上標題**：鍵盤移到標題上按 Enter 或空白鍵，跟點一下一樣會熄掉新版紅點。
- **修好的**：
  - Windows 上 Claude 席重開後「再啟動」接不回原本對話（`\\?\` 前綴造成）—— 已修。（待核：實體 Windows 實走）
  - 主機卡讀主機回答時，若內容很長會被截斷、少讀網站；現在一次讀到方案上限的站數，超過上限時不顯示不完整清單並請回報，格式異常的列也會以唯讀列附公開代碼呈現，不靜默跳過。
- **主機端（Ez2 維運，客戶不需要做任何事）**：入口防護（只收 Cloudflare、入口自己的回環與健康政策允許的監控來源）、封存站回 503、主機鎖接手、每日備份檢查讀設定檔的方式，都隨主機執行檔更新；主機換上新執行檔的時間由 Ez2 另行安排。（待核：主機端那段）

## 仍然擋不了的（請照實知道）
- 同一台電腦、同一個帳號下別的 AI 工具讀得到這台的夥伴鑰匙檔，可以不經 AIB 直接連進測試容器。
- 別的 AI 工具若去操作你已經配對的頁面，AIB 分不出那不是你；開管主機席或管理網站席時，請不要同時讓別的 AI 操作這個瀏覽器。
- 管理網站席與管主機席在 Windows 上的網路規則只是提示、擋不住。
- 版本提醒讀的是 GitHub 上公開的版本清單；GitHub 連不上時只會寫「查不到」，不會影響其他功能。

## 這一版還沒有
- 管理網站席把程式推上站：頁面與打包功能已在，但主機端還沒接，推送會被主機拒絕。
- Linux 行程收養（#910 reaper）：仍在下一版。
- 主機端新執行檔尚未換上（入口防護與主機端新作業尚未生效，待 Ez2 另行安排上機）。
- 永久刪除站、自有網域上線：程式在、開關關著，頁面寫「即將開放」。
- 主機卡的清快取、操作紀錄、網站掛掉 / SSL 快到期的背景通知（pv13 說下一版，這一版仍沒有）。
- 管主機席與管理網站席只用 Claude（Codex 還沒有）。
- 檔案簽章（Apple / Windows）：還沒有，`aibd update` 還不能直接自動驗證升級；請照下面「安裝」整段重貼。
- 從現在的 `aib` 匯入全部資料並取代。
- 訊息剛送達的同一刻標成已讀，偶爾不會生效：系統回成功，但那封仍顯示未讀；再標一次即可。只影響標已讀，不影響訊息內容與送達。preview.13 起就有，下一版修。

## 這一版的驗證（照實）
- 實測數字與收據見 GitHub 上這一版的 release 頁（倉裡這份不放實測數字）。
- 已知沒驗：Windows 上的變種測試；主機端尚未套用新執行檔時的實主機整合項目。

## In English

### What is new
- **Open and archive your own sites from the host card (Ez2 managed customers)**: the sites tab has 「＋ 新增網站」 (add site): type the domain, read the plan (what will be done and who sets DNS), then one owner check (Mac fingerprint / Windows Hello) opens it. An open site can be stopped and archived after you type its domain; the site stops serving and its container and data are kept. The host does one site operation at a time and refuses without queuing or sending anything when busy. Permanent removal shows only on archived sites and is drawn as not yet open; own-domain go-live is in the code but switched off (`GOLIVE_OPEN = false`), so no button you can press appears.
- **Plan tab**: lists all five plan tiers and marks your current plan (name as written, e.g. Max), its caps and its term, with the end shown in local time to the minute.
- **Manage-site work seat (Ez2 managed customers)**: pick sites on the site rows and open a Claude work seat for just those sites (one owner check). It has no Bash, only its site tools; what reaches the AI is the site facts with host addresses and host names masked (the site's raw error logs are still passed to the AI). Supported host actions in this release are reading logs, checking the last whole-site backup time, and reloading PHP (available once the host-side binary is updated); pushing code to a site has UI and packaging in place, but the host side does not accept push yet. Stopped or archived sites cannot get one. It opens on Windows too, where network rules are advisory only.
- **Owner key on Windows**: the key 「啟用本人驗證」 makes now asks for Windows Hello on every use (`NgcCacheType = 1`, read back after it is made). Making it asks Hello twice with the same PIN, and the page says so first. Without a key that can sign, 「確認新增網站」 says why, with no Hello prompt and nothing sent.
- **Title**: Enter or Space on the focused title puts the new-version dot out, like a click.
- **Fixed**: on Windows, "Start again" on a Claude seat after reopening now resumes the existing conversation (`\\?\` prefix fix); the host card no longer loses sites when the host's answer is long, shows unreadable rows as read-only with their public code, and refuses to show an incomplete list when the reply exceeds the cap, asking you to report it instead.
- **Host side (run by Ez2; nothing for customers to do)**: entry protection (Cloudflare, the entry's own loopback, and allowed health-monitor sources), 503 for archived sites, host lock takeover, and the daily backup check reading its settings as bash does, arrive with the host program update Ez2 schedules separately.

### What it still cannot stop
- Another AI tool of the same account can read the partner key file and reach the test containers without AIB.
- Another AI tool driving your paired page cannot be told apart from you; while a host or manage-site seat is open, do not let another AI drive this browser.
- On Windows the host seat's and manage-site seat's network rules are advisory only.
- The version notice reads GitHub's public release list; when GitHub cannot be reached it says so.

### Not in this version yet
- Pushing code to a site from a manage-site seat: UI and packaging are in place, but the host side does not accept push yet and will refuse it.
- Linux process subreaper (#910 reaper): scheduled for the next release.
- Host-side binary rollout (entry protection and new host-side actions are not live yet; scheduled separately by Ez2).
- Permanent site removal and own-domain go-live: in the code, switched off, shown as not yet open.
- Host card cache clearing, the activity log, and background notices for a site down or SSL near expiry (still not in this version).
- Host and manage-site seats use Claude only.
- File signing (Apple / Windows); `aibd update` cannot verify an upgrade by itself yet.
- Importing everything from the current `aib` to replace it.
- Marking a message read at the same moment it is delivered sometimes does not take effect: the call reports success but the message still shows as unread. Mark it read again. Only the read mark is affected, not the message or its delivery. Present since preview.13; fixed in the next release.

### What was verified (as it is)
- Measured numbers and receipts are on this version's GitHub release page (this file in the repository carries none).
- Not verified yet: mutation tests on Windows; live-host integration before the host-side update is rolled out.

### Before you update
- **Database format changes (migration 0008)**: on first start, preview.14 updates the database format (`0008_seat_site`); afterwards, preview.13 and earlier versions cannot open it (`UnknownMigration`). **Before updating, stop `aibd` and back up the whole data folder first**:
  - macOS: `~/Library/Application Support/app.Ez2.AIB` (contains `aibd.sqlite`)
  - Windows: `%LOCALAPPDATA%\Ez2\AIB\data` (or `%APPDATA%\Ez2\AIB\data` if an older install already uses it — check both and back up whichever exists; if `AIBD_DATA_DIR` is set, back up that path)
- Stopping `aibd` closes running AI seats (the data stays).
- To roll back to preview.13 or earlier: stop `aibd`, restore the backed-up folder in full, then reinstall the older version.
- How to verify: run `aibd --version` and `aibd selfcheck`.

## 支援平台
| 平台 | 檔案 |
|---|---|
| macOS(Apple 晶片 M1 以上) | `aibd-0.2.0-preview.14-aarch64-apple-darwin`、`aib-drive-0.2.0-preview.14-aarch64-apple-darwin`、`aib-slice-0.2.0-preview.14-aarch64-apple-darwin` |
| Windows x64（雲端 Windows CI 在內建 Administrator 帳號下跑過整套編譯與測試） | `aibd-0.2.0-preview.14-x86_64-pc-windows-msvc.exe`、`aib-drive-0.2.0-preview.14-x86_64-pc-windows-msvc.exe`、`aib-slice-0.2.0-preview.14-x86_64-pc-windows-msvc.exe` |

## 更新前先知道
- **資料庫格式會升級（migration 0008）**：第一次啟動 preview.14 會改資料庫格式（`0008_seat_site`），之後 preview.13、preview.12、preview.11 及更早版本都開不起來；**換版前請先關掉 aibd，把整個資料夾備份起來**：
  - macOS：`~/Library/Application Support/app.Ez2.AIB`（內有 `aibd.sqlite`）
  - Windows：`%LOCALAPPDATA%\Ez2\AIB\data`（若舊裝已有 `%APPDATA%\Ez2\AIB\data` 則為該資料夾——兩個都看、有哪個備哪個；若有設 `AIBD_DATA_DIR` 則以該路徑為準）
- 關掉 `aibd` 時正在跑的 AI 席會一起停掉（資料留著）。
- 要退回 preview.13 或更早版本：關掉 aibd → 把備份的資料夾整個放回原位 → 再裝回舊版。

## 安裝
已裝 preview.1 到 preview.13 的（preview.10 沒有公開發出），照下面整段重貼一次就會換成新版。**換版後請把正在跑的 aibd 關掉再開**。

**macOS（終端機，整段貼上）**
```sh
V=0.2.0-preview.14
B=https://github.com/ez2app/ez2-aib/releases/download/aibd-v$V
F=aibd-$V-aarch64-apple-darwin
curl -fLO "$B/$F" && curl -fLO "$B/SHA256SUMS" \
  && grep " $F\$" SHA256SUMS | shasum -a 256 -c - \
  && chmod +x "$F" && mkdir -p ~/.local/bin && mv "$F" ~/.local/bin/aibd \
  && ~/.local/bin/aibd --version && ~/.local/bin/aibd selfcheck
```
檢查碼不一致時會停下，不會安裝。想直接打 `aibd` 執行，要把 `~/.local/bin` 加進 PATH；不加也可以用完整路徑 `~/.local/bin/aibd`。

**Windows（命令提示字元 cmd，整段貼上；Windows 10 1803 以上內建 curl.exe 與 certutil）**
```bat
set V=0.2.0-preview.14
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

最後一步 `aibd setup` 會自己做完剩下的事，不用再打任何指令：把程式放到 `%LOCALAPPDATA%\AIB`、登入 Windows 時自動啟動、在桌面和開始功能表放「AIB」捷徑、在背景啟動、打開網頁。視窗會顯示一組配對碼（網頁上已經自動填好），照網頁的提示確認；網頁進得去之後再關掉這個黑色視窗，AIB 會繼續在背景跑。之後要開 AIB 就點「AIB」捷徑。
（電腦上已經有別的 `aib` 指令時不會另外放 `aib` 指令，用捷徑開。）請不要用「以系統管理員身分執行」。
AIB 已在跑時，它會先問要不要結束舊的（按 Enter 才結束；開著的 AI 席會一起停，資料留著）。

**自動推進兩支程式（macOS，終端機，整段貼上；先照上面裝好 aibd）**
```sh
V=0.2.0-preview.14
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
