#!/usr/bin/env bash
# aib-knives: os=unix
# ae921 左上標題打字展開時右邊計數膠囊漸隱、回 AIB 漸現 (Andy 12-01 09:36)
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.js: $1" >&2; }; }
# BRIB1 拿掉隱藏類別(不切換 .brandon)
k "if (bar && bar.classList) bar.classList.toggle('brandon', hide);" "if (bar && bar.classList) bar.classList.toggle('brandon', false);"
# BRIB2 拿掉結束時移除(最後一格 AIB 仍維持隱藏)
k "S.brandHide = f.t != null && i < frames.length; brandPaint();" "S.brandHide = f.t != null; brandPaint();"
if [ -n "$KNIFE_MISS" ]; then
  echo "KNIFE-FAILED" >&2
  exit 1
fi
