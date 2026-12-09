#!/usr/bin/env bash
# aib-knives: os=unix
# 全頁拖檔防護(39ac5 12-07;aeb5c REVIEW-b42-page-9ae0a4e0dc N、REVIEW-dropguard-41798958e6 N1–N3,9ad07 派):
# 共用的 dropguard.js 每一頁都載;拖的是檔案就擋住瀏覽器預設(不會打開那個檔、離開 AIB 頁);只有能放的地方顯示可放,
# 其他地方顯示不可放並跳一行原因;工作區頁的原因由 ws.js dropWhy 給(文字檔講實際原因)。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, dropguard_* / dropwhy_*) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kf() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# D1 拖檔經過時沒擋(放下就被瀏覽器打開)
kf dropguard.js $'    if (!isFiles(e)) return;\n    e.preventDefault();\n    const w = why(e);' $'    if (!isFiles(e)) return;\n    const w = why(e);'
# D2 放下沒擋
kf dropguard.js '    e.preventDefault(); tell(why(e) || NO);' '    tell(why(e) || NO);'
# D3 不能放的地方也顯示可放(N2)
kf dropguard.js "e.dataTransfer.dropEffect = w ? 'none' : 'copy';" "e.dataTransfer.dropEffect = 'copy';"
# D4 輸入框已收下的也再提示一次
kf dropguard.js '    if (taken) return; // 收檔的地方' '    if (false) return; // 收檔的地方'
# D5 連拖字也擋
kf dropguard.js "const isFiles = (e) => !!(e && e.dataTransfer && [...(e.dataTransfer.types || [])].includes('Files'));" 'const isFiles = (e) => !!(e && e.dataTransfer);'
# D6 拖曳中同一句一直跳
kf dropguard.js '    if (!m || m === D.last) return; D.last = m;' '    if (!m) return; D.last = m;'
# D7 文字檔不講實際原因(N1)
kf ws.js "'這裡現在收不了文字附件(這一版 AIB 還不支援);可以打開檔案、複製內容貼上'" "'這種檔不能放這裡'"
# D8 工作區頁的提示沒接上提示列(aeb5c L1:保留測試切片的錨點)
kf ws.js "window.aibDrop.say = (m) => { say(m, 'err'); S.dropHint = S.hint; render(); };" 'window.aibDrop.say = null;'
# D9 存檔頁沒載(N3:每一頁都要)
kf saved.html '<script src="dropguard.js" defer></script>' ''
# D10 輸入框連圖片也不收
kf ws.js "    if (its.some((x) => /^image\//.test(x.type))) return '';" ''
# D11 拖曳中型別不明也判不收(Safari 這類不給型別的,圖拖不進輸入框;aeb5c M1)
kf ws.js "    if (!fs1 && (!its.length || its.some((x) => x.type === ''))) return '';" ''
# D12 收下圖片後不拿掉拖檔紅字(aeb5c REVIEW-dropguard-7014aad3b6 N)
kf ws.js 'if (fs.length) { e.preventDefault(); dropHintOff(); attAdd(fs); return; }' 'if (fs.length) { e.preventDefault(); attAdd(fs); return; }'  # 合 #964 後圖走 attAdd(aeb5c)
# D13 拿掉紅字不看是不是拖檔講的那句(別的提示也被清掉)
kf ws.js '  function dropHintOff() { const on = !!S.dropHint && S.hint === S.dropHint;' '  function dropHintOff() { const on = true;'
# D14 拖檔講的話沒記下來(收下後紅字清不掉)
kf ws.js "say(m, 'err'); S.dropHint = S.hint; render();" "say(m, 'err'); render();"
# D15 拿掉了但沒重畫(收圖只開標註窗,紅字還在畫面上;真瀏覽器走查抓到的)
kf ws.js "S.hintKind = ''; render(); }" "S.hintKind = ''; }"
