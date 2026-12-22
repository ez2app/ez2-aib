//! Bash-parity verification for `read_sh` (DESIGN-swift-knife-08de5-1129 r4 §10.2).
//!
//! Places stand-ins for `python3`, `aib-knife` and `cargo` first in `PATH` that write down the words
//! they were given (a knife's, a control's) without changing any file or running any test, then compares
//! word for word with `read_sh::parse_sh`.
//!
//! On Windows the same, in Git's bash ([`git_bash`]), which is what runs the knife files there.

use crate::read_sh::{parse_knife_py_tokens, parse_sh, ShItem};
use crate::runner::TempRoot;
use crate::spec::Knife;
use std::fs;
use std::path::Path;
#[cfg(any(windows, test))]
use std::path::PathBuf;
use std::process::Command;

/// What a stand-in of `name` writes: its name, how many words it was given, each word, a NUL after
/// each (no word of a command line holds one). It runs nothing.
const STAND_IN: &str =
    "#!/bin/sh\nprintf '%s\\0' \"${0##*/}\" \"$#\" \"$@\" >> \"$AIB_KNIFE_PARITY\"\n";

/// The calls the stand-ins wrote: (name, words).
fn calls_of(raw: &str) -> Result<Vec<(String, Vec<String>)>, String> {
    let mut words = raw.split_terminator('\0');
    let mut out = Vec::new();
    while let Some(name) = words.next() {
        let n: usize = words
            .next()
            .and_then(|n| n.parse().ok())
            .ok_or("a stand-in's count does not read")?;
        let args: Vec<String> = words.by_ref().take(n).map(str::to_owned).collect();
        if args.len() != n {
            return Err("a stand-in's words are cut short".into());
        }
        out.push((name.to_owned(), args));
    }
    Ok(out)
}

/// Compare `read_sh::parse_sh` against running `bash` with stand-ins for `python3`, `aib-knife` and
/// `cargo` first in `PATH`: every knife and every control, word for word and in order. `Ok(knives)` or the first
/// difference.
pub fn verify_bash_parity(sh_path: &Path) -> Result<usize, String> {
    let sh_text =
        fs::read_to_string(sh_path).map_err(|e| format!("read {}: {e}", sh_path.display()))?;
    let (mut knives, mut controls) = (Vec::new(), Vec::new());
    for item in parse_sh(&sh_text) {
        match item {
            // the name is this reader's own (its number and line)
            ShItem::Knife(k) => knives.push(Knife {
                name: String::new(),
                ..k
            }),
            ShItem::Control { cmd, .. } => controls.push(cmd),
            ShItem::Unparseable { line, why, .. } => {
                return Err(format!("read_sh unparseable at line {line}: {why}"));
            }
            ShItem::NonKnifeAction { line, raw } => {
                return Err(format!("read_sh non-knife action at line {line}: {raw}"));
            }
            // bash leaves at the same line: the counts below say whether it did
            ShItem::EndsHere { .. } => {}
        }
    }

    let tmp = TempRoot::create("aib-knife-parity").map_err(|e| format!("temp root: {e}"))?;
    let bin_dir = tmp.path.join("bin");
    fs::create_dir_all(&bin_dir).map_err(|e| format!("mkdir bin: {e}"))?;
    let said = tmp.path.join("calls");
    for name in ["python3", "aib-knife", "cargo"] {
        let f = bin_dir.join(name);
        fs::write(&f, STAND_IN).map_err(|e| format!("write stand-in {name}: {e}"))?;
        // Git's bash on Windows goes by the first line, there is no bit to set
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&f, fs::Permissions::from_mode(0o755))
                .map_err(|e| format!("chmod stand-in {name}: {e}"))?;
        }
    }

    let status = bash(sh_path, &tmp.path, &bin_dir)?
        .env("AIB_KNIFE_PARITY", slashed(&said))
        // a file of the caller's that every bash reads first could put another PATH in front
        .env_remove("BASH_ENV")
        .output()
        .map_err(|e| format!("bash spawn: {e}"))?;
    let raw = fs::read_to_string(&said).unwrap_or_default();
    tmp.cleanup();
    if !status.status.success() {
        return Err(format!(
            "bash failed ({}): {}",
            status.status,
            String::from_utf8_lossy(&status.stderr)
        ));
    }

    let (mut bash_knives, mut bash_controls) = (Vec::new(), Vec::new());
    for (name, words) in calls_of(&raw)? {
        if name == "cargo" {
            bash_controls.push([vec![name], words].concat());
        } else if words.iter().any(|w| w == "scripts/knife.py") {
            bash_knives.push(parse_knife_py_tokens(&words, String::new())?);
        }
    }
    same("knife", &knives, &bash_knives)?;
    same("control", &controls, &bash_controls)?;
    Ok(knives.len())
}

