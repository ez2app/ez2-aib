# aib-test

`aib test` in Rust: runs a project's tests, says at every moment where each one stands, and uses the
last green again only when nothing at all has changed. Anything it cannot tell is run.

**State (2026-12-22): on Linux a caller may act on `reused`.** Seven reviews by AI looked for a way
past it; the last, with 61 new cases and 84 random suites, found no wrong reuse. How a person's files
are looked after ("The project's own files" below) took nine more; the last, with 35 new cases and
72 random ones, found none lost without a word outside the limits listed there. Not on macOS or
Windows yet, where nothing has been built or tested: show the answer there and run the test all the
same.

## When a green is used again

Two things have to say so, and it is decided in one place (`decide`):

1. **The whole project is what it was** when the round of that green began (`src/whole.rs`): every name,
   kind, right and byte in it, `node_modules`, `.env` and built files too, all but `.git`; also the
   settings, the command, the Node and what it is built with. One other letter anywhere, and
   everything runs (`project-changed`).
2. **The record of what the test read** holds nothing that has changed outside the project and nothing it
   could not tell: the clock, chance, the network, other programs.

The record alone could save far more, since it knows which tests a change touches. The first four reviews each
found ways past it, so for now (decided 12-22) it is only shown: `"by_record":true` on a `wait` = it
would have used the green again. That test is run, and `forecast` says whether that would have been
right (`held`, `wrong`); the summary counts both. When that has been right for long enough, the first
condition can go.

So what is saved now is a round run again with nothing changed, and one taken up after it was stopped.

One library (`aib_test`) and one command (`aib-test`), the same thing twice: call the library, never
read the command's text for people.

## Library

```rust
let mut p = aib_test::Project::open(root, state_dir)?;    // the ledger lives outside the project
let items: Vec<Item> = p.list(&[])?;                      // what there is to run; runs nothing
let it = p.item("tests/a.test.mjs", Runner::Node)?;       // or one the caller names itself
let a: Answer = p.why(&it, Level::Dev)?;                  // runs no test (looks at everything anew)
let all: Vec<Answer> = p.why_all(&items, Level::Dev)?;    // the same for many, looking once
let row: Row = p.run_one(&it, &opts, &mut on_event)?;     // one item
let mut r = p.round();                                    // one after another, looking once
let row: Row = r.one(&it, &opts, &mut on_event)?;
let again: Vec<Item> = r.end();                           // no longer true: run these, and ask again until none comes
let rows: Vec<Row> = r.many(&items, 4, &opts, &mut on_event)?;   // up to 4 at once; the rows in the order of items
let sum: Summary = p.run(&items, &opts, &mut on_event)?;  // in the order given, never re-ordered
let sum: Summary = p.run_lanes(&items, 4, &opts, &mut on_event)?;   // the same with up to 4 at once

pub fn decide(history: &History, item: &Item, now: &Now) -> Answer;   // the one place that says "use again"
```

- `Item { id, file, runner }`. `id` is a sha256 of the runner, the file's place in the project and its
  bytes: not a name, not a number in a list.
- `Runner::{Node, Python, Command(Vec<String>)}`; `{file}` in a command is the item's path. Only
  `Node` (files that use `node:test`) is ever used again. Python, vitest, jest, mocha and any other
  command run every time: nothing here sees what they read. The same file with two commands is two
  items, each with its own history.
- `why`, `why_all`, `run_one` and `run` each look at the project anew when they begin, so one `Project`
  may stay open. A test that is red at the end of `run` because it ran after others it stands before (it was
  used again first, and then no longer could be) is not called red yet: all are run once more in the order
  given (`in-order`), unless one of them did not pass before that or changed what git follows. Many items:
  `run` and `why_all`, which read the project once, not once an item.
- `round`, for a caller that names the next item only when it has seen the last answer: it looks once at its
  beginning, and `end` looks once more. A file changed in between is found there and not before, so no
  `reused` of a round holds until `end` gives nothing back: what it gives is run in the same round
  (`one`), and then it is asked again. What really ran while the project changed is not used again.
- `Opts { level, fresh, stop: Stop::{Never, FirstRed}, timeout }`.
- `Level::{Dev, Release}`; `Level::parse` turns every word it does not know into `Release`. On
  `Release`, `decide` is not called, nothing is used again and no recorder is put in the tests.

## Command

```text
aib-test list [--root DIR] [--json] [FILE…]
aib-test why  [--root DIR] [--json] [FILE…]
aib-test run  [--root DIR] [--json] [--level dev|release] [--fresh] [--stop-at-red] [--timeout S] [--lanes N|auto] [--] [FILE…]
```

No `--root` = the nearest folder up from here with a `package.json`, `.git`, `pyproject.toml` or
`composer.json`. No FILE = every test found (in a git project, among the files git has or would add). `--ids FILE` (`-` = stdin) gives ids, one a line, in the order to run them.

