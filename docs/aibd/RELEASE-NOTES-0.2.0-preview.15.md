# aibd 0.2.0-preview.15（預覽版）

> AIB 2.0 Rust 核心的第十五個預覽版。這一版是 preview.14 之後的穩定化：主機卡健康紀錄、站封存的錯誤原因、同時只做一件站作業的鎖、訊息標已讀、對話時間與共用對話裡的主機席，以及「倉庫設定變了，先講、不白耗本人指紋」。Python 版 aib（1.x）已停止開發，不再修；這個 Rust 預覽版是它的接替者，但還沒有涵蓋 1.x 的全部功能。安裝這一版不會移除或更動現有的 1.x。

> **管理主機與管理網站仍是預覽功能：請只交給可以丟掉的測試站與測試容器，不要交正式站。**

## 這一版改了什麼
- **對話時間**：
  - 對話裡的時間一律寫「年-月-日 時:分:秒」，年份一定寫（有些對話會過好幾個月才回來看）。
  - 用這台電腦自己的時區，不再固定台北時間；滑過或點一下看完整時間，會帶時區差。
  - 在可以點開的列（對話清單、清理紀錄、事件列等）裡，時間只在滑過時顯示完整，點一下照舊打開那一列。
- **共用對話裡的主機席**：主機席說「回答留在它自己的視窗」那則改成一行安靜的系統字、點名字可以過去看；在共用對話打 `@all` 不再叫主機席，但直接點名的主機席照樣會叫到；送出那行會說有幾個不會在這裡回答。
- **倉庫設定變了先講，不白耗指紋**：登記過的倉庫若 `.git/config` 在登記後變了，在問本人指紋 / Windows Hello **之前**就拒絕，並寫「重新登記；沒有問指紋」；分支段裡的 merge / rebase，以及值是「.」或本倉已設定遠端名稱的 remote / pushRemote 不算變更；寫成網址或路徑仍算變更。不需要本人確認就會被拒的頁面操作，也在本人視窗之前先說原因。
- **主機卡與站作業（Ez2 代管客戶用；主機端那幾項要等主機換上新執行檔才生效，由 Ez2 安排，客戶不需要做任何事）**：
  - 健康區塊逐字保留一份入口存取紀錄（已生效）。
  - 永久刪除：已開，只限已封存且已停機的站、要本人簽章（已生效）。
  - 封存計畫多一行網域與天數，本人簽的計畫碼涵蓋它們；主機只照簽過的內容封存。
  - 封存站時先準備停機頁；站作業失敗的原因會被裁切、遮罩後留下，不再只寫「失敗」。
  - 同一個站一次只做一件作業；作業結束就放開，不會卡住。
- **修好的**：
  - preview.13 起「訊息剛送達的同一刻標成已讀，偶爾不會生效」：已修（在讀與寫之間被移動的那列會重讀；撞到更新的版本就照現況重做）。
  - 清除席位時，用過的金鑰直接回第一次的結果，不會再檢查一次、也不會為重播跳視窗。

## 仍然擋不了的（請照實知道）
- 同一台電腦、同一個帳號下別的 AI 工具讀得到這台的夥伴鑰匙檔，可以不經 AIB 直接連進測試容器。
- 別的 AI 工具若去操作你已經配對的頁面，AIB 分不出那不是你；開管主機席或管理網站席時，請不要同時讓別的 AI 操作這個瀏覽器。
- 管理網站席與管主機席在 Windows 上的網路規則只是提示、擋不住。
- 版本提醒讀的是 GitHub 上公開的版本清單；GitHub 連不上時只會寫「查不到」，不會影響其他功能。

## 這一版還沒有
- **Windows 不開終端機視窗**：這一版的 Windows 安裝仍會留一個黑色視窗（照下面「安裝」說明）。無視窗啟動另在測試中，還沒進這一版。
- 管理網站席把程式推上站：頁面與打包功能已在，但主機端還沒接，推送會被主機拒絕。
- Linux 行程收養（#910 reaper）：還沒進這一版。
- Linux 上停掉的席不會放回名額，排隊的席與寄給它們的信會卡住，重開 AIB 才恢復（preview.14 也是這樣；Mac / Windows 不受影響）；修正已在雲端 Linux 驗過（run 47139112312），排下一版。
- 沒有 init 的容器裡（Docker 預設，含直接以 aibd 當第一號行程），停掉的席位留下的孫子行程結束後不會被收，留成殭屍（只佔行程表，不佔記憶體 / CPU）；用 --init 或一般有 init 的 Linux 不受影響。下一版起每個席位有自己的收屍器，一般停席都由它收；只有要強制結束時仍可能留下少數。
- 主機端在換上這一版之前，沒有「同一站一次只做一件事」的保護（這版才加）；在那之前，不要對同一個站同時送兩個操作。
- 主機端：preview.14 說明寫的「主機端新執行檔尚未換上」，現況是已於 12-03 換上（到健康紀錄第一版為止，入口防護同日生效）；這一版其餘的主機端變更（封存先準備停機頁、封存計畫的網域與天數、作業錯誤原因留存、一站一次一件、健康紀錄擁有者比對等）還沒換上，要等 Ez2 維運換上才生效。
- 自有網域上線：開關關著。
- 主機卡的清快取、操作紀錄、網站掛掉 / SSL 快到期的背景通知。
- 管主機席與管理網站席只用 Claude（Codex 還沒有）。
- 檔案簽章（Apple / Windows）：還沒有，`aibd update` 還不能直接自動驗證升級；請照下面「安裝」整段重貼。
- 從現在的 `aib` 匯入全部資料並取代。

