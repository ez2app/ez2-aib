//! `aib-xtask knife-fleet`: the seats' knife receipt run, spread over the leased test machines
//! (001c4 DESIGN-r45-knife-fleet-receipt r3; afb95 REVIEW-r45-knife-fleet 5619a61f / 3bc5a1c6).
//! First commit: `plan` / `run` / `merge`, the cache off.
//!
//! - **plan** (at a checkout of the commit): the commit's crate knives, each given to one host
//!   that may run it by its script's `os=` header; knives last seen red first, then the heaviest,
//!   each to the host with the fewest seconds so far. A knife no host of the plan runs is refused,
//!   or, with `--os`, counted as LEFT-OUT; never dropped without a word.
//! - **run** (on one host, in its lease): that host's knives through aib-knife's own runner in a
//!   clean root of the commit (`Source::Commit`), with agy's resume ledger (crates/aib-knife
//!   `resume.rs`: one JSONL row per knife, the baseline once per command, fail-first). The tree
//!   cache stays off here (`AIB_KNIFE_TREE_CACHE` is not read: the config is given). A planned
//!   knife the runner wrote no row for gets a NOT-RUN row, so none goes missing silently.
//! - **merge**: the ledgers against the plan (each knife exactly once, from its own host, the
//!   same commit), against their SHA256SUMS when given; the receipt's three first lines.
//!
//! What a verdict is stays aib-knife's (`outcome::decide`): BIT only when the `--expect-fail`
//! test itself failed (afb95 L2).

use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// A machine of the run and the system it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Host {
    pub name: String,
    /// `macos`, `linux` or `windows`.
    pub os: String,
}

/// One knife to place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    /// The script header's `os=`: `macos`, `unix`, `windows` or `any`.
    pub os: String,
    pub secs: u64,
    /// Red, timed out or not run the last time: placed first (three-plugins #12).
    pub red_last: bool,
}

/// Which systems may run a knife of header `os`.
pub fn runs_on(header_os: &str, host_os: &str) -> bool {
    match header_os {
        "macos" => host_os == "macos",
        "unix" => host_os == "macos" || host_os == "linux",
        "windows" => host_os == "windows",
        "any" => true,
        _ => false,
    }
}

/// Every knife to exactly one host that may run it: red-last first, then heaviest, then name
/// byte order; each onto the allowed host with the fewest seconds so far (ties: the host listed
/// first). A knife no host may run is `Err` (never dropped).
pub fn assign(items: &[Item], hosts: &[Host]) -> Result<BTreeMap<String, Vec<String>>, String> {
    if hosts.is_empty() {
        return Err("no host".into());
    }
    let mut seen = BTreeSet::new();
    for h in hosts {
        if !seen.insert(h.name.clone()) {
            return Err(format!("host {} listed twice", h.name));
        }
    }
    let mut order: Vec<&Item> = items.iter().collect();
    order.sort_by(|a, b| {
        b.red_last
            .cmp(&a.red_last)
            .then(b.secs.cmp(&a.secs))
            .then(a.name.cmp(&b.name))
    });
    let mut load: Vec<u64> = vec![0; hosts.len()];
    let mut out: BTreeMap<String, Vec<String>> =
        hosts.iter().map(|h| (h.name.clone(), Vec::new())).collect();
    let mut names = BTreeSet::new();
    for it in order {
        if !names.insert(it.name.clone()) {
            return Err(format!("knife {} listed twice", it.name));
        }
        let best = (0..hosts.len())
            .filter(|&i| runs_on(&it.os, &hosts[i].os))
            .min_by_key(|&i| (load[i], i))
            .ok_or_else(|| {
                format!(
                    "knife {} (os={}) has no host that may run it",
                    it.name, it.os
                )
            })?;
        load[best] += it.secs.max(1);
        out.get_mut(&hosts[best].name)
            .expect("every host is in the map")
            .push(it.name.clone());
    }
    Ok(out)
}

/// The plan and the ledgers agree: every planned knife has exactly one row, from the host it was
/// given to; no row names a knife the plan does not have. `rows` are (host, knife). Every problem
/// is listed.
pub fn merge_check(plan: &BTreeMap<String, Vec<String>>, rows: &[(String, String)]) -> Vec<String> {
    let mut want: BTreeMap<&str, &str> = BTreeMap::new();
    for (h, ks) in plan {
        for k in ks {
            want.insert(k.as_str(), h.as_str());
        }
    }
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    let mut bad = Vec::new();
    for (h, k) in rows {
        match want.get(k.as_str()) {
            None => bad.push(format!("NOT-PLANNED {k} (from {h})")),
            Some(w) if *w != h => bad.push(format!("WRONG-HOST {k} planned {w}, ran {h}")),
            Some(_) => {}
        }
        *seen.entry(k.as_str()).or_insert(0) += 1;
    }
    for (k, h) in &want {
        match seen.get(k).copied().unwrap_or(0) {
            0 => bad.push(format!("MISSING {k} (planned {h})")),
            1 => {}
            n => bad.push(format!("TWICE {k} ({n} rows)")),
        }
    }
    bad
}

/// The NOT-RUN rows for planned knives the runner wrote nothing for (a baseline that was red, an
/// anchor not found once, an unsafe path, a program not there: the run log says which).
pub fn fill_missing(mine: &[String], written: &BTreeSet<String>) -> Vec<String> {
    mine.iter()
        .filter(|k| !written.contains(k.as_str()))
        .cloned()
        .collect()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub(crate) fn sha_hex(b: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(b);
    hex(&h.finalize())
}

/// `aib-xtask knife-fleet …` usage.
pub const USAGE: &str = "aib-xtask knife-fleet plan  --commit SHA --hosts NAME:OS[,NAME:OS…] [--secs LEDGER]... [--source PREFIX]... [--subset SCRIPT]... [--os OS,…] --out PLAN.json\n\
aib-xtask knife-fleet run   --plan PLAN.json --host NAME [--only-script SCRIPT] [--reuse-page PREV.jsonl | --continue SHA256] [--root-gb 17] [--floor-gb 15] --repo DIR --ledger OUT.jsonl [--run-id ID]\n\
aib-xtask knife-fleet merge --plan PLAN.json --out RECEIPT.md [--sums SHA256SUMS] LEDGER...\n\
aib-xtask knife-fleet audit --ledger LEDGER --spot SPOT.jsonl   (ledger v2 reuse lines; the spot check's agreement)\n\
aib-xtask knife-fleet queue init|drive|merge … (⑦: one script at a time, from a shared list; see knife_fleet_queue)";

const DEFAULT_SECS: u64 = 90;

/// `aib-xtask knife-fleet`: rc 0 done (run / merge: every knife BIT), 1 a knife not bitten or a
/// check failed, 2 a usage, read or git problem (nothing judged).
pub fn run(args: &[String]) -> u8 {
    let r = match args.first().map(String::as_str) {
        Some("plan") => cmd_plan(&args[1..]),
        Some("run") => cmd_run(&args[1..]),
        Some("merge") => cmd_merge(&args[1..]),
        Some("audit") => cmd_audit(&args[1..]),
        Some("queue") => crate::knife_fleet_queue::cmd(&args[1..]),
        _ => Err(format!("usage:\n{USAGE}")),
    };
    match r {
        Ok(rc) => rc,
        Err(e) => {
            eprintln!("knife-fleet: {e}");
            2
        }
    }
}

/// `--name` ⇒ its values, in order.
pub(crate) type Opts = BTreeMap<String, Vec<String>>;

/// `--name value` pairs; a name may repeat; anything else is a positional.
pub(crate) fn opts(args: &[String]) -> Result<(Opts, Vec<String>), String> {
    let mut o: Opts = BTreeMap::new();
    let mut pos = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if let Some(n) = a.strip_prefix("--") {
            let v = it.next().ok_or(format!("--{n} needs a value"))?;
            o.entry(n.to_owned()).or_default().push(v.clone());
        } else {
            pos.push(a.clone());
        }
    }
    Ok((o, pos))
}

