# aibd 0.2.0-preview.17（預覽版）

> AIB 2.0 Rust 核心的第十七個預覽版。這一版的重點：**Windows 安裝時要打 y 才會結束正在跑的 AIB**（貼上內容尾巴的空行不會再誤結束它）、**找 Windows Hello 視窗的提示補齊四種語言**、**不是你在頁面開的完全權限夥伴，卡上會照實寫**，以及**內含的 SQLite 升到 3.54.1**（修一個已公告的問題）。Python 版 aib（1.x）已停止開發，不再修；這個 Rust 預覽版是它的接替者，但還沒有涵蓋 1.x 的全部功能。安裝這一版不會移除或更動現有的 1.x。

> **管理主機與管理網站仍是預覽功能：請只交給可以丟掉的測試站與測試容器，不要交正式站。**

## 這一版改了什麼
- **Windows `aibd setup`：打 y 再按 Enter 才結束舊的 AIB**：只按 Enter 或打別的都不會結束；問之前會先清掉主控台裡已經在排隊的按鍵（雙擊帶來的 Enter、貼上內容尾巴的空行）。preview.16 說明列的「空行可能被當成 Enter、不等人就結束」這一版修好。
- **找 Windows Hello 視窗的提示四種語言**：等你確認那一行（倒數中）的「看工作列閃的『Windows 安全性』或按 Alt+Tab」補上英 / 日 / 韓（preview.16 只有中文），時間過半後變粗體；配對因為還有一個 Hello 視窗開著而結束時，會寫明先把那個舊視窗按「取消」。
- **完全權限夥伴是誰開的，卡上照實寫**：用這台的開機權杖（`aibd ctl`）開出來的夥伴會記下是 ctl 開的；這樣開出來的完全權限夥伴，頁面的卡會寫不是你在頁面開的。呼叫端自己填「誰開的」會被拒絕。
- **帶倉開夥伴：開不成的原因在問指紋之前說**：起點不能開工、或磁碟放不下一份副本，會先說，不白按指紋。
- **搬席（把終端機舊席的信改送網頁夥伴）**：
  - `aibd ctl seat move` 讀得懂現在的 `bindings.json` 寫法（多包一層 `bindings`），舊寫法也照讀。
  - 搬進來的夥伴，aibd 啟動它時多給一個環境變數 `AIB_SEAT_CODE`，值是本人按指紋搬席時記下的舊席碼，讓它還在用的 1.x 指令認得自己是哪一席。沒搬過的夥伴沒有這個變數（也不會從 aibd 自己的環境繼承到）；請求不能自己設。這只是標籤，不是身分證明。
- **內含的 SQLite 升到 3.54.1**（rusqlite 0.41.1；公告 RUSTSEC-2026-0459：開到頁面大小不同的 `-wal` 檔時，可能讀回行程裡的舊記憶體內容）。資料庫格式不變：有測試確認舊版寫的檔照開、照讀、照寫。
- **Claude API Key 帳號的金鑰**：用完就從記憶體清掉，任何紀錄都不會印出來。
- **版本提醒讀得懂候選版**：`-preview.N-rc.M` 排在 preview N−1 之後、preview N 之前；裝了候選版的電腦不再顯示讀不到目前版本。
- **Mac：本人核准服務由 aibd 自己擔任**（Ez2 內部使用；一般使用者不受影響）：`aibd consent run-once` 直接當核准端——視窗上的字由單子的內容產生、執行的也是同一份內容；視窗固定五短行、只顯示一個檢查碼（單子自己的字帶不進第二個）；兩張單各問一次指紋；停止執行不跳指紋視窗；完成紀錄寫這次本人是怎麼被問的；換驗證方式期間舊鑰匙照常能簽。
- 沒有資料庫格式升級：preview.14 到 preview.16 的資料直接開。

