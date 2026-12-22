#!/usr/bin/env bash
# aib-knives: os=unix
# 設定頁的問題回報 r40-report.js:看到的 = 存下的,沒叫就不做、不存。
# 每把弄壞一處,它自己那一條要紅(knife.py 照「test report::<名字> ... FAILED」認)。從倉根跑;只要 node,不用 cargo。
set -eu
umask 022  # self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
r() { python3 -I scripts/knife.py apps/web/dist/r40/r40-report.js "$1" "$2" --expect-fail "report::$3" \
        -- node --no-concurrent-sparkplug apps/web/test/r40-report.test.cjs; }
s() { python3 -I scripts/knife.py apps/web/dist/r40/r40-set.js "$1" "$2" --expect-fail "report::$3" \
        -- node --no-concurrent-sparkplug apps/web/test/r40-report.test.cjs; }
# RP1 存下的不是畫面上那一份
r "encodeURIComponent(R.text); a.download" "encodeURIComponent(R.text.trim()); a.download" what_is_saved_is_what_is_on_the_screen
# RP2 全文當網頁碼畫
r '${esc(R.text)}</pre>' '${R.text}</pre>' what_is_saved_is_what_is_on_the_screen
# RP3 看完自己就存了
r "R.text = r.text; R.file = r.file_name; }" "R.text = r.text; R.file = r.file_name; save(); }" nothing_is_made_or_saved_until_it_is_asked_for
# RP4 沒勾的那一段還是要了
r "filter((p) => R.off.has(p))" "filter((p) => R.off.has(p) && p === 'x')" it_asks_for_what_is_ticked_in_the_pages_language
# RP5 改了要放哪些,舊的那份還能存
r "    drop(); repaint();" "    repaint();" a_changed_choice_takes_the_old_text_away
# RP6 整理到一半還能改
r "    if (R.busy) return;" "    if (R.busy && !on) R.msg = null;" a_choice_cannot_change_while_it_is_being_made
# RP7 檔名是什麼都收
r '/^aib-support-\d{8}-\d{6}Z\.txt$/.test(r.file_name)' 'r.file_name' a_refusal_is_said_and_shows_no_text
# RP8 被拒絕之後鈕一直不能按
r "    R.busy = false; repaint();" "    R.busy = !!R.msg; repaint();" a_refusal_is_said_and_shows_no_text
# RP9 aibd 不會的也畫出來
r "c.acts.includes(ACT)" "c.acts.length" an_aibd_without_the_act_shows_nothing
# RP10 全文又被換一次語言
r '<pre class="r40rpt" data-no-t ' '<pre class="r40rpt" ' every_word_is_there_in_the_other_languages
# RP11 設定頁沒有這一塊
s '${window.r40report ? window.r40report.html() : '"''"'}' '' the_settings_page_has_it_and_never_redraws_it
