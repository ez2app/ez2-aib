#!/usr/bin/env bash
# aib-knives: os=any
# 送出紀錄的三個後端新欄位(9ad07 q_cdeb89d1 / q_2b5af878;18992 q_4cf01201;b58db r45):每一把改壞 apps/web/dist 一處,
# 要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面寫守這一處的那一條。
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼。
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# SF1 讀清單時 counting {on:false} 沒記下,那一行不出(r45_hist_counting_read)
k ws.js "CT.counting = r && r.counting && r.counting.on === false ? String(r.counting.why || '') || 'other' : null;" "CT.counting = null;"
# SF2 原因直接露代號 key_wrong_length(r45_hist_counting_off_line)
k ws.js "const ctOffWhy = (w) => ctK(w === 'key_wrong_length' || w === 'key_unreadable' ? w : 'other');" "const ctOffWhy = (w) => w;"
# SF3 有在記 / 舊後端沒帶也出那一行(r45_hist_counting_off_line)
k ws.js '${CT.counting ? `<div class="cthoff" role="status">' '${1 ? `<div class="cthoff" role="status">'
# SF4 送出回的 counting_off 不理(r45_hist_counting_from_send)
k ws.js "if (h && Object.prototype.hasOwnProperty.call(h, 'counting_off')) CT.counting =" "if (false) CT.counting ="
# SF5 送出回 counting_off:null(又在記了)那一行不收(r45_hist_counting_from_send)
k ws.js "typeof h.counting_off === 'string' && h.counting_off ? h.counting_off : null; //" "h.counting_off || CT.counting; //"
# SF6 全部清掉但備份沒刪(not_cleared)不說(r45_hist_backup_not_cleared_said)
k ws.js "if (r.backup === 'not_cleared') say(ctK('bk'), 'err'); " ""
# SF7 清空時備份資料夾不是一般資料夾,只說「沒清成:代號」(r45_hist_backup_not_plain_said)
k ws.js "if (ctNotPlain(e)) { say(ctNotPlainText(e), 'err'); return; } " ""
# SF8 不說是哪個資料夾(r45_hist_backup_not_plain_said)
k ws.js "ctK('nplain').replace('{path}', String((e && e.body && e.body.path) || '?'))" "ctK('nplain')"
# SF9 讀清單撞到備份資料夾不是一般資料夾,紅字那行不出(r45_hist_counting_read)
k ws.js "CT.histErr = ctNotPlain(e) ? ctNotPlainText(e) : '';" "CT.histErr = '';"
# SF10 讀出來的錯那行沒畫(r45_hist_counting_off_line)
k ws.js '${CT.histErr ? `<div class="cthoff bad" role="alert">' '${0 ? `<div class="cthoff bad" role="alert">'
# SF11 換英文還是中文(r45_hist_fields_four_langs)
k ws.js "const ctK = (k) => (CTK[typeof askLang === 'function' ? askLang() : 'zh-TW'] || CTK['zh-TW'])[k]" "const ctK = (k) => (CTK['zh-TW'])[k]"
# SF12 韓文少一句(r45_hist_fields_four_langs)
k ws.js "other: '원인 불명', " ""
# SF13 讀不出那行不是紅字(r45_hist_fields_four_langs)
k ws.css ".cthoff.bad{color:var(--red)}" ".cthoff.bad{}"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-sent-fields-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-sent-fields-b58db: 全咬"
