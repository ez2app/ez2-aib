<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- DRAFT(12-06 08de5,H5):打 tag 前要有人讀過這份;tag 由統籌派的席打。 -->
# aib-cloud-host 0.2.0-preview.17(預覽版)

> 這一版主要是把 **root 登入閘 `ez2-login-gate`** 放進一個長期留著的 release,讓主機單從這裡取檔、在主機上重算檢查碼,不再依賴 CI 只留 14 天的暫存檔。`aib-cloud-host` 本身是同一輪建出來的檔,一起發。

## 有什麼
- **`ez2-login-gate`(新,第一次發):** 宿主 root 登入的閘門。root 的每一把登入鑰匙都設定成先經過它(主機單裝);它讀登入帶來的一次性票(`EZ2_RUN_TICKET`)、用宿主上放好的公鑰驗兩個簽章(P-256 與 ML-DSA,兩個都要過),依模式決定要不要執行要求的指令,並在紀錄檔寫一行。票不會傳給被執行的指令;沒有帶指令的互動登入一律拒絕,要互動就用主機自己的主控台。
  - 模式只有兩種:`log`(只記不擋:驗不過也照樣執行,只記紅 / 黃)與 `enforce`(只執行驗過的登入)。模式檔讀不到或寫別的字,都當 `log`。模式寫在宿主的設定檔,不由登入的人決定。
  - `--self-test` 只檢查設定(公鑰、宿主名、模式、`bash`、`sftp-server` 各印一行),不放行任何東西;沒有公鑰時印 `keys UNUSABLE` 並以 1 結束。
  - **不要手動裝。** 放進 `sshd` 會改變誰能以 root 登入,只由審過的主機單安裝,單內會重算檢查碼、先跑 `--self-test`、留退回步驟。
- **`aib-cloud-host`:** 宿主端工具,同一輪建置。和上一次寫好的說明(0.2.0-preview.4,當時沒有發出)相比改動很多,完整清單看 `aib-cloud-host --help` 與 git 紀錄;換版仍用 `self-update`。

## 檔案
| 平台 | 檔案 |
|---|---|
| Linux x86_64(靜態 musl) | `aib-cloud-host-0.2.0-preview.17-x86_64-unknown-linux-musl` |
| Linux x86_64(靜態 musl) | `ez2-login-gate-0.2.0-preview.17-x86_64-unknown-linux-musl` |

兩個檔共用一份 `SHA256SUMS`(兩行)。沒有簽章;`SHA256SUMS` 與檔案在同一個 release 頁,證明的是「下載的就是 CI 建的」。CI 在公開這個 release 前,會從草稿下載兩個檔、核對檢查碼、跑 `aib-cloud-host --version` 與 `self-update`、跑 `ez2-login-gate --self-test`,任何一步不過草稿就不公開。

## 之後換版(aib-cloud-host)
```sh
aib-cloud-host self-update <新版本>
```

## 要知道的
- 只發 Linux x86_64;其他平台沒有宿主可驗,不發。
- `ez2-login-gate` 換版也走主機單;換閘門本身會讓「只記不擋」的觀察期重新起算。
- 登入用的 ssh 使用者鑰匙仍是傳統簽章,不是後量子;票上的簽章有一個是後量子(ML-DSA)。
