# 帳號登入接力 preview.27：現在到哪裡（未定版，不是最後提交）

狀態：開發中。更新：12-22 21:53（台北時間）。完整說明在旁邊的 HANDOVER-relay-preview27.zh-TW.md，這份只寫之後的變化。

## 程式在哪
- 程式：草稿 PR #1038，分支 `claude/relay-auto-continue-1222`，提交 `05f4a215838f80c5c838cc28115698aca098532b`。**先不要推這條分支**：它的跑刀還在 GitHub 上跑，一推就會取消。
- 還沒定版的改動：同資料夾的 `relay-preview27-tests-not-final.patch`，接在上面那個提交後面用。只有測試和刀檔，產品程式和頁面一行都沒動。
  ```sh
  git switch --detach 05f4a215838f80c5c838cc28115698aca098532b
  git apply --index docs/handover/relay-preview27-tests-not-final.patch   # 先從這條分支把補丁取出來
  ```
- 定版後會推到 `claude/relay-auto-continue-1222-final`，那時才有「最後提交」。

## 這幾小時做了什麼
1. 先前試刀沒開「警告當錯誤」，跟正式跑的設定不同，等於沒驗到。現在全部開 `RUSTFLAGS="-D warnings"` 重切：
   - 編不過、指定的測試根本沒跑到的有 18 把，改了切法。
   - 真的沒咬到的舊刀有 5 把：同一條規則有兩道檢查、測試裡另有東西也擋著、切法自己又繞回原樣。都補了測試或改刀，產品沒有少做什麼。
2. `work_folder_restart` 這支測試在 Linux 一直紅，因為 Codex 的沙盒開發只有 macOS 有。兩邊各自寫死該回的理由，10 把刀在 Linux 也跑得到了。
3. `work_folder` 兩個單元測試改成合 Windows 的路徑寫法（真的 Windows 還沒跑過）。

## 踩到的坑
- 跑刀引擎自己不開 `-D warnings`。改切法時讓原本的名字還有用到，例如 `(x && false)`、`(x || true)`。
- 刀「紅了」還不夠，要對紅的理由：有一把紅在相反的那一點，改過才紅在刀寫的那一點。
- 一次編三份以上 aibd 的測試，15 GB 記憶體會不夠，被系統停掉的看起來像「沒咬到」。

## 還沒做完
- 重切剩下的刀；整包 aibd 測試；三個系統的語法檢查；做出最後提交。
- 真的 Windows 要等最後提交進 #1038 才跑。**Mac 還沒驗。**

## 下一步
切完 → 查三個系統的語法 → 定最後提交 → 推 `-final` → 等 #1038 的跑刀自己停 → 同一個提交快轉進 #1038。
