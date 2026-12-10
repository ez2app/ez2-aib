#!/usr/bin/env bash
# aib-knives: os=any
# LG1–LG9 (12-10): site_logs_read, the page's read-only error log. The gate refuses before any host is asked
# when this AIB holds no owner / admin card or holds one beside a lesser card; a private key's lines go as one
# "…"; every call's arguments are masked; only a real BEGIN opens a key, and one with no END stops at a line no key holds; the page gets at most 500 lines.
# Each, broken, turns its site_seat test red on its own reason. What a knife takes out stays named (&& false, || true):
# under -D warnings an unused name does not compile, which is no bite.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kl() { python3 -I scripts/knife.py crates/aibd/src/site_seat.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "$3"; }
# LG1 the gate no longer reads the card book (red on not_admin)
kl "    if !page_logs_may(&crate::ez2_host::load(data), now) {" "    if !page_logs_may(&crate::ez2_host::load(data), now) && false {" site_seat::tests::page_logs_gate_refuses_before_the_host
# LG2 an owner card beside a lesser card is taken (red on page_logs_who)
kl "    !live.is_empty() && live.iter().all(|r| r.role == \"owner\" || r.role == \"admin\")" "    live.iter().any(|r| r.role == \"owner\" || r.role == \"admin\")" site_seat::tests::page_logs_who
# LG3 a private key's middle lines are shown line by line (red on key_body_shown)
kl "        if let Some(end) = key_start(l) {" "        if let Some(end) = key_start(l).filter(|_| false) {" site_seat::tests::page_logs_view_caps
# LG4 a stack trace's arguments are shown (red on page_logs_mask: wp_authenticate('admin', 'hunter2'))
kl "        if inside.is_empty() || inside.bytes().all(|b| b.is_ascii_digit()) {" "        if inside.is_empty() || inside.bytes().all(|b| b.is_ascii_digit()) || true {" site_seat::tests::page_logs_mask
# LG5 more than 500 lines reach the page (red on page_logs_view_caps)
kl "        if keep.len() >= PAGE_LOG_LINES as usize || bytes + r.len() > PAGE_LOG_BYTES {" "        if bytes + r.len() > PAGE_LOG_BYTES {" site_seat::tests::page_logs_view_caps
# LG6 control, bidi and zero-width characters reach the page (red on page_logs_mask)
kl "    let line: String = line.chars().filter(|c| !unseen(*c)).collect();" "    let line: String = line.chars().filter(|c| !unseen(*c) || true).collect();" site_seat::tests::page_logs_mask
# LG7 a bare base64 line of a key body is shown in pieces (red on page_logs_mask)
kl "    if bare.len() >= 40" "    if bare.len() >= 4000" site_seat::tests::page_logs_mask
# LG8 a line only naming a private key opens a block (red on a_mention_hid_the_log)
kl "    if line.contains(\"-----BEGIN\") && line.contains(\"PRIVATE KEY\") {" "    if line.contains(\"PRIVATE KEY\") {" site_seat::tests::page_logs_view_caps
# LG9 a key with no END takes every line after it (red on key_body_shown)
kl "            if key_body(l) {" "            if key_body(l) || true {" site_seat::tests::page_logs_view_caps
