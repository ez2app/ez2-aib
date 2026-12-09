#!/usr/bin/env bash
# aib-knives: os=unix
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
k "|| VER_NOW['zh-TW']) + v : '';" "|| VER_NOW['zh-TW']) : '';"
# VT3 鍵盤停不上去
k '${v ? '\'' tabindex="0"'\'' : '\'''\''}' ''
# VT4 首頁沒接上
k '<div class="bar0">${brandHtml()}${counts()}' '<div class="bar0">${counts()}'
# VT5 提示一直開著
kc '.brandt .tip{display:none;' '.brandt .tip{display:block;'
# VT6 只有中文
k "|| VER_NOW['zh-TW']) + v : '';" "&& VER_NOW['zh-TW']) + v : '';"

# VT7 滑鼠點一下提示就一直留著
kc '.brandt.hasver:focus-visible .tip{display:block}' '.brandt.hasver:focus-visible .tip{display:block}.brandt.hasver:focus .tip{display:block}'
# BR1 完整名稱沒打出來
k "const brandWords = () => ['AI Basic', 'AI Best', uiW('brand')];" "const brandWords = () => ['AI Basic', 'AI Best'];"
# BR2 太快(廣告感)
k 'hold: 2350, first: 1500' 'hold: 200, first: 1500'
# BR3 減少動態照播
k "matchMedia('(prefers-reduced-motion: reduce)').matches) return false; }" "matchMedia('(prefers-reduced-motion: reduce)').matches) return true; }"
# BR4 打字中照播
k "(a.tagName === 'INPUT' || a.tagName === 'TEXTAREA') && a.value" "false"
# BR5 有彈窗照播
k 'return !S.add && !(S.upd && S.upd.dlg) && ' 'return true || '
# BR6 一回到分頁就播
k 'Date.now() - S.brandAt >= BRAND_T.again' 'true'
# BR7 重畫整頁動畫就斷
k 'const on = S.brandText != null;' 'const on = false;'
# BR8 開頁不播
k 'S.brandSeen = true; S.brandAt = Date.now(); brandPlay(); }' 'S.brandSeen = true; }'
# BR9 展開那層推到右邊的字
kc '.brandt.big .btype{position:absolute;' '.brandt.big .btype{position:static;'
# BR10 播完那層不收
k 'S.brandRun = null; S.brandText = null; S.brandHide = false; return brandPaint();' 'S.brandRun = null; S.brandHide = false; return brandPaint();'
# BR11 開頁不等就蓋上
k "const out = [{ t: null, ms: BRAND_T.first }];" "const out = [{ t: 'AIB', ms: BRAND_T.first }];"
# BR12 打字太快
k 'type: 150, jitter: 20' 'type: 70, jitter: 20'
# BR13 鍵盤 Enter / 空白不算看過
k "document.addEventListener('keydown', (e) => { if (typeof updKeyBrand === 'function') updKeyBrand(e); });" ''
# BR14 只認空白、Enter 不算
k "(e.key !== 'Enter' && e.key !== ' ')" "(e.key !== ' ')"
# BR15 空白鍵讓頁面往下捲
k "if (e.key === ' ' && e.preventDefault) e.preventDefault(); updMarkSeen();" "updMarkSeen();"
# BR16 組字中按 Enter 也算
k "|| (typeof imeBusy === 'function' && imeBusy(e))) return false; if (e.key === ' '" ") return false; if (e.key === ' '"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-vertip-fc7f9: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-vertip-fc7f9: 全咬"
