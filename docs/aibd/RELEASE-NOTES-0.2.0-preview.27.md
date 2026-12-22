# aibd 0.2.0-preview.27(預覽版)

**這一版做了什麼**
- **帳號到上限會自己接手**:打開「多帳號接力」後，一席用的帳號到上限、付款被拒或登入失效時，會自動換到**同一品牌**的下一個帳號接著做。閒著的席會先倒數 30 秒，可以按「這次不換」。以前認不得的錯誤(例如付款逾期)現在也認得。
- **可以手動「現在就換」**:在一席的「用哪一組算力」選好帳號，按「現在就換」，本人驗證的窗會先列出要停掉什麼，你確認了才停。佔著測試機、或看不出它在做什麼時不會停它。
- **API Key 有設上限才會自動用**:沒設上限的 Key 不會被自動選到;你自己把它排在某一席的第一位才會用，驗證窗會寫明花費沒有上限。
- **沒開「多帳號接力」時只用主帳號**:選帳號、排順序會變灰並寫明原因，以前存的都留著;正在用別組的席不會被停，下次重開才回主帳號，對話帶過去。
- **帳號順序可以用拖的**:左下「AI 登入」清單和每一席的「用哪一組算力」都能拖曳(鍵盤用「往前」「往後」),每一列有 5 小時和每週用量的格子;沒讀到就寫「沒量過」。這兩處的品牌改用 LOGO，滑過去會跳出名稱。
- **已知限制**:Grok、Copilot、Agy 的程式如果一直重試，直到這一輪滿 10 分鐘被停掉，不會算成帳號到上限，那一席也不會自己換;這時請按「現在就換」。
- Windows:以上以自動測試為主，還沒有實機試過。

**preview.26 的內容也在這一版裡**(preview.26 沒有單獨發布)
- **BOT 串接**:對話裡可以開 bot 席位，目前接上 Claude Duet(經 GitHub 信箱)、Grok(API)與 Codex 桌面版;Muse 的位置先放著，等它的串接規格。外掛頁可以設定帳號、看健康檢查，每一席可開「長時間不限制」。
- **AI 之間來回太久會自動暫停**:一段對話裡沒有真人插話，bot 和其他 AI 席位連續你來我往太多次，aibd 會先暫停那位 bot，並在對話裡說明;按「繼續」才會再送。「全不設限」和「長時間不限制」都不會關掉這個保護。
- **付費 API 的 bot 每 24 小時有封數上限**:預設 100 封，外掛頁可調(1 到 1000)。到上限時信不會丟，先排著，對話裡會說大約多久後送出;重開 `aibd` 也不會重新計算。「長時間不限制」不會解除這個上限。
- **GitHub 信箱更安全**:信箱 repo 不是私人的、或查不到，就不送信也不收信;設定裡沒填允許回信的帳號(`authors`),也一樣不送不收。兩種情況外掛頁都會寫出缺什麼。

## English Summary
- **A seat goes on by itself when its account is used up**: with "Multi-account relay" on, a seat whose account hits its limit, has a payment refused or is signed out moves to the next account **of the same brand**. An idle seat shows a 30-second countdown first, which you can stop. Errors it did not know before, such as a past-due payment, are now recognised.
- **"Switch now"**: choose an account under a seat's compute source and press "Switch now"; the owner check lists what will be stopped, and nothing stops before you confirm. A seat that holds a test machine, or whose work cannot be read, is not stopped.
- **An API key is used automatically only with a cap**: a key with none is used only when you put it first for one seat, and the owner check says its spending has no limit.
- **With relay off only the main account is used**: choosing and ordering are greyed out with the reason, and what you saved is kept. A seat on another account is not stopped; it goes back to the main one at its next restart, with its conversation.
- **Drag to reorder**: in the AI sign-in list and in each seat's compute source, with 5-hour and weekly usage cells on each row ("not measured" when nothing was read). Brands show as logos there, with the name on hover.
- **Known limit**: when Grok, Copilot or Agy keeps retrying until the turn is stopped at 10 minutes, that is not counted as the account being used up, and the seat does not move by itself; press "Switch now" then.
- Windows: covered by automated tests only so far.
- **Windows, after every update**: the page has to be paired again once, and every AI seat is stopped; start them again one by one on the page. Conversations and data are kept.
- **Going back to preview.25 or preview.26**: put the old file back; the database needs nothing. First, the older versions also take an API key with no cap by themselves while relay is on: give a Claude key a cap, and press "Emergency stop" on any other brand's key, whose spending is not counted. For preview.25, also archive your bot seats: it lists them but cannot open them. A conversation already written back into your Claude folder stays there, with the older copy beside it.

