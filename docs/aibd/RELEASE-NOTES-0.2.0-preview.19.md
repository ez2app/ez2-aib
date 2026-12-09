# aibd 0.2.0-preview.19（預覽版）

> AIB 2.0 Rust 核心的第十九個預覽版。這一版的重點：管理網站席可以用 SSH 開發外掛或佈景、推上**測試站**、看到錯誤再推或撤回；貼上的圖直接進對話，貼上的長文字變成附件交給那一席；Mac 上按 📸 先跳出系統的十字選取框；AIB 的背景程式更省 CPU；左上角多了更新燈；捲動、浮動通知與換版被拒的原因都更清楚。Python 版 aib（1.x）已停止開發，不再修；這個 Rust 預覽版是它的接替者，但還沒有涵蓋 1.x 的全部功能。安裝這一版不會移除或更動現有的 1.x。

> **管理主機與管理網站仍是預覽功能：請只交給可以丟掉的測試站與測試容器，不要交正式站。** 推送只會推到標成測試站的網站，正式站一律被主機拒絕。

## 這一版改了什麼
- **管理網站席：開發外掛 / 佈景 → 推上測試站 → 看錯誤 → 再推或撤回**：席位用 SSH 在測試站上開發，改好的外掛或佈景打包推上站；推送後主機自己檢查網站，壞了就自動放回舊檔，席位看得到檢查結果與錯誤。只能撤回該站最後一筆推送。防線都在主機上：只收標成測試站的網站、每小時最多 20 次、包裡的連結與 `.htaccess`、`.user.ini`、`php.ini`、`wp-config.php`、`*.phar` 一律拒收。推送後會重新載入網站的 PHP，第一頁就是新版的程式。
- **貼上的圖直接進對話**：在輸入框貼上或拖進一張圖，輸入框上方出現 64×64 的縮圖，不再先跳出標註大窗；送出時圖片複製進那一席自己的資料夾（`附圖/`），那一席收到的是圖的路徑。一則最多 4 張，每張最大 12 MB，只收 PNG、JPEG、GIF、WebP。共同對話裡點名的席也收得到。
- **貼上的長文字變成附件**：貼上一大段文字（最多 2 MiB）時，頁面把它收成一個附件，送出時複製進那一席資料夾的 `附件/`；那一席只看到字數、檢查碼與路徑，原文不會被打進對話框，也不寫進記錄。長文字附件只交給一席，不進共同對話。
- **Mac：按 📸 先跳出系統的十字選取框**：跟 ⌘⇧4 一樣拖框選一塊螢幕（按空白鍵改選視窗、按 Esc 取消），選好的那一塊直接變成輸入框上方的縮圖（跟貼上的圖同一條路），要標註就點縮圖上的 ✎。AIB 不會自己去要「螢幕錄製」權限：沒開時頁面會告訴你到「系統設定 → 隱私權與安全性 → 螢幕錄製」自己打開。同一時間只會有一個選取框，一分鐘最多 6 次，2 分鐘沒選就自動關掉。Windows 仍用瀏覽器的分享畫面視窗。
- **背景程式更省 CPU**：席位清單與聯絡人的未讀數，改成一次算完所有人，訊息庫沒有變動就不重讀；以前每次重整都把整個訊息庫逐人重掃一遍。
- **左上角的更新燈**：有新的正式版時亮綠燈（標 ✓），在預覽頻道且只有新的預覽版時亮黃燈（標「預覽」），停在上面會列出正式版與預覽版各自的新版號。沒有新版不亮。燈的顏色由 aibd 決定，頁面照畫。
- **捲動不再亂跳**：讀到一半時新訊息進來，畫面留在原處；滑鼠滾輪一格會平順滑動，觸控板維持系統原本的手感（慢慢滑不會被接管）；系統開了「減少動態效果」時，一律用系統原本的捲動。
- **浮動通知**：要你處理的事（等你決定、要你按的卡）放在輸入框正上方、置中，每張標出是哪一席；最多先顯示 3 張，其餘收成疊下面的「還有 N 則」，點開看全部。畫面不夠高時先縮對話區、再收卡，輸入框一定看得到。一般通知在右下角，倒數時畫面不會跳。
- **太大的工具結果不再攤開**：工具回傳的結果太大、被截斷時，席窗收成一行灰字「一則工具結果太大（約 N KB），已截斷，不顯示」，點開最多看前 2 KB；那支工具標成「結果太大」，不會一直顯示「執行中」。
- **人設提案排在「等你決定」最上面**：席位提出的人設修改，在等你決定的清單裡排第一。
- **換版被拒時顯示原因**：按了指紋之後 AIB 拒絕重新啟動某一席時，卡片上直接寫出原因（以前只顯示一個代碼）。
- 沒有資料庫格式升級：preview.18 的資料直接開。

