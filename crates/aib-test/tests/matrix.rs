//! Every way to read a file, in every way to call it, on every kind of thing, and then every change:
//! where a plain run would say something else than before, the last green must not stand. Nobody
//! writes down here what should happen; a plain Node is asked.

#![allow(clippy::unwrap_used)] // a bench that cannot be set up is a failed test

use aib_test::{Level, Opts, Project, Runner};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

/// `ways()` = the names of all cases, `run(case)` = what it says as text, `build()` = the things
/// they look at, `change(n)` = one change done to all of them.
const LIB: &str = r"
const fs = require('fs'), path = require('path'), os = require('os'), util = require('util'), url = require('url');
const R = __dirname, F = fs.promises;
const KINDS = ['file', 'dir', 'linkf', 'linkd', 'none', 'dead'];
const under = (d, p = '') => fs.readdirSync(d, { withFileTypes: true }).flatMap((e) => { const q = p + e.name, a = d + '/' + e.name; return e.isDirectory() ? [q + '/', ...under(a, q + '/')] : [q + '=' + (e.isFile() ? fs.readFileSync(a, 'utf8') + (fs.statSync(a).mode & 0o111 ? '*' : '') : '?')]; });
const inTmp = async (f) => { const t = fs.mkdtempSync(os.tmpdir() + '/w-'); try { return await f(t + '/c', t); } finally { fs.rmSync(t, { recursive: true, force: true }); } };
const all = (s) => { const o = {}; for (const k of ['dev', 'mode', 'nlink', 'uid', 'gid', 'rdev', 'size', 'blocks', 'mtimeMs']) o[k] = String(s[k]); return o; };
const stats = { all, file: (s) => s.isFile(), dir: (s) => s.isDirectory(), link: (s) => s.isSymbolicLink(), size: (s) => String(s.size), mode: (s) => String(s.mode), time: (s) => +s.mtime,
  json: (s) => JSON.stringify(s).replace(/.(a|c|birth)time[^,}]*/g, ''), copy: (s) => all({ ...s }), print: (s) => /size: \d+/.exec(util.inspect(s))[0], clone: (s) => String(structuredClone({ ...s }).size) };
