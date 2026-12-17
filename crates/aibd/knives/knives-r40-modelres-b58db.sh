#!/usr/bin/env bash
# aib-knives: os=any
# r45 換模型 / 換品牌按完驗證後結果看得到(b58db 12-17;aeb5c r44 實走 L,9ad07 C):刀照目標檔分，錨 r40-model.js、r40-brand.js 收尾那幾行
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面寫守這一處的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# MR1 換模型做完不把設定窗開回來(r45_model_result_visible)
k r40/r40-model.js "tell(sid, note.text, note.bad); reopen(a.code);" "tell(sid, note.text, note.bad);"
# MR2 換模型的結果不在對話留一行(r45_model_result_visible)
k r40/r40-model.js "tell(sid, note.text, note.bad); reopen(a.code);" "reopen(a.code);"
# MR3 換品牌做完不把設定窗開回來(r45_model_result_visible)
k r40/r40-brand.js "tell(sid, note.text, note.bad); reopen(o.code);" "tell(sid, note.text, note.bad);"
# MR4 別的窗開著也硬把設定窗開回來(r45_model_result_visible)
k r40/r40-model.js "(sp ? S.sp === code : !(b && b.children.length))" "(true)"
# MR5 換好那一句 20 秒就不見(r45_model_result_visible)
k r40/r40-model.js "tr('已換成 {m},重新啟動中', { m: nameOf(a.b, a.m) }), bad: false, until: Date.now() + 60000 };" "tr('已換成 {m},重新啟動中', { m: nameOf(a.b, a.m) }), bad: false, until: Date.now() + 20000 };"
# MR6 設定窗:第一次被後來那次取代也寫「沒換成」(18992 model_superseded;r45_model_superseded_r40)
k r40/r40-model.js "if (c === 'model_superseded') note = {" "if (c === 'x_superseded') note = {"
# MR7 席窗「換模型」:被取代當成失敗(r45_model_superseded_ws)
k ws.js "if (c === 'model_superseded') return { keep: false, calm: true," "if (c === 'x_superseded') return { keep: false, calm: true,"
# MR8 席窗:被取代那句寫成紅字(r45_model_superseded_ws)
k ws.js "f.calm ? undefined : 'err');" "'err');"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-r40-modelres-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-r40-modelres-b58db: 全咬"
