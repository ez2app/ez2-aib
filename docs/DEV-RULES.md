[English](DEV-RULES.md) | [繁體中文](DEV-RULES.zh-TW.md)

# AIB development rules

One page with the rules that apply to every change in this repository. Each rule says who enforces it:

- 🔒 **machine** — the build fails, a check turns red, or GitHub refuses the merge. The check is named.
- 👀 **review** — a reviewer has to catch it. Reviews cite rule numbers (for example "R12 checked").

Rule numbers are fixed. New rules are appended; a rule that no longer applies is marked *retired*, never
renumbered. Changes to this file go through a pull request and review; changes to the security section (R24–R34),
to R35, to R38–R42, to R46–R50, to R54 and to section 7 of the chat layout guide also need a security review. A new ADR or a new maintainer decision is added here in the same pull request.

## 1. Languages and tools

- **R1** 🔒 **Rust only; no new Python.** Adding or changing `*.py`, `*.pyw` or `*.pyi` is refused by
  `aib-xtask no-new-python` (workflow step "no new Python"). Existing Python tests and tools may only be deleted: changing
  one is refused unless an approved path + blob line is first merged into
  [`docs/policy/python-exceptions.txt`](policy/python-exceptions.txt). Each is deleted once rewritten in Rust. Web pages (HTML / JS / CSS) are not affected.
- **R2** 🔒 (Rust) / 👀 (web pages) **No home-made waiting.** In Rust every sleep, interval or timeout goes through
  `aibd::timers` with a name, a period and a lifetime; `clippy.toml` `disallowed-methods` refuses the raw calls and
  the registry must match [`docs/perf/timers.md`](perf/timers.md) (an aibd test). Web pages must not poll on a timer either
  (ADR 0005, ADR 0006); there is no machine check for page JS yet, so reviewers check it.
- **R3** 👀 **aibd starts external programs only from the list** in
  [`docs/policy/aibd-spawn-allow.tsv`](policy/aibd-spawn-allow.tsv) (file, count, reason). The checker
  `aib-xtask aibd-spawn` exists but does not run in CI yet, so reviewers run it.

## 2. Merging and releases

- **R4** 🔒 (`main`) / 👀 (other branches) **Changes reach `main` only through a pull request.** No direct pushes, no
  force pushes (on `main`, nor on any branch already pushed: catch up with merge, not rebase), no deleting
  `main`, and no bypassing the ruleset (no admin merge).
- **R5** 🔒 **Every required check in the `main` ruleset must pass.** The list lives in GitHub, not here; read it with
  `gh api repos/ez2app/ez2-aib/rulesets`. A check that is not required is still read when it is red.
- **R6** 👀 **Merge the reviewed commit** (`gh pr merge --match-head-commit <sha>`), then confirm that `main` has the
  reviewed content.
- **R7** 👀 **Releases:** merge → `main` green again → release notes → review → tag. The run ids in the notes match
  the tagged commit. If a required check is red twice in a row, the release waits; nobody edits a test to make it
  pass.
- **R8** 👀 **Authors do not review or merge their own change.**

## 3. Architecture (ADR 0001–0009)

- **R9** 2.0 and 1.x live side by side and never write each other's data. (ADR 0001)
- **R10** One write path into the database. (ADR 0002)
- **R11** Commands go over REST with an idempotency key; events go over the stream with one global cursor.
  **Credentials never go in a URL.** (ADR 0003, ADR 0006)
- **R12** Stopping processes: stop only your own; confirm identity before sending a signal, and send nothing when
  identity cannot be confirmed. (ADR 0004, ADR 0008)
- **R13** **Idle costs almost nothing:** event-first, no polling; every timer is registered, bounded and stops by
  itself. (ADR 0005)
- **R14** Built-in pages live in `apps/web/dist` and are compiled into aibd. Pages in the user's web folder are a
  separate, lower-trust path that uses only the public `/api/v1`; that API only grows (no renames, no removals);
  pages read `capabilities` and survive values they do not know. (ADR 0009)
- **R15** In the browser: redraw only on change, one stream per account, do less when the tab is hidden. (ADR 0006)
- **R16** 🔒 (macOS, Windows) / 👀 (Linux) **Every program runs on macOS and Windows and stays Linux-compatible.**
  macOS and Windows are required checks (`rust (macos-latest)`, `rust (windows-latest)`); terminals use PTY / ConPTY
  (ADR 0007). Platform code sits behind `cfg` with all three branches; nothing is Mac-only by accident. The host side
  runs on Linux; a workspace build on Linux is not a required check yet.

