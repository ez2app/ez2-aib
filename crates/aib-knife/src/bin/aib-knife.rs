//! `aib-knife`: Rust knife runner (DESIGN-swift-knife-08de5-1129 r4).

use aib_knife::count::CountFile;
use aib_knife::parity::verify_bash_parity;
use aib_knife::runner::{
    go_on, measured_secs, report_lines, restore, run_files, run_one, run_sh_file, run_spec_file,
    Source,
};
use std::path::PathBuf;
use std::process::ExitCode;

fn usage() -> ExitCode {
    eprintln!(
        "usage:\n  aib-knife [--repo DIR] [--workers N] [--count-file NEW] (--from-commit SHA | --from-worktree | --in-place) (--spec SPEC.json | <knives.sh>)\n  aib-knife run [--repo DIR] [--precheck-only] [--secs-tsv TABLE] (--from-commit SHA | --from-worktree) <knives.sh>...\n  aib-knife one [--repo DIR] [--times N] (--from-commit SHA | --from-worktree) <knives.sh> <knife name | L<line>>\n  aib-knife ci-watch [--repo DIR] [--gh-repo OWNER/NAME] [--workflow FILE] [--no-cache] [--run ID | --pr N | --branch B]\n  aib-knife [--repo DIR] --restore\n  aib-knife --verify-parse <knives.sh>"
    );
    ExitCode::from(3)
}

/// Put back what a run that was killed left in the tree; no knife is run.
fn put_back(repo: &std::path::Path) -> ExitCode {
    match restore(repo) {
        Ok(back) if back.is_empty() => println!("RESTORE nothing to put back"),
        Ok(back) => back.iter().for_each(|rel| println!("RESTORED {rel}")),
        Err(e) => {
            eprintln!("aib-knife error: {e}");
            return ExitCode::from(2);
        }
    }
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    // Ctrl-C, a closed window, a plain kill: the tree is put back first, then the exit is 2
    if let Err(e) = aib_sys::stop::catch() {
        eprintln!("aib-knife error: a stop could not be listened for: {e}");
        return ExitCode::from(2);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("run") {
        return run_cmd(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("one") {
        return one_cmd(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("ci-watch") {
        return ci_watch_cmd(&args[1..]);
    }
    let mut repo = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut source: Option<Source> = None;
    let mut sh_file: Option<PathBuf> = None;
    let mut spec_file: Option<PathBuf> = None;
    let mut verify_parse: Option<PathBuf> = None;
    let mut count_at: Option<PathBuf> = None;
    let mut only_restore = false;
    let mut workers: usize = 1;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--repo" => {
                let Some(v) = args.get(i + 1) else {
                    return usage();
                };
                repo = PathBuf::from(v);
                i += 2;
            }
            "--workers" => {
                let Some(v) = args.get(i + 1).and_then(|s| s.parse::<usize>().ok()) else {
                    return usage();
                };
                if v == 0 {
                    return usage();
                }
                workers = v;
                i += 2;
            }
            "--count-file" => {
                let Some(v) = args.get(i + 1) else {
                    return usage();
                };
                count_at = Some(PathBuf::from(v));
                i += 2;
            }
            "--from-commit" => {
                let Some(v) = args.get(i + 1) else {
                    return usage();
                };
                source = Some(Source::Commit(v.clone()));
                i += 2;
            }
            "--from-worktree" => {
                source = Some(Source::Worktree);
                i += 1;
            }
            "--restore" => {
                only_restore = true;
                i += 1;
            }
            "--in-place" => {
                source = Some(Source::InPlace);
                i += 1;
            }
            "--spec" => {
                let Some(v) = args.get(i + 1) else {
                    return usage();
                };
                spec_file = Some(PathBuf::from(v));
                i += 2;
            }
            "--verify-parse" => {
                let Some(v) = args.get(i + 1) else {
                    return usage();
                };
                verify_parse = Some(PathBuf::from(v));
                i += 2;
            }
            "-h" | "--help" => {
                return usage();
            }
            s if s.starts_with('-') => {
                eprintln!("unknown flag: {s}");
                return usage();
            }
            p => {
                if sh_file.is_some() {
                    return usage();
                }
                sh_file = Some(PathBuf::from(p));
                i += 1;
            }
        }
    }

    if let Some(sh) = verify_parse {
        return match verify_bash_parity(&sh) {
            Ok(n) => {
                println!("PARITY-OK knives={n} file={}", sh.display());
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("PARITY-FAIL {}: {e}", sh.display());
                ExitCode::from(1)
            }
        };
    }

    if only_restore {
        if source.is_some() || sh_file.is_some() || spec_file.is_some() {
            return usage();
        }
        return put_back(&repo);
    }
    // what the knife files' own `umask 022` does under bash
    aib_sys::run_group::umask_022();
    let Some(src) = source else {
        return usage();
    };
    let count = match count_at.map(|at| CountFile::at(&repo, &at)).transpose() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("aib-knife error: {e}");
            return ExitCode::from(2);
        }
    };
    let (knives, res) = match (spec_file, sh_file) {
        (Some(sp), None) => {
            let res = run_spec_file(&repo, &sp, &src, workers);
            (sp, res)
        }
        (None, Some(sh)) => {
            let res = run_sh_file(&repo, &sh, &src, workers).map(|s| (s, true));
            (sh, res)
        }
        _ => return usage(),
    };
    // the files are back as they were; asked to stop after the last knife counts as stopped
    let res = res.and_then(|(sum, noop_ran)| {
        if let Some(c) = &count {
            go_on()?;
            c.write(&knives, &sum)?;
        }
        Ok((sum, noop_ran))
    });
    match res {
        Ok((sum, noop_ran)) => ExitCode::from(sum.exit_code(noop_ran, sum.total()) as u8),
        Err(e) => {
            eprintln!("aib-knife error: {e}");
            ExitCode::from(2)
        }
    }
}

