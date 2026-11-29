#!/usr/bin/env bash
# fc7f9 清理卡「清理 | 記錄」分頁 + 四級分段 + 紅級另走(ebab8 11-28 15:01 / 15:43;DECISION-cleanup-catalog-ebab8-1128 r1 r3;6770f DESIGN-cleanlog;3e53b PRE-READ-cleanlog-patrol CL2 / CL5 / L1 / L4)
# 第 9 份(11-29 pv10 #904:一檔超過 crate knives 的時限,依序切開;刀的內容與順序不變)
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
# RD7 開頁不叫(ebab8 22:39 換版補登卡)
k 'S.version = v; renderSoft(); if (typeof rdInit === '\''function'\'') rdInit(); if (typeof dryCheck' 'S.version = v; renderSoft(); if (typeof dryCheck'
# RD8 錯誤不顯示(ebab8 22:39 換版補登卡)
k 'bad = SP.amsg && SP.amsg.bad ? `<div class="aerr" role="alert">${esc(SP.amsg.text)}</div>` : '\'''\'';' 'bad = '\'''\'';'
# RD9 預覽以外也畫(ebab8 22:39 換版補登卡)
k '    if (!inPreview() || !d || d.policy !== '\''loaded'\''' '    if (!d || d.policy !== '\''loaded'\'''
# BG1 徽章不算補登卡(ebab8 22:48 補登卡算進徽章)
k '+ (rd ? 1 : 0), rest = all - n - (rd ? 1 : 0);' ', rest = all - n - (rd ? 1 : 0);'
# BG2 有卡還說沒有等你決定的(ebab8 22:48 補登卡算進徽章)
k 'rest || rd ? '\'''\'' : '\''<div class="empty">現在沒有等你決定的</div>'\''' 'rest ? '\'''\'' : '\''<div class="empty">現在沒有等你決定的</div>'\'''
# BG3 卡被算成下方的(ebab8 22:48 補登卡算進徽章)
k ', rest = all - n - (rd ? 1 : 0);' ', rest = all - n;'
# HRF1 夾具 r1 的 win-a(缺系統 ssh)說成缺鑰匙(6770f host_reach r1 夾具同步)
k 'h.code === '\''no_key'\'' && h.missing === '\''ssh'\'' ? R.no_ssh' 'h.code === '\''no_key'\'' && h.missing === '\''key'\'' ? R.no_ssh'
# SFC1 站碼形狀放寬(任何字都送)(3e53b 22:58 站碼 s-xxxxxx)
k '  const SF_CODE = /^s-[a-z0-9]{6}$/;' '  const SF_CODE = /^.+$/;'
# SFC2 站碼舊形狀(s+4 碼)(3e53b 22:58 站碼 s-xxxxxx)
k '  const SF_CODE = /^s-[a-z0-9]{6}$/;' '  const SF_CODE = /^s-?[a-z0-9]{4,6}$/;'
# SFC3 送出時不核形狀(3e53b 22:58 站碼 s-xxxxxx)
k 'sc = G && typeof G.site_code === '\''string'\'' && SF_CODE.test(G.site_code) ? G.site_code : '\'''\'', R' 'sc = G && typeof G.site_code === '\''string'\'' ? G.site_code : '\'''\'', R'
# GP01 標籤不看 pick_list(ebab8 23:01 GITHUB 分頁)
k '${FUNC_TABS.filter((k) => k !== '\''gp'\'' || hasAct('\''pick_list'\'') === true).map(' '${FUNC_TABS.filter((k) => k !== '\''gp'\'' || true).map('
# GP02 不送語系(ebab8 23:01 GITHUB 分頁)
k 'act('\''pick_list'\'', { lang: typeof askLang === '\''function'\'' ? askLang() : '\''zh-TW'\'' })' 'act('\''pick_list'\'', {})'
# GP03 出貨清單說成讀不到(ebab8 23:01 GITHUB 分頁)
k ''\''隨這版 AIB 出貨的清單'\'' + (' ''\''精選清單讀不到,顯示出貨版'\'' + ('
# GP04 revoked 不濾(ebab8 23:01 GITHUB 分頁)
k '&& typeof c.kind === '\''string'\'' && !(c.pick && c.pick.revoked));' '&& typeof c.kind === '\''string'\'');'
# GP05 網址不核(ebab8 23:01 GITHUB 分頁)
k 'const gpUrl = (u) => (typeof u === '\''string'\'' && /^https:\/\/(github\.com|gitlab\.com)\/[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+\/?$/.test(u) ? u : '\'''\'');' 'const gpUrl = (u) => (typeof u === '\''string'\'' ? u : '\'''\'');'
# GP06 標題不跳脫(ebab8 23:01 GITHUB 分頁)
k '<div class="gpcard"><div class="gph"><b>${esc(title)}</b>' '<div class="gpcard"><div class="gph"><b>${title}</b>'
# GP07 缺費用猜免費(ebab8 23:01 GITHUB 分頁)
k 'chip(GP_FEE[f.kind] || '\''費用未知'\'', f.kind === '\''free'\'' ? '\''ok'\'' : '\'''\'')' 'chip(GP_FEE[f.kind] || '\''免費'\'', f.kind === '\''free'\'' ? '\''ok'\'' : '\'''\'')'
# GP08 星數不帶日期(ebab8 23:01 GITHUB 分頁)
k 'chip(`GitHub ★${c.gh.stars}(${c.gh.as_of})`)' 'chip(`GitHub ★${c.gh.stars}`)'
# GP09 過期不警告(ebab8 23:01 GITHUB 分頁)
k 'c.stale === true ? chip('\''超過半年沒更新'\'', '\''warn'\'') : '\'''\'',' ''\'''\'','
# GP10 我的收藏不標未審(ebab8 23:01 GITHUB 分頁)
k 'c.pick && c.pick.from === '\''mine'\'' ? chip('\''未審'\'', '\''warn'\'') : '\'''\'',' ''\'''\'','
# GP11 Skill 不標讀進 AI(ebab8 23:01 GITHUB 分頁)
k 'c.reads_into_ai === true ? chip('\''內容會被 AI 讀進去'\'', '\''warn'\'') : '\'''\'',' ''\'''\'','
# GP12 評分不寫只存這台(ebab8 23:01 GITHUB 分頁)
k '<small class="gponly">只存在這台,不是別人的評分</small>' '<small class="gponly"></small>'
# GP13 短評不擋隱形字(ebab8 23:01 GITHUB 分頁)
k '    if (gpBadTxt(n)) { S.gp.msg = GP_ERR.bad_chars; return false; }' '    if (false) { S.gp.msg = GP_ERR.bad_chars; return false; }'
# GP14 短評不擋長度(ebab8 23:01 GITHUB 分頁)
k '    if ([...n].length > 280) { S.gp.msg = GP_ERR.text_too_long; return false; }' '    if (false) { S.gp.msg = GP_ERR.text_too_long; return false; }'
# GP15 清掉不送 null(ebab8 23:01 GITHUB 分頁)
k 'gpSave('\''item_rate'\'', { kind: c.kind, id: c.id, stars, note: stars === null || !n ? null : n });' 'gpSave('\''item_rate'\'', { kind: c.kind, id: c.id, stars: stars || 1, note: stars === null || !n ? null : n });'
# GP16 分類上限不擋(ebab8 23:01 GITHUB 分頁)
k '    if (t.length > 50) { S.gp.msg = GP_ERR.too_many_tags; return false; }' '    if (false) { S.gp.msg = GP_ERR.too_many_tags; return false; }'
# GP17 存完一律整份重讀(ebab8 23:01 GITHUB 分頁;c2f0b picks5 回 item 不是整張卡)
k '    try { const r = await act(kind, body); if (!gpApply(r, body)) {' '    try { const r = await act(kind, body); if (true) {'
# GP18 錯誤碼原樣顯示(ebab8 23:01 GITHUB 分頁)
k '(typeof c === '\''string'\'' && /^[a-z_]{1,40}$/.test(c) ? '\''沒存成功('\'' + c + '\'')'\'' : '\''沒存成功'\'')' '(typeof c === '\''string'\'' ? '\''沒存成功('\'' + c + '\'')'\'' : '\''沒存成功'\'')'
# GP19 評分鈕不看 act(ebab8 23:01 GITHUB 分頁)
k '${hasAct('\''item_rate'\'') === true ? `<button type="button" class="k" data-gprate' '${true ? `<button type="button" class="k" data-gprate'
# GP20 點擊沒接(ebab8 23:01 GITHUB 分頁)
k '    if (x.closest('\''.gpwrap,.gpin'\'') && typeof gpClick === '\''function'\'' && gpClick(x)) return;' '    if (false && x.closest('\''.gpwrap,.gpin'\'') && typeof gpClick === '\''function'\'' && gpClick(x)) return;'
# GP21 打字不記(ebab8 23:01 GITHUB 分頁)
k 'S.gp.f[e.target.dataset.gpf] = e.target.value; const n' 'const n'
# GP22 分類名不照語系(ebab8 23:01 GITHUB 分頁)
k 'const l = typeof askLang === '\''function'\'' ? askLang() : '\''zh-TW'\''; return n && typeof n === '\''object'\'' ? String(n[l] || n['\''zh-TW'\''] || k) : String(k);' 'return n && typeof n === '\''object'\'' ? String(n['\''zh-TW'\''] || k) : String(k);'
# GP23 沒裝舊版不提(ebab8 23:01 GITHUB 分頁)
k 'c.installed.commit !== c.commit ? chip('\''這台裝的是舊版'\'', '\''warn'\'') : '\'''\'',' 'false ? chip('\''這台裝的是舊版'\'', '\''warn'\'') : '\'''\'','
# GP24 篩選我的分類失效(ebab8 23:01 GITHUB 分頁)
k 'Array.isArray(c.my_tags) && c.my_tags.includes(ft.slice(2)));' 'true);'
# 彙總:不咬的把數(上面每把已印 KNIFE-MISS 與錨點)
if [ -n "$KNIFE_MISS" ]; then echo "knives-cleanlog9-fc7f9: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-cleanlog9-fc7f9: 全咬"
