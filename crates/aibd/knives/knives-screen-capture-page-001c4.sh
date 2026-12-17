#!/usr/bin/env bash
# aib-knives: os=any
# SP1–SP5 (001c4 12-08, aeb5c #972 L1): the page half of 📸. A picked area goes straight in as a thumbnail (no
# annotation window, no media_put); Esc only says 已取消; a reply that is not PNG base64 is not kept; busy has its
# own words; with 4 pictures already nothing is captured. Each, broken, turns
# the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red on its own reason:
# SP1 cancel_not_quiet, SP2 shot_not_thumbed, SP3 shot_not_png_kept, SP4 busy_word, SP5 shot_over_four.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# SP1 Esc is not told apart: the cancel reply falls through to "AIB 沒回圖"
k "      if (r && r.result === 'capture_cancelled') { CT.note = '已取消截圖'; return render(); }" "      if (r && r.result === 'capture_cancelled_' + CT.note) { CT.note = '已取消截圖'; return render(); }"
# SP2 the picked area opens the annotation window again instead of becoming a thumbnail
k "      CT.att.push({ id: String(r.media_id), thumb, full }); CT.note = ''; CT.shotPick = CT.att[CT.att.length - 1];" "      annOpen(b64Blob(r.data_base64, 'image/png'), thumb && full && true); CT.note = ''; CT.shotPick = CT.att[CT.att.length - 1];"
# SP3 any base64 is kept as a PNG (no PNG signature asked)
k "/^iVBORw0KGgo[A-Za-z0-9+/]*={0,2}" "/^[A-Za-z0-9+/]*={0,2}"
# SP4 capture_busy loses its own words
k "code === 'capture_busy' ? '上一張還在選:先在螢幕上拖框或按 Esc'" "code === 'capture_busy_' + code ? '上一張還在選:先在螢幕上拖框或按 Esc'"
# SP5 a fifth capture is started when 4 pictures are already attached
k "    if (CT.att.length + (CT.txt || []).length >= 4) { CT.note = '附件一次最多 4 個:先送出或拿掉一個再截'; return render(); }" "    if (CT.att.length + (CT.txt || []).length >= 4 && false) { CT.note = '附件一次最多 4 個:先送出或拿掉一個再截'; return render(); }"
