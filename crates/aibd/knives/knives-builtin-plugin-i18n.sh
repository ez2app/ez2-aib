#!/usr/bin/env bash
# aib-knives: os=any
# BL1-BL5: the built-in plugins say their title and summary in the page's four languages (R22;
# PLAN-builtin-plugin-i18n-39ac5-1211). The words stay in each plugin's own file, so the aibd test
# every_builtin_plugin_speaks_four_languages is their only guard; the page picks the summary by
# language from the card and falls back to the plugin's own words.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
u() { python3 -I scripts/knife.py crates/aibd/src/plugins_page.rs "$1" "$2" \
  --expect-fail plugins_page::tests::every_builtin_plugin_speaks_four_languages \
  -- cargo test -p aibd --locked --lib plugins_page::tests::every_builtin_plugin_speaks_four_languages; }
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# BL1 a built-in leaves out one language of its summary (red on builtin_lang_missing)
u '        "ko":"계정 릴레이: 같은 AI의 계정을 여러 개 미리 로그인해 두면, 하나가 한도에 도달했을 때 새로 여는 좌석이 자동으로 다음 계정을 씁니다. 추가, 삭제, 순서 변경은 모두 직접 확인해야 합니다.",' ''
# BL2 the Chinese summary is not the plugin's own words (red on builtin_zh_not_summary)
u '"zh-TW":"清理空間:只列 AI' '"zh-TW":"清理空間:只列出 AI'
# BL3 a built-in leaves out one language of its title, so the page shows its code name (red on builtin_title_is_code)
u '        "ja":"パフォーマンスと温度",' ''
# BL4 the page shows the plugin's own summary in every language (red on plg_sum_not_by_lang)
k "if (pt) return pt; " ""
# BL5 a plugin with no words in the language shows nothing (red on plg_sum_lost_original)
k "const plgSum = (p) => { const pc = p && typeof icObj === 'function' ? icObj(p.card) : null, pt = pc && typeof icPick === 'function' ? icPick(pc, 'summary').text : ''; if (pt) return pt; const s = String((p && p.summary) || '');" "const plgSum = (p) => { const pc = p && typeof icObj === 'function' ? icObj(p.card) : null, pt = pc && typeof icPick === 'function' ? icPick(pc, 'summary').text : ''; if (pt) return pt; const s = '';"
