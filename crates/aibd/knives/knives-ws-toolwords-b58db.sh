#!/usr/bin/env bash
# aib-knives: os=any
# r45 程式用字全翻第一批(對話):工具名、狀態字、CLI 英文狀態、模型代號(b58db 12-17;9ad07 SPEC-tool-words 79a0b14c):刀照目標檔分，錨 ws.js 的 TOOL_W / toolWord / wkHtml / runStream、r40-i18n 那幾句
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面寫守這一處的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# TW1 少一個字(看收件匣;r45_tool_words_ctl)
k ws.js "'zh-TW': { seat_inbox: '看收件匣', seat_send:" "'zh-TW': { seat_send:"
# TW2 某一語少一個字(英文的驗收;r45_tool_words_ctl)
k ws.js "seat_handoff: 'Hand off work', seat_receipt: 'Hand in a receipt', seat_verify: 'Verify'," "seat_handoff: 'Hand off work', seat_receipt: 'Hand in a receipt',"
# TW3 退路印出原名(r45_tool_words_fallback)
k ws.js "m[1] === 'aibd' ? toolSay('aib', { x: sp(m[2]) })" "m[1] === 'aibd' ? n"
# TW4 切語言沒換(英文仍印中文;r45_tool_words_target)
k ws.js "return TOOL_W[l] ? l : 'zh-TW'; };" "return 'zh-TW'; };"
# TW5 工具列照印程式名(r45_tool_words_guard)
k ws.js '<span>${esc(toolLine(c))}</span>${st}</button>' '<span>${esc(c.name)}</span>${st}</button>'
# TW6 原始名稱不放提示、點開也沒有(r45_tool_words_guard)
k ws.js "const raw = typeof toolRaw === 'function' ? toolRaw(c) : '';" "const raw = '';"
# TW7 傳訊息不講給誰(r45_tool_words_target)
k ws.js "return x ? L[k][1].replace('{x}', x) : L[k][0];" "return L[k][0];"
# TW8 codex 的 shell 不歸到跑指令(r45_tool_words_target)
k ws.js "    shell: 'Bash', exec_command: 'Bash'," "    exec_command: 'Bash',"
# TW9 跑測試不講(r45_tool_words_lang)
k ws.js "if (TEST_RE.test(cmd)) return TOOL_W[toolLg()].test;" ""
# TW10 綁站清單又自己一份字(r45_tool_words_one_table;12-17 L2 改錨到分組那一行)
k ws.js "const r = toolPlain(t), v = toolVerb(String(t));" "const r = toolPlain(t), v = String(t).replace(/_/g, ' ');"
# TW11 額度到了照印英文(r45_cli_words)
k ws.js "if (typeof isLimitText === 'function' && isLimitText(t)) return cliW('limit');" ""
# TW12 跑中那張卡把白話蓋掉、原文沒進提示(r45_cli_words)
k ws.js "txt: cw || s.slice(0, 160), raw: cw ? s.slice(0, 300) : ''" "txt: s.slice(0, 160), raw: ''"
# TW13 模型照印代號(r45_cli_words)
k ws.js "return x && typeof x.label === 'string' && x.label.trim() ? x.label.trim().slice(0, 64) : m;" "return m;"
# TW14 狀態字沒有四語(r45_tool_status_lang)
k r40/r40-i18n.js "    '執行中': ['Running', '実行中', '실행 중']," ""
# TW15 別家伺服器取 AIB 的工具名也當成 AIB 的(afb95 REVIEW-r45-toolwords1;r45_tool_words_not_spoofed)
k ws.js "b = m ? (m[1] === 'aibd' ? m[2] : '') : n" "b = m ? (true ? m[2] : '') : n"
# TW16 外來名稱的方向 / 零寬字元不拿掉(L1;r45_tool_words_plain)
k ws.js '.replace(/[\p{Cc}\p{Cf}]/gu, '"''"');' '.replace(/[]/gu, '"''"');'
# TW17 綁站差異:幾個工具合成同一個字,不寫幾個(L2;r45_bnd_raw_names)
k ws.js $'${R.length > 1 ? esc(bndW(\'nTools\'' $'${R.length > 99 ? esc(bndW(\'nTools\''
# TW18 綁站差異:按指紋前看不到原名(L2;bnd_tools_in_code)
k ws.js $'</summary>${[...G.values()].flat()' $'</summary>${[].flat()'
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-ws-toolwords-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-ws-toolwords-b58db: 全咬"
