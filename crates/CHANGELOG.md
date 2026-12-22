# Changelog — Rust workspace (aibd)

The Python `aib` keeps its own CHANGELOG; this file covers the `crates/` workspace only.
The version lives in one place: `[workspace.package] version` in the root `Cargo.toml`.

## Unreleased

- aibd: a new seat branched from an old one with a summary (`seat_branch_look`, `seat_branch`), for every brand: its
  first line gives the old seat's status line, handoff note and last turns as data. No right goes along, what the old
  seat had off stays off, and the old seat is neither stopped nor changed. In the seat's settings window, four languages.
- aibd: a problem report the user reads before deciding to keep or send it (`support_preview` for the page,
  `aibd support` in a terminal): versions, plugins and the self-check's results, no conversation, key, address or path;
  AIB never sends it. On the page it is the last part of the settings, in four languages.
- aibd (0.2.0-preview.27): with account relay on, a running seat whose account is used up, unpaid or signed out goes
  on on the next account of the same brand; a payment past due is recognised; a stopped seat is never started by it.
- aibd: an API key with no cap, or whose spend is not counted (`not_auto`), is never taken automatically; only the one
  seat its owner put it first for uses it, and that owner check says the spending has no cap.
- aibd: `seat_acct_pin` takes a seat's whole order (`ids`) and `now` (switch at once, only what the owner was shown is
  stopped); `acct_list` gives `relay_unavailable`, `seat_orders`, `trouble`. While relay is off (`plugin_off`) a seat
  starts on the first account, choosing and ordering are refused with that reason, and saved choices are kept.
- aibd: a claude seat back on the first account has its newest conversation written into the user's own Claude folder,
  the older copy kept beside it (`.old-…`); a conversation that went on in both keeps both, and the seat is told.
- pages: the account list and a seat's compute source are ordered by dragging, show usage cells, and show brands as
  logos with the name on hover or focus.
- aibd (0.2.0-preview.26): the bot loop guard counts every post that is not a person's (`sender_kind` other than
  `human`: AI seats, bots, aibd's own) as one turn of a run, so a Claude seat and a bot answering each other are
  paused too; 「全不設限」 and a seat's 「長時間不限制」 never lift it.
- aibd: a paid API bot (Grok) sends at most `api_per_day` letters (plugin page, 1–1000, default 100) in a rolling 24
  hours, counted in `<data>/bot-api-day.json` across restarts; at the cap the letter waits and the conversation is
  told when it goes; a record that does not read sends nothing. 「長時間不限制」 does not lift it.
- aibd: the GitHub mailbox sends and reads nothing when `authors` is empty (`mailbox_no_authors`) or the repository
  is not private or cannot be checked (`repo_not_private`, looked at again every 10 minutes); the last stop is kept in
  `<data>/duet-mailbox-stop.json` and the plugin page and its health check say what is missing.
- aibd: a push refused with `push_platform` says what this computer lacks (`why`: `git_missing`, `ssh_missing`,
  `system`), and `pr_open_unavailable` says whether this system can open a pull request at all (`supported`); a token
  gone after the approval names its repository (`token_for`). No reason word changed.
- Page: on a computer that cannot push a branch or open a pull request from the page yet (Windows), the page says so in
  the reader's language and the button goes away, instead of aibd's English line or asking for a token.
- Page: when a customer's own Ez2 host key cannot be opened, or the card ran out or was removed, the password-free sign-in
  card says so (the host card's words) instead of "try again later".
- aibd: shortcuts are kept in `<data>/hotkeys.json` (acts `hotkeys_get`, `hotkeys_set`, the built-in page
  only). Three of them may work system-wide (open the sidebar, put the cursor in its box, start a screenshot):
  off until turned on, Windows only so far. aibd starts itself again as `aibd hotkey-run` to hold them; a press
  goes to the page used last and is neither stored nor logged (`hotkey_used`, `hotkey_take`).
  No screenshot key where aibd takes no screenshot (Windows today). Nobody has pressed these keys on a
  real Windows yet: only their tests ran there.
- aibd: the page has a glass sidebar. With nobody at it for 3 minutes (never / 1 / 3 / 5 / 10) the page
  shrinks to a small ball; the ball opens the sidebar, the sidebar gives the full page back. The seats,
  the event stream and the notices go on as before. Its settings are kept by aibd in `<data>/rail.json`
  (acts `rail_status`, `rail_set`, the built-in page only).
- Page: the glass sidebar shows your picture with the owner's crown (king, queen, or the two in turn
  until you choose) and how many seats are online. The photo is cut to 128x128 and kept in this browser
  only; nothing is uploaded.
- Page: the glass sidebar has a small ask box (sends to the conversation open on the page and says who
  gets it; if the page moved to another seat meanwhile, nothing is sent; Enter works as on the page),
  screenshot / colour / favourites, a card when a new version is there, and can be dragged to any side of
  the screen. Pinned rows are sorted by dragging or with Alt+Up / Down.
- aibd: a running 管理網站 seat is no longer stopped when the Ez2 host simply could not be reached.
  Only the host's own refusal stops it at once; when the host gives no answer, the seat goes on and is
  stopped only after fifteen minutes in a row without an answer, with the last check's code
  (ez2_unreachable, ez2_timeout, …). A card the host lists no site for is still a no on that check.
- aibd: a 管理網站 (site) seat's own tools work again: its token is narrowed like a host seat's (it only
  posts acts), and its acts are now judged by the site seat's own list, not refused as a host seat's
  (`host_seat_tools_only`). A site seat opened by preview.20 has no bound right yet, so its tools answer
  `site_not_bound`: open and bind a new site AI from the site's row.
