<!-- SPDX-License-Identifier: Apache-2.0 -->
# aib-cloud-host 0.2.0-preview.20(預覽版)

> 這一版主要是 **客戶 SSH 的宿主端**:站主登記的 SSH 金鑰會帶到期日和可進的站，由宿主寫進跳板帳號和站容器;每天自動收掉過期、撤銷和名冊沒有的行;刪站和封存前先把站的金鑰收乾淨。

## 有什麼
- **名冊裡的 SSH 金鑰(P1):**
  - 每把 SSH 金鑰在名冊裡帶 `expires`(到期)和 `sites`(可進的站);撤銷寫 `revoked`。
  - 宿主由名冊算出兩份檔的內容：跳板帳號的(只准轉到那個站容器的 22 埠、不給 shell)和站容器裡的(只收從宿主進來的連線)。每一行都帶 `expiry-time`,到期由 sshd 自己擋，不靠排程。
  - 還沒遷移(沒有 `expires` / `sites`)的金鑰不產生任何行。
- **鑰匙檔的寫法(P2a-1):**
  - 同一個資料夾先寫暫存檔，每一行先讓 `ssh-keygen` 讀過，再換上，讀回要逐字相同、owner 和權限也要對;不對就放回原檔。
  - 鑰匙夾是連結、別人擁有或群組 / 其他人可寫，一律拒。
- **`site ssh-key list | add | remove`(P2a-2):**
  - 站主的金鑰加到站上、列出、移除，全部在宿主鎖內做;移除後會斷掉那把金鑰還連著的連線。
  - sshd 版本低於 9.1 時拒絕新增(舊版不認得到期時間的寫法)。
  - 檔裡有不是這個工具寫的行時整站不動，回 `legacy_lines`。
- **每日收窄(`site ssh-key sweep`,P2b):**
  - 每天 00:15 UTC 跑一次，開機後 5 分鐘也跑一次(`ez2-sshkey-sweep.timer`,單位檔用 `site ssh-key sweep --print-units` 印出)。
  - 只拿掉行，從不新增或改寫：過期、撤銷、名冊沒有、名冊裡不給這站的行會被拿掉;該站沒有有效金鑰時把 hop 關掉，並斷掉那些連線。
  - 跳板檔先寫，再寫站容器的檔;站容器那份寫不成時，跳板檔維持已收窄的版本。
  - 有手做的行:在跳板檔裡就整站不動;在站容器的檔裡就不動那份檔和 hop。兩種都記在摘要行，不會自己刪。
  - `--dry-run` 只印每站的計畫，不寫任何東西。
  - 發現的事寫成摘要行(`action=sweep_summary`),只有失敗才是非 0:3 讀不到、4 寫失敗已倒回、7 寫失敗倒不回。還沒切到跳板帳號的主機拒跑(2,`not_cut_over`)。
- **刪站、封存、站主刪站都先收金鑰:**
  - `site remove --apply` 的 destroy 步驟、封存、站主自己刪站，都在動容器之前先把這站的 SSH 金鑰收掉(名冊、跳板檔清空、hop 關、斷線、刪跳板帳號)。
  - 這一步停住時，容器一定還在;倒回了就是原狀，倒不回(`stuck`)就留給人處理。

## 沒驗的(照實)
- hop 開關會等 `iptables-save` 看到規則，鏈名(`veth<ct>i0-IN`)與規則長相照 Proxmox 文件與現有程式寫的，還沒在 Proxmox 主機上實跑。
- 站容器內的讀寫與斷線腳本，在一次性的 Debian 容器裡用 dash 實跑過，還沒在站映像裡跑過。

## 檔案
| 平台 | 檔案 |
|---|---|
| Linux x86_64(靜態 musl) | `aib-cloud-host-0.2.0-preview.20-x86_64-unknown-linux-musl` |
| Linux x86_64(靜態 musl) | `ez2-login-gate-0.2.0-preview.20-x86_64-unknown-linux-musl` |

兩個檔共用一份 `SHA256SUMS`(兩行)。沒有簽章;`SHA256SUMS` 與檔案在同一個 release 頁，證明的是「下載的就是 CI 建的」。CI 在公開這個 release 前，會從草稿下載兩個檔、核對檢查碼、跑 `aib-cloud-host --version` 與 `self-update`、跑 `ez2-login-gate --self-test`,任何一步不過，草稿就不公開。

## 之後換版(aib-cloud-host)
```sh
aib-cloud-host self-update <新版本>
```

## 要知道的
- 只發 Linux x86_64;其他平台沒有宿主可驗，不發。
- `ez2-login-gate` 這一版沒有行為改動，版號跟著工作區;換版照舊走主機單。
- 工作區共用版號：從 main 編的 aibd 也會自稱 0.2.0-preview.20,但這一版**不發 aibd**(沒有 aibd 的 tag)。
- 每日收窄的計時器、跳板 sshd 設定、跳板群組，都由主機單裝，不要手動放。
- 名冊裡還沒遷移的金鑰，在主機單把它遷移(補上 `expires` / `sites`)之前不會產生任何行。
