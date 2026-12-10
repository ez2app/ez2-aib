#!/usr/bin/env bash
# aib-knives: os=macos   # a copilot seat is refused elsewhere
# BR1–BR7: a copilot, a grok and an agy seat started again (重開, aibd's own start) answer, with the words they were opened with.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
T=a_seat_of_each_turn_brand_answers_after_it_is_started_again
br() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail $T -- cargo test -p aibd --locked --test seat_brand_restart; }
R=crates/aibd/src/revive.rs
# BR1 they are given claude's flags again (red on no_turn_after_restart_copilot)
br $R '    } else if "claude" == meta.provider {' '    } else if "codex" != meta.provider {'
# BR7 a claude seat started again loses its own (red on claude_restart_words)
python3 -I scripts/knife.py $R '    } else if "claude" == meta.provider {' '    } else if "claude" == meta.provider && mode.is_empty() {' \
  --expect-fail every_start_of_a_seat_with_no_file_tools_has_its_rule -- cargo test -p aibd --locked --test seat_one_settings
# BR2 a grok seat keeps its conversation id (red on no_turn_after_restart_grok)
br $R '    } else if "grok" == meta.provider {' '    } else if "grok" == meta.provider && mode.is_empty() {'
# BR3–BR5 a flag every start must carry is lost at a restart: the start is refused (red on not_restarted_grok, _copilot, _agy)
A='    let mut argv = argv.map_err(|_| Skip::Provider)?;'
br $R "$A" "$A"' argv.retain(|w| w != "--deny" && w != "Read");'
br $R "$A" "$A"' argv.retain(|w| w != "--no-custom-instructions");'
br $R "$A" "$A"' argv.retain(|w| w != "--disable-slash-commands");'
# BR6 a turn's text is written to copilot without its form (red on text_form_copilot)
br crates/aibd/src/copilot_wire.rs '        plain_text(prompt)' '        plain_text("") + prompt'
