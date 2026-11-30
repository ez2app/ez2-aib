#!/usr/bin/env bash
# fc7f9 版本號提示片 1(Andy 11-30):左上品牌字 hover / 焦點顯示目前版本
# k / kc broken turn the_page_is_checked_without_a_browser (ws-static) red.
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.js: $1" >&2; }; }
kc() { python3 -I scripts/knife.py apps/web/dist/ws.css "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.css: $1" >&2; }; }
# VT1 版本字不檢查形狀
k '&& /^[0-9A-Za-z.+_-]{1,40}$/.test(S.version.version) ?' '?'
# VT2 提示沒有版本號
k "|| VER_NOW['zh-TW']) + v;" "|| VER_NOW['zh-TW']);"
# VT3 鍵盤停不上去
k 'class="brandt hasver" tabindex="0"' 'class="brandt hasver"'
# VT4 首頁沒接上
k '<div class="bar0">${brandHtml()}${counts()}' '<div class="bar0">${counts()}'
# VT5 提示一直開著
kc '.brandt .tip{display:none;' '.brandt .tip{display:block;'
# VT6 只有中文
k "|| VER_NOW['zh-TW']) + v;" "&& VER_NOW['zh-TW']) + v;"

# VT7 滑鼠點一下提示就一直留著
kc '.brandt.hasver:focus-visible .tip{display:block}' '.brandt.hasver:focus-visible .tip{display:block}.brandt.hasver:focus .tip{display:block}'
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-vertip-fc7f9: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-vertip-fc7f9: 全咬"
