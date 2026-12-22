# aibd 0.2.0-preview.27(預覽版)

**這一版做了什麼**
- **帳號到上限會自己接手**:打開「多帳號接力」後，一席用的帳號到上限、付款被拒或登入失效時，會自動換到**同一品牌**的下一個帳號接著做。閒著的席會先倒數 30 秒，可以按「這次不換」。以前認不得的錯誤(例如付款逾期)現在也認得。
- **可以手動「現在就換」**:在一席的「用哪一組算力」選好帳號，按「現在就換」，本人驗證的窗會先列出要停掉什麼，你確認了才停。佔著測試機、或看不出它在做什麼時不會停它。
- **API Key 有設上限才會自動用**:沒設上限的 Key 不會被自動選到;你自己把它排在某一席的第一位才會用，驗證窗會寫明花費沒有上限。
- **沒開「多帳號接力」時只用主帳號**:選帳號、排順序會變灰並寫明原因，以前存的都留著;正在用別組的席不會被停，下次重開才回主帳號，對話帶過去。
- **帳號順序可以用拖的**:左下「AI 登入」清單和每一席的「用哪一組算力」都能拖曳(鍵盤用「往前」「往後」),每一列有 5 小時和每週用量的格子;沒讀到就寫「沒量過」。這兩處的品牌改用 LOGO，滑過去會跳出名稱。
- Windows:以上以自動測試為主，還沒有實機試過。

## English Summary
- **A seat goes on by itself when its account is used up**: with "Multi-account relay" on, a seat whose account hits its limit, has a payment refused or is signed out moves to the next account **of the same brand**. An idle seat shows a 30-second countdown first, which you can stop. Errors it did not know before, such as a past-due payment, are now recognised.
- **"Switch now"**: choose an account under a seat's compute source and press "Switch now"; the owner check lists what will be stopped, and nothing stops before you confirm. A seat that holds a test machine, or whose work cannot be read, is not stopped.
- **An API key is used automatically only with a cap**: a key with none is used only when you put it first for one seat, and the owner check says its spending has no limit.
- **With relay off only the main account is used**: choosing and ordering are greyed out with the reason, and what you saved is kept. A seat on another account is not stopped; it goes back to the main one at its next restart, with its conversation.
- **Drag to reorder**: in the AI sign-in list and in each seat's compute source, with 5-hour and weekly usage cells on each row ("not measured" when nothing was read). Brands show as logos there, with the name on hover.
- Windows: covered by automated tests only so far.
- **Windows, after every update**: the page has to be paired again once, and every AI seat is stopped; start them again one by one on the page. Conversations and data are kept.

## 日本語の概要
- **アカウントが上限に達しても自動で続きます**:「アカウントリレー」がオンのとき、上限・支払い拒否・ログイン無効になった席は、**同じブランド**の次のアカウントで続けます。待機中の席は先に 30 秒のカウントダウンを出し、その間に止められます。支払い期限切れなど、これまで分からなかったエラーも認識します。
- **「今すぐ切り替える」**:席の計算リソースでアカウントを選んで押すと、本人確認の画面に止めるものが表示され、確認するまで何も止まりません。テスト機を使用中の席や、作業が読み取れない席は止めません。
- **API キーは上限があるときだけ自動で使います**:上限のないキーは、ある席の先頭に自分で置いたときだけ使い、費用に上限がないことを確認画面に表示します。
- **リレーがオフのときはメインアカウントだけを使います**:選択と並べ替えは理由つきで灰色になり、保存した内容は残ります。別のアカウントの席は止めず、次の再起動で会話ごとメインに戻ります。
- **ドラッグで並べ替え**:AI ログインの一覧と各席の計算リソースで使えます。各行に 5 時間と週の使用量が出ます。ブランドはロゴで表示し、マウスを乗せると名前が出ます。
- Windows:今のところ自動テストのみです。
- **Windows では更新のたびに**:ページをもう一度ペアリングする必要があり、AI の席はすべて止まっています。ページで一つずつ開き直してください。会話とデータは残ります。