## 仍然擋不了的（請照實知道）
- 同一台電腦、同一個帳號下別的 AI 工具讀得到這台的夥伴鑰匙檔，可以不經 AIB 直接連進測試容器。
- 別的 AI 工具若去操作你已經配對的頁面，AIB 分不出那不是你；開管主機席或管理網站席時，請不要同時讓別的 AI 操作這個瀏覽器。這也包括「結束 AIB」：已配對的頁面按得到它。
- 管理網站席與管主機席在 Windows 與 Linux 上的網路規則只是提示、擋不住。
- 版本提醒讀的是 GitHub 上公開的版本清單；GitHub 連不上時只會寫「查不到」，不會影響其他功能。
- `AIB_SEAT_CODE` 只是標籤：同一個帳號下的程式可以自己設這個環境變數，1.x 指令看到的席碼不能當成身分證明。

## 這一版還沒有
- **檔案簽章（Apple / Windows）**：`aibd.exe` 與 `aib-start.exe` 都還沒有簽章；`aibd update` 還不能直接自動驗證升級，請照下面「安裝」整段重貼。
- 管理網站席把程式推上站：頁面與打包功能已在，但主機端還沒接，推送會被主機拒絕。
- 主機端：preview.15 說明裡「還沒換上」的主機端變更（封存先準備停機頁、封存計畫的網域與天數、作業錯誤原因留存、一站一次一件、健康紀錄擁有者比對等），要等 Ez2 維運換上才生效；在那之前，不要對同一個站同時送兩個操作。
- 自有網域上線：開關關著。
- 主機卡的清快取、操作紀錄、網站掛掉 / SSL 快到期的背景通知。
- 管主機席與管理網站席只用 Claude（Codex 還沒有）。
- 從現在的 `aib` 匯入全部資料並取代。

## 這一版的驗證（照實）
- 實測數字與收據見 GitHub 上這一版的 release 頁（倉裡這份不放實測數字）。
- **這一版沒有在實體 Windows 電腦上由人走過一遍**：「打 y 才結束」與四種語言的 Hello 提示只有自動測試與雲端 Windows CI，沒有實機操作。
- `AIB_SEAT_CODE`：只有單元測試（搬過 / 沒搬過 / 搬回之後 / 請求自己設被拒）；沒有測試去讀一個真的啟動起來的夥伴的環境，也還沒在真的搬進來的夥伴上看過。
- 「結束 AIB 只接受已確認的內建頁面、其他一律拒絕」那組測試只在 macOS / Linux 跑；拒絕的程式碼各平台共用，但沒有在 Windows 上實證。
- 已知沒驗：配對後頁面的實機走查與本人指紋 / Windows Hello 實際操作；Windows 上的變種測試；主機端整合項目；`aibd consent run-once` 只在 Mac 用過。

## In English

The Python `aib` (1.x) is no longer developed or fixed; this Rust preview is its successor, but it does not yet cover everything 1.x does. Installing this version does not remove or change an existing 1.x.

