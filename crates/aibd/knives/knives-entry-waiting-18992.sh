#!/usr/bin/env bash
# aib-knives: os=unix   # its test's stand-in for ssh is a script (cfg(unix))
# aib-knives: job=rust
# EW1-EW3 (afb95 12-12 N1): the login card's question to the host goes the whole way by the ssh program:
# the owner card only, the host's own line as ssh's last word, its turn waited for. Each, put in, must
# turn its test red. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail site_op_web::tests::the_administrators_are_asked_for_by_ssh_on_the_owner_card \
  -- cargo test -p aibd --locked --lib site_op_web::tests::the_administrators_are_asked_for_by_ssh_on_the_owner_card; }
# EW1 a question in its card's busy second is lost instead of waiting (red on entry_not_read_back)
k crates/aibd/src/site_op_web.rs '        || op.tick(),' '        || false && op.tick(),'
# EW2 a card of another role asks too (red on entry_not_owner_card)
k crates/aibd/src/site_op_web.rs '    if row.role != "owner" {' '    if false && row.role != "owner" {'
# EW3 ssh is given another line than the one the host reads (red on entry_line_sent)
k crates/aibd/src/ez2_host.rs '    let line = aib_cloud::entryline::line(site8, ask).ok_or("invalid_request")?;' '    let line = aib_cloud::entryline::line(site8, ask).ok_or("invalid_request")?.replace("entry", "entry ");'
