<!-- DRAFT(12-07 08de5,ebab8 夜間令 NIGHT-PLAN-pv18-ebab8-1207):發版當下只留「已合進 main」的段落;沒合的整段刪掉並列進「這一版還沒有」。
     待定段落用 [候選:PR / 分支 / 負責席] 標;打 tag 前由統籌派的席讀過、刪掉所有 [候選…] 標記與這段註解。 -->
# aibd 0.2.0-preview.18（預覽版）

> AIB 2.0 Rust 核心的第十八個預覽版。[發版當下填一句這版重點，只寫已合的。] Python 版 aib（1.x）已停止開發，不再修；這個 Rust 預覽版是它的接替者，但還沒有涵蓋 1.x 的全部功能。安裝這一版不會移除或更動現有的 1.x。

> **管理主機與管理網站仍是預覽功能：請只交給可以丟掉的測試站與測試容器，不要交正式站。**

## 這一版改了什麼
- [候選:第 3 片 feat/login-ticket-slice3-08de5-1206 / 08de5] **Mac：主機單登入 root 時帶一次性的登入票**（Ez2 內部使用；一般使用者不受影響）：要連到有登入閘的主機的單子，本人按指紋核准時，aibd 同時簽一張只給這次執行用的票（P-256 與 ML-DSA-65 兩個簽章，ML-DSA 的鑰匙用 `aibd ctl login-key init` 在這台電腦做一次、種子只留在這台）。票上寫著目標主機的主機鑰匙，拿到別台主機用不了。票不交給單子：單子要連那台主機只能經 `"$AIBD" consent ssh <主機> -- <指令>` 由 aibd 代開連線；單子裡直接寫 `ssh` 連任何主機，送單前的檢查就會擋下。哪些主機有登入閘，由這台的 `~/.ez2-aib/hosts.json` 設定（`login_gate`），程式裡不寫主機名。
- [候選:S2 fix/signlint-s2-quoted-08de5-1206 / 08de5] 送單前的檢查（signlint）：指令名加了引號（`'false'`、`"ssh"`）或前面有反斜線，也照實當成那個指令判斷。
- [候選:H6 / 6770f] [6770f 填]
- [候選:#936 / ?] [負責席填]
- [候選:#932 #935 #931 #934 #937 / 各席] [09:00 前綠且合的才寫]
- 沒有資料庫格式升級：preview.17 的資料直接開。[若有合進 migration,改這行]

## 仍然擋不了的（請照實知道）
- 同一台電腦、同一個帳號下別的 AI 工具讀得到這台的夥伴鑰匙檔，可以不經 AIB 直接連進測試容器。
- 別的 AI 工具若去操作你已經配對的頁面，AIB 分不出那不是你；開管主機席或管理網站席時，請不要同時讓別的 AI 操作這個瀏覽器。這也包括「結束 AIB」：已配對的頁面按得到它。
- 管理網站席與管主機席在 Windows 與 Linux 上的網路規則只是提示、擋不住。
- 版本提醒讀的是 GitHub 上公開的版本清單；GitHub 連不上時只會寫「查不到」，不會影響其他功能。
- [候選:第 3 片] `hosts.json` 的 `login_gate` 不是防線：同一個帳號下的程式改得到它。它只決定 aibd 對哪些主機發票；真正擋人的是主機上的登入閘（改成只放行驗過的票之後）。

## 這一版還沒有
- **檔案簽章（Apple / Windows）**：`aibd.exe` 與 `aib-start.exe` 都還沒有簽章；`aibd update` 還不能直接自動驗證升級，請照下面「安裝」整段重貼。
- 管理網站席把程式推上站：頁面與打包功能已在，但主機端還沒接，推送會被主機拒絕。
- 自有網域上線：開關關著。
- 主機卡的清快取、操作紀錄、網站掛掉 / SSL 快到期的背景通知。
- 管主機席與管理網站席只用 Claude（Codex 還沒有）。
- 從現在的 `aib` 匯入全部資料並取代。
- [候選:第 3 片] 主機上的登入閘仍是「只記不擋」：放好公鑰、換成看得懂這版票的閘門、改登入鑰匙設定，都要另外的主機單；只記不擋觀察期過了才改成擋。
- [發版當下:沒趕上 09:00 的 PR 列在這]

## 這一版的驗證（照實）
- 實測數字與收據見 GitHub 上這一版的 release 頁（倉裡這份不放實測數字）。
- [候選:第 3 片] 登入票：單元 / 整合測試與變種測試（收據 08de5-slice3-d352ac2d5d）；還沒有一張真的票送到真的主機（主機上的閘門要等另一張主機單換版）。
- [發版當下:各 PR 的收據與沒驗的項目]

## In English

The Python `aib` (1.x) is no longer developed or fixed; this Rust preview is its successor, but it does not yet cover everything 1.x does. Installing this version does not remove or change an existing 1.x.

### What is new
- [candidate: slice 3 / 08de5] **Mac: a one-time root login ticket for host sheets** (Ez2 internal; ordinary users are not affected): when the owner approves, with a fingerprint, a sheet that reaches a host with a login gate, aibd also signs a ticket for that one run (P-256 and ML-DSA-65; the ML-DSA key is made once on this computer with `aibd ctl login-key init` and its seed stays here). The ticket names the target's host key, so it is no use on another host. The sheet never gets the ticket: it reaches that host only through `"$AIBD" consent ssh <host> -- <command>`, which aibd opens for it; a plain `ssh` to any host in such a sheet is refused by the pre-send check. Which hosts have a gate comes from this computer's `~/.ez2-aib/hosts.json` (`login_gate`); no host name is written in the program.
- [candidate: S2 / 08de5] The pre-send check (signlint) reads a command name in quotes (`'false'`, `"ssh"`) or after a backslash as that command.
- [candidates: H6, #936, #932 #935 #931 #934 #937: filled at the cut, merged ones only]
- No database migration: preview.17 data opens as is.

### Not yet in this version
- No file signing (Apple / Windows); no web-seat push to sites; custom domains off; host card cache purge / audit log / background alerts; host and web seats use Claude only; no full import from `aib`.
- [candidate: slice 3] The host's login gate still only logs: placing the keys, a gate that reads this version's tickets, and the login key settings each take a separate host sheet; it starts refusing only after the logging period.