const kinds = (l) => l.map((e) => e.name + ':' + e.isFile() + e.isDirectory() + e.isSymbolicLink() + ':' + path.basename(e.parentPath || '')).sort();
const text = async (s) => { let b = ''; for await (const c of s) b += c; return b; };
const dirOf = async (d) => { const o = []; for await (const e of d) o.push(e); return kinds(o); };
// name -> what is called, its arguments after the path, what is asked of the answer
const CALLS = {
  readFile: ['readFile', ['utf8']], readdir: ['readdir', [], (l) => l.sort()], readdirKinds: ['readdir', [{ withFileTypes: true }], kinds],
  readdirDeep: ['readdir', [{ recursive: true }], (l) => l.sort()], readdirDeepKinds: ['readdir', [{ recursive: true, withFileTypes: true }], kinds],
  readdirBytes: ['readdir', [{ encoding: 'buffer' }], (l) => l.map(String).sort()],
  opendir: ['opendir', [], dirOf], opendirDeep: ['opendir', [{ recursive: true }], dirOf],
  access: ['access', []], accessR: ['access', [fs.constants.R_OK]], accessX: ['access', [fs.constants.X_OK]],
  exists: ['exists', []], realpath: ['realpath', []], readlink: ['readlink', []], statfs: ['statfs', [], () => 0],
  open: ['open', ['r'], async (h) => { if (typeof h !== 'number') { try { return await h.readFile('utf8'); } finally { await h.close(); } } try { return fs.readFileSync(h, 'utf8'); } finally { fs.closeSync(h); } }],
  openStat: ['open', ['r'], async (h) => { if (typeof h !== 'number') { try { return all(await h.stat()); } finally { await h.close(); } } try { return all(fs.fstatSync(h)); } finally { fs.closeSync(h); } }],
};
for (const k of Object.keys(stats)) { CALLS['stat.' + k] = ['stat', [], stats[k]]; CALLS['lstat.' + k] = ['lstat', [], stats[k]]; }
CALLS['stat.big'] = ['stat', [{ bigint: true }], all]; CALLS['lstat.big'] = ['lstat', [{ bigint: true }], all];
CALLS['stat.quiet'] = ['stat', [{ throwIfNoEntry: false }], (s) => s && s.isFile()];
const STYLES = {
  sync: (n, p, a) => fs[n + 'Sync'](p, ...a),
  back: (n, p, a) => new Promise((y, x) => fs[n](p, ...a, n === 'exists' ? y : (e, r) => (e ? x(e) : y(r)))),
  prom: (n, p, a) => F[n](p, ...a),
  util: (n, p, a) => util.promisify(fs[n])(p, ...a),
};
const FORMS = { str: (p) => p, rel: (p) => path.relative(process.cwd(), p), buf: (p) => Buffer.from(p), url: (p) => url.pathToFileURL(p) };
// what is no single call
const MORE = {
  stream: (p) => text(fs.createReadStream(p, 'utf8')), streamPart: (p) => text(fs.createReadStream(p, { start: 1, encoding: 'utf8' })), streamNew: (p) => text(new fs.ReadStream(p, { encoding: 'utf8' })),
  handleLines: async (p) => { const h = await F.open(p); const o = []; for await (const l of h.readLines()) o.push(l); return o; },
  blob: async (p) => (await fs.openAsBlob(p)).text(),
  native: (p) => fs.realpathSync.native(p), nativeBack: (p) => util.promisify(fs.realpath.native)(p),
  copy: (p) => inTmp((c) => { fs.copyFileSync(p, c); return [fs.readFileSync(c, 'utf8'), fs.statSync(c).mode]; }),
  copyProm: (p) => inTmp(async (c) => { await F.copyFile(p, c); return [fs.readFileSync(c, 'utf8'), fs.statSync(c).mode]; }),
  copyBack: (p) => inTmp(async (c) => { await util.promisify(fs.copyFile)(p, c); return [fs.readFileSync(c, 'utf8'), fs.statSync(c).mode]; }),
  cp: (p) => inTmp((c, t) => { fs.cpSync(p, c, { recursive: true }); return under(t); }),
  cpProm: (p) => inTmp(async (c, t) => { await F.cp(p, c, { recursive: true }); return under(t); }),
  cpBack: (p) => inTmp(async (c, t) => { await util.promisify(fs.cp)(p, c, { recursive: true }); return under(t); }),
  cpFollow: (p) => inTmp((c, t) => { fs.cpSync(p, c, { recursive: true, dereference: true }); return under(t); }),
  cpSome: (p) => inTmp((c, t) => { fs.cpSync(p, c, { recursive: true, filter: (f) => !f.endsWith('x') }); return under(t); }),
  glob: (p) => fs.globSync('**', { cwd: p }).sort(), chdir: (p) => { const w = process.cwd(); try { process.chdir(p); return [process.cwd(), fs.readdirSync('.').sort()]; } finally { process.chdir(w); } },
  require: (p) => typeof require(p + '/m'), resolve: (p) => require.resolve(p + '/m'), import: async (p) => Object.keys(await import(url.pathToFileURL(p + '/m.js').href)), json: (p) => require(p + '/j.json'),
  node: (p) => { const r = require('child_process').spawnSync(process.execPath, ['-e', 'try{process.stdout.write(fs.readFileSync(process.argv[1]))}catch(e){process.stdout.write(e.code)}', p], { encoding: 'utf8' }); return r.stdout; },
  nodeIn: (p) => { const r = require('child_process').spawnSync(process.execPath, ['-p', 'fs.readdirSync(`.`).sort()+``'], { cwd: p, encoding: 'utf8' }); return r.error ? r.error.code : r.stdout; },
};
function ways() {
  const o = [];
  for (const k of KINDS) {
    for (const c of Object.keys(CALLS)) for (const s of Object.keys(STYLES)) {
      const n = CALLS[c][0];
      if (s === 'prom' ? !F[n] : s === 'sync' ? !fs[n + 'Sync'] : !fs[n]) continue;
      if (c.includes('.') && s === 'util' && !['stat.size', 'lstat.mode'].includes(c)) continue; // the same door as `back`
      o.push([k, c, s, 'str'].join(' '));
    }
    for (const c of ['readFile', 'stat.size', 'readdir', 'exists']) for (const f of ['rel', 'buf', 'url']) o.push([k, c, 'sync', f].join(' '));
    for (const m of Object.keys(MORE)) o.push([k, m, 'more', 'str'].join(' '));
  }
  return o;
}
const at = (i) => R + '/c/' + i;
function make(i, w) {
  const d = at(i), k = w.split(' ')[0];
  fs.rmSync(d, { recursive: true, force: true });
  fs.mkdirSync(d + '/od/s', { recursive: true });
  fs.writeFileSync(d + '/of', 'one'); for (const n of ['x', 's/y']) fs.writeFileSync(d + '/od/' + n, 'one');
  fs.writeFileSync(d + '/od/m.js', 'exports.a = 1;'); fs.writeFileSync(d + '/od/j.json', '1');
  if (k === 'file') fs.copyFileSync(d + '/of', d + '/t'); else if (k === 'dir') fs.cpSync(d + '/od', d + '/t', { recursive: true });
  else if (k !== 'none') fs.symlinkSync(k === 'linkf' ? 'of' : k === 'linkd' ? 'od' : 'nowhere', d + '/t', k === 'linkd' ? 'dir' : 'file');
  const old = (p) => { fs.lutimesSync(p, 1e9, 1e9); if (fs.lstatSync(p).isDirectory()) for (const n of fs.readdirSync(p)) old(p + '/' + n); }; old(d);
}
const gone = (p) => fs.rmSync(p, { recursive: true, force: true });
const CHANGES = {
  sameSize: (t) => fs.writeFileSync(t, 'two'), longer: (t) => fs.writeFileSync(t, 'longer'), touch: (t) => fs.utimesSync(t, 1e9, 1.1e9), rights: (t) => fs.chmodSync(t, fs.statSync(t).mode ^ 0o111),
  gone, nowFile: (t) => { gone(t); fs.writeFileSync(t, 'one'); }, nowDir: (t) => { gone(t); fs.mkdirSync(t); }, nowLink: (t, d) => { const f = fs.statSync(t); fs.renameSync(t, d + '/moved'); fs.symlinkSync('moved', t, f.isDirectory() ? 'dir' : 'file'); },
  nowRing: (t) => { gone(t); fs.symlinkSync('t', t); }, other: (t, d) => { gone(t); fs.writeFileSync(d + '/alt', 'alt'); fs.symlinkSync('alt', t); },
  more: (t) => fs.writeFileSync(t + '/new', ''), less: (t) => gone(t + '/x'), kind: (t) => { gone(t + '/x'); fs.mkdirSync(t + '/x'); }, inner: (t) => fs.writeFileSync(t + '/x', 'two'), innerRights: (t) => fs.chmodSync(t + '/x', 0o755),
  deepMore: (t) => fs.writeFileSync(t + '/s/new', ''), deepInner: (t) => fs.writeFileSync(t + '/s/y', 'two'), deepRights: (t) => fs.chmodSync(t + '/s', 0o700), innerLink: (t) => { gone(t + '/x'); fs.symlinkSync('../of', t + '/x'); },
  code: (t) => fs.writeFileSync(t + '/m.js', 'module.exports = 1;'), codeNear: (t) => fs.writeFileSync(t + '/m', 'module.exports = 1;'), json: (t) => fs.writeFileSync(t + '/j.json', '2'), scope: (t) => fs.writeFileSync(t + '/package.json', '{\'type\':\'module\'}'.replaceAll('\'', String.fromCharCode(34))),
  come: (t, d) => { if (!fs.existsSync(d + '/nowhere')) fs.writeFileSync(d + '/nowhere', 'one'); }, upLink: (t, d) => { fs.renameSync(d, d + '-moved'); fs.symlinkSync(path.basename(d) + '-moved', d, 'dir'); },
};
async function run(w, i) {
  const [, c, s, f] = w.split(' ');
  const p = at(i) + '/t';
  try {
    let v;
    if (s === 'more') v = await MORE[c](p);
    else { const [n, a, ask] = CALLS[c]; v = await STYLES[s](n, FORMS[f](p), a); if (ask) v = await ask(v); }
    return JSON.stringify(v) + '';
  } catch (e) { return 'error ' + (e.code || JSON.stringify(e.message)); }
}
module.exports = { ways, run, make, CHANGES, at };
if (require.main === module) (async () => {
  const [act, part, say] = process.argv.slice(2);
  const mine = ways().map((w, i) => [w, i]).filter(([w]) => w.split(' ')[0] === part);
  if (act === 'list') { console.log(mine.map(([w, i]) => i + ' ' + w).join('\n')); return; }
  if (act === 'changes') { console.log(Object.keys(CHANGES).join('\n')); return; }
  for (const [w, i] of mine) {
    fs.rmSync(at(i) + '-moved', { recursive: true, force: true }); make(i, w);
    if (act !== 'build') try { CHANGES[act](at(i) + '/t', at(i)); } catch { /* not of this kind */ }
  }
  if (say) for (const [w, i] of mine) console.log(i + ' ' + await run(w, i));
})();
";

