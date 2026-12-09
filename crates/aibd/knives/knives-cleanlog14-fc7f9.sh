#!/usr/bin/env bash
# aib-knives: os=unix
# fc7f9 清理卡「清理 | 記錄」分頁 + 四級分段 + 紅級另走(ebab8 11-28 15:01 / 15:43;DECISION-cleanup-catalog-ebab8-1128 r1 r3;6770f DESIGN-cleanlog;3e53b PRE-READ-cleanlog-patrol CL2 / CL5 / L1 / L4)
# 第 14 份(11-29 pv10 #904:一檔超過 crate knives 的時限,依序切開;刀的內容與順序不變)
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
# PGWO4 開席卡人格排在品牌前
k '[['\''品牌'\'', b.provider], ['\''人格'\'', b.persona_uid], ' '[['\''人格'\'', b.persona_uid], ['\''品牌'\'', b.provider], '
# PGWO5 開席卡的模板名沒截
k ''\'' · 模板 '\'' + fpCut(ptOf(b.tpl_uid).name, FP_NAME_SHOWN)' ''\'' · 模板 '\'' + ptOf(b.tpl_uid).name'
# PGWO6 收回卡名字排在警告前
k '(o.rev !== f.rev ? '\''(已改到 rev '\'' + o.rev + '\'',收回到 rev '\'' + f.rev + '\'')'\'' : '\'''\'') + fpCut(o.name, FP_NAME_SHOWN)' 'fpCut(o.name, FP_NAME_SHOWN) + (o.rev !== f.rev ? '\''(已改到 rev '\'' + o.rev + '\'',收回到 rev '\'' + f.rev + '\'')'\'' : '\'''\'')'
# PGWO7 收回卡把模式本身寫成模板編號
k 'f.tpl_uid.slice(5) + '\'' 模式本身,沒有用模板'\''' 'f.tpl_uid'
# PGWO8 推分支卡沒有頭碼
k '(h ? [['\''頭碼'\'', h]] : []).concat(' '[].concat('
# PGWO9 推分支卡頭對不上還列一列空的
k '(h ? [['\''頭碼'\'', h]] : []).concat(' '[['\''頭碼'\'', h || '\''(AIB 會列)'\'']].concat('
# PGWO11 推分支卡的分支列混進倉名
k '['\''分支'\'', b.branch, true], ['\''範圍'\'', '\''只推 web/' '['\''分支'\'', b.repo + '\'' '\'' + b.branch, true], ['\''範圍'\'', '\''只推 web/'
# PGWO12 別的分支的頭也拿來列
k 'O.repo === b.repo && O.branch === b.branch && /^[0-9a-f]{12,40}$/' 'O.repo === b.repo && /^[0-9a-f]{12,40}$/'
# GB1 指引三顆鈕又被寫回「新增夥伴視窗開著」那一段(ebab8 11-29 07:37 真預覽點了沒反應)
k '      if (x.closest('\''[data-addgo]'\'')) return doAdd();' '      if (x.closest('\''[data-greach]'\'')) return hrCheck(); if (x.closest('\''[data-addgo]'\'')) return doAdd();'
# 左欄主機模組重新設計(Andy 11-29 07:28 / 07:38)
# HM1 說明預設攤開
k '<details class="hshelp"><summary' '<details class="hshelp" open><summary'
# HM2 位址沒點開就攤出來
k 'const det = open ? `<div class="hscx">' 'const det = true ? `<div class="hscx">'
# HM3 沒檢查過就算連得上
k 'c === '\''no_key'\'' || !c ? { st: c ? '\''key'\'' : '\''none'\'', k: '\''cur'\'', c: '\'''\'', code: c }' 'c === '\''no_key'\'' ? { st: '\''key'\'', k: '\''cur'\'', c: '\'''\'', code: c } : !c ? { st: '\''ok'\'', k: '\''ok'\'', c: '\''ok'\'', code: c }'
# HM4 不認得的結果碼當成連得上
k 'c = r && HR_CODES.includes(r.code) ? r.code : '\'''\''; return c === '\''ok'\''' 'c = r ? r.code : '\'''\''; return c === '\''ok'\'' || c === '\''made_up'\'''
# HM5 連不上不寫原因
k '<div class="acnote bad">${esc(gW('\''reach'\'')[P.code])}</div>' '<div class="acnote bad"></div>'
# HM6 卡上的檢查連線不是主鈕
k 'class="go hsgo" data-hschk="1"' 'class="k sm2" data-hschk="1"'
# HM7 卡上的檢查連線沒接動作
k 'if (x.closest('\''[data-hschk]'\'')) { await hrCheck(); return true; }' 'if (x.closest('\''[data-hschk]'\'')) { return true; }'
# HM8 點卡不會開
k 'H.open = H.open === hx.dataset.hsx ? '\'''\'' : hx.dataset.hsx;' 'H.open = '\'''\'';'
# HM9 授權行原文預設攤開
k '<details class="hsraw"><summary' '<details class="hsraw" open><summary'
# HM10 登記完指引不重讀
k 'if (typeof guideLoad === '\''function'\'') guideLoad(true).then(() => render()).catch(() => {}); }' '}'
# HM11 登記完不展開那張卡
k 'H.open = r && typeof r.id === '\''string'\'' ? r.id : '\'''\'';' 'H.open = '\'''\'';'
# HM12 缺主機金鑰時不打開進階
k 'F.adv = true; H.msg = { bad: true, text: hsW('\''needKey'\'') };' 'H.msg = { bad: true, text: hsW('\''needKey'\'') };'
# HM13 缺主機金鑰還是舊的一句
k 'H.msg = { bad: true, text: hsW('\''needKey'\'') }; H.busy = false; render(); const i' 'H.msg = { bad: true, text: '\''沒有加:'\'' + hsWhy(e) }; H.busy = false; render(); const i'
# HM14 進階預設攤開
k '<details class="hsadv" ${F.adv || F.hostkey || F.from ? '\''open'\'' : '\'''\''}>' '<details class="hsadv" open>'
# HM15 英文的下一步沒譯
k 'stKey: '\''Next: place the key'\'',' 'stKey: '\''下一步:放鑰匙'\'','
# HM16 韓文少一個字
k 'none: '\''아직 등록된 서버가 없습니다'\'',' 'none: '\'''\'','
# HM17 抬頭的登記鈕寫死中文
k 'data-srvnew="1">${esc(hsW('\''add'\''))}</button>' 'data-srvnew="1">+ 登記</button>'
# 重新配對(ebab8 11-29 07:28 (a)(c))
# RP1 沒配對也跳重新配對橫幅
k 'S.repairCode = PREFILL && typeof token === '\''function'\'' && token() ? PREFILL : '\'''\'';' 'S.repairCode = PREFILL;'
# RP2 配對畫面上也疊橫幅
k 'return S.repairCode && !S.pair ? S.repairCode : '\'''\''; };' 'return S.repairCode ? S.repairCode : '\'''\''; };'
# RP3 橫幅沒有不用鈕
k '<button type="button" class="k" data-repairno="1">${esc(rpW('\''no'\''))}</button></div>` : '\'''\''}' '</div>` : '\'''\''}'
# RP4 用新碼重新配對沒丟掉舊憑證
k 'if (!nc) return render(); dropToken(); S.paired = false; S.pair = { view: '\''code'\'', code: nc, msg: rpW('\''fill'\'') };' 'if (!nc) return render(); S.paired = false; S.pair = { view: '\''code'\'', code: nc, msg: rpW('\''fill'\'') };'
# RP5 已配對時網址換新碼沒反應
k '    else if (typeof token === '\''function'\'' && token()) { S.repairCode = nc; render(); }' '    else if (false) { S.repairCode = nc; render(); }'
# RP6 主機因配對被拒沒有重新配對鈕
k 'H.msg = { bad: true, repair: true, text: rpW(' 'H.msg = { bad: true, text: rpW('
# RP7 換版留下的配對說成籠統那句
k 'text: rpW(hsCode(e) === '\''pair_carried'\'' ? '\''carried'\'' : '\''stale'\'') };' 'text: rpW('\''stale'\'') };'
# RP8 別的拒絕原因也給重新配對鈕
k '${H.msg.repair ? `<div class="hsact"><button type="button" class="go hsgo" data-repair="1">' '${true ? `<div class="hsact"><button type="button" class="go hsgo" data-repair="1">'
# RP9 英文的重新配對沒譯
k 'again: '\''Pair again'\'',' 'again: '\''重新配對'\'','
# pair_carried 一處接住(08de5 IFACE-n61-page-keys r3 §7)
# RP10 換版前的配對沒有被共用處理接住
k 'e.body && e.body.error && e.body.error.code].includes('\''pair_carried'\'') && typeof rpW' 'e.body && e.body.error && e.body.error.code].includes('\''pair_carried_x'\'') && typeof rpW'
# 彙總:不咬的把數(上面每把已印 KNIFE-MISS 與錨點)
if [ -n "$KNIFE_MISS" ]; then echo "knives-cleanlog14-fc7f9: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-cleanlog14-fc7f9: 全咬"