## 仍然擋不了的（請照實知道）
- 同一台電腦、同一個帳號下別的 AI 工具讀得到這台的夥伴鑰匙檔，可以不經 AIB 直接連進測試容器，也可以繞過 AIB 直接對主機下推送指令；推送的限制（只推測試站、頻率、拒收的檔案）都在主機上，所以照樣有效。
- 別的 AI 工具若去操作你已經配對的頁面，AIB 分不出那不是你；開管主機席或管理網站席時，請不要同時讓別的 AI 操作這個瀏覽器。這也包括「結束 AIB」與 📸：已配對的頁面按得到它們（📸 仍要你本人在螢幕上拖框才會有圖）。
- 交給席位的圖與長文字附件放在那一席自己的資料夾裡，同一個帳號下的程式都讀得到；按 📸 截下的圖就算沒有送出，也存在 AIB 自己的資料夾裡，同樣讀得到。
- 管理網站席與管主機席在 Windows 與 Linux 上的網路規則只是提示、擋不住。
- 版本提醒與更新燈讀的是 GitHub 上公開的版本清單；GitHub 連不上時只會寫「查不到」、燈不亮，不會影響其他功能。

## 這一版還沒有
- **檔案簽章（Apple / Windows）**：`aibd.exe` 與 `aib-start.exe` 都還沒有簽章；`aibd update` 還不能直接自動驗證升級，請照下面「安裝」整段重貼。
- 推上正式站：只能推測試站。
- 自有網域上線：開關關著。
- 主機卡的清快取、操作紀錄、網站掛掉 / SSL 快到期的背景通知。
- 管主機席與管理網站席只用 Claude（Codex 還沒有）。
- Windows 的十字選取框截圖（Windows 用瀏覽器的分享畫面）。
- 從現在的 `aib` 匯入全部資料並取代。

## 這一版的驗證（照實）
- 實測數字與收據見 GitHub 上這一版的 release 頁（倉裡這份不放實測數字）。
- 頁面的版面改動（浮動通知的位置與收合、更新燈、太大的工具結果）在瀏覽器用模擬資料量過。
- Mac 的十字選取框：拖框、Esc、空白鍵選視窗、沒開權限四種，要有人在螢幕前按；發版前實按，結果記在 release 頁。
- Windows：圖片與長文字交給席位時擋連結 / junction 掉包的測試在 Windows 實機上跑過（見 release 頁）；其餘 Windows 部分只在雲端 Windows CI 跑過整套編譯與測試。

## In English

The Python `aib` (1.x) is no longer developed or fixed; this Rust preview is its successor, but it does not yet cover everything 1.x does. Installing this version does not remove or change an existing 1.x.

**Host and site management are still previews: give them only test sites and test containers you can throw away, never a live site.** A push only reaches a site marked as a test site; the host refuses every live site.

### What is new
- **Site seats: build a plugin or theme over SSH → push it to a test site → see the errors → push again or undo**: the host checks the site after each push and puts the old files back by itself if it broke; the seat sees the check and the errors. Only the site's last push can be undone. The limits live on the host: test sites only, at most 20 pushes an hour, and links, `.htaccess`, `.user.ini`, `php.ini`, `wp-config.php` and `*.phar` in a package are refused. PHP is reloaded after a push, so the first page runs the new code.
- **A pasted picture goes straight into the conversation**: paste or drop a picture into the input box and a 64×64 thumbnail appears above it, without the large annotation window first; on send the picture is copied into that seat's own folder (`附圖/`) and the seat gets its path. Up to 4 pictures, 12 MB each, PNG / JPEG / GIF / WebP. A seat called in the shared conversation gets them too.
- **A pasted long text becomes an attachment**: a long paste (up to 2 MiB) is kept as an attachment and, on send, copied into the seat's folder (`附件/`); the seat sees its length, checksum and path, never its words in the input or the logs. A long text goes to one seat, not to the shared conversation.
- **Mac: 📸 starts the system crosshair first**: drag over part of the screen as with ⌘⇧4 (Space picks a window, Esc cancels); the picked part goes straight in as a thumbnail above the input, as a paste does, and ✎ on it opens the annotation. AIB never asks for the Screen Recording permission itself; without it the page tells you where to turn it on. One crosshair at a time, at most 6 a minute, closed after 2 minutes without a pick. Windows keeps the browser's screen-share picker.
- **Less CPU in the background program**: unread counts for the seat list and contacts are worked out for everyone in one pass, and the message library is read again only when it changed (before, every refresh rescanned it once per contact).
- **An update light at the top left**: green (✓) for a newer release; yellow (「預覽」) on the preview channel when only a newer preview exists; hovering lists the newer release and preview. No light when nothing is newer. aibd picks the colour; the page draws it.
- **Scrolling stays put**: new messages no longer move what you are reading; a mouse-wheel notch glides; a trackpad keeps the system's own feel (slow scrolling is never taken over); with Reduce Motion on, the system's own scrolling is used.
- **Floating notices**: what needs you (a decision, a card to press) sits right above the input box, centred, each card naming its seat; the first 3 show and the rest fold into "N more" under the stack, which opens them all. When the window is short the conversation shrinks first, then cards fold; the input box always stays in view. Other notices stay at the bottom right, and a countdown no longer makes the page jump.
- **An oversized tool result stays folded**: a tool result cut off for being too large shows as one grey line ("a tool result too large (about N KB), cut off, not shown"); opening it shows at most the first 2 KB, and the tool is marked "result too large" instead of "running".
- **Persona proposals first**: a seat's proposed persona change sits at the top of what waits for your decision.
- **A refused restart says why**: when AIB refuses to restart a seat after your fingerprint, the card shows the reason (it used to show only a code).
- No database migration: preview.18 data opens as is.

