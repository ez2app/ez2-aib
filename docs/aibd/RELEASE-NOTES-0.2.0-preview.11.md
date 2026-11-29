# aibd 0.2.0-preview.11（預覽版）

> AIB 2.0 Rust 核心的第十一個預覽版。**preview.10 沒有公開發出**，這一版是 preview.9 之後的下一個公開版，包含 preview.10 的全部內容（**管理主機（預覽功能）**：登記自己的伺服器與網站的測試容器，開一位只能在指派的測試容器上跑指令的 **管主機席**），再加上管主機席只收本人的字。它仍與 Python `aib` 並存、不取代現有環境。

> **管理主機是預覽功能：請只交給它可以丟掉的測試容器，不要交正式站。**

## 這一版改了什麼
- **管理主機與管主機席（預覽，preview.10 的內容）**：**只用可以丟掉的測試容器，不要交正式的網站。**
  - 頁面可以手動登記伺服器（只檢查連線），也可以登記網站的測試容器。
  - 管主機席只在這台 AIB 的內建頁開，**第一次開要本人指紋**（重開見下面）；只用 Claude，這一版 Windows 還不能開。開席視窗的主機清單只列測試容器。
  - 管主機席沒有任何內建工具（不讀寫檔、不自己連網；寄信與對話這些 AIB 自己的工具仍然有），只能用 `host_list` / `host_exec` 在指派給它的測試容器上跑指令；每條指令都留紀錄。**它對那幾台下的指令不會逐條問你**：開席卡與指紋視窗都寫明了。
  - 經主機跳板連到測試容器時，資料夾路徑有空白（例如 macOS 的「Application Support」）也連得上。
- **管主機席只收本人的字（已修）**：它只收你從這一輪配對的內建頁打的字；別席寄信、派工、對話裡點名、定時送話都到不了它（定時送話不能對它設）。preview.10 說明裡「兩條已知的路」——別席寄信給管主機席、經共同對話從沒重新配對的頁或使用者資料夾的頁送字——這一版都關了。
- **管主機席不會在 aibd 重新啟動時自己回來**：電腦重開或 aibd 重開後，管主機席停著等你。**但在頁面上對它做任何會重開它的動作（重開、換模型、清對話、調低權限）現在都不再問指紋**，它會接著原本的對話與指派的測試容器回來。帳號額滿時 AIB 不會替管主機席自動換帳號（它沒有工具、送不出交接單，這不是專為管主機席寫的擋法）。下一版改成每一個入口都要本人重新確認。管主機席用完請從頁面關掉。
- **沙盒開發席多一道明列的拒讀**：除了原本的「席資料夾以外一律不讀」，現在也點名拒讀 AIB 自己放鑰匙的資料夾。這是多一道明列，不代表同一個帳號下別的程式拿不到鑰匙。
- 頁面的新指引與動畫；加好主機之後的指引也更新了。
- **每席自己的帳號順序**、**每個品牌的預設型號**，以及其他跟著 main 一起的修正。
- 自動推進（`aib-drive`、`aib-slice`）跟著 main 更新；出廠開關仍全關。

## 仍然擋不了的（請照實知道）
- 同一台電腦、同一個帳號下別的 AI 工具（例如終端機裡的 AI）讀得到這台的夥伴鑰匙檔，可以不經 AIB 直接連進測試容器。
- 別的 AI 工具若去操作你已經配對的頁面、對管主機席打字，AIB 分不出那不是你。開管主機席的時候，請不要同時讓別的 AI 操作這個瀏覽器。
- 用延續配對開的對話，標題管主機席讀得到；主機指令的輸出是不可信的內容。
- 管主機席讀到的主機輸出是不可信的內容，而它可以寄信給別的席、在對話裡貼文。開著管主機席的時候，不要讓別的席照它轉來的話去做事；最穩的做法是那段時間不開別的席。

## 這一版還沒有
- **從頁面拿掉已登記的主機或測試容器、收回網站測試容器上的夥伴鑰匙**：這一版按了會跳出指紋視窗，但不會完成，什麼都不會改（頁面沒有把你的確認送回 AIB），下一版修。要讓那把夥伴鑰匙失效，請在你自己的測試容器上移除那把夥伴公鑰，或把測試容器丟掉重建。
- 檔案簽章（Apple / Windows）：還沒有簽章，`aibd update` 還不能直接自動驗證升級；請照下面「安裝」整段重貼。
- 從現在的 `aib` 匯入全部資料並取代。

## In English

preview.10 was not published; preview.11 is the next public version after preview.9 and carries all of preview.10.

### Before you update
- **The database changes format** (migration 0007) on the first start after preview.9 or earlier. **preview.9 cannot be put straight back afterwards**: it cannot open the new format; going back means restoring a backup.
- **Stop aibd, then back up the whole data folder**: macOS `~/Library/Application Support/app.Ez2.AIB` (stop with `launchctl bootout gui/$(id -u)/app.ez2.aibd`); Windows `%LOCALAPPDATA%\Ez2\AIB\data` (or `%APPDATA%\Ez2\AIB\data` if an older install made that one; end `aibd.exe` in Task Manager). Include `aibd.sqlite`, `messages.sqlite`, `workspace.sqlite` and each one's `-wal` / `-shm` files; copying the whole folder is simplest.
- To go back: stop aibd, put the backed-up folder back, install preview.9 again.

