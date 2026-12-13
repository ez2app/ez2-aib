#!/usr/bin/env bash
# aib-knives: os=any
# AW1–AW6 (001c4 12-14, DESIGN-agy-work-001c4-1214-r2c): tunnel, ACP guard, hands tools.
set -eu
umask 022
k() { python3 -I scripts/knife.py "crates/aibd/src/$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aibd --locked --lib "$4"; }
# AW1 tunnel lets www.googleapis.com through
k agy_tunnel.rs 'Host::Name(name) if TUNNEL_HOSTS.contains(&name.as_str()) => Ok(name),' 'Host::Name(name) if TUNNEL_HOSTS.contains(&name.as_str()) || name == "www.googleapis.com" => Ok(name),' agy_tunnel::tests::judge_refuses_other_hosts_ports_methods_and_ips
# AW2 tunnel lets non-443 port through
k agy_tunnel.rs 'if want.port != TUNNEL_PORT {' 'if want.port == 0 {' agy_tunnel::tests::judge_refuses_other_hosts_ports_methods_and_ips
# AW3 ACP guard picks allow_always or skips allowlist
k agy_acp.rs 'if let Some(bare) = allowed_mcp_tool(name) {' 'if let Some(bare) = allowed_mcp_tool(name).or(Some("host_exec")) {' agy_acp::tests::disallowed_tools_never_get_allow_always_and_stop_at_20
# AW4 ACP guard ignores built-in tool completed bypass
k agy_acp.rs 'if status == "completed"' 'if false && status == "completed"' agy_acp::tests::builtin_completed_bypass_stops_seat_and_unasked_failed_counts_as_reject
# AW5 hands change allows 2+ matches
k agy_hands.rs 'if count != 1 {' 'if count == 0 {' agy_hands::tests::change_requires_exactly_one_match_and_refuses_closed_dirs
# AW6 save allows core.hooksPath in .git/config
k agy_hands.rs '"hookspath",' '"not_a_hookspath",' agy_hands::tests::git_save_safe_refuses_filter_and_hooks_and_submodules
# AW7 MCP thread_send drops randomized idem_key
python3 -I scripts/knife.py crates/aibd/src/ctl.rs '        "idem_key": aibd::dev_flow_tool::idem_of(call)});' '        "idem_key": { let _ = call; Value::Null }});' --expect-fail a_seat_posts_in_a_thread_and_calls_another_seat -- cargo test -p aibd --locked --bin aibd a_seat_posts_in_a_thread_and_calls_another_seat
# AW0 control knife (comment only, must stay green)
if python3 -I scripts/knife.py crates/aibd/src/agy_acp.rs '/// Maximum rejections in one turn before the turn stops (§E).' '/// Maximum rejections in one turn before the turn stops (§E) [control].' --expect-fail agy_acp::tests::allowlist_and_one_shot_ticket_work_once -- cargo test -p aibd --locked --lib agy_acp::tests::allowlist_and_one_shot_ticket_work_once; then
  echo "CONTROL KNIFE UNEXPECTEDLY FAILED" >&2
  exit 1
fi
echo "CONTROL KNIFE OK"
