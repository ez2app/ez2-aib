# aibd 0.2.0-preview.21(預覽版)

**這一版做了什麼**
- **5 家 AI 品牌完整支援工作席與登入管理**：Claude、Codex、Antigravity（Google）、GitHub Copilot、Grok 皆支援在 AIB 2.0 內開席、選用最新模型、從左下「AI 登入」卡片直接選瀏覽器重綁與查看帳號資訊。
- **5 家品牌 N 帳號接力（最多 8 組帳號）**：全部 5 個品牌都支援加入多組 OAuth 帳號、拖曳排序與逐席順序；Claude 與 Codex 另支援 API Key 帳號接力。
- **API Key 備援、美元額度上限與 OAuth 恢復自動切回**：
  - 每組 API Key 可設美元額度上限，卡片與主卡即時顯示 10 格彩色進度條，達上限自動停用並切回下一組。
  - 背景每 5 分鐘與開席前自動巡檢，OAuth 恢復時間一到立即自動從 API Key 切回 OAuth，不浪費付費額度。
  - 偵測到 API Key 餘額不足或無效（401 / 402 / `credit balance is too low`）亦會自動輪替到下一組可用帳號。
- **對話內四語上限／接力卡 + 一鍵切換續跑**：撞上限時於對話串顯示對應語系紅卡（帳號、方案、到期日、用量格）與金色接力卡，提供 **「⚡ 立即切換並重送剛才這句」**，換帳號夾時自動安全切換 session 並帶入前段對話脈絡。
- **體驗與穩定性升級**：
  - 主卡狀態與「目前使用中帳號」100% 同步；統一顯示「到期：」與滑過查看購買歷程提示；Antigravity 副帳號自動探測 5 小時／每週額度。
  - 帳號無法使用的模型自動灰階標示；macOS 鑰匙圈授權逾時 2 秒內回報，不再靜默卡死。

## English Summary
- **All 5 AI brands (Claude, Codex, Antigravity, Copilot, Grok)** now support work seats, browser-selectable re-login, account/plan/expiry display, and N-account relay (up to 8 accounts per brand).
- **API Key fallback with USD budget cap & automatic OAuth reclaim**: per-API-key USD cap with 10-segment color bar, automatic switch-back to OAuth once reset time passes, and automatic relay on billing/auth errors (401/402).
- **Localized in-chat limit & relay cards** (zh-TW / en / ja / ko) with one-click switch & resend, automatic context handoff when switching account folders, Keychain lock timeout guard, unavailable-model graying, and secondary Antigravity account quota probing.

## 支援平台
| 平台 | 檔案 |
|---|---|
| macOS(Apple 晶片 M1 以上) | `aibd-0.2.0-preview.21-aarch64-apple-darwin`、`aib-capture-0.2.0-preview.21-aarch64-apple-darwin`、`aib-drive-0.2.0-preview.21-aarch64-apple-darwin`、`aib-slice-0.2.0-preview.21-aarch64-apple-darwin` |
| Windows x64 | `aibd-0.2.0-preview.21-x86_64-pc-windows-msvc.exe`、`aib-drive-0.2.0-preview.21-x86_64-pc-windows-msvc.exe`、`aib-slice-0.2.0-preview.21-x86_64-pc-windows-msvc.exe`;另附 `aibd-starter-0.2.0-preview.21-x86_64-pc-windows-msvc.exe` 只供比對(它已內含在 aibd 裡，由 `aibd setup` 放好，不用另外下載) |

## 更新前先知道
- **已裝 preview.14 到 preview.20 之間任一版，要換到這一版**：資料庫格式與帳號簿（`book.json`）皆向下相容；關掉 `aibd` → 裝新版 → 再開即可。
- 關掉 `aibd` 時，正在跑的 AI 席位會一起停掉（資料留著）。
- **Mac 升級後若要使用 📸 截圖**：若非正式簽章版本，需在「系統設定 → 隱私權與安全性 → 螢幕與系統錄音」重新勾選 `aib-capture`。

## 安裝
已裝 preview 版的，照下面整段重貼一次就會換成新版。**換版後請把正在跑的 `aibd` 關掉再開。**

**macOS(終端機，整段貼上;`aibd` 與 `aib-capture` 要放在同一個資料夾)**
```sh
V=0.2.0-preview.21
B=https://github.com/ez2app/ez2-aib/releases/download/aibd-v$V
F=aibd-$V-aarch64-apple-darwin
C=aib-capture-$V-aarch64-apple-darwin
curl -fLO "$B/$F" && curl -fLO "$B/$C" && curl -fLO "$B/SHA256SUMS" \
  && grep " $F\$" SHA256SUMS | shasum -a 256 -c - \
  && grep " $C\$" SHA256SUMS | shasum -a 256 -c - \
  && chmod +x "$F" && chmod 555 "$C" && mkdir -p ~/.local/bin \
  && mv "$C" ~/.local/bin/aib-capture && mv "$F" ~/.local/bin/aibd \
  && ~/.local/bin/aibd --version && ~/.local/bin/aibd selfcheck
```

**Windows(命令提示字元 cmd,整段貼上;Windows 10 1803 以上內建 curl.exe 與 certutil)**
```bat
set V=0.2.0-preview.21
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
