# aibd 0.2.0-preview.16（預覽版）

> AIB 2.0 Rust 核心的第十六個預覽版。這一版的重點：**Windows 不再留終端機視窗**（登入自動啟動與「AIB」捷徑都改由無視窗的啟動程式開）、頁面上可以**結束 AIB**、**Linux 每個席位有自己的收屍器**（停掉的席會放回名額），以及倉庫設定變了、指紋視窗用完、Windows Hello 視窗找不到時，頁面都用白話說清楚。Python 版 aib（1.x）已停止開發，不再修；這個 Rust 預覽版是它的接替者，但還沒有涵蓋 1.x 的全部功能。安裝這一版不會移除或更動現有的 1.x。

> **管理主機與管理網站仍是預覽功能：請只交給可以丟掉的測試站與測試容器，不要交正式站。**

## 這一版改了什麼
- **Windows 不留終端機視窗**：
  - `aibd setup` 會在 `aibd.exe` 旁放一支無視窗的啟動程式 `aib-start.exe`（內含在 aibd 裡，裝時比對檢查碼前後各一次）；登入 Windows 時的自動啟動與桌面 / 開始功能表的「AIB」捷徑都改由它開，不再出現黑色視窗。
  - 從舊版升上來時，舊的自動啟動項目與捷徑會自動換成新的；換失敗時會把舊的放回去並讀回確認，錯誤訊息寫是哪一個。
  - `aibd selfcheck` 多兩列：這個 aibd 帶的啟動程式，與已裝的那支是否相同（只讀、不跟捷徑 / 連結走）。
- **在頁面結束 AIB**：設定面板多一個「結束 AIB」，旁邊一行狀態（執行中 / 版本 / 紀錄檔位置）；按下去先在頁面自己的警告視窗問一次（Esc 取消），確定後 AIB 停下，這台電腦上所有 AIB 分頁都會顯示已結束。aibd 的介面只接受已確認配對的內建頁面叫它結束，其他呼叫一律拒絕、AIB 照常跑（同一帳號的程式仍可以直接結束行程，例如換版時 `aibd setup` 停掉舊的）。結束後連線中斷是預期的，頁面會照實說，不會一直重試。
- **看最近的紀錄**：設定面板可以讀 `aibd.log` 的最後 50 行；每一行先遮掉權杖、配對碼、帳密、Authorization 與已知金鑰格式再顯示。
- **配對與 Windows Hello**：
  - 本人確認失敗時，結果會回到發出配對的那個瀏覽器；Windows「AIB」捷徑帶來的配對碼，要先核對瀏覽器配對才兌換。
  - 配對逾時、或因為還有一個 Windows Hello 視窗開著而結束時，頁面會說是哪一種，四種語言；在 Windows 上另加一行「看工作列閃的『Windows 安全性』或按 Alt+Tab」（Mac 不出現），並提醒：不是你剛剛叫出來的確認視窗，請按「取消」。
  - 等你確認那一行（倒數中）在 Windows 上也會提示去哪裡找 Hello 視窗；**這一行目前只有中文**。
  - 兩次 Windows Hello 的說明照實際順序寫：先本人確認、再鑰匙，四種語言。
  - 設定卡會寫這次有沒有用到指紋。
- **倉庫設定變了，用白話說、一鍵重新登記**：開席被「倉庫設定變了」拒絕時，確認卡與加入視窗會寫哪裡變了、為什麼要緊，並附一個按鈕，直接打開「存哪裡」、填好倉庫名稱與資料夾、捲到「登記」。比對在問指紋**之前**做，不白耗視窗。
- **指紋視窗用完時**：開席與登記按鈕會停住，並寫到幾點可以再試；還沒確認的頁面或錯的權杖讀不到剩幾次。
- **Linux 席位收屍器**：每個席位的最上層由 aibd 的收屍程式接手、等它的子孫全部結束；停席能確認乾淨收完，名額會放回（preview.15 在 Linux 上停掉的席不放回名額、排隊的席與信會卡住，這一版修好）。強制結束時先結束收屍器底下的行程、等它回報；連收屍器一起被結束時會寫 `reaper_killed_with_children`。
- **`aibd selfcheck` 在 Linux 多兩列**：`seat_reaper`（收屍器能不能用），與 `pid1_no_init`（第一號行程是已知的 init 才算過；是 shell 或 aibd 自己時，請用 `--init` 啟動容器）。
- **1.x 席寄給已搬到網頁席的信**：1.x 席寄給「已被本人搬成網頁 dgrs 席」的舊席碼時，若四個條件都對得上（信是本人匯入的鏡像、帳本裡同一封、寄件人是 bridge.json 這艙一個活的 1.x dgrs 席、收件人正是那個席碼搬去的席），就照 dgrs 寄件人判，不再被當成 safe 拒絕；其他情況照舊。
- **Mac：Ez2 自己的背景服務在重開機後**：本人確認用的背景服務（1.x 的 consent）若在重開機後沒有載入，頁面會出一張白話卡；開啟對應設定時，本人同意一次就會把 AIB 的背景服務全部重新載入並讀回確認。不是我們的設定檔不會被改。（Ez2 內部使用；一般使用者不受影響。）
- **修好的**：Linux 上「佔住輸出的子行程到時限被殺」那支測試，在 sh 是 dash 時也真的驗到了（preview.15 說明列為沒驗到）。

