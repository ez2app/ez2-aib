#!/usr/bin/env bash
# 對話區跟不跟新輸出捲(39ac5 12-07;Andy「往上拉時會一直被拉下來」,5b560 派):只看使用者有沒有往上捲。
# 往上捲一下就鬆開;捲回最底(2 px 內)或按「回到最新」才再跟;換窗重設。舊的「離底部 30 px 內就當貼底」拿掉。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, tl_* / tlcap_*) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kf() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# S1 重畫時又用離底部 30 px 判貼底
kf ws.js 'return t ? { top: t.scrollTop, atEnd: !S.tlFree } : null; })();' 'return t ? { top: t.scrollTop, atEnd: t.scrollTop + t.clientHeight >= t.scrollHeight - 30 } : null; })();'
# S2 只畫 200 列的貼底也回到 30 px
kf ws.js '    const atEnd = !old || !S.tlFree;' '    const atEnd = !old || old.scrollTop + old.clientHeight >= old.scrollHeight - 30;'
# S3 往上捲不鬆開
kf ws.js 'else if (!fresh && y < tlScrolled.y) S.tlFree = true;' ';'
# S4 捲回最底不再跟
kf ws.js '    if (end) S.tlFree = false; else if' '    if (false) S.tlFree = false; else if'
# S5 換了新節點的第一下就判往上(重畫時的寫回被當成使用者往上捲)
kf ws.js 'else if (!fresh && y < tlScrolled.y)' 'else if (y < (tlScrolled.y || 1e9))'
# S6 沒有「回到最新」鈕
kf ws.js "    if (x.closest('[data-tlend]')) return tlEnd();" ''
# S7 換窗沒重設
kf ws.js 'S.tlWin = {}; S.tlFree = false; S.mode = m;' 'S.tlWin = {}; S.mode = m;'
# S8 滾輪往上沒鬆開(捲動事件前就來的重畫)
kf ws.js "  el.addEventListener('wheel', (e) => { if (e.deltaY < 0" "  el.addEventListener('wheel', (e) => { if (false"
