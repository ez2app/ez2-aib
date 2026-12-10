#!/usr/bin/env bash
# aib-knives: os=any
# PC1–PC28: the card that lets a partner push to a site was only drawn in the "+ AI partner" dialog, so nobody in the chat saw it before
# it timed out; and the code the AI was given for its site was not the one its tools take.
# PC1–PC7, PC12, PC15 and PC16 turn the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red, the others the aibd test named, each on its own reason.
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
# PC4 every read draws the page again (red on push_read_redraws)
k apps/web/dist/ws.js "if ((S.add && S.add.mine) || JSON.stringify([W.d, W.err]) !== was) render();" "render();"
# PC5 the change aibd tells is not heard (red on push_change_not_heard)
k apps/web/dist/ws.js "blk.includes('\"site_window.changed\"')" "blk.includes('\"site_window.none\"')"
# PC15 a change during a read is lost (red on push_change_during_a_read_lost)
k apps/web/dist/ws.js "if (W && W.busy) { W.again = true; return; } swLoad();" "if (W && W.busy) return; swLoad();"
# PC16 the card has no "no" (red on push_card_without_a_no)
k apps/web/dist/ws.js "const no = swHas('deny') ?" "const no = false ?"
# PC6 an older partner fails without a word (red on push_old_seat_silent)
k apps/web/dist/ws.js "S.sw.d.reopen.includes(S.mode) ?" "false ?"
# PC7 the result of the press is only in the closed dialog (red on push_no_not_sent)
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
b a_push_is_listened_to_until_it_ends crates/aibd/src/ctl.rs "            aibd::site_seat::PUSH_ANSWER_SECS + 20" "            40"
# PC14 the wait given is not the one kept (red on wait_not_kept)
b a_push_is_listened_to_until_it_ends crates/aibd/src/ctl.rs "        let deadline = Instant::now() + wait;" "        let deadline = Instant::now() + wait.max(ANSWER_WAIT);"
# PC17 a yes after the wait's time (red on late_yes)
r a_card_is_worth_nothing_once_its_wait_ended crates/aibd/src/site_seat.rs "&& self.at + OWNER_WAIT_SECS > now" "&& self.at > 0 * now"
# PC18 a yes after a no (red on yes_after_no)
r a_card_is_worth_nothing_once_its_wait_ended crates/aibd/src/site_seat.rs "                card.no = true;" "                card.no = card.id.is_empty();"
# PC19 a yes to an AI that has hung up (red on yes_to_nobody)
r a_card_is_worth_nothing_once_its_wait_ended crates/aibd/src/site_seat.rs "!self.no && !self.gone.load(Ordering::SeqCst)" "!self.no"
# PC20 the AI waits on after the no (red on waits_on_after_the_end)
r a_no_or_a_hang_up_ends_the_wait crates/aibd/src/site_seat.rs "Some(card) if card.no => break Err(SAID_NO)," "Some(card) if card.no && card.id.is_empty() => break Err(SAID_NO),"
# PC21 aibd waits on for an AI that has hung up (red on waits_on_after_the_end)
r a_no_or_a_hang_up_ends_the_wait crates/aibd/src/site_seat.rs "            break Err(CALLER_GONE);" "            std::thread::yield_now();"
# PC22 the page is not told that the card went (red on no_not_told)
r a_no_or_a_hang_up_ends_the_wait crates/aibd/src/site_seat.rs "    (by.tell)(); // the card went" ""
# PC23 a yes in the wait's last moment is told as "nobody pressed" (red on last_yes_lost)
r a_yes_as_the_time_runs_out_counts crates/aibd/src/site_seat.rs "            Err(NEEDED) if self.until(seat, site, now).is_some() => Ok(())," "            Err(NEEDED) if self.until(seat, site, now).is_some() && false => Ok(()),"
# PC24 the card outlives its wait (red on card_outlives_its_wait)
r a_yes_as_the_time_runs_out_counts crates/aibd/src/site_seat.rs "        self.waiting.retain(|x| x.id != id);" "        let _ = id;"
# PC25 the card outlives the turn (red on card_outlives_the_turn)
r the_end_of_a_turn_ends_the_seats_calls crates/aibd/src/turns.rs "        crate::site_seat::turn_ended(seat);" ""
# PC26 the end of one seat's turn ends every seat's calls (red on ends_another_seat)
r the_end_of_a_turn_ends_the_seats_calls crates/aibd/src/site_seat.rs "    for c in calls().iter().filter(|c| c.0 == seat) {" "    for c in calls().iter().filter(|c| !c.0.is_empty() || c.0 == seat) {"
# PC27 the backup is asked by the code the seat holds (red on backup_by_the_seats_code)
r the_backup_is_asked_by_the_entrys_own_code crates/aibd/src/site_seat.rs "send(&backup_line(&c))" "send(&backup_line(&held.site)).filter(|_| !c.is_empty())"
# PC28 a reading is given up before its three calls end (red on logs_given_up_early)
b a_push_is_listened_to_until_it_ends crates/aibd/src/ctl.rs "        _ => aibd::site_seat::READ_ANSWER_SECS + 20," "        _ => 60,"