- aibd 自訂畫面 (custom screen, style only): the built-in page reads and changes the screen's style
  with the acts `web_state`, `web_apply`, `web_discard` and `web_restore` (a user folder page, a
  carried pairing, a seat's token and the start-up token are refused). `GET /user.css` serves
  `<data>/web/user.css` and `GET /user-draft.css` serves `<data>/web-draft/user.css`, read each
  time, never cached; a style with `@import` or `@font-face` is sent empty (the built-in look). Every
  change first keeps the style in use under `<data>/web-versions/`; nothing is removed.
- aibd: the whole user page of 11-18 (S107, `<data>/web/index.html` and its files) is off in this
  version: `web/` only gives `user.css`. A leftover `web/index.html` is not served, but the
  restricted mode it turns on stays until the file is removed. A pairing now lands on `/`, which is
  always the built-in page; `/__builtin/` stays the way back that never loads the user's style.
- aibd: 「看改好的」 (see the draft) opens a new tab with a read-only pass. `web_preview` gives a
  one-time code (60 s); the tab trades it at `POST /api/v1/web/preview/redeem` for a token (30 min)
  that reads and sends `web_state` only, and ends with the pairing that opened it.

- cloud-host `site ssh-key`: ending the sessions in the container fails (`disconnect_failed`) when
  `ss` fails, and looks again only for the connections it just cut, so a member who comes back at
  once is no failure; the container renames a key file only when its length and SHA-256 are those
  of the text sent (`input_cut`), so a command ended in the middle leaves the old file.
- cloud-host `site ssh-key`: every write of a container's key file first takes a numbered turn in
  that container (a folder only its root can open), so a write that lands late, after a later
  command, changes nothing; temporary files carry the operation's id and one left behind no longer
  stops the next command; TERM, HUP and INT wait until the command has finished or put back what
  it changed. The turn and the key file are on the container's disk before they are said to be
  (`sync_failed`), and a key file that cannot be read is said before the host lock is asked for.
- cloud-host `site ssh-key`: each add and remove keeps a record
  (`/var/lib/aib-cloud/ssh-key-open/<tenant>/<operation>.json`) from before its first change until it
  is done or put back. While a tenant has one, its adds are refused (`unfinished`) and
  `roster ssh-lines` prints nothing for it; a remove always goes on. A remove that meets the host lock
  of an ssh-key command that was killed takes it over, and finishes the remove that was cut off.
  New: `site ssh-key settle <site> <operation>` closes a record once nothing, or all, of that
  operation is on the host, and otherwise says what to do first.
  A site removed since no longer keeps a remove, or a record, from ending (`sites_removed`).

## 0.2.0-preview.20 — 2026-12-10

- aibd: the settings that safe seats and host seats start with, and how text is passed to the AI; reopen these seats after the update. Grok, Copilot and Antigravity seats answer after a restart (a new conversation). See [the aibd release notes](../docs/aibd/RELEASE-NOTES-0.2.0-preview.20.md) and [the cloud-host release notes](../docs/cloud-host/CLOUD-HOST-RELEASE-NOTES-0.2.0-preview.20.md).

## 0.2.0-preview.19 — 2026-12-09

- See [the aibd release notes](../docs/aibd/RELEASE-NOTES-0.2.0-preview.19.md) and [the cloud-host release notes](../docs/cloud-host/CLOUD-HOST-RELEASE-NOTES-0.2.0-preview.19.md).

## 0.2.0-preview.18 — 2026-12-07

- Root login run ticket v2 (`aib-login-ticket` crate, shared by aibd and
  `ez2-login-gate`): the ticket names the target's ed25519 host key and the gate compares its own;
  `aibd ctl login-key init` makes this Mac's ML-DSA-65 key; consent signs a ticket for a sheet that
  reaches a gate host, keeps it in the supervisor and opens that host's connection itself
  (`"$AIBD" consent ssh <host> -- <cmd>`); which hosts have a gate comes from
  `~/.ez2-aib/hosts.json` (`login_gate`). signlint T1: a sheet that uses that line makes no plain ssh.
- signlint: a command name in quotes or after a backslash is the command
  bash runs (S2 and T1).
- Host cards grouped by plan: one card per customer titled with the plan name,
  the action asks the host once per customer with the owner code still valid that expires last; one
  disk reminder per plan; a viewer code never carries the owner code's answers.
- G1: `AIB_SEAT_CODE` is read again when a queued session starts (a move
  while it waited is seen); tests read the environment of a really started seat. `aib-seathook
  sheetguard` (r2–r6): stops a seat running a `SIGN-` sheet itself, heredoc bodies given to a shell,
  ssh or an interpreter included; `aib consent` and the walk shell pass; `--help` returns 0. Seat
  move M1: a seat's settings carry the owner's sheetguard and, for a moved seat, the 1.x mail gate.
- CI: `cargo-audit` checks Cargo.lock against the RustSec advisory database (#930).
- cloud-host: `ez2-login-gate` ships in the cloud-host release, one SHA256SUMS with two lines (#930, #933).
- No migration: preview.17 data opens as is.

## 0.2.0-preview.17 — 2026-12-06

- Windows `aibd setup`: a running AIB is ended only when y then Enter is typed; keys already
  waiting in the console (a double-click's Enter, a pasted block's trailing empty line) are dropped
  before the question. INSTALL (en, zh-TW) says so.
- Page: the waiting line's Windows Hello find-window hint in four languages, bold past half the
  time; a pairing ended by a Hello window still open says to cancel the stale window.
- Seat open: a seat the start token (ctl) opened is written `opened_via=ctl` and the card of a
  ctl-opened dgrs seat says it was not the owner's; a ctl open whose body names who opened it is
  refused. Repo open: a base the copy cannot start on and no room for a copy are said before the
  fingerprint.
- Seat move: `aibd ctl seat move` reads `bindings.json` with the `bindings` layer as well as the
  flat shape. A seat that took a terminal seat's place is started with `AIB_SEAT_CODE` = the old
  code of the live move in the message library; seat-owned (never from a request), withheld from
  what every seat inherits, a label and not proof (G1).
- rusqlite 0.41.1 (bundled SQLite 3.54.1) for RUSTSEC-2026-0459; the stored format is asserted
  by a test on a file the older version wrote. An account's API key is wiped from memory when
  dropped and never printed.
- Update check: `-preview.N-rc.M` is read, after preview N-1 and before preview N.
- macOS (Ez2 internal): `aibd consent run-once` is the approval agent itself: the window comes
  from the sheet's bytes and those bytes run; five short lines, one sha only; two sheets ask two
  fingers; no finger window to stop a run; the done record says how the owner was asked (auth,
  v 2); the pairing key's method is written beside it.
- aib-cloud `hostcap` (library only, no caller yet): whether a host may take one more site, from
  handed-out lines over (physical − platform reserve) × ratio, and real-use brakes.
- CI: a draft PR's macOS cells take the no-op path and ready_for_review runs them; the main build
  cache save stops at 75 minutes and cannot fail the job; `aib-xtask docs-only-ci` replaces the
  Python test; `knife-anchors` warns about knives left on a table a later migration rebuilds;
  aib-lease tests cap every `run()` at 120 s.
- No migration: preview.16 data opens as is (still 0008).

## 0.2.0-preview.16 — 2026-12-05

- Windows, no console window: `aibd setup` writes the no-window starter `aib-start.exe` (embedded at
  build, SHA-256 compared before and after) beside `aibd.exe`; the sign-in entry (`--signin`) and the
  AIB shortcut start it; an older setup's entry / shortcut is moved, and one that reads back wrong
  has the older one put back. The release ships `aibd-starter-<version>-<target>.exe` in SHA256SUMS
  for comparison; selfcheck `starter` / `starter_installed` (read only, never through a link).
- Page 「結束 AIB」: act `aib_quit` from the confirmed built-in page only (others refused, aibd keeps
  running); health says quitting while aibd winds down; every AIB tab shows it ended. The settings
  panel reads the last 50 lines of `aibd.log`, each line masked before the cut.
- Pairing: a failed owner confirmation is reported to the browser that asked; a Windows shortcut
  code is redeemed only after the browser pairing is checked; a pairing that timed out or ended
  because a Windows Hello window is still open says so (four languages, plus where to look on
  Windows); the waiting line's Windows hint is Chinese only; the two Hello prompts in real order;
  the settings card says whether a fingerprint was used.
- Repo settings changed: compared before the fingerprint; the refusal names what changed and the
  page offers register-again with the repo filled in; used-up fingerprint windows stop the buttons
  and say when.
- Linux seat reaper (#910): each seat's top is aibd's reaper, a stop is observed clean and frees
  the slot; the KILL round ends what is under the reaper first (`reaper_killed_with_children`);
  selfcheck `seat_reaper` / `pid1_no_init`.
- Bridge: a 1.x seat's letter to a seat moved into a dgrs web seat is judged as a dgrs sender when
  four conditions hold.
- macOS (Ez2 internal): the owner-approval agent is looked at after a restart; with the switch on,
  one agreement reloads every AIB LaunchAgent not loaded.
- `aib-xtask knife-baseline`; release-note errata for preview.13 / preview.14.
- No migration: preview.15 data opens as is (still 0008).

## 0.2.0-preview.15 — 2026-12-04

- Page, conversation times: 年-月-日 時:分:秒 with the year always, in this machine's own time zone
  (no longer fixed Asia/Taipei); the full time on hover / tap carries the offset; inside a
  clickable row the time shows in full on hover only, so a tap still opens the row (FT11 / FT12).
- Page, host seats in the shared conversation: a host seat's "answer stays in its own window" post
  is a quiet system line naming the seat; `@all` no longer calls host seats, one named outright is
  still called; the send line says how many will not answer here (HK7–HK10).
- Repo settings: a registered repo whose shared `.git/config` moved is refused before the owner's
  fingerprint is asked (`project_settings_changed`, "register it again; no fingerprint was asked")
  and checked again after it; the hash is taken over git's own listing and compared as bytes;
  in branch sections merge / rebase, and remote / pushRemote whose value is `.` or a remote
  this repo already has, do not count (a URL or a path still does); a repo
  registered with the older hash still opens while its config is the same.
- A page act refused with no person needed says so before the owner's window; a used seat-clear
  key is answered from its row (no second check, no window for a replay).
- Host card / site ops: the health block keeps one access log word for word; archive asks for the
  suspension page first; the site-op worker's error is kept cut and masked; the archive plan's
  ninth line is the domain and days, so the plan id the owner signs covers them; one operation per
  site code at a time, released when it is over. These run on the host and take effect once it is
  updated (the host was updated on 12-03 up to the first health-log version).
- Messages: a read / done that meets a row the deliverer moved, or a newer revision, is redone from
  the row as it is now (the preview.13 "marked read but still unread" race).
- No migration: preview.14 data opens as is (still 0008).

## 0.2.0-preview.14 — 2026-12-03

- Ez2 managed host card, site operations: 「＋ 新增網站」 plans a site from its domain (the plan says
  what will be done and who sets DNS) and opens it after one owner check (Mac fingerprint / Windows
  Hello); an open site can be stopped and archived after its domain is typed again. The page's
  plan / apply / status bodies carry their type; a site apply refused for the gate's 1 s turn waits
  and asks again up to 3 times. Permanent removal shows only on archived sites and stays drawn as
  not yet open until the gate gives `can_remove`; own-domain go-live is in (gate `golive` line,
  one-time entry block, host lock held) but switched off at compile time (`GOLIVE_OPEN = false`).
- Store: migration 0008 rebuilds `seat_meta` for site seats (rows kept); after the first start of
  this version, preview.13 and earlier refuse the data folder (`UnknownMigration`), so stop aibd and
  back up the whole folder before updating.
- Plan tab: the plan's name as written, caps and term, with the end in local time to the minute.
- Manage-site work seat (`mode: site`): opened on sites chosen from the site rows after an owner
  check; no Bash, only its site tools; pushes need an owner's push window per seat and site; the
  card shows the site's last whole-site backup; stopped or archived sites get none. On Windows the
  closed list is also Read / Edit / Write deny rules (case-blind copies), with no sandbox settings.
- Windows owner key: made with `NgcCacheType = 1` (Hello on every use), read back after finalize;
  the page says Hello asks twice with the same PIN; with no key that can sign, a site apply says why
  before any Hello.
- Gate answers are read whole up to a plan's most sites (512 lines kept); past the limit the page
  says so and shows no partial list; an unreadable site row shows its code without buttons.
- Page: Enter or Space on the focused title puts the new-version dot out; the archive plan prints the
  retention days once; a delete whose worker stopped reporting says it is not known how far it went.
- Windows: a Claude seat's transcripts are found after the seat restarts, so 再啟動 works again.
- Host side (aib-cloud-host / ez2-host-gate): the cf-only snippet lets the entry's own loopback
  through and the health block in only for the host policy's readers; an archived site's 503 asked
  by the loopback counts as an answer; self-service archive and permanent removal never take a
  cut-off or unprovable host lock over (`host_cut_off`); `backup last` reads backup.env as bash does
  and logs why a listing failed; CI runs the backup-last, go-live and takeover knife files.

## 0.2.0-preview.13 — 2026-12-01

- Update notice: the page title shows this aibd's version on hover or focus; `update_check` asks
  GitHub's release list for the latest 5 releases (system curl, fixed arguments, https only, no
  redirect, 1 MB and 20 s at most, no token, successful check kept 6 h, failed/forced 5 min
  interval, `"update_check": false` turns it off) and a newer release lights a red dot, put out by
  a click until aibd restarts. `update_compare` gives the versions in between with their notes as
  plain text, the upgrade's steps and how many seats it would stop. Nothing is downloaded or swapped
  by itself (signed builds first).
- The title is a large AIB that now and then types AI Basic, AI Best and the full name; the counts
  beside it fade out while it types and back in at AIB.
- Ez2 managed host card: add a host by pasting a test code (owner's fingerprint keeps it; a pasted
  private key is wiped); tabs for sites (response time and SSL expiry, reached only for domains the
  gate lists, https only, no redirect, 10 s), usage (per-host site total; disk lower bound and
  unreadable count when any site cannot be read, percentage only with a plan cap) and plan
  (resources, used / cap, term). Page notices emit only the current highest tier (80 / 90 / 100 %)
  and 0 to 3 days before the card's authorisation ends, fading out as a bottom-right toast while
  staying in 等你決定 until 知道了. The host-side gate takes the card's action table and per-site rows;
  its state files live in `/var/lib/ez2-host-state` (root 0755, written 0644 whatever the umask).
- A Claude work seat gets aibd's trusted folder on its read-deny list; a Codex work seat keeps its
  own allow-list profile.
- Windows platform layer: folder owner checks compare numeric SIDs, resolving SDDL aliases such as
  LA through the system; an alias the system does not know is still refused.
- Site create: a customer's first site finds its Cloudflare zone and account from the name alone;
  a zone with its own token file uses that one-zone token, never the host's key.
- Merge: a merged persona's always-allow network rows are revoked for good; an undo stopped partway
  is handed back as partial_undo and can be taken again.

## 0.2.0-preview.12 — 2026-11-30

- Removing a host or test container from the page, and taking a site's partner key back, complete:
  the page sends the owner's approval back (fingerAct) instead of reading the 202 as not done. A
  static page check keeps every act that asks the owner off plain `act()`, from the card words and
  from aibd's own module docs.
- A host seat started again from the page (再啟動, a model change, 清對話) asks the owner every
  time; the ask is bound to the seat, the act, the model, the persona and every host as read now,
  and a host no longer listed as a test container is refused before the owner is asked. A host
  seat takes no permission template and cannot be lowered (refused).
- Lowering a running full-permission (dgrs) seat stops it now; it does not start again by itself,
  and the owner's 再啟動 asks.
- aibd does not start a host seat, or a seat whose mode it cannot read, by itself: at its own start
  and when an account relay hands over to the next account. The relay decides apart from stopping
  and starting: only a judged seat can be stopped for the next account.
- C18, a host seat reaches out only to its owner: its token makes `host_exec`, `host_list`, reading
  its inbox and one message, and reading conversations, nothing else (two fences on the server; a
  closed list); posting as the seat is refused, so its turn answer stays in its own window. It gets
  no status-line gate.
- `managed_host_list` rows say `via`, so the page shows a site's containers under their server.
- Page: host-seat badge and tag; a line saying why a seat stopped, with 再啟動; the host rail lists
  on first draw; a stopped seat offers 再啟動; 重開 is 再啟動 everywhere; 再停一次 for a seat that
  did not stop cleanly.
- Getting-started guide: the "say your first thing" step moves on by itself once a seat answers
  (in preview.11 it waited for a reload); while the step waits, new seat output reads the guide
  once, and a view without seat output asks again at most every 5 s while a seat runs.
  The "open + AI 夥伴" step unlocks at the first click (preview.11 needed two): the panel's own
  reload no longer joins the guide read that started before the step was written.
- Windows install ends in `aibd setup`: the "AIB" shortcut, start at sign-in, a background start
  and the page opened; `aibd setup --uninstall` takes them away again.
- Tests and knives: the Claude usage test reads the row again before saying a turn had no output
  (TO11 / TO12 on Linux again); three knives whose mutant no longer built under `-D warnings` keep
  the changed code in use (RS2, AR-H2, HR4); new knife files for host reopen, C18 and the page;
  seconds-table rows for them.
- No database migration: from preview.11 the format is the same.
- Page tests start node with background compiling turned off (node sometimes hung on exit and ran
  knives into their time limit); a run that does not finish fails and never counts as a bite.
- Verified: the cloud run on this version's final commit (Linux, macOS and Windows tests; knives on
  Linux and macOS). Not verified: knives on Windows (see the release notes).

## 0.2.0-preview.11 — 2026-11-29

- preview.10 was not published; preview.11 is the next public version after preview.9 and carries
  all of preview.10 (managed hosts, the host seat, migration 0007).
- The host seat hears only its owner: words reach it only from the built-in page paired this round;
  mail from other seats, dispatch, a mention in a conversation and timed sends do not (a timed send
  cannot be set on it). Its open card and the fingerprint window say that the commands it then runs
  are not asked one by one. The open window lists only test containers.
- A host seat is not picked up by itself when aibd starts (it waits for the owner). Anything on the
  page that starts it again (重開, a model change, 清對話, lowering its permissions) brings it back
  without asking the fingerprint again yet; the next version will ask.
- Removing a registered host or test container from the page, and taking a site's partner key back,
  do not complete in this version: the fingerprint window opens, but the page does not send the
  owner's approval back, so nothing is changed (found on the preview walk 11-29; fixed next version).
- A sandbox dev seat's sandbox also names aibd's own `trusted/` folder in its read denial (one more
  named rule beside "nothing outside the seat's folder"; not a defence against other programs of the
  same account).
- The page's guides and their animation are new; the guide after a host is added is updated.
- Still true: the host seat is a preview for throw-away test containers; its commands are not asked
  one by one; it can still mail other seats and post in conversations, so what it read from a host
  can reach them; a database at 0007 is refused by preview.9 and earlier.

## 0.2.0-preview.10 — 2026-11-29

- Managed hosts and the host seat (n=61): the page registers a server by hand and the test
  containers of a registered site; a host seat (Claude only, not on Windows yet) is opened from the
  built-in page with the owner's fingerprint every time, has no built-in tool (`--tools ""`, no
  settings or MCP of its own) and runs commands only on the containers it was given, through
  `host_list` / `host_exec`; a container behind its host's jump is reached with a run file named
  without its path and ssh started in the run folder (a data folder with a blank cut OpenSSH's
  ProxyJump). Migration 0007 lets `seat_meta` keep a host seat: a database at 0007 is refused by
  preview.9 and earlier (UnknownMigration), so going back means stopping aibd, putting the backup
  back and starting the older one.
- A seat's own account order, the brand's listed default model, and the other n=61 work merged
  with main 4577fe1843 (#903).
- Known in this version (next one changes them): managed hosts are a preview, for throwaway test
  containers only; words reach seats two ways besides their owner (mail other seats send a host
  seat; a page not paired again after a version swap, or one in the user's folder, through a shared
  conversation to sandbox dev seats and the host seat, only full-permission seats refuse); the page
  cannot yet take the partner key back from a registered site's container (remove the site
  instead). Back up the data folder before updating (aibd.sqlite, messages.sqlite,
  workspace.sqlite and their -wal / -shm); preview.9 cannot open it after 0007.
- clean_check test stand-in for winsetup::Ops / Places has main's seven methods and three fields
  (as the 11-28 trial ccf83d0ba7); status reads none of them.
- Page test: the vm-context properties the n=61 tests remove are set to undefined, not deleted
  (Node 20 on windows-latest, as main 338d2a82e7 did).

## 0.2.0-preview.9 — 2026-11-27

- Windows setup: an **AIB** shortcut on the desktop and in the Start menu (ebab8 11-26 12:20, Andy
  「要最快讓用戶一鍵可用」: after installing, the only way back to the workbench was typing
  `aibd.exe ctl web` into cmd). It runs the installed `aibd.exe ctl web`, working folder = the AIB
  folder, nothing else set; written only when none is there or it is ours, read back after writing;
  somebody else's `AIB.lnk`, or one that is a link, is left as it is; uninstall removes only ours.
  `aibd ctl web` on Windows now starts the installed aibd.exe (a plain file, run directly, no shell)
  when AIB does not answer, as setup step 4 does. Why `aib-sys` gains the `windows` features
  `Win32_UI_Shell` (IShellLinkW, SHGetKnownFolderPath: the desktop may be moved to OneDrive),
  `Win32_System_Com` (CoCreateInstance, IPersistFile) and `Win32_Storage_FileSystem` (only because
  IShellLinkW::GetPath names WIN32_FIND_DATAW): no new crate, `Cargo.lock` unchanged
  (3e53b PREREAD-win-shortcut-wake r1). The shortcut's own window (ebab8 12:39) says two plain
  lines in the user's language (en / ja / ko / zh-TW from `GetUserDefaultUILanguage`, hence
  `windows-sys` `Win32_Globalization`) with the pairing code kept, and after a failure waits for
  Enter so the reason can be read; a terminal is unchanged. Knives SC1–SC12, WL1.

