#!/usr/bin/env bash
# aib-knives: os=unix
# UL (DECISION-update-lights-5b560-1208 A; Andy 12-08 19:0x 「主版本是綠色 / 已上傳的預覽版是黃燈」): aibd works out one light, green for a
# newer release, yellow for a newer preview on the preview channel only, green first; a candidate never lights; auto follows the build;
# the channel file and body take three words only; a release and a preview are seen apart; the upgrade goes where the light points;
# only the built-in page in this pairing reads or sets the channel.
# Every mutant keeps the changed name in use, so it builds under -D warnings and only an assertion can catch it.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
u() { python3 -I scripts/knife.py crates/aibd/src/update_check.rs "$1" "$2" --expect-fail "update_check::tests::$3" -- cargo test -p aibd --locked --lib "update_check::tests::$3"; }
# UL-K1 a plain tag GitHub calls a prerelease is a release (green)
u '        (false, _, false) => Some((ver, tag, at, Kind::Stable)),' '        (false, _, _) => Some((ver, tag, at, Kind::Stable)),' candidates_and_mixed_rows_never_light_green
# UL-K2 a candidate (-rc.M) lights yellow
u '        (true, false, _) => Some((ver, tag, at, Kind::Preview)),' '        (true, _, _) => Some((ver, tag, at, Kind::Preview)),' candidates_and_mixed_rows_never_light_green
# UL-K3 a newer release does not win on the release channel's own build (auto)
u '    if let Some((v, t, at)) = newer(Kind::Stable) {' '    if let Some((v, t, at)) = newer(Kind::Stable).filter(|_| set == Channel::Stable) {' the_light_is_green_for_a_release_yellow_for_a_preview
# UL-K4 auto is the preview channel on a release build too
u '            Channel::Auto if current.is_some_and(|c| c.pre != u64::MAX) => Channel::Preview,' '            Channel::Auto if current.is_some() => Channel::Preview,' auto_follows_the_build_and_a_set_channel_wins
# UL-K5 a newer preview lights yellow off the preview channel
u '    if set.effective(Some(cur)) == Channel::Preview {' '    if set.effective(Some(cur)) != Channel::Auto {' auto_follows_the_build_and_a_set_channel_wins
# UL-K6 the answer tells a preview off the preview channel
u '    let pv = (eff == Channel::Preview)' '    let pv = (eff != Channel::Auto)' auto_follows_the_build_and_a_set_channel_wins
# UL-K7 the wider list is asked even when the list holds a release
u '        && newest_of(list, Kind::Stable).is_none()' '        && (newest_of(list, Kind::Stable).is_none() || list.is_array())' a_full_list_without_a_release_asks_for_more
# UL-K8 a channel file reached through a link is read
u '    if !m.is_file() || m.len() > CHANNEL_MAX {' '    if m.len() > CHANNEL_MAX {' the_channel_file_and_body
# UL-K9 an oversize channel file is read
u '    if !m.is_file() || m.len() > CHANNEL_MAX {' '    if !m.is_file() || m.len() > CHANNEL_MAX * 4 {' the_channel_file_and_body
# UL-K10 another schema is taken
u '        .filter(|v| v["schema"] == CHANNEL_SCHEMA)' '        .filter(|v| v["schema"] == CHANNEL_SCHEMA || v.is_object())' the_channel_file_and_body
# UL-K11 a set body with other keys is taken
u '    if o.keys().any(|k| !matches!(k.as_str(), "type" | "channel")) {' '    if o.keys().any(|k| k.is_empty() && !matches!(k.as_str(), "type" | "channel")) {' the_channel_file_and_body
# UL-K12 seeing the preview puts out the green light (a release and a preview are not kept apart)
u '        Some("green") => a["stable"]["seen"] == true,' '        Some("green") => a["stable"]["seen"] == true || a["preview"]["seen"] == true,' a_seen_mark_is_for_one_version_per_kind
# UL-K13 the per-kind `newer` counts the same version as newer
u '            "newer": cur.is_some_and(|c| ver > c),' '            "newer": cur.is_some_and(|c| ver >= c),' the_light_is_green_for_a_release_yellow_for_a_preview
# UL-K14 the compare card lists a preview off the preview channel
u '                Kind::Preview => return None,' '                Kind::Preview => {}' compare_follows_the_channel
# UL-K15 the upgrade goes to a preview off the preview channel
python3 -I scripts/knife.py crates/aibd/src/update_stage.rs \
  '    let (_, tag, _, _) = update_check::target(current, list, set).ok_or("nothing_newer")?;' \
  '    let (_, tag, _, _) = update_check::target(current, list, if set == set { update_check::Channel::Preview } else { set }).ok_or("nothing_newer")?;' \
  --expect-fail update_stage::tests::only_a_newer_one_is_wanted \
  -- cargo test -p aibd --locked --lib update_stage::tests::only_a_newer_one_is_wanted
# UL-K16 a user folder page reads the channel (ebab8 11-23 09:11 standing rule: built-in-page gates have an integration test and a knife)
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
  '            if channel_from_user_page || page.carried {' \
  '            if channel_from_user_page && false || page.carried {' \
  --expect-fail only_the_built_in_page_reads_and_sets_the_update_channel \
  -- cargo test -p aibd --locked --test update_channel_page only_the_built_in_page_reads_and_sets_the_update_channel
# UL-K17 a pairing carried over an update reads the channel
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
  '            if channel_from_user_page || page.carried {' \
  '            if channel_from_user_page || page.carried && false {' \
  --expect-fail only_the_built_in_page_reads_and_sets_the_update_channel \
  -- cargo test -p aibd --locked --test update_channel_page only_the_built_in_page_reads_and_sets_the_update_channel
# UL-K18 a user folder page sets the channel
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
  '            if channel_set_from_user_page || page.carried {' \
  '            if channel_set_from_user_page && false || page.carried {' \
  --expect-fail only_the_built_in_page_reads_and_sets_the_update_channel \
  -- cargo test -p aibd --locked --test update_channel_page only_the_built_in_page_reads_and_sets_the_update_channel
# UL-K19 a pairing carried over an update sets the channel
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
  '            if channel_set_from_user_page || page.carried {' \
  '            if channel_set_from_user_page || page.carried && false {' \
  --expect-fail only_the_built_in_page_reads_and_sets_the_update_channel \
  -- cargo test -p aibd --locked --test update_channel_page only_the_built_in_page_reads_and_sets_the_update_channel
# UL-K20 (aeb5c REVIEW-pr960 L1) update_check answers for auto, not the channel just set
python3 -I scripts/knife.py crates/aibd/src/update_check.rs \
  '    let in_force = channel_now();' \
  '    let in_force = Channel::Auto;' \
  --expect-fail a_channel_set_on_the_page_is_in_force_for_the_next_answer \
  -- cargo test -p aibd --locked --test update_channel_now a_channel_set_on_the_page_is_in_force_for_the_next_answer
# UL-K21 update_compare lists for auto, not the channel just set
python3 -I scripts/knife.py crates/aibd/src/update_check.rs \
  '            let mut a = compare(CURRENT, &l, channel_now());' \
  '            let mut a = compare(CURRENT, &l, Channel::Auto);' \
  --expect-fail a_channel_set_on_the_page_is_in_force_for_the_next_answer \
  -- cargo test -p aibd --locked --test update_channel_now a_channel_set_on_the_page_is_in_force_for_the_next_answer
