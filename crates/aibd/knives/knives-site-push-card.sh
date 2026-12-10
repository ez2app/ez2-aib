#!/usr/bin/env bash
# aib-knives: os=any
# PC1–PC14: the card that lets a partner push to a site was only drawn in the "+ AI partner" dialog, so nobody in the chat saw it before
# it timed out; and the code the AI was given for its site was not the one its tools take.
# PC1–PC7 and PC12 turn the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red, PC8–PC11, PC13 and PC14 the aibd test named, each on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
r() { python3 -I scripts/knife.py "$2" "$3" "$4" --expect-fail "$1" -- cargo test -p aibd --locked --lib "$1"; }
# PC1 not among the pending cards (red on push_card_not_in_needs)
k apps/web/dist/ws.js "for (const w of swWaiting()) L.push(" "for (const w of []) L.push("
# PC2 only read once the dialog is open (red on push_card_never_read)
k apps/web/dist/ws.js "NT.slot = !!here; if (typeof swWatch === 'function') swWatch();" "NT.slot = !!here;"
# PC3 the card names the code, not the domain (red on push_card_without_domain)
k apps/web/dist/ws.js "const swDom = (w) => String(((w || {}).what || {}).domain || (w || {}).site || '');" "const swDom = (w) => String((w || {}).site || '');"
# PC4 every read draws the page again (red on push_poll_redraws)
k apps/web/dist/ws.js "if ((S.add && S.add.mine) || JSON.stringify([W.d, W.err]) !== was) render();" "render();"
# PC5 reading stops while the dialog is closed (red on push_poll_stops)
k apps/web/dist/ws.js "if ((S.add && S.add.mine && swHas('list')) || swOn()) { await swLoad();" "if (S.add && S.add.mine && swHas('list')) { await swLoad();"
# PC6 an older partner fails without a word (red on push_old_seat_silent)
k apps/web/dist/ws.js "S.sw.d.reopen.includes(S.mode) ?" "false ?"
# PC7 the result of the press is only in the closed dialog (red on push_answer_unseen)
k apps/web/dist/ws.js "if (!(S.add && S.add.mine)) say(W.msg.text, W.msg.bad ? 'err' : 'ok');" ""
# PC12 the card's buttons only work while the dialog is open (red on push_card_press_only_in_dialog)
k apps/web/dist/ws.js "    const swo = x.closest('[data-swopen]'); if (swo) {" "    const swo = S.add && x.closest('[data-swopen]'); if (swo) {"
# PC8 the list gives another code than the tools take (red on list_other_than_its_own)
r a_seat_lists_its_own_site_by_the_code_its_tools_take crates/aibd/src/site_seat.rs "[{\"site\": held.site, \"hosts\": [held.domain]}]" "[{\"site\": \"s-other1\", \"hosts\": [held.domain]}]"
# PC9 the list is asked of the host (red on list_asks_the_host)
r a_seat_lists_its_own_site_by_the_code_its_tools_take crates/aibd/src/site_seat.rs "    if let Ask::List = ask {" "    if let (Ask::List, false) = (ask, true) {"
# PC10 the page is not told the older seats (red on older_seat_not_told)
r the_page_is_told_the_older_seats crates/aibd/src/site_seat.rs "\"reopen\": reopen," "\"reopen\": Vec::<String>::with_capacity(reopen.len()),"
# PC11 the owner's window names no domain (red on window_without_domain)
r open_names_every_site crates/aibd/src/owner_ok.rs "可以把程式推到網站 {domain}、" "可以把程式推到網站 {domain:.0}、"
# PC13 the AI stops listening after 40 s, before the person has pressed (red on push_given_up_early)
b() { python3 -I scripts/knife.py "$2" "$3" "$4" --expect-fail "$1" -- cargo test -p aibd --locked --bin aibd "$1"; }
b a_push_is_listened_to_until_it_ends crates/aibd/src/ctl.rs "aibd::site_seat::PUSH | aibd::site_seat::PUSH_UNDO => 660," "aibd::site_seat::PUSH | aibd::site_seat::PUSH_UNDO => 40,"
# PC14 the wait given is not the one kept (red on wait_not_kept)
b a_push_is_listened_to_until_it_ends crates/aibd/src/ctl.rs "        let deadline = Instant::now() + wait;" "        let deadline = Instant::now() + wait.max(ANSWER_WAIT);"