fn lib(root: &Path, args: &[&str]) -> String {
    let o = Command::new("node")
        .args(["--no-warnings", "lib.cjs"])
        .args(args)
        .current_dir(root)
        .env_remove("NODE_OPTIONS")
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{args:?}: {err}");
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn numbered(text: &str) -> BTreeMap<usize, String> {
    text.lines()
        .map(|l| l.split_once(' ').unwrap())
        .map(|(i, t)| (i.parse().unwrap(), t.to_owned()))
        .collect()
}

/// Every way on one kind of thing. `must` are ways that have to be used again when nothing changed:
/// it would also be silent if everything were run every time.
fn all_ways(kind: &str, must: &[&str]) {
    let d = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(d.path()).unwrap().join("p");
    std::fs::create_dir_all(root.join("t")).unwrap();
    std::fs::write(root.join("lib.cjs"), LIB).unwrap();
    std::fs::write(root.join("package.json"), "{}").unwrap();
    let cases = numbered(&lib(&root, &["list", kind]));
    let before = numbered(&lib(&root, &["build", kind, "say"]));
    #[allow(clippy::disallowed_methods)] // what was made this very moment is the clock
    std::thread::sleep(std::time::Duration::from_millis(2300));
    let state = d.path().join("s");
    let mut p = Project::open(&root, &state).unwrap();
    let mut items = BTreeMap::new();
    for (i, w) in &cases {
        let f = format!("t/{i}.test.cjs");
        let body = format!(
            "require('node:test')('t', async () => {{ await require('../lib.cjs').run('{w}', {i}); }});\n"
        );
        std::fs::write(root.join(&f), body).unwrap();
        let it = p.item(&f, Runner::Node).unwrap();
        let r = p.run_one(&it, &Opts::new(Level::Dev), &mut |_| {}).unwrap();
        assert_eq!(r.state, "bit", "{w}: {:?} {:?}", r.why, r.fails);
        items.insert(*i, it);
    }
    let stand = || -> BTreeSet<usize> {
        let mut p = Project::open(&root, &state).unwrap();
        let all: Vec<_> = items.values().cloned().collect();
        let said = p.why_all(&all, Level::Dev).unwrap();
        let of = items.keys().zip(said).filter(|(_, a)| a.by_record);
        of.map(|(i, _)| *i).collect()
    };
    let again = stand();
    let (mut asked, mut lies) = (0, Vec::new());
    for c in lib(&root, &["changes", kind]).lines() {
        let after = numbered(&lib(&root, &[c, kind, "say"]));
        let still = stand();
        for i in again.iter().filter(|i| after[i] != before[i]) {
            asked += 1;
            if still.contains(i) {
                let short = |s: &str| s.chars().take(120).collect::<String>();
                let (was, is) = (short(&before[i]), short(&after[i]));
                lies.push(format!("{} / {c}: {was} -> {is}", cases[i]));
            }
        }
    }
    let whole: BTreeSet<&str> = again.iter().map(|i| cases[i].as_str()).collect();
    println!(
        "{kind}: {} ways, {} written down whole, {} cannot be told; {asked} answers changed",
        cases.len(),
        whole.len(),
        cases.len() - whole.len()
    );
    if std::env::var_os("AIB_TEST_PRINT_NAMES").is_some() {
        let not = cases.values().filter(|c| !whole.contains(c.as_str()));
        not.for_each(|c| println!("cannot be told: {c}"));
    }
    assert!(lies.is_empty(), "{} lies:\n{}", lies.len(), lies.join("\n"));
    for w in must {
        let w = format!("{kind} {w}");
        assert!(whole.contains(w.as_str()), "{w} is run every time");
    }
}

#[test]
fn a_file() {
    all_ways(
        "file",
        &[
            "readFile sync str",
            "readFile back str",
            "readFile prom str",
            "stat.size back str",
            "stat.file sync str",
            "stream more str",
            "copy more str",
        ],
    );
}

#[test]
fn a_folder() {
    all_ways(
        "dir",
        &[
            "readdir sync str",
            "readdirKinds prom str",
            "readdirDeep sync str",
            "cp more str",
            "require more str",
        ],
    );
}

#[test]
fn a_link_to_a_file() {
    all_ways(
        "linkf",
        &[
            "readFile sync str",
            "realpath sync str",
            "readlink back str",
            "lstat.link prom str",
        ],
    );
}

#[test]
fn a_link_to_a_folder() {
    all_ways(
        "linkd",
        &[
            "readdir sync str",
            "realpath sync str",
            "chdir more str",
            "import more str",
        ],
    );
}

#[test]
fn nothing_there() {
    all_ways(
        "none",
        &[
            "readFile sync str",
            "exists back str",
            "stat.quiet sync str",
            "require more str",
        ],
    );
}

#[test]
fn a_link_to_nothing() {
    all_ways(
        "dead",
        &["readFile sync str", "exists sync str", "readlink sync str"],
    );
}