| exit | means |
|---|---|
| 0 | every item passed or was used again |
| 1 | at least one did not pass |
| 2 | wrong use, or no test found |
| 3 | the ledger could not be read or written; the answers were given all the same |
| 4 | none failed, but at least one was not run |

## Events (`--json`: one JSON object a line, on stdout)

```json
{"v":1,"kind":"item","id":"…","file":"tests/a.test.mjs","runner":"node"}
{"v":1,"kind":"state","at":"2026-12-22T07:40:00.123Z","id":"…","file":"tests/a.test.mjs","state":"wait","why":"file-changed","detail":["src/cart.ts"]}
{"v":1,"kind":"state","at":"…","id":"…","file":"…","state":"run","usual_s":1.2}
{"v":1,"kind":"state","at":"…","id":"…","file":"…","state":"miss","why":"failed","seconds":0.8,"cells":{"ran":5,"failed":1,"skipped":0},"fails":[{"name":"minimum counts the exact amount","file":"tests/coupon.test.ts","line":5,"expected":"900","actual":"1000","message":"…"}]}
{"v":1,"kind":"state","at":"…","id":"…","file":"…","state":"reused","why":"same","read":23,"from":"2026-12-22T06:03:00.000Z"}
{"v":1,"kind":"summary","at":"…","level":"dev","total":3,"wait":0,"reused":1,"base":0,"run":0,"bit":1,"miss":1,"wrong":0,"norun":0,"skipped_cells":0,"uncounted":0,"forecast_held":0,"forecast_wrong":0,"release_ok":false,"exit":1}
```

The eight states are the ones of the per-knife design, so one page can show both: `wait` `reused`
`base` `run` `bit` (passed) `miss` (did not pass) `wrong` `norun`. A plain test never is `base` or
`wrong`; they are there so that the eight always add up to `total`. A field a tool did not give is
left out, never guessed: no `cells` = the program gave no counts we know, and only its exit was
looked at. `output` is the end of what a red one printed (of its first 8 MiB). Readers skip fields and kinds they do not know.

Items left over after `--stop-at-red` get no event of their own; they are the `wait` of the summary.
`release_ok` = every item really ran at release level and passed; look at `skipped_cells` (cases left
out inside them) and `uncounted` (items known by their exit alone) beside it.

`{"v":1,"kind":"note","text":"…"}` can come at any time: something a person should hear that is no state of
a test, as below.

`why`:

| with | codes |
|---|---|
| `wait` | `release` `fresh` `in-order` `marked` `never-ran` `record-bad` `interrupted` `last-not-green` `nothing-ran` `had-skips` `unstable` `test-changed` `tool-changed` `env-changed` `cannot-tell` `expired` `file-changed` `folder-changed` `new-file` `date-passed` `project-changed` |
| `reused` | `same` |
| `miss` | `failed` `changed-project` `timed-out` (a case had already failed) |
| `norun` | `red-together` `changed-together` `ran-beside` `out-of-order` `lane-lost` (only on several lanes) `timed-out` `not-started` `nothing-ran` `stopped` `tree-changed` `not-here` (the file says `aib: needs darwin`, `linux`, `windows` or `tool:<program>`) |

`cannot-tell` carries what could not be told in `detail`: `clock` `random` `network` `program:<name>`
`worker` `native-addon` `builtin:<name>` `machine` `fixed-port` `unresolved`
`source-maps` `signal` `v8-flags` `writes-outside` `changed-while-running` `ended-early` `no-recorder` … New ones may come: show them as
they are.

## Several at once (`many`, `run_lanes`, `--lanes`)

For who writes a program on top of it: `INTERFACE-lanes.md` (zh-TW).

One lane is as it was, line for line. With more, two things hold. **Only files whose last run is on record and
kept to itself run beside each other; every other one runs alone, in its place in the list**: after all that stand
before it, before all that stand after it, so what one makes for the next one is there as on one lane. And **a run
beside others counts when it is green and nothing says that it was disturbed; every other one is made again, alone,
and that one counts.** One file has one `run` line, one `row` line and one last event, whichever run it is of (but see
"For the first time").

What sends a run back to be made alone:

| what is seen | which |
|---|---|
| it did not pass, or its time was up | it |
| something git follows, the index or the commit is another than before (looked at before the first start and after every end), or git no longer answers | all that ran in that time, whoever did it |
| another one that ran beside it hung, and was ended: it can have left something half done | each one beside it |
| what it read is not so any more at its end | it |

**What keeps to itself** writes, makes, moves and takes away only in temporary folders of its own (`mkdtemp`), starts no
program and no worker, uses no network, takes no port by its number, sends no signal, and lists no folder outside the
project (others make theirs there). Through links too: before each such line the recorder asks where the name leads.

