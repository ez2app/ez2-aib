#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 2.3 圖與格子 (做法 r3 §1-§8; aeb5c r1-r3, 18992 r1): the graph's rules in
# crates/aib-core/src/graph.rs (catalog, exits, route, layout, paint), graph_layouts in
# crates/aib-store/src/flow.rs (dev-flow.sqlite version 17), the routes and the power cache of
# crates/aibd/src/dev_flow_graph.rs, the seat path of crates/aibd/src/seat_input.rs, the power read
# of crates/aib-sys/src/power.rs and the page parts apps/web/dist/graph.js and dev-flow.js. Each
# knife breaks one protection and must turn its own test red (scripts/knife.py: BITES only when
# the named test is among the failed); the DGR number in a test's comment is the test's. Run from
# the repo root. Picked up by the crate-knives job (job rust, the default).
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function
kc() { python3 -I scripts/knife.py crates/aib-core/src/graph.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-core --locked --lib graph::tests::; }
ks() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::tests::; }
kg() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_graph.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_graph::tests::; }
ki() { python3 -I scripts/knife.py crates/aibd/src/seat_input.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_graph::tests::; }
kp() { python3 -I scripts/knife.py crates/aib-sys/src/power.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-sys --locked --lib power::tests::; }
kj() { python3 -I scripts/knife.py apps/web/dist/graph.js "$1" "$2" \
         --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
kd() { python3 -I scripts/knife.py apps/web/dist/dev-flow.js "$1" "$2" \
         --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }

# ---- 2.3.2 the catalog, settings ----
# DGR1 (DGR-C1) the catalog lets 看結果分岔 into a rulebook
kc $'        palette: "branch",\n' \
   $'        palette: "branch",\n        rulebook: true,\n' \
   the_catalog_puts_each_kind_in_the_graphs_it_goes_into

# ---- 2.3.3 route ----
# DGR2 (DGR-C6) route takes the last result met, not the first in order
kc '    if let Some(b) = exits.results.iter().find(|b| meets(&b.when, out)) {' \
   '    if let Some(b) = exits.results.iter().rev().find(|b| meets(&b.when, out)) {' \
   route_takes_the_first_result_met_and_fails_what_does_not_read
# DGR3 (DGR-C6, R25) a result that does not read goes on as done
kc $'        Got::Unread(why) => {\n            return Target::Fail {\n                fail: fail.clone(),\n                why: Some(why),\n            }\n        }' \
   $'        Got::Unread(_) => return Target::Next,' \
   route_takes_the_first_result_met_and_fails_what_does_not_read

# ---- 2.3.5 exits ----
# DGR4 (DGR-C3, aeb5c r1 M2) 審做法's default failure goes back to 寫程式
kc '        Some(s) if s.review && kind == "review_plan" => Fail::Goto("plan".to_owned()),' \
   '        Some(s) if s.review && kind == "review_plan" => Fail::Goto("code".to_owned()),' \
   the_two_reviews_of_general_go_back_to_plan_and_to_code
# DGR5 (DGR-C4) a failure may go to 寫做法 or 寫程式 after its own cell
kc '    if !may.contains(&nodes[j].kind) || j >= i {' \
   '    if !may.contains(&nodes[j].kind) {' \
   a_failure_goes_back_only_to_the_plan_or_the_code_before_it
# DGR6 (DGR-C11) the default failure (通知你) is drawn as a line
kc '        Fail::Notify | Fail::Stop => {}' \
   $'        Fail::Notify => out.push((n.key.to_owned(), EdgeKind::Fail, None, None)),\n        Fail::Stop => {}' \
   the_default_failure_is_a_dot_and_any_other_a_line
# DGR7 (DGR-C9, aeb5c r1 L3) lines go straight, through the cells between
kc '            if j == i + 1 && level && !boxes_hit(&places, straight.0, straight.1) {' \
   '            if level || !level || boxes_hit(&places, straight.0, straight.1) {' \
   no_line_goes_through_a_cell_in_either_direction

# ---- 2.3.8 can-connect ----
# DGR8 (DGR-C8, aeb5c r1 L1) can_connect says yes to every cell instead of asking the checks
kc '            (n.key, exits_ok(nodes, i, &e, g))' \
   '            (n.key, exits_ok(nodes, i, &e, g).or(Ok(())))' \
   can_connect_is_the_checks_answer_for_every_cell
# DGR9 (DGR-C2) a setting a kind does not take is let through
kc $'        let Some(want) = s.settings.iter().find(|x| x.key == k) else {\n            return Err(SETTING_UNKNOWN);\n        };' \
   $'        let Some(want) = s.settings.iter().find(|x| x.key == k) else {\n            continue;\n        };' \
   a_setting_is_its_kinds_and_within_its_limits
# DGR10 (DGR-A2, 18992 r1 L3) an exit other than ok or fail is read as ok
kg '        _ => return Err(bad("exit_unknown", "exit is ok or fail")),' \
   '        _ => (ExitName::Ok, "ok"),' \
   can_connect_takes_ok_or_fail_and_writes_nothing

# ---- 2.3.1 layouts (the data contract), 18992 r1 L1 / L2 ----
# DGR11 (DGR-C10, §8) snapped places off the grid of 8
kc '                (GAP_L + i * (CELL_W + GAP_L), top)' \
   '                (GAP_L + 3 + i * (CELL_W + GAP_L), top)' \
   snapped_places_are_on_the_grid_and_saved_ones_are_carried
# DGR12 (DGR-C14, 18992 r1 L1) a layout naming a cell its version has not is taken
kc '        if !keys.contains(&k.as_str()) {' \
   '        if false && !keys.contains(&k.as_str()) {' \
   a_saved_layout_is_checked
# DGR13 (DGR-C14, 18992 r1 L1) a coordinate below 0 is taken
kc '        if !(0..=COORD_MAX).contains(x) || !(0..=COORD_MAX).contains(y) {' \
   '        if !(-1..=COORD_MAX).contains(x) || !(0..=COORD_MAX).contains(y) {' \
   a_saved_layout_is_checked
# DGR14 (DGR-A4, 18992 r1 L1) a body over 4 KiB is read
kg '    if body.to_string().len() > LAYOUT_BODY_MAX {' \
   '    if false && body.to_string().len() > LAYOUT_BODY_MAX {' \
   a_layout_sent_is_checked
# DGR15 (DGR-A4, 18992 r1 L1) the act keeps a free layout unchecked
kg '            layout_ok(&keys, &positions).map_err(|w| bad(w.code, w.message))?;' \
   '            let _ = layout_ok(&keys, &positions);' \
   a_layout_sent_is_checked
# DGR16 (DGR-S3, 18992 r1 L2) a layout for a version that is not the latest is kept
ks '            if latest.version != l.version {' \
   '            if false && latest.version != l.version {' \
   a_layout_is_carried_to_later_versions_and_saved_only_for_the_latest
# DGR17 (DGR-S3, 18992 r1 L2) the nearest earlier layout is not carried
ks '                "{LAYOUT_SELECT} WHERE graph_ref = ?1 AND version <= ?2 \' \
   '                "{LAYOUT_SELECT} WHERE graph_ref = ?1 AND version = ?2 \' \
   a_layout_is_carried_to_later_versions_and_saved_only_for_the_latest
# DGR18 (DGR-A9, §8) a seat's token may send the layout act
ki $'            if crate::dev_flow_graph::is_graph_act(&body) {\n                return crate::dev_flow_four::page_only().into_response();\n            }' \
   $'            if crate::dev_flow_graph::is_graph_act(&body) {\n                // refusal gone\n            }' \
   the_layout_act_is_the_pages_only

# ---- 2.3.4 which version, paint ----
# DGR19 (DGR-A6, aeb5c r1 M1) a round that ended is drawn on the latest version
kg '        (Some(last), true) => Some((last.ruleset.clone(), last.ruleset_version)),' \
   '        (Some(last), true) => following.or(Some((last.ruleset.clone(), last.ruleset_version))),' \
   an_ended_round_draws_its_last_version_and_a_running_one_the_next
# DGR20 (DGR-A6, aeb5c r1 M1) a running round is drawn on its last step's version
kg '        (Some(last), false) => following.or(Some((last.ruleset.clone(), last.ruleset_version))),' \
   '        (Some(last), false) => Some((last.ruleset.clone(), last.ruleset_version)),' \
   an_ended_round_draws_its_last_version_and_a_running_one_the_next
# DGR21 (DGR-C12, aeb5c r2 L5) a cell the round has not reached is painted 等你
kc $'            Some(State::Skipped)\n        } else {\n            None\n        };' \
   $'            Some(State::Skipped)\n        } else {\n            Some(State::Waiting)\n        };' \
   paint_gives_a_state_only_to_cells_the_round_reached

# ---- 2.3.7 power ----
# DGR22 (DGR-A7, aeb5c r2 M3) the cache is gone: every ask reads the system
kg '            if now.saturating_duration_since(at) < keep {' \
   '            if now.saturating_duration_since(at) < keep - keep {' \
   power_is_read_only_when_asked_and_kept_five_seconds
# DGR23 (DGR-A7, ADR 0005 §4) the power is read before any page asks
kg $'    pub fn new(src: Box<dyn PowerSource>) -> PowerCache {\n        PowerCache {' \
   $'    pub fn new(src: Box<dyn PowerSource>) -> PowerCache {\n        let _ = src.read();\n        PowerCache {' \
   power_is_read_only_when_asked_and_kept_five_seconds
# DGR24 (DGR-P1) a wall socket (unlimited) is read as on battery
kp $'    if (left - UNLIMITED).abs() < 0.5 {\n        return Some(false);' \
   $'    if (left - UNLIMITED).abs() < 0.5 {\n        return Some(true);' \
   the_time_left_reads_as_on_battery_or_not
# DGR25 (DGR-P2, R25, 18992 r1 N2) an unknown battery saves power
kp '        self.on_battery == Some(true) || self.low_power == Some(true)' \
   '        self.on_battery != Some(false) || self.low_power == Some(true)' \
   saving_is_battery_or_low_power_when_known

# ---- the page (ws-static 15i; aeb5c r3 L6, 18992 r1 L3) ----
# DGR26 (15i graph_runs_while_hidden) the dots go on while the page is hidden
kj '      if (document.hidden) { stop(); return; }' \
   '      if (document.hidden) { return; }' \
   the_page_is_checked_without_a_browser
# DGR27 (15i graph_runs_after_round_ended) the dots go on after the round ended
kj '  const canRun = () => S.running && lit().length > 0' \
   '  const canRun = () => lit().length > 0' \
   the_page_is_checked_without_a_browser
# DGR28 (15i graph_runs_under_reduced_motion) reduced motion is not asked
kj ' && !reduced() && ' \
   ' && ' \
   the_page_is_checked_without_a_browser
# DGR29 (15i graph_runs_while_saving) power-save is not asked
kj ' && !S.saving && ' \
   ' && ' \
   the_page_is_checked_without_a_browser
# DGR30 (15i graph_fps_cap) no 30 fps cap
kj '      if (t - S.last >= 1000 / FPS_MAX) { S.last = t; paintDots(t); }' \
   '      { S.last = t; paintDots(t); }' \
   the_page_is_checked_without_a_browser
# DGR30a (15i graph_particle_speed) the particles run at their old pace
kj 'const SPEED = 28,' 'const SPEED = 90,' the_page_is_checked_without_a_browser
# DGR30b (15i graph_particle_too_bright) nothing fades at the ends
kj 'Math.min(1, f / FADE, (1 - f) / FADE)' '1' the_page_is_checked_without_a_browser
# DGR30c (15i graph_particle_count) a long line is full of them
kj 'Math.min(EACH_MAX, Math.floor(len / GAP))' 'Math.floor(len / GAP)' the_page_is_checked_without_a_browser
# DGR30d (15i graph_particle_over_a_cell) they cover what they pass
kj 'S.under.appendChild(c); S.dots.push(c);' 'root.appendChild(c); S.dots.push(c);' the_page_is_checked_without_a_browser
# DGR31 (15i graph_power_asked_elsewhere) the power is asked at every kick
kj '    function kick() { if (!S.raf && canRun()) S.raf = requestAnimationFrame(frame); }' \
   "    function kick() { if (typeof o.power === 'function') o.power(); if (!S.raf && canRun()) S.raf = requestAnimationFrame(frame); }" \
   the_page_is_checked_without_a_browser
# DGR32 (15i graph_power_not_asked_on_visible) visible again does not ask the power
kj '      if (S.running && lit().length) startParticles();' \
   '      if (S.running && lit().length) kick();' \
   the_page_is_checked_without_a_browser
# DGR33 (15i graph_fetch_while_dragging) can-connect asked on every move
kj '      if (S.drag && S.drag.table) mark(keyAt(ev.target));' \
   '      if (S.drag) o.canConnect(S.drag.from, S.drag.exit); if (S.drag && S.drag.table) mark(keyAt(ev.target));' \
   the_page_is_checked_without_a_browser
# DGR34 (15i graph_words_not_text) words written as HTML
kj $'    t.textContent = String(text);\n    parent.appendChild(t);' \
   $'    t.innerHTML = String(text);\n    parent.appendChild(t);' \
   the_page_is_checked_without_a_browser
# DGR35 (15i graph_event_or_route_differs) the page listens for another event name
kd "  const EV_GRAPH = 'dev_flow.graph.version_bumped';" \
   "  const EV_GRAPH = 'dev_flow.graph.bumped';" \
   the_page_is_checked_without_a_browser

# DGR36 (15i graph_drag_left_after_pointerup, aeb5c M1) let go outside the graph, the drag stays:
# the next click on a cell saves a new version
kj "    document.addEventListener('pointerup', dragDrop);" \
   '    // not heard' \
   the_page_is_checked_without_a_browser
# DGR37 (15i graph_drag_left_after_release_outside_window, aeb5c M1) no button held is a drag still
kj '      if (S.drag && ev.buttons === 0) { dragDrop(); return; }' \
   '      if (false && ev.buttons === 0) { dragDrop(); return; }' \
   the_page_is_checked_without_a_browser
# DGR38 (15i graph_writes_the_done_exit, aeb5c L1) the done exit dragged is written in the rulebook
kd "    if (exit !== 'fail') { rbSay(W.gr_ok_next); return; }" \
   "    if (exit !== 'fail') c.exits = Object.assign({}, c.exits, { ok: to });" \
   the_page_is_checked_without_a_browser

# DGR39 (aeb5c 2.3 L4) a seat's token reaches the layout act on the real route
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
   $'            if crate::dev_flow_graph::is_graph_act(&body) {\n' \
   $'            if crate::dev_flow_graph::is_graph_act(&body) && body.get("type").is_none() {\n' \
   --expect-fail a_seats_token_does_none_of_the_persons_dev_flow_acts \
   -- cargo test -p aibd --locked --test dev_flow_page_only

# DGR40 (2.3.5 §3) can-connect takes a fixed cell's failure the steps do not follow
kg '            _ if closed => {' \
   '            _ if closed && k.is_empty() => {' \
   only_a_reviews_failure_is_offered
# DGR41 (2.3.5 §3) the page is offered cells the edit refuses
kg '                .filter(|(_, r)| r.is_ok())' \
   '                .filter(|(_, r)| r.is_ok() || r.is_err())' \
   only_a_reviews_failure_is_offered
# DGR42 (2.3.5 §3, 15i graph_fail_exit_not_followed_is_drawn) a failure not followed can be dragged
kj '        if (c.exit_joined !== false) {' '        if (c.exit_joined !== undefined || true) {'
# DGR0 the control: a change to a comment only must leave every test of the graph green (R18)
python3 -I - crates/aib-core/src/graph.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// Which exit is dragged (2.3.8): done, or failed."
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE DGR0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    runs = [
        subprocess.run(["cargo", "test", "-p", "aib-core", "--locked", "--lib", "graph::tests::"],
                       capture_output=True, text=True),
        subprocess.run(["cargo", "test", "-p", "aibd", "--locked", "--lib",
                        "dev_flow_graph::tests::"], capture_output=True, text=True),
    ]
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = "".join(p.stdout + p.stderr for p in runs)
ran = sum(1 for ln in out.splitlines()
          if ln.startswith(("test graph::tests::", "test dev_flow_graph::tests::"))
          and ln.rstrip().endswith("ok"))
ok = all(p.returncode == 0 for p in runs) and ran >= 20
print(f"KNIFE DGR0 control: {'GREEN' if ok else 'RED'} rcs={[p.returncode for p in runs]} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
