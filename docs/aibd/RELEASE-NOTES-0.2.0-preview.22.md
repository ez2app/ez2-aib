# aibd 0.2.0-preview.22(預覽版)

**這一版做了什麼**
- **席位可以換到別家 AI**:一個席可以從一家換到另一家(例如 Claude 換到 Codex),工作接著做。你按一次 Touch ID 確認，視窗把這次換什麼整句寫清楚;AIB 會把到目前為止的對話整理成摘要，打在新品牌的第一句。新品牌起不來就整個換回原樣。
- **API Key 的美元上限調高要先問你**:調高要按 Touch ID,視窗寫出調整前後的上限;調低不用問。
- **權限頁跟著席即時變化**:席正在做事時，開關變灰、不能按;閒下來就恢復。
- **排隊中的席寫「排隊中」**:左欄、「AI 在做什麼」與 AI 頁，等空位的席寫排隊中，不再寫閒置。
- **每小時的 Token 用量**:席位設定窗畫出開席以來每小時的 Token 用量。
- **席位設定窗更簡單**:外面的按鈕變少，其他收在「更多」裡。
- **主機列在外掛頁一鍵開關**,馬上生效，不用重開。
- **第二大腦庫只算真的在庫裡的**(封存、庫外、重複的不算)。
- **叫不出 Touch ID 時**,表單會直接說，而且什麼都不改。
- **問答兩兩配對記下來**(預覽):你問某一席的每一句，都會跟那一席對這句的回答配成一對存起來，之後找得到。看起來像密碼或權杖的不存，也不會送出這台電腦。
- **左欄會記住你收合了哪些**,「AI 在做什麼」的自訂格也可以寫一句說明。
- Windows:以上在 macOS 建置與實測;Windows 只跑了自動測試。

## English Summary
- **Move a seat to another AI brand**: a seat can go from one brand to another (for example Claude to Codex) and keep its work. You confirm once with Touch ID; the window says the switch whole. AIB types its own summary of the conversation so far into the new brand's first line, and puts everything back if the new brand does not start.
- **Raising an API key's dollar cap asks you first**: a higher cap needs your Touch ID, and the window shows the cap before and after. Lowering it does not ask.
- **The permissions page follows the seat live**: while a seat is working, its switches turn grey and cannot be pressed; they come back when it is idle.
- **Queued seats say "queued"**: the left column, "What the AIs are doing" and the AI page show a seat waiting for a free slot as queued, not idle.
- **Token use per hour**: the seat settings window draws the seat's token use hour by hour since it opened.
- **A simpler seat settings window**: fewer buttons outside; the rest are under "More".
- **The host bar turns on and off from the plugins page** at once, without a restart.
- **The second-brain library counts what is really there** (archived, outside or repeated entries are not counted).
- **When Touch ID cannot be shown**, the form says so and nothing is changed.
- **Questions and answers kept in pairs** *(preview)*: each question you type to a seat is kept with that seat's answer to it, so you can find it again later. Nothing that looks like a password or token is kept, and nothing leaves this computer.
- **The left column remembers what you folded**, and each custom slot of "What the AIs are doing" can carry a short description.
- Windows: these were built and tested on macOS; on Windows only the automated tests ran.

## 日本語の概要
- **シートを別の AI ブランドへ移せます**:シートをあるブランドから別のブランドへ(例:Claude から Codex)移し、作業を続けられます。Touch ID で一度確認し、ウィンドウには切り替え内容がすべて書かれます。AIB はそれまでの会話の要約を新しいブランドの最初の一文に入力します。新しいブランドが起動しなければ、すべて元に戻します。
- **API キーのドル上限を上げるときは確認します**:上げるには Touch ID が必要で、ウィンドウに変更前後の上限が表示されます。下げるときは確認しません。
- **権限ページがシートに合わせてすぐ変わります**:シートが作業中のあいだ、スイッチはグレーになり押せません。手が空くと戻ります。
- **順番待ちのシートは「順番待ち」と表示**:左の列、「AI が今していること」、AI ページで、空きを待つシートを待機中ではなく順番待ちと表示します。
- **1 時間ごとのトークン使用量**:シート設定ウィンドウに、開いてからの 1 時間ごとのトークン使用量を描きます。
- **シート設定ウィンドウがシンプルに**:外に出ているボタンを減らし、残りは「その他」の中にまとめました。
- **ホストバーをプラグインページからすぐ切り替え**、再起動は不要です。
- **セカンドブレインのライブラリは実際にあるものだけを数えます**(アーカイブ済み、ライブラリ外、重複は数えません)。
- **Touch ID を表示できないとき**はフォームがそう伝え、何も変更しません。
- **質問と回答をペアで保存**(プレビュー):シートへの各質問を、そのシートの回答と組にして保存し、あとで探せます。パスワードやトークンに見えるものは保存せず、このコンピューターの外へは送りません。
- **左の列が折りたたみを覚えます**。「AI が今していること」のカスタム枠に短い説明を付けられます。
- Windows:上記は macOS でビルドと実機確認をしました。Windows では自動テストのみ実行しています。

