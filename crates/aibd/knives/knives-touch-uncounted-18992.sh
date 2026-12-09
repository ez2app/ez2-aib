#!/usr/bin/env bash
# aib-knives: os=unix
# TU1–TU14 (18992 12-09; DECISION-touch-uncounted-andy-5b560-1209, Andy 11:07「依你建議」; afb95
# NOTE-touch-uncounted-S1S4 r1): relogin, a skill off, performance and a seat started again raise
# their window without counting against the shared 3 in 10 minutes / 6 an hour; those and
# re-confirm together stop at 6 in 10 minutes / 12 an hour; one window at a time and the cool-down
# hold for them; every other WIRED operation counts. Each, broken, turns its own test red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per test
uo() { python3 -I scripts/knife.py crates/aibd/src/owner_ok.rs "$1" "$2" \
  --expect-fail owner_ok::tests::uncounted_windows_have_their_own_cap_and_the_same_one_at_a_time \
  -- cargo test -p aibd --locked --lib owner_ok::tests::uncounted_windows_have_their_own_cap_and_the_same_one_at_a_time; }
up() { python3 -I scripts/knife.py crates/aibd/src/pairing.rs "$1" "$2" \
  --expect-fail owner_ok::tests::uncounted_windows_have_their_own_cap_and_the_same_one_at_a_time \
  -- cargo test -p aibd --locked --lib owner_ok::tests::uncounted_windows_have_their_own_cap_and_the_same_one_at_a_time; }
ul() { python3 -I scripts/knife.py crates/aibd/src/owner_ok.rs "$1" "$2" \
  --expect-fail owner_ok::tests::only_the_listed_page_acts_go_uncounted_and_every_other_wired_one_counts \
  -- cargo test -p aibd --locked --lib owner_ok::tests::only_the_listed_page_acts_go_uncounted_and_every_other_wired_one_counts; }
ur() { python3 -I scripts/knife.py crates/aibd/src/pairing.rs "$1" "$2" \
  --expect-fail pairing::tests::reconfirm_counts_in_the_uncounted_cap_not_the_shared_count \
  -- cargo test -p aibd --locked --lib pairing::tests::reconfirm_counts_in_the_uncounted_cap_not_the_shared_count; }
pg() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# TU1 an uncounted ask counts against the shared 3 in 10 minutes (reason: no_ticket at the 4th)
uo '        let counted = !uncounted(ask);' '        let counted = !uncounted(ask) || true;'
# TU2 an uncounted window skips one-at-a-time and the cool-down, S6 (reason: uncounted_while_busy)
up '        Self::touch_gate(inner, now, false)?;' '        Self::touch_gate(inner, now, false).or(Ok::<(), &'"'"'static str>(()))?;'
# TU3 the uncounted windows have no cap, S5 (reason: uncounted_cap)
up '        let capped = short >= UNCOUNTED_SHORT_MAX || asks.len() >= UNCOUNTED_LONG_MAX;' '        let capped = (short >= UNCOUNTED_SHORT_MAX || asks.len() >= UNCOUNTED_LONG_MAX) && false;'
# TU4 the cap is told as the shared count's (reason: cap_not_told)
uo '    let shared_full = left == 0;' '    let shared_full = left == usize::MAX;'
# TU5 a skill turned on goes uncounted (reason: skill_on_uncounted)
ul '        crate::skills_page::OP_TOGGLE => p.get("on") == Some(&serde_json::Value::Bool(false)),' '        crate::skills_page::OP_TOGGLE => p.get("on").is_some(),'
# TU6 a dgrs seat's first open goes uncounted (reason: dgrs_open_uncounted)
ul '        crate::repos::OP_OPEN => kind == Some("restart"),' '        crate::repos::OP_OPEN => kind.is_some(),'
# TU7 a host seat's first open goes uncounted (reason: host_open_uncounted)
ul '        crate::managed_host_web::OP_OPEN_HOST => kind == Some("reopen_host"),' '        crate::managed_host_web::OP_OPEN_HOST => kind.is_some() || p.is_object(),'
# TU8 an ask not from a page goes uncounted, S1 (reason: seat_ask_uncounted)
ul '    if !UNCOUNTED.contains(&ask.operation) || !ask.by.starts_with("page:") {' '    if !UNCOUNTED.contains(&ask.operation) || ask.by.is_empty() {'
# TU9 the list takes in one of the DECISION's 不放寬 operations, S8 (reason: never_list_uncounted)
ul '    crate::perf_page::OP_APPLY,            // perf.apply' '    crate::perf_page::OP_APPLY, crate::seat_trust::OP,'
# TU10 one listed kind dropped from the list counts again (reason: listed_counted)
ul '    crate::provider_login::OP,             // 重新登入 (provider.login)' '    crate::repos::OP_OPEN,'
# TU11 the hour's 12 are not held (reason: long_cap)
ur '        let capped = short >= UNCOUNTED_SHORT_MAX || asks.len() >= UNCOUNTED_LONG_MAX;' '        let capped = short >= UNCOUNTED_SHORT_MAX || (asks.len() >= UNCOUNTED_LONG_MAX && false);'
# TU12 re-confirm is outside the uncounted cap (reason: reconfirm_not_in_cap)
ur '            Self::uncounted_gate(&mut inner, now)?;' '            Self::touch_gate(&mut inner, now, false)?;'
# TU13 the page tells the uncounted cap as 3 in 10 minutes (reason: limit_uncounted_words)
pg "    if (rs === 'pair_touch_limited' && b.limit === 'uncounted') {" "    if (rs === 'pair_touch_limited' && b.limit === 'never') {"
# TU14 S4: the count before pressing still says every kind shares it (reason: limit_left_before_pressing)
pg " 次(配對、搬席、加權限、登記倉、開席共用;取消或沒按也算;重新登入、關技能、效能調整、重開席、換版後再確認另計,不算在這裡)')" " 次(配對、搬席、加權限、登記倉、開席共用;取消或沒按也算)')"
echo "knives-touch-uncounted: 全咬"
