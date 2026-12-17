# aibd 0.2.0-preview.23(預覽版)

**這一版做了什麼**
- **指令用起來跟 CLI 一樣**:對話裡打 `/model` 會跳出清單，用上下鍵和 Enter 選;Claude 席換模型當場就換，不用重開。只有終端機能用的指令，會告訴你改按哪裡。
- **對話裡的表格、清單、引用都畫出來**,不再是一排直線和星號;動作名稱改成你的語言。
- **截圖可以標註**:截完直接放進對話，按「標註後送」可以畫框、圈、箭頭、號碼和馬賽克;點一下就選到，能改、搬、刪、復原。送出的是蓋好馬賽克的那張，原圖不會一起送出;密碼這類東西請直接裁掉，不要只靠馬賽克。沒打馬賽克的原圖還留在這台電腦的 AIB 資料夾裡，完全權限的 AI 讀得到，累積超過 200 張或 512 MB 才會自動清掉。
- **送出紀錄會數次數**:同一句只留一筆，寫送過幾次;送到第 6 次自動加進最愛，可以按「不要加」。
- **問答板寫誰答的**:席位、代號、模型和時間;幾秒不動會自動收起，時間可以改。換到這一版以前的舊題沒有這個資料。
- **主機列換新樣子**:每台一個坐墊，寫溫度、空間、開機多久與誰在用;讀不到就寫讀不到。大小、顏色和顯示項目可以設定。
- **佈景多了奶油底色**,也能自己配色、取名、存起來;淺色佈景不再有黑塊。
- **帳號額滿自動換**:先倒數 30 秒，可以現在就換或這次不換;換了哪個帳號會寫在那一席的對話裡。
- **換版後頁面會請你換到新畫面**;配對失效時整頁寫「重新配對」,打到一半的字會留下(看起來像密碼或權杖的那幾行不留，不像的照樣會留)。換到這一版的這一次，舊頁面還不會留字，請先把打到一半的字送出或複製。
- **左欄與空間**:按關閉立刻寫「停止中」,停好才寫「已停止」;空間面板寫幾秒前量的，可以現在重量。
- **少了「有幾行沒讀到」的誤報**,席位多的時候也比較不吃處理器。
- Windows:以上主要在 macOS 建置與實測;Windows 以自動測試為主。

## English Summary
- **Commands work as in the CLI**: type `/model` in a conversation and a list opens; choose with the arrow keys and Enter. A Claude seat changes model on the spot, without a restart. A command only a terminal can run tells you which button to use instead.
- **Tables, lists and quotes are drawn** in the conversation, and the names of the steps an AI takes are in your language.
- **Mark up a screenshot**: it goes straight into the conversation, and "mark up, then send" draws boxes, circles, arrows, numbers and mosaic. One click selects a shape to change, move, delete or undo. The picture sent is the one with the mosaic on it; the original is not sent along. Crop out things like passwords instead of relying on mosaic alone. The original without the mosaic stays in AIB's folder on this computer, where an AI with full access can read it; it is cleared only after more than 200 pictures or 512 MB have built up.
- **Sent history counts**: the same line is kept once with how many times you sent it; at the sixth time it joins your favourites, and you can refuse.
- **The Q&A board says who answered**: seat, code, model and time. It folds away after some seconds without use, and you choose how many. Questions from before this version do not carry this.
- **A new host bar**: one seat cushion a host, with heat, disk space, uptime and who is using it; what cannot be read says so. Size, colours and what is shown are yours to set.
- **A cream theme**, and themes of your own with a name; the light theme has no black blocks left.
- **Accounts change by themselves when one is full**: a 30-second countdown first, with "now" or "not this time"; the conversation says which account it moved to.
- **After an update the page asks you to move to the new screen.** When the pairing is lost the whole page says "pair again", and what you were typing is kept (lines that look like a password or token are not; one that does not look like it is kept). On the way to this version the old page does not keep it yet: send or copy what you are typing first.
- **Left column and disk space**: closing a seat says "stopping" at once and "stopped" when it has; the disk space panel says how old its numbers are and can measure again.
- **Fewer false "some lines were not read" notices**, and less processor use with many seats.
- Windows: these were mainly built and tested on macOS; on Windows mostly the automated tests ran.
- **Windows, after every update**: the page has to be paired again once, and every AI seat is stopped; start them again one by one on the page. Conversations and data are kept.

