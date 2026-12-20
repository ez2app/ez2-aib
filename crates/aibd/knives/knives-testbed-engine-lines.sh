#!/usr/bin/env bash
# aib-knives: os=unix
# 測試座錄好的撞上限 / 429 / 400 原文(aeb5c 12-16,apps/web/test/fixtures/testbed/engine-lines.tsv):
# 認字的函式鬆一處或緊一處,crates/aibd/tests/testbed_engine_lines.rs 要紅。從倉根跑。
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
e() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test testbed_engine_lines "$3"; }
# EL1 API 的 400「regain access on」不算用量滿(SHOP 12-15 那種)
e '        || low.contains("regain access on")' '        || low.contains("regain access on 1999")' every_recorded_engine_line_is_read_as_recorded
# EL2 429 當成用量滿
e $'    low.contains("hit your weekly limit")\n        || low.contains("hit your usage limit")' $'    low.contains("hit your weekly limit") || low.contains("too many requests")\n        || low.contains("hit your usage limit")' every_recorded_engine_line_is_read_as_recorded
# EL3 換帳號那支不認「usage limit」(codex 用量滿只亮燈不換)
e $'        || low.contains("usage limit")\n        || low.contains("limit reached")' '        || low.contains("limit reached")' a_used_up_account_is_always_also_a_rate_limit
