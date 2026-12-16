#!/usr/bin/env bash
# aib-knives: os=macos   # consent_run is macOS only (the approval agent is a LaunchAgent)
# CWN1–CWN8 (001c4 12-16 丙, from 9ad07; the rule of 18992's 01f72c6057): the finger window never cuts
# the SIGN name, `# 目的:` or the HOST= line; over NAME_MAX / PURPOSE_MAX / HOSTS_LINE_MAX the request
# is refused `invalid <field>_too_long` with `max`, at the most it is shown whole. Each mutant keeps
# every name in use, so it builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cw() { python3 -I scripts/knife.py crates/aibd/src/consent_run.rs "$1" "$2" \
  --expect-fail "consent_run::tests::$3" \
  -- cargo test -p aibd --locked --lib "consent_run::tests::$3"; }
# CWN1 the cut comes back: over the most is cut to it and shown, not refused
cw '    (count <= n).then_some(shown)' \
   '    (count <= n || n > 0).then_some(shown.chars().take(n).collect())' \
   a_field_at_its_most_is_shown_whole_and_one_over_is_refused
# CWN2 off by one: a field of exactly the most is refused
cw '    (count <= n).then_some(shown)' \
   '    (count < n).then_some(shown)' \
   a_field_at_its_most_is_shown_whole_and_one_over_is_refused
# CWN3 off by one: a field one over the most is shown
cw '    (count <= n).then_some(shown)' \
   '    (count <= n + 1).then_some(shown)' \
   a_field_at_its_most_is_shown_whole_and_one_over_is_refused
# CWN4 purpose() cuts `# 目的:` again before the window sees it (so one over passes, cut)
cw '        .map(|t| prepare::plain(t, usize::MAX))' \
   '        .map(|t| prepare::plain(t, PURPOSE_MAX))' \
   a_field_at_its_most_is_shown_whole_and_one_over_is_refused
# CWN5 hosts() cuts each HOST= value again (so a long host passes, cut)
cw "            let h = prepare::plain(h.trim().trim_matches(['\"', '\\'']), usize::MAX);" \
   "            let h = prepare::plain(h.trim().trim_matches(['\"', '\\'']), HOSTS_LINE_MAX);" \
   a_field_at_its_most_is_shown_whole_and_one_over_is_refused
# CWN6 the refusal is dropped: a too-long sheet still opens the finger window
cw '        let shown = match window(&name, &bytes) {' \
   '        let shown = match window(&name, &bytes).or_else(|t| if t.max > 0 { Ok(String::new()) } else { Err(t) }) {' \
   a_purpose_one_over_its_most_is_refused_before_the_finger
# CWN7 the done record names the wrong most
cw '                d.push(("max".into(), Value::from(t.max)));' \
   '                d.push(("max".into(), Value::from(t.max + 1)));' \
   a_purpose_one_over_its_most_is_refused_before_the_finger
# CWN8 the done-record word is not <field>_too_long
cw '        format!("{}_too_long", self.field)' \
   '        format!("{}_too_long_cut", self.field)' \
   a_purpose_one_over_its_most_is_refused_before_the_finger
echo "consent window knives: 8/8 bite"