/// `p` as bash reads it on either system: no backslash, which it would take for an escape.
fn slashed(p: &Path) -> String {
    let p = p.to_string_lossy();
    if cfg!(windows) {
        p.replace('\\', "/")
    } else {
        p.into_owned()
    }
}

/// `bash sh_path` with the stand-ins of `bin_dir` first in its `PATH`.
#[cfg(unix)]
fn bash(sh_path: &Path, _tmp: &Path, bin_dir: &Path) -> Result<Command, String> {
    let old_path = std::env::var("PATH").unwrap_or_default();
    let mut c = Command::new("bash");
    c.arg(sh_path)
        .env("PATH", format!("{}:{old_path}", bin_dir.display()));
    Ok(c)
}

/// The same on Windows. Git's `bin\bash.exe` puts its own folders first in `PATH`, and its `PATH` is
/// written another way: the first bash puts the stand-ins first itself, then becomes the knife file's.
#[cfg(windows)]
fn bash(sh_path: &Path, tmp: &Path, bin_dir: &Path) -> Result<Command, String> {
    const START: &str = "set -eu\nd=$(cygpath -u \"$AIB_KNIFE_STAND_INS\")\n\
                         PATH=\"$d:/usr/bin:$PATH\"\nexport PATH\n\
                         [ \"$(command -v python3)\" = \"$d/python3\" ] || { echo \"stand-in not found\" >&2; exit 97; }\n\
                         exec bash \"$AIB_KNIFE_SH\"\n";
    let dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let exe = git_bash(&dirs, &system, |p| p.is_file())
        .ok_or("Git's bash is not in PATH, nor git.exe to find it by")?;
    // a receipt says which one it was (afb95 953733b65f N2)
    eprintln!("bash: {}", exe.display());
    let start = tmp.join("start.sh");
    fs::write(&start, START).map_err(|e| format!("write start.sh: {e}"))?;
    let mut c = Command::new(exe);
    c.arg(slashed(&start))
        .env("AIB_KNIFE_STAND_INS", slashed(bin_dir))
        .env("AIB_KNIFE_SH", slashed(sh_path));
    Ok(c)
}

/// The bash that came with Git, by the folders of `PATH`: the first `bash.exe`, or the one beside a
/// `git.exe`. Never the one of the system folder or of WindowsApps: that starts WSL, another
/// machine as far as a knife file goes.
#[cfg(any(windows, test))]
fn git_bash(dirs: &[PathBuf], system: &str, is_file: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let plain = |s: &str| s.replace('\\', "/").trim_end_matches('/').to_lowercase();
    let system = plain(system);
    let wsl = |d: &Path| {
        let d = plain(&d.to_string_lossy());
        d == system || d.starts_with(&format!("{system}/")) || d.ends_with("/windowsapps")
    };
    for d in dirs.iter().filter(|d| d.is_absolute() && !wsl(d)) {
        let here = d.join("bash.exe");
        if is_file(&here) {
            return Some(here);
        }
        if is_file(&d.join("git.exe")) {
            // <Git>\cmd, <Git>\bin or <Git>\mingw64\bin
            let beside = d.ancestors().skip(1).take(2);
            let found = beside.map(|up| up.join("bin").join("bash.exe"));
            if let Some(b) = found.into_iter().find(|b| is_file(b)) {
                return Some(b);
            }
        }
    }
    None
}