- Windows Hello window belongs to a window of aibd's own (ebab8 11-26 11:56; Microsoft: desktop programs use
  `IUserConsentVerifierInterop::RequestVerificationForWindowAsync`): aibd never has the foreground window, so every ask
  went without one. Each ask now raises a small always-on-top window (「AIB 正在請你確認本人 · 請看 Windows 安全性視窗」) on
  a thread of its own, asks for that window, and closes it when Windows answers; when it cannot be made the ask goes
  as before; a window made after the 5 s wait gave up is closed by its own thread, never waited on (3e53b REVIEW-pack2
  L2). Knives FW1–FW3 (`crates/aib-sys/knives/knives-hello-forwindow-c2f0b.sh`, Windows). Front-of-screen on the
  laptop: W0, owner present.
- Owner check audit (3e53b READ-spinit-owner-audit-3e53b-1126; the laptop's session policy was approved and written with
  nothing in the event journal): every answer to an owner window is journaled as `owner.answer` {ticket, operation,
  resource (first 80 chars, never the params), outcome approved / refused:<code> / expired, secs, by}, and an approved
  ticket used up by the very act it was approved for as `owner.used` {ticket, operation, by}, once, where it is used up
  (3e53b REVIEW-pack2 L1: not after any act that names a ticket). Knives OA1–OA8 (`crates/aibd/knives/knives-owner-audit-c2f0b.sh`); a list ticket taken is journaled the same way.
