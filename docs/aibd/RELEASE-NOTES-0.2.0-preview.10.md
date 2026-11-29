# aibd 0.2.0-preview.10（預覽版）

> AIB 2.0 Rust 核心的第十個預覽版。這一版加上 **管理主機（預覽功能）**：登記自己的伺服器與網站的測試容器，開一位只能在指派的測試容器上跑指令的 **管主機席**。它仍與 Python `aib` 並存、不取代現有環境。

> **管理主機是預覽功能：請只交給它可以丟掉的測試容器，不要交正式站。**

## 這一版改了什麼
- **管理主機與管主機席（預覽）**：**這是預覽功能，只用可以丟掉的測試容器，不要交正式的網站。**
  - 頁面可以手動登記伺服器（只檢查連線），也可以登記網站的測試容器。
  - 管主機席只在這台 AIB 的內建頁開，**每次開都要本人指紋**；只用 Claude，這一版 Windows 還不能開。
  - 管主機席沒有任何內建工具（不讀寫檔、不自己連網），只能用 `host_list` / `host_exec` 在指派給它的測試容器上跑指令；每條指令都留紀錄。
  - 經主機跳板連到測試容器時，資料夾路徑有空白（例如 macOS 的「Application Support」）也連得上。
- **每席自己的帳號順序**、**每個品牌的預設型號**，以及其他跟著 main 一起的修正。
- 自動推進（`aib-drive`、`aib-slice`）跟著 main 更新；出廠開關仍全關。

## 這一版還沒有（下一版改）
- **只聽本人的話**：這一版有兩條已知的路能把別人的字送到席上，它們讀得到、也可能照做：
  - 別的席寄信給管主機席。
  - 換版後還沒重新配對的頁、以及使用者資料夾裡的頁，可以經共同對話對沙盒開發席與管主機席送字（只有完全權限席擋下）。
  所以請只交測試容器給管主機席。下一版改成只收本人的字。
- **從頁面收回網站測試容器上的夥伴鑰匙**：這一版按「收回」會在指紋視窗前就失敗，鑰匙留在容器上；要收回請刪掉那個站。下一版補上。
- 檔案簽章（Apple / Windows）：還沒有簽章，`aibd update` 還不能直接自動驗證升級；請照下面「安裝」整段重貼。
- 從現在的 `aib` 匯入全部資料並取代。

## In English

### Before you update
- **The database changes format** (migration 0007) on the first start. **preview.9 cannot be put straight back afterwards**: it cannot open the new format; going back means restoring a backup.
- **Stop aibd, then back up the whole data folder**: macOS `~/Library/Application Support/app.Ez2.AIB` (stop with `launchctl bootout gui/$(id -u)/app.ez2.aibd`); Windows `%LOCALAPPDATA%\Ez2\AIB\data` (or `%APPDATA%\Ez2\AIB\data` if an older install made that one; end `aibd.exe` in Task Manager). Include `aibd.sqlite`, `messages.sqlite`, `workspace.sqlite` and each one's `-wal` / `-shm` files; copying the whole folder is simplest.
- To go back: stop aibd, put the backed-up folder back, install preview.9 again.

### What is new
- **Managed hosts and the host seat (preview).** **This is a preview: use only test containers you can throw away, never a live site.** Register your own server by hand and the test containers of a site. A host seat opens only from this machine's built-in page, with your fingerprint every time; Claude only, not on Windows yet. It has no built-in tool (no file reads or writes, no network of its own) and runs commands only on the test containers given to it, through `host_list` / `host_exec`; every command is logged.
- Also: each seat's own account order, each brand's default model, and the fixes on main.

### Known limitations (the next version changes them)
- The host seat reads mail other seats send it, and may act on it.
- A page not paired again after a version swap, and a page in the user's folder, can send words through a shared conversation to sandbox dev seats and the host seat (only full-permission seats refuse them).
- The page cannot yet take the partner key back from a site's test container: 「收回」 fails before the fingerprint window and the key stays; remove the site instead.

## 支援平台
| 平台 | 檔案 |
|---|---|
| macOS(Apple 晶片 M1 以上) | `aibd-0.2.0-preview.10-aarch64-apple-darwin`、`aib-drive-0.2.0-preview.10-aarch64-apple-darwin`、`aib-slice-0.2.0-preview.10-aarch64-apple-darwin` |
| Windows x64(在 GitHub 的 Windows 機器上實測；實體電腦驗收中) | `aibd-0.2.0-preview.10-x86_64-pc-windows-msvc.exe`、`aib-drive-0.2.0-preview.10-x86_64-pc-windows-msvc.exe`、`aib-slice-0.2.0-preview.10-x86_64-pc-windows-msvc.exe` |

## 更新前先讀：資料庫會換格式

**這一版第一次啟動會把資料庫換成新格式（遷移 0007）。更新後不能直接裝回 preview.9：舊版打不開新格式，要退回只能還原備份。**

**更新前請先把 aibd 關掉，再備份整個資料夾：**
- macOS：資料夾 `~/Library/Application Support/app.Ez2.AIB`。先在終端機貼 `launchctl bootout gui/$(id -u)/app.ez2.aibd` 關掉 aibd，再把整個資料夾複製一份。
- Windows：資料夾 `%LOCALAPPDATA%\Ez2\AIB\data`（舊版裝過、已有 `%APPDATA%\Ez2\AIB\data` 的就是那一個）。先在工作管理員結束 `aibd.exe`，再把整個資料夾複製一份。
- 一定要包含的檔：`aibd.sqlite`、`messages.sqlite`、`workspace.sqlite`，以及各自旁邊的 `-wal`、`-shm`（有的話）。整個資料夾一起拷最簡單；只拷 `.sqlite` 不拷 `-wal` 會少掉最近的資料。

要退回 preview.9：關掉 aibd → 把備份的資料夾整個放回原位 → 再裝回 preview.9。

## 安裝
已裝 preview.1 到 preview.9 的，照下面整段重貼一次就會換成新版。**換版後請把正在跑的 aibd 關掉再開**。

**macOS(終端機,整段貼上)**
```sh
V=0.2.0-preview.10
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
set V=0.2.0-preview.10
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
V=0.2.0-preview.10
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
