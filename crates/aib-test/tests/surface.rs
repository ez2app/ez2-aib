//! Every door of Node, one by one, by a machine and not by who thought of it: each name a test can
//! call is either looked at by the recorder or on the list of those that were read and take nothing
//! from outside; and each way of reading a file is asked every question a change can answer
//! differently. A cell is "written down whole" or "cannot tell", never empty.

#![allow(clippy::unwrap_used)] // a bench that cannot be set up is a failed test

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

const HOOK: &str = include_str!("../hook/record.cjs");
/// The names the recorder looks at. One that goes from here went from the recorder too.
const WATCHED: &str = include_str!("watched-names.txt");

/// Run `script` in a Node that has the recorder in it; what it printed, and the trace.
fn node(script: &str, new: &str) -> (String, String) {
    let d = tempfile::tempdir().unwrap();
    // each time it cannot tell is said, not only the first
    let once = "if (!said.has(why)) { said.add(why); emit({ e: 'cannot', why }); }";
    assert!(HOOK.contains(once));
    let hook = HOOK.replace(once, "emit({ e: 'cannot', why });");
    std::fs::write(d.path().join("hook.cjs"), hook).unwrap();
    std::fs::write(d.path().join("s.cjs"), script).unwrap();
    std::fs::write(d.path().join("a.txt"), "one").unwrap();
    let trace = d.path().join("t.jsonl");
    std::fs::write(&trace, "").unwrap();
    let o = Command::new("node")
        .args(["--no-warnings", "s.cjs"])
        .current_dir(d.path())
        .env_remove("NODE_OPTIONS")
        .env("HOOK", d.path().join("hook.cjs"))
        .env("AIB_TEST_TRACE", &trace)
        .env("AIB_TEST_ROOT", d.path())
        .env("AIB_TEST_NEW", new)
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{out}\n{err}");
    (out, std::fs::read_to_string(trace).unwrap())
}

/// Lines `module.name` of what is another thing once the recorder is in, and `! name` for each of
/// these that says nothing when it is called.
const WALK: &str = r"
const real = require('fs'); const read = real.readFileSync; const T = process.env.AIB_TEST_TRACE;
const size = real.statSync; const put = real.writeFileSync;
const mods = ['fs','fs/promises','process','module','crypto','os','child_process','net','tls','dns','dns/promises','dgram','vm','v8','perf_hooks','worker_threads','util','buffer','test'];
const all = new Map();
const add = (m, of, n, k) => { const d = Object.getOwnPropertyDescriptor(of, n); if (d && (d.get || typeof d.value === 'function')) all.set(m + '.' + k, [of, n, d.get || d.value]); };
function walk(m, o) {
  for (const n of Object.getOwnPropertyNames(o)) {
    if (['constructor', 'prototype', 'caller', 'arguments'].includes(n)) continue;
    add(m, o, n, n);
    const d = Object.getOwnPropertyDescriptor(o, n); const v = m === 'globalThis' && d.get ? null : d.value;
    if (typeof v !== 'function' || !v.prototype || !/^[A-Z]/.test(n)) continue;
    for (const q of Object.getOwnPropertyNames(v.prototype)) if (q !== 'constructor') add(m, v.prototype, q, n + '#' + q);
  }
}
for (const m of mods) walk(m, require('node:' + m));
walk('globalThis', globalThis); walk('performance', Object.getPrototypeOf(performance)); walk('Math', Math); walk('Date', Date); walk('Intl', Intl);
require(process.env.HOOK);
let p = ''; let nth = 0; const none = () => {};
const args = {
  'process.kill': [process.ppid, 0], 'process.getBuiltinModule': ['node:sqlite'], 'process.chdir': ['no-such-folder'],
  'net.Server#listen': [45671], 'child_process.spawnSync': ['git', ['--version']], 'child_process.execFileSync': ['git', ['--version']],
  'child_process.execSync': ['git --version'], 'util.getCallSites': [1, { sourceMap: true }], 'module._resolveFilename': ['./a.txt', module],
  'module.findPackageJSON': ['./a.txt', __filename],
};
for (const n of ['read', 'readv', 'write', 'writev', 'ftruncate']) for (const q of [n, n + 'Sync']) args['fs.' + q] = [987654, []]; // a number nobody here opened
const self = { 'net.Server#listen': () => new (require('net').Server)(), 'child_process.ChildProcess#spawn': null };
const lines = () => size(T).size;
const skip = new Set(['fs.close', 'fs.closeSync', 'process.reallyExit', 'process.execArgv', 'child_process.ChildProcess#spawn', 'process.emit', 'process.setuid', 'process.setgid', 'process.seteuid', 'process.setegid', 'process.setgroups', 'process.initgroups']);
process.on('uncaughtException', none); process.on('unhandledRejection', none);
const it = (async () => {
  for (const [k, [of, n, was]] of all) {
    const d = Object.getOwnPropertyDescriptor(of, n); const is = d && (d.get || d.value);
    if (is === was) continue;
    console.log(k);
    if (skip.has(k)) continue;
    p = 'f' + nth++; put(p, 'one'); // one nobody asked about
    if (k === 'os.homedir') { delete process.env.HOME; delete process.env.USERPROFILE; } // only then it asks the system
    const a = args[k] || (k.startsWith('fs') ? [p, p + '-2'] : []);
    const at = lines();
    const tries = [() => (d.get ? Reflect.get(of, n, of) : Reflect.apply(is, self[k] ? self[k]() : of, k.startsWith('fs.') && !n.endsWith('Sync') ? [...a, none] : a)), () => Reflect.apply(is, of, [a[0], none]), () => new is(...a), () => new is(none)];
    for (const t of tries) { try { const r = t(); if (r && r.then) await r.catch(none); if (r && r.close) r.close(none); if (r && r.unref) r.unref(); } catch {} if (lines() > at) break; }
    if (lines() === at) console.log('! ' + k);
  }
})();
it.then(() => process.exit(0));
";