fn same<T: PartialEq + std::fmt::Debug>(what: &str, r: &[T], b: &[T]) -> Result<(), String> {
    if r.len() != b.len() {
        return Err(format!(
            "{what} count mismatch: read_sh={} vs bash={}",
            r.len(),
            b.len()
        ));
    }
    match r.iter().zip(b).position(|(r, b)| r != b) {
        None => Ok(()),
        Some(i) => Err(format!(
            "mismatch at {what} #{}: read_sh={:?} vs bash={:?}",
            i + 1,
            r[i],
            b[i]
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of `PATH` as this system writes an absolute one.
    fn dir(s: &str) -> PathBuf {
        PathBuf::from(if cfg!(windows) {
            format!("C:{s}")
        } else {
            s.to_owned()
        })
    }

    /// Git's own bash, never WSL's two; by git.exe when bash is in no folder of `PATH`.
    #[test]
    fn the_bash_is_gits_and_not_wsls() {
        let system = dir("/WINDOWS");
        let system = system.to_str().unwrap();
        let there = [
            dir("/Windows/System32/bash.exe"),
            dir("/Users/a/AppData/Local/Microsoft/WindowsApps/bash.exe"),
            dir("/Git/cmd/git.exe"),
            dir("/Git/mingw64/bin/git.exe"),
            dir("/Git/bin/bash.exe"),
            dir("/Git/usr/bin/bash.exe"),
        ];
        let is_file = |p: &Path| there.iter().any(|t| t == p);
        let find = |ds: &[&str]| {
            let ds: Vec<PathBuf> = ds.iter().map(|d| dir(d)).collect();
            git_bash(&ds, system, is_file)
        };
        let wsl = [
            "/Windows/System32",
            "/Users/a/AppData/Local/Microsoft/WindowsApps",
        ];
        assert_eq!(find(&wsl), None, "wsls_bash");
        let beside = Some(dir("/Git/bin/bash.exe"));
        assert_eq!(find(&[wsl[0], "/Git/cmd"]), beside, "by_git_cmd");
        assert_eq!(find(&["/Git/mingw64/bin"]), beside, "by_git_mingw");
        let own = Some(dir("/Git/usr/bin/bash.exe"));
        assert_eq!(find(&[wsl[1], "/Git/usr/bin", "/Git/cmd"]), own, "in_path");
        assert_eq!(find(&["/none"]), None);
    }

    /// A page knife file is one no Windows cell runs.
    #[cfg(unix)]
    #[test]
    fn matches_bash_on_real_page_knives_script() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let sh = manifest
            .parent()
            .unwrap()
            .join("aibd/knives/knives-ez2card-fc7f9.sh");
        let sh_text = std::fs::read_to_string(&sh).unwrap();
        let expected = sh_text
            .lines()
            .filter(|line| {
                let t = line.trim_start();
                t.starts_with("k ") || t.starts_with("kc ")
            })
            .count();
        assert!(
            expected > 0,
            "expected at least 1 knife in {}",
            sh.display()
        );
        let n = verify_bash_parity(&sh).expect("bash parity should match byte-for-byte");
        assert_eq!(n, expected);
    }

    /// A control is compared word for word, not run; a cargo call that is no control is seen.
    #[test]
    fn a_control_is_compared_and_not_run() {
        let t = TempRoot::create("aib-knife-test").unwrap();
        let f = t.path.join("k.sh");
        let control = "cargo run -q --locked -p aib-xtask -- knife-control --name X0 \
                       --mark a.rs '// \"q\" $x' --run 'test a::=3' -- cargo test";
        // both ways a knife is started, neither of them run
        let knife = "scripts/knife.py a.rs 'x' $'y\\n' --expect-fail t -- cargo test";
        let both = format!("set -eu\n{control}\npython3 -I {knife}\naib-knife {knife}\n");
        std::fs::write(&f, both).unwrap();
        assert_eq!(verify_bash_parity(&f), Ok(2));
        assert_eq!(
            calls_of("cargo\x002\0a b\0\0python3\x000\0"),
            Ok(vec![
                ("cargo".to_owned(), vec!["a b".to_owned(), String::new()]),
                ("python3".to_owned(), Vec::new())
            ])
        );
        assert!(calls_of("cargo\x002\0a\0").is_err(), "cut_short");
    }
}