pub(crate) fn one<'a>(o: &'a Opts, n: &str) -> Result<&'a str, String> {
    match o.get(n).map(Vec::as_slice) {
        Some([v]) => Ok(v),
        Some(_) => Err(format!("--{n} given twice")),
        None => Err(format!("--{n} is required")),
    }
}

/// `git <args>` in `dir`, stdout as text; a failure is `Err`.
pub(crate) fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let o = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "protocol.allow=never",
            "--no-pager",
        ])
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("git {args:?}: {e}"))?;
    if !o.status.success() {
        return Err(format!(
            "git {args:?}: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        ));
    }
    String::from_utf8(o.stdout).map_err(|_| format!("git {args:?}: not UTF-8"))
}

/// The script a knife is written in (`at` without its `:line`).
fn script_of(at: &str) -> String {
    at.rsplit_once(':')
        .filter(|(_, l)| l.chars().all(|c| c.is_ascii_digit()))
        .map_or(at, |(p, _)| p)
        .to_owned()
}

/// The `os=` a script runs on, as run-knives.sh reads its header: `job=rust-windows` is windows.
fn script_os(text: &str) -> Result<String, String> {
    let job = crate::knife_anchors::knives_job(text)?;
    if job == "rust-windows" {
        return Ok("windows".into());
    }
    Ok(crate::knife_anchors::knives_os(text))
}

/// Every JSON line of the files given.
pub(crate) fn read_jsonl(paths: &[String]) -> Result<Vec<serde_json::Value>, String> {
    let mut rows = Vec::new();
    for p in paths {
        let t = std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"))?;
        for (i, l) in t.lines().enumerate() {
            if l.trim().is_empty() {
                continue;
            }
            let v: serde_json::Value =
                serde_json::from_str(l).map_err(|e| format!("{p}:{}: {e}", i + 1))?;
            rows.push(v);
        }
    }
    Ok(rows)
}

fn cmd_plan(args: &[String]) -> Result<u8, String> {
    let (o, _) = opts(args)?;
    let commit = one(&o, "commit")?;
    let out = one(&o, "out")?;
    let root = Path::new(".");
    let head = git(root, &["rev-parse", "HEAD"])?;
    let full = git(root, &["rev-parse", &format!("{commit}^{{commit}}")])?;
    if head.trim() != full.trim() {
        return Err(format!(
            "the tree here is {}, not {commit}: plan from a checkout of the commit",
            head.trim()
        ));
    }
    let hosts: Vec<Host> = one(&o, "hosts")?
        .split(',')
        .map(|h| {
            h.split_once(':')
                .filter(|(n, os)| !n.is_empty() && matches!(*os, "macos" | "linux" | "windows"))
                .map(|(n, os)| Host {
                    name: n.into(),
                    os: os.into(),
                })
                .ok_or(format!("--hosts {h}: NAME:macos|linux|windows"))
        })
        .collect::<Result<_, _>>()?;
    let (_, knives, unresolved) = crate::knife_anchors::collect(root);
    let (entries, bad) = crate::knife_spec::entries(&knives);
    if !unresolved.is_empty() || !bad.is_empty() {
        for u in unresolved.iter().chain(&bad) {
            eprintln!("UNRESOLVED {u}");
        }
        return Err("the knife list is the whole list or nothing".into());
    }
    let sources = o.get("source").cloned().unwrap_or_default();
    // --subset: only the knives a script lists (a cut of a repo script, e.g. r44's 292 of
    // r40-shell); each must be one of the repo's own, found by its name, never added
    let mut subset: Option<BTreeSet<String>> = None;
    for f in o.get("subset").map(Vec::as_slice).unwrap_or(&[]) {
        let t = std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?;
        let scan = crate::knife_anchors::scan_text(f, &crate::knife_anchors::lf(&t));
        let (es, bad) = crate::knife_spec::entries(&scan.knives);
        if !bad.is_empty() || !scan.unresolved.is_empty() {
            return Err(format!(
                "{f}: knives not read: {bad:?} {:?}",
                scan.unresolved
            ));
        }
        let known: BTreeSet<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        if let Some(e) = es.iter().find(|e| !known.contains(e.name.as_str())) {
            return Err(format!(
                "{f}: knife {} ({}) is not a knife of the repo at this commit",
                e.name, e.knife.at
            ));
        }
        subset
            .get_or_insert_with(BTreeSet::new)
            .extend(es.into_iter().map(|e| e.name));
    }
    // --os: the systems this plan covers; a knife none of them runs is LEFT-OUT (counted)
    let only_os: Option<Vec<String>> = o
        .get("os")
        .and_then(|v| v.first())
        .map(|v| v.split(',').map(str::to_owned).collect());
    let mut left_out: BTreeMap<String, usize> = BTreeMap::new();
    let mut secs: BTreeMap<String, Vec<u64>> = BTreeMap::new();
    let mut red: BTreeMap<String, bool> = BTreeMap::new();
    for r in read_jsonl(o.get("secs").map(Vec::as_slice).unwrap_or(&[]))? {
        let (Some(k), Some(t)) = (r["knife"].as_str(), r["status"].as_str()) else {
            continue;
        };
        if t == "BIT" {
            if let Some(s) = r["total_secs"].as_f64() {
                secs.entry(k.into()).or_default().push(s.ceil() as u64);
            }
        }
        red.insert(k.into(), t != "BIT");
    }
    let mut items = Vec::new();
    let mut fields = BTreeMap::new();
    let mut os_cache: BTreeMap<String, String> = BTreeMap::new();
    let mut not_covered = 0usize;
    for e in &entries {
        let script = script_of(&e.knife.at);
        if script.starts_with(".github/") {
            not_covered += 1;
            continue;
        }
        if !sources.is_empty() && !sources.iter().any(|s| script.starts_with(s.as_str())) {
            continue;
        }
        if subset.as_ref().is_some_and(|n| !n.contains(&e.name)) {
            continue;
        }
        let os = match os_cache.get(&script) {
            Some(os) => os.clone(),
            None => {
                let t = std::fs::read_to_string(&script).map_err(|e| format!("{script}: {e}"))?;
                let os = script_os(&t).map_err(|e| format!("{script}: {e}"))?;
                os_cache.insert(script.clone(), os.clone());
                os
            }
        };
        if let Some(only) = &only_os {
            if !only.iter().any(|h| runs_on(&os, h)) {
                *left_out.entry(os.clone()).or_default() += 1;
                continue;
            }
        }
        let s = secs
            .get(&e.name)
            .map(|v| crate::knife_shards::median(v))
            .unwrap_or(DEFAULT_SECS);
        items.push(Item {
            name: e.name.clone(),
            os: os.clone(),
            secs: s,
            red_last: red.get(&e.name).copied().unwrap_or(false),
        });
        fields.insert(
            e.name.clone(),
            serde_json::json!({"script": script, "at": e.knife.at, "os": os, "secs": s,
                "file": e.call.file, "old": e.call.old, "new": e.call.new,
                "expect_fail": e.call.expect_fail, "cmd": e.call.cmd}),
        );
    }
    if items.is_empty() {
        return Err("no knife selected".into());
    }
    let placed = assign(&items, &hosts)?;
    let mut knives_v = serde_json::Map::new();
    for (h, ks) in &placed {
        for k in ks {
            let mut f = fields.remove(k).expect("every placed knife has its fields");
            f["host"] = serde_json::Value::from(h.clone());
            knives_v.insert(k.clone(), f);
        }
    }
    let plan = serde_json::json!({"v": 1, "commit": full.trim(),
        "hosts": hosts.iter().map(|h| serde_json::json!({"name": h.name, "os": h.os})).collect::<Vec<_>>(),
        "not_covered_workflow_knives": not_covered, "left_out_by_os": left_out,
        "subset": o.get("subset").cloned().unwrap_or_default(), "knives": knives_v});
    let text = serde_json::to_string_pretty(&plan).map_err(|e| e.to_string())? + "\n";
    std::fs::write(out, &text).map_err(|e| format!("{out}: {e}"))?;
    println!(
        "PLAN {out} sha16={} knives={}",
        &sha_hex(text.as_bytes())[..16],
        items.len()
    );
    for (host, ks) in &placed {
        let s: u64 = items
            .iter()
            .filter(|i| ks.contains(&i.name))
            .map(|i| i.secs)
            .sum();
        println!("  {host}: {} knives, est {} min", ks.len(), s.div_ceil(60));
    }
    if not_covered > 0 {
        println!("  NOT-COVERED {not_covered} workflow knives (they run in CI only)");
    }
    for (os, n) in &left_out {
        println!("  LEFT-OUT os={os}: {n} knives (no host of --os runs them)");
    }
    Ok(0)
}

/// The plan as read back: commit, and the whole document.
pub(crate) fn read_plan(path: &str) -> Result<(String, serde_json::Value), String> {
    let t = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let v: serde_json::Value = serde_json::from_str(&t).map_err(|e| format!("{path}: {e}"))?;
    let commit = v["commit"]
        .as_str()
        .filter(|c| c.len() == 40 && c.chars().all(|x| x.is_ascii_hexdigit()))
        .ok_or(format!("{path}: no full commit"))?
        .to_owned();
    if !v["knives"].is_object() {
        return Err(format!("{path}: no knives"));
    }
    Ok((commit, v))
}

fn cmd_run(args: &[String]) -> Result<u8, String> {
    let (o, _) = opts(args)?;
    let plan_path = one(&o, "plan")?;
    let (commit, plan) = read_plan(plan_path)?;
    let host = one(&o, "host")?;
    let repo = PathBuf::from(one(&o, "repo")?);
    let ledger = PathBuf::from(one(&o, "ledger")?);
    let run_id = o
        .get("run-id")
        .and_then(|v| v.first())
        .cloned()
        .unwrap_or_else(|| format!("{host}-{}", std::process::id()));
    git(&repo, &["cat-file", "-e", &format!("{commit}^{{commit}}")])?;
    // --continue SHA256 (9ad07 12-18): a run that stopped part way (disk, a kill) goes on in its
    // own ledger. The ledger must be the bytes the stop recorded (its sha256), unfinished (no
    // meta), and only this host's knives of this plan; its BIT rows are reused by the engine on
    // the same knife uid and tree hash, everything else runs.
    let cont = o.get("continue").and_then(|v| v.first()).cloned();
    if cont.is_some() && o.contains_key("reuse-page") {
        return Err("--continue and --reuse-page: one or the other".into());
    }
    match (&cont, ledger.exists()) {
        (None, true) => {
            return Err(format!(
                "{}: already there (a ledger is one run's; a stopped run goes on with --continue <its sha256>)",
                ledger.display()
            ));
        }
        (Some(_), false) => {
            return Err(format!("{}: no ledger to continue", ledger.display()));
        }
        _ => {}
    }
    // --only-script (⑦ queue): every knife of that one script, whoever the plan gave it to
    let only = o.get("only-script").and_then(|v| v.first()).cloned();
    let mine: Vec<(String, serde_json::Value)> = plan["knives"]
        .as_object()
        .expect("checked")
        .iter()
        .filter(|(_, v)| match &only {
            Some(s) => v["script"].as_str() == Some(s.as_str()),
            None => v["host"].as_str() == Some(host),
        })
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if mine.is_empty() {
        return Err(match &only {
            Some(s) => format!("no knife of the plan is in {s}"),
            None => format!("no knife of the plan is for host {host}"),
        });
    }
    // the script as the commit has it: the queue takes a ledger only for the script it planned
    let script_sha = match &only {
        Some(s) => Some(sha_hex(
            git(&repo, &["show", &format!("{commit}:{s}")])?.as_bytes(),
        )),
        None => None,
    };
    let knives: Vec<aib_knife::spec::Knife> = mine
        .iter()
        .map(|(k, v)| aib_knife::spec::Knife {
            name: k.clone(),
            file: v["file"].as_str().unwrap_or("").into(),
            old: v["old"].as_str().unwrap_or("").into(),
            new: v["new"].as_str().unwrap_or("").into(),
            expect_fail: v["expect_fail"].as_str().unwrap_or("").into(),
            cmd: v["cmd"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default(),
            timeout_s: aib_knife::spec::DEFAULT_TIMEOUT_S,
        })
        .collect();
    let started = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    println!(
        "KNIFE-FLEET run host={host} commit={commit} knives={} cache={} run_id={run_id}",
        knives.len(),
        if cont.is_some() {
            "continue"
        } else if o.contains_key("reuse-page") {
            "page"
        } else {
            "off"
        }
    );
    // 9ad07 12-18: the root grows on the temp folder's disk; start only when free - root > line
    let gb = |k: &str, d: u64| -> Result<u64, String> {
        o.get(k).and_then(|v| v.first()).map_or(Ok(d), |v| {
            v.parse().map_err(|_| format!("--{k} {v}: not a number"))
        })
    };
    println!(
        "{}",
        aib_knife::disk::gate(
            &std::env::temp_dir(),
            gb("root-gb", 17)?,
            gb("floor-gb", 15)?
        )?
    );
    let mut seeded: BTreeSet<String> = BTreeSet::new();
    let mut continued_rows = 0usize;
    let mut stop_sha = String::new();
    if let Some(want) = &cont {
        let ledger_s = ledger.display().to_string();
        let bytes = std::fs::read(&ledger).map_err(|e| format!("{ledger_s}: {e}"))?;
        let meta = format!("{ledger_s}.meta.json");
        let got = continue_check(&bytes, want, Path::new(&meta).exists())
            .map_err(|e| format!("{ledger_s}: {e}"))?;
        let names: BTreeSet<String> = mine.iter().map(|(k, _)| k.clone()).collect();
        let prev = read_jsonl(std::slice::from_ref(&ledger_s))?;
        continued_rows = prev.len();
        stop_sha.clone_from(&got);
        seeded = continue_rows(&prev, host, &names)?
            .iter()
            .filter_map(|r| r["knife"].as_str().map(str::to_owned))
            .collect();
        println!(
            "CONTINUE {ledger_s} sha16={} rows={} bit_kept={} to_run={}",
            &got[..16],
            prev.len(),
            seeded.len(),
            names.len() - seeded.len()
        );
    }
    // step 4 (9ad07): --reuse-page PREV: the page knives (crate apps) BIT in PREV, a ledger of
    // this commit, are seeded in; the engine reuses one only when its tree hash is the same.
    // Crate knives are never seeded: they run again.
    if let Some(prev) = o.get("reuse-page").and_then(|v| v.first()) {
        let pm: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(format!("{prev}.meta.json"))
                .map_err(|e| format!("{prev}.meta.json: {e}"))?,
        )
        .map_err(|e| format!("{prev}.meta.json: {e}"))?;
        if pm["commit"].as_str() != Some(commit.as_str()) {
            return Err(format!(
                "{prev}: a ledger of {}, not {commit}",
                pm["commit"]
            ));
        }
        let names: BTreeSet<String> = mine.iter().map(|(k, _)| k.clone()).collect();
        let rows = seed_rows(&read_jsonl(std::slice::from_ref(prev))?, &names);
        let text: String = rows.iter().map(|r| format!("{r}\n")).collect();
        std::fs::write(&ledger, text).map_err(|e| format!("{}: {e}", ledger.display()))?;
        seeded = rows
            .iter()
            .filter_map(|r| r["knife"].as_str().map(str::to_owned))
            .collect();
        println!("REUSE-PAGE seeded {} page knives from {prev}", seeded.len());
    }
    // agy's resume ledger: one row per knife; the baseline once per command; fail-first.
    // The tree cache is on only for the seeded page knives (nothing else is in the ledger).
    let cfg = aib_knife::resume::ResumeConfig {
        tree_cache_on: !seeded.is_empty(),
        baseline_once_on: true,
        fail_first_on: true,
        ledger_path: Some(ledger.clone()),
        progress_path: ledger.parent().map(|d| d.join("latest-progress.json")),
        run_id: Some(run_id.clone()),
        shard_total: None,
        ttl_secs: 14 * 24 * 3600,
    };
    let sum = aib_knife::runner::run_knives_with_config(
        &repo,
        &aib_knife::runner::Source::Commit(commit.clone()),
        knives,
        true,
        1,
        0,
        &format!("fleet:{host}"),
        cfg,
    )?;
    let ledger_s = ledger.display().to_string();
    let mut reused = 0usize;
    if !seeded.is_empty() || cont.is_some() {
        let rows = fold_ledger(&read_jsonl(std::slice::from_ref(&ledger_s))?, &seeded);
        reused = rows.iter().filter(|r| r["reused"] == true).count();
        let text: String = rows.iter().map(|r| format!("{r}\n")).collect();
        std::fs::write(&ledger, text).map_err(|e| format!("{ledger_s}: {e}"))?;
    }
    let written: BTreeSet<String> = if ledger.exists() {
        read_jsonl(std::slice::from_ref(&ledger_s))?
            .iter()
            .filter_map(|r| r["knife"].as_str().map(str::to_owned))
            .collect()
    } else {
        BTreeSet::new()
    };
    let names: Vec<String> = mine.iter().map(|(k, _)| k.clone()).collect();
    let missing = fill_missing(&names, &written);
    if !missing.is_empty() {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&ledger)
            .map_err(|e| format!("{ledger_s}: {e}"))?;
        for k in &missing {
            let row = serde_json::json!({"knife": k, "status": "NOT-RUN",
                "why": "no ledger row from the runner: baseline red, anchor not once, unsafe path or a program not there (the run log says which)",
                "total_secs": 0, "baseline_secs": 0, "mutate_secs": 0});
            writeln!(f, "{row}").map_err(|e| format!("{ledger_s}: {e}"))?;
        }
    }
    let ended = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let cont_reused = if cont.is_some() { reused } else { 0 };
    if cont.is_some() {
        // afb95 12-18: the engine's reused_bit counts these; they are this run's own BITs from
        // before its stop, not a cache, and are said apart
        println!(
            "{}",
            continued_line(host, continued_rows, cont_reused, &stop_sha, started)
        );
    }
    let meta = serde_json::json!({"host": host, "os": std::env::consts::OS, "commit": commit,
        "plan_sha256": sha_hex(&std::fs::read(plan_path).map_err(|e| format!("{plan_path}: {e}"))?),
        "run_id": run_id, "started": started, "ended": ended,
        "cache": if cont.is_some() { "continue" } else if seeded.is_empty() { "off" } else { "page" },
        "reused": reused, "tree": "commit",
        "continued_from_sha256": cont, "continued_rows": continued_rows,
        "continued_reused": cont_reused, "continued_at": cont.as_ref().map(|_| started),
        "script": only, "script_sha256": script_sha,
        "knives": names.len(), "runner_bit": sum.bit, "runner_survived": sum.survived,
        "runner_not_fallen": sum.not_fallen, "runner_not_run": sum.not_run});
    let meta_path = format!("{ledger_s}.meta.json");
    std::fs::write(&meta_path, meta.to_string() + "\n").map_err(|e| format!("{meta_path}: {e}"))?;
    println!(
        "LEDGER {ledger_s} knives={} bit={} no_row={} meta={meta_path}",
        names.len(),
        sum.bit,
        missing.len()
    );
    Ok(u8::from(sum.bit != names.len()))
}

