#!/usr/bin/env bash
# aib-knives: os=unix
# 共用檢查燈 r40-lamp.js 與測試座 testbed(aeb5c 12-16,COUNCIL-r40-chat-next6 開工前第 5、6 項、條件 A / B)。
# 每把弄壞一處，它自己那一條要紅(knife.py 照「test lamp::<名字> / test testbed::<名字> ... FAILED」認)。
# 從倉根跑;只要 node,不用 cargo。
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
l() { python3 -I scripts/knife.py apps/web/dist/r40/r40-lamp.js "$1" "$2" --expect-fail "lamp::$3" \
        -- node --no-concurrent-sparkplug apps/web/test/r40-lamp.test.cjs; }
# LP1 跳過畫成綠
l "    if (s === 'pass' && self) return { st: 'claimed', self };" "    if (s === 'pass' && self) return { st: 'claimed', self };
    if (s === 'skipped') return { st: 'pass', self };" skipped_is_never_green
# LP2 不認得的字(ok / green / passed)當通過
l "    if (typeof s !== 'string' || !STATES.includes(s)) return { st: 'unread', self: false };" "    if (typeof s !== 'string' || !STATES.includes(s)) return { st: ['ok', 'green', 'passed'].includes(s) ? 'pass' : 'unread', self: false };" not_run_and_unknown_words_are_not_green
# LP3 sha 用前綴比(短 sha 也算同一版)
l "typeof raw.sha !== 'string' || raw.sha !== want.sha) return { st: 'stale', self };" "typeof raw.sha !== 'string' || !want.sha.startsWith(raw.sha)) return { st: 'stale', self };" a_sha_that_does_not_match_is_not_this_version
# LP4 結果沒帶 sha 就不比
l "typeof raw.sha !== 'string' || raw.sha !== want.sha) return { st: 'stale', self };" "(typeof raw.sha === 'string' && raw.sha !== want.sha)) return { st: 'stale', self };" a_sha_that_does_not_match_is_not_this_version
# LP5 作者自己填的通過畫成綠
l "    if (s === 'pass' && self) return { st: 'claimed', self };" "" the_author_s_own_word_is_marked_and_never_green
# LP6 作者自報的紅燈不標「作者自報」
l "    const text = W[j.st] + (j.self && j.st !== 'claimed' ? '・' + W.self : '');" "    const text = W[j.st];" the_author_s_own_word_is_marked_and_never_green
# LP7 跳過與讀不到同一句話(看不出是哪一種沒驗)
l "skipped: 'Skipped (not checked)', unread:" "skipped: \"Can't read\", unread:" every_lamp_has_words_in_four_languages
# LP8 原地更新每次都重寫 DOM
l "    if (el.__lamp === key) return false;" "" set_touches_the_dom_only_when_the_result_changes
# LP9 燈的字當 HTML 放
l "'\"><i aria-hidden=\"true\">' + t.glyph + '</i>' + esc(t.text) + '</span>';" "'\"><i aria-hidden=\"true\">' + t.glyph + '</i>' + t.text + '</span><span class=\"r40-lamp-pass\"></span>';" the_html_lamp_is_escaped_and_carries_its_state
python3 -I scripts/knife.py apps/web/dist/r40/r40-extra.css \
  '.r40-lamp-skipped,.r40-lamp-stale,.r40-lamp-claimed{color:var(--dim,#9a9a9a);' \
  '.r40-lamp-skipped,.r40-lamp-stale,.r40-lamp-claimed{color:var(--green,#58c78b);' \
  --expect-fail lamp::only_the_pass_class_is_painted_green -- node --no-concurrent-sparkplug apps/web/test/r40-lamp.test.cjs  # LP10 跳過的燈上了綠色
# 測試座本身(apps/web/test/testbed/):重播或假時鐘鬆了一處 ⇒ testbed.test.cjs 抓壞外掛的那一條要紅(重播不准假綠)
tb() { python3 -I scripts/knife.py "apps/web/test/testbed/$1" "$2" "$3" --expect-fail "testbed::$4" \
        -- node --no-concurrent-sparkplug apps/web/test/testbed.test.cjs; }
# TB1 「不該亮」的檢查點不核
tb testbed.cjs "    if (k.reason === null) { if (b) fails.push(" "    if (k.reason === null) { if (b && false) fails.push(" a_plugin_lit_inside_the_threshold_is_caught
# TB2 亮了就算，不看有沒有寫原因
tb testbed.cjs "    if (!b.title.includes(REASON[k.reason])) fails.push(" "    if (false) fails.push(" a_badge_without_its_reason_or_how_long_is_caught
# TB3 分頁藏起來分鐘照走
tb testbed.cjs "      while (next <= ms) { st.now = next; if (!st.hidden) fire(); else st.ticksHidden++; next += MIN; }" "      while (next <= ms) { st.now = next; fire(); next += MIN; }" the_minute_ticks_once_a_whole_minute_and_stops_while_hidden
# TB4 顯示回來不補叫
tb testbed.cjs "if (was && !st.hidden) fire(); }" "}" the_minute_ticks_once_a_whole_minute_and_stops_while_hidden
# TB5 沒有檢查點的情境算過
tb testbed.cjs "  if (!sc || !Array.isArray(sc.checks) || !sc.checks.length) throw" "  if (!sc || !Array.isArray(sc.checks)) throw" every_scenario_has_checks_and_the_reference_passes_them_all
# TB6 閒置一直叫角標不核
tb testbed.cjs "      if (n > k.calls_since_mark) fails.push(" "      if (false) fails.push(" a_plugin_that_touches_badges_while_idle_is_caught
# TB7 外掛自己開 setInterval 放行
tb run-stuck.cjs "    setInterval: T.noTimers.setInterval," "    setInterval: () => 0," own_timers_and_the_system_clock_are_refused
# TB8 外掛讀系統時鐘放行(fakeDate 換回真的 Date)
tb run-stuck.cjs "    Date: T.fakeDate(env) };" "    Date };" own_timers_and_the_system_clock_are_refused
# TB9 gone 事件沒送給外掛(參考答案的 s9 就紅)
tb testbed.cjs "x.feed({ seat_id: s.gone, gone: true }); }" "}" every_scenario_has_checks_and_the_reference_passes_them_all
# TB10 讀了系統時鐘只記數不判紅
tb testbed.cjs "  if (o.env && o.env.clockReads) fails.push(" "  if (false) fails.push(" own_timers_and_the_system_clock_are_refused
# TB11 「讀不到」那一步沒送給外掛(參考答案的 s13 就紅)
tb testbed.cjs "      if (s.unreadable) x.load([], { code: 'unreadable', status: s.unreadable });" "" every_scenario_has_checks_and_the_reference_passes_them_all
# TB12 在等測試機 / 收據畫成警告級也算過
tb testbed.cjs "    if (LEVEL[k.reason] && b.level !== LEVEL[k.reason]) fails.push(" "    if (false) fails.push(" waiting_for_a_machine_or_a_receipt_lit_is_caught
# TB13 每個頭像的「讀不到」(badge.all)不算進頭像看到的
tb testbed.cjs "    const b = x.badges.get('*') || (k.all ? undefined : x.badges.get(k.seat));" "    const b = k.all ? undefined : x.badges.get(k.seat);" every_scenario_has_checks_and_the_reference_passes_them_all
