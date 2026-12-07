#!/usr/bin/env bash
# 檔案拖到不收的地方(39ac5 12-07,aeb5c REVIEW-b42-page-9ae0a4e0dc N、9ad07 小修):document 的 dragover / drop 擋住瀏覽器預設
# (不會直接打開那個檔、離開 AIB 頁),沒人收的檔跳「這種檔不能放這裡」;拖字、拖卡片照舊,#inp 收下的不重複提示。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, dropguard_*) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# D1 拖檔經過時沒擋(放下就被瀏覽器打開)
k "document.addEventListener('dragover', (e) => { if (dragFiles(e)) e.preventDefault(); });" "document.addEventListener('dragover', (e) => { if (dragFiles(e)) return; });"
# D2 放下沒擋
k "if (!dragFiles(e) || e.defaultPrevented) return; e.preventDefault(); say(" "if (!dragFiles(e) || e.defaultPrevented) return; say("
# D3 沒提示
k "say('這種檔不能放這裡', 'err'); render(); });" "render(); });"
# D4 #inp 已收下的也再提示一次
k 'if (!dragFiles(e) || e.defaultPrevented) return;' 'if (!dragFiles(e)) return;'
# D5 連拖字也擋
k "const dragFiles = (e) => !!(e.dataTransfer && [...(e.dataTransfer.types || [])].includes('Files'));" 'const dragFiles = (e) => !!e.dataTransfer;'
