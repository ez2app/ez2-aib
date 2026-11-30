# aibd 0.2.0-preview.12（預覽版）

> AIB 2.0 Rust 核心的第十二個預覽版。修好 preview.11 從頁面拿掉主機、收回網站鑰匙按了不會完成的問題；管主機席每一次從頁面再啟動都要本人指紋，而且它只剩自己的主機工具與讀信、讀對話，不能再寄信給別席或在對話裡貼文。它仍與 Python `aib` 並存、不取代現有環境。

> **管理主機仍是預覽功能：請只交給它可以丟掉的測試容器，不要交正式站。**

## 這一版改了什麼
- **從頁面拿掉主機、收回網站測試容器的夥伴鑰匙，現在會完成（已修）**：按下去先問指紋，確認後頁面會把你的同意送回 AIB，才真的拿掉。preview.11 這兩件按了不會完成。
- **管主機席從頁面再啟動，每一次都要本人指紋**：再啟動、換模型、清對話都會跳指紋視窗，視窗寫明是哪一席、哪個動作、會交給它哪幾台主機，以及之後它下的指令不會逐條問你。已經不在清單上的測試容器，問你之前就會被拒。
- **管主機席不能套用權限範本或調低權限**（會被拒）；要改請關掉再開。
- **調低一個正在跑的完全權限席，它會馬上停下**，不會自己再起來；要用新的權限，請按「再啟動」（要指紋）。
- **AIB 自己不會把管主機席、或讀不出是哪一種的席帶回來**：aibd 重新啟動時、帳號額滿換到下一個帳號時都一樣，它們停著等你。
- **管主機席往外只留回你**：它只能用自己的兩個主機工具（`host_list` / `host_exec`）、讀寄給它的信、讀對話；寄信給別席、在對話裡貼文、看席位清單、寫進度、標信件已處理都會被 AIB 拒絕。它這一輪的回答只留在它自己的視窗，不會被帶到別的對話。
- **頁面**：
  - 管主機席有自己的標章與「管主機」標籤；同名的席會顯示席碼。
  - 停下來的管主機席、因調低權限而停下的完全權限席，會有一行寫明為什麼停，旁邊就是「再啟動」。
  - 主機欄一打開就列出清單；網站的測試容器掛在它所屬伺服器的卡片下面，每個都有「收回網站鑰匙」（先確認、再指紋）。
  - 停下的席，視窗裡「停止」換成「再啟動」並用文字寫出狀態；頁面上原本叫「重開」的按鈕都改叫「再啟動」。
  - 沒有停乾淨的席多一個「再停一次」，並寫出還有幾個行程在跑。
- **新手指引「說第一句」那一步，AI 回話後會自己打勾往下走**：preview.11 要重新整理頁面才會動。按「打開 + AI 夥伴」那一步，第一次按就會往下（preview.11 要按兩次）。
- **Windows 安裝的最後一步會跑 `aibd setup`**：放「AIB」捷徑、登入 Windows 時自動啟動、在背景啟動並打開網頁，裝完不用再打指令（見下面「安裝」）。

## 仍然擋不了的（請照實知道）
- 同一台電腦、同一個帳號下別的 AI 工具（例如終端機裡的 AI）讀得到這台的夥伴鑰匙檔，可以不經 AIB 直接連進測試容器。
- 別的 AI 工具若去操作你已經配對的頁面、對管主機席打字，AIB 分不出那不是你。開管主機席的時候，請不要同時讓別的 AI 操作這個瀏覽器。
- 管主機席讀得到對話（包括延續配對開的對話的標題）；它讀到的主機輸出是不可信的內容。

## 這一版還沒有
- 管主機席在 Windows 上還不能開，也只用 Claude。
- 檔案簽章（Apple / Windows）：還沒有簽章，`aibd update` 還不能直接自動驗證升級；請照下面「安裝」整段重貼。
- 從現在的 `aib` 匯入全部資料並取代。

## 這一版的驗證（照實）
- 雲端那一輪在這一版最終的程式碼上跑：Linux、macOS、Windows 的整套編譯檢查與測試，以及 Linux 與 macOS 的變種測試；全過才合併發版。
- 較早一輪（在加入頁面測試修正、頁面引導的一處小改與 Windows 安裝說明之前的程式碼上）：macOS（Apple 晶片）整套 5881 項過、0 項失敗；一台實體 Windows 11 電腦整套 4764 項過、0 項失敗；macOS 上的變種測試 1956 把全部咬到，沒有一把是因為編不過才算咬到。
- 頁面測試改成起 node 時關掉背景編譯：node 結束時偶爾會卡住，讓變種測試跑到時限。跑不完的一律算失敗，不算咬到。
- 還沒驗：Windows 上的變種測試。

## In English

