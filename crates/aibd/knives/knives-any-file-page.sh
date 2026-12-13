#!/usr/bin/env bash
# aib-knives: os=any
# AP1–AP7: the page sends any file to AIB as it is, one at a time, never a folder or more than 1 GB,
# and never sends a message while a file is still on its way. All turn
# the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# AP1 a message goes while a file is still on its way (red on file_busy_sent)
k apps/web/dist/ws.js "    if (CT.fil.some((x) => x.busy)) return '檔案還在傳,傳完再送';" ""
# AP2 the name goes in the header as it is (red on file_headers)
k apps/web/dist/ws.js "x.setRequestHeader('X-AIB-File-Name', encodeURIComponent(it.name));" "x.setRequestHeader('X-AIB-File-Name', it.name);"
# AP3 two files go at once (red on file_not_one_at_a_time)
k apps/web/dist/ws.js "    if (CT.fil.some((x) => x.xhr)) return;" ""
# AP4 a file over 1 GB is sent (red on file_bad_taken)
k apps/web/dist/ws.js "if (f.size > FILE_MAX) {" "if (f.size > FILE_MAX * 2) {"
# AP5 a file's own name is put in the page as it is (red on file_chip)
k apps/web/dist/ws.js "<b title=\"\${esc(x.name)}\">\${esc(x.name.length > 40 ? x.name.slice(0, 39) + '…' : x.name)}</b>" "<b title=\"\${esc(x.name)}\">\${x.name}</b>"
# AP6 × leaves the upload running (red on file_x_not_aborted)
k apps/web/dist/ws.js "if (x) x.abort();" ""
# AP7 a file is sent to an AIB without the route (red on file_sent_to_old_aibd)
k apps/web/dist/ws.js "    if (!fileOk(kind)) {" "    if (false) {"
