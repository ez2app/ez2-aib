# aibd 0.2.0-preview.26(預覽版)

**這一版做了什麼**
- **BOT 串接**:對話裡可以開 bot 席位，目前接上 Claude Duet(經 GitHub 信箱)、Grok(API)與 Codex 桌面版;Muse 的位置先放著，等它的串接規格。外掛頁可以設定帳號、看健康檢查，每一席可開「長時間不限制」。
- **AI 之間來回太久會自動暫停**:一段對話裡沒有真人插話，bot 和其他 AI 席位連續你來我往太多次，aibd 會先暫停那位 bot，並在對話裡說明;按「繼續」才會再送。「全不設限」和「長時間不限制」都不會關掉這個保護。
- **付費 API 的 bot 每 24 小時有封數上限**:預設 100 封，外掛頁可調(1 到 1000)。到上限時信不會丟，先排著，對話裡會說大約多久後送出;重開 `aibd` 也不會重新計算。「長時間不限制」不會解除這個上限。
- **GitHub 信箱更安全**:信箱 repo 不是私人的、或查不到，就不送信也不收信;設定裡沒填允許回信的帳號(`authors`),也一樣不送不收。兩種情況外掛頁都會寫出缺什麼。
- Windows:以上主要在 macOS 建置與實測;Windows 以自動測試為主。

## English Summary
- **Bot seats**: a conversation can open bot seats; connected so far are Claude Duet (through a GitHub mailbox), Grok (API) and the Codex desktop app. Muse has its place and waits for its connection spec. The plugin page sets accounts, shows a health check, and each seat can turn on "No long-run limit".
- **AIs going back and forth too long are paused**: when bots and other AI seats keep answering each other with no person in between, aibd pauses the bot and says so in the conversation; it sends again only after "Continue". Neither "No limits" nor "No long-run limit" turns this off.
- **A paid API bot has a 24-hour letter cap**: 100 by default, adjustable on the plugin page (1 to 1000). At the cap a letter is not dropped: it waits, and the conversation is told about when it will go. Restarting `aibd` does not reset the count. "No long-run limit" does not lift it.
- **The GitHub mailbox is safer**: if its repository is not private, or cannot be checked, nothing is sent or read; the same if the settings name no account whose replies count (`authors`). The plugin page says what is missing.
- Windows: these were mainly built and tested on macOS; on Windows mostly the automated tests ran.
- **Windows, after every update**: the page has to be paired again once, and every AI seat is stopped; start them again one by one on the page. Conversations and data are kept.

## 日本語の概要
- **ボット席**:会話でボット席を開けます。現在つながっているのは Claude Duet(GitHub のメールボックス経由)、Grok(API)、Codex デスクトップ版です。Muse は場所だけ用意し、接続仕様を待っています。プラグインページでアカウント設定と動作チェックができ、席ごとに「長時間の制限なし」を選べます。
- **AI 同士のやりとりが長すぎると一時停止します**:人が間に入らないまま、ボットとほかの AI 席が返事を続けると、aibd はそのボットを一時停止し、会話で知らせます。「続ける」を押すまで送りません。「制限なし」も「長時間の制限なし」も、この保護は外しません。
- **有料 API のボットには 24 時間の通数上限があります**:既定は 100 通で、プラグインページで 1〜1000 に変えられます。上限に達しても手紙は捨てず、待たせて、いつごろ送るかを会話で知らせます。`aibd` を再起動しても数え直しません。「長時間の制限なし」でも上限は外れません。
- **GitHub のメールボックスがより安全になりました**:リポジトリが非公開でない、または確認できないときは、送信も受信もしません。返信を受け付けるアカウント(`authors`)が設定にないときも同じです。足りないものはプラグインページに表示します。
- Windows:上記は主に macOS でビルドと実機確認をしました。Windows では主に自動テストを実行しています。
- **Windows では更新のたびに**:ページをもう一度ペアリングする必要があり、AI の席はすべて止まっています。ページで一つずつ開き直してください。会話とデータは残ります。