fn cmd_merge(args: &[String]) -> Result<u8, String> {
    let (o, ledgers) = opts(args)?;
    let plan_path = one(&o, "plan")?;
    let (commit, plan) = read_plan(plan_path)?;
    let out = one(&o, "out")?;
    if ledgers.is_empty() {
        return Err("no ledger given".into());
    }
    let plan_sha = sha_hex(&std::fs::read(plan_path).map_err(|e| format!("{plan_path}: {e}"))?);
    let mut problems = Vec::new();
    // the ledgers and their meta are the ones the sums name (afb95: PLAN / ledgers / SHA256SUMS)
    if let Some(sums) = o.get("sums").and_then(|v| v.first()) {
        let t = std::fs::read_to_string(sums).map_err(|e| format!("{sums}: {e}"))?;
        let listed: BTreeMap<String, String> = t
            .lines()
            .filter_map(|l| l.split_once("  "))
            .map(|(h, f)| {
                (
                    f.trim().rsplit('/').next().unwrap_or("").to_owned(),
                    h.to_owned(),
                )
            })
            .collect();
        for f in ledgers
            .iter()
            .flat_map(|l| [l.clone(), format!("{l}.meta.json")])
        {
            let base = f.rsplit('/').next().unwrap_or(&f).to_owned();
            let got = sha_hex(&std::fs::read(&f).map_err(|e| format!("{f}: {e}"))?);
            match listed.get(&base) {
                Some(w) if *w == got => {}
                Some(_) => problems.push(format!("SUM-MISMATCH {base}")),
                None => problems.push(format!("SUM-MISSING {base}")),
            }
        }
    }
    let mut rows: Vec<(String, serde_json::Value)> = Vec::new();
    let mut hosts_meta: BTreeMap<String, serde_json::Value> = BTreeMap::new();
    for l in &ledgers {
        let m: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(format!("{l}.meta.json"))
                .map_err(|e| format!("{l}.meta.json: {e}"))?,
        )
        .map_err(|e| format!("{l}.meta.json: {e}"))?;
        let host = m["host"]
            .as_str()
            .ok_or(format!("{l}.meta.json: no host"))?;
        if m["commit"].as_str() != Some(commit.as_str()) {
            problems.push(format!("OTHER-COMMIT {l}: {}", m["commit"]));
        }
        if m["plan_sha256"].as_str() != Some(plan_sha.as_str()) {
            problems.push(format!("OTHER-PLAN {l}"));
        }
        if hosts_meta.insert(host.to_owned(), m.clone()).is_some() {
            problems.push(format!("HOST-TWICE {host}"));
        }
        for r in read_jsonl(std::slice::from_ref(l))? {
            rows.push((host.to_owned(), r));
        }
    }
    let mut placed: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (k, v) in plan["knives"].as_object().expect("checked") {
        placed
            .entry(v["host"].as_str().unwrap_or("").to_owned())
            .or_default()
            .push(k.clone());
    }
    let pairs: Vec<(String, String)> = rows
        .iter()
        .map(|(h, r)| (h.clone(), r["knife"].as_str().unwrap_or("").to_owned()))
        .collect();
    problems.extend(merge_check(&placed, &pairs));
    let count = |t: &str| rows.iter().filter(|(_, r)| r["status"] == t).count();
    let is_cont = |h: &str| hosts_meta.get(h).is_some_and(|m| m["cache"] == "continue");
    let continued = rows
        .iter()
        .filter(|(h, r)| r["reused"] == true && is_cont(h))
        .count();
    let cached = rows.iter().filter(|(_, r)| r["reused"] == true).count() - continued;
    let others = rows.len() - count("BIT");
    // #20: every row is counted under one of the engine's five words, or named; the words add up
    let statuses: Vec<&str> = rows
        .iter()
        .map(|(_, r)| r["status"].as_str().unwrap_or(""))
        .collect();
    let unknown = unknown_statuses(&statuses);
    for (i, st) in &unknown {
        let (h, r) = &rows[*i];
        problems.push(format!(
            "STATUS-UNKNOWN {} {st:?} on {h}",
            r["knife"].as_str().unwrap_or("")
        ));
    }
    let left_out: u64 = plan["left_out_by_os"].as_object().map_or(0, |m| {
        m.values().filter_map(serde_json::Value::as_u64).sum()
    });
    let mut text = format!(
        "KNIFE-FLEET on (cache={}) plan={} commit={commit}\nCOUNT total={} RAN={} CACHED={cached} CONTINUED={continued} BIT={} SURVIVED={} NOT-FALLEN={} TIMEOUT={} NOT-RUN={} OTHER={} left_out={left_out}\nHOSTS",
        {
            let c: BTreeSet<&str> = hosts_meta
                .values()
                .map(|m| m["cache"].as_str().unwrap_or("off"))
                .collect();
            c.into_iter().collect::<Vec<_>>().join("+")
        },
        &plan_sha[..16],
        rows.len(),
        rows.len() - cached - continued,
        count("BIT"),
        count("SURVIVED"),
        count("NOT-FALLEN"),
        count("TIMEOUT"),
        count("NOT-RUN"),
        unknown.len(),
    );
    for (h, m) in &hosts_meta {
        let mins = (m["ended"].as_u64().unwrap_or(0))
            .saturating_sub(m["started"].as_u64().unwrap_or(0))
            .div_ceil(60);
        let n = rows.iter().filter(|(rh, _)| rh == h).count();
        text.push_str(&format!(" {h}={n}/{mins}min"));
    }
    text.push('\n');
    // ledger v2 `plan` lines (9ad07 12-18 ③ 同時跑): each host's share, predicted (the plan's
    // seconds) and taken (the knife seconds of its rows, reused ones at their earlier time);
    // FLEET says the sum (one host alone) against the longest host (all at once)
    let pw: aib_knife::ledger::Writer<aib_knife::ledger::Plan> = aib_knife::ledger::Writer::new(
        aib_knife::ledger::v2_path(Path::new(out)),
        "merge",
        "fleet",
    );
    let mut spans: Vec<Span> = Vec::new();
    for h in hosts_meta.keys() {
        let mine: Vec<&serde_json::Value> = rows
            .iter()
            .filter(|(rh, _)| rh == h)
            .map(|(_, r)| r)
            .collect();
        let sp = span_of(&mine);
        let pred: f64 = mine
            .iter()
            .filter_map(|r| r["knife"].as_str())
            .filter_map(|k| plan["knives"][k]["secs"].as_f64())
            .sum();
        pw.write(&aib_knife::ledger::Plan {
            cell: h.clone(),
            knives: mine.len(),
            pred_s: (pred > 0.0).then_some(pred),
            actual_s: Some(sp.secs),
            queue_wait_s: None,
            first_start: sp.first_start,
            last_end: sp.last_end,
        });
        spans.push(sp);
    }
    text.push_str(&fleet_line(&spans));
    text.push('\n');
    for (h, m) in &hosts_meta {
        if m["cache"] == "continue" {
            let n = rows
                .iter()
                .filter(|(rh, r)| rh == h && r["reused"] == true)
                .count();
            let sha = m["continued_from_sha256"].as_str().unwrap_or("");
            let at = m["continued_at"]
                .as_u64()
                .or_else(|| m["started"].as_u64())
                .unwrap_or(0);
            let rows_at_stop = m["continued_rows"]
                .as_u64()
                .and_then(|v| usize::try_from(v).ok())
                .unwrap_or(0);
            text.push_str(&continued_line(h, rows_at_stop, n, sha, at));
            text.push('\n');
        }
    }
    for h in hosts_meta.keys() {
        let ks: Vec<&str> = rows
            .iter()
            .filter(|(rh, _)| rh == h)
            .filter_map(|(_, r)| r["knife"].as_str())
            .collect();
        text.push_str(&format!("RAN-ON {h}: {}\n", ks.join(" ")));
    }
    for p in &problems {
        text.push_str(&format!("PROBLEM {p}\n"));
    }
    for (h, r) in &rows {
        if r["status"] != "BIT" {
            let k = r["knife"].as_str().unwrap_or("");
            let at = plan["knives"][k]["at"].as_str().unwrap_or("");
            text.push_str(&format!(
                "NOT-BITTEN {k} {} on {h} ({at})\n",
                r["status"].as_str().unwrap_or("")
            ));
        }
    }
    std::fs::write(out, &text).map_err(|e| format!("{out}: {e}"))?;
    print!("{text}");
    Ok(u8::from(!problems.is_empty() || others > 0))
}

