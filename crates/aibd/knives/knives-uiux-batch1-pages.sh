#!/usr/bin/env bash
# aib-knives: os=any
# 開席視窗「按了沒用也不說」的那幾處(uiux 第一批):錨 r40-data.js、r40-model.js、r40-stop.js
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面寫先紅的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/r40/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# UX1 帳號沒有列模型時選單變空的(uiux_model_list_never_empty)
k r40-model.js 'return d.concat(rows.length ? rows : ' 'return d.concat(true ? rows : '
# UX2 接不回對話的品牌也說會接回來(r45_p3_live_claude_only)
k r40-model.js "const keeps = (b) => b === 'claude';" 'const keeps = () => true;'
# UX3 開過的席位換模型又變成不送、不說(uiux_swap_only_when_changed)
k r40-model.js "    if (!a || !a.seat || a.seat === 'new') return null;" '    if (a) return null;'
# UX4 它正在做事、沒換成,勾選卻不見了(uiux_open_seat_model_change)
k r40-data.js "if (e && e.busy) S.as.add(a.u); notify(tr('{n} 的模型沒有換', { n })" "notify(tr('{n} 的模型沒有換', { n })"
# UX5 停著的席照舊送再啟動,選的模型不見了(uiux_restart_with_model_once)
k r40-stop.js 'const r = set ? await set() :' 'const r = false ? await set() :'
# UX6 沒輪到的那一次留給之後的「再啟動」(uiux_model_change_not_kept)
k r40-data.js 'window.r40stop.withModel) window.r40stop.withModel(FULL[a.seat]); // 沒輪到' 'false) window.r40stop.withModel(FULL[a.seat]); // 沒輪到'
# UX7 程式沒有開起來也寫開好了(uiux_session_error_not_open)
k r40-data.js '          if (se) {' '          if (false) {'
# UX8 在排隊也寫開好了(uiux_queue_not_open)
k r40-data.js '          else if (q) notify(' '          else if (false) notify('
# UX9 新專案沒有 uid,開的席位不記在它底下(uiux_new_project_uid)
k r40-data.js 'p.id = String(id); p.uid = String(id);' 'p.id = String(id);'
# UX10 開過的席位,第二大腦、角色、專案又看起來能改(uiux_locked_fields)
k r40-data.js "const LOCKS = ['brain', 'role', 'pj'];" 'const LOCKS = [];'
# UX11 按下去之前沒說會排隊(uiux_queue_said_before)
k r40-data.js 'return need > free ? tr(' 'return false ? tr('
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-uiux-batch1-pages: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-uiux-batch1-pages: 全咬"
