# aibd 0.2.0-preview.20(預覽版)

> AIB 2.0 Rust 核心的預覽版 preview.20。**2.0 正式版要等這一版確認穩定之後才發。** 已裝預覽版的人，左上角的更新燈會亮黃燈(標「預覽」)告訴你有這一版。
> Python 版 aib(1.x)已經停止開發，不再修正;AIB 2.0 是它的接替者，但還沒有涵蓋 1.x 的全部功能。安裝這一版不會移除、也不會更動你電腦上現有的 1.x。

> **管理主機、管理網站仍是預覽功能：請只交給可以丟掉的測試站與測試容器，不要交正式站。** 推送只會送到標成測試站的網站，正式站一律被主機拒絕。

## 這一版(跟 preview.19 比)多了什麼
- **📸 截圖的權限只給一支小程式 `aib-capture`(Mac)**:
  - 以前「螢幕錄製」權限是給 AIB 主程式(清單裡叫 `aibd`),每一個 AI 席位都借得到、看得到你的螢幕;
  - 現在權限只給 `aib-capture` 這支專門截圖的小程式，AI 席位借不到。
  - 第一次使用：滑鼠停在 📸 上，按浮出選單的第一顆「打開螢幕錄製設定」(Mac 才有;AIB 知道還沒允許時，它會變橘色、前面加 ⚠) → 系統跳出詢問 → 在「系統設定 → 隱私權與安全性 → 螢幕與系統錄音」(有些 Mac 叫「螢幕錄製」)的清單裡把 `aib-capture` 打勾 → 再按一次 📸。不用按「+」,也不用自己找檔案。
  - 清單裡如果還勾著 `aibd`,📸 會先請你把那一筆拿掉(選起來按「−」),拿掉之後才會截圖。
  - 勾了還是不行時，請照本頁下面的「安裝」段重新安裝 AIB;只重新開 AIB 不會讓權限回來。
- **輸入框下面的按鈕併成一行**:📸 截圖、待決、訊息、指令。
  - 滑鼠停在 📸 上會浮出更多工具(錄影、取色、附件);錄影還沒做好，標「即將開放」。
  - 收藏收進「指令」裡;「等你決定」改叫「待決」,「待審訊息」改叫「訊息」。
  - 快捷鍵:截圖 ⌃⇧S、錄影 ⌃⇧V、取色 ⌃⇧C(Windows 是 Ctrl+Shift+同一個字母)。在浮出的工具列上可以改成自己要的組合，也可以還原預設;這一版改過的組合只記在這一頁，重新整理頁面就回到預設。快捷鍵只在 AIB 頁面在最前面時有效;Windows 上游標在輸入框裡時,Ctrl+Shift+V 仍然是「貼上純文字」。
- **看得到這一版是什麼時候裝的**:滑鼠停在左上角「AIB」上，版本號下面多一行小灰字「安裝於 年-月-日 時:分」。
- **AI 登入卡**:
  - Codex 按「重綁」不會再整頁出錯;重綁只送你按的那一家，事件卡跳出的視窗裡按「重綁」也會送出;
  - Codex 的登入碼排成一行;
  - 「⟳ 同步上限」寫出數字是幾點量到的，太舊會標橘色;
  - Claude 的新登入網址 claude.ai 不再被擋。
- **指紋**:重新登入、關掉技能、效能調整、開發席位(帶程式庫的席位)的重開 / 換模型 / 清對話、重開管理主機的席位，仍然要按指紋，但不再算進「每 10 分鐘 3 次、每小時 6 次」的次數;這幾種合起來另有上限：每 10 分鐘 6 次、每小時 12 次。
- **席位圓圈**不再一直彈動;展開時也不會蓋住右邊的圓圈。
- **截圖時**只在 📸 鈕上寫「選取中…」,截出來的圖不會帶到提示字。
- **打 / 列出 skill**:在席位視窗或共同對話的輸入框，開頭打「/」會列出那一席用得到的 skill,選了放進輸入框(不會自動送出)。只有你本人送出、以「/」開頭的字才會讓席位(Claude 的席)執行那個 skill;別的席位、AIB 的提醒與派工、用戶資料夾頁傳來的「/」一律當一般字，不會執行。
- **「安全」席與管主機席**:調整啟動設定，以及文字送給 AI 的方式。更新後請把開著的「安全」席與管主機席關掉、重新開啟。更新後管主機席會停著，這是正常的;請你本人按「再啟動」。
- **修好 Grok、Copilot、Antigravity 席「再啟動」或 AIB 重開後不回話的問題**。這三家再啟動後是新的對話，不記得之前說過的話。
- 沒有資料庫格式升級:preview.19 的資料直接開。

