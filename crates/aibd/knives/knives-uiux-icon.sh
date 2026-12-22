#!/usr/bin/env bash
# aib-knives: os=unix
# 桌面圖示:錨 aibd/src/macapp.rs(Mac 的 AIB.app)、aib-start/src/icon_res.rs(Windows 的 aib-start.exe)
# 每一把改壞一處，要讓括號裡那一條測試變紅;收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
m() { python3 -I scripts/knife.py crates/aibd/src/macapp.rs "$1" "$2" \
  --expect-fail macapp::tests::install_writes_ours_rewrites_ours_and_leaves_anything_else \
  -- cargo test -p aibd --locked --lib macapp::tests::install_writes_ours_rewrites_ours_and_leaves_anything_else || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS macapp.rs: $1" >&2; }; }
s() { python3 -I scripts/knife.py crates/aib-start/src/icon_res.rs "$1" "$2" --expect-fail "icon_res::tests::$3" \
  -- cargo test -p aib-start --locked --lib "icon_res::tests::$3" || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS icon_res.rs: $1" >&2; }; }
# IC1 Info.plist 沒寫圖示叫什麼，Finder 照舊畫白紙(icon_not_named)
m '<string>{ICON}</string>' '<string>icon</string>'
# IC2 圖示檔被別人換成捷徑時，寫進別人的檔(icon_link_kept)
m '    std::fs::rename(&tmp, &icon).map_err(|e| {' '    std::fs::copy(&tmp, &icon).map(|_| ()).map_err(|e| { // knife'
# IC3 Resources 是通到別處的捷徑也照寫(icon_written_through_a_folder_link)
m '    let inner = [contents.join("MacOS"), contents.join("Resources"), contents];' '    let inner = [contents.join("MacOS"), contents.join("Resourcesx"), contents]; // knife'
# IC4 移除時圖示留下來，AIB.app 刪不掉(ours_kept)
m '    let _ = std::fs::remove_file(resources.join(ICON));' '    let _ = std::fs::remove_file(resources.join("x")); // knife'
# IC5 每一張圖都叫 1 號，Windows 只拿得到一種大小(group_names_another)
s '        entry(RT_ICON, i + 1, 0x1010, picture, &mut out);' '        entry(RT_ICON, i.min(0) + 1, 0x1010, picture, &mut out); // knife' every_picture_of_the_icon_is_in_the_program_and_the_group_names_it
# IC6 目錄沒寫圖的號碼(group_names_another)
s '        group.extend((i + 1).to_le_bytes());' '        group.extend((i + 2).to_le_bytes()); // knife' every_picture_of_the_icon_is_in_the_program_and_the_group_names_it
# IC7 沒補到 4 的倍數，後面的圖全部讀歪(header_size)
s '    out.resize(out.len().next_multiple_of(4), 0);' '    out.resize(out.len().next_multiple_of(1), 0); // knife' every_picture_of_the_icon_is_in_the_program_and_the_group_names_it
# IC8 不是圖示檔也照放(reason: none)
s '|| count == 0 {' '|| count == u16::MAX {' a_file_that_is_not_a_whole_icon_is_refused
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-uiux-icon: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-uiux-icon: 全咬"
