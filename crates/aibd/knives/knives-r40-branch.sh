#!/usr/bin/env bash
# aib-knives: os=unix
# 席位設定窗的「從這裡分出新席」r40-branch.js:先看再開、從最低權限開始、再按不會多開一位。
# 每把弄壞一處,它自己那一條要紅(knife.py 照「test branch::<名字> ... FAILED」認)。從倉根跑;只要 node,不用 cargo。
set -eu
umask 022  # self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
b() { python3 -I scripts/knife.py apps/web/dist/r40/r40-branch.js "$1" "$2" --expect-fail "branch::$3" \
        -- node --no-concurrent-sparkplug apps/web/test/r40-branch.test.cjs; }
# BP1 打開設定窗就自己去讀
b "ST.ver = o.ver; inject(); }, inject" "ST.ver = o.ver; inject(); look(); }, inject" nothing_is_asked_or_opened_until_it_is_pressed
# BP2 看完自己就開了
b "Math.random().toString(36).slice(2, 8);" "Math.random().toString(36).slice(2, 8); go();" nothing_is_asked_or_opened_until_it_is_pressed
# BP3 aibd 不會的也畫出來
b "A.includes(LOOK) && A.includes(GO)" "A.length > 0" an_aib_without_it_shows_nothing
# BP4 舊席的字當網頁碼畫
b "\${esc(s.text || '')}</pre>" "\${s.text || ''}</pre>" what_goes_along_is_said_before_it_is_opened
# BP5 同人格已經能連到哪裡沒說
b "(net.length ? " "(net.length > 9 ? " what_goes_along_is_said_before_it_is_opened
# BP6 舊席關掉的沒說
b "(off.length ? " "(off.length > 9 ? " what_goes_along_is_said_before_it_is_opened
# BP7 拿不到人格卡的那幾家也說會帶人格
b "['grok', 'copilot', 'agy']" "['copilot', 'agy']" what_is_not_there_is_said
# BP8 讀不到的交接單說成沒有寫
b "s.note_unread ? " "s.note_unread && !s.turns && s.status === 0 ? " what_is_not_there_is_said
# BP9 權限照抄舊席
b "B.look = r; B.st = 'card';" "B.look = r; B.st = 'card'; B.mode = r.source.mode;" it_opens_lowest_unless_work_is_picked
# BP10 別的權限也收
b "['safe', 'work'].includes(t.value)" "t.value" it_opens_lowest_unless_work_is_picked
# BP11 再按一次換了鑰匙(會多開一位)
b "const L = B.look, c = B.c; B.st = 'go';" "const L = B.look, c = B.c; B.key += 'x'; B.st = 'go';" sent_again_it_is_the_same_open
# BP12 第一句沒送到卻說送出了
b "['delivered', 'pending', 'queued'," "['failed', 'delivered', 'pending', 'queued'," sent_again_it_is_the_same_open
# BP13 換過對話了還能照舊的開
b "(w === 'branch_source_changed' || " "(" another_conversation_is_looked_at_again_first
# BP14 正在開還能再按
b "if (!B.look || !B.key || B.st === 'go' || B.stale) return;" "if (!B.look || !B.key || B.stale) return;" one_press_is_one_open_and_a_hurry_opens_no_second
# BP15 人去看別席,結果沒人知道
b "if (now() !== c && typeof notify" "if (!c && typeof notify" the_result_is_told_when_the_window_shows_another
# BP16 這一位的卡畫在別席的窗裡
b "const h = B.c === c ? body() : '';" "const h = body();" the_result_is_told_when_the_window_shows_another
# BP17 一直重寫(觀察器會叫它自己,整頁鎖死)
b "if (p && p.__h === h) return;" "if (p && p.__h === h + ' ') return;" what_is_the_same_is_not_written_again
# BP18 少一種語言的字
b "'收起來': '닫기'," "" every_line_is_there_in_every_language
# BP19 答案掉了就說沒有開
b "sure = e && e.status >= 400 && e.status < 500;" "sure = true;" a_lost_answer_is_not_said_to_be_a_refusal_and_keeps_its_key
# BP20 關掉再看一次換了鑰匙(可能多開一位)
b "KEEP[c] && KEEP[c].tag === r.tag" "KEEP[c] && !KEEP[c].tag" a_lost_answer_is_not_said_to_be_a_refusal_and_keeps_its_key
# BP21 開好的席說成沒有開
b "B.err = B.done ? " "B.err = B.done && !w ? " an_opened_seat_is_never_said_not_to_be
# BP22 第一次說的「沒有帶過去」再送之後不見了
b "if (B.done && r.branch && !r.branch.left_out)" "if (!B.done && r.branch && !r.branch.left_out)" an_opened_seat_is_never_said_not_to_be
# BP23 交接單太長沒說
b "(s.note_long ? " "(s.note_long === 1 ? " what_is_not_there_is_said
