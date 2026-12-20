#!/usr/bin/env bash
# aib-knives: os=unix
# SX1–SX21(b58db 12-17 r45,12-18 定稿規則 SX9–21;aeb5c VERIFY-r44 N3,afb95 REVIEW-r44c 附錄 4,9ad07 派):長路徑不當密碼。
# aibd chat_keep.rs secretish 與頁面 ws.js SECRETISH 同一條、同一組測資(PATH_SECRETS / PATHS_KEPT)。兩個方向都有刀:
#   放過頭(路徑裡的權杖、路徑開頭後的長串、中間含 / 的 base64 要擋)、又變嚴(每段都短的長路徑要存)。
# Rust 那幾把要變紅的是 chat_keep::tests::a_long_path_of_short_parts_is_kept_and_a_token_in_a_path_is_not;
# 頁面那幾把是 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static,r45_secretish_paths / _same_rule)。
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼。從倉根跑。
set -u
umask 022
KNIFE_MISS=
r() { python3 -I scripts/knife.py crates/aibd/src/chat_keep.rs "$1" "$2" --expect-fail "chat_keep::tests::$3" \
  -- cargo test -p aibd --locked --lib "chat_keep::tests::$3" || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS chat_keep.rs: $1" >&2; }; }
q() { python3 -I scripts/knife.py crates/aibd/src/qa_pairs.rs "$1" "$2" --expect-fail "qa_pairs::tests::$3" \
  -- cargo test -p aibd --locked --lib "qa_pairs::tests::$3" || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS qa_pairs.rs: $1" >&2; }; }
f() { python3 -I scripts/knife.py "crates/aibd/src/$1.rs" "$2" "$3" --expect-fail "$1::tests::$4" \
  -- cargo test -p aibd --locked --lib "$1::tests::$4" || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1.rs: $2" >&2; }; }
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# SX1 路徑裡切段後不再看長串(/tmp/<44 字 base64> 被存)
r ".any(|g| long.is_match(g) || mixed(g))" ".any(|g| mixed(g))" a_long_path_of_short_parts_is_kept_and_a_token_in_a_path_is_not
# SX2 又變嚴:路徑照整串算(每段都短的長路徑被擋)
r "            if is_path(path, w) {" "            if is_path(path, w) && w.is_empty() {" a_long_path_of_short_parts_is_kept_and_a_token_in_a_path_is_not
# SX3 路徑開頭放寬到「含 /」就算(中間有 / 和 - 的 40 字以上長字被存;PATH_SECRETS 的 src-gen/… 那筆,定稿規則下 base64 那幾筆另有第 2 點擋著)
r 'r#"^[' 'r#"[' a_long_path_of_short_parts_is_kept_and_a_token_in_a_path_is_not
# SX4 前綴規則在路徑裡不擋(/a/sk-… 被存)
r 'r"(sk-[A-Za-z0-9_-]{16,}|gh' 'r"(sk-[A-Za-z0-9_-]{99,}|gh' a_long_path_of_short_parts_is_kept_and_a_token_in_a_path_is_not
# SX5 頁面:路徑裡切段後不再看長串(r45_secretish_paths)
k ws.js ".some((g) => LONG.test(g) || MIXED(g))" ".some((g) => MIXED(g))"
# SX6 頁面又變嚴:路徑照整串算(r45_secretish_paths)
k ws.js "(isPath(w) ? w.split" "(isPath(w) && !w ? w.split"
# SX7 頁面路徑開頭放寬(r45_secretish_paths)
k ws.js "const PATH = /^[" "const PATH = /["
# SX8 頁面前綴規則在路徑裡不擋(r45_secretish_paths)
k ws.js "const PRE = /(sk-[A-Za-z0-9_-]{16,}|" "const PRE = /(sk-[A-Za-z0-9_-]{99,}|"
# SX9 定稿第 2 點拿掉(/ 開頭的標準 base64 當路徑切段,每段都短就被存;9ad07 / afb95 q_5618bcf8e5b7c916)
r "            .any(|c| !(c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=')))" "            .any(|_| true)" a_long_path_of_short_parts_is_kept_and_a_token_in_a_path_is_not
# SX10 定稿第 3 點拿掉(路徑段不看混合段:切開的 base64url 被存)
r ".any(|g| long.is_match(g) || mixed(g))" ".any(|g| long.is_match(g) || (mixed(g) && false))" a_long_path_of_short_parts_is_kept_and_a_token_in_a_path_is_not
# SX11 頁面第 2 點拿掉(r45_secretish_paths)
k ws.js "const isPath = (w) => PATH.test(w) && !B64.test(w.replace(OPEN, '').replace(CLOSE, ''));" "const isPath = (w) => PATH.test(w);"
# SX12 頁面第 3 點拿掉(r45_secretish_paths)
k ws.js ".some((g) => LONG.test(g) || MIXED(g))" ".some((g) => LONG.test(g))"
# SX13 送出紀錄這一處不擋(/ 開頭的 base64 進紀錄)
r "    if t.is_empty() || t.len() > TEXT_MAX || secretish(t) {" "    if t.is_empty() || t.len() > TEXT_MAX {" a_key_that_starts_with_a_slash_is_refused_at_every_door
# SX14 收藏的字這一處不擋
r "    if secretish(text) {" "    if false {" a_key_that_starts_with_a_slash_is_refused_at_every_door
# SX15 分類這一處不擋
r "    if secretish(&t) {" "    if false {" a_key_that_starts_with_a_slash_is_refused_at_every_door
# SX16 問答的問這一處不擋
q "            let secret = crate::chat_keep::secretish(words);" "            let secret = false;" a_key_that_starts_with_a_slash_is_not_kept_either_side
# SX17 問答的答這一處不擋
q "            if crate::chat_keep::secretish(text) {" "            if false {" a_key_that_starts_with_a_slash_is_not_kept_either_side
# SX18 Rust 與頁面不再逐筆一致(混合段門檻改 20:頁面還是 16)
r "    g.chars().count() >= 16" "    g.chars().count() >= 20" secretish_corpus_is_the_same_on_both_sides
# SX19 作品卡的開頭幾行這一處不擋(artifact head_of)
f artifact "    if lines.iter().any(|l| crate::chat_keep::secretish(l)) {" "    if false {" a_key_that_starts_with_a_slash_is_withheld_in_card_and_view
# SX20 看作品全文這一處不擋(artifact file_view)
f artifact "        if crate::chat_keep::secretish(&text) {" "        if false {" a_key_that_starts_with_a_slash_is_withheld_in_card_and_view
# SX21 設計圖存檔的名字 / 備註這一處不擋(design_put words)
f design_put "    if crate::chat_keep::secretish(&t) {" "    if false {" a_note_that_is_a_key_starting_with_a_slash_is_refused
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-secretish-paths-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-secretish-paths-b58db: 全咬"
