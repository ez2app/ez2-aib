#!/usr/bin/env bash
# aib-knives: os=any
# RM1-RM14: the owner's picture and crown on the glass sidebar. The photo is a small jpeg kept in this browser, only
# such a data: address reaches the style, a file that cannot be read is said and changes nothing, the crown is one
# of three. Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# RM1 any address is taken for a photo (red on rail_photo_any_url)
k apps/web/dist/rail.js " && PHOTO.test(m.photo) ? m.photo : ''" " ? m.photo : ''"
# RM2 a crown of any name is taken (red on rail_crown_bad_value)
k apps/web/dist/rail.js "CROWNS.includes(m.crown) ? m.crown : 'auto'" "m.crown || 'auto'"
# RM3 a file that is no picture says nothing (red on rail_photo_bad_not_said)
k apps/web/dist/rail.js "return note(w('photoBad'));" "return undefined;"
# RM4 a huge file is opened (red on rail_photo_too_big)
k apps/web/dist/rail.js "if (file.size <= 40 * 1048576) {" "if (file.size) {"
# RM5 the photo is stretched, not cut from its middle (red on rail_photo_not_cut)
k apps/web/dist/rail.js "(m.width - s) / 2, (m.height - s) / 2, s, s, 0, 0, 128, 128" "0, 0, m.width, m.height, 0, 0, 128, 128"
# RM6 a photo the browser could not keep is not said (red on rail_photo_full_not_said)
k apps/web/dist/rail.js "if (H.photo && !H.photo(url)) note(w('photoKeep'));" "if (H.photo) H.photo(url);"
# RM7 the same owner paints again each time (red on rail_me_repaints)
k apps/web/dist/rail.js "if (b.dataset.pic !== m.photo) {" "if (b) {"
# RM8 a removed photo stays in the browser (red on photo_not_removed)
k apps/web/dist/ws.js "else localStorage.removeItem(YOU_PHOTO_KEY);" ""
# RM9 a crown of any name is kept (red on crown_bad_value_kept)
k apps/web/dist/ws.js "if (!/^(king|queen|auto)\$/.test(v)) return; S.youCrown = v;" "S.youCrown = v;"
# RM10 the crown flashes for somebody who asked for less motion (red on rail_crown_css)
k apps/web/dist/rail.css ".crown .shine{animation:none;opacity:0}}" "}"
# RM11 a photo chosen first and read last wins over the later choice (red on rail_photo_old_one_wins)
k apps/web/dist/rail.js "if (dead || n !== photoN) return;" "if (dead) return;"
# RM12 a photo the browser did not delete is not said (red on rail_photo_left_not_said)
k apps/web/dist/rail.js "if (H.photo('') === false) note(w('photoLeft'));" "H.photo('');"
# RM13 the settings keep the width they had before the scroll and stick out of the glass (red on rail_settings_past_edge)
k apps/web/dist/rail.js "if (!was) { setSee(); shapeIt(); } }" "if (!was) { setSee(); } }"
# RM14 the picture does not say whether it opens or closes (red on rail_me_no_expanded)
k apps/web/dist/rail.js "me.setAttribute('aria-expanded', String(open));" ""
