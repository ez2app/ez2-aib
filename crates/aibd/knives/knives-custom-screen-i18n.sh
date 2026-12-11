#!/usr/bin/env bash
# aib-knives: os=any
# CI1-CI11: the custom screen tab and the plugin page's empty line follow the page language (r23 walk,
# 12-11): one word table in four languages with the same keys, no Chinese left in English or Korean,
# errors, warnings and the top bars included; outside Traditional Chinese the "Showing now" row may wrap
# its buttons (CI8-CI11).
# All turn the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# CI1 the words ignore the page language (red on cs_html_not_in_language)
k apps/web/dist/ws.js "const l = typeof askLang === 'function' ? askLang() : 'zh-TW', D = CS_T[l] || CS_T['zh-TW'];" "const l = 'zh-TW', D = CS_T[l] || CS_T['zh-TW'];"
# CI2 an English word is missing and falls back to Chinese (red on cs_words_four_languages)
k apps/web/dist/ws.js "apply: 'Apply', " ""
# CI3 a Korean word is the Chinese one copied (red on cs_words_copied_chinese)
k apps/web/dist/ws.js "discard: '버리기'" "discard: '不要'"
# CI4 a word asked for under a name the table does not have (red on cs_word_key_missing)
k apps/web/dist/ws.js "'</span><span>' + esc(csT('note2')) + '</span></div>';" "'</span><span>' + esc(csT('noteTwo')) + '</span></div>';"
# CI5 a warning written straight in Chinese (red on cs_html_not_in_language)
k apps/web/dist/ws.js "out.push(csT('warnUtf8'));" "out.push('你的樣式檔不是 UTF-8');"
# CI6 the preview top bar written straight in Chinese (red on cs_bar_not_in_language)
k apps/web/dist/ws.js "<b>' + esc(csT('barLook1')) + '</b>'" "<b>這是預覽:改好的樣子。</b>'"
# CI7 the plugin page's empty line written straight in Chinese (red on plugin_empty_not_in_language)
k apps/web/dist/ws.js "|| \`<div class=\"apin\">\${esc(uiW('emptyCat'))}</div>\`);" "|| '<div class=\"apin\">這個分類目前沒有項目</div>');"
# CI8 the "Showing now" row outside Traditional Chinese gets no class, so its text column is squeezed to a word a line (red on cs_en_row_squeezed)
k apps/web/dist/ws.js "<div class=\"cscard csrow\${csWrap ? ' cswrap' : ''}\">" "<div class=\"cscard csrow\">"
# CI9 the row's rule is gone from the style (red on cs_en_row_squeezed)
k apps/web/dist/ws.css ".cscard.csrow.cswrap>.grow{min-width:200px}" ".cscard.csrow.cswrap>.grow{min-width:0}"
# CI10 only English wraps; Japanese and Korean stay squeezed (red on cs_ja_ko_row_squeezed)
k apps/web/dist/ws.js "    const csWrap = typeof askLang === 'function' && askLang() !== 'zh-TW';" "    const csWrap = typeof askLang === 'function' && askLang() === 'en';"
# CI11 Traditional Chinese wraps too, which changes its layout (red on cs_zh_row_changed)
k apps/web/dist/ws.js "    const csWrap = typeof askLang === 'function' && askLang() !== 'zh-TW';" "    const csWrap = typeof askLang === 'function';"