- Pairing window words (3e53b TRIAGE-nohello-confirmed-3e53b-1126 r5; on the laptop the customer typed the PIN
  into two Hello windows a remote script had raised): the first line asks 「你剛在 AIB 頁面按了配對嗎?沒有就按取消」,
  the second asks to compare the code with your page (「不一樣就按取消」), then what a yes does and for whom, then the
  true source (「由終端機 / 程式要求」 / 「由瀏覽器頁要求」); Windows no longer says 「本機鑰」 (B2 has no key).
  Knives W1–W4 (`crates/aibd/knives/knives-pairwords-c2f0b.sh`); TK12 re-aimed.
- Knives (90856 TRIAGE-890 on #890 run 45757604748): OTE3's mutant keeps `os` used (it no longer fails to build under
  `-D warnings`, a false miss); PM1 and PM2 move to `knives-provider-maker-sign-c2f0b.sh` (macOS; PM2: Linux's `signed_by_maker` answers
  not_offered for every provider, so its mutant changes nothing there), since on Linux AIB offers
  no download and its test returns before the signature check, so it could never bite there.

- Windows owner check is the Windows Hello gesture, no key (B2, Andy 11-26; DECISION-win-hello-fallback-3e53b-1126):
  `touch::GesturePresence` reads whether Hello is set up at every ask (a PIN set later counts without
  restarting aibd), shows the window every time (nothing cached), shows only text aibd composed, and
  signs nothing, so a keyless owner check takes no batch (`owner_batch_one_at_a_time`). Knives G1–G9.
- Opening a seat whose provider program aibd placed checks that program again, when the
  seat opens and again when a queued start leaves the queue; its checked handle is held until
  the program has started. Refusals, as the `code` of the open's error, of a queued session's
  `session.spawn_failed` event (`tag: policy_refused`) and of the seat's reply:
  `lifecycle_verify_failed` (the placed file is not the measured one, the policy does not name
  exactly that file, or it is a link), `provider_unmeasured` (that provider / version is not in
  the measured table), `provider_path_linked` (the data folder, `providers`, the provider or
  the version folder is a link or junction). The seat's reply adds one line on what to do.
  Known limit: on macOS / Linux the held handle does not stop a same-path rename between the
  check and the start.

- `skipstop.stop.json`: this repo's checks for `aib-skipstop stop` (the plugin's stop system),
  to run before a push or a long knife run: the branch merges into main (`git merge-tree`),
  every knife's text is in its file once (`knife-anchors`), the knives this change touches
  compile (`knife-precheck`). `aib-skipstop stop check` runs them (about 90 s here);
  `aib-skipstop stop --mode real -- <command>` does not start the command when one has a
  finding. What each says it saves is a typed estimate and is recorded as one.