**Also in this version, from preview.26** (which was not released on its own)
- **Bot seats**: a conversation can open bot seats; connected so far are Claude Duet (through a GitHub mailbox), Grok (API) and the Codex desktop app. Muse has its place and waits for its connection spec. The plugin page sets accounts, shows a health check, and each seat can turn on "No long-run limit".
- **AIs going back and forth too long are paused**: when bots and other AI seats keep answering each other with no person in between, aibd pauses the bot and says so in the conversation; it sends again only after "Continue". Neither "No limits" nor "No long-run limit" turns this off.
- **A paid API bot has a 24-hour letter cap**: 100 by default, adjustable on the plugin page (1 to 1000). At the cap a letter is not dropped: it waits, and the conversation is told about when it will go. Restarting `aibd` does not reset the count. "No long-run limit" does not lift it.
- **The GitHub mailbox is safer**: if its repository is not private, or cannot be checked, nothing is sent or read; the same if the settings name no account whose replies count (`authors`). The plugin page says what is missing.

## 日本語の概要
- **アカウントが上限に達しても自動で続きます**:「アカウントリレー」がオンのとき、上限・支払い拒否・ログイン無効になった席は、**同じブランド**の次のアカウントで続けます。待機中の席は先に 30 秒のカウントダウンを出し、その間に止められます。支払い期限切れなど、これまで分からなかったエラーも認識します。
- **「今すぐ切り替える」**:席の計算リソースでアカウントを選んで押すと、本人確認の画面に止めるものが表示され、確認するまで何も止まりません。テスト機を使用中の席や、作業が読み取れない席は止めません。
- **API キーは上限があるときだけ自動で使います**:上限のないキーは、ある席の先頭に自分で置いたときだけ使い、費用に上限がないことを確認画面に表示します。
- **リレーがオフのときはメインアカウントだけを使います**:選択と並べ替えは理由つきで灰色になり、保存した内容は残ります。別のアカウントの席は止めず、次の再起動で会話ごとメインに戻ります。
- **ドラッグで並べ替え**:AI ログインの一覧と各席の計算リソースで使えます。各行に 5 時間と週の使用量が出ます。ブランドはロゴで表示し、マウスを乗せると名前が出ます。
- **既知の制限**：Grok、Copilot、Agy のプログラムが再試行を続け、10 分でそのターンが止められた場合は、アカウントの上限とは数えず、席は自動では移りません。そのときは「今すぐ切り替える」を押してください。
- Windows:今のところ自動テストのみです。
- **Windows では更新のたびに**:ページをもう一度ペアリングする必要があり、AI の席はすべて止まっています。ページで一つずつ開き直してください。会話とデータは残ります。
- **preview.25 や preview.26 に戻すとき**:古いファイルを戻すだけで、データベースはそのままです。ただし古い版は、リレーがオンの間は上限のない API キーも自動で使います。先に、Claude のキーには上限を設定し、費用を数えられないほかのブランドのキーは「緊急停止」にしてください。preview.25 に戻す場合は、ボット席もアーカイブしてください(一覧には出ますが開けません)。Claude のフォルダーに書き戻した会話はそのまま残り、以前の分は隣に残っています。

