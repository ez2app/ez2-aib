#!/usr/bin/env bash
# aib-knives: os=any
# SPK1-SPK20 (乙, DESIGN-site-push-aibd-18992-1208 r0; IFACE-site-push-host-aibd-001c4-1208 r1): a
# 管理網站 seat's push goes put -> plan -> stage-push-apply through the owner card's gate. aibd
# applies only a stage, unsigned plan for exactly what it asked (site, kind, slug, sha, bytes,
# push_id); a put answer must name the sha / size sent; no mu-plugin; no push line on the
# customer entry; a status / list is read whole or refused; the AI sees only named fields.
# Broken, its test turns red. Run from the repo root.
set -eo pipefail
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file and test target
kp() { python3 -I scripts/knife.py crates/aibd/src/site_push.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "$3"; }
ke() { python3 -I scripts/knife.py crates/aibd/src/ez2_host.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "$3"; }
ks() { python3 -I scripts/knife.py crates/aibd/src/site_seat.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "$3"; }
# SPK1 a live site's plan is applied
kp '        "live" => return Err("push_live_refused"),' \
   '        "live" => {}' \
   a_live_signed_or_other_plan_is_never_applied
# SPK2 a plan to be signed goes through stage-push-apply
kp '    if t[tail.len() - 1] != "none" {' \
   '    if t[tail.len() - 1] == "\u{0}" {' \
   a_live_signed_or_other_plan_is_never_applied
# SPK3 a plan for another package is applied
kp '            if k != *kind || t[3] != *slug || t[4] != *sha || size != *bytes {' \
   '            if k != *kind || t[3] != *slug || (t[4] != *sha && false) || size != *bytes {' \
   a_live_signed_or_other_plan_is_never_applied
# SPK4 a put answer for other bytes is taken
kp '    if v[1] != sha || number(v[2]) != Some(size) {' \
   '    if (v[1] != sha && false) || number(v[2]) != Some(size) {' \
   put_answer_holds_what_was_sent
# SPK5 a mu-plugin is pushed as a plugin
kp '            "plugin" => Some(Kind::Plugin),' \
   '            "plugin" | "mu-plugin" => Some(Kind::Plugin),' \
   lines_aibd_sends
# SPK6 an undo plan for another push is applied
kp '            if t[2] != *push_id {' \
   '            if t[2] != *push_id && false {' \
   an_undo_plan_names_the_push_asked
# SPK7 a restored push reads as done
kp '                "restored" => true,' \
   '                "restored" => false,' \
   status_reads_running_done_restored_and_failed
# SPK8 another site's result is taken
kp '            if v[0] != "push" || v[1] != site || !id_ok(v[2]) {' \
   '            if v[0] != "push" || (v[1] != site && false) || !id_ok(v[2]) {' \
   status_reads_running_done_restored_and_failed
# SPK9 a list row in an unknown state is kept
kp '                        state: STATES.iter().find(|s| *s == state).copied().ok_or(BAD)?,' \
   '                        state: STATES.iter().find(|s| *s == state).copied().unwrap_or("applied"),' \
   list_rows_are_read_whole_or_not_at_all
# SPK10 a push goes on the customer entry again
ks '        Ask::Push { .. } | Ask::PushList { .. } | Ask::PushUndo { .. } => return None,' \
   '        Ask::Push { site, .. } | Ask::PushList { site } | Ask::PushUndo { site, .. } => s(site, "push".into()),' \
   a_push_has_no_customer_entry_line
# SPK11 a host field the push answer does not name reaches the AI
ks '                "reload",' \
   '                "reload", "ct",' \
   push_answers_are_narrowed
# SPK12 aibd's push refusals drift from the host's closed list (fixtures/site-ops/push-refusals.txt)
ke '    "push_not_latest",' \
   '    "push_not_latesT",' \
   push_refusals_are_the_host_s_list
# SPK13 an undo answer that does not say `check undone` reads as undone
kp '            if v[1] != site || !id_ok(v[2]) || v[6] != "undone" {' \
   '            if v[1] != site || !id_ok(v[2]) || (v[6] != "undone" && false) {' \
   the_host_s_push_and_undo_results_are_read_as_they_are
# SPK14 the old folder's files read back are taken from the wrong line
kp '                put_back: number(v[4]).ok_or(BAD)?,' \
   '                put_back: number(v[3]).ok_or(BAD)?,' \
   the_host_s_push_and_undo_results_are_read_as_they_are
# SPK15 / SPK16 the gate's status filter drops a push line (aeb5c #944 M): the host's
# answers_are_the_shared_fixtures_aibd_reads writes these files, so aibd must turn red too
kf() { python3 -I scripts/knife.py "crates/aib-cloud-host/fixtures/site-ops/$1" "$2" "$3" --expect-fail "$4" \
  -- cargo test -p aibd --locked --lib "$4"; }
kf status-push-succeeded.txt 'check ok' '' \
   the_host_s_push_and_undo_results_are_read_as_they_are
kf status-push-undo-succeeded.txt 'reload ok' '' \
   the_host_s_push_and_undo_results_are_read_as_they_are
# SPK17 an undo's reload word does not reach the AI
ks '                "reload",' \
   '                "reloaD",' \
   push_answers_are_narrowed
# SPK18 an undo answer for another site is taken (aeb5c #944 L1)
kp '            if v[1] != site || !id_ok(v[2]) || v[6] != "undone" {' \
   '            if (v[1] != site && false) || !id_ok(v[2]) || v[6] != "undone" {' \
   the_host_s_push_and_undo_results_are_read_as_they_are
# SPK19 the old folder's files put back do not reach the AI (aeb5c #944 L1)
ks '                for k in ["added", "replaced", "removed", "kept", "put_back"] {' \
   '                for k in ["added", "replaced", "removed", "kept"] {' \
   push_answers_are_narrowed
# SPK20 an undo's answer for another push is taken (aeb5c #944 L1 / L2)
ks '        (Done::Undone { push_id, .. }, Ask::PushUndo { push_id: asked, .. }) => push_id == asked,' \
   '        (Done::Undone { push_id, .. }, Ask::PushUndo { push_id: asked, .. }) => push_id == asked || true,' \
   push_answers_are_narrowed
echo "KNIVES-OK site-push 20"