## 4. How work is done (👀)

- **R17** Every change is reviewed. Anything touching sign-in, credentials, permissions, outbound connections or
  personal data also gets a security review; until then the security claim is marked *unverified*.
- **R18** **Tests and knives.** Every guard has a test and a knife (a mutation that must turn the test red):
  - the knife is red on the assertion it names, not on something else;
  - the test data sits on both sides of the rule;
  - the mutant compiles under `-D warnings`;
  - each round includes one comment-only control knife that must stay green;
  - read the knife cell line by line for `MISSES` / `not_run`; the exit code alone is not enough.
- **R19** **Verified means opened for real** through the entry a user can actually reach: a page is opened in a
  browser and captured, a command is run. "Not verified" is not green; say what was not verified (Windows, Safari…).
  Unverified Windows behaviour is labelled `not_yet_windows_verified`.
- **R20** A workaround is not a fix: a failure that was patched by hand is fixed at the root so it does not come back.
- **R21** Hand-off notes end with three lines: what was actually run, what was only read, and the macOS / Windows
  difference.

## 5. What users see (👀)

- **R22** Every user-facing string exists in English, Traditional Chinese, Japanese and Korean; nothing is hard-coded
  in one language. See `aib/i18n` and [`docs/i18n/GLOSSARY-aib2.json`](i18n/GLOSSARY-aib2.json).
- **R23** Screens use product names, never internal codes or program names.

## 6. Security (changes need a security review)

- **R24** A guard counts only if it is one of:
  - the person's own confirmation in an OS window (Touch ID, login password, Windows Hello);
  - a comparison the person sees and makes (the content shown in that window);
  - a cryptographic signature;
  - a check on another machine or under another OS user (for example root on the host);
  - an OS permission.

  Files, counters, hashes, environment variables and flags owned by the same user as the AI agents are not guards,
  and nothing may use them to let something through (no "allow" flag or environment variable). A check inside the
  local daemon guards only calls that go through its API; it does not stop the same user editing its files.
- **R25** Every guard fails closed: unreadable or malformed input means refuse. Cancel, timeout, a confirmation
  window that cannot be shown and an unsupported platform all count as failure. Never fall back to a weaker method,
  and never truncate the text shown (the cut part may be the warning).
- **R26** Every guard has its own knife; a knife whose `--list` matches 0 tests is a false pass. A change that loosens
  a check needs knives in both directions: one that catches it becoming stricter again, one that catches it letting
  too much through.
- **R27** Tests never touch real hosts, real accounts or real customer data: they set `EZ2_AIB_STATE_ROOT`, use
  stand-ins instead of real confirmation windows, and never read or write the real `~/.ez2-aib`.
- **R28** Keys, host names, real IP addresses and customer domains never enter the repository, logs or release notes.
  A leak scan runs before every release.
- **R29** The local API binds only to `127.0.0.1`; tokens never go in URLs or logs; CORS is not widened.
  Request bodies with unknown keys are refused; dispatch by action has no catch-all arm (`_ =>`).
- **R30** Untrusted content (customer site code) runs in a container as the site user, never as root. Root never
  writes into, or follows links in, a folder a lower-privileged user can write. Untrusted data is never
  unserialized into objects (PHP `unserialize` only with `allowed_classes => false`).
- **R31** Pull requests from forks never run on self-hosted runners. "Allow GitHub Actions to approve pull requests"
  stays off.
- **R32** Personal data (photos, names, drafts) stays on the user's machine: not in logs, not sent out, unless a
  security review approved that path.
- **R33** Changes to a running daemon or a host go through a reviewed, signed change script that the person runs and
  confirms; AI agents never run it. Agents never use the person's ssh-agent or private keys. Before connecting to
  any ssh alias, resolve the real host with `ssh -G`. Reviewers recompute hashes, fingerprints and parameters from
  the files themselves instead of trusting the numbers in the request.
- **R34** Never run git in a folder an AI agent can write when the git process has more rights than the agent (git
  config and hooks in that folder can run code).

## 7. Planned machine checks

These are 👀 today and are being turned into 🔒, in this order:

