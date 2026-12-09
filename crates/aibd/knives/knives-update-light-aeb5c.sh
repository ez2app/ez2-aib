#!/usr/bin/env bash
# aib-knives: os=unix
# UL-P1–UL-P15 左上更新燈的頁面(aeb5c 12-08;DECISION-update-lights-5b560-1208 A / Q4,aibd #960 18992 的 light):
# 綠 ✓ = 新的正式版、黃「預覽」= 新的預覽版;none / 不認得不亮;舊 aibd 沒 light ⇒ 綠;--upd-* 色、光圈跟燈色;卡全列正式 / 預覽。
# k / kc broken turn the_page_is_checked_without_a_browser (ws-static) red.
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.js: $1" >&2; }; }
kc() { python3 -I scripts/knife.py apps/web/dist/ws.css "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.css: $1" >&2; }; }
# UL-P1 aibd 說 none / red 也亮(頁面自己看 newer)(紅在 upd_light_not_drawn)
k "UPD_LIGHTS.includes(i.light) ? i.light : ''; if (!kind) return null;" "UPD_LIGHTS.includes(i.light) ? i.light : 'green'; if (!kind) return null;"
# UL-P2 頁面認得紅燈(紅要等 U5 簽章清單)(紅在 upd_light_not_drawn)
k "const UPD_LIGHTS = ['green', 'yellow'];" "const UPD_LIGHTS = ['green', 'yellow', 'red'];"
# UL-P3 舊 aibd 沒 light 就不亮(紅在 upd_light_old_aibd)
k "!Object.prototype.hasOwnProperty.call(i, 'light') ? 'green' :" "!Object.prototype.hasOwnProperty.call(i, 'light') ? '' :"
# UL-P4 黃燈畫成綠(紅在 upd_light_yellow)
k 'hasnew upd-${n.kind}' 'hasnew upd-green'
# UL-P5 標記沒有字 / 形狀(灰階分不出)(紅在 upd_brand_card:綠燈的 ✓)
k "<i class=\"bnew\" aria-hidden=\"true\">\${esc(updW(n.kind === 'yellow' ? 'tagY' : 'tagG'))}</i>" '<i class="bnew" aria-hidden="true"></i>'
# UL-P6 黃燈的唸法還是「有新版本」(紅在 upd_light_yellow)
k "updW(n.kind === 'yellow' ? 'hasPv' : 'has', n.latest)" "updW('has', n.latest)"
# UL-P7 卡沒列預覽版(紅在 upd_card_not_both)
k "[['stable', 'green'], ['preview', 'yellow']]" "[['stable', 'green']]"
# UL-P8 卡列了沒有更新的版本(紅在 upd_card_not_newer_listed)
k "x && typeof x === 'object' && x.newer === true &&" "x && typeof x === 'object' &&"
# UL-P9 黃燈沒換色(紅在 upd_light_tokens)
kc '.brandt.hasnew.upd-yellow{--upd-c:var(--upd-yellow);--upd-rgb:var(--upd-yellow-rgb)}' ''
# UL-P10 呼吸光圈還是固定金色(紅在 upd_glow_not_light_colour)
kc '42.857%{box-shadow:0 0 0 4px rgba(var(--upd-rgb),.55)' '42.857%{box-shadow:0 0 0 4px rgba(232,185,58,.55)'
# UL-P11 標記底色還是紅(紅在 upd_mark_not_light_colour)
kc '.brandt .bnew{position:absolute;top:-8px;right:-8px;z-index:6;min-width:16px;height:16px;padding:0 4px;box-sizing:border-box;border-radius:8px;background:var(--upd-c);' '.brandt .bnew{position:absolute;top:-8px;right:-8px;z-index:6;min-width:16px;height:16px;padding:0 4px;box-sizing:border-box;border-radius:8px;background:var(--red);'
# UL-P12 卡上的新版號不跟燈色(紅在 upd_mark_not_light_colour)
kc '.brandt .ucard .uvv b{color:var(--upd-c);' '.brandt .ucard .uvv b{color:var(--gold);'
# UL-P13 燈卡把本機候選的第二行灰字(預覽 pv19-rN · 安裝於 …)丟了(5b560 12-08)(紅在 upd_card_local_label_lost)
k "<b>\${esc(n.latest)}</b></div>\${updPre('div')}" "<b>\${esc(n.latest)}</b></div>"
# UL-P14 燈卡的 aria-label 沒念那一行(紅在 upd_card_local_label_lost)
k "(v ? ' · ' + say + updPreSay() : '')" "(v ? ' · ' + say : '')"
# UL-P15 燈卡的框不跟燈色(綠燈金框)(18992 #969 N1)(紅在 upd_card_frame_not_light_colour)
kc 'border:1px solid var(--upd-c,var(--gold));' 'border:1px solid var(--gold);'
[ -z "${KNIFE_MISS}" ] || { echo "update-light: ${#KNIFE_MISS} knife(s) missed" >&2; exit 1; }