**preview.26 の内容もこの版に入っています**(preview.26 は単独では公開していません)
- **ボット席**:会話でボット席を開けます。現在つながっているのは Claude Duet(GitHub のメールボックス経由)、Grok(API)、Codex デスクトップ版です。Muse は場所だけ用意し、接続仕様を待っています。プラグインページでアカウント設定と動作チェックができ、席ごとに「長時間の制限なし」を選べます。
- **AI 同士のやりとりが長すぎると一時停止します**:人が間に入らないまま、ボットとほかの AI 席が返事を続けると、aibd はそのボットを一時停止し、会話で知らせます。「続ける」を押すまで送りません。「制限なし」も「長時間の制限なし」も、この保護は外しません。
- **有料 API のボットには 24 時間の通数上限があります**:既定は 100 通で、プラグインページで 1〜1000 に変えられます。上限に達しても手紙は捨てず、待たせて、いつごろ送るかを会話で知らせます。`aibd` を再起動しても数え直しません。「長時間の制限なし」でも上限は外れません。
- **GitHub のメールボックスがより安全になりました**:リポジトリが非公開でない、または確認できないときは、送信も受信もしません。返信を受け付けるアカウント(`authors`)が設定にないときも同じです。足りないものはプラグインページに表示します。

## 한국어 요약
- **계정이 한도에 이르러도 스스로 이어 갑니다**: 「계정 릴레이」를 켜면 한도, 결제 거절, 로그인 무효가 된 자리가 **같은 브랜드**의 다음 계정으로 이어 갑니다. 쉬고 있는 자리는 먼저 30초 카운트다운을 보여 주며, 그동안 멈출 수 있습니다. 결제 연체처럼 전에는 몰랐던 오류도 알아봅니다.
- **「지금 전환」**: 자리의 컴퓨팅 소스에서 계정을 고르고 누르면 본인 확인 창이 멈출 일을 먼저 보여 주며, 확인하기 전에는 아무것도 멈추지 않습니다. 테스트 기기를 쓰는 자리나 작업을 읽을 수 없는 자리는 멈추지 않습니다.
- **API 키는 한도가 있을 때만 자동으로 씁니다**: 한도가 없는 키는 직접 어떤 자리의 첫 번째로 둘 때만 쓰며, 확인 창에 지출 한도가 없다고 나옵니다.
- **릴레이가 꺼져 있으면 기본 계정만 씁니다**: 선택과 순서는 이유와 함께 회색이 되고 저장한 내용은 남습니다. 다른 계정의 자리는 멈추지 않고 다음에 다시 열 때 대화와 함께 기본 계정으로 돌아갑니다.
- **끌어서 순서 바꾸기**: AI 로그인 목록과 각 자리의 컴퓨팅 소스에서 쓸 수 있고, 줄마다 5시간과 주간 사용량 칸이 있습니다. 브랜드는 로고로 보이고 마우스를 올리면 이름이 나옵니다.
- **알려진 제한**: Grok, Copilot, Agy 프로그램이 계속 다시 시도하다가 10분이 되어 그 차례가 멈추면 계정 한도로 세지 않으며, 자리도 스스로 옮기지 않습니다. 그때는 「지금 전환」을 눌러 주세요.
- Windows: 아직 자동 테스트만 했습니다.
- **Windows에서는 업데이트할 때마다**: 페이지를 한 번 다시 페어링해야 하고, AI 자리는 모두 멈춰 있습니다. 페이지에서 하나씩 다시 열어 주세요. 대화와 데이터는 그대로 남습니다.
- **preview.25나 preview.26으로 되돌릴 때**: 예전 파일을 다시 넣으면 되고 데이터베이스는 그대로입니다. 다만 예전 버전은 릴레이가 켜져 있으면 한도가 없는 API 키도 자동으로 씁니다. 먼저 Claude 키에는 한도를 정하고, 지출을 셀 수 없는 다른 브랜드의 키는 "긴급 중지"를 눌러 주세요. preview.25로 되돌린다면 봇 자리도 보관해 주세요(목록에는 보이지만 열 수 없습니다). Claude 폴더에 다시 써 넣은 대화는 그대로 남고, 예전 것은 옆에 남아 있습니다.