**What runs beside nobody**: a file with no record yet, or whose test file is another one than in its last run; one
that did not keep to itself in its last run; every command but Node; everything at `--level release`, where no
recorder is put in. So a first run, and a release, take as long on many lanes as on one, and a checkout that keeps no
state folder is a first run each time. This only says when a file runs, never what counts.

**For the first time** a test does not keep to itself, though its file is the same (a module it uses is another one,
or a file that it reads), while others run beside it: those that stand before it may have met what only those behind
it should, those behind it may have missed it, and what they in turn would have made is not there. A second run would
only find what the first one left. So nothing more is begun (`wait`), and all that were not done when it began, all
behind it and it itself are `norun` with `out-of-order`: no red and no green, with a `note` once. One behind it may
have been told as green or as used again before that: a second event says so, and the last one counts. The exit is 4
(or 1 for a red that stands). What was used again is looked at once more then, and not run. The next run asks each of
this list one after another, once (`alone/all` holds their names until they ran so): one change costs one such round,
however many files it makes write. One that was seen to change what git follows is `changed-project`.

- **So what gains is tests that only read and compute, or that keep what they write in a folder from `mkdtemp`.**
  A file that writes is a wall: those before it end first. Where every file writes, many lanes take as long as one.
- **`together`** on the row and the event says why it is the second run: `red-together` (not green beside
  others, green alone; also told as a `note`), `changed-together`, or `ran-beside` (only that beside it ran one
  that hung; nothing that it read was seen to change). Red alone is a plain red.
- `red-together` is kept (`alone/` beside the ledger): that file is run alone from then on, until the file
  changes. That green is not used again (`cannot-tell`: `red-together`); the next one alone may be. One that
  uses a folder with a fixed name outside the project, or lists one, is kept there too, without that word.
- **A followed file that is not as it was before they began, though all of them kept to themselves** (a formatter, a
  person at work, a commit): all that ran at that time are `norun` with `tree-changed` and the file's name. So the exit
  is never 0. The file stays as it is: aib-test never writes to the project.
- A green one is told when all that ran beside it have ended, since one of them may still start a program.
- The sum of the whole project is asked as before: once before the first start and at the end of the round.
- `--stop-at-red`: a red one is run alone first, nothing new begins meanwhile, and it stops when it is red
  then. Others that were waiting to be run alone are `norun` with that word, which takes their last green away.
- What was not begun (a stop, a first red, a thread of ours that broke) gives a row `wait` with `stopped`,
  `first-red`, `out-of-order` or `lane-lost`: no event, no line in the ledger, and part of `wait` in the summary.
- Where git does not answer at all, they run one after another.
- A file one test left behind may be told as a `note` when another one writes over it in the same moment.

## The project's own files

aib-test never writes to the project. A test that changes a file git follows did not pass
(`changed-project`); the file stays as the test left it, because nothing here can prove that no person
wrote to it since. What it held before is kept for two weeks in `aside/` beside the ledger, and the
message says where.

A file that was there and that git does not follow (not added yet, ignored, or no git at all) is kept in
the same way and told as a `note`, and the test stays what it was; over three at once are one line. Not
told, since it is most likely output and no work of anybody: a file that is still just what a test had
left there, what this run itself made while a program that nobody can see through was at work, what is in
a folder that this very test made, and bytes of that file that are kept already. Nobody can be sure of
that, so a copy of those stays too, in `output-before/` beside the ledger, for two weeks and up to 256 MB
(those over 1 MB go first, then those over 64 KB, then the oldest). A file is missing and nothing was said: look there. No copy is made
only of what the test process itself wrote a moment ago and nobody has touched since. A folder that
is removed or copied over at once is kept file by file, up to 5,000 files or 256 MB a call; one that is
too big does not take the others with it, and what could not be kept is told, though nobody has it then.

`aside/` holds 1 GiB at most: over that the oldest copies go early, those over 1 MiB first, and that is
told with their names (the first twenty). Bytes that are met again begin their two weeks anew, in the
same place.

Not looked after:

- **`--level release`:** it runs the tests with nothing put in, so nothing is kept and nothing is told
  of files git does not follow.
- **Outside the project:** also where a link in the project leads out; and of a copy of over 5,000 files to a
  folder outside, what comes back into the project through a link.
- **What runs without the recorder:** Python, vitest, jest, mocha and any other command.
- **What another program, a `Worker` or `node:sqlite` writes:** it is not seen. That goes for a Node too,
  when the test starts it with settings that leave out the `NODE_OPTIONS` it got itself (`env: { PATH }`,
  as tests of a command often do); this is told once for a project. A copy made after that holds what the program left.
  A file that programs, workers or native code in a test leave changed, or take away, twice is output from
  the third time on: what is saved there later goes untold when such a test takes it, and the copy is in
  `output-before/`. What there is no copy of is told each time.
