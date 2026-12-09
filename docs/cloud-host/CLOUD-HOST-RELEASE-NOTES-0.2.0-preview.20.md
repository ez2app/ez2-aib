<!-- SPDX-License-Identifier: Apache-2.0 -->
# aib-cloud-host 0.2.0-preview.20(預覽版)

> 這一版主要是 **客戶 SSH 的宿主端**:站主登記的 SSH 金鑰會帶到期日和可進的站，由宿主寫進跳板帳號和站容器;到期由 sshd 自己擋。每日收窄和刪站前收金鑰在下一版。

## 有什麼
- **名冊裡的 SSH 金鑰(P1):**
  - 每把 SSH 金鑰在名冊裡帶 `expires`(到期)和 `sites`(可進的站);撤銷寫 `revoked`。
  - 宿主由名冊算出兩份檔的內容：跳板帳號的(只准轉到那個站容器的 22 埠、不給 shell)和站容器裡的(只收從宿主進來的連線)。每一行都帶 `expiry-time`,到期由 sshd 自己擋，不靠排程。
  - 還沒遷移(沒有 `expires` / `sites`)的金鑰不產生任何行。
- **鑰匙檔的寫法(P2a-1):**
  - 同一個資料夾先寫暫存檔，每一行先讓 `ssh-keygen` 讀過，再換上，讀回要逐字相同、owner 和權限也要對;不對就放回原檔。
  - 鑰匙夾是連結、別人擁有或群組 / 其他人可寫，一律拒。
- **`site ssh-key add | remove`(P2a-2):**
  - 把站主的金鑰加到站上或移除，全部在宿主鎖內做。移除會撤掉那把金鑰開的每一站，並斷掉連線。
  - 斷線是以站為單位：一站的所有成員共用這站的跳板帳號，所以移除一把金鑰時，這站**所有成員**的跳板連線都會斷，其他人要重新連。
  - 主機或站容器的 sshd 低於 9.1 時拒絕新增(舊版不認得到期時間的寫法),兩邊都會查。
  - add:跳板檔或站容器的檔裡有不是這個工具寫的行時，拒絕新增(`refused:legacy_lines`),什麼都不寫。
  - remove:照樣撤。手寫的行裡如果有這把金鑰，也一起拿掉;其他手寫的行留著，回答裡的 `legacy_lines` 是留下的行數。
- **真主機那一層(RealHost):**
  - `site ssh-key` 在主機上實際做的事：用 `pct exec` 讀寫站容器裡的鑰匙檔、改站紀錄的 hop 和防火牆檔並等規則生效、斷掉跳板帳號和站容器裡來自宿主的連線、建跳板帳號(在 `ez2jump` 群組、沒有 shell、沒有家目錄)。
  - 防火牆檔不是站紀錄算出來的樣子(例如隔離中)就不動;hop 開不起來會把站紀錄和防火牆檔都放回。
  - 站容器的鑰匙檔是連結就拒。
  - 跳板檔寫到一半留下暫存檔時，下一次寫會停，並把暫存檔路徑寫進 `ssh-key.log`。

- **客戶入口寫明成員(#1010,P4-a):**
  - 客戶金鑰的入口行多帶 `--member <id>`,例如 `command="sudo -n /usr/local/sbin/aib-cloud-host customer --tenant <租戶> --roles owner --member <成員>",restrict ...`。成員是我們寫進去的，不讀客戶送來的;`site ssh-key` 靠它知道是誰。
  - `customer` 指令只收代碼形式的成員(`[a-z0-9.-]`);不是代碼回 `the member in the key's entry is not valid`,只給 `--member` 沒給值回 `--member needs an id`,同一個 `--member` 給兩次回 `--member given twice`(兩個都不收，不是後面那個蓋掉前面)。
  - sudoers 檔過渡期兩種形狀並存：每個成員一條帶 `--member <id>` 的規則，另外留著 P4-a 之前那條不帶 `--member` 的規則，主機分兩步換入口行和 sudoers 檔時，不管哪一步先寫，客戶都不會被擋在外面。所有主機都換完之後才拿掉舊形狀。

## 下一版(pv21)才有
- 每日收窄(`site ssh-key sweep` 和它的計時器)。
- 刪站、封存、站主刪站前先收這站的 SSH 金鑰。
- 在那之前，刪站或封存不會自動收金鑰，要先用 `site ssh-key remove`。

## 沒驗的(照實)
- hop 開關會等 `iptables-save` 看到規則，鏈名(`veth<ct>i0-IN`)與規則長相照 Proxmox 文件與現有程式寫的，還沒在 Proxmox 主機上實跑。
- 站容器內的讀寫與斷線腳本，在一次性的 Debian 容器裡用 dash 實跑過，還沒在站映像裡跑過。
- 站容器裡的斷線要用 `ss`(iproute2)。站映像沒有 `ss` 時，移除會停在 7(`ct_no_ss`),要人處理。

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
- `site ssh-key add | remove` 的結束碼:0 完成(stdout 一行 JSON)、2 拒絕(什麼都沒寫)、3 讀不到、4 已全部放回、7 卡住要人處理。
- 主機鎖被別的作業佔著時，這一版直接回 `refused:busy`(結束碼 2),不會等，要再試一次;等鎖在下一版。
- `--key-file` 只收 `-`(stdin,10 秒內要讀完)或一般檔;給的是私鑰一律拒，而且不回顯。
- 隔離中的站被移除時，站紀錄的 hop 會拿掉、防火牆檔不動，移除停在 7(`hop_failed: fw_not_as_record`),要人處理。
- 只發 Linux x86_64;其他平台沒有宿主可驗，不發。
- `ez2-login-gate` 這一版沒有行為改動，版號跟著工作區;換版照舊走主機單。
- 跳板 sshd 設定、跳板群組，都由主機單裝，不要手動放。
- 名冊裡還沒遷移的金鑰，在主機單把它遷移(補上 `expires` / `sites`)之前不會產生任何行。
