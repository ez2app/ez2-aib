#!/usr/bin/env bash
# aib-knives: os=any
# r45 指令跟 CLI 一樣(b58db 12-17,Andy 20:57;9ad07 派):刀照目標檔分，只錨 r40-cmd.js、ws.js 那兩處、r40-i18n 那幾句
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面寫守這一處的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# CM1 名字不寬鬆(空白 / 點 / 橫線照算;r45_cmd_match)
k r40/r40-cmd.js "replace(/[\s._\-]+/g, '')" "replace(/[_]+/g, '')"
# CM2 只打家族名(fable)對不到(r45_cmd_match)
k r40/r40-cmd.js "const pre = L.filter((m) => keys(m).some((x) => x && x.startsWith(k))); if (pre.length) return pre;" ""
# CM3 對不到也照送(r45_cmd_enter;M-a 後錨點跟 modelCmd 的 open)
k r40/r40-cmd.js "    open(s, H.length ? H : L, miss(c.arg, H.length), true);" "    if (!H.length) return void setModel(s, { id: c.arg.trim() }); open(s, H, miss(c.arg, H.length), true);"
# CM4 單打 /model 不跳選單(r45_cmd_model_version_shown;M4 後錨點跟 modelCmd,原本守它的 r45_cmd_enter 改成走 seat_model_set)
k r40/r40-cmd.js "      open(s, L, '', true); return;" "      return;"
# CM5 對到了不換成 CLI 認得的 id,照打的字送 seat_model_set(r45_cmd_enter;M4 後錨點跟 modelCmd)
k r40/r40-cmd.js "else setModel(s, m); return; }" "else setModel(s, { id: c.arg.trim() }); return; }"
# CM6 這裡不能用的照送(r45_cmd_enter;斜線放行後送出鈕那條也有同一句,錨點帶到下一行的 Enter 那條)
k r40/r40-cmd.js $'    if (Object.prototype.hasOwnProperty.call(NOT_HERE, c.name)) {\n      e.preventDefault();' $'    if (false) {\n      e.preventDefault();'
# CM7 指令送出後沒有那一行(r45_cmd_enter;斜線放行後那一行改寫「已交給」,錨點跟 handed)
k r40/r40-cmd.js "const handed = (s, c) => say(s, '已把 /'" "const handed = (s, c) => void (s, '已把 /'"
# CM8 選單選到的沒送出(r45_cmd_picker;M4 後錨點跟 choose)
k r40/r40-cmd.js "    setModel(s, m);" ""
# CM9 共同對話也攔(反方向;r45_cmd_picker)
k r40/r40-cmd.js "return /^seat_/.test(m) ? m : '';" "return m || 'seat_x';"
# CM10 ws.js 沒接結果那一行(r45_cmd_hooked)
k ws.js "actItems(s.seat_id), typeof window !== 'undefined' && window.__r40Cmd ? window.__r40Cmd.rows(s.seat_id) : [], " "actItems(s.seat_id), "
# CM11 指令那幾句不在翻譯表(r45_cmd_lang)
k r40/r40-i18n.js "    ['── 已換成 {x} · 只有這次對話 ──', [" "    ['── 已換成 {x} · 只有這一次 ──', ["
# CM12 當場換也一律問「會重新啟動」(r45_model_live)
k r40/r40-model.js "if (p === false) return go();" ""
# CM13 比較貴沒寫(afb95 條件;r45_model_live)
k r40/r40-model.js "? tr('從 {a} 換成 {b} · 比較貴'," "? tr('從 {a} 換成 {b}',"
# CM14 不知道貴不貴當成不貴(不問就換;r45_model_live)
k r40/r40-model.js "return a == null || c == null ? null : c > a;" "return a == null || c == null ? false : c > a;"
# CM15 當場換好了沒照 aibd 回的路寫(r45_model_live;39ac5 r45 P3 改錨點)
k r40/r40-model.js "text: doneText(r, nameOf(a.b, a.m))" "text: doneText({}, nameOf(a.b, a.m))"
# CM16 送出前就說「已換成」(afb95 N1;r45_cmd_enter;M4 後錨點跟 setModel)
k r40/r40-cmd.js "say(s, '換成 ' + (m.label || m.id) + ':送出中…');" "say(s, '已換成 ' + (m.label || m.id) + ' · 只有這次對話');"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-r40-cmd-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-r40-cmd-b58db: 全咬"
