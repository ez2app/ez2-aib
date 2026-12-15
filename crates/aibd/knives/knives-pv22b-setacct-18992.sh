#!/usr/bin/env bash
# aib-knives: os=unix
# 新外框設定頁的「AI 帳號與外掛」(9ad07 12-15 pv22b;GUIDE-pv22b-addkey-18992-1215):外掛(多帳號接力的開關)和 AI 登入
# (各家「+ 加帳號」/ 貼 API Key)在設定頁畫得出來;一塊畫壞只壞那一塊。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, np_set_*) red.
# os=unix: page_static runs node (Windows not_yet_windows_verified).
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kf() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# SA1 設定頁不畫帳號與外掛那段(reason: np_set_no_accounts)
kf ws.js '${npAcctHtml()}<section><h2>聯絡與待審</h2>' '<section><h2>聯絡與待審</h2>'
# SA2 AI 登入區(加帳號)沒畫(reason: np_set_no_accounts)
kf ws.js "    try { login = typeof aiLoginHtml === 'function' ? aiLoginHtml() : ''; }" "    try { login = ''; }"
# SA3 外掛區丟例外就整段不見(reason: np_set_accounts_one_breaks_all)
kf ws.js "    try { plg = typeof pluginsHtml === 'function' ? pluginsHtml() : ''; } catch (e) { try { console.warn('npAcctHtml plugins', e); } catch (_) { /* 沒有 console */ } plg = '<div class=\"apin\">外掛區畫不出來</div>'; }" "    plg = typeof pluginsHtml === 'function' ? pluginsHtml() : '';"
echo "knives-pv22b-setacct: 全咬"
