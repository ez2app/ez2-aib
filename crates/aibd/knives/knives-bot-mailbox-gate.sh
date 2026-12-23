#!/usr/bin/env bash
# aib-knives: os=unix
# On the 「BOT 串接」 page only the bots that go by the GitHub mailbox wait for it to be set up
# (apps/web/dist/r40/widgets/bot-connect/bot-connect.js). Run from the repo root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
k() { python3 -I scripts/knife.py apps/web/dist/r40/widgets/bot-connect/bot-connect.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# BMG1 every bot waits for the mailbox
k 'b.id === id && mail(b)' 'b.id === id || mail(b)'
# BMG2 none does, the mailbox's own bot too
k "mail = (b) => b.via === 'github_mailbox'" "mail = (b) => b.via === 'none'"
# BMG3 the mailbox bot's tab does not show that it waits
k '(x.bots || []).some((b) => !ready(b.id))' '(x.bots || []).some((b) => !b.id)'
# BMG5 with no tab that waits, the line still says which one does
k 'tabsOf().some(greyTab) ?' 'tabsOf().length ?'
# BMG4 「繼續」 does not say whose seat it is
k 'data-bc="resume" data-bcid="${esc(id)}"' 'data-bc="resume"'
