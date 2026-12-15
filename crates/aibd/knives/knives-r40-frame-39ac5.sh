#!/usr/bin/env bash
# aib-knives: os=unix
# r40b 子框頁「只能被自己框」(39ac5 12-15;DESIGN-r40b-frame-csp-39ac5-1215 r0,afb95 REVIEW-r40b-frame-csp M1 / M2)。
# 兩個方向都要咬：放過頭(使用者檔、任一個 serve 分支、看前綴)與又變嚴(CSP、XFO 各一把)。
# 每把改壞 static_files.rs 一處，要讓後面那條 frame_tests 的測試變紅。收據要逐行找 KNIFE-MISS(set -u、沒有 -e)。
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
fr() { python3 -I scripts/knife.py crates/aibd/src/static_files.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "static_files::frame_tests::$3" || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $4" >&2; }; }
frl() { python3 -I scripts/knife.py crates/aibd/src/static_files.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --features web-live --lib "static_files::frame_tests::$3" || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $4" >&2; }; }
# FR1 放過頭:使用者資料夾的同名檔也拿到 'self'(M2 a,CSP)
fr '                HeaderValue::from_static(PAGE_CSP),' \
   '                HeaderValue::from_static(html_policy(rel).0), // knife' \
   user_r40_chat_is_not_framed FR1
# FR2 放過頭:使用者資料夾的同名檔也拿到 SAMEORIGIN(M2 a,XFO)
fr '            .header(header::X_FRAME_OPTIONS, "DENY");' \
   '            .header(header::X_FRAME_OPTIONS, html_policy(rel).1); // knife' \
   user_r40_chat_is_not_framed FR2
# FR3 內建分支沒改(M2 b)
fr '        let (csp, xfo) = html_policy(a.path);' \
   '        let (csp, xfo) = { let _ = html_policy(a.path); (PAGE_CSP, "DENY") }; // knife' \
   builtin_inner_pages_are_framed_by_self_only FR3
# FR4 web-live 分支沒改(M2 b;要 --features web-live)
frl '        let (csp, policy_xfo) = html_policy(a.path);' \
    '        let (csp, policy_xfo) = (PAGE_CSP, "DENY"); // knife' \
    live_inner_pages_are_framed_by_self_only FR4
# FR5 放過頭:看前綴，整個 r40/ 都能被框(shell.html 也是)
fr '    if FRAMED_PAGES.contains(&rel) {' \
   '    if rel.starts_with("r40/") { // knife' \
   builtin_other_pages_are_never_framed FR5
# FR6 又變嚴:framed_ok 永遠不成立(M2 c)
fr '    if FRAMED_PAGES.contains(&rel) {' \
   '    if false && FRAMED_PAGES.contains(&rel) { // knife' \
   builtin_inner_pages_are_framed_by_self_only FR6
# FR7 又變嚴:FRAME_CSP 拿掉 'self'(M2 c,CSP)
fr "form-action 'self'; frame-ancestors 'self'\";" \
   "form-action 'self'; frame-ancestors 'none'\"; // knife" \
   builtin_inner_pages_are_framed_by_self_only FR7
# FR8 又變嚴:XFO 寫成 DENY(M2 c,XFO)
fr '        (FRAME_CSP, "SAMEORIGIN")' \
   '        (FRAME_CSP, "DENY") // knife' \
   builtin_inner_pages_are_framed_by_self_only FR8
# FR0 對照刀(R18):只在一行註解後面加字,frame_tests 要照樣綠
cargo run -q --locked -p aib-xtask -- knife-control --name FR0 \
  --mark crates/aibd/src/static_files.rs '/// The built-in pages [`FRAME_CSP`] is for (table paths, no leading `/`).' \
  --run 'test static_files::frame_tests::=4' \
  -- cargo test -p aibd --locked --lib static_files::frame_tests || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS FR0 對照刀不綠" >&2; }

if [ -n "$KNIFE_MISS" ]; then echo "knives-r40-frame-39ac5: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-r40-frame-39ac5: 全咬"
