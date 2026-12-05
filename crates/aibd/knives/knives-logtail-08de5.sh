#!/usr/bin/env bash
# aib-knives: os=unix
# LT (08de5 12-03 無終端機第 2 段; 3e53b 16:10 point 4, N2): the page reads the last lines of aibd.log with every secret
# masked first: this aibd's token and ctl credential, pairing and credential values, Authorization, known key formats;
# a line cut by the read is dropped; AIB's own page only. Every mutant keeps its names in use (-D warnings).
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
lt() { python3 -I scripts/knife.py crates/aibd/src/log_tail.rs "$1" "$2" --expect-fail "log_tail::tests::$3" -- cargo test -p aibd --locked --lib "log_tail::tests::$3"; }
# LT1 this aibd's own token and credential are not masked
lt '    for x in secrets.iter().filter(|x| x.len() >= 8) {' '    for x in secrets.iter().filter(|x| x.len() >= 8 && false) { // knife' every_secret_in_real_shaped_lines_is_masked_and_the_rest_stays
# LT2 a pairing code, credential or Authorization value is not masked
lt '            if n > 0 {' '            if n > 0 && false { // knife' every_secret_in_real_shaped_lines_is_masked_and_the_rest_stays
# LT3 a known key format (sk-ant-…) is not masked
lt '    crate::secret_mask::mask(&s).into_owned()' '    s // knife' every_secret_in_real_shaped_lines_is_masked_and_the_rest_stays
# LT4 more than the last fifty lines go to the page
lt '    let from = masked.len().saturating_sub(LINES);' '    let from = masked.len().saturating_sub(LINES + 1); // knife' lines_are_masked_before_the_last_fifty_are_cut
# LT5 a line cut by the read reaches the page
lt "        text.split_once('\n').map_or(\"\", |x| x.1)" '        text // knife' a_line_cut_by_the_read_is_dropped_whole
# LT6 a user folder page reads the log
lt '    if user_page {' '    if false && user_page { // knife' a_user_folder_page_may_not_read_the_log
# LT7 the act is never told the page is a user folder page (the call site, real aibd)
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs '            return crate::log_tail::act(data, held_as_user_page(&page).await).await;' '            return crate::log_tail::act(data, false && held_as_user_page(&page).await).await; // knife' --expect-fail only_the_built_in_page_reads_the_log_and_this_aibds_token_is_masked -- cargo test -p aibd --locked --test log_tail_api only_the_built_in_page_reads_the_log_and_this_aibds_token_is_masked
echo "KNIVES-OK logtail 7"
