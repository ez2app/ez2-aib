#!/usr/bin/env bash
# aib-knives: os=any
# LV1–LV9 (model_seen.rs; 18992 12-18; 9ad07 r46 go, Andy 「沒有帶出數字版號，這非常重要」): each name
# the brand's CLI's own list gives (claude's `initialize` models) shows what it runs, from the
# latest seat start; a name the list no longer gives is unknown again; an unchanged row keeps its
# time; the newer of a seat's own line and the list wins, a tie the seat's; `default` and names
# that are not plain are not kept; the file reads the list back. Each rule, broken, turns its own
# test red. Run from the repo root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
lv() { python3 -I scripts/knife.py crates/aibd/src/model_seen.rs "$1" "$2" \
        --expect-fail model_seen::tests::the_clis_own_list_fills_each_row_and_follows_the_latest_list \
        -- cargo test -p aibd --locked --lib model_seen::tests::the_clis_own_list_fills_each_row_and_follows_the_latest_list; }
# LV1 a name the list no longer gives keeps its old id (red on dropped_row_kept)
lv '        b.listed = now;' '        b.listed.extend(now);'
# LV2 an unchanged row's time moves with each list (red on same_list_written_again / unchanged_row_time_moved)
lv '            let kept = b.listed.get(name).filter(|s| s.id == *id).cloned();' \
   '            let kept = b.listed.get(name).filter(|s| s.id == *id).cloned().filter(|_| false);'
# LV3 the list's `default` is kept as a row (red on listed_names)
lv '            if name == LIST_DEFAULT || !plain(name) || !plain(id) || now.len() >= MAX_OPENED {' \
   '            if (name == LIST_DEFAULT && false) || !plain(name) || !plain(id) || now.len() >= MAX_OPENED {'
# LV4 a name that is not plain is kept (red on listed_names)
lv '            if name == LIST_DEFAULT || !plain(name) || !plain(id) || now.len() >= MAX_OPENED {' \
   '            if name == LIST_DEFAULT || (!plain(name) && false) || !plain(id) || now.len() >= MAX_OPENED {'
# LV5 the list is not shown (red on list_not_shown)
lv '    let listed = b.listed.get(name).map(|s| (s, SEEN_CLI_LIST));' \
   '    let listed = b.listed.get(name).map(|s| (s, SEEN_CLI_LIST)).filter(|_| false);'
# LV6 a tie goes to the list (red on tie_went_to_list)
lv '        (Some(x), Some(y)) => Some(if y.0.at > x.0.at { y } else { x }),' \
   '        (Some(x), Some(y)) => Some(if y.0.at >= x.0.at { y } else { x }),'
# LV7 a seat's line wins however old (red on older_seat_line_won)
lv '        (Some(x), Some(y)) => Some(if y.0.at > x.0.at { y } else { x }),' \
   '        (Some(x), Some(y)) => Some(if y.0.at > x.0.at && false { y } else { x }),'
# LV8 the file is read back without the list (red on listed_not_read_back)
lv $'                listed: b\n                    .listed\n                    .into_iter()' \
   $'                listed: b\n                    .listed\n                    .into_iter()\n                    .filter(|_| false)'
# LV9 another brand's list is kept (red on other_brand_kept)
lv $'        if !aib_seatopen::AIB2_BRANDS.contains(&brand) {\n            return false;\n        }\n        let b = self.brands.entry(brand.to_owned()).or_default();\n        let mut now' \
   $'        if !aib_seatopen::AIB2_BRANDS.contains(&brand) && false {\n            return false;\n        }\n        let b = self.brands.entry(brand.to_owned()).or_default();\n        let mut now'