## AIB 2.0 有什麼(第一次用的人看這裡)
- **在一個網頁裡同時開好幾個 AI 席位**(Claude、Codex 等),各自有自己的資料夾與對話，可以互相傳訊、在共同對話裡點名。
- **要你決定的事集中在「待決」**:席位要你按的卡片浮在輸入框正上方，標明是哪一席。重要動作(重新登入、刪除、換版)要按你的指紋。
- **貼圖、貼長文字、截圖都直接交給席位**:圖會變成縮圖附在訊息上;長文字變成附件，原文不打進對話框。
- **左上角的更新燈**:有新的正式版亮綠燈(標 ✓);裝的是預覽版、而且只有新的預覽版時亮黃燈(標「預覽」);停在上面會列出新的版號。沒有新版不亮。
- **管理主機 / 管理網站(預覽)**:在測試站上用 SSH 開發外掛或佈景、推上測試站、看錯誤、再推或撤回。

## 仍然擋不了的(請照實知道)
- **這一版還不會核對清單裡的 `aib-capture` 是不是 AIB 自己裝的那一支**(之後的簽章改版會補上)。所以只在頁面請你打勾、系統跳出詢問之後才打勾;不要自己用「+」往清單裡加任何程式。同一個帳號下的其他程式，有機會在你第一次打勾之前把 `aib-capture` 換掉:如果你沒有按 📸、也沒有按「打開螢幕錄製設定」,系統卻跳出詢問，先不要勾，照「安裝」段重裝一次再按 📸。
- `aib-capture` 每一版都會重新簽，所以**每次換版都要再勾一次**,一直到之後的簽章改版上線。
- 同一台電腦、同一個帳號下的其他程式，讀得到交給席位的圖與附件(放在那一席的資料夾),也讀得到 📸 截下、還沒送出的圖。
- 別的 AI 工具如果去操作你已經配對的頁面，AIB 分不出那不是你;開管理主機或管理網站的席位時，請不要同時讓別的 AI 操作這個瀏覽器。
- 管理網站與管理主機的席位，在 Windows 與 Linux 上的網路規則只是提示、擋不住。
- 更新燈讀的是 GitHub 上公開的版本清單;GitHub 連不上時燈不亮，其他功能不受影響。
- 這台 AIB 的網頁換成用戶資料夾的頁時，你在任何一席打的「/名字」也不會執行，會當一般字送出(下一版會在 skill 清單上寫明原因)。

## 這一版還沒有
- **檔案簽章**(Apple / Windows):程式都還沒有正式簽章;`aibd update` 還不能自己驗證並自動升級，請照下面「安裝」整段重貼。
- 錄影(按鈕在，標「即將開放」)。
- 推上正式站(只能推測試站);自有網域上線(開關關著)。
- 管理主機與管理網站的席位只用 Claude(Codex 還沒有)。
- Windows 的十字選取框截圖(Windows 用瀏覽器的分享畫面)。
- 從現在的 `aib`(1.x)匯入全部資料並取代。

## 這一版的驗證(照實)
- 實測數字與收據放在 GitHub 這一版的 release 頁(倉裡這份不放數字)。
- Mac 的截圖權限換手(拿掉 `aibd`、勾 `aib-capture`、截圖、Esc 取消)要有人在螢幕前按;發版前實按，結果記在 release 頁。
- Windows:發版前會在雲端 Windows CI 與一台 Windows 實機上跑整套編譯與測試，跑完把紀錄補在 release 頁;頁面在 Windows 的實際畫面也以 release 頁的紀錄為準。

## In English

Preview 20 of the AIB 2.0 Rust core. **AIB 2.0 itself is released once this preview has proved stable.** If you run a preview, the update light at the top left turns yellow (「預覽」) for this version.
The Python `aib` (1.x) is no longer developed or fixed; AIB 2.0 is its successor but does not yet cover everything 1.x does. Installing this version does not remove or change an existing 1.x.

