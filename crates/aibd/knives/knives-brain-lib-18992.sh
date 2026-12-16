#!/usr/bin/env bash
# aib-knives: os=unix
# BK1–BK27 (18992 12-17; 9ad07 r41 ledger #13, afb95 PLAN-r41-13 approval P1–P4 and appendix 1 / 3):
# the owner's library row counts only as the owner signed it on this machine (every line of the
# message, the window, the signature, this aibd's key); a library is only inside home, never home,
# never over or under a protected folder or aibd's own; the way from home has no link and create
# never writes over; the index is not read through a link; the scan does not go into what it must
# not; a row is cleared with the owner's window wherever there is one; the plugin's switch and the
# library already in use are honoured before a window. Each, broken, turns its own test red.
# Run from the repo root; -eo pipefail like `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ko() { python3 -I scripts/knife.py crates/aibd/src/brain_lib.rs "$1" "$2" --expect-fail another_operations_approval_is_not_a_library \
  -- cargo test -p aibd --locked --lib brain_lib::tests::another_operations_approval_is_not_a_library; }
kr() { python3 -I scripts/knife.py crates/aibd/src/brain_lib.rs "$1" "$2" --expect-fail a_library_row_checks_out_only_as_the_owner_signed_it_here \
  -- cargo test -p aibd --locked --lib brain_lib::tests::a_library_row_checks_out_only_as_the_owner_signed_it_here; }
kw() { python3 -I scripts/knife.py crates/aibd/src/brain_lib.rs "$1" "$2" --expect-fail the_window_bytes_are_the_signed_bytes_never_normalised \
  -- cargo test -p aibd --locked --lib brain_lib::tests::the_window_bytes_are_the_signed_bytes_never_normalised; }
kp() { python3 -I scripts/knife.py crates/aibd/src/brain_lib.rs "$1" "$2" --expect-fail a_library_is_only_inside_home_away_from_the_protected_folders \
  -- cargo test -p aibd --locked --lib brain_lib::tests::a_library_is_only_inside_home_away_from_the_protected_folders; }
kl() { python3 -I scripts/knife.py crates/aibd/src/brain_lib.rs "$1" "$2" --expect-fail the_way_from_home_has_no_link_and_create_never_writes_over \
  -- cargo test -p aibd --locked --lib brain_lib::tests::the_way_from_home_has_no_link_and_create_never_writes_over; }
ks() { python3 -I scripts/knife.py crates/aibd/src/brain_lib.rs "$1" "$2" --expect-fail the_scan_skips_what_it_must_not_go_into \
  -- cargo test -p aibd --locked --lib brain_lib::tests::the_scan_skips_what_it_must_not_go_into; }
kc() { python3 -I scripts/knife.py crates/aibd/src/brain_lib.rs "$1" "$2" --expect-fail a_row_is_cleared_with_the_owners_window_wherever_there_is_one \
  -- cargo test -p aibd --locked --lib brain_lib::tests::a_row_is_cleared_with_the_owners_window_wherever_there_is_one; }
kh() { python3 -I scripts/knife.py crates/aibd/src/brain_lib.rs "$1" "$2" --expect-fail hex_reads_back_only_what_it_wrote \
  -- cargo test -p aibd --locked --lib brain_lib::tests::hex_reads_back_only_what_it_wrote; }
e2e() { python3 -I scripts/knife.py crates/aibd/src/brain_lib.rs "$1" "$2" \
  --expect-fail the_owner_makes_and_chooses_the_library_and_a_changed_row_is_not_taken \
  -- cargo test -p aibd --locked --test brain_lib the_owner_makes_and_chooses_the_library_and_a_changed_row_is_not_taken; }
# BK1 (BL7) another message's first line is taken (red on ez2-site-op-v1 taken)
ko '    if l[0] != MSG_PREFIX || l[1] != OP_SET {' \
   '    if (l[0] != MSG_PREFIX && l[0].is_empty()) || l[1] != OP_SET {'
# BK2 (BL7) another operation's message is taken (red on site.op taken)
ko '    if l[0] != MSG_PREFIX || l[1] != OP_SET {' \
   '    if l[0] != MSG_PREFIX || (l[1] != OP_SET && l[1].is_empty()) {'
