# aibd 0.2.0-preview.28(預覽版)

**這一版做了什麼**
- **要你處理的事集中在一張清單**:等你決定、要你按指紋、合併停住、額度回來、帳號被拒等 14 種，放在同一張;讀不到的那一種會寫出來，不會當成沒有。
- **開 AI、關 AI 更清楚**:關掉的 AI 在左欄、上方列、AI 頁都寫「已關閉」;關席只對畫面上那一席動手;重開時可以選「新對話」或「回到上次那段」(Claude 可以回去，其他品牌會說為什麼不行)。
- **五家 AI 開起來都知道自己的人格和模式**:Grok、Copilot、Agy 也會在第一句前收到，沒答到會再送一次。
- **額度用完時，各處說同一件事**:供應商給的時間寫「幾點回來」,aibd 猜的寫「幾點再試」,不知道就寫不知道;沒設上限的 Key 寫「本月已用、沒有上限」。換帳號後 Codex 席會真的接著做。
- **5 小時額度滿了也會自動換帳號**:接力外掛開著時，Claude 的 5 小時額度用滿，也會自動換到下一個帳號接著做。
- **新的開發流程頁和排程頁**:流程六站都能用，開團隊前先試跑測試要用的程式;定時的一句話變成外掛，重開或睡眠後會補一輪。
- **權限範本**:範本可以替「寫程式」席關掉「常用指令」和「寫程式」(目前只在 Linux 上的 Claude 量過，其他組合照舊拒絕並說明原因);派工單可以存「我的範本」,範本換了新版會再問你一次。
- **BOT 串接更穩**:回答先存硬碟再貼，不會掉、不會付兩次(回答到一半關掉 aibd 例外，見已知問題);慢的 API 不會卡住信箱;外掛頁和對話裡的字有英日韓。Mac 上 aibd 的開檔上限調高，席和頁面一多也收得到新連線。
- **BOT 信箱沒設好時，Grok 和 Codex 桌面版的分頁照樣能設定**，不會一起被鎖住。
- **排程叫醒 BOT 和它的第一個直接回覆，不算進「連續太多次就暫停」**，所以每天定時叫醒的 BOT 不會被自己的排程停下。
- **外掛、主題、技能、GitHub 四頁換了新樣子**。
- **一次關掉所有停住的 AI**:紅框裡有「全部關閉」,按下去會先問你一次才關。
- **AIB 有自己的圖示**:Mac 的 AIB 程式、Windows 的開始選單捷徑和瀏覽器分頁都換成 AIB 的圖示。
- **問題回報包**:頁面上可以把一個問題的紀錄打包成一個檔，方便回報。
- **第二大腦**:AI 寫進第二大腦的筆記用 1.x 的格式存放;合併幾個大腦後可以照任何順序復原。「開席帶重點」(開席時告訴它大腦裡最新的 5 則筆記)預設關閉，要在這台電腦上自己打開。
- Windows:以上以自動測試為主，還沒有實機試過。

**已知問題(預計下一版修好)**
- 關掉某位 AI 的「寫程式」或「常用指令」後，開發流程仍可能派它去寫或測，任務會停著;請先派給沒關掉的那位。
- 自動換帳號時若剛好讀不到那位 AI 的人格，它可能沒有自己開回來;按「再啟動」即可。
- 做事做到一半調低權限，它做完會自己重開;萬一沒開回來，頁面還不會說原因，請到「已關閉」按「再啟動」。
- 同一位 Claude Duet 累積滿 100 封沒回的信後，新信不會寄出，也不會提醒;請另開一位 Duet。
- 寫給 Codex 桌面版的信，若剛好在它收下時斷線，可能被送兩次;要它做不能重複的事時請留意。
- 派工單裡一位選著舊版範本、另一位不能用這個範本時，畫面會叫你「再點一次」但那格是灰的;拿掉另一位就能選，不會開錯權限。
- 選了倉庫或開自己的副本時，同一次開席如果重送，會被擋下來，還會多留一份沒人用的副本。重新開一次就好，那份多的副本可以自己刪掉。
- 人格還在名單上，但名單沒寫它的檔案在哪、或寫錯了時，那一席會開成沒有人格，畫面不會提醒。只有名單被手動改過或壞掉才會碰到。preview.27 也有這個問題。
- Grok 這類付費 API 的 bot 正在回答時把 aibd 關掉，重開後會自動再問一次，可能付兩次錢（會算進每日上限）。請先等它回答完再關 aibd。
- 暫時提權到期時，若那一席剛好正在重開，它可能停著不會自己回來，別席寄給它的信會一直等著。按一次「重開」就好，權限不會因此多給。preview.27 也有這個問題。
- 付費 API 的 bot 等超過 120 秒沒回答，會自動再問一次，最多三次，每次都可能算錢（會算進每日上限）。preview.27 也有這個問題。

