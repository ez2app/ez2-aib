#!/usr/bin/env bash
# aib-knives: os=unix
# 合併面板整段四語(fc7f9 11-26,ebab8 02:4x「不留中文段」;6770f 51384fcd78 kind / code):mgT 查表、預覽步驟 / 別台 / 沒還原的項照代碼出字、使用者資料經 esc。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, 6770f merge block) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# MP1 (不查表一律中文)
k 'const t = (MG_TX[askLang()] || {})[z] || z;' 'const t = z;'
# MP2 (英文少一條)
k '"整筆還原": "Undo the whole merge",' ''
# MP3 (不照 effects kind)
k 'byKind = EF.length > 0 && EF.every((x) => x && mgEffWords(x));' 'byKind = false;'
# MP4 (少寫進合併紀錄那步)
k '.concat(mgT('\''寫進合併紀錄'\''))' ''
# MP5 (不看 other_hosts_kind)
k 'P.other_hosts_kind === '\''other_hosts_unchanged'\'' ?' 'false ?'
# MP6 (不看 kept kind)
k 'z = Object.prototype.hasOwnProperty.call(MG_KEPT, k.kind) ? MG_KEPT[k.kind] : '\'''\''' 'z = '\'''\'''
# MP7 (kept target 沒 esc)
k 'const t = esc(String(k.target || '\'''\''))' 'const t = String(k.target || '\'''\'')'
# MP8 (預覽步驟沒 esc)
k '${SL.map((x) => `<li>${esc(x)}</li>`)' '${SL.map((x) => `<li>${x}</li>`)'
# MP9 (notes_ 前綴沒字)
k '/^notes_/.test(k) ? '\''搬筆記沒成功'\''' 'false ? '\''搬筆記沒成功'\'''
# MP12 (換人格寫 uid 不寫名)
k '|| [t, t])[1]; return mgT('\''@{seat}' '|| [t, t])[0]; return mgT('\''@{seat}'
# MP13 (永久封存那步沒字)
k ': x.days === null ? mgT('\''封存被併的那個,不設期限(隨時可整筆還原)'\'') : '\'''\''' ': '\'''\'''
# MP14 (筆記改過的檔不列)
k '(k.kind === '\''notes_changed'\'' && Array.isArray(k.files) && k.files.length ?' '(false ?'
# MP15 (日文少一條)
k '"AIB 會做這幾步": "AIB が行う手順",' ''
# MP16 (韓文佔位錯)
k '"{n} 天": "{n}일",' '"{n} 天": "{d}일",'
