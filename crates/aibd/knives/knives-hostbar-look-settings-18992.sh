#!/usr/bin/env bash
# aib-knives: os=unix
# PH1–PH5 (18992 12-17; 9ad07 SPEC-hostbar-look-9ad07-1217, Andy approved): the aib-host plugin's
# settings are its display fields only, with the spec's defaults; the low-disk limits stay in
# host_limits' own file. (The row's look: knives-hostbar-look-18992.sh)
# Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ph() { python3 -I scripts/knife.py crates/aibd/src/plugin_settings.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "plugin_settings::tests::$3"; }
# PH1 the badge light's default is not the spec's (orbit)
ph '        default: "\"orbit\"",' '        default: "\"breathe\"",' \
   the_host_cards_have_their_display_fields_only
# PH2 a low-disk limit becomes a host card setting
ph '    display_bool("show_user"),' '    display_bool("low_free_gb"),' \
   the_host_cards_have_their_display_fields_only
# PH3 a reading's switch (show_age) is missing from the table
ph '    display_bool("show_age"),' '    // show_age left out' \
   the_host_cards_have_their_display_fields_only
# PH4 a badge size beyond off / small / normal is kept
ph '        kind: Kind::Enum(&["off", "small", "normal"]),' \
   '        kind: Kind::Enum(&["off", "small", "normal", "big"]),' \
   the_host_cards_have_their_display_fields_only
# PH5 the label under the cards defaults to the machine's name again (9ad07 12-17: none)
ph '        default: "\"none\"",' '        default: "\"name\"",' \
   the_host_cards_have_their_display_fields_only
