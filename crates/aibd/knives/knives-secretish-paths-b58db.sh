#!/usr/bin/env bash
# aib-knives: os=unix
# SX1–SX8(b58db 12-17 r45;aeb5c VERIFY-r44 N3,afb95 REVIEW-r44c 附錄 4,9ad07 派):長路徑不當密碼。
# aibd chat_keep.rs secretish 與頁面 ws.js SECRETISH 同一條、同一組測資(PATH_SECRETS / PATHS_KEPT)。兩個方向都有刀:
#   放過頭(路徑裡的權杖、路徑開頭後的長串、中間含 / 的 base64 要擋)、又變嚴(每段都短的長路徑要存)。
# Rust 那幾把要變紅的是 chat_keep::tests::a_long_path_of_short_parts_is_kept_and_a_token_in_a_path_is_not;
# 頁面那幾把是 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static,r45_secretish_paths / _same_rule)。
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼。從倉根跑。
set -u
umask 022
KNIFE_MISS=
T=a_long_path_of_short_parts_is_kept_and_a_token_in_a_path_is_not
r() { python3 -I scripts/knife.py crates/aibd/src/chat_keep.rs "$1" "$2" --expect-fail "chat_keep::tests::$3" \
  -- cargo test -p aibd --locked --lib "chat_keep::tests::$3" || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS chat_keep.rs: $1" >&2; }; }
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# SX1 路徑裡切段後不再看長串(/tmp/<44 字 base64> 被存)
r ".any(|g| long.is_match(g))" ".any(|g| g.len() > 999)" "$T"
# SX2 又變嚴:路徑照整串算(每段都短的長路徑被擋)
r "            if path.is_match(w) {" "            if path.is_match(w) && w.is_empty() {" "$T"
# SX3 路徑開頭放寬到「含 /」就算(中間含 / 的 base64 被存)
r 'r#"^[' 'r#"[' "$T"
# SX4 前綴規則在路徑裡不擋(/a/sk-… 被存)
r 'r"(sk-[A-Za-z0-9_-]{16,}|gh' 'r"(sk-[A-Za-z0-9_-]{99,}|gh' "$T"
# SX5 頁面:路徑裡切段後不再看長串(r45_secretish_paths)
k ws.js ".some((g) => LONG.test(g))" ".some((g) => g.length > 999)"
# SX6 頁面又變嚴:路徑照整串算(r45_secretish_paths)
k ws.js "(PATH.test(w) ? w.split" "(PATH.test(w) && !w ? w.split"
# SX7 頁面路徑開頭放寬(r45_secretish_paths)
k ws.js "const PATH = /^[" "const PATH = /["
# SX8 頁面前綴規則在路徑裡不擋(r45_secretish_paths)
k ws.js "const PRE = /(sk-[A-Za-z0-9_-]{16,}|" "const PRE = /(sk-[A-Za-z0-9_-]{99,}|"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-secretish-paths-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-secretish-paths-b58db: 全咬"