- **What the recorder says it could not see:** that is told once for a test file.
- **A save in the very moment of a write:** within the call of the test that writes the same file.
- **A file over 256 MB:** no copy, which would take seconds; that is told.

After a release, or a plain `node` run, output that differs is told once more: nobody knows whose it is.

A change to a followed file that was not seen being made (another program, a worker, a database) is
`tree-changed`: no green, and nothing could be kept. Of an unseen change to a file git does not follow
nothing is said.

After a round that was killed, the next one keeps those first bytes too and says so once, as soon as
nothing of the old round still runs. Where they cannot be put aside they stay in the round's own folder,
and the message names that.

## What a test can notice

`NODE_OPTIONS` and `AIB_TEST_*` in its settings, one more file in `require.cache` and one more open
file; that `Date` and the functions looked at are not Node's own when their source is asked for; the two lines Node prints above an error nobody caught are the recorder's (the stack under them
is as it was); that a promise of `fs.promises` which is refused at once is so one turn of the queue
later; and that a `FileHandle` has `write`, `writeFile` and the like as names of its own. A test that asks about these is red at `dev` and green at `release`. At both levels
Node's own report flags are in `process.execArgv` of what the test forks.

## How it is known that nothing is missed

For the record (2 above), not by thinking of every case. Three lists are checked by a machine, in Node
22 and 24:

- `tests/matrix.rs`: about 1,070 ways to read a file (every reading function of `fs`, by return value,
  by callback, by promise, as a stream; six kinds of thing; four ways to write the path), and then 25
  changes to each. Wherever a plain Node says something else than before, the last green must not stand.
- `tests/surface.rs`: every name a test can call in Node (`src/known-names.txt`, about 3,300) is either
  watched (`tests/watched-names.txt`, 287) or was read and takes nothing from outside. A name that is
  not on the list, in a later Node, is `cannot-tell` by itself (`new:<name>`). Not yet covered: statics
  of classes, symbol keys and objects inside objects.
- `tests/review.rs`: each wrong reuse four reviews found, kept as a question.

## What it does not see

The hour an http server of the test's own puts in its `date` header; the numbers the system deals out
(`process.pid`, a free port, whether there is IPv6); how long something took, asked by
`setTimeout()._idleStart` or `Atomics.wait`; what memory held before (`Buffer.allocUnsafe`); when something is
collected (`WeakRef`); a file changed and changed back while its test ran, by a way the recorder missed; when a file was last read; how many files may be open; which login this is
(`XDG_SESSION_ID`, `SSH_AUTH_SOCK` and four like it count only as there or not; `SHLVL`, `TMUX` and others
of one window are taken away at `dev`, not at `release`). A test that is now green and now red with nothing changed, as one that races a time limit of its own, looks
like any other until both have been seen; from then on it is run (`unstable`), a red in a release
counting too. A test whose result hangs on one of these can be used
again although it would now be red; it stands at most 14 days, and a release runs it.

## Ledger

`<aib state>/aib2-test/<project>/dev.jsonl` and `release.jsonl`, through `crates/aib-ledger`: a `run` line
before an item starts, a `row` line when it ends (used again or really run; files, folders and names
asked for but not there; the names of the settings, each with a salted sum of its value; why it could not be told; the
tool's version; seconds). A line with a time in the future is a bad line.

Values of settings whose names say they are secret (`…KEY`, `…TOKEN`, `…SECRET`, …) are taken out of
messages and output before they are written or said: `[MY_TOKEN]`.

## What it costs

The recorder adds about 40 ms to every Node that starts, so a first round takes longer than without,
and tests of a few milliseconds gain little. What is saved is the whole time of each test used again.

On several lanes one more `git status` for each end (several ends at one moment share it), and one run more for
each file in the table above. In the first round that is every file that starts a program or writes, and every one
beside it. After each end what it did is compared with what those beside it read, on the caller's thread: a test that
touches thousands of files costs there about as much as reading its record.

Reading the whole project, twice a round: a `why` takes 0.07 s in all for 840 files (7 MB), about 1 s for 64,000 files
(1.8 GB), on 4 cores with the files already in memory; a first look at a slow disk takes longer (not measured).

## Next: PHP

One small PHP file in PHP tests is allowed too (12-22), on the same terms as the one for Node: it only
writes down what was read, all judging stays in Rust, it goes through a safety review, and what it
cannot tell is run. Not begun; Node comes first. Python has no such file: every Python test runs every
time.

## Verified on

Linux with Node 22 and 24. macOS and Windows: `not_yet_mac_verified`, `not_yet_windows_verified`.
