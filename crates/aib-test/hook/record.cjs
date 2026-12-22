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
//   stat s         asked about: 'file' | 'dir' | 'none'
//   stem h         the names in a folder that begin like the module asked for (foo, foo.js, foo/)
//   made           a folder this run made outside the project (its own scratch)
//   write k        about to be written, moved or removed; k = where the first bytes were kept
//   cannot         something this file cannot see through: the test is run every time
//
// A function of `fs` that is not in the tables below is wrapped as `cannot`, so a new Node with a
// new way to read files makes tests run, not lie.
const TRACE = process.env.AIB_TEST_TRACE;
const wt = require('node:worker_threads');
if (TRACE && wt.isMainThread && !globalThis[Symbol.for('aib.test.record')]) {
  Object.defineProperty(globalThis, Symbol.for('aib.test.record'), { value: true });
  const fs = require('node:fs');
  const path = require('node:path');
  const mod = require('node:module');
  const crypto = require('node:crypto');
  const url = require('node:url');
  const KEEP = process.env.AIB_TEST_KEEP;
  const ROOT = process.env.AIB_TEST_ROOT;
  // the real ones, taken before anything is wrapped
  const R = {};
  for (const n of ['openSync', 'writeSync', 'closeSync', 'fstatSync', 'readFileSync', 'readdirSync', 'statSync', 'lstatSync',
    'copyFileSync', 'realpathSync']) R[n] = fs[n].bind(fs);
  const hash = crypto.createHash;
  const now = Date.now;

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
    if (p instanceof Uint8Array) p = Buffer.from(p).toString();
    return typeof p === 'string' ? path.resolve(p) : null;
  }
  const ours = (p) => p === TRACE || p === __filename || (KEEP && p.startsWith(KEEP + path.sep));
  const sum = (b) => hash('sha256').update(b).digest('hex');
  const seen = new Map();
  function file(p) {
    const a = abs(p);
    if (a === null || ours(a)) return;
    let s;
    try { s = R.statSync(a, { bigint: true }); } catch { return stat(a); }
    if (s.isDirectory()) return stat(a);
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
    try { names = R.readdirSync(a).sort(); } catch { return stat(a); }
    emit({ e: 'dir', p: a, h: sum(names.join('\n')) });
  }
  const asked = new Set();
  function stat(p, once) {
    const a = abs(p);
    if (a === null || ours(a)) return;
    let s = 'none';
    try { const t = R.statSync(a); s = t.isDirectory() ? 'dir' : 'file'; } catch { /* none */ }
    const key = a + '\0' + s;
    if (once && asked.has(key)) return;
    asked.add(key);
    emit({ e: 'stat', p: a, s });
  }
  function stem(d, name) {
    const key = d + '\0' + name + '\0stem';
    if (asked.has(key)) return;
    asked.add(key);
    let names = [];
    try { names = R.readdirSync(d).filter((n) => n === name || n.startsWith(name + '.')).sort(); } catch { /* no folder: no names */ }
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
    try { r = path.join(R.realpathSync(path.dirname(a)), path.basename(a)); } catch { /* one name */ }
    if (r !== a) emit({ e: 'made', p: r });
  }

  // ── fs ──
  function wrap(o, name, before, after) {
    const f = o[name];
    if (typeof f !== 'function') return;
    const g = function (...a) {
      look(() => before(a));
      quiet++;
      let r;
      try { r = Reflect.apply(f, this, a); } finally { quiet--; }
      if (after) r = after(r, a) ?? r;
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
  const wasNone = (p) => { const a = abs(p); try { R.lstatSync(a); return null; } catch { return a; } };
  const deep = (a) => { // the options of a listing or a removal
    for (const x of a) if (x && typeof x === 'object' && x.recursive) return true;
    return false;
  };
  const READ = ['readFile'];
  const LIST = ['readdir', 'opendir'];
  const ASK = ['stat', 'lstat', 'access', 'exists', 'realpath', 'statfs'];
  const WRITE1 = ['writeFile', 'appendFile', 'truncate', 'unlink', 'rmdir', 'rm', 'chmod', 'chown', 'lchown', 'lchmod', 'utimes', 'lutimes'];
  const ON_FD = ['read', 'readv', 'write', 'writev', 'close', 'fstat', 'fsync', 'fdatasync', 'ftruncate', 'fchmod', 'fchown', 'futimes'];
  const PLAIN = ['Stats', 'Dirent', 'Dir', 'constants', 'promises', '_toUnixTimestamp', 'F_OK', 'R_OK', 'W_OK', 'X_OK', 'Utf8Stream'];
  const known = new Set([...ON_FD, ...PLAIN]);
  function each(o, base, before, after) {
    known.add(base);
    for (const n of [base, base + 'Sync']) wrap(o, n, before, after);
  }
  function overFs(o) {
    for (const n of READ) each(o, n, (a) => { if (!isFd(a[0])) file(a[0]); });
    each(o, 'open', (a) => { if (reads(a[1])) file(a[0]); else { if (/r|\+/.test(String(a[1])) || typeof a[1] === 'number') file(a[0]); write(a[0]); } });
    for (const n of LIST) each(o, n, (a) => { if (deep(a)) cannot('lists-deep'); dir(a[0]); });
    for (const n of ASK) each(o, n, (a) => stat(a[0]));
    each(o, 'readlink', () => cannot('reads-links'));
    for (const n of WRITE1) each(o, n, (a) => { if (!isFd(a[0])) { if (n === 'rm' && deep(a)) emit({ e: 'gone', p: abs(a[0]) }); else write(a[0]); } });
    each(o, 'rename', (a) => { write(a[0]); write(a[1]); });
    each(o, 'copyFile', (a) => { file(a[0]); write(a[1]); });
    known.add('mkdtemp');
    known.add('mkdtempDisposable');
    for (const n of ['mkdtemp', 'mkdtempSync', 'mkdtempDisposable', 'mkdtempDisposableSync']) {
      const f = o[n];
      if (typeof f !== 'function') continue;
      const g = function (...a) {
        const got = (r) => { const p = r && typeof r === 'object' && !(r instanceof Uint8Array) ? r.path : r; look(() => made(p)); return r; };
        const cb = a.at(-1);
        if (typeof cb === 'function') a[a.length - 1] = function (e, r) { if (!e) got(r); return Reflect.apply(cb, this, arguments); };
        const r = Reflect.apply(f, this, a);
        if (r && typeof r.then === 'function') return r.then(got);
        return typeof cb === 'function' ? r : got(r);
      };
      copyProps(f, g);
      o[n] = g;
    }
    known.add('mkdir');
    for (const n of ['mkdir', 'mkdirSync']) {
      const f = o[n];
      if (typeof f !== 'function') continue;
      const g = function (...a) {
        look(() => { // with `recursive` the first folder that is not there is the one made
          let p = wasNone(a[0]);
          if (p === null) return;
          for (let up = path.dirname(p); deep(a) && up !== path.dirname(up) && wasNone(up); up = path.dirname(up)) p = up;
          made(p);
        });
        quiet++;
        try { return Reflect.apply(f, this, a); } finally { quiet--; }
      };
      copyProps(f, g);
      o[n] = g;
    }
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
  for (const n of ['createReadStream', 'createWriteStream']) known.add(n);
  wrap(fs, 'createReadStream', (a) => { const o = a[1]; if (!(o && typeof o === 'object' && o.fd != null)) file(a[0]); });
  wrap(fs, 'createWriteStream', (a) => { const o = a[1]; if (!(o && typeof o === 'object' && o.fd != null)) write(a[0]); });
  const nativeRealpath = [fs.realpath && fs.realpath.native, fs.realpathSync && fs.realpathSync.native];
  overFs(fs);
  overFs(fs.promises);
  for (const [i, n] of ['realpath', 'realpathSync'].entries()) {
    if (nativeRealpath[i]) { fs[n].native = nativeRealpath[i]; wrap(fs[n], 'native', (a) => stat(a[0])); }
  }

  // ── the clock, chance and this machine ──
  // Node's own code keeps its first copies of these, so only the test and its packages get here.
  const RealDate = Date;
  const ND = new Proxy(RealDate, {
    apply(t, self, a) { cannot('clock'); return Reflect.apply(t, self, a); },
    construct(t, a, nt) { if (a.length === 0) cannot('clock'); return Reflect.construct(t, a, nt === ND ? t : nt); },
    get(t, k, r) { return k === 'now' && t.now === now ? tellNow : Reflect.get(t, k, r === ND ? t : r); },
  });
  function tellNow() { cannot('clock'); return now(); }
  RealDate.prototype.constructor = ND;
  globalThis.Date = ND;
  // Asked for by the test or a package, not by Node's own code (the test runner times each test).
  function byTest() {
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
    return !(typeof from === 'string' && from.startsWith('node:'));
  }
  function reader(o, n, why) {
    const f = o && o[n];
    if (typeof f !== 'function') return;
    const g = function (...a) { if (!quiet && byTest()) cannot(why); return Reflect.apply(f, this, a); };
    copyProps(f, g);
    try { o[n] = g; } catch { /* below */ }
    if (o[n] !== g) try { Object.defineProperty(o, n, { value: g, configurable: true, writable: true }); } catch { cannot('unwatched:' + n); }
  }
  reader(Math, 'random', 'random');
  reader(performance, 'now', 'clock');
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
  for (const n of ['uptime', 'cpuUsage', 'resourceUsage', 'memoryUsage', 'constrainedMemory', 'availableMemory']) reader(process, n, 'machine');
  for (const n of ['loadEnvFile', 'binding', '_linkedBinding', 'dlopen']) reader(process, n, n === 'dlopen' ? 'native-addon' : 'process.' + n);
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
  const isWin = process.platform === 'win32';
  const pipe = (p) => (isWin ? String(p).toLowerCase() : path.resolve(String(p)));
  const listen = net.Server.prototype.listen;
  net.Server.prototype.listen = function (...a) {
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
      const dirs = String((env && (env.PATH ?? env.Path)) ?? process.env.PATH ?? '').split(path.delimiter).filter(Boolean);
      const hit = dirs.flatMap((d) => (isWin ? [p, p + '.exe'] : [p]).map((n) => path.join(d, n))).find((q) => { try { return R.statSync(q).isFile(); } catch { return false; } });
      if (!hit) return false;
      p = hit;
    }
    try { return R.realpathSync(p) === R.realpathSync(process.execPath); } catch { return false; }
  }
  const nameOf = (f) => path.basename(String(f)).slice(0, 60);
  function child(f, o, pid) { // one line for each program started; Rust wants a begin and an end from it
    if (sameNode(f, o.env) && follows(o)) emit({ e: 'child', of: pid || 0 });
    else cannot('program:' + nameOf(f));
  }
  const spawn = cp.ChildProcess.prototype.spawn;
  cp.ChildProcess.prototype.spawn = function (o) {
    const r = Reflect.apply(spawn, this, [o]);
    look(() => child(o && o.file, o || {}, this.pid));
    return r;
  };
  const spawnSync = cp.spawnSync;
  cp.spawnSync = function (...a) {
    const r = Reflect.apply(spawnSync, this, a);
    const o = (Array.isArray(a[1]) ? a[2] : a[1]) || {};
    look(() => child(o.shell ? 'sh' : a[0], o, r && r.pid));
    return r;
  };
  copyProps(spawnSync, cp.spawnSync);
  for (const n of ['execFileSync', 'execSync']) wrap(cp, n, (a) => cannot('program:' + (n === 'execSync' ? 'sh' : nameOf(a[0]))));

  // ── modules: read by Node itself, so asked through its own hooks ──
  const scoped = new Set();
  function scopes(from) { // the package.json that says how a file is read, and each nearer one that is not there
    for (let d = from; !scoped.has(d); d = path.dirname(d)) {
      scoped.add(d);
      const p = path.join(d, 'package.json');
      let there = false;
      try { there = R.statSync(p).isFile(); } catch { /* not there */ }
      if (there) { file(p); return; }
      stat(p, true);
      if (path.dirname(d) === d) return;
    }
  }
  const asked2 = new Set();
  function wanted(s, parent) {
    const from = parent && parent.startsWith('file:') ? path.dirname(url.fileURLToPath(parent)) : process.cwd();
    const key = from + '\0' + s;
    if (asked2.has(key)) return;
    asked2.add(key);
    const at = (b) => { stem(path.dirname(b), path.basename(b)); stem(b, 'index'); main(b); };
    const main = (b) => {
      let m;
      const p = path.join(b, 'package.json');
      stat(p, true);
      try { m = JSON.parse(R.readFileSync(p, 'utf8')).main; file(p); } catch { return; }
      if (typeof m === 'string') { const f = path.resolve(b, m); stem(path.dirname(f), path.basename(f)); stem(f, 'index'); }
    };
    if (/^\.{0,2}[\\/]|^\.{1,2}$|^[A-Za-z]:[\\/]/.test(s)) at(path.resolve(from, s));
    else if (s.startsWith('file:')) at(url.fileURLToPath(s.replace(/[?#].*$/, '')));
    else if (!s.startsWith('#')) {
      const seg = s.split('/');
      const name = seg.slice(0, s.startsWith('@') ? 2 : 1).join('/');
      const rest = seg.slice(s.startsWith('@') ? 2 : 1).join('/');
      const places = [];
      for (let d = from; ; d = path.dirname(d)) { if (path.basename(d) !== 'node_modules') places.push(path.join(d, 'node_modules')); if (path.dirname(d) === d) break; }
      for (const p of [...places, ...(mod.globalPaths || [])]) { // every nearer place that could win, up to the one that does
        const b = path.join(p, name);
        stem(path.dirname(b), path.basename(b));
        let there = false;
        try { there = R.statSync(b).isDirectory(); } catch { /* not there */ }
        if (there) { main(b); if (rest) at(path.join(b, rest)); break; }
      }
    }
  }
  if (typeof mod.registerHooks === 'function') {
    mod.registerHooks({
      resolve(s, c, next) {
        if (mod.isBuiltin(s)) builtin(s);
        else if (/^(data|blob):/.test(s)) { /* carries itself */ } else if (/^[a-z][a-z0-9+.-]+:/i.test(s) && !/^(file:|[a-z]:)/i.test(s)) cannot('import:' + s.split(':')[0]);
        else look(() => wanted(s, c && c.parentURL));
        return next(s, c);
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
  for (const n of ['register', 'registerHooks', 'enableCompileCache']) reader(mod, n, 'module.' + n);
  look(() => scopes(process.cwd()));
  mod.syncBuiltinESMExports();

  const kill = process.reallyExit;
  if (typeof kill === 'function') process.reallyExit = function (...a) { bye(); return Reflect.apply(kill, this, a); };
  let gone = false;
  function bye() { if (gone) return; gone = true; if (!broken) emit({ e: 'end' }); }
  emit({ e: 'begin', up: process.ppid, node: process.version });
const say = process.emit; // after the test's own `exit` listeners, which may still read
  process.emit = function emit(name, ...a) {
    const r = Reflect.apply(say, this, [name, ...a]);
    if (name === 'exit') bye();
    return r;
  };
}
