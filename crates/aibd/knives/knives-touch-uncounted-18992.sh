#!/usr/bin/env bash
# aib-knives: os=unix
# TU1–TU24 (18992 12-09; DECISION-touch-uncounted-andy-5b560-1209, Andy 11:07「依你建議」; afb95
# NOTE-touch-uncounted-S1S4 r1): relogin, a skill off, performance and a seat started again raise
# their window without counting against the shared 3 in 10 minutes / 6 an hour; those and
# re-confirm together stop at 6 in 10 minutes / 12 an hour; one window at a time and the cool-down
# hold for them; every other WIRED operation counts. TU15–TU22 (9ad07 REVIEW-r8 L1, 5b560 12-09;
# afb95 REVIEW-touch-uncounted L1): each gate that holds says its own why and when; a dgrs seat's
# 重開 / 換模型 / 清對話 bind the act and the model. Each, broken, turns its own test red.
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
rp() { python3 -I scripts/knife.py crates/aibd/src/repos.rs "$1" "$2" \
  --expect-fail repos::tests::a_dgrs_open_and_restart_say_what_they_are_and_do_not_pass_for_each_other \
  -- cargo test -p aibd --locked --lib repos::tests::a_dgrs_open_and_restart_say_what_they_are_and_do_not_pass_for_each_other; }
ro() { python3 -I scripts/knife.py crates/aibd/src/repos.rs "$1" "$2" \
  --expect-fail owner_ok::tests::uncounted_windows_have_their_own_cap_and_the_same_one_at_a_time \
  -- cargo test -p aibd --locked --lib owner_ok::tests::uncounted_windows_have_their_own_cap_and_the_same_one_at_a_time; }
pw() { python3 -I scripts/knife.py crates/aibd/src/owner_ok.rs "$1" "$2" \
  --expect-fail repos::tests::a_dgrs_open_and_restart_say_what_they_are_and_do_not_pass_for_each_other \
  -- cargo test -p aibd --locked --lib repos::tests::a_dgrs_open_and_restart_say_what_they_are_and_do_not_pass_for_each_other; }
mo() { python3 -I scripts/knife.py crates/aibd/src/repos.rs "$1" "$2" \
  --expect-fail owner_ok::tests::a_model_change_yes_is_for_that_model_only \
  -- cargo test -p aibd --locked --lib owner_ok::tests::a_model_change_yes_is_for_that_model_only; }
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
uo '        if why == crate::pairing::UNCOUNTED_LIMITED {' '        if why == crate::pairing::UNCOUNTED_LIMITED && why.is_empty() {'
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
# TU15 the cap refuses with the shared count's code: told as the shared count (reason: uncounted_cap)
up '            return Err(UNCOUNTED_LIMITED);' '            return Err(if UNCOUNTED_LIMITED.is_empty() { UNCOUNTED_LIMITED } else { "pair_touch_limited" });'
# TU16 the cool-down's refusal says no time (reason: cooling_time)
uo '        if matches!(why, "pair_touch_cooling") {' '        if matches!(why, "pair_touch_cooling") && why.is_empty() {'
# TU17 the cool-down's time a whole cool-down late (reason: cooling_time)
up '        inner.touch_cool_until.filter(|t| now < *t).map(|t| t - now)' '        inner.touch_cool_until.filter(|t| now < *t).map(|t| t - now + TOUCH_COOL)'
# TU18 the cap told with the shared count's time (reason: cap_not_told)
uo '            return uncounted_refusal(self.uncounted_retry_at());' '            return uncounted_refusal(self.retry_at().or(self.uncounted_retry_at().and(None)));'
# TU19 換模型 asks as 重開 (act and window alike): a 重開 yes passes for it (reason: restart_yes_for_other_act;
# the act alone out of the params still differs on the object line, which approved_for holds too)
ro '        GateAct::Model => ("model", "換模型"),' '        GateAct::Model => ("restart", "重開"),'
# TU20 the model not bound (reason: model_not_bound)
rp '        "model": model, "persona_uid": persona_uid,' '        "model": model.map(|_| "m"), "persona_uid": persona_uid,'
# TU21 the window's object line says no act (reason: act_not_on_window)
rp '            &[provider, persona_uid, "完全權限的席", code.as_str(), shown],' '            &[provider, persona_uid, "完全權限的席", code.as_str(), shown.get(..0).unwrap_or("")],'
# TU22 換模型 has no sentence of its own (reason: model_not_said)
pw '                    Some("model") => format!(' '                    Some("model_") => format!('
# TU23 the gate binds 換模型 to the seat's own model, not the one asked for (reason: model_bound_own)
rp '        GateAct::Model => asked,' '        GateAct::Model => own.or(asked),'
# TU24 the model in neither the params nor the window: a yes for model-y passes for model-x
# (reason: model_y_yes_for_model_x; afb95 REVIEW-touch-uncounted-L1 N2)
mo '    let (word, shown) = match act {' '    let model = model.map(|_| "m"); let (word, shown) = match act {'
echo "knives-touch-uncounted: 全咬"