## 仍然擋不了的（請照實知道）
- 同一台電腦、同一個帳號下別的 AI 工具讀得到這台的夥伴鑰匙檔，可以不經 AIB 直接連進測試容器。
- 別的 AI 工具若去操作你已經配對的頁面，AIB 分不出那不是你；開管主機席或管理網站席時，請不要同時讓別的 AI 操作這個瀏覽器。這也包括「結束 AIB」：已配對的頁面按得到它。
- 管理網站席與管主機席在 Windows 上的網路規則只是提示、擋不住。
- 版本提醒讀的是 GitHub 上公開的版本清單；GitHub 連不上時只會寫「查不到」，不會影響其他功能。

## 這一版還沒有
- **檔案簽章（Apple / Windows）**：`aibd.exe` 與 `aib-start.exe` 都還沒有簽章；`aibd update` 還不能直接自動驗證升級，請照下面「安裝」整段重貼。
- 等你確認那一行的 Windows 找窗提示只有中文（英 / 日 / 韓之後補）。
- Windows `aibd setup` 問「要不要結束正在跑的 AIB」時，貼上內容尾巴的空行可能被當成 Enter、不等人就結束（下一版改成先清掉輸入緩衝）。
- 管理網站席把程式推上站：頁面與打包功能已在，但主機端還沒接，推送會被主機拒絕。
- 主機端：preview.15 說明裡「還沒換上」的主機端變更（封存先準備停機頁、封存計畫的網域與天數、作業錯誤原因留存、一站一次一件、健康紀錄擁有者比對等），要等 Ez2 維運換上才生效；在那之前，不要對同一個站同時送兩個操作。
- 自有網域上線：開關關著。
- 主機卡的清快取、操作紀錄、網站掛掉 / SSL 快到期的背景通知。
- 管主機席與管理網站席只用 Claude（Codex 還沒有）。
- 從現在的 `aib` 匯入全部資料並取代。

## 這一版的驗證（照實）
- 實測數字與收據見 GitHub 上這一版的 release 頁（倉裡這份不放實測數字）。
- 「結束 AIB 只接受已確認的內建頁面、其他一律拒絕」那組測試只在 macOS / Linux 跑；拒絕的程式碼各平台共用，但沒有在 Windows 上實證。
- 已知沒驗：配對後頁面的實機走查與本人指紋 / Windows Hello 實際操作（含新的無視窗啟動在實體 Windows 上從安裝到登入自動啟動的整段）；Windows 上的變種測試；主機端整合項目。

## In English

The Python `aib` (1.x) is no longer developed or fixed; this Rust preview is its successor, but it does not yet cover everything 1.x does. Installing this version does not remove or change an existing 1.x.

