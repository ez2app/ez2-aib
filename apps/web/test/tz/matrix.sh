#!/bin/bash
# 時區 × 日期矩陣(b58db,9ad07 C9 (f)):5 個時區(印度差半小時)× 4 種日期(今天、+1 天、+30 天、跨年 2027-01-01 00:30 台北),每組跑一次指定的 node 測試。
# 用法(在 apps/web 底下):bash test/tz/matrix.sh [測試檔,預設 test/ws-static.test.cjs] [輸出資料夾,預設新開一個暫存夾]
# 每行印:時區 日期 rc= 第一條紅的 reason 與最後一行;全部 rc=0 才算過。
set -u
W=$(cd "$(dirname "$0")/../.." && pwd); TST=${1:-test/ws-static.test.cjs}; PRE="$W/test/tz/shift.cjs"; OUT=${2:-$(mktemp -d "${TMPDIR:-/tmp}/tzmatrix-XXXX")}; mkdir -p "$OUT" || exit 2
one() { local tz=$1 tag=$2 env=$3; local f="$OUT/$(basename "$TST" .cjs)-${tz//\//_}-$tag.txt"; (cd "$W" && env TZ="$tz" $env nice node -r "$PRE" "$TST" > "$f" 2>&1); local rc=$?; echo "$tz $tag rc=$rc $(grep -m1 -o 'reason: [^ ]*' "$f") $(tail -1 "$f" | cut -c1-60)"; }
for tag in now d1 d30 newyear; do
  case $tag in now) e="AIB_SHIFT_DAYS=0";; d1) e="AIB_SHIFT_DAYS=1";; d30) e="AIB_SHIFT_DAYS=30";; newyear) e="AIB_SHIFT_TO=2027-01-01T00:30:00+08:00";; esac
  for tz in Pacific/Kiritimati America/Los_Angeles UTC Asia/Taipei Asia/Kolkata; do one "$tz" "$tag" "$e" & done; wait
done
echo "輸出在 $OUT"