/// `aib-knife run`: every anchor of every script counted first, each command's baseline before
/// its knives, one pass over all scripts (PV22 甲段 step 0; runner::run_files). Exit 0 only when
/// every script is ALL-BIT, 1 otherwise, 2 when the tree cannot be made, 3 a bad call.
fn run_cmd(args: &[String]) -> ExitCode {
    let mut repo = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut source: Option<Source> = None;
    let mut files: Vec<String> = Vec::new();
    let mut precheck_only = false;
    let mut secs_tsv: Option<PathBuf> = None;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--repo" => {
                let Some(v) = args.get(i + 1) else {
                    return usage();
                };
                repo = PathBuf::from(v);
                i += 2;
            }
            "--from-commit" => {
                let Some(v) = args.get(i + 1) else {
                    return usage();
                };
                source = Some(Source::Commit(v.clone()));
                i += 2;
            }
            "--from-worktree" => {
                source = Some(Source::Worktree);
                i += 1;
            }
            "--precheck-only" => {
                precheck_only = true;
                i += 1;
            }
            "--secs-tsv" => {
                let Some(v) = args.get(i + 1) else {
                    return usage();
                };
                secs_tsv = Some(PathBuf::from(v));
                i += 2;
            }
            s if s.starts_with('-') => {
                eprintln!("unknown flag: {s}");
                return usage();
            }
            p => {
                files.push(p.to_owned());
                i += 1;
            }
        }
    }
    let Some(src) = source else {
        return usage();
    };
    if files.is_empty() {
        return usage();
    }
    // what the knife files' own `umask 022` does under bash
    aib_sys::run_group::umask_022();
    match run_files(&repo, &files, &src, precheck_only) {
        Ok(runs) => {
            // the table's lines first: the RUN line and the REUSED note under it close the
            // output, R21 readers read the last three lines (9ad07 12-17)
            let (rc, run_lines) = report_lines(&runs);
            let mut said = match &secs_tsv {
                Some(t) => write_secs(t, &measured_secs(&runs)),
                None => Vec::new(),
            };
            said.extend(run_lines);
            said.iter().for_each(|l| println!("{l}"));
            ExitCode::from(rc as u8)
        }
        Err(e) => {
            eprintln!("aib-knife error: {e}");
            ExitCode::from(2)
        }
    }
}

/// `aib-knife one`: one knife run alone `--times` times (3), its baseline before and after, and
/// what kind of red it is (PV22 甲段 A1; aib_knife::one). Exit 0 only when it bit every time,
/// 1 for any kind, 2 when the tree cannot be made or the knife is not found, 3 a bad call.
fn one_cmd(args: &[String]) -> ExitCode {
    let mut repo = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut source: Option<Source> = None;
    let mut times = aib_knife::one::DEFAULT_TIMES;
    let mut words: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--repo" => {
                let Some(v) = args.get(i + 1) else {
                    return usage();
                };
                repo = PathBuf::from(v);
                i += 2;
            }
            "--from-commit" => {
                let Some(v) = args.get(i + 1) else {
                    return usage();
                };
                source = Some(Source::Commit(v.clone()));
                i += 2;
            }
            "--from-worktree" => {
                source = Some(Source::Worktree);
                i += 1;
            }
            "--times" => {
                let Some(n) = args.get(i + 1).and_then(|v| v.parse::<usize>().ok()) else {
                    return usage();
                };
                if !(1..=20).contains(&n) {
                    eprintln!("--times: 1 to 20");
                    return usage();
                }
                times = n;
                i += 2;
            }
            s if s.starts_with('-') => {
                eprintln!("unknown flag: {s}");
                return usage();
            }
            w => {
                words.push(w.to_owned());
                i += 1;
            }
        }
    }
    let (Some(src), [sh, want]) = (source, words.as_slice()) else {
        return usage();
    };
    aib_sys::run_group::umask_022();
    match run_one(&repo, &PathBuf::from(sh), want, &src, times) {
        Ok(aib_knife::one::OneClass::BitesAlways) => ExitCode::SUCCESS,
        Ok(_) => ExitCode::from(1),
        Err(e) => {
            eprintln!("aib-knife error: {e}");
            ExitCode::from(2)
        }
    }
}

