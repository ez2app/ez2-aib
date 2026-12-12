#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 3.3.2, the card of an item (做法 r3 §3; crates/aibd/src/dev_flow_card.rs,
# apps/web/dist/dev-flow-card.js). Each
# knife breaks one rule and must turn its own test red (scripts/knife.py: BITES only when the named
# test is among the failed); each still builds under RUSTFLAGS=-Dwarnings. Run from the repo root.
# Picked up by the crate-knives job (job rust, the default), as knives-dev-flow-misdo-9ad07.sh.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function
kc() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_card.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::card::; }
ks() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_card.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_split::tests::a_task_card_; }
ka() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_card.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::aside::; }
kp() { python3 -I scripts/knife.py apps/web/dist/dev-flow-card.js "$1" "$2" \
         --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }

# DSKK6 (3.3.8) the card has the reason only when it was put aside by the older way
ka '    put(&mut v, "aside", json!(aside));' \
   '    put(&mut v, "aside", json!(aside.filter(|_| item.skip_at.is_some())));' \
   the_read_and_the_card_say_how_it_is_put_aside
# FCD1 a part with nothing to say is an empty one
kc '    if !empty {' \
   '    if !empty || x.is_array() {' \
   a_part_with_nothing_to_say_is_not_in_the_card
# FCD2 a running cell has a length
kc '        self.count(kind_of(&s.kind), s.ms.unwrap_or(0));' \
   '        self.count(kind_of(&s.kind), s.ms.unwrap_or(1));' \
   a_cell_says_how_long_it_was_worked_and_a_running_one_since_when
# FCD3 a running cell does not say since when
kc '            if s.end_at.is_none() {' \
   '            if false && s.end_at.is_none() {' \
   a_cell_says_how_long_it_was_worked_and_a_running_one_since_when
# FCD4 a step on is taken for one back
kc '(Some(from), Some(to)) => to < from,' \
   '(Some(from), Some(to)) => to != from,' \
   what_was_sent_back_is_counted_where_it_went
# FCD5 the tasks beside it are counted
kc '        .filter(|r| is_under(&by_id, r.item, &item.id))' \
   '        .filter(|r| true || is_under(&by_id, r.item, &item.id))' \
   an_item_above_says_where_the_tasks_under_it_stand
# FCD6 the number counts what is beside another
kc 'x.parent == i.parent && x.ord < i.ord' \
   'x.ord < i.ord || x.level < i.level' \
   an_item_above_says_where_the_tasks_under_it_stand
# FCD7 the words of the item above are said as its own
ks 'json!(from.id != item.id)' \
   'json!(false && from.id != item.id)' \
   a_task_card_has_the_words_of_the_item_above_it
# FCD8 every row of the draft is shown
ks 'all.iter().find(|r| r["point"] == id.as_str())' \
   'all.iter().find(|r| r["point"] != id.as_str())' \
   a_task_card_has_the_words_of_the_item_above_it
# FCD9 the estimate does not say that some tasks have none
ks '    if est.is_some() && missing > 0 {' \
   '    if est.is_some() && missing > 9 {' \
   a_task_card_has_the_words_of_the_item_above_it

# ---- the page (apps/web/test/ws-static.test.cjs 15k-3, card_*) ----
# FCD10 a seat's id is shown where the brand is not known
kp 'return has(b, id) ? b[id] : W.an_ai;' \
   'return has(b, id) ? b[id] : String(id);'
# FCD11 an answer that comes late is drawn on another item's card
kp 'if (turn !== S.turn) return; // 換了項目或種類:這個答案晚了' \
   'S.late = turn !== S.turn;'
# FCD12 an event that comes while it reads is lost
kp 'if (S.busy) { S.again = true; return; } // 讀完再讀一次' \
   'if (S.busy) return;'
# FCD13 it draws again with nothing changed
kp 'if (now === S.drawn) return; // 一樣不重畫' \
   'if (!now) return;'
# FCD14 another project's event reads the card
kp '|| blk.includes('\''"project_id":"'\'' + S.project + '\''"'\'')) load();' \
   '|| S.project) load();'
# FCD15 it reads while hidden
kp 'if (document.hidden || !S.id) return; // 藏起來不讀不畫' \
   'if (!S.id) return;'
# FCD16 the words of the item above are said as its own
kp 'if (a.from_parent) s.appendChild(el('\''p'\'', '\''dfcdm'\'', W.ask_up));' \
   ''
# FCD17 what an AI suggests is said as yours
kp 'const you = r.said_by === '\''you'\'' && r.quote;' \
   'const you = true;'
# FCD18 a note given to nobody says nothing
kp 'W.note_woken, { n: n.woken }) : W.note_waits));' \
   'W.note_woken, { n: n.woken }) : ""));'
# FCD19 the lines read before are lost when it reads again
kp 'const old = meet ? S.lines.filter((l) => !ids.has(l.id)) : [];' \
   'const old = [];'
# FCD20 focus is lost when it draws again
kp 'if (at && KEYS[at]) KEYS[at].focus();' \
   'if (at && KEYS[at]) S.at = at;'
