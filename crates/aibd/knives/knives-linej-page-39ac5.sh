#!/usr/bin/env bash
# aib-knives: os=unix
# 輸出一行只解析一次(39ac5 12-07,9ad07 急件 PERF-idle-cpu-39ac5-1207-r2):turnOf / outItems / workTools / runStream
# 以前每輪把每席最多 4000 行從頭 JSON.parse,真席每席 4–12 MB ⇒ 分頁閒置一直燒。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, linej_*) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# L1 不快取(每次都解析)
k 'if (it._j === undefined) {' 'if (true) {'
# L2 workTools 繞過 lineJ
k 'const j = lineJ(it, p); if (j === null) continue;' 'let j = null; try { j = JSON.parse(p.line); } catch (e) { continue; }'
# L3 壞行不記(每次重解析)
k 'it._j = j;' 'if (j !== null) it._j = j;'
# L4 turnOf 繞過 lineJ
k $'let j = lineJ(it, p);\n      if (j && j.type === \'result\')' $'let j = null; try { j = JSON.parse(p.line); } catch (e) { j = null; }\n      if (j && j.type === \'result\')'
