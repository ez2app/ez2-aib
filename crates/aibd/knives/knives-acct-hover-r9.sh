#!/usr/bin/env bash
# aib-knives: os=any
# r9-3 帳號 hover 卡(主人同意的帳號 hover 草圖)
# k broken turn the_page_is_checked_without_a_browser (ws-static) red.
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.js: $1" >&2; }; }
kc() { python3 -I scripts/knife.py apps/web/dist/ws.css "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.css: $1" >&2; }; }
# AH1 85 以上不算紅(照舊 100 才紅)
k '(p >= 85 ? '\''full'\''' '(p >= 100 ? '\''full'\'''
# AH2 60 不算金
k 'p >= 60 ? '\''hi'\'' : '\''lo'\'');' 'p >= 70 ? '\''hi'\'' : '\''lo'\'');'
# AH3 1–4% 一格都不亮
k 'q < n || (q === 0 && p > 0)' 'q < n'
# AH4 方格旁不寫數字
k '<b>${p === null ? '\''—'\'' : p + '\''%'\''}</b>' '<b></b>'
# AH5 方案用猜的
k '<span class="acplan${pm.plan ? '\'''\'' : '\'' unk'\''}">${esc(pm.plan || '\''方案未知'\'')}</span>${tag}</div>${achMini(mine)}' '<span class="acplan">Claude Max</span>${tag}</div>${achMini(mine)}'
# AH6 一滑過就跳
k 'const ACH_IN = 120, ACH_OUT = 250;' 'const ACH_IN = 0, ACH_OUT = 250;'
# AH7 一離開就收(來不及移到小卡)
k 'const ACH_IN = 120, ACH_OUT = 250;' 'const ACH_IN = 120, ACH_OUT = 0;'
# AH8 展開中也跳小卡
k 'if (!n || S.acuOpen[k] === true) return achHide();' 'if (!n) return achHide();'
# AH9 從名字移到小卡就收
k 'const to = e.relatedTarget; if (inPop(to) || (nameOf(to) && nameOf(to).dataset.achov === AH.k)) return;' 'const to = e.relatedTarget;'
# AH10 Esc 收不掉
k 'if (e.key === '\''Escape'\'' && AH.k) achHide();' 'if (false) achHide();'
# AH11 太舊不標
k 'const got = at ? (old ?' 'const got = at ? (false ?'
# AH12 全部同步也按不回報額度的三家
k 'if (!ACU_NO_QUOTA.includes(k)) acuSync(k);' 'acuSync(k);'
# AH13 名字不能點開
k 'class="achn" data-achov="${esc(k)}" data-acuopen="${esc(k)}"' 'class="achn" data-achov="${esc(k)}"'
# AH14 接力沒標下一個
k 'next && next.id === a.id ? '\''<span class="actag next">下一個</span>'\''' 'false ? '\''<span class="actag next">下一個</span>'\'''
# AH15 小卡貼底也往下長(超出畫面)
k 'p.classList.toggle('\''up'\'', !below);' 'p.classList.toggle('\''up'\'', false);'
# AH16 全部同步鈕沒接
k '{ const sa = x.closest('\''[data-acusyncall]'\''); if (sa) { acuSyncAll(); return; } }' ''
# AH19 接力卡頭沒寫幾個帳號 / 用哪個
k '<span class="acs">${esc(relay ? achRelayWord(k) : st)}</span>' '<span class="acs">${esc(st)}</span>'
# AH20 展開後每組沒有自己的用量
k 'miniHtml = `<div class="armini">${achMini(aUsage)}</div>`;' 'miniHtml = '\'''\'';'
# AH21 重畫後滑鼠移開小卡收不掉
k 'if (AH.out) return; AH.out = true; clearTimeout(AH.t); AH.t = setTimeout(achHide, ACH_OUT);' 'return;'
# AH17 低用量還是藍(不是綠)
kc '.acsq.lo i.on{background:var(--green)}' '.acsq.lo i.on{background:var(--blue)}'
# AH18 登入卡收合列低用量還是藍
kc '.acc .acq .acmb u.on{background:var(--green)}' '.acc .acq .acmb u.on{background:var(--blue)}'
# AH22 名字的虛線底拉滿整欄
kc 'min-width:0;justify-self:start;max-width:100%;width:auto}' 'min-width:0}'
# AH33 接力列名字被截時看不到全名
k '<b class="arnm" title="${esc(name)}">' '<b class="arnm">'
# AH34 展開後又寫「每1週」
k ': '\''每週'\'') + (ACU_TIER' ': '\''每1週'\'') + (ACU_TIER'
# AH35 窄欄瀏覽器選單不換行(名字狀態被切)
kc '.arrow .arline .arbr{order:9;flex:1 1 100%;' '.arrow .arline .arbr{order:0;flex:0 1 auto;'

# 彙總:不咬的把數(上面每把已印 KNIFE-MISS 與錨點)
if [ -n "$KNIFE_MISS" ]; then echo "knives-acct-hover-r9: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-acct-hover-r9: 全咬"