- Page: **外掛** — the plugin area on the built-in page. New acts `plugin_list` (every folder
  under `<AIB home>/plugins`: name, version, on or off, and whether its command can be run now,
  with the reason when not; a folder whose file is not understood is listed, never left out)
  and `plugin_set` (`{name, on}`: the user's switch for an installed plugin, from the built-in
  page in this pairing only). A plugin is on by default when its file says so; the user's
  switch wins. Nothing here installs, removes or runs a plugin.

- Removed `aib-test-core`, `aib-test-cargo`, `aib-test-audit` and `aib_ledger::timesave`: the
  skip / stop engine and its savings book live in the plugin now
  (github.com/lfu0327/aib-skipstop, where they are developed, tested and versioned). Nothing in
  this workspace used them; aibd reads the savings through the plugin (`time_saved`).

- Page: **省時看板** (`saved.html`, linked from ⏱ 節省時間) — the board Andy settled on 11-22
  (PREVIEW-timesave-board-7b81e): gold bar, the wooden flip board for today (hours : minutes :
  seconds, the tens of minutes and seconds turn 0–5 only), four tiles (本週 / 本月 / 本年 / 至今總省)
  with 預檢 · 影子 apart, estimates and what was taken back beside and never in the large number.
  It draws only what `time_saved` gives, flips only when a number it read has changed (no
  counting by the clock), and with no whole answer it says why and shows no board. The other
  sections of that page (the gates' pipeline, the 15 gates) wait for the gates' own books.
- Page: **⏱ 節省時間** — five boxes (本日 / 本週 / 本月 / 本年 / 至今) on the built-in page. New
  read-only act `time_saved`: aibd finds the `aib-skipstop` plugin in the plugin area, runs it
  only when it is switched on and its executable is the one its file names (sha256), asks
  `saved --json` on the page's clock (ended at 10 s), and builds the boxes from the answer's own
  numbers. The time shown is time on the clock. Not installed, off, not runnable, no answer and
  an answer not understood are each said; none is drawn as zeros. One read runs at a time and
  an answer is kept 5 s for the same question.

## 0.2.0-preview.8 — 2026-11-22

- Release: version bump stacked on integration head #872 (which contains #871: web inbox page,
  G5 letter bridge, seat plan / seat_home, seat moves, page, relogin), so one CI run checks both.
  The entries below were the Unreleased list.

- Pairing (a20, DECISION-council-gaps-519d0-1117): the terminal y/N pairing is now a **weak
  pairing**, named as weak everywhere, until Windows Hello / Touch ID pairing lands.
  `AIBD_PAIRING=terminal-unverified` is read on every platform (macOS keeps it so AIB 2.0 can be
  paired on a Mac; 519d0 r3b 11-18). A page
  confirmed this way says `method: terminal_y`, `verified_person: false` in `pair/status`, and
  `aibd selfcheck` shows a `pairing` row (`unverified`, the plain sentence) while it is on. What a
  weak page can reach is unchanged: reads only (health, events, metrics, thermal, seats, sessions,
  session output, its own status) plus revoking itself; never `pair/codes*`, never a write.
  Everything stays in memory, so the aibd update that brings Hello drops every weak credential.
  The `pairing` row of `aibd selfcheck`
  reads the shell it runs in (`source=this_shell`), not the running aibd's setting. A confirmation
  answers `method: terminal_y` too, and aibd logs it as a weak one.
- aibd built-in pages are on by default: the cargo feature `web` is now a default feature and
  embeds `apps/web/dist` (plain HTML / JS / CSS, no build step; the multi-seat workspace is
  the first page, the contacts center is `/contacts.html`). Without that folder, or with `--no-default-features`, page paths stay
  `404 web_not_built` as before; a missing `AIBD_WEB_DIST` is still a build error.
- macOS: a held child that is scheduled only after its hold limit no longer starts on a go byte
  already waiting for it; its limit now starts before it hands over its pid, so it always ends
  before the parent's hold does. A loaded test machine had run the past-the-limit test red once.

## 0.2.0-preview.7 — 2026-11-16

- Release: `aibd-release.yml` also builds and ships `aib-drive` and `aib-slice` (自動推進) for
  macOS Apple Silicon and Windows x64, as `<tool>-<version>-<target><exe>` next to the aibd
  files, in the same draft and `SHA256SUMS`. A new `tools` job builds them (`--locked`, release,
  no build machine path in the file) and smokes each on its own platform; neither has
  `--version`, so `scripts/release/exe-usage-smoke.sh` runs each with no arguments and wants its
  usage exit code (aib-drive 2, aib-slice 64) and its `usage: <tool>` line. `verify` downloads
  both from the draft, checks them against `SHA256SUMS` and runs the same smoke. The aibd jobs'
  steps are unchanged. (preview.7 C-1, 56cda)
- What `aib-drive` and `aib-slice` contain is the install heads frozen for this release
  (aib-drive 4d6cd803, aib-slice e2130c6b); their entries come with those pull requests.

## 0.2.0-preview.6 — 2026-11-15

- S79-p11a (Windows acceptance 1.3): a test injection point for "aibd could not join its Job".
  `AIBD_TEST_J0_REFUSE=1` (exactly `1`) makes the Windows J0 step fail with
  `j0_refused_by_test`, so aibd logs "refusing to start" and exits 1 before anything runs;
  `tests/j0_refuse_windows.rs` runs the real binary. Any other value or unset: no change.
- S79-p11b (Windows acceptance 2.4): sessions take `timeout_s` (1-86400, optional; also
  `aibd ctl session start <seat> --timeout-s N -- ...`). Counted from the start, not the queue.
  A run still going then is stopped like a DELETE (default grace) by its own deadline thread
  (a condvar wait, no polling) and recorded `ended_by` `timeout`, `state` `timeout` when the
  stop is confirmed (`stop_unconfirmed` on macOS, H2), event `session.timeout`; never `exited`.
  The alive check counts it as asked for (like `api`). `aibd ctl watch` treats `timeout` as a
  failed end. No `timeout_s` = no limit, as before.
- S79-p11c (Windows acceptance 8, ADR 0005): `GET /api/v1/thermal` (token required) and
  `aibd ctl thermal` say whether this machine has thermal protection: `supported` `false`,
  `state` `unsupported` on Windows / Linux; `true` / `on` with the guard counters when the
  macOS guard runs; `null` / `not_running` on macOS without a running guard.
  `/api/v1/metrics` is unchanged (`thermal` stays `null` there).
- `aib-idea brief --node <S>` (S76c): one plan node's outline in one pack before a seat suggests
  anything: its chain, children and siblings, the headings and 不做 lines of the documents its
  evidence names, earlier suggestions on the node with their verdict and refusal reason, and
  「沒數字」 instead of a guess.
- aib-sys held tests run one at a time: some hold the process-wide held-spawn lock for seconds
  on purpose, and a neighbour waited past its own 10 s bound (CI run 43702097334). Tests only.
- macOS: one held spawn at a time (`aib_sys::held::SPAWNING`). Two sessions started together
  could leave one POST waiting until the other session's program exited: macOS has no `pipe2`,
  so a sibling forked between `pipe()` and `FD_CLOEXEC` kept std's exec-status pipe across its
  exec (1ced7 11-15, `h3_concurrent_posts_never_exceed_the_limit` at 60 s on a busy machine).
  Session starts in one aibd are now serialised for the few milliseconds each is held.
