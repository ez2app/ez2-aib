# aibd 0.2.0-preview.24(預覽版)

**這一版做了什麼**
- **看得出 AI 把訊息傳給了哪一位**:對話裡「傳訊息給」那一列，滑鼠移到名字上就會寫出對方的角色和用的 AI 模型;點 AI 的標誌，就打開那一位自己的對話。
- **修好會送錯對象的漏洞**:從對話裡的按鈕打開某一位後，接著打的字有時會送給全部人，現在只送給那一位。
- **附件一次最多 8 個**(圖、長文、檔案合計),可以在「設定」的「附件上限」改成 1 到 12 個。放超過時會告訴你幾個沒放進來，也可以當場改。
- **這裡不能用的指令列成灰色**:例如打 `/login`,會告訴你改用左下的「AI 登入」;送出後那一行也有按鈕帶你過去。
- **打到一半的字會自動暫存**:停下 3 秒就存，秒數可以在「設定」的「草稿暫存」改;重新整理後會放回來。只存在這個分頁，關掉分頁就沒了;看起來像密碼的那幾行不存。
- **送不出去時，字和圖會留著或放回輸入框**,不用重打。如果是連線中斷，對方有可能其實已經收到，重送前先看一下對話。
- **AI 看了哪張圖，你也能看**:AI 讀共用資料夾裡的圖時，那一列有「看這張圖」。看到的是這個檔現在的樣子。
- **直接打 `/clear` 也能用**(Claude 席):AIB 會用這位 AI 剛寫好的交接單清空，再開新的一段。沒有交接單、寫好超過 30 分鐘、或寫好後又做了別的事，就不會清，並告訴你要先做什麼;需要你本人確認的席，請按「交接並清空」。
- **帳號額滿自動換，會先等手上的工作**:要先在「外掛」打開「多帳號接力」，並登入第二個帳號。AI 還有背景工作在跑時先不換，通常最多等 30 分鐘(它又做了新的事，就重新算);等滿了才倒數 30 秒，畫面會寫換的時候會停掉什麼，你可以按「這次不換」。讀不到它在做什麼時，AIB 先不換。限制:AI 自己開始的回合進行中，AIB 看不出它在忙，換帳號時可能中斷那一回合;換過去之後會接著做。
- **花費上限的確認窗現在會寫明是哪一家**:改大、取消上限、或把本月累計歸零前都會先問，也寫哪個帳號、從多少改成多少;你本人確認後才會改。
- Windows:以上主要在 macOS 建置與實測;Windows 以自動測試為主。

## English Summary
- **You can see which AI another AI wrote to**: in a "Message" line of the conversation, point at the name to see that AI's role and model; click the logo to open its own conversation.
- **Fixed: a message could go to the wrong place.** After opening one AI from a button in the conversation, what you typed next could go to everyone; now it goes to that AI only.
- **Up to 8 attachments at a time** (pictures, long texts and files together). Change it to any number from 1 to 12 in Settings, "Attachment limit". If you add too many, the page says how many were left out and lets you change the limit there.
- **Commands that do not work here are grey**: type `/login`, for example, and the list points you to "AI sign-in" at the lower left. If you send it, the line has a button that takes you there.
- **What you are typing is kept for you**: it is saved when you stop for 3 seconds (change how long in Settings, "Draft keeping") and put back after a reload. It is kept in this tab only and is gone when the tab closes; lines that look like a password are not kept.
- **When a message cannot be sent, the text and pictures stay in the box or are put back there.** If the connection dropped, the message may have arrived all the same: look at the conversation before sending it again.
- **See the picture the AI looked at**: when an AI reads a picture in the shared folder, that line has "View this picture". It shows the file as it is now.
- **Typing `/clear` works** (Claude seats): AIB clears the conversation with the handoff note the AI has just written and starts a new one. With no note, one more than 30 minutes old, or one the AI did more work after, nothing is cleared and the page says what to do first. For a seat that needs your own confirmation, press "Hand off and clear".
- **When an account is full, the change waits for work under way**: first turn on "Multi-account relay" under "Plugins" and sign in to a second account. While an AI still has work running in the background it is not moved, usually for up to 30 minutes (counted again if it does something new). When that time is up, a 30-second countdown says what will be stopped, and you can press "Not this time". While AIB cannot read what an AI is doing, it does not move it. A limit: AIB cannot see that an AI is busy during a turn the AI started by itself, so the change may interrupt that turn; the AI carries on after the change.
- **The window that confirms a spending limit now names the vendor.** It asks before a limit is raised or removed, or this month's total is set back to zero, and shows the account and the limit before and after; nothing changes until you confirm it yourself.
- Windows: these were mainly built and tested on macOS; on Windows mostly the automated tests ran.
- **Windows, after every update**: the page has to be paired again once, and every AI seat is stopped; start them again one by one on the page. Conversations and data are kept.