/// A continued run, said apart from the cache (afb95 12-18): the rows its stop left, how many BITs
/// of them were reused, the ledger sha256 at the stop and when the run went on (unix secs).
pub fn continued_line(
    host: &str,
    rows_at_stop: usize,
    reused: usize,
    sha: &str,
    at: u64,
) -> String {
    let sha16 = sha.get(..16).unwrap_or("沒有紀錄");
    format!(
        "CONTINUED {host} rows_at_stop={rows_at_stop} reused_bit={reused} stop_sha16={sha16} continued_at={at} (its own BITs before the stop, not cache; reused_bit here is not a breach of cache off)"
    )
}

/// One host's rows in time: the knife seconds, when its first knife started (its end less its
/// seconds), when its last ended. Rows with no end (NOT-RUN filled in) give no time.
#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub secs: f64,
    pub first_start: Option<u64>,
    pub last_end: Option<u64>,
}

pub fn span_of(rows: &[&serde_json::Value]) -> Span {
    let secs: f64 = rows.iter().filter_map(|r| r["total_secs"].as_f64()).sum();
    let mut first: Option<u64> = None;
    let mut last: Option<u64> = None;
    for r in rows {
        let Some(end) = r["finished_at"].as_u64() else {
            continue;
        };
        let s = r["total_secs"].as_f64().unwrap_or(0.0).max(0.0).round();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // s >= 0, rounded
        let start = end.saturating_sub(s as u64);
        first = Some(first.map_or(start, |f| f.min(start)));
        last = Some(last.map_or(end, |l| l.max(end)));
    }
    Span {
        secs,
        first_start: first,
        last_end: last,
    }
}

