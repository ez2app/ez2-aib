#!/usr/bin/env bash
# aib-knives: os=macos
# aib-knives: job=mac-by-hand   # no CI cell has a browser: a receipt from a Mac does, its raw output with it
# The 先不做 walk in a real browser (aib-accept-devflow): the page, broken, turns its own step red. The page is
# compiled into aibd, so each knife builds aibd again. Run from the repo root, where no seat is being opened:
#   WALK_BROWSER="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" WALK_OUT=<new folder> bash <this file>
# Its receipts (one a knife) are left in $WALK_OUT, a new folder.
set -eu
umask 022
: "${WALK_BROWSER:?the browser to walk in}"
: "${WALK_OUT:?a new folder for the receipts}"
# `one NAME`, called by each knife below: the walk once, its receipt NAME.txt. scripts/knife.py reads
# `test <name> ... FAILED`: a red step is said that way, its name in one word. A walk that did not come to
# its end, or a build that did not, names no step and is no bite.
if [ "${1:-}" = one ]; then
  out="$WALK_OUT/$2"
  cargo build -q -p aibd -p aib-accept --locked --bin aibd --bin aib-accept-devflow
  to="${CARGO_TARGET_DIR:-target}/debug"
  rc=0
  "$to/aib-accept-devflow" --aibd "$to/aibd" --browser "$WALK_BROWSER" --shots "$out-shots" > "$out.txt" 2>&1 || rc=$?
  cat "$out.txt"
  sed -n 's/^STEP \(.*\) FAIL :: .*/\1/p' "$out.txt" | while IFS= read -r s; do
    echo "test walk::$(printf %s "$s" | tr ' ' '_') ... FAILED"
  done
  exit "$rc"
fi
mkdir "$WALK_OUT"
export WALK_BROWSER WALK_OUT
# literal paths: xtask knife-anchors fills only $1..$9 of a function
wk() { python3 -I scripts/knife.py apps/web/dist/dev-flow.js "$2" "$3" --expect-fail "walk::$4" \
        -- bash crates/aib-accept/knives/knives-by-hand-devflow-walk.sh one "$1"; }
# the same for aibd's own code
wd() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_split.rs "$2" "$3" --expect-fail "walk::$4" \
        -- bash crates/aib-accept/knives/knives-by-hand-devflow-walk.sh one "$1"; }
wc() { python3 -I scripts/knife.py apps/web/dist/dev-flow.css "$2" "$3" --expect-fail "walk::$4" \
        -- bash crates/aib-accept/knives/knives-by-hand-devflow-walk.sh one "$1"; }
ws() { python3 -I scripts/knife.py apps/web/dist/dev-flow-split.js "$2" "$3" --expect-fail "walk::$4" \
        -- bash crates/aib-accept/knives/knives-by-hand-devflow-walk.sh one "$1"; }
# WWK1 the page says yes for the person: the question never comes
wk WWK1 'reason: TYPED.skip.trim() };' 'reason: TYPED.skip.trim(), running_ok: true };' B2_asked_first
# WWK2 加回來 sends nothing
wk WWK2 "send({ type: 'dev_flow_item_undefer', item: it.id, tree_rev: tree.tree_rev })" "treeSay('')" B5_brought_back
# WWK3 something nobody sees lies over the page
wk WWK3 "  const STATION = { draft: 'st_draft' };" \
   "  const STATION = { draft: 'st_draft' }; { const o = document.createElement('div'); o.style.cssText = 'position:fixed;inset:0;z-index:99999'; document.body.appendChild(o); }" \
   B1_into_the_project_from_the_list
# WWK4 the page writes its credential to the console
wk WWK4 '    const t = token();' '    const t = token(); console.log(t);' B9_the_credential_in_a_line_of_the_page
# WWK5 the reason is not sent
wk WWK5 'reason: TYPED.skip.trim() };' "reason: '' };" B4_put_aside
# WWK6 the flow's own reason shown as its code
wk WWK6 "const why = it.aside.by_flow === true ? W.why_all : String(it.aside.reason || '');" \
   "const why = String(it.aside.reason || '');" B6_the_small_item_goes_with_its_tasks
# WWK7 the Japanese sentence in Chinese
wk WWK7 '「{cell}」を作業中です。' '正在做「{cell}」。' B8_ja_dark
# WWK8 an error on the console
wk WWK8 '  function openProject(p) {' "  function openProject(p) { console.error('knife');" B9_console_errors
# WWK9 the question is there and cannot be seen
wk WWK9 'if (first) first.tabIndex = -1;' "if (first) first.style.display = 'none';" \
   B2_asked_first
# WWK10 aibd stops a seat the question did not name (as before 3.3.9): the person is not asked again
wd WWK10 '    if named.is_some_and(|n| not_named(&running, n, &mut shown)) {' \
   '    if named.is_some_and(|n| not_named(&running, n, &mut shown) && false) {' C3_asked_again_zh-TW
# WWK11 the page says yes to the second question for the person
wk WWK11 'ui.skipAsk = { item: it.id, running, body: asked ? asked.body : body }; drawTree();' \
   'ui.skipAsk = { item: it.id, running, body: asked ? asked.body : body }; if (asked) return skipSend(it, ui.skipAsk); drawTree();' \
   C3_asked_again_zh-TW
# WWK12 確定 can be pressed as soon as it is there
wk WWK12 'if (left > 0) { go.disabled = true;' 'if (left > 9999) { go.disabled = true;' C4_pressed_at_once_zh-TW
# WWK13 the one not asked about is not marked
wk WWK13 "if (x.new === true) p.appendChild(el('span', 'dflv', W.run_new));" '' C3_asked_again_zh-TW
# WWK14 the card's buttons go up when it is read (aeb5c on 0f6ba4991 N1)
wc WWK14 'place-items:start center;padding-top:6vh' 'place-items:center' B5a_the_same_in_the_card
# WWK15 the breakdown's list stays as it was
ws WWK15 'if (!S.busy && (!S.got || S.got.tree_rev < S.rev)) load();' '' B4_put_aside
