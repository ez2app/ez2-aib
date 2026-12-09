//! `aib-xtask knife-os [ROOT]`: every crate knife script of job `rust` says which cells run it.
//!
//! run-knives.sh reads `# aib-knives: os=<os>` from a script's first 10 lines; a script with no
//! such line counts as `macos` and goes to the macOS knife cells. Left unchecked, scripts that
//! would run on Linux just as well piled up there (80 in November, 164 by 12-09) and the macOS
//! cells, the slowest queue, grew from 2 to 8. So, for job `rust` (the default job, where the
//! os decides Linux or macOS cells):
//!
//! - a script with no `os=` line is refused (`no_os_line`): write `os=unix` / `os=any` when it
//!   runs on Linux, or `os=macos` with a reason;
//! - `os=macos` must say why on the same line, after a `#`
//!   (`# aib-knives: os=macos   # <why>`; `macos_without_reason`);
//! - `os=windows` is refused (`windows_in_job_rust`): the job-rust cells take only `unix,any`
//!   (Linux) and `macos`, so such a script would be skipped in every cell without going red; a
//!   Windows script is `job=rust-windows`.
//!
//! Scripts of another job (`rust-windows`, `cloud-knives`, `cloud-host-knives`, ...) are placed
//! by the workflow job that runs them, not by `os=`, and are not checked here. Whether a value is
//! one run-knives.sh knows is knife-anchors' check (`knives_job`), not repeated here.
//!
//! rc 0 = every header is fine, 1 = some header refused, 2 = something could not be read or no
//! script was found (the scan is broken, not clean).

use std::path::{Path, PathBuf};

/// Why a script's header is refused, read like run-knives.sh reads it (first 10 lines, the
/// last `os=` / `job=` line wins); `None` when it is fine or the script is not of job `rust`.
pub fn header_problem(text: &str) -> Option<&'static str> {
    let mut job = "rust";
    let mut os: Option<(&str, bool)> = None;
    for line in text.lines().take(10) {
        let Some(rest) = line.strip_prefix("# aib-knives: ") else {
            continue;
        };
        let (kv, tail) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        if let Some(v) = kv.strip_prefix("job=") {
            job = v;
        } else if let Some(v) = kv.strip_prefix("os=") {
            let why = tail
                .trim_start()
                .strip_prefix('#')
                .is_some_and(|w| !w.trim().is_empty());
            os = Some((v, why));
        }
    }
    if job != "rust" {
        return None;
    }
    match os {
        None => Some("no_os_line"),
        Some(("macos", false)) => Some("macos_without_reason"),
        Some(("windows", _)) => Some("windows_in_job_rust"),
        Some(_) => None,
    }
}

fn advice(why: &str) -> &'static str {
    match why {
        "no_os_line" => "write os=unix (or any) if it runs on Linux, else os=macos and why",
        "windows_in_job_rust" => "no job-rust cell runs os=windows; write job=rust-windows",
        _ => "say why on the same line: `# aib-knives: os=macos   # <why>`",
    }
}

/// `crates/*/knives/*.sh` under `root`, in byte order (as run-knives.sh lists them).
fn scripts(root: &Path) -> Result<Vec<PathBuf>, String> {
    let rd = std::fs::read_dir(root.join("crates"))
        .map_err(|e| format!("cannot read {}/crates: {e}", root.display()))?;
    let mut crates: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
    crates.sort();
    let mut out = Vec::new();
    for c in crates {
        let Ok(rd) = std::fs::read_dir(c.join("knives")) else {
            continue;
        };
        let mut found: Vec<PathBuf> = rd
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "sh"))
            .collect();
        found.sort();
        out.extend(found);
    }
    Ok(out)
}

