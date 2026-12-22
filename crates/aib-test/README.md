# aib-test

`aib test` in Rust: runs a project's tests, says at every moment where each one stands, and uses the
last green again only when nothing the test read has changed. Anything it cannot tell is run.

**State (2026-12-22): show the answer, do not act on it.** The fourth review of `a1f0bcbb` found cases
still to be fixed, so until this line is gone callers may display "can be used again" but run the test
all the same. Built and tested on Linux only.

One library (`aib_test`) and one command (`aib-test`), the same thing twice: call the library, never
read the command's text for people.

## Library

```rust
let mut p = aib_test::Project::open(root, state_dir)?;    // the ledger lives outside the project
let items: Vec<Item> = p.list(&[])?;                      // what there is to run; runs nothing
let it = p.item("tests/a.test.mjs", Runner::Node)?;       // or one the caller names itself
let a: Answer = p.why(&it, Level::Dev)?;                  // runs no test (asks Node its version once)
let row: Row = p.run_one(&it, &opts, &mut on_event)?;     // one item
let sum: Summary = p.run(&items, &opts, &mut on_event)?;  // in the order given, never re-ordered

pub fn decide(history: &History, item: &Item, now: &Now) -> Answer;   // the one place that says "use again"
```

- `Item { id, file, runner }`. `id` is a sha256 of the runner, the file's place in the project and its
  bytes: not a name, not a number in a list.
- `Runner::{Node, Python, Command(Vec<String>)}`; `{file}` in a command is the item's path. Only
  `Node` (files that use `node:test`) is ever used again. Python, vitest, jest, mocha and any other
  command run every time: nothing here sees what they read. The same file with two commands is two
  items, each with its own history.
- `Opts { level, fresh, stop: Stop::{Never, FirstRed}, timeout }`.
- `Level::{Dev, Release}`; `Level::parse` turns every word it does not know into `Release`. On
  `Release`, `decide` is not called, nothing is used again and no recorder is put in the tests.

## Command

```text
aib-test list [--root DIR] [--json] [FILE…]
aib-test why  [--root DIR] [--json] [FILE…]
aib-test run  [--root DIR] [--json] [--level dev|release] [--fresh] [--stop-at-red] [--timeout S] [FILE…]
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
{"v":1,"kind":"summary","at":"…","level":"dev","total":3,"wait":0,"reused":1,"base":0,"run":0,"bit":1,"miss":1,"wrong":0,"norun":0,"skipped_cells":0,"uncounted":0,"release_ok":false,"exit":1}
```

The eight states are the ones of the per-knife design, so one page can show both: `wait` `reused`
`base` `run` `bit` (passed) `miss` (did not pass) `wrong` `norun`. A plain test never is `base` or
`wrong`; they are there so that the eight always add up to `total`. A field a tool did not give is
left out, never guessed: no `cells` = the program gave no counts we know, and only its exit was
looked at. `output` is the end of what a red one printed (of its first 8 MiB). Readers skip fields and kinds they do not know.

Items left over after `--stop-at-red` get no event of their own; they are the `wait` of the summary.
`release_ok` = every item really ran at release level and passed; look at `skipped_cells` (cases left
out inside them) and `uncounted` (items known by their exit alone) beside it.

`why`:

| with | codes |
|---|---|
| `wait` | `release` `fresh` `marked` `never-ran` `record-bad` `interrupted` `last-not-green` `nothing-ran` `had-skips` `unstable` `test-changed` `tool-changed` `env-changed` `cannot-tell` `expired` `file-changed` `folder-changed` `new-file` `date-passed` |
| `reused` | `same` |
| `miss` | `failed` `changed-project` `timed-out` (a case had already failed) |
| `norun` | `timed-out` `not-started` `nothing-ran` `stopped` `tree-changed` `not-here` (the file says `aib: needs darwin`, `linux`, `windows` or `tool:<program>`) |

`cannot-tell` carries what could not be told in `detail`: `clock` `random` `network` `program:<name>`
`worker` `native-addon` `builtin:<name>` `machine` `fixed-port` `unresolved`
`source-maps` `writes-outside` `changed-while-running` `ended-early` `no-recorder` … New ones may come: show them as
they are.

## The project's own files

aib-test never writes to the project. A test that changes a file git follows did not pass
(`changed-project`); the file stays as the test left it, because nothing here can prove that no person
wrote to it since. What it held before is kept for two weeks in `aside/` beside the ledger, and the
message says where. A change made in a way that is not seen (another program, a whole folder at once)
is `tree-changed`: no green, and nothing was kept.

After a round that was killed, the next one keeps those first bytes too and says so once (`"kind":"note"`,
or a line on stderr), as soon as nothing of the old round still runs.

## What a test can notice

`NODE_OPTIONS` and `AIB_TEST_*` in its settings, one more file in `require.cache` and one more open
file; that `Date` and the functions looked at are not Node's own when their source is asked for; the two lines Node prints above an error nobody caught are the recorder's (the stack under them
is as it was). A test that asks about these is red at `dev` and green at `release`. At both levels
Node's own report flags are in `process.execArgv` of what the test forks.

## How it is known that nothing is missed

Not by thinking of every case. Three lists are checked by a machine, in Node 22 and 24:

- `tests/matrix.rs`: about 1,070 ways to read a file (every reading function of `fs`, by return value,
  by callback, by promise, as a stream; six kinds of thing; four ways to write the path), and then 25
  changes to each. Wherever a plain Node says something else than before, the last green must not stand.
- `tests/surface.rs`: every name a test can call in Node (`src/known-names.txt`, about 3,300) is either
  watched (`tests/watched-names.txt`, 278) or was read and takes nothing from outside. A name that is
  not on the list, in a later Node, is `cannot-tell` by itself (`new:<name>`). Not yet covered: statics
  of classes, symbol keys and objects inside objects.
- `tests/review.rs`: each wrong reuse three reviews found, kept as a question.

## What it does not see

The hour an http server of the test's own puts in its `date` header; the numbers the system deals out
(`process.pid`, a free port); when a file was last read; how many files may be open; which login this is
(`XDG_SESSION_ID`, `SSH_AUTH_SOCK` and four like it count only as there or not; `SHLVL`, `TMUX` and others
of one window are taken away). A test whose result hangs on one of these can be used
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

## Next: PHP

One small PHP file in PHP tests is allowed too (12-22), on the same terms as the one for Node: it only
writes down what was read, all judging stays in Rust, it goes through a safety review, and what it
cannot tell is run. Not begun; Node comes first. Python has no such file: every Python test runs every
time.

## Verified on

Linux with Node 22 and 24. macOS and Windows: `not_yet_mac_verified`, `not_yet_windows_verified`.
