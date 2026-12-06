<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- DRAFT(12-07 08de5,ebab8 NIGHT-PLAN-pv18):打 tag 前要有人讀過這份;tag 由統籌派的席打。[候選…] 段落只在那顆已合進 main 時留下。 -->
# aib-cloud-host 0.2.0-preview.18(預覽版)

> 這一版主要是 **`ez2-login-gate` 換成看得懂第二版登入票的閘門**:票上多寫目標主機的 ed25519 主機鑰匙,閘門拿自己的主機鑰匙比對,拿到別台主機的票不算數。[候選:第 3 片 / 08de5;沒合就不發這版的 cloud-host]

## 有什麼
- [候選:第 3 片] **`ez2-login-gate`(第二版票):**
  - 票的欄位多一個 `hostkey`(目標主機 `ssh-ed25519` 主機鑰匙的 sha256);閘門讀本機 `/etc/ssh/ssh_host_ed25519_key.pub` 比對。不符記 `wrong-hostkey`;讀不到或不是一把 ed25519 鑰匙記 `gate-error-hostkey`(閘門自己的問題)。
  - 第一版票一律不收(版本不符)。宿主上若還是 preview.17 的閘門,收到這版 aibd 發的票也會記紅 —— 兩邊要一起換(主機單)。
  - `--self-test` 多印一行 `hostkey <前 16 碼>`(讀不到印 `UNSET` 並以 1 結束);其餘五行(公鑰、宿主名、模式、`bash`、`sftp-server`)照舊。
  - 模式仍只有 `log` 與 `enforce`;**不要手動裝**,只由審過的主機單安裝(單內重算檢查碼、先跑 `--self-test`、留退回步驟)。
  - 登入票的程式搬進獨立的 `aib-login-ticket` crate,aibd(發票)與閘門(驗票)用同一份;發出去的 `aib-cloud-host` 不含測試用的鑰匙。
- **`aib-cloud-host`:** 宿主端工具,同一輪建置。[發版當下:列 preview.17 之後合進的 cloud-host 改動;沒有就寫「沒有功能改動,版號跟著工作區」]

## 檔案
| 平台 | 檔案 |
|---|---|
| Linux x86_64(靜態 musl) | `aib-cloud-host-0.2.0-preview.18-x86_64-unknown-linux-musl` |
| Linux x86_64(靜態 musl) | `ez2-login-gate-0.2.0-preview.18-x86_64-unknown-linux-musl` |

兩個檔共用一份 `SHA256SUMS`(兩行)。沒有簽章;`SHA256SUMS` 與檔案在同一個 release 頁,證明的是「下載的就是 CI 建的」。CI 在公開這個 release 前,會從草稿下載兩個檔、核對檢查碼、跑 `aib-cloud-host --version` 與 `self-update`、跑 `ez2-login-gate --self-test`,任何一步不過草稿就不公開。

## 之後換版(aib-cloud-host)
```sh
aib-cloud-host self-update <新版本>
```

## 要知道的
- 只發 Linux x86_64;其他平台沒有宿主可驗,不發。
- `ez2-login-gate` 換版也走主機單。換成這一版閘門時,「只記不擋」的觀察期不整段重算:換上後再看 24 小時,加上驗收條件(第二版票在記錄裡是綠的、`wrong-hostkey` 為 0 等),才往下一步。
- 登入用的 ssh 使用者鑰匙仍是傳統簽章,不是後量子;票上的簽章有一個是後量子(ML-DSA-65)。
