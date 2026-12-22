// SPDX-License-Identifier: Apache-2.0
'use strict';
// What a Node test reads, written down as it reads it. `aib-test` puts this file in with
// NODE_OPTIONS=--require; every Node the test starts gets it the same way. It writes names and
// sha256 sums to the file named by AIB_TEST_TRACE, one JSON object a line, and nothing else: no
// content, nothing sent anywhere. All judging is done in Rust (crates/aib-test/src/trace.rs).
//
//   begin / end    one of each per process; one without the other: the record is not whole
//   file h|null    read, with its sum at that moment (null: could not be read)
//   dir h          listed, with the sum of its names
//   there s        asked whether it is there: 'file' | 'dir' | 'none'
//   stat s z t     asked what it is like; s as above, its size and the time it was changed
//   link l         on the way to what was asked: a link and what it says
//   stem h         the names in a folder that begin like the module asked for (foo, foo.js, foo/)
//   made           a folder this run has made; what is in it from here on is its own
//   write k        about to be written, moved or removed; k = where the first bytes were kept
//   wrote h        what the test left in a file it wrote
//   cannot         something this file cannot see through: the test is run every time
//
// A function of `fs` that is not in the tables below is wrapped as `cannot`, so a new Node with a
// new way to read files makes tests run, not lie.
const TRACE = process.env.AIB_TEST_TRACE;
const wt = require('node:worker_threads');
if (TRACE && wt.isMainThread && !globalThis[Symbol.for('aib.test.record')]) {
  Object.defineProperty(globalThis, Symbol.for('aib.test.record'), { value: true });
  const fs = require('node:fs');
  const path = { ...require('node:path') }; // the test may put others in its place
  const mod = require('node:module');
  const crypto = require('node:crypto');
  const url = require('node:url');
  const KEEP = process.env.AIB_TEST_KEEP;
  // settings that differ from window to window: given empty, and here gone, so all tests see the same
  for (const n of (process.env.AIB_TEST_BLANK || '').split(',')) if (n && process.env[n] === '') delete process.env[n];
  const ROOT = process.env.AIB_TEST_ROOT;
  // the real ones, taken before anything is wrapped
  const R = {};
  for (const n of ['openSync', 'writeSync', 'closeSync', 'fstatSync', 'readFileSync', 'readdirSync', 'statSync', 'lstatSync',
    'copyFileSync', 'realpathSync', 'readlinkSync']) R[n] = fs[n].bind(fs);
  const cwd = process.cwd.bind(process);
  const isWin = process.platform === 'win32';
  const noCase = isWin || process.platform === 'darwin';
  const hash = crypto.createHash;
  const time = Date.now;

  let fd = -1;
  let id = '';
  function emit(o) {
    o.pid = process.pid;
    const line = Buffer.from(JSON.stringify(o) + '\n');
    try {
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
  function abs(p) {
    if (p instanceof URL || (p && typeof p === 'object' && typeof p.href === 'string' && p.protocol === 'file:')) p = url.fileURLToPath(p);
    if (p instanceof Uint8Array) {
      const b = Buffer.from(p);
      p = b.toString();
      if (!Buffer.from(p).equals(b)) cannot('odd-name');
    }
    if (typeof p !== 'string') return null;
    if (isWin && /^[a-z]:(?![\\/])/i.test(p)) cannot('odd-name'); // the folder a drive was left in
    const raw = path.isAbsolute(p) ? p : cwd() + path.sep + p;
    // `link/..` is a place the system finds and text does not
    for (let i = raw.indexOf('..'); i > 0; i = raw.indexOf('..', i + 2)) {
      if (!/[\\/]/.test(raw[i - 1]) || (raw[i + 2] !== undefined && !/[\\/]/.test(raw[i + 2]))) continue;
      if (linkAt(path.resolve(raw.slice(0, i))) !== null) cannot('link-then-up');
    }
    const a = path.resolve(raw);
    links(a);
    return a;
  }
  const isLink = new Map(); // folder or file -> what it says, null = no link
  function linkAt(a) {
    let l = isLink.get(a);
    if (l === undefined) {
      l = null;
      try { if (R.lstatSync(a).isSymbolicLink()) l = R.readlinkSync(a); } catch { return null; } // not there: may still come
      isLink.set(a, l);
    }
    return l;
  }
  const walked = new Set();
  function links(a) { // every link on the way, as far as it goes
    for (let n = 0; n < 40 && !walked.has(a); n++) {
      walked.add(a);
      const l = linkAt(a);
      if (l !== null) { emit({ e: 'link', p: a, l }); links(path.resolve(path.dirname(a), l)); }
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
    try { names = R.readdirSync(a).sort(); } catch { return there(a); }
    emit({ e: 'dir', p: a, h: sum(names.join('\n')) });
  }
  const asked = new Set();
  function there(p) {
    const a = abs(p);
    if (a === null || ours(a)) return;
    let s = 'none';
    try { const t = R.statSync(a); s = t.isDirectory() ? 'dir' : 'file'; } catch { /* none */ }
    const key = a + '\0' + s;
    if (asked.has(key)) return;
    asked.add(key);
    emit({ e: 'there', p: a, s });
  }
  function stat(p) {
    const a = abs(p);
    if (a === null || ours(a)) return;
    let o = { e: 'stat', p: a, s: 'none' };
    try {
      const t = R.statSync(a, { bigint: true });
      o = { e: 'stat', p: a, s: t.isDirectory() ? 'dir' : 'file', z: String(t.size), t: String(t.mtimeNs) };
    } catch { /* none */ }
    const key = a + '\0' + o.s + o.z + o.t;
    if (asked.has(key)) return;
    asked.add(key);
    emit(o);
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
  const keptOf = new Map();
  function write(p) {
    const a = abs(p);
    if (a === null || ours(a) || a === '/dev/null' || keptOf.has(a)) return;
    let k = null;
    let was = 'none';
    try {
      const s = R.lstatSync(a);
      was = s.isDirectory() ? 'dir' : s.isFile() ? 'file' : 'other';
      if (was === 'file' && KEEP && ROOT && a.startsWith(ROOT + path.sep)) {
        k = path.join(KEEP, process.pid + '-' + kept++);
        R.copyFileSync(a, k);
      }
    } catch { k = null; }
    keptOf.set(a, k);
    emit({ e: 'write', p: a, k, was });
  }
  function made(p) { // under both its names, when a folder above it is a link (macOS: /tmp)
    const a = abs(p);
    if (a === null) return;
    emit({ e: 'made', p: a });
    let r = a;
    try { r = R.realpathSync(a); } catch { /* one name */ }
    if (r !== a) emit({ e: 'made', p: r });
  }
  function wrote(p) { // only what the test itself has just put there may be taken back later
    const a = abs(p);
    if (a === null || !keptOf.get(a)) return;
    let h = null;
    try { if (R.lstatSync(a).isFile()) h = sum(R.readFileSync(a)); } catch { /* removed */ }
    emit({ e: 'wrote', p: a, h });
  }

  // ── fs ──
  /// `before` sees the arguments; `after` is called with them once the call has succeeded.
  function wrap(o, name, before, after) {
    const f = o[name];
    if (typeof f !== 'function') return;
    const g = function (...a) {
      look(() => before(a));
      if (!after) return Reflect.apply(f, this, a);
      const done = (r) => look(() => after(a, r));
      const cb = a.at(-1);
      const calls = typeof cb === 'function' && !name.endsWith('Sync');
      const b = calls ? [...a.slice(0, -1), function (e, r) { if (!e) done(r); return Reflect.apply(cb, this, arguments); }] : a;
      const r = Reflect.apply(f, this, b);
      if (r && typeof r.then === 'function') return r.then((x) => { done(x); return x; });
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
  const isFd = (x) => typeof x === 'number' || (x && typeof x === 'object' && typeof x.fd === 'number');
  const deep = (a) => { // the options of a listing or a removal
    for (const x of a) if (x && typeof x === 'object' && x.recursive) return true;
    return false;
  };
  const ON_FD = ['read', 'readv', 'write', 'writev', 'close', 'fsync', 'fdatasync', 'ftruncate', 'fchmod', 'fchown', 'futimes'];
  const PLAIN = ['Stats', 'Dirent', 'Dir', 'constants', 'promises', '_toUnixTimestamp', 'F_OK', 'R_OK', 'W_OK', 'X_OK', 'Utf8Stream',
    'createReadStream', 'createWriteStream', 'ReadStream', 'WriteStream', 'FileReadStream', 'FileWriteStream'];
  const known = new Set([...ON_FD, ...PLAIN]);
  function each(o, base, before, after) {
    known.add(base);
    for (const n of [base, base + 'Sync']) wrap(o, n, before, after);
  }
  function overFs(o) {
    each(o, 'readFile', (a) => { if (!isFd(a[0])) file(a[0]); });
    each(o, 'open', (a) => {
      if (reads(a[1])) return file(a[0]);
      if (typeof a[1] === 'number' || /r|\+/.test(a[1])) file(a[0]);
      write(a[0]);
    }, (a, r) => overHandle(r));
    for (const n of ['readdir', 'opendir']) each(o, n, (a) => { if (deep(a)) cannot('lists-deep'); dir(a[0]); });
    for (const n of ['stat', 'lstat']) each(o, n, (a) => stat(a[0]), (a, r) => young(r));
    each(o, 'fstat', () => cannot('fstat'));
    each(o, 'access', (a) => { if (typeof a[1] === 'number' && a[1] !== 0) stat(a[0]); else there(a[0]); });
    for (const n of ['exists', 'realpath']) each(o, n, (a) => there(a[0]));
    each(o, 'readlink', (a) => there(a[0])); // the link itself is written down on the way
    for (const n of ['writeFile', 'appendFile', 'truncate', 'unlink'])
      each(o, n, (a) => { if (!isFd(a[0])) write(a[0]); }, (a) => { if (!isFd(a[0])) wrote(a[0]); });
    for (const n of ['rm', 'rmdir'])
      each(o, n, (a) => { if (deep(a)) { there(a[0]); emit({ e: 'gone', p: abs(a[0]) }); } else write(a[0]); }, (a) => { if (!deep(a)) wrote(a[0]); });
    for (const n of ['chmod', 'chown', 'lchown', 'lchmod', 'utimes', 'lutimes']) each(o, n, (a) => emit({ e: 'gone', p: abs(a[0]) }));
    each(o, 'rename', (a) => { file(a[0]); write(a[0]); write(a[1]); }, (a) => { wrote(a[0]); wrote(a[1]); });
    each(o, 'copyFile', (a) => { file(a[0]); write(a[1]); }, (a) => wrote(a[1]));
    // what was there before is asked first: a folder left by an earlier run is not its own
    each(o, 'mkdir', (a) => { if (abs(a[0]) !== null) there(path.dirname(abs(a[0]))); for (let p = abs(a[0]); p !== null; p = path.dirname(p)) { there(p); if (!deep(a) || exists(p) || p === path.dirname(p)) break; } },
      (a, r) => { if (!deep(a)) made(a[0]); else if (r) made(r); });
    for (const n of ['mkdtemp', 'mkdtempDisposable'])
      each(o, n, (a) => { const p = abs(a[0]); if (p !== null) there(path.dirname(p + 'x')); }, (a, r) => made(r && typeof r === 'object' && !(r instanceof Uint8Array) ? r.path : r));
    // everything else, now or in a later Node: not seen through
    for (const n of Object.keys(o)) {
      const base = n.endsWith('Sync') ? n.slice(0, -4) : n;
      if (known.has(base) || known.has(n) || typeof o[n] !== 'function') continue;
      const f = o[n];
      o[n] = new Proxy(f, {
        apply(t, self, a) { look(() => cannot('fs.' + n)); return Reflect.apply(t, self, a); },
        construct(t, a, nt) { look(() => cannot('fs.' + n)); return Reflect.construct(t, a, nt); },
      });
    }
  }
  // The times of a thing made during this run are the clock by another name.
  const start = time() - 2000;
  function young(s) {
    if (!s || typeof s !== 'object') return;
    for (const n of ['atime', 'mtime', 'ctime', 'birthtime']) {
      for (const k of [n + 'Ms', n + 'Ns']) {
        const d = Object.getOwnPropertyDescriptor(s, k);
        if (!d || !d.configurable || !('value' in d)) continue;
        const ms = k.endsWith('Ns') ? Number(d.value / 1000000n) : Number(d.value);
        if (ms < start) continue;
        let v = d.value;
        Object.defineProperty(s, k, { enumerable: true, configurable: true, get() { cannot('clock'); return v; }, set(x) { v = x; } });
      }
    }
  }
  const exists = (p) => { try { R.lstatSync(p); return true; } catch { return false; } };
  let handles = false;
  function overHandle(h) { // the class of what fs.promises.open gives is not to be had before
    if (handles || !h || typeof h !== 'object' || typeof h.stat !== 'function') return;
    handles = true;
    reader(Object.getPrototypeOf(h), 'stat', 'fstat');
  }
  const closes = (s, p) => { if (s && typeof s.once === 'function') s.once('close', () => look(() => wrote(p))); };
  const onFd = (a) => a[1] && typeof a[1] === 'object' && a[1].fd != null;
  const inStream = (a) => { if (!onFd(a)) file(a[0]); };
  const outStream = (a) => { if (onFd(a)) return; if (a[1] && typeof a[1] === 'object' && a[1].start) file(a[0]); write(a[0]); };
  // `createReadStream` makes a `fs.ReadStream`, so this is the one door
  for (const [names, before] of [[['ReadStream', 'FileReadStream'], inStream], [['WriteStream', 'FileWriteStream'], outStream]]) {
    for (const n of names) {
      const C = fs[n];
      if (typeof C !== 'function') continue;
      const made = (a, s) => { look(() => before(a)); const r = s(); if (before === outStream) closes(r, a[0]); return r; };
      try {
        fs[n] = new Proxy(C, {
          apply: (f, self, a) => made(a, () => Reflect.apply(f, self, a)),
          construct: (f, a, nt) => made(a, () => Reflect.construct(f, a, nt)),
        });
      } catch { /* below */ }
      if (fs[n] === C) cannot('recorder');
    }
  }
  wrap(fs, 'createReadStream', inStream);
  wrap(fs, 'createWriteStream', outStream, (a, r) => closes(r, a[0]));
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
  RealDate.now = function now() { cannot('clock'); return time(); };
  const ND = new Proxy(RealDate, {
    apply(t, self, a) { cannot('clock'); return Reflect.apply(t, self, a); },
    construct(t, a, nt) { if (a.length === 0) cannot('clock'); return Reflect.construct(t, a, nt === ND ? t : nt); },
  });
  RealDate.prototype.constructor = ND;
  globalThis.Date = ND;
  // The test runner times each case with the clock everybody has: the only caller of ours not counted.
  const RUNNER = /^node:internal\/test_runner\/(harness|test|runner|utils)$/;
  function byTest(but = RUNNER) {
    const E = Error;
    const was = [E.stackTraceLimit, E.prepareStackTrace];
    let from = null;
    try {
      E.stackTraceLimit = 4;
      E.prepareStackTrace = (e, frames) => frames;
      const at = {};
      E.captureStackTrace(at, byTest);
      from = at.stack[1] ? at.stack[1].getFileName() : null;
    } catch { from = null; }
    [E.stackTraceLimit, E.prepareStackTrace] = was;
    return !(typeof from === 'string' && but.test(from));
  }
  function reader(o, n, why) {
    const f = o && o[n];
    if (typeof f !== 'function') return;
    const g = function (...a) { if (!quiet && (why !== 'clock' || byTest())) cannot(why); return Reflect.apply(f, this, a); };
    copyProps(f, g);
    try { o[n] = g; } catch { /* below */ }
    if (o[n] !== g) try { Object.defineProperty(o, n, { value: g, configurable: true, writable: true }); } catch { cannot('unwatched:' + n); }
  }
  reader(Math, 'random', 'random');
  for (const n of ['now', 'mark', 'measure', 'toJSON', 'eventLoopUtilization', 'timerify']) reader(performance, n, 'clock');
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
  getter(performance, 'timeOrigin', 'clock');
  if (globalThis.Event) getter(globalThis.Event.prototype, 'timeStamp', 'clock');
  if (globalThis.Temporal && globalThis.Temporal.Now) for (const n of Object.getOwnPropertyNames(globalThis.Temporal.Now)) reader(globalThis.Temporal.Now, n, 'clock');
  const DTF = Intl.DateTimeFormat.prototype;
  const fmt = Object.getOwnPropertyDescriptor(DTF, 'format');
  if (fmt && fmt.get) {
    Object.defineProperty(DTF, 'format', { ...fmt, get() { const f = Reflect.apply(fmt.get, this, []); return (d) => { if (d === undefined) cannot('clock'); return f(d); }; } });
  }
  const parts = DTF.formatToParts;
  DTF.formatToParts = function formatToParts(d) { if (d === undefined) cannot('clock'); return Reflect.apply(parts, this, [d]); };
  const big = process.hrtime.bigint;
  reader(process, 'hrtime', 'clock');
  process.hrtime.bigint = function bigint() { if (byTest()) cannot('clock'); return big(); };
  for (const n of ['uptime', 'cpuUsage', 'resourceUsage', 'memoryUsage', 'constrainedMemory', 'availableMemory', 'threadCpuUsage', 'getActiveResourcesInfo']) reader(process, n, 'machine');
  for (const n of ['loadEnvFile', 'binding', '_linkedBinding', 'dlopen']) reader(process, n, n === 'dlopen' ? 'native-addon' : 'process.' + n);
  if (process.report) for (const n of ['getReport', 'writeReport']) reader(process.report, n, 'machine');
  const os = require('node:os');
  for (const n of ['freemem', 'loadavg', 'uptime', 'networkInterfaces', 'getPriority', 'setPriority', 'cpus', 'hostname', 'userInfo', 'release', 'version', 'totalmem', 'availableParallelism']) reader(os, n, 'machine');
  for (const n of ['randomBytes', 'pseudoRandomBytes', 'randomFill', 'randomFillSync', 'randomInt', 'randomUUID', 'randomUUIDv7',
    'generateKey', 'generateKeySync', 'generateKeyPair', 'generateKeyPairSync', 'generatePrime', 'generatePrimeSync', 'createECDH', 'createDiffieHellman', 'getDiffieHellman'])
    reader(crypto, n, 'random');
  for (const n of ['getRandomValues', 'randomUUID']) reader(Object.getPrototypeOf(crypto.webcrypto), n, 'random');
  reader(Object.getPrototypeOf(crypto.webcrypto.subtle), 'generateKey', 'random');

  // ── what Node has built in that reads or talks by itself ──
  const SAFE = new Set(['assert', 'assert/strict', 'async_hooks', 'buffer', 'child_process', 'console', 'constants', 'crypto', 'diagnostics_channel', 'dns',
    'dns/promises', 'domain', 'events', 'fs', 'fs/promises', 'http', 'http2', 'https', 'module', 'net', 'os', 'path', 'path/posix', 'path/win32',
    'perf_hooks', 'process', 'punycode', 'querystring', 'readline', 'readline/promises', 'stream', 'stream/consumers', 'stream/promises', 'stream/web',
    'string_decoder', 'sys', 'test', 'test/reporters', 'timers', 'timers/promises', 'tls', 'tty', 'url', 'util', 'util/types', 'v8', 'vm',
    'worker_threads', 'zlib', '_http_agent', '_http_client', '_http_common', '_http_incoming', '_http_outgoing', '_http_server', '_stream_duplex',
    '_stream_passthrough', '_stream_readable', '_stream_transform', '_stream_wrap', '_stream_writable', '_tls_common', '_tls_wrap', 'dgram']);
  const builtin = (s) => { const n = String(s).replace(/^node:/, ''); if (!SAFE.has(n)) cannot('builtin:' + n); };
  const getBuiltin = process.getBuiltinModule;
  if (typeof getBuiltin === 'function') process.getBuiltinModule = function getBuiltinModule(s) { if (mod.isBuiltin(String(s))) builtin(s); return getBuiltin(s); };
  const vm = require('node:vm');
  for (const n of ['createContext', 'runInNewContext', 'SourceTextModule']) { // a new global has its own clock and chance
    const f = vm[n];
    if (typeof f === 'function') vm[n] = new Proxy(f, { apply(t, s, a) { cannot('vm-context'); return Reflect.apply(t, s, a); }, construct(t, a, nt) { cannot('vm-context'); return Reflect.construct(t, a, nt); } });
  }
  reader(vm.Script.prototype, 'runInNewContext', 'vm-context');
  wt.Worker = new Proxy(wt.Worker, { construct(t, a, nt) { cannot('worker'); return Reflect.construct(t, a, nt); } });
  const v8 = require('node:v8');
  for (const n of ['getHeapStatistics', 'getHeapSpaceStatistics', 'getHeapSnapshot', 'writeHeapSnapshot', 'setFlagsFromString', 'takeCoverage']) reader(v8, n, 'machine');

  // ── the network: only a server this very process opened is not outside ──
  const net = require('node:net');
  const ports = new Set();
  const pipes = new Set();
  const pipe = (p) => (isWin ? String(p).toLowerCase() : path.resolve(String(p)));
  const listen = net.Server.prototype.listen;
  net.Server.prototype.listen = function (...a) {
    const want = a[0] && typeof a[0] === 'object' ? a[0].port : a[0];
    if (Number(want) > 0) cannot('fixed-port'); // free now is not free next time
    const mine = () => { const at = this.address(); if (typeof at === 'string') pipes.add(pipe(at)); else if (at) ports.add(Number(at.port)); };
    this.once('listening', mine);
    const r = Reflect.apply(listen, this, a);
    mine();
    return r;
  };
  const connect = net.Socket.prototype.connect;
  net.Socket.prototype.connect = function (...a) {
    let o = Array.isArray(a[0]) ? a[0][0] : a[0];
    if (!o || typeof o !== 'object') o = isNaN(Number(o)) ? { path: o } : { port: o, host: typeof a[1] === 'string' ? a[1] : undefined };
    const own = o.path ? pipes.has(pipe(o.path))
      : ports.has(Number(o.port)) && (o.host == null || /^(localhost|127\.0\.0\.1|::1|::ffff:127\.0\.0\.1)$/.test(String(o.host)));
    if (!own) cannot('network');
    return Reflect.apply(connect, this, a);
  };
  const dgram = require('node:dgram');
  for (const n of ['bind', 'send', 'connect']) reader(dgram.Socket.prototype, n, 'network');
  const dns = require('node:dns');
  for (const o of [dns, dns.promises, dns.Resolver.prototype, dns.promises.Resolver.prototype])
    for (const n of Object.getOwnPropertyNames(o)) if (/^(lookup|resolve|reverse)/.test(n)) {
      const f = o[n];
      if (typeof f !== 'function') continue;
      o[n] = function (...a) { if (!/^(localhost|127\.0\.0\.1|::1)$/.test(String(a[0]))) cannot('network'); return Reflect.apply(f, this, a); };
      copyProps(f, o[n]);
    }

  // ── other programs: only this same Node, carrying this same file, can be followed ──
  const cp = require('node:child_process');
  function follows(o) { // options as Node itself has worked them out
    const env = o.envPairs || Object.entries(o.env || process.env).map(([k, v]) => k + '=' + v);
    const has = (k, v) => env.some((x) => String(x) === k + '=' + v);
    return !o.shell && has('AIB_TEST_TRACE', TRACE) && env.some((x) => String(x).startsWith('NODE_OPTIONS=') && String(x).includes(process.env.AIB_TEST_HOOK || __filename));
  }
  function sameNode(f, env) {
    let p = String(f);
    if (!/[\\/]/.test(p)) {
      if (env && isWin) env = undefined; // the search there is the starter's own
      const dirs = String((env && env.PATH) ?? process.env.PATH ?? '').split(path.delimiter).filter(Boolean);
      const hit = dirs.flatMap((d) => (isWin ? [p, p + '.exe'] : [p]).map((n) => path.join(d, n))).find((q) => { try { return R.statSync(q).isFile(); } catch { return false; } });
      if (!hit) return false;
      p = hit;
    }
    try { return R.realpathSync(p) === R.realpathSync(process.execPath); } catch { return false; }
  }
  // Flags that change how Node reads files, or make it read some, are asked for by nobody we know.
  const FLAG = /^(-e|-p|-pe|--eval|--print|--input-type=.*|--no-warnings|--test-reporter=tap|--test-reporter-destination=.*|--enable-source-maps|--experimental-strip-types|--no-experimental-strip-types)$/;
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
  const nameOf = (f) => path.basename(String(f)).slice(0, 60);
  function child(f, args, o, pid) { // one line for each program started; Rust wants a begin and an end from it
    if (sameNode(f, o.env) && follows(o) && plainArgs(args)) emit({ e: 'child', of: pid || 0 });
    else cannot('program:' + nameOf(f));
  }
  const spawn = cp.ChildProcess.prototype.spawn;
  cp.ChildProcess.prototype.spawn = function (o) {
    const r = Reflect.apply(spawn, this, [o]);
    look(() => child(o && o.file, ((o && o.args) || []).slice(1), o || {}, this.pid));
    return r;
  };
  const spawnSync = cp.spawnSync;
  cp.spawnSync = function (...a) {
    const r = Reflect.apply(spawnSync, this, a);
    const o = (Array.isArray(a[1]) ? a[2] : a[1]) || {};
    look(() => child(o.shell ? 'sh' : a[0], Array.isArray(a[1]) ? a[1] : [], o, r && r.pid));
    return r;
  };
  copyProps(spawnSync, cp.spawnSync);
  for (const n of ['execFileSync', 'execSync']) wrap(cp, n, (a) => cannot('program:' + (n === 'execSync' ? 'sh' : nameOf(a[0]))));

  const sync = mod.syncBuiltinESMExports;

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
  function wanted(s, parent, got) {
    const from = !parent ? cwd() : parent.startsWith('file:') ? path.dirname(url.fileURLToPath(parent)) : path.isAbsolute(parent) ? path.dirname(parent) : cwd();
    const key = from + '\0' + s;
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
    else if (s.startsWith('#')) { scopes(from); all = got !== null; } else {
      const seg = s.split('/');
      const name = seg.slice(0, s.startsWith('@') ? 2 : 1).join('/');
      const rest = seg.slice(s.startsWith('@') ? 2 : 1).join('/');
      const places = [];
      for (let d = from; ; d = path.dirname(d)) { if (path.basename(d) !== 'node_modules') places.push(path.join(d, 'node_modules')); if (path.dirname(d) === d) break; }
      for (const p of [...places, ...(mod.globalPaths || [])]) { // every nearer place that could win, up to the one that did
        const b = path.join(p, name);
        stem(path.dirname(b), path.basename(b));
        let real = null;
        try { real = R.realpathSync(b); if (!R.statSync(b).isDirectory()) real = null; } catch { /* not there */ }
        if (real === null) continue;
        main(b);
        if (rest) at(path.join(b, rest));
        if (got !== null && (got + path.sep).startsWith(real + path.sep)) break;
        if (got === null) all = false; // there, and still not found: `exports` says why, or a file it names
      }
      scopes(from); // a package can ask for itself by name
    }
    if (got !== null) asked2.set(key, all);
    return all;
  }
  const realOf = (p) => { try { return R.realpathSync(p); } catch { return p; } };
  if (typeof mod.registerHooks === 'function') {
    mod.registerHooks({
      resolve(s, c, next) {
        if (mod.isBuiltin(s)) { builtin(s); return next(s, c); }
        if (/^(data|blob):/.test(s)) return next(s, c); // carries itself
        if (/^[a-z][a-z0-9+.-]+:/i.test(s) && !/^(file:|[a-z]:)/i.test(s)) cannot('import:' + s.split(':')[0]);
        const from = c && c.parentURL;
        let r;
        try { r = next(s, c); } catch (e) { look(() => { if (!wanted(s, from, null)) cannot('unresolved'); }); throw e; }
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
    const from = parent && (parent.filename || (parent.id !== '<repl>' && parent.id)) || null;
    if (o && o.paths) cannot('resolve-paths');
    let r;
    try { r = Reflect.apply(byName, this, arguments); } catch (e) { look(() => { if (!wanted(String(s), from, null)) cannot('unresolved'); }); throw e; }
    if (!mod.isBuiltin(String(s))) look(() => { if (!wanted(String(s), from, realOf(r))) cannot('unresolved'); });
    return r;
  };
  const find = mod._findPath;
  mod._findPath = function (...a) { if (byTest(/^node:internal\/modules\//)) cannot('module._findPath'); return Reflect.apply(find, this, a); };
  for (const n of ['findPackageJSON']) reader(mod, n, 'module.' + n);
  for (const n of ['register', 'registerHooks', 'enableCompileCache']) reader(mod, n, 'module.' + n);
  look(() => scopes(cwd()));
  sync();

  const kill = process.reallyExit;
  if (typeof kill === 'function') process.reallyExit = function (...a) { bye(); return Reflect.apply(kill, this, a); };
  let gone = false;
  function bye() { if (gone) return; gone = true; if (!broken) emit({ e: 'end' }); }
  emit({ e: 'begin', node: process.version });
const say = process.emit; // after the test's own `exit` listeners, which may still read
  process.emit = function emit(name, ...a) {
    const r = Reflect.apply(say, this, [name, ...a]);
    if (name === 'exit') bye();
    return r;
  };
}
