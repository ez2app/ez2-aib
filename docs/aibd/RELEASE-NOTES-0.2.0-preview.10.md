# aibd 0.2.0-preview.10（預覽版）

> AIB 2.0 Rust 核心的第十個預覽版。這一版加上 **管理主機**：登記自己的伺服器與網站的測試容器，開一位只能在指派的測試容器上跑指令的 **管主機席**。它仍與 Python `aib` 並存、不取代現有環境。

## 這一版改了什麼
- **管理主機與管主機席**：
  - 頁面可以手動登記伺服器（只檢查連線），也可以登記網站的測試容器。
  - 管主機席只在這台 AIB 的內建頁開，**每次開都要本人指紋**；只用 Claude，這一版 Windows 還不能開。
  - 管主機席沒有任何內建工具（不讀寫檔、不自己連網），只能用 `host_list` / `host_exec` 在指派給它的測試容器上跑指令；每條指令都留紀錄。
  - 經主機跳板連到測試容器時，資料夾路徑有空白（例如 macOS 的「Application Support」）也連得上。
- **每席自己的帳號順序**、**每個品牌的預設型號**，以及其他跟著 main 一起的修正。
- 自動推進（`aib-drive`、`aib-slice`）跟著 main 更新；出廠開關仍全關。

## 這一版還沒有
- **從頁面收回網站測試容器上的夥伴鑰匙**：這一版按「收回」會在指紋視窗前就失敗，鑰匙留在容器上；要收回請刪掉那個站。下一版補上。
- **管主機席只聽本人的話**：這一版別的席寄給管主機席的字，它讀得到、也可能照做；請只把測試容器交給它。下一版改成只收本人的字。
- 檔案簽章（Apple / Windows）：還沒有簽章，`aibd update` 還不能直接自動驗證升級；請照下面「安裝」整段重貼。
- 從現在的 `aib` 匯入全部資料並取代。

## 支援平台
| 平台 | 檔案 |
|---|---|
| macOS(Apple 晶片 M1 以上) | `aibd-0.2.0-preview.10-aarch64-apple-darwin`、`aib-drive-0.2.0-preview.10-aarch64-apple-darwin`、`aib-slice-0.2.0-preview.10-aarch64-apple-darwin` |
| Windows x64(在 GitHub 的 Windows 機器上實測；實體電腦驗收中) | `aibd-0.2.0-preview.10-x86_64-pc-windows-msvc.exe`、`aib-drive-0.2.0-preview.10-x86_64-pc-windows-msvc.exe`、`aib-slice-0.2.0-preview.10-x86_64-pc-windows-msvc.exe` |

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
- **Windows 請照本頁的 cmd 區塊下載執行**：安裝說明（INSTALL）裡 Windows 舊段為 PowerShell，本預覽版頁提供 `aibd-0.2.0-preview.10-x86_64-pc-windows-msvc.exe`。
- **換版後要重開 aibd**：新的 `aibd ctl` 要搭新的 aibd。舊版 aibd 還在跑時，請關掉再開。
