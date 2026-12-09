#!/usr/bin/env bash
# aib-knives: os=unix
# 合併還原後續頁面(fc7f9 11-26,ebab8 轉 6770f dcaa781657):undoing = 還原中(四語)、kept_changed retry:true = 寫不回去、還原中繼續讀進度、batch_state 人話。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, 6770f merge block) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# UN1 (英文「還原中」)
k 'en: '\''Undoing…'\''' 'en: '\''Undo'\'''
# UN2 (undoing 不分支(落回「合併中…」))
k 'b.state === '\''undoing'\'' ? `<div' 'b.state === '\''undoing_'\'' ? `<div'
# UN3 (寫入失敗也寫成「合併後改過」)
k 'return (k.retry === true ? mgT('\''「{t}」寫不回去' 'return (false ? mgT('\''「{t}」寫不回去'
# UN4 (還原中不再讀進度)
k ' || M.done.log.state === '\''undoing'\'') && n < 150' ') && n < 150'
# UN5 (409 batch_state 沒有人話)
k 'batch_state: '\''這批正在還原或已經還原了'\'', ' ''
# UN6 (日文「還原中」)
k 'ja: '\''元に戻しています…'\''' 'ja: '\''元に戻す'\'''
# UN7 (韓文「還原中」)
k 'ko: '\''되돌리는 중…'\''' 'ko: '\''되돌리기'\'''
# UN8 (中文「還原中」)
k '{ '\''zh-TW'\'': '\''還原中…'\'',' '{ '\''zh-TW'\'': '\''還原'\'','
