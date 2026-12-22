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
let a: Answer = p.why(&it, Level::Dev);                   // runs nothing
let row: Row = p.run_one(&it, &opts, &mut on_event)?;     // one item
let sum: Summary = p.run(&items, &opts, &mut on_event)?;  // in the order given, never re-ordered

pub fn decide(history: &History, item: &Item, now: &Now) -> Answer;   // the one place that says "use again"
```

- `Item { id, file, runner }`. `id` is a sha256 of the runner, the file's place in the project and its
  bytes: not a name, not a number in a list.
- `Runner::{Node, Python, Command(Vec<String>)}`; `{file}` in a command is the item's path.
- `Opts { level, fresh, stop: Stop::{Never, FirstRed}, timeout }`.
- `Level::{Dev, Release}`; `Level::parse` turns every word it does not know into `Release`. On
  `Release`, `decide` is not called, nothing is used again and no recorder is put in the tests.

## Command

```text
aib-test list [--root DIR] [--json] [FILE…]
aib-test why  [--root DIR] [--json] [FILE…]
aib-test run  [--root DIR] [--json] [--level dev|release] [--fresh] [--stop-at-red] [--timeout S] [FILE…]
```

No FILE = every test found. `--ids FILE` (`-` = stdin) gives ids, one a line, in the order to run them.

| exit | means |
|---|---|
| 0 | every item passed or was used again |
| 1 | at least one did not pass |
| 2 | wrong use, or no test found |
| 3 | the ledger could not be read or written |
| 4 | none failed, but at least one was not run |

## Events (`--json`: one JSON object a line, on stdout)

```json
{"v":1,"kind":"item","id":"…","file":"tests/a.test.mjs","runner":"node"}
{"v":1,"kind":"state","at":"2026-12-22T07:40:00.123Z","id":"…","file":"tests/a.test.mjs","state":"wait","why":"file-changed","detail":["src/cart.ts"]}
{"v":1,"kind":"state","at":"…","id":"…","file":"…","state":"run","usual_s":1.2}
{"v":1,"kind":"state","at":"…","id":"…","file":"…","state":"miss","why":"failed","seconds":0.8,"cells":{"ran":5,"failed":1,"skipped":0},"fails":[{"name":"minimum counts the exact amount","file":"tests/coupon.test.ts","line":5,"expected":"900","actual":"1000","message":"…"}]}
{"v":1,"kind":"state","at":"…","id":"…","file":"…","state":"reused","why":"same","read":23,"from":"2026-12-22T06:03:00.000Z"}
{"v":1,"kind":"summary","at":"…","level":"dev","total":3,"wait":0,"reused":1,"base":0,"run":0,"bit":1,"miss":1,"wrong":0,"norun":0,"release_ok":false,"exit":1}
```

The eight states are the ones of the per-knife design, so one page can show both: `wait` `reused`
`base` `run` `bit` (passed) `miss` (did not pass) `wrong` `norun`. A plain test never is `base` or
`wrong`; they are there so that the eight always add up to `total`. A field a tool did not give is
left out, never guessed. Readers skip fields and kinds they do not know.

`why`:

| with | codes |
|---|---|
| `wait` | `release` `fresh` `marked` `never-ran` `record-bad` `interrupted` `last-not-green` `nothing-ran` `had-skips` `unstable` `test-changed` `tool-changed` `env-changed` `cannot-tell` `expired` `file-changed` `folder-changed` `new-file` `date-passed` |
| `reused` | `same` |
| `miss` | `failed` `changed-project` |
| `norun` | `timed-out` `not-started` `nothing-ran` `stopped` `tree-changed` |

`cannot-tell` carries what could not be told in `detail`: `clock` `random` `network` `program:<name>`
`worker` `native-addon` `builtin:<name>` `machine` `writes-outside` `ended-early` `no-recorder` …

## Ledger

`<aib state>/aib2-test/<project>/dev.jsonl` and `release.jsonl`, through `crates/aib-ledger`: a `run` line
before an item starts, a `row` line when it ends (used again or really run; files, folders and names
asked for but not there; the names of the settings, never their values; why it could not be told; the
tool's version; seconds). A line with a time in the future is a bad line.