### What is new
- **No console window on Windows**: `aibd setup` puts a no-window starter, `aib-start.exe`, beside `aibd.exe` (carried inside aibd, its checksum compared before and after it is written). The sign-in start and the "AIB" shortcut on the desktop and Start menu now go through it, so no black window is left open. An older setup's sign-in entry and shortcut are moved to it; if a replaced entry reads back wrong, the older one is put back and read back too, and the error says which. `aibd selfcheck` gains two rows: the starter this aibd carries, and whether the installed one is the same (read only, never through a link).
- **Quit AIB from the page**: the settings panel has 「結束 AIB」 with a status line (running / version / log file). It asks once in the page's own warning window (Esc cancels); then AIB stops and every AIB tab on this computer shows it has ended. aibd's interface takes the ask only from the confirmed built-in page; every other caller is refused and AIB keeps running (a program of the same account can still end the process directly, as `aibd setup` does to the older one on an upgrade). The lost connection after quitting is said as expected, with no retrying.
- **Recent log**: the settings panel reads the last 50 lines of `aibd.log`, each line masked (tokens, pairing codes, credentials, Authorization, known key forms) before it is shown.
- **Pairing and Windows Hello**: a failed owner confirmation is reported to the browser that asked; a pairing code from the Windows "AIB" shortcut is redeemed only after the browser pairing is checked. A pairing that timed out, or ended because a Windows Hello window is still open, says which, in four languages; on Windows it adds where to look (the flashing "Windows Security" on the taskbar, or Alt+Tab; never on a Mac) and that a confirmation window you did not just ask for gets Cancel. The waiting line (with the countdown) also says where to find the Hello window on Windows — **in Chinese only for now**. The two Windows Hello prompts are described in their real order (owner check first, then the key), in four languages. The settings card says whether a fingerprint was used.
- **Changed repo settings in plain words, with a register-again button**: an open refused because the repo's settings changed says what changed and why it matters, and offers a button that opens 「存哪裡」 with the repo's name and folder filled in and scrolls to 「登記」. The comparison is made *before* the fingerprint is asked.
- **Fingerprint windows used up**: the open and register buttons stop and say when to try again; an unconfirmed page or a wrong token reads no window count.
- **Linux seat reaper**: each seat's top is held by aibd's reaper, which waits for all its descendants; a stop is confirmed clean and the seat's slot is given back (on Linux in preview.15 a stopped seat kept its slot, so queued seats and their messages stayed stuck; fixed). A forced stop ends what is under the reaper first and waits for its report; a stop that also ends the reaper says `reaper_killed_with_children`.
- **`aibd selfcheck` on Linux**: `seat_reaper`, and `pid1_no_init` (passes only for a known init as PID 1; a shell or aibd itself as PID 1 says start the container with `--init`).
- **A 1.x seat's letter to a seat moved into a web seat**: when a 1.x seat writes to the old code of a seat the owner moved into a dgrs web seat, it is judged as a dgrs sender if four conditions all hold (the row is the owner-imported mirror with its ledger letter, the sender is a live 1.x dgrs seat of the cabin in bridge.json, and the receiver is the seat that code was moved into); otherwise as before.
- **Mac: Ez2's own background services after a restart**: if the owner-approval background service (1.x consent) is not loaded after a restart, the page shows a plain-words card; with the matching setting on, one owner agreement reloads every AIB background service and reads it back. A settings file that is not ours is never changed. (Used inside Ez2; ordinary users are not affected.)
- **Fixed**: on Linux, the test that a child holding the output is killed at the time limit now really checks it when sh is dash (preview.15 listed it as not checked).

### What it still cannot stop
- Another AI tool of the same account can read the partner key file and reach the test containers without AIB.
- Another AI tool driving your paired page cannot be told apart from you; while a host or manage-site seat is open, do not let another AI drive this browser. This includes 「結束 AIB」: a paired page can press it.
- On Windows the host seat's and manage-site seat's network rules are advisory only.
- The version notice reads GitHub's public release list; when GitHub cannot be reached it says so.

### Not in this version yet
- File signing (Apple / Windows): neither `aibd.exe` nor `aib-start.exe` is signed; `aibd update` cannot verify an upgrade by itself yet, so paste the whole Install block again.
- The Windows waiting-line hint is Chinese only (English / Japanese / Korean later).
- When Windows `aibd setup` asks whether to end the AIB that is running, a trailing empty line in the pasted block may be taken as Enter and end it without waiting (the next version clears the input buffer first).
- Pushing code to a site from a manage-site seat (the host side refuses it).
- Host side: the host-side changes preview.15 listed as not rolled out (suspension page first, the archive plan's domain and days, kept operation errors, one operation per site, the health log's owner check) take effect once Ez2 operations update the host; until then, do not send two operations to the same site at once.
- Own-domain go-live: switched off.
- Host card cache clearing, the activity log, background notices for a site down or SSL near expiry.
- Host and manage-site seats use Claude only.
- Importing everything from the current `aib` to replace it.

