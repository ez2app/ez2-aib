# aibd timers

Generated from `crates/aibd/src/timers.rs` (ADR 0005). Do not edit by hand:
run `AIBD_WRITE_TIMERS_DOC=1 cargo test -p aibd timers`.

| Name | Kind | Period | Max lifetime | Purpose |
|---|---|---|---|---|
| `tree.cancel_wait` | operation | 50 ms | 30 s | re-check a signalled process tree until it is gone (ADR 0004 cancel steps) |
| `session.slot_rescan` | operation | 2 s | 30 s | re-check a stopped session whose stop could not show the tree gone, so its slot can come back (a63ab 11-09) |
| `selfcheck.child_wait` | operation | 20 ms | 3 s | wait for the selfcheck tree's child to report it started, before stopping the tree (bb7dc #549) |
| `session.reject_flush` | operation | 60 s | 61 s | when a window of folded spawn rejections closes, write how many were folded (a63ab 11-09 19:23, 1ced7 #593 M1) |
| `selfcheck.leaf_life` | operation | 30 s | 30 s | the self-exec check tree's child stays for the stop to meet, then ends by itself (one wake-up; a9136 11-09) |
| `startup.lock_wait` | operation | 100 ms | 7 s | at start, re-try aibd.lock while a program held before exec may still keep a copy of it (macOS, #614) |
| `thermal_sample` | operation | 5 s | 12 h | sample CPU die temperature and thermal pressure while aibd's own processes run; begun again at 12 h without a gap (ADR 0005 §1 exception, R1) |
| `alive.due_wait` | operation | 60 s | 24 h | only while a down seat waits for its alert threshold: wake at the earliest due time, report, stop (A11 T46, 2240e 11-13) |
| `drive.wake` | resident | 600 s | — | only with AIBD_DRIVE_WAKE=1: run aib-drive event tick --by aibd, the 10-minute floor under aib-drive's event wakes (S79 A2, 7b81e 11-15) |
| `drive.wake_child_wait` | operation | 200 ms | 61 s | only during a drive wake: re-check aib-drive event tick until it exits, kill it at 60 s so a hung child cannot stop the floor (S79 A2 L1, 7b81e 11-15) |
| `drive.refresh` | resident | 300 s | — | only with AIBD_DRIVE_WAKE=1: run aib-drive refresh --auto, which scans only when the cache and the last try are 20 minutes old and GitHub has 1500 calls left (S79 B3-1, a9136 11-15) |
| `drive.refresh_child_wait` | operation | 1 s | 1860 s | only during a drive refresh: re-check aib-drive refresh --auto until it exits, kill it at 31 min (its own scan limit is 30) so a hung scan cannot stop the refresh (S79 B3-1, a9136 11-15) |
| `drive.act_child_wait` | operation | 1 s | 181 s | only during a drive wake: re-check aib-drive act --auto (next, seat facts, one act round; every act switch off = a dry run) until it exits, kill it at 180 s so a hung round cannot stop the floor (519d0 11-15, 56cda) |
| `drive.act_out_wait` | operation | 1 s | 5 s | only after a drive act round aibd reads ends: re-check that its stdout is read to the end, give up at 5 s so a grandchild holding the pipe cannot hold the round; what was read by then is kept (S79-rust 3b, a9136 11-21) |
| `seat_input.write_wait` | operation | 5 s | 5 s | only while a typed text is written to a seat's stdin: wait for the write, answer 202 delivery pending at 5 s (S89-input L1, 5d33a / 0eed7; M1 on 29e68425) |
| `hosts.probe_wait` | operation | 200 ms | 16 s | only during GET /api/v1/hosts: re-check each machine ssh (connect timeout 5 s) until it exits, kill it at 15 s so a hung machine cannot hold the answer; one round a minute at most (N-workspace wave 3, a9136 11-18) |
| `account.key_login` | operation | 200 ms | 61 s | only while acct_add logs an API key in (codex login --with-api-key, key on stdin): re-check the child until it exits, kill it at 60 s and delete the new account folder (6770f account-relay N2) |
| `gh.view_wait` | operation | 200 ms | 20 s | only during a trusted seat's gh_view act: re-check the one gh read until it exits, kill it at 20 s so a hung gh cannot hold the answer (DESIGN-trusted-g1g4 §1, 7b81e 11-20) |
| `host.exec_wait` | operation | 200 ms | 600 s | only while a host seat's host_exec runs: re-check the one ssh run until it exits, kill its group at the seat's time (at most 600 s), when the host is taken back or the seat closes (B3 slice 4, c2f0b 11-28). On Windows a stopped run then waits, outside this timer and on the calling thread, at most 5 s more for its Job to be empty (`TREE_GONE_S`, 3e53b REVIEW-hostwin4 N3) |
| `repo.push_wait` | operation | 200 ms | 120 s | only during a page's repo_push act: re-check the one git call or leak scan until it exits, kill its group at 120 s so a hung remote cannot hold the answer (DESIGN-repo-push-g2, 7b81e 11-20) |
| `preview.port_wait` | operation | 100 ms | 20 s | only while the page turns the preview on: re-read the preview build's run/aibd.json until it names its port, give up (and stop it) at 20 s (SPEC §20, a9136 11-18) |
| `preview.stop_wait` | operation | 100 ms | 10 s | only while the preview is stopped: re-check the preview build after TERM until it has ended, kill it at 10 s (SPEC §20, a9136 11-18) |
| `preview.handoff_wait` | operation | 5 s | 300 s | only during aibd ctl preview swap while seats run in the preview: ask the preview every 5 s which seats wrote their handoff, swap anyway at 300 s and name the rest (PREREAD-previewswap, a9136 11-21) |
| `provider.login_url_wait` | operation | 200 ms | 20 s | only while a page's provider_relogin starts the login program: look for the address it prints, kill its group at 20 s (DESIGN-relogin-card r2, a9136 11-21) |
| `provider.login_wait` | operation | 500 ms | 600 s | only while a login round runs: look whether the login program ended, kill its group at 10 min (DESIGN-relogin-card r2, a9136 11-21) |
| `provider.login_status_wait` | operation | 200 ms | 20 s | only after a login round's program ended: run its status once, kill it at 20 s (DESIGN-relogin-card r2, a9136 11-21) |
| `provider.codesign_wait` | operation | 100 ms | 30 s | one macOS codesign of a provider's program or of an aibd build; at 30 s its group is killed and reaped (DECISION-guide-nonblocking-ebab8-1128 §二 2; ebab8 11-28 10:37) |
| `disk.snapshot_count_wait` | operation | 100 ms | 10 s | only during a clean_scan on macOS: re-check the one /usr/bin/tmutil listlocalsnapshots / (empty environment) until it exits, kill it at 10 s; only the count is kept (3e53b PRE-READ-diskclean-dev-big N1, 6770f 11-28) |
| `provider.fetch_wait` | operation | 500 ms | 1800 s | only while a provider program downloads: look whether curl ended and how many bytes it wrote, kill it on cancel or at 30 min (IFACE-provider-lifecycle §3.1, L1c 6770f 11-26) |
| `dm.mirror` | resident | 60 s | — | only with dm_mirror true in <data>/bridge.json: read the 1.x mail ledger files changed since the last pass into the message library (new live letters, status moves), read only (N-web-dmbridge, 7ebca 11-19) |
| `seat.tick` | resident | 60 s | — | only while <data>/seat_ticks.json lists a seat: type each listed seat its sentence when its period (5 min to 1 day) has passed, between turns only (ORDER-webonly-today 7, a9136 11-20) |
| `account.relay` | resident | 30 s | — | only while the account-relay plugin is on and a seat waits at its limit: relay each waiting seat whose handoff reads back, not in a turn, at most once in ten minutes (6770f IFACE-account-relay r1) |
| `receipt.poll` | resident | 30 s | — | only while a receipt run waits for its owner or runs (<data>/receipt_runs.json): ask the runner for each one's .out and read it, stop when none is under way (N-webonly 4, 7ebca 11-20) |
| `receipt.owner_wait` | operation | 1 s | 130 s | only while one receipt's fingerprint card is out: re-read the ticket until the owner answers, give up when the ticket has ended (N-webonly 4, b4297 11-21) |
| `receipt.link_wait` | operation | 200 ms | 900 s | only while aibd says one line to a pinned test machine (a receipt's bundle, a read, a cancel): re-check its ssh until it ends, stop it at the line's own limit (N-webonly 4, b4297 11-21) |
| `ez2_host.wait` | operation | 200 ms | 40 s | only while one Ez2 host card's read-only action runs: re-check its ssh until it ends, stop it at 40 s (IFACE-ez2-host-card, c2f0b 11-30) |
| `site_seat.wait` | operation | 200 ms | 300 s | only while one site_* line runs on the host's entry: re-check its ssh until it ends, stop it at the line's limit (40 s a read, 300 s a push) |
| `site_seat.owner` | operation | 500 ms | 120 s | only while a site push / undo waits for the owner's push window: re-check aibd's window list until one is open for that seat and site, or 120 s (DESIGN-jn-siteseat r2) |
| `site_apply.turn_wait` | operation | 1 s | 5 s | only while a site apply's gate call was refused for its 1 s turn (ez2_too_fast, nothing sent): wait 1.1 s and ask again, at most 3 times, stop at 5 s (f163c L1, 08de5 12-02) |
| `test_host.wait` | operation | 200 ms | 60 s | only while the page adds or takes away a test machine: re-check the one ssh (the fixed read / write / removal through the owner's login, or one status through aibd's key) until it ends, stop it at 60 s (DESIGN-add-test-host, b4297 11-21) |
| `mail.nudge_recheck` | operation | 180 s | 181 s | only while a seat has an open message not yet due: wait until the earliest comes due, then look at the seat once more (an idle seat has no turn end to do it; DESIGN-drive-d3-wake, 7ebca 11-21) |
| `time_saved.wait` | operation | 50 ms | 10 s | only during a page's time_saved act: re-check the one aib-skipstop read until it exits, end it at 10 s so a hung plugin cannot hold the answer (PLAN-skipstop-master F2, c5d88 11-23) |
| `clean.patrol` | resident | 600 s | — | only while the disk-clean plugin is on: looks every 10 minutes, and once 6 hours have passed since the last patrol (state/disk-clean/patrol.json) writes to the clean log what its scan would clean and why the rest was left, the same scan the page asks; lists only, moves and deletes nothing (DESIGN-cleanlog r1, 6770f 11-28) |
