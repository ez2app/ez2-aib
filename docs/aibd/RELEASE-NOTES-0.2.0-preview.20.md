# aibd 0.2.0-preview.20（預覽版）

> AIB 2.0 Rust 核心的第二十個預覽版。**aibd 這一版調整「安全」席與管主機席的啟動設定，以及文字送給 AI 的方式；建議更新，並重新開啟這兩種席。** aib-drive、aib-slice 只跟著換版本號。其他新東西在雲端主機那一支（aib-cloud-host），見 [cloud-host 0.2.0-preview.20 說明](../cloud-host/CLOUD-HOST-RELEASE-NOTES-0.2.0-preview.20.md)。Python 版 aib（1.x）已停止開發，不再修；安裝這一版不會移除或更動現有的 1.x。

> **管理主機與管理網站仍是預覽功能：請只交給可以丟掉的測試站與測試容器，不要交正式站。**

## 這一版改了什麼
- 調整「安全」席與管主機席的啟動設定，以及文字送給 AI 的方式。
- 修好 Grok、Copilot、Antigravity 席「再啟動」或 AIB 重開後不回話的問題。這三家再啟動後是新的對話，不記得之前說過的話。
- 已經在用 preview.19 的也建議更新：照下面「安裝」整段重貼，再把開著的「安全」席與管主機席關掉、重新開啟。更新後管主機席會停著，這是正常的；請你本人按「再啟動」。

## 這一版的驗證（照實）
- aibd 的程式碼和 aibd-v0.2.0-preview.19 相比，只改了上面寫的；cloud-host 的驗證在它自己的說明裡。
- 在 Mac 上用各家真的程式、對測試用的服務驗過；Windows 實機只驗了 Claude 的「安全」席（開啟、回話、再啟動）。沒有用真帳號登入驗。

## In English
### What is new
aibd 0.2.0-preview.20 changes the settings that safe seats and host seats start with, and how text is passed to the AI. Grok, Copilot and Antigravity seats answer again after they are restarted or AIB itself restarts; such a seat starts a new conversation and does not remember the earlier one. We recommend updating, then closing your open safe and host seats and opening them again. After the update a host seat stays stopped; this is normal. Press "Start again" on it yourself. Checked on a Mac with each vendor's real program against a test service; on a real Windows computer only Claude safe seats were checked (open, answer, restart). Not checked signed in with a real account. aib-drive and aib-slice only follow the version number. What else is new in this version is in the cloud host (aib-cloud-host); see the cloud-host 0.2.0-preview.20 notes. Hand the host and site features only test sites and test containers you can throw away.

## 支援平台
| 平台 | 檔案 |
|---|---|
| macOS(Apple 晶片 M1 以上) | `aibd-0.2.0-preview.20-aarch64-apple-darwin`、`aib-drive-0.2.0-preview.20-aarch64-apple-darwin`、`aib-slice-0.2.0-preview.20-aarch64-apple-darwin` |
| Windows x64（是否在 Windows 跑過整套編譯與測試，以發版那顆頭的 CI 為準） | `aibd-0.2.0-preview.20-x86_64-pc-windows-msvc.exe`、`aib-drive-0.2.0-preview.20-x86_64-pc-windows-msvc.exe`、`aib-slice-0.2.0-preview.20-x86_64-pc-windows-msvc.exe`；另附 `aibd-starter-0.2.0-preview.20-x86_64-pc-windows-msvc.exe` 只供比對（它已內含在 aibd 裡、由 `aibd setup` 放好，不用另外下載） |

## 更新前先知道
- **從 preview.14 到 preview.19 換**：資料庫格式不變；關掉 aibd → 裝新版 → 再開。Windows 請先結束 AIB（舊版頁面若有「結束 AIB」就按它，否則關掉那個黑色視窗）再貼下面的安裝段。
- **從 preview.13 或更早換**：第一次啟動會套用格式升級 0008（`0008_seat_site`），之後 preview.13 及更早版本都開不起來；**換版前請先關掉 aibd，把整個資料夾備份起來**：
  - macOS：`~/Library/Application Support/app.Ez2.AIB`（內有 `aibd.sqlite`）
  - Windows：`%LOCALAPPDATA%\Ez2\AIB\data`（若舊裝已有 `%APPDATA%\Ez2\AIB\data` 則為該資料夾——兩個都看、有哪個備哪個；若有設 `AIBD_DATA_DIR` 則以該路徑為準）
- 關掉 `aibd` 時正在跑的 AI 席會一起停掉（資料留著）。
- 要退回舊版：關掉 aibd → 把備份的資料夾整個放回原位 → 再裝回舊版。
- Mac 要用 📸 十字選取框：第一次按時若頁面說要權限，請自己到「系統設定 → 隱私權與安全性 → 螢幕錄製」打開 AIB，再按一次。

## 安裝
已裝 preview.1 到 preview.19 的（preview.10 沒有公開發出），照下面整段重貼一次就會換成新版。**換版後請把正在跑的 aibd 關掉再開**。

**macOS（終端機，整段貼上）**
```sh
V=0.2.0-preview.20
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
set V=0.2.0-preview.20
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
V=0.2.0-preview.20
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
