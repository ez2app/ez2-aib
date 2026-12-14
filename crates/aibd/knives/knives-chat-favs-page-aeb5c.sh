#!/usr/bin/env bash
# aib-knives: os=any
# FV1–FV12 (aeb5c 12-09, Andy: favourites vanish after an update or a restart): every way the page writes a favourite goes to
# aibd (fav_add without ids, fav_edit, fav_move, fav_cats_set; 18992 feat/chat-favs-18992-1209 dfb5dbe265) and a fresh page
# reads the same list back from a fake aibd. Each, broken, turns the_page_is_checked_without_a_browser
# (apps/web/test/ws-static.test.cjs) red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# FV1 a pasted favourite stays in this page only (red on fav_paste_not_saved)
k '    favPut(nf, body); return nf;' '    return nf;'
# FV2 the same text twice keeps two rows here though aibd keeps one (red on fav_dup_kept)
k 'if ((CT.favs || []).some((f) => f !== nf && f.id === id)) CT.favs = CT.favs.filter((f) => f !== nf); else nf.id = id;' 'nf.id = id;'
# FV3 ↑ / ↓ only reorders this page (red on fav_lost_after_reload)
k "    if (mv.id && to.id && ctHas('fav_move')) act(" "    if (mv.id && to.id && ctHas('fav_move_')) act("
# FV4 an edit only changes this page (red on fav_edit_lost)
k "    if (f.id && ctHas('fav_edit') && Object.keys(body).length) act(" "    if (f.id && ctHas('fav_edit_') && Object.keys(body).length) act("
# FV5 the category list is not saved (red on fav_cats_lost)
k "  const saveFavCats = () => { if (ctHas('fav_cats_set')) act(" "  const saveFavCats = () => { if (ctHas('fav_cats_set_')) act("
# FV6 a favourite you wrote reads back with no author (red on fav_msg_ids_lost)
k "from: x.seat_id ? 'seat:' + x.seat_id : 'human:', at: x.at" "from: x.seat_id ? 'seat:' + x.seat_id : '', at: x.at"
# FV7 an old aibd without fav_add still gets called (red on fav_offline_calls)
k "    if (!ctHas('fav_add')) return null;" "    if (!ctHas('fav_add') && false) return null;"
# FV8 a favourite aibd refused stays on the page (red on fav_refused_kept)
k "      .catch((e) => { CT.favs = (CT.favs || []).filter((f) => f !== nf); say(errText(e), 'err'); render(); });" "      .catch((e) => { say(errText(e), 'err'); render(); });"
# FV9 「這一版 AIB 還不會保存…」 goes away while edits / moves / categories are still page-only (red on ct_miss_ignores_fav_acts)
k "    const miss = ['send_history_list', 'fav_add', 'fav_edit', 'fav_move', 'fav_cats_set', 'screen_capture'].filter((t) => !ctHas(t));" "    const miss = ['send_history_list', 'fav_add', 'screen_capture'].filter((t) => !ctHas(t));"
# FV10 the page asks for the IFACE's 50 only, so the 51st on is gone after a reload (red on fav_over_50_lost)
k "const r = await act('fav_list', { all: true });" "const r = await act('fav_list', {});"
# FV11 edit / move before aibd returns the fav_id only changes this page (red on fav_pending_edit_local)
k "  const favWait = (f) => !!(f && !f.id && ctHas('fav_add'));" "  const favWait = (f) => false;"
# FV12 a from that is not an aibd id (seat:import) is sent as a seat_id and the favourite is kept under a seat that does not exist (red on fav_bad_seat_id_sent)
k "    if (/^seat_/.test(sid) && favIdOk(sid)) body.seat_id = sid;" "    if (favIdOk(sid)) body.seat_id = sid;"
