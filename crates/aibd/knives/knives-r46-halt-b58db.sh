#!/usr/bin/env bash
# aib-knives: os=any
# r46 整艙停發那一條與「繼續」(b58db 12-19;9ad07 派):錨 r40-halt.js、ws.js slotsTake、r40-data.js、r40-i18n 那幾句
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面寫守這一處的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# HL1 卡畫了沒有鈕(r46_halt_card)
k r40/r40-halt.js "c.actions.includes('resume'))" "c.actions.includes('x'))"
# HL2 別種卡也畫成停發(r46_halt_card)
k r40/r40-halt.js "c.card_id.startsWith(PRE) && " ""
# HL3 艙名沒跳脫(r46_halt_two_cabins)
k r40/r40-halt.js 'num">${esc(c.cabin)}<' 'num">${c.cabin}<'
# HL4 送錯動作(r46_halt_resume)
k r40/r40-halt.js "type: 'talk_resume', card_id: id" "type: 'talk_resume', id: id"
# HL5 按成功了，對話框再送舊清單又閃回來(r46_halt_resume)
k r40/r40-halt.js "if (ok) { gone.add(key(c));" "if (ok) {"
# HL6 又停一次，卡不出來(r46_halt_resume)
k r40/r40-halt.js "const key = (c) => c.id + '|' + c.since;" "const key = (c) => c.id;"
# HL7 別的視窗交來的也收(r46_halt_resume)
k r40/r40-halt.js "if (!w || e.source !== w) return;" "if (!w) return;"
# HL8 沒送成不說原因(r46_halt_fail_says)
k r40/r40-halt.js "else st.say[id] = failWord(e);" "else st.say[id] = '';"
# HL9 沒送成卻收掉(r46_halt_fail_says)
k r40/r40-halt.js "if (e && e.status === 404) ok = failWord(e);" "if (e) ok = failWord(e);"
# HL10 對話框讀到了不交給外框(r46_halt_hooked)
k ws.js "parent.postMessage({ r40halt: H }, location.origin);" ""
# HL11 外框沒載這支(r46_halt_hooked)
k r40/r40-data.js "hl.src = 'r40-halt.js';" "hl.src = '';"
# HL12 日文的原因露出中文(r46_halt_lang)
k r40/r40-i18n.js "'この区画の AI が 1 時間に {n} 通を超えるメッセージを送り合いました。" "'這一艙 {n} 通"
# HL13 翻譯表收「繼續」兩字，人自己存的句子被翻掉(先紅在 r45_sent_count_four_languages，那條也守同一件事;後面還有 r46_halt_keeps_peoples_words)
k r40/r40-i18n.js "    '繼續傳信': [" "    '繼續': ['Continue', '続ける', '계속'], '繼續傳信': ["
# HL14 「先收起」收不起來(r46_halt_fold)
k r40/r40-halt.js "if (shut) fold.add(key(c));" "if (shut) ;"
# HL15 收起之後又停一次，還是縮著(r46_halt_fold)
k r40/r40-halt.js "(now.every((c) => fold.has(key(c))) ||" "(fold.size > 0 ||"
# HL16 又蓋回標題和把手(r46_halt_inside_frame)
k r40/r40-halt.js "Math.round(r.top + 52)" "Math.round(r.top + 14)"
# HL17 說明又寫「按繼續」，跟鈕不一樣(r46_halt_card)
k r40/r40-halt.js ".replace('就按繼續', '就按「繼續傳信」')" ""
# HL18 在別的分頁整條蓋住那一頁的鈕(r46_halt_fold)
k r40/r40-halt.js " || (!talk && !peek));" ");"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-r46-halt-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-r46-halt-b58db: 全咬"
