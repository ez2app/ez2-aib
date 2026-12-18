#!/usr/bin/env bash
# aib-knives: os=unix   # talk_limit_page uses the seat-input harness (cfg(unix)); the lib and page tests run anywhere
# TL1–TL13 (12-10, DESIGN-talk-limit-switch r0): the message-limit switch. Three levels move only one seat's
# hour (60 / 240 / not counted); the cabin's hour and the 40 rounds stay at every level; only the built-in page
# in this pairing moves or reads it (a seat's token, a user folder page and a pairing carried over an update get 403 page_only); the level is kept
# in the data folder for the next start. The page row shows the level and the two stops that stay.
# Each, broken, turns its test red on its own reason. os=unix: talk_limit_page uses the unix-only harness.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kp() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
kl() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
  -- cargo test -p aibd --locked --lib "$4"; }
kt() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail only_the_built_in_page_moves_one_seats_hour \
  -- cargo test -p aibd --locked --test talk_limit_page only_the_built_in_page_moves_one_seats_hour; }
# TL1 the switch is not read: one seat stays at 60 whatever the level (red on wide_held_at_standard)
kl crates/aibd/src/seat_send.rs "if self.level().per_hour().is_some_and(|n| seat_hour >= n) {" "if seat_hour >= SEAT_PER_HOUR {" the_switch_moves_only_one_seats_hour
# TL2 off also lifts the cabin's hour (red on off_lifted_the_cabin_hour)
kl crates/aibd/src/seat_send.rs "        if hour(self.cabin_hour.entry(cabin.to_owned()).or_default()) >= CABIN_PER_HOUR {" "        if self.level().per_hour().is_some() && hour(self.cabin_hour.entry(cabin.to_owned()).or_default()) >= CABIN_PER_HOUR {" the_switch_moves_only_one_seats_hour
# TL3 off also lifts the rounds (red on off_lifted_the_rounds)
kl crates/aibd/src/seat_send.rs "        if self.rounds.get(&pair).copied().unwrap_or(0) >= ROUND_LIMIT {" "        if self.level().per_hour().is_some() && self.rounds.get(&pair).copied().unwrap_or(0) >= ROUND_LIMIT {" the_switch_moves_only_one_seats_hour
# TL4 the level written is not read back (red on kept_over_a_restart)
kl crates/aibd/src/talk_limit.rs "        .and_then(|v| v[\"level\"].as_str().and_then(Level::of))" "        .and_then(|_| None::<Level>)" talk_limit::tests::kept_over_a_restart
# TL5 a set body takes keys beyond type and level (red on levels_and_body)
kl crates/aibd/src/talk_limit.rs "    if o.keys().any(|k| k != \"type\" && k != \"level\") {" "    if o.keys().any(|k| k == \"\") {" talk_limit::tests::levels_and_body
# TL6 a seat's token is not answered page_only for the switch (red on seat_token_moved_the_limit)
kt crates/aibd/src/seat_input.rs "                Some(crate::talk_limit::SET | crate::talk_limit::STATUS)" "                Some(\"talk_limit_never\")"
# TL7 a user folder page moves it (red on user_page_moved_the_limit)
kt crates/aibd/src/seat_input.rs "        Some(k @ (crate::talk_limit::SET | crate::talk_limit::STATUS)) => {" "        Some(k @ (crate::talk_limit::SET | crate::talk_limit::STATUS)) => { if k == crate::talk_limit::SET && !page.carried { return crate::talk_limit::set(st, body, String::new()).await; }"
# TL8 the page row no longer says the two stops stay (red on tl_keep_words_lost)
kp apps/web/dist/ws.js "<div class=\"apn\">\${esc(tlW('keep').replace('{c}', String(d.c)).replace('{r}', String(d.r)))}</div>" ""
# TL9 a level that does not match its numbers is taken (red on tl_take_odd)
kp apps/web/dist/ws.js "if (!c || !rd || (r.level === 'off') !== (n === null)) return null;" "if (!c || !rd) return null;"
# TL10 a level not among the three, or without the set act, is sent (red on tl_bad_level_sent)
kp apps/web/dist/ws.js "if (!T || T.busy || hasAct(TL_SET) !== true || !TL_LV.includes(level)) return;" "if (!T || T.busy) return;"
# TL11 the row is not in the settings panel (red on na_in_settings)
kp apps/web/dist/ws.js "\${naHtml()}\${tlHtml()}\${aqHtml()}" "\${naHtml()}\${aqHtml()}"
# TL12 a page that may not change it is told it could not read it (red on tl_page_only)
kp apps/web/dist/ws.js "T.off = rgCode(e) === 'page_only'; }" "T.off = false; }"
# TL13 a pairing carried over an update moves it (red on carried_pair_may_move)
kl crates/aibd/src/talk_limit.rs "    !user_page && !carried" "    !user_page && (carried || true)" talk_limit::tests::only_the_built_in_page_in_this_pairing
