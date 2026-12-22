//! `aib-knife`: Rust knife runner (DESIGN-swift-knife-08de5-1129 r4).

use aib_knife::count::CountFile;
use aib_knife::parity::verify_bash_parity;
use aib_knife::runner::{go_on, restore, run_sh_file, run_spec_file, Source};
use std::path::PathBuf;
use std::process::ExitCode;

fn usage() -> ExitCode {
    eprintln!(
        "usage:\n  aib-knife [--repo DIR] [--workers N] [--count-file NEW] (--from-commit SHA | --from-worktree | --in-place) (--spec SPEC.json | <knives.sh>)\n  aib-knife [--repo DIR] --restore\n  aib-knife --verify-parse <knives.sh>\n  aib-knife scripts/knife.py FILE OLD NEW --expect-fail TEST -- CMD...\n  aib-knife scripts/knife-build.py (FILE OLD NEW --expect-error TEXT -- CMD... | --self-test)"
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
    // one knife, as the Python script named first took it (the caller's umask stays, too)
    if let Some(code) = aib_knife::onecall::run(&args) {
        return ExitCode::from(code);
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