/// 9ad07 12-18: saved by sharing = the hosts' seconds added up − (the latest end of all − the
/// earliest start of all); hosts need not start together. Negative is written negative; a time
/// not known is said, not 0.
pub fn fleet_line(spans: &[Span]) -> String {
    let sum: f64 = spans.iter().map(|s| s.secs).sum();
    let longest = spans.iter().map(|s| s.secs).fold(0.0f64, f64::max);
    let start = spans.iter().filter_map(|s| s.first_start).min();
    let end = spans.iter().filter_map(|s| s.last_end).max();
    let all_timed = spans
        .iter()
        .all(|s| s.first_start.is_some() && s.last_end.is_some());
    match (start, end) {
        (Some(a), Some(b)) if all_timed => {
            let wall = b.saturating_sub(a);
            #[allow(clippy::cast_precision_loss)] // seconds, far below 2^52
            let saved = sum - wall as f64;
            format!(
                "FLEET knife_secs_sum={sum:.0} wall={wall} (earliest start {a} .. latest end {b}) saved_by_sharing={saved:.0} longest_host={longest:.0}"
            )
        }
        _ => format!(
            "FLEET knife_secs_sum={sum:.0} wall=沒有紀錄 saved_by_sharing=未驗 longest_host={longest:.0}"
        ),
    }
}

