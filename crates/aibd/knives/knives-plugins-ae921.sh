#!/usr/bin/env bash
# 外掛資訊與主機優化頁面(ae921 11-27;DESIGN-plugins-perf-clean §A/§D)
set -eu
umask 022
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# PLG1 clean_apply 改送 path 而非只送 ids => opt_apply_payload_shape 紅
k '{ ids: pickedItems.map((it) => String(it.id)) }' '{ paths: pickedItems.map((it) => String(it.path)) }'
# PLG2 fpcOpen clean_apply 拿掉 7 天後才空出 / 可救回字樣 => fpcOpen_clean_apply_missing 紅
k "['注意', '7 天後才空出、可救回', true]" "['注意', '已刪除', true]"
# PLG3 trash_changed 不重掃 => trash_changed_must_refresh_items_and_picks 紅
k "if (rs === 'trash_changed') { await optOpen('clean', O.src);" "if (false) { await optOpen('clean', O.src);"
