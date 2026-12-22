#!/usr/bin/env bash
# aib-knives: os=any
# AI 開發流程各頁(apps/web/dist/dev-flow*.js):2026-12-23 真機走查走不通的地方。每一把拿掉一道,要讓
# page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面括號是守這一處的 reason。
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# FP1 還沒叫到的那一位,寫成「該領任務」(untold_why_unsaid)
k dev-flow-seats.js 'if (r.untold) return [YOU, own(' 'if (r.untold && !r.seat) return [YOU, own('
# FP2 為什麼沒叫到不說(untold_why_unsaid)
k dev-flow-seats.js 'x.more.concat(x.why, x.called)' 'x.more.concat(x.called)'
# FP3 「再叫一次」連按兩下送兩次(untold_called_twice)
k dev-flow-seats.js 'if (S.calling) return;' 'if (S.calling && !seat) return;'
# FP4 還是沒叫到,寫成叫到了(untold_still_untold_unsaid)
k dev-flow-seats.js 'Number(v.left) > 0 ? W.again_no' 'Number(v.left) > 9 ? W.again_no'
# FP5 沒送成,寫成叫到了(untold_not_sent_unsaid)
k dev-flow-seats.js '!v ? W.again_bad' '!v ? W.again_ok'
# FP6 「等你」帶不到那一位的那一列(untold_not_led_to_its_row)
k dev-flow-shell.js 'x.dataset.seat === a.seat' 'x.dataset.seat !== a.seat'
# FP7 'dfw:go' 把已經開著的專案重開一次(devflow_go_opens_another)
k dev-flow.js 'if (p && p.id && String(p.id) !== openId) openProject(p);' 'if (p && p.id) openProject(p);'
# FP8 信還排著、早就有了、沒有要叫的,都寫成叫到了(untold_said_told_when_it_was_not)
k dev-flow-seats.js 'Number(v.queued) > 0 ? W.again_wait : Number(v.sent) > 0 ? W.again_ok : v.judged === false' 'Number(v.sent) >= 0 ? W.again_ok : v.judged === false'
# FP9 外掛關過、放很久的,寫成沒叫到,不說在等人按(held_not_said_to_wait_for_the_person)
k dev-flow-seats.js "const HELD = { was_off: 'u_was_off', old: 'u_old' };" 'const HELD = {};'
# FP10 AI 拆出來的項目,重開頁面就收起來(side_forgets_what_an_ai_broke_down)
k dev-flow.js '|b_[0-9a-f]{16}-\d{1,3})$/' '|x_[0-9a-f]{16}-\d{1,3})$/'
# FP11 排隊中、停著的,寫成該領任務(queued_looks_like_begun)
k dev-flow-seats.js "const IDLE = { no_place: 'i_no_place', not_running: 'i_not_running' };" 'const IDLE = {};'
# FP12 不知道上限也寫一個數字(places_made_up)
k dev-flow-seats.js "(Number(S.max) > 0 ? fill(W.i_no_place_d, { max: S.max }) : '')" 'fill(W.i_no_place_d, { max: S.max })'
# FP13 組隊只開第一位審查(second_reviewer_not_opened)
k dev-flow-summary.js "concat(['reviewer', 'reviewer2'].filter((k) => p[k])" "concat(['reviewer'].filter((k) => p[k])"
# FP14 送出去的不是真人看過的那一版(page_hands_out_the_tasks_itself)
k dev-flow-summary.js "type: 'dev_flow_team_open', project, version: seen }" "type: 'dev_flow_team_open', project, version: seen + 1 }"
# FP15 資料夾還沒選,只說沒做成(team_not_opened_unsaid)
k dev-flow-summary.js "r.code === 'folder_not_chosen' ? W.c_no_folder" "r.code === 'x' ? W.c_no_folder"
# FP16 AIB 沒收下的任務,當成交代好了(crew_failure_unsaid)
k dev-flow-summary.js 'for (const d of rows) if (d.code) notes' 'for (const d of rows) if (d.code && !d.seat) notes'
# FP17 按下去不先重讀:別頁開過的又去開(old_page_opens_them_again)
k dev-flow-summary.js 'const t = S.team = r.body, p =' 'const t = S.team, p ='
# FP18 位子不夠不說(crew_unsaid)
k dev-flow-summary.js 'if (waits || n > free) {' 'if (waits && n > free + 9) {'
# FP19 人格替人先選好(persona_chosen_for_the_person)
k dev-flow-summary.js "if (none.length) { say(fill(W.c_pick_first" "if (none.length > 99) { say(fill(W.c_pick_first"
# FP20 都不能收整理還是送出去,只說沒做成(talk_refused_with_no_why)
k dev-flow-talk.js 'if (!collects(members[0])) return say(W.e_collect);' ''
# FP21 「我自己記」照樣叫 AI 收(no_way_to_write_it_oneself)
k dev-flow-talk.js 'members, lang, no_collector: true }' 'members, lang }'
# FP22 能收的不排第一位(one_that_cannot_collect_is_first)
k dev-flow-talk.js 'return all.filter(collects).concat(all.filter((x) => !collects(x)));' 'return all;'
# FP23 這一輪說完了還沒交,照樣寫在做(said_to_work_when_it_stopped)
k dev-flow-seats.js 'return r.resting ? [YOU, W.s_resting]' 'return r.resting && !r.seat ? [YOU, W.s_resting]'
# FP24 進度那一列也是(devflow_progress_nobody_works_and_says_so)
k dev-flow.js "const k = p.resting && p.state === 'working' ? 'p_resting'" "const k = p.resting && p.state === 'idle' ? 'p_resting'"
# FP25 組隊單別人改過了,照舊畫面上那張開(opened_from_a_plan_not_seen)
k dev-flow-summary.js 'if (!p || t.team.version !== seen) {' 'if (!p) {'
# FP26 開好了但在排隊的,不說(queued_said_as_working)
k dev-flow-summary.js 'said.concat(queued ? fill(' 'said.concat(queued > 99 ? fill('
# FP27 停著的那一位沒有路去啟動(stopped_with_no_way_to_start)
k dev-flow-summary.js "if (o.state === 'not_running') { const a" "if (o.state === 'x') { const a"
# FP28 一項的「組隊」替人先選人格(devflow_team_persona_chosen_for_the_person)
k dev-flow.js "persona: '', model: '', state:" "persona: ((TEAM.personas || [])[0] || {}).uid || '', model: '', state:"
# FP29 已經派好的不列出來(devflow_team_those_there_unsaid)
k dev-flow.js "TEAM.there = all.length ? fill(W.t_there" "TEAM.there = all.length > 99 ? fill(W.t_there"
# FP30 同名的先開那一位沒有席碼(seat_default_name_not_in_the_page_language 旁的 seat_two_of_one_name_alike)
k dev-flow.js "tail[2] || (brand ? codeOf(o) : '')]" "tail[2] || '']"
# FP31 負責拆解的選單停在清單第一位(breaker_menu_looks_changed)
k dev-flow-split.js "sel.value = [chosen, now].find(" "sel.value = [chosen, ''].find("
# FP32 拆不了的那一位,不說(breaker_that_cannot_unsaid)
k dev-flow-split.js 'const cannot = !!br && br.can === false;' 'const cannot = !!br && br.can === 0;'
# FP33 草稿確認了、沒有拆解來,沒有路再請一次(no_way_to_ask_for_the_breakdown)
k dev-flow-split.js "hidden = !!g.started || (!bd && !g.to_break);" "hidden = !!g.started || !bd;"
# FP34 按下去好幾秒什麼都不說(pressed_and_nothing_said)
k dev-flow-summary.js 'S.acting = true; say(W.s_doing, true);' 'S.acting = true;'
# FP35 AI 拆好了,樹上還寫「還沒有小項」(tree_says_empty_after_the_breakdown)
k dev-flow.js "EV_MADE + '\"')) { loadTree(); pokeSide(); }" "EV_MADE + '\"')) { pokeSide(); }"
# FP36 組隊那一站不說怎麼試還沒確認(team_made_with_no_word_of_the_tests)
k dev-flow-summary.js 'if (unsure.length) {' 'if (unsure.length > 999) {'
# FP37 一項的「組隊」開好了不馬上交任務(devflow_team_not_one_by_one)
k dev-flow.js "if (r.state === 'opened') await teamName(item, r); teamDraw(); }" "teamDraw(); } for (const r of queue) if (r.state === 'opened') await teamName(item, r);"
if [ -n "$KNIFE_MISS" ]; then echo "knives-dev-flow-pages-1223: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-dev-flow-pages-1223: 全咬"
