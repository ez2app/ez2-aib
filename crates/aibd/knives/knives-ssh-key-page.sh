#!/usr/bin/env bash
# aib-knives: os=any
# SKP1–SKP12 (12-10): a site's SSH keys on the site card (customer SSH P4 API r2). A pasted private key is refused
# before anything; a request's key is read again and must be the fingerprint the page showed; a body takes no
# field of another (member, tenant); only an unexpired owner / admin card asks; the host's refusal comes back as
# one word or "refused" by the host's exit table; not_migrated never reaches the page; the removal window names the whole
# fingerprint and its ticket the host; a removal goes only on its own approved ticket; an answer past the cap is not read.
# Each, broken, turns its ssh_key_page test red on its own reason. A broken line still uses every name it had
# (PRIVATE_MARKS, allowed), so the lib builds under -D warnings and the test, not the build, goes red (12-12).
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kk() { python3 -I scripts/knife.py crates/aibd/src/ssh_key_page.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "$3"; }
ko() { python3 -I scripts/knife.py crates/aibd/src/owner_ok.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "$3"; }
# SKP1 a private key is read as a public one (red on private_key_refused)
kk "    if PRIVATE_MARKS.iter().any(|m| paste.contains(m)) {" "    if PRIVATE_MARKS.iter().any(|m| m.is_empty() && paste.contains(m)) {" ssh_key_page::tests::a_key_is_read_with_its_comment_ignored_and_a_private_key_refused_first
# SKP2 the page's fingerprint is not compared (red on key_mismatch)
kk "            if fingerprint(&key.blob) != text(o, \"expect_fp\")? {" "            if false {" ssh_key_page::tests::bodies_are_exactly_theirs_and_the_key_is_compared_not_taken
# SKP3 a body takes any field (red on member / tenant)
kk "        .any(|k| k != \"type\" && !allowed.contains(&k.as_str()))" "        .any(|k| k != \"type\" && allowed.is_empty())" ssh_key_page::tests::bodies_are_exactly_theirs_and_the_key_is_compared_not_taken
# SKP4 a lesser card asks (red on not_admin)
kk "    if r.role != \"owner\" && r.role != \"admin\" {" "    if r.role.is_empty() {" ssh_key_page::tests::only_an_unexpired_owner_or_admin_card_asks
# SKP5 an expired card asks (red on ez2_code_expired)
kk "    if r.expires_at <= now {" "    if r.expires_at < now {" ssh_key_page::tests::only_an_unexpired_owner_or_admin_card_asks
# SKP6 the host's stderr reaches the page as it is (red on a key or markup echoed)
kk "            .filter(|w| word_ok(w))" "            .filter(|w| !w.is_empty())" ssh_key_page::tests::the_host_s_answers_are_a_word_the_page_knows
# SKP7 not_migrated reaches the page (red on the list view)
kk "    v.remove(\"not_migrated\");" "    v.remove(\"not_migrated_\");" ssh_key_page::tests::the_list_carries_now_and_the_role_and_never_not_migrated
# SKP8 the removal window takes a cut fingerprint (red on the window words)
ko "                .filter(|f| crate::ssh_key_page::fingerprint_ok(f))?;" "                .filter(|f| f.starts_with(\"SHA256:\"))?;" ssh_key_page::tests::the_removal_window_names_the_site_and_the_whole_fingerprint
# SKP9 any ticket lets a removal through (red on another_ticket_went)
kk "        Some(t) if approved(t) => Gate::Go," "        Some(t) if approved(t) || !t.is_empty() => Gate::Go," ssh_key_page::tests::a_removal_goes_only_on_its_own_approved_ticket
# SKP10 a removal's ticket is not bound to the host (red on ticket_not_bound_to_the_host)
kk "            &json!({\"host_id\": card, \"site\": site, \"fingerprint\": fingerprint})," "            &json!({\"host_id\": card.len(), \"site\": site, \"fingerprint\": fingerprint})," ssh_key_page::tests::the_removal_window_names_the_site_and_the_whole_fingerprint
# SKP11 "not available yet" is read on 4, a put-back's code (red on the exit table)
kk "        Some(3) if first == \"not available yet\" => \"not_available_yet\"," "        Some(4) if first == \"not available yet\" => \"not_available_yet\"," ssh_key_page::tests::the_host_s_answers_are_a_word_the_page_knows
# SKP12 an answer past the cap is read (red on an_answer_past_the_cap_read)
kk "    if out.len() > ANSWER_MAX {" "    if out.len() > usize::MAX - 1 {" ssh_key_page::tests::an_answer_past_the_cap_is_not_read