1. Knife cells turn red on any `MISSES` / `not_run`; knife scripts run with `set -euo pipefail`; control knife (R18).
2. A registry for page JS timers; a `setInterval` / looping `setTimeout` outside it is red (R2).
3. Added lines are scanned for host codes, IP literals and key patterns, with a registered exception list (R28).
4. `aib-xtask aibd-spawn` runs in CI (R3).
5. A Linux workspace build and test joins the required checks (R16).
6. Plan against source: the knife engine's run and merge list the knives of that commit themselves and compare each one (R38).
7. No crate the main program depends on has a build script; an exception is registered with its reason (R42).
8. The knife engine stops by itself: a knife that does not bite, tests in a row that did not run, too little space (R41).
9. A knife with glued words, without `--lib` / `--bin` / `--test`, or with no such test is red before the run (R38, R42).
10. Receipt checking and the machine environment check become commands (R36, R40).

## 8. Swapping the build on the maintainer's own Mac

- **R35** 👀 **Putting a new build on the maintainer's own Mac is held back only by the 12 items below** (the
  maintainer's decision, 2026-12-19). They cover nothing else: a public GitHub release follows R4–R8 and R18, **and in
  addition** the final commit gets a full knife run over the whole repository and the full test suite on two machines.
  **The full knife run over the repository and the full suite on a second machine are required only for a public GitHub
  release; a local swap follows item 9.**
  "Fast release" and the "skip knives locally" setting are separate and **neither is in force yet**: do not treat
  them as permission to review less. Like R24–R34, changing this rule also needs a security review.
  Here "the person" is the user of that Mac; a "seat" is one AI agent's place in AIB, and "the coordinator" is the
  seat that arranges the swap. The "swap sheet" is the script that does the swap, run only after the person's
  fingerprint. The fixed words it prints: `SWAP-OK` = swapped and read back, `SEATS n/n` = how many seats came back,
  `MUST-DO` = what a person still has to do. Its "walk shell" runs the whole sheet against a made-up environment and
  touches nothing real; the "host card book" is AIB's list of hosts.

  Required (one missing = the sheet is not sent):

  1. **Preview first.** The new build goes into AIB's built-in preview first; the coordinator clicks through it and
     takes screenshots; the person has looked and said it can be swapped in.
  2. **The same file.** The one previewed, the one on the build receipt, the one opened on the test machine and the one
     swapped in have the same sha256 (and CDHash); the receipt lists the four values side by side, and one that
     differs means the sheet is not sent. Builds are made on a test machine, not on this Mac.
  3. **That file opens, and an old seat comes back.** On a test machine, open a seat with the **old** build and say one
     thing → swap in the new build → the same seat comes back and what was said is still in its conversation; then
     open a new seat and send one message. A fake AI may be used; the receipt says which provider is fake (that cell
     shows only that the record is picked up, and is not written as "the AI remembers"). **A build that touches
     sign-in, accounts, seat start parameters or the sandbox: the message with a real account is sent during the
     preview.**
  4. **It can be undone.** The old executable is kept as a prev file and the databases are backed up first. **For every
     swap (one with no table change too), walk it once on a test machine**: swap in the new build → use it (open a
     seat, send a message) → roll back → the old build opens and the same seat comes back, **and the message sent
     under the new build is still in its conversation** (this shows whether the old build can read what the new one
     wrote). The first time, measure how long it takes. The new build also rewrites files outside the tables, and
     nothing checks today whether the old build can read them. The swap sheet itself checks the rollback script's path
     and hash (constants in the sheet; the file is there, its hash matches, the file names inside it are the sheet's;
     the line people are told to paste is printed from the same constant).
     **When this build touches the tables, there are two ways back:**
     - **Additive only** (the maintainer's decision, 2026-12-19; asked "when going back after using
       it for a while, may we put back only the programs and keep the new conversations?", the answer was "all as
       recommended", and the recommendation was yes): every old table and old index is exactly the same, and the
       only new things are new tables and their own indexes. **The upgrade must not rewrite or delete rows already in an
       old table either; a build that rewrites one on purpose is not additive and goes under "anything else".** Rolling
       back may then put back only the three programs and leave the databases: messages and settings from
       after the swap are kept, and the new tables stay where they are, unused by the old build. All six of these are
       needed; with one missing, the other way applies:
       1. The version numbers of the four databases are the same before and after.
       2. The structure was compared like this: the released old build makes the databases and there is data in them, then
          the final commit opens them, and before and after are compared (never an empty database): nothing gone, nothing
          changed; no new table has a foreign key or is a virtual table; no new trigger or view; no new index on an old
          table; the same `journal_mode`; no `*.sqlite` file more or fewer.
       3. The swap sheet compares it again after the swap. If it does not match, the sheet rolls back on the spot and
          restores the databases from the backup made before the swap. Only while the sheet is still running; once it has
          ended, nothing restores the databases by itself.
       4. A there-and-back receipt on the final commit: on a test machine, swap in the new build, **really use what is new
          in it**, roll back with the rollback script that goes with the swap (only the filled-in values differ), then
          open the **same** databases with the old build; it lists the seats and conversations, the message sent under the
          new build is there, and `integrity_check` is ok for all four. Then swap in the new build once more: it opens, and
          does not do a pile of overdue things at once. Starting it and rolling back is not enough. Comparing the structure
          cannot show that the new build wrote a value into an old table that the old build does not know, so this one is
          never skipped.
          - The receipt lists, item by item, every new thing in this build that writes data: the table it writes to, how
            many rows it wrote (0 rows = not used = this one is missing), and whether aibd itself wrote them or they were
            put in by hand.
          - From the diff of the final commit, list every value the new build writes into an old table that was never there
            before (a new state, a new kind, a new field); each has at least one row, and the old build has read each one.
            If the old build refuses to read it, crashes, or reads a permission as wider, it goes under "anything else".
          - After rolling back, a message already delivered under the new build is not sent again, and an action already
            done is not done again.
       5. The rollback script says `DB_RESTORE=no`, and the swap sheet checks that this agrees with the kind written
          in the receipt of R35 item 5 (not changed / additive only / anything else).
       6. The backup is still made first and still kept; its folder has a hash file, and the swap sheet has checked it.
     - **Anything else** (an old table changed, a version number moved, or it cannot be told): the rollback restores the
       databases too, and that part is written and walked to the end once on a test machine; otherwise the sheet is not
       sent. (As of 2026-12-19 that part is not written, and the old build refuses to open an upgraded database, so such
       a build has no way back.)
  5. **A table upgrade loses nothing** (builds that change a table, additive ones too; if none changed, say so and
     attach `diff --stat`). The receipt says which of the three it is: not changed / additive only / anything else.
     Measure it there and then; the existing tests do not cover it (none compares table by table). On a test machine,
     use the old build in a test folder: open a seat, create a project, do a few things → copy the database files →
     open them with the new build → **measure every `*.sqlite` file**: compare the row count of every old table listed
     in `sqlite_master`, and for tables not rewritten on purpose also the hash of the whole content. One row fewer
     stops the swap. **For an additive-only build every old table is compared by the hash of its whole content, with no
     exemption for tables rewritten on purpose; tables written at every ordinary start are listed by name with what was
     added or changed.** The receipt lists the table names; tables with 0 rows are listed apart (they prove nothing);
     **a table this build changes may not have 0 rows** (if it has, make data first, then measure).
  6. **The swap sheet itself** comes from the generator, has `aib-signlint` at 0 left and was read by a security
     reviewer; once the final file exists, not one character changes; the SWAP-OK line stays as it is. If any line of
     the sheet or the rollback script differs **other than filled-in values**, walk the changed cells in the sheet's
     walk shell, plus the cell "rolled back to the end". Before it is sent, the coordinator checks by hand: hashes,
     free space, no other swap running, 0 test browsers, the host card book.
  7. **Seats are not closed.** They come back by themselves after the swap; the sheet prints `SEATS n/n`.
  8. **Only the person gives the fingerprint**; they are told the 16 characters of the fingerprint window beforehand.
  9. **Tests and knives (local):**
     - (R39 is the only way to run fewer knives.)
     - the main program changed ⇒ the full test suite on the final commit, **one machine, one run** (in the environment
       set for knife runs), plus all of the main program's knives;
     - another crate changed ⇒ that crate and those that use it; a shared base crate or `Cargo.lock` changed ⇒
       everything;
     - only pages changed ⇒ the page tests, cargo `page_static` and all page knives;
     - if the class cannot be told, it counts as security (everything runs);
     - once the "skip knives locally" setting is built and in force: the classes the person has switched on there skip
       **only the knives and the wait for review** (they run every night in the background); **the full test suite and
       every other item of this list still hold**. The setting as read when the sheet is sent counts; unreadable,
       broken or of an unknown version ⇒ all off. "Cannot be told" means the same in both places: security,
       everything runs. Classes not switched on follow the lines above.

  Required after the swap:

  10. The version and the hash match; each seat answers "up to what time it remembers".
  11. **With real accounts, open one new Claude seat and one new Codex seat and send each a message** (the person
      clicks on the page; the sheet ends with one MUST-DO line per provider and "N not done"). If it does not work ⇒
      tell the person, who **decides whether to roll back**; if one works and the other does not ⇒ say which, do not
      use that one for now, and the person still decides. Until it is done the receipt says "not verified"; an old
      seat that came back does not stand in for it.
  12. The swap receipt: the SWAP-OK line as printed, SEATS, the hashes of the rollback files, what was not done.

  No longer required for a local swap (public releases only): a knife run over the **whole repository** on the final
  commit, spot re-checks and make-up runs; the second machine for the full suite and the same-git-version cell; two
  rounds of summaries from every seat before the swap (instead: every seat keeps its promise list, the things it said
  it would do later, as usual, and the coordinator sends one notice before the swap).

  The note sent with the sheet says plainly which knives did not run on this commit and which items came in through
  the setting or a fast release (the list is generated, not typed), and what is known to be unverified (Windows,
  Linux, Safari, the other three languages). For a build that changes a table it also says: if additive only, rolling
  back puts back the programs and keeps the data; otherwise it restores the databases too, and what was added after the
  swap (messages, settings) is lost.

## 9. Test machines, knife runs and saving time (R36–R45; drawn up from the maintainer's instructions of 2026-12-19)

For every build, test run and knife run on a test machine. The **four time-saving plugins**, in order: ① triage (which
knives run first) → ② quick sweep (find what will fail before the run) → ③ shadow resume (go on after a stop, share
checks) → ④ multi-machine (split over machines). Steps and commands are in the skill `ez2-timesave-four`; this section
holds only the rules. Where the two differ, the stricter one holds, and the coordinator is told. Saving time never means
that a knife that must run does not; R39 is the only way to run fewer. (The "skip knives locally" setting of R35 item 9
is not in force; the day it is, this sentence changes with it.)

- **R36** 👀 **Roll call and environment first, then run.**
  - Ask every registered test machine there and then, before each start; older than 2 minutes means ask again. For
    each machine write "used" or "why not", and the reason is something that was looked up.
  - A difference is brought into line first. Tools go only into the seat's own folder; system tools and system updates
    are left alone.
  - Only what can change a result holds a machine back: another Rust version, commit, tree or knife engine ⇒ not used
    this time. What matters to some knives only (git version, desktop sign-in, platform, space) ⇒ those knives go to
    another machine and the rest run. Everything else is only noted.
  - A customer's host, or a host that serves customers or the public, is never a test machine. Nothing is built on the
    maintainer's own Mac.
- **R37** 👀 **Everything done on a machine is on record.** Take a lease before doing anything (read-only looks
  excepted) and say which round, which part, how many knives and why; release it when done, and clean up only what you
  made. The record has the same form on every machine: start and end, kind, who, what, result, how long. What cannot
  be read is "unknown", never 0. A platform without this record does not run by itself. No host names in public files
  or receipts (R28).
- **R38** 👀 **Before a run, the plan is checked against the source.** Plans, ledgers and result sheets are files an AI
  can write; they are not evidence.
  - Another seat lists the knives again from **the git content of that commit**, reading them in a different way from
    the engine, and compares each one: file, old text, new text, command, the test that must turn red, platform. It
    prints how many the repository has, how many are planned and which are missing. Each difference gets a reason, and
    the run starts only when the second seat accepts it; what could not be compared counts as "not checked".
  - Find the ones that cannot run: words of a command glued together, no such test, a test built for another platform
    only. A knife taken out of a machine's plan is listed as "not run" with the platform that still has to run it; it
    never drops out of the total.
- **R39** 👀 **Running fewer knives needs two things: the maintainer's word for this time, and conditions a security
  review wrote for this time.** Those of an earlier time do not count; with one missing, everything runs first. Where
  R35 item 9 says all knives run, this is the only way to run fewer. (R39 and R40 apply from 0.2.0-preview.25 on; the
  swap of preview.24 on the maintainer's own Mac goes by its own file of conditions, which holds only for the commit
  it names. A public release, of any version, leaves out no knife.)
  - The conditions are a file that names one commit. Another commit, a changed product file, a knife missing from the
    list, a listed knife that did not run, or the maintainer taking the word back ⇒ void, write it again. The
    maintainer's word is copied as it was said, with the time; when a seat passes it on, the file says so.
  - **Only for a swap on the maintainer's own Mac.** Not for a public release, and not for putting the program on any
    host. A knife that can run on one platform only must have bitten there before this build is used there.
  - The range comes from git, never picked by hand. Always first: a knife that is new or whose text changed; a change
    in the product file it edits, the test it runs, or a shared test file or data file that test reads; no result yet,
    the last one was not a bite, the result is older than 30 days, or the engine or toolchain changed;
    `knife-affected` says it must run, or fails; the "always heavy" list of the security review. If it cannot be
    worked out ⇒ first. For the main program `knife-affected` answers "all" for now; until it has been reviewed, the
    conditions of this time say how the range is worked out instead. Nothing written means everything runs. The skill
    and the security review's list hold the details; they may add to this, never take away.
  - For knives with no result, the conditions of this time may let through those whose product file, test and shared
    files did not change, giving their number; each is then run once when a machine is idle and does not hold up this
    swap. Swaps, full suites and other seats' work go first.
  - A change to the triage rules, the always-heavy list, the knife engine, the receipt tools, the swap scripts, the
    sandbox and its list of unreadable paths, or the path that sends text and slash commands to a seat ⇒ everything
    runs first, except a class for which the security review writes down which check stands in for it this time.
    Nothing written means everything runs.
  - Another seat works out the "not this time" pile again, and 30 knives from it, drawn in proportion to their kinds,
    really run (if knives without a result were let through, the 30 come from those); one that does not bite moves the
    whole pile to "first". The receipt says which pile the 30 came from, and that this only shows, with 95%
    confidence, that fewer than about one in ten of that pile are bad.
  - **The run for a public release leaves out no knife.** The full test suite and clippy are never left out of any
    swap.
- **R40** 👀 **Only lines the engine printed, and its ledger, are results.** The ledger is a record, not a defence; it
  is believed because another seat lists the knives again from the source (R38) and runs 3 of them on another machine.
  - Any knife that did not bite, did not run, timed out or is broken ⇒ the round is not evidence for a merge or a
    swap, except for knives a security review lists one by one, by number, where the maintainer can see it. For each:
    why it did not bite, which knife or check still guards the same thing (that knife bit on this commit), and the
    version that fixes it. It holds for this commit only and never for a public release, and whoever writes the
    receipt cannot list their own. A knife that did not run, timed out or is broken is repaired and run again, not
    excepted; one that can run only on another platform follows R39.
  - No running it again to see whether it passes. It runs again once the cause is found and fixed, and both results
    stay in the receipt.
  - The receipt says: commit and tree, knives and seconds per machine, what did not bite, **what did not really run on
    this commit**, the state of the three platforms, engine and toolchain versions. Rows taken from an earlier run
    (`reused`) save time; they are not evidence.
  - The receiver works the result out again and accepts only exit code 0; another seat runs 3 of the knives again on
    another machine, and one difference sends the whole receipt back.
  - A knife on a product file found not to bite after a swap ⇒ the maintainer is told the same day, and a rollback is
    weighed.
- **R41** 👀 **Stop when it should stop, and be able to go on.** One knife that does not bite, 3 different tests in a
  row that did not run, or less space than the plan's limit ⇒ stop between two knives and find the cause first. While
  a knife of the last plan did not bite and the security review has not judged it, that machine starts no further
  plan; after a stop for knives that did not run, or for space, the cause is written down first. The seat that ran it
  cannot be the judge. A round goes on only with the same tree, on the same machine, within 14 days. A full suite, a
  browser walk and knives never share a machine at the same time. Progress comes from events, not from asking again
  and again; within 10 minutes of a start, look once that it really runs, and do not say "still running" without
  having looked.
- **R42** 👀 **No wasted work.**
  - A knife's command names the one test it must turn red, in full, and says `--lib`, `--bin` or `--test`. An old
    knife whose command changed runs again until it bites.
  - One plan per machine, in one run. Two exceptions: page knives that need no build are a part of their own and go
    first, and idle-time runs go part by part. The whole test suite is not run by hand ahead of the knives: the
    engine's baseline is out of date after 10 minutes and runs again anyway. The checks before a run are made once per
    commit and tool version.
  - A build folder is not shared between commits, trees or seats, and one that held knives is not kept for the next
    part: when file times are older, cargo takes the old output as current and the program of the last knife runs.
    Keeping one has to wait until the engine does it and that has been reviewed.
  - **No crate of ours that the main program depends on may have a build script** (`build.rs`); an exception is
    registered with its reason. The worst are one that watches a path that does not exist (it runs every time) and one
    that watches all of `crates/` or the git index (it runs on any change, and every knife on the main program changes
    `crates/`). A version stamp lives in the package of the small program that needs it. (As of 2026-12-19
    `aib-cireuse` breaks this: in a tree with `.git` the main program is compiled again on every cargo call; to be
    fixed in the next version.)
- **R43** 👀 **Save power** (how R2, R13 and R15 are met). Every design has an "energy" section: what it costs idle and
  busy, and how it stops; the hand-in gives measured numbers, or says "not measured". Read on opening, stop on
  closing; nothing to do ⇒ 0 connections. One connection per machine fetches everything. Animation stops after 20
  seconds without a person's action, and does not play when the system asks for reduced motion. A machine on battery,
  in low-power mode or running hot runs no idle-time knives.
- **R44** 👀 **Time saved is reported as it is.** "Saved", "stopped early", "known earlier" and "saved, not measured"
  are kept apart and never added up; a knife counts for one plugin only. An estimate is marked as one, replaced the
  day it is measured, and the maintainer is told. No saving, or a slower run, is reported too, with the reason.
  Switched on is not the same as saved.
- **R45** 👀 **A step that is steady by hand becomes Rust.** The same step gives the same result 3 rounds running ⇒ one
  page of rules ⇒ two design reviews ⇒ code with tests and knives, the three platforms reported apart ⇒ the hand-made
  step goes. A program that makes fewer knives run also needs: a replay of at least 10 real cases that did not bite,
  knives in both directions, a security review and the maintainer's word. A script used once and thrown away does not
  enter the repository (R1).

## 10. Learned this round (R46–R55, from the maintainer's words on the evening of 2026-12-19 and a vote of six seats)

Votes and reasons: the council's conclusion (2026-12-19, 19 items). Where it says "not built yet", there is no
program for it; follow the rule by hand until there is. What is not here (trying page knives on a shared page, asking
a machine's owner to make room, clearing the lists at every swap and the like) is work to do, not a rule, and is in
the conclusion. Reusing an expanded result is **not done for now**; it is measured first.

- **R46** 👀 **What did not really run did not bite.**
  - A knife the engine printed nothing about is "did not run" (`NOT-RUN`), and so is one with only its seed row. This
    also holds when an earlier result is reused, and there is no switch to make an exception.
  - A test skipped because a tool is missing, a version is too old or the platform does not fit ⇒ "did not run". It is
    not green, and not "did not bite" either.
  - Red in a test other than the named one ⇒ recorded apart as "wrong one red"; it does not count as a bite. A comment
    may list a group of tests that may turn red first; it may not say "any of them".
  - An assertion without a code gets one first. A fixed clock may only be passed in from a test; the product gains no
    switch that can change the time.
  - The ledger notes the file, the line and the reason of the red. This is for people to read and compare and never
    changes a verdict. Pages for people list "did not run" apart, not inside "done".
- **R47** 👀 **Before a full round of knives starts, all of this is there.**
  - Every review point is settled and the commit will not change again. The run sheet carries the hashes of both review
    files; the conclusion line of each is a pass with no M open, and each names the same commit as the run sheet. To
    know early whether a knife is right, try one knife of the same function first, at the very front of the same run;
    it is not a result.
  - Check the total by knife number: planned + listed as not run = all of them; one missing ⇒ no result comes out.
    **This only finds what is missing; it may not be used to decide which knives not to run.** Running fewer follows R39.
  - Each machine first runs one knife known to bite and one known to stay green; neither is a result. If one is wrong,
    this machine does not go on.
  - The run checks itself first: lowered priority, no login session, or extra environment variables ⇒ this whole
    machine does not start. That is stricter than R36, whose "use another machine" is for a sound environment that
    only some knives do not fit (not built yet; looked at by hand until then). The environment comparison includes
    tool versions; when a version affects only some knives, those knives move to another machine and the machine is
    still used (R36).
  - The full suite of a merged commit always includes the page tests.
- **R48** 👀 **Old anchors and exceptions.** A security knife whose anchor does not match stops the round, old or new;
  which knives are security knives follows the security review's list, and a new file that is not on the list counts
  as one. Other old ones go in a column of their own, "anchor broken (not security)": named, never dropped from the
  total, and kept for one version at most. That column does not count as R40's "did not run"; in the run for a public
  release it must be 0.
  There is one list of exceptions, one knife per line: knife number, reason, who agreed, full commit id. It lapses by
  itself when the commit changes; adding or changing a line needs another seat to have looked at it. Security knives
  and knives that did not bite may not be listed (apart from R40's one-by-one exceptions).
  Whoever changes the text moves the anchor in the same commit, touches only the anchor part, and adds the old and the
  new line and the record that it bit before and after the move; moving the anchor of a security knife needs another
  seat to have looked at it.
- **R49** 👀 **Changing permissions: list every way in first.** Opening a seat, reopening it, aibd taking it back at
  start-up, changing brand, changing account, clearing the conversation, changing permission, raising it for a time,
  falling back when the time is up, and lowering it are all listed on the first page of the design. Each says what it
  checks. Another seat lists them again by searching; the list is complete only when the two agree.
  **What cannot be read is not granted.** There is one exception: when a seat takes back the permission it already had
  and only the real path of its work folder cannot be read, the way both reviewers passed applies. If its permission
  record or the time it ends cannot be read, the seat does not start.
  Reopening in a mode that writes files (development, site management) checks the work folder again. A new file counts
  as security until the security review has sorted it. When the program and the page are written by two seats, one test
  feeds the page a real answer.
- **R50** 👀 **A used-up quota is visible, and no money is ever spent by itself.**
  - An AI never uses extra paid usage; only what the person chose with their own hand is used. Cannot read whether it
    would cost extra ⇒ treat it as if it would, and do not use it. This governs what an AI and aibd do by themselves;
    the person changing it by hand is another matter, and the page first says "not sure whether this costs money".
  - One model used up ⇒ only that model is full, not the whole account. The time it comes back is what it says itself;
    it is not called before then.
  - Change by itself to Opus on the same account, go on with the same conversation, and tell the person once (not built
    yet). **It changes only with evidence that this costs nothing extra** (only a reading aibd heard directly since
    this start); no evidence, or an account on a paid key ⇒ stop and tell. Opus full as well ⇒ stop and tell. This
    path does not change the account (relaying when a whole account is full is another matter) and does not go down to
    a smaller model.
  - If it crashes after the change, "please go on" must not be lost. The page may not go on showing "working" for a
    seat that has stopped.
- **R51** 👀 **See that work handed out is really moving.** No reply for more than 5 minutes ⇒ the seat that handed it
  out looks at that seat's context (read only; not for seats in safe or work mode). Only something wrong is written
  down, one line, in the record of the hand-out.
  At a limit or an error ⇒ tell the maintainer at once and give the work to another seat. When it is built into the
  program it is a one-time notice when the time is up, with no polling; it only tells and never hands work out again by
  itself (not built yet).
- **R52** 👀 **Fewer rounds of review.** Collect both reviewers' points before the next revision; the reviewer reads the
  difference. One of them silent for more than 1 hour ⇒ change what has been answered. Points about money, leaks or
  deletion are said at once, and the work stops first.
  When permissions, ways in or the shape of data change, the whole part is read again. Changes of the same kind are
  stacked and sent once, one commit each; permissions, fingerprints and paying are reviewed on their own. What blocks
  another seat from starting is reviewed first.
- **R53** 👀 **A swap sheet is named by version, not by date.** Values that change are one table and steps that do not
  change are one file; the hash of the step file is fixed in the sheet, and the program checks the values and prints
  all of them before the fingerprint; one missing ⇒ stop. Who places the formal file name is settled in the first
  revision (set by the coordinating seat, not by the vote).
- **R54** 👀 **Skipping review for knives on this machine is the person's own setting** (not built yet). Three switches:
  screen, languages, controls; one fingerprint each, on until the person turns it off.
  - What is let through is the part that changed, not the whole file. The program decides; cannot tell ⇒ review.
  - A change let through was first clicked through in the built-in preview, with screenshots. What is sent and to whom,
    and the screens and translations of approval, permission, raising permission, deleting, paying, changing account,
    changing model, opening, reopening or closing a seat, restoring, swapping and connecting, are always reviewed.
  - **Every window where the person makes a decision is opened once on the old page and once on the new; only when they
    are exactly the same is it let through.** All three kinds pass this gate.
  - Controls: look first at what kind of change it is. Only three are allowed: fixed layout, fixed words, and state
    that only opens and closes. Everything else (conditions, arguments, numbers and times, storage, messages between
    frames, anything that sends, and so on) is always reviewed. Only after that comes the comparison of what is sent,
    as a second gate. **It cannot be turned on now.**
  - How to decide in detail is only in the design both reviewers passed; it is not copied here.
  - Knives let through go into the idle-time runs. One that turns out red ⇒ that kind is switched off and the person is
    told, and that change is repaired or taken out before a swap. Not run within 48 hours, or the number still owed
    cannot be read ⇒ nothing more is let through. A public release still runs all of them.
- **R55** 👀 **Reports for people follow the chat layout guide** ([`docs/CHAT-VISUALS.md`](CHAT-VISUALS.md)).