## 日本語の概要
- **AI がどの AI にメッセージを送ったかが分かります**:会話の中のメッセージ送信の行で、名前にマウスを合わせると相手の役割とモデルが出ます。ロゴを押すと、その AI との会話が開きます。
- **送り先を間違える不具合を直しました**:会話の中のボタンで一つの AI を開いたあと、続けて入力した文が全員に送られることがありました。今はその AI だけに送ります。
- **添付は一度に 8 個まで**(画像、長文、ファイルの合計)。「設定」の「添付の上限」で 1 から 12 までの数に変えられます。多すぎたときは入らなかった数を表示し、その場で上限を変えられます。
- **ここで使えないコマンドは灰色で表示します**:たとえば `/login` と打つと、左下の「AI ログイン」を使うよう案内します。送信した場合も、その行のボタンで移動できます。
- **入力途中の文を自動で一時保存します**:3 秒手を止めると保存し(秒数は「設定」の「下書きの一時保存」で変えられます)、再読み込みのあとに戻します。保存先はこのタブだけで、タブを閉じると消えます。パスワードに見える行は保存しません。
- **送れなかったときは、文と画像が入力欄に残るか、入力欄に戻ります。** 接続が切れた場合は、実際には届いていることもあります。もう一度送る前に会話を確かめてください。
- **AI が見た画像を、あなたも見られます**:AI が共有フォルダの画像を読むと、その行に「この画像を見る」が出ます。表示されるのは、そのファイルの今の内容です。
- **`/clear` と打つだけでも使えます**(Claude の席):AI が書いたばかりの引き継ぎメモを使って会話をクリアし、新しい会話を始めます。メモがない、書いてから 30 分を超えている、または書いたあとに別の作業をしたときはクリアせず、先に何をすればよいかを表示します。本人の確認が必要な席では「引き継いでクリア」を押してください。
- **アカウントが上限に達したときの自動切り替えは、作業中なら先に待ちます**:先に「プラグイン」で「複数アカウントのリレー」をオンにし、二つ目のアカウントにログインしてください。AI の作業がバックグラウンドで動いている間は、通常は最大 30 分切り替えません(新しい作業をすると数え直します)。その時間が過ぎると 30 秒のカウントダウンで、止まるものを表示します。「今回は切り替えない」も選べます。作業の状態を読めない間は切り替えません。制限:AI が自分で始めた処理の間は、AIB には作業中だと分からないため、切り替えでその処理が中断されることがあります。切り替えたあとは続きから作業します。
- **利用額の上限の確認画面に、会社名も出るようになりました**:上限を上げるとき、なくすとき、今月の累計をゼロに戻すときに確認し、アカウントと変更前後の上限も表示します。本人が確認するまで変わりません。
- Windows:上記は主に macOS でビルドと実機確認をしました。Windows では主に自動テストを実行しています。
- **Windows では更新のたびに**:ページをもう一度ペアリングする必要があり、AI の席はすべて止まっています。ページで一つずつ開き直してください。会話とデータは残ります。