# BK3 (BL6) the row's path is not the one the message names (red on path_not_in_message_taken)
kr '    if row.path.is_empty() || unhex(l[2]).as_deref() != Some(row.path.as_slice()) {' \
   '    if row.path.is_empty() || unhex(l[2]).is_none() {'
# BK4 the time is not the signed time (red on time_edit_taken)
kr '    if l[3] != row.set_at.to_string() || l[4] != row.event_id || l[5] != key {' \
   '    if (l[3] != row.set_at.to_string() && row.set_at == 0) || l[4] != row.event_id || l[5] != key {'
# BK5 the event is not the signed event (red on event_edit_taken)
kr '    if l[3] != row.set_at.to_string() || l[4] != row.event_id || l[5] != key {' \
   '    if l[3] != row.set_at.to_string() || (l[4] != row.event_id && row.event_id.is_empty()) || l[5] != key {'
# BK6 (BL8, P1) another key's row is taken (red on other_key_taken)
kr '    if l[3] != row.set_at.to_string() || l[4] != row.event_id || l[5] != key {' \
   '    if l[3] != row.set_at.to_string() || l[4] != row.event_id || (l[5] != key && key.is_empty()) {'
# BK7 (BL8) a machine with no key takes a row (red on no_key_taken)
kr '    let Some(key) = key_sha else {' \
   '    let Some(key) = key_sha.or(Some("k1")) else {'
# BK8 the window said something else (red on window_edit_taken)
kr '    if row.resource != window(WINDOW_USE, p) && row.resource != window(WINDOW_CREATE, p) {' \
   '    if row.resource != window(WINDOW_USE, p) && row.resource != window(WINDOW_CREATE, p) && p.is_empty() {'
# BK9 the signature is not checked (red on forged_taken)
kr '    verify(&crate::owner_ok::binding(&row.ticket, &ask), &row.sig)' \
   '    verify(&crate::owner_ok::binding(&row.ticket, &ask), &row.sig) || !row.sig.is_empty()'
# BK10 (V2) a path the window shows otherwise (cut, or a dropped character) is taken (red on cut_shown)
kw '    crate::owner_ok::clean_resource(path) == path && crate::consent_run::no_sha(path) == path' \
   '    (crate::owner_ok::clean_resource(path) == path || path.len() > 1) && crate::consent_run::no_sha(path) == path'
# BK11 (V2) a path the window shows as a sha is taken (red on sha_shown)
kw '    crate::owner_ok::clean_resource(path) == path && crate::consent_run::no_sha(path) == path' \
   '    crate::owner_ok::clean_resource(path) == path && (crate::consent_run::no_sha(path) == path || path.len() > 1)'
# BK12 (M1) `..` in a path is taken (red on the ../ path)
kp '            .any(|c| matches!(c, Component::CurDir | Component::ParentDir))' \
   '            .any(|c| matches!(c, Component::CurDir))'
# BK13 (M1) a place outside home is taken (red on library_outside_home)
kp '    if !same_or_inside(p, home) {' \
   '    if !same_or_inside(p, home) && p.starts_with(home) {'
# BK14 (M1) home itself is taken (red on library_is_home)
kp '    if same_or_inside(home, p) {' \
   '    if same_or_inside(home, p) && p != home {'
# BK15 (M1) the fixed folders are not protected (red on /h/.ssh taken)
kp '    let fixed = FIXED_UNDER_HOME.iter().map(|n| home.join(n));' \
   '    let fixed = FIXED_UNDER_HOME.iter().map(|n| home.join(n).join(".none"));'
# BK16 (M1) aibd's own folder is not protected (red on data_taken)
kp '    let data_too = [data.to_path_buf(), resolved(data)];' \
   '    let data_too = [data.join(".none"), resolved(data).join(".none")];'
# BK17 (M1) a library inside a protected folder is taken (red on /h/.ssh/x taken)
kp '        if same_or_inside(p, &q) || same_or_inside(&q, p) {' \
   '        if (same_or_inside(p, &q) && q == p.join(".none")) || same_or_inside(&q, p) {'
# BK18 (M1) a library over a seat's folder is taken (red on /h/work over seat1)
kp '        if same_or_inside(p, &q) || same_or_inside(&q, p) {' \
   '        if same_or_inside(p, &q) || (same_or_inside(&q, p) && q == p.join(".none")) {'
