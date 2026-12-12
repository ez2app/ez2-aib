#!/usr/bin/env bash
# aib-knives: os=any
# aib-knives: job=rust
# IF1-IF11 (18992 12-12, DESIGN-site-info-final-18992 and its r2): a site seat's `site_info`: the host's answer read
# strictly, the agreed fields only, kept half a minute for its card and its site, a right of its own version. Each
# knife, put in, must turn its test red, for the reason named in its line. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
t() { python3 -I scripts/knife.py "crates/$1" "$2" "$3" --expect-fail "$4" -- cargo test -p aibd --locked --lib "$4"; }
ss() { t aibd/src/site_seat.rs "$1" "$2" "site_seat::tests::$3"; }
rd() { t aibd/src/site_card_read.rs "$1" "$2" "site_card_read::tests::$3"; }
rb() { t aibd/src/site_bind.rs "$1" "$2" "site_bind::tests::$3"; }
# IF1 a busy host is an answer whatever its exit (red on info_shape)
rd '        (si::INFO_BUSY, 3) if rest.is_empty() => return Ok(no(INFO_BUSY)),' \
   '        (si::INFO_BUSY, _) if rest.is_empty() => return Ok(no(INFO_BUSY)), // knife' \
   a_site_s_info_is_read_as_the_agreed_fields_only
# IF2 a good first line is enough, the exit is not asked (red on info_shape)
rd '        (si::INFO_OK, 0) => {}' \
   '        (si::INFO_OK, _) => {} // knife' \
   a_site_s_info_is_read_as_the_agreed_fields_only
# IF3 a line cut short is read (red on info_shape)
rd '    let line = rest.strip_suffix(b"\n").ok_or(UNREAD)?;' \
   '    let line = rest.strip_suffix(b"\n").unwrap_or(rest); // knife' \
   a_site_s_info_is_read_as_the_agreed_fields_only
# IF4 the host's words reach the customer's older entry (red on info_on_the_customer_entry)
ss '        Ask::Info { .. } => return None,' \
   '        Ask::Info { site } => s(site, "info".into()), // knife' \
   bodies_are_closed_and_checked
# IF5 a host too old is asked all the same (red on info_old_host)
ss '        EntryAsk::Info => &["info"],' \
   '        EntryAsk::Info => &["status"], // knife' \
   a_site_s_info_is_read_once_in_half_a_minute
# IF6 nothing is kept (red on info_not_kept)
ss '        keep_info(card, &held.site, at, &v);' \
   '        let _ = keep_info; // knife' \
   a_site_s_info_is_read_once_in_half_a_minute
# IF7 another card gets this one's answer (red on info_of_another_card)
ss '    let row = kept.iter().find(|(c, s, _, _)| c == card && s == site);' \
   '    let row = kept.iter().find(|(c, s, _, _)| (c == card || true) && s == site); // knife' \
   a_site_s_info_is_read_once_in_half_a_minute
# IF8 kept for longer than it says (red on info_kept_too_long)
ss '    kept.retain(|(_, _, t, _)| at.saturating_duration_since(*t) < INFO_FOR);' \
   '    kept.retain(|(_, _, t, _)| at.saturating_duration_since(*t) <= INFO_FOR); // knife' \
   a_site_s_info_is_read_once_in_half_a_minute
# IF9 an answer with nothing in it is kept (red on info_empty_kept)
ss '    if matches!(&read, Read::Info(i) if !i.empty()) {' \
   '    if matches!(&read, Read::Info(i) if !i.empty() || true) { // knife' \
   a_site_s_info_is_read_once_in_half_a_minute
# IF10 the seat's own list has no info among its reads (red on need_of_site_info)
ss '            Ask::Status { .. } | Ask::Logs { .. } | Ask::Info { .. } => Need::Read,' \
   '            Ask::Info { .. } => Need::Act, Ask::Status { .. } | Ask::Logs { .. } => Need::Read, // knife' \
   no_site_tool_runs_without_the_right
# IF11 the new tool is in the first version's list too: old grants say nothing is new (red on bind_rights_added)
rb '        tools: TOOLS_1,' \
   '        tools: if true { TOOLS_2 } else { TOOLS_1 }, // knife' \
   the_rights_are_the_tools_a_site_seat_gets
