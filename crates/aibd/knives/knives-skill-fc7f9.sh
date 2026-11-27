#!/usr/bin/env bash
# Skill 管理頁(fc7f9 11-27;Andy 22:0x「SKILL 要多一個 新增,每一個 skill 要能 編輯/啟用/關閉/刪除」;DESIGN-skill-manage-ebab8-1127 r1 + 3e53b PRE-READ):
# 讀 skill_list、每顆鈕各看各的 act、名字 / 說明純文字、存前算 sha256 前 8 跟驗證卡對照、送出那份 = 框裡鎖住那份、改寫帶版本碼、刪除頁面內再按一次。
# k / kc broken turn the_page_is_checked_without_a_browser (ws-static) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
kc() { python3 -I scripts/knife.py apps/web/dist/ws.css "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }

# SK1 說明當 HTML 畫(K6)
k '<i class="aw">${esc(x.description || '\'''\'')}</i>' '<i class="aw">${x.description || '\'''\''}</i>'
# SK2 名字當 HTML 畫
k '<span class="hn">${esc(n)}<i class="aw">' '<span class="hn">${n}<i class="aw">'
# SK3 舊 aibd 也去呼叫 skill_list
k 'if (hasAct('\''skill_list'\'') !== true) return tabs +' 'if (false) return tabs +'
# SK4 沒有 skill_delete 也出刪除鈕
k 'if (!local && hasAct('\''skill_delete'\'') === true) b.push(' 'if (!local) b.push('
# SK5 沒有 skill_toggle 也出啟用鈕
k 'if (!local && hasAct('\''skill_toggle'\'') === true) b.push(' 'if (!local) b.push('
# SK6 本機副本也出編輯鈕
k 'if (!local && hasAct('\''skill_read'\'') === true && hasAct('\''skill_save'\'') === true) b.push(' 'if (hasAct('\''skill_read'\'') === true && hasAct('\''skill_save'\'') === true) b.push('
# SK7 刪除一按就送(沒有頁面內再確認)
k 'b.push(K.del === n ?' 'b.push(true ?'
# SK8 保留名放行
k 'if (SK_RESERVED.test(o.name)) return' 'if (false) return'
# SK9 名字結尾 - 放行
k 'const SK_NAME_RE = /^[a-z0-9](?:[a-z0-9-]{0,62}[a-z0-9])?$/;' 'const SK_NAME_RE = /^[a-z0-9][a-z0-9-]{0,63}$/;'
# SK10 開頭不是 name: 名字也能存
k 'if (!o.text.replace(/\r\n/g, '\''\n'\'').startsWith('\''---\nname: '\'' + o.name + '\''\n'\'')) return' 'if (false) return'
# SK11 改寫不帶版本碼(盲蓋,K2 頁面側)
k 'if (E.mode === '\''edit'\'') body.base_sha = E.base;' 'if (false) body.base_sha = E.base;'
# SK12 沒版本碼也開改寫框
k '|| !/^[0-9a-f]{64}$/.test(String(r.sha256 || '\'''\''))) return skSay(' ') return skSay('
# SK13 等驗證時框沒鎖(看到的 ≠ 送出的)
k 'for (const i of d.querySelectorAll('\''[data-skf]'\'')) i.readOnly = true;' 'for (const i of d.querySelectorAll('\''[data-skf]'\'')) i.readOnly = false;'
# SK14 卡上的 8 碼不是送出那份
k 'S.skPend = { op: E.mode, name: o.name, sha8: h };' 'S.skPend = { op: E.mode, name: o.name, sha8: '\'''\'' };'
# SK15 頁面不顯示 8 碼
k ''\''內文 sha256 前 8:'\'' + h + '\''(驗證卡上要是同一個)'\''' ''\'''\'''
# SK16 不在清單的名字也送
k 'if (!SK_NAME_RE.test(body.name) || !skFind(body.name) || (S.sk && S.sk.busy)) return;' 'if (!SK_NAME_RE.test(body.name) || (S.sk && S.sk.busy)) return;'
# SK17 一次一件沒擋
k 'if (!SK_NAME_RE.test(body.name) || !skFind(body.name) || (S.sk && S.sk.busy)) return;' 'if (!SK_NAME_RE.test(body.name) || !skFind(body.name)) return;'
# SK18 存了沒重讀清單
k '    finally { S.sk.busy = false; S.skPend = null; skLoad(); }' '    finally { S.sk.busy = false; S.skPend = null; }'
# SK19 改寫標題當 HTML
k 'd.querySelector('\''[data-skt]'\'').textContent = isNew ?' 'd.querySelector('\''[data-skt]'\'').innerHTML = isNew ?'
# SK20 沒寫改動不會自動推上共用倉
k '<span class="sknote">改動不會自動推上共用倉</span>' '<span class="sknote"></span>'
# SK21 409 沒有說白話
k '(e && e.status === 409 ? '\''別人剛改過這份技能' '(e && e.status === 0 ? '\''別人剛改過這份技能'
# SK22 驗證卡沒寫所有 AI 都會照做
k '['\''內文 sha256 前 8'\'', String(P.sha8 || '\'''\''), true], ['\'''\'', '\''所有 AI 都會照這份指令做'\'']]]' '['\''內文 sha256 前 8'\'', String(P.sha8 || '\'''\''), true]]]'
# SK23 編輯框不是等寬字
kc '.skform textarea{font-family:ui-monospace,Menlo,Consolas,monospace;' '.skform textarea{'
# SK24 說明沒包引號(f163c L1:冒號 / [ / * / # 開頭會弄壞 frontmatter)
k ''\''\ndescription: '\'' + JSON.stringify(desc) + '\''\n---\n\n'\''' ''\''\ndescription: '\'' + desc + '\''\n---\n\n'\'''
# SK25 說明空白也能存(f163c N1)
k '    if (o.desc !== undefined && !o.desc) return' '    if (false) return'