## 這一版的驗證（照實）
- 實測數字與收據見 GitHub 上這一版的 release 頁（倉裡這份不放實測數字）。
- Linux 上「佔住輸出的子行程到時限被殺」那支測試因 sh 是 dash 而沒驗到；程式路徑與 macOS 相同，待修測試補證。
- 已知沒驗：第二批在 Linux 上的測試；配對後頁面的實機走查與本人指紋 / Windows Hello 實際操作；Windows 上的變種測試；主機端整合項目。

## In English

The Python `aib` (1.x) is no longer developed or fixed; this Rust preview is its successor, but it does not yet cover everything 1.x does. Installing this version does not remove or change an existing 1.x.

### What is new
- **Conversation times**: shown as year-month-day hour:minute:second, the year always included (some conversations are reread months later); in this computer's own time zone instead of fixed Taipei time; hover or tap shows the full time with its offset. Inside clickable rows the time shows in full on hover only, so a tap still opens the row.
- **Host seats in the shared conversation**: a host seat's "answer stays in its own window" post is a quiet system line (click the name to go there); `@all` in the shared conversation no longer calls host seats, while a host seat named outright is still called; the send line says how many will not answer here.
- **A changed repo is refused before the owner check**: if a registered repo's `.git/config` changed since it was registered, opening it is refused *before* the owner fingerprint / Windows Hello is asked ("register it again; no fingerprint was asked"). In branch sections, merge / rebase, and remote / pushRemote whose value is `.` or the name of a remote this repo already has, do not count as a change; a URL or a path still does. A page action that is refused anyway says why before the owner window.
- **Host card and site operations (Ez2 managed customers; the host-side parts take effect once Ez2 updates the host program, nothing for customers to do)**: the health block keeps one access log word for word (already live); permanent removal is open, only for archived and stopped sites, with the owner's signature (already live); the archive plan carries the domain and days on its own line, so the plan id the owner signs covers them, and the host archives only as signed; archiving prepares the suspension page first; a failed site operation keeps its reason (cut and masked); one operation per site at a time, released when it ends.
- **Fixed**: marking a message read at the moment it is delivered sometimes did not take effect (since preview.13); a used seat-clear key is answered from its first result, with no second check and no window for a replay.

### What it still cannot stop
- Another AI tool of the same account can read the partner key file and reach the test containers without AIB.
- Another AI tool driving your paired page cannot be told apart from you; while a host or manage-site seat is open, do not let another AI drive this browser.
- On Windows the host seat's and manage-site seat's network rules are advisory only.
- The version notice reads GitHub's public release list; when GitHub cannot be reached it says so.

