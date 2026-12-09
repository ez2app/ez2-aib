#!/usr/bin/env bash
# aib-knives: os=unix
# fc7f9 清理卡「清理 | 記錄」分頁 + 四級分段 + 紅級另走(ebab8 11-28 15:01 / 15:43;DECISION-cleanup-catalog-ebab8-1128 r1 r3;6770f DESIGN-cleanlog;3e53b PRE-READ-cleanlog-patrol CL2 / CL5 / L1 / L4)
# 第 3 份(11-29 pv10 #904:一檔超過 crate knives 的時限,依序切開;刀的內容與順序不變)
# k / kc broken turn the_page_is_checked_without_a_browser (ws-static) red.
# ebab8 / 90856 n=55 a1c:一把不咬不再停在那裡(set -e 讓後面 81 把沒跑)⇒ 每把都跑、最後彙總;有任何一把不咬 ⇒ 整檔 rc 1(判紅照舊)
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.js: $1" >&2; }; }
kc() { python3 -I scripts/knife.py apps/web/dist/ws.css "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.css: $1" >&2; }; }
ki() { python3 -I scripts/knife.py apps/web/dist/index.html "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS index.html: $1" >&2; }; }
# LOD4 沒有最吃的程式
k 'if (t) { const pc = num(t.pct)' 'if (false) { const pc = num(t.pct)'
# LOD5 沒說百分比是占整台
k 'if (pc != null) tt = pc + '\''% 是占整台 CPU'\''; }' '}'
# SPA1 can_add false 也出補登鈕
k 'if (!(d.policy === '\''loaded'\'' && d.can_add === true && W.length && hasAct(SP_ADD) === true)) return msg;' 'if (!(d.policy === '\''loaded'\'' && W.length && hasAct(SP_ADD) === true)) return msg;'
# SPA2 沒有 act 也出鈕
k '&& W.length && hasAct(SP_ADD) === true)) return msg;' '&& W.length)) return msg;'
# SPA3 路徑不跳脫
k '<span class="sppath" title="${esc(w.path)}">(${esc(spPath(w.path))})</span>' '<span class="sppath" title="${esc(w.path)}">(${spPath(w.path)})</span>'
# SPA4 沒寫現有的不動
k '只加上面這幾個,現有的不動。' '只加上面這幾個。'
# SPA5 拒絕碼不翻
k 'text: Object.prototype.hasOwnProperty.call(SP_ADD_ERR, rc) ? SP_ADD_ERR[rc] : errText(e) };' 'text: errText(e) };'
# SPA6 補登鈕沒接
k 'if (S.add && x.closest('\''[data-spadd]'\'')) { spAdd(); return; }' 'if (S.add && x.closest('\''[data-spadd]'\'')) { return; }'
# SPA7 開不了席的視窗沒有補登
k '${spAddHtml()}${S.sp && S.sp.d && spNeed(S.sp.d) ? spCard(S.sp) :' '${S.sp && S.sp.d && spNeed(S.sp.d) ? spCard(S.sp) :'
# SPA8 選品牌的視窗沒有補登
k '${guideTourLine()}${spAddHtml()}' '${guideTourLine()}'
# SPA9 結果字被藏
k 'const msg = SP.amsg ? `<div class="${SP.amsg.bad ? '\''aerr'\'' : '\''aok'\''}"' 'const msg = false ? `<div class="${SP.amsg.bad ? '\''aerr'\'' : '\''aok'\''}"'
# AGY3 Antigravity 沒說會上網搜尋
k 'if (!(pv && (pv.key === '\''agy'\'' || pv.id === '\''agy'\''))) return base;' 'return base;'
# AGY4 不能上網沒換掉
k '|| base.includes('\''不能上網'\'') ? AGY_WEB' '? AGY_WEB'
# SPA10 有簽章的列沒寫官方簽章
k '${w.signer ? `<small>官方簽章${' '${w.signer ? `<small>${'
# CIN1 上限字又寫秒數
k ''\'','\'' + t.slice(0, 5) + '\'' 後再試'\''' ''\'','\'' + t + '\'' 後再試'\'''
# CIN2 結果字又黏在鈕後面
kc '.rlmsg{display:block;margin-top:4px}' '.rlmsg{margin-top:4px}'
# CIN3 開不了席的標題沒有下一步
k ''\''先登入下面任一家 AI,就能開始加夥伴。'\''' ''\''這台現在開不了任何 AI,所以不能加席。'\'''
# CIN4 教學格又寫已登入
k 'claude: '\''裝好 Claude 並登入'\''' 'claude: '\''找到 Claude 並已登入'\'''
# CIN5 開席被擋又寫已過期
k ''\'' 還沒登入,席沒有開。按下面「登入 '\''' ''\'' 沒登入或已過期,席沒有開。按下面「登入 '\'''
# SPF1 灰列下一步不分是不是它都指到補登鈕
k '&& hasAct(SP_ADD) === true && inW) return' ') return'
# SPF2 這版沒有補登 act 也叫人按鈕
k 'd.can_add === true && hasAct(SP_ADD) === true && inW)' 'd.can_add === true && inW)'
# SPF3 沒找到程式又寫成要加設定
k 'if (d && d.policy === '\''loaded'\'' && Array.isArray(d.would_add)) return '\''AIB' 'if (false) return '\''AIB'
# SPF4 灰列又只寫這台沒設定
k '(p.why === '\''這台沒設定'\'' ? '\'' · '\'' + spNextStep(p.key) : '\'''\'')' ''\'''\'''
# SPF5 下拉下面那行沒接上
k '${tabs}${spNote(PV)}${tp ?' '${tabs}${tp ?'
# SPF6 一家都開不了的視窗沒寫下一步
k ': p.why === '\''這台沒設定'\'' ? '\''。怎麼辦:'\'' + esc(spNextStep(p.key)) : '\'''\''}' ': '\'''\''}'
# SPF7 下拉下面那行把沒裝的也列進來
k 'filter((p) => !p.open && p.why === '\''這台沒設定'\'')' 'filter((p) => !p.open)'
# SPF8 在補登清單裡但按不了又寫沒找到
k 'if (d && inW) return' 'if (false) return'
# CSK1 略過清單預設又整段展開
k 'op = O.skipOpen === true,' 'op = true,'
# CSK2 點了不會收合 / 展開
k 'S.opt.skipOpen = !S.opt.skipOpen; return render();' 'return render();'
# CSK3 正在用的版本又印碼
k 'current: '\''正在用的版本'\'', ' 'current: '\''current'\'', '
# CSK4 太大沒量又印碼
k 'too_big_not_measured: '\''太大，來不及量'\'',' 'too_big_not_measured: '\''too_big_not_measured'\'','
# CSK5 不認得的碼直接印出來
k '(r ? CLEAN_SKIP[r] || '\''其他原因'\'' :' '(r ? CLEAN_SKIP[r] || r :'
# CSK6 Mac 上也說 Windows 只量 npm
k 'if (O.winUnmeasured && /^win/.test(clOs())) h +=' 'if (O.winUnmeasured) h +='
# CSK7 路徑又擠成一行
k '<li><span class="clskp">' '<span class="clskp">'
# CSK8 掃描中不畫進度
k 'if (O.loading) return h + (O.prog ?' 'if (O.loading) return h + (false ?'
# 彙總:不咬的把數(上面每把已印 KNIFE-MISS 與錨點)
if [ -n "$KNIFE_MISS" ]; then echo "knives-cleanlog3-fc7f9: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-cleanlog3-fc7f9: 全咬"