## English Summary
- **One list of what waits for you**: 14 kinds in one place; a kind that cannot be read is named, not taken as empty.
- **Opening and closing AIs is clearer**: closed AIs say so everywhere; a close acts only on the seat shown; a restart offers a new conversation or the last one (Claude can go back; other brands say why not).
- **All five brands get their persona and mode** before the first message, sent again if not acknowledged.
- **Out of quota, every place says the same thing**: the provider's time, aibd's guess, or "not known". A Codex seat really goes on after an account switch.
- **New development-flow and schedule pages**; a timed sentence makes up a missed round after a restart or sleep.
- **Permission presets**: a preset can turn off commands and code for a coding seat (measured for Claude on Linux only; other cases are refused with the reason); the dispatch form keeps your own presets.
- **Bot seats are steadier**: answers are saved before they are posted; a slow API does not hold the mailbox; texts in English, Japanese and Korean. On macOS aibd raises its open-file limit.
- **Bot setup**: when the mailbox is not set up, the Grok and Codex desktop tabs can still be set up.
- **A scheduled wake of a bot and its first direct answer are not counted** toward the pause for too much back-and-forth.
- **Close all stopped AIs at once** from the red box; it asks once before closing.
- **The AIB icon**: on the Mac AIB app, the Windows Start-menu shortcut and the browser tab.
- **An account that hits its 5-hour limit is switched too**, with "Multi-account relay" on.
- **A problem report pack**: the page can pack one problem's records into one file to send.
- **Second brain**: notes an AI writes are kept in the 1.x form; merged brains can be undone in any order. "Brief at open" (a seat is told its brain's five newest notes) is off unless this computer turns it on.
- Windows: covered by automated tests only so far. Known issues are listed above in Chinese.

## 日本語の概要
- あなたを待っている事を 1 つの一覧にまとめました。閉じた AI はどこでも「閉じています」と表示し、再開時に新しい会話か前回の続きかを選べます。
- 5 つのブランドすべてが最初の発言の前に人格とモードを受け取ります。上限に達したときの表示はどこでも同じになりました。
- 「複数アカウントのリレー」がオンのとき、5 時間の上限に達したアカウントも自動で切り替わります。赤い枠から止まっている AI をまとめて閉じられます(閉じる前に一度確認します)。Mac の AIB アプリ、Windows のショートカット、ブラウザのタブに AIB のアイコンが付きました。メールボックスが未設定でも Grok と Codex デスクトップのタブは設定できます。予定の起こしと最初の直接の返事は「やり取りが多すぎる」の一時停止に数えません。問題の記録を 1 つのファイルにまとめる機能と、第二の脳(「開くときに要点を渡す」は既定でオフ)も入りました。
- 新しい開発フロー画面とスケジュール画面、権限テンプレート、より安定した BOT 連携。Windows は自動テストのみです。

## 한국어 요약
- 당신을 기다리는 일을 한 목록에 모았습니다. 닫힌 AI는 어디서나 "닫힘"으로 표시되고, 다시 열 때 새 대화나 지난 대화를 고를 수 있습니다.
- 다섯 브랜드 모두 첫 메시지 전에 페르소나와 모드를 받습니다. 한도에 닿았을 때의 안내가 어디서나 같습니다.
- "다중 계정 릴레이"가 켜져 있으면 5시간 한도에 닿은 계정도 자동으로 바뀝니다. 빨간 상자에서 멈춘 AI를 한 번에 닫을 수 있습니다(닫기 전에 한 번 묻습니다). Mac의 AIB 앱, Windows 바로 가기, 브라우저 탭에 AIB 아이콘이 붙었습니다. 메일함이 설정되지 않아도 Grok과 Codex 데스크톱 탭은 설정할 수 있습니다. 예약된 깨우기와 그 첫 직접 답은 "주고받기가 너무 많음" 일시 정지에 세지 않습니다. 문제 기록을 한 파일로 묶는 기능과 두 번째 뇌("열 때 요점 전달"은 기본으로 꺼짐)도 들어갔습니다.
- 새 개발 흐름 화면과 일정 화면, 권한 템플릿, 더 안정된 BOT 연동. Windows는 자동 테스트만 거쳤습니다.

## 支援平台
| 平台 | 檔案 |
|---|---|
| macOS(Apple 晶片 M1 以上) | `aibd-0.2.0-preview.28-aarch64-apple-darwin`、`aib-capture-0.2.0-preview.28-aarch64-apple-darwin`、`aib-drive-0.2.0-preview.28-aarch64-apple-darwin`、`aib-slice-0.2.0-preview.28-aarch64-apple-darwin` |
| Windows x64 | `aibd-0.2.0-preview.28-x86_64-pc-windows-msvc.exe`、`aib-drive-0.2.0-preview.28-x86_64-pc-windows-msvc.exe`、`aib-slice-0.2.0-preview.28-x86_64-pc-windows-msvc.exe`;另附 `aibd-starter-0.2.0-preview.28-x86_64-pc-windows-msvc.exe` 只供比對(它已內含在 aibd 裡，由 `aibd setup` 放好，不用另外下載) |

## 更新前先知道
- **從 preview.27 換到這一版**:資料庫沒有變動，關掉 `aibd` → 裝新版 → 再開即可。
- **想退回 preview.27**:放回舊檔即可，資料庫不用還原。退回前，若有用權限範本關掉某一席的「常用指令」或「寫程式」,先把那一席改成討論研究或封存;preview.27 不認得這個設定，會把它當成全開接回來。
- 關掉 `aibd` 時，正在跑的 AI 席位會一起停掉(資料留著)。
- **Windows**:每次更新後，頁面要重新配對一次;AI 席位都會是停著的，要在頁面上一位一位開回來。

## 安裝
已裝 preview 版的，照下面整段重貼一次就會換成新版。**換版後請把正在跑的 `aibd` 關掉再開。**

**macOS(終端機，整段貼上;`aibd` 與 `aib-capture` 要放在同一個資料夾)**
```sh
V=0.2.0-preview.28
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
set V=0.2.0-preview.28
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