## 日本語の概要
- **コマンドが CLI と同じように使えます**:会話で `/model` と打つと一覧が開き、矢印キーと Enter で選べます。Claude のシートは再起動なしでその場でモデルが変わります。ターミナルでしか使えないコマンドは、代わりに押すボタンを案内します。
- **会話の中の表・リスト・引用を描画します**。AI の動作名もあなたの言語で表示します。
- **スクリーンショットに書き込めます**:撮るとそのまま会話に入り、枠、丸、矢印、番号、モザイクを描いて送れます。クリックひとつで図形を選び、変更、移動、削除、取り消しができます。送るのはモザイクをかけた画像で、元の画像は一緒に送りません。パスワードなどはモザイクだけに頼らず、切り取ってください。モザイクのない元の画像はこのパソコンの AIB のフォルダに残り、フルアクセスの AI は読めます。200 枚または 512 MB を超えるまで自動では消えません。
- **送信履歴が回数を数えます**:同じ文は 1 件にまとめて回数を表示し、6 回目で自動的にお気に入りに入ります(断れます)。
- **Q&A ボードに誰が答えたかを表示**:シート、コード、モデル、時刻。数秒使わないと自動で閉じ、秒数は変えられます。この版より前の質問にはこの情報がありません。
- **ホストバーが新しくなりました**:ホストごとに座席ひとつ、温度、空き容量、稼働時間、使用中のシートを表示します。読めないものは読めないと書きます。大きさ、色、表示項目を設定できます。
- **クリーム色のテーマ**を追加し、自分で配色して名前を付けて保存できます。明るいテーマの黒い部分をなくしました。
- **アカウントが上限に達すると自動で切り替わります**:先に 30 秒のカウントダウンがあり、「今すぐ」か「今回はしない」を選べます。どのアカウントに変わったかは会話に残ります。
- **更新後、ページが新しい画面への切り替えを案内します**。ペアリングが切れたときは画面全体で「もう一度ペアリング」と表示し、入力途中の文字は残します(パスワードやトークンに見える行は残しませんが、そう見えないものは残ります)。この版への更新のときだけは、古いページがまだ文字を残せないので、先に送信するかコピーしてください。
- **左の列と空き容量**:閉じるとすぐ「停止中」、止まったら「停止しました」と表示します。空き容量は何秒前の値かを示し、測り直せます。
- **「読めなかった行があります」の誤表示を減らし**、シートが多いときの CPU 使用も減らしました。
- Windows:上記は主に macOS でビルドと実機確認をしました。Windows では主に自動テストを実行しています。
- **Windows では更新のたびに**:ページをもう一度ペアリングする必要があり、AI のシートはすべて止まっています。ページで一つずつ開き直してください。会話とデータは残ります。

