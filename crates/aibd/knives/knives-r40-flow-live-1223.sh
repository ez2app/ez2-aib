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
echo "knives-r40-flow-live-1223: 全咬"