### What is new
- **Managed hosts and the host seat (preview, from preview.10).** **Use only test containers you can throw away, never a live site.** Register your own server by hand and the test containers of a site. A host seat opens only from this machine's built-in page, with your fingerprint the first time (see restarting below); Claude only, not on Windows yet; the open window lists only test containers. It has no built-in tool (it still has AIB's own mail and conversation tools) and runs commands only on the test containers given to it, through `host_list` / `host_exec`; every command is logged. **The commands it runs there are not asked one by one**: its open card and the fingerprint window say so.
- **The host seat hears only you (fixed).** Words reach it only from the built-in page paired this round; mail from other seats, dispatch, a mention in a conversation and timed sends do not (a timed send cannot be set on it). The two known ways preview.10 listed are both closed.
- **A host seat does not come back by itself when aibd starts again**: after the computer or aibd restarts it waits for you. **But anything on the page that starts it again (restart, changing the model, clearing the conversation, lowering its permissions) does not ask your fingerprint again yet**: the seat goes on with its conversation and its test containers. AIB does not move a host seat to another account when one is full (it has no tools and cannot send a handoff; this is not a rule written for host seats). The next version will ask you again at every one of these. Close a host seat from the page when you are done with it.
- **A sandbox dev seat names AIB's key folder in its read denial** besides "nothing outside the seat's folder". One more named rule; it does not mean other programs of the same account cannot get the key.
- New page guides and their animation; the guide after a host is added is updated. Also: each seat's own account order, each brand's default model, and the fixes on main.

### What it still cannot stop
- Another AI tool of the same account on this computer (a terminal AI, for example) can read the partner key file and reach the test containers without AIB.
- Another AI tool driving your paired page and typing to the host seat cannot be told apart from you; while a host seat is open, do not let another AI drive this browser.
- The host seat can read the title of a conversation opened through a carried pairing; what host commands print is untrusted.
- What the host seat reads from the hosts is untrusted, and it can mail other seats and post in conversations. While a host seat is open, do not let other seats act on what it passes on; the safest is to keep no other seat open meanwhile.

### Not in this version yet
- **Removing a registered host or test container from the page, and taking a site container's partner key back.** In this version the fingerprint window opens, but the removal never completes and nothing is changed (the page does not send your approval back to AIB); the next version fixes it. To make that partner key stop working, remove the partner public key on your own test container, or throw the container away and rebuild it.
- Signed files (Apple / Windows): there is no signature yet, so `aibd update` cannot verify an upgrade by itself; paste the whole install block below again.
- Importing everything from the current `aib` and replacing it.

## 支援平台
| 平台 | 檔案 |
|---|---|
| macOS(Apple 晶片 M1 以上) | `aibd-0.2.0-preview.11-aarch64-apple-darwin`、`aib-drive-0.2.0-preview.11-aarch64-apple-darwin`、`aib-slice-0.2.0-preview.11-aarch64-apple-darwin` |
| Windows x64(在 GitHub 的 Windows 機器上實測；實體電腦驗收中) | `aibd-0.2.0-preview.11-x86_64-pc-windows-msvc.exe`、`aib-drive-0.2.0-preview.11-x86_64-pc-windows-msvc.exe`、`aib-slice-0.2.0-preview.11-x86_64-pc-windows-msvc.exe` |

## 更新前先讀：資料庫會換格式

**從 preview.9 以前換上這一版，第一次啟動會把資料庫換成新格式（遷移 0007）。更新後不能直接裝回 preview.9：舊版打不開新格式，要退回只能還原備份。**

**更新前請先把 aibd 關掉，再備份整個資料夾：**
- macOS：資料夾 `~/Library/Application Support/app.Ez2.AIB`。先在終端機貼 `launchctl bootout gui/$(id -u)/app.ez2.aibd` 關掉 aibd，再把整個資料夾複製一份。
- Windows：資料夾 `%LOCALAPPDATA%\Ez2\AIB\data`（舊版裝過、已有 `%APPDATA%\Ez2\AIB\data` 的就是那一個）。先在工作管理員結束 `aibd.exe`，再把整個資料夾複製一份。
- 一定要包含的檔：`aibd.sqlite`、`messages.sqlite`、`workspace.sqlite`，以及各自旁邊的 `-wal`、`-shm`（有的話）。整個資料夾一起拷最簡單；只拷 `.sqlite` 不拷 `-wal` 會少掉最近的資料。

要退回 preview.9：關掉 aibd → 把備份的資料夾整個放回原位 → 再裝回 preview.9。

## 安裝
已裝 preview.1 到 preview.9 的(preview.10 沒有公開發出)，照下面整段重貼一次就會換成新版。**換版後請把正在跑的 aibd 關掉再開**。

**macOS(終端機,整段貼上)**
```sh
V=0.2.0-preview.11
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
set V=0.2.0-preview.11
set B=https://github.com/ez2app/ez2-aib/releases/download/aibd-v%V%
set F=aibd-%V%-x86_64-pc-windows-msvc.exe
set D=%LOCALAPPDATA%\aibd
if not exist "%D%" mkdir "%D%"
curl.exe -fL -o "%D%\aibd.exe" "%B%/%F%" && curl.exe -fL -o "%D%\SHA256SUMS" "%B%/SHA256SUMS"
set GOT=none
for /f "delims=" %h in ('certutil -hashfile "%D%\aibd.exe" SHA256 ^| findstr /v ":"') do @set GOT=%h
findstr /b /i /c:"%GOT%  %F%" "%D%\SHA256SUMS" >nul || (del "%D%\aibd.exe" & echo checksum mismatch, download deleted)
if exist "%D%\aibd.exe" "%D%\aibd.exe" --version && "%D%\aibd.exe" selfcheck
```
檢查碼不一致時會停下並刪掉下載的檔案，不會執行。

**自動推進兩支程式(macOS,終端機,整段貼上;先照上面裝好 aibd)**
```sh
V=0.2.0-preview.11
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
