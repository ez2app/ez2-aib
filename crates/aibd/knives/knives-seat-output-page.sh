#!/usr/bin/env bash
# aib-knives: os=any
# SO1-SO29: the page reads a long seat output by segments (API-seat-output-segments r2 §7): the last
# 500 lines first, earlier ones on scroll without a gap or a repeat, cut / changed / paused said, a
# file fetched only on a click and only under aibd's own name. All turn
# the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# SO1 opening a seat reads from its first line (red on seg_loads_from_first_line; 001c4 12-15 re-anchored: c27ff6f278 SEG_FIRST, aa71ce3cb9 outMb())
k apps/web/dist/ws.js "      const r = await segGet(segBase(id) + '?limit=' + SEG_FIRST + outMb());" "      const r = await segGet(segBase(id) + '?after=0&limit=' + SEG_FIRST + outMb());"
# SO2 a batch read on scroll that does not end right before the first line shown passes (red on seg_scroll_up_gap_or_dup)
k apps/web/dist/ws.js "      if (!ok || (L.length && L[L.length - 1].n !== o.prev - 1)) o.gap = true;" ""
# SO3 a line sent twice is kept twice (red on seg_dup_kept)
k apps/web/dist/ws.js "for (const x of L) if (x.n > last && x.n < hi) { out.push(x); last = x.n; }" "for (const x of L) if (x.n < hi) { out.push(x); last = x.n; }"
# SO4 a segment cut short is not said (red on seg_cut_not_shown)
k apps/web/dist/ws.js "      if (g.state === 'cut') out.push(" "      if (false) out.push("
# SO5 a segment changed after it was kept is not said (red on seg_changed_not_shown)
k apps/web/dist/ws.js "      if (g.state === 'changed') out.push(" "      if (false) out.push("
# SO6 a paused store is not warned (red on seg_paused_not_warned)
k apps/web/dist/ws.js "    if (I && I.store && I.store.state === 'paused') out.push(" "    if (false) out.push("
# SO7 any file name is fetched (red on seg_file_name_not_checked)
k apps/web/dist/ws.js "    if (!sid || !OUT_FILE_RE.test(name)) return;" "    if (!sid) return;"
# SO8 lines are dropped while the person reads back (red on seg_dropped_while_reading_back)
k apps/web/dist/ws.js "    if (o.items.length > SEG_KEEP && !S.tlFree) {" "    if (o.items.length > SEG_KEEP) {"
# SO9 new lines read by segments do not wake the guide (red on seg_guide_not_nudged)
k apps/web/dist/ws.js "    if (n > 0 && typeof guideNudge === 'function') guideNudge();" ""
# SO10 an svg is taken as a picture (afb95 REVIEW 69abd064b0 L1 a; red on seg_svg_as_image)
k apps/web/dist/ws.js "  const OUT_IMG_KIND = /^image\/(png|jpeg|gif|webp)\$/;" "  const OUT_IMG_KIND = /^image\/(png|jpeg|gif|webp|svg\+xml)\$/;"
# SO11 what the file reads as is not checked before it is shown as a picture (afb95 L1 a; red on seg_data_url_not_checked)
k apps/web/dist/ws.js "        if (!/^data:image\/(png|jpeg|gif|webp);base64,/.test(url)) throw" "        if (false) throw"
# SO12 a file name goes into the page as it is (afb95 L1 b; red on seg_file_name_not_escaped)
k apps/web/dist/ws.js "'📄 看全文'} \${esc(f.name)}\${esc(kb)}" "'📄 看全文'} \${f.name}\${esc(kb)}"
# SO13 any file name is listed (afb95 L1 b; red on seg_file_name_not_filtered)
k apps/web/dist/ws.js "it.files.filter((f) => f && typeof f.name === 'string' && OUT_FILE_RE.test(f.name)).slice(0, 12)" "it.files.filter((f) => f && typeof f.name === 'string').slice(0, 12)"
# SO14 aibd's error word goes into the page as it is (afb95 L1 c; red on seg_err_not_escaped)
k apps/web/dist/ws.js "st.err ? \`<i class=\"bad\">\${esc(st.err)}</i>\`" "st.err ? \`<i class=\"bad\">\${st.err}</i>\`"
# SO15 a version not read yet is taken as an old aibd (aeb5c REVIEW 69abd064b0 M1; red on seg_version_not_waited)
k apps/web/dist/ws.js "    if (S.version === undefined) {" "    if (false) {"
# SO16 a whole file is read before it is cut to 200 KB (aeb5c L1; red on seg_text_read_whole)
k apps/web/dist/ws.js "      if (n >= OUT_TEXT_MAX) { cut = true;" "      if (false) { cut = true;"
# SO17 reading back keeps every line read (afb95 REVIEW 69abd064b0 N1; red on seg_hard_cap)
k apps/web/dist/ws.js "      if (o.items.length > SEG_HARD) { o.items.splice(SEG_HARD);" "      if (false) { o.items.splice(SEG_HARD);"
# SO18 new lines are read while reading back at the cap (afb95 N1; red on seg_hard_cap_follow)
k apps/web/dist/ws.js "    if (S.tlFree && o.items.length >= SEG_HARD) return false;" ""
# SO19 another seat's open files stay (afb95 N1; red on seg_files_kept_other_seat)
k apps/web/dist/ws.js "    if (S.outSid !== id) { S.outSid = id; outFilesKeep(id); }" ""
# SO20 open files have no cap (afb95 N1; red on seg_files_no_cap)
k apps/web/dist/ws.js "for (const k of ks.slice(0, Math.max(0, ks.length - OUT_FILE_KEEP))) drop(k);" ""
# SO21 a file read that comes back after the seat changed is written back (afb95 REVIEW ec1520a931 N1; red on seg_file_late_after_switch)
k apps/web/dist/ws.js "    const put = (v) => { if (S.outFile[key] !== mine) return false;" "    const put = (v) => { if (false) return false;"
# SO22 a late picture is kept though its file is gone (afb95 N1; red on seg_file_late_img_kept)
k apps/web/dist/ws.js "        if (put({ img: true })) OUT_IMG.set(key, url);" "        put({ img: true }); OUT_IMG.set(key, url);"
# SO23 a file read again keeps its old place and is the next one dropped (aeb5c REVIEW-page-rcpts N1; red on seg_file_retry_dropped)
k apps/web/dist/ws.js "delete S.outFile[key]; S.outFile[key] = mine;" "S.outFile[key] = mine;"
# SO24 two reads of one seat at the same time (Andy 12-18; red on seg_two_at_once_say_gap)
k apps/web/dist/ws.js "const on = SEG_BUSY.get(id); if (on) return on;" ""
# SO25 a bad batch is said at once, not read again first (red on seg_gap_not_reread_first)
k apps/web/dist/ws.js "      if (o.gap && segRetry(id)) { delete S.out[id]; return segLoad(id); }" ""
# SO26 a seat that stays bad is read again each time and never said (red on seg_gap_reread_forever)
k apps/web/dist/ws.js "|| Date.now() - (SEG_RE[id] || 0) < 60000) return false;" ") return false;"
# SO27 what the person is reading back is taken away by the second read (red on seg_reread_while_reading_back)
k apps/web/dist/ws.js "if (S.tlFree || Date.now() - (SEG_RE[id] || 0) < 60000) return false;" "if (Date.now() - (SEG_RE[id] || 0) < 60000) return false;"
# SO28 earlier lines that fail once are not asked for again (red on seg_up_not_retried)
k apps/web/dist/ws.js "const r = await rd().catch(rd);" "const r = await rd();"
# SO29 a read aibd never answers is waited for without end, and the seat's output stops (afb95 REVIEW 3899321a6f M1; red on seg_hung_read_blocks)
k apps/web/dist/ws.js "{ signal: AbortSignal.timeout(SEG_WAIT) }" "{}"
