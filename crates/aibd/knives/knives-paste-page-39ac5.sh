#!/usr/bin/env bash
# 長文附件(39ac5 12-07,B42 NOTE-long-paste-9ad07-1207;Andy「多字變成文件檔?」):貼上超過 8 KB / 200 行、拖 .txt / .md / .html
# ⇒ 附件塊;送出經 paste_put 存檔再跟附圖同一條 media 交給席;輸入框不再無聲截斷;沒有 paste_put 整封擋下、說清楚。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, b42_*) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# P1 門檻放寬成 16 KB
k u8len\(t\)\ \>\ PASTE_BIG u8len\(t\)\ \>\ PASTE_BIG\ \*\ 2
# P2 長文照樣貼進輸入框
k if\ \(t\ \&\&\ pasteBig\(t\)\)\ \{\ e.preventDefault\(\)\; if\ \(t\ \&\&\ pasteBig\(t\)\)\ \{
# P3 aibd 沒有 paste_put 也照送
k if\ \(!ctHas\(\'paste_put\'\)\)\ throw\ new\ Error\( if\ \(false\)\ throw\ new\ Error\(
# P4 再按送出又存一份
k for\ \(const\ t\ of\ CT.txt\)\ if\ \(!t.id\)\ \{ for\ \(const\ t\ of\ CT.txt\)\ \{
# P5 送出後長文附件沒清
k if\ \(media.length\)\ \{\ CT.att\ =\ \[\]\;\ CT.txt\ =\ \[\]\;\ CT.txtOpen\ =\ -1\;\ \} if\ \(media.length\)\ \{\ CT.att\ =\ \[\]\;\ \}
# P6 輸入框又無聲截斷
k rows=\"2\"\ placeholder=\"�$'\217'��$'\215' rows=\"2\"\ maxlength=\"32768\"\ placeholder=\"�$'\217'��$'\215'
# P7 超過 32 KB 不改附件(送出被 aibd 擋)
k if\ \(typed\ \&\&\ u8len\(typed\)\ \>\ SEND_MAX if\ \(false\ \&\&\ typed\ \&\&\ u8len\(typed\)\ \>\ SEND_MAX
# P8 檔名沒跳脫
k esc\(t.name\ \|\|\ \'貼�$'\212'�$'\232'$'\204'�$'\225'��$'\226'$'\207'\'\) \(t.name\ \|\|\ \'貼�$'\212'�$'\232'$'\204'�$'\225'��$'\226'$'\207'\'\)
# P9 圖和長文分開算上限
k CT.att.length\ +\ CT.txt.length\ \>=\ ATT_MAX CT.txt.length\ \>=\ ATT_MAX
# P10 拖檔副檔名只比開頭(a.txt.exe 也收)
k const\ TXT_FILE\ =\ /\\.\(txt\|md\|markdown\|html\?\)\$/i\; const\ TXT_FILE\ =\ /\\.\(txt\|md\|markdown\|html\?\)/i\;
