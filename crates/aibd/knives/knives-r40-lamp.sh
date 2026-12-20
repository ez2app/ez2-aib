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
l "    if (s === 'pass' && self) return { st: 'claimed', self };" $'    if (s === \'pass\' && self) return { st: \'claimed\', self };\n    if (s === \'skipped\') return { st: \'pass\', self };' skipped_is_never_green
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
tb testbed.cjs "        st.now = next; if (!st.hidden) fire(); else st.ticksHidden++; next += MIN;" "        st.now = next; fire(); next += MIN;" the_minute_ticks_once_a_whole_minute_and_stops_while_hidden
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
# 自訂格子(DESIGN-r40-ai-slots)的重播 slots.cjs 與 SVG 判法 svg-check.cjs:鬆一處 ⇒ 抓壞實作 / 假清洗的那一條要紅
# TS1 「該在哪一格」不核
tb slots.cjs "  for (const [s, c] of Object.entries(Object.assign({}, k.in, k.also_in))) if (!cell(c).seats.includes(s)) f.push(" "  for (const [s, c] of Object.entries(Object.assign({}, k.in, k.also_in))) if (false) f.push(" a_slot_implementation_that_breaks_a_rule_is_caught
# TS2 在動的格數不核(減少動態照動也過)
tb slots.cjs "  if ('animating_count' in k && anim.length !== k.animating_count) f.push(" "  if (false) f.push(" a_slot_implementation_that_breaks_a_rule_is_caught
# TS3 家裡的影子亮不亮不核
tb slots.cjs "    else if (!!sh.alert !== w.alert) f.push(" "    else if (false) f.push(" a_slot_implementation_that_breaks_a_rule_is_caught
# TS4 「等你決定」第一格不核
tb slots.cjs "  if (k.first && (v.order || [])[0] !== k.first) f.push(" "  if (false) f.push(" a_slot_implementation_that_breaks_a_rule_is_caught
# TS5 舊 aibd 的「不支援」不核
tb slots.cjs "  if (k.add && v.add !== k.add) f.push(" "  if (false) f.push(" a_slot_implementation_that_breaks_a_rule_is_caught
# TS6 讀系統時鐘只記數不判紅
tb slots.cjs "  if (env.clockReads) fails.push(" "  if (false) fails.push(" a_slot_implementation_that_breaks_a_rule_is_caught
# TS7 改格子 / 刪格子那一步沒送給實作(參考答案的 sl5 就紅)
tb slots.cjs "      if ('prefs' in s) inst.prefs(" "      if (false) inst.prefs(" every_slot_scenario_has_checks_and_the_reference_passes_them_all
# TS8 假計時器到期不叫(參考答案的 sl1 就紅)
tb testbed.cjs "        if (tAt <= mAt) { st.now = Math.max(st.now, tAt); T.delete(t.id); t.f(); continue; }" "        if (tAt <= mAt) { st.now = Math.max(st.now, tAt); T.delete(t.id); continue; }" every_slot_scenario_has_checks_and_the_reference_passes_them_all
# TS9 有圖示的格子不說畫哪一份(會動 / 靜止)也過
tb slots.cjs "  for (const sl of (prefs && prefs.slots) || []) if (sl.icon && (v.order || []).includes(sl.id) && !['anim', 'still'].includes(cell(sl.id).icon)) f.push(" "  for (const sl of (prefs && prefs.slots) || []) if (false) f.push(" a_slot_implementation_that_breaks_a_rule_is_caught
# SV1 on* 事件屬性挑不出
tb svg-check.cjs "  if (/<[^>]*\s(on[a-z]+)\s*=/i.test(s)) p.push('on_attr');" "" every_bad_icon_has_a_problem_and_no_good_icon_has_one
# SV2 script 挑不出
tb svg-check.cjs "  if (/<\s*([a-z]+:)?script\b/i.test(s)) p.push('script');" "" every_bad_icon_has_a_problem_and_no_good_icon_has_one
# SV3 外部 url(…) 挑不出(只認 #內部)
tb svg-check.cjs "if (!m[1].startsWith('#')) { p.push('external_url'); break; }" "if (false) { p.push('external_url'); break; }" every_bad_icon_has_a_problem_and_no_good_icon_has_one
# SV4 SMIL 改 href 挑不出
tb svg-check.cjs "  if (/<\s*(set|animate)\b[^>]*attributename\s*=\s*['\"](xlink:)?href['\"]/i.test(s)) p.push('smil_sets_href');" "" every_bad_icon_has_a_problem_and_no_good_icon_has_one
# SV5 拒收不說原因也算過
tb svg-check.cjs "    if (r.ok === false) { out.push([b.name, !!r.why," "    if (r.ok === false) { out.push([b.name, true," a_cleaner_that_lets_things_through_or_refuses_all_is_caught
# SV6 動畫被一起清掉也算過
tb svg-check.cjs "lost = g.keep.filter((k) => !String(r.out).includes(k));" "lost = [];" a_cleaner_that_lets_things_through_or_refuses_all_is_caught
# SV8 靜止版還會動也過
tb svg-check.cjs "p.push(...animated(r.still).map((x) => 'still moves: ' + x));" "" the_still_copy_is_there_and_does_not_move
# SV9 沒給靜止版也過
tb svg-check.cjs "if (typeof r.still !== 'string') p.push('no still copy'); else {" "if (typeof r.still !== 'string') {} else {" the_still_copy_is_there_and_does_not_move
# SV10 靜止版不挑毛病(script 留在靜止版)
tb svg-check.cjs "p.push(...problems(r.still).map((x) => 'still ' + x));" "" the_still_copy_is_there_and_does_not_move
# SV11 靜止版的動畫判法認不出 SMIL
tb svg-check.cjs "  if (/<\\s*([a-z]+:)?(animate|animatetransform|animatemotion|animatecolor|set)\\b/i.test(s)) p.push('smil');" "" the_still_copy_is_there_and_does_not_move
# SV12 認不出只寫 animation: 的(keyframes 放外面也算會動)
tb svg-check.cjs "  if (/(^|[;{\\s\"'])animation(-name)?\\s*:/i.test(s)) p.push('css_animation');" "" the_still_copy_is_there_and_does_not_move
# SV13 CSS 註解夾在 animation 與冒號中間就認不出(18992 1d0c7ed079 讀碼 L1 同一個盲點)
tb svg-check.cjs "decode(String(svg)).replace(/\\/\\*[\\s\\S]*?\\*\\//g, '');" "decode(String(svg));" the_still_copy_is_there_and_does_not_move
# SV14 判外連前不拿 CSS 註解(ur/**/l( 混過去)
tb svg-check.cjs "low = s.toLowerCase().replace(/\\/\\*[\\s\\S]*?\\*\\//g, '');" "low = s.toLowerCase();" every_bad_icon_has_a_problem_and_no_good_icon_has_one
# CR1 一場會少了結論卡也算齊(council-replay check)
tb council-replay.cjs "  if (kinds.ask !== 1 || kinds.answer !== 3 || kinds.sum !== 1 || kinds.meeting !== 1) f.push(" "  if (false) f.push(" the_council_replay_has_every_part_and_the_aibd_shapes
# CR2 沒有互相回覆也算齊
tb council-replay.cjs "  if (mutual.length < 2) f.push(" "  if (false) f.push(" the_council_replay_has_every_part_and_the_aibd_shapes
# CR3 開會卡的回答跟串裡的不一樣也不核
tb council-replay.cjs "if (!p || p.body !== a.text) f.push(" "if (false) f.push(" the_council_replay_has_every_part_and_the_aibd_shapes
# CR4 圖壞了也不核
tb council-replay.cjs "      if (b.toString('latin1', 1, 4) !== 'PNG' ||" "      if (false && b.toString('latin1', 1, 4) !== 'PNG' ||" the_council_replay_has_every_part_and_the_aibd_shapes
# CR5 verdict 不在 go / revise / stop 也過(b58db 12-16 指正的形狀)
tb council-replay.cjs "  if (!['go', 'revise', 'stop'].includes(k.verdict) || kb.verdict !== k.verdict) f.push(" "  if (false) f.push(" the_council_replay_has_every_part_and_the_aibd_shapes
# CR6 「你決定」那則的字不照 review_text 也過(18992 6da491997)
tb council-replay.cjs "|| p.body !== wantBody ||" "||" the_council_replay_has_every_part_and_the_aibd_shapes
# CR7 council.state 寫 aibd 沒有的(done)也過
tb council-replay.cjs "  for (const [, st] of d.council_states || []) if (!STATES.includes(st)) f.push(" "  for (const [, st] of d.council_states || []) if (false) f.push(" the_council_replay_has_every_part_and_the_aibd_shapes
# SV7 少一份結果也算過
tb svg-check.cjs "    if (!r) { out.push([b.name, false, 'no result']); continue; }" "    if (!r) continue;" a_cleaner_that_lets_things_through_or_refuses_all_is_caught
