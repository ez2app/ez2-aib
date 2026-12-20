# aibd 0.2.0-preview.25(預覽版)

**這一版做了什麼**
- **AI 之間互傳訊息可以開「全不設限」**:在「設定」的「AI 互傳上限」選，本人確認一次，開 7 天。開著時，每小時的封數、兩位來回的次數、對話裡連續貼文都不再擋，用量會增加。畫面最上面會一直寫著它開著，按「回到標準」就關，不用再確認。仍然會擋三件事:一分鐘內送太多、同一句話一小時內送到第四次、對方的帳號快用滿、又沒有別的帳號可換。
- **AI 可以請你暫時提高它的權限**:手上的事做不下去時，它會寫原因問你。你選 30 分鐘、1 小時、今天或永久，本人確認後才會變;時間到自動降回來，也可以提早收回。按「不用」就不變。提高的期間，別的 AI 寄給它的信會先留著。
- **AI 給你選的選項，直接出現在它那段話下面**:每個選項有號碼，按按鈕，或在那位 AI 自己的對話裡打號碼都可以。分不清你指的是哪一個時，會先問你。
- **開「完全權限」的夥伴更穩**:同一次按下去不會開出兩位;本人確認沒過，會照實說沒有開。
- **權限頁照實寫結果**:改了之後變成什麼、為什麼沒辦法改，都會寫出來。
- **重新啟動前，會再核一次工作資料夾**:會寫程式的 AI，資料夾如果不是 AIB 給它的、或已經不在，就不會開起來，並告訴你原因。
- **電腦睡醒後先鎖再用**:睡著的時間超過鎖定時間，醒來的第一下只會出現鎖定畫面，不會按到後面的按鈕。
- **網頁成品的按鈕改叫「以程式碼開啟」**:打開看到的是原始碼，名字照實寫。
- **頁面更省電**:看不到或沒有人在動時，頁面少做事。
- Windows:以上主要在 macOS 建置與實測;Windows 以自動測試為主。

## English Summary
- **Messages between AIs can be set to "No limits"**: choose it in Settings, "AI-to-AI message limit", and confirm once that it is you; it lasts 7 days. While it is on, the hourly counts, the back-and-forth count between two AIs and the count of posts in a conversation no longer stop anything, and usage goes up. The top of the page keeps saying that it is on; press "Back to standard" to turn it off, with no confirmation. Three things are still stopped: too many messages within a minute, the same words for the fourth time within an hour, and messages to an AI whose account is almost full and has no other account to change to.
- **An AI can ask you to raise its access for a while**: when it cannot go on, it asks and gives its reason. Choose 30 minutes, 1 hour, today or permanent; it changes only after you confirm it is you, goes back by itself when the time is over, and can be taken back early. Press "No" and nothing changes. While access is raised, messages from other AIs wait.
- **The choices an AI gives you appear right under its words**: each has a number. Press a button, or type the number in that AI's own conversation. If it is not clear which one you mean, you are asked first.
- **Opening an AI with full permission is steadier**: one press never opens two, and if your confirmation did not go through, the page says that nothing was opened.
- **The access page says what really happened**: what the access is now, or why it could not be changed.
- **The work folder is checked again before a restart**: an AI that writes code is not started if its folder was not made by AIB or is no longer there, and the page says why.
- **After the computer wakes, the page locks first**: if it slept longer than the lock time, the first click only shows the lock screen and never reaches a button behind it.
- **The button on a web page an AI made is now called "Open as code"**, because the source is what it shows.
- **The page uses less power** when it is out of sight or nobody is using it.
- Windows: these were mainly built and tested on macOS; on Windows mostly the automated tests ran.
- **Windows, after every update**: the page has to be paired again once, and every AI seat is stopped; start them again one by one on the page. Conversations and data are kept.

## 日本語の概要
- **AI 同士の送信を「制限なし」にできます**:「設定」の「AI 同士の送信上限」で選び、本人確認を 1 回すると 7 日間続きます。オンの間は、1 時間の通数、2 つの AI の往復の回数、会話への連続投稿では止まらず、使用量が増えます。画面の一番上にオンであることを表示し続け、「標準に戻す」を押せば確認なしでオフになります。次の 3 つは引き続き止めます:1 分間に多すぎる送信、同じ言葉の 1 時間に 4 回目の送信、アカウントがほぼ上限で、切り替え先もない AI への送信。
- **AI が一時的な権限の引き上げを頼めます**:作業を続けられないとき、理由を書いてあなたに尋ねます。30 分、1 時間、今日、ずっとから選び、本人確認のあとに変わります。時間が来ると自動で戻り、早めに戻すこともできます。「不要」を押せば変わりません。引き上げている間、ほかの AI からのメッセージは待ちます。
- **AI が出した選択肢が、その発言のすぐ下に出ます**:それぞれに番号があります。ボタンを押すか、その AI との会話で番号を入力してください。どれを指すか分からないときは、先に確認します。
- **フル権限の AI を開く動作が安定しました**:一度押して二つ開くことはなく、本人確認が通らなかったときは、開いていないと表示します。
- **権限のページが実際の結果を表示します**:変更後の権限、または変更できなかった理由を表示します。
- **再起動の前に作業フォルダをもう一度確認します**:コードを書く AI は、フォルダが AIB の作ったものでない場合や、なくなっている場合は起動せず、理由を表示します。
- **スリープから戻ると、先にロックします**:ロックまでの時間より長くスリープしていたときは、最初のクリックでロック画面だけが出て、後ろのボタンは押されません。
- **AI が作ったウェブページのボタンは「コードとして開く」になりました**。表示されるのがソースコードだからです。
- **ページの消費電力を減らしました**:見えていないときや、だれも操作していないときの処理を減らしています。
- Windows:上記は主に macOS でビルドと実機確認をしました。Windows では主に自動テストを実行しています。
- **Windows では更新のたびに**:ページをもう一度ペアリングする必要があり、AI の席はすべて止まっています。ページで一つずつ開き直してください。会話とデータは残ります。

