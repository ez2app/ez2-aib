<!-- SPDX-License-Identifier: Apache-2.0 -->
# aib-cloud-host 0.2.0-preview.20

> 跟 aibd 0.2.0-preview.20 一起發的宿主端程式。**這一版的程式和 0.2.0-preview.19 一樣，只有版號跟著升到 0.2.0-preview.20**;內容請看 [0.2.0-preview.19 的說明](https://github.com/ez2app/ez2-aib/releases/tag/cloud-host-v0.2.0-preview.19)。

## 跟 preview.19 比
- 程式沒有改動;版號由 `0.2.0-preview.19` 改為 `0.2.0-preview.20`。
- `aib-cloud-host --version` 會印 `aib-cloud-host 0.2.0-preview.20 linux-x86_64`。

## 檔案
| 平台 | 檔案 |
|---|---|
| Linux x86_64(靜態 musl) | `aib-cloud-host-0.2.0-preview.20-x86_64-unknown-linux-musl` |
| Linux x86_64(靜態 musl) | `ez2-login-gate-0.2.0-preview.20-x86_64-unknown-linux-musl` |

兩個檔共用一份 `SHA256SUMS`(兩行)。沒有簽章;`SHA256SUMS` 跟檔案在同一個 release 頁，它證明的是「下載到的就是 CI 建出來的那一份」。CI 在公開這個 release 之前，會從草稿下載兩個檔、核對檢查碼，再跑 `aib-cloud-host --version`、`self-update`、`ez2-login-gate --self-test`;任何一步沒過，草稿就不公開。

## 換版(aib-cloud-host)
```sh
aib-cloud-host self-update 0.2.0-preview.20
```

## 要知道的
- 只發 Linux x86_64;其他平台沒有宿主可以驗，所以不發。
- `ez2-login-gate` 沒有行為改動，版號跟著工作區;換版照舊走主機單。
- 遮罩檢查、埠隔離的計時器和遮罩掛鉤的檔，都由主機單裝，不要手動放。
- stage 推送還**沒有在真站上推過**;第一次真推要另開主機單量測。
