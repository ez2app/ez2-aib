[English](DEV-RULES.md) | [繁體中文](DEV-RULES.zh-TW.md)

# AIB development rules

One page with the rules that apply to every change in this repository. Each rule says who enforces it:

- 🔒 **machine** — the build fails, a check turns red, or GitHub refuses the merge. The check is named.
- 👀 **review** — a reviewer has to catch it. Reviews cite rule numbers (for example "R12 checked").

Rule numbers are fixed. New rules are appended; a rule that no longer applies is marked *retired*, never
renumbered. Changes to this file go through a pull request and review; changes to the security section (R24–R34)
also need a security review. A new ADR or a new maintainer decision is added here in the same pull request.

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
     the line people are told to paste is printed from the same constant). **If this build changes a table, the
     rollback restores the databases too, and that part is written and walked to the end once on a test machine;
     otherwise the sheet is not sent.** (As of 2026-12-19 the rollback script has no such part, and the old build
     refuses to open an upgraded database, so a build that changes a table has no way back.)
  5. **A table upgrade loses nothing** (builds that change a table; if none changed, say so and attach
     `diff --stat`). Measure it there and then; the existing tests do not cover it (none compares table by table). On
     a test machine, use the old build in a test folder: open a seat, create a project, do a few things → copy the
     database files → open them with the new build → **measure every `*.sqlite` file**: compare the row count of every
     old table listed in `sqlite_master`, and for tables not rewritten on purpose also the hash of the whole content.
     One row fewer stops the swap. The receipt lists the table names; tables with 0 rows are listed apart (they prove
     nothing); **a table this build changes may not have 0 rows** (if it has, make data first, then measure).
  6. **The swap sheet itself** comes from the generator, has `aib-signlint` at 0 left and was read by a security
     reviewer; once the final file exists, not one character changes; the SWAP-OK line stays as it is. If any line of
     the sheet or the rollback script differs **other than filled-in values**, walk the changed cells in the sheet's
     walk shell, plus the cell "rolled back to the end". Before it is sent, the coordinator checks by hand: hashes,
     free space, no other swap running, 0 test browsers, the host card book.
  7. **Seats are not closed.** They come back by themselves after the swap; the sheet prints `SEATS n/n`.
  8. **Only the person gives the fingerprint**; they are told the 16 characters of the fingerprint window beforehand.
  9. **Tests and knives (local):**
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
  Linux, Safari, the other three languages). For a build that changes a table it also says: rolling back restores the
  databases too, and what was added after the swap (messages, settings) is lost.