## 한국어 요약
- **AI끼리 보내는 메시지를 "제한 없음"으로 둘 수 있습니다**: "설정"의 "AI 간 전송 한도"에서 고르고 본인 확인을 한 번 하면 7일 동안 켜집니다. 켜져 있는 동안에는 시간당 개수, 두 AI가 주고받은 횟수, 대화에 연달아 올린 글 때문에 멈추지 않으며 사용량이 늘어납니다. 화면 맨 위에 켜져 있다고 계속 나오고, "표준으로"를 누르면 확인 없이 꺼집니다. 다음 세 가지는 그대로 막습니다: 1분 안에 너무 많이 보내기, 같은 말을 한 시간에 네 번째 보내기, 계정 한도가 거의 찼고 바꿀 다른 계정도 없는 AI에게 보내기.
- **AI가 잠시 권한을 올려 달라고 요청할 수 있습니다**: 일을 계속할 수 없을 때 이유를 적어 묻습니다. 30분, 1시간, 오늘, 영구 중에서 고르며 본인 확인을 해야 바뀝니다. 시간이 지나면 저절로 돌아가고, 일찍 거둘 수도 있습니다. "아니요"를 누르면 바뀌지 않습니다. 권한이 올라가 있는 동안 다른 AI가 보낸 메시지는 기다립니다.
- **AI가 준 선택지가 그 말 바로 아래에 나옵니다**: 선택지마다 번호가 있습니다. 버튼을 누르거나 그 AI와의 대화에서 번호를 입력하세요. 어느 것을 말하는지 분명하지 않으면 먼저 묻습니다.
- **전체 권한 AI를 여는 동작이 더 안정적입니다**: 한 번 눌러 둘이 열리는 일이 없고, 본인 확인이 되지 않으면 열리지 않았다고 알려 줍니다.
- **권한 페이지가 실제 결과를 보여 줍니다**: 바뀐 뒤의 권한이나 바꾸지 못한 이유를 보여 줍니다.
- **다시 시작하기 전에 작업 폴더를 한 번 더 확인합니다**: 코드를 쓰는 AI는 폴더가 AIB가 만든 것이 아니거나 없어졌으면 시작하지 않고 이유를 알려 줍니다.
- **컴퓨터가 잠에서 깨면 먼저 잠급니다**: 잠금 시간보다 오래 잠들어 있었다면 첫 클릭에는 잠금 화면만 나오고 뒤의 버튼은 눌리지 않습니다.
- **AI가 만든 웹 페이지의 버튼 이름이 "코드로 열기"로 바뀌었습니다**. 보이는 것이 소스 코드이기 때문입니다.
- **페이지가 전력을 덜 씁니다**: 보이지 않거나 아무도 쓰지 않을 때 하는 일을 줄였습니다.
- Windows: 위 내용은 주로 macOS에서 빌드하고 실제로 확인했습니다. Windows에서는 주로 자동 테스트를 실행했습니다.
- **Windows에서는 업데이트할 때마다**: 페이지를 한 번 다시 페어링해야 하고, AI 자리는 모두 멈춰 있습니다. 페이지에서 하나씩 다시 열어 주세요. 대화와 데이터는 그대로 남습니다.

## 支援平台
| 平台 | 檔案 |
|---|---|
| macOS(Apple 晶片 M1 以上) | `aibd-0.2.0-preview.25-aarch64-apple-darwin`、`aib-capture-0.2.0-preview.25-aarch64-apple-darwin`、`aib-drive-0.2.0-preview.25-aarch64-apple-darwin`、`aib-slice-0.2.0-preview.25-aarch64-apple-darwin` |
| Windows x64 | `aibd-0.2.0-preview.25-x86_64-pc-windows-msvc.exe`、`aib-drive-0.2.0-preview.25-x86_64-pc-windows-msvc.exe`、`aib-slice-0.2.0-preview.25-x86_64-pc-windows-msvc.exe`;另附 `aibd-starter-0.2.0-preview.25-x86_64-pc-windows-msvc.exe` 只供比對(它已內含在 aibd 裡，由 `aibd setup` 放好，不用另外下載) |

## 更新前先知道
- **已裝 preview.14 到 preview.24 之間任一版，要換到這一版**:新版讀得懂舊版的資料庫與帳號簿(`book.json`),關掉 `aibd` → 裝新版 → 再開即可。換過之後不保證能退回舊版。
- 關掉 `aibd` 時，正在跑的 AI 席位會一起停掉(資料留著)。
- **Windows**:每次更新後，頁面要重新配對一次;AI 席位都會是停著的，要在頁面上一位一位開回來。對話和資料都留著。
- **Mac 升級後若要使用 📸 截圖**:若非正式簽章版本，需在「系統設定 → 隱私權與安全性 → 螢幕與系統錄音」重新勾選 `aib-capture`。

## 安裝
已裝 preview 版的，照下面整段重貼一次就會換成新版。**換版後請把正在跑的 `aibd` 關掉再開。**

**macOS(終端機，整段貼上;`aibd` 與 `aib-capture` 要放在同一個資料夾)**
```sh
V=0.2.0-preview.25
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
set V=0.2.0-preview.25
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