**preview.26의 내용도 이 버전에 들어 있습니다**(preview.26은 따로 공개하지 않았습니다)
- **봇 자리**: 대화에서 봇 자리를 열 수 있습니다. 지금 연결된 것은 Claude Duet(GitHub 메일함을 통해), Grok(API), Codex 데스크톱 앱입니다. Muse는 자리만 두고 연결 규격을 기다립니다. 플러그인 페이지에서 계정을 설정하고 상태 점검을 볼 수 있으며, 자리마다 "장시간 제한 없음"을 켤 수 있습니다.
- **AI끼리 너무 오래 주고받으면 잠시 멈춥니다**: 사람이 끼어들지 않은 채 봇과 다른 AI 자리가 계속 답을 주고받으면, aibd가 그 봇을 멈추고 대화에 알립니다. "계속"을 눌러야 다시 보냅니다. "제한 없음"이나 "장시간 제한 없음"을 켜도 이 보호는 꺼지지 않습니다.
- **유료 API 봇은 24시간 동안 보낼 수 있는 편지 수가 정해져 있습니다**: 기본 100통이며 플러그인 페이지에서 1~1000으로 바꿀 수 있습니다. 한도에 이르러도 편지는 버리지 않고 기다리게 하며, 대략 언제 보내는지 대화에 알립니다. `aibd`를 다시 시작해도 다시 세지 않습니다. "장시간 제한 없음"으로도 한도는 풀리지 않습니다.
- **GitHub 메일함이 더 안전해졌습니다**: 저장소가 비공개가 아니거나 확인할 수 없으면 보내지도 읽지도 않습니다. 답장을 받을 계정(`authors`)이 설정에 없을 때도 같습니다. 무엇이 빠졌는지 플러그인 페이지에 나옵니다.

## 支援平台
| 平台 | 檔案 |
|---|---|
| macOS(Apple 晶片 M1 以上) | `aibd-0.2.0-preview.27-aarch64-apple-darwin`、`aib-capture-0.2.0-preview.27-aarch64-apple-darwin`、`aib-drive-0.2.0-preview.27-aarch64-apple-darwin`、`aib-slice-0.2.0-preview.27-aarch64-apple-darwin` |
| Windows x64 | `aibd-0.2.0-preview.27-x86_64-pc-windows-msvc.exe`、`aib-drive-0.2.0-preview.27-x86_64-pc-windows-msvc.exe`、`aib-slice-0.2.0-preview.27-x86_64-pc-windows-msvc.exe`;另附 `aibd-starter-0.2.0-preview.27-x86_64-pc-windows-msvc.exe` 只供比對(它已內含在 aibd 裡，由 `aibd setup` 放好，不用另外下載) |

## 更新前先知道
- **從 preview.25 或 preview.26 換到這一版**:資料庫沒有變動，關掉 `aibd` → 裝新版 → 再開即可。
- **想退回 preview.25 或 preview.26**:放回舊檔即可，資料庫不用還原。退回前先做:
  1. 處理沒設上限的 API Key。舊版在「多帳號接力」開著時，會把它也自動拿來用。Claude 的 Key 設一個上限(舊版讀得到);其他品牌的 Key 沒有花費數字，設上限擋不住，要按「緊急停用」。
  2. 退回 preview.25 的話，再把 bot 席位封存。舊版會照樣列出它們，但打不開，送去的訊息會一直等著。
- **退回不會還原的事**:Claude 的席寫回 `~/.claude` 的對話會留著，原本那份舊的還在旁邊(檔名多了 `.old-`)。
- **用 GitHub 信箱接 Claude Duet 的人**:信箱設定要填 `authors`(bot 回信用的 GitHub 帳號),而且信箱 repo 必須是私人的;缺一樣就不送信也不收回信，外掛頁會寫出缺什麼。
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