## 한국어 요약
- **AI가 어느 AI에게 메시지를 보냈는지 보입니다**: 대화 속 메시지 보내기 줄에서 이름에 마우스를 올리면 상대의 역할과 모델이 나옵니다. 로고를 누르면 그 AI와의 대화가 열립니다.
- **엉뚱한 곳으로 보내지던 문제를 고쳤습니다**: 대화 속 버튼으로 한 AI를 연 뒤 이어서 입력한 글이 모두에게 보내질 수 있었습니다. 이제 그 AI에게만 보냅니다.
- **첨부는 한 번에 8개까지**(그림, 긴 글, 파일 합계). "설정"의 "첨부 한도"에서 1개부터 12개까지 바꿀 수 있습니다. 너무 많이 넣으면 몇 개가 빠졌는지 알려 주고, 그 자리에서 한도를 바꿀 수 있습니다.
- **여기서 쓸 수 없는 명령은 회색으로 나옵니다**: 예를 들어 `/login`을 입력하면 왼쪽 아래의 "AI 로그인"을 쓰라고 알려 줍니다. 보낸 뒤에도 그 줄의 버튼으로 바로 갈 수 있습니다.
- **입력하던 글을 자동으로 임시 저장합니다**: 3초 동안 멈추면 저장하고(시간은 "설정"의 "초안 임시 저장"에서 바꿀 수 있습니다) 새로 고친 뒤 되돌려 놓습니다. 이 탭에만 저장되며 탭을 닫으면 사라집니다. 비밀번호처럼 보이는 줄은 저장하지 않습니다.
- **보내지 못하면 글과 그림이 입력란에 남거나 입력란으로 돌아옵니다.** 연결이 끊긴 경우에는 실제로 도착했을 수도 있으니, 다시 보내기 전에 대화를 확인하세요.
- **AI가 본 그림을 함께 볼 수 있습니다**: AI가 공유 폴더의 그림을 읽으면 그 줄에 "이 그림 보기"가 나옵니다. 보이는 것은 그 파일의 지금 모습입니다.
- **`/clear`를 바로 입력해도 됩니다**(Claude 자리): AI가 방금 쓴 인계 메모로 대화를 비우고 새 대화를 시작합니다. 메모가 없거나, 쓴 지 30분이 넘었거나, 쓴 뒤에 다른 작업을 했으면 비우지 않고 먼저 무엇을 해야 하는지 알려 줍니다. 본인 확인이 필요한 자리에서는 "인계 후 비우기"를 누르세요.
- **계정이 한도에 차서 자동으로 바꿀 때, 하던 작업을 먼저 기다립니다**: 먼저 "플러그인"에서 "다중 계정 릴레이"를 켜고 두 번째 계정에 로그인하세요. AI의 백그라운드 작업이 돌고 있으면 보통 최대 30분 동안 바꾸지 않습니다(새 작업을 하면 다시 셉니다). 그 시간이 다 되면 30초를 세며 무엇이 멈추는지 보여 주고, "이번엔 전환 안 함"을 누를 수 있습니다. 작업 상태를 읽을 수 없는 동안에는 바꾸지 않습니다. 한계: AI가 스스로 시작한 작업 중에는 AIB가 바쁜지 알 수 없어, 계정을 바꿀 때 그 작업이 중단될 수 있습니다. 바꾼 뒤에는 이어서 작업합니다.
- **지출 한도 확인 창에 이제 어느 회사인지도 나옵니다**: 한도를 올리거나 없앨 때, 이번 달 누계를 0으로 되돌릴 때 먼저 묻고, 계정과 바꾸기 전후의 한도도 보여 줍니다. 본인이 확인해야 바뀝니다.
- Windows: 위 내용은 주로 macOS에서 빌드하고 실제로 확인했습니다. Windows에서는 주로 자동 테스트를 실행했습니다.
- **Windows에서는 업데이트할 때마다**: 페이지를 한 번 다시 페어링해야 하고, AI 자리는 모두 멈춰 있습니다. 페이지에서 하나씩 다시 열어 주세요. 대화와 데이터는 그대로 남습니다.

## 支援平台
| 平台 | 檔案 |
|---|---|
| macOS(Apple 晶片 M1 以上) | `aibd-0.2.0-preview.24-aarch64-apple-darwin`、`aib-capture-0.2.0-preview.24-aarch64-apple-darwin`、`aib-drive-0.2.0-preview.24-aarch64-apple-darwin`、`aib-slice-0.2.0-preview.24-aarch64-apple-darwin` |
| Windows x64 | `aibd-0.2.0-preview.24-x86_64-pc-windows-msvc.exe`、`aib-drive-0.2.0-preview.24-x86_64-pc-windows-msvc.exe`、`aib-slice-0.2.0-preview.24-x86_64-pc-windows-msvc.exe`;另附 `aibd-starter-0.2.0-preview.24-x86_64-pc-windows-msvc.exe` 只供比對(它已內含在 aibd 裡，由 `aibd setup` 放好，不用另外下載) |

## 更新前先知道
- **已裝 preview.14 到 preview.23 之間任一版，要換到這一版**:新版讀得懂舊版的資料庫與帳號簿(`book.json`),關掉 `aibd` → 裝新版 → 再開即可。換過之後不保證能退回舊版。
- 關掉 `aibd` 時，正在跑的 AI 席位會一起停掉(資料留著)。
- **Windows**:每次更新後，頁面要重新配對一次;AI 席位都會是停著的，要在頁面上一位一位開回來。對話和資料都留著。
- **Mac 升級後若要使用 📸 截圖**:若非正式簽章版本，需在「系統設定 → 隱私權與安全性 → 螢幕與系統錄音」重新勾選 `aib-capture`。

## 安裝
已裝 preview 版的，照下面整段重貼一次就會換成新版。**換版後請把正在跑的 `aibd` 關掉再開。**

**macOS(終端機，整段貼上;`aibd` 與 `aib-capture` 要放在同一個資料夾)**
```sh
V=0.2.0-preview.24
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
set V=0.2.0-preview.24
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
