#!/usr/bin/env bash
# aib-knives: os=unix
# 閒置暫停動畫(39ac5 12-07,9ad07 急件 PERF-idle-cpu r1/r2):閒置 60 秒 / 失焦 / 分頁藏起來 ⇒ html.calm,
# 只停 CSS 動畫與 transition;回前景、拿回焦點、有輸入 ⇒ 立刻解除;不碰 fetch、通知、tick。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, calm_*) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# C1 少一條無限動畫的暫停規則
k apps/web/dist/ws.css html.calm\ .pvupd\{animation-play-state:paused!important\} html.calm\ .pvupdx\{animation-play-state:paused!important\}
# C2 進場動畫也停(aeb5c M1)
k apps/web/dist/ws.css html.calm\ .cdlg\ .mcn\{animation-play-state:running,paused!important\} html.calm\ .cdlg\ .mcn\{animation-play-state:paused,paused!important\}
# C3 失焦不停
k apps/web/dist/ws.js \ \ window.addEventListener\(\'blur\',\ calmNow\)\; \ \ window.addEventListener\(\'blurx\',\ calmNow\)\;
# C4 分頁藏起來不停
k apps/web/dist/ws.js if\ \(document.hidden\)\ calmNow\(\)\;\ else\ calmWake\(\)\; if\ \(document.hidden\)\ calmWake\(\)\;\ else\ calmWake\(\)\;
# C5 滑鼠移動不解除
k apps/web/dist/ws.js for\ \(const\ t\ of\ \[\'pointerdown\',\ \'pointermove\',\ \'keydown\',\ \'wheel\',\ \'touchstart\',\ \'focus\'\]\) for\ \(const\ t\ of\ \[\'pointerdown\',\ \'keydown\',\ \'wheel\',\ \'touchstart\',\ \'focus\'\]\)
# C6 暫停時順手 tick(不准碰請求)
k apps/web/dist/ws.js \ \ function\ calmNow\(\)\ \{\ clearTimeout\(calmT\)\;\ calmAt\ =\ 0\;\ calmSet\(true\)\;\ \} \ \ function\ calmNow\(\)\ \{\ clearTimeout\(calmT\)\;\ calmAt\ =\ 0\;\ calmSet\(true\)\;\ if\ \(typeof\ tick\ ===\ \'function\'\)\ tick\(\)\;\ \}
# C7 閒置門檻變 6 秒
k apps/web/dist/ws.js \ \ const\ CALM_MS\ =\ 60000\; \ \ const\ CALM_MS\ =\ 6000\;
# C8 有輸入不解除
k apps/web/dist/ws.js \ \ \ \ calmSet\(false\)\;\ const\ now\ =\ Date.now\(\)\; \ \ \ \ const\ now\ =\ Date.now\(\)\;
# C9 又用 * 停所有動畫(aeb5c M1)
k apps/web/dist/ws.css html.calm\ \*,html.calm\ \*::before,html.calm\ \*::after\{transition:none!important\} html.calm\ \*,html.calm\ \*::before,html.calm\ \*::after\{animation-play-state:paused!important\;transition:none!important\}
