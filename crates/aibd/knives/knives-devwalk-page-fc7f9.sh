#!/usr/bin/env bash
# dev-walk 頁頂色帶(fc7f9 12-07,DESIGN-dev-walk-real-page r1 · afb95 L4;aeb5c 副審 L1 / L2):
# health 回 dev_test:true 才畫「開發測試 · 不是正式資料」,頁面沒有關的方法;配對頁 health 晚到也要重畫。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, dev_bar_*) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# DB1 字串 "true" 也亮(只認真的 true)
k 'const devBar = () => (S.devTest !== true ?' 'const devBar = () => (!S.devTest ?'
# DB2 色帶沒接進頂端
k '  const pvBar = () => devBar() + wlBar() + dryBar() + pvBar0();' '  const pvBar = () => wlBar() + dryBar() + pvBar0();'
# DB3 health 有值就算 dev-test
k 'const dv = !!(j && j.dev_test === true);' 'const dv = !!(j && j.dev_test);'
# DB4 色帶上多一顆關閉鈕
k '<div class="devbar" role="status">開發測試 · 不是正式資料</div>' '<div class="devbar" role="status">開發測試 · 不是正式資料<button type="button" data-devclose="1">×</button></div>'
# DB5 health 改了不重畫
k 'if (pvApplyHealth(j) || ch) render();' 'if (pvApplyHealth(j)) render();'
# DB6 頁面另一處也寫 S.devTest(頁面自己能關)
k '  const pvBar = () => devBar()' '  const devOff = () => { S.devTest = false; };
  const pvBar = () => devBar()'
# DB7 配對頁重畫判斷沒含色帶(health 比配對頁晚回來時色帶不畫,aeb5c L1)
k "askLang() : '', S.devTest === true]);" "askLang() : '']);"
