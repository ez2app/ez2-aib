#!/usr/bin/env bash
# aib-knives: os=any
# 開席以前寫明人格會送到哪家公司(uiux，只改頁面):錨 aib-page.js、r40/r40-data.js、r40/r40-brand.js、r40/shell.js、ws.js
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;括號裡是要紅的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# PG1 公司名單少一家(host_grid_wiring)
k aib-page.js "grok: 'xAI', agy: 'Google' };" "grok: 'xAI' };"
# PG2 還不知道的那三家也說會送(uiux_goes_old_says_only_what_it_knows)
k r40/r40-data.js "b === 'claude' || b === 'codex' ? 'start' : ''" "'start'"
# PG3 跟第一句話一起送的沒說(uiux_goes_first_message)
k r40/r40-data.js "by === 'first_message' ? tr(" "false ? tr("
# PG4 不看 aibd 說的(uiux_goes_first_message)
k r40/r40-data.js "own(C, b) ? C[b] : " ""
# PG5 這張卡沒有內文，還說會送人格(uiux_goes_follows_the_answer)
k r40/r40-data.js "if (p.by === null) TOLD[u + '|' + brand] = null; else" "if (p.by === null) return; else"
# PG6 別人的卡沒有內文，算到每一位(uiux_goes_follows_the_answer)
k r40/r40-data.js "if (p.by === null) TOLD[u + '|' + brand] = null;" "if (p.by === null) TOLD[brand] = '';"
# PG7 開著的那一位也說會送(uiux_goes_open_one_says_nothing)
k r40/r40-data.js "if (!mk || (s && s.on)) return '';" "if (!mk) return '';"
# PG8 開席的回答沒有記下來(uiux_goes_said_before_opening)
k r40/r40-data.js "if (api.told) api.told(a.u, a.brand, r);" ""
# PG9 換品牌的窗，aibd 給了內容就不寫(uiux_goes_said_before_changing_brand)
k r40/r40-brand.js "first.shown.length ? goes : [[" "first.shown.length ? [] : [["
# PG10 日文沒有這一句(uiux_goes_four_lang)
k r40/r40-data.js "'この AI の権限の説明は {x} に送られます'" "'它的權限說明會送到 {x}'"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-uiux-persona-goes: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-uiux-persona-goes: 全咬"
