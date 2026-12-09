#!/usr/bin/env bash
# aib-knives: os=unix
# 清理發版殘留 old_release 與 9 個略過白話原因(ae921 11-28)
set -eu
umask 022
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# DCR1 CLEAN_WHY 拿掉 old_release => clean_old_release_why_missing 紅
k "old_release: 'AIB 舊版殘留'," "old_release: 'old_release',"
# DCR2 optHtml 不查 CLEAN_SKIP 白話原因 => clean_old_release_words_missing 紅
k "CLEAN_SKIP[r] || '其他原因'" "''"
