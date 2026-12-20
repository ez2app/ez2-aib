#!/usr/bin/env bash
# aib-knives: os=any
# CQ1–CQ6 (18992 12-16; DESIGN-r40-council-autoitem-18992-1215 r4, afb95 REVIEW r3 M1 / N1,
# 9ad07 Q1): a 遇事不決 from a thread naming no item hangs on its project's 「對話討論」 item,
# made once, put aside and marked in the same transaction, made again (a new generation) once
# it left the tree by 重拆, the default project and the items hidden from the list and the tree.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
K=crates/aibd/src/council_chat_item.rs
F=crates/aib-store/src/flow.rs
# the test name written out: the knife contract reads only $1..$9
cq_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail council_chat_item::tests::a_threads_chat_item_is_made_once_per_project_and_again_after_a_new_breakdown \
  -- cargo test -p aibd --locked --lib council_chat_item::tests::a_threads_chat_item_is_made_once_per_project_and_again_after_a_new_breakdown; }
# CQ1 made at every opening, the one there not taken (reason: made_again)
cq_ crates/aibd/src/council_chat_item.rs '        if db.in_tree_now(&last.item).map_err(read_failed)? {' '        if db.in_tree_now(&last.item).map_err(read_failed)? && false {'
# CQ2 every project on the default's one item (reason: one_for_all / not_the_nodes_project)
cq_ crates/aibd/src/council_chat_item.rs '    let value = of_node.clone().unwrap_or_default();' '    let value = of_node.clone().filter(|_| false).unwrap_or_default();'
# CQ3 afb95 M1: the item key without its generation, the gone item replayed (reason: gone_item_replayed)
cq_ crates/aibd/src/council_chat_item.rs '        format!("chat:item:{project}:{generation}"),' '        format!("chat:item:{project}:{}", generation * 0),'
# CQ4 not put aside in the item's own transaction (reason: not_put_aside)
cq_ crates/aib-store/src/flow.rs '                    "UPDATE items SET skip_at = ?2, skip_why = ?3 WHERE id = ?1",' '                    "UPDATE items SET skip_why = ?3 WHERE id = ?1 AND ?2 IS NOT NULL",'
# CQ5 the mark not written with the item (reason: made_again)
cq_ crates/aib-store/src/flow.rs '                mark_in(&tx, &id, &it.id, MARK_CHAT_ITEM, of, &key.at)?;' '                let _ = (&id, of);'
# CQ6 the default project not hidden (reason: not_hidden)
cq_ crates/aib-store/src/flow.rs '            if value.is_empty() {' '            if value.is_empty() && false {'
