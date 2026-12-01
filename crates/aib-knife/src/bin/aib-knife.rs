//! `aib-knife`: single-worker Rust knife runner (DESIGN-swift-knife-08de5-1129 r4, slice 1).

use aib_knife::runner::{run_sh_file, Source};
use std::path::PathBuf;
use std::process::ExitCode;

fn usage() -> ExitCode {
    eprintln!("usage: aib-knife [--repo DIR] (--from-commit SHA | --from-worktree) <knives.sh>");
    ExitCode::from(3)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut repo = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut source: Option<Source> = None;
    let mut sh_file: Option<PathBuf> = None;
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
    let (Some(src), Some(sh)) = (source, sh_file) else {
        return usage();
    };
    match run_sh_file(&repo, &sh, &src) {
        Ok(sum) => {
            let total = sum.bit + sum.survived + sum.not_fallen + sum.not_run;
            ExitCode::from(sum.exit_code(total) as u8)
        }
        Err(e) => {
            eprintln!("aib-knife error: {e}");
            ExitCode::from(2)
        }
    }
}