### What is new
- **Removing a host from the page, and taking a site test container's partner key back, now complete (fixed).** Your fingerprint is asked first; then the page sends your approval back to AIB and the removal happens. In preview.11 neither completed.
- **Starting a host seat again from the page asks your fingerprint every time**: restart, a model change and clearing the conversation each open the fingerprint window. It says which seat, which act, which hosts are handed to it, and that its commands are not asked one by one afterwards. A test container no longer on the list is refused before you are asked.
- **A host seat cannot take a permission template or be lowered** (refused); close it and open it again instead.
- **Lowering a running full-permission seat stops it now**, and it does not start again by itself; press 再啟動 (restart, with your fingerprint) to use the new permissions.
- **AIB does not bring back a host seat, or a seat whose kind it cannot read, by itself**: not when aibd starts again, and not when a full account hands over to the next one. They wait for you.
- **A host seat reaches out only to you**: it has its two host tools (`host_list` / `host_exec`), reading its mail and reading conversations. Mailing other seats, posting in conversations, the seat list, progress writes and marking mail done are refused by AIB. Its turn's answer stays in its own window and is not carried into another conversation.
- **Page**: a host seat has its own badge and a 管主機 tag, and seats with the same name show their code; a stopped host seat, and a full-permission seat stopped by lowering it, get a line saying why with 再啟動 beside it; the host rail lists hosts as soon as it opens, with site test containers under their server's card, each with 收回網站鑰匙 (take the key back: confirm, then fingerprint); a stopped seat's window offers 再啟動 in place of 停止 and says its state in words; every seat button the page called 重開 is now 再啟動; a seat that did not stop cleanly gets 再停一次 (stop again) and the number of processes still running.
- **The getting-started guide's "say your first thing" step ticks itself and moves on once the AI answers**; in preview.11 it needed a page reload. The "open + AI 夥伴" step moves on at the first click (preview.11 needed two).
- **The Windows install ends by running `aibd setup`**: it puts an "AIB" shortcut in place, starts AIB when you sign in to Windows, starts it in the background and opens the page, so nothing is left to type (see the install section below).

### What it still cannot stop
- Another AI tool of the same account on this computer (a terminal AI, for example) can read the partner key file and reach the test containers without AIB.
- Another AI tool driving your paired page and typing to the host seat cannot be told apart from you; while a host seat is open, do not let another AI drive this browser.
- The host seat can read conversations (including the title of one opened through a carried pairing); what it reads from the hosts is untrusted.

### Not in this version yet
- The host seat does not open on Windows yet, and uses Claude only.
- Signed files (Apple / Windows): there is no signature yet, so `aibd update` cannot verify an upgrade by itself; paste the whole install block below again.
- Importing everything from the current `aib` and replacing it.

### What was verified (as it is)
- The cloud run is on this version's final code: the full lint and test suite on Linux, macOS and Windows, and the mutation tests on Linux and macOS. It has to pass before this version is merged and released.
- An earlier run (on the code before the page-test fixes, one small change to the page guide and the Windows install notes): on macOS (Apple silicon) 5881 tests passed, 0 failed; on a physical Windows 11 PC 4764 passed, 0 failed; on macOS all 1956 mutation tests caught their mutant, none counted only because it failed to build.
- The page tests now start node with background compiling turned off: node sometimes hung while exiting, which ran mutation tests into their time limit. A run that does not finish counts as a failure, never as a catch.
- Not verified yet: the mutation tests on Windows.

### Before you update
- From preview.11 the database does not change format. From preview.9 or earlier, the first start changes it (migration 0007) and preview.9 cannot open it afterwards: stop aibd and back up the whole data folder first (see below).

## 支援平台
| 平台 | 檔案 |
|---|---|
| macOS(Apple 晶片 M1 以上) | `aibd-0.2.0-preview.12-aarch64-apple-darwin`、`aib-drive-0.2.0-preview.12-aarch64-apple-darwin`、`aib-slice-0.2.0-preview.12-aarch64-apple-darwin` |
| Windows x64(整套測試在一台實體 Windows 11 電腦上跑過) | `aibd-0.2.0-preview.12-x86_64-pc-windows-msvc.exe`、`aib-drive-0.2.0-preview.12-x86_64-pc-windows-msvc.exe`、`aib-slice-0.2.0-preview.12-x86_64-pc-windows-msvc.exe` |

## 更新前先讀：資料庫會換格式

**從 preview.11 換上這一版，資料庫不換格式。從 preview.9 以前換上，第一次啟動會把資料庫換成新格式（遷移 0007）；更新後不能直接裝回 preview.9：舊版打不開新格式，要退回只能還原備份。**

**更新前請先把 aibd 關掉，再備份整個資料夾：**
- macOS：資料夾 `~/Library/Application Support/app.Ez2.AIB`。先在終端機貼 `launchctl bootout gui/$(id -u)/app.ez2.aibd` 關掉 aibd，再把整個資料夾複製一份。
- Windows：資料夾 `%LOCALAPPDATA%\Ez2\AIB\data`（舊版裝過、已有 `%APPDATA%\Ez2\AIB\data` 的就是那一個）。先在工作管理員結束 `aibd.exe`，再把整個資料夾複製一份。
- 一定要包含的檔：`aibd.sqlite`、`messages.sqlite`、`workspace.sqlite`，以及各自旁邊的 `-wal`、`-shm`（有的話）。整個資料夾一起拷最簡單；只拷 `.sqlite` 不拷 `-wal` 會少掉最近的資料。

要退回 preview.11：關掉 aibd → 再裝回 preview.11（資料庫格式相同）。要退回 preview.9：關掉 aibd → 把備份的資料夾整個放回原位 → 再裝回 preview.9。

## 安裝
已裝 preview.1 到 preview.11 的(preview.10 沒有公開發出)，照下面整段重貼一次就會換成新版。**換版後請把正在跑的 aibd 關掉再開**。

**macOS(終端機,整段貼上)**
```sh
V=0.2.0-preview.12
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
set V=0.2.0-preview.12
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
V=0.2.0-preview.12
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