#[test]
fn every_name_is_looked_at_or_was_read() {
    let (out, _) = node(WALK, "");
    let (silent, seen): (Vec<&str>, Vec<&str>) = out.lines().partition(|l| l.starts_with("! "));
    if std::env::var_os("AIB_TEST_PRINT_NAMES").is_some() {
        println!("{out}");
    }
    assert!(silent.is_empty(), "says nothing when called: {silent:?}");
    let seen: BTreeSet<&str> = seen.into_iter().collect();
    let listed: BTreeSet<&str> = WATCHED.split_whitespace().collect();
    let more: Vec<_> = seen.difference(&listed).collect();
    assert!(more.is_empty(), "not in tests/watched-names.txt: {more:?}");
    // a name on the list that this Node has, and the recorder left alone
    let had = Command::new("node")
        .args(["-p", "process.versions.node.split('.')[0]"])
        .env_remove("NODE_OPTIONS")
        .output()
        .unwrap();
    let major = String::from_utf8_lossy(&had.stdout).trim().to_owned();
    let gone: Vec<_> = listed.difference(&seen).collect();
    for g in gone {
        let (m, n) = g.split_once('.').unwrap();
        let (c, q) = n.split_once('#').map_or((n, ""), |(c, q)| (c, q));
        let ask = format!(
            "const m='{m}';const o=m==='performance'?Object.getPrototypeOf(performance):globalThis[m]||(m==='globalThis'?globalThis:require('node:'+m));const of='{q}'?(o['{c}']||{{}}).prototype:o;console.log(!!of&&Object.hasOwn(of,'{q}'||'{c}'))"
        );
        let o = Command::new("node")
            .args(["--no-warnings", "-e", &ask])
            .env_remove("NODE_OPTIONS")
            .output()
            .unwrap();
        assert_ne!(
            String::from_utf8_lossy(&o.stdout).trim(),
            "true",
            "{g} is there in Node {major}, and the recorder does not look at it"
        );
    }
}

/// Another Node can do more: a name nobody has read is "cannot tell" by itself.
#[test]
fn a_name_that_is_new_cannot_be_told() {
    let s = "require(process.env.HOOK); const path = require('node:path'); const util = require('node:util');
        structuredClone(1); path.basename('a'); new util.TextDecoder().decode(new Uint8Array(1)); require('node:fs').fsyncSync; crypto.subtle;";
    let new = "globalThis.structuredClone,path.basename,util.TextDecoder#decode,fs.fsyncSync,globalThis.crypto,zlib.never";
    let (_, trace) = node(s, new);
    for want in [
        "new:globalThis.structuredClone",
        "new:path.basename",
        "new:util.TextDecoder#decode",
        "new:globalThis.crypto",
    ] {
        assert!(trace.contains(want), "{want}: {trace}");
    }
    assert!(
        !trace.contains("fsync") && !trace.contains("zlib"),
        "only what is used"
    );
    assert!(node("require(process.env.HOOK)", "*")
        .1
        .contains("new-node"));
}

/// The list of names is the one of the Nodes this was tested with.
#[test]
fn this_node_has_nothing_new() {
    let new = aib_test::node::ask_new_names(Path::new("node"), Path::new("."));
    assert_eq!(
        new, "",
        "look at each: does it read something from outside? Then src/known-names.txt"
    );
}
