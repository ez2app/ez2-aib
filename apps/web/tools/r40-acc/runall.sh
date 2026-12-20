#!/bin/bash
# 跑全部 15 支(照 run40.sh 分三組並行,同 port 的排在同一組)。用法: runall.sh <index.html 或任意字串>
cd /tmp/r40walk; F="$1"; export R40_OUT="${R40_OUT:-/tmp/r40run}"; mkdir -p "$R40_OUT/log"
( for g in "" b; do timeout 900 node walk40$g.mjs "$F" > "$R40_OUT/log/w40$g.txt" 2>&1; done ) &
( for g in c f g h l n p s t; do timeout 900 node walk40$g.mjs "$F" > "$R40_OUT/log/w40$g.txt" 2>&1; done ) &
( for g in m r u x; do timeout 900 node walk40$g.mjs "$F" > "$R40_OUT/log/w40$g.txt" 2>&1; done ) &
wait
for f in "$R40_OUT"/log/w40*.txt; do printf "%s ok=%s fail=%s\n" "$(basename $f)" $(grep -c '^ok' $f) $(grep -c '^FAIL' $f); done
ls "$R40_OUT/shots"/*.png | wc -l