## 한국어 요약
- **계정이 한도에 이르러도 스스로 이어 갑니다**: 「계정 릴레이」를 켜면 한도, 결제 거절, 로그인 무효가 된 자리가 **같은 브랜드**의 다음 계정으로 이어 갑니다. 쉬고 있는 자리는 먼저 30초 카운트다운을 보여 주며, 그동안 멈출 수 있습니다. 결제 연체처럼 전에는 몰랐던 오류도 알아봅니다.
- **「지금 전환」**: 자리의 컴퓨팅 소스에서 계정을 고르고 누르면 본인 확인 창이 멈출 일을 먼저 보여 주며, 확인하기 전에는 아무것도 멈추지 않습니다. 테스트 기기를 쓰는 자리나 작업을 읽을 수 없는 자리는 멈추지 않습니다.
- **API 키는 한도가 있을 때만 자동으로 씁니다**: 한도가 없는 키는 직접 어떤 자리의 첫 번째로 둘 때만 쓰며, 확인 창에 지출 한도가 없다고 나옵니다.
- **릴레이가 꺼져 있으면 기본 계정만 씁니다**: 선택과 순서는 이유와 함께 회색이 되고 저장한 내용은 남습니다. 다른 계정의 자리는 멈추지 않고 다음에 다시 열 때 대화와 함께 기본 계정으로 돌아갑니다.
- **끌어서 순서 바꾸기**: AI 로그인 목록과 각 자리의 컴퓨팅 소스에서 쓸 수 있고, 줄마다 5시간과 주간 사용량 칸이 있습니다. 브랜드는 로고로 보이고 마우스를 올리면 이름이 나옵니다.
- Windows: 아직 자동 테스트만 했습니다.
- **Windows에서는 업데이트할 때마다**: 페이지를 한 번 다시 페어링해야 하고, AI 자리는 모두 멈춰 있습니다. 페이지에서 하나씩 다시 열어 주세요. 대화와 데이터는 그대로 남습니다.

## 支援平台
| 平台 | 檔案 |
|---|---|
| macOS(Apple 晶片 M1 以上) | `aibd-0.2.0-preview.27-aarch64-apple-darwin`、`aib-capture-0.2.0-preview.27-aarch64-apple-darwin`、`aib-drive-0.2.0-preview.27-aarch64-apple-darwin`、`aib-slice-0.2.0-preview.27-aarch64-apple-darwin` |
| Windows x64 | `aibd-0.2.0-preview.27-x86_64-pc-windows-msvc.exe`、`aib-drive-0.2.0-preview.27-x86_64-pc-windows-msvc.exe`、`aib-slice-0.2.0-preview.27-x86_64-pc-windows-msvc.exe`;另附 `aibd-starter-0.2.0-preview.27-x86_64-pc-windows-msvc.exe` 只供比對(它已內含在 aibd 裡，由 `aibd setup` 放好，不用另外下載) |

## 更新前先知道
- **從 preview.26 換到這一版**:資料庫沒有變動，關掉 `aibd` → 裝新版 → 再開即可。
- **想退回 preview.26**:放回舊檔即可，資料庫不用還原。舊版會把沒設上限的 API Key 也自動拿來用，退回前請先替 Key 設上限或按「緊急停用」。
- **Claude 的席回到主帳號時**:會把這一席自己的對話寫進你的 Claude 資料夾(`~/.claude`),原本那份舊的留在旁邊(檔名多了 `.old-`),不會刪掉。其他品牌換帳號會開一段新的對話。
- 關掉 `aibd` 時，正在跑的 AI 席位會一起停掉(資料留著)。
- **Windows**:每次更新後，頁面要重新配對一次;AI 席位都會是停著的，要在頁面上一位一位開回來。對話和資料都留著。
- **Mac 升級後若要使用 📸 截圖**:若非正式簽章版本，需在「系統設定 → 隱私權與安全性 → 螢幕與系統錄音」重新勾選 `aib-capture`。

## 安裝
已裝 preview 版的，照下面整段重貼一次就會換成新版。**換版後請把正在跑的 `aibd` 關掉再開。**

**macOS(終端機，整段貼上;`aibd` 與 `aib-capture` 要放在同一個資料夾)**
```sh
V=0.2.0-preview.27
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
set V=0.2.0-preview.27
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
