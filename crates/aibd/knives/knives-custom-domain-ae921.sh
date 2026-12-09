#!/usr/bin/env bash
# aib-knives: os=unix
# ae921 自有網域分流 + 根網域 www 確認 + DNS 複製鈕 + 上線鈕 (12-02)
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.js: $1" >&2; }; }
# CDOM1 根網域沒問過 www 就送規劃要咬
k "if (L && d && !ezIsPlatformDom(h, d) && ezIsRootDom(d))" "if (false && L && d && !ezIsPlatformDom(h, d) && ezIsRootDom(d))"
# CDOM2 平台網域不該跳 www 問題要咬
k "if (L && d && !ezIsPlatformDom(h, d) && ezIsRootDom(d))" "if (L && d && true && ezIsRootDom(d))"
# CDOM3 上線鈕不走 fingerAct 要咬
k "await fingerAct('ez2_site_golive'," "await act('ez2_site_golive',"
# CDOM4 golive 看到 state running / done true 就寫已上線要咬
k "const op = { operation_id: r.operation_id, state: String(r.state || 'queued'), action: 'golive'" "const op = { operation_id: r.operation_id, state: 'succeeded', action: 'golive'"
# CDOM5 沒能力時也送 www_mode 要咬
k "if (mode === 'create' && wwwMode && ezCanWww((E.list || []).find((y) => y && y.id === id))) req.www_mode = wwwMode;" "if (mode === 'create' && wwwMode) req.www_mode = wwwMode;"
# CDOM6 EZ_LC_ACTS 漏 golive 要咬
k "const EZ_LC_ACTS = ['create', 'archive', 'remove', 'golive'];" "const EZ_LC_ACTS = ['create', 'archive', 'remove'];"
if [ -n "$KNIFE_MISS" ]; then
  echo "KNIFE-FAILED" >&2
  exit 1
fi