- `aib-accept` (new, T06 / T07 / T79): real-machine acceptance for a built aibd. One run on
  the machine itself — open (start, health, a seat, the same `Idempotency-Key` again creates
  nothing), run (a seat session of `aib-fixture-tree smoke-tree`), see (`running`,
  `session.started` on the cursor, a short program's stdout through the output API), stop
  (DELETE as the contract allows on this OS, every pid gone within 10 s), recover (aibd
  killed with a tree running, started again on the same data: the seat reads back, the
  session is `session.interrupted`, on Windows the tree is gone) and, with `--claude`, one
  real `claude -p` stream-json run. One `STEP` line per check, `ACCEPT_OK` / `ACCEPT_FAIL`
  last; exit 0 / 1 / 2. Never signals a bare pid: leftovers end through the fixture's stop
  file. Pids are checked with `ps` / `tasklist` (no aib-sys: xtask deps keeps it to aibd and
  aib-procwatch).
- `Idempotency-Key` on the session writes (ADR 0003; T81): `POST /api/v1/sessions`,
  `POST /api/v1/seats/{id}/sessions` and `DELETE /api/v1/sessions/{id}`. A retry with the
  same key starts or stops nothing again and gets the first status with the session as it
  is now (`Idempotent-Replayed: true`, also after a restart); the same key for another
  request, or while the first one still runs (or was cut off by a stop of aibd), is
  `409 idempotency_conflict`; a refused request gives its key back. The key is bound to a
  SHA-256 of the request (argv and env stay out of the store, spec 9.4) and the stored
  answer is only the session id (`aib_store::IdemClaim`: claim, finish, release). The
  keyed work runs as its own task, so a client that hangs up mid-request does not leave
  its key claimed; at start, stop keys left unfinished by the last run are given back
  (stopping again is harmless), start keys stay claimed. The pairing writes are not
  covered: their answers carry one-time codes.
- A session's environment and output are narrowed (T80):
  - the child no longer inherits aibd's whole environment: only a fixed base set
    (`PATH`, `HOME`, locale, `TERM`, temp folder, and on Windows the system folders,
    user profile and app data paths) and the names the policy lists under `env`;
    a token or API key aibd itself has stays out unless the policy names it.
    **Upgrading:** a claude that logs in with an API key, Bedrock or Vertex, goes
    through a proxy or a company CA, uses a moved config folder, or a session that
    uses ssh-agent needs those names in the policy. `aibd ctl policy init` now lists
    the ones set where it runs (names only, printed): `ANTHROPIC_API_KEY`,
    `ANTHROPIC_AUTH_TOKEN`, `ANTHROPIC_BASE_URL`, `CLAUDE_CODE_USE_BEDROCK` /
    `_VERTEX`, `AWS_*` login names, `GOOGLE_APPLICATION_CREDENTIALS`,
    `CLOUD_ML_REGION`, `ANTHROPIC_VERTEX_PROJECT_ID`, the proxy names,
    `NODE_EXTRA_CA_CERTS`, `SSL_CERT_FILE`, `CLAUDE_CONFIG_DIR`, `XDG_CONFIG_HOME`,
    `CLAUDE_CODE_GIT_BASH_PATH`, `SSH_AUTH_SOCK`. An existing policy file is not
    rewritten: add the names by hand. A listed name passes only the value aibd itself
    has: init reads the shell it runs in, so an aibd started another way (a login
    item, launchd) needs the same values in its own environment. On macOS and Linux
    names have case, so `HTTP_PROXY` and `http_proxy` are two entries (curl and git
    read only the lower-case one) and the policy keeps both.
  - with `AIBD_SESSION_POLICY` unset, aibd reads `session-policy.json` from its data
    folder (the file `aibd ctl policy init` writes) on every platform; the variable
    still wins, and a bad default file, or one that cannot be looked at, stops start
    like a bad named one.
  - known key formats a program prints (`sk-ant-`, `sk-`, `ghp_` and other GitHub
    tokens, `glpat-`, Slack `xox?-`, AWS `AKIA` / `ASIA`, Google `AIza`, JWTs,
    `Bearer …`) are masked to `<prefix>***` before the line is stored, also right
    after a JSON escape (`\n`, `\t`, `\r`) or an ANSI colour code. Fixed prefixes
    only, so Claude's ids stay readable; best effort.
- New crate `aib-seatopen` (B4-1a): `parse_open` works out what
  `aib <provider> <dgrs|safe> <role> [cabin|new] [<N>sits] [dm] [gameworld] [flags]` asks
  for, by the frozen 1.x launcher's rules — the same first refusal, i18n key and exit
  code (`rc`), on every platform, reading no file and opening nothing. The role and
  provider lists are constants pinned to 1.x by tests. What only the caller can look up
  (cabin lookup and socket, kill switch, edition and bot checks) is asked through
  `Context` at the point 1.x asks it. Not wired to a command yet
  (B4-1b: `aibd ctl seat open`).
- `aib-public-leak` (new, RULES §16 / approvals-to-rust C10): checks what a PR adds to this public
  repository — added diff lines and their paths, commit messages, PR title / body — against a
  secret denylist (`AIB_PUBLIC_DENYLIST`, case-insensitive) and for public IPv4 addresses
  (documentation, private, shared, loopback and non-unicast ranges pass). Prints place and rule
  number only, never the text; no denylist ⇒ `denylist_absent` and only the IPv4 rule. Exit 0 / 1
  findings / 2 usage or git error. Paths come from the `diff --git` line too, so a new empty
  file or a mode-only change has its path checked. CI: `public-leak` job in ci.yml (PRs) and
  `public-leak-text.yml` (title / body edited after the last push; not a required check); both
  build the gate from the base commit and run it on the PR checkout, and only that binary gets
  the denylist. Becomes `aib-verify public-leak` once aib-verify is on main.
- `aib-public-leak` reads `.gitattributes` from the base (`git --attr-source=BASE`, 043dd #636 L1):
  a PR that marks its own files `binary` / `-diff` still has their added lines checked; files
  the base calls binary are counted in the summary as not read. `--require-denylist`: an absent
  denylist is exit 3, not a pass (CI passes it once the base-built gate knows the flag, so a
  fork PR without the secret is red, not silently green).
- `aib-public-leak` on a git without the global `--attr-source` (before 2.41, e.g. Apple Git 2.39
  on macOS 15; also an unknown or pre-release version) reads every file as text (`--text`) and
  says `full_read` in the summary, instead of exit 2 on every run. Stricter, never looser: no
  attribute can hide a line. `--full-read` forces that path on any git. Git output is read
  lossily (a file read as text may hold any bytes).
- macOS: a session whose child exited between aibd reading its start time and its unique id
  no longer holds its slot for good. The lineage pass counted that as incomplete
  (`lineage_unavailable`, never re-checked), so the session stayed `stop_unconfirmed` and the
  next start got `too_many_sessions` (gate_replay `ten_providers_in_a_row_on_one_slot`, round 8,
  on macOS CI). It now widens the orphan check instead, exactly as for a child gone before its
  start time was read (G1); other read errors still make the pass incomplete. Known limit:
  if the root's own unique id was never read, the stop is `candidates_incomplete` and the slot
  is still held (as before, then as `lineage_unavailable`); in normal use the root's id is read
  at spawn, while it is held.
- macOS: a late-exec candidate's environment is read by `aib-sys` (`Macos::environ`, new
  `aib_sys::procargs`) and cut at its real end. sysinfo 0.40.1 skips every run of NULs in
  `KERN_PROCARGS2` and read the apple strings after the variables (`ptr_munge=`, `main_stack=`)
  as variables, so a process started with a cleared environment (`env -i`) looked like one
  without the session marker and was let go as "not ours" instead of being reported
  (#614 CI). A failed read keeps the candidate (unreadable or other coalition).
- macOS: a start waits up to `HOLD_LIMIT` + 1 s (6 s, `server::LOCK_WAIT`) for `aibd.lock`
  before it says `AlreadyRunning`. A program held before exec keeps copies of `aibd.lock` and
  the listening socket until it execs or gives up at `HOLD_LIMIT` (ADR 0004), so a restart
  right after a crash, or a second server in the same process, saw the lock taken (main
  74ec2d39 red: `session_queue` restart test 3/3 on macOS). A second aibd that really runs is
  still refused, 6 s later. Other platforms do not wait. The hold ends at an absolute
  deadline, so a signal does not extend it.
- Thermal guard, dry run (R1 PR 3a step 2, ADR 0005 §1): on macOS aibd now wires the guard
  into the session hooks. While at least one of its own processes runs, one sampler thread
  (new timer `thermal_sample`: 5 s, begun again at 12 h without a gap; it exists only while
  sessions run) reads CPU die temperature (T1) and thermal pressure (T2) and runs
  `aib_thermal::step`. It **only records**: `GET /api/v1/metrics` has a `thermal` object
  (`mode: dry_run`, T1 state, error counts by tag, rounds, would-reap / would-nogo counts,
  last decision), and the events `thermal.would_reap` (the most recently started running
  session, at most once a minute per session) and `thermal.would_nogo` (on each change).
  No session is stopped and no POST is refused (`launch_allowed` stays true) until PR 3b.
  T1 `unsupported` / `spi_missing` turns T1 off until restart; any other failure is checked
  again in the first round after 0 → n, at most every 10 minutes. With neither sensor (or
  not macOS) the guard is not set up and `thermal` is `null`.

## 0.2.0-preview.5 — 2026-11-12

(preview.3 and preview.4 were never split out here; this section covers everything since
preview.2.)

- A macOS stop no longer holds the slot for an unreadable candidate that is in another
  coalition (a launchd-started XPC helper such as DockHelper, whose environment macOS will not
  show us). Candidates are classified by a pure `classify()`; one that is readable in both
  coalitions and different is listed as `other_coalition` in the stop record and let go; one
  that cannot be placed still gives `candidates_unreadable` and holds the slot (#618).
- `aibd ctl seat open <name> -- <absolute-program> [args...]`: seat create + session start in
  one step. The program is resolved first, so a bad argv leaves no seat; a session start that
  fails after the seat was made prints `{"seat": …, "session": null}` and the server's error,
  so `session start <seat-id>` can be retried (#630).
- `ErrorCode::ALL` can no longer drift from the enum unnoticed (a63ab 11-10; a merge once
  turned two edits to `25` into a 26-entry array). New `ErrorCode::ordinal()` is an exhaustive
  match, so a new code does not build until it is numbered; build-time checks fail when a
  number points outside `ALL` or an `ALL` entry is not at its own number (missing or
  repeated codes, wrong order). A test pins the wire order. `ALL` stays a public array.
  Knives: `scripts/knives-errorcode.sh` (build-time knives use `scripts/knife-build.py`).
- `aib-cloud-host build-info` prints one fixed line, `aib-build-info version=<v> commit=<40 hex>
  dirty=<0|1>;`, which `build.rs` takes from git only (dirty = changes in `crates/`, `Cargo.toml`,
  `Cargo.lock`, `rust-toolchain.toml` or `.cargo/`, untracked files included) (no environment variable can set it; no git
  ⇒ `commit=unknown dirty=1`). The same line is in the file, so it can be read on a Mac from a
  Linux build. `--version` is unchanged.
- `aib-release host-build`: before a build goes onto a host, checks it against
  `refs/remotes/origin/main` (fixed, not a flag; fetch first) and the build the host runs (`--current-bin` / `--current-info`, or `--current-unknown`). A build
  not on main is refused with no way round it (`not_on_main`); a build without commit or built
  dirty is refused; one that does not contain the host's build (`not_a_descendant`) or a host
  without build info (`current_unknown`) passes only with `--allow-downgrade WHY` /
  `--allow-unknown-current WHY`, and the reason is in the JSON answer the approval is made from
  (`allowed`; a reason given but not needed is in `unused_allow`). With `--candidate-bin` the
  answer carries the file's `candidate_sha256`, so the file installed can be the file checked. Every `GIT_*` variable is
  dropped before git is asked.
  Exit 0 ok, 2 refused, 3 git could not answer (fetch first), 64 usage.
- `aibd ctl web [--no-open]` (also `aib web`, which hands over to it; aibd from `AIBD_BIN` or
  `PATH`): checks aibd answers, asks for a pairing code, prints it with the page address (the
  address carries nothing) and opens the browser, waits until the page has redeemed the code,
  then shows the short code and confirms only on `y`; any other answer cancels the pairing.
  Pairing off ⇒ says how to turn it on. Needs `AIBD_PAIRING=terminal-unverified` (ADR 0006 §7:
  the y/N answer does not stop an AI running as the same account).
- `GET /api/v1/health` adds `version`, `started_at` (Unix seconds) and `instance_id` (random
  per start), so a restarted aibd can be told apart; still no path in it (043dd S3). If the
  random read fails, aibd does not start (it used to report an id of zeros, the same on every
  restart).
- `aib web` on Windows waits for `aibd ctl web` and returns its exit code. Windows `execv` gave
  the shell its prompt back while aibd was still asking y/N.
- Static files of the web workbench (ADR 0006 §6), behind the cargo feature `web` (off by
  default): `build.rs` embeds `apps/web/dist` (or `AIBD_WEB_DIST`; hidden files skipped) into
  aibd. Files outside `assets/` (`index.html`, also `/`) have a strong `ETag` per encoding
  (`"<hash>"`, `"<hash>-br"`, `"<hash>-gz"`; `If-None-Match` with any of them gives `304`)
  and `Cache-Control: no-cache`; `assets/*` are `public, max-age=31536000, immutable`; `.br` /
  `.gz` siblings follow `Accept-Encoding` (`Vary: Accept-Encoding`). Every `text/html` file
  gets a CSP that loads only our own files (plus `data:` images and fonts) and
  `X-Frame-Options: DENY`. Non-API paths need no bearer (the files are the same for every
  caller); Host and token-in-URL checks still apply. Without the feature every non-API path is
  `404 web_not_built` (new). Every `/api/` answer now carries `Cache-Control: no-store`
  unless it set its own, and `X-Aibd-Build` (version + embedded `dist` hash): an open page
  reloads when it changes, so old page code never calls a new API. No deep-link fallback:
  the front end uses hash routes. Routes are mounted only from `guard::ROUTES`, which is
  tested to sit under `/api/` (a route outside it would skip the bearer check).
- Pairing (ADR 0006 §7, W1 manual entry), **off by default**; `AIBD_PAIRING=terminal-unverified`
  turns it on (off: pair/codes and pair/redeem are `404`, nothing is counted). `POST
  /api/v1/pair/codes` (start-up token) gives a 10-character code that a person types into the
  page; the page redeems it with a form `POST /api/v1/pair/redeem` (`Origin` must be aibd's
  own, ≤ 1 KiB, field `code`) and gets a page credential in the exchange page body (no-store,
  no-referrer, CSP `default-src 'none'`). The credential is restricted until the 6-digit
  short code (made at redemption, bound to that credential) shown on the page (`GET
  /api/v1/pair/status`) and in the terminal (`GET /api/v1/pair/codes/{id}`) is confirmed with
  `POST /api/v1/pair/codes/{id}/confirm` (start-up token); until then only pair/status,
  pair/revoke and health answer, everything else is `403 pairing_unconfirmed` (new). A
  confirmed page credential may only read (GET / HEAD) and revoke itself; any other request
  is `403 page_write_not_allowed` (new) until the launch-profile routes exist, so a page
  never sends argv. A second redemption is `409 pairing_code_reused` (new) and revokes the
  first credential; a cancelled or expired code and every other failure is `401
  pairing_failed` (new, one message for all); 10 redeem failures a minute per aibd give `429
  pairing_rate_limited` (new). Confirmation has no shared limit (a wrong short code revokes).
  Credentials live 12 h, only as SHA-256, in memory; a live page credential anywhere in a
  path or query is `400 token_in_url`. **Behaviour change:** `Origin: null` is refused on
  every path, even when listed in the allowed origins (before, a listed `null` passed;
  `AIBD_ALLOWED_ORIGINS` never accepted it). `null` returns with the P2 local-file pairing.
  `/api/v1/metrics` has `pairing {channel, failures_total, rate_limited_total,
  confirm_failures_total, pairs}`.
  Known limits: the terminal y/N confirmation does **not** stop an AI on the same OS account
  (it can read the token file and confirm itself), so it is UNVERIFIED and opt-in. Anything
  that can send a form from aibd's own origin, or another local account, can fill the redeem
  limit and keep new pairings from redeeming (visible in metrics); a pairing already waiting
  for confirmation still confirms. With 16 live credentials a redemption answers `429`
  without using up the code and without counting as a failure. Back / bfcache / session
  restore of the exchange page are not tested in a real browser yet (needed before turning
  pairing on by default).
- Thermal guard hooks (R1 PR 3a, ADR 0005 §1): the sessions take a `launch_allowed` and an
  `on_running_changed(old, new)` hook (`Sessions::set_hooks`, called under the sessions lock)
  and `Sessions::kick_now`. While `launch_allowed` is false a POST answers `503 thermal_nogo`
  (new code, `Retry-After: 600`, not queued) and the queue holds. Nothing sets the hooks yet,
  so behaviour is unchanged until the guard is wired in.
- Session queue (ADR 0005 §5): when every slot is taken a POST is no longer refused with
  `429 too_many_sessions`; it answers `202` with the session `pending` (no process, `pid` 0,
  event `session.queued` with its `position`). Waiting sessions start in arrival order as
  slots come back. `DELETE` of a pending session cancels it (`cancelled`, never started).
  At most 64 wait; the next POST is `429 session_queue_full` (new code). At shutdown the
  waiting ones end `interrupted` (`ended_by: shutdown`); after a crash the next start marks
  a stored `pending` session `interrupted` (`previous_state: pending`,
  `processes_may_remain: false`). A queued start that cannot start ends `failed`
  (`ended_by: spawn_failed`); one the M1 gate refuses when it leaves the queue (it runs again
  on the `argv[0]` asked for) ends `failed` (`ended_by: policy_refused`). `GET` of a pending
  session has `queue {position, slots, held_by: [{id, state, reason}], held_unknown}`. Known
  limit: slots kept by unconfirmed stops are not given back by time, so the queue can stand
  still; `held_by` shows which (a session that is starting right now is not listed). A panic
  in the dequeue thread after it reserved a slot would keep that slot (no known path). The default running limit is now
  `clamp(floor(physical memory × 0.5 ÷ 500 MiB), 2, 4)`; `AIBD_MAX_SESSIONS` (1–64) is for
  stress tests.
- **M1 security gate, `POST /api/v1/sessions` (breaking):** only programs and env names on an
  allow-list may be started. The list is a JSON file named by `AIBD_SESSION_POLICY`
  (`{"programs": [{"name", "path", "signer"}], "env": [...]}`), read once at start. Unset means
  nothing may be started; an unreadable or invalid file stops aibd (exit 2).
  - Every spawn resolves the real path again and runs it.
  - Shells, interpreters and launchers are refused even when listed. So is `..` in `argv[0]`.
    These answer `403 program_not_allowed` (new).
  - An npm (node) install of a provider answers `403 provider_install_unsupported` (new).
  - Unlisted env names answer `400 env_not_allowed`.
  - The fixed deny list (`AIBD_*`, `DYLD_*`, `LD_*`, `PATH`) still applies and cannot be listed.
  - `signer` is recorded, not checked yet (M2).
  - Only recognised native formats run (Mach-O / ELF / PE magic).
  - Every refusal, including deny-listed env names and a relative `argv[0]`, writes a
    `session.spawn_rejected` audit event (aggregate `security`) plus a warn line. These are
    folded per token + code per minute. The folded count is written by the new operation
    timer `session.reject_flush` or at shutdown.
  - Not a defence against a same-user process: ADR 0003 "Update 2026-11-09" lists the known
    gaps.
- `aib-fixture-tree smoke-tree` / `smoke-wait`: a portable native program for the sessions smoke.
  The release smoke now runs it with `--fixture` instead of a Python helper.
- Seats (M1, spec 4.1 / 5 / 8): `POST /api/v1/seats` (`{"name"}`, 1–128 characters), `GET /api/v1/seats`,
  `GET /api/v1/seats/{id}`. A seat is stored in SQLite (migration 0002) together with its `seat.created`
  event in one transaction, so it is read back after a restart. A new seat is `CREATED`. Writes take an optional `Idempotency-Key` (1–128 of `A-Z a-z 0-9 - _ . :`):
  the same key and body replays the first answer with `Idempotent-Replayed: true` (also after a
  restart), another body is `409 idempotency_conflict`. New error codes `seat_not_found`,
  `idempotency_conflict`.
- Sessions of a seat (M1): `POST /api/v1/seats/{id}/sessions` (same body and answers as
  `POST /api/v1/sessions`; `404 seat_not_found` for an unknown seat) and `GET /api/v1/seats/{id}/sessions`
  (the stored rows, oldest first). Every session (both routes) is now stored in SQLite (migration 0003)
  with each of its events in one transaction; the stored form keeps only argv[0]'s file name and the
  argument count, never argv or env. Sessions gain `seat_id` (`null` on the preview.2 route).
  At start, aibd marks every session still `running`, or still holding a slot, from the previous run as
  `interrupted` (`ended_by: aibd_restart`, event `session.interrupted` with `processes_may_remain: true`);
  nothing is re-attached or restarted.
- Session output (preview.3): on macOS / Linux a session's stdout and stderr are kept, one
  `session.output` event per line (`{stream, line, cut}`) on the aggregate `<session id>/output`, one
  sequence for both streams, ending with `session.output_closed {stream, why}` per stream. They are on
  the global cursor and read with `GET /api/v1/sessions/{id}/output?after=&limit=` (also for a session
  of an earlier aibd run). A line over 256 KiB is cut (`cut: true`); after 32 MiB per session one
  `session.output_truncated` event and the rest is read and dropped. With Claude Code
  `--output-format stream-json` each line is one whole event, not a token delta. The text is never
  written to aibd's log. Windows sessions still start with null stdio (output not kept; UNVERIFIED).

## 0.2.0-preview.2 — 2026-11-09

- `/api/v1/sessions`: start, list, query and stop a program; stop takes the whole process tree
  (macOS process group, Windows Job). Details and limits: the preview.2 release notes.

- Sessions API (token only, loopback only): `POST /api/v1/sessions` starts a program in its own process
  group (absolute `argv[0]`, no PATH lookup; stdin is the null device; stdout / stderr: see session output
  above), `GET /api/v1/sessions[/{id}]`, `DELETE /api/v1/sessions/{id}?grace_ms=` stops the whole
  recorded tree and answers after the stop.
  - End states are honest: `exited` / `killed` only for a proven-clean stop; on macOS (never provable)
    a session ends `stop_unconfirmed` with the reason, survivors and blind spots. A session with a known
    survivor keeps its slot and a second DELETE stops it again.
  - At most 8 running at once (`AIBD_MAX_SESSIONS`, 1–64); the slot is reserved before the start.
  - When the root exits by itself, what it left is stopped once.
  - `aibd` stopping (Ctrl-C or SIGTERM) refuses new sessions and stops every running one first
    (10 s cap). If aibd itself is killed (`kill -9`, crash), macOS cannot stop what it started:
    known limit (UNVERIFIED).
  - Events: `session.started` (argv[0] file name + count only), `session.exited`, `session.killed`,
    `session.stop_unconfirmed`. env is never returned, logged or stored.
  - Windows: sessions run in a Job Object and a stop takes the whole Job (`killed` only when the Job
    emptied and every handle signaled); `aibd selfcheck` `process_management` is still `not_wired`.
- `aibd selfcheck`: `process_management` now really starts and stops one small tree (a shell with a
  child) and reports that stop's own answer. The stop comes only once the child reported it started
  (at most 3 s); if it never does, the row is `unverified` with reason `child_not_started`. macOS: no survivor seen = `unverified` with the reason
  (e.g. `observed_clean`), never `ok`; a survivor = `failed:tree_not_clean` (exit code 1). Windows:
  `not_wired` (no Windows check tree yet; the POSIX one is never tried there, even once Windows
  sessions are wired).

## 0.2.0-preview.1 — 2026-11-09

Preview build, not signed, does not replace the Python `aib`.

- `aibd --version` prints `aibd <version> <os>-<arch>`.
- `aibd selfcheck [--json]` lists what this build can do on this machine, one row per capability
  (`ok` / `failed:<tag>` / `unverified` / `unsupported` / `not_wired`); exit code 1 only when a row failed.
  - process management: library code only, `not_wired` (no endpoint starts processes yet);
  - Windows Job Object: `unverified` (GitHub's Windows runner only, no real machine);
  - macOS lineage (M1): `unverified` even when its start-up check passes, never reported clean.
- `aibd` with no argument starts the local server as before; an unknown argument exits 2 and starts nothing.