/// PV22 A8: the seconds of the scripts that ran green with nothing from the ledger, into the
/// table (`aib_knife::secs`). The table is no evidence: a table that cannot be read or written
/// is said and left as it was, and the run's exit code does not change. The lines are given
/// back, not printed: they go above the RUN line.
fn write_secs(table: &std::path::Path, measured: &[(String, u64)]) -> Vec<String> {
    let old = match std::fs::read_to_string(table) {
        Ok(t) => t,
        Err(e) => {
            return vec![format!("SECS-TSV not written: {}: {e}", table.display())];
        }
    };
    let (new, said) = match aib_knife::secs::refresh(&old, measured) {
        Ok(x) => x,
        Err(e) => {
            return vec![format!("SECS-TSV not written: {}: {e}", table.display())];
        }
    };
    let mut out = said.clone();
    if new == old {
        out.push(format!(
            "SECS-TSV {} unchanged measured={}",
            table.display(),
            measured.len()
        ));
        return out;
    }
    let tmp = table.with_extension("tsv.new");
    let wrote = std::fs::write(&tmp, &new)
        .and_then(|()| std::fs::rename(&tmp, table))
        .and_then(|()| std::fs::read_to_string(table))
        .is_ok_and(|back| back == new);
    if wrote {
        out.push(format!(
            "SECS-TSV {} changed={} measured={}",
            table.display(),
            said.len(),
            measured.len()
        ));
    } else {
        let _ = std::fs::remove_file(&tmp);
        out.push(format!(
            "SECS-TSV not written: {} could not be written and read back",
            table.display()
        ));
    }
    out
}

/// GitHub through aib-ghread: `gh api` GETs only, a fixed argument list, a deadline.
struct GhApi(aib_ghread::GhRead);

impl aib_knife::ciwatch::Gh for GhApi {
    fn json(&self, path: &str) -> Result<serde_json::Value, String> {
        use aib_ghread::Read as _;
        self.0.get(path)
    }
    fn text(&self, path: &str) -> Result<String, String> {
        let args = aib_ghread::GhRead::args(path)?;
        aib_ghread::run_fixed(&self.0.program, &args, self.0.timeout)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .map_err(|e| format!("gh api {path}: {e}"))
    }
}

/// aibd's data folder (macOS `~/Library/Application Support/app.Ez2.AIB`; Windows
/// `%LOCALAPPDATA%\Ez2\AIB\data`, the roaming one when an older install has it; Linux XDG), its
/// `ci-watch` folder; `AIB_CI_WATCH_CACHE` names another.
fn ci_cache_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("AIB_CI_WATCH_CACHE").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(d));
    }
    let p = directories::ProjectDirs::from("app", "Ez2", "AIB")?;
    let (roaming, local) = (p.data_dir(), p.data_local_dir());
    let base = if roaming != local && roaming.exists() {
        roaming
    } else {
        local
    };
    Some(base.join("ci-watch"))
}