# FCD21 the cells' names that come late are not filled in
kp 'document.addEventListener('\''dfw:words'\'', draw);' \
   'document.addEventListener('\''dfw:word'\'', draw);'
# FCD22 an item gone from the breakdown keeps its old card
kp 'else if (c.status === 404) { S.card = null; S.lines = []; S.counts = null; }' \
   ''
# FCD23 a part with nothing in it is drawn
kp 'if (arr(c.below).length) body.appendChild' \
   'if (c.id) body.appendChild'
# FCD24 a note sent again after no answer has another key
kp 'was && was.text === text ? was.key : newKey();' \
   'newKey();'
# FCD25 what was being written is lost when the card is closed
kp '$('\''dfCdText'\'').value = NOTE.text[S.id] || '\'''\'';' \
   '$('\''dfCdText'\'').value = '\'''\'';'
# FCD26 a note can be written on an item put aside
kp '$('\''dfCdNote'\'').hidden = !S.card || S.card.state !== '\''running'\'';' \
   '$('\''dfCdNote'\'').hidden = !S.card;'
# FCD27 who is not known is said to be you
kp '/^(seat:|seat_|ext_)/.test(by) ? aiOf(by) : '\'''\'';' \
   '/^(seat_|ext_)/.test(by) ? aiOf(by) : W.you;'
# FCD28 a cell's name that comes late is not filled in on the items below
kp 'arr(c.below).map((i) => i.at)) : [];' \
   '[]) : [];'
# FCD29 the card does not read again when the events come again after a lost connection
kp 'document.addEventListener('\''dfw:again'\'', () => load());' \
   'document.addEventListener('\''dfw:agains'\'', () => load());'
# FCD30 what was said of an older draft stays on the card
kp '{ S.lines = []; S.next = '\'''\''; }' \
   '{ S.next = S.next; }'
# FCD31 the next card waits for a read of the one before
kp 'S.turn++; S.stop.abort();' \
   'S.turn++;'
# FCD32 the card is not told that the events came again
python3 -I scripts/knife.py apps/web/dist/dev-flow.js \
   'if (PUSH.up) { poke(); document.dispatchEvent(new CustomEvent('\''dfw:again'\'')); }' \
   'if (PUSH.up) { poke(); }' \
   --expect-fail the_page_is_checked_without_a_browser \
   -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser
# FCD33 focus is not given back when the card is closed
python3 -I scripts/knife.py apps/web/dist/dev-flow.js \
   'if (from && from.isConnected) from.focus();' \
   'if (!from) return;' \
   --expect-fail the_page_is_checked_without_a_browser \
   -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser
# FCD34 an item's own cell has no name on the card of the one above
python3 -I scripts/knife.py crates/aibd/src/dev_flow_card.rs \
   '        put(&mut v, "name", body["name"].clone());' \
   '        put(&mut v, "name", body["nam"].clone());' \
   --expect-fail a_cell_of_the_persons_own_has_its_name_on_the_card \
   -- cargo test -p aibd --locked --lib dev_flow_custom::tests::
# FCD35 a cell of the items below has no kind
kc '        v.insert("kind".to_owned(), json!(c.kind));' \
   '        v.insert("kinds".to_owned(), json!(c.kind));' \
   an_item_above_says_where_the_tasks_under_it_stand
# FCD36 focus is lost when its button is gone
kp 'else if (at) $('\''dfCardClose'\'').focus();' \
   'else if (!at) $('\''dfCardClose'\'').focus();'
# FCD37 a kind not read yet is said to have nothing
kp 'S.reading ? W.reading : W.line_none' \
   'W.line_none'
# FCD38 a note sent again after an error of AIB's own has another key
kp 'r.status === 0 || r.status >= 500;' \
   'r.status === 0;'
# FCD39 a note of another item loses the key of one not known to be saved
kp 'const was = NOTE.pending[item], key' \
   'for (const k of Object.keys(NOTE.pending)) if (k !== item) delete NOTE.pending[k]; const was = NOTE.pending[item], key'
# FCD40 Esc for the words being composed closes the card
python3 -I scripts/knife.py apps/web/dist/dev-flow.js \
   ' || ev.isComposing || ev.keyCode === 229) return;' \
   ') return;' \
   --expect-fail the_page_is_checked_without_a_browser \
   -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser
# FCD0 the control: a change to a comment only must leave every test of it green (R18)
python3 -I - crates/aibd/src/dev_flow_card.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// What spans add up to, each kind its own;"
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE FCD0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    p = subprocess.run(["cargo", "test", "-p", "aibd", "--locked", "--lib", "dev_flow_api::tests::card::"],
                       capture_output=True, text=True)
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = p.stdout + p.stderr
ran = sum(1 for ln in out.splitlines()
          if ln.startswith("test dev_flow_api::tests::card::") and ln.rstrip().endswith(" ok"))
ok = p.returncode == 0 and ran >= 5
print(f"KNIFE FCD0 control: {'GREEN' if ok else 'RED'} rc={p.returncode} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
