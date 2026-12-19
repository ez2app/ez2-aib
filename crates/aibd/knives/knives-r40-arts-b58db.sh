#!/usr/bin/env bash
# aib-knives: os=any
# r44 AI 的成品小卡(b58db 12-17,Andy 20:0x;9ad07 派):刀照目標檔分，只錨 r40-arts.js、ws.js outCard 那兩處、chat-group40 C47、chat.html 載入
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面寫守這一處的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# AR1 同一個路徑出現兩次畫兩張(r44_arts_find)
k r40/r40-arts.js "if (EXT.includes(e) && !out.includes(p)) out.push(p);" "if (EXT.includes(e)) out.push(p);"
# AR2 一則回覆不設上限(r44_arts_find)
k r40/r40-arts.js "if (out.length >= MAX) break;" ""
# AR3 每畫一次都問 aibd(r44_arts_cards)
k r40/r40-arts.js "if (can('file_cards') && !c.cards && !c.busy && !c.err) load(k);" "if (can('file_cards')) load(k);"
# AR4 舊 aibd 也去問、沒說還不能預覽(r44_arts_old_aibd)
k r40/r40-arts.js "if (!can('file_cards')) return chips(c.paths, '這版 AIB 還不能預覽檔案');" ""
# AR5 路徑沒跳脫(r44_arts_escape)
k r40/r40-arts.js '<code data-no-t>${esc(p)}</code>' '<code data-no-t>${p}</code>'
# AR6 單席窗的回覆沒畫成品(r44_arts_hooked)
k ws.js '<div class="body">${mdHtml(text)}</div>${AR ? AR.block(text, key, S.mode) : '"''"'}' '<div class="body">${mdHtml(text)}</div>${'"''"'}'
# AR7 收起的卡沒標「📎 n 個成品」(r44_arts_hooked)
k ws.js '${AR ? AR.badge(text, key) : '"''"'}<span class="msg-tm">' '<span class="msg-tm">'
# AR8 共同對話沒畫成品(chat-group40 產生檔，先紅在 r40_regen_equals_dist;r44_arts_hooked 也守)
k r40/chat-group40.js "window.__r40Arts.block(m.body,'g:'+m.id,String(m.from_seat||''))" "''"
# AR9 成品那幾句不在翻譯表(r44_arts_lang)
k r40/r40-i18n.js "    ['📎 {n} 個成品', [" "    ['📎 {n} 件成品', ["
# AR10 機密的檔照樣顯示(18992 secret_withheld;r44_arts_hooked)
k r40/r40-arts.js "if (r.secret_withheld === true) body.textContent = '這個檔看起來含密碼或權杖，沒有顯示';" "if (false) body.textContent = '';"
# AR11 成品卡下面的「預覽 檔名」沒套佈景的底與字(白底淺字;Andy 12-19;reason: r46_art_preview_btn_themed)
k r40/r40-extra.css '.artvs .s,.artlay header .s,' '.artlay header .s,'
# AR12 預覽層的「關閉」同一種漏法(reason: r46_art_preview_btn_themed)
k r40/r40-extra.css '.artvs .s,.artlay header .s,' '.artvs .s,'
# AR13 圖片卡按「預覽」拿檔名去問(aibd 回 out_of_scope,大圖看不到;reason: r46_art_image_path)
k r40/r40-arts.js "return x.path || (c.cards.length === c.paths.length ? c.paths[i] : '') || x.name || '';" "return x.path || x.name || '';"
# AR14 很長的檔名把鈕撐出泡泡(aeb5c L2;reason: r46_art_preview_btn_long_name)
k r40/r40-extra.css '.artvs .s{max-width:100%;overflow-wrap:anywhere;' '.artvs .s{'
# AR15 「看這張圖」看結果有沒有被截斷:大圖那列沒有鈕(reason: r46_readimg_big_and_win)
k ws.js "if (!res || res.err || res.lost || !seatId" "if (!res || res.err || res.lost || res.big || !seatId"
# AR16 讀檔失敗、還在跑也給鈕(reason: r46_readimg_no_button)
k ws.js "if (!res || res.err || res.lost || !seatId" "if (!seatId"
# AR17 不在共用資料夾也給鈕(reason: r46_readimg_no_button)
k ws.js 'if (!/[\\/]\.ez2-aib[\\/]pending[\\/]/.test(p) || ' 'if ('
# AR18 送出去的是檔名,不是原始路徑(reason: r46_readimg_sends_path)
k r40/r40-arts.js "cards: [{ name: name(p), path: p }]" "cards: [{ name: name(p), path: name(p) }]"
# AR19 沒有這個動作的舊 aibd 也畫鈕(reason: r46_readimg_old_aibd)
k ws.js " || window.__hasAct('file_view') !== true) return '';" ") return '';"
# AR20 aibd 不給看時把代碼丟給人看(reason: r46_readimg_why)
k r40/r40-arts.js ": why({ refused: e.code }) || '讀不到:'" ": '讀不到:'"
# AR21 列接回舊的畫法,鈕從來不出現(reason: r46_readimg_old_aibd)
k ws.js "h: (typeof wkRow === 'function' ? wkRow : wkHtml)(c, RES.get(c.id) || (full ? OUT_LOST : undefined), seatId)" "h: wkHtml(c, RES.get(c.id) || (full ? OUT_LOST : undefined))"
# AR22 網頁的鈕又叫「預覽」(reason: r47_arts_open_as_code)
k r40/r40-arts.js "(/\\.html?\$/i.test(n) ? '以程式碼開啟'" "(/\\.html?\$/i.test(n) ? '預覽'"
# AR23 兩個網頁的鈕長得一樣,分不出是哪一個(reason: r47_arts_open_as_code)
k r40/r40-arts.js "(many > 1 ? ' ' + esc(n) : '')" "''"
# AR24 有檔名的那句少了翻譯(先紅 r41_i18n_table_whole;r47_arts_open_as_code_lang 在後面)
k r40/r40-i18n.js "['以程式碼開啟 {x}', ['Open {x} as code'," "['以程式碼開啟 {y}', ['Open {y} as code',"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-r40-arts-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-r40-arts-b58db: 全咬"