### What is new
- **Windows `aibd setup`: only y then Enter ends the AIB that is running**: Enter alone, or anything else, does not. Keys already waiting in the console (the Enter of a double-click, a trailing empty line of the pasted block) are dropped before the question is asked. This fixes what the preview.16 notes listed (an empty line taken as Enter).
- **Where to find the Windows Hello window, in four languages**: the waiting line's hint (the flashing "Windows Security" on the taskbar, or Alt+Tab) is now also in English, Japanese and Korean (Chinese only in preview.16) and turns bold past half the time; a pairing that ended because a Hello window is still open says to cancel that stale window first.
- **Who opened a full-permission partner is shown as it is**: a partner opened with this computer's start token (`aibd ctl`) is recorded as opened by ctl, and the card of a full-permission partner opened that way says it was not opened by you on the page. A caller that names the opener itself is refused.
- **Opening a partner with a repo: what cannot work is said before the fingerprint**: a base it cannot start on, or no room for a copy.
- **Moving a terminal seat's mail to a web partner**: `aibd ctl seat move` reads `bindings.json` as it is written today (with the `bindings` layer) as well as the older shape. A partner that took a terminal seat's place is started with one more environment variable, `AIB_SEAT_CODE`: the old seat code recorded when the owner's fingerprint moved it, so the 1.x commands it still runs know which seat they are. A partner that was not moved does not have it (nor inherits it from aibd's own environment), and a request cannot set it. It is a label, not proof of identity.
- **Bundled SQLite 3.54.1** (rusqlite 0.41.1; advisory RUSTSEC-2026-0459: a database opened with a `-wal` file of another page size can return stale process memory). The stored format is unchanged; a test opens, reads and writes a file written by the older version.
- **A Claude API key account's key** is wiped from memory when it is no longer used and is never printed.
- **The version notice reads candidate versions**: `-preview.N-rc.M` sorts after preview N−1 and before preview N.
- **Mac: aibd itself is the owner-approval agent** (used inside Ez2; ordinary users are not affected): `aibd consent run-once` builds the window from the sheet's own bytes and runs those same bytes; the window stays five short lines and shows one checksum only; two sheets ask two fingerprints; stopping a run asks none; the done record says how the owner was asked; during a change of method the key in use still signs.
- No migration: data of preview.14 to preview.16 opens as is.

### What it still cannot stop
- Another AI tool of the same account can read the partner key file and reach the test containers without AIB.
- Another AI tool driving your paired page cannot be told apart from you; while a host or manage-site seat is open, do not let another AI drive this browser. This includes 「結束 AIB」: a paired page can press it.
- On Windows and Linux the host seat's and manage-site seat's network rules are advisory only.
- The version notice reads GitHub's public release list; when GitHub cannot be reached it says so.
- `AIB_SEAT_CODE` is a label only: a program of the same account can set the variable itself.

### Not in this version yet
- File signing (Apple / Windows): neither `aibd.exe` nor `aib-start.exe` is signed; `aibd update` cannot verify an upgrade by itself yet, so paste the whole Install block again.
- Pushing code to a site from a manage-site seat (the host side refuses it).
- Host side: the host-side changes preview.15 listed as not rolled out (suspension page first, the archive plan's domain and days, kept operation errors, one operation per site, the health log's owner check) take effect once Ez2 operations update the host; until then, do not send two operations to the same site at once.
- Own-domain go-live: switched off.
- Host card cache clearing, the activity log, background notices for a site down or SSL near expiry.
- Host and manage-site seats use Claude only.
- Importing everything from the current `aib` to replace it.

### What was verified (as it is)
- Measured numbers and receipts are on this version's GitHub release page (this file in the repository carries none).
- **Nobody walked this version through on a physical Windows computer**: "y then Enter" and the four-language Hello hint have automated tests and the cloud Windows CI only.
- `AIB_SEAT_CODE` has unit tests only (moved / not moved / moved back / a request setting it is refused); no test reads the environment of a partner that was really started, and it has not been looked at on a really moved partner yet.
- The tests that 「結束 AIB」 is taken only from the confirmed built-in page and refused for everyone else run on macOS / Linux only; the refusal code is shared by every platform but was not proven on Windows.
- Not verified yet: the paired-page live walkthrough and real owner fingerprint / Windows Hello use; mutation tests on Windows; host-side integration; `aibd consent run-once` was used on a Mac only.

### Before you update
- **From preview.14, preview.15 or preview.16**: no database format change; stop `aibd`, install, start again. On Windows, quit AIB first (「結束 AIB」 on the page of your current version if it has one, or close the black window), then run the Install block.
- **From preview.13 or earlier**: the first start applies migration 0008 (`0008_seat_site`); afterwards preview.13 and earlier cannot open the data (`UnknownMigration`). **Stop `aibd` and back up the whole data folder first**:
  - macOS: `~/Library/Application Support/app.Ez2.AIB` (contains `aibd.sqlite`)
  - Windows: `%LOCALAPPDATA%\Ez2\AIB\data` (or `%APPDATA%\Ez2\AIB\data` if an older install already uses it — check both and back up whichever exists; if `AIBD_DATA_DIR` is set, back up that path)