## 한국어 요약
- **좌석을 다른 AI 브랜드로 옮길 수 있습니다**: 좌석을 한 브랜드에서 다른 브랜드로(예: Claude에서 Codex로) 옮겨 작업을 이어 갑니다. Touch ID로 한 번 확인하며, 창에 바뀌는 내용이 모두 적힙니다. AIB가 지금까지의 대화를 요약해 새 브랜드의 첫 문장에 입력합니다. 새 브랜드가 시작되지 않으면 모두 원래대로 되돌립니다.
- **API 키의 달러 한도를 올릴 때 먼저 묻습니다**: 올리려면 Touch ID가 필요하고, 창에 변경 전후 한도가 표시됩니다. 내릴 때는 묻지 않습니다.
- **권한 페이지가 좌석에 맞춰 바로 바뀝니다**: 좌석이 작업 중일 때는 스위치가 회색으로 바뀌어 누를 수 없고, 한가해지면 돌아옵니다.
- **대기 중인 좌석은 "대기 중"으로 표시**: 왼쪽 열, "AI가 하고 있는 일", AI 페이지에서 빈 자리를 기다리는 좌석을 유휴가 아니라 대기 중으로 표시합니다.
- **시간별 토큰 사용량**: 좌석 설정 창에 좌석을 연 뒤 시간별 토큰 사용량을 그립니다.
- **더 간단한 좌석 설정 창**: 밖에 나와 있는 버튼을 줄이고 나머지는 "더 보기" 안에 넣었습니다.
- **호스트 바를 플러그인 페이지에서 바로 켜고 끕니다**. 다시 시작할 필요가 없습니다.
- **세컨드 브레인 라이브러리는 실제로 있는 것만 셉니다**(보관됨, 라이브러리 밖, 중복은 세지 않습니다).
- **Touch ID를 띄울 수 없을 때** 양식이 그렇게 알려 주고 아무것도 바꾸지 않습니다.
- **질문과 답을 쌍으로 저장**(프리뷰): 좌석에 한 질문마다 그 좌석의 답과 짝지어 저장해 나중에 찾을 수 있습니다. 비밀번호나 토큰처럼 보이는 것은 저장하지 않으며, 이 컴퓨터 밖으로 보내지 않습니다.
- **왼쪽 열이 접은 항목을 기억합니다**. "AI가 하고 있는 일"의 사용자 칸에 짧은 설명을 붙일 수 있습니다.
- Windows: 위 내용은 macOS에서 빌드하고 실제로 확인했습니다. Windows에서는 자동 테스트만 실행했습니다.

## 支援平台
| 平台 | 檔案 |
|---|---|
| macOS(Apple 晶片 M1 以上) | `aibd-0.2.0-preview.22-aarch64-apple-darwin`、`aib-capture-0.2.0-preview.22-aarch64-apple-darwin`、`aib-drive-0.2.0-preview.22-aarch64-apple-darwin`、`aib-slice-0.2.0-preview.22-aarch64-apple-darwin` |
| Windows x64 | `aibd-0.2.0-preview.22-x86_64-pc-windows-msvc.exe`、`aib-drive-0.2.0-preview.22-x86_64-pc-windows-msvc.exe`、`aib-slice-0.2.0-preview.22-x86_64-pc-windows-msvc.exe`;另附 `aibd-starter-0.2.0-preview.22-x86_64-pc-windows-msvc.exe` 只供比對(它已內含在 aibd 裡，由 `aibd setup` 放好，不用另外下載) |

## 更新前先知道
- **已裝 preview.14 到 preview.21 之間任一版，要換到這一版**:資料庫格式與帳號簿(`book.json`)皆向下相容;關掉 `aibd` → 裝新版 → 再開即可。
- 關掉 `aibd` 時，正在跑的 AI 席位會一起停掉(資料留著)。
- **Mac 升級後若要使用 📸 截圖**:若非正式簽章版本，需在「系統設定 → 隱私權與安全性 → 螢幕與系統錄音」重新勾選 `aib-capture`。

## 安裝
已裝 preview 版的，照下面整段重貼一次就會換成新版。**換版後請把正在跑的 `aibd` 關掉再開。**

**macOS(終端機，整段貼上;`aibd` 與 `aib-capture` 要放在同一個資料夾)**
```sh
V=0.2.0-preview.22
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
set V=0.2.0-preview.22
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