**Host and site management are still previews: give them only test sites and test containers you can throw away, never a live site.**

### New since preview.19
- **Mac: the Screen Recording permission goes to one small program, `aib-capture`**, not to AIB's main program (`aibd`), so AI seats can no longer borrow it. First time: hover over 📸 and press the first item of the menu, 「打開螢幕錄製設定」 (Mac only; orange with ⚠ once AIB knows the permission is missing), let the system ask, tick `aib-capture`, press 📸 again (no "+", no file to find). If `aibd` is still ticked in that list, 📸 asks you to remove it first. If it is ticked and still refused, reinstall AIB with the Install section below; restarting AIB does not bring the permission back.
- **The buttons under the input box are one row**: 📸, 待決 (decisions), 訊息 (messages), 指令 (commands). Hovering 📸 shows more tools (recording, colour picker, attachment; recording is not ready yet and says "coming soon"). Shortcuts: screenshot ⌃⇧S, recording ⌃⇧V, colour picker ⌃⇧C (Ctrl+Shift+the same letter on Windows), changeable in that tool row (in this release a change lasts only until the page is reloaded); they work while the AIB page is in front, and on Windows Ctrl+Shift+V in the input box still pastes plain text.
- **When this version was installed**: hover 「AIB」 at the top left; a small grey line under the version says when it was put in place.
- **AI login card**: Codex "rebind" no longer breaks the page and sends only the provider you pressed; the Codex login code fits on one line; 「⟳ 同步上限」 says when its numbers were measured and marks old ones; Claude's new login address claude.ai is no longer blocked.
- **Fingerprint**: re-login, turning off a skill, performance changes and a development seat's (one with a code repository) restart / model change / clear, and restarting a host seat still ask for your fingerprint, but no longer count toward the 3-in-10-minutes / 6-an-hour limit; together they have their own limit of 6 in 10 minutes / 12 an hour.
- Seat circles no longer bounce; a screenshot in progress says 「選取中…」 only on the 📸 button, so the picture never carries the hint.
- **Type / for skills**: at the start of the input box in a seat window or the shared conversation, 「/」 lists the skills that seat can use; a pick goes into the box (it is not sent). Only text you send yourself that starts with 「/」 makes the seat (a Claude seat) run that skill; a 「/」 coming from another seat, from AIB's reminders and work orders, or from a user folder page is plain text and never runs.
- **Safe seats and host seats**: changed the settings they start with, and how text is passed to the AI. After the update, close your open safe and host seats and open them again. A host seat stays stopped after the update; this is normal. Press "Start again" on it yourself.
- Grok, Copilot and Antigravity seats answer again after they are restarted or AIB itself restarts; such a seat starts a new conversation and does not remember the earlier one.
- No database migration: preview.19 data opens as is.

### Known limits
- This version does not yet check that the `aib-capture` in the system list is the one AIB installed (a later signing change will). Tick it only after pressing the button and the system asks; never add a program with "+". Another program under the same account could swap `aib-capture` before your first tick: if the system asks although you pressed neither 📸 nor 「打開螢幕錄製設定」, do not tick; reinstall with the Install section and press 📸 again.
- `aib-capture` is re-signed with every version, so it has to be ticked again after each update until then.
- While this machine's AIB page is served from the user folder, a 「/name」 you type to any seat does not run either; it goes as plain text (the next version will say why in the skill list).
- **On a Mac, after updating**: the first time you move to preview.20 or later, open System Settings → Privacy & Security → Screen & System Audio Recording (Screen Recording on some Macs), select the old `aibd` row and press "−". After every update, hover over 📸, press 「打開螢幕錄製設定」 in the menu and tick `aib-capture` again in that list: AIB has no Apple signature yet, so each version's `aib-capture` looks like a new program to macOS.
- No file signing (Apple / Windows); recording is not ready; no push to live sites; custom domains off; host and site seats use Claude only; no crosshair capture on Windows; no full import from `aib`.