# BK19 (P4) a link on the way from home is followed (red on library_path_link)
kl $'        if m.file_type().is_symlink() {\n            return Err("library_path_link");' \
   $'        if m.file_type().is_symlink() && is_last {\n            return Err("library_path_link");'
# BK20 create takes a folder already there (red on library_exists)
kl '        if is_last && last == Last::Absent {' \
   '        if is_last && last == Last::Absent && !m.is_dir() {'
# BK21 a missing folder is used (red on library_missing)
kl '                    Last::Folder => Err("library_missing"),' \
   '                    Last::Folder => Ok(()),'
# BK22 create writes over a library made meanwhile (red on made_over)
kl '        Err(Errno::EEXIST) => return Err("library_exists"),' \
   '        Err(Errno::EEXIST) => {}'
# BK23 the index is read through a linked .ez2 (red on index_through_link)
kl '    for a in [p.parent()?.parent()?, p.parent()?, p] {' \
   '    for a in [p.parent()?, p.parent()?, p] {'
# BK24 the scan goes into a named folder (red on node_modules gone into)
ks '        SKIP_NAMES.contains(&name)' \
   "        (SKIP_NAMES.contains(&name) && name.starts_with('.'))"
# BK25 the scan goes into a .noindex folder (red on x.noindex gone into)
ks '            || name.ends_with(".noindex")' \
   '            || name.ends_with(".noindex.none")'
# BK26 the scan goes into a protected folder (red on .ez2-aib)
ks '            || skip.iter().any(|s| same_or_inside(at, s))' \
   '            || skip.iter().any(|s| same_or_inside(at, s) && s.is_relative())'
# BK27 (BL26) a key machine clears an unverified row with no window (red on key_machine_cleared_without_window)
kc '        ("fingerprint", _) => Ok(Some(WINDOW_DEFAULT)),' \
   '        ("fingerprint", true) => Ok(Some(WINDOW_DEFAULT)),'
# BK28 (BL27) the password window is skipped (red on password_skipped)
kc '        ("password", false) => Ok(Some(WINDOW_CLEAR_UNVERIFIED)),' \
   '        ("password", false) => Ok(None),'
# BK29 (BL28) a verified row is cleared the unsigned way (red on verified_row_cleared_by_the_unsigned_way)
kc '        _ => Err("library_set_verified"),' \
   '        _ => Ok(None),'
# BK30 hex reads upper case (red on upper_taken)
kh '            .all(|c| c.is_ascii_digit() || (b'"'"'a'"'"'..=b'"'"'f'"'"').contains(&c))' \
   '            .all(|c| c.is_ascii_hexdigit() || (b'"'"'a'"'"'..=b'"'"'f'"'"').contains(&c))'
# BK31 the status answers with the plugin off (red on plugin_off)
e2e $'pub async fn status_act() -> Response {\n    if !plugin_on() {' \
    $'pub async fn status_act() -> Response {\n    if !plugin_on() && crate::preview::is_preview() {'
# BK32 a library is made with the plugin off (red on made_while_off)
e2e $'    if !plugin_on() {\n        return Err("plugin_off");' \
    $'    if !plugin_on() && crate::preview::is_preview() {\n        return Err("plugin_off");'
# BK33 a folder with no index is asked for (red on window_for_a_refused_place / not_vault)
e2e '        if last == Last::Folder && index_at(&p).is_none() {' \
    '        if last == Last::Folder && index_at(&p).is_none() && p.ends_with(".none") {'
# BK34 the library already in use is asked for again (red on unchanged)
e2e '    if kind == USE && req.ticket.is_none() {' \
    '    if kind == USE && req.ticket.is_none() && p.ends_with(".none") {'
# BK35 (afb95 M2) a row that does not check out falls back to the default (registry, red on owner_set_unverified)
python3 -I scripts/knife.py crates/aibd/src/registry.rs \
  '        Some(Err(why)) => return BrainRoot::Unusable(why),' \
  '        Some(Err(why)) => ("owner_set", PathBuf::from(why)),' \
  --expect-fail registry::tests::the_brain_library_is_the_default_under_home_and_nothing_else_decides \
  -- cargo test -p aibd --locked --lib registry::tests::the_brain_library_is_the_default_under_home_and_nothing_else_decides
