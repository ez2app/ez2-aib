#!/usr/bin/env bash
# aib-knives: os=windows
# aib-knives: job=rust-windows
# OCW1–OCW3: on Windows the page is told this machine's own owner-check class, with that class's own words.
# Each, broken, turns the test red. Run from the repo root.
set -eu
umask 022
# OCW1 the words of two classes are changed over (red on words_of_another_class; with nobody at the desk, as over ssh)
python3 -I scripts/knife.py crates/aibd/src/owner_probe_win.rs \
  $'            WinClass::NotAtDesk => {\n                "aibd 不在你登入的桌面上執行(遠端連線或服務帳號),這裡不能請你做本人驗證。請在這台電腦前登入後再試。"\n            }\n            WinClass::HelloHardware => "這台用 Windows Hello 確認是你本人。",' \
  $'            WinClass::HelloHardware => {\n                "aibd 不在你登入的桌面上執行(遠端連線或服務帳號),這裡不能請你做本人驗證。請在這台電腦前登入後再試。"\n            }\n            WinClass::NotAtDesk => "這台用 Windows Hello 確認是你本人。",' \
  --expect-fail a_paired_page_reads_the_owner_check_class_and_nothing_else_does \
  -- cargo test -p aibd --locked --test owner_check_get
# OCW2 the page is given another class's words (red on not_this_classes_words)
python3 -I scripts/knife.py crates/aibd/src/owner_probe_win.rs \
  '        "words": class.map(WinClass::words),' \
  '        "words": class.map(|_| WinClass::HelloHardware.words()), // knife' \
  --expect-fail a_paired_page_reads_the_owner_check_class_and_nothing_else_does \
  -- cargo test -p aibd --locked --test owner_check_get
# OCW3 the desk is read the wrong way round (red on desk_said_wrongly)
python3 -I scripts/knife.py crates/aibd/src/owner_probe_win.rs \
  '    if !d.at_desk() {' \
  '    if d.at_desk() { // knife' \
  --expect-fail a_paired_page_reads_the_owner_check_class_and_nothing_else_does \
  -- cargo test -p aibd --locked --test owner_check_get