/// The spot check of reused BITs (9ad07 12-18 ① 抽驗): every reused row of `ledger` gets one
/// ledger v2 `reuse` line; those run again in `spot` say `match` (BIT again) or `mismatch`, the
/// others `none`. Prints `AUDIT agree=… of … pool=…`.
fn cmd_audit(args: &[String]) -> Result<u8, String> {
    let (o, _) = opts(args)?;
    let ledger = one(&o, "ledger")?.to_owned();
    let spot = one(&o, "spot")?.to_owned();
    let rows = read_jsonl(std::slice::from_ref(&ledger))?;
    let again: BTreeMap<String, String> = read_jsonl(std::slice::from_ref(&spot))?
        .iter()
        .filter_map(|r| {
            Some((
                r["knife"].as_str()?.to_owned(),
                r["status"].as_str()?.to_owned(),
            ))
        })
        .collect();
    // the run that reused them: its meta's start (the page counts a saving on that day)
    let reused_at = std::fs::read_to_string(format!("{ledger}.meta.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|m| m["started"].as_u64());
    let (lines, agree, checked) = audit_lines(&rows, &again, reused_at);
    let host = rows
        .first()
        .and_then(|r| r["knife_uid"].as_str())
        .unwrap_or("")
        .split("::")
        .next()
        .unwrap_or("")
        .to_owned();
    let w: aib_knife::ledger::Writer<aib_knife::ledger::Reuse> = aib_knife::ledger::Writer::new(
        aib_knife::ledger::v2_path(Path::new(&ledger)),
        "audit",
        &host,
    );
    for l in &lines {
        w.write(l);
    }
    let missing = again.len() - checked;
    println!(
        "AUDIT agree={agree} of {checked} pool={} not_in_pool={missing}",
        lines.len()
    );
    Ok(u8::from(agree != checked || missing > 0 || checked == 0))
}

/// The `reuse` lines of a ledger's reused rows, with the spot check's word; (lines, agree, checked).
pub fn audit_lines(
    rows: &[serde_json::Value],
    again: &BTreeMap<String, String>,
    reused_at: Option<u64>,
) -> (Vec<aib_knife::ledger::Reuse>, usize, usize) {
    let mut out = Vec::new();
    let (mut agree, mut checked) = (0, 0);
    for r in rows.iter().filter(|r| r["reused"] == true) {
        let k = r["knife"].as_str().unwrap_or("").to_owned();
        let audit = match again.get(&k).map(String::as_str) {
            Some("BIT") => {
                agree += 1;
                checked += 1;
                "match"
            }
            Some(_) => {
                checked += 1;
                "mismatch"
            }
            None => "none",
        };
        out.push(aib_knife::ledger::Reuse {
            uid: r["knife_uid"].as_str().unwrap_or("").to_owned(),
            knife: k,
            from_run: "ledger".into(),
            prev_secs: r["total_secs"].as_f64(),
            audit,
            reused_at,
        });
    }
    (out, agree, checked)
}

/// The rows of `prev` a page-reuse run starts from: page knives (crate apps) of this run, BIT.
pub fn seed_rows(prev: &[serde_json::Value], mine: &BTreeSet<String>) -> Vec<serde_json::Value> {
    prev.iter()
        .filter(|r| r["crate"] == "apps" && r["status"] == "BIT")
        .filter(|r| r["knife"].as_str().is_some_and(|k| mine.contains(k)))
        .cloned()
        .collect()
}

/// A ledger may be continued only when it is the bytes the stop recorded (`want`, its sha256)
/// and its run did not finish (no meta). Ok = its sha256.
pub fn continue_check(bytes: &[u8], want: &str, has_meta: bool) -> Result<String, String> {
    if has_meta {
        return Err("that run finished (its meta is there), nothing to continue".into());
    }
    let got = sha_hex(bytes);
    if got != want {
        return Err(format!("sha256 {got}, not the {want} the stop recorded"));
    }
    Ok(got)
}

/// The BIT rows a stopped run of `host` left, to go on with (`--continue`). Every row must be one
/// of this host's knives of this plan with this host's knife uid; any other row is refused.
pub fn continue_rows(
    prev: &[serde_json::Value],
    host: &str,
    mine: &BTreeSet<String>,
) -> Result<Vec<serde_json::Value>, String> {
    let uid_head = format!("fleet:{host}::");
    for (i, r) in prev.iter().enumerate() {
        let k = r["knife"].as_str().unwrap_or("");
        let uid = r["knife_uid"].as_str().unwrap_or("");
        if !mine.contains(k) || !uid.starts_with(&uid_head) || r.get("reused").is_some() {
            return Err(format!(
                "row {}: {k:?} {uid:?} is not a knife this host ran for this plan",
                i + 1
            ));
        }
    }
    Ok(prev
        .iter()
        .filter(|r| r["status"] == "BIT")
        .cloned()
        .collect())
}

/// The ledger after a page-reuse run: the last row of each knife; a knife whose only row is the
/// seeded one was reused (the engine writes no row then) and says so.
pub fn fold_ledger(
    rows: &[serde_json::Value],
    seeded: &BTreeSet<String>,
) -> Vec<serde_json::Value> {
    let mut last: BTreeMap<String, (usize, serde_json::Value)> = BTreeMap::new();
    let mut n: BTreeMap<String, usize> = BTreeMap::new();
    for (i, r) in rows.iter().enumerate() {
        let k = r["knife"].as_str().unwrap_or("").to_owned();
        *n.entry(k.clone()).or_default() += 1;
        last.insert(k, (i, r.clone()));
    }
    let mut out: Vec<(usize, serde_json::Value)> = last
        .into_iter()
        .map(|(k, (i, mut r))| {
            if seeded.contains(&k) && n[&k] == 1 {
                r["reused"] = serde_json::Value::Bool(true);
            }
            (i, r)
        })
        .collect();
    out.sort_by_key(|(i, _)| *i);
    out.into_iter().map(|(_, r)| r).collect()
}

/// The status words the engine writes in a ledger row (runner: BIT / SURVIVED / NOT-FALLEN /
/// TIMEOUT / NOT-RUN).
pub const STATUSES: [&str; 5] = ["BIT", "SURVIVED", "NOT-FALLEN", "TIMEOUT", "NOT-RUN"];

/// Every row whose status is none of [`STATUSES`], by its index (#20: 37 BIT + 1 NOT-RUN of 39
/// rows, and the 39th was in no count).
pub fn unknown_statuses<'a>(statuses: &[&'a str]) -> Vec<(usize, &'a str)> {
    statuses
        .iter()
        .enumerate()
        .filter(|(_, s)| !STATUSES.contains(s))
        .map(|(i, s)| (i, *s))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Step 4: only page knives that were BIT are seeded; the ledger keeps one row per knife and
    /// marks the ones the engine reused (wrote nothing new for).
    #[test]
    fn page_reuse_seeds_page_bits_only_and_marks_the_reused() {
        let j =
            |k: &str, c: &str, s: &str| serde_json::json!({"knife": k, "crate": c, "status": s});
        let prev = [
            j("p1", "apps", "BIT"),
            j("p2", "apps", "SURVIVED"),
            j("c1", "aibd", "BIT"),
            j("p3", "apps", "BIT"),
        ];
        let mine: BTreeSet<String> = ["p1", "p2", "c1"].iter().map(|s| (*s).to_owned()).collect();
        let seeded_rows = seed_rows(&prev, &mine);
        let seeded: BTreeSet<String> = seeded_rows
            .iter()
            .map(|r| r["knife"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(
            seeded.iter().collect::<Vec<_>>(),
            ["p1"],
            "reason: seeded_wrong"
        );
        let mut after = seeded_rows.clone();
        after.push(j("c1", "aibd", "BIT"));
        after.push(j("p2", "apps", "BIT"));
        let folded = fold_ledger(&after, &seeded);
        assert_eq!(folded.len(), 3, "reason: one_row_each");
        let reused: Vec<&str> = folded
            .iter()
            .filter(|r| r["reused"] == true)
            .map(|r| r["knife"].as_str().unwrap())
            .collect();
        assert_eq!(reused, ["p1"], "reason: reused_wrong");
        let mut rerun = seeded_rows;
        rerun.push(j("p1", "apps", "SURVIVED"));
        let folded = fold_ledger(&rerun, &seeded);
        assert_eq!(folded.len(), 1);
        assert!(
            folded[0]["reused"].is_null() && folded[0]["status"] == "SURVIVED",
            "reason: rerun_kept_old"
        );
    }

    /// A stopped run goes on: its BIT rows are kept, a row of another host or knife is refused,
    /// and after the run each knife has one row, the kept ones marked reused.
    /// 9ad07 12-18: one character changed in the ledger ⇒ not continued; a finished run neither.
    #[test]
    fn a_changed_or_finished_ledger_is_not_continued() {
        let l = b"{\"knife\":\"a\",\"status\":\"BIT\"}\n".to_vec();
        let want = sha_hex(&l);
        assert_eq!(
            continue_check(&l, &want, false),
            Ok(want.clone()),
            "reason: same_refused"
        );
        let mut one = l.clone();
        one[3] ^= 1;
        assert!(
            continue_check(&one, &want, false).is_err(),
            "reason: changed_taken"
        );
        assert!(
            continue_check(&l, &want, true).is_err(),
            "reason: finished_taken"
        );
    }

    /// ① spot check: a knife run again BIT is `match`, anything else `mismatch`, not checked `none`.
    /// 9ad07 12-18: saved = sum − (latest end − earliest start); hosts that do not start
    /// together save less, and a negative saving stays negative.
    #[test]
    fn sharing_is_measured_from_the_earliest_start_to_the_latest_end() {
        let r = |end: u64, s: f64| serde_json::json!({"finished_at": end, "total_secs": s});
        let a = [r(1100, 100.0), r(1200, 100.0)];
        let b = [r(1300, 100.0)];
        let sa = span_of(&a.iter().collect::<Vec<_>>());
        let sb = span_of(&b.iter().collect::<Vec<_>>());
        assert_eq!((sa.first_start, sa.last_end), (Some(1000), Some(1200)));
        let l = fleet_line(&[sa.clone(), sb]);
        assert!(
            l.contains("wall=300 ") && l.contains("saved_by_sharing=0 "),
            "{l}"
        );
        let late = [r(2000, 100.0)];
        let sl = span_of(&late.iter().collect::<Vec<_>>());
        let l = fleet_line(&[sa, sl]);
        assert!(
            l.contains("saved_by_sharing=-700 "),
            "reason: negative_hidden {l}"
        );
        let nr = serde_json::json!({"status": "NOT-RUN", "total_secs": 0});
        let none = span_of(&[&nr]);
        assert!(
            fleet_line(&[none]).contains("wall=沒有紀錄"),
            "reason: unknown_as_0"
        );
    }

    #[test]
    fn the_spot_check_marks_each_reused_row() {
        let rows = [
            serde_json::json!({"knife": "a", "status": "BIT", "reused": true, "total_secs": 3.0}),
            serde_json::json!({"knife": "b", "status": "BIT", "reused": true}),
            serde_json::json!({"knife": "c", "status": "BIT", "reused": true}),
            serde_json::json!({"knife": "d", "status": "BIT"}),
        ];
        let again: BTreeMap<String, String> = [("a", "BIT"), ("b", "SURVIVED")]
            .iter()
            .map(|(k, s)| ((*k).to_owned(), (*s).to_owned()))
            .collect();
        let (lines, agree, checked) = audit_lines(&rows, &again, Some(500));
        assert!(
            lines.iter().all(|l| l.reused_at == Some(500)),
            "reason: reused_at"
        );
        assert_eq!(lines.len(), 3, "reason: only_reused");
        assert_eq!((agree, checked), (1, 2), "reason: counts");
        let words: Vec<&str> = lines.iter().map(|l| l.audit).collect();
        assert_eq!(words, ["match", "mismatch", "none"], "reason: words");
        assert_eq!(lines[0].prev_secs, Some(3.0));
        assert_eq!(lines[1].prev_secs, None, "reason: unknown_secs_made_up");
    }

    #[test]
    fn merge_counts_cached_continued_and_ran_apart() {
        // afb95 12-18 B L: one host continued, one with the cache off that still has a reused row
        let d = tempfile::tempdir().unwrap();
        let p = |n: &str| d.path().join(n).display().to_string();
        let commit = "a".repeat(40);
        let plan = serde_json::json!({"commit": commit, "knives": {
            "a": {"host": "h1"}, "b": {"host": "h1"}, "c": {"host": "h2"}, "d": {"host": "h2"}}});
        std::fs::write(p("plan.json"), plan.to_string()).unwrap();
        let plan_sha = sha_hex(&std::fs::read(p("plan.json")).unwrap());
        let rows = |l: &str, rs: &[serde_json::Value]| {
            let t: String = rs.iter().map(|r| format!("{r}\n")).collect();
            std::fs::write(p(l), t).unwrap();
        };
        rows(
            "h1.jsonl",
            &[
                serde_json::json!({"knife": "a", "status": "BIT", "reused": true}),
                serde_json::json!({"knife": "b", "status": "BIT"}),
            ],
        );
        rows(
            "h2.jsonl",
            &[
                serde_json::json!({"knife": "c", "status": "BIT", "reused": true}),
                serde_json::json!({"knife": "d", "status": "BIT"}),
            ],
        );
        let meta = |h: &str, cache: &str| {
            serde_json::json!({"host": h, "commit": commit, "plan_sha256": plan_sha, "cache": cache,
                "started": 100, "ended": 200, "continued_from_sha256": if cache == "continue" { Some("b".repeat(64)) } else { None },
                "continued_rows": 1, "continued_at": 100})
        };
        std::fs::write(p("h1.jsonl.meta.json"), meta("h1", "continue").to_string()).unwrap();
        std::fs::write(p("h2.jsonl.meta.json"), meta("h2", "off").to_string()).unwrap();
        let args: Vec<String> = [
            "--plan",
            &p("plan.json"),
            "--out",
            &p("r.md"),
            &p("h1.jsonl"),
            &p("h2.jsonl"),
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        assert_eq!(cmd_merge(&args), Ok(0));
        let t = std::fs::read_to_string(p("r.md")).unwrap();
        assert!(
            t.contains("COUNT total=4 RAN=2 CACHED=1 CONTINUED=1 BIT=4"),
            "{t}"
        );
        assert!(
            t.contains("CONTINUED h1 rows_at_stop=1 reused_bit=1 stop_sha16=bbbbbbbbbbbbbbbb continued_at=100"),
            "{t}"
        );
        assert!(!t.contains("CONTINUED h2"), "{t}");
    }

    #[test]
    fn a_continued_run_says_its_reuse_apart() {
        let sha = "198c9c6f0123456789abcdef";
        let l = continued_line("linmini", 247, 240, sha, 1_766_000_000);
        assert!(l.starts_with("CONTINUED linmini "), "{l}");
        assert!(l.contains(" rows_at_stop=247 "), "{l}");
        assert!(l.contains(" reused_bit=240 "), "{l}");
        assert!(l.contains(" stop_sha16=198c9c6f01234567 "), "{l}");
        assert!(l.contains(" continued_at=1766000000 "), "{l}");
        // a sha shorter than 16 is not cut into a wrong one
        assert!(continued_line("h", 0, 0, "abc", 0).contains("stop_sha16=沒有紀錄"));
    }

    #[test]
    fn a_stopped_run_continues_from_its_own_bits() {
        let j = |k: &str, h: &str, s: &str| serde_json::json!({"knife": k, "knife_uid": format!("fleet:{h}::{k}#1"), "status": s});
        let mine: BTreeSet<String> = ["a", "b", "c"].iter().map(|s| (*s).to_owned()).collect();
        let prev = [j("a", "lin", "BIT"), j("b", "lin", "SURVIVED")];
        let kept = continue_rows(&prev, "lin", &mine).unwrap();
        assert_eq!(kept.len(), 1, "reason: kept_wrong");
        assert_eq!(kept[0]["knife"], "a", "reason: kept_wrong");
        assert!(
            continue_rows(&[j("a", "pro", "BIT")], "lin", &mine).is_err(),
            "reason: other_host_taken"
        );
        assert!(
            continue_rows(&[j("z", "lin", "BIT")], "lin", &mine).is_err(),
            "reason: other_knife_taken"
        );
        let seeded: BTreeSet<String> = ["a".to_owned()].into();
        let mut after = prev.to_vec();
        after.push(j("b", "lin", "BIT"));
        after.push(j("c", "lin", "BIT"));
        let folded = fold_ledger(&after, &seeded);
        assert_eq!(folded.len(), 3, "reason: one_row_each");
        assert_eq!(folded[1]["status"], "BIT", "reason: rerun_kept_old");
        let reused: Vec<&str> = folded
            .iter()
            .filter(|r| r["reused"] == true)
            .map(|r| r["knife"].as_str().unwrap())
            .collect();
        assert_eq!(reused, ["a"], "reason: reused_wrong");
    }

    #[test]
    fn every_row_is_in_one_count_or_named() {
        let rows = [
            "BIT",
            "NOT-RUN",
            "BITX",
            "TIMEOUT",
            "",
            "SURVIVED",
            "NOT-FALLEN",
        ];
        let u = unknown_statuses(&rows);
        assert_eq!(u, vec![(2, "BITX"), (4, "")], "reason: unknown_missed");
        let known = rows.len() - u.len();
        let counted: usize = STATUSES
            .iter()
            .map(|t| rows.iter().filter(|r| *r == t).count())
            .sum();
        assert_eq!(counted, known, "reason: counts_do_not_add_up");
    }

    fn h(n: &str, os: &str) -> Host {
        Host {
            name: n.into(),
            os: os.into(),
        }
    }
    fn it(n: &str, os: &str, secs: u64, red: bool) -> Item {
        Item {
            name: n.into(),
            os: os.into(),
            secs,
            red_last: red,
        }
    }

    #[test]
    fn every_knife_goes_to_one_host_of_its_os() {
        let hosts = [h("mini", "macos"), h("lin", "linux"), h("win", "windows")];
        let items = [
            it("m1", "macos", 90, false),
            it("u1", "unix", 80, false),
            it("u2", "unix", 70, false),
            it("w1", "windows", 60, false),
            it("a1", "any", 50, false),
        ];
        let p = assign(&items, &hosts).unwrap();
        assert!(
            p["mini"].contains(&"m1".to_string()),
            "reason: macos_off_mac {p:?}"
        );
        assert!(p["win"].contains(&"w1".to_string()));
        assert!(!p["lin"].contains(&"m1".to_string()) && !p["win"].contains(&"m1".to_string()));
        assert!(
            !p["win"].iter().any(|k| k.starts_with('u')),
            "reason: unix_on_windows"
        );
        let all: Vec<&String> = p.values().flatten().collect();
        assert_eq!(all.len(), 5, "reason: not_exactly_once {p:?}");
        let set: BTreeSet<&String> = all.iter().copied().collect();
        assert_eq!(set.len(), 5);
    }

    #[test]
    fn a_knife_no_host_may_run_is_refused_never_dropped() {
        let e = assign(&[it("m1", "macos", 1, false)], &[h("lin", "linux")]).unwrap_err();
        assert!(e.contains("m1"), "{e}");
        assert!(assign(&[it("x", "beos", 1, false)], &[h("mini", "macos")]).is_err());
        assert!(assign(&[it("x", "any", 1, false)], &[]).is_err());
        assert!(assign(
            &[it("x", "any", 1, false)],
            &[h("a", "macos"), h("a", "linux")]
        )
        .is_err());
    }

    #[test]
    fn red_last_goes_first_then_heaviest_to_the_lightest_host() {
        let hosts = [h("a", "macos"), h("b", "macos")];
        let items = [
            it("big", "macos", 100, false),
            it("red", "macos", 1, true),
            it("mid", "macos", 60, false),
            it("small", "macos", 50, false),
        ];
        let p = assign(&items, &hosts).unwrap();
        // red (1s) to a; big (100) to b; mid (60) to a (1 < 100); small (50) to a (61 < 100)
        assert_eq!(p["a"], vec!["red", "mid", "small"], "{p:?}");
        assert_eq!(p["b"], vec!["big"]);
    }

    #[test]
    fn merge_finds_missing_twice_unplanned_and_wrong_host() {
        let mut plan = BTreeMap::new();
        plan.insert("a".to_string(), vec!["k1".to_string(), "k2".to_string()]);
        plan.insert("b".to_string(), vec!["k3".to_string()]);
        let r = |h: &str, k: &str| (h.to_string(), k.to_string());
        assert!(merge_check(&plan, &[r("a", "k1"), r("a", "k2"), r("b", "k3")]).is_empty());
        let bad = merge_check(
            &plan,
            &[r("a", "k1"), r("a", "k1"), r("a", "k3"), r("b", "k9")],
        );
        let text = bad.join(" | ");
        for w in ["TWICE k1", "WRONG-HOST k3", "NOT-PLANNED k9", "MISSING k2"] {
            assert!(text.contains(w), "reason: {w} not_found in {text}");
        }
    }

    #[test]
    fn a_planned_knife_without_a_row_gets_one() {
        let mine = vec!["k1".to_string(), "k2".to_string(), "k3".to_string()];
        let written: BTreeSet<String> = ["k2".to_string()].into_iter().collect();
        assert_eq!(fill_missing(&mine, &written), vec!["k1", "k3"]);
        let all: BTreeSet<String> = mine.iter().cloned().collect();
        assert!(fill_missing(&mine, &all).is_empty());
    }

    #[test]
    fn script_of_takes_the_line_off_only() {
        assert_eq!(script_of("crates/a/knives/k.sh:12"), "crates/a/knives/k.sh");
        assert_eq!(script_of("crates/a/knives/k.sh"), "crates/a/knives/k.sh");
    }

    #[test]
    fn a_windows_job_script_is_windows() {
        assert_eq!(
            script_os("#!/bin/bash\n# aib-knives: job=rust-windows\n").unwrap(),
            "windows"
        );
        assert_eq!(
            script_os("#!/bin/bash\n# aib-knives: os=unix\n").unwrap(),
            "unix"
        );
    }
}
