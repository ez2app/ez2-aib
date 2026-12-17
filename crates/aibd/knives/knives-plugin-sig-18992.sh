#!/usr/bin/env bash
# aib-knives: os=unix
# plugin_sig (18992 DESIGN-plugin-sig r0; afb95 REVIEW-plugin-sig r0 d63022d6 L1-L3, N1-N3; r0-code N2/N3 PS9-PS10): a
# first-party plugin bundle loads only signed, as its own known id, at its floor, every file
# listed and unchanged; r0-code N2/N3 PS9-PS10. Each rule, broken, turns its own test red. Run from the repo root.
# Not cut alone (two layers each, a single cut cannot bite): a link (walk refuses it and the
# read does not follow it), the file count (manifest and walk both count).
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
pk() { python3 -I scripts/knife.py crates/aibd/src/plugin_sig.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "plugin_sig::tests::$3"; }
# PS1 (M1) the signature is not checked
pk '    if !verify(key, &manifest, &sig) {' '    if !verify(key, &manifest, &sig) && key.is_empty() {' \
   only_a_plugin_signature_of_the_key_verifies
# PS2 (L1) the signature is over the manifest alone, not DOMAIN first
pk '    signed.extend_from_slice(DOMAIN);' '    signed.extend_from_slice(&DOMAIN[..0]);' \
   only_a_plugin_signature_of_the_key_verifies
# PS3 (L2) a bundle loads under another plugin's id
pk '    if man.id != id {' '    if man.id != id && id.is_empty() {' \
   a_bundle_loads_only_as_its_own_known_id_at_or_above_its_floor
# PS4 (L3) an id this aibd does not know loads at floor 0
pk '    let Some((_, floor)) = floors.iter().find(|(k, _)| *k == man.id) else {' \
   '    let Some((_, floor)) = floors.iter().find(|(k, _)| *k == man.id).or(Some(&("", (0, 0, 0)))) else {' \
   a_bundle_loads_only_as_its_own_known_id_at_or_above_its_floor
# PS5 (N1) an older signed version loads
pk '    if man.version < *floor {' '    if man.version < *floor && floor.0 > 99 {' \
   a_bundle_loads_only_as_its_own_known_id_at_or_above_its_floor
# PS6 a file not in the manifest loads
pk '        if !listed.contains_key(p.as_str()) {' '        if !listed.contains_key(p.as_str()) && p.is_empty() {' \
   a_file_not_listed_a_link_or_a_changed_file_refuses_the_bundle
# PS7 a file changed (same length) loads
pk '        if bytes.len() as u64 != *len || hex(&Sha256::digest(&bytes)) != *sha {' \
   '        if bytes.len() as u64 != *len || (hex(&Sha256::digest(&bytes)) != *sha && sha.is_empty()) {' \
   a_file_not_listed_a_link_or_a_changed_file_refuses_the_bundle
# PS8 (N2) one file over its cap is let in by the manifest
pk '        if *len > FILE_MAX {' '        if *len > FILE_MAX * 2 {' \
   a_bundle_too_big_is_refused
# PS9 (r0-code N2) folders deeper than DEPTH_MAX are walked
pk '    if depth > DEPTH_MAX {' '    if depth > DEPTH_MAX && rel.is_empty() {' \
   a_bundle_too_big_is_refused
# PS10 (r0-code N3) a helper CDHash not 40 lowercase hex is taken
pk '(c.len() == 40 && c.bytes()' '(c.len() == 40 || c.bytes()' \
   a_manifest_path_or_field_out_of_shape_is_no_manifest