### Not yet in this version
- No file signing (Apple / Windows); no push to live sites; custom domains off; host card cache purge / audit log / background alerts; host and web seats use Claude only; no crosshair capture on Windows; no full import from `aib`.

### Before you update
- **From preview.14 to preview.18**: no database format change; stop `aibd`, install, start again. On Windows, quit AIB first (「結束 AIB」 on the page of your current version if it has one, or close the black window), then run the Install block.
- **From preview.13 or earlier**: the first start applies migration 0008 (`0008_seat_site`); afterwards preview.13 and earlier cannot open the data (`UnknownMigration`). **Stop `aibd` and back up the whole data folder first**:
  - macOS: `~/Library/Application Support/app.Ez2.AIB` (contains `aibd.sqlite`)
  - Windows: `%LOCALAPPDATA%\Ez2\AIB\data` (or `%APPDATA%\Ez2\AIB\data` if an older install already uses it — check both and back up whichever exists; if `AIBD_DATA_DIR` is set, back up that path)
- Stopping `aibd` closes running AI seats (the data stays).
- To roll back: stop `aibd`, restore the backed-up folder in full, then reinstall the older version.
- How to verify: run `aibd --version` and `aibd selfcheck`.

## 支援平台
| 平台 | 檔案 |
|---|---|
| macOS(Apple 晶片 M1 以上) | `aibd-0.2.0-preview.19-aarch64-apple-darwin`、`aib-drive-0.2.0-preview.19-aarch64-apple-darwin`、`aib-slice-0.2.0-preview.19-aarch64-apple-darwin` |
| Windows x64（雲端 Windows CI 在內建 Administrator 帳號下跑過整套編譯與測試） | `aibd-0.2.0-preview.19-x86_64-pc-windows-msvc.exe`、`aib-drive-0.2.0-preview.19-x86_64-pc-windows-msvc.exe`、`aib-slice-0.2.0-preview.19-x86_64-pc-windows-msvc.exe`；另附 `aibd-starter-0.2.0-preview.19-x86_64-pc-windows-msvc.exe` 只供比對（它已內含在 aibd 裡、由 `aibd setup` 放好，不用另外下載） |

## 更新前先知道
- **從 preview.14 到 preview.18 換**：資料庫格式不變；關掉 aibd → 裝新版 → 再開。Windows 請先結束 AIB（舊版頁面若有「結束 AIB」就按它，否則關掉那個黑色視窗）再貼下面的安裝段。
- **從 preview.13 或更早換**：第一次啟動會套用格式升級 0008（`0008_seat_site`），之後 preview.13 及更早版本都開不起來；**換版前請先關掉 aibd，把整個資料夾備份起來**：
  - macOS：`~/Library/Application Support/app.Ez2.AIB`（內有 `aibd.sqlite`）
  - Windows：`%LOCALAPPDATA%\Ez2\AIB\data`（若舊裝已有 `%APPDATA%\Ez2\AIB\data` 則為該資料夾——兩個都看、有哪個備哪個；若有設 `AIBD_DATA_DIR` 則以該路徑為準）
- 關掉 `aibd` 時正在跑的 AI 席會一起停掉（資料留著）。
- 要退回舊版：關掉 aibd → 把備份的資料夾整個放回原位 → 再裝回舊版。
- Mac 要用 📸 十字選取框：第一次按時若頁面說要權限，請自己到「系統設定 → 隱私權與安全性 → 螢幕錄製」打開 AIB，再按一次。

## 安裝
已裝 preview.1 到 preview.18 的（preview.10 沒有公開發出），照下面整段重貼一次就會換成新版。**換版後請把正在跑的 aibd 關掉再開**。

**macOS（終端機，整段貼上）**
```sh
V=0.2.0-preview.19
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
set V=0.2.0-preview.19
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
V=0.2.0-preview.19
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
