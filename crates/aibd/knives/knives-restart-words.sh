#!/usr/bin/env bash
# aib-knives: os=any
# RW1-RW9: only a claude seat is told that it goes on with its conversation when it is started again; codex, grok,
# copilot and agy have a new one, and the page and the owner's window both say so. RW1-RW4, RW7 and RW9 turn
# the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red, RW5-RW6 and RW8
# the_window_says_what_is_done_until_when_and_no_object_can_say_it_instead (owner_ok.rs).
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
w() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_window_says_what_is_done_until_when_and_no_object_can_say_it_instead \
  -- cargo test -p aibd --locked --lib the_window_says_what_is_done_until_when_and_no_object_can_say_it_instead; }
# RW1 the page's own card says every brand goes on (red on restart_window_memory codex dgrs)
k apps/web/dist/ws.js "!mswKeeps(seatById(b.seat_id)) ? mswW('newStart') : '接原本的對話" "false ? mswW('newStart') : '接原本的對話"
# RW2 the card of a seat with hosts says every brand goes on (red on restart_window_memory codex host)
k apps/web/dist/ws.js "srAgain(s) === 'againN' ? 'aNew' : 'aKeep'" "false ? 'aNew' : 'aKeep'"
# RW3 the button says every brand keeps its conversation (red on restart_button_memory, or on the host card)
k apps/web/dist/ws.js "!mswKeeps(s) ? 'againN' : 'againT');" "!mswKeeps(s) ? 'againT' : 'againT');"
# RW4 the English reader is not told (red on restart_window_memory en)
k apps/web/dist/ws.js "It starts a new conversation with the permission set now; it will not remember what was said before" "It starts again with the permission set now"
# RW5 the owner's window says every brand goes on (red on the codex row)
w crates/aibd/src/owner_ok.rs '"restart" if v["provider"] == "claude" => {' '"restart" if v["provider"] != "none" => {'
# RW6 the owner's window says claude has a new conversation (red on the claude row)
w crates/aibd/src/owner_ok.rs '"restart" if v["provider"] == "claude" => {' '"restart" if v["provider"] == "none" => {'
# RW7 the button in the partner row says every brand keeps its conversation (red on restart_row_memory)
k apps/web/dist/ws.js 'class="ppo g" data-restart="${esc(s.seat_id)}" title="${esc(srW(srAgain(s), seatName(s)))}"' 'class="ppo g" data-restart="${esc(s.seat_id)}" title="${esc(srW("againT", seatName(s)))}"'
# RW8 the owner's window for another model says nothing of the conversation (red on the codex model row)
w crates/aibd/src/owner_ok.rs '_ => ",會是新對話、不記得前面說過的",' '_ => "",'
# RW9 the button on an event card says nothing of the conversation (red on restart_event_card_memory)
k apps/web/dist/ws.js 'title="${esc(srW(srAgain(rs), seatName(rs)))}"' 'title=""'
