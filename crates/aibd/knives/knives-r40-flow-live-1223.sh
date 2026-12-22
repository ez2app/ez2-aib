#!/usr/bin/env bash
# aib-knives: os=any
# 專案六站接到能用(乙線 12-23):apps/web/dist/r40/r40-flow-live.js、r40-flow-data.js 的「一個專案都沒有」、r40-flow-core.js。
# 每把弄壞一處,它自己那一條要紅(knife.py 照「test flowlive::<名字> ... FAILED」認)。只要 node,不用 cargo;全部一分鐘內。
# 從倉根跑。
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
f() { python3 -I scripts/knife.py apps/web/dist/r40/r40-flow-live.js "$1" "$2" --expect-fail "flowlive::$3" \
        -- node --no-concurrent-sparkplug apps/web/test/r40-flow-live.test.cjs; }
d() { python3 -I scripts/knife.py apps/web/dist/r40/r40-flow-data.js "$1" "$2" --expect-fail "flowlive::$3" \
        -- node --no-concurrent-sparkplug apps/web/test/r40-flow-live.test.cjs; }
c() { python3 -I scripts/knife.py apps/web/dist/r40/r40-flow-core.js "$1" "$2" --expect-fail "flowlive::$3" \
        -- node --no-concurrent-sparkplug apps/web/test/r40-flow-live.test.cjs; }