### Not in this version yet
- **No console window on Windows**: installing this version on Windows still leaves a black window (see Install). Starting without any window is being tested separately and is not in this version.
- Pushing code to a site from a manage-site seat (the host side refuses it).
- Linux process subreaper (#910 reaper): not in this version yet.
- On Linux a stopped seat does not give its slot back, so queued seats and the messages written to them stay stuck until AIB is restarted (preview.14 does the same; Mac and Windows are not affected); the fix has passed on cloud Linux (run 47139112312) and is planned for the next version.
- In a container without an init (Docker's default, including running aibd itself as the first process), the grandchild processes a stopped seat leaves behind are not reaped when they exit and stay as zombies (they use process-table slots only, no memory or CPU); with --init, or on a normal Linux with an init, this does not happen. From the next version each seat has its own reaper that collects them on a normal stop; only a forced stop may still leave a few.
- Until the host side is updated to this version, it does not have the "one operation per site at a time" protection (added in this version); until then, do not send two operations to the same site at once.
- Host side: preview.14 said the host-side binary was not yet rolled out; it was rolled out on 12-03 (up to the first health-log version, with entry protection live the same day). This version's other host-side changes (suspension page first, the archive plan's domain and days, kept operation errors, one operation per site, the health log's owner check) are not rolled out yet and take effect once Ez2 operations update the host.
- Own-domain go-live: switched off.
- Host card cache clearing, the activity log, background notices for a site down or SSL near expiry.
- Host and manage-site seats use Claude only.
- File signing (Apple / Windows); `aibd update` cannot verify an upgrade by itself yet.
- Importing everything from the current `aib` to replace it.

### What was verified (as it is)
- Measured numbers and receipts are on this version's GitHub release page (this file in the repository carries none).
- On Linux the test that "a child holding the output is killed at the time limit" did not actually check it, because sh there is dash; the code path is the same as on macOS, and a fixed test will prove it.
- Not verified yet: batch two's tests on Linux; the paired-page live walkthrough and real owner fingerprint / Windows Hello use; mutation tests on Windows; host-side integration.

### Before you update
- **From preview.14**: no database format change; stop `aibd`, install, start again.
- **From preview.13 or earlier**: the first start applies migration 0008 (`0008_seat_site`); afterwards preview.13 and earlier cannot open the data (`UnknownMigration`). **Stop `aibd` and back up the whole data folder first**:
  - macOS: `~/Library/Application Support/app.Ez2.AIB` (contains `aibd.sqlite`)
  - Windows: `%LOCALAPPDATA%\Ez2\AIB\data` (or `%APPDATA%\Ez2\AIB\data` if an older install already uses it — check both and back up whichever exists; if `AIBD_DATA_DIR` is set, back up that path)
- Stopping `aibd` closes running AI seats (the data stays).
- To roll back: stop `aibd`, restore the backed-up folder in full, then reinstall the older version.
- How to verify: run `aibd --version` and `aibd selfcheck`.

## 支援平台
| 平台 | 檔案 |
|---|---|
| macOS(Apple 晶片 M1 以上) | `aibd-0.2.0-preview.15-aarch64-apple-darwin`、`aib-drive-0.2.0-preview.15-aarch64-apple-darwin`、`aib-slice-0.2.0-preview.15-aarch64-apple-darwin` |
| Windows x64（雲端 Windows CI 在內建 Administrator 帳號下跑過整套編譯與測試） | `aibd-0.2.0-preview.15-x86_64-pc-windows-msvc.exe`、`aib-drive-0.2.0-preview.15-x86_64-pc-windows-msvc.exe`、`aib-slice-0.2.0-preview.15-x86_64-pc-windows-msvc.exe` |

## 更新前先知道
- **從 preview.14 換**：資料庫格式不變；關掉 aibd → 裝新版 → 再開。
- **從 preview.13 或更早換**：第一次啟動會套用格式升級 0008（`0008_seat_site`），之後 preview.13 及更早版本都開不起來；**換版前請先關掉 aibd，把整個資料夾備份起來**：
  - macOS：`~/Library/Application Support/app.Ez2.AIB`（內有 `aibd.sqlite`）
  - Windows：`%LOCALAPPDATA%\Ez2\AIB\data`（若舊裝已有 `%APPDATA%\Ez2\AIB\data` 則為該資料夾——兩個都看、有哪個備哪個；若有設 `AIBD_DATA_DIR` 則以該路徑為準）
- 關掉 `aibd` 時正在跑的 AI 席會一起停掉（資料留著）。
- 要退回舊版：關掉 aibd → 把備份的資料夾整個放回原位 → 再裝回舊版。

## 安裝
已裝 preview.1 到 preview.14 的（preview.10 沒有公開發出），照下面整段重貼一次就會換成新版。**換版後請把正在跑的 aibd 關掉再開**。

**macOS（終端機，整段貼上）**
```sh
V=0.2.0-preview.15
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
set V=0.2.0-preview.15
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

最後一步 `aibd setup` 會自己做完剩下的事，不用再打任何指令：把程式放到 `%LOCALAPPDATA%\AIB`、登入 Windows 時自動啟動、在桌面和開始功能表放「AIB」捷徑、在背景啟動、打開網頁。視窗會顯示一組配對碼（網頁上已經自動填好），照網頁的提示確認；網頁進得去之後再關掉這個黑色視窗，AIB 會繼續在背景跑。之後要開 AIB 就點「AIB」捷徑。
（電腦上已經有別的 `aib` 指令時不會另外放 `aib` 指令，用捷徑開。）請不要用「以系統管理員身分執行」。
AIB 已在跑時，它會先問要不要結束舊的（按 Enter 才結束；開著的 AI 席會一起停，資料留著）。

**自動推進兩支程式（macOS，終端機，整段貼上；先照上面裝好 aibd）**
```sh
V=0.2.0-preview.15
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