## 支援平台
| 平台 | 檔案 |
|---|---|
| macOS(Apple 晶片 M1 以上) | `aibd-0.2.0-preview.20-aarch64-apple-darwin`、`aib-capture-0.2.0-preview.20-aarch64-apple-darwin`、`aib-drive-0.2.0-preview.20-aarch64-apple-darwin`、`aib-slice-0.2.0-preview.20-aarch64-apple-darwin` |
| Windows x64 | `aibd-0.2.0-preview.20-x86_64-pc-windows-msvc.exe`、`aib-drive-0.2.0-preview.20-x86_64-pc-windows-msvc.exe`、`aib-slice-0.2.0-preview.20-x86_64-pc-windows-msvc.exe`;另附 `aibd-starter-0.2.0-preview.20-x86_64-pc-windows-msvc.exe` 只供比對(它已內含在 aibd 裡，由 `aibd setup` 放好，不用另外下載) |

## 更新前先知道
- **已裝 preview.14 到 preview.19 之間任一版，要換到這一版**:資料庫格式不變;關掉 aibd → 裝新版 → 再開。Windows 請先在頁面按「結束 AIB」(舊版沒有就關掉那個黑色視窗)再貼下面的安裝段。
- **已裝 preview.13 或更早的版本，要換到這一版**:第一次啟動會套用格式升級 0008(`0008_seat_site`),之後 preview.13 及更早的版本都開不起來;**換版前請先關掉 aibd,把整個資料夾備份起來**:
  - macOS:`~/Library/Application Support/app.Ez2.AIB`(內有 `aibd.sqlite`)
  - Windows:`%LOCALAPPDATA%\Ez2\AIB\data`(若舊裝已有 `%APPDATA%\Ez2\AIB\data` 則為該資料夾——兩個都看、有哪個備哪個;若有設 `AIBD_DATA_DIR` 則以該路徑為準)
- 關掉 aibd 時，正在跑的 AI 席位會一起停掉(資料留著)。
- 要退回舊版：關掉 aibd → 把備份的資料夾整個放回原位 → 再裝回舊版。退回 preview.19 或更早之後，舊版的 📸 只能靠在「螢幕錄製」清單裡勾 `aibd` 才能用，而那樣每一個 AI 席位都看得到你的螢幕;**請先不要用 📸,也不要把 `aibd` 加回清單**。
- **Mac 升級後一定要做的兩件事**(要用 📸 才需要):
  1. **第一次升到 preview.20 或之後的版本時**:到「系統設定 → 隱私權與安全性 → 螢幕與系統錄音」(有些 Mac 叫「螢幕錄製」),在清單裡選起舊的 `aibd` 那一列，按清單下方的「−」把它移除。
  2. **每次升級之後**:回到 AIB 頁面，滑鼠停在 📸 上，按選單裡的「打開螢幕錄製設定」,在同一個清單裡重新把 `aib-capture` 打勾。原因是目前 AIB 還沒有 Apple 的正式簽章，每一版的 `aib-capture` 在系統看來都是一支新程式。

## 安裝
已裝 preview 版的，照下面整段重貼一次就會換成新版。**換版後請把正在跑的 aibd 關掉再開。**

**macOS(終端機，整段貼上;`aibd` 與 `aib-capture` 要放在同一個資料夾)**
```sh
V=0.2.0-preview.20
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
兩支都下載好、檢查碼都對了，才會一起放進去;任何一步不對就停下，不會只換掉其中一支。想直接打 `aibd` 執行，要把 `~/.local/bin` 加進 PATH;不加也可以用完整路徑 `~/.local/bin/aibd`。

**Windows(命令提示字元 cmd,整段貼上;Windows 10 1803 以上內建 curl.exe 與 certutil)**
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

最後一步 `aibd setup` 會自己做完剩下的事：把程式放到 `%LOCALAPPDATA%\AIB`、登入 Windows 時自動啟動、在桌面和開始功能表放「AIB」捷徑、在背景啟動、打開網頁。照網頁上的提示確認配對;網頁進得去之後就可以關掉這個視窗。之後點「AIB」捷徑開;要關就在頁面的設定面板按「結束 AIB」。請不要用「以系統管理員身分執行」。

**自動推進兩支程式(macOS,終端機，整段貼上;先照上面裝好 aibd)**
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
Windows 版的檔名見「支援平台」,請照 aibd 那段的方式下載並比對檢查碼。

## 要知道的
- **Windows 請只照本頁的 cmd 區塊下載執行。**
- **換版後要重開 aibd**:新的 `aibd ctl` 要搭新的 aibd。
