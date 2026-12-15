#!/usr/bin/env bash
# aib-knives: os=any
# HL1–HL10: a server's last check is shown after a reload, with its time; never of another server or
# by another key, never as now; opening the page connects to nothing.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
r() { python3 -I scripts/knife.py "crates/aibd/src/$2" "$3" "$4" --expect-fail "$1" -- cargo test -p aibd --locked --lib "$1"; }
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# HL1 the address changed and the old answer stays (red on last_of_another_server)
r the_last_check_is_of_the_server_as_it_is_now host_reach.rs "s.pin == pin_as(KIND_SERVER, h) && stands(s)" "!s.pin.is_empty() && stands(s)"
# HL2 the key made anew and the old answer stays (red on last_by_another_key)
r the_last_check_is_of_the_server_as_it_is_now host_reach.rs "Some(k) => k <= s.at && s.at <= now," "Some(k) => k <= now && s.at <= now,"
# HL3 the key is gone and it still says reached (red on last_by_another_key)
r the_last_check_is_of_the_server_as_it_is_now host_reach.rs "None => s.code == \"no_key\" && s.at <= now," "None => s.at <= now,"
# HL4 the list does not say it (red on last_not_told)
r a_listed_host_says_where_and_its_fingerprint_not_its_key_file managed_host_web.rs "v[\"reach\"] = last.get(&h.name).cloned().unwrap_or_default();" "v[\"reach\"] = last.get(&h.id).cloned().unwrap_or_default();"
# HL5 a reload forgets it (red on srv_last_forgotten)
k "r = live || hsLast(h), c = r" "r = live, c = r"
# HL6 the last time is said as now (red on srv_last_forgotten)
k "const last = P.at ? {" "const last = false ? {"
# HL7 not checked is said as a missing key (red on srv_steps_before_any_check)
k "none: hsW('stNone')," "none: hsW('stKey'),"
# HL8 a result without a time counts (red on srv_last_made_up)
k "&& Number.isFinite(at) && at > 0 ? r : null" "? r : null"
# HL9 the old result stays on a server that was changed (red on srv_old_result_on_changed_host)
k "'reach' in h && G.t < S.hs.t ? null :" "false ? null :"
# HL10 opening the page connects by itself (red on srv_connects_by_itself)
k "hsLoad().finally(() => { S.hs.ld = false; }); }" "hsLoad().finally(() => { S.hs.ld = false; act('host_reach', {}); }); }"
