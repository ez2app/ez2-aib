// SPDX-License-Identifier: Apache-2.0
'use strict';
// What a Node test reads, written down as it reads it. `aib-test` puts this file in with
// NODE_OPTIONS=--require; every Node the test starts gets it the same way. It writes names and
// sha256 sums to the file named by AIB_TEST_TRACE, one JSON object a line, and nothing else: no
// content, nothing sent anywhere. All judging is done in Rust (crates/aib-test/src/trace.rs).
//
//   begin / end    one of each per process; one without the other: the record is not whole
//   child of       a Node it started, by its number; 0 = the number is not known here
//   file h|null    read, with its sum at that moment (null: could not be read)
//   dir h          listed, with the sum of its names
//   there s        asked whether it is there: 'file' | 'dir' | 'pipe' | 'socket' | 'other' (a device) | 'link' (one
//                  that leads nowhere) | 'none'; ':<number>' after these two: another reason than that
//                  it is not there
//   mode m         its rights were copied or asked for alone
//   stat s z t     asked what it is like; s as above, its size and the time it was changed
//   link l         on the way to what was asked: a link and what it says; '' = no link
//   stem h         the names in a folder that begin like the module asked for (foo, foo.js, foo/)
//   made           a folder this run has made; what is in it from here on is its own
//   write k was z t about to be written, moved or removed; k = where the bytes it had were kept (null: not)
//   moved n        what was n is here now
//   left z t       a file of the project as this process last wrote it, size and time
//   (r m)          with any of these and with dir: the other names of it, through links, and whether the file
//                  has more names that are no links. For several tests at once
//   cannot         something this file cannot see through: the test is run every time
//
// A function of `fs` that is not in the tables below is wrapped as `cannot`, so a new Node with a
// new way to read files makes tests run, not lie.
const TRACE = process.env.AIB_TEST_TRACE;
const wt = require('node:worker_threads');
function record() {
  const fs = require('node:fs');
  const path = { ...require('node:path') }; // the test may put others in its place
  const mod = require('node:module');
  const crypto = require('node:crypto');
  const url = require('node:url');
  const { URL } = url; // a test can put another in its place
  const KEEP = process.env.AIB_TEST_KEEP;
  // settings that differ from window to window: given empty, and here gone, so all tests see the same
  for (const n of (process.env.AIB_TEST_BLANK || '').split(',')) if (n && process.env[n] === '') delete process.env[n];
  const ROOT = process.env.AIB_TEST_ROOT;
  // the real ones, taken before anything is wrapped
  const R = {};
  for (const n of ['openSync', 'writeSync', 'closeSync', 'fstatSync', 'readFileSync', 'readdirSync', 'statSync', 'lstatSync',
    'copyFileSync', 'realpathSync', 'readlinkSync']) R[n] = fs[n].bind(fs);
  const native = fs.realpathSync.native.bind(fs.realpathSync);
  const cwd = process.cwd.bind(process);
  const isWin = process.platform === 'win32';
  const noCase = isWin || process.platform === 'darwin';
  const hash = crypto.createHash;
  const time = Date.now;

  let fd = -1;
  let id = '';
  let said1 = 0;
  const text = JSON.stringify;
  const bytes = Buffer.from.bind(Buffer);
  const pid = process.pid;
  /// Where this name leads now; of one that is not there, where it would be.
  function leads(p, links = 0) {
    try { return native(p); } catch { /* not there, or a link to nothing */ }
    const up = path.dirname(p);
    if (up === p || links > 40) return p;
    const at = path.join(leads(up, links), path.basename(p));
    let to = null;
    try { to = R.readlinkSync(p); } catch { /* no link */ }
    return to === null ? at : leads(path.resolve(path.dirname(at), to), links + 1);
  }
  const TOUCHES = new Set(['write', 'gone', 'left', 'moved', 'made', 'will', 'lent', 'dir']);
  /// What it touches can have another name, and be another one's under that.
  function allNames(o) {
    const { e, p, n } = o;
    if (!TOUCHES.has(e) || typeof p !== 'string') return o;
    const own = (x) => path.join(leads(path.dirname(x)), path.basename(x)); // the name itself, a link too
    const r = new Set([own(p), leads(p)]);
    if (e === 'moved') { r.add(n); r.add(own(n)); }
    r.delete(p);
    const more = r.size > 0 ? { r: [...r] } : {};
    if (e === 'write' || e === 'left') try {
      const s = R.statSync(p);
      if (s.isFile() && s.nlink > 1) more.m = true;
    } catch { /* not there */ }
    return { __proto__: null, ...o, ...more };
  }
  function emit(o) {
    try {
      o = allNames(o);
      // no prototype: a `toJSON` put on every object is not ours. `q` counts, so a lost line shows.
      const line = bytes(text({ __proto__: null, ...o, pid, q: ++said1 }) + '\n');
      if (fd >= 0) {
        // a test may close every number it sees and get ours back for a file of its own
        let same = false;
        try { const s = R.fstatSync(fd); same = s.dev + ':' + s.ino === id; } catch { /* closed */ }
        if (!same) fd = -1;
      }
      if (fd < 0) {
        fd = R.openSync(TRACE, 'a');
        const s = R.fstatSync(fd);
        id = s.dev + ':' + s.ino;
      }
      let off = 0;
      while (off < line.length) off += R.writeSync(fd, line, off, line.length - off);
    } catch { broken = true; }
  }
  let broken = false; // a line was lost: no `end` is written, so the record is not whole
  const said = new Set();
  function cannot(why) { if (!said.has(why)) { said.add(why); emit({ e: 'cannot', why }); } }

  let quiet = 0; // inside one of our own looks, or inside a call already written down
  function look(fn) {
    if (quiet) return;
    quiet++;
    try { fn(); } catch { cannot('recorder'); } finally { quiet--; }
  }
  // no regular expression in what every call passes: a test would find it in RegExp.$1
  const isSep = (c) => c === '/' || c === '\\';
  function abs(p, own) { // `own`: just made by this run, so no step of it is an input. null: Node takes it for no path
    try { return absOf(p, own); } catch { return null; }
  }
  function absOf(p, own) {
    if (p instanceof URL || (p && typeof p === 'object' && typeof p.href === 'string' && p.protocol === 'file:')) p = url.fileURLToPath(p);
    if (p instanceof Uint8Array) {
      const b = Buffer.from(p);
      p = b.toString();
      if (!Buffer.from(p).equals(b)) cannot('odd-name');
    }
    if (typeof p !== 'string') return null;
    if (isWin && /^[a-z]:(?![\\/])/i.test(p)) cannot('odd-name'); // the folder a drive was left in
    let raw = path.isAbsolute(p) ? p : cwd() + path.sep + p;
    // `link/..` is a place the system finds and text does not
    for (let i = raw.indexOf('..'); i > 0; i = raw.indexOf('..', i + 2)) {
      if (!isSep(raw[i - 1]) || (raw[i + 2] !== undefined && !isSep(raw[i + 2]))) continue;
      const from = path.resolve(raw.slice(0, i));
      if (!own) links(from);
      if (!linkAt(from)) continue;
      cannot('link-then-up');
      if (isWin) continue; // there it is text
      const real = realOf(from);
      raw = real + raw.slice(i - 1);
      i = real.length - 1;
    }
    if (!isWin && raw.endsWith('/.')) raw = realOf(path.resolve(raw)); // the folder, and not the link to it
    const a = path.resolve(raw);
    if (!own && !ours(a)) links(a);
    return a;
  }
  const upAgain = (l) => { // `name/..`: name may be a link, and then this is not where it was
    const seg = l.split('/').flatMap((x) => (isWin ? x.split('\\') : [x])).filter((x) => x && x !== '.');
    return seg.some((x, i) => x === '..' && i > 0 && seg[i - 1] !== '..');
  };
  const odd = (n) => { if (n.includes('\ufffd')) cannot('odd-name'); return n; }; // more than one name reads like this
  const isLink = new Map(); // folder or file -> what it says, '' = no link
  function linkAt(a) { // null: not there, may still come
    let l = isLink.get(a);
    if (l === undefined) {
      try { l = R.lstatSync(a).isSymbolicLink() ? odd(R.readlinkSync(a)) : ''; } catch { return null; }
      isLink.set(a, l);
    }
    return l;
  }
  const walked = new Set();
  const realOf = (p) => { try { return R.realpathSync(p); } catch { return p; } };
  function links(a) { // every step of the way, as far as it goes: a folder can become a link too
    while (!walked.has(a)) {
      const l = linkAt(a);
      if (l !== null) { walked.add(a); emit({ e: 'link', p: a, l }); }
      if (l) { // from where the link really is, not from the name it was reached by
        if (upAgain(l)) cannot('link-then-up');
        links(path.resolve(realOf(path.dirname(a)), l));
      }
      if (path.dirname(a) === a) return;
      a = path.dirname(a);
    }
  }
  const ours = (p) => p === TRACE || p === __filename || (KEEP && p.startsWith(KEEP + path.sep));
  const sum = (b) => hash('sha256').update(b).digest('hex');
  const seen = new Map();
  function file(p) {
    const a = abs(p);
    if (a === null || ours(a)) return;
    let s;
    try { s = R.statSync(a, { bigint: true }); } catch { return there(a); }
    if (s.isDirectory()) return there(a);
    if (!s.isFile()) { if (a !== '/dev/null') cannot('device'); return; }
    const key = s.mtimeNs + ':' + s.ctimeNs + ':' + s.size + ':' + s.ino;
    if (seen.get(a) === key) return;
    seen.set(a, key);
    let h = null;
    try { h = sum(R.readFileSync(a)); } catch { /* null */ }
    emit({ e: 'file', p: a, h });
  }
  function dir(p) {
    const a = abs(p);
    if (a === null || ours(a)) return;
    let names;
    try { names = R.readdirSync(a).sort(); names.forEach(odd); } catch { if (kind(a) !== 'dir') return there(a); }
    emit({ e: 'dir', p: a, h: names ? sum(names.join('\n')) : null });
  }
  const asked = new Set();
  function kind(a) { // the same words as `Tree::there`: a test can ask why it could not have it
    try { const t = R.statSync(a); return t.isDirectory() ? 'dir' : t.isFile() ? 'file' : t.isFIFO() ? 'pipe' : t.isSocket() ? 'socket' : 'other'; } catch (e) {
      const why = e.code === 'ENOENT' ? '' : ':' + (isWin ? 0 : -e.errno);
      try { R.lstatSync(a); return 'link' + why; } catch { return 'none' + why; }
    }
  }
  function there(p) {
    const a = abs(p);
    if (a === null || ours(a)) return;
    const s = kind(a);
    const key = a + '\0' + s;
    if (asked.has(key)) return;
    asked.add(key);
    emit({ e: 'there', p: a, s });
  }
  function stat(p) { // the line to be written once a size, a time or the like is looked at
    const a = abs(p);
    if (a === null || ours(a)) return null;
    let o = { e: 'stat', p: a, s: 'none' };
    try {
      const t = R.statSync(a, { bigint: true });
      o = { e: 'stat', p: a, s: 'some', z: String(t.size), t: String(t.mtimeNs) };
    } catch { /* none */ }
    return o;
  }
  function told(o) {
    const key = o.p + '\0' + o.s + o.z + o.t;
    if (asked.has(key)) return;
    asked.add(key);
    emit(o);
  }
  function rights(p) {
    const a = abs(p);
    if (a === null || ours(a)) return;
    let m = null;
    try { const t = R.statSync(a).mode; m = isWin ? String((t & 0o200) !== 0) : (t & 0o7777).toString(8); } catch { /* not there */ }
    if (m !== null) emit({ e: 'mode', p: a, s: m });
  }
  const listed = new Map();
  function namesIn(d) {
    let n = listed.get(d);
    if (!n) {
      try { n = R.readdirSync(d); } catch { n = []; } // no folder: no names
      listed.set(d, n);
    }
    return n;
  }
  const low = (s) => (noCase ? s.toLowerCase() : s);
  function stem(d, name) {
    const key = d + '\0' + name + '\0stem';
    if (asked.has(key)) return;
    asked.add(key);
    links(d);
    const w = low(name);
    const names = namesIn(d).filter((n) => low(n) === w || low(n).startsWith(w + '.')).sort();
    for (const n of names) links(path.join(d, n));
    emit({ e: 'stem', p: d, n: name, h: sum(names.join('\n')) });
  }
  let kept = 0;
  const MOST = 256 * 1024 * 1024; // what is bigger takes seconds to copy
  const keptOf = new Map(); // what it was like (size and time) when it was last looked after; null = not there
  const linksSaid = new Set();
  const busy = new Map(); // how often this process is writing it right now
  /// What this process itself just wrote, by size and time: later it can be told from what a person put there.
  const last = new Map();
  const inRoot = (a) => ROOT && a.startsWith(ROOT + path.sep);
  /// Where it is in the project, when it is reached by a link above it.
  const placed = (a) => { const at = path.join(realOf(path.dirname(a)), path.basename(a)); return at !== a && inRoot(at) ? at : a; };
  /// A file that is about to be written: asked once, since the test can change its folder meanwhile.
  class Place {
    constructor(p, a) {
      const real = path.join(realOf(path.dirname(a)), path.basename(a));
      this.raw = p;
      this.a = real !== a && inRoot(real) ? real : a;
      this.at = real; // what its bytes are really in
      try { if (R.lstatSync(real).isSymbolicLink()) this.at = realOf(real); } catch { /* not there yet */ }
      this.t = time();
    }
  }
  const where = (p) => { if (p instanceof Place) return p; const a = abs(p); return a === null ? null : new Place(p, a); };
  /// Size and time; and the system's own time and number of it, which nobody can set.
  const like = (a) => { try { const s = R.statSync(a, { bigint: true }); return [s.size, s.mtimeNs, s.ctimeNs, s.ino].map(String); } catch { return null; } };
  const same = (x, y) => !!x && !!y && x.every((v, i) => v === y[i]);
  function write(p, itself) { // `itself`: the name goes or is taken; else a link is written through
    const w = where(p);
    if (w === null || ours(w.a) || w.a === '/dev/null') return;
    const { a, at, raw } = w;
    const is = like(a);
    // once, and again when somebody else has written it since
    if (busy.get(a) || (keptOf.has(a) && (!is || same(last.get(at), is) || same(keptOf.get(a), is)))) return;
    let k = null;
    let was = 'none';
    let two; // it has another name: it is written under both, or only this one goes
    // a name that is no UTF-8 is asked as it was given: the text of it leads nowhere
    const real = raw instanceof Uint8Array && a.includes('\ufffd') ? raw : a;
    try {
      const s = R.lstatSync(real);
      if (s.isSymbolicLink() && !itself) { const to = realOf(a); if (to !== a && exists(to)) write(to); }
      was = s.isDirectory() ? 'dir' : s.isFile() ? 'file' : 'other';
      if (was === 'file' && same(last.get(at), is)) was = 'none'; // its own, under another name before
      if (was === 'file' && s.nlink > 1) two = itself ? 'off' : 'over';
      if (was === 'file' && KEEP && inRoot(a) && s.size <= MOST) {
        k = path.join(KEEP, pid + '-' + kept++);
        const copy = (to) => R.copyFileSync(real, to, fs.constants.COPYFILE_FICLONE);
        try { copy(k); } catch (e) {
          if (exists(KEEP)) throw e;
          // the round is long over, and nobody reads what we say: beside its other copies, under such a name
          const id = [a, String(pid)].map((x) => sum(x).slice(0, 16));
          copy(path.join(KEEP, '..', '..', 'output-before', time().toString(16) + '-' + id[0].slice(0, 8) + '-' + id[1] + '-' + path.basename(a).slice(0, 45)));
        }
      }
    } catch { k = null; }
    if (was !== 'other') keptOf.set(a, is); // else it is a link, and `is` what it leads to
    else if (linksSaid.has(a)) return;
    else linksSaid.add(a);
    emit({ e: 'write', p: a, k, was, ...(is && { z: is[0], t: is[1] }), ...(two && { two }) });
  }
  function begins(w) { if (w) { busy.set(w.a, (busy.get(w.a) || 0) + 1); w.t = time(); } }
  function ends(w) { if (w && busy.get(w.a) > 0) busy.set(w.a, busy.get(w.a) - 1); }
  /// Before a whole folder of the project goes, or files are put over the ones in it: each file there
  /// is, with `from` only those that have one of the same name in that folder.
  function writeAll(p, from) {
    let top = abs(p);
    if (top === null) return;
    top = from ? realOf(top) : placed(top); // what is put over it goes through a link, and what goes is the link
    // a copy can go through a link in it, back into the project
    if (!(from || inRoot(top) || top === ROOT) || !exists(top)) return;
    const all = [[top, from ? abs(from) : null]];
    const not = (a, was) => { // said, not kept
      const is = like(a);
      keptOf.set(a, is);
      emit({ e: 'write', p: a, k: null, was, ...(is && { z: is[0], t: is[1] }) });
    };
    let size = 0;
    for (let n = 0; n < all.length; n++) {
      const [a, f] = all[n];
      if (n > 5000) return not(top, 'many');
      const over = f && kind(f);
      if (f && over !== 'file' && over !== 'dir') continue;
      if (a.includes('\ufffd')) { not(a, 'file'); continue; } // a name that cannot be said back
      let s;
      try { s = from ? R.statSync(a) : R.lstatSync(a); } catch { continue; } // what is put there goes through links
      if (!s.isDirectory()) {
        if (!inRoot(realOf(a))) continue;
        if (size + s.size > MOST) not(a, 'file');
        else { size += s.size; write(a, !from); }
        continue;
      }
      let names;
      try { names = R.readdirSync(f || a); } catch { not(a, 'many'); continue; }
      for (const e of names) if (!(a === ROOT && e === '.git')) all.push([path.join(a, e), f && path.join(f, e)]);
    }
  }
  /// `n`: by this number, which can lead to another file than has the name by now.
  function wrote(w, n) {
    if (!w) return;
    ends(w);
    const is = like(w.at);
    let sure = time() - w.t <= SLOW;
    if (is && n !== undefined) {
      let it = null;
      try { it = String(R.fstatSync(n, { bigint: true }).ino); } catch { /* closed by now */ }
      if (it !== is[3] && opened.has(n)) return;
      sure = sure && it === is[3]; // the number was closed before we heard, and may be another file's
    }
    if (is && sure) return last.set(w.at, is);
    last.delete(w.at);
    if (is) emit({ e: 'left', p: w.at, z: is[0], t: is[1] });
  }
  /// When it took longer until we heard that it was written, a person may have saved it since: most
  /// likely it is the test's own, and a copy is made all the same before it is written again.
  const SLOW = 20;
  const itsOwn = (w) => !!w && same(last.get(w.at), like(w.at));
  // it came with its folder, and nothing was there that would have been kept
  const isNew = (a) => { if (inRoot(a) && !keptOf.has(a)) emit({ e: 'write', p: a, k: null, was: 'none' }); };
  const wroteAll = (a, from, t, left = [5000]) => { // what was put over it, file by file
    if (left[0]-- <= 0) return;
    let names;
    try { names = R.statSync(from).isDirectory() ? R.readdirSync(from) : null; } catch { return; }
    if (!names) {
      if (same(keptOf.get(a), like(a))) return; // it was left as it is
      isNew(a);
      const w = where(a);
      if (inRoot(w.a)) { w.t = t; wrote(w); }
      return;
    }
    for (const n of names) wroteAll(path.join(a, n), path.join(from, n), t, left);
  };
  function moved(from, to) { // it has another name now: what it holds is whose it was
    for (const p of new Set([to, realOf(to)])) emit({ e: 'moved', p, n: from });
    const below = (p, d) => p === d || p.startsWith(d + path.sep);
    for (const p of [...keptOf.keys()]) if (below(p, from) || below(p, to)) keptOf.delete(p);
    const all = [...last];
    for (const [p] of all) if (below(p, to)) last.delete(p);
    for (const [p, w] of all) if (below(p, from)) {
      const q = to + p.slice(from.length);
      last.delete(p);
      const is = like(q); // the system has another time for it now
      if (is && is[0] === w[0] && is[1] === w[1]) last.set(q, is);
      isNew(q);
    }
    for (const w of opened.values()) if (w && below(w.at, from)) w.a = w.at = to + w.at.slice(from.length); // still written to
  }
  /// What it has written is told before another process can come upon it, and at the end.
  const toldOf = new Map();
  function tell() {
    for (const [p, w] of last) if (!same(toldOf.get(p), w)) { toldOf.set(p, w); emit({ e: 'left', p, z: w[0], t: w[1] }); }
  }
  function made(p, n) { // under both its names, when a folder above it is a link (macOS: /tmp)
    const a = abs(p, true);
    if (a === null) return;
    emit({ e: 'made', p: a, n });
    let r = a;
    try { r = R.realpathSync(a); } catch { /* one name */ }
    if (r !== a) emit({ e: 'made', p: r, n });
  }
  function under(p, why, read) { // a whole folder at once: each folder in it, and with `read` each file
    const all = [abs(p)];
    for (let n = 0; n < all.length; n++) {
      const a = all[n];
      if (a === null || n > 5000) return cannot(why);
      const is = kind(a);
      if (is === 'file' && read) { file(a); const t = stat(a); if (t) told(t); } else if (is !== 'dir') there(a);
      if (is !== 'dir') continue;
      if (read) rights(a);
      dir(a);
      let names = [];
      try { names = R.readdirSync(a, { withFileTypes: true }); } catch { cannot(why); }
      for (const e of names) {
        if (e.isSymbolicLink() && read) cannot(why); // the copy can lead back here
        if (e.isDirectory() || e.isSymbolicLink() || read) all.push(path.join(a, e.name)); // some Nodes list through links
      }
    }
  }

  // ── fs ──
  /// Take our own lines out of what went wrong: a test may look at them.
  function clean(e, deep) {
    try {
      if (e && typeof e === 'object' && typeof e.stack === 'string' && e.stack.includes(__filename)) {
        let n = 0;
        const at = (l) => l.trimStart().startsWith('at ');
        e.stack = e.stack.split('\n').filter((l) => !at(l) || (!l.includes(__filename) && !(++n > deep))).join('\n');
      }
    } catch { /* fixed: it stays */ }
    return e;
  }
  function call(f, self, a) {
    const deep = Error.stackTraceLimit; // our two lines take the place of none of the test's own
    const more = typeof deep === 'number' && deep > 0;
    try {
      if (more) Error.stackTraceLimit = deep + 2;
    } catch { /* nobody may change it */ }
    try {
      return Reflect.apply(f, self, a);
    } catch (e) {
      clean(e, deep); // without our lines
      throw e; // as Node threw it: this line is only passing it on, the ones below say where
    } finally {
      try { if (more) Error.stackTraceLimit = deep; } catch { /* the same */ }
    }
  }
  /// `before` sees the arguments; `after` is called with them once the call has succeeded, and
  /// `failed` when it has not.
  function wrap(o, name, before, after, failed) {
    const f = o[name];
    if (typeof f !== 'function') return;
    const g = function (...a) {
      let found;
      look(() => { found = before(a); });
      if (!after) {
        const deep = Error.stackTraceLimit;
        const r = call(f, this, a);
        return r && typeof r.then === 'function' ? r.then((x) => x, (e) => { throw clean(e, deep); }) : r;
      }
      const done = (r) => look(() => after(a, r, found));
      const not = () => { if (failed) look(() => failed(a, found)); };
      const nth = name.endsWith('Sync') ? -1 : a.findLastIndex((x) => typeof x === 'function'); // more may stand after it
      const cb = a[nth];
      const calls = nth >= 0;
      const b = calls ? a.with(nth, function (e, r) { if (e) not(); else done(r); return Reflect.apply(cb, this, arguments); }) : a;
      const deep = Error.stackTraceLimit;
      let r;
      try { r = call(f, this, b); } catch (e) { not(); throw e; }
      if (r && typeof r.then === 'function') return r.then((x) => { done(x); return x; }, (e) => { not(); throw clean(e, deep); });
      if (!calls) done(r);
      return r;
    };
    copyProps(f, g);
    try { o[name] = g; } catch { cannot('recorder'); }
  }
  function copyProps(f, g) { // util.promisify.custom and the like go with it
    for (const k of Reflect.ownKeys(f)) {
      if (k === 'prototype') continue;
      try { Object.defineProperty(g, k, Object.getOwnPropertyDescriptor(f, k)); } catch { /* fixed */ }
    }
  }
  const reads = (f) => f === undefined || f === null || typeof f === 'function' || f === 'r' || f === 'rs' || f === 'sr' ||
    (typeof f === 'number' && (f & (fs.constants.O_WRONLY | fs.constants.O_RDWR | fs.constants.O_CREAT | fs.constants.O_TRUNC | fs.constants.O_APPEND)) === 0);
  /// Opened so: read, written, or both. When written: where, and whether what is there then is of this process.
  function byFlag(p, f) {
    if (reads(f)) { file(p); return null; }
    if (typeof f !== 'string' || f.includes('r') || f.includes('+')) file(p);
    const w = where(p);
    if (w === null) return null;
    const own = !like(w.a) || itsOwn(w) || (typeof f === 'string' ? f.includes('w') : (f & fs.constants.O_TRUNC) !== 0);
    write(w);
    begins(w);
    return { w, own };
  }
  const notBy = (o) => { if (o) ends(o.w); };
  /// Before a file is written: a copy, if somebody has saved it since this process did.
  function onto(p) { const w = p ? where(p) : null; if (w) { write(w); begins(w); } return w; }
  const isFd = (x) => typeof x === 'number' || (x && typeof x === 'object' && typeof x.fd === 'number');
  const deep = (a) => { // the options of a listing or a removal
    for (const x of a) if (x && typeof x === 'object' && x.recursive) return true;
    return false;
  };
  const ON_FD = ['read', 'readv', 'write', 'writev', 'close', 'fsync', 'fdatasync', 'ftruncate'];
  const PLAIN = ['Stats', 'Dirent', 'Dir', 'constants', 'promises', '_toUnixTimestamp', 'F_OK', 'R_OK', 'W_OK', 'X_OK',
    'createReadStream', 'createWriteStream', 'ReadStream', 'WriteStream', 'FileReadStream', 'FileWriteStream'];
  const known = new Set([...ON_FD, ...PLAIN, 'link']);
  function each(o, base, before, after, failed) {
    known.add(base);
    for (const n of [base, base + 'Sync']) wrap(o, n, before, after, failed);
  }
  // Numbers this process opened itself; any other came from whoever started it.
  const opened = new Map(); // and what it was opened for, when that was to write
  // (0 to 2 are ours to give, and 0 holds nothing.)
  const fromOutside = (n) => { if (typeof n === 'number' && n > 2 && !opened.has(n)) cannot('fd'); };
  function overFs(o) {
    for (const n of ['read', 'readv']) wrap(o, n, (a) => fromOutside(a[0])), wrap(o, n + 'Sync', (a) => fromOutside(a[0]));
    for (const n of ['close', 'closeSync']) wrap(o, n, (a) => { opened.delete(a[0]); });
    // each time, since somebody may have saved the file between two
    for (const base of ['write', 'writev', 'ftruncate']) for (const n of [base, base + 'Sync'])
      wrap(o, n, (a) => { fromOutside(a[0]); return onto(opened.get(a[0])); }, (a, r, w) => wrote(w, a[0]), (a, w) => ends(w));
    for (const n of ['futimes', 'futimesSync']) // a time alone makes nothing its own
      wrap(o, n, (a) => { const w = opened.get(a[0]); if (w && itsOwn(w)) { begins(w); return w; } return null; }, (a, r, w) => wrote(w), (a, w) => ends(w));
    each(o, 'readFile', (a) => { if (isFd(a[0])) fromOutside(a[0]); else notBy(byFlag(a[0], a[1] && a[1].flag)); });
    each(o, 'open', (a) => byFlag(a[0], a[1]), (a, r, by) => {
      if (by && by.own) wrote(by.w, isFd(r) ? (typeof r === 'number' ? r : r.fd) : undefined); else notBy(by);
      if (typeof r === 'number') return opened.set(r, by && by.w);
      overHandle(r);
      if (r && typeof r === 'object' && by) toWrite(r, by.w);
    }, (a, by) => notBy(by));
    // in the order the disk has them, which is not looked at: `readdir` alone is sorted by Node
    each(o, 'opendir', (a) => { dir(a[0]); cannot('fs.opendir'); });
    each(o, 'readdir', (a) => { if (deep(a)) under(a[0], 'fs.readdir', false); else dir(a[0]); });
    // what it is at once; its size, times and rights when the test looks at them
    for (const n of ['stat', 'lstat']) each(o, n, (a) => { there(a[0]); return stat(a[0]); }, (a, r, line) => lazy(r, line));
    each(o, 'fstat', () => cannot('fstat'));
    each(o, 'access', (a) => { there(a[0]); if (typeof a[1] === 'number' && a[1] !== 0) { const t = stat(a[0]); if (t) told(t); } });
    for (const n of ['exists', 'realpath']) each(o, n, (a) => there(a[0]));
    each(o, 'readlink', (a) => there(a[0])); // what it says, or that it is none, is written down on the way
    for (const n of ['writeFile', 'appendFile', 'truncate'])
      each(o, n, (a) => onto(isFd(a[0]) ? opened.get(typeof a[0] === 'number' ? a[0] : a[0].fd) : a[0]),
        (a, r, w) => wrote(w), (a, w) => ends(w));
    // with one of its names gone the system has another time for a file: its other names are as they were
    const others = (p) => {
      const w = where(p);
      const is = itsOwn(w) ? last.get(w.at) : null;
      return is && { t: time(), all: [...last].filter(([q, x]) => q !== w.at && same(x, is)).map(([q]) => q) };
    };
    const still = (a, r, o) => {
      for (const q of o ? o.all : []) {
        const now = like(q);
        const was = last.get(q); // the test may have written it once more
        last.delete(q); // and somebody may have saved it while the other name went
        if (!now || !was || [0, 1, 3].some((i) => now[i] !== was[i])) continue;
        if (time() - o.t <= SLOW) last.set(q, now); else emit({ e: 'left', p: q, z: now[0], t: now[1] });
      }
    };
    each(o, 'unlink', (a) => { write(a[0], true); return others(a[0]); }, still);
    for (const n of ['rm', 'rmdir'])
      each(o, n, (a) => { if (deep(a)) { there(a[0]); writeAll(a[0]); emit({ e: 'gone', p: abs(a[0]) }); return null; } write(a[0], true); return n === 'rm' ? others(a[0]) : null; }, still);
    for (const n of ['chmod', 'chown', 'lchown', 'lchmod', 'utimes', 'lutimes'])
      each(o, n, (a) => { emit({ e: 'gone', p: abs(a[0]) }); const w = where(a[0]); if (!itsOwn(w)) return null; begins(w); return w; }, (a, r, w) => wrote(w), (a, w) => ends(w));
    each(o, 'rename', (a) => {
      there(a[0]); // what it holds is not read by this, and a test that moves things is never used again
      write(a[0], true);
      write(a[1], true);
      let [from, to] = [abs(a[0]), abs(a[1])];
      if (from === null || to === null) return null;
      [from, to] = [placed(from), placed(to)];
      if (kind(from) === 'dir' && !inRoot(to)) writeAll(from); // out of the project
      return [from, to];
    }, (a, r, f) => { if (f) moved(...f); });
    for (const n of ['link', 'linkSync']) // it has one more name, and the system another time for it
      wrap(o, n, (a) => { cannot('fs.' + n); const w = where(a[0]); if (!itsOwn(w)) return null; begins(w); return w; },
        (a, r, w) => { if (w) for (const x of [w, where(a[1])]) { isNew(x.a); wrote(x); } }, (a, w) => ends(w));
    each(o, 'copyFile', (a) => { file(a[0]); rights(a[0]); return onto(a[1]); }, (a, r, w) => wrote(w), (a, w) => ends(w));
    // what was there before is asked first: a folder left by an earlier run is not its own
    each(o, 'cp', (a) => { const [from, to] = [abs(a[0]), abs(a[1])]; if (to !== null) { writeAll(to, from); emit({ e: 'gone', p: to }); } under(a[0], 'fs.cp', true); return to &&  [from, to, time()]; },
      (a, r, by) => { if (by) wroteAll(realOf(by[1]), by[0], by[2]); });
    // `will`: said before, as the others: when an asynchronous one is known to be done it can be long there
    each(o, 'mkdir', (a) => { if (abs(a[0]) !== null) emit({ e: 'will', p: abs(a[0]) }); if (abs(a[0]) !== null) there(path.dirname(abs(a[0]))); for (let p = abs(a[0]); p !== null; p = path.dirname(p)) { there(p); if (!deep(a) || exists(p) || p === path.dirname(p)) break; } },
      (a, r) => { if (!deep(a)) made(a[0]); else if (r) made(r); });
    for (const n of ['mkdtemp', 'mkdtempDisposable'])
      each(o, n, (a) => { const p = abs(a[0]); if (p !== null) { emit({ e: 'will', p: p + 'XXXXXX', n: 'temp' }); there(path.dirname(p + 'x')); } }, (a, r) => made(r && typeof r === 'object' && !(r instanceof Uint8Array) ? r.path : r, 'temp'));
    // everything else, now or in a later Node: not seen through
    for (const n of Object.keys(o)) {
      const base = n.endsWith('Sync') ? n.slice(0, -4) : n;
      if (known.has(base) || known.has(n) || typeof o[n] !== 'function') continue;
      const f = o[n];
      const seen = new Proxy(f, {
        apply(t, self, a) { look(() => cannot('fs.' + n)); return Reflect.apply(t, self, a); },
        construct(t, a, nt) { look(() => cannot('fs.' + n)); return Reflect.construct(t, a, nt); },
      });
      try { o[n] = seen; } catch { /* a getter alone */ }
      if (o[n] !== seen) Object.defineProperty(o, n, { value: seen, configurable: true, writable: true, enumerable: true });
    }
  }
  // The times of a thing made during this run are the clock by another name.
  // The round began when its folder was named; a child asks about the same round.
  const start = (KEEP && parseInt(path.basename(KEEP), 16) || time()) - 2000;
  // isFile() and the like look at the mode themselves, and `cp` at which of two files is which
  const STATS = (f) => /^node:internal\/fs\/(utils|cp\/cp(-sync)?)$/.test(f.getFileName());
  const INNER = new Set(['mode', 'ino', 'dev']);
  const PRINT = Symbol.for('nodejs.util.inspect.custom');
  function lazy(s, line) {
    if (!s || typeof s !== 'object') return;
    const all = Object.entries(s);
    for (const [k, was] of all) {
      let v = was;
      const ms = /^[a-z]+time(Ms|Ns)$/.test(k) ? (k.endsWith('Ns') ? Number(v / 1000000n) : Number(v)) : 0;
      Object.defineProperty(s, k, { enumerable: true, configurable: true, set(x) { v = x; }, get() {
        if (ms >= start) cannot('clock');
        if (line && (!INNER.has(k) || byTest(STATS))) told(line);
        return v;
      } });
    }
    Object.defineProperty(s, PRINT, { configurable: true, writable: true, enumerable: false, value: () => Object.assign(Object.create(Object.getPrototypeOf(s)), s) });
  }
  const exists = (p) => { try { R.lstatSync(p); return true; } catch { return false; } };
  let handles = false;
  function overHandle(h) { // the class of what fs.promises.open gives is not to be had before
    if (handles || !h || typeof h !== 'object' || typeof h.stat !== 'function') return;
    handles = true;
    const P = Object.getPrototypeOf(h);
    reader(P, 'stat', 'fstat');
    // through one that was opened only to read; the others say what they write
    for (const n of ['chmod', 'chown', 'utimes']) {
      const f = P[n];
      if (typeof f !== 'function') continue;
      P[n] = { [n](...a) { if (!opened.get(this.fd)) cannot('writes-outside'); return call(f, this, a); } }[n];
      copyProps(f, P[n]);
    }
  }
  function toWrite(h, w) { // each has ways to write of its own
    opened.set(h.fd, w); // its number can be taken and used
    for (const n of ['write', 'writev', 'writeFile', 'appendFile', 'truncate', 'utimes']) {
      const f = h[n];
      if (typeof f !== 'function') continue;
      const g = { [n](...a) {
        let own = true; // a time alone makes nothing its own
        look(() => { if (n === 'utimes') own = itsOwn(w); onto(w); });
        const deep = Error.stackTraceLimit;
        return call(f, h, a).then((x) => { look(() => (own ? wrote(w, h.fd) : ends(w))); return x; }, (e) => { look(() => ends(w)); throw clean(e, deep); });
      } }[n];
      copyProps(f, g);
      Object.defineProperty(h, n, { value: g, configurable: true, writable: true, enumerable: false });
    }
  }
  const onFd = (a) => a[1] && typeof a[1] === 'object' && a[1].fd != null;
  const inStream = (a) => { if (onFd(a)) fromOutside(a[1].fd); else notBy(byFlag(a[0], a[1] && a[1].flags)); };
  const outStream = (a) => { if (onFd(a)) return; if (a[1] && typeof a[1] === 'object' && a[1].start) file(a[0]); write(a[0]); };
  // `createReadStream` makes a `fs.ReadStream`, so this is the one door
  const doors = new Map();
  for (const [names, before] of [[['ReadStream', 'FileReadStream'], inStream], [['WriteStream', 'FileWriteStream'], outStream]]) {
    for (const n of names) {
      const C = fs[n];
      if (typeof C !== 'function') continue;
      if (doors.has(C)) { fs[n] = doors.get(C); continue; } // the same class by its older name
      const made = (a, s) => { look(() => before(a)); return s(); };
      try {
        fs[n] = new Proxy(C, {
          apply: (f, self, a) => made(a, () => Reflect.apply(f, self, a)),
          construct: (f, a, nt) => made(a, () => Reflect.construct(f, a, nt)),
        });
      } catch { /* below */ }
      if (fs[n] === C) cannot('recorder');
      else { C.prototype.constructor = fs[n]; doors.set(C, fs[n]); }
    }
  }
  wrap(fs, 'createReadStream', inStream);
  wrap(fs, 'createWriteStream', outStream);
  const nativeRealpath = [fs.realpath && fs.realpath.native, fs.realpathSync && fs.realpathSync.native];
  overFs(fs);
  overFs(fs.promises);
  for (const [i, n] of ['realpath', 'realpathSync'].entries()) {
    if (nativeRealpath[i]) { fs[n].native = nativeRealpath[i]; wrap(fs[n], 'native', (a) => there(a[0])); }
  }

  // ── the clock, chance and this machine ──
  // Node's own code keeps its first copies of these, so only the test and its packages get here
  // (what a test puts in their place through `mock` is asked for in its name).
  const RealDate = Date;
  RealDate.now = function now() { if (byTest()) cannot('clock'); return time(); };
  const ND = new Proxy(RealDate, {
    apply(t, self, a) { cannot('clock'); return Reflect.apply(t, self, a); },
    construct(t, a, nt) { if (a.length === 0) cannot('clock'); return Reflect.construct(t, a, nt === ND ? t : nt); },
  });
  RealDate.prototype.constructor = ND;
  globalThis.Date = ND;
  // The only callers of ours that are not the test, by the very function: what the runner times its
  // cases with, what `fetch` times itself with, and the clean world two of Node's files make. None
  // of them hands what it got to a test, and none calls what a test gave it.
  const INSIDE = new Set(['test_runner/harness createTestTree', 'test_runner/test run', 'test_runner/test postRun',
    'deps/undici/undici processResponseEndOfBody', 'deps/undici/undici coarsenedSharedCurrentTime',
    'test_runner/snapshot readFile', 'util getInternalGlobal', 'node:vm runInNewContext']);
  const frame = (f) => String(f.getFileName()).replace('node:internal/', '') + ' ' + f.getFunctionName();
  function byTest(but = (f) => INSIDE.has(frame(f))) {
    const E = Error;
    let from = null;
    try {
      const was = ['stackTraceLimit', 'prepareStackTrace'].map((k) => [k, Object.getOwnPropertyDescriptor(E, k)]);
      try {
        E.stackTraceLimit = 4;
        E.prepareStackTrace = (e, frames) => frames;
        const at = {};
        E.captureStackTrace(at, byTest);
        from = at.stack[1] || null;
      } finally { for (const [k, d] of was) if (d) Object.defineProperty(E, k, d); else delete E[k]; }
    } catch { from = null; }
    try { return !(from && String(from.getFileName()).startsWith('node:') && but(from)); } catch { return true; }
  }
  function reader(o, n, why) {
    const f = o && o[n];
    if (typeof f !== 'function') return;
    const g = function (...a) {
      if (!quiet && (why !== 'clock' || byTest())) cannot(why);
      return new.target ? Reflect.construct(f, a, new.target === g ? f : new.target) : call(f, this, a);
    };
    copyProps(f, g);
    // `os.uptime` in a text or a sum calls itself
    if (typeof f[Symbol.toPrimitive] === 'function') Object.defineProperty(g, Symbol.toPrimitive, { value: () => g(), configurable: true });
    if (f.prototype) g.prototype = f.prototype; // some are classes too
    try { o[n] = g; } catch { /* below */ }
    if (o[n] !== g) try { Object.defineProperty(o, n, { value: g, configurable: true, writable: true }); } catch { cannot('unwatched:' + n); }
  }
  reader(Math, 'random', 'random');
  for (const n of ['now', 'mark', 'measure', 'toJSON', 'eventLoopUtilization', 'timerify', 'getEntries', 'getEntriesByName', 'getEntriesByType']) reader(Object.getPrototypeOf(performance), n, 'clock');
  function getter(o, n, why) {
    for (let p = o; p; p = Object.getPrototypeOf(p)) {
      const d = Object.getOwnPropertyDescriptor(p, n);
      if (!d) continue;
      const get = d.get;
      const v = d.value;
      try { Object.defineProperty(p, n, { configurable: true, enumerable: d.enumerable, get() { cannot(why); return get ? Reflect.apply(get, this, []) : v; } }); } catch { /* fixed: no way in */ }
      return;
    }
  }
  for (const n of ['timeOrigin', 'nodeTiming']) getter(performance, n, 'clock');
  const hooks = require('node:perf_hooks');
  for (const n of ['monitorEventLoopDelay', 'eventLoopUtilization', 'timerify', 'createSlidingWindowHistogram']) reader(hooks, n, 'clock');
  const PO = new Proxy(hooks.PerformanceObserver, { construct(t, a, nt) { cannot('clock'); return Reflect.construct(t, a, nt); } });
  hooks.PerformanceObserver = PO;
  Object.defineProperty(globalThis, 'PerformanceObserver', { value: PO, configurable: true, writable: true });
  if (globalThis.Event) getter(globalThis.Event.prototype, 'timeStamp', 'clock');
  getter(hooks.PerformanceEntry.prototype, 'startTime', 'clock');
  reader(hooks, 'createHistogram', 'clock');
  const buffer = require('node:buffer');
  getter(buffer.File.prototype, 'lastModified', 'clock');
  // one made without a time has the time it was made, also when it is only printed
  const RealFile = buffer.File;
  const File = new Proxy(RealFile, { construct(t, a, nt) { if (!(a[2] && a[2].lastModified !== undefined)) cannot('clock'); return Reflect.construct(t, a, nt === File ? t : nt); } });
  RealFile.prototype.constructor = File;
  buffer.File = File;
  Object.defineProperty(globalThis, 'File', { value: File, configurable: true, writable: true });
  if (globalThis.FormData) for (const n of ['append', 'set']) {
    const put = globalThis.FormData.prototype[n];
    globalThis.FormData.prototype[n] = { [n](...a) { if (a[1] instanceof buffer.Blob && !(a[1] instanceof RealFile && a.length < 3)) cannot('clock'); return Reflect.apply(put, this, a); } }[n];
  }
  reader(URL, 'createObjectURL', 'random');
  if (globalThis.Navigator) getter(globalThis.Navigator.prototype, 'hardwareConcurrency', 'machine');
  if (globalThis.Temporal && globalThis.Temporal.Now) for (const n of Object.getOwnPropertyNames(globalThis.Temporal.Now)) reader(globalThis.Temporal.Now, n, 'clock');
  const DTF = Intl.DateTimeFormat.prototype;
  const fmt = Object.getOwnPropertyDescriptor(DTF, 'format');
  if (fmt && fmt.get) {
    const formats = new WeakMap(); // the same one each time it is asked for
    const noName = (f) => Object.defineProperty(f, 'name', { value: '', configurable: true });
    Object.defineProperty(DTF, 'format', { ...fmt, get() { const f = Reflect.apply(fmt.get, this, []); if (!formats.has(f)) formats.set(f, noName((d) => { if (d === undefined) cannot('clock'); return f(d); })); return formats.get(f); } });
  }
  const parts = DTF.formatToParts;
  DTF.formatToParts = function formatToParts(d) { if (d === undefined) cannot('clock'); return Reflect.apply(parts, this, [d]); };
  const big = process.hrtime.bigint;
  reader(process, 'hrtime', 'clock');
  process.hrtime.bigint = function bigint() { if (byTest()) cannot('clock'); return big(); };
  for (const n of ['uptime', 'cpuUsage', 'resourceUsage', 'memoryUsage', 'constrainedMemory', 'availableMemory', 'threadCpuUsage', 'getActiveResourcesInfo']) reader(process, n, 'machine');
  reader(process.memoryUsage, 'rss', 'machine');
  const bare = process._kill;
  if (bare) process._kill = function _kill(...a) { if (byTest((f) => /per_thread$/.test(f.getFileName()))) cannot('signal'); return Reflect.apply(bare, this, a); };
  reader(process, '_debugProcess', 'signal');
  for (const n of ['initgroups', 'setgroups', 'setegid', 'seteuid', 'setgid', 'setuid', '_getActiveHandles', '_getActiveRequests']) reader(process, n, 'machine');
  reader(process, 'execve', 'program:other');
  for (const n of ['loadEnvFile', 'binding', '_linkedBinding', 'dlopen']) reader(process, n, n === 'dlopen' ? 'native-addon' : 'process.' + n);
  const chdir = process.chdir;
  process.chdir = function (...a) { look(() => there(a[0])); return call(chdir, this, a); }; // from there on we see only its real name
  copyProps(chdir, process.chdir);
  const mine = new Set([process.pid]); // the programs this one started
  const signal = process.kill; // to a program that is not its own: another test can wait for that
  process.kill = function kill(pid, ...a) { if (!mine.has(Math.abs(Number(pid)))) cannot('signal'); return Reflect.apply(signal, this, [pid, ...a]); };
  if (process.report) { reader(process.report, 'getReport', 'machine'); reader(process.report, 'writeReport', 'writes-outside'); wrap(process.report, 'writeReport', named); }
  // where it writes one, and when: that it does so later, by itself, nobody sees
  for (const n of process.report ? ['directory', 'filename', 'signal', 'reportOnSignal', 'reportOnFatalError', 'reportOnUncaughtException'] : []) {
    const d = Object.getOwnPropertyDescriptor(process.report, n);
    if (d && d.set && d.configurable) Object.defineProperty(process.report, n, { ...d, set(v) { cannot('writes-outside'); return Reflect.apply(d.set, this, [v]); } });
  }
  const os = require('node:os');
  for (const n of ['freemem', 'loadavg', 'uptime', 'networkInterfaces', 'getPriority', 'cpus', 'hostname', 'userInfo', 'release', 'version', 'totalmem', 'availableParallelism']) reader(os, n, 'machine');
  reader(os, 'setPriority', 'signal'); // of another program too
  const homedir = os.homedir;
  os.homedir = function (...a) { if (!process.env[isWin ? 'USERPROFILE' : 'HOME']) cannot('machine'); return call(homedir, this, a); }; // else the account's own
  copyProps(homedir, os.homedir);
  for (const n of ['randomBytes', 'pseudoRandomBytes', 'randomFill', 'randomFillSync', 'randomInt', 'randomUUID', 'randomUUIDv7',
    'generateKey', 'generateKeySync', 'generateKeyPair', 'generateKeyPairSync', 'generatePrime', 'generatePrimeSync', 'createECDH', 'createDiffieHellman', 'getDiffieHellman', 'sign', 'publicEncrypt', 'encapsulate', 'createDiffieHellmanGroup', 'DiffieHellman', 'DiffieHellmanGroup', 'ECDH', 'prng', 'rng', 'secureHeapUsed', 'getFips', 'setFips', 'setEngine'])
    reader(crypto, n, 'random');
  reader(crypto.Sign.prototype, 'sign', 'random'); // most kinds put chance in it
  for (const n of ['getRandomValues', 'randomUUID']) reader(Object.getPrototypeOf(crypto.webcrypto), n, 'random');
  reader(Object.getPrototypeOf(crypto.webcrypto.subtle), 'generateKey', 'random');
  for (const n of ['sign', 'encrypt', 'wrapKey', 'encapsulateKey', 'encapsulateBits']) reader(Object.getPrototypeOf(crypto.webcrypto.subtle), n, 'random');

  // ── what this Node has and nobody has looked at (Rust says which) ──
  const NEW = new Map();
  for (const x of (process.env.AIB_TEST_NEW || '').split(',')) {
    const i = x.indexOf('.');
    if (i > 0) NEW.set(x.slice(0, i), [...(NEW.get(x.slice(0, i)) || []), x.slice(i + 1)]);
    else if (x) cannot('new-node');
  }
  function fresh(m, o) {
    const names = NEW.get(m);
    if (!names || !o) return;
    NEW.delete(m);
    for (const n of names) {
      const [c, q] = n.split('#');
      const of = q ? o[c] && o[c].prototype : o;
      const d = of && Object.getOwnPropertyDescriptor(of, q || c);
      if (!d) cannot('new:' + m);
      else if (typeof d.value === 'function') reader(of, q || c, 'new:' + m + '.' + n);
      else getter(of, q || c, 'new:' + m + '.' + n);
    }
  }
  const here = { fs, 'fs/promises': fs.promises, process, globalThis, module: mod, crypto, os, Math, Date: RealDate, Intl, performance: Object.getPrototypeOf(performance) };
  for (const m of Object.keys(here)) fresh(m, here[m]);

  // ── what Node has built in that reads or talks by itself ──
  const SAFE = new Set(['assert', 'assert/strict', 'async_hooks', 'buffer', 'child_process', 'console', 'constants', 'crypto', 'diagnostics_channel', 'dns',
    'dns/promises', 'domain', 'events', 'fs', 'fs/promises', 'http', 'http2', 'https', 'module', 'net', 'os', 'path', 'path/posix', 'path/win32',
    'perf_hooks', 'process', 'punycode', 'querystring', 'readline', 'readline/promises', 'stream', 'stream/consumers', 'stream/promises', 'stream/web',
    'string_decoder', 'sys', 'test', 'test/reporters', 'timers', 'timers/promises', 'tls', 'tty', 'url', 'util', 'util/types', 'v8', 'vm',
    'worker_threads', 'zlib', '_http_agent', '_http_client', '_http_common', '_http_incoming', '_http_outgoing', '_http_server', '_stream_duplex',
    '_stream_passthrough', '_stream_readable', '_stream_transform', '_stream_wrap', '_stream_writable', '_tls_common', '_tls_wrap', 'dgram']);
  const builtin = (s) => { const n = String(s).replace(/^node:/, ''); if (!SAFE.has(n)) cannot('builtin:' + n); else if (NEW.has(n)) { fresh(n, getBuiltin('node:' + n)); if (sync) sync(); } };
  const sync = mod.syncBuiltinESMExports;
  const getBuiltin = process.getBuiltinModule;
  if (typeof getBuiltin === 'function') process.getBuiltinModule = function getBuiltinModule(s) { if (mod.isBuiltin(String(s))) builtin(s); return getBuiltin(s); };
  const vm = require('node:vm');
  for (const n of ['createContext', 'runInNewContext', 'SourceTextModule']) { // a new global has its own clock and chance
    const f = vm[n];
    if (typeof f === 'function') vm[n] = new Proxy(f, { apply(t, s, a) { if (byTest()) cannot('vm-context'); return Reflect.apply(t, s, a); }, construct(t, a, nt) { cannot('vm-context'); return Reflect.construct(t, a, nt); } });
  }
  const inNew = vm.Script.prototype.runInNewContext;
  vm.Script.prototype.runInNewContext = { runInNewContext(...a) { if (byTest()) cannot('vm-context'); return Reflect.apply(inNew, this, a); } }.runInNewContext;
  wt.Worker = new Proxy(wt.Worker, { construct(t, a, nt) { cannot('worker'); look(tell); return Reflect.construct(t, a, nt === wt.Worker ? t : nt); } });
  wt.Worker.prototype.constructor = wt.Worker;
  const v8 = require('node:v8');
  for (const n of ['getHeapStatistics', 'getHeapSpaceStatistics', 'getHeapSnapshot', 'getHeapCodeStatistics',
    'getCppHeapStatistics', 'queryObjects', 'startCpuProfile']) reader(v8, n, 'machine');
  for (const n of ['takeCoverage', 'setHeapSnapshotNearHeapLimit']) reader(v8, n, 'writes-outside');
  reader(v8, 'setFlagsFromString', 'v8-flags'); // some of them write files
  reader(v8, 'writeHeapSnapshot', 'writes-outside');
  wrap(v8, 'writeHeapSnapshot', named);
  if (v8.GCProfiler) reader(v8.GCProfiler.prototype, 'start', 'machine');
  reader(vm, 'measureMemory', 'machine');

  // ── the network: only a server this very process opened is not outside ──
  const net = require('node:net');
  const servers = new Set();
  const pipe = (p) => (isWin ? String(p).toLowerCase() : path.resolve(String(p)));
  const listen = net.Server.prototype.listen;
  net.Server.prototype.listen = function (...a) {
    const want = a[0] && typeof a[0] === 'object' ? a[0].port : a[0];
    if (Number(want) > 0) cannot('fixed-port'); // free now is not free next time
    const at = a[0] && typeof a[0] === 'object' ? a[0].path : a[0];
    if (typeof at === 'string' && !(Number(at) >= 0)) look(() => write(at)); // a socket is a file
    if (a[0] && typeof a[0] === 'object' && a[0].fd != null) cannot('fixed-port');
    servers.add(this);
    return call(listen, this, a);
  };
  const open = (is) => { for (const s of servers) { const at = s.address(); if (at && is(at)) return true; } return false; };
  const connect = net.Socket.prototype.connect;
  net.Socket.prototype.connect = function (...a) {
    let o = Array.isArray(a[0]) ? a[0][0] : a[0];
    if (!o || typeof o !== 'object') o = isNaN(Number(o)) ? { path: o } : { port: o, host: typeof a[1] === 'string' ? a[1] : undefined };
    const own = o.path ? open((at) => typeof at === 'string' && pipe(at) === pipe(o.path))
      : open((at) => at.port === Number(o.port)) && (o.host == null || /^(localhost|127\.0\.0\.1|::1|::ffff:127\.0\.0\.1)$/.test(String(o.host)));
    if (!own) cannot('network');
    return Reflect.apply(connect, this, a);
  };
  const tls = require('node:tls');
  reader(tls, 'connect', 'clock'); // a certificate has a last day
  reader(tls, 'getCACertificates', 'machine'); // this computer's own
  reader(tls.Server.prototype, 'getTicketKeys', 'random');
  tls.TLSSocket = new Proxy(tls.TLSSocket, {
    construct(t, a, nt) { if (!(a[1] && a[1].isServer)) cannot('clock'); return Reflect.construct(t, a, nt === tls.TLSSocket ? t : nt); },
    apply(t, self, a) { cannot('clock'); return Reflect.apply(t, self, a); },
  });
  for (const n of ['_createServerHandle', 'BoundSocket', '_TransferredBoundSocket']) reader(net, n, 'fixed-port');
  const dgram = require('node:dgram');
  for (const n of ['bind', 'bindSync', 'send', 'sendto', 'connect', 'connectSync']) reader(dgram.Socket.prototype, n, 'network');
  reader(dgram, '_createSocketHandle', 'network');
  const dns = require('node:dns');
  for (const o of [dns, dns.promises, dns.Resolver.prototype, dns.promises.Resolver.prototype]) {
    reader(o, 'getServers', 'machine');
    for (const n of Object.getOwnPropertyNames(o)) if (/^(lookup|resolve|reverse)/.test(n)) {
      const f = o[n];
      if (typeof f !== 'function') continue;
      o[n] = function (...a) { if (!/^(localhost|127\.0\.0\.1|::1)$/.test(String(a[0]))) cannot('network'); return Reflect.apply(f, this, a); };
      copyProps(f, o[n]);
    }
  }

  // ── other programs: only this same Node, carrying this same file, can be followed ──
  const cp = require('node:child_process');
  function follows(o) { // options as Node itself has worked them out
    const env = o.envPairs || Object.entries(o.env || process.env).map(([k, v]) => k + '=' + v);
    const has = (k, v) => env.some((x) => String(x) === k + '=' + v);
    return !o.shell && has('AIB_TEST_TRACE', TRACE) && env.some((x) => String(x).startsWith('NODE_OPTIONS=') && String(x).includes(process.env.AIB_TEST_HOOK || __filename));
  }
  function sameNode(f, o) {
    let p = String(f);
    let env = o.env;
    if (!/[\\/]/.test(p)) {
      if (env && isWin) env = undefined; // the search there is the starter's own
      const dirs = String((env && env.PATH) ?? process.env.PATH ?? '').split(path.delimiter).map((d) => d || '.'); // empty: this very folder
      // every nearer place is an input: a `node` can come there
      const hit = dirs.flatMap((d) => (isWin ? [p, p + '.exe'] : [p]).map((n) => path.resolve(o.cwd ? abs(o.cwd) : cwd(), d, n))).find((q) => { there(q); return kind(q) === 'file'; });
      if (!hit) return false;
      p = hit;
    } else there(path.resolve(o.cwd ? abs(o.cwd) : cwd(), p));
    try { return R.realpathSync(p) === R.realpathSync(process.execPath); } catch { return false; }
  }
  // Flags that change how Node reads files, or make it read some, are asked for by nobody we know.
  const FLAG = /^(-e|-p|-pe|--eval|--print|--input-type=.*|--no-warnings|--test-reporter=tap|--test-reporter-destination=.*|--experimental-strip-types|--no-experimental-strip-types)$/;
  function plainArgs(args) {
    for (let i = 0; i < args.length; i++) {
      const x = String(args[i]);
      if (!x.startsWith('-')) return true;
      if (/^(-e|-p|-pe|--eval|--print)$/.test(x)) { i++; continue; }
      if (/^(-r|--require|--import)$/.test(x)) { i++; continue; }
      if (!FLAG.test(x)) return false;
    }
    return true;
  }
  // Settings of Node that make it read no file we do not see (a module put in first is seen as any other).
  const SETTING = /^(-r|--require|--import|--max-old-space-size|--max-semi-space-size|--stack-trace-limit|--use-openssl-ca|--use-bundled-ca|--use-system-ca|--(no-)?warnings|--(no-|throw-|trace-)?deprecation|--trace-warnings|--trace-uncaught|--disable-warning|--unhandled-rejections|--dns-result-order|--conditions|-C|--(no-)?experimental-(strip-types|transform-types|vm-modules|require-module|detect-module|global-navigator)|--enable-source-maps|--preserve-symlinks|--preserve-symlinks-main)$/;
  function known1(o) {
    const parts = o.match(/(?:"(?:\\.|[^"\\])*"|[^\s"])+/g) || [];
    return parts.every((x) => !x.startsWith('-') || SETTING.test(x.replace(/=[^]*$/, '')));
  }
  const gives = (stdio) => { // the numbers a program gets
    for (const x of [stdio].flat()) for (const n of [x, x && x.fd]) if (typeof n === 'number' && opened.get(n)) emit({ e: 'lent', p: opened.get(n).a });
  };
  function named(a) { if (typeof a[0] === 'string') write(a[0]); } // it writes what is named
  const nameOf = (f) => path.basename(String(f)).slice(0, 60);
  // folders that Node itself writes to as it ends; ours are the same for all tests
  const ENDS = ['NODE_V8_COVERAGE', 'NODE_COMPILE_CACHE'];
  const atFirst = ENDS.map((k) => process.env[k] || '');
  const writesAtEnd = (o) => ENDS.some((k, n) => {
    const all = o.envPairs ? o.envPairs.map(String).filter((x) => x.startsWith(k + '=')).map((x) => x.slice(k.length + 1)) : [(o.env || process.env)[k]];
    return String(all.at(-1) ?? '') !== atFirst[n];
  });
  // said before it begins: one that ends meanwhile may have met it
  function before(f, o) { tell(); gives(o.stdio); if (writesAtEnd(o) && sameNode(f, o)) cannot('writes-outside'); }
  function child(f, args, o, pid) { // one line for each program started; Rust wants a begin and an end from it
    const node = sameNode(f, o);
    if (node && follows(o) && plainArgs(args)) return emit({ e: 'child', of: pid || 0 });
    cannot('program:' + nameOf(f));
    if (node && !o.shell && !follows(o)) cannot('node-apart');
  }
  const spawn = cp.ChildProcess.prototype.spawn;
  cp.ChildProcess.prototype.spawn = function (o) {
    look(() => before(o && o.file, o || {}));
    const r = Reflect.apply(spawn, this, [o]);
    if (this.pid) mine.add(this.pid);
    look(() => child(o && o.file, ((o && o.args) || []).slice(1), o || {}, this.pid));
    return r;
  };
  const spawnSync = cp.spawnSync;
  cp.spawnSync = function (...a) {
    const o = (Array.isArray(a[1]) ? a[2] : a[1]) || {};
    look(() => before(o.shell ? 'sh' : a[0], o));
    const r = Reflect.apply(spawnSync, this, a);
    look(() => child(o.shell ? 'sh' : a[0], Array.isArray(a[1]) ? a[1] : [], o, r && r.pid));
    return r;
  };
  copyProps(spawnSync, cp.spawnSync);
  wrap(cp, 'execSync', (a) => { tell(); gives(a[1] && a[1].stdio); cannot('program:sh'); });
  const execFileSync = cp.execFileSync;
  cp.execFileSync = function (...a) { // no number of the process to be had: Rust counts the begins
    const args = Array.isArray(a[1]) ? a[1] : [];
    const o = (Array.isArray(a[1]) || a[1] == null ? a[2] : a[1]) || {};
    look(() => before(o.shell ? 'sh' : a[0], o));
    try { return call(execFileSync, this, a); } finally { look(() => child(o.shell ? 'sh' : a[0], args, o, 0)); }
  };
  copyProps(execFileSync, cp.execFileSync);


  // ── modules: read by Node itself, so asked through its own hooks ──
  const there_ = (p) => there(p);
  const scoped = new Set();
  function scopes(from) { // the package.json that says how a file is read, and each nearer one that is not there
    for (let d = from; !scoped.has(d); d = path.dirname(d)) {
      scoped.add(d);
      const p = path.join(d, 'package.json');
      let there = false;
      try { there = R.statSync(p).isFile(); } catch { /* not there */ }
      if (there) { file(p); return; }
      there_(p);
      if (path.dirname(d) === d) return;
    }
  }
  const asked2 = new Map();
  /// Everything that could have been found instead for `s`, up to what was found (`got`, a real
  /// path, null = nothing). False: a name that could be found in a way not looked at here.
  function wanted(s, parent, got, paths) { // `paths`: where the module itself looks, when it says so
    const from = !parent ? cwd() : parent.startsWith('file:') ? path.dirname(url.fileURLToPath(parent)) : path.isAbsolute(parent) ? path.dirname(parent) : cwd();
    const key = [from, s, ...(paths || [])].join('\0');
    const before = asked2.get(key);
    if (before !== undefined && got !== null) return before;
    const main = (b) => {
      let m;
      const p = path.join(b, 'package.json');
      there(p);
      stem(b, 'index');
      try { m = JSON.parse(R.readFileSync(p, 'utf8')).main; file(p); } catch { return; }
      if (typeof m === 'string') { const f = path.resolve(b, m); stem(path.dirname(f), path.basename(f)); stem(f, 'index'); }
    };
    const at = (b) => { stem(path.dirname(b), path.basename(b)); main(b); };
    const inUrl = (u) => at(url.fileURLToPath(new URL(u.replace(/[?#].*$/, ''), url.pathToFileURL(path.join(from, 'x')))));
    let all = true;
    if (/^\.{0,2}[\\/]|^\.{1,2}$|^[A-Za-z]:[\\/]/.test(s)) {
      at(path.resolve(from, s));
      if (/[%?#]/.test(s)) inUrl(s);
    } else if (s.startsWith('file:')) inUrl(s);
    else if (s.startsWith('#')) { scopes(from); all = got !== null && inPackage(from, got); } else {
      const seg = s.split('/');
      const name = seg.slice(0, s.startsWith('@') ? 2 : 1).join('/');
      const rest = seg.slice(s.startsWith('@') ? 2 : 1).join('/');
      const places = [];
      let found = false;
      if (paths) places.push(...paths.map((p) => path.resolve(p)));
      else for (let d = from; ; d = path.dirname(d)) { if (path.basename(d) !== 'node_modules') places.push(path.join(d, 'node_modules')); if (path.dirname(d) === d) break; }
      for (const p of [...places, ...(paths ? [] : mod.globalPaths || [])]) { // every nearer place that could win, up to the one that did
        const b = path.join(p, name);
        stem(path.dirname(b), path.basename(b));
        let real = null;
        try { real = R.realpathSync(b); if (!R.statSync(b).isDirectory()) real = null; } catch { /* not there */ }
        if (real === null) {
          // a file of that name, with or without an ending
          if (got !== null && path.dirname(got) === realOf(path.dirname(b)) && (path.basename(got) + '.').startsWith(path.basename(b) + '.')) { found = true; break; }
          continue;
        }
        main(b);
        if (rest) at(path.join(b, rest));
        if (got !== null && (got + path.sep).startsWith(real + path.sep)) { found = true; break; }
        if (got === null) all = false; // there, and still not found: `exports` says why, or a file it names
      }
      scopes(from); // a package can ask for itself by name
      if (got !== null && !found && ownName(from) !== name) all = false; // found some other way
    }
    if (got !== null) asked2.set(key, all);
    return all;
  }
  /// `#name` can stand for a file of the package itself or for another package, which could also be
  /// found nearer; only the first is seen through.
  function inPackage(from, got) {
    for (let d = from; ; d = path.dirname(d)) {
      if (kind(path.join(d, 'package.json')) === 'file') { const r = path.relative(realOf(d), got); return !path.isAbsolute(r) && !r.split(path.sep).some((x) => x === '..' || x === 'node_modules'); }
      if (path.dirname(d) === d) return false;
    }
  }
  function ownName(from) {
    for (let d = from; ; d = path.dirname(d)) {
      try { return JSON.parse(R.readFileSync(path.join(d, 'package.json'), 'utf8')).name; } catch (e) { if (e.code !== 'ENOENT' && e.code !== 'ENOTDIR') return null; }
      if (path.dirname(d) === d) return null;
    }
  }
  if (typeof mod.registerHooks === 'function') {
    mod.registerHooks({
      resolve(s, c, next) {
        if (mod.isBuiltin(s)) { builtin(s); return next(s, c); }
        if (/^(data|blob):/.test(s)) return next(s, c); // carries itself
        if (/^[a-z][a-z0-9+.-]+:/i.test(s) && !/^(file:|[a-z]:)/i.test(s)) cannot('import:' + s.split(':')[0]);
        const from = c && c.parentURL;
        let r;
        try { r = next(s, c); } catch (e) {
          clean(e);
          look(() => { if (!wanted(s, from, null)) cannot('unresolved'); }); throw e; }
        look(() => {
          const got = r && typeof r.url === 'string' && r.url.startsWith('file:') ? realOf(url.fileURLToPath(r.url.replace(/[?#].*$/, ''))) : null;
          if (!wanted(s, from, got)) cannot('unresolved');
        });
        return r;
      },
      load(u, c, next) {
        if (u.startsWith('file:')) look(() => {
          const p = url.fileURLToPath(u.replace(/[?#].*$/, ''));
          if (p.endsWith('.node')) cannot('native-addon');
          file(p);
          // `node:crypto`'s own getRandomValues cannot be wrapped (fixed by Node): its name is enough
          try { if (R.readFileSync(p).includes('getRandomValues')) cannot('random'); } catch { /* seen above */ }
          scopes(path.dirname(p));
          const ext = path.extname(p);
          stem(path.dirname(p), path.basename(p, ext));
        });
        return next(u, c);
      },
    });
  } else cannot('old-node');
  // `require.resolve` does not pass the hooks in every Node
  const byName = mod._resolveFilename;
  mod._resolveFilename = function (s, parent, main, o) {
    const paths = parent && Array.isArray(parent.paths) ? [...parent.paths, ...(mod.globalPaths || [])] : undefined;
    const from = parent && (parent.filename || (parent.id !== '<repl>' && parent.id)) || null;
    if (o && o.paths) cannot('resolve-paths');
    let r;
    try { r = Reflect.apply(byName, this, arguments); } catch (e) {
      clean(e);
      look(() => { if (!wanted(String(s), from, null, paths)) cannot('unresolved'); }); throw e; }
    if (!mod.isBuiltin(String(s))) look(() => { if (!wanted(String(s), from, realOf(r), paths)) cannot('unresolved'); });
    return r;
  };
  const MODULES = (f) => f.getFileName().startsWith('node:internal/modules/');
  const find = mod._findPath;
  mod._findPath = function (...a) { if (byTest(MODULES)) cannot('module._findPath'); return Reflect.apply(find, this, a); };
  reader(mod, 'findPackageJSON', 'module.findPackageJSON');
  const packageOf = Object.getOwnPropertyDescriptor(mod, '_readPackage'); // reading it says a warning in some Nodes
  const readPackage = packageOf && packageOf.value;
  if (packageOf && packageOf.get) Object.defineProperty(mod, '_readPackage', { ...packageOf, get() { cannot('module._readPackage'); return Reflect.apply(packageOf.get, mod, []); } });
  if (typeof readPackage === 'function') mod._readPackage = function (...a) { if (byTest(MODULES)) cannot('module._readPackage'); return Reflect.apply(readPackage, this, a); };
  const statOf = Object.getOwnPropertyDescriptor(mod, '_stat');
  if (statOf && statOf.get) Object.defineProperty(mod, '_stat', { ...statOf, get() { cannot('module._stat'); return Reflect.apply(statOf.get, mod, []); } });
  else reader(mod, '_stat', 'module._stat');
  for (const n of ['register', 'registerHooks', 'enableCompileCache']) reader(mod, n, 'module.' + n);
  look(() => scopes(cwd()));
  process.execArgv = process.execArgv.filter((x, i, all) => !all.some((y) => KEEP && y.startsWith('--test-reporter-destination=' + KEEP)) || !x.startsWith('--test-reporter')); // ours, not the test's
  // what Node reads before any of this: its main file by name, and what its settings name
  look(() => { if (process.argv[1] && path.isAbsolute(process.argv[1])) { there(process.argv[1]); wanted(process.argv[1], null, null); } });
  for (const n of ['NODE_EXTRA_CA_CERTS', 'OPENSSL_CONF', 'SSL_CERT_FILE']) if (process.env[n]) look(() => file(process.env[n]));
  // files that name more files, or are read by what is no JavaScript
  if (process.env.OPENSSL_CONF) look(() => { if (/^\s*\.include/m.test(R.readFileSync(process.env.OPENSSL_CONF, 'latin1'))) cannot('openssl-include'); });
  // (Rust has looked at the ones it was itself given; a child can be given others)
  let given = {};
  try { given = JSON.parse(process.env.AIB_TEST_GIVEN); } catch { /* none */ }
  for (const n of Object.keys(given)) if ((process.env[n] || '') !== given[n]) cannot('setting:' + n);
  if (!known1(process.env.NODE_OPTIONS || '')) cannot('node-options');
  if (process.sourceMapsEnabled) cannot('source-maps');
  reader(process, 'setSourceMapsEnabled', 'source-maps');
  reader(mod, 'setSourceMapsSupport', 'source-maps');
  const util = require('node:util');
  const sites = util.getCallSites;
  if (typeof sites === 'function') {
    util.getCallSites = function getCallSites(...a) { if (a.some((x) => x && x.sourceMap)) cannot('source-maps'); return Reflect.apply(sites, this, a); };
  }
  sync();

  const kill = process.reallyExit;
  if (typeof kill === 'function') process.reallyExit = function (...a) { bye(); return Reflect.apply(kill, this, a); };
  let gone = false;
  function bye() { if (gone) return; gone = true; look(tell); if (!broken) emit({ e: 'end' }); }
  emit({ e: 'begin', node: process.version, of: process.ppid });
  // after the test's own `exit` listeners, which may still read
  const say = process.emit;
  Object.defineProperty(Object.getPrototypeOf(process), 'emit', { configurable: true, writable: true, enumerable: false, value: function emit(name) {
    const r = Reflect.apply(say, this, arguments);
    if (name === 'exit' && this === process) bye();
    return r;
  } });
}
if (TRACE && wt.isMainThread) {
  const { appendFileSync } = require('node:fs');
  try { record(); } catch { // another Node than any we know: the test runs as ever, and is never used again
    try { appendFileSync(TRACE, JSON.stringify({ e: 'cannot', why: 'recorder', pid: process.pid }) + '\n'); } catch { /* no trace is no green either */ }
  }
}
