<!-- DRAFT(12-07 08de5,ebab8 夜間令 NIGHT-PLAN-pv18-ebab8-1207):發版當下只留「已合進 main」的段落;沒合的整段刪掉並列進「這一版還沒有」。
     待定段落用 [候選:PR / 分支 / 負責席] 標;打 tag 前由統籌派的席讀過、刪掉所有 [候選…] 標記與這段註解。 -->
# aibd 0.2.0-preview.18（預覽版）

> AIB 2.0 Rust 核心的第十八個預覽版。[發版當下填一句這版重點，只寫已合的。] Python 版 aib（1.x）已停止開發，不再修；這個 Rust 預覽版是它的接替者，但還沒有涵蓋 1.x 的全部功能。安裝這一版不會移除或更動現有的 1.x。

> **管理主機與管理網站仍是預覽功能：請只交給可以丟掉的測試站與測試容器，不要交正式站。**

## 這一版改了什麼
- [候選:第 3 片 feat/login-ticket-slice3-08de5-1206 / 08de5] **Mac：主機單登入 root 時帶一次性的登入票**（Ez2 內部使用；一般使用者不受影響）：要連到有登入閘的主機的單子，本人按指紋核准時，aibd 同時簽一張只給這次執行用的票（P-256 與 ML-DSA-65 兩個簽章，ML-DSA 的鑰匙用 `aibd ctl login-key init` 在這台電腦做一次、種子只留在這台）。票上寫著目標主機的主機鑰匙，拿到別台主機用不了。票不交給單子：單子要連那台主機只能經 `"$AIBD" consent ssh <主機> -- <指令>` 由 aibd 代開連線；單子裡直接寫 `ssh` 連任何主機，送單前的檢查就會擋下。哪些主機有登入閘，由這台的 `~/.ez2-aib/hosts.json` 設定（`login_gate`），程式裡不寫主機名。
- [候選:S2 fix/signlint-s2-quoted-08de5-1206 / 08de5] 送單前的檢查（signlint）：指令名加了引號（`'false'`、`"ssh"`）或前面有反斜線，也照實當成那個指令判斷。
- [候選:H6 / 6770f] [6770f 填]
- [候選:#936 / ?] [負責席填]
- [候選:#932 #935 #931 #934 #937 / 各席] [09:00 前綠且合的才寫]
- 沒有資料庫格式升級：preview.17 的資料直接開。[若有合進 migration,改這行]

## 仍然擋不了的（請照實知道）
- 同一台電腦、同一個帳號下別的 AI 工具讀得到這台的夥伴鑰匙檔，可以不經 AIB 直接連進測試容器。
- 別的 AI 工具若去操作你已經配對的頁面，AIB 分不出那不是你；開管主機席或管理網站席時，請不要同時讓別的 AI 操作這個瀏覽器。這也包括「結束 AIB」：已配對的頁面按得到它。
- 管理網站席與管主機席在 Windows 與 Linux 上的網路規則只是提示、擋不住。
- 版本提醒讀的是 GitHub 上公開的版本清單；GitHub 連不上時只會寫「查不到」，不會影響其他功能。
- [候選:第 3 片] `hosts.json` 的 `login_gate` 不是防線：同一個帳號下的程式改得到它。它只決定 aibd 對哪些主機發票；真正擋人的是主機上的登入閘（改成只放行驗過的票之後）。

## 這一版還沒有
- **檔案簽章（Apple / Windows）**：`aibd.exe` 與 `aib-start.exe` 都還沒有簽章；`aibd update` 還不能直接自動驗證升級，請照下面「安裝」整段重貼。
- 管理網站席把程式推上站：頁面與打包功能已在，但主機端還沒接，推送會被主機拒絕。
- 自有網域上線：開關關著。
- 主機卡的清快取、操作紀錄、網站掛掉 / SSL 快到期的背景通知。
- 管主機席與管理網站席只用 Claude（Codex 還沒有）。
- 從現在的 `aib` 匯入全部資料並取代。
- [候選:第 3 片] 主機上的登入閘仍是「只記不擋」：放好公鑰、換成看得懂這版票的閘門、改登入鑰匙設定，都要另外的主機單；只記不擋觀察期過了才改成擋。
- [發版當下:沒趕上 09:00 的 PR 列在這]

## 這一版的驗證（照實）
- 實測數字與收據見 GitHub 上這一版的 release 頁（倉裡這份不放實測數字）。
- [候選:第 3 片] 登入票：單元 / 整合測試與變種測試（收據 08de5-slice3-d352ac2d5d）；還沒有一張真的票送到真的主機（主機上的閘門要等另一張主機單換版）。
- [發版當下:各 PR 的收據與沒驗的項目]

## In English

The Python `aib` (1.x) is no longer developed or fixed; this Rust preview is its successor, but it does not yet cover everything 1.x does. Installing this version does not remove or change an existing 1.x.

### What is new
- [candidate: slice 3 / 08de5] **Mac: a one-time root login ticket for host sheets** (Ez2 internal; ordinary users are not affected): when the owner approves, with a fingerprint, a sheet that reaches a host with a login gate, aibd also signs a ticket for that one run (P-256 and ML-DSA-65; the ML-DSA key is made once on this computer with `aibd ctl login-key init` and its seed stays here). The ticket names the target's host key, so it is no use on another host. The sheet never gets the ticket: it reaches that host only through `"$AIBD" consent ssh <host> -- <command>`, which aibd opens for it; a plain `ssh` to any host in such a sheet is refused by the pre-send check. Which hosts have a gate comes from this computer's `~/.ez2-aib/hosts.json` (`login_gate`); no host name is written in the program.
- [candidate: S2 / 08de5] The pre-send check (signlint) reads a command name in quotes (`'false'`, `"ssh"`) or after a backslash as that command.
- [candidates: H6, #936, #932 #935 #931 #934 #937: filled at the cut, merged ones only]
- No database migration: preview.17 data opens as is.

### Not yet in this version
- No file signing (Apple / Windows); no web-seat push to sites; custom domains off; host card cache purge / audit log / background alerts; host and web seats use Claude only; no full import from `aib`.
- [candidate: slice 3] The host's login gate still only logs: placing the keys, a gate that reads this version's tickets, and the login key settings each take a separate host sheet; it starts refusing only after the logging period.

### Before you update
- **From preview.14 to preview.17**: no database format change; stop `aibd`, install, start again. On Windows, quit AIB first (「結束 AIB」 on the page of your current version if it has one, or close the black window), then run the Install block.
- **From preview.13 or earlier**: the first start applies migration 0008 (`0008_seat_site`); afterwards preview.13 and earlier cannot open the data (`UnknownMigration`). **Stop `aibd` and back up the whole data folder first**:
  - macOS: `~/Library/Application Support/app.Ez2.AIB` (contains `aibd.sqlite`)
  - Windows: `%LOCALAPPDATA%\Ez2\AIB\data` (or `%APPDATA%\Ez2\AIB\data` if an older install already uses it — check both and back up whichever exists; if `AIBD_DATA_DIR` is set, back up that path)
- Stopping `aibd` closes running AI seats (the data stays).
- To roll back: stop `aibd`, restore the backed-up folder in full, then reinstall the older version.
- How to verify: run `aibd --version` and `aibd selfcheck`.

## 支援平台
| 平台 | 檔案 |
|---|---|
| macOS(Apple 晶片 M1 以上) | `aibd-0.2.0-preview.18-aarch64-apple-darwin`、`aib-drive-0.2.0-preview.18-aarch64-apple-darwin`、`aib-slice-0.2.0-preview.18-aarch64-apple-darwin` |
| Windows x64（雲端 Windows CI 在內建 Administrator 帳號下跑過整套編譯與測試） | `aibd-0.2.0-preview.18-x86_64-pc-windows-msvc.exe`、`aib-drive-0.2.0-preview.18-x86_64-pc-windows-msvc.exe`、`aib-slice-0.2.0-preview.18-x86_64-pc-windows-msvc.exe`；另附 `aibd-starter-0.2.0-preview.18-x86_64-pc-windows-msvc.exe` 只供比對（它已內含在 aibd 裡、由 `aibd setup` 放好，不用另外下載） |

## 更新前先知道
- **從 preview.14 到 preview.17 換**：資料庫格式不變；關掉 aibd → 裝新版 → 再開。Windows 請先結束 AIB（舊版頁面若有「結束 AIB」就按它，否則關掉那個黑色視窗）再貼下面的安裝段。
- **從 preview.13 或更早換**：第一次啟動會套用格式升級 0008（`0008_seat_site`），之後 preview.13 及更早版本都開不起來；**換版前請先關掉 aibd，把整個資料夾備份起來**：
  - macOS：`~/Library/Application Support/app.Ez2.AIB`（內有 `aibd.sqlite`）
  - Windows：`%LOCALAPPDATA%\Ez2\AIB\data`（若舊裝已有 `%APPDATA%\Ez2\AIB\data` 則為該資料夾——兩個都看、有哪個備哪個；若有設 `AIBD_DATA_DIR` 則以該路徑為準）
- 關掉 `aibd` 時正在跑的 AI 席會一起停掉（資料留著）。
- 要退回舊版：關掉 aibd → 把備份的資料夾整個放回原位 → 再裝回舊版。

## 安裝
已裝 preview.1 到 preview.17 的（preview.10 沒有公開發出），照下面整段重貼一次就會換成新版。**換版後請把正在跑的 aibd 關掉再開**。

**macOS（終端機，整段貼上）**
```sh
V=0.2.0-preview.18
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
set V=0.2.0-preview.18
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
V=0.2.0-preview.18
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