### What was verified (as it is)
- Measured numbers and receipts are on this version's GitHub release page (this file in the repository carries none).
- The tests that 「結束 AIB」 is taken only from the confirmed built-in page and refused for everyone else run on macOS / Linux only; the refusal code is shared by every platform but was not proven on Windows.
- Not verified yet: the paired-page live walkthrough and real owner fingerprint / Windows Hello use (including the new no-window start on a physical Windows computer, from install to the sign-in start); mutation tests on Windows; host-side integration.

### Before you update
- **From preview.14 or preview.15**: no database format change; stop `aibd`, install, start again. On Windows, quit AIB first (「結束 AIB」 on the page of your current version if it has one, or close the black window), then run the Install block.
- **From preview.13 or earlier**: the first start applies migration 0008 (`0008_seat_site`); afterwards preview.13 and earlier cannot open the data (`UnknownMigration`). **Stop `aibd` and back up the whole data folder first**:
  - macOS: `~/Library/Application Support/app.Ez2.AIB` (contains `aibd.sqlite`)
  - Windows: `%LOCALAPPDATA%\Ez2\AIB\data` (or `%APPDATA%\Ez2\AIB\data` if an older install already uses it — check both and back up whichever exists; if `AIBD_DATA_DIR` is set, back up that path)
- Stopping `aibd` closes running AI seats (the data stays).
- To roll back: stop `aibd`, restore the backed-up folder in full, then reinstall the older version.
- How to verify: run `aibd --version` and `aibd selfcheck`.

## 支援平台
| 平台 | 檔案 |
|---|---|
| macOS(Apple 晶片 M1 以上) | `aibd-0.2.0-preview.16-aarch64-apple-darwin`、`aib-drive-0.2.0-preview.16-aarch64-apple-darwin`、`aib-slice-0.2.0-preview.16-aarch64-apple-darwin` |
| Windows x64（雲端 Windows CI 在內建 Administrator 帳號下跑過整套編譯與測試） | `aibd-0.2.0-preview.16-x86_64-pc-windows-msvc.exe`、`aib-drive-0.2.0-preview.16-x86_64-pc-windows-msvc.exe`、`aib-slice-0.2.0-preview.16-x86_64-pc-windows-msvc.exe`；另附 `aibd-starter-0.2.0-preview.16-x86_64-pc-windows-msvc.exe` 只供比對（它已內含在 aibd 裡、由 `aibd setup` 放好，不用另外下載） |

## 更新前先知道
- **從 preview.14 或 preview.15 換**：資料庫格式不變；關掉 aibd → 裝新版 → 再開。Windows 請先結束 AIB（舊版頁面若有「結束 AIB」就按它，否則關掉那個黑色視窗）再貼下面的安裝段。
- **從 preview.13 或更早換**：第一次啟動會套用格式升級 0008（`0008_seat_site`），之後 preview.13 及更早版本都開不起來；**換版前請先關掉 aibd，把整個資料夾備份起來**：
  - macOS：`~/Library/Application Support/app.Ez2.AIB`（內有 `aibd.sqlite`）
  - Windows：`%LOCALAPPDATA%\Ez2\AIB\data`（若舊裝已有 `%APPDATA%\Ez2\AIB\data` 則為該資料夾——兩個都看、有哪個備哪個；若有設 `AIBD_DATA_DIR` 則以該路徑為準）
- 關掉 `aibd` 時正在跑的 AI 席會一起停掉（資料留著）。
- 要退回舊版：關掉 aibd → 把備份的資料夾整個放回原位 → 再裝回舊版。

## 安裝
已裝 preview.1 到 preview.15 的（preview.10 沒有公開發出），照下面整段重貼一次就會換成新版。**換版後請把正在跑的 aibd 關掉再開**。

**macOS（終端機，整段貼上）**
```sh
V=0.2.0-preview.16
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
set V=0.2.0-preview.16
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
AIB 已在跑時，它會先問要不要結束舊的（按 Enter 才結束；開著的 AI 席會一起停，資料留著）。**注意**：若貼上的內容尾巴多了一個空行，這個空行可能直接當成 Enter，不等你就結束舊的 AIB；有 AI 席正在跑時，請先在頁面按「結束 AIB」或確認可以停，再貼。

**自動推進兩支程式（macOS，終端機，整段貼上；先照上面裝好 aibd）**
```sh
V=0.2.0-preview.16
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