- Stopping `aibd` closes running AI seats (the data stays).
- To roll back: stop `aibd`, restore the backed-up folder in full, then reinstall the older version.
- How to verify: run `aibd --version` and `aibd selfcheck`.

## 支援平台
| 平台 | 檔案 |
|---|---|
| macOS(Apple 晶片 M1 以上) | `aibd-0.2.0-preview.17-aarch64-apple-darwin`、`aib-drive-0.2.0-preview.17-aarch64-apple-darwin`、`aib-slice-0.2.0-preview.17-aarch64-apple-darwin` |
| Windows x64（雲端 Windows CI 在內建 Administrator 帳號下跑過整套編譯與測試） | `aibd-0.2.0-preview.17-x86_64-pc-windows-msvc.exe`、`aib-drive-0.2.0-preview.17-x86_64-pc-windows-msvc.exe`、`aib-slice-0.2.0-preview.17-x86_64-pc-windows-msvc.exe`；另附 `aibd-starter-0.2.0-preview.17-x86_64-pc-windows-msvc.exe` 只供比對（它已內含在 aibd 裡、由 `aibd setup` 放好，不用另外下載） |

## 更新前先知道
- **從 preview.14、preview.15 或 preview.16 換**：資料庫格式不變；關掉 aibd → 裝新版 → 再開。Windows 請先結束 AIB（舊版頁面若有「結束 AIB」就按它，否則關掉那個黑色視窗）再貼下面的安裝段。
- **從 preview.13 或更早換**：第一次啟動會套用格式升級 0008（`0008_seat_site`），之後 preview.13 及更早版本都開不起來；**換版前請先關掉 aibd，把整個資料夾備份起來**：
  - macOS：`~/Library/Application Support/app.Ez2.AIB`（內有 `aibd.sqlite`）
  - Windows：`%LOCALAPPDATA%\Ez2\AIB\data`（若舊裝已有 `%APPDATA%\Ez2\AIB\data` 則為該資料夾——兩個都看、有哪個備哪個；若有設 `AIBD_DATA_DIR` 則以該路徑為準）
- 關掉 `aibd` 時正在跑的 AI 席會一起停掉（資料留著）。
- 要退回舊版：關掉 aibd → 把備份的資料夾整個放回原位 → 再裝回舊版。

## 安裝
已裝 preview.1 到 preview.16 的（preview.10 沒有公開發出），照下面整段重貼一次就會換成新版。**換版後請把正在跑的 aibd 關掉再開**。

**macOS（終端機，整段貼上）**
```sh
V=0.2.0-preview.17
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
set V=0.2.0-preview.17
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

最後一步 `aibd setup` 會自己做完剩下的事，不用再打任何指令：把程式與無視窗啟動程式放到 `%LOCALAPPDATA%\AIB`、登入 Windows 時自動啟動、在桌面和開始功能表放「AIB」捷徑、在背景啟動（不開視窗）、打開網頁。你貼指令的這個視窗會顯示一組配對碼（網頁上已經自動填好），照網頁的提示確認；網頁進得去之後就可以關掉這個視窗，AIB 會繼續在背景跑。之後要開 AIB 就點「AIB」捷徑；要關 AIB 就在頁面的設定面板按「結束 AIB」。
（電腦上已經有別的 `aib` 指令時不會另外放 `aib` 指令，用捷徑開。）請不要用「以系統管理員身分執行」。
AIB 已在跑時，它會先問要不要結束舊的（打 y 再按 Enter 才結束，只按 Enter 或打別的都不會；開著的 AI 席會一起停，資料留著）。

**自動推進兩支程式（macOS，終端機，整段貼上；先照上面裝好 aibd）**
```sh
V=0.2.0-preview.17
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
