#!/usr/bin/env bash
# aib-knives: os=unix
# WR1–WR11 (18992 12-17; afb95 REVIEW-r45-18992-top appendix 2 conditions 1, 4, 5): the Windows
# loop's numbers are read only when sane (a field out of range dropped, never clamped), and
# certutil's answer only in its fixed shape; WR10 / WR11 are the other direction (a good answer
# refused). Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
wr() { python3 -I scripts/knife.py crates/aibd/src/host_sampler.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "host_sampler::tests::$3"; }
# WR1 a part over its total is kept
wr '        [total, part] if total > 0.0 && part <= total => Some((total, part)),' \
   '        [total, part] if total > 0.0 && part <= total * 2.0 => Some((total, part)),' \
   a_windows_round_keeps_only_sane_numbers
# WR2 a total of 0 is kept
wr '        [total, part] if total > 0.0 && part <= total => Some((total, part)),' \
   '        [total, part] if total >= 0.0 && part <= total => Some((total, part)),' \
   a_windows_round_keeps_only_sane_numbers
# WR3 CPU over 100 is clamped into range, not dropped
wr '            "cpu_pct" => cpu_pct = num(v).filter(|p| *p <= 100.0),' \
   '            "cpu_pct" => cpu_pct = num(v).map(|p| p.min(100.0)),' \
   a_windows_round_keeps_only_sane_numbers
# WR4 Windows is not named
wr '                    "Windows" => "windows",' \
   '                    "Windows" => "other",' \
   a_windows_round_keeps_only_sane_numbers
# WR5 the Windows CPU word is not used
wr '        _ if cpu_pct.is_some() => cpu_pct.map(one_place),' \
   '        _ if cpu_pct.is_some() && cpu_pct.is_none() => cpu_pct.map(one_place),' \
   a_windows_round_keeps_only_sane_numbers
# WR6 certutil with a line more is read
wr '    let [head, hex, tail, rc] = lines else {' \
   '    let [head, hex, tail, rc, ..] = lines else {' \
   certutil_is_read_only_in_its_fixed_shape
# WR7 certutil's tail is not checked
wr '        && tail == CERTUTIL_TAIL' \
   '        && (tail == CERTUTIL_TAIL || !tail.is_empty())' \
   certutil_is_read_only_in_its_fixed_shape
# WR8 certutil's exit code is not checked
wr '        && rc.strip_prefix(CERTUTIL_RC) == Some("0")' \
   '        && rc.strip_prefix(CERTUTIL_RC).is_some()' \
   certutil_is_read_only_in_its_fixed_shape
# WR9 certutil's head is not checked (another language, another hash)
wr '    let ok = heads.contains(head)' \
   '    let ok = (heads.contains(head) || !head.is_empty())' \
   certutil_is_read_only_in_its_fixed_shape
# WR10 other direction: the older spacing is refused
wr "    let hex: String = hex.chars().filter(|c| *c != ' ').collect();" \
   "    let hex: String = hex.chars().filter(|c| *c != '\\u{0}').collect();" \
   certutil_is_read_only_in_its_fixed_shape
# WR11 other direction: upper case is refused
wr '        && hex.chars().all(|c| c.is_ascii_hexdigit());' \
   '        && hex.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase());' \
   certutil_is_read_only_in_its_fixed_shape
