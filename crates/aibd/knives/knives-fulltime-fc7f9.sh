#!/usr/bin/env bash
# aib-knives: os=unix
# fc7f9 對話時間年-月-日 時:分:秒(Andy 12-03 17:0x);本機時區(Andy 17:1x)、滑過 / 點開帶偏移、一律加年(ebab8 17:03 / 17:06)
# k broken turns the_page_is_checked_without_a_browser (ws-static) red.
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.js: $1" >&2; }; }
# FT1 完整時間掉秒
k "p.h + ':' + p.mi + ':' + p.s : ''; };" "p.h + ':' + p.mi : ''; };"
# FT2 完整時間掉年
k "return p ? p.y + '-' + p.mo + '-' + p.d + ' ' + p.h" "return p ? p.mo + '-' + p.d + ' ' + p.h"
# FT3 格式器寫死時區(不跟本機)
k "new Intl.DateTimeFormat('en-GB', { timeZone: DISP_TZ, year: 'numeric'" "new Intl.DateTimeFormat('en-GB', { timeZone: 'UTC', year: 'numeric'"
# FT4 窄欄時間沒有 title
k "data-tfull=\"\${esc(f)}\"\`} title=\"\${esc(f)}\">" "data-tfull=\"\${esc(f)}\"\`}>"
# FT5 點一下不換完整
k "if (tfx && !tfx.parentElement.closest(TF_ROW)) { tfx.textContent" "if (false) { tfx.textContent"
# FT6 日期收合標題不加年
k "const dayOf = (iso) => { const p = tparts(tMs(iso)); return p ? p.y + '-' + p.mo" "const dayOf = (iso) => { const p = tparts(tMs(iso)); return p ? p.mo"
# FT7 今天以外也只寫時:分
k "p.y === n.y && p.mo === n.mo && p.d === n.d ? p.h" "true ? p.h"
# FT8 時區寫回台北
k "return Intl.DateTimeFormat().resolvedOptions().timeZone || undefined;" "return 'Asia/Taipei';"
# FT9 滑過 / 點開不帶偏移
k "const tfs = (v, short, tap) => { const f = fullTz(v)," "const tfs = (v, short, tap) => { const f = fullT(v),"
# FT10 偏移正負號反
k "return (m < 0 ? '-' : '+') + z(" "return (m < 0 ? '+' : '-') + z("
# FT11 可點列裡點時間也攔下(列不開)
k "if (tfx && !tfx.parentElement.closest(TF_ROW)) {" "if (tfx) {"
# FT12 對話清單的時間給點一下換字
k '<span class="tm">${tfs(t.created, null, false)}</span>' '<span class="tm">${tfs(t.created)}</span>'
[ -z "${KNIFE_MISS}" ]