## 한국어 요약
- **명령을 CLI처럼 쓸 수 있습니다**: 대화에서 `/model`을 입력하면 목록이 열리고 화살표 키와 Enter로 고릅니다. Claude 좌석은 다시 시작하지 않고 바로 모델이 바뀝니다. 터미널에서만 되는 명령은 대신 누를 버튼을 알려 줍니다.
- **대화 속 표, 목록, 인용을 그려 줍니다**. AI가 하는 동작의 이름도 사용자의 언어로 보입니다.
- **스크린샷에 표시할 수 있습니다**: 찍으면 바로 대화에 들어가고, 상자, 원, 화살표, 번호, 모자이크를 그려 보낼 수 있습니다. 한 번 클릭하면 도형이 선택되어 수정, 이동, 삭제, 실행 취소를 할 수 있습니다. 보내는 것은 모자이크를 씌운 그림이며 원본은 함께 보내지 않습니다. 비밀번호 같은 것은 모자이크에만 맡기지 말고 잘라 내세요. 모자이크가 없는 원본은 이 컴퓨터의 AIB 폴더에 남아 있고, 전체 권한을 가진 AI는 읽을 수 있습니다. 200장 또는 512 MB를 넘어야 자동으로 지워집니다.
- **보낸 기록이 횟수를 셉니다**: 같은 문장은 하나로 두고 보낸 횟수를 적으며, 여섯 번째에 즐겨찾기에 자동으로 들어갑니다(거절할 수 있습니다).
- **질문과 답 보드에 누가 답했는지 나옵니다**: 좌석, 코드, 모델, 시간. 몇 초 동안 쓰지 않으면 저절로 접히며 시간은 바꿀 수 있습니다. 이 버전 이전의 질문에는 이 정보가 없습니다.
- **새 호스트 바**: 호스트마다 좌석 하나에 온도, 남은 공간, 켜진 시간, 누가 쓰는지를 보여 줍니다. 읽지 못한 것은 읽지 못했다고 적습니다. 크기, 색, 표시 항목을 정할 수 있습니다.
- **크림색 테마**가 생겼고, 직접 색을 정해 이름을 붙여 저장할 수 있습니다. 밝은 테마의 검은 부분을 없앴습니다.
- **계정이 한도에 차면 자동으로 바꿉니다**: 먼저 30초를 세며 "지금" 또는 "이번에는 안 함"을 고를 수 있습니다. 어느 계정으로 바뀌었는지 대화에 남습니다.
- **업데이트 뒤 페이지가 새 화면으로 옮기도록 안내합니다**. 페어링이 끊기면 화면 전체에 "다시 페어링"이 나오고 입력하던 글은 남습니다(비밀번호나 토큰처럼 보이는 줄은 남기지 않지만, 그렇게 보이지 않는 것은 남습니다). 이번 버전으로 올 때만은 이전 페이지가 아직 글을 남기지 못하므로 먼저 보내거나 복사해 두세요.
- **왼쪽 열과 남은 공간**: 닫으면 바로 "중지 중", 멈추면 "중지됨"으로 나옵니다. 남은 공간은 몇 초 전에 잰 값인지 보여 주고 다시 잴 수 있습니다.
- **"읽지 못한 줄이 있습니다"라는 잘못된 알림이 줄었고**, 좌석이 많을 때 CPU도 덜 씁니다.
- Windows: 위 내용은 주로 macOS에서 빌드하고 실제로 확인했습니다. Windows에서는 주로 자동 테스트를 실행했습니다.
- **Windows에서는 업데이트할 때마다**: 페이지를 한 번 다시 페어링해야 하고, AI 좌석은 모두 멈춰 있습니다. 페이지에서 하나씩 다시 열어 주세요. 대화와 데이터는 그대로 남습니다.

## 支援平台
| 平台 | 檔案 |
|---|---|
| macOS(Apple 晶片 M1 以上) | `aibd-0.2.0-preview.23-aarch64-apple-darwin`、`aib-capture-0.2.0-preview.23-aarch64-apple-darwin`、`aib-drive-0.2.0-preview.23-aarch64-apple-darwin`、`aib-slice-0.2.0-preview.23-aarch64-apple-darwin` |
| Windows x64 | `aibd-0.2.0-preview.23-x86_64-pc-windows-msvc.exe`、`aib-drive-0.2.0-preview.23-x86_64-pc-windows-msvc.exe`、`aib-slice-0.2.0-preview.23-x86_64-pc-windows-msvc.exe`;另附 `aibd-starter-0.2.0-preview.23-x86_64-pc-windows-msvc.exe` 只供比對(它已內含在 aibd 裡，由 `aibd setup` 放好，不用另外下載) |

## 更新前先知道
- **已裝 preview.14 到 preview.22 之間任一版，要換到這一版**:資料庫格式與帳號簿(`book.json`)皆向下相容;關掉 `aibd` → 裝新版 → 再開即可。
- 關掉 `aibd` 時，正在跑的 AI 席位會一起停掉(資料留著)。
- **Windows**:每次更新後，頁面要重新配對一次;AI 席位都會是停著的，要在頁面上一位一位開回來。對話和資料都留著。
- **Mac 升級後若要使用 📸 截圖**:若非正式簽章版本，需在「系統設定 → 隱私權與安全性 → 螢幕與系統錄音」重新勾選 `aib-capture`。

## 安裝
已裝 preview 版的，照下面整段重貼一次就會換成新版。**換版後請把正在跑的 `aibd` 關掉再開。**

**macOS(終端機，整段貼上;`aibd` 與 `aib-capture` 要放在同一個資料夾)**
```sh
V=0.2.0-preview.23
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
set V=0.2.0-preview.23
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
