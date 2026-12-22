#!/usr/bin/env bash
# aib-knives: os=unix
# aib-test (12-22): every guard that keeps a red test from being called green, taken out, must turn its own test red.
# aibd.yml runs every crates/*/knives/*.sh in name order; aib-xtask knife-anchors reads them.
# Run from the repo root. The ones on the recorder need a Node with module.registerHooks (22.15 and up).
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kl() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" -- cargo test -p aib-test --locked --lib "$4"; }
kn() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" -- cargo test -p aib-test --locked --test node "$4"; }
kr() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" -- cargo test -p aib-test --locked --test review "$4"; }
km() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" -- cargo test -p aib-test --locked --test matrix "$4"; }
ks() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" -- cargo test -p aib-test --locked --test surface "$4"; }
ko() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" -- cargo test -p aib-test --locked --test outcome "$4"; }
# AT0 control: a comment changes, every unit test stays green
cargo run -q --locked -p aib-xtask -- knife-control --name AT0 \
  --mark crates/aib-test/src/decide.rs '/// How long a green stands without a real run: 3 days, doubled each time a run after (nearly)' \
  --run 'test =45' \
  -- cargo test -p aib-test --locked --lib
# AT1 a red one is used again
kl crates/aib-test/src/decide.rs '    if !last.passed() {' '    if !last.passed() && false {' each_reason_alone_makes_it_run
# AT2 green after red with nothing changed is believed
kl crates/aib-test/src/decide.rs '    if twice {' '    if twice && false {' one_red_with_the_same_key_and_it_is_never_used_again
# AT3 what could not be told is not asked
kl crates/aib-test/src/decide.rs '    if !last.cannot.is_empty() {' '    if !last.cannot.is_empty() && false {' each_reason_alone_makes_it_run
# AT4 a green stands for ever
kl crates/aib-test/src/decide.rs '    if age > stands_for(&same) {' '    if age > i64::MAX - stands_for(&same) {' a_green_stands_three_days_then_longer_and_never_over_fourteen
# AT5 a day that went by is not looked at
kl crates/aib-test/src/decide.rs '        if date_passed(p, last.at_ms(), now) {' '        if date_passed(p, last.at_ms(), now) && false {' a_day_it_reads_about_went_by
# AT6 a changed setting is not looked at
kl crates/aib-test/src/decide.rs '    if !env.is_empty() {' '    if !env.is_empty() && false {' each_reason_alone_makes_it_run
# AT7 a file that was read is not compared
kl crates/aib-test/src/trace.rs '        if tree.file(p) != *h {' '        if tree.file(p) != *h && false {' what_it_read_changed
# AT8 a process with no end is whole
kl crates/aib-test/src/trace.rs '    if lost || open.is_empty() || open.values().any(|(b, e)| *b == 0 || b != e) {' '    if lost || open.is_empty() {' a_missing_end_or_child_is_not_whole
# AT9 what moved during the run is recorded all the same
kl crates/aib-test/src/trace.rs '        if !steady {' '        if !steady && false {' what_is_there_now_is_not_what_it_read
# AT10 a line nobody can read is stepped over
kl crates/aib-test/src/ledger.rs '                        h.damaged = true;' '                        h.damaged = false;' a_line_that_cannot_be_read_may_have_been_anyones_red
# AT11 a time in the future counts
kl crates/aib-test/src/ledger.rs 'const AHEAD_MS: i64 = 2 * 60 * 1000;' 'const AHEAD_MS: i64 = i64::MAX / 4;' a_time_in_the_future_is_a_bad_line
# AT12 what another round wrote is not read
kl crates/aib-test/src/ledger.rs '        if size(&self.path) == self.len {' '        if size(&self.path) >= self.len {' what_another_program_wrote_is_read
# AT13 a level nobody knows is everyday work
kl crates/aib-test/src/run.rs '        if word == "dev" {' '        if word != "release" {' a_word_nobody_knows_is_a_release
# AT14 nothing ran and it is green
kl crates/aib-test/src/run.rs '        (Some(0 | 5), Some(c)) if c.ran == c.skipped => (State::NoRun, "nothing-ran"),' '        (Some(0 | 5), Some(c)) if c.ran == c.skipped => (State::Bit, ""),' green_with_nothing_run_is_no_green
# AT15 the network is not said (1.x NK1)
kn crates/aib-test/hook/record.cjs "    if (!own) cannot('network');" "    if (!own) void 0;" a8_the_network
# AT16 a node it started counts as any other program (1.x NK2)
kn crates/aib-test/hook/record.cjs "if (node && follows(o) && plainArgs(args)) return" "if (false) return" a5_what_a_node_it_started_read_changed
# AT17 every other program is let through
kn crates/aib-test/hook/record.cjs "    cannot('program:' + nameOf(f));" "    if (false) cannot('program:' + nameOf(f));" a6_a_program_that_cannot_be_followed
# AT18 node:sqlite is let through (false green 1)
kn crates/aib-test/hook/record.cjs "if (!SAFE.has(n)) cannot('builtin:' + n);" "if (false) cannot('builtin:' + n);" h1_a_database_read_through_node_sqlite
# AT19 the names beside a module are not looked at (false greens 2 and 3)
kn crates/aib-test/src/trace.rs '        if tree.stem(p, n) != *h {' '        if tree.stem(p, n) != *h && false {' h2_a_file_that_is_loaded_first
# AT20 a nearer node_modules is not looked for (false green 3)
kn crates/aib-test/hook/record.cjs "        stem(path.dirname(b), path.basename(b));" "        void 0;" h3_a_nearer_node_modules
# AT21 a tracked file the test changed is no red
kn crates/aib-test/src/run.rs '        if !changed.is_empty() {' '        if !changed.is_empty() && false {' a10_a_tracked_file_it_changed_is_red
# AT22 a release uses greens again
kn crates/aib-test/src/run.rs '        if level == Level::Release {' '        if level == Level::Release && false {' a_release_runs_everything_and_puts_nothing_in_the_tests
# AT23 a green is not asked again at the end of the round
kn crates/aib-test/src/run.rs '                    todo.push(n);' '                    let _ = n;' a_green_that_stopped_standing_during_the_round_is_run_after_all
# AT24 a way to read files that nobody wrote down is let through
kn crates/aib-test/hook/record.cjs "        apply(t, self, a) { look(() => cannot('fs.' + n)); return Reflect.apply(t, self, a); }," "        apply(t, self, a) { return Reflect.apply(t, self, a); }," everything_that_is_not_seen_through_is_said
# AT25 where a link leads is not looked at
kr crates/aib-test/src/trace.rs '        if tree.link(p).as_ref() != Some(l) {' '        if tree.link(p).as_ref() != Some(l) && false {' links_that_say_something_else
# AT26 only the kind of a thing is compared
kr crates/aib-test/src/trace.rs '        if tree.like(p) != *s {' '        if tree.like(p) != *s && false {' what_a_thing_is_like
# AT27 a module that was not found is not said
kr crates/aib-test/hook/record.cjs "        if (got === null) all = false; // there, and still not found: \`exports\` says why, or a file it names" "        if (got === null) all = true;" modules_that_were_not_there
# AT28 what was in its scratch folder before counts as its own
kr crates/aib-test/hook/record.cjs "    each(o, 'mkdir', (a) => { if (abs(a[0]) !== null)" "    each(o, 'mkdir', (a) => { made(a[0]); if (abs(a[0]) !== null)" folders_that_were_there_before
# AT29 a flag that makes Node read more is let through
kr crates/aib-test/hook/record.cjs "      if (!FLAG.test(x)) return false;" "      if (!FLAG.test(x)) continue;" a_node_that_reads_more_than_its_script
# AT30 the person's own setup file is loaded before the recorder
kr crates/aib-test/src/run.rs '                Ok(own) if !own.is_empty() => format!("{flag} {own}"),' '                Ok(own) if !own.is_empty() => format!("{own} {flag}"),' a_person_s_own_setup_file_is_an_input
# AT31 the first bytes of a file the test changed are not kept
ko crates/aib-test/src/run.rs '        std::fs::rename(kept, &to).ok().map(|()| to)' '        (kept.exists() && std::fs::write(&to, "").is_ok()).then_some(to)' a_file_the_test_changed_is_left_and_its_first_bytes_are_kept
# AT32 what an unseen program did to the project is not looked at
ko crates/aib-test/src/run.rs '            if after != before {' '            if after != before && false {' a_change_nobody_saw_made_is_no_green
# AT33 a secret of the settings is written down
ko crates/aib-test/src/run.rs '            if s.contains(v.as_str()) {' '            if s.contains(v.as_str()) && false {' a_secret_of_the_settings_does_not_get_out
# AT34 what a killed round left is not looked at
ko crates/aib-test/src/run.rs '        p.clear_up();' '        if false { p.clear_up(); }' a_round_that_was_killed_loses_nobodys_work
# AT35 a red case is lost when the time is up
kl crates/aib-test/src/run.rs '        _ if red => (State::Miss, "failed"),' '        _ if red && false => (State::Miss, "failed"),' green_with_nothing_run_is_no_green
# AT36 a step that is no link now is not written down: it can become one
kr crates/aib-test/hook/record.cjs "      if (l !== null) { walked.add(a); emit({ e: 'link', p: a, l }); }" "      if (l) { walked.add(a); emit({ e: 'link', p: a, l }); }" a_plain_place_that_became_a_link
# AT37 a link that leads nowhere is the same as nothing
kr crates/aib-test/src/print.rs '            Ok(_) => "link",' '            Ok(_) => "none",' a_plain_place_that_became_a_link
# AT38 a test finds the recorder in what went wrong
ko crates/aib-test/hook/record.cjs "      clean(e, deep); // without our lines" "" a_test_does_not_see_the_recorder
# AT39 the places a module looks in by itself are not asked
kr crates/aib-test/hook/record.cjs "    const paths = parent && Array.isArray(parent.paths) ? [...parent.paths, ...(mod.globalPaths || [])] : undefined;" "    const paths = undefined;" modules_found_along_paths_of_its_own
# AT40 how the main file was found is not looked at
kr crates/aib-test/hook/record.cjs "wanted(process.argv[1], null, null); } });" "} });" modules_found_along_paths_of_its_own
# AT41 a source map Node reads by itself is not said
kr crates/aib-test/hook/record.cjs "  reader(process, 'setSourceMapsEnabled', 'source-maps');" "" files_node_reads_by_itself
# AT42 the files Node's settings name are not looked at
kr crates/aib-test/hook/record.cjs "if (process.env[n]) look(() => file(process.env[n]));" "void 0;" files_node_reads_by_itself
# AT43 a certificate stands for ever
kr crates/aib-test/hook/record.cjs "  reader(tls, 'connect', 'clock'); // a certificate has a last day" "" this_machine_by_another_door
# AT44 another process is asked whether it lives
kr crates/aib-test/hook/record.cjs "if (!mine.has(Math.abs(Number(pid)))) cannot('machine');" "" this_machine_by_another_door
# AT45 a socket that is a file is not said
kr crates/aib-test/hook/record.cjs "    if (typeof at === 'string' && !(Number(at) >= 0)) look(() => write(at)); // a socket is a file" "" doors_that_are_files
# AT46 a nearer node on the PATH is not looked for
kr crates/aib-test/hook/record.cjs ".find((q) => { there(q); return kind(q) === 'file'; });" ".find((q) => kind(q) === 'file');" another_node_nearer_on_the_path
# AT47 a killed round's folder is taken from under a test that still writes
ko crates/aib-test/src/run.rs '|| open.iter().any(|p| still_runs(*p, changed(&trace)))' '|| (false && open.iter().any(|p| still_runs(*p, changed(&trace))))' a_round_that_was_killed_loses_nobodys_work
# AT48 a size or a time that was looked at is not said
kr crates/aib-test/hook/record.cjs "if (line && (!INNER.has(k) || byTest(STATS))) told(line);" "" what_a_thing_is_like
# AT49 what is in a copied folder is not looked at
kr crates/aib-test/hook/record.cjs "      if (is === 'file' && read) {" "      if (is === 'file' && false) {" whole_folders_and_links_of_its_own
# AT50 a link of its own to anywhere is let through
kr crates/aib-test/hook/record.cjs "    each(o, 'cp', (a) =>" "    each(o, 'symlink', () => {}); each(o, 'cp', (a) =>" links_that_move_in_its_own_scratch
# AT51 a Node whose number is not known may be missing
kl crates/aib-test/src/trace.rs '    if lost || open.is_empty()' '    if (lost && false) || open.is_empty()' a_missing_end_or_child_is_not_whole
# AT53 a killed round whose Node had not begun is taken away
ko crates/aib-test/src/run.rs '(young && !all_begun) ||' '(young && !all_begun && false) ||' a_round_killed_at_its_very_start_keeps_its_folder
# AT54 what `before` found does not reach `after`: a stat says nothing
km crates/aib-test/hook/record.cjs "look(() => { found = before(a); });" "look(() => { before(a); });" a_file
# AT55 the rights of a copy are not looked at
km crates/aib-test/hook/record.cjs "file(a[0]); rights(a[0]); return onto(a[1]);" "file(a[0]); write(a[1]);" a_file
# AT56 a name nobody has looked at is let through
ks crates/aib-test/hook/record.cjs "    if (!names || !o) return;" "    return;" a_name_that_is_new_cannot_be_told
# AT57 one door is left alone
ks crates/aib-test/hook/record.cjs "  reader(tls, 'getCACertificates', 'machine'); // this computer's own" "" every_name_is_looked_at_or_was_read
# AT58 the working folder it goes to is not looked at
kr crates/aib-test/hook/record.cjs "look(() => there(a[0])); return call(chdir, this, a);" "return call(chdir, this, a);" a_working_folder_it_goes_to
# AT59 a link is followed from the name it was reached by
kr crates/aib-test/hook/record.cjs "links(path.resolve(realOf(path.dirname(a)), l));" "links(path.resolve(path.dirname(a), l));" a_link_behind_a_linked_folder
# AT60 any setting of Node is let through
kr crates/aib-test/hook/record.cjs "cannot('node-options');" "void 0;" settings_that_make_node_read_more
# AT61 a pipe is a file
kr crates/aib-test/src/print.rs '            Ok(m) => return other(m.file_type()).into(),' '            Ok(_) => return "file".into(),' neither_file_nor_folder
# AT62 any of Node's own files may ask for the time
kr crates/aib-test/hook/record.cjs "function byTest(but = (f) => INSIDE.has(frame(f))) {" "function byTest(but = () => true) {" the_clock_by_a_third_door
# AT63 one that stays open answers with what it saw before
ko crates/aib-test/src/run.rs '    fn look_again(&mut self) {' '    fn look_again(&mut self) { if true { return; }' asked_twice_it_looks_twice
# AT64 a release that was red leaves the green
ko crates/aib-test/src/run.rs '            if !r.passed() && r.at_ms() >= here.at_ms() {' '            if !r.passed() && false {' a_red_release_takes_the_green_away
# AT65 a run in which nothing ran leaves the green
ko crates/aib-test/src/ledger.rs '"not-started" | "stopped" | "not-here")' '"not-started" | "stopped" | "not-here" | "nothing-ran")' a_run_that_was_no_green_takes_the_green_away
# AT66 only the ways to write somebody thought of are looked at
ko crates/aib-test/src/run.rs '            .any(|c| !["clock", "random", "machine", "fixed-port"].contains(&c.as_str()));' '            .any(|c| c == "no-recorder" || c == "writes-outside" || c.starts_with("program:"));' a_file_changed_by_another_door_is_no_green
# AT67 a read that empties the file is a read
ko crates/aib-test/hook/record.cjs "else notBy(byFlag(a[0], a[1] && a[1].flag)); });" "else file(a[0]); });" a_file_changed_by_another_door_is_no_green
# AT68 the only copy goes with the round
ko crates/aib-test/src/run.rs '        if !needed {' '        if true {' what_cannot_be_put_aside_stays_where_it_was_kept
# AT69 a file git does not follow is lost and nobody hears it
ko crates/aib-test/src/run.rs '            let followed = followed.contains(&file);' '            let followed = followed.contains(&file); if !followed { continue; }' a_file_git_does_not_follow_is_kept_and_said
# AT71 a folder is made in the project before it is refused
ko crates/aib-test/src/run.rs '            outside(&near)?;' '            let _ = near;' a_state_folder_in_the_project_is_refused_before_it_is_made
# AT72 the record alone is enough
kl crates/aib-test/src/decide.rs '    if !same {' '    if !same && false {' the_record_alone_is_not_enough
# AT73 what is in a file is no part of the project
kl crates/aib-test/src/whole.rs '            Ok(n) => h.update(&room[..n]),' '            Ok(n) => h.update(&room[..n / 4096]),' anything_that_is_another_thing_is_another_sum
# AT74 rights are no part of the project
kl crates/aib-test/src/whole.rs '    format!("{:o} {}:{}", m.mode() & 0o7777, m.uid(), m.gid())' '    format!("{}:{}", m.uid(), m.gid())' links_and_rights
# AT75 a folder behind a link that leads out is not said
kl crates/aib-test/src/whole.rs '                    Ok(_) => return Err(format!("link-out:{}", name_in(root, &at))),' '                    Ok(_) => {}' links_and_rights
# AT76 the project is looked at when the test has already run
ko crates/aib-test/src/run.rs '            let _ = self.whole(); // before it runs: what it stands on' '' what_the_project_was_is_asked_before_the_test_runs
# AT77 a wrong forecast is not counted
ko crates/aib-test/src/run.rs '                State::Miss => "wrong",' '                State::Miss => "held",' a_record_that_would_have_been_wrong_is_counted
# AT78 where `#name` leads is not looked at
kr crates/aib-test/hook/record.cjs "all = got !== null && inPackage(from, got);" "all = got !== null;" a_name_of_its_own_for_another_package
# AT79 a function used as a text is Node's own again
kr crates/aib-test/hook/record.cjs "    if (typeof f[Symbol.toPrimitive] === 'function')" "    if (false)" the_clock_chance_and_the_machine_by_a_fourth_door
# AT80 only the last thing given can be the callback
kr crates/aib-test/hook/record.cjs "a.findLastIndex((x) => typeof x === 'function');" "(typeof a.at(-1) === 'function' ? a.length - 1 : -1);" a_callback_that_is_not_the_last
# AT81 a number from outside is a file of its own
kr crates/aib-test/hook/record.cjs "if (typeof n === 'number' && n > 2 && !opened.has(n)) cannot('fd');" "" the_clock_chance_and_the_machine_by_a_fourth_door
# AT82 the order of a folder is not said
kr crates/aib-test/hook/record.cjs "dir(a[0]); cannot('fs.opendir');" "dir(a[0]);" the_clock_chance_and_the_machine_by_a_fourth_door
# AT83 a socket is a pipe
kr crates/aib-test/src/print.rs '        "socket"' '        "pipe"' a_pipe_that_became_a_socket
# AT84 a file that OpenSSL's own names is not said
kr crates/aib-test/hook/record.cjs "cannot('openssl-include');" "void 0;" files_node_reads_by_itself
# AT85 a child is given other libraries
kr crates/aib-test/hook/record.cjs "cannot('setting:' + n);" "void 0;" settings_that_make_node_read_more
# AT86 a file made now has no time
kr crates/aib-test/hook/record.cjs "if (!(a[2] && a[2].lastModified !== undefined)) cannot('clock');" "" the_clock_chance_and_the_machine_by_a_fourth_door
# AT87 red in a release and green here on the same project is a green
ko crates/aib-test/src/run.rs '.any(|r| red(r) && r.whole.is_some() && same(r))' '.any(|r| red(r) && r.whole.is_none() && same(r))' a_red_release_takes_the_green_away
# AT88 a whole folder that is removed is not kept
ko crates/aib-test/hook/record.cjs "there(a[0]); writeAll(a[0]);" "there(a[0]);" more_files_than_can_be_kept_are_told
# AT89 what a folder is copied over is not kept
ko crates/aib-test/hook/record.cjs "writeAll(to, from);" "" whole_folders_copies_and_links_lose_nothing
# AT90 what is written through a link is not kept
ko crates/aib-test/hook/record.cjs "      if (s.isSymbolicLink() && !itself)" "      if (false)" whole_folders_copies_and_links_lose_nothing
# AT91 nobody hears that there is no copy
ko crates/aib-test/src/run.rs '            out.push(one);' '            if one.place.is_some() { out.push(one); }' what_could_not_be_kept_is_told
# AT92 one that ran out of its order is red
ko crates/aib-test/src/run.rs '                if states[n] == State::Miss && round > 0 && !whole_again {' '                if false {' a_suite_that_needs_its_order_stays_green
# AT93 a release takes the window's settings away
ko crates/aib-test/src/run.rs '(**n == "NODE_TEST_CONTEXT" && ' '(' a_release_takes_no_setting_away
# AT94 what a test had left there is told as somebody's work
ko crates/aib-test/src/run.rs 'had.is_some_and(|h| h == is || (copy' 'had.is_some_and(|h| (h == is && false) || (copy' what_tests_make_themselves_is_not_told
# AT95 the same bytes are kept and told each time
ko crates/aib-test/src/run.rs '                if had.is_some() && !followed {' '                if false {' what_tests_make_themselves_is_not_told
# AT96 a green release makes the red one before it forgotten
ko crates/aib-test/src/run.rs '            let red = |r: &Row| r.answers() && !r.passed();' '            let red = |r: &Row| r.answers() && !r.passed() && !there.rows.last().is_some_and(Row::passed);' a_red_release_is_not_forgotten_after_a_green_one
# AT97 what a person saved after a stopped round is called the test's own
ko crates/aib-test/src/run.rs '(ended, followed, &is)' '(ended || true, followed, &is)' what_a_person_saved_after_the_test_is_theirs
# AT98 what a person saved while the test went on is called the test's own
ko crates/aib-test/src/run.rs 'its.as_ref().is_some_and(|i| w.left.contains(i))' 'its.is_some()' what_a_person_saved_after_the_test_is_theirs
# AT99 one file that is too big and the rest is not kept
ko crates/aib-test/hook/record.cjs "if (size + s.size > MOST) not(a, 'file');" "if (size + s.size > MOST) return not(top, 'many');" beside_a_file_that_is_too_big_the_others_are_kept
# AT100 nobody hears that there were too many
ko crates/aib-test/hook/record.cjs "      if (n > 5000) return not(top, 'many');" "      if (n > 5000) return;" more_files_than_can_be_kept_are_told
# AT101 a folder the test made itself is told as somebody's work
ko crates/aib-test/src/trace.rs '|| (its_own(&whose, p)' '|| (false' its_own_folder_in_the_project_is_not_told
# AT102 a copy goes two weeks after it was first met
ko crates/aib-test/src/run.rs 'had.filter(|p| whole(p) && keep_on(p))' 'had.filter(|p| whole(p))' copies_live_on_and_the_biggest_oldest_go
# AT103 copies grow without an end
ko crates/aib-test/src/run.rs '        while (sum > most || all.len() > MOST_COPIES) && all.len() > 1 {' '        while (sum > most || all.len() > MOST_COPIES) && all.len() > 1 && false {' copies_live_on_and_the_biggest_oldest_go
# AT104 a red that is none is heard
ko crates/aib-test/src/run.rs 'if s.state == State::Miss.code() => {' 'if s.state == "" => {' a_suite_that_needs_its_order_stays_green
# AT105 what is moved into a folder of its own is its own
ko crates/aib-test/src/trace.rs 'vec![(to.to_path_buf(), its_own(&whose, from))]' 'vec![(to.to_path_buf(), true)]' work_that_gets_into_its_own_folder_is_kept
# AT70 a file behind a linked folder is not known to git
ko crates/aib-test/hook/record.cjs "this.a = real !== a && inRoot(real) ? real : a;" "this.a = a;" a_file_reached_through_a_linked_folder_is_kept
# AT107 a folder that is moved out of the project is not kept
ko crates/aib-test/hook/record.cjs "      if (kind(from) === 'dir' && !inRoot(to)) writeAll(from); // out of the project" "" work_that_gets_into_its_own_folder_is_kept
# AT108 what other programs write is told every time
ko crates/aib-test/src/run.rs 'had.is_some_and(|h| h == is || (copy' 'had.is_some_and(|h| h == is || (copy && false' output_is_not_told_each_time
# AT109 what goes in by a handle is told every time
ko crates/aib-test/hook/record.cjs "look(() => (own ? wrote(w, h.fd) : ends(w)));" "look(() => ends(w));" output_is_not_told_each_time
# AT110 what was read first and is put back is output from then on
ko crates/aib-test/src/run.rs '(read(&file, now) && !output(&file, now, true))' '(read(&file, now) && !output(&file, now, true) && false)' what_is_put_back_after_a_program_changed_it_is_still_theirs
# AT111 what has moved away and back is not looked after any more
ko crates/aib-test/hook/record.cjs "if (below(p, from) || below(p, to)) keptOf.delete(p);" "" what_was_swapped_away_and_back_is_still_theirs
# AT112 what somebody saves between two writes is lost
ko crates/aib-test/hook/record.cjs "(!is || same(last.get(at), is) || same(keptOf.get(a), is))" "true" what_is_saved_between_two_writes_is_kept
# AT113 what a program does that was left running is lost
ko crates/aib-test/src/run.rs '                *needed |= ' '                let _ = ' what_goes_on_after_the_test_is_kept_too
# AT114 and what was told in its round is told again
ko crates/aib-test/src/run.rs 'late.is_none_or(|n| w.line >= n)' 'late.is_none_or(|_| w.line < usize::MAX)' what_goes_on_after_the_test_is_kept_too
# AT115 a copy somebody wrote in is named as what stood there
ko crates/aib-test/src/run.rs 'had.filter(|p| whole(p) && keep_on(p))' 'had.filter(|p| (whole(p) || true) && keep_on(p))' a_place_that_is_told_holds_what_it_says
# AT116 a copy is told that has gone to make room
ko crates/aib-test/src/run.rs '(c.place, told) = (None, true);' 'told = c.place.is_some();' a_place_that_is_told_holds_what_it_says
# AT118 what somebody saves after a removal is lost
ko crates/aib-test/hook/record.cjs "same(last.get(at), is) || same(keptOf.get(a), is)" "!last.has(at) || same(last.get(at), is)" what_a_person_saves_while_the_test_runs_is_kept
# AT119 what somebody saves in a file that is open is the test's own
ko crates/aib-test/hook/record.cjs "if (w) { write(w); begins(w); } return w; }" "if (w) begins(w); return w; }" what_a_person_saves_while_the_test_runs_is_kept
# AT121 a write that failed is under way for ever
ko crates/aib-test/hook/record.cjs "const not = () => { if (failed) look(() => failed(a, found)); };" "const not = () => {};" what_a_person_saves_while_the_test_runs_is_kept
# AT122 whatever is in a folder the test made is its own
ko crates/aib-test/src/trace.rs '&& l.two.as_deref().map_or(blind, |t| t == "off"))' ')' what_a_person_saves_while_the_test_runs_is_kept
# AT123 the same for a file that has another name outside of it
ko crates/aib-test/src/trace.rs '.map_or(blind, |t| t == "off")' '.map_or(blind, |_| true)' a_file_with_two_names_is_kept
# AT124 two files of one size and time are taken for one
ko crates/aib-test/src/run.rs '(sum_of_it.is_none() && its == w.was)' 'its == w.was' another_file_of_the_same_size_and_time_is_another_file
# AT126 a program that has not begun yet is not waited for
ko crates/aib-test/src/run.rs 'let on = !all_begun || ' 'let on = (!all_begun && false) || ' what_begins_after_the_test_finds_its_folder
# AT127 output under a new name is somebody's work
ko crates/aib-test/src/run.rs 'at_end.iter().any(|f| output(f, now, copy))' '(false && at_end.iter().any(|f| output(f, now, copy)))' output_that_moves_on_is_not_told
# AT128 and so is what is removed under it
ko crates/aib-test/src/run.rs 'std::iter::once(&w.file).chain(&w.names)' 'std::iter::once(&w.file)' output_that_moves_on_is_not_told
# AT129 a name that begins with - is an option
ko crates/aib-test/src/run.rs "match item.file.starts_with('-') {" 'match false {' a_strange_name_is_run_like_any_other
# AT130 a \ in a name is a / everywhere
ko crates/aib-test/src/item.rs 'let file = match cfg!(windows) {' 'let file = match true {' a_strange_name_is_run_like_any_other
# AT131 a round looks at the project for each item
ko crates/aib-test/src/run.rs '        let (state, row) = self.project.one(item, opts, false, on)?;' '        self.project.look_again(); let (state, row) = self.project.one(item, opts, false, on)?;' a_round_looks_once_and_once_more_at_its_end
# AT132 nobody looks again at the end of a round
ko crates/aib-test/src/run.rs 'if used.is_empty() {' 'if true {' a_round_looks_once_and_once_more_at_its_end
# AT133 what comes back at the end of a round is not looked at again
ko crates/aib-test/src/run.rs 'self.used.push((item, level));' 'drop((item, level));' the_end_of_a_round_is_asked_until_nothing_comes_back
# AT134 a project that changed in the round is what it was
ko crates/aib-test/src/run.rs 'let same = was.is_ok() && self.whole() == was;' 'let same = self.whole() == was || true;' a_project_that_changed_in_the_round_is_not_what_it_was
# AT135 what looks like output is thrown away
ko crates/aib-test/src/run.rs '                        self.quiet(&file, kept, was);' '                        if false { self.quiet(&file, kept, was); }' what_is_taken_for_output_is_kept_without_a_word
# AT136 what was heard of late is the test's own
ko crates/aib-test/hook/record.cjs "const SLOW = 20;" "const SLOW = 1e9;" what_is_taken_for_output_is_kept_without_a_word
# AT138 a report is written over somebody's file
ko crates/aib-test/hook/record.cjs "function named(a) { if (typeof a[0] === 'string') write(a[0]); }" "function named() {}" what_is_taken_for_output_is_kept_without_a_word
# AT139 a log another program writes to is told each time
ko crates/aib-test/src/run.rs 'let dim = unseen || w.lent;' 'let dim = unseen;' output_of_what_a_test_starts_is_not_told_each_time
# AT140 what a killed child made is told each time
ko crates/aib-test/src/trace.rs '|| (here && dim)' '|| (here && dim && false)' output_of_what_a_test_starts_is_not_told_each_time
# AT141 what was removed before is not known to have been absent
ko crates/aib-test/src/trace.rs 'let here = nowhere || ' 'let here = (nowhere && false) || ' output_of_what_a_test_starts_is_not_told_each_time
# AT142 what somebody had, moved to where nothing was, is the test's own
ko crates/aib-test/src/trace.rs 'Some((_, made)) => *made,' 'Some(_) => true,' work_that_gets_into_its_own_folder_is_kept
# AT143 a link that is made anew is taken for what it led to
ko crates/aib-test/hook/record.cjs "if (was !== 'other') keptOf.set(a, is);" "if (true) keptOf.set(a, is);" what_is_written_through_a_link_is_kept
# AT144 link/.. is taken as text
ko crates/aib-test/hook/record.cjs "      if (isWin) continue; // there it is text" "      if (true) continue;" what_is_written_through_a_link_is_kept
# AT145 big and small copies go in the order of time alone
ko crates/aib-test/src/run.rs 'SMALL.iter().filter(|s| size > **s).count()' 'SMALL.len()' a_flood_of_output_leaves_the_small_ones
# AT146 what comes back at the end of a round comes back once
ko crates/aib-test/src/run.rs 'self.due.retain(|d| d != item);' 'self.due.clear();' the_end_of_a_round_is_asked_until_nothing_comes_back
# AT147 a handle is written to by its number and nobody looks
ko crates/aib-test/hook/record.cjs "    opened.set(h.fd, w); // its number can be taken and used" "" what_a_person_saves_while_the_test_runs_is_kept
# AT148 a file with a time that was put on it is the test's own
ko crates/aib-test/hook/record.cjs "!!x && !!y && x.every((v, i) => v === y[i])" "!!x && !!y && x[0] === y[0] && x[1] === y[1]" what_a_person_saves_while_the_test_runs_is_kept
# AT149 what is written to goes by its old name
ko crates/aib-test/hook/record.cjs "w.a = w.at = to + w.at.slice(from.length);" "w.at;" what_a_person_saves_while_the_test_runs_is_kept
# AT150 a copy to a folder outside goes nowhere in the project
ko crates/aib-test/hook/record.cjs "if (!(from || inRoot(top) || top === ROOT) || !exists(top)) return;" "if (!(inRoot(top) || top === ROOT) || !exists(top)) return;" a_copy_that_comes_back_through_a_link_is_looked_after
# AT151 the recorder asks for the URL the test has put there
ko crates/aib-test/hook/record.cjs "  const { URL } = url; // a test can put another in its place" "" a_global_that_is_gone_stops_nothing
# AT152 what was somebody's this very round and is there again is output
ko crates/aib-test/src/run.rs 'let whose = theirs.contains(now);' 'let whose = theirs.contains(now) && false;' what_was_away_on_another_disk_is_still_theirs
# AT153 a Node nobody sees is told each time
ko crates/aib-test/src/run.rs '&& !apart.exists() {' '&& (!apart.exists() || true) {' a_node_that_nobody_sees_is_told_once
# AT154 one more name makes a file somebody's work
ko crates/aib-test/hook/record.cjs "if (w) for (const x of [w, where(a[1])])" "if (false) for (const x of [w, where(a[1])])" output_of_what_a_test_starts_is_not_told_each_time
# AT155 what is no path is a fault of the recorder
ko crates/aib-test/hook/record.cjs "try { return absOf(p, own); } catch { return null; }" "return absOf(p, own);" what_is_no_path_is_no_fault_of_the_recorder
# AT156 a number that is closed says nothing more
ko crates/aib-test/hook/record.cjs "if (it !== is[3] && opened.has(n)) return;" "if (it !== is[3]) return;" output_of_what_a_test_starts_is_not_told_each_time
# AT157 what a program leaves and the test takes away is told each time
ko crates/aib-test/src/run.rs 'let went = (unseen || w.lent) && copy && ' 'let went = (unseen || w.lent) && copy && false && ' output_of_what_a_test_starts_is_not_told_each_time
# AT158 of what there is no copy nothing is said after the second time
ko crates/aib-test/src/run.rs 'let copy = w.kept.is_some() && w.sum().is_some();' 'let copy = (w.kept.is_some() && w.sum().is_some()) || true;' what_there_is_no_copy_of_is_told_each_time
# AT159 a save under one name while the other goes is taken for the test's own
ko crates/aib-test/hook/record.cjs "if (!now || !was || [0, 1, 3].some((i) => now[i] !== was[i])) continue;" "if (!now || !was) continue;" what_a_person_saves_while_the_test_runs_is_kept
# AT160 what is over 256 MB and changed twice goes without a word and without a copy
ko crates/aib-test/src/run.rs '(copy && *h == format!(' '(copy | true && *h == format!(' what_there_is_no_copy_of_is_told_each_time
# AT161 with one name of a file gone the other is taken for somebody's
ko crates/aib-test/hook/record.cjs "if (time() - o.t <= SLOW) last.set(q, now);" "if (time() < 0) last.set(q, now);" a_followed_file_put_back_through_a_link_is_no_red
# AT162 what a program left twice becomes the test's own when it moves
ko crates/aib-test/src/run.rs 'taken(now)) || own(false)' 'taken(now)) || own(true)' what_a_program_left_is_not_the_tests_own_when_it_moves
