#!/usr/bin/env bash
# aib-knives: os=unix
# PZ1–PZ17 (18992 12-16; 9ad07 12-16 plugin_settings, DESIGN-plugin-settings-18992-1216-r1): a
# plugin's settings take only the values of each field's kind and bounds; a patch with one bad or
# unknown field writes none; owner_when is refused (409 owner_check_not_built) and only for its
# value; a stale revision is 409; null is the default again; a value the table no longer takes
# reads as the default; a broken file is never overwritten; a plugin with no table is 404; the
# acts answer the built-in page in this pairing only; the stuck alert's minutes are int 5–240,
# default 20 (b58db 12-16); while a preview runs dry the read runs and the write does not (9ad07).
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
F=crates/aibd/src/plugin_settings.rs
# the test names written out: the knife contract reads only $1..$9
kinds() { python3 -I scripts/knife.py crates/aibd/src/plugin_settings.rs "$1" "$2" \
  --expect-fail plugin_settings::tests::each_setting_takes_only_its_own_values \
  -- cargo test -p aibd --locked --lib plugin_settings::tests::each_setting_takes_only_its_own_values; }
kept() { python3 -I scripts/knife.py crates/aibd/src/plugin_settings.rs "$1" "$2" \
  --expect-fail plugin_settings::tests::settings_are_kept_by_revision_and_a_bad_patch_writes_nothing \
  -- cargo test -p aibd --locked --lib plugin_settings::tests::settings_are_kept_by_revision_and_a_bad_patch_writes_nothing; }
acts() { python3 -I scripts/knife.py crates/aibd/src/plugin_settings.rs "$1" "$2" \
  --expect-fail plugin_settings::tests::an_act_names_a_plugin_with_settings_and_its_fields_only \
  -- cargo test -p aibd --locked --lib plugin_settings::tests::an_act_names_a_plugin_with_settings_and_its_fields_only; }
page() { python3 -I scripts/knife.py crates/aibd/src/seat_input.rs "$1" "$2" \
  --expect-fail a_plugins_settings_answer_the_built_in_page_in_this_pairing_only \
  -- cargo test -p aibd --locked --test plugin_settings a_plugins_settings_answer_the_built_in_page_in_this_pairing_only; }
# PZ1 an int past its bound taken (reason: past_bound_taken)
kinds '            Kind::Int { min, max } => v.as_i64().is_some_and(|n| (min..=max).contains(&n)),' '            Kind::Int { min, max } => v.as_i64().is_some_and(|n| (min..=max + 1).contains(&n)),'
# PZ2 a number past its bound taken (reason: past_bound_taken)
kinds '                .is_some_and(|n| n.is_finite() && (min..=max).contains(&n)),' '                .is_some_and(|n| n.is_finite() && (min..=max + 0.1).contains(&n)),'
# PZ3 a string past its length taken (reason: past_bound_taken)
kinds '            Kind::Str { max_len } => v.as_str().is_some_and(|s| s.len() <= max_len.min(STR_MAX)),' '            Kind::Str { max_len } => v.as_str().is_some_and(|s| s.len() <= max_len.min(STR_MAX) + 1),'
# PZ4 an enum read without case (reason: enum)
kinds '            Kind::Enum(names) => v.as_str().is_some_and(|s| names.contains(&s)),' '            Kind::Enum(names) => v.as_str().is_some_and(|s| names.iter().any(|n| n.eq_ignore_ascii_case(s))),'
# PZ5 owner_when asked for any value of the field (reason: owner_when_too_wide)
kept '            OwnerWhen::Value(w) => v.as_str() == Some(w),' '            OwnerWhen::Value(w) => v.as_str() == Some(w) || v.is_string(),'
# PZ6 owner_when not refused (reason: owner_when_taken)
kept '        if f.asks_owner(v) {' '        if f.asks_owner(v) && v.is_null() {'
# PZ7 an unknown key taken (reason: unknown_key_taken)
kept '            return Err(bad_setting(k, "not a setting of this plugin"));' '            continue;'
# PZ8 a patch written without its check (reason: bad_patch_wrote)
kept '    if let Err(r) = check_patch(table, patch) {' '    if let Err(r) = check_patch(table, &serde_json::Map::new()) {'
# PZ9 a stale revision written (reason: stale_written)
kept '    if doc.revision != expected {' '    if doc.revision != expected && expected > doc.revision {'
# PZ10 null kept in the file (reason: null_kept_in_file)
kept '            doc.values.remove(k);' '            doc.values.insert(k.clone(), Value::Null);'
# PZ11 a value the table no longer takes given (reason: untaken_value_given)
kept '            .filter(|v| f.takes(v))' '            .filter(|v| f.takes(v) || v.is_number())'
# PZ12 a broken file read as another and overwritten (reason: broken_file_overwritten)
kept '    let doc: Doc = serde_json::from_slice(&bytes)' '    let doc: Doc = serde_json::from_slice(&bytes).or_else(|_| serde_json::from_str(r#"{"version":1,"revision":4}"#))'
# PZ13 a plugin with no table taken (reason: unknown_plugin_taken)
acts '    TABLES.iter().find(|(i, _)| *i == id).map(|(_, t)| *t)' '    TABLES.iter().find(|(i, _)| *i == id).map(|(_, t)| *t).or(Some(<&[Field]>::default()))'
# PZ14 a carried pairing reaches the settings (reason: carried_reaches)
page '            if settings_from_user_page || page.carried {' '            if settings_from_user_page && page.carried {'
# PZ15 the stuck alert's minutes past 240 taken (reason: stuck_alert_table)
acts '    kind: Kind::Int { min: 5, max: 240 },' '    kind: Kind::Int { min: 5, max: 241 },'
# PZ16 the stuck alert's default not b58db's (reason: stuck_alert_table)
acts '    default: "20",' '    default: "15",'
# PZ17 the settings read refused while a preview runs dry (reason: dry_read_refused)
python3 -I scripts/knife.py crates/aibd/src/dryrun.rs $'    // 9ad07 12-16: a plugin\'s settings read (its write is refused while dry)\n    crate::plugin_settings::GET,' "    // 9ad07 12-16: a plugin's settings read (its write is refused while dry)" \
  --expect-fail plugin_settings::tests::an_act_names_a_plugin_with_settings_and_its_fields_only \
  -- cargo test -p aibd --locked --lib plugin_settings::tests::an_act_names_a_plugin_with_settings_and_its_fields_only
