#!/usr/bin/env bash
# aib-knives: os=any
# SL1–SL6 (12-10): the site card's 「看錯誤」 tab over site_logs_read. Only an owner or admin sees it and only
# when aibd lists the act; the body is the tool's four fields; a log line (a visitor can write one) is shown as
# text only; aibd's refusals have plain words.
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# SL1 an analyst gets the tab (red on slg_gate)
k apps/web/dist/ws.js "const slgCan = (h, s) => hasAct('site_logs_read') === true && !!ezSiteCode(s) && !!h && (h.role === 'owner' || h.role === 'admin');" "const slgCan = (h, s) => hasAct('site_logs_read') === true && !!ezSiteCode(s) && !!h;"
# SL2 the log lines go into the page as HTML (red on slg_line_as_html)
k apps/web/dist/ws.js "<pre class=\"slgpre\">\${esc(G.lines.join('\\n'))}</pre>" "<pre class=\"slgpre\">\${G.lines.join('\\n')}</pre>"
# SL3 the line count is sent as picked, unchecked (red on slg_body)
k apps/web/dist/ws.js "lines: SLG_LINES.includes(Number(K.lines)) ? Number(K.lines) : 200," "lines: Number(K.lines),"
# SL4 a refusal is shown as the generic word (red on slg_error_word)
k apps/web/dist/ws.js "for (const c of cs) if (Object.prototype.hasOwnProperty.call(SLG_E, c)) return SLG_E[c];" ""
# SL5 a not-done answer is shown as an empty log (red on slg_not_done_word)
k apps/web/dist/ws.js "if (r && r.done === false) throw Object.assign(new Error('not_done'), { body: r }); " ""
# SL6 the tab is not on the site card (red on slg_panel_not_wired)
k apps/web/dist/ws.js "\${slgOn && slgK.open ? slgHtml(h, s) : ''}" ""
