#!/usr/bin/env bash
# aib-knives: os=any
# AR1–AR7 (aeb5c 12-09, Andy r7: pressing 「重綁」 on Codex blew the page apart): while a relogin runs, the login card
# (device mode) or the paste row sits in a full-width .acrl under the card's title row, never inside the title row's
# button slot; the title row keeps one disabled 「重綁中…」; one card that throws only breaks that card. Each, broken, turns
# the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# AR1 the running login card goes back into the title row (red on ai_relog_card_in_header)
k apps/web/dist/ws.js "(RLx ? '<button type=\"button\" class=\"k\" disabled>重綁中…</button>' : relogHtml(k, true)" "(RLx ? relogHtml(k, true) : relogHtml(k, true)"
# AR2 the full-width row is not drawn in the list card (red on ai_relog_card_in_header)
k apps/web/dist/ws.js '<span class="acbtn">${btn}</span></div>${cardMetaRow}${flow}${note}' '<span class="acbtn">${btn}</span></div>${cardMetaRow}${note}'
# AR3 every card shows the running login, not only its own provider (red on ai_relog_card_other_provider)
k apps/web/dist/ws.js 'S.relog && S.relog.provider === rk && !S.relog.done ? S.relog : null;' 'S.relog && !S.relog.done ? S.relog : null;'
# AR4 one card that throws takes the whole panel (red on ai_card_error_takes_panel)
k apps/web/dist/ws.js 'const cards = P.map(([k, nm]) => { try { return one([k, nm]); } catch (err) {' 'const cards = P.map(([k, nm]) => { try { return one([k, nm]); } finally {} try {} catch (err) {'
# AR5 the full-width row loses its CSS (red on ai_relog_flow_css)
k apps/web/dist/ws.css '.acrl{margin:6px 0 8px;min-width:0}' '.acrl{margin:6px 0 8px}'
# AR6 the grid detail drops the full-width row (18992 REVIEW-pr978 N1) (red on ai_relog_grid_flow_missing)
k apps/web/dist/ws.js '<span class="acs">${esc(GL[0])}</span></div>${acuMetaRow(k, nm)}${flow}${note}' '<span class="acs">${esc(GL[0])}</span></div>${acuMetaRow(k, nm)}${note}'
# AR7 a paste-mode relogin (Claude) throws while drawing: only the every-provider sweep sees it (9ad07 / 18992 REVIEW-pr978 N2) (red on ai_card_error_in_normal_draw)
k apps/web/dist/ws.js 'const flow = RLx ? `<div class="acrl">${relogHtml(k, true)}</div>` : '"''"';' 'const flow = RLx ? (RLx.mode === '"'paste'"' ? RLx.x.y : `<div class="acrl">${relogHtml(k, true)}</div>`) : '"''"';'