/// `aib-knife ci-watch` (PV22 甲段 A7; aib_knife::ciwatch): one look at a CI run, down to the
/// knife. Without --run / --pr / --branch it reads the latest run of the branch checked out in
/// --repo, and its first line says which run it read. Exit 0 every job finished green, 1 a red,
/// 2 something could not be read (never green), 3 a bad call, 4 still running.
fn ci_watch_cmd(args: &[String]) -> ExitCode {
    use aib_knife::ciwatch::{
        exit_code, find_run, job_line, line_of_test, list_jobs, red_line, see_job, Seen, Want,
    };
    let t0 = std::time::Instant::now();
    let mut repo = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut slug = "ez2app/ez2-aib".to_owned();
    let mut workflow = "aibd.yml".to_owned();
    let mut want: Option<Want> = None;
    let mut cache = true;
    let mut i = 0usize;
    while i < args.len() {
        let val = args.get(i + 1);
        match (args[i].as_str(), val) {
            ("--no-cache", _) => {
                cache = false;
                i += 1;
                continue;
            }
            ("--repo", Some(v)) => repo = PathBuf::from(v),
            ("--gh-repo", Some(v)) if v.split('/').count() == 2 => slug.clone_from(v),
            ("--workflow", Some(v)) if !v.contains('/') => workflow.clone_from(v),
            ("--run", Some(v)) if want.is_none() => match v.parse() {
                Ok(n) => want = Some(Want::Run(n)),
                Err(_) => return usage(),
            },
            ("--pr", Some(v)) if want.is_none() => match v.trim_start_matches('#').parse() {
                Ok(n) => want = Some(Want::Pr(n)),
                Err(_) => return usage(),
            },
            ("--branch", Some(v)) if want.is_none() && !v.is_empty() => {
                want = Some(Want::Branch(v.clone()));
            }
            _ => return usage(),
        }
        i += 2;
    }
    let want = match want {
        Some(w) => w,
        None => {
            let git = [
                "-C".to_owned(),
                repo.display().to_string(),
                "rev-parse".to_owned(),
                "--abbrev-ref".to_owned(),
                "HEAD".to_owned(),
            ];
            match aib_ghread::run_fixed("git", &git, aib_ghread::CALL_TIMEOUT) {
                Ok(b) => {
                    let b = String::from_utf8_lossy(&b).trim().to_owned();
                    if b.is_empty() || b == "HEAD" {
                        println!(
                            "讀不到:{} 沒有在一個分支上(detached),請給 --run / --pr / --branch",
                            repo.display()
                        );
                        return ExitCode::from(2);
                    }
                    Want::Branch(b)
                }
                Err(e) => {
                    println!(
                        "讀不到:{} 的分支:{e};請給 --run / --pr / --branch",
                        repo.display()
                    );
                    return ExitCode::from(2);
                }
            }
        }
    };
    let gh = GhApi(aib_ghread::GhRead::new());
    let run = match find_run(&gh, &slug, &workflow, &want) {
        Ok(r) => r,
        Err(e) => {
            println!("讀不到:{e}");
            return ExitCode::from(2);
        }
    };
    let sha10 = run.sha.get(..10).unwrap_or(&run.sha).to_owned();
    println!(
        "讀的是 run {}({}@{},{})",
        run.id, run.branch, sha10, run.started
    );
    let jobs = match list_jobs(&gh, &slug, run.id) {
        Ok(j) => j,
        Err(e) => {
            println!("讀不到:{e}");
            return ExitCode::from(2);
        }
    };
    let dir = if cache { ci_cache_dir() } else { None };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let mut seen = Vec::new();
    let mut scripts: std::collections::BTreeMap<String, Option<String>> = Default::default();
    for job in jobs {
        let s = see_job(&gh, &slug, &job, dir.as_deref());
        println!("{}", job_line(&job, &s, now));
        if let Seen::Done { knives, .. } = &s {
            for r in &knives.reds {
                let need = r.line().is_none() && !r.knife.is_empty() && r.script != "?";
                let line = if need {
                    let text = scripts.entry(r.script.clone()).or_insert_with(|| {
                        let a = [
                            "-C".to_owned(),
                            repo.display().to_string(),
                            "show".to_owned(),
                            format!("{}:{}", run.sha, r.script),
                        ];
                        aib_ghread::run_fixed("git", &a, aib_ghread::CALL_TIMEOUT)
                            .ok()
                            .map(|b| String::from_utf8_lossy(&b).into_owned())
                    });
                    text.as_deref().and_then(|t| line_of_test(t, &r.knife))
                } else {
                    None
                };
                println!("{}", red_line(r, &run.sha, line));
            }
        }
        seen.push((job, s));
    }
    let rc = exit_code(&seen);
    let n = |f: &dyn Fn(&Seen) -> bool| seen.iter().filter(|(_, s)| f(s)).count();
    let red = seen
        .iter()
        .filter(|(j, s)| matches!(s, Seen::Done { knives, .. } if aib_knife::ciwatch::job_red(j, knives)))
        .count();
    println!(
        "RUN {} attempt={} head={} status={} jobs={} done={} red={} unreadable={} ({:.1}s, {} from cache) rc={rc}",
        run.id,
        run.attempt,
        sha10,
        run.status,
        seen.len(),
        n(&|s| matches!(s, Seen::Done { .. } | Seen::Skipped)),
        red,
        n(&|s| matches!(s, Seen::Unreadable(_))),
        t0.elapsed().as_secs_f64(),
        n(&|s| matches!(s, Seen::Done { cached: true, .. })),
    );
    ExitCode::from(rc)
}
