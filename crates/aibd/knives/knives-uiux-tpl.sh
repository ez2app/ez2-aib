#!/usr/bin/env bash
# aib-knives: os=any
# 派工單裡「我的範本」(uiux 4A，只改頁面):錨 r40/r40-tpl.js、r40-dispatch.js、r40-data.js、r40-i18n.js
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;括號裡是要紅的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# UT1 開席時沒有帶是哪個範本(uiux_tpl_opens_with_uid_and_rev_only)
k r40/r40-dispatch.js "{ add.tpl_uid = v.tpl.uid; add.rev = v.tpl.rev; }" "{ }"
# UT2 開席時連項目一起送(uiux_tpl_opens_with_uid_and_rev_only)
k r40/r40-dispatch.js "add.rev = v.tpl.rev; }" "add.rev = v.tpl.rev; add.items = v.tpl.on; }"
# UT3 範本不在了，照原本那一種開下去(uiux_tpl_gone_opens_nothing)
k r40/r40-dispatch.js "else v.bad = 'tpl'; }" "else v.tpl = null; }"
# UT4 這一版給不了的範本也能選(uiux_tpl_not_enforceable_is_grey)
k r40/r40-tpl.js "const usable = (t) => !!t && !bad && !t.no.length;" "const usable = (t) => !!t && !bad;"
# UT5 給不了的項目只聽 aibd，自己不算(uiux_tpl_what_cannot_be_given_is_said)
k r40/r40-tpl.js "[...new Set([...t.not_enforceable.map(String), ...(br && good ? [] : mine)])] : mine };" "t.not_enforceable.map(String) : [] };"
# UT6 還關不掉的項目按得動(uiux_tpl_only_what_works_can_be_switched)
k r40/r40-tpl.js "const canOff = (k, base, O) => base === 'work' && GIVES.work.includes(k) &&" "const canOff = (k, base, O) => k !== 'chat' && GIVES[base].includes(k) ||"
# UT7 灰的開關按了照樣變(uiux_tpl_editor_only_real_switches)
k r40/r40-tpl.js "if (!ED || lock(d.tpi, ED.base, OF)) return;" "if (!ED) return;"
# UT8 沒有寫要按指紋(uiux_tpl_says_when_a_finger_is_needed)
k r40/r40-tpl.js "const asks = (t) => t.base === 'dgrs' ||" "const asks = (t) => t.base !== 'dgrs' && t.base === 'x' &&"
# UT9 別人剛改過，還是把舊的蓋上去(uiux_tpl_edit_never_overwrites)
k r40/r40-tpl.js "{ tpl_uid: e.uid, rev: e.rev } : {}" "{ tpl_uid: e.uid, rev: (of(e.uid) || e).rev + 4 } : {}"
# UT10 刪除按一下就刪(uiux_tpl_delete_and_undo)
k r40/r40-tpl.js "if (d.tpa === 'ask') { ED.sure = true; return draw('del'); }" "if (d.tpa === 'ask') return drop();"
# UT11 按了取消指紋，填的不見(uiux_tpl_cancel_keeps_what_you_filled)
k r40/r40-tpl.js "{ ED = null; return undefined; } again(); return draw('save'); }" "{ ED = null; return undefined; } ED = null; again(); return undefined; }"
# UT12 編輯窗蓋住指紋窗(uiux_tpl_cancel_keeps_what_you_filled)
k r40/r40-tpl.js "busy = true; const p = pop(); if (p) p.innerHTML = '';" "busy = true;"
# UT13 收起派工單以後，存完又跳出來(uiux_tpl_closed_form_stays_closed)
k r40/r40-tpl.js "if (P && !gone) P.draw(k);" "if (P) P.draw(k);"
# UT14 選過又沒開的範本，下次還在(uiux_tpl_not_carried_over)
k r40/r40-dispatch.js "X.say = null; X.md = {}; X.tp = {};" "X.say = null; X.md = {};"
# UT15 剛被改過，只寫代碼(uiux_tpl_changed_meanwhile_is_asked_again)
k r40/r40-dispatch.js "say = TPL().why(c) || say;" "say = c;"
# UT16 讀不到當成沒有(uiux_tpl_who_can_use_it_and_unread)
k r40/r40-tpl.js "} else bad = c === 'page_only' ? 'pair' : 'no';" "} else L = [];"
# UT17 存好了，這次沒有用它(uiux_tpl_saved_and_used)
k r40/r40-tpl.js "if (!e.uid && uid && D0 && D0.useTpl) D0.useTpl(uid);" ""
# UT18 要指紋的範本，被拒了就不問(uiux_tpl_opens_with_uid_and_rev_only)
k r40/r40-data.js "jb && (jb.add.repo || jb.add.tpl_uid) && window.r40owner" "jb && jb.add.repo && window.r40owner"
# UT20 代碼只看最外層，剛改過、名字不行都認不出來(uiux_tpl_reads_the_nested_code)
k r40/r40-tpl.js "(x && typeof x === 'object' && x.code) || " ""
# UT21 刪除用清單上最新的版本，刪掉你沒看過的(uiux_tpl_reads_the_nested_code)
k r40/r40-tpl.js "{ tpl_uid: t.uid, rev: e.rev }" "{ tpl_uid: t.uid, rev: t.rev }"
# UT22 換版後只說讀不到，不說要重新配對(uiux_tpl_carried_pair_says_pair_again)
k r40/r40-tpl.js "c === 'page_only' ? 'pair' : 'no'" "'no'"
# UT23 攔到別頁的分頁鈕(uiux_tpl_leaves_other_buttons_alone)
k r40/r40-tpl.js "'[data-tpa],[data-tpi],[data-tpb]'" "'[data-tpa],[data-tpi],[data-tpb],[data-dt]'"
# UT24 上鎖了還按得動(uiux_tpl_leaves_other_buttons_alone)
k r40/r40-tpl.js "if (t.disabled || busy || locked()) return;" "if (t.disabled || busy) return;"
# UT25 按了派工，存完又把派工單畫回來(uiux_tpl_sending_ends_the_editing)
k r40/r40-dispatch.js "if (!p.go || !D.act) return; if (TPL()) TPL().forget();" "if (!p.go || !D.act) return;"
# UT26 倉庫沒用上，不說(uiux_tpl_says_what_it_changes)
k r40/r40-dispatch.js "NV.some((v) => v.tpl && X.repo[v.u]) ?" "false ?"
# UT27 換一種再換回來，關掉的大腦自己打開(uiux_tpl_edit_never_overwrites)
k r40/r40-tpl.js "!(d.tpb === 'work' && ED.off.includes(k) && canOff(k, 'work', OF))" "true"
# UT30 不問 aibd，這台關不掉的也說不出來(uiux_tpl_asks_aibd_what_can_be_off)
k r40/r40-tpl.js "const O = {};" "return null; const O = {};"
# UT31 只關寫程式，指令還在(uiux_tpl_code_goes_with_commands)
k r40/r40-tpl.js "for (const w of (O && O[k] && O[k].with) || []) S0.delete(w);" ""
# UT32 這一家關不掉的也讓你選(uiux_tpl_brand_that_cannot_is_grey)
k r40/r40-tpl.js "? 'no' : 'unk'; };" "? '' : 'unk'; };"
# UT33 編輯窗不看這台關得掉哪些(uiux_tpl_editor_follows_this_computer)
k r40/r40-tpl.js "OF = offs(r);" "OF = null;"
# UT34 完全權限也畫成關得掉(uiux_tpl_only_what_works_can_be_switched)
k r40/r40-tpl.js "canOff = (k, base, O) => base === 'work' &&" "canOff = (k, base, O) =>"
# UT28 多打開的項目說不出來(uiux_tpl_editor_says_what_it_did)
k r40/r40-tpl.js "ED.up = ED.on.filter((k) => !t.on.includes(k));" "ED.up = [];"
# UT29 指紋窗的標題不換語言(uiux_tpl_four_languages)
k r40/r40-tpl.js "act(type, body, tx(what))" "act(type, body, what)"
# UT35 清單換了新的一版，選好的自己跟著變(uiux_tpl_never_grows_by_itself)
k r40/r40-dispatch.js "if (!v.bad && t.rev !== X.tr[a.u]) v.bad = 'tplc'; }" "}"
# UT36 沒開成回來，記成新的那一版(uiux_tpl_changed_meanwhile_is_asked_again)
k r40/r40-dispatch.js "X.tr[j.u] = j.add.rev; }" "X.tr[j.u] = (TPL().of(j.tp) || {}).rev + 1; }"
# UT37 自己在這一頁改的，也要再點一次(uiux_tpl_never_grows_by_itself)
k r40/r40-tpl.js "if (e.uid && D0 && D0.tplSaved)" "if (!e.uid && D0 && D0.tplSaved)"
# UT38 aibd 沒說這一家能用，也讓你選(uiux_tpl_only_when_aibd_says_ok)
k r40/r40-tpl.js "x && x.ok === false ? 'no' : 'unk'; };" "x && x.ok === false ? 'no' : ''; };"
# UT39 更新第二大腦不看 aibd(uiux_tpl_only_when_aibd_says_ok)
k r40/r40-tpl.js "&& (O ? !!(" "&& (O && k !== 'brain' ? !!("
# UT40 再點一次，連別位的權限也換掉(uiux_tpl_press_again_is_only_for_them)
k r40/r40-dispatch.js "of old.length ? old : NV)" "of NV)"
# UT41 不能用的，還叫你再點一次(uiux_tpl_press_again_is_only_for_them)
k r40/r40-dispatch.js "if (!v.bad && t.rev !== X.tr[a.u])" "if (t.rev !== X.tr[a.u])"
# UT42 改設定再開，沒改過也說改過(uiux_tpl_press_again_is_only_for_them)
k r40/r40-dispatch.js "X.tp[a.u] = x.j.tp; X.tr[a.u] = x.j.add.rev; }" "X.tp[a.u] = x.j.tp; }"
# UT43 記成清單最新的那一版，不是你看到的(uiux_tpl_records_the_version_you_saw)
k r40/r40-dispatch.js "X.tr[u] = rev ? Number(rev) : (TPL().of(id) || {}).rev;" "X.tr[u] = (TPL().of(id) || {}).rev;"
# UT19 英文少一句(uiux_tpl_four_languages)
k r40/r40-i18n.js "    '我的範本': ['My presets'," "    '我的範例': ['My presets',"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-uiux-tpl: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-uiux-tpl: 全咬"
