#!/usr/bin/env bash
# aib-knives: os=any
# SB1–SB9: a seat's right to work on a site, signed once by the owner and held against what is true
# now before every start. Both ways: what lets too much through, and what stops or asks for nothing.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
r() { python3 -I scripts/knife.py crates/aibd/src/site_bind.rs "$2" "$3" --expect-fail "$1" -- cargo test -p aibd --locked --lib "$1"; }
# SB1 an edited grant is trusted (red on bind_edit_trusted)
r a_grant_edited_after_the_fingerprint_is_not_trusted "if !kept.signed(verify) {" "if false && !kept.signed(verify) {"
# SB2 a grant with no signature is trusted (red on bind_edit_trusted)
r a_grant_edited_after_the_fingerprint_is_not_trusted "            && !self.sig.is_empty()" ""
# SB3 another domain starts unasked (red on bind_change_domain)
r each_change_is_named_with_both_sides "        (\"domain\", &g.domain, domain)," ""
# SB4 new tools start unasked (red on bind_change_rights)
r each_change_is_named_with_both_sides "        (\"rights\", &was_rights, &now_rights)," ""
# SB5 nothing changed and it asks all the same (red on bind_same_refused)
r nothing_changed_starts_unasked "if changes.is_empty() {" "if false && changes.is_empty() {"
# SB6 an expired card offers a fingerprint (red on bind_blocked)
r no_fingerprint_where_it_would_not_help "if BLOCKED.contains(c) => return Verdict::Blocked(*c)" "if BLOCKED.contains(c) => return Verdict::Changed(Vec::new())"
# SB7 a host that cannot be read offers a fingerprint (red on bind_unread)
r no_fingerprint_where_it_would_not_help "Host::No(c) => return Verdict::Unread(*c)," "Host::No(_) => return Verdict::Changed(Vec::new()),"
# SB8 a grant taken back works again once its file is put back (red on bind_put_back)
r kept_read_back_and_taken_back "Ok(true) => Err(\"site_not_bound\")," "Ok(true) => Ok(kept),"
# SB9 a tool more, the version the same (red on bind_rights_version)
r the_rights_are_the_tools_a_site_seat_gets "        \"mcp__aibd__site_logs\"," ""