/// Run the check under `root`; one line per refused script and a summary.
pub fn run(root: &Path) -> u8 {
    let files = match scripts(root) {
        Ok(f) => f,
        Err(e) => {
            println!("knife-os: {e}");
            return 2;
        }
    };
    if files.is_empty() {
        println!("knife-os: no crates/*/knives/*.sh found (the scan is broken, not clean)");
        return 2;
    }
    let (mut bad, mut unread) = (0usize, 0usize);
    for f in &files {
        // `/` on every platform, so the cells print the same lines
        let rel = f
            .strip_prefix(root)
            .unwrap_or(f)
            .display()
            .to_string()
            .replace('\\', "/");
        match std::fs::read_to_string(f) {
            Ok(t) => {
                if let Some(why) = header_problem(&t) {
                    bad += 1;
                    println!("FAIL  {rel}  {why}: {}", advice(why));
                }
            }
            Err(e) => {
                unread += 1;
                println!("FAIL  {rel}  cannot read: {e}");
            }
        }
    }
    let n = files.len();
    println!("knife-os: {n} scripts, {bad} header(s) refused, {unread} unread");
    if unread > 0 {
        2
    } else if bad > 0 {
        1
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A script whose first line is the shebang and then `lines`.
    fn h(lines: &str) -> Option<&'static str> {
        header_problem(&format!("#!/usr/bin/env bash\n{lines}"))
    }

    #[test]
    fn a_job_rust_script_must_name_its_os() {
        assert_eq!(h("echo\n"), Some("no_os_line"), "reason: no_os_line");
        assert_eq!(h("# aib-knives: timeout=60m\n"), Some("no_os_line"));
        // job rust written out is the same as not written
        assert_eq!(h("# aib-knives: job=rust\n"), Some("no_os_line"));
        for ok in ["unix", "any"] {
            assert_eq!(h(&format!("# aib-knives: os={ok}\n")), None, "{ok}");
        }
        // a CR before the newline is cut as run-knives.sh cuts it (`%%[[:space:]]*`)
        assert_eq!(h("# aib-knives: os=unix\r\n"), None, "CRLF");
    }

    #[test]
    fn os_windows_is_not_a_job_rust_cell() {
        let w = Some("windows_in_job_rust");
        assert_eq!(
            h("# aib-knives: os=windows\n"),
            w,
            "reason: windows_in_job_rust"
        );
        assert_eq!(h("# aib-knives: job=rust\n# aib-knives: os=windows\n"), w);
        // a reason does not make it run anywhere
        assert_eq!(h("# aib-knives: os=windows   # why\n"), w);
        // the Windows job is where it belongs
        let ok = "# aib-knives: job=rust-windows\n# aib-knives: os=windows\n";
        assert_eq!(h(ok), None);
    }

    #[test]
    fn os_macos_says_why_on_the_same_line() {
        let bare = Some("macos_without_reason");
        assert_eq!(
            h("# aib-knives: os=macos\n"),
            bare,
            "reason: macos_without_reason"
        );
        for empty in ["  #", "   #   ", " # \t"] {
            let t = format!("# aib-knives: os=macos{empty}\n");
            assert_eq!(h(&t), bare, "{empty:?}");
        }
        // a reason on the next line is not on the same line
        assert_eq!(h("# aib-knives: os=macos\n# needs Keychain\n"), bare);
        assert_eq!(h("# aib-knives: os=macos   # needs Keychain\n"), None);
        assert_eq!(h("\r\n# aib-knives: os=macos # Touch ID\r\n"), None, "CRLF");
    }

    #[test]
    fn other_jobs_and_lines_past_the_header_are_not_read() {
        for job in ["cloud-knives", "cloud-host-knives", "rust-windows"] {
            assert_eq!(h(&format!("# aib-knives: job={job}\n")), None, "{job}");
        }
        // only the first 10 lines are the header, as run-knives.sh reads them
        let late = format!("{}# aib-knives: os=unix\n", "#\n".repeat(9));
        assert_eq!(h(&late), Some("no_os_line"));
        // the last os= line wins, as in run-knives.sh
        let two = "# aib-knives: os=unix\n# aib-knives: os=macos\n";
        assert_eq!(h(two), Some("macos_without_reason"));
    }

    #[test]
    fn run_reads_every_crate_knife_script() {
        let r = std::env::temp_dir().join(format!("knife-os-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        std::fs::create_dir_all(r.join("crates/a/knives/sub")).unwrap();
        std::fs::create_dir_all(r.join("crates/b/knives")).unwrap();
        let put = |p: &str, t: &str| std::fs::write(r.join(p), t).unwrap();
        put("crates/a/knives/k1.sh", "# aib-knives: os=unix\n");
        put("crates/b/knives/k2.sh", "# aib-knives: os=macos   # why\n");
        // not crates/*/knives/*.sh: not read
        put("crates/a/knives/sub/x.sh", "echo\n");
        put("crates/a/knives/notes.txt", "");
        let green = run(&r);
        put("crates/b/knives/k3.sh", "echo\n");
        let red = run(&r);
        let _ = std::fs::remove_dir_all(&r);
        let empty = std::env::temp_dir().join(format!("knife-os-empty-{}", std::process::id()));
        std::fs::create_dir_all(empty.join("crates")).unwrap();
        let none = run(&empty);
        let _ = std::fs::remove_dir_all(&empty);
        assert_eq!((green, red, none), (0, 1, 2));
    }
}