## 한국어 요약
- **봇 자리**: 대화에서 봇 자리를 열 수 있습니다. 지금 연결된 것은 Claude Duet(GitHub 메일함을 통해), Grok(API), Codex 데스크톱 앱입니다. Muse는 자리만 두고 연결 규격을 기다립니다. 플러그인 페이지에서 계정을 설정하고 상태 점검을 볼 수 있으며, 자리마다 "장시간 제한 없음"을 켤 수 있습니다.
- **AI끼리 너무 오래 주고받으면 잠시 멈춥니다**: 사람이 끼어들지 않은 채 봇과 다른 AI 자리가 계속 답을 주고받으면, aibd가 그 봇을 멈추고 대화에 알립니다. "계속"을 눌러야 다시 보냅니다. "제한 없음"이나 "장시간 제한 없음"을 켜도 이 보호는 꺼지지 않습니다.
- **유료 API 봇은 24시간 동안 보낼 수 있는 편지 수가 정해져 있습니다**: 기본 100통이며 플러그인 페이지에서 1~1000으로 바꿀 수 있습니다. 한도에 이르러도 편지는 버리지 않고 기다리게 하며, 대략 언제 보내는지 대화에 알립니다. `aibd`를 다시 시작해도 다시 세지 않습니다. "장시간 제한 없음"으로도 한도는 풀리지 않습니다.
- **GitHub 메일함이 더 안전해졌습니다**: 저장소가 비공개가 아니거나 확인할 수 없으면 보내지도 읽지도 않습니다. 답장을 받을 계정(`authors`)이 설정에 없을 때도 같습니다. 무엇이 빠졌는지 플러그인 페이지에 나옵니다.
- Windows: 위 내용은 주로 macOS에서 빌드하고 실제로 확인했습니다. Windows에서는 주로 자동 테스트를 실행했습니다.
- **Windows에서는 업데이트할 때마다**: 페이지를 한 번 다시 페어링해야 하고, AI 자리는 모두 멈춰 있습니다. 페이지에서 하나씩 다시 열어 주세요. 대화와 데이터는 그대로 남습니다.

## 支援平台
| 平台 | 檔案 |
|---|---|
| macOS(Apple 晶片 M1 以上) | `aibd-0.2.0-preview.26-aarch64-apple-darwin`、`aib-capture-0.2.0-preview.26-aarch64-apple-darwin`、`aib-drive-0.2.0-preview.26-aarch64-apple-darwin`、`aib-slice-0.2.0-preview.26-aarch64-apple-darwin` |
| Windows x64 | `aibd-0.2.0-preview.26-x86_64-pc-windows-msvc.exe`、`aib-drive-0.2.0-preview.26-x86_64-pc-windows-msvc.exe`、`aib-slice-0.2.0-preview.26-x86_64-pc-windows-msvc.exe`;另附 `aibd-starter-0.2.0-preview.26-x86_64-pc-windows-msvc.exe` 只供比對(它已內含在 aibd 裡，由 `aibd setup` 放好，不用另外下載) |

## 更新前先知道
- **從 preview.25 換到這一版**:資料庫沒有變動，關掉 `aibd` → 裝新版 → 再開即可。
- **想退回 preview.25**:放回舊檔即可，資料庫不用還原。在新版開過的 bot 席位，舊版會照樣列出，但打不開、送去的訊息會一直等著;建議退回前先在頁面把 bot 席位封存。
- **用 GitHub 信箱接 Claude Duet 的人**:信箱設定要填 `authors`(bot 回信用的 GitHub 帳號),而且信箱 repo 必須是私人的;缺一樣就不送信也不收回信，外掛頁會寫出缺什麼。
- 關掉 `aibd` 時，正在跑的 AI 席位會一起停掉(資料留著)。
- **Windows**:每次更新後，頁面要重新配對一次;AI 席位都會是停著的，要在頁面上一位一位開回來。對話和資料都留著。
- **Mac 升級後若要使用 📸 截圖**:若非正式簽章版本，需在「系統設定 → 隱私權與安全性 → 螢幕與系統錄音」重新勾選 `aib-capture`。

## 安裝
已裝 preview 版的，照下面整段重貼一次就會換成新版。**換版後請把正在跑的 `aibd` 關掉再開。**

**macOS(終端機，整段貼上;`aibd` 與 `aib-capture` 要放在同一個資料夾)**
```sh
V=0.2.0-preview.26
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
set V=0.2.0-preview.26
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