# FL1 外掛關著,後端說 plugin_off 也不停
f "    if (r.status === 409 && o.code === 'plugin_off') turnOff();" "" plugin_off_shows_no_stations_and_sends_nothing
# FL2 外掛關著還會動:送出那一關拿掉
f "    if (LV.off) return { ok: false, status: 409, code: 'plugin_off', body: {} }; // 外掛關了:什麼都不送" "" plugin_off_shows_no_stations_and_sends_nothing
# FL3 開 AI 之前不再問外掛還開著沒有(中途被關照樣開)
f "    await call('GET', D + '/projects'); // 開席這個動作不歸外掛管" "    // 開席這個動作不歸外掛管" switched_off_midway_stops_before_a_seat_is_opened
# FL4 外掛關著,六站那一排還在
f "\$i('nav').hidden = true; \$i('rule').hidden = true;" "" plugin_off_shows_no_stations_and_sends_nothing
# FL5 一個專案都沒有:不讀規章,「開始討論」畫不出來(第一個專案開不了)
d "    if (!pid) { const l = await g(\`\${D}/rulebooks\`); put({ rb: rb(l, await booksOf(l, g), 'builtin:general', null) }); return R; }" "    if (!pid) return R;" the_rulebooks_are_read_with_no_project_yet
# FL6 第一句話沒留著
f "    hold({ pid, t, auto: 1 }); toProject(pid);" "    toProject(pid);" the_first_sentence_is_kept_until_it_is_sent
# FL7 開不了的品牌也按得下去
f "b.disabled = !!no || !!LV.opening;" "b.disabled = !!LV.opening;" with_no_ai_one_is_invited_here_and_the_words_stay
# FL8 本人同意後換一把新鑰匙(同一件事做兩次)
f "Object.assign({}, body, { idem_key: key, ticket: r.body.ticket })" "Object.assign({}, body, { idem_key: newKey(), ticket: r.body.ticket })" a_finger_answer_sends_the_same_key_with_the_ticket
# FL9 本人沒同意也照送
f "      if (said !== 'approved') { delete KEYS[sig]; return { ok: false, status: 403, code: 'denied', body: {} }; }" "" a_refused_finger_sends_nothing_more
# FL10 斷線後同一件事換鑰匙
f "    if (r.code !== 'offline') delete KEYS[sig];" "    delete KEYS[sig];" a_cut_line_sends_the_same_key_again
# FL11 AIB 說的「下一步」不認得,頁面自己編一句
f "if (!x || !own(SAY, x.kind)) return null;" "if (!x) return null;" the_next_step_is_the_one_aibd_says
# FL12 頁面用計時器一直問
f "  let tm = 0, busy = null, dirty = false;" "  let tm = 0, busy = null, dirty = false; const again = () => setInterval(poke, 5000);" no_clock_reads_and_no_judging_in_the_page
# FL13 日文少一句
f "      '這位 AI': 'この AI'," "" the_words_are_there_in_four_languages
# FL14 拆解出來的大項被標成小項
c "n.kids.every((x) => x.k !== '任務')) n.k = '大項';" "n.kids.every((x) => x.k !== '任務')) n.k = '小項';" a_big_item_of_a_breakdown_is_not_a_small_one
# FL15 有人格卡的電腦,自動停在第一張(或寫死內建那張)
f "  const onlyCard = () => (LV.noCards ? 'aib000' : LV.personas.length === 1 && LV.personas[0].builtin === true ? LV.personas[0].uid : '');" "  const onlyCard = () => (LV.noCards ? 'aib000' : LV.personas[0] ? LV.personas[0].uid : '');" a_computer_with_cards_has_the_person_choose_one
# FL16 新專案自動拉走正在做別的事的 AI
f "    LV.pick = []; LV.auto =" "    LV.pick = LV.seats.filter(canNote).slice(0, 1).map((s) => s.seat_id); LV.auto =" a_new_project_takes_no_ai_that_is_at_other_work
# FL17 剛請來的那一位沒有接著開始
f "if (mine && LV.auto &&" "if (false && LV.auto &&" the_one_invited_here_starts_the_talk_by_itself
# FL18 停著的也勾得到
f "c.disabled = LV.talking || off(s);" "c.disabled = LV.talking;" a_stopped_ai_cannot_be_chosen_and_can_be_started_again
# FL19 拆解沒動,沒有「再請它拆」
f "    if (x.kind === 'ask_breaker') return [t, tr('再請它拆'), askBreaker];" "" a_breaker_that_did_not_start_can_be_asked_again
# FL20 沒有拆解也帶人去「確認怎麼試」(焦點落在「先不做」)
f "!!(LV.split && LV.split.breakdown && arr(" "!!(LV.split && arr(" confirm_them_leads_only_to_its_own_button
# FL21 任務沒交成,再按一次又開一位
f "let id = X.left && X.left.seat, T1" "let id = '', T1" tasks_not_given_are_given_to_the_same_reviewer
# FL22 勾了第二位,不在組隊站就不開
f "if (!X.armed || !X.want || X.busy) return;" "if (!X.armed || !X.want || X.busy || pg !== 3) return;" the_second_reviewer_is_opened_on_whatever_station
# FL23 認不得的原因,把後端的英文原句放出來
f "return tr('原因 AIB 沒說清楚'); };" "return LV.code; };" a_reason_it_does_not_know_is_said_plainly
# FL24 用 API Key 說成訂閱
f "a.method === 'api_key' ? " "a.method === 'x' ? " it_is_said_which_account_the_new_one_runs_on
# FL25 沒讀到,把舊的當成現在的
f "LV.stale = !x && !!LV.next;" "LV.stale = false;" what_could_not_be_read_now_is_said_to_be_old
# FL26 新專案打第一句時,別的 AI 有動靜就整塊重畫,字不見
f "if (LV.on && stay && !must && typing()) {" "if (LV.on && stay && !must && !demo && typing()) {" what_is_being_typed_is_not_drawn_over
# FL27 單行的格子不算在打字
f "|| (a.tagName === 'INPUT' && " "|| (false && " what_is_being_typed_is_not_drawn_over
# FL28 選了人格卡,畫面沒有跟著換
f "function drawNow() { LV.must = true; draw(1); }" "function drawNow() { draw(1); }" what_is_being_typed_is_not_drawn_over
# FL29 計畫裡有第二位的名字就把卡收掉,其實沒有人開
f "(!L.length && !Q.can_add && twoRows())" "(plan && plan.reviewer2)" a_plan_with_two_reviewers_still_shows_the_one_that_is_not_open
# FL30 輪到的那一位停著,沒有再啟動
f "    if (x.kind === 'seat_off' && x.seat) return [t, tr('再啟動'), () => again(x.seat)];" "" whose_turn_it_is_and_stopped_is_said_and_started_here
# FL31 不在討論裡的選了也不讓它加進來
f "seat: id, join: true, lang: lg() }" "seat: id, lang: lg() }" one_that_is_gone_is_replaced_by_one_from_outside_the_talk
# FL32 換了拆解的人,AIB 已經寄信請它拆,頁面又請一次:它收到兩封
f "LV.openBad = !r.ok; // 換好" "LV.openBad = !r.ok; if (what !== 'talk') await act({ type: 'dev_flow_breakdown_ask', project: FL.project }); // 換好" one_that_is_gone_is_replaced_by_one_from_outside_the_talk
# FL33 照舊草稿拆的那一份,確認鈕還按得下去
f "if (old && !b.disabled) {" "if (false) {" an_older_drafts_breakdown_is_said_and_its_buttons_do_nothing
# FL34 起不來的原因都說成沒說清楚
f "c0 === 'restart_refused' && own(WHY, m) ? m : c0" "c0" why_a_stopped_one_did_not_come_up_is_said
# FL35 已經在跑,說成沒有再啟動
f "const up = r.ok || r.code === 'seat_running';" "const up = r.ok;" why_a_stopped_one_did_not_come_up_is_said
# FL36 交到一半那一位收起來了,還一直交給它
f "!seatRow(LV.rev.left.seat)) LV.rev.left = null;" "!seatRow(LV.rev.left.seat)) LV.rev.busy = false;" tasks_not_given_are_given_to_the_same_reviewer
# FL37 做好的沒合回,只說不給按
f "    if (x.kind === 'merge_left' && x.item) return [t, tr('去合回'), () => openCard({ id: x.item })];" "" work_accepted_and_not_merged_is_said_at_the_end
# FL38 AIB 說得出誰開了,還另外擺一張開第二位的卡
f "    if (byTeam()) return [];" "" where_aibd_says_who_is_open_the_team_button_opens_the_rest
# FL39 「下一步」指到一張不會出現的卡
f "if (x.kind === 'reviewers' && byTeam())" "if (false)" where_aibd_says_who_is_open_the_team_button_opens_the_rest
# FL40 按了同意,自己又多開一位
f "if (byTeam()) X.armed = false; " "" where_aibd_says_who_is_open_the_team_button_opens_the_rest
echo "knives-r40-flow-live-1223: 全咬"
