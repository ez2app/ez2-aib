# aib-test

`aib test` in Rust: runs a project's tests, says at every moment where each one stands, and uses the
last green again only when nothing the test read has changed. Anything it cannot tell is run.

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

A test that changes a file git follows did not pass (`changed-project`). The file is put back if it
still holds what the test left there; if not, somebody else may have written it, and it stays. The
other bytes are kept for two weeks in `aside/` beside the ledger, and the message says where. A change
made in a way that is not seen (another program, a whole folder at once) is `tree-changed`: no green,
and nothing is put back.

A round that was killed is cleared up by the next one, as soon as nothing of it still runs.

## What a test can notice

`NODE_OPTIONS` and `AIB_TEST_*` in its settings, one more file in `require.cache` and one more open
file; the two lines Node prints above an error nobody caught are the recorder's (the stack under them
is as it was). A test that asks about these is red at `dev` and green at `release`. At both levels
Node's own report flags are in `process.execArgv` of what the test forks.

## What it does not see

The hour an http server of the test's own puts in its `date` header; the number of its process
(`process.pid`); when a file was last read. A test whose result hangs on one of these can be used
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

## Verified on

Linux with Node 22 and 24. macOS and Windows: `not_yet_mac_verified`, `not_yet_windows_verified`.
