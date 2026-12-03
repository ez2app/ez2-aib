#!/usr/bin/env bash
# aib-knives: os=unix
# 6770f 頁面待辦 16 / 17 的 aibd 側(fc7f9 FINDING-seatopen-settings-changed、FINDING-seatopen-403):
# 帶倉開席在跳指紋前先比倉設定、拒絕帶變了哪些與倉的名字和資料夾;指紋限流的拒絕與 GET owner-check
# 帶 remaining 與下兩個時刻。Broken, each turns its test red and still builds under -D warnings.
# Run from the repo root.
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
# knife-anchors reads only $1..$9 of a function: the file, the text, the change, the test target, the test
kr() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$5" \
  -- cargo test -p aibd --locked $4 "$5" || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# AL1 下兩個時刻全寫成現在
kr crates/aibd/src/pairing.rs '        next.push(at - now);' '        next.push(Duration::ZERO); // knife' --lib the_plan_names_the_next_two_moments_a_window_may_open
# AL2 現在能連按幾次少算
kr crates/aibd/src/pairing.rs '    while left < RECONFIRM_LONG_MAX && passes(&sim, now) {' '    while left < 1 && passes(&sim, now) { // knife' --lib the_plan_names_the_next_two_moments_a_window_may_open
# AL3 配對閘不給計畫(拒絕與 owner-check 都沒有剩幾次)
kr crates/aibd/src/owner_ok.rs '        Some(self.touch_plan())' '        None // knife' --lib a_no_cools_the_window_and_an_hour_holds_six
# AL4 remaining 寫錯
kr crates/aibd/src/owner_ok.rs '    v["remaining"] = serde_json::json!(plan.0);' '    v["remaining"] = serde_json::json!(plan.1.len()); // knife' --lib a_no_cools_the_window_and_an_hour_holds_six
# AS1 跳指紋前的拒絕(repo_ready,第二批 3e53b FINDING-ask-before-precheck)不說變了哪些
kr crates/aibd/src/seats.rs '            let changed = settings_now(st, &repo).await.unwrap_or_default();' '            let changed: Vec<String> = Vec::new(); // knife' '--test seats_page_open_repo' a_repo_reaches_a_seat_only_through_the_owners_fingerprint
# AS2 拒絕不帶變了哪些
kr crates/aibd/src/seats.rs '        "changed": changed,' '        "changed": changed.iter().take(0).collect::<Vec<_>>(), // knife' '--test seats_page_open_repo' a_repo_reaches_a_seat_only_through_the_owners_fingerprint
# AS4 共用 .git/config 改了不列
kr crates/aibd/src/seat_worktree.rs '    if registered.git_config != now.git_config {' '    if false && registered.git_config != now.git_config { // knife' --lib what_changed_names_each_file_and_the_shared_config
# AS5 跳指紋前的拒絕說成問過指紋(f163c / c2f0b M2)
kr crates/aibd/src/seats.rs '            return Err(Box::new(settings_changed(&repo, &changed, false)));' '            return Err(Box::new(settings_changed(&repo, &changed, true))); // knife' '--test seats_page_open_repo' a_repo_reaches_a_seat_only_through_the_owners_fingerprint
# AL5 開著一個窗還說能按(c2f0b L1 / f163c N1)
kr crates/aibd/src/pairing.rs '            return (0, Vec::new());' '            return (left, next); // knife' --lib the_plan_counts_an_open_window_and_the_cool_down
# AL6 冷卻中還說能按
kr crates/aibd/src/pairing.rs '            Some(t) => (0, next.into_iter().map(|w| w.max(t - now)).collect()),' '            Some(_t) => (left, next), // knife' --lib the_plan_counts_an_open_window_and_the_cool_down
# AG1 未確認的頁面憑證也讀得到 owner-check(剩幾格指紋;3e53b 條件 1)
kr crates/aibd/src/guard.rs 'const UNCONFIRMED_PATHS: &[&str] = &[PAIR_STATUS, PAIR_REVOKE, GUIDE];' 'const UNCONFIRMED_PATHS: &[&str] = &[PAIR_STATUS, PAIR_REVOKE, GUIDE, OWNER_CHECK]; // knife' '--test owner_check_get' a_paired_page_reads_the_owner_check_class_and_nothing_else_does
if [ -n "$KNIFE_MISS" ]; then echo "knives-aibd-pagelim-6770f: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-aibd-pagelim-6770f: 全咬"
